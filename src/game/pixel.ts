// 像素小图（与设计原型 mockups/mockup.js 同一套像素数据，手工绘制、随项目分发）。

const MONO: Record<string, string[]> = {
  chat: [
    ".######.",
    "########",
    "########",
    "########",
    ".######.",
    "..##....",
    "..#.....",
    "........",
  ],
  plane: [
    "....##....",
    "....##....",
    "..######..",
    "##########",
    "....##....",
    "....##....",
    "...####...",
    "..##..##..",
    "..........",
    "..........",
  ],
  lock: [
    "..######..",
    ".##....##.",
    ".##....##.",
    "##########",
    "##########",
    "####..####",
    "####..####",
    "##########",
    "##########",
    "..........",
  ],
};

export type MonoName = keyof typeof MONO;

export function monoSvg(name: MonoName, color: string, scale = 2): string {
  const rows = MONO[name] ?? [];
  const w = rows[0]?.length ?? 0;
  const h = rows.length;
  let out = `<svg xmlns="http://www.w3.org/2000/svg" width="${w * scale}" height="${h * scale}" viewBox="0 0 ${w} ${h}" shape-rendering="crispEdges">`;
  for (let y = 0; y < h; y++) {
    const row = rows[y];
    for (let x = 0; x < row.length; x++) {
      if (row[x] !== "#") continue;
      out += `<rect x="${x}" y="${y}" width="1" height="1" fill="${color}"/>`;
    }
  }
  return out + "</svg>";
}

export interface ColorSprite {
  p: Record<string, string>;
  rows: string[];
}

export const AMMO_SPRITES: Record<string, ColorSprite> = {
  paper: {
    p: { k: "#1a2430", w: "#fff8e7", g: "#d9cdb3" },
    rows: [
      "............",
      "....kkkk....",
      "...kwwwwk...",
      "..kwwggwwk..",
      ".kwwgwwgwwk.",
      ".kwgwwwwgwk.",
      ".kwwgwwgwwk.",
      "..kwwggwwk..",
      "...kwggwk...",
      "....kkkk....",
      "............",
      "............",
    ],
  },
  pencil: {
    p: { k: "#1a2430", y: "#f2c14e", Y: "#ffe08a" },
    rows: [
      "......kkk",
      ".....kyyk",
      "....kyyyk",
      "...kYyyk.",
      "..kYyyk..",
      ".kYyyk...",
      ".kkkk....",
      ".kk......",
      ".........",
    ],
  },
  poop: {
    p: { k: "#3a2418", b: "#8b5a36", B: "#b07a4e", w: "#ffffff" },
    rows: [
      "............",
      ".....kkk....",
      "....kBBBk...",
      "...kBbbbBk..",
      "..kBbbbbbBk.",
      ".kBbbbbbbbBk",
      ".kbbbbbbbbbk",
      ".kbwkbbkwbk.",
      ".kbbbbbbbbbk",
      "..kbbbbbbk..",
      "...kkkkkk...",
      "............",
    ],
  },
  coffee: {
    p: { k: "#1a2430", w: "#fbf1da", b: "#8b5a36", s: "#c9c2b2" },
    rows: [
      "............",
      "....s..s....",
      "...s..s.....",
      ".kkkkkkkkkk.",
      ".kwwwwwwwwk.",
      ".kwbbbbbbwk.",
      "..kwbbbbwk..",
      "...kwwwwk...",
      "....kkkk....",
      "............",
      "............",
      "............",
    ],
  },
  slipper: {
    p: { k: "#1a2430", r: "#d9534f", R: "#f08a84", y: "#f2c14e", Y: "#ffe08a" },
    rows: [
      "............",
      "...kkkkkk...",
      "..kRRRRRRk..",
      ".krrrrrrrrk.",
      ".krrrrrrrrk.",
      ".krrrkkrrrk.",
      ".krrrrrrrrk.",
      ".kYYYYYYYYk.",
      "..kYYYYYYk..",
      "...kkkkkk...",
      "............",
      "............",
    ],
  },
  fish: {
    p: { k: "#1a2430", g: "#9bb6aa", w: "#eef5ef", d: "#4e7188" },
    rows: [
      "............",
      "....kkkkk...",
      "..kkgggggkk.",
      ".kwkkggggggk",
      ".kwwgggggggk",
      "..kkgggggkk.",
      "....kkkkkk..",
      ".....kgwgk..",
      "......kkk...",
      "............",
      "............",
      "............",
    ],
  },
  cannon: {
    p: { k: "#1a2430", w: "#f4e8cd", W: "#fff8e6", v: "#4e7188", V: "#8fb4c9", r: "#cf3d4a", g: "#f2c14e" },
    rows: [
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
    ],
  },
};

