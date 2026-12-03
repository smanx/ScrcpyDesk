use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// 一层配置的完整值（默认值 / 合并后的生效值）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceRecord {
    pub serial: String,
    pub name: String,
    pub transport: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigValues {
    pub audio_mode: String,
    pub quality: String,
    pub resolution: String,
    pub flex: bool,
    pub dpi: u32,
    pub bitrate: u32,
    pub fullscreen: bool,
    pub record: bool,
    pub stay_awake: bool,
    pub wake_mode: String,
    pub screen_off: bool,
    pub lock_on_close: bool,
    pub restore_backlight: bool,
    pub auto_reconnect: bool,
    pub hide_app_on_close: bool,
}

impl Default for ConfigValues {
    fn default() -> Self {
        Self {
            audio_mode: "computer".into(),
            quality: "auto".into(),
            resolution: "local".into(),
            flex: false,
            dpi: 0,
            bitrate: 8,
            fullscreen: false,
            record: false,
            stay_awake: true,
            wake_mode: "keep_active".into(),
            screen_off: false,
            lock_on_close: false,
            restore_backlight: true,
            auto_reconnect: false,
            hide_app_on_close: true,
        }
    }
}

/// 稀疏覆盖层：只存被修改过的字段（None = 不覆盖，回落至下层）
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConfigPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flex: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dpi: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fullscreen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stay_awake: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wake_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen_off: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_on_close: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restore_backlight: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_reconnect: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_app_on_close: Option<bool>,
}

impl ConfigPatch {
    /// 将本层覆盖应用到生效值，并记录每个字段的来源层
    pub fn apply(&self, values: &mut ConfigValues, source: &str, sources: &mut HashMap<String, String>) {
        if let Some(v) = &self.audio_mode { values.audio_mode = v.clone(); sources.insert("audio_mode".into(), source.into()); }
        if let Some(v) = &self.quality { values.quality = v.clone(); sources.insert("quality".into(), source.into()); }
        if let Some(v) = &self.resolution { values.resolution = v.clone(); sources.insert("resolution".into(), source.into()); }
        if let Some(v) = self.flex { values.flex = v; sources.insert("flex".into(), source.into()); }
        if let Some(v) = self.dpi { values.dpi = v; sources.insert("dpi".into(), source.into()); }
        if let Some(v) = self.bitrate { values.bitrate = v; sources.insert("bitrate".into(), source.into()); }
        if let Some(v) = self.fullscreen { values.fullscreen = v; sources.insert("fullscreen".into(), source.into()); }
        if let Some(v) = self.record { values.record = v; sources.insert("record".into(), source.into()); }
        if let Some(v) = self.stay_awake { values.stay_awake = v; sources.insert("stay_awake".into(), source.into()); }
        if let Some(v) = &self.wake_mode { values.wake_mode = v.clone(); sources.insert("wake_mode".into(), source.into()); }
        if let Some(v) = self.screen_off { values.screen_off = v; sources.insert("screen_off".into(), source.into()); }
        if let Some(v) = self.lock_on_close { values.lock_on_close = v; sources.insert("lock_on_close".into(), source.into()); }
        if let Some(v) = self.restore_backlight { values.restore_backlight = v; sources.insert("restore_backlight".into(), source.into()); }
        if let Some(v) = self.auto_reconnect { values.auto_reconnect = v; sources.insert("auto_reconnect".into(), source.into()); }
        if let Some(v) = self.hide_app_on_close { values.hide_app_on_close = v; sources.insert("hide_app_on_close".into(), source.into()); }
    }

    /// 合并另一层的覆盖（同字段以新值为准）
    pub fn merge(&mut self, other: &ConfigPatch) {
        if other.audio_mode.is_some() { self.audio_mode = other.audio_mode.clone(); }
        if other.quality.is_some() { self.quality = other.quality.clone(); }
        if other.resolution.is_some() { self.resolution = other.resolution.clone(); }
        if other.flex.is_some() { self.flex = other.flex; }
        if other.dpi.is_some() { self.dpi = other.dpi; }
        if other.bitrate.is_some() { self.bitrate = other.bitrate; }
        if other.fullscreen.is_some() { self.fullscreen = other.fullscreen; }
        if other.record.is_some() { self.record = other.record; }
        if other.stay_awake.is_some() { self.stay_awake = other.stay_awake; }
        if other.wake_mode.is_some() { self.wake_mode = other.wake_mode.clone(); }
        if other.screen_off.is_some() { self.screen_off = other.screen_off; }
        if other.lock_on_close.is_some() { self.lock_on_close = other.lock_on_close; }
        if other.restore_backlight.is_some() { self.restore_backlight = other.restore_backlight; }
        if other.auto_reconnect.is_some() { self.auto_reconnect = other.auto_reconnect; }
        if other.hide_app_on_close.is_some() { self.hide_app_on_close = other.hide_app_on_close; }
    }
}

fn default_controller_expanded() -> bool {
    true
}

