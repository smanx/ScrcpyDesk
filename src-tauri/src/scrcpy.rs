use crate::adb;
use crate::config::{self, ConfigValues};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Deserialize)]
pub struct CastRequest {
    pub serial: String,
    pub mode: String,
    pub app: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub serial: String,
    pub label: String,
    pub mode: String,
    pub app: Option<String>,
    pub command: String,
    pub log: String,
    pub running: bool,
    pub started_at: String,
}

struct Session {
    info: SessionInfo,
    child: Child,
}

pub struct SessionManager {
    sessions: Mutex<HashMap<String, Session>>,
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn display_arg(resolution: &str, dpi: u32) -> String {
    if resolution == "default" || resolution.is_empty() {
        if dpi > 0 {
            format!("--new-display=/{}", dpi)
        } else {
            "--new-display".into()
        }
    } else if dpi > 0 {
        format!("--new-display={}/{}", resolution, dpi)
    } else {
        format!("--new-display={}", resolution)
    }
}

/// 虚拟屏参数（纯函数，便于测试）：
/// - resolution="default"：使用远端（被控手机）主屏的尺寸和密度
/// - resolution="local"：使用本地（控制端）当前显示器的分辨率
/// - 其他值：固定宽高
/// - flex=true：额外让虚拟屏随控制端窗口缩放（scrcpy 4.0+）
fn extended_args_for(resolution: &str, dpi: u32, flex: bool) -> Vec<String> {
    let mut args = vec![display_arg(resolution, dpi)];
    if flex {
        args.push("--flex-display".into());
    }
    args
}

/// "local" 在启动时动态解析为控制端当前显示器分辨率
/// 清晰度（视频尺寸上限）：
/// - auto（默认）：不传 -m，编码尺寸与画面源一致（扩展屏=虚拟屏分辨率，镜像=手机原分辨率）
/// - 显式 low/medium/high：按固定值限制编码尺寸
fn quality_args(quality: &str) -> Vec<String> {
    match quality {
        "low" => vec!["-m".into(), "800".into()],
        "medium" => vec!["-m".into(), "1280".into()],
        "high" => vec!["-m".into(), "1920".into()],
        _ => Vec::new(),
    }
}

fn extended_args(app: &AppHandle, cfg: &ConfigValues) -> Vec<String> {
    let resolution = if cfg.resolution == "local" {
        app.primary_monitor()
            .ok()
            .flatten()
            .map(|monitor| {
                let size = monitor.size();
                format!("{}x{}", size.width, size.height)
            })
            .unwrap_or_else(|| "1920x1080".into())
    } else {
        cfg.resolution.clone()
    };
    extended_args_for(&resolution, cfg.dpi, cfg.flex)
}

fn audio_codec_args(codec: Option<&str>) -> Vec<String> {
    match codec {
        Some(codec) => vec!["--audio-codec".into(), codec.into()],
        None => Vec::new(),
    }
}

fn build_args(app: &AppHandle, req: &CastRequest, cfg: &ConfigValues, audio_codec: Option<&str>) -> Vec<String> {
    let mut args = vec!["-s".to_string(), req.serial.clone()];

    args.extend(audio_codec_args(audio_codec));

    args.extend(quality_args(&cfg.quality));
    args.extend(["-b".into(), format!("{}M", cfg.bitrate.max(1))]);

    match cfg.audio_mode.as_str() {
        "device" => args.push("--no-audio".into()),
        "both" => args.push("--audio-dup".into()),
        _ => {}
    }

    if cfg.fullscreen {
        args.push("-f".into());
    }

    if cfg.record {
        let dir = config::data_dir(app).join("recordings");
        let _ = fs::create_dir_all(&dir);
        args.push(format!("--record={}", dir.join(format!("{}.mp4", now_ms())).display()));
    }

    if req.mode == "extended" {
        args.extend(extended_args(app, cfg));
        if cfg.stay_awake {
            args.push("--stay-awake".into());
        }
        if cfg.screen_off {
            args.push("--turn-screen-off".into());
        }
        if let Some(pkg) = &req.app {
            if !pkg.trim().is_empty() {
                args.push(format!("--start-app={}", pkg));
            }
        }
    }

    args
}

fn command_string(binary: &Path, args: &[String]) -> String {
    let mut parts = vec![binary.to_string_lossy().into_owned()];
    parts.extend(args.iter().cloned());
    parts
        .iter()
        .map(|s| {
            if s.contains(' ') {
                format!("\"{}\"", s.replace('"', "\\\""))
            } else {
                s.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl SessionManager {
    pub fn new() -> Self {
        Self { sessions: Mutex::new(HashMap::new()) }
    }

    pub fn start(
        &self,
        app: &AppHandle,
        scrcpy: &Path,
        adb: Option<&Path>,
        req: &CastRequest,
        cfg: &ConfigValues,
    ) -> Result<SessionInfo, String> {
        let id = format!("{}", now_ms());
        let log_dir = config::data_dir(app).join("logs");
        fs::create_dir_all(&log_dir).map_err(|e| format!("无法创建日志目录: {}", e))?;
        let log_path = log_dir.join(format!("{}.log", id));

        let mut args = build_args(app, req, cfg, None);
        let mut retried_audio = false;
        let mut retried_root = false;

        // 启动后短暂观察：部分设备（尤其模拟器）没有 opus 编码器，会立刻崩溃。
        // 此时自动降级为 aac 重试；仍失败则把日志作为错误返回，避免界面“没反应”。
        let child = loop {
            let log_file = File::create(&log_path).map_err(|e| format!("无法创建日志文件: {}", e))?;
            let mut cmd = Command::new(scrcpy);
            cmd.args(&args).stdout(Stdio::null()).stderr(Stdio::from(log_file));
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let mut child = cmd.spawn().map_err(|e| {
                let log = fs::read_to_string(&log_path).unwrap_or_default();
                format!("启动 scrcpy 失败: {}\n{}", e, log)
            })?;

            let mut exited = false;
            for _ in 0..20 {
                match child.try_wait() {
                    Ok(Some(_)) | Err(_) => { exited = true; break; }
                    Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
            if !exited {
                break child;
            }

            let log = fs::read_to_string(&log_path).unwrap_or_default();
            let opus_missing = log.contains("audio/opus") || log.contains("default audio encoder for opus");
            if opus_missing && !retried_audio {
                let _ = child.kill();
                let _ = child.wait();
                retried_audio = true;
                args = build_args(app, req, cfg, Some("aac"));
                continue;
            }

            // Android 13+ 创建 trusted 虚拟屏需要 ADD_TRUSTED_DISPLAY 权限；
            // 让 adbd 以 root 运行后原样重试一次（模拟器/可 root 设备有效）。
            let needs_root = log.contains("ADD_TRUSTED_DISPLAY");
            if needs_root && !retried_root {
                let _ = child.kill();
                let _ = child.wait();
                retried_root = true;
                if let Some(adb) = adb {
                    adb::ensure_root(adb, &req.serial)?;
                    continue;
                }
            }

            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("scrcpy 启动后立即退出。日志:\n{}", log.trim()));
        };

        // 保持语言无关：前端根据 mode/app 生成对应语言的会话标题
        let label = req.mode.clone();

        let info = SessionInfo {
            id: id.clone(),
            serial: req.serial.clone(),
            label,
            mode: req.mode.clone(),
            app: req.app.clone(),
            command: command_string(scrcpy, &args),
            log: log_path.to_string_lossy().into_owned(),
            running: true,
            started_at: id,
        };

        if let Ok(mut map) = self.sessions.lock() {
            map.insert(info.id.clone(), Session { info: info.clone(), child });
        }
        Ok(info)
    }

    pub fn stop(&self, id: &str) -> Result<(), String> {
        let mut map = self.sessions.lock().map_err(|_| "会话状态锁定失败".to_string())?;
        let mut session = map.remove(id).ok_or_else(|| "会话不存在或已结束".to_string())?;
        let _ = session.child.kill();
        let _ = session.child.wait();
        Ok(())
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        let mut map = match self.sessions.lock() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };
        let mut finished = Vec::new();
        for (id, session) in map.iter_mut() {
            match session.child.try_wait() {
                Ok(Some(_)) | Err(_) => finished.push(id.clone()),
                Ok(None) => session.info.running = true,
            }
        }
        for id in finished {
            map.remove(&id);
        }
        map.values().map(|s| s.info.clone()).collect()
    }

    pub fn shutdown_all(&self) {
        if let Ok(mut map) = self.sessions.lock() {
            for (_, session) in map.iter_mut() {
                let _ = session.child.kill();
                let _ = session.child.wait();
            }
            map.clear();
        }
    }
}

impl Drop for SessionManager {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_arg_supports_dpi_and_custom_resolution() {
        assert_eq!(display_arg("default", 0), "--new-display");
        assert_eq!(display_arg("1920x1080", 0), "--new-display=1920x1080");
        assert_eq!(display_arg("1920x1080", 240), "--new-display=1920x1080/240");
        assert_eq!(display_arg("default", 240), "--new-display=/240");
        // 本地显示器分辨率在启动时解析为具体宽高，再走固定尺寸分支
        assert_eq!(display_arg("2560x1440", 0), "--new-display=2560x1440");
    }

    #[test]
    fn quality_auto_follows_source_and_explicit_limits_work() {
        assert!(quality_args("auto").is_empty());
        assert_eq!(quality_args("low"), vec!["-m", "800"]);
        assert_eq!(quality_args("medium"), vec!["-m", "1280"]);
        assert_eq!(quality_args("high"), vec!["-m", "1920"]);
    }

    #[test]
    fn audio_codec_fallback_is_encoded() {
        assert!(audio_codec_args(None).is_empty());
        assert_eq!(audio_codec_args(Some("aac")), vec!["--audio-codec", "aac"]);
    }

    #[test]
    fn flex_display_adds_flex_flag() {
        assert_eq!(extended_args_for("default", 0, false), vec!["--new-display"]);
        assert_eq!(
            extended_args_for("default", 0, true),
            vec!["--new-display", "--flex-display"]
        );
        assert_eq!(
            extended_args_for("1920x1080", 240, false),
            vec!["--new-display=1920x1080/240"]
        );
    }
}
