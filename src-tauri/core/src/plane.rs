//! “士”字机：形状、四向旋转、合法摆法与部署识别。
//!
//! 机头朝上时的标准形状（外接框 5 列 × 4 行，共 10 格）：
//!
//! ```text
//! . . N . .      机头 ×1
//! W W F W W      机翼 ×4  + 中轴机身 ×1
//! . . F . .      中轴机身 ×1
//! . T F T .      尾翼 ×2  + 中轴机身 ×1
//! ```
//!
//! 中轴线上的 3 格全部是机身（命中为重伤 `O`）；机翼 4 格、尾翼 2 格命中为轻伤 `!`；
//! 机头 1 格命中为击毁 `X`。四个方向旋转后的格集合互不相同，所以只凭格子集合
//! 就能唯一反推出机头方向与每个格子的部位。

use crate::pos::Pos;
use serde::{Deserialize, Serialize};

/// 一架飞机占的格数。
pub const PLANE_CELLS: usize = 10;
/// 外接框最大边长（格）。
pub const BBOX_MAX: u8 = 5;

/// 机体部位。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    /// 机头 ×1：命中立即击毁。
    Nose,
    /// 机翼 ×4：轻伤。
    Wing,
    /// 机身 ×3（中轴三格）：重伤。
    Fuselage,
    /// 尾翼 ×2：轻伤。
    Tail,
}

impl Part {
    pub fn label(self) -> &'static str {
        match self {
            Part::Nose => "机头",
            Part::Wing => "机翼",
            Part::Fuselage => "机身",
            Part::Tail => "尾翼",
        }
    }

    /// 该部位是否属于“轻伤”类（机翼 / 尾翼）。
    pub fn is_light(self) -> bool {
        matches!(self, Part::Wing | Part::Tail)
    }
}

/// 各部位的格数（设计约束：机头 1、机翼 4、机身 3、尾翼 2）。
pub const PART_TOTALS: [(Part, usize); 4] = [
    (Part::Nose, 1),
    (Part::Wing, 4),
    (Part::Fuselage, 3),
    (Part::Tail, 2),
];

/// 机头朝向。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Up,
    Right,
    Down,
    Left,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];

    pub fn index(self) -> usize {
        match self {
            Dir::Up => 0,
            Dir::Right => 1,
            Dir::Down => 2,
            Dir::Left => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Dir::Up => "上",
            Dir::Right => "右",
            Dir::Down => "下",
            Dir::Left => "左",
        }
    }

    /// 顺时针旋转 90° 后的朝向。
    pub fn rotated_cw(self, times: u8) -> Dir {
        Dir::ALL[(self.index() + times as usize) % 4]
    }
}

/// 机头朝上（`Dir::Up`）时的标准偏移与部位表，偏移相对于机头格。
/// 数组下标即“部位格序号”，旋转时部位标签跟随该下标一起旋转。
pub const CANONICAL: [(i8, i8, Part); PLANE_CELLS] = [
    (0, 0, Part::Nose),
    (1, -2, Part::Wing),
    (1, -1, Part::Wing),
    (1, 1, Part::Wing),
    (1, 2, Part::Wing),
    (1, 0, Part::Fuselage),
    (2, 0, Part::Fuselage),
    (3, 0, Part::Fuselage),
    (3, -1, Part::Tail),
    (3, 1, Part::Tail),
];

/// 某一朝向的形状：归一化到外接框左上角的偏移（顺序与 [`CANONICAL`] 一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub offsets: [(u8, u8); PLANE_CELLS],
    pub parts: [Part; PLANE_CELLS],
    /// 机头在包围盒内的位置
    pub nose: (u8, u8),
    pub h: u8,
    pub w: u8,
}

