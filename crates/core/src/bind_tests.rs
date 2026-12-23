use super::*;
use std::net::{Ipv4Addr, Ipv6Addr, TcpStream};

fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(a, b, c, d))
}

fn v6(text: &str) -> IpAddr {
    IpAddr::V6(text.parse::<Ipv6Addr>().expect("an IPv6 address"))
}

fn iface(name: &str, addrs: Vec<IpAddr>) -> Interface {
    Interface {
        name: name.to_string(),
        addrs,
    }
}

/// A machine with IPv6 on: `lo` holds `::1`, `eno1` a global and a link-local
/// IPv6 address beside its IPv4, `wlan0` an IPv4 address.
fn dual_stack() -> Vec<Interface> {
    vec![
        iface("lo", vec![v4(127, 0, 0, 1), v6("::1")]),
        iface(
            "eno1",
            vec![v4(192, 168, 1, 10), v6("2001:db8::10"), v6("fe80::1")],
        ),
        iface("wlan0", vec![v4(192, 168, 2, 5)]),
    ]
}

/// The same machine with IPv6 off: `lo` holds no `::1`, `eno1` no IPv6.
fn ipv4_only() -> Vec<Interface> {
    vec![
        iface("lo", vec![v4(127, 0, 0, 1)]),
        iface("eno1", vec![v4(192, 168, 1, 10)]),
    ]
}

/// The key a value is refused under, `None` when it parses.
fn refused_key(value: &str) -> Option<&'static str> {
    parse(value).err().map(|r| r.key)
}

/// BL1 parse: an empty value is refused as `bind-invalid`.
#[test]
fn bl1_an_empty_value_is_refused() {
    assert_eq!(refused_key(""), Some("bind-invalid"), "nothing to bind");
}

/// BL1 parse: a name that would forge an INI line (`;`, `#`) or carry a control
/// character is refused as `bind-invalid`.
#[test]
fn bl1_a_name_with_an_ini_marker_or_a_control_character_is_refused() {
    for bad in ["eno;1", "eno#1", "eno\u{7}1"] {
        assert_eq!(
            refused_key(bad),
            Some("bind-invalid"),
            "{bad:?} is not one interface name"
        );
    }
}

/// BL1 parse: a name is at most 15 bytes on Linux (`IFNAMSIZ` is 16 with the
/// NUL): 15 is read, 16 is refused. Windows names are longer, so only Linux.
#[cfg(not(windows))]
#[test]
fn bl1_a_name_of_sixteen_bytes_is_refused_and_fifteen_read() {
    assert_eq!(
        parse("abcdefghijklmno"),
        Ok(Bind::Members(vec![Member::Interface(
            "abcdefghijklmno".into()
        )])),
        "15 bytes is the longest name"
    );
    assert_eq!(
        refused_key("abcdefghijklmnop"),
        Some("bind-invalid"),
        "16 bytes is one too long"
    );
}

/// BL1 parse: `lo` is refused as a name: `localhost` is the one way to say loopback.
#[test]
fn bl1_lo_is_refused_as_a_name() {
    assert_eq!(
        refused_key("lo"),
        Some("bind-loopback-interface"),
        "the loopback interface is named localhost"
    );
}

/// BL1 parse: `all` takes no other member.
#[test]
fn bl1_all_with_another_member_is_refused() {
    assert_eq!(
        refused_key("all, eno1"),
        Some("bind-invalid"),
        "all covers every interface: nothing joins it"
    );
}

/// BL1 parse: the members are distinct.
#[test]
fn bl1_a_repeated_member_is_refused() {
    assert_eq!(
        refused_key("eno1, eno1"),
        Some("bind-invalid"),
        "a member listed twice is one bind too many"
    );
}

/// BL1 parse: `all` alone is the all-interfaces choice.
#[test]
fn bl1_all_alone_is_all() {
    assert_eq!(parse("all"), Ok(Bind::All));
}

/// BL1 parse: `localhost` alone is the loopback choice.
#[test]
fn bl1_localhost_alone_is_localhost() {
    assert_eq!(
        parse("localhost"),
        Ok(Bind::Members(vec![Member::Localhost]))
    );
}

/// BL1 parse: interface names, in the order written.
#[test]
fn bl1_interface_names_are_read_in_order() {
    assert_eq!(
        parse("eno1,wlan0"),
        Ok(Bind::Members(vec![
            Member::Interface("eno1".into()),
            Member::Interface("wlan0".into()),
        ]))
    );
}

/// BL1 parse: `localhost` combines with interface names.
#[test]
fn bl1_localhost_combines_with_interfaces() {
    assert_eq!(
        parse("localhost, eno1"),
        Ok(Bind::Members(vec![
            Member::Localhost,
            Member::Interface("eno1".into()),
        ]))
    );
}

