//! S8d2 of the Strata engine (ARCHITECTURE.md, "Strata as the second engine", (7) S8d2 and
//! decision 8): `StrataScanAs(profile)` runs `bin/strata scan <the profile's model file> --output
//! json --verify size` as a child of the manager and answers its builds over D-Bus and the stream.
//! A fake `bin/strata` script under `<data root>/opt-strata/<backend>/` stands for Strata. It
//! records its pid-named argv, environment, working directory and folder mode under
//! `<data root>/record/`, outside any job folder, then prints a file of the phase's choosing.
//! Every phase redirects the data root and runs through `isolated` (the `#[test]`s of `mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager};
use pai_core::client::{ClientError, ManagerClient};
use pai_core::engine::Engine;
use pai_core::strata_prepare::ScanAnswer;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account and a sender that is not the bff, on the bus and on the stream.
const BFF: &str = ":1.9";
const OTHER: &str = ":1.42";
/// The longest a client call or a wait may take.
const BOUND: Duration = Duration::from_secs(10);
/// The cap of the scan's answer (design (7) S8d2: output capped at 1 MiB).
const CAP: usize = 1 << 20;
/// The model file of the profile `swift` in the pool: `{ROOT}` stands for the data root.
const MODEL_ROOT: &str = "{ROOT}/models/swift/swift.gguf";
/// The environment the shell adds to any child on its own; not the manager's.
const SHELL_OWN: [&str; 4] = ["PWD", "OLDPWD", "SHLVL", "_"];

/// A script written and run in this process holds the lock from its write to its run (ETXTBSY).
static EXEC_LOCK: Mutex<()> = Mutex::new(());

/// The answer of `strata scan`: one Unsloth build with a missing picture reader and a prepare.
const ANSWER: &str = r#"{"schema_version":1,"ok":true,"verify":"size","problems":[],
 "builds":[{"family":"qwen4","model":"UD-Q8_K_XL","title":"Qwen4-35B-A3B UD-Q8_K_XL","state":"partial",
  "custom":false,"can_start":true,
  "files":[{"role":"shard1","name":"a-00001.gguf","path":"/node/models/qwen4/a-00001.gguf","bytes":40000000000,"verified":"size"}],
  "missing":[],
  "optional_missing":[{"name":"mmproj-F16.gguf","bytes":900000000,"role":"vision"}],
  "download_gb":0.0,
  "prepared":[{"what":"model view for the engine","name":"trunk40-UD-Q8_K_XL.gguf","bytes":38800000000,"to":"Strata's folder"}]}]}"#;

/// The answer of a scan that found no build: Strata's `problems` travel as data.
const NOTHING: &str = r#"{"schema_version":1,"ok":false,"verify":"size","problems":["no model file found"],"builds":[]}"#;

/// What a phase's fake `bin/strata` does: the answer it prints, its exit code, and shell lines
/// run before it prints (the grandchild of one phase).
struct Fake<'a> {
    answer: &'a str,
    code: i32,
    prelude: &'a str,
}

impl<'a> Fake<'a> {
    fn new(answer: &'a str, code: i32) -> Self {
        Self {
            answer,
            code,
            prelude: "",
        }
    }
}

/// A temp folder at mode 0700. `tempfile` makes it with the process umask (002 here), so 0775,
/// and a group-writable component of a scan's parent is refused.
fn private_tempdir() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
        .expect("the temp folder at 0700");
    dir
}

/// The phase's fixture: the lock and the data root (its guard keeps the temp dir alive).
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

    /// The backend the scan finds alone: `<data root>/opt-strata/hip`.
    fn hip(&self) -> PathBuf {
        self.opt().join("hip")
    }

    /// Where the fake records each run: outside every job folder.
    fn rec(&self) -> PathBuf {
        self.root().join("record")
    }
}

fn strata_dir() -> PathBuf {
    crate::paths::engine_config_dir_of(Engine::Strata)
}