/// 按朝向计算形状（在屏幕坐标下顺时针旋转；行向下、列向右）。
pub fn shape(dir: Dir) -> Shape {
    let k = dir.index();
    let mut raw = [(0i8, 0i8); PLANE_CELLS];
    let mut parts = [Part::Nose; PLANE_CELLS];
    for (i, &(dr, dc, part)) in CANONICAL.iter().enumerate() {
        let (mut r, mut c) = (dr, dc);
        for _ in 0..k {
            // 顺时针 90°：(r, c) -> (c, -r)
            let nr = c;
            let nc = -r;
            r = nr;
            c = nc;
        }
        raw[i] = (r, c);
        parts[i] = part;
    }
    let min_r = raw.iter().map(|x| x.0).min().expect("non-empty");
    let min_c = raw.iter().map(|x| x.1).min().expect("non-empty");
    let mut offsets = [(0u8, 0u8); PLANE_CELLS];
    for i in 0..PLANE_CELLS {
        offsets[i] = ((raw[i].0 - min_r) as u8, (raw[i].1 - min_c) as u8);
    }
    let h = offsets.iter().map(|x| x.0).max().expect("non-empty") + 1;
    let w = offsets.iter().map(|x| x.1).max().expect("non-empty") + 1;
    Shape {
        offsets,
        parts,
        nose: offsets[0],
        h,
        w,
    }
}

/// 一架飞机的落位：朝向 + 机头坐标。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Placement {
    pub dir: Dir,
    pub nose: Pos,
}

/// 识别失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeError {
    /// 有格子落在棋盘外。
    OutOfBounds(Pos),
    /// 格子数不是 10（少一格 / 多一格）。
    WrongCount { got: usize },
    /// 有重复格子。
    Duplicate,
    /// 10 个格子不是任何一种朝向的“士”字。
    NotAShape,
}

impl std::fmt::Display for ShapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShapeError::OutOfBounds(p) => write!(f, "超出棋盘：{p}"),
            ShapeError::WrongCount { got } => write!(f, "格数不对：{got} 格（应为 10 格）"),
            ShapeError::Duplicate => write!(f, "有重复格子"),
            ShapeError::NotAShape => write!(f, "形状不符：不是“士”字机"),
        }
    }
}

impl Placement {
    pub fn new(dir: Dir, nose: Pos) -> Self {
        Placement { dir, nose }
    }

    /// 外接框左上角（可能为负，表示越界）。
    fn origin(&self) -> (i32, i32) {
        let s = shape(self.dir);
        (
            self.nose.r as i32 - s.nose.0 as i32,
            self.nose.c as i32 - s.nose.1 as i32,
        )
    }

    /// 整架飞机是否都在棋盘内。
    pub fn in_bounds(&self) -> bool {
        let s = shape(self.dir);
        let (r0, c0) = self.origin();
        r0 >= 0 && c0 >= 0 && r0 + s.h as i32 <= 10 && c0 + s.w as i32 <= 10
    }

    /// 10 个格子，顺序与 [`CANONICAL`] / 部位表一致。
    ///
    /// 仅在 `in_bounds()` 为真时调用；越界坐标会被截断成无意义的值。
    pub fn cells(&self) -> [Pos; PLANE_CELLS] {
        let s = shape(self.dir);
        let (r0, c0) = self.origin();
        let mut out = [Pos::new(0, 0); PLANE_CELLS];
        for i in 0..PLANE_CELLS {
            let r = (r0 + s.offsets[i].0 as i32).clamp(0, 9) as u8;
            let c = (c0 + s.offsets[i].1 as i32).clamp(0, 9) as u8;
            out[i] = Pos::new(r, c);
        }
        out
    }

    /// 逐格部位（顺序同 `cells()`）。
    pub fn cell_parts(&self) -> [Part; PLANE_CELLS] {
        shape(self.dir).parts
    }

    /// 100 位格子掩码（bit = `Pos::idx()`）。仅对合法落位调用。
    pub fn mask(&self) -> u128 {
        self.cells()
            .iter()
            .fold(0u128, |m, p| m | (1u128 << p.idx()))
    }

    /// 查询某格属于本机的哪个部位；不属于本机返回 `None`。
    pub fn part_at(&self, pos: Pos) -> Option<Part> {
        let s = shape(self.dir);
        let (r0, c0) = self.origin();
        let dr = pos.r as i32 - r0;
        let dc = pos.c as i32 - c0;
        (0..PLANE_CELLS)
            .find(|&i| s.offsets[i].0 as i32 == dr && s.offsets[i].1 as i32 == dc)
            .map(|i| s.parts[i])
    }

    /// 按朝向统计各部位格数（应恒为 1 / 4 / 3 / 2）。
    pub fn part_counts(&self) -> [usize; 4] {
        let mut n = [0usize; 4];
        for p in shape(self.dir).parts {
            n[match p {
                Part::Nose => 0,
                Part::Wing => 1,
                Part::Fuselage => 2,
                Part::Tail => 3,
            }] += 1;
        }
        n
    }

