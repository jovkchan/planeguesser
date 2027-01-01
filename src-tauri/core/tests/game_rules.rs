//! 规则验收测试：只通过公开 API 驱动真实对局，覆盖部署校验、两套伤害规则、
//! 积分、人间大炮、骰子与胜负、公开视野与随机布局。

use gws_core::*;

fn p(r: u8, c: u8) -> Pos {
    Pos::new(r, c)
}

/// 固定布局（双方通用）：
/// - A：朝上，机头 (0,2) → 占 0..3 行、0..4 列
/// - B：朝上，机头 (0,7) → 占 0..3 行、5..9 列
/// - C：朝下，机头 (7,2) → 占 4..7 行、0..4 列
fn layout() -> [Placement; 3] {
    [
        Placement::new(Dir::Up, p(0, 2)),
        Placement::new(Dir::Up, p(0, 7)),
        Placement::new(Dir::Down, p(7, 2)),
    ]
}

const A: Placement = Placement {
    dir: Dir::Up,
    nose: Pos { r: 0, c: 2 },
};
const B: Placement = Placement {
    dir: Dir::Up,
    nose: Pos { r: 0, c: 7 },
};
const C: Placement = Placement {
    dir: Dir::Down,
    nose: Pos { r: 7, c: 2 },
};

fn with_layout(rules: Ruleset, first: u8) -> Game {
    let mut g = Game::new(rules);
    for s in 0..2u8 {
        for pl in layout() {
            g.place(s, pl).unwrap();
        }
        g.seal(s).unwrap();
    }
    g.begin_roll().unwrap();
    let dice = if first == 0 { (6, 1) } else { (1, 6) };
    assert_eq!(g.apply_dice(dice.0, dice.1).unwrap(), Some(first));
    g
}

/// 第 i 个用于“打空消耗回合”的格子：从 (9,9) 往左、再往上一行。对本测试的固定布局全是空格。
fn miss_cell(i: usize) -> Pos {
    assert!(i < 20, "打空格不够用了");
    Pos::new(9 - (i / 10) as u8, 9 - (i % 10) as u8)
}

/// 对局驱动器：固定布局 + 记录已用的打空格。
struct Driver {
    g: Game,
    first: u8,
    miss_used: usize,
    actions: u32,
}

impl Driver {
    fn new(rules: Ruleset, first: u8) -> Self {
        Driver {
            g: with_layout(rules, first),
            first,
            miss_used: 0,
            actions: 0,
        }
    }

    /// 先手方打 `cell` 一发普通弹药。
    fn shoot_first(&mut self, cell: Pos) -> ShotReport {
        assert_eq!(self.g.turn(), self.first, "应该轮到先手方");
        let rep = self.g.fire(self.first, cell, Weapon::Ammo).unwrap();
        self.actions += 1;
        rep
    }

    /// 非先手方打一发空弹，把回合交还给先手方。
    fn pass_to_first(&mut self) {
        let other = 1 - self.first;
        assert_eq!(self.g.turn(), other, "应该轮到非先手方");
        let cell = miss_cell(self.miss_used);
        self.miss_used += 1;
        let rep = self.g.fire(other, cell, Weapon::Ammo).unwrap();
        self.actions += 1;
        assert_eq!(rep.cells[0].hit, HitKind::Miss, "打空格 {cell} 应为空");
        assert_eq!(rep.cells[0].attacker_gain, 0);
        assert_eq!(rep.cells[0].defender_gain, 0);
    }

    /// 非先手方（后手）打 `cell` 一发普通弹药（攻击先手方的棋盘）。
    fn shoot_other(&mut self, cell: Pos) -> ShotReport {
        let other = 1 - self.first;
        assert_eq!(self.g.turn(), other, "应该轮到非先手方");
        let rep = self.g.fire(other, cell, Weapon::Ammo).unwrap();
        self.actions += 1;
        rep
    }

    /// 先手方发射人间大炮。
    fn cannon_first(&mut self, center: Pos) -> ShotReport {
        assert_eq!(self.g.turn(), self.first, "应该轮到先手方");
        let rep = self.g.fire(self.first, center, Weapon::Cannon).unwrap();
        self.actions += 1;
        rep
    }
}

#[allow(clippy::too_many_arguments)]
fn assert_cell(
    c: &CellResult,
    cell: Pos,
    hit: HitKind,
    mark: Mark,
    by_nose: bool,
    destroyed: Option<Placement>,
    gains: (u16, u16),
) {
    assert_eq!(c.cell, cell, "格坐标");
    assert_eq!(c.hit, hit, "{cell} 命中性质");
    assert_eq!(c.mark, mark, "{cell} 印记");
    assert_eq!(c.by_nose, by_nose, "{cell} 是否机头直接击毁");
    assert_eq!(c.destroyed, destroyed, "{cell} 击毁的飞机");
    assert_eq!((c.attacker_gain, c.defender_gain), gains, "{cell} 得分");
}

