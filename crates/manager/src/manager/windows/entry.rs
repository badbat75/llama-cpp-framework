//! `serve` and `run-instance` as Windows services, under the SCM's
//! dispatcher; run from a console (the dispatcher refuses with
//! `ERROR_FAILED_SERVICE_CONTROLLER_CONNECT`), each runs in the foreground
//! instead.

use super::folders::{make_machine_root, read_machine_folder, secure_folder, secure_folder_alone};
use super::job::{self, Job};
use super::pipe_server::{self, WinManager};
use super::remove_by_handle::NtfsHandles;
use super::scm::{ScmComponents, ScmService};
use super::{
    controls_accepted, copy_stamped, end_job, ends_instance, ends_manager, engine_ready,
    exit_report, instance_save_target, job_not_empty_report, manager_controls_accepted,
    ready_controls_accepted, ready_deadline_report, record_sync, secure_strata_folders,
    service_name, stop_checkpoint, strata_command, strata_stop, strata_stop_deadline,
    wait_for_ready, walks_contents, InstanceJob, ReadyWait, RecordSync, SyncFailure,
    TokenAuthority, ERROR_SERVICE_SPECIFIC_ERROR, STOP_TICK, STOP_WAIT_HINT,
};
use crate::manager::action_log::{manager_log_path, FileActionLog};
use crate::manager::remove_files::HandleRemover;
use crate::manager::service::{
    os_random, ActionLog, HostNodeFacts, Manager, ProbedGpus, ServiceError, SystemResolver,
};
use crate::manager::{
    health_of, launch_flag, restore_when_ready, strata_health_of, strata_windows_launch,
    write_line, Health, WAIT_READY_INTERVAL,
};
use pai_core::engine::Engine;
use pai_core::http::Endpoint;
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{
    self, ServiceControlHandlerResult, ServiceStatusHandle,
};
use windows_service::{define_windows_service, service_dispatcher};
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};

/// The dispatcher's error when the process was not started by the SCM.
const NOT_A_SERVICE: i32 = 1063;

/// Where a failure to set up the services at the manager's start goes.
pub type Report = fn(&SyncFailure);

/// What `serve`'s service main reports failures to.
static SERVE_REPORT: Mutex<Option<Report>> = Mutex::new(None);
/// Turns a failure to spawn llama-server into its message.
pub type LaunchFailed = Box<dyn Fn(&std::io::Error) -> String + Send>;

/// What `run-instance`'s service main runs: the instance, llama-server's
/// command or why there is none, and the spawn failure's message.
type Launch = (String, Result<Command, String>, LaunchFailed);
static INSTANCE: Mutex<Option<Launch>> = Mutex::new(None);

/// The id of the Strata instance `run-instance strata`'s service main runs.
static STRATA: Mutex<Option<String>> = Mutex::new(None);

define_windows_service!(ffi_serve_main, serve_main);
define_windows_service!(ffi_strata_main, strata_main);
define_windows_service!(ffi_instance_main, instance_main);
define_windows_service!(ffi_observer_main, observer_main);

/// `pai-manager serve`: the manager's service, `report` told of every
/// service it could not set up (the SCM itself, or an instance's). Returns when the service
/// stops; from a console it serves until the pipe fails, which it does at
/// once unless the account is LocalSystem (the pipe's owner).
pub fn serve(report: Report) -> std::io::Result<()> {
    *lock(&SERVE_REPORT) = Some(report);
    match service_dispatcher::start(super::MANAGER_SERVICE, ffi_serve_main) {
        Ok(()) => Ok(()),
        Err(e) if is_console(&e) => run_manager(report),
        Err(e) => Err(io_error(e)),
    }
}

/// `pai-manager observer`: the observer's service. Returns when it stops; from
/// a console it serves until the pipe fails, which it does at once: no user's
/// account may make a pipe the observer's account owns.
pub fn observe() -> std::io::Result<()> {
    match service_dispatcher::start(super::OBSERVER_SERVICE, ffi_observer_main) {
        Ok(()) => Ok(()),
        Err(e) if is_console(&e) => crate::observer::runtime_windows::run(),
        Err(e) => Err(io_error(e)),
    }
}

/// `pai-manager run-instance <id>` with llama-server's command `cmd` (or
/// the message of why there is none): as the service `service_name(id)`,
/// its output, or that message, in the instance's log; from a console in
/// the foreground, its exit code returned, a failure as its message.
pub fn run_instance(
    id: &str,
    cmd: Result<Command, String>,
    launch_failed: LaunchFailed,
) -> Result<i32, String> {
    let Some(name) = service_name(Engine::LlamaCpp, id) else {
        return foreground(cmd, &launch_failed);
    };
    *lock(&INSTANCE) = Some((id.to_string(), cmd, launch_failed));
    match service_dispatcher::start(name, ffi_instance_main) {
        Ok(()) => Ok(0),
        Err(e) => {
            let console = is_console(&e);
            // A dispatcher that failed never ran the service main.
            let (_, cmd, launch_failed) = lock(&INSTANCE).take().expect("set above");
            if console {
                foreground(cmd, &launch_failed)
            } else {
                Err(launch_failed(&io_error(e)))
            }
        }
    }
}

