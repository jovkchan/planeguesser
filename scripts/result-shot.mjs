// 结算弹窗「截图」验证：按钮存在 → 点击 → 保存 PNG 到图片\工位空袭 → 校验文件是有效 PNG。
import assert from "node:assert/strict";
import fs from "node:fs";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/result-shot";
const port = Number(process.argv[3] || 9222);
const p = await connect(port, outDir);
await p.waitFor(`!!document.querySelector('.result-card')`, 10000, "结算弹窗出现");
await sleep(400);

// 1) 按钮存在
const btns = await p.textAll(".result-card .mr-btns button");
console.log("result buttons:", btns);
assert(btns.some((t) => t.includes("截图")), "结算弹窗缺少“截图”按钮");
await p.shot("before-click.png");

// 2) 点击截图，等待保存结果
assert(await p.clickByText("截图", ".result-card"), "点击截图按钮失败");
await p.waitFor(`!!document.querySelector('.result-card .mr-shot')`, 8000, "截图保存提示");
await sleep(300);
const msg = await p.evaluate(`(() => {
  const el = document.querySelector('.result-card .mr-shot');
  return { text: el.innerText, bad: el.classList.contains('bad') };
})()`);
console.log("shot message:", msg);
assert(!msg.bad, `截图失败：${msg.text}`);
const m = msg.text.match(/已保存战局截图(?:（已隐藏结算弹窗）)?：(.+\.png)$/);
assert(m, `保存提示里没有 PNG 路径：${msg.text}`);
const file = m[1].trim();
assert(fs.existsSync(file), `截图文件不存在：${file}`);
const buf = fs.readFileSync(file);
console.log("file:", file, "bytes:", buf.length);
assert(buf.length > 8000, `截图文件过小：${buf.length}`);
assert(buf.subarray(0, 8).toString("hex") === "89504e470d0a1a0a", "文件不是 PNG");
// PNG IHDR：宽高在 16..24 字节（大端）
const w = buf.readUInt32BE(16);
const h = buf.readUInt32BE(20);
console.log("png size:", w, "x", h);
assert(w >= 1200 && h >= 700, `截图分辨率异常：${w}x${h}`);
await p.shot("after-click.png");

// 3) 截图后弹窗恢复显示
const restored = await p.evaluate(`(() => {
  const ov = document.querySelector('.overlay');
  const card = document.querySelector('.result-card');
  if (!ov || !card) return null;
  const cs = getComputedStyle(ov);
  const r = card.getBoundingClientRect();
  return { hidden: ov.classList.contains('shot-hidden'), vis: cs.visibility, w: Math.round(r.width), h: Math.round(r.height) };
})()`);
console.log("overlay restored:", restored);
assert(restored && !restored.hidden && restored.vis === "visible" && restored.w > 300 && restored.h > 200, "截图后结算弹窗未恢复显示");

// 4) 保存的图里不应有米白色结算卡片：用 PIL 采样画面中心像素（有弹窗时中心必为米白纸色）
try {
  const { execFileSync } = await import("node:child_process");
  const py = `from PIL import Image; im=Image.open(r"${file}").convert("RGB"); print(im.getpixel((im.width//2, im.height//2)))`;
  const px = execFileSync("python", ["-c", py], { encoding: "utf8" }).trim();
  console.log("center pixel:", px);
  const [r, g, b] = px.replace(/[()]/g, "").split(",").map((n) => Number(n.trim()));
  const paperish = r > 215 && g > 195 && b > 160;
  assert(!paperish, `截图中心像素仍是结算卡片纸色 (${px})，弹窗未被隐藏`);
} catch (e) {
  if (String(e).includes("断言") || String(e).includes("paperish") || String(e).includes("结算卡片")) throw e;
  console.log("skip pixel check (PIL unavailable):", String(e).slice(0, 80));
}

console.log("RESULT SHOT OK");
p.close();
process.exit(0);