// ============================================================ 部署阶段

#[test]
fn deploy_validation_and_dice_flow() {
    let mut g = Game::new(Ruleset::Structural);
    assert_eq!(g.phase(), Phase::Deploying);
    assert_eq!(g.winner(), None);
    assert_eq!(g.rules(), Ruleset::Structural);

    // 部署阶段不能开炮、不能掷骰
    assert_eq!(
        g.fire(0, p(0, 0), Weapon::Ammo),
        Err(GameError::WrongPhase(Phase::Deploying))
    );
    assert_eq!(
        g.apply_dice(6, 1),
        Err(GameError::WrongPhase(Phase::Deploying))
    );
    // 人间大炮预览不要求积分与回合：任意中心都返回界内且未结算的 3×3 格
    assert_eq!(g.cannon_targets(1, p(4, 4)).unwrap().len(), 9);
    assert_eq!(g.cannon_targets(1, p(0, 0)).unwrap().len(), 4);

    // 合法：按玩家画出的 10 格识别并落位（输入顺序打乱也可以）
    let a_cells = A.cells();
    let mut shuffled = a_cells.to_vec();
    shuffled.reverse();
    assert_eq!(g.place_from_cells(0, &shuffled).unwrap(), 0);
    assert_eq!(g.side(0).unwrap().planes[0].placement, A);

    // 形状非法：重复格、直线 10 格、少一格、越界格
    assert_eq!(
        g.place_from_cells(0, &[p(1, 1); 10]),
        Err(GameError::BadShape(ShapeError::Duplicate))
    );
    let line: Vec<Pos> = (0..10).map(|c| p(0, c)).collect();
    assert_eq!(
        g.place_from_cells(0, &line),
        Err(GameError::BadShape(ShapeError::NotAShape))
    );
    assert_eq!(
        g.place_from_cells(0, &a_cells[..9]),
        Err(GameError::BadShape(ShapeError::WrongCount { got: 9 }))
    );
    let oob: Vec<Pos> = (10..20).map(|c| p(0, c)).collect();
    assert_eq!(
        g.place_from_cells(0, &oob),
        Err(GameError::BadShape(ShapeError::OutOfBounds(p(0, 10))))
    );
    // 失败不改变状态：仍然只有 1 架
    assert_eq!(g.side(0).unwrap().planes.len(), 1);

    assert_eq!(
        g.place(0, Placement::new(Dir::Up, p(0, 0))),
        Err(GameError::OutOfBounds)
    );
    assert_eq!(
        g.place(0, Placement::new(Dir::Up, p(0, 1))),
        Err(GameError::OutOfBounds)
    );
    assert_eq!(g.place(0, A), Err(GameError::Overlap));
    // 相邻但不重叠是允许的（B 与 A 同行并排）
    assert_eq!(g.place(0, B).unwrap(), 1);
    // 与 A 或 B 有交集
    assert_eq!(
        g.place(0, Placement::new(Dir::Down, p(3, 2))),
        Err(GameError::Overlap)
    );

    // 不满 3 架不能封存
    assert_eq!(g.seal(0), Err(GameError::Incomplete { have: 2, need: 3 }));
    // 撤销最后一架
    assert_eq!(g.unplace_last(0).unwrap(), B);
    assert_eq!(g.side(0).unwrap().planes.len(), 1);
    // 再放一次，放满 3 架
    assert_eq!(g.place(0, B).unwrap(), 1);
    assert_eq!(g.place(0, C).unwrap(), 2);
    assert_eq!(g.place(0, A), Err(GameError::TooManyPlanes));

    // 清空重画
    g.clear_planes(0).unwrap();
    assert!(g.side(0).unwrap().planes.is_empty());
    assert_eq!(g.unplace_last(0), Err(GameError::NothingToUndo));
    for pl in layout() {
        g.place(0, pl).unwrap();
    }
    g.seal(0).unwrap();
    // 封存后不能再改
    assert_eq!(g.place(0, A), Err(GameError::Sealed));
    assert_eq!(g.unplace_last(0), Err(GameError::Sealed));
    assert_eq!(g.clear_planes(0), Err(GameError::Sealed));
    assert_eq!(g.seal(0), Err(GameError::Sealed));
    assert_eq!(g.phase(), Phase::Deploying, "只有一方封存时还在部署阶段");

    // 另一方封存 → 进入掷骰
    for pl in layout() {
        g.place(1, pl).unwrap();
    }
    g.seal(1).unwrap();
    assert_eq!(g.phase(), Phase::Ready, "双方封存后先进入 5 秒准备倒计时");
    assert_eq!(g.first_player(), None);
    // 倒计时归零后才进入掷骰阶段
    g.begin_roll().unwrap();
    assert_eq!(g.phase(), Phase::Rolling);
    assert!(g.begin_roll().is_err(), "重复 begin_roll 被拒绝");

    // 掷骰：平手重掷，不进入对战
    assert_eq!(g.apply_dice(3, 3), Ok(None));
    assert_eq!(g.phase(), Phase::Rolling);
    assert_eq!(g.first_player(), None);
    // 骰子点数必须 1..=6
    assert_eq!(g.apply_dice(0, 3), Err(GameError::OutOfBounds));
    assert_eq!(g.apply_dice(7, 3), Err(GameError::OutOfBounds));
    // 分出大小
    assert_eq!(g.apply_dice(2, 5), Ok(Some(1)));
    assert_eq!(g.phase(), Phase::Playing);
    assert_eq!(g.first_player(), Some(1));
    assert_eq!(g.turn(), 1);
    assert_eq!(g.dice_history(), &[(3, 3), (2, 5)]);
    // 掷骰结束后的非法操作
    assert_eq!(
        g.record_dice(6, 6),
        Err(GameError::WrongPhase(Phase::Playing))
    );
    assert_eq!(g.place(0, A), Err(GameError::WrongPhase(Phase::Playing)));
    assert_eq!(g.seal(1), Err(GameError::WrongPhase(Phase::Playing)));
    assert_eq!(
        g.fire(0, p(9, 9), Weapon::Ammo),
        Err(GameError::NotYourTurn)
    );
    assert_eq!(
        g.fire(1, p(0, 0), Weapon::Cannon),
        Err(GameError::NotEnoughScore { have: 0, need: 90 })
    );
}

