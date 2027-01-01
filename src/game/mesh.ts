import { invoke } from "@tauri-apps/api/core";
import type { AvatarKey } from "../sprites";
import type { Mark, ObservedPlane, Phase, Placement, Pos, Ruleset, ShotReport } from "./api";

// ---------- 与 gws-mesh / netplay.rs 对应的数据结构（字段保持 snake_case） ----------

export interface PeerInfo {
  node_id: string;
  nick: string;
  avatar: string;
  fp4: string;
  safety: string;
  ip: string;
  ws_port: number;
}

export interface ChatItem {
  id: string;
  from: string;
  nick: string;
  avatar: string;
  ts: number;
  kind: "text" | "emote" | "room" | "system";
  text: string;
}

export type BurnState = "locked" | "revealed" | "pending" | "viewed" | "burnt" | "expired";

export interface BurnStub {
  id: string;
  from: string;
  nick: string;
  avatar: string;
  ts: number;
  kind: string;
  burn_secs: number;
  ttl_unread: number;
  mine: boolean;
  state: BurnState;
}

export type Tl = { type: "chat"; item: ChatItem } | { type: "burn"; stub: BurnStub };

export type LobbyEvent =
  | { kind: "peer_online"; node_id: string; nick: string }
  | { kind: "peer_offline"; node_id: string; nick: string }
  | { kind: "chat"; id: string; mine: boolean }
  | { kind: "burn"; id: string; mine: boolean }
  | { kind: "burn_viewed"; id: string; from: string; mine: boolean }
  | { kind: "burn_burnt"; id: string; mine: boolean }
  | { kind: "burn_expired"; id: string }
  | { kind: "mention"; id: string; from: string; nick: string; avatar: string; text: string };

export interface RoomCard {
  code: string;
  port: number;
  players: number;
  capacity: number;
  joinable: boolean;
  ruleset: string;
  host_node_id: string;
  host_nick: string;
  host_avatar: string;
  ts: number;
  mine: boolean;
  /** 房主已封存就绪（房间卡片第 6 段）。 */
  host_ready: boolean;
  /** 客方已封存就绪（房间卡片第 7 段）。 */
  guest_ready: boolean;
}

export interface MeshPoll {
  running: boolean;
  my_node_id: string;
  my_port: number;
  my_fp4: string;
  stealth: boolean;
  roster: PeerInfo[];
  timeline: Tl[];
  events: LobbyEvent[];
  rooms: RoomCard[];
  lan_hint: string;
}

export interface SeatView {
  rules: Ruleset;
  phase: Phase;
  /** 0 = 本机行动，1 = 对手行动（已按座位归一化）。 */
  turn: number;
  first: number | null;
  winner: number | null;
  me: number;
  sealed: boolean;
  enemy_sealed: boolean;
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
}

export interface RoomPeer {
  nick: string;
  avatar: string;
  fp4: string;
  safety: string;
}

export interface JoinedInfo {
  seat: number;
  ruleset: Ruleset;
  host_nick: string;
  host_avatar: string;
  host_fp4: string;
  host_id_pub: string;
  safety: string;
}

export type RoomEvent =
  | { kind: "client_joined"; peer: RoomPeer }
  | { kind: "deploy_ack" }
  | { kind: "deploy_error"; reason: string }
  | { kind: "opponent_deployed" }
  | { kind: "ready"; ms: number }
  | { kind: "dice_wait"; mine: boolean; opp: boolean }
  | { kind: "dice"; a: number; b: number; first: number }
  | { kind: "shot"; report: ShotReport; view: SeatView; ammo: string }
  | { kind: "fire_err"; reason: string }
  | { kind: "left"; reason: string };

export interface RoomPoll {
  host: boolean;
  code: string;
  port: number;
  ruleset: Ruleset;
  view: SeatView;
  peer: RoomPeer | null;
  joined: JoinedInfo | null;
  joinable: boolean;
  left: string | null;
  events: RoomEvent[];
}

// ---------- Tauri 命令封装 ----------

export const meshStart = (nick: string, avatar: string): Promise<MeshPoll> =>
  invoke("mesh_start", { nick, avatar });
export const meshPoll = (): Promise<MeshPoll> => invoke("mesh_poll");
export const meshStop = (): Promise<MeshPoll> => invoke("mesh_stop");
export const meshSendChat = (kind: string, text: string): Promise<MeshPoll> =>
  invoke("mesh_send_chat", { kind, text });
export const meshSendBurn = (
  kind: string,
  text: string,
  burnSecs: number,
  ttlUnread: number,
): Promise<MeshPoll> => invoke("mesh_send_burn", { kind, text, burnSecs, ttlUnread });
export const meshOpenBurn = (id: string): Promise<string> => invoke("mesh_open_burn", { id });
export const meshBurnDone = (id: string): Promise<MeshPoll> => invoke("mesh_burn_done", { id });
export const meshRefresh = (): Promise<MeshPoll> => invoke("mesh_refresh");
export const meshProbe = (addr: string, code?: string | null): Promise<MeshPoll> =>
  invoke("mesh_probe", { addr, code: code ?? null });
