//! 对局规则内核：部署、掷骰、轮流开炮、两套伤害规则、积分与“人间大炮”、胜负。
//!
//! 设计约定（与《工位空袭》设计方案 v0.4 一致）：
//!
//! - 双方编号 0 / 1，严格轮流，每回合 1 次行动（普通弹药 1 格，或消耗 50 分的人间大炮 3×3）。
//! - 命中不追加回合；任何一次行动结束后轮到对方，除非已分出胜负。
//! - 经典制（默认玩法）：只有机头命中能击毁；`O` / `!` 只是情报。
//! - 结构损伤制（试验玩法）：每架机体值 3；机头命中立即击毁；机身（中轴 3 格）−2；机翼 / 尾翼 −1；
//!   机体值归零即击毁，最后一发的印记保留 `O` 或 `!`，机头格补盖 `X`，整机显露。
//! - 积分：轻伤 +1 / 重伤 +2 / 击毁 +10；被命中方不得分（憋屈分已删除）；
//!   只在本局累计，上限 99。
//! - 人间大炮：己方积分 ≥ 50 可用，发射时扣 50；以选定格为中心 3×3 逐格结算（跳过越界、
//!   已开过炮的格以及已被击毁飞机显露的格），逐格正常计分；中途已击毁对方全部飞机则立即结束，
//!   剩余格不再结算；消耗本回合。
//!
//! 该模块不依赖任何引擎或异步运行时，主机（或单机）是唯一权威状态来源。

use crate::plane::{PLANE_CELLS, Placement, ShapeError};
use crate::pos::{CELLS, Pos};
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// 每方飞机数。
pub const PLANES_PER_SIDE: usize = 3;
/// 每架飞机初始机体值（结构损伤制）。
pub const PLANE_HP: u8 = 3;
/// 结构损伤制下人间大炮解锁与消耗的积分。
///
/// 2027-01-01 起积分改为「轻伤 +1 / 重伤 +2 / 击毁 +10、被命中方不得分」的新计分表，
/// 一局单方最多 36 分，因此门槛取 24（约两架击毁 + 4 分零碎伤害），上限取 36（整局理论极限，
/// 且 2×24 > 36，保证每人最多放一发）。
pub const CANNON_COST: u16 = 24;
/// 结构损伤制的积分上限 36。
pub const SCORE_CAP: u16 = 36;
/// 经典制下人间大炮解锁与消耗的积分：经典制每局命中多、积分涨得快。
pub const CLASSIC_CANNON_COST: u16 = 36;
/// 经典制的积分上限 66。
pub const CLASSIC_SCORE_CAP: u16 = 66;
/// 人间大炮的轰炸半径（3×3 即半径 1）。
pub const CANNON_RADIUS: i32 = 1;

/// 人间大炮的覆盖形状。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CannonShape {
    /// 以选定格为中心的 3×3（默认，设计方案 v0.4）。
    Square3x3,
    /// 十字 5 格：中心 + 上下左右（方案 §5.5 的备选平衡旋钮）。
    Cross5,
}

/// 十字 5 格相对中心的偏移（按行优先结算顺序）。
pub const CROSS_OFFSETS: [(i32, i32); 5] = [(-1, 0), (0, -1), (0, 0), (0, 1), (1, 0)];

/// 可调平衡旋钮。默认值即 v0.5 定稿值；调整后必须用 `sim` 重新跑校准。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Tuning {
    /// 解锁与消耗的人间大炮积分（结构损伤制默认 90，经典制默认 190）。
    pub cannon_cost: u16,
    /// 人间大炮覆盖形状（默认 3×3）。
    pub cannon_shape: CannonShape,
    /// 人间大炮命中的格是否计入积分（默认计分，与普通弹药同一张计分表）。
    pub cannon_scores: bool,
    /// 积分上限（结构损伤制默认 99，经典制默认 240；必须 ≥ `cannon_cost`）。
    pub score_cap: u16,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning::for_ruleset(Ruleset::Structural)
    }
}

impl Tuning {
    /// 各规则集的默认旋钮。两套规则共用同一套计分表，但可选门槛与上限不同：
    /// 经典制一局要打 30 个命中，积分积累比结构损伤制快约一倍，因此门槛与上限同步抬高。
    pub fn for_ruleset(rules: Ruleset) -> Self {
        match rules {
            Ruleset::Structural => Tuning {
                cannon_cost: CANNON_COST,
                cannon_shape: CannonShape::Square3x3,
                cannon_scores: true,
                score_cap: SCORE_CAP,
            },
            Ruleset::Classic => Tuning {
                cannon_cost: CLASSIC_CANNON_COST,
                cannon_shape: CannonShape::Square3x3,
                cannon_scores: true,
                score_cap: CLASSIC_SCORE_CAP,
            },
        }
    }

