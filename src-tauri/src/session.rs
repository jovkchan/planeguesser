//! 人机对局会话：把纯规则内核 `gws-core` 包装成 Tauri 命令。
//!
//! 约定：
//! * 人类固定为 0 号阵营，机器人固定为 1 号阵营；
//! * 机器人只通过 [`Observation`]（公开视野）决策，不接触隐藏布局；
//! * 所有非法操作都由内核拒绝并返回中文原因，前端只展示结果，不自行判定规则；
//! * 对局状态保存在 [`GameStore`]（Tauri 托管状态）里，前端每次拿到的是完整 [`GameView`]。

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use gws_core::sim::{Bot, BotKind};
use gws_core::{
    Dir, Game, Mark, Observation, ObservedPlane, Part, Phase, Placement, Pos, Ruleset, ShotReport,
    SplitMix64, Weapon, random_layout, roll_dice, shape,
};
use serde::Serialize;
use tauri::State;

/// 人类阵营编号。
pub const HUMAN: u8 = 0;
/// 机器人阵营编号。
pub const BOT: u8 = 1;

/// 一局人机对战的完整状态（只存在于本机内存，不写盘）。
pub struct Session {
    game: Game,
    bot_kind: BotKind,
    bot: Bot,
    rng: SplitMix64,
    seed: u64,
}

/// 前端渲染所需的全部公开信息。只含人类一方应看到的内容。
#[derive(Serialize, Clone, Debug)]
pub struct GameView {
    pub rules: Ruleset,
    pub phase: Phase,
    pub turn: u8,
    pub first: Option<u8>,
    pub winner: Option<u8>,
    pub me: u8,
    pub bot_kind: BotKind,
    /// 人类机库是否已封存。
    pub sealed: bool,
    /// 人类自己的飞机（部署中为已放下的架数，封存后为 3 架；含机体值）。
    pub my_planes: Vec<ObservedPlane>,
    /// 人类棋盘上的公开印记（自己中弹留下的 `? ! O X`）。
    pub my_marks: Vec<Mark>,
    /// 人类棋盘上不能再被打的格。
    pub my_resolved: Vec<bool>,
    pub my_score: u16,
    /// 机器人棋盘上的公开印记。
    pub enemy_marks: Vec<Mark>,
    pub enemy_resolved: Vec<bool>,
    /// 已被击毁并显露的机器人飞机。
    pub enemy_revealed: Vec<Placement>,
    pub enemy_score: u16,
    pub cannon_cost: u16,
    pub score_cap: u16,
    pub actions: u32,
    pub seed: u64,
}

/// 朝向的形状表（相对机头的偏移 + 部位），用于前端画机预览与绘制。
#[derive(Serialize, Clone, Debug)]
pub struct ShapeCell {
    pub dr: i8,
    pub dc: i8,
    pub part: Part,
}

#[derive(Serialize, Clone, Debug)]
pub struct ShapeView {
    pub dir: Dir,
    pub cells: Vec<ShapeCell>,
}

/// 掷骰结果：`first` 为 `None` 表示平手需重掷。
#[derive(Serialize, Clone, Debug)]
pub struct RollResult {
    pub a: u8,
    pub b: u8,
    pub first: Option<u8>,
    pub view: GameView,
}

/// 一次开炮的结果 + 最新视野。
#[derive(Serialize, Clone, Debug)]
pub struct FireResult {
    pub report: ShotReport,
    pub view: GameView,
}

/// 机器人一回合的行动 + 结果 + 最新视野。
#[derive(Serialize, Clone, Debug)]
pub struct BotTurn {
    pub target: Pos,
    pub weapon: Weapon,
    pub report: ShotReport,
    pub view: GameView,
}

/// 四向士字机的形状表（机头在 (0,0)）。
pub fn shapes() -> Vec<ShapeView> {
    Dir::ALL
        .iter()
        .map(|&dir| {
            let s = shape(dir);
            let (nr, nc) = s.nose;
            let cells = (0..s.offsets.len())
                .map(|i| ShapeCell {
                    dr: s.offsets[i].0 as i8 - nr as i8,
                    dc: s.offsets[i].1 as i8 - nc as i8,
                    part: s.parts[i],
                })
                .collect();
            ShapeView { dir, cells }
        })
        .collect()
}

