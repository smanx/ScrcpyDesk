<script setup>
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useMessage, darkTheme } from 'naive-ui'
import {
  state, currentDevice, init, refreshSessions, refreshDevices, saveSettings, saveUiPrefs,
  copyCommand, stopCast, setNotifier, toggleLanguage, toggleTheme, getAppVersion,
  checkAppUpdate, downloadAndInstallUpdate, openExternalUrl,
} from './store'
import { localeState, t, translateError, setLanguagePreference } from './i18n'
import { themeState, setThemePreference } from './theme'
import DeviceView from './components/DeviceView.vue'
import AppView from './components/AppView.vue'
import AiTaskView from './components/AiTaskView.vue'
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
    primaryColor: '#6d5efc',
    primaryColorHover: '#8b7cf8',
    primaryColorPressed: '#4f46e5',
    borderRadius: '10px',
    fontFamily: 'Inter, system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif',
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
const appVersion = ref('')
const GITHUB_URL = 'https://github.com/smanx/ScrcpyDesk'
async function openGithub() {
  try { await openExternalUrl(GITHUB_URL) }
  catch (e) { message.error(translateError(e)) }
}
const isWindows = computed(() => navigator.userAgent.includes('Windows'))
// 更新检查（仅 Windows，用户手动点击触发）
const updateInfo = ref(null)
const checkingUpdate = ref(false)
const updating = ref(false)
const updateError = ref('')

async function doCheckUpdate() {
  checkingUpdate.value = true
  updateError.value = ''
  updateInfo.value = null
  try {
    const info = await checkAppUpdate()
    updateInfo.value = info
    if (info.error) updateError.value = info.error
  } catch (e) {
    updateError.value = translateError(e)
  } finally {
    checkingUpdate.value = false
  }
}

async function doInstallUpdate() {
  if (!updateInfo.value?.downloadUrl || updating.value) return
  updating.value = true
  updateError.value = ''
  try {
    await downloadAndInstallUpdate(updateInfo.value.downloadUrl, updateInfo.value.assetName)
    message.success(t('updateInstallerOpened'))
  } catch (e) {
    updateError.value = translateError(e)
  } finally {
    updating.value = false
  }
}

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

// 设置里的语言/主题切换立即生效并持久化（无需点保存、不关闭抽屉）
async function onLanguageChange(value) {
  setLanguagePreference(value)
  try { await saveUiPrefs(value, themeState.preference) } catch (_) { /* 静默 */ }
}
async function onThemeChange(value) {
  setThemePreference(value)
  try { await saveUiPrefs(localeState.language, value) } catch (_) { /* 静默 */ }
}

function sessionLabel(session) {
  if (session.mode === 'mirror') return t('sessionMirror')
  return session.app ? t('sessionExtendedApp', { name: session.app }) : t('sessionExtended')
}

const errorReasonKeys = {
  virtual_display: 'reasonVirtualDisplay',
  audio: 'reasonAudio',
  startup: 'reasonStartup',
  spawn: 'reasonSpawn',
  validation: 'reasonValidation',
  generic: 'reasonGeneric',
}
const errorReason = computed(() => t(errorReasonKeys[state.errorDialog?.kind] || 'reasonGeneric'))