// ============================================================ 结构损伤制

#[test]
fn structural_wing_then_nose_instant_kill() {
    let mut d = Driver::new(Ruleset::Structural, 1);
    assert_eq!(d.g.turn(), 1);

    // 第一发：A 机翼 (1,0)，轻伤 −1
    let r = d.shoot_first(p(1, 0));
    assert_eq!(r.cells.len(), 1);
    assert_cell(
        &r.cells[0],
        p(1, 0),
        HitKind::Light,
        Mark::Light,
        false,
        None,
        (5, 2),
    );
    assert_eq!(r.revealed, vec![]);
    assert_eq!(r.winner, None);
    assert_eq!(r.phase, Phase::Playing);
    assert_eq!(r.next_turn, Some(0));
    assert_eq!((r.attacker_score_after, r.defender_score_after), (5, 2));
    assert!(r.any_hit());
    {
        let s0 = d.g.side(0).unwrap();
        assert_eq!(s0.planes[0].hp, 2);
        assert!(!s0.planes[0].destroyed);
        assert_eq!(s0.marks[p(1, 0).idx()], Mark::Light);
        assert!(s0.resolved[p(1, 0).idx()]);
        assert_eq!(s0.score, 2);
        assert_eq!(d.g.side(1).unwrap().score, 5);
    }

    // 没轮到先手方
    assert_eq!(
        d.g.fire(1, p(0, 2), Weapon::Ammo),
        Err(GameError::NotYourTurn)
    );

    d.pass_to_first();

    // 第二发：直接打机头 (0,2) → 立即击毁，无视剩余机体值 2
    let r = d.shoot_first(p(0, 2));
    assert_cell(
        &r.cells[0],
        p(0, 2),
        HitKind::Destroyed,
        Mark::Destroyed,
        true,
        Some(A),
        (20, 10),
    );
    assert_eq!(r.revealed, vec![A]);
    assert_eq!(r.winner, None);
    assert_eq!(r.next_turn, Some(0));
    assert_eq!((r.attacker_score_after, r.defender_score_after), (25, 12));
    {
        let s0 = d.g.side(0).unwrap();
        assert_eq!(s0.planes[0].hp, 0);
        assert!(s0.planes[0].destroyed);
        assert!(!s0.planes[1].destroyed);
        // 整机显露：10 格全部不可再打，机头格统一为 X，其余未打过的格印记仍为空
        for c in A.cells() {
            assert!(s0.resolved[c.idx()], "{c} 应随整机显露变为已结算");
        }
        assert_eq!(s0.marks[p(0, 2).idx()], Mark::Destroyed);
        assert_eq!(s0.marks[p(1, 0).idx()], Mark::Light, "已打过的格保留原印记");
        assert_eq!(s0.marks[p(3, 2).idx()], Mark::Unknown);
    }

    // 显露后的格不能再打
    d.pass_to_first();
    let before = d.g.actions();
    assert_eq!(
        d.g.fire(1, p(3, 2), Weapon::Ammo),
        Err(GameError::AlreadyResolved)
    );
    assert_eq!(
        d.g.fire(1, p(0, 2), Weapon::Ammo),
        Err(GameError::AlreadyResolved)
    );
    assert_eq!(d.g.actions(), before, "被拒绝的开炮不计入行动数");
    assert_eq!(d.g.turn(), 1, "被拒绝的开炮不换手");
}

