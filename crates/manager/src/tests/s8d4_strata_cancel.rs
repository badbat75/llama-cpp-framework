//! S8d4 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (7) S8d4 and
//! decision 6): the cancel of a running Strata prepare stops its process group within a bound,
//! and the discard of a stopped or failed Strata row removes its `.part` and `.part.chunks`
//! files under `<ModelsDir>/strata` and a leftover `prepare-*` folder, and keeps a whole file
//! and a link's target. The verbs are the download verbs (`CancelDownloadAs`, `DiscardDownloadAs`)
//! applied to a Strata row. A fake python3 under `<data root>/opt-strata/hip/terminal/current/
//! python/bin/` stands for Strata's Terminal; a fake `bin/strata` answers the scan the start runs
//! first. Every phase redirects the data root and runs through `isolated` (the `#[test]`s at the
//! end of `mod.rs`); the verbs are called over the stream or D-Bus, the rows read through the
//! manager.

#[cfg(target_os = "linux")]
use crate::manager::dbus::{ManagerInterface, OBJECT_PATH};
use crate::manager::download::{DownloadRow, JobState};
use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager};
use pai_core::client::{ClientError, ManagerClient};
use pai_core::engine::Engine;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account.
const BFF: &str = ":1.9";
/// The longest a wait may take.
const BOUND: Duration = Duration::from_secs(10);
/// The llama.cpp model profile the prepare starts from, and the names the prepare writes.
const PROFILE: &str = "swift";
const NAME: &str = "swift-qwen4";
const IP: &str = "strata-ip";
/// The done line of a good run: exit 0 and the run config the fake writes first.
const DONE_OK: &str =
    r#"{"event":"done","exit_code":0,"run_config":"$STRATA_INSTALL_DIR/run-config.json"}"#;

/// A script written and run in this process holds the lock from its write to its run (ETXTBSY).
static EXEC_LOCK: Mutex<()> = Mutex::new(());

/// The answer of `strata scan` for the prepare: one build with its two shards, all there.
const ANSWER: &str = r#"{"schema_version":1,"ok":true,"verify":"size","problems":[],"builds":[{"family":"qwen4","model":"UD-Q8_K_XL","title":"Qwen4-35B-A3B UD-Q8_K_XL","state":"partial","custom":false,"can_start":true,"files":[{"role":"shard1","name":"a-00001.gguf","path":"{S1}","bytes":4,"verified":"size"},{"role":"shard2","name":"a-00002.gguf","path":"{S2}","bytes":4,"verified":"size"}],"missing":[],"optional_missing":[],"download_gb":0.0,"prepared":[]}]}"#;

/// A phase's fixture: the lock and the data root (its guard keeps the temp dir alive).
struct Fixture {
    _lock: MutexGuard<'static, ()>,
    dir: tempfile::TempDir,
}

impl Fixture {
    fn root(&self) -> &Path {
        self.dir.path()
    }

    /// The folder of the installed backends: `<data root>/opt-strata`.
    fn opt(&self) -> PathBuf {
        self.root().join("opt-strata")
    }

    /// Strata's Terminal, the folder the child runs in: `<opt>/hip/terminal/current`.
    fn terminal(&self) -> PathBuf {
        self.opt().join("hip").join("terminal").join("current")
    }

    /// Where the fakes write the pids of the child and its grandchild: outside every job folder.
    fn rec(&self) -> PathBuf {
        self.root().join("record")
    }

    /// The node's models folder; Strata's files go to `<ModelsDir>/strata`.
    fn models(&self) -> PathBuf {
        crate::paths::default_models_dir()
    }

    fn strata_dir(&self) -> PathBuf {
        crate::paths::engine_config_dir_of(Engine::Strata)
    }

    /// The folder every job's folder is made in.
    fn parent(&self) -> PathBuf {
        crate::paths::strata_scan_parent()
    }
}

