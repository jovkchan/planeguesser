use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::Manager;

#[cfg(desktop)]
mod mention;
#[cfg(mobile)]
#[path = "mention_mobile.rs"]
mod mention;
mod netplay;
mod session;
mod shot;

#[cfg(target_os = "android")]
mod android_net;

const AVATARS: [&str; 6] = ["mug", "cat", "calc", "plant", "stapler", "monitor"];

/// 进程启动时刻，由 `main()` 第一行通过 [`mark_process_start`] 写入。
static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// 记录进程起点（只在 main 开头调用一次）。
pub fn mark_process_start() {
    let _ = PROCESS_START.set(Instant::now());
}

/// 前端首屏就绪（资料读取完成 + Pixi 画布已挂载）后调用一次，返回从进程启动到此刻的毫秒数。
///
/// 这是“启动到可交互”指标的实测口径；设置环境变量 `GWS_STARTUP_LOG=<文件路径>` 时，
/// 每次测量会以一行毫秒数追加写入该文件，供脚本统计（默认不写任何文件）。
#[tauri::command]
fn ui_ready() -> u64 {
    use std::io::Write;
    let ms = PROCESS_START
        .get()
        .map(|t| t.elapsed().as_millis() as u64)
        .unwrap_or(0);
    if let Ok(path) = std::env::var("GWS_STARTUP_LOG")
        && let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(f, "{ms}");
    }
    ms
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Profile {
    pub nick: String,
    pub avatar: String,
    #[serde(default = "default_version")]
    pub v: u32,
}

fn default_version() -> u32 {
    1
}

#[derive(Serialize)]
pub struct LoadedProfile {
    profile: Option<Profile>,
    path: String,
}

fn valid_nick(raw: &str) -> bool {
    let n = raw.trim();
    let count = n.chars().count();
    (1..=10).contains(&count) && !n.chars().any(|c| c.is_control())
}

fn valid_avatar(a: &str) -> bool {
    AVATARS.contains(&a)
}

fn profile_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    // GWS_CONFIG_DIR 仅用于测试：让同机多实例各自拥有独立身份与资料。
    let dir = match std::env::var_os("GWS_CONFIG_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => app
            .path()
            .app_config_dir()
            .map_err(|e| format!("无法解析本机配置目录: {e}"))?,
    };
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建配置目录: {e}"))?;
    Ok(dir.join("profile.json"))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 读取本机资料。文件不存在 / 损坏 / 字段非法都返回 None（损坏文件改名备份），不阻塞启动。
#[tauri::command]
fn load_profile(app: tauri::AppHandle) -> Result<LoadedProfile, String> {
    let path = profile_path(&app)?;
    let path_str = path.to_string_lossy().to_string();
    if !path.exists() {
        return Ok(LoadedProfile {
            profile: None,
            path: path_str,
        });
    }
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(_) => {
            return Ok(LoadedProfile {
                profile: None,
                path: path_str,
            });
        }
    };
    match serde_json::from_str::<Profile>(&raw) {
        Ok(p) if valid_nick(&p.nick) && valid_avatar(&p.avatar) => Ok(LoadedProfile {
            profile: Some(Profile {
                nick: p.nick.trim().to_string(),
                avatar: p.avatar,
                v: p.v,
            }),
            path: path_str,
        }),
        _ => {
            let bak = path.with_extension(format!("json.bak-{}", now_secs()));
            let _ = fs::rename(&path, bak);
            Ok(LoadedProfile {
                profile: None,
                path: path_str,
            })
        }
    }
}

