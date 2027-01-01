//! End-to-end discovery tests on 127.0.0.1 with real UDP sockets.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use gws_net::{
    Advert, Bye, Command, Discovery, EngineConfig, Event, IfaceInfo, Packet, Probe, RangeSpec,
    RoomAdvert, RulesetName, ScanError, UDP_PORT, Want, Warning, parse_packet,
};

fn room(code: &str) -> RoomAdvert {
    RoomAdvert {
        code: code.into(),
        port: 17892,
        players: 1,
        capacity: 8,
        joinable: true,
        ruleset: RulesetName::Structural,
        host_ready: false,
        guest_ready: false,
    }
}

fn wait_until<F: Fn(&Event) -> bool>(d: &Discovery, ms: u64, pred: F) -> Option<Event> {
    let deadline = Instant::now() + Duration::from_millis(ms);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let ev = d.recv_timeout(left)?;
        if pred(&ev) {
            return Some(ev);
        }
    }
}

fn raw_socket() -> UdpSocket {
    let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(150)))
        .unwrap();
    s
}

fn recv_packet(sock: &UdpSocket, wait: Duration) -> Option<(Packet, SocketAddr)> {
    let deadline = Instant::now() + wait;
    let mut buf = [0u8; 1024];
    loop {
        if Instant::now() >= deadline {
            return None;
        }
        match sock.recv_from(&mut buf) {
            Ok((n, src)) => {
                if let Ok(p) = parse_packet(&buf[..n]) {
                    return Some((p, src));
                }
            }
            Err(_) => {
                // read timeout ticked; loop until overall deadline
            }
        }
    }
}

fn free_udp_port() -> u16 {
    let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    s.local_addr().unwrap().port()
}

fn node(node_id: &str, lobby_port: u16) -> EngineConfig {
    EngineConfig::loopback(node_id, lobby_port)
}

#[test]
fn probe_lobby_gets_reply_and_both_sides_learn_each_other() {
    let mut bc = node("bbbb2222", 17891);
    bc.fp4 = Some("7F3A".into());
    let b = Discovery::start(bc).unwrap();
    let a = Discovery::start(node("aaaa1111", 17890)).unwrap();

    a.send(Command::Probe {
        addr: b.local_addr(),
        want: Want::Lobby,
        code: None,
    });

    let ev = wait_until(
        &a,
        2000,
        |e| matches!(e, Event::Peer(p) if p.node_id == "bbbb2222"),
    )
    .expect("a should learn b");
    let Event::Peer(peer) = ev else {
        unreachable!()
    };
    assert_eq!(peer.addr, b.local_addr());
    assert_eq!(peer.fp4.as_deref(), Some("7F3A"));
    assert!(a.peers().iter().any(|p| p.node_id == "bbbb2222"));

    // b saw a's probe and recorded the sighting (no fingerprint in a probe).
    let seen = wait_until(
        &b,
        1000,
        |e| matches!(e, Event::Peer(p) if p.node_id == "aaaa1111"),
    )
    .expect("b should see a");
    let Event::Peer(sighter) = seen else {
        unreachable!()
    };
    assert_eq!(sighter.fp4, None);
    assert_eq!(sighter.addr, a.local_addr());
}

#[test]
fn announce_is_answered_by_unicast_reply() {
    let mut bc = node("bbbb2222", 17891);
    bc.fp4 = Some("7F3A".into());
    let b = Discovery::start(bc).unwrap();
    let raw = raw_socket();

    let announce = Advert {
        is_reply: false,
        node_id: "cccc3333".into(),
        proto: gws_net::PROTO,
        lobby_port: 17895,
        fp4: Some("00AA".into()),
        room: None,
    };
    raw.send_to(&announce.to_bytes().unwrap(), b.local_addr())
        .unwrap();

    let (pkt, src) = recv_packet(&raw, Duration::from_secs(2)).expect("reply expected");
    assert_eq!(src, b.local_addr());
    let Packet::Reply(ad) = pkt else {
        panic!("expected reply, got {pkt:?}")
    };
    assert_eq!(ad.node_id, "bbbb2222");
    assert_eq!(ad.lobby_port, 17891);
    assert_eq!(ad.fp4.as_deref(), Some("7F3A"));
    assert_eq!(ad.proto, gws_net::PROTO);

    // b also learned the announcer from its source address.
    let ev = wait_until(
        &b,
        1000,
        |e| matches!(e, Event::Peer(p) if p.node_id == "cccc3333"),
    )
    .expect("b should learn c");
    let Event::Peer(rec) = ev else { unreachable!() };
    assert_eq!(rec.addr, raw.local_addr().unwrap());
}

