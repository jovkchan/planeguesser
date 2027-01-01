// 主界面开局设置弹窗 + M3 茶水间 @ 艾特 双实例冒烟：
//   A（老爹，端口 A）/ B（同事小王，端口 B），各自 GWS_CONFIG_DIR 与 WEBVIEW2_USER_DATA_FOLDER。
// 覆盖：
//   1) 主页不再平铺规则/机器人；点“人机对战”弹（规则+机器人）设置，点“创建房间”弹（规则）设置，取消后留在主页；
//   2) 茶水间输入 @ 弹出在线同事列表（键盘 Enter 选择 + 鼠标点选），发送后 B 端高亮 + “@了你” + 大厅提示；
//   3) B 端任务栏附近弹出像素消息框（独立窗口 mention-pop）：内容、截图、6 秒自动关闭；
//   4) 第二次 @：点击弹窗 → 弹窗关闭且主窗口回到前台（document.hasFocus）；A 端自己 @ 自己不加高亮。
// 用法：node scripts/m3-mention.mjs <输出目录> <A端口> <B端口>
import { attach, connect, pages, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/proto-m3-mention";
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
const pressKey = async (p, key, code, vk) => {
  await p.send("Input.dispatchKeyEvent", {
    type: "rawKeyDown",
    key,
    code,
    windowsVirtualKeyCode: vk,
    nativeVirtualKeyCode: vk,
  });
  await p.send("Input.dispatchKeyEvent", {
    type: "keyUp",
    key,
    code,
    windowsVirtualKeyCode: vk,
    nativeVirtualKeyCode: vk,
  });
  await sleep(150);
};

async function ensureMenu(p, name) {
  for (let i = 0; i < 10; i++) {
    if (await p.evaluate(`!!document.querySelector('.mode.ready')`)) return;
    if (await p.evaluate(`!!document.querySelector('.result-card')`)) {
      await p.evaluate(`(() => { const b=[...document.querySelectorAll('.result-card button')].find(x=>x.textContent.includes('返回主页')); if(b) b.click(); })()`);
      await sleep(800);
      continue;
    }
    if (await p.evaluate(`!!document.querySelector('.setup-dialog')`)) {
      await p.evaluate(`(() => { const b=document.querySelector('.setup-dialog .sd-x'); if(b) b.click(); })()`);
      await sleep(300);
      continue;
    }
    if (await p.evaluate(`!!document.querySelector('.gs.lb')`)) {
      await clickIn(p, ".lb-back");
      await sleep(900);
      continue;
    }
    if (await p.evaluate(`!!document.querySelector('.gs:not(.lb)')`)) {
      await p.evaluate(`(() => { const b=[...document.querySelectorAll('button')].find(x=>/离开房间|返回主页/.test(x.textContent) && !x.disabled); if(b) b.click(); })()`);
      await sleep(900);
      continue;
    }
    await sleep(300);
  }
  await p.waitFor(`!!document.querySelector('.mode.ready')`, 8000, name + " 回到主页");
}

// 连接指定实例的弹窗页（隐藏常驻窗口；用 __GWS_POPUP__ 标记区分，title/url 与主窗口相同）
async function attachPopup(p, tag) {
  const t0 = Date.now();
  while (Date.now() - t0 < 8000) {
    const list = await pages(tag);
    for (const t of list) {
      if (t.id === p.targetId) continue;
      const cand = await attach(t, outDir);
      try {
        if (await cand.evaluate(`window.__GWS_POPUP__ === true`)) return cand;
      } catch { /* 页面未起完 */ }
      cand.close();
    }
    await sleep(150);
  }
  throw new Error(`找不到 ${tag} 上的弹窗页目标`);
}

await ensureMenu(A, "A");
await ensureMenu(B, "B");

// ---------------- 1. 主界面：不再平铺规则/机器人，触发后再弹设置 ----------------
step("主界面：规则/机器人已从主页移除；点“人机对战 / 创建房间”后弹开局设置");
const homeAudit = await A.evaluate(`({
  hasSetupRow: !!document.querySelector('.setup-row'),
  segsOnHome: document.querySelectorAll('.app .seg').length,
  hasDialog: !!document.querySelector('.setup-dialog'),
})`);
log("A 主页检查:", JSON.stringify(homeAudit));
assert(!homeAudit.hasSetupRow && homeAudit.segsOnHome === 0, "主页仍平铺着规则/机器人选项");
await A.shot("mention-01a-home-no-setup");

// 1a. 人机对战 → 弹窗（规则 + 机器人）
assert(await A.evaluate(`(() => { const b=[...document.querySelectorAll('.mode')].find(x=>x.innerText.includes('人机对战')); if(!b||b.disabled) return false; b.click(); return true; })()`), "找不到人机对战按钮");
await A.waitFor(`!!document.querySelector('.setup-dialog.solo')`, 3000, "人机开局设置弹窗");
log("人机弹窗:", await A.text(".setup-dialog .sd-head"), "| segs:", await A.textAll(".setup-dialog .seg"));
await A.shot("mention-01b-solo-setup");
assert(!(await A.evaluate(`!!document.querySelector('.draw-panel')`)), "点“人机对战”还没确认就进了对局");
// 切一下规则/机器人再取消，确认弹窗内选择不影响主页状态残留（取消后仍在主页）
await A.clickByText("经典制", ".setup-dialog");
await A.clickByText("困难·算格", ".setup-dialog");
assert(await A.clickByText("取消", ".setup-dialog"), "人机弹窗找不到取消");
await sleep(300);
assert(await A.evaluate(`!!document.querySelector('.mode.ready') && !document.querySelector('.setup-dialog')`), "取消后没有回到主页");
await A.shot("mention-01c-home-after-cancel");

// 1b. 创建房间 → 弹窗（只有规则，没有机器人）
assert(await A.evaluate(`(() => { const b=[...document.querySelectorAll('.mode')].find(x=>x.innerText.includes('创建房间')); if(!b||b.disabled) return false; b.click(); return true; })()`), "找不到创建房间按钮");
await A.waitFor(`!!document.querySelector('.setup-dialog.room')`, 3000, "创建房间开局设置弹窗");
const roomSegs = await A.textAll(".setup-dialog .seg");
log("创建房间弹窗:", await A.text(".setup-dialog .sd-head"), "| segs:", roomSegs);
assert(roomSegs.length === 2 && roomSegs.some((t) => t.includes("结构损伤制")) && roomSegs.some((t) => t.includes("经典制")), "创建房间弹窗应只提供规则选择");
assert(roomSegs.every((t) => !/追打|盲射|算格/.test(t)), "创建房间弹窗不应出现机器人选项");
assert(await A.clickByText("取消", ".setup-dialog"), "房间弹窗找不到取消");
await sleep(300);
assert(await A.evaluate(`!!document.querySelector('.mode.ready')`), "取消创建房间后没有回到主页");

// 1c. Esc 关闭弹窗
assert(await A.evaluate(`(() => { const b=[...document.querySelectorAll('.mode')].find(x=>x.innerText.includes('创建房间')); b.click(); return true; })()`), "找不到创建房间按钮");
await A.waitFor(`!!document.querySelector('.setup-dialog.room')`, 3000, "再次弹窗");
await pressKey(A, "Escape", "Escape", 27);
await sleep(250);
assert(await A.evaluate(`!document.querySelector('.setup-dialog') && !!document.querySelector('.mode.ready')`), "Esc 没有关闭设置弹窗");

// ---------------- 2. 两边进入茶水间并互发现 ----------------
step("A/B 进入茶水间并互发现");
for (const [p, name] of [[A, "A"], [B, "B"]]) {
  const ok = await p.evaluate(`(() => { const b=[...document.querySelectorAll('.mode')].find(x => x.innerText.includes('茶水间') && !x.disabled); if(!b) return false; b.click(); return true; })()`);
  assert(ok, name + " 主页找不到可点的茶水间");
  await p.waitFor(`!!document.querySelector('.lb-dot.on') || !!document.querySelector('.lb-fatal')`, 10000, name + " 大厅在线");
  assert(!(await p.evaluate(`!!document.querySelector('.lb-fatal')`)), name + " 大厅启动失败: " + (await p.text(".lb-fatal")));
}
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
log("A 看到的在线同事:", rosterA);
assert(rosterA.some((t) => t.includes("同事小王")), "A 的在线名单里没有 同事小王");
assert(!rosterA.some((t) => t.includes("老爹")), "A 的在线名单里不应出现自己");

// ---------------- 3. 输入 @ 弹出在线同事列表 ----------------
step("A 在大厅输入 @：弹出在线同事列表（键盘选择 + 鼠标点选）");
const COMPOSER = ".lb-mid .lb-composer input.lb-input";
await A.typeInto(COMPOSER, "@");
await A.waitFor(`!!document.querySelector('.lb-mid .mention-menu')`, 3000, "输入 @ 弹出在线同事菜单");
const menuItems = await A.textAll(".lb-mid .mention-menu .mm-item");
log("A @ 菜单项:", menuItems, "| 头部:", await A.text(".lb-mid .mention-menu .mm-head"));
assert(menuItems.length === 1 && menuItems[0].includes("@同事小王"), "输入 @ 的菜单应只列出在线同事 同事小王");
assert(!menuItems[0].includes("老爹"), "@ 菜单不应列出自己");
await A.shot("mention-02-a-at-menu");

// 键盘 Enter 选中第一项
await pressKey(A, "Enter", "Enter", 13);
await sleep(250);
let val = await A.evaluate(`document.querySelector(${JSON.stringify(COMPOSER)})?.value || ''`);
log("Enter 选择后输入框:", JSON.stringify(val));
assert(val === "@同事小王 ", "Enter 选择 @ 建议后应插入“@同事小王 ”");
assert(await A.evaluate(`!document.querySelector('.lb-mid .mention-menu')`), "选中后菜单应关闭");

// 过滤：输入 @老 不应匹配 同事小王
await A.typeInto(COMPOSER, "@老");
await sleep(250);
const filtered = await A.textAll(".lb-mid .mention-menu .mm-item");
log("输入 @老 的菜单项:", filtered);
assert(filtered.length === 0, "输入 @老 不应匹配到 同事小王");

// 鼠标点选
await A.typeInto(COMPOSER, "@");
await A.waitFor(`!!document.querySelector('.lb-mid .mention-menu .mm-item')`, 3000, "再次弹出菜单");
await A.clickSel(".lb-mid .mention-menu .mm-item");
await sleep(250);
val = await A.evaluate(`document.querySelector(${JSON.stringify(COMPOSER)})?.value || ''`);
log("鼠标点选后输入框:", JSON.stringify(val));
assert(val === "@同事小王 ", "点选 @ 建议后应插入“@同事小王 ”");

// 自己 @ 自己：A 发的消息即使含 @老爹 也不应高亮自己的消息
// 先连上 B 的弹窗页并记基线（必须在发送 @ 之前，否则轮询可能已把 seq 置位）
const P = await attachPopup(B, portB);
log("弹窗页已连接（隐藏常驻窗口）");
await P.waitFor(`!!document.querySelector('.mp-root')`, 4000, "弹窗页面加载");
const seq0 = (await P.evaluate(`window.__MP_SEQ__ ?? 0`)) ?? 0;
const closed0 = (await P.evaluate(`window.__MP_CLOSED__ ?? 0`)) ?? 0;
log("弹窗页基线: seq0=" + seq0 + " closed0=" + closed0);

await A.typeInto(COMPOSER, "@同事小王 下午三点开会，@老爹 自己不算");
await sleep(200);
assert(await A.clickByText("发送 ▶", ".lb-mid .lb-composer"), "A 找不到发送按钮");
const MSG1 = "@同事小王 下午三点开会，@老爹 自己不算";
await A.waitFor(`[...document.querySelectorAll('.lb-timeline .chat-row.mine .chat-text')].some(e => e.textContent === ${JSON.stringify(MSG1)})`, 4000, "A 看到自己发的 @ 消息");
assert(!(await A.evaluate(`[...document.querySelectorAll('.lb-timeline .chat-row.mine')].some(e => e.classList.contains('mention-me'))`)), "自己发的消息不应高亮为 @了你");

// ---------------- 4. B 端：高亮 + 提示 + 像素消息框 ----------------
step("B 端：被 @ 的消息高亮 + 大厅提示 + 任务栏附近弹出像素消息框");
await B.waitFor(
  `[...document.querySelectorAll('.lb-timeline .chat-row:not(.mine).mention-me .chat-text')].some(e => e.textContent === ${JSON.stringify(MSG1)})`,
  5000,
  "B 收到 @ 消息并高亮",
);
const bRow = await B.evaluate(`(() => { const r=[...document.querySelectorAll('.lb-timeline .chat-row.mention-me')].find(e=>e.innerText.includes(${JSON.stringify(MSG1)})); return r ? { meta: r.querySelector('.chat-meta')?.textContent || '', tag: r.querySelector('.mention-tag')?.textContent || '' } : null; })()`);
log("B 高亮行:", JSON.stringify(bRow));
assert(bRow && bRow.tag === "@了你", "B 端被 @ 的消息没有“@了你”标记");
assert(bRow.meta.includes("老爹"), "B 端被 @ 的消息没有显示发送者 老爹");
const bToast = await B.evaluate(`document.querySelector('.lb-toast')?.innerText || ''`);
log("B 大厅提示:", JSON.stringify(bToast));
assert(bToast.includes("@了你") && bToast.includes("老爹"), "B 大厅没有弹出“老爹 @了你”的提示");
await B.shot("mention-03-b-lobby-highlight");
await A.shot("mention-03b-a-lobby-sent");

// 弹窗窗口在应用 setup 时预建（隐藏常驻，被 @ 时 show + 推内容，关闭即 hide）。
// 用页面内的 __MP_SEQ__ / __MP_CLOSED__ 标记断言弹/关时序（基线已在发送 @ 前记录）。
const waitMark = async (expr, timeout, what) => {
  const t0 = Date.now();
  while (Date.now() - t0 < timeout) {
    if (await P.evaluate(expr)) return Date.now() - t0;
    await sleep(150);
  }
  throw new Error("等待超时: " + what);
};
await waitMark(`(window.__MP_SEQ__ ?? 0) > ${seq0}`, 6000, "弹窗收到新 seq");
const seqSeenAt = Date.now();
await P.waitFor(`!!document.querySelector('.mp-box:not(.mp-empty)')`, 4000, "弹窗页面渲染出内容");
const popText = await P.evaluate(`document.querySelector('.mp-box')?.innerText.replace(/\\n+/g, ' / ') || ''`);
log("弹窗内容:", popText);
assert(popText.includes("有人 @ 你"), "弹窗标题缺少“有人 @ 你”");
assert(popText.includes("@老爹"), "弹窗没有显示是谁 @ 了我");
assert(popText.includes("@同事小王 下午三点开会"), "弹窗没有显示消息原文");
const popRect = await P.evaluate(`(() => { const b=document.querySelector('.mp-box').getBoundingClientRect(); return { w: Math.round(b.width), h: Math.round(b.height), x: Math.round(b.left), y: Math.round(b.top), vw: innerWidth, vh: innerHeight, dpr: devicePixelRatio }; })()`);
log("弹窗视口/盒子:", JSON.stringify(popRect));
await P.shot("mention-04-popup");

// 6 秒自动关闭 = 页面发出 mention_popup_close（窗口隐藏复用，目标不消失）。
// 时长由弹窗页在收到提醒时自己起表测量（__MP_CLOSED_AFTER__），不受脚本耗时影响。
await waitMark(`(window.__MP_CLOSED__ ?? 0) > ${closed0}`, 9000, "弹窗 6 秒自动关闭标记");
const elapsed = await P.evaluate(`window.__MP_CLOSED_AFTER__`);
log("弹窗自动关闭耗时(ms，弹窗页自测):", elapsed, "| 脚本侧观测:", Date.now() - seqSeenAt);
assert(elapsed >= 5000 && elapsed < 7500, `弹窗自动关闭时间不符合 6 秒预期: ${elapsed}ms`);
const seq1 = await P.evaluate(`window.__MP_SEQ__ ?? 0`);
const closed1 = await P.evaluate(`window.__MP_CLOSED__ ?? 0`);

// ---------------- 5. 再次 @ → 点击弹窗 → 隐藏并聚焦主窗口 ----------------
step("第二次 @：点击弹窗后隐藏，并把主窗口聚焦到前台");
const MSG2 = "@同事小王 再来一条：点了弹窗就回主窗口";
await A.typeInto(COMPOSER, MSG2);
await sleep(200);
assert(await A.clickByText("发送 ▶", ".lb-mid .lb-composer"), "A 找不到发送按钮");
await waitMark(`(window.__MP_SEQ__ ?? 0) > ${seq1}`, 6000, "第二次弹窗收到新 seq");
await P.waitFor(`!!document.querySelector('.mp-box:not(.mp-empty)')`, 4000, "第二次弹窗渲染");
const popText2 = await P.evaluate(`document.querySelector('.mp-box')?.innerText.replace(/\\n+/g, ' / ') || ''`);
log("第二次弹窗内容:", popText2);
assert(popText2.includes("再来一条"), "第二次弹窗内容没有更新为新消息");
await P.shot("mention-05-popup-second");
const c = await P.rectOf(".mp-box");
await P.clickAt(c.x, c.y);
const goneMs2 = await waitMark(`(window.__MP_CLOSED__ ?? 0) > ${closed1}`, 4000, "点击后弹窗关闭标记");
log("点击后弹窗关闭标记耗时(ms):", goneMs2);
assert(goneMs2 >= 0, "点击弹窗后没有关闭");
// 主窗口被拉到前台（WebView 获得焦点）
let focused = false;
for (let i = 0; i < 15 && !focused; i++) {
  focused = await B.evaluate(`document.hasFocus()`);
  if (!focused) await sleep(150);
}
log("B 主窗口聚焦(document.hasFocus):", focused);
assert(focused, "点击弹窗后主窗口没有获得焦点");
await B.shot("mention-06-b-after-popup-click");
const bMentionRows = await B.evaluate(`document.querySelectorAll('.lb-timeline .chat-row.mention-me').length`);
log("B 时间线高亮行数:", bMentionRows);
assert(bMentionRows >= 2, "B 时间线应有两行被 @ 的消息高亮");

// A 也有常驻隐藏弹窗，但没被 @：页面从未收到 mention:update（__MP_SEQ__ 不存在）
const PA = await attachPopup(A, portA);
const aSeq = await PA.evaluate(`window.__MP_SEQ__ ?? null`);
log("A 弹窗页 __MP_SEQ__:", aSeq);
assert(aSeq === null || aSeq === undefined, "A 没被 @，弹窗页不应收到提醒");

// ---------------- 6. 阅后即焚不触发 @（只解析普通文本）作为负向检查 ----------------
step("负向检查：不是 @ 的文本（@同事小王2）不提醒、不弹窗");
await A.typeInto(COMPOSER, "@同事小王2 这不是艾特");
await sleep(200);
assert(await A.clickByText("发送 ▶", ".lb-mid .lb-composer"), "A 找不到发送按钮");
await B.waitFor(`[...document.querySelectorAll('.lb-timeline .chat-row:not(.mine) .chat-text')].some(e => e.textContent === '@同事小王2 这不是艾特')`, 5000, "B 收到 @同事小王2 的普通消息");
await sleep(900);
const bMentionRowsAfter = await B.evaluate(`document.querySelectorAll('.lb-timeline .chat-row.mention-me').length`);
const bPopupSeq = await P.evaluate(`window.__MP_SEQ__ ?? 0`);
log("@同事小王2 之后高亮行数:", bMentionRowsAfter, "| B 弹窗页 seq:", bPopupSeq);
assert(bMentionRowsAfter === bMentionRows, "@同事小王2 不应被当成 @同事小王");
assert(bPopupSeq === seq1 + 1, "@同事小王2 不应触发弹窗更新");
await B.shot("mention-07-b-negative-check");

A.close();
B.close();
PA.close();
P.close();
log("\nMENTION OK");
process.exit(0);
