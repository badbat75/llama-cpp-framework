//! SH11a (ARCHITECTURE.md, "The history of the engines' speeds, and the live
//! charts", (11)(a)): the one line a launch prints, with what it writes in
//! `applied`. Each phase runs through `isolated`.

use crate::manager::service::{
    announce_applied, announce_strata_applied, applied_file_of, pair_digest, say_launch_at,
};
use pai_core::engine::Engine;
use serde_json::{json, Value};

const ID: &str = "0a1b2c3d";
const VERSION: &str = "1:1.2.0+pai6+b13550";
/// A served name with a space: the last field of a `model` line.
const NAME: &str = "Nemo Chonk";

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        let versions = pai_core::bff_cfg::versions_dir_of(engine).expect("a versions folder");
        std::fs::create_dir_all(&versions).expect("the folder");
        std::fs::write(versions.join(engine.package()), format!("{VERSION}\n")).expect("version");
        // Strata is listed as installed only with a runtime beside it.
        if engine == Engine::Strata {
            std::fs::write(versions.join("strata-hip"), "").expect("the runtime");
        }
    }
    dir
}

/// The pair of `ID` and its `serves@`, which names the pair of `of`: the
/// pair's own digest when `of` is None.
fn seed_pair(of: Option<&str>) {
    let dir = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&dir).expect("the config folder");
    let models = crate::paths::instance_models_in(&dir, ID).expect("a valid id");
    std::fs::write(
        models,
        format!("[*]\n[{NAME}]\n[swift]\nembeddings = true\n[judge]\nreranking = true\n"),
    )
    .expect("models");
    let launch = crate::launch::instance_launch_ini_in(&dir, ID).expect("a valid id");
    std::fs::write(
        launch,
        "[Server]\nHostname = 127.0.0.1\nPort = 8580\nOpencodeApiKey = secret-one\n",
    )
    .expect("launch");
    let digest = pair_digest(ID).expect("the pair");
    let digest = of.map_or(digest, str::to_string);
    std::fs::write(
        dir.join(format!("serves@{ID}.txt")),
        format!("{digest}\nmodel 17bb7add df4f53c2 {NAME}\nmodel d4e5f6a7 abcdef01 swift\nmodel e5f6a7b8 abcdef02 judge\n"),
    )
    .expect("serves@");
}

/// The one JSON line in `out`, newline ended.
fn line(out: &[u8]) -> Value {
    let text = std::str::from_utf8(out).expect("text");
    let line = text
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("no whole line: {text:?}"));
    assert!(!line.contains('\n'), "one line: {text:?}");
    serde_json::from_str(line).unwrap_or_else(|e| panic!("not JSON: {e}: {line:?}"))
}

fn launch_line(models: Value) -> Value {
    json!({"event": "launch", "version": VERSION, "models": models})
}

/// The models of `serves@`, each with its use as `models@` declares it.
fn two_models() -> Value {
    json!([{"config": "17bb7add", "settings": "df4f53c2", "name": NAME, "use": "text"},
        {"config": "d4e5f6a7", "settings": "abcdef01", "name": "swift", "use": "embedding"},
        {"config": "e5f6a7b8", "settings": "abcdef02", "name": "judge", "use": "rerank"}])
}

fn applied(engine: Engine) -> String {
    let file = applied_file_of(engine, ID).expect("a valid id");
    std::fs::read_to_string(file).expect("applied")
}

pub(crate) fn sh11a_the_line_holds_what_applied_holds_phase() {
    let _root = fresh_root();
    seed_pair(None);
    let mut out = Vec::new();
    announce_applied(ID, &mut out).expect("the record");
    // Exactly these keys: no key, path, address or digest.
    assert_eq!(line(&out), launch_line(two_models()));
    let record = applied(Engine::LlamaCpp);
    assert!(
        record.contains(&format!("version {VERSION}\n"))
            && record.contains(&format!("model 17bb7add df4f53c2 {NAME}\n")),
        "applied holds the same: {record:?}"
    );
}

pub(crate) fn sh11a_a_strata_launch_says_its_line_phase() {
    let _root = fresh_root();
    let mut out = Vec::new();
    let model = format!("model 17bb7add df4f53c2 {NAME}\n");
    announce_strata_applied(ID, "feed", "127.0.0.1", 8581, &model, None, &mut out)
        .expect("the record");
    assert_eq!(
        line(&out),
        launch_line(
            json!([{"config": "17bb7add", "settings": "df4f53c2", "name": NAME,
            "use": "text"}])
        )
    );
    assert!(applied(Engine::Strata).contains(&model));
}

