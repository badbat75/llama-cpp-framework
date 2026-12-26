//! [`ScmService`]: the core's [`ServiceControl`] over the Service Control
//! Manager, each instance the service `llama.cpp_<id>` or `strata_<id>` ([`service_spec`]).
//! The decisions are the OS-neutral functions of the parent module; this is
//! only the Win32 calls.

use super::{
    boot_enabled_of, boot_record, boot_remembered, boot_start_type, engine_scm_error, forget_boot,
    image_path, instance_state, ready_strata_instance, restart_failure_line, restart_stop_wait,
    scm_error, scm_wide_error, service_name, service_plan, service_spec, start_failure,
    status_failure, stop_already_under_way, stop_failure, unit_state, RestartGate, ServiceSpec,
    StrataSteps, SyncFailure,
};
use crate::manager::service::{ActionLog, NoActionLog, ServiceControl, ServiceError, UnitState};
use pai_core::engine::Engine;
use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{LookupAccountNameW, SID_NAME_USE};
use windows_sys::Win32::Storage::FileSystem::DELETE;
use windows_sys::Win32::System::Services::{
    ChangeServiceConfig2W, ChangeServiceConfigW, CloseServiceHandle, ControlService,
    CreateServiceW, DeleteService, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
    QueryServiceConfigW, QueryServiceStatus, StartServiceW, ENUM_SERVICE_STATUS_PROCESSW,
    QUERY_SERVICE_CONFIGW, SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_CONNECT,
    SC_MANAGER_CREATE_SERVICE, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_CHANGE_CONFIG,
    SERVICE_CONFIG_PRESHUTDOWN_INFO, SERVICE_CONTROL_STOP, SERVICE_ERROR_NORMAL, SERVICE_NO_CHANGE,
    SERVICE_PRESHUTDOWN_INFO, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_RUNNING,
    SERVICE_START, SERVICE_STATE_ALL, SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32,
};

/// `ERROR_SERVICE_DOES_NOT_EXIST`: open the service to create it.
const NO_SERVICE: u32 = 1060;
/// `ERROR_SERVICE_MARKED_FOR_DELETE`: the service is already going away, and
/// is gone once the last handle to it closes.
const MARKED_FOR_DELETE: u32 = 1072;
/// `ERROR_INVALID_PARAMETER`: an id the core should have refused.
const INVALID: u32 = 87;
/// `ERROR_SERVICE_REQUEST_TIMEOUT`: a restart whose stop never ended.
const TIMEOUT: u32 = 1053;
/// `ERROR_SERVICE_ALREADY_RUNNING`: the service already runs.
const ALREADY_RUNNING: u32 = 1056;
/// `ERROR_SERVICE_NOT_ACTIVE`: the service is not running, and a stop of it
/// has nothing to stop.
const NOT_ACTIVE: u32 = 1062;
/// How long a component's restart waits for its service to stop before the
/// restart fails and the service is left as it is (ARCHITECTURE.md, NS5).
const COMPONENT_STOP_WAIT: Duration = Duration::from_secs(30);

/// The SCM, its instance services run by `exe` (`pai-manager.exe`).
#[derive(Clone)]
pub struct ScmService {
    exe: PathBuf,
    /// The log of who acted, shared with the manager (`Arc`, so a restart's
    /// delayed start owns a handle to it across its thread).
    log: Arc<dyn ActionLog + Send + Sync>,
    /// The restarts asked, shared by every clone (`Arc`, so the thread of a
    /// delayed start asks the same generations the manager's calls raise):
    /// a stop of an instance is not undone by that instance's restart that
    /// is still waiting to start it again.
    gate: Arc<RestartGate>,
}

impl ScmService {
    pub fn new(exe: PathBuf) -> Self {
        Self {
            exe,
            log: Arc::new(NoActionLog),
            gate: Arc::new(RestartGate::default()),
        }
    }

    /// The log of who acted to record on: a restart's delayed start, running
    /// after its call was answered, has no request to render a record from,
    /// so it writes the one line of its failure here.
    pub fn with_log(mut self, log: Arc<dyn ActionLog + Send + Sync>) -> Self {
        self.log = log;
        self
    }

