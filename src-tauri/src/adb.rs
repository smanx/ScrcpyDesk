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

/// 所有 adb 调用都走这里，带超时，避免 adb server 卡住时前端 loading 永不结束
pub fn run_command_with_timeout(binary: &Path, args: &[&str], timeout_ms: u64) -> Result<String, String> {
    use std::sync::mpsc;
    use std::time::Duration;

    let binary = binary.to_path_buf();
    let arguments: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
    let (sender, receiver) = mpsc::channel();
    let thread_binary = binary.clone();

    // 用独立线程执行 adb 命令：即使 adb 进程卡住或管道未关闭，主线程也能超时返回
    std::thread::spawn(move || {
        let mut cmd = Command::new(&thread_binary);
        cmd.args(&arguments);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let result = cmd.output().map(|output| {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            text
        });
        let _ = sender.send(result);
    });

    match receiver.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(Ok(text)) => Ok(text),
        Ok(Err(e)) => Err(format!("无法执行 {}: {}", binary.display(), e)),
        Err(_) => Err(format!("命令超时（{}ms）", timeout_ms)),
    }
}

pub fn run_output(binary: &Path, args: &[&str]) -> String {
    run_command_with_timeout(binary, args, 5000).unwrap_or_default()
}

/// 向指定设备注入按键事件；display_id 用于扩展投屏的虚拟显示屏
pub fn send_keyevent(
    adb: &Path,
    serial: &str,
    keycode: u32,
    display_id: Option<u32>,
) -> Result<String, String> {
    let mut args: Vec<String> = vec![
        "-s".into(),
        serial.into(),
        "shell".into(),
        "input".into(),
    ];
    if let Some(id) = display_id {
        args.push("-d".into());
        args.push(id.to_string());
    }
    args.push("keyevent".into());
    args.push(keycode.to_string());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let text = run_command_with_timeout(adb, &refs, 5000)?;
    let lower = text.to_lowercase();
    if lower.contains("java.lang.")
        || lower.contains("exception")
        || lower.contains("error:")
        || lower.contains("unknown command")
    {
        return Err(text.trim().to_string());
    }
    Ok(text.trim().to_string())
}