/// `pai-manager run-instance strata <id>`: as the service `strata_<id>`, the server's output, or
/// why there is none, in the instance's log; from a console in the foreground, its exit code
/// returned, a failure as its message.
pub fn run_strata(id: &str) -> Result<i32, String> {
    let Some(name) = service_name(Engine::Strata, id) else {
        return strata_foreground(id);
    };
    *lock(&STRATA) = Some(id.to_string());
    match service_dispatcher::start(&name, ffi_strata_main) {
        Ok(()) => Ok(0),
        Err(e) if is_console(&e) => strata_foreground(id),
        Err(e) => Err(crate::strings::fill(
            "manager-launch-failed",
            &[&name, &io_error(e)],
        )),
    }
}

/// Run Strata's server in the foreground, its exit code. The pipe that owns it is held until the
/// server ends, as a wait would close it.
fn strata_foreground(id: &str) -> Result<i32, String> {
    let (launch, _) =
        strata_windows_launch(id, &mut |_| {}, None, &mut std::io::stdout(), &mut |text| {
            eprintln!("{text}")
        })?;
    let failed = |e: std::io::Error| {
        crate::strings::fill("manager-launch-failed", &[&launch.program.display(), &e])
    };
    let mut child = strata_command(&launch)
        .and_then(|mut cmd| cmd.spawn())
        .map_err(failed)?;
    let _pipe = child.stdin.take();
    let status = child.wait().map_err(failed)?;
    Ok(status.code().unwrap_or(1))
}

/// Run llama-server in the foreground, its exit code.
fn foreground(cmd: Result<Command, String>, launch_failed: &LaunchFailed) -> Result<i32, String> {
    let status = cmd?.status().map_err(|e| launch_failed(&e))?;
    Ok(status.code().unwrap_or(1))
}

/// Secure Strata's folders, set up the instances' services, then serve the
/// pipe: the SCM starts the ones whose start type is automatic. Each engine's
/// record of the instances (`instances.ini`) is what plans its services, read
/// fallibly: a record that cannot be read plans nothing, so no service is
/// created and none is deleted, and the manager serves the pipe all the same.
fn run_manager(report: Report) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    // Before the first write, the log's included: SYSTEM uses the machine folders only when
    // nobody else may change them (`ARCHITECTURE.md`, "Machine folders made before ours").
    let roots = pai_core::paths::machine_data_dir().map(|data| super::machine_roots(&data));
    let checked = super::check_machine_roots(
        &roots.unwrap_or_default(),
        &mut read_machine_folder,
        &mut |root| make_machine_root(root, super::MACHINE_ROOT_SDDL),
    );
    end_on_refusal(checked, |reason| {
        FileActionLog::new(manager_log_path()).record(&format!(
            "action=\"start\" target=- caller=- principal=- account=- outcome={reason:?}"
        ));
    })?;
    // The service has no console, so its records go to the file under the
    // framework's machine-wide directory. The service glue gets the same
    // sink: a restart's delayed start, which runs after its call was
    // answered and so renders no record of its own, writes its failure there.
    let log: Arc<dyn ActionLog + Send + Sync> = Arc::new(FileActionLog::new(manager_log_path()));
    let manager: Arc<WinManager> = Arc::new(
        Manager::new(
            ScmService::new(exe).with_log(log.clone()),
            TokenAuthority,
            SystemResolver,
        )
        .with_log(log.clone())
        // The memory check measures against the node's own cards.
        .with_gpus(ProbedGpus::for_node())
        // The create of an instance whose caller names no id draws its 8 hex
        // digits from the node's own source.
        .with_id_random(os_random())
        // The node-info read answers the host: the registry's version and the
        // kernel, the device tree, and the cached Vulkan child.
        .with_node_facts(HostNodeFacts::for_node())
        // The framework's own services, read over the SCM.
        .with_components(ScmComponents)
        // The delete of a model profile's files, on the handle it checked.
        .with_remove_child(HandleRemover(NtfsHandles)),
    );
    // Strata's folders, again at every start: one that is there may hold the
    // rights it inherited. A node with no Strata install gets none.
    let strata = pai_core::paths::recorded_strata_dirs();
    let installed = strata.is_some();
    let dirs = strata.unwrap_or_default();
    // Each failure is reported as it happens, with what failed; the list the
    // pass answers adds nothing to it.
    let _ = secure_strata_folders(installed, &dirs, &mut |path, sddl| {
        let done = if walks_contents(&dirs, path) {
            secure_folder(path, sddl)
        } else {
            secure_folder_alone(path, sddl)
        };
        done.inspect_err(|e| {
            report(&SyncFailure::Scm(ServiceError(format!(
                "{}: {e}",
                path.display()
            ))));
        })
    });
    // The listing that swallows a read failure answers "no instances", and a
    // sync against no instances deletes the service of every one: the entry
    // acts on the read only when it landed and names an instance. A record
    // that READS and names no section (an empty one, one cut mid-header, one
    // of comments) is such a one too.
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        match record_sync(engine, crate::paths::try_instance_ids_of(engine)) {
            RecordSync::Sync(instances) => {
                for failure in manager.service().sync(engine, &instances) {
                    report(&failure);
                }
            }
            RecordSync::Report(kind) => manager.sync_report(&kind.into()),
            RecordSync::Nothing => {}
        }
    }
    // An install of the old model files is migrated before anything reads them,
    // and the instances read `models@<id>.ini`, so the pool on disk is rendered
    // before anyone can ask for it. A render that fails leaves the files as
    // they are, names its instance in the log, and the next write of a pool
    // file renders again.
    let failures = manager.start_up();
    manager.report_render_failures(&failures);
    // The firewall's rules follow the binds, which the start above may have
    // converted (FW1).
    let watched = manager.clone();
    std::thread::spawn(move || super::firewall::follow(|| watched.open_ports(), &*log));
    // The engine switcher, which nothing joins: what it holds is in memory only.
    let switching = manager.clone();
    std::thread::spawn(move || switching.run_switcher());
    // M8: the re-key of the instances, in a thread nothing joins: a stop's wait
    // of up to 620 s never holds the service's exit. A stop mid-way ends the
    // thread with the process; the next start resumes from the record's keys.
    if !manager.rekey_failed() {
        let rekeying = manager.clone();
        std::thread::spawn(move || {
            rekeying.rekey_instances();
        });
    }
    pipe_server::serve(manager)
}

