//! Wire format for UDP discovery (port 47800).
//!
//! Every datagram is a compact JSON object carrying the magic `GWS1`. Nothing in a
//! discovery packet identifies a person: there is no nickname, no avatar and no chat
//! content, only what is needed to find a peer again.
//!
//! Sizes: every packet is <= 512 bytes. `probe` is the packet an active prober sends
//! to many addresses, so it has a hard 64-byte budget and uses short keys
//! (`m/t/n/w/c`). `announce`, `reply` and `bye` use the readable field names from the
//! design document (`type`, `nodeId`, `proto`, `lobbyPort`, `room`, `fp4`).

use std::fmt;
use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

pub const MAGIC: &str = "GWS1";
pub const PROTO: u16 = 1;
/// Hard cap for every discovery datagram.
pub const MAX_PACKET: usize = 512;
/// Hard cap for a `probe` datagram (sent to many addresses, keep it tiny).
pub const MAX_PROBE: usize = 64;
pub const UDP_PORT: u16 = 47800;
pub const MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 99);
/// TTL for multicast announcements that try to cross layer-3 boundaries.
pub const MULTICAST_TTL: u32 = 4;
/// Room ports live in 17890..=17899.
pub const ROOM_PORT_RANGE: std::ops::RangeInclusive<u16> = 17890..=17999;
pub const MAX_NODE_ID: usize = 12;
pub const MAX_FP4: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    TooLarge { len: usize, max: usize },
    NotUtf8,
    BadJson,
    BadMagic,
    WrongProto(u16),
    BadField(&'static str),
    UnknownType,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireError::TooLarge { len, max } => write!(f, "packet too large: {len} > {max}"),
            WireError::NotUtf8 => write!(f, "packet is not UTF-8"),
            WireError::BadJson => write!(f, "packet is not a JSON object"),
            WireError::BadMagic => write!(f, "missing GWS1 magic"),
            WireError::WrongProto(p) => write!(f, "unsupported proto {p}"),
            WireError::BadField(name) => write!(f, "invalid field {name}"),
            WireError::UnknownType => write!(f, "unknown packet type"),
        }
    }
}

impl std::error::Error for WireError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RulesetName {
    Structural,
    Classic,
}

impl RulesetName {
    pub fn as_str(self) -> &'static str {
        match self {
            RulesetName::Structural => "structural",
            RulesetName::Classic => "classic",
        }
    }
}

/// Room card carried inside announcements and replies. Never includes the host's
/// nickname or anything about the players beyond head count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomAdvert {
    pub code: String,
    pub port: u16,
    pub players: u8,
    pub capacity: u8,
    pub joinable: bool,
    pub ruleset: RulesetName,
    /// 房主已就绪（已封存机库）——让茶水间房间卡片直接显示「房主已准备」。
    #[serde(default)]
    pub host_ready: bool,
    /// 另一位玩家已就绪。
    #[serde(default)]
    pub guest_ready: bool,
}

impl RoomAdvert {
    pub fn validate(&self) -> Result<(), WireError> {
        if self.code.len() != 6 || !self.code.bytes().all(|b| b.is_ascii_digit()) {
            return Err(WireError::BadField("room.code"));
        }
        if !ROOM_PORT_RANGE.contains(&self.port) {
            return Err(WireError::BadField("room.port"));
        }
        if self.capacity == 0 || self.capacity > 8 {
            return Err(WireError::BadField("room.capacity"));
        }
        if self.players > self.capacity {
            return Err(WireError::BadField("room.players"));
        }
        Ok(())
    }
}

pub fn valid_node_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_NODE_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn valid_fp4(fp: &str) -> bool {
    fp.len() == MAX_FP4 && fp.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What a prober is looking for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    Lobby,
    Room,
}

impl Want {
    pub fn as_str(self) -> &'static str {
        match self {
            Want::Lobby => "lobby",
            Want::Room => "room",
        }
    }
}

