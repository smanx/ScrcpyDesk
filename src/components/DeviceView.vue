<script setup>
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import { useMessage } from 'naive-ui'
import { t, translateError } from '../i18n'
import { state, allDevices, refreshDevices, selectDevice, connectWifi, enableWifi, connectDeviceBySerial, pairWifiDevice, removeDevice, restoreDevice } from '../store'

const message = useMessage()
const wifiOpen = ref(false)
const wifiMode = ref('normal') // normal / pair
const wifiIp = ref('')
const wifiPort = ref(5555)
const pairAddr = ref('')
const pairCode = ref('')
const pairing = ref(false)
const enablingWifi = ref('')
const deviceMenu = reactive({ visible: false, x: 0, y: 0, serial: '' })
// 在线的 USB 设备物理连着，移除后刷新还会出现，因此禁用移除；
// 离线的 USB 设备仅存在于历史记录中，可以移除。
const menuDeviceIsUsb = computed(() => {
  const d = allDevices.value.find((item) => item.serial === deviceMenu.serial)
  return !!d && d.transport === 'usb' && isOnline(d)
})
const restoreOpen = ref(false)
const restoredDevices = computed(() => state.config.removed_devices || [])
const onlineCount = computed(() => state.devices.filter((d) => d.state === 'device').length)

// 同名设备（如两个 WiFi 或 WiFi+USB）用序列号/IP 区分
const nameCounts = computed(() => {
  const counts = {}
  for (const d of allDevices.value) counts[d.name] = (counts[d.name] || 0) + 1
  return counts
})

function showIdentifier(device) {
  // WiFi / 网络设备始终显示 IP（serial 即 IP:端口），便于识别和连接；
  // USB 设备仅在同名（USB+WiFi 或重复）时才用序列号区分。
  const isNetwork = device.transport === 'wifi' || device.serial.includes(':')
  return isNetwork || nameCounts.value[device.name] > 1
}

function isOnline(device) {
  return device.state === 'device'
}

async function doConnect() {
  const host = wifiIp.value.trim()
  const port = Number(wifiPort.value) || 5555
  if (!host || state.connecting[`${host}:${port}`]) return false
  const ok = await connectWifi(`${host}:${port}`)
  if (ok) {
    wifiOpen.value = false
    wifiIp.value = ''
    wifiPort.value = 5555
  }
  return ok
}

async function doPair() {
  const addr = pairAddr.value.trim()
  const code = pairCode.value.trim()
  if (!addr || !addr.includes(':') || !code) return false
  if (pairing.value) return false
  pairing.value = true
  try {
    await pairWifiDevice(addr, code)
    message.success(t('pairSuccess', { ip: addr }))
    wifiOpen.value = false
    pairAddr.value = ''
    pairCode.value = ''
    return true
  } catch (e) {
    message.error(translateError(e))
    return false
  } finally {
    pairing.value = false
  }
}

