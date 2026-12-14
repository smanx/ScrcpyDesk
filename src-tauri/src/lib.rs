mod adb;
mod ai;
mod apps;
mod config;
mod scrcpy;
mod stream;
mod updater;
mod window_focus;
mod window_rect;

use adb::{BinaryInfo, Device, InstallFlags};
use apps::AppEntry;
use config::{AppConfigStore, ConfigPatch, ConfigValues, DeviceRecord, EffectiveConfig};
use scrcpy::{CastFailure, CastRequest, SessionInfo, SessionManager};
use base64::Engine;
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Listener, Manager, State};

pub(crate) struct AppState {
    pub(crate) config: Arc<Mutex<AppConfigStore>>,
    pub(crate) sessions: Arc<SessionManager>,
    pub(crate) ai_status: Arc<Mutex<ai::AiTaskStatus>>,
}

#[derive(Debug, Clone, Serialize)]
struct DeviceInfo {
    serial: String,
    android_version: u32,
}

/// 单台设备的安装结果，供前端明确判断成功/失败
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallOutcome {
    serial: String,
    /// 批量分发时标识是哪个应用（本机 APK 安装为 None）
    #[serde(skip_serializing_if = "Option::is_none")]
    package: Option<String>,
    success: bool,
    message: String,
}

pub(crate) fn debug_log(app: &AppHandle, message: &str) {
    use std::io::Write;
    let dir = config::data_dir(app).join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("debug.log"))
    {
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let _ = writeln!(file, "{} {}", millis, message);
    }
}

fn cast_error(failure: CastFailure) -> String {
    serde_json::to_string(&failure).unwrap_or_else(|_| failure.summary.clone())
}

async fn blocking<F, R>(task: F) -> Result<R, String>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfigStore {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn save_config(app: AppHandle, cfg: AppConfigStore, state: State<'_, AppState>) -> Result<(), String> {
    config::save(&app, &cfg)?;
    *state.config.lock().unwrap() = cfg;
    Ok(())
}

#[tauri::command]
fn get_effective_config(
    serial: String,
    package: Option<String>,
    state: State<'_, AppState>,
) -> EffectiveConfig {
    let cfg = state.config.lock().unwrap();
    config::resolve(&cfg, &serial, package.as_deref())
}

#[tauri::command]
fn save_defaults(
    app: AppHandle,
    values: ConfigValues,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.defaults = values;
    config::save(&app, &cfg)
}

#[tauri::command]
fn save_device_config(
    app: AppHandle,
    serial: String,
    patch: ConfigPatch,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.devices.entry(serial).or_default().merge(&patch);
    config::save(&app, &cfg)
}

#[tauri::command]
fn save_app_config(
    app: AppHandle,
    serial: String,
    package: String,
    patch: ConfigPatch,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.apps.entry(serial).or_default().entry(package).or_default().merge(&patch);
    config::save(&app, &cfg)
}

#[tauri::command]
fn clear_device_config(
    app: AppHandle,
    serial: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.devices.remove(&serial);
    config::save(&app, &cfg)
}

#[tauri::command]
fn clear_app_config(
    app: AppHandle,
    serial: String,
    package: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    if let Some(apps) = cfg.apps.get_mut(&serial) {
        apps.remove(&package);
        if apps.is_empty() {
            cfg.apps.remove(&serial);
        }
    }
    config::save(&app, &cfg)
}

#[tauri::command]
fn toggle_star(
    app: AppHandle,
    serial: String,
    package: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let mut cfg = state.config.lock().unwrap();
    let list = cfg.starred.entry(serial).or_default();
    if let Some(index) = list.iter().position(|p| p == &package) {
        list.remove(index);
    } else {
        list.push(package);
    }
    let stars = list.clone();
    config::save(&app, &cfg)?;
    Ok(stars)
}

/// 记录最近运行的应用：同一设备下去重、最新置顶，最多保留 30 个。
#[tauri::command]
fn record_recent_app(
    app: AppHandle,
    serial: String,
    package: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    const MAX_RECENT: usize = 30;
    if package.trim().is_empty() {
        return Ok(state.config.lock().unwrap().recent_apps.get(&serial).cloned().unwrap_or_default());
    }
    let mut cfg = state.config.lock().unwrap();
    let list = cfg.recent_apps.entry(serial).or_default();
    list.retain(|p| p != &package);
    list.insert(0, package);
    if list.len() > MAX_RECENT {
        list.truncate(MAX_RECENT);
    }
    let result = list.clone();
    config::save(&app, &cfg)?;
    Ok(result)
}

/// 从最近运行列表中移除单个应用。
#[tauri::command]
fn remove_recent_app(
    app: AppHandle,
    serial: String,
    package: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let mut cfg = state.config.lock().unwrap();
    let list = cfg.recent_apps.entry(serial).or_default();
    list.retain(|p| p != &package);
    let result = list.clone();
    config::save(&app, &cfg)?;
    Ok(result)
}

/// 清空指定设备的最近运行列表。
#[tauri::command]
fn clear_recent_apps(
    app: AppHandle,
    serial: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.recent_apps.remove(&serial);
    config::save(&app, &cfg)
}

#[tauri::command]
async fn get_binary_info(app: AppHandle, state: State<'_, AppState>) -> Result<BinaryInfo, String> {
    let config = state.config.clone();
    blocking(move || {
        let cfg = config.lock().unwrap();
        adb::binary_info(&app, &cfg.adb_path, &cfg.scrcpy_path)
    })
    .await
}

#[tauri::command]
async fn list_devices(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<Device>, String> {
    debug_log(&app, "list_devices START");
    let config = state.config.clone();
    let log_app = app.clone();
    let result = blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            Err("未找到 adb。请在设置中指定路径，或运行 npm run binaries。".into())
        } else {
            let all_devices = adb::list_devices(&path);
            let mut cfg = config.lock().unwrap();
            // 用户移除过的设备：既不写回历史，也不返回给前端展示
            let devices: Vec<Device> = all_devices
                .into_iter()
                .filter(|device| !cfg.removed_devices.contains(&device.serial))
                .collect();
            for device in &devices {
                if let Some(record) = cfg.device_history.iter_mut().find(|r| r.serial == device.serial) {
                    record.name = device.name.clone();
                    record.transport = device.transport.clone();
                } else {
                    cfg.device_history.push(DeviceRecord {
                        serial: device.serial.clone(),
                        name: device.name.clone(),
                        transport: device.transport.clone(),
                    });
                }
            }
            let _ = config::save(&app, &cfg);
            Ok(devices)
        }
    })
    .await;
    debug_log(&log_app, "list_devices END");
    result?
}