    /// 把不合法的组合拉回可用范围：上限至少等于大招门槛；门槛至少为 1。
    pub fn sanitized(mut self) -> Self {
        if self.cannon_cost == 0 {
            self.cannon_cost = 1;
        }
        if self.score_cap < self.cannon_cost {
            self.score_cap = self.cannon_cost;
        }
        self
    }
}
/// 轻伤（机翼 / 尾翼）：(命中方战功, 被命中方得分)。被命中方不再得分（憋屈分已删除）。
pub const GAIN_LIGHT: (u16, u16) = (1, 0);
/// 重伤（机身）：(命中方战功, 被命中方得分)。
pub const GAIN_HEAVY: (u16, u16) = (2, 0);
/// 击毁（机头秒杀或机体值归零的那一发）：(命中方战功, 被命中方得分)。
pub const GAIN_DESTROY: (u16, u16) = (10, 0);

/// 伤害规则。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ruleset {
    /// 结构损伤制（试验玩法）：机头秒杀 + 机体值归零击毁。
    Structural,
    /// 经典制（默认玩法）：只有机头命中能击毁。
    Classic,
}

impl Ruleset {
    pub fn name(self) -> &'static str {
        match self {
            Ruleset::Structural => "结构损伤制",
            Ruleset::Classic => "经典制",
        }
    }

    /// 是否按机体值扣血（经典制不扣血）。
    pub fn structural(self) -> bool {
        matches!(self, Ruleset::Structural)
    }
}

/// 棋盘格印记（从攻击方视角看到的公开信息）。
///
/// `Unknown` = 还没开过炮、也没有因整机显露而公开；`Miss`=`?`、`Light`=`!`、
/// `Heavy`=`O`、`Destroyed`=`X`（只出现在被击毁飞机的机头格）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    #[default]
    Unknown,
    Miss,
    Light,
    Heavy,
    Destroyed,
}

impl Mark {
    /// 界面 / 战报里的图标字符。
    pub fn glyph(self) -> char {
        match self {
            Mark::Unknown => ' ',
            Mark::Miss => '?',
            Mark::Light => '!',
            Mark::Heavy => 'O',
            Mark::Destroyed => 'X',
        }
    }
}

/// 对局阶段。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// 双方各自部署（画三架飞机并封存机库）。
    Deploying,
    /// 双方都已封存，进入「准备倒计时」（各端同步 5 秒），倒计时结束后掷骰定先手。
    Ready,
    /// 等待掷骰定先手（人机模式由按钮触发，联机紧接着 Ready 之后）。
    Rolling,
    /// 对战中：`turn` 指向当前行动方。
    Playing,
    /// 已分出胜负。
    Finished,
}

/// 本次行动使用的武器。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weapon {
    /// 普通弹药：任意外观的纸团 / 铅笔 / 便便……只打 1 格，结果与外观无关。
    Ammo,
    /// 人间大炮：3×3 逐格结算，消耗 50 分与本回合。
    Cannon,
}

/// 单格命中性质。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HitKind {
    Miss,
    Light,
    Heavy,
    Destroyed,
}

/// 对局内的非法操作。所有校验失败都返回错误且**不改变**任何状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameError {
    InvalidSide(u8),
    WrongPhase(Phase),
    /// 机库已封存，不能再改布局。
    Sealed,
    /// 已经有 3 架飞机。
    TooManyPlanes,
    /// 飞机不够 3 架，不能封存。
    Incomplete {
        have: usize,
        need: usize,
    },
    /// 坐标或落位超出棋盘。
    OutOfBounds,
    /// 与已有飞机重叠。
    Overlap,
    /// 格子集合不是合法的“士”字。
    BadShape(ShapeError),
    /// 还没轮到这一方。
    NotYourTurn,
    /// 该格已经开过炮（或属于已击毁的飞机，已显露）。
    AlreadyResolved,
    /// 积分不足，无法发射人间大炮。
    NotEnoughScore {
        have: u16,
        need: u16,
    },
    /// 人间大炮的 3×3 范围内没有可结算的格（全部越界 / 已开过炮）。
    NoTargets,
    /// 对局已结束。
    GameOver,
    /// 没有可撤销的飞机。
    NothingToUndo,
}

impl std::fmt::Display for GameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GameError::InvalidSide(s) => write!(f, "无效的阵营：{s}"),
            GameError::WrongPhase(p) => write!(f, "当前阶段（{p:?}）不允许这个操作"),
            GameError::Sealed => write!(f, "机库已封存，不能再改布局"),
            GameError::TooManyPlanes => write!(f, "已经放满 3 架飞机"),
            GameError::Incomplete { have, need } => {
                write!(f, "飞机不够：已有 {have} 架，需要 {need} 架")
            }
            GameError::OutOfBounds => write!(f, "超出棋盘范围"),
            GameError::Overlap => write!(f, "与已放置的飞机重叠"),
            GameError::BadShape(e) => write!(f, "{e}"),
            GameError::NotYourTurn => write!(f, "还没轮到你"),
            GameError::AlreadyResolved => write!(f, "这一格已经开过炮了"),
            GameError::NotEnoughScore { have, need } => {
                write!(f, "积分不足：{have}/{need}")
            }
            GameError::NoTargets => write!(f, "这一片已经没有可攻击的格子"),
            GameError::GameOver => write!(f, "对局已结束"),
            GameError::NothingToUndo => write!(f, "没有可撤销的飞机"),
        }
    }
}

impl std::error::Error for GameError {}

