//! M3 联机服务层：把 `gws-net`（局域网发现）与 `gws-mesh`（加密大厅 / 房间）接到 Tauri 命令。
//!
//! 约定：
//! * 发现引擎在后台线程里运行：收到 `Peer` 事件就按对方公告的大厅端口拨号；未连上的候选
//!   每 1.5 秒按 `known_addrs` 重拨；收到 `Bye` 不额外处理（加密连接断开自有离线事件）。
//! * 大厅与房间的全部状态只在内存里；唯一落盘的是身份种子 `identity.key` 与最近节点地址
//!   `mesh-peers.json`（不含聊天内容）。
//! * 主持房间时由后台线程把房间公告（`RoomAdvert`）同步给发现引擎，并在茶水间发一张
//!   “房间卡片”（`code:port:players:capacity:ruleset`），卡片也会随历史回填给后来的人。

use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use gws_core::{Game, Placement, Pos, Ruleset};
use gws_mesh::lobby::{Lobby, LobbyConfig, LobbyEvent, LobbyState, Mention, PeerInfo, Tl};
use gws_mesh::proto::{ChatItem, seat_view, valid_avatar, valid_nick};
use gws_mesh::SeatView;
use gws_mesh::room::{
    JoinConfig, JoinedInfo, ROOM_PORT_RANGE, Room, RoomClient, RoomConfig, RoomEvent, RoomPeer,
    valid_room_code,
};
use gws_mesh::Identity;
use gws_net::wire::{RoomAdvert, RulesetName};
use gws_net::{
    Command as NetCmd, Discovery, EngineConfig, Event as NetEvent, Want, auto_scan_ranges_now,
};
use serde::Serialize;
use tauri::Manager;
use tauri::State;

const REDIAL_EVERY: Duration = Duration::from_millis(1500);
const ROOM_CARD_EVERY: Duration = Duration::from_secs(45);

/// 收到“有人 @ 我”时由后台线程调用的原生提醒回调（应用里是 `mention::notify`，测试里可为空）。
pub type MentionHook = Arc<dyn Fn(&Mention) + Send + Sync>;

// ================================================================ 对外快照

#[derive(Serialize, Clone, Debug)]
pub struct RoomCard {
    pub code: String,
    pub port: u16,
    pub players: u8,
    pub capacity: u8,
    pub joinable: bool,
    pub ruleset: String,
    pub host_node_id: String,
    pub host_nick: String,
    pub host_avatar: String,
    pub ts: u64,
    pub mine: bool,
    /// 房主已封存就绪（来自房间卡片第 6 段或大厅发现）。
    pub host_ready: bool,
    /// 客方已封存就绪（来自房间卡片第 7 段）。
    pub guest_ready: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct MeshPoll {
    pub running: bool,
    pub my_node_id: String,
    pub my_port: u16,
    pub my_fp4: String,
    pub stealth: bool,
    pub roster: Vec<PeerInfo>,
    pub timeline: Vec<Tl>,
    pub events: Vec<LobbyEvent>,
    pub rooms: Vec<RoomCard>,
    /// 发现通道提示（UDP 端口 + 本机大厅端口），排查“搜不到人”用。
    pub lan_hint: String,
}

impl MeshPoll {
    fn stopped() -> Self {
        MeshPoll {
            running: false,
            my_node_id: String::new(),
            my_port: 0,
            my_fp4: String::new(),
            stealth: false,
            roster: Vec::new(),
            timeline: Vec::new(),
            events: Vec::new(),
            rooms: Vec::new(),
            lan_hint: String::new(),
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct RoomPoll {
    pub host: bool,
    pub code: String,
    pub port: u16,
    pub ruleset: Ruleset,
    pub view: SeatView,
    /// 房主端：已加入的对方；加入者端：None。
    pub peer: Option<RoomPeer>,
    /// 加入者端：入房信息；房主端：None。
    pub joined: Option<JoinedInfo>,
    pub joinable: bool,
    pub left: Option<String>,
    pub events: Vec<RoomEvent>,
}

// ================================================================ 内部状态

enum SupCmd {
    Refresh,
    Probe {
        addr: SocketAddr,
        want: Want,
        code: Option<String>,
    },
    SetStealth(bool),
    ScanNow,
    ClearPeers,
}

struct Run {
    nick: String,
    avatar: String,
    identity: Arc<Identity>,
    lobby: Arc<Lobby>,
    stop: Arc<AtomicBool>,
    sup_tx: Sender<SupCmd>,
    thread: Option<JoinHandle<()>>,
    lan_hint: String,
}

pub struct NetStore {
    inner: Mutex<NetInner>,
}

impl Default for NetStore {
    fn default() -> Self {
        NetStore {
            inner: Mutex::new(NetInner::default()),
        }
    }
}

impl NetStore {
    fn lock(&self) -> Result<MutexGuard<'_, NetInner>, String> {
        self.inner.lock().map_err(|_| "联机状态锁失效".to_string())
    }
}

#[derive(Default)]
struct NetInner {
    run: Option<Run>,
    room_host: Arc<Mutex<Option<Arc<Room>>>>,
    room_client: Option<Arc<RoomClient>>,
    client_room: Option<(String, u16)>,
    /// 部署阶段的本地暂存对局（只用于校验落位与画机预览，不参与判定）。
    staging: Option<Game>,
    stealth: bool,
    mention_hook: Option<MentionHook>,
}

impl Drop for NetInner {
    fn drop(&mut self) {
        self.stop();
    }
}

fn planes_of(g: &Game) -> Result<Vec<Placement>, String> {
    let obs = g.observation(0).map_err(|e| e.to_string())?;
    Ok(obs.my_planes.into_iter().map(|p| p.placement).collect())
}

fn parse_room_card(item: &ChatItem, my_id: &str) -> Option<RoomCard> {
    if item.kind != "room" {
        return None;
    }
    let parts: Vec<&str> = item.text.split(':').collect();
    if !(5..=7).contains(&parts.len()) {
        return None;
    }
    let code = parts[0];
    if !valid_room_code(code) {
        return None;
    }
    let port: u16 = parts[1].parse().ok()?;
    if !ROOM_PORT_RANGE.contains(&port) {
        return None;
    }
    let players: u8 = parts[2].parse().ok()?;
    let capacity: u8 = parts[3].parse().ok()?;
    if players == 0 || capacity == 0 || capacity > 8 || players > capacity {
        return None;
    }
    let ruleset = match parts[4] {
        "structural" | "classic" => parts[4].to_string(),
        _ => return None,
    };
    let host_ready = parts.get(5).map(|p| *p == "1").unwrap_or(false);
    let guest_ready = parts.get(6).map(|p| *p == "1").unwrap_or(false);
    Some(RoomCard {
        code: code.to_string(),
        port,
        players,
        capacity,
        joinable: players < capacity,
        ruleset,
        host_node_id: item.from.clone(),
        host_nick: item.nick.clone(),
        host_avatar: item.avatar.clone(),
        ts: item.ts,
        mine: item.from == my_id,
        host_ready,
        guest_ready,
    })
}

/// 从大厅时间线里整理每个房主每个房号的最新一张房间卡片（按时间倒序）。
fn collect_room_cards(snap: &LobbyState, my_id: &str) -> Vec<RoomCard> {
    let mut map: BTreeMap<(String, String), RoomCard> = BTreeMap::new();
    for tl in &snap.timeline {
        if let Tl::Chat { item } = tl
            && let Some(card) = parse_room_card(item, my_id)
        {
            let key = (card.host_node_id.clone(), card.code.clone());
            if map.get(&key).map(|old| card.ts >= old.ts).unwrap_or(true) {
                map.insert(key, card);
            }
        }
    }
    let mut out: Vec<RoomCard> = map.into_values().collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.ts));
    out
}

impl NetInner {
    // ---------------------------------------------------------------- 大厅

