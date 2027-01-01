//! 固定种子机器人模拟：用于校准积分门槛、检查先手胜率与验证“机器人不作弊”。
//!
//! 所有机器人策略只接收 [`Observation`]（公开视野），拿不到对方未击毁飞机的落位与机体值。

use crate::game::{
    GAIN_DESTROY, GAIN_HEAVY, GAIN_LIGHT, Game, HitKind, Mark, Observation, PLANES_PER_SIDE, Phase,
    Ruleset, ShotReport, Tuning, Weapon, roll_dice,
};
use crate::plane::{Part, Placement};
use crate::pos::Pos;
use crate::rng::{Rng, SplitMix64};
use serde::{Deserialize, Serialize};

/// 机器人难度 / 风格。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BotKind {
    /// 简单（盲射）：在所有还没打过的格子里随机选。
    Blind,
    /// 普通（追打）：命中轻伤 / 重伤后，优先打它周围 8 格；没得追再随机。
    Chase,
    /// 困难（算格）：只根据公开印记，枚举与线索一致的剩余飞机摆法，
    /// 选“期望收益（机头秒杀 / 机身重伤 / 机翼尾翼轻伤）”最高的格。
    Sharp,
}

/// 机器人本回合的行动。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub target: Pos,
    pub weapon: Weapon,
}

/// 校准用机器人。`use_cannon` 为真时，积分一到 50 就会在下一次行动放大招。
#[derive(Clone, Debug)]
pub struct Bot {
    kind: BotKind,
    use_cannon: bool,
    /// 追打候选格（上一次有效命中周围尚未打过的格子）。
    hot: Vec<Pos>,
}

impl Bot {
    pub fn new(kind: BotKind, use_cannon: bool) -> Self {
        Bot {
            kind,
            use_cannon,
            hot: Vec::new(),
        }
    }

    /// 只根据公开视野选行动。未轮到自己时返回 `None`。
    pub fn choose<R: Rng>(&mut self, obs: &Observation, rng: &mut R) -> Option<Action> {
        if !obs.my_turn() {
            return None;
        }
        let unresolved: Vec<Pos> = (0..obs.enemy_resolved.len())
            .filter(|&i| !obs.enemy_resolved[i])
            .filter_map(Pos::from_idx)
            .collect();
        if unresolved.is_empty() {
            return None;
        }

        // 追击候选：只保留还没打过的格
        self.hot
            .retain(|p| p.in_bounds() && !obs.enemy_resolved[p.idx()]);

        if self.use_cannon && obs.can_cannon() {
            let center = if self.kind == BotKind::Sharp {
                let scores = sharp_scores(obs);
                pick_best_cannon_center(&scores, &unresolved, obs, rng)
                    .unwrap_or_else(|| *rng.pick(&unresolved))
            } else if !self.hot.is_empty() {
                *rng.pick(&self.hot)
            } else {
                *rng.pick(&unresolved)
            };
            self.hot.clear();
            return Some(Action {
                target: center,
                weapon: Weapon::Cannon,
            });
        }

        let target = match self.kind {
            BotKind::Sharp => {
                let scores = sharp_scores(obs);
                pick_best_cell(&scores, &unresolved, rng).unwrap_or_else(|| *rng.pick(&unresolved))
            }
            BotKind::Chase if !self.hot.is_empty() => *rng.pick(&self.hot),
            _ => *rng.pick(&unresolved),
        };
        Some(Action {
            target,
            weapon: Weapon::Ammo,
        })
    }

    /// 看完自己的射击结果后更新追打候选（只看公开结果）。
    pub fn on_result(&mut self, report: &ShotReport) {
        let mut damaged: Vec<Pos> = Vec::new();
        for c in &report.cells {
            if matches!(c.hit, HitKind::Light | HitKind::Heavy) {
                damaged.push(c.cell);
            }
        }
        if damaged.is_empty() {
            // 打空了：继续按原来的候选格追（如有），不做额外推断
            return;
        }
        let mut next: Vec<Pos> = Vec::new();
        for center in damaged {
            for n in center.neighbors8() {
                if !next.contains(&n) {
                    next.push(n);
                }
            }
        }
        // 去掉本次已经结算掉的格
        next.retain(|n| !report.cells.iter().any(|c| c.cell == *n));
        self.hot = next;
    }
}

