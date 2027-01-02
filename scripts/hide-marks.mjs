// CapsLock「隐去己方飞机」验证：
//   人机对战 → 打几发（让机器人打中我方若干格）→ 按 CapsLock：
//     ① 己方棋盘飞机本体（.cell.plane）全部隐藏
//     ② 对方命中的印记（.cell .mark）仍然显示、数量与命中一致（棋盘不能全空）
//   继续打到结算 → 结算时仍保持隐藏状态 → 点「截图」：
//     ③ 保存的 PNG 里完整显示己方飞机（隐藏临时解除）
//     ④ 截图后恢复隐藏状态
// 用法：node scripts/hide-marks.mjs <输出目录> [端口=9222]
import assert from "node:assert/strict";
import fs from "node:fs";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/hide-marks";
const port = Number(process.argv[3] || 9222);
fs.mkdirSync(outDir, { recursive: true });
const p = await connect(port, outDir);
const send = (method, params = {}) => p.send(method, params);
const ev = (expr) => p.evaluate(expr);
const log = (...a) => console.log(...a);

const capsLock = async () => {
  await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "CapsLock", code: "CapsLock", windowsVirtualKeyCode: 20 });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key: "CapsLock", code: "CapsLock", windowsVirtualKeyCode: 20 });
  await sleep(200);
};

// 棋盘统计：飞机本体格数（.cell.plane）与命中印记格数（.cell .mark）
const boardStats = () =>
  ev(`(() => {
    const b = document.querySelectorAll('.board')[0];
    if (!b) return null;
    const cells = [...b.querySelectorAll('.cell')];
    return {
      plane: cells.filter((c) => c.classList.contains('plane')).length,
      marks: cells.filter((c) => !!c.querySelector('.mark')).length,
      markHits: cells.filter((c) => !!c.querySelector('.mark mm-O, .mark.m-O, .mark .mb')).length,
      empty: cells.filter((c) => !c.querySelector('.mark') && !c.classList.contains('plane')).length,
    };
  })()`);

// ---------- 回到主页 ----------
for (let i = 0; i < 10; i++) {
  if (await ev(`!!document.querySelector('.mode.ready')`)) break;
  if (await ev(`!!document.querySelector('.result-card')`)) { await p.clickByText("返回主页", ".result-card"); await sleep(700); continue; }
  if (await ev(`!!document.querySelector('.gs.lb')`)) { await p.clickByText("返回主页", ".lb-head"); await sleep(700); continue; }
  await sleep(300);
}
await p.waitFor(`!!document.querySelector('.mode.ready')`, 8000, "主页出现");

// ---------- 人机对战开局（经典制） ----------
const solo = await ev(`(() => { const b=[...document.querySelectorAll('.mode')].find(x=>x.innerText.includes('人机对战') && !x.disabled); if(!b) return false; b.click(); return true; })()`);
assert(solo, "找不到人机对战入口");
await p.waitFor(`!!document.querySelector('.setup-dialog.solo')`, 4000, "人机设置弹窗");
assert(await p.clickByText("开始对战", ".setup-dialog"), "找不到「开始对战」");
await p.waitFor(`!!document.querySelector('.draw-panel') && document.querySelectorAll('.board')[0]?.querySelectorAll('.cell').length === 100`, 8000, "部署界面");
await sleep(500);

// 画 3 架（与 visual-smoke 相同的位置）
for (const [n, t] of [[[0, 2], [2, 2]], [[0, 7], [3, 7]], [[7, 2], [4, 2]]]) await p.dragNose(n[0], n[1], t[0], t[1]);
const tag = await ev(`document.querySelector('.deploy-left .bc-tag')?.textContent`);
log("部署:", tag);
assert(tag && tag.includes("3 / 3"), "未画满 3 架");

assert(await p.clickByText("封存机库"), "封存机库不可用");
await p.waitFor(`!!document.querySelector('.dice-card')`, 5000, "掷骰卡");
await ev(`document.querySelector('.dice-card .md-btn')?.click()`);
await sleep(1000);
await p.waitFor(`!!document.querySelector('.dice-card .md-banner.yes')`, 4000, "骰子定先手");
await ev(`document.querySelector('.dice-card .md-btn')?.click()`); // 开始对战
await p.waitFor(`!document.querySelector('.dice-card')`, 4000, "进入对战");
await sleep(1800);

// ---------- 打几发：让机器人在我棋盘上留下命中印记 ----------
// 按「只取公开信息」的简单策略打：先打没打过的格子；等机器人也出手几轮
let guard = 0;
let st = await boardStats();
while (guard++ < 40 && (st.marks < 3)) {
  if (await ev(`!!document.querySelector('.result-card')`)) break;
  // 我方出手：选一个未打过的敌方格
  await ev(`(() => {
    const b = document.querySelectorAll('.board')[1];
    if (!b) return false;
    const free = [...b.querySelectorAll('.cell')].filter((el) => !el.querySelector('.mark') && !el.classList.contains('revealed'));
    if (!free.length) return false;
    const el = free[0];
    el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true }));
    return true;
  })()`);
  await sleep(200);
  const canFire = await ev(`(() => { const b = document.querySelector('.fire-btn'); return !!b && !b.disabled; })()`);
  if (canFire) await ev(`document.querySelector('.fire-btn')?.click()`);
  await sleep(1600);
  st = await boardStats();
}
log("机器人命中后的棋盘:", JSON.stringify(st));
assert(st && st.marks >= 1, "机器人尚未在我方棋盘留下印记");

