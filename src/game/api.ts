import { invoke } from "@tauri-apps/api/core";

/** 与 gws-core 的 serde 拼写保持一致（见 core/tests/game_rules.rs::wire_enum_spellings_are_stable）。 */
export type Ruleset = "structural" | "classic";
export type BotKind = "blind" | "chase" | "sharp";
export type Phase = "deploying" | "ready" | "rolling" | "playing" | "finished";
export type Weapon = "ammo" | "cannon";
export type Part = "nose" | "wing" | "fuselage" | "tail";
export type Dir = "up" | "right" | "down" | "left";
export type Mark = "unknown" | "miss" | "light" | "heavy" | "destroyed";
export type HitKind = "miss" | "light" | "heavy" | "destroyed";

export interface Pos {
  r: number;
  c: number;
}
export interface Placement {
  dir: Dir;
  nose: Pos;
}
export interface ObservedPlane {
  placement: Placement;
  hp: number;
  destroyed: boolean;
}
export interface ShapeCell {
  dr: number;
  dc: number;
  part: Part;
}
export interface ShapeView {
  dir: Dir;
  cells: ShapeCell[];
}
export interface CellResult {
  cell: Pos;
  mark: Mark;
  hit: HitKind;
  by_nose: boolean;
  destroyed: Placement | null;
  attacker_gain: number;
  defender_gain: number;
}
export interface ShotReport {
  attacker: number;
  weapon: Weapon;
  target: Pos;
  cells: CellResult[];
  revealed: Placement[];
  attacker_score_after: number;
  defender_score_after: number;
  winner: number | null;
  phase: Phase;
  next_turn: number | null;
}
export interface GameView {
  rules: Ruleset;
  phase: Phase;
  turn: number;
  first: number | null;
  winner: number | null;
  me: number;
  bot_kind: BotKind;
  sealed: boolean;
  my_planes: ObservedPlane[];
  my_marks: Mark[];
  my_resolved: boolean[];
  my_score: number;
  enemy_marks: Mark[];
  enemy_resolved: boolean[];
  enemy_revealed: Placement[];
  enemy_score: number;
  cannon_cost: number;
  score_cap: number;
  actions: number;
  seed: number;
}
export interface RollResult {
  a: number;
  b: number;
  first: number | null;
  view: GameView;
}
export interface FireResult {
  report: ShotReport;
  view: GameView;
}
export interface BotTurn {
  target: Pos;
  weapon: Weapon;
  report: ShotReport;
  view: GameView;
}

export const HUMAN = 0;
export const BOT = 1;

export const RULESET_LABEL: Record<Ruleset, string> = {
  structural: "结构损伤制",
  classic: "经典制",
};
export const BOT_LABEL: Record<BotKind, string> = {
  blind: "简单 · 盲射",
  chase: "普通 · 追打",
  sharp: "困难 · 算格",
};

export const gameShapes = (): Promise<ShapeView[]> => invoke("game_shapes");
export const gameStart = (ruleset: Ruleset, botKind: BotKind, seed?: number): Promise<GameView> =>
  invoke("game_start", { ruleset, botKind, seed: seed ?? null });
export const gameView = (): Promise<GameView> => invoke("game_view");
export const gamePlace = (cells: Pos[]): Promise<GameView> => invoke("game_place", { cells });
export const gameUndo = (): Promise<GameView> => invoke("game_undo");
export const gameClear = (): Promise<GameView> => invoke("game_clear");
export const gameSeal = (): Promise<GameView> => invoke("game_seal");
export const gameRoll = (): Promise<RollResult> => invoke("game_roll");
export const gameFire = (target: Pos, weapon: Weapon): Promise<FireResult> =>
  invoke("game_fire", { target, weapon });
export const gameBotMove = (): Promise<BotTurn> => invoke("game_bot_move");

// ---------- 坐标与标签 ----------
export const COLS = "ABCDEFGHIJ";

export const idx = (p: Pos): number => p.r * 10 + p.c;
export const inBoard = (p: Pos): boolean => p.r >= 0 && p.r < 10 && p.c >= 0 && p.c < 10;
export const colLabel = (c: number): string => COLS[c] ?? "?";
export const posLabel = (p: Pos): string => `${colLabel(p.c)}${p.r + 1}`;

/** 解析 "F7" 这样的坐标纸写法（大小写不敏感）。 */
export function parseCoord(raw: string): Pos | null {
  const m = /^\s*([A-Ja-j])\s*(\d{1,2})\s*$/.exec(raw);
  if (!m) return null;
  const c = COLS.indexOf(m[1].toUpperCase());
  const r = Number(m[2]) - 1;
  if (c < 0 || r < 0 || r > 9) return null;
  return { r, c };
}

export const MARK_GLYPH: Record<Mark, string> = {
  unknown: "",
  miss: "?",
  light: "!",
  heavy: "O",
  destroyed: "X",
};

export const PART_CLASS: Record<Part, string> = {
  nose: "part-nose",
  wing: "part-wing",
  fuselage: "part-fuselage",
  tail: "part-tail",
};

export const DIR_LABEL: Record<Dir, string> = {
  up: "↑ 朝上",
  right: "→ 朝右",
  down: "↓ 朝下",
  left: "← 朝左",
};

export const NEXT_DIR: Record<Dir, Dir> = {
  up: "right",
  right: "down",
  down: "left",
  left: "up",
};

export const CANNON_SHAPE_HINT = "3×3（中心周围 8 格 + 中心）";

/** 以 center 为中心的 3×3 区域（用于准星预览）。 */
export function square3x3(center: Pos): Pos[] {
  const out: Pos[] = [];
  for (let dr = -1; dr <= 1; dr++) {
    for (let dc = -1; dc <= 1; dc++) {
      const p = { r: center.r + dr, c: center.c + dc };
      if (inBoard(p)) out.push(p);
    }
  }
  return out;
}