/// 困难机器人估值：站在攻击方视角，打中某部位的“期望得分”。
///
/// 直接用正式计分表里命中方的战功（轻伤 5 / 重伤 10 / 击毁 20），再给“打爆一架”加一点
/// 战略权重 [`KILL_WEIGHT`]（少一架就少 10 格要排查、也少一次反击机会）。
fn part_value(part: Part) -> f64 {
    match part {
        Part::Nose => GAIN_DESTROY.0 as f64 + KILL_WEIGHT,
        Part::Fuselage => GAIN_HEAVY.0 as f64,
        Part::Wing | Part::Tail => GAIN_LIGHT.0 as f64,
    }
}

/// “打爆一架”的额外战略权重（折合分数）。
const KILL_WEIGHT: f64 = 4.0;

/// 一架候选飞机：落位 + 预计算的掩码 / 格子 / 部位 / 覆盖了哪些线索。
struct Candidate {
    mask: u128,
    cells: [Pos; 10],
    parts: [Part; 10],
    /// 位图：第 `ci` 位 = 本候选盖住了第 `ci` 条 `!` / `O` 线索。
    clue_cov: u128,
}

/// 枚举“用至多 `k` 架互不重叠的候选覆盖全部线索”的所有极小组合。
///
/// 每次取第一条还没覆盖的线索，只枚举能盖住它的候选 → 同一组候选只会被枚举一次。
/// 线索被覆盖完后剩下的空位交给“不负责线索的自由飞机”，按组合数 `C(n_free, r)` 加权。
/// 不精确统计自由飞机之间的互不重叠，对机器人选格足够。
struct CoverSearch<'a> {
    cands: &'a [Candidate],
    covering: &'a [Vec<usize>],
    all: u128,
    k: usize,
    /// 所有覆盖方案的权重和。
    leaves_w: f64,
    /// 每个候选“作为线索覆盖机”出现的权重和。
    mass: Vec<f64>,
    /// 加权后的自由飞机架次（= Σ 方案权重 × 剩余空位数）。
    free_planes: f64,
}

impl CoverSearch<'_> {
    fn run(&mut self, chosen: &mut Vec<usize>, used: u128, covered: u128) {
        if covered == self.all {
            let r = self.k.saturating_sub(chosen.len());
            let w = if r == 0 {
                1.0
            } else {
                let n_free = self
                    .cands
                    .iter()
                    .filter(|c| c.mask & used == 0 && c.clue_cov == 0)
                    .count() as f64;
                let mut comb = 1.0f64;
                for j in 0..r {
                    comb *= (n_free - j as f64).max(0.0) / (j as f64 + 1.0);
                }
                comb.max(1.0)
            };
            self.leaves_w += w;
            for &ci in chosen.iter() {
                self.mass[ci] += w;
            }
            self.free_planes += w * r as f64;
            return;
        }
        if chosen.len() >= self.k {
            return;
        }
        let first = (!covered & self.all).trailing_zeros() as usize;
        for &ci in &self.covering[first] {
            let c = &self.cands[ci];
            if c.mask & used != 0 {
                continue;
            }
            chosen.push(ci);
            self.run(chosen, used | c.mask, covered | c.clue_cov);
            chosen.pop();
        }
    }
}

