//! CM3 and CM3b wiring (ARCHITECTURE.md "An instance serves only its own model profiles",
//! decision 8, slices CM3 and CM3b): the download verbs (`StartDownloadAs`, `DownloadsAs`,
//! `CancelDownloadAs`, `DiscardDownloadAs`) and the linked-files verbs (`LinkedFilesAs`,
//! `DeleteModelProfileWithFilesAs`) over D-Bus and over the stream (the pipe), read back
//! through pai-core's clients. Each family is one scenario run over both transports.
//!
//! The clients ask the manager as the bff's account (`:1.9` on the bus, `Caller("bff")`
//! on the stream), act for `alice` (a member of `pai`) and `bob` (not), and a stranger
//! sender vouches for `alice`. The download child and the removal child are in-process
//! fakes (the `DownloadChild` and `RemoveChild` seams). Every phase redirects the data
//! root and runs through `isolated` (the `#[test]`s of `mod.rs`).

#![cfg_attr(windows, allow(dead_code))]

#[cfg(target_os = "linux")]
use crate::manager::download::origin_section;
use crate::manager::download::{ChildResult, DownloadChild, DownloadRequest};
use crate::manager::remove_files::RemoveChild;
use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager};
use pai_core::checks::Refusal;
use pai_core::client::{ClientError, DeletedFiles, DownloadState, LinkedFileRow, ManagerClient};
use pai_core::hf::HfError;
use pai_core::hf_download::Progress;
use pai_core::linked_files::{LinkedFile, Outcome, Role};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's bus name and stream identity in these phases.
const BFF: &str = ":1.9";
/// A sender that is not the bff, on the bus and on the stream.
const OTHER: &str = ":1.42";
/// The longest a wait or a client call may take.
const DEADLINE: Duration = Duration::from_secs(10);
/// The bytes every fixture file holds.
const GGUF_LEN: u64 = 4;
const MODEL_NAME: &str = "Qwen4-35B-A3B-Q8_0.gguf";
const MODEL_REL: &str = "models/ggml-org/Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-Q8_0.gguf";
const MMPROJ_REL: &str = "mmprojs/ggml-org/Qwen4-35B-A3B-GGUF/mmproj-Qwen4-35B-A3B-Q8_0.gguf";
const MMPROJ_NAME: &str = "mmproj-Qwen4-35B-A3B-Q8_0.gguf";

/// A download child that holds its job until it is cancelled, recording the request
/// it was started with (the bounded hold keeps a failed test from hanging).
#[derive(Default)]
struct Gate {
    requests: Arc<Mutex<Vec<DownloadRequest>>>,
}