/// The manager's start goes on only when `checked` passed: a refusal is an error, so the SCM
/// starts the service again, and its reason goes to `say` when the log may be written.
fn end_on_refusal(
    checked: Result<(), super::RootsRefused>,
    say: impl FnOnce(&str),
) -> std::io::Result<()> {
    checked.map_err(|refused| {
        if refused.may_log {
            say(&refused.reason);
        }
        std::io::Error::other(refused.reason)
    })
}

/// What ends a service's main.
enum End {
    /// The SCM asked it to stop.
    Stop,
    /// Its work failed with this Win32 error.
    Failed(u32),
    /// The instance's engine is ready.
    Ready,
    /// The instance's engine was not ready within the bound.
    NeverReady,
}

fn serve_main(_arguments: Vec<OsString>) {
    let report = lock(&SERVE_REPORT).take().unwrap_or(|_| {});
    until_stopped(super::MANAGER_SERVICE, move || run_manager(report));
}

/// Its messages go to a file beside its store (OW6b).
fn observer_main(_arguments: Vec<OsString>) {
    let log = pai_core::paths::observer_dir().join("private-ai-observer.log");
    let _ = pai_core::service_log::redirect_stderr(&log);
    until_stopped(super::OBSERVER_SERVICE, || {
        crate::observer::runtime_windows::run().inspect_err(|e| {
            let message = crate::strings::fill("manager-observer-failed", &[e]);
            eprintln!("{}", crate::strings::fill("error-line", &[&message]));
        })
    });
}

/// The main of the service `name`, whose work `run` ends only by failing: the
/// failure is the service's exit code, so the SCM's recovery sees it.
fn until_stopped(name: &str, run: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    let Ok(status) = register(name, tx.clone(), ends_manager) else {
        return;
    };
    set(
        &status,
        ServiceState::Running,
        ServiceExitCode::NO_ERROR,
        0,
        manager_controls_accepted,
    );
    let exit = work_exit(tx, &rx, run);
    set(
        &status,
        ServiceState::Stopped,
        exit,
        0,
        manager_controls_accepted,
    );
}

/// Runs `run` on a thread until it fails, a panic included, or a stop comes on
/// `rx`; the service's exit code.
fn work_exit(
    tx: mpsc::Sender<End>,
    rx: &mpsc::Receiver<End>,
    run: impl FnOnce() -> std::io::Result<()> + Send + 'static,
) -> ServiceExitCode {
    std::thread::spawn(move || {
        // The control handler holds a sender too, so a panic closes no channel:
        // it is caught and told. The process ends next, whatever it left.
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        let failed = ended.ok().and_then(Result::err);
        let code = failed.and_then(|e| e.raw_os_error()).unwrap_or(1) as u32;
        let _ = tx.send(End::Failed(code));
    });
    match rx.recv() {
        Ok(End::Failed(code)) => ServiceExitCode::Win32(code),
        _ => ServiceExitCode::NO_ERROR,
    }
}

