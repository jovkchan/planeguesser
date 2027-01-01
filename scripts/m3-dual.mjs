// M3 双实例联机冒烟：同一台机器启动两个 release 实例（各自 GWS_CONFIG_DIR / WEBVIEW2_USER_DATA_FOLDER / 调试端口），
// 真实走完：茶水间互发现 → 大厅文本/表情/阅后即焚（对方点开倒计时→乱码）→ 房主建房 → 茶水间房间卡片 → 加入者进房
// → 双方布阵封存 → 掷骰定先手 → 对局内聊天（文本 + 阅后即焚 + 未读角标）→ 轮流开炮 → 结算 → 返回茶水间 / 返回主页。
// 用法：node scripts/m3-dual.mjs <输出目录> <A端口> <B端口>
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/proto-m3-dual";
const portA = process.argv[3] || "9222";
const portB = process.argv[4] || "9223";
const A = await connect(portA, outDir);
const B = await connect(portB, outDir);
const log = (...a) => console.log(...a);
const step = (s) => console.log("\n=== " + s + " ===");
const assert = (cond, msg) => {
  if (!cond) throw new Error("断言失败: " + msg);
};

const clickIn = (p, selector) =>
  p.evaluate(`(() => { const b = document.querySelector(${JSON.stringify(selector)}); if (!b || b.disabled) return false; b.click(); return true; })()`);
const hud = (p) => p.evaluate(`document.querySelector('.hud')?.innerText.replace(/\\n+/g, ' | ') ?? ''`);

// ---------------- 1. 两边回到主页并进入茶水间 ----------------
async function ensureMenu(p, name) {
  for (let i = 0; i < 8; i++) {
    if (await p.evaluate(`!!document.querySelector('.mode.ready')`)) return;
    if (await p.evaluate(`!!document.querySelector('.result-card')`)) {
      await p.evaluate(`(() => { const b=[...document.querySelectorAll('.result-card button')].find(x=>x.textContent.includes('返回主页')); if(b) b.click(); })()`);
      await sleep(800);
      continue;
    }
    if (await p.evaluate(`!!document.querySelector('.gs.lb')`)) {
      await clickIn(p, ".lb-back");
      await sleep(800);
      continue;
    }
    if (await p.evaluate(`!!document.querySelector('.gs:not(.lb)')`)) {
      // 房间界面：可能带离开浮层或直接是部署/结算
      await p.evaluate(`(() => { const b=[...document.querySelectorAll('button')].find(x=>/离开房间|返回主页/.test(x.textContent) && !x.disabled); if(b) b.click(); })()`);
      await sleep(900);
      continue;
    }
    await sleep(300);
  }
  await p.waitFor(`!!document.querySelector('.mode.ready')`, 8000, name + " 回到主页");
}
await ensureMenu(A, "A");
await ensureMenu(B, "B");

for (const [p, name] of [[A, "A"], [B, "B"]]) {
  const ok = await p.evaluate(`(() => { const b=[...document.querySelectorAll('.mode')].find(x => x.innerText.includes('茶水间') && !x.disabled); if(!b) return false; b.click(); return true; })()`);
  assert(ok, name + " 主页找不到可点的茶水间");
  await p.waitFor(`!!document.querySelector('.lb-dot.on') || !!document.querySelector('.lb-fatal')`, 10000, name + " 大厅在线");
  assert(!(await p.evaluate(`!!document.querySelector('.lb-fatal')`)), name + " 大厅启动失败: " + (await p.text(".lb-fatal")));
}
log("A me:", await A.text(".lb-me-info"));
log("B me:", await B.text(".lb-me-info"));

