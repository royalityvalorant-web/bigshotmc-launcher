#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod rpc;

use bigshot_core::{self as core, Dirs, LaunchOpts, Progress, Report};
use rpc::{Presence, Rpc};
use serde::Serialize;
use std::{
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, State};

// ===== BURAYI KENDİNE GÖRE DEĞİŞTİR =====
const SERVER: &str = "bigshotmc.com"; // oyun sunucusu adresi
// Hesap sistemi (kayıt/giriş). API hazır olana kadar false: oyuncu sadece nick yazıp oynar.
// API hazır olunca true yap; sözleşme için API_SPEC.md'ye bak.
const ACCOUNTS: bool = false;
const API_BASE: &str = "https://api.nta.llc"; // kayıt/giriş API'si (HTTPS zorunlu)
const SITE: &str = "bigshotmc.com"; // Discord'da ikinci satırda görünür
const PLAYING_TEXT: &str = "BigShotMC Sunucusunda oynuyor!"; // Discord'da üçüncü satır
// Discord Developer Portal'dan oluşturduğun uygulamanın "Application ID" değeri.
// Boş bırakırsan Discord durumu kapalı olur. Rehber: README.md → "Discord durumu"
const DISCORD_APP_ID: &str = "1581354569705984184";
// Haberler: GitHub'daki news.json dosyasından okunur.
const NEWS_URL: &str = "https://raw.githubusercontent.com/royalityvalorant-web/bigshotmc-launcher/main/news.json";
// =========================================

/// Arayüzün açabileceği bağlantılar (başka adres açılmaz).
const LINKS: [&str; 4] = [
    "https://www.minecraft.net/",
    "https://github.com/horizon-rust/horizon",
    "https://www.gnu.org/licenses/lgpl-3.0",
    "https://www.gnu.org/licenses/lgpl-3.0.html",
];

fn dirs(app: &AppHandle) -> Result<Dirs, String> {
    let root = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(Dirs::new(&root))
}

#[derive(Serialize)]
struct Status {
    ready: bool,
    server: &'static str,
    accounts: bool,
}

#[derive(Serialize)]
struct User {
    username: String,
}

#[tauri::command]
async fn status(app: AppHandle) -> Result<Status, String> {
    let d = dirs(&app)?;
    Ok(Status { ready: core::is_ready(&d).await, server: SERVER, accounts: ACCOUNTS })
}

// ---------- hesap ----------

#[tauri::command]
async fn auth_restore(app: AppHandle) -> Result<Option<User>, String> {
    let d = dirs(&app)?;
    let s = core::auth::restore(API_BASE, &d).await.map_err(|e| e.to_string())?;
    Ok(s.map(|s| User { username: s.username }))
}

#[tauri::command]
async fn auth_login(app: AppHandle, username: String, password: String) -> Result<User, String> {
    let d = dirs(&app)?;
    let s = core::auth::login(API_BASE, &d, username.trim(), &password).await.map_err(|e| e.to_string())?;
    Ok(User { username: s.username })
}

#[tauri::command]
async fn auth_register(app: AppHandle, username: String, email: String, password: String) -> Result<User, String> {
    if !core::valid_name(username.trim()) {
        return Err("Kullanıcı adı 3-16 karakter olmalı (harf, rakam, _)".into());
    }
    let d = dirs(&app)?;
    let s = core::auth::register(API_BASE, &d, username.trim(), email.trim(), &password).await.map_err(|e| e.to_string())?;
    Ok(User { username: s.username })
}

#[tauri::command]
async fn auth_logout(app: AppHandle) -> Result<(), String> {
    let d = dirs(&app)?;
    core::auth::logout(API_BASE, &d).await;
    Ok(())
}

// ---------- oyun ----------

#[tauri::command]
async fn setup(app: AppHandle) -> Result<(), String> {
    let d = dirs(&app)?;
    let a = app.clone();
    let report: Report = Arc::new(move |p: Progress| {
        let _ = a.emit("progress", p);
    });
    core::setup(&d, &report).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn play(app: AppHandle, rpc: State<'_, Rpc>, name: Option<String>, opts: LaunchOpts) -> Result<(), String> {
    let d = dirs(&app)?;
    // Hesap sistemi açıksa: API'ye "bu kullanıcı giriyor" de, reddederse oyun açılmaz, oyuncu adı hesaptan gelir.
    // Kapalıysa: oyuncunun yazdığı nick kullanılır.
    let player = if ACCOUNTS {
        core::auth::announce_launch(API_BASE, &d, SERVER).await.map_err(|e| e.to_string())?.username
    } else {
        let n = name.unwrap_or_default().trim().to_string();
        if !core::valid_name(&n) {
            return Err("Oyuncu adı 3-16 karakter olmalı (harf, rakam, _)".into());
        }
        n
    };
    let mut child = core::play(&d, &player, SERVER, &opts).map_err(|e| format!("{e:#}"))?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|t| t.as_secs() as i64).unwrap_or(0);
    rpc.set(Presence::Playing(now));
    // 3) Oyun kapanana kadar izle: Discord durumunu sıfırla, arayüze haber ver.
    let (rpc2, app2, started) = (rpc.inner().clone(), app.clone(), Instant::now());
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        rpc2.set(Presence::Idle);
        let tail = core::log_tail(&d, 15);
        let _ = app2.emit("game-exit", serde_json::json!({ "code": code, "secs": started.elapsed().as_secs(), "tail": tail }));
    });
    Ok(())
}

#[tauri::command]
fn minimize(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
    }
}

#[tauri::command]
fn rpc_enable(rpc: State<'_, Rpc>, on: bool) {
    rpc.enable(on);
}

// ---------- yardımcılar ----------

#[tauri::command]
async fn news() -> Result<serde_json::Value, String> {
    core::fetch_json(NEWS_URL).await.map_err(|e| e.to_string())
}

fn open_with_system(target: &std::ffi::OsStr, url: bool) -> Result<(), String> {
    #[cfg(windows)]
    let mut cmd = if url {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new("explorer")
    };
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let mut cmd = std::process::Command::new("xdg-open");
    let _ = url;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.arg(target).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn open_folder(app: AppHandle) -> Result<(), String> {
    let d = dirs(&app)?;
    std::fs::create_dir_all(&d.instance).map_err(|e| e.to_string())?;
    open_with_system(d.instance.as_os_str(), false)
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !LINKS.iter().any(|l| url.starts_with(l)) {
        return Err("Bu adres açılamaz".into());
    }
    open_with_system(std::ffi::OsStr::new(&url), true)
}

#[tauri::command]
fn repair(app: AppHandle) -> Result<(), String> {
    let d = dirs(&app)?;
    core::repair(&d).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
fn about(app: AppHandle) -> Result<serde_json::Value, String> {
    let d = dirs(&app)?;
    Ok(serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "path": d.root.to_string_lossy() }))
}

#[tauri::command]
async fn server_status() -> Result<serde_json::Value, String> {
    core::server_status(SERVER).await.map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .manage(Rpc::start(DISCORD_APP_ID, SITE, PLAYING_TEXT))
        .invoke_handler(tauri::generate_handler![
            status, auth_restore, auth_login, auth_register, auth_logout, setup, play, minimize, rpc_enable,
            news, open_folder, open_url, repair, about, server_status
        ])
        .run(tauri::generate_context!())
        .expect("BigShotMC Launcher başlatılamadı");
}