impl Session {
    /// 新开一局。`seed` 决定机器人的布局、骰子与决策，相同种子可复现。
    pub fn new(rules: Ruleset, bot_kind: BotKind, seed: u64) -> Session {
        // 简单（盲射）机器人不放大招；普通（追打）与困难（算格）机器人积分够了就会放。
        let use_cannon = matches!(bot_kind, BotKind::Chase | BotKind::Sharp);
        Session {
            game: Game::new(rules),
            bot_kind,
            bot: Bot::new(bot_kind, use_cannon),
            rng: SplitMix64::new(seed),
            seed,
        }
    }

    pub fn phase(&self) -> Phase {
        self.game.phase()
    }

    /// 当前公开视野快照。
    pub fn view(&self) -> Result<GameView, String> {
        let obs: Observation = self.game.observation(HUMAN).map_err(|e| e.to_string())?;
        let me = self.game.side(HUMAN).map_err(|e| e.to_string())?;
        Ok(GameView {
            rules: obs.rules,
            phase: obs.phase,
            turn: obs.turn,
            first: self.game.first_player(),
            winner: self.game.winner(),
            me: obs.me,
            bot_kind: self.bot_kind,
            sealed: me.sealed,
            my_planes: obs.my_planes,
            my_marks: me.marks.clone(),
            my_resolved: me.resolved.clone(),
            my_score: obs.my_score,
            enemy_marks: obs.enemy_marks,
            enemy_resolved: obs.enemy_resolved,
            enemy_revealed: obs.enemy_revealed,
            enemy_score: obs.enemy_score,
            cannon_cost: obs.cannon_cost,
            score_cap: obs.score_cap,
            actions: self.game.actions(),
            seed: self.seed,
        })
    }

    /// 用格子集合放下一架飞机（交给内核做形状识别 + 越界/重叠校验）。
    pub fn place_cells(&mut self, cells: &[Pos]) -> Result<u8, String> {
        self.game
            .place_from_cells(HUMAN, cells)
            .map_err(|e| e.to_string())
    }

    pub fn unplace_last(&mut self) -> Result<Placement, String> {
        self.game.unplace_last(HUMAN).map_err(|e| e.to_string())
    }

    pub fn clear_planes(&mut self) -> Result<(), String> {
        self.game.clear_planes(HUMAN).map_err(|e| e.to_string())
    }

    /// 封存人类机库；随后用同一套合法摆法给机器人随机布阵并封存。
    /// 机器人的布局在人类封存之后才生成，不读取人类布局。
    /// 人机没有联机的 5 秒准备倒计时，封存后直接进入掷骰阶段。
    pub fn seal(&mut self) -> Result<(), String> {
        self.game.seal(HUMAN).map_err(|e| e.to_string())?;
        let layout = random_layout(&mut self.rng);
        for pl in layout {
            self.game.place(BOT, pl).map_err(|e| e.to_string())?;
        }
        self.game.seal(BOT).map_err(|e| e.to_string())?;
        self.game.begin_roll().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 掷两颗骰子定先手；平手返回 `first = None`，可继续掷。
    pub fn roll(&mut self) -> Result<RollResult, String> {
        if self.game.phase() == Phase::Ready {
            self.game.begin_roll().map_err(|e| e.to_string())?;
        }
        let (a, b) = roll_dice(&mut self.rng);
        let first = self.game.apply_dice(a, b).map_err(|e| e.to_string())?;
        Ok(RollResult {
            a,
            b,
            first,
            view: self.view()?,
        })
    }

    /// 人类开炮。
    pub fn fire(&mut self, target: Pos, weapon: Weapon) -> Result<ShotReport, String> {
        if self.phase() != Phase::Playing {
            return Err("现在还不能开炮".into());
        }
        if self.game.turn() != HUMAN {
            return Err("还没轮到你".into());
        }
        self.game
            .fire(HUMAN, target, weapon)
            .map_err(|e| e.to_string())
    }

    /// 机器人行动一回合（只在轮到自己且对局进行中时允许）。
    pub fn bot_move(&mut self) -> Result<BotTurn, String> {
        if self.phase() != Phase::Playing {
            return Err("对局不在进行中".into());
        }
        if self.game.turn() != BOT {
            return Err("还没轮到机器人".into());
        }
        let obs = self.game.observation(BOT).map_err(|e| e.to_string())?;
        let action = self
            .bot
            .choose(&obs, &mut self.rng)
            .ok_or_else(|| "机器人没有可选的格子".to_string())?;
        let report = self
            .game
            .fire(BOT, action.target, action.weapon)
            .map_err(|e| e.to_string())?;
        self.bot.on_result(&report);
        Ok(BotTurn {
            target: action.target,
            weapon: action.weapon,
            report,
            view: self.view()?,
        })
    }
}

/// Tauri 托管状态：当前对局（同一时间只有一局）。
#[derive(Default)]
pub struct GameStore(Mutex<Option<Session>>);

fn with_session<T>(
    store: &GameStore,
    f: impl FnOnce(&mut Session) -> Result<T, String>,
) -> Result<T, String> {
    let mut guard = store.0.lock().map_err(|_| "对局状态锁失效".to_string())?;
    let session = guard.as_mut().ok_or_else(|| "还没有开始对局".to_string())?;
    f(session)
}

fn time_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    nanos ^ ((std::process::id() as u64) << 32) ^ 0xA076_1D64_78BD_642F
}

