//! The bind choice of a listening service (ARCHITECTURE.md, "Bind addresses as a
//! choice, and a dynamic port", BL1 and BL2): `all`, `localhost` or interface
//! names, read and written in one canonical form, resolved to IP literals over
//! an interface list the caller gives (the machine's, or a fake's in tests), and
//! opened as sockets. Only [`open_listeners`] and [`system_interfaces`] touch
//! the system.

use crate::checks::Refusal;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};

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

/// The url of one address on a port, the IPv6 one in brackets: the one
/// spelling of a url, what [`urls`] gives for each address and what a caller
/// with a single address of its own gives.
pub fn url(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V6(v6) => format!("http://[{v6}]:{port}/"),
        IpAddr::V4(v4) => format!("http://{v4}:{port}/"),
    }
}

/// The urls a choice gives (ARCHITECTURE.md "(4) What the links and the
/// gateway's backends use"): `all` is the loopback url (the page's own host is
/// the web UI's business, the manager only knows the machine); a choice holding
/// `localhost` leads with the loopback url, then the interfaces' urls in the
/// order named; an interface gives each of its addresses, its IPv4 first and
/// then its IPv6 in brackets, link-local left out (a url of one would need a
/// zone); a name the machine does not hold gives nothing.
pub fn urls(bind: &Bind, port: u16, interfaces: &[Interface]) -> Vec<String> {
    match bind {
        Bind::All => vec![url(IpAddr::V4(Ipv4Addr::LOCALHOST), port)],
        Bind::Members(members) => {
            let mut out = Vec::new();
            if members
                .iter()
                .any(|member| matches!(member, Member::Localhost))
            {
                out.push(url(IpAddr::V4(Ipv4Addr::LOCALHOST), port));
            }
            for member in members {
                let Member::Interface(name) = member else {
                    continue;
                };
                let Some(iface) = interfaces.iter().find(|i| &i.name == name) else {
                    continue;
                };
                let v4: Vec<IpAddr> = iface
                    .addrs
                    .iter()
                    .copied()
                    .filter(|a| a.is_ipv4())
                    .collect();
                let v6: Vec<IpAddr> = iface
                    .addrs
                    .iter()
                    .copied()
                    .filter(|a| match a {
                        IpAddr::V6(v6) => !v6.is_unicast_link_local(),
                        IpAddr::V4(_) => false,
                    })
                    .collect();
                out.extend(v4.iter().map(|a| url(*a, port)));
                out.extend(v6.iter().map(|a| url(*a, port)));
            }
            out
        }
    }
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

/// The `--host` list the launch passes for a choice (BL3): the literals
/// [`resolve`] gives, joined by `,` and never a name. `all` is the one
/// dual-stack wildcard (`::`), `localhost` both loopbacks, an interface its
/// addresses, and an unknown name gives nothing, so the launch passes no host
/// of the choice rather than the wildcard (ARCHITECTURE.md "Bind addresses as
/// a choice, and a dynamic port", the instances part).
pub fn llama_host(bind: &Bind, interfaces: &[Interface]) -> String {
    resolve(bind, interfaces)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The one IP a single-socket reading of a choice takes, over `interfaces`
/// (BL2b D1): `all` the IPv4 wildcard, `localhost` 127.0.0.1, an
/// interface the first IPv4 of the first named interface that holds one,
/// 127.0.0.1 when no named interface holds one. The members are judged in the
/// order written. ARCHITECTURE.md "Bind addresses as a choice, and a dynamic
/// port": the single-address readers, `pai web` and the manager's port and
/// address judgments, take this one socket's reading; a service opens the
/// choice's whole list through [`resolve`].
pub fn single_socket_ip(bind: &Bind, interfaces: &[Interface]) -> IpAddr {
    match bind {
        Bind::All => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        Bind::Members(members) => {
            for member in members {
                let ip = match member {
                    Member::Localhost => IpAddr::V4(Ipv4Addr::LOCALHOST),
                    Member::Interface(name) => match interfaces.iter().find(|i| &i.name == name) {
                        Some(iface) => match iface.addrs.iter().find(|a| a.is_ipv4()) {
                            Some(ip) => *ip,
                            None => continue,
                        },
                        None => continue,
                    },
                };
                return ip;
            }
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        }
    }
}

/// Whether the choice names any interface (BL2b D1): the readers with no
/// interface list of their own read the machine's interfaces only for a
/// choice that names one.
pub fn names_interface(bind: &Bind) -> bool {
    match bind {
        Bind::All => false,
        Bind::Members(members) => members
            .iter()
            .any(|member| matches!(member, Member::Interface(_))),
    }
}

/// The launcher's wait for an interface address (ARCHITECTURE.md "Bind
/// addresses as a choice, and a dynamic port", the instances part): reads the
/// machine with `read` and, while a named interface has no address, pauses
/// `pause(1 s)` and reads again, until `bound` has passed. Answers the choice's
/// resolution over the last read; a choice that names no interface, or one
/// whose named interfaces hold an address already, never pauses. `Err` lists
/// the named interfaces that still hold no address at the bound.
pub fn await_addresses(
    bind: &Bind,
    read: impl FnMut() -> Vec<Interface>,
    bound: std::time::Duration,
    pause: impl FnMut(std::time::Duration),
) -> Result<Vec<IpAddr>, Vec<String>> {
    await_addresses_reporting(bind, read, bound, pause, |_| {})
}

/// One `SERVICE_START_PENDING` report of the Windows launcher's wait (BL3d):
/// the checkpoint rises by one each poll, the wait hint is how long the
/// service manager should allow before the next report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartPending {
    pub checkpoint: u32,
    pub wait_hint: std::time::Duration,
}

/// The same wait, reporting each poll that found no address (BL3d, the
/// Windows launcher's): before every pause, `report` is told of a
/// [`StartPending`] whose checkpoint rises by one from the first poll and
/// whose wait hint is three polls, so the service manager keeps a margin
/// between the reports. A wait that never pauses, a choice that names no
/// interface and one whose interfaces hold an address already, reports
/// nothing.
pub fn await_addresses_reporting(
    bind: &Bind,
    mut read: impl FnMut() -> Vec<Interface>,
    bound: std::time::Duration,
    mut pause: impl FnMut(std::time::Duration),
    mut report: impl FnMut(StartPending),
) -> Result<Vec<IpAddr>, Vec<String>> {
    let second = std::time::Duration::from_secs(1);
    // The hint the SCM is told of: three polls, so a report does not ask
    // for the very next one.
    let hint = second * 3;
    // The interfaces the choice names, in the order written: `all` and a
    // `localhost`-only choice name none, so they never wait.
    let named: Vec<String> = match bind {
        Bind::All => Vec::new(),
        Bind::Members(members) => members
            .iter()
            .filter_map(|member| match member {
                Member::Interface(name) => Some(name.clone()),
                Member::Localhost => None,
            })
            .collect(),
    };
    if named.is_empty() {
        let interfaces = read();
        return Ok(resolve(bind, &interfaces));
    }
    let holds = |interfaces: &[Interface], name: &str| {
        interfaces
            .iter()
            .any(|iface| iface.name == name && !iface.addrs.is_empty())
    };
    let mut waited = std::time::Duration::ZERO;
    let mut checkpoint = 0u32;
    loop {
        let interfaces = read();
        if named.iter().any(|name| holds(&interfaces, name)) {
            return Ok(resolve(bind, &interfaces));
        }
        if waited >= bound {
            return Err(named
                .iter()
                .filter(|name| !holds(&interfaces, name))
                .cloned()
                .collect());
        }
        checkpoint += 1;
        report(StartPending {
            checkpoint,
            wait_hint: hint,
        });
        pause(second);
        waited += second;
    }
}

/// The machine's interfaces as a resolution list (BL2b D1): what the readers
/// with no interface list of their own (`bff_cfg::parse_listen`,
/// `gateway_cfg::parse`) resolve interface members over.
pub fn machine_interfaces() -> Vec<Interface> {
    system_interfaces()
        .iter()
        .map(|raw| Interface {
            name: raw.name.clone(),
            addrs: raw.addrs.clone(),
        })
        .collect()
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

/// The class of an address, the `scope` of a [`NodeAddress`] (BL2): loopback,
/// link-local, private (RFC 1918 and `fc00::/7`) or public (any other unicast).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Loopback,
    LinkLocal,
    Private,
    Public,
}

impl Scope {
    /// The wire text of the class, the one `NodeInterfaces` answers.
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Loopback => "loopback",
            Scope::LinkLocal => "link-local",
            Scope::Private => "private",
            Scope::Public => "public",
        }
    }

    /// The class of a wire text; `None` when it is none of the four.
    pub fn from_text(text: &str) -> Option<Scope> {
        match text {
            "loopback" => Some(Scope::Loopback),
            "link-local" => Some(Scope::LinkLocal),
            "private" => Some(Scope::Private),
            "public" => Some(Scope::Public),
            _ => None,
        }
    }
}

