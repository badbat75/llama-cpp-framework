//! S8d3 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (7) S8d3 and
//! decisions 3, 5, 6, 7 and 9): `StartStrataPrepareAs` starts the prepare job, the second kind
//! of the download list. The job runs `<install>/hip/terminal/current/python/bin/python3
//! <...>/setup.py --setup <options>` as the instance account, cwd the Terminal folder, in a
//! `prepare-*` folder under the scan's parent, and ends in a Strata model profile and a Shadow.
//! A fake python3 under `<data root>/opt-strata/hip/terminal/current/python/bin/` stands for
//! Strata's Terminal: it records its argv, environment, working folder and mode under
//! `<data root>/record/`, prints the jsonl lines of the phase (an unquoted heredoc, so
//! `$STRATA_INSTALL_DIR` expands in them), and runs the shell lines the phase gives it. A fake
//! `bin/strata` answers the scan that the start runs first. Every phase redirects the data root
//! and runs through `isolated` (the `#[test]`s at the end of `mod.rs`); the verbs are called over
//! the stream, the rows read through the manager.

#[cfg(target_os = "linux")]
use crate::manager::dbus::{ManagerInterface, OBJECT_PATH};
use crate::manager::download::{ChildResult, DownloadChild, DownloadRow, JobState};
use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager};
#[cfg(target_os = "linux")]
use pai_core::client::DownloadState;
use pai_core::client::{ClientError, ManagerClient};
use pai_core::engine::Engine;
use pai_core::hf::HfError;
use pai_core::hf_download::Progress;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account.
const BFF: &str = ":1.9";
/// The longest a wait may take.
const BOUND: Duration = Duration::from_secs(10);
/// The cap of a run config, read by the manager (design (7) decision 7: 1 MiB).
const RUN_CONFIG_CAP: usize = 1 << 20;
/// The environment the shell adds to any child on its own; not the manager's.
const SHELL_OWN: [&str; 4] = ["PWD", "OLDPWD", "SHLVL", "_"];
/// The llama.cpp model profile the prepare starts from, the Strata pool's profile the name refuses,
/// and the instance profile the Shadow goes to.
const PROFILE: &str = "swift";
/// The name the fixture's llama.cpp profile is served under: a prepare names the new Strata
/// profile and its Shadow after it (NB6: no name is chosen).
const SERVED: &str = "Swift";
const TAKEN: &str = "strata-only";
const IP: &str = "strata-ip";
/// The step and the progress the fake prints first, the done line that names the run config.
const STEPS: &str = r#"{"event":"step","n":1,"title":"Splitting the model"}
{"event":"progress","label":"shard2","done_bytes":5,"total_bytes":10}"#;
const DONE_OK: &str =
    r#"{"event":"done","exit_code":0,"run_config":"$STRATA_INSTALL_DIR/run-config.json"}"#;

/// A script written and run in this process holds the lock from its write to its run (ETXTBSY).
static EXEC_LOCK: Mutex<()> = Mutex::new(());

/// The answer of `strata scan` for the prepare: one build with its two shards, all there.
const ANSWER: &str = r#"{"schema_version":1,"ok":true,"verify":"size","problems":[],"builds":[{"family":"qwen4","model":"UD-Q8_K_XL","title":"Qwen4-35B-A3B UD-Q8_K_XL","state":"partial","custom":false,"can_start":true,"files":[{"role":"shard1","name":"a-00001.gguf","path":"{S1}","bytes":4,"verified":"size"},{"role":"shard2","name":"a-00002.gguf","path":"{S2}","bytes":4,"verified":"size"}],"missing":[],"optional_missing":[],"download_gb":0.0,"prepared":[]}]}"#;

/// One run of the Terminal's python3 that the fake recorded.
struct Run {
    /// `argv[0]` is the program, `argv[1]` the setup.py, `argv[2]` `--setup`, then the options.
    argv: Vec<String>,
    env: BTreeMap<String, String>,
    cwd: PathBuf,
    mode: String,
}

/// What the fake Terminal does: shell lines before it prints, its steps and progress, a gate it
/// waits on after them (a file to create), and its done line.
#[derive(Default)]
struct Child {
    pre: String,
    steps: String,
    gate: Option<PathBuf>,
    done: String,
}

impl Child {
    /// Steps, progress and a done with exit 0 that names a run config written by `pre`.
    fn good(rc: &str) -> Self {
        Self {
            pre: write_run_config(rc),
            steps: STEPS.into(),
            gate: None,
            done: DONE_OK.into(),
        }
    }
}

/// The shell line that writes the run config the done line names, in the job's folder.
fn write_run_config(rc: &str) -> String {
    format!("printf '%s' '{rc}' > \"$STRATA_INSTALL_DIR\"/run-config.json")
}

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

    /// Where the fakes record each run: outside every job folder.
    fn rec(&self) -> PathBuf {
        self.root().join("record")
    }

    /// The node's models folder, where Strata's files go (`<ModelsDir>/strata`).
    fn models(&self) -> PathBuf {
        crate::paths::default_models_dir()
    }

    fn strata_dir(&self) -> PathBuf {
        crate::paths::engine_config_dir_of(Engine::Strata)
    }

    /// The folder every job's folder is made in (decision 3).
    fn parent(&self) -> PathBuf {
        crate::paths::strata_scan_parent()
    }

    /// The release file a gated child waits for.
    fn release(&self) -> PathBuf {
        self.root().join("release")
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

/// A fresh data root: llama.cpp's pool with `swift` (a model file), Strata's pool with one
/// profile named `TAKEN`, one instance profile `IP` with no Shadow, the two shards of the scan,
/// the prepared files a run config may name, and Strata installed with a fake scan.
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
    std::fs::write(
        strata.join("models.ini"),
        format!("[{TAKEN}]\ndisplay-name = {TAKEN}\n"),
    )
    .expect("Strata's model pool");
    std::fs::write(strata.join("instance-profiles.ini"), format!("[{IP}]\n"))
        .expect("Strata's instance profile pool");
    let shard1 = fx.models().join("models/qwen4/a-00001.gguf");
    let shard2 = fx.models().join("models/qwen4/a-00002.gguf");
    for shard in [&shard1, &shard2] {
        std::fs::create_dir_all(shard.parent().expect("parent")).expect("the models folder");
        std::fs::write(shard, "gguf").expect("a shard");
    }
    // The prepared files of a run config: inside `<ModelsDir>/strata`, so the manager accepts them.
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

/// Strata's Terminal as the fake: `setup.py` (a file the check finds) and the `python3` that
/// records its run and then plays `child`.
fn terminal(fx: &Fixture, child: &Child) {
    let python = fx.terminal().join("python").join("bin");
    std::fs::create_dir_all(&python).expect("the Terminal's python folder");
    std::fs::write(
        fx.terminal().join("setup.py"),
        "# the Terminal's setup, a fake\n",
    )
    .expect("setup.py");
    let gate = match &child.gate {
        Some(path) => format!(
            "i=0\nwhile [ ! -e '{}' ] && [ \"$i\" -lt 2000 ]; do sleep 0.01; i=$((i+1)); done",
            path.display()
        ),
        None => String::new(),
    };
    let script = format!(
        "#!/bin/sh\np=$$\nprintf '%s\\n' \"$0\" \"$@\" > '{r}'/$p.argv\nenv > '{r}'/$p.env\n\
pwd > '{r}'/$p.cwd\nstat -c %a \"$STRATA_INSTALL_DIR\" > '{r}'/$p.mode\n{pre}\ncat <<JSONL\n{steps}\nJSONL\n\
{gate}\ncat <<JSONL\n{done}\nJSONL\nexit 0\n",
        r = fx.rec().display(),
        pre = child.pre,
        steps = child.steps,
        gate = gate,
        done = child.done,
    );
    let path = python.join("python3");
    std::fs::write(&path, script).expect("the fake python3");
    executable(&path);
}

/// The runs the fake Terminal recorded, one per child started.
fn runs(fx: &Fixture) -> Vec<Run> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(fx.rec()) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(pid) = name.strip_suffix(".argv") else {
            continue;
        };
        let read = |ext: &str| {
            std::fs::read_to_string(fx.rec().join(format!("{pid}.{ext}")))
                .expect("a record of the run")
        };
        out.push(Run {
            argv: read("argv").lines().map(str::to_string).collect(),
            env: parse_env(&read("env")),
            cwd: PathBuf::from(read("cwd").trim_end()),
            mode: read("mode").trim().to_string(),
        });
    }
    out
}

