//! GW2a of the gateway (ARCHITECTURE.md, "The gateway (R11", "Who writes what"):
//! the manager's API key verbs `CreateApiKey`, `ListApiKeys` and `DeleteApiKey`
//! (plain, and the `As` form the bff's signed-in user calls through) over the
//! record `gateway-keys.ini` in the system config folder.
//!
//! The refusals run as plain `#[test]`s: they resolve no path. Every phase that
//! reads or writes the record redirects the data root, so it runs through
//! `isolated` (the `#[test]`s of `mod.rs`). The key is drawn from a seeded
//! source (`with_key_random`), so its text is known.

use crate::manager::api_keys::ApiKeyRow;
use crate::manager::service::fakes::{
    FakeActionLog, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::Action;
use crate::manager::service::{Caller, Manager, ManagerError, Principal, Requester};
use pai_core::api_keys::{self as keys, Key, KeyRecord};
use std::path::PathBuf;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The record's file name in the system config folder.
const RECORD: &str = "gateway-keys.ini";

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

/// The secret the seeded source draws: 32 bytes of 0x07.
fn secret_hex() -> String {
    "07".repeat(32)
}

/// A manager whose authority is `authority`, with the passwords of
/// [`FakePasswords::new`] (alice is in `pai`, bob is not) and a seeded key source.
fn mgr(authority: FakeAuthority) -> Mgr {
    Manager::new(FakeService::new(), authority, FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
        .with_key_random(|| Some([7u8; 32]))
}

fn record_path() -> PathBuf {
    crate::paths::system_config_dir().join(RECORD)
}

fn read_record() -> String {
    std::fs::read_to_string(record_path()).expect("the record file")
}

/// Writes `text` as the record, its folder made first.
fn seed_record(text: &str) {
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("the config folder");
    std::fs::write(record_path(), text).expect("seed the record");
}

/// A fresh data root: the record does not exist yet. The returned guard keeps
/// the temp dir alive for the phase.
fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

// ── Refusals: no path is resolved ──────────────────────────────────

/// A caller without `configure` (refused by the authority) is refused each key
/// verb, and nothing is asked of anybody else.
#[test]
fn gw2_key_verbs_refused_without_configure() {
    let m = mgr(FakeAuthority::new(false));
    let who = desktop();
    assert_eq!(
        m.create_api_key(&who, "laptop").map(|_: Key| ()),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(m.list_api_keys(&who), Err(ManagerError::NotAuthorized));
    assert_eq!(
        m.delete_api_key(&who, "0a1b2c3d"),
        Err(ManagerError::NotAuthorized)
    );
    let asked = m.authority().asked.lock().unwrap().clone();
    assert_eq!(
        asked,
        vec![(desktop(), Action::Configure); 3],
        "each verb asks configure once"
    );
}

/// The `As` form names a principal, so only the bff's account may make it: a
/// desktop caller naming alice is refused each verb.
#[test]
fn gw2_as_key_verbs_refused_for_a_caller_that_is_not_the_bff() {
    let m = mgr(FakeAuthority::new(true));
    let who = Requester {
        caller: desktop(),
        principal: Some(Principal("alice".into())),
    };
    assert_eq!(
        m.create_api_key(&who, "laptop").map(|_: Key| ()),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(m.list_api_keys(&who), Err(ManagerError::NotAuthorized));
    assert_eq!(
        m.delete_api_key(&who, "0a1b2c3d"),
        Err(ManagerError::NotAuthorized)
    );
}

/// The bff vouching for bob, who is not a member of `pai`, is refused each verb.
#[test]
fn gw2_as_key_verbs_refused_for_a_principal_outside_pai() {
    let m = mgr(FakeAuthority::new(true).bff(&bff()));
    let who = for_user("bob");
    assert_eq!(
        m.create_api_key(&who, "laptop").map(|_: Key| ()),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(m.list_api_keys(&who), Err(ManagerError::NotAuthorized));
    assert_eq!(
        m.delete_api_key(&who, "0a1b2c3d"),
        Err(ManagerError::NotAuthorized)
    );
}

// ── Phases over the data root ──────────────────────────────────────

/// E2E phase: the reply of a create is a key of the drawn secret, in the
/// `pai_<id>_<64 hex>` shape.
pub(crate) fn gw2_create_returns_a_key_of_the_drawn_secret() {
    let _root = fresh_root();
    let key = mgr(FakeAuthority::new(true))
        .create_api_key(&desktop(), "laptop")
        .expect("a create of an allowed caller");
    assert!(keys::key_id(key.as_str()).is_some(), "the shape of a key");
    assert!(key.as_str().ends_with(&secret_hex()), "the drawn secret");
}

/// E2E phase: the record keeps the key's hash, and neither its text nor its
/// secret is written anywhere in it.
pub(crate) fn gw2_the_record_holds_the_hash_and_never_the_key_text() {
    let _root = fresh_root();
    let key = mgr(FakeAuthority::new(true))
        .create_api_key(&desktop(), "laptop")
        .expect("a create");
    let text = read_record();
    assert!(text.contains(&keys::hash(key.as_str())), "the hash is kept");
    assert!(!text.contains(key.as_str()), "the key text is not kept");
    assert!(!text.contains(&secret_hex()), "the secret is not kept");
}

/// E2E phase: the record is written 0600 (the owner's read and write only).
#[cfg(unix)]
pub(crate) fn gw2_the_record_is_written_0600() {
    use std::os::unix::fs::PermissionsExt;
    let _root = fresh_root();
    mgr(FakeAuthority::new(true))
        .create_api_key(&desktop(), "laptop")
        .expect("a create");
    let mode = std::fs::metadata(record_path())
        .expect("the record")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// E2E phase: a create writes the record through a temp file that is renamed
/// over it, so no other file of the record's name is left in the folder.
pub(crate) fn gw2_a_create_leaves_no_temp_file_beside_the_record() {
    let _root = fresh_root();
    mgr(FakeAuthority::new(true))
        .create_api_key(&desktop(), "laptop")
        .expect("a create");
    let names: Vec<String> = std::fs::read_dir(crate::paths::system_config_dir())
        .expect("the config folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.starts_with("gateway-keys"))
        .collect();
    assert_eq!(names, vec![RECORD.to_string()]);
}

/// E2E phase: a create by the bff for a principal records that principal as
/// `CreatedBy`.
pub(crate) fn gw2_an_as_create_records_the_principal_as_created_by() {
    let _root = fresh_root();
    mgr(FakeAuthority::new(true).bff(&bff()))
        .create_api_key(&for_user("alice"), "laptop")
        .expect("a create for a member of pai");
    let records: Vec<KeyRecord> = keys::parse_records(&read_record()).expect("the record parses");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].created_by, "alice");
    assert_eq!(records[0].name, "laptop");
}

/// E2E phase: the action log of a create names the id, never the key text or
/// its secret. The log holds a line, so the pin is not vacuous.
pub(crate) fn gw2_the_key_text_never_reaches_the_action_log() {
    let _root = fresh_root();
    let log = FakeActionLog::new();
    let lines = log.lines.clone();
    let key = mgr(FakeAuthority::new(true))
        .with_log(log)
        .create_api_key(&desktop(), "laptop")
        .expect("a create");
    let logged = lines.lock().unwrap().join("\n");
    assert!(!logged.is_empty(), "the create is logged");
    assert!(!logged.contains(key.as_str()), "no key text in the log");
    assert!(!logged.contains(&secret_hex()), "no secret in the log");
}

/// E2E phase: the list answers each key's id, name and creator, and its rows
/// hold no hash and no secret.
pub(crate) fn gw2_list_answers_rows_without_the_hash() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true));
    let key = m.create_api_key(&desktop(), "laptop").expect("a create");
    let rows: Vec<ApiKeyRow> = m.list_api_keys(&desktop()).expect("a list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "laptop");
    assert_eq!(Some(rows[0].id.as_str()), keys::key_id(key.as_str()));
    let shown = format!("{rows:?}");
    assert!(
        !shown.contains(&keys::hash(key.as_str())),
        "no hash in the list"
    );
    assert!(!shown.contains(&secret_hex()), "no secret in the list");
}

/// E2E phase: with no record, the list answers no keys, not an error.
pub(crate) fn gw2_list_with_no_record_answers_no_keys() {
    let _root = fresh_root();
    let rows = mgr(FakeAuthority::new(true))
        .list_api_keys(&desktop())
        .expect("no record is no keys");
    assert!(rows.is_empty());
}

/// E2E phase: a delete removes its one key and keeps the others.
pub(crate) fn gw2_delete_removes_one_key_and_keeps_the_others() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true));
    let first = m.create_api_key(&desktop(), "first").expect("a create");
    let second = m.create_api_key(&desktop(), "second").expect("a create");
    let first_id = keys::key_id(first.as_str()).expect("an id").to_string();
    let second_id = keys::key_id(second.as_str()).expect("an id").to_string();
    m.delete_api_key(&desktop(), &first_id).expect("a delete");
    let rows = m.list_api_keys(&desktop()).expect("a list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, second_id);
}

/// E2E phase: a delete of an id no key holds is refused, and the record keeps
/// its bytes.
pub(crate) fn gw2_delete_of_an_unknown_id_is_refused_and_writes_nothing() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true));
    m.create_api_key(&desktop(), "laptop").expect("a create");
    let before = read_record();
    assert!(m.delete_api_key(&desktop(), "ffffffff").is_err());
    assert_eq!(read_record(), before);
}