/// A temp folder at mode 0700 (`tempfile` makes it 0775 under this umask).
fn private_tempdir() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
        .expect("the temp folder at 0700");
    dir
}

/// A fresh data root: llama.cpp's pool with `swift`, Strata's pool and instance profile pool
/// empty of the prepare's names, the two shards of the scan, the prepared files a run config may
/// name, and Strata installed with a fake scan.
fn setup() -> Fixture {
    let lock = EXEC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = private_tempdir();
    crate::paths::redirect_for_tests(dir.path());
    let fx = Fixture { _lock: lock, dir };
    let llama = crate::paths::engine_config_dir();
    let strata = fx.strata_dir();
    for folder in [fx.rec(), llama.clone(), strata.clone()] {
        std::fs::create_dir_all(folder).expect("a folder of the fixture");
    }
    let swift = fx.models().join("swift").join("swift.gguf");
    std::fs::write(
        llama.join("models.ini"),
        format!(
            "[swift]\nmodel = {}\ndisplay-name = Swift\n",
            swift.display()
        ),
    )
    .expect("llama.cpp's model pool");
    std::fs::write(strata.join("instance-profiles.ini"), format!("[{IP}]\n"))
        .expect("Strata's instance profile pool");
    let shard1 = fx.models().join("models/qwen4/a-00001.gguf");
    let shard2 = fx.models().join("models/qwen4/a-00002.gguf");
    for shard in [&shard1, &shard2] {
        std::fs::create_dir_all(shard.parent().expect("parent")).expect("the models folder");
        std::fs::write(shard, "gguf").expect("a shard");
    }
    std::fs::create_dir_all(pack(&fx)).expect("the pack folder");
    let native = native(&fx);
    std::fs::create_dir_all(native.parent().expect("parent")).expect("the prepared folder");
    std::fs::write(&native, "gguf").expect("the trunk");
    install_scan(&fx, &shard1, &shard2);
    fx
}

fn pack(fx: &Fixture) -> PathBuf {
    fx.models()
        .join("strata")
        .join("packs")
        .join("qwen4")
        .join("pack")
}

fn native(fx: &Fixture) -> PathBuf {
    fx.models()
        .join("strata")
        .join("models")
        .join("qwen4")
        .join("prepared")
        .join("UD-Q8_K_XL")
        .join("trunk40-UD-Q8_K_XL.gguf")
}

/// The run config of a good run: the pack and the trunk, inside `<ModelsDir>/strata`.
fn good_run_config(fx: &Fixture) -> String {
    format!(
        r#"{{"args":["--pack","{}","--native-dense-gguf","{}"]}}"#,
        pack(fx).display(),
        native(fx).display()
    )
}

/// The shell line that writes the run config the done line names, in the job's folder.
fn write_run_config(rc: &str) -> String {
    format!("printf '%s' '{rc}' > \"$STRATA_INSTALL_DIR\"/run-config.json")
}

/// Strata installed: its version file, and the fake `bin/strata` that answers the scan.
fn install_scan(fx: &Fixture, shard1: &Path, shard2: &Path) {
    let versions = pai_core::bff_cfg::versions_dir_of(Engine::Strata).expect("a version folder");
    std::fs::create_dir_all(&versions).expect("the version folder");
    std::fs::write(versions.join("strata"), "0.2.31\n").expect("the version file");
    let folder = fx.opt().join("hip");
    let bin = folder.join("bin");
    std::fs::create_dir_all(&bin).expect("bin folder");
    let answer = folder.join("answer.json");
    let text = ANSWER
        .replace("{S1}", &shard1.display().to_string())
        .replace("{S2}", &shard2.display().to_string());
    std::fs::write(&answer, text).expect("the answer");
    let script = bin.join("strata");
    std::fs::write(
        &script,
        format!("#!/bin/sh\ncat '{}'\nexit 0\n", answer.display()),
    )
    .expect("the fake bin/strata");
    executable(&script);
}

