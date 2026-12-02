<script setup>
import AppIcon from './AppIcon.vue'
import { appLabel, t } from '../i18n'

defineProps({
  app: { type: Object, required: true },
  starred: { type: Boolean, default: false },
  castCount: { type: Number, default: 0 },
})
const emit = defineEmits(['launch', 'context'])
</script>

<template>
  <div
    class="app-tile"
    :title="`${appLabel(app.label)} · ${app.package} · ${t('tileHint')}`"
    @click="emit('launch', app)"
    @contextmenu.prevent="emit('context', $event, app)"
  >
    <div class="tile-icon-wrap">
      <AppIcon :label="appLabel(app.label)" :package-name="app.package" />
      <span v-if="starred" class="star-badge">★</span>
      <span
        v-if="castCount > 0"
        class="casting-badge"
        :class="{ multi: castCount > 1 }"
        :title="castCount > 1 ? t('castCount', { n: castCount }) : t('appCasting')"
      >{{ castCount > 1 ? castCount : '●' }}</span>
    </div>
    <span class="app-name">{{ appLabel(app.label) }}</span>
  </div>
</template>

<style scoped>
.tile-icon-wrap { position: relative; }
:deep(.app-icon) { transition: transform .18s; }
.app-tile:hover :deep(.app-icon) { transform: scale(1.05); }
.casting-badge {
  position: absolute; bottom: -4px; right: -4px;
  min-width: 18px; height: 18px; padding: 0 4px;
  border-radius: 9px; background: var(--success); color: #fff;
  font-size: 10px; font-weight: 700;
  display: flex; align-items: center; justify-content: center;
  border: 2px solid var(--bg);
  box-shadow: 0 0 0 2px rgba(34, 197, 94, .18);
}
.casting-badge.multi { background: var(--accent); box-shadow: 0 0 0 2px var(--accent-soft); }
.star-badge {
  position: absolute; top: -5px; right: -5px;
  width: 19px; height: 19px; border-radius: 50%;
  background: #fbbf24; color: #fff; font-size: 11px;
  display: flex; align-items: center; justify-content: center;
  border: 2px solid var(--bg);
}
</style>
