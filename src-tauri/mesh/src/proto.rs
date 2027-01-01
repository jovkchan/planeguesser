//! 线上协议：大厅消息 [`LobbyMsg`] 与房间消息 [`RoomMsg`]。全部只在加密通道里传输。
//!
//! 以及双方对局视野 [`SeatView`]：由主机用 `gws-core` 的 `Observation` 生成，只含该座位应看到的内容。

use gws_core::{Game, Mark, ObservedPlane, Placement, Pos, Ruleset, ShotReport};
use serde::{Deserialize, Serialize};

use crate::id::{fp4_of, valid_pub_hex};

pub const PROTO: u16 = 1;
pub const CHAT_MAX_CHARS: usize = 200;
pub const EMOTES: [&str; 4] = ["咖啡", "摸鱼", "收到", "炸弹"];
pub const BURN_SECS: [u8; 3] = [3, 5, 10];
pub const TTL_UNREAD: [u32; 3] = [60, 3600, 86400];
pub const HISTORY_CAP: usize = 100;
pub const HISTORY_REQ_LIMIT: usize = 50;
pub const PEERS_MAX: usize = 64;
pub const LOBBY_MAX: usize = 32;
pub const NICK_MAX_CHARS: usize = 10;
pub const AVATARS: [&str; 6] = ["mug", "cat", "calc", "plant", "stapler", "monitor"];

/// 单行文本清洗：去掉控制字符（防终端/日志注入）、首尾空白；长度按字符数限制。
pub fn clean_single_line(raw: &str, max_chars: usize) -> Result<String, String> {
    let s: String = raw.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim().to_string();
    if s.is_empty() {
        return Err("内容不能为空".into());
    }
    if s.chars().count() > max_chars {
        return Err(format!("最多 {max_chars} 个字符"));
    }
    Ok(s)
}

pub fn valid_nick(s: &str) -> bool {
    let n = s.chars().count();
    (1..=NICK_MAX_CHARS).contains(&n) && !s.chars().any(|c| c.is_control())
}

pub fn valid_avatar(a: &str) -> bool {
    AVATARS.contains(&a)
}

/// 文本里是否 `@了 nick`（艾特）。
///
/// 规则：`@昵称` 前后都不能紧贴文字/数字/下划线，避免 `@老王2` 误命中 `@老王`、
/// `a@老王` 误命中；标点、空格、行首/行尾都算边界。昵称本身可以含空格（如 `@老 王 好`）。
/// 前端 `mentionsMe`（src/game/mesh.ts）用同一套边界规则给消息高亮。
pub fn mentions_nick(text: &str, nick: &str) -> bool {
    if nick.is_empty() {
        return false;
    }
    let needle = format!("@{nick}");
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut from = 0usize;
    while from <= text.len() {
        let Some(rel) = text[from..].find(&needle) else {
            return false;
        };
        let start = from + rel;
        let end = start + needle.len();
        let before_ok = text[..start].chars().next_back().map(|c| !word(c)).unwrap_or(true);
        let after_ok = text[end..].chars().next().map(|c| !word(c)).unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        // needle 以 ASCII '@' 开头，start + 1 一定是字符边界
        from = start + 1;
    }
    false
}