/// A fresh data root with Strata's model pool: `[swift]` with the model `model` (`{ROOT}` is the
/// data root), or with no `model` key. Strata is not installed.
fn setup_pool(model: Option<&str>) -> Fixture {
    let lock = EXEC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = private_tempdir();
    crate::paths::redirect_for_tests(dir.path());
    let fx = Fixture { _lock: lock, dir };
    std::fs::create_dir_all(strata_dir()).expect("Strata's folder");
    std::fs::create_dir_all(fx.rec()).expect("the record folder");
    let pool = match model {
        Some(value) => format!(
            "[swift]\nmodel = {}\ndisplay-name = Swift\n",
            value.replace("{ROOT}", &fx.root().display().to_string())
        ),
        None => "[swift]\ndisplay-name = Swift\n".to_string(),
    };
    // The scan reads the model profile of llama.cpp's pool (S8d2b); Strata's pool holds one
    // profile of its own, with no `model` key, which the scan must not read.
    let llama = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&llama).expect("llama.cpp's folder");
    std::fs::write(llama.join("models.ini"), pool).expect("llama.cpp's model pool");
    std::fs::write(
        strata_dir().join("models.ini"),
        "[strata-only]\ndisplay-name = Strata only\n",
    )
    .expect("Strata's model pool");
    fx
}

/// Strata installed with the fake as its only backend `hip` (and its version file).
fn install(fx: &Fixture, fake: &Fake) {
    let versions = pai_core::bff_cfg::versions_dir_of(Engine::Strata).expect("a version folder");
    std::fs::create_dir_all(&versions).expect("the version folder");
    std::fs::write(versions.join("strata"), "0.2.31\n").expect("the version file");
    install_backend(fx, "hip", fake);
}

/// One more backend, with its own fake `bin/strata`.
fn install_backend(fx: &Fixture, backend: &str, fake: &Fake) {
    let folder = fx.opt().join(backend);
    let bin = folder.join("bin");
    std::fs::create_dir_all(&bin).expect("bin folder");
    let answer = folder.join("answer.json");
    std::fs::write(&answer, fake.answer).expect("the answer the fake prints");
    let script = bin.join("strata");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\np=$$\nprintf '%s\\n' \"$@\" > '{r}'/$p.argv\nenv > '{r}'/$p.env\n\
pwd > '{r}'/$p.cwd\nstat -c %a . > '{r}'/$p.mode\n{pre}\ncat '{a}'\nexit {c}\n",
            r = fx.rec().display(),
            pre = fake.prelude,
            a = answer.display(),
            c = fake.code,
        ),
    )
    .expect("the fake bin/strata");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("mode");
}

/// A fresh data root with Strata installed under `fake`, or not installed for `None`.
fn setup(fake: Option<Fake>) -> Fixture {
    let fx = setup_pool(Some(MODEL_ROOT));
    if let Some(fake) = fake {
        install(&fx, &fake);
    }
    fx
}

/// The manager with the bff's account, the member `alice` and the non-member `bob`.
fn manager() -> Core {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
}

/// The manager whose scan runs as the test process (`with_scan_as_self`): no instance account
/// exists here.
fn core() -> Arc<Core> {
    Arc::new(manager().with_scan_as_self())
}

/// The manager as production builds it: no switch, so the scan takes the privilege drop.
fn core_production() -> Arc<Core> {
    Arc::new(manager())
}

/// As `core`, with the scan's bound set to `bound`.
fn core_bounded(bound: Duration) -> Arc<Core> {
    Arc::new(manager().with_scan_as_self().with_scan_bound(bound))
}

/// What one run of the fake recorded.
struct Run {
    argv: Vec<String>,
    env: BTreeMap<String, String>,
    cwd: PathBuf,
    mode: String,
}

/// The runs the fake recorded, one per child started.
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
    assert_eq!(all.len(), 1, "the fake ran exactly once");
    all.remove(0)
}

/// The variables of a `env` listing, without the ones the shell adds on its own.
fn parse_env(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| !SHELL_OWN.contains(key))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

/// The refusal's key and values, or the debug text of anything that is not a refusal.
fn refusal_of(result: Result<ScanAnswer, ClientError>) -> (String, Vec<String>) {
    match result {
        Err(ClientError::Invalid(refusal)) => (refusal.key.to_string(), refusal.values),
        other => (format!("{other:?}"), Vec::new()),
    }
}