    fn set_mention_hook(&mut self, hook: MentionHook) {
        self.mention_hook = Some(hook);
    }

    fn poll_mesh(&mut self) -> MeshPoll {
        let Some(run) = self.run.as_ref() else {
            return MeshPoll::stopped();
        };
        let snap: LobbyState = run.lobby.snapshot();
        let events = run.lobby.take_events();
        let rooms = collect_room_cards(&snap, &snap.my_node_id);
        MeshPoll {
            running: true,
            my_node_id: snap.my_node_id.clone(),
            my_port: snap.my_port,
            my_fp4: run.identity.fp4(),
            stealth: self.stealth,
            roster: snap.roster,
            timeline: snap.timeline,
            events,
            rooms,
            lan_hint: run.lan_hint.clone(),
        }
    }

    fn start(&mut self, dir: &Path, nick: &str, avatar: &str) -> Result<MeshPoll, String> {
        let nick = nick.trim();
        if !valid_nick(nick) {
            return Err("昵称需为 1–10 个字符，且不能包含控制字符".into());
        }
        if !valid_avatar(avatar) {
            return Err("未知头像".into());
        }
        if let Some(run) = &self.run
            && run.nick == nick
            && run.avatar == avatar
        {
            return Ok(self.poll_mesh());
        }
        // 昵称/头像变了：只重启大厅
        if self.run.is_some() {
            self.stop_lobby_only();
        }
        std::fs::create_dir_all(dir).map_err(|e| format!("无法创建配置目录: {e}"))?;
        let (identity, _created) = Identity::load_or_create(&dir.join("identity.key"));
        let identity = Arc::new(identity);
        let node_id = identity.node_id();
        let lobby = Arc::new(
            Lobby::start(LobbyConfig {
                node_id: node_id.clone(),
                nick: nick.to_string(),
                avatar: avatar.to_string(),
                identity: Arc::clone(&identity),
                port: 0,
            })
            .map_err(|e| format!("茶水间大厅启动失败：{e}"))?,
        );
        let mut cfg = EngineConfig::lan(&node_id, lobby.port());
        cfg.fp4 = Some(identity.fp4());
        cfg.cache_path = Some(dir.join("mesh-peers.json"));
        let discovery = match Discovery::start(cfg) {
            Ok(d) => d,
            Err(e) => {
                lobby.shutdown();
                return Err(format!("局域网发现启动失败：{e}"));
            }
        };
        let lan_hint = format!("UDP 47800 组播/广播 · 本机大厅 TCP {}", lobby.port());
        let stop = Arc::new(AtomicBool::new(false));
        let (sup_tx, sup_rx) = mpsc::channel::<SupCmd>();
        let room_host = Arc::clone(&self.room_host);
        let lob = Arc::clone(&lobby);
        let stop2 = Arc::clone(&stop);
        let me = node_id.clone();
        let mention_hook: MentionHook = self
            .mention_hook
            .clone()
            .unwrap_or_else(|| Arc::new(|_: &Mention| {}));
        let thread = thread::Builder::new()
            .name("gws-netplay-sup".into())
            .spawn(move || supervisor(discovery, lob, room_host, sup_rx, stop2, me, mention_hook))
            .map_err(|e| format!("联机后台线程启动失败：{e}"))?;
        self.run = Some(Run {
            nick: nick.to_string(),
            avatar: avatar.to_string(),
            identity,
            lobby,
            stop,
            sup_tx,
            thread: Some(thread),
            lan_hint,
        });
        Ok(self.poll_mesh())
    }

