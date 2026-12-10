//! The bind choice of a listening service (ARCHITECTURE.md, "Bind addresses as a
//! choice, and a dynamic port", BL1): `all`, `localhost` or interface names, read
//! and written in one canonical form, resolved to IP literals over an interface
//! list the caller gives (the machine's, or a fake's in tests), and opened as
//! sockets. Only [`open_listeners`] touches the system.

use crate::checks::Refusal;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener};

#[cfg(test)]
#[path = "bind_tests.rs"]
mod tests;

/// The most bytes of an interface name: the kernel's `IFNAMSIZ` on Linux
/// (netdevice(7)), the adapter's friendly name on Windows.
#[cfg(not(windows))]
const NAME_MAX: usize = 15;
#[cfg(windows)]
const NAME_MAX: usize = 256;

/// The backlog of an opened listener.
const BACKLOG: i32 = 128;

/// One interface of the machine, its name and the addresses it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    pub name: String,
    pub addrs: Vec<IpAddr>,
}

/// One member of a choice that is not `all`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Member {
    Localhost,
    Interface(String),
}

/// What a service listens on: every address, or a list of members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bind {
    All,
    Members(Vec<Member>),
}

fn invalid() -> Refusal {
    Refusal {
        key: "bind-invalid",
        values: Vec::new(),
    }
}

/// Reads a bind value (`all`, or a comma list of `localhost` and interface
/// names); a value it refuses is keyed `bind-*`.
pub fn parse(value: &str) -> Result<Bind, Refusal> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.iter().any(|p| p.is_empty()) {
        return Err(invalid());
    }
    if parts.contains(&"all") && parts.len() > 1 {
        return Err(invalid());
    }
    for part in &parts {
        if *part == "lo" {
            return Err(Refusal {
                key: "bind-loopback-interface",
                values: Vec::new(),
            });
        }
        if *part != "all"
            && *part != "localhost"
            && (part.len() > NAME_MAX
                || part
                    .chars()
                    .any(|c| c.is_control() || c == ';' || c == '#' || c == '='))
        {
            return Err(invalid());
        }
    }
    let mut seen: Vec<&str> = Vec::with_capacity(parts.len());
    for part in &parts {
        if seen.contains(part) {
            return Err(invalid());
        }
        seen.push(part);
    }
    if parts == ["all"] {
        return Ok(Bind::All);
    }
    Ok(Bind::Members(
        parts
            .into_iter()
            .map(|part| {
                if part == "localhost" {
                    Member::Localhost
                } else {
                    Member::Interface(part.to_string())
                }
            })
            .collect(),
    ))
}

/// The written form of a choice: `all`, or the members joined by `, `.
pub fn canonical(bind: &Bind) -> String {
    match bind {
        Bind::All => "all".to_string(),
        Bind::Members(members) => members
            .iter()
            .map(|member| match member {
                Member::Localhost => "localhost".to_string(),
                Member::Interface(name) => name.clone(),
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// Whether any interface of the list holds an IPv6 address: the machine has
/// IPv6 on when it does.
fn has_ipv6(interfaces: &[Interface]) -> bool {
    interfaces
        .iter()
        .any(|i| i.addrs.iter().any(|a| a.is_ipv6()))
}

/// The IP literals a choice listens on, over `interfaces`: `all` is the IPv6
/// wildcard, or `0.0.0.0` when the list has no IPv6; `localhost` is both
/// loopback addresses, `::1` left out when the interface holding 127.0.0.1
/// does not hold it; an interface gives its IPv4 and its non-link-local IPv6
/// addresses; an unknown name gives nothing. The members are the union in the
/// order written, each address once.
pub fn resolve(bind: &Bind, interfaces: &[Interface]) -> Vec<IpAddr> {
    match bind {
        Bind::All => {
            if has_ipv6(interfaces) {
                vec![IpAddr::V6(Ipv6Addr::UNSPECIFIED)]
            } else {
                vec![IpAddr::V4(Ipv4Addr::UNSPECIFIED)]
            }
        }
        Bind::Members(members) => {
            let mut out: Vec<IpAddr> = Vec::new();
            for member in members {
                let addrs: Vec<IpAddr> = match member {
                    Member::Localhost => {
                        let mut loopbacks = vec![IpAddr::V4(Ipv4Addr::LOCALHOST)];
                        // `::1` belongs to the loopback interface only: IPv6 on
                        // an interface beside it does not make the loopback one.
                        let loopback_is_v6 = interfaces.iter().any(|i| {
                            i.addrs.contains(&IpAddr::V4(Ipv4Addr::LOCALHOST))
                                && i.addrs.contains(&IpAddr::V6(Ipv6Addr::LOCALHOST))
                        });
                        if loopback_is_v6 {
                            loopbacks.push(IpAddr::V6(Ipv6Addr::LOCALHOST));
                        }
                        loopbacks
                    }
                    Member::Interface(name) => interfaces
                        .iter()
                        .find(|i| &i.name == name)
                        .map(|i| {
                            i.addrs
                                .iter()
                                .copied()
                                .filter(|a| match a {
                                    IpAddr::V6(v6) => !v6.is_unicast_link_local(),
                                    IpAddr::V4(_) => true,
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                };
                for addr in addrs {
                    if !out.contains(&addr) {
                        out.push(addr);
                    }
                }
            }
            out
        }
    }
}

/// One listening socket per address, on `port`: the IPv6 wildcard is dual
/// stack (`IPV6_V6ONLY` 0, set explicitly, whatever the OS default says),
/// every other IPv6 address an IPv6-only socket. On unix the sockets set
/// `SO_REUSEADDR`, as std and tokio do, so a restart on the same port rebinds
/// over TIME_WAIT; never on Windows, where it would let any process bind a
/// port another one already holds. The listeners come back non-blocking, so
/// `tokio::net::TcpListener::from_std` can take them. An empty list opens
/// nothing, which is not an error: a choice that resolves to no address
/// listens on nothing.
pub fn open_listeners(addrs: &[IpAddr], port: u16) -> std::io::Result<Vec<TcpListener>> {
    let mut listeners = Vec::with_capacity(addrs.len());
    for &addr in addrs {
        let domain = if addr.is_ipv6() {
            socket2::Domain::IPV6
        } else {
            socket2::Domain::IPV4
        };
        let socket = socket2::Socket::new(domain, socket2::Type::STREAM, None)?;
        if let IpAddr::V6(v6) = addr {
            socket.set_only_v6(v6 != Ipv6Addr::UNSPECIFIED)?;
        }
        #[cfg(unix)]
        socket.set_reuse_address(true)?;
        socket.bind(&socket2::SockAddr::from(std::net::SocketAddr::new(
            addr, port,
        )))?;
        socket.listen(BACKLOG)?;
        socket.set_nonblocking(true)?;
        listeners.push(socket.into());
    }
    Ok(listeners)
}