fn instance_main(_arguments: Vec<OsString>) {
    let Some((id, cmd, launch_failed)) = lock(&INSTANCE).take() else {
        return;
    };
    let Some(name) = service_name(Engine::LlamaCpp, &id) else {
        return;
    };
    let (tx, rx) = mpsc::channel();
    let Ok(status) = register(&name, tx.clone(), ends_instance) else {
        return;
    };
    let failed = |status: &ServiceStatusHandle| {
        set(
            status,
            ServiceState::Stopped,
            exit_code(false, None),
            0,
            controls_accepted,
        );
    };
    // BL3d: the launcher's wait for the instance's bind (ARCHITECTURE.md
    // "Bind addresses as a choice, and a dynamic port", the launcher's wait):
    // the same 30 s the Linux launcher waits before its build, inside the
    // service, because a wait this long before the SCM dispatcher would trip
    // the service-start bound. The service has registered, so every poll
    // that finds no address reports SERVICE_START_PENDING with its
    // checkpoint and its wait hint, and the wait ends at the bound.
    wait_for_bind(&id, &status);
    // The build ahead of the dispatcher resolved the bind over the
    // interfaces of that moment: when it found no address for an interface
    // the bind names, build again over what the wait above left, as the
    // Linux launcher builds over what exists after its wait; any other
    // failure refuses the same way. The rebuild's exe is kept: the eager
    // build failed ahead of the dispatcher, where `launch_failed` was
    // built with no path, so the spawn's failure message takes the path
    // from the rebuild.
    let mut shown: Option<String> = None;
    let cmd = match cmd {
        Ok(cmd) => Ok(cmd),
        Err(_) => crate::manager::instance_launch(&id).map(|(exe, cmd)| {
            shown = Some(exe.display().to_string());
            cmd
        }),
    };
    // The log first, so a launch that fails says why in it.
    let opened = pai_core::paths::instance_log(&id)
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))
        .and_then(|log| super::open_instance_log(&log));
    let Ok(mut log) = opened else {
        return failed(&status);
    };
    // The file's first line: it names the run and its time to the observer (OW5).
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    crate::manager::service::say_launch_at(&id, now.as_micros() as u64, &mut log);
    // The record of the pair this launch applies, written before the
    // engine starts, as `run` writes it on the eager path: the drift read
    // compares what runs with the pair on disk (IP3c). A failure is one
    // line in the instance's log, never a reason to refuse the launch.
    if shown.is_some() {
        if let Err(e) = crate::manager::service::write_applied(&id) {
            write_line(
                &mut log,
                &crate::strings::fill("manager-applied-failed", &[&id, &e.to_string()]),
            );
        }
        // The keyed line `run` gives when the instance starts with no
        // token, over the rebuilt command, here a line in the
        // instance's log.
        if let Ok(cmd) = cmd.as_ref() {
            let token_file = crate::paths::system_config_dir()
                .join("hf-token")
                .try_exists()
                .unwrap_or(true);
            let guarded = pai_core::launch::HF_GUARD_VARS
                .iter()
                .any(|name| std::env::var_os(name).is_some());
            let no_token = !cmd.get_envs().any(|(k, _)| k.to_str() == Some("HF_TOKEN"));
            if no_token && (token_file || guarded) {
                write_line(&mut log, &crate::strings::t("hf-token-not-set"));
            }
        }
    }
    // The snapshot target is read from the arguments this run spawns
    // llama-server with: the port and the folder of the engine that
    // runs, never a `server.ini` that may be ahead of it.
    let target = cmd.as_ref().ok().and_then(|cmd| {
        instance_save_target(&cmd.get_args().map(OsStr::to_os_string).collect::<Vec<_>>())
    });
    let endpoint = cmd.as_ref().ok().and_then(|cmd| {
        launch_endpoint(
            &cmd.get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
        )
    });
    let spawned = cmd.and_then(|mut cmd| {
        let (out, err) = (log.try_clone(), log.try_clone());
        // Suspended, so that it starts nothing before it is in its job.
        cmd.creation_flags(CREATE_SUSPENDED);
        out.and_then(|out| cmd.stdout(out).stderr(err?).spawn())
            .map_err(|e| match &shown {
                // The rebuild's exe names the real path in the message.
                Some(shown) => crate::strings::fill("manager-launch-failed", &[shown, &e]),
                None => launch_failed(&e),
            })
    });
    let mut child = match spawned {
        Ok(child) => child,
        Err(text) => {
            let _ = log
                .write_all(text.as_bytes())
                .and_then(|()| log.write_all(b"\n"));
            return failed(&status);
        }
    };
    let mut job = match job::assign(&child) {
        Ok(job) => job,
        Err(e) => {
            end_unready(&mut child);
            write_line(&mut log, &job_failed(&id, &e));
            return failed(&status);
        }
    };
    set(
        &status,
        ServiceState::Running,
        ServiceExitCode::NO_ERROR,
        0,
        controls_accepted,
    );
    // The restore after the start, on a thread of its own: the router is
    // probed until it answers 200, the snapshots are restored once, and the
    // lines go to the log beside the child's output. The stop never joins it;
    // the flag tells it the child is over, and the child's kill breaks its
    // request. No `--slot-save-path` in the launch, no thread.
    let child_over = Arc::new(AtomicBool::new(false));
    watch_readiness(
        job.clone(),
        endpoint,
        Engine::LlamaCpp,
        Arc::clone(&child_over),
        tx,
    );
    if let (Some((ep, dir)), Ok(mut restore_log)) = (target.clone(), log.try_clone()) {
        let child_over = Arc::clone(&child_over);
        let mut job = job.clone();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            restore_when_ready(
                &mut || probe_ready(&ep, Engine::LlamaCpp, &mut job),
                &mut || child_over.load(Ordering::SeqCst),
                &mut |pause| std::thread::sleep(pause),
                &mut || started.elapsed(),
                &mut |budget| {
                    let (restored, lines) =
                        pai_core::slot_restore::restore_startup(ep.clone(), &dir, budget);
                    for line in &lines {
                        write_line(&mut restore_log, line);
                    }
                    for t in &restored {
                        write_line(
                            &mut restore_log,
                            &crate::strings::fill("snapshot-restored", &[&t.describe()]),
                        );
                    }
                },
            );
        });
    }
    let mut ready = false;
    // The last `dwCheckPoint` told the SCM while stopping.
    let mut checkpoint = 0;
    let (requested, code) = loop {
        if let Ok(Some(exit)) = child.try_wait() {
            child_over.store(true, Ordering::SeqCst);
            break (false, exit.code());
        }
        let end = rx.recv_timeout(Duration::from_millis(500));
        if let Ok(End::Ready) = end {
            ready = true;
            set(
                &status,
                ServiceState::Running,
                ServiceExitCode::NO_ERROR,
                0,
                ready_controls_accepted,
            );
        }
        if let Ok(End::NeverReady) = end {
            child_over.store(true, Ordering::SeqCst);
            end_unready(&mut child);
            break (false, None);
        }
        if let Ok(End::Stop) = end {
            // The child is going: the restore thread stops probing it before
            // the snapshots are written and the kill sent.
            child_over.store(true, Ordering::SeqCst);
            set(
                &status,
                ServiceState::StopPending,
                ServiceExitCode::NO_ERROR,
                0,
                controls_accepted,
            );
            // The snapshots first, before the kill: the save runs on a
            // worker thread, within the core's one budget, while this
            // thread raises a checkpoint every STOP_TICK so the SCM
            // sees progress within every announced hint. The model
            // rows go to the instance's log, as the launch's output
            // does. An engine never ready holds nothing to save, and its
            // port may be another process's.
            if let Some((ep, dir)) = target.filter(|_| ready) {
                let (done, progress) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = done.send(pai_core::slot_save::save_all(
                        ep,
                        &dir,
                        pai_core::slot_save::SAVE_BUDGET,
                    ));
                });
                let mut tick = 0u32;
                let (saved, errors) = loop {
                    match progress.recv_timeout(STOP_TICK) {
                        Ok(answer) => break answer,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            tick += 1;
                            checkpoint = stop_checkpoint(tick);
                            set(
                                &status,
                                ServiceState::StopPending,
                                ServiceExitCode::NO_ERROR,
                                checkpoint,
                                controls_accepted,
                            );
                        }
                        // The worker died: nothing to report, the stop
                        // goes on.
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            break (Vec::new(), Vec::new())
                        }
                    }
                };
                for t in &saved {
                    let _ = writeln!(
                        log,
                        "{}",
                        crate::strings::fill("snapshot-saved-row", &[&t.describe()])
                    );
                }
                for e in &errors {
                    let _ = writeln!(log, "{}", crate::strings::fill("snapshot-failed-row", &[e]));
                }
            }
            let _ = child.kill();
            let code = child.wait().ok().and_then(|exit| exit.code());
            break (true, code);
        }
    };
    // What the engine started and left is ended before the service reads stopped.
    let emptied = end_job(&mut job, &mut std::thread::sleep, &mut || {
        checkpoint += 1;
        set(
            &status,
            ServiceState::StopPending,
            ServiceExitCode::NO_ERROR,
            checkpoint,
            controls_accepted,
        );
    });
    let mut exit = final_exit_code(requested, ready, code);
    if !emptied {
        write_line(
            &mut log,
            &crate::strings::fill("manager-job-not-empty", &[&id]),
        );
        exit = ServiceExitCode::ServiceSpecific(job_not_empty_report().1);
    }
    set(&status, ServiceState::Stopped, exit, 0, controls_accepted);
}

