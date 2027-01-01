//! 茶水间大厅集成测试：真实 TCP + WebSocket + Noise 握手，多实例本机互连。

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gws_mesh::lobby::{LOBBY_PORT_RANGE, Lobby, LobbyConfig, LobbyEvent, LobbyState, Tl};
use gws_mesh::{Identity, LobbyMsg};

fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut f: F) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// 生成两个身份，保证 `a.node_id() < b.node_id()`（确定性拨号规则由小者拨大者）。
fn ordered_pair() -> (Arc<Identity>, Arc<Identity>) {
    loop {
        let a = Arc::new(Identity::generate());
        let b = Arc::new(Identity::generate());
        if a.node_id() < b.node_id() {
            return (a, b);
        }
    }
}

fn lobby(id: &Arc<Identity>, nick: &str, avatar: &str) -> Lobby {
    Lobby::start(LobbyConfig {
        node_id: id.node_id(),
        nick: nick.into(),
        avatar: avatar.into(),
        identity: Arc::clone(id),
        port: 0,
    })
    .expect("lobby start")
}

fn addr(l: &Lobby) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], l.port()))
}

fn chats(s: &LobbyState) -> Vec<gws_mesh::ChatItem> {
    s.timeline
        .iter()
        .filter_map(|t| match t {
            Tl::Chat { item } => Some(item.clone()),
            _ => None,
        })
        .collect()
}

fn stubs(s: &LobbyState) -> Vec<gws_mesh::lobby::BurnStub> {
    s.timeline
        .iter()
        .filter_map(|t| match t {
            Tl::Burn { stub } => Some(stub.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn two_lobbies_dial_encrypt_and_chat() {
    let (a_id, b_id) = ordered_pair();
    let a = lobby(&a_id, "老王", "mug");
    let b = lobby(&b_id, "小李", "cat");

    // 只有 nodeId 小的一方才真正拨号
    b.dial(a.node_id(), addr(&a));
    assert!(!wait_until(Duration::from_millis(300), || b.is_online(a.node_id())));
    a.dial(b.node_id(), addr(&b));
    assert!(wait_until(Duration::from_secs(5), || {
        a.is_online(b.node_id()) && b.is_online(a.node_id())
    }));

    // 双方看到的名单与安全码一致
    let sa = a.snapshot();
    let sb = b.snapshot();
    assert_eq!(sa.roster.len(), 1);
    assert_eq!(sb.roster.len(), 1);
    let pa = &sa.roster[0];
    let pb = &sb.roster[0];
    assert_eq!(pa.node_id, b_id.node_id());
    assert_eq!(pb.node_id, a_id.node_id());
    assert_eq!(pa.nick, "小李");
    assert_eq!(pb.nick, "老王");
    assert_eq!(pa.avatar, "cat");
    assert_eq!(pa.fp4, b_id.fp4());
    assert_eq!(pa.safety, pb.safety);
    assert!(pa.safety.contains(' '));
    assert_eq!(sa.my_port, a.port());

    // 普通文本
    let item = a.send_chat("text", "下午三点摸鱼").unwrap();
    assert_eq!(item.from, a_id.node_id());
    assert!(wait_until(Duration::from_secs(3), || {
        b.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == item.id))
    }));
    let sb = b.snapshot();
    let got = chats(&sb);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].text, "下午三点摸鱼");
    assert_eq!(got[0].nick, "老王");
    // 发送方自己也在时间线里（不重复广播给自己）
    assert_eq!(chats(&a.snapshot()).len(), 1);

    // 快捷表情
    let emo = b.send_chat("emote", "[咖啡]").unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        a.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == emo.id))
    }));
    assert!(b.send_chat("emote", "[请客]").is_err());
    assert!(b.send_chat("text", "").is_err());
    assert!(b.send_chat("text", &"字".repeat(201)).is_err());

    // 房间卡片
    let card = b.send_chat("room", "482917:17890:1:2:structural").unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        a.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == card.id && item.kind == "room"))
    }));

    a.shutdown();
    b.shutdown();
}

