<script setup>
import AppIcon from './AppIcon.vue'
import { appLabel, t } from '../i18n'

const props = defineProps({
  app: { type: Object, required: true },
  starred: { type: Boolean, default: false },
  castCount: { type: Number, default: 0 },
  // 正在启动该应用：显示动画并阻止重复点击
  launching: { type: Boolean, default: false },
})
const emit = defineEmits(['launch', 'context'])

function onClick() {
  if (props.launching) return
  emit('launch', props.app)
}
</script>

<template>
  <div
    class="app-tile"
    :class="{ launching }"
    :title="`${appLabel(app.label)} · ${app.package} · ${t('tileHint')}`"
    @click="onClick"
    @contextmenu.prevent="emit('context', $event, app)"
  >
    <div class="tile-icon-wrap">
      <AppIcon :label="appLabel(app.label)" :package-name="app.package" />
      <span v-if="launching" class="tile-spinner" aria-hidden="true"></span>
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
/* 点击反馈：按压下沉 + 扩散波纹 */
.app-tile { position: relative; overflow: hidden; }
.app-tile::after {
  content: ''; position: absolute; inset: 0; border-radius: inherit;
  background: radial-gradient(circle at center, var(--accent-soft) 0%, transparent 72%);
  opacity: 0; transform: scale(.55); pointer-events: none;
  transition: opacity .3s ease, transform .4s ease;
}
.app-tile:active { transform: scale(.94); }
.app-tile:active::after { opacity: .75; transform: scale(1.15); }

/* 启动中：图标外圈旋转 + 卡片高亮，且不再接受点击 */
.app-tile.launching { pointer-events: none; cursor: wait; background: var(--surface); border-color: var(--border); }
.app-tile.launching::after { opacity: .5; transform: scale(1); }
.app-tile.launching :deep(.app-icon) { opacity: .45; transform: scale(.92); }
.tile-spinner {
  position: absolute; inset: -7px; border-radius: 50%;
  border: 2px solid var(--accent-soft); border-top-color: var(--accent);
  animation: tile-spin .7s linear infinite;
}
@keyframes tile-spin { to { transform: rotate(360deg); } }

.tile-icon-wrap { position: relative; }
:deep(.app-icon) { transition: transform .18s, opacity .18s; }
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