/// Ends and reaps an engine the service gives up on: not ready within the
/// bound, or not held in its job.
fn end_unready(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn strata_main(_arguments: Vec<OsString>) {
    let Some(id) = lock(&STRATA).take() else {
        return;
    };
    let Some(name) = service_name(Engine::Strata, &id) else {
        return;
    };
    let (tx, rx) = mpsc::channel();
    let Ok(status) = register(&name, tx.clone(), ends_instance) else {
        return;
    };
    let failed = |status: &ServiceStatusHandle| {
        set(
            status,
            ServiceState::Stopped,
            exit_code(false, None),
            0,
            controls_accepted,
        );
    };
    // The log first, so a launch that fails says why in it.
    let opened = pai_core::paths::instance_log_of(Engine::Strata, &id)
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))
        .and_then(|log| super::open_instance_log(&log));
    let Ok(mut log) = opened else {
        return failed(&status);
    };
    // Built here, not ahead of the dispatcher: the bind's wait would pass the SCM's start limit.
    // The launch line is the file's first and has no stamp; every other line has one.
    let mut not_applied = None;
    let spawned = strata_windows_launch(
        &id,
        &mut |report| set_start_pending(&status, report),
        Some(now_us()),
        &mut log,
        &mut |text| not_applied = Some(text),
    );
    if let Some(text) = not_applied {
        say_stamped(&mut log, &text);
    }
    let spawned = spawned.and_then(|(launch, shutdown_timeout)| {
        let endpoint = launch_endpoint(&launch.args);
        // One pipe for both streams keeps their order.
        std::io::pipe()
            .and_then(|(output, input)| {
                let mut cmd = strata_command(&launch)?;
                // The flags replace those of `strata_command`.
                cmd.creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
                cmd.stdout(input.try_clone()?).stderr(input);
                let copy_to = log.try_clone()?;
                // The command goes with this closure: it holds the pipe's
                // writer, and the end would never come.
                Ok((cmd.spawn()?, output, copy_to))
            })
            .map(|(child, output, copy_to)| {
                (
                    child,
                    copy_output(output, copy_to),
                    shutdown_timeout,
                    endpoint,
                )
            })
            .map_err(|e| {
                crate::strings::fill("manager-launch-failed", &[&launch.program.display(), &e])
            })
    });
    let (mut child, copied, shutdown_timeout, endpoint) = match spawned {
        Ok(spawned) => spawned,
        Err(text) => {
            say_stamped(&mut log, &text);
            return failed(&status);
        }
    };
    let mut job = match job::assign(&child) {
        Ok(job) => job,
        Err(e) => {
            end_unready(&mut child);
            let _ = copied.recv_timeout(OUTPUT_WAIT);
            say_stamped(&mut log, &job_failed(&id, &e));
            return failed(&status);
        }
    };
    set(
        &status,
        ServiceState::Running,
        ServiceExitCode::NO_ERROR,
        0,
        controls_accepted,
    );
    let child_over = Arc::new(AtomicBool::new(false));
    watch_readiness(
        job.clone(),
        endpoint,
        Engine::Strata,
        Arc::clone(&child_over),
        tx,
    );
    let mut ready = false;
    // The last `dwCheckPoint` told the SCM while stopping.
    let mut last = 0;
    let (requested, code) = loop {
        if let Ok(Some(exit)) = child.try_wait() {
            break (false, exit.code());
        }
        let end = rx.recv_timeout(Duration::from_millis(500));
        if let Ok(End::Ready) = end {
            ready = true;
            set(
                &status,
                ServiceState::Running,
                ServiceExitCode::NO_ERROR,
                0,
                ready_controls_accepted,
            );
        }
        if let Ok(End::Stop | End::NeverReady) = end {
            child_over.store(true, Ordering::SeqCst);
            let mut pending = |checkpoint| {
                last = checkpoint;
                set(
                    &status,
                    ServiceState::StopPending,
                    ServiceExitCode::NO_ERROR,
                    checkpoint,
                    controls_accepted,
                );
            };
            pending(0);
            let deadline = strata_stop_deadline(shutdown_timeout);
            let code = strata_stop(&mut child, deadline, &mut pending);
            // Ended here for not being ready, its code says nothing.
            let requested = matches!(end, Ok(End::Stop));
            break (requested, code.filter(|_| requested));
        }
    };
    // Over in every case: the readiness thread stops probing.
    child_over.store(true, Ordering::SeqCst);
    // What the server started and left is ended before the service reads stopped.
    let emptied = end_job(&mut job, &mut std::thread::sleep, &mut || {
        last += 1;
        set(
            &status,
            ServiceState::StopPending,
            ServiceExitCode::NO_ERROR,
            last,
            controls_accepted,
        );
    });
    // What the server wrote last, before the launcher's own last lines.
    let _ = copied.recv_timeout(OUTPUT_WAIT);
    let mut exit = final_exit_code(requested, ready, code);
    if !emptied {
        say_stamped(
            &mut log,
            &crate::strings::fill("manager-job-not-empty", &[&id]),
        );
        exit = ServiceExitCode::ServiceSpecific(job_not_empty_report().1);
    }
    set(&status, ServiceState::Stopped, exit, 0, controls_accepted);
}

