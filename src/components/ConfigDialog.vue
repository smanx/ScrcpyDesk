<script setup>
import { computed, onMounted, reactive, ref } from 'vue'
import { useMessage } from 'naive-ui'
import { t, translateError, appLabel } from '../i18n'
import { getEffective, saveLayer, clearLayer, currentDevice, getLocalPpi } from '../store'

const props = defineProps({
  layer: { type: String, required: true },
  packageName: { type: String, default: null },
  label: { type: String, default: '' },
})
const emit = defineEmits(['close'])
const message = useMessage()
const localPpi = ref(0)

const resolutionOptions = computed(() => [
  { label: t('optionResLocal'), value: 'local' },
  { label: t('optionResDevice'), value: 'device' },
  { label: t('optionRes720'), value: '720x1280' },
  { label: t('optionRes1080'), value: '1080x1920' },
  { label: t('optionRes1280'), value: '1280x720' },
  { label: t('optionRes1920'), value: '1920x1080' },
  { label: t('optionRes2560'), value: '2560x1440' },
  { label: t('optionResCustom'), value: 'custom' },
])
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
const wakeOptions = computed(() => [
  { label: t('wakeKeepActive'), value: 'keep_active' },
  { label: t('wakeStayAwake'), value: 'stay_awake' },
  { label: t('wakeNone'), value: 'none' },
])
const keyboardOptions = computed(() => [
  { label: t('keyboardSdk'), value: 'sdk' },
  { label: t('keyboardUhid'), value: 'uhid' },
  { label: t('keyboardDisabled'), value: 'disabled' },
])
const imeOptions = computed(() => [
  { label: t('imeLocal'), value: 'local' },
  { label: t('imeFallback'), value: 'fallback' },
  { label: t('imeHide'), value: 'hide' },
])
// 屏幕操作：none/on/off（on/off 互斥，单选保证）
const screenActionOptions = computed(() => [
  { label: t('actNone'), value: 'none' },
  { label: t('screenOn'), value: 'on' },
  { label: t('screenOff'), value: 'off' },
])
// 锁屏操作：none/lock/unlock（互斥，单选保证）
const lockActionOptions = computed(() => [
  { label: t('actNone'), value: 'none' },
  { label: t('lockDevice'), value: 'lock' },
  { label: t('unlockDevice'), value: 'unlock' },
])

// 四个区块，每块可折叠；resolution/dpi 特殊块归入 connect 组
const collapsed = reactive({ connect: false, after: false, runtime: false, disconnect: false })
const groups = computed(() => [
  {
    id: 'connect', labelKey: 'sectionConnect',
    fields: [
      { key: 'special_resolution' }, // 模板里渲染分辨率/DPI/自适应块
      { key: 'audio_mode', labelKey: 'sound', type: 'select', options: audioOptions.value },
      { key: 'quality', labelKey: 'quality', type: 'select', options: qualityOptions.value },
      { key: 'bitrate', labelKey: 'bitrate', type: 'slider' },
      { key: 'fullscreen', labelKey: 'fullscreen', type: 'switch' },
      { key: 'record', labelKey: 'record', type: 'switch' },
      { key: 'wake_mode', labelKey: 'wakeMode', type: 'select', options: wakeOptions.value },
      { key: 'screen_off', labelKey: 'screenOff', type: 'switch' },
      { key: 'clipboard_sync', labelKey: 'clipboardSync', type: 'switch', hintKey: 'clipboardSyncHint' },
      { key: 'keyboard_mode', labelKey: 'keyboardMode', type: 'select', options: keyboardOptions.value, hintKey: 'keyboardModeHint' },
      { key: 'prefer_text', labelKey: 'preferText', type: 'switch', hintKey: 'preferTextHint' },
      { key: 'ime_policy', labelKey: 'imePolicy', type: 'select', options: imeOptions.value, hintKey: 'imePolicyHint' },
    ],
  },
  {
    id: 'after', labelKey: 'sectionAfterConnect',
    fields: [
      { key: 'after_connect_delay', labelKey: 'actionDelay', type: 'number', hintKey: 'actionDelayHint' },
      { key: 'after_connect_screen', labelKey: 'screenAction', type: 'select', options: screenActionOptions.value },
      { key: 'after_connect_lock', labelKey: 'lockAction', type: 'select', options: lockActionOptions.value },
    ],
  },
  {
    id: 'runtime', labelKey: 'sectionRuntime', hintKey: 'sectionRuntimeHint',
    fields: [],
  },
  {
    id: 'disconnect', labelKey: 'sectionDisconnect',
    fields: [
      { key: 'disconnect_delay', labelKey: 'actionDelay', type: 'number', hintKey: 'actionDelayHint' },
      { key: 'disconnect_screen', labelKey: 'screenAction', type: 'select', options: screenActionOptions.value },
      { key: 'disconnect_lock', labelKey: 'lockAction', type: 'select', options: lockActionOptions.value },
      { key: 'hide_app_on_close', labelKey: 'hideAppOnClose', type: 'switch', hintKey: 'hideAppOnCloseHint' },
      { key: 'auto_reconnect', labelKey: 'autoReconnect', type: 'switch', hintKey: 'autoReconnectHint' },
    ],
  },
])
const trackedKeys = [
  'audio_mode', 'quality', 'bitrate', 'fullscreen', 'record',
  'wake_mode', 'clipboard_sync', 'keyboard_mode', 'prefer_text', 'ime_policy', 'screen_off',
  'after_connect_delay', 'after_connect_screen', 'after_connect_lock',
  'disconnect_delay', 'disconnect_screen', 'disconnect_lock',
  'auto_reconnect', 'hide_app_on_close', 'resolution', 'flex', 'dpi',
]