/// 发送组合键（如 Ctrl+A 全选）：input keycombination <key1> <key2>
pub fn send_keycombination(
    adb: &Path,
    serial: &str,
    keys: &[u32],
    display_id: Option<u32>,
) -> Result<String, String> {
    let mut args: Vec<String> = vec!["-s".into(), serial.into(), "shell".into()];
    if let Some(id) = display_id {
        args.push("-d".into());
        args.push(id.to_string());
    }
    args.push("keycombination".into());
    for key in keys {
        args.push(key.to_string());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let text = run_command_with_timeout(adb, &refs, 5000)?;
    let lower = text.to_lowercase();
    if lower.contains("java.lang.")
        || lower.contains("exception")
        || lower.contains("error:")
        || lower.contains("unknown command")
    {
        return Err(text.trim().to_string());
    }
    Ok(text.trim().to_string())
}

// ── ADBKeyboard：解决中文等 Unicode 字符无法用 keyevent 注入的问题 ──
const ADB_IME: &str = "com.android.adbkeyboard/.AdbIME";

/// 检测设备是否已安装 ADBKeyboard
pub fn has_adbkeyboard(adb: &Path, serial: &str) -> bool {
    let out = run_output(adb, &["-s", serial, "shell", "pm", "list", "packages", "com.android.adbkeyboard"]);
    out.contains("com.android.adbkeyboard")
}

/// 安装内置的 ADBKeyboard APK
pub fn install_adbkeyboard(adb: &Path, serial: &str, apk: &Path) -> Result<String, String> {
    let apk_str = apk.to_string_lossy().to_string();
    let out = run_command_with_timeout(adb, &["-s", serial, "install", "-r", &apk_str], 120000)?;
    let lower = out.to_lowercase();
    if lower.contains("failure") || (lower.contains("error") && !lower.contains("0")) {
        return Err(out.trim().to_string());
    }
    Ok(out.trim().to_string())
}

/// 读取当前默认输入法
pub fn current_ime(adb: &Path, serial: &str) -> String {
    run_output(
        adb,
        &["-s", serial, "shell", "settings", "get", "secure", "default_input_method"],
    )
    .trim()
    .to_string()
}

/// 启用并切换到 ADBKeyboard，返回切换前的输入法（供恢复用）
pub fn enable_adbkeyboard(adb: &Path, serial: &str) -> Result<String, String> {
    let previous = current_ime(adb, serial);
    run_output(adb, &["-s", serial, "shell", "ime", "enable", ADB_IME]);
    let out = run_output(adb, &["-s", serial, "shell", "ime", "set", ADB_IME]);
    let lower = out.to_lowercase();
    if lower.contains("error") || lower.contains("unknown") {
        return Err(format!("切换输入法失败: {}", out.trim()));
    }
    Ok(previous)
}

/// 恢复原输入法
pub fn restore_ime(adb: &Path, serial: &str, ime: &str) -> Result<(), String> {
    if ime.is_empty() {
        run_output(adb, &["-s", serial, "shell", "ime", "reset"]);
    } else {
        run_output(adb, &["-s", serial, "shell", "ime", "set", ime]);
    }
    Ok(())
}

/// 通过 ADBKeyboard 发送 Unicode 文本（base64 编码避免 shell 转义问题）
pub fn adb_input_text(adb: &Path, serial: &str, text: &str) -> Result<String, String> {
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    let out = run_command_with_timeout(
        adb,
        &["-s", serial, "shell", "am", "broadcast", "-a", "ADB_INPUT_B64", "--es", "msg", &encoded],
        5000,
    )?;
    let lower = out.to_lowercase();
    if lower.contains("error") {
        return Err(out.trim().to_string());
    }
    Ok(out.trim().to_string())
}

/// 通过 ADBKeyboard 发送带修饰键的组合（如 Ctrl+A）。meta: 4096=META_CTRL_ON
pub fn adb_input_meta(adb: &Path, serial: &str, meta: u32, keycode: u32) -> Result<String, String> {
    let mcode = format!("{},{}", meta, keycode);
    let out = run_command_with_timeout(
        adb,
        &["-s", serial, "shell", "am", "broadcast", "-a", "ADB_INPUT_TEXT", "--es", "mcode", &mcode],
        5000,
    )?;
    Ok(out.trim().to_string())
}

/// 通用 adb shell 命令（不带 -d，适用于 settings/cmd/am 等）
pub fn shell_command(adb: &Path, serial: &str, command: &[&str]) -> Result<String, String> {
    let mut args: Vec<String> = vec!["-s".into(), serial.into(), "shell".into()];
    args.extend(command.iter().map(|arg| (*arg).to_string()));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let text = run_command_with_timeout(adb, &refs, 5000)?;
    let lower = text.to_lowercase();
    if lower.contains("java.lang.")
        || lower.contains("exception")
        || lower.contains("error:")
        || lower.contains("unknown command")
    {
        return Err(text.trim().to_string());
    }
    Ok(text.trim().to_string())
}

/// 在指定显示屏上点击（display_id 来自 scrcpy 扩展投屏会话）
pub fn input_tap(
    adb: &Path,
    serial: &str,
    display_id: Option<u32>,
    x: i32,
    y: i32,
) -> Result<String, String> {
    let d = display_id.map(|v| v.to_string());
    let mut cmd: Vec<&str> = vec!["input"];
    if let Some(ref id) = d {
        cmd.push("-d");
        cmd.push(id);
    }
    let xs = x.to_string();
    let ys = y.to_string();
    cmd.extend_from_slice(&["tap", &xs, &ys]);
    shell_command(adb, serial, &cmd)
}

/// 在指定显示屏上滑动
pub fn input_swipe(
    adb: &Path,
    serial: &str,
    display_id: Option<u32>,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    duration_ms: u64,
) -> Result<String, String> {
    let d = display_id.map(|v| v.to_string());
    let dur = duration_ms.to_string();
    let mut cmd: Vec<&str> = vec!["input"];
    if let Some(ref id) = d {
        cmd.push("-d");
        cmd.push(id);
    }
    let x1s = x1.to_string();
    let y1s = y1.to_string();
    let x2s = x2.to_string();
    let y2s = y2.to_string();
    cmd.extend_from_slice(&["swipe", &x1s, &y1s, &x2s, &y2s, &dur]);
    shell_command(adb, serial, &cmd)
}

/// 截取指定显示屏画面，返回 PNG 字节（base64 由上层处理）
pub fn screencap(adb: &Path, serial: &str, display_id: Option<u32>) -> Result<Vec<u8>, String> {
    let d = display_id.map(|v| v.to_string());
    let mut args: Vec<String> = vec!["-s".into(), serial.into(), "exec-out".into(), "screencap".into(), "-p".into()];
    if let Some(ref id) = d {
        args.push("-d".into());
        args.push(id.clone());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_command_bytes(adb, &refs, 10000)
}

fn run_command_bytes(binary: &Path, args: &[&str], timeout_ms: u64) -> Result<Vec<u8>, String> {
    use std::sync::mpsc;
    use std::time::Duration;
    let binary = binary.to_path_buf();
    let arguments: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let (sender, receiver) = mpsc::channel();
    let b = binary.clone();
    std::thread::spawn(move || {
        let mut cmd = Command::new(&b);
        cmd.args(&arguments);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let result = cmd.output().map(|o| {
            let mut all = o.stdout;
            all.extend_from_slice(&o.stderr);
            all
        });
        let _ = sender.send(result);
    });
    match receiver.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err(format!("命令超时（{}ms）", timeout_ms)),
    }
}

/// scrcpy 快捷键对应的设备动作
pub fn send_device_action(
    adb: &Path,
    serial: &str,
    action: &str,
) -> Result<String, String> {
    match action {
        "expand_notifications" => {
            shell_command(adb, serial, &["cmd", "statusbar", "expand-notifications"])
        }
        "expand_settings" => shell_command(adb, serial, &["cmd", "statusbar", "expand-settings"]),
        "collapse_panels" => shell_command(adb, serial, &["cmd", "statusbar", "collapse"]),
        "rotate_device" => {
            let current = shell_command(adb, serial, &["settings", "get", "system", "user_rotation"])?;
            let value: u32 = current.trim().parse().unwrap_or(0);
            let next = if value % 2 == 1 { 0 } else { 1 };
            shell_command(adb, serial, &["settings", "put", "system", "accelerometer_rotation", "0"])?;
            shell_command(adb, serial, &["settings", "put", "system", "user_rotation", &next.to_string()])
        }
        "screen_off" => shell_command(adb, serial, &["cmd", "power", "sleep"]),
        "screen_on" => shell_command(adb, serial, &["input", "keyevent", "26"]),
        "keyboard_settings" => shell_command(
            adb,
            serial,
            &["am", "start", "-a", "android.settings.HARD_KEYBOARD_SETTINGS"],
        ),
        _ => Err(format!("未知设备动作: {}", action)),
    }
}

/// 通过 scrcpy --list-displays 列出显示屏 id 与分辨率
/// 输出形如 "--display-id=0    (1080x2400)"
pub fn list_displays(scrcpy: &Path, serial: &str) -> Vec<(u32, String)> {
    let mut cmd = Command::new(scrcpy);
    cmd.args(["-s", serial, "--list-displays"]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let output = match cmd.output() {
        Ok(output) => output,
        Err(_) => return Vec::new(),
    };
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let mut displays = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("--display-id=") {
            let id = rest.split_whitespace().next().unwrap_or("").parse::<u32>();
            let size = line
                .find('(')
                .and_then(|start| {
                    line[start + 1..]
                        .find(')')
                        .map(|end| line[start + 1..start + 1 + end].to_string())
                })
                .unwrap_or_default();
            if let Ok(id) = id {
                if !displays.iter().any(|(existing, _)| *existing == id) {
                    displays.push((id, size));
                }
            }
        }
    }
    displays
}

pub fn list_display_ids(scrcpy: &Path, serial: &str) -> Vec<u32> {
    list_displays(scrcpy, serial)
        .into_iter()
        .map(|(id, _)| id)
        .collect()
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
/// 查询屏幕是否点亮（幂等判断的基础）
pub fn is_screen_on(adb: &Path, serial: &str) -> bool {
    let power = run_output(adb, &["-s", serial, "shell", "dumpsys", "power"]);
    power.contains("mWakefulness=Awake")
}

/// 点亮屏幕（基于 display 背光状态判断，兼容「mWakefulness=Awake 但 Display State=OFF」）
/// 用于投屏流：息屏时 screencap 只能抓到全黑帧，必须点亮背光才能取到画面。
pub fn wake_display(adb: &Path, serial: &str) -> Result<(), String> {
    let out = run_output(adb, &["-s", serial, "shell", "dumpsys", "display"]);
    // 内置屏 mState=OFF 表示背光关闭；只要有任一 ON 且不是 OFF 就不动
    let off = out.contains("mState=OFF") || out.contains("Display State=OFF");
    if off {
        let _ = run_output(adb, &["-s", serial, "shell", "input", "keyevent", "26"]);
    }
    Ok(())
}

/// 点亮屏幕（幂等：已亮则什么都不做）
pub fn set_screen_on(adb: &Path, serial: &str) -> Result<(), String> {
    if !is_screen_on(adb, serial) {
        // Android 15+ 直接控制 display power
        let out = run_output(adb, &["-s", serial, "shell", "cmd", "display", "power-on", "0"]);
        let lower = out.to_lowercase();
        if lower.contains("unknown command") || lower.contains("usage:") || lower.contains("error") {
            run_output(adb, &["-s", serial, "shell", "input", "keyevent", "26"]);
        }
    }
    Ok(())
}

/// 熄灭屏幕（幂等：已灭则什么都不做）
pub fn set_screen_off(adb: &Path, serial: &str) -> Result<(), String> {
    if is_screen_on(adb, serial) {
        // Android 15+ 直接控制 display power
        let out = run_output(adb, &["-s", serial, "shell", "cmd", "display", "power-off", "0"]);
        let lower = out.to_lowercase();
        if lower.contains("unknown command") || lower.contains("usage:") || lower.contains("error") {
            // 回退：cmd power sleep，再不行用电源键
            let sleep = run_output(adb, &["-s", serial, "shell", "cmd", "power", "sleep"]);
            let sleep_lower = sleep.to_lowercase();
            if sleep_lower.contains("unknown command") || sleep_lower.contains("usage:") {
                run_output(adb, &["-s", serial, "shell", "input", "keyevent", "26"]);
            }
        }
    }
    Ok(())
}

pub fn lock_device(adb: &Path, serial: &str) -> Result<(), String> {
    set_screen_off(adb, serial)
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

/// 屏幕背光是否点亮（基于 display 的 mScreenState / Display State）。
/// 比 mWakefulness 更准确：存在 "Awake 但 Display OFF" 的状态。
pub fn display_is_on(adb: &Path, serial: &str) -> bool {
    let out = run_output(adb, &["-s", serial, "shell", "dumpsys", "display"]);
    // 只看内置屏（mScreenState 或 Display State），ON 表示亮屏
    for line in out.lines() {
        if line.contains("mScreenState=") {
            return line.contains("ON") && !line.contains("OFF");
        }
    }
    out.contains("Display State=ON") && !out.contains("Display State=OFF")
}

/// 设备是否处于锁屏状态（基于 keyguard 的 deviceLocked）。
/// 无密码规则：锁屏=按电源键熄屏，解锁=按电源键亮屏（亮屏即解锁）。
pub fn device_is_locked(adb: &Path, serial: &str) -> bool {
    let out = run_output(adb, &["-s", serial, "shell", "dumpsys", "trust"]);
    for line in out.lines() {
        if line.contains("deviceLocked=") {
            return line.contains("true");
        }
    }
    // 取不到 keyguard 状态时，退化为：屏幕熄灭视为已锁屏
    !display_is_on(adb, serial)
}

/// 按电源键（keyevent 26），无密码规则下用于锁屏/解锁切换
fn press_power(adb: &Path, serial: &str) {
    let _ = run_output(adb, &["-s", serial, "shell", "input", "keyevent", "26"]);
}

/// 亮屏（幂等）：已亮则跳过
pub fn ensure_screen_on(adb: &Path, serial: &str) -> Result<String, String> {
    if display_is_on(adb, serial) {
        return Ok("already on".into());
    }
    press_power(adb, serial);
    Ok("screen on".into())
}

/// 熄屏（幂等）：已灭则跳过
pub fn ensure_screen_off(adb: &Path, serial: &str) -> Result<String, String> {
    if !display_is_on(adb, serial) {
        return Ok("already off".into());
    }
    press_power(adb, serial);
    Ok("screen off".into())
}

/// 锁屏（幂等）：已锁则跳过；未锁则按电源键熄屏触发锁屏
pub fn ensure_locked(adb: &Path, serial: &str) -> Result<String, String> {
    if device_is_locked(adb, serial) {
        return Ok("already locked".into());
    }
    press_power(adb, serial);
    Ok("locked".into())
}

/// 解锁（幂等，无密码规则）：已解锁（屏幕已亮）则跳过；否则按电源键亮屏
pub fn ensure_unlocked(adb: &Path, serial: &str) -> Result<String, String> {
    if display_is_on(adb, serial) && !device_is_locked(adb, serial) {
        return Ok("already unlocked".into());
    }
    if !display_is_on(adb, serial) {
        press_power(adb, serial); // 亮屏；无密码则直接解锁
        Ok("unlocked by power on".into())
    } else {
        // 屏幕亮但 keyguard 仍锁（有密码）：无密码规则下无法自动解锁，按电源键尝试
        press_power(adb, serial);
        Ok("unlock attempted".into())
    }
}

/// 会话结束后清掉被移到主屏的应用，避免它出现在手机屏幕上
pub fn force_stop_app(adb: &Path, serial: &str, package: &str) -> Result<(), String> {
    let output = run_output(adb, &["-s", serial, "shell", "am", "force-stop", package]);
    if output.to_lowercase().contains("error") {
        return Err(format!("结束应用失败: {}", output.trim()));
    }
    Ok(())
}

/// 查询应用的所有 APK 路径（base + split），供导出/安装使用
pub fn apk_paths(adb: &Path, serial: &str, package: &str) -> Result<Vec<String>, String> {
    let output = run_command_with_timeout(
        adb,
        &["-s", serial, "shell", "pm", "path", package],
        10000,
    )?;
    let mut paths = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if let Some(path) = line.strip_prefix("package:") {
            if !path.is_empty() {
                paths.push(path.to_string());
            }
        }
    }
    if paths.is_empty() {
        return Err(format!("未找到应用 {} 的 APK 路径（系统应用可能无法提取）", package));
    }
    Ok(paths)
}

/// 从设备拉取 APK 到本地目录，返回本地文件列表
/// name_prefix 为 Some 时用它作为文件名（导出到本机用包名），否则用远端原始文件名
pub fn pull_apks(
    adb: &Path,
    serial: &str,
    remote_paths: &[String],
    local_dir: &Path,
    name_prefix: Option<&str>,
) -> Result<Vec<std::path::PathBuf>, String> {
    std::fs::create_dir_all(local_dir).map_err(|e| format!("创建临时目录失败: {}", e))?;
    let mut locals = Vec::new();
    for (index, remote) in remote_paths.iter().enumerate() {
        let file_name = remote
            .rsplit('/')
            .next()
            .unwrap_or("base.apk")
            .to_string();
        let name = match name_prefix {
            Some(prefix) if remote_paths.len() > 1 => format!("{}_{}_{}", prefix, index, file_name),
            Some(prefix) => format!("{}.apk", prefix),
            None if remote_paths.len() > 1 => format!("{}_{}", index, file_name),
            None => file_name,
        };
        let local = local_dir.join(name);
        let local_str = local.to_string_lossy().to_string();
        let output = run_command_with_timeout(
            adb,
            &["-s", serial, "pull", remote, &local_str],
            120000,
        )?;
        let lower = output.to_lowercase();
        if lower.contains("error") || !local.exists() {
            return Err(format!("拉取 APK 失败 {}: {}", remote, output.trim()));
        }
        locals.push(local);
    }
    Ok(locals)
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallFlags {
    pub replace_existing: bool, // -r
    pub allow_downgrade: bool,  // -d
    pub grant_permissions: bool, // -g
    pub allow_test: bool,       // -t
}

/// 安装 APK 到目标设备。多个文件自动使用 install-multiple。
pub fn install_apks(
    adb: &Path,
    serial: &str,
    locals: &[std::path::PathBuf],
    flags: &InstallFlags,
) -> Result<String, String> {
    if locals.is_empty() {
        return Err("没有可安装的 APK 文件".into());
    }
    let mut args: Vec<String> = vec!["-s".into(), serial.into()];
    if locals.len() > 1 {
        args.push("install-multiple".into());
    } else {
        args.push("install".into());
    }
    if flags.replace_existing { args.push("-r".into()); }
    if flags.allow_downgrade { args.push("-d".into()); }
    if flags.grant_permissions { args.push("-g".into()); }
    if flags.allow_test { args.push("-t".into()); }
    for path in locals {
        args.push(path.to_string_lossy().to_string());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    // 超时设大（10分钟）：adb 异常（文件不存在/签名冲突/设备断开）都会自己返回错误并识别，
    // 只有 ColorOS/MIUI 等待用户在手机上点确认时会挂起，需留足时间让用户操作。
    let output = run_command_with_timeout(adb, &refs, 600000).map_err(|e| {
        if e.contains("超时") {
            "安装超时（10分钟）。部分手机（OPPO/ColorOS、小米/MIUI）会弹出安装确认框，请在手机上点击「继续安装」后重试。".to_string()
        } else {
            e
        }
    })?;
    let lower = output.to_lowercase();
    // adb 的失败输出形如 "Failure [INSTALL_FAILED_xxx]" / "failed to stat ..." / "adb.exe: error:"
    if lower.contains("failure")
        || lower.contains("error:")
        || lower.contains("failed to")
        || lower.contains("not found")
    {
        return Err(output.trim().to_string());
    }
    if !lower.contains("success") {
        return Err(format!("安装未成功: {}", output.trim()));
    }
    Ok(output.trim().to_string())
}

/// 探测常见本地模拟器 adb 端口并自动连接（MuMu/夜神/LDPlayer/MEmu 等）
pub fn connect_local_emulators(adb: &Path) -> Vec<String> {
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
    use std::time::Duration;

    const PORTS: [u16; 5] = [7555, 5555, 62001, 5557, 21503];

    fn fingerprint(line: &str) -> String {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        ["product:", "model:", "device:"]
            .iter()
            .map(|prefix| {
                tokens
                    .iter()
                    .find_map(|token| token.strip_prefix(prefix))
                    .unwrap_or("")
            })
            .collect::<Vec<_>>()
            .join("|")
    }

    let mut connected = Vec::new();
    for port in PORTS {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        if TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_err() {
            continue;
        }
        let target = format!("127.0.0.1:{}", port);
        let output = match connect_with_timeout(adb, &target, 1500) {
            Ok(output) => output,
            Err(_) => continue,
        };
        if !output.to_lowercase().contains("connected") {
            continue;
        }

        // 同一模拟器可能监听多个端口，只保留第一个
        let devices = run_output(adb, &["devices", "-l"]);
        let lines: Vec<&str> = devices
            .lines()
            .filter(|line| line.contains(" device ") || line.contains(" device\t"))
            .collect();
        let new_line = lines.iter().find(|line| line.starts_with(&target)).copied();
        if let Some(new_line) = new_line {
            let fp = fingerprint(new_line);
            let duplicate = lines
                .iter()
                .any(|line| !line.starts_with(&target) && fingerprint(line) == fp);
            if duplicate {
                let _ = run_output(adb, &["disconnect", &target]);
                continue;
            }
        }
        connected.push(target);
    }
    connected
}

pub fn connect(adb: &Path, ip: &str) -> String {
    let addr = if ip.contains(':') { ip.to_string() } else { format!("{}:5555", ip) };
    run_output(adb, &["connect", &addr]).trim().to_string()
}

/// 断开 adb 连接（仅网络地址有效）
pub fn disconnect(adb: &Path, serial: &str) -> String {
    run_output(adb, &["disconnect", serial]).trim().to_string()
}

/// 带超时的 adb connect：避免不可达地址卡住整个命令
pub fn connect_with_timeout(adb: &Path, ip: &str, timeout_ms: u64) -> Result<String, String> {
    let addr = if ip.contains(':') { ip.to_string() } else { format!("{}:5555", ip) };
    run_command_with_timeout(adb, &["connect", &addr], timeout_ms).map(|text| text.trim().to_string())
}

/// Android 11+ 无线调试配对：adb pair <host>:<port> <6位配对码>
/// 配对成功后仍需 adb connect 到无线调试页面显示的 IP:连接端口
pub fn pair_device(
    adb: &Path,
    host: &str,
    port: u16,
    code: &str,
) -> Result<String, String> {
    let addr = format!("{}:{}", host.trim(), port);
    let output = run_command_with_timeout(adb, &["pair", &addr, code.trim()], 15000)?;
    let lower = output.to_lowercase();
    if lower.contains("successfully paired") || lower.contains("paired to") {
        Ok(output.trim().to_string())
    } else {
        Err(output.trim().to_string())
    }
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
