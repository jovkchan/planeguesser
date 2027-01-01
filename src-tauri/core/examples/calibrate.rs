//! 校准脚本：用固定种子跑机器人对局，输出先手胜率、平均行动数、人间大炮使用频率。
//!
//! 运行：`cargo run -p gws-core --example calibrate --release -- [局数]`
//! 只用于设计阶段的数值校准（不是玩家数据）。

use gws_core::sim::{BotKind, SimConfig, Stats, play_game, simulate};
use gws_core::{CannonShape, Ruleset, Tuning};

fn row(tag: &str, kind: &str, s: &Stats) {
    println!(
        "{:<40} {:<7} {:>8.1}% {:>9.2} {:>9} {:>9.2} {:>11.1}%",
        tag,
        kind,
        s.first_win_rate() * 100.0,
        s.avg_actions(),
        format!("{}/{}", s.min_actions, s.max_actions),
        s.cannon_per_game(),
        s.games_with_cannon as f64 / s.games as f64 * 100.0,
    );
}

fn header() {
    println!(
        "{:<40} {:<7} {:>9} {:>10} {:>10} {:>10} {:>12}",
        "配置", "机器人", "先手胜率", "平均行动", "最短/最长", "大招/局", "用过大招局"
    );
}

fn main() {
    let games: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(4000);
    let base_seed: u64 = 2026_1231;
    let t = Tuning::default(); // 结构损伤制默认：90 / 99 / 3×3 / 计分

    println!(
        "固定种子机器人模拟：{games} 局 / 组（seed 基准 {base_seed}），仅用于数值校准，不是玩家数据"
    );

    println!("\n== 一、当前默认规则（结构损伤制 90/99 · 经典制 190/240 · 3×3 · 大招计分）==");
    header();
    for rules in [Ruleset::Structural, Ruleset::Classic] {
        for kind in [BotKind::Blind, BotKind::Chase, BotKind::Sharp] {
            for cannon in [false, true] {
                let cfg = SimConfig {
                    rules,
                    kinds: [kind, kind],
                    cannon,
                    tuning: Tuning::for_ruleset(rules),
                };
                let s = simulate(games, base_seed, &cfg);
                let tag = format!(
                    "{} · 大招{}",
                    rules.name(),
                    if cannon { "开" } else { "关" }
                );
                row(&tag, &format!("{kind:?}"), &s);
            }
        }
    }

    // 二、结构损伤制：只调门槛（3×3 · 计分 · 上限 99），用于对比 v0.4 的 50 分与现行 90 分
    let struct_variants: Vec<(&str, u16)> = vec![
        ("门槛 50（v0.4 旧值）", 50),
        ("门槛 70", 70),
        ("门槛 80", 80),
        ("门槛 85", 85),
        ("门槛 90", 90),
        ("门槛 95", 95),
        ("门槛 99", 99),
    ];
    for (label, cost) in &struct_variants {
        let tuning = Tuning {
            cannon_cost: *cost,
            ..t
        };
        for kind in [BotKind::Blind, BotKind::Chase] {
            let cfg = SimConfig {
                rules: Ruleset::Structural,
                kinds: [kind, kind],
                cannon: true,
                tuning,
            };
            let s = simulate(games.min(3000), base_seed, &cfg);
            row(&format!("结构损伤制 · {label}"), &format!("{kind:?}"), &s);
        }
    }

    // 三、经典制：经典制每局命中多、积分涨得快，单纯调门槛到 99 也不够；同时调“门槛 + 上限”
    println!("\n== 三、经典制：门槛与上限一起调（3×3 · 计分）==");
    header();
    let classic_variants: Vec<(&str, u16, u16)> = vec![
        ("门槛50·上限99（默认）", 50, 99),
        ("门槛100·上限149", 100, 149),
        ("门槛130·上限179", 130, 179),
        ("门槛150·上限199", 150, 199),
        ("门槛170·上限219", 170, 219),
        ("门槛190·上限239", 190, 239),
    ];
    for (label, cost, cap) in &classic_variants {
        let tuning = Tuning {
            cannon_cost: *cost,
            score_cap: *cap,
            ..t
        };
        for kind in [BotKind::Blind, BotKind::Chase] {
            let cfg = SimConfig {
                rules: Ruleset::Classic,
                kinds: [kind, kind],
                cannon: true,
                tuning,
            };
            let s = simulate(games.min(2000), base_seed, &cfg);
            row(&format!("经典制 · {label}"), &format!("{kind:?}"), &s);
        }
    }

    // 四、形态对比：十字 5 格 vs 3×3（结构损伤制，门槛 85）
    println!("\n== 四、形态对比：结构损伤制 · 门槛 85 ==");
    header();
    for (label, shape, scores) in [
        ("3×3 · 计分", CannonShape::Square3x3, true),
        ("3×3 · 不计分", CannonShape::Square3x3, false),
        ("十字5 · 计分", CannonShape::Cross5, true),
        ("十字5 · 不计分", CannonShape::Cross5, false),
    ] {
        let tuning = Tuning {
            cannon_cost: 85,
            cannon_shape: shape,
            cannon_scores: scores,
            score_cap: 99,
        };
        for kind in [BotKind::Chase, BotKind::Blind] {
            let cfg = SimConfig {
                rules: Ruleset::Structural,
                kinds: [kind, kind],
                cannon: true,
                tuning,
            };
            let s = simulate(games.min(3000), base_seed, &cfg);
            row(
                &format!("结构损伤制 · 门槛85 · {label}"),
                &format!("{kind:?}"),
                &s,
            );
        }
    }

    // 五、三档互打：kinds[0] 的胜率（不论先后手）当作强度指标
    println!("\n== 五、难度对战：三档两两互打（当前默认门槛 · 大招开）==");
    println!(
        "{:<14} {:<24} {:>10} {:>10}",
        "规则", "对阵（前者胜率）", "前者胜率", "平均行动"
    );
    let pairs: [(BotKind, BotKind); 6] = [
        (BotKind::Sharp, BotKind::Blind),
        (BotKind::Sharp, BotKind::Chase),
        (BotKind::Chase, BotKind::Blind),
        (BotKind::Sharp, BotKind::Sharp),
        (BotKind::Chase, BotKind::Chase),
        (BotKind::Blind, BotKind::Blind),
    ];
    let n = games.min(1000);
    for rules in [Ruleset::Structural, Ruleset::Classic] {
        let tuning = Tuning::for_ruleset(rules);
        for (a, b) in pairs {
            let cfg = SimConfig {
                rules,
                kinds: [a, b],
                cannon: true,
                tuning,
            };
            let mut wins = 0u32;
            let mut actions = 0u64;
            for i in 0..n as u64 {
                let seed = base_seed
                    .wrapping_add(i)
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let out = play_game(seed, &cfg);
                if out.winner == 0 {
                    wins += 1;
                }
                actions += out.actions as u64;
            }
            println!(
                "{:<14} {:<24} {:>9.1}% {:>10.1}",
                rules.name(),
                format!("{a:?} vs {b:?}"),
                wins as f64 / n as f64 * 100.0,
                actions as f64 / n as f64
            );
        }
    }
}
