//! The command line of `pai-manager`, the runtime service binary that
//! runs llama-server instances as services. `run-instance <id>` is what the
//! unit `llama.cpp@<id>` runs: it launches instance `id`
//! (`launch::instance_command`). `save-slots <id>` is that unit's `ExecStop=`
//! on Linux: it saves the conversation snapshots of the instance being
//! stopped. `wait-ready <id>` is that unit's `ExecStartPost=` on Linux: the
//! start job ends when the instance's router answers `GET /health` (slice RS1).
//! `serve` is the manager's own service: the
//! D-Bus interface on the system bus (`manager::dbus`, Linux only).

#[cfg(target_os = "linux")]
mod accounts;
// The sinks for the log of who acted, the service installs on `with_log`.
pub mod action_log;
// The gateway's API key verbs (ARCHITECTURE.md "The gateway (R11").
pub mod api_keys;
#[cfg(target_os = "linux")]
pub mod dbus;
// GW6c: `EngineSync`, the switcher's round and the manager as its node.
pub mod engine_sync;
// FW1: the rules of Windows Firewall, decided here and run by `windows/firewall.rs`.
#[cfg(any(windows, test))]
pub mod firewall;
mod gateway;
pub mod listener;
pub mod models_dir_probe;
pub mod pipe;
pub mod rekey;
pub mod rekey_instance;
pub mod service;
// GW6b: the switch of engines in an exclusive group, pure logic.
pub mod switcher;
// The `vulkan-probe` child: the node's Vulkan drivers, printed by the child the
// manager spawns to read them.
pub mod vulkan_child;
// The Windows side's decisions, OS-neutral (the Win32 glue is cfg(windows)).
pub mod windows;
// CM8 (ARCHITECTURE.md "DW1 to DW7 and the dedup key"): the `probe-write`
// child is retired; what is left is the group list the download, removal and
// adoption children share.
pub mod group_list;
// CM3 (ARCHITECTURE.md "An instance serves only its own model profiles"): the
// manager's model downloads, the job's placement, profile and origin row.
pub mod download;
// CM3b (ARCHITECTURE.md "An instance serves only its own model profiles"): the linked files of
// a model profile and the delete that takes them with it.
pub mod remove_files;
// CM5 (ARCHITECTURE.md "An instance serves only its own model profiles"): the one-time
// adoption of the Hugging Face cache folders of ModelsDir (decision 7).
pub mod adopt;
mod neutral;
mod strata_prepare;
mod strata_scan;

/// A parsed `pai-manager` command line.
#[derive(Debug, PartialEq, Eq)]
pub enum ManagerCommand {
    /// `run-instance <id>`.
    RunInstance(String),
    /// `run-instance strata <id>` (S6a): the Strata instance `<id>`.
    RunStrata(String),
    /// `save-slots <id>`: the instance unit's `ExecStop=` on Linux, saving
    /// the conversation snapshots of the instance being stopped.
    SaveSlots(String),
    /// `wait-ready <id>`: the instance unit's `ExecStartPost=` on Linux. The
    /// start job ends when the instance's router answers `GET /health` with
    /// 200 (slice RS1, ARCHITECTURE.md "An instance is started once its router
    /// answers").
    WaitReady(String),
    /// `restore-slots <id>`: the helper `wait-ready` starts once the router
    /// answers 200, restoring the snapshots of the instance.
    RestoreSlots(String),
    /// `serve`: the D-Bus / named-pipe service entry.
    Serve,
    /// `observer`: the log screen's reader, the observer role of this binary
    /// (LV2, ARCHITECTURE.md "LV: the log screen"). Linux only: elsewhere the
    /// command answers `not-on-this-os`.
    Observer,
    /// `uninstall-services`: stop and delete every instance's service (the
    /// MSI, when it removes or repairs the manager's files).
    UninstallServices,
    /// `vulkan-probe`: the child the manager spawns to read the Vulkan driver of
    /// each GPU, printing one JSON document on stdout (ARCHITECTURE.md "About
    /// and node info", AN2). A hidden subcommand: the manager runs it, nobody
    /// types it, so the usage text does not name it.
    VulkanProbe,
    /// `download-job <repo> <file> <sidecars> <models_dir>`: the hidden child
    /// `download::DownloadSpawner` runs as the instance account (CM3). It
    /// fetches the files and prints its progress and its result on stdout.
    /// Nobody types it, so the usage text does not name it.
    DownloadJob(String, String, String, std::path::PathBuf),
    /// `remove-files <models_dir> <file>...`: the hidden child
    /// `remove_files::RemoveSpawner` runs as the instance account (CM3b). It
    /// removes the files and prints its report on stdout. Nobody types it, so
    /// the usage text does not name it.
    RemoveFiles(std::path::PathBuf, Vec<std::path::PathBuf>),
    /// `adopt-cache <models_dir> <repo_dir>`: the hidden child
    /// `adopt::AdoptSpawner` runs as the instance account (CM5). It adopts one
    /// cache repository and prints its placed files on stdout. Nobody types
    /// it, so the usage text does not name it.
    AdoptCache(std::path::PathBuf, std::path::PathBuf),
    /// `probe-models-dir <folder>`: the hidden child
    /// `models_dir_probe::ModelsDirProbeSpawner` runs as the instance account
    /// (NS6a). It lists the folder, creates and removes a probe file and
    /// answers its exit code. Nobody types it, so the usage text does not name
    /// it.
    ProbeModelsDir(std::path::PathBuf),
    /// `open-strata-state`: the uninstall opens Strata's state folder before
    /// deleting it. Nobody types it, so the usage text does not name it.
    OpenStrataState,
}

/// Opens Strata's state folder under `program_data` with `open`; a folder that
/// is not there is not made.
pub fn open_strata_state(
    program_data: &std::path::Path,
    open: &mut dyn FnMut(&std::path::Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let state = pai_core::paths::windows_strata_dirs(program_data).state;
    if !state.is_dir() {
        return Ok(());
    }
    open(&state)
}

/// Why a command line was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum ArgsError {
    /// No subcommand at all.
    NoCommand,
    /// A subcommand that does not exist.
    UnknownCommand(String),
    /// `run-instance` or `save-slots` without its id.
    MissingId,
    /// The first argument past a complete command.
    ExtraArgument(String),
    /// `download-job`, `remove-files`, `adopt-cache` or `probe-models-dir`
    /// without its arguments.
    MissingFolder,
}

