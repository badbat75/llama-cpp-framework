//! GW10a (ARCHITECTURE.md "Instances that take turns, and the switch shown"):
//! `SetInstanceTurns`, the rows' `group` and start mark, and both clients. Each
//! phase redirects the data root, so each runs through `isolated` (the
//! `#[test]`s of `mod.rs`). The rows' `switching` is pinned beside the switcher
//! (`manager/engine_sync_tests.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Action, ActionLog, Caller, Manager, ManagerError};
use pai_core::client::InstanceInfo;
#[cfg(unix)]
use pai_core::client::{ClientError, ManagerClient};
use pai_core::engine::Engine;
use std::sync::{Arc, Mutex};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
const BFF: &str = ":1.9";
const A: &str = "aaaaaaaa";
const B: &str = "bbbbbbbb";
const C: &str = "cccccccc";
const D: &str = "dddddddd";
/// The Strata instance.
const S: &str = "5a7a0001";

#[derive(Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl ActionLog for Log {
    fn record(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }
}

fn who() -> Caller {
    Caller(DESKTOP.into())
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn mgr_over(service: FakeService, allow: bool) -> Mgr {
    Manager::new(
        service,
        FakeAuthority::new(allow).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
}

fn mgr() -> Mgr {
    mgr_over(FakeService::new(), true)
}

fn booted(ids: &[&str]) -> Mgr {
    let service = FakeService::new();
    service
        .enabled
        .lock()
        .unwrap()
        .extend(ids.iter().map(|id| id.to_string()));
    mgr_over(service, true)
}

fn path(engine: Engine) -> std::path::PathBuf {
    crate::paths::engine_config_dir_of(engine).join("instances.ini")
}

fn record(engine: Engine) -> String {
    std::fs::read_to_string(path(engine)).expect("the record")
}

fn records() -> (String, String) {
    (record(Engine::LlamaCpp), record(Engine::Strata))
}

/// `A` to `D` are llama.cpp's and `S` Strata's, each with the lines `keys` gives its id.
fn seed(keys: &[(&str, &str)]) {
    let of = |id: &str| {
        keys.iter()
            .find(|k| k.0 == id)
            .map(|k| k.1)
            .unwrap_or_default()
    };
    let llama: String = [A, B, C, D]
        .iter()
        .enumerate()
        .map(|(n, id)| {
            format!(
                "[{id}]\nInstanceProfile = p\nPort = {}\nnote = keep {id}\n{}\n",
                8580 + n,
                of(id)
            )
        })
        .collect();
    let strata = format!(
        "[{S}]\nInstanceProfile = sp\nPort = 23620\nEngine = strata\nLabel = swift\n{}",
        of(S)
    );
    for (engine, text) in [(Engine::LlamaCpp, llama), (Engine::Strata, strata)] {
        std::fs::create_dir_all(path(engine).parent().unwrap()).expect("config dir");
        std::fs::write(path(engine), text).expect("seed a record");
        // A client drops a row that names no server profile.
        let dir = crate::paths::engine_config_dir_of(engine);
        let profile = if engine == Engine::Strata { "sp" } else { "p" };
        let pool = format!("[{profile}]\nServerProfile = 2e3d4c5b\n");
        std::fs::write(dir.join("instance-profiles.ini"), pool).expect("seed profiles");
        std::fs::write(dir.join("server@2e3d4c5b.ini"), "[Server]\n").expect("seed server");
    }
}

/// The `ExclusiveGroup` of `id`, from whichever record holds it.
fn group_of(id: &str) -> Option<String> {
    let engine = if id == S {
        Engine::Strata
    } else {
        Engine::LlamaCpp
    };
    pai_core::ini::parse_sections(&record(engine))
        .into_iter()
        .find(|s| s.id == id)
        .and_then(|s| s.keys.get("ExclusiveGroup").map(|v| v.trim().to_string()))
}

fn turns(m: &Mgr, id: &str, with: &[&str]) -> Result<(), ManagerError> {
    let with: Vec<String> = with.iter().map(|w| w.to_string()).collect();
    m.set_instance_turns(&who(), id, &with)
}

fn groups() -> [Option<String>; 5] {
    [A, B, C, D, S].map(group_of)
}

fn words(of: [&str; 5]) -> [Option<String>; 5] {
    of.map(|w| (!w.is_empty()).then(|| w.to_string()))
}

/// The word: `id`'s own, else a borrowed one, else a new one; and who leaves.
pub(crate) fn gw10a_2_the_word_and_who_leaves_phase() {
    let _root = fresh_root();
    let llms = "ExclusiveGroup = llms\n";
    let rerank = "ExclusiveGroup = rerank\n";

    // Own word; a member of the old group that is not listed leaves it; another group's member moves.
    seed(&[(A, llms), (B, llms), (C, rerank), (D, rerank)]);
    assert_eq!(turns(&mgr(), A, &[S, C]), Ok(()));
    assert_eq!(
        groups(),
        words(["llms", "", "llms", "rerank", "llms"]),
        "own word, B leaves, C moves, D keeps its word though alone"
    );

    // Borrowed: the first of `with` whose group holds nobody outside the set.
    seed(&[(B, llms), (C, llms), (D, rerank), (S, rerank)]);
    assert_eq!(turns(&mgr(), A, &[B, D, S]), Ok(()));
    assert_eq!(
        groups(),
        words(["rerank", "rerank", "llms", "rerank", "rerank"]),
        "B's group holds C, outside the set: D's word is taken"
    );

    // Drawn: neither has one, or the only one is shared with an outsider.
    seed(&[(B, llms), (C, llms)]);
    assert_eq!(turns(&mgr(), A, &[B, S]), Ok(()));
    let drawn = group_of(A).expect("a word");
    let hex = drawn.strip_prefix("turns-").expect("turns-<hex>");
    assert!(
        hex.len() == 8
            && hex
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "{drawn}"
    );
    assert_eq!(groups(), words([&drawn, &drawn, "llms", "", &drawn]));

    // An empty `with`: only `id` leaves, the others stay together.
    seed(&[(A, llms), (B, llms), (S, llms)]);
    assert_eq!(turns(&mgr(), A, &[]), Ok(()));
    assert_eq!(groups(), words(["", "llms", "", "", "llms"]));

    // `id` itself and repeats change nothing, and nothing changed writes nothing.
    seed(&[(A, llms), (S, llms)]);
    let before = records();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000);
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        let file = std::fs::File::options()
            .write(true)
            .open(path(engine))
            .unwrap();
        file.set_modified(old).unwrap();
    }
    assert_eq!(turns(&mgr(), A, &[S, A, S]), Ok(()));
    assert_eq!(records(), before);
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        let modified = std::fs::metadata(path(engine)).unwrap().modified().unwrap();
        assert_eq!(modified, old, "{engine:?}: not rewritten");
    }
}

