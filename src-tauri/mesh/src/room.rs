//! 6 位房号联机房间：主机持权威 [`Game`]，加入者只拿自己的视野 [`SeatView`]。
//!
//! 握手链路（TCP → WebSocket 升级 → SPAKE2 房号口令绑定 → Noise_XX）：
//!
//! ```text
//! 加入者                                     房主
//!   │ ── ws upgrade ───────────────────────▶ │
//!   │ ── spake2 A（房号当口令） ───────────▶ │
//!   │ ◀───────────────────── spake2 B ───── │
//!   │   两端各自得到 32 字节共享密钥 → room_prologue(房号, 密钥) 作为 Noise prologue
//!   │ ── Noise_XX m1 ──────────────────────▶ │
//!   │ ◀───────────────────── m2 ─────────── │
//!   │ ── m3 ───────────────────────────────▶ │
//!   │ ── Join{昵称,头像,身份公钥} ─────────▶ │
//!   │ ◀──────────────── Joined{座位,安全码} │
//!   │ ◀──────────────── Sync{视野} ──────── │
//! ```
//!
//! 房号错 → SPAKE2 密钥不同 → Noise prologue 不同 → 握手必败，拿不到任何对局信息。

use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use gws_core::{Game, Phase, Placement, Pos, Ruleset, ShotReport, Weapon};
use rand::Rng;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::id::{fp4_of, safety_code, valid_pub_hex, Identity};
use crate::lobby::now_ms;
use crate::proto::{
    PROTO, RoomMsg, SeatView, norm_report, norm_side, seat_view, valid_avatar, valid_nick,
};
use crate::secure::{
    Recv, SecureConn, Ws, noise_initiator, noise_responder, random32, room_prologue, set_read_timeout,
    spake_begin, tcp_connect, ws_client, ws_recv, ws_send, ws_server,
};

/// 房间端口范围（与 `gws-net::wire::ROOM_PORT_RANGE` 一致）。
pub const ROOM_PORT_RANGE: std::ops::RangeInclusive<u16> = 17890..=17999;

const PING_EVERY: Duration = Duration::from_secs(3);
const DEAD_AFTER: Duration = Duration::from_secs(12);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// 双方就绪后的同步准备倒计时（毫秒）。主机在发 `Ready` 后与加入者同时开始计时，
/// 归零才掷骰并发 `Dice`，保证两台设备的「准备 → 倒计时 → 先手」节奏一致。
pub const READY_MS: u32 = 5000;

pub fn valid_room_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())
}

/// 房主开局配置。
#[derive(Clone)]
pub struct RoomConfig {
    pub nick: String,
    pub avatar: String,
    pub identity: Arc<Identity>,
    pub ruleset: Ruleset,
    /// `0` = 在 [`ROOM_PORT_RANGE`] 里找一个空闲端口。
    pub port: u16,
    /// `None` = 随机 6 位房号（测试可固定）。
    pub code: Option<String>,
}

/// 加入者连接配置。
#[derive(Clone)]
pub struct JoinConfig {
    pub nick: String,
    pub avatar: String,
    pub identity: Arc<Identity>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomPeer {
    pub nick: String,
    pub avatar: String,
    pub fp4: String,
    pub safety: String,
}

/// 房主端的房间快照。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomState {
    pub code: String,
    pub port: u16,
    pub ruleset: Ruleset,
    /// 主机（座位 0）视角的当前视野。
    pub view: SeatView,
    pub peer: Option<RoomPeer>,
    pub joinable: bool,
}

/// 加入者拿到的房间信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinedInfo {
    pub seat: u8,
    pub ruleset: Ruleset,
    pub host_nick: String,
    pub host_avatar: String,
    pub host_fp4: String,
    pub host_id_pub: String,
    pub safety: String,
}

/// 房间事件（已归一化为“本机 = 0 / 对手 = 1”）。
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoomEvent {
    ClientJoined { peer: RoomPeer },
    DeployAck,
    DeployError { reason: String },
    OpponentDeployed,
    /// 双方就绪，开始同步准备倒计时（毫秒）。
    Ready { ms: u32 },
    /// 掷骰阶段状态同步：`mine` = 本机是否已点「掷骰子」，`opp` = 对手是否已点。
    DiceWait { mine: bool, opp: bool },
    Dice { a: u8, b: u8, first: u8 },
    Shot { report: ShotReport, view: SeatView, ammo: String },
    FireErr { reason: String },
    Left { reason: String },
}

fn parse_weapon(ammo: &str) -> Result<Weapon, String> {
    match ammo {
        "cannon" => Ok(Weapon::Cannon),
        "paper" | "pencil" | "poop" | "coffee" | "slipper" | "fish" => Ok(Weapon::Ammo),
        _ => Err("未知弹药".into()),
    }
}

fn send_msg(ws: &mut Ws, conn: &mut SecureConn, msg: &RoomMsg) -> Result<(), String> {
    let plain = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
    let frame = conn.seal(&plain)?;
    ws_send(ws, &frame)
}

fn bind_room(port: u16) -> Result<TcpListener, String> {
    if port != 0 {
        if !ROOM_PORT_RANGE.contains(&port) {
            return Err("房间端口必须在 17890–17999 之间".into());
        }
        return TcpListener::bind(SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), port))
            .map_err(|e| format!("房间端口 {port} 绑定失败: {e}"));
    }
    for p in ROOM_PORT_RANGE {
        if let Ok(l) = TcpListener::bind(SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), p)) {
            return Ok(l);
        }
    }
    Err("17890–17999 没有空闲端口".into())
}

