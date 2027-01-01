import assert from "node:assert/strict";
import { connect, sleep } from "./cdp.mjs";
const outDir = process.argv[2] || "ui-shots/classic-default";
const port = Number(process.argv[3] || 9222);
const p = await connect(port, outDir);
await p.send("Page.reload");
await p.waitFor(`!!document.querySelector('.mode.ready')`, 12000, "主页出现");
await sleep(400);

// 1) 人机弹窗默认：经典制 + 普通·追打
assert(await p.clickByText("人机对战", ".mode-panel"), "找不到人机对战");
await p.waitFor(`!!document.querySelector('.setup-dialog.solo')`, 4000, "人机弹窗");
await sleep(250);
const def = await p.evaluate(`[...document.querySelectorAll('.setup-dialog .seg.on')].map(b => b.innerText.trim())`);
const desc = await p.text(".setup-dialog .setup-desc");
console.log("dialog default:", JSON.stringify(def), "|", desc);
assert(def.some((t) => t.includes("经典制")) && def.some((t) => t.includes("普通·追打")), "默认选项不是经典制+追打");
assert(desc.includes("默认玩法") && desc.includes("只有机头能击毁"), "默认规则描述异常：" + desc);
await p.shot("classic-setup.png");

// 2) 开始对局 → 布阵面板 / 图例都按经典制文案
assert(await p.clickByText("开始对战", ".setup-dialog"), "找不到开始对战");
await p.waitFor(`!!document.querySelector('.dp-mode')`, 8000, "进入布阵界面");
await sleep(500);
const info = await p.evaluate(`(() => {
  const mode = document.querySelector('.dp-mode')?.innerText.trim();
  const rows = [...document.querySelectorAll('.part-row')].map(r => r.innerText.replace(/\\s+/g, ' ').trim());
  const lgs = [...document.querySelectorAll('.lg-item')].map(r => r.innerText.replace(/\\s+/g, ' ').trim());
  const lgTitles = [...document.querySelectorAll('.lg-item')].map(r => r.title);
  return { mode, rows, lgs, lgTitles };
})()`);
console.log("deploy:", JSON.stringify(info));
assert(info.mode === "经典制", `布阵面板规则名不是经典制：${info.mode}`);
assert(info.rows.some((t) => t.includes("轻伤印记")) && info.rows.some((t) => t.includes("重伤印记")), "部位说明未按经典制改写");
assert(!info.rows.some((t) => /−[12]/.test(t)), "经典制下部位说明不应出现 −1/−2：" + JSON.stringify(info.rows));
await p.shot("classic-deploy.png");
console.log("CLASSIC DEFAULT OK");
p.close();
process.exit(0);