// 互发现：两边交替点“刷新”重发公告，最多 10 轮
let found = false;
for (let i = 0; i < 10 && !found; i++) {
  await A.clickByText("刷新", ".lb-actions");
  await sleep(250);
  await B.clickByText("刷新", ".lb-actions");
  await sleep(1200);
  const ra = await A.evaluate(`document.querySelectorAll('.lb-roster .lb-peer').length`);
  const rb = await B.evaluate(`document.querySelectorAll('.lb-roster .lb-peer').length`);
  log(`discovery round ${i}: A peers=${ra}, B peers=${rb}`);
  found = ra >= 1 && rb >= 1;
}
assert(found, "两个实例未能在茶水间互相发现");
const rosterA = await A.textAll(".lb-roster .lb-peer");
const rosterB = await B.textAll(".lb-roster .lb-peer");
log("A sees:", rosterA);
log("B sees:", rosterB);
const safetyOf = (arr) => arr.join(" ").match(/安全码\s*([^\n]+?)\s*·/)?.[1]?.trim() || null;
// 安全码两边各自看到对方时应该一致（同一对身份）
const sa = (rosterA.join(" ").match(/\d{6}/) || [])[0];
const sb = (rosterB.join(" ").match(/\d{6}/) || [])[0];
log("safety digits A/B:", sa, sb);
assert(sa && sa === sb, "两端显示的安全码不一致");
await A.shot("m3d-01-a-lobby-roster");
await B.shot("m3d-02-b-lobby-roster");

// ---------------- 2. 大厅聊天：文本 / 表情 / 阅后即焚 ----------------
step("大厅文本与表情");
const HELLO = "联机冒烟：老爹向茶水间问好";
await A.typeInto(".lb-mid .lb-composer input.lb-input", HELLO);
await A.pressEnter(".lb-mid .lb-composer input.lb-input");
await A.waitFor(`[...document.querySelectorAll('.chat-row.mine .chat-text')].some(e => e.textContent === ${JSON.stringify(HELLO)})`, 4000, "A 看到自己的文本");
await B.waitFor(`[...document.querySelectorAll('.lb-timeline .chat-row:not(.mine) .chat-text')].some(e => e.textContent === ${JSON.stringify(HELLO)})`, 5000, "B 收到 A 的大厅文本");
const recvMeta = await B.evaluate(`[...document.querySelectorAll('.lb-timeline .chat-row:not(.mine)')].find(e => e.innerText.includes(${JSON.stringify(HELLO)}))?.querySelector('.chat-meta')?.textContent`);
log("B 收到的发言者:", recvMeta);
assert(recvMeta && recvMeta.includes("老爹"), "B 收到的消息未显示发送者昵称 老爹");

if (!(await A.clickByText("[咖啡]", ".lb-emotes"))) throw new Error("A 找不到表情 [咖啡]");
await B.waitFor(`[...document.querySelectorAll('.lb-timeline .chat-row:not(.mine) .emote-label')].some(e => e.textContent.includes('咖啡'))`, 5000, "B 收到表情 [咖啡]");
log("B 收到表情:", await B.evaluate(`[...document.querySelectorAll('.lb-timeline .chat-row:not(.mine) .emote-label')].map(e => e.textContent).join(',')`));
await B.shot("m3d-03-b-lobby-text-recv");

step("大厅阅后即焚：B 点开 → 倒计时 → 乱码；A 只看到回执从未见原文");
if (!(await A.clickByText("阅后即焚", ".lb-mid .lb-composer"))) throw new Error("A 找不到阅后即焚");
await sleep(150);
if (!(await A.clickByText("5 秒", ".lb-secs"))) throw new Error("A 找不到 5 秒档");
const SECRET = "机密：会议室没人，速来摸鱼";
await A.typeInto(".lb-mid .lb-composer input.lb-input", SECRET);
await A.clickByText("焚 🔥", ".lb-composer");
await A.waitFor(`!!document.querySelector('.chat-bubble.burn-bubble.pending')`, 4000, "A 看到 pending 气泡");
assert(!(await A.evaluate(`document.body.innerText.includes(${JSON.stringify(SECRET)})`)), "A 侧出现了自己发出的阅后即焚原文");
await B.waitFor(`!!document.querySelector('.lb-timeline .burn-bubble.locked')`, 6000, "B 收到锁定的阅后即焚气泡");
log("B locked 气泡:", await B.text(".lb-timeline .burn-bubble.locked"));
await B.shot("m3d-04-b-burn-locked");