#[test]
fn three_lobbies_form_full_mesh_and_backfill_history() {
    // 三个身份按 nodeId 严格排序：a < b < c
    let (a_id, b_id, c_id) = loop {
        let (a, b) = ordered_pair();
        let c = Arc::new(Identity::generate());
        if b.node_id() < c.node_id() {
            break (a, b, c);
        }
    };
    let a = lobby(&a_id, "甲", "mug");
    let b = lobby(&b_id, "乙", "calc");
    let c = lobby(&c_id, "丙", "plant");

    // a 拨 b、c；b 拨 c（确定性规则：小者拨大者）
    a.dial(b.node_id(), addr(&b));
    b.dial(c.node_id(), addr(&c));
    assert!(wait_until(Duration::from_secs(6), || {
        a.is_online(b.node_id())
            && b.is_online(a.node_id())
            && b.is_online(c.node_id())
            && c.is_online(b.node_id())
    }));

    // a 通过节点表扩散得知 c 的地址（由上层按 known_addrs 重拨）
    let learned_c = wait_until(Duration::from_secs(5), || {
        if a.is_online(&c_id.node_id()) {
            return true;
        }
        for (id, addr) in a.known_addrs() {
            a.dial(&id, addr);
        }
        a.is_online(&c_id.node_id())
    });
    assert!(learned_c, "a 应通过节点表得知 c 并完成互连");
    assert!(wait_until(Duration::from_secs(5), || {
        a.is_online(&c_id.node_id()) && c.is_online(&a_id.node_id())
    }));
    for l in [&a, &b, &c] {
        let s = l.snapshot();
        assert_eq!(s.roster.len(), 2, "全网状：每个大厅都能看到另外两人");
    }
    let sb = b.snapshot();
    let pa = sb.roster.iter().find(|p| p.node_id == a_id.node_id()).unwrap();
    let pc = sb.roster.iter().find(|p| p.node_id == c_id.node_id()).unwrap();
    assert_eq!(pa.nick, "甲");
    assert_eq!(pc.nick, "丙");

    // a 发 3 条消息；c 应都能收到
    let m1 = a.send_chat("text", "第一条").unwrap();
    let m2 = a.send_chat("text", "第二条").unwrap();
    let m3 = a.send_chat("text", "第三条").unwrap();
    for m in [&m1, &m2, &m3] {
        let id = m.id.clone();
        assert!(wait_until(Duration::from_secs(3), || {
            c.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == id))
        }));
    }

    // 新来的 d（nodeId 最大）只连 c：c 回填历史，d 通过节点表认识 a、b 并直接互连
    let d_id = loop {
        let d = Arc::new(Identity::generate());
        if d.node_id() > c_id.node_id() {
            break d;
        }
    };
    let d = lobby(&d_id, "丁", "monitor");
    // d 的 nodeId 最大，不会主动拨号；由 c 作为发现层学到的“较小的节点”拨 d
    c.dial(d.node_id(), addr(&d));
    assert!(wait_until(Duration::from_secs(5), || {
        c.is_online(d.node_id()) && d.is_online(c.node_id())
    }));
    // d 从 c 收到历史回填
    assert!(wait_until(Duration::from_secs(3), || {
        chats(&d.snapshot()).len() >= 3
    }));
    // d 收到节点表后，拨比自己大的？没有；a、b 更小，所以应由 a、b 拨 d —— 但 a、b 尚未认识 d。
    // 通过 c 的节点表广播，a/b 得知 d 的地址后（更小者）拨号。
    assert!(wait_until(Duration::from_secs(6), || {
        for (id, addr) in a.known_addrs() {
            a.dial(&id, addr);
        }
        for (id, addr) in b.known_addrs() {
            b.dial(&id, addr);
        }
        a.is_online(d.node_id()) && b.is_online(d.node_id())
    }));
    assert!(wait_until(Duration::from_secs(4), || {
        let s = d.snapshot();
        s.roster.len() == 3
    }));
    // d 补收到此前未去重的消息（历史 + 在线转发去重后不重复）
    let sd = d.snapshot();
    let texts: Vec<String> = chats(&sd).into_iter().map(|c| c.text).collect();
    assert_eq!(texts.iter().filter(|t| t.as_str() == "第一条").count(), 1);
    assert_eq!(texts.iter().filter(|t| t.as_str() == "第三条").count(), 1);

    for l in [&a, &b, &c, &d] {
        l.shutdown();
    }
}

