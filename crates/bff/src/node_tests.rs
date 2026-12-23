//! Unit tests of `moved_url` (NS5c, `ARCHITECTURE.md` "NS5 as designed on what
//! NS4 built", decision 4): the link the web UI shows after its own address
//! moved. Pure: no manager, no router, no data root.

use super::{moved_url, settings_json};
use pai_core::client::{GatewayUnit, NodeSettingRow, NodeSettingsReply};
use std::net::SocketAddr;

fn addr(text: &str) -> SocketAddr {
    text.parse().expect("a socket address literal")
}

/// A specific LAN address gives that IP literal with the new port, whatever the
/// request's `Host` names.
#[test]
fn moved_url_gives_a_lan_address_literal_with_the_new_port_under_any_host() {
    for host in ["aorus.lan:23601", "localhost:23601", "[fe80::1]:23601"] {
        assert_eq!(
            moved_url(addr("192.168.1.5:23611"), host),
            "http://192.168.1.5:23611/",
            "host {host:?}"
        );
    }
}

/// The wildcard 0.0.0.0 gives the request's Host name with the new port: the
/// port of the `Host` is the old one and is dropped.
#[test]
fn moved_url_wildcard_v4_gives_the_host_name_with_the_new_port() {
    assert_eq!(
        moved_url(addr("0.0.0.0:23611"), "aorus.lan:23601"),
        "http://aorus.lan:23611/"
    );
    // A `Host` with no port names the same host.
    assert_eq!(
        moved_url(addr("0.0.0.0:23611"), "aorus.lan"),
        "http://aorus.lan:23611/"
    );
}

/// The wildcard [::] gives the request's Host, bracketed when it is an IPv6
/// literal, with the new port.
#[test]
fn moved_url_wildcard_v6_gives_the_bracketed_host_with_the_new_port() {
    assert_eq!(
        moved_url(addr("[::]:23611"), "[fe80::1]:23601"),
        "http://[fe80::1]:23611/"
    );
    // The same host with no port: the brackets stay.
    assert_eq!(
        moved_url(addr("[::]:23611"), "[fe80::1]"),
        "http://[fe80::1]:23611/"
    );
}

/// An IPv6 literal address is bracketed in the link.
#[test]
fn moved_url_brackets_an_ipv6_literal_address() {
    assert_eq!(
        moved_url(addr("[fe80::2]:23611"), "aorus.lan:23601"),
        "http://[fe80::2]:23611/"
    );
}

/// A loopback address gives the loopback literal: 127.0.0.1, or [::1] bracketed.
#[test]
fn moved_url_loopback_gives_the_loopback_literal() {
    assert_eq!(
        moved_url(addr("127.0.0.1:23611"), "aorus.lan:23601"),
        "http://127.0.0.1:23611/"
    );
    assert_eq!(
        moved_url(addr("[::1]:23611"), "aorus.lan:23601"),
        "http://[::1]:23611/"
    );
}

/// A specific loopback address other than 127.0.0.1 is written as itself: the
/// link must reach the address the web UI moved to.
#[test]
fn moved_url_specific_loopback_v4_gives_that_address_with_the_new_port() {
    assert_eq!(
        moved_url(addr("127.0.0.2:23601"), "aorus.lan:23601"),
        "http://127.0.0.2:23601/"
    );
}

/// The IPv6 loopback is written bracketed as itself with the new port.
#[test]
fn moved_url_loopback_v6_gives_the_bracketed_loopback_with_the_new_port() {
    assert_eq!(
        moved_url(addr("[::1]:23601"), "aorus.lan:23601"),
        "http://[::1]:23601/"
    );
}

/// A wildcard address with no `Host` header (an empty host string) gives
/// `localhost`, the address the bff is reached at on every machine.
#[test]
fn moved_url_wildcard_with_no_host_gives_localhost_with_the_new_port() {
    assert_eq!(
        moved_url(addr("0.0.0.0:23611"), ""),
        "http://localhost:23611/"
    );
    assert_eq!(moved_url(addr("[::]:23611"), ""), "http://localhost:23611/");
}

/// A wildcard address with an IPv4 literal `Host` gives that IP with the new
/// port: the `Host`'s old port is dropped.
#[test]
fn moved_url_wildcard_with_an_ipv4_host_gives_that_ip_with_the_new_port() {
    assert_eq!(
        moved_url(addr("0.0.0.0:23611"), "192.168.1.9:23601"),
        "http://192.168.1.9:23611/"
    );
}

/// A wildcard address with a bracketed IPv6 `Host` whose port differs from the
/// new one keeps the brackets and takes the new port.
#[test]
fn moved_url_wildcard_with_a_bracketed_ipv6_host_keeps_brackets_and_takes_the_new_port() {
    assert_eq!(
        moved_url(addr("[::]:23611"), "[2001:db8::7]:8080"),
        "http://[2001:db8::7]:23611/"
    );
}

/// The rows the read carries, every value unset: the document's shape is
/// all that these pins read.
fn four_rows() -> NodeSettingsReply {
    let names = [
        "web.listen",
        "gateway.listen",
        "node.engine-ports",
        "node.models-dir",
        "web.session-idle",
    ];
    NodeSettingsReply {
        settings: names
            .into_iter()
            .map(|name| NodeSettingRow {
                name: name.into(),
                value: Some("/srv/models".into()),
                effective: Some("/srv/models".into()),
                reason: None,
                bind: None,
                port: None,
                legacy: None,
                revision: None,
                urls: Vec::new(),
            })
            .collect(),
        gateway: GatewayUnit {
            open: "no".into(),
            installed: true,
            enabled: true,
            state: "active".into(),
        },
        gateway_source: "manager".into(),
        gateway_row: None,
    }
}

/// MW125.1 (brief 125): on Windows the models-dir row alone carries
/// `windows: true`; no row carries `readOnly`.
#[test]
fn ns6b2_settings_json_marks_only_the_models_dir_as_windows() {
    let doc = settings_json(&four_rows(), true);
    assert_eq!(doc["settings"]["node.models-dir"]["windows"], true, "{doc}");
    for name in [
        "web.listen",
        "gateway.listen",
        "node.engine-ports",
        "web.session-idle",
    ] {
        assert!(
            doc["settings"][name].get("windows").is_none(),
            "{name} carries windows: {doc}"
        );
    }
    assert!(
        doc["settings"]["node.models-dir"].get("readOnly").is_none(),
        "readOnly is gone: {doc}"
    );
}

/// MW125.1 (brief 125): off Windows no row carries `windows` or `readOnly`.
#[test]
fn ns6b2_settings_json_has_no_windows_member_off_windows() {
    let doc = settings_json(&four_rows(), false);
    for name in [
        "web.listen",
        "gateway.listen",
        "node.engine-ports",
        "node.models-dir",
        "web.session-idle",
    ] {
        for member in ["windows", "readOnly"] {
            assert!(
                doc["settings"][name].get(member).is_none(),
                "{name} carries {member} off Windows: {doc}"
            );
        }
    }
}
