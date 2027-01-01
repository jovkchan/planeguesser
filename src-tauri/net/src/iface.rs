//! Choosing which network interfaces discovery should use.
//!
//! Loopback, link-local and virtual adapters (loopback/VPN/VM/Docker style) are
//! filtered out so announcements do not leak into tunnels or container networks.

use std::net::Ipv4Addr;

use if_addrs::{IfAddr, get_if_addrs};

use crate::scan::{MAX_SCAN_ADDRS, RangeSpec, mask_for, spec_len};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfaceInfo {
    pub name: String,
    pub ip: Ipv4Addr,
    pub broadcast: Option<Ipv4Addr>,
    pub netmask: Ipv4Addr,
}

const VIRTUAL_HINTS: &[&str] = &[
    "loopback",
    "virtual",
    "vmware",
    "vbox",
    "virtualbox",
    "docker",
    "hyper-v",
    "vethernet",
    "wsl",
    "tailscale",
    "zerotier",
    "wireguard",
    "wintun",
    "hamachi",
    "radmin",
    "tap",
    "tun",
    "bluetooth",
    "npcap",
    "vpn",
    "teredo",
    "isatap",
];

pub fn is_virtual_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    VIRTUAL_HINTS.iter().any(|h| n.contains(h))
}

pub fn is_usable_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_unspecified()
        && !ip.is_broadcast()
        && !ip.is_multicast()
}

/// Number of leading one bits in a netmask (`255.255.255.0` -> 24).
pub fn prefix_from_netmask(netmask: Ipv4Addr) -> u8 {
    u32::from(netmask).leading_ones() as u8
}

/// The CIDR block a local address sits in, derived from its own netmask.
/// Returns `None` for a missing mask (`0.0.0.0`), which would mean "the whole
/// internet" and is never something we want to probe.
pub fn subnet_range(ip: Ipv4Addr, netmask: Ipv4Addr) -> Option<RangeSpec> {
    let prefix = prefix_from_netmask(netmask);
    if prefix == 0 {
        return None;
    }
    let base = Ipv4Addr::from(u32::from(ip) & mask_for(prefix));
    Some(RangeSpec::Cidr { base, prefix })
}

/// Scan ranges derived only from the machine's own addresses — no private range
/// (10.x, 172.16.x, 192.168.x ...) is ever assumed. Each interface contributes the
/// subnet it is actually on; when that subnet holds more than `cap` addresses
/// (a /16 or /8 office network), we narrow to the largest aligned block around
/// the local address that still fits the cap (e.g. a /20 holding at most 4094).
pub fn auto_scan_ranges(ifaces: &[IfaceInfo], cap: usize) -> Vec<RangeSpec> {
    let cap = cap.clamp(1, MAX_SCAN_ADDRS);
    let mut out: Vec<RangeSpec> = Vec::new();
    for iface in ifaces {
        let Some(RangeSpec::Cidr { prefix, .. }) = subnet_range(iface.ip, iface.netmask) else {
            continue;
        };
        let mut narrow = prefix;
        while narrow < 32
            && spec_len(RangeSpec::Cidr {
                base: Ipv4Addr::UNSPECIFIED,
                prefix: narrow,
            }) > cap
        {
            narrow += 1;
        }
        let spec = if narrow == prefix {
            subnet_range(iface.ip, iface.netmask).expect("checked above")
        } else {
            RangeSpec::Cidr {
                base: Ipv4Addr::from(u32::from(iface.ip) & mask_for(narrow)),
                prefix: narrow,
            }
        };
        if !out.contains(&spec) {
            out.push(spec);
        }
    }
    out
}

/// `auto_scan_ranges` over the current machine's eligible interfaces.
pub fn auto_scan_ranges_now(cap: usize) -> Vec<RangeSpec> {
    auto_scan_ranges(&eligible_interfaces(), cap)
}

