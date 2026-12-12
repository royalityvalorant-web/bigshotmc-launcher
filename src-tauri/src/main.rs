#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bigshot_core::{self as core, Dirs, Progress, Report};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

// ===== BURAYI KENDİ SUNUCUNA GÖRE DEĞİŞTİR =====
const SERVER: &str = "play.bigshotmc.net"; // sunucu adresi (IP veya alan adı[:port])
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
fn play(app: AppHandle, name: String, fullscreen: bool) -> Result<(), String> {
    let d = dirs(&app)?;
    core::play(&d, &name, SERVER, fullscreen).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn server_status() -> Result<serde_json::Value, String> {
    core::server_status(SERVER).await.map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![status, setup, play, server_status])
        .run(tauri::generate_context!())
        .expect("BigShotMC Launcher başlatılamadı");
}