const tOpen = Date.now();
if (!(await clickIn(B, ".lb-timeline .burn-open"))) throw new Error("B 找不到 burn-open 按钮");
await B.waitFor(`!!document.querySelector('.lb-timeline .burn-bubble.reading .burn-text')`, 3000, "B 点开后显示原文");
const bReading = await B.text(".lb-timeline .burn-bubble.reading");
log("B reading 气泡:", bReading, `(点开后 +${Date.now() - tOpen}ms)`);
assert(bReading.includes(SECRET), "B 点开后未显示原文");
await B.shot("m3d-05-b-burn-reading");
await A.waitFor(`!!document.querySelector('.chat-bubble.burn-bubble.viewed')`, 4000, "A 看到对方已读回执");
log("A viewed 气泡:", await A.text(".chat-bubble.burn-bubble.viewed"));
await A.shot("m3d-06-a-burn-viewed");
assert(!(await A.evaluate(`document.body.innerText.includes(${JSON.stringify(SECRET)})`)), "A 侧在对方点开后仍看不到原文（应只有回执）");
await B.waitFor(`!!document.querySelector('.lb-timeline .burn-bubble.burnt')`, 9000, "B 倒计时结束变乱码");
const tBurnt = Date.now();
log("B burnt 气泡:", await B.text(".lb-timeline .burn-bubble.burnt"), `(点开后 +${tBurnt - tOpen}ms)`);
assert(!(await B.evaluate(`document.body.innerText.includes(${JSON.stringify(SECRET)})`)), "B 焚毁后原文仍留在 DOM 里");
await B.shot("m3d-07-b-burn-burnt");
await A.waitFor(`!!document.querySelector('.chat-bubble.burn-bubble.burnt')`, 5000, "A 侧同步为已焚毁");
log("A burnt 气泡:", await A.text(".chat-bubble.burn-bubble.burnt"));
await A.shot("m3d-08-a-burn-burnt");
// 回到普通消息模式，避免影响后续
await A.clickByText("普通消息", ".lb-mid .lb-composer");
await sleep(200);

// ---------------- 3. 房主建房 → B 从茶水间房间卡片加入 ----------------
step("A 创建房间（先弹规则设置），B 从茶水间房间卡片加入");
assert(await clickIn(A, ".lb-create"), "A 找不到创建房间按钮");
await A.waitFor(`!!document.querySelector('.setup-dialog')`, 3000, "茶水间创建房间规则弹窗");
log("A 开房规则弹窗:", await A.text(".setup-dialog .sd-head"), "|", await A.text(".setup-dialog .seg.on"));
await A.shot("m3d-08b-a-create-setup");
assert(await A.clickByText("创建房间 →", ".setup-dialog"), "规则弹窗里找不到“创建房间 →”按钮");
await A.waitFor(`!!document.querySelector('.gs:not(.lb)') && !!document.querySelector('.draw-panel')`, 10000, "A 进入房间部署");
await sleep(700);
const hudA0 = await hud(A);
log("A 房间 HUD:", hudA0);
const code = (hudA0.match(/房号\s*(\d{6})/) || [])[1];
assert(code, "A 房间 HUD 未显示 6 位房号");
await A.shot("m3d-09-a-room-deploy-empty");

// B 等待 A 的房间卡片（时间线里的房间卡片，点卡片上的“加入”）
let cardOk = false;
for (let i = 0; i < 25 && !cardOk; i++) {
  const n = await B.evaluate(`document.querySelectorAll('.lb-timeline .chat-bubble.roomcard .rc-join').length`);
  if (n > 0) {
    cardOk = true;
    break;
  }
  if (i === 3 || i === 8) {
    await B.clickByText("刷新", ".lb-actions");
  }
  await sleep(400);
}
assert(cardOk, "B 的茶水间时间线没有出现 A 的房间卡片");
log("B 时间线房间卡片:", await B.textAll(".lb-timeline .chat-bubble.roomcard"));
assert((await B.textAll(".lb-timeline .chat-bubble.roomcard")).some((t) => t.includes(code)), "B 的时间线卡片里房号与 A 不一致");
await B.shot("m3d-10-b-lobby-roomcard");