fn executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("mode");
}

/// Strata's Terminal as the fake: `setup.py`, and the `python3` that runs `pre` (shell lines),
/// then prints `done` as its jsonl and exits 0.
fn terminal(fx: &Fixture, pre: &str, done: &str) {
    let bin = fx.terminal().join("python").join("bin");
    std::fs::create_dir_all(&bin).expect("the Terminal's python folder");
    std::fs::write(
        fx.terminal().join("setup.py"),
        "# the Terminal's setup, a fake\n",
    )
    .expect("setup.py");
    let script = format!("#!/bin/sh\n{pre}\ncat <<JSONL\n{done}\nJSONL\nexit 0\n");
    let path = bin.join("python3");
    std::fs::write(&path, script).expect("the fake python3");
    executable(&path);
}

/// A child that writes its pid and its grandchild's into the record folder, then sleeps: a
/// prepare that only a cancel ends.
fn sleeping(fx: &Fixture) {
    let rec = fx.rec();
    let pre = format!(
        "echo $$ > '{r}/leader.pid'\nsleep 30 &\necho $! > '{r}/grand.pid'\nsleep 30",
        r = rec.display()
    );
    terminal(fx, &pre, "");
}

/// The pool files of Strata, as they stand.
fn pools(fx: &Fixture) -> (String, String) {
    let read = |name: &str| std::fs::read_to_string(fx.strata_dir().join(name)).unwrap_or_default();
    (read("models.ini"), read("instance-profiles.ini"))
}

/// The `prepare-*` folders the parent holds now.
fn prepare_folders(fx: &Fixture) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(fx.parent()) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("prepare-"))
        })
        .collect()
}

/// The refusal's key, or the debug text of anything that is not a refusal.
fn key_of<T: std::fmt::Debug>(result: Result<T, ClientError>) -> String {
    match result {
        Err(ClientError::Invalid(refusal)) => refusal.key.to_string(),
        other => format!("{other:?}"),
    }
}

/// The manager with the bff's account and the member `alice`, the scan run as the test process.
fn manager() -> Core {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_scan_as_self()
}

fn core() -> Arc<Core> {
    Arc::new(manager())
}

/// The row of job `job` in the node's list, if it is there.
fn row_of(core: &Core, job: &str) -> Option<DownloadRow> {
    core.downloads(&Caller(BFF.into()))
        .ok()?
        .into_iter()
        .find(|row| row.job == job)
}