/// The one run the fake recorded.
fn only_run(fx: &Fixture) -> Run {
    let mut all = runs(fx);
    assert_eq!(all.len(), 1, "the Terminal's python ran exactly once");
    all.remove(0)
}

/// The variables of an `env` listing, without the ones the shell adds on its own.
fn parse_env(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| !SHELL_OWN.contains(key))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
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

/// The text of Strata's model pool and instance profile pool, as they stand.
fn pools(fx: &Fixture) -> (String, String) {
    let read = |name: &str| std::fs::read_to_string(fx.strata_dir().join(name)).unwrap_or_default();
    (read("models.ini"), read("instance-profiles.ini"))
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

// ── the stream (pipe), unix ─────────────────────────────────────────────────

/// `core` served as `caller` on one end of a socket pair; pai-core's stream client on the other.
#[cfg(unix)]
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

/// The rows of `DownloadsAs` as the stream carries them: the pipe client's row has no engine or
/// phase, so the reply is read as the wire sends it.
#[cfg(unix)]
fn wire_downloads(core: &Arc<Core>, principal: &str) -> Vec<serde_json::Value> {
    use std::os::unix::net::UnixStream;
    let (s0, mut s1) = UnixStream::pair().expect("socket pair");
    s1.set_read_timeout(Some(BOUND)).expect("read timeout");
    let served = core.clone();
    let _server = std::thread::spawn(move || {
        crate::manager::pipe::serve_stream(&served, Caller(BFF.into()), s0)
    });
    let request = serde_json::json!({"method": "DownloadsAs", "principal": principal});
    pai_core::client::pipe::write_frame(&mut s1, request.to_string().as_bytes())
        .expect("the request is written");
    let body = pai_core::client::pipe::read_frame(&mut s1)
        .expect("a reply frame")
        .expect("a frame, not the end of the stream");
    let reply: serde_json::Value = serde_json::from_slice(&body).expect("a JSON reply");
    reply
        .get("ok")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_else(|| panic!("no ok rows in {reply}"))
}

/// A llama.cpp download child that holds its job until `release` is set (or its bound passes).
struct HoldChild {
    release: Arc<AtomicBool>,
}

impl DownloadChild for HoldChild {
    fn run(
        &self,
        _request: &crate::manager::download::DownloadRequest,
        _models_dir: &Path,
        cancel: &AtomicBool,
        _progress: &mut dyn FnMut(&Progress),
    ) -> Result<ChildResult, HfError> {
        let started = Instant::now();
        while !self.release.load(Ordering::SeqCst)
            && !cancel.load(Ordering::SeqCst)
            && started.elapsed() < BOUND
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(HfError::Cancelled)
    }
}

/// The manager with a llama.cpp download child that holds, for the busy pins of 4b.
#[cfg(unix)]
fn core_with_holding_download(release: Arc<AtomicBool>) -> Arc<Core> {
    Arc::new(manager().with_download_child(HoldChild { release }))
}

/// The run config of the good phases: the pack and the trunk, inside `<ModelsDir>/strata`.
fn good_run_config(fx: &Fixture) -> String {
    format!(
        r#"{{"args":["--pack","{}","--native-dense-gguf","{}"]}}"#,
        pack(fx).display(),
        native(fx).display()
    )
}

/// S8d3.1: a run config naming `/etc/passwd` fails the job and writes nothing.
#[cfg(unix)]
pub(crate) fn s8d3_1_a_run_config_naming_passwd_fails_and_writes_nothing() {
    let fx = setup();
    terminal(&fx, &Child::good(r#"{"args":["--pack","/etc/passwd"]}"#));
    let before = pools(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "a path outside the folder fails the job"
    );
    assert!(
        row.error
            .as_deref()
            .unwrap_or("")
            .contains("strata-placed-path-refused"),
        "the refusal is strata-placed-path-refused: {:?}",
        row.error
    );
    assert_eq!(pools(&fx), before, "nothing is written from the run config");
}

/// S8d3.2: a `done` with exit 0 that names no run config fails the job and writes nothing.
#[cfg(unix)]
pub(crate) fn s8d3_2_a_done_with_no_run_config_fails_and_writes_nothing() {
    let fx = setup();
    terminal(
        &fx,
        &Child {
            pre: String::new(),
            steps: STEPS.into(),
            gate: None,
            done: r#"{"event":"done","exit_code":0}"#.into(),
        },
    );
    let before = pools(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "a done with no run config fails"
    );
    assert_eq!(row.profile, None, "no profile is named");
    assert_eq!(pools(&fx), before, "nothing is written");
}

/// S8d3.3: a second prepare while one runs is `download-busy`.
#[cfg(unix)]
pub(crate) fn s8d3_3_a_second_prepare_while_one_runs_is_download_busy() {
    let fx = setup();
    let mut child = Child::good(&good_run_config(&fx));
    child.gate = Some(fx.release());
    terminal(&fx, &child);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let first = alice
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the first prepare starts");
    let second = alice.start_strata_prepare(PROFILE, 0, None, true, true);
    assert_eq!(
        key_of(second),
        "download-busy",
        "one job at a time on the node"
    );
    std::fs::write(fx.release(), "").expect("release the job");
    settle(&core, &first);
}

/// S8d3.4: a llama.cpp download while a prepare runs is `download-busy`.
#[cfg(unix)]
pub(crate) fn s8d3_4_a_download_while_a_prepare_runs_is_download_busy() {
    let fx = setup();
    let mut child = Child::good(&good_run_config(&fx));
    child.gate = Some(fx.release());
    terminal(&fx, &child);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the prepare starts");
    let download = alice.start_download("org/repo", "model.gguf", &[], "llama-one");
    assert_eq!(
        key_of(download),
        "download-busy",
        "the node runs one job at a time"
    );
    std::fs::write(fx.release(), "").expect("release the job");
    settle(&core, &job);
}

/// S8d3.5: a prepare while a llama.cpp download runs is `download-busy`.
#[cfg(unix)]
pub(crate) fn s8d3_5_a_prepare_while_a_download_runs_is_download_busy() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let release = Arc::new(AtomicBool::new(false));
    let core = core_with_holding_download(release.clone());
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    alice
        .start_download("org/repo", "model.gguf", &[], "llama-one")
        .expect("the download starts");
    let prepare = alice.start_strata_prepare(PROFILE, 0, Some(IP), true, true);
    assert_eq!(
        key_of(prepare),
        "download-busy",
        "the node runs one job at a time"
    );
    release.store(true, Ordering::SeqCst);
}

/// S8d3.6: the child is Strata's Terminal python on `setup.py --setup <options>`, cwd the
/// Terminal folder.
#[cfg(unix)]
pub(crate) fn s8d3_6_the_child_is_the_terminal_python_on_setup_in_the_terminal_folder() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    settle(&core, &job);
    let run = only_run(&fx);
    let python = fx.terminal().join("python").join("bin").join("python3");
    let setup = fx.terminal().join("setup.py");
    assert_eq!(
        run.argv[0],
        python.display().to_string(),
        "the Terminal's python"
    );
    assert_eq!(
        run.argv[1],
        setup.display().to_string(),
        "the Terminal's setup.py"
    );
    assert_eq!(run.argv[2], "--setup", "setup.py in its setup mode");
    let canon = |p: &Path| std::fs::canonicalize(p).expect("a folder that exists");
    assert_eq!(
        canon(&run.cwd),
        canon(&fx.terminal()),
        "cwd is the Terminal folder"
    );
}

/// S8d3.7: the options after `--setup` are the install options of the chosen build, the
/// shards given by role.
#[cfg(unix)]
pub(crate) fn s8d3_7_the_options_are_the_install_options_of_the_build() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    settle(&core, &job);
    let run = only_run(&fx);
    let options = &run.argv[3..];
    let shard1 = fx.models().join("models/qwen4/a-00001.gguf");
    let shard2 = fx.models().join("models/qwen4/a-00002.gguf");
    let pairs = [
        ("--family", "qwen4"),
        ("--model", "UD-Q8_K_XL"),
        (
            "--gguf-dir",
            &fx.models().join("models/qwen4").display().to_string(),
        ),
        ("--gguf-file", &format!("shard1={}", shard1.display())),
        ("--gguf-file", &format!("shard2={}", shard2.display())),
        (
            "--data-dir",
            &fx.models().join("strata").display().to_string(),
        ),
        ("--output", "jsonl"),
        ("--mtp", "on"),
        ("--vision", "gpu"),
        ("--draft-vocab", "cjk"),
        ("--source", "huggingface"),
    ];
    for (flag, value) in pairs {
        let found = options.windows(2).any(|w| w[0] == flag && w[1] == value);
        assert!(found, "{flag} {value} is among the options: {options:?}");
    }
    for flag in ["--yes", "--no-start"] {
        assert!(
            options.iter().any(|o| o == flag),
            "{flag} is among the options"
        );
    }
}