/// 困难（算格）机器人对对方 100 格的期望得分表（只读公开视野 [`Observation`]）。
///
/// 做法（近似贝叶斯）：
/// 1. 枚举全部 168 种合法摆法，留下“可能是对方某一架**未击毁**飞机”的候选：
///    不能盖住已开过炮的空格 / 已击毁飞机 / 已显露的整机；被 `!` 打中的格必须是机翼或尾翼，
///    被 `O` 打中的格必须是机身（都是公开印记，不读取任何隐藏布局）。
/// 2. 枚举能把所有还没被显露整机“认领”的 `!` / `O` 线索盖住的极小候选组合（最多
///    `3 - 已击毁架数` 架、互不重叠），剩下的空位按组合数折算成“没挨过打的自由飞机”。
///    每个完整摆法的权重相同 → 得到每个候选“是一家活飞机”的期望次数（合计 = 剩余架数）。
/// 3. 每格的期望得分 = Σ 候选权重 × 该候选在此格的部位分值。
///
/// 返回长度 100 的表；已结算（不能再打）的格与不可能有飞机的格为 0。
pub fn sharp_scores(obs: &Observation) -> [f64; 100] {
    let marks: [Mark; 100] =
        std::array::from_fn(|i| obs.enemy_marks.get(i).copied().unwrap_or(Mark::Unknown));
    let resolved: [bool; 100] = std::array::from_fn(|i| {
        obs.enemy_resolved.get(i).copied().unwrap_or(false)
    });
    let mut revealed_mask = 0u128;
    for pl in &obs.enemy_revealed {
        revealed_mask |= pl.mask();
    }

    // 活飞机不能碰的格：已显露整机 / 打空 / 已击毁机头 / 开过炮但没留下“命中某部位”的格
    // （最后一种是已击毁飞机的未命中格：resolved 为真、印记仍是 Unknown）。
    let blocked = |i: usize| -> bool {
        revealed_mask & (1u128 << i) != 0
            || matches!(marks[i], Mark::Miss | Mark::Destroyed)
            || (resolved[i] && !matches!(marks[i], Mark::Light | Mark::Heavy))
    };

    let mut cands: Vec<Candidate> = Vec::with_capacity(168);
    for pl in Placement::all() {
        let cells = pl.cells();
        let parts = pl.cell_parts();
        let mut ok = true;
        for k in 0..10 {
            let i = cells[k].idx();
            if blocked(i) {
                ok = false;
                break;
            }
            let fits = match marks[i] {
                Mark::Light => matches!(parts[k], Part::Wing | Part::Tail),
                Mark::Heavy => parts[k] == Part::Fuselage,
                _ => true,
            };
            if !fits {
                ok = false;
                break;
            }
        }
        if ok {
            cands.push(Candidate {
                mask: pl.mask(),
                cells,
                parts,
                clue_cov: 0,
            });
        }
    }

    let mut scores = [0f64; 100];
    if cands.is_empty() {
        return scores;
    }

    // 还没被显露整机“认领”的 ! / O 线索：必须由活飞机以对应部位覆盖。
    let clues: Vec<usize> = (0..100)
        .filter(|&i| {
            matches!(marks[i], Mark::Light | Mark::Heavy) && revealed_mask & (1u128 << i) == 0
        })
        .collect();
    for c in &mut cands {
        let mut cov = 0u128;
        for (ci, &q) in clues.iter().enumerate() {
            if c.mask & (1u128 << q) != 0 {
                cov |= 1u128 << ci;
            }
        }
        c.clue_cov = cov;
    }
    let all: u128 = if clues.len() >= 128 {
        !0u128
    } else if clues.is_empty() {
        0
    } else {
        (1u128 << clues.len()) - 1
    };
    let covering: Vec<Vec<usize>> = (0..clues.len())
        .map(|ci| {
            (0..cands.len())
                .filter(|&i| cands[i].clue_cov & (1u128 << ci) != 0)
                .collect()
        })
        .collect();

    let alive = PLANES_PER_SIDE
        .saturating_sub(obs.enemy_revealed.len())
        .max(1);
    let n = cands.len();
    let mut w = vec![0.0f64; n];
    let mut search = CoverSearch {
        cands: &cands,
        covering: &covering,
        all,
        k: alive,
        leaves_w: 0.0,
        mass: vec![0.0; n],
        free_planes: 0.0,
    };
    search.run(&mut Vec::new(), 0, 0);

    if search.leaves_w <= 0.0 {
        // 线索与任何候选组合都对不上（理论上不该出现）：退化为均匀分布。
        w.fill(alive as f64 / n as f64);
    } else {
        let clue_free = (0..n).filter(|&i| cands[i].clue_cov == 0).count();
        let bg_per = if clue_free > 0 {
            search.free_planes / clue_free as f64
        } else {
            0.0
        };
        for i in 0..n {
            let mass = search.mass[i] + if cands[i].clue_cov == 0 { bg_per } else { 0.0 };
            w[i] = mass / search.leaves_w;
        }
    }

    for (c, &wt) in cands.iter().zip(&w) {
        if wt <= 0.0 {
            continue;
        }
        for k in 0..10 {
            let i = c.cells[k].idx();
            if resolved[i] {
                continue;
            }
            scores[i] += wt * part_value(c.parts[k]);
        }
    }
    scores
}