// ---------------------------------------------------------------- 大厅

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatItem {
    pub id: String,
    pub from: String,
    pub nick: String,
    pub avatar: String,
    pub ts: u64,
    /// `text` / `emote` / `room`（房间卡片：text = `房号:端口:人数:容量:规则`）/ `system`
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeerRef {
    pub node_id: String,
    /// 对方在大厅 WS 上的 IP（IPv4 字面量）。
    pub ip: String,
    pub ws_port: u16,
    pub fp4: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum LobbyMsg {
    Hello {
        node_id: String,
        nick: String,
        avatar: String,
        id_pub: String,
        fp4: String,
        listen_port: u16,
        proto: u16,
    },
    Peers {
        nodes: Vec<PeerRef>,
    },
    Chat(ChatItem),
    Burn {
        id: String,
        from: String,
        nick: String,
        avatar: String,
        ts: u64,
        kind: String,
        text: String,
        burn_secs: u8,
        ttl_unread: u32,
    },
    BurnViewed {
        id: String,
        from: String,
    },
    HistoryReq {
        limit: u16,
    },
    HistoryRes {
        items: Vec<ChatItem>,
    },
    Bye {
        node_id: String,
    },
    Ping {
        ts: u64,
    },
    Pong {
        ts: u64,
    },
}

fn valid_chat_kind(kind: &str) -> bool {
    matches!(kind, "text" | "emote" | "room" | "system")
}

pub fn validate_chat(item: &ChatItem) -> Result<(), String> {
    if item.id.is_empty() || item.id.len() > 48 || item.from.is_empty() || item.from.len() > 16 {
        return Err("消息标识非法".into());
    }
    if !valid_avatar(&item.avatar) {
        return Err("头像非法".into());
    }
    if !valid_chat_kind(&item.kind) {
        return Err("消息类型非法".into());
    }
    let text = clean_single_line(&item.text, CHAT_MAX_CHARS)?;
    if item.kind == "emote" && !EMOTES.contains(&text.trim_start_matches('[').trim_end_matches(']')) {
        // 快捷表情允许带方括号的形式，但内容必须是 4 个固定表情之一
        return Err("未知快捷表情".into());
    }
    Ok(())
}

impl LobbyMsg {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            LobbyMsg::Hello {
                node_id,
                nick,
                avatar,
                id_pub,
                fp4,
                listen_port,
                proto,
            } => {
                if *proto != PROTO {
                    return Err(format!("协议版本不一致（对方 {proto}，本机 {PROTO}）"));
                }
                if node_id.is_empty() || node_id.len() > 16 {
                    return Err("节点 ID 非法".into());
                }
                if !valid_nick(nick) {
                    return Err("昵称非法".into());
                }
                if !valid_avatar(avatar) {
                    return Err("头像非法".into());
                }
                if !valid_pub_hex(id_pub) || fp4_of(id_pub) != *fp4 {
                    return Err("身份指纹校验失败".into());
                }
                if *listen_port == 0 {
                    return Err("大厅端口非法".into());
                }
                Ok(())
            }
            LobbyMsg::Peers { nodes } => {
                if nodes.len() > PEERS_MAX {
                    return Err("节点表过大".into());
                }
                for n in nodes {
                    if n.node_id.is_empty()
                        || n.node_id.len() > 16
                        || n.ip.parse::<std::net::Ipv4Addr>().is_err()
                        || n.ws_port == 0
                    {
                        return Err("节点表条目非法".into());
                    }
                }
                Ok(())
            }
            LobbyMsg::Chat(item) => validate_chat(item),
            LobbyMsg::Burn {
                id,
                from,
                nick,
                avatar,
                kind,
                text,
                burn_secs,
                ttl_unread,
                ..
            } => {
                if id.is_empty() || id.len() > 48 || from.is_empty() || from.len() > 16 {
                    return Err("消息标识非法".into());
                }
                if !valid_nick(nick) || !valid_avatar(avatar) {
                    return Err("昵称或头像非法".into());
                }
                if !valid_chat_kind(kind) || !matches!(kind.as_str(), "text" | "emote") {
                    return Err("阅后即焚只支持文本或快捷表情".into());
                }
                clean_single_line(text, CHAT_MAX_CHARS)?;
                if !BURN_SECS.contains(burn_secs) {
                    return Err("焚毁秒数只支持 3 / 5 / 10".into());
                }
                if !TTL_UNREAD.contains(ttl_unread) {
                    return Err("未读保留时长非法".into());
                }
                Ok(())
            }
            LobbyMsg::BurnViewed { id, from } => {
                if id.is_empty() || id.len() > 48 || from.is_empty() || from.len() > 16 {
                    return Err("回执字段非法".into());
                }
                Ok(())
            }
            LobbyMsg::HistoryReq { limit } => {
                if *limit == 0 || *limit as usize > HISTORY_REQ_LIMIT {
                    return Err("历史条数非法".into());
                }
                Ok(())
            }
            LobbyMsg::HistoryRes { items } => {
                if items.len() > HISTORY_REQ_LIMIT {
                    return Err("历史回复过长".into());
                }
                for it in items {
                    validate_chat(it)?;
                }
                Ok(())
            }
            LobbyMsg::Bye { node_id } => {
                if node_id.is_empty() || node_id.len() > 16 {
                    return Err("节点 ID 非法".into());
                }
                Ok(())
            }
            LobbyMsg::Ping { .. } | LobbyMsg::Pong { .. } => Ok(()),
        }
    }
}