    /// Match the services of `engine` to its `instances` (the ids on disk):
    /// create the missing ones, apply the spec again to the others, stop and
    /// delete its own that have no instance. A Strata instance's state folder
    /// is made or secured again with its service. The failures: the SCM
    /// itself, or an instance's service by its id.
    pub fn sync(&self, engine: Engine, instances: &[String]) -> Vec<SyncFailure> {
        let access = SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE | SC_MANAGER_ENUMERATE_SERVICE;
        let scm = match open_scm(access) {
            Ok(scm) => scm,
            Err(code) => return vec![SyncFailure::Scm(scm_wide_error(code))],
        };
        let services = match service_names(&scm) {
            Ok(names) => names,
            Err(code) => return vec![SyncFailure::Scm(scm_wide_error(code))],
        };
        let plan = service_plan(engine, instances, &services);
        let mut failures = Vec::new();
        for id in &plan.create {
            let made = match engine {
                Engine::LlamaCpp => self.spec(engine, id).and_then(|spec| {
                    create(&scm, &spec, SERVICE_QUERY_STATUS)
                        .map(drop)
                        .map_err(|c| scm_error(id, c))
                }),
                Engine::Strata => self.ready(&scm, id),
            };
            if let Err(e) = made {
                failures.push(SyncFailure::Instance(id.clone(), e));
            }
        }
        for id in &plan.keep {
            let mut kept = self.spec(engine, id).and_then(|spec| {
                open_service(&scm, &spec.name, SERVICE_CHANGE_CONFIG)
                    .and_then(|service| reconfigure(&service, &spec))
                    .map_err(|c| engine_scm_error(engine, id, c))
            });
            if engine == Engine::Strata {
                kept = kept.and_then(|()| self.ready(&scm, id));
            }
            if let Err(e) = kept {
                failures.push(SyncFailure::Instance(id.clone(), e));
            }
        }
        for id in &plan.delete {
            let _ = self.stop(engine, id);
            let deleted = service_name(engine, id)
                .ok_or(INVALID)
                .and_then(|name| open_service(&scm, &name, DELETE))
                .and_then(|service| ok(unsafe { DeleteService(service.0) }));
            if let Err(code) = deleted {
                failures.push(SyncFailure::Instance(
                    id.clone(),
                    engine_scm_error(engine, id, code),
                ));
            }
        }
        failures
    }

    /// Record the instance services that start with the system, for the
    /// manager that creates them again ([`boot_record`]); every failure.
    pub fn remember_boot(&self) -> Result<(), Vec<ServiceError>> {
        let services = open_scm(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE)
            .and_then(|scm| service_names(&scm))
            .map_err(|code| vec![scm_wide_error(code)])?;
        let mut instances = Vec::new();
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            let ours = service_plan(engine, &[], &services).delete;
            instances.extend(ours.into_iter().map(|id| (engine, id)));
        }
        // The record is in the engine's root, the second.
        let root =
            pai_core::paths::machine_data_dir().map(|data| super::machine_roots(&data).remove(1));
        super::remember_boot_on(
            root.as_ref(),
            &mut super::folders::read_machine_folder,
            &boot_record(),
            &instances,
            |engine, id| self.boot_enabled(engine, id),
        )
    }

    /// Ask the SCM to stop the instance's service.
    fn ask_stop(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        let name = service_name(engine, id).ok_or_else(|| engine_scm_error(engine, id, INVALID))?;
        let stopped = open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, &name, SERVICE_STOP))
            .and_then(|service| {
                let mut status = SERVICE_STATUS::default();
                // SAFETY: a valid service handle and status out-parameter.
                ok(unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) })
            });
        match stopped {
            Ok(()) => Ok(()),
            // A second stop while the first is under way is not a failure.
            Err(code)
                if self
                    .query(&name)
                    .is_ok_and(|s| stop_already_under_way(code, s.dwCurrentState)) =>
            {
                Ok(())
            }
            Err(code) => stop_failure(id, code).map_err(|_| engine_scm_error(engine, id, code)),
        }
    }

    /// The `SERVICE_STATUS` of the service `name`.
    fn query(&self, name: &str) -> Result<SERVICE_STATUS, u32> {
        open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, name, SERVICE_QUERY_STATUS))
            .and_then(|service| {
                let mut status = SERVICE_STATUS::default();
                // SAFETY: a valid service handle and status out-parameter.
                ok(unsafe { QueryServiceStatus(service.0, &mut status) }).map(|()| status)
            })
    }

    fn spec(&self, engine: Engine, id: &str) -> Result<ServiceSpec, ServiceError> {
        service_spec(engine, id, &self.exe).ok_or_else(|| engine_scm_error(engine, id, INVALID))
    }

    /// Strata's service of instance `id` and its state folder.
    fn ready(&self, scm: &Handle, id: &str) -> Result<(), ServiceError> {
        let spec = self.spec(Engine::Strata, id)?;
        let state = pai_core::paths::instance_state_of(Engine::Strata, id)
            .ok_or_else(|| engine_scm_error(Engine::Strata, id, INVALID))?;
        ready_strata_instance(&spec, &state, &mut Steps { scm, id })
    }
}