#[tauri::command]
fn log_cast_event(app: AppHandle, message: String) {
    log_cast_event_inner(app, message)
}

pub(crate) fn log_cast_event_inner(app: AppHandle, message: String) {
    let dir = config::data_dir(&app).join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("app-events.log"))
    {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "{} {}", secs, message);
    }
}

#[tauri::command]
async fn get_power_state(
    app: AppHandle,
    serial: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            Ok("unknown".into())
        } else {
            Ok(adb::power_state(&path, &serial))
        }
    })
    .await?
}

#[tauri::command]
async fn force_stop_app(
    app: AppHandle,
    serial: String,
    package: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        adb::force_stop_app(&path, &serial, &package)
    })
    .await?
}

pub(crate) fn focus_session_inner(pid: u32) -> Result<bool, String> {
    Ok(window_focus::focus_pid(pid))
}

#[tauri::command]
fn focus_session(pid: u32) -> bool {
    focus_session_inner(pid).unwrap_or(false)
}

#[tauri::command]
async fn connect_local_emulators(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    debug_log(&app, "connect_local_emulators START");
    let config = state.config.clone();
    let log_app = app.clone();
    let result = blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Vec::new();
        }
        adb::connect_local_emulators(&path)
    })
    .await;
    debug_log(&log_app, "connect_local_emulators END");
    result
}

#[tauri::command]
async fn lock_device(app: AppHandle, serial: String, state: State<'_, AppState>) -> Result<(), String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        adb::lock_device(&path, &serial)
    })
    .await?
}

/// 点亮屏幕（幂等）
#[tauri::command]
async fn set_screen_on(app: AppHandle, serial: String, state: State<'_, AppState>) -> Result<(), String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        adb::set_screen_on(&path, &serial)
    })
    .await?
}

/// 熄灭屏幕（幂等）
#[tauri::command]
async fn set_screen_off_cmd(app: AppHandle, serial: String, state: State<'_, AppState>) -> Result<(), String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        adb::set_screen_off(&path, &serial)
    })
    .await?
}

/// 移除设备：断开 adb 连接并从历史记录中删除
#[tauri::command]
async fn remove_device(
    app: AppHandle,
    serial: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        // 网络地址才需要 adb disconnect
        if serial.contains(':') && !path.as_os_str().is_empty() {
            adb::disconnect(&path, &serial);
        }
        let mut cfg = config.lock().unwrap();
        cfg.device_history.retain(|r| r.serial != serial);
        cfg.wifi_history.retain(|ip| ip != &serial);
        // 只有网络设备（IP:端口）加入永久黑名单；USB 设备物理连着，刷新应能重新发现
        if serial.contains(':') && !cfg.removed_devices.contains(&serial) {
            cfg.removed_devices.push(serial.clone());
        }
        let _ = config::save(&app, &cfg);
        Ok(())
    })
    .await?
}

/// 恢复已移除的设备：从黑名单移除并重新加入历史
#[tauri::command]
async fn restore_device(
    app: AppHandle,
    serial: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let config = state.config.clone();
    blocking(move || {
        let mut cfg = config.lock().unwrap();
        cfg.removed_devices.retain(|s| s != &serial);
        if !cfg.device_history.iter().any(|r| r.serial == serial) {
            cfg.device_history.push(DeviceRecord {
                serial: serial.clone(),
                name: serial.clone(),
                transport: if serial.contains(':') { "wifi".into() } else { "usb".into() },
            });
        }
        let _ = config::save(&app, &cfg);
        Ok(())
    })
    .await?
}

#[tauri::command]
async fn pair_device(
    app: AppHandle,
    host: String,
    port: u16,
    code: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        adb::pair_device(&path, &host, port, &code)
    })
    .await?
}

/// 检测单个设备 ADB 是否在线（state == "device"）。
/// 供投屏前判断连接是否仍有效：停留在详情页过久时，网络设备可能已 offline。
#[tauri::command]
async fn is_device_online(
    serial: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Ok(false);
        }
        Ok(adb::list_devices(&path)
            .iter()
            .any(|d| d.serial == serial && d.state == "device"))
    })
    .await?
}

#[tauri::command]
async fn connect_device(
    app: AppHandle,
    ip: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        let result = adb::connect_with_timeout(&path, &ip, 8000)?;
        let lower = result.to_lowercase();
        if lower.contains("unable to connect") || lower.contains("error") {
            return Err(result);
        }
        // adb connect 返回 "connected" 不代表真的连上了（设备可能立刻掉线）。
        // 用 adb devices 确认设备确实在线，避免"提示成功但列表里没有"。
        let online = adb::list_devices(&path)
            .iter()
            .any(|d| d.serial == ip && d.state == "device");
        if !online {
            return Err(format!("连接未生效，设备未在线。请确认设备无线调试已开启且在同一局域网。\nadb 输出: {}", result.trim()));
        }
        let mut cfg = config.lock().unwrap();
        // 用户主动重连，从移除列表里恢复
        cfg.removed_devices.retain(|s| s != &ip);
        if !cfg.wifi_history.contains(&ip) {
            cfg.wifi_history.push(ip.clone());
        }
        if !cfg.device_history.iter().any(|r| r.serial == ip) {
            cfg.device_history.push(DeviceRecord {
                serial: ip.clone(),
                name: ip.clone(),
                transport: "wifi".into(),
            });
        }
        let _ = config::save(&app, &cfg);
        Ok(result)
    })
    .await?
}

