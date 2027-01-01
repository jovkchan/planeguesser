//! Manual probe tool for the discovery prototype.
//!
//! Examples (run inside src-tauri):
//!   cargo run -p gws-net --example probe_demo -- ifaces
//!   cargo run -p gws-net --example probe_demo -- listen --port 47800 --ms 4000
//!   cargo run -p gws-net --example probe_demo -- probe 127.0.0.1:47800 --ms 1500
//!   cargo run -p gws-net --example probe_demo -- probe 127.0.0.1:47800 --want room --code 482917
//!   cargo run -p gws-net --example probe_demo -- lan --ms 4000
//!   cargo run -p gws-net --example probe_demo -- scan --ms 6000
//!
//! `listen` + `probe` demonstrate the unicast cross-subnet path on one machine.
//! `lan` binds the real port 47800 and sends multicast/broadcast announcements;
//! run it on two machines in the same office Wi-Fi to see whether they meet.
//! `scan` probes the subnet(s) derived from this machine's own interface
//! addresses (whatever they are: 192.168.x at home, 10.x in the office).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use gws_net::{
    Advert, Command, Discovery, EngineConfig, Event, IfaceInfo, MAX_SCAN_ADDRS, PROTO, RoomAdvert,
    RulesetName, Want, auto_scan_ranges, eligible_interfaces, parse_ranges, spec_len,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("usage: probe_demo <ifaces|listen|probe|lan|scan> [options]");
        std::process::exit(2);
    };
    let rest = &args[1..];
    match cmd {
        "ifaces" => ifaces(),
        "listen" => listen(rest),
        "probe" => probe(rest),
        "lan" => lan(rest),
        "scan" => scan(rest),
        other => {
            eprintln!("unknown command {other}");
            std::process::exit(2);
        }
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn has(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn num(args: &[String], name: &str, default: u64) -> u64 {
    flag(args, name)
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn make_room(code: &str) -> Option<RoomAdvert> {
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        eprintln!("--room needs exactly 6 digits, got {code:?}");
        std::process::exit(2);
    }
    Some(RoomAdvert {
        code: code.into(),
        port: 17890,
        players: 1,
        capacity: 8,
        joinable: true,
        ruleset: RulesetName::Structural,
        host_ready: false,
        guest_ready: false,
    })
}

fn ifaces() {
    let list = eligible_interfaces();
    if list.is_empty() {
        println!("no eligible physical IPv4 interfaces found");
    }
    for i in &list {
        println!(
            "iface {} ip={} netmask={} broadcast={:?}",
            i.name,
            i.ip,
            i.netmask,
            i.broadcast
                .map(|b| b.to_string())
                .unwrap_or_else(|| "-".into())
        );
    }
}

fn print_event(ev: Event) {
    match ev {
        Event::Peer(p) => println!(
            "PEER node={} addr={} fp4={} last_seen={}",
            p.node_id,
            p.addr,
            p.fp4.as_deref().unwrap_or("-"),
            p.last_seen_secs
        ),
        Event::Bye { addr, node_id } => println!("BYE node={node_id} addr={addr}"),
        Event::ScanFinished {
            probed,
            replied,
            elapsed_ms,
        } => {
            println!("SCAN done probed={probed} replied={replied} elapsed_ms={elapsed_ms}")
        }
        Event::ScanStarted { addresses } => {
            println!("SCAN start targeting {addresses} addresses")
        }
        Event::Warning(w) => println!("WARN {w:?}"),
        Event::Error(e) => println!("ERROR {e}"),
    }
}

fn pump(d: &Discovery, dur: Duration) {
    let deadline = Instant::now() + dur;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        if let Some(ev) = d.recv_timeout(left.min(Duration::from_millis(200))) {
            print_event(ev);
        }
    }
}

fn node_id(args: &[String], fallback: &str) -> String {
    flag(args, "--node").unwrap_or_else(|| fallback.to_string())
}

fn listen(args: &[String]) {
    let port: u16 = num(args, "--port", 47800) as u16;
    let ms = num(args, "--ms", 4000);
    let mut cfg = EngineConfig::lan(&node_id(args, "b0b0b0b0"), 17890);
    cfg.bind = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    cfg.lan = false;
    cfg.stealth = has(args, "--stealth");
    cfg.fp4 = flag(args, "--fp4").or_else(|| Some("7F3A".into()));
    if let Some(code) = flag(args, "--room") {
        cfg.room = make_room(&code);
    }
    let d = Discovery::start(cfg).expect("bind failed");
    println!(
        "listening on {} stealth={} ; waiting {} ms",
        d.local_addr(),
        has(args, "--stealth"),
        ms
    );
    pump(&d, Duration::from_millis(ms));
    d.shutdown();
}

fn probe(args: &[String]) {
    let Some(target) = args.first().filter(|a| !a.starts_with("--")).cloned() else {
        eprintln!(
            "usage: probe <ip:port> [--want lobby|room] [--code 482917] [--scan CIDR|a-b] [--ms 1500]"
        );
        std::process::exit(2);
    };
    let addr: SocketAddr = target.parse().unwrap_or_else(|_| {
        eprintln!("bad address {target:?}");
        std::process::exit(2);
    });
    let ms = num(args, "--ms", 1500);
    let want = if flag(args, "--want").as_deref() == Some("room") {
        Want::Room
    } else {
        Want::Lobby
    };
    let code = flag(args, "--code");
    if want == Want::Room && code.is_none() {
        eprintln!("--want room needs --code 482917");
        std::process::exit(2);
    }
    let mut cfg = EngineConfig::loopback(&node_id(args, "a0a0a0a0"), 17891);
    cfg.fp4 = Some("1A2B".into());
    let d = Discovery::start(cfg).expect("bind failed");
    println!("prober on {} -> {addr} want={want:?}", d.local_addr());
    if let Some(scan) = flag(args, "--scan") {
        match parse_ranges(&scan) {
            Ok(addrs) => {
                println!("scan range {} -> {} addresses", scan.trim(), addrs.len());
                d.send(Command::SetScan(
                    scan.split([',', ';', '\n'])
                        .filter(|s| !s.trim().is_empty())
                        .filter_map(|s| gws_net::parse_spec(s).ok())
                        .collect(),
                ));
                d.send(Command::ScanNow);
            }
            Err(e) => eprintln!("bad --scan: {e}"),
        }
    }
    d.send(Command::Probe { addr, want, code });
    pump(&d, Duration::from_millis(ms));
    let peers = d.peers();
    println!("peers learned: {}", peers.len());
    for p in peers {
        println!(
            "  {} node={} fp4={}",
            p.addr,
            p.node_id,
            p.fp4.as_deref().unwrap_or("-")
        );
    }
    d.shutdown();
}

fn print_derived_scan(ifaces: &[IfaceInfo]) {
    let ranges = auto_scan_ranges(ifaces, MAX_SCAN_ADDRS);
    if ranges.is_empty() {
        println!("no subnet could be derived from local interfaces");
    }
    for r in &ranges {
        println!("derived scan range {r:?} -> {} addresses", spec_len(*r));
    }
}

fn scan(args: &[String]) {
    let ms = num(args, "--ms", 6000);
    let ifs = eligible_interfaces();
    for i in &ifs {
        println!(
            "iface {} ip={} netmask={} broadcast={:?}",
            i.name, i.ip, i.netmask, i.broadcast
        );
    }
    print_derived_scan(&ifs);
    let mut cfg = EngineConfig::lan(&node_id(args, "5ca55000"), 17890);
    cfg.stealth = has(args, "--stealth");
    cfg.fp4 = Some("7F3A".into());
    let d = match Discovery::start(cfg) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("bind 0.0.0.0:47800 failed: {e}");
            eprintln!("hint: is another instance already running?");
            std::process::exit(1);
        }
    };
    println!(
        "scanning local subnets from {} ; {} ms (listeners on UDP 47800 should answer)",
        d.local_addr(),
        ms
    );
    // No SetScan: ScanNow derives the ranges from the interfaces above.
    d.send(Command::ScanNow);
    pump(&d, Duration::from_millis(ms));
    println!("peers learned: {}", d.peers().len());
    d.shutdown();
}

