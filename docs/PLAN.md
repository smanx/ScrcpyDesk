# ScrcpyDesk 开发计划与进度

## 阶段 0：工程初始化 ✅

- [x] 创建目录结构、设计文档（DESIGN.md）
- [x] 搭建 Tauri 2 + Vue 3 + Naive UI 工程
- [x] 生成应用图标（scripts/generate-icon.mjs + tauri icon）
- [x] 编写二进制拉取脚本与 CI 矩阵

## 阶段 1：镜像投屏全链路 ✅

- [x] Rust：`adb.rs` 设备发现 / 连接 / Android 版本探测 / 版本解析
- [x] Rust：`config.rs` 偏好读写
- [x] Rust：`scrcpy.rs` 命令拼装 + 进程管理 + 会话回收
- [x] Rust：Tauri commands 注册（10 个命令）
- [x] 前端：设备选择 / 镜像模式 / 声音三态 / 高级选项 / 开始停止 / 会话条
- [x] 验证：`npm run build` 与 `cargo check` 均通过

## 阶段 2：扩展投屏 ✅

- [x] Rust：`apps.rs` 应用列表 + 按设备缓存
- [x] 前端：扩展模式子面板（指定 App / 分辨率 / 保持唤醒 / 息屏）
- [x] 前置校验：scrcpy ≥ 3.0、Android 版本门槛（声音 11+/13+）
- [x] 会话条「复制命令」

## 阶段 3：打磨 ✅

- [x] 偏好记忆（config.json）、WiFi 连接历史
- [x] 错误人话化：无设备 / 未授权 / 版本不足 / 启动失败
- [x] 设置抽屉：二进制来源与版本显示
- [x] 平台提示文档：Linux udev / macOS Gatekeeper / Windows SmartScreen

## 阶段 3.5：首页重构（点选驱动）✅

- [x] 第 1 页：设备卡片网格、刷新 / WiFi、未授权提示、记住设备自动进入第 2 页
- [x] 第 2 页：应用网格（首字符 + 包名哈希色块图标）、搜索过滤、缓存秒开
- [x] 点击 App = 虚拟屏启动该 App；顶部保留「镜像」按钮
- [x] 高级选项收纳声音三态 / 画质 / 录屏 / 扩展屏参数；会话条保留
- [x] 状态层 `src/store.js` + 组件拆分（DeviceView / AppView / AppIcon）
- [x] DESIGN.md 已同步两页式 UI 设计

## 阶段 3.6：三层配置与收藏 ✅

- [x] config.json v2：defaults / devices / apps / starred 四层结构 + 旧配置迁移
- [x] 合并优先级 APP > 设备 > 默认，合并逻辑与命令拼装统一在 Rust 侧
- [x] 新命令：get_effective_config、save_defaults / save_device_config / save_app_config、clear_*、toggle_star
- [x] App 右键菜单：收藏/取消、应用配置、清除应用覆盖；星标分区置顶（按设备）
- [x] 共享配置对话框：生效值预填 + 来源层色点标注 + 清除本层覆盖
- [x] 设备卡片 ⚙/右键进入设备配置；高级选项内含默认配置入口
- [x] 单元测试验证优先级与稀疏回落（cargo test --lib，2/2 通过）

## 阶段 3.7：分辨率与 PPI 自定义 ✅

- [x] 配置层新增 `dpi` 覆盖字段（含迁移、来源标注、稀疏回落）
- [x] 参数拼装支持 `--new-display=<宽x高>/<PPI>`（只设 PPI 时为 `--new-display=/<PPI>`）
- [x] 配置对话框：6 个分辨率预设 + 自定义宽高输入 + PPI 输入（0 = 跟随设备）
- [x] 单元测试覆盖分辨率/PPI 拼装（cargo test --lib，3/3 通过）

## 阶段 3.8：区分控制端 / 被控端跟随 ✅