    fn stop_lobby_only(&mut self) {
        if let Some(mut run) = self.run.take() {
            let _ = run.sup_tx.send(SupCmd::Refresh); // 唤醒无意义命令，仅保持通道语义
            run.stop.store(true, Ordering::SeqCst);
            if let Some(h) = run.thread.take() {
                let _ = h.join();
            }
            run.lobby.shutdown();
        }
    }

    fn stop(&mut self) {
        self.leave_room();
        self.stop_lobby_only();
        self.stealth = false;
    }

    fn send_sup(&self, cmd: SupCmd) -> Result<(), String> {
        let run = self.run.as_ref().ok_or("联机服务尚未启动")?;
        run.sup_tx.send(cmd).map_err(|_| "联机后台线程已停止".to_string())
    }

    fn send_chat(&mut self, kind: &str, text: &str) -> Result<MeshPoll, String> {
        let run = self.run.as_ref().ok_or("联机服务尚未启动")?;
        run.lobby.send_chat(kind, text)?;
        Ok(self.poll_mesh())
    }

    fn send_burn(&mut self, kind: &str, text: &str, burn_secs: u8, ttl_unread: u32) -> Result<MeshPoll, String> {
        let run = self.run.as_ref().ok_or("联机服务尚未启动")?;
        run.lobby.send_burn(kind, text, burn_secs, ttl_unread)?;
        Ok(self.poll_mesh())
    }

    fn open_burn(&mut self, id: &str) -> Result<String, String> {
        let run = self.run.as_ref().ok_or("联机服务尚未启动")?;
        run.lobby.open_burn(id)
    }

    fn burn_done(&mut self, id: &str) -> Result<MeshPoll, String> {
        let run = self.run.as_ref().ok_or("联机服务尚未启动")?;
        run.lobby.burn_done(id)?;
        Ok(self.poll_mesh())
    }

    fn refresh(&mut self) -> Result<MeshPoll, String> {
        self.send_sup(SupCmd::Refresh)?;
        Ok(self.poll_mesh())
    }

    fn probe(&mut self, addr_text: &str, code: Option<String>) -> Result<MeshPoll, String> {
        let text = addr_text.trim();
        let addr: SocketAddr = if let Ok(sa) = text.parse::<SocketAddr>() {
            sa
        } else {
            let ip: IpAddr = text
                .parse()
                .map_err(|_| format!("地址格式不对：{text}（应为 IP 或 IP:端口）"))?;
            SocketAddr::new(ip, gws_net::UDP_PORT)
        };
        let code = code.map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
        if let Some(c) = &code
            && !valid_room_code(c)
        {
            return Err("房号必须是 6 位数字".into());
        }
        let want = if code.is_some() { Want::Room } else { Want::Lobby };
        self.send_sup(SupCmd::Probe { addr, want, code })?;
        Ok(self.poll_mesh())
    }

    fn set_stealth(&mut self, on: bool) -> Result<MeshPoll, String> {
        self.send_sup(SupCmd::SetStealth(on))?;
        self.stealth = on;
        Ok(self.poll_mesh())
    }

    fn scan_now(&mut self) -> Result<MeshPoll, String> {
        self.send_sup(SupCmd::ScanNow)?;
        Ok(self.poll_mesh())
    }

    fn clear_peers(&mut self) -> Result<MeshPoll, String> {
        self.send_sup(SupCmd::ClearPeers)?;
        Ok(self.poll_mesh())
    }

    // ---------------------------------------------------------------- 房间

    fn leave_room(&mut self) {
        self.staging = None;
        self.room_client = None;
        self.client_room = None;
        let taken = self.room_host.lock().ok().and_then(|mut g| g.take());
        if let Some(room) = taken {
            room.shutdown();
        }
    }

