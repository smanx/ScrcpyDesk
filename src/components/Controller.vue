<script setup>
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow, PhysicalPosition } from '@tauri-apps/api/window'
import { t, setLanguagePreference, translateError } from '../i18n'
import { setThemePreference } from '../theme'

const sessions = ref([])
const selectedId = ref('')
// 三级展开：0=悬浮球 1=常用按钮 2=全部按钮
const level = ref(1)
const tab = ref('device')
const position = ref(null) // 悬浮球当前物理左上角 [x, y]
const geom = ref(null) // 当前窗口物理几何 {x,y,w,h}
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

// 常用按钮（展开级别 1）：返回、主页、菜单、多任务
const commonActions = computed(() => [
  { code: 4, icon: '‹', label: t('remoteBack') },
  { code: 3, icon: '⌂', label: t('remoteHome') },
  { code: 82, icon: '☰', label: t('remoteMenu') },
  { code: 187, icon: '▤', label: t('remoteRecents') },
])

// 所有按钮：展开级别 2 显示（常用项已在级别 1 出现，这里保留完整集合）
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

// 定位：按当前展开级别把窗口放到投屏窗口内部，clamp 由后端保证不越界。
// desired 为悬浮球期望的左上角物理坐标；不传则用上次位置（或投屏窗口左上角内侧）。
async function applyBubbleGeometry(desiredX = null, desiredY = null) {
  let x = desiredX
  let y = desiredY
  if (x === null || y === null) {
    const saved = position.value
    if (saved) {
      [x, y] = saved
    } else {
      // 首次：放到投屏窗口内部左上角附近（后端会 clamp 到安全位置）
      x = -100000
      y = -100000
    }
  }
  try {
    const g = await invoke('place_controller_bubble', {
      desiredX: x,
      desiredY: y,
      level: level.value,
    })
    if (g) {
      geom.value = { x: g[0], y: g[1], w: g[2], h: g[3] }
      position.value = [g[0], g[1]]
      if (desiredX !== null) persist()
    }
  } catch (_) { /* 忽略 */ }
}

// 展开级别切换：0=球 → 1=常用 → 2=全部 → 回到 0；任意级别都可折叠回球
async function setLevel(next) {
  const target = Math.max(0, Math.min(2, next))
  if (target === level.value) return
  level.value = target
  markActive()
  await applyBubbleGeometry()
}

function collapseToBubble() {
  setLevel(0)
}

// 展开面板一律纵向内容，横向/纵向吸附的概念不再使用（悬浮球在窗口内自由定位）
const isHorizontal = computed(() => false)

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
    expanded: level.value > 0,
    tab: tab.value,
    edge: edge.value,
    edgeOffset: edgeOffset.value,
    thickness: barThickness.value,
    level: level.value,
  }).catch(() => {})
}

// ── 悬浮球拖动（重写）──
// 抖动根因：旧实现每帧用相对 clientX + place_controller_bubble（含 set_size），
// 且 200ms 定时定位与拖动争抢。新实现：
//  1) 用 screenX/screenY 屏幕绝对坐标，不受窗口自身移动导致的坐标漂移影响；
//  2) 拖动中只调 move_controller（仅 set_position，不 resize）；
//  3) rAF 节流，每帧最多一次定位，且丢弃中间帧只保留最新目标；
//  4) dragging 标志让 snapTimer 暂停重新定位，避免争抢。
let bubbleDrag = null
let dragRaf = 0
let dragTarget = null
function isDragging() { return !!bubbleDrag }

async function onBubblePointerDown(event) {
  if (event.button !== 0) return
  markActive()
  const g = geom.value
  const scale = await appWindow.scaleFactor().catch(() => 1)
  bubbleDrag = {
    startScreenX: event.screenX,
    startScreenY: event.screenY,
    startX: g ? g.x : (position.value?.[0] ?? 0),
    startY: g ? g.y : (position.value?.[1] ?? 0),
    scale: scale || 1,
    moved: false,
  }
  dragTarget = null
  try { event.currentTarget.setPointerCapture?.(event.pointerId) } catch (_) {}
}

function flushDrag() {
  dragRaf = 0
  if (!bubbleDrag || !dragTarget) return
  const { x, y } = dragTarget
  dragTarget = null
  invoke('move_controller', { desiredX: x, desiredY: y })
    .then((g) => {
      if (!g || !bubbleDrag) return
      geom.value = { ...(geom.value || {}), x: g[0], y: g[1] }
      position.value = [g[0], g[1]]
    })
    .catch(() => {})
}

