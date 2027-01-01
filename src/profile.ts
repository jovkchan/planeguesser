import { invoke } from "@tauri-apps/api/core";
import { AVATAR_KEYS, type AvatarKey } from "./sprites";

export type Profile = { nick: string; avatar: AvatarKey; v: number };
export type StorageKind = "rust" | "local";

const NICK_POOL = [
  "摸鱼专员",
  "工单侠",
  "水壶守护者",
  "日报刺客",
  "会议室幽灵",
  "网线克星",
  "工位007",
  "工位001",
  "工位002",
  "工位003",
  "工位005",
  "工位006",
  "工位008",
  "工位009",
  "工位011",
  "实习生",
  "WIFI-5G",
  "外卖",
  "加班锦鲤",
  "摸鱼达人",
  "键盘侠",
  "茶水间常驻",
  "终结者",
  "周六下午",
];

const LS_KEY = "gws.profile.v1";

export function inTauri(): boolean {
  return typeof (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !== "undefined";
}

export function randomProfile(): Profile {
  const nick = NICK_POOL[Math.floor(Math.random() * NICK_POOL.length)];
  const avatar = AVATAR_KEYS[Math.floor(Math.random() * AVATAR_KEYS.length)];
  return { nick, avatar, v: 1 };
}

export function rerollProfile(current: Profile): Profile {
  const others = AVATAR_KEYS.filter((k) => k !== current.avatar);
  const avatar = others[Math.floor(Math.random() * others.length)] ?? current.avatar;
  const otherNicks = NICK_POOL.filter((n) => n !== current.nick);
  const nick = otherNicks[Math.floor(Math.random() * otherNicks.length)] ?? current.nick;
  return { nick, avatar, v: 1 };
}

function validProfile(p: unknown): p is Profile {
  if (!p || typeof p !== "object") return false;
  const x = p as Partial<Profile>;
  if (typeof x.nick !== "string" || typeof x.avatar !== "string") return false;
  const n = x.nick.trim();
  const len = [...n].length;
  if (len < 1 || len > 10) return false;
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(n)) return false;
  return (AVATAR_KEYS as string[]).includes(x.avatar);
}

function loadLocal(): Profile | null {
  try {
    const raw = localStorage.getItem(LS_KEY);
    if (!raw) return null;
    const parsed: unknown = JSON.parse(raw);
    return validProfile(parsed) ? { ...parsed, nick: parsed.nick.trim() } : null;
  } catch {
    return null;
  }
}

function saveLocal(p: Profile): void {
  localStorage.setItem(LS_KEY, JSON.stringify(p));
}

export type LoadResult = { profile: Profile; storage: StorageKind; path: string };

/**
 * 读取本机资料：首次启动随机生成一次并立刻保存；之后只读，不再随机。
 * 在 Tauri 里走 Rust 写入本机配置目录；浏览器里退回 localStorage（仅开发预览用）。
 */
export async function loadOrCreateProfile(): Promise<LoadResult> {
  if (inTauri()) {
    try {
      const res = await invoke<{ profile: Profile | null; path: string }>("load_profile");
      if (res.profile) {
        return { profile: res.profile, storage: "rust", path: res.path };
      }
      const fresh = randomProfile();
      const saved = await invoke<Profile>("save_profile", { nick: fresh.nick, avatar: fresh.avatar });
      return { profile: saved, storage: "rust", path: res.path };
    } catch (err) {
      console.error("Rust 资料存储失败，回退 localStorage", err);
    }
  }
  const local = loadLocal();
  if (local) return { profile: local, storage: "local", path: "localStorage" };
  const fresh = randomProfile();
  saveLocal(fresh);
  return { profile: fresh, storage: "local", path: "localStorage" };
}

export async function persistProfile(p: Profile): Promise<{ profile: Profile; storage: StorageKind }> {
  const nick = p.nick.trim();
  if ([...nick].length < 1 || [...nick].length > 10) {
    throw new Error("昵称需为 1–10 个字符");
  }
  if (inTauri()) {
    try {
      const saved = await invoke<Profile>("save_profile", { nick, avatar: p.avatar });
      return { profile: saved, storage: "rust" };
    } catch (err) {
      // Rust 侧校验失败要如实返回给用户，不静默吞掉
      if (typeof err === "string" && err.includes("昵称")) throw new Error(err);
      console.error("Rust 资料保存失败，回退 localStorage", err);
    }
  }
  const next: Profile = { ...p, nick, v: 1 };
  saveLocal(next);
  return { profile: next, storage: "local" };
}
