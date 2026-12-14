import { computed, reactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { setLanguagePreference, t, toggleLanguage, translateError, appLabel } from './i18n'
import { setThemePreference, toggleTheme } from './theme'

export { toggleLanguage, toggleTheme }

let notify = () => {}
export function setNotifier(fn) {
  notify = fn
}

export const state = reactive({
  view: 'device',
  devices: [],
  selectedSerial: '',
  androidVersion: 0,
  apps: [],
  appsByDevice: {},
  appsFetchedAt: {},
  loadingApps: false,
  appListUpdating: false,
  binaryInfo: {},
  config: {},
  error: '',
  connecting: {},
  loadingDevices: false,
  starting: false,
  search: '',
  sessions: [],
  configDialog: null,
  errorDialog: null,
  // AI 任务
  aiConfig: null,
  aiStatus: { running: false, id: null, instruction: '', step_index: 0, cancel_requested: false },
  aiLogs: [],
  aiSteps: [],
  aiRecords: [],
  aiScreenshots: {},
  aiBusy: false,
  aiFps: null,
})

export const allDevices = computed(() => {
  const liveIds = new Set(state.devices.map((d) => d.serial))
  const history = (state.config.device_history || [])
    .filter((d) => !liveIds.has(d.serial))
    .map((d) => ({ ...d, state: 'offline' }))
  return [...state.devices, ...history]
})

export const currentDevice = computed(() =>
  state.devices.find((d) => d.serial === state.selectedSerial),
)

export const starredPackages = computed(() =>
  state.config.starred?.[state.selectedSerial] || [],
)

export const starredApps = computed(() =>
  starredPackages.value
    .map((pkg) => state.apps.find((a) => a.package === pkg))
    .filter(Boolean),
)

export const recentPackages = computed(() =>
  state.config.recent_apps?.[state.selectedSerial] || [],
)

export const recentApps = computed(() =>
  recentPackages.value
    .map((pkg) => state.apps.find((a) => a.package === pkg))
    .filter(Boolean),
)

export const otherApps = computed(() =>
  state.apps.filter((a) => !starredPackages.value.includes(a.package)),
)

function match(app, query) {
  return (
    app.label.toLowerCase().includes(query) ||
    appLabel(app.label).toLowerCase().includes(query) ||
    app.package.toLowerCase().includes(query)
  )
}

export const filteredStarred = computed(() => {
  const q = state.search.trim().toLowerCase()
  return q ? starredApps.value.filter((a) => match(a, q)) : starredApps.value
})

export const filteredOthers = computed(() => {
  const q = state.search.trim().toLowerCase()
  return q ? otherApps.value.filter((a) => match(a, q)) : otherApps.value
})

export async function reloadConfig() {
  state.config = await invoke('get_config')
}

export async function init() {
  try {
    await reloadConfig()
    setLanguagePreference(state.config.language || 'auto')
    setThemePreference(state.config.theme || 'auto')
    state.binaryInfo = await invoke('get_binary_info')
  } catch (e) {
    state.error = translateError(e)
  }
  // 每次启动都停在首页，不自动进入上次连接的设备页
  await refreshDevices(false)
  await refreshSessions()
}

let devicesInFlight = null

export function refreshDevices(autoEnter = false) {
  if (devicesInFlight) return devicesInFlight
  devicesInFlight = (async () => {
    state.loadingDevices = true
    state.error = ''
    try {
      // 自动连接本机常见模拟器 adb 端口（MuMu 默认 7555 等）
      await invoke('connect_local_emulators')
      state.devices = await invoke('list_devices')
      const online = state.devices.filter((d) => d.state === 'device')
      const remembered = online.find((d) => d.serial === state.config.last_device)
      if (autoEnter && remembered) {
        await selectDevice(remembered.serial)
      } else if (!state.selectedSerial && online.length) {
        state.selectedSerial = online[0].serial
      }
    } catch (e) {
      state.error = translateError(e)
    } finally {
      state.loadingDevices = false
    }
  })()
  return devicesInFlight.finally(() => { devicesInFlight = null })
}

const appsInFlight = new Map()
const CACHE_TTL_MS = 60 * 1000

async function fetchApps(serial) {
  const apps = await invoke('list_apps', { serial })
  state.appsByDevice[serial] = apps
  state.appsFetchedAt[serial] = Date.now()
  if (state.selectedSerial === serial) state.apps = apps
  return apps
}

/** 后台校验列表：有缓存时静默刷新，60 秒内不重复发起；force 时跳过节流 */
async function revalidateApps(serial, force = false, showLoading = false) {
  if (!serial) return
  const inFlight = appsInFlight.get(serial)
  if (inFlight) {
    // 强制刷新时等待正在进行的拉取，避免用户点了没反应
    if (force) await inFlight
    return
  }
  const last = state.appsFetchedAt[serial] || 0
  if (!force && Date.now() - last < CACHE_TTL_MS) return

  const task = (async () => {
    if (showLoading && state.selectedSerial === serial) state.loadingApps = true
    if (state.selectedSerial === serial) state.appListUpdating = true
    try {
      await fetchApps(serial)
    } catch (e) {
      // 有缓存时静默失败，不打扰用户
      if (!state.appsByDevice[serial]?.length) {
        state.error = translateError(e)
        notify({ type: 'error', text: translateError(e) })
      }
    } finally {
      if (showLoading && state.selectedSerial === serial) state.loadingApps = false
      if (state.selectedSerial === serial) state.appListUpdating = false
    }
  })()
  appsInFlight.set(serial, task)
  try {
    await task
  } finally {
    appsInFlight.delete(serial)
  }
}

/** 立即渲染内存缓存或 Rust 磁盘缓存，返回是否命中 */
async function showCachedApps(serial) {
  if (state.appsByDevice[serial]?.length) {
    state.apps = state.appsByDevice[serial]
    return true
  }
  try {
    const cached = await invoke('list_apps_cached', { serial })
    if (cached?.length) {
      state.appsByDevice[serial] = cached
      state.apps = cached
      return true
    }
  } catch (_) { /* 静默 */ }
  return false
}

export async function selectDevice(serial) {
  state.selectedSerial = serial
  state.view = 'apps'
  state.androidVersion = 0
  state.search = ''
  // 先瞬时渲染缓存，再做任何 adb 调用
  const hadCache = await showCachedApps(serial)
  try {
    const info = await invoke('get_device_info', { serial })
    state.androidVersion = info.android_version
  } catch (e) {
    state.error = translateError(e)
  }
  try {
    const cfg = { ...state.config, last_device: serial }
    await invoke('save_config', { cfg })
    state.config = cfg
  } catch (_) { /* 静默 */ }

  // 无缓存时显示骨架屏并强制拉取；有缓存时后台静默校验（60s 节流）
  await revalidateApps(serial, !hadCache, !hadCache)
}

/** 手动点击刷新：强制拉取并显示 loading */
export async function loadApps(force = false) {
  await revalidateApps(state.selectedSerial, true, true)
}

/** 为指定设备加载应用列表（不依赖当前选中设备），供任务编辑器的应用选择器使用 */
export async function loadAppsForDevice(serial, force = false) {
  if (!serial) return
  await revalidateApps(serial, true, force)
}

export function appCastSessions(app) {
  if (!app?.package) return []
  return state.sessions.filter(
    (session) => session.serial === state.selectedSerial && session.app === app.package,
  )
}

export function isAppCasting(app) {
  return appCastSessions(app).length > 0
}

export async function focusSession(pid) {
  if (!pid) return false
  return await invoke('focus_session', { pid })
}

export async function startCast(overrides = {}) {
  if (!state.selectedSerial) {
    state.error = t('selectDeviceFirst')
    return false
  }
  state.starting = true
  state.error = ''
  const req = {
    serial: state.selectedSerial,
    mode: 'extended',
    app: null,
    ...overrides,
  }
  try {
    // 投屏前检测 ADB 连接：停留在详情页过久可能导致网络设备的 adb 掉线，
    // 此时直接投屏会失败。先检测，未连接则重连，连接成功后再开始投屏。
    // 检测/连接/投屏都放在同一 try 内，任一环节失败才统一提示失败。
    let online = false
    try {
      online = await invoke('is_device_online', { serial: req.serial })
    } catch (_) {
      online = false
    }
    if (!online) {
      await logCastEvent(`startCast: device offline, reconnecting ${req.serial}`)
      await invoke('connect_device', { ip: req.serial })
      await logCastEvent(`startCast: device reconnected ${req.serial}`)
    }
    const session = await invoke('start_cast', { req })
    state.sessions = [session, ...state.sessions]
    // 记录最近运行的应用（镜像投屏 app 为 null，不记录）
    if (req.app) recordRecentApp(req.app, req.serial)
    try { await invoke('show_controller') } catch (_) { /* 忽略 */ }
    // 连接成功后触发「连接后操作」（延迟 + 屏幕/锁屏，后端幂等执行），不阻塞 UI
    invoke('apply_after_connect_actions', { serial: req.serial, package: req.app || null })
      .then((results) => {
        for (const r of results || []) logCastEvent(`afterConnect: ${r}`)
      })
      .catch((e) => { logCastEvent(`afterConnect: error=${String(e)}`) })
    notify({ type: 'success', text: t('toastStarted') })
    if (session.notice === 'audio_aac') {
      notify({ type: 'info', text: t('audioFallback') })
    }
    return true
  } catch (e) {
    let payload = null
    try {
      payload = JSON.parse(String(e))
    } catch (_) { /* 普通字符串错误 */ }
    if (payload && payload.kind && payload.summary) {
      state.errorDialog = {
        kind: payload.kind,
        summary: translateError(payload.summary),
        detail: payload.detail || '',
      }
    } else {
      const message = translateError(e)
      state.error = message
      state.errorDialog = { kind: 'generic', summary: message, detail: '' }
    }
    return false
  } finally {
    state.starting = false
  }
}

const manualStops = new Set()
const reconnectKeys = new Set()

export async function logCastEvent(message) {
  try {
    await invoke('log_cast_event', { message })
  } catch (_) { /* 静默 */ }
}

export async function getPowerState(serial) {
  try {
    return await invoke('get_power_state', { serial })
  } catch (_) {
    return 'unknown'
  }
}

function sessionSummary(sessions) {
  return sessions.map((s) => `${s.serial}/${s.app || 'mirror'}`).join(',') || '(none)'
}

async function hideAppAfterCast(serial, packageName, mode) {
  if (!packageName) return
  // 等 scrcpy 自身清理完成再结束应用，避免和虚拟屏销毁过程竞争
  await new Promise((resolve) => setTimeout(resolve, 800))
  try {
    const live = await invoke('list_sessions')
    await logCastEvent(`hideApp: serial=${serial} pkg=${packageName} live=${sessionSummary(live)} power=${await getPowerState(serial)}`)
    // 同一 App 还有其他投屏时不能结束它，否则会误杀另一个窗口
    if (live.some((s) => s.serial === serial && s.app === packageName)) {
      await logCastEvent('hideApp: skip (same app still casting)')
      return
    }
    const effective = await invoke('get_effective_config', { serial, package: packageName })
    if (!effective.values.hide_app_on_close) {
      await logCastEvent('hideApp: disabled by config')
      return
    }
    // 扩展投屏由 scrcpy 的虚拟屏销毁机制处理（连接属性 --no-vd-destroy-content），
    // 只有镜像投屏（无虚拟屏）才需要事后 force-stop 来隐藏应用。
    if (mode !== 'mirror') {
      await logCastEvent('hideApp: extended handled by scrcpy vd-destroy, skip force-stop')
      return
    }
    await logCastEvent('hideApp: mirror force-stop')
    await invoke('force_stop_app', { serial, package: packageName })
    await logCastEvent(`hideApp: done power=${await getPowerState(serial)}`)
  } catch (e) {
    await logCastEvent(`hideApp: error=${String(e)}`)
  }
}

// 等待屏幕状态稳定：scrcpy 退出后 CleanUp 是独立进程，会稍后才恢复亮屏。
// 连续两次读取到相同状态才认为稳定，避免我们的操作和 CleanUp 竞争。
async function waitStablePower(serial) {
  let last = await getPowerState(serial)
  for (let i = 0; i < 10; i++) {
    await new Promise((resolve) => setTimeout(resolve, 400))
    const cur = await getPowerState(serial)
    if (cur === last) return cur
    last = cur
  }
  return last
}

function isPowerOn(text) {
  return text === 'awake' || text === 'Awake' || String(text).toLowerCase().includes('awake')
}

async function lockIfLastSession(serial, packageName = null) {
  // 先确认这是设备上最后一个会话
  await new Promise((resolve) => setTimeout(resolve, 400))
  try {
    const live = await invoke('list_sessions')
    const deviceName = state.devices.find((d) => d.serial === serial)?.name
    const sameDevice = (session) =>
      session.serial === serial ||
      (deviceName && state.devices.find((d) => d.serial === session.serial)?.name === deviceName)
    if (live.some(sameDevice)) {
      await logCastEvent(`lockCheck: skip (other session on device) serial=${serial}`)
      return
    }
    // 等 scrcpy CleanUp 完成、屏幕状态稳定后再做操作
    const stable = await waitStablePower(serial)
    await logCastEvent(`disconnectAction: stable power=${stable}`)
    // 新逻辑：断开时操作由后端按配置执行（延迟 + 屏幕/锁屏，均幂等）
    const results = await invoke('apply_disconnect_actions', { serial, package: packageName })
    for (const r of results || []) await logCastEvent(`disconnectAction: ${r}`)
  } catch (e) {
    await logCastEvent(`disconnectAction: error=${String(e)}`)
  }
}

export async function stopCast(id) {
  await logCastEvent(`stopCast: id=${id}`)
  manualStops.add(id)
  try {
    await invoke('stop_cast', { id })
    const stopped = state.sessions.find((s) => s.id === id)
    state.sessions = state.sessions.filter((s) => s.id !== id)
    if (stopped) {
      await hideAppAfterCast(stopped.serial, stopped.app, stopped.mode)
      await lockIfLastSession(stopped.serial, stopped.app)
    }
    notify({ type: 'success', text: t('toastStopped') })
  } catch (e) {
    notify({ type: 'error', text: translateError(e) })
  }
}

export async function syncController() {
  try {
    // headless（AI 任务）会话画面走页面内嵌流，不显示悬浮遥控器
    const visible = state.sessions.some((s) => !s.headless)
    if (visible) await invoke('show_controller')
    else await invoke('auto_hide_controller')
  } catch (_) { /* 静默 */ }
}

export async function refreshSessions() {
  try {
    const current = await invoke('list_sessions')
    const currentIds = new Set(current.map((s) => s.id))
    const missing = state.sessions.filter((s) => !currentIds.has(s.id))
    state.sessions = current
    await syncController()

    for (const lost of missing) {
      await logCastEvent(`sessionLost: serial=${lost.serial} app=${lost.app || 'mirror'} manual=${manualStops.has(lost.id)}`)
      if (manualStops.has(lost.id)) {
        manualStops.delete(lost.id)
        continue
      }
      const key = `${lost.serial}|${lost.app || ''}`
      if (reconnectKeys.has(key)) continue
      reconnectKeys.add(key)
      try {
        const effective = await invoke('get_effective_config', {
          serial: lost.serial,
          package: lost.app || null,
        })
        if (effective.values.auto_reconnect) {
          const reconnected = await startCast({ mode: lost.mode, app: lost.app })
          if (!reconnected) {
            await hideAppAfterCast(lost.serial, lost.app, lost.mode)
            await lockIfLastSession(lost.serial, lost.app)
          }
        } else {
          await hideAppAfterCast(lost.serial, lost.app, lost.mode)
          await lockIfLastSession(lost.serial, lost.app)
        }
      } catch (_) { /* 静默 */ } finally {
        reconnectKeys.delete(key)
      }
    }
  } catch (_) { /* 静默 */ }
}

export async function connectDeviceBySerial(serial) {
  if (state.connecting[serial]) return false
  state.connecting[serial] = true
  try {
    await invoke('connect_device', { ip: serial })
    notify({ type: 'success', text: t('deviceConnected', { name: serial }) })
    // connect_device 会写入 device_history，前端需重载配置才能显示离线历史设备
    await reloadConfig()
    await refreshDevices()
    return true
  } catch (e) {
    notify({ type: 'error', text: t('deviceConnectFailed', { name: serial, reason: translateError(e) }) })
    return false
  } finally {
    state.connecting[serial] = false
  }
}

// Android 11+ 无线调试配对：addr 是 "IP:配对端口"，code 是 6 位配对码
export async function pairWifiDevice(addr, code) {
  const [host, portStr] = addr.split(':')
  const port = Number(portStr)
  const pairResult = await invoke('pair_device', { host, port, code })
  // 配对成功后自动连接：连接端口与配对端口相同（页面显示的地址）
  const connectResult = await invoke('connect_device', { ip: addr })
  await reloadConfig()
  await refreshDevices()
  return { pairResult, connectResult, connectIp: addr }
}

// 移除设备：断开连接并从历史删除
export async function removeDevice(serial) {
  await invoke('remove_device', { serial })
  await reloadConfig()
  await refreshDevices()
}

export async function restoreDevice(serial) {
  await invoke('restore_device', { serial })
  await reloadConfig()
  await refreshDevices()
}

export async function connectWifi(ip) {
  return await connectDeviceBySerial(ip)
}

export async function saveUiPrefs(language, theme) {
  setLanguagePreference(language)
  setThemePreference(theme)
  const cfg = { ...state.config, language, theme }
  await invoke('save_config', { cfg })
  state.config = cfg
}

export async function enableWifi(serial) {
  const result = await invoke('enable_wifi_device', { serial })
  notify({ type: 'success', text: t('wifiEnabled', { ip: result }) })
  await refreshDevices()
}

export async function saveSettings(adbPath, scrcpyPath) {
  const cfg = { ...state.config, adb_path: adbPath, scrcpy_path: scrcpyPath }
  await invoke('save_config', { cfg })
  state.config = cfg
  state.binaryInfo = await invoke('get_binary_info')
  await refreshDevices()
}

export async function copyCommand(command) {
  try {
    await navigator.clipboard.writeText(command)
    notify({ type: 'success', text: t('toastCopied') })
  } catch (_) {
    notify({ type: 'info', text: command })
  }
}

export async function getEffective(packageName = null) {
  return await invoke('get_effective_config', {
    serial: state.selectedSerial,
    package: packageName,
  })
}

export async function saveLayer(layer, patch, packageName = null) {
  const serial = state.selectedSerial
  if (layer === 'default') {
    await invoke('save_defaults', { values: patch })
  } else if (layer === 'device') {
    await invoke('save_device_config', { serial, patch })
  } else {
    await invoke('save_app_config', { serial, package: packageName, patch })
  }
  await reloadConfig()
}

export async function clearLayer(layer, packageName = null) {
  const serial = state.selectedSerial
  if (layer === 'device') {
    await invoke('clear_device_config', { serial })
  } else if (layer === 'app') {
    await invoke('clear_app_config', { serial, package: packageName })
  }
  await reloadConfig()
}

export async function toggleStar(packageName) {
  const stars = await invoke('toggle_star', {
    serial: state.selectedSerial,
    package: packageName,
  })
  state.config = { ...state.config, starred: { ...state.config.starred, [state.selectedSerial]: stars } }
}

// 最近运行：记录 / 移除单个 / 清空（配置变更即时反映到界面）
export async function recordRecentApp(packageName, serial = state.selectedSerial) {
  if (!serial || !packageName) return
  try {
    const list = await invoke('record_recent_app', { serial, package: packageName })
    state.config = {
      ...state.config,
      recent_apps: { ...state.config.recent_apps, [serial]: list },
    }
  } catch (_) { /* 静默：最近运行是辅助功能，不应影响投屏 */ }
}

export async function removeRecentApp(packageName) {
  const list = await invoke('remove_recent_app', {
    serial: state.selectedSerial,
    package: packageName,
  })
  state.config = {
    ...state.config,
    recent_apps: { ...state.config.recent_apps, [state.selectedSerial]: list },
  }
}

export async function clearRecentApps() {
  await invoke('clear_recent_apps', { serial: state.selectedSerial })
  state.config = {
    ...state.config,
    recent_apps: { ...state.config.recent_apps, [state.selectedSerial]: [] },
  }
}

// 本机 APK 选择（可多选）
export async function pickApkFiles() {
  const { open } = await import('@tauri-apps/plugin-dialog')
  const selected = await open({
    multiple: true,
    filters: [{ name: 'APK', extensions: ['apk'] }],
  })
  if (!selected) return []
  return Array.isArray(selected) ? selected : [selected]
}

// 从本机安装 APK 到目标设备
export async function installFromLocal(serial, paths, flags) {
  return await invoke('install_from_local', { serial, paths, flags })
}

// 从源设备提取应用 APK 装到多台目标设备
export async function exportAndInstall(sourceSerial, packageName, targetSerials, flags) {
  return await invoke('export_and_install', {
    sourceSerial,
    package: packageName,
    targetSerials,
    flags,
  })
}

// 批量分发：多个应用 × 多台设备（多对多）
export async function exportAndInstallBatch(sourceSerial, packages, targetSerials, flags) {
  return await invoke('export_and_install_batch', {
    sourceSerial,
    packages,
    targetSerials,
    flags,
  })
}

// 选择本地保存目录
export async function pickSaveDir() {
  const { open } = await import('@tauri-apps/plugin-dialog')
  const selected = await open({ directory: true, multiple: false })
  return selected || null
}

// 从设备导出应用 APK 到本地目录
export async function exportApkToLocal(serial, packageName, targetDir) {
  return await invoke('export_apk_to_local', {
    serial,
    package: packageName,
    targetDir,
  })
}

// ── AI 任务 ──

export async function loadAiConfig() {
  const cfg = await invoke('get_ai_config')
  state.aiConfig = cfg
  state.aiRecords = cfg.records || []
  return cfg
}

export async function saveAiConfig(cfg) {
  await invoke('save_ai_config', { cfg })
  state.aiConfig = cfg
  state.aiRecords = cfg.records || []
}

export async function saveAiTasks(tasks) {
  const cfg = await invoke('save_ai_tasks', { tasks })
  state.aiConfig = cfg
  state.aiRecords = cfg.records || []
  return cfg
}

export async function refreshAiRecords() {
  const cfg = await invoke('get_ai_config')
  state.aiConfig = cfg
  state.aiRecords = cfg.records || []
  return state.aiRecords
}

export async function clearAiRecords() {
  await invoke('clear_ai_task_records')
  state.aiRecords = []
}

export async function startAiTask({ instruction, device, targets, taskId = null }) {
  const record = await invoke('run_ai_task', { instruction, device, targets, taskId })
  await refreshAiRecords()
  return record
}

export async function cancelAiTask() {
  await invoke('cancel_ai_task')
}

export async function captureAiScreenshot(id) {
  const dataUrl = await invoke('capture_ai_screenshot', { id })
  return dataUrl
}

export async function getAppVersion() {
  try {
    return await invoke('get_app_version')
  } catch (_) {
    return ''
  }
}

export async function getLocalPpi() {
  try {
    return await invoke('get_local_ppi')
  } catch (_) {
    return 0
  }
}

export async function openExternalUrl(url) {
  return await invoke('open_external_url', { url })
}

export async function checkAppUpdate() {
  return await invoke('check_app_update')
}

export async function downloadAndInstallUpdate(url, fileName) {
  return await invoke('download_and_install_update', { url, fileName })
}

export async function getStreamUrl() {
  try {
    return await invoke('get_stream_url')
  } catch (_) {
    return ''
  }
}

let aiListenersReady = false
export async function setupAiListeners() {
  if (aiListenersReady) return
  aiListenersReady = true
  await listen('ai-task-started', (event) => {
    state.aiLogs = []
    state.aiSteps = []
    state.aiScreenshots = {}
    state.aiBusy = true
    state.aiStatus = { running: true, id: event.payload?.id || null, instruction: event.payload?.instruction || '', step_index: 0, cancel_requested: false }
  })
  await listen('ai-task-log', (event) => {
    state.aiLogs.push(event.payload)
    if (state.aiLogs.length > 800) state.aiLogs.shift()
  })
  await listen('ai-task-step', (event) => {
    state.aiSteps.push(event.payload)
    if (state.aiSteps.length > 500) state.aiSteps.shift()
  })
  await listen('ai-task-screenshot', (event) => {
    const p = event.payload
    if (p?.target) state.aiScreenshots[p.target] = p.image
  })
  await listen('scrcpy-fps', (event) => {
    state.aiFps = event.payload?.fps ?? null
  })
  await listen('ai-task-done', (event) => {
    state.aiBusy = false
    state.aiStatus = { ...state.aiStatus, running: false, cancel_requested: false }
    const record = event.payload
    const idx = state.aiRecords.findIndex((r) => r.id === record.id)
    if (idx >= 0) state.aiRecords.splice(idx, 1, record)
    else state.aiRecords.unshift(record)
    // 后端在任务结束时把 AI 总结回写到了 task.summary，
    // 必须重新拉取配置，否则编辑弹框用的是缓存的旧任务（总结为空），一保存又把总结清掉。
    refreshAiRecords().catch(() => {})
  })
}

export async function refreshAiStatus() {
  state.aiStatus = await invoke('get_ai_task_status')
  state.aiBusy = !!state.aiStatus.running
}