/// 在候选池里选期望得分最高的格；并列时用 `rng` 公平随机（避免总打左上角）。
fn pick_best_cell<R: Rng>(scores: &[f64; 100], pool: &[Pos], rng: &mut R) -> Option<Pos> {
    let mut best = f64::NEG_INFINITY;
    let mut top: Vec<Pos> = Vec::new();
    for &p in pool {
        let v = scores[p.idx()];
        if v > best + 1e-9 {
            best = v;
            top.clear();
            top.push(p);
        } else if (v - best).abs() <= 1e-9 {
            top.push(p);
        }
    }
    if top.is_empty() {
        None
    } else {
        Some(*rng.pick(&top))
    }
}

/// 人间大炮：在可打的中心格里选 3×3 窗口期望得分合计最高的（并列随机）。
fn pick_best_cannon_center<R: Rng>(
    scores: &[f64; 100],
    pool: &[Pos],
    obs: &Observation,
    rng: &mut R,
) -> Option<Pos> {
    let resolved: [bool; 100] = std::array::from_fn(|i| {
        obs.enemy_resolved.get(i).copied().unwrap_or(false)
    });
    let window = |center: Pos| -> f64 {
        let mut sum = 0.0;
        for dr in -1i32..=1 {
            for dc in -1i32..=1 {
                let r = center.r as i32 + dr;
                let c = center.c as i32 + dc;
                if (0..10).contains(&r) && (0..10).contains(&c) {
                    let p = Pos::new(r as u8, c as u8);
                    if !resolved[p.idx()] {
                        sum += scores[p.idx()];
                    }
                }
            }
        }
        sum
    };
    let mut best = f64::NEG_INFINITY;
    let mut top: Vec<Pos> = Vec::new();
    for &p in pool {
        let v = window(p);
        if v > best + 1e-9 {
            best = v;
            top.clear();
            top.push(p);
        } else if (v - best).abs() <= 1e-9 {
            top.push(p);
        }
    }
    if top.is_empty() {
        None
    } else {
        Some(*rng.pick(&top))
    }
}

/// 模拟配置。
#[derive(Clone, Debug)]
pub struct SimConfig {
    pub rules: Ruleset,
    pub kinds: [BotKind; 2],
    /// 是否允许机器人使用人间大炮。
    pub cannon: bool,
    /// 平衡旋钮（门槛、形状、大招是否计分）；默认即设计方案 v0.4。
    pub tuning: Tuning,
}

/// 一局模拟的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameOutcome {
    pub first: u8,
    pub winner: u8,
    /// 双方合计行动次数（普通弹与人间大炮各算 1 次）。
    pub actions: u32,
    /// 双方各自发射人间大炮的次数。
    pub cannon_fires: [u32; 2],
}

/// 完整跑一局机器人对局（布阵、掷骰、轮流行动全部走正式规则与校验）。
pub fn play_game(seed: u64, cfg: &SimConfig) -> GameOutcome {
    let mut setup_rng = SplitMix64::new(seed ^ 0xA5A5_5A5A_1234_5678);
    let mut dice_rng = SplitMix64::new(seed ^ 0x0F0F_F0F0_9E37_79B9);
    let mut bot_rngs = [
        SplitMix64::new(seed ^ 0x1111_2222_3333_4444),
        SplitMix64::new(seed ^ 0x5555_6666_7777_8888),
    ];

    let mut game = Game::new_tuned(cfg.rules, cfg.tuning);
    for side in 0..2u8 {
        for pl in crate::game::random_layout(&mut setup_rng) {
            game.place(side, pl).expect("随机布局必须合法");
        }
        game.seal(side).expect("三架飞机齐备");
    }
    game.begin_roll().expect("准备倒计时结束后进入掷骰");

    loop {
        let (a, b) = roll_dice(&mut dice_rng);
        if game.apply_dice(a, b).expect("掷骰阶段合法").is_some() {
            break;
        }
    }
    let first = game.first_player().expect("已确定先手");

    let mut bots = [
        Bot::new(cfg.kinds[0], cfg.cannon),
        Bot::new(cfg.kinds[1], cfg.cannon),
    ];
    let mut cannon_fires = [0u32; 2];
    let mut guard = 0u32;

    while game.phase() == Phase::Playing {
        guard += 1;
        assert!(guard < 10_000, "对局未结束，疑似死循环（seed={seed}）");
        let side = game.turn();
        let obs = game.observation(side).expect("阵营合法");
        let action = bots[side as usize]
            .choose(&obs, &mut bot_rngs[side as usize])
            .expect("行动方必有可选格");
        let report = game
            .fire(side, action.target, action.weapon)
            .expect("机器人按公开规则行动必须合法");
        if action.weapon == Weapon::Cannon {
            cannon_fires[side as usize] += 1;
        }
        bots[side as usize].on_result(&report);
    }

    GameOutcome {
        first,
        winner: game.winner().expect("对局结束必有胜者"),
        actions: game.actions(),
        cannon_fires,
    }
}

