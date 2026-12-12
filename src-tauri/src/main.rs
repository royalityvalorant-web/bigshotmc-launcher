#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bigshot_core::{self as core, Dirs, LaunchOpts, Progress, Report};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

// ===== BURAYI KENDİ SUNUCUNA GÖRE DEĞİŞTİR =====
const SERVER: &str = "bigshotmc.com"; // sunucu adresi (IP veya alan adı[:port])
// Haberler: GitHub'daki news.json dosyasından okunur. Dosyayı düzenleyince launcher'da görünür.
const NEWS_URL: &str = "https://raw.githubusercontent.com/royalityvalorant-web/bigshotmc-launcher/main/news.json";
// ===============================================

fn dirs(app: &AppHandle) -> Result<Dirs, String> {
    let root = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(Dirs::new(&root))
}

#[derive(Serialize)]
struct Status {
    ready: bool,
    server: &'static str,
}

#[tauri::command]
async fn status(app: AppHandle) -> Result<Status, String> {
    let d = dirs(&app)?;
    Ok(Status { ready: core::is_ready(&d).await, server: SERVER })
}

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
fn play(app: AppHandle, name: String, opts: LaunchOpts) -> Result<(), String> {
    let d = dirs(&app)?;
    core::play(&d, &name, SERVER, &opts).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn news() -> Result<serde_json::Value, String> {
    core::fetch_json(NEWS_URL).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn open_folder(app: AppHandle) -> Result<(), String> {
    let d = dirs(&app)?;
    std::fs::create_dir_all(&d.instance).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let prog = "explorer";
    #[cfg(target_os = "macos")]
    let prog = "open";
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let prog = "xdg-open";
    std::process::Command::new(prog).arg(&d.instance).spawn().map_err(|e| e.to_string())?;
    Ok(())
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
fn quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
async fn server_status() -> Result<serde_json::Value, String> {
    core::server_status(SERVER).await.map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![status, setup, play, news, open_folder, repair, about, quit, server_status])
        .run(tauri::generate_context!())
        .expect("BigShotMC Launcher başlatılamadı");
}