#[test]
fn connected_peer_is_not_answered_again() {
    let b = Discovery::start(node("bbbb2222", 17891)).unwrap();
    let raw = raw_socket();
    b.send(Command::SetConnected(raw.local_addr().unwrap(), true));

    let announce = Advert {
        is_reply: false,
        node_id: "cccc3333".into(),
        proto: gws_net::PROTO,
        lobby_port: 17895,
        fp4: None,
        room: None,
    };
    let bytes = announce.to_bytes().unwrap();
    raw.send_to(&bytes, b.local_addr()).unwrap();
    assert!(
        recv_packet(&raw, Duration::from_millis(450)).is_none(),
        "no reply while connected"
    );

    // After the WS is gone, the same announce is answered again.
    b.send(Command::SetConnected(raw.local_addr().unwrap(), false));
    raw.send_to(&bytes, b.local_addr()).unwrap();
    assert!(
        recv_packet(&raw, Duration::from_secs(2)).is_some(),
        "reply after disconnect"
    );
}

#[test]
fn stealth_node_stays_silent_and_probe_gets_no_peer() {
    let mut bc = node("bbbb2222", 17891);
    bc.stealth = true;
    bc.fp4 = Some("7F3A".into());
    let b = Discovery::start(bc).unwrap();
    let a = Discovery::start(node("aaaa1111", 17890)).unwrap();
    let raw = raw_socket();

    let probe = Probe {
        node_id: "aaaa1111".into(),
        want: Want::Lobby,
        code: None,
    };
    raw.send_to(&probe.to_bytes().unwrap(), b.local_addr())
        .unwrap();
    assert!(
        recv_packet(&raw, Duration::from_millis(500)).is_none(),
        "stealth node must not answer probes"
    );

    let announce = Advert {
        is_reply: false,
        node_id: "aaaa1111".into(),
        proto: gws_net::PROTO,
        lobby_port: 17890,
        fp4: None,
        room: None,
    };
    raw.send_to(&announce.to_bytes().unwrap(), b.local_addr())
        .unwrap();
    assert!(
        recv_packet(&raw, Duration::from_millis(400)).is_none(),
        "stealth node must not answer announces"
    );

    a.send(Command::Probe {
        addr: b.local_addr(),
        want: Want::Lobby,
        code: None,
    });
    assert!(
        wait_until(&a, 500, |e| matches!(e, Event::Peer(_))).is_none(),
        "stealth node must stay invisible"
    );
    assert!(a.peers().is_empty());
}

#[test]
fn room_probe_is_only_answered_by_the_matching_host() {
    let mut host_cfg = node("bbbb2222", 17891);
    host_cfg.room = Some(room("482917"));
    let host = Discovery::start(host_cfg).unwrap();

    let mut other_cfg = node("dddd4444", 17893);
    other_cfg.room = Some(room("999999"));
    let other = Discovery::start(other_cfg).unwrap();

    let raw = raw_socket();
    let ask = |addr: SocketAddr, code: &str| {
        let probe = Probe {
            node_id: "aaaa1111".into(),
            want: Want::Room,
            code: Some(code.into()),
        };
        raw.send_to(&probe.to_bytes().unwrap(), addr).unwrap();
    };

    // Matching code: answered, and the reply advertises the room.
    ask(host.local_addr(), "482917");
    let (pkt, _) =
        recv_packet(&raw, Duration::from_secs(2)).expect("host should answer its room code");
    let Packet::Reply(ad) = pkt else {
        panic!("expected reply")
    };
    assert_eq!(ad.room.expect("room in reply").code, "482917");

    // Wrong code on the host and on another host: silence (do not reveal existence).
    ask(host.local_addr(), "123456");
    ask(other.local_addr(), "482917");
    assert!(
        recv_packet(&raw, Duration::from_millis(500)).is_none(),
        "mismatched room code must be ignored"
    );

    // A full room is not joinable and stops advertising itself.
    host.send(Command::SetRoom(Some(RoomAdvert {
        joinable: false,
        ..room("482917")
    })));
    std::thread::sleep(Duration::from_millis(30));
    ask(host.local_addr(), "482917");
    assert!(
        recv_packet(&raw, Duration::from_millis(450)).is_none(),
        "full room must not be answered"
    );

    // Lobby probes still work.
    let lobby = Probe {
        node_id: "aaaa1111".into(),
        want: Want::Lobby,
        code: None,
    };
    raw.send_to(&lobby.to_bytes().unwrap(), host.local_addr())
        .unwrap();
    assert!(recv_packet(&raw, Duration::from_secs(2)).is_some());
}

