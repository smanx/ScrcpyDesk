import { reactive } from 'vue'

const en = {
  settings: 'Settings',
  notFoundScrcpy: 'scrcpy not found',
  activeSessions: 'Active sessions',
  copyCommand: 'Copy command',
  stopSession: 'Stop',
  footer: 'Powered by scrcpy + adb · Runs locally, no data uploaded',
  cancel: 'Cancel',
  save: 'Save',
  saved: 'Saved',
  refresh: 'Refresh',
  connect: 'Connect',
  auto: 'Auto',
  english: 'English',
  chinese: '中文',
  light: 'Light',
  dark: 'Dark',
  followSystem: 'Follow system',
  languageLabel: 'Language',
  themeLabel: 'Theme',
  binaryLabel: 'External binaries',
  binaryHint: 'Bundled binaries are used by default. Leave empty to use them.',
  adbPath: 'adb path',
  scrcpyPath: 'scrcpy path',
  pathPlaceholder: 'Empty = bundled',
  notDetected: 'Not detected',
  saveSettings: 'Save settings',
  settingsSaved: 'Settings saved',

  deviceTitle: 'Select a device',
  deviceSubtitle: 'Choose a device to browse and launch apps remotely',
  wifi: 'WiFi',
  usb: 'USB',
  connected: 'Connected',
  unauthorizedHint: 'Tap "Allow" on your phone',
  emptyTitle: 'No devices detected',
  emptyHint: 'Connect your phone with USB debugging enabled, then refresh',
  refreshDevices: 'Refresh devices',
  connectWifi: 'Connect via WiFi',
  devicesAvailable: '{n} device(s) available',
  offline: 'Offline',
  connectAction: 'Connect',
  deviceConnected: 'Connected to {name}',
  deviceConnectFailed: 'Failed to connect to {name}: {reason}',
  wifiModalTitle: 'Connect via WiFi',
  wifiPlaceholder: 'e.g. 192.168.1.23:5555',
  wifiHint: 'Enable wireless debugging over USB first, or use the same LAN.',
  enableWifi: 'Enable wireless debugging',
  wifiEnabled: 'WiFi casting enabled at {ip}',

  searchPlaceholder: 'Search app name or package',
  appsCount: '{n} apps',
  mirrorScreen: 'Mirror',
  frequent: 'Favorites',
  allApps: 'All apps',
  noMatch: 'No matching apps',
  noApps: 'App list unavailable. Tap Refresh or check USB debugging authorization.',
  refreshApps: 'Refresh',
  updating: 'Updating app list in the background',
  advancedTitle: 'Advanced options & configuration',
  configNote: 'Priority: APP config > Device config > Defaults. Right-click an app to favorite or configure it.',
  startEmpty: 'Start empty virtual display',
  deviceConfig: 'Device config…',
  defaultConfig: 'Default config…',
  menuStar: 'Add to favorites',
  menuUnstar: 'Remove from favorites',
  menuAppConfig: 'App config…',
  menuClearApp: 'Clear app overrides',
  toastStarted: 'Casting started',
  audioFallback: 'This device has no Opus encoder; audio was switched to AAC automatically.',
  toastStopped: 'Session stopped',
  toastCopied: 'Command copied',
  toastClearedApp: 'App overrides cleared',
  castFailed: 'Casting failed',
  errorDetail: 'Technical details',
  copyDetail: 'Copy details',
  reasonVirtualDisplay: 'This Android version blocks trusted virtual displays (ADD_TRUSTED_DISPLAY). Extended casting is not available here. Use "Mirror" instead, or try a device on a different Android version.',
  reasonAudio: 'The device could not provide a compatible audio encoder. Try setting audio to "Phone only".',
  reasonStartup: 'scrcpy exited immediately after launch. The device or the selected options may be incompatible.',
  reasonSpawn: 'scrcpy could not be started. Check the binary path in Settings.',
  reasonValidation: 'This device or configuration does not support the selected option.',
  reasonGeneric: 'Check the details below for more information.',
  disconnectActions: 'On disconnect',
  lockOnClose: 'Lock controlled device',
  lockOnCloseHint: 'Turn off the controlled screen only when this is the last active session on that device. This overrides "Restore backlight".',
  restoreBacklight: 'Restore backlight',
  restoreBacklightHint: 'Restore the controlled device backlight when disconnecting.',
  autoReconnect: 'Auto reconnect',
  autoReconnectHint: 'Reconnect automatically after an unexpected disconnect.',
  duplicateCastTitle: 'App already casting',
  duplicateCastMessage: '{name} is already casting on this device ({n} window(s)). Multiple instances depend on app support; another window may freeze.',
  openOriginal: 'Open original',
  openNewCast: 'Start new cast',
  appCasting: 'Casting',
  castCount: '{n} casts',
  hideAppOnClose: 'Hide app on phone after casting',
  hideAppOnCloseHint: 'End the app when its virtual display closes so it does not appear on the phone screen.',
  wakeMode: 'Keep screen on',
  wakeKeepActive: 'Keep active (recommended)',
  wakeStayAwake: 'Stay awake (global setting)',
  wakeNone: 'Do not change',
  selectDeviceFirst: 'Please select a device first.',
  connectRequested: 'Connection request sent',
  tileHint: 'Right-click to favorite or configure',
  sessionMirror: 'Screen mirroring',
  sessionExtended: 'Extended display',
  sessionExtendedApp: 'Extended display · {name}',
  remoteTitle: 'Cast remote',
  remoteHome: 'Home',
  remoteBack: 'Back',
  remoteRecents: 'Recents',
  volumeUp: 'Volume up',
  volumeDown: 'Volume down',
  remotePower: 'Power',
  remoteCollapse: 'Collapse',
  remoteDeviceTab: 'Device',
  remoteWindowTab: 'Window',
  remoteMenu: 'Menu',
  remoteCopy: 'Copy',
  remoteCut: 'Cut',
  remotePaste: 'Paste',
  remoteNotifications: 'Notifications',
  remoteQuickSettings: 'Quick settings',
  remoteCollapsePanels: 'Collapse panels',
  remoteRotateScreen: 'Rotate screen',
  remoteScreenOff: 'Screen off',
  remoteScreenOn: 'Screen on',
  remoteKeyboardSettings: 'Keyboard',
  remoteQuit: 'Stop cast',
  remoteFullscreen: 'Fullscreen',
  remotePause: 'Pause',
  remoteResume: 'Resume',
  remoteResetVideo: 'Reset video',
  remotePixelPerfect: '1:1 pixels',
  remoteRemoveBlackbars: 'Fit window',
  remoteRotateLeft: 'Rotate left',
  remoteRotateRight: 'Rotate right',
  remoteFlipH: 'Flip H',
  remoteFlipV: 'Flip V',
  remoteFps: 'FPS counter',

  titleDefault: 'Default config',
  titleDevice: 'Device config · {name}',
  titleApp: 'App config · {name}',
  legendDefault: 'Defaults',
  legendDevice: 'Device',
  legendApp: 'APP',
  legendHint: '(dot = source of the effective value)',
  resolution: 'Resolution',
  ppi: 'PPI / DPI',
  ppiHint: '0 = use the remote device pixel density; common values: 160 / 240 / 320',
  resolutionHint: 'Remote = size and density of the controlled phone; Local = current monitor resolution of this PC',
  sound: 'Audio',
  quality: 'Quality',
  bitrate: 'Bitrate (Mbps)',
  fullscreen: 'Start fullscreen',
  record: 'Record screen',
  stayAwake: 'Keep awake',
  screenOff: 'Turn phone screen off',
  qualityNote: 'Quality defaults to "Follow resolution": no size cap, so the encoded size equals the virtual display (extended) or the phone screen (mirror). Pick a fixed value to cap encoding size.',
  clearLayer: 'Clear overrides',
  clearDone: 'Overrides cleared',
  optionResDevice: 'Remote (controlled)',
  optionResLocal: 'Local (controller)',
  optionRes720: '720 × 1280 (portrait)',
  optionRes1080: '1080 × 1920 (FHD portrait)',
  optionRes1280: '1280 × 720 (landscape)',
  optionRes1920: '1920 × 1080 (FHD landscape)',
  optionRes2560: '2560 × 1440 (2K landscape)',
  optionResCustom: 'Custom size…',
  optionAudioDevice: 'Phone only',
  optionAudioComputer: 'PC only',
  optionAudioBoth: 'Both',
  optionQualityAuto: 'Follow resolution (default)',
  optionQualityLow: 'Smooth (800)',
  optionQualityMedium: 'Balanced (1280)',
  optionQualityHigh: 'High (1920)',
  width: 'Width',
  height: 'Height',
  pixels: 'px',
}

