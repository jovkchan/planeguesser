import {
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type InputHTMLAttributes,
  type KeyboardEvent,
  type RefObject,
} from "react";
import { ChatAvatar } from "./ChatKit";

export interface MentionPeer {
  node_id: string;
  nick: string;
  avatar: string;
}

interface MentionInputProps extends Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange" | "onKeyDown"> {
  value: string;
  onChange: (value: string) => void;
  /** 菜单关闭（没有 @ 片段）时把按键原样交给父组件，例如 Enter 发送。 */
  onKeyDown?: (e: KeyboardEvent<HTMLInputElement>) => void;
  /** 当前在线同事（大厅名单）；菜单只列这些人，不列自己。 */
  peers: MentionPeer[];
  inputRef?: RefObject<HTMLInputElement | null>;
}

/**
 * 带 @ 自动补全的输入框：
 * 光标前出现 `@` 或 `@前缀`（前面是开头或空白）时，在输入框上方弹出在线同事列表；
 * ↑↓ 选择、Enter / Tab 确认、Esc 关闭；也可以直接点列表项。
 * 选中后把 `@前缀` 替换成 `@昵称 ` 并把光标放到其后。
 */
export default function MentionInput({
  value,
  onChange,
  onKeyDown,
  peers,
  inputRef,
  className,
  ...rest
}: MentionInputProps) {
  const innerRef = useRef<HTMLInputElement | null>(null);
  const setRef = (el: HTMLInputElement | null) => {
    innerRef.current = el;
    if (inputRef) inputRef.current = el;
  };
  const [caret, setCaret] = useState(0);
  const [dismissed, setDismissed] = useState(false);
  const [active, setActive] = useState(0);
  const pendingCaret = useRef<number | null>(null);

  const before = value.slice(0, caret);
  const m = before.match(/(?:^|\s)@([^\s@]*)$/);
  const query = m ? m[1] : null;
  // `@` 在 value 里的位置（不含前导空白）；query 非空时至少 1 个字符
  const atPos = m ? before.length - query!.length - 1 : -1;
  const q = (query ?? "").toLowerCase();
  const list =
    query === null || dismissed
      ? []
      : peers.filter((p) => p.nick && (q === "" || p.nick.toLowerCase().includes(q))).slice(0, 6);
  const open = list.length > 0 && query !== null;

  // 查询词或候选列表变化时回到第一项
  const listKey = list.map((p) => p.node_id).join(",");
  useEffect(() => {
    setActive(0);
  }, [query, listKey]);

  // 选择后等 React 把新 value 写进输入框，再把光标放到 `@昵称 ` 之后
  useEffect(() => {
    const el = innerRef.current;
    if (pendingCaret.current === null || !el) return;
    if (el.value !== value) return;
    const pos = Math.min(pendingCaret.current, value.length);
    pendingCaret.current = null;
    el.setSelectionRange(pos, pos);
    setCaret(pos);
  }, [value]);

  const syncCaret = (el: HTMLInputElement | null) => {
    if (el) setCaret(el.selectionStart ?? el.value.length);
  };

  const pick = (peer: MentionPeer) => {
    if (atPos < 0) return;
    const next = value.slice(0, atPos) + "@" + peer.nick + " " + value.slice(caret);
    pendingCaret.current = atPos + 1 + peer.nick.length + 1;
    setDismissed(true);
    onChange(next);
    innerRef.current?.focus();
  };

  const handleChange = (e: ChangeEvent<HTMLInputElement>) => {
    setDismissed(false);
    setCaret(e.target.selectionStart ?? e.target.value.length);
    onChange(e.target.value);
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (open) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setActive((a) => (a + 1) % list.length);
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setActive((a) => (a - 1 + list.length) % list.length);
        return;
      }
      if (e.key === "Enter" || e.key === "Tab") {
        e.preventDefault();
        pick(list[Math.min(active, list.length - 1)]);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        setDismissed(true);
        return;
      }
    }
    onKeyDown?.(e);
  };

  return (
    <div className="mention-wrap">
      <input
        {...rest}
        className={className}
        ref={setRef}
        value={value}
        onChange={handleChange}
        onKeyDown={handleKeyDown}
        onKeyUp={(e) => syncCaret(e.currentTarget)}
        onClick={(e) => syncCaret(e.currentTarget)}
        onSelect={(e) => syncCaret(e.currentTarget)}
      />
      {open ? (
        <div className="mention-menu" role="listbox" aria-label="艾特在线同事">
          <div className="mm-head">
            艾特在线同事 <span>↑↓ 选择 · Enter 确认 · Esc 关闭</span>
          </div>
          {list.map((p, i) => (
            <button
              key={p.node_id}
              type="button"
              role="option"
              aria-selected={i === Math.min(active, list.length - 1)}
              className={"mm-item" + (i === Math.min(active, list.length - 1) ? " on" : "")}
              // 用 mouseDown 而不是 click：避免输入框先失焦导致光标位置丢失
              onMouseDown={(e) => {
                e.preventDefault();
                pick(p);
              }}
              onMouseEnter={() => setActive(i)}
            >
              <ChatAvatar avatar={p.avatar} size={22} />
              <b>@{p.nick}</b>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