fn random_code() -> String {
    let n: u32 = rand::thread_rng().gen_range(100_000..=999_999);
    n.to_string()
}

fn read_frame_deadline(ws: &mut Ws, deadline: Duration) -> Result<Vec<u8>, String> {
    let start = Instant::now();
    loop {
        match ws_recv(ws) {
            Recv::Data(d) => return Ok(d),
            Recv::Timeout => {
                if start.elapsed() >= deadline {
                    return Err("握手超时".into());
                }
            }
            Recv::Closed => return Err("连接已断开".into()),
        }
    }
}

fn recv_msg_deadline(ws: &mut Ws, conn: &mut SecureConn, deadline: Duration) -> Option<RoomMsg> {
    let start = Instant::now();
    loop {
        if start.elapsed() >= deadline {
            return None;
        }
        match ws_recv(ws) {
            Recv::Data(frame) => {
                let plain = conn.open(&frame).ok()?;
                let msg: RoomMsg = serde_json::from_slice(&plain).ok()?;
                if msg.validate().is_err() {
                    return None;
                }
                return Some(msg);
            }
            Recv::Timeout => {
                if start.elapsed() >= deadline {
                    return None;
                }
            }
            Recv::Closed => return None,
        }
    }
}

// ================================================================ 主机端

struct ClientLink {
    conn_id: u64,
    out: Sender<RoomMsg>,
    peer: RoomPeer,
}

struct HostState {
    game: Game,
    /// 房主自己封存过的布局（对方中途离开、仍在部署阶段时用于重开一局）。
    host_planes: Option<Vec<Placement>>,
    client: Option<ClientLink>,
    events: Vec<RoomEvent>,
    /// 掷骰阶段：房主已点「掷骰子」。
    dice_host_rolled: bool,
    /// 掷骰阶段：加入者已点「掷骰子」。
    dice_guest_rolled: bool,
    /// 倒计时归零后骰子已摆上桌（等待双方各点一次掷骰子）。
    dice_armed: bool,
}

struct HostShared {
    cfg: RoomConfig,
    code: String,
    port: u16,
    state: Mutex<HostState>,
    stop: AtomicBool,
    next_conn: AtomicU64,
    /// 双方已就绪、倒计时线程已启动（防重复触发）。
    ready_started: AtomicBool,
}

fn lock_state(shared: &HostShared) -> Result<std::sync::MutexGuard<'_, HostState>, String> {
    shared.state.lock().map_err(|_| "房间状态锁失效".to_string())
}

impl HostShared {
    fn reject(ws: &mut Ws, conn: &mut SecureConn, reason: &str) {
        let _ = send_msg(ws, conn, &RoomMsg::Rejected { reason: reason.to_string() });
    }

    fn send_to_client(st: &HostState, msg: RoomMsg) {
        if let Some(c) = &st.client {
            let _ = c.out.send(msg);
        }
    }

    /// 客户端断开：清掉链接、重置对局（仍允许重新加入）、写 Left 事件。
    fn drop_client(shared: &HostShared, conn_id: u64, reason: String) {
        drop_client_after_disconnect(shared, conn_id, reason);
    }

    /// 倒计时归零：骰子摆上桌，等双方各点一次「掷骰子」；此时还不揭晓点数。
    fn arm_dice(shared: &Arc<HostShared>) -> bool {
        if shared.stop.load(Ordering::SeqCst) {
            return false;
        }
        let Ok(mut st) = shared.state.lock() else { return false };
        if st.game.phase() != Phase::Ready || st.client.is_none() {
            return false;
        }
        if st.game.begin_roll().is_err() {
            return false;
        }
        st.dice_armed = true;
        st.dice_host_rolled = false;
        st.dice_guest_rolled = false;
        // 通知加入者：骰子摆上桌（first=2 为摆桌标记），并告知双方都还没掷
        if let Ok(v1) = seat_view(&st.game, 1) {
            Self::send_to_client(
                &st,
                RoomMsg::Dice {
                    a: 0,
                    b: 0,
                    first: 2,
                    view: v1,
                },
            );
        }
        Self::send_to_client(
            &st,
            RoomMsg::DiceWait {
                host_rolled: false,
                guest_rolled: false,
            },
        );
        // 房主端自己也会收到 Dice 摆桌事件（由前端展示骰卡）
        st.events.push(RoomEvent::Dice {
            a: 0,
            b: 0,
            first: 2,
        });
        true
    }

    /// 双方都点过「掷骰子」后揭晓：生成一对不等的点数，归一化到各自视角，推进对局。
    fn reveal_dice(shared: &Arc<HostShared>) -> bool {
        loop {
            if shared.stop.load(Ordering::SeqCst) {
                return false;
            }
            let Ok(mut st) = shared.state.lock() else { return false };
            if st.game.phase() != Phase::Rolling || st.client.is_none() {
                return false;
            }
            let (a, b) = {
                let mut rng = rand::thread_rng();
                loop {
                    let a: u8 = rng.gen_range(1..=6);
                    let b: u8 = rng.gen_range(1..=6);
                    if a != b {
                        break (a, b);
                    }
                }
            };
            let first = if a > b { 0u8 } else { 1u8 };
            match st.game.apply_dice(a, b) {
                Ok(Some(_)) => {
                    if let Ok(v1) = seat_view(&st.game, 1) {
                        Self::send_to_client(
                            &st,
                            RoomMsg::Dice {
                                a,
                                b,
                                first: norm_side(first, 1),
                                view: v1,
                            },
                        );
                        st.events.push(RoomEvent::Dice {
                            a,
                            b,
                            first: norm_side(first, 0),
                        });
                        st.dice_host_rolled = false;
                        st.dice_guest_rolled = false;
                        st.dice_armed = false;
                        return true;
                    }
                    return false;
                }
                Ok(None) => continue, // 平手：再掷一次
                Err(_) => return false,
            }
        }
    }