const zh = {
  settings: '设置',
  notFoundScrcpy: '未找到 scrcpy',
  activeSessions: '运行中的会话',
  copyCommand: '复制命令',
  stopSession: '结束',
  footer: '基于 scrcpy + adb · 本地运行，不上传任何数据',
  cancel: '取消',
  save: '保存',
  saved: '已保存',
  refresh: '刷新',
  connect: '连接',
  auto: '自动',
  english: 'English',
  chinese: '中文',
  light: '浅色',
  dark: '深色',
  followSystem: '跟随系统',
  languageLabel: '语言',
  themeLabel: '主题',
  binaryLabel: '外部二进制',
  binaryHint: '默认使用随应用附带的版本。留空即使用自带版本。',
  adbPath: 'adb 路径',
  scrcpyPath: 'scrcpy 路径',
  pathPlaceholder: '留空 = 随应用附带',
  notDetected: '未检测到',
  saveSettings: '保存设置',
  settingsSaved: '设置已保存',

  deviceTitle: '选择设备',
  deviceSubtitle: '选择一台设备后，即可查看应用并远程启动',
  wifi: 'WiFi',
  usb: 'USB',
  connected: '已连接',
  unauthorizedHint: '请在手机上点击「允许」',
  emptyTitle: '未检测到设备',
  emptyHint: '插入手机并开启「USB 调试」，然后点击刷新',
  refreshDevices: '刷新设备',
  connectWifi: '连接 WiFi 设备',
  devicesAvailable: '{n} 台设备可用',
  offline: '未连接',
  connectAction: '连接',
  deviceConnected: '已连接 {name}',
  deviceConnectFailed: '连接 {name} 失败：{reason}',
  wifiModalTitle: '连接 WiFi 设备',
  wifiPlaceholder: '例如 192.168.1.23:5555',
  wifiHint: '设备需先通过 USB 开启无线调试，或使用同一局域网。',
  enableWifi: '开启无线调试',
  wifiEnabled: '已启用无线投屏：{ip}',

  searchPlaceholder: '搜索应用名称或包名',
  appsCount: '共 {n} 个应用',
  mirrorScreen: '镜像',
  frequent: '常用',
  allApps: '全部应用',
  noMatch: '没有匹配的应用',
  noApps: '未获取到应用列表，点击「刷新」重试或检查 USB 调试授权',
  refreshApps: '刷新',
  updating: '正在后台更新应用列表',
  advancedTitle: '高级选项与配置',
  configNote: '配置优先级：APP 配置 > 设备配置 > 默认配置。右键 App 可收藏或单独配置。',
  startEmpty: '启动空扩展屏',
  deviceConfig: '设备配置…',
  defaultConfig: '默认配置…',
  menuStar: '收藏',
  menuUnstar: '取消收藏',
  menuAppConfig: '应用配置…',
  menuClearApp: '清除应用覆盖',
  toastStarted: '投屏已启动',
  audioFallback: '设备不支持 Opus 编码，已自动切换为 AAC 音频。',
  toastStopped: '会话已停止',
  toastCopied: '命令已复制',
  toastClearedApp: '已清除该应用的独立配置',
  castFailed: '投屏启动失败',
  errorDetail: '技术详情',
  copyDetail: '复制详情',
  reasonVirtualDisplay: '当前 Android 版本限制了虚拟屏创建（ADD_TRUSTED_DISPLAY 权限），无法使用扩展投屏。可以改用「镜像」投屏，或换用其他 Android 版本的设备。',
  reasonAudio: '设备无法提供兼容的音频编码器。可以把声音改为「只在手机」后再试。',
  reasonStartup: 'scrcpy 启动后立即退出，可能是设备或所选参数不兼容。',
  reasonSpawn: '无法启动 scrcpy，请检查设置中的二进制路径。',
  reasonValidation: '当前设备或配置不支持所选选项。',
  reasonGeneric: '详情见下方信息。',
  disconnectActions: '断开时操作',
  lockOnClose: '断开时锁定',
  lockOnCloseHint: '仅当这是该设备上最后一个投屏会话时，断开后才锁定被控端；设置此项后「断开时恢复背光」不再生效。',
  restoreBacklight: '断开时恢复背光',
  restoreBacklightHint: '断开时自动恢复被控端背光。',
  autoReconnect: '自动重连',
  autoReconnectHint: '当意外断开时，自动重新连接。',
  duplicateCastTitle: '应用已在投屏',
  duplicateCastMessage: '{name} 已在这台设备上投屏（{n} 个窗口）。多实例取决于 App 自身支持，其他窗口可能会冻结。',
  openOriginal: '打开原应用',
  openNewCast: '打开新投屏',
  appCasting: '投屏中',
  castCount: '{n} 个投屏',
  hideAppOnClose: '关闭投屏后不在手机显示',
  hideAppOnCloseHint: '虚拟屏关闭时结束该应用，避免它出现在手机主屏上。',
  wakeMode: '屏幕常亮',
  wakeKeepActive: '保持活跃（官方推荐）',
  wakeStayAwake: '系统常亮（全局设置）',
  wakeNone: '不设置',
  selectDeviceFirst: '请先选择一台设备。',
  connectRequested: '已发送连接请求',
  tileHint: '右键可收藏或配置',
  sessionMirror: '镜像投屏',
  sessionExtended: '扩展投屏',
  sessionExtendedApp: '扩展投屏 · {name}',
  remoteTitle: '投屏遥控器',
  remoteHome: '主页',
  remoteBack: '返回',
  remoteRecents: '多任务',
  volumeUp: '音量加',
  volumeDown: '音量减',
  remotePower: '电源',
  remoteCollapse: '收起',
  remoteDeviceTab: '设备',
  remoteWindowTab: '窗口',
  remoteMenu: '菜单',
  remoteCopy: '复制',
  remoteCut: '剪切',
  remotePaste: '粘贴',
  remoteNotifications: '通知栏',
  remoteQuickSettings: '快捷设置',
  remoteCollapsePanels: '收起面板',
  remoteRotateScreen: '旋转屏幕',
  remoteScreenOff: '关屏',
  remoteScreenOn: '亮屏',
  remoteKeyboardSettings: '键盘设置',
  remoteQuit: '退出投屏',
  remoteFullscreen: '全屏',
  remotePause: '暂停',
  remoteResume: '继续',
  remoteResetVideo: '重置视频',
  remotePixelPerfect: '1:1 像素',
  remoteRemoveBlackbars: '去黑边',
  remoteRotateLeft: '左旋转',
  remoteRotateRight: '右旋转',
  remoteFlipH: '水平翻转',
  remoteFlipV: '垂直翻转',
  remoteFps: '帧率显示',

  titleDefault: '默认配置',
  titleDevice: '设备配置 · {name}',
  titleApp: '应用配置 · {name}',
  legendDefault: '默认层',
  legendDevice: '设备层',
  legendApp: 'APP 层',
  legendHint: '（色点表示当前生效值的来源）',
  resolution: '分辨率',
  ppi: 'PPI / DPI',
  ppiHint: '0 = 使用远端设备的像素密度；常用 160 / 240 / 320',
  resolutionHint: '远端 = 被控端手机的屏幕尺寸/密度；本地 = 启动时读取控制端当前显示器分辨率',
  sound: '声音',
  quality: '清晰度',
  bitrate: '码率 (Mbps)',
  fullscreen: '全屏启动',
  record: '开始录屏',
  stayAwake: '保持唤醒',
  screenOff: '关闭手机屏幕',
  qualityNote: '清晰度默认「跟随分辨率」：不限制编码尺寸，扩展投屏时画面尺寸等于虚拟屏分辨率、镜像投屏时等于手机原分辨率；选固定值会限制编码尺寸上限。',
  clearLayer: '清除本层覆盖',
  clearDone: '本层覆盖已清除',
  optionResDevice: '远端（被控端）',
  optionResLocal: '本地（控制端）',
  optionRes720: '720 × 1280（手机竖屏）',
  optionRes1080: '1080 × 1920（全高清竖屏）',
  optionRes1280: '1280 × 720（横屏）',
  optionRes1920: '1920 × 1080（全高清横屏）',
  optionRes2560: '2560 × 1440（2K 横屏）',
  optionResCustom: '自定义宽高…',
  optionAudioDevice: '只在手机',
  optionAudioComputer: '只在电脑',
  optionAudioBoth: '两端都响',
  optionQualityAuto: '跟随分辨率（默认）',
  optionQualityLow: '流畅（800）',
  optionQualityMedium: '均衡（1280）',
  optionQualityHigh: '高清（1920）',
  width: '宽',
  height: '高',
  pixels: '像素',
}

