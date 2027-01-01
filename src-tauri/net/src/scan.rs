//! Subnet scan ranges (the only "heavy" discovery channel, off unless the user
//! configures ranges on purpose).
//!
//! Accepted syntax:
//! * CIDR:   `10.23.0.0/24` (network and broadcast addresses of prefixes <= /30 are skipped)
//! * Span:   `10.23.45.1-10.23.45.254` (inclusive)
//! * Single: `10.23.45.7`
//!
//! A single round never probes more than `MAX_SCAN_ADDRS` addresses.

use std::fmt;
use std::net::Ipv4Addr;

pub const MAX_SCAN_ADDRS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeSpec {
    Cidr { base: Ipv4Addr, prefix: u8 },
    Span { start: Ipv4Addr, end: Ipv4Addr },
    Single(Ipv4Addr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanError {
    BadFormat,
    BadPrefix(u8),
    RangeTooLarge { count: usize, max: usize },
    Reversed,
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanError::BadFormat => write!(
                f,
                "expected CIDR (10.0.0.0/24), range (10.0.0.1-10.0.0.254) or a single IPv4 address"
            ),
            ScanError::BadPrefix(p) => write!(f, "prefix /{p} is out of range (0-32)"),
            ScanError::RangeTooLarge { count, max } => {
                write!(f, "range has {count} addresses, limit is {max}")
            }
            ScanError::Reversed => write!(f, "range start is after its end"),
        }
    }
}

pub fn parse_spec(text: &str) -> Result<RangeSpec, ScanError> {
    let t = text.trim();
    if t.is_empty() {
        return Err(ScanError::BadFormat);
    }
    if let Some((ip_part, prefix_part)) = t.split_once('/') {
        let ip: Ipv4Addr = ip_part.trim().parse().map_err(|_| ScanError::BadFormat)?;
        let prefix: u8 = prefix_part
            .trim()
            .parse()
            .map_err(|_| ScanError::BadFormat)?;
        if prefix > 32 {
            return Err(ScanError::BadPrefix(prefix));
        }
        let mask = mask_for(prefix);
        let base = Ipv4Addr::from(u32::from(ip) & mask);
        return Ok(RangeSpec::Cidr { base, prefix });
    }
    if let Some((a, b)) = t.split_once('-') {
        let start: Ipv4Addr = a.trim().parse().map_err(|_| ScanError::BadFormat)?;
        let end: Ipv4Addr = b.trim().parse().map_err(|_| ScanError::BadFormat)?;
        if u32::from(start) > u32::from(end) {
            return Err(ScanError::Reversed);
        }
        return Ok(RangeSpec::Span { start, end });
    }
    let ip: Ipv4Addr = t.parse().map_err(|_| ScanError::BadFormat)?;
    Ok(RangeSpec::Single(ip))
}

pub fn mask_for(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix)
    }
}

/// Number of addresses a spec would probe.
pub fn spec_len(spec: RangeSpec) -> usize {
    match spec {
        RangeSpec::Single(_) => 1,
        RangeSpec::Cidr { prefix, .. } => {
            let hosts = 1u64 << (32 - prefix as u32);
            if prefix <= 30 {
                (hosts - 2) as usize
            } else {
                hosts as usize
            }
        }
        RangeSpec::Span { start, end } => (u32::from(end) - u32::from(start)) as usize + 1,
    }
}

pub fn expand(spec: RangeSpec, limit: usize) -> Result<Vec<Ipv4Addr>, ScanError> {
    let cap = limit.min(MAX_SCAN_ADDRS);
    let n = spec_len(spec);
    if n > cap {
        return Err(ScanError::RangeTooLarge { count: n, max: cap });
    }
    let mut out = Vec::with_capacity(n);
    match spec {
        RangeSpec::Single(ip) => out.push(ip),
        RangeSpec::Cidr { base, prefix } => {
            let start = u32::from(base);
            let hosts = 1u64 << (32 - prefix as u32);
            let (lo, hi) = if prefix <= 30 {
                (start + 1, start + hosts as u32 - 2)
            } else {
                (start, start + hosts as u32 - 1)
            };
            for v in lo..=hi {
                out.push(Ipv4Addr::from(v));
            }
        }
        RangeSpec::Span { start, end } => {
            for v in u32::from(start)..=u32::from(end) {
                out.push(Ipv4Addr::from(v));
            }
        }
    }
    Ok(out)
}