/// 顶层持久化结构
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfigStore {
    pub version: u32,
    pub defaults: ConfigValues,
    /// 设备层：serial -> 覆盖
    pub devices: HashMap<String, ConfigPatch>,
    /// APP 层：serial -> package -> 覆盖
    pub apps: HashMap<String, HashMap<String, ConfigPatch>>,
    /// 星标：serial -> [package]
    pub starred: HashMap<String, Vec<String>>,
    pub adb_path: String,
    pub scrcpy_path: String,
    pub last_device: String,
    pub wifi_history: Vec<String>,
    /// 曾出现过的设备（含当前离线），用于在设备页完整展示
    pub device_history: Vec<DeviceRecord>,
    /// 用户主动移除的设备，刷新时不再自动加回历史
    pub removed_devices: Vec<String>,
    /// 投屏悬浮遥控器窗口位置（物理像素）
    pub controller_pos: Option<(i32, i32)>,
    /// 投屏悬浮遥控器是否处于展开态
    #[serde(default = "default_controller_expanded")]
    pub controller_expanded: bool,
    /// 悬浮遥控器当前标签页：device / window
    pub controller_tab: String,
    /// 界面语言：auto / en / zh
    pub language: String,
    /// 界面主题：auto / light / dark
    pub theme: String,
}

impl Default for AppConfigStore {
    fn default() -> Self {
        Self {
            version: 5,
            defaults: ConfigValues::default(),
            devices: HashMap::new(),
            apps: HashMap::new(),
            starred: HashMap::new(),
            adb_path: String::new(),
            scrcpy_path: String::new(),
            last_device: String::new(),
            wifi_history: Vec::new(),
            device_history: Vec::new(),
            removed_devices: Vec::new(),
            controller_pos: None,
            controller_expanded: true,
            controller_tab: "device".into(),
            language: "auto".into(),
            theme: "auto".into(),
        }
    }
}

/// 合并结果：生效值 + 每个字段的来源层（default / device / app）
#[derive(Debug, Clone, Serialize)]
pub struct EffectiveConfig {
    pub values: ConfigValues,
    pub sources: HashMap<String, String>,
}

pub fn resolve(cfg: &AppConfigStore, serial: &str, package: Option<&str>) -> EffectiveConfig {
    let mut values = cfg.defaults.clone();
    let mut sources = HashMap::new();
    for key in ["audio_mode", "quality", "resolution", "flex", "dpi", "bitrate", "fullscreen", "record", "stay_awake", "wake_mode", "screen_off", "lock_on_close", "restore_backlight", "auto_reconnect", "hide_app_on_close"] {
        sources.insert(key.to_string(), "default".to_string());
    }
    if let Some(patch) = cfg.devices.get(serial) {
        patch.apply(&mut values, "device", &mut sources);
    }
    if let Some(pkg) = package {
        if let Some(patch) = cfg.apps.get(serial).and_then(|apps| apps.get(pkg)) {
            patch.apply(&mut values, "app", &mut sources);
        }
    }
    EffectiveConfig { values, sources }
}

pub fn data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("scrcpydesk"))
}

fn get_str(v: &Value, key: &str, default: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or(default).to_string()
}

