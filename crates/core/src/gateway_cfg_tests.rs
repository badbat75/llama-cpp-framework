use super::*;

/// The shipped default address, written out (not the constant, which a test
/// of the constant would not pin).
fn default_listen() -> SocketAddr {
    "127.0.0.1:23600".parse().expect("address")
}

/// A `ConfigError` naming `[section]` and `key`.
fn refused(section: &str, key: &str) -> ConfigError {
    ConfigError {
        section: section.to_string(),
        key: key.to_string(),
    }
}

/// GW1: a `gateway.ini` with no `[Gateway]` section listens at 127.0.0.1:23600.
#[test]
fn gw1_gateway_listen_defaults_without_a_section() {
    let config = parse("").expect("an empty file parses");
    assert_eq!(
        config.listen,
        default_listen(),
        "no section: the default address"
    );
}

/// GW1: a `[Gateway]` section with no `Listen` key listens at the default too.
#[test]
fn gw1_gateway_listen_defaults_without_a_key() {
    let config = parse("[Gateway]\n").expect("a section with no key parses");
    assert_eq!(
        config.listen,
        default_listen(),
        "no key: the default address"
    );
}

/// GW1: the `Listen` of `[Gateway]` is the address it names.
#[test]
fn gw1_gateway_listen_reads_its_own_value() {
    let config = parse("[Gateway]\nListen = 0.0.0.0:9000\n").expect("parses");
    assert_eq!(
        config.listen,
        "0.0.0.0:9000".parse::<SocketAddr>().expect("address"),
        "the value is the address"
    );
}

/// GW1: a `Listen` that is not an `ip:port` is refused, naming the section and
/// the key (a host name is no address).
#[test]
fn gw1_gateway_listen_bad_address_is_refused() {
    assert_eq!(
        parse("[Gateway]\nListen = localhost:8591\n"),
        Err(refused("Gateway", "Listen")),
    );
}

/// GW1: a blank `Listen` is refused, as a blank `[Bff] Listen` is.
#[test]
fn gw1_gateway_listen_blank_is_refused() {
    assert_eq!(
        parse("[Gateway]\nListen =\n"),
        Err(refused("Gateway", "Listen")),
    );
}

/// GW1: `Source` absent and `Source = manager` read the same: the manager.
#[test]
fn gw1_source_absent_and_manager_read_the_same() {
    let absent = parse("[Gateway]\nListen = 127.0.0.1:8591\n").expect("parses");
    let named = parse("[Gateway]\nSource = manager\n").expect("parses");
    assert_eq!(absent.source, Source::Manager, "absent is the manager");
    assert_eq!(named.source, Source::Manager, "manager is the manager");
    assert_eq!(absent.source, named.source, "the two read the same");
}

/// GW1: `Source = director` is refused until step 14, naming the key.
#[test]
fn gw1_source_director_is_refused_naming_the_key() {
    assert_eq!(
        parse("[Gateway]\nSource = director\n"),
        Err(refused("Gateway", "Source")),
    );
}

/// GW1: any other word for `Source` is refused, naming the key.
#[test]
fn gw1_source_another_word_is_refused() {
    assert_eq!(
        parse("[Gateway]\nSource = local\n"),
        Err(refused("Gateway", "Source")),
    );
}

/// GW1: a blank `Source` is refused, naming the key (a blank value is a value,
/// not the default).
#[test]
fn gw1_source_blank_is_refused() {
    assert_eq!(
        parse("[Gateway]\nSource =\n"),
        Err(refused("Gateway", "Source")),
    );
}

/// GW1: a `[Backend <name>]` section is refused, not ignored: backends are the
/// source's, not this file's.
#[test]
fn gw1_backend_section_is_refused() {
    assert!(
        parse("[Backend gpu1]\nUrl = http://10.0.0.5:8581\n").is_err(),
        "a backend section in gateway.ini is refused"
    );
}

/// GW1: an unknown key of `[Gateway]` is refused, naming the key: a leftover
/// setting must not look applied.
#[test]
fn gw1_unknown_gateway_key_is_refused() {
    assert_eq!(
        parse("[Gateway]\nLocalInstances = true\n"),
        Err(refused("Gateway", "LocalInstances")),
    );
}

/// GW1 review: a key before any section is refused.
#[test]
fn gw1_a_key_before_any_section_is_refused() {
    assert!(
        parse("Listen = 127.0.0.1:8591\n").is_err(),
        "a key outside a section is refused"
    );
}

/// GW1 review: a malformed header (no closing `]`, or trailing text after it)
/// is refused.
#[test]
fn gw1_a_malformed_header_is_refused() {
    for bad in [
        "[Gateway\nListen = 127.0.0.1:8591\n",
        "[Gateway] ; note\nListen = 127.0.0.1:8591\n",
    ] {
        assert!(
            parse(bad).is_err(),
            "a malformed header is refused: {bad:?}"
        );
    }
}

/// GW1 review: a line with no `=` is refused.
#[test]
fn gw1_a_line_without_an_equals_sign_is_refused() {
    assert!(
        parse("[Gateway]\nListen 127.0.0.1:8591\n").is_err(),
        "a line with no = is refused"
    );
}

/// GW1 review: a byte-order mark before `[Gateway]` is stripped, and the
/// `Listen` after it is read.
#[test]
fn gw1_a_bom_before_gateway_is_stripped() {
    let config = parse("\u{feff}[Gateway]\nListen = 0.0.0.0:9000\n").expect("parses");
    assert_eq!(
        config.listen,
        "0.0.0.0:9000".parse::<SocketAddr>().expect("address"),
        "the BOM is no part of the header"
    );
}