/// BL1 canonical: the written form joins the members with `, `, and `all` is `all`.
#[test]
fn bl1_the_canonical_text_is_the_written_form() {
    assert_eq!(canonical(&Bind::All), "all");
    assert_eq!(
        canonical(&Bind::Members(vec![
            Member::Interface("eno1".into()),
            Member::Interface("wlan0".into()),
        ])),
        "eno1, wlan0"
    );
    assert_eq!(
        canonical(&Bind::Members(vec![
            Member::Localhost,
            Member::Interface("eno1".into()),
        ])),
        "localhost, eno1"
    );
}

/// BL1 resolve: an interface name that the list does not hold resolves to nothing.
#[test]
fn bl1_an_unknown_name_resolves_to_nothing() {
    assert_eq!(
        resolve(
            &Bind::Members(vec![Member::Interface("wlan9".into())]),
            &dual_stack()
        ),
        Vec::<IpAddr>::new(),
        "no such interface: no address"
    );
}

/// BL1 resolve: `all` with IPv6 on is the IPv6 wildcard.
#[test]
fn bl1_all_with_ipv6_is_the_ipv6_wildcard() {
    assert_eq!(
        resolve(&Bind::All, &dual_stack()),
        vec![v6("::")],
        "all is [::] on a machine with IPv6"
    );
}

/// BL1 resolve: `all` with IPv6 off is the IPv4 wildcard.
#[test]
fn bl1_all_without_ipv6_is_the_ipv4_wildcard() {
    assert_eq!(
        resolve(&Bind::All, &ipv4_only()),
        vec![v4(0, 0, 0, 0)],
        "all falls back to 0.0.0.0 without IPv6"
    );
}

/// BL1 resolve: `localhost` with IPv6 on is both loopback addresses.
#[test]
fn bl1_localhost_with_ipv6_is_both_loopbacks() {
    assert_eq!(
        resolve(&Bind::Members(vec![Member::Localhost]), &dual_stack()),
        vec![v4(127, 0, 0, 1), v6("::1")],
    );
}

/// BL1 resolve: `localhost` without IPv6 drops `::1`, so a node without IPv6
/// does not fail every start.
#[test]
fn bl1_localhost_without_ipv6_drops_the_ipv6_loopback() {
    assert_eq!(
        resolve(&Bind::Members(vec![Member::Localhost]), &ipv4_only()),
        vec![v4(127, 0, 0, 1)],
    );
}

/// BL1 resolve: an interface resolves to its IPv4 and its non-link-local IPv6
/// addresses; `fe80::` needs a zone and is left out.
#[test]
fn bl1_an_interface_resolves_to_its_routable_addresses() {
    assert_eq!(
        resolve(
            &Bind::Members(vec![Member::Interface("eno1".into())]),
            &dual_stack()
        ),
        vec![v4(192, 168, 1, 10), v6("2001:db8::10")],
    );
}

/// BL1 resolve: `localhost, eno1` is the union, each address once, in the order written.
#[test]
fn bl1_localhost_with_interfaces_is_the_union_in_order() {
    assert_eq!(
        resolve(
            &Bind::Members(vec![Member::Localhost, Member::Interface("eno1".into()),]),
            &dual_stack()
        ),
        vec![
            v4(127, 0, 0, 1),
            v6("::1"),
            v4(192, 168, 1, 10),
            v6("2001:db8::10"),
        ],
    );
}

/// BL1 sockets: an empty resolution listens on nothing, and is not an error.
#[test]
fn bl1_an_empty_resolution_listens_on_nothing() {
    let listeners = open_listeners(&[], 0).expect("nothing to open is not an error");
    assert_eq!(listeners.len(), 0, "no address: no socket");
}

/// BL1 sockets: `[::]` opened on a port is dual stack: it accepts a connect to
/// the IPv4 loopback and to `::1` on that port.
#[test]
fn bl1_the_wildcard_socket_accepts_ipv4_and_ipv6_loopback() {
    let listeners = open_listeners(&[v6("::")], 0).expect("the wildcard opens");
    assert_eq!(listeners.len(), 1, "one socket per address");
    let port = listeners[0].local_addr().expect("an address").port();
    TcpStream::connect(("127.0.0.1", port)).expect("IPv4 loopback reaches the wildcard");
    TcpStream::connect(("::1", port)).expect("IPv6 loopback reaches the wildcard");
}

/// BL1 sockets: the wildcard socket has `IPV6_V6ONLY` 0 set explicitly, read back
/// through socket2. (`net.ipv6.bindv6only` is 0 on the node this was written on,
/// so a plain bind would pass the dual-stack test; the readback does not depend on it.)
#[test]
fn bl1_the_wildcard_socket_sets_ipv6_only_to_zero() {
    let listeners = open_listeners(&[v6("::")], 0).expect("the wildcard opens");
    let only_v6 = socket2::SockRef::from(&listeners[0])
        .only_v6()
        .expect("IPV6_V6ONLY reads back");
    assert!(
        !only_v6,
        "the wildcard is dual stack, whatever the OS default"
    );
}

