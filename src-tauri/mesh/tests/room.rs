//! 联机房间集成测试：真实 TCP + SPAKE2 + Noise 握手、部署校验、自动掷骰、双向开炮、离开/重连。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gws_core::{
    Dir, Mark, Placement, Pos, Ruleset, Weapon, other, shape,
};
use gws_mesh::room::{JoinConfig, Room, RoomClient, RoomConfig, RoomEvent};
use gws_mesh::{Identity, safety_code};

fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut f: F) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    false
}

fn drain_until<F: FnMut(&[RoomEvent]) -> bool>(
    take: &dyn Fn() -> Vec<RoomEvent>,
    mut pred: F,
    timeout: Duration,
) -> Vec<RoomEvent> {
    let start = Instant::now();
    let mut acc: Vec<RoomEvent> = Vec::new();
    loop {
        acc.extend(take());
        if pred(&acc) || start.elapsed() >= timeout {
            return acc;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}


/// 等待骰子摆上桌（倒计时归零的 `Dice { first: 2 }` / `DiceWait`），然后双方各点一次掷骰，
/// 返回 (host 视角 Dice, client 视角 Dice)。
fn arm_and_roll_dice(
    room: &Room,
    client: &RoomClient,
    host_acc: &mut Vec<RoomEvent>,
    client_acc: &mut Vec<RoomEvent>,
) -> ((u8, u8, u8), (u8, u8, u8)) {
    // 1) 等倒计时归零、骰子摆上桌
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(9) {
        host_acc.extend(room.take_events());
        client_acc.extend(client.take_events());
        let armed = client_acc
            .iter()
            .any(|x| matches!(x, RoomEvent::Dice { first: 2, .. }))
            || host_acc.iter().any(|x| matches!(x, RoomEvent::Dice { first: 2, .. }));
        if armed {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    // 2) 双方各掷一次
    room.host_roll().expect("host roll");
    client.roll_dice().expect("client roll");
    // 3) 等揭晓的最终 Dice（a/b 在 1..=6，first 0/1）
    let start = Instant::now();
    let mut host_dice = None;
    let mut client_dice = None;
    while start.elapsed() < Duration::from_secs(3) && (host_dice.is_none() || client_dice.is_none()) {
        host_acc.extend(room.take_events());
        client_acc.extend(client.take_events());
        if host_dice.is_none() {
            host_dice = host_acc.iter().rev().find_map(|x| match x {
                RoomEvent::Dice { a, b, first } if *first < 2 => Some((*a, *b, *first)),
                _ => None,
            });
        }
        if client_dice.is_none() {
            client_dice = client_acc.iter().rev().find_map(|x| match x {
                RoomEvent::Dice { a, b, first } if *first < 2 => Some((*a, *b, *first)),
                _ => None,
            });
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    (host_dice.expect("host 最终掷骰"), client_dice.expect("client 最终掷骰"))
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

/// 按“每架飞机机头优先”的顺序展开 30 个格（机头命中即击毁，几发就能结束一局）。
fn cells_nose_first(layout: &[Placement; 3]) -> Vec<Pos> {
    let mut out = Vec::new();
    for pl in layout {
        let sh = shape(pl.dir);
        let (r0, c0) = (pl.nose.r as i32 - sh.nose.0 as i32, pl.nose.c as i32 - sh.nose.1 as i32);
        // 下标 0 是机头
        for (dr, dc) in sh.offsets {
            out.push(Pos::new((r0 + dr as i32) as u8, (c0 + dc as i32) as u8));
        }
    }
    out
}

fn host_room(id: &Arc<Identity>, nick: &str, avatar: &str, rules: Ruleset, code: &str) -> Room {
    Room::host(RoomConfig {
        nick: nick.into(),
        avatar: avatar.into(),
        identity: Arc::clone(id),
        ruleset: rules,
        port: 0,
        code: Some(code.into()),
    })
    .expect("host room")
}

fn join(room: &Room, id: &Arc<Identity>, nick: &str, avatar: &str, code: &str) -> Result<RoomClient, String> {
    RoomClient::join(
        ([127, 0, 0, 1], room.port()).into(),
        code,
        JoinConfig {
            nick: nick.into(),
            avatar: avatar.into(),
            identity: Arc::clone(id),
        },
    )
}

#[test]
fn wrong_code_fails_and_right_code_joins_with_matching_safety() {
    let host_id = Arc::new(Identity::generate());
    let c_id = Arc::new(Identity::generate());
    let room = host_room(&host_id, "房主老王", "mug", Ruleset::Structural, "482917");
    assert_eq!(room.code(), "482917");
    assert!((17890..=17999).contains(&room.port()));
    assert!(room.joinable());

    // 房号错：SPAKE2 密钥不同 → Noise prologue 不同 → 握手必败
    let err = join(&room, &c_id, "小李", "cat", "482918").unwrap_err();
    assert!(!err.is_empty());
    assert!(room.joinable(), "握手失败不应占用房间");
    assert!(room.peer().is_none());

    // 房号非法（位数不对）在本地就被拒绝
    assert!(join(&room, &c_id, "小李", "cat", "12345").is_err());

    // 正确房号
    let client = join(&room, &c_id, "小李", "cat", "482917").expect("join ok");
    let info = client.info();
    assert_eq!(info.seat, 1);
    assert_eq!(info.ruleset, Ruleset::Structural);
    assert_eq!(info.host_nick, "房主老王");
    assert_eq!(info.host_avatar, "mug");
    assert_eq!(info.host_fp4, host_id.fp4());
    assert_eq!(info.host_id_pub, host_id.public_hex());
    let expect_safety = safety_code(&host_id.public_hex(), &c_id.public_hex()).display();
    assert_eq!(info.safety, expect_safety);

    assert!(wait_until(Duration::from_secs(3), || room.peer().is_some()));
    let peer = room.peer().unwrap();
    assert_eq!(peer.nick, "小李");
    assert_eq!(peer.avatar, "cat");
    assert_eq!(peer.fp4, c_id.fp4());
    assert_eq!(peer.safety, expect_safety, "两端安全码一致");
    assert!(!room.joinable(), "有人在场时房间不可再加入");

    let ev = room.take_events();
    assert!(ev.iter().any(|e| matches!(e, RoomEvent::ClientJoined { peer } if peer.nick == "小李")));

    // 满员：第二个人被房主明确拒绝
    let d_id = Arc::new(Identity::generate());
    let err = join(&room, &d_id, "老张", "plant", "482917").unwrap_err();
    assert!(err.contains("已满") || err.contains("无法加入"), "unexpected: {err}");

    // 初始视野：加入者只看到自己的 3 架机库（尚未部署）与公开计分，不含房主布局
    let view = client.view().unwrap();
    assert_eq!(view.phase, gws_core::Phase::Deploying);
    assert_eq!(view.me, 0);
    assert!(view.my_planes.is_empty());
    assert!(view.enemy_revealed.is_empty());
    assert!(view.enemy_marks.iter().all(|m| *m == Mark::Unknown));
    // 还没进入对战阶段时不能开炮
    client.fire(Pos::new(0, 0), "paper").unwrap();
    let evs = drain_until(&|| client.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::FireErr { .. })), Duration::from_secs(3));
    assert!(evs.iter().any(|e| matches!(e, RoomEvent::FireErr { reason } if reason.contains("对战阶段"))));

    client.shutdown();
    room.shutdown();
}

#[test]
fn deploy_validation_dice_and_full_game_until_finish() {
    let host_id = Arc::new(Identity::generate());
    let c_id = Arc::new(Identity::generate());
    let room = host_room(&host_id, "房主", "mug", Ruleset::Structural, "135790");
    let host_layout = layout_a();
    let client_layout = layout_b();

    // 房主先部署并封存（此时还没有人来）
    room.host_deploy(host_layout.to_vec()).expect("host deploy");
    assert!(room.host_deploy(host_layout.to_vec()).is_err(), "重复部署被拒绝");
    let hs = room.state().unwrap();
    assert!(hs.view.sealed);
    assert_eq!(hs.view.my_planes.len(), 3);
    assert!(hs.joinable, "房主独自封存后仍可等人加入");
    assert_eq!(room.take_events().len(), 1);

    // 加入者此时进来：能看到“对方已封存”，但看不到对方布局
    let client = join(&room, &c_id, "挑战者", "cat", "135790").expect("join");
    let cv = client.view().unwrap();
    assert!(!cv.sealed && cv.enemy_sealed);
    assert!(cv.enemy_revealed.is_empty());
    assert!(cv.enemy_marks.iter().all(|m| *m == Mark::Unknown));
    let json = serde_json::to_string(&cv).unwrap();
    assert!(!json.contains("enemy_planes"));

    // 非法部署（三架重叠）被房主拒绝，状态不变
    let bad = vec![layout_b()[0]; 3];
    client.submit_deploy(bad).unwrap();
    let evs = drain_until(&|| client.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::DeployError { .. })), Duration::from_secs(3));
    assert!(evs.iter().any(|e| matches!(e, RoomEvent::DeployError { .. })));
    assert!(client.view().unwrap().my_planes.is_empty());
    assert!(room.view().unwrap().phase == gws_core::Phase::Deploying);

    // 合法部署 → DeployAck；因为房主已封存，双方进入准备倒计时，归零后骰子摆上桌，再双方各掷一次
    client.submit_deploy(client_layout.to_vec()).unwrap();
    let mut host_acc: Vec<RoomEvent> = Vec::new();
    let mut client_acc: Vec<RoomEvent> = Vec::new();
    let (host_dice, client_dice) = arm_and_roll_dice(&room, &client, &mut host_acc, &mut client_acc);
    assert!(client_acc.iter().any(|x| matches!(x, RoomEvent::DeployAck)));
    assert!(host_acc.iter().any(|x| matches!(x, RoomEvent::OpponentDeployed)));
    assert_eq!((client_dice.0, client_dice.1), (host_dice.0, host_dice.1), "双方看到同一对骰子");
    assert_ne!(client_dice.0, client_dice.1, "平手自动重掷");
    assert_eq!(client_dice.2, 1 - host_dice.2, "先手在两端视角相反");
    assert!((1..=6).contains(&client_dice.0) && (1..=6).contains(&client_dice.1));

    // 初始视野与各自布局一致
    assert_eq!(client.view().unwrap().my_planes[0].placement, client_layout[0]);
    assert_eq!(room.view().unwrap().my_planes[0].placement, host_layout[0]);
    assert_eq!(client.view().unwrap().phase, gws_core::Phase::Playing);
    assert_eq!(room.view().unwrap().phase, gws_core::Phase::Playing);

    // 轮流开炮直到分出胜负（机头优先：结构损伤制下 3 发即可结束）
    let host_targets = cells_nose_first(&client_layout);
    let client_targets = cells_nose_first(&host_layout);
    let mut turns = 0;
    let mut saw_host_turn = false;
    let mut saw_client_turn = false;
    while turns < 40 {
        let hv = room.view().unwrap();
        if hv.phase == gws_core::Phase::Finished {
            break;
        }
        let cv = client.view().unwrap();
        assert_eq!(hv.turn, 1 - cv.turn, "双方视角的回合互补");
        if hv.turn == 0 {
            saw_host_turn = true;
            // 房主回合：加入者抢跑被主机拒绝（FireErr），且不消耗回合
            client.fire(Pos::new(0, 0), "paper").unwrap();
            let evs = drain_until(&|| client.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::FireErr { .. })), Duration::from_secs(3));
            assert!(evs.iter().any(|e| matches!(e, RoomEvent::FireErr { reason } if reason.contains("还没轮到"))));
            assert_eq!(room.view().unwrap().turn, 0);

            let target = *host_targets
                .iter()
                .find(|p| !hv.enemy_resolved[p.idx()])
                .expect("还有可打的格");
            let rep = room.host_fire(target, "paper").expect("host fire");
            assert_eq!(rep.attacker, 0);
            assert_eq!(rep.target, target);
            assert_eq!(rep.weapon, Weapon::Ammo);
            // 房主自己的事件队列：同样归一化为“攻击者 = 自己（0）”
            let hev_own = drain_until(&|| room.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::Shot { .. })), Duration::from_secs(3));
            let hown = hev_own
                .iter()
                .find_map(|x| match x {
                    RoomEvent::Shot { report, .. } => Some(report.clone()),
                    _ => None,
                })
                .expect("host own shot event");
            assert_eq!(hown.attacker, 0);
            assert_eq!(hown.target, target);
            // 加入者收到归一化战报：攻击者 = 0（对手），下一回合视角正确
            let cev = drain_until(&|| client.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::Shot { .. })), Duration::from_secs(4));
            let shot = cev
                .iter()
                .find_map(|x| match x {
                    RoomEvent::Shot { report, view, ammo } => Some((report.clone(), view.clone(), ammo.clone())),
                    _ => None,
                })
                .expect("client shot event");
            assert_eq!(shot.0.attacker, 1, "归一化到加入者视角：攻击者是对手");
            assert_eq!(shot.0.target, target);
            assert_eq!(shot.2, "paper");
            assert_eq!(shot.1.actions, hv.actions + 1);
            assert_eq!(shot.0.attacker_score_after, rep.attacker_score_after);
        } else {
            saw_client_turn = true;
            // 加入者回合：房主抢先开炮返回错误
            let err = room.host_fire(Pos::new(0, 0), "paper").unwrap_err();
            assert!(err.contains("还没轮到"));

            let target = *client_targets
                .iter()
                .find(|p| !cv.enemy_resolved[p.idx()])
                .expect("还有可打的格");
            client.fire(target, "coffee").unwrap();
            let hev = drain_until(&|| room.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::Shot { .. })), Duration::from_secs(4));
            let hshot = hev
                .iter()
                .find_map(|x| match x {
                    RoomEvent::Shot { report, view, ammo } => Some((report.clone(), view.clone(), ammo.clone())),
                    _ => None,
                })
                .expect("host shot event");
            assert_eq!(hshot.0.attacker, 1, "归一化到房主视角：攻击者是对手");
            assert_eq!(hshot.0.target, target);
            assert_eq!(hshot.2, "coffee");
            // 加入者也收到自己的战报（攻击者 = 0 = 自己）
            let cev = drain_until(&|| client.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::Shot { .. })), Duration::from_secs(4));
            let cshot = cev
                .iter()
                .find_map(|x| match x {
                    RoomEvent::Shot { report, .. } => Some(report.clone()),
                    _ => None,
                })
                .expect("client own shot");
            assert_eq!(cshot.attacker, 0);
            assert_eq!(cshot.target, target);
        }
        turns += 1;
    }
    assert!(saw_host_turn && saw_client_turn, "双方都实际出手过（先手随机）");

    let hv = room.view().unwrap();
    let cv = client.view().unwrap();
    assert_eq!(hv.phase, gws_core::Phase::Finished, "结构损伤制下机头三连击必然结束");
    assert_eq!(cv.phase, gws_core::Phase::Finished);
    assert!(hv.winner.is_some());
    assert_eq!(cv.winner, hv.winner.map(other), "胜负在两端视角相反");
    // 结束后双方再开炮均失败
    assert!(room.host_fire(Pos::new(4, 4), "paper").is_err());
    client.fire(Pos::new(4, 4), "paper").unwrap();
    let evs = drain_until(&|| client.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::FireErr { .. })), Duration::from_secs(3));
    assert!(evs.iter().any(|e| matches!(e, RoomEvent::FireErr { .. })));

    // 加入者离开：房主收到 Left 事件，房间不再可加入（已开局）
    client.shutdown();
    let hev = drain_until(&|| room.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::Left { .. })), Duration::from_secs(4));
    assert!(hev.iter().any(|x| matches!(x, RoomEvent::Left { .. })));
    assert!(!room.joinable(), "已开局的对局不能换人");
    assert!(room.peer().is_none());

    room.shutdown();
}

