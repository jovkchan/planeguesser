// 结算卡「复盘」验证：
//   人机对战打到结算 → 结算卡有 4 个按钮（再来一局 / 复盘 / 返回主页 / 截图，2×2 网格）
//   → 点「复盘」：结算卡缩为角落「复盘」小图标，遮罩消失、棋盘/战报可见可翻 → 点图标展开结算卡。
// 用法：node scripts/result-review.mjs <输出目录> [端口=9222]
import assert from "node:assert/strict";
import fs from "node:fs";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/result-review";
const port = Number(process.argv[3] || 9222);
fs.mkdirSync(outDir, { recursive: true });
const p = await connect(port, outDir);
const ev = (expr) => p.evaluate(expr);
const log = (...a) => console.log(...a);

// ---------- 回到主页 ----------
for (let i = 0; i < 12; i++) {
  if (await ev(`!!document.querySelector('.mode.ready')`)) break;
  if (await ev(`!!document.querySelector('.result-card')`)) { await p.clickByText("返回主页", ".result-card"); await sleep(700); continue; }
  if (await ev(`!!document.querySelector('.gs.lb')`)) { await p.clickByText("返回主页", ".lb-head"); await sleep(700); continue; }
  if (await ev(`!!document.querySelector('.gs:not(.lb)')`)) { await p.clickByText("离开房间", "button"); await sleep(700); continue; }
  await sleep(300);
}
await p.waitFor(`!!document.querySelector('.mode.ready')`, 8000, "主页");

// ---------- 人机对战（经典制）----------
assert(await ev(`(() => { const b=[...document.querySelectorAll('.mode')].find(x=>x.innerText.includes('人机对战') && !x.disabled); if(!b) return false; b.click(); return true; })()`), "找不到人机对战入口");
await p.waitFor(`!!document.querySelector('.setup-dialog.solo')`, 4000, "人机弹窗");
assert(await p.clickByText("开始对战", ".setup-dialog"), "找不到开始对战");
await p.waitFor(`!!document.querySelector('.draw-panel') && document.querySelectorAll('.board')[0]?.querySelectorAll('.cell').length === 100`, 8000, "部署界面");
await sleep(400);
for (const [n, t] of [[[0, 2], [2, 2]], [[0, 7], [3, 7]], [[7, 2], [4, 2]]]) await p.dragNose(n[0], n[1], t[0], t[1]);
assert(await p.clickByText("封存机库"), "封存机库不可用");
await p.waitFor(`!!document.querySelector('.dice-card')`, 5000, "掷骰卡");
await ev(`document.querySelector('.dice-card .md-btn')?.click()`);
await sleep(1000);
await p.waitFor(`!!document.querySelector('.dice-card .md-banner.yes')`, 4000, "骰子定先手");
await ev(`document.querySelector('.dice-card .md-btn')?.click()`);
await p.waitFor(`!document.querySelector('.dice-card')`, 4000, "进入对战");
await sleep(1500);

// 自动打到结算
const t0 = Date.now();
while (Date.now() - t0 < 240000) {
  if (await ev(`!!document.querySelector('.result-card')`)) break;
  await ev(`(() => {
    const b = document.querySelectorAll('.board')[1];
    if (!b) return false;
    const free = [...b.querySelectorAll('.cell')].filter((el) => !el.querySelector('.mark') && !el.classList.contains('revealed'));
    if (!free.length) return false;
    free[0].dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true }));
    return true;
  })()`);
  await sleep(180);
  const canFire = await ev(`(() => { const b = document.querySelector('.fire-btn'); return !!b && !b.disabled; })()`);
  if (canFire) await ev(`document.querySelector('.fire-btn')?.click()`);
  await sleep(1100);
}
await p.waitFor(`!!document.querySelector('.result-card')`, 10000, "结算卡");
await sleep(400);
log("结算卡:", await ev(`document.querySelector('.result-card .mr-stamp')?.textContent`));
await p.shot("review-01-result-card");

// 1) 按钮 4 个 + 顺序 + 2×2
const btns = await p.textAll(".result-card .mr-btns button");
log("按钮:", btns);
assert.deepEqual(btns, ["再来一局", "复盘", "返回主页", "截图"], "按钮顺序应为 再来一局 / 复盘 / 返回主页 / 截图");
const grid = await ev(`(() => {
  const g = document.querySelector('.result-card .mr-btns');
  const cs = g ? getComputedStyle(g) : null;
  const rs = [...g.querySelectorAll('button')].map((b) => { const r = b.getBoundingClientRect(); return { w: Math.round(r.width), h: Math.round(r.height), x: Math.round(r.x), y: Math.round(r.y) }; });
  return cs ? { cols: cs.gridTemplateColumns, rs, cw: Math.round(g.getBoundingClientRect().width) } : null;
})()`);
log("按钮网格:", JSON.stringify(grid));
assert(grid.cols.split(" ").length === 2, "按钮组应为两列网格: " + grid.cols);
assert(grid.rs[0].y === grid.rs[1].y && grid.rs[2].y === grid.rs[3].y && grid.rs[0].y < grid.rs[2].y, "应为两行、每行两个按钮");
assert(grid.rs[1].x > grid.rs[0].x, "第二列应排在右边");
const gx = grid.rs[0].x, gr = grid.rs.map((r) => r.x + r.w - gx);
assert(gr.every((x) => x <= grid.cw + 2) && grid.rs.every((r) => r.w > 80), "按钮不应溢出按钮组 (组宽 " + grid.cw + "): " + JSON.stringify(gr));