/// 批量模拟的汇总统计。
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub games: u32,
    /// 先手方获胜的局数。
    pub first_wins: u32,
    pub total_actions: u64,
    pub min_actions: u32,
    pub max_actions: u32,
    pub total_cannon: u64,
    /// 至少放出一次人间大炮的局数。
    pub games_with_cannon: u32,
}

impl Stats {
    pub fn first_win_rate(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            self.first_wins as f64 / self.games as f64
        }
    }

    pub fn avg_actions(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            self.total_actions as f64 / self.games as f64
        }
    }

    /// 平均每局发射人间大炮的次数（双方合计）。
    pub fn cannon_per_game(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            self.total_cannon as f64 / self.games as f64
        }
    }
}

/// 跑 `games` 局并汇总。相同 `base_seed` 与配置的结果完全可复现。
pub fn simulate(games: u32, base_seed: u64, cfg: &SimConfig) -> Stats {
    let mut stats = Stats {
        min_actions: u32::MAX,
        ..Stats::default()
    };
    for i in 0..games {
        let out = play_game(
            base_seed
                .wrapping_add(i as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15),
            cfg,
        );
        stats.games += 1;
        if out.winner == out.first {
            stats.first_wins += 1;
        }
        stats.total_actions += out.actions as u64;
        stats.min_actions = stats.min_actions.min(out.actions);
        stats.max_actions = stats.max_actions.max(out.actions);
        let c = out.cannon_fires[0] + out.cannon_fires[1];
        stats.total_cannon += c as u64;
        if c > 0 {
            stats.games_with_cannon += 1;
        }
    }
    if stats.games == 0 {
        stats.min_actions = 0;
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(rules: Ruleset, kinds: [BotKind; 2], cannon: bool) -> SimConfig {
        SimConfig {
            rules,
            kinds,
            cannon,
            tuning: Tuning::default(),
        }
    }

    #[test]
    fn same_seed_same_game() {
        let c = cfg(Ruleset::Structural, [BotKind::Chase, BotKind::Chase], true);
        assert_eq!(play_game(2026, &c), play_game(2026, &c));
    }

    #[test]
    fn games_are_symmetric_over_many_seeds() {
        // 镜像对局：先手胜率应接近 50%，不能一边倒
        let c = cfg(Ruleset::Structural, [BotKind::Blind, BotKind::Blind], false);
        let s = simulate(600, 1, &c);
        let rate = s.first_win_rate();
        assert!((0.42..=0.58).contains(&rate), "先手胜率偏离过大：{rate:.3}");
    }

    fn blank_observation(rules: Ruleset) -> Observation {
        let tuning = Tuning::for_ruleset(rules);
        Observation {
            rules,
            me: 0,
            phase: Phase::Playing,
            turn: 0,
            winner: None,
            my_planes: Vec::new(),
            my_score: 0,
            enemy_score: 0,
            enemy_marks: vec![Mark::Unknown; 100],
            enemy_resolved: vec![false; 100],
            enemy_revealed: Vec::new(),
            cannon_cost: tuning.cannon_cost,
            score_cap: tuning.score_cap,
        }
    }

    #[test]
    fn sharp_picks_the_nose_when_clues_pin_one_plane() {
        // 对方的 9 格（除机头）都被打中过：! / O 把这一架的形状与朝向完全钉死，
        // 唯一与线索一致、且能把机头留在未打格里的摆法 → 机头必是期望最高的格。
        let pl = Placement::new(crate::plane::Dir::Up, Pos::new(3, 4));
        let mut obs = blank_observation(Ruleset::Structural);
        for (cell, part) in pl.cells().into_iter().zip(pl.cell_parts()) {
            if part == Part::Nose {
                continue;
            }
            let i = cell.idx();
            obs.enemy_marks[i] = match part {
                Part::Fuselage => Mark::Heavy,
                _ => Mark::Light,
            };
            obs.enemy_resolved[i] = true;
        }
        let scores = sharp_scores(&obs);
        let nose = pl.nose.idx();
        for i in 0..100 {
            if i == nose || obs.enemy_resolved[i] {
                continue;
            }
            assert!(
                scores[nose] > scores[i] + 1.0,
                "机头格期望 {} 应明显高于格 {i} 的 {}",
                scores[nose],
                scores[i]
            );
        }
        // 已结算格不再给分
        for (cell, _) in pl
            .cells()
            .into_iter()
            .zip(pl.cell_parts())
            .filter(|(_, p)| *p != Part::Nose)
        {
            assert_eq!(scores[cell.idx()], 0.0);
        }

        let mut bot = Bot::new(BotKind::Sharp, true);
        let mut rng = SplitMix64::new(9);
        let action = bot.choose(&obs, &mut rng).expect("还有可打的格");
        assert_eq!(action.target, pl.nose);
        assert_eq!(action.weapon, Weapon::Ammo);
    }

    #[test]
    fn sharp_scores_are_deterministic_and_positive_without_clues() {
        let obs = blank_observation(Ruleset::Structural);
        let a = sharp_scores(&obs);
        let b = sharp_scores(&obs);
        assert_eq!(a, b);
        // 无线索时每格都可能藏着机头/机身/机翼尾翼，期望得分都非负且不超过单机机头分值
        let max_part = part_value(Part::Nose);
        for (i, &v) in a.iter().enumerate() {
            assert!(v >= 0.0, "格 {i} 的期望得分不应为负");
            assert!(v <= max_part + 1e-9, "格 {i} 的期望得分 {v} 超过单机机头分值");
        }
        // “士”字外接框的四个角永远是空的 → 棋盘四角不可能有飞机，期望恒为 0
        for corner in [
            Pos::new(0, 0),
            Pos::new(0, 9),
            Pos::new(9, 0),
            Pos::new(9, 9),
        ] {
            assert_eq!(a[corner.idx()], 0.0, "角落 {corner:?} 不应被任何摆法覆盖");
        }
        // 中心格既可能藏着机头也可能被大面积机翼覆盖，期望应明显大于 0
        assert!(a[Pos::new(4, 4).idx()] > 0.0);
    }

    #[test]
    fn sharp_cannon_targets_the_hottest_3x3_window() {
        let pl = Placement::new(crate::plane::Dir::Up, Pos::new(3, 4));
        let mut obs = blank_observation(Ruleset::Structural);
        // 用 8 格线索钉住机身/机翼/尾翼，机头留空；再把积分攒够放大招
        for (cell, part) in pl.cells().into_iter().zip(pl.cell_parts()) {
            if part == Part::Nose {
                continue;
            }
            let i = cell.idx();
            obs.enemy_marks[i] = match part {
                Part::Fuselage => Mark::Heavy,
                _ => Mark::Light,
            };
            obs.enemy_resolved[i] = true;
        }
        obs.my_score = obs.cannon_cost;
        let mut bot = Bot::new(BotKind::Sharp, true);
        let mut rng = SplitMix64::new(11);
        let action = bot.choose(&obs, &mut rng).expect("可以放大招");
        assert_eq!(action.weapon, Weapon::Cannon);
        // 机头是唯一高分格，任何包含它的 3×3 窗口都同样好 → 选出的中心必须挨着机头
        assert!(
            action.target.r.abs_diff(pl.nose.r) <= 1 && action.target.c.abs_diff(pl.nose.c) <= 1,
            "大招中心 {:?} 应落在机头 {:?} 周围 3×3 内",
            action.target,
            pl.nose
        );
    }
}
