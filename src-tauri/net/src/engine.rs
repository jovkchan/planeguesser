//! The discovery runtime: one non-blocking UDP socket, one worker thread.
//!
//! Event-driven by design (TermChat style):
//! * `announce` goes out in a burst of 3 only on start / refresh / room change, never
//!   periodically; idle multicast traffic is zero.
//! * `reply` is always unicast to the sender, delayed by a random 0-150 ms, and gated
//!   by `ReplyGate` (<= 8 replies per source per 10 s). Connected peers get no reply.
//! * cached colleagues are re-probed over unicast with 2 s / 4 s / 8 s backoff.
//! * the optional subnet scan keeps at most 64 probes in flight, starts at most one
//!   round per 10 s, and only runs after ranges were explicitly configured.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, SockRef, Socket, Type};

use crate::cache::{PeerRecord, RecentPeers, now_secs};
use crate::iface::{IfaceInfo, auto_scan_ranges, eligible_interfaces};
use crate::limit::{SlidingGate, probe_rate, reply_gate};
use crate::scan::{MAX_SCAN_ADDRS, RangeSpec, ScanError, expand, parse_scan_list};
use crate::wire::{
    Advert, Bye, MAX_PACKET, MULTICAST_GROUP, MULTICAST_TTL, PROTO, Packet, Probe, RoomAdvert,
    UDP_PORT, Want, parse,
};

pub const REPLY_DELAY_MAX_MS: u64 = 150;
pub const PROBE_BACKOFF_SECS: [u64; 3] = [2, 4, 8];
pub const SCAN_CONCURRENCY: usize = 64;
/// How long one batch of probes may stay in flight before the next batch is sent.
/// Must comfortably exceed the responder's 0-150 ms reply jitter.
pub const SCAN_WINDOW: Duration = Duration::from_millis(400);
pub const SCAN_MIN_INTERVAL: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(4);

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub bind: SocketAddr,
    pub node_id: String,
    pub lobby_port: u16,
    pub fp4: Option<String>,
    pub room: Option<RoomAdvert>,
    pub stealth: bool,
    /// Multicast + directed broadcast announcements. Off for loopback-only tests.
    pub lan: bool,
    pub group: Ipv4Addr,
    pub ttl: u32,
    /// Destination port for subnet scans (UDP_PORT in production).
    pub scan_port: u16,
    pub cache_path: Option<PathBuf>,
    pub initial_peers: Vec<PeerRecord>,
    /// Interfaces to use instead of `eligible_interfaces()` (tests inject a fake
    /// loopback /30). When `None` and `lan` is off, no interfaces are used at all.
    pub ifaces_override: Option<Vec<IfaceInfo>>,
}