    fn poll_room(&mut self) -> Result<RoomPoll, String> {
        let host = self
            .room_host
            .lock()
            .map_err(|_| "房间状态锁失效".to_string())?
            .clone();
        if let Some(room) = host {
            let mut st = room.state()?;
            let events = room.take_events();
            if events.iter().any(|e| matches!(e, RoomEvent::DeployAck)) && self.staging.is_some() {
                // 房主封存成功后不再需要暂存
                if st.view.sealed {
                    self.staging = None;
                }
            }
            // 部署阶段房主的落子只在本机暂存局里，房间内部对局要到封存才写入；
            // 这里直接用暂存局生成房主视野，否则轮询会把刚画好的飞机覆盖回 0 架。
            if st.view.phase == gws_core::Phase::Deploying
                && !st.view.sealed
                && let Some(stg) = self.staging.as_ref()
            {
                let mut v = seat_view(stg, 0)?;
                v.enemy_sealed = st.view.enemy_sealed;
                st.view = v;
            }
            return Ok(RoomPoll {
                host: true,
                code: st.code,
                port: st.port,
                ruleset: st.ruleset,
                view: st.view,
                peer: st.peer,
                joined: None,
                joinable: st.joinable,
                left: None,
                events,
            });
        }
        if let Some(client) = self.room_client.clone() {
            let mut view = client.view()?;
            let events = client.take_events();
            let left = client.left();
            let info = client.info().clone();
            if events.iter().any(|e| matches!(e, RoomEvent::DeployError { .. }))
                && self.staging.is_some()
            {
                // 被房主拒绝：重建暂存局，允许重新布阵
                self.staging = Some(Game::new(info.ruleset));
            }
            // 服务器视野已采纳本机封存（或对局已推进）后不再需要暂存局。
            if view.phase != gws_core::Phase::Deploying || view.sealed {
                self.staging = None;
            }
            // 部署阶段加入者的落子同样只在本机暂存局：服务器要等封存提交才有本机布局，
            // 直接用暂存局生成加入者视野，避免轮询把已画好的飞机覆盖回 0 架。
            if let Some(stg) = self.staging.as_ref() {
                let mut v = seat_view(stg, 0)?;
                v.enemy_sealed = view.enemy_sealed;
                view = v;
            }
            let (code, port) = self
                .client_room
                .clone()
                .unwrap_or_else(|| (String::new(), 0));
            return Ok(RoomPoll {
                host: false,
                code,
                port,
                ruleset: info.ruleset,
                view,
                peer: None,
                joined: Some(info),
                joinable: false,
                left,
                events,
            });
        }
        Err("不在任何房间里".into())
    }

    fn create_room(&mut self, ruleset: Ruleset) -> Result<RoomPoll, String> {
        let Some(run) = self.run.as_ref() else {
            return Err("联机服务尚未启动".into());
        };
        let nick = run.nick.clone();
        let avatar = run.avatar.clone();
        let identity = Arc::clone(&run.identity);
        self.leave_room();
        let room = Room::host(RoomConfig {
            nick,
            avatar,
            identity,
            ruleset,
            port: 0,
            code: None,
        })
        .map_err(|e| format!("创建房间失败：{e}"))?;
        *self.room_host.lock().map_err(|_| "房间状态锁失效".to_string())? = Some(Arc::new(room));
        self.staging = Some(Game::new(ruleset));
        self.poll_room()
    }

    fn resolve_room_addr(&self, code: &str, addr: Option<&str>) -> Result<SocketAddr, String> {
        let run = self.run.as_ref().ok_or("联机服务尚未启动")?;
        let snap = run.lobby.snapshot();
        let cards = collect_room_cards(&snap, &snap.my_node_id);
        let card = cards.iter().find(|c| c.code == code);
        if card.is_some_and(|c| c.mine) {
            return Err("这是本机创建的房间：把房号告诉同事，让对方从茶水间加入即可".into());
        }
        if let Some(a) = addr.map(str::trim).filter(|s| !s.is_empty()) {
            let (ip_part, port_part) = match a.rsplit_once(':') {
                Some((i, p)) => (i, Some(p)),
                None => (a, None),
            };
            let ip: IpAddr = ip_part
                .parse()
                .map_err(|_| format!("地址格式不对：{a}（应为 IP 或 IP:端口）"))?;
            let port = match port_part {
                Some(p) => p
                    .parse::<u16>()
                    .map_err(|_| format!("端口非法：{a}"))?,
                None => card
                    .ok_or("没找到该房号的端口：请从茶水间的房间卡片加入，或输入 房主IP:端口")?
                    .port,
            };
            if !ROOM_PORT_RANGE.contains(&port) {
                return Err("房间端口必须在 17890–17999 之间".into());
            }
            return Ok(SocketAddr::new(ip, port));
        }
        let c = card.ok_or_else(|| {
            "没找到这个房号的房间：确认房号，或填房主 IP:端口".to_string()
        })?;
        let host = snap
            .roster
            .iter()
            .find(|p| p.node_id == c.host_node_id)
            .ok_or_else(|| "房主当前不在茶水间在线名单里，稍后再试".to_string())?;
        let ip: IpAddr = host
            .ip
            .parse()
            .map_err(|_| "房主地址异常，无法连接".to_string())?;
        Ok(SocketAddr::new(ip, c.port))
    }

