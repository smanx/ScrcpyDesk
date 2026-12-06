<script setup>
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useMessage } from 'naive-ui'
import { appLabel, t, translateError } from '../i18n'
import {
  state, allDevices, focusSession,
  startAiTask, cancelAiTask, clearAiRecords,
  setupAiListeners, refreshAiStatus, refreshAiRecords, saveAiTasks, getStreamUrl, loadAppsForDevice,
} from '../store'
import AiConfigDialog from './AiConfigDialog.vue'

const message = useMessage()
const configOpen = ref(false)
const editorOpen = ref(false)
const editingId = ref(null)
const activeTab = ref('timeline')
const expandedRecord = ref(null)
const retrySummary = ref('')

// 每个目标的投屏参数覆盖（ConfigPatch 稀疏字段），null 表示继承设备/应用配置
const defaultCast = () => ({
  audio_mode: null, quality: null, bitrate: null, resolution: null,
  flex: null, screen_off: null, wake_mode: null, fullscreen: null, record: null,
})
const form = reactive({
  name: '',
  device: '',
  targets: ['mirror'],
  castParams: { mirror: defaultCast() },
  instruction: '',
  summary: '',
  summary_locked: false,
  summary_ai_at: '',
  schedule: { enabled: false, kind: 'daily', time: '09:00', interval_min: 60 },
})

// 应用选择器：不选应用 = 镜像投屏；选应用 = 单应用投屏
const appPickerOpen = ref(false)
const appSearch = ref('')
const appPickerLoading = ref(false)

const tasks = computed(() => state.aiConfig?.tasks || [])
const deviceOptions = computed(() =>
  allDevices.value.map((d) => ({ label: `${d.name} · ${d.serial}`, value: d.serial })),
)
const targetOptions = computed(() => [
  { label: t('aiMirrorTarget'), value: 'mirror' },
  ...state.apps.map((a) => ({ label: appLabel(a.label), value: a.package })),
])
const scheduleOptions = [
  { label: () => t('aiScheduleDaily'), value: 'daily' },
  { label: () => t('aiScheduleInterval'), value: 'interval' },
]
const presets = computed(() => [
  { key: t('aiPresetOpenApp'), text: '打开抖音，在搜索框输入“猫”，然后截图当前画面。' },
  { key: t('aiPresetDaily'), text: '展开通知栏查看最新通知，然后收起通知栏并总结看到的内容。' },
])

// 当前选中的应用（null/undefined = 镜像投屏）
const selectedApp = computed(() => {
  const v = form.targets?.[0]
  return v && v !== 'mirror' ? v : null
})
const selectedAppLabel = computed(() => {
  const pkg = selectedApp.value
  if (!pkg) return t('aiMirrorTarget')
  const app = deviceApps.value.find((a) => a.package === pkg)
  return app ? appLabel(app.label) : pkg
})
const useMirror = () => { form.targets = ['mirror'] }

// 打开应用选择器：加载该设备的应用
async function openAppPicker() {
  if (!form.device) { message.warning(t('aiNeedDevice')); return }
  appPickerOpen.value = true
  appSearch.value = ''
  appPickerLoading.value = true
  try {
    await loadAppsForDevice(form.device, true)
  } finally {
    appPickerLoading.value = false
  }
}
// 应用选择器列表（来源：已加载的应用缓存）
const deviceApps = computed(() => state.appsByDevice[form.device] || (state.selectedSerial === form.device ? state.apps : []))
const filteredApps = computed(() => {
  const q = appSearch.value.trim().toLowerCase()
  if (!q) return deviceApps.value
  return deviceApps.value.filter((a) =>
    (a.label || '').toLowerCase().includes(q) || (a.package || '').toLowerCase().includes(q),
  )
})
function pickApp(app) {
  form.targets = [app.package]
  appPickerOpen.value = false
}

function openNew() {
  resetForm()
  editorOpen.value = true
}

function resetForm() {
  editingId.value = null
  form.name = ''
  form.device = state.selectedSerial || ''
  form.targets = ['mirror']
  form.castParams = { mirror: defaultCast() }
  form.instruction = ''
  form.summary = ''
  form.summary_locked = false
  form.summary_ai_at = ''
  form.schedule = { enabled: false, kind: 'daily', time: '09:00', interval_min: 60 }
  retrySummary.value = ''
}