/// S8d3.8: the child's environment is the fixed set, with `STRATA_INSTALL_DIR` the job folder.
#[cfg(unix)]
pub(crate) fn s8d3_8_the_child_sees_the_job_folder_as_its_install_dir() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    settle(&core, &job);
    let run = only_run(&fx);
    let keys: BTreeSet<&str> = run.env.keys().map(String::as_str).collect();
    let expected: BTreeSet<&str> = [
        "PATH",
        "HOME",
        "XDG_STATE_HOME",
        "STRATA_CONTROL_INSTALL",
        "STRATA_INSTALL_DIR",
        "PYTHONNOUSERSITE",
    ]
    .into_iter()
    .collect();
    assert_eq!(keys, expected, "only the variables decision 3 names");
    let install = PathBuf::from(&run.env["STRATA_INSTALL_DIR"]);
    assert_eq!(
        install.parent(),
        Some(fx.parent().as_path()),
        "the job folder is under the parent"
    );
    let name = install
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .to_string();
    let hex = name.strip_prefix("prepare-").expect("a prepare- folder");
    assert!(
        hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        "32 hex digits after prepare-: {name}"
    );
    assert_eq!(run.env["STRATA_CONTROL_INSTALL"], "1");
    assert_eq!(run.env["PYTHONNOUSERSITE"], "1");
    assert!(
        PathBuf::from(&run.env["HOME"]).starts_with(&install),
        "HOME is in the job folder"
    );
    assert!(
        PathBuf::from(&run.env["XDG_STATE_HOME"]).starts_with(&install),
        "XDG_STATE_HOME is in the job folder"
    );
}

/// S8d3.9: the job folder is `prepare-*` under the parent, mode 0700 while the child runs.
#[cfg(unix)]
pub(crate) fn s8d3_9_the_job_folder_is_0700_while_the_child_runs() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    settle(&core, &job);
    let run = only_run(&fx);
    assert_eq!(
        run.mode, "700",
        "the job folder is owner-only while the child runs"
    );
}

/// S8d3.10: no job folder is left after a done that ends the job.
#[cfg(unix)]
pub(crate) fn s8d3_10_the_job_folder_is_gone_after_done() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "the job is done");
    assert!(
        prepare_folders(&fx).is_empty(),
        "no prepare- folder remains"
    );
    let run = only_run(&fx);
    assert!(
        !Path::new(&run.env["STRATA_INSTALL_DIR"]).exists(),
        "the job folder is gone"
    );
}

/// S8d3.11: no job folder is left after a failed job (a done with exit 3).
#[cfg(unix)]
pub(crate) fn s8d3_11_the_job_folder_is_gone_after_a_failure() {
    let fx = setup();
    let mut child = Child::good(&good_run_config(&fx));
    child.done =
        r#"{"event":"done","exit_code":3,"run_config":"$STRATA_INSTALL_DIR/run-config.json"}"#
            .into();
    terminal(&fx, &child);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "a done with exit 3 fails the job"
    );
    assert!(
        prepare_folders(&fx).is_empty(),
        "no prepare- folder remains"
    );
}

/// S8d3.12: a done with a nonzero exit writes nothing, even with a valid run config beside it.
#[cfg(unix)]
pub(crate) fn s8d3_12_a_nonzero_exit_writes_nothing() {
    let fx = setup();
    let mut child = Child::good(&good_run_config(&fx));
    child.done =
        r#"{"event":"done","exit_code":3,"run_config":"$STRATA_INSTALL_DIR/run-config.json"}"#
            .into();
    terminal(&fx, &child);
    let before = pools(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Failed, "the exit code is the verdict");
    assert_eq!(pools(&fx), before, "nothing is written");
}

/// S8d3.13: a run config over 1 MiB is refused and nothing is written.
#[cfg(unix)]
pub(crate) fn s8d3_13_a_run_config_over_1_mib_is_refused() {
    let fx = setup();
    let big = fx.root().join("rc-over.json");
    std::fs::write(&big, padded(&fx, RUN_CONFIG_CAP + 1)).expect("the over-cap run config");
    let child = child_with_run_config_file(&big);
    let before = pools(&fx);
    let (core, started) = start_once(&fx, child);
    let job = started.expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "a run config over the cap fails the job"
    );
    assert!(
        row.error
            .as_deref()
            .unwrap_or("")
            .contains("strata-run-config-bad"),
        "the refusal is strata-run-config-bad: {:?}",
        row.error
    );
    assert_eq!(pools(&fx), before, "nothing is written");
}

/// A valid JSON object of exactly `total` bytes: the profile's pack, and a padding string.
fn padded(fx: &Fixture, total: usize) -> String {
    let head = format!(r#"{{"args":["--pack","{}"],"pad":""#, pack(fx).display());
    let tail = r#""}"#;
    let fill = total - head.len() - tail.len();
    format!("{head}{}{tail}", "a".repeat(fill))
}

/// Runs one start with `child`, over the pipe, and answers the core and the start's result.
fn start_once(fx: &Fixture, child: Child) -> (Arc<Core>, Result<String, ClientError>) {
    terminal(fx, &child);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let started = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true);
    (core, started)
}

/// A child whose run config is the file `rc`, copied into the job folder by its shell.
fn child_with_run_config_file(rc: &Path) -> Child {
    Child {
        pre: format!(
            "cp '{}' \"$STRATA_INSTALL_DIR\"/run-config.json",
            rc.display()
        ),
        steps: STEPS.into(),
        gate: None,
        done: DONE_OK.into(),
    }
}

/// S8d3.27: a run config of exactly the cap is read and accepted.
#[cfg(unix)]
pub(crate) fn s8d3_27_a_run_config_at_the_cap_is_accepted() {
    let fx = setup();
    let at = fx.root().join("rc-at.json");
    std::fs::write(&at, padded(&fx, RUN_CONFIG_CAP)).expect("the at-cap run config");
    let (core, started) = start_once(&fx, child_with_run_config_file(&at));
    let job = started.expect("the start is accepted");
    assert_eq!(
        settle(&core, &job).state,
        JobState::Done,
        "exactly the cap is accepted"
    );
}

/// S8d3.28: a run config that is a link inside the job folder to a file outside is refused.
#[cfg(unix)]
pub(crate) fn s8d3_28_a_link_to_a_file_outside_is_refused() {
    let fx = setup();
    let outside = fx.root().join("outside-run.json");
    std::fs::write(&outside, good_run_config(&fx)).expect("the outside run config");
    let mut child = Child::good(&good_run_config(&fx));
    child.pre = format!(
        "ln -s '{}' \"$STRATA_INSTALL_DIR\"/run-config.json",
        outside.display()
    );
    let before = pools(&fx);
    let (core, started) = start_once(&fx, child);
    let job = started.expect("the start is accepted");
    assert_eq!(
        settle(&core, &job).state,
        JobState::Failed,
        "a link out fails the job"
    );
    assert_eq!(pools(&fx), before, "nothing is written");
}

