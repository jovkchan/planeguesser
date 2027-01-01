//! 棋盘坐标：10×10，列 A–J，行 1–10。
//!
//! 内部一律用 `(r, c)`：`r` 是行（0 对应第 1 行），`c` 是列（0 对应 A 列）。
//! 对外显示坐标如 `F7` = 列 F、行 7 → `Pos { r: 6, c: 5 }`。

use serde::{Deserialize, Serialize};

/// 棋盘边长（格）。
pub const SIZE: usize = 10;
/// 棋盘总格数。
pub const CELLS: usize = SIZE * SIZE;

/// 棋盘上的一格。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Pos {
    pub r: u8,
    pub c: u8,
}

impl Pos {
    pub const fn new(r: u8, c: u8) -> Self {
        Pos { r, c }
    }

    /// 是否在 10×10 棋盘内。
    pub const fn in_bounds(self) -> bool {
        (self.r as usize) < SIZE && (self.c as usize) < SIZE
    }

    /// 0..100 的一维下标（行优先）。调用前应确保在界内。
    pub const fn idx(self) -> usize {
        self.r as usize * SIZE + self.c as usize
    }

    /// 由一维下标还原坐标。
    pub fn from_idx(i: usize) -> Option<Pos> {
        if i < CELLS {
            Some(Pos::new((i / SIZE) as u8, (i % SIZE) as u8))
        } else {
            None
        }
    }

    /// 解析坐标纸写法，如 `"F7"`（大小写不敏感，允许首尾空格）。
    pub fn parse(s: &str) -> Option<Pos> {
        let s = s.trim().to_ascii_uppercase();
        let bytes = s.as_bytes();
        if bytes.len() < 2 || bytes.len() > 3 {
            return None;
        }
        let col = bytes[0];
        if !(b'A'..=b'J').contains(&col) {
            return None;
        }
        let rest = &s[1..];
        if !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let row: u8 = rest.parse().ok()?;
        if !(1..=10).contains(&row) {
            return None;
        }
        Some(Pos::new(row - 1, col - b'A'))
    }

    /// 坐标纸写法，如 `F7`。
    pub fn label(self) -> String {
        format!("{}{}", (b'A' + self.c) as char, self.r + 1)
    }

    /// 该格的 8 邻域（不含自身，不含越界格）。
    pub fn neighbors8(self) -> Vec<Pos> {
        let mut out = Vec::with_capacity(8);
        for dr in -1i32..=1 {
            for dc in -1i32..=1 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let rr = self.r as i32 + dr;
                let cc = self.c as i32 + dc;
                if (0..SIZE as i32).contains(&rr) && (0..SIZE as i32).contains(&cc) {
                    out.push(Pos::new(rr as u8, cc as u8));
                }
            }
        }
        out
    }
}

impl std::fmt::Display for Pos {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_label_roundtrip() {
        let cases = [
            ("A1", 0, 0),
            ("F7", 6, 5),
            ("J10", 9, 9),
            ("a1", 0, 0),
            (" j10 ", 9, 9),
        ];
        for (s, r, c) in cases {
            let p = Pos::parse(s).unwrap();
            assert_eq!((p.r, p.c), (r, c), "parse {s}");
        }
        for p in [Pos::new(0, 0), Pos::new(6, 5), Pos::new(9, 9)] {
            assert_eq!(Pos::parse(&p.label()), Some(p));
        }
    }

    #[test]
    fn parse_rejects_bad_input() {
        for s in ["", "K1", "A0", "A11", "1A", "F", "+7", "F-7", "F7x", "FF"] {
            assert!(Pos::parse(s).is_none(), "should reject {s:?}");
        }
    }

    #[test]
    fn idx_roundtrip_and_bounds() {
        for i in 0..CELLS {
            let p = Pos::from_idx(i).unwrap();
            assert!(p.in_bounds());
            assert_eq!(p.idx(), i);
        }
        assert_eq!(Pos::from_idx(100), None);
        assert!(!Pos::new(0, 10).in_bounds());
        assert!(!Pos::new(10, 0).in_bounds());
    }

    #[test]
    fn neighbors_corner_has_three() {
        assert_eq!(Pos::new(0, 0).neighbors8().len(), 3);
        assert_eq!(Pos::new(4, 4).neighbors8().len(), 8);
        assert!(Pos::new(0, 0).neighbors8().iter().all(|p| p.in_bounds()));
    }
}