/// How long the stop waits for the copy of the engine's output: a handle left
/// somewhere must not hold the stop.
const OUTPUT_WAIT: Duration = Duration::from_secs(5);

/// The time now, in microseconds after 1970.
fn now_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64
}

/// Copies the engine's `output` into `log` on a thread of its own, to the
/// pipe's end, which the answer is told of.
fn copy_output(mut output: std::io::PipeReader, mut log: std::fs::File) -> mpsc::Receiver<()> {
    let (done, copied) = mpsc::channel();
    std::thread::spawn(move || {
        copy_stamped(&mut output, &mut log, &mut now_us);
        let _ = done.send(());
    });
    copied
}

/// A line of the launcher's own in a Strata log, with its time.
fn say_stamped(log: &mut std::fs::File, text: &str) {
    copy_stamped(&mut text.as_bytes(), log, &mut now_us);
}

/// The launcher's wait of BL3d: the launch's `Bind`, when it names an
/// interface, is waited for up to 30 s, the Linux launcher's bound, polled
/// each second, for the interface to hold an address, so an instance started
/// at boot does not fail while the network is still coming up. Every poll
/// that finds no address reports [`set_start_pending`] to the SCM. The
/// answer is dropped: the command is built over what exists once the wait
/// ends, failing closed when there is still nothing, the launch's own
/// refusal. A bind naming no interface, and one the grammar refuses, wait
/// for nothing.
fn wait_for_bind(id: &str, status: &ServiceStatusHandle) {
    let Some(ini) = pai_core::launch::instance_launch_ini(id).filter(|path| path.is_file()) else {
        return;
    };
    let section = pai_core::ini::read_section(&ini, "Server");
    let Some(text) = section.get("Bind") else {
        return;
    };
    let Ok(bind) = pai_core::bind::parse(text) else {
        return;
    };
    let _ = pai_core::bind::await_addresses_reporting(
        &bind,
        pai_core::bind::machine_interfaces,
        std::time::Duration::from_secs(30),
        std::thread::sleep,
        |report| set_start_pending(status, report),
    );
}

