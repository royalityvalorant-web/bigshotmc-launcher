//! BigShotMC Launcher çekirdeği: Horizon (Rust Edition) kurulumu, Mojang dosyaları,
//! Java çalışma zamanı, hazırlık adımı ve oyunu başlatma. Arayüzden bağımsızdır.

pub mod auth;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::{stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

/// Horizon'un desteklediği Minecraft sürümü.
pub const MC_VERSION: &str = "26.3";
const UA: &str = "BigShotMC-Launcher/0.1";

// ---------- İlerleme bildirimi ----------

#[derive(Clone, Serialize)]
pub struct Progress {
    pub stage: String,
    pub done: u64,
    pub total: u64,
    pub msg: String,
}
pub type Report = Arc<dyn Fn(Progress) + Send + Sync>;

fn rep(r: &Report, stage: &str, done: u64, total: u64, msg: impl Into<String>) {
    r(Progress { stage: stage.into(), done, total, msg: msg.into() });
}

// ---------- Klasör düzeni ----------

#[derive(Clone)]
pub struct Dirs {
    pub root: PathBuf,
    pub game: PathBuf,     // Horizon istemcisi (horizon-client, horizon-prepare)
    pub mc: PathBuf,       // Mojang dosyaları (versions/libraries/assets)
    pub java: PathBuf,     // Hazırlık adımı için Java 25
    pub instance: PathBuf, // oyuncunun dünyaları, ayarları
}
impl Dirs {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.into(),
            game: root.join("game"),
            mc: root.join("minecraft"),
            java: root.join("java"),
            instance: root.join("instance"),
        }
    }
    fn resources(&self) -> PathBuf {
        self.game.join(".local").join("horizon-client").join(MC_VERSION)
    }
    fn java_home(&self) -> PathBuf {
        let mac = self.java.join("jre.bundle").join("Contents").join("Home");
        if mac.exists() { mac } else { self.java.clone() }
    }
}
fn exe(n: &str) -> String {
    if cfg!(windows) { format!("{n}.exe") } else { n.into() }
}

// ---------- Platform ----------

fn client_asset_name() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "horizon-windows-x64.zip",
        ("windows", "aarch64") => "horizon-windows-arm64.zip",
        ("linux", "x86_64") => "horizon-linux-x86_64.tar.gz",
        ("macos", "aarch64") => "horizon-macos-arm64.zip",
        ("macos", "x86_64") => "horizon-macos-x64.zip",
        (o, a) => bail!("Bu platform için Horizon yok: {o}/{a}"),
    })
}
fn mojang_os() -> &'static str {
    match std::env::consts::OS { "windows" => "windows", "macos" => "osx", _ => "linux" }
}
fn mojang_arch() -> &'static str {
    match std::env::consts::ARCH { "x86" => "x86", "aarch64" => "arm64", _ => "x86_64" }
}
fn runtime_platform() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("linux", "x86_64") => "linux",
        ("macos", "aarch64") => "mac-os-arm64",
        ("macos", "x86_64") => "mac-os",
        (o, a) => bail!("Java çalışma zamanı yok: {o}/{a}"),
    })
}

// ---------- İndirme yardımcıları ----------

fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent(UA).build()?)
}

#[derive(Clone)]
enum Check { Sha1(String), Size(u64) }

#[derive(Clone)]
struct Job { url: String, dest: PathBuf, check: Check }