/// One interface as the system reports it, before classing (BL2): the list
/// [`system_interfaces`] reads and every bind judgement is made against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    pub name: String,
    pub up: bool,
    pub loopback: bool,
    pub addrs: Vec<IpAddr>,
}

/// One address of an interface and its class (BL2), a row of `NodeInterfaces`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeAddress {
    pub ip: IpAddr,
    pub scope: Scope,
}

/// One interface of `NodeInterfaces` (BL2): every interface of the machine,
/// the loopback, the IPv6 one and the address-less one kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeInterface {
    pub name: String,
    pub up: bool,
    pub loopback: bool,
    pub addresses: Vec<NodeAddress>,
}

/// The class of one address (BL2): loopback, link-local, private (the RFC 1918
/// ranges and `fc00::/7`) or public, any other unicast.
pub fn scope(ip: IpAddr) -> Scope {
    match ip {
        IpAddr::V4(v4) if v4.is_loopback() => Scope::Loopback,
        IpAddr::V6(v6) if v6.is_loopback() => Scope::Loopback,
        IpAddr::V4(v4) if v4.is_link_local() => Scope::LinkLocal,
        IpAddr::V6(v6) if v6.is_unicast_link_local() => Scope::LinkLocal,
        IpAddr::V4(v4)
            if v4.octets()[0] == 10
                || (v4.octets()[0] == 172 && (16..=31).contains(&v4.octets()[1]))
                || (v4.octets()[0] == 192 && v4.octets()[1] == 168) =>
        {
            Scope::Private
        }
        IpAddr::V6(v6) if v6.is_unique_local() => Scope::Private,
        _ => Scope::Public,
    }
}

