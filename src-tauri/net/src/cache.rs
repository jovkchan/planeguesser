//! Recently seen colleagues: the unicast "call them back" list.
//!
//! Stores at most 32 addresses (`IP:port` + short fingerprint + node id + last seen
//! time). It is the only discovery state written to disk besides the local profile,
//! and it never contains chat content. The user can clear it from settings.

use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const MAX_RECENT_PEERS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRecord {
    pub addr: SocketAddr,
    pub node_id: String,
    #[serde(default)]
    pub fp4: Option<String>,
    /// 对方公告的茶水间大厅 WS 监听端口（0 = 未知）。
    #[serde(default)]
    pub lobby_port: u16,
    /// Unix seconds when this peer was last heard from.
    #[serde(default)]
    pub last_seen_secs: u64,
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheFile {
    v: u32,
    peers: Vec<PeerRecord>,
}

#[derive(Debug, Clone)]
pub struct RecentPeers {
    cap: usize,
    items: Vec<PeerRecord>,
}

impl Default for RecentPeers {
    fn default() -> Self {
        Self::new(MAX_RECENT_PEERS)
    }
}

impl RecentPeers {
    pub fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            items: Vec::new(),
        }
    }

    /// Insert or refresh a peer. Matching is by node id first, then by address, so a
    /// colleague who reconnects from a new DHCP address does not leave a stale entry.
    /// Returns `true` when the visible fields (fp4 / node id) changed or the peer is new.
    pub fn upsert(&mut self, rec: PeerRecord) -> bool {
        let existing = self
            .items
            .iter()
            .position(|p| p.node_id == rec.node_id)
            .or_else(|| self.items.iter().position(|p| p.addr == rec.addr));
        match existing {
            Some(i) => {
                let old = self.items.remove(i);
                let changed = old.fp4 != rec.fp4
                    || old.node_id != rec.node_id
                    || (rec.lobby_port != 0 && old.lobby_port != rec.lobby_port);
                self.items.push(rec);
                changed
            }
            None => {
                self.items.push(rec);
                while self.items.len() > self.cap {
                    self.items.remove(0);
                }
                true
            }
        }
    }

    pub fn remove_by_node(&mut self, node_id: &str) -> Option<PeerRecord> {
        let i = self.items.iter().position(|p| p.node_id == node_id)?;
        Some(self.items.remove(i))
    }

    pub fn remove_by_addr(&mut self, addr: &SocketAddr) -> Option<PeerRecord> {
        let i = self.items.iter().position(|p| p.addr == *addr)?;
        Some(self.items.remove(i))
    }

    pub fn get(&self, addr: &SocketAddr) -> Option<&PeerRecord> {
        self.items.iter().find(|p| p.addr == *addr)
    }

    pub fn iter(&self) -> impl Iterator<Item = &PeerRecord> {
        self.items.iter()
    }

    pub fn as_slice(&self) -> &[PeerRecord] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Parse cached peers from JSON. Corrupt, oversized or foreign files yield an empty
    /// list (discovery simply starts cold) instead of failing the app.
    pub fn from_json(text: &str) -> Self {
        let parsed: Result<CacheFile, _> = serde_json::from_str(text);
        let mut out = Self::default();
        if let Ok(file) = parsed
            && file.v == 1
        {
            for rec in file.peers {
                if rec.node_id.is_empty() || rec.node_id.len() > 16 {
                    continue;
                }
                if out
                    .items
                    .iter()
                    .any(|p| p.node_id == rec.node_id || p.addr == rec.addr)
                {
                    continue;
                }
                out.items.push(rec);
                if out.items.len() >= out.cap {
                    break;
                }
            }
        }
        out
    }

    pub fn to_json(&self) -> String {
        let file = CacheFile {
            v: 1,
            peers: self.items.clone(),
        };
        serde_json::to_string(&file).unwrap_or_else(|_| "{\"v\":1,\"peers\":[]}".into())
    }

    /// Load from `path`; a missing or unreadable file gives an empty list.
    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text),
            Err(_) => Self::default(),
        }
    }

    /// Save atomically (write temp file, then rename over the target).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, self.to_json())?;
        fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    fn rec(port: u16, node: &str) -> PeerRecord {
        PeerRecord {
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 23, 45, 60)), port),
            node_id: node.into(),
            fp4: Some("7F3A".into()),
            lobby_port: 17900,
            last_seen_secs: 1_700_000_000,
        }
    }

    #[test]
    fn caps_at_32_and_evicts_oldest() {
        let mut peers = RecentPeers::default();
        for i in 0..40u16 {
            let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 23, 45, i as u8)), 47800);
            peers.upsert(PeerRecord {
                addr,
                node_id: format!("node{i:04}"),
                fp4: None,
                lobby_port: 0,
                last_seen_secs: 1,
            });
        }
        assert_eq!(peers.len(), MAX_RECENT_PEERS);
        assert_eq!(peers.as_slice()[0].node_id, "node0008");
        assert_eq!(peers.as_slice()[31].node_id, "node0039");
    }

    #[test]
    fn upsert_by_node_moves_to_back_and_reports_change() {
        let mut peers = RecentPeers::default();
        assert!(peers.upsert(rec(47800, "aaaa1111")));
        let mut same = rec(47800, "aaaa1111");
        // Duplicate insert is not a visible change.
        assert!(!peers.upsert(same.clone()));
        assert_eq!(peers.len(), 1);
        same.fp4 = Some("BEEF".into());
        assert!(peers.upsert(same));
        assert_eq!(peers.len(), 1);
        assert_eq!(peers.as_slice()[0].fp4.as_deref(), Some("BEEF"));
    }

    #[test]
    fn same_node_new_address_replaces_old_address() {
        let mut peers = RecentPeers::default();
        peers.upsert(rec(47800, "aaaa1111"));
        let mut moved = rec(47800, "aaaa1111");
        moved.addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 23, 46, 61)), 47800);
        peers.upsert(moved.clone());
        assert_eq!(peers.len(), 1);
        assert_eq!(peers.as_slice()[0].addr, moved.addr);
    }

    #[test]
    fn json_round_trip_and_corrupt_input() {
        let mut peers = RecentPeers::default();
        peers.upsert(rec(47800, "aaaa1111"));
        peers.upsert(rec(47801, "bbbb2222"));
        let text = peers.to_json();
        let back = RecentPeers::from_json(&text);
        assert_eq!(back.as_slice(), peers.as_slice());
        assert!(RecentPeers::from_json("not json").is_empty());
        assert!(RecentPeers::from_json("{\"v\":1,\"peers\":[{\"bad\":true}]}").is_empty());
        assert!(RecentPeers::from_json("{\"v\":99,\"peers\":[]}").is_empty());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("gws-net-cache-test-{}", std::process::id()));
        let path = dir.join("peers.json");
        let mut peers = RecentPeers::default();
        peers.upsert(rec(47800, "aaaa1111"));
        peers.save(&path).unwrap();
        let back = RecentPeers::load(&path);
        assert_eq!(back.len(), 1);
        assert_eq!(back.as_slice()[0].node_id, "aaaa1111");
        // Cleanup best-effort; a leftover temp dir does not affect the test result.
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn remove_and_clear() {
        let mut peers = RecentPeers::default();
        peers.upsert(rec(47800, "aaaa1111"));
        peers.upsert(rec(47801, "bbbb2222"));
        assert!(peers.remove_by_node("aaaa1111").is_some());
        assert!(peers.remove_by_node("aaaa1111").is_none());
        assert_eq!(peers.len(), 1);
        peers.clear();
        assert!(peers.is_empty());
    }
}
