<script setup>
import { computed, ref } from 'vue'
import { useMessage } from 'naive-ui'
import { t, translateError } from '../i18n'
import { state, refreshDevices, selectDevice, connectWifi, enableWifi } from '../store'

const message = useMessage()
const wifiOpen = ref(false)
const wifiIp = ref('')
const enablingWifi = ref('')
const onlineCount = computed(() => state.devices.filter((d) => d.state === 'device').length)

// 同名设备（如两个 WiFi 或 WiFi+USB）用序列号/IP 区分
const nameCounts = computed(() => {
  const counts = {}
  for (const d of state.devices) counts[d.name] = (counts[d.name] || 0) + 1
  return counts
})

function showIdentifier(device) {
  return nameCounts.value[device.name] > 1
}

async function doConnect() {
  if (!wifiIp.value.trim()) return
  await connectWifi(wifiIp.value.trim())
  wifiOpen.value = false
  wifiIp.value = ''
}

async function enableWifiFor(serial) {
  enablingWifi.value = serial
  try {
    await enableWifi(serial)
  } catch (e) {
    message.error(translateError(e))
  } finally {
    enablingWifi.value = ''
  }
}

function openDeviceConfig(serial) {
  if (!serial) return
  state.selectedSerial = serial
  state.configDialog = { layer: 'device' }
}
</script>

<template>
  <div class="page">
    <section class="hero">
      <div class="hero-eyebrow">ScrcpyDesk</div>
      <h1 class="hero-title">{{ t('deviceTitle') }}</h1>
      <p class="hero-sub">{{ t('deviceSubtitle') }}</p>
      <div v-if="onlineCount" class="hero-pill">{{ t('devicesAvailable', { n: onlineCount }) }}</div>
    </section>

    <div v-if="state.devices.length" class="device-grid">
      <div
        v-for="d in state.devices"
        :key="d.serial"
        class="device-card"
        :class="{ disabled: d.state !== 'device' }"
        role="button"
        tabindex="0"
        @click="selectDevice(d.serial)"
        @keydown.enter="selectDevice(d.serial)"
        @contextmenu.prevent="openDeviceConfig(d.serial)"
      >
        <div class="device-icon">📱</div>
        <div class="device-meta">
          <div class="device-name">{{ d.name }}</div>
          <div class="device-badges">
            <span class="badge">{{ d.transport === 'wifi' ? 'WiFi' : 'USB' }}</span>
            <span class="badge" :class="d.state === 'device' ? 'online' : 'warn'">
              {{ d.state === 'device' ? t('connected') : d.state }}
            </span>
          </div>
          <div v-if="d.state === 'unauthorized'" class="hint small" style="color: var(--warn)">{{ t('unauthorizedHint') }}</div>
          <div v-if="showIdentifier(d)" class="device-id" :title="d.serial">{{ d.serial }}</div>
        </div>
        <div style="display: flex; gap: 6px; align-self: flex-start;">
          <button
            v-if="d.state === 'device' && d.transport === 'usb'"
            class="card-action"
            :class="{ busy: enablingWifi === d.serial }"
            :disabled="!!enablingWifi"
            :title="t('enableWifi')"
            @click.stop="enableWifiFor(d.serial)"
          >{{ enablingWifi === d.serial ? '…' : '📶' }}</button>
          <button v-if="d.state === 'device'" class="card-action" :title="t('deviceConfig')" @click.stop="openDeviceConfig(d.serial)">⚙</button>
        </div>
        <span v-if="d.state !== 'device'" class="device-arrow">›</span>
      </div>
    </div>

    <div v-else class="empty-state">
      <div class="empty-icon">🔌</div>
      <div>{{ t('emptyTitle') }}</div>
      <p>{{ t('emptyHint') }}</p>
    </div>

    <div class="actions-card">
      <n-button secondary :loading="state.loadingDevices" @click="refreshDevices()">⟳ {{ t('refreshDevices') }}</n-button>
      <n-button secondary @click="wifiOpen = true">📶 {{ t('connectWifi') }}</n-button>
      <span v-if="onlineCount" class="online-count">{{ t('devicesAvailable', { n: onlineCount }) }}</span>
    </div>

    <div v-if="state.error" class="error-text">{{ state.error }}</div>

    <n-modal
      v-model:show="wifiOpen"
      preset="dialog"
      :title="t('wifiModalTitle')"
      :positive-text="t('connect')"
      :negative-text="t('cancel')"
      @positive-click="doConnect"
    >
      <n-input v-model:value="wifiIp" :placeholder="t('wifiPlaceholder')" />
      <div class="hint small">{{ t('wifiHint') }}</div>
    </n-modal>
  </div>
</template>