/// The SCM and the folders, for [`ready_strata_instance`].
struct Steps<'a> {
    scm: &'a Handle,
    id: &'a str,
}

impl StrataSteps for Steps<'_> {
    fn create_service(&mut self, spec: &ServiceSpec) -> Result<(), ServiceError> {
        match open_service(self.scm, &spec.name, SERVICE_QUERY_STATUS) {
            Err(NO_SERVICE) => create(self.scm, spec, SERVICE_QUERY_STATUS),
            opened => opened,
        }
        .map(drop)
        .map_err(|c| engine_scm_error(Engine::Strata, self.id, c))
    }

    fn account_sid(&mut self, account: &str) -> Result<String, ServiceError> {
        account_sid(account).map_err(|c| engine_scm_error(Engine::Strata, self.id, c))
    }

    fn secure_folder(&mut self, path: &Path, sddl: &str) -> Result<(), ServiceError> {
        super::folders::secure_instance_folder(path, sddl)
            .map_err(|e| ServiceError(format!("{}: {e}", path.display())))
    }
}

/// The SID of `account` as its string (`LookupAccountNameW`).
fn account_sid(account: &str) -> Result<String, u32> {
    let name = wide(account);
    // A SID is at most 68 bytes; u32s for its alignment.
    let mut sid = [0u32; 17];
    let mut domain = [0u16; 256];
    let mut sid_len = std::mem::size_of_val(&sid) as u32;
    let mut domain_len = domain.len() as u32;
    let mut kind: SID_NAME_USE = 0;
    // SAFETY: a NUL-terminated name; each buffer has the length given.
    ok(unsafe {
        LookupAccountNameW(
            null(),
            name.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut sid_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut kind,
        )
    })?;
    let mut text = null_mut();
    // SAFETY: the SID the call above wrote; `text` is allocated, freed below.
    ok(unsafe { ConvertSidToStringSidW(sid.as_mut_ptr().cast(), &mut text) })?;
    // SAFETY: a NUL-terminated string, read before it is freed.
    let out = unsafe { from_wide(text) };
    // SAFETY: allocated by the conversion, freed once.
    unsafe { LocalFree(text.cast()) };
    Ok(out)
}

impl ServiceControl for ScmService {
    /// Start the service, created first when it does not exist yet.
    fn start(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        let spec = self.spec(engine, id)?;
        let scm = open_scm(SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)
            .map_err(|c| engine_scm_error(engine, id, c))?;
        if engine == Engine::Strata {
            self.ready(&scm, id)?;
        }
        let access = SERVICE_START | SERVICE_QUERY_STATUS | SERVICE_CHANGE_CONFIG;
        let service = match open_service(&scm, &spec.name, access) {
            Err(NO_SERVICE) => create(&scm, &spec, access),
            opened => opened,
        }
        .map_err(|c| engine_scm_error(engine, id, c))?;
        // The window of a service created before it existed (an install of an
        // older build, or a create that could not set it) is the SCM's short
        // default: the start is what the caller asked for, the window belongs
        // to the reboot path, so a service that cannot carry it is started.
        let _ = set_preshutdown_timeout(&service, spec.preshutdown_timeout_ms);
        // SAFETY: a valid service handle, no arguments.
        match ok(unsafe { StartServiceW(service.0, 0, null()) }) {
            Ok(()) => Ok(()),
            Err(code) => start_failure(id, code).map_err(|_| engine_scm_error(engine, id, code)),
        }
    }