#[test]
fn structural_three_light_hits_destroy_with_light_mark() {
    let mut d = Driver::new(Ruleset::Structural, 1);
    // 机翼 (1,0) → hp 2
    let r = d.shoot_first(p(1, 0));
    assert_eq!(r.cells[0].hit, HitKind::Light);
    assert_eq!(d.g.side(0).unwrap().planes[0].hp, 2);
    d.pass_to_first();
    // 机翼 (1,1) → hp 1
    let r = d.shoot_first(p(1, 1));
    assert_eq!(r.cells[0].hit, HitKind::Light);
    assert_eq!(d.g.side(0).unwrap().planes[0].hp, 1);
    d.pass_to_first();
    // 尾翼 (3,1) → hp 0 → 击毁，最后一发印记保留 !（轻伤），机头补 X
    let r = d.shoot_first(p(3, 1));
    assert_cell(
        &r.cells[0],
        p(3, 1),
        HitKind::Destroyed,
        Mark::Light,
        false,
        Some(A),
        (20, 10),
    );
    assert_eq!(r.revealed, vec![A]);
    let s0 = d.g.side(0).unwrap();
    assert!(s0.planes[0].destroyed);
    assert_eq!(s0.marks[p(3, 1).idx()], Mark::Light);
    assert_eq!(s0.marks[p(1, 0).idx()], Mark::Light);
    assert_eq!(s0.marks[p(1, 1).idx()], Mark::Light);
    assert_eq!(s0.marks[p(0, 2).idx()], Mark::Destroyed);
    // 得分：5+5+20 = 30；憋屈分 2+2+10 = 14
    assert_eq!(r.attacker_score_after, 30);
    assert_eq!(r.defender_score_after, 14);
}

#[test]
fn structural_fuselage_is_heavy_minus_two() {
    // 单发机身：只重创，剩 1 点
    let mut d = Driver::new(Ruleset::Structural, 1);
    let r = d.shoot_first(p(1, 2));
    assert_cell(
        &r.cells[0],
        p(1, 2),
        HitKind::Heavy,
        Mark::Heavy,
        false,
        None,
        (10, 5),
    );
    assert_eq!(r.revealed, vec![]);
    {
        let s0 = d.g.side(0).unwrap();
        assert_eq!(s0.planes[0].hp, 1);
        assert!(!s0.planes[0].destroyed);
        assert_eq!(s0.marks[p(1, 2).idx()], Mark::Heavy);
    }
    d.pass_to_first();
    // 再打任意机翼（−1）→ 归零击毁；最后一发保留 !，机头补 X
    let r = d.shoot_first(p(1, 3));
    assert_cell(
        &r.cells[0],
        p(1, 3),
        HitKind::Destroyed,
        Mark::Light,
        false,
        Some(A),
        (20, 10),
    );
    assert_eq!(r.revealed, vec![A]);
    let s0 = d.g.side(0).unwrap();
    assert_eq!(s0.marks[p(1, 2).idx()], Mark::Heavy);
    assert_eq!(s0.marks[p(1, 3).idx()], Mark::Light);
    assert_eq!(s0.marks[p(0, 2).idx()], Mark::Destroyed);
    assert_eq!((r.attacker_score_after, r.defender_score_after), (30, 15));
}

#[test]
fn structural_two_fuselage_hits_destroy() {
    // 中轴 3 格：任打两格都足以击毁（−2 再 −2 越过 3 点）
    for (first_cell, second_cell) in [(p(1, 2), p(2, 2)), (p(2, 2), p(3, 2)), (p(3, 2), p(1, 2))] {
        let mut d = Driver::new(Ruleset::Structural, 1);
        let r = d.shoot_first(first_cell);
        assert_eq!(r.cells[0].hit, HitKind::Heavy, "{first_cell}");
        assert_eq!(d.g.side(0).unwrap().planes[0].hp, 1);
        d.pass_to_first();
        let r = d.shoot_first(second_cell);
        assert_cell(
            &r.cells[0],
            second_cell,
            HitKind::Destroyed,
            Mark::Heavy,
            false,
            Some(A),
            (20, 10),
        );
        assert_eq!(r.revealed, vec![A]);
        let s0 = d.g.side(0).unwrap();
        assert_eq!(s0.marks[first_cell.idx()], Mark::Heavy);
        assert_eq!(
            s0.marks[second_cell.idx()],
            Mark::Heavy,
            "归零的那一发保留 O"
        );
        assert_eq!(s0.marks[p(0, 2).idx()], Mark::Destroyed);
        for c in A.cells() {
            assert!(s0.resolved[c.idx()]);
        }
        assert_eq!((r.attacker_score_after, r.defender_score_after), (30, 15));
    }
}

// ============================================================ 经典制

