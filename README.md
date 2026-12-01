# ScrcpyDesk

[中文文档](README.zh-CN.md)

A simple, cross-platform screen casting desktop app built on top of **scrcpy** and **adb**. Pick a device, pick an app, and start casting in one click.

## Features

- **Device selection** — USB and WiFi devices, named devices show IP to disambiguate, one-click enable wireless debugging from a USB device
- **App desktop** — grid of installed apps with favorites pinned on top, search by name or package, bilingual app names follow the UI language
- **Casting modes**
  - Mirror — mirror the whole phone screen
  - Extended — run an app in a virtual display (device display stays free), or start an empty virtual display
- **Three audio modes** — phone only / PC only / both, with Android-version-aware availability
- **Three-tier configuration** — APP config > device config > defaults; sparse overrides, per-device and per-package, right-click an app to configure it
- **Display settings** — resolution presets, custom width/height, PPI/DPI, bitrate up to 100 Mbps, "Local (controller)" uses the current monitor resolution
- **Language & theme** — English by default (Chinese when a Chinese environment is detected), manual override; light/dark theme follows the system by default
- **App-list caching** — instant render from cache with silent background refresh, 60-second throttle
- **Fast startup** — always opens on the device-selection home page

## Tech stack

- Tauri 2 (Rust backend) + Vue 3 + Naive UI
- Rust modules: `adb.rs` (devices, connection, wireless debugging), `scrcpy.rs` (command building, process management), `apps.rs` (app list with disk cache), `config.rs` (three-tier preferences)
- scrcpy and adb binaries are bundled and downloaded by `scripts/fetch-binaries.mjs`; custom paths can be set in Settings

## Development

Requires Node.js 22+ and a stable Rust toolchain.

```bash
npm install
npm run binaries      # download official scrcpy + adb into src-tauri/bin/
npm run icons         # generate app icons (only on first setup)
npm run tauri dev     # development
npm run tauri build   # produce installers
```

Installers are written to `src-tauri/target/release/bundle/` (NSIS `.exe` and MSI on Windows).

## Platform notes

| Platform | Note |
|----------|------|
| Windows | Unsigned installer triggers SmartScreen — choose "Run anyway" |
| macOS | Unsigned app: right-click → Open, or `xattr -cr /Applications/ScrcpyDesk.app` |
| Linux | adb over USB needs udev rules (`51-android.rules`) and `plugdev` membership; AppImage is recommended |

## Version requirements

| Feature | Requirement |
|---------|-------------|
| Mirror casting | scrcpy ≥ 2.0, Android ≥ 5.0 |
| Extended casting | scrcpy ≥ 3.0, Android ≥ 10 |
| Audio on PC only | Android ≥ 11 |
| Audio on both ends | Android ≥ 13 |

## Documentation

- [Design document](docs/DESIGN.md)
- [Development plan](docs/PLAN.md)

## Note

App icons use a letter tile generated from the app name and a color derived from the package name. scrcpy does not expose app icons, and there is no reliable cross-ROM way to obtain real icons without installing a helper app on the device, so real-icon extraction is intentionally not included.