#[tauri::command]
async fn enable_wifi_device(
    app: AppHandle,
    serial: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        adb::enable_wifi(&path, &serial)
    })
    .await?
}

#[tauri::command]
async fn get_device_info(
    app: AppHandle,
    serial: String,
    state: State<'_, AppState>,
) -> Result<DeviceInfo, String> {
    let config = state.config.clone();
    blocking(move || {
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        Ok(DeviceInfo {
            serial: serial.clone(),
            android_version: adb::android_version(&path, &serial),
        })
    })
    .await?
}

#[tauri::command]
fn list_apps_cached(app: AppHandle, serial: String) -> Vec<AppEntry> {
    apps::read_cache(&app, &serial).unwrap_or_default()
}

#[tauri::command]
async fn list_apps(app: AppHandle, serial: String, state: State<'_, AppState>) -> Result<Vec<AppEntry>, String> {
    let config = state.config.clone();
    blocking(move || {
        let scrcpy = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "scrcpy", &cfg.scrcpy_path)
        };
        if scrcpy.as_os_str().is_empty() {
            return Err("未找到 scrcpy。请运行 npm run binaries 或在设置中指定路径。".into());
        }
        apps::list_apps(&app, &scrcpy, &serial)
    })
    .await?
}

/// 执行一组屏幕/锁屏操作（连接后 / 断开时通用）
/// screen: none/on/off；lock: none/lock/unlock；二者互斥由配置层保证（单选）。
/// 每个操作都带状态判断（幂等），delay 为执行前统一延迟（毫秒）。
fn run_screen_lock_actions(
    adb: &std::path::Path,
    serial: &str,
    delay_ms: u64,
    screen: &str,
    lock: &str,
    tag: &str,
) -> Vec<String> {
    use std::time::Duration;
    let mut results = Vec::new();
    if delay_ms > 0 {
        std::thread::sleep(Duration::from_millis(delay_ms.min(60000)));
    }
    match screen {
        "on" => match adb::ensure_screen_on(adb, serial) {
            Ok(r) => results.push(format!("{} screen on: {}", tag, r)),
            Err(e) => results.push(format!("{} screen on failed: {}", tag, e)),
        },
        "off" => match adb::ensure_screen_off(adb, serial) {
            Ok(r) => results.push(format!("{} screen off: {}", tag, r)),
            Err(e) => results.push(format!("{} screen off failed: {}", tag, e)),
        },
        _ => {}
    }
    match lock {
        "lock" => match adb::ensure_locked(adb, serial) {
            Ok(r) => results.push(format!("{} lock: {}", tag, r)),
            Err(e) => results.push(format!("{} lock failed: {}", tag, e)),
        },
        "unlock" => match adb::ensure_unlocked(adb, serial) {
            Ok(r) => results.push(format!("{} unlock: {}", tag, r)),
            Err(e) => results.push(format!("{} unlock failed: {}", tag, e)),
        },
        _ => {}
    }
    results
}

/// 连接后操作命令：读生效配置，执行延迟 + 屏幕/锁屏操作
/// 由前端在 start_cast 返回成功后调用，不阻塞连接命令本身。
#[tauri::command]
async fn apply_after_connect_actions(
    serial: String,
    package: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let config = state.config.clone();
    blocking(move || {
        let (adb_path, eff) = {
            let cfg = config.lock().unwrap();
            let eff = config::resolve(&cfg, &serial, package.as_deref());
            (adb::resolve(&app, "adb", &cfg.adb_path), eff)
        };
        if adb_path.as_os_str().is_empty() {
            return Ok(vec![]);
        }
        let v = &eff.values;
        Ok(run_screen_lock_actions(
            &adb_path, &serial, v.after_connect_delay,
            &v.after_connect_screen, &v.after_connect_lock, "after-connect",
        ))
    }).await?
}

/// 断开时操作命令：读生效配置，执行延迟 + 屏幕/锁屏操作
#[tauri::command]
async fn apply_disconnect_actions(
    serial: String,
    package: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let config = state.config.clone();
    blocking(move || {
        let (adb_path, eff) = {
            let cfg = config.lock().unwrap();
            let eff = config::resolve(&cfg, &serial, package.as_deref());
            (adb::resolve(&app, "adb", &cfg.adb_path), eff)
        };
        if adb_path.as_os_str().is_empty() {
            return Ok(vec![]);
        }
        let v = &eff.values;
        Ok(run_screen_lock_actions(
            &adb_path, &serial, v.disconnect_delay,
            &v.disconnect_screen, &v.disconnect_lock, "disconnect",
        ))
    }).await?
}

