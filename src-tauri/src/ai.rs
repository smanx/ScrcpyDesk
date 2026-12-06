//! AI 任务：三种大模型协议适配 + 结构化动作白名单执行 + 任务记录/总结回传 + 应用内定时
use crate::{adb, config, scrcpy};
use crate::config::AppConfigStore;
use crate::scrcpy::{CastRequest, SessionInfo, SessionManager};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

// ── 配置与记录类型 ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiApiConfig {
    /// openai | anthropic | gemini
    pub protocol: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub temperature: f32,
    pub timeout_sec: u64,
}
impl Default for AiApiConfig {
    fn default() -> Self {
        Self {
            protocol: "openai".into(),
            base_url: String::new(),
            api_key: String::new(),
            model: String::new(),
            temperature: 0.2,
            timeout_sec: 120,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiControlConfig {
    pub step_interval_ms: u64,
    pub max_steps: usize,
    pub fail_fast: bool,
    pub screenshot_fps: u32,
}
impl Default for AiControlConfig {
    fn default() -> Self {
        Self { step_interval_ms: 300, max_steps: 40, fail_fast: false, screenshot_fps: 1 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiScheduleConfig {
    pub enabled: bool,
    /// daily | interval | once
    pub kind: String,
    pub time: String,
    pub interval_min: u64,
    pub instruction: String,
    pub device: String,
    pub targets: Vec<AiTarget>,
}
impl Default for AiScheduleConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            kind: "daily".into(),
            time: "09:00".into(),
            interval_min: 60,
            instruction: String::new(),
            device: String::new(),
            targets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiHistoryConfig {
    pub keep_records: usize,
    pub summaries_to_inject: usize,
}
impl Default for AiHistoryConfig {
    fn default() -> Self {
        Self { keep_records: 50, summaries_to_inject: 3 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiTarget {
    /// mirror | extended
    pub mode: String,
    pub package: Option<String>,
    /// 该目标的投屏参数覆盖（ConfigPatch 的稀疏 JSON）
    #[serde(default)]
    pub cast: Option<serde_json::Value>,
}

/// 任务级定时：每个保存的任务可单独设置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiTaskSchedule {
    pub enabled: bool,
    /// daily | interval
    pub kind: String,
    pub time: String,
    pub interval_min: u64,
}
impl Default for AiTaskSchedule {
    fn default() -> Self {
        Self { enabled: false, kind: "daily".into(), time: "09:00".into(), interval_min: 60 }
    }
}

/// 可保存、可编辑、可删除、可立刻执行的任务定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiTask {
    pub id: String,
    pub name: String,
    pub instruction: String,
    pub device: String,
    pub targets: Vec<AiTarget>,
    pub schedule: AiTaskSchedule,
    /// 用户可编辑的任务总结：AI 每次运行后回写，用户可在编辑界面修改
    #[serde(default)]
    pub summary: String,
    /// 锁定人工总结：锁定后 AI 运行不再覆盖
    #[serde(default)]
    pub summary_locked: bool,
    /// 最近一次由 AI 生成总结的时间戳
    #[serde(default)]
    pub summary_ai_at: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiStepRecord {
    pub index: usize,
    pub at: String,
    pub action: String,
    pub target: String,
    pub status: String,
    pub detail: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiLogEntry {
    pub at: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiTaskRecord {
    pub id: String,
    /// 来源任务 ID（手动执行为 None）
    pub task_id: Option<String>,
    pub started_at: String,
    pub ended_at: String,
    pub instruction: String,
    pub device: String,
    pub targets: Vec<AiTarget>,
    pub status: String,
    pub summary: String,
    pub previous_summary: String,
    pub steps: Vec<AiStepRecord>,
    pub logs: Vec<AiLogEntry>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub version: u32,
    pub api: AiApiConfig,
    pub control: AiControlConfig,
    /// 旧版全局定时配置，保留字段仅为兼容反序列化；新逻辑用每个任务的 schedule
    pub schedule: AiScheduleConfig,
    pub history: AiHistoryConfig,
    /// 已保存的任务定义（列表）
    pub tasks: Vec<AiTask>,
    /// 执行记录
    pub records: Vec<AiTaskRecord>,
}
impl Default for AiConfig {
    fn default() -> Self {
        Self {
            version: 3,
            api: AiApiConfig::default(),
            control: AiControlConfig::default(),
            schedule: AiScheduleConfig::default(),
            history: AiHistoryConfig::default(),
            tasks: Vec::new(),
            records: Vec::new(),
        }
    }
}

/// 只更新任务列表，避免前端保存任务时误改执行记录
pub fn save_tasks(app: &AppHandle, tasks: Vec<AiTask>) -> Result<AiConfig, String> {
    let mut cfg = load_config(app);
    cfg.tasks = tasks;
    cfg.version = 3;
    save_config(app, &cfg)?;
    Ok(cfg)
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct AiTaskStatus {
    pub running: bool,
    pub id: Option<String>,
    pub instruction: String,
    pub step_index: usize,
    pub cancel_requested: bool,
}

pub struct AiDeps {
    pub app: AppHandle,
    pub config: Arc<Mutex<AppConfigStore>>,
    pub sessions: Arc<SessionManager>,
    pub status: Arc<Mutex<AiTaskStatus>>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
fn stamp() -> String {
    let ms = now_ms();
    format!("{}", ms)
}

pub fn config_path(app: &AppHandle) -> PathBuf {
    config::data_dir(app).join("ai_control.json")
}

pub fn load_config(app: &AppHandle) -> AiConfig {
    let path = config_path(app);
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return AiConfig::default(),
    };
    serde_json::from_str::<AiConfig>(&text).unwrap_or_default()
}

pub fn save_config(app: &AppHandle, cfg: &AiConfig) -> Result<(), String> {
    let dir = config::data_dir(app);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(dir.join("ai_control.json"), text).map_err(|e| e.to_string())
}

// ── 事件 ──

fn emit_log(deps: &AiDeps, record: &mut AiTaskRecord, level: &str, message: &str) {
    let entry = AiLogEntry { at: stamp(), level: level.into(), message: message.into() };
    let _ = deps.app.emit("ai-task-log", &entry);
    record.logs.push(entry.clone());
    let _ = crate::log_cast_event_inner(deps.app.clone(), format!("[ai:{}] {}: {}", record.id, level, message));
}

fn emit_step(deps: &AiDeps, step: &AiStepRecord) {
    let _ = deps.app.emit("ai-task-step", step);
}

// ── 三种协议适配 ──

fn strip_fences(text: &str) -> &str {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("```") {
        let rest = rest.strip_prefix("json").or_else(|| rest.strip_prefix("JSON")).unwrap_or(rest);
        if let Some(end) = rest.rfind("```") {
            return rest[..end].trim();
        }
    }
    t
}

fn extract_text(protocol: &str, data: &Value) -> Result<String, String> {
    if let Some(err) = data.get("error") {
        return Err(format!("API 错误: {}", err));
    }
    let text = match protocol {
        "anthropic" => data
            .get("content")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|c| c.get("text").and_then(Value::as_str))
            .map(str::to_string),
        "gemini" => data
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|p| p.get("text").and_then(Value::as_str))
            .map(str::to_string),
        _ => data
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content").and_then(Value::as_str))
            .map(str::to_string),
    };
    text.ok_or_else(|| format!("无法从响应中提取文本: {}", data.to_string().chars().take(300).collect::<String>()))
}

async fn call_api(cfg: &AiApiConfig, system: &str, history: &[Value], user: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(cfg.timeout_sec.max(10)))
        .build()
        .map_err(|e| e.to_string())?;
    let base = cfg.base_url.trim_end_matches('/');
    let protocol = cfg.protocol.trim().to_lowercase();

    let mut messages: Vec<Value> = Vec::new();
    messages.push(json!({ "role": "user", "content": format!("{}\n\n{}", system, user) }));
    for h in history {
        messages.push(h.clone());
    }
    // Anthropic / Gemini 走单轮拼接，把多轮历史一并放进用户内容
    let mut combined = format!("{}\n\n{}", system, user);
    for h in history {
        if let Some(c) = h.get("content").and_then(Value::as_str) {
            combined.push_str(&format!("\n\n{}", c));
        }
    }

    let (url, body, headers) = match protocol.as_str() {
        "anthropic" => {
            let url = if base.is_empty() {
                "https://api.anthropic.com/v1/messages".into()
            } else {
                format!("{}/v1/messages", base)
            };
            let body = json!({
                "model": cfg.model,
                "max_tokens": 2048,
                "temperature": cfg.temperature,
                "system": system,
                "messages": [{ "role": "user", "content": combined }],
            });
            let mut h = Vec::new();
            h.push(("x-api-key", cfg.api_key.clone()));
            h.push(("anthropic-version", "2023-06-01".into()));
            (url, body, h)
        }
        "gemini" => {
            let key = if cfg.api_key.is_empty() { "" } else { cfg.api_key.as_str() };
            let url = if base.is_empty() {
                format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}", cfg.model, key)
            } else {
                format!("{}/v1beta/models/{}:generateContent?key={}", base, cfg.model, key)
            };
            let body = json!({
                "contents": [{ "role": "user", "parts": [{ "text": combined }] }],
                "generationConfig": { "temperature": cfg.temperature },
            });
            (url, body, Vec::new())
        }
        _ => {
            let url = if base.is_empty() {
                "https://api.openai.com/v1/chat/completions".into()
            } else {
                format!("{}/chat/completions", base)
            };
            let body = json!({
                "model": cfg.model,
                "temperature": cfg.temperature,
                "messages": messages,
            });
            let mut h = Vec::new();
            h.push(("Authorization", format!("Bearer {}", cfg.api_key)));
            (url, body, h)
        }
    };

    let mut req = client.post(&url).json(&body);
    for (k, v) in headers {
        req = req.header(k, v);
    }
    let resp = req.send().await.map_err(|e| format!("请求 {} 失败: {}", url, e))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("HTTP {}: {}", status.as_u16(), text.chars().take(500).collect::<String>()));
    }
    let data: Value = serde_json::from_str(&text).map_err(|e| format!("响应不是 JSON: {}", e))?;
    extract_text(&protocol, &data)
}

// ── 动作解析 ──

#[derive(Debug, Clone, Deserialize)]
struct AiAction {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    app: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    code: u32,
    #[serde(default)]
    keys: Vec<u32>,
    #[serde(default)]
    action: String,
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    #[serde(default)]
    x2: i32,
    #[serde(default)]
    y2: i32,
    #[serde(default)]
    duration_ms: u64,
    #[serde(default)]
    wait_ms: u64,
    #[serde(default)]
    status: String,
    #[serde(default)]
    summary: String,
}

fn parse_actions(text: &str) -> Result<Vec<AiAction>, String> {
    let t = strip_fences(text);
    let start = t.find('{').ok_or_else(|| format!("AI 未返回 JSON: {}", t.chars().take(200).collect::<String>()))?;
    let end = t.rfind('}').ok_or_else(|| "AI 返回的 JSON 不完整".to_string())?;
    let value: Value = serde_json::from_str(&t[start..end + 1])
        .map_err(|e| format!("AI 返回的 JSON 无法解析: {}", e))?;
    let arr = value.get("actions").and_then(Value::as_array)
        .ok_or_else(|| "AI 返回缺少 actions 数组".to_string())?;
    let mut out = Vec::new();
    for a in arr {
        out.push(serde_json::from_value::<AiAction>(a.clone())
            .map_err(|e| format!("动作格式错误: {}", e))?);
    }
    Ok(out)
}

const SYSTEM_PROMPT: &str = r#"你是 ScrcpyDesk 的手机自动化助手。你只能输出 JSON，不要输出解释文字。
格式：{"actions":[ {...}, {...} ]}

可用动作（type 必填）：
- {"type":"start_cast","target":"mirror"} 启动镜像投屏
- {"type":"start_cast","target":"<包名>","mode":"extended"} 启动单应用投屏
- {"type":"stop","target":"mirror|<包名>"} 结束指定投屏
- {"type":"focus","target":"mirror|<包名>"} 聚焦指定投屏悬浮窗
- {"type":"key","target":"...","code":66} 按键（66=回车,4=返回,3=Home）
- {"type":"key_combination","target":"...","keys":[113,29]} 组合键（Ctrl+A）
- {"type":"text","target":"...","text":"你好"} 输入文本（自动用 ADBKeyboard）
- {"type":"device_action","target":"...","action":"expand_notifications|expand_settings|collapse_panels|rotate_device|screen_on|screen_off|keyboard_settings"}
  （注意：Home/返回请用 key 动作：Home=key code 3，返回=key code 4）
- {"type":"tap","target":"...","x":100,"y":200} 点击坐标
- {"type":"swipe","target":"...","x":100,"y":500,"x2":100,"y2":100,"duration_ms":300}
- {"type":"screenshot","target":"..."} 截图查看画面
- {"type":"wait","wait_ms":1000}
- {"type":"get_state","target":"..."} 查看设备状态
- {"type":"finish","status":"success|failed","summary":"本次执行总结"} 结束任务

规则：
1. target 用 "mirror" 表示镜像会话，用包名表示单应用会话。
2. 每次只输出 1-3 个动作，等待执行结果后再继续。
3. 不确定界面时优先 screenshot 或 get_state 观察。
4. 最终必须输出 finish 动作，并给出简明总结。
5. 【严禁空跑】必须在本轮真正执行了至少一个操作动作（start_cast/tap/swipe/key/text/screenshot/device_action 等）之后才能 finish。
   绝对不能只输出 finish 而不做任何操作——即使历史总结显示类似任务以前完成过，本次也必须重新执行指令。"#;

// ── 动作执行 ──

fn adb_path(deps: &AiDeps) -> PathBuf {
    let cfg = deps.config.lock().unwrap();
    adb::resolve(&deps.app, "adb", &cfg.adb_path)
}

fn find_session(sessions: &SessionManager, target: &str) -> Option<SessionInfo> {
    let list = sessions.list();
    if target.is_empty() || target == "mirror" || target == "all" {
        list.into_iter().find(|s| s.mode == "mirror")
    } else {
        list.into_iter().find(|s| s.app.as_deref() == Some(target))
    }
}

struct ActionOutcome { status: String, detail: String }

fn ok(detail: impl Into<String>) -> ActionOutcome {
    ActionOutcome { status: "success".into(), detail: detail.into() }
}
fn fail(detail: impl Into<String>) -> ActionOutcome {
    ActionOutcome { status: "fail".into(), detail: detail.into() }
}

async fn execute_action(deps: &AiDeps, a: &AiAction, device: &str, targets: &[AiTarget]) -> ActionOutcome {
    match a.kind.as_str() {
        "start_cast" => {
            let (mode, app) = if a.mode == "extended" || (!a.app.is_empty() && a.target != "mirror") {
                ("extended", Some(if a.app.is_empty() { a.target.clone() } else { a.app.clone() }))
            } else {
                ("mirror", None)
            };
            // 从任务目标里找匹配的 cast 参数覆盖
            let key = if mode == "extended" { app.as_deref().unwrap_or("") } else { "mirror" };
            let cast_override = targets
                .iter()
                .find(|t| (t.mode == "mirror" && key == "mirror") || t.package.as_deref() == Some(key))
                .and_then(|t| t.cast.clone())
                .and_then(|v| serde_json::from_value::<crate::config::ConfigPatch>(v).ok());
            // 内嵌流服务用 adb screencap 抓屏，息屏时只会得到全黑帧。
            // 除非任务目标显式要求息屏，否则启动前先唤醒物理屏，保证画面可见。
            let want_screen_off = cast_override.as_ref().and_then(|p| p.screen_off).unwrap_or(false)
                || {
                    let cfg = deps.config.lock().unwrap();
                    let eff = crate::config::resolve(&cfg, &device, None);
                    eff.values.screen_off
                };
            if !want_screen_off {
                let adb = adb_path(deps);
                let _ = adb::wake_display(&adb, &device);
            }
            let req = CastRequest {
                serial: device.into(),
                mode: mode.into(),
                app,
                headless: true,
                config_override: cast_override,
            };
            match crate::start_cast_inner(deps.app.clone(), req, deps.config.clone(), deps.sessions.clone()).await {
                Ok(s) => ok(format!("已启动 {} (id={}, display={:?})", s.label, s.id, s.display_id)),
                Err(e) => fail(e),
            }
        }
        "stop" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => {
                    let id = s.id.clone();
                    match scrcpy::SessionManager::stop(&deps.sessions, &id) {
                        Ok(_) => ok(format!("已结束 {}", s.label)),
                        Err(e) => fail(e),
                    }
                }
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "focus" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => match crate::focus_session_inner(s.pid) {
                    Ok(v) if v => ok(format!("已聚焦 {}", s.label)),
                    Ok(_) => fail("聚焦失败".to_string()),
                    Err(e) => fail(e),
                },
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "key" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => {
                    let path = adb_path(deps);
                    match adb::send_keyevent(&path, &s.serial, a.code, s.display_id) {
                        Ok(v) => ok(format!("key {}: {}", a.code, v)),
                        Err(e) => fail(e),
                    }
                }
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "key_combination" | "shortcut" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => {
                    let path = adb_path(deps);
                    match adb::send_keycombination(&path, &s.serial, &a.keys, s.display_id) {
                        Ok(v) => ok(format!("组合键 {:?}: {}", a.keys, v)),
                        Err(e) => fail(e),
                    }
                }
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "text" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => {
                    let path = adb_path(deps);
                    match adb::adb_input_text(&path, &s.serial, &a.text) {
                        Ok(v) => ok(format!("文本已输入: {}", v)),
                        Err(e) => fail(e),
                    }
                }
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "device_action" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => {
                    let path = adb_path(deps);
                    match adb::send_device_action(&path, &s.serial, &a.action) {
                        Ok(v) => ok(format!("设备动作 {}: {}", a.action, v)),
                        Err(e) => fail(e),
                    }
                }
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "tap" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => {
                    let path = adb_path(deps);
                    match adb::input_tap(&path, &s.serial, s.display_id, a.x, a.y) {
                        Ok(v) => ok(format!("点击 ({},{}): {}", a.x, a.y, v)),
                        Err(e) => fail(e),
                    }
                }
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "swipe" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => {
                    let path = adb_path(deps);
                    match adb::input_swipe(&path, &s.serial, s.display_id, a.x, a.y, a.x2, a.y2, a.duration_ms) {
                        Ok(v) => ok(format!("滑动 ({},{})->({},{}): {}", a.x, a.y, a.x2, a.y2, v)),
                        Err(e) => fail(e),
                    }
                }
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "screenshot" => {
            match find_session(&deps.sessions, &a.target) {
                Some(s) => {
                    let path = adb_path(deps);
                    match adb::screencap(&path, &s.serial, s.display_id) {
                        Ok(bytes) => {
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                            let payload = json!({ "target": a.target, "sessionId": s.id, "image": format!("data:image/png;base64,{}", b64) });
                            let _ = deps.app.emit("ai-task-screenshot", payload);
                            ok(format!("截图成功 ({} 字节)", bytes.len()))
                        }
                        Err(e) => fail(e),
                    }
                }
                None => fail(format!("未找到会话 {}", a.target)),
            }
        }
        "wait" => {
            let ms = a.wait_ms.min(30000);
            std::thread::sleep(Duration::from_millis(ms));
            ok(format!("等待 {}ms", ms))
        }
        "get_state" => {
            let sessions = deps.sessions.list();
            let summary = sessions.iter().map(|s| format!("{}({:?}/{})", s.label, s.display_id, s.resolution.clone().unwrap_or_default())).collect::<Vec<_>>().join(", ");
            ok(format!("会话: {}", if summary.is_empty() { "无" } else { &summary }))
        }
        "finish" => ok(format!("finish/{}: {}", a.status, a.summary)),
        other => fail(format!("不支持的动作: {}", other)),
    }
}

// ── 任务执行 ──

pub async fn run_task(
    deps: AiDeps,
    instruction: String,
    device: String,
    targets: Vec<AiTarget>,
    task_id: Option<String>,
) -> Result<AiTaskRecord, String> {
    let cfg = load_config(&deps.app);
    {
        let mut st = deps.status.lock().unwrap();
        if st.running {
            return Err("已有 AI 任务正在执行".into());
        }
        st.running = true;
        st.cancel_requested = false;
        st.step_index = 0;
        st.instruction = instruction.clone();
    }

    let id = format!("ai{}", now_ms());
    let started = stamp();
    // 优先使用任务里用户编辑过的总结；否则回退到最近一次执行记录
    let task_summary = task_id.as_ref()
        .and_then(|tid| cfg.tasks.iter().find(|t| &t.id == tid))
        .map(|t| t.summary.clone())
        .unwrap_or_default();
    let previous_summary = if !task_summary.is_empty() {
        task_summary
    } else {
        cfg.records.iter().rev()
            .find(|r| r.device == device && r.status != "running")
            .map(|r| r.summary.clone())
            .unwrap_or_default()
    };

    let mut record = AiTaskRecord {
        id: id.clone(),
        task_id: task_id.clone(),
        started_at: started.clone(),
        ended_at: String::new(),
        instruction: instruction.clone(),
        device: device.clone(),
        targets: targets.clone(),
        status: "running".into(),
        summary: String::new(),
        previous_summary: previous_summary.clone(),
        steps: Vec::new(),
        logs: Vec::new(),
        duration_ms: 0,
    };
    let _ = deps.app.emit("ai-task-started", &record);

    let history_text = cfg.records.iter().rev()
        .filter(|r| r.device == device && !r.summary.is_empty())
        .take(cfg.history.summaries_to_inject)
        .map(|r| format!("- {} [{}] {}", r.started_at, r.status, r.summary))
        .collect::<Vec<_>>().join("\n");

    let mut user = format!(
        "设备：{}\n目标：{}\n指令：{}\n",
        device,
        targets.iter().map(|t| if t.mode == "mirror" { "mirror".into() } else { t.package.clone().unwrap_or_default() }).collect::<Vec<_>>().join(", "),
        instruction
    );
    // 重要：总结只是「历史参考信息」，绝不能让 AI 误以为本次任务已完成。
    // 之前的措辞（"请参考并延续"、"已找到关于手机，任务完成"）会让模型直接输出 finish 而不执行任何动作。
    user.push_str("\n\n【重要规则】上面的「指令」是本次必须重新执行的任务。下面的总结只是过去执行的历史参考，");
    user.push_str("不代表本次已完成。即使总结里写着「任务完成」「已找到xxx」，你也必须重新执行本次指令的操作（点击、输入、截图等），");
    user.push_str("只有在本轮真正执行了动作之后才能输出 finish 结束。禁止仅凭历史总结就直接 finish。\n");
    if !previous_summary.is_empty() {
        user.push_str(&format!("\n上一次执行的历史总结（仅供参考，不代表本次已完成）：\n{}\n", previous_summary));
    }
    if !history_text.is_empty() {
        user.push_str(&format!("\n更多历史总结（仅供参考）：\n{}\n", history_text));
    }

    let mut conversation: Vec<Value> = Vec::new();
    let mut final_status = "failed".to_string();
    let mut final_summary = String::new();
    let mut step_index = 0usize;
    let start = now_ms();
    let max_steps = cfg.control.max_steps.max(1);

    'outer: for _round in 0..(max_steps / 2 + 2) {
        if deps.status.lock().unwrap().cancel_requested {
            final_status = "cancelled".into();
            final_summary = "用户取消任务".into();
            break;
        }

        let reply = match call_api(&cfg.api, SYSTEM_PROMPT, &conversation, &user).await {
            Ok(r) => r,
            Err(e) => {
                emit_log(&deps, &mut record, "error", &format!("AI 请求失败: {}", e));
                final_summary = format!("AI 请求失败：{}", e);
                break 'outer;
            }
        };
        emit_log(&deps, &mut record, "info", &format!("AI 回复已收到（{} 字）", reply.len()));

        let actions = match parse_actions(&reply) {
            Ok(a) => a,
            Err(e) => {
                emit_log(&deps, &mut record, "error", &format!("动作解析失败: {}", e));
                final_summary = format!("AI 输出解析失败：{}", e);
                break 'outer;
            }
        };

        let mut results = Vec::new();
        for a in &actions {
            if deps.status.lock().unwrap().cancel_requested {
                final_status = "cancelled".into();
                final_summary = "用户取消任务".into();
                break 'outer;
            }
            if step_index >= max_steps {
                emit_log(&deps, &mut record, "warn", "达到最大步数限制");
                break 'outer;
            }
            step_index += 1;
            {
                let mut st = deps.status.lock().unwrap();
                st.step_index = step_index;
            }
            let t0 = now_ms();
            let outcome = execute_action(&deps, a, &device, &targets).await;
            let step = AiStepRecord {
                index: step_index,
                at: stamp(),
                action: a.kind.clone(),
                target: a.target.clone(),
                status: outcome.status.clone(),
                detail: outcome.detail.chars().take(600).collect(),
                duration_ms: now_ms() - t0,
            };
            emit_step(&deps, &step);
            emit_log(&deps, &mut record, if step.status == "fail" { "warn" } else { "info" },
                &format!("步骤 {}: {} -> {} ({})", step_index, step.action, step.status, step.detail));
            record.steps.push(step.clone());
            results.push(format!("步骤{} [{}] {} 结果: {} - {}", step_index, a.kind, a.target, outcome.status, outcome.detail));

            if a.kind == "finish" {
                final_status = if a.status == "failed" { "failed".into() } else { "success".into() };
                final_summary = a.summary.clone();
                break 'outer;
            }
            if outcome.status == "fail" && cfg.control.fail_fast {
                final_status = "failed".into();
                final_summary = format!("步骤 {} 失败：{}", step_index, outcome.detail);
                break 'outer;
            }
            let interval = cfg.control.step_interval_ms.min(5000);
            if interval > 0 { std::thread::sleep(Duration::from_millis(interval)); }
        }
        conversation.push(json!({ "role": "assistant", "content": reply }));
        conversation.push(json!({ "role": "user", "content": format!("执行结果：\n{}", results.join("\n")) }));
    }

    if final_summary.is_empty() {
        let succeeded = record.steps.iter().filter(|s| s.status == "success").count();
        let failed = record.steps.iter().filter(|s| s.status == "fail").count();
        final_summary = format!("共执行 {} 步（成功 {}，失败 {}），未收到 finish 总结。", record.steps.len(), succeeded, failed);
    }

    // 空跑防护：如果整个任务没有执行任何真实操作动作（只有 finish），
    // 即使 AI 报告成功也不算成功，避免「0ms 直接成功」的假象。
    let real_actions = record.steps.iter()
        .filter(|s| !matches!(s.action.as_str(), "finish" | "wait" | "get_state"))
        .count();
    if real_actions == 0 {
        final_status = "failed".into();
        final_summary = format!(
            "任务空跑：AI 未执行任何操作（仅输出 finish）。可能受了历史总结影响。总结：{}",
            final_summary
        );
        emit_log(&deps, &mut record, "warn", "检测到空跑：没有执行任何操作动作，判定为失败");
    }

    record.ended_at = stamp();
    record.duration_ms = now_ms() - start;
    record.status = final_status;
    record.summary = final_summary.clone();
    let done_msg = format!("任务结束: {} - {}", record.status, record.summary);
    emit_log(&deps, &mut record, "info", &done_msg);

    // 写入记录（限制保留条数），并把 AI 生成的总结回写到任务（未锁定时）
    {
        let mut c = load_config(&deps.app);
        c.records.push(record.clone());
        while c.records.len() > cfg.history.keep_records.max(1) {
            c.records.remove(0);
        }
        if let Some(ref tid) = task_id {
            if let Some(t) = c.tasks.iter_mut().find(|t| &t.id == tid) {
                if !t.summary_locked {
                    t.summary = final_summary.clone();
                    t.summary_ai_at = stamp();
                    t.updated_at = stamp();
                }
            }
        }
        let _ = save_config(&deps.app, &c);
    }
    let _ = deps.app.emit("ai-task-done", &record);
    {
        let mut st = deps.status.lock().unwrap();
        st.running = false;
        st.id = None;
        st.step_index = 0;
    }
    Ok(record)
}

pub fn cancel_task(status: &Arc<Mutex<AiTaskStatus>>) {
    let mut st = status.lock().unwrap();
    if st.running { st.cancel_requested = true; }
}

pub fn task_status(status: &Arc<Mutex<AiTaskStatus>>) -> AiTaskStatus {
    status.lock().unwrap().clone()
}

// ── 应用内定时 ──

pub fn spawn_scheduler(deps: AiDeps) {
    std::thread::spawn(move || {
        // task_id -> 上次触发标记（日期字符串或毫秒时间戳）
        let mut last_run: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        loop {
            std::thread::sleep(Duration::from_secs(10));
            if deps.status.lock().unwrap().running { continue; }
            let cfg = load_config(&deps.app);

            for task in &cfg.tasks {
                if !task.schedule.enabled || task.device.is_empty() || task.instruction.trim().is_empty() {
                    continue;
                }
                let key = task.id.clone();
                let due = match task.schedule.kind.as_str() {
                    "interval" => {
                        let last = last_run.get(&key).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                        now_ms().saturating_sub(last) >= task.schedule.interval_min.max(1) * 60_000
                    }
                    _ => {
                        let local = chrono::Local::now();
                        let day = local.format("%Y-%m-%d").to_string();
                        let hm = local.format("%H:%M").to_string();
                        hm == task.schedule.time && last_run.get(&key).map(String::as_str) != Some(day.as_str())
                    }
                };
                if !due { continue; }

                last_run.insert(
                    key,
                    if task.schedule.kind == "interval" { now_ms().to_string() }
                    else { chrono::Local::now().format("%Y-%m-%d").to_string() },
                );
                let d = deps.clone_for_task();
                let t = task.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = run_task(d, t.instruction, t.device, t.targets, Some(t.id)).await;
                });
            }
        }
    });
}

impl AiDeps {
    pub fn clone_for_task(&self) -> AiDeps {
        AiDeps {
            app: self.app.clone(),
            config: self.config.clone(),
            sessions: self.sessions.clone(),
            status: self.status.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_actions_accepts_fenced_json() {
        let text = "```json\n{\"actions\":[{\"type\":\"start_cast\",\"target\":\"mirror\"},{\"type\":\"finish\",\"status\":\"success\",\"summary\":\"done\"}]}\n```";
        let actions = parse_actions(text).unwrap();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].kind, "start_cast");
        assert_eq!(actions[1].summary, "done");
    }

    #[test]
    fn parse_actions_rejects_missing_actions() {
        assert!(parse_actions("{\"foo\":1}").is_err());
        assert!(parse_actions("not json").is_err());
    }

    #[test]
    fn task_cast_params_override_config_values() {
        // 任务目标里的 cast 参数（稀疏 JSON）应能还原为 ConfigPatch 并覆盖生效值
        let target: AiTarget = serde_json::from_str(r#"{
            "mode":"mirror","package":null,
            "cast":{"audio_mode":"device","quality":"low","bitrate":4,"screen_off":true,"resolution":"720x1280"}
        }"#).unwrap();
        let patch: crate::config::ConfigPatch =
            serde_json::from_value(target.cast.unwrap()).unwrap();
        let mut values = crate::config::ConfigValues::default();
        let mut sources = std::collections::HashMap::new();
        patch.apply(&mut values, "task", &mut sources);
        assert_eq!(values.audio_mode, "device");
        assert_eq!(values.quality, "low");
        assert_eq!(values.bitrate, 4);
        assert!(values.screen_off);
        assert_eq!(values.resolution, "720x1280");
        assert_eq!(sources["bitrate"], "task");
    }

    #[test]
    fn task_summary_is_editable_and_lockable() {
        // 老任务配置（无 summary 字段）应能兼容反序列化
        let old: AiTask = serde_json::from_str(r#"{
            "id":"t1","name":"n","instruction":"i","device":"d",
            "targets":[],"schedule":{"enabled":false,"kind":"daily","time":"09:00","interval_min":60},
            "created_at":"1","updated_at":"1"
        }"#).unwrap();
        assert_eq!(old.summary, "");
        assert!(!old.summary_locked);

        // 用户编辑并锁定总结后，应能完整保存/还原
        let edited = AiTask {
            summary: "用户手写的总结".into(),
            summary_locked: true,
            summary_ai_at: "123".into(),
            ..old
        };
        let json = serde_json::to_string(&edited).unwrap();
        let back: AiTask = serde_json::from_str(&json).unwrap();
        assert_eq!(back.summary, "用户手写的总结");
        assert!(back.summary_locked);
        assert_eq!(back.summary_ai_at, "123");
    }

    #[test]
    fn config_defaults_and_record_roundtrip() {
        let cfg = AiConfig::default();
        assert_eq!(cfg.version, 3);
        assert_eq!(cfg.api.protocol, "openai");
        let rec = AiTaskRecord {
            id: "ai1".into(), task_id: None, started_at: "1".into(), ended_at: "2".into(),
            instruction: "test".into(), device: "dev".into(), targets: vec![],
            status: "success".into(), summary: "ok".into(), previous_summary: "prev".into(),
            steps: vec![], logs: vec![], duration_ms: 5,
        };
        let json = serde_json::to_string(&rec).unwrap();
        let back: AiTaskRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back.summary, "ok");
        assert_eq!(back.previous_summary, "prev");
    }
}