fn get_bool(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn get_u32(v: &Value, key: &str, default: u32) -> u32 {
    v.get(key).and_then(Value::as_u64).unwrap_or(default as u64) as u32
}

/// 旧版扁平配置迁移：顶层字段全部归入 defaults 层
fn migrate(value: &Value) -> AppConfigStore {
    let mut cfg = AppConfigStore::default();
    cfg.adb_path = get_str(value, "adb_path", "");
    cfg.scrcpy_path = get_str(value, "scrcpy_path", "");
    cfg.last_device = get_str(value, "last_device", "");
    cfg.language = get_str(value, "language", "auto");
    cfg.theme = get_str(value, "theme", "auto");
    cfg.wifi_history = value
        .get("wifi_history")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    cfg.device_history = cfg
        .wifi_history
        .iter()
        .map(|ip| DeviceRecord {
            serial: ip.clone(),
            name: ip.clone(),
            transport: "wifi".into(),
        })
        .collect();
    cfg.defaults = ConfigValues {
        audio_mode: get_str(value, "audio_mode", "computer"),
        quality: get_str(value, "quality", "auto"),
        resolution: get_str(value, "resolution", "default"),
        flex: get_bool(value, "flex", false),
        dpi: get_u32(value, "dpi", 0),
        bitrate: get_u32(value, "bitrate", 8),
        fullscreen: get_bool(value, "fullscreen", false),
        record: get_bool(value, "record", false),
        stay_awake: get_bool(value, "stay_awake", true),
        wake_mode: if get_bool(value, "stay_awake", true) { "keep_active".into() } else { "none".into() },
        screen_off: get_bool(value, "screen_off", false),
        lock_on_close: get_bool(value, "lock_on_close", false),
        restore_backlight: get_bool(value, "restore_backlight", true),
        auto_reconnect: get_bool(value, "auto_reconnect", false),
        hide_app_on_close: get_bool(value, "hide_app_on_close", true),
    };
    cfg
}

/// v2 -> v3：旧的默认档位 high 升级为 auto（跟随分辨率）。
/// 用户显式选择的 low / medium 保留不变。
fn upgrade(cfg: &mut AppConfigStore) {
    if cfg.version < 3 {
        if cfg.defaults.quality == "high" {
            cfg.defaults.quality = "auto".into();
        }
        cfg.version = 3;
    }
    if cfg.version < 4 {
        // 默认分辨率改为「本地（控制端）」；显式覆盖层保持不变
        if cfg.defaults.resolution == "default" {
            cfg.defaults.resolution = "local".into();
        }
        cfg.version = 4;
    }
    if cfg.version < 5 {
        // 旧的 stay_awake 映射到新的唤醒策略：false -> none，true -> keep_active
        if !cfg.defaults.stay_awake {
            cfg.defaults.wake_mode = "none".into();
        }
        for patch in cfg.devices.values_mut() {
            if patch.wake_mode.is_none() {
                if let Some(false) = patch.stay_awake {
                    patch.wake_mode = Some("none".into());
                }
            }
        }
        for apps in cfg.apps.values_mut() {
            for patch in apps.values_mut() {
                if patch.wake_mode.is_none() {
                    if let Some(false) = patch.stay_awake {
                        patch.wake_mode = Some("none".into());
                    }
                }
            }
        }
        if cfg.device_history.is_empty() {
            let mut serials = cfg.wifi_history.clone();
            if !cfg.last_device.is_empty() {
                serials.push(cfg.last_device.clone());
            }
            cfg.device_history = serials
                .into_iter()
                .map(|serial| DeviceRecord {
                    name: serial.clone(),
                    serial,
                    transport: "wifi".into(),
                })
                .collect();
        }
        cfg.version = 5;
    }
}

pub fn load(app: &AppHandle) -> AppConfigStore {
    let path = data_dir(app).join("config.json");
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return AppConfigStore::default(),
    };
    let mut cfg = match serde_json::from_str::<AppConfigStore>(&text) {
        Ok(cfg) if cfg.version >= 2 => cfg,
        _ => {
            let value: Value = serde_json::from_str(&text).unwrap_or_default();
            migrate(&value)
        }
    };
    upgrade(&mut cfg);
    // 兼容已升级到 v5 但没有 device_history 字段的旧配置
    if cfg.device_history.is_empty() {
        let mut serials = cfg.wifi_history.clone();
        if !cfg.last_device.is_empty() {
            serials.push(cfg.last_device.clone());
        }
        cfg.device_history = serials
            .into_iter()
            .map(|serial| DeviceRecord {
                name: serial.clone(),
                serial,
                transport: "wifi".into(),
            })
            .collect();
    }
    cfg
}

pub fn save(app: &AppHandle, cfg: &AppConfigStore) -> Result<(), String> {
    let dir = data_dir(app);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(dir.join("config.json"), text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_overrides_device_overrides_default() {
        let mut cfg = AppConfigStore::default();
        cfg.defaults.bitrate = 8;
        cfg.devices.insert(
            "dev".into(),
            ConfigPatch { bitrate: Some(12), ..Default::default() },
        );
        cfg.apps.entry("dev".into()).or_default().insert(
            "pkg".into(),
            ConfigPatch { bitrate: Some(16), ..Default::default() },
        );

        let app_level = resolve(&cfg, "dev", Some("pkg"));
        assert_eq!(app_level.values.bitrate, 16);
        assert_eq!(app_level.sources["bitrate"], "app");

        let device_level = resolve(&cfg, "dev", None);
        assert_eq!(device_level.values.bitrate, 12);
        assert_eq!(device_level.sources["bitrate"], "device");

        let default_level = resolve(&cfg, "other", Some("pkg"));
        assert_eq!(default_level.values.bitrate, 8);
        assert_eq!(default_level.sources["bitrate"], "default");
    }

    #[test]
    fn v2_default_high_upgrades_to_auto() {
        let mut cfg = AppConfigStore::default();
        cfg.version = 2;
        cfg.defaults.quality = "high".into();
        upgrade(&mut cfg);
        assert_eq!(cfg.defaults.quality, "auto");
        assert_eq!(cfg.defaults.resolution, "local");
        assert_eq!(cfg.version, 5);

        let mut explicit = AppConfigStore::default();
        explicit.version = 2;
        explicit.defaults.quality = "medium".into();
        upgrade(&mut explicit);
        assert_eq!(explicit.defaults.quality, "medium");
    }

    #[test]
    fn sparse_patch_falls_back_to_lower_layers() {
        let mut cfg = AppConfigStore::default();
        cfg.devices.insert(
            "dev".into(),
            ConfigPatch { resolution: Some("1920x1080".into()), ..Default::default() },
        );
        let effective = resolve(&cfg, "dev", None);
        assert_eq!(effective.values.resolution, "1920x1080");
        assert_eq!(effective.values.audio_mode, "computer");
        assert_eq!(effective.sources["audio_mode"], "default");
    }
}
