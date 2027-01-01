//! 机器人模拟的回归护栏：把 v0.5 校准得到的数值结论钉住，防止以后改规则/旋钮时悄悄跑偏。
//!
//! 这些是固定种子的机器人对局统计，**不是玩家数据**；只用于检查：
//! 1. 镜像对局先手胜率落在 45%–55% 的目标区间内；
//! 2. 默认门槛下人间大炮是“偶尔出现的大招”（约 0.3–0.9 次/局、两三成到六成的对局能放出），
//!    而不是家常便饭（v0.4 门槛 50 时是 1.9 次/局、99.8% 的对局都能放出）；
//! 3. 盲射机器人的平均行动数与设计文档的估算（约 22–23 发/方）一致；
//! 4. 相同种子结果完全可复现。

use gws_core::sim::{BotKind, SimConfig, Stats, play_game, simulate};
use gws_core::{Ruleset, Tuning};

fn cfg(rules: Ruleset, kind: BotKind, cannon: bool) -> SimConfig {
    SimConfig {
        rules,
        kinds: [kind, kind],
        cannon,
        tuning: Tuning::for_ruleset(rules),
    }
}

fn assert_first_player_fair(s: &Stats, what: &str) {
    let rate = s.first_win_rate();
    assert!(
        (0.42..=0.58).contains(&rate),
        "{what}: 先手胜率 {rate:.3} 超出 45%–55% 目标区间（容差后 42%–58%）"
    );
}

#[test]
fn structural_default_games_are_balanced_without_cannon() {
    // 盲射：完全不推理，约 22–23 发/方（合计约 45 次行动）
    let blind = simulate(
        600,
        2026_1231,
        &cfg(Ruleset::Structural, BotKind::Blind, false),
    );
    assert_first_player_fair(&blind, "结构损伤制·盲射·无大招");
    assert_eq!(blind.total_cannon, 0);
    assert!(
        (40.0..=53.0).contains(&blind.avg_actions()),
        "盲射平均行动数 {} 与设计估算（约 45 次）偏离过大",
        blind.avg_actions()
    );
    assert!(blind.max_actions < 200, "不应出现近似死循环的超长对局");

    // 追打：比盲射更快结束
    let chase = simulate(
        600,
        2026_1231,
        &cfg(Ruleset::Structural, BotKind::Chase, false),
    );
    assert_first_player_fair(&chase, "结构损伤制·追打·无大招");
    assert!(
        chase.avg_actions() < blind.avg_actions(),
        "追打（{:.2}）应比盲射（{:.2}）更快结束",
        chase.avg_actions(),
        blind.avg_actions()
    );
    assert!(
        (31.0..=46.0).contains(&chase.avg_actions()),
        "追打平均行动数 {} 偏离预期（约 38 次）",
        chase.avg_actions()
    );
}

#[test]
fn structural_cannon_is_special_not_routine() {
    for (kind, label) in [(BotKind::Blind, "盲射"), (BotKind::Chase, "追打")] {
        let base = simulate(600, 2026_1231, &cfg(Ruleset::Structural, kind, false));
        let with_cannon = simulate(600, 2026_1231, &cfg(Ruleset::Structural, kind, true));
        assert_first_player_fair(&with_cannon, &format!("结构损伤制·{label}·有大招"));

        let rate = with_cannon.cannon_per_game();
        let used = with_cannon.games_with_cannon as f64 / with_cannon.games as f64;
        // v0.5 实测：盲射 0.60 次/局（46% 对局）、追打 0.44 次/局（34% 对局）
        assert!(
            (0.25..=0.85).contains(&rate),
            "结构损伤制·{label}：大招 {rate:.2} 次/局，超出“偶尔出现”的预期区间"
        );
        assert!(
            (0.2..=0.62).contains(&used),
            "结构损伤制·{label}：{:.0}% 的对局放出了大招，超出预期区间",
            used * 100.0
        );
        // 大招的存在应缩短对局（一发大招 ≈ 一次 3×3 集中结算）
        assert!(
            with_cannon.avg_actions() <= base.avg_actions(),
            "结构损伤制·{label}：有大招的平均行动数 {:.2} 不应高于无大招的 {:.2}",
            with_cannon.avg_actions(),
            base.avg_actions()
        );
    }
}

#[test]
fn classic_default_threshold_is_calibrated_for_its_faster_scoring() {
    let blind = simulate(400, 2026_1231, &cfg(Ruleset::Classic, BotKind::Blind, true));
    assert_first_player_fair(&blind, "经典制·盲射·有大招");
    // v0.5 实测 0.57 次/局、35% 对局；若沿用 50 分门槛会是 5.7 次/局
    assert!(
        (0.25..=0.95).contains(&blind.cannon_per_game()),
        "经典制·盲射：大招 {:.2} 次/局，超出预期区间（约 0.6）",
        blind.cannon_per_game()
    );
    assert!(
        (0.15..=0.65).contains(&(blind.games_with_cannon as f64 / blind.games as f64)),
        "经典制·盲射：用过大招的对局比例异常"
    );
    // 经典制一局明显比结构损伤制长（要打 30 个命中，且只有机头能击毁）
    assert!(
        (95.0..=135.0).contains(&blind.avg_actions()),
        "经典制·盲射平均行动数 {:.1} 偏离预期（约 115 次）",
        blind.avg_actions()
    );

    let chase = simulate(400, 2026_1231, &cfg(Ruleset::Classic, BotKind::Chase, true));
    assert_first_player_fair(&chase, "经典制·追打·有大招");
    assert!(
        (0.3..=1.0).contains(&chase.cannon_per_game()),
        "经典制·追打：大招 {:.2} 次/局",
        chase.cannon_per_game()
    );
    assert!(
        (65.0..=95.0).contains(&chase.avg_actions()),
        "经典制·追打平均行动数 {:.1}",
        chase.avg_actions()
    );
}