// ---------------------------------------------------------------- 房间

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum RoomMsg {
    Join {
        proto: u16,
        nick: String,
        avatar: String,
        id_pub: String,
        fp4: String,
    },
    Joined {
        seat: u8,
        ruleset: Ruleset,
        host_nick: String,
        host_avatar: String,
        host_fp4: String,
        host_id_pub: String,
        safety: String,
    },
    Rejected {
        reason: String,
    },
    DeploySubmit {
        planes: Vec<Placement>,
    },
    DeployAck,
    DeployError {
        reason: String,
    },
    /// 主机把最新视野同步给加入者（加入成功、部署变化等）。
    Sync {
        view: SeatView,
    },
    /// 主机掷骰定先手：`a/b` 为双方点数，`first` 已归一化到接收方视角（0 = 接收方先手）；`view` 为加入者视角。
    Dice {
        a: u8,
        b: u8,
        first: u8,
        view: SeatView,
    },
    /// 主机告知加入者：双方已就绪、同步准备倒计时开始（`ms` 为倒计时毫秒数）。
    /// 收到后两台设备同时播「准备 → 倒计时 → 先手」；随后主机再发 `Dice`。
    Ready {
        ms: u32,
    },
    /// 主机告知加入者：主机这一端已经封存就绪（`by_host = true`），让加入者在布阵界面就能看到
    /// 「对手已准备」，不必等自己封存后才知道。`view` 为加入者视角的最新视野。
    HostReady {
        view: SeatView,
    },
    /// 任一方点了「掷骰子」：加入者发给主机，主机再广播给加入者（`mine = true` 表示接收方已掷）。
    /// 双方都掷完，主机才揭晓 `Dice`。
    RollDice {
        /// true = 接收方（加入者）已掷；false = 房主已掷。
        mine: bool,
    },
    /// 主机揭晓前的状态同步：谁已经掷了骰子（`host_rolled` / `guest_rolled` 为房主视角）。
    DiceWait {
        host_rolled: bool,
        guest_rolled: bool,
    },
    Fire {
        cell: Pos,
        ammo: String,
    },
    /// 主机广播给加入者：`report` 与 `view` 都已归一化为加入者视角（0 = 自己，1 = 对手）。
    Shot {
        report: ShotReport,
        view: SeatView,
        ammo: String,
    },
    FireErr {
        reason: String,
    },
    Bye {
        reason: String,
    },
    Ping {
        ts: u64,
    },
    Pong {
        ts: u64,
    },
}

/// 某一座位应看到的全部信息（0 = 本机，1 = 对手）。主机发给加入者前由 `seat_view(.., 1)` 生成。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeatView {
    pub rules: Ruleset,
    pub phase: gws_core::Phase,
    /// 0 = 当前视角一方行动，1 = 对手行动。
    pub turn: u8,
    pub first: Option<u8>,
    pub winner: Option<u8>,
    pub me: u8,
    pub sealed: bool,
    pub enemy_sealed: bool,
    pub my_planes: Vec<ObservedPlane>,
    pub my_marks: Vec<Mark>,
    pub my_resolved: Vec<bool>,
    pub my_score: u16,
    pub enemy_marks: Vec<Mark>,
    pub enemy_resolved: Vec<bool>,
    pub enemy_revealed: Vec<Placement>,
    pub enemy_score: u16,
    pub cannon_cost: u16,
    pub score_cap: u16,
    pub actions: u32,
}

/// 把真实座位号归一化成“本机 = 0 / 对手 = 1”。
pub fn norm_side(x: u8, me: u8) -> u8 {
    if x == me { 0 } else { 1 }
}