/// S8d3.29: a run config that is a link inside the job folder to a file under `<ModelsDir>/strata`
/// is refused: the file is inside the node's folder but not inside the job's.
#[cfg(unix)]
pub(crate) fn s8d3_29_a_link_to_a_file_under_strata_is_refused() {
    let fx = setup();
    let inside = fx.models().join("strata").join("inside-run.json");
    std::fs::write(&inside, good_run_config(&fx)).expect("the run config under strata");
    let mut child = Child::good(&good_run_config(&fx));
    child.pre = format!(
        "ln -s '{}' \"$STRATA_INSTALL_DIR\"/run-config.json",
        inside.display()
    );
    let before = pools(&fx);
    let (core, started) = start_once(&fx, child);
    let job = started.expect("the start is accepted");
    assert_eq!(
        settle(&core, &job).state,
        JobState::Failed,
        "a link into strata fails the job"
    );
    assert_eq!(pools(&fx), before, "nothing is written");
}

/// S8d3.30: the job folder itself named as the run config is refused.
#[cfg(unix)]
pub(crate) fn s8d3_30_the_job_folder_named_as_run_config_is_refused() {
    let fx = setup();
    let mut child = Child::good(&good_run_config(&fx));
    child.done = r#"{"event":"done","exit_code":0,"run_config":"$STRATA_INSTALL_DIR"}"#.into();
    let before = pools(&fx);
    let (core, started) = start_once(&fx, child);
    let job = started.expect("the start is accepted");
    assert_eq!(
        settle(&core, &job).state,
        JobState::Failed,
        "a folder is no run config"
    );
    assert_eq!(pools(&fx), before, "nothing is written");
}

/// S8d3.31: over the pipe an empty instance profile means no Shadow.
#[cfg(unix)]
pub(crate) fn s8d3_31_an_empty_instance_profile_over_the_pipe_is_no_shadow() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let before = pools(&fx).1;
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(""), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Done,
        "the profile is written without a Shadow"
    );
    assert_eq!(row.shadow, None, "no Shadow is named");
    assert_eq!(
        pools(&fx).1,
        before,
        "the instance profile pool is unchanged"
    );
}

/// S8d3.32: when the Shadow cannot be written, the model profile written before it is rolled back:
/// both pool files are byte-identical to before.
#[cfg(unix)]
pub(crate) fn s8d3_32_a_failed_shadow_write_leaves_no_model_profile() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    // The Shadow's pool is written by temp file and rename: `instance-profiles.ini.tmp` is the
    // temp file's name. A non-empty folder there makes its create fail, while the model profile
    // pool, a sibling with its own temp name, stays writable.
    let temp = fx.strata_dir().join("instance-profiles.ini.tmp");
    std::fs::create_dir_all(temp.join("blocker")).expect("a folder where the temp file goes");
    let before = pools(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "a Shadow that cannot be written fails the job"
    );
    assert_eq!(
        pools(&fx),
        before,
        "the model profile written first is rolled back: both pool files are as they were"
    );
}

/// NB3 D1: with a record file holding neutral keys for a Strata profile, a Shadow write that
/// fails leaves Strata's `models.ini` byte-identical to before: the rollback restores the form,
/// never the view with the record's keys written into it.
#[cfg(unix)]
pub(crate) fn nb3_d1_a_failed_shadow_write_rolls_back_the_form_not_the_view() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    std::fs::write(
        crate::paths::model_profiles_ini(),
        format!("[{TAKEN}]\ntemperature = 0.3\n"),
    )
    .expect("the record");
    let temp = fx.strata_dir().join("instance-profiles.ini.tmp");
    std::fs::create_dir_all(temp.join("blocker")).expect("a folder where the temp file goes");
    let before = pools(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "the Shadow write fails the job"
    );
    assert_eq!(
        pools(&fx),
        before,
        "both pool files are as they were, no neutral key in the form"
    );
}

/// S8d3.32b: a Shadow write that fails after the model profile landed, with the pool then not
/// restorable, fails the job with the rollback reason `strata-scan-why-rollback`, never the
/// write's own. The profile write must succeed and the restore must fail, so the test steps in
/// between: `model-tags.ini` is a FIFO, which the pool write reads right after `models.ini`
/// landed; a thread serving it sees the new section there and puts a folder where the restore's
/// temp file goes (`models.ini.tmp`). The Shadow's own temp is blocked from the start.
#[cfg(unix)]
pub(crate) fn s8d3_32b_a_failed_shadow_write_and_a_failed_restore_fail_as_a_rollback() {
    use std::os::unix::fs::OpenOptionsExt;
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let strata = fx.strata_dir();
    std::fs::create_dir_all(strata.join("instance-profiles.ini.tmp").join("blocker"))
        .expect("a folder where the Shadow's temp file goes");
    let tags = strata.join("model-tags.ini");
    nix::unistd::mkfifo(&tags, nix::sys::stat::Mode::S_IRWXU).expect("a FIFO for the tags");
    let stop = Arc::new(AtomicBool::new(false));
    let hooked = Arc::new(AtomicBool::new(false));
    let server = {
        let (stop, hooked, strata) = (stop.clone(), hooked.clone(), strata.clone());
        std::thread::spawn(move || {
            let started = Instant::now();
            while !stop.load(Ordering::SeqCst) && started.elapsed() < BOUND {
                // ENXIO while no reader waits: look again.
                let Ok(writer) = std::fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(nix::libc::O_NONBLOCK)
                    .open(&tags)
                else {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                };
                let pool = std::fs::read_to_string(strata.join("models.ini")).unwrap_or_default();
                let sections = pool.lines().filter(|l| l.starts_with('[')).count();
                if sections >= 2 && !hooked.load(Ordering::SeqCst) {
                    std::fs::create_dir_all(strata.join("models.ini.tmp").join("blocker"))
                        .expect("a folder where the restore's temp file goes");
                    hooked.store(true, Ordering::SeqCst);
                }
                drop(writer);
            }
        })
    };
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    stop.store(true, Ordering::SeqCst);
    server.join().expect("the FIFO thread");
    assert!(
        hooked.load(Ordering::SeqCst),
        "the model profile was written before the restore was blocked"
    );
    assert_eq!(row.state, JobState::Failed, "the job fails");
    let error = row.error.as_deref().unwrap_or("");
    assert!(
        error.contains("strata-scan-failed") && error.contains("strata-scan-why-rollback"),
        "the row names the rollback, not the write: {:?}",
        row.error
    );
    let pool = std::fs::read_to_string(strata.join("models.ini")).expect("Strata's pool");
    assert_eq!(
        pool.lines().filter(|l| l.starts_with('[')).count(),
        2,
        "the restore failed, so the new profile is still there: {pool:?}"
    );
}

/// S8d3.33: a non-member is refused NotAuthorized before the profile, the build or the name is
/// judged: the refusal does not depend on what the request names.
#[cfg(unix)]
pub(crate) fn s8d3_33_a_non_member_is_refused_before_the_request_is_judged() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let bob = bff.acting_for("bob");
    assert_eq!(
        bob.start_strata_prepare("ghost", 7, Some("no-such"), true, true),
        Err(ClientError::NotAuthorized),
        "the caller is refused first"
    );
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d3.34: over D-Bus, a non-member is NotAuthorized and no job starts.
#[cfg(target_os = "linux")]
pub(crate) fn s8d3_34_dbus_a_non_member_is_not_authorized() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_dbus(&core, BFF);
    let bob = bff.acting_for("bob");
    assert_eq!(
        bob.start_strata_prepare(PROFILE, 0, Some(IP), true, true),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`"
    );
    assert!(core
        .downloads(&Caller(BFF.into()))
        .expect("the list")
        .is_empty());
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d3.14: a stranger is not authorized to start a prepare, and no job is registered.
#[cfg(unix)]
pub(crate) fn s8d3_14_a_non_member_is_not_authorized() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let bob = bff.acting_for("bob");
    assert_eq!(
        bob.start_strata_prepare(PROFILE, 0, Some(IP), true, true),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`"
    );
    assert!(core
        .downloads(&Caller(BFF.into()))
        .expect("the list")
        .is_empty());
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d3.15: a build index the fresh scan does not hold is refused before any job.
#[cfg(unix)]
pub(crate) fn s8d3_15_an_unknown_build_is_refused_before_any_job() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let refused = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 7, Some(IP), true, true);
    assert_eq!(
        key_of(refused),
        "strata-build-unknown",
        "build 7 is not in the scan"
    );
    assert!(core
        .downloads(&Caller(BFF.into()))
        .expect("the list")
        .is_empty());
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d3.16: an instance profile the pool does not hold is refused before any job.
#[cfg(unix)]
pub(crate) fn s8d3_16_an_unknown_instance_profile_is_refused_before_any_job() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let refused =
        bff.acting_for("alice")
            .start_strata_prepare(PROFILE, 0, Some("no-such"), true, true);
    assert_eq!(key_of(refused), "strata-instance-profile-unknown");
    assert!(core
        .downloads(&Caller(BFF.into()))
        .expect("the list")
        .is_empty());
}

