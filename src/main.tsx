import ReactDOM from "react-dom/client";
import App from "./App";
import MentionPopup from "./game/MentionPopup";
import "./styles.css";

// 被 @ 时 Rust 创建的像素消息框小窗口会注入 window.__GWS_POPUP__ = true；同一个入口据此渲染弹窗页。
const isPopup = (window as unknown as { __GWS_POPUP__?: boolean }).__GWS_POPUP__ === true;
if (isPopup) document.body.classList.add("popup-body");

// PixiJS 画布不适合 StrictMode 的二次挂载，这里不使用 StrictMode。
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(isPopup ? <MentionPopup /> : <App />);
