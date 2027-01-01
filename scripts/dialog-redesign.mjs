// 三个弹窗改版验证：人机对战设置 / 创建房间设置 / 加入房间的宽度、字号、控件高度与截图。
import assert from "node:assert/strict";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/dialog-redesign";
const port = Number(process.argv[3] || 9222);
const p = await connect(port, outDir);
await p.waitFor(`!!document.querySelector('.mode.ready')`, 10000, "主页出现");
await sleep(600);

const px = (expr) => p.evaluate(`parseFloat(getComputedStyle(${expr}).fontSize)`);

// 1) 人机对战 · 开局设置
assert(await p.clickByText("人机对战", ".mode-panel"), "找不到人机对战");
await p.waitFor(`!!document.querySelector('.setup-dialog.solo')`, 4000, "人机对战设置弹窗");
await sleep(300);
const solo = await p.evaluate(`(() => {
  const d = document.querySelector('.setup-dialog.solo').getBoundingClientRect();
  const segs = [...document.querySelectorAll('.setup-dialog .seg')].map(b => { const r = b.getBoundingClientRect(); const s = getComputedStyle(b); return { h: Math.round(r.height), fs: parseFloat(s.fontSize) }; });
  const btns = [...document.querySelectorAll('.sd-foot .btn')].map(b => { const r = b.getBoundingClientRect(); const s = getComputedStyle(b); return { h: Math.round(r.height), fs: parseFloat(s.fontSize), color: s.color }; });
  const x = document.querySelector('.sd-x').getBoundingClientRect();
  return {
    w: Math.round(d.width), h: Math.round(d.height),
    title: parseFloat(getComputedStyle(document.querySelector('.sd-head b')).fontSize),
    label: parseFloat(getComputedStyle(document.querySelector('.sd-sec')).fontSize),
    desc: parseFloat(getComputedStyle(document.querySelector('.setup-desc')).fontSize),
    segs, btns, close: Math.round(x.width),
  };
})()`);
console.log("solo dialog:", JSON.stringify(solo));
assert(solo.w >= 620 && solo.w <= 700, `人机弹窗宽度异常：${solo.w}`);
assert(solo.title === 36, `标题字号异常：${solo.title}`);
assert(solo.label === 24 && solo.desc === 24, `正文/标签字号异常：${solo.label}/${solo.desc}`);
assert(solo.segs.every((s) => s.fs === 24 && s.h >= 44 && s.h <= 56), `选项按钮异常：${JSON.stringify(solo.segs)}`);
assert(solo.btns.every((b) => b.fs === 24 && b.h >= 48 && b.h <= 60), `底部按钮异常：${JSON.stringify(solo.btns)}`);
assert(solo.btns.every((b) => b.color === "rgb(26, 36, 48)"), "底部按钮文字不是深色");
assert(solo.close >= 32, `关闭按钮过小：${solo.close}`);
await p.shot("dialog-solo.png");

// 默认选项必须是经典制（只有机头能击毁）+ 普通·追打
const defSegs = await p.evaluate(`[...document.querySelectorAll('.setup-dialog .seg.on')].map(b => b.innerText.trim())`);
console.log("default:", defSegs);
assert(defSegs.some((t) => t.includes("经典制")) && defSegs.some((t) => t.includes("普通·追打")), `默认选项异常：${JSON.stringify(defSegs)}`);
// 切换规则 / 机器人看选中态与描述变化
assert(await p.clickByText("结构损伤制", ".setup-dialog"), "找不到结构损伤制");
assert(await p.clickByText("困难·算格", ".setup-dialog"), "找不到困难·算格");
await sleep(200);
const picked = await p.evaluate(`[...document.querySelectorAll('.setup-dialog .seg.on')].map(b => b.innerText.trim())`);
console.log("picked:", picked);
assert(picked.join("/").includes("结构损伤制") && picked.join("/").includes("困难·算格"), "选项选中态异常");
assert((await p.text(".setup-dialog .setup-desc")).includes("机体值"), "描述未随规则变化");
await p.shot("dialog-solo-changed.png");
// 还原默认选项
await p.clickByText("经典制", ".setup-dialog");
await p.clickByText("普通·追打", ".setup-dialog");
await p.clickSel(".setup-dialog .sd-x");
assert(await p.evaluate(`!document.querySelector('.setup-dialog')`), "人机弹窗未关闭");

// 2) 创建房间 · 开局设置
assert(await p.clickByText("创建房间", ".mode-panel"), "找不到创建房间");
await p.waitFor(`!!document.querySelector('.setup-dialog.room')`, 4000, "创建房间设置弹窗");
await sleep(300);
const room = await p.evaluate(`(() => {
  const d = document.querySelector('.setup-dialog.room').getBoundingClientRect();
  const note = document.querySelector('.sd-room-note');
  return { w: Math.round(d.width), h: Math.round(d.height), hasBot: [...document.querySelectorAll('.sd-sec')].some(s => s.innerText.includes('机器人')), noteFs: parseFloat(getComputedStyle(note).fontSize) };
})()`);
console.log("room dialog:", JSON.stringify(room));
assert(room.w === 640, `创建房间弹窗宽度异常：${room.w}`);
assert(!room.hasBot, "创建房间弹窗不应出现机器人选项");
assert(room.noteFs === 24, `说明字号异常：${room.noteFs}`);
await p.shot("dialog-room.png");
await p.clickSel(".setup-dialog .sd-x");
assert(await p.evaluate(`!document.querySelector('.setup-dialog')`), "创建房间弹窗未关闭");