/// GW1 review: a key given twice in `[Gateway]` is refused, for `Listen` and
/// for `Source` alike.
#[test]
fn gw1_a_repeated_gateway_key_is_refused() {
    assert_eq!(
        parse("[Gateway]\nListen = 0.0.0.0:9000\nListen = 0.0.0.0:9001\n"),
        Err(refused("Gateway", "Listen")),
        "a repeated Listen is refused"
    );
    assert_eq!(
        parse("[Gateway]\nSource = director\nSource = manager\n"),
        Err(refused("Gateway", "Source")),
        "a repeated Source is refused"
    );
}

/// GW1 review: a line with no `=` is refused, and the line's text never reaches
/// the error: a pasted key line must not come back in a message. Before any
/// section and inside one alike.
#[test]
fn gw1_a_line_without_an_equals_sign_does_not_reach_the_error() {
    let pasted = "pai_3f9a2c1e_000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    for text in [format!("{pasted}\n"), format!("[Gateway]\n{pasted}\n")] {
        let err = parse(&text).expect_err("a line with no = is refused");
        let shown = format!("{err:?}");
        assert!(
            !shown.contains(pasted),
            "the line's text is in the error: {shown}"
        );
    }
}

/// P1 (ARCHITECTURE.md "Default TCP ports"): the gateway's code default is 23600,
/// the port the engines' range (23620 and up) never reaches. The constant and the
/// parse of an empty file both answer it.
#[test]
fn p1_the_gateway_listens_at_23600_when_its_file_says_nothing() {
    assert_eq!(
        DEFAULT_LISTEN,
        default_listen(),
        "the constant is 127.0.0.1:23600"
    );
    assert_eq!(
        parse("").expect("an empty file parses").listen,
        "127.0.0.1:23600".parse::<SocketAddr>().expect("address"),
        "no gateway.ini text: the default address"
    );
}

/// BL1: a `[Gateway]` with `Bind` and `Port` is accepted, and the port is the
/// one `Port` names.
#[test]
fn bl1_gateway_bind_and_port_are_accepted() {
    let config = parse("[Gateway]\nBind = localhost\nPort = 23601\n")
        .expect("Bind and Port are keys of the gateway file");
    assert_eq!(config.listen.port(), 23601, "Port is the gateway's port");
}

/// BL1: a `Bind` with no `Port` takes the port of the `Listen` beside it.
#[test]
fn bl1_gateway_bind_without_a_port_takes_listens_port() {
    let config = parse("[Gateway]\nListen = 127.0.0.1:9000\nBind = localhost\n")
        .expect("Bind beside Listen parses");
    assert_eq!(config.listen.port(), 9000, "Listen's port");
}

/// BL1: a `Bind` with no `Port` and no `Listen` takes the default port, 23600.
#[test]
fn bl1_gateway_bind_without_a_port_takes_the_default_port() {
    let config = parse("[Gateway]\nBind = all\n").expect("Bind alone parses");
    assert_eq!(config.listen.port(), 23600, "the gateway's default port");
}

/// BL1 guard (green today): a key that is neither `Listen`, `Source`, `Bind` nor
/// `Port` is still refused, naming the section and the key.
#[test]
fn bl1_gateway_an_unknown_key_is_still_refused() {
    assert_eq!(
        parse("[Gateway]\nHostname = localhost\n"),
        Err(refused("Gateway", "Hostname")),
    );
}

/// BL1: `Bind = all` is carried as the choice itself: the file's `Listen` default
/// (the loopback literal) must not stand in for it.
#[test]
fn bl1_gateway_bind_all_is_carried_as_the_choice() {
    let config = parse("[Gateway]\nBind = all\n").expect("Bind alone parses");
    assert_eq!(
        config.bind,
        Some(crate::bind::Bind::All),
        "the choice is all, not a loopback address"
    );
}

/// BL1 guard: a file with `Listen` and no `Bind` carries no choice: the address is
/// the literal.
#[test]
fn bl1_gateway_a_listen_literal_carries_no_bind() {
    let config = parse("[Gateway]\nListen = 0.0.0.0:9000\n").expect("parses");
    assert_eq!(config.bind, None, "no Bind key: no choice");
}

/// BL1 guard: a `Bind` the grammar refuses is refused naming the key.
#[test]
fn bl1_gateway_an_invalid_bind_is_refused_naming_the_key() {
    assert_eq!(
        parse("[Gateway]\nBind = all, eno1\n"),
        Err(refused("Gateway", "Bind")),
    );
}

/// BL1 guard: a `Port` that is not a port (a word, or past 65535) is refused
/// naming the key.
#[test]
fn bl1_gateway_an_invalid_port_is_refused_naming_the_key() {
    for bad in ["abc", "70000"] {
        assert_eq!(
            parse(&format!("[Gateway]\nPort = {bad}\n")),
            Err(refused("Gateway", "Port")),
            "{bad} is not a port"
        );
    }
}

/// BL1 guard: `Port` keeps the IP of `Listen`: only the port changes.
#[test]
fn bl1_gateway_port_keeps_listens_ip() {
    let config = parse("[Gateway]\nListen = 0.0.0.0:9000\nPort = 9001\n").expect("parses");
    assert_eq!(
        config.listen,
        "0.0.0.0:9001".parse::<SocketAddr>().expect("address"),
        "the IP is Listen's, the port is Port's"
    );
}

/// The interface list of the bind-form tests: `eno1` with an IPv4 address.
fn machine() -> Vec<crate::bind::Interface> {
    vec![crate::bind::Interface {
        name: "eno1".into(),
        addrs: vec![
            "fe80::1".parse().expect("v6"),
            "192.168.1.5".parse().expect("v4"),
        ],
    }]
}

