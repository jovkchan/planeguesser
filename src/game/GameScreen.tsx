import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { invoke } from "@tauri-apps/api/core";
import { avatarSvg } from "../sprites";
import { inTauri, type Profile } from "../profile";
import { Board, type CellView } from "./Board";
import { BurnRow, ChatRow, useBurnDesk } from "./ChatKit";
import MentionInput from "./MentionInput";
import { createGameFx, type GameFx, type Pt, type ShotFxHandle } from "./fx";
import { ammoSvg, clockSvg, monoSvg, windowSvg } from "./pixel";
import {
  EMOTES,
  TTL_UNREAD,
  meshPoll,
  meshSendBurn,
  meshSendChat,
  meshStop,
  roomClear,
  roomFire,
  roomLeave,
  roomPlace,
  roomPoll,
  roomRoll,
  roomSeal,
  roomUndo,
  safeAvatar,
  type MeshPoll,
  type RoomEvent,
  type RoomPoll,
} from "./mesh";
import {
  BOT,
  BOT_LABEL,
  DIR_LABEL,
  HUMAN,
  NEXT_DIR,
  RULESET_LABEL,
  gameBotMove,
  gameClear,
  gameFire,
  gamePlace,
  gameRoll,
  gameSeal,
  gameShapes,
  gameStart,
  gameUndo,
  idx,
  inBoard,
  posLabel,
  square3x3,
  type BotKind,
  type Dir,
  type GameView,
  type Pos,
  type Ruleset,
  type ShapeCell,
  type ShotReport,
  type Weapon,
} from "./api";

export interface OnlineSession {
  initial: RoomPoll;
}

interface GameScreenProps {
  profile: Profile;
  ruleset: Ruleset;
  botKind: BotKind;
  /** 返回上一级：人机模式回主页；联机模式回茶水间。 */
  onExit: () => void;
  /** 联机模式：离开房间并停掉大厅，直接回主页。 */
  onExitHome?: () => void;
  /** 传入即进入联机房间模式（M3）。 */
  online?: OnlineSession;
}

/** 人机与联机共用的视野：SeatView 多一个 enemy_sealed，GameView 多 bot_kind/seed。 */
type View = Omit<GameView, "bot_kind" | "seed"> & { enemy_sealed?: boolean };

type Shapes = Partial<Record<Dir, ShapeCell[]>>;

const AMMO = [
  { id: "paper", name: "纸团" },
  { id: "pencil", name: "铅笔" },
  { id: "poop", name: "便便" },
  { id: "coffee", name: "咖啡" },
  { id: "slipper", name: "拖鞋" },
  { id: "fish", name: "咸鱼" },
] as const;
type AmmoId = (typeof AMMO)[number]["id"] | "cannon";

type PipStatus = "full" | "light" | "heavy" | "down";
const PIP_COLOR: Record<PipStatus, string> = {
  full: "#7fd1ae",
  light: "#f2c14e",
  heavy: "#e9723a",
  down: "#6b4a47",
};

/** 解剖图（机头朝上，5×4）：[部位, 文字] 或 null（空格）。 */
const ANATOMY_GRID: ([string, string] | null)[] = [
  null,
  null,
  ["nose", "机头"],
  null,
  null,
  ["wing", "机翼"],
  ["wing", "翼"],
  ["fuselage", "机身"],
  ["wing", "翼"],
  ["wing", "机翼"],
  null,
  null,
  ["fuselage", "机身"],
  null,
  null,
  null,
  ["tail", "尾翼"],
  ["fuselage", "机身"],
  ["tail", "尾翼"],
  null,
];

type LogTone = "x" | "o" | "e" | "q" | "c" | "sys";

interface LogEntry {
  id: number;
  left: string;
  right: string;
  tone: LogTone;
}

interface Flight {
  key: number;
  side: "own" | "enemy";
  target: Pos;
  weapon: Weapon;
  cells: Pos[];
}

interface Flash {
  id: number;
  side: "own" | "enemy";
  cells: Pos[];
  kind: "hit" | "miss";
}

interface Stats {
  yourShots: number;
  yourHits: number;
  botShots: number;
  botHits: number;
}

interface PendingBattle {
  a: number;
  b: number;
  first: number;
  view: GameView;
}

const EMPTY_STATS: Stats = { yourShots: 0, yourHits: 0, botShots: 0, botHits: 0 };

const DIE_PIPS: Record<number, number[]> = {
  1: [4],
  2: [0, 8],
  3: [0, 4, 8],
  4: [0, 2, 6, 8],
  5: [0, 2, 4, 6, 8],
  6: [0, 2, 3, 5, 6, 8],
};

function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => {
    window.setTimeout(resolve, ms);
  });
}

/** 以 nose 为机头、dir 为朝向的全部格子与部位。 */
function cellsAt(shapes: Shapes, dir: Dir, nose: Pos): { pos: Pos; part: ShapeCell["part"] }[] {
  const sp = shapes[dir];
  if (!sp) return [];
  return sp.map((c) => ({ pos: { r: nose.r + c.dr, c: nose.c + c.dc }, part: c.part }));
}

/** 从机头指向机尾的方向（用于给拖拽描线排先后：机头 0 → 中轴 1/2 → 尾翼 3）。 */
const TAIL_VEC: Record<Dir, [number, number]> = {
  up: [1, 0],
  down: [-1, 0],
  left: [0, 1],
  right: [0, -1],
};

function strokeOrder(dir: Dir, dr: number, dc: number): number {
  const [tr, tc] = TAIL_VEC[dir];
  const proj = dr * tr + dc * tc;
  return proj < 0 ? 0 : Math.min(3, proj);
}

function pct(hits: number, shots: number): string {
  return `${shots > 0 ? Math.round((hits / shots) * 100) : 0}%`;
}

/** 一次开炮 → 原型式战报行：左侧「谁 → 坐标」，右侧「印记 + 结果」，按最高伤害着色。 */
function reportEntries(report: ShotReport, actor: "you" | "opp", foeName = "机器人"): Omit<LogEntry, "id">[] {
  const who = actor === "you" ? "你" : foeName;
  const tgt = posLabel(report.target);
  if (report.weapon === "ammo") {
    const c = report.cells[0];
    if (!c) return [];
    const gain = c.attacker_gain > 0 ? ` +${c.attacker_gain}` : "";
    if (c.hit === "miss") {
      return [{ left: `${who} → ${tgt}`, right: "? 空", tone: "q" }];
    }
    if (c.hit === "light") {
      return [{ left: `${who} → ${tgt}`, right: `! 轻伤${gain}`, tone: "e" }];
    }
    if (c.hit === "heavy") {
      return [{ left: `${who} → ${tgt}`, right: `O 重伤${gain}`, tone: "o" }];
    }
    return [
      {
        left: `${who} → ${tgt}`,
        right: `${c.by_nose ? "X 击毁·机头秒杀" : "X 击毁·机体归零"}${gain}`,
        tone: "x",
      },
    ];
  }
  const hits = report.cells.filter((c) => c.hit !== "miss").length;
  const gain = report.cells.reduce((sum, c) => sum + c.attacker_gain, 0);
  let right = `3×3 ${hits}/${report.cells.length} +${gain}`;
  if (report.revealed.length > 0) right += ` 毁${report.revealed.length}`;
  return [{ left: `${who} 大炮 → ${tgt}`, right, tone: "c" }];
}

/** 骰子面：3×3 圆点，off 的格子透明。 */
/** 圆形倒计时：在「准备」阶段显示剩余秒数，圆环随剩余比例收缩。 */
function RunCountdown({ leftMs, totalMs }: { leftMs: number; totalMs: number }) {
  const total = Math.max(1, totalMs);
  const left = Math.max(0, Math.min(total, leftMs));
  const frac = left / total;
  const secs = Math.max(0, Math.ceil(left / 1000));
  const R = 46;
  const C = 2 * Math.PI * R;
  return (
    <div className={"run-countdown" + (secs <= 1 ? " hot" : "")} aria-label={`准备倒计时 ${secs} 秒`}>
      <svg viewBox="0 0 110 110" className="rc-svg" aria-hidden="true">
        <circle cx="55" cy="55" r={R} className="rc-track" />
        <circle
          cx="55"
          cy="55"
          r={R}
          className="rc-ring"
          strokeDasharray={C}
          strokeDashoffset={C * (1 - frac)}
          transform="rotate(-90 55 55)"
        />
      </svg>
      <span className="rc-num">{secs}</span>
      <span className="rc-label">准备</span>
    </div>
  );
}

function Die({ value, rolling }: { value: number | null; rolling: boolean }) {
  const on = value ? (DIE_PIPS[value] ?? []) : [];
  return (
    <div className={"die" + (rolling ? " rolling" : "")} aria-label={value ? `${value} 点` : "未掷"}>
      {Array.from({ length: 9 }, (_, i) => (
        <i key={i} className={on.includes(i) ? "" : "off"} />
      ))}
      {value ? null : <span className="die-q">?</span>}
    </div>
  );
}