/// Where the launch with the arguments `args` answers. None for a `--port`
/// that is no listener.
fn launch_endpoint(args: &[String]) -> Option<Endpoint> {
    let port = match launch_flag(args, "--port") {
        Some(text) => text.parse::<u16>().ok().filter(|port| *port != 0)?,
        None => crate::server_cfg::DEFAULT_PORT as u16,
    };
    let host = crate::http::dial_host(launch_flag(args, "--host").unwrap_or_default());
    Some(Endpoint { host, port })
}

/// Why an engine that could not be held in its job does not start.
fn job_failed(id: &str, e: &std::io::Error) -> String {
    crate::strings::fill("manager-job-failed", &[&id, e])
}

/// Whether the engine at `ep` is ready: it answers so, and the port is its job's.
fn probe_ready(ep: &Endpoint, engine: Engine, job: &mut Job) -> bool {
    let health = match engine {
        Engine::LlamaCpp => health_of(&ep.host, ep.port, WAIT_READY_INTERVAL),
        Engine::Strata => strata_health_of(&ep.host, ep.port, WAIT_READY_INTERVAL),
    };
    // The owners are asked only of a port that answers ready.
    health == Health::Ready
        && engine_ready(
            health,
            &listener_owners(ep.port),
            &job.processes().unwrap_or_default(),
        )
}

/// The readiness wait of the engine held in `job`, on a thread
/// nothing joins: it sends [`End::Ready`] or [`End::NeverReady`] to the
/// service main, which alone reports to the SCM, and ends with nothing once
/// `child_over` is set. The control handler and the main loop never wait for
/// it.
fn watch_readiness(
    mut job: Job,
    endpoint: Option<Endpoint>,
    engine: Engine,
    child_over: Arc<AtomicBool>,
    tx: mpsc::Sender<End>,
) {
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let waited = wait_for_ready(
            &mut || {
                endpoint
                    .as_ref()
                    .is_some_and(|ep| probe_ready(ep, engine, &mut job))
            },
            &mut || child_over.load(Ordering::SeqCst),
            &mut |pause| std::thread::sleep(pause),
            &mut || started.elapsed(),
        );
        let _ = match waited {
            ReadyWait::Ready => tx.send(End::Ready),
            ReadyWait::Deadline => tx.send(End::NeverReady),
            ReadyWait::ChildEnded => Ok(()),
        };
    });
}

/// The process id of every listener on the TCP port `port`, IPv4 and IPv6.
/// A table that cannot be read gives an empty list: no owner is known.
fn listener_owners(port: u16) -> Vec<u32> {
    let (Some(v4), Some(v6)) = (tcp_listeners(AF_INET), tcp_listeners(AF_INET6)) else {
        return Vec::new();
    };
    // The port is in network byte order in the low 16 bits.
    let on_port = |local: u32| u16::from_be(local as u16) == port;
    // SAFETY: each buffer holds the table of its family, a count followed by
    // that many rows.
    let (v4, v6) = unsafe {
        let v4 = v4.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
        let v6 = v6.as_ptr().cast::<MIB_TCP6TABLE_OWNER_PID>();
        (
            std::slice::from_raw_parts(
                std::ptr::addr_of!((*v4).table).cast::<MIB_TCPROW_OWNER_PID>(),
                (*v4).dwNumEntries as usize,
            ),
            std::slice::from_raw_parts(
                std::ptr::addr_of!((*v6).table).cast::<MIB_TCP6ROW_OWNER_PID>(),
                (*v6).dwNumEntries as usize,
            ),
        )
    };
    let v4 = v4.iter().map(|row| (row.dwLocalPort, row.dwOwningPid));
    let v6 = v6.iter().map(|row| (row.dwLocalPort, row.dwOwningPid));
    v4.chain(v6)
        .filter(|&(local, _)| on_port(local))
        .map(|(_, owner)| owner)
        .collect()
}