/// E2E phase: a create over 64 keys is refused, and the record keeps its 64.
pub(crate) fn gw2_create_past_64_keys_is_refused_and_keeps_the_record() {
    let _root = fresh_root();
    let full: Vec<KeyRecord> = (0..keys::MAX_KEYS)
        .map(|i| KeyRecord {
            id: format!("{i:08x}"),
            name: format!("key-{i}"),
            sha256: keys::hash(&format!("key {i}")),
            created: 1_700_000_000,
            created_by: "alice".into(),
        })
        .collect();
    let text = keys::render_records(&full).expect("64 keys render");
    seed_record(&text);
    assert!(mgr(FakeAuthority::new(true))
        .create_api_key(&desktop(), "one too many")
        .is_err());
    assert_eq!(read_record(), text);
}

/// E2E phase: a corrupt record is an error to the list, never an empty list.
pub(crate) fn gw2_a_corrupt_record_lists_as_an_error_not_as_no_keys() {
    let _root = fresh_root();
    seed_record("[broken\nName = nobody\n");
    assert!(mgr(FakeAuthority::new(true))
        .list_api_keys(&desktop())
        .is_err());
}

/// E2E phase: a create over a corrupt record is refused, and the record is
/// never rewritten.
pub(crate) fn gw2_a_create_over_a_corrupt_record_keeps_its_bytes() {
    let _root = fresh_root();
    let corrupt = "[broken\nName = nobody\n";
    seed_record(corrupt);
    assert!(mgr(FakeAuthority::new(true))
        .create_api_key(&desktop(), "laptop")
        .is_err());
    assert_eq!(read_record(), corrupt);
}

