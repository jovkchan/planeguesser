// 对局内 PixiJS 特效层：普通弹药抛物线飞行、人间大炮太空人翻滚 + 星屑拖尾 + 3×3 连爆。
//
// 画布固定 1280×720，叠在 `.gs` 内部（随整体等比缩放），`pointer-events: none`，不拦截点击。
// 只负责表现：飞行 / 命中 / 连爆的时机通过 Promise 交还给 GameScreen，
// 由它在“命中那一刻”才把新视野（印记、战报、积分）亮出来。

import { Application, Container, Graphics, Sprite, Texture } from "pixi.js";
import { makePixelTexture } from "../cannonDemo";
import { ASTRO_PALETTE, ASTRO_ROWS } from "../sprites";
import { AMMO_SPRITES } from "./pixel";
import type { Weapon } from "./api";

export const FX_W = 1280;
export const FX_H = 720;

export interface Pt {
  x: number;
  y: number;
}

export interface ShotFxOpts {
  /** 出膛点（开炮一方的棋盘底部）。 */
  from: Pt;
  /** 落点（目标格中心）。 */
  to: Pt;
  weapon: Weapon;
  /** weapon === "ammo" 时的弹药外观 id（纸团 / 铅笔 / …）。 */
  ammo: string;
  /** 人间大炮 3×3 覆盖格的格中心（连爆用）。 */
  impactPoints: Pt[];
}

export interface ShotFxHandle {
  /** 命中那一刻兑现。 */
  impact: Promise<void>;
  /** 连爆 / 碎屑全部播完兑现。 */
  done: Promise<void>;
  /** 立刻结束（换局 / 退出对局时防止悬空 Promise 卡住 busy）。 */
  cancel: () => void;
}

type Particle = {
  s: Sprite;
  active: boolean;
  vx: number;
  vy: number;
  g: number;
  life: number;
  maxLife: number;
  spin: number;
};

type Ring = {
  x: number;
  y: number;
  t: number;
  dur: number;
  r0: number;
  r1: number;
  color: number;
  width: number;
};

type Flight = {
  kind: "ammo" | "cannon";
  sprite: Sprite;
  from: Pt;
  to: Pt;
  ctrl: Pt;
  t: number;
  dur: number;
  spin: number;
  emitAcc: number;
  impacted: boolean;
  resolvedImpact: boolean;
  resolvedDone: boolean;
  queue: { at: number; pt: Pt; main: boolean }[];
  doneAt: number;
  resolveImpact: () => void;
  resolveDone: () => void;
  canceled: boolean;
};

const MAX_PARTICLES = 280;
const PAPER_COLORS = [0xf4e8cd, 0xf2c14e, 0xe9723a, 0xcf3d4a, 0x8fb4c9, 0xffffff];
const STAR_COLORS = [0xf2c14e, 0xfff6df, 0xffe08a, 0x8fb4c9, 0xffffff];

function clamp01(v: number): number {
  return v < 0 ? 0 : v > 1 ? 1 : v;
}

export class GameFx {
  private app: Application;
  private root: Container;
  private ringG: Graphics;
  private particleLayer: Container;
  private flightLayer: Container;
  private flashLayer: Graphics;
  private particles: Particle[] = [];
  private rings: Ring[] = [];
  private flights: Flight[] = [];
  private ammoTex = new Map<string, Texture>();
  private astroTex: Texture;
  private flashA = 0;
  private destroyed = false;
  private reduced: boolean;
  private spinSeq = 0;

  constructor(app: Application) {
    this.app = app;
    this.reduced =
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    this.root = new Container();
    app.stage.addChild(this.root);

    const ringLayer = new Container();
    this.ringG = new Graphics();
    ringLayer.addChild(this.ringG);
    this.particleLayer = new Container();
    this.flightLayer = new Container();
    this.root.addChild(ringLayer, this.particleLayer, this.flightLayer);

    this.flashLayer = new Graphics();
    this.flashLayer.rect(0, 0, FX_W, FX_H).fill(0xffffff);
    this.flashLayer.alpha = 0;
    this.root.addChild(this.flashLayer);

    for (let i = 0; i < MAX_PARTICLES; i++) {
      const s = new Sprite(Texture.WHITE);
      s.anchor.set(0.5);
      s.visible = false;
      this.particleLayer.addChild(s);
      this.particles.push({ s, active: false, vx: 0, vy: 0, g: 0, life: 0, maxLife: 1, spin: 0 });
    }

    this.astroTex = makePixelTexture(ASTRO_ROWS, ASTRO_PALETTE);
    app.ticker.add(this.tick);
  }