function onBubblePointerMove(event) {
  if (!bubbleDrag) return
  const dx = (event.screenX - bubbleDrag.startScreenX) * bubbleDrag.scale
  const dy = (event.screenY - bubbleDrag.startScreenY) * bubbleDrag.scale
  if (Math.abs(dx) > 3 || Math.abs(dy) > 3) bubbleDrag.moved = true
  if (!bubbleDrag.moved) return
  dragTarget = {
    x: Math.round(bubbleDrag.startX + dx),
    y: Math.round(bubbleDrag.startY + dy),
  }
  if (!dragRaf) dragRaf = requestAnimationFrame(flushDrag)
  markActive()
}

async function onBubblePointerUp(event) {
  if (!bubbleDrag) return
  const moved = bubbleDrag.moved
  bubbleDrag = null
  if (dragRaf) { cancelAnimationFrame(dragRaf); dragRaf = 0 }
  const target = dragTarget
  dragTarget = null
  try { event.currentTarget.releasePointerCapture?.(event.pointerId) } catch (_) {}
  markActive()
  if (!moved && level.value === 0) {
    setLevel(1)
    return
  }
  if (moved) {
    // 松手后按最终目标重新完整定位（含 clamp），再持久化
    const x = target ? target.x : position.value?.[0]
    const y = target ? target.y : position.value?.[1]
    try {
      const g = await invoke('place_controller_bubble', {
        desiredX: x, desiredY: y, level: level.value,
      })
      if (g) {
        geom.value = { x: g[0], y: g[1], w: g[2], h: g[3] }
        position.value = [g[0], g[1]]
      }
    } catch (_) { /* 忽略 */ }
    persist()
  }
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
    // 会话从无到有时（悬浮窗首次显示）：从悬浮球开始，定位并重置为不透明
    if (!sessions.value.length && next.length) {
      level.value = 0
      applyBubbleGeometry()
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
    // 悬浮球位置：优先用保存值，否则由后端放到投屏窗口内侧
    position.value = cfg.controller_pos || null
    level.value = typeof cfg.controller_level === 'number'
      ? Math.max(0, Math.min(2, cfg.controller_level))
      : (cfg.controller_expanded !== false ? 1 : 0)
    tab.value = cfg.controller_tab === 'window' ? 'window' : 'device'
    edge.value = cfg.controller_edge || 'bottom'
    edgeOffset.value = cfg.controller_edge_offset || 0
    barThickness.value = cfg.controller_bar_thickness || 0
  } catch (_) { /* 忽略 */ }

  // 定位到投屏窗口内部；定时重新定位以跟随投屏窗口移动/缩放。
  // 最小化/恢复的显示交给 owned window 原生行为：不主动 hide（主动 hide 会覆盖原生
  // 恢复逻辑，导致恢复后按钮不出现）。最小化时只跳过定位，避免把窗口定位到屏幕外。
  await applyBubbleGeometry()
  snapTimer = setInterval(async () => {
    if (isDragging()) return
    try {
      if (await invoke('is_scrcpy_minimized')) return // owner 最小化，原生已隐藏悬浮球
      // 兜底：若 owner 已恢复但悬浮球仍未显示（个别环境下原生未自动恢复），主动显示
      if (!(await invoke('is_controller_visible')) && sessions.value.length) {
        await invoke('show_controller')
      }
    } catch (_) { /* 忽略 */ }
    applyBubbleGeometry()
  }, 200)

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
    :class="[`level-${level}`, { idle }]"
    @pointerdown="markActive"
    @pointermove="markActive"
  >
    <!-- 级别 0：悬浮球，可在投屏窗口内拖动，单击展开常用按钮 -->
    <button
      v-if="level === 0"
      class="remote-fab"
      data-fab
      :title="t('remoteTitle')"
      @pointerdown="onBubblePointerDown"
      @pointermove="onBubblePointerMove"
      @pointerup="onBubblePointerUp"
      @pointercancel="onBubblePointerUp"
    >
      <span>≡</span>
    </button>

    <!-- 级别 1 / 2：展开面板 -->
    <template v-else>
      <div class="remote-bar-head" data-no-drag>
        <span class="remote-bar-title">{{ level === 1 ? t('remoteCommon') : t('remoteAll') }}</span>
        <span class="remote-head-actions">
          <button
            v-if="level === 1"
            class="edge-btn"
            :title="t('remoteExpandAll')"
            @click="setLevel(2)"
          >⇱</button>
          <button
            v-else
            class="edge-btn"
            :title="t('remoteCollapse')"
            @click="setLevel(1)"
          >⇲</button>
          <button class="edge-btn" :title="t('remoteCollapse')" @click="collapseToBubble">●</button>
        </span>
      </div>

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
          v-for="(item, index) in level === 1 ? commonActions : allActions"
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
  </div>
</template>