/// The interfaces of `raw` classed, every interface kept (loopback, IPv6,
/// address-less), in the order given (BL2).
pub fn node_interfaces(raw: &[Raw]) -> Vec<NodeInterface> {
    raw.iter()
        .map(|iface| NodeInterface {
            name: iface.name.clone(),
            up: iface.up,
            loopback: iface.loopback,
            addresses: iface
                .addrs
                .iter()
                .map(|ip| NodeAddress {
                    ip: *ip,
                    scope: scope(*ip),
                })
                .collect(),
        })
        .collect()
}

/// The choice an earlier single `Listen` address converts to at the manager's
/// first start (BL2, decision 1 (b)), over `interfaces`: a loopback literal
/// becomes `localhost` (which adds the other loopback), a wildcard
/// (`0.0.0.0` or `[::]`) becomes `all`, another literal becomes the one
/// interface holding it; `None` when no interface holds it, so the caller
/// keeps the line it has.
pub fn from_listen(listen: SocketAddr, interfaces: &[Interface]) -> Option<Bind> {
    let ip = listen.ip();
    if ip.is_loopback() {
        return Some(Bind::Members(vec![Member::Localhost]));
    }
    if ip.is_unspecified() {
        return Some(Bind::All);
    }
    interfaces
        .iter()
        .find(|iface| iface.addrs.contains(&ip))
        .map(|iface| Bind::Members(vec![Member::Interface(iface.name.clone())]))
}

/// The rows of `names`, each with the addresses of `addrs` it holds, its up
/// state and its loopback flag: an address-less interface is down and not
/// loopback, the two flags the name lists do not carry.
fn raw_rows(names: &[String], addrs: &[if_addrs::Interface]) -> Vec<Raw> {
    names
        .iter()
        .map(|name| {
            let mut row = Raw {
                name: name.clone(),
                up: false,
                loopback: false,
                addrs: Vec::new(),
            };
            for entry in addrs.iter().filter(|entry| &entry.name == name) {
                row.up |= entry.is_oper_up();
                row.loopback |= entry.is_loopback();
                row.addrs.push(entry.ip());
            }
            row
        })
        .collect()
}