/// BL2b D1: a bind-form `gateway.ini` with no `Listen` listens on `Port` at the
/// IP the choice resolves to: `all` is the IPv4 wildcard.
#[test]
fn bl2b_d1_gateway_all_listens_on_the_wildcard_at_port() {
    let config = parse("[Gateway]\nBind = all\nPort = 23601\n").expect("parses");
    assert_eq!(
        config.listen,
        "0.0.0.0:23601".parse::<SocketAddr>().expect("address"),
        "BL2b D1: all is 0.0.0.0 on Port"
    );
}

/// BL2b D1: an interface listens on its first IPv4 address on `Port`.
#[test]
fn bl2b_d1_gateway_interface_listens_on_its_first_ipv4_at_port() {
    let config = parse_over("[Gateway]\nBind = eno1\nPort = 23601\n", &machine()).expect("parses");
    assert_eq!(
        config.listen,
        "192.168.1.5:23601".parse::<SocketAddr>().expect("address"),
        "BL2b D1: eno1's IPv4 on Port"
    );
}

/// BL2 leftover: the single-address reader reads `localhost` as the IPv4
/// loopback on `Port` (the full-set reader lists both loopbacks, BL4 1).
#[test]
fn bl2b_d1_gateway_localhost_reads_the_ipv4_loopback() {
    let config = parse("[Gateway]\nBind = localhost\nPort = 23601\n").expect("parses");
    assert_eq!(
        config.listen,
        "127.0.0.1:23601".parse::<SocketAddr>().expect("address"),
        "BL2 leftover: localhost is 127.0.0.1 on Port"
    );
}

/// BL2 leftover: the single-address reader reads an interface with no IPv4
/// address as the loopback fallback (an IPv6-only address gives the reader no
/// IPv4, and the rule falls back to 127.0.0.1).
#[test]
fn bl2b_d1_gateway_an_ipv6_only_interface_reads_the_loopback_fallback() {
    let config =
        parse_over("[Gateway]\nBind = wlan0\nPort = 23601\n", &bl4_machine()).expect("parses");
    assert_eq!(
        config.listen,
        "127.0.0.1:23601".parse::<SocketAddr>().expect("address"),
        "BL2 leftover: an IPv6-only interface falls back to the loopback"
    );
}

/// BL2b D1: `listen_at` reads a bind-form `gateway.ini` on disk the same way.
#[test]
fn bl2b_d1_gateway_listen_at_reads_a_bind_form_file_on_its_port() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("gateway.ini");
    std::fs::write(&path, "[Gateway]\nBind = all\nPort = 23601\n").expect("seed");
    assert_eq!(
        listen_at(&path),
        Some("0.0.0.0:23601".parse::<SocketAddr>().expect("address")),
        "BL2b D1: the file's address for the choice"
    );
}

/// The machine of the BL4 reader tests: `lo` with both loopbacks, `wlan0` with an
/// IPv6 address only.
fn bl4_machine() -> Vec<crate::bind::Interface> {
    vec![
        crate::bind::Interface {
            name: "lo".into(),
            addrs: vec!["127.0.0.1".parse().expect("v4"), "::1".parse().expect("v6")],
        },
        crate::bind::Interface {
            name: "wlan0".into(),
            addrs: vec!["2001:db8::20".parse().expect("v6")],
        },
    ]
}

/// BL4 1: `localhost` gives the gateway both loopbacks on its port.
#[test]
fn bl4_1_gateway_localhost_lists_both_loopbacks() {
    assert_eq!(
        listen_set_over(
            "[Gateway]\nBind = localhost\nPort = 23600\n",
            &bl4_machine()
        ),
        Ok(vec![
            "127.0.0.1:23600".parse().expect("address"),
            "[::1]:23600".parse().expect("address"),
        ]),
    );
}

/// BL4 1: an interface with only an IPv6 address lists that address alone, on
/// the port; no IPv4 address is invented for it.
#[test]
fn bl4_1_gateway_an_ipv6_only_interface_lists_its_v6() {
    assert_eq!(
        listen_set_over("[Gateway]\nBind = wlan0\nPort = 23600\n", &bl4_machine()),
        Ok(vec!["[2001:db8::20]:23600".parse().expect("address")]),
    );
}

/// BL4 1, fails closed: a name the machine does not hold lists nothing.
#[test]
fn bl4_1_gateway_an_unknown_interface_lists_nothing() {
    assert_eq!(
        listen_set_over("[Gateway]\nBind = wlan9\nPort = 23600\n", &bl4_machine()),
        Ok(vec![]),
    );
}

/// BL4 1: a `Listen` alone lists its one address, as before.
#[test]
fn bl4_1_gateway_a_listen_alone_lists_its_one_address() {
    assert_eq!(
        listen_set_over("[Gateway]\nListen = 127.0.0.1:9000\n", &bl4_machine()),
        Ok(vec!["127.0.0.1:9000".parse().expect("address")]),
    );
}

/// BL4 1 (assumption, as the bff): port 0 is refused for a choice.
#[test]
fn bl4_1_gateway_a_bind_on_port_zero_is_refused() {
    assert!(
        listen_set_over("[Gateway]\nBind = localhost\nPort = 0\n", &bl4_machine()).is_err(),
        "port 0 in a choice is refused"
    );
}

/// GQ2a: a file without the four limit keys gives the design's defaults: 32
/// places, a queue of 256, a 30 s wait and a 32 MiB body.
#[test]
fn gq2a_1_the_limits_default_when_their_keys_are_absent() {
    let config = parse("[Gateway]\nListen = 127.0.0.1:23600\n").expect("parses");
    assert_eq!(config.in_flight, 32, "InFlight defaults to 32");
    assert_eq!(config.queue_length, 256, "QueueLength defaults to 256");
    assert_eq!(config.queue_wait, 30, "QueueWait defaults to 30 s");
    assert_eq!(config.body_size, 32, "BodySize defaults to 32 MiB");
}