/// `GetExtendedTcpTable`'s listeners of address family `family`, with their
/// owning process ids; `u32`s for the table's alignment.
fn tcp_listeners(family: u16) -> Option<Vec<u32>> {
    let mut table: Vec<u32> = Vec::new();
    let mut size = 0u32;
    // The table can grow between the call that sizes it and the next one.
    for _ in 0..5 {
        let buffer = if table.is_empty() {
            std::ptr::null_mut()
        } else {
            table.as_mut_ptr().cast()
        };
        // SAFETY: a null buffer, or one of at least `size` bytes.
        let code = unsafe {
            GetExtendedTcpTable(
                buffer,
                &mut size,
                0,
                u32::from(family),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match code {
            NO_ERROR if !table.is_empty() => return Some(table),
            NO_ERROR | ERROR_INSUFFICIENT_BUFFER => {
                table = vec![0; (size as usize).div_ceil(4).max(1)];
                size = (table.len() * 4) as u32;
            }
            _ => return None,
        }
    }
    None
}

/// The exit code of an instance service's run: [`exit_code`], but an engine
/// that was never ready and was not asked to stop reads failed with code 0
/// too.
fn final_exit_code(requested: bool, ready: bool, child: Option<i32>) -> ServiceExitCode {
    if !requested && !ready && matches!(child, None | Some(0)) {
        ServiceExitCode::ServiceSpecific(ready_deadline_report().1)
    } else {
        exit_code(requested, child)
    }
}

/// The SCM's exit code for [`exit_report`].
fn exit_code(requested: bool, child: Option<i32>) -> ServiceExitCode {
    match exit_report(requested, child) {
        (ERROR_SERVICE_SPECIFIC_ERROR, code) => ServiceExitCode::ServiceSpecific(code),
        (win32, _) => ServiceExitCode::Win32(win32),
    }
}

/// The control handler of service `name`: `ends` says which controls end its
/// run, and such a control is sent on `tx`. The rule comes from the caller
/// because the two services part there: an instance ends on the
/// Preshutdown of a system shutdown and saves then, the manager's own
/// service ends on the Stop only. The handler only signals, the SCM wants
/// it back at once (at the most 30 s, HandlerEx Remarks); the work belongs
/// to the service main.
fn register(
    name: &str,
    tx: mpsc::Sender<End>,
    ends: fn(u32) -> bool,
) -> windows_service::Result<ServiceStatusHandle> {
    service_control_handler::register(name, move |control| {
        if ends(control.raw_service_control_type()) {
            // Every control the caller counts as the end of the run
            // signals the same stop.
            let _ = tx.send(End::Stop);
            ServiceControlHandlerResult::NoError
        } else {
            match control {
                // The mark of a ready engine: accepted, and does nothing.
                ServiceControl::Interrogate | ServiceControl::ParamChange => {
                    ServiceControlHandlerResult::NoError
                }
                _ => ServiceControlHandlerResult::NotImplemented,
            }
        }
    })
}

/// Report `state` to the SCM, `checkpoint` while a stop is pending: a
/// long stop must raise it within every announced hint. The
/// `controls_accepted` of a running service are the caller's `accept`
/// (the instance's and the manager's differ), and a service that is not
/// running reports none.
fn set(
    status: &ServiceStatusHandle,
    state: ServiceState,
    exit_code: ServiceExitCode,
    checkpoint: u32,
    accept: fn(bool) -> u32,
) {
    let pending = state == ServiceState::StopPending;
    let _ = status.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: ServiceControlAccept::from_bits_truncate(accept(
            state == ServiceState::Running,
        )),
        exit_code,
        checkpoint: if pending { checkpoint } else { 0 },
        wait_hint: if pending {
            STOP_WAIT_HINT
        } else {
            Duration::ZERO
        },
        process_id: None,
    });
}

/// Report `SERVICE_START_PENDING` to the SCM (BL3d, the launcher's wait):
/// the checkpoint and the wait hint come from the report, and the service,
/// not running yet, accepts no control, as [`controls_accepted`] answers
/// for a service that is not running.
fn set_start_pending(status: &ServiceStatusHandle, report: pai_core::bind::StartPending) {
    let _ = status.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::StartPending,
        controls_accepted: ServiceControlAccept::from_bits_truncate(controls_accepted(false)),
        exit_code: ServiceExitCode::NO_ERROR,
        checkpoint: report.checkpoint,
        wait_hint: report.wait_hint,
        process_id: None,
    });
}

fn is_console(e: &windows_service::Error) -> bool {
    matches!(e, windows_service::Error::Winapi(io) if io.raw_os_error() == Some(NOT_A_SERVICE))
}

fn io_error(e: windows_service::Error) -> std::io::Error {
    match e {
        windows_service::Error::Winapi(io) => io,
        other => std::io::Error::other(other),
    }
}

/// A poisoned lock is taken over: what it guards is a hand-over slot.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// At the end: the text pins read this file up to its first test module.
#[cfg(test)]
#[path = "entry_tests.rs"]
mod tests;
