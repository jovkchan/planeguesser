// 通过 WebView2 远程调试端口驱动真实窗口做一次界面冒烟并截图。
// 用法：
//   1) 先以环境变量 WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222 启动 gongwei-kongxi.exe
//   2) node scripts/visual-smoke.mjs <输出目录> [端口]
// 脚本会真实点击界面（人机对战 → 拖拽画 3 架士字机 → 封存 → 掷骰 → 开炮 → 自动打到结算）。
import fs from "node:fs";
import path from "node:path";
import { connect, sleep } from "./cdp.mjs";

const outDir = process.argv[2] || "ui-shots";
const port = process.argv[3] || "9222";
fs.mkdirSync(outDir, { recursive: true });

// connect() 会跳过应用启动时预建的隐藏 @ 弹窗页，连到主窗口
const P = await connect(port, outDir);
const send = (method, params = {}) => P.send(method, params);

const evaluate = (expr) => P.evaluate(expr);
const shot = (name) => P.shot(name).then(() => {});

const mouse = (type, x, y, extra = {}) =>
  send("Input.dispatchMouseEvent", {
    type,
    x,
    y,
    button: type === "mouseMoved" ? (extra.buttons ? "left" : "none") : "left",
    buttons: type === "mouseReleased" ? 0 : extra.buttons ?? 1,
    clickCount: 1,
  });

async function cellCenter(r, c) {
  const res = await evaluate(
    `(() => { const el = document.querySelectorAll('.board')[0]?.querySelector('.cell[data-r="${r}"][data-c="${c}"]'); if (!el) return null; const b = el.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`,
  );
  if (!res) throw new Error(`找不到格子 ${r},${c}`);
  return res;
}

async function clickCell(r, c) {
  const p = await cellCenter(r, c);
  await mouse("mouseMoved", p.x, p.y, { buttons: 0 });
  await mouse("mousePressed", p.x, p.y, { buttons: 1 });
  await mouse("mouseReleased", p.x, p.y, { buttons: 0 });
  await sleep(120);
}

async function dragNose(noseR, noseC, toR, toC) {
  const a = await cellCenter(noseR, noseC);
  const b = await cellCenter(toR, toC);
  await mouse("mouseMoved", a.x, a.y, { buttons: 0 });
  await mouse("mousePressed", a.x, a.y, { buttons: 1 });
  const steps = 4;
  for (let i = 1; i <= steps; i++) {
    await mouse("mouseMoved", a.x + ((b.x - a.x) * i) / steps, a.y + ((b.y - a.y) * i) / steps, { buttons: 1 });
    await sleep(30);
  }
  await mouse("mouseReleased", b.x, b.y, { buttons: 0 });
  await sleep(280);
}

const clickByText = (text) =>
  evaluate(
    `(() => { const b = [...document.querySelectorAll('button')].find(x => x.textContent.includes(${JSON.stringify(text)}) && !x.disabled); if (!b) return false; b.click(); return true; })()`,
  );

async function waitFor(expr, timeout = 5000, label = expr) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeout) {
    if (await evaluate(expr)) return true;
    await sleep(120);
  }
  throw new Error("等待超时: " + label);
}

// ---------------- 场景 ----------------
const variant = process.env.GWS_SMOKE_VARIANT || "default";
await waitFor(`!!document.querySelector('.mode.ready')`, 10000, "主页出现");
console.log("title:", await evaluate("document.title"), "variant:", variant);
await shot("01-menu");

// 主页不再摆规则/机器人：点“人机对战”先弹开局设置，再按变体选择并确认
if (!(await clickByText("人机对战"))) throw new Error("找不到可点的“人机对战”按钮");
await waitFor(`!!document.querySelector('.setup-dialog')`, 3000, "人机开局设置弹窗出现");
if (variant === "classic") {
  // 切到经典制 + 简单盲射，验证规则选择与另一套规则完整闭环
  if (!(await clickByText("经典制"))) throw new Error("找不到“经典制”按钮");
  if (!(await clickByText("简单·盲射"))) throw new Error("找不到“简单·盲射”按钮");
  await sleep(150);
  console.log(
    "setup:",
    await evaluate(`[...document.querySelectorAll('.setup-dialog .seg.on')].map(b => b.textContent).join(' / ')`),
  );
  await shot("01b-menu-classic");
}