#[test]
fn classic_only_nose_can_destroy_and_hp_never_drops() {
    let mut d = Driver::new(Ruleset::Classic, 1);
    let body = [p(1, 2), p(2, 2), p(3, 2)];
    let light = [p(1, 0), p(1, 1), p(1, 3), p(1, 4), p(3, 1), p(3, 3)];
    let mut exp_atk = 0u16;
    let mut exp_def = 0u16;

    for cell in body.iter().chain(light.iter()) {
        let r = d.shoot_first(*cell);
        let c = &r.cells[0];
        if body.contains(cell) {
            assert_cell(c, *cell, HitKind::Heavy, Mark::Heavy, false, None, (10, 5));
            exp_atk += 10;
            exp_def += 5;
        } else {
            assert_cell(c, *cell, HitKind::Light, Mark::Light, false, None, (5, 2));
            exp_atk += 5;
            exp_def += 2;
        }
        assert_eq!(r.revealed, vec![], "经典制下只有机头能击毁");
        let s0 = d.g.side(0).unwrap();
        assert_eq!(s0.planes[0].hp, 3, "经典制不扣机体值（{cell}）");
        assert!(!s0.planes[0].destroyed, "经典制下 {cell} 不能击毁飞机");
        assert_eq!(r.attacker_score_after, exp_atk);
        assert_eq!(r.defender_score_after, exp_def);
        d.pass_to_first();
    }
    // 9 格非机头全部打遍，仍是 3 架都在
    assert_eq!(
        d.g.side(0)
            .unwrap()
            .planes
            .iter()
            .filter(|p| p.destroyed)
            .count(),
        0
    );

    // 机头 (0,2) 命中 → 击毁
    let r = d.shoot_first(p(0, 2));
    assert_cell(
        &r.cells[0],
        p(0, 2),
        HitKind::Destroyed,
        Mark::Destroyed,
        true,
        Some(A),
        (20, 10),
    );
    assert_eq!(r.revealed, vec![A]);
    assert!(d.g.side(0).unwrap().planes[0].destroyed);
    assert_eq!(r.attacker_score_after, exp_atk + 20);
    assert_eq!(r.defender_score_after, exp_def + 10);
    // 整机显露
    let s0 = d.g.side(0).unwrap();
    for c in A.cells() {
        assert!(s0.resolved[c.idx()]);
    }
}

// ============================================================ 积分与空弹

#[test]
fn miss_leaves_no_score_and_switches_turn() {
    let mut g = with_layout(Ruleset::Structural, 0);
    let r = g.fire(0, p(9, 9), Weapon::Ammo).unwrap();
    assert_cell(
        &r.cells[0],
        p(9, 9),
        HitKind::Miss,
        Mark::Miss,
        false,
        None,
        (0, 0),
    );
    assert!(!r.any_hit());
    assert_eq!(r.revealed, vec![]);
    assert_eq!((r.attacker_score_after, r.defender_score_after), (0, 0));
    assert_eq!(r.next_turn, Some(1));
    assert_eq!(g.turn(), 1);
    assert_eq!(g.side(1).unwrap().marks[p(9, 9).idx()], Mark::Miss);
    assert!(g.side(1).unwrap().resolved[p(9, 9).idx()]);
    // 同一格不能再打：对手回敬一发空弹后，轮到先手方再打 (9,9) 应被拒绝
    let r2 = g.fire(1, p(9, 9), Weapon::Ammo).unwrap();
    assert_eq!(r2.next_turn, Some(0));
    assert_eq!(g.turn(), 0);
    assert_eq!(
        g.fire(0, p(9, 9), Weapon::Ammo),
        Err(GameError::AlreadyResolved)
    );
    assert_eq!(g.actions(), 2, "被拒绝的开炮不计入行动数");
    // 空弹也会写印记 `?`
    assert_eq!(g.side(1).unwrap().marks[p(9, 9).idx()].glyph(), '?');
    assert_eq!(Mark::Light.glyph(), '!');
    assert_eq!(Mark::Heavy.glyph(), 'O');
    assert_eq!(Mark::Destroyed.glyph(), 'X');
}

// ============================================================ 人间大炮

