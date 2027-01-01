//! 无服务器“茶水间”大厅：TCP + Noise_XX 点对点全网状连接（确定性拨号：nodeId 小的一方拨大的一方）。
//!
//! 每条连接独立 Noise 加密；聊天消息只存在内存环形缓冲（≤100 条，不含阅后即焚）；阅后即焚原文
//! 在本机内存里以 ChaCha20-Poly1305 密文暂存，点开才解密、倒计时结束即清零销毁，永不进历史。

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::id::{Identity, safety_code};
use crate::proto::{
    CHAT_MAX_CHARS, ChatItem, HISTORY_CAP, HISTORY_REQ_LIMIT, LobbyMsg, PEERS_MAX,
    PROTO, PeerRef, clean_single_line, mentions_nick, valid_avatar, valid_nick,
};
use crate::secure::{
    LOBBY_PROLOGUE, Recv, SecureConn, Ws, noise_initiator, noise_responder, random32, random_hex,
    set_read_timeout, tcp_connect, ws_client, ws_recv, ws_send, ws_server,
};

pub const LOBBY_PORT_RANGE: std::ops::RangeInclusive<u16> = 17900..=17999;
const PING_EVERY: Duration = Duration::from_secs(3);
const DEAD_AFTER: Duration = Duration::from_secs(10);
/// 待上层取走的 @ 提醒最多攒这么多条（防止上层卡住时无限增长）。
const MENTIONS_CAP: usize = 16;

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct LobbyConfig {
    pub node_id: String,
    pub nick: String,
    pub avatar: String,
    pub identity: Arc<Identity>,
    /// 监听端口（0 = 在 17900..=17999 里找一个空闲端口）。
    pub port: u16,
}