/// Every key but the group stays, and one action record names what changed.
pub(crate) fn gw10a_2_one_record_and_the_other_keys_stay_phase() {
    let _root = fresh_root();
    seed(&[(B, "ExclusiveGroup = llms\nGatewayStart = true\n")]);
    let (llama, strata) = records();
    let log = Log::default();
    let lines = log.0.clone();
    let m = mgr().with_log(log);
    assert_eq!(turns(&m, A, &[B, S]), Ok(()));
    let after = records();
    assert_eq!(
        after.0,
        llama.replace(
            &format!("note = keep {A}\n"),
            &format!("note = keep {A}\nExclusiveGroup = llms\n")
        )
    );
    assert_eq!(after.1, format!("{strata}ExclusiveGroup = llms\n"));
    let lines = lines.lock().unwrap().clone();
    assert_eq!(lines.len(), 1, "{lines:?}");
    for part in ["set_instance_turns", A, S] {
        assert!(lines[0].contains(part), "{part} in {}", lines[0]);
    }
    assert!(
        m.authority()
            .asked
            .lock()
            .unwrap()
            .iter()
            .all(|(_, action)| *action == Action::Configure),
        "it asks configure only"
    );
}

fn refusal(answer: Result<(), ManagerError>) -> pai_core::checks::Refusal {
    match answer {
        Err(ManagerError::Invalid(r)) => r,
        other => panic!("not a refusal by a check: {other:?}"),
    }
}

/// Each refusal leaves both records byte for byte.
pub(crate) fn gw10a_2_a_refusal_writes_nothing_phase() {
    let _root = fresh_root();
    seed(&[(A, "Label = alpha\n"), (D, "RekeyTo = 1a2b3c4d\n")]);
    let before = records();
    let check = |what: &str| assert_eq!(records(), before, "{what}: nothing written");

    let m = mgr_over(FakeService::new(), false);
    assert_eq!(turns(&m, A, &[B, S]), Err(ManagerError::NotAuthorized));
    check("a non-member");

    let m = mgr();
    for (id, with) in [("ffffffff", vec![B]), (A, vec![B, "ffffffff"])] {
        assert_eq!(turns(&m, id, &with), Err(ManagerError::NoInstance));
        check("an unknown id");
    }
    assert_eq!(turns(&m, A, &[B, "../x"]), Err(ManagerError::InvalidId));
    check("an invalid id");
    assert_eq!(refusal(turns(&m, A, &[S, D])).key, "instance-rekeying");
    check("a member being re-keyed");

    // Two of the new set start at boot: the one named is not `id`.
    for (ids, named) in [([A, S], vec!["swift"]), ([B, S], vec![B, "swift"])] {
        let r = refusal(turns(&booted(&ids), A, &[B, S]));
        assert_eq!(r.key, "exclusive-group-boot");
        let name = r.values.first().map(String::as_str).unwrap_or_default();
        assert!(named.iter().any(|n| name.contains(n)), "{ids:?}: {name}");
        check("two boot members");
    }

    let mut service = FakeService::new();
    service.failing = vec![B.into()];
    let m = mgr_over(service, true);
    assert!(matches!(
        turns(&m, A, &[B, S]),
        Err(ManagerError::Service(_))
    ));
    check("a boot state that cannot be read");

    // The controls: one boot member is allowed, a re-keyed instance whose key stays is not asked.
    assert_eq!(turns(&booted(&[S]), A, &[B, S]), Ok(()));
}

