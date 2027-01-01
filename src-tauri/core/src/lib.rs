//! # gws-core
//!
//! 《工位空袭》的纯规则内核，不依赖任何引擎、窗口或网络库：
//!
//! - [`pos`]：10×10 坐标（列 A–J，行 1–10）；
//! - [`plane`]：士字机形状（中轴 3 格机身）、四向旋转、168 种合法摆法与部署识别；
//! - [`game`]：对局状态机（部署 → 掷骰 → 轮流开炮 → 结算）、结构损伤制 / 经典制、
//!   积分与人间大炮、胜负判定、公开视野 [`Observation`]；
//! - [`rng`]：固定种子的可复现随机数；
//! - [`sim`]：只读公开视野的校准机器人，用来测先手胜率与积分门槛。
//!
//! 前端（Tauri 命令）与联机主机都以本 crate 为唯一规则来源。

pub mod game;
pub mod plane;
pub mod pos;
pub mod rng;
pub mod sim;

pub use game::{
    CANNON_COST, CROSS_OFFSETS, CannonShape, CellResult, GAIN_DESTROY, GAIN_HEAVY, GAIN_LIGHT,
    Game, GameError, HitKind, Mark, Observation, ObservedPlane, PLANE_HP, PLANES_PER_SIDE, Phase,
    PlaneState, Ruleset, SCORE_CAP, ShotReport, SideState, Tuning, Weapon, layout_cell_count,
    other, random_layout, roll_dice,
};
pub use plane::{
    CANONICAL, Dir, PART_TOTALS, PLANE_CELLS, Part, Placement, Shape, ShapeError, recognize, shape,
};
pub use pos::{CELLS, Pos, SIZE};
pub use rng::{Rng, SplitMix64};
