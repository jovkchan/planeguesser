// 茶水间顶栏按钮尺寸一致性与弹窗按钮文字可读性验证。
import assert from "node:assert/strict";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/lobby-buttons";
const port = Number(process.argv[3] || 9222);
const p = await connect(port, outDir);
await p.waitFor(`!!document.querySelector('.mode.ready')`, 10000, "主页出现");

assert(
  await p.evaluate(`(() => { const b = [...document.querySelectorAll('.mode')].find(x => x.innerText.includes('茶水间') && !x.disabled); if (!b) return false; b.click(); return true; })()`),
  "找不到茶水间按钮",
);
await p.waitFor(`!!document.querySelector('.lb-actions')`, 8000, "茶水间顶栏");
await sleep(500);

const dims = await p.evaluate(`[...document.querySelectorAll('.lb-actions button')].map(b => {
  const r = b.getBoundingClientRect();
  const s = getComputedStyle(b);
  return { text: b.innerText.trim(), w: Math.round(r.width), h: Math.round(r.height), fs: s.fontSize, color: s.color };
})`);
console.log("top buttons:", dims);
assert.equal(new Set(dims.map((d) => d.h)).size, 1, "顶栏按钮高度不一致");
assert.equal(new Set(dims.map((d) => d.fs)).size, 1, "顶栏按钮字号不一致");
await p.shot("lobby-head.png");

async function checkDialog(openExpr, shotName) {
  assert(await p.evaluate(openExpr), `无法打开弹窗 ${shotName}`);
  await p.waitFor(`!!document.querySelector('.sd-foot .btn')`, 4000, "弹窗按钮");
  const btns = await p.evaluate(`[...document.querySelectorAll('.sd-foot .btn')].map(b => {
    const s = getComputedStyle(b);
    return { text: b.innerText.trim(), color: s.color, bg: s.backgroundColor, fs: s.fontSize };
  })`);
  console.log(shotName, btns);
  assert(btns.every((b) => b.color === "rgb(26, 36, 48)"), "弹窗按钮文字不是深色");
  await p.shot(shotName);
  await p.clickSel(".sd-foot .btn.ghost");
  await p.waitFor(`!document.querySelector('.sd-foot .btn')`, 4000, "弹窗关闭");
}

await checkDialog(`(() => { const b = document.querySelector('.lb-create'); if (!b || b.disabled) return false; b.click(); return true; })()`, "create-dialog.png");
await checkDialog(`(() => { const b = document.querySelector('.lb-btn.add:not(.lb-create)'); if (!b || b.disabled) return false; b.click(); return true; })()`, "join-dialog.png");

console.log("LOBBY BUTTONS OK");
p.close();
process.exit(0);