/// Announce or reply: tells peers how to reach this node's lobby and current room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advert {
    /// `true` = reply (unicast answer to a probe/announce), `false` = announce.
    pub is_reply: bool,
    pub node_id: String,
    pub proto: u16,
    pub lobby_port: u16,
    pub fp4: Option<String>,
    pub room: Option<RoomAdvert>,
}

#[derive(Serialize)]
struct AdvertWire<'a> {
    m: &'static str,
    #[serde(rename = "type")]
    kind: &'static str,
    proto: u16,
    #[serde(rename = "nodeId")]
    node_id: &'a str,
    #[serde(rename = "lobbyPort")]
    lobby_port: u16,
    fp4: Option<&'a str>,
    room: Option<&'a RoomAdvert>,
}

impl Advert {
    pub fn validate(&self) -> Result<(), WireError> {
        if self.proto != PROTO {
            return Err(WireError::WrongProto(self.proto));
        }
        if !valid_node_id(&self.node_id) {
            return Err(WireError::BadField("nodeId"));
        }
        if self.lobby_port == 0 {
            return Err(WireError::BadField("lobbyPort"));
        }
        if let Some(fp) = &self.fp4
            && !valid_fp4(fp)
        {
            return Err(WireError::BadField("fp4"));
        }
        if let Some(room) = &self.room {
            room.validate()?;
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, WireError> {
        self.validate()?;
        let wire = AdvertWire {
            m: MAGIC,
            kind: if self.is_reply { "reply" } else { "announce" },
            proto: self.proto,
            node_id: &self.node_id,
            lobby_port: self.lobby_port,
            fp4: self.fp4.as_deref(),
            room: self.room.as_ref(),
        };
        let s = serde_json::to_string(&wire).map_err(|_| WireError::BadJson)?;
        if s.len() > MAX_PACKET {
            return Err(WireError::TooLarge {
                len: s.len(),
                max: MAX_PACKET,
            });
        }
        Ok(s.into_bytes())
    }
}

/// Unicast probe. `Room` probes are only answered by the host whose room code matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub node_id: String,
    pub want: Want,
    pub code: Option<String>,
}

#[derive(Serialize)]
struct ProbeWire<'a> {
    m: &'static str,
    t: &'static str,
    n: &'a str,
    w: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    c: Option<&'a str>,
}

impl Probe {
    pub fn validate(&self) -> Result<(), WireError> {
        if !valid_node_id(&self.node_id) {
            return Err(WireError::BadField("n"));
        }
        match (self.want, &self.code) {
            (Want::Lobby, None) => Ok(()),
            (Want::Room, Some(code))
                if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) =>
            {
                Ok(())
            }
            _ => Err(WireError::BadField("c")),
        }
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, WireError> {
        self.validate()?;
        let wire = ProbeWire {
            m: MAGIC,
            t: "q",
            n: &self.node_id,
            w: self.want.as_str(),
            c: self.code.as_deref(),
        };
        let s = serde_json::to_string(&wire).map_err(|_| WireError::BadJson)?;
        if s.len() > MAX_PROBE {
            return Err(WireError::TooLarge {
                len: s.len(),
                max: MAX_PROBE,
            });
        }
        Ok(s.into_bytes())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bye {
    pub node_id: String,
    pub proto: u16,
    pub lobby_port: u16,
}

#[derive(Serialize)]
struct ByeWire<'a> {
    m: &'static str,
    #[serde(rename = "type")]
    kind: &'static str,
    proto: u16,
    #[serde(rename = "nodeId")]
    node_id: &'a str,
    #[serde(rename = "lobbyPort")]
    lobby_port: u16,
}

impl Bye {
    pub fn to_bytes(&self) -> Result<Vec<u8>, WireError> {
        if !valid_node_id(&self.node_id) {
            return Err(WireError::BadField("nodeId"));
        }
        let wire = ByeWire {
            m: MAGIC,
            kind: "bye",
            proto: self.proto,
            node_id: &self.node_id,
            lobby_port: self.lobby_port,
        };
        let s = serde_json::to_string(&wire).map_err(|_| WireError::BadJson)?;
        if s.len() > MAX_PACKET {
            return Err(WireError::TooLarge {
                len: s.len(),
                max: MAX_PACKET,
            });
        }
        Ok(s.into_bytes())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    Announce(Advert),
    Reply(Advert),
    Probe(Probe),
    Bye(Bye),
}

#[derive(Deserialize)]
struct RawRoom {
    code: String,
    port: u16,
    players: u8,
    capacity: u8,
    joinable: bool,
    ruleset: RulesetName,
    #[serde(default)]
    host_ready: bool,
    #[serde(default)]
    guest_ready: bool,
}

fn raw_str<'a>(v: &'a serde_json::Value, key: &str) -> Result<&'a str, WireError> {
    v.get(key)
        .and_then(|x| x.as_str())
        .ok_or(WireError::BadField("type"))
}