pub(crate) async fn start_cast_inner(
    app: AppHandle,
    req: CastRequest,
    config: Arc<Mutex<AppConfigStore>>,
    sessions: Arc<SessionManager>,
) -> Result<SessionInfo, String> {
    blocking(move || {
        let (mut effective, scrcpy, info, adb_bin) = {
            let cfg = config.lock().unwrap();
            let effective = config::resolve(&cfg, &req.serial, req.app.as_deref());
            let scrcpy = adb::resolve(&app, "scrcpy", &cfg.scrcpy_path);
            let info = adb::binary_info(&app, &cfg.adb_path, &cfg.scrcpy_path);
            let adb_bin = adb::resolve(&app, "adb", &cfg.adb_path);
            (effective, scrcpy, info, adb_bin)
        };
        // AI 任务目标级参数覆盖（优先级高于设备/应用配置）
        if let Some(ref patch) = req.config_override {
            let mut sources = std::collections::HashMap::new();
            patch.apply(&mut effective.values, "task", &mut sources);
        }
        let values = &effective.values;

        if scrcpy.as_os_str().is_empty() {
            return Err(cast_error(CastFailure::new("spawn", "未找到 scrcpy", "请运行 npm run binaries 或在设置中指定路径。")));
        }
        if req.mode == "extended" && adb::version_major(&info.scrcpy_version) < 3 {
            return Err(cast_error(CastFailure::new("validation", "版本过低", "扩展投屏需要 scrcpy 3.0 或以上版本，请更新二进制。")));
        }
        if !adb_bin.as_os_str().is_empty() {
            let version = adb::android_version(&adb_bin, &req.serial);
            if values.audio_mode == "both" && version != 0 && version < 13 {
                return Err(cast_error(CastFailure::new("validation", "系统版本不支持", "两端同时发声需要 Android 13 或以上版本。")));
            }
            if values.audio_mode == "computer" && version != 0 && version < 11 {
                return Err(cast_error(CastFailure::new("validation", "系统版本不支持", "该设备无法捕获音频，请选择「只在手机发声」。")));
            }
        }

        // 扩展投屏：先把目标 App 加入 deviceidle 白名单，防止 Android/厂商省电策略冻结它
        if req.mode == "extended" {
            if let Some(pkg) = &req.app {
                if !pkg.trim().is_empty() && !adb_bin.as_os_str().is_empty() {
                    let _ = adb::whitelist_app(&adb_bin, &req.serial, pkg);
                }
            }
        }

        let mut session = sessions
            .start(&app, &scrcpy, &req, values)
            .map_err(cast_error)?;
        {
            let mut cfg = config.lock().unwrap();
            cfg.last_device = req.serial.clone();
            let _ = config::save(&app, &cfg);
        }
        session.running = true;
        Ok(session)
    })
    .await?
}

#[tauri::command]
async fn start_cast(
    app: AppHandle,
    req: CastRequest,
    state: State<'_, AppState>,
) -> Result<SessionInfo, String> {
    start_cast_inner(app, req, state.config.clone(), state.sessions.clone()).await
}

#[tauri::command]
async fn stop_cast(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let sessions = state.sessions.clone();
    blocking(move || sessions.stop(&id)).await?
}

#[tauri::command]
fn list_sessions(state: State<'_, AppState>) -> Vec<SessionInfo> {
    state.sessions.list()
}

#[tauri::command]
fn get_controller_prefs(state: State<'_, AppState>) -> (Option<(i32, i32)>, bool) {
    let cfg = state.config.lock().unwrap();
    (cfg.controller_pos, cfg.controller_expanded)
}

#[tauri::command]
fn show_controller(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("controller") {
        // 不置顶：作为投屏窗口的 owned window，只在 owner 之上，
        // owner 被其它窗口遮挡时也跟着被遮挡，owner 最小化时自动隐藏。
        let _ = win.set_always_on_top(false);
        win.show().map_err(|e| e.to_string())?;
        // 用 Tauri 原生句柄绑定 owner（不依赖窗口标题，HTML <title> 会覆盖 conf 标题）
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = win.hwnd() {
            window_rect::bind_controller_owner(hwnd.0 as isize);
        }
    }
    Ok(())
}

#[tauri::command]
fn auto_hide_controller(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("controller") {
        win.hide().map_err(|e| e.to_string())?;
    }
    // 不解绑 owner：投屏窗口最小化/恢复的隐藏显示交给 owned window 原生行为。
    // 这里只在投屏会话真正结束时调用；下次 show_controller 会重新绑定（scrcpy HWND 每次投屏都会变）。
    Ok(())
}

/// 查询投屏窗口是否最小化：最小化时前端应跳过定位（不主动 hide，交给 owned window）。
#[tauri::command]
fn is_scrcpy_minimized() -> bool {
    window_rect::scrcpy_minimized()
}

/// 悬浮控制窗口当前是否可见（供最小化恢复后的兜底显示判断）。
#[tauri::command]
fn is_controller_visible(app: AppHandle) -> bool {
    app.get_webview_window("controller")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

#[tauri::command]
fn set_controller_position(app: AppHandle, x: i32, y: i32) -> Result<(), String> {
    if x <= -10000 || y <= -10000 {
        return Ok(());
    }
    if let Some(win) = app.get_webview_window("controller") {
        win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn resize_controller(app: AppHandle, width: u32, height: u32) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("controller") {
        win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
            width as f64,
            height as f64,
        )))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn save_controller_position(
    app: AppHandle,
    x: i32,
    y: i32,
    expanded: bool,
    tab: String,
    edge: Option<String>,
    edge_offset: Option<i32>,
    thickness: Option<u32>,
    level: Option<u8>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.controller_pos = Some((x, y));
    cfg.controller_expanded = expanded;
    cfg.controller_tab = tab;
    if let Some(e) = edge { cfg.controller_edge = e; }
    if let Some(o) = edge_offset { cfg.controller_edge_offset = o; }
    if let Some(t) = thickness { cfg.controller_bar_thickness = t; }
    if let Some(l) = level { cfg.controller_level = l.min(2); }
    config::save(&app, &cfg)
}

#[tauri::command]
async fn send_key_event(
    id: String,
    code: u32,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let session = sessions
            .get(&id)
            .ok_or_else(|| "会话不存在或已结束".to_string())?;
        debug_log(
            &app,
            &format!(
                "send_key_event id={} code={} display={:?}",
                id, code, session.display_id
            ),
        );
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        adb::send_keyevent(&path, &session.serial, code, session.display_id)
    })
    .await?
}

