use crate::config::{self, ConfigValues};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 悬浮窗 FPS 显示事件
#[derive(Debug, Clone, Serialize)]
pub struct FpsUpdate {
    pub id: String,
    pub fps: u32,
    /// 过去一秒内跳过的帧数，scrcpy 输出为 "(+N frames skipped)"
    pub skipped: u32,
}

/// 从 scrcpy 的 stdout 行里解析 "60 fps" / "60 fps (+2 frames skipped)"
fn parse_fps(line: &str) -> Option<(u32, u32)> {
    let pos = line.find(" fps")?;
    let fps = line[..pos].split_whitespace().last()?.parse().ok()?;
    let skipped = match line.find("(+") {
        Some(start) => line[start + 2..]
            .split_whitespace()
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0),
        None => 0,
    };
    Some((fps, skipped))
}

/// 后台读取 scrcpy stdout：仅提取 fps 行推给前端，不写任何文件
fn spawn_fps_reader(app: AppHandle, session_id: String, stdout: std::process::ChildStdout) {
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            match line {
                Ok(line) => {
                    if let Some((fps, skipped)) = parse_fps(&line) {
                        let _ = app.emit(
                            "scrcpy-fps",
                            FpsUpdate {
                                id: session_id.clone(),
                                fps,
                                skipped,
                            },
                        );
                    }
                }
                Err(_) => break,
            }
        }
    });
}

#[derive(Debug, Clone, Deserialize)]
pub struct CastRequest {
    pub serial: String,
    pub mode: String,
    pub app: Option<String>,
    /// AI 任务使用：不弹 scrcpy 窗口，画面由应用内 MJPEG 流服务呈现
    #[serde(default)]
    pub headless: bool,
    /// AI 任务目标级的投屏参数覆盖（声音/息屏/分辨率/码率/清晰度等）
    #[serde(default)]
    pub config_override: Option<crate::config::ConfigPatch>,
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
    pub pid: u32,
    pub notice: Option<String>,
    pub running: bool,
    pub started_at: String,
    /// 扩展投屏对应的虚拟显示屏 id，用于悬浮遥控器定向下发按键
    pub display_id: Option<u32>,
    /// 投屏画面分辨率，如 "1080x2400"，用于悬浮窗信息显示
    pub resolution: Option<String>,
    /// AI 任务的无窗口投屏：不显示悬浮遥控器，画面由应用内流服务呈现
    #[serde(default)]
    pub headless: bool,
}

/// 结构化启动错误：前端据此显示可读弹窗，而不是大段日志
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CastFailure {
    pub kind: String,
    pub summary: String,
    pub detail: String,
}

impl CastFailure {
    pub fn new(kind: &str, summary: &str, detail: &str) -> Self {
        Self { kind: kind.into(), summary: summary.into(), detail: detail.into() }
    }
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

/// 由系统缩放比例推算控制端本地 DPI（96 基准）
pub fn local_dpi(scale_factor: f64) -> u32 {
    (96.0 * scale_factor).round() as u32
}

/// 获取控制端主显示器的本地 PPI（供设置界面提示使用）
pub fn local_ppi(app: &AppHandle) -> u32 {
    app.primary_monitor()
        .ok()
        .flatten()
        .map(|m| local_dpi(m.scale_factor()))
        .filter(|v| *v > 0)
        .unwrap_or(96)
}

/// 虚拟屏参数（纯函数，便于测试）：
/// - resolution="default"：使用远端（被控手机）主屏的尺寸
/// - resolution="local"：使用本地（控制端）当前显示器的分辨率
/// - 其他值：固定宽高
/// - dpi：0 表示由调用方用控制端本地 PPI 替换后再传入；>0 为显式密度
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
    // 自适应分辨率（flex）开启时，虚拟屏初始尺寸跟随控制端显示器；
    // 之后 scrcpy 的 --flex-display 会让虚拟屏随窗口拖动实时改变分辨率。
    let want_local = cfg.flex || cfg.resolution == "local";
    let monitor = app.primary_monitor().ok().flatten();
    let resolution = if want_local {
        monitor
            .as_ref()
            .map(|monitor| {
                let size = monitor.size();
                format!("{}x{}", size.width, size.height)
            })
            .unwrap_or_else(|| "1920x1080".into())
    } else {
        cfg.resolution.clone()
    };
    // dpi=0 表示使用控制端本地 PPI，而不是远端手机密度。
    // 96 是系统基准 DPI，scale_factor 是显示缩放比例（100%=1.0, 125%=1.25）。
    let dpi = if cfg.dpi > 0 {
        cfg.dpi
    } else {
        monitor
            .as_ref()
            .map(|m| local_dpi(m.scale_factor()))
            .filter(|v| *v > 0)
            .unwrap_or(0)
    };
    extended_args_for(&resolution, dpi, cfg.flex)
}

