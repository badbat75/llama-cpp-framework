//! ST2 (ARCHITECTURE.md "The session's idle limit as a setting"): the manager's
//! `web.session-idle`, `bff.ini` `[Bff] SessionIdle`. Every phase redirects the
//! data root and runs as an isolated test (registered in `tests/mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    Caller, Component, ComponentControl, Manager, ManagerError, ServiceError, UnitState,
};
use pai_core::client::{NodeSettingRow, Reason};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
const NAME: &str = "web.session-idle";
const FILE: &str =
    "# keep me\n[Bff]\nBind = localhost\nPort = 23611\n; note\nSessionIdle = 45\n\n[Hf]\nClientId = abc\n";

/// The component seam's fake: the restarts asked, nothing restarted for real.
#[derive(Clone, Default)]
struct FakeComponents {
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeComponents {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("asked").clone()
    }
    fn note(&self, what: &str, c: Component) {
        self.asked
            .lock()
            .expect("asked")
            .push(format!("{what} {c:?}"));
    }
}

impl ComponentControl for FakeComponents {
    fn restart(&self, c: Component) -> Result<(), ServiceError> {
        self.note("restart", c);
        Ok(())
    }
    fn try_restart(&self, c: Component) -> Result<(), ServiceError> {
        self.note("try_restart", c);
        Ok(())
    }
    fn state(&self, _c: Component) -> Result<Option<UnitState>, ServiceError> {
        Ok(Some(UnitState::Active))
    }
    fn enabled(&self, _c: Component) -> Result<bool, ServiceError> {
        Ok(true)
    }
    fn set_enabled(&self, _c: Component, _on: bool) -> Result<(), ServiceError> {
        Ok(())
    }
}

fn mgr(member: bool, components: FakeComponents) -> Mgr {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(member),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_components(components)
    .with_bind_probe(|_, _| true)
    .with_component_grace(Duration::ZERO)
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    dir
}

fn write_bff(text: &str) {
    std::fs::write(crate::paths::system_config_dir().join("bff.ini"), text).expect("seed bff.ini");
}

fn read_bff() -> String {
    std::fs::read_to_string(crate::paths::system_config_dir().join("bff.ini")).expect("bff.ini")
}

fn save(m: &Mgr, value: &str, expected: &str) -> Result<(), ManagerError> {
    m.set_node_setting(&Caller(DESKTOP.into()), NAME, value, expected)
}

fn row(m: &Mgr) -> NodeSettingRow {
    let reply = m
        .node_settings(&Caller(DESKTOP.into()))
        .expect("the node settings read");
    reply
        .settings
        .iter()
        .find(|r| r.name == NAME)
        .unwrap_or_else(|| panic!("ST2: no row {NAME}: {reply:?}"))
        .clone()
}

fn want(value: Option<&str>, effective: &str, reason: Option<Reason>) -> NodeSettingRow {
    NodeSettingRow {
        name: NAME.into(),
        value: value.map(str::to_string),
        effective: Some(effective.into()),
        reason,
        bind: None,
        port: None,
        legacy: None,
        revision: None,
        urls: Vec::new(),
    }
}

/// The row: no line, a good one, and two the range or the number refuses (the
/// line as written, 30 in use and the reason).
pub(crate) fn st2_the_row_answers_the_line_the_minutes_in_use_and_the_reason_phase() {
    let _dir = fresh_root();
    let m = mgr(true, FakeComponents::default());
    assert_eq!(row(&m), want(None, "30", None), "ST2: no bff.ini");
    write_bff("[Bff]\nSessionIdle = 90\n");
    assert_eq!(row(&m), want(Some("90"), "90", None), "ST2: a good line");
    for line in ["14", "never"] {
        write_bff(&format!("[Bff]\nSessionIdle = {line}\n"));
        let reason = Reason {
            key: "session-idle-invalid".into(),
            args: vec![line.into(), "15".into(), "1440".into()],
        };
        assert_eq!(
            row(&m),
            want(Some(line), "30", Some(reason)),
            "ST2: a refused line {line}"
        );
    }
}

/// A save writes the one line, every other byte kept, restarts nothing; the
/// empty value removes the line. Both ends of the range are accepted.
pub(crate) fn st2_a_save_changes_that_line_alone_and_restarts_nothing_phase() {
    let _dir = fresh_root();
    write_bff(FILE);
    let components = FakeComponents::default();
    let m = mgr(true, components.clone());
    save(&m, "15", "45").expect("ST2: 15 is accepted");
    assert_eq!(
        read_bff(),
        FILE.replace("SessionIdle = 45", "SessionIdle = 15")
    );
    save(&m, "1440", "15").expect("ST2: 1440 is accepted");
    assert_eq!(
        read_bff(),
        FILE.replace("SessionIdle = 45", "SessionIdle = 1440")
    );
    save(&m, "", "1440").expect("ST2: the empty value");
    assert_eq!(read_bff(), FILE.replace("SessionIdle = 45\n", ""));
    // Positive control of "restarts nothing": an address save restarts the web
    // service once, and only that one call is ever seen.
    let revision = m.setting_revision("web.listen").expect("the revision");
    m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        r#"{"bind":"localhost","port":23612}"#,
        &revision,
    )
    .expect("the address save");
    let deadline = Instant::now() + Duration::from_secs(5);
    while components.asked().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(components.asked(), vec!["restart Bff".to_string()]);
}