#[test]
fn reply_gate_caps_replies_at_eight_per_source_per_ten_seconds() {
    let b = Discovery::start(node("bbbb2222", 17891)).unwrap();
    let raw = raw_socket();
    let probe = Probe {
        node_id: "aaaa1111".into(),
        want: Want::Lobby,
        code: None,
    }
    .to_bytes()
    .unwrap();

    for _ in 0..9 {
        raw.send_to(&probe, b.local_addr()).unwrap();
        // stay under the 20 probes/second ingress limit
        std::thread::sleep(Duration::from_millis(55));
    }

    let mut replies = 0usize;
    while recv_packet(&raw, Duration::from_millis(700)).is_some() {
        replies += 1;
    }
    assert_eq!(
        replies, 8,
        "9 probes from one source yield at most 8 replies"
    );
}

#[test]
fn bye_removes_the_peer_and_emits_event() {
    let b = Discovery::start(node("bbbb2222", 17891)).unwrap();
    let a = Discovery::start(node("aaaa1111", 17890)).unwrap();
    a.send(Command::Probe {
        addr: b.local_addr(),
        want: Want::Lobby,
        code: None,
    });
    assert!(
        wait_until(
            &a,
            2000,
            |e| matches!(e, Event::Peer(p) if p.node_id == "bbbb2222")
        )
        .is_some()
    );
    assert_eq!(a.peers().len(), 1);

    let raw = raw_socket();
    let bye = Bye {
        node_id: "bbbb2222".into(),
        proto: gws_net::PROTO,
        lobby_port: 17891,
    }
    .to_bytes()
    .unwrap();
    raw.send_to(&bye, a.local_addr()).unwrap();

    let ev = wait_until(
        &a,
        1000,
        |e| matches!(e, Event::Bye { node_id, .. } if node_id == "bbbb2222"),
    )
    .expect("bye event");
    let Event::Bye { addr, .. } = ev else {
        unreachable!()
    };
    assert_eq!(addr, raw.local_addr().unwrap());
    assert!(a.peers().is_empty(), "bye must remove the cached peer");
}

#[test]
fn scan_is_off_until_configured_then_finds_a_listener_and_is_throttled() {
    let port = free_udp_port();
    let mut bc = node("bbbb2222", 17891);
    bc.bind = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    bc.scan_port = port;
    let _listener = Discovery::start(bc).unwrap();

    let mut ac = node("aaaa1111", 17890);
    ac.lan = false;
    ac.scan_port = port;
    let a = Discovery::start(ac).unwrap();

    // Default: scan is not configured, asking for it warns instead of probing.
    a.send(Command::ScanNow);
    assert!(
        wait_until(&a, 500, |e| matches!(
            e,
            Event::Warning(Warning::ScanNotConfigured)
        ))
        .is_some()
    );

    // Oversized ranges are rejected with a warning.
    a.send(Command::SetScan(vec![RangeSpec::Cidr {
        base: Ipv4Addr::new(10, 0, 0, 0),
        prefix: 8,
    }]));
    assert!(
        wait_until(&a, 500, |e| matches!(
            e,
            Event::Warning(Warning::ScanRange(ScanError::RangeTooLarge { .. }))
        ))
        .is_some()
    );

    // Configure exactly one address: the listener answers within the window.
    a.send(Command::SetScan(vec![RangeSpec::Single(
        Ipv4Addr::LOCALHOST,
    )]));
    a.send(Command::ScanNow);
    let done = wait_until(&a, 2000, |e| matches!(e, Event::ScanFinished { .. }))
        .expect("scan should finish");
    let Event::ScanFinished {
        probed, replied, ..
    } = done
    else {
        unreachable!()
    };
    assert_eq!((probed, replied), (1, 1));
    assert!(a.peers().iter().any(|p| p.node_id == "bbbb2222"));

    // A second round inside 10 seconds is throttled.
    a.send(Command::ScanNow);
    assert!(
        wait_until(&a, 500, |e| matches!(
            e,
            Event::Warning(Warning::ScanThrottled { .. })
        ))
        .is_some()
    );
}