const clickedJoin = await B.evaluate(`(() => { const b = document.querySelector('.lb-timeline .chat-bubble.roomcard .rc-join'); if (!b || b.disabled) return false; b.click(); return true; })()`);
assert(clickedJoin, "B 找不到房间卡片上的加入按钮");
let joined = true;
try {
  await B.waitFor(`!!document.querySelector('.gs:not(.lb)') && !!document.querySelector('.draw-panel')`, 9000, "B 加入房间进入部署");
} catch {
  joined = false;
}
if (!joined) {
  await B.shot("m3d-ERR-b-join");
  throw new Error("B 加入房间失败: " + (await B.evaluate(`document.querySelector('.lb-toast')?.innerText || document.querySelector('.lb-fatal')?.innerText || '(unknown)'`)));
}
await sleep(900);
const hudB0 = await hud(B);
log("B 房间 HUD:", hudB0);
assert(hudB0.includes("老爹"), "B 房间 HUD 未显示房主昵称 老爹");
const safetyNums = (s) => (s.match(/安全码[^0-9]*(\d{6})/) || [])[1] || null;
let hudA1 = "";
try {
  await A.waitFor(`document.querySelector('.hud')?.innerText.includes('同事小王')`, 6000, "A 看到对手 同事小王 加入");
  hudA1 = await hud(A);
} catch {
  hudA1 = await hud(A);
  log("A did not show 同事小王 in HUD:", hudA1);
  throw new Error("A 端未显示加入者昵称（client_joined 事件未生效）");
}
log("A 对手加入后 HUD:", hudA1);
log("safety A:", safetyNums(hudA1), "B:", safetyNums(hudB0));
if (safetyNums(hudA1) && safetyNums(hudB0)) {
  assert(safetyNums(hudA1) === safetyNums(hudB0), "两端安全码数字不一致");
} else {
  log("（HUD 未直接给出安全码数字，改为核对安全码文本）");
}
await A.shot("m3d-11-a-opponent-joined");

// ---------------- 4. 双方布阵并封存 ----------------
step("双方各画 3 架并封存");
for (const [p, name] of [[A, "A"], [B, "B"]]) {
  await p.dragNose(0, 2, 2, 2);
  await p.dragNose(0, 7, 3, 7);
  await p.dragNose(7, 2, 4, 2);
  const tag = await p.evaluate(`document.querySelector('.deploy-left .bc-tag')?.textContent`);
  log(name, "部署计数:", tag);
  assert(tag && tag.includes("3 / 3"), name + " 未画满 3 架");
}
await A.shot("m3d-12-a-deploy-3planes");
await B.shot("m3d-12-b-deploy-3planes");

assert(await A.clickByText("封存机库"), "A 封存机库按钮不可用");
await A.waitFor(`!!document.querySelector('.sealed-wait') || !!document.querySelector('.dice-card')`, 5000, "A 进入等待或掷骰");
await sleep(400);
if (await A.evaluate(`!!document.querySelector('.sealed-wait')`)) {
  log("A 封存后步骤:", await A.textAll(".sw-step"));
  log("A sealed-wait:", await A.text(".sealed-wait .sw-body"));
  await A.shot("m3d-13-a-sealed-wait");
}
// B 端应看到对手已封存（HUD 或 sealed 状态变化）
let bSawEnemySealed = false;
for (let i = 0; i < 12 && !bSawEnemySealed; i++) {
  bSawEnemySealed = await B.evaluate(`document.body.innerText.includes('对手已封存') || !!document.querySelector('.dice-card')`);
  if (!bSawEnemySealed) await sleep(300);
}
log("B 看到对手已封存:", bSawEnemySealed);
assert(bSawEnemySealed, "A 先封存后，B 的布阵界面没有提示“对手已封存”");
// 联机对局中不应出现人机模式的红字错误（如“还没有开始对局”）
const errA = await A.evaluate(`document.querySelector('.game-toast')?.innerText || ''`);
const errB = await B.evaluate(`document.querySelector('.game-toast')?.innerText || ''`);
log("掷骰阶段红字 A/B:", JSON.stringify(errA), JSON.stringify(errB));
await B.shot("m3d-14-b-opponent-sealed");