fn sha1_file(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha1::new();
    io::copy(&mut f, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
fn sha256_file(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 { break; }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

fn already_ok(j: &Job) -> bool {
    match (&j.check, fs::metadata(&j.dest)) {
        (_, Err(_)) => false,
        (Check::Size(s), Ok(m)) => m.len() == *s,
        (Check::Sha1(h), Ok(_)) => sha1_file(&j.dest).map(|x| x.eq_ignore_ascii_case(h)).unwrap_or(false),
    }
}

async fn fetch_one(c: &reqwest::Client, j: &Job) -> Result<()> {
    if already_ok(j) { return Ok(()); }
    if let Some(p) = j.dest.parent() { tokio::fs::create_dir_all(p).await?; }
    let mut last = anyhow!("bilinmeyen hata");
    for _ in 0..3 {
        let part = j.dest.with_extension("part");
        let res: Result<()> = async {
            let bytes = c.get(&j.url).send().await?.error_for_status()?.bytes().await?;
            tokio::fs::write(&part, &bytes).await?;
            if let Check::Sha1(h) = &j.check {
                let got = sha1_file(&part)?;
                if !got.eq_ignore_ascii_case(h) { bail!("SHA-1 uyuşmadı: {}", j.url); }
            }
            tokio::fs::rename(&part, &j.dest).await?;
            Ok(())
        }
        .await;
        match res { Ok(()) => return Ok(()), Err(e) => last = e }
    }
    Err(last.context(format!("indirilemedi: {}", j.url)))
}

async fn fetch_all(c: &reqwest::Client, jobs: Vec<Job>, r: &Report, stage: &str, label: &str) -> Result<()> {
    let total = jobs.len() as u64;
    let done = Arc::new(AtomicU64::new(0));
    let mut it = stream::iter(jobs)
        .map(|j| {
            let c = c.clone();
            async move { fetch_one(&c, &j).await }
        })
        .buffer_unordered(16);
    while let Some(res) = it.next().await {
        res?;
        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
        if n % 8 == 0 || n == total { rep(r, stage, n, total, label); }
    }
    Ok(())
}

async fn get_json(c: &reqwest::Client, url: &str) -> Result<Value> {
    Ok(c.get(url).send().await?.error_for_status()?.json().await?)
}

// ---------- 1) Horizon istemcisi ----------

fn extract(archive: &Path, dest: &Path) -> Result<()> {
    fn strip(names: &[PathBuf]) -> usize {
        // Tüm girdiler tek bir üst klasörün içindeyse onu at.
        let top = names.first().and_then(|p| p.components().next());
        let single = top.is_some()
            && names.iter().all(|p| p.components().next() == top)
            && names.iter().any(|p| p.components().count() > 1);
        usize::from(single)
    }
    let is_zip = archive.to_string_lossy().ends_with(".zip");
    if is_zip {
        let mut z = zip::ZipArchive::new(fs::File::open(archive)?)?;
        let names: Vec<PathBuf> = (0..z.len())
            .filter_map(|i| z.by_index(i).ok().and_then(|f| f.enclosed_name()))
            .collect();
        let skip = strip(&names);
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let Some(p) = f.enclosed_name() else { continue };
            let rel: PathBuf = p.components().skip(skip).collect();
            if rel.as_os_str().is_empty() { continue; }
            let out = dest.join(&rel);
            if f.is_dir() { fs::create_dir_all(&out)?; continue; }
            if let Some(pp) = out.parent() { fs::create_dir_all(pp)?; }
            let mut o = fs::File::create(&out)?;
            io::copy(&mut f, &mut o)?;
            #[cfg(unix)]
            if let Some(m) = f.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&out, fs::Permissions::from_mode(m))?;
            }
        }
    } else {
        let open = || -> Result<tar::Archive<flate2::read::GzDecoder<fs::File>>> {
            Ok(tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(archive)?)))
        };
        let mut names = vec![];
        for e in open()?.entries()? { names.push(e?.path()?.into_owned()); }
        let skip = strip(&names);
        for e in open()?.entries()? {
            let mut e = e?;
            let rel: PathBuf = e.path()?.components().skip(skip).collect();
            if rel.as_os_str().is_empty() { continue; }
            let out = dest.join(rel);
            if let Some(pp) = out.parent() { fs::create_dir_all(pp)?; }
            e.unpack(&out)?;
        }
    }
    Ok(())
}

const HORIZON_BASE: &str = "https://github.com/horizon-rust/horizon/releases/download/nightly";