impl DownloadChild for Gate {
    fn run(
        &self,
        request: &DownloadRequest,
        _models_dir: &Path,
        cancel: &AtomicBool,
        _progress: &mut dyn FnMut(&Progress),
    ) -> Result<ChildResult, HfError> {
        self.requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(request.clone());
        let until = Instant::now() + DEADLINE;
        while !cancel.load(Ordering::SeqCst) {
            if Instant::now() >= until {
                return Err(HfError::MissingTool("the gate was never cancelled".into()));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(HfError::Cancelled)
    }
}

/// A removal child that removes each file it is given and reports it removed.
struct Remover;

impl RemoveChild for Remover {
    fn run(&self, _models_dir: &Path, files: &[PathBuf]) -> Result<Outcome, String> {
        let mut out = Outcome::default();
        for file in files {
            let len = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
            std::fs::remove_file(file).map_err(|e| e.to_string())?;
            out.removed.push((file.clone(), len));
        }
        Ok(out)
    }
}

/// A core taking [`BFF`] for the bff's account, `alice` a member of `pai`, `bob` not.
fn core(gate: Option<Gate>, remover: bool) -> Arc<Core> {
    let mut core = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new());
    if let Some(gate) = gate {
        core = core.with_download_child(gate);
    }
    if remover {
        core = core.with_remove_child(Remover);
    }
    Arc::new(core)
}

/// Polls `cond` until it holds, within [`DEADLINE`].
fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let until = Instant::now() + DEADLINE;
    while !cond() {
        assert!(Instant::now() < until, "{what}: not within {DEADLINE:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn busy() -> ClientError {
    ClientError::Invalid(Refusal {
        key: "download-busy",
        values: Vec::new(),
    })
}

/// The four download verbs, as the bff's account, as `alice` (a member), as `bob`
/// (not one) and as `stranger` (a sender that is not the bff, vouching for `alice`).
fn download_scenario(
    bff: &dyn ManagerClient,
    alice: &dyn ManagerClient,
    bob: &dyn ManagerClient,
    stranger: &dyn ManagerClient,
    requests: &Arc<Mutex<Vec<DownloadRequest>>>,
) {
    let sidecars = vec!["mmproj".to_string()];
    let job = alice
        .start_download("org/repo", "Model-Q8_0.gguf", &sidecars, "qwen-test")
        .expect("StartDownloadAs as alice");
    let rows = bff.downloads().expect("DownloadsAs");
    assert_eq!(
        rows.iter().map(|r| r.job.clone()).collect::<Vec<_>>(),
        vec![job.clone()],
        "the started job is the one the list answers"
    );
    assert_eq!(
        rows[0].state,
        DownloadState::Running,
        "a job holds while it runs"
    );
    wait_for("the child is started", || {
        requests.lock().unwrap_or_else(|e| e.into_inner()).len() == 1
    });
    assert_eq!(
        *requests.lock().unwrap_or_else(|e| e.into_inner()),
        vec![DownloadRequest {
            repo: "org/repo".into(),
            file: "Model-Q8_0.gguf".into(),
            sidecars: vec!["mmproj".into()],
            name: "qwen-test".into(),
        }],
        "the four arguments reach the child whole"
    );

    assert_eq!(
        alice.start_download("org/other", "x.gguf", &[], "second"),
        Err(busy()),
        "a second start while one runs is the keyed refusal, decoded"
    );

    bff.cancel_download(&job)
        .expect("CancelDownloadAs of the running job");
    wait_for("the job stops", || {
        bff.downloads()
            .map(|r| r[0].state != DownloadState::Running)
            .unwrap_or(false)
    });
    assert_eq!(
        bff.downloads().expect("DownloadsAs after the cancel")[0].state,
        DownloadState::Cancelled,
        "a cancelled job answers Cancelled"
    );

    assert_eq!(
        bob.start_download("org/repo", "Model-Q8_0.gguf", &[], "bob-job"),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`: no job starts"
    );
    assert_eq!(
        stranger.start_download("org/repo", "Model-Q8_0.gguf", &[], "stranger-job"),
        Err(ClientError::NotAuthorized),
        "only the bff's account vouches for a principal"
    );
    assert_eq!(
        bff.downloads().expect("DownloadsAs").len(),
        1,
        "a refused start registers no job"
    );
    assert_eq!(
        requests.lock().unwrap_or_else(|e| e.into_inner()).len(),
        1,
        "and runs no child"
    );

    bff.discard_download(&job)
        .expect("DiscardDownloadAs of the stopped job");
}

/// The fixtures of the linked-files phases: two files, the model linked by `alpha`
/// and `beta`, the projector by `alpha` alone, and the pool naming them.
fn seed_files(models: &Path, sys: &Path) -> (PathBuf, PathBuf) {
    let model = models.join(MODEL_REL);
    let mmproj = models.join(MMPROJ_REL);
    for file in [&model, &mmproj] {
        std::fs::create_dir_all(file.parent().expect("parent")).expect("folder");
        std::fs::write(file, vec![b'g'; GGUF_LEN as usize]).expect("file");
    }
    std::fs::create_dir_all(sys).expect("engine config dir");
    let pool = format!(
        "[alpha]\nmodel = {}\nmmproj = {}\n\n[beta]\nmodel = {}\n",
        model.display(),
        mmproj.display(),
        model.display()
    );
    std::fs::write(sys.join("models.ini"), pool).expect("models.ini");
    (model, mmproj)
}

/// The linked-files and delete verbs, as the bff's account, as `alice`, `bob` and a
/// stranger vouching for `alice`.
fn files_scenario(
    bff: &dyn ManagerClient,
    alice: &dyn ManagerClient,
    bob: &dyn ManagerClient,
    stranger: &dyn ManagerClient,
    model: &Path,
    mmproj: &Path,
) {
    let by_path = |mut rows: Vec<LinkedFileRow>| {
        rows.sort_by(|a, b| a.file.path.cmp(&b.file.path));
        rows
    };
    let want = by_path(vec![
        LinkedFileRow {
            file: LinkedFile {
                role: Role::Model,
                path: model.to_path_buf(),
                files: vec![model.to_path_buf()],
                size: GGUF_LEN,
                used_by: vec!["beta".into()],
            },
            deletable: true,
        },
        LinkedFileRow {
            file: LinkedFile {
                role: Role::Mmproj,
                path: mmproj.to_path_buf(),
                files: vec![mmproj.to_path_buf()],
                size: GGUF_LEN,
                used_by: Vec::new(),
            },
            deletable: true,
        },
    ]);
    assert_eq!(
        by_path(alice.linked_files("alpha").expect("LinkedFilesAs as alice")),
        want,
        "every file alpha links: its role, path, size, the other profile using the model, and deletable"
    );
    assert_eq!(
        bob.linked_files("alpha"),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`: no list"
    );
    assert_eq!(
        stranger.linked_files("alpha"),
        Err(ClientError::NotAuthorized),
        "only the bff's account vouches for a principal"
    );

    match alice.delete_model_profile_with_files("alpha", &[Role::Model], false) {
        Err(ClientError::Invalid(r)) => {
            assert_eq!(
                r.key, "model-profile-file-shared",
                "the shared model is refused"
            );
            assert_eq!(
                r.values.first().map(String::as_str),
                Some(MODEL_NAME),
                "by its file name first"
            );
        }
        other => panic!("a shared file must be refused decoded, got {other:?}"),
    }
    assert!(
        model.exists() && bff.linked_files("alpha").is_ok(),
        "a refused delete removes nothing"
    );
    assert_eq!(
        bob.delete_model_profile_with_files("alpha", &[Role::Mmproj], false),
        Err(ClientError::NotAuthorized),
        "bob's delete is refused"
    );
    assert!(
        mmproj.exists(),
        "a refused delete by a non-member removes nothing"
    );

    let answer = alice
        .delete_model_profile_with_files("alpha", &[Role::Mmproj], false)
        .expect("DeleteModelProfileWithFilesAs of the projector alone");
    assert_eq!(
        answer,
        DeletedFiles {
            outcome: Outcome {
                removed: vec![(mmproj.to_path_buf(), GGUF_LEN)],
                ..Outcome::default()
            },
            outside: Vec::new(),
            kept: Vec::new(),
        },
        "the child's report crosses whole: the projector removed, nothing kept outside"
    );
    assert!(!mmproj.exists(), "the projector is removed from disk");
}

// ── D-Bus (linux) ──────────────────────────────────────────────────────────

/// `core` served peer to peer on a socket pair (never a bus), a client stamping
/// `sender` as the bus would; the server connection is returned to keep it alive.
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
        .method_timeout(DEADLINE)
        .build()
        .expect("client connection");
    client.inner().set_unique_name(sender).expect("unique name");
    (
        server.join().expect("server thread"),
        pai_core::client::dbus::DbusClient::new(client),
    )
}

/// CM3 over D-Bus: the four download verbs, their arguments and answers, the decoded
/// `download-busy` refusal, and the refusals of a non-member and a non-bff sender.
#[cfg(target_os = "linux")]
pub(crate) fn cm3_wire_dbus_download() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let gate = Gate::default();
    let requests = gate.requests.clone();
    let c = core(Some(gate), false);
    let (_bff_server, bff) = serve_dbus(&c, BFF);
    let (_other_server, other) = serve_dbus(&c, OTHER);
    let alice = bff.acting_for("alice");
    let bob = bff.acting_for("bob");
    let stranger = other.acting_for("alice");
    download_scenario(&bff, &alice, &bob, &stranger, &requests);
}

