import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { avatarSvg } from "../sprites";
import { fmtTime, safeAvatar } from "./mesh";
import "./popup.css";

interface MentionPayload {
  seq: number;
  id: string;
  from: string;
  nick: string;
  avatar: string;
  text: string;
  ts: number;
}

// 弹窗页调试标记：脚本经 CDP 断言弹窗弹出/关闭时序用
declare global {
  interface Window {
    __MP_SEQ__?: number;
    __MP_CLOSED__?: number;
    __MP_CLOSED_AFTER__?: number | null;
  }
}

/** 弹窗显示多久后自动关闭（与 Rust 侧注释一致）。 */
const AUTO_CLOSE_MS = 6000;

/**
 * 被 @ 时任务栏附近弹出的像素消息框（独立小窗口 `mention-pop`，由 Rust 创建）。
 * 点击任一位置：通知 Rust 关闭弹窗并把主窗口拉到前台；6 秒无操作自动关闭释放内存。
 */
export default function MentionPopup() {
  const [payload, setPayload] = useState<MentionPayload | null>(null);

  // 事件偶发丢失时兜底：轮询当前提醒（本地 IPC，开销极小），seq 变化即刷新
  useEffect(() => {
    const t = window.setInterval(async () => {
      try {
        const p = await invoke<MentionPayload | null>("mention_popup_data");
        if (p) setPayload((cur) => (cur && cur.seq >= p.seq ? cur : p));
      } catch {
        /* 联机已停止：保持现状 */
      }
    }, 400);
    return () => window.clearInterval(t);
  }, []);

  // 调试标记：脚本经 CDP 断言弹出/关闭时序
  useEffect(() => {
    if (payload) window.__MP_SEQ__ = payload.seq;
  }, [payload?.seq]);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    (async () => {
      try {
        // 先挂事件监听，再读当前数据，避免两次提醒之间的空窗
        unlisten = await listen<MentionPayload>("mention:update", (ev) => {
          if (alive) {
            window.__MP_SEQ__ = ev.payload.seq;
            setPayload(ev.payload);
          }
        });
      } catch {
        /* 事件不可用：退化为只靠轮询 */
      }
      try {
        const p = await invoke<MentionPayload | null>("mention_popup_data");
        if (alive && p) setPayload((cur) => (cur && cur.seq >= p.seq ? cur : p));
      } catch {
        /* 主窗口已停止联机：保持空状态，自动关闭 */
      }
    })();
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  const seq = payload?.seq ?? 0;
  // 每次新提醒（seq 变化）都重新计时；倒计时归零通知 Rust 隐藏弹窗窗口
  useEffect(() => {
    if (!seq) return;
    const receivedAt = Date.now();
    const t = window.setTimeout(() => {
      window.__MP_CLOSED__ = seq;
      window.__MP_CLOSED_AFTER__ = Date.now() - receivedAt;
      void invoke("mention_popup_close", { seq }).catch(() => {});
    }, AUTO_CLOSE_MS);
    return () => window.clearTimeout(t);
  }, [seq]);

  const onClick = () => {
    window.__MP_CLOSED__ = seq;
    void invoke("mention_popup_click").catch(() => {});
  };

  return (
    <div className="mp-root" role="button" tabIndex={0} title="点击查看" onClick={onClick}>
      {payload ? (
        <div className="mp-box" key={payload.seq}>
          <div
            className="mp-ava"
            aria-label="发消息的人头像"
            dangerouslySetInnerHTML={{ __html: avatarSvg(safeAvatar(payload.avatar), 3) }}
          />
          <div className="mp-info">
            <div className="mp-head">
              <b>茶水间 · 有人 @ 你</b>
              <em>{fmtTime(payload.ts)}</em>
            </div>
            <div className="mp-line">
              <span className="mp-at">@{payload.nick}</span> 艾特了你
            </div>
            <div className="mp-text">{payload.text}</div>
          </div>
          <div className="mp-foot">
            <span>点击查看</span>
            <span>6 秒后自动关闭</span>
          </div>
          <div className="mp-bar">
            <i key={payload.seq} />
          </div>
        </div>
      ) : (
        <div className="mp-box mp-empty">
          <div className="mp-line">工位空袭 · 茶水间</div>
          <div className="mp-text">正在读取 @ 提醒…</div>
        </div>
      )}
    </div>
  );
}
