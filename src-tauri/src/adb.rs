use serde::Serialize;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub serial: String,
    pub name: String,
    pub state: String,
    pub transport: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BinaryInfo {
    pub adb_path: String,
    pub adb_version: String,
    pub adb_ok: bool,
    pub scrcpy_path: String,
    pub scrcpy_version: String,
    pub scrcpy_ok: bool,
}

fn os_key() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn exe_suffix() -> &'static str {
    if cfg!(target_os = "windows") { ".exe" } else { "" }
}

/// 解析二进制路径：自定义 > 随包附带 > PATH
pub fn resolve(app: &AppHandle, kind: &str, custom: &str) -> PathBuf {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom);
        if p.exists() {
            return p;
        }
    }

    let name = format!("{}{}", kind, exe_suffix());
    let key = format!("bin/{}-{}", os_key(), std::env::consts::ARCH);
    if let Ok(dir) = app.path().resolve(&key, BaseDirectory::Resource) {
        let candidate = dir.join(&name);
        if candidate.exists() {
            return candidate;
        }
    }

    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join(&name);
            if candidate.exists() {
                return candidate;
            }
        }
    }

    PathBuf::new()
}

pub fn run_output(binary: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new(binary);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = match cmd.output() {
        Ok(o) => o,
        Err(_) => return String::new(),
    };
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    text
}

pub fn list_devices(adb: &Path) -> Vec<Device> {
    let output = run_output(adb, &["devices", "-l"]);
    let mut devices = Vec::new();
    for line in output.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let serial = parts[0].to_string();
        let state = parts[1].to_string();
        let name = parts
            .iter()
            .find_map(|p| p.strip_prefix("model:"))
            .unwrap_or(&parts[0])
            .to_string();
        let transport = if serial.contains(':') && !serial.starts_with("emulator-") {
            "wifi"
        } else {
            "usb"
        };
        devices.push(Device { serial, name, state, transport: transport.into() });
    }
    devices
}

