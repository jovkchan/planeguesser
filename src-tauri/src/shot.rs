//! 战局截图：通过 WebView2 的 CapturePreview 抓取当前对局画面（含结算弹窗），
//! 以 PNG 保存到系统「图片\工位空袭」目录；白板图也复用同一套目录与命名规则。

use std::path::{Path, PathBuf};

/// 把当前主窗口 WebView 画面截图保存为 PNG，返回保存的完整路径。
///
/// `stamp` 由前端传入（本地时间 `YYYYMMDD-HHMMSS`）；非法字符会被剔除。
#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn save_battle_shot(app: tauri::AppHandle, stamp: String) -> Result<String, String> {
    use std::sync::mpsc;
    use std::time::Duration;
    use tauri::Manager;
    use webview2_com::{
        CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, ICoreWebView2Controller,
        },
    };
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    let name_stamp = clean_stamp(&stamp);

    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "找不到主窗口".to_string())?;

    // 截图是异步回调：主线程在 with_webview 里发起 CapturePreview，回调完成后通过 channel 回传字节。
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
    let tx_outer = tx.clone();
    window
        .with_webview(move |wv| {
            let started: Result<(), String> = (|| {
                let controller: ICoreWebView2Controller = wv.controller();
                let webview = unsafe { controller.CoreWebView2() }
                    .map_err(|e| format!("WebView2 不可用：{e}"))?;
                let stream = unsafe { CreateStreamOnHGlobal(HGLOBAL(std::ptr::null_mut()), true) }
                    .map_err(|e| format!("无法创建截图缓冲区：{e}"))?;
                let stream_cb = stream.clone();
                let tx_cb = tx.clone();
                let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
                    let res = (|| -> Result<Vec<u8>, String> {
                        hr.map_err(|e| format!("截图失败：{e}"))?;
                        unsafe {
                            let hglobal = GetHGlobalFromStream(&stream_cb)
                                .map_err(|e| format!("读取截图失败：{e}"))?;
                            let size = GlobalSize(hglobal);
                            if size == 0 {
                                return Err("截图为空".into());
                            }
                            let ptr = GlobalLock(hglobal) as *const u8;
                            if ptr.is_null() {
                                return Err("截图缓冲区不可读".into());
                            }
                            let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
                            let _ = GlobalUnlock(hglobal);
                            Ok(bytes)
                        }
                    })();
                    let _ = tx_cb.send(res);
                    Ok(())
                }));
                unsafe {
                    webview.CapturePreview(
                        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                        &stream,
                        &handler,
                    )
                }
                .map_err(|e| format!("启动截图失败：{e}"))?;
                Ok(())
            })();
            if let Err(e) = started {
                let _ = tx_outer.send(Err(e));
            }
        })
        .map_err(|e| format!("截图失败：{e}"))?;

    let bytes = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(10)))
        .await
        .map_err(|e| format!("截图线程异常：{e}"))?
        .map_err(|_| "截图超时，请重试".to_string())??;
    if bytes.is_empty() {
        return Err("截图为空".into());
    }

    let dir = output_dir(&app)?;
    let path = unique_file(&dir, "战局", &name_stamp);
    std::fs::write(&path, &bytes).map_err(|e| format!("写入截图失败：{e}"))?;
    Ok(path.to_string_lossy().to_string())
}

#[cfg(not(target_os = "windows"))]
#[tauri::command]
pub async fn save_battle_shot(_app: tauri::AppHandle, _stamp: String) -> Result<String, String> {
    Err("战局截图目前仅支持 Windows 桌面端（macOS / Android 暂未接入系统截图接口）".into())
}

fn now_secs() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 保存白板图片：按前端勾选的背景各存一张 960×600 PNG。
/// kind: `grid`（带网格）/ `white`（白底）/ `plain`（透明底）。
#[derive(serde::Deserialize)]
pub struct WbExport {
    pub kind: String,
    pub data: String,
}

#[derive(serde::Serialize)]
pub struct WbSaved {
    pub kind: String,
    pub path: String,
}

#[tauri::command]
pub fn save_whiteboard_png(
    app: tauri::AppHandle,
    stamp: String,
    exports: Vec<WbExport>,
) -> Result<Vec<WbSaved>, String> {
    if exports.is_empty() {
        return Err("至少选择一种背景再保存".into());
    }
    let dir = output_dir(&app)?;
    let st = clean_stamp(&stamp);
    let mut saved = Vec::with_capacity(exports.len());
    for item in exports {
        let suffix = match item.kind.as_str() {
            "grid" => "带网格",
            "white" => "白底",
            "plain" => "透明底",
            other => return Err(format!("未知的保存类型：{other}")),
        };
        let bytes = decode_png_data_url(&item.data)?;
        let path = unique_file(&dir, "白板", &format!("{st}_{suffix}"));
        std::fs::write(&path, &bytes).map_err(|e| format!("写入白板图片失败：{e}"))?;
        saved.push(WbSaved {
            kind: item.kind,
            path: path.to_string_lossy().to_string(),
        });
    }
    Ok(saved)
}

fn decode_png_data_url(data_url: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let b64 = data_url.split_once(',').map(|(_, b)| b).unwrap_or(data_url);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("白板图片解码失败：{e}"))?;
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("白板图片格式无效（不是 PNG）".into());
    }
    Ok(bytes)
}

fn clean_stamp(stamp: &str) -> String {
    let clean: String = stamp
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '-' || *c == '_')
        .take(24)
        .collect();
    if clean.len() >= 8 {
        clean
    } else {
        now_secs().to_string()
    }
}

/// 截图与白板图统一存到系统「图片\工位空袭」；取不到图片目录时退回应用数据目录。
fn output_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    use tauri::Manager;
    let base = app
        .path()
        .picture_dir()
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| format!("找不到保存目录：{e}"))?;
    let dir = base.join("工位空袭");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建保存目录失败：{e}"))?;
    Ok(dir)
}

fn unique_file(dir: &Path, prefix: &str, stamp: &str) -> PathBuf {
    let mut path = dir.join(format!("{prefix}_{stamp}.png"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{prefix}_{stamp}-{n}.png"));
        n += 1;
    }
    path
}