const backendErrors = {
  '未找到 adb。请在设置中指定路径，或运行 npm run binaries。': 'adb not found. Set a custom path in Settings or run npm run binaries.',
  '未找到 adb。': 'adb not found.',
  '未找到 scrcpy。请运行 npm run binaries 或在设置中指定路径。': 'scrcpy not found. Run npm run binaries or set a custom path in Settings.',
  '扩展投屏需要 scrcpy 3.0 或以上版本，请更新二进制。': 'Extended casting requires scrcpy 3.0 or newer. Please update the binaries.',
  '两端同时发声需要 Android 13 或以上版本。': 'Audio on both ends requires Android 13 or newer.',
  '该设备无法捕获音频，请选择「只在手机发声」。': 'This device cannot capture audio. Please select "Phone only".',
  '未获取到应用列表。请确认设备已连接且 USB 调试已授权。': 'No app list available. Check the connection and USB debugging authorization.',
  '请先选择一台设备。': 'Please select a device first.',
  '会话不存在或已结束': 'Session not found or already stopped',
  '无法创建日志目录': 'Failed to create log directory',
  '无法创建日志文件': 'Failed to create log file',
  '启动 scrcpy 失败': 'Failed to start scrcpy',
  'scrcpy 启动后立即退出。日志:': 'scrcpy exited immediately. Log:',
  '无法创建虚拟屏': 'Cannot create virtual display',
  '音频编码不兼容': 'Incompatible audio codec',
  'scrcpy 启动失败': 'scrcpy failed to start',
  '无法启动 scrcpy': 'Cannot start scrcpy',
  '未找到 scrcpy': 'scrcpy not found',
  '版本过低': 'Version too old',
  '系统版本不支持': 'Unsupported Android version',
  '关闭屏幕失败': 'Failed to turn off the screen',
  '结束应用失败': 'Failed to stop the app',
  '加白名单失败': 'Failed to whitelist the app',
  '会话状态锁定失败': 'Failed to lock session state',
  'ScrcpyDesk 启动失败': 'Failed to start ScrcpyDesk',
  '开启 TCP 模式失败': 'Failed to enable TCP mode',
  '未获取到设备 IP，请确认手机已连接 WiFi 网络。': 'Could not get the device IP. Make sure the phone is connected to WiFi.',
  '连接 WiFi 失败': 'Failed to connect over WiFi',
}