/// Parse the arguments after the program name.
pub fn parse_args(args: &[String]) -> Result<ManagerCommand, ArgsError> {
    let (command, rest) = args.split_first().ok_or(ArgsError::NoCommand)?;
    if command == "serve" {
        if let Some(arg) = rest.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::Serve);
    }
    if command == "observer" {
        if let Some(arg) = rest.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::Observer);
    }
    if command == "uninstall-services" {
        if let Some(arg) = rest.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::UninstallServices);
    }
    if command == "open-strata-state" {
        if let Some(arg) = rest.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::OpenStrataState);
    }
    if command == "vulkan-probe" {
        if let Some(arg) = rest.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::VulkanProbe);
    }
    if command == "download-job" {
        let mut args = rest.iter();
        let (Some(repo), Some(file), Some(sidecars), Some(models_dir)) =
            (args.next(), args.next(), args.next(), args.next())
        else {
            return Err(ArgsError::MissingFolder);
        };
        if let Some(arg) = args.next() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::DownloadJob(
            repo.clone(),
            file.clone(),
            sidecars.clone(),
            std::path::PathBuf::from(models_dir),
        ));
    }
    if command == "remove-files" {
        let mut args = rest.iter();
        let (Some(models_dir), Some(first)) = (args.next(), args.next()) else {
            return Err(ArgsError::MissingFolder);
        };
        let mut files = vec![std::path::PathBuf::from(first)];
        files.extend(args.map(std::path::PathBuf::from));
        return Ok(ManagerCommand::RemoveFiles(
            std::path::PathBuf::from(models_dir),
            files,
        ));
    }
    if command == "adopt-cache" {
        let mut args = rest.iter();
        let (Some(models_dir), Some(repo_dir)) = (args.next(), args.next()) else {
            return Err(ArgsError::MissingFolder);
        };
        if let Some(arg) = args.next() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::AdoptCache(
            std::path::PathBuf::from(models_dir),
            std::path::PathBuf::from(repo_dir),
        ));
    }
    if command == "probe-models-dir" {
        let mut args = rest.iter();
        let Some(folder) = args.next() else {
            return Err(ArgsError::MissingFolder);
        };
        if let Some(arg) = args.next() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::ProbeModelsDir(std::path::PathBuf::from(
            folder,
        )));
    }
    if command == "save-slots" {
        let (id, extra) = rest.split_first().ok_or(ArgsError::MissingId)?;
        if let Some(arg) = extra.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::SaveSlots(id.clone()));
    }
    if command == "restore-slots" {
        let (id, extra) = rest.split_first().ok_or(ArgsError::MissingId)?;
        if let Some(arg) = extra.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::RestoreSlots(id.clone()));
    }
    if command == "wait-ready" {
        let (id, extra) = rest.split_first().ok_or(ArgsError::MissingId)?;
        if let Some(arg) = extra.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::WaitReady(id.clone()));
    }
    if command != "run-instance" {
        return Err(ArgsError::UnknownCommand(command.clone()));
    }
    if rest.first().map(String::as_str) == Some("strata") {
        let (id, extra) = rest[1..].split_first().ok_or(ArgsError::MissingId)?;
        if let Some(arg) = extra.first() {
            return Err(ArgsError::ExtraArgument(arg.clone()));
        }
        return Ok(ManagerCommand::RunStrata(id.clone()));
    }
    let (id, extra) = rest.split_first().ok_or(ArgsError::MissingId)?;
    if let Some(arg) = extra.first() {
        return Err(ArgsError::ExtraArgument(arg.clone()));
    }
    Ok(ManagerCommand::RunInstance(id.clone()))
}

/// The notice a refused `[Node] ModelsDir` leaves on each models-folder read
/// (ARCHITECTURE.md (7)), the value as written.
pub fn models_dir_refused_message(value: &str) -> String {
    use crate::strings;
    strings::fill("node-models-dir-refused", &[&value])
}

/// The notice of a record `SetInstanceTurns` changed and could not put back after its other
/// write failed.
pub fn turns_not_put_back_message(path: &std::path::Path, error: &std::io::Error) -> String {
    use crate::strings;
    strings::fill(
        "turns-not-put-back",
        &[&path.display().to_string(), &error.to_string()],
    )
}

/// The line the manager prints for a failure of its services' sync: the
/// SCM itself, or the service of the instance it names.
pub fn sync_failure_message(failure: &windows::SyncFailure) -> String {
    use crate::strings;
    let detail = |e: &service::ServiceError| {
        service::error_reply(&service::ManagerError::Service(e.clone())).1
    };
    match failure {
        windows::SyncFailure::Scm(e) => strings::fill("manager-scm-sync-failed", &[&detail(e)]),
        windows::SyncFailure::Instance(id, e) => {
            strings::fill("manager-service-sync-failed", &[id, &detail(e)])
        }
    }
}

/// The argv bytes of a process, as Linux writes them: `/proc/<pid>/cmdline`,
/// NUL after every argument.
#[cfg(target_os = "linux")]
fn proc_cmdline(pid: u32) -> std::io::Result<Vec<u8>> {
    let path = std::path::Path::new("/proc")
        .join(pid.to_string())
        .join("cmdline");
    std::fs::read(path)
}

/// The argv of the main process systemd names, read out of its
/// `/proc/<pid>/cmdline` (Linux): no pid, one that is no number, a process
/// whose entry cannot be read (it exited in between), is no argv to read.
/// `$MAINPID` is systemd's own: unset when it knows the main process is already
/// gone, so a crash leaves nothing to read.
#[cfg(target_os = "linux")]
fn mainpid_args<R>(mainpid: Option<&str>, read_cmdline: R) -> Option<Vec<String>>
where
    R: Fn(u32) -> std::io::Result<Vec<u8>>,
{
    let pid: u32 = mainpid?.parse().ok()?;
    let bytes = read_cmdline(pid).ok()?;
    // `/proc/<pid>/cmdline` is the argv, NUL after every argument: split on
    // the NULs and drop the empty fields (the separators and the trailer).
    Some(
        bytes
            .split(|byte| *byte == 0)
            .filter(|field| !field.is_empty())
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect(),
    )
}

/// The port and state folder of the instance being stopped, read out of the
/// main process's own `/proc/<pid>/cmdline` (Linux, the unit's `ExecStop=`).
///
/// The target is the launch itself (`slot_target`): the port and folder the
/// instance was started with, and a launch without `--slot-save-path` had
/// snapshots off, whatever `server.ini` says now. The state folder of
/// `server.ini` is never a fallback, it is not where a running engine writes.
#[cfg(target_os = "linux")]
fn save_slots_target(
    mainpid: Option<&str>,
    read_cmdline: impl Fn(u32) -> std::io::Result<Vec<u8>>,
) -> Option<(pai_core::http::Endpoint, std::path::PathBuf)> {
    let args = mainpid_args(mainpid, read_cmdline)?;
    crate::slot_save::slot_target(&args)
}

/// What one `GET /health` of the instance's router answered (slice RS1).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Health {
    /// 200: the router answers, the instance is ready.
    Ready,
    /// 503: the router is up and still loading.
    Loading,
    /// No answer at all: the port refuses the connection, the request is cut
    /// short, the reply is unreadable.
    Unreachable,
}

/// The poll's interval, the design's 2 s between two reads.
pub const WAIT_READY_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

/// The poll's deadline, the design's 10 min: past it the start fails, with the
/// unit's `TimeoutStartSec=` (slice RS2) as the backstop behind it.
pub const WAIT_READY_DEADLINE: std::time::Duration = std::time::Duration::from_secs(600);

/// The restore's budget, one deadline for the whole run, loads included (the
/// design's 900 s).
pub const RESTORE_BUDGET: std::time::Duration = std::time::Duration::from_secs(900);

/// How a Windows instance's restore wait ended.
#[derive(Debug, PartialEq, Eq)]
pub enum RestoreWait {
    /// A 200 came, and the restore ran once.
    Restored,
    /// The 10 minutes passed without a 200: nothing restored, nothing said.
    Deadline,
    /// The child ended first: nothing restored, nothing said.
    ChildEnded,
}

/// One journal line, whole and with its newline, in one write so the child's
/// output sharing the file cannot land in its middle. A closed stream answers
/// nothing: a line that cannot be written is no reason to stop the run.
pub fn write_line(out: &mut dyn std::io::Write, line: &str) {
    let _ = out.write_all(format!("{line}\n").as_bytes());
}

/// The restore wait of a Windows instance: probe `ready` at once and then every
/// `WAIT_READY_INTERVAL`. A 200 runs `restore` once with `RESTORE_BUDGET`; a
/// child that ended ends the wait; past `WAIT_READY_DEADLINE` it gives up with
/// nothing restored. The clock, the pause and the probes are arguments, so a
/// test runs the ten minutes with no real wait.
pub fn restore_when_ready(
    ready: &mut dyn FnMut() -> bool,
    child_ended: &mut dyn FnMut() -> bool,
    sleep: &mut dyn FnMut(std::time::Duration),
    elapsed: &mut dyn FnMut() -> std::time::Duration,
    restore: &mut dyn FnMut(std::time::Duration),
) -> RestoreWait {
    loop {
        if child_ended() {
            return RestoreWait::ChildEnded;
        }
        if ready() {
            restore(RESTORE_BUDGET);
            return RestoreWait::Restored;
        }
        if elapsed() >= WAIT_READY_DEADLINE {
            return RestoreWait::Deadline;
        }
        sleep(WAIT_READY_INTERVAL);
    }
}

/// The helper `wait-ready` starts after a 200 of a launch with snapshots: this
/// binary as `restore-slots <id>`. It inherits `$MAINPID`, the only way it finds
/// the launch, reads no stdin, and writes to the journal like its parent.
#[cfg(target_os = "linux")]
pub fn restore_helper_command(id: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap_or_default());
    cmd.args(["restore-slots", id])
        .stdin(std::process::Stdio::null());
    cmd
}