    /// 房主端点了「掷骰子」。
    fn host_roll(shared: &Arc<HostShared>) -> bool {
        let Ok(mut st) = shared.state.lock() else { return false };
        if !st.dice_armed || st.dice_host_rolled {
            return false;
        }
        st.dice_host_rolled = true;
        Self::send_to_client(
            &st,
            RoomMsg::DiceWait {
                host_rolled: true,
                guest_rolled: st.dice_guest_rolled,
            },
        );
        // 房主端自己也要收到「谁已掷」的状态（mine = 房主已掷，opp = 加入者已掷）
        let guest_rolled = st.dice_guest_rolled;
        st.events.push(RoomEvent::DiceWait {
            mine: true,
            opp: guest_rolled,
        });
        let both = st.dice_host_rolled && st.dice_guest_rolled;
        drop(st);
        if both {
            Self::reveal_dice(shared);
        }
        true
    }

    /// 加入者端点了「掷骰子」（从 reader_loop 收到 RollDice）。
    fn guest_roll(shared: &Arc<HostShared>) -> bool {
        let Ok(mut st) = shared.state.lock() else { return false };
        if !st.dice_armed || st.dice_guest_rolled {
            return false;
        }
        st.dice_guest_rolled = true;
        Self::send_to_client(
            &st,
            RoomMsg::DiceWait {
                host_rolled: st.dice_host_rolled,
                guest_rolled: true,
            },
        );
        // 房主端自己也要收到状态：mine = 房主已掷，opp = 加入者（对方）已掷
        let host_rolled = st.dice_host_rolled;
        st.events.push(RoomEvent::DiceWait {
            mine: host_rolled,
            opp: true,
        });
        let both = st.dice_host_rolled && st.dice_guest_rolled;
        drop(st);
        if both {
            Self::reveal_dice(shared);
        }
        true
    }

    /// 双方都封存且对方在场时进入「准备倒计时」：先发 `Ready{ms}`，等倒计时归零再掷骰。
    /// 倒计时期间若对方离开、房间关闭则取消。
    fn maybe_start(shared: &Arc<HostShared>, st: &mut HostState) {
        if st.game.phase() != Phase::Ready || st.client.is_none() {
            return;
        }
        if shared.ready_started.swap(true, Ordering::SeqCst) {
            return;
        }
        // 先发 Ready 给加入者，并写主机事件
        Self::send_to_client(st, RoomMsg::Ready { ms: READY_MS });
        st.events.push(RoomEvent::Ready { ms: READY_MS });
        // 启动倒计时线程（归零后用房间锁掷骰）
        let sh = Arc::clone(shared);
        let _ = thread::Builder::new()
            .name("gws-room-ready".into())
            .spawn(move || {
                thread::sleep(Duration::from_millis(READY_MS as u64));
                if sh.stop.load(Ordering::SeqCst) {
                    return;
                }
                HostShared::arm_dice(&sh);
            });
    }

    /// 对方在部署阶段离开：重置对局到只剩房主自己的已封存布局，房间重新可加入。
    fn reset_for_new_client(st: &mut HostState) {
        let rules = st.game.rules();
        let mut game = Game::new(rules);
        if let Some(planes) = st.host_planes.clone() {
            let mut ok = true;
            for pl in &planes {
                if game.place(0, *pl).is_err() {
                    ok = false;
                    break;
                }
            }
            if ok && game.seal(0).is_ok() {
                // 保留房主布局
            } else {
                game = Game::new(rules);
            }
        }
        st.game = game;
    }
}

pub struct Room {
    shared: Arc<HostShared>,
    accept: Mutex<Option<JoinHandle<()>>>,
}

impl Room {
    /// 开一个房间：绑定端口、生成/校验房号、启动接受连接的后台线程。
    pub fn host(cfg: RoomConfig) -> Result<Room, String> {
        if !valid_nick(&cfg.nick) || !valid_avatar(&cfg.avatar) {
            return Err("本机昵称或头像非法".into());
        }
        let code = match &cfg.code {
            Some(c) => {
                if !valid_room_code(c) {
                    return Err("房号必须是 6 位数字".into());
                }
                c.clone()
            }
            None => random_code(),
        };
        let listener = bind_room(cfg.port)?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let ruleset = cfg.ruleset;
        let shared = Arc::new(HostShared {
            cfg,
            code,
            port,
            state: Mutex::new(HostState {
                game: Game::new(ruleset),
                host_planes: None,
                client: None,
                events: Vec::new(),
                dice_host_rolled: false,
                dice_guest_rolled: false,
                dice_armed: false,
            }),
            stop: AtomicBool::new(false),
            next_conn: AtomicU64::new(1),
            ready_started: AtomicBool::new(false),
        });
        let s2 = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("gws-room-accept".into())
            .spawn(move || accept_loop(listener, s2))
            .map_err(|e| e.to_string())?;
        Ok(Room {
            shared,
            accept: Mutex::new(Some(handle)),
        })
    }

