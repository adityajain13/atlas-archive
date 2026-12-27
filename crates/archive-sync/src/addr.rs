//! Which addresses may talk to us: private, link-local and loopback only.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// True for IPv4 10/8, 172.16/12, 192.168/16, 169.254/16 and 127/8, and for IPv6
/// fc00::/7, fe80::/10 and ::1. Anything else (the internet) is refused.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => v4_private(a),
        IpAddr::V6(a) => v6_private(a),
    }
}

fn v4_private(a: Ipv4Addr) -> bool {
    a.is_private() || a.is_loopback() || a.is_link_local()
}

fn v6_private(a: Ipv6Addr) -> bool {
    let first = a.segments()[0];
    a.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
}

/// Reads an address typed by a person: "192.168.1.20" or "192.168.1.20:47855".
/// Without a port, the sync port is used. Refuses addresses that are not private.
pub fn parse_address(text: &str) -> Result<SocketAddr, String> {
    let t = text.trim();
    let parsed = match t.parse::<SocketAddr>() {
        Ok(a) => a,
        Err(_) => match t.parse::<IpAddr>() {
            Ok(ip) => SocketAddr::new(ip, crate::PORT),
            Err(_) => {
                return Err(
                    "That is not an address. Type it like 192.168.1.20 as shown on your PC.".into(),
                )
            }
        },
    };
    if !is_private(parsed.ip()) {
        return Err("That address is not on this Wi-Fi. Check the address on your PC.".into());
    }
    Ok(parsed)
}

/// The private IPv4 addresses of this machine, for showing on the PC.
pub fn local_private_addresses() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(list) = if_addrs::get_if_addrs() {
        for i in list {
            if let IpAddr::V4(a) = i.ip() {
                if a.is_private() && !a.is_loopback() && !out.contains(&a.to_string()) {
                    out.push(a.to_string());
                }
            }
        }
    }
    out
}
