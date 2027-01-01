//! 固定种子的可复现随机数（测试、模拟与机器人用；正式掷骰走系统随机数）。

/// 最小随机数接口。
pub trait Rng {
    fn next_u64(&mut self) -> u64;

    /// `0..n` 均匀随机（拒绝采样，无取模偏差）。
    fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "below(0)");
        let n = n as u64;
        // 2^64 mod n：落在 [0, t) 的值会导致取模偏差，丢掉
        let t = (0u64.wrapping_sub(n)) % n;
        loop {
            let v = self.next_u64();
            if v >= t {
                return (v % n) as u32;
            }
        }
    }

    /// `lo..=hi` 闭区间均匀随机。
    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        assert!(lo <= hi);
        lo + self.below(hi - lo + 1)
    }

    /// 从切片中均匀取一个元素（切片非空）。
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u32) as usize]
    }
}

/// SplitMix64：小而快、统计性质良好、跨平台结果一致。
#[derive(Clone, Debug)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub const fn new(seed: u64) -> Self {
        SplitMix64 { state: seed }
    }
}

impl Rng for SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_for_same_seed() {
        let mut a = SplitMix64::new(42);
        let mut b = SplitMix64::new(42);
        let va: Vec<u64> = (0..16).map(|_| a.next_u64()).collect();
        let vb: Vec<u64> = (0..16).map(|_| b.next_u64()).collect();
        assert_eq!(va, vb);
        let mut c = SplitMix64::new(43);
        assert_ne!(c.next_u64(), va[0]);
    }

    #[test]
    fn below_stays_in_range_and_covers_all_values() {
        let mut rng = SplitMix64::new(7);
        let mut seen = [false; 6];
        for _ in 0..2000 {
            let v = rng.below(6);
            assert!(v < 6);
            seen[v as usize] = true;
        }
        assert!(seen.iter().all(|&x| x));
    }

    #[test]
    fn range_inclusive_and_pick() {
        let mut rng = SplitMix64::new(99);
        for _ in 0..1000 {
            let v = rng.range(1, 6);
            assert!((1..=6).contains(&v));
        }
        let items = ['a', 'b', 'c'];
        let got = *rng.pick(&items);
        assert!(items.contains(&got));
    }
}
