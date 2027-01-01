# 工位空袭

2D 像素风回合制战棋 + 局域网无服务器加密大厅“茶水间”：10×10 格纸上画三架“士”字纸飞机，轮流报格开炮，先击毁对方 3 架者胜；打开客户端即可在茶水间公聊、发房间卡片、双人联机对战。

- 技术栈：Tauri 2 + React 19 + TypeScript + Vite + PixiJS 8；Rust 工具链固定 1.100.1（见 `rust-toolchain.toml`）
- 状态与下一步：见 `PROJECT_STATE.md`
- 方案与效果图：`docs/工位空袭_设计方案_v0.3.md`（内容 v0.5）、`mockups/office-air-raid-mockup.html`（对局界面严格按这份运动原型 1280×720 实现）

## 目录

- `src/`：React 界面
  - `App.tsx` 主页（四入口：人机对战 / 创建房间 / 加入房间 / 茶水间；工号牌标题栏 `?` 帮助浮层）；`src/game/GameScreen.tsx` 对局全流程（部署 → 掷骰 → 对战 → 结算，含局内聊天条与“战报 / 茶水间”页签），`src/game/Board.tsx` 棋盘，`src/game/fx.ts` 对局内 PixiJS 特效（弹药飞行 / 太空人翻滚 + 星屑 / 3×3 连爆），`src/game/pixel.ts` 像素图标，`src/game/api.ts` 命令封装与类型
  - `src/game/LobbyScreen.tsx` 茶水间全屏页（名单 / 时间线 / 房间卡片 / 输入区 / 阅后即焚 / `?` 帮助，标题栏“加入房间 / 创建房间”按钮），`src/game/SetupDialog.tsx` 开局设置弹窗，`src/game/JoinDialog.tsx` 加入房间弹窗，`src/game/MentionInput.tsx` @ 补全输入框，`src/game/MentionPopup.tsx` + `src/game/popup.css` 被 @ 像素消息框页面，`src/game/ChatKit.tsx` 聊天与阅后即焚组件（`useBurnDesk`、`ChatRow`、`BurnRow`），`src/game/mesh.ts` 联机命令封装
  - `src/game.css` 对局与大厅样式（`.gs` 作用域），`src/styles.css` 主页样式；`src/cannonDemo.ts` 主页 PixiJS 太空人翻滚演示；`src/sprites.ts` 头像；`src/profile.ts` 本机资料
- `src-tauri/src/`：Tauri 主包。`lib.rs` 命令注册（资料读写、`ui_ready`），`session.rs` 人机会话与 `game_*` 命令，`netplay.rs` 大厅/房间与 21 个 `mesh_* / room_*` 命令及后台监督线程，`mention.rs` 被 @ 像素消息框窗口（setup 预建隐藏、被 @ 时 show、6 秒自动隐藏）与任务栏闪烁
- `src-tauri/core/`：`gws-core`，纯 Rust 规则内核（士字机几何与识别、两套伤害规则、积分、人间大炮、骰子、`Observation`、三档模拟机器人）
- `src-tauri/net/`：`gws-net`，纯 Rust 发现协议（UDP 47800 `GWS1` 的 announce / probe / reply / bye、最近同事单播重探、多播 TTL=4、按本机网卡自动推导的网段扫描、限速与隐身；Socket 复用允许同机多实例）
- `src-tauri/mesh/`：`gws-mesh`，纯 Rust 加密联机（身份指纹与 6 位安全码、SPAKE2 房号认证、Noise_XX 加密通道、大厅全互联与文本/表情/阅后即焚、2 人加密房间与对局协议）
- `scripts/measure-windows.ps1`：Windows release 启动耗时与常驻内存测量
- `scripts/measure-scenes.mjs`：M2/M3 场景性能基线（主页 / 人机部署 / 对战中 / 茶水间 的私有内存 + rAF 帧率，CDP 驱动真实窗口）
- `scripts/visual-smoke.mjs`：真实 release 窗口的人机对局冒烟（CDP 驱动 WebView2，自动打完一局并截图）
- `scripts/cdp.mjs`（CDP 工具库）、`scripts/m3-smoke.mjs`（单实例茶水间/建房冒烟）、`scripts/m3-dual.mjs`（双实例联机全链路冒烟）、`scripts/m3-mention.mjs`（开局设置弹窗 + @ 艾特 + 像素弹窗双实例冒烟）、`scripts/home-redesign.mjs`（首页无动画、右侧竖排四入口、真实日期与周一/三/五日报提醒、帮助浮层排版验证）、`scripts/lobby-buttons.mjs`（茶水间顶栏按钮尺寸与弹窗文字对比度验证）、`scripts/lobby-hover.mjs`（茶水间顶栏按钮悬停配色验证）、`scripts/dialog-redesign.mjs`（三个弹窗尺寸/字号/控件高度验证）、`scripts/home-whiteboard.mjs`（首页三栏布局与像素白板验证：160×100 细格、自由笔滑块、调色盘、保存弹窗、撤销/重做与 Ctrl+Z/Ctrl+Y 热键）、`scripts/result-shot.mjs`（结算弹窗截图验证）

