//! 移动端（Android / iOS）的 @ 提醒占位实现。
//!
//! 移动端只有一个主 WebView，没有桌面那种「预建隐藏浮层小窗 + 任务栏闪烁」的能力，
//! 所以这里把桌面的原生提醒回调收口成空实现：被 @ 时仍由大厅轮询里的 toast 与高亮提示。
//! 命令名与桌面端保持一致，前端不需要按平台分支。

#[derive(Default)]
pub struct MentionPop;

/// 收到“有人 @ 我”：移动端不弹原生浮窗（应用内 toast 负责提醒）。
pub fn notify(_app: &tauri::AppHandle, _m: &gws_mesh::lobby::Mention) {}

/// 桌面端关闭浮窗；移动端空操作。
pub fn close_popup(_app: &tauri::AppHandle) {}

#[tauri::command]
pub fn mention_popup_data(_state: tauri::State<'_, MentionPop>) -> Option<serde_json::Value> {
    None
}

#[tauri::command]
pub fn mention_popup_close(_app: tauri::AppHandle, _seq: Option<u64>) {}

#[tauri::command]
pub fn mention_popup_click(_app: tauri::AppHandle) {}
