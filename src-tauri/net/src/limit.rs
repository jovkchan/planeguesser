//! Per-source rate limiting for discovery traffic.
//!
//! Two independent gates, both keyed by source IP and both time-injected so they can
//! be tested deterministically:
//! * `ReplyGate`  - at most 8 replies to one source inside 10 seconds (anti-amplification).
//! * `ProbeRate`  - at most 20 incoming probes per second from one source (anti-scan noise).

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant};

pub const REPLY_MAX: usize = 8;
pub const REPLY_WINDOW: Duration = Duration::from_secs(10);
pub const PROBE_MAX: usize = 20;
pub const PROBE_WINDOW: Duration = Duration::from_secs(1);

#[derive(Debug, Clone)]
pub struct SlidingGate {
    max: usize,
    window: Duration,
    hits: HashMap<IpAddr, VecDeque<Instant>>,
}

impl SlidingGate {
    pub fn new(max: usize, window: Duration) -> Self {
        Self {
            max,
            window,
            hits: HashMap::new(),
        }
    }

    /// Record one event for `ip` at `now`; returns `false` when the budget is exhausted.
    pub fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        let q = self.hits.entry(ip).or_default();
        while let Some(front) = q.front() {
            if now.duration_since(*front) >= self.window {
                q.pop_front();
            } else {
                break;
            }
        }
        if q.len() >= self.max {
            return false;
        }
        q.push_back(now);
        true
    }

    /// Forget sources with no recent hits (keeps the map from growing without bound).
    pub fn prune(&mut self, now: Instant) {
        self.hits.retain(|_, q| {
            q.back()
                .is_some_and(|last| now.duration_since(*last) < self.window)
        });
    }

    pub fn tracked_sources(&self) -> usize {
        self.hits.len()
    }
}

pub fn reply_gate() -> SlidingGate {
    SlidingGate::new(REPLY_MAX, REPLY_WINDOW)
}

pub fn probe_rate() -> SlidingGate {
    SlidingGate::new(PROBE_MAX, PROBE_WINDOW)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn ip(last: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(10, 0, 0, last))
    }

    #[test]
    fn reply_gate_allows_eight_per_ten_seconds_per_source() {
        let mut gate = reply_gate();
        let t0 = Instant::now();
        let a = ip(1);
        let b = ip(2);
        for i in 0..REPLY_MAX {
            assert!(
                gate.allow(a, t0 + Duration::from_millis(i as u64)),
                "hit {i}"
            );
        }
        assert!(!gate.allow(a, t0 + Duration::from_millis(100)));
        // Another source has its own budget.
        assert!(gate.allow(b, t0 + Duration::from_millis(100)));
        // Once the oldest hit leaves the 10 s window, one more reply is allowed...
        assert!(gate.allow(a, t0 + REPLY_WINDOW));
        // ...but the budget is full again immediately afterwards.
        assert!(!gate.allow(a, t0 + REPLY_WINDOW));
        // One millisecond later the second-oldest hit expires as well.
        assert!(gate.allow(a, t0 + REPLY_WINDOW + Duration::from_millis(1)));
    }

    #[test]
    fn probe_rate_allows_twenty_per_second_then_blocks() {
        let mut gate = probe_rate();
        let t0 = Instant::now();
        let src = ip(9);
        for i in 0..PROBE_MAX {
            assert!(
                gate.allow(src, t0 + Duration::from_millis(i as u64 * 10)),
                "probe {i}"
            );
        }
        assert!(!gate.allow(src, t0 + Duration::from_millis(250)));
        assert!(gate.allow(src, t0 + PROBE_WINDOW));
    }

    #[test]
    fn prune_drops_idle_sources() {
        let mut gate = reply_gate();
        let t0 = Instant::now();
        for i in 0..50u8 {
            assert!(gate.allow(ip(i), t0));
        }
        assert_eq!(gate.tracked_sources(), 50);
        gate.prune(t0 + Duration::from_secs(11));
        assert_eq!(gate.tracked_sources(), 0);
    }
}
