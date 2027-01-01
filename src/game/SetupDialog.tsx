import { useEffect } from "react";
import type { BotKind, Ruleset } from "./api";

/** 开局设置弹窗：人机对战（规则 + 机器人）或创建房间（只选规则）。 */
export type SetupKind = "solo" | "room";

interface SetupDialogProps {
  kind: SetupKind;
  ruleset: Ruleset;
  onChangeRuleset: (r: Ruleset) => void;
  /** 仅人机对战需要 */
  botKind?: BotKind;
  onChangeBotKind?: (b: BotKind) => void;
  onConfirm: () => void;
  onCancel: () => void;
  busy?: boolean;
  /** 建房失败时的错误提示（显示在弹窗内，不关闭弹窗）。 */
  error?: string | null;
}

const RULESET_DESC: Record<Ruleset, string> = {
  structural: "试验玩法：机头秒杀；机身 −2、机翼/尾翼 −1，机体值归零即击毁；大招门槛 24 分、上限 36。计分：轻伤 +1 / 重伤 +2 / 击毁 +10；被命中方不得分。",
  classic: "默认玩法：只有机头能击毁，其他命中只留印记；大招门槛 36 分、上限 66。计分：轻伤 +1 / 重伤 +2 / 击毁 +10；被命中方不得分。",
};

const BOT_DESC: Record<BotKind, string> = {
  chase: "命中后优先追打周围 8 格；积分够了会放人间大炮。",
  blind: "在没打过的格子里随机选，不放人间大炮。",
  sharp: "只凭公开印记推断机头概率最高的格；积分够了会放人间大炮。",
};

export default function SetupDialog({
  kind,
  ruleset,
  onChangeRuleset,
  botKind,
  onChangeBotKind,
  onConfirm,
  onCancel,
  busy,
  error,
}: SetupDialogProps) {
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

  return (
    <div
      className="setup-veil"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onCancel();
      }}
    >
      <div className={"setup-dialog " + kind} role="dialog" aria-modal="true" aria-label="开局设置">
        <div className="sd-head">
          <b>{kind === "solo" ? "人机对战 · 开局设置" : "创建房间 · 开局设置"}</b>
          <button type="button" className="sd-x" aria-label="关闭" onClick={onCancel}>
            ×
          </button>
        </div>

        <div className="sd-sec">
          <span>规则</span>
          <div className="sd-segs">
            <button
              type="button"
              className={"seg" + (ruleset === "classic" ? " on" : "")}
              onClick={() => onChangeRuleset("classic")}
            >
              经典制
            </button>
            <button
              type="button"
              className={"seg" + (ruleset === "structural" ? " on" : "")}
              onClick={() => onChangeRuleset("structural")}
            >
              结构损伤制（试验）
            </button>
          </div>
        </div>
        <div className="setup-desc">{RULESET_DESC[ruleset]}</div>

        {kind === "solo" ? (
          <>
            <div className="sd-sec">
              <span>机器人</span>
              <div className="sd-segs">
                <button
                  type="button"
                  className={"seg" + (botKind === "chase" ? " on" : "")}
                  onClick={() => onChangeBotKind?.("chase")}
                >
                  普通·追打
                </button>
                <button
                  type="button"
                  className={"seg" + (botKind === "blind" ? " on" : "")}
                  onClick={() => onChangeBotKind?.("blind")}
                >
                  简单·盲射
                </button>
                <button
                  type="button"
                  className={"seg" + (botKind === "sharp" ? " on" : "")}
                  onClick={() => onChangeBotKind?.("sharp")}
                >
                  困难·算格
                </button>
              </div>
            </div>
            <div className="setup-desc">{BOT_DESC[botKind ?? "chase"]}</div>
          </>
        ) : (
          <div className="setup-desc sd-room-note">
            对手是同事，不用机器人。创建后得到 6 位房号，把房号（和你的 IP:端口）告诉对方，对方点“加入房间”输入即可。
          </div>
        )}

        {error ? <div className="sd-err">{error}</div> : null}

        <div className="sd-foot">
          <button type="button" className="btn ghost sd-btn" disabled={busy} onClick={onCancel}>
            取消
          </button>
          <button type="button" className="btn sd-btn" disabled={busy} onClick={onConfirm}>
            {kind === "solo" ? "开始对战 ▶" : busy ? "正在开房…" : "创建房间 →"}
          </button>
        </div>
      </div>
    </div>
  );
}