/// GQ2a: `InFlight` takes 1 to 1024; the value on each bound is read, the value
/// past either bound is refused, naming the key.
#[test]
fn gq2a_2_in_flight_takes_1_to_1024() {
    assert_eq!(
        parse("[Gateway]\nInFlight = 1\n")
            .expect("1 parses")
            .in_flight,
        1
    );
    assert_eq!(
        parse("[Gateway]\nInFlight = 1024\n")
            .expect("1024 parses")
            .in_flight,
        1024
    );
    assert_eq!(
        parse("[Gateway]\nInFlight = 0\n"),
        Err(refused("Gateway", "InFlight"))
    );
    assert_eq!(
        parse("[Gateway]\nInFlight = 1025\n"),
        Err(refused("Gateway", "InFlight"))
    );
}

/// GQ2a: `QueueLength` takes 0 to 4096 (0 is no queue); -1 and 4097 are refused.
#[test]
fn gq2a_3_queue_length_takes_0_to_4096() {
    assert_eq!(
        parse("[Gateway]\nQueueLength = 0\n")
            .expect("0 parses")
            .queue_length,
        0
    );
    assert_eq!(
        parse("[Gateway]\nQueueLength = 4096\n")
            .expect("4096 parses")
            .queue_length,
        4096
    );
    assert_eq!(
        parse("[Gateway]\nQueueLength = -1\n"),
        Err(refused("Gateway", "QueueLength"))
    );
    assert_eq!(
        parse("[Gateway]\nQueueLength = 4097\n"),
        Err(refused("Gateway", "QueueLength"))
    );
}

/// GQ2a: `QueueWait` takes whole seconds, 1 to 3600; 0 and 3601 are refused.
#[test]
fn gq2a_4_queue_wait_takes_1_to_3600_seconds() {
    assert_eq!(
        parse("[Gateway]\nQueueWait = 1\n")
            .expect("1 parses")
            .queue_wait,
        1
    );
    assert_eq!(
        parse("[Gateway]\nQueueWait = 3600\n")
            .expect("3600 parses")
            .queue_wait,
        3600
    );
    assert_eq!(
        parse("[Gateway]\nQueueWait = 0\n"),
        Err(refused("Gateway", "QueueWait"))
    );
    assert_eq!(
        parse("[Gateway]\nQueueWait = 3601\n"),
        Err(refused("Gateway", "QueueWait"))
    );
}

/// GQ2a: `BodySize` is whole MiB, 1 to 1024; 0 and 1025 are refused.
#[test]
fn gq2a_5_body_size_takes_whole_mib_from_1_to_1024() {
    assert_eq!(
        parse("[Gateway]\nBodySize = 1\n")
            .expect("1 parses")
            .body_size,
        1
    );
    assert_eq!(
        parse("[Gateway]\nBodySize = 1024\n")
            .expect("1024 parses")
            .body_size,
        1024
    );
    assert_eq!(
        parse("[Gateway]\nBodySize = 0\n"),
        Err(refused("Gateway", "BodySize"))
    );
    assert_eq!(
        parse("[Gateway]\nBodySize = 1025\n"),
        Err(refused("Gateway", "BodySize"))
    );
}

/// GQ2a: a figure that is not a whole number is refused, naming its key: a
/// decimal, a word, a unit suffix.
#[test]
fn gq2a_6_a_non_integer_figure_is_refused_naming_its_key() {
    for (key, bad) in [
        ("InFlight", "2.5"),
        ("QueueLength", "ten"),
        ("QueueWait", "1.5"),
        ("BodySize", "32M"),
    ] {
        assert_eq!(
            parse(&format!("[Gateway]\n{key} = {bad}\n")),
            Err(refused("Gateway", key)),
            "{key} = {bad} is refused"
        );
    }
}

/// GQ2a (review leftover): a figure past the integer range is refused naming its
/// key, never read as a wrapped number.
#[test]
fn gq2a_9_an_overflowing_figure_is_refused_naming_its_key() {
    for key in ["InFlight", "QueueLength", "QueueWait", "BodySize"] {
        assert_eq!(
            parse(&format!("[Gateway]\n{key} = 99999999999999999999\n")),
            Err(refused("Gateway", key)),
            "{key} past the range is refused"
        );
    }
}

/// GQ2a (review leftover): a figure key with no value is refused naming its key.
#[test]
fn gq2a_10_an_empty_figure_is_refused_naming_its_key() {
    for key in ["InFlight", "QueueLength", "QueueWait", "BodySize"] {
        assert_eq!(
            parse(&format!("[Gateway]\n{key} =\n")),
            Err(refused("Gateway", key)),
            "{key} with no value is refused"
        );
    }
}

/// GQ2a: the judges the manager's save and the gateway's start share each
/// refuse with their own key, and pass the value they are given.
#[test]
fn gq2a_7_each_figure_judge_refuses_with_its_own_key() {
    assert_eq!(judge_in_flight(32), Ok(32));
    assert_eq!(judge_in_flight(0), Err("gateway-in-flight-invalid"));
    assert_eq!(judge_in_flight(1025), Err("gateway-in-flight-invalid"));
    assert_eq!(judge_queue_length(256), Ok(256));
    assert_eq!(judge_queue_length(-1), Err("gateway-queue-length-invalid"));
    assert_eq!(
        judge_queue_length(4097),
        Err("gateway-queue-length-invalid")
    );
    assert_eq!(judge_queue_wait(30), Ok(30));
    assert_eq!(judge_queue_wait(0), Err("gateway-queue-wait-invalid"));
    assert_eq!(judge_queue_wait(3601), Err("gateway-queue-wait-invalid"));
    assert_eq!(judge_body_size(32), Ok(32));
    assert_eq!(judge_body_size(0), Err("gateway-body-size-invalid"));
    assert_eq!(judge_body_size(1025), Err("gateway-body-size-invalid"));
}

