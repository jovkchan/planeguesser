import { Application, Container, Graphics, Sprite, Texture } from "pixi.js";
import { ASTRO_PALETTE, ASTRO_ROWS } from "./sprites";

export type CannonDemoHandle = { replay: () => void; destroy: () => void };

const W = 560;
const H = 360;
const CELL = 30;
const BOARD_X = (W - CELL * 10) / 2;
const BOARD_Y = 48;
const TARGET_ROW = 5;
const TARGET_COL = 7;
const START_X = 62;
const START_Y = 336;
const TARGET_X = BOARD_X + TARGET_COL * CELL + CELL / 2;
const TARGET_Y = BOARD_Y + TARGET_ROW * CELL + CELL / 2;
const FLIGHT = 1.3;
const IMPACT_AT = FLIGHT;
const LOOP = 3.4;
const MAX_PARTICLES = 220;

const PAPER_COLORS = [0xf4e8cd, 0xf2c14e, 0xe9723a, 0xcf3d4a, 0x8fb4c9, 0xffffff];

type Particle = {
  s: Sprite;
  active: boolean;
  vx: number;
  vy: number;
  g: number;
  life: number;
  maxLife: number;
  spin: number;
  base: number;
};

export function makePixelTexture(rows: string[], palette: Record<string, string>): Texture {
  const h = rows.length;
  const w = rows[0].length;
  const cv = document.createElement("canvas");
  cv.width = w;
  cv.height = h;
  const ctx = cv.getContext("2d");
  if (!ctx) throw new Error("2D canvas 不可用");
  rows.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      const c = palette[row[x]];
      if (!c) continue;
      ctx.fillStyle = c;
      ctx.fillRect(x, y, 1, 1);
    }
  });
  const tex = Texture.from(cv);
  tex.source.scaleMode = "nearest";
  return tex;
}

/**
 * 在给定画布上启动“人间大炮 · 太空人翻滚旋转”循环演示。
 * 返回句柄；组件卸载时调用 destroy()，避免重复初始化与残留 ticker。
 */