pub async fn install_client(d: &Dirs, r: &Report) -> Result<()> {
    rep(r, "client", 0, 0, "Rust Edition sürümü kontrol ediliyor…");
    let c = http()?;
    let want = client_asset_name()?;
    // GitHub API'si yerine doğrudan indirme adresi: hız sınırı yok.
    let text = c.get(format!("{HORIZON_BASE}/SHA256SUMS")).send().await?.error_for_status()?.text().await?;
    let expect = text
        .lines()
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            Some((p.next()?, p.next()?.trim_start_matches('*')))
        })
        .find(|(_, n)| *n == want)
        .map(|(h, _)| h.to_string())
        .ok_or_else(|| anyhow!("SHA256SUMS içinde {want} yok"))?;
    let tag = expect.clone();
    let url = format!("{HORIZON_BASE}/{want}");

    let tag_file = d.game.join(".bigshot-tag");
    if d.game.join(exe("horizon-client")).exists()
        && fs::read_to_string(&tag_file).map(|t| t.trim() == tag).unwrap_or(false)
    {
        return Ok(());
    }

    fs::create_dir_all(&d.root)?;
    let tmp = d.root.join(want);
    rep(r, "client", 0, 1, "Rust Edition indiriliyor");
    let resp = c.get(&url).send().await?.error_for_status()?;
    let total = resp.content_length().unwrap_or(0);
    let mut out = tokio::fs::File::create(&tmp).await?;
    let mut s = resp.bytes_stream();
    let (mut got, mut last_pct) = (0u64, u64::MAX);
    while let Some(chunk) = s.next().await {
        let b = chunk?;
        out.write_all(&b).await?;
        got += b.len() as u64;
        let pct = if total > 0 { got * 100 / total } else { got >> 22 };
        if pct != last_pct {
            last_pct = pct;
            rep(r, "client", got, total, "Rust Edition indiriliyor");
        }
    }
    out.flush().await?;
    drop(out);

    // SHA256SUMS ile doğrula
    let (tmp2, want_hash) = (tmp.clone(), expect.clone());
    let ok = tokio::task::spawn_blocking(move || sha256_file(&tmp2).map(|h| h.eq_ignore_ascii_case(&want_hash))).await??;
    if !ok { bail!("İndirilen Horizon arşivinin SHA-256 değeri tutmadı"); }

    rep(r, "client", 1, 1, "Dosyalar açılıyor…");
    // .local (hazırlanmış kaynaklar) kalsın, gerisini temizle.
    if d.game.exists() {
        for e in fs::read_dir(&d.game)? {
            let p = e?.path();
            if p.file_name().is_some_and(|n| n == ".local") { continue; }
            if p.is_dir() { fs::remove_dir_all(&p)?; } else { fs::remove_file(&p)?; }
        }
    }
    fs::create_dir_all(&d.game)?;
    let (a, g) = (tmp.clone(), d.game.clone());
    tokio::task::spawn_blocking(move || extract(&a, &g)).await??;
    let _ = fs::remove_file(&tmp);
    fs::write(tag_file, &tag)?;
    Ok(())
}

// ---------- 2) Mojang dosyaları (herkese açık uç noktalar) ----------

fn rules_ok(rules: Option<&Value>) -> bool {
    let Some(rs) = rules.and_then(|r| r.as_array()) else { return true };
    let mut allow = false;
    for r in rs {
        if r.get("features").is_some() { continue; }
        let hit = match r.get("os") {
            None => true,
            Some(os) => {
                os.get("name").and_then(|v| v.as_str()).map_or(true, |n| n == mojang_os())
                    && os.get("arch").and_then(|v| v.as_str()).map_or(true, |a| a == mojang_arch())
            }
        };
        if hit { allow = r["action"] == "allow"; }
    }
    allow
}

pub fn server_jar(d: &Dirs) -> PathBuf {
    d.mc.join("versions").join(MC_VERSION).join("server.jar")
}

/// Horizon'un kabul ettiği 26.3.json hash'leri: önce sabitlenen, sonra kabul edilenler.
fn pinned_manifest_hashes(d: &Dirs) -> Vec<String> {
    let Ok(text) = fs::read_to_string(d.game.join("research-lock.json")) else { return vec![] };
    let Ok(j) = serde_json::from_str::<Value>(&text) else { return vec![] };
    let m = &j["minecraft"];
    let mut out: Vec<String> = m["manifest_sha1"].as_str().map(str::to_string).into_iter().collect();
    out.extend(m["accepted_manifest_sha1"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)));
    out
}