/// CM3b over D-Bus: the linked-files read and the delete with its files, their
/// arguments and answers, the decoded `model-profile-file-shared` refusal, and the
/// refusals of a non-member and a non-bff sender.
#[cfg(target_os = "linux")]
pub(crate) fn cm3b_wire_dbus_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let (model, mmproj) = seed_files(
        &crate::paths::default_models_dir(),
        &crate::paths::engine_config_dir(),
    );
    let c = core(None, true);
    let (_bff_server, bff) = serve_dbus(&c, BFF);
    let (_other_server, other) = serve_dbus(&c, OTHER);
    let alice = bff.acting_for("alice");
    let bob = bff.acting_for("bob");
    let stranger = other.acting_for("alice");
    files_scenario(&bff, &alice, &bob, &stranger, &model, &mmproj);
}

// ── The stream (pipe), unix ────────────────────────────────────────────────

/// `core` served as `caller` on one end of a socket pair, on its own thread;
/// pai-core's stream client on the other end.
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
    s1.set_read_timeout(Some(DEADLINE)).expect("read timeout");
    let core = core.clone();
    let caller = Caller(caller.into());
    let server = std::thread::spawn(move || crate::manager::pipe::serve_stream(&core, caller, s0));
    (server, pai_core::client::pipe::PipeClient::new(s1))
}