- [x] 配置层新增 `flex` 覆盖字段（含迁移、来源标注、稀疏回落）
- [x] 「跟随手机（被控端）」→ `--new-display`；「跟随电脑窗口（控制端）」→ `--new-display --flex-display`（scrcpy 4.0+）
- [x] 配置对话框选项与说明文案明确区分两端；来源色点合并显示 resolution / flex 两层
- [x] 单元测试覆盖 flex 拼装（cargo test --lib，4/4 通过）

## 阶段 3.9：远端/本地措辞与本地分辨率 ✅

- [x] 选项文案改为「远端（被控端）」与「本地（控制端）」，括号保持不变
- [x] 本地模式在启动时用 `primary_monitor()` 读取控制端当前显示器分辨率，生成 `--new-display=<宽x高>`
- [x] 单元测试覆盖本地分辨率解析后的固定尺寸拼装

## 阶段 3.10：清晰度默认跟随分辨率 ✅

- [x] `quality` 默认值改为 `auto`：不传 `-m`，扩展屏编码尺寸=虚拟屏分辨率，镜像=手机原分辨率
- [x] 显式 low/medium/high 仍可覆盖，作为弱网/老设备场景的手动档位
- [x] config v2→v3 迁移：旧默认 high 自动升级为 auto，显式 low/medium 保留
- [x] 配置对话框新增「跟随分辨率（默认）」选项与说明文案
- [x] 单元测试覆盖 auto/显式档位与配置迁移（cargo test --lib）

## 阶段 3.11：同名设备区分 ✅

- [x] 设备卡片检测到重名时，额外显示序列号（WiFi 设备即 `IP:端口`）用于区分

## 阶段 3.12：国际化、主题与界面细节 ✅

- [x] 中英文切换：默认英文，检测到中文环境（navigator.language/languages）默认中文；可选自动/中文/English
- [x] 深浅主题：默认跟随系统，可手动浅色/深色，偏好持久化到 config.json
- [x] 顶栏快捷切换语言与主题；设置抽屉内提供三态选择
- [x] 高级选项折叠区增加内边距，标题与边框不再贴边
- [x] 全局滚动条美化（细轨道、圆角滑块、hover 态），适配深浅主题
- [x] 配置层新增 language / theme 顶层字段；全部界面文案与常见后端错误纳入 i18n

## 阶段 3.13：硬编码清理与双语应用名 ✅

- [x] 全量扫描前端/后端中文硬编码：会话标题改为语言无关（Rust 只传 mode），前端按 mode/app 生成标题
- [x] 剩余用户可见字符串（空状态提示、右键提示、连接提示等）全部纳入 i18n
- [x] 后端错误信息按前缀/精确匹配翻译为英文
- [x] 双语应用名（如「微信 (WeChat)」「Firefox 火狐浏览器」）按当前界面语言自动取中文或英文名；搜索同时匹配两种名称
- [x] 图标首字符与配置对话框标题同步使用当前语言的应用名

## 阶段 3.14：默认配置与应用名映射补全 ✅

- [x] 分辨率选项「本地（控制端）」置顶并设为默认（config v3→v4 迁移旧的 default 默认值）
- [x] 码率上限从 20 Mbps 提升到 100 Mbps
- [x] 英文界面下为纯中文应用名补充常用英文名映射（哔哩哔哩→Bilibili 等），双语名规则仍优先
- [x] 复核界面文案：搜索框、应用计数、刷新、镜像按钮、常用/全部应用等均走 i18n

## 阶段 3.15：异步化与启动行为 ✅

- [x] 所有含 adb/scrcpy 子进程调用的 Tauri 命令改为 `async fn` + `spawn_blocking`，刷新应用列表不再冻结 UI
- [x] 应用网格增加 `content-visibility: auto`，大量 App 时减少布局开销
- [x] 启动后固定进入设备首页，不再自动跳转到上次连接的设备页（仍保留上次设备的选中态）
- [x] 窗口默认尺寸改为 800×600（逻辑像素，由 Tauri/系统 DPI 自动适配 125% 等缩放，不写死倍率）

## 阶段 3.16：应用列表 SWR 缓存 ✅

