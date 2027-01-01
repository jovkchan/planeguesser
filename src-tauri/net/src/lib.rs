//! `gws-net` - LAN discovery for 工位空袭.
//!
//! Same-subnet finding uses event-driven UDP announcements on 239.255.42.99:47800
//! (TTL 4) plus directed broadcasts. Colleagues on other subnets of the office
//! Wi-Fi are reached by active probing: recently seen peers are re-probed over
//! unicast, and the user may optionally configure subnet ranges to scan (off by
//! default). No server, no nickname or chat content on the wire.

pub mod cache;
pub mod engine;
pub mod iface;
pub mod limit;
pub mod scan;
pub mod wire;

pub use cache::{MAX_RECENT_PEERS, PeerRecord, RecentPeers};
pub use engine::{
    Command, Discovery, EngineConfig, Event, PROBE_BACKOFF_SECS, REPLY_DELAY_MAX_MS,
    SCAN_CONCURRENCY, SCAN_MIN_INTERVAL, SCAN_WINDOW, Warning, parse_ranges,
};
pub use iface::{
    IfaceInfo, auto_scan_ranges, auto_scan_ranges_now, eligible_interfaces, prefix_from_netmask,
    subnet_range,
};
pub use scan::{
    MAX_SCAN_ADDRS, RangeSpec, ScanError, expand, mask_for, parse_scan_list, parse_spec, spec_len,
};
pub use wire::{
    Advert, Bye, MAGIC, MAX_PACKET, MAX_PROBE, MULTICAST_GROUP, MULTICAST_TTL, PROTO, Packet,
    Probe, RoomAdvert, RulesetName, UDP_PORT, Want, WireError, parse as parse_packet,
};