/// CM3 over the stream: the same scenario as over D-Bus.
#[cfg(unix)]
pub(crate) fn cm3_wire_pipe_download() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let gate = Gate::default();
    let requests = gate.requests.clone();
    let c = core(Some(gate), false);
    let (_bff_server, bff) = serve_pipe(&c, BFF);
    let (_other_server, other) = serve_pipe(&c, OTHER);
    let alice = bff.acting_for("alice");
    let bob = bff.acting_for("bob");
    let stranger = other.acting_for("alice");
    download_scenario(&bff, &alice, &bob, &stranger, &requests);
}

/// CM3b over the stream: the same scenario as over D-Bus.
#[cfg(unix)]
pub(crate) fn cm3b_wire_pipe_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let (model, mmproj) = seed_files(
        &crate::paths::default_models_dir(),
        &crate::paths::engine_config_dir(),
    );
    let c = core(None, true);
    let (_bff_server, bff) = serve_pipe(&c, BFF);
    let (_other_server, other) = serve_pipe(&c, OTHER);
    let alice = bff.acting_for("alice");
    let bob = bff.acting_for("bob");
    let stranger = other.acting_for("alice");
    files_scenario(&bff, &alice, &bob, &stranger, &model, &mmproj);
}

// ── S8d8: the Strata-named file in `kept` crosses both transports ───────────

/// The pools of the S8d8 wire phases: llama.cpp's `alpha` links the projector, and Strata's
/// `swift` names it under `mmproj`. Returns the projector's path.
fn seed_kept(models: &Path, sys: &Path) -> PathBuf {
    let mmproj = models.join(MMPROJ_REL);
    std::fs::create_dir_all(mmproj.parent().expect("parent")).expect("folder");
    std::fs::write(&mmproj, vec![b'g'; GGUF_LEN as usize]).expect("file");
    std::fs::create_dir_all(sys).expect("engine config dir");
    std::fs::write(
        sys.join("models.ini"),
        format!("[alpha]\nmmproj = {}\n", mmproj.display()),
    )
    .expect("models.ini");
    let strata = crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata);
    std::fs::create_dir_all(&strata).expect("Strata's folder");
    std::fs::write(
        strata.join("models.ini"),
        format!("[swift]\nmmproj = {}\n", mmproj.display()),
    )
    .expect("Strata's pool");
    mmproj
}

/// S8d8 wire: the delete of the projector names it in `kept` (the Strata profile names it),
/// removes nothing, reports nothing `outside`, and the answer crosses the transport whole.
fn kept_scenario(alice: &dyn ManagerClient, mmproj: &Path) {
    let answer = alice
        .delete_model_profile_with_files("alpha", &[Role::Mmproj], false)
        .expect("DeleteModelProfileWithFilesAs of the projector named by Strata");
    assert!(
        mmproj.is_file(),
        "S8d8 wire: the Strata-named projector stays on disk"
    );
    assert!(
        answer.outcome.removed.is_empty(),
        "S8d8 wire: nothing removed: {answer:?}"
    );
    assert!(
        answer.outside.is_empty(),
        "S8d8 wire: not outside: {answer:?}"
    );
    assert_eq!(
        answer.kept.len(),
        1,
        "S8d8 wire: kept carries the projector: {answer:?}"
    );
    assert!(
        answer.kept[0].contains(MMPROJ_NAME),
        "S8d8 wire: kept names the projector: {answer:?}"
    );
}

/// S8d8 over D-Bus: the sixth element of the reply carries `kept`.
#[cfg(target_os = "linux")]
pub(crate) fn s8d8_wire_dbus_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let mmproj = seed_kept(
        &crate::paths::default_models_dir(),
        &crate::paths::engine_config_dir(),
    );
    let c = core(None, true);
    let (_bff_server, bff) = serve_dbus(&c, BFF);
    let alice = bff.acting_for("alice");
    kept_scenario(&alice, &mmproj);
}

