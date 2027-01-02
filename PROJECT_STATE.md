# 工位空袭 · 项目状态记录

> 更新：2027-01-01 凌晨（**第二轮：界面说明收敛 + @ 艾特与像素弹窗 + 记分牌/大钟 + 战报击毁原因**：① 主页/茶水间/对局三个界面的说明文字全部收敛，各界面只留必要提示，成段说明收进 `?` 帮助浮层（大厅标题栏、对战 HUD、主页工号牌各一个 `?`）；② 规则/机器人选择从主页平铺改为“人机对战 / 创建房间”触发后弹开局设置；③ 茶水间 `@` 自动补全（在线同事）、被 @ 消息高亮 + “@了你”标签、大厅/对局内提示，被 @ 时弹出像素消息框窗口（预建隐藏常驻，6 秒自动消失，点击回主窗口）+ 主窗口后台时任务栏闪烁；④ 对战墙饰条：空调位换成敌我两块记分牌 + 88px 大钟；⑤ 结构损伤制“机体归零击毁”战报写明原因并补规则说明。`cargo test --workspace` **134** 通过；release exe 6,509,568 字节（2027-01-01 00:41）；真实窗口回归：`visual-smoke` default（失败局）、`m3-smoke` solo（SMOKE OK）、`m3-dual`（DUAL OK shots=37）、`m3-mention`（MENTION OK）全过） **2027-01-01 01:05 追加：创建房间 / 加入房间改为独立弹窗**（主页“创建房间”→ 规则弹窗确认后直接建房进部署；“加入房间”→ 独立弹窗输 6 位房号+可选 IP:端口，自动刷新发现并重试；茶水间移除右栏三块面板，标题栏保留两个入口按钮，时间线房间卡片点“加入”仍可进房；房主端名单变化即重发房间卡片）；`cargo test --workspace` 134；回归：m3-smoke create/solo、m3-dual（DUAL OK shots=37）、m3-mention（MENTION OK）、visual-smoke default、主页弹窗建房+加入实测 872 ms 进房全过；release exe 6,510,592 字节（01:01）） **2027-01-01 09:22 追加：首页重设计**（右上“星期几 / 哪年几月几日”占位改为真实星期 + 年月日 + 实时时钟；三栏等高面板改为「上方 工号牌｜人间大炮主视觉 + 下方一排模式操作台」，主入口“人机对战”黄色强调，去掉 M2/M3 阶段标签与底部重复页脚；删除 `game.css` 遗留 `.mode.ready` 样式避免覆盖；保留 `.mode/.ready/.home-help` 供回归脚本）。`tsc --noEmit` + release 6,510,592 字节（09:22）通过；真实窗口 `home-redesign`（HOME REDESIGN OK）、`visual-smoke default`（失败局 11 发到结算）、`m3-smoke solo`（SMOKE OK）、`m3-smoke create`（CREATE PATH OK）全过；截图 `ui-shots/home-redesign/home-01.png`） **2027-01-01 09:28 追加：茶水间顶栏按钮统一 + 弹窗按钮文字可读性**（删 `game.css` 遗留 `.gs .lb-create` 大号样式；`.lb-btn/.lb-back` 统一高 30px、12px、padding 0 10px、居中；`.sd-foot .btn` 显式深色 `rgb(26,36,48)` 覆盖 `.gs button { color: inherit }` 导致的浅底浅字）。`scripts/lobby-buttons.mjs` LOBBY BUTTONS OK（7 个顶栏按钮等高同字号、创建/加入弹窗按钮均为深色字）+ `m3-smoke solo` SMOKE OK；release 6,510,592 字节（09:28）；截图 `ui-shots/lobby-buttons/`。 **2027-01-01 10:05 追加：UI 审计 + 首页二次改版**（首页移除人间大炮动画画布与“再看一次”；改为「左侧横向工号牌 + 右侧 340px 竖排四入口（68px 高、24px 字）」；顶栏日期字号 12→24px，周一/三/五显示红底“今天要写日报”提醒块；补齐首页 `?` 帮助浮层排版；茶水间顶栏按钮分层级——主操作黄、工具深色、返回米色，中栏收进 `.lb-mid-main` 面板；新增 `docs/工位空袭_UI审计与首页改版_v0.1.md`）。验证：`tsc --noEmit` + `npm run build` + release 6,510,080 字节（10:05）；`home-redesign` HOME REDESIGN OK（无动画/右侧竖排/日报提醒/帮助排版）、`m3-smoke solo` SMOKE OK、`m3-smoke create` CREATE PATH OK；截图 `ui-shots/home-v2/`。Rust 未改，沿用 134 测试 / clippy 零警告。 **2027-01-01 10:18 追加：黄色主按钮悬停配色修复**（`.lb-btn:hover` 把黄底按钮文字也变成黄色导致悬停时看不清；新增 `.lb-btn.add:hover:not(:disabled), .lb-btn.on:hover:not(:disabled)` 加深底色 `#ffd36b` 并保持深色字 `#1a2430`）；新增 `scripts/lobby-hover.mjs`（真实鼠标悬停断言：加入/创建房间悬停字色 `rgb(26,36,48)`、底色 `rgb(255,211,107)`；工具按钮悬停黄字；移开恢复）→ LOBBY HOVER OK；release 6,510,080 字节（10:18）；截图 `ui-shots/lobby-hover/`。 **2027-01-01 10:34 追加：三个弹窗放大重排**（开局设置 540→640px、加入房间 600px；通栏标题条 + 标题 36px；标签/正文/选项/输入/底部按钮统一 24px；选项按钮 48px 高、底部按钮 52px 高、输入框 52px 高；房号输入 36px 居中大字；错误条 24px；`JoinDialog` 房号输入加 `.sd-code`）；新增 `scripts/dialog-redesign.mjs` → DIALOG REDESIGN OK；回归 `lobby-buttons` LOBBY BUTTONS OK、`m3-smoke create` CREATE PATH OK；release 6,510,592 字节（10:34）；截图 `ui-shots/dialog-redesign/`。 **2027-01-01 10:40 追加：加入房间房号改为 6 格验证码式输入**（6 个 72×64px 格子 + 透明真实 input 覆层，负责键盘/粘贴/输入法；当前格黄框闪烁光标；改数字即清除旧错误）；`dialog-redesign.mjs` 增加 6 格断言 → DIALOG REDESIGN OK；回归 `m3-smoke solo` SMOKE OK；release 6,510,592 字节（10:40）；截图 `ui-shots/otp2/`。 **2027-01-01 10:44 追加：首页三栏 + 像素白板**（工号牌收回左侧 300px 竖卡；中间新增 64×40 像素白板：细/中/粗画笔 + 橡皮、8 色色板、清空，支持拖动连续绘制、橡皮，画作存 localStorage `gws.whiteboard.v1`；右侧四入口不变）；新增 `src/game/Whiteboard.tsx`、`scripts/home-whiteboard.mjs` → HOME WHITEBOARD OK；回归 `home-redesign` HOME REDESIGN OK；release 6,512,128 字节（10:44）；截图 `ui-shots/whiteboard/`。 **2027-01-01 11:00 追加：结算弹窗「截图」**（人机/联机结算弹窗按钮行新增「截图」；Rust 命令 `shot::save_battle_shot` 用 WebView2 `CapturePreview` 抓当前窗口画面为 PNG，保存到系统「图片\工位空袭\战局_YYYYMMDD-HHMMSS.png」，重名自动加 `-2`；弹窗内显示保存路径，失败显示红条）；新增 `scripts/result-shot.mjs` → 实测胜利结算截图 1920×1080、127 KB PNG；`cargo test --workspace` 134 通过、clippy 零警告；release 6,553,600 字节（11:00，含 webview2-com/windows 截图依赖）。 **2027-01-01 11:06 修正截图内容**：点击「截图」先给结算浮层加 `.shot-hidden`（`visibility:hidden`）并等两帧 +120ms 重绘，再抓 WebView 画面，保存后恢复弹窗；保存的 PNG 现在是纯机库/棋盘整屏，无结算弹窗；提示改为“已保存战局截图（已隐藏结算弹窗）：路径”。`result-shot.mjs` 新增“弹窗恢复可见”与“中心像素非纸色”断言 → RESULT SHOT OK（1920×1080、约 131 KB）；release 6,552,576 字节（11:05）。 **2027-01-01 11:17 追加：白板紧凑改版 + 图标工具 + 一行栏 + 保存**（工号牌与模式栏各压到 212px、顶栏/内边距收紧，白板从 564×? 扩大到 792px 宽、画布 753×471；画笔粗细/橡皮改 8×8 像素 SVG 图标，工具与 8 色色板同一行 36px 高；白板标题栏新增「保存」，前端把 64×40 放大 15 倍成 960×600 白底 PNG，Rust 新命令 `shot::save_whiteboard_png`（base64 解码+PNG 校验）存到「图片\工位空袭\白板_时间.png」，面板内浮层提示路径，空白板提示“先画点什么”）；`home-whiteboard.mjs` 更新断言 → HOME WHITEBOARD OK、`home-redesign.mjs` → HOME REDESIGN OK；`cargo test --workspace` 134、clippy 零警告；release 6,560,768 字节（11:17）；截图 `ui-shots/wb3/`、保存样例 `D://jovkchan//Pictures//工位空袭//白板_20270101-111716.png`。 **2027-01-01 11:21 追加：左侧栏合并**（工号牌与模式入口收到左侧同一列 `.side-col` 216px：工牌在上、模式在下；右侧白板扩到 1020px，画布由 JS 按容器取整数倍率精确设尺寸（836×524，13× 像素格），指针坐标与像素格一一对应；保存、工具/色板一行、空白提示不变）；更新 `home-whiteboard.mjs`/`home-redesign.mjs` 断言 → HOME WHITEBOARD OK、HOME REDESIGN OK；release 6,561,280 字节（11:21）；截图 `ui-shots/wb4/`。 **2027-01-01 11:25 追加：白板细格 + 网格开关**（逻辑分辨率 64×40 → 160×100，显示 5px/格：细笔 1 格≈5px、中 2 格、粗 3 格；导出仍 960×600（6×）；工具栏新增网格图标开关，显示 160×100 淡色网格并记住偏好 `gws.whiteboard.grid`；指针映射扣掉 2px 边框；旧 64×40 本地存档按最近邻放大恢复）；`home-whiteboard.mjs` 更新断言 → HOME WHITEBOARD OK（网格开/关/再开、保存 960×600 PNG、空白提示）；release 6,561,280 字节（11:25）；截图 `ui-shots/wb5/`。 **2027-01-01 11:33 追加：自由笔滑块**（工具栏在粗笔后新增第 4 支「自由笔」图标：递大三点；点击展开滑块面板 `1–50` 格，实时显示数值与 1–50 提示，Esc/点画布外部收起；细/中/粗仍为 1/2/3 格预设；自由笔与滑块值记到 `gws.whiteboard.brush`；stamp 改单次 fillRect/clearRect 支持大笔触）；`home-whiteboard.mjs` 增加滑块 min/max/step、12 格方点像素边界、50 上限断言 → HOME WHITEBOARD OK；release 6,562,304 字节（11:31）；截图 `ui-shots/wb6/`。 **2027-01-01 11:40 追加：调色盘自定义颜色**（色板第 9 块彩虹色块「调色盘」：点开弹出像素风取色面板——208×104 饱和度/明度区 + 0–359 色相条 + 预览块 + `#RRGGBB` 十六进制输入；拖动/输入实时改当前色并关橡皮；点外部或 Esc 收起；颜色与自定义色存 `gws.whiteboard.color` / `gws.whiteboard.custom`，重启保留）；`home-whiteboard.mjs` 增加调色盘断言（9 色块、色相 240 → #5C5CFF、十六进制 #123456 → 落笔像素 RGB(18,52,86)、刷新后自定义色保持）→ HOME WHITEBOARD OK；release 6,563,328 字节（11:40）；截图 `ui-shots/wb7/`。 **2027-01-01 11:45 追加：白板保存双图**（一次存两张 960×600 PNG：`白板_{时间}_透明底.png` 无网格透明背景只留笔迹；`白板_{时间}_带网格.png` 纸色底 #fffdf4 + 每格 1px 网格线 rgba(26,36,48,0.14) + 笔迹；Rust `save_whiteboard_png` 参数改为 `plain`/`grid` 两个 dataURL，返回 `{plain, grid}`；提示条改为三行列出两条完整路径）；`home-whiteboard.mjs` 增加文件名、PNG 尺寸与 PIL 像素校验（透明底角 alpha=0、带网格角不透明/纸底/网格线/笔迹）→ HOME WHITEBOARD OK；`cargo test --workspace` 134、clippy 零警告；release 6,566,400 字节（11:45）；截图 `ui-shots/wb8/`。 **2027-01-01 11:49 追加：保存弹窗选择背景**（点「保存」→ 弹出像素风弹窗：三个复选框「带网格 / 白底 / 透明底」可多选，默认勾选带网格+透明底；每项带缩略预览与文件后缀说明；底部按钮实时显示“保存 N 张”，全不选时禁用；取消/Esc/点遮罩关闭，空白板点保存仍直接提示不弹窗；Rust `save_whiteboard_png` 改为 `exports: Vec<{kind,data}>` → 按勾选各存一张 `白板_时间_带网格/白底/透明底.png`，返回路径列表；提示条分行列出全部路径）；`home-whiteboard.mjs` 增加弹窗默认值、全不选禁用、三项全存与 PIL 像素校验（透明底透明、白底纯白无网格、带网格纸底+网格线）、取消不写文件断言 → HOME WHITEBOARD OK；`cargo test --workspace` 134、clippy 零警告；release 6,571,520 字节（11:49）；截图 `ui-shots/wb9/`。 **2027-01-01 17:24 追加：白板撤销/重做**（面板头部新增「撤销」「重做」按钮，与保存/清空同规格 26px 高 12px 字、禁用态 0.36 透明度；每完成一笔或一次清空记一步，撤销栈最多 60 步 160×100 画布快照；清空可撤销，撤销后落新笔丢弃重做栈；热键 `Ctrl+Z` 撤销、`Ctrl+Y`（及 `Ctrl+Shift+Z`）重做，焦点在输入框或保存弹窗打开时不拦截；刷新后画作保留但撤销/重做历史归零）；`home-whiteboard.mjs` 新增按钮顺序/禁用态/按钮与热键像素级断言/清空可撤销/重做栈清空/输入框不拦截/刷新归零 → HOME WHITEBOARD OK、`home-redesign` HOME REDESIGN OK；release 6,571,520 字节（17:22）；截图 `ui-shots/wb11/home-whiteboard-undo-enabled.png`、`home-whiteboard-undo-initial.png`；Rust 未改，沿用 134 测试 / clippy 零警告。

