//! Hesap sistemi: launcher ↔ API (JSON/HTTPS). Şifre yalnızca API'ye gönderilir, diske yazılmaz.
//! Diske sadece API'nin verdiği oturum anahtarı (token) kaydedilir. Sözleşme için API_SPEC.md'ye bak.

use crate::Dirs;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, time::Duration};

#[derive(Serialize, Deserialize, Clone)]
pub struct Session {
    pub username: String,
    pub token: String,
}

/// `status == 0` ağ hatası, aksi halde API'nin HTTP durumu.
#[derive(Debug)]
pub struct ApiErr {
    pub status: u16,
    pub msg: String,
}
impl std::fmt::Display for ApiErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.msg) }
}
impl std::error::Error for ApiErr {}

fn file(d: &Dirs) -> std::path::PathBuf { d.root.join("auth.json") }

pub fn load(d: &Dirs) -> Option<Session> {
    serde_json::from_str(&fs::read_to_string(file(d)).ok()?).ok()
}
fn save(d: &Dirs, s: &Session) -> anyhow::Result<()> {
    fs::create_dir_all(&d.root)?;
    fs::write(file(d), serde_json::to_string(s)?)?;
    Ok(())
}
pub fn forget(d: &Dirs) { let _ = fs::remove_file(file(d)); }

fn base_ok(api: &str) -> bool {
    // Şifre gönderildiği için yalnızca HTTPS; geliştirme için localhost'a http serbest.
    api.starts_with("https://") || api.starts_with("http://127.0.0.1") || api.starts_with("http://localhost")
}

async fn call(api: &str, path: &str, token: Option<&str>, body: Value) -> Result<Value, ApiErr> {
    if !base_ok(api) { return Err(ApiErr { status: 0, msg: "API adresi https:// ile başlamalı".into() }); }
    let c = reqwest::Client::builder()
        .user_agent(concat!("BigShotMC-Launcher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| ApiErr { status: 0, msg: e.to_string() })?;
    let mut rq = c.post(format!("{}{}", api.trim_end_matches('/'), path)).json(&body);
    if let Some(t) = token { rq = rq.bearer_auth(t); }
    let resp = rq.send().await.map_err(|_| ApiErr { status: 0, msg: "API'ye ulaşılamadı. İnternetini kontrol et.".into() })?;
    let status = resp.status();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    if status.is_success() && v["ok"] != false { return Ok(v); }
    let msg = v["message"].as_str().map(str::to_string).unwrap_or_else(|| {
        match status.as_u16() {
            401 => "Kullanıcı adı veya şifre hatalı",
            403 => "Bu işlem reddedildi",
            409 => "Bu kullanıcı adı ya da e-posta zaten kayıtlı",
            429 => "Çok fazla deneme yaptın, biraz bekle",
            _ => "İşlem başarısız oldu",
        }
        .to_string()
    });
    Err(ApiErr { status: status.as_u16(), msg })
}

fn client_info() -> Value {
    json!({ "version": env!("CARGO_PKG_VERSION"), "os": std::env::consts::OS })
}

fn finish(d: &Dirs, v: Value, fallback_name: &str) -> Result<Session, ApiErr> {
    let token = v["token"].as_str().filter(|t| !t.is_empty());
    let Some(token) = token else { return Err(ApiErr { status: 0, msg: "API beklenmeyen bir yanıt verdi (token yok)".into() }) };
    let s = Session { username: v["username"].as_str().unwrap_or(fallback_name).to_string(), token: token.to_string() };
    save(d, &s).map_err(|e| ApiErr { status: 0, msg: format!("Oturum kaydedilemedi: {e}") })?;
    Ok(s)
}

pub async fn register(api: &str, d: &Dirs, username: &str, email: &str, password: &str) -> Result<Session, ApiErr> {
    let v = call(api, "/v1/auth/register", None, json!({ "username": username, "email": email, "password": password, "client": client_info() })).await?;
    finish(d, v, username)
}

pub async fn login(api: &str, d: &Dirs, username: &str, password: &str) -> Result<Session, ApiErr> {
    let v = call(api, "/v1/auth/login", None, json!({ "username": username, "password": password, "client": client_info() })).await?;
    finish(d, v, username)
}

/// Kayıtlı oturumu API ile doğrular. `Ok(None)` = oturum yok ya da süresi dolmuş (giriş ekranı gösterilir).
/// `Err` = API'ye ulaşılamadı (oturum silinmez).
pub async fn restore(api: &str, d: &Dirs) -> Result<Option<Session>, ApiErr> {
    let Some(s) = load(d) else { return Ok(None) };
    match call(api, "/v1/auth/session", Some(&s.token), json!({ "client": client_info() })).await {
        Ok(v) => {
            // API token'ı yeniliyorsa yenisini al.
            let s2 = Session { username: v["username"].as_str().unwrap_or(&s.username).to_string(), token: v["token"].as_str().unwrap_or(&s.token).to_string() };
            let _ = save(d, &s2);
            Ok(Some(s2))
        }
        Err(e) if e.status == 401 || e.status == 403 => { forget(d); Ok(None) }
        Err(e) => Err(e),
    }
}

pub async fn logout(api: &str, d: &Dirs) {
    if let Some(s) = load(d) { let _ = call(api, "/v1/auth/logout", Some(&s.token), json!({})).await; }
    forget(d);
}

/// Oyun açılmadan hemen önce API'ye "bu kullanıcı şu sunucuya giriyor" der.
/// Sunucu, oyuncu girerken API'den bu kaydı doğrular (API_SPEC.md). Reddedilirse oyun açılmaz.
pub async fn announce_launch(api: &str, d: &Dirs, server: &str) -> Result<Session, ApiErr> {
    let Some(s) = load(d) else { return Err(ApiErr { status: 401, msg: "Önce giriş yapmalısın".into() }) };
    call(api, "/v1/game/launch", Some(&s.token), json!({ "server": server, "client": client_info() })).await?;
    Ok(s)
}