/// `restore-slots`: the helper's one run. The launch's argv is read through
/// `$MAINPID`; a launch with no `--slot-save-path` has nothing to restore and
/// asks its router nothing. The lines and the transfers go to the journal the
/// way `save-slots` prints them. Always 0: a restore that fails leaves its dump
/// in place for the next start.
#[cfg(target_os = "linux")]
pub fn restore_slots<R>(mainpid: Option<&str>, read_cmdline: R) -> i32
where
    R: Fn(u32) -> std::io::Result<Vec<u8>>,
{
    let Some(args) = mainpid_args(mainpid, &read_cmdline) else {
        return 0;
    };
    let Some((ep, dir)) = crate::slot_save::slot_target(&args) else {
        return 0;
    };
    let (restored, lines) = pai_core::slot_restore::restore_startup(ep, &dir, RESTORE_BUDGET);
    let mut err = std::io::stderr();
    for line in &lines {
        write_line(&mut err, line);
    }
    for t in &restored {
        write_line(
            &mut err,
            &crate::strings::fill("snapshot-restored", &[&t.describe()]),
        );
    }
    0
}

/// One `GET /health` on `<host>:<port>`, mapped to `Health`.
pub fn health_of(host: &str, port: u16, timeout: std::time::Duration) -> Health {
    match crate::http::request_host(host, port, "GET", "/health", None, timeout) {
        Ok(res) if res.status == 200 => Health::Ready,
        // The router answers and is not ready: 503 is its "still loading", any
        // other status is a router up and not serving yet. Both are retried,
        // only a 200 is the ready.
        Ok(_) => Health::Loading,
        Err(_) => Health::Unreachable,
    }
}

/// `GET /health` of a Strata instance on `<host>:<port>`, mapped to `Health`: ready only for
/// `loaded: true` (`ARCHITECTURE.md`, "Strata as the second engine", (3)).
pub fn strata_health_of(host: &str, port: u16, timeout: std::time::Duration) -> Health {
    match crate::http::request_host(host, port, "GET", "/health", None, timeout) {
        Ok(res) if res.status == 200 && pai_core::strata_cfg::health_is_ready(&res.body) => {
            Health::Ready
        }
        Ok(_) => Health::Loading,
        Err(_) => Health::Unreachable,
    }
}

/// Why `wait-ready` did not become ready. The caller turns it into the journal
/// line of the failed start, naming the instance.
#[derive(Debug, PartialEq, Eq)]
pub enum ReadyFailure {
    /// There is nothing to poll: no `$MAINPID`, one that is no number, a
    /// process whose cmdline cannot be read, a cmdline naming a port that is no
    /// listener.
    NoPort,
    /// The router never answered 200 within the deadline.
    Deadline { attempts: u32 },
}

/// The value of a launch flag in its space form, the LAST occurrence when the
/// flag appears twice (the engine keeps the last), as `slot_save` reads it: a
/// flag with nothing after it has no value.
#[cfg(any(target_os = "linux", windows))]
fn launch_flag<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .rev()
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].as_str())
}

/// What the main process's argv says about where the readiness check asks. The
/// unit is `Type=exec`, so the argv of the first rounds is the manager's own
/// (`pai-manager run-instance <id>`): the engine's argv, named by its argv[0],
/// is the only one that says where a router answers.
#[cfg(target_os = "linux")]
enum LaunchTarget {
    /// The engine's argv: the address and port to ask.
    Engine(String, u16),
    /// argv[0] is no `llama-server`: the main process has not become the engine,
    /// so this round has nothing to ask and is counted not ready, retried like
    /// a 503. The engine's default port is no port to knock on here: any
    /// listener answering 200 there (another instance, a foreign server) is not
    /// this instance being ready.
    NotEngine,
    /// The engine's argv names a `--port` that is no listener (`0`, a value
    /// that is no number): the launch cannot answer anywhere, and reading its
    /// argv again changes nothing.
    NoPort,
}

/// Whether argv[0] is the engine: the instance's main process becomes
/// llama-server, so its basename names it (`paths::binary_name` is the
/// project's name of that program).
#[cfg(target_os = "linux")]
fn argv0_is_engine(args: &[String]) -> bool {
    let engine = crate::paths::binary_name("llama-server");
    args.first().is_some_and(|argv0| {
        std::path::Path::new(argv0)
            .file_name()
            .is_some_and(|name| name == engine.as_str())
    })
}

/// Whether the argv is Strata's python process (`strata.py serve ...`, the exec chain of
/// `bin/strata`, ARCHITECTURE.md "S6 decisions" 3).
#[cfg(target_os = "linux")]
fn is_strata_serve(args: &[String]) -> bool {
    args.get(1).is_some_and(|script| {
        std::path::Path::new(script)
            .file_name()
            .is_some_and(|name| name == "strata.py")
    }) && args.get(2).map(String::as_str) == Some("serve")
}

/// Where the readiness check asks, out of the launch's argv.
///
/// Only the engine's argv is asked anything at all (`argv0_is_engine`): the
/// address and the port come from what the engine was launched with.
///
/// The port is the LAST `--port` in the space form `launch.rs` writes, as
/// `slot_save::slot_target` reads the same argv, so the readiness and the save
/// ask the same port of the same launch; no `--port` is the engine's own
/// default, `server_cfg::DEFAULT_PORT`. A `--port=8123` the framework did not
/// build names no port, so it is the default too.
///
/// The address is the launch's `--host`, the address the engine bound.
/// `0.0.0.0` and `::` are bound everywhere and are no destination, so they are
/// polled on loopback, the address that reaches every binding; a launch with no
/// `--host` is polled there too.
///
/// `NoPort` is a `--port` that is no listener (`0`, a value that is no number):
/// the launch cannot answer anywhere, and reading its argv again changes
/// nothing.
#[cfg(target_os = "linux")]
fn launch_target(args: &[String]) -> LaunchTarget {
    let strata = is_strata_serve(args);
    if !strata && !argv0_is_engine(args) {
        return LaunchTarget::NotEngine;
    }
    let port = match launch_flag(args, "--port") {
        // A port the launch named must be a listener.
        Some(text) => match text.parse::<u16>().ok().filter(|port| *port != 0) {
            Some(port) => port,
            None => return LaunchTarget::NoPort,
        },
        // Strata's serve always names its port; llama's default is no Strata port.
        None if strata => return LaunchTarget::NoPort,
        None => crate::server_cfg::DEFAULT_PORT as u16,
    };
    let host = crate::http::dial_host(launch_flag(args, "--host").unwrap_or_default());
    LaunchTarget::Engine(host, port)
}

