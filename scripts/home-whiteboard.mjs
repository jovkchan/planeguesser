// 首页像素白板验证：三栏布局、64×40 画布、画笔粗细/颜色/橡皮、线段连续、刷新保留、清空。
import assert from "node:assert/strict";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/home-whiteboard";
const port = Number(process.argv[3] || 9222);
const p = await connect(port, outDir);
await p.waitFor(`!!document.querySelector('.mode.ready')`, 10000, "主页出现");
await p.waitFor(`!!document.querySelector('.wb-canvas')`, 4000, "白板出现");
await sleep(700);

// 1) 布局：左工号牌 300px、中白板、右模式栏
const layout = await p.evaluate(`(() => {
  const card = document.querySelector('.id-card').getBoundingClientRect();
  const board = document.querySelector('.board-panel').getBoundingClientRect();
  const modes = document.querySelector('.mode-panel').getBoundingClientRect();
  const c = document.querySelector('.wb-canvas');
  const cs = getComputedStyle(c);
  const cr = c.getBoundingClientRect();
  return {
    cardW: Math.round(card.width), cardRight: Math.round(card.right),
    boardLeft: Math.round(board.left), boardRight: Math.round(board.right), boardW: Math.round(board.width),
    modesLeft: Math.round(modes.left), modesW: Math.round(modes.width), modesTop: Math.round(modes.top),
    cardTop: Math.round(card.top), cardBottom: Math.round(card.bottom),
    cw: c.width, ch: c.height,
    dispW: Math.round(cr.width), dispH: Math.round(cr.height),
    cellPx: Number(((cr.width - 4) / 160).toFixed(2)),
    pixelated: cs.imageRendering,
    tools: [...document.querySelectorAll('.wb-tool')].map(b => b.getAttribute('aria-label')),
    toolSvgs: document.querySelectorAll('.wb-tool svg').length,
    swatches: document.querySelectorAll('.wb-swatch:not(.wb-swatch-custom)').length,
    custom: !!document.querySelector('.wb-swatch-custom'),
    barTops: [...document.querySelectorAll('.wb-bar > *')].map(el => Math.round(el.getBoundingClientRect().top + el.getBoundingClientRect().height / 2)),
    barH: Math.round(document.querySelector('.wb-bar').getBoundingClientRect().height),
    saveBtn: document.querySelector('.wb-head-btn.save')?.innerText.trim() || null,
  };
})()`);
console.log("layout:", layout);
assert.equal(layout.cardW, 216, `工号牌宽度异常：${layout.cardW}`);
assert.equal(layout.modesW, 216, `模式栏宽度异常：${layout.modesW}`);
assert.equal(layout.modesLeft, 16, `模式栏不在左侧栏：${layout.modesLeft}`);
assert(layout.modesTop >= layout.cardBottom, "模式入口应位于工号牌下方");
assert(layout.cardRight <= layout.boardLeft, "白板不在左侧栏右侧");
assert(layout.boardRight > layout.modesLeft, "白板与模式栏重叠异常");
assert.equal(layout.boardW, 1020, `白板宽度异常：${layout.boardW}`);
assert.equal(layout.cw, 160, `画布逻辑宽度异常：${layout.cw}`);
assert.equal(layout.ch, 100, `画布逻辑高度异常：${layout.ch}`);
assert(layout.cellPx >= 4.5 && layout.cellPx <= 8, `细笔像素过大：${layout.cellPx}px/格`);
assert.equal(layout.pixelated, "pixelated", "画布不是像素放大");
assert.deepEqual(layout.tools, ["细笔", "中笔", "粗笔", "自由笔", "橡皮", "网格"]);
assert.equal(layout.toolSvgs, 6, "画笔/自由笔/橡皮/网格不是图标按钮");
assert.equal(layout.swatches, 8, "固定色板数量不是 8");
assert.equal(layout.custom, true, "缺少调色盘色块");
assert(layout.barH <= 44, `工具栏超过一行：${layout.barH}px`);
assert(Math.max(...layout.barTops) - Math.min(...layout.barTops) <= 4, `工具与颜色不在同一行：${layout.barTops}`);
assert.equal(layout.saveBtn, "保存", "缺少保存按钮");
assert(layout.dispW >= 800 && layout.dispH >= 480, `白板显示尺寸未扩大：${layout.dispW}x${layout.dispH}`);
assert(layout.dispW * layout.dispH >= 400000, `白板可画面积不够：${layout.dispW * layout.dispH}`);
// 画布框比例应为 64:40（去掉 4px 边框），避免 object-fit 留白导致坐标偏移
assert(Math.abs((layout.dispW - 4) / (layout.dispH - 4) - 64 / 40) < 0.02, `画布比例异常：${layout.dispW}x${layout.dispH}`);