impl EngineConfig {
    /// Default LAN configuration: 0.0.0.0:47800, multicast 239.255.42.99 with TTL 4.
    pub fn lan(node_id: &str, lobby_port: u16) -> Self {
        Self {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), UDP_PORT),
            node_id: node_id.to_string(),
            lobby_port,
            fp4: None,
            room: None,
            stealth: false,
            lan: true,
            group: MULTICAST_GROUP,
            ttl: MULTICAST_TTL,
            scan_port: UDP_PORT,
            cache_path: None,
            initial_peers: Vec::new(),
            ifaces_override: None,
        }
    }

    /// Loopback-only configuration for tests and local demos: ephemeral port, no LAN.
    pub fn loopback(node_id: &str, lobby_port: u16) -> Self {
        Self {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            node_id: node_id.to_string(),
            lobby_port,
            fp4: None,
            room: None,
            stealth: false,
            lan: false,
            group: MULTICAST_GROUP,
            ttl: MULTICAST_TTL,
            scan_port: UDP_PORT,
            cache_path: None,
            initial_peers: Vec::new(),
            ifaces_override: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Command {
    /// Re-announce (3 bursts) and re-probe cached colleagues; also starts a scan round
    /// when ranges are configured.
    Refresh,
    /// Unicast one colleague directly (manual "主动探测" or address card).
    Probe {
        addr: SocketAddr,
        want: Want,
        code: Option<String>,
    },
    SetRoom(Option<RoomAdvert>),
    SetStealth(bool),
    /// Tell discovery whether a live encrypted WS with this address already exists.
    SetConnected(SocketAddr, bool),
    SetScan(Vec<RangeSpec>),
    ScanNow,
    ClearPeers,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    ScanNotConfigured,
    ScanThrottled { retry_after_ms: u64 },
    ScanRange(ScanError),
    NoLanInterfaces,
}

#[derive(Debug, Clone)]
pub enum Event {
    Peer(PeerRecord),
    Bye {
        addr: SocketAddr,
        node_id: String,
    },
    ScanFinished {
        probed: usize,
        replied: usize,
        elapsed_ms: u128,
    },
    /// A scan round started; `addresses` is the number of targets being probed
    /// (derived from local interface addresses when no explicit ranges were set).
    ScanStarted {
        addresses: usize,
    },
    Warning(Warning),
    Error(String),
}

enum Task {
    Announce,
    Send { addr: SocketAddr, data: Vec<u8> },
}

struct PendingProbe {
    next_at: Instant,
    retries_left: u8,
    step: usize,
    want: Want,
    code: Option<String>,
}

struct ScanRun {
    queue: VecDeque<Ipv4Addr>,
    /// Sent in the current batch, waiting for the reply window to expire.
    inflight: HashMap<Ipv4Addr, Instant>,
    /// Every address probed in this round (replies are counted against this set,
    /// independent of the batch window).
    probed_addrs: HashSet<Ipv4Addr>,
    replied_addrs: HashSet<Ipv4Addr>,
    probed: usize,
    started: Instant,
}

/// Small SplitMix64 used only for reply jitter; not security relevant.
struct Jitter(u64);

impl Jitter {
    fn seeded() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Jitter(t ^ ((std::process::id() as u64) << 32) ^ 0xA076_1D64_78BD_642F)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }
}

/// 绑定发现用 UDP 套接字。局域网模式固定端口（47800）开启地址复用，
/// 让同一台机器上的多个实例能同时监听发现通道：广播/组播会投递给所有绑定者。
/// （Windows 默认独占绑定，第二个实例会直接报 10048。）
fn bind_discovery(cfg: &EngineConfig) -> io::Result<UdpSocket> {
    let addr = cfg.bind;
    if !cfg.lan || addr.port() == 0 {
        return UdpSocket::bind(addr);
    }
    let domain = if addr.is_ipv4() { Domain::IPV4 } else { Domain::IPV6 };
    let sock = Socket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
    sock.set_reuse_address(true)?;
    sock.bind(&addr.into())?;
    Ok(sock.into())
}

/// Live discovery node. Dropping it sends `Shutdown` and joins the worker thread.
pub struct Discovery {
    cmd: Sender<Command>,
    events: Receiver<Event>,
    peers: Arc<Mutex<RecentPeers>>,
    join: Option<JoinHandle<()>>,
    local_addr: SocketAddr,
}

impl Discovery {
    pub fn start(cfg: EngineConfig) -> io::Result<Discovery> {
        let socket = bind_discovery(&cfg)?;
        let local_addr = socket.local_addr()?;
        socket.set_nonblocking(true)?;
        let ifaces: Vec<IfaceInfo> = match &cfg.ifaces_override {
            Some(list) => list.clone(),
            None if cfg.lan => eligible_interfaces(),
            None => Vec::new(),
        };
        if cfg.lan {
            let _ = socket.set_broadcast(true);
            let _ = socket.set_multicast_loop_v4(true);
            let _ = socket.set_multicast_ttl_v4(cfg.ttl);
            for iface in &ifaces {
                let _ = socket.join_multicast_v4(&cfg.group, &iface.ip);
            }
        }
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut cache = RecentPeers::default();
        for rec in cfg.initial_peers.clone() {
            cache.upsert(rec);
        }
        if let Some(path) = &cfg.cache_path
            && cache.is_empty()
        {
            cache = RecentPeers::load(path);
        }
        let peers = Arc::new(Mutex::new(cache));
        let worker = Worker {
            socket,
            cfg,
            ifaces,
            cmd_rx,
            evt_tx,
            peers: Arc::clone(&peers),
            cache_dirty: false,
            tasks: Vec::new(),
            pending_probes: HashMap::new(),
            scan_addrs: Vec::new(),
            scan: None,
            last_scan_start: None,
            scan_port: UDP_PORT,
            reply_gate: reply_gate(),
            probe_gate: probe_rate(),
            connected: HashSet::new(),
            rng: Jitter::seeded(),
            last_maint: Instant::now(),
            saw_interface_warning: false,
        };
        let join = thread::Builder::new()
            .name("gws-discovery".into())
            .spawn(move || worker.run())?;
        Ok(Discovery {
            cmd: cmd_tx,
            events: evt_rx,
            peers,
            join: Some(join),
            local_addr,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Non-blocking send. Returns `false` once the worker has stopped.
    pub fn send(&self, cmd: Command) -> bool {
        self.cmd.send(cmd).is_ok()
    }

    pub fn recv_timeout(&self, dur: Duration) -> Option<Event> {
        self.events.recv_timeout(dur).ok()
    }

    pub fn try_recv(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    /// Drain pending events without blocking.
    pub fn drain_events(&self) -> Vec<Event> {
        let mut out = Vec::new();
        while let Ok(e) = self.events.try_recv() {
            out.push(e);
        }
        out
    }

    pub fn peers(&self) -> Vec<PeerRecord> {
        self.peers
            .lock()
            .map(|p| p.as_slice().to_vec())
            .unwrap_or_default()
    }

    /// Send `Shutdown` and wait for the worker thread to finish.
    pub fn shutdown(mut self) {
        let _ = self.cmd.send(Command::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.cmd.send(Command::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

struct Worker {
    socket: UdpSocket,
    cfg: EngineConfig,
    ifaces: Vec<IfaceInfo>,
    cmd_rx: Receiver<Command>,
    evt_tx: Sender<Event>,
    peers: Arc<Mutex<RecentPeers>>,
    cache_dirty: bool,
    tasks: Vec<(Instant, Task)>,
    pending_probes: HashMap<SocketAddr, PendingProbe>,
    scan_addrs: Vec<Ipv4Addr>,
    scan: Option<ScanRun>,
    last_scan_start: Option<Instant>,
    scan_port: u16,
    reply_gate: SlidingGate,
    probe_gate: SlidingGate,
    connected: HashSet<SocketAddr>,
    rng: Jitter,
    last_maint: Instant,
    saw_interface_warning: bool,
}

impl Worker {
    fn emit(&self, ev: Event) {
        let _ = self.evt_tx.send(ev);
    }

    fn run(mut self) {
        self.scan_port = self.cfg.scan_port;
        if self.cfg.lan && self.ifaces.is_empty() {
            self.emit(Event::Warning(Warning::NoLanInterfaces));
            self.saw_interface_warning = true;
        }
        self.schedule_announce();
        self.start_refresh_probes();
        if !self.scan_addrs.is_empty() {
            self.start_scan();
        }
        let mut buf = [0u8; 2048];
        loop {
            let now = Instant::now();
            // 1. commands
            loop {
                match self.cmd_rx.try_recv() {
                    Ok(Command::Shutdown) => {
                        self.shutdown();
                        return;
                    }
                    Ok(cmd) => self.handle_command(cmd),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.shutdown();
                        return;
                    }
                }
            }
            // 2. incoming datagrams
            loop {
                match self.socket.recv_from(&mut buf) {
                    Ok((n, src)) => {
                        let n = n.min(buf.len());
                        let data = buf[..n].to_vec();
                        self.on_datagram(&data, src, Instant::now());
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            // 3. scheduled work
            self.run_due_tasks(Instant::now());
            self.pump_probe_retries(Instant::now());
            self.pump_scan(Instant::now());
            // 4. maintenance
            if now.duration_since(self.last_maint) >= Duration::from_secs(30) {
                self.last_maint = now;
                self.reply_gate.prune(now);
                self.probe_gate.prune(now);
                self.tasks
                    .retain(|(at, _)| *at + Duration::from_secs(5) > now);
            }
            thread::sleep(TICK);
        }
    }

    fn shutdown(&mut self) {
        if self.cfg.lan
            && !self.cfg.stealth
            && let Some(bye) = bye_for(&self.cfg.node_id, self.cfg.lobby_port)
        {
            self.broadcast_all(&bye);
        }
        self.flush_cache();
    }

    fn advert(&self, is_reply: bool) -> Advert {
        Advert {
            is_reply,
            node_id: self.cfg.node_id.clone(),
            proto: PROTO,
            lobby_port: self.cfg.lobby_port,
            fp4: self.cfg.fp4.clone(),
            room: self.cfg.room.clone(),
        }
    }

    fn probe_bytes(&self, want: Want, code: Option<&str>) -> Option<Vec<u8>> {
        Probe {
            node_id: self.cfg.node_id.clone(),
            want,
            code: code.map(|s| s.to_string()),
        }
        .to_bytes()
        .ok()
    }

    // ---- outbound helpers ----------------------------------------------------

    fn broadcast_all(&mut self, data: &[u8]) {
        if !self.cfg.lan {
            return;
        }
        let port = self.cfg.bind.port();
        if self.cfg.group.is_multicast() {
            let group_dst = SocketAddr::new(IpAddr::V4(self.cfg.group), port);
            for iface in &self.ifaces {
                if SockRef::from(&self.socket)
                    .set_multicast_if_v4(&iface.ip)
                    .is_ok()
                {
                    let _ = self.socket.send_to(data, group_dst);
                }
            }
        }
        for iface in &self.ifaces {
            if let Some(b) = iface.broadcast {
                let dst = SocketAddr::new(IpAddr::V4(b), port);
                let _ = self.socket.send_to(data, dst);
            }
        }
    }

    fn schedule_announce(&mut self) {
        if !self.cfg.lan || self.cfg.stealth {
            return;
        }
        let now = Instant::now();
        for ms in [0u64, 300, 1000] {
            self.tasks
                .push((now + Duration::from_millis(ms), Task::Announce));
        }
    }

    fn schedule_send(&mut self, addr: SocketAddr, data: Vec<u8>, delay: Duration) {
        self.tasks
            .push((Instant::now() + delay, Task::Send { addr, data }));
    }

    fn run_due_tasks(&mut self, now: Instant) {
        if self.tasks.is_empty() {
            return;
        }
        let due: Vec<Task> = {
            let mut due = Vec::new();
            let mut i = 0;
            while i < self.tasks.len() {
                if self.tasks[i].0 <= now {
                    due.push(self.tasks.remove(i).1);
                } else {
                    i += 1;
                }
            }
            due
        };
        for task in due {
            match task {
                Task::Announce => {
                    if self.cfg.stealth {
                        continue;
                    }
                    if let Ok(bytes) = self.advert(false).to_bytes() {
                        self.broadcast_all(&bytes);
                    }
                }
                Task::Send { addr, data } => {
                    let _ = self.socket.send_to(&data, addr);
                }
            }
        }
    }

    // ---- probe scheduling -----------------------------------------------------

    fn start_refresh_probes(&mut self) {
        if self.cfg.stealth {
            return;
        }
        let addrs: Vec<SocketAddr> = self
            .peers
            .lock()
            .map(|p| p.iter().map(|r| r.addr).collect())
            .unwrap_or_default();
        let now = Instant::now();
        for addr in addrs {
            self.pending_probes.entry(addr).or_insert(PendingProbe {
                next_at: now,
                retries_left: PROBE_BACKOFF_SECS.len() as u8,
                step: 0,
                want: Want::Lobby,
                code: None,
            });
        }
    }

    fn pump_probe_retries(&mut self, now: Instant) {
        if self.pending_probes.is_empty() {
            return;
        }
        let due: Vec<SocketAddr> = self
            .pending_probes
            .iter()
            .filter(|(_, p)| p.next_at <= now)
            .map(|(a, _)| *a)
            .collect();
        for addr in due {
            let Some(p) = self.pending_probes.get(&addr) else {
                continue;
            };
            if let Some(bytes) = self.probe_bytes(p.want, p.code.as_deref()) {
                let _ = self.socket.send_to(&bytes, addr);
            }
            let retries_left = p.retries_left;
            let step = p.step;
            if retries_left == 0 {
                self.pending_probes.remove(&addr);
            } else if let Some(p) = self.pending_probes.get_mut(&addr) {
                let wait = PROBE_BACKOFF_SECS.get(step).copied().unwrap_or(8);
                p.retries_left = retries_left - 1;
                p.step = step + 1;
                p.next_at = now + Duration::from_secs(wait);
            }
        }
    }

    // ---- inbound handling -----------------------------------------------------

    fn on_datagram(&mut self, data: &[u8], src: SocketAddr, now: Instant) {
        if data.len() > MAX_PACKET {
            return;
        }
        let Ok(pkt) = parse(data) else { return };
        // Our own announcements loop back (multicast loopback) and scan probes can
        // hit our own address: never learn ourselves as a colleague.
        if is_own_packet(&self.cfg.node_id, &pkt) {
            return;
        }
        // Replies only make sense for probes we sent; in stealth we never probe.
        match pkt {
            Packet::Announce(a) => {
                if self.cfg.stealth {
                    return;
                }
                // Unsolicited announce: notify only when the peer is new or changed.
                self.learn_peer(a.node_id, a.fp4, a.lobby_port, src, false);
                self.maybe_reply(src, now);
            }
            Packet::Probe(p) => {
                // Rate-limit before doing any work (20 probes / second / source).
                if !self.probe_gate.allow(src.ip(), now) {
                    return;
                }
                if self.cfg.stealth {
                    return;
                }
                let matches = match (p.want, p.code.as_deref()) {
                    (Want::Lobby, _) => true,
                    (Want::Room, Some(code)) => self
                        .cfg
                        .room
                        .as_ref()
                        .is_some_and(|r| r.joinable && r.code == code),
                    _ => false,
                };
                if !matches {
                    // Room code mismatch: stay silent, do not reveal that we exist.
                    return;
                }
                self.learn_sighting(p.node_id, src);
                self.maybe_reply(src, now);
            }
            Packet::Reply(a) => {
                if self.cfg.stealth {
                    return;
                }
                self.pending_probes.remove(&src);
                if let Some(scan) = self.scan.as_mut()
                    && let IpAddr::V4(v4) = src.ip()
                    && scan.probed_addrs.contains(&v4)
                {
                    scan.replied_addrs.insert(v4);
                }
                // A reply is a direct answer to a probe we sent: always notify.
                self.learn_peer(a.node_id, a.fp4, a.lobby_port, src, true);
            }
            Packet::Bye(b) => {
                self.pending_probes.remove(&src);
                let removed = self
                    .peers
                    .lock()
                    .ok()
                    .and_then(|mut p| p.remove_by_node(&b.node_id));
                if removed.is_some() {
                    self.cache_dirty = true;
                    self.flush_cache();
                }
                self.emit(Event::Bye {
                    addr: src,
                    node_id: b.node_id,
                });
            }
        }
    }

    fn maybe_reply(&mut self, src: SocketAddr, now: Instant) {
        if self.connected.contains(&src) {
            return;
        }
        if !self.reply_gate.allow(src.ip(), now) {
            return;
        }
        let Ok(bytes) = self.advert(true).to_bytes() else {
            return;
        };
        let delay = Duration::from_millis(self.rng.below(REPLY_DELAY_MAX_MS + 1));
        self.schedule_send(src, bytes, delay);
    }

    fn learn_peer(
        &mut self,
        node_id: String,
        fp4: Option<String>,
        lobby_port: u16,
        src: SocketAddr,
        always_notify: bool,
    ) {
        let rec = PeerRecord {
            addr: src,
            node_id,
            fp4,
            lobby_port,
            last_seen_secs: now_secs(),
        };
        let changed = match self.peers.lock() {
            Ok(mut p) => p.upsert(rec.clone()),
            Err(_) => return,
        };
        if changed {
            self.cache_dirty = true;
            self.flush_cache();
        }
        // 已缓存但尚未连上的同事，每次公告/探测都要通知上层去拨号：
        // 老同事重启后公告内容与缓存完全一致（changed=false），若不再通知，
        // 重新打开软件时两边都不会互相拨号，缓存反而挡住了重连。
        if changed || always_notify || !self.connected.contains(&rec.addr) {
            self.emit(Event::Peer(rec));
        }
    }

    /// A probe tells us who is asking and from where, but carries no fingerprint.
    fn learn_sighting(&mut self, node_id: String, src: SocketAddr) {
        let known = self
            .peers
            .lock()
            .map(|p| p.iter().any(|r| r.node_id == node_id || r.addr == src))
            .unwrap_or(true);
        if known {
            return;
        }
        self.learn_peer(node_id, None, 0, src, true);
    }

    fn flush_cache(&mut self) {
        if !self.cache_dirty {
            return;
        }
        self.cache_dirty = false;
        if let Some(path) = &self.cfg.cache_path
            && let Ok(p) = self.peers.lock()
        {
            // Best effort: a read-only config dir must not take discovery down.
            let _ = p.save(path);
        }
    }

    // ---- commands ---------------------------------------------------------------

    fn handle_command(&mut self, cmd: Command) {
        let now = Instant::now();
        match cmd {
            Command::Refresh => {
                self.schedule_announce();
                self.start_refresh_probes();
                if !self.scan_addrs.is_empty() {
                    self.start_scan();
                }
            }
            Command::Probe { addr, want, code } => {
                if self.cfg.stealth {
                    return;
                }
                let ok_code = match (want, &code) {
                    (Want::Lobby, _) => true,
                    (Want::Room, Some(c)) => c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit()),
                    _ => false,
                };
                if !ok_code {
                    return;
                }
                if let Some(bytes) = self.probe_bytes(want, code.as_deref()) {
                    let _ = self.socket.send_to(&bytes, addr);
                }
                self.pending_probes.insert(
                    addr,
                    PendingProbe {
                        next_at: now + Duration::from_secs(PROBE_BACKOFF_SECS[0]),
                        retries_left: 2,
                        step: 1,
                        want,
                        code,
                    },
                );
            }
            Command::SetRoom(room) => {
                if let Some(r) = &room
                    && r.validate().is_err()
                {
                    return;
                }
                self.cfg.room = room;
                self.schedule_announce();
            }
            Command::SetStealth(on) => {
                self.cfg.stealth = on;
                if !on {
                    self.schedule_announce();
                    self.start_refresh_probes();
                }
            }
            Command::SetConnected(addr, on) => {
                if on {
                    self.connected.insert(addr);
                } else {
                    self.connected.remove(&addr);
                }
            }
            Command::SetScan(specs) => {
                let mut addrs = Vec::new();
                let mut err = None;
                for spec in specs {
                    match expand(spec, MAX_SCAN_ADDRS.saturating_sub(addrs.len())) {
                        Ok(list) => addrs.extend(list),
                        Err(e) => {
                            err = Some(e);
                            break;
                        }
                    }
                }
                if addrs.len() > MAX_SCAN_ADDRS {
                    err = Some(ScanError::RangeTooLarge {
                        count: addrs.len(),
                        max: MAX_SCAN_ADDRS,
                    });
                }
                if let Some(e) = err {
                    self.emit(Event::Warning(Warning::ScanRange(e)));
                    return;
                }
                addrs.sort_unstable_by_key(|ip| u32::from(*ip));
                addrs.dedup();
                self.scan_addrs = addrs;
            }
            Command::ScanNow => {
                // No explicit ranges configured? Derive them from this machine's
                // own interface addresses (whatever subnet we happen to be on).
                if self.scan_addrs.is_empty() && !self.fill_scan_auto() {
                    self.emit(Event::Warning(Warning::ScanNotConfigured));
                } else {
                    self.start_scan();
                }
            }
            Command::ClearPeers => {
                if let Ok(mut p) = self.peers.lock() {
                    p.clear();
                    if let Some(path) = &self.cfg.cache_path {
                        let _ = p.save(path);
                    }
                }
                self.pending_probes.clear();
            }
            Command::Shutdown => {}
        }
    }

    // ---- subnet scan -----------------------------------------------------------

    /// Fill `scan_addrs` from the subnets this machine actually sits on
    /// (`auto_scan_ranges`): no private range is hardcoded, so at home on
    /// 192.168.x it scans that, in the office on 10.x it scans that. Our own
    /// addresses are left out. Returns `false` when nothing could be derived.
    fn fill_scan_auto(&mut self) -> bool {
        let specs = auto_scan_ranges(&self.ifaces, MAX_SCAN_ADDRS);
        let own: HashSet<Ipv4Addr> = self.ifaces.iter().map(|i| i.ip).collect();
        let mut addrs: Vec<Ipv4Addr> = Vec::new();
        for spec in specs {
            let room = MAX_SCAN_ADDRS.saturating_sub(addrs.len());
            match expand(spec, room) {
                Ok(list) => addrs.extend(list.into_iter().filter(|ip| !own.contains(ip))),
                Err(_) => break,
            }
        }
        addrs.sort_unstable_by_key(|ip| u32::from(*ip));
        addrs.dedup();
        if addrs.is_empty() {
            return false;
        }
        self.scan_addrs = addrs;
        true
    }

    fn start_scan(&mut self) {
        let now = Instant::now();
        if self.cfg.stealth {
            return;
        }
        if self.scan_addrs.is_empty() {
            self.emit(Event::Warning(Warning::ScanNotConfigured));
            return;
        }
        if let Some(last) = self.last_scan_start {
            let elapsed = now.duration_since(last);
            if elapsed < SCAN_MIN_INTERVAL {
                let retry_after_ms = (SCAN_MIN_INTERVAL - elapsed).as_millis() as u64;
                self.emit(Event::Warning(Warning::ScanThrottled { retry_after_ms }));
                return;
            }
        }
        self.last_scan_start = Some(now);
        self.emit(Event::ScanStarted {
            addresses: self.scan_addrs.len(),
        });
        self.scan = Some(ScanRun {
            queue: self.scan_addrs.iter().copied().collect(),
            inflight: HashMap::new(),
            probed_addrs: HashSet::new(),
            replied_addrs: HashSet::new(),
            probed: 0,
            started: now,
        });
    }

    fn pump_scan(&mut self, now: Instant) {
        let Some(bytes) = self.probe_bytes(Want::Lobby, None) else {
            return;
        };
        let scan_port = self.scan_port;
        let Some(scan) = self.scan.as_mut() else {
            return;
        };
        // Expire probes that were not answered within the window.
        scan.inflight
            .retain(|_, sent| now.duration_since(*sent) < SCAN_WINDOW);
        while scan.inflight.len() < SCAN_CONCURRENCY {
            let Some(ip) = scan.queue.pop_front() else {
                break;
            };
            let dst = SocketAddr::new(IpAddr::V4(ip), scan_port);
            let _ = self.socket.send_to(&bytes, dst);
            scan.inflight.insert(ip, now);
            scan.probed_addrs.insert(ip);
            scan.probed += 1;
        }
        if scan.queue.is_empty() && scan.inflight.is_empty() {
            let done = self.scan.take().expect("scan present");
            self.emit(Event::ScanFinished {
                probed: done.probed,
                replied: done.replied_addrs.len(),
                elapsed_ms: now.duration_since(done.started).as_millis(),
            });
        }
    }
}

fn is_own_packet(node_id: &str, pkt: &Packet) -> bool {
    let id = match pkt {
        Packet::Announce(a) | Packet::Reply(a) => &a.node_id,
        Packet::Probe(p) => &p.node_id,
        Packet::Bye(b) => &b.node_id,
    };
    id == node_id
}

fn bye_for(node_id: &str, lobby_port: u16) -> Option<Vec<u8>> {
    Bye {
        node_id: node_id.to_string(),
        proto: PROTO,
        lobby_port,
    }
    .to_bytes()
    .ok()
}

/// Convenience for callers holding a comma/newline separated range list.
pub fn parse_ranges(text: &str) -> Result<Vec<Ipv4Addr>, ScanError> {
    parse_scan_list(text)
}