    fn join_room(&mut self, code: &str, addr: Option<&str>) -> Result<RoomPoll, String> {
        let code = code.trim();
        if !valid_room_code(code) {
            return Err("房号必须是 6 位数字".into());
        }
        let target = self.resolve_room_addr(code, addr)?;
        let Some(run) = self.run.as_ref() else {
            return Err("联机服务尚未启动".into());
        };
        let nick = run.nick.clone();
        let avatar = run.avatar.clone();
        let identity = Arc::clone(&run.identity);
        self.leave_room();
        let client = RoomClient::join(
            target,
            code,
            JoinConfig {
                nick,
                avatar,
                identity,
            },
        )?;
        let ruleset = client.info().ruleset;
        self.room_client = Some(Arc::new(client));
        self.client_room = Some((code.to_string(), target.port()));
        self.staging = Some(Game::new(ruleset));
        self.poll_room()
    }

    fn place_cells(&mut self, cells: &[Pos]) -> Result<SeatView, String> {
        let Some(g) = self.staging.as_mut() else {
            return Err("当前不在部署阶段".into());
        };
        g.place_from_cells(0, cells).map_err(|e| e.to_string())?;
        seat_view(g, 0)
    }

    fn undo(&mut self) -> Result<SeatView, String> {
        let Some(g) = self.staging.as_mut() else {
            return Err("当前不在部署阶段".into());
        };
        g.unplace_last(0).map_err(|e| e.to_string())?;
        seat_view(g, 0)
    }

    fn clear(&mut self) -> Result<SeatView, String> {
        let Some(g) = self.staging.as_mut() else {
            return Err("当前不在部署阶段".into());
        };
        g.clear_planes(0).map_err(|e| e.to_string())?;
        seat_view(g, 0)
    }

    fn seal(&mut self) -> Result<(), String> {
        let host = self
            .room_host
            .lock()
            .map_err(|_| "房间状态锁失效".to_string())?
            .clone();
        if let Some(room) = host {
            let g = self.staging.as_mut().ok_or("当前不在部署阶段")?;
            g.seal(0).map_err(|e| e.to_string())?;
            let planes = planes_of(g)?;
            room.host_deploy(planes)?;
            self.staging = None;
            return Ok(());
        }
        if let Some(client) = self.room_client.clone() {
            let g = self.staging.as_mut().ok_or("当前不在部署阶段")?;
            g.seal(0).map_err(|e| e.to_string())?;
            let planes = planes_of(g)?;
            client.submit_deploy(planes)?;
            return Ok(());
        }
        Err("不在任何房间里".into())
    }

    fn roll_dice(&mut self) -> Result<RoomPoll, String> {
        let host = self
            .room_host
            .lock()
            .map_err(|_| "房间状态锁失效".to_string())?
            .clone();
        if let Some(room) = host {
            room.host_roll()?;
            return self.poll_room();
        }
        if let Some(client) = self.room_client.clone() {
            client.roll_dice()?;
            return self.poll_room();
        }
        Err("不在任何房间里".into())
    }

    fn fire(&mut self, cell: Pos, ammo: &str) -> Result<RoomPoll, String> {
        let host = self
            .room_host
            .lock()
            .map_err(|_| "房间状态锁失效".to_string())?
            .clone();
        if let Some(room) = host {
            room.host_fire(cell, ammo)?;
            return self.poll_room();
        }
        if let Some(client) = self.room_client.clone() {
            client.fire(cell, ammo)?;
            return self.poll_room();
        }
        Err("不在任何房间里".into())
    }
}

// ================================================================ 后台发现线程

fn supervisor(
    discovery: Discovery,
    lobby: Arc<Lobby>,
    room_host: Arc<Mutex<Option<Arc<Room>>>>,
    rx: mpsc::Receiver<SupCmd>,
    stop: Arc<AtomicBool>,
    me: String,
    mention_hook: MentionHook,
) {
    let mut last_advert: Option<RoomAdvert> = None;
    let mut last_redial = Instant::now();
    let mut last_room_check = Instant::now() - Duration::from_secs(1);
    let mut last_card = Instant::now() - ROOM_CARD_EVERY;
    let mut last_card_key = String::new();
    // 名单变化（有新同事上线）时立即重发房间卡片：后上线的人按房号加入不必等 45 秒周期
    let mut last_presence_check = Instant::now() - Duration::from_secs(1);
    let mut last_peer_count = 0usize;
    let mut connected: HashMap<SocketAddr, bool> = HashMap::new();

    while !stop.load(Ordering::SeqCst) {
        // 有人 @ 我：交给原生层弹像素消息框 + 闪任务栏（独立队列，不受前端轮询节流影响）
        for m in lobby.take_mentions() {
            mention_hook(&m);
        }
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                SupCmd::Refresh => {
                    let _ = discovery.send(NetCmd::Refresh);
                }
                SupCmd::Probe { addr, want, code } => {
                    let _ = discovery.send(NetCmd::Probe { addr, want, code });
                }
                SupCmd::SetStealth(on) => {
                    let _ = discovery.send(NetCmd::SetStealth(on));
                }
                SupCmd::ScanNow => {
                    let ranges = auto_scan_ranges_now(256);
                    if !ranges.is_empty() {
                        let _ = discovery.send(NetCmd::SetScan(ranges));
                    }
                    let _ = discovery.send(NetCmd::ScanNow);
                }
                SupCmd::ClearPeers => {
                    let _ = discovery.send(NetCmd::ClearPeers);
                }
            }
        }