pub async fn fetch_minecraft(d: &Dirs, r: &Report) -> Result<Value> {
    let c = http()?;
    rep(r, "minecraft", 0, 0, "Oyun dosyaları listesi alınıyor…");
    // Horizon belirli bir 26.3.json'a sabitlenmiş (research-lock.json). Mojang dosyayı sonradan
    // yeniden yayınladıysa güncel dosya tutmaz; sabitlenen eski paket hash ile hâlâ indirilebilir.
    let mut vtext = None;
    for sha in pinned_manifest_hashes(d) {
        let url = format!("https://piston-meta.mojang.com/v1/packages/{sha}/{MC_VERSION}.json");
        let Ok(resp) = c.get(&url).send().await else { continue };
        let Ok(resp) = resp.error_for_status() else { continue };
        let Ok(bytes) = resp.bytes().await else { continue };
        if format!("{:x}", Sha1::digest(&bytes)).eq_ignore_ascii_case(&sha) {
            vtext = Some(String::from_utf8(bytes.to_vec())?);
            break;
        }
    }
    let vtext = match vtext {
        Some(t) => t,
        None => {
            // research-lock.json yoksa ya da paket inmediyse Mojang'ın güncel listesine düş.
            let manifest = get_json(&c, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await?;
            let vurl = manifest["versions"]
                .as_array()
                .and_then(|v| v.iter().find(|x| x["id"] == MC_VERSION))
                .and_then(|x| x["url"].as_str())
                .ok_or_else(|| anyhow!("Mojang listesinde {MC_VERSION} yok"))?
                .to_string();
            c.get(&vurl).send().await?.error_for_status()?.text().await?
        }
    };
    let v: Value = serde_json::from_str(&vtext)?;
    let vdir = d.mc.join("versions").join(MC_VERSION);
    fs::create_dir_all(&vdir)?;
    fs::write(vdir.join(format!("{MC_VERSION}.json")), &vtext)?;

    let sha = |x: &Value| Check::Sha1(x["sha1"].as_str().unwrap_or_default().to_string());
    let mut jobs = vec![];
    let cl = &v["downloads"]["client"];
    jobs.push(Job { url: cl["url"].as_str().context("client url")?.into(), dest: vdir.join(format!("{MC_VERSION}.jar")), check: sha(cl) });
    let sv = &v["downloads"]["server"];
    jobs.push(Job { url: sv["url"].as_str().context("server url")?.into(), dest: server_jar(d), check: sha(sv) });

    for lib in v["libraries"].as_array().into_iter().flatten() {
        if !rules_ok(lib.get("rules")) { continue; }
        let Some(a) = lib["downloads"].get("artifact") else { continue };
        let (Some(p), Some(u)) = (a["path"].as_str(), a["url"].as_str()) else { continue };
        jobs.push(Job { url: u.into(), dest: d.mc.join("libraries").join(p), check: sha(a) });
    }
    fetch_all(&c, jobs, r, "minecraft", "Oyun kütüphaneleri").await?;

    // Asset indeksi + nesneler
    let ai = &v["assetIndex"];
    let idx_path = d.mc.join("assets").join("indexes").join(format!("{}.json", ai["id"].as_str().context("asset id")?));
    fetch_one(&c, &Job { url: ai["url"].as_str().context("asset url")?.into(), dest: idx_path.clone(), check: sha(ai) }).await?;
    let idx: Value = serde_json::from_str(&fs::read_to_string(idx_path)?)?;
    let mut assets = vec![];
    for (_, o) in idx["objects"].as_object().context("objects")? {
        let h = o["hash"].as_str().context("hash")?;
        assets.push(Job {
            url: format!("https://resources.download.minecraft.net/{}/{h}", &h[..2]),
            dest: d.mc.join("assets").join("objects").join(&h[..2]).join(h),
            check: Check::Size(o["size"].as_u64().unwrap_or(0)),
        });
    }
    fetch_all(&c, assets, r, "assets", "Sesler ve dokular").await?;
    Ok(v)
}

// ---------- 3) Java çalışma zamanı (hazırlık adımı için) ----------

pub async fn install_java(d: &Dirs, v: &Value, r: &Report) -> Result<()> {
    let comp = v["javaVersion"]["component"].as_str().context("javaVersion.component")?;
    let marker = d.java.join(".component");
    if fs::read_to_string(&marker).map(|m| m.trim() == comp).unwrap_or(false) { return Ok(()); }
    let c = http()?;
    rep(r, "java", 0, 0, "Java çalışma zamanı aranıyor…");
    let all = get_json(&c, "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json").await?;
    let murl = all[runtime_platform()?][comp][0]["manifest"]["url"].as_str().ok_or_else(|| anyhow!("{comp} bu platform için yok"))?;
    let m = get_json(&c, murl).await?;
    let mut jobs = vec![];
    let mut execs = vec![];
    for (p, f) in m["files"].as_object().context("files")? {
        let dest = d.java.join(p);
        match f["type"].as_str() {
            Some("directory") => fs::create_dir_all(&dest)?,
            Some("file") => {
                let raw = &f["downloads"]["raw"];
                jobs.push(Job { url: raw["url"].as_str().context("url")?.into(), dest: dest.clone(), check: Check::Sha1(raw["sha1"].as_str().unwrap_or_default().into()) });
                if f["executable"] == true { execs.push(dest); }
            }
            _ => {}
        }
    }
    fetch_all(&c, jobs, r, "java", "Java 25 indiriliyor").await?;
    #[cfg(unix)]
    for p in execs {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p, fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = execs;
    fs::write(marker, comp)?;
    Ok(())
}

// ---------- 4) Horizon hazırlık adımı ----------

fn quiet(cmd: &mut Command) {
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    #[cfg(not(windows))]
    let _ = cmd;
}

pub async fn is_ready(d: &Dirs) -> bool {
    let p = d.game.join(exe("horizon-prepare"));
    if !p.exists() || !d.game.join(exe("horizon-client")).exists() { return false; }
    let mut cmd = Command::new(p);
    cmd.arg("--check").arg("--root").arg(&d.game).current_dir(&d.game).stdout(Stdio::null()).stderr(Stdio::null());
    quiet(&mut cmd);
    cmd.status().await.map(|s| s.success()).unwrap_or(false)
}

pub async fn prepare(d: &Dirs, r: &Report) -> Result<()> {
    if is_ready(d).await { return Ok(()); }
    rep(r, "prepare", 0, 0, "Rust Edition için oyun hazırlanıyor (bir kerelik)…");
    let mut cmd = Command::new(d.game.join(exe("horizon-prepare")));
    cmd.args(["--prepare", "--complete", "--progress", "json", "--root"]).arg(&d.game)
        .arg("--server-jar").arg(server_jar(d))
        .arg("--minecraft-dir").arg(&d.mc)
        .arg("--java-home").arg(d.java_home())
        .current_dir(&d.game).stdout(Stdio::piped()).stderr(Stdio::piped());
    quiet(&mut cmd);
    let mut child = cmd.spawn().context("horizon-prepare başlatılamadı")?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let errtask = tokio::spawn(async move {
        let mut tail = vec![];
        let mut l = BufReader::new(err).lines();
        while let Ok(Some(x)) = l.next_line().await { tail.push(x); if tail.len() > 20 { tail.remove(0); } }
        tail.join("\n")
    });
    let mut l = BufReader::new(out).lines();
    while let Some(line) = l.next_line().await? {
        // --progress json: anlamlı bir metin alanı varsa göster, yoksa yut.
        let msg = serde_json::from_str::<Value>(&line).ok().and_then(|j| {
            ["message", "msg", "step", "stage"].iter().find_map(|k| j[*k].as_str().map(str::to_string))
        });
        if let Some(m) = msg { rep(r, "prepare", 0, 0, m); }
    }
    let st = child.wait().await?;
    let tail = errtask.await.unwrap_or_default();
    if !st.success() { bail!("Hazırlık başarısız ({st}):\n{tail}"); }
    if !is_ready(d).await { bail!("Hazırlık bitti ama kaynaklar eksik görünüyor:\n{tail}"); }
    Ok(())
}

pub async fn setup(d: &Dirs, r: &Report) -> Result<()> {
    install_client(d, r).await?;
    if is_ready(d).await { rep(r, "done", 1, 1, "Hazır"); return Ok(()); }
    let v = fetch_minecraft(d, r).await?;
    install_java(d, &v, r).await?;
    prepare(d, r).await?;
    rep(r, "done", 1, 1, "Hazır");
    Ok(())
}

// ---------- 5) Oyunu başlat ----------

pub fn valid_name(n: &str) -> bool {
    (3..=16).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Arayüzdeki ayarlar; oyuncunun seçtiği değerler `horizon-client` seçeneklerine çevrilir.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchOpts {
    pub fullscreen: bool,
    pub render_distance: u32,
    pub width: u32,
    pub height: u32,
    pub auto_join: bool,
    /// true ise Horizon'un konsol penceresi görünür (hata ayıklama için).
    #[serde(default)]
    pub show_console: bool,
}

fn log_path(d: &Dirs) -> PathBuf { d.instance.join("horizon.log") }

/// Oyunu başlatır ve çalışan süreci döndürür (çağıran bekleyip çıkışı izleyebilir).
/// Konsol penceresi gizlenir, çıktı `instance/horizon.log` dosyasına yazılır.
pub fn play(d: &Dirs, name: &str, server: &str, o: &LaunchOpts) -> Result<std::process::Child> {
    if !valid_name(name) { bail!("Kullanıcı adı 3-16 karakter olmalı (harf, rakam, _)"); }
    fs::create_dir_all(&d.instance)?;
    let mut cmd = std::process::Command::new(d.game.join(exe("horizon-client")));
    cmd.current_dir(&d.game)
        .arg("--resources").arg(d.resources())
        .arg("--game-dir").arg(&d.instance)
        .arg("--name").arg(name)
        .arg("--render-distance").arg(o.render_distance.clamp(2, 32).to_string());
    if (640..=7680).contains(&o.width) && (360..=4320).contains(&o.height) {
        cmd.arg("--width").arg(o.width.to_string()).arg("--height").arg(o.height.to_string());
    }
    if o.auto_join { cmd.arg("--server").arg(server); }
    if o.fullscreen { cmd.arg("--fullscreen"); }
    if o.show_console {
        // Konsol açık: Windows'ta Horizon kendi konsolunu açar, çıktıyı orada görürsün.
        cmd.stdin(Stdio::null());
    } else {
        let log = fs::File::create(log_path(d))?;
        cmd.stdin(Stdio::null()).stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
    }
    cmd.spawn().context("horizon-client başlatılamadı")
}

/// Oyun log'unun son satırları (oyun beklenmedik kapanınca kullanıcıya gösterilir).
pub fn log_tail(d: &Dirs, lines: usize) -> String {
    let t = fs::read_to_string(log_path(d)).unwrap_or_default();
    let v: Vec<&str> = t.lines().collect();
    v[v.len().saturating_sub(lines)..].join("\n")
}

/// Oyunu yeniden hazırlatır: hazırlanmış kaynakları ve sürüm işaretini siler, sonraki KUR hepsini baştan yapar.
/// Dünyalara ve oyuncu ayarlarına (instance klasörü) dokunmaz.
pub fn repair(d: &Dirs) -> Result<()> {
    let _ = fs::remove_file(d.game.join(".bigshot-tag"));
    let local = d.game.join(".local");
    if local.exists() { fs::remove_dir_all(local)?; }
    Ok(())
}

/// Haber listesi gibi küçük JSON dosyalarını indirir.
pub async fn fetch_json(url: &str) -> Result<Value> {
    get_json(&http()?, url).await
}

// ---------- Sunucu durumu ----------

pub async fn server_status(host: &str) -> Result<Value> {
    let c = http()?;
    let v = get_json(&c, &format!("https://api.mcstatus.io/v2/status/java/{host}")).await?;
    Ok(serde_json::json!({
        "online": v["online"].as_bool().unwrap_or(false),
        "players": v["players"]["online"].as_u64().unwrap_or(0),
        "max": v["players"]["max"].as_u64().unwrap_or(0),
    }))
}