fn lan(args: &[String]) {
    let ms = num(args, "--ms", 4000);
    let mut cfg = EngineConfig::lan(&node_id(args, "b0b0b0b0"), 17890);
    cfg.fp4 = flag(args, "--fp4").or_else(|| Some("7F3A".into()));
    if let Some(code) = flag(args, "--room") {
        cfg.room = make_room(&code);
    }
    println!("verifying wire format with a dry-run encode...");
    let demo = Advert {
        is_reply: false,
        node_id: cfg.node_id.clone(),
        proto: PROTO,
        lobby_port: cfg.lobby_port,
        fp4: cfg.fp4.clone(),
        room: cfg.room.clone(),
    };
    println!(
        "announce packet: {}",
        String::from_utf8_lossy(&demo.to_bytes().unwrap_or_default())
    );
    let ifs = eligible_interfaces();
    for i in &ifs {
        println!("iface {} ip={} broadcast={:?}", i.name, i.ip, i.broadcast);
    }
    let d = match Discovery::start(cfg) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("bind 0.0.0.0:47800 failed: {e}");
            eprintln!("hint: is another instance already running?");
            std::process::exit(1);
        }
    };
    println!(
        "LAN mode on {} (multicast 239.255.42.99 TTL 4 + directed broadcast), {} ms",
        d.local_addr(),
        ms
    );
    d.send(Command::Refresh);
    pump(&d, Duration::from_millis(ms));
    println!("peers learned: {}", d.peers().len());
    d.shutdown();
}
