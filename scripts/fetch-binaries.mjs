/**
 * 从官方源拉取 scrcpy 与 adb 到 src-tauri/bin/<os>-<arch>/
 * 不把二进制提交进 git；CI 与本地开发都运行此脚本。
 */
import extract from 'extract-zip'
import { spawnSync } from 'node:child_process'
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..')
const BIN_ROOT = join(ROOT, 'src-tauri', 'bin')
const GITHUB_TOKEN = (process.env.GITHUB_TOKEN || '').trim()

// CI 里用 GITHUB_TOKEN 认证 GitHub API，避免 unauthenticated 限额（60 次/小时）导致偶发 403
function apiHeaders() {
  return GITHUB_TOKEN
    ? { Authorization: `Bearer ${GITHUB_TOKEN}`, 'X-GitHub-Api-Version': '2022-11-28' }
    : {}
}

// 带重试的 fetch：网络抖动或限流时自动重试，间隔递增
async function fetchWithRetry(url, options = {}, attempts = 3) {
  let lastError
  for (let i = 0; i < attempts; i++) {
    try {
      const res = await fetch(url, options)
      if (res.ok) return res
      // 404 是永久错误，重试无意义
      if (res.status === 404) throw new Error(`HTTP 404: ${url}`)
      lastError = new Error(`HTTP ${res.status}: ${url}`)
    } catch (error) {
      if (String(error.message).startsWith('HTTP 404')) throw error
      lastError = error
    }
    if (i < attempts - 1) {
      const delay = 1000 * (i + 1)
      console.log(`  重试 ${i + 1}/${attempts - 1}，等待 ${delay}ms ...`)
      await new Promise((resolve) => setTimeout(resolve, delay))
    }
  }
  throw lastError
}

const PLATFORM_TOOLS = {
  windows: 'https://dl.google.com/android/repository/platform-tools-latest-windows.zip',
  darwin: 'https://dl.google.com/android/repository/platform-tools-latest-darwin.zip',
  linux: 'https://dl.google.com/android/repository/platform-tools-latest-linux.zip',
}

const PLANS = {
  win32: [
    { key: 'windows-x86_64', os: 'windows', exe: '.exe', asset: /^scrcpy-win64-.*\.zip$/i, arch: 'x64' },
    { key: 'windows-aarch64', os: 'windows', exe: '.exe', asset: /^scrcpy-winarm64-.*\.zip$/i, arch: 'arm64' },
  ],
  darwin: [
    { key: 'macos-aarch64', os: 'darwin', exe: '', asset: /^scrcpy-macos-aarch64-.*\.tar\.gz$/i },
    { key: 'macos-x86_64', os: 'darwin', exe: '', asset: /^scrcpy-macos-x86_64-.*\.tar\.gz$/i },
  ],
  linux: [
    { key: 'linux-x86_64', os: 'linux', exe: '', asset: /^scrcpy-linux-x86_64-.*\.tar\.gz$/i },
  ],
}

async function download(url, dest) {
  console.log(`  下载 ${url}`)
  // 下载 URL 是公开的（会重定向到 CDN），只重试、不带认证头
  const res = await fetchWithRetry(url)
  writeFileSync(dest, Buffer.from(await res.arrayBuffer()))
}

async function extractArchive(file, dest) {
  mkdirSync(dest, { recursive: true })
  if (file.toLowerCase().endsWith('.zip')) {
    await extract(file, { dir: dest })
  } else {
    const r = spawnSync('tar', ['-xzf', file, '-C', dest], { stdio: 'inherit' })
    if (r.status !== 0) throw new Error(`tar 解压失败: ${file}`)
  }
}

function findFile(dir, predicate) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) {
      const found = findFile(path, predicate)
      if (found) return found
    } else if (predicate(entry.name)) {
      return path
    }
  }
  return null
}