#[test]
fn cached_recent_peers_are_probed_on_start_without_announce() {
    let mut bc = node("bbbb2222", 17891);
    bc.fp4 = Some("7F3A".into());
    let b = Discovery::start(bc).unwrap();
    let mut ac = node("aaaa1111", 17890);
    ac.initial_peers = vec![gws_net::PeerRecord {
        addr: b.local_addr(),
        node_id: "bbbb2222".into(),
        fp4: Some("7F3A".into()),
        lobby_port: 17891,
        last_seen_secs: 1,
    }];
    let a = Discovery::start(ac).unwrap();

    // No Probe/Refresh command: starting with a cached colleague is enough.
    let ev = wait_until(
        &a,
        2500,
        |e| matches!(e, Event::Peer(p) if p.node_id == "bbbb2222"),
    )
    .expect("cached peer should be called back");
    let Event::Peer(rec) = ev else { unreachable!() };
    assert_eq!(rec.fp4.as_deref(), Some("7F3A"));
}

#[test]
fn cache_file_is_written_and_cleared() {
    let dir = std::env::temp_dir().join(format!("gws-net-it-{}", std::process::id()));
    let path = dir.join("peers.json");
    let _ = std::fs::remove_file(&path);

    let mut bc = node("bbbb2222", 17891);
    bc.cache_path = Some(path.clone());
    let b = Discovery::start(bc).unwrap();
    let a = Discovery::start(node("aaaa1111", 17890)).unwrap();

    a.send(Command::Probe {
        addr: b.local_addr(),
        want: Want::Lobby,
        code: None,
    });
    assert!(
        wait_until(
            &b,
            1500,
            |e| matches!(e, Event::Peer(p) if p.node_id == "aaaa1111")
        )
        .is_some()
    );
    // Give the worker a moment to persist, then check the file content.
    std::thread::sleep(Duration::from_millis(80));
    let text = std::fs::read_to_string(&path).expect("cache file should exist");
    assert!(text.contains("aaaa1111"));
    assert!(!text.contains("nick"));

    b.send(Command::ClearPeers);
    std::thread::sleep(Duration::from_millis(80));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("aaaa1111"));

    b.shutdown();
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir(&dir);
}

#[test]
fn default_port_constant_matches_design() {
    assert_eq!(UDP_PORT, 47800);
    assert_eq!(gws_net::MULTICAST_GROUP, Ipv4Addr::new(239, 255, 42, 99));
    assert_eq!(gws_net::MULTICAST_TTL, 4);
}

#[test]
fn own_node_id_packets_are_ignored() {
    let a = Discovery::start(node("aaaa1111", 17890)).unwrap();
    let raw = raw_socket();

    // Our own announce loops back on real LANs (multicast loopback): must not learn self.
    let own_announce = Advert {
        is_reply: false,
        node_id: "aaaa1111".into(),
        proto: gws_net::PROTO,
        lobby_port: 17890,
        fp4: None,
        room: None,
    }
    .to_bytes()
    .unwrap();
    raw.send_to(&own_announce, a.local_addr()).unwrap();
    let own_probe = Probe {
        node_id: "aaaa1111".into(),
        want: Want::Lobby,
        code: None,
    }
    .to_bytes()
    .unwrap();
    raw.send_to(&own_probe, a.local_addr()).unwrap();

    assert!(
        wait_until(&a, 350, |e| matches!(e, Event::Peer(_))).is_none(),
        "node must not learn itself as a colleague"
    );
    assert!(a.peers().is_empty());

    // Someone else's probe is still answered and learned.
    let probe = Probe {
        node_id: "cccc3333".into(),
        want: Want::Lobby,
        code: None,
    }
    .to_bytes()
    .unwrap();
    raw.send_to(&probe, a.local_addr()).unwrap();
    let (pkt, _) = recv_packet(&raw, Duration::from_millis(900)).expect("reply expected");
    assert!(matches!(pkt, Packet::Reply(ref r) if r.node_id == "aaaa1111"));
    assert!(
        wait_until(
            &a,
            900,
            |e| matches!(e, Event::Peer(p) if p.node_id == "cccc3333")
        )
        .is_some()
    );
}