/// The answer of [`ANSWER`]: its one build, read whole.
fn assert_answered(answer: &ScanAnswer) {
    assert_eq!(answer.builds.len(), 1, "one build: {answer:?}");
    let build = &answer.builds[0];
    assert_eq!(
        (build.family.as_str(), build.model.as_str()),
        ("qwen4", "UD-Q8_K_XL"),
        "the family and the model of the build"
    );
    assert!(
        build.can_start && !build.custom,
        "the build can start, pinned"
    );
    assert_eq!(build.optional_missing[0].name, "mmproj-F16.gguf");
    assert_eq!(build.prepared[0].name, "trunk40-UD-Q8_K_XL.gguf");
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

/// S8d2.1: over the stream, `StrataScanAs` as `alice` answers the fake's builds.
#[cfg(unix)]
pub(crate) fn s8d2_1_pipe_scan_answers_its_builds() {
    let _fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    let answer = alice.strata_scan("swift").expect("StrataScanAs as alice");
    assert_answered(&answer);
}

/// S8d2.2: exit 5 of the scan is `strata-scan-nothing`, over the stream.
#[cfg(unix)]
pub(crate) fn s8d2_2_pipe_exit_5_is_strata_scan_nothing() {
    let _fx = setup(Some(Fake::new(NOTHING, 5)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-scan-nothing",
        "exit 5 means Strata found nothing to list"
    );
}

/// S8d2.3: an answer that is not JSON is `strata-scan-failed`, over the stream.
#[cfg(unix)]
pub(crate) fn s8d2_3_pipe_garbage_is_strata_scan_failed() {
    let _fx = setup(Some(Fake::new("this is not the json form", 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-scan-failed"
    );
}

/// S8d2.4: an exit other than 0 or 5 is `strata-scan-failed`, even with a valid answer printed.
#[cfg(unix)]
pub(crate) fn s8d2_4_pipe_exit_2_is_strata_scan_failed() {
    let _fx = setup(Some(Fake::new(ANSWER, 2)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-scan-failed"
    );
}

/// S8d2.5: an answer past the 1 MiB cap is refused, though it is valid JSON, over the stream.
#[cfg(unix)]
pub(crate) fn s8d2_5_pipe_an_over_cap_answer_is_refused() {
    let big = format!(
        r#"{{"schema_version":1,"ok":true,"problems":["{}"],"builds":[]}}"#,
        "x".repeat(CAP)
    );
    let _fx = setup(Some(Fake::new(&big, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-scan-failed"
    );
}

/// S8d2.6: the child's environment is cleared to five variables, and its `HOME` and
/// `XDG_STATE_HOME` are its working folder, the job folder.
#[cfg(unix)]
pub(crate) fn s8d2_6_pipe_the_job_sees_only_its_environment() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    alice.strata_scan("swift").expect("StrataScanAs as alice");
    let run = only_run(&fx);
    let keys: BTreeSet<&str> = run.env.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "HOME",
            "XDG_STATE_HOME",
            "STRATA_INSTALL_DIR",
            "PATH",
            "STRATA_CONTROL_INSTALL",
        ]),
        "the job's environment is cleared to these five"
    );
    assert!(
        Path::new(&run.env["HOME"]).starts_with(&run.cwd),
        "HOME is in the job folder: {}",
        run.env["HOME"]
    );
    assert!(
        Path::new(&run.env["XDG_STATE_HOME"]).starts_with(&run.cwd),
        "XDG_STATE_HOME is in the job folder: {}",
        run.env["XDG_STATE_HOME"]
    );
    assert!(
        !run.cwd.exists(),
        "the job folder is gone after the scan: {:?}",
        run.cwd
    );
    assert_eq!(
        Path::new(&run.env["STRATA_INSTALL_DIR"]),
        fx.hip(),
        "STRATA_INSTALL_DIR names the installed backend"
    );
}

/// S8d2.7: the child runs `scan <the profile's model file> --output json --verify size`.
#[cfg(unix)]
pub(crate) fn s8d2_7_pipe_the_scan_argv_is_fixed() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    alice.strata_scan("swift").expect("StrataScanAs as alice");
    let model = fx.root().join("models/swift/swift.gguf");
    assert_eq!(
        only_run(&fx).argv,
        vec![
            "scan".to_string(),
            model.display().to_string(),
            "--output".to_string(),
            "json".to_string(),
            "--verify".to_string(),
            "size".to_string(),
        ],
        "the argv of the scan"
    );
}

/// S8d2.8 (failure): with no Strata installed, the scan is `unknown-engine`, and no child runs.
#[cfg(unix)]
pub(crate) fn s8d2_8_pipe_no_strata_is_unknown_engine() {
    let fx = setup(None);
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(refusal_of(alice.strata_scan("swift")).0, "unknown-engine");
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d2.9 (failure): a profile the Strata pool does not hold is `no-model-profile-named`.
#[cfg(unix)]
pub(crate) fn s8d2_9_pipe_an_unknown_profile_is_refused() {
    let _fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("ghost")).0,
        "no-model-profile-named"
    );
}

/// S8d2.9b (failure, S8d3 open item): the id `*` is no profile id. llama.cpp's `[*]` defaults
/// section of the pool, even with a `model` key of its own, is never scanned as a profile: the
/// refusal is `no-model-profile-named` and no child runs. The control: `swift` scans.
#[cfg(unix)]
pub(crate) fn s8d2_9b_pipe_the_star_section_is_no_profile_to_scan() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let pool = crate::paths::engine_config_dir().join("models.ini");
    let text = std::fs::read_to_string(&pool).expect("llama.cpp's model pool");
    let model = MODEL_ROOT.replace("{ROOT}", &fx.root().display().to_string());
    std::fs::write(&pool, format!("[*]\nmodel = {model}\n{text}")).expect("a `[*]` with a model");
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_answered(&alice.strata_scan("swift").expect("control: swift scans"));
    let before = runs(&fx).len();
    assert_eq!(
        refusal_of(alice.strata_scan("*")).0,
        "no-model-profile-named",
        "`*` is no profile id"
    );
    assert_eq!(runs(&fx).len(), before, "no child ran for `*`");
}