    fn stop(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        // The generation goes up before the stop is asked of the SCM: the
        // thread of a delayed start starts the service as soon as its status
        // is no longer active, so a generation raised once the stop returns
        // can arrive after that start.
        self.gate.cancel(id);
        self.ask_stop(engine, id)
    }

    /// Stop, answer once the stop is accepted, then start the service again
    /// from a thread: the stop saves the slot snapshots first, so it can
    /// outlast every caller's limit (ARCHITECTURE.md, "Budget"). A start that
    /// never happens is recorded on the log of who acted, as the manager
    /// records the calls it answers.
    ///
    /// The start is the gate's: the restart is pending there from before its
    /// stop is asked until the delayed start has been asked, was cancelled or
    /// timed out, so the instance reads activating throughout. It starts only
    /// while its generation is still the current one: a Stop of the instance,
    /// or a newer Restart, asked while this thread waits stands, and the
    /// delayed start it makes stale starts nothing and records nothing, the
    /// caller's own record already says what was asked.
    fn restart(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        let name = service_name(engine, id).ok_or_else(|| engine_scm_error(engine, id, INVALID))?;
        let generation = self.gate.begin(id);
        // Not the public stop, which cancels.
        if let Err(e) = self.ask_stop(engine, id) {
            self.gate.finish(id, generation);
            return Err(e);
        }
        let (id, scm) = (id.to_string(), self.clone());
        std::thread::spawn(move || {
            let deadline = Instant::now() + restart_stop_wait(engine);
            // The SCM's own state: the instance's reads activating while this
            // restart is pending.
            while matches!(
                scm.query(&name).map(|s| unit_state(
                    s.dwCurrentState,
                    s.dwWin32ExitCode,
                    s.dwServiceSpecificExitCode
                )),
                Ok(UnitState::Active) | Ok(UnitState::Activating) | Ok(UnitState::Deactivating)
            ) {
                if Instant::now() >= deadline {
                    let failed = engine_scm_error(engine, &id, TIMEOUT);
                    scm.log.record(&restart_failure_line(&id, &failed.0));
                    scm.gate.finish(&id, generation);
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            if scm.gate.is_current(&id, generation) {
                if let Err(e) = scm.start(engine, &id) {
                    scm.log.record(&restart_failure_line(&id, &e.0));
                }
            }
            scm.gate.finish(&id, generation);
        });
        Ok(())
    }

    /// Take the service away. `DeleteService` marks it: the SCM removes it once
    /// the last handle closes and no process runs it, so a service already
    /// marked is as good as gone, and one that never existed has nothing to
    /// take away. The delayed start of a restart is cancelled first, so a start
    /// waiting on a stop cannot bring the service back after it.
    fn remove(&self, engine: Engine, id: &str) -> Result<(), ServiceError> {
        let name = service_name(engine, id).ok_or_else(|| engine_scm_error(engine, id, INVALID))?;
        self.gate.cancel(id);
        let deleted = open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, &name, DELETE))
            .and_then(|service| ok(unsafe { DeleteService(service.0) }));
        match deleted {
            Ok(()) | Err(NO_SERVICE) | Err(MARKED_FOR_DELETE) => Ok(()),
            Err(code) => Err(engine_scm_error(engine, id, code)),
        }
    }

    /// KF2: Strata only, and a folder that is not there is not made.
    fn open_state(&self, engine: Engine, _id: &str, state: &Path) -> Result<(), ServiceError> {
        if engine != Engine::Strata || !state.is_dir() {
            return Ok(());
        }
        super::folders::open_closed_folder(state, super::STRATA_OPENING_SDDL)
            .map_err(|e| ServiceError(format!("{}: {e}", state.display())))
    }