## 运行（Windows，开发）

```bash
export PATH="$HOME/.cargo/bin:$PATH"
npm install
npm run tauri dev
```

## 直接体验（release）

```bash
npm run tauri build -- --no-bundle
./src-tauri/target/release/gongwei-kongxi.exe
```

**人机对战**：主页点“人机对战”进入对局（默认经典制——只有机头能击毁 + 普通·追打机器人；弹窗内可切 结构损伤制（试验玩法），机器人可选简单·盲射 / 普通·追打 / 困难·算格）。对局里：左键/按住拖拽画“士”字机（拖过一格点亮一层，落机盖章）→ `封存机库` → 掷骰 → `开始对战` → 点敌方棋盘选格、`Enter` 或右侧黄色按钮发射；按住 `CapsLock` 遮挡己方飞机；`R` 旋转、`Z`/`Backspace` 撤销；攒够 90 分（经典制 190）点弹药库“人间大炮”看太空人翻滚 + 3×3 连爆。

**茶水间与联机（需同局域网两台机器，或本机双实例）**：
- 主页点“茶水间”进入大厅：点“刷新”探测同事 → 在线名单出现对方昵称头像与 6 位安全码（双方一致即同一人）→ 输入文字回车发送、点快捷表情、点 🔥 发送阅后即焚（对方点开看到原文后 5 秒变乱码，发送方全程看不到原文，只收到“已读”回执）。
- 建房：主页“创建房间”或在茶水间点创建 → 进入房间部署页，画 3 架 → `封存机库`；同事在大厅时间线看到房间卡片，点“加入”进入同一房间 → 双方各画 3 架并封存 → 掷骰 → `开始对战` → 轮流开炮至结算；结算可“返回茶水间”或“返回主页”。
- 对局内：右侧“战报 / 茶水间”页签可切换，底部聊天条点品牌图标开合；聊天条有未读角标；🔥 在局内可选 3 / 5 / 10 秒焚毁。
- 联机房间为 2 人；房主离开则房间关闭（对方看到“对手已离开房间”卡片可返回）。

**同机双实例测试**（两个窗口各自独立身份与缓存）：

```powershell
# 窗口 A
$env:GWS_CONFIG_DIR = "C:\Users\jovkchan\WorkBuddy\2026-12-31-15-44-13\.workbuddy\tmp\m3-a"
$env:WEBVIEW2_USER_DATA_FOLDER = "C:\Users\jovkchan\WorkBuddy\2026-12-31-15-44-13\.workbuddy\tmp\wv-a"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
Start-Process D:\CODE\gongwei-kongxi\src-tauri\target\release\gongwei-kongxi.exe
# 窗口 B（另一个终端，注意先清掉上面变量再设为 B 目录；身份目录里放 profile.json）
$env:GWS_CONFIG_DIR = "C:\Users\jovkchan\WorkBuddy\2026-12-31-15-44-13\.workbuddy\tmp\m3-b"
$env:WEBVIEW2_USER_DATA_FOLDER = "C:\Users\jovkchan\WorkBuddy\2026-12-31-15-44-13\.workbuddy\tmp\wv-b"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9223"
Start-Process D:\CODE\gongwei-kongxi\src-tauri\target\release\gongwei-kongxi.exe
```

`GWS_CONFIG_DIR` 仅用于测试覆盖配置/身份/缓存目录（默认仍是 `%APPDATA%\com.gws.desktop` 与系统 WebView2 目录）。