/// 由主机上的权威对局生成本座位视野。只含该座位公开/私有应得的信息。
pub fn seat_view(game: &Game, side: u8) -> Result<SeatView, String> {
    let obs = game.observation(side).map_err(|e| e.to_string())?;
    let st = game.side(side).map_err(|e| e.to_string())?;
    let enemy_sealed = game
        .side(gws_core::other(side))
        .map(|s| s.sealed)
        .unwrap_or(false);
    Ok(SeatView {
        rules: obs.rules,
        phase: obs.phase,
        turn: norm_side(obs.turn, side),
        first: game.first_player().map(|x| norm_side(x, side)),
        winner: obs.winner.map(|x| norm_side(x, side)),
        me: 0,
        sealed: st.sealed,
        enemy_sealed,
        my_planes: obs.my_planes,
        my_marks: st.marks.clone(),
        my_resolved: st.resolved.clone(),
        my_score: obs.my_score,
        enemy_marks: obs.enemy_marks,
        enemy_resolved: obs.enemy_resolved,
        enemy_revealed: obs.enemy_revealed,
        enemy_score: obs.enemy_score,
        cannon_cost: obs.cannon_cost,
        score_cap: obs.score_cap,
        actions: game.actions(),
    })
}

/// 把一次开炮的公开报告归一化为“本机 = 0 / 对手 = 1”的视角。
pub fn norm_report(report: &ShotReport, me: u8) -> ShotReport {
    let mut r = report.clone();
    r.attacker = norm_side(r.attacker, me);
    r.winner = r.winner.map(|x| norm_side(x, me));
    r.next_turn = r.next_turn.map(|x| norm_side(x, me));
    r
}

