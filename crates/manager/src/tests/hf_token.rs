//! M5b of "(9) M5" (ARCHITECTURE.md): the Hugging Face token's two files and the
//! four verbs that write and read them. `hf.ini` (0600, the whole record) and
//! `hf-token` (0640, group `private-ai`, the access token the instances read)
//! sit in the system config folder. `SetHfTokenAs` and `ClearHfTokenAs` answer
//! the bff's account for a current member of `pai`; `HfCredentials` and
//! `RefreshHfToken` answer the bff's account alone.
//!
//! The phases redirect the data root, so each runs through `isolated` (the
//! `#[test]`s of `mod.rs`). The Windows DACL is a text pin read from the
//! production sources, which runs on every OS.

use crate::manager::service::fakes::{
    FakeActionLog, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Principal, Requester};
use pai_core::hf::Token;
use pai_core::hf_account::{parse_record, Record};
use std::path::{Path, PathBuf};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account in these phases (a bus name here; the service SID on Windows).
const BFF: &str = ":1.9";

fn bff() -> Caller {
    Caller(BFF.into())
}

/// A desktop caller: never the bff's account.
fn desktop() -> Caller {
    Caller(":1.42".into())
}

/// The bff vouching for `user`.
fn for_user(user: &str) -> Requester {
    Requester {
        caller: bff(),
        principal: Some(Principal(user.into())),
    }
}

fn record(access: &str, refresh: &str, account: &str, client_id: &str) -> Record {
    Record {
        access: Token(access.into()),
        refresh: Token(refresh.into()),
        issued_at: 1_700_000_000,
        expires_at: 1_700_028_800,
        scopes: vec!["gated-repos".into()],
        account: account.into(),
        client_id: client_id.into(),
    }
}

/// A record every rule holds to.
fn good() -> Record {
    record(
        "hf_oauth_A1b2C3",
        "hf_oauth_R9x8Y7",
        "alice-hf",
        "0123abcd-ef01",
    )
}

/// The `hf.ini` text of a record as the bff sends it, the rules not applied:
/// a malformed record is what some phases send.
fn raw(r: &Record) -> String {
    format!(
        "[Hf]\nAccessToken = {}\nRefreshToken = {}\nIssuedAt = {}\nExpiresAt = {}\nScopes = {}\nAccount = {}\nClientId = {}\n",
        r.access.0,
        r.refresh.0,
        r.issued_at,
        r.expires_at,
        r.scopes.join(" "),
        r.account,
        r.client_id,
    )
}

/// The SHA-256 hex of a refresh token, the way the bff names the one it replaces.
fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A phase's data root: its guard (keep it alive) and the system config folder.
fn root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::system_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    (dir, sys)
}

fn manager(group: FakeGroup, log: FakeActionLog, passwords: FakePasswords) -> Mgr {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&bff()),
        FakeResolver::lan(),
    )
    .with_group(group)
    .with_passwords(passwords)
    .with_log(log)
}

/// The names in the folder, sorted.
fn names(sys: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(sys)
        .expect("read the folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The bytes of both files, `None` where one is absent.
fn both(sys: &Path) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    (
        std::fs::read(sys.join("hf.ini")).ok(),
        std::fs::read(sys.join("hf-token")).ok(),
    )
}

/// The `[Hf]` section of a file, its keys by name.
fn section_of(path: &Path) -> std::collections::BTreeMap<String, String> {
    let text = std::fs::read_to_string(path).expect("the file");
    pai_core::ini::parse_sections(&text)
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case("Hf"))
        .expect("an [Hf] section")
        .keys
}

// ── Failures first: the gate, the rules, the write ─────────────────