#[tauri::command]
async fn send_key_combination(
    id: String,
    keys: Vec<u32>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let session = sessions
            .get(&id)
            .ok_or_else(|| "会话不存在或已结束".to_string())?;
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        adb::send_keycombination(&path, &session.serial, &keys, session.display_id)
    })
    .await?
}

// ── ADBKeyboard：中文等 Unicode 输入 ──

/// 检测当前会话设备是否装了 ADBKeyboard
#[tauri::command]
async fn check_adbkeyboard(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let session = sessions
            .get(&id)
            .ok_or_else(|| "会话不存在或已结束".to_string())?;
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        Ok(adb::has_adbkeyboard(&path, &session.serial))
    })
    .await?
}

/// 安装内置 ADBKeyboard 并启用，返回切换前的输入法
#[tauri::command]
async fn setup_adbkeyboard(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let session = sessions
            .get(&id)
            .ok_or_else(|| "会话不存在或已结束".to_string())?;
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        if !adb::has_adbkeyboard(&path, &session.serial) {
            let apk = app
                .path()
                .resolve("resources/ADBKeyboard.apk", tauri::path::BaseDirectory::Resource)
                .map_err(|e| format!("找不到内置输入法 APK: {}", e))?;
            adb::install_adbkeyboard(&path, &session.serial, &apk)?;
        }
        adb::enable_adbkeyboard(&path, &session.serial)
    })
    .await?
}

/// 恢复原输入法
#[tauri::command]
async fn restore_ime(
    id: String,
    ime: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let session = sessions
            .get(&id)
            .ok_or_else(|| "会话不存在或已结束".to_string())?;
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        adb::restore_ime(&path, &session.serial, &ime)
    })
    .await?
}

/// 通过 ADBKeyboard 发送中文文本
#[tauri::command]
async fn adb_input_text(
    id: String,
    text: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let session = sessions
            .get(&id)
            .ok_or_else(|| "会话不存在或已结束".to_string())?;
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        adb::adb_input_text(&path, &session.serial, &text)
    })
    .await?
}

/// 通过 ADBKeyboard 发送带修饰键组合（如 Ctrl+A）
#[tauri::command]
async fn adb_input_meta(
    id: String,
    meta: u32,
    keycode: u32,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let session = sessions
            .get(&id)
            .ok_or_else(|| "会话不存在或已结束".to_string())?;
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        adb::adb_input_meta(&path, &session.serial, meta, keycode)
    })
    .await?
}

#[tauri::command]
async fn send_device_action(
    id: String,
    action: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let session = sessions
            .get(&id)
            .ok_or_else(|| "会话不存在或已结束".to_string())?;
        let path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        debug_log(
            &app,
            &format!("send_device_action id={} action={}", id, action),
        );
        adb::send_device_action(&path, &session.serial, &action)
    })
    .await?
}

#[tauri::command]
fn send_shortcut(
    id: String,
    shortcut: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let session = state
        .sessions
        .get(&id)
        .ok_or_else(|| "会话不存在或已结束".to_string())?;
    #[cfg(windows)]
    {
        debug_log(
            &app,
            &format!("send_shortcut id={} shortcut={} pid={}", id, shortcut, session.pid),
        );
        let sent = window_focus::send_scrcpy_shortcut(session.pid, &shortcut);
        debug_log(&app, &format!("send_shortcut result={}", sent));
        if !sent {
            return Err("无法将快捷键发送到投屏窗口".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (session, shortcut);
        Err("窗口快捷键目前仅支持 Windows".into())
    }
}

/// 从本机 APK 安装到目标设备
#[tauri::command]
async fn install_from_local(
    app: AppHandle,
    serial: String,
    paths: Vec<String>,
    flags: InstallFlags,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let config = state.config.clone();
    blocking(move || {
        let adb_path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if adb_path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        let locals: Vec<std::path::PathBuf> = paths.into_iter().map(std::path::PathBuf::from).collect();
        for path in &locals {
            if !path.exists() {
                return Err(format!("文件不存在: {}", path.display()));
            }
        }
        adb::install_apks(&adb_path, &serial, &locals, &flags)
    })
    .await?
}

/// 从源设备提取应用 APK 并安装到目标设备（可多台）
#[tauri::command]
async fn export_and_install(
    app: AppHandle,
    source_serial: String,
    package: String,
    target_serials: Vec<String>,
    flags: InstallFlags,
    state: State<'_, AppState>,
) -> Result<Vec<InstallOutcome>, String> {
    let config = state.config.clone();
    blocking(move || {
        let adb_path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if adb_path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }

        // 1) 提取源设备 APK 到本地临时目录
        let remotes = adb::apk_paths(&adb_path, &source_serial, &package)?;
        let safe_package: String = package
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let temp_dir = config::data_dir(&app)
            .join("apk-cache")
            .join(format!("{}_{}", stamp, safe_package));
        let locals = adb::pull_apks(&adb_path, &source_serial, &remotes, &temp_dir, None)?;

        // 2) 逐台安装（单台失败不影响其他台）
        let mut results = Vec::new();
        for target in &target_serials {
            match adb::install_apks(&adb_path, target, &locals, &flags) {
                Ok(message) => results.push(InstallOutcome {
                    serial: target.clone(),
                    package: None,
                    success: true,
                    message,
                }),
                Err(message) => results.push(InstallOutcome {
                    serial: target.clone(),
                    package: None,
                    success: false,
                    message,
                }),
            }
        }
        Ok(results)
    })
    .await?
}

/// 批量分发：从源设备提取多个应用，分别安装到多台目标设备（多对多）
#[tauri::command]
async fn export_and_install_batch(
    app: AppHandle,
    source_serial: String,
    packages: Vec<String>,
    target_serials: Vec<String>,
    flags: InstallFlags,
    state: State<'_, AppState>,
) -> Result<Vec<InstallOutcome>, String> {
    let config = state.config.clone();
    blocking(move || {
        let adb_path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if adb_path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }

        let mut results = Vec::new();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);

        for (pi, package) in packages.iter().enumerate() {
            // 1) 提取该应用到独立临时目录
            let remotes = match adb::apk_paths(&adb_path, &source_serial, package) {
                Ok(v) => v,
                Err(message) => {
                    // 提取失败：为每个目标记一条失败，保证结果完整
                    for target in &target_serials {
                        results.push(InstallOutcome {
                            serial: target.clone(),
                            package: Some(package.clone()),
                            success: false,
                            message: message.clone(),
                        });
                    }
                    continue;
                }
            };
            let safe_package: String = package
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
                .collect();
            let temp_dir = config::data_dir(&app)
                .join("apk-cache")
                .join(format!("{}_{}_{}", stamp, pi, safe_package));
            let locals = match adb::pull_apks(&adb_path, &source_serial, &remotes, &temp_dir, None) {
                Ok(v) => v,
                Err(message) => {
                    for target in &target_serials {
                        results.push(InstallOutcome {
                            serial: target.clone(),
                            package: Some(package.clone()),
                            success: false,
                            message: message.clone(),
                        });
                    }
                    continue;
                }
            };

            // 2) 逐台安装（单台失败不影响其他台）
            for target in &target_serials {
                match adb::install_apks(&adb_path, target, &locals, &flags) {
                    Ok(message) => results.push(InstallOutcome {
                        serial: target.clone(),
                        package: Some(package.clone()),
                        success: true,
                        message,
                    }),
                    Err(message) => results.push(InstallOutcome {
                        serial: target.clone(),
                        package: Some(package.clone()),
                        success: false,
                        message,
                    }),
                }
            }
        }
        Ok(results)
    })
    .await?
}