async function editTask(task) {
  // 从后端现取该任务，避免用缓存的旧对象（AI 运行回写的总结可能还没同步过来）
  try {
    await refreshAiRecords()
    const fresh = tasks.value.find((x) => x.id === task.id)
    if (fresh) task = fresh
  } catch (_) { /* 用传入的 task 兜底 */ }
  editingId.value = task.id
  form.name = task.name
  form.device = task.device
  form.targets = task.targets.map((x) => (x.mode === 'mirror' ? 'mirror' : x.package))
  form.castParams = {}
  for (const x of task.targets) {
    const k = x.mode === 'mirror' ? 'mirror' : x.package
    form.castParams[k] = { ...defaultCast(), ...(x.cast || {}) }
  }
  form.instruction = task.instruction
  form.summary = task.summary || ''
  form.summary_locked = !!task.summary_locked
  form.summary_ai_at = task.summary_ai_at || ''
  Object.assign(form.schedule, task.schedule || {})
  retrySummary.value = ''
  editorOpen.value = true
}

function buildCast(key) {
  const src = form.castParams[key] || {}
  const out = {}
  for (const [k, v] of Object.entries(src)) if (v !== null && v !== undefined && v !== '') out[k] = v
  return Object.keys(out).length ? out : null
}
function toTargets(values) {
  return values.map((v) => {
    const isMirror = v === 'mirror'
    return {
      mode: isMirror ? 'mirror' : 'extended',
      package: isMirror ? null : v,
      cast: buildCast(v),
    }
  })
}

function ensureCast(key) {
  if (!form.castParams[key]) form.castParams[key] = defaultCast()
  return form.castParams[key]
}
// 目标增删时自动补齐/清理参数槽位
watch(() => [...form.targets], (keys) => {
  for (const k of keys) ensureCast(k)
  for (const k of Object.keys(form.castParams)) {
    if (!keys.includes(k) && !taskHasCast(k)) delete form.castParams[k]
  }
})
function taskHasCast(key) {
  const t = tasks.value.find((x) => x.id === editingId.value)
  return !!(t && t.targets.some((x) => (x.mode === 'mirror' ? 'mirror' : x.package) === key))
}

const audioOptions = computed(() => [
  { label: t('optionAudioDevice'), value: 'device' },
  { label: t('optionAudioComputer'), value: 'computer' },
  { label: t('optionAudioBoth'), value: 'both' },
])
const qualityOptions = computed(() => [
  { label: t('optionQualityAuto'), value: 'auto' },
  { label: t('optionQualityLow'), value: 'low' },
  { label: t('optionQualityMedium'), value: 'medium' },
  { label: t('optionQualityHigh'), value: 'high' },
])
const resolutionOptions = computed(() => [
  { label: t('optionResLocal'), value: 'local' },
  { label: t('optionResDevice'), value: 'device' },
  { label: t('optionRes720'), value: '720x1280' },
  { label: t('optionRes1080'), value: '1080x1920' },
  { label: t('optionRes1280'), value: '1280x720' },
  { label: t('optionRes1920'), value: '1920x1080' },
  { label: t('optionResCustom'), value: 'custom' },
])
const wakeOptions = computed(() => [
  { label: t('wakeKeepActive'), value: 'keep_active' },
  { label: t('wakeStayAwake'), value: 'stay_awake' },
  { label: t('wakeNone'), value: 'none' },
])

function targetLabel(pkg) {
  return !pkg || pkg === 'mirror' ? t('aiTargetMirror') : pkg
}
function targetSummary(task) {
  return task.targets.map((x) => targetLabel(x.package)).join(' / ')
}

function lastRecord(taskId) {
  return state.aiRecords.find((r) => r.task_id === taskId)
}