    fn status(&self, engine: Engine, id: &str) -> Result<UnitState, ServiceError> {
        let name = service_name(engine, id).ok_or_else(|| engine_scm_error(engine, id, INVALID))?;
        // Read on both sides of the query, so a restart that begins or ends
        // around it is not read as a stopped instance.
        let pending = self.gate.is_pending(id);
        match self.query(&name) {
            Ok(s) => Ok(instance_state(
                s.dwCurrentState,
                s.dwControlsAccepted,
                s.dwWin32ExitCode,
                s.dwServiceSpecificExitCode,
                pending || self.gate.is_pending(id),
            )),
            Err(code) => status_failure(id, code).map_err(|_| engine_scm_error(engine, id, code)),
        }
    }

    /// The start type is automatic; a service not created yet starts
    /// nothing at boot.
    fn boot_enabled(&self, engine: Engine, id: &str) -> Result<bool, ServiceError> {
        let name = service_name(engine, id).ok_or_else(|| engine_scm_error(engine, id, INVALID))?;
        let queried = open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, &name, SERVICE_QUERY_CONFIG))
            .and_then(|service| start_type(&service));
        match queried {
            Ok(start_type) => Ok(boot_enabled_of(start_type)),
            Err(NO_SERVICE) => Ok(false),
            Err(code) => Err(engine_scm_error(engine, id, code)),
        }
    }

    /// Set the start type alone, the service created first when it does
    /// not exist yet.
    fn set_boot_enabled(
        &self,
        engine: Engine,
        id: &str,
        enabled: bool,
    ) -> Result<(), ServiceError> {
        let spec = self.spec(engine, id)?;
        let scm = open_scm(SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)
            .map_err(|c| engine_scm_error(engine, id, c))?;
        if engine == Engine::Strata {
            self.ready(&scm, id)?;
        }
        let service = match open_service(&scm, &spec.name, SERVICE_CHANGE_CONFIG) {
            Err(NO_SERVICE) => create(&scm, &spec, SERVICE_CHANGE_CONFIG),
            opened => opened,
        }
        .map_err(|c| engine_scm_error(engine, id, c))?;
        change_start_type(&service, enabled).map_err(|c| engine_scm_error(engine, id, c))
    }
}

/// The service's start type, automatic or on demand, and nothing else of it.
fn change_start_type(service: &Handle, automatic: bool) -> Result<(), u32> {
    // SAFETY: a valid service handle; every other setting unchanged.
    ok(unsafe {
        ChangeServiceConfigW(
            service.0,
            SERVICE_NO_CHANGE,
            boot_start_type(automatic),
            SERVICE_NO_CHANGE,
            null(),
            null(),
            null_mut(),
            null(),
            null(),
            null(),
            null(),
        )
    })
}

/// An SCM handle, closed when dropped.
struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle this module opened, closed once.
        unsafe { CloseServiceHandle(self.0) };
    }
}

/// The framework's own services over the SCM: the reads and the restart.
pub struct ScmComponents;

fn component_service(component: crate::manager::service::Component) -> &'static str {
    use crate::manager::service::Component;
    match component {
        Component::Bff => pai_core::bff_cfg::SERVICE_NAME,
        Component::Gateway => pai_core::gateway_cfg::SERVICE_NAME,
    }
}

fn component_error(name: &str, code: u32) -> ServiceError {
    ServiceError(format!("{name}: {}", super::scm_wide_error(code).0))
}