export default function GameScreen({ profile, ruleset, botKind, onExit, onExitHome, online }: GameScreenProps) {
  const isOnline = !!online;
  const [shapes, setShapes] = useState<Shapes>({});
  const [view, setView] = useState<View | null>(null);
  const [err, setErr] = useState("");
  const [runId, setRunId] = useState(0);
  const [busy, setBusy] = useState(false);
  const tokenRef = useRef(0);
  /** 结算弹窗「截图」：保存结果提示 + 防连点（不改按钮文字，避免截进图里）。 */
  const [shotMsg, setShotMsg] = useState<{ text: string; bad: boolean } | null>(null);
  const shotBusyRef = useRef(false);
  /** 截图瞬间临时隐藏结算弹窗，只截机库/棋盘画面。 */
  const [shotHidden, setShotHidden] = useState(false);
  /** 结算卡收起为角落小图标：可继续看棋盘、翻战报复盘；点小图标再展开。 */
  const [resultMin, setResultMin] = useState(false);

  useEffect(() => {
    setShotMsg(null);
  }, [runId, view?.phase]);

  // 1280×720 设计稿：窗口尺寸变化时整体等比缩放居中
  const [scale, setScale] = useState(1);

  // 部署
  const [dir, setDir] = useState<Dir>("up");
  const [hover, setHover] = useState<Pos | null>(null);
  const [dragNose, setDragNose] = useState<Pos | null>(null);
  const [dragDir, setDragDir] = useState<Dir | null>(null);
  const [clearArmed, setClearArmed] = useState(false);
  const clearTimer = useRef<number | null>(null);
  /** 刚吸附落机的一架：给 10 格播“盖章”弹入动画，约半秒后清除。 */
  const [stamp, setStamp] = useState<{ cells: number[] } | null>(null);
  const stampTimer = useRef<number | null>(null);

  // 掷骰
  const [rolling, setRolling] = useState(false);
  const [dice, setDice] = useState<{ a: number; b: number } | null>(null);
  const [helpOpen, setHelpOpen] = useState(false);
  const [pending, setPending] = useState<PendingBattle | null>(null);

  // 对战
  const [selected, setSelected] = useState<Pos | null>(null);
  const [hoverEnemy, setHoverEnemy] = useState<Pos | null>(null);
  const [ammo, setAmmo] = useState<AmmoId>("paper");
  const [log, setLog] = useState<LogEntry[]>([]);
  const [stats, setStats] = useState<Stats>(EMPTY_STATS);
  const [flight, setFlight] = useState<Flight | null>(null);
  const [flash, setFlash] = useState<Flash | null>(null);
  const [shake, setShake] = useState<"own" | "enemy" | null>(null);
  const [hideOwn, setHideOwn] = useState(false);
  const [tabsCollapsed, setTabsCollapsed] = useState(false);

  // 联机（M3）
  const [room, setRoom] = useState<RoomPoll | null>(online?.initial ?? null);
  const [mesh, setMesh] = useState<MeshPoll | null>(null);
  const [tab, setTab] = useState<"log" | "chat">("log");
  const [chatText, setChatText] = useState("");
  const [burnMode, setBurnMode] = useState(false);
  const [burnSecs, setBurnSecs] = useState<number>(5);
  const [unread, setUnread] = useState(0);
  /** 对局中有人在茶水间 @我：顶部黄色像素提示条（点击打开茶水间页签）。 */
  const [mentionToast, setMentionToast] = useState<{ id: string; nick: string; text: string } | null>(null);
  /** 已点“封存机库”但服务器视野还没变成 sealed（加入者等房主回执）时的过渡态。 */
  const [sealPending, setSealPending] = useState(false);
  /** 联机掷骰浮层：双方封存后由房主自动掷骰，事件到达即开始翻滚动画。 */
  const [diceShow, setDiceShow] = useState(false);
  const [diceDecided, setDiceDecided] = useState(false);
  const [diceRes, setDiceRes] = useState<{ a: number; b: number; first: number } | null>(null);
  /** 联机：骰子停稳后出现“点我掷骰”按钮，双方各点一次才揭晓（不再是纯自动）。 */
  const [diceCanRoll, setDiceCanRoll] = useState(false);
  const [diceArmed, setDiceArmed] = useState(false);
  /** 联机掷骰等待状态：我方是否已掷、对方是否已掷（由房主 DiceWait 同步）。 */
  const [diceOppArmed, setDiceOppArmed] = useState(false);
  /** 联机掷骰后点了「开始对战」：本端进入等待/出手阶段。 */
  const [battleArmed, setBattleArmed] = useState(false);
  /** 联机「准备倒计时」：收到 Ready 事件开始，到 Dice 事件（掷骰结果）结束。 */
  const [readyT0, setReadyT0] = useState<number | null>(null);
  const [readyMs, setReadyMs] = useState(0);
  const [readyLeft, setReadyLeft] = useState(0);
  /** 飘屏横幅：「你先手 / 对手先手 / 轮到你了 / 对手回合」。 */
  const [banner, setBanner] = useState<{ id: number; text: string; tone: "you" | "opp" } | null>(null);
  const bannerIdRef = useRef(0);
  const bannerTimer = useRef<number | null>(null);
  const [leftMsg, setLeftMsg] = useState<string | null>(null);

  // 联机对手信息（房主端从 peer 取，加入者端从 joined 取）
  const oppInfo = (() => {
    if (!isOnline || !room) return null;
    if (room.peer) return { nick: room.peer.nick, avatar: room.peer.avatar, safety: room.peer.safety };
    if (room.joined) {
      return { nick: room.joined.host_nick, avatar: room.joined.host_avatar, safety: room.joined.safety };
    }
    return null;
  })();
  const foeName = isOnline ? (oppInfo?.nick ?? "对手") : "机器人";
  const foeAvatar = isOnline ? safeAvatar(oppInfo?.avatar) : "monitor";

  const logIdRef = useRef(0);
  const flightKeyRef = useRef(0);
  const flashIdRef = useRef(0);
  const shakeTimer = useRef<number | null>(null);
  const logPaneRef = useRef<HTMLDivElement | null>(null);

  // 联机（M3）用到的可变引用：避免 250ms 轮询闭包读到旧状态
  const roomRef = useRef<RoomPoll | null>(online?.initial ?? null);
  const viewRef = useRef<View | null>(null);
  viewRef.current = view;
  const tabRef = useRef(tab);
  tabRef.current = tab;
  const collapsedRef = useRef(tabsCollapsed);
  collapsedRef.current = tabsCollapsed;
  /** 炮弹动画播放中：暂停用服务器视野覆盖当前画面，避免印记提前出现。 */
  const animatingRef = useRef(false);
  const shotChainRef = useRef<Promise<void>>(Promise.resolve());
  const dispatchRef = useRef<(ev: RoomEvent) => void>(() => {});
  const absorbMeshRef = useRef<(m: MeshPoll) => void>(() => {});
  const leftHandledRef = useRef(false);

  // Pixi 特效层与棋盘定位
  const gsRef = useRef<HTMLDivElement | null>(null);
  const ownBoardRef = useRef<HTMLDivElement | null>(null);
  const enemyBoardRef = useRef<HTMLDivElement | null>(null);
  const fxCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const fxRef = useRef<GameFx | null>(null);

  // 墙上的日期时间：挂载时取一次本机时间
  const clockText = useMemo(() => {
    const d = new Date();
    const wd = "日一二三四五六"[d.getDay()];
    return `周${wd} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  }, []);

  useEffect(() => {
    const fit = () => setScale(Math.min(window.innerWidth / 1280, window.innerHeight / 720));
    fit();
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, []);

  // ---------- 开局 / 重开 ----------
  useEffect(() => {
    const token = ++tokenRef.current;
    if (!inTauri()) {
      setErr(
        isOnline
          ? "联机对战需要在 Windows 桌面端运行（当前是浏览器预览，加密房间与大厅都在 Rust 侧）。"
          : "人机对战需要在 Windows 桌面端运行（当前是浏览器预览，规则内核在 Rust 侧）。",
      );
      return;
    }
    setView(null);
    setErr("");
    setBusy(false);
    setLog([]);
    setStats(EMPTY_STATS);
    setSelected(null);
    setHoverEnemy(null);
    setAmmo("paper");
    setHideOwn(false);
    setTabsCollapsed(false);
    setResultMin(false);
    setDir("up");
    setHover(null);
    setDragNose(null);
    setDragDir(null);
    setClearArmed(false);
    setRolling(false);
    setDice(null);
    setDiceCanRoll(false);
    setDiceArmed(false);
    setReadyT0(null);
    setReadyMs(0);
    setReadyLeft(0);
    setBattleArmed(false);
    setPending(null);
    setFlight(null);
    setFlash(null);
    setShake(null);
    setStamp(null);
    (async () => {
      try {
        const sh = await gameShapes();
        if (tokenRef.current !== token) return;
        const map: Shapes = {};
        for (const s of sh) map[s.dir] = s.cells;
        setShapes(map);
        if (isOnline) {
          if (online) {
            roomRef.current = online.initial;
            setRoom(online.initial);
            setView(online.initial.view);
          }
          return;
        }
        const v = await gameStart(ruleset, botKind);
        if (tokenRef.current !== token) return;
        setView(v);
      } catch (e) {
        if (tokenRef.current === token) setErr(errText(e));
      }
    })();
    return () => {
      if (shakeTimer.current !== null) window.clearTimeout(shakeTimer.current);
      if (clearTimer.current !== null) window.clearTimeout(clearTimer.current);
      if (stampTimer.current !== null) window.clearTimeout(stampTimer.current);
    };
  }, [runId, ruleset, botKind]);

  // 联机「准备倒计时」：收到 Ready 后每 100ms 刷新剩余毫秒；倒计时归零等 Dice 事件
  useEffect(() => {
    if (readyT0 === null) return;
    const t = window.setInterval(() => {
      const left = Math.max(0, readyMs - (Date.now() - readyT0));
      setReadyLeft(left);
    }, 100);
    return () => window.clearInterval(t);
  }, [readyT0, readyMs]);

  // 联机：骰子定格揭晓后自动收起骰卡、直接进入对战（无需再点“开始对战”），
  // 随后先手横幅从棋盘上方飘出（两端同一时刻收到 Dice，文案互补）。
  useEffect(() => {
    if (!isOnline) return;
    if (!diceShow) return;
    if (!diceDecided || !diceRes) return;
    const t = window.setTimeout(() => {
      setDiceShow(false);
      setBattleArmed(true);
      pushLog([
        {
          left: "",
          right: `掷骰 你 ${diceRes.a} : 对手 ${diceRes.b}，${diceRes.first === HUMAN ? "你先手" : "对手先手"}。`,
          tone: "sys",
        },
      ]);
      const mine = diceRes.first === HUMAN;
      showBanner(mine ? "你先手" : "对手先手", mine ? "you" : "opp", 3000);
    }, 700);
    return () => window.clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOnline, diceShow, diceDecided, diceRes]);

  // 联机掷骰结果定格后，两端自动飘出先手横幅（你先手 / 对手先手），不用等点“开始对战”
  // 回合提示：进入对战（playing）后，轮到谁就飘一条横幅
  const lastTurnKeyRef = useRef<string>("");
  useEffect(() => {
    if (!view || view.phase !== "playing") {
      lastTurnKeyRef.current = "";
      return;
    }
    const key = `${view.actions}:${view.turn}`;
    if (lastTurnKeyRef.current === key) return;
    const firstTime = lastTurnKeyRef.current === "";
    lastTurnKeyRef.current = key;
    const onMine = view.turn === HUMAN;
    // 开局第一条由「先手」横幅负责，避免同时飘两条
    if (firstTime) return;
    showBanner(onMine ? "轮到你了 ▶" : `${foeName} 回合`, onMine ? "you" : "opp", 1600);
  }, [view, foeName]);

  // 联机：没有炮弹动画在播时，采用服务器最新视野（封存、掷骰、回合切换都由它同步）
  useEffect(() => {
    if (!isOnline || !room) return;
    if (room.view.sealed && sealPending) setSealPending(false);
    if (animatingRef.current) return;
    const nextV: View = room.view;
    setView((prev) => (prev && JSON.stringify(prev) === JSON.stringify(nextV) ? prev : nextV));
  }, [isOnline, room, sealPending]);

  // 联机：每 250ms 轮询房间事件与大厅快照（事件在轮询返回时现场分发，不经过 state，避免漏事件）
  useEffect(() => {
    if (!isOnline) return;
    let cancelled = false;
    const tick = async () => {
      try {
        const p = await roomPoll();
        if (cancelled) return;
        roomRef.current = p;
        setRoom(p);
        for (const ev of p.events) dispatchRef.current(ev);
      } catch (e) {
        if (!cancelled && !leftHandledRef.current) {
          leftHandledRef.current = true;
          animatingRef.current = false;
          setBusy(false);
          setLeftMsg(errText(e));
        }
      }
      try {
        const m = await meshPoll();
        if (!cancelled) absorbMeshRef.current(m);
      } catch {
        /* 大厅未启动：忽略（联机对局本身不依赖茶水间在线） */
      }
    };
    const timer = window.setInterval(() => void tick(), 250);
    void tick();
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [isOnline]);

  // PixiJS 特效层：对局界面挂载后初始化一次；换局（view 回到 null）或退出时销毁。
  const hasView = view !== null;
  useEffect(() => {
    if (!hasView) return;
    const canvas = fxCanvasRef.current;
    if (!canvas) return;
    let cancelled = false;
    let fx: GameFx | null = null;
    createGameFx(canvas)
      .then((f) => {
        if (cancelled) {
          f?.destroy();
          return;
        }
        fx = f;
        fxRef.current = f;
      })
      .catch(() => {
        /* WebGL 不可用：退回纯计时 + CSS 闪格，不影响规则与流程 */
      });
    return () => {
      cancelled = true;
      fx?.destroy();
      fx = null;
      fxRef.current = null;
    };
  }, [hasView]);

  // 错误提示 3.5 秒后自动消失
  useEffect(() => {
    if (!err) return;
    const t = window.setTimeout(() => setErr(""), 3500);
    return () => window.clearTimeout(t);
  }, [err]);

  // 被 @ 的顶部提示 5 秒后自动消失
  useEffect(() => {
    if (!mentionToast) return;
    const t = window.setTimeout(() => setMentionToast(null), 5000);
    return () => window.clearTimeout(t);
  }, [mentionToast]);

  // 茶水间时间线（对局内聊天页签与底部聊天条共用）
  const chatTimeline = useMemo(() => mesh?.timeline ?? [], [mesh]);
  const burnDesk = useBurnDesk(chatTimeline, (m) => setErr(m));

  // 战报 / 茶水间滚动到底部
  useEffect(() => {
    const el = logPaneRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [log, tabsCollapsed, tab, chatTimeline.length]);

  const pushLog = (entries: Omit<LogEntry, "id">[]) => {
    if (entries.length === 0) return;
    setLog((prev) => {
      const next = prev.slice();
      for (const e of entries) next.push({ ...e, id: ++logIdRef.current });
      return next.slice(-80);
    });
  };

  const bumpStats = (actor: "you" | "opp", report: ShotReport) => {
    const hit = report.cells.some((c) => c.hit !== "miss");
    setStats((s) =>
      actor === "you"
        ? { ...s, yourShots: s.yourShots + 1, yourHits: s.yourHits + (hit ? 1 : 0) }
        : { ...s, botShots: s.botShots + 1, botHits: s.botHits + (hit ? 1 : 0) },
    );
  };

  const flashCells = (side: "own" | "enemy", report: ShotReport, weapon: Weapon) => {
    const id = ++flashIdRef.current;
    const anyHit = report.cells.some((c) => c.hit !== "miss");
    setFlash({ id, side, cells: report.cells.map((c) => c.cell), kind: anyHit ? "hit" : "miss" });
    window.setTimeout(
      () => {
        setFlash((f) => (f && f.id === id ? null : f));
      },
      weapon === "cannon" ? 1400 : 650,
    );
  };

  const triggerShake = (side: "own" | "enemy") => {
    setShake(side);
    if (shakeTimer.current !== null) window.clearTimeout(shakeTimer.current);
    shakeTimer.current = window.setTimeout(() => setShake(null), 450);
  };

  // ---------- 部署 ----------
  const planes = view?.my_planes ?? [];
  const deploying = view?.phase === "deploying";
  /** 联机：已封存（或封存提交中）——此时不能再落机 / 撤销 / 清空，等待对手与掷骰。 */
  const sealedWait = isOnline && deploying && (!!view?.sealed || sealPending);

  const ownOccupied = useMemo(() => {
    const set = new Set<number>();
    for (const pl of planes) {
      for (const c of cellsAt(shapes, pl.placement.dir, pl.placement.nose)) {
        if (inBoard(c.pos)) set.add(idx(c.pos));
      }
    }
    return set;
  }, [planes, shapes]);

  const previewNose = dragNose ?? (deploying && !sealedWait && planes.length < 3 ? hover : null);
  const previewDir = dragNose ? (dragDir ?? dir) : dir;
  const preview = useMemo(() => {
    if (!deploying || sealedWait || !previewNose || planes.length >= 3) return null;
    const raw = cellsAt(shapes, previewDir, previewNose);
    if (raw.length === 0) return null;
    let ok = true;
    for (const c of raw) {
      if (!inBoard(c.pos) || ownOccupied.has(idx(c.pos))) {
        ok = false;
        break;
      }
    }
    // 拖拽中按“拖过几格”逐层描出（1 格 → 机头 + 第 1 排，3 格到机尾 → 10 格全亮）；
    // 只是点击 / 悬停不拖时一次描全。
    const drawing = dragNose !== null && dragDir !== null && hover !== null;
    const reach = drawing && hover ? Math.abs(hover.r - dragNose.r) + Math.abs(hover.c - dragNose.c) : 3;
    const cells = raw.map((c) => {
      const order = strokeOrder(previewDir, c.pos.r - previewNose.r, c.pos.c - previewNose.c);
      return { ...c, order, shown: order <= reach };
    });
    return { cells, ok, drawing };
  }, [deploying, sealedWait, previewNose, previewDir, planes.length, shapes, ownOccupied, dragNose, dragDir, hover]);

  const rotateDir = () => {
    setDir((d) => NEXT_DIR[d]);
  };

  const undoLast = async () => {
    if (!view || busy || view.phase !== "deploying" || sealedWait) return;
    const token = tokenRef.current;
    setBusy(true);
    setErr("");
    setClearArmed(false);
    try {
      const v = isOnline ? await roomUndo() : await gameUndo();
      if (tokenRef.current === token) setView(v);
    } catch (e) {
      if (tokenRef.current === token) setErr(errText(e));
    } finally {
      if (tokenRef.current === token) setBusy(false);
    }
  };

  const onClearClick = async () => {
    if (!view || busy || view.phase !== "deploying" || sealedWait) return;
    if (!clearArmed) {
      setClearArmed(true);
      if (clearTimer.current !== null) window.clearTimeout(clearTimer.current);
      clearTimer.current = window.setTimeout(() => setClearArmed(false), 3500);
      return;
    }
    setClearArmed(false);
    const token = tokenRef.current;
    setBusy(true);
    setErr("");
    try {
      const v = isOnline ? await roomClear() : await gameClear();
      if (tokenRef.current === token) setView(v);
    } catch (e) {
      if (tokenRef.current === token) setErr(errText(e));
    } finally {
      if (tokenRef.current === token) setBusy(false);
    }
  };

  const sealHarbor = async () => {
    if (!view || busy || view.phase !== "deploying" || sealedWait) return;
    const token = tokenRef.current;
    setBusy(true);
    setErr("");
    if (isOnline) {
      setSealPending(true);
      try {
        await roomSeal();
        if (tokenRef.current !== token) return;
        setDragNose(null);
        setHover(null);
        // 立刻拉一次视野：房主端能马上看到 sealed；加入者端等房主回执（下一次轮询）
        const p = await roomPoll();
        if (tokenRef.current !== token) return;
        roomRef.current = p;
        setRoom(p);
        setView((prev) => (prev && JSON.stringify(prev) === JSON.stringify(p.view) ? prev : p.view));
        for (const ev of p.events) dispatchRef.current(ev);
        if (p.view.phase === "deploying") {
          pushLog([
            {
              left: "",
              right: p.view.enemy_sealed
                ? "机库已封存；双方均已封存，等待掷骰定先手。"
                : "机库已封存；等待对手封存机库…",
              tone: "sys",
            },
          ]);
        }
      } catch (e) {
        if (tokenRef.current === token) {
          setSealPending(false);
          setErr(errText(e));
        }
      } finally {
        if (tokenRef.current === token) setBusy(false);
      }
      return;
    }
    try {
      const v = await gameSeal();
      if (tokenRef.current !== token) return;
      setView(v);
      setDragNose(null);
      setHover(null);
      pushLog([{ left: "", right: "机库已封存；机器人也已布阵完毕。", tone: "sys" }]);
    } catch (e) {
      if (tokenRef.current === token) setErr(errText(e));
    } finally {
      if (tokenRef.current === token) setBusy(false);
    }
  };

  const onDeployDown = (p: Pos) => {
    if (!view || view.phase !== "deploying" || busy || sealedWait || planes.length >= 3) return;
    setErr("");
    setClearArmed(false);
    setDragNose(p);
    setDragDir(dir);
    setHover(p);
  };

  const onDeployEnter = (p: Pos) => {
    if (dragNose) {
      const dr = p.r - dragNose.r;
      const dc = p.c - dragNose.c;
      if (dr !== 0 || dc !== 0) {
        const nd: Dir = Math.abs(dr) >= Math.abs(dc) ? (dr > 0 ? "up" : "down") : dc > 0 ? "left" : "right";
        setDragDir(nd);
        setDir(nd);
      }
      setHover(p);
    } else if (deploying) {
      setHover(p);
    }
  };

  const onDeployUp = async (p: Pos) => {
    if (!dragNose || sealedWait) return;
    const nose = dragNose;
    const d = dragDir ?? dir;
    setDragNose(null);
    setDragDir(null);
    setHover(p);
    const cells = cellsAt(shapes, d, nose);
    if (cells.length !== 10) return;
    for (const c of cells) {
      if (!inBoard(c.pos)) {
        setErr("超出棋盘范围：把机头换到靠内的格子，或旋转朝向");
        return;
      }
      if (ownOccupied.has(idx(c.pos))) {
        setErr("与已放置的飞机重叠");
        return;
      }
    }
    if (!view || busy) return;
    const token = tokenRef.current;
    setBusy(true);
    try {
      const v = isOnline ? await roomPlace(cells.map((c) => c.pos)) : await gamePlace(cells.map((c) => c.pos));
      if (tokenRef.current !== token) return;
      setView(v);
      setErr("");
      // 新落下的这一架：10 格逐格“盖章”弹入，约半秒后清除动画类
      const placed = v.my_planes[v.my_planes.length - 1];
      if (placed) {
        const indices = cellsAt(shapes, placed.placement.dir, placed.placement.nose)
          .filter((c) => inBoard(c.pos))
          .map((c) => idx(c.pos));
        setStamp({ cells: indices });
        if (stampTimer.current !== null) window.clearTimeout(stampTimer.current);
        stampTimer.current = window.setTimeout(() => setStamp(null), 560);
      }
    } catch (e) {
      if (tokenRef.current === token) setErr(errText(e));
    } finally {
      if (tokenRef.current === token) setBusy(false);
    }
  };

  // 拖拽中在棋盘外松手：取消本次拖拽（不落机）
  useEffect(() => {
    if (!dragNose) return;
    const cancel = () => {
      setDragNose(null);
      setDragDir(null);
    };
    window.addEventListener("pointerup", cancel);
    return () => window.removeEventListener("pointerup", cancel);
  }, [dragNose]);

  // ---------- 掷骰 ----------
  const rollDice = async () => {
    if (!view || view.phase !== "rolling" || rolling) return;
    const token = tokenRef.current;
    setRolling(true);
    setErr("");
    setPending(null);
    const timer = window.setInterval(() => {
      setDice({ a: 1 + Math.floor(Math.random() * 6), b: 1 + Math.floor(Math.random() * 6) });
    }, 70);
    try {
      const res = await gameRoll();
      await sleep(720);
      window.clearInterval(timer);
      if (tokenRef.current !== token) return;
      setDice({ a: res.a, b: res.b });
      setRolling(false);
      if (res.first === null) {
        pushLog([{ left: "", right: `掷骰 ${res.a} : ${res.b}，平手重掷。`, tone: "sys" }]);
      } else {
        setPending({ a: res.a, b: res.b, first: res.first, view: res.view });
      }
    } catch (e) {
      window.clearInterval(timer);
      if (tokenRef.current === token) {
        setRolling(false);
        setDice(null);
        setErr(errText(e));
      }
    }
  };

  const startBattle = () => {
    if (!pending) return;
    const p = pending;
    setPending(null);
    pushLog([
      {
        left: "",
        right: `掷骰 ${p.a} : ${p.b}，${p.first === HUMAN ? "你先手" : "机器人先手"}。`,
        tone: "sys",
      },
    ]);
    setView(p.view);
    showBanner(p.first === HUMAN ? "你先手" : "机器人先手", p.first === HUMAN ? "you" : "opp", 2200);
  };

  // ---------- 开炮 ----------
  /** 棋盘某一格中心在 `.gs` 1280×720 坐标系中的位置（按视口实际布局测量，随缩放自适应）。 */
  const cellPoint = (side: "own" | "enemy", p: Pos): Pt | null => {
    const gs = gsRef.current;
    const board = side === "own" ? ownBoardRef.current : enemyBoardRef.current;
    if (!gs || !board) return null;
    const el = board.querySelector(`.cell[data-r="${p.r}"][data-c="${p.c}"]`);
    if (!el) return null;
    const gr = gs.getBoundingClientRect();
    const cr = el.getBoundingClientRect();
    const s = gr.width / 1280 || 1;
    return { x: (cr.left + cr.width / 2 - gr.left) / s, y: (cr.top + cr.height / 2 - gr.top) / s };
  };

  /** 开炮一方棋盘底部的出膛点。 */
  const boardAnchor = (side: "own" | "enemy"): Pt | null => {
    const gs = gsRef.current;
    const board = side === "own" ? ownBoardRef.current : enemyBoardRef.current;
    if (!gs || !board) return null;
    const gr = gs.getBoundingClientRect();
    const br = board.getBoundingClientRect();
    const s = gr.width / 1280 || 1;
    return { x: (br.left + br.width / 2 - gr.left) / s, y: (br.bottom - 12 - gr.top) / s };
  };

  /** 命中那一刻把新视野亮出来：印记、战报、积分、闪格，大招再震屏。 */
  const applyShotReveal = (
    side: "own" | "enemy",
    actor: "you" | "opp",
    nextView: View,
    report: ShotReport,
    weapon: Weapon,
    withShake = true,
  ) => {
    setView(nextView);
    bumpStats(actor, report);
    pushLog(reportEntries(report, actor, isOnline ? "对手" : "机器人"));
    flashCells(side, report, weapon);
    if (weapon === "cannon" && withShake) triggerShake(side);
  };

  const fireAt = async (target: Pos, weapon: Weapon) => {
    if (!view || busy || view.phase !== "playing" || view.turn !== HUMAN) return;
    if (weapon === "ammo") {
      if (view.enemy_resolved[idx(target)]) {
        setErr("这一格已经开过炮了");
        return;
      }
    } else {
      if (view.my_score < view.cannon_cost) {
        setErr(`积分不足：${view.my_score}/${view.cannon_cost}`);
        return;
      }
      if (square3x3(target).every((p) => view.enemy_resolved[idx(p)])) {
        setErr("这一片已经没有可攻击的格子");
        return;
      }
    }
    const token = tokenRef.current;
    if (isOnline) {
      animatingRef.current = true;
      setBusy(true);
      setErr("");
      try {
        const p = await roomFire(target, ammo === "cannon" ? "cannon" : ammo);
        if (tokenRef.current !== token) return;
        roomRef.current = p;
        setRoom(p);
        for (const ev of p.events) dispatchRef.current(ev);
        // 房主端：Shot 事件随本次返回值立刻到达并播动画；
        // 加入者端：要等房主回包（下一次轮询带回 Shot / FireErr），期间保持 busy。
        if (p.host && !p.events.some((ev) => ev.kind === "shot")) {
          animatingRef.current = false;
          setBusy(false);
        }
      } catch (e) {
        if (tokenRef.current === token) {
          animatingRef.current = false;
          setBusy(false);
          setErr(errText(e));
        }
      }
      return;
    }
    setBusy(true);
    setErr("");
    try {
      const res = await gameFire(target, weapon);
      if (tokenRef.current !== token) return;
      const cells = res.report.cells.map((c) => c.cell);
      setFlight({ key: ++flightKeyRef.current, side: "enemy", target, weapon, cells });

      const fx = fxRef.current;
      const from = boardAnchor("own");
      const to = cellPoint("enemy", target);
      let shot: ShotFxHandle | null = null;
      if (fx && from && to) {
        const impactPoints =
          weapon === "cannon"
            ? cells.map((p) => cellPoint("enemy", p)).filter((p): p is Pt => p !== null)
            : [];
        shot = fx.playShot({
          from,
          to,
          weapon,
          ammo: ammo === "cannon" ? "paper" : ammo,
          impactPoints,
        });
      }

      if (shot) {
        await shot.impact;
        if (tokenRef.current !== token) {
          shot.cancel();
          return;
        }
        if (res.report.winner !== null) {
          // 制胜一发：先让 3×3 连爆播完，再弹结算卡片
          if (weapon === "cannon") triggerShake("enemy");
          await shot.done;
          if (tokenRef.current !== token) return;
          applyShotReveal("enemy", "you", res.view, res.report, weapon, false);
          setFlight(null);
        } else {
          applyShotReveal("enemy", "you", res.view, res.report, weapon);
          await shot.done;
          if (tokenRef.current !== token) return;
          setFlight(null);
        }
      } else {
        // 无 WebGL 特效层时的退化路径：和旧版一样的计时
        await sleep(weapon === "cannon" ? 1000 : 340);
        if (tokenRef.current !== token) return;
        setFlight(null);
        applyShotReveal("enemy", "you", res.view, res.report, weapon);
      }
    } catch (e) {
      if (tokenRef.current === token) setErr(errText(e));
    } finally {
      if (tokenRef.current === token) setBusy(false);
    }
  };

  // 机器人回合：拟人延迟后只根据公开视野行动（仅人机模式；联机对手回合由房间事件驱动）
  useEffect(() => {
    if (isOnline || !view || view.phase !== "playing" || view.turn !== BOT) return;
    const token = tokenRef.current;
    let cancelled = false;
    const delay = 650 + Math.random() * 750;
    const timer = window.setTimeout(() => {
      void (async () => {
        if (cancelled || tokenRef.current !== token) return;
        setBusy(true);
        try {
          const turn = await gameBotMove();
          if (cancelled || tokenRef.current !== token) return;
          const cells = turn.report.cells.map((c) => c.cell);
          setFlight({ key: ++flightKeyRef.current, side: "own", target: turn.target, weapon: turn.weapon, cells });

          const fx = fxRef.current;
          const from = boardAnchor("enemy");
          const to = cellPoint("own", turn.target);
          let shot: ShotFxHandle | null = null;
          if (fx && from && to) {
            const impactPoints =
              turn.weapon === "cannon"
                ? cells.map((p) => cellPoint("own", p)).filter((p): p is Pt => p !== null)
                : [];
            const botAmmo = turn.weapon === "cannon" ? "paper" : AMMO[Math.floor(Math.random() * AMMO.length)].id;
            shot = fx.playShot({ from, to, weapon: turn.weapon, ammo: botAmmo, impactPoints });
          }

          if (shot) {
            await shot.impact;
            if (tokenRef.current !== token) {
              shot.cancel();
              return;
            }
            if (turn.report.winner !== null) {
              if (turn.weapon === "cannon") triggerShake("own");
              await shot.done;
              if (tokenRef.current !== token) return;
              applyShotReveal("own", "opp", turn.view, turn.report, turn.weapon, false);
              setFlight(null);
            } else {
              applyShotReveal("own", "opp", turn.view, turn.report, turn.weapon);
              await shot.done;
              if (tokenRef.current !== token) return;
              setFlight(null);
            }
          } else {
            await sleep(turn.weapon === "cannon" ? 1000 : 340);
            if (tokenRef.current !== token) return;
            setFlight(null);
            applyShotReveal("own", "opp", turn.view, turn.report, turn.weapon);
          }
          // 揭示新视野后本 effect 会被清理（cancelled 变真），这里只看对局 token
          if (tokenRef.current === token) setBusy(false);
        } catch (e) {
          if (!cancelled && tokenRef.current === token) {
            setErr(errText(e));
            setBusy(false);
          }
        }
      })();
    }, delay);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [view, isOnline]);

  // ---------- 联机（M3）：事件分发、开炮动画、掷骰、聊天 ----------
  const absorbMesh = (m: MeshPoll) => {
    setMesh(m);
    if (!isOnline) return;
    const looking = tabRef.current === "chat" && !collapsedRef.current;
    for (const ev of m.events) {
      if (ev.kind === "mention") {
        setMentionToast({ id: ev.id, nick: ev.nick, text: ev.text });
      }
      if ((ev.kind === "chat" || ev.kind === "burn") && !ev.mine && !looking) {
        setUnread((u) => u + 1);
      }
    }
  };
  absorbMeshRef.current = absorbMesh;

  /** 对局被迫中断（对手离开 / 房主关房 / 房间消失）：停掉动画与输入，弹出离开卡片。 */
  const markLeft = (reason: string) => {
    if (leftHandledRef.current) return;
    leftHandledRef.current = true;
    animatingRef.current = false;
    setBusy(false);
    setDiceShow(false);
    setRolling(false);
    setLeftMsg(reason);
    pushLog([{ left: "", right: `对局中断：${reason}`, tone: "sys" }]);
  };

  /** 播放一条联机 Shot 事件（report / view 已按本机视角归一化：attacker 0 = 自己开炮）。 */
  const runOnlineShot = async (report: ShotReport, nextView: View, ammoName: string) => {
    const token = tokenRef.current;
    const mine = report.attacker === HUMAN;
    const side: "own" | "enemy" = mine ? "enemy" : "own";
    const actor: "you" | "opp" = mine ? "you" : "opp";
    const target = report.target;
    const weapon = report.weapon;
    const cells = report.cells.map((c) => c.cell);
    setFlight({ key: ++flightKeyRef.current, side, target, weapon, cells });

    const fx = fxRef.current;
    const from = boardAnchor(mine ? "own" : "enemy");
    const to = cellPoint(side, target);
    let shot: ShotFxHandle | null = null;
    if (fx && from && to) {
      const impactPoints =
        weapon === "cannon" ? cells.map((p) => cellPoint(side, p)).filter((p): p is Pt => p !== null) : [];
      const fxAmmo =
        weapon === "cannon"
          ? "paper"
          : (AMMO as readonly { id: string }[]).some((a) => a.id === ammoName)
            ? ammoName
            : "paper";
      shot = fx.playShot({ from, to, weapon, ammo: fxAmmo, impactPoints });
    }

    if (shot) {
      await shot.impact;
      if (tokenRef.current !== token) {
        shot.cancel();
        return;
      }
      if (report.winner !== null) {
        if (weapon === "cannon") triggerShake(side);
        await shot.done;
        if (tokenRef.current !== token) return;
        applyShotReveal(side, actor, nextView, report, weapon, false);
        setFlight(null);
      } else {
        applyShotReveal(side, actor, nextView, report, weapon);
        await shot.done;
        if (tokenRef.current !== token) return;
        setFlight(null);
      }
    } else {
      await sleep(weapon === "cannon" ? 1000 : 340);
      if (tokenRef.current !== token) return;
      setFlight(null);
      applyShotReveal(side, actor, nextView, report, weapon);
    }
    // 播完动画：解除锁定，并采用一次最新服务器视野（正常与事件里的 view 相同）
    if (tokenRef.current === token) {
      animatingRef.current = false;
      setBusy(false);
      const latest = roomRef.current?.view;
      if (latest) setView(latest);
    }
  };

  const enqueueShot = (report: ShotReport, nextView: View, ammoName: string) => {
    animatingRef.current = true;
    setBusy(true);
    shotChainRef.current = shotChainRef.current
      .then(() => runOnlineShot(report, nextView, ammoName))
      .catch(() => {
        if (tokenRef.current !== 0) {
          animatingRef.current = false;
          setBusy(false);
        }
      });
  };

  /** 联机掷骰：收到 Dice 事件后先把骰子摆上桌（骰面未定），等玩家点「掷骰」再翻滚定格。
   *  Dice.a = 房主点数，Dice.b = 加入者点数；first 已归一化到本机视角。 */
  const runOnlineDice = (a: number, b: number, first: number) => {
    const iAmHost = roomRef.current?.host ?? true;
    const myFace = iAmHost ? a : b;
    const oppFace = iAmHost ? b : a;
    setDiceRes({ a: myFace, b: oppFace, first });
    setDiceDecided(false);
    setRolling(false);
    setDiceCanRoll(true);
    setDiceShow(true);
    setDice(null);
  };

  /** 骰子摆上桌（倒计时归零）：还没人掷，双方各点一次「掷骰子」才揭晓。 */
  const armOnlineDice = () => {
    setDiceRes(null);
    setDiceDecided(false);
    setRolling(false);
    setDiceArmed(false);
    setDiceOppArmed(false);
    setDiceCanRoll(true);
    setDiceShow(true);
    setDice(null);
  };

  /** 本机点「掷骰子」：告知房主本方已掷；双方都掷完后房主揭晓点数，前端再定格先手。 */
  const rollOnlineDice = () => {
    if (!diceCanRoll || diceArmed || diceDecided) return;
    setDiceArmed(true);
    setDiceCanRoll(false);
    void (async () => {
      try {
        const p = await roomRoll();
        roomRef.current = p;
        for (const ev of p.events) dispatchRef.current(ev);
      } catch (e) {
        setErr(errText(e));
        setDiceArmed(false);
        setDiceCanRoll(true);
      }
    })();
  };

  /** 飘屏横幅：显示 1.6 秒后自动消失。 */
  const showBanner = (text: string, tone: "you" | "opp" = "you", ms = 1600) => {
    const id = ++bannerIdRef.current;
    setBanner({ id, text, tone });
    if (bannerTimer.current !== null) window.clearTimeout(bannerTimer.current);
    bannerTimer.current = window.setTimeout(() => {
      setBanner((b) => (b && b.id === id ? null : b));
    }, ms);
  };

  const dispatchRoomEvent = (ev: RoomEvent) => {
    switch (ev.kind) {
      case "client_joined":
        pushLog([{ left: "", right: `${ev.peer.nick} 加入房间 · 安全码 ${ev.peer.safety}`, tone: "sys" }]);
        break;
      case "opponent_deployed":
        pushLog([{ left: "", right: `${foeName} 已准备（机库已封存）`, tone: "sys" }]);
        if (viewRef.current?.phase === "deploying" && !viewRef.current?.sealed) {
          showBanner("对手已准备", "opp", 1400);
        }
        break;
      case "deploy_ack":
        break;
      case "deploy_error":
        setSealPending(false);
        setErr(`布阵被拒绝：${ev.reason}`);
        break;
      case "ready": {
        // 双方都就绪：同步倒计时（毫秒，主机下发）
        // 倒计时卡升起时收起任何旧飘屏（如刚出现的「对手已准备」），避免两层浮层叠在一起
        if (bannerTimer.current !== null) window.clearTimeout(bannerTimer.current);
        setBanner(null);
        setReadyT0(Date.now());
        setReadyMs(ev.ms);
        setReadyLeft(ev.ms);
        pushLog([{ left: "", right: "双方已就绪，准备倒计时开始…", tone: "sys" }]);
        break;
      }
      case "dice_wait": {
        // 掷骰阶段状态同步：谁已掷骰（房主视角 → 本机视角已在后端归一化）
        setDiceOppArmed(ev.opp);
        if (ev.mine) {
          setDiceArmed(true);
          setDiceCanRoll(false);
        }
        break;
      }
      case "dice":
        setReadyT0(null);
        if (ev.first === 2) {
          // a=0,b=0,first=2：倒计时归零、骰子摆上桌（等双方各点一次掷骰子）
          armOnlineDice();
          pushLog([{ left: "", right: "倒计时结束，骰子摆上桌：双方各点一次「掷骰子」。", tone: "sys" }]);
          break;
        }
        // 双方都掷完：揭晓点数与先手，骰子翻滚后定格
        setDiceOppArmed(false);
        setDiceArmed(false);
        setDiceCanRoll(false);
        runOnlineDice(ev.a, ev.b, ev.first);
        setRolling(true);
        {
          const timer = window.setInterval(() => {
            setDice({ a: 1 + Math.floor(Math.random() * 6), b: 1 + Math.floor(Math.random() * 6) });
          }, 70);
          window.setTimeout(() => {
            window.clearInterval(timer);
            const iAmHost = roomRef.current?.host ?? true;
            setDice({ a: iAmHost ? ev.a : ev.b, b: iAmHost ? ev.b : ev.a });
            setRolling(false);
            setDiceDecided(true);
            setDiceCanRoll(false);
          }, 900);
        }
        break;
      case "shot":
        enqueueShot(ev.report, ev.view, ev.ammo);
        break;
      case "fire_err":
        animatingRef.current = false;
        setBusy(false);
        setErr(ev.reason);
        break;
      case "left": {
        const r = roomRef.current;
        if (r?.host && r.view.phase === "deploying") {
          // 房主还在布阵阶段：房间自动重新开放并保留房主布局，不弹离开卡
          setErr(`对手已离开（${ev.reason}），房间重新开放，你的布阵已保留`);
          pushLog([{ left: "", right: `对手已离开（${ev.reason}）；房间重新开放，等待新对手加入。`, tone: "sys" }]);
        } else {
          markLeft(ev.reason);
        }
        break;
      }
    }
  };
  dispatchRef.current = dispatchRoomEvent;

  const sendFromDock = async (kind: "text" | "emote", raw: string, burn: boolean): Promise<boolean> => {
    const text = raw.trim();
    if (!isOnline || !text) return false;
    try {
      const m = burn ? await meshSendBurn(kind, text, burnSecs, TTL_UNREAD) : await meshSendChat(kind, text);
      absorbMeshRef.current(m);
      return true;
    } catch (e) {
      setErr(errText(e));
      return false;
    }
  };

  const openChatTab = () => {
    setTab("chat");
    setTabsCollapsed(false);
    setUnread(0);
  };

  /** 离开房间：回茶水间（onExit）或停掉大厅回主页（onExitHome）。 */
  const leaveRoom = async (toHome: boolean) => {
    try {
      await roomLeave();
    } catch {
      /* 房间可能已关闭 */
    }
    if (toHome) {
      try {
        await meshStop();
      } catch {
        /* 大厅可能未启动 */
      }
      (onExitHome ?? onExit)();
    } else {
      onExit();
    }
  };

  const onDiceBtn = () => {
    if (isOnline) {
      if (diceDecided) return;
      rollOnlineDice();
      return;
    }
    if (pending) startBattle();
    else void rollDice();
  };

  // 键盘：CapsLock 遮挡己方飞机（只影响本机画面）；R 旋转；Z/Backspace 撤销；方向键选格；Enter 发射
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      const typing = !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA");
      if (e.key === "CapsLock") {
        if (e.repeat || typing) return;
        if (view && view.phase !== "finished") setHideOwn((v) => !v);
        return;
      }
      if (typing || !view) return;
      if (view.phase === "deploying") {
        if (e.key === "r" || e.key === "R") {
          e.preventDefault();
          rotateDir();
        } else if ((e.key === "z" || e.key === "Z" || e.key === "Backspace") && !busy) {
          e.preventDefault();
          void undoLast();
        }
        return;
      }
      if (view.phase === "playing" && view.turn === HUMAN && !busy) {
        if (e.key === "Enter") {
          e.preventDefault();
          if (selected) void fireAt(selected, ammo === "cannon" ? "cannon" : "ammo");
          return;
        }
        const moves: Record<string, [number, number]> = {
          ArrowUp: [-1, 0],
          ArrowDown: [1, 0],
          ArrowLeft: [0, -1],
          ArrowRight: [0, 1],
        };
        const mv = moves[e.key];
        if (mv) {
          e.preventDefault();
          setSelected((cur) => {
            const base = cur ?? { r: 4, c: 4 };
            return {
              r: Math.min(9, Math.max(0, base.r + mv[0])),
              c: Math.min(9, Math.max(0, base.c + mv[1])),
            };
          });
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // ---------- 棋盘格视图 ----------
  const myTurn = view?.phase === "playing" && view.turn === HUMAN;

  const ownCells: CellView[] = useMemo(() => {
    const arr: CellView[] = Array.from({ length: 100 }, () => ({}));
    if (!view) return arr;
    // CapsLock 隐藏：只隐去己方飞机本体，**对方命中的印记 / 来袭 / 闪格照常显示**
    // （否则棋盘全空，看不到被打哪儿 / 被打中几发）。截图时会临时恢复完整棋盘。
    if (!hideOwn) {
      view.my_planes.forEach((pl, i) => {
        const isNewest = stamp !== null && i === view.my_planes.length - 1;
        for (const c of cellsAt(shapes, pl.placement.dir, pl.placement.nose)) {
          if (!inBoard(c.pos)) continue;
          const cellIdx = idx(c.pos);
          const stamped = isNewest && stamp !== null && stamp.cells.includes(cellIdx);
          arr[cellIdx] = {
            ...arr[cellIdx],
            part: c.part,
            planeNo: c.part === "nose" ? i + 1 : null,
            wreck: pl.destroyed,
            ...(stamped
              ? {
                  stamp: true,
                  stampOrder: strokeOrder(
                    pl.placement.dir,
                    c.pos.r - pl.placement.nose.r,
                    c.pos.c - pl.placement.nose.c,
                  ),
                }
              : {}),
          };
        }
      });
    }
    view.my_marks.forEach((m, i) => {
      if (m !== "unknown") arr[i] = { ...arr[i], mark: m };
    });
    if (deploying && preview) {
      for (const c of preview.cells) {
        if (!c.shown || !inBoard(c.pos)) continue;
        arr[idx(c.pos)] = {
          ...arr[idx(c.pos)],
          preview: preview.ok ? "ok" : "bad",
          previewPart: c.part,
          previewOrder: c.order,
        };
      }
    }
    if (flight && flight.side === "own") {
      for (const p of flight.cells) {
        if (inBoard(p)) arr[idx(p)] = { ...arr[idx(p)], incoming: true };
      }
    }
    if (flash && flash.side === "own") {
      for (const p of flash.cells) {
        if (inBoard(p)) arr[idx(p)] = { ...arr[idx(p)], flash: flash.kind };
      }
    }
    return arr;
  }, [view, shapes, hideOwn, deploying, preview, flight, flash, stamp]);

  const enemyCells: CellView[] = useMemo(() => {
    const arr: CellView[] = Array.from({ length: 100 }, () => ({}));
    if (!view) return arr;
    const wreck = new Set<number>();
    for (const pl of view.enemy_revealed) {
      for (const c of cellsAt(shapes, pl.dir, pl.nose)) {
        if (inBoard(c.pos)) wreck.add(idx(c.pos));
      }
    }
    view.enemy_marks.forEach((m, i) => {
      const cell: CellView = {};
      if (m !== "unknown") cell.mark = m;
      if (wreck.has(i)) cell.wreck = true;
      arr[i] = cell;
    });
    const aim = myTurn ? (hoverEnemy ?? selected) : selected;
    if (myTurn && aim) {
      if (ammo === "cannon" && view.my_score >= view.cannon_cost) {
        for (const p of square3x3(aim)) {
          if (!view.enemy_resolved[idx(p)]) {
            arr[idx(p)] = { ...arr[idx(p)], cannonArea: true };
          }
        }
      }
      if (!view.enemy_resolved[idx(aim)]) {
        arr[idx(aim)] = { ...arr[idx(aim)], selected: true };
      }
    } else if (selected && !view.enemy_resolved[idx(selected)]) {
      arr[idx(selected)] = { ...arr[idx(selected)], selected: true };
    }
    if (flight && flight.side === "enemy") {
      for (const p of flight.cells) {
        if (inBoard(p)) arr[idx(p)] = { ...arr[idx(p)], incoming: true };
      }
    }
    if (flash && flash.side === "enemy") {
      for (const p of flash.cells) {
        if (inBoard(p)) arr[idx(p)] = { ...arr[idx(p)], flash: flash.kind };
      }
    }
    return arr;
  }, [view, shapes, myTurn, hoverEnemy, selected, ammo, flight, flash]);

  // ---------- 动作 ----------
  const onEnemyDown = (p: Pos) => {
    if (!view || view.phase !== "playing" || view.turn !== HUMAN || busy) return;
    setErr("");
    setSelected(p);
  };

  // ---------- 派生显示 ----------
  const myScore = view?.my_score ?? 0;
  const enemyScore = view?.enemy_score ?? 0;
  const cap = view?.score_cap ?? 99;
  const cannonCost = view?.cannon_cost ?? 90;
  const canCannon = myScore >= cannonCost;
  const weapon: Weapon = ammo === "cannon" ? "cannon" : "ammo";
  const selectedLabel = selected ? posLabel(selected) : "";
  const shownTarget = selected ?? (ammo === "cannon" ? hoverEnemy : null);
  const canFire =
    myTurn &&
    !busy &&
    selected !== null &&
    view !== null &&
    (weapon === "ammo"
      ? !view.enemy_resolved[idx(selected)]
      : canCannon && square3x3(selected).some((p) => !view.enemy_resolved[idx(p)]));
  const ammoName = ammo === "cannon" ? "大炮" : (AMMO.find((a) => a.id === ammo)?.name ?? "纸团");

  const ownDown = view ? view.my_planes.filter((p) => p.destroyed).length : 0;
  const enemyDown = view ? view.enemy_revealed.length : 0;
  const ownPips: PipStatus[] = (view?.my_planes ?? []).map((pl) =>
    pl.destroyed ? "down" : pl.hp >= 3 ? "full" : pl.hp === 2 ? "light" : "heavy",
  );
  const enemyPips: PipStatus[] = [0, 1, 2].map((i) => (i < enemyDown ? "down" : "full"));

  const roundNo = !view
    ? 1
    : view.first === BOT
      ? Math.floor((view.actions + 2) / 2)
      : Math.floor(view.actions / 2) + 1;

  const roundLabel = !view
    ? ""
    : view.phase === "deploying"
      ? "布阵 · 01 / 02"
      : view.phase === "ready"
        ? "准备 · 倒计时"
        : view.phase === "rolling"
        ? "掷骰 · 定先手"
        : view.phase === "playing"
          ? `第 ${roundNo} 回合`
          : "对局结束";

  const nowLabel = !view
    ? ""
    : view.phase === "deploying"
      ? sealedWait
        ? view.enemy_sealed
          ? "等待掷骰"
          : "已封存"
        : view.enemy_sealed
          ? "对手已准备 ✓"
          : planes.length >= 3
            ? "可以封存"
            : "绘制中"
      : view.phase === "ready"
        ? readyT0 !== null
          ? `准备 ${Math.ceil(readyLeft / 1000)}`
          : "准备就绪"
        : view.phase === "rolling"
        ? pending
          ? pending.first === HUMAN
            ? "你先手"
            : "机器人先手"
          : "掷骰定先手"
        : view.phase === "playing"
          ? myTurn
            ? "你的回合"
            : "对手回合"
          : view.winner === HUMAN
            ? "你赢了"
            : "你输了";

  const targetHint = !view
    ? ""
    : view.phase === "deploying"
      ? view.enemy_sealed && !view.sealed
        ? "对手已准备，等你封存机库"
        : view.sealed && view.enemy_sealed
          ? "双方已就绪，准备开始！"
          : ""
      : view.phase === "finished"
      ? "对局结束"
      : view.phase === "ready"
        ? "双方已就绪，稍后掷骰定先手"
        : view.phase === "rolling"
        ? "等待掷骰定先手"
        : myTurn
        ? busy
          ? "炮弹飞行中…"
          : ammo === "cannon"
            ? "人间大炮 3×3 · 点中心格"
            : "点棋盘选格 · Enter 发射"
        : busy
          ? "炮弹飞行中…"
          : isOnline
            ? "等待对手开炮…"
            : "等待机器人开炮…";

  /** 联机时在回合标签后附上安全码（两端一致才对上人）；对手未加入时显示房号。 */
  const roundText =
    isOnline && room && view && view.phase !== "deploying"
      ? `${roundLabel} · ${oppInfo ? oppInfo.safety : `房号 ${room.code}`}`
      : roundLabel;

  const sketchCount = preview ? preview.cells.filter((c) => c.shown && inBoard(c.pos)).length : 0;
  const progressText = preview ? `${sketchCount} / 10 格` : `${planes.length} / 3 架`;
  const pctWidth = `${Math.min(100, (myScore / Math.max(1, cannonCost)) * 100)}%`;
  const won = view?.winner === HUMAN;
  const fitStyle = { transform: `translate(-50%, -50%) scale(${scale})` } as CSSProperties;

  /** 保存当前战局截图到系统「图片\工位空袭」目录（含结算弹窗画面）。 */
  const onSaveShot = async () => {
    if (shotBusyRef.current) return;
    if (!inTauri()) {
      setShotMsg({ text: "截图需要在 Windows 桌面端运行", bad: true });
      return;
    }
    shotBusyRef.current = true;
    setShotMsg(null);
    // 先隐藏结算弹窗并等两帧渲染（+120ms 让 WebView 完成重绘），再抓纯战局画面；
    // 若当前处于 CapsLock 隐藏（只留坐标纸），截图时临时恢复完整棋盘，截完还原。
    const wasHiding = hideOwn;
    setShotHidden(true);
    if (wasHiding) setHideOwn(false);
    await new Promise<void>((resolve) => {
      let done = false;
      const finish = () => {
        if (done) return;
        done = true;
        resolve();
      };
      requestAnimationFrame(() => requestAnimationFrame(() => window.setTimeout(finish, 120)));
      window.setTimeout(finish, 500); // 兜底：窗口被遮挡时 rAF 可能不触发
    });
    const d = new Date();
    const pad = (n: number) => String(n).padStart(2, "0");
    const stamp = `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}-${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
    try {
      const path = await invoke<string>("save_battle_shot", { stamp });
      setShotMsg({ text: `已保存战局截图（已隐藏结算弹窗）：${path}`, bad: false });
    } catch (e) {
      setShotMsg({ text: `截图失败：${typeof e === "string" ? e : e instanceof Error ? e.message : String(e)}`, bad: true });
    } finally {
      setShotHidden(false);
      if (wasHiding) setHideOwn(true);
      shotBusyRef.current = false;
    }
  };

  // 掷骰卡片文案（联机由 Dice 事件驱动；人机由按钮与 pending 驱动）
  const decided = isOnline ? diceDecided && diceRes !== null : pending !== null;
  const firstIsMe = isOnline ? diceRes?.first === HUMAN : pending?.first === HUMAN;
  const tie = !isOnline && !rolling && !decided && dice !== null;
  const diceMain = rolling
    ? "骰子翻滚中…"
    : decided
      ? firstIsMe
        ? "你先手！"
        : isOnline
          ? "对手先手！"
          : "机器人先手！"
      : isOnline
        ? diceCanRoll
          ? diceArmed
            ? "已掷，等对方…"
            : "轮到你掷骰"
          : diceDecided
            ? "等待揭晓"
            : "等待双方掷骰"
        : tie
          ? "平手！"
          : "等待掷骰";
  const diceSub = rolling
    ? isOnline
      ? "加密掷骰结果送达后同时定格"
      : "骰子翻滚约 0.7 秒后同时定格"
    : decided
      ? firstIsMe
        ? "第 1 回合由你先开炮"
        : isOnline
          ? "对手先开炮，你后手"
          : "机器人先开炮，你后手"
      : tie
        ? "双方点数相同，再掷一次"
        : isOnline
          ? "双方各点一次「掷骰子」，都掷完才同时翻牌 · 平手自动重掷"
          : "点击下方按钮，双方各掷 1 枚 D6";
  const diceBtn = rolling
    ? "翻滚中…"
    : isOnline
      ? diceCanRoll
        ? diceArmed
          ? "已掷骰 · 等对方 ▶"
          : "掷骰子 ▶"
        : diceDecided
          ? "即将开战…"
          : "等待掷骰…"
      : decided
        ? "开始对战 ▶"
        : tie
          ? "再掷一次 ▶"
          : "掷骰子 ▶";

  if (!view) {
    return (
      <div className="gs-root">
        <div className="gs" style={fitStyle}>
          <div className="gs-blank">{err ? `无法开始对局：${err}` : "正在准备对局…"}</div>
        </div>
      </div>
    );
  }

  return (
    <div className="gs-root">
      <div className={"gs" + (battleArmed ? " armed" : "") + (view.phase === "playing" ? (myTurn ? " my-turn" : " opp-turn") : "")} style={fitStyle} ref={gsRef}>
        {/* ===== 顶部 HUD ===== */}
        <header className="hud">
          <div className="hud-player">
            <div
              className="avatar"
              aria-label="你的头像"
              dangerouslySetInnerHTML={{ __html: avatarSvg(profile.avatar, 5) }}
            />
            <div className="hp-info">
              <div className="hp-name">
                {profile.nick} <span className="you-tag">你</span>
              </div>
              {view.phase === "deploying" ? (
                <div className="hp-sub">部署阶段 · 3 架</div>
              ) : (
                <div className="hp-pips">
                  {ownPips.map((st, i) => (
                    <span
                      key={i}
                      className={"pip" + (st === "down" ? " down" : "")}
                      title={st === "down" ? "已击毁" : st === "heavy" ? "重伤" : st === "light" ? "轻伤" : "完好"}
                      dangerouslySetInnerHTML={{ __html: monoSvg("plane", PIP_COLOR[st], 2) }}
                    />
                  ))}
                  <span className="pip-note">
                    {ownPips.length - ownDown} / {ownPips.length || 3}
                  </span>
                </div>
              )}
            </div>
          </div>

          <div className={"hud-center" + (isOnline ? "" : " bot")}>
            <div className="turn-round">{roundText}</div>
            <div className="turn-now">{nowLabel}</div>
          </div>

          {view.phase === "deploying" ? (
            <div className="hud-player right">
              <div className="hp-info align-r">
                <div className="hp-name">
                  {isOnline ? (oppInfo ? `对手 ${oppInfo.nick}` : "等待对手") : "敌方机库"}
                </div>
                <div className="hp-sub">
                  {isOnline
                    ? oppInfo
                      ? `安全码 ${oppInfo.safety}${view.enemy_sealed ? " · 对手已准备 ✓" : ""}`
                      : `房号 ${room?.code ?? "------"} · 等对方加入`
                    : "已加密封存 · 等待开战"}
                </div>
              </div>
              {isOnline && oppInfo ? (
                <div
                  className="avatar"
                  aria-label="对手头像"
                  dangerouslySetInnerHTML={{ __html: avatarSvg(safeAvatar(oppInfo.avatar), 5) }}
                />
              ) : (
                <div
                  className="avatar lock-avatar"
                  aria-label="敌方机库已封存"
                  dangerouslySetInnerHTML={{ __html: monoSvg("lock", "#7b9a8d", 3) }}
                />
              )}
              <button
                type="button"
                className={"lb-help hud-help" + (helpOpen ? " on" : "")}
                title="使用帮助：规则、操作与隐私"
                aria-label="使用帮助"
                onClick={() => setHelpOpen((v) => !v)}
              >
                ?
              </button>
              <button className="hud-exit" type="button" onClick={() => void (isOnline ? leaveRoom(false) : onExit())}>
                {isOnline ? "离开房间" : "返回主页"}
              </button>
            </div>
          ) : (
            <div className="hud-player right">
              <div className="hp-info align-r">
                <div className="hp-name">
                  {isOnline ? (
                    <>
                      <span className="foe-tag">对手</span> {oppInfo?.nick ?? "已离开"}
                    </>
                  ) : (
                    <>
                      <span className="foe-tag">{BOT_LABEL[botKind]}</span> 机器人
                    </>
                  )}
                </div>
                <div className="hp-pips">
                  {enemyPips.map((st, i) => (
                    <span
                      key={i}
                      className={"pip" + (st === "down" ? " down" : "")}
                      title={st === "down" ? "已击毁" : "未击毁"}
                      dangerouslySetInnerHTML={{ __html: monoSvg("plane", PIP_COLOR[st], 2) }}
                    />
                  ))}
                  <span className="pip-note">{3 - enemyDown} / 3</span>
                </div>
              </div>
              <div
                className="avatar"
                aria-label={isOnline ? "对手头像" : "机器人头像"}
                dangerouslySetInnerHTML={{ __html: avatarSvg(foeAvatar, 5) }}
              />
              {isOnline ? (
                <button
                  className="hud-chat"
                  type="button"
                  title="打开右侧茶水间：边打边聊，不占回合"
                  onClick={openChatTab}
                >
                  <span
                    className="hud-chat-ico"
                    dangerouslySetInnerHTML={{ __html: monoSvg("chat", "#1a2430", 2) }}
                  />
                  茶水间 {unread > 0 ? <b>{unread > 99 ? "99+" : unread}</b> : null}
                </button>
              ) : (
                <button className="hud-chat" type="button" disabled title="人机模式不连茶水间；联机对局里可边打边聊">
                  <span
                    className="hud-chat-ico"
                    dangerouslySetInnerHTML={{ __html: monoSvg("chat", "#1a2430", 2) }}
                  />
                  茶水间 <b>M3</b>
                </button>
              )}
              <button
                type="button"
                className={"lb-help hud-help" + (helpOpen ? " on" : "")}
                title="使用帮助：规则、操作与隐私"
                aria-label="使用帮助"
                onClick={() => setHelpOpen((v) => !v)}
              >
                ?
              </button>
              <button className="hud-exit" type="button" onClick={() => void (isOnline ? leaveRoom(false) : onExit())}>
                {isOnline ? "离开房间" : "返回主页"}
              </button>
            </div>
          )}
        </header>

        {/* ===== 舞台：墙饰 + 内容 ===== */}
        <div className={"stage" + (deploying ? " deploy-stage" : "")}>
          <div className="wall-strip">
            <div className="ws-window" aria-hidden="true" dangerouslySetInnerHTML={{ __html: windowSvg() }} />
            <div className="sticky s1" aria-hidden="true">日报?</div>
            <div className="sticky s2" aria-hidden="true">工单?</div>
            <div className="sticky s3" aria-hidden="true">摸鱼</div>
            <div className="ws-clock" dangerouslySetInnerHTML={{ __html: clockSvg() }} />
            <div className="ws-time"><b>{clockText}</b></div>
            <div className={"ws-score me" + (view?.phase === "finished" ? " done" : "")}>
              <span className="ws-side">我方战功</span>
              <b>{myScore}</b>
              <i>/ {cap}</i>
            </div>
            <div className="ws-score foe">
              <span className="ws-side">{isOnline ? "对方战功" : "机器人战功"}</span>
              <b>{enemyScore}</b>
              <i>/ {cap}</i>
            </div>
          </div>

          {deploying ? (
            <>
              <div className="deploy-left">
                <div className="board-card">
                  <div className="bc-head">
                    <div className="bc-title">
                      己方机库 <span className="bc-en">DEPLOY</span>
                    </div>
                    <div className="bc-tag draw">绘制 {planes.length} / 3</div>
                  </div>
                  <div className="board-frame">
                    <Board
                      cells={ownCells}
                      cellPx={40}
                      interactive={!sealedWait}
                      boardRef={ownBoardRef}
                      onDown={onDeployDown}
                      onEnter={onDeployEnter}
                      onUp={(p) => void onDeployUp(p)}
                      onLeave={() => {
                        if (!dragNose) setHover(null);
                      }}
                    />
                  </div>
                  <div className="bc-foot">
                    <button className="caps-btn" type="button" onClick={() => setHideOwn((v) => !v)}>
                      <span className="keycap">CapsLock</span> {hideOwn ? "显示己方飞机" : "隐去己方飞机"}
                    </button>
                    <span className="foot-r">松手自动吸附</span>
                  </div>
                </div>
              </div>

              {sealedWait ? (
                <section className="draw-panel panel paper sealed-wait">
                  <div className="dp-head">
                    <div>
                      <div className="dp-title">{view.sealed ? "机库已封存" : "正在封存机库…"}</div>
                      <div className="dp-sub">三架士字机已加密封存 · 双方都封存后同步倒计时，再掷骰定先手</div>
                    </div>
                    <div className="dp-progress">3 / 3 架</div>
                  </div>
                  <div className="sw-body">
                    <div className="dp-slots">
                      {[1, 2, 3].map((n) => (
                        <div key={n} className="slot done">
                          <b>{n}号机</b>
                          <span>已封存</span>
                          <i />
                        </div>
                      ))}
                    </div>
                    <div className="sw-steps">
                      <div className={"sw-step" + (view.sealed ? " ok" : "")}>
                        <b>① 你</b>
                        <span>{view.sealed ? "已封存 ✓" : "封存中…"}</span>
                      </div>
                      <div className={"sw-step" + (view.enemy_sealed ? " ok" : "")}>
                        <b>② 对手{oppInfo ? ` ${oppInfo.nick}` : ""}</b>
                        <span>
                          {view.enemy_sealed
                            ? "已准备 ✓"
                            : oppInfo
                              ? "布阵中…"
                              : `等待加入（房号 ${room?.code ?? "------"}）`}
                        </span>
                      </div>
                      <div className={"sw-step" + (view.sealed && view.enemy_sealed ? " go" : "")}>
                        <b>③ 准备 → 掷骰</b>
                        <span>{view.sealed && view.enemy_sealed ? "即将开始…" : "等双方封存"}</span>
                      </div>
                    </div>
                    <div className="sw-code">
                      房号 <b>{room?.code ?? "------"}</b>
                      {oppInfo ? (
                        <>
                          <span> · 与 </span>
                          <b>{oppInfo.nick}</b>
                          <span> 的安全码 </span>
                          <b>{oppInfo.safety}</b>
                          <span>（两端一致才对上人）</span>
                        </>
                      ) : (
                        <span> · 把房号和你的 IP 告诉同事，对方在“加入房间”输入房号（或点茶水间里的房间卡片加入）</span>
                      )}
                    </div>
                    <div className="sw-tip">
                      对手在开战前离开时房间会自动重新开放并保留你的封存布局；你也可以先离开房间回到茶水间。
                    </div>
                  </div>
                  <div className="dp-actions">
                    <button className="btn-ghost" type="button" onClick={() => void leaveRoom(false)}>
                      离开房间
                    </button>
                  </div>
                </section>
              ) : (
                <>
              <section className="draw-panel panel paper">
                <div className="dp-head">
                  <div>
                    <div className="dp-title">画一架“士”字纸飞机</div>
                  </div>
                  <div className="dp-progress">{progressText}</div>
                </div>

                <div className="dp-slots">
                  {[1, 2, 3].map((n) => {
                    const done = planes.length >= n;
                    const active = !done && planes.length === n - 1;
                    return (
                      <div key={n} className={"slot" + (done ? " done" : active ? " active" : "")}>
                        <b>{n}号机</b>
                        <span>{done ? "已封存" : active ? (dragNose ? "描线中…" : "待绘制") : "空位"}</span>
                        <i />
                      </div>
                    );
                  })}
                </div>

                <div className="dp-body">
                  <div className="anatomy">
                    <div className="anatomy-title">士字机 · 10 格</div>
                    <div className="ana-grid">
                      {ANATOMY_GRID.map((cell, i) =>
                        cell ? (
                          <div key={i} className={"ana-cell " + cell[0]}>
                            {cell[1]}
                          </div>
                        ) : (
                          <div key={i} className="ana-cell empty" />
                        ),
                      )}
                    </div>
                    <div className="ana-axis">
                      机头方向：{DIR_LABEL[dir]}（R 旋转）
                    </div>
                  </div>

                  <div className="dp-parts">
                    <div className="part-row">
                      <span className="part-swatch nose">机头</span>
                      <b>1 格</b>
                      <span>
                        命中即击毁 <i className="mini-mark m-X">X</i>
                      </span>
                    </div>
                    <div className="part-row">
                      <span className="part-swatch wing">机翼</span>
                      <b>4 格</b>
                      <span>
                        {view.rules === "structural" ? "轻伤 −1" : "轻伤印记"}{" "}
                        <i className="mini-mark m-ex">!</i>
                      </span>
                    </div>
                    <div className="part-row">
                      <span className="part-swatch fuselage">机身</span>
                      <b>3 格</b>
                      <span>
                        {view.rules === "structural" ? "重伤 −2" : "重伤印记"}{" "}
                        <i className="mini-mark m-O">O</i>
                      </span>
                    </div>
                    <div className="part-row">
                      <span className="part-swatch tail">尾翼</span>
                      <b>2 格</b>
                      <span>
                        {view.rules === "structural" ? "轻伤 −1" : "轻伤印记"}{" "}
                        <i className="mini-mark m-ex">!</i>
                      </span>
                    </div>
                    <div className="dp-mode">
                      {view.rules === "structural" ? "结构损伤制" : "经典制"}
                    </div>
                  </div>
                </div>

                <div className="dp-steps">
                  <div className="step">
                    <span>1</span>
                    <p>
                      <b>拖拽</b>按住机头向机尾拖，或直接点格落机。
                    </p>
                  </div>
                  <div className="step">
                    <span>2</span>
                    <p>
                      <b>识别</b>松手吸附成 10 格士字并校验越界、重叠。
                    </p>
                  </div>
                  <div className="step">
                    <span>3</span>
                    <p>
                      <b>封存</b>三架齐备后确认。
                    </p>
                  </div>
                </div>

                <div className="dp-actions">
                  <button
                    className="btn-ghost"
                    type="button"
                    disabled={planes.length === 0 || busy}
                    onClick={() => void undoLast()}
                  >
                    ↶ 撤销一步
                  </button>
                  <button
                    className={"btn-ghost" + (clearArmed ? " armed" : "")}
                    type="button"
                    disabled={planes.length === 0 || busy}
                    onClick={() => void onClearClick()}
                  >
                    {clearArmed ? "再点一次清空" : "清空重画"}
                  </button>
                  <button className="btn-ghost" type="button" disabled={busy} onClick={rotateDir} title="快捷键 R">
                    旋转 90°
                  </button>
                  <button
                    className="btn-primary"
                    type="button"
                    disabled={planes.length < 3 || busy}
                    onClick={() => void sealHarbor()}
                  >
                    {planes.length >= 3 ? "封存机库 →" : `还差 ${3 - planes.length} 架`}
                  </button>
                </div>
              </section>

              <div className="bottom-hint">
                {isOnline
                  ? "画满 3 架封存机库，双方就绪后掷骰定先手。"
                  : "画满 3 架封存机库，机器人同步布阵后掷骰。"}
              </div>
                </>
              )}
            </>
          ) : (
            <>
              <div className="boards">
                <div className="board-card">
                  <div className="bc-head">
                    <div className="bc-title">
                      己方机库 <span className="bc-en">YOUR FLEET</span>
                    </div>
                    <div className="bc-tag ok">{hideOwn ? "已遮挡" : "已封存"}</div>
                  </div>
                  <div className="board-frame">
                    <Board
                      cells={ownCells}
                      boardRef={ownBoardRef}
                      shake={shake === "own"}
                    />
                  </div>
                  <div className="bc-foot">
                    <button className="caps-btn" type="button" onClick={() => setHideOwn((v) => !v)}>
                      <span className="keycap">CapsLock</span> {hideOwn ? "显示己方飞机" : "隐去己方飞机"}
                    </button>
                    <span className="foot-r">
                      {isOnline ? "对手" : "敌方"}已开炮 {stats.botShots} 发
                    </span>
                  </div>
                </div>

                <div className="board-card enemy">
                  <div className="bc-head">
                    <div className="bc-title">
                      敌方坐标 <span className="bc-en">TARGET GRID</span>
                    </div>
                    <div className="bc-tag hit">
                      命中 {stats.yourHits} / {stats.yourShots}
                    </div>
                  </div>
                  <div className="board-frame">
                    <Board
                      cells={enemyCells}
                      interactive={myTurn && !busy}
                      onDown={onEnemyDown}
                      onEnter={(p) => {
                        if (ammo === "cannon") setHoverEnemy(p);
                      }}
                      onLeave={() => setHoverEnemy(null)}
                      boardRef={enemyBoardRef}
                      shake={shake === "enemy"}
                    />
                  </div>
                  <div className="bc-foot">
                    <span className="keycap">点击</span> 选格 <span className="keycap">Enter</span> 发射
                    <span className="foot-r">已击毁 {enemyDown} 架</span>
                  </div>
                </div>
              </div>

              <aside className="side">
                <div className="panel target-card compact">
                  <div className="tc-main">
                    <div>
                      <div className="tc-lab">当前目标 / TARGET</div>
                      <div className="tc-sub">{targetHint}</div>
                    </div>
                    <div className="tc-coord">{shownTarget ? posLabel(shownTarget) : "--"}</div>
                  </div>
                </div>

                <div className="panel paper legend-card slim">
                  <div className="legend-row">
                    <div
                      className="lg-item"
                      title={
                        view.rules === "structural"
                          ? "击毁：命中机头，或损伤累计归零"
                          : "击毁：只有命中机头"
                      }
                    >
                      <span className="mark-chip m-X">X</span>
                      <span>击毁</span>
                    </div>
                    <div
                      className="lg-item"
                      title={
                        view.rules === "structural"
                          ? "重伤：命中机身（中轴 3 格）−2 机体值"
                          : "重伤：命中机身（中轴 3 格），只留印记不扣血"
                      }
                    >
                      <span className="mark-chip m-O">O</span>
                      <span>{view.rules === "structural" ? "重伤−2" : "重伤"}</span>
                    </div>
                    <div
                      className="lg-item"
                      title={
                        view.rules === "structural"
                          ? "轻伤：命中机翼 4 格 / 尾翼 2 格 −1 机体值"
                          : "轻伤：命中机翼 4 格 / 尾翼 2 格，只留印记不扣血"
                      }
                    >
                      <span className="mark-chip m-ex">!</span>
                      <span>{view.rules === "structural" ? "轻伤−1" : "轻伤"}</span>
                    </div>
                    <div className="lg-item" title="空：未命中">
                      <span className="mark-chip m-q">?</span>
                      <span>空</span>
                    </div>
                  </div>
                </div>

                <div className={"panel paper tabs-card" + (tabsCollapsed ? " collapsed" : "")}>
                  <div className="bt-head">
                    <button
                      className={"bt-tab" + (isOnline ? (tab === "log" ? " on" : "") : " on")}
                      type="button"
                      onClick={() => {
                        if (isOnline) setTab("log");
                        setTabsCollapsed(false);
                      }}
                    >
                      战报
                    </button>
                    {isOnline ? (
                      <button className={"bt-tab" + (tab === "chat" ? " on" : "")} type="button" onClick={openChatTab}>
                        茶水间 {unread > 0 ? <b className="bt-badge">{unread > 99 ? "99+" : unread}</b> : null}
                      </button>
                    ) : (
                      <button className="bt-tab" type="button" disabled title="人机模式不连茶水间；联机对局里可边打边聊">
                        茶水间
                      </button>
                    )}
                    <button
                      className="bt-fold"
                      type="button"
                      title="收起 / 展开（只留标题栏）"
                      aria-label="收起或展开"
                      onClick={() => setTabsCollapsed((v) => !v)}
                    />
                  </div>
                  <div className={"bt-body" + (isOnline && tab === "chat" ? " chat-body" : "")} ref={logPaneRef}>
                    {isOnline && tab === "chat" ? (
                      chatTimeline.length === 0 ? (
                        <div className="bc-hint">
                          茶水间还没有消息。发一句“摸鱼”打个招呼。
                        </div>
                      ) : (
                        chatTimeline.map((tl) =>
                          tl.type === "chat" ? (
                            tl.item.kind === "room" || tl.item.kind === "system" ? null : (
                              <ChatRow
                                key={tl.item.id}
                                item={tl.item}
                                mine={!!mesh?.my_node_id && tl.item.from === mesh.my_node_id}
                                myNick={profile.nick}
                              />
                            )
                          ) : (
                            <BurnRow key={tl.stub.id} stub={tl.stub} desk={burnDesk} />
                          ),
                        )
                      )
                    ) : (
                      <>
                        {log.length === 0 ? (
                          <div className="bc-hint">还没有开炮记录。</div>
                        ) : null}
                        {log.map((e) => (
                          <div key={e.id} className={"log-line" + (e.tone === "sys" ? " sys" : "")}>
                            <span className="lt">{e.left}</span>
                            <span className={"lv " + e.tone}>{e.right}</span>
                          </div>
                        ))}
                      </>
                    )}
                  </div>
                </div>

                <div className="panel paper ammo-card">
                  <div className="ammo-head">
                    <b>弹药库</b>
                    <span className="pts">
                      人间大炮 <em>{myScore}</em>/{cannonCost}
                    </span>
                  </div>
                  <div className="ammo-row">
                    {AMMO.map((a) => (
                      <button
                        key={a.id}
                        type="button"
                        className={"ammo-chip" + (ammo === a.id ? " on" : "")}
                        disabled={!myTurn || busy}
                        onClick={() => setAmmo(a.id)}
                        title={`${a.name}（普通弹药只改外观，不改结果）`}
                      >
                        <span className="ammo-ico" dangerouslySetInnerHTML={{ __html: ammoSvg(a.id, 2) }} />
                        <span>{a.name}</span>
                      </button>
                    ))}
                    <button
                      type="button"
                      className={
                        "ammo-chip" + (ammo === "cannon" ? " on" : "") + (canCannon ? " ready" : " lock")
                      }
                      disabled={!myTurn || busy}
                      onClick={() => setAmmo("cannon")}
                      title={`人间大炮：3×3 连爆并消耗本回合（${myScore}/${cannonCost} 分${
                        canCannon ? "，已就绪" : ""
                      }）`}
                    >
                      <span className="ammo-ico" dangerouslySetInnerHTML={{ __html: ammoSvg("cannon", 2) }} />
                      <span>大炮</span>
                    </button>
                  </div>
                  <div
                    className="ammo-bar"
                    title={
                      canCannon
                        ? `人间大炮已就绪：发射扣 ${cannonCost} 分并消耗本回合`
                        : `再攒 ${cannonCost - myScore} 分点亮人间大炮（满 ${cannonCost} 分；用后扣 ${cannonCost}）`
                    }
                  >
                    <i className={canCannon ? "full" : ""} style={{ width: pctWidth }} />
                  </div>
                  <div className="ammo-foot" title={`战功上限 ${cap}：轻伤 +1 / 重伤 +2 / 击毁 +10（被命中方不得分）`}>
                    {canCannon ? "大炮已就绪" : `再攒 ${cannonCost - myScore} 分点亮大炮`} · 战功 {myScore} :{" "}
                    {enemyScore}
                  </div>
                </div>

                <button
                  className={"fire-btn" + (weapon === "cannon" ? " cannon" : "")}
                  type="button"
                  disabled={!canFire}
                  title={
                    weapon === "cannon"
                      ? "人间大炮：对 3×3 区域逐格结算，消耗本回合"
                      : `${ammoName}：只改外观，不改结果`
                  }
                  onClick={() => {
                    if (selected) void fireAt(selected, weapon);
                  }}
                >
                  <span
                    className="fire-ico"
                    dangerouslySetInnerHTML={{ __html: ammoSvg(ammo === "cannon" ? "cannon" : ammo, 2) }}
                  />
                  <span className="fire-main">{weapon === "cannon" ? "发射大炮" : `发射${ammoName}`}</span>
                  <span className="fire-key">
                    {weapon === "cannon" ? (selected ? "3×3" : "选格") : selectedLabel ? `→ ${selectedLabel}` : "选格"}
                  </span>
                </button>
              </aside>

              {/* 茶水间聊天条：联机模式可直接边打边聊（含阅后即焚）；人机模式保持禁用占位 */}
              {isOnline ? (
                <div className="chat-dock live">
                  <button className="cd-brand" type="button" title="打开右侧茶水间记录" onClick={openChatTab}>
                    <span
                      className="cd-brand-ico"
                      dangerouslySetInnerHTML={{ __html: monoSvg("chat", "#f2c14e", 2) }}
                    />
                    茶水间 {unread > 0 ? <b>{unread > 99 ? "99+" : unread}</b> : null}
                  </button>
                  <button
                    className={"cd-burn" + (burnMode ? " on" : "")}
                    type="button"
                    title="开启 / 关闭阅后即焚：对方点开后原文只显示几秒，倒计时归零变乱码"
                    onClick={() => setBurnMode((v) => !v)}
                  >
                    🔥 {burnMode ? `${burnSecs}s` : "关"}
                  </button>
                  {burnMode ? (
                    <button
                      className="cd-burn-sec"
                      type="button"
                      title="切换阅后即焚烧毁倒计时档位（3 / 5 / 10 秒）"
                      onClick={() => setBurnSecs((s) => (s === 3 ? 5 : s === 5 ? 10 : 3))}
                    >
                      {burnSecs}s
                    </button>
                  ) : null}
                  <div className="cd-field">
                    <MentionInput
                      type="text"
                      value={chatText}
                      maxLength={200}
                      spellCheck={false}
                      peers={mesh?.roster ?? []}
                      placeholder={
                        burnMode
                          ? `阅后即焚 ${burnSecs} 秒：对方点开后倒计时变乱码…（Enter 发送）`
                          : "边打边聊，不占回合…（输入 @ 艾特在线同事，Enter 发送）"
                      }
                      onChange={(v) => setChatText(v)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          void (async () => {
                            if (await sendFromDock("text", chatText, burnMode)) setChatText("");
                          })();
                        }
                      }}
                    />
                  </div>
                  <div className="cd-emotes">
                    {EMOTES.map((em) => (
                      <button
                        key={em.label}
                        type="button"
                        disabled={!mesh?.running}
                        title={`发送快捷表情 ${em.label}${burnMode ? `（阅后即焚 ${burnSecs}s）` : ""}`}
                        onClick={() => void sendFromDock("emote", em.text, burnMode)}
                      >
                        {em.label}
                      </button>
                    ))}
                  </div>
                  <button
                    className="cd-send"
                    type="button"
                    disabled={!mesh?.running || !chatText.trim()}
                    onClick={() => {
                      void (async () => {
                        if (await sendFromDock("text", chatText, burnMode)) setChatText("");
                      })();
                    }}
                  >
                    {burnMode ? "焚 🔥" : "发送 ▶"}
                  </button>
                </div>
              ) : (
                <div className="chat-dock" title="人机模式不连茶水间；联机对局里可边打边聊">
                  <div className="cd-brand">
                    <span
                      className="cd-brand-ico"
                      dangerouslySetInnerHTML={{ __html: monoSvg("chat", "#f2c14e", 2) }}
                    />
                    茶水间 <b>M3</b>
                  </div>
                  <div className="cd-field">
                    <input
                      type="text"
                      disabled
                      placeholder="茶水间 M3 开放：边打边聊，不占回合…"
                      spellCheck={false}
                    />
                  </div>
                  <div className="cd-emotes">
                    <button type="button" disabled>
                      咖啡
                    </button>
                    <button type="button" disabled>
                      摸鱼
                    </button>
                    <button type="button" disabled>
                      收到
                    </button>
                    <button type="button" disabled>
                      炸弹
                    </button>
                  </div>
                  <button className="cd-send" type="button" disabled>
                    发送 ▶
                  </button>
                </div>
              )}
            </>
          )}
        </div>

        {/* ===== PixiJS 特效层（炮弹 / 太空人翻滚 / 星屑 / 3×3 连爆），不拦截点击 ===== */}
        <canvas ref={fxCanvasRef} className="fx-canvas" width={1280} height={720} aria-hidden="true" />

        {/* ===== 浮层：准备倒计时（联机双方都就绪后 5 秒同步倒计时） ===== */}
        {isOnline && readyT0 !== null && view.phase === "ready" ? (
          <div className="overlay ready-veil">
            <div className="ready-card">
              <div className="rd-title">双方已就绪</div>
              <div className="rd-sub">双人同步倒计时 · 归零后掷骰定先手</div>
              <RunCountdown leftMs={readyLeft} totalMs={readyMs} />
              <div className="rd-bar">
                <i style={{ width: `${Math.max(0, Math.min(100, (readyLeft / Math.max(1, readyMs)) * 100))}%` }} />
              </div>
              <div className="rd-players">
                <span className="rd-player you">
                  <b>{profile.nick}</b>
                  <em>已就绪 ✓</em>
                </span>
                <span className="rd-vs">VS</span>
                <span className="rd-player opp">
                  <b>{isOnline ? (oppInfo?.nick ?? "对手") : "机器人"}</b>
                  <em>已就绪 ✓</em>
                </span>
              </div>
              <div className="rd-foot">先手公布后自动进入第 1 回合</div>
            </div>
          </div>
        ) : null}

        {/* ===== 飘屏横幅：先手 / 轮到谁 ===== */}
        {banner ? (
          <div className={"turn-banner " + banner.tone} key={banner.id}>
            {banner.text}
          </div>
        ) : null}

        {/* ===== 浮层：掷骰 ===== */}
        {(isOnline ? diceShow : view.phase === "rolling") ? (
          <div className="overlay">
            <div className="dice-card">
              <div className="md-title">掷骰定先手</div>
              <div className="md-sub">
                {isOnline ? "双方各点一次「掷骰子」· 双方都掷完才同时翻牌 · 点数大者先手" : "双方各掷 1 枚 D6 · 点数大者先手 · 平手自动重掷"}
              </div>
              <div className="md-arena">
                <div className="md-side">
                  <span
                    className="avatar"
                    aria-label="你的头像"
                    dangerouslySetInnerHTML={{ __html: avatarSvg(profile.avatar, 3) }}
                  />
                  <b>你</b>
                  <Die value={dice ? dice.a : null} rolling={rolling} />
                  <em>{dice ? `${dice.a} 点` : "— 点"}</em>
                </div>
                <div className="md-vs">VS</div>
                <div className="md-side">
                  <span
                    className="avatar"
                    aria-label={isOnline ? "对手头像" : "机器人头像"}
                    dangerouslySetInnerHTML={{ __html: avatarSvg(foeAvatar, 3) }}
                  />
                  <b>{isOnline ? (oppInfo?.nick ?? "对手") : "机器人"}</b>
                  <Die value={dice ? dice.b : null} rolling={rolling} />
                  <em>{dice ? `${dice.b} 点` : "— 点"}</em>
                </div>
              </div>
              <div className={"md-banner" + (decided ? " yes" : tie ? " tie" : "")}>
                {diceMain}
                <small>{diceSub}</small>
              </div>
              {isOnline ? (
                <div className="md-roll state">
                  <span className={"md-roll-p" + (diceArmed || diceDecided ? " ok" : diceCanRoll ? " me" : "")}>
                    <b>你</b>
                    <em>
                      {diceDecided
                        ? "已掷 ✓"
                        : diceArmed
                          ? "已掷 ✓"
                          : diceCanRoll
                            ? "等你掷骰…"
                            : "等待中…"}
                    </em>
                  </span>
                  <span className="md-vs">VS</span>
                  <span className={"md-roll-p" + (diceOppArmed || diceDecided ? " ok" : "")}>
                    <b>{oppInfo?.nick ?? "对手"}</b>
                    <em>
                      {diceDecided
                        ? "已掷 ✓"
                        : diceOppArmed
                          ? diceArmed
                            ? "已掷 ✓"
                            : "已掷 · 等你"
                          : diceArmed
                            ? "等待对方…"
                            : diceCanRoll
                              ? "等你先掷"
                              : "等待中…"}
                    </em>
                  </span>
                </div>
              ) : null}
              <button
                className="md-btn"
                type="button"
                disabled={rolling || (isOnline && (!diceCanRoll || diceArmed)) || (isOnline && diceDecided)}
                onClick={onDiceBtn}
              >
                {diceBtn}
              </button>
              <div className="md-foot">
                {isOnline
                  ? "倒计时归零后骰子摆上桌：双方各点一次「掷骰子」才揭晓点数与先手（点数由房主端加密下发，双方同时看到同一对骰子）。"
                  : "骰子翻滚约 0.7 秒后定格；机器人与你使用同一套伪随机数，不重掷、不偷看布局。"}
              </div>
            </div>
          </div>
        ) : null}

        {/* ===== 浮层：结算 ===== */}
        {view.phase === "finished" ? (
          <div className={"overlay" + (shotHidden ? " shot-hidden" : "") + (resultMin ? " minimized" : "")}>
            <div className="result-card paper">
              <div className={"mr-stamp " + (won ? "win" : "lose")}>{won ? "胜 利" : "失 败"}</div>
              <div className="mr-sub">{won ? "WIN · 部门团建结束" : "LOSE · 下次再战"}</div>
              <div className="mr-title">
                {won
                  ? isOnline
                    ? `你击落了 ${foeName} 的 3 架纸飞机`
                    : "机器人的 3 架纸飞机全部击落"
                  : "你的 3 架纸飞机全部被击落"}
              </div>
              <div className="mr-stats">
                <div>
                  <span>你</span>
                  <b>
                    {stats.yourShots} 发 {stats.yourHits} 中
                  </b>
                  <small>
                    击毁 {enemyDown} 架 · 命中率 {pct(stats.yourHits, stats.yourShots)}
                  </small>
                </div>
                <div>
                  <span>{isOnline ? foeName : "机器人"}</span>
                  <b>
                    {stats.botShots} 发 {stats.botHits} 中
                  </b>
                  <small>
                    击毁 {ownDown} 架 · 命中率 {pct(stats.botHits, stats.botShots)}
                  </small>
                </div>
              </div>
              <div className="mr-best">
                总行动 <b>{view.actions}</b> 次 · 最终战功 你 <b>{myScore}</b> : {isOnline ? foeName : "机器人"}{" "}
                <b>{enemyScore}</b> · {RULESET_LABEL[view.rules]}
              </div>
              <div className="mr-btns">
                {isOnline ? (
                  <>
                    <button className="pri" type="button" onClick={() => void leaveRoom(false)}>
                      返回茶水间
                    </button>
                    <button type="button" title="缩小结算卡，进入复盘：查看棋盘与战报（点角落「复盘」图标可再展开结算卡）" onClick={() => setResultMin(true)}>
                      复盘
                    </button>
                    <button type="button" onClick={() => void leaveRoom(true)}>
                      返回主页
                    </button>
                    <button type="button" title="把当前战局画面保存为 PNG 到“图片\工位空袭”" onClick={() => void onSaveShot()}>
                      截图
                    </button>
                  </>
                ) : (
                  <>
                    <button className="pri" type="button" onClick={() => setRunId((n) => n + 1)}>
                      再来一局
                    </button>
                    <button type="button" title="缩小结算卡，进入复盘：查看棋盘与战报（点角落「复盘」图标可再展开结算卡）" onClick={() => setResultMin(true)}>
                      复盘
                    </button>
                    <button type="button" onClick={onExit}>
                      返回主页
                    </button>
                    <button type="button" title="把当前战局画面保存为 PNG 到“图片\工位空袭”" onClick={() => void onSaveShot()}>
                      截图
                    </button>
                  </>
                )}
              </div>
              {shotMsg ? <div className={"mr-shot" + (shotMsg.bad ? " bad" : "")}>{shotMsg.text}</div> : null}
              <div className="mr-note">
                {isOnline
                  ? `联机对战 · 房号 ${room?.code ?? "------"} · 对手 ${foeName}${
                      oppInfo ? ` · 安全码 ${oppInfo.safety}` : ""
                    }`
                  : `人机对战 · ${BOT_LABEL[botKind]} · 机器人只读公开战报`}
              </div>
            </div>
          </div>
        ) : null}

        {/* 结算卡收起后的角落小图标：点它重新展开结算卡 */}
        {view.phase === "finished" && resultMin ? (
          <button
            type="button"
            className={"result-mini " + (won ? "win" : "lose")}
            title="展开结算卡"
            aria-label="展开结算卡"
            onClick={() => setResultMin(false)}
          >
            <span className="rm-ico">{won ? "胜" : "败"}</span>
            <span className="rm-label">复盘</span>
          </button>
        ) : null}

        {/* ===== 浮层：联机对局中断（对手离开 / 房主关房） ===== */}
        {isOnline && leftMsg && view.phase !== "finished" ? (
          <div className="overlay">
            <div className="result-card paper left-card">
              <div className="mr-stamp lose">离 开</div>
              <div className="mr-sub">对局中断</div>
              <div className="mr-title">对手已离开房间</div>
              <div className="left-reason">{leftMsg}</div>
              <div className="mr-btns">
                <button className="pri" type="button" onClick={() => void leaveRoom(false)}>
                  返回茶水间
                </button>
                <button type="button" onClick={() => void leaveRoom(true)}>
                  返回主页
                </button>
              </div>
              <div className="mr-note">回到茶水间可以重新创建房间或加入其他房间；房主离开后原房间已关闭。</div>
            </div>
          </div>
        ) : null}

        {mentionToast && isOnline ? (
          <button
            type="button"
            className="mention-toast"
            title="打开右侧茶水间查看这条 @ 消息"
            onClick={() => {
              setMentionToast(null);
              openChatTab();
            }}
          >
            <b>{mentionToast.nick} @了你</b>
            <span>{mentionToast.text}</span>
          </button>
        ) : null}
        {helpOpen ? (
          <div className="lb-helpveil" onClick={() => setHelpOpen(false)}>
            <div className="lb-helpbox" onClick={(e) => e.stopPropagation()}>
              <div className="lb-helphead">
                <b>对局 · 使用帮助</b>
                <button type="button" className="sd-x" aria-label="关闭" onClick={() => setHelpOpen(false)}>
                  ×
                </button>
              </div>
              <div className="lb-helpsec">
                <b>布阵</b>
                <p>
                  3 架士字机，每架 10 格（机头 1 + 机身 3 + 机翼 4 + 尾翼 2）；按住机头拖出机身轴线松手即吸附，或点格落机。R
                  旋转方向，机头 4 向可转。画满 3 架后“封存机库”；人机由机器人同步布阵，联机双方都封存后自动掷骰定先手。
                </p>
              </div>
              <div className="lb-helpsec">
                <b>规则：{view.rules === "structural" ? "结构损伤制" : "经典制"}</b>
                <p>
                  {view.rules === "structural"
                    ? "机头命中即击毁（机头秒杀）；机身 −2、机翼/尾翼 −1；每架机体值 3，归零即击毁并显露整机。大招门槛 24 分、上限 36。"
                    : "只有机头能击毁；其他命中只留印记（轻伤 ! / 重伤 O）。大招门槛 36 分、上限 66。"}
                  战功：轻伤 +1、重伤 +2、击毁 +10；被命中方不得分。开局第一发落空，随后双方轮流。
                </p>
              </div>
              <div className="lb-helpsec">
                <b>操作</b>
                <p>
                  <span className="keycap">点击</span> 选格 <span className="keycap">Enter</span> 发射；<span className="keycap">CapsLock</span>{" "}
                  隐去 / 显示己方飞机（只影响本机画面）。人间大炮为 3×3 范围，点中心格发射，积分够了才能用。
                </p>
              </div>
              <div className="lb-helpsec">
                <b>联机与隐私</b>
                <p>
                  房主是主机（对局判定在本机），加入者只拿到公开视野；进房先核对“4 个表情 + 6 位数字”安全码。右侧“茶水间”页签可边打边聊，
                  🔥 阅后即焚对方点开后倒计时变乱码；消息不落盘。房主关闭房间或对手离开会提示并回到大厅。
                </p>
              </div>
            </div>
          </div>
        ) : null}
        {err ? <div className="game-toast">{err}</div> : null}
      </div>
    </div>
  );
}