pub fn android_version(adb: &Path, serial: &str) -> u32 {
    let out = run_output(adb, &["-s", serial, "shell", "getprop", "ro.build.version.release"]);
    out.chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

/// 通过 USB 让手机 adbd 切换到 TCP 模式并连接 WiFi（无需配对码，全版本通用）
pub fn enable_wifi(adb: &Path, serial: &str) -> Result<String, String> {
    let output = run_output(adb, &["-s", serial, "tcpip", "5555"]);
    let lower = output.to_lowercase();
    if lower.contains("error:") || lower.contains("failure") {
        return Err(format!("开启 TCP 模式失败: {}", output.trim()));
    }

    std::thread::sleep(std::time::Duration::from_millis(1500));

    // 优先从 wlan0 取 IP，失败时回退到默认路由的 src 地址
    let ip_output = run_output(
        adb,
        &["-s", serial, "shell", "ip", "-f", "inet", "addr", "show", "wlan0"],
    );
    let mut ip = ip_output.split_whitespace().collect::<Vec<_>>().windows(2).find_map(|w| {
        if w[0] == "inet" {
            Some(w[1].split('/').next().unwrap_or("").to_string())
        } else {
            None
        }
    });
    if ip.is_none() {
        let route = run_output(adb, &["-s", serial, "shell", "ip", "route"]);
        ip = route.split_whitespace().collect::<Vec<_>>().windows(2).find_map(|w| {
            if w[0] == "src" { Some(w[1].to_string()) } else { None }
        });
    }
    let ip = ip.ok_or_else(|| "未获取到设备 IP，请确认手机已连接 WiFi 网络。".to_string())?;

    let result = connect(adb, &ip);
    let lower = result.to_lowercase();
    if lower.contains("connected to") || lower.contains("already connected") {
        Ok(format!("{}:5555", ip))
    } else {
        Err(format!("连接 WiFi 失败: {}", result.trim()))
    }
}

/// 关闭被控端屏幕（仅在应用层判定为最后一个会话时调用）
pub fn lock_device(adb: &Path, serial: &str) -> Result<(), String> {
    let power = run_output(adb, &["-s", serial, "shell", "dumpsys", "power"]);
    if power.contains("mWakefulness=Awake") {
        // Android 8+ 提供标准的 sleep 请求；不支持时退回电源键
        let sleep = run_output(adb, &["-s", serial, "shell", "cmd", "power", "sleep"]);
        let sleep_lower = sleep.to_lowercase();
        if sleep_lower.contains("unknown command") || sleep_lower.contains("usage:") {
            let output = run_output(adb, &["-s", serial, "shell", "input", "keyevent", "26"]);
            if output.to_lowercase().contains("error") {
                return Err(format!("关闭屏幕失败: {}", output.trim()));
            }
        }
    }
    Ok(())
}

/// 把 App 加入 deviceidle 白名单，避免 Android/厂商省电策略冻结虚拟屏上的应用
pub fn whitelist_app(adb: &Path, serial: &str, package: &str) -> Result<(), String> {
    let entry = format!("+{}", package);
    let output = run_output(
        adb,
        &["-s", serial, "shell", "dumpsys", "deviceidle", "whitelist", &entry],
    );
    if output.to_lowercase().contains("error") {
        return Err(format!("加白名单失败: {}", output.trim()));
    }
    Ok(())
}

/// 读取设备电源/屏幕状态，用于会话关闭诊断
pub fn power_state(adb: &Path, serial: &str) -> String {
    let power = run_output(adb, &["-s", serial, "shell", "dumpsys", "power"]);
    let wake = power
        .lines()
        .find(|line| line.contains("mWakefulness="))
        .map(str::trim)
        .unwrap_or("unknown");
    let display = run_output(adb, &["-s", serial, "shell", "dumpsys", "display"]);
    let screen = display
        .lines()
        .find(|line| line.contains("mScreenState="))
        .map(str::trim)
        .unwrap_or("unknown");
    format!("{} | {}", wake, screen)
}

/// 会话结束后清掉被移到主屏的应用，避免它出现在手机屏幕上
pub fn force_stop_app(adb: &Path, serial: &str, package: &str) -> Result<(), String> {
    let output = run_output(adb, &["-s", serial, "shell", "am", "force-stop", package]);
    if output.to_lowercase().contains("error") {
        return Err(format!("结束应用失败: {}", output.trim()));
    }
    Ok(())
}

pub fn connect(adb: &Path, ip: &str) -> String {
    let addr = if ip.contains(':') { ip.to_string() } else { format!("{}:5555", ip) };
    run_output(adb, &["connect", &addr]).trim().to_string()
}

pub fn binary_info(app: &AppHandle, adb_custom: &str, scrcpy_custom: &str) -> BinaryInfo {
    let adb = resolve(app, "adb", adb_custom);
    let scrcpy = resolve(app, "scrcpy", scrcpy_custom);

    let adb_version = if adb.as_os_str().is_empty() {
        String::new()
    } else {
        run_output(&adb, &["version"])
            .lines()
            .find(|l| l.contains("Android Debug Bridge version"))
            .unwrap_or("")
            .to_string()
    };
    let scrcpy_version = if scrcpy.as_os_str().is_empty() {
        String::new()
    } else {
        run_output(&scrcpy, &["--version"])
            .lines()
            .find(|l| l.trim_start().starts_with("scrcpy "))
            .unwrap_or("")
            .trim()
            .to_string()
    };

    BinaryInfo {
        adb_ok: !adb.as_os_str().is_empty(),
        scrcpy_ok: !scrcpy.as_os_str().is_empty(),
        adb_path: adb.to_string_lossy().into_owned(),
        adb_version,
        scrcpy_path: scrcpy.to_string_lossy().into_owned(),
        scrcpy_version,
    }
}

pub fn version_major(text: &str) -> u32 {
    let rest = text.split_whitespace().nth(1).unwrap_or("");
    rest.split('.')
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}