#[test]
fn default_thresholds_differ_by_ruleset_and_old_50_is_too_cheap() {
    assert_eq!(Tuning::for_ruleset(Ruleset::Structural).cannon_cost, 90);
    assert_eq!(Tuning::for_ruleset(Ruleset::Classic).cannon_cost, 190);
    assert!(Tuning::for_ruleset(Ruleset::Classic).score_cap >= 190);
    assert!(
        Tuning::for_ruleset(Ruleset::Classic).score_cap < 380,
        "上限必须放不下两发大招"
    );

    // 旧门槛 50 在结构损伤制下会让大招变成家常便饭：每局 1.5 次以上
    let old = SimConfig {
        rules: Ruleset::Structural,
        kinds: [BotKind::Blind, BotKind::Blind],
        cannon: true,
        tuning: Tuning {
            cannon_cost: 50,
            score_cap: 99,
            ..Tuning::default()
        },
    };
    let s = simulate(300, 2026_1231, &old);
    assert!(
        s.cannon_per_game() > 1.4,
        "旧门槛 50 的实测大招频率 {:.2} 次/局应远高于新门槛",
        s.cannon_per_game()
    );
}

#[test]
fn sharp_bot_deduces_from_public_clues_and_outplays_lower_tiers() {
    fn side0(rules: Ruleset, a: BotKind, b: BotKind, games: u32) -> (f64, f64) {
        let cfg = SimConfig {
            rules,
            kinds: [a, b],
            cannon: true,
            tuning: Tuning::for_ruleset(rules),
        };
        let mut wins = 0u32;
        let mut actions = 0u64;
        for i in 0..games as u64 {
            let seed = 2026_1231u64
                .wrapping_add(i)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let out = play_game(seed, &cfg);
            if out.winner == 0 {
                wins += 1;
            }
            actions += out.actions as u64;
        }
        (wins as f64 / games as f64, actions as f64 / games as f64)
    }

    for rules in [Ruleset::Structural, Ruleset::Classic] {
        // 困难（算格）只凭公开印记推理，应稳定压过简单（盲射）与普通（追打）
        let (vs_blind, _) = side0(rules, BotKind::Sharp, BotKind::Blind, 400);
        assert!(
            vs_blind >= 0.9,
            "{}：算格对盲射胜率仅 {:.1}%，应 ≥ 90%",
            rules.name(),
            vs_blind * 100.0
        );
        let (vs_chase, sharp_actions) = side0(rules, BotKind::Sharp, BotKind::Chase, 400);
        assert!(
            vs_chase >= 0.9,
            "{}：算格对追打胜率仅 {:.1}%，应 ≥ 90%",
            rules.name(),
            vs_chase * 100.0
        );
        // 三档有序：追打也应压过盲射
        let (chase_vs_blind, _) = side0(rules, BotKind::Chase, BotKind::Blind, 400);
        assert!(
            chase_vs_blind > 0.5,
            "{}：追打对盲射胜率 {:.1}% 应高于五五开",
            rules.name(),
            chase_vs_blind * 100.0
        );
        // 算格对局明显更短（约 15–21 次行动就结束）
        let (_, chase_actions) = side0(rules, BotKind::Chase, BotKind::Chase, 200);
        assert!(
            sharp_actions < chase_actions * 0.75 && sharp_actions < 32.0,
            "{}：算格对局平均 {sharp_actions:.1} 次行动，应明显短于追打 {chase_actions:.1}",
            rules.name()
        );

        // 同档镜像：先后手仍大致公平。算格对局极短，先手先拔头筹的天然优势略大，
        // 所以容差放宽到 45%–65%（实测结构损伤制约 57%–58%、经典制约 55%）。
        let mirror = simulate(400, 2026_1231, &cfg(rules, BotKind::Sharp, true));
        let rate = mirror.first_win_rate();
        assert!(
            (0.45..=0.65).contains(&rate),
            "{}：算格镜像先手胜率 {rate:.3} 超出 45%–65%",
            rules.name()
        );
    }
}

#[test]
fn simulation_is_reproducible_and_games_always_terminate() {
    let c = cfg(Ruleset::Structural, BotKind::Chase, true);
    let a = simulate(60, 777, &c);
    let b = simulate(60, 777, &c);
    assert_eq!(a.games, b.games);
    assert_eq!(a.first_wins, b.first_wins);
    assert_eq!(a.total_actions, b.total_actions);
    assert_eq!(a.total_cannon, b.total_cannon);
    assert_eq!(a.min_actions, b.min_actions);
    assert_eq!(a.max_actions, b.max_actions);
    assert_eq!(a.games_with_cannon, b.games_with_cannon);

    // 逐局检查：每局必有胜者、胜者必是先手或后手之一、行动数有限
    for i in 0..50u64 {
        let out = play_game(i.wrapping_mul(0x9E37_79B9_7F4A_7C15), &c);
        assert!(out.first <= 1 && out.winner <= 1);
        assert!(out.winner <= 1);
        assert!(out.actions >= 1 && out.actions < 400);
    }
}