/// 一方飞机的对局状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneState {
    pub placement: Placement,
    /// 剩余机体值（结构损伤制用；经典制不扣血，恒为 3）。
    pub hp: u8,
    pub destroyed: bool,
}

impl PlaneState {
    pub fn new(placement: Placement) -> Self {
        PlaneState {
            placement,
            hp: PLANE_HP,
            destroyed: false,
        }
    }
}

/// 一方的棋盘状态（含隐藏布局，属于主机权威数据，不能整体发给对手）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SideState {
    pub planes: Vec<PlaneState>,
    pub sealed: bool,
    /// 已开过炮的格子留下的公开印记（长度恒为 100；被击毁飞机的机头格为 `Destroyed`）。
    pub marks: Vec<Mark>,
    /// 不能再作为目标的格：开过炮的格 + 被击毁飞机显露的全部格（长度恒为 100）。
    pub resolved: Vec<bool>,
    /// 本局累计积分（0..=99）。
    pub score: u16,
}

impl SideState {
    fn fresh() -> Self {
        SideState {
            planes: Vec::with_capacity(PLANES_PER_SIDE),
            sealed: false,
            marks: vec![Mark::Unknown; CELLS],
            resolved: vec![false; CELLS],
            score: 0,
        }
    }
}

/// 一次行动中单格的结算结果（公开信息，可直接广播给双方）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellResult {
    pub cell: Pos,
    /// 写入防守方棋盘的印记（`?` `!` `O` `X`）。
    pub mark: Mark,
    pub hit: HitKind,
    /// 是否由机头命中直接击毁（否则为机体值归零击毁）。
    pub by_nose: bool,
    /// 本次结算直接击毁的飞机落位；没有击毁为 `None`。
    pub destroyed: Option<Placement>,
    /// 命中方获得的战功分（0 / 5 / 10 / 20）。
    pub attacker_gain: u16,
    /// 被命中方获得的得分（当前制度恒为 0；保留字段以兼容旧协议）。
    pub defender_gain: u16,
}

/// 一次行动的完整公开结果（普通弹药只有 1 格；人间大炮按结算顺序列出多格）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShotReport {
    pub attacker: u8,
    pub weapon: Weapon,
    /// 选定的目标格（人间大炮为 3×3 的中心）。
    pub target: Pos,
    pub cells: Vec<CellResult>,
    /// 本次新击毁并显露的飞机。
    pub revealed: Vec<Placement>,
    pub attacker_score_after: u16,
    pub defender_score_after: u16,
    pub winner: Option<u8>,
    pub phase: Phase,
    /// 若对局继续，下一回合的行动方。
    pub next_turn: Option<u8>,
}

impl ShotReport {
    /// 本次行动是否命中（哪怕只击伤）。
    pub fn any_hit(&self) -> bool {
        self.cells.iter().any(|c| c.hit != HitKind::Miss)
    }
}

/// 完整对局状态（含双方隐藏布局）。仅主机 / 单机持有；发给对手前必须转成 [`Observation`]。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    rules: Ruleset,
    tuning: Tuning,
    sides: [SideState; 2],
    phase: Phase,
    turn: u8,
    first: Option<u8>,
    winner: Option<u8>,
    /// 已执行的行动次数（普通弹 + 人间大炮各算 1 次）。
    actions: u32,
    /// 掷骰记录（含平手重掷），便于回放与审计。
    dice: Vec<(u8, u8)>,
}

impl Game {
    /// 新开一局，进入部署阶段，使用该规则集的默认平衡参数。
    pub fn new(rules: Ruleset) -> Self {
        Self::new_tuned(rules, Tuning::for_ruleset(rules))
    }

    /// 新开一局，使用指定的平衡旋钮（正式对局用默认值；校准与实验用自定义值）。
    pub fn new_tuned(rules: Ruleset, tuning: Tuning) -> Self {
        Game {
            rules,
            tuning: tuning.sanitized(),
            sides: [SideState::fresh(), SideState::fresh()],
            phase: Phase::Deploying,
            turn: 0,
            first: None,
            winner: None,
            actions: 0,
            dice: Vec::new(),
        }
    }

    /// 当前平衡旋钮。
    pub fn tuning(&self) -> Tuning {
        self.tuning
    }

