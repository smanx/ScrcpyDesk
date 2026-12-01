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
  return `linear-gradient(135deg, ${color} 0%, ${color}dd 55%, ${color}88 100%)`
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
  width: 54px;
  height: 54px;
  border-radius: 16px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  font-size: 24px;
  font-weight: 700;
  letter-spacing: -.5px;
  box-shadow: 0 6px 16px rgba(15, 23, 42, .16), inset 0 1px 0 rgba(255, 255, 255, .28);
  user-select: none;
  transition: transform .18s;
}
</style>