/// Waits, bounded, until job `job`'s row meets `done`, and answers it.
fn wait_for(
    core: &Core,
    job: &str,
    what: &str,
    done: impl Fn(&DownloadRow) -> bool,
) -> DownloadRow {
    let started = Instant::now();
    loop {
        if let Some(row) = row_of(core, job) {
            if done(&row) {
                return row;
            }
        }
        assert!(
            started.elapsed() < BOUND,
            "{what}: the row of {job} never got there"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits until job `job` is no longer running, and answers its row.
fn settle(core: &Core, job: &str) -> DownloadRow {
    wait_for(core, job, "the job ends", |row| {
        row.state != JobState::Running
    })
}

/// Waits, bounded, until `done` holds.
fn wait_until(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < BOUND, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The pid the sleeping child wrote into `name` in the record folder, once it is there.
fn pid_in(fx: &Fixture, name: &str) -> Option<i32> {
    std::fs::read_to_string(fx.rec().join(name))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Whether a process is alive: its `/proc` entry is there and it is not a zombie.
fn alive(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !stat
            .rsplit(')')
            .next()
            .unwrap_or("")
            .trim_start()
            .starts_with('Z'),
        Err(_) => false,
    }
}

/// `core` served as `caller` on one end of a socket pair; pai-core's stream client on the other.
fn serve_pipe(
    core: &Arc<Core>,
    caller: &str,
) -> (
    std::thread::JoinHandle<std::io::Result<()>>,
    pai_core::client::pipe::PipeClient<std::os::unix::net::UnixStream>,
) {
    use std::os::unix::net::UnixStream;
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    s1.set_read_timeout(Some(BOUND)).expect("read timeout");
    let core = core.clone();
    let caller = Caller(caller.into());
    let server = std::thread::spawn(move || crate::manager::pipe::serve_stream(&core, caller, s0));
    (server, pai_core::client::pipe::PipeClient::new(s1))
}

/// `core` served over D-Bus on a peer-to-peer socket pair, as `sender`.
#[cfg(target_os = "linux")]
fn serve_dbus(
    core: &Arc<Core>,
    sender: &str,
) -> (
    zbus::blocking::Connection,
    pai_core::client::dbus::DbusClient,
) {
    use std::os::unix::net::UnixStream;
    use zbus::blocking::connection::Builder;
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let iface = ManagerInterface::new(core.clone());
    let server = std::thread::spawn(move || {
        Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at(OBJECT_PATH, iface)
            .expect("serve_at")
            .build()
            .expect("server connection")
    });
    let client = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(BOUND)
        .build()
        .expect("client connection");
    client.inner().set_unique_name(sender).expect("unique name");
    (
        server.join().expect("server thread"),
        pai_core::client::dbus::DbusClient::new(client),
    )
}

/// The partials and the files that stay, under `<ModelsDir>/strata`: a `.part` and a
/// `.part.chunks` file, a whole file, and a `.part` link to a file outside the folder.
/// Answers the outside target's path.
fn write_partials(fx: &Fixture) -> PathBuf {
    let folder = fx.models().join("strata").join("models").join("qwen4");
    std::fs::create_dir_all(&folder).expect("the strata folder");
    std::fs::write(folder.join("a.gguf.part"), "partial").expect("a partial");
    std::fs::write(folder.join("a.gguf.part.chunks"), "chunks").expect("the chunks");
    std::fs::write(folder.join("whole.gguf"), "whole").expect("a whole file");
    let outside = fx.root().join("outside.gguf");
    std::fs::write(&outside, "elsewhere").expect("the link's target");
    std::os::unix::fs::symlink(&outside, folder.join("link.gguf.part")).expect("the link");
    outside
}

/// The prepare of the good run is Done: its row and the profile it wrote.
fn done_prepare(fx: &Fixture, core: &Arc<Core>, alice: &impl ManagerClient) -> String {
    terminal(fx, &write_run_config(&good_run_config(fx)), DONE_OK);
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    let row = settle(core, &job);
    assert_eq!(row.state, JobState::Done, "the good prepare is done");
    job
}

/// A prepare that fails at once (the child exits 1 with no done line): a Failed row, and no
/// files of its own left behind.
fn failed_prepare(fx: &Fixture, core: &Arc<Core>, alice: &impl ManagerClient) -> String {
    terminal(fx, "exit 1", "");
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    let row = settle(core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "the child exit fails the prepare"
    );
    job
}

// ── Failure paths: unknown jobs and non-members ──────────────────────────────

/// S8d4.1: the cancel and the discard of an unknown job are refused `download-unknown` naming it.
pub(crate) fn s8d4_1_cancel_and_discard_of_an_unknown_job_are_refused() {
    let _fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        key_of(alice.cancel_download("dl00000009")),
        "download-unknown",
        "a cancel of a job the node never had is refused"
    );
    assert_eq!(
        key_of(alice.discard_download("dl00000009")),
        "download-unknown",
        "a discard of a job the node never had is refused"
    );
}

/// S8d4.2: over the stream, a non-member is NotAuthorized for the cancel and for the discard.
pub(crate) fn s8d4_2_a_non_member_cannot_cancel_or_discard_over_the_pipe() {
    let _fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let bob = bff.acting_for("bob");
    assert_eq!(
        bob.cancel_download("dl00000009"),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`: the cancel is refused"
    );
    assert_eq!(
        bob.discard_download("dl00000009"),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`: the discard is refused"
    );
}

/// S8d4.3: over D-Bus, a non-member is NotAuthorized for the cancel and for the discard.
#[cfg(target_os = "linux")]
pub(crate) fn s8d4_3_dbus_a_non_member_cannot_cancel_or_discard() {
    let _fx = setup();
    let core = core();
    let (_server, bff) = serve_dbus(&core, BFF);
    let bob = bff.acting_for("bob");
    assert_eq!(
        bob.cancel_download("dl00000009"),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`: the cancel is refused over D-Bus"
    );
    assert_eq!(
        bob.discard_download("dl00000009"),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`: the discard is refused over D-Bus"
    );
}

// ── Cancel of a running prepare ──────────────────────────────────────────────

/// S8d4.4: a cancel of a running prepare ends its row Cancelled.
pub(crate) fn s8d4_4_a_cancel_of_a_running_prepare_ends_the_row_cancelled() {
    let fx = setup();
    sleeping(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    wait_until("the child runs", || pid_in(&fx, "grand.pid").is_some());
    alice
        .cancel_download(&job)
        .expect("a running prepare can be cancelled");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Cancelled,
        "the cancelled prepare's row is Cancelled"
    );
}

/// S8d4.5: the cancel stops the child and its grandchild, the whole group, within the bound.
pub(crate) fn s8d4_5_a_cancel_ends_the_child_and_its_child_within_the_bound() {
    let fx = setup();
    sleeping(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    wait_until("the child and its grandchild run", || {
        pid_in(&fx, "leader.pid").is_some() && pid_in(&fx, "grand.pid").is_some()
    });
    let leader = pid_in(&fx, "leader.pid").expect("the child's pid");
    let grand = pid_in(&fx, "grand.pid").expect("the grandchild's pid");
    alice.cancel_download(&job).expect("the cancel");
    wait_until("the child and its grandchild are gone", || {
        !alive(leader) && !alive(grand)
    });
    settle(&core, &job);
}

/// S8d4.6: after a cancel the job folder is gone, and nothing is written to the pools.
pub(crate) fn s8d4_6_a_cancel_removes_the_job_folder_and_writes_no_pool() {
    let fx = setup();
    sleeping(&fx);
    let before = pools(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    wait_until("the child runs", || pid_in(&fx, "grand.pid").is_some());
    alice.cancel_download(&job).expect("the cancel");
    settle(&core, &job);
    assert!(
        prepare_folders(&fx).is_empty(),
        "the job folder is gone after a cancel"
    );
    assert_eq!(pools(&fx), before, "a cancelled prepare writes no pool");
}

/// S8d4.7: a cancel of a done row changes nothing: the row stays Done and its profile stays.
pub(crate) fn s8d4_7_a_cancel_of_a_done_row_changes_nothing() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = done_prepare(&fx, &core, &alice);
    let before = pools(&fx);
    assert!(
        !before.0.is_empty(),
        "the done prepare wrote its model profile"
    );
    // The answer is not pinned: the design says "refused as for downloads", and a download's
    // cancel of a stopped row answers Ok today. Only the row and the pools are pinned.
    let _ = alice.cancel_download(&job);
    let row = row_of(&core, &job).expect("the done row is still listed");
    assert_eq!(
        row.state,
        JobState::Done,
        "a cancel does not undo a done row"
    );
    assert_eq!(pools(&fx), before, "a cancel of a done row writes nothing");
}

/// S8d4.8: after a cancel a new prepare starts: the node is free (not `download-busy`).
pub(crate) fn s8d4_8_a_new_prepare_starts_after_a_cancel() {
    let fx = setup();
    sleeping(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    wait_until("the child runs", || pid_in(&fx, "grand.pid").is_some());
    alice.cancel_download(&job).expect("the cancel");
    settle(&core, &job);
    terminal(&fx, &write_run_config(&good_run_config(&fx)), DONE_OK);
    let second = alice.start_strata_prepare(PROFILE, 0, "after-cancel", Some(IP), true, true);
    assert!(
        second.is_ok(),
        "the node is free after a cancel: {second:?}"
    );
    settle(&core, &second.expect("the second job"));
}

// ── Discard of a stopped or failed Strata row ────────────────────────────────

/// S8d4.9: a discard of a cancelled row removes its `.part` and `.part.chunks` files.
pub(crate) fn s8d4_9_a_discard_of_a_cancelled_row_removes_its_partials() {
    let fx = setup();
    sleeping(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    wait_until("the child runs", || pid_in(&fx, "grand.pid").is_some());
    alice.cancel_download(&job).expect("the cancel");
    settle(&core, &job);
    let folder = fx.models().join("strata").join("models").join("qwen4");
    std::fs::create_dir_all(&folder).expect("the strata folder");
    std::fs::write(folder.join("a.gguf.part"), "partial").expect("a partial");
    std::fs::write(folder.join("a.gguf.part.chunks"), "chunks").expect("the chunks");
    alice
        .discard_download(&job)
        .expect("a stopped row can be discarded");
    assert!(
        !folder.join("a.gguf.part").exists(),
        "the discard removes the `.part` file under strata/"
    );
    assert!(
        !folder.join("a.gguf.part.chunks").exists(),
        "the discard removes the `.part.chunks` file under strata/"
    );
}

/// S8d4.10: a discard of a failed row removes the `.part` and `.part.chunks` files under
/// `<ModelsDir>/strata`, and the link named `.part` as well.
pub(crate) fn s8d4_10_a_discard_of_a_failed_row_removes_the_partial_files() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    write_partials(&fx);
    alice
        .discard_download(&job)
        .expect("a failed row can be discarded");
    let folder = fx.models().join("strata").join("models").join("qwen4");
    assert!(
        !folder.join("a.gguf.part").exists(),
        "the discard removes the `.part` file"
    );
    assert!(
        !folder.join("a.gguf.part.chunks").exists(),
        "the discard removes the `.part.chunks` file"
    );
    assert!(
        std::fs::symlink_metadata(folder.join("link.gguf.part")).is_err(),
        "the discard removes the `.part` link itself"
    );
}

/// S8d4.11: the discard keeps a whole file and does not follow a link: the link's target stays.
pub(crate) fn s8d4_11_a_discard_keeps_a_whole_file_and_a_links_target() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    let outside = write_partials(&fx);
    alice
        .discard_download(&job)
        .expect("a failed row can be discarded");
    let folder = fx.models().join("strata").join("models").join("qwen4");
    assert!(
        folder.join("whole.gguf").is_file(),
        "a whole file under strata/ is kept"
    );
    assert!(
        outside.is_file(),
        "a link is not followed: the file it points to is kept"
    );
}

/// S8d4.12: the discard removes a leftover `prepare-*` folder under the scan's parent.
pub(crate) fn s8d4_12_a_discard_removes_a_leftover_prepare_folder() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    let leftover = fx.parent().join("prepare-leftover");
    std::fs::create_dir_all(&leftover).expect("a leftover job folder");
    std::fs::write(leftover.join("run-config.json"), "{}").expect("a file in it");
    alice
        .discard_download(&job)
        .expect("a failed row can be discarded");
    assert!(
        !leftover.exists(),
        "the discard removes a leftover prepare-* folder"
    );
}

/// A python3 whose body is `body` as written (shell lines), for a child that prints its done
/// line and then goes on.
fn raw_terminal(fx: &Fixture, body: &str) {
    let bin = fx.terminal().join("python").join("bin");
    std::fs::create_dir_all(&bin).expect("the Terminal's python folder");
    std::fs::write(
        fx.terminal().join("setup.py"),
        "# the Terminal's setup, a fake\n",
    )
    .expect("setup.py");
    let path = bin.join("python3");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("the fake python3");
    executable(&path);
}

/// The manager with a prepare exit bound of two seconds, for the phase that waits on a child.
fn manager_with_exit_bound() -> Core {
    manager().with_prepare_exit_bound(Duration::from_secs(2))
}

/// S8d4.13: a linked subfolder under `<ModelsDir>/strata` is not followed: its target's partial
/// is kept.
pub(crate) fn s8d4_13_a_linked_subfolder_keeps_its_targets_partial() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    let target = fx.root().join("elsewhere");
    std::fs::create_dir_all(&target).expect("the link's target folder");
    std::fs::write(target.join("held.gguf.part"), "held").expect("the target's partial");
    let link = fx.models().join("strata").join("linked");
    std::os::unix::fs::symlink(&target, &link).expect("the linked subfolder");
    alice
        .discard_download(&job)
        .expect("a failed row can be discarded");
    assert!(
        target.join("held.gguf.part").is_file(),
        "a linked subfolder is not followed: its target's partial is kept"
    );
}

/// S8d4.14: a leftover `prepare-*` entry that links a folder keeps the folder and its contents.
pub(crate) fn s8d4_14_a_prepare_entry_that_links_a_folder_keeps_the_folder() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    let folder = fx.root().join("kept-folder");
    std::fs::create_dir_all(&folder).expect("the linked folder");
    std::fs::write(folder.join("keep.gguf"), "keep").expect("a file in it");
    std::fs::create_dir_all(fx.parent()).expect("the scan parent");
    std::os::unix::fs::symlink(&folder, fx.parent().join("prepare-link"))
        .expect("the prepare entry that links");
    alice
        .discard_download(&job)
        .expect("a failed row can be discarded");
    assert!(
        folder.join("keep.gguf").is_file(),
        "a prepare-* entry that links a folder keeps the folder's contents"
    );
}

/// S8d4.15: a child that ignores SIGTERM is gone after a cancel within the short exit bound.
pub(crate) fn s8d4_15_a_child_ignoring_term_is_gone_within_the_exit_bound() {
    let fx = setup();
    let pre = format!(
        "trap '' TERM\necho $$ > '{r}/leader.pid'\nsleep 30",
        r = fx.rec().display()
    );
    terminal(&fx, &pre, "");
    let core = Arc::new(manager_with_exit_bound());
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    wait_until("the child runs", || pid_in(&fx, "leader.pid").is_some());
    let leader = pid_in(&fx, "leader.pid").expect("the child's pid");
    alice.cancel_download(&job).expect("the cancel");
    wait_until("the child that ignores TERM is gone", || !alive(leader));
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Cancelled,
        "the row is Cancelled once the child is gone"
    );
}