if (variant === "sharp") {
  // 第三档机器人：困难·算格（只读公开印记推断）
  if (!(await clickByText("困难·算格"))) throw new Error("找不到“困难·算格”按钮");
  await sleep(150);
  console.log(
    "setup:",
    await evaluate(`[...document.querySelectorAll('.setup-dialog .seg.on')].map(b => b.textContent).join(' / ')`),
  );
  await shot("01b-menu-sharp");
}

if (variant === "cannon") {
  // 结构损伤制 + 简单盲射：对局更长，用来验证人间大炮就绪后的 Pixi 翻滚 / 连爆特效
  if (!(await clickByText("简单·盲射"))) throw new Error("找不到“简单·盲射”按钮");
  await sleep(150);
  console.log(
    "setup:",
    await evaluate(`[...document.querySelectorAll('.setup-dialog .seg.on')].map(b => b.textContent).join(' / ')`),
  );
  await shot("01b-menu-cannon");
}

if (!(await clickByText("开始对战", ".setup-dialog"))) throw new Error("开局设置弹窗里找不到“开始对战”按钮");
await waitFor(`!!document.querySelector('.draw-panel') && document.querySelectorAll('.board')[0]?.querySelectorAll('.cell').length === 100`, 6000, "部署界面出现");
await sleep(300);
await shot("02-deploy-empty");

// 拖拽画 3 架：按住机头格向机尾方向拖
await dragNose(0, 2, 2, 2); // 朝上
console.log("after plane 1:", await evaluate(`document.querySelector('.deploy-left .bc-tag')?.textContent`));
await dragNose(0, 7, 3, 7); // 朝上
console.log("after plane 2:", await evaluate(`document.querySelector('.deploy-left .bc-tag')?.textContent`));

// 非法落点：在已占区域放一架应被拒绝并提示，且不落下
await clickCell(2, 2);
await sleep(200);
console.log("invalid placement msg:", await evaluate(`document.querySelector('.game-toast')?.textContent || '(none)'`));
console.log("after invalid:", await evaluate(`document.querySelector('.deploy-left .bc-tag')?.textContent`));

await dragNose(7, 2, 4, 2); // 向上拖 -> 朝下
console.log("after plane 3:", await evaluate(`document.querySelector('.deploy-left .bc-tag')?.textContent`));
await sleep(250);
await shot("03-deploy-3planes");

if (!(await clickByText("封存机库"))) throw new Error("封存机库按钮不可用");
await waitFor(`!!document.querySelector('.dice-card')`, 4000, "掷骰界面出现");
await shot("04-rolling");

// 掷骰直到分出先手（平手自动重掷），再点“开始对战”
for (let i = 0; i < 8; i++) {
  await evaluate(`document.querySelector('.dice-card .md-btn')?.click()`);
  await sleep(980);
  if (await evaluate(`!!document.querySelector('.dice-card .md-banner.yes')`)) break;
  await sleep(150);
}
console.log(
  "dice result:",
  await evaluate(`document.querySelector('.dice-card .md-banner')?.innerText.replace(/\\n+/g, ' / ')`),
);
await shot("04b-dice-decided");
await evaluate(`document.querySelector('.dice-card .md-btn')?.click()`); // 开始对战
await waitFor(`!document.querySelector('.dice-card')`, 4000, "进入对战");
await sleep(2300); // 机器人先手时等它打完第一发
console.log(
  "battle head:",
  await evaluate(`document.querySelector('.hud')?.innerText.replace(/\\n+/g, ' | ')`),
);
await shot("05-battle");