/// Only the bff's account may write or read the record: any other caller, a
/// principal-less one included, is NotAuthorized, and nothing is written, set
/// or read.
pub(crate) fn m5b_a_caller_other_than_the_bff_is_refused_and_writes_nothing() {
    let (_dir, sys) = root();
    let group = FakeGroup::new();
    let calls = group.calls.clone();
    let m = manager(group, FakeActionLog::new(), FakePasswords::new());
    let vouching = Requester {
        caller: desktop(),
        principal: Some(Principal("alice".into())),
    };
    let own = Requester {
        caller: desktop(),
        principal: None,
    };
    for who in [&vouching, &own] {
        assert_eq!(
            m.set_hf_token(who, &raw(&good())),
            Err(ManagerError::NotAuthorized),
            "set by {who:?}"
        );
        assert_eq!(
            m.clear_hf_token(who),
            Err(ManagerError::NotAuthorized),
            "clear by {who:?}"
        );
    }
    assert_eq!(
        m.hf_credentials(&desktop()),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(
        m.refresh_hf_token(&desktop(), &sha256_hex("hf_oauth_R9x8Y7"), &raw(&good())),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(both(&sys), (None, None));
    assert!(names(&sys).is_empty(), "{:?}", names(&sys));
    assert!(calls.lock().unwrap().is_empty(), "a group was set");
}

/// A principal outside `pai` is refused by the verbs that name one, and the
/// pair already there is left as it was.
pub(crate) fn m5b_a_principal_outside_pai_is_refused_and_the_pair_is_kept() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("alice may set");
    let before = both(&sys);
    assert!(before.0.is_some() && before.1.is_some());
    let intruder = record("hf_oauth_EVIL", "hf_oauth_EVIL2", "bob-hf", "ffff0000");
    assert_eq!(
        m.set_hf_token(&for_user("bob"), &raw(&intruder)),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(
        m.clear_hf_token(&for_user("bob")),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(both(&sys), before);
}

/// A principal name that is not well formed is refused before the `pai`
/// membership is asked (the membership check is the second step).
pub(crate) fn m5b_a_malformed_principal_is_refused_before_pai_is_asked() {
    let (_dir, sys) = root();
    let passwords = FakePasswords::new();
    let admins = passwords.asked_admin.clone();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), passwords);
    let long = "x".repeat(257);
    for name in ["", "alice\u{7}", long.as_str()] {
        assert_eq!(
            m.set_hf_token(&for_user(name), &raw(&good())),
            Err(ManagerError::NotAuthorized),
            "set for {name:?}"
        );
        assert_eq!(
            m.clear_hf_token(&for_user(name)),
            Err(ManagerError::NotAuthorized),
            "clear for {name:?}"
        );
    }
    assert!(admins.lock().unwrap().is_empty(), "membership was asked");
    assert!(names(&sys).is_empty());
}

/// A record a rule refuses is refused whole with the keyed `hf-token-invalid`
/// and no values (a value could carry the token); nothing is written, and its
/// Debug holds no token.
pub(crate) fn m5b_a_malformed_record_is_refused_with_nothing_written() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    let mut cases: Vec<(&str, Record)> = Vec::new();
    for access in [
        "hf_\"A",
        "hf_\\A",
        "hf_;A",
        "hf_#A",
        "hf A",
        "hf_A\nRefreshToken = x",
    ] {
        cases.push((
            "access",
            record(access, "hf_oauth_R9x8Y7", "alice-hf", "0123abcd-ef01"),
        ));
    }
    let long = "h".repeat(8193);
    cases.push((
        "access over 8192 bytes",
        record(&long, "hf_oauth_R9x8Y7", "alice-hf", "0123abcd-ef01"),
    ));
    cases.push((
        "refresh",
        record("hf_oauth_A1b2C3", "hf_\"R", "alice-hf", "0123abcd-ef01"),
    ));
    let mut bad_times = good();
    bad_times.issued_at = bad_times.expires_at;
    cases.push(("issued not before expires", bad_times));
    let mut wide_scope = good();
    wide_scope.scopes = vec!["repo".into()];
    cases.push(("a scope outside the three", wide_scope));
    cases.push((
        "client id with a space",
        record("hf_oauth_A1b2C3", "hf_oauth_R9x8Y7", "alice-hf", "bad id"),
    ));
    cases.push((
        "empty client id",
        record("hf_oauth_A1b2C3", "hf_oauth_R9x8Y7", "alice-hf", ""),
    ));
    let long_account = "a".repeat(97);
    cases.push((
        "account over 96 bytes",
        record(
            "hf_oauth_A1b2C3",
            "hf_oauth_R9x8Y7",
            &long_account,
            "0123abcd-ef01",
        ),
    ));
    cases.push((
        "account with a slash",
        record("hf_oauth_A1b2C3", "hf_oauth_R9x8Y7", "a/b", "0123abcd-ef01"),
    ));
    for (what, rec) in &cases {
        let err = m.set_hf_token(&for_user("alice"), &raw(rec));
        match &err {
            Err(ManagerError::Invalid(refusal)) => {
                assert_eq!(refusal.key, "hf-token-invalid", "{what}");
                assert!(refusal.values.is_empty(), "{what}: {:?}", refusal.values);
            }
            other => panic!("{what}: {other:?}"),
        }
        let debug = format!("{err:?}");
        assert!(!debug.contains("hf_oauth_A1b2C3"), "{what}: {debug}");
    }
    assert_eq!(both(&sys), (None, None));
    assert!(names(&sys).is_empty(), "{:?}", names(&sys));
}