/// S8d4.16: a `<ModelsDir>/strata` that is itself a link is refused `strata-discard-unsafe`, and
/// the partial in its target is kept.
pub(crate) fn s8d4_16_a_linked_strata_folder_is_refused_and_keeps_the_targets_partial() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    let real = fx.root().join("real-strata");
    let held = real.join("models").join("qwen4");
    std::fs::create_dir_all(&held).expect("the real strata folder");
    std::fs::write(held.join("held.gguf.part"), "held").expect("the target's partial");
    let strata = fx.models().join("strata");
    std::fs::remove_dir_all(&strata).expect("the folder the setup made");
    std::os::unix::fs::symlink(&real, &strata).expect("the strata folder as a link");
    assert_eq!(
        key_of(alice.discard_download(&job)),
        "strata-discard-unsafe",
        "a linked strata folder refuses the discard, it is not followed"
    );
    assert!(
        held.join("held.gguf.part").is_file(),
        "the target's partial is kept"
    );
}

/// S8d4.17: a cancel that lands after the child's done line ends the row Cancelled and writes
/// nothing to the pools. The child prints done, then waits for a gate file the test creates only
/// after the cancel is answered, so the done line is out before the cancel and the child is
/// alive while the cancel lands.
pub(crate) fn s8d4_17_a_cancel_after_the_done_line_ends_cancelled_and_writes_no_pool() {
    let fx = setup();
    let gate = fx.rec().join("gate");
    let body = format!(
        "{rc}\ncat <<JSONL\n{DONE_OK}\nJSONL\necho $$ > '{r}/leader.pid'\n\
i=0\nwhile [ ! -e '{g}' ] && [ \"$i\" -lt 3000 ]; do sleep 0.01; i=$((i+1)); done",
        rc = write_run_config(&good_run_config(&fx)),
        r = fx.rec().display(),
        g = gate.display()
    );
    raw_terminal(&fx, &body);
    let before = pools(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, NAME, Some(IP), true, true)
        .expect("the prepare starts");
    wait_until("the done line is out", || {
        pid_in(&fx, "leader.pid").is_some()
    });
    alice.cancel_download(&job).expect("the cancel");
    std::fs::write(&gate, "").expect("the gate: the child may end now");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Cancelled,
        "a cancel after the done line ends the row Cancelled"
    );
    assert_eq!(pools(&fx), before, "nothing is written to the pools");
}

