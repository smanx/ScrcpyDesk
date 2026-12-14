<script setup>
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import { useMessage } from 'naive-ui'
import { t, translateError, appLabel } from '../i18n'
import {
  state, filteredStarred, filteredOthers, recentApps, loadApps, startCast,
  toggleStar, removeRecentApp, clearRecentApps, clearLayer, isAppCasting,
  appCastSessions, focusSession,
  pickApkFiles, installFromLocal, exportAndInstall, exportAndInstallBatch,
  pickSaveDir, exportApkToLocal,
} from '../store'
import AppTile from './AppTile.vue'

const message = useMessage()
const menu = reactive({ visible: false, x: 0, y: 0, app: null, recent: false })
const duplicate = reactive({ visible: false, app: null })

// 投屏下拉：镜像 / 扩展；投屏启动期间显示 loading
const castOptions = computed(() => [
  { label: t('mirrorCast'), key: 'mirror' },
  { label: t('extendedCast'), key: 'extended' },
])
function onCastSelect(key) {
  if (state.starting) return
  startCast({ mode: key, app: null })
}

// 安装对话框：mode = 'local'（本机 APK）| 'transfer'（从当前设备提取，支持多应用×多设备）
const installDialog = reactive({
  visible: false,
  mode: 'local',
  paths: [],
  app: null,          // local 模式不用
  apps: [],           // transfer 模式：选中的源应用列表 [{ label, package }]
  targets: [],
  busy: false,
  result: null, // { ok, fail, details: [{ serial, package?, success, message }] }
})
// 应用选择器（transfer 模式）：可搜索筛选
const appPickerOpen = ref(false)
const appPickerSearch = ref('')
const appPickerLoading = ref(false)
const installFlags = reactive({
  replaceExisting: true,
  allowDowngrade: false,
  grantPermissions: false,
  allowTest: false,
})
const onlineDevices = computed(() => state.devices.filter((d) => d.state === 'device'))
// 安装结果按应用分组（多对多展示）
const groupedResult = computed(() => {
  const groups = new Map()
  for (const item of installDialog.result?.details || []) {
    const pkg = item.package || ''
    if (!groups.has(pkg)) {
      const app = installDialog.apps.find((a) => a.package === pkg)
      groups.set(pkg, { package: pkg, name: app ? appLabel(app.label) : pkg, items: [] })
    }
    groups.get(pkg).items.push(item)
  }
  return [...groups.values()]
})

function openMenu(event, app) {
  menu.app = app
  menu.recent = false
  menu.x = Math.min(event.clientX, window.innerWidth - 210)
  menu.y = Math.min(event.clientY, window.innerHeight - 150)
  menu.visible = true
}

// 最近区块右键：额外提供「从最近移除」
function openRecentMenu(event, app) {
  menu.app = app
  menu.recent = true
  menu.x = Math.min(event.clientX, window.innerWidth - 210)
  menu.y = Math.min(event.clientY, window.innerHeight - 180)
  menu.visible = true
}

async function onRemoveRecent() {
  if (!menu.app) return
  const pkg = menu.app.package
  closeMenu()
  try { await removeRecentApp(pkg) }
  catch (e) { message.error(translateError(e)) }
}

async function onClearRecent() {
  try { await clearRecentApps() }
  catch (e) { message.error(translateError(e)) }
}

function closeMenu() {
  menu.visible = false
}

// 正在启动的应用包名：用于卡片 loading 动画 + 防重复点击
const launchingPackage = ref(null)

async function launchApp(app) {
  // 防抖：任意一个应用正在启动（含镜像投屏）时忽略后续点击
  if (launchingPackage.value || state.starting) return
  if (isAppCasting(app)) {
    duplicate.app = app
    duplicate.visible = true
    return
  }
  launchingPackage.value = app.package
  try {
    await startCast({ mode: 'extended', app: app.package })
  } finally {
    launchingPackage.value = null
  }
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
  installDialog.apps = []
  installDialog.targets = [state.selectedSerial]
  installDialog.result = null
  installDialog.visible = true
}

