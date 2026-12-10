//! NS7a of "Settings for PAI's own components" (ARCHITECTURE.md, step 13f,
//! slice NS7 in the numbered list): the manager's `SetGatewayEnabled`, the
//! gateway's unit switched on and off.
//!
//! Names the tests assume, the contract for the coder:
//! - `Manager::set_gateway_enabled<W: AsRequester>(&self, who: &W, on: bool)
//!   -> Result<(), ManagerError>` (the stub in `service.rs` answers
//!   `Io(Unsupported)` until the coder writes it);
//! - the seam `ComponentControl` gains one method per step: `reset_failed`,
//!   `enable`, `disable`, `start`, `stop` (per component) and `reload` (the
//!   manager's). The NS2 `set_enabled` is not the seam this verb calls;
//! - `on`: `state` first (`None` is `gateway-not-installed`), then
//!   `reset_failed`, `enable`, `reload`, `start`; `off`: `state`, then `stop`,
//!   `disable`, `reload`. A failing step ends the sequence;
//! - a refusal (a non-member, the gateway's own account) calls nothing, `state`
//!   included, and writes the action record `outcome=refused`;
//! - every call, done or refused, is one action record
//!   `action="set_gateway_enabled"`.
//!
//! Plain tests: nothing here reads or writes the data root.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{
    ActionLog, Caller, Component, ComponentControl, Manager, ManagerError, ServiceError, UnitState,
};
use std::sync::{Arc, Mutex};

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const DESKTOP: &str = ":1.42";
const GATEWAY: &str = ":1.77";

/// The gateway's unit in the fake: every seam call is recorded in order, and
/// `failing` names the one step that answers an error. `unit` is `None` for a
/// unit the service manager does not have.
#[derive(Clone)]
struct FakeGateway {
    unit: Option<UnitState>,
    failing: Option<&'static str>,
    calls: Arc<Mutex<Vec<String>>>,
}

impl FakeGateway {
    fn installed() -> Self {
        Self {
            unit: Some(UnitState::Inactive),
            failing: None,
            calls: Arc::default(),
        }
    }
    fn not_installed() -> Self {
        Self {
            unit: None,
            ..Self::installed()
        }
    }
    fn failing(step: &'static str) -> Self {
        Self {
            failing: Some(step),
            ..Self::installed()
        }
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("calls").clone()
    }
    fn note(&self, step: &str, line: String) -> Result<(), ServiceError> {
        self.calls.lock().expect("calls").push(line);
        if self.failing == Some(step) {
            return Err(ServiceError("refused by the fake".into()));
        }
        Ok(())
    }
}

impl ComponentControl for FakeGateway {
    fn restart(&self, c: Component) -> Result<(), ServiceError> {
        self.note("restart", format!("restart {c:?}"))
    }
    fn try_restart(&self, c: Component) -> Result<(), ServiceError> {
        self.note("try_restart", format!("try_restart {c:?}"))
    }
    fn state(&self, c: Component) -> Result<Option<UnitState>, ServiceError> {
        self.note("state", format!("state {c:?}"))?;
        Ok(self.unit)
    }
    fn enabled(&self, c: Component) -> Result<bool, ServiceError> {
        self.note("enabled", format!("enabled {c:?}"))?;
        Ok(true)
    }
    fn set_enabled(&self, c: Component, on: bool) -> Result<(), ServiceError> {
        self.note("set_enabled", format!("set_enabled {c:?} {on}"))
    }
    fn reset_failed(&self, c: Component) -> Result<(), ServiceError> {
        self.note("reset_failed", format!("reset_failed {c:?}"))
    }
    fn enable(&self, c: Component) -> Result<(), ServiceError> {
        self.note("enable", format!("enable {c:?}"))
    }
    fn disable(&self, c: Component) -> Result<(), ServiceError> {
        self.note("disable", format!("disable {c:?}"))
    }
    fn start(&self, c: Component) -> Result<(), ServiceError> {
        self.note("start", format!("start {c:?}"))
    }
    fn stop(&self, c: Component) -> Result<(), ServiceError> {
        self.note("stop", format!("stop {c:?}"))
    }
    fn reload(&self) -> Result<(), ServiceError> {
        self.note("reload", "reload".into())
    }
}

/// The action record's sink: the lines in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl ActionLog for Log {
    fn record(&self, line: &str) {
        self.0.lock().expect("log").push(line.to_string());
    }
}