## 测试与构建

```bash
npm run build                                                   # 前端类型检查 + 构建
cd src-tauri && cargo test --workspace                          # 应用 14 + gws-core 48 + gws-mesh 28 + gws-net 44 = 134
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p gws-core --example calibrate --release -- 3000     # 机器人校准：大招门槛扫描 + 三档两两互打
npm run tauri build -- --no-bundle                              # Windows release exe：src-tauri/target/release/gongwei-kongxi.exe（约 6.16 MB）
npm run tauri build                                             # 发布版 + 安装包（待测包体）
```

## 测量（Windows release）

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\measure-windows.ps1 `
    -Exe D:\CODE\gongwei-kongxi\src-tauri\target\release\gongwei-kongxi.exe -Runs 5 -SettleSeconds 8
```

脚本按“应用进程 + 其后代进程树”统计私有内存（WebView2 的浏览器/GPU/渲染/工具进程），并通过应用自身在 `GWS_STARTUP_LOG` 指定的临时文件里写下的 `ui_ready` 毫秒数得到“启动到可交互”。跑之前请确认没有残留的 `gongwei-kongxi` 进程。该脚本测的是启动与停在主页的空闲内存。

**M2/M3 场景基线**（`scripts/measure-scenes.mjs`）：应用带调试端口启动停在主页、窗口可见且前台后运行

```bash
node scripts/measure-scenes.mjs 9222 ui-shots/perf-m3
```

脚本自动走 主页 → 人机部署 → 对战中（含开炮窗口帧率）→ 茶水间，输出每个场景的私有内存与 rAF 帧率并写 `scene-metrics.json`。2026-12-31 深夜在本机（16 核、2048×1280 @120 Hz、release 6.16 MB）3 轮中位数：私有内存 主页 238.7 / 部署 290.7 / 对战中 331.5（6 发后 339.3）/ 茶水间 314.8 MB —— **均超 220 MB 目标**；页面 rAF 四场景与开炮窗口均约 120 fps（p95 8.5 ms，仅本机主线程节奏，不代表低端机或 GPU 耗时）。优化方向待定。

## 界面冒烟（真实 release 窗口）

先清掉残留的 `gongwei-kongxi` 进程。