    /// 全部合法摆法（4 个朝向 × 可平移位置 = 168 种）。
    pub fn all() -> impl Iterator<Item = Placement> {
        Dir::ALL.into_iter().flat_map(|dir| {
            let s = shape(dir);
            (0..=10 - s.h).flat_map(move |r0| {
                (0..=10 - s.w).map(move |c0| Placement {
                    dir,
                    nose: Pos::new(r0 + s.nose.0, c0 + s.nose.1),
                })
            })
        })
    }

    /// 由格子集合识别一架飞机（等价于 [`recognize`]）。
    pub fn from_cells(cells: &[Pos]) -> Result<Placement, ShapeError> {
        recognize(cells)
    }
}

/// 部署识别：输入玩家要确认的格子集合，反推飞机落位（朝向 + 机头）。
///
/// 校验顺序：越界 → 格数 10 → 无重复 → 归一化后与四个朝向之一完全一致。
/// 与“是否重叠”由对局层（[`crate::game::Game::place`]）检查，本函数只看形状。
pub fn recognize(cells: &[Pos]) -> Result<Placement, ShapeError> {
    for &p in cells {
        if !p.in_bounds() {
            return Err(ShapeError::OutOfBounds(p));
        }
    }
    if cells.len() != PLANE_CELLS {
        return Err(ShapeError::WrongCount { got: cells.len() });
    }
    let mut set: Vec<(u8, u8)> = cells.iter().map(|p| (p.r, p.c)).collect();
    set.sort_unstable();
    set.dedup();
    if set.len() != PLANE_CELLS {
        return Err(ShapeError::Duplicate);
    }
    let min_r = set.iter().map(|x| x.0).min().expect("non-empty");
    let min_c = set.iter().map(|x| x.1).min().expect("non-empty");
    let norm: Vec<(u8, u8)> = set.iter().map(|&(r, c)| (r - min_r, c - min_c)).collect();

    for dir in Dir::ALL {
        let s = shape(dir);
        let mut want: Vec<(u8, u8)> = s.offsets.to_vec();
        want.sort_unstable();
        if want == norm {
            return Ok(Placement {
                dir,
                nose: Pos::new(min_r + s.nose.0, min_c + s.nose.1),
            });
        }
    }
    Err(ShapeError::NotAShape)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn p(r: u8, c: u8) -> Pos {
        Pos::new(r, c)
    }

    #[test]
    fn canonical_shape_matches_diagram() {
        // 朝上时：机头 (0,0)；机翼在第二行两侧；中轴三格机身；尾翼在最下一行两侧。
        let cells = [
            p(0, 2), // nose
            p(1, 0),
            p(1, 1),
            p(1, 3),
            p(1, 4),
            p(1, 2),
            p(2, 2),
            p(3, 2),
            p(3, 1),
            p(3, 3),
        ];
        let pl = Placement::from_cells(&cells).unwrap();
        assert_eq!(pl.dir, Dir::Up);
        assert_eq!(pl.nose, p(0, 2));
        assert_eq!(pl.part_at(p(0, 2)), Some(Part::Nose));
        // 中轴三格全是机身（用户纠偏：中间都是机身，重伤）
        assert_eq!(pl.part_at(p(1, 2)), Some(Part::Fuselage));
        assert_eq!(pl.part_at(p(2, 2)), Some(Part::Fuselage));
        assert_eq!(pl.part_at(p(3, 2)), Some(Part::Fuselage));
        for c in [p(1, 0), p(1, 1), p(1, 3), p(1, 4)] {
            assert_eq!(pl.part_at(c), Some(Part::Wing), "{c}");
        }
        for c in [p(3, 1), p(3, 3)] {
            assert_eq!(pl.part_at(c), Some(Part::Tail), "{c}");
        }
    }

    #[test]
    fn part_totals_are_1_4_3_2_for_every_direction() {
        for dir in Dir::ALL {
            let s = shape(dir);
            let mut n = [0usize; 4];
            for part in s.parts {
                n[match part {
                    Part::Nose => 0,
                    Part::Wing => 1,
                    Part::Fuselage => 2,
                    Part::Tail => 3,
                }] += 1;
            }
            assert_eq!(n, [1, 4, 3, 2], "{dir:?}");
            // 形状是 10 个互不相同的格
            let uniq: HashSet<(u8, u8)> = s.offsets.iter().copied().collect();
            assert_eq!(uniq.len(), PLANE_CELLS);
            // 包围盒不超过 5×5，且至少一边为 5、一边为 4
            let (h, w) = (s.h, s.w);
            assert!(h <= 5 && w <= 5);
            assert!((h == 4 && w == 5) || (h == 5 && w == 4), "{dir:?}: {h}x{w}");
            assert_eq!(s.parts[0], Part::Nose);
            assert_eq!((s.offsets[0].0, s.offsets[0].1), s.nose);
        }
    }

    #[test]
    fn four_directions_have_distinct_cell_sets() {
        let sets: Vec<Vec<(u8, u8)>> = Dir::ALL
            .iter()
            .map(|&d| {
                let mut v = shape(d).offsets.to_vec();
                v.sort_unstable();
                v
            })
            .collect();
        let uniq: HashSet<&Vec<(u8, u8)>> = sets.iter().collect();
        assert_eq!(
            uniq.len(),
            4,
            "四个朝向的格集合必须互不相同，否则无法反推机头"
        );
    }

    #[test]
    fn exactly_168_placements_all_in_bounds_and_distinct() {
        let all: Vec<Placement> = Placement::all().collect();
        assert_eq!(all.len(), 168);
        let masks: HashSet<u128> = all.iter().map(|pl| pl.mask()).collect();
        assert_eq!(masks.len(), 168, "任何两种摆法不能占同一组格子");
        for pl in &all {
            assert!(pl.in_bounds(), "{pl:?}");
            let cells = pl.cells();
            assert_eq!(cells.len(), 10);
            let uniq: HashSet<Pos> = cells.iter().copied().collect();
            assert_eq!(uniq.len(), 10);
            assert!(cells.iter().all(|c| c.in_bounds()));
            assert!(pl.mask().count_ones() == 10);
            // 机头格一定是机头
            assert_eq!(pl.part_at(pl.nose), Some(Part::Nose));
        }
        // 每个朝向 42 种
        for dir in Dir::ALL {
            assert_eq!(all.iter().filter(|pl| pl.dir == dir).count(), 42);
        }
    }

    #[test]
    fn every_placement_recognizes_back_to_itself() {
        for pl in Placement::all() {
            let cells = pl.cells();
            assert_eq!(recognize(&cells), Ok(pl), "{pl:?}");
            // 打乱输入顺序结果不变
            let mut shuffled = cells.to_vec();
            shuffled.reverse();
            shuffled.swap(0, 5);
            assert_eq!(recognize(&shuffled), Ok(pl), "{pl:?} shuffled");
            // 各部位标签跟着旋转
            let mut count = [0usize; 4];
            for c in cells {
                match pl.part_at(c).unwrap() {
                    Part::Nose => count[0] += 1,
                    Part::Wing => count[1] += 1,
                    Part::Fuselage => count[2] += 1,
                    Part::Tail => count[3] += 1,
                }
            }
            assert_eq!(count, [1, 4, 3, 2], "{pl:?}");
        }
    }

    #[test]
    fn direction_of_recognition_is_correct() {
        // 机头朝右：机头右侧是空气，机翼在机头左边一列上下伸展；用已知点手算核对。
        let pl = Placement::new(Dir::Right, p(4, 6));
        assert!(pl.in_bounds());
        let cells = pl.cells();
        // 中轴三格机身沿行方向向左延伸
        assert_eq!(pl.part_at(p(4, 6)), Some(Part::Nose));
        assert_eq!(pl.part_at(p(4, 5)), Some(Part::Fuselage));
        assert_eq!(pl.part_at(p(4, 4)), Some(Part::Fuselage));
        assert_eq!(pl.part_at(p(4, 3)), Some(Part::Fuselage));
        // 机翼在列 5 的上下两侧
        for r in [2u8, 3, 5, 6] {
            assert_eq!(pl.part_at(p(r, 5)), Some(Part::Wing), "({r},5)");
        }
        // 尾翼在列 3 的上下两侧
        assert_eq!(pl.part_at(p(3, 3)), Some(Part::Tail));
        assert_eq!(pl.part_at(p(5, 3)), Some(Part::Tail));
        assert_eq!(cells.len(), 10);
        // 反推方向一致
        assert_eq!(recognize(&cells), Ok(pl));
    }

    #[test]
    fn rejects_wrong_count_out_of_bounds_duplicates_and_non_shapes() {
        let valid = Placement::new(Dir::Up, p(0, 2)).cells();
        // 少一格
        assert_eq!(
            recognize(&valid[..9]),
            Err(ShapeError::WrongCount { got: 9 })
        );
        // 多一格
        let mut more = valid.to_vec();
        more.push(p(9, 9));
        assert_eq!(recognize(&more), Err(ShapeError::WrongCount { got: 11 }));
        // 空输入
        assert_eq!(recognize(&[]), Err(ShapeError::WrongCount { got: 0 }));
        // 越界
        let mut oob = valid.to_vec();
        oob[0] = p(0, 10);
        assert!(matches!(recognize(&oob), Err(ShapeError::OutOfBounds(_))));
        // 重复格（10 个输入只有 9 个不同格子）
        let mut dup = valid[..9].to_vec();
        dup.push(valid[1]);
        assert_eq!(recognize(&dup), Err(ShapeError::Duplicate));
        // 拼成 2×5 矩形：10 格但不是士字
        let rect: Vec<Pos> = (0..2).flat_map(|r| (0..5).map(move |c| p(r, c))).collect();
        assert_eq!(recognize(&rect), Err(ShapeError::NotAShape));
        // “工”字（上下对称，4 列宽）：不是士字
        let gong: Vec<Pos> = vec![
            p(0, 0),
            p(0, 1),
            p(0, 2),
            p(0, 3), // 上横 4
            p(1, 1),
            p(1, 2), // 中轴
            p(2, 0),
            p(2, 1),
            p(2, 2),
            p(2, 3), // 下横 4
        ];
        assert_eq!(recognize(&gong), Err(ShapeError::NotAShape));
        // 士字左右对称：把整架飞机沿机头所在的中轴镜像后，格子集合不变，识别结果相同
        let flipped: Vec<Pos> = valid
            .iter()
            .map(|pos| Pos::new(pos.r, 2 * 2 - pos.c))
            .collect();
        assert_eq!(recognize(&flipped), Ok(Placement::new(Dir::Up, p(0, 2))));
    }

    #[test]
    fn bounds_check_on_placements() {
        // 朝上：机头在中列，包围盒 4 行 × 5 列 → 机头列只能是 2..=7，行只能是 0..=6
        assert!(!Placement::new(Dir::Up, p(0, 0)).in_bounds());
        assert!(!Placement::new(Dir::Up, p(0, 1)).in_bounds());
        assert!(Placement::new(Dir::Up, p(0, 2)).in_bounds());
        assert!(Placement::new(Dir::Up, p(0, 3)).in_bounds());
        assert!(Placement::new(Dir::Up, p(0, 7)).in_bounds());
        assert!(!Placement::new(Dir::Up, p(0, 8)).in_bounds());
        assert!(Placement::new(Dir::Up, p(6, 2)).in_bounds());
        assert!(!Placement::new(Dir::Up, p(7, 2)).in_bounds());
        // 朝下：行 3..=9、列 2..=7
        assert!(Placement::new(Dir::Down, p(3, 7)).in_bounds());
        assert!(!Placement::new(Dir::Down, p(2, 7)).in_bounds());
        assert!(!Placement::new(Dir::Down, p(3, 8)).in_bounds());
        // 朝左：行 2..=7、列 0..=6
        assert!(Placement::new(Dir::Left, p(2, 4)).in_bounds());
        assert!(!Placement::new(Dir::Left, p(1, 4)).in_bounds());
        assert!(!Placement::new(Dir::Left, p(2, 7)).in_bounds());
    }

    #[test]
    fn part_totals_constant_is_consistent() {
        assert_eq!(PART_TOTALS.iter().map(|x| x.1).sum::<usize>(), PLANE_CELLS);
        let pl = Placement::new(Dir::Left, p(2, 4));
        assert_eq!(pl.part_counts(), [1, 4, 3, 2]);
    }
}
