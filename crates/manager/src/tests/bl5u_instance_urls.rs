//! BL5u of "Bind addresses as a choice, and a dynamic port" (ARCHITECTURE.md,
//! step 13f; brief `fe/briefs/66-bind-choice.md` section 0, P2): each row of
//! `instances()` carries `urls`, the urls its section's choice gives on the
//! row's port (`pai_core::bind::urls`, pinned in pai-core, not here). An
//! instance on an earlier literal `Hostname` gets the url of that literal; a
//! row with no address gets none.
//!
//! The rows are read through `Manager::instances`, the list every client reads
//! (the pipe and the bus encode it, the bff serves it). Each phase redirects the
//! data root and runs as an isolated test (registered in `tests/mod.rs`).

use crate::manager::service::fakes::{FakeAuthority, FakeResolver, FakeService};
use crate::manager::service::Manager;
use pai_core::bind::Raw;
use pai_core::client::InstanceInfo;
use std::net::IpAddr;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The instance whose section the phases write. Its section names the pool
/// profile below, and the port the row reads is the section's `Port`.
const LAB: &str = "1a2b3c4d";
const POOL: &str = "3c4d5e6f";
const SERVER: &str = "4d5e6f70";
/// The row's port, set by the section (the server profile carries another).
const PORT: u16 = 23630;

/// The machine: `lo` with IPv4 and IPv6, `eno1` with a private IPv4 and a
/// link-local IPv6, `enp20s0` down with no address.
fn machine() -> Vec<Raw> {
    vec![
        Raw {
            name: "lo".into(),
            up: true,
            loopback: true,
            addrs: vec![ip("127.0.0.1"), ip("::1")],
        },
        Raw {
            name: "eno1".into(),
            up: true,
            loopback: false,
            addrs: vec![ip("192.168.1.5"), ip("fe80::9")],
        },
        Raw {
            name: "enp20s0".into(),
            up: false,
            loopback: false,
            addrs: vec![],
        },
    ]
}

fn ip(text: &str) -> IpAddr {
    text.parse().expect("an IP address")
}

fn mgr() -> Mgr {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(false),
        FakeResolver::lan(),
    )
    .with_interfaces(machine)
}

/// A fresh data root: the returned guard keeps the temp dir alive for the phase.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn write_engine(name: &str, text: &str) {
    let dir = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&dir).expect("the engine config folder");
    std::fs::write(dir.join(name), text).expect("seed a file");
}

/// The pool profile over a server profile (no `Hostname`, so the section alone
/// sets an address), then `record` as `instances.ini`.
fn seed(record: &str) {
    write_engine(&format!("server@{SERVER}.ini"), "[Server]\nPort = 8595\n");
    write_engine(
        "instance-profiles.ini",
        &format!("[{POOL}]\nServerProfile = {SERVER}\n"),
    );
    write_engine("instances.ini", record);
}

/// The row of `LAB` in the manager's list.
fn lab_row(m: &Mgr) -> InstanceInfo {
    m.instances()
        .into_iter()
        .find(|row| row.id == LAB)
        .expect("the list carries the instance")
}

/// The section of `LAB` on `PORT`, with `extra` lines (its address keys).
fn section(extra: &str) -> String {
    format!("[{LAB}]\nInstanceProfile = {POOL}\nPort = {PORT}\n{extra}")
}

// ── P2: the row's urls ─────────────────────────────────────────────────

/// bl5u 1a: a row with no address (no `Bind`, no `Hostname`) carries an empty
/// `urls` list, not a missing one and not a guessed address.
pub(crate) fn bl5u_1a_a_row_with_no_address_has_no_urls_phase() {
    let _root = fresh_root();
    seed(&section(""));
    let row = lab_row(&mgr());
    assert_eq!(row.port, PORT, "bl5u 1a: the row's port, got {row:?}");
    assert!(
        row.urls.is_empty(),
        "bl5u 1a: no address, no urls, got {:?}",
        row.urls
    );
}

/// bl5u 1b: `Bind = all` gives the loopback url first, on the row's port.
pub(crate) fn bl5u_1b_bind_all_gives_the_loopback_url_first_phase() {
    let _root = fresh_root();
    seed(&section("Bind = all\n"));
    let row = lab_row(&mgr());
    assert_eq!(
        row.urls.first().map(String::as_str),
        Some("http://127.0.0.1:23630/"),
        "bl5u 1b: loopback url first, got {:?}",
        row.urls
    );
}

/// bl5u 1c: `Bind = localhost` gives the IPv4 loopback url first, on the row's
/// port, and no other address.
pub(crate) fn bl5u_1c_bind_localhost_gives_the_ipv4_loopback_first_phase() {
    let _root = fresh_root();
    seed(&section("Bind = localhost\n"));
    let row = lab_row(&mgr());
    assert_eq!(
        row.urls,
        vec!["http://127.0.0.1:23630/".to_string()],
        "bl5u 1c: localhost urls, got {:?}",
        row.urls
    );
}

/// bl5u 1d: an interface choice gives that interface's IPv4 url on the row's
/// port; its link-local IPv6 address gives none.
pub(crate) fn bl5u_1d_an_interface_choice_gives_its_ipv4_url_phase() {
    let _root = fresh_root();
    seed(&section("Bind = eno1\n"));
    let row = lab_row(&mgr());
    assert_eq!(
        row.urls,
        vec!["http://192.168.1.5:23630/".to_string()],
        "bl5u 1d: interface urls, got {:?}",
        row.urls
    );
}