#[test]
fn burn_message_is_ephemeral_and_never_kept_in_plaintext() {
    let (a_id, b_id) = ordered_pair();
    let a = lobby(&a_id, "老王", "mug");
    let b = lobby(&b_id, "小李", "cat");
    a.dial(b.node_id(), addr(&b));
    assert!(wait_until(Duration::from_secs(5), || {
        a.is_online(b.node_id()) && b.is_online(a.node_id())
    }));

    // ttl 非法 / 秒数非法 / 类型非法 都拒绝
    assert!(a.send_burn("text", "悄悄话", 4, 60).is_err());
    assert!(a.send_burn("text", "悄悄话", 5, 120).is_err());
    assert!(a.send_burn("room", "x", 5, 60).is_err());

    let id = a.send_burn("text", "五秒后销毁的秘密", 5, 60).unwrap();

    // 双方都只看到“锁定”占位；任何快照序列化里都不含明文
    assert!(wait_until(Duration::from_secs(3), || {
        stubs(&b.snapshot()).iter().any(|s| s.id == id)
    }));
    let sa = a.snapshot();
    let sb = b.snapshot();
    let stub_a = stubs(&sa).iter().find(|s| s.id == id).unwrap().clone();
    let stub_b = stubs(&sb).iter().find(|s| s.id == id).unwrap().clone();
    assert!(stub_a.mine && stub_a.state == "pending");
    assert!(!stub_b.mine && stub_b.state == "locked");
    assert_eq!(stub_b.nick, "老王");
    assert!(stub_b.kind == "text" && stub_b.burn_secs == 5 && stub_b.ttl_unread == 60);
    let json_b = serde_json::to_string(&sb).unwrap();
    assert!(!json_b.contains("五秒后销毁的秘密"), "阅后即焚原文不得出现在接收方快照里");
    // 普通聊天历史里也没有它
    assert!(chats(&sb).is_empty());

    // 发送方不能打开自己的阅后即焚
    assert!(a.open_burn(&id).is_err());

    // b 点开：拿到原文并立刻回执；再开一次 / 状态为 revealed
    let text = b.open_burn(&id).unwrap();
    assert_eq!(text, "五秒后销毁的秘密");
    let sb2 = b.snapshot();
    let stub_b2 = stubs(&sb2).into_iter().find(|s| s.id == id).unwrap();
    assert_eq!(stub_b2.state, "revealed");
    assert!(b.open_burn(&id).is_err(), "首次点开后本机密文已销毁");
    // 接收方视野里也不再有明文
    let json_b2 = serde_json::to_string(&sb2).unwrap();
    assert!(!json_b2.contains("五秒后销毁的秘密"));

    // a 收到回执：状态变 viewed，并收到事件
    assert!(wait_until(Duration::from_secs(3), || {
        stubs(&a.snapshot()).iter().any(|s| s.id == id && s.state == "viewed")
    }));
    let ev = a.take_events();
    assert!(ev.iter().any(|e| matches!(e, LobbyEvent::BurnViewed { id: i, mine: true, .. } if i == &id)));

    // 倒计时结束：两边都置 burnt，再点开报错
    b.burn_done(&id).unwrap();
    a.burn_done(&id).unwrap();
    assert_eq!(
        stubs(&b.snapshot()).iter().find(|s| s.id == id).unwrap().state,
        "burnt"
    );
    assert_eq!(
        stubs(&a.snapshot()).iter().find(|s| s.id == id).unwrap().state,
        "burnt"
    );
    assert!(b.open_burn(&id).is_err());
    let ev = b.take_events();
    assert!(ev.iter().any(|e| matches!(e, LobbyEvent::BurnBurnt { id: i, .. } if i == &id)));

    // 普通消息发送仍正常
    let ok = a.send_chat("text", "还在").unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        b.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == ok.id))
    }));

    a.shutdown();
    b.shutdown();
}

#[test]
fn offline_peer_is_reported_and_can_reconnect_on_same_port() {
    // 先挑两个空闲端口，保证重连时端口不变
    let pick_port = |base: u16| -> u16 {
        for p in base..base + 200 {
            if let Ok(l) = TcpListener::bind(("0.0.0.0", p)) {
                drop(l);
                return p;
            }
        }
        panic!("找不到空闲端口");
    };
    let (a_id, b_id) = ordered_pair();
    let pa = pick_port(22000);
    let pb = pick_port(22300);
    let a = Lobby::start(LobbyConfig {
        node_id: a_id.node_id(),
        nick: "甲".into(),
        avatar: "mug".into(),
        identity: Arc::clone(&a_id),
        port: pa,
    })
    .unwrap();
    let b = Lobby::start(LobbyConfig {
        node_id: b_id.node_id(),
        nick: "乙".into(),
        avatar: "cat".into(),
        identity: Arc::clone(&b_id),
        port: pb,
    })
    .unwrap();
    assert_eq!(b.port(), pb);
    a.dial(b.node_id(), SocketAddr::from(([127, 0, 0, 1], pb)));
    assert!(wait_until(Duration::from_secs(5), || {
        a.is_online(b.node_id()) && b.is_online(a.node_id())
    }));

    // b 掉线：a 收到离线事件，并保留地址作为离线候选
    b.shutdown();
    drop(b);
    assert!(wait_until(Duration::from_secs(4), || !a.is_online(&b_id.node_id())));
    let ev = a.take_events();
    assert!(ev.iter().any(|e| matches!(e, LobbyEvent::PeerOffline { node_id, .. } if node_id.as_str() == b_id.node_id())));
    let known = a.known_addrs();
    assert!(known.iter().any(|(id, addr)| id.as_str() == b_id.node_id() && addr.port() == pb));

    // 同一身份、同一端口重新上线：上层按 known_addrs 重拨即可恢复
    let b2 = Lobby::start(LobbyConfig {
        node_id: b_id.node_id(),
        nick: "乙".into(),
        avatar: "cat".into(),
        identity: Arc::clone(&b_id),
        port: pb,
    })
    .unwrap();
    assert!(wait_until(Duration::from_secs(5), || {
        for (id, addr) in a.known_addrs() {
            a.dial(&id, addr);
        }
        a.is_online(b2.node_id()) && b2.is_online(a.node_id())
    }));
    let m = a.send_chat("text", "重连成功").unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        b2.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == m.id))
    }));
    a.shutdown();
    b2.shutdown();
}

