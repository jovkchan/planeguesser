import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { avatarSvg } from "../sprites";
import {
  emoteLabel,
  errText,
  fmtTime,
  garble,
  mentionsMe,
  meshBurnDone,
  meshOpenBurn,
  safeAvatar,
  type BurnStub,
  type ChatItem,
  type Tl,
} from "./mesh";

// ================================================================ 阅后即焚本地状态机
//
// 与 gws-mesh lobby.rs 的 stub 状态对应，但多了“本机时钟”这一层：
//   locked   （对方视角）还没点开，显示锁定按钮
//   reading  （对方视角）已点开，原文只在本机内存里，按 burn_secs 倒计时；归零后本机调用 burn_done
//   pending  （自己视角）已发送，等待对方点开；对方回执后变成 viewed
//   viewed   （自己视角）对方已读，开始倒计时；归零后同样调用 burn_done（后端幂等）
//   burning  倒计时已归零、等待后端把 stub 置为 burnt 的短暂过渡，显示乱码
//   burnt    已焚毁，只显示乱码
//   expired  未读过期，只显示乱码

export type BurnPhase = "locked" | "reading" | "burning" | "pending" | "viewed" | "burnt" | "expired";

export interface BurnInfo {
  phase: BurnPhase;
  /** 正在阅读的原文（只有对方点开且尚未烧毁时非空）。 */
  text: string | null;
  /** 倒计时剩余毫秒（reading / viewed 时有效）。 */
  remain: number;
  /** 倒计时总毫秒。 */
  total: number;
  /** 显示用剩余秒数（向上取整）。 */
  secs: number;
  garble: string;
}

export interface BurnDesk {
  open: (stub: BurnStub) => void;
  info: (stub: BurnStub) => BurnInfo;
}

export function useBurnDesk(timeline: Tl[], onErr?: (msg: string) => void): BurnDesk {
  const [opened, setOpened] = useState<Record<string, { text: string; at: number }>>({});
  const [now, setNow] = useState(() => Date.now());
  const viewedAt = useRef<Record<string, number>>({});
  const missingSince = useRef<Record<string, number>>({});
  const opening = useRef<Record<string, boolean>>({});
  const doneSent = useRef<Record<string, boolean>>({});
  const errRef = useRef(onErr);
  errRef.current = onErr;

  const stubs = useMemo(
    () => timeline.flatMap((t) => (t.type === "burn" ? [t.stub] : [])),
    [timeline],
  );
  const hasCountdown = stubs.some((s) => s.state === "revealed" || s.state === "viewed");

  // 有倒计时时每 150ms 走一次表，驱动秒数与烧蚀条
  useEffect(() => {
    if (!hasCountdown) return;
    const t = window.setInterval(() => setNow(Date.now()), 150);
    return () => window.clearInterval(t);
  }, [hasCountdown]);

  // 倒计时归零 → 通知后端彻底销毁（后端幂等；结果里的快照由下一轮轮询带回）
  useEffect(() => {
    const t = Date.now();
    const finish: string[] = [];
    for (const s of stubs) {
      if (s.state === "viewed") {
        if (viewedAt.current[s.id] === undefined) viewedAt.current[s.id] = t;
        if (t >= viewedAt.current[s.id] + s.burn_secs * 1000) finish.push(s.id);
      } else if (s.state === "revealed") {
        const o = opened[s.id];
        if (o) {
          if (t >= o.at + s.burn_secs * 1000) finish.push(s.id);
        } else if (!opening.current[s.id]) {
          // 原文只存在界面内存里；界面重挂后拿不到原文，宽限 800ms 后直接收尾
          const since = missingSince.current[s.id] ?? (missingSince.current[s.id] = t);
          if (t - since > 800) finish.push(s.id);
        }
      }
    }
    for (const id of finish) {
      if (doneSent.current[id]) continue;
      doneSent.current[id] = true;
      void meshBurnDone(id).catch(() => {
        /* 大厅已停止：忽略 */
      });
    }
  }, [stubs, now, opened]);

  const open = (stub: BurnStub) => {
    if (stub.mine || stub.state !== "locked" || opening.current[stub.id]) return;
    opening.current[stub.id] = true;
    meshOpenBurn(stub.id)
      .then((text) => {
        const at = Date.now();
        setOpened((prev) => ({ ...prev, [stub.id]: { text, at } }));
        setNow(at);
      })
      .catch((e: unknown) => {
        errRef.current?.(errText(e));
      })
      .finally(() => {
        opening.current[stub.id] = false;
      });
  };

  const info = (stub: BurnStub): BurnInfo => {
    const total = Math.max(1, stub.burn_secs) * 1000;
    const g = garble(stub.id);
    const clamp = (remain: number) => Math.max(0, Math.min(total, remain));
    const pack = (phase: BurnPhase, text: string | null, remain: number): BurnInfo => {
      const r = phase === "reading" || phase === "viewed" ? clamp(remain) : 0;
      return { phase, text, remain: r, total, secs: Math.ceil(r / 1000), garble: g };
    };
    if (stub.mine) {
      switch (stub.state) {
        case "pending":
          return pack("pending", null, total);
        case "viewed": {
          const at = viewedAt.current[stub.id] ?? Date.now();
          const remain = at + total - now;
          return remain > 0 ? pack("viewed", null, remain) : pack("burning", null, 0);
        }
        case "expired":
          return pack("expired", null, 0);
        default:
          return pack("burnt", null, 0);
      }
    }
    switch (stub.state) {
      case "locked":
        return pack("locked", null, total);
      case "revealed": {
        const o = opened[stub.id];
        if (!o) return pack("burning", null, 0);
        const remain = o.at + total - now;
        return remain > 0 ? pack("reading", o.text, remain) : pack("burning", null, 0);
      }
      case "expired":
        return pack("expired", null, 0);
      default:
        return pack("burnt", null, 0);
    }
  };

  return { open, info };
}