/// BL1 resolve: `localhost` takes `::1` only when `lo` holds it: IPv6 on an
/// interface beside it does not make the loopback an IPv6 one.
#[test]
fn bl1_localhost_takes_the_ipv6_loopback_only_from_lo() {
    let machine = vec![
        iface("lo", vec![v4(127, 0, 0, 1)]),
        iface("eno1", vec![v4(192, 168, 1, 10), v6("2001:db8::10")]),
    ];
    assert_eq!(
        resolve(&Bind::Members(vec![Member::Localhost]), &machine),
        vec![v4(127, 0, 0, 1)],
        "lo has no ::1: eno1's IPv6 is not the loopback"
    );
}

/// BL1 resolve: an address that two members share is listed once.
#[test]
fn bl1_an_address_two_members_share_is_listed_once() {
    let machine = vec![
        iface("eno1", vec![v4(192, 168, 1, 10)]),
        iface("eno2", vec![v4(192, 168, 1, 10)]),
    ];
    assert_eq!(
        resolve(
            &Bind::Members(vec![
                Member::Interface("eno1".into()),
                Member::Interface("eno2".into()),
            ]),
            &machine
        ),
        vec![v4(192, 168, 1, 10)],
        "one address, one socket"
    );
}

/// BL1 parse: `=` is no part of a name: it would split an INI line's key.
#[test]
fn bl1_a_name_with_an_equals_sign_is_refused() {
    assert_eq!(
        refused_key("eno=1"),
        Some("bind-invalid"),
        "= is not an interface name character"
    );
}

/// BL1 parse: a trailing comma leaves an empty member, which is refused.
#[test]
fn bl1_a_trailing_comma_is_refused() {
    assert_eq!(
        refused_key("eno1,"),
        Some("bind-invalid"),
        "an empty member is no member"
    );
}

/// BL1 sockets: an IPv4 address opens one listener that accepts a connect.
#[test]
fn bl1_open_listeners_opens_an_ipv4_address() {
    let listeners = open_listeners(&[v4(127, 0, 0, 1)], 0).expect("IPv4 loopback opens");
    assert_eq!(listeners.len(), 1, "one socket per address");
    let port = listeners[0].local_addr().expect("an address").port();
    TcpStream::connect(("127.0.0.1", port)).expect("the IPv4 listener accepts");
}

/// BL1 sockets: `::1` opens an IPv6-only socket. Skipped when this machine
/// cannot bind `::1` at all (no IPv6 on the loopback).
#[test]
fn bl1_open_listeners_ipv6_loopback_is_v6_only() {
    if std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_err() {
        eprintln!("skipped: ::1 cannot be bound on this machine");
        return;
    }
    let listeners = open_listeners(&[v6("::1")], 0).expect("::1 opens");
    let only_v6 = socket2::SockRef::from(&listeners[0])
        .only_v6()
        .expect("IPV6_V6ONLY reads back");
    assert!(only_v6, "a specific IPv6 address is an IPv6-only socket");
}

/// BL1 sockets: a failed open releases the listeners it had already opened: the
/// first address is free again after the second one is refused. Linux only: the
/// whole 127/8 is loopback there.
#[cfg(target_os = "linux")]
#[test]
fn bl1_a_failed_open_releases_the_listeners_already_opened() {
    // A port free on BOTH loopback addresses, then taken on the second only:
    // another process may hold the first address's copy of an ephemeral port.
    let (_taken, port) = (0..50)
        .find_map(|_| {
            let probe = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
            let port = probe.local_addr().ok()?.port();
            drop(probe);
            let taken = std::net::TcpListener::bind(("127.0.0.2", port)).ok()?;
            Some((taken, port))
        })
        .expect("a port free on 127.0.0.1 and 127.0.0.2");
    let result = open_listeners(&[v4(127, 0, 0, 1), v4(127, 0, 0, 2)], port);
    assert!(result.is_err(), "the second address is already taken");
    std::net::TcpListener::bind(("127.0.0.1", port))
        .expect("the first listener was released by the failed open");
}

/// BL1 sockets: the listeners are set SO_REUSEADDR, as std and tokio set them,
/// so a restart on the same port is not refused while connections sit in
/// TIME_WAIT. Read back through socket2.
#[cfg(unix)]
#[test]
fn bl1_open_listeners_sets_reuse_address() {
    let listeners = open_listeners(&[v4(127, 0, 0, 1)], 0).expect("IPv4 loopback opens");
    let reuse = socket2::SockRef::from(&listeners[0])
        .reuse_address()
        .expect("SO_REUSEADDR reads back");
    assert!(
        reuse,
        "a restart on the same port must rebind over TIME_WAIT"
    );
}