export const localeState = reactive({ language: 'auto', current: 'en' })

export function detectLanguage() {
  const candidates = [navigator.language, ...(navigator.languages || [])]
  return candidates.some((lang) => lang && lang.toLowerCase().startsWith('zh')) ? 'zh' : 'en'
}

export function setLanguagePreference(preference) {
  localeState.language = preference || 'auto'
  localeState.current = localeState.language === 'auto' ? detectLanguage() : localeState.language
  document.documentElement.lang = localeState.current
}

export function toggleLanguage() {
  setLanguagePreference(localeState.current === 'en' ? 'zh' : 'en')
  return localeState.current
}

export function t(key, vars = {}) {
  let text = messages[localeState.current]?.[key] ?? en[key] ?? key
  for (const [name, value] of Object.entries(vars)) {
    text = text.replaceAll(`{${name}}`, String(value))
  }
  return text
}

export function translateError(error) {
  const text = String(error)
  if (localeState.current === 'zh') return text
  if (backendErrors[text]) return backendErrors[text]
  for (const [prefix, english] of Object.entries(backendErrors)) {
    if (text.startsWith(prefix)) {
      const rest = text.slice(prefix.length)
      return english + rest
    }
  }
  return text
}

const CJK_PATTERN = /[\u3400-\u9fff\uf900-\ufaff]/
const LATIN_PATTERN = /[A-Za-z]{2,}/