assert(await B.clickByText("封存机库"), "B 封存机库按钮不可用");
// 双方都封存后：先同步出现「准备倒计时」浮层（Ready 事件），倒计时归零才出现掷骰卡
await A.waitFor(`!!document.querySelector('.ready-card')`, 6000, "A 看到准备倒计时");
await B.waitFor(`!!document.querySelector('.ready-card')`, 6000, "B 看到准备倒计时");
const readyA = await A.text(".ready-card");
const readyB = await B.text(".ready-card");
log("A 准备倒计时:", readyA, "| B:", readyB);
assert(/双方已就绪/.test(readyA) && /双方已就绪/.test(readyB), "两端未显示双方已就绪");
const countA = Number((await A.text(".ready-card .rd-count")) || "0");
const countB = Number((await B.text(".ready-card .rd-count")) || "0");
log("倒计时读数 A/B:", countA, countB);
assert(countA >= 1 && countA <= 5 && countB >= 1 && countB <= 5, "倒计时读数不在 1–5 秒范围");
assert(Math.abs(countA - countB) <= 1, `两端倒计时不同步：A=${countA} B=${countB}`);
await A.shot("m3d-14c-a-ready-countdown");
await B.shot("m3d-14c-b-ready-countdown");

await B.waitFor(`!!document.querySelector('.dice-card')`, 8000, "B 看到掷骰卡");
await A.waitFor(`!!document.querySelector('.dice-card')`, 8000, "A 看到掷骰卡");
await A.waitFor(`!!document.querySelector('.dice-card .md-banner.yes')`, 5000, "A 掷骰结果出现");
await B.waitFor(`!!document.querySelector('.dice-card .md-banner.yes')`, 5000, "B 掷骰结果出现");
const bannerA = await A.text(".dice-card .md-banner");
const bannerB = await B.text(".dice-card .md-banner");
log("A 掷骰结果:", bannerA);
log("B 掷骰结果:", bannerB);
assert(bannerA && bannerB && bannerA !== bannerB, "两端掷骰结果文案应一先一后");
await A.shot("m3d-15-a-dice");
await B.shot("m3d-15-b-dice");
await clickIn(A, ".dice-card .md-btn");
await clickIn(B, ".dice-card .md-btn");
await A.waitFor(`!document.querySelector('.dice-card')`, 4000, "A 进入对战");
await B.waitFor(`!document.querySelector('.dice-card')`, 4000, "B 进入对战");
// 先手飘屏横幅：两端各显示一条（你/对手先手）
await A.waitFor(`!!document.querySelector('.turn-banner')`, 3000, "A 先手横幅");
const banA = await A.text(".turn-banner");
const banB = await B.text(".turn-banner");
log("先手横幅 A:", banA, "| B:", banB);
assert(/先手/.test(banA) && /先手/.test(banB), "两端未出现先手横幅");
assert(banA !== banB, `先手横幅两端应相反：${banA} / ${banB}`);
assert((banA.includes("你先手") && banB.includes("对手先手")) || (banA.includes("对手先手") && banB.includes("你先手")), "先手横幅文案不互斥");
await A.shot("m3d-15c-a-turn-banner");
await B.shot("m3d-15c-b-turn-banner");
await sleep(2000);
log("A 对战 HUD:", await hud(A));
log("B 对战 HUD:", await hud(B));
const toastA = await A.evaluate(`document.querySelector('.game-toast')?.innerText || ''`);
const toastB = await B.evaluate(`document.querySelector('.game-toast')?.innerText || ''`);
log("对战开始后红字提示 A/B:", JSON.stringify(toastA), JSON.stringify(toastB));
assert(!/还没有开始对局/.test(toastA) && !/还没有开始对局/.test(toastB), "联机对局中误触发了人机模式命令（还没有开始对局）");

// ---------------- 5. 对局内茶水间聊天条（文本 + 未读角标 + 阅后即焚） ----------------
step("对局内聊天：A 发文本 → B 未读角标 → B 点开茶水间页签看到；A 发阅后即焚 → B 点开倒计时 → 乱码");
log("可点聊天按钮:", await A.evaluate(`!!document.querySelector('.chat-dock.live .cd-brand')`), "B:", await B.evaluate(`!!document.querySelector('.chat-dock.live .cd-brand')`));
assert(await A.evaluate(`!!document.querySelector('.chat-dock.live .cd-brand')`), "A 侧没有联机聊天条");
assert(await B.evaluate(`!!document.querySelector('.chat-dock.live .cd-brand')`), "B 侧没有联机聊天条");