    pub fn code(&self) -> &str {
        &self.shared.code
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    pub fn ruleset(&self) -> Ruleset {
        self.shared.cfg.ruleset
    }

    pub fn host_nick(&self) -> &str {
        &self.shared.cfg.nick
    }

    pub fn host_avatar(&self) -> &str {
        &self.shared.cfg.avatar
    }

    pub fn host_fp4(&self) -> String {
        self.shared.cfg.identity.fp4()
    }

    /// 房间当前是否可加入（尚未开局 且 没有对方在线）。
    pub fn joinable(&self) -> bool {
        match self.shared.state.lock() {
            Ok(st) => {
                !self.shared.stop.load(Ordering::SeqCst)
                    && st.client.is_none()
                    && st.game.phase() == Phase::Deploying
            }
            Err(_) => false,
        }
    }

    pub fn peer(&self) -> Option<RoomPeer> {
        self.shared
            .state
            .lock()
            .ok()
            .and_then(|st| st.client.as_ref().map(|c| c.peer.clone()))
    }

    /// 房主端快照（主机视角）。
    pub fn state(&self) -> Result<RoomState, String> {
        let st = lock_state(&self.shared)?;
        let view = seat_view(&st.game, 0)?;
        Ok(RoomState {
            code: self.shared.code.clone(),
            port: self.shared.port,
            ruleset: self.shared.cfg.ruleset,
            view,
            peer: st.client.as_ref().map(|c| c.peer.clone()),
            joinable: !self.shared.stop.load(Ordering::SeqCst)
                && st.client.is_none()
                && st.game.phase() == Phase::Deploying,
        })
    }

    pub fn view(&self) -> Result<SeatView, String> {
        let st = lock_state(&self.shared)?;
        seat_view(&st.game, 0)
    }

    pub fn take_events(&self) -> Vec<RoomEvent> {
        match self.shared.state.lock() {
            Ok(mut st) => std::mem::take(&mut st.events),
            Err(_) => Vec::new(),
        }
    }

    /// 房主提交自己的 3 架飞机并封存。对方已在场且也已封存时立即自动掷骰。
    pub fn host_deploy(&self, planes: Vec<Placement>) -> Result<(), String> {
        if planes.len() != gws_core::PLANES_PER_SIDE {
            return Err("必须提交恰好 3 架飞机".into());
        }
        let mut st = lock_state(&self.shared)?;
        if st.game.phase() != Phase::Deploying {
            return Err("当前不是部署阶段".into());
        }
        if st.game.side(0).map(|s| s.sealed).unwrap_or(false) {
            return Err("己方已封存".into());
        }
        let _ = st.game.clear_planes(0);
        for pl in &planes {
            if let Err(e) = st.game.place(0, *pl) {
                let _ = st.game.clear_planes(0);
                return Err(e.to_string());
            }
        }
        st.game.seal(0).map_err(|e| e.to_string())?;
        st.host_planes = Some(planes);
        st.events.push(RoomEvent::DeployAck);
        if st.client.is_some()
            && let Ok(v1) = seat_view(&st.game, 1)
        {
            // 房主先就绪：立刻让加入者看到「对手已准备」（视野里 enemy_sealed=true）。
            // 注意：不向房主自己推 OpponentDeployed，否则房主端会误显示「对手已准备」。
            HostShared::send_to_client(&st, RoomMsg::HostReady { view: v1 });
        }
        HostShared::maybe_start(&self.shared, &mut st);
        Ok(())
    }

    /// 房主点了「掷骰子」：记录本方已掷；若加入者也已掷则揭晓点数与先手。
    pub fn host_roll(&self) -> Result<(), String> {
        if HostShared::host_roll(&self.shared) {
            Ok(())
        } else {
            Err("当前不能掷骰（骰子尚未摆上桌或已掷过）".into())
        }
    }

    /// 房主开炮（`ammo = "cannon"` 为人间大炮，其余为普通弹药名）。
    pub fn host_fire(&self, cell: Pos, ammo: &str) -> Result<ShotReport, String> {
        let weapon = parse_weapon(ammo)?;
        if !cell.in_bounds() {
            return Err("坐标越界".into());
        }
        let mut st = lock_state(&self.shared)?;
        if st.client.is_none() {
            return Err("对方已离开".into());
        }
        if st.game.phase() != Phase::Playing {
            return Err("当前不是对战阶段".into());
        }
        if st.game.turn() != 0 {
            return Err("还没轮到你".into());
        }
        let rep = st.game.fire(0, cell, weapon).map_err(|e| e.to_string())?;
        let v0 = seat_view(&st.game, 0)?;
        let v1 = seat_view(&st.game, 1)?;
        let for_host = norm_report(&rep, 0);
        HostShared::send_to_client(
            &st,
            RoomMsg::Shot {
                report: norm_report(&rep, 1),
                view: v1,
                ammo: ammo.to_string(),
            },
        );
        st.events.push(RoomEvent::Shot {
            report: for_host.clone(),
            view: v0,
            ammo: ammo.to_string(),
        });
        Ok(for_host)
    }

    pub fn shutdown(&self) {
        if self.shared.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(st) = self.shared.state.lock() {
            HostShared::send_to_client(
                &st,
                RoomMsg::Bye {
                    reason: "房主已关闭房间".into(),
                },
            );
        }
        thread::sleep(Duration::from_millis(40));
        if let Ok(mut st) = self.shared.state.lock() {
            st.client = None;
        }
        if let Ok(mut g) = self.accept.lock()
            && let Some(h) = g.take()
        {
            let _ = h.join();
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<HostShared>) {
    let _ = listener.set_nonblocking(true);
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                let _ = stream.set_nonblocking(false);
                let sh = Arc::clone(&shared);
                let _ = thread::Builder::new()
                    .name("gws-room-join".into())
                    .spawn(move || serve_join(stream, sh));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => thread::sleep(Duration::from_millis(15)),
        }
    }
}

fn serve_join(stream: TcpStream, shared: Arc<HostShared>) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(4000)));
    let Ok(mut ws) = ws_server(stream) else { return };

    // ---- SPAKE2（B 方：房主） ----
    let (half, msg_b) = spake_begin(false, &shared.code);
    let Ok(msg_a) = read_frame_deadline(&mut ws, HANDSHAKE_TIMEOUT) else { return };
    if msg_a.len() > 512 {
        return;
    }
    if ws_send(&mut ws, &msg_b).is_err() {
        return;
    }
    let Ok(spake_key) = half.finish(&msg_a) else { return };
    let prologue = room_prologue(&shared.code, &spake_key);

    // ---- Noise_XX（responder） ----
    let mut static_key = random32();
    let Ok(mut conn) = noise_responder(&mut ws, &static_key, &prologue) else { return };
    static_key.zeroize();

    let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(5000)));
    let Some(first) = recv_msg_deadline(&mut ws, &mut conn, HANDSHAKE_TIMEOUT) else { return };
    let (proto, nick, avatar, id_pub, fp4) = match first {
        RoomMsg::Join {
            proto,
            nick,
            avatar,
            id_pub,
            fp4,
        } => (proto, nick, avatar, id_pub, fp4),
        _ => {
            HostShared::reject(&mut ws, &mut conn, "握手消息非法");
            return;
        }
    };
    if proto != PROTO {
        HostShared::reject(
            &mut ws,
            &mut conn,
            &format!("版本不一致（对方协议 {proto}，房主协议 {PROTO}）"),
        );
        return;
    }
    if !valid_nick(&nick) || !valid_avatar(&avatar) {
        HostShared::reject(&mut ws, &mut conn, "昵称或头像非法");
        return;
    }
    if !valid_pub_hex(&id_pub) || fp4_of(&id_pub) != fp4 {
        HostShared::reject(&mut ws, &mut conn, "身份指纹校验失败");
        return;
    }

    let host_pub = shared.cfg.identity.public_hex();
    let safety = safety_code(&host_pub, &id_pub).display();
    let conn_id = shared.next_conn.fetch_add(1, Ordering::SeqCst);

    let (tx, rx) = std::sync::mpsc::channel::<RoomMsg>();
    {
        let Ok(mut st) = shared.state.lock() else { return };
        if shared.stop.load(Ordering::SeqCst) {
            HostShared::reject(&mut ws, &mut conn, "房间已关闭");
            return;
        }
        if st.client.is_some() {
            HostShared::reject(&mut ws, &mut conn, "房间已满（只支持 2 人）");
            return;
        }
        if st.game.phase() != Phase::Deploying {
            HostShared::reject(&mut ws, &mut conn, "对局已开始，无法加入");
            return;
        }
        let Ok(view) = seat_view(&st.game, 1) else {
            HostShared::reject(&mut ws, &mut conn, "对局状态异常");
            return;
        };
        let peer = RoomPeer {
            nick: nick.clone(),
            avatar: avatar.clone(),
            fp4: fp4.clone(),
            safety: safety.clone(),
        };
        let joined = RoomMsg::Joined {
            seat: 1,
            ruleset: shared.cfg.ruleset,
            host_nick: shared.cfg.nick.clone(),
            host_avatar: shared.cfg.avatar.clone(),
            host_fp4: shared.cfg.identity.fp4(),
            host_id_pub: host_pub,
            safety,
        };
        let _ = tx.send(joined);
        let _ = tx.send(RoomMsg::Sync { view });
        st.client = Some(ClientLink {
            conn_id,
            out: tx,
            peer: peer.clone(),
        });
        st.events.push(RoomEvent::ClientJoined { peer });
    }
    client_loop(shared, conn_id, ws, conn, rx);
}

