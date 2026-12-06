<script setup>
import { onMounted, reactive, ref } from 'vue'
import { useMessage } from 'naive-ui'
import { t, translateError } from '../i18n'
import { state, saveAiConfig } from '../store'

const emit = defineEmits(['close'])
const message = useMessage()
const saving = ref(false)

const form = reactive({
  version: 1,
  api: { protocol: 'openai', base_url: '', api_key: '', model: '', temperature: 0.2, timeout_sec: 120 },
  control: { step_interval_ms: 300, max_steps: 40, fail_fast: false, screenshot_fps: 1 },
  schedule: { enabled: false, kind: 'daily', time: '09:00', interval_min: 60, instruction: '', device: '', targetsText: '' }, // 兼容旧配置字段
  history: { keep_records: 50, summaries_to_inject: 3 },
})

const protocolOptions = [
  { label: 'OpenAI compatible', value: 'openai' },
  { label: 'Anthropic compatible', value: 'anthropic' },
  { label: 'Google Gemini compatible', value: 'gemini' },
]
onMounted(() => {
  const c = state.aiConfig || {}
  Object.assign(form.api, c.api || {})
  Object.assign(form.control, c.control || {})
  Object.assign(form.history, c.history || {})
  form.version = c.version || 2
})

async function save() {
  saving.value = true
  try {
    const cfg = {
      version: form.version,
      api: { ...form.api },
      control: { ...form.control },
      history: { ...form.history },
      schedule: state.aiConfig?.schedule || { enabled: false, kind: 'daily', time: '09:00', interval_min: 60 },
      tasks: state.aiConfig?.tasks || [],
      records: state.aiConfig?.records || [],
    }
    await saveAiConfig(cfg)
    message.success(t('aiSettingsSaved'))
    emit('close')
  } catch (e) {
    message.error(translateError(e))
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <n-modal
    :show="true"
    preset="card"
    :title="t('aiSettings')"
    style="width: 560px; max-width: 94vw"
    :mask-closable="!saving"
    @update:show="(v) => { if (!v) emit('close') }"
  >
    <div class="ai-config-body">
      <div class="ai-config-section">
        <div class="ai-config-title">{{ t('aiProtocol') }}</div>
        <n-select v-model:value="form.api.protocol" :options="protocolOptions" size="small" />
        <div class="ai-config-row">
          <label>{{ t('aiBaseUrl') }}</label>
          <n-input v-model:value="form.api.base_url" size="small" placeholder="http://n1:3425/v1" />
        </div>
        <div class="ai-config-row">
          <label>{{ t('aiApiKey') }}</label>
          <n-input v-model:value="form.api.api_key" size="small" type="password" show-password-on="click" />
        </div>
        <div class="ai-config-row">
          <label>{{ t('aiModel') }}</label>
          <n-input v-model:value="form.api.model" size="small" placeholder="gpt-4o-mini / claude-... / gemini-..." />
        </div>
        <div class="ai-config-grid">
          <div>
            <label>{{ t('aiTemperature') }}</label>
            <n-input-number v-model:value="form.api.temperature" size="small" :min="0" :max="2" :step="0.1" />
          </div>
          <div>
            <label>{{ t('aiTimeout') }}</label>
            <n-input-number v-model:value="form.api.timeout_sec" size="small" :min="10" :max="600" />
          </div>
        </div>
      </div>

      <div class="ai-config-section">
        <div class="ai-config-title">{{ t('aiTaskConfig') }}</div>
        <div class="ai-config-grid">
          <div>
            <label>{{ t('aiMaxSteps') }}</label>
            <n-input-number v-model:value="form.control.max_steps" size="small" :min="1" :max="200" />
          </div>
          <div>
            <label>{{ t('aiStepInterval') }}</label>
            <n-input-number v-model:value="form.control.step_interval_ms" size="small" :min="0" :max="5000" :step="100" />
          </div>
          <div>
            <label>{{ t('aiScreenshotFps') }}</label>
            <n-input-number v-model:value="form.control.screenshot_fps" size="small" :min="0" :max="10" />
          </div>
          <div>
            <label>{{ t('aiHistoryKeep') }}</label>
            <n-input-number v-model:value="form.history.keep_records" size="small" :min="1" :max="500" />
          </div>
          <div>
            <label>{{ t('aiSummariesInject') }}</label>
            <n-input-number v-model:value="form.history.summaries_to_inject" size="small" :min="0" :max="20" />
          </div>
        </div>
        <div class="ai-config-switch">
          <span>{{ t('aiFailFast') }}</span>
          <n-switch v-model:value="form.control.fail_fast" size="small" />
        </div>
      </div>

    </div>

    <template #footer>
      <div class="dialog-footer">
        <div class="footer-spacer"></div>
        <n-button @click="emit('close')">{{ t('cancel') }}</n-button>
        <n-button type="primary" :loading="saving" @click="save">{{ t('aiSaveSettings') }}</n-button>
      </div>
    </template>
  </n-modal>
</template>

<style scoped>
.ai-config-body { max-height: 64vh; overflow-y: auto; padding-right: 6px; }
.ai-config-section { margin-bottom: 18px; }
.ai-config-title { font-size: 12px; font-weight: 700; color: var(--text-strong); margin-bottom: 10px; }
.ai-config-row { margin-top: 9px; }
.ai-config-row label, .ai-config-grid label { display: block; font-size: 11px; color: var(--faint); margin-bottom: 4px; }
.ai-config-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-top: 9px; }
.ai-config-switch { display: flex; align-items: center; justify-content: space-between; font-size: 12px; margin: 10px 0; }
</style>