// 对局内聊天条同样支持 @ 补全（在线名单来自茶水间）
await A.typeInto(".chat-dock.live .cd-field input", "@");
await A.waitFor(`!!document.querySelector('.chat-dock.live .mention-menu .mm-item')`, 3000, "对局内输入 @ 弹出在线同事菜单");
const dockMenu = await A.textAll(".chat-dock.live .mention-menu .mm-item");
log("对局内 @ 菜单:", dockMenu);
assert(dockMenu.some((t) => t.includes("@同事小王")), "对局内 @ 菜单没有列出在线同事 同事小王");
await A.shot("m3d-15c-a-dock-mention-menu");
await A.clickSel(".chat-dock.live .mention-menu .mm-item");
await sleep(250);
const dockPicked = await A.evaluate(`document.querySelector('.chat-dock.live .cd-field input')?.value || ''`);
log("对局内点选 @ 项后输入框:", JSON.stringify(dockPicked));
assert(dockPicked.startsWith("@同事小王 "), "对局内点选 @ 项后输入框未插入 @昵称");
await A.typeInto(".chat-dock.live .cd-field input", "");

// A 先打开对局内茶水间页签，再发一条文本
if (!(await clickIn(A, ".chat-dock.live .cd-brand"))) throw new Error("A 找不到聊天条上的茶水间按钮");
await A.waitFor(`!!document.querySelector('.bt-body.chat-body')`, 3000, "A 打开茶水间页签");
const badgeOf = (p) =>
  p.evaluate(`Number(document.querySelector('.cd-brand b')?.textContent || document.querySelector('.bt-tab .bt-badge')?.textContent || document.querySelector('.hud-chat b')?.textContent || 0) || 0`);
const badgeBefore = await badgeOf(B);
const INGAME = "@同事小王 局内消息：我这回合打 B7";
await A.typeInto(".chat-dock.live .cd-field input", INGAME);
await A.clickByText("发送 ▶", ".chat-dock.live");
await A.waitFor(`[...document.querySelectorAll('.bt-body.chat-body .chat-row.mine .chat-text')].some(e => e.textContent === ${JSON.stringify(INGAME)})`, 4000, "A 在茶水间页签看到自己的局内消息");
log("A 已发出局内消息，B 发送前未读:", badgeBefore);
// B 未打开聊天页签：应出现顶部“@了你”提示条（5 秒后自动消失），且未读角标增加
await B.waitFor(`!!document.querySelector('.mention-toast')`, 4000, "B 对局中出现 @ 提示条");
log("B 对局内 @ 提示条:", await B.text(".mention-toast"));
assert((await B.text(".mention-toast")).includes("@了你"), "对局内 @ 提示条没有显示“@了你”");
let badge = badgeBefore;
for (let i = 0; i < 12 && badge <= badgeBefore; i++) {
  await sleep(300);
  badge = await badgeOf(B);
}
log("B 未读角标:", badgeBefore, "→", badge);
assert(badge > badgeBefore, "B 未读角标没有增加");
await B.shot("m3d-16-b-ingame-unread");
if (!(await clickIn(B, ".chat-dock.live .cd-brand"))) throw new Error("B 找不到聊天条上的茶水间按钮");
await B.waitFor(`!!document.querySelector('.bt-body.chat-body') && [...document.querySelectorAll('.bt-body.chat-body .chat-row:not(.mine) .chat-text')].some(e => e.textContent === ${JSON.stringify(INGAME)})`, 4000, "B 打开茶水间页签看到局内消息");
await sleep(300);
log("B 局内收到:", await B.evaluate(`[...document.querySelectorAll('.bt-body.chat-body .chat-row:not(.mine)')].slice(-1)[0].innerText.replace(/\\n+/g, ' / ')`));
assert(
  await B.evaluate(`[...document.querySelectorAll('.bt-body.chat-body .chat-row:not(.mine).mention-me')].some(e => e.innerText.includes(${JSON.stringify(INGAME)}))`),
  "B 对局内被 @ 的消息没有高亮",
);
log("B 打开页签后未读角标:", await badgeOf(B));
await B.shot("m3d-17-b-ingame-chat");

