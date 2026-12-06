// 设置应用版本号。
// 用法：node scripts/set-version.mjs <version> [display]
//   version  写入 tauri.conf.json / package.json 的合法 semver（用于打包，MSI 要求 pre-release 为纯数字）
//   display  写入 version-display.txt 的展示版本（设置界面显示），默认等于 version
// 例：
//   node scripts/set-version.mjs 0.0.7          # tag 触发：打包与展示都是 0.0.7
//   node scripts/set-version.mjs 0.0.7 0.0.7-dev # 手动触发：打包用 0.0.7，设置显示 0.0.7-dev
import fs from 'node:fs'

const version = process.argv[2]
const display = process.argv[3] || version
if (!version) {
  console.error('Usage: node scripts/set-version.mjs <version> [display]')
  process.exit(1)
}

function update(file, apply) {
  const path = new URL(`../${file}`, import.meta.url)
  const obj = JSON.parse(fs.readFileSync(path, 'utf8'))
  apply(obj)
  fs.writeFileSync(path, JSON.stringify(obj, null, 2) + '\n')
  console.log(`Set ${file} version = ${obj.version}`)
}

try {
  update('src-tauri/tauri.conf.json', (c) => { c.version = version })
  update('package.json', (p) => { p.version = version })
  const displayPath = new URL('../src-tauri/version-display.txt', import.meta.url)
  fs.writeFileSync(displayPath, display)
  console.log(`Set version-display.txt = ${display}`)
} catch (e) {
  console.error('Failed to set version:', e.message)
  process.exit(1)
}