/// The folder `depth` levels under `<ModelsDir>/strata`, made, with a partial at the bottom.
fn nested_partial(fx: &Fixture, depth: usize) -> PathBuf {
    let mut folder = fx.models().join("strata");
    for level in 0..depth {
        folder = folder.join(format!("d{level}"));
    }
    std::fs::create_dir_all(&folder).expect("the nested folders");
    std::fs::write(folder.join("x.gguf.part"), "partial").expect("the partial at the bottom");
    folder.join("x.gguf.part")
}

/// S8d4.18: a partial tree deeper than the walk's cap is refused `strata-discard-unsafe`, and the
/// row stays listed.
pub(crate) fn s8d4_18_a_tree_deeper_than_the_cap_is_refused_and_the_row_stays() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    let shallow = fx.models().join("strata").join("shallow");
    std::fs::create_dir_all(&shallow).expect("the shallow folder");
    std::fs::write(shallow.join("s.gguf.part"), "shallow").expect("a shallow partial");
    nested_partial(&fx, 40);
    assert_eq!(
        key_of(alice.discard_download(&job)),
        "strata-discard-unsafe",
        "a tree deeper than the cap refuses the discard"
    );
    assert!(
        row_of(&core, &job).is_some(),
        "the refused discard leaves the row listed"
    );
    assert!(
        shallow.join("s.gguf.part").is_file(),
        "a refused discard removes nothing, the shallow partial stays"
    );
}