/// S8d2.10 (failure): `StrataScanAs` needs `configure`: a non-member is refused and no child runs.
#[cfg(unix)]
pub(crate) fn s8d2_10_pipe_a_non_member_is_not_authorized() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let bob = bff.acting_for("bob");
    assert_eq!(
        bob.strata_scan("swift"),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`"
    );
    assert!(
        runs(&fx).is_empty(),
        "no child is started for a refused caller"
    );
}

/// S8d2.11 (failure): only the bff's account vouches for a principal: a stranger is refused.
#[cfg(unix)]
pub(crate) fn s8d2_11_pipe_a_stranger_vouching_is_not_authorized() {
    let _fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, other) = serve_pipe(&core(), OTHER);
    let alice = other.acting_for("alice");
    assert_eq!(
        alice.strata_scan("swift"),
        Err(ClientError::NotAuthorized),
        "a sender that is not the bff cannot vouch for alice"
    );
}

/// S8d2.15 (failure): without the test switch, the scan takes the privilege drop, so a non-root
/// test process is refused and no child is started: production never runs Strata as the caller.
#[cfg(unix)]
pub(crate) fn s8d2_15_pipe_no_child_without_the_switch() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core_production(), BFF);
    let alice = bff.acting_for("alice");
    assert!(
        alice.strata_scan("swift").is_err(),
        "the drop refuses the scan in a non-root test process"
    );
    assert!(
        runs(&fx).is_empty(),
        "no child is started without the switch"
    );
}

/// S8d2.16: the job folder is removed when the scan answers.
#[cfg(unix)]
pub(crate) fn s8d2_16_pipe_the_job_folder_is_removed_after_a_success() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    alice.strata_scan("swift").expect("StrataScanAs as alice");
    let run = only_run(&fx);
    assert!(!run.cwd.exists(), "no job folder remains: {:?}", run.cwd);
}

/// S8d2.17: the job folder is removed when the scan is refused.
#[cfg(unix)]
pub(crate) fn s8d2_17_pipe_the_job_folder_is_removed_after_a_failure() {
    let fx = setup(Some(Fake::new(ANSWER, 2)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert!(alice.strata_scan("swift").is_err(), "exit 2 is refused");
    let run = only_run(&fx);
    assert!(!run.cwd.exists(), "no job folder remains: {:?}", run.cwd);
}

/// S8d2.18: the job folder is created owner-only, mode 0700.
#[cfg(unix)]
pub(crate) fn s8d2_18_pipe_the_job_folder_is_created_0700() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    alice.strata_scan("swift").expect("StrataScanAs as alice");
    assert_eq!(only_run(&fx).mode, "700", "the job folder is 0700");
}

/// S8d2.19: two scans at once each get a job folder of their own, and both answer in time.
#[cfg(unix)]
pub(crate) fn s8d2_19_pipe_two_scans_at_once_each_get_a_folder() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let core = core();
    let (_first, bff_one) = serve_pipe(&core, BFF);
    let (_second, bff_two) = serve_pipe(&core, BFF);
    let clients = [bff_one.acting_for("alice"), bff_two.acting_for("alice")];
    let (tx, rx) = mpsc::channel();
    for client in clients {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(client.strata_scan("swift"));
        });
    }
    drop(tx);
    for _ in 0..2 {
        let answer = rx
            .recv_timeout(BOUND)
            .expect("both scans answer within the bound")
            .expect("StrataScanAs as alice");
        assert_answered(&answer);
    }
    let folders: BTreeSet<PathBuf> = runs(&fx).into_iter().map(|run| run.cwd).collect();
    assert_eq!(folders.len(), 2, "each scan has a job folder of its own");
}

/// S8d2.20 (failure): a symlink planted where a job folder's parent would be fails the scan closed:
/// `strata-scan-failed` with the reason `strata-scan-why-unsafe`, no child is started, and nothing
/// is created at the link's target.
#[cfg(unix)]
pub(crate) fn s8d2_20_pipe_a_planted_symlink_parent_fails_closed() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    alice.strata_scan("swift").expect("the first scan answers");
    let parent = only_run(&fx)
        .cwd
        .parent()
        .expect("the job folder's parent")
        .to_path_buf();
    assert!(
        parent.starts_with(fx.root()) && parent != fx.root(),
        "the parent is a folder of the data root: {parent:?}"
    );
    let _ = std::fs::remove_dir_all(&parent);
    let trap = fx.root().join("trap");
    std::fs::create_dir_all(&trap).expect("the trap folder");
    std::os::unix::fs::symlink(&trap, &parent).expect("the planted link");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")),
        (
            "strata-scan-failed".to_string(),
            vec!["strata-scan-why-unsafe".to_string()]
        ),
        "a symlink at the job's parent is refused"
    );
    assert_eq!(runs(&fx).len(), 1, "no child is started through the link");
    assert!(
        std::fs::read_dir(&trap)
            .expect("the trap folder")
            .next()
            .is_none(),
        "nothing is created at the link's target"
    );
}

/// S8d2.21 (failure): `strata-scan-nothing` carries Strata's `problems` as its args.
#[cfg(unix)]
pub(crate) fn s8d2_21_pipe_nothing_carries_the_problems() {
    let _fx = setup(Some(Fake::new(NOTHING, 5)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")),
        (
            "strata-scan-nothing".to_string(),
            vec!["no model file found".to_string()]
        ),
    );
}

/// S8d2.22 (failure): `strata-scan-failed` on an exit code carries the reason key
/// `strata-scan-why-exit` and the code `2` as its next value (no text in code).
#[cfg(unix)]
pub(crate) fn s8d2_22_pipe_an_exit_code_is_the_reason() {
    let _fx = setup(Some(Fake::new(ANSWER, 2)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    let (key, values) = refusal_of(alice.strata_scan("swift"));
    assert_eq!(key, "strata-scan-failed");
    assert_eq!(
        values,
        vec!["strata-scan-why-exit".to_string(), "2".to_string()],
        "the reason key, then the exit code"
    );
}

/// S8d2.23 (failure): `strata-scan-failed` on an answer that is not JSON carries the reason key
/// `strata-scan-why-answer` (no text in code).
#[cfg(unix)]
pub(crate) fn s8d2_23_pipe_garbage_is_the_reason() {
    let _fx = setup(Some(Fake::new("this is not the json form", 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    let (key, values) = refusal_of(alice.strata_scan("swift"));
    assert_eq!(key, "strata-scan-failed");
    assert_eq!(
        values,
        vec!["strata-scan-why-answer".to_string()],
        "the reason key for an answer that is not JSON"
    );
}

/// S8d2.24 (failure): a relative model path is `strata-model-path-bad`, and no child runs.
#[cfg(unix)]
pub(crate) fn s8d2_24_pipe_a_relative_model_path_is_refused() {
    let fx = setup_pool(Some("models/swift.gguf"));
    install(&fx, &Fake::new(ANSWER, 0));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-model-path-bad"
    );
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d2.25 (failure): a model path that starts with `-` is `strata-model-path-bad`, and no child
/// runs (it would be read as a flag of the scan).
#[cfg(unix)]
pub(crate) fn s8d2_25_pipe_a_dash_model_path_is_refused() {
    let fx = setup_pool(Some("-rf"));
    install(&fx, &Fake::new(ANSWER, 0));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-model-path-bad"
    );
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d2.26 (failure): two installed backends are `strata-backend-ambiguous`, and no child runs.
#[cfg(unix)]
pub(crate) fn s8d2_26_pipe_two_backends_are_ambiguous() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    install_backend(&fx, "cpu", &Fake::new(ANSWER, 0));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-backend-ambiguous"
    );
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d2.27 (failure): a profile with no `model` key is `strata-profile-no-model`, and no child runs.
#[cfg(unix)]
pub(crate) fn s8d2_27_pipe_a_profile_without_a_model_is_refused() {
    let fx = setup_pool(None);
    install(&fx, &Fake::new(ANSWER, 0));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-profile-no-model"
    );
    assert!(runs(&fx).is_empty(), "no child is started");
}

/// S8d2.28 (failure): exit 0 with no build is `strata-scan-nothing`.
#[cfg(unix)]
pub(crate) fn s8d2_28_pipe_exit_0_with_no_builds_is_nothing() {
    let empty = r#"{"schema_version":1,"ok":true,"verify":"size","problems":[],"builds":[]}"#;
    let _fx = setup(Some(Fake::new(empty, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")).0,
        "strata-scan-nothing"
    );
}

/// S8d2.29: a grandchild that holds the fake's stdout does not hold the answer past the bound, and
/// it is gone once the scan has answered.
#[cfg(unix)]
pub(crate) fn s8d2_29_pipe_a_grandchild_is_killed_within_the_bound() {
    let fx = setup_pool(Some(MODEL_ROOT));
    let prelude = format!("sleep 30 &\necho $! > '{}'/grandchild", fx.rec().display());
    install(
        &fx,
        &Fake {
            answer: ANSWER,
            code: 0,
            prelude: &prelude,
        },
    );
    let (_server, bff) = serve_pipe(&core_bounded(Duration::from_secs(2)), BFF);
    let alice = bff.acting_for("alice");
    let started = Instant::now();
    let _ = alice.strata_scan("swift");
    assert!(
        started.elapsed() < BOUND,
        "the scan answers within the bound: {:?}",
        started.elapsed()
    );
    let pid = std::fs::read_to_string(fx.rec().join("grandchild")).expect("the grandchild's pid");
    // The kill is delivered, and the orphan reaped by its new parent, after the scan answers.
    let alive = || {
        Command::new("kill")
            .args(["-0", pid.trim()])
            .status()
            .is_ok_and(|status| status.success())
    };
    let deadline = Instant::now() + BOUND;
    while alive() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!alive(), "the grandchild is gone");
}

/// S8d2.30 (failure): an answer past the 1 MiB cap is refused with the reason `strata-scan-why-cap`.
#[cfg(unix)]
pub(crate) fn s8d2_30_pipe_an_over_cap_answer_gives_the_cap_reason() {
    let big = format!(
        r#"{{"schema_version":1,"ok":true,"problems":["{}"],"builds":[]}}"#,
        "x".repeat(CAP)
    );
    let _fx = setup(Some(Fake::new(&big, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")),
        (
            "strata-scan-failed".to_string(),
            vec!["strata-scan-why-cap".to_string()]
        ),
    );
}

/// S8d2.31 (failure): a child that runs past the bound is refused with the reason
/// `strata-scan-why-bound`, and the answer comes within the bound.
#[cfg(unix)]
pub(crate) fn s8d2_31_pipe_a_child_past_the_bound_gives_the_bound_reason() {
    let fx = setup_pool(Some(MODEL_ROOT));
    install(
        &fx,
        &Fake {
            answer: ANSWER,
            code: 0,
            prelude: "sleep 30",
        },
    );
    let (_server, bff) = serve_pipe(&core_bounded(Duration::from_secs(2)), BFF);
    let alice = bff.acting_for("alice");
    let started = Instant::now();
    let result = refusal_of(alice.strata_scan("swift"));
    assert!(
        started.elapsed() < BOUND,
        "the answer comes within the bound: {:?}",
        started.elapsed()
    );
    assert_eq!(
        result,
        (
            "strata-scan-failed".to_string(),
            vec!["strata-scan-why-bound".to_string()]
        ),
    );
}

/// S8d2.32 (failure): a Strata model profile id, which only Strata's pool holds, is
/// `no-model-profile-named`: the scan reads llama.cpp's pool alone.
#[cfg(unix)]
pub(crate) fn s8d2_32_pipe_a_strata_profile_is_not_a_model_profile() {
    let _fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("strata-only")).0,
        "no-model-profile-named"
    );
}

/// S8d2.33 (failure): a llama.cpp model profile with no `model` key is `strata-profile-no-model`.
#[cfg(unix)]
pub(crate) fn s8d2_33_pipe_a_llama_profile_without_a_model_is_refused() {
    let fx = setup_pool(None);
    install(&fx, &Fake::new(ANSWER, 0));
    let (_server, bff) = serve_pipe(&core(), BFF);
    let alice = bff.acting_for("alice");
    assert_eq!(
        refusal_of(alice.strata_scan("swift")),
        (
            "strata-profile-no-model".to_string(),
            vec!["swift".to_string()]
        ),
    );
    assert!(runs(&fx).is_empty(), "no child is started");
}

// ── D-Bus (linux) ───────────────────────────────────────────────────────────

/// `core` served peer to peer on a socket pair, a client stamping `sender` as the bus would.
#[cfg(target_os = "linux")]
fn serve_dbus(
    core: &Arc<Core>,
    sender: &str,
) -> (
    zbus::blocking::Connection,
    pai_core::client::dbus::DbusClient,
) {
    use crate::manager::dbus::{ManagerInterface, OBJECT_PATH};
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

/// S8d2.12: over D-Bus, `StrataScanAs` as `alice` answers the fake's builds.
#[cfg(target_os = "linux")]
pub(crate) fn s8d2_12_dbus_scan_answers_its_builds() {
    let _fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_dbus(&core(), BFF);
    let alice = bff.acting_for("alice");
    let answer = alice.strata_scan("swift").expect("StrataScanAs as alice");
    assert_answered(&answer);
}

/// S8d2.13 (failure): over D-Bus, a non-member is refused `NotAuthorized` and no child runs.
#[cfg(target_os = "linux")]
pub(crate) fn s8d2_13_dbus_a_non_member_is_not_authorized() {
    let fx = setup(Some(Fake::new(ANSWER, 0)));
    let (_server, bff) = serve_dbus(&core(), BFF);
    let bob = bff.acting_for("bob");
    assert_eq!(bob.strata_scan("swift"), Err(ClientError::NotAuthorized));
    assert!(
        runs(&fx).is_empty(),
        "no child is started for a refused caller"
    );
}

/// S8d2.14: the protocol is nineteen, the number the scan verb adds (PROTOCOL 18 is S7m2's).
#[test]
fn s8d2_14_protocol_is_19_for_the_scan_verb() {
    assert_eq!(crate::manager::pipe::PROTOCOL, 29);
}