export const meshSetStealth = (on: boolean): Promise<MeshPoll> => invoke("mesh_set_stealth", { on });
export const meshScanNow = (): Promise<MeshPoll> => invoke("mesh_scan_now");
export const meshClearPeers = (): Promise<MeshPoll> => invoke("mesh_clear_peers");

export const roomCreate = (ruleset: Ruleset): Promise<RoomPoll> => invoke("room_create", { ruleset });
export const roomJoin = (code: string, addr?: string | null): Promise<RoomPoll> =>
  invoke("room_join", { code, addr: addr ?? null });
export const roomPoll = (): Promise<RoomPoll> => invoke("room_poll");
export const roomLeave = (): Promise<void> => invoke("room_leave");
export const roomPlace = (cells: Pos[]): Promise<SeatView> => invoke("room_place", { cells });
export const roomUndo = (): Promise<SeatView> => invoke("room_undo");
export const roomClear = (): Promise<SeatView> => invoke("room_clear");
export const roomSeal = (): Promise<void> => invoke("room_seal");
export const roomRoll = (): Promise<RoomPoll> => invoke("room_roll");
export const roomFire = (cell: Pos, ammo: string): Promise<RoomPoll> =>
  invoke("room_fire", { cell, ammo });

// ---------- 共用常量与工具 ----------

export const EMOTES = [
  { label: "咖啡", text: "[咖啡]" },
  { label: "摸鱼", text: "[摸鱼]" },
  { label: "收到", text: "[收到]" },
  { label: "炸弹", text: "[炸弹]" },
] as const;

/** 阅后即焚倒计时档位（秒）。 */
export const BURN_SECS = [3, 5, 10] as const;
/** 未读保留档位（秒）。 */
export const TTL_UNREAD = 3600;

export const AVATARS = ["mug", "cat", "calc", "plant", "stapler", "monitor"] as const;

export function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

export function safeAvatar(name: string | undefined | null): AvatarKey {
  return name && (AVATARS as readonly string[]).includes(name) ? (name as AvatarKey) : "monitor";
}

export function emoteLabel(text: string): string | null {
  const inner = text.replace(/^\[/, "").replace(/\]$/, "");
  return EMOTES.find((e) => e.label === inner)?.label ?? null;
}

/**
 * 文本里是否 `@了我`（与 `gws-mesh` 的 `mentions_nick` 同一套边界规则）：
 * `@昵称` 前后不能紧贴文字/数字/下划线，避免 `@老王2` 误命中 `@老王`。
 */
export function mentionsMe(text: string, nick: string): boolean {
  if (!nick) return false;
  const needle = "@" + nick;
  const word = (c: string) => !!c && /[\p{L}\p{N}_]/u.test(c);
  let from = 0;
  for (;;) {
    const idx = text.indexOf(needle, from);
    if (idx < 0) return false;
    const end = idx + needle.length;
    const prev = idx > 0 ? text.slice(idx - 1, idx) : "";
    const next = text.slice(end, end + 1);
    if (!word(prev) && !word(next)) return true;
    from = idx + 1;
  }
}

/** 由消息 id 派生稳定的“乱码”文本（同一 id 每次显示一致，看起来像乱码而不是原文）。 */
export function garble(id: string, min = 8, max = 14): string {
  const pool = "锟斤拷烫烫烫▒▓█▚▞∎¤§¶†‡░";
  let h = 2166136261;
  for (let i = 0; i < id.length; i++) {
    h ^= id.charCodeAt(i);
    h = Math.imul(h, 16777619) >>> 0;
  }
  const len = min + (h % Math.max(1, max - min + 1));
  let out = "";
  for (let i = 0; i < len; i++) {
    h = Math.imul(h ^ (h >>> 15), 2246822507) >>> 0;
    h = (h + 0x9e3779b9) >>> 0;
    out += pool[h % pool.length];
  }
  return out;
}

export function fmtTime(ts: number): string {
  const d = new Date(ts);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** 把 `code:port:players:capacity:ruleset` 房间卡片文本解析成结构化信息（与后端校验一致）。 */
export function parseRoomCardText(
  text: string,
): { code: string; port: number; players: number; capacity: number; ruleset: Ruleset } | null {
  const parts = text.split(":");
  if (parts.length !== 5) return null;
  const [code, portS, playersS, capS, ruleset] = parts;
  if (!/^\d{6}$/.test(code)) return null;
  const port = Number(portS);
  const players = Number(playersS);
  const capacity = Number(capS);
  if (!Number.isInteger(port) || port < 17890 || port > 17999) return null;
  if (!Number.isInteger(players) || !Number.isInteger(capacity) || players < 1 || capacity < 1 || players > capacity) {
    return null;
  }
  if (ruleset !== "structural" && ruleset !== "classic") return null;
  return { code, port, players, capacity, ruleset };
}
