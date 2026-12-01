import { reactive } from 'vue'

export const themeState = reactive({ preference: 'auto', current: 'light' })

const media = window.matchMedia?.('(prefers-color-scheme: dark)')

function resolve() {
  themeState.current =
    themeState.preference === 'auto'
      ? (media?.matches ? 'dark' : 'light')
      : themeState.preference
  document.documentElement.dataset.theme = themeState.current
}

export function setThemePreference(preference) {
  themeState.preference = preference || 'auto'
  resolve()
}

export function toggleTheme() {
  setThemePreference(themeState.current === 'dark' ? 'light' : 'dark')
  return themeState.current
}

if (media?.addEventListener) {
  media.addEventListener('change', () => {
    if (themeState.preference === 'auto') resolve()
  })
}

resolve()