/// GQ2b: every refusal key the gateway's figures and the `gateway` save answer
/// has a text in `cli.toml` (`strings_lint` checks the keys the code asks, not these).
#[test]
fn gq2b_each_figure_refusal_key_has_a_text_in_cli_toml() {
    let cli = include_str!("../strings/cli.toml");
    for key in [
        "gateway-in-flight-invalid",
        "gateway-queue-length-invalid",
        "gateway-queue-wait-invalid",
        "gateway-body-size-invalid",
        "gateway-setting-invalid",
    ] {
        let line = format!("{key} = ");
        assert!(
            cli.lines().any(|l| l.starts_with(&line)),
            "GQ2b: {key} has no text in cli.toml"
        );
    }
}

/// GW5c: a file without `AffinityTtl` gives one hour (3600 s), so nothing
/// changes unasked.
#[test]
fn gw5c_1_the_affinity_ttl_defaults_to_one_hour() {
    let config = parse("[Gateway]\nListen = 127.0.0.1:23600\n").expect("parses");
    assert_eq!(config.affinity_ttl, 3600, "AffinityTtl defaults to 3600 s");
}

/// GW5c: `AffinityTtl` takes whole seconds, 60 to 86400; 59 and 86401 are
/// refused naming the key.
#[test]
fn gw5c_2_the_affinity_ttl_takes_60_to_86400_seconds() {
    for (text, want) in [("60", 60), ("86400", 86400), ("7200", 7200)] {
        assert_eq!(
            parse(&format!("[Gateway]\nAffinityTtl = {text}\n"))
                .unwrap_or_else(|e| panic!("{text} parses: {e:?}"))
                .affinity_ttl,
            want
        );
    }
    for bad in ["59", "0", "86401", "-5"] {
        assert_eq!(
            parse(&format!("[Gateway]\nAffinityTtl = {bad}\n")),
            Err(refused("Gateway", "AffinityTtl")),
            "AffinityTtl = {bad} is refused"
        );
    }
}

/// GW5c: a value that is not a whole number, past the range, or empty is
/// refused naming the key.
#[test]
fn gw5c_3_a_bad_affinity_ttl_is_refused_naming_its_key() {
    for bad in ["1.5", "an hour", "1h", "99999999999999999999", ""] {
        assert_eq!(
            parse(&format!("[Gateway]\nAffinityTtl = {bad}\n")),
            Err(refused("Gateway", "AffinityTtl")),
            "AffinityTtl = {bad:?} is refused"
        );
    }
}

/// GW5c: the judge the manager's save and the gateway's start share.
#[test]
fn gw5c_4_the_affinity_ttl_judge_has_its_own_key_and_bounds() {
    assert_eq!(judge_affinity_ttl(3600), Ok(3600));
    assert_eq!(judge_affinity_ttl(60), Ok(60));
    assert_eq!(judge_affinity_ttl(86400), Ok(86400));
    assert_eq!(judge_affinity_ttl(59), Err("gateway-affinity-ttl-invalid"));
    assert_eq!(
        judge_affinity_ttl(86401),
        Err("gateway-affinity-ttl-invalid")
    );
}

/// GW5c: the figures' read answers the fifth figure like the four: the line
/// as written and the effective value (the default when the line is absent or
/// refused, with the keyed reason).
#[test]
fn gw5c_5_the_figures_read_carries_the_affinity_ttl() {
    let set = figures("[Gateway]\nAffinityTtl = 7200\n");
    assert_eq!(set.affinity_ttl.value.as_deref(), Some("7200"));
    assert_eq!(set.affinity_ttl.effective, 7200);
    let absent = figures("[Gateway]\nInFlight = 32\n");
    assert_eq!(absent.affinity_ttl.value, None);
    assert_eq!(absent.affinity_ttl.effective, 3600);
    let bad = figures("[Gateway]\nAffinityTtl = 59\n");
    assert_eq!(bad.affinity_ttl.value.as_deref(), Some("59"));
    assert_eq!(bad.affinity_ttl.effective, 3600);
    assert_eq!(
        bad.reason.map(|r| r.key),
        Some("gateway-affinity-ttl-invalid".to_string())
    );
}

/// GW5c: the section revision covers the `AffinityTtl` line, so a save over a
/// changed TTL is `Changed`; a line that is not one of the keys moves nothing.
#[test]
fn gw5c_6_the_revision_covers_the_affinity_ttl_line() {
    let a = setting_revision("[Gateway]\nPort = 23600\nAffinityTtl = 3600\n");
    let b = setting_revision("[Gateway]\nPort = 23600\nAffinityTtl = 3601\n");
    assert_ne!(a, b, "AffinityTtl is in the revision");
}

/// GW5c: the refusal key has a text in `cli.toml`.
#[test]
fn gw5c_7_the_affinity_ttl_refusal_key_has_a_text_in_cli_toml() {
    let cli = include_str!("../strings/cli.toml");
    assert!(
        cli.lines()
            .any(|l| l.starts_with("gateway-affinity-ttl-invalid = ")),
        "gateway-affinity-ttl-invalid has no text in cli.toml"
    );
}

// ── GQ7a: the keepalive members ──────────────────────────────────────────

