<script setup>
import { computed, onMounted, onUnmounted, reactive } from 'vue'
import { useMessage } from 'naive-ui'
import { t, translateError, appLabel } from '../i18n'
import {
  state, filteredStarred, filteredOthers, loadApps, startCast,
  toggleStar, clearLayer, isAppCasting, appCastSessions, focusSession,
  pickApkFiles, installFromLocal, exportAndInstall,
  pickSaveDir, exportApkToLocal,
} from '../store'
import AppTile from './AppTile.vue'

const message = useMessage()
const menu = reactive({ visible: false, x: 0, y: 0, app: null })
const duplicate = reactive({ visible: false, app: null })

// 安装对话框：mode = 'local'（本机 APK）| 'transfer'（从当前设备提取）
const installDialog = reactive({
  visible: false,
  mode: 'local',
  paths: [],
  app: null,
  targets: [],
  busy: false,
  result: null, // { ok, fail, details: [{ serial, success, message }] }
})
const installFlags = reactive({
  replaceExisting: true,
  allowDowngrade: false,
  grantPermissions: false,
  allowTest: false,
})
const onlineDevices = computed(() => state.devices.filter((d) => d.state === 'device'))

function openMenu(event, app) {
  menu.app = app
  menu.x = Math.min(event.clientX, window.innerWidth - 210)
  menu.y = Math.min(event.clientY, window.innerHeight - 150)
  menu.visible = true
}

function closeMenu() {
  menu.visible = false
}

function launchApp(app) {
  if (isAppCasting(app)) {
    duplicate.app = app
    duplicate.visible = true
    return
  }
  startCast({ mode: 'extended', app: app.package })
}

async function openOriginal() {
  const sessions = appCastSessions(duplicate.app)
  if (sessions.length) await focusSession(sessions[0].pid)
  duplicate.visible = false
}

function openNewCast() {
  if (!duplicate.app) return
  startCast({ mode: 'extended', app: duplicate.app.package })
  duplicate.visible = false
}

function isStarred(app) {
  return !!state.config.starred?.[state.selectedSerial]?.includes(app?.package)
}

function openConfig(layer, packageName = null, label = '') {
  state.configDialog = { layer, packageName, label }
  closeMenu()
}

async function clearAppConfig() {
  if (!menu.app) return
  try {
    await clearLayer('app', menu.app.package)
    message.success(t('toastClearedApp'))
  } catch (e) {
    message.error(translateError(e))
  }
  closeMenu()
}

async function starCurrent() {
  if (!menu.app) return
  await toggleStar(menu.app.package)
  closeMenu()
}

// 入口 1：工具栏「安装 APK」——选本机文件
async function openLocalInstall() {
  const paths = await pickApkFiles()
  if (!paths.length) return
  installDialog.mode = 'local'
  installDialog.paths = paths
  installDialog.app = null
  installDialog.targets = [state.selectedSerial]
  installDialog.result = null
  installDialog.visible = true
}

// 入口 2：右键菜单「安装到其他设备」——从当前设备提取
function openTransferInstall() {
  if (!menu.app) return
  installDialog.mode = 'transfer'
  installDialog.paths = []
  installDialog.app = menu.app
  // 目标设备默认不勾选，由用户自行选择
  installDialog.targets = []
  installDialog.result = null
  installDialog.visible = true
  closeMenu()
}

function toggleTarget(serial) {
  const idx = installDialog.targets.indexOf(serial)
  if (idx >= 0) installDialog.targets.splice(idx, 1)
  else installDialog.targets.push(serial)
}

// 右键菜单「导出 APK 到本地」
async function exportApk() {
  if (!menu.app) return
  const dir = await pickSaveDir()
  closeMenu()
  if (!dir) return
  try {
    const files = await exportApkToLocal(
      state.selectedSerial,
      menu.app.package,
      dir,
    )
    message.success(t('toastExported', { n: files.length, dir }))
  } catch (e) {
    message.error(translateError(e))
  }
}

async function confirmInstall() {
  if (!installDialog.targets.length || installDialog.busy) return
  installDialog.busy = true
  installDialog.result = null
  try {
    const flags = { ...installFlags }
    if (installDialog.mode === 'local') {
      const serial = installDialog.targets[0]
      try {
        const text = await installFromLocal(serial, installDialog.paths, flags)
        installDialog.result = {
          ok: 1,
          fail: 0,
          details: [{ serial, success: true, message: text || t('toastInstalled') }],
        }
      } catch (e) {
        installDialog.result = {
          ok: 0,
          fail: 1,
          details: [{ serial, success: false, message: translateError(e) }],
        }
      }
    } else {
      const results = await exportAndInstall(
        state.selectedSerial,
        installDialog.app.package,
        installDialog.targets,
        flags,
      )
      const ok = results.filter((r) => r.success).length
      const fail = results.length - ok
      installDialog.result = { ok, fail, details: results }
      loadApps(true)
    }
  } catch (e) {
    installDialog.result = {
      ok: 0,
      fail: installDialog.targets.length,
      details: installDialog.targets.map((serial) => ({
        serial,
        success: false,
        message: translateError(e),
      })),
    }
  } finally {
    installDialog.busy = false
  }
  // 不自动关闭弹框，结果直接显示在弹框内，由用户手动关闭
}