fn mgr(authority: FakeAuthority, gateway: FakeGateway, log: Log) -> Mgr {
    Manager::new(FakeService::new(), authority, FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
        .with_components(gateway)
        .with_log(log)
}

fn desktop() -> Caller {
    Caller(DESKTOP.into())
}

/// The steps that change the unit: every call but the `state` read.
fn steps(calls: &[String]) -> Vec<String> {
    calls
        .iter()
        .filter(|line| !line.starts_with("state"))
        .cloned()
        .collect()
}

fn is_refused_with(answer: &Result<(), ManagerError>, key: &str) -> bool {
    matches!(answer, Err(ManagerError::Invalid(r)) if r.key == key)
}

/// 1: `on` resets the failed state, enables the unit, reloads the manager and
/// starts the gateway, in that order.
#[test]
fn ns7a_1_on_resets_enables_reloads_then_starts_the_gateway() {
    let gateway = FakeGateway::installed();
    let m = mgr(FakeAuthority::new(true), gateway.clone(), Log::default());
    let answer = m.set_gateway_enabled(&desktop(), true);
    assert!(
        matches!(answer, Ok(())),
        "NS7a 1: on is answered ok, got {answer:?}"
    );
    assert_eq!(
        steps(&gateway.calls()),
        [
            "reset_failed Gateway",
            "enable Gateway",
            "reload",
            "start Gateway"
        ],
        "NS7a 1: on runs reset-failed, enable, reload, start in that order"
    );
}

/// 2: `off` stops the gateway, disables the unit and reloads the manager, in
/// that order.
#[test]
fn ns7a_2_off_stops_disables_then_reloads() {
    let gateway = FakeGateway::installed();
    let m = mgr(FakeAuthority::new(true), gateway.clone(), Log::default());
    let answer = m.set_gateway_enabled(&desktop(), false);
    assert!(
        matches!(answer, Ok(())),
        "NS7a 2: off is answered ok, got {answer:?}"
    );
    assert_eq!(
        steps(&gateway.calls()),
        ["stop Gateway", "disable Gateway", "reload"],
        "NS7a 2: off runs stop, disable, reload in that order"
    );
}

/// 3: a unit the service manager does not have (`not-found`) is
/// `gateway-not-installed` for both directions, and no step runs.
#[test]
fn ns7a_3_a_unit_the_service_manager_does_not_have_is_gateway_not_installed() {
    for on in [true, false] {
        let gateway = FakeGateway::not_installed();
        let m = mgr(FakeAuthority::new(true), gateway.clone(), Log::default());
        let answer = m.set_gateway_enabled(&desktop(), on);
        assert!(
            is_refused_with(&answer, "gateway-not-installed"),
            "NS7a 3 (on {on}): not-found is gateway-not-installed, got {answer:?}"
        );
        assert!(
            steps(&gateway.calls()).is_empty(),
            "NS7a 3 (on {on}): no step runs, got {:?}",
            gateway.calls()
        );
    }
}

/// 4: a caller outside `pai` is refused for both directions, before any call.
#[test]
fn ns7a_4_a_non_member_is_refused_and_no_unit_is_called() {
    for on in [true, false] {
        let gateway = FakeGateway::installed();
        let m = mgr(FakeAuthority::new(false), gateway.clone(), Log::default());
        let answer = m.set_gateway_enabled(&desktop(), on);
        assert!(
            matches!(answer, Err(ManagerError::NotAuthorized)),
            "NS7a 4 (on {on}): a non-member is NotAuthorized, got {answer:?}"
        );
        assert!(
            gateway.calls().is_empty(),
            "NS7a 4 (on {on}): nothing called, got {:?}",
            gateway.calls()
        );
    }
}

/// 5: the gateway's own account is refused even when the authority would let
/// it through, for both directions, before any call.
#[test]
fn ns7a_5_the_gateway_account_is_refused_and_no_unit_is_called() {
    for on in [true, false] {
        let authority = FakeAuthority::new(true).gateway(&Caller(GATEWAY.into()));
        let gateway = FakeGateway::installed();
        let m = mgr(authority, gateway.clone(), Log::default());
        let answer = m.set_gateway_enabled(&Caller(GATEWAY.into()), on);
        assert!(
            matches!(answer, Err(ManagerError::NotAuthorized)),
            "NS7a 5 (on {on}): the gateway's account is NotAuthorized, got {answer:?}"
        );
        assert!(
            gateway.calls().is_empty(),
            "NS7a 5 (on {on}): nothing called, got {:?}",
            gateway.calls()
        );
    }
}

/// 6: a step that fails ends the sequence: `on` whose `enable` is refused
/// never starts the gateway, and the refusal is the service manager's.
#[test]
fn ns7a_6_a_failing_step_ends_the_on_sequence() {
    let gateway = FakeGateway::failing("enable");
    let m = mgr(FakeAuthority::new(true), gateway.clone(), Log::default());
    let answer = m.set_gateway_enabled(&desktop(), true);
    assert!(
        matches!(answer, Err(ManagerError::Service(_))),
        "NS7a 6: a refused enable is the service manager's error, got {answer:?}"
    );
    assert_eq!(
        steps(&gateway.calls()),
        ["reset_failed Gateway", "enable Gateway"],
        "NS7a 6: reload and start do not run after a refused enable"
    );
}

/// 7: every call is one action record, `set_gateway_enabled`: `outcome=ok`
/// when it is done, `outcome=refused` when a non-member asked.
#[test]
fn ns7a_7_each_call_is_one_action_record() {
    let log = Log::default();
    let m = mgr(
        FakeAuthority::new(true),
        FakeGateway::installed(),
        log.clone(),
    );
    assert!(matches!(m.set_gateway_enabled(&desktop(), true), Ok(())));
    let lines = log.0.lock().expect("log").clone();
    assert_eq!(
        lines.len(),
        1,
        "NS7a 7: one record for one call, got {lines:?}"
    );
    assert!(
        lines[0].contains("action=\"set_gateway_enabled\"") && lines[0].contains("outcome=ok"),
        "NS7a 7: the done call's record, got {lines:?}"
    );

    let refused_log = Log::default();
    let m = mgr(
        FakeAuthority::new(false),
        FakeGateway::installed(),
        refused_log.clone(),
    );
    assert!(matches!(
        m.set_gateway_enabled(&desktop(), false),
        Err(ManagerError::NotAuthorized)
    ));
    let lines = refused_log.0.lock().expect("log").clone();
    assert_eq!(
        lines.len(),
        1,
        "NS7a 7: one record for a refusal, got {lines:?}"
    );
    assert!(
        lines[0].contains("action=\"set_gateway_enabled\"") && lines[0].contains("outcome=refused"),
        "NS7a 7: the refused call's record, got {lines:?}"
    );
}