/// S8d3.16b (S8d3 open item): the id `*` is no profile id. llama.cpp's `[*]` defaults section,
/// even with a `model` key of its own, is never prepared from: `no-model-profile-named`, no job,
/// no child. The control: `swift`, with the same arguments, starts.
#[cfg(unix)]
pub(crate) fn s8d3_16b_the_star_section_is_no_profile_to_prepare() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let pool = crate::paths::engine_config_dir().join("models.ini");
    let text = std::fs::read_to_string(&pool).expect("llama.cpp's model pool");
    let swift = fx.models().join("swift").join("swift.gguf");
    std::fs::write(&pool, format!("[*]\nmodel = {}\n{text}", swift.display()))
        .expect("a `[*]` with a model");
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let refused = alice.start_strata_prepare("*", 0, Some(IP), true, true);
    assert_eq!(
        key_of(refused),
        "no-model-profile-named",
        "`*` is no profile id"
    );
    assert!(core
        .downloads(&Caller(BFF.into()))
        .expect("the list")
        .is_empty());
    assert!(runs(&fx).is_empty(), "no child is started");
    alice
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("control: the same request for swift starts");
}

/// S8d3.18: a done with a run config writes the Strata model profile and its Shadow, and the row
/// names the profile.
#[cfg(unix)]
pub(crate) fn s8d3_18_a_done_writes_the_profile_and_the_shadow() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "the job is done");
    let id = row.profile.clone().expect("a done row names its profile");
    let entry = row.shadow.clone().expect("a done row names its Shadow");
    let shadow_id = entry
        .strip_prefix(&format!("{IP}/"))
        .expect("the row names an entry of the instance profile")
        .to_string();
    assert!(
        shadow_id.len() == 8
            && shadow_id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "the Shadow has its own 8 lowercase hex digit id: {shadow_id}"
    );
    assert_ne!(shadow_id, id, "the Shadow's id is not the model profile's");
    assert!(
        id.len() == 8
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "the profile id is 8 lowercase hex digits: {id}"
    );
    let models = pai_core::ini::read_all(&fx.strata_dir().join("models.ini"));
    let profile = models
        .iter()
        .find(|s| s.id == id)
        .expect("the new Strata model profile");
    assert_eq!(
        profile.keys.get("display-name").map(String::as_str),
        Some(SERVED),
        "NB6: no name is chosen: the new Strata profile is named after the profile it prepares from"
    );
    assert_eq!(
        profile
            .keys
            .get("pack")
            .map(|p| std::fs::canonicalize(p).expect("the pack")),
        Some(std::fs::canonicalize(pack(&fx)).expect("the pack")),
        "the profile's pack is the run config's"
    );
    let instances = pai_core::ini::read_all(&fx.strata_dir().join("instance-profiles.ini"));
    let shadow = instances
        .iter()
        .find(|s| s.id == entry)
        .expect("the Shadow of the instance profile");
    assert_eq!(
        shadow.keys.get("same-as").map(String::as_str),
        Some(id.as_str()),
        "the Shadow's same-as is the model profile's id"
    );
    // No other section of Strata's two files carries the Shadow's id.
    for file in ["models.ini", "instance-profiles.ini"] {
        let elsewhere = pai_core::ini::read_all(&fx.strata_dir().join(file))
            .into_iter()
            .filter(|s| s.id != entry && s.id != id)
            .any(|s| s.id.rsplit('/').next() == Some(shadow_id.as_str()));
        assert!(!elsewhere, "{file} holds the Shadow id elsewhere");
    }
    assert_ne!(
        shadow.keys.get("enabled").map(String::as_str),
        Some("false"),
        "with no Shadow on, the new one is on"
    );
}

/// S8d3.19: the progress and the step of the job reach its row while it runs.
#[cfg(unix)]
pub(crate) fn s8d3_19_progress_and_the_step_reach_the_row() {
    let fx = setup();
    let mut child = Child::good(&good_run_config(&fx));
    child.gate = Some(fx.release());
    terminal(&fx, &child);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = wait_for(&core, &job, "the progress", |row| row.done == 5);
    assert_eq!(row.total, 10, "the progress's total");
    assert_eq!(row.engine, "strata", "the row names its engine");
    assert_eq!(
        row.phase.as_deref(),
        Some("Splitting the model"),
        "the step's title"
    );
    let wire = wire_downloads(&core, "alice");
    let mine = wire
        .iter()
        .find(|r| r["job"] == job)
        .expect("the Strata row on the wire");
    assert_eq!(mine["engine"], "strata", "the wire row names its engine");
    assert_eq!(
        mine["phase"], "Splitting the model",
        "the wire row names its phase"
    );
    std::fs::write(fx.release(), "").expect("release the job");
    assert_eq!(settle(&core, &job).state, JobState::Done);
}

/// S8d3.20: an instance profile with a Shadow on gets the new Shadow switched off.
#[cfg(unix)]
pub(crate) fn s8d3_20_a_new_shadow_is_off_while_one_is_on() {
    let fx = setup();
    std::fs::write(
        fx.strata_dir().join("models.ini"),
        format!("[strata-only]\ndisplay-name = {TAKEN}\n[old]\ndisplay-name = Old\n"),
    )
    .expect("Strata's model pool with one more profile");
    std::fs::write(
        fx.strata_dir().join("instance-profiles.ini"),
        format!("[{IP}]\n[{IP}/old]\n"),
    )
    .expect("the instance profile with its Shadow on");
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "the job is done");
    let entry = row.shadow.expect("the row names its Shadow");
    let instances = pai_core::ini::read_all(&fx.strata_dir().join("instance-profiles.ini"));
    let shadow = instances
        .iter()
        .find(|s| s.id == entry)
        .expect("the new Shadow");
    assert_eq!(
        shadow.keys.get("enabled").map(String::as_str),
        Some("false"),
        "one Shadow is on already: the new one is written off"
    );
}

/// S8d3.21: the protocol is 20 (superseded by S8d8a: 22), the version that carries `StartStrataPrepareAs`.
#[cfg(unix)]
pub(crate) fn s8d3_21_protocol_is_20() {
    assert_eq!(
        crate::manager::pipe::PROTOCOL,
        30,
        "StartStrataPrepareAs bumps the protocol"
    );
}

/// The bus of the bff, served as `sender` over a socket pair; pai-core's D-Bus client on the other.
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

