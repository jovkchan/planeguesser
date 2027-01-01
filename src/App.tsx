import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { avatarSvg } from "./sprites";
import GameScreen from "./game/GameScreen";
import LobbyScreen from "./game/LobbyScreen";
import SetupDialog, { type SetupKind } from "./game/SetupDialog";
import JoinDialog from "./game/JoinDialog";
import Whiteboard from "./game/Whiteboard";
import { errText, meshRefresh, meshStart, roomCreate, roomJoin, type RoomPoll } from "./game/mesh";
import type { BotKind, Ruleset } from "./game/api";
import {
  inTauri,
  loadOrCreateProfile,
  persistProfile,
  rerollProfile,
  type Profile,
  type StorageKind,
} from "./profile";
import "./game.css";

type ModeGo = "game" | "create" | "join" | "lobby";
const MODES: { name: string; ready?: boolean; go: ModeGo; hero?: boolean }[] = [
  { name: "人机对战", ready: true, go: "game", hero: true },
  { name: "创建房间", ready: true, go: "create" },
  { name: "加入房间", ready: true, go: "join" },
  { name: "茶水间", ready: true, go: "lobby" },
];
const WEEKDAYS = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];
/** 周一 / 周三 / 周五提醒写日报（getDay：0=周日）。 */
const REPORT_DAYS = [1, 3, 5];

function clockOf(d: Date) {
  const pad = (n: number) => String(n).padStart(2, "0");
  return {
    week: WEEKDAYS[d.getDay()],
    date: `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`,
    time: `${pad(d.getHours())}:${pad(d.getMinutes())}`,
  };
}

