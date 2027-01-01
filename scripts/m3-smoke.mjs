// M3 单实例冒烟：茶水间大厅（身份/在线/发文本/表情/阅后即焚/建房/房间卡片/封存等待/离开）。
// 用法：node scripts/m3-smoke.mjs <输出目录> [端口=9222] [阶段=solo|create]
//   solo  ：从主页进茶水间，测大厅交互 → 创建房间 → 部署 3 架 → 封存 → 离开房间回茶水间 → 核对房间卡片 → 回主页。
//   create：从主页直接点“创建房间”，弹规则设置确认后直接建房并进入布阵（不经过茶水间）。
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/proto-m3";
const port = process.argv[3] || "9222";
const phase = process.argv[4] || "solo";
const p = await connect(port, outDir);
const log = (...a) => console.log(...a);

// ---------- 回到主页 ----------
if (await p.evaluate(`!!document.querySelector('.result-card')`)) {
  await p.clickByText("返回主页", ".result-card");
  await sleep(400);
}
if (await p.evaluate(`!!document.querySelector('.gs.lb')`)) {
  await p.clickByText("返回主页", ".lb-head");
  await sleep(500);
}
await p.waitFor(`!!document.querySelector('.mode.ready')`, 10000, "主页出现");
log("modes:", await p.evaluate(`[...document.querySelectorAll('.mode')].map(e => e.innerText.replace(/\\n+/g,'/')).join(' | ')`));
await p.shot("m3-01-menu");

// ---------- 进入茶水间 / 创建房间 ----------
const modeName = phase === "create" ? "创建房间" : "茶水间";
const clicked = await p.evaluate(`(() => { const b = [...document.querySelectorAll('.mode')].find(x => x.innerText.includes(${JSON.stringify(modeName)}) && !x.disabled); if (!b) return false; b.click(); return true; })()`);
if (!clicked) throw new Error("主页找不到可点的模式按钮: " + modeName);
await sleep(900);
if (phase === "create") {
  // 主页点“创建房间”先弹规则设置，确认后直接建房并进房（不经过茶水间页面）
  await p.waitFor(`!!document.querySelector('.setup-dialog')`, 4000, "创建房间开局设置弹窗");
  log("create setup:", await p.text(".setup-dialog .sd-head"));
  await p.shot("m3-01b-create-setup");
  if (!(await p.clickByText("创建房间 →", ".setup-dialog"))) throw new Error("开局设置弹窗里找不到“创建房间 →”按钮");
  let enter = true;
  try {
    await p.waitFor(`!!document.querySelector('.gs:not(.lb)')`, 15000, "直接创建房间并进入");
  } catch {
    enter = false;
  }
  if (!enter) {
    log("CREATE-ROOM ERR:", await p.evaluate(`document.querySelector('.lb-toast')?.innerText || document.querySelector('.lb-fatal')?.innerText || document.querySelector('.lb-veil')?.innerText || '(unknown)'`));
    await p.shot("m3-ERR-create");
    process.exit(3);
  }
  await sleep(900);
  log("room hud:", await p.evaluate(`document.querySelector('.hud')?.innerText.replace(/\\n+/g, ' | ')`));
  await p.shot("m3-04-room-host-deploy");
  await p.close();
  log("CREATE PATH OK");
  process.exit(0);
}
const entered = await p.evaluate(`!!document.querySelector('.gs.lb')`);
if (!entered) {
  log("enter lobby failed:", await p.evaluate(`document.body.innerText.slice(0, 400)`));
  await p.shot("m3-ERR-enter");
  process.exit(1);
}
let fatal = null;
try {
  await p.waitFor(`!document.querySelector('.lb-fatal')`, 8000, "大厅非致命错误");
} catch {
  fatal = await p.text(".lb-fatal");
  log("LOBBY FATAL:", fatal);
  await p.shot("m3-ERR-fatal");
  process.exit(2);
}
await p.waitFor(`!!document.querySelector('.lb-dot.on')`, 10000, "大厅在线");
log("me:", await p.text(".lb-me-info"));
log("status:", await p.text(".lb-dot"));
// 说明文字已收进 ? 帮助浮层：点开读「发现通道」再关掉
await p.evaluate(`document.querySelector('.lb-help')?.click()`);
await p.waitFor(`!!document.querySelector('.lb-helpbox')`, 3000, "帮助浮层打开");
log("lan_hint:", await p.evaluate(`[...document.querySelectorAll('.lb-helpbox .lb-helpsec p')].map(e => e.innerText).find(t => t.includes('发现通道'))`));
await p.evaluate(`document.querySelector('.lb-helpbox .sd-x')?.click()`);
await p.waitFor(`!document.querySelector('.lb-helpbox')`, 3000, "帮助浮层关闭");