/// `wait-ready`: `GET /health` on the address and port of the launch every
/// `interval` until it answers 200 from the instance's own listener (`owns`:
/// the listening socket on the port is one of `$MAINPID`'s descriptors),
/// giving up at `deadline`. A foreign listener's 200 is a round not ready,
/// retried to the deadline. The launch's argv
/// is read out of `$MAINPID`'s `/proc` entry again on every round: the unit is
/// `Type=exec`, so the first read is `pai-manager run-instance <id>`, which is
/// no engine and names no port, and a later one is the engine's. A round whose
/// argv is not the engine's asks nothing and is counted not ready, retried to
/// the deadline. The `/proc` read, the clock and the HTTP read are arguments,
/// so a test drives the 10 minutes and the 2 seconds with no real wait.
/// On the 200 of a launch that carries `--slot-save-path`, `launch` runs once
/// (the restore helper); its `Err` is one printed line and the exit stays 0.
/// `wait-ready` never waits for it.
#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
pub fn wait_ready<C, S, H, O, R, L>(
    mainpid: Option<&str>,
    read_cmdline: R,
    mut elapsed: C,
    mut sleep: S,
    mut health: H,
    // The socket question (BLs1): whether the listening socket on the port is
    // one of the main process's descriptors.
    mut owns: O,
    interval: std::time::Duration,
    deadline: std::time::Duration,
    mut launch: L,
) -> Result<(), ReadyFailure>
where
    C: FnMut() -> std::time::Duration,
    S: FnMut(std::time::Duration),
    H: FnMut(&str, u16) -> Health,
    O: FnMut(u32, u16) -> bool,
    R: Fn(u32) -> std::io::Result<Vec<u8>>,
    L: FnMut() -> Result<(), String>,
{
    let mut attempts = 0u32;
    // `$MAINPID` as the number it is: `mainpid_args` has just read the argv
    // with it, so every round below asks `owns` of it.
    let pid = mainpid.and_then(|mainpid| mainpid.parse().ok());
    loop {
        // A main process systemd no longer names is a start that is over: the
        // poll has nothing left to ask, so it fails at once.
        let args = mainpid_args(mainpid, &read_cmdline).ok_or(ReadyFailure::NoPort)?;
        match launch_target(&args) {
            LaunchTarget::NoPort => return Err(ReadyFailure::NoPort),
            // The main process is not the engine yet: the round asks nothing and
            // is the start still loading, not a start with nothing to check.
            LaunchTarget::NotEngine => {}
            LaunchTarget::Engine(host, port) => {
                attempts += 1;
                // BLs1: the 200 counts only when the listening socket on the
                // port is one of $MAINPID's descriptors; a foreign listener's
                // 200 is a round not ready, retried to the deadline.
                if health(&host, port) == Health::Ready && pid.is_some_and(|pid| owns(pid, port)) {
                    if crate::slot_save::slot_target(&args).is_some() {
                        if let Err(line) = launch() {
                            write_line(&mut std::io::stderr(), &line);
                        }
                    }
                    return Ok(());
                }
            }
        }
        // A round that is not the ready is retried until the deadline, a cmdline
        // that is not the engine's included: the last one is the read that finds
        // the clock spent, so no sleep runs past it.
        if elapsed() >= deadline {
            return Err(ReadyFailure::Deadline { attempts });
        }
        sleep(interval);
    }
}

/// The llama-server launch of instance `id`: the engine's exe and its
/// command, or the message of why there is none, the one line the journal
/// keeps on Linux and the instance's log on Windows. The bind resolves over
/// this moment's interfaces, with no wait, so a bind naming an interface
/// with no address fails closed here: the Linux launcher waits before this
/// call, the Windows service waits and calls it again after the wait
/// (`instance_main`, BL3d).
pub(crate) fn instance_launch(
    id: &str,
) -> Result<(std::path::PathBuf, std::process::Command), String> {
    use crate::launch::LaunchError;
    crate::paths::llama_server_exe()
        .ok_or_else(|| {
            let name = crate::paths::binary_name("llama-server");
            crate::strings::fill("binary-not-found", &[&name])
        })
        .and_then(|exe| {
            crate::launch::instance_command(id, &exe)
                .map_err(|e| match e {
                    LaunchError::InvalidId => crate::strings::fill("manager-invalid-id", &[&id]),
                    LaunchError::NoConfig(p) => {
                        crate::strings::fill("manager-no-config", &[&p.display(), &id])
                    }
                    LaunchError::NoModelProfiles => {
                        // The instance reads its render, never the pool: the
                        // message names the file that has no model profile
                        // section.
                        let model_profiles =
                            crate::paths::instance_models(id).unwrap_or_else(|| {
                                crate::paths::engine_config_dir().join("models.ini")
                            });
                        crate::strings::fill(
                            "manager-no-model-profiles",
                            &[&model_profiles.display()],
                        )
                    }
                    LaunchError::StateDir(p, kind) => {
                        crate::strings::fill("manager-state-dir", &[&p.display(), &kind])
                    }
                    LaunchError::BindNoAddress(bind) => {
                        crate::strings::fill("manager-bind-no-address", &[&bind, &id])
                    }
                })
                .map(|cmd| (exe, cmd))
        })
}

/// What the launch of a Strata instance reads (`ARCHITECTURE.md`, "S6 decisions" 2 to 5): the
/// record's port and bind choice, the server profile the instance profile names, the one Shadow
/// switched on with its model profile, and the node's models folder. Nothing is written.
pub struct StrataGathered {
    pub install: std::path::PathBuf,
    pub server: pai_core::strata_cfg::StrataServer,
    pub profile: std::collections::BTreeMap<String, String>,
    pub original: String,
    pub shadow_keys: std::collections::BTreeMap<String, String>,
    pub port: u16,
    pub bind_text: String,
    pub models: std::path::PathBuf,
    /// The `model` line of `applied` for this launch.
    pub model_line: String,
}

/// What [`strata_gather`] refuses: a keyed check of the render (the one-model rule, the server
/// profile's backend), or the text of a file or a folder the launch reports as it is.
pub enum StrataGatherError {
    Refused(pai_core::checks::Refusal),
    Text(String),
}

impl StrataGatherError {
    /// The one line a refusal of the launch is.
    pub fn text(self) -> String {
        match self {
            StrataGatherError::Refused(refusal) => refusal.text(),
            StrataGatherError::Text(text) => text,
        }
    }
}

impl From<pai_core::checks::Refusal> for StrataGatherError {
    fn from(refusal: pai_core::checks::Refusal) -> Self {
        StrataGatherError::Refused(refusal)
    }
}

impl From<String> for StrataGatherError {
    fn from(text: String) -> Self {
        StrataGatherError::Text(text)
    }
}

/// The backend packages of Strata's install: the folders under `install` that hold an engine,
/// sorted (S6c's create judges a server profile's backend against them too).
pub fn strata_installed_backends(install: &std::path::Path) -> Vec<String> {
    strata_installed_backends_for(pai_core::strata_cfg::Layout::HOST, install)
}