function copyInto(src, destDir, name) {
  if (!src) throw new Error(`缺少文件: ${name}`)
  const dest = join(destDir, name)
  copyFileSync(src, dest)
  if (!name.endsWith('.exe')) chmodSync(dest, 0o755)
  console.log(`  + ${name}`)
}

function versionOf(binary, flag) {
  const r = spawnSync(binary, [flag], { encoding: 'utf8', timeout: 5000 })
  const text = `${r.stdout || ''}\n${r.stderr || ''}`
  return text.split('\n').find((l) => l.trim())?.trim() || '未知'
}

async function main() {
  let plans = PLANS[process.platform]
  if (!plans) throw new Error(`不支持的操作系统: ${process.platform}`)
  // Windows 上按 runner 架构只拉取对应的 scrcpy（x64 runner 不拉 winarm64，反之亦然）
  if (process.platform === 'win32') {
    plans = plans.filter((plan) => plan.arch === process.arch)
    if (!plans.length) throw new Error(`不支持的 Windows 架构: ${process.arch}`)
  }

  console.log('获取 scrcpy 最新 Release 信息 ...')
  const res = await fetchWithRetry(
    'https://api.github.com/repos/Genymobile/scrcpy/releases/latest',
    { headers: apiHeaders() },
  )
  const release = await res.json()
  console.log(`  scrcpy ${release.tag_name}`)

  const temp = mkdtempSync(join(tmpdir(), 'scrcpydesk-'))
  try {
    const ptDir = join(temp, 'platform-tools')
    for (const plan of plans) {
      const targetDir = join(BIN_ROOT, plan.key)
      mkdirSync(targetDir, { recursive: true })
      console.log(`\n准备 ${plan.key} -> ${targetDir}`)

      const asset = release.assets.find((a) => plan.asset.test(a.name))
      if (!asset) throw new Error(`未找到匹配的 scrcpy 构建: ${plan.key}`)

      const scrcpyArchive = join(temp, `scrcpy-${plan.key}-${asset.name}`)
      await download(asset.browser_download_url, scrcpyArchive)
      const scrcpyDir = join(temp, `scrcpy-${plan.key}`)
      await extractArchive(scrcpyArchive, scrcpyDir)

      if (!existsSync(join(ptDir, plan.os === 'windows' ? 'adb.exe' : 'adb'))) {
        const ptArchive = join(temp, `platform-tools-${plan.os}.zip`)
        await download(PLATFORM_TOOLS[plan.os], ptArchive)
        await extractArchive(ptArchive, ptDir)
      }

      const scrcpySrc = findFile(scrcpyDir, (n) => n === `scrcpy${plan.exe}`)
      const serverSrc = findFile(scrcpyDir, (n) => n === 'scrcpy-server')
      const adbSrc = findFile(ptDir, (n) => n === `adb${plan.exe}`)

      copyInto(scrcpySrc, targetDir, `scrcpy${plan.exe}`)
      if (serverSrc) copyInto(serverSrc, targetDir, 'scrcpy-server')
      copyInto(adbSrc, targetDir, `adb${plan.exe}`)

      // 窗口图标等资源（scrcpy.png / disconnected.png 及 Windows DLL）
      for (const entry of readdirSync(dirname(scrcpySrc))) {
        const lower = entry.toLowerCase()
        if (lower.endsWith('.png') || (plan.os === 'windows' && lower.endsWith('.dll'))) {
          copyFileSync(join(dirname(scrcpySrc), entry), join(targetDir, entry))
        }
      }

      console.log(`  版本: ${versionOf(join(targetDir, `scrcpy${plan.exe}`), '--version')}`)
      console.log(`        ${versionOf(join(targetDir, `adb${plan.exe}`), 'version')}`)
    }
    console.log('\n完成。二进制已就位。')
  } finally {
    rmSync(temp, { recursive: true, force: true })
  }
}

main().catch((e) => {
  console.error('拉取失败:', e.message)
  process.exit(1)
})