#[tauri::command]
pub fn game_shapes() -> Vec<ShapeView> {
    shapes()
}

#[tauri::command]
pub fn game_start(
    store: State<'_, GameStore>,
    ruleset: Ruleset,
    bot_kind: BotKind,
    seed: Option<u64>,
) -> Result<GameView, String> {
    let session = Session::new(ruleset, bot_kind, seed.unwrap_or_else(time_seed));
    let view = session.view()?;
    let mut guard = store.0.lock().map_err(|_| "对局状态锁失效".to_string())?;
    *guard = Some(session);
    Ok(view)
}

#[tauri::command]
pub fn game_view(store: State<'_, GameStore>) -> Result<GameView, String> {
    with_session(&store, |s| s.view())
}

#[tauri::command]
pub fn game_place(store: State<'_, GameStore>, cells: Vec<Pos>) -> Result<GameView, String> {
    with_session(&store, |s| {
        s.place_cells(&cells)?;
        s.view()
    })
}

#[tauri::command]
pub fn game_undo(store: State<'_, GameStore>) -> Result<GameView, String> {
    with_session(&store, |s| {
        s.unplace_last()?;
        s.view()
    })
}

#[tauri::command]
pub fn game_clear(store: State<'_, GameStore>) -> Result<GameView, String> {
    with_session(&store, |s| {
        s.clear_planes()?;
        s.view()
    })
}

#[tauri::command]
pub fn game_seal(store: State<'_, GameStore>) -> Result<GameView, String> {
    with_session(&store, |s| {
        s.seal()?;
        s.view()
    })
}

#[tauri::command]
pub fn game_roll(store: State<'_, GameStore>) -> Result<RollResult, String> {
    with_session(&store, |s| s.roll())
}

#[tauri::command]
pub fn game_fire(
    store: State<'_, GameStore>,
    target: Pos,
    weapon: Weapon,
) -> Result<FireResult, String> {
    with_session(&store, |s| {
        let report = s.fire(target, weapon)?;
        Ok(FireResult {
            report,
            view: s.view()?,
        })
    })
}