  private ammoTexture(id: string): Texture {
    const hit = this.ammoTex.get(id);
    if (hit) return hit;
    const sp = AMMO_SPRITES[id] ?? AMMO_SPRITES.paper;
    const tex = makePixelTexture(sp.rows, sp.p);
    this.ammoTex.set(id, tex);
    return tex;
  }

  /** 播放一次开炮：弹药飞向落点，人间大炮命中后 3×3 依次连爆。 */
  playShot(opts: ShotFxOpts): ShotFxHandle {
    let resolveImpact!: () => void;
    let resolveDone!: () => void;
    const impact = new Promise<void>((r) => (resolveImpact = r));
    const done = new Promise<void>((r) => (resolveDone = r));
    if (this.destroyed) {
      resolveImpact();
      resolveDone();
      return { impact, done, cancel: () => undefined };
    }

    const isCannon = opts.weapon === "cannon";
    const sprite = isCannon ? new Sprite(this.astroTex) : new Sprite(this.ammoTexture(opts.ammo));
    sprite.anchor.set(0.5);
    if (isCannon) sprite.scale.set(5);
    else sprite.scale.set(2.2);
    sprite.position.set(opts.from.x, opts.from.y);
    this.flightLayer.addChild(sprite);

    const dx = opts.to.x - opts.from.x;
    const dy = opts.to.y - opts.from.y;
    const dist = Math.hypot(dx, dy);
    const mx = (opts.from.x + opts.to.x) / 2;
    const my = (opts.from.y + opts.to.y) / 2;
    const lift = (isCannon ? 170 : 64) + dist * 0.12;
    const ctrl: Pt = { x: mx + dx * 0.06, y: my - lift };
    // 人间大炮 720° / 900° / 1080° 轮流，避免每次翻滚圈数一模一样
    const spin = isCannon ? Math.PI * (4 + (this.spinSeq++ % 3)) : Math.PI * 2;

    const flight: Flight = {
      kind: isCannon ? "cannon" : "ammo",
      sprite,
      from: opts.from,
      to: opts.to,
      ctrl,
      t: 0,
      dur: this.reduced ? 0.06 : isCannon ? 0.95 : 0.34,
      spin,
      emitAcc: 0,
      impacted: false,
      resolvedImpact: false,
      resolvedDone: false,
      queue: [],
      doneAt: 0,
      resolveImpact,
      resolveDone,
      canceled: false,
    };
    this.flights.push(flight);

    if (isCannon) {
      // 3×3 连爆顺序：先中心，再按离中心距离由近到远（同距离按角度顺时针）
      const pts = (opts.impactPoints.length > 0 ? opts.impactPoints : [opts.to]).slice();
      pts.sort((a, b) => {
        const da = Math.hypot(a.x - opts.to.x, a.y - opts.to.y);
        const db = Math.hypot(b.x - opts.to.x, b.y - opts.to.y);
        if (Math.abs(da - db) > 0.5) return da - db;
        const aa = Math.atan2(a.y - opts.to.y, a.x - opts.to.x);
        const ab = Math.atan2(b.y - opts.to.y, b.x - opts.to.x);
        return aa - ab;
      });
      const stagger = this.reduced ? 0.008 : 0.065;
      flight.queue = pts.map((pt, i) => ({ at: i * stagger, pt, main: i === 0 }));
      // at 以“命中时刻”为 0 起算，命中时再统一平移到 f.t 上
      flight.doneAt = pts.length * stagger + 0.62;
    } else {
      flight.doneAt = 0.22;
    }

    return {
      impact,
      done,
      cancel: () => {
        if (flight.canceled) return;
        flight.canceled = true;
        if (!flight.resolvedImpact) {
          flight.resolvedImpact = true;
          flight.resolveImpact();
        }
        if (!flight.resolvedDone) {
          flight.resolvedDone = true;
          flight.resolveDone();
        }
        this.removeFlight(flight);
      },
    };
  }