/// E2E phase: when the source of the key's secret runs out, the create is an
/// error and no record is written.
pub(crate) fn gw2_an_entropy_failure_is_an_error_and_writes_nothing() {
    let _root = fresh_root();
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_key_random(|| None);
    assert!(m.create_api_key(&desktop(), "laptop").is_err());
    assert!(!record_path().exists(), "no record for a key never drawn");
}

/// E2E phase: a write that fails (the folder is read-only) is an error, and the
/// record keeps the bytes it had. Root writes through a read-only folder, so
/// this pin holds only for a user who is not root.
#[cfg(unix)]
pub(crate) fn gw2_a_failed_write_keeps_the_record_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    if running_as_root() {
        eprintln!("skipped: root writes through a read-only folder");
        return;
    }
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true));
    m.create_api_key(&desktop(), "laptop").expect("a create");
    let before = read_record();
    let folder = crate::paths::system_config_dir();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500))
        .expect("make the folder read-only");
    let refused = m.create_api_key(&desktop(), "second").is_err();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))
        .expect("restore the folder");
    assert!(refused, "a create into a read-only folder is an error");
    assert_eq!(read_record(), before);
}

// ── GW2a review pins: the creator's account name, the name rule, the bounds ──

/// The authority of the account-name pins: [`FakeAuthority`]'s answers, and the
/// account name each bus name maps to (an unmapped caller has none).
struct Named {
    inner: FakeAuthority,
    names: Vec<(String, String)>,
}

impl crate::manager::service::Authority for Named {
    fn is_authorized(&self, caller: &Caller, action: crate::manager::service::Action) -> bool {
        self.inner.is_authorized(caller, action)
    }
    fn is_authorized_quietly(
        &self,
        caller: &Caller,
        action: crate::manager::service::Action,
    ) -> bool {
        self.inner.is_authorized_quietly(caller, action)
    }
    fn is_bff(&self, caller: &Caller) -> bool {
        self.inner.is_bff(caller)
    }
    fn is_gateway(&self, caller: &Caller) -> bool {
        self.inner.is_gateway(caller)
    }
    fn account_name(&self, caller: &Caller) -> Option<String> {
        self.names
            .iter()
            .find(|(bus, _)| *bus == caller.0)
            .map(|(_, name)| name.clone())
    }
}

type NamedMgr = Manager<FakeService, Named, FakeResolver>;