#[tauri::command]
pub fn game_bot_move(store: State<'_, GameStore>) -> Result<BotTurn, String> {
    with_session(&store, |s| s.bot_move())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_layout() -> [Placement; 3] {
        [
            Placement::new(Dir::Up, Pos::new(0, 2)),
            Placement::new(Dir::Up, Pos::new(0, 7)),
            Placement::new(Dir::Down, Pos::new(7, 2)),
        ]
    }

    fn place_via_cells(s: &mut Session) {
        for pl in sample_layout() {
            // 故意打乱顺序、反转，模拟前端拖拽得到的无序格子集合
            let mut cells = pl.cells().to_vec();
            cells.reverse();
            s.place_cells(&cells).expect("合法摆法必须被识别");
        }
    }

    #[test]
    fn shapes_table_matches_core_placement_cells() {
        let table = shapes();
        assert_eq!(table.len(), 4);
        for sv in &table {
            assert_eq!(sv.cells.len(), 10);
            let nose_count = sv.cells.iter().filter(|c| c.part == Part::Nose).count();
            let wing = sv.cells.iter().filter(|c| c.part == Part::Wing).count();
            let fus = sv.cells.iter().filter(|c| c.part == Part::Fuselage).count();
            let tail = sv.cells.iter().filter(|c| c.part == Part::Tail).count();
            assert_eq!((nose_count, wing, fus, tail), (1, 4, 3, 2));
            assert!(
                sv.cells
                    .iter()
                    .any(|c| c.dr == 0 && c.dc == 0 && c.part == Part::Nose),
                "机头必须在 (0,0)"
            );
            // 每个朝向找一个合法机头，核对形状表与内核的 Placement::cells 完全一致
            let legal = (0..10u8)
                .flat_map(|r| (0..10u8).map(move |c| Pos::new(r, c)))
                .find(|&nose| Placement::new(sv.dir, nose).in_bounds())
                .expect("每个朝向都至少有一个合法机头");
            let pl = Placement::new(sv.dir, legal);
            for c in &sv.cells {
                let pos = Pos::new((legal.r as i8 + c.dr) as u8, (legal.c as i8 + c.dc) as u8);
                assert_eq!(pl.part_at(pos), Some(c.part), "形状表与内核部位不一致");
            }
        }
    }

    #[test]
    fn deploy_rejects_bad_shapes_and_keeps_state() {
        let mut s = Session::new(Ruleset::Structural, BotKind::Blind, 7);
        // 9 格 -> 形状不合法
        let cells: Vec<Pos> = sample_layout()[0].cells()[..9].to_vec();
        assert!(s.place_cells(&cells).is_err());
        // 越界机头 -> 越界
        let oob = Placement::new(Dir::Up, Pos::new(0, 8));
        assert!(s.place_cells(&oob.cells()).is_err());
        let v = s.view().unwrap();
        assert_eq!(v.my_planes.len(), 0);
        // 合法的一架
        let pl = sample_layout()[0];
        assert_eq!(s.place_cells(&pl.cells()).unwrap(), 0);
        // 重叠 -> 拒绝
        let mut shifted = Placement::new(Dir::Up, Pos::new(1, 2));
        assert!(s.place_cells(&shifted.cells()).is_err());
        // 撤销后再放
        assert_eq!(s.unplace_last().unwrap(), pl);
        shifted = Placement::new(Dir::Up, Pos::new(1, 2));
        assert_eq!(s.place_cells(&shifted.cells()).unwrap(), 0);
        assert!(s.place_cells(&shifted.cells()).is_err());
    }

    #[test]
    fn seal_places_bot_after_human_and_moves_to_rolling() {
        let mut s = Session::new(Ruleset::Structural, BotKind::Chase, 42);
        place_via_cells(&mut s);
        // 未封存时不能掷骰
        assert!(s.roll().is_err());
        s.seal().unwrap();
        let v = s.view().unwrap();
        assert_eq!(v.phase, Phase::Rolling);
        assert!(v.sealed);
        assert_eq!(v.my_planes.len(), 3);
        // 封存后不能再改布局
        assert!(s.clear_planes().is_err());
        assert!(s.place_cells(&sample_layout()[0].cells()).is_err());
    }

    #[test]
    fn full_human_vs_bot_game_reaches_a_winner() {
        for (rules, kind) in [
            (Ruleset::Structural, BotKind::Chase),
            (Ruleset::Structural, BotKind::Sharp),
            (Ruleset::Classic, BotKind::Blind),
            (Ruleset::Classic, BotKind::Sharp),
        ] {
            let mut s = Session::new(rules, kind, 20261231);
            place_via_cells(&mut s);
            s.seal().unwrap();

            // 掷骰：平手就重掷，直到分出先手
            let first = loop {
                let r = s.roll().unwrap();
                if let Some(f) = r.first {
                    break f;
                }
            };
            assert_eq!(s.view().unwrap().first, Some(first));

            let mut guard = 0;
            let mut human_shots = 0;
            let mut bot_shots = 0;
            let mut saw_cannon = false;
            while s.phase() == Phase::Playing {
                guard += 1;
                assert!(guard < 500, "对局应在上百步内结束");
                let v = s.view().unwrap();
                if v.winner.is_some() {
                    break;
                }
                if v.turn == HUMAN {
                    // 人类只从公开视野里挑一个还没打过的格
                    let target = (0..100usize)
                        .filter(|&i| !v.enemy_resolved[i])
                        .find_map(Pos::from_idx)
                        .expect("还有可打的格");
                    let weapon = if v.my_score >= v.cannon_cost {
                        saw_cannon = true;
                        Weapon::Cannon
                    } else {
                        Weapon::Ammo
                    };
                    let report = s.fire(target, weapon).unwrap_or_else(|e| {
                        panic!("人类合法开炮失败：{e}（target={target:?} weapon={weapon:?}）")
                    });
                    assert_eq!(report.attacker, HUMAN);
                    assert!(!report.cells.is_empty());
                    human_shots += 1;
                } else {
                    let turn = s.bot_move().unwrap();
                    assert_eq!(turn.report.attacker, BOT);
                    // 机器人回合结束后一定轮到人类或对局结束
                    let after = s.view().unwrap();
                    assert!(after.winner.is_some() || after.turn == HUMAN);
                    bot_shots += 1;
                    // 人类回合调机器人 -> 应被拒绝
                    assert!(s.bot_move().is_err());
                }
            }

            let end = s.view().unwrap();
            assert_eq!(end.phase, Phase::Finished);
            let winner = end.winner.expect("结束后必有胜者");
            assert!(winner == HUMAN || winner == BOT);
            assert_eq!(winner == HUMAN, end.winner == Some(HUMAN));
            assert!(human_shots > 0 && bot_shots > 0);
            assert!(end.actions as usize == human_shots + bot_shots);
            // 结束后拒绝继续开炮
            assert!(s.fire(Pos::new(0, 0), Weapon::Ammo).is_err());
            assert!(s.bot_move().is_err());
            if kind == BotKind::Blind {
                // 只验证游戏能结束；是否用大招取决于积分是否到位
                let _ = saw_cannon;
            }
        }
    }

    #[test]
    fn same_seed_replays_identically() {
        fn play(seed: u64) -> (Option<u8>, u32, u8) {
            let mut s = Session::new(Ruleset::Structural, BotKind::Chase, seed);
            place_via_cells(&mut s);
            s.seal().unwrap();
            loop {
                if s.roll().unwrap().first.is_some() {
                    break;
                }
            }
            let mut steps = 0u32;
            while s.phase() == Phase::Playing {
                let v = s.view().unwrap();
                if v.turn == HUMAN {
                    let target = (0..100usize)
                        .filter(|&i| !v.enemy_resolved[i])
                        .find_map(Pos::from_idx)
                        .unwrap();
                    s.fire(target, Weapon::Ammo).unwrap();
                } else {
                    s.bot_move().unwrap();
                }
                steps += 1;
                assert!(steps < 500);
            }
            let end = s.view().unwrap();
            (end.winner, end.actions, end.enemy_score as u8)
        }
        assert_eq!(play(999), play(999));
    }

    #[test]
    fn bot_move_is_rejected_outside_its_turn() {
        let mut s = Session::new(Ruleset::Structural, BotKind::Blind, 3);
        assert!(s.bot_move().is_err()); // 部署阶段
        place_via_cells(&mut s);
        s.seal().unwrap();
        assert!(s.bot_move().is_err()); // 掷骰阶段
        assert!(s.fire(Pos::new(0, 0), Weapon::Ammo).is_err());
    }
}