/// Out of range, no number, or a line break: `session-idle-invalid` with what
/// was given and the range, nothing written.
pub(crate) fn st2_a_value_out_of_range_or_no_number_writes_nothing_phase() {
    let _dir = fresh_root();
    write_bff(FILE);
    let m = mgr(true, FakeComponents::default());
    for given in [
        "14",
        "1441",
        "0",
        "-30",
        "30.5",
        "never",
        "99999999999",
        "60\n[Hf]",
    ] {
        match save(&m, given, "45") {
            Err(ManagerError::Invalid(r)) => {
                assert_eq!(r.key, "session-idle-invalid", "ST2: {given:?}");
                assert_eq!(r.values, vec![given, "15", "1440"], "ST2: {given:?}");
            }
            other => panic!("ST2: {given:?} is refused, got {other:?}"),
        }
        assert_eq!(read_bff(), FILE, "ST2: {given:?} writes nothing");
    }
}

/// An `expected` that is no longer the file's line is `Changed`, nothing written.
pub(crate) fn st2_a_stale_expected_is_changed_phase() {
    let _dir = fresh_root();
    write_bff(FILE);
    let m = mgr(true, FakeComponents::default());
    for expected in ["", "30"] {
        let answer = save(&m, "60", expected);
        assert!(
            matches!(answer, Err(ManagerError::Changed)),
            "ST2: expected {expected:?} is stale, got {answer:?}"
        );
        assert_eq!(read_bff(), FILE);
    }
}

/// Not a `pai` member: refused before the value is read, nothing written.
pub(crate) fn st2_a_non_member_is_refused_phase() {
    let _dir = fresh_root();
    write_bff(FILE);
    let answer = save(&mgr(false, FakeComponents::default()), "60", "45");
    assert!(
        matches!(answer, Err(ManagerError::NotAuthorized)),
        "ST2: got {answer:?}"
    );
    assert_eq!(read_bff(), FILE);
}

/// A `bff.ini` that cannot be read or written (a folder in its place) fails the
/// save with the I/O error.
pub(crate) fn st2_an_unreadable_bff_ini_fails_the_save_phase() {
    let _dir = fresh_root();
    std::fs::create_dir_all(crate::paths::system_config_dir().join("bff.ini"))
        .expect("a folder named bff.ini");
    let answer = save(&mgr(true, FakeComponents::default()), "60", "");
    assert!(
        matches!(answer, Err(ManagerError::Io(_))),
        "ST2: got {answer:?}"
    );
}

/// An address save made with the revision read before this save is not stale.
pub(crate) fn st2_an_address_save_after_it_is_not_stale_phase() {
    let _dir = fresh_root();
    write_bff(FILE);
    let m = mgr(true, FakeComponents::default());
    let revision = m.setting_revision("web.listen").expect("the revision");
    save(&m, "60", "45").expect("ST2: the idle limit's save");
    let answer = m.set_node_setting(
        &Caller(DESKTOP.into()),
        "web.listen",
        r#"{"bind":"localhost","port":23612}"#,
        &revision,
    );
    assert!(answer.is_ok(), "ST2: got {answer:?}");
    assert!(read_bff().contains("SessionIdle = 60"), "{}", read_bff());
}

/// Over an earlier `Listen`-form file the save adds its line and keeps the rest.
pub(crate) fn st2_a_save_over_a_listen_form_file_keeps_its_lines_phase() {
    let _dir = fresh_root();
    write_bff("[Bff]\nListen = 127.0.0.1:23601\nSource = manager\n");
    save(&mgr(true, FakeComponents::default()), "60", "").expect("ST2: the save");
    assert_eq!(
        read_bff(),
        "[Bff]\nListen = 127.0.0.1:23601\nSource = manager\nSessionIdle = 60\n"
    );
}

/// With no `bff.ini` the save creates it with the one line.
pub(crate) fn st2_a_save_with_no_bff_ini_creates_it_phase() {
    let _dir = fresh_root();
    save(&mgr(true, FakeComponents::default()), "60", "").expect("ST2: the save");
    assert_eq!(read_bff(), "[Bff]\nSessionIdle = 60\n");
}