/// The job's row as the bff reads it over D-Bus (`DownloadsAs`), once `done` says so.
#[cfg(target_os = "linux")]
fn dbus_row(
    bff: &pai_core::client::dbus::DbusClient,
    job: &str,
    done: impl Fn(&pai_core::client::DownloadJob) -> bool,
) -> pai_core::client::DownloadJob {
    let started = Instant::now();
    loop {
        let rows = bff
            .acting_for("alice")
            .downloads()
            .expect("DownloadsAs as alice");
        if let Some(row) = rows.into_iter().find(|r| r.job == job) {
            if done(&row) {
                return row;
            }
        }
        assert!(
            started.elapsed() < BOUND,
            "the D-Bus row of {job} never got there"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// S8d3.22: over D-Bus, `StartStrataPrepareAs` as `alice` starts a job that ends in a profile.
#[cfg(target_os = "linux")]
pub(crate) fn s8d3_22_dbus_start_strata_prepare_starts_a_job() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_dbus(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("StartStrataPrepareAs as alice");
    let row = dbus_row(&bff, &job, |r| r.state != DownloadState::Running);
    assert_eq!(row.state, DownloadState::Done, "the job ends in a profile");
    assert!(row.profile.is_some(), "the done row names its profile");
}

/// S8d3.23: over D-Bus, the row of a running Strata job names its engine and its phase.
#[cfg(target_os = "linux")]
pub(crate) fn s8d3_23_dbus_row_names_engine_and_phase() {
    let fx = setup();
    let mut child = Child::good(&good_run_config(&fx));
    child.gate = Some(fx.release());
    terminal(&fx, &child);
    let core = core();
    let (_server, bff) = serve_dbus(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("StartStrataPrepareAs as alice");
    let row = dbus_row(&bff, &job, |r| r.phase.is_some());
    assert_eq!(row.engine, "strata", "the row names its engine");
    assert_eq!(
        row.phase.as_deref(),
        Some("Splitting the model"),
        "the row names its phase"
    );
    std::fs::write(fx.release(), "").expect("release the job");
    dbus_row(&bff, &job, |r| r.state != DownloadState::Running);
}

/// S8d3.24: over D-Bus, the row of a finished Strata job names the Shadow it added.
#[cfg(target_os = "linux")]
pub(crate) fn s8d3_24_dbus_row_names_the_shadow() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_dbus(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("StartStrataPrepareAs as alice");
    let row = dbus_row(&bff, &job, |r| r.state != DownloadState::Running);
    let id = row.profile.expect("the profile");
    let entry = row.shadow.expect("the row names its Shadow");
    let shadow_id = entry
        .strip_prefix(&format!("{IP}/"))
        .expect("an entry of the instance profile");
    assert!(
        shadow_id.len() == 8
            && shadow_id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && shadow_id != id,
        "the row names the Shadow by its own id, not the model's: {entry}"
    );
}

/// S8d3.25: a build whose scan reports a required file missing is refused at the start, and no
/// job is registered.
#[cfg(unix)]
pub(crate) fn s8d3_25_missing_required_files_are_refused_before_any_job() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    // Refused whatever the scan says about startability: two starts, one per `can_start` value.
    for can_start in ["true", "false"] {
        let missing = format!(
            r#"{{"schema_version":1,"ok":true,"verify":"size","problems":[],"builds":[{{"family":"qwen4","model":"UD-Q8_K_XL","title":"Qwen4-35B-A3B UD-Q8_K_XL","state":"partial","custom":false,"can_start":{can_start},"files":[{{"role":"shard1","name":"a-00001.gguf","path":"{}","bytes":4,"verified":"size"}}],"missing":[{{"name":"a-00002.gguf","role":"shard2","bytes":4}}],"optional_missing":[],"download_gb":0.0,"prepared":[]}}]}}"#,
            fx.models().join("models/qwen4/a-00001.gguf").display()
        );
        std::fs::write(fx.opt().join("hip").join("answer.json"), missing).expect("the answer");
        let refused =
            bff.acting_for("alice")
                .start_strata_prepare(PROFILE, 0, Some(IP), true, true);
        assert_eq!(
            key_of(refused),
            "strata-files-missing",
            "shard2 is missing from the build (can_start {can_start})"
        );
    }
    assert!(core
        .downloads(&Caller(BFF.into()))
        .expect("the list")
        .is_empty());
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d3.26: a prepare whose child prints nothing past the idle bound fails, its group is killed
/// and its folder removed, so a llama.cpp download starts at once.
#[cfg(unix)]
pub(crate) fn s8d3_26_an_idle_prepare_fails_and_frees_the_node() {
    let fx = setup();
    terminal(
        &fx,
        &Child {
            pre: "sleep 30".into(),
            steps: String::new(),
            gate: None,
            done: String::new(),
        },
    );
    let release = Arc::new(AtomicBool::new(false));
    let core = Arc::new(
        manager()
            .with_prepare_idle_bound(Duration::from_secs(2))
            .with_download_child(HoldChild {
                release: release.clone(),
            }),
    );
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the prepare starts");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "a silent child fails the job at the idle bound"
    );
    assert!(prepare_folders(&fx).is_empty(), "the job folder is removed");
    let download = alice.start_download("org/repo", "model.gguf", &[], "llama-one");
    assert!(download.is_ok(), "the node is free: {download:?}");
    release.store(true, Ordering::SeqCst);
}

/// S8d3.35: a model profile that cannot be written writes no Shadow: both pool files are
/// byte-identical to before.
#[cfg(unix)]
pub(crate) fn s8d3_35_a_failed_profile_write_writes_no_shadow() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    // The model profile pool is written by temp file and rename: a non-empty folder named
    // `models.ini.tmp` makes that create fail. The instance profile pool stays writable.
    let temp = fx.strata_dir().join("models.ini.tmp");
    std::fs::create_dir_all(temp.join("blocker")).expect("a folder where the temp file goes");
    let before = pools(&fx);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(
        row.state,
        JobState::Failed,
        "a profile that cannot be written fails the job"
    );
    assert_eq!(pools(&fx), before, "both pool files are as they were");
}

/// S8d8a.1: a failed prepare's row still names the llama.cpp profile it started from.
#[cfg(unix)]
pub(crate) fn s8d8a_1_a_failed_prepare_row_names_its_source() {
    let fx = setup();
    let mut child = Child::good(&good_run_config(&fx));
    child.done =
        r#"{"event":"done","exit_code":3,"run_config":"$STRATA_INSTALL_DIR/run-config.json"}"#
            .into();
    terminal(&fx, &child);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Failed, "the exit code is the verdict");
    assert_eq!(
        row.source.as_deref(),
        Some(PROFILE),
        "a failed row still names the profile the prepare started from"
    );
}

/// S8d8a.2: a done prepare's row names the llama.cpp profile the start was given.
#[cfg(unix)]
pub(crate) fn s8d8a_2_a_done_prepare_row_names_its_source() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "the job is done");
    assert_eq!(
        row.source.as_deref(),
        Some(PROFILE),
        "the done row names the source profile the start was given"
    );
}

/// S8d8a.3: over the pipe, the Downloads row of a prepare carries its source profile.
#[cfg(unix)]
pub(crate) fn s8d8a_3_pipe_row_carries_the_source() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    settle(&core, &job);
    let rows = bff
        .acting_for("alice")
        .downloads()
        .expect("Downloads as alice over the pipe");
    let row = rows
        .into_iter()
        .find(|r| r.job == job)
        .expect("the pipe lists the job");
    assert_eq!(
        row.source.as_deref(),
        Some(PROFILE),
        "the pipe row names the source profile"
    );
}

/// S8d8a.4: over D-Bus, the row of a prepare carries its source profile.
#[cfg(target_os = "linux")]
pub(crate) fn s8d8a_4_dbus_row_carries_the_source() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_dbus(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("StartStrataPrepareAs as alice");
    let row = dbus_row(&bff, &job, |r| r.state != DownloadState::Running);
    assert_eq!(
        row.source.as_deref(),
        Some(PROFILE),
        "the D-Bus row names the source profile"
    );
}

/// S8d8a.6: a prepare naming the llama.cpp profile in another case stores the profile's canonical
/// id as the row's source, the id the section is written under.
#[cfg(unix)]
pub(crate) fn s8d8a_6_a_source_in_another_case_is_stored_canonical() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(&PROFILE.to_uppercase(), 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "the job is done");
    assert_eq!(
        row.source.as_deref(),
        Some(PROFILE),
        "the row stores the canonical id of the profile, not the case it was named in"
    );
}

/// SD107.1 (brief 107.16): the Shadow a prepare adds carries the job's name as its `display-name`
/// (the model profile's name), and the row names that Shadow's name in `shadow_name`, beside its
/// `profile/id` `shadow`. Before, the Shadow's name was the drawn id and the row held no name.
#[cfg(unix)]
pub(crate) fn sd107_1_the_row_names_the_shadow_and_the_shadow_carries_the_job_name() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "the job is done");
    let entry = row.shadow.clone().expect("a done row names its Shadow");
    let instances = pai_core::ini::read_all(&fx.strata_dir().join("instance-profiles.ini"));
    let shadow = instances
        .iter()
        .find(|s| s.id == entry)
        .expect("the Shadow of the instance profile");
    assert_eq!(
        shadow.keys.get("display-name").map(String::as_str),
        Some(SERVED),
        "SD107: the Shadow is named by the job's name, not by the drawn id"
    );
    assert_eq!(
        row.shadow_name.as_deref(),
        Some(SERVED),
        "SD107: the row names the Shadow it added"
    );
}

