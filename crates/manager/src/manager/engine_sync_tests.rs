//! GW6c (ARCHITECTURE.md "The `Switcher` in the manager"): `EngineSync`, the thread's round and
//! the manager as the switcher's node. The interface these tests need:
//! - `Manager::engine_sync(who, text) -> Result<text>`: report `{session, epoch, wanted:
//!   [{profile, key_id}], in_flight, queued}` (`queued` absent is 0), answer `{epoch, closed, verdicts: [{profile, verdict, key,
//!   retry_after}]}`; `key_id` is null for a request with no key.
//! - `Manager::with_switch_clock(fn() -> Duration)`: the clock of the verb and the round.
//! - `Manager::switch_round(&dyn Slots)`: one round of the thread, its records written before it
//!   returns.
//! - `Manager::switch_node() -> impl Node`: the manager's own members, start and stop.
//! - `slots_busy(address) -> bool`: the engine's own `/slots`.
//!
//! Every phase redirects the data root, so each runs through `isolated`. No real unit is asked.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pai_core::client::InstanceInfo;
#[cfg(unix)]
use pai_core::client::ManagerClient;
use pai_core::engine::Engine;
use serde_json::{json, Value};

use super::super::service::fakes::{FakeAuthority, FakeGroup, FakePasswords, FakeResolver};
use super::super::service::{
    ActionLog, Caller, Manager, ManagerError, Principal, Requester, ServiceControl, ServiceError,
    UnitState,
};
use super::super::switcher::{Node, Slots};
use super::slots_busy;

const GATEWAY: &str = ":1.77";
const DESKTOP: &str = ":1.42";

/// Instances: `A` serves `SMALL`, `B` serves `BIG`, `C` and `D` serve `THIRD`.
const A: &str = "0a1b2c3d";
const B: &str = "5e6f7a8b";
const C: &str = "7a7a7a7a";
const D: &str = "9d9d9d9d";
const SMALL: &str = "20000001";
const BIG: &str = "20000002";
const THIRD: &str = "20000003";
const SERVER: &str = "2e3d4c5b";

const MARKED: &str = "ExclusiveGroup = llms\nGatewayStart = true\n";
const GROUPED: &str = "ExclusiveGroup = llms\n";

/// The bound of a wait for something that must happen.
const BOUND: Duration = Duration::from_secs(10);
/// The manager's start on the test clock.
const T0: u64 = 5000;

fn isolated(name: &str, phase: fn()) {
    pai_core::isolated::isolated(&format!("manager::engine_sync::tests::{name}"), phase);
}

// ── Fixture ─────────────────────────────────────────────────────────

/// A service manager whose units a test sets; a start reads activating, a stop deactivating.
#[derive(Default)]
struct Units {
    states: Mutex<BTreeMap<String, UnitState>>,
    /// The starts and stops asked, `"start <id>"`.
    calls: Mutex<Vec<String>>,
    failing: Mutex<BTreeSet<String>>,
    /// Run at each read of a unit's state.
    on_status: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Units {
    fn set(&self, id: &str, state: UnitState) {
        self.states.lock().unwrap().insert(id.to_string(), state);
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn ask(&self, verb: &str, id: &str, state: UnitState) -> Result<(), ServiceError> {
        let call = format!("{verb} {id}");
        self.calls.lock().unwrap().push(call.clone());
        if self.failing.lock().unwrap().contains(&call) {
            return Err(ServiceError(call));
        }
        self.set(id, state);
        Ok(())
    }
}

impl ServiceControl for Units {
    fn start(&self, _engine: Engine, id: &str) -> Result<(), ServiceError> {
        self.ask("start", id, UnitState::Activating)
    }
    fn stop(&self, _engine: Engine, id: &str) -> Result<(), ServiceError> {
        self.ask("stop", id, UnitState::Deactivating)
    }
    fn restart(&self, _engine: Engine, id: &str) -> Result<(), ServiceError> {
        self.ask("restart", id, UnitState::Activating)
    }
    fn status(&self, _engine: Engine, id: &str) -> Result<UnitState, ServiceError> {
        if let Some(hook) = self.on_status.get() {
            hook();
        }
        let states = self.states.lock().unwrap();
        Ok(states.get(id).copied().unwrap_or(UnitState::Inactive))
    }
    fn boot_enabled(&self, _engine: Engine, _id: &str) -> Result<bool, ServiceError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _: Engine, _: &str, _: bool) -> Result<(), ServiceError> {
        Ok(())
    }
    fn failure(
        &self,
        _: Engine,
        _: &str,
    ) -> Result<Option<pai_core::unit_failure::FailureReason>, ServiceError> {
        Ok(None)
    }
    fn invocation(&self, _: Engine, _: &str) -> Result<Option<String>, ServiceError> {
        Ok(None)
    }
    fn remove(&self, _: Engine, _: &str) -> Result<(), ServiceError> {
        Ok(())
    }
}

type Hook = Arc<OnceLock<Box<dyn Fn(&str) + Send + Sync>>>;

#[derive(Default)]
struct Log {
    lines: Arc<Mutex<Vec<String>>>,
    hook: Hook,
}

impl ActionLog for Log {
    fn record(&self, line: &str) {
        self.lines.lock().unwrap().push(line.to_string());
        if let Some(hook) = self.hook.get() {
            hook(line);
        }
    }
}

/// Answers idle but for `busy`, and keeps who was asked.
#[derive(Default)]
struct Asked {
    names: Mutex<Vec<String>>,
    busy: BTreeSet<String>,
}

impl Slots for Asked {
    fn is_processing(&self, name: &str) -> Option<bool> {
        self.names.lock().unwrap().push(name.to_string());
        Some(self.busy.contains(name))
    }
}

impl Asked {
    fn take(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.names.lock().unwrap())
            .into_iter()
            .collect()
    }
}

/// Runs its closure at the first probe.
struct During<F: Fn()>(F);

impl<F: Fn()> Slots for During<F> {
    fn is_processing(&self, _name: &str) -> Option<bool> {
        (self.0)();
        Some(false)
    }
}

fn name(id: &str) -> String {
    format!("llama.cpp-{id}")
}

fn write(dir: std::path::PathBuf, file: &str, text: &str) {
    std::fs::create_dir_all(&dir).expect("a config folder");
    std::fs::write(dir.join(file), text).expect("seed a file");
}

fn engine_file(file: &str, text: &str) {
    write(crate::paths::engine_config_dir(), file, text);
}