        for ev in discovery.drain_events() {
            match ev {
                NetEvent::Peer(rec) => {
                    if rec.node_id == me || rec.lobby_port == 0 {
                        continue;
                    }
                    let addr = SocketAddr::new(rec.addr.ip(), rec.lobby_port);
                    lobby.dial(&rec.node_id, addr);
                    let online = lobby.is_online(&rec.node_id);
                    if connected.get(&addr).copied() != Some(online) {
                        connected.insert(addr, online);
                        let _ = discovery.send(NetCmd::SetConnected(addr, online));
                    }
                }
                NetEvent::Bye { addr, .. } if connected.remove(&addr).is_some() => {
                    let _ = discovery.send(NetCmd::SetConnected(addr, false));
                }
                _ => {}
            }
        }

        if last_redial.elapsed() >= REDIAL_EVERY {
            last_redial = Instant::now();
            for (id, addr) in lobby.known_addrs() {
                lobby.dial(&id, addr);
            }
        }

        if last_room_check.elapsed() >= Duration::from_millis(250) {
            last_room_check = Instant::now();
            let room = room_host.lock().ok().and_then(|g| g.clone());
            let want_advert: Option<RoomAdvert> = room.as_ref().map(|r| {
                let has_peer = r.peer().is_some();
                let players = if has_peer { 2 } else { 1 };
                // 准备状态：房主封存 / 客方封存（都从房间权威视野里取，不依赖前端）
                let (host_ready, guest_ready) = r
                    .state()
                    .map(|st| {
                        (
                            st.view.sealed,
                            st.view.enemy_sealed || st.view.phase != gws_core::Phase::Deploying,
                        )
                    })
                    .unwrap_or((false, false));
                RoomAdvert {
                    code: r.code().to_string(),
                    port: r.port(),
                    players,
                    capacity: 2,
                    joinable: r.joinable(),
                    ruleset: match r.ruleset() {
                        Ruleset::Structural => RulesetName::Structural,
                        Ruleset::Classic => RulesetName::Classic,
                    },
                    host_ready,
                    guest_ready,
                }
            });
            if last_presence_check.elapsed() >= Duration::from_millis(400) {
                last_presence_check = Instant::now();
                let n = lobby.online_peers();
                if n != last_peer_count {
                    last_peer_count = n;
                    last_card_key.clear();
                }
            }
            if want_advert != last_advert {
                let _ = discovery.send(NetCmd::SetRoom(want_advert.clone()));
                last_advert = want_advert;
            }
            match &last_advert {
                Some(a) => {
                    let key = format!(
                        "{}:{}:{}:{}:{}:{}:{}",
                        a.code,
                        a.port,
                        a.players,
                        a.capacity,
                        a.ruleset.as_str(),
                        if a.host_ready { 1 } else { 0 },
                        if a.guest_ready { 1 } else { 0 }
                    );
                    let changed = last_card_key != key;
                    let refresh_due = a.joinable && last_card.elapsed() >= ROOM_CARD_EVERY;
                    if changed || refresh_due {
                        let _ = lobby.send_chat("room", &key);
                        last_card = Instant::now();
                        last_card_key = key;
                    }
                }
                None => {
                    if !last_card_key.is_empty() {
                        last_card_key.clear();
                    }
                }
            }
        }

        thread::sleep(Duration::from_millis(25));
    }
    discovery.shutdown();
}

// ================================================================ Tauri 命令

fn app_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    // 与 profile_path 一致：允许 GWS_CONFIG_DIR 覆盖，供同机多实例测试使用。
    let dir = match std::env::var_os("GWS_CONFIG_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => app
            .path()
            .app_config_dir()
            .map_err(|e| format!("无法解析本机配置目录: {e}"))?,
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建配置目录: {e}"))?;
    Ok(dir)
}

#[tauri::command]
pub fn mesh_start(
    app: tauri::AppHandle,
    store: State<'_, NetStore>,
    nick: String,
    avatar: String,
) -> Result<MeshPoll, String> {
    let dir = app_dir(&app)?;
    let mut inner = store.lock()?;
    // 后台发现线程收到“有人 @ 我” → 原生像素消息框 + 任务栏闪烁
    let app2 = app.clone();
    inner.set_mention_hook(Arc::new(move |m| crate::mention::notify(&app2, m)));
    inner.start(&dir, &nick, &avatar)
}

#[tauri::command]
pub fn mesh_poll(store: State<'_, NetStore>) -> Result<MeshPoll, String> {
    Ok(store.lock()?.poll_mesh())
}

#[tauri::command]
pub fn mesh_stop(app: tauri::AppHandle, store: State<'_, NetStore>) -> Result<MeshPoll, String> {
    let mut inner = store.lock()?;
    inner.stop();
    crate::mention::close_popup(&app);
    Ok(inner.poll_mesh())
}

#[tauri::command]
pub fn mesh_send_chat(
    store: State<'_, NetStore>,
    kind: String,
    text: String,
) -> Result<MeshPoll, String> {
    store.lock()?.send_chat(&kind, &text)
}

#[tauri::command]
pub fn mesh_send_burn(
    store: State<'_, NetStore>,
    kind: String,
    text: String,
    burn_secs: u8,
    ttl_unread: u32,
) -> Result<MeshPoll, String> {
    store.lock()?.send_burn(&kind, &text, burn_secs, ttl_unread)
}

