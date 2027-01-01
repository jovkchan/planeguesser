//! # gws-mesh
//!
//! 《工位空袭》M3 的联机内核，不依赖 Tauri 与前端，可在无窗口环境下测试：
//!
//! - [`id`]：安装级 Ed25519 身份（落盘到本机配置目录）、`fp4` 指纹、安全码；
//! - [`secure`]：`Noise_XX_25519_ChaChaPoly_BLAKE2s` 握手 / 传输（`snow`）与 6 位房号
//!   `SPAKE2` 口令绑定（`spake2`），以及 WebSocket 帧收发；
//! - [`proto`]：大厅消息与房间消息（均在加密通道内，明文不出本机）；
//! - [`lobby`]：无服务器“茶水间”大厅 —— 点对点全网状连接、`hello / peers / chat /
//!   burn / burn_viewed / history_req / history_res / bye`，阅后即焚原文只以密文暂存；
//! - [`room`]：6 位房号房间 —— 主机持权威 `gws-core::Game`，客户端只拿自己的公开视野
//!   [`room::SeatView`]，房号错直接握手失败。

pub mod id;
pub mod lobby;
pub mod proto;
pub mod room;
pub mod secure;

pub use id::{Identity, SafetyCode, fp4_of, safety_code};
pub use room::{JoinedInfo, Room, RoomClient, RoomConfig, RoomEvent, RoomPeer, RoomState, JoinConfig};
pub use proto::{
    BURN_SECS, ChatItem, EMOTES, HISTORY_CAP, LobbyMsg, PeerRef, RoomMsg, SeatView, TTL_UNREAD,
};