// 等第二实例被发现
const t0 = Date.now();
while (Date.now() - t0 < 12000) {
  const n = await p.evaluate(`document.querySelectorAll('.lb-roster .lb-peer').length`);
  if (n > 0) break;
  await sleep(300);
}
log("roster:", await p.textAll(".lb-roster .lb-peer"));
log("roster head:", await p.text(".lb-left .lb-panel-head"));
await p.shot("m3-02-lobby");

// ---------- 发普通文本（Enter 发送） ----------
const CHAT1 = "M3 冒烟：大厅文本消息 1";
await p.typeInto(".lb-mid .lb-composer input.lb-input", CHAT1);
await p.pressEnter(".lb-mid .lb-composer input.lb-input");
await p.waitFor(`[...document.querySelectorAll('.chat-row.mine .chat-text')].some(e => e.textContent === ${JSON.stringify(CHAT1)})`, 5000, "自己的文本消息出现");
log("sent text →", await p.evaluate(`[...document.querySelectorAll('.chat-row')].slice(-1)[0].innerText.replace(/\\n+/g, ' / ')`));

// ---------- 快捷表情 ----------
if (!(await p.clickByText("[摸鱼]", ".lb-emotes"))) throw new Error("找不到表情按钮 [摸鱼]");
await p.waitFor(`[...document.querySelectorAll('.chat-row.mine .emote-label')].some(e => e.textContent.includes('摸鱼'))`, 5000, "表情消息出现");
log("sent emote →", await p.evaluate(`[...document.querySelectorAll('.chat-row')].slice(-1)[0].innerText.replace(/\\n+/g, ' / ')`));
await sleep(200);
await p.shot("m3-03-lobby-chat");

// ---------- 阅后即焚（发送方视角：永远看不到自己的原文） ----------
if (!(await p.clickByText("阅后即焚", ".lb-mid .lb-composer"))) throw new Error("找不到阅后即焚按钮");
await sleep(150);
if (!(await p.clickByText("5 秒", ".lb-secs"))) throw new Error("找不到 5 秒档");
await sleep(100);
const SECRET = "机密：老板在走廊";
await p.typeInto(".lb-mid .lb-composer input.lb-input", SECRET);
log("send btn label (burn):", await p.text(".lb-send"));
await p.clickByText("焚 🔥", ".lb-composer");
await p.waitFor(`!!document.querySelector('.chat-bubble.burn-bubble.pending')`, 5000, "阅后即焚 pending 气泡");
const pendingText = await p.text(".chat-bubble.burn-bubble.pending");
log("burn pending bubble:", pendingText);
const leaked = await p.evaluate(`document.body.innerText.includes(${JSON.stringify(SECRET)})`);
log("secret leaked in own DOM:", leaked);
if (leaked) throw new Error("发送方界面出现了自己的阅后即焚原文（不应出现）");
await p.shot("m3-03b-burn-pending");

// ---------- 创建房间（先弹规则选择，再开房） ----------
if (!(await p.evaluate(`(() => { const b = document.querySelector('.lb-create'); if (!b || b.disabled) return false; b.click(); return true; })()`))) throw new Error("找不到创建房间按钮");
await p.waitFor(`!!document.querySelector('.setup-dialog')`, 3000, "茶水间规则设置弹窗");
log("lobby setup dialog:", await p.text(".setup-dialog .sd-head"));
await p.shot("m3-03c-lobby-create-setup");
if (!(await p.clickByText("创建房间 →", ".setup-dialog"))) throw new Error("规则弹窗里找不到“创建房间 →”按钮");
let roomToastErr = null;
try {
  await p.waitFor(`!!document.querySelector('.gs:not(.lb)') || !!document.querySelector('.lb-toast.bad')`, 12000, "进入房间");
} catch (e) {
  log("CREATE ROOM FAILED:", await p.evaluate(`document.querySelector('.lb-toast')?.innerText || document.querySelector('.lb-veil')?.innerText || '(no toast)'`));
  await p.shot("m3-ERR-create");
  throw e;
}
if (await p.evaluate(`!!document.querySelector('.lb-toast.bad')`)) {
  roomToastErr = await p.text(".lb-toast.bad");
  log("CREATE ROOM ERR:", roomToastErr);
  await p.shot("m3-ERR-create");
  process.exit(3);
}
await p.waitFor(`!!document.querySelector('.gs:not(.lb)')`, 8000, "房间界面出现");
await sleep(900);
log("room hud:", await p.evaluate(`document.querySelector('.hud')?.innerText.replace(/\\n+/g, ' | ')`));
log("board cells:", await p.evaluate(`document.querySelectorAll('.board')[0]?.querySelectorAll('.cell').length`));
const code = await p.evaluate(`document.querySelector('.hud')?.innerText.match(/房号\\s*(\\d{6})/)?.[1] || ''`);
log("room code (from UI):", code);
await p.shot("m3-04-room-host-deploy");