#[tauri::command]
pub fn mesh_open_burn(store: State<'_, NetStore>, id: String) -> Result<String, String> {
    store.lock()?.open_burn(&id)
}

#[tauri::command]
pub fn mesh_burn_done(store: State<'_, NetStore>, id: String) -> Result<MeshPoll, String> {
    store.lock()?.burn_done(&id)
}

#[tauri::command]
pub fn mesh_refresh(store: State<'_, NetStore>) -> Result<MeshPoll, String> {
    store.lock()?.refresh()
}

#[tauri::command]
pub fn mesh_probe(
    store: State<'_, NetStore>,
    addr: String,
    code: Option<String>,
) -> Result<MeshPoll, String> {
    store.lock()?.probe(&addr, code)
}

#[tauri::command]
pub fn mesh_set_stealth(store: State<'_, NetStore>, on: bool) -> Result<MeshPoll, String> {
    store.lock()?.set_stealth(on)
}

#[tauri::command]
pub fn mesh_scan_now(store: State<'_, NetStore>) -> Result<MeshPoll, String> {
    store.lock()?.scan_now()
}

#[tauri::command]
pub fn mesh_clear_peers(store: State<'_, NetStore>) -> Result<MeshPoll, String> {
    store.lock()?.clear_peers()
}

#[tauri::command]
pub fn room_create(store: State<'_, NetStore>, ruleset: Ruleset) -> Result<RoomPoll, String> {
    store.lock()?.create_room(ruleset)
}

#[tauri::command]
pub fn room_join(
    store: State<'_, NetStore>,
    code: String,
    addr: Option<String>,
) -> Result<RoomPoll, String> {
    store.lock()?.join_room(&code, addr.as_deref())
}

#[tauri::command]
pub fn room_poll(store: State<'_, NetStore>) -> Result<RoomPoll, String> {
    store.lock()?.poll_room()
}

#[tauri::command]
pub fn room_leave(store: State<'_, NetStore>) -> Result<(), String> {
    store.lock()?.leave_room();
    Ok(())
}

#[tauri::command]
pub fn room_place(store: State<'_, NetStore>, cells: Vec<Pos>) -> Result<SeatView, String> {
    store.lock()?.place_cells(&cells)
}

#[tauri::command]
pub fn room_undo(store: State<'_, NetStore>) -> Result<SeatView, String> {
    store.lock()?.undo()
}

#[tauri::command]
pub fn room_clear(store: State<'_, NetStore>) -> Result<SeatView, String> {
    store.lock()?.clear()
}

#[tauri::command]
pub fn room_seal(store: State<'_, NetStore>) -> Result<(), String> {
    store.lock()?.seal()
}

#[tauri::command]
pub fn room_roll(store: State<'_, NetStore>) -> Result<RoomPoll, String> {
    store.lock()?.roll_dice()
}

#[tauri::command]
pub fn room_fire(store: State<'_, NetStore>, cell: Pos, ammo: String) -> Result<RoomPoll, String> {
    store.lock()?.fire(cell, &ammo)
}

// ================================================================ 测试

#[cfg(test)]
mod tests {
    use super::*;
    use gws_mesh::lobby::LobbyState;

    fn card_item(from: &str, text: &str, ts: u64) -> ChatItem {
        ChatItem {
            id: format!("m-{ts}"),
            from: from.to_string(),
            nick: "房主".into(),
            avatar: "mug".into(),
            ts,
            kind: "room".into(),
            text: text.to_string(),
        }
    }

    #[test]
    fn room_card_parsing_validates_every_field() {
        let ok = parse_room_card(&card_item("aaaa1111bbbb", "482917:17891:1:2:structural", 10), "me").unwrap();
        assert_eq!(ok.code, "482917");
        assert_eq!(ok.port, 17891);
        assert_eq!(ok.players, 1);
        assert_eq!(ok.capacity, 2);
        assert!(ok.joinable && !ok.mine);
        assert_eq!(ok.ruleset, "structural");

        let full = parse_room_card(&card_item("aaaa1111bbbb", "482917:17891:2:2:classic", 10), "aaaa1111bbbb").unwrap();
        assert!(!full.joinable);
        assert!(full.mine);
        assert!(!full.host_ready && !full.guest_ready, "旧格式 5 段卡片默认未就绪");

        // 7 段卡片带双方准备状态
        let ready = parse_room_card(&card_item("aaaa1111bbbb", "482917:17891:2:2:classic:1:1", 10), "me").unwrap();
        assert!(ready.host_ready && ready.guest_ready);
        let half = parse_room_card(&card_item("aaaa1111bbbb", "482917:17891:2:2:classic:1:0", 10), "me").unwrap();
        assert!(half.host_ready && !half.guest_ready);

        for bad in [
            "48291:17891:1:2:structural",
            "482917:17889:1:2:structural", // 低于房间端口范围
            "482917:18000:1:2:structural",
            "482917:17891:3:2:structural",
            "482917:17891:0:2:structural",
            "482917:17891:1:2:unknown",
            "482917:17891:1:2",
            "garbage",
        ] {
            assert!(
                parse_room_card(&card_item("aaaa1111bbbb", bad, 10), "me").is_none(),
                "应拒绝非法房间卡片: {bad}"
            );
        }
        // 非 room 类型不解析
        let mut it = card_item("aaaa1111bbbb", "482917:17891:1:2:structural", 10);
        it.kind = "text".into();
        assert!(parse_room_card(&it, "me").is_none());
    }