## 基本信息

- **名称**：《工位空袭》（唯一名称，不加副标题）
- **一句话玩法**：在 10×10 格纸上画三架“士”字纸飞机，掷骰抢先后后，用纸团/铅笔/便便等弹药逐格轰炸，攒满 90 分（经典制 190 分）放“人间大炮”太空人旋转炮弹，先击毁对方 3 架者胜；打开客户端即进入局域网无服务器加密“茶水间”，可公聊、表情、阅后即焚、看房间卡片加入对局。
- **目标平台**：Windows 优先 → Android → macOS
- **技术栈**：Tauri 2（tauri 2.13.1 / tauri-build 2.8.1）× React 19.1 × TypeScript 6.0 × Vite 8.4 × PixiJS 8.24；Rust 工具链固定 **1.100.1**；工作区成员 `gws-core` / `gws-net` / `gws-mesh` + 主包
- **工程根目录**：`D:\CODE\gongwei-kongxi`
- **设计文档（工作区）**：`C:\Users\jovkchan\WorkBuddy\2026-12-31-15-44-13\docs\工位空袭_设计方案_v0.3.md`（文件名沿用，内容版本 v0.5；含“开发进展”段）
- **界面基准（原型）**：`...\mockups\office-air-raid-mockup.html`（`mockup.css` / `mockup.js`）与 `...\mockups\out\{battle,deploy,lobby,mobile}.png`，逻辑画布 **1280×720**

## 当前可运行状态