/// A write the service refuses (no `private-ai` group on this system) is an
/// Io error with no file left behind.
pub(crate) fn m5b_a_failed_group_write_leaves_no_file_behind() {
    let (_dir, sys) = root();
    let m = manager(
        FakeGroup::failing(std::io::ErrorKind::NotFound),
        FakeActionLog::new(),
        FakePasswords::new(),
    );
    let err = m.set_hf_token(&for_user("alice"), &raw(&good()));
    assert!(matches!(err, Err(ManagerError::Io(_))), "{err:?}");
    assert!(names(&sys).is_empty(), "{:?}", names(&sys));
}

/// A first file that cannot be replaced (a folder sits where `hf-token`
/// goes) fails the set with `hf.ini` never written and no temp file left: the
/// pair is never half there.
pub(crate) fn m5b_a_blocked_first_file_leaves_neither_file() {
    let (_dir, sys) = root();
    std::fs::create_dir(sys.join("hf-token")).expect("a folder in the way");
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    let err = m.set_hf_token(&for_user("alice"), &raw(&good()));
    assert!(matches!(err, Err(ManagerError::Io(_))), "{err:?}");
    assert_eq!(names(&sys), vec!["hf-token".to_string()]);
    assert!(!sys.join("hf.ini").exists());
}

/// A second write that cannot land (a folder sits where `hf.ini` goes) fails
/// the set: no temp file is left beside the two names, and the error holds
/// no token.
pub(crate) fn m5b_a_failed_second_write_leaves_no_temp_and_no_token() {
    let (_dir, sys) = root();
    std::fs::create_dir(sys.join("hf.ini")).expect("a folder in the way");
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    let stored = good();
    let err = m.set_hf_token(&for_user("alice"), &raw(&stored));
    assert!(matches!(err, Err(ManagerError::Io(_))), "{err:?}");
    assert_eq!(
        names(&sys),
        vec!["hf-token".to_string(), "hf.ini".to_string()],
        "a temp file was left"
    );
    let debug = format!("{err:?}");
    assert!(!debug.contains(&stored.access.0), "{debug}");
    assert!(!debug.contains(&stored.refresh.0), "{debug}");
}

// ── The success paths ──────────────────────────────────────────────