async function copyErrorDetail() {
  try {
    await navigator.clipboard.writeText(state.errorDialog?.detail || '')
    message.success(t('copyDetail'))
  } catch (_) { /* 静默 */ }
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

// 从设备详情页（或 AI 页）返回设备主页时，刷新一次设备列表，
// 让停留详情页期间掉线/新上线的设备状态及时反映在主页。
function goBackToDevices() {
  state.view = 'device'
  refreshDevices()
}

let timer = null
onMounted(() => {
  init()
  getAppVersion().then((v) => { appVersion.value = v })
  timer = setInterval(refreshSessions, 2500)
})
onUnmounted(() => { if (timer) clearInterval(timer) })
</script>

<template>
  <n-config-provider :theme="themeState.current === 'dark' ? darkTheme : null" :theme-overrides="themeOverrides">
    <n-layout class="shell">
      <n-layout-header class="header">
        <div class="brand">
          <button v-if="state.view !== 'device'" class="back-button" @click="goBackToDevices">←</button>
          <div class="brand-mark">S</div>
          <span class="brand-name">ScrcpyDesk</span>
          <template v-if="state.view === 'apps' && currentDevice">
            <span class="brand-divider"></span>
            <span class="brand-sub">{{ currentDevice.name }}</span>
          </template>
        </div>
        <div class="header-tools">
          <button class="tool-button" :title="t('languageLabel')" @click="quickToggleLanguage">
            {{ localeState.current === 'en' ? 'EN' : '中' }}
          </button>
          <button class="tool-button" :title="t('themeLabel')" @click="quickToggleTheme">
            {{ themeState.current === 'dark' ? '☀' : '☾' }}
          </button>
          <button class="tool-button" :class="{ active: state.view === 'ai' }" @click="state.view = 'ai'">
            🤖 {{ t('aiTasks') }}
          </button>
          <button class="tool-button primary" @click="openSettings">{{ t('settings') }}</button>
        </div>
      </n-layout-header>

      <n-layout-content class="content" :class="{ 'has-sessions': state.sessions.length }" :native-scrollbar="false">
        <DeviceView v-if="state.view === 'device'" />
        <AppView v-else-if="state.view === 'apps'" />
        <AiTaskView v-else />
        <div class="footer">{{ t('footer') }}</div>
      </n-layout-content>
    </n-layout>

    <div v-if="state.sessions.length" class="session-dock">
      <div class="dock-head"><span class="dot"></span>{{ t('activeSessions') }}</div>
      <div v-for="s in state.sessions" :key="s.id" class="session-card">
        <div class="session-info">
          <strong>{{ sessionLabel(s) }}</strong>
          <span class="session-sub">{{ s.serial }}</span>
        </div>
        <n-space :size="6">
          <n-button size="tiny" secondary @click="copyCommand(s.command)">{{ t('copyCommand') }}</n-button>
          <n-button size="tiny" tertiary type="error" @click="stopCast(s.id)">{{ t('stopSession') }}</n-button>
        </n-space>
      </div>
    </div>

    <ConfigDialog
      v-if="state.configDialog"
      :layer="state.configDialog.layer"
      :package-name="state.configDialog.packageName"
      :label="state.configDialog.label"
      @close="state.configDialog = null"
    />

    <n-modal
      :show="!!state.errorDialog"
      preset="card"
      :title="state.errorDialog?.summary || t('castFailed')"
      style="width: 520px; max-width: 92vw"
      :mask-closable="false"
      @update:show="(v) => { if (!v) state.errorDialog = null }"
    >
      <div class="error-dialog">
        <div class="error-icon">!</div>
        <p class="error-reason">{{ errorReason }}</p>
        <n-collapse v-if="state.errorDialog?.detail">
          <n-collapse-item :title="t('errorDetail')" name="detail">
            <pre class="error-detail">{{ state.errorDialog.detail }}</pre>
          </n-collapse-item>
        </n-collapse>
      </div>
      <template #footer>
        <div class="dialog-footer">
          <n-button v-if="state.errorDialog?.detail" secondary @click="copyErrorDetail">{{ t('copyDetail') }}</n-button>
          <div class="footer-spacer"></div>
          <n-button type="primary" @click="state.errorDialog = null">OK</n-button>
        </div>
      </template>
    </n-modal>

    <n-drawer v-model:show="settingsOpen" :width="440" placement="right">
      <n-drawer-content :title="t('settings')" closable>
        <div class="settings-block">
          <div class="settings-title">{{ t('languageLabel') }}</div>
          <n-radio-group :value="languagePref" size="small" @update:value="(v) => { languagePref = v; onLanguageChange(v) }">
            <n-radio-button v-for="opt in languageOptions" :key="opt.value" :value="opt.value">{{ opt.label }}</n-radio-button>
          </n-radio-group>
          <div class="settings-title spaced">{{ t('themeLabel') }}</div>
          <n-radio-group :value="themePref" size="small" @update:value="(v) => { themePref = v; onThemeChange(v) }">
            <n-radio-button v-for="opt in themeOptions" :key="opt.value" :value="opt.value">{{ opt.label }}</n-radio-button>
          </n-radio-group>

          <div class="settings-title spaced">{{ t('binaryLabel') }}</div>
          <div class="hint small">{{ t('binaryHint') }}</div>
          <label class="settings-label">{{ t('adbPath') }}</label>
          <n-input v-model:value="customAdb" :placeholder="t('pathPlaceholder')" />
          <label class="settings-label">{{ t('scrcpyPath') }}</label>
          <n-input v-model:value="customScrcpy" :placeholder="t('pathPlaceholder')" />
          <div class="version-box">
            <div>{{ t('appVersion') }}：{{ appVersion || t('notDetected') }}</div>
            <div>adb：{{ state.binaryInfo.adb_version || t('notDetected') }}</div>
            <div>scrcpy：{{ scrcpyVersion }}</div>
          </div>

          <div class="github-link" @click="openGithub">
            <span>⭐ {{ t('githubRepo') }}</span>
            <span class="github-link-url">{{ GITHUB_URL }}</span>
          </div>

          <div v-if="isWindows" class="update-box">
            <div class="update-head">
              <span>{{ t('updateTitle') }}</span>
              <n-button size="tiny" secondary :loading="checkingUpdate" @click="doCheckUpdate">
                {{ t('checkUpdate') }}
              </n-button>
            </div>
            <div v-if="updateError" class="update-error">{{ updateError }}</div>
            <template v-if="updateInfo && !updateInfo.error">
              <div v-if="updateInfo.available" class="update-available">
                <div>{{ t('updateFound', { version: updateInfo.latest }) }}</div>
                <div class="update-notes">{{ updateInfo.notes }}</div>
                <n-button size="small" type="primary" :loading="updating" @click="doInstallUpdate">
                  {{ t('updateNow') }}
                </n-button>
              </div>
              <div v-else class="hint small">{{ t('updateLatest') }}</div>
            </template>
          </div>
        </div>
        <template #footer>
          <n-button type="primary" block :loading="state.starting" @click="doSaveSettings">{{ t('saveSettings') }}</n-button>
        </template>
      </n-drawer-content>
    </n-drawer>
  </n-config-provider>
</template>