| 项                                                                  | 状态                 | 证据                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |             |              |
| ------------------------------------------------------------------ | ------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------- | ------------ |
| 前端类型检查与构建（`npx tsc --noEmit`、`npm run build`）                      | 已通过                | `index-CXchVTL6.js` 523.27 kB（>500 kB 提示为既有警告）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |             |              |
| Rust 工作区测试（`cargo test --workspace`，在 `src-tauri/` 下）              | 已通过                | 共 **134** 个：应用层 14 + `gws-core` 48（单元 28 + 规则集成 14 + 模拟护栏 6）+ `gws-mesh` 28（单元 18 + lobby 6 + room 4）+ `gws-net` 44（单元 30 + 集成 14）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |             |              |
| Rust 静态检查（`cargo clippy --workspace --all-targets -- -D warnings`） | 已通过                | 零警告                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |             |              |
| Windows release 构建（`npm run tauri build -- --no-bundle`）           | 已通过                | `src-tauri\target\release\gongwei-kongxi.exe`，**6,572,032 字节 ≈ 6.27 MB**（2027-01-01 20:15，含说明收敛、@ 弹窗、记分牌与大钟、建房/加房独立弹窗、首页二次改版（无动画/右侧四入口/日报提醒）、茶水间顶栏分层与中栏面板化、白板 160×100+网格+自由笔+调色盘+保存弹窗+撤销重做）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |             |              |
| Windows release 启动耗时                                               | 已通过（M1 空壳页数据，未复测）  | 窗口出现中位数 143 ms、可交互中位数 1462 ms（`ui_ready`，M1 空壳页读数）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |             |              |
| **M2/M3 场景性能基线**（内存 + rAF 帧率）                                      | 已通过测量；**内存超目标**    | 脚本 `scripts/measure-scenes.mjs`（CDP 驱动真实 release 窗口，3 轮独立启动取中位数；内存为应用+WebView2 后代进程树私有内存，PowerShell 统计；帧率为页面 `requestAnimationFrame` 5 s 采样）。本机：16 核，屏 2048×1280 @120 Hz，dpr 1.5，窗口 1280×720 CSS。**私有内存中位数**：主页 238.7 MB（248.9/238.7/236.0）→ 部署 290.7 MB（300.2/290.7/287.7）→ 对战中 331.5 MB（339.1/331.5/298.7，首回合后空闲）→ 6 发后 339.3 MB（361.9/339.3/329.9）→ 茶水间 314.8 MB（326.6/312.0/314.8）；应用进程仅 8.6–9.6 MB，进程数恒为 7。**rAF 帧率**：主页 119.8–119.9、部署 119.8–120.0、对战中 119.8–119.9（run1 有 1 帧 16.6 ms，其余 max ≤ 8.8 ms）、茶水间 120.1；开炮窗口 1.4 s 为 119.4/119.8/119.8（169 帧，p95 8.5 ms）。数据 `ui-shots/perf-m3/scene-metrics.json`、`r2/`、`r3/`，截图 `perf-01..05`。**说明**：仅本机 16 核 + 120 Hz 可见前台窗口的主线程 rAF 节奏，不代表低端机/GPU 耗时；未单独测大炮 0.95 s 翻滚 + 3×3 连爆窗口与后台节流 |             |              |
| 人机对战完整闭环（部署 / 掷骰 / 对战 / 结算 / 再来一局）                                 | 已通过                | M2 已完成；本轮最终二进制回归 `scripts/visual-smoke.mjs`：`default` 结构制+追打 → 失败局（21 发）、`classic` 经典制+盲射 → 胜利局（49 发，含纸团飞行截图）、`cannon` 结构制+盲射 → 失败局（31 发）；截图 \`ui-shots\reg-default                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | reg-classic | reg-cannon\` |
| 联机全链路（双实例真实窗口）                                                     | 已通过                | `scripts/m3-dual.mjs`（`DUAL OK shots=37`）：A/B 两实例进茶水间 → 刷新互发现并核对安全码 6 位一致 → 大厅文本/表情 → 大厅阅后即焚（B 点开 reading → A 收 `viewed` 回执且 A 全程未见原文 → 5 秒后 `burnt` 乱码，原文不在 DOM，A 同步 burnt）→ A 建房 → B 见房间卡片加入 → 两端 HUD 互显昵称+安全码 → 双方各画 3 架 → 互见“对手已封存” → 掷骰文案互斥 → 开始对战无红字 → 局内文本 + 未读角标 +1/归零 → 局内阅后即焚 → 轮流开炮至双方结算一胜一负 → A 返回茶水间仍在、B 返回主页。截图 `ui-shots\proto-m3-dual\m3d-01..24`                                                                                                                                                                                                                                                                                                                                                                       |             |              |
| 茶水间单实例与建房（solo / create 入口）                                        | 已通过                | `scripts/m3-smoke.mjs <out> <port> solo`: 主页“茶水间”→ `.lb-dot.on`/昵称头像/局域网提示/名单 → 文本（Enter）→ 表情 → 阅后即焚 5 秒 pending 且自身 DOM 无原文 → 建房进房 → 画 3 架 → 封存三步 → 离开房间回大厅 → 房间卡片（`.lb-room.mine`“本机房间”）→ 自助加入自己房间提示 → 隐身/刷新 → 返回主页；`... create`：主页“创建房间”直接建房进房（`CREATE PATH OK`）；截图 `ui-shots\proto-m3\`                                                                                                                                                                                                                                                                                                                                                                                                                                             |             |              |
| 联机边界：加入后房主离开                                                       | 已通过（手工脚本核验）        | B 加入后 A 离开，B 端出现离开卡“离 开 / 对局中断 / 对手已离开房间 / 房主已关闭房间 / 返回茶水间 / 返回主页”（`ui-shots\proto-m3\m3-15-b-left-card.png`）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |             |              |
| 对局界面按原型还原（部署 / 掷骰 / 对战 / 结算）                                       | 已通过（M2 已核对，本轮未改布局） | `ui-shots\proto\`、`proto-classic\`、`proto-sharp\`、`proto-cannon\`、`proto-reg\`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |             |              |
| 交互细节（CapsLock 遮挡己方飞机、选格回显、战报色块、弹药/大招进度）                            | 已通过（M2）            | `ui-shots\proto\07-capslock-hidden.png` 等                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |             |              |
| 对局界面 / 大厅 / 房间目视走查（人工审美 / 全分辨率 / 缩放 / 高 DPI）                       | 未执行                | 仅由自动化截图核对；需用户亲自看一遍提出观感意见                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |             |              |
| 真实跨 10.x 子网联调（公司两台设备）                                              | 未执行                | 本机在家仅 WLAN `192.168.1.224`；需用户在公司两台设备上实测                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |             |              |
| 32 端大厅压测 / 抓包验证                                                    | 未执行                | `m3-dual` 仅 2 端；抓包需 Wireshark 环境，密文由 Noise 单元测试保证                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |             |              |
| 断线重连（30 秒恢复）/ 主机迁移                                                 | 未执行                | 当前未实现 `resumeToken`；连接断开后房间结束、回到茶水间                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |             |              |

## 本轮改动（2026-12-31 深夜 · M3 联机 + 加密大厅茶水间）

1. **新 crate `gws-mesh`**（`src-tauri/mesh/`，纯 Rust，26 测试）—— `src/{lib,id,proto,secure,room,lobby}.rs`；`tests/{lobby,room}.rs`
   - `id.rs`：`Identity`（ed25519 身份、`fp4_of` 4 位指纹）、`safety_code().display()` 6 位数字安全码。
   - `secure.rs`：SPAKE2 房号口令认证 + Noise_XX 加密通道，ws 帧内容全为密文（无 TLS，但应用层端到端加密）。
   - `lobby.rs`：`Lobby` 大厅全互联（相互发现后建立加密连接、好友名单与安全码、文本/表情、阅后即焚 `EMOTES / BURN_SECS = 5`、`LobbyEvent`、乱码池）；大厅消息不落盘。
   - `room.rs`：`Room`（房主，`host / host_deploy / host_fire / state / view / take_events / shutdown`、`reset_for_new_client` 保留房主布局）、`RoomClient`、`RoomEvent::{ClientJoined, DeployAck, DeployError, OpponentDeployed, Dice{a,b,first}, Shot, FireErr, Left}`、`SeatView`、`seat_view(&Game, side)`、`norm_side / norm_report`；2 人房间（房主 + 1 加入者），规则由房主创建时指定。
   - 测试：17 单元（握手/口令错误/安全码/篡改必失败/burn 不进历史/倒计时/TTL/满员等）+ 5 lobby 集成 + 4 room 集成。
2. **Tauri 应用层 `src-tauri/src/netplay.rs`**（应用 crate 增至 14 测试）—— `NetStore / NetInner / Run / SupCmd / supervisor`、21 个命令：
   - 大厅与发现：`mesh_start / mesh_poll / mesh_stop / mesh_send_chat / mesh_send_burn / mesh_open_burn / mesh_burn_done / mesh_refresh / mesh_probe / mesh_set_stealth / mesh_scan_now / mesh_clear_peers`
   - 房间：`room_create / room_join / room_poll / room_leave / room_place / room_undo / room_clear / room_seal / room_fire`
   - `mesh_start`：`Lobby::start(port:0)`、`EngineConfig::lan`、`cfg.cache_path = mesh-peers.json`、`identity.key`；后台监督线程 `supervisor` 收到 `NetEvent::Peer(rec)` 即 `lobby.dial(&rec.node_id, SocketAddr::new(rec.addr.ip(), rec.lobby_port))` 并 `SetConnected`；每 1500 ms 对 `lobby.known_addrs()` 重拨；每 45 s 推房间卡片（`ROOM_CARD_EVERY`）。
   - `resolve_room_addr`：从茶水间房间卡片解析房号地址，也可手输 `IP[:端口]`；本机房间给出明确提示。
   - 单测（`net_inner_requires_start_and_valid_nick` 等）：含房主部署阶段轮询不覆盖暂存布局的断言。
3. **前端**
   - `src/game/mesh.ts`：`gws-mesh / netplay` 命令封装与类型。
   - `src/game/ChatKit.tsx`：`useBurnDesk`、`ChatAvatar`、`ChatRow`、`BurnRow`（`.chat-row[.mine]`、`.chat-bubble.roomcard`、`.burn-bubble.<phase>`，阶段 `locked/pending/viewed/reading/burning/burnt/expired`）。
   - `src/game/LobbyScreen.tsx`（646 行）：茶水间全屏页（`.gs.lb`）：头部状态点/本机资料/动作按钮（刷新、隐身、扫描、清缓存、返回）、在线名单（昵称头像安全码）、时间线（文本、表情、房间卡片“本机房间”标识、阅后即焚气泡倒计时与乱码）、输入区（文本 + 表情 + 🔥 阅后即焚）、创建/加入入口。
   - `src/App.tsx`：主页四个模式按钮（人机对战 M2 / 创建房间 M3 / 加入房间 M3 / 茶水间 M3），`go: "game" | "create" | "join" | "lobby"`。
   - `src/game/GameScreen.tsx`：点亮局内聊天条与右侧“战报 / 茶水间”页签（联机时实时收发、未读角标、🔥 阅后即焚 3/5/10 秒）；部署阶段显示“对手已封存”与安全码；人机模式下茶水间入口文案改为说明性提示（非 M3 占位徽章）。
   - `src/game.css`：大厅样式 `.lb-*`（约 2920–3120 行区间）与收件桌/阅后即焚动画。
4. **本轮测试暴露并修复的真实缺陷**（全部有复跑证据）
   - P1 **第二实例大厅启动失败**（`os error 10048`，两实例同绑 `0.0.0.0:47800`，Windows 默认独占）→ `gws-net/src/engine.rs` 新增 `bind_discovery`：`cfg.lan && port != 0` 时用 `socket2` 设 `SO_REUSEADDR` 再绑定；`gws-net` 测试全绿，node dgram（`reuseAddr:true`）验证同端口多套接字可收组播/广播，两实例互相发现。
   - P1 **房主部署时已画飞机被清空**（250 ms `room_poll` 把暂存布局覆盖为空局）→ `netplay.rs` `poll_room` 房主分支在 `staging` 存在且 `Deploying && !sealed` 时返回 `seat_view(stg, 0)` 并带上 `enemy_sealed`；单测补断言。
   - P1 **加入者部署时已画飞机被清空**（`client.view()` 服务器尚无本机布局）→ `poll_room` 加入者分支同样以 `staging` 视野覆盖，`staging` 仅在离开部署或已封存时清空。
   - P1 **联机对局误触发“还没有开始对局”红字**（机器人回合 effect 只看 `view.turn === BOT`，联机对手回合也去调 `game_bot_move`）→ `GameScreen.tsx` 加 `isOnline` 守卫并改依赖数组 `[view, isOnline]`；`m3-dual` 加断言红字为空。
   - P1 **对方看不到“对手已封存”** → `GameScreen.tsx` `nowLabel` 增 `view.enemy_sealed ? "对手已封存"`，HUD `hp-sub` 附注；`m3-dual` 改为断言页面含“对手已封存”。
   - P1 **两实例重启后互发现失败（缓存挡住重连）**：`mesh-peers.json` 已含对方且公告内容一致 → `changed=false` 不通知 → supervisor 不拨号 → `gws-net/src/engine.rs` `learn_peer` 通知条件改为 `changed || always_notify || !self.connected.contains(&rec.addr)`；新增集成测试 `cached_peer_reannounce_notifies_until_connected`（缓存命中未连上仍通知 → `SetConnected(true)` 后不再通知 → `SetConnected(false)` 后恢复通知）；双实例不清缓存复测成功。
   - P2 **自助加入自己房间提示不准确**（原提示“房主当前不在茶水间在线名单里”）→ `resolve_room_addr` 判 `card.mine` 返回“这是本机创建的房间：把房号告诉同事，让对方从茶水间加入即可”。
   - 测试设施：`GWS_CONFIG_DIR` 环境变量可覆盖配置/身份/缓存目录（`lib.rs` `profile_path` 与 `netplay.rs` `app_dir` 同一逻辑），供同机双实例；`WEBVIEW2_USER_DATA_FOLDER` 分开两个 WebView2 用户目录。
5. **冒烟脚本**
   - `scripts/cdp.mjs`（新建）：CDP 小工具库（连接、求值、截图、鼠标、按文本/选择器点击、拖拽机头 `dragNose`、React 受控输入 `typeInto`、等待）。
   - `scripts/m3-smoke.mjs`（新建）：单实例茶水间/建房/离开/房间卡片冒烟，`solo | create` 两条路径。
   - `scripts/m3-dual.mjs`（新建）：双实例全链路（大厅 → 房间 → 对局 → 局内聊天/阅后即焚 → 结算）。
   - `scripts/visual-smoke.mjs` 保持可用（人机回归）。

## 本轮改动（2027-01-01 凌晨 · 说明收敛 + @ 艾特弹窗 + 记分牌/大钟）

1. **界面说明收敛（用户要求：界面文字太多，说明收进“点一下看”的地方）**
   - 主页 `src/App.tsx`：去掉标题副文案、工号牌“首次启动随机生成…”与存储路径行（移入帮助）、中栏“PixiJS v8 渲染自检”标签 / 演示说明 / “PixiJS · WebGL · 220 粒子池”、右栏“M3 联机已接入”标签与“开局设置 / M3 已接入”长块、模式按钮下的四行描述（只留“名称 · 阶段”）、底部隐私长句；**工号牌标题栏加 `?` 帮助按钮**（浮层：玩法 / 模式 / 本机资料与隐私，含路径）。`src/styles.css` 加 `.home-help*`。
   - 茶水间 `src/game/LobbyScreen.tsx`：标题副文案换成 **`?` 帮助按钮**（浮层四节：在线与发现 / 搜不到人·跨网段 / 房间与安全码 / 隐私与阅后即焚）；删除在线空态长句、手动探测说明、整块“搜不到人？”、创建房间与加入房间面板提示、公共时间线副文案、房间空态长句、输入区提示与占位符全面缩短（占位“说点什么…（@ 艾特别人，Enter 发送）”“写一条阅后即焚…（Enter 发送）”）。
   - 对战区 `src/game/GameScreen.tsx`：HUD 右侧（返回/离开按钮旁）加 **`?` 帮助按钮**（浮层：布阵 / 规则 / 操作 / 联机与隐私）；部署 HUD“3 架士字机 · 每架 10 格”→“部署阶段 · 3 架”；删除开局系统战报规则行；布阵面板去掉 `.dp-sub` 副标题、轴说明缩成“机头方向：↑ 朝上（R 旋转）”、三步说明缩短、规则行只留规则名；底部提示压成一句（“画满 3 架封存机库，机器人同步布阵后掷骰。”）；战报/茶水间空态与结算注脚缩短。
   - 帮助浮层样式 `.lb-help / .lb-helpveil / .lb-helpbox / .lb-helpsec` 在 `src/game.css`，三个界面共用。
2. **@ 艾特（茶水间）**
   - `gws-mesh/src/proto.rs`：`mentions_nick(text, nick)`（前后不能紧贴文字/数字，支持 `@名字` 独立或带标点/空格）。
   - `gws-mesh/src/lobby.rs`：收到 `@自己` 的普通文本时写 `Mention` 队列（`take_mentions`，上限 `MENTIONS_CAP`）并推 `LobbyEvent::Mention`；自己发的不提醒、自己 @ 自己也不提醒。测试 18 单元 + 6 lobby。 
   - `src-tauri/src/mention.rs`（新文件）：`MentionPop` 状态、`MentionPayload`、`mention_popup_data / mention_popup_close / mention_popup_click` 命令；`ensure_popup` 在 `lib.rs` 的 `.setup()` 里**预建隐藏弹窗窗口**（标签 `mention-pop`，无边框/置顶/不进任务栏/不抢焦点/右下角工作区，`window.__GWS_POPUP__ = true`）；`notify` 由 supervisor 线程经 `run_on_main_thread` 派发到主线程 → 已有弹窗则 `place_popup + show + emit("mention:update")`，并让主窗口 `request_user_attention(Critical)`（主窗口获得焦点时 `on_window_event` 取消）；`close_popup` 只隐藏不销毁（复用）。
   - `src-tauri/src/netplay.rs`：`MentionHook`、supervisor 循环 `for m in lobby.take_mentions() { mention_hook(&m) }`、`mesh_start` 设置 hook、`mesh_stop` 调 `close_popup`。
   - `src-tauri/capabilities/default.json`：`windows: ["main", "mention-pop"]`。
   - 前端 `src/game/MentionInput.tsx`（输入 `@` 弹出在线同事菜单，↑↓/Enter/Esc + 点击选择）、`src/game/MentionPopup.tsx`（弹窗页：事件 + 400ms 轮询 `mention_popup_data` 兜底、6 秒倒计时 `mention_popup_close`、点击 `mention_popup_click`）、`src/game/popup.css`、`src/main.tsx`；`ChatKit.tsx` `ChatRow` 加 `myNick` → `mention-me` 高亮 + “@了你”标签；`LobbyScreen.tsx` 用 `MentionInput` 并向误输入自我 @ 给 toast；`GameScreen.tsx` 局内聊天条同样接入，`mention:update` 触发 `mentionToast` 点击跳到茶水间页签。
3. **开局设置弹窗**：`src/game/SetupDialog.tsx`（人机 = 规则 + 机器人；房间 = 规则）；主页“人机对战 / 创建房间”点击后弹；茶水间“创建房间”按钮也弹同一弹窗；脚本 `visual-smoke/m3-smoke/m3-dual/measure-scenes` 相应改为“点按钮 → 弹窗确认”。
4. **记分牌与大钟**：墙饰条高 96px（原 72）；空调铭牌换成“我方战功 / 机器人·对方战功”两块记分牌（36px 数字 + 上限）；挂钟从 50px 换 88px（`clockSvg` 放大），旁边只留时间；`boards / side / deploy-left / draw-panel / deploy-stage` 的 top 从 72→100。
5. **击毁原因透明化**：结构损伤制下机身 −2、机翼/尾翼 −1，机体值 3 归零同样判击毁（规则本身，D5 属机翼/机身累计）。战报区分 `X 击毁·机头秒杀` 与 `X 击毁·机体归零`；部署面板规则行/帮助里写明。核心规则未改。
6. **测试与脚本**
   - `scripts/cdp.mjs`：`connect()` 改为遍历目标并用 `window.__GWS_POPUP__` 跳过隐藏弹窗页；导出 `send`；新增 `pages/attach`。
   - `scripts/visual-smoke.mjs` 改为复用 `cdp.mjs`（跳过弹窗页）。
   - `scripts/m3-mention.mjs`（新建）：双实例 主页弹窗设置 / `@` 菜单键盘与鼠标选择 / 被 @ 高亮与 toast / 弹窗内容与 6 秒自动关闭（弹窗页自测 6007 ms）/ 点击弹窗回主窗口 / `@同事小王2` 负向检查；收尾 `process.exit(0)`。
   - `scripts/m3-smoke.mjs`：`lan_hint` 改为先点开 `?` 帮助再读；`scripts/m3-dual.mjs`、`measure-scenes.mjs` 适配设置弹窗。
   - **辅助脚本**：`scripts/measure-scenes.mjs`（性能基线，已适配弹窗与新的目标查找）。

## 本轮改动（2027-01-01 01:05 · 建房/加房改独立弹窗）

1. `src/game/JoinDialog.tsx`（新建）：加入房间独立弹窗（6 位房号 + 可选 房主 IP:端口，Enter 提交，错误显示在弹窗内 `.sd-err`，关闭/取消，Esc）。主页与茶水间共用；`src/game/SetupDialog.tsx` 新增 `error` 展示与建房忙态，房间说明改为“把 6 位房号（和 IP:端口）告诉对方，对方点加入房间输入”。
2. `src/App.tsx`：主页“创建房间”→ `SetupDialog("room")` → 确认后 `meshStart → roomCreate → 直接进房间部署`（不经过茶水间页面）；“加入房间”→ `JoinDialog` → `meshStart → roomJoin`（找不到房间卡片时自动 `meshRefresh` + 最多 10 次×700 ms 重试）；`LobbyMode`/`lobbyMode` 状态移除，房间返回只设 `screen`。
3. `src/game/LobbyScreen.tsx`：移除右侧三块面板（创建房间 / 加入房间 / 茶水间里的房间）与 `.lb-right`、`rooms` 列表；标题栏 `.lb-actions` 新增 `加入房间`、`创建房间`（`.lb-create` 保留类名）两个按钮，分别弹出 `JoinDialog` 与 `SetupDialog`；`initialMode` 自动建房分支删除；时间线房间卡片 `.chat-bubble.roomcard .rc-join` 仍可直接加入（`joinRoom(code)`）。`.lb-grid` 改两列（`296px minmax(0,1fr)`）；新增 `.sd-field/.sd-input/.sd-err` 与 `.lb-btn.add` 样式。
4. **后上线即可按房号加入**：`lobby.rs` 新增 `Lobby::online_peers()`；`netplay.rs` supervisor 每 400 ms 检查在线人数，名单变化即清 `last_card_key` 让房主立即重发房间卡片（不再等 45 s 周期）；`resolve_room_addr` 错误文案改为“没找到这个房号的房间：确认房号，或填房主 IP:端口”。
5. 脚本：`m3-smoke.mjs` create 路径改为确认后直接进房；solo 自助加入改建 `加入房间` 弹窗并断言 `.sd-err`；`m3-dual.mjs` B 改点时间线房间卡片 `.rc-join` 加入；`visual-smoke/m3-mention` 不变。
6. 验证：`cargo test --workspace` 134、`clippy -D warnings` 零警告、`tsc --noEmit` 通过；真实窗口：`CREATE PATH OK`、`SMOKE OK`、`DUAL OK shots=37`、`MENTION OK`、`visual-smoke default`（失败局 21 发到结算）、主页弹窗 A 建房 → B 从主页“加入房间”输入房号 **872 ms 进房**、双方安全码一致。截图 `ui-shots/dialog-final/`（主页创建弹窗、加入弹窗、新大厅两栏、大厅加入弹窗、B 进房）、`create-final/`、`smoke-final2/`、`dual-final2/`、`mention-final2/`、`reg-final2/`。

## 本轮改动（2027-01-01 09:22 · 首页重设计）

1. **真实台历**：`src/App.tsx` 新增 `WEEKDAYS / clockOf(now)` 与 10 秒刷新定时器；右上两个 chip 从写死的“星期几 / 哪年几月几日”改为真实「星期五」+「2027年1月1日 09:22」（黄色星期、深色日期时间，随系统时钟更新）。
2. **布局重排**：三栏等高面板（左右栏大片空白）改为两层——上层 `.desk`＝「工号牌 296px｜人间大炮主视觉（画布按容器等比放大，`object-fit: contain`）」，下层 `.mode-deck`＝四个横向模式操作台卡片（01 人机对战 / 02 创建房间 / 03 加入房间 / 04 茶水间），主入口 `.mode.hero` 黄色底强调；去掉 `· M2 / · M3` 开发阶段标签与重复页脚；“再看一次”移到演示面板标题栏。
3. **样式归口**：`src/styles.css` 重写首页样式（`.desk/.id-card/.demo-panel/.stage-body/.replay-btn/.mode-deck/.deck-body/.mode.hero/.mode-no/.mode-name`）；删除 `src/game.css` 遗留的 `.mode.ready / .mode.ready:hover`（原给所有模式按钮加黄边，会与新版冲突）。
4. **保留兼容**：`.mode` / `.mode.ready` / `.home-help` / `.chip` 类名与按钮文案不变，`visual-smoke / m3-smoke / m3-dual / m3-mention` 无需修改即可继续运行。
5. **验证**：`tsc --noEmit` + `npm run build` + `npm run tauri -- build --no-bundle` 通过；新建 `scripts/home-redesign.mjs`（断言真实星期/年月日与本机一致、无占位文字与 M2/M3 标签、4 个入口、帮助浮层与开局设置接线）；真实窗口 `HOME REDESIGN OK`、`visual-smoke default`（失败局 11 发到结算）、`m3-smoke solo`（SMOKE OK）、`m3-smoke create`（CREATE PATH OK）。截图 `ui-shots/home-redesign/home-01.png`、`home-02-help.png`、`home-03-setup.png`、`smoke/`、`create/`、`visual/`。

## 本轮改动（2027-01-01 09:28 · 茶水间顶栏按钮统一与弹窗文字可读性）

1. **顶栏按钮大小统一**：`game.css` 删除遗留的 `.gs .lb-create` 大号样式（24px、额外 padding/shadow，令“创建房间”比其余按钮大一圈；`.lb-create` 类名保留供脚本定位）；`.gs .lb-btn` 与 `.gs .lb-back` 统一 `height: 30px; font-size: 12px; padding: 0 10px; display: inline-flex; align-items/justify-content: center`，`.lb-back` 去 `margin-left: 4px`，`.lb-actions` gap 6→8px。顶部 7 个按钮实测全部 30px 高、12px 字号。
2. **弹窗按钮文字对比度**：根因是 `.gs button { color: inherit; }` 覆盖了 `.btn` 的深色 `color: var(--ink)`，使 `.sd-foot .btn` 继承 `.setup-dialog` 的浅色 `#d5e4d8`，落在米白/黄底上难以辨认；在 `.sd-foot .btn, .sd-foot .btn.ghost` 显式指定 `color: #1a2430`。创建房间 / 加入房间弹窗的「取消」「创建房间 →」「加入 →」均恢复深色字。
3. **验证**：新建 `scripts/lobby-buttons.mjs`（断言顶栏按钮等高同字号、两个弹窗按钮文字为 `rgb(26,36,48)`）→ `LOBBY BUTTONS OK`；回归 `m3-smoke solo` → `SMOKE OK`；`tsc --noEmit` + release 6,510,592 字节（09:28）。截图 `ui-shots/lobby-buttons/lobby-head.png`、`create-dialog.png`、`join-dialog.png`、`smoke/`。Rust 未改，沿用 134 测试 / clippy 零警告。