/// `SetHfTokenAs` writes both files and nothing else: `hf.ini` holds the whole
/// record, `hf-token` only the access token and its expiry, `hf-token` is
/// 0640 in group `private-ai` (set while it is no wider than 0640), `hf.ini`
/// 0600 with no group set.
pub(crate) fn m5b_set_writes_both_files_with_their_modes_and_the_group() {
    let (_dir, sys) = root();
    let group = FakeGroup::new();
    let calls = group.calls.clone();
    let m = manager(group, FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("alice may set");
    assert_eq!(
        names(&sys),
        vec!["hf-token".to_string(), "hf.ini".to_string()]
    );
    assert_eq!(
        parse_record(&std::fs::read_to_string(sys.join("hf.ini")).expect("hf.ini"))
            .expect("a record"),
        good()
    );
    let token = section_of(&sys.join("hf-token"));
    assert_eq!(
        token.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["AccessToken", "ExpiresAt"]
    );
    assert_eq!(token["AccessToken"], good().access.0);
    let group_calls = calls.lock().unwrap();
    let private: Vec<_> = group_calls
        .iter()
        .filter(|c| c.group == "private-ai")
        .collect();
    assert_eq!(private.len(), 1, "{group_calls:?}");
    assert!(
        private[0]
            .path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("hf-token")),
        "{:?}",
        private[0].path
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(private[0].mode & !0o640, 0, "wider than 0640 when grouped");
        let mode = |p: PathBuf| std::fs::metadata(p).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode(sys.join("hf-token")), 0o640);
        assert_eq!(mode(sys.join("hf.ini")), 0o600);
    }
}

/// A set replaces whatever is there, both files.
pub(crate) fn m5b_set_replaces_what_is_there() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("first set");
    let next = record("hf_oauth_N3w", "hf_oauth_N3wR", "alice-hf", "0123abcd-ef01");
    m.set_hf_token(&for_user("alice"), &raw(&next))
        .expect("second set");
    assert_eq!(
        parse_record(&std::fs::read_to_string(sys.join("hf.ini")).expect("hf.ini"))
            .expect("a record"),
        next
    );
    assert_eq!(
        section_of(&sys.join("hf-token"))["AccessToken"],
        next.access.0
    );
}

/// `ClearHfTokenAs` removes both files; a clear with nothing there is ok too.
pub(crate) fn m5b_clear_removes_both_files_and_is_idempotent() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("set");
    assert_eq!(m.clear_hf_token(&for_user("alice")), Ok(()));
    assert!(names(&sys).is_empty(), "{:?}", names(&sys));
    assert_eq!(m.clear_hf_token(&for_user("alice")), Ok(()), "absent is ok");
}

/// M5j: a crash between a temp file's write and its rename leaves `hf-token.tmp`
/// or `hf.ini.tmp` beside the two names (the writer's names). `ClearHfTokenAs`
/// removes them too, with the two names absent, and answers ok.
pub(crate) fn m5j_clear_removes_the_temp_files_a_crash_left() {
    let (_dir, sys) = root();
    std::fs::write(
        sys.join("hf-token.tmp"),
        "[Hf]\nAccessToken = hf_oauth_LEFT\n",
    )
    .expect("a leftover hf-token.tmp");
    std::fs::write(sys.join("hf.ini.tmp"), raw(&good())).expect("a leftover hf.ini.tmp");
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    assert_eq!(m.clear_hf_token(&for_user("alice")), Ok(()));
    assert!(names(&sys).is_empty(), "{:?}", names(&sys));
}

/// M5j: the temp files go before `hf.ini`. A `hf.ini.tmp` that cannot go (a
/// folder with a file in it sits there) fails the clear with `Io` and keeps
/// `hf.ini`, so the record is not half cleared.
pub(crate) fn m5j_clear_keeps_hf_ini_when_its_temp_cannot_go() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("set");
    std::fs::create_dir(sys.join("hf.ini.tmp")).expect("a folder in the way");
    std::fs::write(sys.join("hf.ini.tmp").join("held"), "x").expect("held");
    let err = m.clear_hf_token(&for_user("alice"));
    assert!(matches!(err, Err(ManagerError::Io(_))), "{err:?}");
    assert!(sys.join("hf.ini").exists(), "{:?}", names(&sys));
}

/// `HfCredentials` answers the record to the bff's account alone.
pub(crate) fn m5b_hf_credentials_answers_the_bff_only_with_the_record() {
    let (_dir, _sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("set");
    assert_eq!(
        m.hf_credentials(&desktop()),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(m.hf_credentials(&bff()), Ok(Some(good())));
}

/// With no record, `HfCredentials` is none and creates nothing.
pub(crate) fn m5b_hf_credentials_is_none_when_there_is_no_record() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    assert_eq!(m.hf_credentials(&bff()), Ok(None));
    assert!(names(&sys).is_empty(), "{:?}", names(&sys));
}

/// A refresh with no record is `Changed`, and creates none.
pub(crate) fn m5b_refresh_with_no_record_is_changed_and_creates_none() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    assert_eq!(
        m.refresh_hf_token(&bff(), &sha256_hex("hf_oauth_R9x8Y7"), &raw(&good())),
        Err(ManagerError::Changed)
    );
    assert!(names(&sys).is_empty(), "{:?}", names(&sys));
}