const form = reactive({})
const sources = ref({})
const original = ref({})
const saving = ref(false)
const resolutionChoice = ref('device')

const title = computed(() => {
  if (props.layer === 'default') return t('titleDefault')
  if (props.layer === 'device') return t('titleDevice', { name: currentDevice.value?.name || '' })
  return t('titleApp', { name: appLabel(props.label) || props.packageName })
})

const sourceColors = { app: '#6366f1', device: '#f59e0b', default: '#9ca3af' }
const sourceTextKeys = { app: 'legendApp', device: 'legendDevice', default: 'legendDefault' }

function sourceKey(key) {
  return sources.value[key] || 'default'
}

function sourceColor(key) {
  return sourceColors[sourceKey(key)]
}

function sourceText(key) {
  return t(sourceTextKeys[sourceKey(key)])
}

const isCustomResolution = computed(() => resolutionChoice.value === 'custom')
const parts = computed(() => String(form.resolution || '1920x1080').split('x'))
const width = computed({
  get: () => Number(parts.value[0]) || 1920,
  set: (v) => { form.resolution = `${Math.max(1, Number(v) || 1)}x${height.value}` },
})
const height = computed({
  get: () => Number(parts.value[1]) || 1080,
  set: (v) => { form.resolution = `${width.value}x${Math.max(1, Number(v) || 1)}` },
})

function onResolutionChange(value) {
  resolutionChoice.value = value
  if (value === 'device') {
    form.resolution = 'default'
    if (form.flex) form.flex = false // 固定设备尺寸与自适应冲突
  } else if (value === 'local') {
    form.resolution = 'local'
    // local 可与自适应叠加，不清 flex
  } else {
    if (form.flex) form.flex = false // 固定分辨率与自适应冲突
    form.resolution = value === 'custom' ? '1920x1080' : value
  }
}

// 自适应分辨率开关：只对扩展投屏生效，开启时分辨率用控制端(本地)
function onFlexChange(value) {
  form.flex = value
  if (value) {
    form.resolution = 'local'
    resolutionChoice.value = 'local'
  }
}

const resolutionSources = computed(() => {
  const seen = new Set()
  const result = []
  for (const key of ['resolution', 'flex']) {
    const layer = sourceKey(key)
    if (!seen.has(layer)) {
      seen.add(layer)
      result.push({ layer, color: sourceColors[layer], text: t(sourceTextKeys[layer]) })
    }
  }
  return result
})