/// A manager whose desktop callers are named by `names` (bus name, account name).
fn named_mgr(names: &[(&str, &str)]) -> NamedMgr {
    Manager::new(
        FakeService::new(),
        Named {
            inner: FakeAuthority::new(true),
            names: names
                .iter()
                .map(|(bus, name)| ((*bus).to_string(), (*name).to_string()))
                .collect(),
        },
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_key_random(|| Some([7u8; 32]))
}

/// E2E phase: a plain create records the caller's ACCOUNT NAME as its creator,
/// never the bus name the call came from.
pub(crate) fn gw2_a_plain_create_records_the_callers_account_name() {
    let _root = fresh_root();
    named_mgr(&[(":1.42", "carol")])
        .create_api_key(&desktop(), "laptop")
        .expect("a create by a caller whose account reads");
    let records = keys::parse_records(&read_record()).expect("the record parses");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].created_by, "carol");
}

/// E2E phase: a plain create whose caller has no readable account name is
/// refused, and nothing is written.
pub(crate) fn gw2_a_plain_create_with_no_account_name_is_refused_and_writes_nothing() {
    let _root = fresh_root();
    let m = named_mgr(&[]);
    assert!(m.create_api_key(&desktop(), "laptop").is_err());
    let asked = m.authority().inner.asked.lock().unwrap().clone();
    assert_eq!(
        asked,
        vec![(desktop(), Action::Configure)],
        "configure was asked"
    );
    assert!(!record_path().exists(), "no record for an unnamed creator");
}

/// E2E phase: a key name the rule refuses (a `;`, a control character, a blank,
/// 65 characters) is refused, and nothing is written.
pub(crate) fn gw2_a_key_name_the_rules_refuse_is_refused_and_nothing_is_written() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true));
    for name in [
        "lap;top".to_string(),
        "lap\u{7}top".to_string(),
        "   ".to_string(),
        "lap\ntop".to_string(),
        " lap".to_string(),
        "lap ".to_string(),
        "a".repeat(65),
    ] {
        assert!(
            m.create_api_key(&desktop(), &name).is_err(),
            "refused: {name:?}"
        );
    }
    assert!(
        !record_path().exists(),
        "nothing written for a refused name"
    );
}

/// E2E phase: a key name the rule refuses is refused under its own key,
/// `api-key-name-invalid`.
pub(crate) fn gw2_a_refused_key_name_is_refused_under_its_own_key() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true));
    for name in [
        "lap;top".to_string(),
        "lap\u{7}top".to_string(),
        "   ".to_string(),
        "lap\ntop".to_string(),
        " lap".to_string(),
        "lap ".to_string(),
        "a".repeat(65),
    ] {
        match m.create_api_key(&desktop(), &name) {
            Err(ManagerError::Invalid(refusal)) => {
                assert_eq!(refusal.key, "api-key-name-invalid", "for {name:?}")
            }
            other => panic!("{name:?}: {other:?}"),
        }
    }
}

/// E2E phase: the error of a refused key name does not hold the name (a pasted
/// key may be typed into it).
pub(crate) fn gw2_a_refused_key_name_is_not_held_by_the_error() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true));
    for name in [
        "pasted-marker;".to_string(),
        "pasted-marker\u{7}".to_string(),
        format!("pasted-marker{}", "a".repeat(52)),
    ] {
        let err = m
            .create_api_key(&desktop(), &name)
            .expect_err("a refused name");
        assert!(!format!("{err:?}").contains("pasted-marker"), "{err:?}");
    }
}

/// E2E phase: a record over the read bound is an error to a create, and the
/// create never rewrites it.
pub(crate) fn gw2_a_create_over_an_oversize_record_is_refused_and_keeps_its_bytes() {
    let _root = fresh_root();
    let mut oversize = keys::render_records(&[KeyRecord {
        id: "0a1b2c3d".into(),
        name: "laptop".into(),
        sha256: keys::hash("k"),
        created: 1_700_000_000,
        created_by: "alice".into(),
    }])
    .expect("one record renders");
    oversize.push_str(&"\n".repeat(256 * 1024));
    seed_record(&oversize);
    assert!(mgr(FakeAuthority::new(true))
        .create_api_key(&desktop(), "second")
        .is_err());
    assert_eq!(read_record(), oversize);
}

/// E2E phase: a delete over a corrupt record is refused, and the record keeps
/// its bytes.
pub(crate) fn gw2_a_delete_on_a_corrupt_record_is_refused_and_keeps_its_bytes() {
    let _root = fresh_root();
    let corrupt = "[broken\nName = nobody\n";
    seed_record(corrupt);
    assert!(mgr(FakeAuthority::new(true))
        .delete_api_key(&desktop(), "0a1b2c3d")
        .is_err());
    assert_eq!(read_record(), corrupt);
}