fn audio_codec_args(codec: Option<&str>) -> Vec<String> {
    match codec {
        Some(codec) => vec!["--audio-codec".into(), codec.into()],
        None => Vec::new(),
    }
}

/// 唤醒策略参数：对所有投屏模式（镜像 + 扩展）生效。
/// keep_active 用 --keep-active 模拟用户活动保持亮屏（官方推荐，不改全局设置）；
/// stay_awake 用 --stay-awake 仅在插电时保持唤醒；其余不设置。
fn wake_args(wake_mode: &str) -> Vec<String> {
    match wake_mode {
        "keep_active" => vec!["--keep-active".into()],
        "stay_awake" => vec!["--stay-awake".into()],
        _ => Vec::new(),
    }
}

fn build_args(app: &AppHandle, req: &CastRequest, cfg: &ConfigValues, audio_codec: Option<&str>) -> Vec<String> {
    let mut args = vec!["-s".to_string(), req.serial.clone()];

    // AI 任务的无窗口模式：scrcpy 只负责虚拟屏与输入，画面交给应用内流服务
    if req.headless {
        args.push("--no-window".into());
    }

    // 默认开启 FPS 计数，悬浮窗标题栏的 4 项实时指标默认可见
    args.push("--print-fps".into());

    args.extend(audio_codec_args(audio_codec));

    args.extend(quality_args(&cfg.quality));
    args.extend(["-b".into(), format!("{}M", cfg.bitrate.max(1))]);

    match cfg.audio_mode.as_str() {
        "device" => args.push("--no-audio".into()),
        "both" => args.push("--audio-dup".into()),
        _ => {}
    }

    // scrcpy 默认双向同步剪贴板；关闭时显式禁用
    if !cfg.clipboard_sync {
        args.push("--no-clipboard-autosync".into());
    }

    // 键盘模式：sdk 支持 PC 输入法的 Unicode 文本（process_text）；uhid 只发扫描码，
    // PC 输入法确认的中文（text event）会被丢弃，仅适合设备端输入法
    let keyboard_mode = if cfg.keyboard_mode.is_empty() { "sdk" } else { &cfg.keyboard_mode };
    args.push(format!("--keyboard={}", keyboard_mode));
    // 中文输入法需要：拼音字母和空格走 text event，否则被当成按键发到设备导致确认后无字
    if cfg.prefer_text {
        args.push("--prefer-text".into());
    }

    // 输入法显示策略仅扩展投屏（副屏）支持，镜像模式传该参数会报错

    if cfg.fullscreen {
        args.push("-f".into());
    }

    if cfg.record {
        let dir = config::data_dir(app).join("recordings");
        let _ = fs::create_dir_all(&dir);
        args.push(format!("--record={}", dir.join(format!("{}.mp4", now_ms())).display()));
    }

    // 关闭手机屏幕：scrcpy 官方的 --turn-screen-off 会在收到输入时自动亮屏，
    // 镜像与扩展投屏都应生效（之前只加在 extended 分支导致镜像模式不息屏）
    if cfg.screen_off {
        args.push("--turn-screen-off".into());
    }

    // 断开时操作档位2「断开后熄屏」：让 scrcpy 退出时主动熄屏。
    // 用官方 --power-off-on-close，与 CleanUp 的亮屏恢复互斥（不会冲突）。
    if cfg.disconnect_action == "screen_off" {
        args.push("--power-off-on-close".into());
    }

    // 唤醒策略：对镜像 + 扩展投屏都生效——之前误放在 extended 分支内，
    // 导致镜像投屏拿不到 --keep-active，设备休眠后视频流中断、画面变黑。
    args.extend(wake_args(&cfg.wake_mode));

    if req.mode == "extended" {
        args.extend(extended_args(app, cfg));
        // 输入法显示策略：local 让输入法弹在投屏窗口而非手机屏幕（仅副屏支持）
        let ime_policy = if cfg.ime_policy.is_empty() { "local" } else { &cfg.ime_policy };
        args.push(format!("--display-ime-policy={}", ime_policy));
        // 连接属性：勾选「关闭投屏后不在手机显示」时，用 scrcpy 默认行为（关闭虚拟屏即销毁应用）；
        // 不勾选时才加 --no-vd-destroy-content 把应用移回主屏继续显示。
        if !cfg.hide_app_on_close {
            args.push("--no-vd-destroy-content".into());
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
        req: &CastRequest,
        cfg: &ConfigValues,
    ) -> Result<SessionInfo, CastFailure> {
        let id = format!("{}", now_ms());
        let log_dir = config::data_dir(app).join("logs");
        fs::create_dir_all(&log_dir)
            .map_err(|e| CastFailure::new("spawn", "无法创建日志目录", &e.to_string()))?;
        let log_path = log_dir.join(format!("{}.log", id));

        // 扩展投屏启动前记录已有显示屏，启动后通过差分识别本次新建的虚拟屏
        let displays_before: Vec<(u32, String)> = if req.mode == "extended" {
            crate::adb::list_displays(scrcpy, &req.serial)
        } else {
            Vec::new()
        };

        let mut args = build_args(app, req, cfg, None);
        let mut retried_audio = false;

        // 启动后观察 1 秒：捕获“立刻崩溃”的情况并自动降级，不再静默失败。
        let child = loop {
            let log_file = File::create(&log_path)
                .map_err(|e| CastFailure::new("spawn", "无法创建日志文件", &e.to_string()))?;
            let mut cmd = Command::new(scrcpy);
            // stdout 不再丢弃：由独立线程读取并解析 FPS，不落盘
            cmd.args(&args).stdout(Stdio::piped()).stderr(Stdio::from(log_file));
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let mut child = cmd.spawn().map_err(|e| {
                let log = fs::read_to_string(&log_path).unwrap_or_default();
                CastFailure::new("spawn", "无法启动 scrcpy", &format!("{}\n{}", e, log.trim()))
            })?;
            if let Some(stdout) = child.stdout.take() {
                spawn_fps_reader(app.clone(), id.clone(), stdout);
            }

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

            // Android 15 QPR2+ 移除了 shell 的 ADD_TRUSTED_DISPLAY 权限，
            // 不降级 scrcpy 版本，也不尝试 root，直接给出可诊断的结构化错误。
            if log.contains("ADD_TRUSTED_DISPLAY") {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CastFailure::new("virtual_display", "无法创建虚拟屏", &log.trim()));
            }

            let _ = child.kill();
            let _ = child.wait();
            let kind = if opus_missing { "audio" } else { "startup" };
            let summary = if opus_missing { "音频编码不兼容" } else { "scrcpy 启动失败" };
            return Err(CastFailure::new(kind, summary, &log.trim()));
        };

        // 虚拟屏创建有短暂延迟，轮询等待新 id 出现（最多约 3 秒）
        let mut display_id: Option<u32> = None;
        let mut resolution: Option<String> = None;
        if req.mode == "extended" {
            for _ in 0..15 {
                let current = crate::adb::list_displays(scrcpy, &req.serial);
                if let Some((id, size)) = current
                    .into_iter()
                    .find(|(id, _)| !displays_before.iter().any(|(before, _)| before == id))
                {
                    display_id = Some(id);
                    if !size.is_empty() {
                        resolution = Some(size);
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        } else {
            // 镜像投屏取主屏分辨率
            resolution = crate::adb::list_displays(scrcpy, &req.serial)
                .into_iter()
                .find(|(id, _)| *id == 0)
                .map(|(_, size)| size)
                .filter(|size| !size.is_empty());
        }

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
            pid: child.id(),
            notice: if retried_audio { Some("audio_aac".into()) } else { None },
            running: true,
            started_at: id,
            display_id,
            resolution,
            headless: req.headless,
        };

        if let Ok(mut map) = self.sessions.lock() {
            map.insert(info.id.clone(), Session { info: info.clone(), child });
        }
        Ok(info)
    }

    pub fn get(&self, id: &str) -> Option<SessionInfo> {
        self.sessions
            .lock()
            .ok()?
            .get(id)
            .map(|session| session.info.clone())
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
    fn local_dpi_from_scale_factor() {
        assert_eq!(local_dpi(1.0), 96);
        assert_eq!(local_dpi(1.25), 120);
        assert_eq!(local_dpi(1.5), 144);
        assert_eq!(local_dpi(2.0), 192);
    }

    #[test]
    fn wake_args_apply_to_all_modes() {
        // 唤醒参数由 wake_args 独立生成，build_args 在模式分支之外调用，
        // 因此镜像投屏（mirror）同样能拿到 --keep-active，不会因休眠断流。
        assert_eq!(wake_args("keep_active"), vec!["--keep-active"]);
        assert_eq!(wake_args("stay_awake"), vec!["--stay-awake"]);
        assert!(wake_args("none").is_empty());
        assert!(wake_args("").is_empty());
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