/// BL1 sockets: the listeners are non-blocking, so `tokio::net::TcpListener::from_std`
/// can take them: an accept with no client answers `WouldBlock` at once. A
/// blocking accept would hang; the bound turns the hang into a red.
#[cfg(unix)]
#[test]
fn bl1_open_listeners_returns_non_blocking_listeners() {
    use std::sync::mpsc;
    use std::time::Duration;
    let mut listeners = open_listeners(&[v4(127, 0, 0, 1)], 0).expect("IPv4 loopback opens");
    let listener = listeners.pop().expect("one listener");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(listener.accept().err().map(|e| e.kind()));
    });
    let kind = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("accept with no client returns; it blocked");
    assert_eq!(
        kind,
        Some(std::io::ErrorKind::WouldBlock),
        "a non-blocking listener answers WouldBlock with no client"
    );
}

// ── BL2: scope classes, the interface list, the conversion of a listen ──

/// BL2 a: each address is classed loopback, link-local, private (RFC 1918 and
/// fc00::/7) or public (any other unicast), the edges of the private ranges
/// included.
#[test]
fn bl2_scope_classes_each_address() {
    use super::Scope::{LinkLocal, Loopback, Private, Public};
    let cases: [(IpAddr, Scope); 11] = [
        (v4(127, 0, 0, 1), Loopback),
        (v6("::1"), Loopback),
        (v4(169, 254, 3, 4), LinkLocal),
        (v6("fe80::1"), LinkLocal),
        (v4(10, 0, 0, 1), Private),
        (v4(172, 16, 0, 1), Private),
        (v4(192, 168, 50, 210), Private),
        (v6("fd00::5"), Private),
        (v4(172, 15, 255, 255), Public),
        (v4(172, 32, 0, 1), Public),
        (v6("2001:db8::5"), Public),
    ];
    for (ip, want) in cases {
        assert_eq!(super::scope(ip), want, "BL2 scope of {ip}");
    }
}

/// BL2 a: the node's interfaces keep the loopback, the IPv6-only and the
/// address-less ones (the list `if-addrs` alone drops), each with its up state,
/// its loopback flag and its classed addresses, in the order given.
#[test]
fn bl2_node_interfaces_keeps_loopback_ipv6_and_address_less_interfaces() {
    let raw = vec![
        super::Raw {
            name: "lo".into(),
            up: true,
            loopback: true,
            addrs: vec![v4(127, 0, 0, 1), v6("::1")],
        },
        super::Raw {
            name: "eno1".into(),
            up: true,
            loopback: false,
            addrs: vec![v4(192, 168, 1, 5), v6("fe80::9")],
        },
        super::Raw {
            name: "enp20s0".into(),
            up: false,
            loopback: false,
            addrs: vec![],
        },
        super::Raw {
            name: "wg0".into(),
            up: true,
            loopback: false,
            addrs: vec![v6("2001:db8::5")],
        },
    ];
    let got = super::node_interfaces(&raw);
    let names: Vec<&str> = got.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        names,
        ["lo", "eno1", "enp20s0", "wg0"],
        "BL2 interface order"
    );
    let flags: Vec<(bool, bool)> = got.iter().map(|i| (i.up, i.loopback)).collect();
    assert_eq!(
        flags,
        [(true, true), (true, false), (false, false), (true, false)],
        "BL2 up and loopback flags"
    );
    assert!(
        got[2].addresses.is_empty(),
        "BL2 an address-less interface has none"
    );
    let scopes: Vec<super::Scope> = got[1].addresses.iter().map(|a| a.scope).collect();
    assert_eq!(
        scopes,
        [super::Scope::Private, super::Scope::LinkLocal],
        "BL2 the addresses of eno1 classed"
    );
}

/// BL2 d: an earlier `127.0.0.1` converts to localhost, which adds `::1`.
#[test]
fn bl2_from_listen_converts_the_loopback_literal_to_localhost() {
    let listen: SocketAddr = "127.0.0.1:8590".parse().expect("a socket address");
    assert_eq!(
        super::from_listen(listen, &dual_stack()),
        Some(Bind::Members(vec![Member::Localhost]))
    );
}

/// BL2 d: an earlier `0.0.0.0` or `[::]` converts to `all`.
#[test]
fn bl2_from_listen_converts_both_wildcards_to_all() {
    for text in ["0.0.0.0:23601", "[::]:23601"] {
        let listen: SocketAddr = text.parse().expect("a socket address");
        assert_eq!(
            super::from_listen(listen, &dual_stack()),
            Some(Bind::All),
            "BL2 {text} converts to all"
        );
    }
}

/// BL2 d: an earlier literal held by an interface converts to that interface.
#[test]
fn bl2_from_listen_converts_a_held_address_to_its_interface() {
    let listen: SocketAddr = "192.168.1.10:23601".parse().expect("a socket address");
    assert_eq!(
        super::from_listen(listen, &dual_stack()),
        Some(Bind::Members(vec![Member::Interface("eno1".into())]))
    );
}

/// BL2 d (assumed, not in the design's text): an earlier literal no interface
/// holds converts to nothing, so the caller keeps the line it has.
#[test]
fn bl2_from_listen_gives_nothing_for_an_address_no_interface_holds() {
    let listen: SocketAddr = "203.0.113.9:23601".parse().expect("a socket address");
    assert_eq!(super::from_listen(listen, &dual_stack()), None);
}