onMounted(async () => {
  getLocalPpi().then((v) => { localPpi.value = v })
  try {
    const eff = await getEffective(props.layer === 'app' ? props.packageName : null)
    Object.assign(form, eff.values)
    if (form.dpi == null) form.dpi = 0
    if (form.flex == null) form.flex = false
    original.value = { ...eff.values }
    sources.value = eff.sources
    if (form.flex) form.resolution = 'local' // 自适应分辨率始终跟控制端
    if (form.resolution === 'local') {
      resolutionChoice.value = 'local'
    } else if (form.resolution === 'default' || !form.resolution) {
      resolutionChoice.value = 'device'
    } else {
      resolutionChoice.value = resolutionOptions.value.some((o) => o.value === form.resolution)
        ? form.resolution
        : 'custom'
    }
  } catch (e) {
    message.error(translateError(e))
  }
})

async function save() {
  saving.value = true
  try {
    const patch = {}
    if (props.layer === 'default') {
      Object.assign(patch, form)
    } else {
      for (const key of trackedKeys) {
        if (form[key] !== original.value[key]) patch[key] = form[key]
      }
    }
    await saveLayer(props.layer, patch, props.packageName)
    message.success(t('saved'))
    emit('close')
  } catch (e) {
    message.error(translateError(e))
  } finally {
    saving.value = false
  }
}

async function clear() {
  try {
    await clearLayer(props.layer, props.packageName)
    message.success(t('clearDone'))
    emit('close')
  } catch (e) {
    message.error(translateError(e))
  }
}
</script>

<template>
  <n-modal
    :show="true"
    preset="card"
    :title="title"
    style="width:600px;max-width:94vw"
    :mask-closable="false"
    @update:show="(v) => { if (!v) emit('close') }"
  >
    <div class="dialog-body">
      <div v-if="layer !== 'default'" class="legend">
        <span class="dot default"></span>{{ t('legendDefault') }}
        <span class="dot device"></span>{{ t('legendDevice') }}
        <span class="dot app"></span>{{ t('legendApp') }}
        <span class="legend-hint">{{ t('legendHint') }}</span>
      </div>

      <div v-for="group in groups" :key="group.id" class="config-group">
        <div class="config-section-head" @click="collapsed[group.id] = !collapsed[group.id]">
          <span class="collapse-arrow">{{ collapsed[group.id] ? '▶' : '▼' }}</span>
          <span class="config-section-title">{{ t(group.labelKey) }}</span>
        </div>
        <div v-if="!collapsed[group.id]" class="config-group-body">
          <div v-if="group.hintKey" class="section-hint">{{ t(group.hintKey) }}</div>

          <template v-for="field in group.fields" :key="field.key">
            <!-- 分辨率 / DPI / 自适应 特殊块 -->
            <template v-if="field.key === 'special_resolution'">
              <div class="config-row">
                <div class="config-label">
                  {{ t('resolution') }}
                  <template v-if="layer !== 'default'">
                    <span v-for="source in resolutionSources" :key="source.layer" class="source-badge" :style="{ color: source.color }">● {{ source.text }}</span>
                  </template>
                </div>
                <div class="config-control">
                  <n-select :value="resolutionChoice" :options="resolutionOptions" size="small" class="control-select" @update:value="onResolutionChange" />
                  <div v-if="isCustomResolution" class="custom-resolution">
                    <n-input-number v-model:value="width" :min="1" :max="4096" size="tiny" :placeholder="t('width')" class="size-input" />
                    <span>×</span>
                    <n-input-number v-model:value="height" :min="1" :max="4096" size="tiny" :placeholder="t('height')" class="size-input" />
                    <span class="unit">{{ t('pixels') }}</span>
                  </div>
                  <span class="row-hint">{{ t('resolutionHint') }}</span>
                  <div class="flex-switch-row">
                    <span>{{ t('flexResolution') }}</span>
                    <n-switch :value="!!form.flex" size="small" @update:value="onFlexChange" />
                  </div>
                  <span class="row-hint">{{ t('flexResolutionHint') }}</span>
                </div>
              </div>
              <div class="config-row">
                <div class="config-label">
                  {{ t('ppi') }}
                  <span v-if="layer !== 'default'" class="source-badge" :style="{ color: sourceColor('dpi') }">● {{ sourceText('dpi') }}</span>
                </div>
                <div class="config-control">
                  <n-input-number v-model:value="form.dpi" :min="0" :max="640" :step="10" size="small" class="control-select" placeholder="0" />
                  <span class="row-hint">{{ t('ppiHint', { ppi: localPpi }) }}</span>
                </div>
              </div>
            </template>

            <div v-else class="config-row">
              <div class="config-label">
                {{ t(field.labelKey) }}
                <span v-if="layer !== 'default'" class="source-badge" :style="{ color: sourceColor(field.key) }">● {{ sourceText(field.key) }}</span>
              </div>
              <div class="config-control">
                <n-select v-if="field.type === 'select'" v-model:value="form[field.key]" :options="field.options" size="small" class="control-select" />
                <n-slider v-else-if="field.type === 'slider'" v-model:value="form[field.key]" :min="2" :max="100" :step="1" class="control-slider" />
                <n-input-number v-else-if="field.type === 'number'" v-model:value="form[field.key]" :min="0" :max="600000" :step="500" size="small" class="control-select" />
                <n-switch v-else v-model:value="form[field.key]" class="switch-control" />
                <span v-if="field.hintKey" class="row-hint">{{ t(field.hintKey) }}</span>
              </div>
            </div>
          </template>
        </div>
      </div>

      <div class="note-box">{{ t('qualityNote') }}</div>
    </div>

    <template #footer>
      <div class="dialog-footer">
        <n-button v-if="layer !== 'default'" quaternary type="error" @click="clear">{{ t('clearLayer') }}</n-button>
        <div class="footer-spacer"></div>
        <n-button @click="emit('close')">{{ t('cancel') }}</n-button>
        <n-button type="primary" :loading="saving" @click="save">{{ t('save') }}</n-button>
      </div>
    </template>
  </n-modal>
