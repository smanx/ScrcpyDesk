<script setup>
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow, PhysicalPosition } from '@tauri-apps/api/window'
import { t, setLanguagePreference, translateError } from '../i18n'
import { setThemePreference } from '../theme'

const sessions = ref([])
const selectedId = ref('')
const expanded = ref(true)
const tab = ref('device')
const position = ref(null)
const status = ref('')
const fps = ref(null)
const skipped = ref(0)
const cooldown = ref(false)
const idle = ref(false)
const textPanel = ref(false)
const inputText = ref('')
const adbKeyboardReady = ref(false)
const previousIme = ref('')
const imeSessionId = ref('') // 记录启用 ADBKeyboard 的会话，切换时恢复
const inputBusy = ref(false)
let idleTimer = null
let timer = null
let unlistenMove = null
let unlistenFps = null
let fpsTimer = null
let saveTimer = null
let statusTimer = null

const appWindow = getCurrentWindow()
let dragOrigin = null
let dragMoved = false
// 窗口位置与缩放只在初始化/拖动结束时读取，拖动过程中基准保持不变
let winX = 0
let winY = 0
let winScale = 1
let pendingPos = null
let settingPos = false

const selected = computed(
  () => sessions.value.find((s) => s.id === selectedId.value) || sessions.value[0] || null,
)

const sessionOptions = computed(() =>
  sessions.value.map((s) => ({
    value: s.id,
    label: s.app
      ? t('sessionExtendedApp', { name: s.app })
      : t(s.mode === 'mirror' ? 'sessionMirror' : 'sessionExtended'),
  })),
)

const deviceActions = computed(() => [
  { code: 3, icon: '⌂', label: t('remoteHome') },
  { code: 4, icon: '‹', label: t('remoteBack') },
  { code: 187, icon: '▤', label: t('remoteRecents') },
  { code: 82, icon: '☰', label: t('remoteMenu') },
  { code: 24, icon: '＋', label: t('volumeUp') },
  { code: 25, icon: '－', label: t('volumeDown') },
  { code: 26, icon: '⏻', label: t('remotePower') },
  { code: 278, icon: '⧉', label: t('remoteCopy') },
  { code: 277, icon: '✂', label: t('remoteCut') },
  { code: 279, icon: '📋', label: t('remotePaste') },
  { keys: [113, 29], icon: '▣', label: t('remoteSelectAll') },
  { textInput: true, icon: '文', label: t('remoteTextInput') },
  { action: 'expand_notifications', icon: '🔔', label: t('remoteNotifications') },
  { action: 'expand_settings', icon: '⚙', label: t('remoteQuickSettings') },
  { action: 'collapse_panels', icon: '▾', label: t('remoteCollapsePanels') },
  { action: 'rotate_device', icon: '⟳', label: t('remoteRotateScreen') },
  { action: 'screen_off', icon: '◐', label: t('remoteScreenOff') },
  { action: 'screen_on', icon: '☀', label: t('remoteScreenOn') },
  { action: 'keyboard_settings', icon: '⌨', label: t('remoteKeyboardSettings') },
  { stop: true, icon: '⏹', label: t('remoteQuit') },
])

const windowActions = computed(() => [
  { shortcut: 'fullscreen', icon: '⛶', label: t('remoteFullscreen') },
  { shortcut: 'pause', icon: '⏸', label: t('remotePause') },
  { shortcut: 'resume', icon: '▶', label: t('remoteResume') },
  { shortcut: 'reset_video', icon: '⟲', label: t('remoteResetVideo') },
  { shortcut: 'pixel_perfect', icon: '1:1', label: t('remotePixelPerfect') },
  { shortcut: 'remove_blackbars', icon: '⤢', label: t('remoteRemoveBlackbars') },
  { shortcut: 'rotate_left', icon: '↺', label: t('remoteRotateLeft') },
  { shortcut: 'rotate_right', icon: '↻', label: t('remoteRotateRight') },
  { shortcut: 'flip_h', icon: '↔', label: t('remoteFlipH') },
  { shortcut: 'flip_v', icon: '↕', label: t('remoteFlipV') },
  { shortcut: 'fps', icon: 'ƒ', label: t('remoteFps') },
])

const currentActions = computed(() =>
  tab.value === 'device' ? deviceActions.value : windowActions.value,
)

// 速率：实时帧率 × 分辨率像素数 = 每秒处理的百万像素数
const rate = computed(() => {
  if (fps.value === null || !selected.value?.resolution) return null
  const match = selected.value.resolution.match(/(\d+)[x×](\d+)/)
  if (!match) return null
  const pixels = Number(match[1]) * Number(match[2])
  return ((fps.value * pixels) / 1_000_000).toFixed(1)
})