// BL3 (ARCHITECTURE.md, "Bind addresses as a choice, and a dynamic port", the
// instances part): the launch turns an instance's `Bind` into llama-server's
// `--host` list at start.

/// BL3: `all` is the one dual-stack wildcard, `localhost` both loopbacks in
/// order, an interface its IPv4 and global IPv6 (never its link-local), and a
/// list joins them in the order written.
#[test]
fn bl3_the_launch_host_list_is_the_resolved_literals() {
    let machine = dual_stack();
    let host = |text: &str| llama_host(&parse(text).expect("a bind value"), &machine);
    assert_eq!(host("all"), "::", "BL3: all is the dual-stack wildcard");
    assert_eq!(
        host("localhost"),
        "127.0.0.1,::1",
        "BL3: localhost is both loopbacks"
    );
    assert_eq!(
        host("eno1"),
        "192.168.1.10,2001:db8::10",
        "BL3: an interface is its IPv4 and global IPv6, never its link-local"
    );
    assert_eq!(
        host("localhost, eno1"),
        "127.0.0.1,::1,192.168.1.10,2001:db8::10",
        "BL3: a list joins its members in the order written"
    );
}

/// BL3: a name the machine does not have resolves to nothing, so the launch
/// passes no host: fail closed, never the wildcard. (Green by the stub, which
/// answers nothing for every value: a day-one guard.)
#[test]
fn bl3_an_unknown_interface_launches_on_no_host() {
    let machine = dual_stack();
    let got = llama_host(&parse("wlan9").expect("a bind value"), &machine);
    assert_eq!(
        got, "",
        "BL3: an unknown name gives no host, not a wildcard"
    );
}

// ── BL3b: the launcher waits for an interface address ──────────────────────

/// Runs `await_addresses` for `bind` over the scripted reads (the last one
/// repeats) and returns its answer with every pause it asked for.
fn wait_on(
    bind: &str,
    script: Vec<Vec<Interface>>,
    bound: std::time::Duration,
) -> (Result<Vec<IpAddr>, Vec<String>>, Vec<std::time::Duration>) {
    let bind = parse(bind).expect("a choice of the grammar");
    let mut reads = script.into_iter();
    let mut last = Vec::new();
    let mut pauses = Vec::new();
    let answer = await_addresses(
        &bind,
        || {
            if let Some(next) = reads.next() {
                last = next;
            }
            last.clone()
        },
        bound,
        |pause| pauses.push(pause),
    );
    (answer, pauses)
}

/// `eno1` holding its IPv4 address (`addressed`) or none, and `wlan0` none.
fn eno1(addressed: bool) -> Vec<Interface> {
    let addrs = if addressed {
        vec![v4(192, 168, 1, 5)]
    } else {
        vec![]
    };
    vec![iface("eno1", addrs), iface("wlan0", vec![])]
}

/// BL3b: `all` and `localhost` name no interface, so the launch never waits,
/// whatever the machine holds.
#[test]
fn bl3b_wait_never_pauses_for_all_or_localhost() {
    for text in ["all", "localhost"] {
        let bind = parse(text).expect("a choice of the grammar");
        let (answer, pauses) = wait_on(text, vec![vec![]], std::time::Duration::from_secs(3));
        assert_eq!(
            answer,
            Ok(resolve(&bind, &[])),
            "BL3b: `{text}` names no interface and resolves at once"
        );
        assert!(pauses.is_empty(), "BL3b: `{text}` never pauses: {pauses:?}");
    }
}

/// BL3b: a named interface that holds an address already ends the wait at
/// once: the launch starts with what exists, the other name's interface
/// holding none.
#[test]
fn bl3b_wait_never_pauses_when_a_named_interface_holds_an_address() {
    let (answer, pauses) = wait_on(
        "eno1, wlan0",
        vec![eno1(true)],
        std::time::Duration::from_secs(30),
    );
    assert_eq!(
        answer,
        Ok(vec![v4(192, 168, 1, 5)]),
        "BL3b: eno1's address is the one the launch binds"
    );
    assert!(pauses.is_empty(), "BL3b: no wait: {pauses:?}");
}

/// BL3b: while the named interface has no address the launch pauses one
/// second and reads again; the first read that finds it ends the wait.
#[test]
fn bl3b_wait_polls_each_second_until_the_interface_has_an_address() {
    let (answer, pauses) = wait_on(
        "eno1",
        vec![eno1(false), eno1(false), eno1(true)],
        std::time::Duration::from_secs(30),
    );
    assert_eq!(answer, Ok(vec![v4(192, 168, 1, 5)]));
    assert_eq!(
        pauses,
        vec![std::time::Duration::from_secs(1); 2],
        "BL3b: two rounds of one second each, then the address"
    );
}