/// E2E phase: a delete given a pasted key as its id logs neither the key text
/// nor its secret. The log holds the delete's line, so the pin is not vacuous.
pub(crate) fn gw2_a_delete_logs_no_pasted_key() {
    let _root = fresh_root();
    let log = FakeActionLog::new();
    let lines = log.lines.clone();
    let m = mgr(FakeAuthority::new(true)).with_log(log);
    let key = m.create_api_key(&desktop(), "laptop").expect("a create");
    lines.lock().unwrap().clear();
    assert!(m.delete_api_key(&desktop(), key.as_str()).is_err());
    let logged = lines.lock().unwrap().join("\n");
    assert!(!logged.is_empty(), "the delete is logged");
    assert!(!logged.contains(key.as_str()), "no key text in the log");
    assert!(!logged.contains(&secret_hex()), "no secret in the log");
}

/// E2E phase: the bff vouching for a member of `pai` may list and delete keys
/// too, not only create them.
pub(crate) fn gw2_list_and_delete_as_a_member_of_pai_are_allowed() {
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true).bff(&bff()));
    let key = m
        .create_api_key(&for_user("alice"), "laptop")
        .expect("a create for a member of pai");
    let rows = m
        .list_api_keys(&for_user("alice"))
        .expect("a list for a member");
    assert_eq!(rows.len(), 1);
    let id = keys::key_id(key.as_str()).expect("an id").to_string();
    m.delete_api_key(&for_user("alice"), &id)
        .expect("a delete for a member");
    assert!(m
        .list_api_keys(&for_user("alice"))
        .expect("a list")
        .is_empty());
}

/// E2E phase: every rewrite of the record leaves it 0600, whatever mode the
/// file had before: a create over a 0644 file, a delete over a 0644 file.
#[cfg(unix)]
pub(crate) fn gw2_a_rewrite_leaves_the_record_0600() {
    use std::os::unix::fs::PermissionsExt;
    let _root = fresh_root();
    let m = mgr(FakeAuthority::new(true));
    let mode = || {
        std::fs::metadata(record_path())
            .expect("the record")
            .permissions()
            .mode()
            & 0o777
    };
    let first = m.create_api_key(&desktop(), "first").expect("a create");
    std::fs::set_permissions(record_path(), std::fs::Permissions::from_mode(0o644))
        .expect("loosen the record");
    m.create_api_key(&desktop(), "second")
        .expect("a create over 0644");
    assert_eq!(mode(), 0o600, "a create rewrites it 0600");
    std::fs::set_permissions(record_path(), std::fs::Permissions::from_mode(0o644))
        .expect("loosen the record");
    let id = keys::key_id(first.as_str()).expect("an id").to_string();
    m.delete_api_key(&desktop(), &id)
        .expect("a delete over 0644");
    assert_eq!(mode(), 0o600, "a delete rewrites it 0600");
}

/// Whether this process runs as root (the real uid in `/proc/self/status`): a
/// root writes through a read-only folder, so that pin does not hold for it.
#[cfg(unix)]
fn running_as_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("Uid:").map(str::to_string))
        })
        .and_then(|uids| uids.split_whitespace().next().map(|uid| uid == "0"))
        .unwrap_or(false)
}

/// E2E phase: a creator the account rule refuses (an account name of `;` or of
/// 65 characters, or a `pai` member's principal of that shape) is refused as
/// `api-key-no-account`, and nothing is written.
pub(crate) fn gw2_a_creator_the_rules_refuse_is_refused_as_api_key_no_account() {
    let _root = fresh_root();
    for account in ["bad;name".to_string(), "a".repeat(65)] {
        match named_mgr(&[(":1.42", account.as_str())]).create_api_key(&desktop(), "laptop") {
            Err(ManagerError::Invalid(refusal)) => {
                assert_eq!(refusal.key, "api-key-no-account", "for {account:?}")
            }
            other => panic!("{account:?}: {other:?}"),
        }
    }
    assert!(
        !record_path().exists(),
        "nothing written for a refused creator"
    );
    for principal in ["bo;b".to_string(), "a".repeat(65)] {
        let passwords = FakePasswords::new();
        passwords.admins.lock().unwrap().insert(principal.clone());
        let m = Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).bff(&bff()),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(passwords)
        .with_key_random(|| Some([7u8; 32]));
        match m.create_api_key(&for_user(&principal), "laptop") {
            Err(ManagerError::Invalid(refusal)) => {
                assert_eq!(refusal.key, "api-key-no-account", "for {principal:?}")
            }
            other => panic!("{principal:?}: {other:?}"),
        }
    }
    assert!(
        !record_path().exists(),
        "nothing written for a refused principal"
    );
}