/// The two records are two files: a second write that fails puts the first back.
#[cfg(unix)]
pub(crate) fn gw10a_2_a_failed_write_puts_the_first_back_phase() {
    use std::os::unix::fs::PermissionsExt;
    let _root = fresh_root();
    for closed in [Engine::LlamaCpp, Engine::Strata] {
        seed(&[(B, "ExclusiveGroup = llms\n")]);
        let before = records();
        let dir = path(closed).parent().unwrap().to_path_buf();
        let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        assert!(
            std::fs::File::create(dir.join("probe")).is_err(),
            "the tests do not run as root"
        );
        let answer = turns(&mgr(), A, &[B, S]);
        mode(0o755);
        assert!(
            matches!(
                answer,
                Err(ManagerError::Io(std::io::ErrorKind::PermissionDenied))
            ),
            "{closed:?}: {answer:?}"
        );
        assert_eq!(records(), before, "{closed:?} cannot be written");
        assert_eq!(turns(&mgr(), A, &[B, S]), Ok(()), "{closed:?}: the control");
    }
}

fn row<'a>(rows: &'a [InstanceInfo], id: &str) -> &'a InstanceInfo {
    rows.iter().find(|r| r.id == id).expect("a row")
}

/// The rows of both engines carry the word and the mark.
pub(crate) fn gw10a_1_the_rows_carry_group_and_the_mark_phase() {
    let _root = fresh_root();
    seed(&[
        (A, "ExclusiveGroup = llms\n"),
        (S, "ExclusiveGroup = llms\nGatewayStart = true\n"),
    ]);
    let rows = mgr().instances();
    let of = |id: &str| {
        let r = row(&rows, id);
        (r.group.clone(), r.gateway_start, r.switching.clone())
    };
    assert_eq!(of(A), (Some("llms".into()), Some(false), None));
    assert_eq!(of(S), (Some("llms".into()), Some(true), None));
    assert_eq!(of(B), (None, Some(false), None));
}

/// What both clients must do, `client` the desktop's own and `bff` the web service's.
#[cfg(unix)]
fn client_pins(client: &dyn ManagerClient, alice: &dyn ManagerClient, bob: &dyn ManagerClient) {
    let with = vec![B.to_string(), S.to_string()];
    assert_eq!(
        bob.set_instance_turns(A, &with),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(groups(), words(["", "", "", "", ""]));
    assert_eq!(client.set_instance_turns(A, &with), Ok(()));
    let word = group_of(A).expect("a word");
    assert_eq!(groups(), words([&word, &word, "", "", &word]));
    let rows = client.instances().expect("rows");
    assert_eq!(row(&rows, A).group, Some(word.clone()));
    assert_eq!(row(&rows, S).group, Some(word));
    assert_eq!(row(&rows, C).group, None);
    assert_eq!(row(&rows, A).gateway_start, Some(false));
    assert_eq!(row(&rows, B).gateway_start, Some(true));
    assert_eq!(row(&rows, A).switching, None);
    assert_eq!(alice.set_instance_turns(A, &[]), Ok(()));
    assert_eq!(group_of(A), None);
    assert!(matches!(
        client.set_instance_turns("ffffffff", &[]),
        Err(ClientError::NoInstance)
    ));
}

#[cfg(target_os = "linux")]
pub(crate) fn gw10a_the_dbus_client_phase() {
    let _root = fresh_root();
    seed(&[(B, "GatewayStart = true\n")]);
    let c = Arc::new(mgr());
    let (_s1, client) = super::dbus_client::connect(&c, Some(DESKTOP));
    let (_s2, bff) = super::dbus_client::connect(&c, Some(BFF));
    client_pins(&client, &bff.acting_for("alice"), &bff.acting_for("bob"));
}

#[cfg(unix)]
pub(crate) fn gw10a_the_pipe_client_phase() {
    let _root = fresh_root();
    seed(&[(B, "GatewayStart = true\n")]);
    let c = Arc::new(mgr());
    let (s1, client) = super::pipe_client::connect(&c, &who());
    {
        let (s2, bff) = super::pipe_client::connect(&c, &Caller(BFF.into()));
        client_pins(&client, &bff.acting_for("alice"), &bff.acting_for("bob"));
        super::pipe_client::hang_up(s2, bff);
    }
    super::pipe_client::hang_up(s1, client);
}