/// 从设备导出应用 APK 到用户选择的本地目录
#[tauri::command]
async fn export_apk_to_local(
    app: AppHandle,
    serial: String,
    package: String,
    target_dir: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let config = state.config.clone();
    blocking(move || {
        let adb_path = {
            let cfg = config.lock().unwrap();
            adb::resolve(&app, "adb", &cfg.adb_path)
        };
        if adb_path.as_os_str().is_empty() {
            return Err("未找到 adb。".into());
        }
        let remotes = adb::apk_paths(&adb_path, &serial, &package)?;
        let dir = std::path::PathBuf::from(&target_dir);
        let locals = adb::pull_apks(&adb_path, &serial, &remotes, &dir, Some(&package))?;
        Ok(locals
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect())
    })
    .await?
}

// ── AI 任务 ──

#[tauri::command]
fn get_ai_config(app: AppHandle) -> ai::AiConfig {
    ai::load_config(&app)
}

#[tauri::command]
fn save_ai_config(app: AppHandle, cfg: ai::AiConfig) -> Result<(), String> {
    ai::save_config(&app, &cfg)
}

#[tauri::command]
fn save_ai_tasks(app: AppHandle, tasks: Vec<ai::AiTask>) -> Result<ai::AiConfig, String> {
    ai::save_tasks(&app, tasks)
}

/// 返回应用展示版本号：优先读打包内置的 version-display.txt（可含 -dev 等后缀），
/// 回退到 tauri.conf.json 编译时注入的版本。
#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    use tauri::path::BaseDirectory;
    use tauri::Manager;
    if let Ok(path) = app.path().resolve("version-display.txt", BaseDirectory::Resource) {
        if let Ok(text) = std::fs::read_to_string(path) {
            let v = text.trim();
            if !v.is_empty() {
                return v.to_string();
            }
        }
    }
    app.package_info().version.to_string()
}

/// 返回控制端主显示器的本地 PPI（供 PPI/DPI 配置提示）
/// 悬浮球三个级别的目标逻辑尺寸（宽, 高）：0=球 1=常用(4列1行) 2=全部(8列4行)。
/// 展开面板会把所有按钮一次性铺满、无滚动；实际尺寸会被 clamp 到投屏窗口内。
/// 整体按面积 ~75% 缩小（线性系数 √0.75≈0.866）。
fn bubble_size(level: u8) -> (f64, f64) {
    match level {
        0 => (48.0, 48.0),
        1 => (211.0, 68.0),
        _ => (398.0, 201.0),
    }
}

