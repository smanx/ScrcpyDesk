<script setup>
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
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
const edge = ref('bottom') // 吸附边：top/bottom/left/right
const edgeOffset = ref(0)
const barThickness = ref(0)
const barGeom = ref(null) // {w,h} 当前栏几何，用于判断滚动方向
const scrollState = reactive({ left: 0, right: 0, top: 0, bottom: 0 })
const scrolling = ref(false)
let scrollHideTimer = null
function markScrolling() {
  scrolling.value = true
  clearTimeout(scrollHideTimer)
  scrollHideTimer = setTimeout(() => { scrolling.value = false }, 900)
}
const inputText = ref('')
const adbKeyboardReady = ref(false)
const previousIme = ref('')
const imeSessionId = ref('') // 记录启用 ADBKeyboard 的会话，切换时恢复
const inputBusy = ref(false)
let idleTimer = null
let timer = null
let snapTimer = null
let unlistenFps = null
let fpsTimer = null
let statusTimer = null

const appWindow = getCurrentWindow()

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

// 所有按钮列成一排：合并设备动作与窗口动作
const allActions = computed(() => [...deviceActions.value, ...windowActions.value])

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

// 吸附定位：长度跟随当前窗口在该边方向上的尺寸，由后端按显示器计算并设置
async function applyBarGeometry() {
  try {
    // 折叠态用细条厚度（18px），展开态用配置的厚度（0=默认）
    const thickness = expanded.value ? barThickness.value : 18
    const geom = await invoke('snap_controller', {
      edge: edge.value,
      offset: edgeOffset.value,
      thickness,
      collapsed: !expanded.value,
    })
    if (geom) barGeom.value = { x: geom[0], y: geom[1], w: geom[2], h: geom[3] }
  } catch (_) { /* 忽略 */ }
}

const isHorizontal = computed(() => edge.value === 'top' || edge.value === 'bottom')

// 滚轮 / 按住拖动滚动控制栏内容
function onWheel(event) {
  const el = scrollContainer.value
  if (!el) return
  if (isHorizontal.value) {
    el.scrollLeft += event.deltaY
  } else {
    el.scrollTop += event.deltaY
  }
  markScrolling()
  updateScrollState()
}
function updateScrollState() {
  const el = scrollContainer.value
  if (!el) return
  scrollState.left = el.scrollLeft > 2
  scrollState.right = el.scrollLeft + el.clientWidth < el.scrollWidth - 2
  scrollState.top = el.scrollTop > 2
  scrollState.bottom = el.scrollTop + el.clientHeight < el.scrollHeight - 2
}
let scrollDrag = null
function onScrollDragDown(event) {
  const el = scrollContainer.value
  if (!el || event.button !== 0) return
  if (event.target.closest('[data-no-drag]')) return
  scrollDrag = { x: event.clientX, y: event.clientY, left: el.scrollLeft, top: el.scrollTop }
  try { event.currentTarget.setPointerCapture?.(event.pointerId) } catch (_) {}
}
function onScrollDragMove(event) {
  if (!scrollDrag) return
  const el = scrollContainer.value
  if (!el) return
  if (isHorizontal.value) el.scrollLeft = scrollDrag.left - (event.clientX - scrollDrag.x)
  else el.scrollTop = scrollDrag.top - (event.clientY - scrollDrag.y)
  markScrolling()
  updateScrollState()
}
function onScrollDragUp(event) {
  if (!scrollDrag) return
  scrollDrag = null
  try { event.currentTarget.releasePointerCapture?.(event.pointerId) } catch (_) {}
}
const scrollContainer = ref(null)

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
    edge: edge.value,
    edgeOffset: edgeOffset.value,
    thickness: barThickness.value,
  }).catch(() => {})
}

async function toggle() {
  expanded.value = !expanded.value
  markActive()
  await applyBarGeometry()
  persist()
}

// 吸附边改变时重新定位
async function setEdge(next) {
  edge.value = next
  await applyBarGeometry()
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
async function refresh() {
  try {
    const next = await invoke('list_sessions')
    // 会话从无到有时（悬浮窗首次显示）：默认展开，并重置为不透明
    if (!sessions.value.length && next.length) {
      expanded.value = true
      applyBarGeometry()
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
    edge.value = cfg.controller_edge || 'bottom'
    edgeOffset.value = cfg.controller_edge_offset || 0
    barThickness.value = cfg.controller_bar_thickness || 0
  } catch (_) { /* 忽略 */ }

  // 吸附定位：长度跟随主窗口；定时重新吸附以跟随主窗口移动/缩放
  await applyBarGeometry()
  snapTimer = setInterval(() => { applyBarGeometry() }, 200)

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
  clearInterval(snapTimer)
  clearTimeout(statusTimer)
  clearTimeout(fpsTimer)
  clearTimeout(idleTimer)
  clearTimeout(scrollHideTimer)
  if (unlistenFps) unlistenFps()
})
</script>

<template>
  <div
    class="remote-root"
    :class="[isHorizontal ? 'horizontal' : 'vertical', { collapsed: !expanded, idle }]"
  >
    <template v-if="expanded">
      <div
        ref="scrollContainer"
        class="remote-scroll"
        :class="{ scrolling }"
        @wheel.prevent="onWheel"
        @scroll="updateScrollState"
        @pointerdown="onScrollDragDown"
        @pointermove="onScrollDragMove"
        @pointerup="onScrollDragUp"
        @pointercancel="onScrollDragUp"
      >
        <button
          v-for="(item, index) in allActions"
          :key="index"
          data-no-drag
          class="remote-tile"
          :title="item.label"
          :disabled="!selected || cooldown"
          @click="press(item)"
        >
          <span class="remote-icon">{{ item.icon }}</span>
        </button>
      </div>
      <div v-if="textPanel" class="remote-text-panel" data-no-drag>
        <div class="text-panel-head">
          <span>{{ t('remoteTextInput') }}</span>
          <button class="remote-x" :title="t('close')" @click="closeTextPanel">×</button>
        </div>
        <template v-if="!adbKeyboardReady">
          <p class="text-panel-hint">{{ t('imeInstallHint') }}</p>
          <button class="text-panel-action" :disabled="inputBusy" @click="enableIme">
            {{ inputBusy ? '…' : t('imeInstallAction') }}
          </button>
        </template>
        <template v-else>
          <textarea
            v-model="inputText"
            class="text-panel-input"
            :placeholder="t('textInputPlaceholder')"
            rows="3"
            @keydown.ctrl.enter="sendInputText"
          ></textarea>
          <button class="text-panel-action" :disabled="inputBusy || !inputText" @click="sendInputText">
            {{ inputBusy ? '…' : t('textSend') }}
          </button>
        </template>
      </div>
    </template>
    <button v-else class="remote-fab" data-fab :title="t('remoteTitle')" @click="toggle">≡</button>
  </div>
</template>