    pub fn rules(&self) -> Ruleset {
        self.rules
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// 当前行动方（仅 `Playing` 时有意义）。
    pub fn turn(&self) -> u8 {
        self.turn
    }

    /// 先手方（掷骰后确定）。
    pub fn first_player(&self) -> Option<u8> {
        self.first
    }

    pub fn winner(&self) -> Option<u8> {
        self.winner
    }

    /// 已执行的行动次数。
    pub fn actions(&self) -> u32 {
        self.actions
    }

    pub fn dice_history(&self) -> &[(u8, u8)] {
        &self.dice
    }

    /// 读取一方的完整状态（含隐藏布局，仅主机 / 本人本机视图使用）。
    pub fn side(&self, side: u8) -> Result<&SideState, GameError> {
        Ok(&self.sides[Self::check_side(side)?])
    }

    /// 仅供测试：改写某一方的累计积分（用于把测试夹具直接推到门槛附近）。
    #[doc(hidden)]
    pub fn set_score(&mut self, side: u8, score: u16) -> Result<(), GameError> {
        let si = Self::check_side(side)?;
        self.sides[si].score = score;
        Ok(())
    }

    fn check_side(side: u8) -> Result<usize, GameError> {
        if side <= 1 {
            Ok(side as usize)
        } else {
            Err(GameError::InvalidSide(side))
        }
    }

    // ---------------------------------------------------------------- 部署阶段

    /// 在指定格集合上盖一架飞机：先识别“士”字，再校验不越界、不与已有飞机重叠。
    ///
    /// 返回新飞机的编号（0..=2）。任何失败都不改变状态。
    pub fn place_from_cells(&mut self, side: u8, cells: &[Pos]) -> Result<u8, GameError> {
        let placement = Placement::from_cells(cells).map_err(GameError::BadShape)?;
        self.place(side, placement)
    }

    /// 按落位放置一架飞机（朝向 + 机头坐标）。
    pub fn place(&mut self, side: u8, placement: Placement) -> Result<u8, GameError> {
        let si = Self::check_side(side)?;
        if self.phase != Phase::Deploying {
            return Err(GameError::WrongPhase(self.phase));
        }
        if !placement.in_bounds() {
            return Err(GameError::OutOfBounds);
        }
        let st = &mut self.sides[si];
        if st.sealed {
            return Err(GameError::Sealed);
        }
        if st.planes.len() >= PLANES_PER_SIDE {
            return Err(GameError::TooManyPlanes);
        }
        let mask = placement.mask();
        if st.planes.iter().any(|p| p.placement.mask() & mask != 0) {
            return Err(GameError::Overlap);
        }
        st.planes.push(PlaneState::new(placement));
        Ok((st.planes.len() - 1) as u8)
    }

    /// 撤销最后一架飞机，返回被撤销的落位。
    pub fn unplace_last(&mut self, side: u8) -> Result<Placement, GameError> {
        let si = Self::check_side(side)?;
        if self.phase != Phase::Deploying {
            return Err(GameError::WrongPhase(self.phase));
        }
        let st = &mut self.sides[si];
        if st.sealed {
            return Err(GameError::Sealed);
        }
        st.planes
            .pop()
            .map(|p| p.placement)
            .ok_or(GameError::NothingToUndo)
    }

    /// 清空己方全部飞机（重画）。
    pub fn clear_planes(&mut self, side: u8) -> Result<(), GameError> {
        let si = Self::check_side(side)?;
        if self.phase != Phase::Deploying {
            return Err(GameError::WrongPhase(self.phase));
        }
        let st = &mut self.sides[si];
        if st.sealed {
            return Err(GameError::Sealed);
        }
        st.planes.clear();
        Ok(())
    }

    /// 封存机库：要求恰好 3 架飞机。双方都封存后进入掷骰阶段。
    pub fn seal(&mut self, side: u8) -> Result<(), GameError> {
        let si = Self::check_side(side)?;
        if self.phase != Phase::Deploying {
            return Err(GameError::WrongPhase(self.phase));
        }
        let st = &mut self.sides[si];
        if st.sealed {
            return Err(GameError::Sealed);
        }
        if st.planes.len() != PLANES_PER_SIDE {
            return Err(GameError::Incomplete {
                have: st.planes.len(),
                need: PLANES_PER_SIDE,
            });
        }
        st.sealed = true;
        if self.sides.iter().all(|s| s.sealed) {
            self.phase = Phase::Ready;
        }
        Ok(())
    }

    /// 结束准备倒计时：Ready → Rolling（仅两套规则通用）。
    /// 联机在 5 秒倒计时归零后调用，随后立刻 `apply_dice` 定先手。
    pub fn begin_roll(&mut self) -> Result<(), GameError> {
        if self.phase != Phase::Ready {
            return Err(GameError::WrongPhase(self.phase));
        }
        self.phase = Phase::Rolling;
        Ok(())
    }

    // ---------------------------------------------------------------- 掷骰

    /// 记录一次掷骰结果（双方各一颗 D6）。仅掷骰阶段可用。
    pub fn record_dice(&mut self, a: u8, b: u8) -> Result<(), GameError> {
        if self.phase != Phase::Rolling {
            return Err(GameError::WrongPhase(self.phase));
        }
        if !(1..=6).contains(&a) || !(1..=6).contains(&b) {
            return Err(GameError::OutOfBounds);
        }
        self.dice.push((a, b));
        Ok(())
    }

    /// 按已记录的掷骰结果确定先手：点数大者先手；平手返回 `None`（调用方重掷）。
    pub fn resolve_dice(&mut self) -> Result<Option<u8>, GameError> {
        if self.phase != Phase::Rolling {
            return Err(GameError::WrongPhase(self.phase));
        }
        let &(a, b) = self.dice.last().ok_or(GameError::WrongPhase(self.phase))?;
        if a == b {
            return Ok(None);
        }
        let first = if a > b { 0 } else { 1 };
        self.first = Some(first);
        self.turn = first;
        self.phase = Phase::Playing;
        Ok(Some(first))
    }

    /// 一步到位：记录掷骰并（若分出大小）确定先手。
    pub fn apply_dice(&mut self, a: u8, b: u8) -> Result<Option<u8>, GameError> {
        self.record_dice(a, b)?;
        self.resolve_dice()
    }

    // ---------------------------------------------------------------- 对战

    /// 人间大炮以 `center` 为中心会结算哪些格（按结算顺序，已排除越界与已开过炮 / 已显露的格）。
    /// 只读查询，供界面预览；不检查积分与回合。
    pub fn cannon_targets(&self, defender: u8, center: Pos) -> Result<Vec<Pos>, GameError> {
        let di = Self::check_side(defender)?;
        if !center.in_bounds() {
            return Err(GameError::OutOfBounds);
        }
        let st = &self.sides[di];
        let mut out = Vec::with_capacity(9);
        match self.tuning.cannon_shape {
            CannonShape::Square3x3 => {
                for dr in -CANNON_RADIUS..=CANNON_RADIUS {
                    for dc in -CANNON_RADIUS..=CANNON_RADIUS {
                        let r = center.r as i32 + dr;
                        let c = center.c as i32 + dc;
                        if (0..10).contains(&r) && (0..10).contains(&c) {
                            let p = Pos::new(r as u8, c as u8);
                            if !st.resolved[p.idx()] {
                                out.push(p);
                            }
                        }
                    }
                }
            }
            CannonShape::Cross5 => {
                for (dr, dc) in CROSS_OFFSETS {
                    let r = center.r as i32 + dr;
                    let c = center.c as i32 + dc;
                    if (0..10).contains(&r) && (0..10).contains(&c) {
                        let p = Pos::new(r as u8, c as u8);
                        if !st.resolved[p.idx()] {
                            out.push(p);
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// 执行一次行动：`attacker` 用 `weapon` 攻击对方 `target` 格（人间大炮为中心格）。
    ///
    /// 校验顺序：阶段 → 回合 → 坐标 / 目标格 → 积分（仅大炮）。校验失败不改变任何状态。
    pub fn fire(
        &mut self,
        attacker: u8,
        target: Pos,
        weapon: Weapon,
    ) -> Result<ShotReport, GameError> {
        let ai = Self::check_side(attacker)?;
        if self.phase == Phase::Finished {
            return Err(GameError::GameOver);
        }
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase(self.phase));
        }
        if attacker != self.turn {
            return Err(GameError::NotYourTurn);
        }
        if !target.in_bounds() {
            return Err(GameError::OutOfBounds);
        }
        let di = 1 - ai;
        let cost = self.tuning.cannon_cost;

        let targets: Vec<Pos> = match weapon {
            Weapon::Ammo => {
                if self.sides[di].resolved[target.idx()] {
                    return Err(GameError::AlreadyResolved);
                }
                vec![target]
            }
            Weapon::Cannon => {
                let have = self.sides[ai].score;
                if have < cost {
                    return Err(GameError::NotEnoughScore { have, need: cost });
                }
                let cells = self.cannon_targets(di as u8, target)?;
                if cells.is_empty() {
                    return Err(GameError::NoTargets);
                }
                self.sides[ai].score -= cost;
                cells
            }
        };
        let score_allowed = weapon == Weapon::Ammo || self.tuning.cannon_scores;

        let mut cells = Vec::with_capacity(targets.len());
        let mut revealed = Vec::new();
        for cell in targets {
            // 人间大炮逐格结算时，前面某一格若击毁了一架飞机，它的其余 10 格会立刻显露并
            // 标记为已结算——这些格要跳过（不重复计分、也不能被误写成空弹 ?）。
            if self.sides[di].resolved[cell.idx()] {
                continue;
            }
            let res = self.resolve_cell(ai, cell, score_allowed, &mut revealed);
            cells.push(res);
            if self.sides[di].planes.iter().all(|p| p.destroyed) {
                self.winner = Some(attacker);
                break;
            }
        }

        self.actions += 1;
        if self.winner.is_some() {
            self.phase = Phase::Finished;
            self.turn = attacker;
        } else {
            self.turn = (1 - ai) as u8;
        }
        let next_turn = if self.winner.is_none() {
            Some(self.turn)
        } else {
            None
        };
        Ok(ShotReport {
            attacker,
            weapon,
            target,
            cells,
            revealed,
            attacker_score_after: self.sides[ai].score,
            defender_score_after: self.sides[di].score,
            winner: self.winner,
            phase: self.phase,
            next_turn,
        })
    }

    /// 结算一格：写印记、扣机体值、判定击毁与显露、加积分。
    ///
    /// `score_allowed == false` 时（选了“大招不计分”旋钮）命中与击毁照常，但双方都不加分。
    fn resolve_cell(
        &mut self,
        ai: usize,
        cell: Pos,
        score_allowed: bool,
        revealed: &mut Vec<Placement>,
    ) -> CellResult {
        let (s0, s1) = self.sides.split_at_mut(1);
        let (att, def) = if ai == 0 {
            (&mut s0[0], &mut s1[0])
        } else {
            (&mut s1[0], &mut s0[0])
        };
        let structural = self.rules.structural();
        let cap = self.tuning.score_cap;

        def.resolved[cell.idx()] = true;

        let hit_idx = def
            .planes
            .iter()
            .position(|p| !p.destroyed && (p.placement.mask() & (1u128 << cell.idx())) != 0);
        let Some(pi) = hit_idx else {
            def.marks[cell.idx()] = Mark::Miss;
            return CellResult {
                cell,
                mark: Mark::Miss,
                hit: HitKind::Miss,
                by_nose: false,
                destroyed: None,
                attacker_gain: 0,
                defender_gain: 0,
            };
        };

        let placement = def.planes[pi].placement;
        let part = placement.part_at(cell).expect("飞机掩码与部位表必须一致");

        let (hit, mark, by_nose, destroyed_now, gain) = match part {
            crate::plane::Part::Nose => {
                def.planes[pi].hp = 0;
                def.planes[pi].destroyed = true;
                (
                    HitKind::Destroyed,
                    Mark::Destroyed,
                    true,
                    true,
                    GAIN_DESTROY,
                )
            }
            crate::plane::Part::Wing | crate::plane::Part::Tail if !structural => {
                (HitKind::Light, Mark::Light, false, false, GAIN_LIGHT)
            }
            crate::plane::Part::Fuselage if !structural => {
                (HitKind::Heavy, Mark::Heavy, false, false, GAIN_HEAVY)
            }
            crate::plane::Part::Wing | crate::plane::Part::Tail => {
                let hp = def.planes[pi].hp.saturating_sub(1);
                def.planes[pi].hp = hp;
                if hp == 0 {
                    def.planes[pi].destroyed = true;
                    (HitKind::Destroyed, Mark::Light, false, true, GAIN_DESTROY)
                } else {
                    (HitKind::Light, Mark::Light, false, false, GAIN_LIGHT)
                }
            }
            crate::plane::Part::Fuselage => {
                let hp = def.planes[pi].hp.saturating_sub(2);
                def.planes[pi].hp = hp;
                if hp == 0 {
                    def.planes[pi].destroyed = true;
                    (HitKind::Destroyed, Mark::Heavy, false, true, GAIN_DESTROY)
                } else {
                    (HitKind::Heavy, Mark::Heavy, false, false, GAIN_HEAVY)
                }
            }
        };

        def.marks[cell.idx()] = mark;
        if destroyed_now {
            // 整机显露：10 格全部标记为已结算（不再计入可开炮格），机头格统一补盖 X。
            for c in placement.cells() {
                def.resolved[c.idx()] = true;
            }
            def.marks[placement.nose.idx()] = Mark::Destroyed;
            revealed.push(placement);
        }

        let gain = if score_allowed { gain } else { (0, 0) };
        att.score = (att.score + gain.0).min(cap);
        def.score = (def.score + gain.1).min(cap);

        CellResult {
            cell,
            mark,
            hit,
            by_nose,
            destroyed: if destroyed_now { Some(placement) } else { None },
            attacker_gain: gain.0,
            defender_gain: gain.1,
        }
    }

    // ---------------------------------------------------------------- 机器人 / 客户端视角

    /// 构造发给 `side` 一方（或其机器人）的合法视野：不包含对方任何隐藏布局信息。
    ///
    /// 机器人策略只允许接收这个结构——类型上就堵死了“偷看对手飞机”的可能。
    pub fn observation(&self, side: u8) -> Result<Observation, GameError> {
        let me = Self::check_side(side)?;
        let enemy = 1 - me;
        let mine = &self.sides[me];
        let theirs = &self.sides[enemy];
        Ok(Observation {
            rules: self.rules,
            me: side,
            phase: self.phase,
            turn: self.turn,
            winner: self.winner,
            my_planes: mine
                .planes
                .iter()
                .map(|p| ObservedPlane {
                    placement: p.placement,
                    hp: p.hp,
                    destroyed: p.destroyed,
                })
                .collect(),
            my_score: mine.score,
            enemy_score: theirs.score,
            enemy_marks: theirs.marks.clone(),
            enemy_resolved: theirs.resolved.clone(),
            enemy_revealed: theirs
                .planes
                .iter()
                .filter(|p| p.destroyed)
                .map(|p| p.placement)
                .collect(),
            cannon_cost: self.tuning.cannon_cost,
            score_cap: self.tuning.score_cap,
        })
    }
}

/// 一方已知的自己的飞机（含剩余机体值）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedPlane {
    pub placement: Placement,
    pub hp: u8,
    pub destroyed: bool,
}

/// 给一方的公开视野：自己的全部信息 + 对方的公开信息（已开炮印记、已显露的被击毁飞机）。
///
/// 刻意**没有**任何字段能拿到对方未击毁飞机的落位、机体值或剩余飞机数量以外的隐藏信息。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub rules: Ruleset,
    pub me: u8,
    pub phase: Phase,
    pub turn: u8,
    pub winner: Option<u8>,
    pub my_planes: Vec<ObservedPlane>,
    pub my_score: u16,
    pub enemy_score: u16,
    /// 对方棋盘上的公开印记（长度 100）。
    pub enemy_marks: Vec<Mark>,
    /// 对方棋盘上不能再打的格（已开过炮 + 已显露的整机，长度 100）。
    pub enemy_resolved: Vec<bool>,
    /// 对方已被击毁并显露的飞机。
    pub enemy_revealed: Vec<Placement>,
    /// 本局人间大炮的解锁与消耗积分（默认 50；不同旋钮配置下可能不同）。
    pub cannon_cost: u16,
    /// 本局积分上限（默认 99）。
    pub score_cap: u16,
}

impl Observation {
    /// 是否轮到自己行动且对局进行中。
    pub fn my_turn(&self) -> bool {
        self.phase == Phase::Playing && self.turn == self.me
    }

    /// 现在能不能放人间大炮。
    pub fn can_cannon(&self) -> bool {
        self.my_turn() && self.my_score >= self.cannon_cost
    }

    /// 对方已被击毁的飞机数（= 已显露的飞机数）。
    pub fn enemy_destroyed(&self) -> usize {
        self.enemy_revealed.len()
    }
}

/// 对弈双方编号互换。
pub fn other(side: u8) -> u8 {
    1 - side
}

fn all_placements() -> &'static [Placement] {
    static ALL: OnceLock<Vec<Placement>> = OnceLock::new();
    ALL.get_or_init(|| Placement::all().collect())
}

/// 随机生成一套合法的三架布局（拒绝采样：互不重叠，每架都是合法摆法）。
pub fn random_layout<R: Rng>(rng: &mut R) -> [Placement; PLANES_PER_SIDE] {
    let all = all_placements();
    loop {
        let mut picked: Vec<Placement> = Vec::with_capacity(PLANES_PER_SIDE);
        let mut mask = 0u128;
        let mut guard = 0;
        while picked.len() < PLANES_PER_SIDE && guard < 10_000 {
            guard += 1;
            let pl = *rng.pick(all);
            let m = pl.mask();
            if mask & m != 0 {
                continue;
            }
            mask |= m;
            picked.push(pl);
        }
        if picked.len() == PLANES_PER_SIDE {
            return [picked[0], picked[1], picked[2]];
        }
    }
}

/// 掷两颗 D6。
pub fn roll_dice<R: Rng>(rng: &mut R) -> (u8, u8) {
    (rng.below(6) as u8 + 1, rng.below(6) as u8 + 1)
}

/// 只根据己方三架落位计算棋盘格数（应为 30 格），调试 / 校验用。
pub fn layout_cell_count(layout: &[Placement]) -> usize {
    layout
        .iter()
        .map(|p| p.mask())
        .fold(0u128, |a, b| a | b)
        .count_ones() as usize
}

// 保证 PLANE_CELLS 与掩码宽度的编译期约束：100 格必须放得进 u128。
const _: () = assert!(CELLS <= 128);
const _: () = assert!(PLANE_CELLS == 10);

#[cfg(test)]
mod internal_tests {
    use super::*;
    use crate::plane::Dir;

    fn p(r: u8, c: u8) -> Pos {
        Pos::new(r, c)
    }

    /// 固定合法布局：两架朝上并排 + 一架朝下在左下。
    fn layout() -> [Placement; 3] {
        [
            Placement::new(Dir::Up, p(0, 2)),
            Placement::new(Dir::Up, p(0, 7)),
            Placement::new(Dir::Down, p(7, 2)),
        ]
    }

    fn playing(rules: Ruleset, first: u8) -> Game {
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

    #[test]
    fn score_is_capped_at_99() {
        // 新计分表：被命中方不得分；分数达到上限后不再增长（上限 36）
        let mut g = playing(Ruleset::Structural, 0);
        g.sides[0].score = SCORE_CAP - 1;
        let r = g.fire(0, p(1, 0), Weapon::Ammo).unwrap();
        assert_eq!(r.cells[0].attacker_gain, GAIN_LIGHT.0);
        assert_eq!(g.sides[0].score, SCORE_CAP, "上限 − 1 再 +1 应封顶在上限");
        assert_eq!(g.sides[1].score, 0, "被命中方不得分（憋屈分已删除）");
        assert_eq!(r.attacker_score_after, SCORE_CAP);
        assert_eq!(r.defender_score_after, 0);
    }

    #[test]
    fn rejected_cannon_does_not_charge_or_change_state() {
        let mut g = playing(Ruleset::Structural, 0);
        g.sides[0].score = 95;
        // 对方棋盘全部标记为已结算，没有任何目标
        g.sides[1].resolved = vec![true; CELLS];
        let before = format!("{:?}", g);
        let err = g.fire(0, p(4, 4), Weapon::Cannon).unwrap_err();
        assert_eq!(err, GameError::NoTargets);
        assert_eq!(g.sides[0].score, 95, "失败不能扣分");
        assert_eq!(g.turn(), 0, "失败不能换手");
        assert_eq!(g.actions(), 0);
        assert_eq!(g.phase(), Phase::Playing);
        assert_eq!(format!("{:?}", g), before, "失败不能改变任何状态");
    }

    #[test]
    fn rejected_ammo_on_resolved_cell_does_not_change_state() {
        let mut g = playing(Ruleset::Structural, 0);
        g.fire(0, p(4, 4), Weapon::Ammo).unwrap(); // 打空 (4,4)，轮到 1
        g.fire(1, p(9, 9), Weapon::Ammo).unwrap(); // 轮到 0
        let low = CANNON_COST - 1;
        g.sides[0].score = low;
        let before = format!("{:?}", g);
        assert_eq!(
            g.fire(0, p(4, 4), Weapon::Ammo).unwrap_err(),
            GameError::AlreadyResolved
        );
        assert_eq!(
            g.fire(0, p(0, 2), Weapon::Cannon).unwrap_err(),
            GameError::NotEnoughScore {
                have: low,
                need: CANNON_COST
            }
        );
        assert_eq!(format!("{:?}", g), before);
    }

    #[test]
    fn not_your_turn_and_bad_side_are_rejected() {
        let mut g = playing(Ruleset::Structural, 0);
        assert_eq!(
            g.fire(1, p(9, 9), Weapon::Ammo).unwrap_err(),
            GameError::NotYourTurn
        );
        assert_eq!(
            g.fire(2, p(9, 9), Weapon::Ammo).unwrap_err(),
            GameError::InvalidSide(2)
        );
        assert_eq!(g.observation(5).unwrap_err(), GameError::InvalidSide(5));
        // 没轮到 / 越界不改变状态
        assert_eq!(g.actions(), 0);
        assert_eq!(
            g.fire(0, p(10, 0), Weapon::Ammo).unwrap_err(),
            GameError::OutOfBounds
        );
        assert_eq!(g.actions(), 0);
    }

    #[test]
    fn cannon_targets_preview_matches_resolution_list() {
        let mut g = playing(Ruleset::Structural, 0);
        let all = g.cannon_targets(1, p(5, 2)).unwrap();
        assert_eq!(all.len(), 9);
        // 中心在角落时只有 4 格
        assert_eq!(
            g.cannon_targets(1, p(0, 0)).unwrap(),
            vec![p(0, 0), p(0, 1), p(1, 0), p(1, 1)]
        );
        // 打掉一格后预览自动排除
        g.sides[1].resolved[p(5, 2).idx()] = true;
        let after = g.cannon_targets(1, p(5, 2)).unwrap();
        assert_eq!(after.len(), 8);
        assert!(!after.contains(&p(5, 2)));
        assert_eq!(
            g.fire(0, p(5, 2), Weapon::Cannon).unwrap_err(),
            GameError::NotEnoughScore {
                have: 0,
                need: CANNON_COST
            }
        );
    }

    #[test]
    fn default_tuning_is_calibrated_per_ruleset() {
        // 结构损伤制（默认）：门槛 90、上限 99、3×3、计分
        let g = Game::new(Ruleset::Structural);
        assert_eq!(g.tuning().cannon_cost, CANNON_COST);
        assert_eq!(g.tuning().score_cap, SCORE_CAP);
        assert_eq!(g.tuning().cannon_shape, CannonShape::Square3x3);
        assert!(g.tuning().cannon_scores);
        // 经典制：门槛 190、上限 240
        let g = Game::new(Ruleset::Classic);
        assert_eq!(g.tuning().cannon_cost, CLASSIC_CANNON_COST);
        assert_eq!(g.tuning().score_cap, CLASSIC_SCORE_CAP);
        // 经典制观察值里的门槛跟随旋钮
        let obs = Game::new(Ruleset::Classic).observation(0).unwrap();
        assert_eq!(obs.cannon_cost, CLASSIC_CANNON_COST);
        // 不合法旋钮会被拉回可用范围
        let t = Tuning {
            cannon_cost: 0,
            score_cap: 0,
            cannon_shape: CannonShape::Cross5,
            cannon_scores: false,
        }
        .sanitized();
        assert_eq!((t.cannon_cost, t.score_cap), (1, 1));
        let t = Tuning {
            cannon_cost: 120,
            score_cap: 80,
            ..Tuning::default()
        }
        .sanitized();
        assert_eq!((t.cannon_cost, t.score_cap), (120, 120));
    }

    #[test]
    fn cross5_shape_hits_five_cells_in_row_major_order() {
        let mut g = Game::new_tuned(
            Ruleset::Structural,
            Tuning {
                cannon_cost: 50,
                cannon_shape: CannonShape::Cross5,
                cannon_scores: true,
                score_cap: 99,
            },
        );
        for s in 0..2u8 {
            for pl in layout() {
                g.place(s, pl).unwrap();
            }
            g.seal(s).unwrap();
        }
        g.begin_roll().unwrap();
        assert_eq!(g.apply_dice(6, 1).unwrap(), Some(0));
        g.sides[0].score = 50;
        let r = g.fire(0, p(5, 5), Weapon::Cannon).unwrap();
        let cells: Vec<Pos> = r.cells.iter().map(|c| c.cell).collect();
        assert_eq!(cells, vec![p(4, 5), p(5, 4), p(5, 5), p(5, 6), p(6, 5)]);
        assert_eq!(g.sides[0].score, 0);
        assert_eq!(r.next_turn, Some(1));
    }
}