/// 把悬浮导航条定位到投屏窗口内部。desired_x/y 为期望的左上角（物理像素），
/// 会 clamp 到投屏窗口矩形内，保证整条不越界；找不到投屏窗口时回退到主窗口。
/// level: 0=悬浮球 1=常用 2=全部。返回实际物理几何 {x,y,w,h}。
#[tauri::command]
fn place_controller_bubble(
    app: AppHandle,
    desired_x: i32,
    desired_y: i32,
    level: u8,
) -> Result<(i32, i32, u32, u32), String> {
    let controller = app.get_webview_window("controller").ok_or("控制栏窗口不存在")?;
    // 每 200ms 确保 owner 绑定：scrcpy 窗口可能比 controller 晚创建，
    // 显示时尚未就绪，这里持续重试直到绑定成功（绑定后悬浮球才在投屏窗口之上）。
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = controller.hwnd() {
        window_rect::bind_controller_owner(hwnd.0 as isize);
    }
    let (mx, my, mw, mh) = match window_rect::scrcpy_window_bounds() {
        Some((x, y, w, h)) => (x, y, w, h),
        None => {
            let main = app.get_webview_window("main").ok_or("主窗口不存在")?;
            let mp = main.outer_position().map_err(|e| e.to_string())?;
            let ms = main.outer_size().map_err(|e| e.to_string())?;
            (mp.x, mp.y, ms.width as i32, ms.height as i32)
        }
    };
    let scale = app.get_webview_window("main")
        .and_then(|w| w.scale_factor().ok())
        .unwrap_or(1.0);
    let (lw, lh) = bubble_size(level);
    let pad = (6.0 * scale).round() as i32; // 与投屏窗口边缘的内边距
    // 展开面板尺寸 clamp 到投屏窗口可用区域：窗口再小也不越界（按钮由前端等比缩小）
    let avail_w = (mw - 2 * pad).max((56.0 * scale).round() as i32);
    let avail_h = (mh - 2 * pad).max((56.0 * scale).round() as i32);
    let target_w = (lw * scale).round() as i32;
    let target_h = (lh * scale).round() as i32;
    let w = target_w.min(avail_w);
    let h = target_h.min(avail_h);
    // clamp：窗口整体必须落在投屏窗口内
    let min_x = mx + pad;
    let min_y = my + pad;
    let max_x = (mx + mw - pad - w).max(min_x);
    let max_y = (my + mh - pad - h).max(min_y);
    let x = desired_x.clamp(min_x, max_x);
    let y = desired_y.clamp(min_y, max_y);
    controller.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)))
        .map_err(|e| e.to_string())?;
    controller.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w as u32, h as u32)))
        .map_err(|e| e.to_string())?;
    Ok((x, y, w as u32, h as u32))
}

/// 拖动专用：只移动窗口位置（不做 resize），clamp 到投屏窗口内。
/// 用当前窗口尺寸计算边界，返回实际落点 {x,y}。
#[tauri::command]
fn move_controller(app: AppHandle, desired_x: i32, desired_y: i32) -> Result<(i32, i32), String> {
    let controller = app.get_webview_window("controller").ok_or("控制栏窗口不存在")?;
    let (mx, my, mw, mh) = match window_rect::scrcpy_window_bounds() {
        Some((x, y, w, h)) => (x, y, w, h),
        None => {
            let main = app.get_webview_window("main").ok_or("主窗口不存在")?;
            let mp = main.outer_position().map_err(|e| e.to_string())?;
            let ms = main.outer_size().map_err(|e| e.to_string())?;
            (mp.x, mp.y, ms.width as i32, ms.height as i32)
        }
    };
    let size = controller.outer_size().map_err(|e| e.to_string())?;
    let w = size.width as i32;
    let h = size.height as i32;
    let scale = app.get_webview_window("main")
        .and_then(|w| w.scale_factor().ok())
        .unwrap_or(1.0);
    let pad = (6.0 * scale).round() as i32;
    let min_x = mx + pad;
    let min_y = my + pad;
    let max_x = (mx + mw - pad - w).max(min_x);
    let max_y = (my + mh - pad - h).max(min_y);
    let x = desired_x.clamp(min_x, max_x);
    let y = desired_y.clamp(min_y, max_y);
    controller.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)))
        .map_err(|e| e.to_string())?;
    Ok((x, y))
}

/// 把悬浮控制栏吸附到主软件窗口的指定边；返回计算出的物理几何 {x,y,w,h}。
/// 控制栏跟随主窗口移动/缩放（前端定时调用本命令重新吸附）。
/// edge: bottom/top/left/right；offset 为沿边两端留白；thickness 为栏厚度（0=用默认）。
#[tauri::command]
fn snap_controller(
    app: AppHandle,
    edge: String,
    offset: i32,
    thickness: u32,
    collapsed: bool,
) -> Result<(i32, i32, u32, u32), String> {
    let controller = app.get_webview_window("controller").ok_or("控制栏窗口不存在")?;
    // 优先吸附 scrcpy 投屏画面窗口；找不到时回退到主窗口
    let (mx, my, mw, mh) = match window_rect::scrcpy_window_bounds() {
        Some((x, y, w, h)) => (x, y, w, h),
        None => {
            let main = app.get_webview_window("main").ok_or("主窗口不存在")?;
            let mp = main.outer_position().map_err(|e| e.to_string())?;
            let ms = main.outer_size().map_err(|e| e.to_string())?;
            (mp.x, mp.y, ms.width as i32, ms.height as i32)
        }
    };
    let scale = app.get_webview_window("main")
        .and_then(|w| w.scale_factor().ok())
        .unwrap_or(1.0);
    let off = offset.max(0).min(mw.min(mh) / 2);
    let thick = if thickness > 0 {
        (thickness as f64 * scale).round() as i32
    } else {
        (56.0 * scale).round() as i32 // 默认厚度
    };
    // 折叠态：一小段固定长度（贴边起点）；展开态：长度跟随主窗口该边
    let span = if collapsed { (72.0 * scale).round() as i32 } else { mw - 2 * off };
    let vspan = if collapsed { (72.0 * scale).round() as i32 } else { mh - 2 * off };
    // 吸附到投屏窗口外侧（紧贴边缘但在窗口外面），避免被投屏窗口遮挡。
    // 控制栏不置顶，因此其它窗口覆盖投屏窗口时控制栏也会被覆盖（符合预期）。
    let gap = 2; // 与投屏窗口之间留 2px 缝隙
    let (x, y, w, h) = match edge.as_str() {
        "top" => (mx + off, my - thick - gap, span.max(thick), thick),
        "bottom" => (mx + off, my + mh + gap, span.max(thick), thick),
        "left" => (mx - thick - gap, my + off, thick, vspan.max(thick)),
        "right" => (mx + mw + gap, my + off, thick, vspan.max(thick)),
        _ => return Err("未知吸附边".into()),
    };
    controller.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)))
        .map_err(|e| e.to_string())?;
    controller.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w as u32, h as u32)))
        .map_err(|e| e.to_string())?;
    Ok((x, y, w as u32, h as u32))
}