/// S8d8 over the stream: the answer's `kept` key carries the names.
#[cfg(unix)]
pub(crate) fn s8d8_wire_pipe_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let mmproj = seed_kept(
        &crate::paths::default_models_dir(),
        &crate::paths::engine_config_dir(),
    );
    let c = core(None, true);
    let (_bff_server, bff) = serve_pipe(&c, BFF);
    let alice = bff.acting_for("alice");
    kept_scenario(&alice, &mmproj);
}

// ── Windows ────────────────────────────────────────────────────────────────

/// On Windows the four download verbs answer `not-on-this-os` before anything
/// runs, whoever asks; the two linked-files verbs are served.
#[cfg(windows)]
pub(crate) fn cm3_wire_windows_not_on_this_os() {
    use crate::manager::service::ManagerError;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let c = core(None, false);
    let who = Caller(BFF.into());
    let refused = |e: ManagerError| match e {
        ManagerError::Invalid(Refusal { key, .. }) => key,
        other => panic!("expected the keyed refusal, got {other:?}"),
    };
    let request = DownloadRequest {
        repo: "org/repo".into(),
        file: "Model-Q8_0.gguf".into(),
        sidecars: Vec::new(),
        name: "qwen-test".into(),
    };
    assert_eq!(
        refused(c.start_download(&who, request).unwrap_err()),
        "not-on-this-os"
    );
    assert_eq!(refused(c.downloads(&who).unwrap_err()), "not-on-this-os");
    assert_eq!(
        refused(c.cancel_download(&who, "dl00000001").unwrap_err()),
        "not-on-this-os"
    );
    assert_eq!(
        refused(c.discard_download(&who, "dl00000001").unwrap_err()),
        "not-on-this-os"
    );
    // The linked files are served on Windows too: an unknown id is their own refusal.
    assert_eq!(
        refused(c.linked_files(&who, "alpha").unwrap_err()),
        "no-model-profile-named"
    );
    assert_eq!(
        refused(
            c.delete_model_profile_with_files(&who, "alpha", &[Role::Model], false)
                .unwrap_err()
        ),
        "no-model-profile-named"
    );
}

/// CM6m over D-Bus (one round trip for the new fields): a Downloads row names the profile asked
/// and the repository, and the origin of a profile's model file reads back.
#[cfg(target_os = "linux")]
pub(crate) fn cm6m_wire_dbus_name_repo_and_origin() {
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let gate = Gate::default();
    let c = core(Some(gate), false);
    let (_bff_server, bff) = serve_dbus(&c, BFF);
    let alice = bff.acting_for("alice");
    let job = alice
        .start_download("org/repo", "Model-Q8_0.gguf", &[], "qwen-test")
        .expect("StartDownloadAs as alice");
    let listed = bff
        .downloads()
        .expect("DownloadsAs")
        .into_iter()
        .find(|j| j.job == job)
        .expect("CM6m wire: the started job is listed");
    assert_eq!(
        listed.name, "qwen-test",
        "CM6m wire: the row carries the profile name asked for"
    );
    assert_eq!(
        listed.repo, "org/repo",
        "CM6m wire: the row carries the repository asked for"
    );
    bff.cancel_download(&job)
        .expect("CancelDownloadAs of the running job");
    wait_for("the job stops", || {
        bff.downloads()
            .map(|r| r[0].state != DownloadState::Running)
            .unwrap_or(false)
    });

    let models = PathBuf::from(c.models_dir());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let model_rel = "models/org/repo/Model-Q8_0.gguf";
    std::fs::write(
        sys.join("models.ini"),
        format!("[1ffa699d]\nmodel = {}\n", models.join(model_rel).display()),
    )
    .expect("pool");
    std::fs::write(
        sys.join("model-origins.ini"),
        origin_section(
            model_rel,
            "org/repo",
            "Q8_0",
            COMMIT,
            &["mmproj".to_string()],
        ),
    )
    .expect("origins");
    let origin = alice
        .model_origin("1ffa699d")
        .expect("CM6m wire: the origin read answers as alice")
        .expect("CM6m wire: the profile's origin is read back, not none");
    assert_eq!(
        origin.repo, "org/repo",
        "CM6m wire: the origin's repository"
    );
    assert_eq!(origin.tag, "Q8_0", "CM6m wire: the origin's tag");
    assert_eq!(origin.commit, COMMIT, "CM6m wire: the origin's commit");
    assert_eq!(
        origin.sidecars,
        vec!["mmproj".to_string()],
        "CM6m wire: the origin's sidecars"
    );
}