// 2) 点「复盘」→ 卡片隐藏、遮罩消失、角落出现「复盘」图标
assert(await p.clickByText("复盘", ".result-card .mr-btns"), "找不到复盘按钮");
await sleep(400);
const st = await ev(`(() => {
  const ov = document.querySelector('.gs .overlay');
  const card = document.querySelector('.result-card');
  const mini = document.querySelector('.result-mini');
  const board = document.querySelectorAll('.gs .board')[0];
  const log = document.querySelector('.bt-body .log-line');
  if (!ov || !card) return null;
  const cs = getComputedStyle(ov);
  const cr = card.getBoundingClientRect();
  return {
    min: ov.classList.contains('minimized'),
    bg: cs.backgroundColor,
    pe: cs.pointerEvents,
    sv: cs.visibility,
    cardVis: getComputedStyle(card).display,
    mini: mini ? mini.innerText.replace(/\\n+/g, ' ') : null,
    miniRect: mini ? (() => { const r = mini.getBoundingClientRect(); return { w: Math.round(r.width), h: Math.round(r.height), x: Math.round(r.x), y: Math.round(r.y), z: getComputedStyle(mini).zIndex }; })() : null,
    boardVisible: !!board && board.getBoundingClientRect().width > 0,
    logVisible: !!log && log.getBoundingClientRect().height > 0,
    logCount: document.querySelectorAll('.bt-body .log-line').length,
  };
})()`);
log("复盘状态:", JSON.stringify(st));
assert(st.min, "overlay 未进入 minimized");
assert(st.cardVis === "none", "结算卡未隐藏: " + st.cardVis);
assert(st.sv === "visible", "overlay 不应 visibility hidden");
assert(st.pe === "none", "overlay 仍拦截点击: " + st.pe);
assert(st.bg === "rgba(0, 0, 0, 0)" || st.bg === "transparent", "遮罩背景未透明: " + st.bg);
assert(st.mini && st.mini.includes("复盘"), "角落未出现「复盘」图标: " + st.mini);
assert(st.miniRect && Number(st.miniRect.z) > 40, "复盘图标应在 overlay 之上");
// 图标不应遮挡弹药库 / 发射按钮 / 棋盘
const overlap = await ev(`(() => {
  const m = document.querySelector('.result-mini')?.getBoundingClientRect();
  if (!m) return null;
  const hit = (sel) => [...document.querySelectorAll(sel)].some((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && m.left < r.right && m.right > r.left && m.top < r.bottom && m.bottom > r.top; });
  return { ammo: hit('.ammo-card'), fire: hit('.fire-btn'), boards: hit('.boards .board-card'), hudChat: hit('.hud-chat'), help: hit('.hud-help'), exit: hit('.hud-exit'), score: hit('.ws-score'), target: hit('.target-card') };
})()`);
log("图标遮挡检查:", JSON.stringify(overlap));
assert(overlap && !overlap.ammo && !overlap.fire && !overlap.boards, "复盘图标遮挡了棋盘/弹药库/发射按钮: " + JSON.stringify(overlap));
assert(st.boardVisible && st.logVisible && st.logCount > 0, "复盘时棋盘/战报不可见");
// 战报很多时：目标卡 / 图例卡不能被挤扁（flex 收缩导致内容看不到）
const sideFit = await ev(`(() => {
  const q = (s) => { const e = document.querySelector(s); if (!e) return null; const b = e.getBoundingClientRect(); return { h: Math.round(b.height), sh: e.scrollHeight, ch: e.clientHeight }; };
  return { target: q('.target-card'), legend: q('.legend-card'), tabs: q('.tabs-card'), btBody: q('.bt-body') };
})()`);
log("右侧栏适配:", JSON.stringify(sideFit));
assert(sideFit.target && sideFit.target.h >= 40 && sideFit.target.sh <= sideFit.target.ch + 1, "战报很多时「当前目标」卡被压扁: " + JSON.stringify(sideFit.target));
assert(sideFit.legend && sideFit.legend.h >= 40 && sideFit.legend.sh <= sideFit.legend.ch + 1, "战报很多时图例卡被压扁: " + JSON.stringify(sideFit.legend));
assert(sideFit.btBody && sideFit.btBody.sh > sideFit.btBody.ch, "战报应可滚动（内容超出）: " + JSON.stringify(sideFit.btBody));
await p.shot("review-02-minimized");

// 3) 复盘状态下战报可滚动（滚到底）
const scrolled = await ev(`(() => { const b = document.querySelector('.bt-body'); if (!b) return null; b.scrollTop = b.scrollHeight; return new Promise((r) => setTimeout(() => r({ st: b.scrollTop, sh: b.scrollHeight, ch: b.clientHeight }), 150)); })()`);
log("战报滚动:", JSON.stringify(scrolled));
assert(scrolled && scrolled.sh > 0, "战报区域不可滚动");

// 4) 点角落「复盘」图标 → 结算卡回来
const clicked = await ev(`(() => { const b = document.querySelector('.result-mini'); if (!b) return false; b.click(); return true; })()`);
assert(clicked, "点不到复盘图标");
await sleep(400);
const back = await ev(`(() => {
  const ov = document.querySelector('.gs .overlay');
  const card = document.querySelector('.result-card');
  const mini = document.querySelector('.result-mini');
  if (!ov || !card) return null;
  const r = card.getBoundingClientRect();
  return { min: ov.classList.contains('minimized'), cardDisplay: getComputedStyle(card).display, w: Math.round(r.width), h: Math.round(r.height), mini: !!mini };
})()`);
log("再展开:", JSON.stringify(back));
assert(!back.min && back.cardDisplay !== "none" && back.w > 300 && back.h > 200, "点击复盘图标后结算卡未恢复");
assert(!back.mini, "展开后角落图标应消失");
await p.shot("review-03-reopened");

log("RESULT REVIEW OK");
p.close();
process.exit(0);