watch(selectedId, () => {
  fps.value = null
  skipped.value = 0
  clearTimeout(fpsTimer)
})

function showStatus(text) {
  status.value = text
  clearTimeout(statusTimer)
  statusTimer = setTimeout(() => {
    status.value = ''
  }, 2200)
}

async function applySize() {
  const width = expanded.value ? 380 : 72
  const height = expanded.value ? 350 : 72
  try {
    await invoke('resize_controller', { width, height })
  } catch (_) { /* 忽略 */ }
}

function isOffScreen(x, y) {
  // Windows 隐藏窗口会报告 -32000；不要把这种哨兵值持久化
  return !Number.isFinite(x) || !Number.isFinite(y) || x < -10000 || y < -10000
}

function persist() {
  const [x, y] = position.value || [0, 0]
  if (isOffScreen(x, y)) return
  invoke('save_controller_position', {
    x,
    y,
    expanded: expanded.value,
    tab: tab.value,
  }).catch(() => {})
}

function toggle() {
  expanded.value = !expanded.value
  // 折叠成悬浮球时重置闲置计时，避免展开期积累的 idle 状态带进来
  markActive()
  applySize()
  persist()
}

function switchTab(next) {
  if (tab.value === next) return
  tab.value = next
  persist()
}

// 3 秒无操作降低存在感，任何指针操作立即恢复
function markActive() {
  idle.value = false
  clearTimeout(idleTimer)
  idleTimer = setTimeout(() => {
    idle.value = true
  }, 3000)
}

// 用 pointer 事件手动拖动：区分点击与拖动，折叠/展开态通用
function onPointerDown(event) {
  markActive()
  if (event.button !== 0) return
  if (event.target.closest('[data-no-drag]')) return
  // 基准取缓存值（初始化/上次拖动结束时读取），拖动期间绝不改写
  dragOrigin = {
    winX,
    winY,
    scale: winScale,
    // 必须用屏幕绝对坐标：clientX/clientY 是窗口相对坐标，窗口移动后基准会漂移导致来回震荡
    screenX: event.screenX,
    screenY: event.screenY,
    target: event.target,
  }
  dragMoved = false
  pendingPos = null
  // 捕获指针：窗口跟随光标移动后，光标离开元素仍能继续收到 pointermove
  try {
    event.currentTarget.setPointerCapture?.(event.pointerId)
  } catch (_) { /* 忽略 */ }
}

function onPointerMove(event) {
  markActive()
  if (!dragOrigin) return
  const dx = event.screenX - dragOrigin.screenX
  const dy = event.screenY - dragOrigin.screenY
  if (!dragMoved && Math.hypot(dx, dy) < 4) return
  dragMoved = true
  // 只记录最新目标，由 applyPendingPosition 串行下发，避免并发 setPosition 互相覆盖
  pendingPos = {
    x: Math.round(dragOrigin.winX + dx * dragOrigin.scale),
    y: Math.round(dragOrigin.winY + dy * dragOrigin.scale),
  }
  applyPendingPosition()
}

async function applyPendingPosition() {
  if (settingPos) return
  settingPos = true
  while (pendingPos) {
    const target = pendingPos
    pendingPos = null
    try {
      await appWindow.setPosition(new PhysicalPosition(target.x, target.y))
    } catch (_) { /* 忽略 */ }
  }
  settingPos = false
}

async function onPointerUp(event) {
  markActive()
  if (!dragOrigin) return
  const wasDragging = dragMoved
  const target = dragOrigin.target
  dragOrigin = null
  dragMoved = false
  try {
    event.currentTarget.releasePointerCapture?.(event.pointerId)
  } catch (_) { /* 忽略 */ }
  if (wasDragging) {
    // 等待串行队列清空后再读取最终位置，避免读到中间态
    while (settingPos || pendingPos) {
      await new Promise((resolve) => setTimeout(resolve, 16))
    }
    try {
      const outer = await appWindow.outerPosition()
      winX = outer.x
      winY = outer.y
      position.value = [outer.x, outer.y]
      persist()
    } catch (_) { /* 忽略 */ }
  } else if (target.closest('.remote-fab')) {
    toggle()
  }
}

async function refresh() {
  try {
    const next = await invoke('list_sessions')
    // 会话从无到有时（悬浮窗首次显示）：默认展开，并重置为不透明
    if (!sessions.value.length && next.length) {
      expanded.value = true
      applySize()
      markActive()
    }
    sessions.value = next
    if (!next.length) {
      await invoke('auto_hide_controller')
      return
    }
    if (!next.some((s) => s.id === selectedId.value)) {
      selectedId.value = next[0].id
    }
  } catch (_) { /* 静默 */ }
}