pub(crate) fn sh11a_a_pair_that_moved_gives_no_models_phase() {
    let _root = fresh_root();
    seed_pair(Some("0000"));
    let mut out = Vec::new();
    announce_applied(ID, &mut out).expect("the record");
    assert_eq!(line(&out), launch_line(json!([])));
}

pub(crate) fn sh11a_an_unwritable_applied_still_gives_the_line_phase() {
    let _root = fresh_root();
    seed_pair(None);
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        let file = applied_file_of(engine, ID).expect("a valid id");
        std::fs::create_dir_all(file).expect("a directory in applied's place");
    }
    let mut out = Vec::new();
    assert!(
        announce_applied(ID, &mut out).is_err(),
        "the failure is told"
    );
    assert_eq!(line(&out), launch_line(two_models()));
    let mut out = Vec::new();
    let model = "model 17bb7add df4f53c2 swift\n";
    let told = announce_strata_applied(ID, "feed", "127.0.0.1", 8581, model, None, &mut out);
    assert!(told.is_err(), "the failure is told");
    assert_eq!(
        line(&out),
        launch_line(
            json!([{"config": "17bb7add", "settings": "df4f53c2", "name": "swift",
            "use": "text"}])
        )
    );
}

/// The first line of an instance's log file says when it was launched (OW5),
/// beside what the journal's line holds.
pub(crate) fn ow5_the_line_of_a_file_says_when_phase() {
    let _root = fresh_root();
    seed_pair(None);
    let mut out = Vec::new();
    say_launch_at(ID, 1_800_000_000_000_001, &mut out);
    let mut expected = launch_line(two_models());
    expected["at"] = json!(1_800_000_000_000_001_u64);
    assert_eq!(line(&out), expected);
}

/// ST1: a Strata launch on Windows says when, in its log file's first line, with no stamp.
pub(crate) fn st1_a_strata_line_of_a_file_says_when_phase() {
    let _root = fresh_root();
    let mut out = Vec::new();
    let model = format!("model 17bb7add df4f53c2 {NAME}\n");
    let at = 1_800_000_000_000_001;
    announce_strata_applied(ID, "feed", "127.0.0.1", 8581, &model, Some(at), &mut out)
        .expect("the record");
    assert_eq!(out.first(), Some(&b'{'), "no stamp before the launch line");
    let mut expected = launch_line(json!([{"config": "17bb7add", "settings": "df4f53c2",
        "name": NAME, "use": "text"}]));
    expected["at"] = json!(at);
    assert_eq!(line(&out), expected);
}

/// A standard output that cannot be written.
struct Broken;

impl std::io::Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

/// A print that fails neither panics nor loses the record.
pub(crate) fn sh11a_a_failed_print_still_writes_applied_phase() {
    let _root = fresh_root();
    seed_pair(None);
    let _ = announce_applied(ID, &mut Broken);
    assert!(applied(Engine::LlamaCpp).contains(NAME));
    let model = format!("model 17bb7add df4f53c2 {NAME}\n");
    let _ = announce_strata_applied(ID, "feed", "127.0.0.1", 8581, &model, None, &mut Broken);
    assert!(applied(Engine::Strata).contains(&model));
}

/// The launcher cannot be run here up to its `exec`: its source is read. The
/// line goes out before the process becomes the engine, so it is the first of
/// its invocation.
pub(crate) fn sh11a_the_line_is_printed_before_the_engine_runs() {
    let source = include_str!("../manager.rs");
    let function = |name: &str| {
        let from = &source[source.find(name).unwrap_or_else(|| panic!("no {name}"))..];
        &from[..from.find("\n}\n").expect("its end")]
    };
    let run = function("\nfn run(args");
    let announced = run.find("service::announce_applied(");
    let exec = run.find("cmd.exec()");
    assert!(
        announced.is_some() && exec.is_some() && announced < exec,
        "llama.cpp: no launch line before the exec"
    );
    assert!(
        function("\nfn strata_ready(").contains("service::announce_strata_applied("),
        "Strata: no launch line when the launch is made ready"
    );
}