fn opt_str<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str())
}

fn req_u64(v: &serde_json::Value, key: &str) -> Result<u64, WireError> {
    v.get(key)
        .and_then(|x| x.as_u64())
        .ok_or(WireError::BadField("type"))
}

fn parse_room(v: &serde_json::Value) -> Result<Option<RoomAdvert>, WireError> {
    match v.get("room") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(room) => {
            let r: RawRoom =
                serde_json::from_value(room.clone()).map_err(|_| WireError::BadField("room"))?;
            let advert = RoomAdvert {
                code: r.code,
                port: r.port,
                players: r.players,
                capacity: r.capacity,
                joinable: r.joinable,
                ruleset: r.ruleset,
                host_ready: r.host_ready,
                guest_ready: r.guest_ready,
            };
            advert.validate()?;
            Ok(Some(advert))
        }
    }
}

fn parse_advert(v: &serde_json::Value, is_reply: bool) -> Result<Advert, WireError> {
    let proto = match v.get("proto") {
        None => PROTO,
        Some(x) => x.as_u64().ok_or(WireError::BadField("proto"))? as u16,
    };
    let node_id = raw_str(v, "nodeId")?.to_string();
    let lobby_port = req_u64(v, "lobbyPort")? as u16;
    let fp4 = opt_str(v, "fp4").map(|s| s.to_string());
    let room = parse_room(v)?;
    let advert = Advert {
        is_reply,
        node_id,
        proto,
        lobby_port,
        fp4,
        room,
    };
    advert.validate()?;
    Ok(advert)
}

fn parse_probe(v: &serde_json::Value) -> Result<Probe, WireError> {
    // `proto` is optional on probes (omitted to stay inside the 64-byte budget).
    if let Some(p) = v.get("proto") {
        let p = p.as_u64().ok_or(WireError::BadField("proto"))? as u16;
        if p != PROTO {
            return Err(WireError::WrongProto(p));
        }
    }
    let node_id = raw_str(v, "n")?.to_string();
    let want = match raw_str(v, "w")? {
        "lobby" => Want::Lobby,
        "room" => Want::Room,
        _ => return Err(WireError::BadField("w")),
    };
    let code = opt_str(v, "c").map(|s| s.to_string());
    let probe = Probe {
        node_id,
        want,
        code,
    };
    probe.validate()?;
    Ok(probe)
}