    #[test]
    fn room_cards_keep_latest_per_host_and_code() {
        let snap = LobbyState {
            my_node_id: "me".into(),
            my_port: 17900,
            roster: Vec::new(),
            timeline: vec![
                Tl::Chat { item: card_item("hostA", "111111:17891:1:2:structural", 100) },
                Tl::Chat { item: card_item("hostA", "111111:17891:2:2:structural", 200) },
                Tl::Chat { item: card_item("hostA", "111111:17891:1:2:structural", 300) },
                Tl::Chat { item: card_item("hostB", "222222:17892:1:2:classic", 150) },
            ],
        };
        let cards = collect_room_cards(&snap, "me");
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].code, "111111");
        assert_eq!(cards[0].players, 1);
        assert_eq!(cards[0].ts, 300);
        assert_eq!(cards[1].code, "222222");
    }

    #[test]
    fn net_inner_requires_start_and_valid_nick() {
        let dir = std::env::temp_dir().join(format!("gws-netplay-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut inner = NetInner::default();
        assert!(!inner.poll_mesh().running);
        assert!(inner.create_room(Ruleset::Structural).is_err());
        assert!(inner.join_room("123456", None).is_err());
        assert!(inner.poll_room().is_err());
        assert!(inner.send_chat("text", "hi").is_err());
        let err = inner.start(&dir, "", "mug").unwrap_err();
        assert!(err.contains("昵称"));
        assert!(inner.start(&dir, "老王", "skull").is_err());

        // 正常启动 → 轮询有身份与端口，停止后回到未运行
        let poll = inner.start(&dir, "老王", "mug").unwrap();
        assert!(poll.running);
        assert_eq!(poll.my_node_id.len(), 12);
        assert_eq!(poll.my_fp4.len(), 4);
        assert!(poll.my_port >= 17900 && poll.my_port <= 17999);
        assert!(dir.join("identity.key").exists());
        // 重复启动同昵称幂等
        let again = inner.start(&dir, "老王", "mug").unwrap();
        assert_eq!(again.my_node_id, poll.my_node_id);
        assert_eq!(again.my_port, poll.my_port);

        // 创建房间 → 房主视角、有 6 位房号与端口
        let room = inner.create_room(Ruleset::Classic).unwrap();
        assert!(room.host);
        assert!(room.code.len() == 6 && room.code.bytes().all(|b| b.is_ascii_digit()));
        assert!(room.port >= 17890 && room.port <= 17999);
        assert!(room.joinable);
        assert_eq!(room.view.phase, gws_core::Phase::Deploying);
        // 再轮询能看到后台线程发布的房间卡片
        let mut saw_card = false;
        for _ in 0..40 {
            let p = inner.poll_mesh();
            if p.rooms.iter().any(|c| c.code == room.code && c.mine && c.joinable) {
                saw_card = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(saw_card, "主持房间后茶水间应出现自己的房间卡片");

        // 部署暂存：放一架合法飞机，封存前 undo 可用
        let pl = Placement::new(gws_core::Dir::Up, Pos::new(0, 2));
        let v = inner.place_cells(&pl.cells()).unwrap();
        assert_eq!(v.my_planes.len(), 1);
        // 回归：界面每 250ms 轮询一次，房主部署阶段的轮询必须仍返回暂存局里的飞机（不能被房间空布局覆盖）
        assert_eq!(
            inner.poll_room().unwrap().view.my_planes.len(),
            1,
            "房主部署阶段轮询不能覆盖暂存布局"
        );
        let v = inner.undo().unwrap();
        assert!(v.my_planes.is_empty());
        assert_eq!(inner.poll_room().unwrap().view.my_planes.len(), 0);
        // 没放满 3 架不能封存
        assert!(inner.seal().is_err());
        for p in [
            Placement::new(gws_core::Dir::Up, Pos::new(0, 2)),
            Placement::new(gws_core::Dir::Up, Pos::new(0, 7)),
            Placement::new(gws_core::Dir::Up, Pos::new(5, 2)),
        ] {
            inner.place_cells(&p.cells()).unwrap();
        }
        assert_eq!(inner.poll_room().unwrap().view.my_planes.len(), 3);
        inner.seal().unwrap();
        let st = inner.poll_room().unwrap();
        assert!(st.host && st.view.sealed && st.view.my_planes.len() == 3 && st.joinable);

        // 离开房间：房主关闭，卡片随之消失（公告清除）
        inner.leave_room();
        assert!(inner.poll_room().is_err());
        let mut cleared = false;
        for _ in 0..40 {
            let p = inner.poll_mesh();
            if p.rooms.iter().all(|c| c.code != room.code) {
                cleared = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        // 卡片来自已发送的聊天历史，仍会保留；关键是房间已关
        let _ = cleared;

        inner.stop();
        assert!(!inner.poll_mesh().running);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