/// The record, the pool, the instance profiles and each instance's render; `marks` gives each
/// instance of the record its extra lines.
fn seed(marks: &[(&str, &str)]) {
    let profiles = [
        (A, "aaaa0001", SMALL),
        (B, "aaaa0002", BIG),
        (C, "aaaa0003", THIRD),
        (D, "aaaa0004", THIRD),
    ];
    let pool: String = [(SMALL, "small"), (BIG, "big"), (THIRD, "third")]
        .iter()
        .map(|(id, n)| format!("[{id}]\nmodel = /models/{n}.gguf\ndisplay-name = {n}\n"))
        .collect();
    let entries: String = profiles
        .iter()
        .map(|(_, p, m)| format!("[{p}]\nServerProfile = {SERVER}\n[{p}/{m}]\nsame-as = {m}\n"))
        .collect();
    engine_file("models.ini", &pool);
    engine_file("instance-profiles.ini", &entries);
    engine_file(
        &format!("server@{SERVER}.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    );
    let mut record = String::new();
    for (port, (id, extra)) in marks.iter().enumerate() {
        let profile = profiles.iter().find(|p| p.0 == *id).expect("known").1;
        record.push_str(&format!(
            "[{id}]\nInstanceProfile = {profile}\nPort = {}\n{extra}",
            8580 + port
        ));
        engine_file(
            &format!("models@{id}.ini"),
            &pai_core::assign::render_profile(&pool, &entries, profile),
        );
    }
    engine_file("instances.ini", &record);
}

fn root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn requester(caller: &str) -> Requester {
    Requester {
        caller: Caller(caller.into()),
        principal: None,
    }
}

type Core = Manager<Units, FakeAuthority, FakeResolver>;

struct Rig {
    m: Arc<Core>,
    clock: Arc<AtomicU64>,
    lines: Arc<Mutex<Vec<String>>>,
    hook: Hook,
    epoch: AtomicU64,
}

/// A manager over the seeded files with `running` active and the rest stopped.
fn rig_with(running: &[&str], allow: bool) -> Rig {
    let units = Units::default();
    for id in running {
        units.set(id, UnitState::Active);
    }
    let clock = Arc::new(AtomicU64::new(T0));
    let seen = clock.clone();
    let log = Log::default();
    let (lines, hook) = (log.lines.clone(), log.hook.clone());
    let authority = FakeAuthority::new(allow).gateway(&Caller(GATEWAY.into()));
    let m = Manager::new(units, authority, FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
        .with_log(log)
        .with_switch_clock(move || Duration::from_secs(seen.load(Ordering::SeqCst)));
    Rig {
        m: Arc::new(m),
        clock,
        lines,
        hook,
        epoch: AtomicU64::new(0),
    }
}

fn rig(running: &[&str]) -> Rig {
    rig_with(running, true)
}

fn report(session: &str, epoch: u64, wanted: &[(&str, Option<&str>)], flying: Value) -> String {
    let wanted: Vec<Value> = wanted
        .iter()
        .map(|(profile, key)| json!({"profile": profile, "key_id": key}))
        .collect();
    json!({"session": session, "epoch": epoch, "wanted": wanted, "in_flight": flying}).to_string()
}

impl Rig {
    fn send(&self, text: &str) -> Result<Value, ManagerError> {
        let answer = self.m.engine_sync(&requester(GATEWAY), text)?;
        Ok(serde_json::from_str(&answer).expect("the answer is JSON"))
    }

    /// The gateway's sync, confirming the epoch last answered.
    fn sync_keys(&self, wanted: &[(&str, Option<&str>)], flying: Value) -> Value {
        let epoch = self.epoch.load(Ordering::SeqCst);
        let answer = self
            .send(&report("g", epoch, wanted, flying))
            .expect("a good report is answered");
        let epoch = answer["epoch"].as_u64().expect("an epoch");
        self.epoch.store(epoch, Ordering::SeqCst);
        answer
    }

    fn sync(&self, wanted: &[&str]) -> Value {
        let wanted: Vec<_> = wanted.iter().map(|p| (*p, None)).collect();
        self.sync_keys(&wanted, json!({}))
    }

    fn round(&self) {
        self.m.switch_round(&Asked::default());
    }

    fn advance(&self, secs: u64) {
        self.clock.fetch_add(secs, Ordering::SeqCst);
    }

    fn set(&self, id: &str, state: UnitState) {
        self.m.service.set(id, state);
    }

    fn calls(&self) -> Vec<String> {
        self.m.service.calls()
    }

    /// The stay passed, `BIG` wanted, the drain begun and confirmed.
    fn draining(&self) {
        self.round();
        self.advance(120);
        self.sync(&[BIG]);
        self.round();
        let answer = self.sync(&[BIG]);
        assert!(
            answer["closed"]
                .as_array()
                .is_some_and(|c| c.contains(&json!(name(A)))),
            "the drain closes the running member: {answer}"
        );
        // That answer taught the session the epoch; this report confirms it.
        self.sync(&[BIG]);
    }

    /// The switch's own records.
    fn switches(&self) -> Vec<String> {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.starts_with("action=\"switch\""))
            .cloned()
            .collect()
    }
}

/// The text of `key="..."`, or of `key=word` at the end of a line.
fn field(line: &str, key: &str) -> String {
    let rest = line
        .split_once(&format!("{key}="))
        .unwrap_or_else(|| panic!("no {key} in {line}"))
        .1;
    match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default().to_string(),
        None => rest.split(' ').next().unwrap_or_default().to_string(),
    }
}

fn outcomes(lines: &[String]) -> Vec<String> {
    lines.iter().map(|l| field(l, "outcome")).collect()
}

fn pair() -> Rig {
    seed(&[(A, MARKED), (B, MARKED)]);
    rig(&[A])
}

// ── The verb ────────────────────────────────────────────────────────

#[test]
fn gw6c_1_the_verb_answers_the_gateway_alone_with_the_switchers_answer() {
    isolated(
        "gw6c_1_the_verb_answers_the_gateway_alone_with_the_switchers_answer",
        || {
            let _root = root();
            let r = pair();
            let mut principal = requester(GATEWAY);
            principal.principal = Some(Principal("alice".into()));
            let good = report(
                "g",
                0,
                &[(SMALL, None), (BIG, None), ("ffffffff", None)],
                json!({}),
            );
            for (who, what) in [
                (requester(DESKTOP), "a desktop caller"),
                (principal, "a principal"),
            ] {
                for text in [good.as_str(), "not a report"] {
                    assert_eq!(
                        r.m.engine_sync(&who, text),
                        Err(ManagerError::NotAuthorized),
                        "{what}"
                    );
                }
            }
            let answer = r.send(&good).expect("the gateway is answered");
            assert!(answer["epoch"].is_u64(), "{answer}");
            assert_eq!(answer["closed"], json!([]), "{answer}");
            let verdicts = answer["verdicts"].as_array().expect("verdicts");
            let of = |p: &str| {
                verdicts
                    .iter()
                    .find(|v| v["profile"] == p)
                    .unwrap_or_else(|| panic!("no verdict for {p}: {answer}"))
            };
            assert_eq!(of(SMALL)["verdict"], "ready", "{answer}");
            assert_eq!(of(BIG)["verdict"], "wait", "{answer}");
            assert_eq!(of("ffffffff")["verdict"], "refused", "{answer}");
            assert_eq!(of("ffffffff")["key"], "engine-not-startable", "{answer}");
            assert!(of("ffffffff")["retry_after"].is_u64(), "{answer}");
        },
    );
}

/// `B` is marked and in no group: the round after a remembered want starts it at once.
#[test]
fn gw6c_1_a_bad_report_is_refused_whole_and_changes_nothing() {
    isolated(
        "gw6c_1_a_bad_report_is_refused_whole_and_changes_nothing",
        || {
            let _root = root();
            seed(&[(B, "GatewayStart = true\n")]);
            let r = rig(&[]);
            let good = report("g", 0, &[(BIG, None)], json!({}));
            let padded = |len: usize| format!("{good}{}", " ".repeat(len - good.len()));
            let with_key =
                |key: &str| report("g", 0, &[(BIG, None), (SMALL, Some(key))], json!({}));
            let with_session = |s: &str| report(s, 0, &[(BIG, None)], json!({}));
            let with_queued = |queued: Value| {
                let mut report: Value = serde_json::from_str(&good).expect("a report");
                report["queued"] = queued;
                report.to_string()
            };
            let bad = [
                ("not JSON", "wanted".to_string()),
                ("65537 bytes", padded(65537)),
                ("a key id of 7 digits", with_key("0a1b2c3")),
                ("a key id of 9 digits", with_key("0a1b2c3d4")),
                ("a key id not hex", with_key("0a1b2c3g")),
                ("a session of 65", with_session(&"s".repeat(65))),
                ("a session with a newline", with_session("a\nb")),
                ("a session not ASCII", with_session("s\u{e9}")),
                ("a queued count that is a word", with_queued(json!("1"))),
                ("a queued count below zero", with_queued(json!(-1))),
            ];
            for (what, text) in &bad {
                let answer = r.m.engine_sync(&requester(GATEWAY), text);
                assert!(
                    !matches!(answer, Ok(_) | Err(ManagerError::NotAuthorized)),
                    "{what} is refused: {answer:?}"
                );
                r.round();
                assert_eq!(r.calls(), Vec::<String>::new(), "{what} changes nothing");
            }
            // The control: the same want at each limit is taken, and starts `B`.
            r.send(&padded(65536)).expect("65536 bytes is allowed");
            r.send(&with_session(&"s".repeat(64)))
                .expect("64 characters are allowed");
            r.round();
            assert_eq!(r.calls(), [format!("start {B}")]);
        },
    );
}

// ── The round ───────────────────────────────────────────────────────

#[test]
fn gw6c_6_with_nothing_marked_or_grouped_a_round_starts_and_stops_nothing() {
    isolated(
        "gw6c_6_with_nothing_marked_or_grouped_a_round_starts_and_stops_nothing",
        || {
            let _root = root();
            seed(&[(A, ""), (B, "")]);
            let r = rig(&[A]);
            for _ in 0..4 {
                r.sync(&[BIG]);
                r.round();
                r.advance(120);
            }
            assert_eq!(r.calls(), Vec::<String>::new());
            assert_eq!(r.switches(), Vec::<String>::new());
            seed(&[(A, ""), (B, "GatewayStart = true\n")]);
            r.sync(&[BIG]);
            r.round();
            assert_eq!(
                r.calls(),
                [format!("start {B}")],
                "the control: marked, it starts"
            );
        },
    );
}

#[test]
fn gw6c_2_slots_is_asked_only_of_the_members_the_switcher_names() {
    isolated(
        "gw6c_2_slots_is_asked_only_of_the_members_the_switcher_names",
        || {
            let _root = root();
            seed(&[(A, MARKED), (B, MARKED), (D, "")]);
            let r = rig(&[A, D]);
            let slots = Asked::default();
            r.round();
            r.sync(&[BIG]);
            r.m.switch_round(&slots);
            assert_eq!(slots.take(), BTreeSet::new(), "within the stay");
            r.advance(120);
            r.sync_keys(&[(BIG, None)], json!({ name(A): 1 }));
            r.m.switch_round(&slots);
            assert_eq!(slots.take(), BTreeSet::new(), "with a request in flight");
            // Idle by the reports: asked before the close.
            r.sync(&[BIG]);
            r.m.switch_round(&slots);
            assert_eq!(slots.take(), BTreeSet::from([name(A)]));
            assert_eq!(r.calls(), Vec::<String>::new(), "closed, not stopped");
            r.sync(&[BIG]);
            r.sync(&[BIG]);
            r.m.switch_round(&slots);
            assert_eq!(slots.take(), BTreeSet::from([name(A)]), "and again");
            assert_eq!(r.calls(), [format!("stop {A}")]);
        },
    );
}

#[test]
fn gw6c_2_a_member_not_probed_counts_as_busy_and_is_not_stopped() {
    isolated(
        "gw6c_2_a_member_not_probed_counts_as_busy_and_is_not_stopped",
        || {
            let _root = root();
            seed(&[(A, MARKED), (B, MARKED), (C, MARKED)]);
            let r = rig(&[A, C]);
            r.draining();
            // `C` reads stopped when the members to probe are chosen, and runs again at the step.
            r.set(C, UnitState::Inactive);
            r.m.switch_round(&During(|| r.set(C, UnitState::Active)));
            assert_eq!(r.calls(), Vec::<String>::new(), "`C` was not probed");
            // The close may have been reopened: it is taken and confirmed again.
            for _ in 0..3 {
                r.sync(&[BIG]);
                r.sync(&[BIG]);
                r.round();
            }
            let calls: BTreeSet<String> = r.calls().into_iter().collect();
            assert_eq!(
                calls,
                BTreeSet::from([format!("stop {A}"), format!("stop {C}")]),
                "the control: both probed idle, both stopped"
            );
        },
    );
}

#[test]
fn gw6c_2_a_hung_probe_holds_up_neither_a_report_nor_a_write() {
    isolated(
        "gw6c_2_a_hung_probe_holds_up_neither_a_report_nor_a_write",
        || {
            let _root = root();
            seed(&[(A, MARKED), (B, MARKED), (D, "")]);
            let r = rig(&[A]);
            r.draining();
            let (entered_tx, entered) = mpsc::channel();
            let (release, held) = mpsc::channel::<()>();
            std::thread::scope(|scope| {
                let r = &r;
                scope.spawn(move || {
                    r.m.switch_round(&During(move || {
                        let _ = entered_tx.send(());
                        let _ = held.recv_timeout(BOUND * 3);
                    }));
                });
                let hung = entered.recv_timeout(BOUND);
                let (done_tx, done) = mpsc::channel();
                scope.spawn(move || {
                    let answer = r.sync(&[BIG]);
                    let _ = done_tx.send(answer["closed"].clone());
                    let write = r.m.set_instance_group(&requester(DESKTOP), D, "other");
                    let _ = done_tx.send(json!(write.is_ok()));
                });
                let answered = done.recv_timeout(BOUND);
                let written = done.recv_timeout(BOUND);
                let _ = release.send(());
                assert!(hung.is_ok(), "the round probes `/slots`");
                assert_eq!(answered, Ok(json!([name(A)])), "the report is answered");
                assert_eq!(written, Ok(json!(true)), "the write is not blocked");
            });
        },
    );
}

// ── The manager as the node ─────────────────────────────────────────

#[test]
fn gw6c_3_the_members_are_the_record_with_its_profiles_and_unit_states() {
    isolated(
        "gw6c_3_the_members_are_the_record_with_its_profiles_and_unit_states",
        || {
            let _root = root();
            seed(&[
                (A, GROUPED),
                (B, "GatewayStart = true\nRekeyTo = 1a2b3c4d\n"),
            ]);
            write(
                crate::paths::engine_config_dir_of(Engine::Strata),
                "instances.ini",
                &format!("[{C}]\nBind = localhost\nPort = 8590\nExclusiveGroup = llms\n"),
            );
            let r = rig(&[A]);
            r.set(B, UnitState::Activating);
            let mut members = r.m.switch_node().members().expect("the members");
            members.sort_by(|a, b| a.name.cmp(&b.name));
            let names: Vec<&str> = members.iter().map(|m| m.name.as_str()).collect();
            assert_eq!(names, [name(A), name(B), format!("strata-{C}")]);
            let mut backends: Vec<String> =
                r.m.gateway_config(&requester(GATEWAY))
                    .expect("the gateway's rows")
                    .backends
                    .into_iter()
                    .map(|b| b.name)
                    .collect();
            backends.sort();
            assert_eq!(names, backends, "the gateway's own names");
            let [a, b, c] = &members[..] else {
                unreachable!("three members")
            };
            assert_eq!(a.group.as_deref(), Some("llms"));
            assert!(!a.gateway_start && !a.rekeying);
            assert_eq!(a.profiles, [SMALL]);
            assert_eq!(a.state, UnitState::Active);
            assert_eq!(b.group, None);
            assert!(b.gateway_start && b.rekeying);
            assert_eq!(b.profiles, [BIG]);
            assert_eq!(b.state, UnitState::Activating);
            assert_eq!(c.group.as_deref(), Some("llms"));
            assert_eq!(c.state, UnitState::Inactive);
        },
    );
}

#[test]
fn gw6c_3_an_unreadable_record_gives_no_member_and_a_round_does_nothing() {
    isolated(
        "gw6c_3_an_unreadable_record_gives_no_member_and_a_round_does_nothing",
        || {
            let _root = root();
            seed(&[(B, "GatewayStart = true\n")]);
            let r = rig(&[]);
            r.sync(&[BIG]);
            let record = crate::paths::instances_ini();
            let text = std::fs::read_to_string(&record).expect("the record");
            std::fs::remove_file(&record).expect("remove");
            std::fs::create_dir(&record).expect("a folder in its place");
            assert!(r.m.switch_node().members().map_or(true, |m| m.is_empty()));
            r.round();
            assert_eq!(r.calls(), Vec::<String>::new());
            std::fs::remove_dir(&record).expect("remove the folder");
            std::fs::write(&record, text).expect("restore");
            r.sync(&[BIG]);
            r.round();
            assert_eq!(
                r.calls(),
                [format!("start {B}")],
                "the control: readable, it starts"
            );
        },
    );
}

#[cfg(unix)]
#[test]
fn gw6c_3_the_switchs_start_asks_no_authority_and_adopts_no_cache() {
    use super::super::adopt::{AdoptChild, AdoptRefusal, RepoPlan};
    struct Seen(Arc<AtomicU64>);
    impl AdoptChild for Seen {
        fn run(
            &self,
            models_dir: &std::path::Path,
            repo_dir: &std::path::Path,
        ) -> Result<RepoPlan, AdoptRefusal> {
            self.0.fetch_add(1, Ordering::SeqCst);
            super::super::adopt::plan_repo(models_dir, repo_dir)
        }
    }
    isolated(
        "gw6c_3_the_switchs_start_asks_no_authority_and_adopts_no_cache",
        || {
            let _root = root();
            seed(&[(B, MARKED)]);
            let adoptions = Arc::new(AtomicU64::new(0));
            let repo = crate::paths::default_models_dir().join("models--org--repo");
            std::fs::create_dir_all(&repo).expect("a cache folder");
            let m = Manager::new(
                Units::default(),
                FakeAuthority::new(true),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_adopt_child(Seen(adoptions.clone()));
            m.switch_node()
                .start(&name(B))
                .expect("the switch starts it");
            assert_eq!(m.service.calls(), [format!("start {B}")]);
            assert_eq!(m.authority().asked.lock().unwrap().len(), 0, "no authority");
            assert_eq!(adoptions.load(Ordering::SeqCst), 0, "no adoption");
            m.start(&requester(DESKTOP), B).expect("a person's Start");
            assert_eq!(
                adoptions.load(Ordering::SeqCst),
                1,
                "the control: a person's adopts"
            );
        },
    );
}

/// The switch's own stop read as a person's would leave `A` down after the failed start.
#[test]
fn gw6c_3_a_failed_switch_starts_again_what_it_stopped_and_logs_two_lines() {
    isolated(
        "gw6c_3_a_failed_switch_starts_again_what_it_stopped_and_logs_two_lines",
        || {
            let _root = root();
            let r = pair();
            r.draining();
            r.round();
            r.set(A, UnitState::Inactive);
            r.round();
            r.set(B, UnitState::Failed);
            r.round();
            r.set(B, UnitState::Inactive);
            r.round();
            assert_eq!(
                r.calls(),
                [
                    format!("stop {A}"),
                    format!("start {B}"),
                    format!("stop {B}"),
                    format!("start {A}")
                ]
            );
            let lines = r.switches();
            assert_eq!(outcomes(&lines), ["asked", "failed"], "{lines:?}");
        },
    );
}

#[test]
fn gw6c_4_a_persons_stop_is_told_to_the_switcher_before_the_service() {
    isolated(
        "gw6c_4_a_persons_stop_is_told_to_the_switcher_before_the_service",
        || {
            let _root = root();
            let r = pair();
            r.draining();
            r.round();
            r.m.service
                .failing
                .lock()
                .unwrap()
                .insert(format!("stop {B}"));
            assert!(
                r.m.stop(&requester(DESKTOP), B).is_err(),
                "the service refuses"
            );
            let answer = r.sync(&[BIG]);
            assert_eq!(answer["closed"], json!([]), "{answer}");
            assert_eq!(
                answer["verdicts"][0]["key"], "engine-not-startable",
                "{answer}"
            );
            r.set(A, UnitState::Inactive);
            r.round();
            assert!(
                !r.calls().contains(&format!("start {B}")),
                "{:?}",
                r.calls()
            );
            assert_eq!(outcomes(&r.switches()), ["asked", "person"]);
        },
    );
}

#[test]
fn gw6c_4_a_refused_stop_tells_the_switcher_nothing() {
    isolated("gw6c_4_a_refused_stop_tells_the_switcher_nothing", || {
        let _root = root();
        seed(&[(A, MARKED), (B, MARKED)]);
        let r = rig_with(&[A], false);
        r.draining();
        assert_eq!(
            r.m.stop(&requester(DESKTOP), B),
            Err(ManagerError::NotAuthorized)
        );
        let answer = r.sync(&[BIG]);
        assert_eq!(
            answer["closed"],
            json!([name(A)]),
            "the switch goes on: {answer}"
        );
    });
}

// ── The action log ──────────────────────────────────────────────────

/// The switch of `pair` to its end with these wants; the lines it wrote.
fn switched(wanted: &[(&str, Option<&str>)]) -> Vec<String> {
    let r = pair();
    r.round();
    r.advance(120);
    r.sync_keys(wanted, json!({}));
    r.round();
    // The first learns the drain's epoch, the second confirms it.
    r.sync_keys(wanted, json!({}));
    r.sync_keys(wanted, json!({}));
    r.round();
    r.set(A, UnitState::Inactive);
    r.round();
    r.set(B, UnitState::Active);
    r.round();
    r.round();
    r.switches()
}

#[test]
fn gw6c_5_a_switch_logs_asked_then_ok_with_target_stopped_and_sorted_key_ids() {
    isolated(
        "gw6c_5_a_switch_logs_asked_then_ok_with_target_stopped_and_sorted_key_ids",
        || {
            let _root = root();
            let lines = switched(&[(BIG, Some("bbbbbbbb")), (BIG, Some("aaaaaaaa"))]);
            assert_eq!(outcomes(&lines), ["asked", "ok"], "{lines:?}");
            for line in &lines {
                assert!(field(line, "target").ends_with(B), "{line}");
                assert!(field(line, "stopped").ends_with(A), "{line}");
                let keys = field(line, "keys");
                let (a, b) = (keys.find("aaaaaaaa"), keys.find("bbbbbbbb"));
                assert!(a.is_some() && a < b, "sorted: {line}");
            }
        },
    );
}

#[test]
fn gw6c_5_a_switch_logs_at_most_16_key_ids_and_a_dash_for_none() {
    isolated(
        "gw6c_5_a_switch_logs_at_most_16_key_ids_and_a_dash_for_none",
        || {
            let _root = root();
            let ids: Vec<String> = (1..=18).map(|i| format!("000000{i:02}")).collect();
            let wanted: Vec<_> = ids.iter().map(|k| (BIG, Some(k.as_str()))).collect();
            let lines = switched(&wanted);
            let keys = field(lines.first().expect("a line"), "keys");
            assert!(keys.ends_with("+2"), "{keys}");
            assert!(
                keys.contains("00000016") && !keys.contains("00000017"),
                "{keys}"
            );
            let lines = switched(&[(BIG, None)]);
            assert_eq!(
                field(lines.first().expect("a line"), "keys"),
                "-",
                "{lines:?}"
            );
        },
    );
}

#[test]
fn gw6c_5_a_member_up_by_hand_logs_abandoned() {
    isolated("gw6c_5_a_member_up_by_hand_logs_abandoned", || {
        let _root = root();
        seed(&[(A, MARKED), (B, MARKED), (C, GROUPED)]);
        let r = rig(&[A]);
        r.draining();
        r.round();
        r.set(C, UnitState::Active);
        r.round();
        assert_eq!(outcomes(&r.switches()), ["asked", "abandoned"]);
    });
}

#[test]
fn gw6c_5_a_reopened_close_and_a_busy_engine_write_no_line() {
    isolated(
        "gw6c_5_a_reopened_close_and_a_busy_engine_write_no_line",
        || {
            let _root = root();
            let r = pair();
            r.draining();
            // No one wants it any more: reopened.
            r.sync(&[]);
            r.round();
            assert_eq!(r.sync(&[])["closed"], json!([]));
            for _ in 0..95 {
                r.advance(10);
                let answer = r.sync_keys(&[(BIG, None)], json!({ name(A): 1 }));
                assert_eq!(answer["closed"], json!([]), "{answer}");
                assert_eq!(answer["verdicts"][0]["verdict"], "wait", "{answer}");
                r.round();
            }
            assert_eq!(r.switches(), Vec::<String>::new());
            assert_eq!(r.calls(), Vec::<String>::new());
        },
    );
}

#[test]
fn gw6d_a_running_member_without_the_mark_is_not_stopped_and_refuses_the_want() {
    isolated(
        "gw6d_a_running_member_without_the_mark_is_not_stopped_and_refuses_the_want",
        || {
            let _root = root();
            seed(&[(A, GROUPED), (B, MARKED)]);
            let r = rig(&[A]);
            r.round();
            r.advance(120);
            for _ in 0..3 {
                let answer = r.sync(&[BIG]);
                assert_eq!(answer["closed"], json!([]), "{answer}");
                assert_eq!(
                    answer["verdicts"][0]["key"], "engine-not-startable",
                    "{answer}"
                );
                r.round();
            }
            assert_eq!(r.calls(), Vec::<String>::new());
        },
    );
}

#[test]
fn gw6d_queued_requests_keep_the_engine_open_until_there_are_none() {
    isolated(
        "gw6d_queued_requests_keep_the_engine_open_until_there_are_none",
        || {
            let _root = root();
            let r = pair();
            let with_queued = |queued: u64| {
                let epoch = r.epoch.load(Ordering::SeqCst);
                let mut text: Value =
                    serde_json::from_str(&report("g", epoch, &[(BIG, None)], json!({})))
                        .expect("a report");
                text["queued"] = json!(queued);
                let answer = r.send(&text.to_string()).expect("answered");
                r.epoch.store(
                    answer["epoch"].as_u64().expect("an epoch"),
                    Ordering::SeqCst,
                );
                answer
            };
            r.round();
            r.advance(120);
            for _ in 0..4 {
                let answer = with_queued(1);
                assert_eq!(answer["closed"], json!([]), "{answer}");
                r.round();
            }
            assert_eq!(r.calls(), Vec::<String>::new());
            with_queued(0);
            r.round();
            with_queued(0);
            with_queued(0);
            r.round();
            assert_eq!(r.calls(), [format!("stop {A}")]);
        },
    );
}

#[test]
fn gw6c_5_the_records_are_written_after_unlocking() {
    isolated("gw6c_5_the_records_are_written_after_unlocking", || {
        let _root = root();
        let r = pair();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let m = Arc::downgrade(&r.m);
        let _ = r.hook.set(Box::new(move |line| {
            if !line.starts_with("action=\"switch\"") {
                return;
            }
            let Some(m) = m.upgrade() else { return };
            let (done_tx, done) = mpsc::channel();
            std::thread::spawn(move || {
                let text = report("g", 0, &[], json!({}));
                let _ = done_tx.send(m.engine_sync(&requester(GATEWAY), &text).is_ok());
            });
            let answered = done.recv_timeout(BOUND) == Ok(true);
            let _ = tx.lock().unwrap().send(answered);
        }));
        r.draining();
        r.round();
        assert_eq!(
            rx.recv_timeout(BOUND),
            Ok(true),
            "the sink can ask the switcher"
        );
    });
}

// ── The engine's `/slots` ───────────────────────────────────────────

/// A loopback engine listing `models` as `(id, status)`, answering `slots` to every
/// `/slots` (empty: it never answers them); the request targets it was asked.
fn engine(
    models: &[(&str, &str)],
    slots: &'static str,
) -> (std::net::SocketAddr, Arc<Mutex<Vec<String>>>) {
    let data: Vec<Value> = models
        .iter()
        .map(|(id, status)| json!({"id": id, "status": {"value": status}}))
        .collect();
    let listing = json!({"data": data}).to_string();
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let address = listener.local_addr().expect("its address");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let _ = stream.set_read_timeout(Some(BOUND));
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(n) if n > 0 => request.extend_from_slice(&buf[..n]),
                    _ => break,
                }
            }
            let request = String::from_utf8_lossy(&request);
            let target = request.split_whitespace().nth(1).unwrap_or_default();
            seen.lock().unwrap().push(target.to_string());
            let body = if target.starts_with("/slots") {
                slots
            } else {
                &listing
            };
            if body.is_empty() {
                held.push(stream);
                continue;
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (address, asked)
}

#[test]
fn gw6c_2_slots_of_the_loaded_models_say_whether_the_engine_is_busy() {
    let (address, asked) = engine(
        &[("m1", "loaded"), ("m2", "unloaded")],
        r#"[{"id":0,"is_processing":false},{"id":1,"is_processing":true}]"#,
    );
    assert!(slots_busy(address), "one slot is processing");
    assert_eq!(
        *asked.lock().unwrap(),
        ["/v1/models", "/slots?model=m1&autoload=false"],
        "the loaded model alone, never loading one"
    );
    let (address, _) = engine(&[("m1", "loaded")], r#"[{"id":0,"is_processing":false}]"#);
    assert!(!slots_busy(address), "idle");
}

/// A wedged engine must not block a switch: only a member not probed counts as busy.
#[test]
fn gw6c_2_an_answer_that_cannot_be_read_counts_as_idle() {
    let (address, asked) = engine(&[("m1", "loaded")], "<html>");
    assert!(!slots_busy(address));
    assert_eq!(asked.lock().unwrap().len(), 2, "`/slots` was asked");
}

/// An instance bound to an interface's address is asked there. The IPv4-mapped loopback is no
/// loopback address to the standard library and still reaches the stub, so no real interface is
/// needed; Linux only, where an IPv6 socket reaches IPv4 by default.
#[cfg(target_os = "linux")]
#[test]
fn gw6c_2_an_engine_at_an_address_that_is_not_loopback_is_asked_too() {
    let (address, _) = engine(&[("m1", "loaded")], r#"[{"id":0,"is_processing":true}]"#);
    let mapped: std::net::SocketAddr = format!("[::ffff:127.0.0.1]:{}", address.port())
        .parse()
        .expect("an address");
    assert!(!mapped.ip().is_loopback(), "the fixture's premise");
    assert!(slots_busy(mapped));
}

/// One deadline for the whole probe of an engine, not one for each loaded model.
#[test]
fn gw6c_2_the_whole_probe_of_an_engine_has_one_deadline() {
    let models = [
        ("m1", "loaded"),
        ("m2", "loaded"),
        ("m3", "loaded"),
        ("m4", "loaded"),
    ];
    let (address, _) = engine(&models, "");
    let started = std::time::Instant::now();
    assert!(!slots_busy(address), "no answer counts as idle");
    let took = started.elapsed();
    assert!(
        took < Duration::from_secs(5),
        "four silent models took {took:?}"
    );
}

// ── GW10a: the rows of a switch ─────────────────────────────────────

/// `(phase, target, stopping)` of the row of `id`, none when it shows no switch.
fn shown(rows: &[InstanceInfo], id: &str) -> Option<(String, String, Vec<String>)> {
    let row = rows.iter().find(|r| r.id == id).expect("a row");
    row.switching
        .as_ref()
        .map(|s| (s.phase.clone(), s.target.clone(), s.stopping.clone()))
}

/// Every row of a switch to `target` shows it, and no other row does.
fn assert_shows(r: &Rig, phase: &str, target: &str, stopping: &[&str], what: &str) {
    let rows = r.m.instances();
    let stopping: Vec<String> = stopping.iter().map(|s| s.to_string()).collect();
    let want = Some((phase.to_string(), target.to_string(), stopping.clone()));
    for row in &rows {
        let in_it = row.id == target || stopping.contains(&row.id);
        assert_eq!(
            shown(&rows, &row.id),
            want.clone().filter(|_| in_it),
            "{what}: {}",
            row.id
        );
    }
}

fn assert_shows_none(r: &Rig, what: &str) {
    let rows = r.m.instances();
    assert!(!rows.is_empty(), "{what}");
    for row in &rows {
        assert_eq!(shown(&rows, &row.id), None, "{what}: {}", row.id);
    }
}

#[test]
fn gw10a_1_the_rows_show_waiting_stopping_starting_and_then_nothing() {
    isolated(
        "gw10a_1_the_rows_show_waiting_stopping_starting_and_then_nothing",
        || {
            let _root = root();
            seed(&[(A, MARKED), (B, MARKED), (C, ""), (D, "")]);
            let r = rig(&[A]);
            r.round();
            assert_shows_none(&r, "nothing wanted");
            // Within the stay, and with work on `A`: waiting, from the report alone.
            r.sync_keys(&[(BIG, None)], json!({ name(A): 1 }));
            assert_shows(&r, "waiting", B, &[A], "work on the member");
            r.advance(120);
            r.sync(&[BIG]);
            r.round();
            r.sync(&[BIG]);
            r.sync(&[BIG]);
            assert_shows(&r, "waiting", B, &[A], "closed, not stopped");
            r.round();
            assert_eq!(r.calls(), [format!("stop {A}")]);
            assert_shows(&r, "stopping", B, &[A], "stop asked");
            r.set(A, UnitState::Inactive);
            r.round();
            assert_shows(&r, "starting", B, &[], "target started");
            r.set(B, UnitState::Active);
            r.round();
            assert_shows_none(&r, "done");
        },
    );
}

#[test]
fn gw10a_1_waiting_names_the_members_of_the_oldest_want() {
    isolated(
        "gw10a_1_waiting_names_the_members_of_the_oldest_want",
        || {
            let _root = root();
            let other = "ExclusiveGroup = other\nGatewayStart = true\n";
            seed(&[(A, MARKED), (B, MARKED), (C, other), (D, other)]);
            let r = rig(&[A, D]);
            r.round();
            r.sync(&[BIG]);
            r.advance(1);
            r.sync(&[BIG, THIRD]);
            assert_shows(&r, "waiting", B, &[A], "the older want");
        },
    );
}

#[test]
fn gw10a_1_a_blocked_want_and_a_persons_stop_show_nothing() {
    isolated(
        "gw10a_1_a_blocked_want_and_a_persons_stop_show_nothing",
        || {
            let _root = root();
            // `A` has no mark, so a request never stops it.
            seed(&[(A, GROUPED), (B, MARKED)]);
            let r = rig(&[A]);
            r.round();
            r.sync(&[BIG]);
            assert_shows_none(&r, "blocked");

            seed(&[(A, MARKED), (B, MARKED)]);
            r.sync(&[BIG]);
            assert_shows(&r, "waiting", B, &[A], "marked now");
            r.draining();
            r.round();
            assert_shows(&r, "stopping", B, &[A], "stop asked");
            r.m.stop(&requester(DESKTOP), B).expect("a person's stop");
            assert_shows_none(&r, "the person wins");
        },
    );
}

#[test]
fn gw10a_1_a_restore_shows_nothing() {
    isolated("gw10a_1_a_restore_shows_nothing", || {
        let _root = root();
        let r = pair();
        r.draining();
        r.round();
        r.set(A, UnitState::Inactive);
        r.round();
        assert_shows(&r, "starting", B, &[], "target started");
        r.set(B, UnitState::Failed);
        r.round();
        assert_shows_none(&r, "restoring");
    });
}

#[test]
fn gw10a_1_the_rows_are_answered_while_a_start_waits_for_writing() {
    isolated(
        "gw10a_1_the_rows_are_answered_while_a_start_waits_for_writing",
        || {
            let _root = root();
            let r = pair();
            r.draining();
            r.round();
            r.set(A, UnitState::Inactive);
            std::thread::scope(|scope| {
                let writing = r.m.writing.lock().expect("writing");
                let round = scope.spawn(|| r.round());
                // The round holds the switcher while its start waits for `writing`.
                let until = std::time::Instant::now() + BOUND;
                while r.m.switching.state.try_lock().is_ok() {
                    assert!(std::time::Instant::now() < until, "no start under way");
                    std::thread::yield_now();
                }
                let (tx, rx) = mpsc::channel();
                let r = &r;
                scope.spawn(move || {
                    let _ = tx.send(r.m.instances());
                });
                let rows = rx.recv_timeout(BOUND);
                drop(writing);
                round.join().expect("the round");
                let rows = rows.expect("the rows are answered");
                assert!(shown(&rows, B).is_some(), "the switch is shown");
            });
        },
    );
}

#[cfg(unix)]
#[test]
fn gw10a_1_the_pipe_client_reads_switching() {
    isolated("gw10a_1_the_pipe_client_reads_switching", || {
        let _root = root();
        seed(&[(A, MARKED), (B, MARKED), (D, "")]);
        let r = rig(&[A]);
        r.round();
        r.sync(&[BIG]);
        let (s0, s1) = std::os::unix::net::UnixStream::pair().expect("socket pair");
        s1.set_read_timeout(Some(BOUND)).expect("a timeout");
        let core = r.m.clone();
        let server = std::thread::spawn(move || {
            crate::manager::pipe::serve_stream(&core, Caller(DESKTOP.into()), s0)
        });
        let client = pai_core::client::pipe::PipeClient::new(s1);
        let rows = client.instances().expect("rows");
        let want = Some(("waiting".to_string(), B.to_string(), vec![A.to_string()]));
        assert_eq!(shown(&rows, A), want);
        assert_eq!(shown(&rows, B), want);
        assert_eq!(shown(&rows, D), None);
        drop(client);
        server.join().expect("the server").expect("a clean end");
    });
}

#[cfg(target_os = "linux")]
#[test]
fn gw10a_1_the_dbus_client_reads_switching() {
    use zbus::blocking::connection::Builder;
    isolated("gw10a_1_the_dbus_client_reads_switching", || {
        let _root = root();
        seed(&[(A, MARKED), (B, MARKED), (D, "")]);
        let r = rig(&[A]);
        r.round();
        r.sync(&[BIG]);
        let (s0, s1) = std::os::unix::net::UnixStream::pair().expect("socket pair");
        let iface = crate::manager::dbus::ManagerInterface::new(r.m.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(crate::manager::dbus::OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let connection = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(BOUND)
            .build()
            .expect("client connection");
        let _server = server.join().expect("server thread");
        let client = pai_core::client::dbus::DbusClient::new(connection);
        let rows = client.instances().expect("rows");
        // Phase, target and the stopped ids are three different texts.
        let want = Some(("waiting".to_string(), B.to_string(), vec![A.to_string()]));
        assert_eq!(shown(&rows, A), want);
        assert_eq!(shown(&rows, B), want);
        assert_eq!(shown(&rows, D), None);
    });
}

// ── GW6e: an upgrade of llama.cpp holds every switch ────────────────

fn real_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs()
}

/// Sets the switch clock 120 s behind the wall clock, so that once the stay has passed the two
/// agree and a file's age reads the same against either. Before the first use of the switcher.
fn on_wall_clock(r: &Rig) {
    r.clock.store(real_now() - 120, Ordering::SeqCst);
}

/// The package's record, last written at `modified` (seconds since the epoch).
fn upgrade_record(text: &str, modified: u64) {
    record_at(crate::paths::llama_upgrade_record(), text, modified);
}

fn record_at(path: std::path::PathBuf, text: &str, modified: u64) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the run folder");
    std::fs::write(&path, text).expect("the record");
    std::fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|f| f.set_modified(UNIX_EPOCH + Duration::from_secs(modified)))
        .expect("its time");
}

fn upgrade_under_way() {
    upgrade_record(&format!("llama.cpp@{A}.service\n"), real_now() - 60);
}

fn upgrade_done() {
    std::fs::remove_file(crate::paths::llama_upgrade_record()).expect("remove the record");
}

fn verdicts(answer: &Value) -> Vec<(String, String)> {
    answer["verdicts"]
        .as_array()
        .expect("verdicts")
        .iter()
        .map(|v| {
            let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            (text("profile"), text("verdict"))
        })
        .collect()
}

#[test]
fn gw6e_1_while_the_record_is_there_nothing_starts_or_stops_and_every_want_waits() {
    isolated(
        "gw6e_1_while_the_record_is_there_nothing_starts_or_stops_and_every_want_waits",
        || {
            let _root = root();
            seed(&[(A, MARKED), (B, MARKED), (D, "")]);
            let r = rig(&[A]);
            on_wall_clock(&r);
            r.round();
            r.advance(120);
            // The package writes an empty record when no instance was running.
            upgrade_record("", real_now() - 60);
            for _ in 0..3 {
                let answer = r.sync(&[SMALL, BIG]);
                assert_eq!(
                    verdicts(&answer),
                    [(SMALL, "wait"), (BIG, "wait")].map(|(p, v)| (p.to_string(), v.to_string())),
                    "{answer}"
                );
                assert_eq!(answer["closed"], json!([]), "{answer}");
                r.round();
            }
            assert_eq!(r.calls(), Vec::<String>::new());
            assert_eq!(r.switches(), Vec::<String>::new());
            r.m.start(&requester(DESKTOP), D)
                .expect("a person's Start is not held");
            assert_eq!(r.calls(), [format!("start {D}")]);
            upgrade_done();
            r.sync(&[BIG]);
            r.round();
            r.sync(&[BIG]);
            r.sync(&[BIG]);
            r.round();
            assert_eq!(
                r.calls(),
                [format!("start {D}"), format!("stop {A}")],
                "once the record is gone the want goes on"
            );
        },
    );
}

#[test]
fn gw6e_2_a_switch_under_way_asks_nothing_until_the_record_is_gone() {
    isolated(
        "gw6e_2_a_switch_under_way_asks_nothing_until_the_record_is_gone",
        || {
            let _root = root();
            let r = pair();
            on_wall_clock(&r);
            r.draining();
            let mut asked: Vec<String> = Vec::new();
            // Closing: the stop is not asked.
            upgrade_under_way();
            r.round();
            assert_eq!(r.calls(), asked, "closing");
            upgrade_done();
            r.round();
            asked.push(format!("stop {A}"));
            assert_eq!(r.calls(), asked);
            // Stopping: the package has the member down, the target is not started.
            r.set(A, UnitState::Inactive);
            upgrade_under_way();
            r.round();
            assert_eq!(r.calls(), asked, "stopping");
            upgrade_done();
            r.round();
            asked.push(format!("start {B}"));
            assert_eq!(r.calls(), asked);
            // Starting: a failed target is neither stopped nor the member restored.
            r.set(B, UnitState::Failed);
            upgrade_under_way();
            r.round();
            assert_eq!(r.calls(), asked, "starting");
            upgrade_done();
            r.round();
            asked.push(format!("stop {B}"));
            assert_eq!(r.calls(), asked, "the switch goes on where it was");
        },
    );
}

#[test]
fn gw6e_3_only_a_record_less_than_30_min_old_and_not_dated_ahead_holds() {
    isolated(
        "gw6e_3_only_a_record_less_than_30_min_old_and_not_dated_ahead_holds",
        || {
            // The record's time against now, in seconds, and whether it holds.
            for (offset, holds) in [(-29 * 60, true), (-30 * 60, false), (600, false)] {
                let _root = root();
                seed(&[(B, "GatewayStart = true\n")]);
                let r = rig(&[]);
                let now = real_now();
                r.clock.store(now, Ordering::SeqCst);
                upgrade_record("", now.checked_add_signed(offset).expect("a time"));
                r.sync(&[BIG]);
                r.round();
                let started = vec![format!("start {B}")];
                let want = if holds { Vec::new() } else { started };
                assert_eq!(r.calls(), want, "a record dated now{offset:+} s");
            }
        },
    );
}

#[test]
fn gw6e_4_the_record_is_looked_at_after_the_unit_states_are_read() {
    isolated(
        "gw6e_4_the_record_is_looked_at_after_the_unit_states_are_read",
        || {
            let _root = root();
            seed(&[(B, "GatewayStart = true\n")]);
            let r = rig(&[]);
            r.sync(&[BIG]);
            // The upgrade begins while the states are being read.
            r.m.service
                .on_status
                .set(Box::new(upgrade_under_way))
                .ok()
                .expect("one hook");
            r.round();
            assert!(
                crate::paths::llama_upgrade_record().exists(),
                "the round read the states"
            );
            assert_eq!(r.calls(), Vec::<String>::new());
        },
    );
}

/// The design names only the record's presence and time: a look that fails for another reason
/// than "not found" holds, as an unreadable record of the node does.
#[cfg(unix)]
#[test]
fn gw6e_5_a_record_that_cannot_be_looked_at_holds() {
    isolated("gw6e_5_a_record_that_cannot_be_looked_at_holds", || {
        let root = root();
        seed(&[(B, "GatewayStart = true\n")]);
        let r = rig(&[]);
        // A file where the folder belongs: the look fails with "not a directory".
        let run = root.path().join("run");
        std::fs::write(&run, "").expect("a file");
        r.sync(&[BIG]);
        r.round();
        assert_eq!(r.calls(), Vec::<String>::new());
        std::fs::remove_file(&run).expect("remove");
        r.sync(&[BIG]);
        r.round();
        assert_eq!(
            r.calls(),
            [format!("start {B}")],
            "the control: not found, it starts"
        );
    });
}

// ── S10f10: Strata's MSI replacing its files holds the switches ─────

/// Strata's record, last written `offset` seconds from now.
fn strata_upgrade(offset: i64) {
    let path = crate::paths::strata_upgrade_record().expect("a record under the redirect");
    let modified = real_now().checked_add_signed(offset).expect("a time");
    record_at(path, "", modified);
}

/// Strata installed, with the instance `C` serving `THIRD`, marked and in the group `llms`.
fn seed_strata(root: &std::path::Path) {
    let config = || crate::paths::engine_config_dir_of(Engine::Strata);
    write(
        config(),
        "instances.ini",
        &format!("[{C}]\nInstanceProfile = aaaa0003\nPort = 8590\nEngine = strata\n{MARKED}"),
    );
    write(
        config(),
        "instance-profiles.ini",
        &format!("[aaaa0003]\nServerProfile = {SERVER}\n[aaaa0003/swift]\nsame-as = {THIRD}\n"),
    );
    write(
        config(),
        "models.ini",
        &format!("[{THIRD}]\npack = /models/pack\nnative = /models/n.gguf\n"),
    );
    write(
        config(),
        &format!("server@{SERVER}.ini"),
        "[Server]\nBackend = hip\n",
    );
    let versions = pai_core::bff_cfg::versions_dir_of(Engine::Strata).expect("a folder");
    write(versions, "strata", "0.2.44\n");
    crate::tests::mark_strata_backend(&root.join("opt-strata").join("hip"));
}

#[test]
fn s10f10_only_a_fresh_strata_record_holds_the_start_of_a_strata_instance() {
    isolated(
        "s10f10_only_a_fresh_strata_record_holds_the_start_of_a_strata_instance",
        || {
            for (offset, holds) in [(-30 * 60, false), (600, false), (-29 * 60, true)] {
                let root = root();
                seed(&[]);
                seed_strata(root.path());
                let r = rig(&[]);
                strata_upgrade(offset);
                r.sync(&[THIRD]);
                r.round();
                let started = vec![format!("start {C}")];
                let want = if holds { Vec::new() } else { started };
                assert_eq!(r.calls(), want, "a record dated now{offset:+} s");
            }
        },
    );
}

/// A group may hold instances of both engines: the MSI has stopped Strata's and starts it again,
/// so llama.cpp's started meanwhile would leave both up.
#[test]
fn s10f10_a_strata_record_holds_a_llama_cpp_start_in_a_group_with_strata() {
    isolated(
        "s10f10_a_strata_record_holds_a_llama_cpp_start_in_a_group_with_strata",
        || {
            let root = root();
            seed(&[(B, MARKED)]);
            seed_strata(root.path());
            let r = rig(&[]);
            strata_upgrade(-60);
            r.sync(&[BIG]);
            r.round();
            assert_eq!(r.calls(), Vec::<String>::new());
        },
    );
}

// ── SW2: the figures of `gateway.ini` ───────────────────────────────

fn gateway_ini(lines: &str) {
    write(
        crate::paths::system_config_dir(),
        "gateway.ini",
        &format!("[Gateway]\n{lines}"),
    );
}

impl Rig {
    /// The `Retry-After` answered for a profile nothing serves.
    fn retry_after(&self) -> u64 {
        let answer = self.sync(&["ffffffff"]);
        answer["verdicts"][0]["retry_after"]
            .as_u64()
            .unwrap_or_else(|| panic!("a refusal: {answer}"))
    }
}

#[test]
fn sw2_each_line_of_gateway_ini_is_its_own_figure() {
    let text = "[Gateway]\nSwitchStay = 11\nSwitchIdle = 12\nSwitchCooling = 31\n\
                SwitchClose = 14\nSwitchStop = 415\nSwitchStart = 216\nSwitchWait = 17\n\
                SwitchHeld = 18\nSwitchRetryAfter = 19\n";
    let secs = Duration::from_secs;
    let expected = super::super::switcher::Figures {
        stay: secs(11),
        idle: secs(12),
        cooling: secs(31),
        close: secs(14),
        stop: secs(415),
        start: secs(216),
        retry_after: 19,
    };
    assert_eq!(super::figures_of(text), expected);
}

/// The last change is followed by a round and no report before it: the round reads the file.
#[test]
fn sw2_a_changed_stay_rules_the_next_round() {
    isolated("sw2_a_changed_stay_rules_the_next_round", || {
        let _root = root();
        let r = pair();
        gateway_ini("SwitchStay = 500\n");
        r.round();
        r.advance(200);
        r.sync(&[BIG]);
        r.round();
        assert_eq!(r.sync(&[BIG])["closed"], json!([]), "200 s of 500");
        gateway_ini("SwitchStay = 100\n");
        r.round();
        assert_eq!(r.sync(&[BIG])["closed"], json!([name(A)]), "200 s of 100");
    });
}

#[test]
fn sw2_the_verb_reads_the_file_and_without_one_the_defaults_hold() {
    isolated(
        "sw2_the_verb_reads_the_file_and_without_one_the_defaults_hold",
        || {
            let _root = root();
            let r = pair();
            assert_eq!(r.retry_after(), 30, "no file");
            gateway_ini("SwitchRetryAfter = 7\n");
            assert_eq!(r.retry_after(), 7, "the file, with no restart");
            std::fs::remove_file(crate::paths::system_config_dir().join("gateway.ini"))
                .expect("remove");
            assert_eq!(r.retry_after(), 30, "the file gone");
        },
    );
}

#[test]
fn sw2_a_refused_line_reads_as_its_own_default_and_leaves_the_others() {
    isolated(
        "sw2_a_refused_line_reads_as_its_own_default_and_leaves_the_others",
        || {
            let _root = root();
            let r = pair();
            for line in ["0", "3601", "soon"] {
                gateway_ini("SwitchRetryAfter = 7\n");
                assert_eq!(r.retry_after(), 7, "before {line}");
                gateway_ini(&format!("SwitchRetryAfter = {line}\n"));
                assert_eq!(r.retry_after(), 30, "{line}");
            }
            gateway_ini("SwitchStay = -1\nSwitchRetryAfter = 7\n");
            assert_eq!(r.retry_after(), 7, "a good line beside a refused one");
        },
    );
}

#[test]
fn sw2_an_unreadable_file_keeps_the_figures_it_had() {
    isolated("sw2_an_unreadable_file_keeps_the_figures_it_had", || {
        let _root = root();
        let r = pair();
        gateway_ini("SwitchRetryAfter = 7\n");
        assert_eq!(r.retry_after(), 7);
        let file = crate::paths::system_config_dir().join("gateway.ini");
        std::fs::remove_file(&file).expect("remove");
        std::fs::create_dir(&file).expect("a folder in its place");
        assert_eq!(r.retry_after(), 7, "as it had");
        r.round();
        assert_eq!(r.retry_after(), 7, "after a round too");
    });
}

// ── SW3: the gateway's figures in the answer ────────────────────────

#[test]
fn sw3_the_answer_gives_the_gateway_its_four_figures() {
    isolated("sw3_the_answer_gives_the_gateway_its_four_figures", || {
        let _root = root();
        let r = pair();
        let defaults = json!({"close": 5, "wait": 900, "held": 16, "retry_after": 30});
        assert_eq!(r.sync(&[])["hold"], defaults, "no gateway.ini");
        let file = |wait: u32| {
            write(
                crate::paths::system_config_dir(),
                "gateway.ini",
                &format!(
                    "[Gateway]\nSwitchClose = 12\nSwitchWait = {wait}\nSwitchHeld = 40\n\
                     SwitchRetryAfter = 45\n"
                ),
            )
        };
        file(1200);
        let set = json!({"close": 12, "wait": 1200, "held": 40, "retry_after": 45});
        assert_eq!(r.sync(&[])["hold"], set, "the file's lines");
        file(9);
        let refused = json!({"close": 12, "wait": 900, "held": 40, "retry_after": 45});
        assert_eq!(r.sync(&[])["hold"], refused, "a line past its range");
    });
}

// ── SW4: the age of each backend's last request ─────────────────────

fn with_idle(idle: Option<Value>) -> String {
    let mut text: Value = serde_json::from_str(&report("g", 0, &[], json!({}))).expect("a report");
    if let Some(idle) = idle {
        text["idle"] = idle;
    }
    text.to_string()
}

#[test]
fn sw4_the_report_gives_each_backends_idle_age() {
    let report = super::parse_report(&with_idle(Some(json!({A: 12, B: 0})))).expect("taken");
    let ages: Vec<(&str, u64)> = report.idle.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    assert_eq!(ages, [(A, 12), (B, 0)]);
}

#[test]
fn sw4_a_report_with_no_idle_is_taken() {
    let report = super::parse_report(&with_idle(None)).expect("an older gateway");
    assert!(report.idle.is_empty());
}

#[test]
fn sw4_a_nonsense_idle_is_refused_whole() {
    for bad in [
        json!([1]),
        json!("1"),
        json!({A: -1}),
        json!({A: "1"}),
        json!({A: 1.5}),
    ] {
        let report = super::parse_report(&with_idle(Some(bad.clone())));
        assert!(report.is_none(), "{bad} is refused");
    }
}