/// BL3b: an interface that never gets an address ends the wait at the bound
/// (shortened here to 3 s, the design's 30 s), naming the interface; the
/// waited time is the bound, polled each second.
#[test]
fn bl3b_wait_gives_up_at_the_bound_and_names_the_interface() {
    let (answer, pauses) = wait_on("eno1", vec![eno1(false)], std::time::Duration::from_secs(3));
    assert_eq!(
        answer,
        Err(vec!["eno1".to_string()]),
        "BL3b: the line names the interface with no address"
    );
    assert_eq!(
        pauses,
        vec![std::time::Duration::from_secs(1); 3],
        "BL3b: the wait runs the whole bound, one second a poll"
    );
}

// ── BL3d: the Windows launcher's wait reports each poll ───────────────────

/// A `wait_reporting` run's answer, its pauses and its reports.
type Reported = (
    Result<Vec<IpAddr>, Vec<String>>,
    Vec<std::time::Duration>,
    Vec<StartPending>,
);

/// Runs `await_addresses_reporting` for `bind` over the scripted reads (the
/// last one repeats) and returns its answer, every pause and every report.
fn wait_reporting(bind: &str, script: Vec<Vec<Interface>>, bound: std::time::Duration) -> Reported {
    let bind = parse(bind).expect("a choice of the grammar");
    let mut reads = script.into_iter();
    let mut last = Vec::new();
    let mut pauses = Vec::new();
    let mut reports = Vec::new();
    let answer = await_addresses_reporting(
        &bind,
        || {
            if let Some(next) = reads.next() {
                last = next;
            }
            last.clone()
        },
        bound,
        |pause| pauses.push(pause),
        |report| reports.push(report),
    );
    (answer, pauses, reports)
}

/// BL3d: each poll that finds the interface without an address reports
/// `SERVICE_START_PENDING` once, the checkpoint rising by one each time, and
/// its wait hint is at least the one-second poll.
#[test]
fn bl3d_one_pending_report_per_poll_with_a_rising_checkpoint() {
    let (_, pauses, reports) = wait_reporting(
        "eno1",
        vec![eno1(false), eno1(false), eno1(false), eno1(true)],
        std::time::Duration::from_secs(30),
    );
    assert_eq!(
        reports.len(),
        pauses.len(),
        "BL3d: one report for each poll that waited: {reports:?}"
    );
    assert_eq!(reports.len(), 3, "BL3d: three polls found no address");
    let checkpoints: Vec<u32> = reports.iter().map(|r| r.checkpoint).collect();
    assert_eq!(
        checkpoints,
        vec![1, 2, 3],
        "BL3d: the checkpoint rises by one per report"
    );
    for (report, pause) in reports.iter().zip(&pauses) {
        assert!(
            report.wait_hint >= *pause * 3,
            "BL3d: the wait hint is at least three polls ({pause:?} each) so the SCM keeps its margin: {report:?}"
        );
    }
}

/// BL3d: the command is built on the first read that finds the interface
/// with an address, and no report goes out for that read.
#[test]
fn bl3d_the_command_is_built_on_the_first_address_that_appears() {
    let (answer, pauses, reports) = wait_reporting(
        "eno1",
        vec![eno1(false), eno1(false), eno1(true)],
        std::time::Duration::from_secs(30),
    );
    assert_eq!(
        answer,
        Ok(vec![v4(192, 168, 1, 5)]),
        "BL3d: the address that appeared is the one the launch binds"
    );
    assert_eq!(pauses.len(), 2, "BL3d: two polls before the address");
    assert_eq!(
        reports.len(),
        2,
        "BL3d: no pending report for the read that found the address"
    );
}

/// BL3d: when the bound passes with the interface still without an address,
/// the wait ends after the last report, naming the interface, and the
/// launch then builds over what exists.
#[test]
fn bl3d_after_the_bound_the_wait_ends_and_names_the_interface() {
    let (answer, pauses, reports) =
        wait_reporting("eno1", vec![eno1(false)], std::time::Duration::from_secs(3));
    assert_eq!(
        answer,
        Err(vec!["eno1".to_string()]),
        "BL3d: at the bound the interface with no address is named"
    );
    assert_eq!(pauses.len(), 3, "BL3d: the wait runs the whole bound");
    assert_eq!(
        reports.iter().map(|r| r.checkpoint).collect::<Vec<_>>(),
        vec![1, 2, 3],
        "BL3d: one pending report per second of the bound"
    );
}

/// BL3d: `all` and `localhost` name no interface, so no report goes out.
#[test]
fn bl3d_no_pending_report_when_bind_names_no_interface() {
    for text in ["all", "localhost"] {
        let (_, pauses, reports) =
            wait_reporting(text, vec![vec![]], std::time::Duration::from_secs(3));
        assert!(pauses.is_empty(), "BL3d: `{text}` never pauses");
        assert!(
            reports.is_empty(),
            "BL3d: `{text}` never reports: {reports:?}"
        );
    }
}