**人机回归**（`scripts/visual-smoke.mjs`）：

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
Start-Process D:\CODE\gongwei-kongxi\src-tauri\target\release\gongwei-kongxi.exe
node scripts\visual-smoke.mjs                              # 默认：结构损伤制 + 追打；截图到 ui-shots\proto
GWS_SMOKE_VARIANT=classic node scripts\visual-smoke.mjs   # 经典制 + 简单·盲射（会攒分放大炮）
GWS_SMOKE_VARIANT=sharp   node scripts\visual-smoke.mjs   # 结构损伤制 + 困难·算格
GWS_SMOKE_VARIANT=cannon  node scripts\visual-smoke.mjs   # 结构损伤制 + 简单·盲射
```

**M3 单实例茶水间 / 建房**（`scripts/m3-smoke.mjs <outDir> [port] [solo|create]`）：

```powershell
node scripts\m3-smoke.mjs ui-shots\proto-m3 9222 solo      # 茶水间 → 文本/表情/阅后即焚 → 建房 → 画 3 架 → 封存 → 离开 → 房间卡片 → 自助加入提示 → 刷新/隐身 → 回主页
node scripts\m3-smoke.mjs ui-shots\proto-m3 9222 create    # 主页“创建房间”→ 规则弹窗确认 → 直接建房进部署
```

**M3 双实例全链路**（`scripts/m3-dual.mjs <outDir> <portA> <portB>`，两实例见上文“同机双实例测试”，先都停在主页）：

```powershell
node scripts\m3-dual.mjs ui-shots\proto-m3-dual 9222 9223
```

脚本流程：两端进茶水间 → 刷新互发现（核对安全码）→ 大厅文本/表情 → 大厅阅后即焚（点开/已读回执/5 秒乱码）→ A 建房 → B 点房间卡片“加入” → 双方画 3 架 → 封存互见 → **双方就绪同步 5 秒准备倒计时（Ready）→ 掷骰定格（题目 Dice）→ 自动开战 → 先手横幅（你先手/对手先手）** → 局内文本 + 未读角标 → 局内阅后即焚 → 轮流开炮至双方结算（一胜一负）→ 返回茶水间/主页。截图 `m3d-01..24`。

**@ 艾特与像素弹窗**（`scripts/m3-mention.mjs <outDir> <portA> <portB>`，两实例见上文，先都停在主页）：

```powershell
node scripts\m3-mention.mjs ui-shots\proto-m3-mention 9222 9223
```

流程：主页无平铺规则（点“人机对战/创建房间”弹开局设置并取消）→ 两端进茶水间互发现 → 输入 `@` 弹在线同事菜单（Enter 选择、鼠标点选；`@老` 过滤为空）→ 发 `@同事小王 …` → B 端高亮 + “@了你” + 大厅 toast → B 端像素消息框（内容/位置/6 秒自动关闭）→ 第二次 @ 点击弹窗关闭并聚焦主窗口 → `@同事小王2` 不触发。截图 `mention-01..07`。

## 当前已实现

- **M1**：主页（1280×720，标题“工位空袭”）；昵称/头像首次启动随机一次写入 `%APPDATA%\com.gws.desktop\profile.json`，之后只读，可“换一换”或手动改昵称；PixiJS 太空人旋转演示；`gws-core` 规则内核（48 测试）；`gws-net` 发现协议（44 测试，扫描范围按本机网卡地址自动推导，不写死 10.0，支持同机多实例端口复用）
- **M2（Windows，可玩）**：人机对战完整闭环，界面按原型 1280×720 实现（部署拖拽/描线盖章/旋转/撤销/清空/封存、`CapsLock` 遮挡、掷骰浮层、三档机器人、两套规则、积分与人间大炮、PixiJS 纸团飞行与太空人翻滚 + 星屑拖尾 + 3×3 连爆、可折叠战报/茶水间页签、结算纸卡）
- **M3（Windows 内网，已完成双实例真实窗口测试）**：
  - 加密：`gws-mesh` 身份指纹 + 6 位安全码、SPAKE2 房号认证、Noise_XX 通道（帧内容全密文）、错口令/篡改失败单测
  - 茶水间：打开即入大厅、局域网发现（`gws-net::Discovery` + 缓存重连修复 + 端口复用）、在线名单（昵称头像安全码）、公聊文本与快捷表情、阅后即焚（对方点开 5 秒后变乱码、已读回执、发送方永不见原文）、房间卡片“本机房间”标识、刷新/隐身/扫描/清缓存
  - 联机房间：主页“创建房间”弹规则框 → 直接建房进部署；主页或茶水间“加入房间”弹窗（6 位房号 + 可选 `IP[:端口]`，自动刷新发现重试）→ 直接进房；茶水间时间线房间卡片也可点“加入” → 双方部署互见“已封存” → 掷骰 → 对战 → 结算（一胜一负）→ 返回茶水间/主页；房主离开给对方“对手已离开房间”卡片
  - 对战交互：双方封存后同步 5 秒「准备倒计时」（主机发 `Ready{ms}`，两端同时开始计时，读数差 ≤ 1 秒）；倒计时归零主机掷骰并下发 `Dice`；两端骰卡定格后约 0.7 秒自动收起并飘出「你先手 / 对手先手」横幅；此后每次回合切换飘出「轮到你了 / 对手回合」；HUD 回合标签实时显示「准备 N / 你的回合 / 对手回合」
  - 局内聊天：聊天条实时收发、未读角标、🔥 阅后即焚 3/5/10 秒、与“战报”页签切换
  - 说明收敛与帮助：主页/茶水间/对局只留必要提示，成段说明收进各处 `?` 帮助浮层；@ 自动补全与被 @ 像素消息框 + 任务栏闪烁；对战墙饰条记分牌（敌我战功）+ 88px 大钟；战报区分“机头秒杀 / 机体归零”
- **未完成**：茶水间聊天区重设计（用户约定 2027-01-01 做）、内存优化（M2/M3 基线已测：对战中 331–339 MB、茶水间 315 MB，超 220 MB 目标，优化或放宽目标待定）、音效与设置/排查页（M4）、真实跨 10.x 子网多机联调、32 端压测与抓包验证、断线重连/主机迁移、聊天历史全量回填、Android（M5）、macOS（M6）