impl ScmComponents {
    /// `ControlService(SERVICE_CONTROL_STOP)` on `name`, as
    /// [`ScmService::stop`] asks it of an instance: the call answers once
    /// the SCM has accepted the stop, not once the service has stopped. A
    /// service not running has nothing to stop; one the SCM does not have
    /// is the failure, there being no create path here.
    pub(super) fn stop(&self, name: &str) -> Result<(), ServiceError> {
        let stopped = open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, name, SERVICE_STOP))
            .and_then(|service| {
                let mut status = SERVICE_STATUS::default();
                // SAFETY: a valid service handle and status out-parameter.
                ok(unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) })
            });
        match stopped {
            Ok(()) | Err(NOT_ACTIVE) => Ok(()),
            Err(code) => Err(component_error(name, code)),
        }
    }

    /// The service's `dwCurrentState` as the SCM reports it, `None` for a
    /// service the SCM does not have.
    fn current_state(&self, name: &str) -> Result<Option<u32>, ServiceError> {
        let queried = open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, name, SERVICE_QUERY_STATUS))
            .and_then(|service| {
                let mut status = SERVICE_STATUS::default();
                // SAFETY: a valid service handle and status out-parameter.
                ok(unsafe { QueryServiceStatus(service.0, &mut status) }).map(|()| status)
            });
        match queried {
            Ok(s) => Ok(Some(s.dwCurrentState)),
            Err(NO_SERVICE) => Ok(None),
            Err(code) => Err(component_error(name, code)),
        }
    }

    /// Poll the status until the service reads `SERVICE_STOPPED`, within
    /// [`COMPONENT_STOP_WAIT`]: a stop past the bound is the restart's
    /// failure, and the service is left as it is, never killed.
    fn wait_stopped(&self, name: &str) -> Result<(), ServiceError> {
        let deadline = Instant::now() + COMPONENT_STOP_WAIT;
        while !matches!(self.current_state(name)?, Some(SERVICE_STOPPED)) {
            if Instant::now() >= deadline {
                return Err(component_error(name, TIMEOUT));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Ok(())
    }

    /// The state of the service `name`, `None` for one the SCM does not have.
    pub(super) fn state_of(&self, name: &str) -> Result<Option<UnitState>, ServiceError> {
        let queried = open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, name, SERVICE_QUERY_STATUS))
            .and_then(|service| {
                let mut status = SERVICE_STATUS::default();
                // SAFETY: a valid service handle and status out-parameter.
                ok(unsafe { QueryServiceStatus(service.0, &mut status) }).map(|()| status)
            });
        match queried {
            Ok(s) => Ok(Some(unit_state(
                s.dwCurrentState,
                s.dwWin32ExitCode,
                s.dwServiceSpecificExitCode,
            ))),
            Err(NO_SERVICE) => Ok(None),
            Err(code) => Err(component_error(name, code)),
        }
    }

    /// The start type of `name` alone: automatic, or on demand.
    pub(super) fn set_start_type(&self, name: &str, on: bool) -> Result<(), ServiceError> {
        open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, name, SERVICE_CHANGE_CONFIG))
            .and_then(|service| change_start_type(&service, on))
            .map_err(|code| component_error(name, code))
    }

    /// `StartServiceW` on `name`, as [`ScmService::start`] asks it of an
    /// instance: already running is the ask fulfilled.
    pub(super) fn start(&self, name: &str) -> Result<(), ServiceError> {
        let started = open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, name, SERVICE_START))
            .and_then(|service| {
                // SAFETY: a valid service handle, no arguments.
                ok(unsafe { StartServiceW(service.0, 0, null()) })
            });
        match started {
            Ok(()) | Err(ALREADY_RUNNING) => Ok(()),
            Err(code) => Err(component_error(name, code)),
        }
    }
}

impl crate::manager::service::ComponentControl for ScmComponents {
    /// Stop, wait for the stop, then start (ARCHITECTURE.md, NS5 decision
    /// 2): a service already stopped is only started, and a stop past
    /// [`COMPONENT_STOP_WAIT`] fails the restart, leaving the service as
    /// it is.
    fn restart(&self, component: crate::manager::service::Component) -> Result<(), ServiceError> {
        let name = component_service(component);
        self.stop(name)?;
        self.wait_stopped(name)?;
        self.start(name)
    }

    /// The restart, but only of a running service: one not running stays
    /// stopped, as systemd's `TryRestartUnit` leaves an inactive unit.
    fn try_restart(
        &self,
        component: crate::manager::service::Component,
    ) -> Result<(), ServiceError> {
        let name = component_service(component);
        if matches!(self.current_state(name)?, Some(SERVICE_RUNNING)) {
            self.restart(component)
        } else {
            Ok(())
        }
    }

    /// `None` for a service the SCM does not have: the gateway's switch then
    /// ends at `gateway-not-installed`.
    fn state(
        &self,
        component: crate::manager::service::Component,
    ) -> Result<Option<UnitState>, ServiceError> {
        self.state_of(component_service(component))
    }

