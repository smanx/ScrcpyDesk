<script setup>
import { computed } from 'vue'

const props = defineProps({
  label: { type: String, default: '' },
  packageName: { type: String, default: '' },
})

const Palette = [
  '#6366f1', '#ec4899', '#f59e0b', '#10b981',
  '#3b82f6', '#8b5cf6', '#ef4444', '#06b6d4',
]

function hash(text) {
  let h = 0
  for (const ch of text) h = (h * 31 + ch.charCodeAt(0)) | 0
  return Math.abs(h)
}

const background = computed(() => {
  const color = Palette[hash(props.packageName) % Palette.length]
  return `linear-gradient(140deg, ${color}, ${color}bb)`
})

const letter = computed(() => {
  const source = props.label || props.packageName || '?'
  return Array.from(source)[0].toUpperCase()
})
</script>

<template>
  <div class="app-icon" :style="{ background }">{{ letter }}</div>
</template>

<style scoped>
.app-icon {
  width: 56px;
  height: 56px;
  border-radius: 14px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  font-size: 26px;
  font-weight: 600;
  box-shadow: 0 3px 10px rgba(0, 0, 0, .12);
  user-select: none;
}
</style>