/// 走 10 步普通对局，把先手方（side 1）推到 90 分、后手方（side 0）推到 96 分：
/// - side 0 的棋盘上 A、B 已被 side 1 击毁显露，C 完好；
/// - side 1 的棋盘上 A、B 已被 side 0 击毁显露，C 只挨了一发机身（剩 1 点机体值）；
/// - 返回时轮到 side 1 行动。
///
/// 逐步得分（s1 / s0）：(5,2) (10,12) (15,14) (25,34) (45,44) (50,54) (55,56) (65,76) (85,86) (90,96)。
/// 之所以后手方也贡献了先手方的“憋屈分”，是因为积分池 = 战功分 + 憋屈分。
fn driver_at_90() -> Driver {
    let mut d = Driver::new(Ruleset::Structural, 1);
    let expect: [(u16, u16); 10] = [
        (5, 2),
        (10, 12),
        (15, 14),
        (25, 34),
        (45, 44),
        (50, 54),
        (55, 56),
        (65, 76),
        (85, 86),
        (90, 96),
    ];
    let shots: [(bool, Pos); 10] = [
        (true, p(1, 0)),  // s1→side0 的 A 机翼：轻伤
        (false, p(1, 2)), // s0→side1 的 A 机身：重伤
        (true, p(1, 1)),  // s1→A 机翼：轻伤（剩 1）
        (false, p(1, 0)), // s0→A 机翼：归零击毁 A（side1 的 A 没了）
        (true, p(0, 2)),  // s1→A 机头：直接击毁 A（side0 的 A 没了）
        (false, p(1, 7)), // s0→B 机身：重伤（剩 1）
        (true, p(1, 5)),  // s1→B 机翼：轻伤（剩 1）
        (false, p(1, 5)), // s0→B 机翼：归零击毁 B（side1 的 B 没了）
        (true, p(0, 7)),  // s1→B 机头：直接击毁 B（side0 的 B 没了）
        (false, p(4, 2)), // s0→C 机身：重伤（side1 的 C 剩 1 点，但没死）
    ];
    for (i, (is_first, cell)) in shots.iter().enumerate() {
        let r = if *is_first {
            d.shoot_first(*cell)
        } else {
            d.shoot_other(*cell)
        };
        assert_ne!(
            r.cells[0].hit,
            HitKind::Miss,
            "第 {} 发 {cell} 不应打空",
            i + 1
        );
        // 报告里的 attacker / defender 随出手方变化，这里统一换算成 (side1, side0)
        let (s1, s0) = if *is_first {
            (r.attacker_score_after, r.defender_score_after)
        } else {
            (r.defender_score_after, r.attacker_score_after)
        };
        assert_eq!(
            (s1, s0),
            expect[i],
            "第 {} 发 {cell} 之后的 (side1, side0) 积分",
            i + 1
        );
    }
    assert_eq!(d.g.turn(), 1, "走完后轮到先手方");
    assert_eq!(d.g.side(1).unwrap().score, 90);
    assert_eq!(d.g.side(0).unwrap().score, 96);
    assert!(d.g.side(0).unwrap().planes[0].destroyed);
    assert!(d.g.side(0).unwrap().planes[1].destroyed);
    assert!(!d.g.side(0).unwrap().planes[2].destroyed);
    assert_eq!(d.actions, 10);
    d
}

#[test]
fn cannon_3x3_kills_remaining_plane_and_ends_game() {
    let mut d = driver_at_90();
    let center = p(5, 2);
    // 预览：3×3 共 9 格都可打
    assert_eq!(d.g.cannon_targets(0, center).unwrap().len(), 9);

    let r = d.cannon_first(center);
    assert_eq!(r.weapon, Weapon::Cannon);
    assert_eq!(r.target, center);
    assert_eq!(d.actions, 11);

    // (4,1) 尾翼轻伤 → C 机体值 2；(4,2) 机身重伤 → 归零击毁；随后对方 3 架全毁 → 立即结束，剩余格不再结算
    assert_eq!(r.cells.len(), 2);
    assert_cell(
        &r.cells[0],
        p(4, 1),
        HitKind::Light,
        Mark::Light,
        false,
        None,
        (5, 2),
    );
    assert_cell(
        &r.cells[1],
        p(4, 2),
        HitKind::Destroyed,
        Mark::Heavy,
        false,
        Some(C),
        (20, 10),
    );
    assert_eq!(r.revealed, vec![C]);
    // 扣 90，再计入大招期间的得分：90 − 90 + 5 + 20 = 25；
    // 对方 96 + 2 + 10 = 108 → 封顶 99
    assert_eq!(r.attacker_score_after, 25);
    assert_eq!(r.defender_score_after, 99);
    assert_eq!(r.winner, Some(1));
    assert_eq!(r.phase, Phase::Finished);
    assert_eq!(r.next_turn, None);
    assert_eq!(d.g.winner(), Some(1));
    assert_eq!(d.g.phase(), Phase::Finished);
    assert_eq!(d.g.actions(), 11);

    let s0 = d.g.side(0).unwrap();
    assert!(s0.planes.iter().all(|p| p.destroyed));
    // 被击毁飞机显露：机头补 X，未结算的格保持空印记但不可再打
    assert_eq!(s0.marks[p(7, 2).idx()], Mark::Destroyed);
    assert_eq!(
        s0.marks[p(4, 3).idx()],
        Mark::Unknown,
        "已显露的格不能被误写成空弹 ?"
    );
    assert!(s0.resolved[p(4, 3).idx()]);
    assert!(s0.resolved[p(6, 1).idx()]);
    // 结算在击毁后立即停止：3×3 内其余空格没有被翻成 ?（(5,1) 在行 5 列 1，属 3×3 范围）
    assert_eq!(s0.marks[p(5, 1).idx()], Mark::Unknown);
    assert!(!s0.resolved[p(5, 1).idx()]);
    // 3×3 以外的格不受影响
    assert_eq!(s0.marks[p(9, 9).idx()], Mark::Unknown);

    // 对局结束后一切开炮都被拒绝
    assert_eq!(d.g.fire(0, p(9, 9), Weapon::Ammo), Err(GameError::GameOver));
    assert_eq!(
        d.g.fire(1, p(9, 9), Weapon::Cannon),
        Err(GameError::GameOver)
    );
}

