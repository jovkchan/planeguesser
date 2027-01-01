import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { inTauri, type Profile } from "../profile";
import type { Ruleset } from "./api";
import { BurnRow, ChatAvatar, ChatRow, useBurnDesk } from "./ChatKit";
import MentionInput from "./MentionInput";
import SetupDialog from "./SetupDialog";
import JoinDialog from "./JoinDialog";
import {
  BURN_SECS,
  EMOTES,
  TTL_UNREAD,
  errText,
  meshClearPeers,
  meshPoll,
  meshProbe,
  meshRefresh,
  meshScanNow,
  meshSendBurn,
  meshSendChat,
  meshSetStealth,
  meshStart,
  meshStop,
  roomCreate,
  roomJoin,
  type LobbyEvent,
  type MeshPoll,
  type RoomPoll,
  type Tl,
} from "./mesh";

interface LobbyScreenProps {
  profile: Profile;
  ruleset: Ruleset;
  /** 返回主页（会先停掉大厅与后台发现线程）。 */
  onExit: () => void;
  /** 房间创建 / 加入成功，切到联机对局画面（大厅保持运行）。 */
  onEnterRoom: (poll: RoomPoll) => void;
}

interface Toast {
  text: string;
  bad: boolean;
}

function shortId(id: string | undefined | null): string {
  return id ? id.slice(0, 8) : "—";
}