async function saveTask() {
  if (!form.name.trim()) return message.warning(t('aiTaskEmptyName'))
  if (!form.device) return message.warning(t('aiNeedDevice'))
  const id = editingId.value || `task${Date.now()}`
  const existing = tasks.value.find((x) => x.id === id)
  const task = {
    id,
    name: form.name.trim(),
    instruction: form.instruction.trim(),
    device: form.device,
    targets: toTargets(form.targets),
    schedule: {
      enabled: !!form.schedule.enabled,
      kind: form.schedule.kind,
      time: form.schedule.time,
      interval_min: Number(form.schedule.interval_min) || 60,
    },
    // 用户编辑总结后自动锁定，避免下次 AI 运行把人工内容冲掉
    summary: form.summary.trim(),
    summary_locked: !!form.summary_locked || form.summary.trim() !== (existing?.summary || ''),
    summary_ai_at: existing?.summary_ai_at || '',
    created_at: existing?.created_at || String(Date.now()),
    updated_at: String(Date.now()),
  }
  const list = tasks.value.slice()
  const idx = list.findIndex((x) => x.id === id)
  if (idx >= 0) list.splice(idx, 1, task)
  else list.push(task)
  try {
    await saveAiTasks(list)
    message.success(t('aiTaskSaved'))
    editorOpen.value = false
    resetForm()
  } catch (e) {
    message.error(translateError(e))
  }
}

async function deleteTask(task) {
  if (!window.confirm(t('aiDeleteTaskConfirm', { name: task.name }))) return
  try {
    await saveAiTasks(tasks.value.filter((x) => x.id !== task.id))
    message.success(t('aiTaskDeleted'))
  } catch (e) {
    message.error(translateError(e))
  }
}

async function executeTask(task) {
  if (state.aiBusy) return message.warning(t('aiRunning'))
  if (!state.aiConfig?.api?.model) return message.warning(t('aiNeedApi'))
  // 切到任务目标设备，保持界面与投屏会话一致
  if (state.selectedSerial !== task.device) state.selectedSerial = task.device
  try {
    await startAiTask({
      instruction: task.instruction,
      device: task.device,
      targets: task.targets,
      taskId: task.id,
    })
    message.success(t('aiExecutingTask', { name: task.name }))
    activeTab.value = 'timeline'
  } catch (e) {
    message.error(translateError(e))
  }
}

// ── 执行中的实时数据 ──
// 显示所有会话：AI 任务可能用与当前选中设备不同的 serial 启动投屏
const sessions = computed(() => state.sessions)
function sessionForTarget(label) {
  if (!label || label === 'mirror') return sessions.value.find((s) => s.mode === 'mirror')
  return sessions.value.find((s) => s.app === label)
}
const streamBase = ref('')
const activeSessionId = ref(null)

const activeSession = computed(() => {
  if (!sessions.value.length) return null
  return sessions.value.find((s) => s.id === activeSessionId.value) || sessions.value[0]
})

function streamUrl(s) {
  if (!s || !streamBase.value) return ''
  const display = s.display_id === null || s.display_id === undefined ? '' : `&display=${s.display_id}`
  return `${streamBase.value}?serial=${encodeURIComponent(s.serial)}${display}&fps=8`
}

function pickSession(s) {
  activeSessionId.value = s.id
}

