//! 被 @ 时的原生提醒：任务栏图标附近弹出像素消息框（无边框、置顶、不进任务栏的小窗口）+ 任务栏闪烁。
//!
//! 设计：
//! * 弹窗窗口标签固定为 [`POPUP_LABEL`]，页面仍是同一个前端入口，由 `window.__GWS_POPUP__`
//!   标记渲染 `MentionPopup`；正文数据通过 [`mention_popup_data`] 读取，后续提醒用
//!   `mention:update` 事件推给弹窗（重置 6 秒自动关闭倒计时）。
//! * 弹窗不抢焦点（`focused(false)`、`skip_taskbar(true)`），位置在显示器工作区右下角
//!   （任务栏 / 托盘上方）。窗口在应用启动时预建为隐藏常驻（运行期二次建窗在部分
//!   环境下 WebView 不会初始化），被 @ 时 show；点击弹窗 → 隐藏弹窗并聚焦主窗口；
//!   6 秒无操作由前端调 [`mention_popup_close`] 隐藏。
//! * 只有主窗口不在前台时才让任务栏闪烁（`request_user_attention(Critical)`）；主窗口重新
//!   获得焦点时在 `lib.rs` 的 `on_window_event` 里取消闪烁。

use std::sync::Mutex;

use serde::Serialize;
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, Position, UserAttentionType, WebviewUrl,
    WebviewWindowBuilder,
};

pub const POPUP_LABEL: &str = "mention-pop";

/// 弹窗逻辑尺寸（与前端 `.mp-root` 设计稿一致）。
const POPUP_W: f64 = 372.0;
const POPUP_H: f64 = 118.0;
const EDGE_X: f64 = 14.0;
const EDGE_Y: f64 = 12.0;
/// 弹窗背景色（与像素面板底色一致，避免加载瞬间闪白）。
const POPUP_BG: Color = Color(13, 34, 28, 255);

#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
pub struct MentionPayload {
    /// 每次提醒递增；前端据此重置自动关闭倒计时并重播进度条动画。
    pub seq: u64,
    pub id: String,
    pub from: String,
    pub nick: String,
    pub avatar: String,
    pub text: String,
    pub ts: u64,
}

#[derive(Default)]
pub struct MentionPop {
    state: Mutex<PopState>,
}

#[derive(Default)]
struct PopState {
    seq: u64,
    current: Option<MentionPayload>,
}

/// 收到“有人 @ 我”的提醒：更新弹窗内容（没有弹窗就创建一个），并在主窗口不在前台时闪任务栏。
///
/// Windows 上创建/关闭窗口必须在主线程；supervisor 是后台线程，所以这里统一用
/// `run_on_main_thread` 派发，闭包里的失败不能再被吞掉（否则弹窗永远出不来）。
pub fn notify(app: &AppHandle, m: &gws_mesh::lobby::Mention) {
    let Some(pop) = app.try_state::<MentionPop>() else {
        return;
    };
    let payload = {
        let Ok(mut st) = pop.state.lock() else {
            return;
        };
        st.seq = st.seq.wrapping_add(1);
        let p = MentionPayload {
            seq: st.seq,
            id: m.id.clone(),
            from: m.from.clone(),
            nick: m.nick.clone(),
            avatar: m.avatar.clone(),
            text: m.text.clone(),
            ts: m.ts,
        };
        st.current = Some(p.clone());
        p
    };

    {
        let app2 = app.clone();
        let p2 = payload.clone();
        let res = app.run_on_main_thread(move || show_or_update_popup(&app2, p2));
        if let Err(e) = res {
            eprintln!("[mention] 派发弹窗更新到主线程失败：{e}");
        }
    }

    let app3 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(main) = app3.get_webview_window("main") {
            let focused = main.is_focused().unwrap_or(false);
            if !focused {
                let _ = main.request_user_attention(Some(UserAttentionType::Critical));
            }
        }
    });
}