export async function mountCannonDemo(canvas: HTMLCanvasElement): Promise<CannonDemoHandle | null> {
  const app = new Application();
  await app.init({
    canvas,
    width: W,
    height: H,
    background: 0x0e241e,
    antialias: false,
    resolution: 1,
    autoDensity: true,
  });

  const root = new Container();
  app.stage.addChild(root);

  // 10×10 格纸背景
  const bg = new Graphics();
  bg.rect(0, 0, W, H).fill(0x0e241e);
  for (let i = 0; i <= 10; i++) {
    bg.rect(BOARD_X + i * CELL, BOARD_Y, 1, CELL * 10).fill({ color: 0x2a4a3f, alpha: 0.9 });
    bg.rect(BOARD_X, BOARD_Y + i * CELL, CELL * 10, 1).fill({ color: 0x2a4a3f, alpha: 0.9 });
  }
  // 棋盘底色（米白格纸）
  bg.rect(BOARD_X, BOARD_Y, CELL * 10, CELL * 10).fill({ color: 0xf4e8cd, alpha: 0.08 });
  // 目标 3×3 区域提示
  bg.rect(BOARD_X + (TARGET_COL - 1) * CELL, BOARD_Y + (TARGET_ROW - 1) * CELL, CELL * 3, CELL * 3).fill({
    color: 0xcf3d4a,
    alpha: 0.22,
  });
  root.addChild(bg);

  // 选中格准星
  const reticle = new Graphics();
  reticle
    .rect(BOARD_X + TARGET_COL * CELL + 1, BOARD_Y + TARGET_ROW * CELL + 1, CELL - 2, CELL - 2)
    .stroke({ width: 2, color: 0xf2c14e, alpha: 0.95 });
  root.addChild(reticle);

  // 粒子池
  const particleLayer = new Container();
  root.addChild(particleLayer);
  const particles: Particle[] = [];
  for (let i = 0; i < MAX_PARTICLES; i++) {
    const s = new Sprite(Texture.WHITE);
    s.anchor.set(0.5);
    s.visible = false;
    particleLayer.addChild(s);
    particles.push({ s, active: false, vx: 0, vy: 0, g: 0, life: 0, maxLife: 1, spin: 0, base: 4 });
  }

  // 冲击波
  const ring = new Graphics();
  root.addChild(ring);

  // 太空人
  const astro = new Sprite(makePixelTexture(ASTRO_ROWS, ASTRO_PALETTE));
  astro.anchor.set(0.5);
  astro.scale.set(4);
  root.addChild(astro);

  // 闪白
  const flash = new Graphics();
  flash.rect(0, 0, W, H).fill(0xffffff);
  flash.alpha = 0;
  root.addChild(flash);

  let t = 0;
  let impacted = false;
  let flashA = 0;
  let ringT = 99;
  let emitAcc = 0;

  const spawn = (x: number, y: number, vx: number, vy: number, g: number, life: number, color: number, base: number, spin: number) => {
    const p = particles.find((q) => !q.active);
    if (!p) return;
    p.active = true;
    p.s.visible = true;
    p.s.position.set(x, y);
    p.s.tint = color;
    p.s.alpha = 1;
    p.vx = vx;
    p.vy = vy;
    p.g = g;
    p.life = life;
    p.maxLife = life;
    p.spin = spin;
    p.base = base;
    p.s.rotation = Math.random() * Math.PI;
    p.s.width = base;
    p.s.height = base * (0.5 + Math.random() * 0.9);
  };

  const burst = () => {
    for (let i = 0; i < 150; i++) {
      const a = Math.random() * Math.PI * 2;
      const sp = 70 + Math.random() * 300;
      spawn(
        TARGET_X + (Math.random() - 0.5) * 8,
        TARGET_Y + (Math.random() - 0.5) * 8,
        Math.cos(a) * sp,
        Math.sin(a) * sp - 60,
        420,
        0.7 + Math.random() * 0.85,
        PAPER_COLORS[Math.floor(Math.random() * PAPER_COLORS.length)],
        3 + Math.random() * 5,
        (Math.random() - 0.5) * 14,
      );
    }
    flashA = 0.85;
    ringT = 0;
  };

  const reset = () => {
    t = 0;
    impacted = false;
    emitAcc = 0;
    flashA = 0;
    ringT = 99;
    flash.alpha = 0;
    ring.clear();
    astro.visible = true;
    for (const p of particles) {
      p.active = false;
      p.s.visible = false;
    }
  };

  const onTick = () => {
    const dt = Math.min(app.ticker.deltaMS / 1000, 0.05);
    t += dt;
    if (t >= LOOP) reset();

    // 飞行
    if (t < FLIGHT) {
      const u = t / FLIGHT;
      const x = (1 - u) * (1 - u) * START_X + 2 * (1 - u) * u * (TARGET_X * 0.28) + u * u * TARGET_X;
      const y = (1 - u) * (1 - u) * START_Y + 2 * (1 - u) * u * -140 + u * u * TARGET_Y;
      astro.position.set(x, y);
      astro.rotation = u * u * Math.PI * 6; // 约 1080° 加速翻滚
      astro.scale.set(4 + Math.sin(u * Math.PI) * 0.7);

      emitAcc += dt;
      while (emitAcc > 0.016) {
        emitAcc -= 0.016;
        spawn(
          x + (Math.random() - 0.5) * 18,
          y + (Math.random() - 0.5) * 18,
          (Math.random() - 0.5) * 46,
          (Math.random() - 0.5) * 46 + 16,
          10,
          0.35 + Math.random() * 0.4,
          Math.random() < 0.6 ? 0xf2c14e : 0xfff6df,
          2 + Math.random() * 3,
          0,
        );
      }
    } else {
      astro.visible = false;
    }

    if (!impacted && t >= IMPACT_AT) {
      impacted = true;
      burst();
    }

    // 更新粒子
    for (const p of particles) {
      if (!p.active) continue;
      p.life -= dt;
      if (p.life <= 0) {
        p.active = false;
        p.s.visible = false;
        continue;
      }
      p.vy += p.g * dt;
      p.vx *= 1 - 1.4 * dt;
      p.s.x += p.vx * dt;
      p.s.y += p.vy * dt;
      p.s.rotation += p.spin * dt;
      p.s.alpha = Math.min(1, p.life / (p.maxLife * 0.55));
    }

    // 闪白与冲击波
    if (flashA > 0) {
      flashA = Math.max(0, flashA - dt * 5.5);
      flash.alpha = flashA;
    } else if (flash.alpha !== 0) {
      flash.alpha = 0;
    }
    ring.clear();
    if (ringT < 0.5) {
      ringT += dt;
      const r = 10 + ringT * 240;
      ring.circle(TARGET_X, TARGET_Y, r).stroke({ width: 4, color: 0xf2c14e, alpha: Math.max(0, 1 - ringT / 0.5) });
    }
  };

  app.ticker.add(onTick);

  return {
    replay: () => reset(),
    destroy: () => {
      app.ticker.remove(onTick);
      app.destroy(true);
    },
  };
}