#[tauri::command]
fn get_local_ppi(app: AppHandle) -> u32 {
    scrcpy::local_ppi(&app)
}

/// 用系统默认浏览器打开外部链接
#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(&url).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(&url).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn check_app_update(app: AppHandle) -> updater::UpdateInfo {
    updater::check_update(app).await
}

#[tauri::command]
async fn download_and_install_update(
    app: AppHandle,
    url: String,
    file_name: String,
) -> Result<String, String> {
    updater::download_and_install(app, url, file_name).await
}

#[tauri::command]
fn get_stream_url() -> Result<String, String> {
    match stream::stream_port() {
        Some(p) => Ok(format!("http://127.0.0.1:{}/stream", p)),
        None => Err("投屏流服务未启动".into()),
    }
}

#[tauri::command]
fn get_ai_task_status(state: State<'_, AppState>) -> ai::AiTaskStatus {
    ai::task_status(&state.ai_status)
}

#[tauri::command]
async fn run_ai_task(
    app: AppHandle,
    instruction: String,
    device: String,
    targets: Vec<ai::AiTarget>,
    task_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<ai::AiTaskRecord, String> {
    let deps = ai::AiDeps {
        app: app.clone(),
        config: state.config.clone(),
        sessions: state.sessions.clone(),
        status: state.ai_status.clone(),
    };
    ai::run_task(deps, instruction, device, targets, task_id).await
}

#[tauri::command]
fn cancel_ai_task(state: State<'_, AppState>) {
    ai::cancel_task(&state.ai_status)
}

#[tauri::command]
fn clear_ai_task_records(app: AppHandle) -> Result<(), String> {
    let mut cfg = ai::load_config(&app);
    cfg.records.clear();
    ai::save_config(&app, &cfg)
}

#[tauri::command]
fn capture_ai_screenshot(app: AppHandle, id: String, state: State<'_, AppState>) -> Result<String, String> {
    let session = state.sessions.get(&id).ok_or_else(|| "会话不存在或已结束".to_string())?;
    let path = {
        let cfg = state.config.lock().unwrap();
        adb::resolve(&app, "adb", &cfg.adb_path)
    };
    let bytes = adb::screencap(&path, &session.serial, session.display_id)?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let cfg = config::load(app.handle());
            let controller_pos = cfg.controller_pos;
            let config_arc = Arc::new(Mutex::new(cfg));
            let sessions_arc = Arc::new(SessionManager::new());
            let ai_status_arc = Arc::new(Mutex::new(ai::AiTaskStatus::default()));
            app.manage(AppState {
                config: config_arc.clone(),
                sessions: sessions_arc.clone(),
                ai_status: ai_status_arc.clone(),
            });
            stream::start_server(app.handle().clone());
            ai::spawn_scheduler(ai::AiDeps {
                app: app.handle().clone(),
                config: config_arc,
                sessions: sessions_arc,
                status: ai_status_arc,
            });
            if let Some((x, y)) = controller_pos {
                if x > -10000 && y > -10000 {
                    if let Some(win) = app.get_webview_window("controller") {
                        let _ = win.set_position(tauri::Position::Physical(
                            tauri::PhysicalPosition::new(x, y),
                        ));
                    }
                }
            }
            let handle = app.handle().clone();
            app.listen("tauri://destroyed", move |_| {
                if let Some(state) = handle.try_state::<AppState>() {
                    state.sessions.shutdown_all();
                }
                // 悬浮遥控器随应用退出一并关闭，避免 override-redirect 窗口残留在桌面
                if let Some(win) = handle.get_webview_window("controller") {
                    let _ = win.hide();
                    let _ = win.close();
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            get_effective_config,
            save_defaults,
            save_device_config,
            save_app_config,
            clear_device_config,
            clear_app_config,
            toggle_star,
            record_recent_app,
            remove_recent_app,
            clear_recent_apps,
            get_binary_info,
            list_devices,
            is_device_online,
            connect_device,
            get_device_info,
            enable_wifi_device,
            connect_local_emulators,
            lock_device,
            set_screen_on,
            set_screen_off_cmd,
            apply_after_connect_actions,
            apply_disconnect_actions,
            focus_session,
            force_stop_app,
            log_cast_event,
            get_power_state,
            list_apps_cached,
            list_apps,
            start_cast,
            stop_cast,
            list_sessions,
            send_key_event,
            send_key_combination,
            check_adbkeyboard,
            setup_adbkeyboard,
            restore_ime,
            adb_input_text,
            adb_input_meta,
            send_device_action,
            send_shortcut,
            install_from_local,
            export_and_install,
            export_and_install_batch,
            export_apk_to_local,
            pair_device,
            remove_device,
            restore_device,
            get_controller_prefs,
            show_controller,
            auto_hide_controller,
            set_controller_position,
            resize_controller,
            save_controller_position,
            place_controller_bubble,
            move_controller,
            is_scrcpy_minimized,
            is_controller_visible,
            get_app_version,
            get_local_ppi,
            snap_controller,
            open_external_url,
            check_app_update,
            download_and_install_update,
            get_stream_url,
            get_ai_config,
            save_ai_config,
            save_ai_tasks,
            get_ai_task_status,
            run_ai_task,
            cancel_ai_task,
            clear_ai_task_records,
            capture_ai_screenshot,
        ])
        .run(tauri::generate_context!())
        .expect("ScrcpyDesk 启动失败");
}