export default function LobbyScreen({ profile, ruleset, onExit, onEnterRoom }: LobbyScreenProps) {
  const [mesh, setMesh] = useState<MeshPoll | null>(null);
  const [started, setStarted] = useState(false);
  const [bootErr, setBootErr] = useState("");
  const [toast, setToast] = useState<Toast | null>(null);
  const [busy, setBusy] = useState(false);
  const [chatText, setChatText] = useState("");
  const [burnMode, setBurnMode] = useState(false);
  const [burnSecs, setBurnSecs] = useState<number>(5);
  const [probeAddr, setProbeAddr] = useState("");
  const [probeCode, setProbeCode] = useState("");
  /** 茶水间里再开房时也先弹规则选择（与主页“创建房间”一致）。 */
  const [setupOpen, setSetupOpen] = useState(false);
  const [joinOpen, setJoinOpen] = useState(false);
  const [createErr, setCreateErr] = useState("");
  const [helpOpen, setHelpOpen] = useState(false);
  const [roomRuleset, setRoomRuleset] = useState<Ruleset>(ruleset);

  // 1280×720 设计稿等比缩放（与对局画面一致）
  const [scale, setScale] = useState(1);
  useEffect(() => {
    const fit = () => setScale(Math.min(window.innerWidth / 1280, window.innerHeight / 720));
    fit();
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, []);

  const toastTimer = useRef<number | null>(null);
  const absorbRef = useRef<(p: MeshPoll) => void>(() => {});
  const tlRef = useRef<HTMLDivElement | null>(null);

  const say = (text: string, bad = false) => {
    setToast({ text, bad });
    if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), bad ? 4200 : 2800);
  };
  useEffect(
    () => () => {
      if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    },
    [],
  );

  const handleEvent = (ev: LobbyEvent) => {
    switch (ev.kind) {
      case "peer_online":
        say(`${ev.nick} 上线了`);
        break;
      case "peer_offline":
        say(`${ev.nick} 离线了`);
        break;
      case "burn":
        if (!ev.mine) say("收到一条阅后即焚消息 🔒");
        break;
      case "burn_burnt":
      case "burn_expired":
        if (ev.kind === "burn_expired") say("有一条阅后即焚未被查看，已过期销毁");
        break;
      case "mention":
        say(`${ev.nick} @了你：${ev.text}`);
        break;
      default:
        break;
    }
  };

  absorbRef.current = (p: MeshPoll) => {
    setMesh(p);
    for (const ev of p.events) handleEvent(ev);
  };

  // 启动大厅（幂等：从房间返回时沿用同一个大厅）
  useEffect(() => {
    let cancelled = false;
    if (!inTauri()) {
      setBootErr("茶水间需要在 Windows 桌面端运行（局域网发现与加密大厅在 Rust 侧）。");
      return;
    }
    (async () => {
      try {
        const p = await meshStart(profile.nick, profile.avatar);
        if (cancelled) return;
        absorbRef.current(p);
        setStarted(true);
      } catch (e) {
        if (!cancelled) setBootErr(errText(e));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [profile.nick, profile.avatar]);

  // 轮询大厅快照（300ms）：时间线、在线名单、房间卡片
  useEffect(() => {
    if (!started) return;
    let cancelled = false;
    const tick = async () => {
      try {
        const p = await meshPoll();
        if (!cancelled) absorbRef.current(p);
      } catch {
        /* 瞬时错误忽略，下一轮再取 */
      }
    };
    const t = window.setInterval(() => void tick(), 300);
    void tick();
    return () => {
      cancelled = true;
      window.clearInterval(t);
    };
  }, [started]);

  /** 弹窗内建房：失败抛给弹窗显示，不关弹窗。 */
  const createFromDialog = async (rs: Ruleset) => {
    if (busy) return;
    setBusy(true);
    setCreateErr("");
    try {
      const poll = await roomCreate(rs);
      setSetupOpen(false);
      onEnterRoom(poll);
    } catch (e) {
      setCreateErr(errText(e));
      setBusy(false);
    }
  };

  /** 弹窗内加房：失败抛给弹窗显示。 */
  const joinFromDialog = async (code: string, addr: string) => {
    const poll = await roomJoin(code, addr ? addr : null);
    setJoinOpen(false);
    onEnterRoom(poll);
  };

  /** 时间线房间卡片上的“加入”。 */
  const joinRoom = async (codeRaw: string) => {
    const code = codeRaw.trim();
    if (!/^\d{6}$/.test(code)) {
      say("房号必须是 6 位数字", true);
      return;
    }
    if (busy) return;
    setBusy(true);
    try {
      const poll = await roomJoin(code, null);
      onEnterRoom(poll);
    } catch (e) {
      say(errText(e), true);
      setBusy(false);
    }
  };

  const send = async (kind: "text" | "emote", raw: string, burn: boolean): Promise<boolean> => {
    const text = raw.trim();
    if (!text) return false;
    try {
      const m = burn ? await meshSendBurn(kind, text, burnSecs, TTL_UNREAD) : await meshSendChat(kind, text);
      absorbRef.current(m);
      return true;
    } catch (e) {
      say(errText(e), true);
      return false;
    }
  };

  const onSendInput = async () => {
    const ok = await send("text", chatText, burnMode);
    if (ok) setChatText("");
  };

  const withBusy = async (fn: () => Promise<MeshPoll>, okMsg?: string) => {
    if (busy) return;
    setBusy(true);
    try {
      const m = await fn();
      absorbRef.current(m);
      if (okMsg) say(okMsg);
    } catch (e) {
      say(errText(e), true);
    } finally {
      setBusy(false);
    }
  };

  const leaveToMenu = async () => {
    try {
      await meshStop();
    } catch {
      /* 已停止也直接回主页 */
    }
    onExit();
  };

  const probe = async () => {
    const addr = probeAddr.trim();
    const code = probeCode.trim();
    if (!addr) {
      say("先填对方 IP（或 IP:端口）", true);
      return;
    }
    if (code && !/^\d{6}$/.test(code)) {
      say("房号必须是 6 位数字", true);
      return;
    }
    if (busy) return;
    setBusy(true);
    try {
      const m = await meshProbe(addr, code || null);
      absorbRef.current(m);
      say(code ? `已发出带房号 ${code} 的探测，对方在线并开房时会回应` : "已发出探测，对方在线时几秒内会出现在名单里");
    } catch (e) {
      say(errText(e), true);
    } finally {
      setBusy(false);
    }
  };

  const timeline: Tl[] = useMemo(() => mesh?.timeline ?? [], [mesh]);
  const roster = mesh?.roster ?? [];
  const myId = mesh?.my_node_id ?? "";
  const running = !!mesh?.running;
  const desk = useBurnDesk(timeline, (m) => say(m, true));

  // 新消息到达时滚到底部
  const tlLen = timeline.length;
  useEffect(() => {
    const el = tlRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [tlLen]);

  const fitStyle = { transform: `translate(-50%, -50%) scale(${scale})` } as CSSProperties;
  const burnLabel = burnMode ? "阅后即焚" : "";

  return (
    <div className="gs-root">
      <div className="gs lb" style={fitStyle}>
        <header className="lb-head">
          <div className="lb-title">
            茶水间
            <button
              type="button"
              className={"lb-help" + (helpOpen ? " on" : "")}
              title="使用帮助：发现、跨网段、安全码与隐私"
              aria-label="使用帮助"
              onClick={() => setHelpOpen((v) => !v)}
            >
              ?
            </button>
          </div>
          <div className="lb-me">
            <ChatAvatar avatar={profile.avatar} size={34} />
            <div className="lb-me-info">
              <b>{profile.nick}</b>
              <span>
                节点 {shortId(mesh?.my_node_id)} · 指纹 {mesh?.my_fp4 || "—"} · 大厅端口 {mesh?.my_port || "—"}
              </span>
            </div>
            <span className={"lb-dot" + (running ? " on" : "")}>{running ? (mesh?.stealth ? "隐身" : "在线") : "未启动"}</span>
          </div>
          <div className="lb-actions">
            <button
              type="button"
              className="lb-btn add"
              disabled={!running || busy}
              title="加入房间：输入 6 位房号（可选房主 IP:端口）"
              onClick={() => setJoinOpen(true)}
            >
              加入房间
            </button>
            <button
              type="button"
              className="lb-btn add lb-create"
              disabled={!running || busy}
              title="创建房间：选规则后得到 6 位房号"
              onClick={() => {
                setCreateErr("");
                setSetupOpen(true);
              }}
            >
              创建房间
            </button>
            <button
              type="button"
              className={"lb-btn" + (mesh?.stealth ? " on" : "")}
              disabled={!running || busy}
              title="开启后不在大厅回应发现广播、不向别人展示自己（已建立的连接保持）"
              onClick={() => void withBusy(() => meshSetStealth(!mesh?.stealth), mesh?.stealth ? "已关闭隐身" : "已开启隐身：不回应发现广播")}
            >
              隐身 {mesh?.stealth ? "开" : "关"}
            </button>
            <button
              type="button"
              className="lb-btn"
              disabled={!running || busy}
              title="让发现引擎立刻重发一轮公告并重探缓存的同事"
              onClick={() => void withBusy(meshRefresh, "已刷新发现公告")}
            >
              刷新
            </button>
            <button
              type="button"
              className="lb-btn"
              disabled={!running || busy}
              title="按本机网卡地址推导网段并主动探测（限 256 个地址）"
              onClick={() => void withBusy(meshScanNow, "已开始扫描本机网段…")}
            >
              扫描网段
            </button>
            <button
              type="button"
              className="lb-btn"
              disabled={!running || busy}
              title="清空本机缓存的最近节点地址（不影响已建立的连接）"
              onClick={() => void withBusy(meshClearPeers, "已清除最近节点缓存")}
            >
              清缓存
            </button>
            <button type="button" className="lb-back" onClick={() => void leaveToMenu()}>
              返回主页
            </button>
          </div>
        </header>

        {bootErr ? (
          <div className="lb-fatal">
            <b>茶水间启动失败：</b>
            {bootErr}
            <button type="button" className="lb-back" onClick={onExit}>
              返回主页
            </button>
          </div>
        ) : (
          <div className="lb-grid">
            {/* ===== 左：在线同事 + 手动探测 + 排查 ===== */}
            <aside className="lb-col lb-left">
              <div className="lb-panel grow">
                <div className="lb-panel-head">
                  在线同事 <span>{roster.length} 人</span>
                </div>
                <div className="lb-roster">
                  {roster.length === 0 ? (
                    <div className="lb-empty small">
                      {running
                        ? "还没发现同事。同一个 Wi-Fi 会自动互相发现；搜不到点左上角 ? 看帮助。"
                        : "正在启动大厅…"}
                    </div>
                  ) : (
                    roster.map((p) => (
                      <div className="lb-peer" key={p.node_id}>
                        <ChatAvatar avatar={p.avatar} size={34} />
                        <div className="lb-peer-info">
                          <b>
                            {p.nick} <em>{p.fp4}</em>
                          </b>
                          <span>安全码 {p.safety}</span>
                          <span className="lb-peer-addr">
                            {p.ip} · 大厅 {p.ws_port}
                          </span>
                        </div>
                      </div>
                    ))
                  )}
                </div>
              </div>

              <div className="lb-panel">
                <div className="lb-panel-head">
                  手动探测 <span>跨网段 / 搜不到人</span>
                </div>
                <div className="lb-probe-row">
                  <input
                    className="lb-input"
                    placeholder="对方 IP 或 IP:端口"
                    spellCheck={false}
                    value={probeAddr}
                    onChange={(e) => setProbeAddr(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void probe();
                    }}
                  />
                  <input
                    className="lb-input tiny"
                    placeholder="房号(可选)"
                    maxLength={6}
                    value={probeCode}
                    onChange={(e) => setProbeCode(e.target.value.replace(/\D/g, ""))}
                  />
                  <button
                    type="button"
                    className="lb-mini"
                    disabled={!running || busy}
                    onClick={() => void probe()}
                  >
                    探测
                  </button>
                </div>
              </div>
            </aside>

            {/* ===== 中：公共时间线 + 输入 ===== */}
            <section className="lb-col lb-mid">
              <div className="lb-mid-main">
                <div className="lb-mid-head">
                  公共时间线
                </div>
                <div className="lb-timeline" ref={tlRef}>
                {timeline.length === 0 ? (
                  <div className="lb-empty">
                    {running ? "还没有消息。发一句“摸鱼”打个招呼，或者等同事上线。" : "大厅启动中…"}
                  </div>
                ) : (
                  timeline.map((tl) =>
                    tl.type === "chat" ? (
                      tl.item.kind === "system" ? null : (
                        <ChatRow
                          key={tl.item.id}
                          item={tl.item}
                          mine={!!myId && tl.item.from === myId}
                          myNick={profile.nick}
                          joinBusy={busy}
                          onJoinRoom={(code) => void joinRoom(code)}
                        />
                      )
                    ) : (
                      <BurnRow key={tl.stub.id} stub={tl.stub} desk={desk} />
                    ),
                  )
                )}
                </div>
              </div>
              <div className={"lb-composer" + (burnMode ? " burning" : "")}>
                <div className="lb-comp-row">
                  <button
                    type="button"
                    className={"lb-mode" + (!burnMode ? " on" : "")}
                    onClick={() => setBurnMode(false)}
                  >
                    普通消息
                  </button>
                  <button
                    type="button"
                    className={"lb-mode burn" + (burnMode ? " on" : "")}
                    onClick={() => setBurnMode(true)}
                    title="发送阅后即焚：对方点开后原文只显示 burn_secs 秒，倒计时归零变乱码"
                  >
                    🔥 阅后即焚
                  </button>
                  {burnMode ? (
                    <span className="lb-secs">
                      点开后
                      {BURN_SECS.map((s) => (
                        <button
                          key={s}
                          type="button"
                          className={"lb-sec" + (burnSecs === s ? " on" : "")}
                          onClick={() => setBurnSecs(s)}
                        >
                          {s} 秒
                        </button>
                      ))}
                      变乱码 · 未读保留 1 小时
                    </span>
                  ) : (
                    <span className="lb-hint">
                      {burnLabel ? "阅后即焚已开启（表情按此发送）" : "输入 @ 艾特在线同事"}
                    </span>
                  )}
                </div>
                <div className="lb-comp-row">
                  <MentionInput
                    className="lb-input"
                    value={chatText}
                    maxLength={200}
                    spellCheck={false}
                    peers={roster}
                    placeholder={
                      burnMode
                        ? "写一条阅后即焚…（Enter 发送）"
                        : "说点什么…（@ 艾特别人，Enter 发送）"
                    }
                    onChange={(v) => setChatText(v)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        void onSendInput();
                      }
                    }}
                  />
                  <div className="lb-emotes">
                    {EMOTES.map((e) => (
                      <button
                        key={e.label}
                        type="button"
                        disabled={!running}
                        title={`发送快捷表情 ${e.label}${burnMode ? "（阅后即焚）" : ""}`}
                        onClick={() => void send("emote", e.text, burnMode)}
                      >
                        [{e.label}]
                      </button>
                    ))}
                  </div>
                  <button
                    type="button"
                    className="lb-send"
                    disabled={!running || !chatText.trim()}
                    onClick={() => void onSendInput()}
                  >
                    {burnMode ? "焚 🔥" : "发送 ▶"}
                  </button>
                </div>
              </div>
            </section>

          </div>
        )}

        {setupOpen ? (
          <SetupDialog
            kind="room"
            ruleset={roomRuleset}
            onChangeRuleset={setRoomRuleset}
            onConfirm={() => void createFromDialog(roomRuleset)}
            onCancel={() => {
              if (!busy) setSetupOpen(false);
            }}
            busy={busy}
            error={createErr}
          />
        ) : null}
        {joinOpen ? <JoinDialog onJoin={joinFromDialog} onCancel={() => setJoinOpen(false)} /> : null}
        {helpOpen ? (
          <div className="lb-helpveil" onClick={() => setHelpOpen(false)}>
            <div className="lb-helpbox" onClick={(e) => e.stopPropagation()}>
              <div className="lb-helphead">
                <b>茶水间 · 使用帮助</b>
                <button type="button" className="sd-x" aria-label="关闭" onClick={() => setHelpOpen(false)}>
                  ×
                </button>
              </div>
              <div className="lb-helpsec">
                <b>在线与发现</b>
                <p>
                  无服务器大厅：同一 Wi-Fi / 局域网里打开本软件的人会自动互相拨号。发现通道{" "}
                  <code>{mesh?.lan_hint || "—"}</code>；防火墙需放行 UDP 47800 与本程序。
                </p>
              </div>
              <div className="lb-helpsec">
                <b>搜不到人 / 跨网段</b>
                <p>
                  隐身开启时不回应发现广播；本机只按自己的网卡推导网段（上限 256 个地址）。公司 Wi-Fi 跨网段时：把对方
                  IP 填进“手动探测”（只填 IP 探大厅，带房号探房间），或让对方把“房主 IP:房间端口”发给你再直接加入。
                </p>
              </div>
              <div className="lb-helpsec">
                <b>房间与安全码</b>
                <p>
                  创建房间先选本局规则（结构损伤制 / 经典制），2 人即可开局；房主是主机（对局判定在本机），加入者只拿到公开视野。进房后核对“4
                  个表情 + 6 位数字”安全码，两端一致才对上人；房号错 = 握手失败。房主关闭房间或对手离开会提示并回到大厅。
                </p>
              </div>
              <div className="lb-helpsec">
                <b>隐私与阅后即焚</b>
                <p>
                  聊天全部走 Noise 加密通道，内容不落盘（只在内存里，重启即清空）；本机只保存昵称/头像、身份密钥与最近节点地址。
                  阅后即焚：对方点开后原文只显示所选秒数，倒计时归零变乱码；发送方看不到自己发出的原文，只等对方回执；未读保留 1 小时。
                </p>
              </div>
            </div>
          </div>
        ) : null}
        {toast ? <div className={"lb-toast" + (toast.bad ? " bad" : "")}>{toast.text}</div> : null}
      </div>
    </div>
  );
}
