import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { inTauri } from "../profile";

/** 白板像素格：逻辑分辨率 160×100（细笔约 5px，足够细），放大时保持像素锐利。 */
const COLS = 160;
const ROWS = 100;
const STORE_KEY = "gws.whiteboard.v1";
const GRID_KEY = "gws.whiteboard.grid";
const BRUSH_KEY = "gws.whiteboard.brush";
const COLOR_KEY = "gws.whiteboard.color";
const CUSTOM_KEY = "gws.whiteboard.custom";
/** 导出保存时的放大倍数：160×100 → 960×600 最近邻，白底。 */
const EXPORT_SCALE = 6;
const MIN_SIZE = 1;
const MAX_SIZE = 50;
/** 撤销/重做历史步数上限（每步 160×100 ImageData ≈ 64KB）。 */
const HISTORY_CAP = 60;

const PALETTE: { name: string; color: string }[] = [
  { name: "墨黑", color: "#1a2430" },
  { name: "印章红", color: "#cf3d4a" },
  { name: "工牌橙", color: "#e9723a" },
  { name: "荧光黄", color: "#f2c14e" },
  { name: "薄荷绿", color: "#3fa98a" },
  { name: "茶水蓝", color: "#4e7188" },
  { name: "加班紫", color: "#8a63b8" },
  { name: "纸白", color: "#fffdf4" },
];

type BrushMode = "thin" | "mid" | "thick" | "custom";
type ToolKind = "thin" | "mid" | "thick" | "free" | "eraser";

const PRESETS: { mode: BrushMode; size: number; label: string; icon: ToolKind }[] = [
  { mode: "thin", size: 1, label: "细笔", icon: "thin" },
  { mode: "mid", size: 2, label: "中笔", icon: "mid" },
  { mode: "thick", size: 3, label: "粗笔", icon: "thick" },
];

/** 橡皮像素图标（8×8 像素格：斜放的橡皮 + 底线）。 */
const ERASER_PIXELS: [number, number][] = [
  [4, 1], [5, 1], [6, 1],
  [3, 2], [4, 2], [5, 2], [6, 2],
  [2, 3], [3, 3], [4, 3], [5, 3],
  [1, 4], [2, 4], [3, 4], [4, 4],
  [0, 5], [1, 5], [2, 5], [3, 5],
];

/** 8×8 像素图标：细/中/粗用 2×2、4×4、6×6 方块；自由笔用递大的点表示可调尺寸；橡皮用斜块+底线。 */
function ToolIcon({ kind }: { kind: ToolKind }) {
  if (kind === "eraser") {
    return (
      <svg viewBox="0 0 8 8" width="24" height="24" shapeRendering="crispEdges" aria-hidden="true">
        {ERASER_PIXELS.map(([x, y]) => (
          <rect key={`${x}-${y}`} x={x} y={y} width="1" height="1" fill="currentColor" />
        ))}
        <rect x="0" y="7" width="8" height="1" fill="currentColor" />
      </svg>
    );
  }
  if (kind === "free") {
    return (
      <svg viewBox="0 0 8 8" width="24" height="24" shapeRendering="crispEdges" aria-hidden="true">
        <rect x="1" y="6" width="1" height="1" fill="currentColor" />
        <rect x="3" y="4" width="2" height="2" fill="currentColor" />
        <rect x="5" y="1" width="3" height="3" fill="currentColor" />
      </svg>
    );
  }
  const size = kind === "thin" ? 2 : kind === "mid" ? 4 : 6;
  const off = (8 - size) / 2;
  return (
    <svg viewBox="0 0 8 8" width="24" height="24" shapeRendering="crispEdges" aria-hidden="true">
      <rect x={off} y={off} width={size} height={size} fill="currentColor" />
    </svg>
  );
}

/** 网格开关图标（8×8 像素格线）。 */
function GridIcon() {
  return (
    <svg viewBox="0 0 8 8" width="24" height="24" shapeRendering="crispEdges" aria-hidden="true">
      <path d="M0 0h1v8H0zM3 0h1v8H3zM7 0h1v8H7zM0 0h8v1H0zM0 3h8v1H0zM0 7h8v1H0z" fill="currentColor" />
    </svg>
  );
}

function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

type Hsv = { h: number; s: number; v: number };