impl RoomMsg {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            RoomMsg::Join {
                proto,
                nick,
                avatar,
                id_pub,
                fp4,
            } => {
                if *proto != PROTO {
                    return Err(format!("版本不一致（对方协议 {proto}，本机 {PROTO}）"));
                }
                if !valid_nick(nick) {
                    return Err("昵称非法".into());
                }
                if !valid_avatar(avatar) {
                    return Err("头像非法".into());
                }
                if !valid_pub_hex(id_pub) || fp4_of(id_pub) != *fp4 {
                    return Err("身份指纹校验失败".into());
                }
                Ok(())
            }
            RoomMsg::DeploySubmit { planes } => {
                if planes.len() != gws_core::PLANES_PER_SIDE {
                    return Err("必须提交恰好 3 架飞机".into());
                }
                Ok(())
            }
            RoomMsg::Fire { cell, ammo } => {
                if !cell.in_bounds() {
                    return Err("坐标越界".into());
                }
                if !matches!(
                    ammo.as_str(),
                    "paper" | "pencil" | "poop" | "coffee" | "slipper" | "fish" | "cannon"
                ) {
                    return Err("未知弹药".into());
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gws_core::{Dir, Placement};

    #[test]
    fn chat_text_is_cleaned_and_bounded() {
        assert_eq!(clean_single_line("  摸鱼\n\r\t去  ", 200).unwrap(), "摸鱼去");
        assert!(clean_single_line("   ", 200).is_err());
        assert!(clean_single_line(&"字".repeat(201), 200).is_err());
        assert_eq!(clean_single_line(&"字".repeat(200), 200).unwrap().chars().count(), 200);
    }

    #[test]
    fn lobby_chat_validation_rejects_unknown_emote_and_burn_secs() {
        let good = ChatItem {
            id: "m1".into(),
            from: "aaaa1111bbbb".into(),
            nick: "摸鱼专员".into(),
            avatar: "mug".into(),
            ts: 1,
            kind: "emote".into(),
            text: "[咖啡]".into(),
        };
        assert!(LobbyMsg::Chat(good.clone()).validate().is_ok());
        let bad_emote = ChatItem {
            text: "[请客]".into(),
            ..good.clone()
        };
        assert!(LobbyMsg::Chat(bad_emote).validate().is_err());
        let bad_avatar = ChatItem {
            avatar: "skull".into(),
            ..good.clone()
        };
        assert!(LobbyMsg::Chat(bad_avatar).validate().is_err());

        let burn = |secs: u8, ttl: u32| LobbyMsg::Burn {
            id: "b1".into(),
            from: "aaaa1111bbbb".into(),
            nick: "摸鱼专员".into(),
            avatar: "mug".into(),
            ts: 1,
            kind: "text".into(),
            text: "悄悄话".into(),
            burn_secs: secs,
            ttl_unread: ttl,
        };
        assert!(burn(5, 86400).validate().is_ok());
        assert!(burn(3, 60).validate().is_ok());
        assert!(burn(4, 86400).validate().is_err());
        assert!(burn(5, 120).validate().is_err());
    }

    #[test]
    fn hello_requires_matching_fp4() {
        let id = crate::id::Identity::generate();
        let ok = LobbyMsg::Hello {
            node_id: id.node_id(),
            nick: "老王".into(),
            avatar: "cat".into(),
            id_pub: id.public_hex(),
            fp4: id.fp4(),
            listen_port: 17900,
            proto: PROTO,
        };
        assert!(ok.validate().is_ok());
        let forged = LobbyMsg::Hello {
            node_id: id.node_id(),
            nick: "老王".into(),
            avatar: "cat".into(),
            id_pub: id.public_hex(),
            fp4: "0000".into(),
            listen_port: 17900,
            proto: PROTO,
        };
        assert!(forged.validate().is_err());
    }

    fn layout_a() -> [Placement; 3] {
        [
            Placement::new(Dir::Up, Pos::new(0, 2)),
            Placement::new(Dir::Up, Pos::new(0, 7)),
            Placement::new(Dir::Up, Pos::new(5, 2)),
        ]
    }

    fn layout_b() -> [Placement; 3] {
        [
            Placement::new(Dir::Down, Pos::new(9, 7)),
            Placement::new(Dir::Down, Pos::new(9, 2)),
            Placement::new(Dir::Down, Pos::new(4, 7)),
        ]
    }

    fn sealed_game(rules: Ruleset) -> Game {
        let mut g = Game::new(rules);
        for pl in layout_a() {
            g.place(0, pl).unwrap();
        }
        for pl in layout_b() {
            g.place(1, pl).unwrap();
        }
        g.seal(0).unwrap();
        g.seal(1).unwrap();
        g.begin_roll().unwrap();
        g
    }

    #[test]
    fn seat_view_only_exposes_own_planes_and_normalizes_turn() {
        let mut g = sealed_game(Ruleset::Structural);
        assert_eq!(g.apply_dice(2, 5).unwrap(), Some(1));

        let v1 = seat_view(&g, 1).unwrap();
        assert_eq!(v1.me, 0);
        assert_eq!(v1.turn, 0, "先手是 1 号座位，对 1 号座位而言是自己行动");
        assert_eq!(v1.first, Some(0));
        assert!(v1.sealed && v1.enemy_sealed);
        assert_eq!(v1.my_planes.len(), 3);
        assert_eq!(v1.my_planes[0].placement, layout_b()[0]);
        assert!(v1.enemy_revealed.is_empty());
        assert!(v1.enemy_marks.iter().all(|m| *m == Mark::Unknown));
        // 序列化后的 JSON 里不能出现对手布局
        let json = serde_json::to_string(&v1).unwrap();
        assert!(!json.contains("enemy_planes"));
        assert!(v1.my_marks.len() == 100 && v1.enemy_marks.len() == 100);

        let v0 = seat_view(&g, 0).unwrap();
        assert_eq!(v0.turn, 1, "对 0 号座位而言轮到对手");
        assert_eq!(v0.first, Some(1));
        assert_eq!(v0.my_planes[0].placement, layout_a()[0]);
        assert_eq!(v0.my_planes[2].placement, layout_a()[2]);
    }

    #[test]
    fn norm_report_flips_attacker_winner_and_next_turn() {
        let mut g = sealed_game(Ruleset::Classic);
        assert_eq!(g.apply_dice(6, 2).unwrap(), Some(0));
        let rep = g.fire(0, Pos::new(4, 4), gws_core::Weapon::Ammo).unwrap();
        assert_eq!(rep.attacker, 0);
        let n1 = norm_report(&rep, 1);
        assert_eq!(n1.attacker, 1);
        assert_eq!(n1.next_turn, Some(0));
        let n0 = norm_report(&rep, 0);
        assert_eq!(n0.attacker, 0);
        assert_eq!(n0.next_turn, Some(1));
    }
}