// 人类打一发（真实点格子 + 点发射按钮）
await evaluate(`(() => { const el = document.querySelectorAll('.board')[1]?.querySelector('.cell[data-r="5"][data-c="5"]'); el?.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true })); return true; })()`);
await sleep(200);
console.log("aim:", await evaluate(`document.querySelector('.tc-coord')?.textContent`));
await evaluate(`document.querySelector('.fire-btn')?.click()`);
await sleep(1900);
console.log(
  "log tail:",
  await evaluate(`[...document.querySelectorAll('.log-line')].slice(-3).map(e => e.textContent).join(' | ')`),
);
await shot("06-battle-after-shot");

// CapsLock 遮挡己方飞机（只影响本机画面）
await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "CapsLock", code: "CapsLock", windowsVirtualKeyCode: 20 });
await send("Input.dispatchKeyEvent", { type: "keyUp", key: "CapsLock", code: "CapsLock", windowsVirtualKeyCode: 20 });
await sleep(250);
console.log(
  "hide button now:",
  await evaluate(`document.querySelector('.caps-btn')?.innerText.replace(/\\n+/g, ' ')`),
);
await shot("07-capslock-hidden");
await clickByText("显示己方飞机");

// 自动打完：每轮选一个还没打过的敌方格 -> 可发射就点发射 -> 直到结算卡出现
// 人间大炮就绪时改用大炮（并抓拍 Pixi 特效：弹药飞行 / 太空人翻滚 / 3×3 连爆）
let fxAmmoShot = false;
let fxCannonFlight = false;
let fxCannonBurst = false;
const t0 = Date.now();
let clicks = 0;
let cannonClicks = 0;
while (Date.now() - t0 < 300000) {
  if (await evaluate(`!!document.querySelector('.result-card')`)) break;
  // 弹药选择：有大炮就绪就用大炮，否则切回纸团
  await evaluate(`(() => {
    const chips = [...document.querySelectorAll('.ammo-chip')];
    const on = chips.find(c => c.classList.contains('on'));
    const ready = chips.find(c => c.classList.contains('ready') && !c.disabled);
    const paper = chips.find(c => c.textContent.includes('纸团'));
    const want = ready || paper;
    if (want && on !== want && !want.disabled) want.click();
  })()`);
  // 人类自动打法（只用公开印记）：先追打 ! / O 周围 8 格；否则按棋盘格奇偶扫（先偶格），再扫剩余格
  await evaluate(`(() => {
    const board = document.querySelectorAll('.board')[1];
    if (!board) return false;
    const cells = [...board.querySelectorAll('.cell')];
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
  })()`);
  await sleep(160);
  const canFire = await evaluate(`(() => { const b = document.querySelector('.fire-btn'); return !!b && !b.disabled; })()`);
  if (canFire) {
    const isCannon = await evaluate(`document.querySelector('.fire-btn')?.textContent.includes('大炮') === true`);
    await evaluate(`document.querySelector('.fire-btn')?.click()`);
    clicks++;
    if (isCannon) cannonClicks++;
    if (!isCannon && !fxAmmoShot) {
      await sleep(110);
      await shot("06b-fx-ammo-flight");
      fxAmmoShot = true;
      await sleep(860);
    } else if (isCannon && !fxCannonFlight) {
      await sleep(420);
      await shot("06c-fx-astro-flight");
      fxCannonFlight = true;
      await sleep(480);
      await shot("06d-fx-cannon-burst");
      fxCannonBurst = true;
      await sleep(1500);
    } else {
      await sleep(950);
    }
  } else {
    await sleep(350);
  }
}
console.log("uiFireClicks:", clicks, "cannonClicks:", cannonClicks, "fxShots:", { fxAmmoShot, fxCannonFlight, fxCannonBurst });
const hasResult = await evaluate(`!!document.querySelector('.result-card')`);
console.log("finished:", hasResult);
if (hasResult) {
  console.log("result:", await evaluate(`document.querySelector('.result-card')?.innerText.replace(/\\n+/g, ' | ')`));
  await shot("08-result");
} else {
  await shot("08-unfinished");
}
P.close();