#[test]
fn garbage_and_forged_hello_do_not_break_lobby() {
    let (a_id, b_id) = ordered_pair();
    let a = lobby(&a_id, "甲", "mug");
    let b = lobby(&b_id, "乙", "cat");

    // 1) 原始 TCP 垃圾数据：握手失败、连接关闭，但大厅仍能正常服务
    let mut junk = TcpStream::connect(addr(&a)).unwrap();
    use std::io::Write;
    let _ = junk.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n");
    let _ = junk.flush();
    drop(junk);

    // 2) 伪造 fp4 的 Hello 消息在协议层被拒绝
    let forged = LobbyMsg::Hello {
        node_id: b_id.node_id(),
        nick: "乙".into(),
        avatar: "cat".into(),
        id_pub: b_id.public_hex(),
        fp4: "0000".into(),
        listen_port: b.port(),
        proto: 1,
    };
    assert!(forged.validate().is_err());

    // 3) 正常连接不受影响
    a.dial(b.node_id(), addr(&b));
    assert!(wait_until(Duration::from_secs(5), || {
        a.is_online(b.node_id()) && b.is_online(a.node_id())
    }));
    let m = a.send_chat("text", "服务正常").unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        b.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == m.id))
    }));

    // 4) 端口范围常量与设计一致
    assert_eq!(*LOBBY_PORT_RANGE.start(), 17900);
    assert_eq!(*LOBBY_PORT_RANGE.end(), 17999);

    a.shutdown();
    b.shutdown();
}

#[test]
fn mention_notifies_only_the_mentioned_nick() {
    let (a_id, b_id) = ordered_pair();
    let a = lobby(&a_id, "老王", "mug");
    let b = lobby(&b_id, "小李", "cat");
    a.dial(b.node_id(), addr(&b));
    assert!(wait_until(Duration::from_secs(5), || {
        a.is_online(b.node_id()) && b.is_online(a.node_id())
    }));

    // 不构成 @ 的文本不提醒（前后不能紧贴文字/数字）
    a.send_chat("text", "小李 开会").unwrap();
    a.send_chat("text", "@小李2 开会").unwrap();
    let id = a.send_chat("text", "@小李 下午三点开会").unwrap().id;
    assert!(wait_until(Duration::from_secs(3), || {
        b.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == id))
    }));
    let bm = b.take_mentions();
    assert_eq!(bm.len(), 1, "只应提醒一次 @小李 的普通文本");
    assert_eq!(bm[0].id, id);
    assert_eq!(bm[0].nick, "老王");
    assert_eq!(bm[0].avatar, "mug");
    assert_eq!(bm[0].text, "@小李 下午三点开会");
    // 发送方不会提醒自己；自己 @ 自己也不提醒
    assert!(a.take_mentions().is_empty());
    let selfm = b.send_chat("text", "@小李 自言自语").unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        b.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == selfm.id))
    }));
    assert!(b.take_mentions().is_empty(), "自己 @ 自己不应触发提醒");

    // 事件流里也有 mention（给界面的轻量提示 / 高亮用），独立队列仍保留一条
    let _ = a.take_events();
    let _ = b.take_events();
    let em = b.send_chat("text", "@老王 收到").unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        a.snapshot().timeline.iter().any(|t| matches!(t, Tl::Chat { item } if item.id == em.id))
    }));
    let evs = a.take_events();
    assert!(
        evs.iter()
            .any(|e| matches!(e, LobbyEvent::Mention { id, nick, .. } if *id == em.id && nick == "小李")),
        "事件流应包含 Mention，实际: {evs:?}"
    );
    assert_eq!(a.take_mentions().len(), 1);

    a.shutdown();
    b.shutdown();
}