/// [`strata_installed_backends`] for the install tree of `layout`, which says what marks an
/// engine: `bin/strata`, or on Windows the Terminal's private Python.
pub fn strata_installed_backends_for(
    layout: pai_core::strata_cfg::Layout,
    install: &std::path::Path,
) -> Vec<String> {
    let marker = match layout {
        pai_core::strata_cfg::Layout::Linux => "bin/strata",
        pai_core::strata_cfg::Layout::Windows => "terminal/current/python/python.exe",
    };
    let mut backends: Vec<String> = std::fs::read_dir(install)
        .map(|dirs| {
            dirs.filter_map(Result::ok)
                .filter(|d| d.path().join(marker).is_file())
                .map(|d| d.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    backends.sort();
    backends
}

/// One section of an INI file `file` under the name `name`: its keys, `None` when the file holds none.
fn ini_section(
    file: &std::path::Path,
    name: &str,
) -> Option<std::collections::BTreeMap<String, String>> {
    pai_core::ini::read_all(file)
        .into_iter()
        .find(|s| s.id == name)
        .map(|s| s.keys)
}

/// What Strata's instance profile `profile_name` serves, for the instance `id` (`ARCHITECTURE.md`,
/// "S6 decisions" 2 to 5): the server profile it names, its one enabled Shadow's keys and the model
/// profile that Shadow is the Shadow of, with that profile's keys. The one-model rule applies. Read
/// from Strata's folder `config` alone: no install folder and no backend, so the launch and the
/// gateway's row name the same model whatever is installed (S7a).
pub struct StrataServing {
    pub server: String,
    pub server_text: String,
    pub original: String,
    /// The id of that Shadow's entry: the configuration.
    pub entry: String,
    pub shadow_keys: std::collections::BTreeMap<String, String>,
    pub profile: std::collections::BTreeMap<String, String>,
}

impl StrataServing {
    /// The name the model is served under (the render's `model_name`): the Shadow's display-name,
    /// else the original model profile's, else the original's id.
    pub fn served_name(&self) -> String {
        self.shadow_keys
            .get("display-name")
            .or_else(|| self.profile.get("display-name"))
            .cloned()
            .unwrap_or_else(|| self.original.clone())
    }
}

/// The [`StrataServing`] of the instance `id` whose instance profile is `profile_name`, read from
/// Strata's folder `config`.
pub fn strata_serving(
    config: &std::path::Path,
    id: &str,
    profile_name: &str,
) -> Result<StrataServing, StrataGatherError> {
    use crate::strings;
    use pai_core::{ini, strata_cfg};
    use std::collections::BTreeMap;
    use std::path::Path;

    let no_config = |file: &Path| strings::fill("manager-no-config", &[&file.display(), &id]);
    let profiles_file = config.join("instance-profiles.ini");
    let profiles = ini::read_all(&profiles_file);
    let server = profiles
        .iter()
        .find(|s| s.id == profile_name)
        .and_then(|s| s.keys.get("ServerProfile"))
        .map(|s| s.trim().to_string())
        .filter(|name| crate::paths::valid_instance_id(name))
        .ok_or_else(|| no_config(&profiles_file))?;
    let on: Vec<&ini::Section> = profiles
        .iter()
        .filter(|s| {
            s.id.split_once('/').is_some_and(|(p, _)| p == profile_name)
                && s.keys.get("enabled").is_none_or(|v| v.trim() != "false")
        })
        .collect();
    strata_cfg::check_one_model(on.len())?;
    let shadow = on
        .first()
        .ok_or_else(|| strings::fill("manager-no-model-profiles", &[&profiles_file.display()]))?;
    let entry = shadow
        .id
        .split_once('/')
        .map_or_else(String::new, |(_, entry)| entry.to_string());
    let original = shadow
        .keys
        .get("same-as")
        .map(|s| s.trim().to_string())
        .ok_or_else(|| no_config(&profiles_file))?;
    let shadow_keys: BTreeMap<String, String> = shadow
        .keys
        .iter()
        .filter(|(key, _)| key.as_str() != "enabled")
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let pool_file = config.join("models.ini");
    // The pool as the readers see it: the record's neutral keys joined in (NB3).
    let pool = pai_core::model_pool::view(
        pai_core::engine::Engine::Strata,
        &std::fs::read_to_string(crate::paths::model_profiles_ini()).unwrap_or_default(),
        &std::fs::read_to_string(&pool_file).unwrap_or_default(),
    );
    let profile = ini::parse_sections(&pool)
        .into_iter()
        .find(|s| s.id == original)
        .map(|s| s.keys)
        .ok_or_else(|| no_config(&pool_file))?;
    let server_file = config.join(format!("server@{server}.ini"));
    let server_text = std::fs::read_to_string(&server_file).map_err(|_| no_config(&server_file))?;
    Ok(StrataServing {
        server,
        server_text,
        original,
        entry,
        shadow_keys,
        profile,
    })
}

/// The inputs of a Strata launch, gathered from Strata's folder and the node's files (S6c
/// shares them with the start, which judges them before the service manager is asked).
pub fn strata_gather(id: &str) -> Result<StrataGathered, StrataGatherError> {
    use crate::strings;
    use pai_core::{engine::Engine, strata_cfg};
    use std::path::Path;

    if !crate::paths::valid_instance_id(id) {
        return Err(strings::fill("manager-invalid-id", &[&id]).into());
    }
    let install = crate::paths::strata_install_dir().ok_or_else(|| strings::t("not-on-this-os"))?;
    let config = crate::paths::engine_config_dir_of(Engine::Strata);
    let record_file = config.join("instances.ini");
    let no_config = |file: &Path| strings::fill("manager-no-config", &[&file.display(), &id]);

    // The record: the instance profile it names, its port and its bind choice.
    let record = ini_section(&record_file, id).ok_or_else(|| no_config(&record_file))?;
    let profile_name = record
        .get("InstanceProfile")
        .map(|s| s.trim().to_string())
        .ok_or_else(|| no_config(&record_file))?;
    let port: u16 = record
        .get("Port")
        .and_then(|p| p.trim().parse().ok())
        .ok_or_else(|| no_config(&record_file))?;
    let bind_text = record.get("Bind").ok_or_else(|| no_config(&record_file))?;

    // The served model, the server profile's backend, and the node's models folder.
    let serving = strata_serving(&config, id, &profile_name)?;
    let backends = strata_installed_backends(&install);
    let installed: Vec<&str> = backends.iter().map(String::as_str).collect();
    let server = strata_cfg::server_from_ini(&serving.server_text, &installed)?;
    let models = std::fs::read_to_string(crate::paths::manager_ini())
        .ok()
        .and_then(|text| pai_core::node_config::models_dir_setting(&text))
        .map_or_else(crate::paths::default_models_dir, |setting| setting.dir);

    let model_line = gateway::strata_model_line(&serving);

    Ok(StrataGathered {
        model_line,
        install,
        server,
        profile: serving.profile,
        original: serving.original,
        shadow_keys: serving.shadow_keys,
        port,
        bind_text: bind_text.to_string(),
        models,
    })
}

/// A Strata launch made ready: what it starts, with the render written and `applied` recorded.
struct StrataReady {
    exe: std::path::PathBuf,
    install: std::path::PathBuf,
    server: pai_core::strata_cfg::StrataServer,
    host: String,
    port: u16,
    run: std::path::PathBuf,
    #[cfg(windows)]
    state: std::path::PathBuf,
}

/// The steps of a Strata launch both systems share, `report` told of each wait for the bind.
/// The launch line goes to `out`, with `at_us` where `out` is a file; `failed` is told of an
/// `applied` that could not be written.
fn strata_ready(
    id: &str,
    report: &mut dyn FnMut(pai_core::bind::StartPending),
    at_us: Option<u64>,
    out: &mut dyn std::io::Write,
    failed: &mut dyn FnMut(String),
) -> Result<StrataReady, String> {
    use crate::strings;
    use pai_core::{bind, strata_cfg};

    let StrataGathered {
        install,
        server,
        profile,
        original,
        shadow_keys,
        port,
        bind_text,
        models,
        model_line,
    } = strata_gather(id).map_err(StrataGatherError::text)?;
    let bind_text = bind_text.as_str();

    // The address: one literal, the wildcard of `all`, or 127.0.0.1 for `localhost` alone. A choice
    // that holds no address yet (an interface still down) is waited for, as the llama.cpp launcher
    // waits (BL3b), and refused when it never gets one.
    let mut interfaces = bind::machine_interfaces();
    if let Ok(choice) = bind::parse(bind_text) {
        if bind::resolve(&choice, &interfaces).is_empty() {
            let _ = bind::await_addresses_reporting(
                &choice,
                bind::machine_interfaces,
                std::time::Duration::from_secs(30),
                std::thread::sleep,
                report,
            );
            interfaces = bind::machine_interfaces();
        }
    }
    strata_cfg::check_one_address(bind_text, &interfaces).map_err(|r| r.text())?;
    let choice = bind::parse(bind_text).map_err(|r| r.text())?;
    let host = bind::resolve(&choice, &interfaces)
        .first()
        .map(ToString::to_string)
        .ok_or_else(|| strings::t("strata-one-address"))?;

    let state = crate::paths::instance_state_of(pai_core::engine::Engine::Strata, id)
        .ok_or_else(|| strings::fill("manager-invalid-id", &[&id]))?;
    let inputs = strata_cfg::RunInputs {
        id,
        server: &server,
        host: &host,
        port,
        original_id: &original,
        profile: &profile,
        shadow: &shadow_keys,
        models: &models,
        install: &install,
        state: &state,
    };
    let render = strata_cfg::render_run(&inputs).map_err(|r| r.text())?;

    // The runtime folder and the render (owner-only), then the previous log moved aside.
    let backend = install.join(&server.backend);
    let exe = if cfg!(windows) {
        backend.join(r"terminal\current\python\python.exe")
    } else {
        backend.join("bin").join("strata")
    };
    let launch_failed =
        |e: std::io::Error| strings::fill("manager-launch-failed", &[&exe.display(), &e]);
    let run = crate::paths::strata_run_config(id);
    if let Some(folder) = run.parent() {
        std::fs::create_dir_all(folder).map_err(&launch_failed)?;
    }
    service::write_secret_file(&run, &render, 0o600, None, None, &service::SystemGroup)
        .map_err(&launch_failed)?;
    std::fs::create_dir_all(&state).map_err(&launch_failed)?;
    let log = state.join("strata.log");
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > 0) {
        std::fs::rename(&log, state.join("strata.previous.log")).map_err(|e| {
            pai_core::checks::Refusal {
                key: "strata-log-move-failed",
                values: vec![log.display().to_string(), e.to_string()],
            }
            .text()
        })?;
    }
    // What this launch starts with, for the gateway's row of the instance; a failure is one line
    // in the instance's log, never a reason to refuse the launch.
    let digest = strata_cfg::inputs_digest(&inputs);
    if let Err(e) =
        service::announce_strata_applied(id, &digest, &host, port, &model_line, at_us, out)
    {
        failed(strings::fill(
            "manager-strata-applied-failed",
            &[&id, &e.to_string()],
        ));
    }

    Ok(StrataReady {
        exe,
        install,
        server,
        host,
        port,
        run,
        #[cfg(windows)]
        state,
    })
}

/// The Strata launch of `run-instance strata <id>` (`ARCHITECTURE.md`, "S6 decisions" 2 to 5): the
/// instance's record, its instance profile, the one Shadow switched on with its model profile and
/// its server profile are read from Strata's folder and rendered into `run@<id>.json` under the
/// runtime folder; the previous engine log is moved aside, and the `Command` of
/// `<install>/<backend>/bin/strata serve` is returned for the caller to exec.
pub fn strata_instance_launch(
    id: &str,
) -> Result<(std::path::PathBuf, std::process::Command), String> {
    use pai_core::strata_cfg;

    let StrataReady {
        exe,
        install,
        server,
        host,
        port,
        run,
        ..
    } = strata_ready(id, &mut |_| {}, None, &mut std::io::stdout(), &mut |text| {
        eprintln!("{text}")
    })?;

    let mut cmd = std::process::Command::new(&exe);
    cmd.args(strata_cfg::serve_args(&run, &host, port, &server));
    // The ncx package's own runtime libraries look for their device-code archives by default
    // beside themselves; the loader reads ROCM_KPACK_PATH (ARCHITECTURE.md, "The shape
    // engines", kpack before the first start, option (c)).
    cmd.env("ROCM_KPACK_PATH", install.join(&server.backend));
    Ok((exe, cmd))
}

/// `run-instance strata <id>`: the launch of [`strata_instance_launch`], exec'd on Unix as
/// `run_instance` execs llama-server, a refusal its one line and the start fails; on Windows the
/// service of the instance.
fn strata_run(id: &str) -> Result<i32, (i32, String)> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let (exe, mut cmd) = strata_instance_launch(id).map_err(|text| (1, text))?;
        // Returns only when the exec failed.
        let e = cmd.exec();
        Err((
            1,
            crate::strings::fill("manager-launch-failed", &[&exe.display(), &e]),
        ))
    }
    #[cfg(windows)]
    {
        windows::entry::run_strata(id).map_err(|text| (1, text))
    }
}