/// Parse a user-entered multi-range string (comma, semicolon or newline separated)
/// and expand it, enforcing `MAX_SCAN_ADDRS` across all ranges together.
pub fn parse_scan_list(text: &str) -> Result<Vec<Ipv4Addr>, ScanError> {
    let mut out = Vec::new();
    for part in text
        .split([',', ';', '\n', '\r'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let spec = parse_spec(part)?;
        let addrs = expand(spec, MAX_SCAN_ADDRS.saturating_sub(out.len()))?;
        out.extend(addrs);
        if out.len() > MAX_SCAN_ADDRS {
            return Err(ScanError::RangeTooLarge {
                count: out.len(),
                max: MAX_SCAN_ADDRS,
            });
        }
    }
    if out.is_empty() {
        return Err(ScanError::BadFormat);
    }
    out.sort_unstable_by_key(|ip| u32::from(*ip));
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cidr_24_gives_254_hosts_without_network_or_broadcast() {
        let addrs = parse_scan_list("10.23.0.0/24").unwrap();
        assert_eq!(addrs.len(), 254);
        assert_eq!(addrs[0], Ipv4Addr::new(10, 23, 0, 1));
        assert_eq!(addrs[253], Ipv4Addr::new(10, 23, 0, 254));
    }

    #[test]
    fn span_is_inclusive() {
        let addrs = parse_scan_list("10.23.45.1-10.23.45.254").unwrap();
        assert_eq!(addrs.len(), 254);
        assert_eq!(addrs[0], Ipv4Addr::new(10, 23, 45, 1));
        assert_eq!(addrs[253], Ipv4Addr::new(10, 23, 45, 254));
    }

    #[test]
    fn host_bits_in_cidr_are_normalized() {
        let spec = parse_spec("10.23.45.77/24").unwrap();
        assert_eq!(
            spec,
            RangeSpec::Cidr {
                base: Ipv4Addr::new(10, 23, 45, 0),
                prefix: 24
            }
        );
    }

    #[test]
    fn slash_31_and_32_keep_all_addresses() {
        assert_eq!(
            expand(parse_spec("10.0.0.0/31").unwrap(), 10)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            expand(parse_spec("10.0.0.7/32").unwrap(), 10)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn rejects_ranges_over_limit() {
        // /20 has 4094 hosts: allowed; /19 has 8190: rejected.
        assert_eq!(spec_len(parse_spec("10.0.0.0/20").unwrap()), 4094);
        assert!(matches!(
            parse_spec("10.0.0.0/19").map(|s| expand(s, MAX_SCAN_ADDRS)),
            Ok(Err(ScanError::RangeTooLarge { .. }))
        ));
        assert!(matches!(
            expand(parse_spec("10.0.0.0/16").unwrap(), MAX_SCAN_ADDRS),
            Err(ScanError::RangeTooLarge { .. })
        ));
    }

    #[test]
    fn combined_list_is_capped_across_ranges() {
        let ok = parse_scan_list("10.0.0.0/24\n10.0.1.0/24").unwrap();
        assert_eq!(ok.len(), 508);
        let too_big = parse_scan_list("10.0.0.0/24, 10.1.0.1-10.1.20.0");
        assert!(matches!(too_big, Err(ScanError::RangeTooLarge { .. })));
    }

    #[test]
    fn rejects_bad_syntax() {
        assert_eq!(parse_spec(""), Err(ScanError::BadFormat));
        assert_eq!(parse_spec("hello"), Err(ScanError::BadFormat));
        assert_eq!(parse_spec("10.0.0.0/33"), Err(ScanError::BadPrefix(33)));
        assert_eq!(parse_spec("10.0.0.9-10.0.0.1"), Err(ScanError::Reversed));
        assert_eq!(parse_spec("10.0.0.1-"), Err(ScanError::BadFormat));
        assert!(parse_scan_list(" , ; ").is_err());
    }
}