/// GQ7a: a file without the four keys gives on, 30 s, 10 s, 3 probes.
#[test]
fn gq7a_1_the_keepalive_defaults_are_on_30_10_3() {
    let config = parse("[Gateway]\nListen = 127.0.0.1:23600\n").expect("parses");
    assert!(config.keepalive, "Keepalive defaults to on");
    assert_eq!(config.keepalive_idle, 30, "KeepaliveIdle defaults to 30");
    assert_eq!(config.keepalive_interval, 10, "KeepaliveInterval to 10");
    assert_eq!(config.keepalive_count, 3, "KeepaliveCount to 3");
}

/// GQ7a: the four keys are read, with values no default produces.
#[test]
fn gq7a_2_the_keepalive_keys_are_read() {
    let config = parse(
        "[Gateway]\nKeepalive = false\nKeepaliveIdle = 37\nKeepaliveInterval = 7\nKeepaliveCount = 5\n",
    )
    .expect("parses");
    assert!(!config.keepalive, "Keepalive = false is read");
    assert_eq!(config.keepalive_idle, 37);
    assert_eq!(config.keepalive_interval, 7);
    assert_eq!(config.keepalive_count, 5);
    let on = parse("[Gateway]\nKeepalive = true\n").expect("parses");
    assert!(on.keepalive);
}

/// GQ7a: each figure takes its bounds and refuses the value just past them,
/// naming its own key.
#[test]
fn gq7a_3_each_keepalive_figure_takes_its_bounds_and_refuses_past_them() {
    let cases: [(&str, [&str; 2], [&str; 4]); 3] = [
        ("KeepaliveIdle", ["10", "7200"], ["9", "7201", "0", "-1"]),
        ("KeepaliveInterval", ["1", "300"], ["0", "301", "-1", "1.5"]),
        ("KeepaliveCount", ["1", "127"], ["0", "128", "-1", "ten"]),
    ];
    for (key, good, bad) in cases {
        for text in good {
            assert!(
                parse(&format!("[Gateway]\n{key} = {text}\n")).is_ok(),
                "{key} = {text} parses"
            );
        }
        for text in bad {
            assert_eq!(
                parse(&format!("[Gateway]\n{key} = {text}\n")),
                Err(refused("Gateway", key)),
                "{key} = {text} is refused at its key"
            );
        }
    }
}

/// GQ7a: `Keepalive` is `true` or `false` exactly; another word, or an empty
/// value, is refused at its key.
#[test]
fn gq7a_4_a_bad_keepalive_word_is_refused_naming_its_key() {
    for good in ["true", "false"] {
        assert!(
            parse(&format!("[Gateway]\nKeepalive = {good}\n")).is_ok(),
            "Keepalive = {good} parses"
        );
    }
    for bad in ["yes", "1", "on", "TRUE", "30", ""] {
        assert_eq!(
            parse(&format!("[Gateway]\nKeepalive = {bad}\n")),
            Err(refused("Gateway", "Keepalive")),
            "Keepalive = {bad:?} is refused"
        );
    }
}

/// GQ7a: the four judges, each with its own refusal key and bounds.
#[test]
fn gq7a_5_the_keepalive_judges_have_their_own_keys_and_bounds() {
    assert_eq!(judge_keepalive("true"), Ok(true));
    assert_eq!(judge_keepalive("false"), Ok(false));
    assert_eq!(judge_keepalive("maybe"), Err("gateway-keepalive-invalid"));
    assert_eq!(judge_keepalive_idle(10), Ok(10));
    assert_eq!(judge_keepalive_idle(7200), Ok(7200));
    assert_eq!(
        judge_keepalive_idle(9),
        Err("gateway-keepalive-idle-invalid")
    );
    assert_eq!(
        judge_keepalive_idle(7201),
        Err("gateway-keepalive-idle-invalid")
    );
    assert_eq!(judge_keepalive_interval(1), Ok(1));
    assert_eq!(judge_keepalive_interval(300), Ok(300));
    assert_eq!(
        judge_keepalive_interval(0),
        Err("gateway-keepalive-interval-invalid")
    );
    assert_eq!(
        judge_keepalive_interval(301),
        Err("gateway-keepalive-interval-invalid")
    );
    assert_eq!(judge_keepalive_count(1), Ok(1));
    assert_eq!(judge_keepalive_count(127), Ok(127));
    assert_eq!(
        judge_keepalive_count(0),
        Err("gateway-keepalive-count-invalid")
    );
    assert_eq!(
        judge_keepalive_count(128),
        Err("gateway-keepalive-count-invalid")
    );
}

/// GQ7a: the figures' read carries the four: the line as written and the
/// effective value, the default and the keyed reason for a refused line.
#[test]
fn gq7a_6_the_figures_read_carries_the_keepalive_members() {
    let set = figures(
        "[Gateway]\nKeepalive = false\nKeepaliveIdle = 37\nKeepaliveInterval = 7\nKeepaliveCount = 5\n",
    );
    assert_eq!(set.keepalive.value, Some(false));
    assert!(!set.keepalive.effective);
    assert_eq!(set.keepalive_idle.value.as_deref(), Some("37"));
    assert_eq!(set.keepalive_idle.effective, 37);
    assert_eq!(set.keepalive_interval.effective, 7);
    assert_eq!(set.keepalive_count.effective, 5);
    assert_eq!(set.reason, None);
    let absent = figures("[Gateway]\nInFlight = 32\n");
    assert_eq!(absent.keepalive.value, None);
    assert!(absent.keepalive.effective);
    assert_eq!(absent.keepalive_idle.value, None);
    assert_eq!(absent.keepalive_idle.effective, 30);
    assert_eq!(absent.keepalive_interval.effective, 10);
    assert_eq!(absent.keepalive_count.effective, 3);
}

