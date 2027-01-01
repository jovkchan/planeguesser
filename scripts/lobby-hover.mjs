// 茶水间顶栏按钮悬停配色验证：黄色主按钮悬停保持深色字可读，工具按钮悬停变黄字。
import assert from "node:assert/strict";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/lobby-hover";
const port = Number(process.argv[3] || 9222);
const p = await connect(port, outDir);
await p.waitFor(`!!document.querySelector('.mode.ready')`, 10000, "主页出现");
await sleep(500);

assert(await p.clickByText("茶水间", ".mode-panel"), "找不到茶水间入口");
await p.waitFor(`!!document.querySelector('.lb-btn.add')`, 12000, "茶水间出现");
await sleep(700);

const styleOf = (selector) =>
  p.evaluate(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!el) return null;
    const cs = getComputedStyle(el);
    return { color: cs.color, bg: cs.backgroundColor, border: cs.borderColor };
  })()`);

const hover = async (selector) => {
  const r = await p.rectOf(selector);
  await p.mouse("mouseMoved", r.x, r.y, { buttons: 0 });
  await sleep(250);
};

// 1) 加入房间（黄底主按钮）
await hover(".lb-btn.add:not(.lb-create)");
const join = await styleOf(".lb-btn.add:not(.lb-create)");
console.log("hover 加入房间:", join);
assert.equal(join.color, "rgb(26, 36, 48)", "加入房间悬停文字不是深色");
assert.equal(join.bg, "rgb(255, 211, 107)", "加入房间悬停底色未加深");
await p.shot("hover-join.png");

// 2) 创建房间（黄底主按钮）
await hover(".lb-create");
const create = await styleOf(".lb-create");
console.log("hover 创建房间:", create);
assert.equal(create.color, "rgb(26, 36, 48)", "创建房间悬停文字不是深色");
assert.equal(create.bg, "rgb(255, 211, 107)", "创建房间悬停底色未加深");
await p.shot("hover-create.png");

// 3) 工具按钮（深色幽灵，悬停变黄字）
await hover(`[class="lb-btn"]`);
const tool = await styleOf(`[class="lb-btn"]`);
console.log("hover 工具按钮(隐身):", tool);
assert.equal(tool.color, "rgb(242, 193, 78)", "工具按钮悬停文字未变黄");
assert.equal(tool.bg, "rgb(19, 46, 38)", "工具按钮悬停底色不应变成黄色");

// 4) 移开鼠标恢复常态
await p.mouse("mouseMoved", 4, 4, { buttons: 0 });
await sleep(250);
const rest = await styleOf(".lb-btn.add:not(.lb-create)");
console.log("常态 加入房间:", rest);
assert.equal(rest.color, "rgb(26, 36, 48)", "加入房间常态文字不是深色");
assert.equal(rest.bg, "rgb(242, 193, 78)", "加入房间常态底色不是黄底");

console.log("LOBBY HOVER OK");
p.close();
process.exit(0);
