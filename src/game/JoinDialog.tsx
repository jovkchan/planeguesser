import { useEffect, useState } from "react";

interface JoinDialogProps {
  /** 点击“加入”时调用；失败请抛出 Error（消息直接显示在弹窗里）。 */
  onJoin: (code: string, addr: string) => Promise<void>;
  onCancel: () => void;
}

/** 加入房间独立弹窗：6 位房号 + 可选房主 IP:端口。主页与茶水间共用。 */
export default function JoinDialog({ onJoin, onCancel }: JoinDialogProps) {
  const [code, setCode] = useState("");
  const [addr, setAddr] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onCancel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  const submit = async () => {
    if (busy) return;
    if (!/^\d{6}$/.test(code)) {
      setErr("房号必须是 6 位数字");
      return;
    }
    setBusy(true);
    setErr("");
    try {
      await onJoin(code, addr.trim());
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
      setBusy(false);
    }
  };

  return (
    <div
      className="setup-veil"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onCancel();
      }}
    >
      <div className="setup-dialog join-dialog" role="dialog" aria-modal="true" aria-label="加入房间">
        <div className="sd-head">
          <b>加入房间</b>
          <button type="button" className="sd-x" aria-label="关闭" disabled={busy} onClick={onCancel}>
            ×
          </button>
        </div>

        <div className="sd-field">
          <span>房号</span>
          <div
            className="sd-otp"
            onClick={(e) => {
              const input = e.currentTarget.querySelector("input");
              input?.focus();
            }}
          >
            {[0, 1, 2, 3, 4, 5].map((i) => {
              const ch = code[i] ?? "";
              const active = i === code.length && code.length < 6;
              return (
                <span
                  key={i}
                  className={"otp-cell" + (ch ? " filled" : "") + (active ? " active" : "")}
                  aria-hidden="true"
                >
                  {ch || (active ? <i className="otp-caret" /> : null)}
                </span>
              );
            })}
            <input
              className="sd-input sd-otp-input"
              inputMode="numeric"
              maxLength={6}
              value={code}
              autoFocus
              aria-label="6 位房号"
              autoComplete="off"
              spellCheck={false}
              onChange={(e) => {
                setCode(e.target.value.replace(/\D/g, "").slice(0, 6));
                if (err) setErr("");
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") void submit();
              }}
            />
          </div>
        </div>
        <div className="sd-field">
          <span>地址</span>
          <input
            className="sd-input"
            spellCheck={false}
            placeholder="房主 IP:端口（可选）"
            value={addr}
            onChange={(e) => setAddr(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void submit();
            }}
          />
        </div>

        {err ? <div className="sd-err">{err}</div> : null}

        <div className="sd-foot">
          <button type="button" className="btn ghost sd-btn" disabled={busy} onClick={onCancel}>
            取消
          </button>
          <button type="button" className="btn sd-btn" disabled={busy || code.length !== 6} onClick={() => void submit()}>
            {busy ? "正在加入…" : "加入 →"}
          </button>
        </div>
      </div>
    </div>
  );
}