/// SD107.2: a prepare with no instance profile adds no Shadow, so its row has no `shadow_name`.
#[cfg(unix)]
pub(crate) fn sd107_2_a_row_with_no_shadow_has_no_shadow_name() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, None, true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "the job is done");
    assert_eq!(row.shadow, None, "SD107 control: no Shadow");
    assert_eq!(row.shadow_name, None, "SD107: no Shadow, no name");
}

/// SD107.3: over the pipe, the client reads the Shadow's name of a done Strata row.
#[cfg(unix)]
pub(crate) fn sd107_3_the_pipe_client_reads_the_shadow_name() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    settle(&core, &job);
    let rows = alice.downloads().expect("the pipe client's downloads");
    let row = rows.into_iter().find(|r| r.job == job).expect("the row");
    assert_eq!(
        row.shadow_name.as_deref(),
        Some(SERVED),
        "SD107: the pipe client carries the Shadow's name"
    );
}

/// SD107.4: over D-Bus, the client reads the Shadow's name of a done Strata row.
#[cfg(target_os = "linux")]
pub(crate) fn sd107_4_the_dbus_client_reads_the_shadow_name() {
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_dbus(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("StartStrataPrepareAs as alice");
    let row = dbus_row(&bff, &job, |r| r.state != DownloadState::Running);
    assert_eq!(
        row.shadow_name.as_deref(),
        Some(SERVED),
        "SD107: the D-Bus client carries the Shadow's name"
    );
}

/// Seeds Strata's pool and instance profile with Shadows of the model `old` named `names`, each
/// a section `[<IP>/e<n>]`, then prepares `SERVED` into `IP` and answers the written Shadow's
/// `display-name` and the row's `shadow_name`.
#[cfg(unix)]
fn prepare_beside_shadows_named(
    names: &[String],
) -> (Option<String>, Option<String>, (String, String)) {
    let mut pool = format!("[{IP}]\n");
    for (n, name) in names.iter().enumerate() {
        pool.push_str(&format!(
            "[{IP}/e{n:03}]\nsame-as = old\ndisplay-name = {name}\nenabled = false\n"
        ));
    }
    prepare_over_instance_profiles(&pool)
}

/// [`prepare_beside_shadows_named`] over the instance profile pool text `pool` as it stands.
#[cfg(unix)]
fn prepare_over_instance_profiles(
    pool: &str,
) -> (Option<String>, Option<String>, (String, String)) {
    let fx = setup();
    std::fs::write(
        fx.strata_dir().join("models.ini"),
        "[old]\ndisplay-name = Old\n",
    )
    .expect("Strata's model pool");
    std::fs::write(fx.strata_dir().join("instance-profiles.ini"), pool)
        .expect("the instance profile with Shadows");
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "the job is done");
    let id = row.profile.clone().expect("the profile");
    let entry = row.shadow.clone().expect("the row names its Shadow");
    let instances = pai_core::ini::read_all(&fx.strata_dir().join("instance-profiles.ini"));
    let written = instances
        .iter()
        .find(|s| s.id == entry)
        .expect("the new Shadow")
        .keys
        .get("display-name")
        .cloned();
    let shadow_id = entry.rsplit('/').next().unwrap_or_default().to_string();
    (written, row.shadow_name, (id, shadow_id))
}

/// SD107.5: an instance profile already holding a Shadow named like the job gets the first free
/// `<name>_cp01` on the written Shadow and on the row.
#[cfg(unix)]
pub(crate) fn sd107_5_a_taken_shadow_name_gives_the_first_free_cp_suffix() {
    let (written, named, _) = prepare_beside_shadows_named(&[SERVED.to_string()]);
    let want = format!("{SERVED}_cp01");
    assert_eq!(
        written.as_deref(),
        Some(want.as_str()),
        "SD107: the written name"
    );
    assert_eq!(
        named.as_deref(),
        Some(want.as_str()),
        "SD107: the row's name"
    );
}

/// SD107.6: when the name and all of `_cp01` to `_cp99` are taken, the Shadow falls back to the
/// drawn id, and the row names it; the job does not fail.
#[cfg(unix)]
pub(crate) fn sd107_6_all_hundred_names_taken_falls_back_to_the_drawn_id() {
    let names: Vec<String> = pai_core::instance_profiles::shadow_name_candidates(SERVED).collect();
    assert_eq!(names.len(), 100, "SD107 control: the hundred candidates");
    let (written, named, (model_id, shadow_id)) = prepare_beside_shadows_named(&names);
    assert_ne!(shadow_id, model_id, "the Shadow has its own id");
    assert_eq!(
        written.as_deref(),
        Some(shadow_id.as_str()),
        "SD107: the Shadow's own drawn id is the name"
    );
    assert_eq!(
        named.as_deref(),
        Some(shadow_id.as_str()),
        "SD107: the row's name"
    );
}

/// SD107.7: a taken name that differs only in letter case (`SWIFT-QWEN4` for the job `swift-qwen4`)
/// counts as taken: the Shadow gets `<name>_cp01`, the compare ignoring case as the names are
/// looked up.
#[cfg(unix)]
pub(crate) fn sd107_7_a_name_taken_in_another_case_gives_the_cp_suffix() {
    let (written, named, _) = prepare_beside_shadows_named(&[SERVED.to_uppercase()]);
    let want = format!("{SERVED}_cp01");
    assert_eq!(
        written.as_deref(),
        Some(want.as_str()),
        "SD107: the written name"
    );
    assert_eq!(
        named.as_deref(),
        Some(want.as_str()),
        "SD107: the row's name"
    );
}

/// SD107.8: a name held as an entry id of the instance profile (not as any Shadow's display name)
/// counts as taken too (`profile_shadow_names`: the entries' ids, their originals and the names).
#[cfg(unix)]
pub(crate) fn sd107_8_a_name_held_as_an_entry_id_gives_the_cp_suffix() {
    let pool = format!("[{IP}]\n[{IP}/{SERVED}]\nsame-as = old\nenabled = false\n");
    let (written, named, _) = prepare_over_instance_profiles(&pool);
    let want = format!("{SERVED}_cp01");
    assert_eq!(
        written.as_deref(),
        Some(want.as_str()),
        "SD107: the written name"
    );
    assert_eq!(
        named.as_deref(),
        Some(want.as_str()),
        "SD107: the row's name"
    );
}

// ── NB6: the prepare adds a Strata form to the same model profile ───────

/// A migrated tree over the fixture: the forms hold no name and no neutral key, the record holds
/// them. `swift` is a llama.cpp-only profile with sampling in the record.
#[cfg(unix)]
fn nb6_migrate(fx: &Fixture, swift_record: &str) -> String {
    let llama = crate::paths::engine_config_dir().join("models.ini");
    let swift = fx.models().join("swift").join("swift.gguf");
    std::fs::write(&llama, format!("[swift]\nmodel = {}\n", swift.display())).expect("pool");
    std::fs::write(fx.strata_dir().join("models.ini"), format!("[{TAKEN}]\n")).expect("pool");
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let record = format!(
        "[swift]\ndisplay-name = Swift\n{swift_record}\n[{TAKEN}]\ndisplay-name = {TAKEN}\n"
    );
    std::fs::write(crate::paths::model_profiles_ini(), &record).expect("the record");
    record
}