/// Physical-looking IPv4 interfaces that can carry discovery traffic.
pub fn eligible_interfaces() -> Vec<IfaceInfo> {
    let Ok(list) = get_if_addrs() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for iface in list {
        if is_virtual_name(&iface.name) {
            continue;
        }
        if let IfAddr::V4(v4) = iface.addr
            && is_usable_ipv4(v4.ip)
        {
            out.push(IfaceInfo {
                name: iface.name,
                ip: v4.ip,
                broadcast: v4.broadcast,
                netmask: v4.netmask,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_names_are_detected() {
        assert!(is_virtual_name("vEthernet (WSL)"));
        assert!(is_virtual_name("VMware Network Adapter VMnet8"));
        assert!(is_virtual_name("Tailscale"));
        assert!(is_virtual_name("Loopback Pseudo-Interface 1"));
        assert!(!is_virtual_name("WLAN"));
        assert!(!is_virtual_name("Wi-Fi"));
        assert!(!is_virtual_name("Ethernet"));
        assert!(!is_virtual_name("以太网"));
    }

    #[test]
    fn loopback_and_link_local_are_not_usable() {
        assert!(!is_usable_ipv4(Ipv4Addr::new(127, 0, 0, 1)));
        assert!(!is_usable_ipv4(Ipv4Addr::new(169, 254, 10, 20)));
        assert!(!is_usable_ipv4(Ipv4Addr::new(0, 0, 0, 0)));
        assert!(!is_usable_ipv4(Ipv4Addr::new(224, 0, 0, 251)));
        assert!(is_usable_ipv4(Ipv4Addr::new(10, 23, 45, 60)));
        assert!(is_usable_ipv4(Ipv4Addr::new(192, 168, 1, 5)));
        assert!(is_usable_ipv4(Ipv4Addr::new(172, 16, 5, 9)));
    }

    fn iface(ip: [u8; 4], mask: [u8; 4]) -> IfaceInfo {
        IfaceInfo {
            name: "test0".into(),
            ip: Ipv4Addr::from(ip),
            broadcast: None,
            netmask: Ipv4Addr::from(mask),
        }
    }

    #[test]
    fn prefix_comes_from_the_netmask_bits() {
        assert_eq!(prefix_from_netmask(Ipv4Addr::new(255, 255, 255, 0)), 24);
        assert_eq!(prefix_from_netmask(Ipv4Addr::new(255, 255, 252, 0)), 22);
        assert_eq!(prefix_from_netmask(Ipv4Addr::new(255, 0, 0, 0)), 8);
        assert_eq!(prefix_from_netmask(Ipv4Addr::new(255, 255, 255, 252)), 30);
        assert_eq!(prefix_from_netmask(Ipv4Addr::new(255, 255, 255, 255)), 32);
        assert_eq!(prefix_from_netmask(Ipv4Addr::new(0, 0, 0, 0)), 0);
    }

    #[test]
    fn subnet_range_follows_whatever_private_range_we_are_on() {
        // Home Wi-Fi: 192.168.1.0/24 — nothing about 10.x is assumed.
        assert_eq!(
            subnet_range(
                Ipv4Addr::new(192, 168, 1, 224),
                Ipv4Addr::new(255, 255, 255, 0)
            ),
            Some(RangeSpec::Cidr {
                base: Ipv4Addr::new(192, 168, 1, 0),
                prefix: 24
            })
        );
        // Office: 10.5.12.33 on a /22.
        assert_eq!(
            subnet_range(
                Ipv4Addr::new(10, 5, 12, 33),
                Ipv4Addr::new(255, 255, 252, 0)
            ),
            Some(RangeSpec::Cidr {
                base: Ipv4Addr::new(10, 5, 12, 0),
                prefix: 22
            })
        );
        // 172.16/12 and carrier-grade 100.64/10 work the same way.
        assert_eq!(
            subnet_range(Ipv4Addr::new(172, 20, 3, 9), Ipv4Addr::new(255, 240, 0, 0)),
            Some(RangeSpec::Cidr {
                base: Ipv4Addr::new(172, 16, 0, 0),
                prefix: 12
            })
        );
        // Loopback /30 is derived too (used by tests with an injected interface).
        assert_eq!(
            subnet_range(
                Ipv4Addr::new(127, 0, 0, 3),
                Ipv4Addr::new(255, 255, 255, 252)
            ),
            Some(RangeSpec::Cidr {
                base: Ipv4Addr::new(127, 0, 0, 0),
                prefix: 30
            })
        );
        // No mask configured -> nothing to derive.
        assert_eq!(
            subnet_range(Ipv4Addr::new(192, 168, 1, 5), Ipv4Addr::new(0, 0, 0, 0)),
            None
        );
    }

    #[test]
    fn auto_ranges_use_local_subnets_and_narrow_oversized_ones() {
        let list = vec![
            iface([192, 168, 1, 224], [255, 255, 255, 0]), // /24 fits as-is
            iface([10, 5, 12, 33], [255, 255, 252, 0]),    // /22 = 1022 hosts fits
            iface([10, 1, 2, 3], [255, 0, 0, 0]),          // /8 is too big -> /20 around host
            iface([192, 168, 1, 99], [255, 255, 255, 0]),  // duplicate subnet
            iface([0, 0, 0, 0], [0, 0, 0, 0]),             // no mask -> skipped
        ];
        let ranges = auto_scan_ranges(&list, MAX_SCAN_ADDRS);
        assert_eq!(
            ranges,
            vec![
                RangeSpec::Cidr {
                    base: Ipv4Addr::new(192, 168, 1, 0),
                    prefix: 24
                },
                RangeSpec::Cidr {
                    base: Ipv4Addr::new(10, 5, 12, 0),
                    prefix: 22
                },
                RangeSpec::Cidr {
                    base: Ipv4Addr::new(10, 1, 0, 0),
                    prefix: 20
                },
            ]
        );
        // Every derived range stays within the cap.
        for r in &ranges {
            assert!(spec_len(*r) <= MAX_SCAN_ADDRS);
        }
        assert!(auto_scan_ranges(&[], MAX_SCAN_ADDRS).is_empty());
    }

    #[test]
    fn auto_ranges_honour_smaller_caps() {
        let list = vec![iface([192, 168, 1, 224], [255, 255, 255, 0])];
        // /24 has 254 hosts (>100) -> /25 has 126 (>100) -> /26 has 62 (fits);
        // the block is the /26 that contains the local address 192.168.1.224.
        assert_eq!(
            auto_scan_ranges(&list, 100),
            vec![RangeSpec::Cidr {
                base: Ipv4Addr::new(192, 168, 1, 192),
                prefix: 26
            }]
        );
    }
}