/// S8d4.19: a partial tree within the walk's cap is cleaned.
pub(crate) fn s8d4_19_a_tree_within_the_cap_is_cleaned() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    let partial = nested_partial(&fx, 20);
    alice
        .discard_download(&job)
        .expect("a tree within the cap is discarded");
    assert!(!partial.exists(), "a partial 20 levels down is removed");
}

/// S8d4.20: a folder with 300 subfolders, each holding a partial, is cleaned fully: the breadth
/// does not exhaust the file descriptors.
pub(crate) fn s8d4_20_a_folder_with_300_subfolders_is_cleaned_fully() {
    let fx = setup();
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = failed_prepare(&fx, &core, &alice);
    let root = fx.models().join("strata").join("wide");
    let mut partials = Vec::new();
    for i in 0..300 {
        let sub = root.join(format!("sub{i:03}"));
        std::fs::create_dir_all(&sub).expect("a sibling subfolder");
        std::fs::write(sub.join("p.gguf.part"), "partial").expect("its partial");
        partials.push(sub.join("p.gguf.part"));
    }
    alice
        .discard_download(&job)
        .expect("a wide tree within the cap is discarded");
    let left = partials.iter().filter(|p| p.exists()).count();
    assert_eq!(left, 0, "every sibling's partial is removed");
}