// 打开文本输入面板并检测 ADBKeyboard
async function openTextPanel() {
  if (!selected.value) return
  textPanel.value = true
  markActive()
  inputBusy.value = true
  try {
    adbKeyboardReady.value = await invoke('check_adbkeyboard', { id: selected.value.id })
  } catch (_) {
    adbKeyboardReady.value = false
  } finally {
    inputBusy.value = false
  }
}

// 安装并启用 ADBKeyboard，切到它作为输入法
async function enableIme() {
  if (!selected.value || inputBusy.value) return
  inputBusy.value = true
  try {
    previousIme.value = await invoke('setup_adbkeyboard', { id: selected.value.id })
    imeSessionId.value = selected.value.id
    adbKeyboardReady.value = true
    showStatus(t('imeReady'))
  } catch (e) {
    showStatus(translateError(e))
  } finally {
    inputBusy.value = false
  }
}

// 发送文本到设备（ADBKeyboard 广播）
async function sendInputText() {
  const text = inputText.value
  if (!text || !selected.value || inputBusy.value || !adbKeyboardReady.value) return
  inputBusy.value = true
  try {
    await invoke('adb_input_text', { id: selected.value.id, text })
    inputText.value = ''
    showStatus(t('textSent'))
  } catch (e) {
    showStatus(translateError(e))
  } finally {
    inputBusy.value = false
  }
}

// 恢复原输入法并关闭面板
async function closeTextPanel() {
  if (previousIme.value && imeSessionId.value) {
    try {
      await invoke('restore_ime', { id: imeSessionId.value, ime: previousIme.value })
    } catch (_) { /* 忽略 */ }
    previousIme.value = ''
    imeSessionId.value = ''
  }
  textPanel.value = false
}

async function press(item) {
  if (cooldown.value || !selected.value) return
  cooldown.value = true
  try {
    if (item.stop) {
      await invoke('stop_cast', { id: selected.value.id })
    } else if (item.textInput) {
      cooldown.value = false
      openTextPanel()
      return
    } else if (item.code != null) {
      await invoke('send_key_event', { id: selected.value.id, code: item.code })
    } else if (item.keys) {
      await invoke('send_key_combination', { id: selected.value.id, keys: item.keys })
    } else if (item.action) {
      await invoke('send_device_action', { id: selected.value.id, action: item.action })
    } else if (item.shortcut) {
      await invoke('send_shortcut', { id: selected.value.id, shortcut: item.shortcut })
    }
    showStatus(`${item.label} ✓`)
  } catch (e) {
    showStatus(translateError(e))
  } finally {
    setTimeout(() => {
      cooldown.value = false
    }, 180)
  }
}

onMounted(async () => {
  document.body.classList.add('remote-window')
  // WebView2 会画一层半透明白底，显式设为全透明，避免圆形外出现矩形区域
  try {
    await appWindow.setBackgroundColor([0, 0, 0, 0])
  } catch (_) { /* 忽略 */ }
  try {
    const cfg = await invoke('get_config')
    setLanguagePreference(cfg.language || 'auto')
    setThemePreference(cfg.theme || 'auto')
    expanded.value = cfg.controller_expanded !== false
    tab.value = cfg.controller_tab === 'window' ? 'window' : 'device'
    if (cfg.controller_pos && !isOffScreen(cfg.controller_pos[0], cfg.controller_pos[1])) {
      position.value = cfg.controller_pos
      await invoke('set_controller_position', { x: cfg.controller_pos[0], y: cfg.controller_pos[1] })
    }
  } catch (_) { /* 忽略 */ }

  // 初始化拖动基准：只读一次，之后拖动期间保持不变
  try {
    const outer = await appWindow.outerPosition()
    winX = outer.x
    winY = outer.y
    winScale = await appWindow.scaleFactor()
  } catch (_) {
    winX = position.value?.[0] ?? 0
    winY = position.value?.[1] ?? 0
    winScale = window.devicePixelRatio || 1
  }

  await applySize()
  try {
    unlistenMove = await listen('tauri://move', (event) => {
      if (dragOrigin) return // 拖动中由拖动手流程接管，避免中间态覆盖基准
      const p = event.payload
      if (p && !isOffScreen(p.x, p.y)) {
        winX = p.x
        winY = p.y
        position.value = [Math.round(p.x), Math.round(p.y)]
        clearTimeout(saveTimer)
        saveTimer = setTimeout(persist, 500)
      }
    })
  } catch (_) { /* 忽略 */ }

  try {
    unlistenFps = await listen('scrcpy-fps', (event) => {
      const payload = event.payload
      if (!payload || payload.id !== selectedId.value) return
      fps.value = payload.fps
      skipped.value = payload.skipped || 0
      clearTimeout(fpsTimer)
      // 超过 3 秒没新数据（计数器关闭或会话结束）就清掉显示
      fpsTimer = setTimeout(() => {
        fps.value = null
        skipped.value = 0
      }, 3000)
    })
  } catch (_) { /* 忽略 */ }

  await refresh()
  timer = setInterval(refresh, 2000)
})