// 3) 加入房间：6 格验证码式房号框
assert(await p.clickByText("加入房间", ".mode-panel"), "找不到加入房间");
await p.waitFor(`!!document.querySelector('.join-dialog')`, 4000, "加入房间弹窗");
await sleep(300);
const join = await p.evaluate(`(() => {
  const d = document.querySelector('.join-dialog').getBoundingClientRect();
  const cells = [...document.querySelectorAll('.join-dialog .otp-cell')].map(c => { const r = c.getBoundingClientRect(); const s = getComputedStyle(c); return { w: Math.round(r.width), h: Math.round(r.height), fs: parseFloat(s.fontSize) }; });
  const addr = document.querySelectorAll('.join-dialog .sd-input')[1];
  const ar = addr.getBoundingClientRect();
  const label = parseFloat(getComputedStyle(document.querySelector('.join-dialog .sd-field > span')).fontSize);
  return { w: Math.round(d.width), h: Math.round(d.height), cells, addrH: Math.round(ar.height), addrFs: parseFloat(getComputedStyle(addr).fontSize), label };
})()`);
console.log("join dialog:", JSON.stringify(join));
assert(join.w === 600, `加入房间弹窗宽度异常：${join.w}`);
assert(join.cells.length === 6, `房号格子不是 6 个：${join.cells.length}`);
assert(join.cells.every((c) => c.h === 64 && c.fs === 36 && c.w >= 56), `房号格子尺寸异常：${JSON.stringify(join.cells)}`);
assert(join.addrH === 52 && join.addrFs === 30, `地址输入框异常：${join.addrH}/${join.addrFs}`);
assert(join.label === 24, `标签字号异常：${join.label}`);
await p.shot("dialog-join.png");

// 输入 3 位：前 3 格显示数字、第 4 格为光标位、加入按钮禁用
await p.typeInto(".join-dialog .sd-input", "123");
await sleep(180);
const partial = await p.evaluate(`(() => ({
  cells: [...document.querySelectorAll('.join-dialog .otp-cell')].map(c => c.innerText.trim()),
  active: [...document.querySelectorAll('.join-dialog .otp-cell')].findIndex(c => c.classList.contains('active')),
  caret: !!document.querySelector('.join-dialog .otp-cell.active .otp-caret'),
  joinDisabled: document.querySelector('.sd-foot .btn:not(.ghost)').disabled,
}))()`);
console.log("partial:", JSON.stringify(partial));
assert(partial.cells.join("|") === "1|2|3|||", `格子显示异常：${partial.cells.join("|")}`);
assert(partial.active === 3 && partial.caret, "第 4 格没有光标位");
assert(partial.joinDisabled, "房号不足 6 位时“加入”应禁用");
await p.shot("dialog-join-typed.png");

// 不足 6 位按 Enter：内联错误 24px
await p.evaluate(`document.querySelector('.join-dialog .sd-input').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))`);
await sleep(180);
const hasErr = await p.evaluate(`(() => { const e = document.querySelector('.join-dialog .sd-err'); return e ? { fs: parseFloat(getComputedStyle(e).fontSize), text: e.innerText } : null; })()`);
console.log("join error:", hasErr);
assert(hasErr && hasErr.fs === 24 && hasErr.text.includes("6 位"), "内联错误提示异常");
await p.shot("dialog-join-err.png");

// 填满 6 位：6 格填满且“加入”可用
await p.typeInto(".join-dialog .sd-input", "123456");
await sleep(180);
const full = await p.evaluate(`(() => ({
  cells: [...document.querySelectorAll('.join-dialog .otp-cell')].map(c => c.innerText.trim()),
  active: [...document.querySelectorAll('.join-dialog .otp-cell')].some(c => c.classList.contains('active')),
  joinDisabled: document.querySelector('.sd-foot .btn:not(.ghost)').disabled,
  err: !!document.querySelector('.join-dialog .sd-err'),
}))()`);
console.log("full:", JSON.stringify(full));
assert(full.cells.join("") === "123456", `6 格未填满：${full.cells.join("")}`);
assert(!full.active, "填满 6 位后不应再有光标位");
assert(!full.joinDisabled, "填满 6 位后“加入”应可用");
assert(!full.err, "修改房号后旧的错误提示未清除");
await p.shot("dialog-join-full.png");

console.log("DIALOG REDESIGN OK");
p.close();
process.exit(0);