// ================================================================ 展示组件

export function ChatAvatar({ avatar, size = 30 }: { avatar: string; size?: number }) {
  return (
    <span
      className="chat-ava"
      style={{ width: size, height: size }}
      aria-hidden="true"
      dangerouslySetInnerHTML={{ __html: avatarSvg(safeAvatar(avatar), 2) }}
    />
  );
}

/** 一条普通聊天 / 快捷表情气泡。 */
export function ChatRow({
  item,
  mine,
  myNick,
  onJoinRoom,
  joinBusy,
}: {
  item: ChatItem;
  mine: boolean;
  /** 本机昵称：收到 @我 的普通文本时高亮该条并标“@了你”。 */
  myNick?: string;
  onJoinRoom?: (code: string) => void;
  joinBusy?: boolean;
}) {
  if (item.kind === "room") {
    const parts = item.text.split(":");
    const [code, , players, capacity, ruleset, hostReady, guestReady] = parts;
    const hostReadyFlag = hostReady === "1";
    const guestReadyFlag = guestReady === "1";
    const bothReady = hostReadyFlag && guestReadyFlag;
    return (
      <div className={"chat-row sys" + (mine ? " mine" : "")}>
        <div className="chat-line">
          <ChatAvatar avatar={item.avatar} size={24} />
          <span className="chat-meta">
            {mine ? "你" : item.nick} 发了一张房间卡片 · {fmtTime(item.ts)}
          </span>
        </div>
        <div className="chat-bubble roomcard">
          <span className="rc-code">{code}</span>
          <span className="rc-meta">
            {players}/{capacity} 人 · {ruleset === "classic" ? "经典制" : "结构损伤制"}
          </span>
          <span className={"rc-ready" + (bothReady ? " both" : hostReadyFlag || guestReadyFlag ? " one" : "")}>
            {bothReady ? "双方已准备" : hostReadyFlag ? "房主已准备" : guestReadyFlag ? "客方已准备" : "等待准备"}
          </span>
          {mine ? (
            <span className="rc-tag">本机房间</span>
          ) : bothReady ? (
            <span className="rc-tag full">双方已就绪 · 准备开战</span>
          ) : Number(players) < Number(capacity) && onJoinRoom ? (
            <button type="button" className="rc-join" disabled={joinBusy} onClick={() => onJoinRoom(code)}>
              加入
            </button>
          ) : (
            <span className="rc-tag full">已满 / 对局中</span>
          )}
        </div>
      </div>
    );
  }
  const emote = item.kind === "emote" ? emoteLabel(item.text) : null;
  const hitMe = !mine && item.kind === "text" && !!myNick && mentionsMe(item.text, myNick);
  return (
    <div className={"chat-row" + (mine ? " mine" : "") + (hitMe ? " mention-me" : "")}>
      <div className="chat-line">
        <ChatAvatar avatar={item.avatar} size={26} />
        <span className="chat-meta">
          {mine ? "你" : item.nick} · {fmtTime(item.ts)}
        </span>
        {hitMe ? <span className="mention-tag">@了你</span> : null}
      </div>
      <div className={"chat-bubble" + (emote ? " emote" : "")}>
        {emote ? <span className="emote-label">[{emote}]</span> : <span className="chat-text">{item.text}</span>}
      </div>
    </div>
  );
}