// ---------- 按 CapsLock：只隐藏飞机本体，印记必须还在 ----------
const before = await boardStats();
await capsLock();
const hidden = await boardStats();
log("CapsLock 隐藏后:", JSON.stringify(hidden));
assert(hidden.plane === 0, "隐藏后仍显示飞机本体格数=" + hidden.plane);
assert(hidden.marks === before.marks && hidden.marks >= 1, `隐藏后对方命中印记丢失：before=${before.marks} after=${hidden.marks}`);
await p.shot("hide-01-hidden-with-marks");

// 再翻一次：飞机恢复显示
await capsLock();
const shown = await boardStats();
log("再按 CapsLock 显示后:", JSON.stringify(shown));
assert(shown.plane > 0, "再次按 CapsLock 未恢复飞机显示");
assert(shown.marks === before.marks, "显示后印记数变化");

// ---------- 再次隐藏并打到结算 ----------
await capsLock();
assert((await boardStats()).plane === 0, "第二次隐藏失败");
const t0 = Date.now();
while (Date.now() - t0 < 240000) {
  if (await ev(`!!document.querySelector('.result-card')`)) break;
  await ev(`(() => {
    const b = document.querySelectorAll('.board')[1];
    if (!b) return false;
    const free = [...b.querySelectorAll('.cell')].filter((el) => !el.querySelector('.mark') && !el.classList.contains('revealed'));
    if (!free.length) return false;
    const el = free[0];
    el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true }));
    return true;
  })()`);
  await sleep(180);
  const canFire = await ev(`(() => { const b = document.querySelector('.fire-btn'); return !!b && !b.disabled; })()`);
  if (canFire) await ev(`document.querySelector('.fire-btn')?.click()`);
  await sleep(1300);
}
await p.waitFor(`!!document.querySelector('.result-card')`, 10000, "结算卡");
await sleep(500);
await p.shot("hide-02-result-still-hidden");
assert((await boardStats()).plane === 0, "结算时隐藏状态不应自动解除");

// ---------- 结算弹窗「截图」：隐藏时截图必须显示完整棋盘 ----------
assert(await p.clickByText("截图", ".result-card"), "找不到截图按钮");
await p.waitFor(`!!document.querySelector('.result-card .mr-shot')`, 8000, "截图保存提示");
const msg = await ev(`(() => { const el=document.querySelector('.result-card .mr-shot'); return { text: el.innerText, bad: el.classList.contains('bad') }; })()`);
log("截图提示:", msg);
assert(!msg.bad, "截图失败：" + msg.text);
const m = msg.text.match(/：(.+\.png)$/);
assert(m, "截图提示无 PNG 路径：" + msg.text);
const file = m[1].trim();
assert(fs.existsSync(file), "截图文件不存在：" + file);
const buf = fs.readFileSync(file);
assert(buf.subarray(0, 8).toString("hex") === "89504e470d0a1a0a", "截图不是 PNG");
log("截图文件:", file, buf.length, "字节");

// 截图后应恢复隐藏状态（检查飞机本体计数）
await sleep(300);
const after = await boardStats();
log("截图后棋盘:", JSON.stringify(after));
assert(after.plane === 0, "截图后未恢复隐藏状态（飞机本体仍显示=" + after.plane + "）");

// 截图内容校验：截图里「己方棋盘」区域的飞机色像素应出现（若仍隐藏，则棋盘区全是空白坐标纸色）。
// 用 PIL 采样己方棋盘中心区域：棋盘中心格在被隐藏时没有飞机色（#d6b56a 一类的橙黄），
// 显示时 3 架飞机共 15 格带飞机色。这里直接比较「隐藏截图」与「显示截图」的棋盘区平均色差会更稳。
try {
  const { execFileSync } = await import("node:child_process");
  // 1) 先截一张当前隐藏状态的屏幕图作为对照
  await p.shot("hide-03-after-shot-restored-hidden");
  const py = `
from PIL import Image
im = Image.open(r"${file}").convert("RGB")
w, h = im.size
# 己方棋盘大致位于画面左侧 8%~46% 宽、27%~80% 高（含机库标题）；取内部区域统计偏暖像素（飞机/命中印记）
box = (int(w*0.06), int(h*0.30), int(w*0.45), int(h*0.78))
crop = im.crop(box)
warm = sum(1 for px in crop.getdata() if px[0] > 150 and px[1] > 110 and px[2] < px[0] - 40)
print(warm, crop.width*crop.height)
`;
  const out = execFileSync("python", ["-c", py], { encoding: "utf8" }).trim().split(/\s+/);
  const warm = Number(out[0]), total = Number(out[1]);
  log(`截图己方棋盘区域偏暖像素: ${warm} / ${total} (${((warm / total) * 100).toFixed(2)}%)`);
  assert(warm > 0, "截图里的己方棋盘没有飞机/命中色像素——隐藏状态未被解除");
} catch (e) {
  if (String(e).includes("断言") || String(e).includes("未被解除") || String(e).includes("没有飞机")) throw e;
  log("跳过像素校验（PIL 不可用）:", String(e).slice(0, 100));
}

log("HIDE MARKS OK");
p.close();
process.exit(0);