## 关键文件

- **Rust 规则内核** `src-tauri/core/`（`gws-core`，纯 Rust）：`src/{pos,plane,game,sim,rng}.rs`（`sim.rs` 含三档机器人 `Blind / Chase / Sharp`）；`tests/{game_rules,sim_calibration}.rs`；`examples/calibrate.rs`
- **Rust 发现协议** `src-tauri/net/`（`gws-net`）：`src/{wire,limit,cache,scan,iface,engine}.rs`；`tests/discovery.rs`（含 `cached_peer_reannounce_notifies_until_connected`）；`examples/probe_demo.rs`
- **Rust 加密联机** `src-tauri/mesh/`（`gws-mesh`）：`src/{lib,id,proto,secure,room,lobby}.rs`；`tests/{lobby,room}.rs`
- **主包**：`src-tauri/src/lib.rs`（`load_profile / save_profile / ui_ready / mark_process_start` + 命令注册；`GWS_CONFIG_DIR` 覆盖）、`src-tauri/src/session.rs`（人机会话与 `game_*` 命令）、`src-tauri/src/netplay.rs`（大厅/房间与 21 个 `mesh_* / room_*` 命令、`supervisor`）、`src-tauri/src/main.rs`
- **前端**：`src/main.tsx`、`src/App.tsx`、`src/styles.css`、`src/game.css`、`src/game/{api.ts,Board.tsx,GameScreen.tsx,fx.ts,pixel.ts,mesh.ts,ChatKit.tsx,LobbyScreen.tsx}`、`src/sprites.ts`、`src/profile.ts`、`src/cannonDemo.ts`
- **脚本**：`scripts/measure-windows.ps1`（启动/空闲内存）、`scripts/measure-scenes.mjs`（M2/M3 四场景内存 + rAF 帧率基线）、`scripts/visual-smoke.mjs`、`scripts/cdp.mjs`、`scripts/m3-smoke.mjs`、`scripts/m3-dual.mjs`、`scripts/m3-mention.mjs`、`scripts/home-redesign.mjs`（首页无动画/右侧竖排入口/真实日期与周一三五日报提醒/帮助排版/弹窗验证）、`scripts/lobby-buttons.mjs`（茶水间顶栏按钮尺寸与弹窗文字对比度验证）、`scripts/lobby-hover.mjs`（茶水间顶栏按钮悬停配色验证）、`scripts/dialog-redesign.mjs`（三个弹窗宽度/字号/控件高度与截图验证）、`scripts/home-whiteboard.mjs`（首页三栏布局与像素白板画笔/颜色/橡皮/持久化验证）、`scripts/result-shot.mjs`（结算弹窗截图按钮与 PNG 保存验证）
- **截图证据**：`C:\Users\jovkchan\WorkBuddy\2026-12-31-15-44-13\ui-shots\proto-m3-dual\`（`m3d-01..24`，双实例全链路）、`...\ui-shots\proto-m3\`（`m3-01..16`，单实例/建房/离开卡）、`...\ui-shots\perf-m3\`（`scene-metrics.json`、`r2/`、`r3/`、`perf-01..05.png`，性能基线）、`...\ui-shots\reg-default|reg-classic|reg-cannon\`（人机回归）、`...\ui-shots\proto*\`（M2 对局界面）
- **构建产物**：`src-tauri\target\release\gongwei-kongxi.exe`（6,510,080 字节 ≈ 6.21 MB，2027-01-01 10:05）


## 已知问题（按优先级）

- **P2（性能，已测基线，优化方向待决定）**：目标 220 MB（WebView2 多进程底噪为主，非 JS 堆）。最终 release 实测（3 轮中位数）：主页 238.7 MB（+19）、部署 290.7 MB（+71）、对战中 331.5–339.3 MB（+112–119）、茶水间 314.8 MB（+95）——**对局界面比主页多约 90–100 MB**（疑为棋盘 DOM + 1280×720 PixiJS fx 画布 + 战报/侧栏常驻节点，尚未定位），大厅比主页多约 76 MB（疑为大厅 DOM 与聊天组件常驻，尚未定位）。帧率本机 120 Hz 屏四场景约 120 fps。用户已决定“内存之后优化”；下一步需决定：先定位对局 +95 MB 来源做优化，或把 Windows 内存目标放宽到 ≤ 340 MB 并记录偏差。
- **P2（体验，待实测确认）**：部署描线/盖章动画、PixiJS 特效时长与震屏、大厅与聊天布局只经自动化截图确认，**手感与观感未经真人试玩**；`prefers-reduced-motion` 分支未在真机验证；`m3d-05-b-burn-reading.png` 左列文字截断的观感待用户确认。
- **P2（平衡，待试玩）**：Sharp 极强（结构制对 Chase 胜率 98.2%，平均 15 次行动结束），经典制一局太短攒不到 190 分几乎不放炮（属后续调参）。
- **P2（联机范围限制，如实记录，非本轮缺陷）**：
  - 弹窗 WebView 为隐藏常驻实例（启动即创建，被 @ 才 show），约多占一个渲染进程内存（未单测）；
  - ws 无 TLS，但帧内容全部为 Noise 密文（应用层端到端加密）；未做证书固定。
  - 端口：大厅 WS 17900–17999、房间 17890–17999（与设计稿部分注释的 17890..=17899 不一致，以代码与 `wire.rs` 常量为准）。
  - 阅后即焚本轮只支持文本/表情；`burn_secs` 由发送方选（局内 3/5/10 秒，大厅固定 5 秒），未读 TTL 固定 1 小时且前端不提供选择；发送方看不到自己发的阅后即焚原文；烧毁只在本机生效不广播（两端各自倒计时后变乱码）。
  - 房间仅 2 人；加入方地址默认从茶水间房间卡片解析，也可手输 `IP[:端口]`；`mesh_scan_now` 用 `auto_scan_ranges_now(256)`。
  - 未实现断线重连 `resumeToken` / 主机迁移；房主离开即房间结束。
  - 聊天历史仅本机会话 内保留，新加入者看不到加入前的历史回填（全量回填未做）。
- **P3**：`ui-shots\default\`、`ui-shots\classic\` 为上一版自创布局的旧截图，可忽略；设计文档文件名仍为 `_v0.3.md`。
- **未验证**：真实跨 10.x 子网 / 多机 / 防火墙放行；32 端压测；抓包验证；M2/M3 内存与帧率；真人试玩手感；Android、macOS。

## 下一项工作

1. **茶水间聊天区重新设计（用户指定明天 2027-01-01 做）**：现为三栏（在线/时间线/房间）+ 输入区；设想重点：消息流主次、房间卡片样式、输入区与阅后即焚状态、@ 提及的呈现合并到新方案中。
2. **M2/M3 内存优化方向（待决定）**：基线已测（见上）。可先查对局界面为何比主页多约 90–100 MB（fx 画布是否有重复/可缩小分辨率、战报 DOM 是否设上限、隐藏的茶水间页签 DOM、棋盘 200 格节点与事件绑定），再决定优化或把 Windows 目标放宽至 ≤ 340 MB 并记录偏差。
3. **用户过目与试玩**：跑 release exe 看一遍新主页（四个入口 + `?`）→ 茶水间（双实例才有互聊、@ 弹窗）→ 建房/加入 → 对局（新记分牌与大钟、战报“机体归零”）→ 结算，提出观感与手感意见逐项修正。
4. **M4 音效与设置**：弹药/命中/大招音效、静音与减少闪烁选项、排查页（探测范围、主动探测、诊断）。
5. **需用户配合**：两台公司设备（不同 10.x 网段）实测单播可达与双人整局；32 端/抓包环境；Android 真机型号与 Mac 构建机情况。

## 本轮验收条件与达成

- `gws-mesh` 加密大厅与房间（Noise_XX + SPAKE2、安全码一致、错口令拒绝、篡改必失败、阅后即焚 5 秒双端乱码、房间 2 人整局）：**已达成**（26 测试）。
- Tauri 接线（`netplay.rs` 21 命令 + 监督线程 + `gws-net::Discovery`）：**已达成**（应用层 14 测试）。
- 前端点亮茶水间大厅、房间卡片、建房/加入、局内聊天条与“战报 / 茶水间”页签、阅后即焚：**已达成**（LobbyScreen/ChatKit/GameScreen 接线，无禁用占位）。
- 真实 release 双实例全链路：**已达成**（`m3-dual` DUAL OK shots=37；安全码一致、双端阅后即焚、封存互见、掷骰互斥、无红字、局内未读角标、结算一胜一负）。
- 单实例茶水间/建房/离开卡/边界：**已达成**（`m3-smoke` solo/create、`m3-15-b-left-card.png`）。
- 人机回归：**已达成**（`visual-smoke` default/classic/cannon 均到结算）。
- `cargo test --workspace`（132）、`clippy -D warnings`、`tsc --noEmit`、`npm run build`、release exe：**已通过**。
- M2/M3 场景性能基线（内存 + rAF 帧率，3 轮）：**已执行**（主页 238.7 / 部署 290.7 / 对战中 331.5–339.3 / 茶水间 314.8 MB，超 220 MB 目标；四场景 rAF 约 120 fps）。
- 真实跨子网联调、32 端压测、抓包验证、断线重连/主机迁移、低端机/GPU/大炮窗口帧率、真人试玩：**未执行**。

**第二轮（2027-01-01 凌晨）**：
- 主页不再平铺规则/机器人；点“人机对战”弹（规则+机器人），点“创建房间”弹（规则），取消留在主页：**已通过**（`m3-mention` 检查 `hasSetupRow=false / segsOnHome=0`，弹窗段读到 5 个/2 个选项）。
- 茶水间 `@` 自动补全、被 @ 高亮、toast、像素弹窗（内容/位置/6 秒自动关/点击回主窗口/负向检查）：**已通过**（`m3-mention` MENTION OK，弹窗页自测关闭 6007 ms）。
- 记分牌 + 88px 大钟：**已通过**（`reg-final/05-battle.png`、`battle-clean-01-deploy.png`）。
- 战报“X 击毁·机体归零”与规则提示：**已通过**（`dual-final` 战报尾行含“X 击毁·机体归零 +20”）。
- 三个界面说明收敛 + `?` 帮助浮层：**已通过**（截图 `ui-shots/home-clean/*.png`；主页帮助 3 节、茶水间帮助 4 节、对局帮助 4 节；`lb-fine` 数量 0）。
- 回归：`visual-smoke default`（失败局 20 发到结算）、`m3-smoke solo`（SMOKE OK）、`m3-dual`（DUAL OK shots=37）、`m3-mention`（MENTION OK）、`cargo test --workspace` **134**、`clippy -D warnings` 零警告、`tsc --noEmit` **已通过**。
- 茶水间聊天区重排/重设计：**未执行（用户约定 2027-01-01 做，本轮先按用户要求重设计首页）**；M4 音效/设置/排查页、Android、macOS、公司跨网段联调：**未执行**。

**第三轮（2027-01-01 09:22 · 首页重设计）**：
- 真实星期/年月日/时钟（不再显示占位文字）与两层布局（上方工号牌｜大炮主视觉 + 下方模式操作台、主入口强调、无 M2/M3 标签）：**已通过**（`home-redesign` HOME REDESIGN OK，截图 `ui-shots/home-redesign/home-01.png`）。
- 回归：`visual-smoke default`（失败局 11 发到结算）、`m3-smoke solo`（SMOKE OK）、`m3-smoke create`（CREATE PATH OK）、`tsc --noEmit`、`npm run build`、release exe 6,510,592 字节：**已通过**。Rust 代码本轮未改，沿用 134 测试 / clippy 零警告的验证结论。

**第四轮（2027-01-01 09:28 · 茶水间顶栏按钮与弹窗文字）**：
- 顶栏 7 个按钮统一 30px 高、12px 字号；创建/加入弹窗按钮文字恢复深色 `rgb(26,36,48)`：**已通过**（`lobby-buttons` LOBBY BUTTONS OK，截图 `ui-shots/lobby-buttons/`）。
- 回归 `m3-smoke solo`（SMOKE OK）、`tsc --noEmit`、release 6,510,592 字节（09:28）：**已通过**。说明：测试期间出现一次 WebView 主窗口偶发消失（只剩隐藏弹窗页），重启实例后回归全过，未复现，记录备查。

**第五轮（2027-01-01 10:05 · UI 审计 + 首页二次改版）**：
- 首页：移除 `人间大炮 · 太空人旋转` 动画画布与“再看一次”；横向工号牌（头像 176px + 昵称 48px）+ 右侧 `340px` 竖排四入口（每枚 295×68px、24px 字、主入口黄底）；顶栏日期 24px 实历，周一/三/五出现红底“今天要写日报”块；帮助浮层补齐 24/12px 排版：**已通过**（`home-redesign` HOME REDESIGN OK，截图 `ui-shots/home-v2/home-01.png`、`home-02-help.png`、`home-03-setup.png`）。
- 茶水间：顶栏按钮层级（主操作黄 / 工具深色 / 返回米色）、中栏收进 `.lb-mid-main` 面板：**已通过**（`m3-smoke solo` SMOKE OK、`m3-smoke create` CREATE PATH OK，截图 `ui-shots/home-v2/smoke/`）。聊天区主体结构仍待专项重设计（见 UI 审计文档 §3.2）。
- 回归：`tsc --noEmit`、`npm run build`、release exe 6,510,080 字节（10:05）：**已通过**。Rust 未改，沿用 134 测试 / clippy 零警告。

## 2027-01-01 20:16 · 默认玩法回到经典制（指向制落选）

- 决策：用户否决「指向制」（箭头把机头候选压到机身 3 格 / 机翼 4 格 / 尾翼 2 格，连续 2–3 发必解，太明显）；在开发出新玩法之前，默认玩法回到**经典制**（只有机头能击毁），结构损伤制降级为**试验玩法**，破防制 / 连击制只留在 `target/rule-sim/` 实验副本，不进正式代码。
- 前端：`src/App.tsx` 默认 `useState<Ruleset>("classic")`；`SetupDialog` 规则选项改为「经典制（默认）→ 结构损伤制（试验）」，描述加“默认玩法 / 试验玩法”前缀；`GameScreen` 布阵部位表与战报图例按规则切换文案（经典制显示“轻伤印记 / 重伤印记”，不再出现 −1/−2）；主页帮助文本同步。
- 文档：`docs/工位空袭_新玩法研究_指向制_v0.1.md` 追加 §9 结论（指向制不落地 + 候选数依据）；`README.md` 默认玩法说明同步；`scripts/dialog-redesign.mjs` 改为断言默认选中「经典制 + 普通·追打」并反向验证切到结构损伤制；新增 `scripts/classic-default.mjs`。
- 验证：`cargo test --workspace` 134 通过（Rust 仅改注释）；`tsc --noEmit` 通过；release `gongwei-kongxi.exe` 6,572,032 字节（2027-01-01 20:15）；真实窗口 `classic-default` CLASSIC DEFAULT OK（弹窗默认经典制、布阵面板「经典制」、部位说明“轻伤印记/重伤印记”无 −1/−2）、`dialog-redesign` DIALOG REDESIGN OK、`home-redesign` HOME REDESIGN OK；截图 `ui-shots/wb12/`。
- 待定：经典制暂沿用旧积分表（轻伤 +5 / 重伤 +10 / 击毁 +20，憋屈分 +2/+5/+10；大招门槛 190、上限 240、3×3），《积分重设计》待与新玩法一并决定。

## 2027-01-01 22:16 · 对战交互优化：同步准备倒计时 + 先手公布 + 回合提示

- 需求：双方都进入对战后应有 5 秒同步倒计时；双方状态互通（已就绪/等待）；倒计时结束屏幕飘出「先手」（另一端为等待）；谁该出手都要提示。
- 核心（`src-tauri/core/src/game.rs`）：`Phase` 增加 `Ready`；`Game::seal` 双方都封存后进入 `Ready`（原 `Rolling`），新增 `Game::begin_roll()`（Ready→Rolling）；`session.rs` 人机封存后直接 `begin_roll()`（无倒计时）；`sim.rs` / `game_rules.rs` / `proto.rs` / 内部测试辅助同步走 `begin_roll()`。
- 联机（`src-tauri/mesh/src/room.rs`）：`READY_MS = 5000`；`HostShared` 新增 `ready_started: AtomicBool`；`maybe_start` 改为进入准备倒计时——发 `RoomMsg::Ready{ms}` + `RoomEvent::Ready{ms}`，起 `gws-room-ready` 线程等 5000ms 后 `begin_roll()` + 掷骰（平手自动重掷）+ 推 `Dice`（归一化视角）；`client_loop` 拆出 `drop_client_after_disconnect`；`reader_loop` 处理 `Ready` 事件；`proto.rs` 新增 `RoomMsg::Ready{ms}`；`RoomEvent::Ready{ms}`；新增集成测试 `both_ready_triggers_synchronized_countdown_before_dice`（倒计时中仍 Ready、无 Dice；归零后两端 Playing）。
- 前端（`src/game/GameScreen.tsx`、`src/game/mesh.ts`、`src/game/api.ts`、`src/game.css`）：
  - `Phase` 增加 `"ready"`；`RoomEvent` 增加 `ready`；联机收到 `Ready` 即弹出居中「双方已就绪」倒计时浮层（`.ready-card`：大数字 `5→1` + 像素进度条 + 副标），HUD 同步显示「准备 · 倒计时 / 准备 N」；
  - 倒计时归零主机发 `Dice`：两端骰卡翻滚定格后约 0.7s 自动收起（无需点“开始对战”），同时飘出「你先手 / 对手先手」横幅（`.turn-banner`，3000ms）；人机保留“开始对战”按钮；
  - 回合切换（`actions:turn` 变化）飘「轮到你了 / {对手}回合」；
  - `styles` 新增 `.ready-card/.rd-count/.rd-bar/.rd-timer/.turn-banner`。
- 验证：`cargo test --workspace` 135 通过（含新增联机倒计时测试）；`cargo clippy --workspace --all-targets -- -D warnings` 零警告；`tsc --noEmit` + `npm run build` 通过；真实双机（Windows 测试实例 + 安卓平板）`wb17`：两端 Ready 出现差 < 50ms、倒计时读数逐秒一致（5·4·3·2·1）、倒计时约 5.0s、两端骰卡同时出现、自动收起后横幅互补（A「你先手」/ W「对手先手」）、开炮后回合提示（A「轮到你了」/ W「工位005回合」）；截图 `ui-shots/wb17/`；release `gongwei-kongxi.exe` 6,579,200 字节（22:14）、Android debug APK 319,304,370 字节（22:14）。
- 备忘：Android debug APK 走 CI 构建（.github/workflows/build.yml）尚未推送本轮改动；GitHub Actions 第一次多端构建结果：Windows success / Android success（修 setup-android@v3→v4 后），macOS 仍在排队（free minutes 限制）。

## 2027-01-01 23:52 · 积分改版 1/2/10（删憋屈分）+ 对战交互完善

- 用户新要求（插队）：积分采用「轻伤 +1 / 重伤 +2 / 击毁 +10」、删除憋屈分。
  - `gws-core/src/game.rs`：`GAIN_LIGHT=(1,0) / GAIN_HEAVY=(2,0) / GAIN_DESTROY=(10,0)`；`CANNON_COST=24`、`SCORE_CAP=36`（结构损伤制）；`CLASSIC_CANNON_COST=36`、`CLASSIC_SCORE_CAP=66`；`defender_gain` 字段保留但恒 0（兼容旧协议）。
  - 测试同步：`game_rules.rs`（新增 `driver_at_cost` 夹具；3×3/空大炮断言改为不变量+一致性）、`sim_calibration.rs`（门槛 24/36 与放宽的大招频率区间）、`lib.rs`（`CANNON_COST==24`）、`proto.rs`/`room.rs`/`netplay.rs` 测试、`net/examples` 与 `net/tests` 的 `RoomAdvert` 构造。
  - 设计文档 `docs/工位空袭_设计方案_v0.3.md` §5.5 与摘要改为 v0.6（1/2/10、24/36、无憋屈分）；`docs/工位空袭_积分重设计_v0.1.md` 头注“已部分落地（大炮形状仍 3×3，十字 5 格未实施）”。前端文案（帮助/弹药悬停/规则弹窗）同步。
- 对战交互完善（同轮交付）：
  - `RoomMsg::HostReady{view}`：房主先封存时加入者立刻看到「对手已准备 ✓」（`RoomEvent::OpponentDeployed`）；`Hud/步骤条` 文案统一“已准备”；部署阶段 targetHint 引导“对手已准备，等你封存机库 / 双方已就绪，准备开始！”。
  - 联机骰子从“静默自动掷”改为「掷骰子」手动触发（双方各点一次，骰卡显示双方状态；定格后 ~0.7s 自动收起并飘「你先手 / 对手先手」并自动进对战）。
  - 「轮到谁」：`.gs.my-turn` 根类名 → HUD 回合条金黄脉冲 + `▶ 轮到你了`，`.gs.opp-turn` → `对手思考中…`；敌方棋盘呼吸边框；回合切换飘屏 `轮到你了 ▶ / {对手} 回合`。
  - 茶水间房间卡片带双方准备标记：`RoomAdvert` 增 `host_ready/guest_ready`（serde default 兼容旧包）；卡片段落 7 段 `code:port:players:capacity:ruleset:hr:gr`（向后兼容 5 段）；`ChatKit` 渲染 `.rc-ready`（“双方已准备/房主已准备/等待准备”）。
  - 准备倒计时浮层改为圆形环 + 大数字 + 双方玩家状态。
- 验证：`cargo test --workspace` 135 全绿（core 28+14+6、mesh 18+6+5、net 30+14、app 14）；`clippy --workspace --all-targets -- -D warnings` 零警告；`tsc --noEmit` + `npm run build` 通过；Windows release `gongwei-kongxi.exe` 6,585,344 字节（23:50）；已推送 `1ffd8e4` 触发 CI（run 53162005892，排队中）。本轮双机真机测（Windows+Android）因时间/网络未重跑，待下步实测。

## 2027-01-02 01:10 · 真机验证（Android 平板 + Windows）与「双方各点一次掷骰子」补全

- 用户要求：改完后真机验证（平板在线），GitHub 按终端类型编译并下载测试 Android 与 Windows。
- 发现并修复的缺陷：
  1. **规则弹窗/布阵说明仍写旧门槛**（结构损伤制「90/99」、经典制「190/240」）。`src/game/SetupDialog.tsx`（RULESET_DESC）与 `src/game/GameScreen.tsx`（lb-helpsec）改为结构损伤制 24/36、经典制 36/66（与 `CANNON_COST/SCORE_CAP/CLASSIC_CANNON_COST/CLASSIC_SCORE_CAP` 一致）。
  2. **「双方各点一次掷骰子」此前是空的**：`RoomMsg::RollDice` 只是占位、`roll_dice_now` 在倒计时归零后自动掷完。改为真实流程：
     - `proto.rs`：`RoomMsg::RollDice { mine }`、新增 `RoomMsg::DiceWait { host_rolled, guest_rolled }`；`RoomEvent` 新增 `DiceWait { mine, opp }`。
     - `room.rs`：`HostState` 增 `dice_armed/dice_host_rolled/dice_guest_rolled`；倒计时归零调用 `arm_dice`（`begin_roll` + 给加入者发摆桌 `Dice{0,0,first:2}` 与 `DiceWait{false,false}`，房主端 push 摆桌 `Dice{first:2}`）；`host_roll`/`guest_roll` 记录并广播状态，**两端都掷完**才 `reveal_dice`（平手重掷、归一化视角）；`reader_loop` 处理 `RollDice` 与 `DiceWait`；`Room::host_roll()` / `RoomClient::roll_dice()` 公开方法。
     - `netplay.rs`：`NetStore::roll_dice()` + Tauri 命令 `room_roll`（`lib.rs` 注册）；`mesh.ts` 增 `roomRoll()` 与 `dice_wait` 事件类型。
     - `GameScreen.tsx`：`armOnlineDice()`（摆桌，等双方掷）与 `runOnlineDice()`（揭晓后翻滚定格）；`rollOnlineDice()` 改为调用 `roomRoll` 并处理事件；`diceOppArmed` 状态栏（对手已掷 · 等你 / 等待对方…）；骰卡主/副/按钮文案与底部说明改为“双方各点一次才翻牌”。
     - `tests/room.rs`：新增 `arm_and_roll_dice` 辅助；三个旧测试改走新流程；`both_ready_triggers_synchronized_countdown_before_dice` 断言摆桌 `Dice{first:2}`、只有一方掷时不揭晓、双方各掷后揭晓同一对骰子且两端先手相反，并断言房主端也收到 `DiceWait{mine:true,opp:false}`。
  3. **房主端收不到对方已掷的状态**（双机实测发现）：`host_roll`/`guest_roll` 原先只给加入者发 `DiceWait`，房主端自己的 `st.events` 没 push，导致房主看不到“对方已掷”。已补上两处 `st.events.push(RoomEvent::DiceWait {..})`。
  4. **「对手已准备」飘屏盖住准备倒计时卡**（截图发现叠层）：`case "ready"` 里先清掉现有横幅（清 timer + `setBanner(null)`）再升起倒计时卡。
  5. CI 推送插曲：代理 504 时改用 GitHub API 上传 blob 建 commit 推了远端，但上传的是本地 CRLF 文件造成 `room.rs`/`room.rs` 测试 1880 行换行伪差异；已本地转 LF 并用 `--force-with-lease` 重写为干净历史（`2600f35 → 85cd2bd → 53a089f`）。
- 验证：
  - `cargo test --workspace` 135 通过（14 个 test binary 全 ok）；`cargo clippy --workspace --all-targets -- -D warnings` 零警告；`tsc --noEmit` + `npm run build` 通过。
  - CI run `53166293955`（`2600f35`）三平台 success（Windows / Android / macOS universal）。
  - CI run `53170029316`（`53a089f`）：Android success、Windows success、macOS 排队中（免费额度）。
  - CI run `53170849165`（`0325cf6`，仅文档改动）：Android success、Windows success、macOS 仍在排队（免费额度）。上一轮含全部代码的 `53166293955`（`2600f35`）macOS universal 已 success。
  - **真机双机实测 `wb18` 全部通过**（Windows 测试实例 9224 + 安卓平板 9333，均装最新构建）：
    - 发现：`discovery 0: W peers=1, A peers=1`；
    - 房间卡片：`202785 / 1/2 人 · 经典制 / 等待准备 / 加入`；
    - W 先封存 → A 在 **209ms** 内看到「对手已准备」飘屏 + HUD「对手已准备 ✓」，W 端不误报（步骤②“对手布阵中…”）；
    - A 封存 → 两端 `Ready` 卡**同一时刻 174ms** 出现，读数均为 5，圆形环 `.rc-ring` + 双方「已就绪 ✓」；
    - 骰卡摆桌：两端「掷骰子 ▶」+「等你掷骰… / 等你先掷」，骰面「— 点」未揭晓；
    - W 先掷 → A 端显示「终结者 已掷 · 等你」，点数未揭晓；A 再掷 → 两端同时翻牌，横幅互补（A「你先手」/ W「对手先手」），**2.9s** 后骰卡自动收起；
    - 对战：A `.my-turn` + HUD `▶ 轮到你了`，W `.opp-turn` + `对手思考中…`；弹药栏「再攒 36 分点亮大炮 · 战功 0 : 0」；
    - 回合推进：翻转后 W `.my-turn`、飘屏「轮到你了 ▶」。
  - 截图 19 张：`ui-shots/wb18/wb18-01..13-*.png`；`wb18-07-a-ready.png` 复查确认叠层已消失。
  - CI 产物下载验证：Windows `gongwei-kongxi.exe` 6,592,000 字节 + `_x64-setup.exe` 2,802,628 + `_x64_en-US.msi` 3,641,344（启动后页面 `http://tauri.localhost/`，弹窗默认「经典制」且描述为 36/66、切结构损伤制为 24/36 —— `CI WINDOWS EXE SMOKE OK`）；Android `app-universal-debug.apk` 152,185,929 / 152,172,377 字节已卸载重装到平板并跑完整双机；上一轮 macOS universal `GongweiKongxi_0.1.0_universal.dmg` 6,682,467 + `GongweiKongxi.app.zip` 6,577,598 已下载（未在 Mac 上实跑）。
  - 本地 release `src-tauri/target/release/gongwei-kongxi.exe` 6,597,120 字节（2027-01-02 01:00，`npm run tauri build -- --no-bundle`；安装包因代理下载 wix 失败由 CI 产出）。
- 备注：CI 的 debug APK 与本地构建 keystore 不同，覆盖安装需先卸载旧包（测试机上每次 CI 更新 APK 都需 `adb uninstall com.gws.desktop`）；Android 默认昵称每次重装会重新生成（本轮为「摸鱼达人」「周六下午」「工位003」）。

## 2027-01-02 08:20 · CapsLock 隐藏修正（命中印记仍显示 + 截图恢复完整棋盘）

- 用户反馈：对战中按 CapsLock 隐藏己方飞机后，对方命中的位置也屏幕全空看不见；要求“对方击中哪里都要显示”，并且结算截图时若处于隐藏状态，截图里要显示完整棋盘。
- 根因：`GameScreen.tsx` 的 `ownCells` useMemo 里 `if (hideOwn) return arr;` 在构建数组时**先于** `view.my_marks` 写入就返回了空数组，把对方命中印记（`!` 轻伤 / `O` 重伤 / `X` 击毁 / `?` 空）和来袭/闪格特效一起吞掉。
- 修复：
  1. `ownCells`：只在 `!hideOwn` 时写入己方飞机本体（`view.my_planes`），`view.my_marks` 永远写入 → 隐藏时棋盘仍显示所有命中印记，只是不显示飞机轮廓/编号。
  2. `onSaveShot`：截图前若 `hideOwn` 为 true，先 `setHideOwn(false)` 让棋盘完整渲染（同时保持 `setShotHidden(true)` 隐藏结算弹窗），等两帧+120ms 后抓图；`finally` 里恢复 `setHideOwn(true)`（截完回到隐藏状态）。
- 验证（`scripts/hide-marks.mjs`，新增）：
  - 本机 release exe（`hide-marks` 9224）：`HIDE MARKS OK` — 机器人命中后 `marks=3, plane=30`；按 CapsLock 后 `plane=0, marks=3`（印记保留、棋盘不全空）；再按恢复 `plane=30`；结算时仍隐藏（`plane=0`）；点截图保存 PNG（战局_20270102-080037.png，195,470 字节）；**截图文件里己方棋盘完整显示 3 架飞机**（PIL 采样暖色像素 36.5%）；截完恢复隐藏（`plane=0`）。
  - CI 构建的 Windows exe（`win4/gongwei-kongxi.exe` 6,592,000 字节，run 53220101908 commit 2b60945，9225）：`HIDE MARKS OK` — `marks=3, plane=30 → 隐藏 plane=0, marks=3 → 显示 plane=30 → 截图（战局_20270102-081619.png 201,095 字节）→ 截后 plane=0`；截图目视确认己方机库 3 架完整显示、结算弹窗已隐藏。
  - 截图文件：`D:/jovkchan/Pictures/工位空袭/战局_20270102-080037.png`（本机 release）、`战局_20270102-081619.png`（CI exe）。
- 构建/CI：`npm run build` + `npm run tauri build -- --no-bundle` 通过；已推送 `2b60945`，CI run `53220101908` **三平台全部 success**（Windows 9,586,843 / macOS universal 13,261,804 / Android 42,129,230 字节），产物已下载（`win4`、`macos4`、`android5`）。
- 限制：Android 平板当前不在 adb/网络（`adb devices` 空、192.168.1.8 ping 不通），本轮未重装 Android APK；待平板重新在线后 `adb uninstall com.gws.desktop` + 安装 `android5/app-universal-debug.apk`（152,172,441 字节）即可。

## 2027-01-02 08:28 · CI 收尾确认

- CI run `53221992801`（`75b0dea`，仅 PROJECT_STATE 文档改动）：Windows / macOS / Android **三平台全部 success**。
- 修复代码的 CI run `53220101908`（`2b60945`）此前也已三平台 success。
- 安卓平板仍离线（`adb devices` 空、192.168.1.8 ping 不通），Android 端 APK 尚未重装实测；等平板上线后 `adb uninstall com.gws.desktop` → `adb install android5/app-universal-debug.apk`（152,172,441 字节）。

## 2027-01-02 09:12 · 结算卡「复盘」按钮（缩小为小图标后看棋盘/战报再展开）

- 需求：对战结束的结算卡不再只能关闭——点「复盘」后缩小为一个「复盘」小图标，可以看对战界面、翻战报进行复盘；点图标再展开结算卡。
- 实现（`src/game/GameScreen.tsx`、`src/game.css`）：
  - 新增 `resultMin` 状态（进入新局/换局时重置 false）。
  - 结算卡按钮组改为 **2×2 网格**（`.mr-btns` 从 flex 改 grid，2 列）：人机 / 联机都是第一行「再来一局 / 复盘」（联机「返回茶水间 / 复盘」）、第二行「返回主页 / 截图」；「复盘」按钮紧跟主按钮（用户要求「再来一局后面，复盘」）。
  - 点「复盘」→ `overlay.minimized`（遮罩背景透明 + `pointer-events: none` + 结算卡 `display:none`），棋盘/战报/弹药库可见可滚动；角落出现 `.result-mini`「胜/败 + 复盘」小图标（z-index 70），**放在 HUD 下方、右侧栏上方那块 248×96 空白带**（`top: 74px; right: 20px`），不遮挡棋盘/弹药库/发射按钮/HUD 按钮。
  - 点小图标 → `setResultMin(false)` 回到结算卡。
  - 截图按钮仍在结算卡上（展开时才可见），与 `shotHidden` 逻辑不冲突。
- 验证（`scripts/result-review.mjs`，新增；本机 release exe 9224）：
  - 结算卡按钮 = `['再来一局','复盘','返回主页','截图']`，两列网格（188.6px 188.6px），两行各 2 个按钮、不溢出。
  - 点「复盘」：`minimized=true`、`pointer-events:none`、背景 `rgba(0,0,0,0)`、卡片 `display:none`、角落图标 `胜 复盘` 82×34 @ (1178,75) z=70；棋盘/战报可见、战报可滚动（`scrollTop` 到 1436 / 1703）。
  - 遮挡检查：`ammo/fire/boards/hudChat/help/exit/score/target` 全部 `false`（不遮挡任何区域）。
  - 点图标：结算卡恢复（430×415）、图标消失。
  - 截图：`ui-shots/result-review/review-01-result-card.png`（4 按钮 2×2）、`review-02-minimized.png`（复盘态：棋盘/战报/图标）、`review-03-reopened.png`。
  - 结果：`RESULT REVIEW OK`。
- 未验证：联机结算分支的「返回茶水间 / 复盘 / 返回主页 / 截图」 2×2 布局未双机实测（结构与人机分支相同，仅按钮文案不同）；Android 平板离线未重装实测。

## 2027-01-02 09:22 · 战报很多时把「当前目标 / 图例」挤扁（看不到）修复

- 用户反馈：战报条目多的时候会顶到上面的内容、看不到（截图显示「当前目标 / TARGET」文字被裁、「图例」只露半截，战报行被挤到页签上方）。
- 根因：右侧栏 `.side` 是纵向 flex 容器；`.tabs-card` 为 `flex: 1 1 auto` 且内容很高（scrollHeight 1703），而 `.target-card`、`.legend-card.slim` 用的是默认 `flex: 0 1 auto`（允许收缩）→ flex 布局把「当前目标」从 50px 压到 20px、「图例」从 55px 压到 22px，内容溢出裁切。
- 修复（`src/game.css`）：`.target-card`、`.legend-card.slim` 加 `flex: 0 0 auto`；`.tabs-card` 保持 `flex: 1 1 auto; min-height: 0; overflow: hidden`、`.bt-body` 内部 `overflow-y: auto` 自己滚动。
- 验证（`scripts/result-review.mjs` 增加「右侧栏适配」断言；本机 release exe 9224，结算后 80 条战报）：
  - `target`: h=57, scrollHeight=51 == clientHeight=51（不再被压扁）；`legend`: h=68, sh=62 == ch=62；`tabs` h=241；`btBody` ch=195、sh=1703 可滚动。
  - `RESULT REVIEW OK`；截图 `ui-shots/result-review/review-02-minimized.png` 目视确认「当前目标 / 图例 / 战报 / 弹药库」完整显示，战报在自身区域内滚动。

## 2027-01-02 09:58 · GitHub Release v0.1.0（三端客户端下载）

- 打标签 `v0.1.0`（指向 `22fe668`）推送 → 触发 CI run `53231629620`：Windows / macOS（universal） / Android / release **全部 success**。
- Release 已发布（非 draft、非 prerelease）：https://github.com/jovkchan/planeguesser/releases/tag/v0.1.0
  - Windows：`GongweiKongxi_0.1.0_x64-setup.exe`（2,802,667 B，NSIS 安装包）、`GongweiKongxi_0.1.0_x64_en-US.msi`（3,637,248 B）、`gongwei-kongxi.exe`（6,590,976 B，免安装）
  - macOS（Intel+Apple Silicon 通用）：`GongweiKongxi_0.1.0_universal.dmg`（6,688,481 B）、`GongweiKongxi.app.zip`（6,583,761 B）
  - Android（arm64-v8a）：`app-universal-debug.apk`（152,172,585 B，debug 签名可侧载）
- 用 Releases API 更新了正文：各平台下载对照表、安装指引（含 macOS 未签名 `xattr` 处理）、本版特性、已知限制。
- 后续发版：修改 `package.json` / `src-tauri/tauri.conf.json` 版本号 → 提交 → `git tag -a vX.Y.Z -m "..."` → `git push origin vX.Y.Z`，CI 自动构建三端并挂到 Release。
