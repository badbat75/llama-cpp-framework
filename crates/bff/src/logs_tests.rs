//! LV4b: the download's file name, a function of the log, the host and the
//! stamp (no clock, no host lookup).

use super::download_filename;

const STAMP: &str = "20261211T091403Z";

#[test]
fn lv4b_a_hostile_host_keeps_only_safe_bytes() {
    // A quote, CR and LF are each a `-`: no header can be broken out of.
    assert_eq!(
        download_filename("manager", "a\"b\r\nc", STAMP),
        format!("manager-a-b--c-{STAMP}.log")
    );
}

#[test]
fn lv4b_an_empty_host_is_node() {
    assert_eq!(
        download_filename("web", "", STAMP),
        format!("web-node-{STAMP}.log")
    );
}

#[test]
fn lv4b_a_non_ascii_host_replaces_each_byte() {
    // `o` with a circumflex is two bytes of UTF-8: two dashes.
    assert_eq!(
        download_filename("gateway", "h\u{f4}st", STAMP),
        format!("gateway-h--st-{STAMP}.log")
    );
}

#[test]
fn lv4b_a_plain_host_is_kept_and_an_instance_is_named_by_its_id() {
    assert_eq!(
        download_filename("instance/a1b2c3d4", "node-1.lan_x", STAMP),
        format!("instance-a1b2c3d4-node-1.lan_x-{STAMP}.log")
    );
}

// ── S10d: the log of a Strata instance on Windows ────────────────────

#[test]
fn s10d_the_log_file_follows_the_instance_s_engine() {
    let name = |engine: &str| {
        super::instance_log_file(engine, "aaaaaaaa")
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
    };
    assert_eq!(name("strata").as_deref(), Some("strata@aaaaaaaa.log"));
    assert_eq!(
        name("llama.cpp").as_deref(),
        Some("llama-server@aaaaaaaa.log")
    );
}

/// `instance_files` is `cfg(windows)`: its wiring is pinned from the text (CRLF in the CI).
#[test]
fn s10d_the_windows_log_routes_read_the_engine_s_file() {
    let code = include_str!("logs.rs").replace("\r\n", "\n");
    let at = code
        .find("\nasync fn instance_files(")
        .expect("instance_files");
    let body = &code[at..];
    let body = &body[..body.find("\n}\n").expect("its end")];
    assert!(body.contains("instance_log_file("), "{body}");
}
