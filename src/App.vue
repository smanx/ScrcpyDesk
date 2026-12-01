<script setup>
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useMessage, darkTheme } from 'naive-ui'
import {
  state, currentDevice, init, refreshSessions, saveSettings, saveUiPrefs,
  copyCommand, stopCast, setNotifier, toggleLanguage, toggleTheme,
} from './store'
import { localeState, t, translateError } from './i18n'
import { themeState } from './theme'
import DeviceView from './components/DeviceView.vue'
import AppView from './components/AppView.vue'
import ConfigDialog from './components/ConfigDialog.vue'

const message = useMessage()
setNotifier(({ type, text }) => {
  if (message[type] && type !== 'info') message[type](text)
  else message.info(text)
})

const scrcpyVersion = computed(() =>
  state.binaryInfo.scrcpy_version?.split(' ')[1] || t('notDetected'),
)

const themeOverrides = {
  common: {
    primaryColor: '#6366f1',
    primaryColorHover: '#818cf8',
    primaryColorPressed: '#4f46e5',
    borderRadius: '8px',
    fontFamily: 'system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif',
  },
}

const languageOptions = computed(() => [
  { label: t('auto'), value: 'auto' },
  { label: t('english'), value: 'en' },
  { label: t('chinese'), value: 'zh' },
])
const themeOptions = computed(() => [
  { label: t('auto'), value: 'auto' },
  { label: t('light'), value: 'light' },
  { label: t('dark'), value: 'dark' },
])

const settingsOpen = ref(false)
const customAdb = ref('')
const customScrcpy = ref('')
const languagePref = ref('auto')
const themePref = ref('auto')

function openSettings() {
  customAdb.value = state.config.adb_path || ''
  customScrcpy.value = state.config.scrcpy_path || ''
  languagePref.value = state.config.language || 'auto'
  themePref.value = state.config.theme || 'auto'
  settingsOpen.value = true
}

async function doSaveSettings() {
  try {
    await saveSettings(customAdb.value.trim(), customScrcpy.value.trim())
    await saveUiPrefs(languagePref.value, themePref.value)
    settingsOpen.value = false
    message.success(t('settingsSaved'))
  } catch (e) {
    message.error(translateError(e))
  }
}

function sessionLabel(session) {
  if (session.mode === 'mirror') return t('sessionMirror')
  return session.app ? t('sessionExtendedApp', { name: session.app }) : t('sessionExtended')
}

async function quickToggleLanguage() {
  const language = toggleLanguage()
  try {
    await saveUiPrefs(language, themeState.preference)
  } catch (_) { /* 静默 */ }
}

async function quickToggleTheme() {
  const theme = toggleTheme()
  try {
    await saveUiPrefs(localeState.language, theme)
  } catch (_) { /* 静默 */ }
}

let timer = null
onMounted(() => {
  init()
  timer = setInterval(refreshSessions, 2500)
})
onUnmounted(() => { if (timer) clearInterval(timer) })
</script>

<template>
  <n-config-provider :theme="themeState.current === 'dark' ? darkTheme : null" :theme-overrides="themeOverrides">
    <n-layout class="shell">
      <n-layout-header class="header">
        <div class="brand">
          <button v-if="state.view === 'apps'" class="back-button" @click="state.view = 'device'">←</button>
          <span class="brand-icon">▣</span>
          <strong>ScrcpyDesk</strong>
          <span v-if="state.view === 'apps' && currentDevice" class="brand-sub">/ {{ currentDevice.name }}</span>
        </div>
        <n-space align="center" :size="10">
          <n-button size="small" quaternary :title="t('languageLabel')" @click="quickToggleLanguage">
            {{ localeState.current === 'en' ? 'EN' : '中' }}
          </n-button>
          <n-button size="small" quaternary :title="t('themeLabel')" @click="quickToggleTheme">
            {{ themeState.current === 'dark' ? '☀' : '☾' }}
          </n-button>
          <n-button size="small" quaternary @click="openSettings">{{ t('settings') }}</n-button>
        </n-space>
      </n-layout-header>

      <n-layout-content class="content" :native-scrollbar="false">
        <DeviceView v-if="state.view === 'device'" />
        <AppView v-else />

        <section v-if="state.sessions.length" class="block sessions-block">
          <div class="block-title">{{ t('activeSessions') }}</div>
          <div v-for="s in state.sessions" :key="s.id" class="session-card">
            <div class="session-info">
              <span class="dot"></span>
              <strong>{{ sessionLabel(s) }}</strong>
              <span class="session-sub">{{ s.serial }}</span>
            </div>
            <n-space :size="8">
              <n-button size="tiny" secondary @click="copyCommand(s.command)">{{ t('copyCommand') }}</n-button>
              <n-button size="tiny" tertiary type="error" @click="stopCast(s.id)">{{ t('stopSession') }}</n-button>
            </n-space>
          </div>
        </section>

        <div class="footer">{{ t('footer') }}</div>
      </n-layout-content>
    </n-layout>

    <ConfigDialog
      v-if="state.configDialog"
      :layer="state.configDialog.layer"
      :package-name="state.configDialog.packageName"
      :label="state.configDialog.label"
      @close="state.configDialog = null"
    />

    <n-drawer v-model:show="settingsOpen" :width="440" placement="right">
      <n-drawer-content :title="t('settings')" closable>
        <div class="settings-block">
          <div class="settings-title">{{ t('languageLabel') }}</div>
          <n-radio-group v-model:value="languagePref" size="small">
            <n-radio-button v-for="opt in languageOptions" :key="opt.value" :value="opt.value">{{ opt.label }}</n-radio-button>
          </n-radio-group>
          <div class="settings-title spaced">{{ t('themeLabel') }}</div>
          <n-radio-group v-model:value="themePref" size="small">
            <n-radio-button v-for="opt in themeOptions" :key="opt.value" :value="opt.value">{{ opt.label }}</n-radio-button>
          </n-radio-group>

          <div class="settings-title spaced">{{ t('binaryLabel') }}</div>
          <div class="hint small">{{ t('binaryHint') }}</div>
          <label class="settings-label">{{ t('adbPath') }}</label>
          <n-input v-model:value="customAdb" :placeholder="t('pathPlaceholder')" />
          <label class="settings-label">{{ t('scrcpyPath') }}</label>
          <n-input v-model:value="customScrcpy" :placeholder="t('pathPlaceholder')" />
          <div class="version-box">
            <div>adb：{{ state.binaryInfo.adb_version || t('notDetected') }}</div>
            <div>scrcpy：{{ scrcpyVersion }}</div>
          </div>
        </div>
        <template #footer>
          <n-button type="primary" block :loading="state.starting" @click="doSaveSettings">{{ t('saveSettings') }}</n-button>
        </template>
      </n-drawer-content>
    </n-drawer>
  </n-config-provider>
</template>