/// A refresh whose hash is not the stored refresh token's is `Changed`, and
/// writes nothing: a disconnect or a newer refresh wins.
pub(crate) fn m5b_refresh_with_a_stale_hash_is_changed_and_writes_nothing() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("set");
    let before = both(&sys);
    let next = record("hf_oauth_N3w", "hf_oauth_N3wR", "x", "ffff0000");
    assert_eq!(
        m.refresh_hf_token(&bff(), &sha256_hex("not the refresh"), &raw(&next)),
        Err(ManagerError::Changed)
    );
    assert_eq!(both(&sys), before);
}

/// A refresh on the current hash replaces the tokens and the times, and keeps
/// the stored `Account` and `ClientId` (a refresh never changes whose record
/// it is).
pub(crate) fn m5b_refresh_with_the_current_hash_replaces_the_tokens_and_keeps_account_and_client() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    let stored = good();
    m.set_hf_token(&for_user("alice"), &raw(&stored))
        .expect("set");
    let mut next = record("hf_oauth_N3w", "hf_oauth_N3wR", "someone-else", "ffff0000");
    next.issued_at = 1_700_100_000;
    next.expires_at = 1_700_128_800;
    assert_eq!(
        m.refresh_hf_token(&bff(), &sha256_hex(&stored.refresh.0), &raw(&next)),
        Ok(())
    );
    let got = parse_record(&std::fs::read_to_string(sys.join("hf.ini")).expect("hf.ini"))
        .expect("a record");
    assert_eq!(got.access, next.access);
    assert_eq!(got.refresh, next.refresh);
    assert_eq!(got.issued_at, next.issued_at);
    assert_eq!(got.expires_at, next.expires_at);
    assert_eq!(got.account, stored.account, "the account is kept");
    assert_eq!(got.client_id, stored.client_id, "the client id is kept");
    assert_eq!(
        section_of(&sys.join("hf-token"))["AccessToken"],
        next.access.0
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(sys.join("hf.ini"))
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "the refresh keeps hf.ini's mode");
    }
}

/// A refresh whose new record fails a rule is refused, and the pair stays.
pub(crate) fn m5b_refresh_refuses_a_malformed_record_and_writes_nothing() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    let stored = good();
    m.set_hf_token(&for_user("alice"), &raw(&stored))
        .expect("set");
    let before = both(&sys);
    let bad = record("hf_\"oops", "hf_oauth_N3wR", "alice-hf", "0123abcd-ef01");
    match m.refresh_hf_token(&bff(), &sha256_hex(&stored.refresh.0), &raw(&bad)) {
        Err(ManagerError::Invalid(refusal)) => {
            assert_eq!(refusal.key, "hf-token-invalid");
            assert!(refusal.values.is_empty(), "{:?}", refusal.values);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(both(&sys), before);
}

/// The action log names the verb and `hf.ini`, one line per call, done or
/// refused, and never a token.
pub(crate) fn m5b_the_log_names_the_verb_and_the_file_never_a_value() {
    let (_dir, _sys) = root();
    let log = FakeActionLog::new();
    let lines = log.lines.clone();
    let m = manager(FakeGroup::new(), log, FakePasswords::new());
    let stored = good();
    m.set_hf_token(&for_user("alice"), &raw(&stored))
        .expect("set");
    m.clear_hf_token(&for_user("alice")).expect("clear");
    assert_eq!(
        m.set_hf_token(&for_user("bob"), &raw(&stored)),
        Err(ManagerError::NotAuthorized)
    );
    let lines = lines.lock().unwrap().clone();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].contains("action=\"SetHfTokenAs\""), "{}", lines[0]);
    assert!(lines[0].contains("target=\"hf.ini\""), "{}", lines[0]);
    assert!(lines[0].contains("outcome=ok"), "{}", lines[0]);
    assert!(
        lines[1].contains("action=\"ClearHfTokenAs\""),
        "{}",
        lines[1]
    );
    assert!(lines[2].contains("outcome=refused"), "{}", lines[2]);
    for line in &lines {
        assert!(!line.contains(&stored.access.0), "{line}");
        assert!(!line.contains(&stored.refresh.0), "{line}");
    }
}