/// The machine's interfaces as [`Raw`], every one of them (BL2): the list
/// [`node_interfaces`] classes and every bind judgement reads. The names come
/// from `if_nameindex`, so an interface with no address is listed too, and the
/// addresses from `if-addrs`; a failed read of either is no answer for it, and
/// a failed read of both is an empty list: the choice then resolves to no
/// address and listens on nothing.
#[cfg(not(windows))]
pub fn system_interfaces() -> Vec<Raw> {
    let addrs = if_addrs::get_if_addrs().unwrap_or_default();
    let mut names: Vec<String> = match nix::net::if_::if_nameindex() {
        Ok(list) => list
            .iter()
            .map(|iface| iface.name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    };
    if names.is_empty() {
        // `if_nameindex` failed: the addresses' own names, in their order.
        for entry in &addrs {
            if !names.contains(&entry.name) {
                names.push(entry.name.clone());
            }
        }
    }
    raw_rows(&names, &addrs)
}

/// The machine's interfaces as [`Raw`] (BL2): `if-addrs` alone, an adapter
/// with no address not listed, accepted (the design's Windows answer).
#[cfg(windows)]
pub fn system_interfaces() -> Vec<Raw> {
    let addrs = if_addrs::get_if_addrs().unwrap_or_default();
    let mut names: Vec<String> = Vec::new();
    for entry in &addrs {
        if !names.contains(&entry.name) {
            names.push(entry.name.clone());
        }
    }
    raw_rows(&names, &addrs)
}

/// What a re-read of the interfaces changes for a service's listeners: the
/// addresses to open and the addresses to close (BL4).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Follow {
    pub open: Vec<IpAddr>,
    pub close: Vec<IpAddr>,
}

/// What a re-read of the interfaces changes (BL4): an address the choice now
/// resolves to and is not bound to is opened, one bound and no longer resolved
/// is closed, and the addresses both read keep their sockets (a DHCP renewal
/// with the same address changes nothing).
pub fn follow(bound: &[IpAddr], resolved: &[IpAddr]) -> Follow {
    Follow {
        open: resolved
            .iter()
            .copied()
            .filter(|ip| !bound.contains(ip))
            .collect(),
        close: bound
            .iter()
            .copied()
            .filter(|ip| !resolved.contains(ip))
            .collect(),
    }
}

/// The addresses of a follow that keep failing to open, so a service writes one
/// line for each, not one per retry (BL4d).
#[derive(Debug, Default)]
pub struct Retries {
    failing: std::collections::HashSet<IpAddr>,
}

impl Retries {
    /// Notes that `addr` failed to open; true when its line is to be written.
    pub fn failed(&mut self, addr: IpAddr) -> bool {
        self.failing.insert(addr)
    }

    /// Notes that `addr` opened.
    pub fn opened(&mut self, addr: IpAddr) {
        self.failing.remove(&addr);
    }

    /// Forgets every address that `resolved` no longer holds.
    pub fn keep(&mut self, resolved: &[IpAddr]) {
        self.failing.retain(|addr| resolved.contains(addr));
    }
}

/// One socket per resolved address of a choice, on `port`, each opened by
/// `open` (BL4): the service's own opener in production, the test's a fake.
/// The one fallback of the design: `[::]` that cannot be bound because IPv6 is
/// unavailable (`AddrNotAvailable` or `Unsupported`) falls back to `0.0.0.0`
/// on the same port. Never on any other error (a held port is an error, not a
/// fallback that would reach more than the choice names), and never for any
/// other address: `localhost` and an interface never widen to the wildcard.
pub fn open_choice_with(
    bind: &Bind,
    interfaces: &[Interface],
    port: u16,
    mut open: impl FnMut(IpAddr, u16) -> std::io::Result<TcpListener>,
) -> std::io::Result<Vec<TcpListener>> {
    let mut listeners = Vec::new();
    for addr in resolve(bind, interfaces) {
        match open(addr, port) {
            Ok(listener) => listeners.push(listener),
            Err(error) => {
                if addr == IpAddr::V6(Ipv6Addr::UNSPECIFIED)
                    && matches!(
                        error.kind(),
                        std::io::ErrorKind::AddrNotAvailable | std::io::ErrorKind::Unsupported
                    )
                {
                    listeners.push(open(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port)?);
                } else {
                    return Err(error);
                }
            }
        }
    }
    Ok(listeners)
}