// 若已匹配到对手且对手先封存，页面可能直接是“等待掷骰/掷骰”；此处仅当仍在部署阶段才画飞机
const deploying = await p.evaluate(`!!document.querySelector('.draw-panel') && !document.querySelector('.sealed-wait')`);
if (deploying) {
  await p.dragNose(0, 2, 2, 2);
  log("after plane 1:", await p.evaluate(`document.querySelector('.deploy-left .bc-tag')?.textContent`));
  await p.dragNose(0, 7, 3, 7);
  await p.dragNose(7, 2, 4, 2);
  log("after plane 3:", await p.evaluate(`document.querySelector('.deploy-left .bc-tag')?.textContent`));
  await sleep(250);
  await p.shot("m3-04b-room-3planes");
  if (!(await p.clickByText("封存机库"))) throw new Error("封存机库按钮不可用");
  await p.waitFor(`!!document.querySelector('.sealed-wait') || !!document.querySelector('.dice-card')`, 6000, "封存等待页或掷骰");
  await sleep(400);
  log("sealed-wait:", await p.evaluate(`document.querySelector('.sealed-wait')?.innerText.replace(/\\n+/g, ' | ') ?? '(none)'`));
  log("steps:", await p.textAll(".sw-step"));
  await p.shot("m3-05-sealed-wait");
} else {
  log("not in deploying (already sealed or in dice):", await p.evaluate(`document.querySelector('.hud')?.innerText.replace(/\\n+/g, ' | ')`));
  await p.shot("m3-05-after-deploy");
}

// ---------- 离开房间回茶水间 ----------
if (!(await p.clickByText("离开房间"))) throw new Error("找不到离开房间按钮");
await p.waitFor(`!!document.querySelector('.gs.lb')`, 6000, "回到茶水间");
await sleep(1200);
log("back in lobby, dot:", await p.text(".lb-dot"));
log("room cards in timeline:", await p.textAll(".chat-bubble.roomcard"));
log("own card in timeline (mine?):", await p.evaluate(`!!document.querySelector('.chat-row.mine .chat-bubble.roomcard')`));
await p.shot("m3-06-lobby-roomcard");

// 时间线里自己的房间卡片应显示“本机房间”，不提供加入按钮
const ownCardTag = await p.evaluate(`document.querySelector('.chat-row.mine .chat-bubble.roomcard .rc-tag')?.textContent || null`);
log("own room card tag:", ownCardTag);

// ---------- 加入自己的房间（独立弹窗；同身份应被拒或报错，记录实际行为） ----------
if (code) {
  if (!(await p.clickByText("加入房间", ".lb-actions"))) throw new Error("大厅找不到“加入房间”按钮");
  await p.waitFor(`!!document.querySelector('.join-dialog')`, 3000, "加入房间弹窗出现");
  await p.typeInto(".join-dialog .sd-input", code);
  await sleep(150);
  if (!(await p.clickByText("加入 →", ".join-dialog"))) throw new Error("加入弹窗里找不到“加入 →”按钮");
  await sleep(2500);
  const state = await p.evaluate(`({ inLobby: !!document.querySelector('.gs.lb'), inRoom: !!document.querySelector('.gs:not(.lb)'), dialogErr: document.querySelector('.join-dialog .sd-err')?.innerText || null, dialogOpen: !!document.querySelector('.join-dialog') })`);
  log("self-join result:", JSON.stringify(state));
  await p.shot("m3-07-self-join-attempt");
  if (state.inRoom) {
    // 意外进了房：离开回大厅
    await p.clickByText("离开房间");
    await p.waitFor(`!!document.querySelector('.gs.lb')`, 5000, "回到茶水间");
    await sleep(600);
  }
  if (await p.evaluate(`!!document.querySelector('.join-dialog')`)) {
    await p.evaluate(`document.querySelector('.join-dialog .sd-x')?.click()`);
    await p.waitFor(`!document.querySelector('.join-dialog')`, 3000, "关闭加入弹窗");
    await sleep(250);
  }
}

// ---------- 刷新 / 隐身 / 扫描按钮 ----------
if (await p.clickByText("刷新", ".lb-actions")) {
  await sleep(400);
  log("after refresh toast:", await p.evaluate(`document.querySelector('.lb-toast')?.innerText || '(none)'`));
}
if (await p.clickByText("隐身", ".lb-actions")) {
  await sleep(500);
  log("stealth on: btn=", await p.evaluate(`[...document.querySelectorAll('.lb-actions button')].map(b => b.innerText.replace(/\\n+/g, ' ')).join(' | ')`), "dot=", await p.text(".lb-dot"));
  if (await p.clickByText("隐身", ".lb-actions")) await sleep(400);
  log("stealth off dot:", await p.text(".lb-dot"));
}
await p.shot("m3-08-lobby-actions");

// ---------- 返回主页 ----------
if (!(await p.clickByText("返回主页", ".lb-head"))) throw new Error("找不到返回主页");
await p.waitFor(`!!document.querySelector('.mode.ready')`, 6000, "回到主页");
log("back to menu ok");
await p.shot("m3-09-back-menu");
p.close();
log("SMOKE OK");
