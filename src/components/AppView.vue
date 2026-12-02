<script setup>
import { onMounted, onUnmounted, reactive } from 'vue'
import { useMessage } from 'naive-ui'
import { t, translateError, appLabel } from '../i18n'
import {
  state, filteredStarred, filteredOthers, loadApps, startCast,
  toggleStar, clearLayer, isAppCasting, appCastSessions, focusSession,
} from '../store'
import AppTile from './AppTile.vue'

const message = useMessage()
const menu = reactive({ visible: false, x: 0, y: 0, app: null })
const duplicate = reactive({ visible: false, app: null })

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

    <div v-if="menu.visible" class="context-menu" :style="{ left: menu.x + 'px', top: menu.y + 'px' }" @click.stop>
      <button @click="starCurrent"><span>★</span>{{ isStarred(menu.app) ? t('menuUnstar') : t('menuStar') }}</button>
      <button @click="openConfig('app', menu.app?.package, menu.app?.label)"><span>⚙</span>{{ t('menuAppConfig') }}</button>
      <button @click="clearAppConfig"><span>↺</span>{{ t('menuClearApp') }}</button>
    </div>
  </div>
</template>