/// NB6 (a): on a migrated tree a prepare from a llama.cpp-only profile adds the Strata form
/// `[swift]` to the SAME profile: the record is unchanged, no profile is added, the Shadow is of
/// `swift`, and the profile reads back on both engines.
#[cfg(unix)]
pub(crate) fn nb6_a_a_prepare_adds_the_strata_form_to_the_same_profile() {
    use crate::manager::service::AsRequester;
    let fx = setup();
    let record = nb6_migrate(&fx, "temperature = 0.6\n");
    let llama_before = std::fs::read(crate::paths::engine_config_dir().join("models.ini")).ok();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    let row = settle(&core, &job);
    assert_eq!(row.state, JobState::Done, "{row:?}");
    assert_eq!(row.profile.as_deref(), Some(PROFILE), "the same profile");

    assert_eq!(
        std::fs::read_to_string(crate::paths::model_profiles_ini()).expect("record"),
        record,
        "the record is shared, unchanged"
    );
    assert_eq!(
        std::fs::read(crate::paths::engine_config_dir().join("models.ini")).ok(),
        llama_before,
        "llama.cpp's form is untouched"
    );
    let strata = pai_core::ini::read_all(&fx.strata_dir().join("models.ini"));
    let ids: Vec<&str> = strata.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, [TAKEN, PROFILE], "no new profile: {ids:?}");
    let form = strata.iter().find(|s| s.id == PROFILE).expect("the form");
    assert!(form.keys.contains_key("pack"), "the form carries the pack");
    for neutral in ["display-name", "temperature"] {
        assert!(
            !form.keys.contains_key(neutral),
            "the form holds no {neutral}"
        );
    }
    let shadow = pai_core::ini::read_all(&fx.strata_dir().join("instance-profiles.ini"))
        .into_iter()
        .find(|s| s.id.starts_with(&format!("{IP}/")))
        .expect("the Shadow");
    assert_eq!(
        shadow.keys.get("same-as").map(String::as_str),
        Some(PROFILE)
    );

    let rows = core
        .profile_names(&Caller(BFF.into()).as_requester())
        .expect("the rows");
    let swift: Vec<_> = rows
        .iter()
        .filter(|r| r.kind == "model" && r.id == PROFILE)
        .collect();
    assert_eq!(swift.len(), 1, "one profile, not two: {rows:?}");
    assert_eq!(swift[0].name, "Swift");
}

/// NB6 (b): a profile that already has a Strata form is refused `strata-form-exists`, before
/// any job.
#[cfg(unix)]
pub(crate) fn nb6_b_a_profile_with_a_strata_form_is_refused() {
    let fx = setup();
    nb6_migrate(&fx, "");
    let strata = fx.strata_dir().join("models.ini");
    std::fs::write(&strata, format!("[{TAKEN}]\n\n[{PROFILE}]\npack = /p\n")).expect("pool");
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let refused = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true);
    assert_eq!(key_of(refused), "strata-form-exists");
    assert!(core
        .downloads(&Caller(BFF.into()))
        .expect("the list")
        .is_empty());
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// NB6 (c): a neutral value Strata refuses (`top-k = 0` in the record) is refused with Strata's
/// key before the job starts; the same request with a value it accepts starts.
#[cfg(unix)]
pub(crate) fn nb6_c_a_neutral_value_strata_refuses_is_refused_before_the_job() {
    let fx = setup();
    let Err(rule) = pai_core::strata_cfg::check_model_value("top-k", "0") else {
        panic!("control: Strata refuses top-k = 0")
    };
    nb6_migrate(&fx, "top-k = 0\n");
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        key_of(alice.start_strata_prepare(PROFILE, 0, Some(IP), true, true)),
        rule.key
    );
    assert!(core
        .downloads(&Caller(BFF.into()))
        .expect("the list")
        .is_empty());
    assert!(runs(&fx).is_empty(), "no child is started");
    nb6_migrate(&fx, "top-k = 20\n");
    alice
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("control: a value Strata accepts starts");
}

/// What the NB6 finish tests share: a migrated tree, a gated child, the job paused at its
/// progress; `change` runs while it is held, then the job is released and settled.
#[cfg(unix)]
fn nb6_changed_during_the_job(
    swift_record: &str,
    change: impl FnOnce(&Fixture),
) -> (Fixture, DownloadRow) {
    let fx = setup();
    nb6_migrate(&fx, swift_record);
    let mut child = Child::good(&good_run_config(&fx));
    child.gate = Some(fx.release());
    terminal(&fx, &child);
    let core = core();
    let (_server, bff) = serve_pipe(&core, BFF);
    let job = bff
        .acting_for("alice")
        .start_strata_prepare(PROFILE, 0, Some(IP), true, true)
        .expect("the start is accepted");
    wait_for(&core, &job, "the progress", |row| row.done == 5);
    change(&fx);
    let strata_before = std::fs::read(fx.strata_dir().join("models.ini")).ok();
    let shadows_before = std::fs::read(fx.strata_dir().join("instance-profiles.ini")).ok();
    std::fs::write(fx.release(), "").expect("release the job");
    let row = settle(&core, &job);
    assert_eq!(
        std::fs::read(fx.strata_dir().join("models.ini")).ok(),
        strata_before,
        "no Strata form is written"
    );
    assert_eq!(
        std::fs::read(fx.strata_dir().join("instance-profiles.ini")).ok(),
        shadows_before,
        "no Shadow is written"
    );
    (fx, row)
}

/// NB6 (f): the source profile is deleted while the job runs: the finish fails
/// `no-model-profile-named` and writes no form and no Shadow.
#[cfg(unix)]
pub(crate) fn nb6_f_the_source_deleted_during_the_job_writes_nothing() {
    let (_fx, row) = nb6_changed_during_the_job("temperature = 0.6\n", |_| {
        std::fs::write(
            crate::paths::engine_config_dir().join("models.ini"),
            "[other]\nmodel = /m/o.gguf\n",
        )
        .expect("the profile's llama.cpp form removed");
        std::fs::write(
            crate::paths::model_profiles_ini(),
            format!("[{TAKEN}]\ndisplay-name = {TAKEN}\n"),
        )
        .expect("the record without the profile");
    });
    assert_eq!(row.state, JobState::Failed, "{row:?}");
    let text = format!("{row:?}");
    assert!(text.contains("no-model-profile-named"), "{text}");
}

/// NB6 (g): a record value Strata refuses (`top-k = 0`) is written while the job runs: the
/// finish fails with Strata's key and writes nothing.
#[cfg(unix)]
pub(crate) fn nb6_g_a_value_strata_refuses_during_the_job_writes_nothing() {
    let Err(rule) = pai_core::strata_cfg::check_model_value("top-k", "0") else {
        panic!("control: Strata refuses top-k = 0")
    };
    let (_fx, row) = nb6_changed_during_the_job("top-k = 20\n", |_| {
        let record = crate::paths::model_profiles_ini();
        let text = std::fs::read_to_string(&record).expect("record");
        std::fs::write(&record, text.replace("top-k = 20", "top-k = 0")).expect("changed");
    });
    assert_eq!(row.state, JobState::Failed, "{row:?}");
    let text = format!("{row:?}");
    assert!(text.contains(rule.key), "{text}");
}

/// NB6 (d), over the stream: the frame of `StartStrataPrepareAs` carries no `name`.
#[cfg(unix)]
pub(crate) fn nb6_d_the_pipe_prepare_takes_no_name() {
    use std::os::unix::net::UnixStream;
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
    let (s0, mut s1) = UnixStream::pair().expect("socket pair");
    s1.set_read_timeout(Some(BOUND)).expect("read timeout");
    let served = core.clone();
    let _server = std::thread::spawn(move || {
        crate::manager::pipe::serve_stream(&served, Caller(BFF.into()), s0)
    });
    let request = serde_json::json!({
        "method": "StartStrataPrepareAs", "principal": "alice", "profile": PROFILE,
        "build": 0, "instance_profile": IP, "mtp": true, "vision": true,
    });
    pai_core::client::pipe::write_frame(&mut s1, request.to_string().as_bytes())
        .expect("the request is written");
    let body = pai_core::client::pipe::read_frame(&mut s1)
        .expect("a reply frame")
        .expect("a frame, not the end of the stream");
    let reply: serde_json::Value = serde_json::from_slice(&body).expect("a JSON reply");
    assert!(
        reply.get("ok").is_some_and(serde_json::Value::is_string),
        "a job id: {reply}"
    );
}

/// NB6 (d), over the bus: `StartStrataPrepareAs` is `(principal, profile, build, instance_profile,
/// mtp, vision)`, with no name.
#[cfg(target_os = "linux")]
pub(crate) fn nb6_d_the_bus_prepare_takes_no_name() {
    use std::os::unix::net::UnixStream;
    use zbus::blocking::connection::Builder;
    let fx = setup();
    terminal(&fx, &Child::good(&good_run_config(&fx)));
    let core = core();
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
    client.inner().set_unique_name(BFF).expect("unique name");
    let _server = server.join().expect("server thread");
    let reply = client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(crate::manager::dbus::INTERFACE),
            "StartStrataPrepareAs",
            &("alice", PROFILE, 0u32, IP, true, true),
        )
        .expect("the call with no name");
    let job: String = reply.body().deserialize().expect("a job id");
    assert!(!job.is_empty());
}