/// Parse an incoming datagram. Anything malformed is rejected; callers drop it silently.
pub fn parse(bytes: &[u8]) -> Result<Packet, WireError> {
    if bytes.len() > MAX_PACKET {
        return Err(WireError::TooLarge {
            len: bytes.len(),
            max: MAX_PACKET,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| WireError::NotUtf8)?;
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| WireError::BadJson)?;
    if !v.is_object() {
        return Err(WireError::BadJson);
    }
    if v.get("m").and_then(|x| x.as_str()) != Some(MAGIC) {
        return Err(WireError::BadMagic);
    }
    // Probes use the short key `t` (the long key `type` is accepted too).
    let kind = v
        .get("type")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("t").and_then(|x| x.as_str()));
    match kind {
        Some("announce") => {
            let proto = check_proto(&v)?;
            let _ = proto;
            Ok(Packet::Announce(parse_advert(&v, false)?))
        }
        Some("reply") => Ok(Packet::Reply(parse_advert(&v, true)?)),
        Some("bye") => {
            let proto = check_proto(&v)?;
            let node_id = raw_str(&v, "nodeId")?.to_string();
            if !valid_node_id(&node_id) {
                return Err(WireError::BadField("nodeId"));
            }
            let lobby_port = req_u64(&v, "lobbyPort")? as u16;
            Ok(Packet::Bye(Bye {
                node_id,
                proto,
                lobby_port,
            }))
        }
        Some("q") | Some("probe") => Ok(Packet::Probe(parse_probe(&v)?)),
        Some(_) => Err(WireError::UnknownType),
        None => Err(WireError::UnknownType),
    }
}

