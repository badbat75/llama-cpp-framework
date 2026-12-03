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