fn client_loop(
    shared: Arc<HostShared>,
    conn_id: u64,
    mut ws: Ws,
    mut conn: SecureConn,
    rx: Receiver<RoomMsg>,
) {
    set_read_timeout(&ws, 20);
    let mut last_rx = Instant::now();
    let mut last_ping = Instant::now();
    let mut reason: Option<String> = None;
    'outer: loop {
        // 先把已排队的消息发出去（包括 shutdown 时排队的 Bye）
        loop {
            match rx.try_recv() {
                Ok(m) => {
                    if send_msg(&mut ws, &mut conn, &m).is_err() {
                        reason = Some("发送失败，对方可能已断开".into());
                        break 'outer;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break 'outer,
            }
        }
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        if last_ping.elapsed() >= PING_EVERY {
            last_ping = Instant::now();
            let _ = send_msg(&mut ws, &mut conn, &RoomMsg::Ping { ts: now_ms() });
        }
        if last_rx.elapsed() >= DEAD_AFTER {
            reason = Some("对方超时无响应".into());
            break;
        }
        match ws_recv(&mut ws) {
            Recv::Data(frame) => {
                let Ok(plain) = conn.open(&frame) else { break };
                let Ok(msg) = serde_json::from_slice::<RoomMsg>(&plain) else { break };
                if msg.validate().is_err() {
                    break;
                }
                last_rx = Instant::now();
                match msg {
                    RoomMsg::Ping { ts } => {
                        let _ = send_msg(&mut ws, &mut conn, &RoomMsg::Pong { ts });
                    }
                    RoomMsg::Pong { .. } | RoomMsg::Sync { .. } | RoomMsg::Joined { .. } => {}
                    RoomMsg::Bye { reason: r } => {
                        reason = Some(r);
                        break;
                    }
                    RoomMsg::DeploySubmit { planes } => {
                        handle_deploy_submit(&shared, conn_id, planes, &mut ws, &mut conn);
                    }
                    RoomMsg::Fire { cell, ammo } => {
                        handle_client_fire(&shared, conn_id, cell, &ammo, &mut ws, &mut conn);
                    }
                    RoomMsg::RollDice { .. } => {
                        // 加入者点了「掷骰子」；房主端记录并判定是否两端都掷完
                        HostShared::guest_roll(&shared);
                    }
                    _ => {}
                }
            }
            Recv::Timeout => {}
            Recv::Closed => break,
        }
    }
    // 清理：只有仍是当前客户端时才移除并广播离开事件
    HostShared::drop_client(&shared, conn_id, reason.unwrap_or_else(|| "对方已断开".into()));
}

/// 客户端断开（或开局前掉线）：清掉链接、重置对局（仍允许重新加入）、写 Left 事件。
/// 开局后 `reset` 不还原已封存的对局；房主端展示离开浮层即可。
fn drop_client_after_disconnect(shared: &HostShared, conn_id: u64, reason: String) {
    if let Ok(mut st) = shared.state.lock() {
        let mine = st.client.as_ref().map(|c| c.conn_id == conn_id).unwrap_or(false);
        if mine {
            st.client = None;
            if !shared.stop.load(Ordering::SeqCst) && st.game.phase() == Phase::Deploying {
                HostShared::reset_for_new_client(&mut st);
            }
            st.events.push(RoomEvent::Left { reason });
        }
    }
}

fn handle_deploy_submit(
    shared: &Arc<HostShared>,
    conn_id: u64,
    planes: Vec<Placement>,
    ws: &mut Ws,
    conn: &mut SecureConn,
) {
    let mut st = match shared.state.lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    if st.client.as_ref().map(|c| c.conn_id) != Some(conn_id) {
        return;
    }
    if planes.len() != gws_core::PLANES_PER_SIDE {
        let _ = send_msg(ws, conn, &RoomMsg::DeployError { reason: "必须提交恰好 3 架飞机".into() });
        return;
    }
    if st.game.phase() != Phase::Deploying {
        let _ = send_msg(ws, conn, &RoomMsg::DeployError { reason: "当前不是部署阶段".into() });
        return;
    }
    let _ = st.game.clear_planes(1);
    for pl in &planes {
        if let Err(e) = st.game.place(1, *pl) {
            let _ = st.game.clear_planes(1);
            let _ = send_msg(ws, conn, &RoomMsg::DeployError { reason: e.to_string() });
            return;
        }
    }
    if let Err(e) = st.game.seal(1) {
        let _ = st.game.clear_planes(1);
        let _ = send_msg(ws, conn, &RoomMsg::DeployError { reason: e.to_string() });
        return;
    }
    let _ = send_msg(ws, conn, &RoomMsg::DeployAck);
    st.events.push(RoomEvent::OpponentDeployed);
    if let Ok(v1) = seat_view(&st.game, 1) {
        HostShared::send_to_client(&st, RoomMsg::Sync { view: v1 });
    }
    HostShared::maybe_start(shared, &mut st);
}

fn handle_client_fire(
    shared: &Arc<HostShared>,
    conn_id: u64,
    cell: Pos,
    ammo: &str,
    ws: &mut Ws,
    conn: &mut SecureConn,
) {
    let mut st = match shared.state.lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    if st.client.as_ref().map(|c| c.conn_id) != Some(conn_id) {
        return;
    }
    let fail = |ws: &mut Ws, conn: &mut SecureConn, reason: String| {
        let _ = send_msg(ws, conn, &RoomMsg::FireErr { reason });
    };
    if st.game.phase() != Phase::Playing {
        fail(ws, conn, "当前不是对战阶段".into());
        return;
    }
    if st.game.turn() != 1 {
        fail(ws, conn, "还没轮到你".into());
        return;
    }
    let weapon = match parse_weapon(ammo) {
        Ok(w) => w,
        Err(e) => {
            fail(ws, conn, e);
            return;
        }
    };
    let rep = match st.game.fire(1, cell, weapon) {
        Ok(r) => r,
        Err(e) => {
            fail(ws, conn, e.to_string());
            return;
        }
    };
    let Ok(v1) = seat_view(&st.game, 1) else { return };
    let Ok(v0) = seat_view(&st.game, 0) else { return };
    HostShared::send_to_client(
        &st,
        RoomMsg::Shot {
            report: norm_report(&rep, 1),
            view: v1.clone(),
            ammo: ammo.to_string(),
        },
    );
    st.events.push(RoomEvent::Shot {
        report: norm_report(&rep, 0),
        view: v0,
        ammo: ammo.to_string(),
    });
}

// ================================================================ 加入者端

struct ClientState {
    view: SeatView,
    events: Vec<RoomEvent>,
    left: Option<String>,
}

struct ClientShared {
    info: JoinedInfo,
    state: Mutex<ClientState>,
    out: Mutex<Option<Sender<RoomMsg>>>,
    stop: AtomicBool,
}

pub struct RoomClient {
    shared: Arc<ClientShared>,
    reader: Mutex<Option<JoinHandle<()>>>,
}

impl RoomClient {
    /// 连接房主并完成 SPAKE2 + Noise 握手与入房校验；失败时返回可读原因（房号错表现为握手超时/失败）。
    pub fn join(addr: SocketAddr, code: &str, cfg: JoinConfig) -> Result<RoomClient, String> {
        if !valid_room_code(code) {
            return Err("房号必须是 6 位数字".into());
        }
        if !valid_nick(&cfg.nick) || !valid_avatar(&cfg.avatar) {
            return Err("本机昵称或头像非法".into());
        }
        let stream = tcp_connect(addr, Duration::from_secs(3))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(4000)));
        let mut ws = ws_client(stream, addr)?;

        // ---- SPAKE2（A 方：加入者） ----
        let (half, msg_a) = spake_begin(true, code);
        ws_send(&mut ws, &msg_a)?;
        let msg_b = read_frame_deadline(&mut ws, HANDSHAKE_TIMEOUT)
            .map_err(|_| "房主无应答：房号可能不对，或房间已关闭".to_string())?;
        if msg_b.len() > 512 {
            return Err("房主应答异常".into());
        }
        let spake_key = half.finish(&msg_b).map_err(|_| "房号校验失败".to_string())?;
        let prologue = room_prologue(code, &spake_key);

        // ---- Noise_XX（initiator） ----
        let mut static_key = random32();
        let mut conn = noise_initiator(&mut ws, &static_key, &prologue)
            .map_err(|_| "加密握手失败：房号不对或房主身份不匹配".to_string())?;
        static_key.zeroize();

        let pub_hex = cfg.identity.public_hex();
        let join = RoomMsg::Join {
            proto: PROTO,
            nick: cfg.nick,
            avatar: cfg.avatar,
            id_pub: pub_hex.clone(),
            fp4: cfg.identity.fp4(),
        };
        send_msg(&mut ws, &mut conn, &join)?;

        let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(4000)));
        let first = recv_msg_deadline(&mut ws, &mut conn, Duration::from_secs(6))
            .ok_or_else(|| "房主未应答".to_string())?;
        let info = match first {
            RoomMsg::Joined {
                seat,
                ruleset,
                host_nick,
                host_avatar,
                host_fp4,
                host_id_pub,
                safety,
            } => {
                if seat != 1 {
                    return Err("座位非法".into());
                }
                if !valid_pub_hex(&host_id_pub) || fp4_of(&host_id_pub) != host_fp4 {
                    return Err("房主身份指纹非法".into());
                }
                let expect = safety_code(&pub_hex, &host_id_pub).display();
                if expect != safety {
                    return Err("安全码校验失败：房主身份不匹配".into());
                }
                JoinedInfo {
                    seat,
                    ruleset,
                    host_nick,
                    host_avatar,
                    host_fp4,
                    host_id_pub,
                    safety,
                }
            }
            RoomMsg::Rejected { reason } => return Err(reason),
            _ => return Err("房主应答异常".into()),
        };

        // 等房主发来初始视野
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut initial: Option<SeatView> = None;
        while Instant::now() < deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            match recv_msg_deadline(&mut ws, &mut conn, left) {
                Some(RoomMsg::Sync { view }) | Some(RoomMsg::Dice { view, .. }) => {
                    initial = Some(view);
                    break;
                }
                Some(RoomMsg::Bye { reason }) | Some(RoomMsg::Rejected { reason }) => return Err(reason),
                Some(_) => continue,
                None => break,
            }
        }
        let view = initial.ok_or_else(|| "未收到房间初始状态".to_string())?;

        let (tx, rx) = std::sync::mpsc::channel::<RoomMsg>();
        let shared = Arc::new(ClientShared {
            info,
            state: Mutex::new(ClientState {
                view,
                events: Vec::new(),
                left: None,
            }),
            out: Mutex::new(Some(tx)),
            stop: AtomicBool::new(false),
        });
        let sh = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("gws-room-client".into())
            .spawn(move || reader_loop(sh, ws, conn, rx))
            .map_err(|e| e.to_string())?;
        Ok(RoomClient {
            shared,
            reader: Mutex::new(Some(handle)),
        })
    }

    pub fn info(&self) -> &JoinedInfo {
        &self.shared.info
    }

    pub fn view(&self) -> Result<SeatView, String> {
        let st = self.shared.state.lock().map_err(|_| "房间状态锁失效".to_string())?;
        Ok(st.view.clone())
    }

    /// 已离开的原因（主动关闭 / 被房主关闭 / 掉线）。
    pub fn left(&self) -> Option<String> {
        self.shared.state.lock().ok().and_then(|st| st.left.clone())
    }

    pub fn take_events(&self) -> Vec<RoomEvent> {
        match self.shared.state.lock() {
            Ok(mut st) => std::mem::take(&mut st.events),
            Err(_) => Vec::new(),
        }
    }

    fn send(&self, msg: RoomMsg) -> Result<(), String> {
        if let Some(reason) = self.left() {
            return Err(reason);
        }
        let g = self.shared.out.lock().map_err(|_| "房间发送锁失效".to_string())?;
        let tx = g.as_ref().ok_or_else(|| "连接已关闭".to_string())?;
        tx.send(msg).map_err(|_| "连接已断开".to_string())
    }

    /// 提交自己的 3 架飞机（主机校验通过后回 `DeployAck`，否则 `DeployError`）。
    pub fn submit_deploy(&self, planes: Vec<Placement>) -> Result<(), String> {
        if planes.len() != gws_core::PLANES_PER_SIDE {
            return Err("必须提交恰好 3 架飞机".into());
        }
        self.send(RoomMsg::DeploySubmit { planes })
    }

    /// 开炮：由主机校验回合与积分后结算（成功经事件 `Shot` 返回，失败经 `FireErr` 返回）。
    pub fn fire(&self, cell: Pos, ammo: &str) -> Result<(), String> {
        if !cell.in_bounds() {
            return Err("坐标越界".into());
        }
        parse_weapon(ammo)?;
        self.send(RoomMsg::Fire {
            cell,
            ammo: ammo.to_string(),
        })
    }

    /// 加入者点了「掷骰子」：告知房主本方已掷；房主在双方都掷完后揭晓点数。
    pub fn roll_dice(&self) -> Result<(), String> {
        self.send(RoomMsg::RollDice { mine: true })
    }

    pub fn shutdown(&self) {
        if self.shared.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(g) = self.shared.out.lock()
            && let Some(tx) = g.as_ref()
        {
            let _ = tx.send(RoomMsg::Bye {
                reason: "对方主动退出".into(),
            });
        }
        thread::sleep(Duration::from_millis(40));
        if let Ok(mut g) = self.shared.out.lock() {
            *g = None;
        }
        if let Ok(mut r) = self.reader.lock()
            && let Some(h) = r.take()
        {
            let _ = h.join();
        }
    }
}