#[test]
fn opponent_leaving_during_deploy_resets_room_for_the_next_joiner() {
    let host_id = Arc::new(Identity::generate());
    let c1_id = Arc::new(Identity::generate());
    let c2_id = Arc::new(Identity::generate());
    let room = host_room(&host_id, "房主", "mug", Ruleset::Classic, "246810");
    let c1 = join(&room, &c1_id, "一号", "cat", "246810").unwrap();
    assert!(wait_until(Duration::from_secs(3), || room.peer().is_some()));

    // 一号先部署（房主还没部署）：双方都在部署阶段
    c1.submit_deploy(layout_b().to_vec()).unwrap();
    let evs = drain_until(&|| c1.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::DeployAck)), Duration::from_secs(3));
    assert!(evs.iter().any(|x| matches!(x, RoomEvent::DeployAck)));
    assert!(wait_until(Duration::from_secs(3), || room.view().unwrap().enemy_sealed));
    assert_eq!(room.state().unwrap().view.phase, gws_core::Phase::Deploying);

    // 一号退出：房主重置对局，房间重新可加入
    c1.shutdown();
    let evs = drain_until(&|| room.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::Left { .. })), Duration::from_secs(4));
    assert!(evs.iter().any(|x| matches!(x, RoomEvent::Left { .. })));
    assert!(wait_until(Duration::from_secs(2), || room.joinable()));
    let st = room.state().unwrap();
    assert_eq!(st.view.phase, gws_core::Phase::Deploying);
    assert!(!st.view.enemy_sealed, "旧对手的封存状态已清除");
    assert!(st.view.my_planes.is_empty());

    // 二号加入并部署：不会继承一号的旧布局/封存
    let c2 = join(&room, &c2_id, "二号", "plant", "246810").unwrap();
    c2.submit_deploy(layout_b().to_vec()).unwrap();
    let evs = drain_until(&|| c2.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::DeployAck)), Duration::from_secs(3));
    assert!(evs.iter().any(|x| matches!(x, RoomEvent::DeployAck)));
    assert!(room.view().unwrap().enemy_sealed);

    // 房主再部署 → 倒计时 → 骰子摆上桌 → 双方各掷一次 → 开局
    room.host_deploy(layout_a().to_vec()).unwrap();
    let mut h_acc = Vec::new();
    let mut c_acc = Vec::new();
    let _ = arm_and_roll_dice(&room, &c2, &mut h_acc, &mut c_acc);
    assert_eq!(c2.view().unwrap().phase, gws_core::Phase::Playing);
    assert_eq!(room.view().unwrap().phase, gws_core::Phase::Playing);

    c2.shutdown();
    room.shutdown();
}