/// The launch of [`strata_instance_launch`] in the form the Windows service starts, with the
/// server profile's `ShutdownTimeout`, which its stop waits for. The rest is [`strata_ready`]'s.
#[cfg(windows)]
fn strata_windows_launch(
    id: &str,
    report: &mut dyn FnMut(pai_core::bind::StartPending),
    at_us: Option<u64>,
    out: &mut dyn std::io::Write,
    failed: &mut dyn FnMut(String),
) -> Result<(pai_core::strata_cfg::WindowsLaunch, Option<i32>), String> {
    let ready = strata_ready(id, report, at_us, out, failed)?;
    // The server's `LOCALAPPDATA` and `APPDATA`.
    std::fs::create_dir_all(ready.state.join("home"))
        .map_err(|e| crate::strings::fill("manager-launch-failed", &[&ready.exe.display(), &e]))?;
    let launch = pai_core::strata_cfg::windows_launch(
        &ready.install,
        &ready.run,
        &ready.host,
        ready.port,
        &ready.server,
        &ready.state,
    );
    Ok((launch, ready.server.shutdown_timeout))
}

/// The line a launch keeps when the launch render holds no address beside
/// the pair digest (13f, ARCHITECTURE.md "The address of an instance pending
/// restart"): the record carries the digest alone, and the gateway routes the
/// instance on the record's address until it restarts.
pub(crate) fn applied_no_address_note(id: &str) -> String {
    crate::strings::fill("manager-applied-no-address", &[&id.to_string()])
}

/// The `observer` role's run (LV2, ARCHITECTURE.md "LV: the log screen, read
/// by a small observer service"; it always runs, "Always running, and the
/// node's metrics"): the log screen's reader, started with the manager at
/// boot and kept running by its unit. It refuses root, takes the socket
/// systemd passed (LISTEN_PID, LISTEN_FDS, fd 3), checks every peer's uid
/// against the bff's, and serves at most 16 connections at once; a thread of
/// its own steps the node's sampler once a second ("The sampling"), and the
/// `Live` request answers from it. That thread also keeps the history in the
/// store (M4, "Across a restart"): the stored tiers come back at start and
/// the sampling commits them once a minute. The accept blocks and the role
/// runs until the unit stops it. No test covers this wiring; LV3's deploy
/// check runs it.
#[cfg(target_os = "linux")]
fn observer_role() -> Result<i32, (i32, String)> {
    use crate::observer::role::{start_sampling, CONNECTIONS, PEER_TIMEOUT};
    use crate::observer::runtime::{
        accept_error_ends_the_role, handle_accept, listen_fds, uid_of_account, ChildJournal,
        SystemMembers,
    };
    use crate::observer::{check_euid, speeds, ConnLimit};
    use crate::strings;
    use std::io;
    use std::os::unix::io::FromRawFd;
    use std::os::unix::net::UnixListener;
    use std::sync::Arc;
    use std::time::Duration;

    let failed = |e: io::Error| {
        (
            1,
            strings::fill("manager-observer-failed", &[&e.to_string()]),
        )
    };
    // The role never runs as root: euid 0 stops it before it serves anyone.
    if check_euid(nix::unistd::geteuid().as_raw()).is_err() {
        return Err((1, strings::t("manager-observer-euid0")));
    }
    // The socket systemd passed: fd 3, named by LISTEN_PID and LISTEN_FDS.
    // listen_fds marks the fd close-on-exec and removes the two variables,
    // so no code reads them after the call.
    let listen_pid = std::env::var("LISTEN_PID").ok();
    let listen_fds_env = std::env::var("LISTEN_FDS").ok();
    let fd = match listen_fds(
        std::process::id(),
        listen_pid.as_deref(),
        listen_fds_env.as_deref(),
    ) {
        Ok(fd) => fd,
        Err(_) => return Err((1, strings::t("manager-observer-no-socket"))),
    };
    // SAFETY: fd 3 is the socket systemd passed to this process (listen_fds
    // checked LISTEN_PID and LISTEN_FDS); the listener owns it and closes it
    // when dropped.
    let listener = unsafe { UnixListener::from_raw_fd(fd) };
    // The one peer: the bff, by its account's uid.
    let bff_uid = match uid_of_account("private-ai-bff") {
        Some(uid) => uid,
        None => return Err((1, strings::t("manager-observer-no-account"))),
    };
    // The journal children and the membership, shared by every connection.
    let journal = Arc::new(ChildJournal {
        program: dbus::journal_program().into(),
        prefix: Vec::new(),
        // The tail child is killed at the bound (ARCHITECTURE.md, LV "The
        // read"); its partial output comes back as the tail.
        tail_kill: Duration::from_secs(5),
        // Every child line is read within `line_max`, the tail's read and the
        // follow's alike: the tail's caps live in the read, which parses the
        // entries as they arrive (ARCHITECTURE.md, LV2g), not in a bound on
        // the raw bytes. A follow line is a journalctl JSON line: 64 KiB
        // covers a message far past the 2 048 characters the screen shows; a
        // longer line is dropped whole by the bounded reader.
        line_max: 64 * 1024,
    });
    let members = Arc::new(SystemMembers {
        group: service::PAI_GROUP.into(),
    });
    // The limit outlives every connection thread, which holds its slot for
    // the connection's life.
    let limit: &'static ConnLimit = Box::leak(Box::new(ConnLimit::new(CONNECTIONS)));
    // systemd's StateDirectory holds the store.
    let state_dir = crate::observer::runtime::state_dir();
    // SH3: the gateway's journal lines, read on a thread of their own and
    // written by the sampling thread's commit.
    let feed = Arc::new(speeds::Feed::new(&state_dir));
    speeds::start(
        speeds::JournalReader {
            program: dbus::journal_program().into(),
            prefix: Vec::new(),
            max_entries: 50_000,
            kill_after: Duration::from_secs(5),
            line_max: 64 * 1024,
        },
        Arc::clone(&feed),
    );
    let sampler = start_sampling("/".into(), &state_dir, Some(feed));
    // The accept blocks: nothing else is checked between connections, the
    // observer always runs (ARCHITECTURE.md, "Always running, and the node's
    // metrics"; the idle exit is gone).
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let journal = Arc::clone(&journal);
                let members = Arc::clone(&members);
                handle_accept(
                    stream,
                    limit,
                    move |mut stream| {
                        let _ = crate::observer::runtime::serve_unix_with_sampler(
                            &mut stream,
                            bff_uid,
                            PEER_TIMEOUT,
                            &journal,
                            &*members,
                            sampler,
                        );
                    },
                    |job| std::thread::Builder::new().spawn(job).map(|_| ()),
                );
                // No free slot: the connection is closed unread inside
                // handle_accept.
            }
            Err(e) if !accept_error_ends_the_role(&e) => {
                // An interrupted syscall or an aborted connection: the loop
                // looks again.
            }
            Err(e) => return Err(failed(e)),
        }
    }
}