// ---------------------------------------------------------------- 对外数据结构

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeerInfo {
    pub node_id: String,
    pub nick: String,
    pub avatar: String,
    pub fp4: String,
    pub safety: String,
    pub ip: String,
    pub ws_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BurnStub {
    pub id: String,
    pub from: String,
    pub nick: String,
    pub avatar: String,
    pub ts: u64,
    pub kind: String,
    pub burn_secs: u8,
    pub ttl_unread: u32,
    pub mine: bool,
    /// `locked`（收到未点开）/ `revealed`（已点开，倒计时中）/ `pending`（己方发出待对方点开）/
    /// `viewed`（对方已点开，己方倒计时中）/ `burnt` / `expired`
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Tl {
    Chat { item: ChatItem },
    Burn { stub: BurnStub },
}

impl Tl {
    fn ts(&self) -> u64 {
        match self {
            Tl::Chat { item } => item.ts,
            Tl::Burn { stub } => stub.ts,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyState {
    pub my_node_id: String,
    pub my_port: u16,
    pub roster: Vec<PeerInfo>,
    pub timeline: Vec<Tl>,
}

/// 一条“@ 我”的提醒：只在收到消息的当下产生，不写入历史，由上层用独立队列取走触发提醒。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Mention {
    pub id: String,
    pub from: String,
    pub nick: String,
    pub avatar: String,
    pub text: String,
    pub ts: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LobbyEvent {
    PeerOnline { node_id: String, nick: String },
    PeerOffline { node_id: String, nick: String },
    Chat { id: String, mine: bool },
    Burn { id: String, mine: bool },
    BurnViewed { id: String, from: String, mine: bool },
    BurnBurnt { id: String, mine: bool },
    BurnExpired { id: String },
    Mention { id: String, from: String, nick: String, avatar: String, text: String },
}

/// 本机内存中的密文块（ChaCha20-Poly1305）；Drop 时清零。
struct SealedText {
    blob: Vec<u8>,
    nonce: [u8; 12],
    key: Zeroizing<[u8; 32]>,
}

impl SealedText {
    fn seal(text: &str) -> Result<Self, String> {
        let nonce_bytes = random32();
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&nonce_bytes[..12]);
        let key = random32();
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
        let blob = cipher
            .encrypt(Nonce::from_slice(&nonce), text.as_bytes())
            .map_err(|_| "本地加密失败".to_string())?;
        Ok(Self {
            blob,
            nonce,
            key: Zeroizing::new(key),
        })
    }

    fn open(&self) -> Result<String, String> {
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&*self.key));
        let plain = cipher
            .decrypt(Nonce::from_slice(&self.nonce), self.blob.as_slice())
            .map_err(|_| "本地解密失败".to_string())?;
        String::from_utf8(plain).map_err(|_| "本地密文损坏".to_string())
    }
}

impl Drop for SealedText {
    fn drop(&mut self) {
        self.blob.zeroize();
        self.nonce.zeroize();
        // key 由 Zeroizing 在 drop 后清零
    }
}

struct BurnRec {
    stub: BurnStub,
    stored: Option<SealedText>,
    created_ms: u64,
}

struct Conn {
    node_id: Option<String>,
    nick: String,
    avatar: String,
    fp4: String,
    id_pub: String,
    ip: IpAddr,
    ws_port: u16,
    safety: String,
    out: std::sync::mpsc::Sender<LobbyMsg>,
    online: bool,
}

struct SeenSet {
    set: HashSet<String>,
    order: VecDeque<String>,
}

impl SeenSet {
    fn new() -> Self {
        Self {
            set: HashSet::new(),
            order: VecDeque::new(),
        }
    }
    /// 返回 true 表示第一次见。
    fn insert(&mut self, id: &str) -> bool {
        if !self.set.insert(id.to_string()) {
            return false;
        }
        self.order.push_back(id.to_string());
        while self.order.len() > 512 {
            if let Some(old) = self.order.pop_front() {
                self.set.remove(&old);
            }
        }
        true
    }
}

struct State {
    conns: HashMap<u64, Conn>,
    /// 从节点表（gossip）得知但还没连上的候选节点：`node_id -> (ip, ws_port)`。
    known: HashMap<String, (IpAddr, u16)>,
    dialing: HashSet<String>,
    history: VecDeque<ChatItem>,
    timeline: Vec<Tl>,
    seen: SeenSet,
    burns: HashMap<String, BurnRec>,
    events: Vec<LobbyEvent>,
    /// 待上层取走的 @ 提醒（与 `events` 分开，避免被快照轮询取走而错过原生弹窗）。
    mentions: VecDeque<Mention>,
}

impl State {
    fn peer_refs(&self) -> Vec<PeerRef> {
        self.conns
            .values()
            .filter(|c| c.online)
            .filter_map(|c| {
                let id = c.node_id.clone()?;
                Some(PeerRef {
                    node_id: id,
                    ip: c.ip.to_string(),
                    ws_port: c.ws_port,
                    fp4: c.fp4.clone(),
                })
            })
            .collect()
    }

    fn find_node(&self, node_id: &str) -> Option<u64> {
        self.conns
            .iter()
            .find(|(_, c)| c.online && c.node_id.as_deref() == Some(node_id))
            .map(|(k, _)| *k)
    }

    fn update_stub(&mut self, id: &str, new_state: &str) -> Option<&mut BurnStub> {
        if let Some(rec) = self.burns.get_mut(id) {
            if rec.stub.state == "burnt" || rec.stub.state == "expired" {
                return None;
            }
            rec.stub.state = new_state.to_string();
        }
        for tl in self.timeline.iter_mut() {
            if let Tl::Burn { stub } = tl
                && stub.id == id
            {
                stub.state = new_state.to_string();
                return Some(stub);
            }
        }
        None
    }

    fn expire_burns(&mut self, now: u64) {
        let mut expired = Vec::new();
        for (id, rec) in self.burns.iter_mut() {
            let live = matches!(rec.stub.state.as_str(), "locked" | "pending" | "revealed" | "viewed");
            if live && now.saturating_sub(rec.created_ms) > rec.stub.ttl_unread as u64 * 1000 {
                rec.stored = None; // 清零密文
                rec.stub.state = "expired".into();
                expired.push(id.clone());
            }
        }
        for id in expired {
            self.update_stub(&id, "expired");
            self.events.push(LobbyEvent::BurnExpired { id });
        }
    }
}

struct Shared {
    cfg: LobbyConfig,
    port: u16,
    state: Mutex<State>,
    stop: AtomicBool,
    cid: AtomicU64,
}

impl Shared {
    fn broadcast(&self, st: &State, except: Option<u64>, msg: LobbyMsg) {
        for (cid, c) in &st.conns {
            if Some(*cid) == except || !c.online {
                continue;
            }
            let _ = c.out.send(msg.clone());
        }
    }
}

pub struct Lobby {
    shared: Arc<Shared>,
    accept: Mutex<Option<JoinHandle<()>>>,
}

impl Lobby {
    pub fn start(cfg: LobbyConfig) -> Result<Lobby, String> {
        if !valid_nick(&cfg.nick) || !valid_avatar(&cfg.avatar) {
            return Err("本机昵称或头像非法".into());
        }
        let listener = bind_lobby(cfg.port)?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let shared = Arc::new(Shared {
            cfg,
            port,
            state: Mutex::new(State {
                conns: HashMap::new(),
                known: HashMap::new(),
                dialing: HashSet::new(),
                history: VecDeque::new(),
                timeline: Vec::new(),
                seen: SeenSet::new(),
                burns: HashMap::new(),
                events: Vec::new(),
                mentions: VecDeque::new(),
            }),
            stop: AtomicBool::new(false),
            cid: AtomicU64::new(1),
        });
        let s2 = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("gws-lobby-accept".into())
            .spawn(move || accept_loop(listener, s2))
            .map_err(|e| e.to_string())?;
        Ok(Lobby {
            shared,
            accept: Mutex::new(Some(handle)),
        })
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    pub fn node_id(&self) -> &str {
        &self.shared.cfg.node_id
    }

    pub fn is_online(&self, node_id: &str) -> bool {
        self.shared
            .state
            .lock()
            .map(|st| st.find_node(node_id).is_some())
            .unwrap_or(false)
    }

    pub fn shutdown(&self) {
        if self.shared.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(st) = self.shared.state.lock() {
            let me = self.shared.cfg.node_id.clone();
            let bye = LobbyMsg::Bye { node_id: me };
            for c in st.conns.values() {
                let _ = c.out.send(bye.clone());
            }
        }
        // 给连接线程一点时间把 bye 发出去
        thread::sleep(Duration::from_millis(40));
        if let Ok(mut st) = self.shared.state.lock() {
            st.conns.clear();
        }
        if let Ok(mut g) = self.accept.lock()
            && let Some(h) = g.take()
        {
            let _ = h.join();
        }
    }

    /// 拨号。只有本机 nodeId 小于对方时才会真正拨（确定性单连接规则）。
    pub fn dial(&self, node_id: &str, addr: SocketAddr) {
        start_dial(&self.shared, node_id, addr);
    }

    /// 发送普通消息（`text` / `emote` / `room`）。返回入库的消息项。
    pub fn send_chat(&self, kind: &str, text: &str) -> Result<ChatItem, String> {
        let text = clean_single_line(text, CHAT_MAX_CHARS)?;
        if !matches!(kind, "text" | "emote" | "room") {
            return Err("不支持的消息类型".into());
        }
        if kind == "emote" {
            let inner = text.trim_start_matches('[').trim_end_matches(']');
            if !crate::proto::EMOTES.contains(&inner) {
                return Err("未知快捷表情".into());
            }
        }
        if kind == "room" && text.len() > 80 {
            return Err("房间卡片过长".into());
        }
        let item = ChatItem {
            id: format!("{}-{}", self.shared.cfg.node_id, random_hex(6)),
            from: self.shared.cfg.node_id.clone(),
            nick: self.shared.cfg.nick.clone(),
            avatar: self.shared.cfg.avatar.clone(),
            ts: now_ms(),
            kind: kind.to_string(),
            text,
        };
        let msg = LobbyMsg::Chat(item.clone());
        msg.validate()?;
        let mut st = self.shared.state.lock().map_err(|_| "大厅状态锁失效".to_string())?;
        if st.seen.insert(&item.id) {
            push_history(&mut st, item.clone());
            st.timeline.push(Tl::Chat { item: item.clone() });
            trim_timeline(&mut st);
        }
        self.shared.broadcast(&st, None, msg);
        st.events.push(LobbyEvent::Chat {
            id: item.id.clone(),
            mine: true,
        });
        Ok(item)
    }

    /// 发送阅后即焚消息：本机只保留密文，等对方回执 `burn_viewed` 后才开始倒计时。
    pub fn send_burn(&self, kind: &str, text: &str, burn_secs: u8, ttl_unread: u32) -> Result<String, String> {
        let text = clean_single_line(text, CHAT_MAX_CHARS)?;
        if !matches!(kind, "text" | "emote") {
            return Err("阅后即焚只支持文本或快捷表情".into());
        }
        let id = format!("{}-b{}", self.shared.cfg.node_id, random_hex(6));
        let ts = now_ms();
        let msg = LobbyMsg::Burn {
            id: id.clone(),
            from: self.shared.cfg.node_id.clone(),
            nick: self.shared.cfg.nick.clone(),
            avatar: self.shared.cfg.avatar.clone(),
            ts,
            kind: kind.to_string(),
            text: text.clone(),
            burn_secs,
            ttl_unread,
        };
        msg.validate()?;
        let stored = SealedText::seal(&text)?;
        let stub = BurnStub {
            id: id.clone(),
            from: self.shared.cfg.node_id.clone(),
            nick: self.shared.cfg.nick.clone(),
            avatar: self.shared.cfg.avatar.clone(),
            ts,
            kind: kind.to_string(),
            burn_secs,
            ttl_unread,
            mine: true,
            state: "pending".into(),
        };
        let mut st = self.shared.state.lock().map_err(|_| "大厅状态锁失效".to_string())?;
        st.seen.insert(&id);
        st.burns.insert(
            id.clone(),
            BurnRec {
                stub: stub.clone(),
                stored: Some(stored),
                created_ms: ts,
            },
        );
        st.timeline.push(Tl::Burn { stub });
        trim_timeline(&mut st);
        self.shared.broadcast(&st, None, msg);
        st.events.push(LobbyEvent::Burn {
            id: id.clone(),
            mine: true,
        });
        Ok(id)
    }

    /// 点开对方发来的阅后即焚：返回原文并立刻向所有人回执 `burn_viewed`。过期 / 已焚毁 / 自己的消息都会报错。
    pub fn open_burn(&self, id: &str) -> Result<String, String> {
        let mut st = self.shared.state.lock().map_err(|_| "大厅状态锁失效".to_string())?;
        let now = now_ms();
        st.expire_burns(now);
        let (text, state) = {
            let rec = st.burns.get(id).ok_or_else(|| "消息不存在".to_string())?;
            if rec.stub.mine {
                return Err("这是你自己发出的消息".into());
            }
            if rec.stub.state == "expired" {
                return Err("已过期：从未被查看，密文已销毁".into());
            }
            if rec.stub.state == "burnt" {
                return Err("已焚毁：只剩乱码".into());
            }
            let stored = rec.stored.as_ref().ok_or_else(|| "已焚毁：只剩乱码".to_string())?;
            let text = stored.open()?;
            (text, rec.stub.state.clone())
        };
        if state == "locked" {
            // 首次点开：销毁本机密文本体（原文交给界面倒计时显示），并回执
            if let Some(rec) = st.burns.get_mut(id) {
                rec.stored = None;
            }
            st.update_stub(id, "revealed");
            st.events.push(LobbyEvent::BurnViewed {
                id: id.to_string(),
                from: self.shared.cfg.node_id.clone(),
                mine: false,
            });
            let ack = LobbyMsg::BurnViewed {
                id: id.to_string(),
                from: self.shared.cfg.node_id.clone(),
            };
            self.shared.broadcast(&st, None, ack);
        }
        Ok(text)
    }

    /// 倒计时归零：彻底丢弃明文/密文引用，状态置为 `burnt`。
    pub fn burn_done(&self, id: &str) -> Result<(), String> {
        let mut st = self.shared.state.lock().map_err(|_| "大厅状态锁失效".to_string())?;
        let mine = {
            let rec = st.burns.get_mut(id).ok_or_else(|| "消息不存在".to_string())?;
            if rec.stub.state == "burnt" || rec.stub.state == "expired" {
                return Ok(());
            }
            rec.stored = None;
            rec.stub.mine
        };
        st.update_stub(id, "burnt");
        st.events.push(LobbyEvent::BurnBurnt {
            id: id.to_string(),
            mine,
        });
        Ok(())
    }

    pub fn snapshot(&self) -> LobbyState {
        let mut st = match self.shared.state.lock() {
            Ok(s) => s,
            Err(_) => {
                return LobbyState {
                    my_node_id: self.shared.cfg.node_id.clone(),
                    my_port: self.shared.port,
                    roster: Vec::new(),
                    timeline: Vec::new(),
                };
            }
        };
        let now = now_ms();
        st.expire_burns(now);
        let mut roster: Vec<PeerInfo> = st
            .conns
            .values()
            .filter(|c| c.online)
            .filter_map(|c| {
                let node_id = c.node_id.clone()?;
                Some(PeerInfo {
                    node_id,
                    nick: c.nick.clone(),
                    avatar: c.avatar.clone(),
                    fp4: c.fp4.clone(),
                    safety: c.safety.clone(),
                    ip: c.ip.to_string(),
                    ws_port: c.ws_port,
                })
            })
            .collect();
        roster.sort_by(|a, b| a.nick.cmp(&b.nick).then(a.node_id.cmp(&b.node_id)));
        LobbyState {
            my_node_id: self.shared.cfg.node_id.clone(),
            my_port: self.shared.port,
            roster,
            timeline: st.timeline.clone(),
        }
    }

    /// 当前在线的其他同事人数（不含自己）。supervisor 用它判断名单是否变化，
    /// 有新同事上线时房主立即重发房间卡片，后上线的人不用等 45 秒周期。
    pub fn online_peers(&self) -> usize {
        match self.shared.state.lock() {
            Ok(st) => st.conns.values().filter(|c| c.online && c.node_id.is_some()).count(),
            Err(_) => 0,
        }
    }

    pub fn take_events(&self) -> Vec<LobbyEvent> {
        match self.shared.state.lock() {
            Ok(mut st) => std::mem::take(&mut st.events),
            Err(_) => Vec::new(),
        }
    }

    /// 取走“有人 @ 我”的提醒（与 [`Lobby::take_events`] 独立的队列，由原生层轮询触发弹窗）。
    pub fn take_mentions(&self) -> Vec<Mention> {
        match self.shared.state.lock() {
            Ok(mut st) => st.mentions.drain(..).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// 本机应当主动拨（nodeId 更小）但还没连上的候选地址（含重拨）。
    pub fn known_addrs(&self) -> Vec<(String, SocketAddr)> {
        let Ok(st) = self.shared.state.lock() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (id, (ip, port)) in &st.known {
            if st.find_node(id).is_none()
                && !st.dialing.contains(id)
                && self.shared.cfg.node_id.as_str() < id.as_str()
            {
                out.push((id.clone(), SocketAddr::new(*ip, *port)));
            }
        }
        out
    }
}

impl Drop for Lobby {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------- 内部实现

fn bind_lobby(port: u16) -> Result<TcpListener, String> {
    if port != 0 {
        if !LOBBY_PORT_RANGE.contains(&port) && port < 1024 {
            return Err("端口非法".into());
        }
        return TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port))
            .map_err(|e| format!("大厅端口 {port} 绑定失败: {e}"));
    }
    for p in LOBBY_PORT_RANGE {
        if let Ok(l) = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), p)) {
            return Ok(l);
        }
    }
    Err("17900–17999 没有空闲端口".into())
}

fn push_history(st: &mut State, item: ChatItem) {
    st.history.push_back(item);
    while st.history.len() > HISTORY_CAP {
        st.history.pop_front();
    }
}

fn trim_timeline(st: &mut State) {
    const TL_CAP: usize = 400;
    if st.timeline.len() > TL_CAP {
        let cut = st.timeline.len() - TL_CAP;
        st.timeline.drain(..cut);
    }
}

fn start_dial(shared: &Arc<Shared>, node_id: &str, addr: SocketAddr) {
    if node_id == shared.cfg.node_id || shared.stop.load(Ordering::SeqCst) {
        return;
    }
    if shared.cfg.node_id.as_str() >= node_id {
        return;
    }
    let cid = shared.cid.fetch_add(1, Ordering::SeqCst);
    {
        let Ok(mut st) = shared.state.lock() else { return };
        if st.find_node(node_id).is_some() || st.dialing.contains(node_id) {
            return;
        }
        st.dialing.insert(node_id.to_string());
    }
    let shared = Arc::clone(shared);
    let target = node_id.to_string();
    let _ = thread::Builder::new()
        .name("gws-lobby-dial".into())
        .spawn(move || {
            match dial_and_handshake(addr) {
                Ok((ws, conn)) => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    {
                        let Ok(mut st) = shared.state.lock() else { return };
                        st.dialing.remove(&target);
                        st.known.remove(&target);
                        st.conns.insert(
                            cid,
                            Conn {
                                node_id: None,
                                nick: String::new(),
                                avatar: String::new(),
                                fp4: String::new(),
                                id_pub: String::new(),
                                ip: addr.ip(),
                                ws_port: addr.port(),
                                safety: String::new(),
                                out: tx,
                                online: false,
                            },
                        );
                    }
                    conn_thread(shared, cid, ws, conn, rx, true);
                }
                Err(_) => {
                    if let Ok(mut st) = shared.state.lock() {
                        st.dialing.remove(&target);
                        // 保留在 known 里，交给上层定时重拨
                        st.known
                            .entry(target.clone())
                            .or_insert((addr.ip(), addr.port()));
                    }
                }
            }
        });
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    let _ = listener.set_nonblocking(true);
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                let _ = stream.set_nonblocking(false);
                let sh = Arc::clone(&shared);
                let _ = thread::Builder::new()
                    .name("gws-lobby-accept-conn".into())
                    .spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(4000)));
                        let mut ws = match ws_server(stream) {
                            Ok(w) => w,
                            Err(_) => return,
                        };
                        let mut static_key = random32();
                        let conn = match noise_responder(&mut ws, &static_key, LOBBY_PROLOGUE) {
                            Ok(c) => c,
                            Err(_) => return,
                        };
                        static_key.zeroize();
                        let cid = sh.cid.fetch_add(1, Ordering::SeqCst);
                        let (tx, rx) = std::sync::mpsc::channel();
                        {
                            let Ok(mut st) = sh.state.lock() else { return };
                            st.conns.insert(
                                cid,
                                Conn {
                                    node_id: None,
                                    nick: String::new(),
                                    avatar: String::new(),
                                    fp4: String::new(),
                                    id_pub: String::new(),
                                    ip: peer.ip(),
                                    ws_port: 0,
                                    safety: String::new(),
                                    out: tx,
                                    online: false,
                                },
                            );
                        }
                        conn_thread(sh, cid, ws, conn, rx, false);
                    });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => thread::sleep(Duration::from_millis(15)),
        }
    }
}