#[test]
fn host_shutdown_notifies_client_and_closed_room_rejects_joins() {
    let host_id = Arc::new(Identity::generate());
    let c_id = Arc::new(Identity::generate());
    let room = host_room(&host_id, "房主", "mug", Ruleset::Structural, "999000");
    let client = join(&room, &c_id, "小李", "cat", "999000").unwrap();
    assert!(wait_until(Duration::from_secs(3), || room.peer().is_some()));

    let port = room.port();
    room.shutdown();
    let evs = drain_until(&|| client.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::Left { .. })), Duration::from_secs(4));
    let left = evs
        .iter()
        .find_map(|x| match x {
            RoomEvent::Left { reason } => Some(reason.clone()),
            _ => None,
        })
        .expect("client left event");
    assert!(left.contains("关闭"), "unexpected reason: {left}");
    assert!(client.left().is_some());
    // 关闭后再发消息直接报错
    assert!(client.submit_deploy(layout_b().to_vec()).is_err());

    // 房间关闭后端口不再接受新连接
    let d_id = Arc::new(Identity::generate());
    let r = RoomClient::join(
        ([127, 0, 0, 1], port).into(),
        "999000",
        JoinConfig {
            nick: "老张".into(),
            avatar: "calc".into(),
            identity: d_id,
        },
    );
    assert!(r.is_err());
}

