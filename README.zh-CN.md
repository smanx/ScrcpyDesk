# ScrcpyDesk

[English README](README.md)

基于 **scrcpy** 与 **adb** 的极简跨平台投屏桌面工具。选设备、选应用，一键开始投屏。

## 功能

- **设备选择** — USB / WiFi 设备，同名设备显示 IP 区分；USB 设备可一键开启无线调试
- **应用桌面** — 已安装应用网格，收藏置顶，支持按名称/包名搜索，双语应用名随界面语言切换
- **投屏模式**
  - 镜像 — 复制整个手机屏幕
  - 扩展 — 在虚拟屏中运行指定 App（手机主屏不受影响），也可启动空扩展屏
- **声音三态** — 只在手机 / 只在电脑 / 两端都响，并按 Android 版本自动置灰不可用项
- **三层配置** — APP 配置 > 设备配置 > 默认配置；稀疏覆盖，按设备和包名存储，右键 App 即可配置
- **显示设置** — 分辨率预设、自定义宽高、PPI/DPI、码率最高 100 Mbps；「本地（控制端）」使用当前显示器分辨率
- **语言与主题** — 默认英文（检测到中文环境默认中文），可手动切换；浅色/深色默认跟随系统
- **应用列表缓存** — 缓存秒开 + 后台静默刷新，60 秒节流
- **快速启动** — 每次打开都停在设备选择首页

## 技术栈

- Tauri 2（Rust 后端）+ Vue 3 + Naive UI
- Rust 模块：`adb.rs`（设备、连接、无线调试）、`scrcpy.rs`（命令拼装、进程管理）、`apps.rs`（应用列表与磁盘缓存）、`config.rs`（三层配置）
- scrcpy 与 adb 二进制随应用分发，由 `scripts/fetch-binaries.mjs` 下载；设置中可改用自定义路径

## 开发

需要 Node.js 22+ 与 Rust 稳定版工具链。

```bash
npm install
npm run binaries      # 下载官方 scrcpy + adb 到 src-tauri/bin/
npm run icons         # 生成应用图标（仅首次）
npm run tauri dev     # 开发
npm run tauri build   # 打包
```

安装包输出到 `src-tauri/target/release/bundle/`（Windows 下为 NSIS `.exe` 与 MSI）。

## 平台说明

| 平台 | 说明 |
|------|------|
| Windows | 未签名安装包会触发 SmartScreen，选择「仍要运行」 |
| macOS | 未签名 App 首次打开：右键 → 打开，或执行 `xattr -cr /Applications/ScrcpyDesk.app` |
| Linux | adb 访问 USB 需要 udev 规则（`51-android.rules`）并加入 `plugdev` 组；推荐 AppImage |

## 版本要求

| 功能 | 要求 |
|------|------|
| 镜像投屏 | scrcpy ≥ 2.0，Android ≥ 5.0 |
| 扩展投屏 | scrcpy ≥ 3.0，Android ≥ 10 |
| 只在电脑发声 | Android ≥ 11 |
| 两端都响 | Android ≥ 13 |

## 文档

- [设计文档](docs/DESIGN.md)
- [开发计划](docs/PLAN.md)

## 说明

App 图标使用「应用名首字符 + 包名哈希底色」的色块。scrcpy 不返回应用图标，且在不往设备安装辅助 App 的前提下没有跨 ROM 可靠的真实图标获取方式，因此本项目不提供真实图标提取功能。
