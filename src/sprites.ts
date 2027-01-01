// 像素头像与太空人像素画（与效果图同源，保证界面风格一致）

export type AvatarKey = "mug" | "cat" | "calc" | "plant" | "stapler" | "monitor";

export const AVATAR_KEYS: AvatarKey[] = ["mug", "cat", "calc", "plant", "stapler", "monitor"];

type Sprite = { bg: string; p: Record<string, string>; rows: string[] };

export const AVATARS: Record<AvatarKey, Sprite> = {
  mug: {
    bg: "#9fd3e6",
    p: { k: "#1a2430", b: "#fbf1da", l: "#8b5a36", w: "#ffffff" },
    rows: [
      "...w..w...",
      "....w..w..",
      ".kkkkkkkk.",
      ".kbbbbbbk.",
      ".kbllllbk.",
      ".kbllllbkk",
      ".kbllllbkk",
      ".kbbbbbbkk",
      "..kkkkkk..",
      "..........",
    ],
  },
  cat: {
    bg: "#ffe6a8",
    p: { k: "#1a2430", g: "#e9a052", w: "#fff6df" },
    rows: [
      "k........k",
      "kk......kk",
      "kkkkkkkkkk",
      "kggggggggk",
      "kgwkggkwgk",
      "kggggggggk",
      "kgggkkgggk",
      "kggggggggk",
      ".kkkkkkkk.",
      "..........",
    ],
  },
  calc: {
    bg: "#f7d98b",
    p: { k: "#1a2430", g: "#8fd0a8", G: "#d7f5c8", l: "#f4e8cd" },
    rows: [
      ".kkkkkkkk.",
      ".kggggggk.",
      ".kGggggGk.",
      ".kggggggk.",
      ".kkkkkkkk.",
      ".klklklkk.",
      ".klklklkk.",
      ".klklklkk.",
      ".kkkkkkkk.",
      "..........",
    ],
  },
  plant: {
    bg: "#d5e9f0",
    p: { k: "#1a2430", g: "#6fbf8b", G: "#a9e3ad", p: "#cf7d55" },
    rows: [
      "....GG....",
      "...GggG...",
      "..GggggG..",
      ".GggggggG.",
      "..gggggg..",
      "...gggg...",
      "...kkkk...",
      "...kpppk..",
      "...kpppk..",
      "...kkkk...",
    ],
  },
  stapler: {
    bg: "#f5dfb3",
    p: { k: "#1a2430", r: "#d9534f", m: "#c9c2b2" },
    rows: [
      "..........",
      "...kkkkkk.",
      "..krrrrrrk",
      ".krrrrrrrk",
      ".krrrrrrrk",
      ".kkkkkkkkk",
      ".kmmmmmmmk",
      ".kkkkkkkkk",
      "..........",
      "..........",
    ],
  },
  monitor: {
    bg: "#f2e2bd",
    p: { k: "#1a2430", b: "#d9c8a4", g: "#2f6f6a", G: "#8fe0c0" },
    rows: [
      ".kkkkkkkk.",
      ".kbbbbbbk.",
      ".kbgggggk.",
      ".kbgGGggk.",
      ".kbgggggk.",
      ".kbbbbbbk.",
      ".kkkkkkkk.",
      "....kk....",
      "...kkkk...",
      "..........",
    ],
  },
};

/** 太空人像素画（人间大炮炮弹）—— 12×12 */
export const ASTRO_ROWS: string[] = [
  "....kkkk....",
  "...kwwwwk...",
  "..kwWwwwwk..",
  "..kwvvvvvk..",
  "..kwvVVvvk..",
  "..kwwwwwwk..",
  ".kkwrrrrwkk.",
  ".kwkwwwwkwk.",
  "..kwwwwwwk..",
  "..kwk..kwk..",
  "..kgk..kgk..",
  "...kk..kk...",
];

export const ASTRO_PALETTE: Record<string, string> = {
  k: "#1a2430",
  w: "#f4e8cd",
  W: "#fff8e6",
  v: "#4e7188",
  V: "#8fb4c9",
  r: "#cf3d4a",
  g: "#f2c14e",
};

export function avatarSvg(name: AvatarKey, scale = 4): string {
  const sp = AVATARS[name] ?? AVATARS.mug;
  const rows = sp.rows;
  const w = rows[0].length;
  const h = rows.length;
  let out = `<svg xmlns="http://www.w3.org/2000/svg" width="${w * scale}" height="${h * scale}" viewBox="0 0 ${w} ${h}" shape-rendering="crispEdges">`;
  out += `<rect width="${w}" height="${h}" fill="${sp.bg}"/>`;
  for (let y = 0; y < h; y++) {
    const row = rows[y];
    for (let x = 0; x < row.length; x++) {
      const ch = row[x];
      if (ch === "." || ch === " ") continue;
      const col = sp.p[ch];
      if (!col) continue;
      out += `<rect x="${x}" y="${y}" width="1" height="1" fill="${col}"/>`;
    }
  }
  out += "</svg>";
  return out;
}