function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
  const c = v * s;
  const hp = (((h % 360) + 360) % 360) / 60;
  const x = c * (1 - Math.abs((hp % 2) - 1));
  let r = 0;
  let g = 0;
  let b = 0;
  if (hp < 1) [r, g, b] = [c, x, 0];
  else if (hp < 2) [r, g, b] = [x, c, 0];
  else if (hp < 3) [r, g, b] = [0, c, x];
  else if (hp < 4) [r, g, b] = [0, x, c];
  else if (hp < 5) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  const m = v - c;
  return [Math.round((r + m) * 255), Math.round((g + m) * 255), Math.round((b + m) * 255)];
}

function rgbToHex(r: number, g: number, b: number): string {
  const h2 = (n: number) => clamp(Math.round(n), 0, 255).toString(16).padStart(2, "0");
  return `#${h2(r)}${h2(g)}${h2(b)}`;
}

function hsvToHex(h: number, s: number, v: number): string {
  const [r, g, b] = hsvToRgb(h, s, v);
  return rgbToHex(r, g, b);
}

function isHex(v: string): boolean {
  return /^#[0-9a-fA-F]{6}$/.test(v);
}

function hexToHsv(hex: string): Hsv {
  const r = parseInt(hex.slice(1, 3), 16) / 255;
  const g = parseInt(hex.slice(3, 5), 16) / 255;
  const b = parseInt(hex.slice(5, 7), 16) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  let h = 0;
  if (d > 0) {
    if (max === r) h = 60 * (((g - b) / d) % 6);
    else if (max === g) h = 60 * ((b - r) / d + 2);
    else h = 60 * ((r - g) / d + 4);
  }
  if (h < 0) h += 360;
  return { h, s: max === 0 ? 0 : d / max, v: max };
}

function stampOf(d: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}-${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
}