/// bl5u 1e: an earlier literal `Hostname` (no `Bind`) gives the url of that
/// literal, an IPv6 one in brackets, on the row's port.
pub(crate) fn bl5u_1e_an_earlier_hostname_literal_gives_its_url_phase() {
    let _root = fresh_root();
    seed(&section("Hostname = ::1\n"));
    let row = lab_row(&mgr());
    assert_eq!(
        row.urls,
        vec!["http://[::1]:23630/".to_string()],
        "bl5u 1e: the literal's url, got {:?}",
        row.urls
    );
}

/// The pool names `SERVER` but its file is never written, and `record` is the
/// instance record: the row's server profile is missing, so `instance_cfg`
/// answers `None` and the row's port is 0 (BL5u review leftover).
fn seed_missing_server(record: &str) {
    write_engine(
        "instance-profiles.ini",
        &format!("[{POOL}]\nServerProfile = {SERVER}\n"),
    );
    write_engine("instances.ini", record);
}

/// bl5u 1f: a row whose port is 0, its server profile missing, answers no url:
/// its `Bind = all` must not build a `http://127.0.0.1:0/` on the port 0.
pub(crate) fn bl5u_1f_a_port_zero_row_answers_no_url_phase() {
    let _root = fresh_root();
    seed_missing_server(&format!("[{LAB}]\nInstanceProfile = {POOL}\nBind = all\n"));
    let row = lab_row(&mgr());
    assert_eq!(row.port, 0, "bl5u 1f: the row's port, got {row:?}");
    assert!(
        row.urls.is_empty(),
        "bl5u 1f: port 0 answers no url, got {:?}",
        row.urls
    );
}

/// bl5u 1g: the port-0 row reached through a wildcard `Hostname` (the record's
/// spelling of `::`) answers no url too, not a `http://127.0.0.1:0/`.
pub(crate) fn bl5u_1g_a_port_zero_wildcard_hostname_row_answers_no_url_phase() {
    let _root = fresh_root();
    seed_missing_server(&format!(
        "[{LAB}]\nInstanceProfile = {POOL}\nHostname = [::]\n"
    ));
    let row = lab_row(&mgr());
    assert_eq!(row.port, 0, "bl5u 1g: the row's port, got {row:?}");
    assert!(
        row.urls.is_empty(),
        "bl5u 1g: port 0 answers no url, got {:?}",
        row.urls
    );
}

/// bl5u 1h (BL5u review leftover, normal port): a wildcard `Hostname` (the
/// record's spelling of `::`) reads as the choice `all`: the loopback url on
/// the row's port, the one url `all` gives.
pub(crate) fn bl5u_1h_a_wildcard_hostname_gives_the_loopback_url_phase() {
    let _root = fresh_root();
    seed(&section("Hostname = [::]\n"));
    let row = lab_row(&mgr());
    assert_eq!(row.port, PORT, "bl5u 1h: the row's port, got {row:?}");
    assert_eq!(
        row.urls,
        vec!["http://127.0.0.1:23630/".to_string()],
        "bl5u 1h: the wildcard reads as all, got {:?}",
        row.urls
    );
}

/// bl5u 1i (BL5u review leftover, normal port): an IPv4 `Hostname` literal
/// gives its own url, on the row's port.
pub(crate) fn bl5u_1i_an_ipv4_hostname_gives_its_url_phase() {
    let _root = fresh_root();
    seed(&section("Hostname = 192.168.1.5\n"));
    let row = lab_row(&mgr());
    assert_eq!(row.port, PORT, "bl5u 1i: the row's port, got {row:?}");
    assert_eq!(
        row.urls,
        vec!["http://192.168.1.5:23630/".to_string()],
        "bl5u 1i: the literal's url, got {:?}",
        row.urls
    );
}

/// bl5u 1j (BL5u review leftover, normal port): a `Hostname` that is a name,
/// not a literal, gives no url: there is no single address to convert.
pub(crate) fn bl5u_1j_a_hostname_that_is_a_name_gives_no_url_phase() {
    let _root = fresh_root();
    seed(&section("Hostname = fileserver\n"));
    let row = lab_row(&mgr());
    assert_eq!(row.port, PORT, "bl5u 1j: the row's port, got {row:?}");
    assert!(
        row.urls.is_empty(),
        "bl5u 1j: a name gives no url, got {:?}",
        row.urls
    );
}

/// bl5u 1k (BL5u review leftover, normal port): `Bind` wins over `Hostname`:
/// the row's urls are the choice's, the literal `Hostname` beside it gives no
/// url of its own.
pub(crate) fn bl5u_1k_bind_wins_over_hostname_phase() {
    let _root = fresh_root();
    seed(&section("Bind = localhost\nHostname = 192.168.1.5\n"));
    let row = lab_row(&mgr());
    assert_eq!(row.port, PORT, "bl5u 1k: the row's port, got {row:?}");
    assert_eq!(
        row.urls,
        vec!["http://127.0.0.1:23630/".to_string()],
        "bl5u 1k: the choice's urls, not the literal's, got {:?}",
        row.urls
    );
}
