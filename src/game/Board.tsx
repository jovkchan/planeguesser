import { useRef, type CSSProperties, type PointerEvent, type Ref } from "react";
import { COLS, MARK_GLYPH, idx, type Mark, type Part, type Pos } from "./api";

/** 一格要画什么。所有字段都可省略（空格纸）。 */
export interface CellView {
  /** 己方飞机格（机头/机翼/机身/尾翼）。 */
  part?: Part | null;
  /** 机头格上标机号 1..3。 */
  planeNo?: number | null;
  /** 部署预览：合法（ok）/ 非法（bad）。 */
  preview?: "ok" | "bad" | null;
  previewPart?: Part | null;
  /** 描线顺序（机头 0 → 机身轴 1/2 → 尾翼 3），驱动逐格点亮动画的延迟。 */
  previewOrder?: number;
  /** 刚落下的一架：弹入盖章动画。 */
  stamp?: boolean;
  /** 盖章顺序（与描线顺序一致），驱动逐格弹入的延迟。 */
  stampOrder?: number;
  /** 公开印记 `? ! O X`。 */
  mark?: Mark | null;
  /** 属于已击毁显露的飞机格（斜纹）。 */
  wreck?: boolean;
  selected?: boolean;
  /** 人间大炮 3×3 预览范围。 */
  cannonArea?: boolean;
  /** 本次开炮刚结算的格（闪一下）。 */
  flash?: "hit" | "miss" | null;
  /** 刚被选为目标（炮弹飞行中）。 */
  incoming?: boolean;
}

const MARK_CLASS: Record<Exclude<Mark, "unknown">, string> = {
  destroyed: "m-X",
  heavy: "m-O",
  light: "m-ex",
  miss: "m-q",
};

interface BoardProps {
  cells: CellView[];
  /** 格子边长（px）。原型：对战 38，部署 40。 */
  cellPx?: number;
  /** 是否可交互（决定指针样式与 aria）。 */
  interactive?: boolean;
  onDown?: (p: Pos) => void;
  onEnter?: (p: Pos) => void;
  onUp?: (p: Pos) => void;
  onLeave?: () => void;
  /** 棋盘根元素引用（Pixi 特效层据此定位格中心）。 */
  boardRef?: Ref<HTMLDivElement>;
  shake?: boolean;
}

/** 10×10 坐标纸棋盘：原型 `.board` 网格（行列表头 + 格子）。 */
export function Board({
  cells,
  cellPx = 38,
  interactive,
  onDown,
  onEnter,
  onUp,
  onLeave,
  boardRef,
  shake,
}: BoardProps) {
  // 触摸拖拽：触屏的指针会被隐式捕获在按下的那一格，跨格移动不会再触发其它格的 pointerenter。
  // 这里在棋盘容器上监听 pointermove，用坐标反查当前落在哪一格，补上「按住拖过一格点亮一层」。
  const draggingRef = useRef(false);
  const lastCellRef = useRef("");

  const onBoardMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!interactive || !onEnter || !draggingRef.current) return;
    const el = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
    const cell = el?.closest?.(".cell") as HTMLElement | null;
    if (!cell) return;
    const r = Number(cell.dataset.r);
    const c = Number(cell.dataset.c);
    if (!Number.isFinite(r) || !Number.isFinite(c)) return;
    const key = `${r}-${c}`;
    if (lastCellRef.current === key) return;
    lastCellRef.current = key;
    onEnter({ r, c });
  };

  const nodes: React.ReactNode[] = [];
  nodes.push(<div key="corner" className="corner" />);
  for (let c = 0; c < 10; c++) {
    nodes.push(
      <div key={`ch${c}`} className="col-lab">
        {COLS[c]}
      </div>,
    );
  }
  for (let r = 0; r < 10; r++) {
    nodes.push(
      <div key={`rh${r}`} className="row-lab">
        {r + 1}
      </div>,
    );
    for (let c = 0; c < 10; c++) {
      const p: Pos = { r, c };
      const cv = cells[idx(p)] ?? {};
      const cls = ["cell"];
      if ((r + c) % 2 === 1) cls.push("alt");
      if (cv.part) cls.push("plane", cv.part);
      if (cv.preview) {
        cls.push("ghost", cv.preview);
        if (cv.previewPart) cls.push(cv.previewPart);
      }
      if (cv.stamp) cls.push("stamp");
      if (cv.wreck) cls.push("revealed");
      if (cv.selected) cls.push("selected");
      if (cv.cannonArea) cls.push("cannon-area");
      if (cv.flash) cls.push("flash-" + cv.flash);
      if (cv.incoming) cls.push("incoming");

      const vars: Record<string, string | number> = {};
      if (cv.previewOrder !== undefined) vars["--pi"] = cv.previewOrder;
      if (cv.stampOrder !== undefined) vars["--si"] = cv.stampOrder;
      const style = Object.keys(vars).length > 0 ? (vars as CSSProperties) : undefined;

      const mark = cv.mark && cv.mark !== "unknown" ? cv.mark : null;
      nodes.push(
        <div
          key={`c${r}-${c}`}
          className={cls.join(" ")}
          style={style}
          data-r={r}
          data-c={c}
          data-coord={`${COLS[c]}${r + 1}`}
          role={interactive ? "button" : undefined}
          aria-label={`${COLS[c]}${r + 1}`}
          onPointerDown={
            interactive && onDown
              ? (e: PointerEvent<HTMLDivElement>) => {
                  e.preventDefault();
                  onDown(p);
                }
              : undefined
          }
          onPointerEnter={interactive && onEnter ? () => onEnter(p) : undefined}
          onPointerUp={interactive && onUp ? () => onUp(p) : undefined}
        >
          {cv.planeNo ? <span className="pbadge">{cv.planeNo}</span> : null}
          {mark ? (
            mark === "miss" ? (
              <span className="mark m-q">{MARK_GLYPH[mark]}</span>
            ) : (
              <span className={"mark " + MARK_CLASS[mark]}>
                <span className="mb">{MARK_GLYPH[mark]}</span>
              </span>
            )
          ) : null}
        </div>,
      );
    }
  }

  return (
    <div
      ref={boardRef}
      className={"board" + (shake ? " shake" : "")}
      style={{ "--cell": `${cellPx}px` } as CSSProperties}
      data-interactive={interactive ? "true" : undefined}
      onPointerDown={() => {
        draggingRef.current = true;
        lastCellRef.current = "";
      }}
      onPointerMove={onBoardMove}
      onPointerUp={() => {
        draggingRef.current = false;
      }}
      onPointerCancel={() => {
        draggingRef.current = false;
      }}
      onPointerLeave={() => {
        draggingRef.current = false;
        onLeave?.();
      }}
    >
      {nodes}
    </div>
  );
}