- [x] 按设备维护内存缓存与拉取时间戳；返回再进入直接渲染缓存，不再清空列表
- [x] Rust 新增 `list_apps_cached`（读磁盘缓存，毫秒级）作为二级缓存，命中即瞬时显示
- [x] 进入即后台静默刷新（60s 节流 + 同设备并发去重）；无缓存时才显示骨架屏
- [x] 手动刷新按钮强制拉取并等待进行中的请求；后台刷新成功无感更新，失败静默保留旧列表
- [x] 后台更新时应用计数旁显示细微脉冲状态点

## 阶段 3.17：USB 设备一键开启无线调试 ✅

- [x] `adb.rs` 新增 `enable_wifi`：tcpip 5555 → 读取 wlan0 IP（回退默认路由）→ adb connect
- [x] 新命令 `enable_wifi_device`（async + spawn_blocking）
- [x] USB 设备卡片新增 📶 按钮（独立 loading 态），成功后刷新列表并 toast 显示 IP
- [x] 中英文文案与后端错误映射齐全

## 阶段 3.18–3.20：真实图标提取（已移除）❌

- 尝试过三条路线：`app_process` + DEX 调系统 `PackageManager.loadIcon()`、APK 内 `ic_launcher.png` 提取、自适应图标前景/背景图层本地合成
- 真机验证均失败：`app_process` 在设备上无任何输出（系统限制）；部分 App 的自适应图标没有 PNG 图层（XML 矢量）
- 在不往设备安装辅助 App 的约束下，没有跨 ROM 100% 可靠的方案
- 已完整移除该功能及依赖（icons.rs、icon.dex、Java 辅助程序、zip/base64/png crate、右键菜单、i18n 文案），保留「首字符 + 包名哈希色块」

## 阶段 3.21：移除 root 与降级版本，结构化错误弹窗 ✅

- [x] 移除所有 `adb root` 尝试与 scrcpy 3.0 降级方案：始终使用最新版 scrcpy
- [x] 保留其他降级：设备无 Opus 编码器时自动切 AAC，并通过 toast 明确告知用户
- [x] scrcpy 启动失败返回结构化错误（kind/summary/detail），前端弹窗给出原因说明、折叠查看日志、复制详情
- [x] ADD_TRUSTED_DISPLAY（Android 15 QPR2+ 权限限制）给出准确提示并建议改用镜像投屏
- [x] 真机验证：镜像投屏显示 AAC 降级提示；WeAppDev 扩展投屏失败显示可读弹窗

## 阶段 3.22：断开时操作配置 ✅

- [x] 三层配置新增 `lock_on_close` / `restore_backlight` / `auto_reconnect`
- [x] 断开时锁定改为应用层判断：仅当该设备**最后一个投屏会话**结束才关屏（`cmd power sleep`，旧设备用电源键）；关闭恢复背光 → `--no-cleanup`（锁定时互斥）
- [x] 自动重连：前端检测会话意外消失后按原 mode/app 重新发起投屏，手动停止不重连
- [x] 应用配置新增「断开时操作」分组及三个开关与说明文案；真机 UI 验证通过

## 阶段 4：三平台发布（进行中）

- [x] GitHub Actions 矩阵配置（windows / macos universal / linux）
- [x] 官方二进制拉取脚本（已实测拉取 scrcpy 5.0.1 + adb 35.x）
- [x] 本地完整打包验证（`npx tauri build` → MSI + NSIS，二进制资源已确认包含，启动冒烟测试通过）
- [ ] 真机联调（需插入开启 USB 调试的 Android 设备）
- [ ] 首次打 tag 验证三平台 CI 产物

## 验收标准

| 项目 | 状态 |
|------|------|
| `pnpm/npm build` 与 `cargo check` 通过 | ✅ |
| scrcpy 5.0.1 的 `--new-display / --start-app / --audio-dup / --list-apps` 参数已核对 | ✅ |
| 设备列表出现设备、投屏可启动停止、声音三态生效 | ⏳ 需真机验证 |
| 扩展投屏指定 App 可启动、版本不足有提示 | ⏳ 需真机验证 |
| 三平台 CI 产出安装包 | ⏳ 首次 tag 验证 |
