// 场景性能基线测量（真实 release 窗口，CDP 驱动）：
// 记录 4 个场景的私有内存（应用 + WebView2 进程树，PowerShell 统计）与 rAF 帧率：
//   home（主页，含 PixiJS 太空人演示）→ deploy（人机部署界面，空棋盘）→ battle（对战中）→ lobby（茶水间大厅）。
// 用法（应用需已带 --remote-debugging-port=<port> 启动并停在主页；窗口保持可见、前台、不要最小化）：
//   node scripts/measure-scenes.mjs <port> [outDir=ui-shots/perf-m3]
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { connect, sleep } from "./cdp.mjs";

const port = process.argv[2] ? Number(process.argv[2]) : 9222;
const outDir = process.argv[3] || "ui-shots/perf-m3";
fs.mkdirSync(outDir, { recursive: true });

const p = await connect(port, outDir);
const meta = await p.evaluate(`({ ua: navigator.userAgent, w: innerWidth, h: innerHeight, dpr: devicePixelRatio, screen: screen.width + 'x' + screen.height, cores: navigator.hardwareConcurrency })`);
console.log("meta:", JSON.stringify(meta));

const psMem = () => {
  const script = `
$ErrorActionPreference = 'Stop'
$app = Get-Process gongwei-kongxi -ErrorAction SilentlyContinue | Sort-Object StartTime -Descending | Select-Object -First 1
if (-not $app) { Write-Output 'null'; exit 0 }
$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
$seen = @{}; $res = @(); $q = New-Object System.Collections.Generic.Queue[int]; $q.Enqueue($app.Id)
while ($q.Count -gt 0) {
  $cur = $q.Dequeue()
  foreach ($x in $all) {
    if ($x.ParentProcessId -eq $cur -and $x.ProcessId -ne $app.Id -and -not $seen.ContainsKey([int]$x.ProcessId)) {
      $seen[[int]$x.ProcessId] = $true; $res += $x; $q.Enqueue([int]$x.ProcessId)
    }
  }
}
$items = @()
$g = Get-Process -Id $app.Id -ErrorAction SilentlyContinue
if ($g) { $items += [pscustomobject]@{ n = 'app'; p = [math]::Round($g.PrivateMemorySize64 / 1MB, 1); w = [math]::Round($g.WorkingSet64 / 1MB, 1) } }
foreach ($d in $res) {
  $gp = Get-Process -Id $d.ProcessId -ErrorAction SilentlyContinue
  if ($gp) { $items += [pscustomobject]@{ n = ($d.Name -replace '\\.exe$', ''); p = [math]::Round($gp.PrivateMemorySize64 / 1MB, 1); w = [math]::Round($gp.WorkingSet64 / 1MB, 1) } }
}
$appP = ($items | Where-Object { $_.n -eq 'app' } | Measure-Object -Property p -Sum).Sum
$wvP = ($items | Where-Object { $_.n -ne 'app' } | Measure-Object -Property p -Sum).Sum
[pscustomobject]@{
  totalPrivMB = [math]::Round(($appP + $wvP), 1)
  appPrivMB = [math]::Round($appP, 1)
  wvPrivMB = [math]::Round($wvP, 1)
  totalWsMB = [math]::Round((($items | Measure-Object -Property w -Sum).Sum), 1)
  procs = $items.Count
  detail = (($items | ForEach-Object { "$($_.n):$($_.p)" }) -join ' ')
} | ConvertTo-Json -Compress
`;
  const out = execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim();
  const line = out.split(/\r?\n/).filter((l) => l.startsWith("{")).pop();
  return line ? JSON.parse(line) : null;
};

const fpsExpr = (ms) => `new Promise((res) => {
  const t = []; const t0 = performance.now();
  function f(ts) {
    t.push(ts);
    if (ts - t0 < ${ms}) requestAnimationFrame(f);
    else {
      const d = [];
      for (let i = 1; i < t.length; i++) d.push(t[i] - t[i - 1]);
      d.sort((a, b) => a - b);
      return res({ frames: t.length, elapsedMs: Math.round(ts - t0), fps: +(((t.length - 1) / ((ts - t0) / 1000)) || 0).toFixed(1), p50: +(d[Math.floor(d.length * 0.5)] || 0).toFixed(1), p95: +(d[Math.floor(d.length * 0.95)] || 0).toFixed(1), max: +(d[d.length - 1] || 0).toFixed(1) });
    }
  }
  requestAnimationFrame(f);
})`;

const results = [];
async function sample(name, shotName) {
  const fps = await p.evaluate(fpsExpr(5000));
  const mem = psMem();
  const shot = await p.shot(shotName);
  const row = { scene: name, fps: fps.fps, frames: fps.frames, elapsedMs: fps.elapsedMs, frameP50Ms: fps.p50, frameP95Ms: fps.p95, frameMaxMs: fps.max, totalPrivMB: mem.totalPrivMB, appPrivMB: mem.appPrivMB, wvPrivMB: mem.wvPrivMB, totalWsMB: mem.totalWsMB, procs: mem.procs, detail: mem.detail, shot: path.basename(shot) };
  results.push(row);
  console.log(`[${name}] fps=${row.fps} (p50=${row.frameP50Ms}ms p95=${row.frameP95Ms}ms max=${row.frameMaxMs}ms frames=${row.frames}) | private=${row.totalPrivMB}MB (app ${row.appPrivMB} + webview ${row.wvPrivMB}, procs ${row.procs}) ws=${row.totalWsMB}MB`);
  return row;
}