/// GQ7a: a refused line reads as the default with its keyed reason, one
/// per member.
#[test]
fn gq7a_7_a_refused_keepalive_line_reads_as_default_with_its_reason() {
    for (line, key) in [
        ("Keepalive = maybe", "gateway-keepalive-invalid"),
        ("KeepaliveIdle = 9", "gateway-keepalive-idle-invalid"),
        (
            "KeepaliveInterval = 301",
            "gateway-keepalive-interval-invalid",
        ),
        ("KeepaliveCount = 0", "gateway-keepalive-count-invalid"),
    ] {
        let read = figures(&format!("[Gateway]\n{line}\n"));
        assert_eq!(
            read.reason.map(|r| r.key),
            Some(key.to_string()),
            "{line} answers {key}"
        );
        assert!(read.keepalive.effective, "{line}: the switch stays on");
        assert_eq!(read.keepalive_idle.effective, 30, "{line}");
        assert_eq!(read.keepalive_interval.effective, 10, "{line}");
        assert_eq!(read.keepalive_count.effective, 3, "{line}");
    }
}

/// GQ7a: the revision covers the four lines, so a save over a changed
/// keepalive is `Changed`.
#[test]
fn gq7a_8_the_revision_covers_the_keepalive_lines() {
    let base = "[Gateway]\nPort = 23600\n";
    let a = setting_revision(base);
    for line in [
        "Keepalive = false",
        "KeepaliveIdle = 31",
        "KeepaliveInterval = 11",
        "KeepaliveCount = 4",
    ] {
        assert_ne!(
            a,
            setting_revision(&format!("{base}{line}\n")),
            "{line} is in the revision"
        );
    }
}

/// GQ7a: a file written before this slice keeps its revision: the SHA-256 of
/// its eight lines, the lines absent from it left out. Pinned against a
/// literal digest computed outside the code (`printf 'Port=23600\nInFlight=16\n'
/// | sha256sum`).
#[test]
fn gq7a_9_a_file_without_the_keepalive_lines_keeps_its_revision() {
    assert_eq!(
        setting_revision("[Gateway]\nPort = 23600\nInFlight = 16\n"),
        "875fd1b84863e7d117e30d1c10551d7133462c72c622292e835c406ad21e5e3a"
    );
}

/// GQ7a: the four refusal keys have a text in `cli.toml` and are known to
/// `checks.rs` (its key list and its text arm).
#[test]
fn gq7a_10_the_keepalive_refusal_keys_have_texts_and_a_checks_entry() {
    let cli = include_str!("../strings/cli.toml");
    let checks = include_str!("checks.rs");
    let production = checks.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    for key in [
        "gateway-keepalive-invalid",
        "gateway-keepalive-idle-invalid",
        "gateway-keepalive-interval-invalid",
        "gateway-keepalive-count-invalid",
    ] {
        assert!(
            cli.lines().any(|l| l.starts_with(&format!("{key} = "))),
            "{key} has no text in cli.toml"
        );
        assert!(
            production.matches(&format!("\"{key}\"")).count() >= 2,
            "{key} is not in checks.rs's list and text arm"
        );
    }
}

#[test]
fn gs111_row_name_and_row_of_round_trip_for_both_engines() {
    use crate::engine::Engine;
    for (engine, id) in [(Engine::LlamaCpp, "0f902a3d"), (Engine::Strata, "00ab12cd")] {
        let name = row_name(engine, id);
        assert_eq!(row_of(&name), Some((engine, id)), "{name}");
    }
}

#[test]
fn gs111_row_name_keeps_the_names_the_manager_gives_rows() {
    use crate::engine::Engine;
    assert_eq!(row_name(Engine::LlamaCpp, "0f902a3d"), "llama.cpp-0f902a3d");
    assert_eq!(
        row_name(Engine::Strata, "0f902a3d"),
        format!("{STRATA_ROW_PREFIX}0f902a3d")
    );
}

#[test]
fn gs111_row_of_refuses_an_unknown_prefix_and_an_empty_id() {
    for name in [
        "",
        "vllm-0f902a3d",
        "0f902a3d",
        "llama.cpp",
        "llama.cpp-",
        "strata-",
    ] {
        assert_eq!(row_of(name), None, "{name:?}");
    }
}

/// LT2: who answers which path, row by row; a use not known answers nothing.
#[test]
fn lt2_the_paths_of_each_engine_and_use() {
    use crate::engine::Engine::{LlamaCpp, Strata};
    let table: [(_, _, &[&str]); 4] = [
        (
            LlamaCpp,
            "text",
            &["/v1/chat/completions", "/v1/completions", "/v1/responses"],
        ),
        (LlamaCpp, "embedding", &["/v1/embeddings"]),
        (LlamaCpp, "rerank", &["/v1/rerank"]),
        (Strata, "text", &["/v1/chat/completions", "/v1/responses"]),
    ];
    for (engine, usage, paths) in table {
        assert_eq!(endpoints(engine, usage), Some(paths), "{engine:?} {usage}");
    }
    for unknown in ["", "vision", "Text"] {
        assert_eq!(endpoints(LlamaCpp, unknown), None, "{unknown:?}");
    }
}

