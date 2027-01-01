// 极简 CDP 工具：通过 WebView2 远程调试端口驱动真实窗口并截图，供 M3 冒烟脚本复用。
import fs from "node:fs";
import path from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function listPages(port) {
  const hosts = ["[::1]", "127.0.0.1"];
  for (const host of hosts) {
    try {
      const res = await fetch(`http://${host}:${port}/json/list`, { signal: AbortSignal.timeout(1500) });
      const list = await res.json();
      return list.filter((t) => t.type === "page" && t.webSocketDebuggerUrl);
    } catch {
      /* 换下一个地址重试 */
    }
  }
  return [];
}

/** 列出该调试端口下的所有页面目标（主窗口、被 @ 弹窗窗口等）。 */
export async function pages(port) {
  return listPages(port);
}

async function findTarget(port) {
  for (let i = 0; i < 60; i++) {
    const list = await listPages(port);
    if (list.length) return list[0];
    await sleep(250);
  }
  throw new Error(`找不到端口 ${port} 的 WebView 调试目标`);
}

/**
 * 连接端口上的主窗口页面。应用启动时会预建一个隐藏的 @ 弹窗页（同一 url/title），
 * 所以依次尝试每个目标，用页面根节点区分：弹窗页根上是 .mp-root。
 */
export async function connect(port, outDir) {
  let list = [];
  for (let i = 0; i < 60; i++) {
    list = await listPages(port);
    if (list.length) break;
    await sleep(250);
  }
  if (!list.length) throw new Error(`找不到端口 ${port} 的 WebView 调试目标`);
  for (const t of list) {
    const p = await attach(t, outDir);
    try {
      const isPopup = await p.evaluate(`window.__GWS_POPUP__ === true`);
      if (!isPopup) return p;
      p.close();
    } catch {
      // 页面还没起完：先留着，继续试下一个
      p.close();
    }
  }
  // 全是弹窗页（异常情况）：退回第一个
  return attach(list[0], outDir);
}

/** 连接指定的 CDP 目标（例如通过 pages(port) 找到的弹窗页）。 */
export async function attach(target, outDir) {
  fs.mkdirSync(outDir, { recursive: true });
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = () => reject(new Error("WS 连接失败"));
  });
  let seq = 0;
  const pending = new Map();
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(JSON.stringify(msg.error)));
      else resolve(msg.result);
    }
  };
  const send = (method, params = {}) => {
    const id = ++seq;
    ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
  };
  const evaluate = async (expr) => {
    const r = await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) {
      throw new Error("evaluate 失败: " + (r.exceptionDetails.exception?.description || JSON.stringify(r.exceptionDetails)));
    }
    return r.result?.value;
  };
  const shot = async (name) => {
    const r = await send("Page.captureScreenshot", { format: "png" });
    const file = path.join(outDir, name.endsWith(".png") ? name : name + ".png");
    fs.writeFileSync(file, Buffer.from(r.data, "base64"));
    console.log("shot", file);
    return file;
  };
  const mouse = async (type, x, y, extra = {}) => {
    await send("Input.dispatchMouseEvent", {
      type,
      x,
      y,
      button: type === "mouseMoved" ? (extra.buttons ? "left" : "none") : "left",
      buttons: type === "mouseReleased" ? 0 : (extra.buttons ?? 1),
      clickCount: 1,
    });
  };
  const clickAt = async (x, y) => {
    await mouse("mouseMoved", x, y, { buttons: 0 });
    await mouse("mousePressed", x, y, { buttons: 1 });
    await mouse("mouseReleased", x, y, { buttons: 0 });
  };
  const rectOf = async (selector) => {
    const r = await evaluate(
      `(() => { const el = document.querySelector(${JSON.stringify(selector)}); if (!el) return null; const b = el.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2, w: b.width, h: b.height }; })()`,
    );
    if (!r) throw new Error(`找不到元素 ${selector}`);
    return r;
  };
  const clickSel = async (selector) => {
    const r = await rectOf(selector);
    await clickAt(r.x, r.y);
    await sleep(120);
  };
  const cellCenter = async (r, c, boardIndex = 0) => {
    const res = await evaluate(
      `(() => { const el = document.querySelectorAll('.board')[${boardIndex}]?.querySelector('.cell[data-r="${r}"][data-c="${c}"]'); if (!el) return null; const b = el.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`,
    );
    if (!res) throw new Error(`找不到格子 ${r},${c} (board ${boardIndex})`);
    return res;
  };
  const clickCell = async (r, c, boardIndex = 0) => {
    const p = await cellCenter(r, c, boardIndex);
    await clickAt(p.x, p.y);
    await sleep(150);
  };
  const dragNose = async (noseR, noseC, toR, toC) => {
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
  };
  const clickByText = (text, scope = "document") =>
    evaluate(
      `(() => { const root = ${scope === "document" ? "document" : `document.querySelector(${JSON.stringify(scope)})`}; if (!root) return false; const b = [...root.querySelectorAll('button')].find(x => x.textContent.includes(${JSON.stringify(text)}) && !x.disabled); if (!b) return false; b.click(); return true; })()`,
    );
  const typeInto = async (selector, text) => {
    // React 受控输入：用原生 setter 赋值再派发 input 事件
    const ok = await evaluate(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return false;
      el.focus();
      const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
      setter ? setter.call(el, ${JSON.stringify(text)}) : (el.value = ${JSON.stringify(text)});
      el.dispatchEvent(new Event("input", { bubbles: true }));
      return true;
    })()`);
    if (!ok) throw new Error(`找不到输入框 ${selector}`);
    await sleep(80);
  };
  const pressEnter = async (selector) => {
    const r = await rectOf(selector);
    await mouse("mouseMoved", r.x, r.y, { buttons: 0 });
    await mouse("mousePressed", r.x, r.y, { buttons: 1 });
    await mouse("mouseReleased", r.x, r.y, { buttons: 0 });
    await sleep(60);
    await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 });
    await send("Input.dispatchKeyEvent", { type: "char", text: "\r" });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 });
    await sleep(120);
  };
  const waitFor = async (expr, timeout = 6000, label = expr) => {
    const t0 = Date.now();
    while (Date.now() - t0 < timeout) {
      if (await evaluate(expr)) return true;
      await sleep(120);
    }
    throw new Error("等待超时: " + label);
  };
  const text = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)})?.innerText.replace(/\\n+/g, ' / ') ?? null`);
  const textAll = (selector) => evaluate(`[...document.querySelectorAll(${JSON.stringify(selector)})].map(e => e.innerText.replace(/\\n+/g, ' / '))`);

  await send("Runtime.enable");
  await send("Page.enable");
  return { targetId: target.id, targetTitle: target.title, targetUrl: target.url, send, evaluate, shot, mouse, clickAt, rectOf, clickSel, cellCenter, clickCell, dragNose, clickByText, typeInto, pressEnter, waitFor, text, textAll, close: () => ws.close() };
}