/// 在主线程上执行：已有弹窗就定位 + 显示 + 推新内容，没有就现场创建。
fn show_or_update_popup(app: &AppHandle, payload: MentionPayload) {
    if let Some(win) = app.get_webview_window(POPUP_LABEL) {
        place_popup(&win);
        let _ = win.show();
        let _ = win.emit("mention:update", payload);
    } else {
        match build_popup(app)
            .visible(true)
            .build()
        {
            Ok(win) => {
                place_popup(&win);
                // 页面加载完后会主动读 mention_popup_data；这里再推一次，覆盖“已加载但还没读到”的时序
                let _ = win.emit("mention:update", payload);
            }
            Err(e) => {
                // 弹窗建不出来时不阻塞主流程：大厅里仍有 toast 与高亮提示
                eprintln!("[mention] 弹窗创建失败：{e}");
            }
        }
    }
}

/// 弹窗窗口的公共配置。setup 时预建一个隐藏实例（与主窗口同批次创建，规避
/// 运行期二次建窗时 WebView 不初始化的问题）；被 @ 时只做定位 + show + 推内容。
fn build_popup(app: &AppHandle) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    WebviewWindowBuilder::new(app, POPUP_LABEL, WebviewUrl::App("index.html".into()))
        .title("工位空袭 · 有人 @ 你")
        .inner_size(POPUP_W, POPUP_H)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .initialization_script("window.__GWS_POPUP__ = true;")
        .background_color(POPUP_BG)
}

/// 应用启动时预建隐藏弹窗（必须在 setup 里于主线程调用）。
pub fn ensure_popup(app: &AppHandle) {
    if app.get_webview_window(POPUP_LABEL).is_some() {
        return;
    }
    if let Err(e) = build_popup(app).visible(false).build() {
        eprintln!("[mention] 预建隐藏弹窗失败：{e}");
    }
}

/// 把弹窗放到主显示器工作区的右下角（任务栏 / 托盘上方），按 DPI 缩放换算物理像素。
fn place_popup(win: &tauri::WebviewWindow) {
    let monitor = win
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| win.current_monitor().ok().flatten());
    let Some(mon) = monitor else {
        return;
    };
    let wa = mon.work_area();
    let scale = mon.scale_factor();
    let w = (POPUP_W * scale).round() as i32;
    let h = (POPUP_H * scale).round() as i32;
    let mx = (EDGE_X * scale).round() as i32;
    let my = (EDGE_Y * scale).round() as i32;
    let x = (wa.position.x + wa.size.width as i32 - w - mx).max(wa.position.x);
    let y = (wa.position.y + wa.size.height as i32 - h - my).max(wa.position.y);
    let _ = win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
}

/// 关闭弹窗（隐藏窗口并清空内容；窗口保留复用，下次被 @ 直接 show）。
pub fn close_popup(app: &AppHandle) {
    if let Some(pop) = app.try_state::<MentionPop>()
        && let Ok(mut st) = pop.state.lock()
    {
        st.current = None;
    }
    if let Some(win) = app.get_webview_window(POPUP_LABEL) {
        let _ = win.hide();
    }
}

#[tauri::command]
pub fn mention_popup_data(state: tauri::State<'_, MentionPop>) -> Option<MentionPayload> {
    state.state.lock().ok().and_then(|s| s.current.clone())
}

/// 弹窗前端倒计时结束调用：只有 seq 仍是最新时才关闭（期间来了新提醒就不关，等新倒计时）。
#[tauri::command]
pub fn mention_popup_close(app: AppHandle, seq: Option<u64>) {
    let pop = app.try_state::<MentionPop>();
    let is_current = match (&pop, seq) {
        (Some(p), Some(n)) => p.state.lock().map(|s| s.seq == n).unwrap_or(true),
        _ => true,
    };
    if is_current {
        close_popup(&app);
    }
}

/// 点击弹窗：关闭弹窗，取消任务栏闪烁，把主窗口还原并聚焦到前台。
#[tauri::command]
pub fn mention_popup_click(app: AppHandle) {
    close_popup(&app);
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
        let _ = main.request_user_attention(None);
    }
}
