// 首页改版验证：无动画画布、右侧竖排四入口、真实日期 + 周一/三/五日报提醒、帮助浮层与开局弹窗接线。
import assert from "node:assert/strict";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots/home-redesign";
const port = Number(process.argv[3] || 9222);
const p = await connect(port, outDir);
await p.waitFor(`!!document.querySelector('.mode.ready')`, 10000, "主页出现");
await sleep(1000);

// 1) 首页不再挂载人间大炮动画
const anim = await p.evaluate(`({
  demo: !!document.querySelector('.demo-panel'),
  canvas: !!document.querySelector('.stage-box canvas'), // 白板 canvas 不属于动画
  replay: !!document.querySelector('.replay-btn'),
})`);
console.log("anim:", anim);
assert(!anim.demo && !anim.canvas && !anim.replay, "首页仍存在动画画布/再看一次");

// 2) 顶栏：真实星期/年月日 + 周一/三/五日报提醒
const chips = await p.textAll(".chip");
console.log("chips:", chips);
const d = new Date();
const week = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"][d.getDay()];
const reportDay = [1, 3, 5].includes(d.getDay());
assert(!chips.some((c) => c.includes("星期几") || c.includes("哪年几月几日")), "仍显示占位日期");
assert(chips.some((c) => c.includes(week)), "星期与本机日期不一致");
assert(chips.some((c) => c.includes(`${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`)), "年月日与本机日期不一致");
const report = await p.evaluate(`!!document.querySelector('.chip.report')`);
console.log("reportDay:", reportDay, "chip:", report);
assert.equal(report, reportDay, `日报提醒显示不符合周一/三/五规则（今天 ${week}）`);
if (reportDay) {
  const reportText = await p.text(".chip.report");
  assert(reportText.includes("写日报"), "日报提醒文案缺失");
  const bg = await p.evaluate(`getComputedStyle(document.querySelector('.chip.report')).backgroundColor`);
  assert.equal(bg, "rgb(207, 61, 74)", "日报提醒不是醒目的红色");
}

// 3) 四个模式入口：右侧竖排、尺寸收敛
const modes = await p.textAll(".mode");
console.log("modes:", modes);
assert.equal(modes.length, 4, "模式入口不是 4 个");
assert(!modes.some((s) => /M2|M3/.test(s)), "仍显示开发阶段标签");
for (const name of ["人机对战", "创建房间", "加入房间", "茶水间"]) {
  assert(modes.some((s) => s.includes(name)), `缺少模式 ${name}`);
}
assert(await p.evaluate(`!!document.querySelector('.mode.hero')`), "主入口没有视觉强调");

const layout = await p.evaluate(`(() => {
  const card = document.querySelector('.id-card').getBoundingClientRect();
  const mp = document.querySelector('.mode-panel').getBoundingClientRect();
  const btns = [...document.querySelectorAll('.mode')].map(b => b.getBoundingClientRect());
  return {
    cardRight: Math.round(card.right), cardLeft: Math.round(card.left), mpLeft: Math.round(mp.left), mpWidth: Math.round(mp.width),
    btnWidths: btns.map(b => Math.round(b.width)),
    btnHeights: btns.map(b => Math.round(b.height)),
    btnTops: btns.map(b => Math.round(b.top)),
    btnLefts: btns.map(b => Math.round(b.left)),
    viewportW: window.innerWidth,
  };
})()`);
console.log("layout:", layout);
assert.equal(layout.mpLeft, layout.cardLeft, "模式入口与工号牌不在同一侧");
assert(layout.mpLeft < layout.viewportW / 2, "模式入口应位于左侧栏");
assert.equal(layout.mpWidth, 216, `模式栏宽度异常：${layout.mpWidth}`);
const sameCol = layout.btnLefts.every((x) => x === layout.btnLefts[0]);
const vertical = layout.btnTops.every((y, i) => i === 0 || y > layout.btnTops[i - 1]);
assert(sameCol && vertical, "四个入口不是右侧竖排");
assert(layout.btnHeights.every((h) => h >= 40 && h <= 88), `入口高度不在 40–88px：${layout.btnHeights}`);
assert(layout.btnWidths.every((w) => w <= 360), `入口宽度过大：${layout.btnWidths}`);

// 4) 工号牌仍可换一换 / 改昵称
assert(await p.evaluate(`!!document.querySelector('.id-card .profile-avatar svg')`), "工号牌头像缺失");
assert(await p.evaluate(`!!document.querySelector('.id-card .btn')`), "工号牌按钮缺失");

await p.shot("home-01.png");

// 5) 帮助浮层（排版已补齐）
await p.clickSel(".home-help");
await p.waitFor(`!!document.querySelector('.home-helpbox')`, 4000, "帮助浮层");
const helpStyle = await p.evaluate(`(() => {
  const sec = document.querySelector('.home-helpbox .lb-helpsec p');
  const head = document.querySelector('.home-helpbox .lb-helphead b');
  if (!sec || !head) return null;
  return { p: parseFloat(getComputedStyle(sec).fontSize), b: parseFloat(getComputedStyle(head).fontSize) };
})()`);
console.log("help style:", helpStyle);
assert(helpStyle && helpStyle.p === 12 && helpStyle.b === 24, `帮助浮层字号异常：${JSON.stringify(helpStyle)}`);
await p.shot("home-02-help.png");
await p.clickSel(".home-helpbox .sd-x");
assert(await p.evaluate(`!document.querySelector('.home-helpbox')`), "帮助浮层未关闭");

// 6) 人机对战 → 开局设置弹窗
await p.clickByText("人机对战");
await p.waitFor(`!!document.querySelector('.setup-dialog')`, 4000, "开局设置弹窗");
await p.shot("home-03-setup.png");
await p.clickSel(".setup-dialog .sd-x");
assert(await p.evaluate(`!document.querySelector('.setup-dialog')`), "开局设置弹窗未关闭");

console.log("HOME REDESIGN OK");
p.close();
process.exit(0);
