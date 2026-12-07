//! 应用更新：手动检查 GitHub 正式 Release，下载当前系统的 NSIS 安装包并打开安装。
//! 只支持 Windows；其他平台命令返回不可用的提示。
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use tauri::AppHandle;

const REPO_API: &str = "https://api.github.com/repos/smanx/ScrcpyDesk/releases/latest";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current: String,
    pub latest: String,
    pub release_name: String,
    pub notes: String,
    pub asset_name: String,
    pub download_url: String,
    pub error: String,
}

impl UpdateInfo {
    fn err(msg: impl Into<String>) -> Self {
        UpdateInfo {
            available: false,
            current: String::new(),
            latest: String::new(),
            release_name: String::new(),
            notes: String::new(),
            asset_name: String::new(),
            download_url: String::new(),
            error: msg.into(),
        }
    }
}

#[cfg(target_os = "windows")]
fn is_windows() -> bool { true }
#[cfg(not(target_os = "windows"))]
fn is_windows() -> bool { false }

/// 解析语义化版本 a.b.c（忽略 -dev 等后缀），返回可比较的整数
fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let base = s.trim().trim_start_matches('v').split('-').next().unwrap_or("");
    let mut it = base.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().unwrap_or("0").parse().ok()?;
    let c = it.next().unwrap_or("0").parse().ok()?;
    Some((a, b, c))
}

fn current_version(app: &AppHandle) -> String {
    crate::get_app_version(app.clone())
}

/// 手动检查最新 Release（只查正式版：GitHub /releases/latest 自动排除 prerelease/draft）
pub async fn check_update(app: AppHandle) -> UpdateInfo {
    if !is_windows() {
        return UpdateInfo::err("自动更新目前仅支持 Windows");
    }
    let current = current_version(&app);
    let client = match reqwest::Client::builder()
        .user_agent("ScrcpyDesk-Updater")
        .timeout(std::time::Duration::from_secs(15))
        .build()
    {
        Ok(c) => c,
        Err(e) => return UpdateInfo::err(format!("创建 HTTP 客户端失败: {}", e)),
    };

    let resp = match client.get(REPO_API).send().await {
        Ok(r) => r,
        Err(e) => return UpdateInfo::err(format!("检查更新失败: {}", e)),
    };
    if !resp.status().is_success() {
        return UpdateInfo::err(format!("GitHub 返回 {}", resp.status().as_u16()));
    }
    let data: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => return UpdateInfo::err(format!("解析响应失败: {}", e)),
    };
    // /releases/latest 只返回正式版，天然排除 prerelease/draft
    let tag = data.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
    let latest = tag.trim_start_matches('v').to_string();
    if latest.is_empty() {
        return UpdateInfo::err("未找到正式 Release");
    }

    let available = match (parse_version(&current), parse_version(&latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    };

    // 匹配当前系统架构的 NSIS exe
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let suffix = format!("_{}-setup.exe", arch);
    let asset = (data.get("assets").and_then(|v| v.as_array()))
        .and_then(|arr| {
            arr.iter().find(|a| {
                a.get("name")
                    .and_then(|n| n.as_str())
                    .map(|n| n.ends_with(&suffix))
                    .unwrap_or(false)
            })
        });
    let (asset_name, download_url) = match asset {
        Some(a) => (
            a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            a.get("browser_download_url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        ),
        None => return UpdateInfo::err(format!("未找到 {} 架构的安装包", arch)),
    };

    UpdateInfo {
        available,
        current,
        latest,
        release_name: data.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        notes: data.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        asset_name,
        download_url,
        error: String::new(),
    }
}

/// 下载安装包并打开系统安装程序
pub async fn download_and_install(app: AppHandle, url: String, file_name: String) -> Result<String, String> {
    if !is_windows() {
        return Err("自动更新目前仅支持 Windows".into());
    }
    if url.is_empty() {
        return Err("下载地址为空".into());
    }
    let client = reqwest::Client::builder()
        .user_agent("ScrcpyDesk-Updater")
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(&url).send().await.map_err(|e| format!("下载失败: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("下载返回 {}", resp.status().as_u16()));
    }
    let bytes = resp.bytes().await.map_err(|e| format!("读取下载内容失败: {}", e))?;

    let dir = std::env::temp_dir().join("scrcpydesk-updates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path: PathBuf = dir.join(&file_name);
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;

    // 用系统默认方式打开安装包（ShellExecute open）
    let status = Command::new("cmd")
        .args(["/C", "start", "", &path.to_string_lossy()])
        .spawn()
        .map_err(|e| format!("打开安装程序失败: {}", e))?;
    drop(status);

    crate::debug_log(&app, &format!("updater downloaded {} ({} bytes) to {:?}, launching installer", file_name, bytes.len(), path));
    Ok(path.to_string_lossy().to_string())
}