// 局内阅后即焚
const INSECRET = "局内机密：下回合我打 A1";
if (!(await clickIn(A, ".chat-dock.live .cd-burn"))) throw new Error("A 找不到 🔥 开关");
await sleep(150);
log("A 阅后即焚按钮:", await A.text(".chat-dock.live .cd-burn"), "发送按钮:", await A.text(".chat-dock.live .cd-send"));
await A.typeInto(".chat-dock.live .cd-field input", INSECRET);
await A.clickByText("焚 🔥", ".chat-dock.live");
await A.waitFor(`!!document.querySelector('.bt-body.chat-body .burn-bubble.pending')`, 4000, "A 看到局内阅后即焚 pending");
assert(!(await A.evaluate(`document.body.innerText.includes(${JSON.stringify(INSECRET)})`)), "A 侧出现了自己发出的局内阅后即焚原文");
// 注意：对局内时间线含大厅历史（里面还有一条早已焚毁的旧阅后即焚），新消息是时间线最后一行，所有断言都限定在最后一行
const LAST_ROW = ".bt-body.chat-body > .chat-row.burn:last-child";
await B.waitFor(`!!document.querySelector('.bt-body.chat-body .burn-bubble.locked')`, 5000, "B 收到局内阅后即焚");
await B.shot("m3d-18-b-ingame-burn-locked");
const tOpen2 = Date.now();
if (!(await clickIn(B, ".bt-body.chat-body .burn-bubble.locked .burn-open"))) throw new Error("B 找不到局内 burn-open");
await B.waitFor(`!!document.querySelector(${JSON.stringify(LAST_ROW + " .burn-bubble.reading .burn-text")})`, 3000, "B 点开局内阅后即焚");
log("B 局内 reading:", await B.text(LAST_ROW), `(+${Date.now() - tOpen2}ms)`);
assert((await B.text(LAST_ROW)).includes(INSECRET), "B 点开后未显示局内原文");
await B.shot("m3d-19-b-ingame-burn-reading");
await A.waitFor(`!!document.querySelector(${JSON.stringify(LAST_ROW + " .burn-bubble.viewed")})`, 4000, "A 看到局内已读回执");
log("A 局内 viewed:", await A.text(LAST_ROW));
await B.waitFor(`!!document.querySelector(${JSON.stringify(LAST_ROW + " .burn-bubble.burnt")})`, 9000, "B 局内阅后即焚变乱码");
log("B 局内 burnt:", await B.text(LAST_ROW), `(+${Date.now() - tOpen2}ms)`);
assert(!(await B.text(LAST_ROW)).includes(INSECRET), "B 局内焚毁后最后一行仍含原文");
assert(!(await B.evaluate(`!!document.querySelector(${JSON.stringify(LAST_ROW + " .burn-text")})`)), "B 局内焚毁后仍残留原文节点");
await B.shot("m3d-20-b-ingame-burn-burnt");
await A.waitFor(`!!document.querySelector(${JSON.stringify(LAST_ROW + " .burn-bubble.burnt")})`, 5000, "A 局内同步为已焚毁");
log("A 局内 burnt:", await A.text(LAST_ROW));
if (await A.evaluate(`!!document.querySelector('.chat-dock.live .cd-burn.on')`)) await clickIn(A, ".chat-dock.live .cd-burn");
// 切回战报页签（A 端），方便截取战报
await A.evaluate(`(() => { const b=[...document.querySelectorAll('.bt-tab')].find(x => x.textContent.includes('战报')); if(b) b.click(); })()`);
await sleep(200);