onMounted(() => window.addEventListener('click', closeMenu))
onUnmounted(() => window.removeEventListener('click', closeMenu))
</script>

<template>
  <div class="page" @click="closeMenu">
    <div class="toolbar-card">
      <div class="search-wrap">
        <n-input v-model:value="state.search" :placeholder="t('searchPlaceholder')" clearable />
      </div>
      <span class="apps-count">
        {{ filteredStarred.length + filteredOthers.length }}
        <span v-if="state.appListUpdating" class="updating-dot" :title="t('updating')"></span>
      </span>
      <n-button size="small" secondary :loading="state.loadingApps" @click="loadApps(true)">⟳ {{ t('refreshApps') }}</n-button>
      <n-button size="small" secondary @click="openLocalInstall">📲 {{ t('installApk') }}</n-button>
      <button class="primary-action" :disabled="state.starting" @click="startCast({ mode: 'mirror', app: null })">
        <span>▣</span>{{ t('mirrorScreen') }}
      </button>
    </div>

    <div v-if="state.loadingApps && !state.apps.length" class="app-grid">
      <div v-for="n in 12" :key="n" class="app-tile skeleton">
        <div class="app-icon skeleton-icon"></div>
        <div class="skeleton-line"></div>
      </div>
    </div>

    <template v-else>
      <section v-if="filteredStarred.length" class="apps-section">
        <div class="section-head">
          <span class="section-bar"></span>
          <span class="section-title">★ {{ t('frequent') }}</span>
          <span class="section-count">{{ filteredStarred.length }}</span>
          <span class="section-line"></span>
        </div>
        <div class="app-grid">
          <AppTile
            v-for="app in filteredStarred"
            :key="app.package"
            :app="app"
            :starred="true"
            :cast-count="appCastSessions(app).length"
            @launch="launchApp"
            @context="openMenu"
          />
        </div>
      </section>

      <section class="apps-section">
        <div class="section-head">
          <span class="section-bar"></span>
          <span class="section-title">{{ t('allApps') }}</span>
          <span class="section-count">{{ filteredOthers.length }}</span>
          <span class="section-line"></span>
        </div>
        <div v-if="filteredOthers.length" class="app-grid">
          <AppTile
            v-for="app in filteredOthers"
            :key="app.package"
            :app="app"
            :starred="false"
            :cast-count="appCastSessions(app).length"
            @launch="launchApp"
            @context="openMenu"
          />
        </div>
        <div v-else class="empty-state compact">
          {{ state.apps.length ? t('noMatch') : t('noApps') }}
        </div>
      </section>
    </template>

    <div class="advanced-panel">
      <n-collapse>
        <n-collapse-item name="advanced">
          <template #header>
            <div class="advanced-title">{{ t('advancedTitle') }}</div>
          </template>
          <div class="advanced-content">
            <div class="config-note">{{ t('configNote') }}</div>
            <div class="advanced-actions">
              <n-button size="small" secondary @click="startCast({ mode: 'extended', app: null })">{{ t('startEmpty') }}</n-button>
              <n-button size="small" secondary @click="openConfig('device')">{{ t('deviceConfig') }}</n-button>
              <n-button size="small" secondary @click="openConfig('default')">{{ t('defaultConfig') }}</n-button>
            </div>
          </div>
        </n-collapse-item>
      </n-collapse>
    </div>

    <div v-if="state.error" class="error-text">{{ state.error }}</div>

    <n-modal
      v-model:show="duplicate.visible"
      preset="card"
      :title="t('duplicateCastTitle')"
      style="width: 460px; max-width: 92vw"
      :mask-closable="false"
      @update:show="(v) => { if (!v) duplicate.visible = false }"
    >
      <p class="duplicate-message">
        {{ t('duplicateCastMessage', { name: appLabel(duplicate.app?.label), n: appCastSessions(duplicate.app).length }) }}
      </p>
      <template #footer>
        <div class="duplicate-footer">
          <n-button @click="openOriginal">{{ t('openOriginal') }}</n-button>
          <div class="footer-spacer"></div>
          <n-button @click="duplicate.visible = false">{{ t('cancel') }}</n-button>
          <n-button type="primary" @click="openNewCast">{{ t('openNewCast') }}</n-button>
        </div>
      </template>
    </n-modal>

    <n-modal
      v-model:show="installDialog.visible"
      preset="card"
      :title="installDialog.mode === 'local' ? t('installApk') : t('menuInstallToOther')"
      style="width: 480px; max-width: 92vw"
      :mask-closable="!installDialog.busy"
    >
      <div class="install-info">
        <template v-if="installDialog.mode === 'local'">
          <p>{{ t('installLocalHint') }}</p>
          <ul>
            <li v-for="path in installDialog.paths" :key="path">{{ path }}</li>
          </ul>
        </template>
        <p v-else>{{ t('installTransferHint', { name: appLabel(installDialog.app?.label), pkg: installDialog.app?.package, from: state.selectedSerial }) }}</p>
        <div class="install-warning">{{ t('installConfirmHint') }}</div>
      </div>

      <div class="install-section">
        <div class="install-section-title">{{ t('installTargets') }}</div>
        <template v-if="installDialog.mode === 'local'">
          <n-select
            v-model:value="installDialog.targets"
            multiple
            :options="onlineDevices.map((d) => ({ label: `${d.name} · ${d.serial}`, value: d.serial }))"
            :placeholder="t('installSelectTargets')"
          />
          <p class="install-note">{{ t('installLocalNote') }}</p>
        </template>
        <div v-else class="target-list">
          <label v-for="d in onlineDevices.filter((x) => x.serial !== state.selectedSerial)" :key="d.serial" class="target-item">
            <input type="checkbox" :checked="installDialog.targets.includes(d.serial)" @change="toggleTarget(d.serial)" />
            <span>{{ d.name }} · {{ d.serial }}</span>
          </label>
          <div v-if="onlineDevices.filter((x) => x.serial !== state.selectedSerial).length === 0" class="install-note">{{ t('installNoOther') }}</div>
        </div>
      </div>

      <div class="install-section">
        <div class="install-section-title">{{ t('installOptions') }}</div>
        <div class="flag-list">
          <label><input type="checkbox" v-model="installFlags.replaceExisting" /> {{ t('flagReplace') }} (-r)</label>
          <label><input type="checkbox" v-model="installFlags.allowDowngrade" /> {{ t('flagDowngrade') }} (-d)</label>
          <label><input type="checkbox" v-model="installFlags.grantPermissions" /> {{ t('flagGrant') }} (-g)</label>
          <label><input type="checkbox" v-model="installFlags.allowTest" /> {{ t('flagTest') }} (-t)</label>
        </div>
      </div>

      <div v-if="installDialog.busy && !installDialog.result" class="install-progress">
        <span class="install-spinner"></span>
        {{ t('installInProgress') }}
      </div>

      <div v-if="installDialog.result" class="install-result">
        <div class="install-result-summary" :class="installDialog.result.fail ? 'has-fail' : 'all-ok'">
          {{ t('installResultSummary', { ok: installDialog.result.ok, fail: installDialog.result.fail }) }}
        </div>
        <div class="install-result-list">
          <div
            v-for="(item, i) in installDialog.result.details"
            :key="i"
            class="install-result-row"
            :class="item.success ? 'row-ok' : 'row-fail'"
          >
            <span class="result-icon">{{ item.success ? '✓' : '✗' }}</span>
            <span class="result-serial">{{ item.serial }}</span>
            <span class="result-msg">{{ item.message }}</span>
          </div>
        </div>
      </div>

      <template #footer>
        <div class="duplicate-footer">
          <n-button :disabled="installDialog.busy" @click="installDialog.visible = false">
            {{ installDialog.result ? t('close') : t('cancel') }}
          </n-button>
          <div class="footer-spacer"></div>
          <n-button
            v-if="!installDialog.result"
            type="primary"
            :loading="installDialog.busy"
            :disabled="!installDialog.targets.length"
            @click="confirmInstall"
          >
            {{ t('installConfirm') }}
          </n-button>
        </div>
      </template>
    </n-modal>

    <div v-if="menu.visible" class="context-menu" :style="{ left: menu.x + 'px', top: menu.y + 'px' }" @click.stop>
      <button @click="starCurrent"><span>★</span>{{ isStarred(menu.app) ? t('menuUnstar') : t('menuStar') }}</button>
      <button @click="openConfig('app', menu.app?.package, menu.app?.label)"><span>⚙</span>{{ t('menuAppConfig') }}</button>
      <button @click="clearAppConfig"><span>↺</span>{{ t('menuClearApp') }}</button>
      <button @click="openTransferInstall"><span>📲</span>{{ t('menuInstallToOther') }}</button>
      <button @click="exportApk"><span>💾</span>{{ t('menuExportApk') }}</button>
    </div>
  </div>
</template>