/** 阅后即焚气泡：按本地状态机显示锁定 / 倒计时 / 烧蚀条 / 乱码。 */
export function BurnRow({ stub, desk }: { stub: BurnStub; desk: BurnDesk }) {
  const info = desk.info(stub);
  const ratio = Math.max(0, Math.min(1, info.remain / info.total));
  const emote = stub.kind === "emote" ? emoteLabel(info.text ?? "") : null;
  const who = stub.mine ? "你" : stub.nick;
  let body: ReactNode;
  switch (info.phase) {
    case "locked":
      body = (
        <button
          type="button"
          className="burn-open"
          title="点开后原文只显示在屏幕上，倒计时结束立即变成乱码"
          onClick={() => desk.open(stub)}
        >
          <span className="burn-ico">🔒</span> 阅后即焚 · 点开后 {stub.burn_secs} 秒变乱码
        </button>
      );
      break;
    case "pending":
      body = (
        <>
          <div className="burn-state">已发送 · 等待对方点开</div>
          <div className="burn-sub">对方点开后 {stub.burn_secs} 秒焚毁 · 未读保留 1 小时</div>
        </>
      );
      break;
    case "viewed":
      body = (
        <>
          <div className="burn-state">
            <span className="burn-ico">🔥</span> 对方已读 · {info.secs} 秒后焚毁
          </div>
          <div className="burn-bar">
            <i style={{ width: `${ratio * 100}%` }} />
          </div>
        </>
      );
      break;
    case "reading":
      body = (
        <>
          <div className={"burn-text" + (emote ? " emote-label" : "")}>
            {emote ? `[${emote}]` : info.text}
          </div>
          <div className="burn-state">
            <span className="burn-ico">🔥</span> {info.secs} 秒后变乱码
          </div>
          <div className="burn-bar">
            <i style={{ width: `${ratio * 100}%` }} />
          </div>
        </>
      );
      break;
    case "burning":
    case "burnt":
      body = (
        <>
          <div className="burn-garble">{info.garble}</div>
          <div className="burn-sub">{info.phase === "burning" ? "正在焚毁…" : "已焚毁 · 只剩乱码"}</div>
        </>
      );
      break;
    case "expired":
      body = (
        <>
          <div className="burn-garble">{info.garble}</div>
          <div className="burn-sub">未被查看 · 已过期销毁</div>
        </>
      );
      break;
  }
  return (
    <div className={"chat-row burn" + (stub.mine ? " mine" : "")}>
      <div className="chat-line">
        <ChatAvatar avatar={stub.avatar} size={26} />
        <span className="chat-meta">
          {who} · 阅后即焚 · {fmtTime(stub.ts)}
        </span>
      </div>
      <div className={"chat-bubble burn-bubble " + info.phase}>{body}</div>
    </div>
  );
}