export function ammoSvg(id: string, scale = 2): string {
  const sp = AMMO_SPRITES[id] ?? AMMO_SPRITES.paper;
  const w = sp.rows[0].length;
  const h = sp.rows.length;
  let out = `<svg xmlns="http://www.w3.org/2000/svg" width="${w * scale}" height="${h * scale}" viewBox="0 0 ${w} ${h}" shape-rendering="crispEdges">`;
  for (let y = 0; y < h; y++) {
    const row = sp.rows[y];
    for (let x = 0; x < row.length; x++) {
      const col = sp.p[row[x]];
      if (!col) continue;
      out += `<rect x="${x}" y="${y}" width="1" height="1" fill="${col}"/>`;
    }
  }
  return out + "</svg>";
}

/** 窗外夜景：224×50 像素画，贴在 stage 顶部墙条左侧。 */
export function windowSvg(): string {
  let s = '<svg xmlns="http://www.w3.org/2000/svg" width="224" height="50" viewBox="0 0 224 50" shape-rendering="crispEdges">';
  s += '<rect width="224" height="50" fill="#0a1a27"/>';
  s += '<rect x="0" y="0" width="224" height="14" fill="#0e2333"/>';
  s += '<rect x="170" y="7" width="12" height="12" fill="#f2e2a4"/><rect x="173" y="6" width="6" height="14" fill="#f2e2a4"/><rect x="176" y="4" width="2" height="2" fill="#c9b06f"/>';
  s += '<rect x="28" y="9" width="2" height="2" fill="#9fd3e6"/><rect x="66" y="5" width="2" height="2" fill="#9fd3e6"/><rect x="112" y="11" width="2" height="2" fill="#e9d9a0"/><rect x="148" y="4" width="2" height="2" fill="#9fd3e6"/><rect x="204" y="16" width="2" height="2" fill="#e9d9a0"/>';
  const blds: [number, number, number, number, string][] = [
    [4, 22, 26, 28, "#122c3d"],
    [32, 30, 18, 20, "#18394d"],
    [52, 18, 24, 32, "#0f2838"],
    [78, 26, 16, 24, "#1a3d50"],
    [96, 12, 26, 38, "#122f42"],
    [124, 24, 20, 26, "#173a4d"],
    [146, 32, 16, 18, "#112b3c"],
    [164, 22, 22, 28, "#1b3f52"],
    [188, 28, 26, 22, "#132d3f"],
  ];
  blds.forEach((b, bi) => {
    s += `<rect x="${b[0]}" y="${b[1]}" width="${b[2]}" height="${b[3]}" fill="${b[4]}"/>`;
    for (let wy = b[1] + 4; wy < b[1] + b[3] - 3; wy += 7) {
      for (let wx = b[0] + 4; wx < b[0] + b[2] - 3; wx += 7) {
        const lit = (wx + wy + bi * 5) % 4 === 0;
        s += `<rect x="${wx}" y="${wy}" width="3" height="3" fill="${lit ? "#f2c14e" : "#234a5c"}"/>`;
      }
    }
  });
  s += '<rect x="0" y="46" width="224" height="4" fill="#06100d"/>';
  s += '<rect x="72" y="0" width="4" height="50" fill="#06100d"/><rect x="148" y="0" width="4" height="50" fill="#06100d"/><rect x="0" y="22" width="224" height="3" fill="#06100d"/>';
  return s + "</svg>";
}

/** 挂钟：25×25 像素放大 2 倍 → 50×50。 */
export function clockSvg(): string {
  return (
    '<svg xmlns="http://www.w3.org/2000/svg" width="50" height="50" viewBox="0 0 25 25" shape-rendering="crispEdges">' +
    '<rect x="2" y="1" width="21" height="23" fill="#07110f"/><rect x="1" y="3" width="23" height="19" fill="#07110f"/>' +
    '<rect x="3" y="2" width="19" height="21" fill="#c8b792"/><rect x="4" y="3" width="17" height="19" fill="#fbf3e0"/>' +
    '<rect x="5" y="4" width="2" height="2" fill="#1a2430"/><rect x="18" y="4" width="2" height="2" fill="#1a2430"/><rect x="5" y="18" width="2" height="2" fill="#1a2430"/><rect x="18" y="18" width="2" height="2" fill="#1a2430"/>' +
    '<rect x="12" y="6" width="2" height="8" fill="#1a2430"/><rect x="12" y="12" width="7" height="2" fill="#1a2430"/><rect x="11" y="11" width="4" height="4" fill="#cf3d4a"/>' +
    "</svg>"
  );
}
