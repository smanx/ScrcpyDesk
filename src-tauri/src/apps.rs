use crate::{adb, config};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use tauri::AppHandle;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub label: String,
    pub package: String,
}

fn cache_path(app: &AppHandle, serial: &str) -> std::path::PathBuf {
    let safe: String = serial
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    config::data_dir(app).join(format!("apps_{}.json", safe))
}

/// 同步读取磁盘缓存（毫秒级），无缓存时返回 None
pub fn read_cache(app: &AppHandle, serial: &str) -> Option<Vec<AppEntry>> {
    fs::read_to_string(cache_path(app, serial))
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<AppEntry>>(&text).ok())
}

pub fn list_apps(app: &AppHandle, scrcpy: &Path, serial: &str) -> Result<Vec<AppEntry>, String> {
    let output = adb::run_output(scrcpy, &["-s", serial, "--list-apps"]);
    let mut apps = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if !line.starts_with('-') {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            continue;
        }
        let package = tokens[tokens.len() - 1].to_string();
        if !package.contains('.') {
            continue;
        }
        let label = tokens[1..tokens.len() - 1].join(" ");
        let label = if label.is_empty() { package.clone() } else { label };
        apps.push(AppEntry { label, package });
    }

    let path = cache_path(app, serial);
    if apps.is_empty() {
        if let Some(cached) = read_cache(app, serial) {
            return Ok(cached);
        }
        return Err("未获取到应用列表。请确认设备已连接且 USB 调试已授权。".into());
    }

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&apps) {
        let _ = fs::write(path, text);
    }
    Ok(apps)
}