const rect = await p.evaluate(`(() => { const r = document.querySelector('.wb-canvas').getBoundingClientRect(); return { left: r.left, top: r.top, w: r.width, h: r.height }; })()`);
const pt = (gx, gy) => ({
  x: rect.left + 2 + ((gx + 0.5) / 160) * (rect.w - 4),
  y: rect.top + 2 + ((gy + 0.5) / 100) * (rect.h - 4),
});
const pixel = (gx, gy) =>
  p.evaluate(`(() => {
    const c = document.querySelector('.wb-canvas');
    const d = c.getContext('2d').getImageData(${gx}, ${gy}, 1, 1).data;
    return [d[0], d[1], d[2], d[3]];
  })()`);

const drag = async (cells) => {
  const a = pt(cells[0][0], cells[0][1]);
  await p.mouse("mouseMoved", a.x, a.y, { buttons: 0 });
  await p.mouse("mousePressed", a.x, a.y, { buttons: 1 });
  for (const [gx, gy] of cells.slice(1)) {
    const q = pt(gx, gy);
    await p.mouse("mouseMoved", q.x, q.y, { buttons: 1 });
    await sleep(25);
  }
  const last = cells[cells.length - 1];
  const z = pt(last[0], last[1]);
  await p.mouse("mouseReleased", z.x, z.y, { buttons: 0 });
  await sleep(180);
};