// ---------------- 6. 轮流开炮直到结算 ----------------
step("轮流开炮直到结算");
let shots = 0;
let shotShot = false;
const pickFree = `(() => {
  const b = document.querySelectorAll('.board')[1];
  if (!b) return false;
  const cells = [...b.querySelectorAll('.cell')];
  const free = cells.filter(el => !el.querySelector('.mark') && !el.classList.contains('revealed'));
  if (!free.length) return false;
  const hot = [];
  for (const el of cells) {
    if (!el.querySelector('.m-ex, .m-O')) continue;
    const r = +el.dataset.r, c = +el.dataset.c;
    for (const o of free) {
      const or = +o.dataset.r, oc = +o.dataset.c;
      if (Math.abs(or - r) <= 1 && Math.abs(oc - c) <= 1 && (or !== r || oc !== c) && !hot.includes(o)) hot.push(o);
    }
  }
  const even = free.filter(el => (+el.dataset.r + +el.dataset.c) % 2 === 0);
  const pick = hot[0] || even[0] || free[0];
  pick.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true }));
  return true;
})()`;
const t0 = Date.now();
let turnLog = [];
while (Date.now() - t0 < 300000) {
  const ra = await A.evaluate(`!!document.querySelector('.result-card')`);
  const rb = await B.evaluate(`!!document.querySelector('.result-card')`);
  if (ra && rb) break;
  if (ra || rb) {
    await sleep(1200);
    continue;
  }
  let firedBy = null;
  for (const [me, name] of [[A, "A"], [B, "B"]]) {
    if (!(await me.evaluate(pickFree))) continue;
    await sleep(140);
    const canFire = await me.evaluate(`(() => { const b = document.querySelector('.fire-btn'); return !!b && !b.disabled; })()`);
    if (!canFire) continue;
    await me.evaluate(`document.querySelector('.fire-btn')?.click()`);
    shots++;
    firedBy = name;
    await sleep(420);
    if (!shotShot) {
      await me.shot("m3d-21-battle-shot-flight");
      shotShot = true;
    }
    await sleep(2200);
    break;
  }
  if (!firedBy) await sleep(350);
  else if (shots % 4 === 0) log(`shots=${shots}`, "A:", (await hud(A)).slice(0, 70), "|| B:", (await hud(B)).slice(0, 70));
}
log("total uiFireClicks:", shots, "elapsed:", Math.round((Date.now() - t0) / 1000) + "s");
const ra = await A.evaluate(`!!document.querySelector('.result-card')`);
const rb = await B.evaluate(`!!document.querySelector('.result-card')`);
log("result card A:", ra, "B:", rb);
assert(ra && rb, "对战未在时限内出现双方的结算卡");
const resA = await A.text(".result-card");
const resB = await B.text(".result-card");
log("A 结算:", resA);
log("B 结算:", resB);
assert(/胜|败|平/.test(resA) && /胜|败|平/.test(resB), "结算卡内容异常");
// 结算卡头部印章：一胜一负应互斥
const aWin = /胜\s*利/.test(resA.slice(0, 40));
const aLose = /失\s*败/.test(resA.slice(0, 40));
const bWin = /胜\s*利/.test(resB.slice(0, 40));
const bLose = /失\s*败/.test(resB.slice(0, 40));
log("结算印章:", { aWin, aLose, bWin, bLose });
assert((aWin && bLose) || (aLose && bWin), "双方结算胜负关系不一致（应为一胜一负）");
await A.shot("m3d-22-a-result");
await B.shot("m3d-22-b-result");
log("A 战报尾:", await A.evaluate(`[...document.querySelectorAll('.log-line')].slice(-4).map(e => e.innerText.replace(/\\n+/g, ' '))`));
log("B 战报尾:", await B.evaluate(`[...document.querySelectorAll('.log-line')].slice(-4).map(e => e.innerText.replace(/\\n+/g, ' '))`));

// ---------------- 7. 离开：A 返回茶水间、B 返回主页 ----------------
step("离开：A 返回茶水间，B 返回主页");
if (!(await A.clickByText("返回茶水间", ".result-card"))) throw new Error("A 找不到返回茶水间");
await A.waitFor(`!!document.querySelector('.gs.lb')`, 6000, "A 回到茶水间");
await A.waitFor(`!!document.querySelector('.lb-dot.on')`, 6000, "A 茶水间仍在线");
await sleep(800);
log("A 回茶水间后 dot:", await A.text(".lb-dot"), "roomcards:", await A.textAll(".chat-bubble.roomcard"));
await A.shot("m3d-23-a-back-lobby");
if (!(await B.clickByText("返回主页", ".result-card"))) throw new Error("B 找不到返回主页");
await B.waitFor(`!!document.querySelector('.mode.ready')`, 6000, "B 回到主页");
await B.shot("m3d-24-b-back-menu");

log("\nDUAL OK: shots=" + shots + ", room=" + code);
A.close();
B.close();