async function doRestore(serial) {
  try {
    await restoreDevice(serial)
    message.success(t('toastDeviceRestored', { name: serial }))
  } catch (e) {
    message.error(translateError(e))
  }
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

function openDeviceMenu(event, serial) {
  deviceMenu.serial = serial
  deviceMenu.x = Math.min(event.clientX, window.innerWidth - 180)
  deviceMenu.y = Math.min(event.clientY, window.innerHeight - 100)
  deviceMenu.visible = true
}

function closeDeviceMenu() {
  deviceMenu.visible = false
}

function openDeviceConfig() {
  if (!deviceMenu.serial) return
  state.selectedSerial = deviceMenu.serial
  state.configDialog = { layer: 'device' }
  closeDeviceMenu()
}

async function removeCurrentDevice() {
  if (!deviceMenu.serial || menuDeviceIsUsb.value) return
  const serial = deviceMenu.serial
  closeDeviceMenu()
  try {
    await removeDevice(serial)
    message.success(t('toastDeviceRemoved', { name: serial }))
  } catch (e) {
    message.error(translateError(e))
  }
}

onMounted(() => window.addEventListener('click', closeDeviceMenu))
onUnmounted(() => window.removeEventListener('click', closeDeviceMenu))
</script>

<template>
  <div class="page">
    <section class="hero">
      <div class="hero-eyebrow">ScrcpyDesk</div>
      <h1 class="hero-title">{{ t('deviceTitle') }}</h1>
      <p class="hero-sub">{{ t('deviceSubtitle') }}</p>
      <div v-if="onlineCount" class="hero-pill">{{ t('devicesAvailable', { n: onlineCount }) }}</div>
    </section>

    <div v-if="allDevices.length" class="device-grid">
      <div
        v-for="d in allDevices"
        :key="d.serial"
        class="device-card"
        :class="{ offline: !isOnline(d) }"
        role="button"
        tabindex="0"
        @click="isOnline(d) && selectDevice(d.serial)"
        @keydown.enter="isOnline(d) && selectDevice(d.serial)"
        @contextmenu.prevent="openDeviceMenu($event, d.serial)"
      >
        <div class="device-icon">📱</div>
        <div class="device-meta">
          <div class="device-name">{{ d.name }}</div>
          <div class="device-badges">
            <span class="badge">{{ d.transport === 'wifi' ? t('network') : 'USB' }}</span>
            <span class="badge" :class="isOnline(d) ? 'online' : 'offline'">
              {{ isOnline(d) ? t('connected') : t('offline') }}
            </span>
          </div>
          <div v-if="d.state === 'unauthorized'" class="hint small" style="color: var(--warn)">{{ t('unauthorizedHint') }}</div>
          <div v-if="showIdentifier(d)" class="device-id" :title="d.serial">{{ d.serial }}</div>
        </div>
        <div style="display: flex; gap: 6px; align-self: flex-start;">
          <n-button
            v-if="!isOnline(d) && d.serial.includes(':')"
            size="tiny"
            secondary
            :loading="!!state.connecting[d.serial]"
            @click.stop="connectDeviceBySerial(d.serial)"
          >{{ t('connectAction') }}</n-button>
          <button
            v-if="d.state === 'device' && d.transport === 'usb'"
            class="card-action"
            :class="{ busy: enablingWifi === d.serial }"
            :disabled="!!enablingWifi"
            :title="t('enableWifi')"
            @click.stop="enableWifiFor(d.serial)"
          >{{ enablingWifi === d.serial ? '…' : '📶' }}</button>
          <button v-if="d.state === 'device'" class="card-action" :title="t('deviceConfig')" @click.stop="state.selectedSerial = d.serial; state.configDialog = { layer: 'device' }">⚙</button>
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
      <n-button v-if="restoredDevices.length" secondary @click="restoreOpen = true">♻ {{ t('restoreDevices', { n: restoredDevices.length }) }}</n-button>
      <span v-if="onlineCount" class="online-count">{{ t('devicesAvailable', { n: onlineCount }) }}</span>
    </div>

    <div v-if="state.error" class="error-text">{{ state.error }}</div>

    <n-modal
      v-model:show="wifiOpen"
      preset="card"
      :title="t('wifiModalTitle')"
      style="width: 440px; max-width: 92vw"
      :mask-closable="false"
    >
      <div class="wifi-mode-switch">
        <button :class="{ active: wifiMode === 'normal' }" @click="wifiMode = 'normal'">{{ t('wifiModeNormal') }}</button>
        <button :class="{ active: wifiMode === 'pair' }" @click="wifiMode = 'pair'">{{ t('wifiModePair') }}</button>
      </div>

      <template v-if="wifiMode === 'normal'">
        <div class="pair-fields">
          <n-input v-model:value="wifiIp" :placeholder="t('wifiHostPlaceholder')" />
          <n-input-number v-model:value="wifiPort" :min="1" :max="65535" :placeholder="t('wifiPortPlaceholder')" />
        </div>
        <div class="hint small">{{ t('wifiHint') }}</div>
      </template>
      <template v-else>
        <div class="pair-fields">
          <n-input v-model:value="pairAddr" :placeholder="t('pairAddrPlaceholder')" />
          <n-input v-model:value="pairCode" :placeholder="t('pairCodePlaceholder')" maxlength="6" />
        </div>
        <div class="hint small">{{ t('pairHint') }}</div>
      </template>

      <template #footer>
        <div class="duplicate-footer">
          <n-button @click="wifiOpen = false">{{ t('cancel') }}</n-button>
          <div class="footer-spacer"></div>
          <n-button
            v-if="wifiMode === 'normal'"
            type="primary"
            :loading="!!state.connecting[`${wifiIp.trim()}:${wifiPort}`]"
            :disabled="!wifiIp.trim() || !wifiPort"
            @click="doConnect"
          >{{ t('connect') }}</n-button>
          <n-button
            v-else
            type="primary"
            :loading="pairing"
            :disabled="!pairAddr.trim() || !pairAddr.includes(':') || !pairCode.trim()"
            @click="doPair"
          >{{ t('pairAction') }}</n-button>
        </div>
      </template>
    </n-modal>

    <n-modal
      v-model:show="restoreOpen"
      preset="card"
      :title="t('restoreDevicesTitle')"
      style="width: 420px; max-width: 92vw"
    >
      <div class="restore-list">
        <div v-for="serial in restoredDevices" :key="serial" class="restore-row">
          <span class="restore-serial">{{ serial }}</span>
          <n-button size="tiny" secondary @click="doRestore(serial)">{{ t('restoreAction') }}</n-button>
        </div>
        <div v-if="!restoredDevices.length" class="hint small">{{ t('restoreEmpty') }}</div>
      </div>
    </n-modal>

    <div
      v-if="deviceMenu.visible"
      class="context-menu"
      :style="{ left: deviceMenu.x + 'px', top: deviceMenu.y + 'px' }"
      @click.stop
    >
      <button @click="openDeviceConfig"><span>⚙</span>{{ t('deviceConfig') }}</button>
      <button
        :class="{ disabled: menuDeviceIsUsb }"
        :disabled="menuDeviceIsUsb"
        :title="menuDeviceIsUsb ? t('menuRemoveUsbHint') : ''"
        @click="removeCurrentDevice"
      ><span>🗑</span>{{ t('menuRemoveDevice') }}</button>
    </div>
  </div>
</template>