#[test]
fn cannon_on_empty_area_costs_90_and_does_not_end_turn_early() {
    let mut d = driver_at_90();
    let r = d.cannon_first(p(8, 8));
    // 3×3 全是空格：按行优先顺序结算 9 发空弹
    let cells: Vec<Pos> = r.cells.iter().map(|c| c.cell).collect();
    assert_eq!(
        cells,
        vec![
            p(7, 7),
            p(7, 8),
            p(7, 9),
            p(8, 7),
            p(8, 8),
            p(8, 9),
            p(9, 7),
            p(9, 8),
            p(9, 9),
        ]
    );
    assert!(
        r.cells
            .iter()
            .all(|c| c.hit == HitKind::Miss && c.mark == Mark::Miss)
    );
    assert_eq!(r.attacker_score_after, 0, "90 − 90，空弹不加分");
    assert_eq!(r.defender_score_after, 96);
    assert_eq!(r.winner, None);
    assert_eq!(r.next_turn, Some(0), "使用人间大炮消耗本回合，轮到对手");
    assert_eq!(d.g.phase(), Phase::Playing);
    for c in &cells {
        assert!(d.g.side(0).unwrap().resolved[c.idx()]);
        assert_eq!(d.g.side(0).unwrap().marks[c.idx()], Mark::Miss);
    }

    // 对手走一步（打空），把回合交还先手方；此时只剩 0 分，大招点不亮
    let rep = d.shoot_other(p(9, 9));
    assert_eq!(rep.cells[0].hit, HitKind::Miss);
    assert_eq!(d.g.turn(), 1);
    assert_eq!(d.g.side(1).unwrap().score, 0);
    let before = format!("{:?}", d.g);
    assert_eq!(
        d.g.fire(1, p(0, 0), Weapon::Cannon),
        Err(GameError::NotEnoughScore { have: 0, need: 90 })
    );
    assert_eq!(format!("{:?}", d.g), before, "失败的大炮不改变任何状态");
    assert_eq!(d.g.turn(), 1);
    assert_eq!(d.g.actions(), 12);
}

#[test]
fn cannon_skips_cells_already_shot_or_revealed() {
    let mut d = driver_at_90();
    // A、B 已整机显露（共 20 格已结算）；以 (2,2) 为中心：3×3 内 A 的 9 格中 7 格已结算，只剩两个空格 (2,1) (2,3)
    let targets = d.g.cannon_targets(0, p(2, 2)).unwrap();
    assert_eq!(targets, vec![p(2, 1), p(2, 3)]);
    let r = d.cannon_first(p(2, 2));
    assert_eq!(r.cells.len(), 2);
    assert!(r.cells.iter().all(|c| c.hit == HitKind::Miss));
    assert_eq!(r.attacker_score_after, 0);
    assert_eq!(r.winner, None);
    // 已显露飞机的印记没有被覆盖
    assert_eq!(d.g.side(0).unwrap().marks[p(2, 2).idx()], Mark::Unknown);
    assert_eq!(d.g.side(0).unwrap().marks[p(0, 2).idx()], Mark::Destroyed);
    assert_eq!(d.g.side(0).unwrap().marks[p(1, 2).idx()], Mark::Unknown);
    // 中心格 (2,2) 本身已结算也没关系：只要 3×3 里还有没打过的格就能发射
    assert_eq!(d.g.side(0).unwrap().marks[p(2, 1).idx()], Mark::Miss);
    assert_eq!(d.g.side(0).unwrap().marks[p(2, 3).idx()], Mark::Miss);
}

// ============================================================ 公开视野