/// BL3d: a named interface that holds an address already ends the wait at
/// once, with no report.
#[test]
fn bl3d_no_pending_report_when_the_named_interface_has_an_address() {
    let (answer, pauses, reports) = wait_reporting(
        "eno1, wlan0",
        vec![eno1(true)],
        std::time::Duration::from_secs(30),
    );
    assert_eq!(answer, Ok(vec![v4(192, 168, 1, 5)]));
    assert!(pauses.is_empty(), "BL3d: no wait");
    assert!(reports.is_empty(), "BL3d: no report: {reports:?}");
}

// BL4: the listener set follows the interfaces, and `[::]` falls back to `0.0.0.0`.

/// BL4 3: `[::]` that cannot be bound (no IPv6 on the machine) falls back to
/// `0.0.0.0` on the same port: the service still listens.
#[test]
fn bl4_3_all_falls_back_to_the_ipv4_wildcard_when_ipv6_cannot_bind() {
    let mut asked = Vec::new();
    let listeners = open_choice_with(&Bind::All, &dual_stack(), 0, |ip, port| {
        asked.push(ip);
        if ip.is_ipv6() {
            return Err(std::io::Error::from(std::io::ErrorKind::AddrNotAvailable));
        }
        open_listeners(&[ip], port).map(|mut one| one.remove(0))
    })
    .expect("the IPv4 wildcard opens when [::] cannot");
    assert_eq!(listeners.len(), 1, "one socket after the fallback");
    assert_eq!(
        listeners[0].local_addr().expect("an address").ip(),
        v4(0, 0, 0, 0),
        "the fallback is 0.0.0.0, not the loopback"
    );
    assert_eq!(asked, vec![v6("::"), v4(0, 0, 0, 0)], "[::] tried first");
}

/// BL4 3 (assumption): a `[::]` that fails for another reason (the port is
/// held) is an error, not a fallback to the IPv4 wildcard, which would reach
/// more than the choice names.
#[test]
fn bl4_3_all_does_not_fall_back_when_the_port_is_held() {
    let result = open_choice_with(&Bind::All, &dual_stack(), 0, |ip, _port| {
        if ip.is_ipv6() {
            return Err(std::io::Error::from(std::io::ErrorKind::AddrInUse));
        }
        panic!("the IPv4 wildcard must not be tried for a held port");
    });
    assert!(result.is_err(), "a held port is an error, not a fallback");
}

/// BL4 3: a `localhost` choice whose address cannot bind is an error: it never
/// widens to the wildcard.
#[test]
fn bl4_3_localhost_never_widens_to_the_wildcard() {
    let bind = parse("localhost").expect("localhost parses");
    let result = open_choice_with(&bind, &dual_stack(), 0, |ip, _port| {
        if ip == v4(127, 0, 0, 1) {
            return Err(std::io::Error::from(std::io::ErrorKind::AddrNotAvailable));
        }
        panic!("no other address may be tried: {ip}");
    });
    assert!(
        result.is_err(),
        "a refused loopback is an error, no wildcard"
    );
}

/// BL4 4: a re-read that adds an address opens it, and one that drops an
/// address closes it; the addresses both read keep their sockets.
#[test]
fn bl4_4_follow_opens_a_new_address_and_closes_a_gone_one() {
    let bound = vec![v4(192, 168, 1, 10), v4(192, 168, 1, 11)];
    let resolved = vec![v4(192, 168, 1, 11), v4(192, 168, 2, 20)];
    assert_eq!(
        follow(&bound, &resolved),
        Follow {
            open: vec![v4(192, 168, 2, 20)],
            close: vec![v4(192, 168, 1, 10)],
        },
    );
}

/// BL4 4: a re-read with the same addresses changes no listener (a DHCP renewal
/// with the same address). Not an absence rule: the stub panics, so this is
/// red by the stub until the plan is written.
#[test]
fn bl4_4_follow_with_the_same_addresses_changes_nothing() {
    let same = vec![v4(192, 168, 1, 10)];
    assert_eq!(follow(&same, &same), Follow::default());
}

/// BL4 4: an empty re-read closes every socket, and the next one opens again.
#[test]
fn bl4_4_follow_an_empty_set_closes_everything() {
    let bound = vec![v4(192, 168, 1, 10)];
    assert_eq!(
        follow(&bound, &[]),
        Follow {
            open: vec![],
            close: vec![v4(192, 168, 1, 10)],
        },
    );
}

// ── BL5s: the urls a choice gives (ARCHITECTURE.md "(4) What the links and the
// gateway's backends use"). Link-local addresses are left out, as a URL of one
// would need a zone; the 127.0.0.1 url leads every choice that holds localhost.

fn bl5s_choice(text: &str) -> Bind {
    parse(text).expect("a valid bind choice")
}