onUnmounted(() => {
  // 退出时恢复原输入法，避免设备输入法被永久改成 ADBKeyboard
  if (previousIme.value && imeSessionId.value) {
    invoke('restore_ime', { id: imeSessionId.value, ime: previousIme.value }).catch(() => {})
  }
  document.body.classList.remove('remote-window')
  clearInterval(timer)
  clearTimeout(saveTimer)
  clearTimeout(statusTimer)
  clearTimeout(fpsTimer)
  clearTimeout(idleTimer)
  if (unlistenMove) unlistenMove()
  if (unlistenFps) unlistenFps()
})
</script>

<template>
  <div
    class="remote-root"
    :class="{ collapsed: !expanded, idle }"
    @pointerdown="onPointerDown"
    @pointermove="onPointerMove"
    @pointerup="onPointerUp"
    @pointercancel="onPointerUp"
  >
    <template v-if="expanded">
      <div class="remote-head">
        <span class="remote-title">{{ t('remoteTitle') }}</span>
        <span v-if="fps !== null" class="remote-metrics">
          <span>{{ selected?.resolution || '--' }}</span>
          <span class="remote-sep">·</span>
          <span>{{ rate ?? '--' }} MP/s</span>
          <span class="remote-sep">·</span>
          <span>{{ fps }} FPS</span>
          <span class="remote-sep">·</span>
          <span :class="{ 'remote-skipped': skipped > 0 }">{{ skipped }} 丢包</span>
        </span>
        <button class="remote-x" data-no-drag :title="t('remoteCollapse')" @click="toggle">–</button>
      </div>
      <div class="remote-select">
        <select v-model="selectedId" data-no-drag :disabled="!sessions.length">
          <option v-for="opt in sessionOptions" :key="opt.value" :value="opt.value">
            {{ opt.label }}
          </option>
        </select>
      </div>
      <div class="remote-tabs">
        <button
          data-no-drag
          :class="{ active: tab === 'device' }"
          @click="switchTab('device')"
        >{{ t('remoteDeviceTab') }}</button>
        <button
          data-no-drag
          :class="{ active: tab === 'window' }"
          @click="switchTab('window')"
        >{{ t('remoteWindowTab') }}</button>
      </div>
      <div class="remote-grid">
        <button
          v-for="(item, index) in currentActions"
          :key="`${tab}-${index}`"
          data-no-drag
          class="remote-tile"
          :title="item.label"
          :disabled="!selected || cooldown"
          @click="press(item)"
        >
          <span class="remote-icon">{{ item.icon }}</span>
          <span class="remote-label">{{ item.label }}</span>
        </button>
      </div>
      <div v-if="textPanel" class="remote-text-panel">
        <div class="text-panel-head">
          <span>{{ t('remoteTextInput') }}</span>
          <button class="remote-x" data-no-drag :title="t('close')" @click="closeTextPanel">×</button>
        </div>
        <template v-if="!adbKeyboardReady">
          <p class="text-panel-hint">{{ t('imeInstallHint') }}</p>
          <button class="text-panel-action" data-no-drag :disabled="inputBusy" @click="enableIme">
            {{ inputBusy ? '…' : t('imeInstallAction') }}
          </button>
        </template>
        <template v-else>
          <textarea
            v-model="inputText"
            data-no-drag
            class="text-panel-input"
            :placeholder="t('textInputPlaceholder')"
            rows="3"
            @keydown.ctrl.enter="sendInputText"
          ></textarea>
          <button class="text-panel-action" data-no-drag :disabled="inputBusy || !inputText" @click="sendInputText">
            {{ inputBusy ? '…' : t('textSend') }}
          </button>
        </template>
      </div>
      <div class="remote-status">{{ status }}</div>
    </template>
    <button v-else class="remote-fab" data-fab :title="t('remoteTitle')"></button>
  </div>
</template>