fn check_proto(v: &serde_json::Value) -> Result<u16, WireError> {
    let proto = match v.get("proto") {
        None => PROTO,
        Some(x) => x.as_u64().ok_or(WireError::BadField("proto"))? as u16,
    };
    if proto != PROTO {
        return Err(WireError::WrongProto(proto));
    }
    Ok(proto)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> RoomAdvert {
        RoomAdvert {
            code: "482917".into(),
            port: 17890,
            players: 2,
            capacity: 8,
            joinable: true,
            ruleset: RulesetName::Structural,
            host_ready: false,
            guest_ready: false,
        }
    }

    #[test]
    fn announce_round_trip() {
        let a = Advert {
            is_reply: false,
            node_id: "a1b2c3d4".into(),
            proto: PROTO,
            lobby_port: 17890,
            fp4: Some("7F3A".into()),
            room: None,
        };
        let bytes = a.to_bytes().unwrap();
        assert!(bytes.len() <= MAX_PACKET);
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains("\"type\":\"announce\""));
        assert!(text.contains("\"m\":\"GWS1\""));
        assert_eq!(parse(&bytes).unwrap(), Packet::Announce(a));
    }

    #[test]
    fn reply_with_room_round_trip() {
        let a = Advert {
            is_reply: true,
            node_id: "a1b2c3d4".into(),
            proto: PROTO,
            lobby_port: 17890,
            fp4: Some("7F3A".into()),
            room: Some(room()),
        };
        let bytes = a.to_bytes().unwrap();
        assert_eq!(parse(&bytes).unwrap(), Packet::Reply(a));
    }

    #[test]
    fn probe_fits_64_bytes_even_with_room_code() {
        let lobby = Probe {
            node_id: "a1b2c3d4".into(),
            want: Want::Lobby,
            code: None,
        };
        let b = lobby.to_bytes().unwrap();
        assert!(b.len() <= MAX_PROBE, "lobby probe {} bytes", b.len());
        assert_eq!(parse(&b).unwrap(), Packet::Probe(lobby));

        let room_probe = Probe {
            node_id: "a1b2c3d4".into(),
            want: Want::Room,
            code: Some("482917".into()),
        };
        let b = room_probe.to_bytes().unwrap();
        assert!(b.len() <= MAX_PROBE, "room probe {} bytes", b.len());
        assert_eq!(b.len(), 59);
        assert_eq!(parse(&b).unwrap(), Packet::Probe(room_probe));

        // A 12-character node id still fits (59 + 4).
        let long = Probe {
            node_id: "abcdefghijkl".into(),
            want: Want::Room,
            code: Some("482917".into()),
        };
        assert!(long.to_bytes().unwrap().len() <= MAX_PROBE);
        // 13 characters is rejected by validation before the size check.
        let too_long = Probe {
            node_id: "abcdefghijklm".into(),
            want: Want::Lobby,
            code: None,
        };
        assert_eq!(too_long.to_bytes(), Err(WireError::BadField("n")));
    }

    #[test]
    fn probe_requires_code_for_room_and_rejects_code_for_lobby() {
        let missing = Probe {
            node_id: "a1b2c3d4".into(),
            want: Want::Room,
            code: None,
        };
        assert!(missing.to_bytes().is_err());
        let stray = Probe {
            node_id: "a1b2c3d4".into(),
            want: Want::Lobby,
            code: Some("482917".into()),
        };
        assert!(stray.to_bytes().is_err());
    }

    #[test]
    fn bye_round_trip() {
        let b = Bye {
            node_id: "a1b2c3d4".into(),
            proto: PROTO,
            lobby_port: 17890,
        };
        let bytes = b.to_bytes().unwrap();
        assert_eq!(parse(&bytes).unwrap(), Packet::Bye(b));
    }

    #[test]
    fn discovery_packets_carry_no_nickname_avatar_or_chat() {
        let a = Advert {
            is_reply: false,
            node_id: "a1b2c3d4".into(),
            proto: PROTO,
            lobby_port: 17890,
            fp4: Some("7F3A".into()),
            room: Some(room()),
        };
        let text = String::from_utf8(a.to_bytes().unwrap()).unwrap();
        for forbidden in ["nick", "avatar", "chat", "text", "message", "msg"] {
            assert!(
                !text.contains(forbidden),
                "announce leaked {forbidden}: {text}"
            );
        }
        let p = Probe {
            node_id: "a1b2c3d4".into(),
            want: Want::Lobby,
            code: None,
        };
        let text = String::from_utf8(p.to_bytes().unwrap()).unwrap();
        for forbidden in ["nick", "avatar", "chat"] {
            assert!(!text.contains(forbidden));
        }
    }

    #[test]
    fn rejects_junk_without_panicking() {
        assert_eq!(parse(b""), Err(WireError::BadJson));
        assert_eq!(parse(b"hello"), Err(WireError::BadJson));
        assert_eq!(parse(b"[1,2,3]"), Err(WireError::BadJson));
        assert_eq!(
            parse(b"{\"m\":\"XXXX\",\"type\":\"bye\"}"),
            Err(WireError::BadMagic)
        );
        assert_eq!(
            parse(b"{\"m\":\"GWS1\",\"type\":\"nope\"}"),
            Err(WireError::UnknownType)
        );
        assert_eq!(parse(&[0xff, 0xfe]), Err(WireError::NotUtf8));
        let huge = vec![b' '; MAX_PACKET + 1];
        assert!(matches!(parse(&huge), Err(WireError::TooLarge { .. })));
        assert!(parse(b"{\"m\":\"GWS1\",\"type\":\"q\"}").is_err());
        assert!(
            parse(b"{\"m\":\"GWS1\",\"type\":\"bye\",\"nodeId\":\"a1\",\"lobbyPort\":\"x\"}")
                .is_err()
        );
    }

    #[test]
    fn rejects_bad_fields() {
        let bad_room = Advert {
            is_reply: false,
            node_id: "a1b2c3d4".into(),
            proto: PROTO,
            lobby_port: 17890,
            fp4: None,
            room: Some(RoomAdvert {
                code: "12345".into(),
                ..room()
            }),
        };
        assert_eq!(bad_room.to_bytes(), Err(WireError::BadField("room.code")));
        let bad_port = Advert {
            room: Some(RoomAdvert { port: 80, ..room() }),
            ..bad_room_without_room()
        };
        assert_eq!(bad_port.to_bytes(), Err(WireError::BadField("room.port")));
        let bad_fp = Advert {
            fp4: Some("ZZZZ".into()),
            ..bad_room_without_room()
        };
        assert_eq!(bad_fp.to_bytes(), Err(WireError::BadField("fp4")));
        let wrong_proto = Advert {
            proto: 2,
            ..bad_room_without_room()
        };
        assert_eq!(wrong_proto.to_bytes(), Err(WireError::WrongProto(2)));
    }

    fn bad_room_without_room() -> Advert {
        Advert {
            is_reply: false,
            node_id: "a1b2c3d4".into(),
            proto: PROTO,
            lobby_port: 17890,
            fp4: None,
            room: None,
        }
    }
}