/// bl5s: `all` gives the loopback url first: the page's own host is the web
/// UI's business, the manager only knows the machine.
#[test]
fn bl5s_all_gives_the_loopback_url_first() {
    let got = urls(&bl5s_choice("all"), 23611, &dual_stack());
    assert_eq!(
        got.first().map(String::as_str),
        Some("http://127.0.0.1:23611/"),
        "bl5s: all leads with the loopback url, got {got:?}"
    );
}

/// bl5s: `localhost` gives the 127.0.0.1 url first.
#[test]
fn bl5s_localhost_gives_the_loopback_url_first() {
    let got = urls(&bl5s_choice("localhost"), 23611, &dual_stack());
    assert_eq!(
        got.first().map(String::as_str),
        Some("http://127.0.0.1:23611/"),
        "bl5s: localhost leads with 127.0.0.1, got {got:?}"
    );
}

/// bl5s: an interface's urls are its IPv4 first, then its IPv6 bracketed, in
/// that order whatever order the kernel lists them in (here IPv6 comes first).
#[test]
fn bl5s_an_interface_gives_ipv4_first_then_bracketed_ipv6() {
    let machine = vec![iface(
        "eno1",
        vec![v6("2001:db8::10"), v4(192, 168, 1, 10), v6("fe80::1")],
    )];
    let got = urls(&bl5s_choice("eno1"), 23611, &machine);
    assert_eq!(
        got,
        vec![
            "http://192.168.1.10:23611/".to_string(),
            "http://[2001:db8::10]:23611/".to_string(),
        ],
        "bl5s: IPv4 first, IPv6 bracketed, link-local left out"
    );
}

/// bl5s: an interface whose only IPv6 address is link-local gives no url.
#[test]
fn bl5s_a_link_local_only_interface_gives_no_url() {
    let machine = vec![iface("eno1", vec![v6("fe80::1")])];
    let got = urls(&bl5s_choice("eno1"), 23611, &machine);
    assert!(
        got.is_empty(),
        "bl5s: a link-local address is no url, got {got:?}"
    );
}

/// bl5s: a name the machine does not hold gives no url (the choice resolves to
/// nothing, so there is no address to link to).
#[test]
fn bl5s_an_unknown_name_gives_no_url() {
    let got = urls(&bl5s_choice("wlan9"), 23611, &dual_stack());
    assert!(
        got.is_empty(),
        "bl5s: an unknown name gives no url, got {got:?}"
    );
}

/// bl5s: `localhost, eno1` keeps the loopback url first and lists the
/// interface's IPv4 url after it.
#[test]
fn bl5s_localhost_with_an_interface_keeps_the_loopback_url_first() {
    let got = urls(&bl5s_choice("localhost, eno1"), 23611, &dual_stack());
    assert_eq!(
        got.first().map(String::as_str),
        Some("http://127.0.0.1:23611/"),
        "bl5s: loopback first, got {got:?}"
    );
    assert!(
        got.iter().any(|u| u == "http://192.168.1.10:23611/"),
        "bl5s: the interface's url is listed, got {got:?}"
    );
}

/// BL5s leftover: an IPv4 link-local address (169.254.x.x, a machine with no
/// DHCP) is KEPT in the urls: only the IPv6 link-local is left out, a url of
/// one needing a zone; the IPv4 one needs none.
#[test]
fn bl5s_an_ipv4_link_local_address_is_kept_in_the_urls() {
    let machine = vec![iface("eno1", vec![v4(169, 254, 1, 10)])];
    let got = urls(&bl5s_choice("eno1"), 23611, &machine);
    assert_eq!(
        got,
        vec!["http://169.254.1.10:23611/".to_string()],
        "BL5s leftover: the IPv4 link-local is kept, got {got:?}"
    );
}

// BL4d: one line per address that keeps failing to open.

fn bl4d_addr(last: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(127, 0, 0, last))
}

#[test]
fn bl4d_c_an_address_that_keeps_failing_is_told_once() {
    let mut retries = Retries::default();
    assert!(retries.failed(bl4d_addr(2)), "the first failure is told");
    assert!(!retries.failed(bl4d_addr(2)), "a retry is not told again");
    assert!(retries.failed(bl4d_addr(3)), "another address is told");
}

#[test]
fn bl4d_c_an_address_that_opened_is_told_when_it_fails_again() {
    let mut retries = Retries::default();
    retries.failed(bl4d_addr(2));
    retries.opened(bl4d_addr(2));
    assert!(retries.failed(bl4d_addr(2)));
    assert!(!retries.failed(bl4d_addr(2)));
}

#[test]
fn bl4d_c_an_address_the_choice_dropped_is_forgotten_and_a_kept_one_is_not() {
    let mut retries = Retries::default();
    retries.failed(bl4d_addr(2));
    retries.failed(bl4d_addr(3));
    retries.keep(&[bl4d_addr(3)]);
    assert!(
        retries.failed(bl4d_addr(2)),
        "it left the choice and came back"
    );
    assert!(!retries.failed(bl4d_addr(3)), "it stayed: still told once");
}