#[test]
fn both_ready_triggers_synchronized_countdown_before_dice() {
    use gws_core::Phase;
    use gws_mesh::room::READY_MS;
    let host_id = Arc::new(Identity::generate());
    let c_id = Arc::new(Identity::generate());
    let room = host_room(&host_id, "房主", "mug", Ruleset::Classic, "112233");
    let client = join(&room, &c_id, "挑战者", "cat", "112233").expect("join");
    assert!(wait_until(Duration::from_secs(3), || room.peer().is_some()));

    // 房主先封存：还没到准备阶段（对方未封存），但加入者应立刻看到「对手已准备」
    room.host_deploy(layout_a().to_vec()).expect("host deploy");
    assert_eq!(room.view().unwrap().phase, Phase::Deploying);
    let hv = drain_until(&|| client.take_events(), |e| e.iter().any(|x| matches!(x, RoomEvent::OpponentDeployed)), Duration::from_secs(3));
    assert!(hv.iter().any(|x| matches!(x, RoomEvent::OpponentDeployed)), "房主封存后加入者应立刻收到对手已准备");
    assert!(wait_until(Duration::from_secs(3), || client.view().unwrap().enemy_sealed));
    assert!(!client.view().unwrap().sealed, "加入者自己尚未封存");
    // 房主端不应收到“对手已准备”（误报）
    let host_ev = room.take_events();
    assert!(!host_ev.iter().any(|x| matches!(x, RoomEvent::OpponentDeployed)), "房主自己封存不应触发 OpponentDeployed");

    // 加入者封存：双方都就绪 → 主机发 Ready，进入准备倒计时（此时还没掷骰）
    client.submit_deploy(layout_b().to_vec()).unwrap();
    let cev = drain_until(
        &|| client.take_events(),
        |e| e.iter().any(|x| matches!(x, RoomEvent::Ready { .. })),
        Duration::from_secs(2),
    );
    let ready_ms = cev
        .iter()
        .find_map(|x| match x {
            RoomEvent::Ready { ms } => Some(*ms),
            _ => None,
        })
        .expect("client should receive Ready");
    assert_eq!(ready_ms, READY_MS);
    assert_eq!(room.view().unwrap().phase, Phase::Ready, "倒计时中仍是 Ready，尚未掷骰");
    assert_eq!(client.view().unwrap().phase, Phase::Ready);
    // 倒计时期间还没有 Dice 事件
    assert!(!cev.iter().any(|x| matches!(x, RoomEvent::Dice { .. })));

    // 等倒计时归零：两端收到摆桌 Dice（first=2）→ 骰子摆上桌，尚未揭晓
    let cev2 = drain_until(
        &|| client.take_events(),
        |e| e.iter().any(|x| matches!(x, RoomEvent::Dice { first: 2, .. })),
        Duration::from_secs(8),
    );
    assert!(cev2.iter().any(|x| matches!(x, RoomEvent::Dice { first: 2, .. })), "倒计时归零后应先把骰子摆上桌");
    assert!(!cev2.iter().any(|x| matches!(x, RoomEvent::Dice { first, .. } if *first < 2)), "摆桌时还不应揭晓点数");
    let hev = drain_until(
        &|| room.take_events(),
        |e| e.iter().any(|x| matches!(x, RoomEvent::Dice { first: 2, .. })),
        Duration::from_secs(5),
    );
    let host_ready = hev
        .iter()
        .find(|x| matches!(x, RoomEvent::Ready { .. }));
    assert!(host_ready.is_some(), "主机端也应先收到 Ready 事件");
    assert_eq!(room.view().unwrap().phase, Phase::Rolling, "摆桌后进入 Rolling，等双方各掷一次");

    // 只有一方掷：还不揭晓
    room.host_roll().expect("host roll");
    let wait_ev = drain_until(
        &|| client.take_events(),
        |e| e.iter().any(|x| matches!(x, RoomEvent::DiceWait { opp: true, .. })),
        Duration::from_secs(2),
    );
    assert!(wait_ev.iter().any(|x| matches!(x, RoomEvent::DiceWait { mine: false, opp: true })), "加入者应看到「对手已掷、我还没掷」");
    assert!(!wait_ev.iter().any(|x| matches!(x, RoomEvent::Dice { first, .. } if *first < 2)), "只有一方掷了不该揭晓");
    // 房主端自己也要看到「我已掷、对方还没掷」
    let host_wait = room.take_events();
    assert!(host_wait.iter().any(|x| matches!(x, RoomEvent::DiceWait { mine: true, opp: false })), "房主应看到「我已掷、对方还没掷」");
    assert_eq!(room.view().unwrap().phase, Phase::Rolling);

    // 加入者也掷 → 两端揭晓同一对骰子，进入对战
    client.roll_dice().expect("client roll");
    let done_c = drain_until(
        &|| client.take_events(),
        |e| e.iter().any(|x| matches!(x, RoomEvent::Dice { first, .. } if *first < 2)),
        Duration::from_secs(3),
    );
    let done_h = drain_until(
        &|| room.take_events(),
        |e| e.iter().any(|x| matches!(x, RoomEvent::Dice { first, .. } if *first < 2)),
        Duration::from_secs(3),
    );
    let cd = done_c.iter().rev().find_map(|x| match x { RoomEvent::Dice { a, b, first } if *first < 2 => Some((*a, *b, *first)), _ => None }).expect("client 最终骰子");
    let hd = done_h.iter().rev().find_map(|x| match x { RoomEvent::Dice { a, b, first } if *first < 2 => Some((*a, *b, *first)), _ => None }).expect("host 最终骰子");
    assert_eq!((cd.0, cd.1), (hd.0, hd.1), "双方看到同一对骰子");
    assert_ne!(cd.0, cd.1, "平手自动重掷");
    assert_eq!(cd.2, 1 - hd.2, "先手在两端视角相反");
    assert_eq!(room.view().unwrap().phase, Phase::Playing);
    assert_eq!(client.view().unwrap().phase, Phase::Playing);

    client.shutdown();
    room.shutdown();
}