</template>

<style scoped>
.dialog-body { max-height: 62vh; overflow-y: auto; padding-right: 6px; }
.legend { font-size: 11px; color: var(--muted); margin-bottom: 10px; display: flex; align-items: center; gap: 6px; }
.legend .dot { width: 8px; height: 8px; border-radius: 50%; display: inline-block; flex: none; }
.dot.default { background: #9ca3af; }
.dot.device { background: #f59e0b; }
.dot.app { background: #6366f1; }
.legend-hint { color: var(--faint); }

.config-section-title {
  margin-top: 10px; padding-bottom: 6px;
  border-bottom: 1px solid var(--border-soft);
  font-size: 12px; font-weight: 700; color: var(--text-strong);
}
.config-row {
  display: grid; grid-template-columns: 132px minmax(0, 1fr);
  align-items: center; gap: 12px; padding: 8px 0;
  border-bottom: 1px solid var(--border-soft);
}
.config-label { font-size: 13px; color: var(--text); white-space: nowrap; min-width: 0; display: flex; align-items: center; gap: 6px; }
.source-badge { font-size: 10px; white-space: nowrap; }
.config-control { min-width: 0; display: flex; flex-direction: column; align-items: stretch; gap: 4px; }
.control-select { width: 100%; max-width: 280px; }
.control-slider { width: 100%; max-width: 280px; }
.switch-control { align-self: flex-start; }
.custom-resolution { display: flex; align-items: center; gap: 6px; }
.size-input { width: 108px; }
.unit { font-size: 11px; color: var(--faint); }
.row-hint { font-size: 11px; color: var(--faint); line-height: 1.5; }
.note-box {
  margin-top: 12px; padding: 10px 12px; border-radius: 8px;
  background: var(--note); font-size: 11px; color: var(--muted); line-height: 1.6;
}
.dialog-footer { display: flex; align-items: center; gap: 10px; }
.footer-spacer { flex: 1; }
</style>