const setRange = async (v) => {
  const ok = await p.evaluate(`(() => { const el = document.querySelector('.wb-range'); if (!el) return false; const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; setter.call(el, ${JSON.stringify(String(v))}); el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  if (!ok) throw new Error("找不到自由笔滑块");
  await sleep(100);
};

/** 组合键：modifiers 位掩码 Alt=1 Ctrl=2 Meta=4 Shift=8。 */
const hotkey = async (key, code, vk, modifiers) => {
  await p.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers });
  await p.send("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers });
  await sleep(180);
};
const ctrlZ = () => hotkey("z", "KeyZ", 90, 2);
const ctrlY = () => hotkey("y", "KeyY", 89, 2);
const histState = () =>
  p.evaluate(`(() => {
    const u = document.querySelector('.wb-undo');
    const r = document.querySelector('.wb-redo');
    return {
      u: !!u && !u.disabled,
      r: !!r && !r.disabled,
      text: u && r ? [u.innerText.trim(), r.innerText.trim()] : null,
      order: [...document.querySelectorAll('.wb-head-actions .wb-head-btn')].map((b) => b.innerText.trim()),
      h: u ? Math.round(u.getBoundingClientRect().height) : 0,
      fs: u ? getComputedStyle(u).fontSize : null,
      disabledOpacity: u && u.disabled ? getComputedStyle(u).opacity : null,
    };
  })()`);

const INK = [26, 36, 48, 255];
const RED = [207, 61, 74, 255];
const YELLOW = [242, 193, 78, 255];
const ORANGE = [233, 114, 58, 255];

// 1.5) 网格开关：默认关 → 点开出现网格覆盖层并进入选中态
assert.equal(await p.evaluate(`!!document.querySelector('.wb-grid')`), false, "网格默认不应显示");
await p.clickSel('.wb-tool[aria-label="网格"]');
await sleep(150);
const grid = await p.evaluate(`(() => {
  const el = document.querySelector('.wb-grid');
  if (!el) return null;
  const cs = getComputedStyle(el);
  return { pressed: document.querySelector('.wb-tool[aria-label="网格"]').getAttribute('aria-pressed'), bg: cs.backgroundSize };
})()`);
console.log("grid on:", grid);
assert(grid && grid.pressed === "true", "网格按钮未进入开启态");
// 计算样式：每格宽 = 100%/160 = 0.625%，高 = 100%/100 = 1%（两层渐变各一组）
assert(grid.bg.includes("0.625% 1%"), `网格线尺寸不是 160×100 对应值：${grid.bg}`);
assert(grid.bg.split(",").length === 2, `网格应含横竖两层线：${grid.bg}`);

// 2) 默认墨黑细笔：从 (8,8) 拖到 (24,8)，整条线连续且只占 1 格高
await drag([[8, 8], [16, 8], [24, 8]]);
assert.deepEqual(await pixel(8, 8), INK, "起点像素不是墨黑");
assert.deepEqual(await pixel(15, 8), INK, "快速拖动中间断笔");
assert.deepEqual(await pixel(24, 8), INK, "终点像素缺失");
const above = await pixel(15, 7);
assert.equal(above[3], 0, "细笔不应染到上一行");

// 3) 换红色 + 中笔（2×2）：在 (30,6) 点一下，2×2 块都变红
await p.clickSel('.wb-swatch[aria-label="印章红"]');
await p.clickSel('.wb-tool[aria-label="中笔"]');
await drag([[30, 6]]);
for (const [x, y] of [[30, 6], [31, 6], [30, 7], [31, 7]]) {
  assert.deepEqual(await pixel(x, y), RED, `中笔 (${x},${y}) 不是红色`);
}
assert.equal((await pixel(32, 6))[3], 0, "中笔宽度超过 2 格");

// 4) 换荧光黄 + 粗笔（3×3）：画一小段
await p.clickSel('.wb-swatch[aria-label="荧光黄"]');
await p.clickSel('.wb-tool[aria-label="粗笔"]');
await drag([[14, 18], [26, 18]]);
assert.deepEqual(await pixel(20, 18), YELLOW, "粗笔中线不是黄色");
assert.deepEqual(await pixel(20, 17), YELLOW, "粗笔未覆盖上方 1 格");
assert.deepEqual(await pixel(20, 19), YELLOW, "粗笔未覆盖下方 1 格");

// 5) 换工牌橙 + 细笔，画个小方框
await p.clickSel('.wb-swatch[aria-label="工牌橙"]');
await p.clickSel('.wb-tool[aria-label="细笔"]');
await drag([[36, 12], [48, 12], [48, 24], [36, 24], [36, 12]]);
assert.deepEqual(await pixel(48, 18), ORANGE, "方框竖边缺失");
assert.equal((await pixel(42, 18))[3], 0, "方框内部不应被填充");

// 6) 橡皮：擦掉墨黑线的一段
await p.clickSel('.wb-tool[aria-label="橡皮"]');
await drag([[15, 8], [16, 8]]);
assert.equal((await pixel(15, 8))[3], 0, "橡皮未擦除 (15,8)");
assert.deepEqual(await pixel(8, 8), INK, "橡皮误伤远处像素");
// 6.2) 自由笔：点开 1–50 滑块，调到 12 格画一个 12×12 大点
await p.clickSel('.wb-tool[aria-label="自由笔"]');
await p.waitFor(`!!document.querySelector('.wb-size-pop')`, 2000, "自由笔滑块面板");
const pop = await p.evaluate(`(() => {
  const el = document.querySelector('.wb-range');
  const btn = document.querySelector('.wb-tool[aria-label="自由笔"]');
  return { min: el.min, max: el.max, step: el.step, value: el.value, shown: document.querySelector('.wb-size-val').innerText.trim(), pressed: btn.getAttribute('aria-pressed') };
})()`);
console.log("free brush pop:", pop);
assert.equal(pop.min, "1");
assert.equal(pop.max, "50");
assert.equal(pop.step, "1");
assert.equal(pop.pressed, "true", "自由笔按钮未进入选中态");
assert.equal(pop.shown, pop.value, "滑块数值显示与 value 不一致");
await p.shot("home-whiteboard-brush-pop.png");
await setRange(12);
assert.equal(await p.evaluate(`document.querySelector('.wb-size-val').innerText.trim()`), "12", "滑块调到 12 后显示未更新");
await drag([[120, 60]]);
// 12×12：起点 120-floor(11/2)=115，覆盖 115..126；y 55..66
assert.deepEqual(await pixel(115, 55), ORANGE, "自由笔 12 格左上角缺失");
assert.deepEqual(await pixel(126, 66), ORANGE, "自由笔 12 格右下角缺失");
assert.equal((await pixel(114, 60))[3], 0, "自由笔覆盖超过 12 格（左）");
assert.equal((await pixel(127, 60))[3], 0, "自由笔覆盖超过 12 格（右）");

// 上限 50 可调并显示（画布上落笔会把弹层收起，这里重新点开自由笔）
await p.clickSel('.wb-tool[aria-label="自由笔"]');
await p.waitFor(`!!document.querySelector('.wb-size-pop')`, 2000, "自由笔滑块面板（再次打开）");
await setRange(50);
assert.equal(await p.evaluate(`document.querySelector('.wb-size-val').innerText.trim()`), "50", "滑块调到 50 后显示未更新");
await setRange(12);

await p.shot("home-whiteboard.png");

// 6.4) 网格可反复开关（关闭 → 消失；再开 → 出现），保留开启截图
await p.clickSel('.wb-tool[aria-label="网格"]');
await sleep(120);
assert.equal(await p.evaluate(`!!document.querySelector('.wb-grid')`), false, "网格关闭后覆盖层仍在");
await p.clickSel('.wb-tool[aria-label="网格"]');
await sleep(120);
assert.equal(await p.evaluate(`!!document.querySelector('.wb-grid')`), true, "网格再次开启失败");
await p.shot("home-whiteboard-grid.png");

// 6.45) 调色盘：第 9 个彩虹色块 → 取色面板（色相 + 十六进制）→ 自定义颜色落笔
await p.clickSel('.wb-tool[aria-label="细笔"]');
await p.clickSel(".wb-swatch-custom");
await p.waitFor(`!!document.querySelector('.wb-color-pop')`, 2000, "调色盘面板");
const cpop = await p.evaluate(`(() => ({
  sv: !!document.querySelector('.wb-color-pop .wb-sv'),
  hueMin: document.querySelector('.wb-hue')?.min,
  hueMax: document.querySelector('.wb-hue')?.max,
  hex: document.querySelector('.wb-hex')?.value,
  pressed: document.querySelector('.wb-swatch-custom')?.getAttribute('aria-pressed'),
}))()`);
console.log("color pop:", cpop);
assert(cpop.sv, "调色盘缺少饱和度/明度取色区");
assert(cpop.hueMin === "0" && cpop.hueMax === "359", `色相滑块范围异常：${cpop.hueMin}-${cpop.hueMax}`);
assert(/^#[0-9A-F]{6}$/.test(cpop.hex), `十六进制输入框初值异常：${cpop.hex}`);
assert(cpop.pressed === "true", "调色盘按钮未处于展开态");

// 色相滑到 240：输入框与预览色跟随变化
await p.evaluate(`(() => { const el = document.querySelector('.wb-hue'); const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; setter.call(el, '240'); el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
await sleep(120);
const hueHex = await p.evaluate(`document.querySelector('.wb-hex').value`);
console.log("hue 240 hex:", hueHex);
assert.equal(hueHex, "#5C5CFF", `色相 240 对应颜色异常：${hueHex}`);

// 直接输入十六进制 #123456，预览色同步
await p.evaluate(`(() => { const el = document.querySelector('.wb-hex'); const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; setter.call(el, '#123456'); el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
await sleep(120);
const prevBg = await p.evaluate(`getComputedStyle(document.querySelector('.wb-color-prev')).backgroundColor`);
console.log("preview bg:", prevBg);
assert.equal(prevBg, "rgb(18, 52, 86)", `自定义颜色预览异常：${prevBg}`);
assert(await p.evaluate(`document.querySelector('.wb-swatch-custom').classList.contains('on')`), "自定义色块未高亮");

// 用自定义色 #123456 画 1 格，像素精确等于该色
await drag([[70, 85]]);
assert.deepEqual(await pixel(70, 85), [18, 52, 86, 255], "自定义颜色落笔像素不正确");
assert.equal((await pixel(71, 85))[3], 0, "自定义色细笔覆盖超过 1 格");
await p.shot("home-whiteboard-color.png");

// 点画布外收起调色盘
await p.clickSel('.wb-tool[aria-label="细笔"]');
await sleep(150);
assert.equal(await p.evaluate(`!!document.querySelector('.wb-color-pop')`), false, "点外部后调色盘未收起");

// 6.5) 保存白板：弹窗勾选背景（带网格 / 白底 / 透明底，可多选）
await p.clickSel(".wb-head-btn.save");
await p.waitFor(`!!document.querySelector('.wb-save-dialog')`, 3000, "保存白板弹窗");
const pick0 = await p.evaluate(`(() => {
  const opts = [...document.querySelectorAll('.wb-save-opt')];
  return {
    labels: opts.map((o) => o.querySelector('b').innerText.trim()),
    checks: opts.map((o) => o.querySelector('input').checked),
    btn: document.querySelector('.wb-save-btn.pri').innerText.trim(),
  };
})()`);
console.log("save dialog:", pick0);
assert.deepEqual(pick0.labels, ["带网格", "白底", "透明底"], `背景选项异常：${pick0.labels}`);
assert.deepEqual(pick0.checks, [true, false, true], `默认勾选异常：${pick0.checks}`);
assert.equal(pick0.btn, "保存 2 张");

const toggleOpt = async (label) => {
  const ok = await p.evaluate(`(() => { const opt = [...document.querySelectorAll('.wb-save-opt')].find((o) => o.querySelector('b').innerText.trim() === ${JSON.stringify(label)}); if (!opt) return false; opt.querySelector('input').click(); return true; })()`);
  if (!ok) throw new Error(`找不到背景选项 ${label}`);
  await sleep(100);
};
// 全不选：按钮禁用
await toggleOpt("带网格");
await toggleOpt("透明底");
let st = await p.evaluate(`({ btn: document.querySelector('.wb-save-btn.pri').innerText.trim(), disabled: document.querySelector('.wb-save-btn.pri').disabled })`);
assert.equal(st.btn, "保存 0 张");
assert.equal(st.disabled, true, "未选任何背景时保存按钮应禁用");
// 三项全选：按钮显示 保存 3 张
await toggleOpt("带网格");
await toggleOpt("白底");
await toggleOpt("透明底");
st = await p.evaluate(`({ btn: document.querySelector('.wb-save-btn.pri').innerText.trim(), disabled: document.querySelector('.wb-save-btn.pri').disabled })`);
assert.equal(st.btn, "保存 3 张");
assert.equal(st.disabled, false);
await p.shot("home-whiteboard-save-dialog.png");

assert(await p.clickByText("保存 3 张", ".wb-save-dialog"), "保存弹窗里找不到“保存 3 张”");
await p.waitFor(`!!document.querySelector('.wb-toast')`, 5000, "白板保存提示");
await sleep(250);
assert.equal(await p.evaluate(`!!document.querySelector('.wb-save-dialog')`), false, "保存后弹窗未关闭");
const toast = await p.evaluate(`(() => { const el = document.querySelector('.wb-toast'); return { text: el.innerText, bad: el.classList.contains('bad') }; })()`);
console.log("save toast:", toast);
assert(!toast.bad, `保存白板失败：${toast.text}`);
const tlines = toast.text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
assert(tlines[0].includes("已保存 3 张白板"), `保存提示未说明 3 张：${toast.text}`);
const pickPath = (label) => (tlines.find((l) => l.startsWith(label)) || "").split("：").pop()?.trim() || "";
const gridPath = pickPath("带网格");
const whitePath = pickPath("白底");
const plainPath = pickPath("透明底");
console.log("plain:", plainPath, "| white:", whitePath, "| grid:", gridPath);
assert(plainPath.endsWith("_透明底.png"), `透明底文件名异常：${plainPath}`);
assert(whitePath.endsWith("_白底.png"), `白底文件名异常：${whitePath}`);
assert(gridPath.endsWith("_带网格.png"), `带网格文件名异常：${gridPath}`);
const fs = await import("node:fs");
for (const f of [plainPath, whitePath, gridPath]) {
  assert(fs.existsSync(f), `白板图片不存在：${f}`);
  const buf = fs.readFileSync(f);
  assert(buf.subarray(0, 8).toString("hex") === "89504e470d0a1a0a", `不是 PNG：${f}`);
  assert.equal(buf.readUInt32BE(16), 960, `宽度异常：${f}`);
  assert.equal(buf.readUInt32BE(20), 600, `高度异常：${f}`);
  assert(buf.length > 2000, `文件过小：${f}`);
  console.log("png:", f, buf.length, "bytes");
}
await p.shot("home-whiteboard-save.png");

// 像素校验（PIL）：透明底透明、白底纯白无网格、带网格有纸底与网格线，三者笔迹一致
const { execFileSync } = await import("node:child_process");
const py = [
  "from PIL import Image",
  `p = Image.open(r"${plainPath}").convert("RGBA")`,
  `w = Image.open(r"${whitePath}").convert("RGBA")`,
  `g = Image.open(r"${gridPath}").convert("RGBA")`,
  "print('plain_corner', p.getpixel((0, 0)))",
  "print('plain_ink', p.getpixel((422, 512)))",
  "print('white_corner', w.getpixel((0, 0)))",
  "print('white_side', w.getpixel((6, 3)))",
  "print('white_ink', w.getpixel((422, 512)))",
  "print('grid_corner', g.getpixel((0, 0)))",
  "print('grid_cell', g.getpixel((3, 3)))",
  "print('grid_line', g.getpixel((6, 3)))",
  "print('grid_ink', g.getpixel((422, 512)))",
].join("\n");
const out = execFileSync("python", ["-c", py], { encoding: "utf8" }).trim().split(/\r?\n/);
console.log("pixels:", out.join(" | "));
const vals = {};
for (const l of out) {
  const k = l.split(" ")[0];
  vals[k] = l.split("(")[1].split(")")[0].split(",").map((n) => Number(n.trim()));
}
assert(vals.plain_corner[3] === 0, `透明底图空白处不透明：${vals.plain_corner}`);
assert(vals.plain_ink.join(",") === "18,52,86,255", `透明底图笔迹像素异常：${vals.plain_ink}`);
assert(vals.white_corner.join(",") === "255,255,255,255", `白底图角不是纯白：${vals.white_corner}`);
assert(vals.white_side.join(",") === "255,255,255,255", `白底图不应有网格线：${vals.white_side}`);
assert(vals.white_ink.join(",") === "18,52,86,255", `白底图笔迹像素异常：${vals.white_ink}`);
assert(vals.grid_corner[3] === 255, `带网格图角不是不透明：${vals.grid_corner}`);
assert(vals.grid_cell.join(",") === "255,253,244,255", `带网格图纸底异常：${vals.grid_cell}`);
assert(vals.grid_line[3] === 255 && vals.grid_line[0] < 250 && vals.grid_line[0] > 180, `带网格图网格线异常：${vals.grid_line}`);
assert(vals.grid_ink.join(",") === "18,52,86,255", `带网格图笔迹像素异常：${vals.grid_ink}`);

// 再次点保存 → 取消：不写文件、弹窗关闭
await p.clickSel(".wb-head-btn.save");
await p.waitFor(`!!document.querySelector('.wb-save-dialog')`, 3000, "保存弹窗（再次打开）");
assert(await p.clickByText("取消", ".wb-save-dialog"), "找不到取消按钮");
await sleep(150);
assert.equal(await p.evaluate(`!!document.querySelector('.wb-save-dialog')`), false, "取消后弹窗未关闭");

// 7) 刷新后画作保留（本机 localStorage）
await p.send("Page.reload");
await p.waitFor(`!!document.querySelector('.wb-canvas')`, 8000, "刷新后白板出现");
await sleep(900);
assert.deepEqual(await pixel(30, 6), RED, "刷新后红色块丢失");
assert.deepEqual(await pixel(20, 18), YELLOW, "刷新后黄色线丢失");
assert.equal((await pixel(15, 8))[3], 0, "刷新后橡皮结果丢失");
assert.deepEqual(await pixel(70, 85), [18, 52, 86, 255], "刷新后自定义色像素丢失");
assert(await p.evaluate(`document.querySelector('.wb-swatch-custom').classList.contains('on')`), "刷新后自定义颜色未保持选中");

// 8) 清空
await p.clickSel(".wb-clear");
await sleep(200);
for (const [x, y] of [[8, 8], [30, 6], [20, 18], [48, 18]]) {
  assert.equal((await pixel(x, y))[3], 0, `清空后 (${x},${y}) 仍有像素`);
}
await p.clickSel(".wb-head-btn.save");
await sleep(250);
const emptyToast = await p.evaluate(`(() => { const el = document.querySelector('.wb-toast'); return el ? { text: el.innerText, bad: el.classList.contains('bad') } : null; })()`);
console.log("empty save toast:", emptyToast);
assert(emptyToast && emptyToast.bad && emptyToast.text.includes("空的"), "空白白板保存应给出提示");
assert.equal(await p.evaluate(`!!document.querySelector('.wb-save-dialog')`), false, "空白白板不应弹出保存弹窗");
await p.shot("home-whiteboard-empty.png");
await p.send("Page.reload");
await p.waitFor(`!!document.querySelector('.wb-canvas')`, 8000, "清空后刷新白板出现");
await sleep(900);
assert.equal((await pixel(30, 6))[3], 0, "清空后刷新又出现旧画");

// 9) 撤销 / 重做：按钮 + Ctrl+Z / Ctrl+Y
// 刷新后历史不继承：按钮齐备但初始均禁用
let hs = await histState();
console.log("history initial:", hs);
assert.deepEqual(hs.order, ["撤销", "重做", "保存", "清空"], `面板头部按钮顺序异常：${hs.order}`);
assert.deepEqual(hs.text, ["撤销", "重做"], "撤销/重做按钮文案异常");
assert.equal(hs.u, false, "刷新后撤销按钮应为禁用");
assert.equal(hs.r, false, "刷新后重做按钮应为禁用");
assert.equal(hs.h, 26, `撤销按钮高度应与保存/清空一致（26）：${hs.h}`);
assert.equal(hs.fs, "12px", `撤销按钮字号应与保存/清空一致（12px）：${hs.fs}`);
assert(Number(hs.disabledOpacity) < 0.5, `禁用态应明显变淡：${hs.disabledOpacity}`);

// 笔画 A（红）与笔画 B（墨黑）
await p.clickSel('.wb-swatch[aria-label="印章红"]');
await p.clickSel('.wb-tool[aria-label="细笔"]');
await sleep(80);
await drag([[10, 12], [14, 12], [18, 12], [22, 12]]);
assert.deepEqual(await pixel(15, 12), RED, "撤销测试：笔画 A 未画出");
assert.equal((await pixel(15, 16))[3], 0, "撤销测试：笔画 A 附近不应有像素");
await p.clickSel('.wb-swatch[aria-label="墨黑"]');
await sleep(80);
await drag([[10, 20], [14, 20], [18, 20], [22, 20]]);
assert.deepEqual(await pixel(15, 20), INK, "撤销测试：笔画 B 未画出");
hs = await histState();
assert(hs.u && !hs.r, `落笔后应可撤销、不可重做：${JSON.stringify(hs)}`);
await p.shot("home-whiteboard-undo-enabled.png");

// Ctrl+Z 撤销 B，A 保留
await ctrlZ();
assert.equal((await pixel(15, 20))[3], 0, "Ctrl+Z 未撤销笔画 B");
assert.deepEqual(await pixel(15, 12), RED, "Ctrl+Z 不应影响笔画 A");
hs = await histState();
assert(hs.u && hs.r, `撤销一步后应可撤销且可重做：${JSON.stringify(hs)}`);

// 再 Ctrl+Z 撤销 A → 撤销按钮禁用
await ctrlZ();
assert.equal((await pixel(15, 12))[3], 0, "第二次 Ctrl+Z 未撤销笔画 A");
hs = await histState();
assert(!hs.u && hs.r, `撤销到底后撤销应禁用、重做仍可用：${JSON.stringify(hs)}`);

// Ctrl+Y 重做 A
await ctrlY();
assert.deepEqual(await pixel(15, 12), RED, "Ctrl+Y 未重做笔画 A");
assert.equal((await pixel(15, 20))[3], 0, "Ctrl+Y 只应重做一步");
hs = await histState();
assert(hs.u && hs.r, `重做一步后仍应可继续重做：${JSON.stringify(hs)}`);

// 按钮「重做」→ B 回来；按钮「撤销」→ B 消失
await p.clickSel(".wb-redo");
await sleep(180);
assert.deepEqual(await pixel(15, 20), INK, "点击重做按钮未恢复笔画 B");
hs = await histState();
assert(hs.u && !hs.r, `重做到头后重做按钮应禁用：${JSON.stringify(hs)}`);
await p.clickSel(".wb-undo");
await sleep(180);
assert.equal((await pixel(15, 20))[3], 0, "点击撤销按钮未撤销笔画 B");
assert.deepEqual(await pixel(15, 12), RED, "点击撤销按钮误伤笔画 A");

// 清空也可撤销
await p.clickSel(".wb-clear");
await sleep(200);
assert.equal((await pixel(15, 12))[3], 0, "清空后仍有笔画 A");
hs = await histState();
assert(hs.u && !hs.r, `清空后应可撤销且清空重做：${JSON.stringify(hs)}`);
await ctrlZ();
assert.deepEqual(await pixel(15, 12), RED, "Ctrl+Z 未撤销「清空」");
assert.equal((await pixel(15, 20))[3], 0, "撤销「清空」只应回到清空前那一刻（此时 B 已被撤销）");
hs = await histState();
assert(hs.u && hs.r, `撤销清空后应可继续撤销并重做清空：${JSON.stringify(hs)}`);

// 撤销后落新笔 → 重做栈清空（当前色为墨黑）
await drag([[10, 30], [14, 30], [18, 30], [22, 30]]);
assert.deepEqual(await pixel(15, 30), INK, "新笔画 C 未画出");
assert.equal((await pixel(15, 20))[3], 0, "撤销 B 后新笔画前 B 不应存在");
hs = await histState();
assert(hs.u && !hs.r, `落新笔后重做栈应清空（重做「清空」记录不应保留）：${JSON.stringify(hs)}`);

// 输入框里 Ctrl+Z 不拦截：调色盘 HEX 输入聚焦时不应撤销画布
await p.clickSel(".wb-swatch-custom");
await p.waitFor(`!!document.querySelector('.wb-hex')`, 2000, "调色盘面板");
const focused = await p.evaluate(`(() => { const el = document.querySelector('.wb-hex'); el.focus(); return document.activeElement === el; })()`);
assert(focused, "HEX 输入框未聚焦");
const before = await histState();
await ctrlZ();
assert.deepEqual(await pixel(15, 30), INK, "HEX 输入框内按 Ctrl+Z 不应撤销白板");
const after = await histState();
assert.equal(after.r, before.r, "HEX 输入框内按 Ctrl+Z 不应改变历史栈");
assert.equal(after.u, before.u, "HEX 输入框内按 Ctrl+Z 不应改变历史栈");
await hotkey("Escape", "Escape", 27, 0);
await sleep(120);
assert.equal(await p.evaluate(`!!document.querySelector('.wb-color-pop')`), false, "Esc 未关闭调色盘");

// 刷新：画作保留，历史归零（撤销/重做重新禁用）
await p.send("Page.reload");
await p.waitFor(`!!document.querySelector('.wb-canvas')`, 8000, "撤销测试后刷新白板出现");
await sleep(900);
assert.deepEqual(await pixel(15, 30), INK, "刷新后笔画 C 丢失");
assert.deepEqual(await pixel(15, 12), RED, "刷新后笔画 A 丢失");
assert.equal((await pixel(15, 20))[3], 0, "刷新后已撤销的笔画 B 不应回来");
hs = await histState();
assert(!hs.u && !hs.r, `刷新后历史应清空：${JSON.stringify(hs)}`);
await p.shot("home-whiteboard-undo-initial.png");

console.log("HOME WHITEBOARD OK");
p.close();
process.exit(0);