  private removeFlight(f: Flight) {
    const i = this.flights.indexOf(f);
    if (i >= 0) this.flights.splice(i, 1);
    f.sprite.parent?.removeChild(f.sprite);
    f.sprite.destroy();
  }

  private spawn(
    x: number,
    y: number,
    vx: number,
    vy: number,
    g: number,
    life: number,
    color: number,
    base: number,
    spin: number,
  ) {
    const p = this.particles.find((q) => !q.active);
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
    p.s.rotation = Math.random() * Math.PI;
    p.s.width = base;
    p.s.height = base * (0.55 + Math.random() * 0.8);
  }

  private addRing(x: number, y: number, r0: number, r1: number, color: number, dur: number, width = 4) {
    this.rings.push({ x, y, t: 0, dur, r0, r1, color, width });
  }

  private burstAt(pt: Pt, main: boolean) {
    const n = this.reduced ? 6 : main ? 64 : 40;
    for (let i = 0; i < n; i++) {
      const a = Math.random() * Math.PI * 2;
      const sp = 36 + Math.random() * (main ? 200 : 150);
      const palette = main ? PAPER_COLORS : STAR_COLORS;
      this.spawn(
        pt.x + (Math.random() - 0.5) * 12,
        pt.y + (Math.random() - 0.5) * 12,
        Math.cos(a) * sp,
        Math.sin(a) * sp - 42,
        250,
        0.42 + Math.random() * 0.5,
        palette[Math.floor(Math.random() * palette.length)],
        2.4 + Math.random() * (main ? 4 : 3),
        (Math.random() - 0.5) * 12,
      );
    }
    this.addRing(pt.x, pt.y, main ? 8 : 5, main ? 78 : 46, 0xf2c14e, main ? 0.5 : 0.36, main ? 5 : 3);
    if (main) {
      this.flashA = Math.max(this.flashA, this.reduced ? 0.12 : 0.34);
    }
  }

  private onImpact(f: Flight) {
    if (f.kind === "ammo") {
      const n = this.reduced ? 4 : 16;
      for (let i = 0; i < n; i++) {
        const a = Math.random() * Math.PI * 2;
        const sp = 30 + Math.random() * 110;
        this.spawn(
          f.to.x,
          f.to.y,
          Math.cos(a) * sp,
          Math.sin(a) * sp - 30,
          230,
          0.24 + Math.random() * 0.26,
          PAPER_COLORS[Math.floor(Math.random() * PAPER_COLORS.length)],
          2 + Math.random() * 2.4,
          (Math.random() - 0.5) * 10,
        );
      }
      this.addRing(f.to.x, f.to.y, 5, 34, 0xf2c14e, 0.26, 3);
      f.doneAt += f.t;
    } else {
      for (const q of f.queue) q.at += f.t;
      f.doneAt += f.t;
    }
  }