/// 保存本机资料：校验后先写临时文件再改名，避免写一半断电留下坏文件。
#[tauri::command]
fn save_profile(app: tauri::AppHandle, nick: String, avatar: String) -> Result<Profile, String> {
    let nick = nick.trim().to_string();
    if !valid_nick(&nick) {
        return Err("昵称需为 1–10 个字符，且不能包含控制字符".into());
    }
    if !valid_avatar(&avatar) {
        return Err("未知头像".into());
    }
    let profile = Profile { nick, avatar, v: 1 };
    let path = profile_path(&app)?;
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_string_pretty(&profile).map_err(|e| e.to_string())?;
    fs::write(&tmp, data).map_err(|e| format!("写入临时文件失败: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("替换资料文件失败: {e}"))?;
    Ok(profile)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(session::GameStore::default())
        .manage(netplay::NetStore::default())
        .manage(mention::MentionPop::default())
        .setup(|app| {
            // 预建隐藏的 @ 弹窗窗口（与主窗口同批次在主线程创建，最可靠）。
            // 移动端没有多窗口，mention 模块在 mobile 下是空实现。
            #[cfg(desktop)]
            mention::ensure_popup(app.handle());
            // Android：申请 Wi-Fi 组播锁，让茶水间能收到局域网广播/组播（失败不阻塞启动）
            #[cfg(target_os = "android")]
            android_net::acquire_multicast_lock();
            let _ = app;
            Ok(())
        });

    // 主窗口回到前台即取消任务栏闪烁（被 @ 时的提醒）——桌面端专属能力。
    #[cfg(desktop)]
    let builder = builder.on_window_event(|window, event| {
        if window.label() == "main"
            && let tauri::WindowEvent::Focused(true) = event
        {
            let _ = window.request_user_attention(None);
        }
    });

    builder
        .invoke_handler(tauri::generate_handler![
            load_profile,
            save_profile,
            ui_ready,
            mention::mention_popup_data,
            mention::mention_popup_close,
            mention::mention_popup_click,
            shot::save_battle_shot,
            shot::save_whiteboard_png,
            session::game_shapes,
            session::game_start,
            session::game_view,
            session::game_place,
            session::game_undo,
            session::game_clear,
            session::game_seal,
            session::game_roll,
            session::game_fire,
            session::game_bot_move,
            netplay::mesh_start,
            netplay::mesh_poll,
            netplay::mesh_stop,
            netplay::mesh_send_chat,
            netplay::mesh_send_burn,
            netplay::mesh_open_burn,
            netplay::mesh_burn_done,
            netplay::mesh_refresh,
            netplay::mesh_probe,
            netplay::mesh_set_stealth,
            netplay::mesh_scan_now,
            netplay::mesh_clear_peers,
            netplay::room_create,
            netplay::room_join,
            netplay::room_poll,
            netplay::room_leave,
            netplay::room_place,
            netplay::room_undo,
            netplay::room_clear,
            netplay::room_seal,
            netplay::room_roll,
            netplay::room_fire
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nick_rules() {
        assert!(valid_nick("摸鱼专员"));
        assert!(valid_nick("abc"));
        assert!(!valid_nick(""));
        assert!(!valid_nick("   "));
        assert!(!valid_nick("一二三四五六七八九十一"));
        assert!(!valid_nick("bad\nname"));
    }

    #[test]
    fn avatar_rules() {
        assert!(valid_avatar("mug"));
        assert!(!valid_avatar("unknown"));
    }

    #[test]
    fn profile_roundtrip_json() {
        let p = Profile {
            nick: "摸鱼专员".into(),
            avatar: "cat".into(),
            v: 1,
        };
        let s = serde_json::to_string(&p).unwrap();
        let back: Profile = serde_json::from_str(&s).unwrap();
        assert_eq!(back.nick, "摸鱼专员");
        assert_eq!(back.avatar, "cat");
        // 旧文件缺 v 字段也能读
        let legacy: Profile = serde_json::from_str(r#"{"nick":"老王","avatar":"mug"}"#).unwrap();
        assert_eq!(legacy.v, 1);
    }

    #[test]
    fn ui_ready_reports_elapsed_milliseconds() {
        mark_process_start();
        let ms = ui_ready();
        assert!(
            ms < 5_000,
            "ui_ready 应返回从进程起点到现在的毫秒数，实际 {ms}"
        );
    }

    #[test]
    fn core_engine_is_linked() {
        // 确认真实 app 编译链接了纯规则内核 gws-core（不是只在 core 包里自测）
        use gws_core::{CANNON_COST, Dir, Game, GameError, Phase, Placement, Pos, Ruleset, Weapon};
        assert_eq!(Placement::all().count(), 168);
        assert_eq!(CANNON_COST, 24);
        let mut g = Game::new(Ruleset::Structural);
        g.place(0, Placement::new(Dir::Up, Pos::new(0, 2))).unwrap();
        assert_eq!(g.phase(), Phase::Deploying);
        assert_eq!(
            g.fire(0, Pos::new(0, 0), Weapon::Ammo),
            Err(GameError::WrongPhase(Phase::Deploying))
        );
    }
}