impl Drop for RoomClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl std::fmt::Debug for RoomClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RoomClient")
            .field("host", &self.shared.info.host_nick)
            .field("seat", &self.shared.info.seat)
            .finish()
    }
}

fn reader_loop(shared: Arc<ClientShared>, mut ws: Ws, mut conn: SecureConn, rx: Receiver<RoomMsg>) {
    set_read_timeout(&ws, 20);
    let mut last_rx = Instant::now();
    let mut last_ping = Instant::now();
    let mut left_reason: Option<String> = None;
    'outer: loop {
        // 先把已排队的消息发出去（包括 shutdown 时排队的 Bye）
        loop {
            match rx.try_recv() {
                Ok(m) => {
                    if send_msg(&mut ws, &mut conn, &m).is_err() {
                        left_reason = Some("与房主的连接已断开".into());
                        break 'outer;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break 'outer,
            }
        }
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        if last_ping.elapsed() >= PING_EVERY {
            last_ping = Instant::now();
            let _ = send_msg(&mut ws, &mut conn, &RoomMsg::Ping { ts: now_ms() });
        }
        if last_rx.elapsed() >= DEAD_AFTER {
            left_reason = Some("与房主的连接超时".into());
            break;
        }
        match ws_recv(&mut ws) {
            Recv::Data(frame) => {
                let Ok(plain) = conn.open(&frame) else {
                    left_reason = Some("与房主的连接已断开".into());
                    break;
                };
                let Ok(msg) = serde_json::from_slice::<RoomMsg>(&plain) else {
                    left_reason = Some("收到无法解析的消息".into());
                    break;
                };
                if msg.validate().is_err() {
                    continue;
                }
                last_rx = Instant::now();
                let Ok(mut st) = shared.state.lock() else { break };
                match msg {
                    RoomMsg::Ping { ts } => {
                        drop(st);
                        let _ = send_msg(&mut ws, &mut conn, &RoomMsg::Pong { ts });
                    }
                    RoomMsg::Pong { .. } => {}
                    RoomMsg::Sync { view } => st.view = view,
                    RoomMsg::Dice { a, b, first, view } => {
                        st.view = view;
                        st.events.push(RoomEvent::Dice { a, b, first });
                    }
                    RoomMsg::DiceWait {
                        host_rolled,
                        guest_rolled,
                    } => {
                        // 加入者视角：mine = 自己（guest）是否已掷，opp = 房主是否已掷
                        st.events.push(RoomEvent::DiceWait {
                            mine: guest_rolled,
                            opp: host_rolled,
                        });
                    }
                    RoomMsg::Ready { ms } => {
                        st.events.push(RoomEvent::Ready { ms });
                    }
                    RoomMsg::HostReady { view } => {
                        // 主机已就绪：更新加入者视野（enemy_sealed = true），让布阵界面立即显示「对手已准备」
                        st.view = view;
                        st.events.push(RoomEvent::OpponentDeployed);
                    }
                    RoomMsg::Shot { report, view, ammo } => {
                        st.view = view.clone();
                        st.events.push(RoomEvent::Shot { report, view, ammo });
                    }
                    RoomMsg::DeployAck => st.events.push(RoomEvent::DeployAck),
                    RoomMsg::DeployError { reason } => st.events.push(RoomEvent::DeployError { reason }),
                    RoomMsg::FireErr { reason } => st.events.push(RoomEvent::FireErr { reason }),
                    RoomMsg::Rejected { reason } | RoomMsg::Bye { reason } => {
                        st.left = Some(reason.clone());
                        st.events.push(RoomEvent::Left { reason });
                        drop(st);
                        break 'outer;
                    }
                    _ => {}
                }
            }
            Recv::Timeout => {}
            Recv::Closed => {
                left_reason = Some("与房主的连接已断开".into());
                break;
            }
        }
    }
    let reason = left_reason.unwrap_or_else(|| "已离开房间".into());
    if let Ok(mut st) = shared.state.lock()
        && st.left.is_none()
    {
        st.left = Some(reason.clone());
        st.events.push(RoomEvent::Left { reason });
    }
}