#[test]
fn scan_now_derives_targets_from_the_local_interface_not_a_hardcoded_range() {
    // Listener B on 127.0.0.1:<ephemeral>.
    let b = Discovery::start(node("bbbb2222", 17891)).unwrap();
    let port = b.local_addr().port();

    // A pretends its only interface is 127.0.0.3/30, so the derived subnet is
    // 127.0.0.0/30 (hosts .1 and .2). A scan of any hardcoded 10.x / 192.168.x
    // range would never reach B; the derived range does.
    let mut ac = node("aaaa1111", 17890);
    ac.ifaces_override = Some(vec![IfaceInfo {
        name: "fake0".into(),
        ip: Ipv4Addr::new(127, 0, 0, 3),
        broadcast: None,
        netmask: Ipv4Addr::new(255, 255, 255, 252),
    }]);
    ac.scan_port = port;
    let a = Discovery::start(ac).unwrap();

    // No SetScan call: ScanNow alone must derive the range from the interface.
    a.send(Command::ScanNow);
    let started = wait_until(&a, 1000, |e| matches!(e, Event::ScanStarted { .. }))
        .expect("auto scan should start");
    let Event::ScanStarted { addresses } = started else {
        unreachable!()
    };
    assert_eq!(addresses, 2);

    let done = wait_until(&a, 2500, |e| matches!(e, Event::ScanFinished { .. }))
        .expect("auto scan should finish");
    let Event::ScanFinished {
        probed, replied, ..
    } = done
    else {
        unreachable!()
    };
    assert_eq!((probed, replied), (2, 1));
    assert!(a.peers().iter().any(|p| p.node_id == "bbbb2222"));
}

#[test]
fn cached_peer_reannounce_notifies_until_connected() {
    // 复现：上次运行留下的最近节点缓存与新公告完全一致（changed=false）。
    // 未连上的同事必须继续通知上层拨号，否则重启软件后老同事之间永远不会重连。
    let raw = raw_socket();
    let peer_addr = raw.local_addr().unwrap();
    let mut cfg = node("aaaa1111", 17890);
    cfg.initial_peers = vec![gws_net::PeerRecord {
        addr: peer_addr,
        node_id: "bbbb2222".into(),
        fp4: Some("7F3A".into()),
        lobby_port: 17891,
        last_seen_secs: 0,
    }];
    let a = Discovery::start(cfg).unwrap();
    assert!(a.peers().iter().any(|p| p.node_id == "bbbb2222"));

    let announce = Advert {
        is_reply: false,
        node_id: "bbbb2222".into(),
        proto: gws_net::PROTO,
        lobby_port: 17891,
        fp4: Some("7F3A".into()),
        room: None,
    }
    .to_bytes()
    .unwrap();

    // 第一次：缓存命中且内容未变，但未连接 → 仍应通知
    raw.send_to(&announce, a.local_addr()).unwrap();
    let ev = wait_until(&a, 1000, |e| matches!(e, Event::Peer(p) if p.node_id == "bbbb2222"))
        .expect("cached but unconnected peer should still notify on announce");
    let Event::Peer(rec) = ev else { unreachable!() };
    assert_eq!(rec.addr, peer_addr);
    assert_eq!(rec.fp4.as_deref(), Some("7F3A"));

    // 上层告知已连上：同样的公告不再重复通知
    a.send(Command::SetConnected(peer_addr, true));
    std::thread::sleep(Duration::from_millis(80));
    while a.recv_timeout(Duration::from_millis(10)).is_some() {}
    raw.send_to(&announce, a.local_addr()).unwrap();
    assert!(
        wait_until(&a, 400, |e| matches!(e, Event::Peer(_))).is_none(),
        "connected peer re-announce should not notify again"
    );

    // 连接断开后再次公告 → 重新通知（支持对方重启）
    a.send(Command::SetConnected(peer_addr, false));
    std::thread::sleep(Duration::from_millis(80));
    while a.recv_timeout(Duration::from_millis(10)).is_some() {}
    raw.send_to(&announce, a.local_addr()).unwrap();
    assert!(
        wait_until(&a, 1000, |e| matches!(e, Event::Peer(p) if p.node_id == "bbbb2222")).is_some(),
        "disconnected cached peer should notify again on announce"
    );
}