export default function App() {
  const [profile, setProfile] = useState<Profile | null>(null);
  const [storage, setStorage] = useState<StorageKind>("local");
  const [helpOpen, setHelpOpen] = useState(false);
  const [path, setPath] = useState("");
  const [loadErr, setLoadErr] = useState("");
  const [editErr, setEditErr] = useState("");
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [now, setNow] = useState(() => new Date());
  const [screen, setScreen] = useState<"menu" | "game" | "lobby" | "room">("menu");
  const [roomInit, setRoomInit] = useState<RoomPoll | null>(null);
  // 默认玩法：经典制（只有机头能击毁）；结构损伤制保留为试验选项。
  const [ruleset, setRuleset] = useState<Ruleset>("classic");
  const [botKind, setBotKind] = useState<BotKind>("chase");
  /** 主页点“人机对战 / 创建房间”后弹出的开局设置；不再把所有选项摊在主页上。 */
  const [setup, setSetup] = useState<SetupKind | null>(null);
  /** 主页“加入房间”独立弹窗。 */
  const [joinOpen, setJoinOpen] = useState(false);
  /** 弹窗内联机操作进行中 / 失败信息。 */
  const [dialogBusy, setDialogBusy] = useState(false);
  const [dialogErr, setDialogErr] = useState("");
  const uiReadyReported = useRef(false);

  // 顶部台历：真实星期与日期时间，对齐分钟刷新
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 10_000);
    return () => window.clearInterval(id);
  }, []);

  // 资料：首次启动随机一次并本机保存，之后只读
  useEffect(() => {
    let cancelled = false;
    loadOrCreateProfile()
      .then((res) => {
        if (cancelled) return;
        setProfile(res.profile);
        setStorage(res.storage);
        setPath(res.path);
      })
      .catch((e: unknown) => {
        if (!cancelled) setLoadErr(e instanceof Error ? e.message : String(e));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // 首屏就绪（本机资料已读到或读取失败）后向 Rust 回报一次，用于测量“启动到可交互”耗时
  useEffect(() => {
    if (uiReadyReported.current) return;
    if (!profile && !loadErr) return;
    uiReadyReported.current = true;
    if (inTauri()) {
      void invoke<number>("ui_ready").catch(() => {
        /* 测量失败不影响使用 */
      });
    }
  }, [profile, loadErr]);

  const applyProfile = async (next: Profile): Promise<boolean> => {
    setSaving(true);
    setEditErr("");
    try {
      const res = await persistProfile(next);
      setProfile(res.profile);
      setStorage(res.storage);
      return true;
    } catch (e: unknown) {
      setEditErr(e instanceof Error ? e.message : String(e));
      return false;
    } finally {
      setSaving(false);
    }
  };

  const onReroll = async () => {
    if (!profile || saving) return;
    await applyProfile(rerollProfile(profile));
  };

  const onStartEdit = () => {
    if (!profile) return;
    setDraft(profile.nick);
    setEditErr("");
    setEditing(true);
  };

  const onSaveNick = async () => {
    if (!profile || saving) return;
    const ok = await applyProfile({ ...profile, nick: draft });
    if (ok) setEditing(false);
  };

  const openMode = (go: ModeGo) => {
    if (!profile) return;
    if (go === "game") {
      // 人机对战：先弹开局设置（规则 + 机器人），确认后才进入部署
      setSetup("solo");
      return;
    }
    if (go === "create") {
      // 创建房间：独立弹窗选规则，确认后直接开房进部署（不经过茶水间页面）
      setDialogErr("");
      setSetup("room");
      return;
    }
    if (go === "join") {
      // 加入房间：独立弹窗输房号 / 地址，确认后直接进房
      setDialogErr("");
      setJoinOpen(true);
      return;
    }
    setScreen("lobby");
  };

  /** 确保大厅/发现已启动（建房与加房都要它：房间卡片解析、局内聊天都依赖大厅）。 */
  const ensureOnline = async () => {
    if (!profile) throw new Error("资料读取中");
    await meshStart(profile.nick, profile.avatar);
  };

  /** 主页“创建房间”弹窗确认：启动大厅 → 建房 → 直接进房间部署。 */
  const confirmSetup = async () => {
    if (setup === "solo") {
      setSetup(null);
      setScreen("game");
      return;
    }
    if (setup !== "room" || dialogBusy) return;
    setDialogBusy(true);
    setDialogErr("");
    try {
      await ensureOnline();
      const poll = await roomCreate(ruleset);
      setSetup(null);
      setRoomInit(poll);
      setScreen("room");
    } catch (e) {
      setDialogErr(errText(e));
    } finally {
      setDialogBusy(false);
    }
  };

  /** 主页“加入房间”弹窗确认：启动大厅 → 加房 → 直接进房间部署。失败抛出给弹窗显示。 */
  const joinOnlineRoom = async (code: string, addr: string) => {
    await ensureOnline();
    let lastErr: unknown = null;
    for (let attempt = 0; attempt < 10; attempt++) {
      try {
        const poll = await roomJoin(code, addr || null);
        setJoinOpen(false);
        setRoomInit(poll);
        setScreen("room");
        return;
      } catch (e) {
        lastErr = e;
        const msg = errText(e);
        // 没填地址且卡片还没到：主动刷新发现，等房主收到“新同事上线”重发卡片后重试
        if (addr.trim() || !msg.includes("没找到这个房号")) break;
        if (attempt === 0) {
          try {
            await meshRefresh();
          } catch {
            /* 刷新失败就只靠重试等待 */
          }
        }
        await new Promise((r) => window.setTimeout(r, 700));
      }
    }
    throw new Error(errText(lastErr));
  };

  // 对局画面占满整个窗口（按 1280×720 原型比例自适应缩放），不套主页外壳
  if (screen === "game") {
    return profile ? (
      <GameScreen profile={profile} ruleset={ruleset} botKind={botKind} onExit={() => setScreen("menu")} />
    ) : (
      <div className="game-loading">资料读取中…</div>
    );
  }

  // 联机房间对局：大厅保持运行，离开房间后回到茶水间
  if (screen === "room" && roomInit) {
    return profile ? (
      <GameScreen
        profile={profile}
        ruleset={roomInit.ruleset}
        botKind={botKind}
        online={{ initial: roomInit }}
        onExit={() => {
          setRoomInit(null);
          setScreen("lobby");
        }}
        onExitHome={() => {
          setRoomInit(null);
          setScreen("menu");
        }}
      />
    ) : (
      <div className="game-loading">资料读取中…</div>
    );
  }

  // 茶水间大厅（创建房间 / 加入房间 / 大厅都在这里）
  if (screen === "lobby") {
    return profile ? (
      <LobbyScreen
        profile={profile}
        ruleset={ruleset}
        onExit={() => setScreen("menu")}
        onEnterRoom={(poll) => {
          setRoomInit(poll);
          setScreen("room");
        }}
      />
    ) : (
      <div className="game-loading">资料读取中…</div>
    );
  }

  const clock = clockOf(now);
  const reportDay = REPORT_DAYS.includes(now.getDay());

  return (
    <div className="app">
      <header className="topbar">
        <div className="logo">工位空袭</div>
        <div className="top-right">
          <span className="chip on">{clock.week}</span>
          <span className="chip">
            {clock.date} {clock.time}
          </span>
          {reportDay ? (
            <span className="chip report" data-report-day="1" title="每周一、三、五提醒：今天要写日报">
              今天要写日报
            </span>
          ) : null}
        </div>
      </header>

      {loadErr && <div className="err-banner">资料读取失败：{loadErr}</div>}

      <main className="desk">
        {/* 左侧栏：工号牌在上、模式入口在下；右侧整块留给白板 */}
        <aside className="side-col">
          {/* 本机资料：横向工号牌 */}
          <section className="panel paper id-card">
            <div className="panel-head">
              <span className="panel-title">工号牌</span>
              <button
                type="button"
                className={"home-help" + (helpOpen ? " on" : "")}
                title="使用帮助：玩法、联机与隐私"
                aria-label="使用帮助"
                onClick={() => setHelpOpen((v) => !v)}
              >
                ?
              </button>
            </div>
            <div className="panel-body id-body">
              <div className="profile-avatar">
                {profile ? (
                  <span
                    aria-label="头像"
                    dangerouslySetInnerHTML={{ __html: avatarSvg(profile.avatar, 4) }}
                  />
                ) : null}
              </div>
              <div className="id-info">
                {editing ? (
                  <div className="nick-edit">
                    <input
                      value={draft}
                      maxLength={10}
                      autoFocus
                      onChange={(e) => setDraft(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void onSaveNick();
                        if (e.key === "Escape") {
                          setEditing(false);
                          setEditErr("");
                        }
                      }}
                      placeholder="1–10 个字符"
                    />
                    <div className="btn-row">
                      <button className="btn wide" type="button" disabled={saving} onClick={() => void onSaveNick()}>
                        {saving ? "保存中…" : "保存"}
                      </button>
                      <button
                        className="btn ghost wide"
                        type="button"
                        disabled={saving}
                        onClick={() => {
                          setEditing(false);
                          setEditErr("");
                        }}
                      >
                        取消
                      </button>
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="profile-nick">{profile ? profile.nick : "读取中…"}</div>
                    <div className="btn-row">
                      <button className="btn wide" type="button" disabled={!profile || saving} onClick={() => void onReroll()}>
                        换一换
                      </button>
                      <button className="btn ghost wide" type="button" disabled={!profile || saving} onClick={onStartEdit}>
                        改昵称
                      </button>
                    </div>
                  </>
                )}
                {editErr && <div className="form-error">{editErr}</div>}
              </div>
            </div>
          </section>
    {/* 模式入口：左侧栏下半，主入口高亮 */}
          <section className="panel dark mode-panel">
            <div className="panel-head">
              <span className="panel-title">模式入口</span>
            </div>
            <div className="panel-body mode-list">
              {MODES.map((m, i) => (
                <button
                  className={"mode" + (m.ready ? " ready" : "") + (m.hero ? " hero" : "")}
                  key={m.name}
                  type="button"
                  disabled={!m.ready || !profile}
                  onClick={() => openMode(m.go)}
                >
                  <span className="mode-no">0{i + 1}</span>
                  <span className="mode-name">{m.name}</span>
                </button>
              ))}
            </div>
          </section>
        </aside>

        {/* 右侧：像素白板（可涂画，本机保存） */}
        <Whiteboard />
      </main>

      {helpOpen ? (
        <div className="home-helpveil" onClick={() => setHelpOpen(false)}>
          <div className="home-helpbox" onClick={(e) => e.stopPropagation()}>
            <div className="lb-helphead">
              <b>工位空袭 · 使用帮助</b>
              <button type="button" className="sd-x" aria-label="关闭" onClick={() => setHelpOpen(false)}>
                ×
              </button>
            </div>
            <div className="lb-helpsec">
              <b>怎么玩</b>
              <p>
                两人（或人机）各布 3 架“士字机”（机头 1 + 机身 3 + 机翼 4 + 尾翼 2 格）。开局第一发落空，随后轮流开炮；
                默认经典制：只有机头能击毁，其他命中只留印记（轻伤 ! / 重伤 O）。结构损伤制（试验）：机头秒杀，机身 −2、机翼/尾翼 −1，机体值 3 归零击毁。先击落对方 3 架者胜。
              </p>
            </div>
            <div className="lb-helpsec">
              <b>模式</b>
              <p>
                人机对战、创建房间会先弹开局设置选规则（人机对战还能选机器人难度）；加入房间弹出房号/地址输入框，确认后直接进房；
                茶水间直接进大厅。房间 6 位房号 + 加密直连，进房先核对“4 个表情 + 6 位数字”安全码。茶水间是无服务器大厅：
                同一 Wi-Fi 自动互相发现，可加密聊天、快捷表情、@ 艾特（任务栏弹出像素消息框）与阅后即焚（点开后倒计时变乱码）。
                跨网段用“手动探测”填对方 IP。
              </p>
            </div>
            <div className="lb-helpsec">
              <b>本机资料与隐私</b>
              <p>
                昵称/头像首次启动随机生成一次并立即保存，之后只读本机资料，只有点“换一换”或手动改昵称才会变。聊天全部走 Noise
                加密通道，内容不落盘（只在内存里，重启即清空）；本机只保存昵称/头像、身份密钥与最近节点地址。
              </p>
              <p>
                存储方式：{storage === "rust" ? "Rust 本机配置目录（profile.json）" : "浏览器 localStorage（预览兜底）"}
                {path ? (
                  <>
                    <br />
                    <code>{path}</code>
                  </>
                ) : null}
              </p>
            </div>
          </div>
        </div>
      ) : null}

      {setup ? (
        <SetupDialog
          kind={setup}
          ruleset={ruleset}
          onChangeRuleset={setRuleset}
          botKind={botKind}
          onChangeBotKind={setBotKind}
          onConfirm={() => void confirmSetup()}
          onCancel={() => {
            if (!dialogBusy) setSetup(null);
          }}
          busy={dialogBusy}
          error={dialogErr}
        />
      ) : null}

      {joinOpen ? (
        <JoinDialog
          onJoin={joinOnlineRoom}
          onCancel={() => {
            setJoinOpen(false);
            setDialogErr("");
          }}
        />
      ) : null}
    </div>
  );
}