const ON_HOME = `[...document.querySelectorAll('button')].some(b => b.textContent.includes('人机对战')) && !document.querySelector('.gs')`;
const onHome = () => p.evaluate(ON_HOME);
if (!(await onHome())) {
  await p.evaluate(`location.reload()`);
  await p.waitFor(ON_HOME, 8000, "回到主页");
}
await sleep(1500);

// ---------- 1. 主页 ----------
await sample("home", "perf-01-home.png");

// ---------- 2. 人机部署（空棋盘）：先点“人机对战”再在开局设置弹窗里确认 ----------
if (!(await p.clickByText("人机对战"))) throw new Error("找不到可点的“人机对战”按钮");
await p.waitFor(`!!document.querySelector('.setup-dialog')`, 3000, "开局设置弹窗出现");
if (!(await p.clickByText("开始对战", ".setup-dialog"))) throw new Error("开局设置弹窗里找不到“开始对战”");
await p.waitFor(`!!document.querySelector('.draw-panel') && document.querySelectorAll('.board')[0]?.querySelectorAll('.cell').length === 100`, 6000, "部署界面出现");
await sleep(1800);
await sample("deploy", "perf-02-deploy.png");

// ---------- 3. 对战中 ----------
await p.dragNose(0, 2, 2, 2);
await p.dragNose(0, 7, 3, 7);
await p.dragNose(7, 2, 4, 2);
await sleep(300);
if (!(await p.clickByText("封存机库"))) throw new Error("封存机库按钮不可用");
await p.waitFor(`!!document.querySelector('.dice-card')`, 5000, "掷骰界面出现");
for (let i = 0; i < 8; i++) {
  await p.evaluate(`document.querySelector('.dice-card .md-btn')?.click()`);
  await sleep(980);
  if (await p.evaluate(`!!document.querySelector('.dice-card .md-banner.yes')`)) break;
  await sleep(150);
}
await p.evaluate(`document.querySelector('.dice-card .md-btn')?.click()`); // 开始对战
await p.waitFor(`!document.querySelector('.dice-card')`, 5000, "进入对战");
await sleep(2400); // 机器人先手时等它打完第一发

// 对战中空闲采样（含 5 秒内的机器人回合计时）
await sample("battle-idle", "perf-03-battle-idle.png");

// 开炮瞬间的帧率窗口（点格 -> 点发射，量 1.4 秒内 rAF 间隔）
let fireSamples = [];
for (let round = 0; round < 6; round++) {
  if (await p.evaluate(`!!document.querySelector('.result-card')`)) break;
  await p.evaluate(`(() => {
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
  const canFire = await p.evaluate(`(() => { const b = document.querySelector('.fire-btn'); return !!b && !b.disabled; })()`);
  if (!canFire) {
    await sleep(400);
    continue;
  }
  const label = await p.evaluate(`document.querySelector('.fire-btn')?.textContent.replace(/\\s+/g, ' ').trim()`);
  if (round === 0) await p.evaluate(`window.__fpsFire = (${fpsExpr(1400)})`);
  await p.evaluate(`document.querySelector('.fire-btn')?.click()`);
  if (round === 0) {
    const f = await p.evaluate(`window.__fpsFire`);
    fireSamples.push({ label, ...f });
    console.log(`[battle-shot] btn="${label}" fps=${f.fps} frames=${f.frames} p95=${f.p95}ms max=${f.max}ms`);
  }
  await sleep(1100);
}
const memMid = psMem();
const shotMid = await p.shot("perf-04-battle-mid.png");
results.push({ scene: "battle-mid", note: "6 次开炮后（含机器人回合）", totalPrivMB: memMid.totalPrivMB, appPrivMB: memMid.appPrivMB, wvPrivMB: memMid.wvPrivMB, totalWsMB: memMid.totalWsMB, procs: memMid.procs, detail: memMid.detail, shot: path.basename(shotMid) });
console.log(`[battle-mid] private=${memMid.totalPrivMB}MB (app ${memMid.appPrivMB} + webview ${memMid.wvPrivMB}, procs ${memMid.procs}) ws=${memMid.totalWsMB}MB`);

// ---------- 4. 茶水间 ----------
await p.evaluate(`location.reload()`);
await p.waitFor(ON_HOME, 8000, "回到主页");
await sleep(1200);
if (!(await p.clickByText("茶水间"))) throw new Error("找不到可点的“茶水间”按钮");
await p.waitFor(`!!document.querySelector('.gs.lb') && !!document.querySelector('.lb-dot.on')`, 10000, "茶水间大厅就绪");
await sleep(1500);
await sample("lobby", "perf-05-lobby.png");

const summary = {
  when: new Date().toISOString(),
  exe: "src-tauri/target/release/gongwei-kongxi.exe",
  meta,
  conditions: "release 构建；Windows 桌面窗口可见且前台；rAF 采样 5 s（battle-shot 为 1.4 s 开炮窗口）；内存为应用 + WebView2 后代进程树私有内存之和，PowerShell Get-Process 统计",
  results,
  battleShot: fireSamples,
};
fs.writeFileSync(path.join(outDir, "scene-metrics.json"), JSON.stringify(summary, null, 2));
console.log("saved", path.join(outDir, "scene-metrics.json"));
p.close();