// 纯中文应用名在英文界面下的常用英文名（设备只返回单一语言的名称时兜底）
const ENGLISH_APP_NAMES = {
  哔哩哔哩: 'Bilibili',
  微信: 'WeChat',
  抖音: 'Douyin',
  支付宝: 'Alipay',
  淘宝: 'Taobao',
  高德地图: 'Amap',
  腾讯视频: 'Tencent Video',
  爱奇艺: 'iQIYI',
  优酷: 'Youku',
  网易云音乐: 'NetEase Cloud Music',
  QQ音乐: 'QQ Music',
  设置: 'Settings',
  相机: 'Camera',
  相册: 'Gallery',
  电话: 'Phone',
  短信: 'Messages',
  浏览器: 'Browser',
  时钟: 'Clock',
  计算器: 'Calculator',
  文件管理: 'Files',
  蓝牙: 'Bluetooth',
  百度网盘: 'Baidu Netdisk',
  应用宝: 'MyApp',
}

function hasCjk(text) {
  return CJK_PATTERN.test(text)
}

function hasLatin(text) {
  return LATIN_PATTERN.test(text)
}

/** 双语应用名按当前界面语言取显示名（如「微信 (WeChat)」/「Firefox 火狐」） */
export function appLabel(raw, fallback = '') {
  const label = String(raw || fallback || '')
  if (!label) return ''
  const language = localeState.current

  const paren = label.match(/^(.*?)\s*[（(]([^（）()]+)[）)]\s*$/)
  if (paren) {
    const main = paren[1].trim()
    const inner = paren[2].trim()
    if (hasCjk(main) && !hasCjk(inner) && hasLatin(inner)) {
      return language === 'en' ? inner : main
    }
    if (!hasCjk(main) && hasLatin(main) && hasCjk(inner)) {
      return language === 'zh' ? inner : main
    }
  }

  let match = label.match(/^([A-Za-z][A-Za-z0-9 .&_-]*?)\s+(.+)$/)
  if (match && hasCjk(match[2]) && hasLatin(match[1])) {
    return language === 'en' ? match[1].trim() : match[2].trim()
  }

  match = label.match(/^(.+?)\s+([A-Za-z][A-Za-z0-9 .&_-]*)$/)
  if (match && hasCjk(match[1]) && hasLatin(match[2])) {
    return language === 'zh' ? match[1].trim() : match[2].trim()
  }

  if (language === 'en' && hasCjk(label)) {
    return ENGLISH_APP_NAMES[label] || label
  }

  return label
}

const messages = { en, zh }