/** 首页中间的像素白板：细/中/粗 + 自由笔（滑块 1–50）、橡皮、网格、保存为 PNG。 */
export default function Whiteboard() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const frameRef = useRef<HTMLDivElement>(null);
  const sizeWrapRef = useRef<HTMLDivElement>(null);
  const colorWrapRef = useRef<HTMLDivElement>(null);
  const svRef = useRef<HTMLCanvasElement>(null);
  const svDraggingRef = useRef(false);
  const drawingRef = useRef(false);
  const lastRef = useRef<{ x: number; y: number } | null>(null);
  /** 当前这一笔落笔前的画布快照（抬笔时入撤销栈）。 */
  const strokeBeforeRef = useRef<ImageData | null>(null);
  const undoStackRef = useRef<ImageData[]>([]);
  const redoStackRef = useRef<ImageData[]>([]);
  const [, setHistTick] = useState(0);
  const toastTimer = useRef<number | null>(null);
  const [color, setColor] = useState(PALETTE[0].color);
  const [brushMode, setBrushMode] = useState<BrushMode>("thin");
  const [customSize, setCustomSize] = useState(8);
  const [eraser, setEraser] = useState(false);
  const [sizeOpen, setSizeOpen] = useState(false);
  const [colorOpen, setColorOpen] = useState(false);
  const [hsv, setHsv] = useState<Hsv>({ h: 335, s: 0.64, v: 1 });
  const [hexDraft, setHexDraft] = useState("#FF66A3");
  const [gridOn, setGridOn] = useState(false);
  const [saveMsg, setSaveMsg] = useState<{ text: string; bad: boolean } | null>(null);
  /** 保存弹窗：勾选要导出的背景（可多选）。 */
  const [saveOpen, setSaveOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [savePick, setSavePick] = useState({ grid: true, white: false, plain: true });

  const presetSize = PRESETS.find((p) => p.mode === brushMode)?.size ?? 1;
  /** 当前实际笔触边长（格）：自由笔取滑块值，其余取预设。 */
  const brush = brushMode === "custom" ? customSize : presetSize;
  /** 调色盘当前颜色与是否正在用自定义色。 */
  const customHex = hsvToHex(hsv.h, hsv.s, hsv.v);
  const isCustomColor = !PALETTE.some((p) => p.color === color.toLowerCase());

  useEffect(
    () => () => {
      if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    },
    [],
  );

  const say = (text: string, bad: boolean) => {
    setSaveMsg({ text, bad });
    if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setSaveMsg(null), bad ? 6000 : 5000);
  };

  /** 在逻辑坐标 (gx, gy) 盖下一个 size×size 的方形笔触（橡皮则清除）。画布自动裁剪越界部分。 */
  const stamp = (ctx: CanvasRenderingContext2D, gx: number, gy: number, size: number, erase: boolean, fill: string) => {
    const startX = gx - Math.floor((size - 1) / 2);
    const startY = gy - Math.floor((size - 1) / 2);
    if (erase) ctx.clearRect(startX, startY, size, size);
    else {
      ctx.fillStyle = fill;
      ctx.fillRect(startX, startY, size, size);
    }
  };

  /** 两点之间逐格插值，快速拖动也不断笔。 */
  const strokeTo = (ctx: CanvasRenderingContext2D, from: { x: number; y: number }, to: { x: number; y: number }) => {
    const dx = to.x - from.x;
    const dy = to.y - from.y;
    const steps = Math.max(Math.abs(dx), Math.abs(dy), 1);
    for (let i = 1; i <= steps; i++) {
      const x = Math.round(from.x + (dx * i) / steps);
      const y = Math.round(from.y + (dy * i) / steps);
      stamp(ctx, x, y, brush, eraser, color);
    }
  };

  const cellOf = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const el = e.currentTarget;
    const r = el.getBoundingClientRect();
    const bx = el.clientLeft; // 2px 边框
    const by = el.clientTop;
    const w = r.width - bx * 2;
    const h = r.height - by * 2;
    return {
      x: clamp(Math.floor(((e.clientX - r.left - bx) / w) * COLS), 0, COLS - 1),
      y: clamp(Math.floor(((e.clientY - r.top - by) / h) * ROWS), 0, ROWS - 1),
    };
  };

  const save = () => {
    const c = canvasRef.current;
    if (!c) return;
    try {
      window.localStorage.setItem(STORE_KEY, c.toDataURL("image/png"));
    } catch {
      /* 存储不可用不影响画画 */
    }
  };

  /** 当前画布快照（160×100 逻辑像素）。 */
  const snapshot = (): ImageData | null => {
    const ctx = canvasRef.current?.getContext("2d");
    if (!ctx) return null;
    return ctx.getImageData(0, 0, COLS, ROWS);
  };

  /** 压入撤销栈（新动作会丢弃全部重做记录）。 */
  const pushUndo = (snap: ImageData | null) => {
    if (!snap) return;
    const stack = undoStackRef.current;
    stack.push(snap);
    if (stack.length > HISTORY_CAP) stack.splice(0, stack.length - HISTORY_CAP);
    redoStackRef.current = [];
    setHistTick((v) => v + 1);
  };

  const undo = () => {
    if (drawingRef.current || saveOpen) return;
    const stack = undoStackRef.current;
    const ctx = canvasRef.current?.getContext("2d");
    const cur = snapshot();
    if (!ctx || !cur || !stack.length) return;
    const prev = stack.pop() as ImageData;
    redoStackRef.current.push(cur);
    ctx.putImageData(prev, 0, 0);
    save();
    setHistTick((v) => v + 1);
  };

  const redo = () => {
    if (drawingRef.current || saveOpen) return;
    const stack = redoStackRef.current;
    const ctx = canvasRef.current?.getContext("2d");
    const cur = snapshot();
    if (!ctx || !cur || !stack.length) return;
    const next = stack.pop() as ImageData;
    // 压回撤销栈的是「重做前所在的状态」，这样紧接着撤销才会退回原位
    const undoStack = undoStackRef.current;
    undoStack.push(cur);
    if (undoStack.length > HISTORY_CAP) undoStack.splice(0, undoStack.length - HISTORY_CAP);
    ctx.putImageData(next, 0, 0);
    save();
    setHistTick((v) => v + 1);
  };

  // 画布按容器等比放大（整数倍率，保持像素格均匀）；尺寸由 JS 精确设置，保证指针坐标与像素格一一对应
  useEffect(() => {
    const frame = frameRef.current;
    const c = canvasRef.current;
    if (!frame || !c) return;
    const fit = () => {
      const cw = frame.clientWidth - 12 - 4; // 减去 frame padding 6px 与画布边框 4px
      const ch = frame.clientHeight - 12 - 4;
      if (cw <= 0 || ch <= 0) return;
      const s = Math.max(1, Math.floor(Math.min(cw / COLS, ch / ROWS)));
      const wrap = c.parentElement;
      if (wrap) {
        wrap.style.width = `${COLS * s + 4}px`;
        wrap.style.height = `${ROWS * s + 4}px`;
      }
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(frame);
    return () => ro.disconnect();
  }, []);

  // 恢复网格开关与画笔偏好
  useEffect(() => {
    try {
      setGridOn(window.localStorage.getItem(GRID_KEY) === "1");
      const savedCustom = window.localStorage.getItem(CUSTOM_KEY);
      if (savedCustom && isHex(savedCustom)) {
        setHsv(hexToHsv(savedCustom));
        setHexDraft(savedCustom.toUpperCase());
      }
      const savedColor = window.localStorage.getItem(COLOR_KEY);
      if (savedColor && isHex(savedColor)) setColor(savedColor.toLowerCase());
      const raw = window.localStorage.getItem(BRUSH_KEY);
      if (raw) {
        const v = JSON.parse(raw) as { mode?: string; size?: number };
        if (v.mode === "thin" || v.mode === "mid" || v.mode === "thick" || v.mode === "custom") {
          setBrushMode(v.mode);
        }
        if (typeof v.size === "number" && Number.isFinite(v.size)) {
          setCustomSize(clamp(Math.round(v.size), MIN_SIZE, MAX_SIZE));
        }
      }
    } catch {
      /* 存储不可用则用默认值 */
    }
  }, []);

  // 自由笔滑块弹层：点外面或按 Esc 收起
  useEffect(() => {
    if (!sizeOpen) return;
    const onDown = (e: PointerEvent) => {
      if (!sizeWrapRef.current?.contains(e.target as Node)) setSizeOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setSizeOpen(false);
    };
    document.addEventListener("pointerdown", onDown, true);
    window.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("keydown", onKey);
    };
  }, [sizeOpen]);

  // 调色盘弹层：点外面或按 Esc 收起
  useEffect(() => {
    if (!colorOpen) return;
    const onDown = (e: PointerEvent) => {
      if (!colorWrapRef.current?.contains(e.target as Node)) setColorOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setColorOpen(false);
    };
    document.addEventListener("pointerdown", onDown, true);
    window.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("keydown", onKey);
    };
  }, [colorOpen]);

  // 调色盘打开时绘制饱和度/明度渐变（色相变化时重绘）
  useEffect(() => {
    if (!colorOpen) return;
    const c = svRef.current;
    const ctx = c?.getContext("2d");
    if (!c || !ctx) return;
    const w = c.width;
    const hgt = c.height;
    ctx.fillStyle = `hsl(${hsv.h} 100% 50%)`;
    ctx.fillRect(0, 0, w, hgt);
    const gw = ctx.createLinearGradient(0, 0, w, 0);
    gw.addColorStop(0, "rgba(255,255,255,1)");
    gw.addColorStop(1, "rgba(255,255,255,0)");
    ctx.fillStyle = gw;
    ctx.fillRect(0, 0, w, hgt);
    const gb = ctx.createLinearGradient(0, 0, 0, hgt);
    gb.addColorStop(0, "rgba(0,0,0,0)");
    gb.addColorStop(1, "rgba(0,0,0,1)");
    ctx.fillStyle = gb;
    ctx.fillRect(0, 0, w, hgt);
  }, [colorOpen, hsv.h]);

  // 保存弹窗：Esc 关闭（保存中不允许关）
  useEffect(() => {
    if (!saveOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !saving) setSaveOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [saveOpen, saving]);

  // 撤销 / 重做热键：Ctrl+Z 撤销，Ctrl+Y（或 Ctrl+Shift+Z）重做；输入框与保存弹窗里不拦截
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const t = e.target as HTMLElement | null;
      const tag = t?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || t?.isContentEditable) return;
      const k = e.key.toLowerCase();
      if (k === "z" && !e.shiftKey) {
        e.preventDefault();
        undo();
      } else if (k === "y" || (k === "z" && e.shiftKey)) {
        e.preventDefault();
        redo();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // undo/redo 只读写 ref，闭包不依赖渲染期数据
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [saveOpen]);

  // 恢复上次的画
  useEffect(() => {
    const c = canvasRef.current;
    if (!c) return;
    const ctx = c.getContext("2d");
    if (!ctx) return;
    let url: string | null = null;
    try {
      url = window.localStorage.getItem(STORE_KEY);
    } catch {
      url = null;
    }
    if (!url) return;
    const img = new Image();
    img.onload = () => {
      ctx.clearRect(0, 0, COLS, ROWS);
      // 旧版 64×40 的存档按最近邻放大到 160×100，不糊
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(img, 0, 0, COLS, ROWS);
      // 重新打开的白板不继承旧历史
      undoStackRef.current = [];
      redoStackRef.current = [];
      setHistTick((v) => v + 1);
    };
    img.src = url;
  }, []);

  const persistBrush = (mode: BrushMode, size: number) => {
    try {
      window.localStorage.setItem(BRUSH_KEY, JSON.stringify({ mode, size }));
    } catch {
      /* 忽略 */
    }
  };

  const persistColor = (hex: string, custom: string) => {
    try {
      window.localStorage.setItem(COLOR_KEY, hex);
      window.localStorage.setItem(CUSTOM_KEY, custom);
    } catch {
      /* 忽略 */
    }
  };

  const applyHsv = (next: Hsv) => {
    const hex = hsvToHex(next.h, next.s, next.v);
    setHsv(next);
    setHexDraft(hex.toUpperCase());
    setColor(hex);
    setEraser(false);
    persistColor(hex, hex);
  };

  const pickColor = (hex: string) => {
    setColor(hex);
    setEraser(false);
    setSizeOpen(false);
    persistColor(hex, customHex);
  };

  const openCustomColor = () => {
    if (colorOpen) {
      setColorOpen(false);
      return;
    }
    setEraser(false);
    setSizeOpen(false);
    setColorOpen(true);
    setColor(customHex);
    setHexDraft(customHex.toUpperCase());
    persistColor(customHex, customHex);
  };

  const svPoint = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return {
      s: clamp((e.clientX - r.left) / r.width, 0, 1),
      v: clamp(1 - (e.clientY - r.top) / r.height, 0, 1),
    };
  };

  const onSvDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    svDraggingRef.current = true;
    const p = svPoint(e);
    applyHsv({ ...hsv, s: p.s, v: p.v });
  };

  const onSvMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!svDraggingRef.current) return;
    const p = svPoint(e);
    applyHsv({ ...hsv, s: p.s, v: p.v });
  };

  const onSvUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!svDraggingRef.current) return;
    svDraggingRef.current = false;
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      /* 已释放 */
    }
  };

  const onHexInput = (raw: string) => {
    const v = raw.startsWith("#") ? raw : `#${raw}`;
    setHexDraft(v.toUpperCase());
    if (isHex(v)) {
      const next = hexToHsv(v.toLowerCase());
      setHsv(next);
      setColor(v.toLowerCase());
      setEraser(false);
      persistColor(v.toLowerCase(), v.toLowerCase());
    }
  };

  const pickPreset = (mode: BrushMode) => {
    setBrushMode(mode);
    setEraser(false);
    setSizeOpen(false);
    persistBrush(mode, customSize);
  };

  const onCustomSlider = (size: number) => {
    const v = clamp(Math.round(size), MIN_SIZE, MAX_SIZE);
    setCustomSize(v);
    persistBrush("custom", v);
  };

  const onDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    const c = canvasRef.current;
    const ctx = c?.getContext("2d");
    if (!c || !ctx) return;
    const p = cellOf(e);
    drawingRef.current = true;
    lastRef.current = p;
    strokeBeforeRef.current = snapshot();
    c.setPointerCapture(e.pointerId);
    stamp(ctx, p.x, p.y, brush, eraser, color);
    e.preventDefault();
  };

  const onMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!drawingRef.current) return;
    const ctx = canvasRef.current?.getContext("2d");
    if (!ctx) return;
    const p = cellOf(e);
    const last = lastRef.current ?? p;
    strokeTo(ctx, last, p);
    lastRef.current = p;
  };

  const onUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!drawingRef.current) return;
    drawingRef.current = false;
    lastRef.current = null;
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      /* 已释放 */
    }
    // 一笔完整笔画 = 一个撤销步骤
    pushUndo(strokeBeforeRef.current);
    strokeBeforeRef.current = null;
    save();
  };

  const onClear = () => {
    const ctx = canvasRef.current?.getContext("2d");
    if (!ctx) return;
    if (hasInk()) pushUndo(snapshot());
    ctx.clearRect(0, 0, COLS, ROWS);
    save();
  };

  /** 白板是否有笔迹（空白板不弹保存）。 */
  const hasInk = (): boolean => {
    const src = canvasRef.current;
    const sctx = src?.getContext("2d");
    if (!src || !sctx) return false;
    const data = sctx.getImageData(0, 0, COLS, ROWS).data;
    for (let i = 3; i < data.length; i += 4) {
      if (data[i] !== 0) return true;
    }
    return false;
  };

  /** 生成一张导出画布：grid=纸色底+网格线+笔迹；white=纯白底+笔迹；plain=透明底+笔迹。 */
  const buildExport = (bg: "grid" | "white" | "plain"): HTMLCanvasElement => {
    const src = canvasRef.current;
    if (!src) throw new Error("白板未就绪");
    const outW = COLS * EXPORT_SCALE;
    const outH = ROWS * EXPORT_SCALE;
    const cv = document.createElement("canvas");
    cv.width = outW;
    cv.height = outH;
    const ctx = cv.getContext("2d");
    if (!ctx) throw new Error("无法创建导出画布");
    if (bg === "grid" || bg === "white") {
      ctx.fillStyle = bg === "grid" ? "#fffdf4" : "#ffffff";
      ctx.fillRect(0, 0, outW, outH);
    }
    if (bg === "grid") {
      ctx.fillStyle = "rgba(26, 36, 48, 0.14)";
      for (let x = 0; x <= COLS; x++) ctx.fillRect(x * EXPORT_SCALE, 0, 1, outH);
      for (let y = 0; y <= ROWS; y++) ctx.fillRect(0, y * EXPORT_SCALE, outW, 1);
    }
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(src, 0, 0, outW, outH);
    return cv;
  };

  /** 点「保存」：先检查空白与运行环境，再打开背景选择弹窗。 */
  const onRequestSave = () => {
    const src = canvasRef.current;
    if (!src || !src.getContext("2d")) {
      say("白板还没准备好", true);
      return;
    }
    if (!inTauri()) {
      say("保存白板需要在 Windows 桌面端运行", true);
      return;
    }
    if (!hasInk()) {
      say("白板还是空的：先画点什么再保存", true);
      return;
    }
    setSaveOpen(true);
  };

  /** 弹窗内确认：按勾选的背景各导出保存一张 PNG。 */
  const onConfirmSave = async () => {
    if (saving) return;
    const picked: { kind: "grid" | "white" | "plain"; label: string }[] = [];
    if (savePick.grid) picked.push({ kind: "grid", label: "带网格" });
    if (savePick.white) picked.push({ kind: "white", label: "白底" });
    if (savePick.plain) picked.push({ kind: "plain", label: "透明底" });
    if (!picked.length) return;
    setSaving(true);
    try {
      const exports = picked.map((p) => ({ kind: p.kind, data: buildExport(p.kind).toDataURL("image/png") }));
      const res = await invoke<{ kind: string; path: string }[]>("save_whiteboard_png", {
        stamp: stampOf(new Date()),
        exports,
      });
      const lines = res.map((r) => {
        const label = r.kind === "grid" ? "带网格" : r.kind === "white" ? "白底" : "透明底";
        return `${label}：${r.path}`;
      });
      setSaveOpen(false);
      say(`已保存 ${res.length} 张白板：\n${lines.join("\n")}`, false);
    } catch (e) {
      say(`保存失败：${typeof e === "string" ? e : e instanceof Error ? e.message : String(e)}`, true);
    } finally {
      setSaving(false);
    }
  };

  const pickedCount = (savePick.grid ? 1 : 0) + (savePick.white ? 1 : 0) + (savePick.plain ? 1 : 0);
  const canUndo = undoStackRef.current.length > 0;
  const canRedo = redoStackRef.current.length > 0;

  return (
    <section className="panel dark board-panel">
      <div className="panel-head">
        <span className="panel-title">白板</span>
        <div className="wb-head-actions">
          <button
            type="button"
            className="wb-head-btn wb-undo"
            title="撤销上一步（Ctrl+Z）"
            aria-label="撤销"
            disabled={!canUndo}
            onClick={undo}
          >
            撤销
          </button>
          <button
            type="button"
            className="wb-head-btn wb-redo"
            title="重做（Ctrl+Y）"
            aria-label="重做"
            disabled={!canRedo}
            onClick={redo}
          >
            重做
          </button>
          <button type="button" className="wb-head-btn save" title="把白板保存为 PNG 到“图片\\工位空袭”（可选背景）" onClick={onRequestSave}>
            保存
          </button>
          <button type="button" className="wb-head-btn wb-clear" title="清空整块白板" onClick={onClear}>
            清空
          </button>
        </div>
      </div>
      <div className="panel-body board-body">
        <div className="wb-bar">
          <div className="wb-brushes" role="group" aria-label="画笔与橡皮">
            {PRESETS.map((p) => (
              <button
                key={p.mode}
                type="button"
                className={"wb-tool" + (!eraser && brushMode === p.mode ? " on" : "")}
                title={`${p.label}（固定 ${p.size}×${p.size} 格）`}
                aria-label={p.label}
                aria-pressed={!eraser && brushMode === p.mode}
                onClick={() => pickPreset(p.mode)}
              >
                <ToolIcon kind={p.icon} />
              </button>
            ))}
            <div className="wb-size-wrap" ref={sizeWrapRef}>
              <button
                type="button"
                className={"wb-tool wb-free" + (!eraser && brushMode === "custom" ? " on" : "")}
                title={`自由笔：点开滑块调粗细（${MIN_SIZE}–${MAX_SIZE} 格）`}
                aria-label="自由笔"
                aria-pressed={!eraser && brushMode === "custom"}
                onClick={() => {
                  if (brushMode === "custom" && sizeOpen) {
                    setSizeOpen(false);
                    return;
                  }
                  setEraser(false);
                  setBrushMode("custom");
                  setSizeOpen(true);
                }}
              >
                <ToolIcon kind="free" />
              </button>
              {sizeOpen ? (
                <div className="wb-size-pop" role="group" aria-label="自由笔粗细">
                  <div className="wb-size-row">
                    <span>笔粗</span>
                    <b className="wb-size-val" aria-live="polite">
                      {customSize}
                    </b>
                    <small>格（{MIN_SIZE}–{MAX_SIZE}）</small>
                  </div>
                  <input
                    className="wb-range"
                    type="range"
                    min={MIN_SIZE}
                    max={MAX_SIZE}
                    step={1}
                    value={customSize}
                    aria-label="自由笔粗细滑块"
                    onChange={(e) => onCustomSlider(Number(e.target.value))}
                  />
                </div>
              ) : null}
            </div>
            <button
              type="button"
              className={"wb-tool" + (eraser ? " on" : "")}
              title="橡皮：把格子擦回空白"
              aria-label="橡皮"
              aria-pressed={eraser}
              onClick={() => {
                setEraser((v) => !v);
                setSizeOpen(false);
              }}
            >
              <ToolIcon kind="eraser" />
            </button>
            <button
              type="button"
              className={"wb-tool wb-grid-toggle" + (gridOn ? " on" : "")}
              title={gridOn ? "隐藏网格" : "显示网格"}
              aria-label="网格"
              aria-pressed={gridOn}
              onClick={() => {
                setGridOn((v) => {
                  const next = !v;
                  try {
                    window.localStorage.setItem(GRID_KEY, next ? "1" : "0");
                  } catch {
                    /* 忽略 */
                  }
                  return next;
                });
              }}
            >
              <GridIcon />
            </button>
          </div>
          <span className="wb-sep" aria-hidden="true" />
          <div className="wb-colors" role="group" aria-label="颜色">
            {PALETTE.map((p) => (
              <button
                key={p.color}
                type="button"
                className={"wb-swatch" + (!eraser && color === p.color ? " on" : "")}
                style={{ background: p.color }}
                title={p.name}
                aria-label={p.name}
                onClick={() => pickColor(p.color)}
              />
            ))}
            <div className="wb-color-wrap" ref={colorWrapRef}>
              <button
                type="button"
                className={"wb-swatch wb-swatch-custom" + (!eraser && isCustomColor ? " on" : "")}
                title="调色盘：自定义颜色"
                aria-label="调色盘"
                aria-pressed={colorOpen}
                onClick={openCustomColor}
              />
              {colorOpen ? (
                <div className="wb-color-pop" role="group" aria-label="调色盘">
                  <div className="wb-sv-wrap">
                    <canvas
                      ref={svRef}
                      className="wb-sv"
                      width={208}
                      height={104}
                      aria-label="饱和度与明度"
                      onPointerDown={onSvDown}
                      onPointerMove={onSvMove}
                      onPointerUp={onSvUp}
                      onPointerCancel={onSvUp}
                    />
                    <i className="wb-sv-dot" style={{ left: `${hsv.s * 100}%`, top: `${(1 - hsv.v) * 100}%` }} />
                  </div>
                  <input
                    className="wb-hue"
                    type="range"
                    min={0}
                    max={359}
                    step={1}
                    value={Math.round(hsv.h)}
                    aria-label="色相"
                    onChange={(e) => applyHsv({ ...hsv, h: Number(e.target.value) })}
                  />
                  <div className="wb-color-row">
                    <span className="wb-color-prev" style={{ background: customHex }} />
                    <input
                      className="wb-hex"
                      value={hexDraft}
                      maxLength={7}
                      spellCheck={false}
                      aria-label="十六进制颜色"
                      onChange={(e) => onHexInput(e.target.value)}
                      onBlur={() => setHexDraft(customHex.toUpperCase())}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") setHexDraft(customHex.toUpperCase());
                      }}
                    />
                    <small>自定义</small>
                  </div>
                </div>
              ) : null}
            </div>
          </div>
        </div>
        <div className="wb-frame" ref={frameRef}>
          <div className="wb-canvas-wrap">
            <canvas
              ref={canvasRef}
              className="wb-canvas"
              width={COLS}
              height={ROWS}
              aria-label="像素白板：按住鼠标拖动即可画画"
              onPointerDown={onDown}
              onPointerMove={onMove}
              onPointerUp={onUp}
              onPointerCancel={onUp}
            />
            {gridOn ? <div className="wb-grid" aria-hidden="true" /> : null}
          </div>
        </div>
        {saveMsg ? <div className={"wb-toast" + (saveMsg.bad ? " bad" : "")}>{saveMsg.text}</div> : null}
      </div>
      {saveOpen ? (
        <div
          className="wb-save-veil"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget && !saving) setSaveOpen(false);
          }}
        >
          <div className="wb-save-dialog" role="dialog" aria-modal="true" aria-label="保存白板">
            <div className="wb-save-head">
              <b>保存白板</b>
              <button type="button" className="sd-x" aria-label="关闭" disabled={saving} onClick={() => setSaveOpen(false)}>
                ×
              </button>
            </div>
            <div className="wb-save-tip">选择要保存的背景（可多选）：</div>
            {(
              [
                { key: "grid", label: "带网格", desc: "纸色底 + 网格线 + 笔迹", suffix: "_带网格.png" },
                { key: "white", label: "白底", desc: "纯白背景 + 笔迹，无网格", suffix: "_白底.png" },
                { key: "plain", label: "透明底", desc: "无背景，只保留笔迹", suffix: "_透明底.png" },
              ] as const
            ).map((opt) => {
              const on = savePick[opt.key];
              return (
                <label className={"wb-save-opt" + (on ? " on" : "")} key={opt.key}>
                  <input
                    type="checkbox"
                    className="wb-save-check"
                    aria-label={opt.label}
                    checked={on}
                    disabled={saving}
                    onChange={(e) => setSavePick((prev) => ({ ...prev, [opt.key]: e.target.checked }))}
                  />
                  <span className="wb-check-box" aria-hidden="true" />
                  <span className={"wb-bg-prev " + opt.key} aria-hidden="true" />
                  <span className="wb-save-text">
                    <b>{opt.label}</b>
                    <small>
                      {opt.desc} · {opt.suffix}
                    </small>
                  </span>
                </label>
              );
            })}
            <div className="wb-save-foot">
              <button type="button" className="wb-save-btn ghost" disabled={saving} onClick={() => setSaveOpen(false)}>
                取消
              </button>
              <button
                type="button"
                className="wb-save-btn pri"
                disabled={saving || pickedCount === 0}
                onClick={() => void onConfirmSave()}
              >
                {saving ? "保存中…" : `保存 ${pickedCount} 张`}
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </section>
  );
}