    fn enabled(&self, component: crate::manager::service::Component) -> Result<bool, ServiceError> {
        let name = component_service(component);
        let queried = open_scm(SC_MANAGER_CONNECT)
            .and_then(|scm| open_service(&scm, name, SERVICE_QUERY_CONFIG))
            .and_then(|service| start_type(&service));
        match queried {
            Ok(start_type) => Ok(boot_enabled_of(start_type)),
            Err(NO_SERVICE) => Ok(false),
            Err(code) => Err(component_error(name, code)),
        }
    }

    fn set_enabled(
        &self,
        _: crate::manager::service::Component,
        _: bool,
    ) -> Result<(), ServiceError> {
        Err(ServiceError("not implemented".into()))
    }

    // The gateway's switch steps (GW8d).

    /// The SCM keeps no failed mark that a start would trip on.
    fn reset_failed(&self, _: crate::manager::service::Component) -> Result<(), ServiceError> {
        Ok(())
    }
    fn enable(&self, component: crate::manager::service::Component) -> Result<(), ServiceError> {
        self.set_start_type(component_service(component), true)
    }
    fn disable(&self, component: crate::manager::service::Component) -> Result<(), ServiceError> {
        self.set_start_type(component_service(component), false)
    }
    fn start(&self, component: crate::manager::service::Component) -> Result<(), ServiceError> {
        self.start(component_service(component))
    }
    /// Answers once the service has stopped, so a switch on right after finds
    /// it ready to start.
    fn stop(&self, component: crate::manager::service::Component) -> Result<(), ServiceError> {
        let name = component_service(component);
        self.stop(name)?;
        self.wait_stopped(name)
    }
    /// The SCM reads no unit files.
    fn reload(&self) -> Result<(), ServiceError> {
        Ok(())
    }
}

fn last_error() -> u32 {
    // SAFETY: no preconditions.
    unsafe { GetLastError() }
}