function statusText(s) {
  const map = { success: t('aiStatusSuccess'), failed: t('aiStatusFailed'), cancelled: t('aiStatusCancelled'), running: t('aiStatusRunning') }
  return map[s] || s
}
function timeOf(at) {
  const n = Number(at)
  return n ? new Date(n).toLocaleTimeString() : '--'
}
function fmtMs(ms) {
  if (!ms && ms !== 0) return '--'
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${ms}ms`
}
async function cancel() {
  try { await cancelAiTask() } catch (e) { message.error(translateError(e)) }
}
async function clearHistory() {
  if (!window.confirm(t('aiClearRecordsConfirm'))) return
  try {
    await clearAiRecords()
    message.success(t('aiClearRecords'))
  } catch (e) { message.error(translateError(e)) }
}
async function retry(record) {
  retrySummary.value = record.summary || ''
  state.selectedSerial = record.device
  const task = tasks.value.find((x) => x.id === record.task_id)
  if (task) await editTask(task)
  else {
    form.instruction = record.instruction
    form.targets = record.targets.map((x) => (x.mode === 'mirror' ? 'mirror' : x.package))
    form.castParams = {}
    for (const x of record.targets) {
      const k = x.mode === 'mirror' ? 'mirror' : x.package
      form.castParams[k] = { ...defaultCast(), ...(x.cast || {}) }
    }
  }
  form.summary = record.summary || ''
  form.summary_locked = true
  activeTab.value = 'timeline'
  window.scrollTo({ top: 0, behavior: 'smooth' })
}

onMounted(() => {
  setupAiListeners()
  refreshAiStatus()
  getStreamUrl().then((url) => { streamBase.value = url })
  refreshAiRecords().then(() => {
    if (!form.device) form.device = state.selectedSerial || ''
  })
})
</script>

<template>
  <div class="page ai-page">
    <!-- ① 任务编辑器：弹框形式（新增/编辑） -->
    <n-modal
      v-model:show="editorOpen"
      preset="card"
      :title="editingId ? t('aiEditTask') : t('aiNewTask')"
      style="width: 720px; max-width: 94vw"
      :mask-closable="false"
      @update:show="(v) => { if (!v) resetForm() }"
    >
      <div class="ai-editor">

      <div class="ai-form-row ai-row-main">
        <div class="ai-field ai-field-name">
          <label>{{ t('aiTaskName') }}</label>
          <n-input v-model:value="form.name" size="small" :placeholder="t('aiTaskNamePlaceholder')" />
        </div>
        <div class="ai-field ai-field-device">
          <label>{{ t('aiDevice') }}</label>
          <n-select v-model:value="form.device" size="small" :options="deviceOptions" :placeholder="t('aiSelectDevice')" />
        </div>
      </div>

      <div class="ai-form-row ai-row-content">
        <div class="ai-field ai-field-targets">
          <label>{{ t('aiTargets') }}</label>
          <div class="ai-target-picker">
            <n-button size="small" :type="selectedApp ? 'default' : 'primary'" @click="useMirror">
              {{ t('aiMirrorTarget') }}
            </n-button>
            <n-button size="small" :type="selectedApp ? 'primary' : 'default'" @click="openAppPicker">
              {{ selectedApp ? selectedAppLabel : t('aiChooseApp') }}
            </n-button>
          </div>
        </div>
        <div class="ai-field ai-field-instruction">
          <label>{{ t('aiInstruction') }}</label>
          <n-input v-model:value="form.instruction" type="textarea" :rows="2" size="small" :placeholder="t('aiInstructionPlaceholder')" />
        </div>
      </div>

      <!-- 任务总结：AI 每次运行后生成，用户可编辑/修改/删除/增加 -->
      <div class="ai-summary-editor">
        <div class="ai-summary-head">
          <label>{{ t('aiTaskSummary') }}</label>
          <div class="ai-summary-lock">
            <span>{{ t('aiSummaryLocked') }}</span>
            <n-switch v-model:value="form.summary_locked" size="small" />
          </div>
        </div>
        <n-input
          v-model:value="form.summary"
          type="textarea"
          :rows="3"
          size="small"
          :placeholder="t('aiTaskSummaryPlaceholder')"
        />
        <div class="ai-summary-hint">
          {{ t('aiSummaryLockedHint') }}
          <span v-if="form.summary_ai_at"> · {{ t('aiSummaryAiGenerated') }}: {{ new Date(Number(form.summary_ai_at)).toLocaleString() }}</span>
        </div>
      </div>

      <!-- 每个目标的投屏参数（展开设置，null 表示继承设备/应用配置） -->
      <div v-if="form.targets.length" class="ai-cast-params">
        <n-collapse>
          <n-collapse-item :title="t('aiCastParams')" name="cast">
            <div v-for="key in form.targets" :key="key" class="ai-cast-target">
              <div class="ai-cast-target-title">{{ key === 'mirror' ? t('aiMirrorTarget') : key }}</div>
              <div class="ai-cast-grid">
                <div class="ai-cast-field">
                  <label>{{ t('sound') }}</label>
                  <n-select v-model:value="form.castParams[key].audio_mode" size="tiny" clearable :options="audioOptions" :placeholder="t('aiInherit')" />
                </div>
                <div class="ai-cast-field">
                  <label>{{ t('quality') }}</label>
                  <n-select v-model:value="form.castParams[key].quality" size="tiny" clearable :options="qualityOptions" :placeholder="t('aiInherit')" />
                </div>
                <div class="ai-cast-field">
                  <label>{{ t('resolution') }}</label>
                  <n-select v-model:value="form.castParams[key].resolution" size="tiny" clearable filterable :options="resolutionOptions" :placeholder="t('aiInherit')" />
                </div>
                <div class="ai-cast-field">
                  <label>{{ t('bitrate') }}</label>
                  <n-input-number v-model:value="form.castParams[key].bitrate" size="tiny" :min="1" :max="100" :show-button="false" :placeholder="t('aiInherit')" />
                </div>
                <div class="ai-cast-field">
                  <label>{{ t('maxFps') }}</label>
                  <n-input-number v-model:value="form.castParams[key].flex" size="tiny" :min="0" :max="120" :show-button="false" :placeholder="t('aiInherit')" />
                </div>
                <div class="ai-cast-field">
                  <label>{{ t('screenOff') }}</label>
                  <n-select v-model:value="form.castParams[key].screen_off" size="tiny" clearable :options="[{label:t('yes'),value:true},{label:t('no'),value:false}]" :placeholder="t('aiInherit')" />
                </div>
                <div class="ai-cast-field">
                  <label>{{ t('wakeMode') }}</label>
                  <n-select v-model:value="form.castParams[key].wake_mode" size="tiny" clearable :options="wakeOptions" :placeholder="t('aiInherit')" />
                </div>
                <div class="ai-cast-field">
                  <label>{{ t('fullscreen') }}</label>
                  <n-select v-model:value="form.castParams[key].fullscreen" size="tiny" clearable :options="[{label:t('yes'),value:true},{label:t('no'),value:false}]" :placeholder="t('aiInherit')" />
                </div>
              </div>
            </div>
          </n-collapse-item>
        </n-collapse>
      </div>

      <div class="ai-form-row ai-form-schedule">
        <div class="ai-field ai-field-schedule-switch">
          <label>{{ t('aiSchedule') }}</label>
          <n-switch v-model:value="form.schedule.enabled" size="small" />
        </div>
        <div class="ai-field ai-field-schedule-kind">
          <label>{{ t('aiScheduleType') }}</label>
          <n-select v-model:value="form.schedule.kind" size="small" :options="scheduleOptions" :disabled="!form.schedule.enabled" />
        </div>
        <div class="ai-field ai-field-schedule-value">
          <label v-if="form.schedule.kind === 'daily'">{{ t('aiScheduleTime') }}</label>
          <label v-else>{{ t('aiScheduleIntervalMin') }}</label>
          <n-input v-if="form.schedule.kind === 'daily'" v-model:value="form.schedule.time" size="small" placeholder="09:00" :disabled="!form.schedule.enabled" />
          <n-input-number v-else v-model:value="form.schedule.interval_min" size="small" :min="1" :max="1440" :disabled="!form.schedule.enabled" />
        </div>
        <div class="ai-field ai-field-presets">
          <label>{{ t('aiPreset') }}</label>
          <div class="ai-presets">
            <button v-for="p in presets" :key="p.key" @click="form.instruction = p.text">{{ p.key }}</button>
          </div>
        </div>
      </div>
      <div class="ai-hint">{{ t('aiTaskScheduleHint') }}</div>
      <div v-if="retrySummary" class="ai-retry-note">
        <strong>{{ t('aiPreviousSummary') }}：</strong>{{ retrySummary }}
      </div>
      </div>

      <template #footer>
        <div class="dialog-footer">
          <div class="footer-spacer"></div>
          <n-button @click="editorOpen = false; resetForm()">{{ t('cancel') }}</n-button>
          <n-button type="primary" @click="saveTask">{{ editingId ? t('aiUpdateTask') : t('aiSaveTask') }}</n-button>
        </div>
      </template>
    </n-modal>

    <!-- 应用选择弹框：列出设备上的所有应用，可搜索筛选 -->
    <n-modal
      v-model:show="appPickerOpen"
      preset="card"
      :title="t('aiChooseApp')"
      style="width: 480px; max-width: 92vw"
      :mask-closable="true"
    >
      <div class="ai-app-picker">
        <n-input v-model:value="appSearch" size="small" clearable :placeholder="t('aiSearchApp')" />
        <div v-if="appPickerLoading" class="ai-app-picker-loading">{{ t('loading') }}</div>
        <div v-else class="ai-app-picker-list">
          <button
            v-for="app in filteredApps"
            :key="app.package"
            class="ai-app-picker-item"
            :class="{ active: selectedApp === app.package }"
            @click="pickApp(app)"
          >
            <span class="ai-app-picker-name">{{ appLabel(app.label) }}</span>
            <span class="ai-app-picker-pkg">{{ app.package }}</span>
          </button>
          <div v-if="!filteredApps.length" class="empty-state compact">{{ t('noApps') }}</div>
        </div>
      </div>
      <template #footer>
        <div class="dialog-footer">
          <div class="footer-spacer"></div>
          <n-button @click="appPickerOpen = false">{{ t('cancel') }}</n-button>
        </div>
      </template>
    </n-modal>

    <!-- ② 任务列表 -->
    <div class="ai-tasklist">
      <div class="ai-block-head">
        <span class="section-bar"></span>
        <span class="section-title">{{ t('aiTasks') }}</span>
        <span class="section-count">{{ tasks.length }}</span>
        <div class="footer-spacer"></div>
        <n-button size="tiny" secondary @click="configOpen = true">⚙ {{ t('aiSettings') }}</n-button>
        <n-button size="tiny" type="primary" @click="openNew">＋ {{ t('aiNewTask') }}</n-button>
      </div>
      <div v-if="tasks.length" class="ai-task-table">
        <div class="ai-task-thead">
          <span>{{ t('aiTaskName') }}</span>
          <span>{{ t('aiDevice') }}</span>
          <span>{{ t('aiTargets') }}</span>
          <span>{{ t('aiInstruction') }}</span>
          <span>{{ t('aiSchedule') }}</span>
          <span></span>
        </div>
        <div v-for="task in tasks" :key="task.id" class="ai-task-row" :class="{ editing: editingId === task.id }">
          <span class="ai-task-name">{{ task.name }}</span>
          <span class="ai-task-device">{{ task.device }}</span>
          <span class="ai-task-targets">{{ targetSummary(task) }}</span>
          <span class="ai-task-instruction">{{ task.instruction || '--' }}</span>
          <span class="ai-task-schedule">
            <template v-if="task.schedule?.enabled">
              {{ task.schedule.kind === 'daily' ? task.schedule.time : `${task.schedule.interval_min}min` }}
            </template>
            <template v-else>--</template>
          </span>
          <span class="ai-task-actions">
            <n-button size="tiny" type="primary" :disabled="state.aiBusy" @click="executeTask(task)">{{ t('aiExecuteNow') }}</n-button>
            <n-button size="tiny" secondary @click="editTask(task)">{{ t('aiEditTask') }}</n-button>
            <n-button size="tiny" quaternary type="error" @click="deleteTask(task)">{{ t('aiDeleteTask') }}</n-button>
          </span>
        </div>
      </div>
      <div v-else class="empty-state compact">{{ t('aiNoTasks') }}</div>
    </div>

    <!-- ③ 执行面板 -->
    <div class="ai-panel">
      <div class="ai-block-head">
        <span class="section-bar"></span>
        <span class="section-title">{{ t('aiTimeline') }}</span>
        <div class="footer-spacer"></div>
        <n-button v-if="state.aiBusy" size="tiny" type="error" @click="cancel">{{ t('aiCancel') }}</n-button>
      </div>
      <n-tabs v-model:value="activeTab" type="line" size="small" animated>
        <n-tab-pane name="timeline" :tab="t('aiTimeline')">
          <div v-if="state.aiSteps.length" class="ai-step-list">
            <div v-for="s in state.aiSteps" :key="s.index" class="ai-step" :class="s.status">
              <span class="ai-step-index">{{ s.index }}</span>
              <div class="ai-step-main">
                <div class="ai-step-head">
                  <strong>{{ s.action }}</strong>
                  <span class="ai-step-target">{{ targetLabel(s.target) }}</span>
                  <span class="ai-step-status">{{ s.status === 'success' ? t('aiStepSuccess') : t('aiStepFail') }}</span>
                  <span class="ai-step-time">{{ timeOf(s.at) }} · {{ fmtMs(s.duration_ms) }}</span>
                </div>
                <div class="ai-step-detail">{{ s.detail }}</div>
              </div>
            </div>
          </div>
          <div v-else class="empty-state compact">{{ t('aiNoSteps') }}</div>
        </n-tab-pane>

        <n-tab-pane name="screen" :tab="t('aiScreenData')">
          <div class="ai-hint">{{ t('aiScreenshotHint') }}</div>
          <div v-if="sessions.length" class="ai-live-wrap">
            <div class="ai-session-tabs">
              <button
                v-for="s in sessions"
                :key="s.id"
                class="ai-session-tab"
                :class="{ active: activeSession?.id === s.id }"
                @click="pickSession(s)"
              >{{ s.label }}</button>
            </div>
            <div class="ai-live-screen">
              <img v-if="streamUrl(activeSession)" :src="streamUrl(activeSession)" alt="live screen" />
              <div v-else class="ai-shot-empty">{{ t('aiNoSession') }}</div>
            </div>
            <div v-if="activeSession" class="ai-metrics ai-live-metrics">
              <span>{{ activeSession.resolution || '--' }}</span>
              <span v-if="state.aiFps !== null && state.aiFps !== undefined">{{ state.aiFps }} FPS</span>
              <span v-if="activeSession.display_id !== null && activeSession.display_id !== undefined">display {{ activeSession.display_id }}</span>
              <span>{{ activeSession.serial }}</span>
            </div>
          </div>
          <div v-else class="empty-state compact">{{ t('aiNoSession') }}</div>
        </n-tab-pane>

        <n-tab-pane name="logs" :tab="t('aiLogs')">
          <div v-if="state.aiLogs.length" class="ai-log-list">
            <div v-for="(l, i) in state.aiLogs" :key="i" class="ai-log" :class="l.level">
              <span class="ai-log-time">{{ timeOf(l.at) }}</span>
              <span class="ai-log-level">{{ l.level }}</span>
              <span class="ai-log-msg">{{ l.message }}</span>
            </div>
          </div>
          <div v-else class="empty-state compact">{{ t('aiNoLogs') }}</div>
        </n-tab-pane>
      </n-tabs>
    </div>

    <!-- ④ 执行记录 -->
    <div class="ai-history">
      <div class="ai-block-head">
        <span class="section-bar"></span>
        <span class="section-title">{{ t('aiHistory') }}</span>
        <span class="section-count">{{ state.aiRecords.length }}</span>
        <div class="footer-spacer"></div>
        <n-button size="tiny" quaternary type="error" :disabled="!state.aiRecords.length" @click="clearHistory">{{ t('aiClearRecords') }}</n-button>
      </div>
      <div v-if="state.aiRecords.length" class="ai-record-list">
        <div v-for="r in state.aiRecords" :key="r.id" class="ai-record">
          <div class="ai-record-row" @click="expandedRecord = expandedRecord === r.id ? null : r.id">
            <span class="ai-record-time">{{ timeOf(r.started_at) }}</span>
            <span class="ai-record-status" :class="r.status">{{ statusText(r.status) }}</span>
            <span class="ai-record-task">{{ tasks.find((t) => t.id === r.task_id)?.name || t('aiRunning') }}</span>
            <span class="ai-record-instruction">{{ r.instruction }}</span>
            <span class="ai-record-duration">{{ fmtMs(r.duration_ms) }}</span>
          </div>
          <div v-if="expandedRecord === r.id" class="ai-record-detail">
            <div class="ai-summary"><strong>{{ t('aiSummary') }}：</strong>{{ r.summary || '--' }}</div>
            <div v-if="r.previous_summary" class="ai-previous"><strong>{{ t('aiPreviousSummary') }}：</strong>{{ r.previous_summary }}</div>
            <div class="ai-record-steps">
              <div v-for="s in r.steps" :key="s.index" class="ai-record-step" :class="s.status">
                {{ s.index }}. {{ s.action }} · {{ targetLabel(s.target) }} · {{ s.status }} · {{ fmtMs(s.duration_ms) }}
              </div>
            </div>
            <div class="ai-record-actions">
              <n-button size="tiny" secondary @click="retry(r)">{{ t('aiRetryWithSummary') }}</n-button>
            </div>
          </div>
        </div>
      </div>
      <div v-else class="empty-state compact">{{ t('aiNoRecords') }}</div>
    </div>

    <AiConfigDialog v-if="configOpen" @close="configOpen = false" />
  </div>
</template>