/// The `pai-manager` entry point, returning the exit code: on Unix
/// the process becomes llama-server and returns only on failure; on Windows
/// it waits for llama-server and returns its code. A failure prints one
/// error line on stderr.
pub fn main() -> i32 {
    crate::strings::set_reader(crate::strings::Reader::Cli);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (code, message) = match run(&args) {
        Ok(code) => return code,
        Err(failure) => failure,
    };
    eprintln!("{}", crate::strings::fill("error-line", &[&message]));
    code
}

/// What `main` does, its failure as an exit code and a message.
fn run(args: &[String]) -> Result<i32, (i32, String)> {
    #[cfg(target_os = "linux")]
    use crate::slot_save;
    use crate::strings;

    let command = parse_args(args).map_err(|e| {
        let text = match e {
            ArgsError::NoCommand => strings::t("manager-usage"),
            ArgsError::UnknownCommand(c) => strings::fill("manager-unknown-command", &[&c]),
            ArgsError::MissingId => strings::t("manager-missing-id"),
            ArgsError::ExtraArgument(a) => strings::fill("manager-extra-argument", &[&a]),
            ArgsError::MissingFolder => strings::t("manager-usage"),
        };
        (2, text)
    })?;
    // Before the command does anything: all it does finds Windows' folders by these.
    #[cfg(windows)]
    let environment = match windows::environment::of_this_process(&command) {
        // The uninstall deletes the services all the same.
        Err(text) if command != ManagerCommand::UninstallServices => return Err((1, text)),
        answer => answer,
    };
    let id = match command {
        // The hidden child `service::VulkanProbe` spawns: it prints the node's
        // Vulkan drivers on stdout and answers nothing else, so the command ends
        // here.
        ManagerCommand::VulkanProbe => {
            vulkan_child::run()?;
            return Ok(0);
        }
        // The unit's `ExecStartPost=`: the start job ends when this command
        // exits, so it waits for the instance's router to answer `GET /health`
        // with 200, and a failed readiness is the start's own failure, with its
        // line in the journal.
        ManagerCommand::WaitReady(id) => {
            // The readiness of an instance that cannot exist is not worth
            // 10 minutes of the start job.
            if !crate::paths::valid_instance_id(&id) {
                return Err((1, strings::fill("manager-invalid-id", &[&id])));
            }
            #[cfg(target_os = "linux")]
            {
                // The clock of the whole poll, and one read bound by the
                // interval: a read never costs more than the gap between two.
                let started = std::time::Instant::now();
                let outcome = wait_ready(
                    std::env::var("MAINPID").ok().as_deref(),
                    proc_cmdline,
                    move || started.elapsed(),
                    std::thread::sleep,
                    |host, port| health_of(host, port, WAIT_READY_INTERVAL),
                    listener::mainpid_owns_port,
                    WAIT_READY_INTERVAL,
                    WAIT_READY_DEADLINE,
                    || {
                        restore_helper_command(&id)
                            .spawn()
                            .map(|_| ())
                            .map_err(|e| strings::fill("manager-restore-launch-failed", &[&id, &e]))
                    },
                );
                return match outcome {
                    Ok(()) => Ok(0),
                    Err(ReadyFailure::NoPort) => {
                        Err((1, strings::fill("manager-wait-ready-no-port", &[&id])))
                    }
                    Err(ReadyFailure::Deadline { attempts }) => Err((
                        1,
                        strings::fill("manager-wait-ready-timeout", &[&id, &attempts]),
                    )),
                };
            }
            // Windows has no `After=` between an instance and another unit: the
            // command is the Linux unit's start-post.
            #[cfg(not(target_os = "linux"))]
            return Err((1, strings::t("manager-wait-ready-unavailable")));
        }
        // The hidden child `download::DownloadSpawner` spawns (CM3): it runs
        // as the instance account, fetches the files and prints its progress
        // and its result on stdout. Exit 0 after the result line, 1 after the
        // error line. On Windows the four download verbs answer
        // `not-on-this-os` before any child runs (decision 13).
        ManagerCommand::DownloadJob(repo, file, sidecars, models_dir) => {
            #[cfg(unix)]
            return Ok(download::run_download_job(
                &repo,
                &file,
                &sidecars,
                &models_dir,
            ));
            #[cfg(not(unix))]
            {
                let _ = (repo, file, sidecars, models_dir);
                return Err((1, strings::t("not-on-this-os")));
            }
        }
        // The hidden child `remove_files::RemoveSpawner` spawns (CM3b): it runs
        // as the instance account, removes the files and prints its report on
        // stdout. Windows has no such child: the manager deletes in process
        // (`remove_files::HandleRemover`).
        ManagerCommand::RemoveFiles(models_dir, files) => {
            #[cfg(unix)]
            return Ok(remove_files::run_remove_files(&models_dir, &files));
            #[cfg(not(unix))]
            {
                let _ = (models_dir, files);
                return Err((1, strings::t("not-on-this-os")));
            }
        }
        // The hidden child `adopt::AdoptSpawner` spawns (CM5): it runs as the
        // instance account, adopts one cache repository and prints its placed
        // files on stdout. On Windows the adoption is not answered (decision
        // 13).
        ManagerCommand::AdoptCache(models_dir, repo_dir) => {
            #[cfg(unix)]
            return Ok(adopt::run_adopt_cache(&models_dir, &repo_dir));
            #[cfg(not(unix))]
            {
                let _ = (models_dir, repo_dir);
                return Err((1, strings::t("not-on-this-os")));
            }
        }
        // The hidden child `models_dir_probe::ModelsDirProbeSpawner` spawns
        // (NS6a): it runs as the instance account, probes the models folder
        // and answers its exit code. On Windows the save answers
        // `not-on-this-os` before any probe runs.
        ManagerCommand::ProbeModelsDir(folder) => {
            #[cfg(unix)]
            return Ok(if models_dir_probe::probe_folder(&folder) {
                0
            } else {
                1
            });
            #[cfg(not(unix))]
            {
                let _ = folder;
                return Err((1, strings::t("not-on-this-os")));
            }
        }
        ManagerCommand::RunInstance(id) => id,
        ManagerCommand::RunStrata(id) => return strata_run(&id),
        // The helper `wait-ready` starts: it restores the snapshots of the
        // instance `$MAINPID` runs, and answers 0 whatever happens.
        #[cfg(target_os = "linux")]
        ManagerCommand::RestoreSlots(_id) => {
            return Ok(restore_slots(
                std::env::var("MAINPID").ok().as_deref(),
                proc_cmdline,
            ))
        }
        #[cfg(not(target_os = "linux"))]
        ManagerCommand::RestoreSlots(_) => {
            return Err((1, strings::t("manager-restore-slots-unavailable")))
        }
        // The MSI ignores the outcome (its log keeps what is printed): a
        // service left behind is deleted by the next manager's own sync.
        #[cfg(windows)]
        ManagerCommand::UninstallServices => {
            use pai_core::engine::Engine;
            struct Work(windows::scm::ScmService);
            fn text(e: service::ServiceError) -> String {
                let detail = service::error_reply(&service::ManagerError::Service(e)).1;
                strings::fill("manager-uninstall-services-failed", &[&detail])
            }
            impl windows::environment::Uninstall for Work {
                /// The next manager sets again the rules its files ask for (FW1).
                fn close_firewall(&mut self) -> Vec<String> {
                    windows::firewall::clear()
                }

                fn remember_boot(&mut self) -> Vec<String> {
                    let failures = self.0.remember_boot().err().into_iter().flatten();
                    failures.map(text).collect()
                }

                fn delete_services(&mut self) -> Vec<String> {
                    [Engine::LlamaCpp, Engine::Strata]
                        .into_iter()
                        .flat_map(|engine| self.0.sync(engine, &[]))
                        .map(|failure| match failure {
                            windows::SyncFailure::Scm(e) => text(e),
                            windows::SyncFailure::Instance(_, e) => text(e),
                        })
                        .collect()
                }
            }
            // No service is created here, so none needs the path of its program.
            let scm = windows::scm::ScmService::new(std::path::PathBuf::new());
            for failure in windows::environment::uninstall(environment, &mut Work(scm)) {
                eprintln!("{failure}");
            }
            return Ok(0);
        }
        #[cfg(not(windows))]
        ManagerCommand::UninstallServices => {
            return Err((1, strings::t("manager-uninstall-services-unavailable")))
        }
        // The uninstall of Strata's MSI, before it deletes Strata's folder.
        ManagerCommand::OpenStrataState => {
            #[cfg(windows)]
            {
                // Windows' own answer: `of_this_process` set it above for SYSTEM.
                let data = std::env::var_os("ProgramData").unwrap_or_default();
                open_strata_state(std::path::Path::new(&data), &mut |state| {
                    windows::folders::open_closed_folder(state, windows::STRATA_OPENING_SDDL)
                })
                .map_err(|e| (1, e.to_string()))?;
                return Ok(0);
            }
            #[cfg(not(windows))]
            return Err((1, strings::t("not-on-this-os")));
        }
        // The unit's `ExecStop=`: the instance's own stop writes the
        // snapshots, within the core's one budget, against the port and the
        // folder of the launch. The journal gets one line per model saved and
        // one per error. Always success: a stop that fails is a stop that
        // does not happen, and the dump of a save that did not complete is
        // the previous one, untouched.
        #[cfg(target_os = "linux")]
        ManagerCommand::SaveSlots(_id) => {
            let target = save_slots_target(std::env::var("MAINPID").ok().as_deref(), proc_cmdline);
            let Some((ep, dir)) = target else {
                return Ok(0);
            };
            let (saved, errors) = slot_save::save_all(ep, &dir, slot_save::SAVE_BUDGET);
            let mut err = std::io::stderr();
            for t in &saved {
                write_line(
                    &mut err,
                    &strings::fill("snapshot-saved-row", &[&t.describe()]),
                );
            }
            for e in &errors {
                write_line(&mut err, &strings::fill("snapshot-failed-row", &[&e]));
            }
            return Ok(0);
        }
        // Windows takes the snapshots inside `run-instance`, at the
        // service's own stop: the command exists for the Linux unit.
        #[cfg(not(target_os = "linux"))]
        ManagerCommand::SaveSlots(_) => {
            return Err((1, strings::t("manager-save-slots-unavailable")))
        }
        #[cfg(target_os = "linux")]
        ManagerCommand::Serve => {
            let _served =
                dbus::serve().map_err(|e| (1, strings::fill("manager-serve-failed", &[&e])))?;
            // The connection serves on its own thread; this one only keeps it.
            loop {
                std::thread::park();
            }
        }
        #[cfg(windows)]
        ManagerCommand::Serve => {
            windows::entry::serve(|failure| eprintln!("{}", sync_failure_message(failure)))
                .map_err(|e| (1, strings::fill("manager-serve-failed", &[&e])))?;
            return Ok(0);
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        ManagerCommand::Serve => return Err((1, strings::t("manager-serve-unavailable"))),
        // The observer role (LV2, ARCHITECTURE.md "LV: the log screen"): the
        // log screen's reader, a role of this binary. No test covers the
        // wiring; LV3's deploy check runs it.
        #[cfg(target_os = "linux")]
        ManagerCommand::Observer => return observer_role(),
        #[cfg(windows)]
        ManagerCommand::Observer => {
            windows::entry::observe()
                .map_err(|e| (1, strings::fill("manager-observer-failed", &[&e])))?;
            return Ok(0);
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        ManagerCommand::Observer => return Err((1, strings::t("not-on-this-os"))),
    };
    // The launcher's wait for the instance's bind (BL3b, ARCHITECTURE.md "Bind
    // addresses as a choice, and a dynamic port", the launcher's wait): the
    // `Bind` the launch renders, when it names an interface, is waited for up
    // to 30 s (polled each second) for the interface to hold an address, so an
    // instance started at boot does not fail while the network is still coming
    // up; `instance_command` then resolves once over what exists, and fails
    // closed when there is still nothing, its refusal the one journal line. A
    // bind naming no interface, and one the grammar refuses, wait for nothing.
    // The Linux launcher's: on Windows `instance_command` runs ahead of the SCM
    // service dispatcher, and a wait this long before it would trip the SCM's
    // service-start bound, so the Windows launcher does not wait here: its
    // wait is `instance_main`'s (BL3d), inside the service, which reports
    // `SERVICE_START_PENDING` while it waits.
    #[cfg(unix)]
    {
        if let Some(ini) = crate::launch::instance_launch_ini(&id).filter(|path| path.is_file()) {
            if let Some(text) = pai_core::ini::read_section(&ini, "Server").get("Bind") {
                if let Ok(bind) = pai_core::bind::parse(text) {
                    let _ = pai_core::bind::await_addresses(
                        &bind,
                        pai_core::bind::machine_interfaces,
                        std::time::Duration::from_secs(30),
                        std::thread::sleep,
                    );
                }
            }
        }
    }
    // A launch error is its message: on Windows the service writes it into
    // the instance's log.
    let launch = instance_launch(&id);
    // The record of the pair this launch applies, written before the engine
    // starts: the drift read compares what runs with the pair on disk (IP3c).
    // A failure is one line in the instance's log, never a reason to refuse
    // the launch.
    if launch.is_ok() {
        if let Err(e) = service::announce_applied(&id, &mut std::io::stdout()) {
            eprintln!(
                "{}",
                strings::fill("manager-applied-failed", &[&id, &e.to_string()])
            );
        }
    }
    // The keyed line the journal keeps when the instance starts with no token.
    // Nothing to report when there is no `hf-token` file and no administrator
    // variable keeps the token out (M5j).
    if let Ok((_, cmd)) = &launch {
        let token_file = crate::paths::system_config_dir()
            .join("hf-token")
            .try_exists()
            .unwrap_or(true);
        let guarded = pai_core::launch::HF_GUARD_VARS
            .iter()
            .any(|name| std::env::var_os(name).is_some());
        let no_token = !cmd.get_envs().any(|(k, _)| k.to_str() == Some("HF_TOKEN"));
        if no_token && (token_file || guarded) {
            eprintln!("{}", strings::t("hf-token-not-set"));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let (exe, mut cmd) = launch.map_err(|text| (1, text))?;
        // Returns only when the exec failed.
        let e = cmd.exec();
        Err((
            1,
            strings::fill("manager-launch-failed", &[&exe.display(), &e]),
        ))
    }
    #[cfg(windows)]
    {
        let (shown, cmd) = match launch {
            Ok((exe, cmd)) => (exe.display().to_string(), Ok(cmd)),
            Err(text) => (String::new(), Err(text)),
        };
        let launch_failed =
            move |e: &std::io::Error| strings::fill("manager-launch-failed", &[&shown, e]);
        windows::entry::run_instance(&id, cmd, Box::new(launch_failed)).map_err(|text| (1, text))
    }
}

#[cfg(test)]
#[path = "manager_tests.rs"]
mod tests;