// ── The action log of the record's verbs ──────────────────────────

/// A malformed record from the bff writes one refused-as-invalid action line per
/// call, through Set and Refresh, and no value appears in either line.
pub(crate) fn m5b_a_malformed_record_from_the_bff_writes_one_action_line_each() {
    let (_dir, sys) = root();
    let log = FakeActionLog::new();
    let lines = log.lines.clone();
    let m = manager(FakeGroup::new(), log, FakePasswords::new());
    let bad = raw(&record(
        "hf_\"A1b2C3",
        "hf_oauth_R9x8Y7",
        "alice-hf",
        "0123abcd-ef01",
    ));
    assert!(m.set_hf_token(&for_user("alice"), &bad).is_err());
    assert!(m.refresh_hf_token(&bff(), &sha256_hex("x"), &bad).is_err());
    let lines = lines.lock().unwrap().clone();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("action=\"SetHfTokenAs\""), "{}", lines[0]);
    assert!(lines[0].contains("outcome=\"Invalid\""), "{}", lines[0]);
    assert!(
        lines[1].contains("action=\"RefreshHfToken\""),
        "{}",
        lines[1]
    );
    assert!(lines[1].contains("outcome=\"Invalid\""), "{}", lines[1]);
    for line in &lines {
        assert!(!line.contains("hf_oauth_R9x8Y7"), "{line}");
    }
    assert!(names(&sys).is_empty(), "{:?}", names(&sys));
}

/// The refresh's outcomes and the credentials' refusal, one line each: a
/// refresh that ran, one that is Changed, one refused; a refused read of the
/// record writes its line, a successful read writes none.
pub(crate) fn m5b_refresh_and_credentials_write_their_action_lines() {
    let (_dir, _sys) = root();
    let log = FakeActionLog::new();
    let lines = log.lines.clone();
    let m = manager(FakeGroup::new(), log, FakePasswords::new());
    let stored = good();
    let next = record("hf_oauth_N3w", "hf_oauth_N3wR", "someone-else", "ffff0000");
    m.set_hf_token(&for_user("alice"), &raw(&stored))
        .expect("set");
    assert_eq!(m.hf_credentials(&bff()), Ok(Some(stored.clone())));
    assert_eq!(
        m.refresh_hf_token(&bff(), &sha256_hex(&stored.refresh.0), &raw(&next)),
        Ok(())
    );
    assert_eq!(
        m.refresh_hf_token(&bff(), &sha256_hex("stale"), &raw(&next)),
        Err(ManagerError::Changed)
    );
    assert_eq!(
        m.refresh_hf_token(&desktop(), &sha256_hex(&next.refresh.0), &raw(&next)),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(
        m.hf_credentials(&desktop()),
        Err(ManagerError::NotAuthorized)
    );
    let lines = lines.lock().unwrap().clone();
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(
        lines[0].starts_with("action=\"SetHfTokenAs\""),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].contains("action=\"RefreshHfToken\"") && lines[1].contains("outcome=ok"),
        "{}",
        lines[1]
    );
    assert!(
        lines[2].contains("action=\"RefreshHfToken\"") && lines[2].contains("outcome=\"Changed\""),
        "{}",
        lines[2]
    );
    assert!(
        lines[3].contains("action=\"RefreshHfToken\"") && lines[3].contains("outcome=refused"),
        "{}",
        lines[3]
    );
    assert!(
        lines[4].contains("action=\"HfCredentials\"") && lines[4].contains("outcome=refused"),
        "{}",
        lines[4]
    );
    for line in &lines {
        assert!(!line.contains(&stored.refresh.0), "{line}");
        assert!(!line.contains(&next.access.0), "{line}");
    }
}