#[test]
fn observation_contains_only_public_information() {
    let mut d = Driver::new(Ruleset::Structural, 1);
    // 开局：什么也没打
    let obs = d.g.observation(1).unwrap();
    assert_eq!(obs.me, 1);
    assert!(obs.my_turn());
    assert!(!obs.can_cannon());
    assert_eq!(obs.enemy_destroyed(), 0);
    assert_eq!(obs.my_planes.len(), 3);
    assert_eq!(obs.my_planes[0].placement, A);
    assert_eq!(obs.my_planes[0].hp, 3);
    assert!(obs.enemy_marks.iter().all(|m| *m == Mark::Unknown));
    assert!(obs.enemy_revealed.is_empty());
    assert!(obs.enemy_resolved.iter().all(|r| !*r));
    assert_eq!(obs.my_score, 0);
    assert_eq!(obs.enemy_score, 0);

    // 打一发机翼
    d.shoot_first(p(1, 0));
    let obs = d.g.observation(1).unwrap();
    assert_eq!(obs.enemy_marks[p(1, 0).idx()], Mark::Light);
    assert_eq!(obs.enemy_marks[p(0, 2).idx()], Mark::Unknown);
    assert!(obs.enemy_resolved[p(1, 0).idx()]);
    assert_eq!(obs.my_score, 5);
    assert_eq!(obs.enemy_score, 2);
    assert!(!obs.my_turn(), "打完后轮到对手");
    assert_eq!(obs.enemy_destroyed(), 0);

    // 序列化结果里不存在任何“对方飞机落位 / 机体值”的字段
    let json = serde_json::to_string(&obs).unwrap();
    for forbidden in ["enemy_planes", "enemy_hp", "enemy_layout", "enemy_secret"] {
        assert!(!json.contains(forbidden), "视野泄露了 {forbidden}: {json}");
    }
    for allowed in [
        "enemy_marks",
        "enemy_revealed",
        "enemy_resolved",
        "my_planes",
    ] {
        assert!(json.contains(allowed), "视野缺少 {allowed}");
    }

    // 对方（side 0）的视野同理：它看不到 side 1 的布局
    let obs0 = d.g.observation(0).unwrap();
    assert!(obs0.enemy_revealed.is_empty());
    assert_eq!(obs0.my_planes[0].placement, A);
    assert!(obs0.my_turn());
}

// ============================================================ 随机布局、骰子、单元序列化

#[test]
fn random_layouts_are_legal_and_non_overlapping() {
    let mut rng = SplitMix64::new(20261231);
    for _ in 0..200 {
        let layout = random_layout(&mut rng);
        assert_eq!(layout_cell_count(&layout), 30, "三架 10 格互不重叠");
        let mut g = Game::new(Ruleset::Structural);
        for pl in layout {
            assert!(pl.in_bounds());
            g.place(0, pl).unwrap();
        }
        g.seal(0).unwrap();
        assert_eq!(g.side(0).unwrap().planes.len(), 3);
    }
}

#[test]
fn dice_are_d6_and_ties_are_possible() {
    let mut rng = SplitMix64::new(7);
    let mut seen = [[false; 7]; 2];
    let mut ties = 0;
    for _ in 0..3000 {
        let (a, b) = roll_dice(&mut rng);
        assert!((1..=6).contains(&a) && (1..=6).contains(&b));
        seen[0][a as usize] = true;
        seen[1][b as usize] = true;
        if a == b {
            ties += 1;
        }
    }
    assert!(seen[0][1..].iter().all(|&x| x) && seen[1][1..].iter().all(|&x| x));
    assert!(ties > 300, "3000 次掷骰应出现约 500 次平手，实际 {ties}");
}

#[test]
fn wire_enum_spellings_are_stable() {
    // 这些拼写会进入联机协议（gws.v1 / gws-lobby.v1），改动即协议破坏性变更
    assert_eq!(
        serde_json::to_string(&Mark::Unknown).unwrap(),
        "\"unknown\""
    );
    assert_eq!(serde_json::to_string(&Mark::Miss).unwrap(), "\"miss\"");
    assert_eq!(serde_json::to_string(&Mark::Light).unwrap(), "\"light\"");
    assert_eq!(serde_json::to_string(&Mark::Heavy).unwrap(), "\"heavy\"");
    assert_eq!(
        serde_json::to_string(&Mark::Destroyed).unwrap(),
        "\"destroyed\""
    );
    assert_eq!(
        serde_json::to_string(&Ruleset::Structural).unwrap(),
        "\"structural\""
    );
    assert_eq!(
        serde_json::to_string(&Ruleset::Classic).unwrap(),
        "\"classic\""
    );
    assert_eq!(
        serde_json::to_string(&Phase::Deploying).unwrap(),
        "\"deploying\""
    );
    assert_eq!(
        serde_json::to_string(&Phase::Rolling).unwrap(),
        "\"rolling\""
    );
    assert_eq!(
        serde_json::to_string(&Phase::Playing).unwrap(),
        "\"playing\""
    );
    assert_eq!(
        serde_json::to_string(&Phase::Finished).unwrap(),
        "\"finished\""
    );
    assert_eq!(serde_json::to_string(&Weapon::Ammo).unwrap(), "\"ammo\"");
    assert_eq!(
        serde_json::to_string(&Weapon::Cannon).unwrap(),
        "\"cannon\""
    );
    assert_eq!(serde_json::to_string(&HitKind::Light).unwrap(), "\"light\"");
    assert_eq!(serde_json::to_string(&Dir::Up).unwrap(), "\"up\"");
    assert_eq!(
        serde_json::to_string(&Part::Fuselage).unwrap(),
        "\"fuselage\""
    );
    let pl = Placement::new(Dir::Right, p(4, 6));
    let json = serde_json::to_string(&pl).unwrap();
    assert_eq!(json, r#"{"dir":"right","nose":{"r":4,"c":6}}"#);
    assert_eq!(serde_json::from_str::<Placement>(&json).unwrap(), pl);
}