/// LT2: the use is read from the model's section over `[*]`, in llama.cpp's spellings.
#[test]
fn lt2_the_use_of_a_model_is_its_section_over_the_common_one() {
    let cases = [
        ("[m]\n", "text"),
        ("[m]\nembeddings = false\n", "text"),
        ("[m]\nembeddings = true\n", "embedding"),
        ("[m]\nembedding = on\n", "embedding"),
        ("[m]\nLLAMA_ARG_EMBEDDINGS = 1\n", "embedding"),
        ("[m]\nrerank = enabled\n", "rerank"),
        ("[m]\nreranking = 1\n", "rerank"),
        ("[m]\nLLAMA_ARG_RERANKING = true\n", "rerank"),
        ("[m]\nembeddings = 1\nrerank = 1\n", "rerank"),
        ("[m]\nembeddings = 1\npooling = rank\n", "rerank"),
        ("[m]\nembeddings = 1\nLLAMA_ARG_POOLING = rank\n", "rerank"),
        ("[m]\nembeddings = 1\npooling = mean\n", "embedding"),
        ("[m]\npooling = rank\n", "text"),
        ("[*]\nembeddings = 1\n[m]\n", "embedding"),
        ("[*]\nembeddings = 1\n[m]\nembedding = 0\n", "text"),
        ("[*]\npooling = rank\n[m]\nembeddings = 1\n", "rerank"),
        ("[other]\nembeddings = 1\n[m]\n", "text"),
    ];
    for (ini, usage) in cases {
        assert_eq!(model_use(ini, "m"), usage, "{ini:?}");
    }
}

// ── SW1: the nine switching figures (ARCHITECTURE.md, "The switching figures
// as settings") ───────────────────────────────────────────────────────────

/// Key, member, default, lowest, highest: the design's table.
const SW1: [(&str, &str, u32, u32, u32); 9] = [
    ("SwitchStay", "switchStay", 120, 0, 86400),
    ("SwitchIdle", "switchIdle", 0, 0, 3600),
    ("SwitchCooling", "switchCooling", 600, 30, 86400),
    ("SwitchStop", "switchStop", 340, 340, 510),
    ("SwitchStart", "switchStart", 670, 60, 670),
    ("SwitchWait", "switchWait", 900, 10, 3600),
    ("SwitchHeld", "switchHeld", 16, 1, 256),
    ("SwitchClose", "switchClose", 5, 5, 60),
    ("SwitchRetryAfter", "switchRetryAfter", 30, 1, 3600),
];

/// The `gateway` row the manager answers for this file, as JSON.
fn sw1_row(text: &str) -> serde_json::Value {
    let reply = crate::client::NodeSettingsReply {
        settings: vec![],
        gateway: crate::client::GatewayUnit {
            installed: true,
            enabled: true,
            state: "active".into(),
            open: "no".into(),
        },
        gateway_source: "manager".into(),
        gateway_row: Some(figures(text)),
    };
    crate::client::node_settings_json(&reply)["settings"]["gateway"].clone()
}

#[test]
fn sw1_the_file_takes_each_switch_key_within_its_range_only() {
    for (key, _, _, low, high) in SW1 {
        for good in [low, high] {
            let text = format!("[Gateway]\n{key} = {good}\n");
            assert!(parse(&text).is_ok(), "{key} = {good} is taken");
        }
        let below = i64::from(low) - 1;
        let above = i64::from(high) + 1;
        for bad in [below.to_string(), above.to_string(), "1.5".into()] {
            assert_eq!(
                parse(&format!("[Gateway]\n{key} = {bad}\n")),
                Err(refused("Gateway", key)),
                "{key} = {bad}"
            );
        }
    }
}

#[test]
fn sw1_the_read_gives_each_member_its_line_or_its_default() {
    let bare = sw1_row("[Gateway]\n");
    for (key, member, default, low, high) in SW1 {
        assert_eq!(
            bare[member],
            serde_json::json!({"value": null, "effective": default}),
            "{member} without a line"
        );
        // A bound no default is: the low one unless it is the default.
        let held = if low == default { high } else { low };
        let row = sw1_row(&format!("[Gateway]\n{key} = {held}\n"));
        assert_eq!(
            row[member],
            serde_json::json!({"value": held.to_string(), "effective": held}),
            "{member} with its line"
        );
        assert_eq!(row["reason"], serde_json::Value::Null, "{member}");
    }
}

#[test]
fn sw1_a_refused_line_reads_as_the_default_with_the_one_reason() {
    for (key, member, default, low, high) in SW1 {
        let bad = (high + 1).to_string();
        let row = sw1_row(&format!("[Gateway]\n{key} = {bad}\n"));
        assert_eq!(
            row[member],
            serde_json::json!({"value": bad, "effective": default}),
            "{member}"
        );
        assert_eq!(
            row["reason"],
            serde_json::json!({
                "key": "gateway-switch-invalid",
                "args": [member, low.to_string(), high.to_string(), bad],
            }),
            "{member}"
        );
    }
}

#[test]
fn sw1_the_revision_moves_with_each_switch_line() {
    let base = "[Gateway]\nPort = 23600\n";
    for (key, ..) in SW1 {
        assert_ne!(
            setting_revision(base),
            setting_revision(&format!("{base}{key} = 100\n")),
            "{key} is in the revision"
        );
    }
}

#[test]
fn sw1_the_one_refusal_has_a_text_and_the_setting_text_names_the_members() {
    let cli = include_str!("../strings/cli.toml");
    let checks = include_str!("checks.rs");
    let production = checks.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    let line = |key: &str| cli.lines().find(|l| l.starts_with(&format!("{key} = ")));
    assert!(
        line("gateway-switch-invalid")
            .is_some_and(|l| (0..4).all(|i| l.contains(&format!("{{{i}}}")))),
        "gateway-switch-invalid has a text with its four values"
    );
    assert!(
        production.matches("\"gateway-switch-invalid\"").count() >= 2,
        "gateway-switch-invalid is not in checks.rs's list and text arm"
    );
    let shape = line("gateway-setting-invalid").expect("the shape refusal");
    for (_, member, ..) in SW1 {
        assert!(
            shape.contains(member),
            "gateway-setting-invalid names {member}"
        );
    }
}