fn ok(result: windows_sys::core::BOOL) -> Result<(), u32> {
    if result == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

fn handle(h: SC_HANDLE) -> Result<Handle, u32> {
    if h.is_null() {
        Err(last_error())
    } else {
        Ok(Handle(h))
    }
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

fn open_scm(access: u32) -> Result<Handle, u32> {
    // SAFETY: the local machine's active database.
    handle(unsafe { OpenSCManagerW(null(), null(), access) })
}

fn open_service(scm: &Handle, name: &str, access: u32) -> Result<Handle, u32> {
    let name = wide(name);
    // SAFETY: a valid SCM handle and a NUL-terminated name.
    handle(unsafe { OpenServiceW(scm.0, name.as_ptr(), access) })
}

/// `CreateServiceW` with `spec`: the virtual account takes no password. The
/// handle is opened for `access` and `SERVICE_CHANGE_CONFIG`, so the
/// preshutdown timeout is set on the service before its handle closes; a
/// service that cannot carry it is the failure of this instance, as any
/// other setting the SCM refused.
fn create(scm: &Handle, spec: &ServiceSpec, access: u32) -> Result<Handle, u32> {
    let (name, display) = (wide(&spec.name), wide(&spec.display_name));
    let (path, account) = (wide(image_path(spec)), wide(&spec.account));
    // A service an update of the framework deleted comes back as it was.
    let record = boot_record();
    let start_type = if boot_remembered(&record, &spec.name) {
        boot_start_type(true)
    } else {
        spec.start_type
    };
    // SAFETY: a valid SCM handle; every string NUL-terminated and alive
    // for the call; the optional ones null.
    let service = handle(unsafe {
        CreateServiceW(
            scm.0,
            name.as_ptr(),
            display.as_ptr(),
            access | SERVICE_CHANGE_CONFIG,
            spec.service_type,
            start_type,
            SERVICE_ERROR_NORMAL,
            path.as_ptr(),
            null(),
            null_mut(),
            null(),
            account.as_ptr(),
            null(),
        )
    })?;
    // The service is back whatever becomes of the record.
    let _ = forget_boot(&record, &spec.name);
    set_preshutdown_timeout(&service, spec.preshutdown_timeout_ms)?;
    Ok(service)
}

/// `ChangeServiceConfig2W` with `SERVICE_CONFIG_PRESHUTDOWN_INFO`: how long
/// the SCM leaves the service to stop at a shutdown. The SCM's own default
/// is much shorter than the snapshot save of a reboot needs.
fn set_preshutdown_timeout(service: &Handle, preshutdown_timeout_ms: u32) -> Result<(), u32> {
    let info = SERVICE_PRESHUTDOWN_INFO {
        dwPreshutdownTimeout: preshutdown_timeout_ms,
    };
    // SAFETY: a valid service handle; a pointer to the structure, alive for
    // the call.
    ok(unsafe {
        ChangeServiceConfig2W(
            service.0,
            SERVICE_CONFIG_PRESHUTDOWN_INFO,
            &info as *const _ as *const c_void,
        )
    })
}

/// `ChangeServiceConfigW` with `spec`, the password and the start type left
/// as they are: the start type is the user's start at boot.
fn reconfigure(service: &Handle, spec: &ServiceSpec) -> Result<(), u32> {
    let (display, path, account) = (
        wide(&spec.display_name),
        wide(image_path(spec)),
        wide(&spec.account),
    );
    // SAFETY: a valid service handle; strings as in `create`.
    ok(unsafe {
        ChangeServiceConfigW(
            service.0,
            spec.service_type,
            SERVICE_NO_CHANGE,
            SERVICE_ERROR_NORMAL,
            path.as_ptr(),
            null(),
            null_mut(),
            null(),
            account.as_ptr(),
            null(),
            display.as_ptr(),
        )
    })?;
    set_preshutdown_timeout(service, spec.preshutdown_timeout_ms)
}

/// The service's start type (`QueryServiceConfigW`, asked first for the
/// size it needs).
fn start_type(service: &Handle) -> Result<u32, u32> {
    let mut needed = 0u32;
    // SAFETY: a valid service handle; no buffer, only the size asked.
    if let Err(code) = ok(unsafe { QueryServiceConfigW(service.0, null_mut(), 0, &mut needed) }) {
        if code != ERROR_INSUFFICIENT_BUFFER {
            return Err(code);
        }
    }
    // u64s: the structure holds pointers and needs their alignment.
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: a valid service handle; the buffer is as long as said,
    // aligned for the structure.
    ok(unsafe {
        QueryServiceConfigW(
            service.0,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * 8) as u32,
            &mut needed,
        )
    })?;
    // SAFETY: the call wrote the structure at the buffer's start.
    Ok(unsafe { (*buffer.as_ptr().cast::<QUERY_SERVICE_CONFIGW>()).dwStartType })
}

/// The name of every Win32 service (`EnumServicesStatusExW`, resumed
/// while it answers `ERROR_MORE_DATA`).
fn service_names(scm: &Handle) -> Result<Vec<String>, u32> {
    let mut names = Vec::new();
    let mut resume = 0u32;
    let mut bytes = 64 * 1024;
    loop {
        // u64s: the entries hold pointers and need their alignment.
        let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
        let (mut needed, mut count) = (0u32, 0u32);
        // SAFETY: a valid SCM handle with ENUMERATE_SERVICE; the buffer is
        // as long as said, aligned for the entries.
        let done = unsafe {
            EnumServicesStatusExW(
                scm.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 8) as u32,
                &mut needed,
                &mut count,
                &mut resume,
                null(),
            )
        } != 0;
        if !done {
            let code = last_error();
            if code != ERROR_MORE_DATA {
                return Err(code);
            }
        }
        // SAFETY: the call wrote `count` entries at the buffer's start, their
        // names NUL-terminated strings inside the buffer.
        let entries = unsafe {
            std::slice::from_raw_parts(
                buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                count as usize,
            )
        };
        for entry in entries {
            names.push(unsafe { from_wide(entry.lpServiceName) });
        }
        if done {
            return Ok(names);
        }
        bytes = needed.max(bytes);
    }
}

/// A NUL-terminated UTF-16 string as a `String`.
///
/// # Safety
/// `p` points to a NUL-terminated UTF-16 string.
pub(super) unsafe fn from_wide(p: *const u16) -> String {
    let mut len = 0;
    while *p.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
}
