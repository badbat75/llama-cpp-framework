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