// 入口 2：右键菜单「安装到其他设备」——从当前设备提取，默认选中该应用
function openTransferInstall() {
  if (!menu.app) return
  installDialog.mode = 'transfer'
  installDialog.paths = []
  installDialog.apps = [menu.app]
  // 目标设备默认不勾选，由用户自行选择
  installDialog.targets = []
  installDialog.result = null
  installDialog.visible = true
  closeMenu()
}

// 打开应用选择器：加载当前设备应用
async function openAppPicker() {
  appPickerOpen.value = true
  appPickerSearch.value = ''
  appPickerLoading.value = true
  try {
    await loadApps(true)
  } finally {
    appPickerLoading.value = false
  }
}
const filteredInstallApps = computed(() => {
  const q = appPickerSearch.value.trim().toLowerCase()
  if (!q) return state.apps
  return state.apps.filter((a) =>
    (a.label || '').toLowerCase().includes(q) || (a.package || '').toLowerCase().includes(q),
  )
})
function toggleInstallApp(app) {
  const idx = installDialog.apps.findIndex((a) => a.package === app.package)
  if (idx >= 0) installDialog.apps.splice(idx, 1)
  else installDialog.apps.push(app)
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
  if (installDialog.busy) return
  if (!installDialog.targets.length) return
  if (installDialog.mode === 'transfer' && !installDialog.apps.length) return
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
      const packages = installDialog.apps.map((a) => a.package)
      const results = await exportAndInstallBatch(
        state.selectedSerial,
        packages,
        installDialog.targets,
        flags,
      )
      const ok = results.filter((r) => r.success).length
      const fail = results.length - ok
      installDialog.result = { ok, fail, details: results }
      loadApps(true)
    }
  } catch (e) {
    const msg = translateError(e)
    if (installDialog.mode === 'transfer') {
      const details = []
      for (const a of installDialog.apps) {
        for (const serial of installDialog.targets) {
          details.push({ serial, package: a.package, success: false, message: msg })
        }
      }
      installDialog.result = { ok: 0, fail: details.length, details }
    } else {
      installDialog.result = {
        ok: 0,
        fail: installDialog.targets.length,
        details: installDialog.targets.map((serial) => ({
          serial,
          success: false,
          message: msg,
        })),
      }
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
      <n-dropdown trigger="click" :options="castOptions" :disabled="state.starting" @select="onCastSelect">
        <button class="primary-action" :disabled="state.starting">
          <span v-if="state.starting" class="btn-spinner"></span>
          <span v-else>▣</span>{{ state.starting ? t('castingStarting') : t('castScreen') }}
        </button>
      </n-dropdown>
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
            :launching="launchingPackage === app.package"
            @launch="launchApp"
            @context="openMenu"
          />
        </div>
      </section>

      <section v-if="recentApps.length" class="apps-section">
        <div class="section-head">
          <span class="section-bar recent-bar"></span>
          <span class="section-title">🕘 {{ t('recentApps') }}</span>
          <span class="section-count">{{ recentApps.length }}</span>
          <n-button size="tiny" quaternary class="clear-recent" @click="onClearRecent">{{ t('clearRecent') }}</n-button>
          <span class="section-line"></span>
        </div>
        <div class="app-grid">
          <AppTile
            v-for="app in recentApps"
            :key="'recent-' + app.package"
            :app="app"
            :starred="isStarred(app)"
            :cast-count="appCastSessions(app).length"
            :launching="launchingPackage === app.package"
            @launch="launchApp"
            @context="openRecentMenu"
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
            :launching="launchingPackage === app.package"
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
      style="width: 640px; max-width: 94vw"
      :mask-closable="!installDialog.busy"
    >
      <div class="install-info">
        <template v-if="installDialog.mode === 'local'">
          <p>{{ t('installLocalHint') }}</p>
          <ul>
            <li v-for="path in installDialog.paths" :key="path">{{ path }}</li>
          </ul>
        </template>
        <p v-else>{{ t('installTransferMultiHint', { from: state.selectedSerial }) }}</p>
        <div class="install-warning">{{ t('installConfirmHint') }}</div>
      </div>

      <!-- transfer 模式：源应用多选 -->
      <div v-if="installDialog.mode === 'transfer'" class="install-section">
        <div class="install-section-title">
          {{ t('installApps') }}
          <span class="install-count">{{ installDialog.apps.length }}</span>
          <n-button size="tiny" secondary @click="openAppPicker">{{ t('installChooseApps') }}</n-button>
        </div>
        <div class="install-app-chips">
          <span v-for="a in installDialog.apps" :key="a.package" class="install-app-chip" @click="toggleInstallApp(a)">
            {{ appLabel(a.label) }} ×
          </span>
          <span v-if="!installDialog.apps.length" class="install-note">{{ t('installNoAppsChosen') }}</span>
        </div>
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
          {{ t('installResultSummary', { total: installDialog.result.ok + installDialog.result.fail, ok: installDialog.result.ok, fail: installDialog.result.fail }) }}
        </div>
        <!-- transfer（多对多）：按应用分组 -->
        <div v-if="installDialog.mode === 'transfer'" class="install-result-groups">
          <div v-for="group in groupedResult" :key="group.package" class="install-result-group">
            <div class="install-result-group-title">{{ group.name }} · {{ group.package }}</div>
            <div v-for="(item, i) in group.items" :key="i" class="install-result-row" :class="item.success ? 'row-ok' : 'row-fail'">
              <span class="result-icon">{{ item.success ? '✓' : '✗' }}</span>
              <span class="result-serial">{{ item.serial }}</span>
              <span class="result-msg">{{ item.message }}</span>
            </div>
          </div>
        </div>
        <!-- local：平铺 -->
        <div v-else class="install-result-list">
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
            type="primary"
            :loading="installDialog.busy"
            :disabled="!installDialog.targets.length || (installDialog.mode === 'transfer' && !installDialog.apps.length)"
            @click="confirmInstall"
          >
            {{ installDialog.result ? t('installRetry') : t('installConfirm') }}
          </n-button>
        </div>
      </template>
    </n-modal>

    <!-- 应用选择弹框：多对多分发时选择多个源应用 -->
    <n-modal
      v-model:show="appPickerOpen"
      preset="card"
      :title="t('installChooseApps')"
      style="width: 480px; max-width: 92vw"
    >
      <div class="install-app-picker">
        <n-input v-model:value="appPickerSearch" size="small" clearable :placeholder="t('installSearchApps')" />
        <div v-if="appPickerLoading" class="install-note">{{ t('loading') }}</div>
        <div v-else class="install-app-picker-list">
          <label v-for="app in filteredInstallApps" :key="app.package" class="install-app-picker-item">
            <input type="checkbox" :checked="installDialog.apps.some((a) => a.package === app.package)" @change="toggleInstallApp(app)" />
            <span>{{ appLabel(app.label) }}</span>
            <span class="install-app-picker-pkg">{{ app.package }}</span>
          </label>
          <div v-if="!filteredInstallApps.length" class="install-note">{{ t('noApps') }}</div>
        </div>
      </div>
      <template #footer>
        <div class="dialog-footer">
          <div class="footer-spacer"></div>
          <n-button type="primary" @click="appPickerOpen = false">{{ t('done') }}</n-button>
        </div>
      </template>
    </n-modal>

    <div v-if="menu.visible" class="context-menu" :style="{ left: menu.x + 'px', top: menu.y + 'px' }" @click.stop>
      <button v-if="menu.recent" @click="onRemoveRecent"><span>✕</span>{{ t('removeRecent') }}</button>
      <button @click="starCurrent"><span>★</span>{{ isStarred(menu.app) ? t('menuUnstar') : t('menuStar') }}</button>
      <button @click="openConfig('app', menu.app?.package, menu.app?.label)"><span>⚙</span>{{ t('menuAppConfig') }}</button>
      <button @click="clearAppConfig"><span>↺</span>{{ t('menuClearApp') }}</button>
      <button @click="openTransferInstall"><span>📲</span>{{ t('menuInstallToOther') }}</button>
      <button @click="exportApk"><span>💾</span>{{ t('menuExportApk') }}</button>
    </div>
  </div>
</template>