  private tick = () => {
    if (this.destroyed) return;
    const dt = Math.min(this.app.ticker.deltaMS / 1000, 0.05);

    // 飞行体
    for (const f of this.flights.slice()) {
      f.t += dt;
      if (!f.impacted) {
        const u = clamp01(f.t / f.dur);
        const iu = 1 - u;
        const x = iu * iu * f.from.x + 2 * iu * u * f.ctrl.x + u * u * f.to.x;
        const y = iu * iu * f.from.y + 2 * iu * u * f.ctrl.y + u * u * f.to.y;
        f.sprite.position.set(x, y);
        if (f.kind === "cannon") {
          f.sprite.rotation = u * u * f.spin;
          const sc = 5 + Math.sin(u * Math.PI) * 0.9;
          f.sprite.scale.set(sc);
          if (!this.reduced) {
            f.emitAcc += dt;
            while (f.emitAcc > 0.016) {
              f.emitAcc -= 0.016;
              this.spawn(
                x + (Math.random() - 0.5) * 22,
                y + (Math.random() - 0.5) * 22,
                (Math.random() - 0.5) * 48,
                (Math.random() - 0.5) * 48 + 18,
                16,
                0.34 + Math.random() * 0.38,
                STAR_COLORS[Math.floor(Math.random() * STAR_COLORS.length)],
                2 + Math.random() * 3,
                0,
              );
            }
          }
        } else {
          f.sprite.rotation = u * f.spin;
          if (!this.reduced) {
            f.emitAcc += dt;
            while (f.emitAcc > 0.03) {
              f.emitAcc -= 0.03;
              this.spawn(
                x + (Math.random() - 0.5) * 8,
                y + (Math.random() - 0.5) * 8,
                (Math.random() - 0.5) * 24,
                (Math.random() - 0.5) * 24 + 10,
                30,
                0.16 + Math.random() * 0.12,
                0xf4e8cd,
                1.8 + Math.random() * 1.6,
                0,
              );
            }
          }
        }
        if (f.t >= f.dur) {
          f.impacted = true;
          f.sprite.visible = false;
          this.onImpact(f);
          if (!f.resolvedImpact) {
            f.resolvedImpact = true;
            f.resolveImpact();
          }
        }
      } else {
        while (f.queue.length > 0 && f.t >= f.queue[0].at) {
          const b = f.queue.shift();
          if (b) this.burstAt(b.pt, b.main);
        }
        if (f.t >= f.doneAt) {
          if (!f.resolvedDone) {
            f.resolvedDone = true;
            f.resolveDone();
          }
          this.removeFlight(f);
        }
      }
    }

    // 粒子
    for (const p of this.particles) {
      if (!p.active) continue;
      p.life -= dt;
      if (p.life <= 0) {
        p.active = false;
        p.s.visible = false;
        continue;
      }
      p.vy += p.g * dt;
      p.vx *= 1 - 1.6 * dt;
      p.s.x += p.vx * dt;
      p.s.y += p.vy * dt;
      p.s.rotation += p.spin * dt;
      p.s.alpha = Math.min(1, p.life / (p.maxLife * 0.55));
    }

    // 冲击波
    this.ringG.clear();
    for (let i = this.rings.length - 1; i >= 0; i--) {
      const r = this.rings[i];
      r.t += dt;
      if (r.t >= r.dur) {
        this.rings.splice(i, 1);
        continue;
      }
      const u = r.t / r.dur;
      const rad = r.r0 + (r.r1 - r.r0) * (1 - (1 - u) * (1 - u));
      this.ringG.circle(r.x, r.y, rad).stroke({ width: r.width, color: r.color, alpha: 1 - u });
    }

    // 全屏闪白
    if (this.flashA > 0) {
      this.flashA = Math.max(0, this.flashA - dt * 1.7);
      this.flashLayer.alpha = this.flashA;
    } else if (this.flashLayer.alpha !== 0) {
      this.flashLayer.alpha = 0;
    }
  };

  destroy() {
    if (this.destroyed) return;
    this.destroyed = true;
    for (const f of this.flights.slice()) {
      f.canceled = true;
      if (!f.resolvedImpact) {
        f.resolvedImpact = true;
        f.resolveImpact();
      }
      if (!f.resolvedDone) {
        f.resolvedDone = true;
        f.resolveDone();
      }
    }
    this.flights = [];
    this.app.ticker.remove(this.tick);
    for (const t of this.ammoTex.values()) t.destroy(true);
    this.ammoTex.clear();
    this.astroTex.destroy(true);
    this.app.destroy(true);
  }
}

/** 在给定画布上初始化特效层；WebGL 不可用时返回 null（调用方退回纯计时）。 */
export async function createGameFx(canvas: HTMLCanvasElement): Promise<GameFx | null> {
  try {
    const app = new Application();
    await app.init({
      canvas,
      width: FX_W,
      height: FX_H,
      backgroundAlpha: 0,
      antialias: false,
      resolution: 1,
      autoDensity: false,
    });
    return new GameFx(app);
  } catch {
    return null;
  }
}
