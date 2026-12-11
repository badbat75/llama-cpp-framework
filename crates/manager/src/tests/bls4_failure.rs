//! BLs4 of "BLs: a start that fails at once is reported as failed" (ARCHITECTURE.md,
//! the BLs4 entry): the manager's `InstanceFailure`, the reason of a failed run
//! for a caller with `control`, read once per run, and the rows' `failure`.
//!
//! Names the tests assume, the contract for the coder:
//! - `Manager::instance_failure<W: AsRequester>(&self, who: &W, id: &str)
//!   -> Result<Option<FailureReason>, ManagerError>` (the stub in `service.rs`
//!   answers `Io(Unsupported)` until the coder writes it);
//! - the gate: `authorize_as(who, Action::Control)` before anything is read; an
//!   invalid id is `InvalidId`;
//! - only a unit whose state is `Failed` reads the journal (`failure`); any other
//!   state answers `None` and reads nothing;
//! - an `Err` from the service manager's `failure` reads as no reason (`Ok(None)`);
//! - a failed run's reason is cached per instance id, the last `(invocation,
//!   reason)` pair: `invocation` answers the run's `InvocationID`, so two polls
//!   of one run read the journal once and a new run reads its own;
//! - the rows carry no reason: `instances()` reads no unit, no run identity and
//!   no journal, and the reason travels only through `InstanceFailure`.
//!
//! The fakes are `service_tests::fakes` (`FakeService` with `reason`,
//! `reason_unreadable`, `invocation` and `failure_asks`). The row phase redirects
//! the data root, so it runs isolated (registered in `tests/mod.rs`).

use crate::manager::service::fakes::{Call, FakeAuthority, FakeGroup, FakeResolver, FakeService};
use crate::manager::service::{Action, Caller, Manager, ManagerError, UnitState};
use pai_core::unit_failure::FailureReason;
use std::sync::Mutex;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
const ID: &str = "1a2b3c4d";
const RUNNING: &str = "2b3c4d5e";
const PROFILE: &str = "3c4d5e6f";
const BIND_LINE: &str = "bind: address already in use";

fn line() -> FailureReason {
    FailureReason::Line(BIND_LINE.into())
}

fn mgr(service: FakeService, allow: bool) -> Mgr {
    Manager::new(service, FakeAuthority::new(allow), FakeResolver::lan())
        .with_group(FakeGroup::new())
}

/// A failed unit whose journal names `reason`, on run `run-1`.
fn failed(reason: Option<FailureReason>) -> FakeService {
    let mut service = FakeService::new();
    service.state = UnitState::Failed;
    service.reason = reason;
    service.invocation = Mutex::new(Some("run-1".into()));
    service
}

fn asks(m: &Mgr) -> Vec<String> {
    m.service().failure_asks.lock().unwrap().clone()
}

/// BLs4: a caller without `control` is refused, and the journal is not read.
#[test]
fn bls4_a_caller_without_control_is_refused_and_no_journal_is_read() {
    let m = mgr(failed(Some(line())), false);
    assert_eq!(
        m.instance_failure(&Caller(DESKTOP.into()), ID),
        Err(ManagerError::NotAuthorized)
    );
    assert_eq!(
        asks(&m),
        Vec::<String>::new(),
        "the refused caller reads nothing"
    );
    assert!(
        m.authority()
            .asked
            .lock()
            .unwrap()
            .iter()
            .any(|(_, action)| *action == Action::Control),
        "the gate asks for control"
    );
}

/// BLs4: an id the grammar refuses is `InvalidId`, before the service is asked.
#[test]
fn bls4_an_invalid_id_is_refused_before_anything_is_read() {
    let m = mgr(failed(Some(line())), true);
    assert_eq!(
        m.instance_failure(&Caller(DESKTOP.into()), "Default"),
        Err(ManagerError::InvalidId)
    );
    assert_eq!(asks(&m), Vec::<String>::new());
}

/// BLs4: a failed unit answers the reason its journal gave.
#[test]
fn bls4_a_failed_unit_answers_its_reason() {
    let m = mgr(failed(Some(line())), true);
    assert_eq!(
        m.instance_failure(&Caller(DESKTOP.into()), ID),
        Ok(Some(line()))
    );
}

/// BLs4: a journal that cannot be read is no reason, not an error of the read.
#[test]
fn bls4_an_unreadable_journal_answers_no_reason_not_an_error() {
    let mut service = failed(Some(line()));
    service.reason_unreadable = true;
    let m = mgr(service, true);
    assert_eq!(m.instance_failure(&Caller(DESKTOP.into()), ID), Ok(None));
}

/// BLs4: a unit that is not failed answers no reason, and its journal is not read.
#[test]
fn bls4_a_unit_that_is_not_failed_answers_none_and_reads_no_journal() {
    let mut service = FakeService::new();
    service.state = UnitState::Active;
    service.reason = Some(line());
    let m = mgr(service, true);
    assert_eq!(m.instance_failure(&Caller(DESKTOP.into()), ID), Ok(None));
    assert_eq!(asks(&m), Vec::<String>::new());
}

/// BLs4: two polls of one failed run read its journal once.
#[test]
fn bls4_two_polls_of_one_failed_run_read_the_journal_once() {
    let m = mgr(failed(Some(line())), true);
    let who = Caller(DESKTOP.into());
    assert_eq!(m.instance_failure(&who, ID), Ok(Some(line())));
    assert_eq!(m.instance_failure(&who, ID), Ok(Some(line())));
    assert_eq!(asks(&m).len(), 1, "one journal read for one run");
}

/// BLs4: a new run of the unit reads its own journal, not the cached one.
#[test]
fn bls4_a_new_run_reads_its_own_journal() {
    let m = mgr(failed(Some(line())), true);
    let who = Caller(DESKTOP.into());
    assert_eq!(m.instance_failure(&who, ID), Ok(Some(line())));
    *m.service().invocation.lock().unwrap() = Some("run-2".into());
    assert_eq!(m.instance_failure(&who, ID), Ok(Some(line())));
    assert_eq!(asks(&m).len(), 2, "a second run is read again");
}

/// BLs4: the list is answered to any caller, so `instances()` reads no unit, no run
/// identity and no journal, and a failed row carries no reason: the reason travels
/// only through the gated `InstanceFailure`. Isolated: the rows read the record of
/// the data root.
pub(crate) fn bls4_the_list_reads_no_unit_no_run_and_no_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let engine = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&engine).expect("engine config dir");
    std::fs::write(
        engine.join(format!("server@{PROFILE}.ini")),
        "[Server]\nHostname = 127.0.0.1\nPort = 8595\n",
    )
    .expect("server profile");
    std::fs::write(
        engine.join("instances.ini"),
        format!(
            "[{ID}]\nInstanceProfile = {PROFILE}\nPort = 23630\n\
             [{RUNNING}]\nInstanceProfile = {PROFILE}\nPort = 23631\n"
        ),
    )
    .expect("instances.ini");
    let mut service = failed(Some(line()));
    service.running = vec![RUNNING.into()];
    let m = mgr(service, true);
    let rows = m.instances();
    assert_eq!(
        rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
        vec![ID, RUNNING],
        "the rows are answered"
    );
    assert_eq!(asks(&m), Vec::<String>::new(), "no journal is read");
    assert_eq!(
        m.service().invocation_asks.lock().unwrap().clone(),
        Vec::<String>::new(),
        "no run identity is read"
    );
    assert!(
        !m.service()
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| matches!(call, Call::Status(_))),
        "no unit is read"
    );
}
