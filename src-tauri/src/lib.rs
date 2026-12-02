mod adb;
mod apps;
mod config;
mod scrcpy;
mod window_focus;

use adb::{BinaryInfo, Device};
use apps::AppEntry;
use config::{AppConfigStore, ConfigPatch, ConfigValues, DeviceRecord, EffectiveConfig};
use scrcpy::{CastFailure, CastRequest, SessionInfo, SessionManager};
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Listener, Manager, State};

struct AppState {
    config: Arc<Mutex<AppConfigStore>>,
    sessions: Arc<SessionManager>,
}

#[derive(Debug, Clone, Serialize)]
struct DeviceInfo {
    serial: String,
    android_version: u32,
}

fn debug_log(app: &AppHandle, message: &str) {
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
            let devices = adb::list_devices(&path);
            let mut cfg = config.lock().unwrap();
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

#[tauri::command]
fn focus_session(pid: u32) -> bool {
    window_focus::focus_pid(pid)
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
        let mut cfg = config.lock().unwrap();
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
        let lower = result.to_lowercase();
        if lower.contains("unable to connect") || lower.contains("error") {
            return Err(result);
        }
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

#[tauri::command]
async fn start_cast(
    app: AppHandle,
    req: CastRequest,
    state: State<'_, AppState>,
) -> Result<SessionInfo, String> {
    let config = state.config.clone();
    let sessions = state.sessions.clone();
    blocking(move || {
        let (effective, scrcpy, info, adb_bin) = {
            let cfg = config.lock().unwrap();
            let effective = config::resolve(&cfg, &req.serial, req.app.as_deref());
            let scrcpy = adb::resolve(&app, "scrcpy", &cfg.scrcpy_path);
            let info = adb::binary_info(&app, &cfg.adb_path, &cfg.scrcpy_path);
            let adb_bin = adb::resolve(&app, "adb", &cfg.adb_path);
            (effective, scrcpy, info, adb_bin)
        };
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
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_always_on_top(true);
    }
    Ok(())
}

#[tauri::command]
fn auto_hide_controller(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("controller") {
        win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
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
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.controller_pos = Some((x, y));
    cfg.controller_expanded = expanded;
    cfg.controller_tab = tab;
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

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let cfg = config::load(app.handle());
            let controller_pos = cfg.controller_pos;
            app.manage(AppState {
                config: Arc::new(Mutex::new(cfg)),
                sessions: Arc::new(SessionManager::new()),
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
            get_binary_info,
            list_devices,
            connect_device,
            get_device_info,
            enable_wifi_device,
            connect_local_emulators,
            lock_device,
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
            send_device_action,
            send_shortcut,
            get_controller_prefs,
            show_controller,
            auto_hide_controller,
            set_controller_position,
            resize_controller,
            save_controller_position,
        ])
        .run(tauri::generate_context!())
        .expect("ScrcpyDesk 启动失败");
}