fn dial_and_handshake(addr: SocketAddr) -> Result<(Ws, SecureConn), String> {
    let stream = tcp_connect(addr, Duration::from_secs(2))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(4000)));
    let mut ws = ws_client(stream, addr)?;
    let mut static_key = random32();
    let conn = noise_initiator(&mut ws, &static_key, LOBBY_PROLOGUE)?;
    static_key.zeroize();
    Ok((ws, conn))
}

/// 一条已加密连接的读写循环：单线程独占 WebSocket，出站走 channel，入站带 20ms 读超时。
fn conn_thread(
    shared: Arc<Shared>,
    cid: u64,
    mut ws: Ws,
    mut conn: SecureConn,
    rx: std::sync::mpsc::Receiver<LobbyMsg>,
    initiator: bool,
) {
    set_read_timeout(&ws, 20);
    let hello = LobbyMsg::Hello {
        node_id: shared.cfg.node_id.clone(),
        nick: shared.cfg.nick.clone(),
        avatar: shared.cfg.avatar.clone(),
        id_pub: shared.cfg.identity.public_hex(),
        fp4: shared.cfg.identity.fp4(),
        listen_port: shared.port,
        proto: PROTO,
    };
    let _ = send_msg(&mut ws, &mut conn, &hello);
    let mut last_rx = Instant::now();
    let mut last_ping = Instant::now();
    'outer: loop {
        // 出站（先尽量把已排队的消息发出去，包括 shutdown 时排队的 Bye）
        loop {
            match rx.try_recv() {
                Ok(m) => {
                    if send_msg(&mut ws, &mut conn, &m).is_err() {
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
            let _ = send_msg(&mut ws, &mut conn, &LobbyMsg::Ping { ts: now_ms() });
        }
        if last_rx.elapsed() >= DEAD_AFTER {
            break;
        }
        match ws_recv(&mut ws) {
            Recv::Data(frame) => {
                let Ok(plain) = conn.open(&frame) else { break };
                let Ok(msg) = serde_json::from_slice::<LobbyMsg>(&plain) else { break };
                if msg.validate().is_err() {
                    break;
                }
                last_rx = Instant::now();
                if !handle_msg(&shared, cid, msg, initiator) {
                    break;
                }
            }
            Recv::Timeout => {}
            Recv::Closed => break,
        }
    }
    // 清理：把掉线的节点挪进离线候选（交给上层重拨），并通知其他人它已离线
    let mut removed: Option<(String, String)> = None;
    if let Ok(mut st) = shared.state.lock()
        && let Some(c) = st.conns.remove(&cid)
        && c.online
        && let Some(id) = c.node_id
    {
        st.known.insert(id.clone(), (c.ip, c.ws_port));
        removed = Some((id, c.nick));
    }
    if let Some((id, nick)) = removed {
        let Ok(mut st) = shared.state.lock() else { return };
        st.events.push(LobbyEvent::PeerOffline {
            node_id: id,
            nick,
        });
        // 告诉其他在线的人最新节点表（不含掉线者）
        let refs = st.peer_refs();
        let msg = LobbyMsg::Peers { nodes: refs.into_iter().take(PEERS_MAX).collect() };
        for c in st.conns.values() {
            if c.online {
                let _ = c.out.send(msg.clone());
            }
        }
    }
}

fn send_msg(ws: &mut Ws, conn: &mut SecureConn, msg: &LobbyMsg) -> Result<(), String> {
    let plain = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
    let frame = conn.seal(&plain)?;
    ws_send(ws, &frame)
}

/// 返回 `false` 表示应断开这条连接。
fn handle_msg(shared: &Arc<Shared>, cid: u64, msg: LobbyMsg, initiator: bool) -> bool {
    match msg {
        LobbyMsg::Ping { ts } => {
            let out = {
                let Ok(st) = shared.state.lock() else { return false };
                st.conns.get(&cid).map(|c| c.out.clone())
            };
            if let Some(tx) = out {
                let _ = tx.send(LobbyMsg::Pong { ts });
            }
            true
        }
        LobbyMsg::Pong { .. } => true,
        LobbyMsg::Hello {
            node_id,
            nick,
            avatar,
            id_pub,
            fp4,
            listen_port,
            ..
        } => {
            if node_id == shared.cfg.node_id {
                return false;
            }
            let mut st = match shared.state.lock() {
                Ok(s) => s,
                Err(_) => return false,
            };
            // 同 nodeId 的旧连接（可能半死）先替换掉
            let stale: Vec<u64> = st
                .conns
                .iter()
                .filter(|(k, c)| **k != cid && c.online && c.node_id.as_deref() == Some(node_id.as_str()))
                .map(|(k, _)| *k)
                .collect();
            for k in stale {
                if let Some(old) = st.conns.remove(&k) {
                    drop(old.out);
                }
            }
            let safety = safety_code(&shared.cfg.identity.public_hex(), &id_pub).display();
            if let Some(c) = st.conns.get_mut(&cid) {
                c.node_id = Some(node_id.clone());
                c.nick = nick.clone();
                c.avatar = avatar.clone();
                c.fp4 = fp4.clone();
                c.id_pub = id_pub.clone();
                c.ws_port = listen_port;
                c.safety = safety;
                c.online = true;
            } else {
                return false;
            }
            st.events.push(LobbyEvent::PeerOnline {
                node_id: node_id.clone(),
                nick: nick.clone(),
            });
            // 1) 给新连接发完整节点表（不含它自己）
            let mut refs: Vec<PeerRef> = st.peer_refs();
            refs.retain(|r| r.node_id != node_id);
            refs.truncate(PEERS_MAX);
            let peers_msg = LobbyMsg::Peers { nodes: refs };
            if let Some(c) = st.conns.get(&cid) {
                let _ = c.out.send(peers_msg.clone());
                // 每次新认识一个节点都向它要最近历史（重复的靠 id 去重）
                let _ = c.out.send(LobbyMsg::HistoryReq {
                    limit: HISTORY_REQ_LIMIT as u16,
                });
            }
            let _ = initiator;
            // 2) 把更新后的节点表（含新来的）发给其他在线的人，便于扩散
            let all_refs: Vec<PeerRef> = st.peer_refs();
            let announce = LobbyMsg::Peers {
                nodes: all_refs.into_iter().take(PEERS_MAX).collect(),
            };
            for (k, c) in &st.conns {
                if *k != cid && c.online {
                    let _ = c.out.send(announce.clone());
                }
            }
            true
        }
        LobbyMsg::Peers { nodes } => {
            let mut to_dial: Vec<(String, SocketAddr)> = Vec::new();
            {
                let Ok(mut st) = shared.state.lock() else { return false };
                for n in nodes.into_iter().take(PEERS_MAX) {
                    if n.node_id == shared.cfg.node_id || n.node_id.len() > 16 {
                        continue;
                    }
                    let Ok(ip) = n.ip.parse::<Ipv4Addr>() else { continue };
                    if n.ws_port == 0 {
                        continue;
                    }
                    let addr = SocketAddr::new(IpAddr::V4(ip), n.ws_port);
                    if st.find_node(&n.node_id).is_some() || st.dialing.contains(&n.node_id) {
                        continue;
                    }
                    // 记住地址（离线候选）；nodeId 更小时由本机主动拨
                    st.known.insert(n.node_id.clone(), (IpAddr::V4(ip), n.ws_port));
                    if shared.cfg.node_id.as_str() < n.node_id.as_str() {
                        to_dial.push((n.node_id, addr));
                    }
                }
            }
            // 锁外发起拨号（start_dial 内部会再取锁）
            for (id, addr) in to_dial {
                start_dial(shared, &id, addr);
            }
            true
        }
        LobbyMsg::Chat(item) => {
            let mut st = match shared.state.lock() {
                Ok(s) => s,
                Err(_) => return false,
            };
            if !st.seen.insert(&item.id) {
                return true;
            }
            push_history(&mut st, item.clone());
            st.timeline.push(Tl::Chat { item: item.clone() });
            st.timeline.sort_by_key(|t| t.ts());
            trim_timeline(&mut st);
            st.events.push(LobbyEvent::Chat {
                id: item.id.clone(),
                mine: item.from == shared.cfg.node_id,
            });
            // @ 提醒：只对别人发来的普通文本生效（同一 id 已由 seen 去重；阅后即焚不解析）
            if item.from != shared.cfg.node_id
                && item.kind == "text"
                && mentions_nick(&item.text, &shared.cfg.nick)
            {
                let m = Mention {
                    id: item.id.clone(),
                    from: item.from.clone(),
                    nick: item.nick.clone(),
                    avatar: item.avatar.clone(),
                    text: item.text.clone(),
                    ts: item.ts,
                };
                st.events.push(LobbyEvent::Mention {
                    id: m.id.clone(),
                    from: m.from.clone(),
                    nick: m.nick.clone(),
                    avatar: m.avatar.clone(),
                    text: m.text.clone(),
                });
                st.mentions.push_back(m);
                while st.mentions.len() > MENTIONS_CAP {
                    st.mentions.pop_front();
                }
            }
            let relay = LobbyMsg::Chat(item);
            shared.broadcast(&st, Some(cid), relay);
            true
        }
        LobbyMsg::Burn {
            id,
            from,
            nick,
            avatar,
            ts,
            kind,
            text,
            burn_secs,
            ttl_unread,
        } => {
            let sealed = match SealedText::seal(&text) {
                Ok(s) => s,
                Err(_) => return true,
            };
            let mut st = match shared.state.lock() {
                Ok(s) => s,
                Err(_) => return false,
            };
            if !st.seen.insert(&id) {
                return true;
            }
            let stub = BurnStub {
                id: id.clone(),
                from: from.clone(),
                nick: nick.clone(),
                avatar: avatar.clone(),
                ts,
                kind: kind.clone(),
                burn_secs,
                ttl_unread,
                mine: false,
                state: "locked".into(),
            };
            st.burns.insert(
                id.clone(),
                BurnRec {
                    stub: stub.clone(),
                    stored: Some(sealed),
                    created_ms: ts,
                },
            );
            st.timeline.push(Tl::Burn { stub });
            trim_timeline(&mut st);
            st.events.push(LobbyEvent::Burn {
                id: id.clone(),
                mine: false,
            });
            // 原文只在加密通道里转发，本机不留明文（只留密文到被点开/过期）
            let relay = LobbyMsg::Burn {
                id,
                from,
                nick,
                avatar,
                ts,
                kind,
                text,
                burn_secs,
                ttl_unread,
            };
            shared.broadcast(&st, Some(cid), relay);
            true
        }
        LobbyMsg::BurnViewed { id, from } => {
            let mut st = match shared.state.lock() {
                Ok(s) => s,
                Err(_) => return false,
            };
            if let Some(rec) = st.burns.get_mut(&id)
                && rec.stub.mine
                && rec.stub.state == "pending"
            {
                rec.stored = None;
                st.update_stub(&id, "viewed");
                st.events.push(LobbyEvent::BurnViewed {
                    id: id.clone(),
                    from: from.clone(),
                    mine: true,
                });
                let relay = LobbyMsg::BurnViewed { id, from };
                shared.broadcast(&st, Some(cid), relay);
            }
            true
        }
        LobbyMsg::HistoryReq { limit } => {
            let limit = (limit as usize).min(HISTORY_REQ_LIMIT);
            let Ok(st) = shared.state.lock() else { return false };
            let total = st.history.len();
            let skip = total.saturating_sub(limit);
            let res = LobbyMsg::HistoryRes {
                items: st.history.iter().skip(skip).cloned().collect(),
            };
            if let Some(c) = st.conns.get(&cid) {
                let _ = c.out.send(res);
            }
            true
        }
        LobbyMsg::HistoryRes { items } => {
            let mut st = match shared.state.lock() {
                Ok(s) => s,
                Err(_) => return false,
            };
            let mut added = false;
            for item in items.into_iter().take(HISTORY_REQ_LIMIT) {
                if item.kind == "system" {
                    continue;
                }
                if st.seen.insert(&item.id) {
                    push_history(&mut st, item.clone());
                    st.timeline.push(Tl::Chat { item });
                    added = true;
                }
            }
            if added {
                st.timeline.sort_by_key(|t| t.ts());
                trim_timeline(&mut st);
            }
            true
        }
        LobbyMsg::Bye { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::Identity;

    #[test]
    fn sealed_text_round_trip_and_wipe() {
        let s = SealedText::seal("悄悄话").unwrap();
        assert_ne!(s.blob, "悄悄话".as_bytes());
        assert_eq!(s.open().unwrap(), "悄悄话");
        let blob_ptr = s.blob.as_ptr();
        drop(s);
        // 仅验证 Drop 不 panic；内存清零由 zeroize 保证
        let _ = blob_ptr;
    }

    #[test]
    fn lobby_snapshot_rejects_bad_nick() {
        let id = Arc::new(Identity::generate());
        let cfg = LobbyConfig {
            node_id: id.node_id(),
            nick: "".into(),
            avatar: "mug".into(),
            identity: id.clone(),
            port: 0,
        };
        assert!(Lobby::start(cfg).is_err());
    }

    #[test]
    fn mention_matching_respects_word_boundaries() {
        assert!(mentions_nick("@老王 开会", "老王"));
        assert!(mentions_nick("@老王", "老王"));
        assert!(mentions_nick("请 @老王，下午三点", "老王"));
        assert!(mentions_nick("@老王！", "老王"));
        assert!(mentions_nick("hello @老王", "老王"));
        assert!(mentions_nick("@老 王 好", "老 王"));
        assert!(!mentions_nick("@老王2 开会", "老王"));
        assert!(!mentions_nick("mail a@老王", "老王"));
        assert!(!mentions_nick("@ 老王", "老王"));
        assert!(!mentions_nick("老王 开会", "老王"));
        assert!(!mentions_nick("@小王 开会", "老王"));
        assert!(!mentions_nick("@老王 开会", ""));
    }
}