// ── The files a leftover or a symlink sits on, and clear's order ───

/// A leftover `hf-token.tmp` of mode 0666 is replaced: the set's files keep
/// their own modes (0640 and 0600), never the leftover's.
#[cfg(unix)]
pub(crate) fn m5b_a_leftover_temp_of_a_wider_mode_is_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, sys) = root();
    let leftover = sys.join("hf-token.tmp");
    std::fs::write(&leftover, "AccessToken = leftover\n").expect("leftover");
    std::fs::set_permissions(&leftover, std::fs::Permissions::from_mode(0o666)).expect("mode");
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("set");
    let mode = |p: PathBuf| std::fs::metadata(p).expect("meta").permissions().mode() & 0o777;
    assert_eq!(mode(sys.join("hf-token")), 0o640);
    assert_eq!(mode(sys.join("hf.ini")), 0o600);
    assert_eq!(
        parse_record(&std::fs::read_to_string(sys.join("hf.ini")).expect("hf.ini"))
            .expect("a record"),
        good()
    );
}

/// A symlink where the temp of `hf.ini` goes: the set writes its own file, and
/// the symlink's target is left as it was.
#[cfg(unix)]
pub(crate) fn m5b_a_symlinked_temp_leaves_its_target_untouched() {
    let (dir, sys) = root();
    let victim = dir.path().join("victim.txt");
    std::fs::write(&victim, "keep me").expect("victim");
    std::os::unix::fs::symlink(&victim, sys.join("hf.ini.tmp")).expect("symlink");
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("set");
    assert_eq!(std::fs::read_to_string(&victim).expect("victim"), "keep me");
    assert_eq!(
        parse_record(&std::fs::read_to_string(sys.join("hf.ini")).expect("hf.ini"))
            .expect("a record"),
        good()
    );
}

/// Clear removes `hf-token` first: when that cannot go (a folder holds its
/// name), the clear fails and `hf.ini` is kept.
pub(crate) fn m5b_clear_keeps_hf_ini_when_hf_token_cannot_go() {
    let (_dir, sys) = root();
    let m = manager(FakeGroup::new(), FakeActionLog::new(), FakePasswords::new());
    m.set_hf_token(&for_user("alice"), &raw(&good()))
        .expect("set");
    let before = std::fs::read(sys.join("hf.ini")).expect("hf.ini");
    std::fs::remove_file(sys.join("hf-token")).expect("remove");
    std::fs::create_dir(sys.join("hf-token")).expect("a folder in the way");
    std::fs::write(sys.join("hf-token").join("held"), "x").expect("held");
    let err = m.clear_hf_token(&for_user("alice"));
    assert!(matches!(err, Err(ManagerError::Io(_))), "{err:?}");
    assert_eq!(
        std::fs::read(sys.join("hf.ini")).expect("hf.ini kept"),
        before
    );
}

// ── Windows: the protected DACL of hf.ini, as text ─────────────────

/// `hf.ini` is created with the protected DACL `D:P(A;;FA;;;SY)(A;;FA;;;BA)`,
/// so the inherited ALL SERVICES read of `config\` does not reach it. A text
/// pin: the literal sits once in the production sources (cut before their
/// test modules). Runs on every OS.
#[test]
fn m5b_hf_ini_is_created_under_the_protected_dacl() {
    let production: String = [
        include_str!("../manager/service.rs"),
        include_str!("../manager/windows.rs"),
    ]
    .iter()
    .map(|src| src.split("\n#[cfg(test)]\nmod tests").next().unwrap_or(""))
    .collect::<Vec<_>>()
    .join("\n");
    let sddl = "\"D:P(A;;FA;;;SY)(A;;FA;;;BA)\"";
    assert_eq!(
        production.matches(sddl).count(),
        1,
        "the protected DACL of hf.ini is not in the production sources"
    );
}
