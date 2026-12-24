//! S8d1 (`ARCHITECTURE.md`, "Strata's model files: scan, prepare, download", (7), decisions 5 and 7,
//! slice S8d1): the scan answer's parse, the jsonl line parse, the install argv and the run config's
//! keys with the path rule. Pure: a temp dir stands for the node's models folder.

use super::*;
use std::collections::BTreeMap;
use std::path::Path;

/// The answer of `strata scan --output json` for an Unsloth build whose picture reader is missing.
const SCAN_UNSLOTH: &str = r#"{"schema_version":1,"ok":true,"verify":"size","write_to":"/node/models/strata",
 "problems":[],
 "builds":[{"family":"qwen4","model":"UD-Q8_K_XL","title":"Qwen4-35B-A3B UD-Q8_K_XL","state":"partial",
  "can_start":true,
  "files":[{"role":"shard1","name":"Qwen4-35B-A3B-UD-Q8_K_XL-00001-of-00002.gguf","path":"/node/models/qwen4/a-00001.gguf","bytes":40000000000,"verified":"size"},
           {"role":"shard2","name":"Qwen4-35B-A3B-UD-Q8_K_XL-00002-of-00002.gguf","path":"/node/models/qwen4/a-00002.gguf","bytes":900000000,"verified":"size"}],
  "missing":[],
  "optional_missing":[{"name":"mmproj-F16.gguf","bytes":900000000,"role":"vision"}],
  "download_gb":0.0,
  "prepared":[{"what":"model view for the engine","name":"trunk40-UD-Q8_K_XL.gguf","bytes":38800000000,"to":"Strata's folder for prepared files"}]}]}"#;

/// The answer of a `custom` build: a fine-tune Strata has no pin for.
const SCAN_CUSTOM: &str = r#"{"schema_version":1,"ok":true,"verify":"size","write_to":"/node/models/strata",
 "problems":[],
 "builds":[{"family":"qwen4","model":"fine-tune-x","title":"fine-tune-x","state":"complete","custom":true,
  "can_start":true,
  "files":[{"role":"model","name":"fine-tune-x.gguf","path":"/node/models/qwen4/fine-tune-x.gguf","bytes":1000,"verified":"not_pinned"}],
  "missing":[],"optional_missing":[],"download_gb":0.0,"prepared":[]}]}"#;

fn text(p: &Path) -> String {
    p.display().to_string()
}

fn s(x: &str) -> String {
    x.to_string()
}

/// The job's GGUF files and folders, as the job gives them to `strata install`.
fn job_paths() -> (PathBuf, Vec<(&'static str, PathBuf)>, PathBuf) {
    let models = Path::new("/node/models");
    let gguf_dir = models.join("qwen4");
    let files = vec![
        ("shard1", gguf_dir.join("a-00001.gguf")),
        ("shard2", gguf_dir.join("a-00002.gguf")),
        ("mmproj", models.join("mmprojs").join("mmproj-F16.gguf")),
    ];
    (gguf_dir, files, models.join("strata"))
}

/// The argv a full Unsloth prepare with the picture reader and the draft layer on takes, without
/// `--custom-label`.
fn full_argv() -> Vec<String> {
    // Piece by piece, so that the separators are the host's, as the code's are.
    let p = |rel: &str| {
        text(
            &rel.split('/')
                .fold(PathBuf::from("/node/models"), |at, piece| at.join(piece)),
        )
    };
    vec![
        s("install"),
        s("--"),
        s("--family"),
        s("qwen4"),
        s("--model"),
        s("UD-Q8_K_XL"),
        s("--gguf-dir"),
        p("qwen4"),
        s("--gguf-file"),
        format!("shard1={}", p("qwen4/a-00001.gguf")),
        s("--gguf-file"),
        format!("shard2={}", p("qwen4/a-00002.gguf")),
        s("--gguf-file"),
        format!("mmproj={}", p("mmprojs/mmproj-F16.gguf")),
        s("--data-dir"),
        p("strata"),
        s("--models-dir"),
        p("strata/models"),
        s("--yes"),
        s("--no-start"),
        s("--output"),
        s("jsonl"),
        s("--mtp"),
        s("on"),
        s("--vision"),
        s("gpu"),
        s("--draft-vocab"),
        s("cjk"),
        s("--source"),
        s("huggingface"),
    ]
}

/// A Swift-shaped tree under `base`: the node's `strata` folder with the files a run config names,
/// and the PLE shard the job was given, which lies outside that folder.
fn swift_tree(base: &Path) -> (PathBuf, PathBuf) {
    let root = base.join("models").join("strata");
    let ple = base.join("models").join("qwen4").join("a-00002.gguf");
    touch(&ple);
    touch(&root.join("models/qwen4/prepared/UD-Q8/trunk40.gguf"));
    touch(&root.join("packs/swift/tokenizer/vocab.json"));
    touch(&root.join("models/qwen4/prepared/UD-Q8/expert-profile-40x256.bin"));
    touch(&root.join("packs/swift/dense.bin"));
    touch(&root.join("mtp-rt/mtp.bin"));
    (root, ple)
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    std::fs::write(path, b"").expect("file");
}

/// The run config of a GGUF build as `setup.py` writes it (`install_qwen4_gguf`, setup.py 12723-12760):
/// the file flags in `args` (the dense trunk is the same file as `--native`), the tokenizer, `arch`
/// and `exe` at the top, and no draft layer (`qwen4_mtp`) and no `vision` section.
fn swift_run_config(root: &Path, ple: &Path) -> String {
    let trunk = text(&root.join("models/qwen4/prepared/UD-Q8/trunk40.gguf"));
    serde_json::json!({
        "exe": "component:strata-engine",
        "arch": "qwen4exp_q4_lite",
        "tokenizer": text(&root.join("packs/swift/tokenizer")),
        "args": [
            "--pack", text(&root.join("packs/swift")),
            "--native", trunk.clone(),
            "--native-dense-gguf", trunk,
            "--ple-gguf", text(ple),
            "--expert-profile", text(&root.join("models/qwen4/prepared/UD-Q8/expert-profile-40x256.bin")),
        ],
    })
    .to_string()
}

#[test]
fn s8d1_scan_build_with_missing_optional_reader_can_start() {
    let answer = parse_scan(SCAN_UNSLOTH).expect("the scan parses");
    let build = answer.builds.first().expect("one build");
    assert_eq!(
        (build.family.as_str(), build.model.as_str()),
        ("qwen4", "UD-Q8_K_XL")
    );
    assert!(!build.custom);
    assert!(build.can_start, "only an optional file is missing");
    assert!(build.missing.is_empty());
    let optional: Vec<&str> = build
        .optional_missing
        .iter()
        .map(|m| m.role.as_str())
        .collect();
    assert_eq!(optional, ["vision"]);
}

#[test]
fn s8d1_scan_keeps_the_roles_of_found_files_and_the_prepared_files() {
    let answer = parse_scan(SCAN_UNSLOTH).expect("the scan parses");
    let build = answer.builds.first().expect("one build");
    let roles: Vec<&str> = build.files.iter().map(|f| f.role.as_str()).collect();
    assert_eq!(roles, ["shard1", "shard2"]);
    let prepared: Vec<&str> = build.prepared.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(prepared, ["trunk40-UD-Q8_K_XL.gguf"]);
}

#[test]
fn s8d1_scan_custom_build_is_marked_custom() {
    let answer = parse_scan(SCAN_CUSTOM).expect("the scan parses");
    let build = answer.builds.first().expect("one build");
    assert!(build.custom);
    assert_eq!(build.model, "fine-tune-x");
}

#[test]
fn s8d1_scan_problems_are_kept_as_data() {
    let answer = parse_scan(
        r#"{"schema_version":1,"ok":false,"builds":[],
            "problems":["Strata does not know this model, or its files are a different build than any Strata publishes."]}"#,
    )
    .expect("the scan parses");
    assert!(answer.builds.is_empty());
    assert_eq!(
        answer.problems,
        ["Strata does not know this model, or its files are a different build than any Strata publishes."]
    );
}

#[test]
fn s8d1_scan_refuses_an_answer_that_is_not_json() {
    let err = parse_scan("Traceback (most recent call last):").expect_err("not JSON");
    assert_eq!(err.key, "strata-scan-failed");
}

#[test]
fn s8d1_scan_refuses_an_answer_of_another_shape() {
    let err =
        parse_scan(r#"{"schema_version":1,"builds":"none"}"#).expect_err("builds is not a list");
    assert_eq!(err.key, "strata-scan-failed");
}

#[test]
fn s8d1_jsonl_step_line_gives_the_step() {
    let line = r#"{"schema_version":1,"event":"step","n":2,"title":"Prepare the trunk"}"#;
    assert_eq!(
        parse_line(line),
        Ok(Some(Event::Step {
            n: 2,
            title: s("Prepare the trunk"),
        }))
    );
}

#[test]
fn s8d1_jsonl_progress_line_gives_the_bytes_of_its_label() {
    let line = r#"{"schema_version":1,"event":"progress","label":"model shard 1","done_bytes":1024,"total_bytes":4096}"#;
    assert_eq!(
        parse_line(line),
        Ok(Some(Event::Progress {
            label: s("model shard 1"),
            done_bytes: 1024,
            total_bytes: 4096,
        }))
    );
}

#[test]
fn s8d1_jsonl_error_line_gives_its_message() {
    let line = r#"{"schema_version":1,"event":"error","message":"download failed","hint":"","exit_code":1}"#;
    assert_eq!(
        parse_line(line),
        Ok(Some(Event::Error {
            message: s("download failed"),
        }))
    );
}

#[test]
fn s8d1_jsonl_done_line_gives_the_run_config_it_names() {
    let line = r#"{"schema_version":1,"event":"done","exit_code":0,"run_config":"/node/models/strata/run.json"}"#;
    assert_eq!(
        parse_line(line),
        Ok(Some(Event::Done {
            exit_code: 0,
            run_config: Some(s("/node/models/strata/run.json")),
        }))
    );
}

#[test]
fn s8d1_jsonl_other_events_are_ignored() {
    for line in [
        r#"{"schema_version":1,"event":"ok","message":"done with the trunk"}"#,
        r#"{"schema_version":1,"event":"warning","message":"slow disk"}"#,
        r#"{"schema_version":1,"event":"something-new","x":1}"#,
    ] {
        assert_eq!(parse_line(line), Ok(None), "line: {line}");
    }
}

#[test]
fn s8d1_jsonl_line_over_the_cap_is_refused() {
    let padding = "x".repeat(1 << 20);
    let line = format!(
        r#"{{"schema_version":1,"event":"progress","label":"{padding}","done_bytes":1,"total_bytes":2}}"#
    );
    assert!(parse_line(&line).is_err());
}

#[test]
fn s8d1_jsonl_line_under_the_cap_is_read() {
    let padding = "x".repeat(100);
    let line = format!(
        r#"{{"schema_version":1,"event":"progress","label":"{padding}","done_bytes":1,"total_bytes":2}}"#
    );
    assert!(matches!(
        parse_line(&line),
        Ok(Some(Event::Progress {
            done_bytes: 1,
            total_bytes: 2,
            ..
        }))
    ));
}

#[test]
fn s8d1_install_argv_is_the_decision_five_order_without_a_custom_label() {
    let (gguf_dir, files, data) = job_paths();
    let args = InstallArgs {
        family: "qwen4",
        model: "UD-Q8_K_XL",
        gguf_dir: &gguf_dir,
        gguf_files: &files,
        data_dir: &data,
        mtp: true,
        vision: true,
        custom_label: None,
    };
    assert_eq!(install_argv(&args), full_argv());
}

#[test]
fn s8d1_install_argv_adds_the_custom_label_last() {
    let (gguf_dir, files, data) = job_paths();
    let args = InstallArgs {
        family: "qwen4",
        model: "UD-Q8_K_XL",
        gguf_dir: &gguf_dir,
        gguf_files: &files,
        data_dir: &data,
        mtp: true,
        vision: true,
        custom_label: Some("fine-tune-x"),
    };
    let mut want = full_argv();
    want.push(s("--custom-label"));
    want.push(s("fine-tune-x"));
    assert_eq!(install_argv(&args), want);
}

#[test]
fn s8d1_install_argv_with_the_switches_off_has_no_picture_reader() {
    let (gguf_dir, files, data) = job_paths();
    let without_reader: Vec<(&str, PathBuf)> = files
        .into_iter()
        .filter(|(role, _)| *role != "mmproj")
        .collect();
    let args = InstallArgs {
        family: "qwen4",
        model: "UD-Q8_K_XL",
        gguf_dir: &gguf_dir,
        gguf_files: &without_reader,
        data_dir: &data,
        mtp: false,
        vision: false,
        custom_label: None,
    };
    let argv = install_argv(&args);
    assert!(
        argv.windows(2).any(|w| w == ["--mtp", "off"]),
        "argv: {argv:?}"
    );
    assert!(
        argv.windows(2).any(|w| w == ["--vision", "no"]),
        "argv: {argv:?}"
    );
    assert!(
        !argv.iter().any(|a| a.starts_with("mmproj=")),
        "argv: {argv:?}"
    );
}

#[test]
fn s8d1_run_config_without_a_draft_layer_gives_its_eight_keys() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let keys = profile_keys(
        &swift_run_config(&root, &ple),
        &root,
        std::slice::from_ref(&ple),
    )
    .expect("the keys");
    let want: BTreeMap<String, String> = [
        ("pack", text(&root.join("packs/swift"))),
        (
            "native",
            text(&root.join("models/qwen4/prepared/UD-Q8/trunk40.gguf")),
        ),
        (
            "native-dense-gguf",
            text(&root.join("models/qwen4/prepared/UD-Q8/trunk40.gguf")),
        ),
        ("ple-gguf", text(&ple)),
        (
            "expert-profile",
            text(&root.join("models/qwen4/prepared/UD-Q8/expert-profile-40x256.bin")),
        ),
        ("tokenizer", text(&root.join("packs/swift/tokenizer"))),
        ("arch", s("qwen4exp_q4_lite")),
        ("shape", s("default")),
    ]
    .into_iter()
    .map(|(k, v)| (s(k), v))
    .collect();
    assert_eq!(keys, want);
}

#[test]
fn s8d1_run_config_mtp_key_gives_mtp() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let mut config: serde_json::Value =
        serde_json::from_str(&swift_run_config(&root, &ple)).expect("json");
    config["qwen4_mtp"] = serde_json::json!(text(&root.join("mtp-rt")));
    let keys =
        profile_keys(&config.to_string(), &root, std::slice::from_ref(&ple)).expect("the keys");
    assert_eq!(keys.get("mtp"), Some(&text(&root.join("mtp-rt"))));
    assert_eq!(keys.len(), 9);
}

#[test]
fn s8d1_run_config_with_a_picture_reader_names_mmproj() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let mmproj = base.join("models").join("mmprojs").join("mmproj-F16.gguf");
    touch(&mmproj);
    let mut config: serde_json::Value =
        serde_json::from_str(&swift_run_config(&root, &ple)).expect("json");
    config["vision"] = serde_json::json!({
        "exe": "component:strata-vision",
        "mmproj": text(&mmproj),
        "model": text(&root.join("models/qwen4/prepared/UD-Q8/trunk40.gguf")),
        "gpu": false,
        "max_tokens": 4096,
        "threads": 8,
    });
    let given = vec![ple.clone(), mmproj.clone()];
    let keys = profile_keys(&config.to_string(), &root, &given).expect("the keys");
    assert_eq!(keys.get("mmproj"), Some(&text(&mmproj)));
    assert_eq!(keys.len(), 9);
}

#[test]
fn s8d1_run_config_shape_is_the_component_the_exe_names() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let mut config: serde_json::Value =
        serde_json::from_str(&swift_run_config(&root, &ple)).expect("json");
    config["exe"] = serde_json::json!("component:strata-q4-lite");
    let keys =
        profile_keys(&config.to_string(), &root, std::slice::from_ref(&ple)).expect("the keys");
    assert_eq!(keys.get("shape").map(String::as_str), Some("q4_lite"));
}

#[test]
fn s8d1_run_config_that_is_not_json_is_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    assert!(profile_keys("{ not json", &root, &[]).is_err());
}

#[test]
fn s8d1_run_config_naming_a_path_outside_the_root_is_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let outside = base.join("outside").join("packs");
    touch(&outside.join("dense.bin"));
    let mut config: serde_json::Value =
        serde_json::from_str(&swift_run_config(&root, &ple)).expect("json");
    config["args"][1] = serde_json::json!(text(&outside));
    let err = profile_keys(&config.to_string(), &root, &[ple]).expect_err("outside the root");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[test]
fn s8d1_placed_path_accepts_a_file_or_folder_under_the_root() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    let pack = root.join("packs/swift");
    assert_eq!(placed_path(&text(&pack), &root, &[]), Ok(pack));
}

#[test]
fn s8d1_placed_path_refuses_a_path_outside_the_root() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    let outside = base.join("outside").join("secret.gguf");
    touch(&outside);
    let err = placed_path(&text(&outside), &root, &[]).expect_err("outside the root");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[test]
fn s8d1_placed_path_accepts_a_given_file_outside_the_root() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    assert_eq!(
        placed_path(&text(&ple), &root, std::slice::from_ref(&ple)),
        Ok(ple)
    );
}

#[test]
fn s8d1_placed_path_refuses_a_relative_path() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    let err = placed_path("packs/swift", &root, &[]).expect_err("relative");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[cfg(unix)]
#[test]
fn s8d1_placed_path_refuses_a_link_under_the_root_that_leads_outside() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    let outside = base.join("outside").join("secret.gguf");
    touch(&outside);
    let link = root.join("link.gguf");
    std::os::unix::fs::symlink(&outside, &link).expect("symlink");
    let err = placed_path(&text(&link), &root, &[]).expect_err("the link leads outside");
    assert_eq!(err.key, "strata-placed-path-refused");
}

/// A config of `swift_run_config` with its `exe` set to `exe`, or without one when `None`.
fn config_with_exe(root: &Path, ple: &Path, exe: Option<&str>) -> String {
    let mut config: serde_json::Value =
        serde_json::from_str(&swift_run_config(root, ple)).expect("json");
    match exe {
        Some(exe) => config["exe"] = serde_json::json!(exe),
        None => {
            config.as_object_mut().expect("object").remove("exe");
        }
    }
    config.to_string()
}

#[test]
fn s8d1_placed_path_refuses_a_path_through_the_parent_of_the_root() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    touch(&base.join("outside").join("secret.gguf"));
    let through = root.join("..").join("outside").join("secret.gguf");
    let err = placed_path(&text(&through), &root, &[]).expect_err("outside through ..");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[test]
fn s8d1_placed_path_refuses_a_sibling_that_shares_the_root_prefix() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    touch(&base.join("strata-evil").join("x"));
    let err = placed_path(&text(&base.join("strata-evil").join("x")), &root, &[])
        .expect_err("a sibling, not under the root");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[test]
fn s8d1_placed_path_matches_a_given_file_by_its_exact_name() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let prefix_name = ple.parent().expect("folder").join("a-0000.gguf");
    touch(&prefix_name);
    let err = placed_path(&text(&prefix_name), &root, std::slice::from_ref(&ple))
        .expect_err("a different file, whose name only starts like the given one");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[cfg(unix)]
#[test]
fn s8d1_placed_path_accepts_a_symlinked_root() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (real_root, _) = swift_tree(&base);
    let link_root = base.join("link");
    std::os::unix::fs::symlink(&real_root, &link_root).expect("symlink");
    assert!(placed_path(&text(&link_root.join("packs/swift")), &link_root, &[]).is_ok());
}

#[cfg(unix)]
#[test]
fn s8d1_placed_path_refuses_a_fifo_under_the_root() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    let fifo = root.join("pipe");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::from_bits_truncate(0o600)).expect("fifo");
    let err = placed_path(&text(&fifo), &root, &[]).expect_err("a FIFO is not a file or folder");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[test]
fn s8d1_placed_path_refuses_the_root_itself() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    let err = placed_path(&text(&root), &root, &[]).expect_err("the root is not under itself");
    assert_eq!(err.key, "strata-placed-path-refused");
}

// Unix only: a Windows name holds no newline.
#[cfg(unix)]
#[test]
fn s8d1_placed_path_refuses_a_name_with_a_newline() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    let folder = root.join("odd\nname");
    std::fs::create_dir_all(&folder).expect("folder");
    let err =
        placed_path(&text(&folder), &root, &[]).expect_err("a newline is a control character");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[test]
fn s8d1_placed_path_refuses_a_name_with_a_bracket() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, _) = swift_tree(&base);
    let folder = root.join("odd]name");
    std::fs::create_dir_all(&folder).expect("folder");
    let err = placed_path(&text(&folder), &root, &[]).expect_err("a bracket is refused");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[test]
fn s8d1_run_config_arch_with_a_newline_is_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let mut config: serde_json::Value =
        serde_json::from_str(&swift_run_config(&root, &ple)).expect("json");
    config["arch"] = serde_json::json!("qwen4exp\nq4_lite");
    assert!(profile_keys(&config.to_string(), &root, std::slice::from_ref(&ple)).is_err());
}

#[test]
fn s8d1_shape_is_the_component_the_exe_names() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    for (exe, want) in [
        ("component:strata-inkling", "inkling2"),
        ("component:strata-q4-lite/x", "q4_lite"),
        ("component:strata-engine/llama", "default"),
        ("/opt/strata/hip/engine/strata", "default"),
    ] {
        let keys = profile_keys(
            &config_with_exe(&root, &ple, Some(exe)),
            &root,
            std::slice::from_ref(&ple),
        )
        .expect("the keys");
        assert_eq!(
            keys.get("shape").map(String::as_str),
            Some(want),
            "exe: {exe}"
        );
    }
}

#[test]
fn s8d1_run_config_without_an_exe_has_the_default_shape() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let keys = profile_keys(
        &config_with_exe(&root, &ple, None),
        &root,
        std::slice::from_ref(&ple),
    )
    .expect("the keys");
    assert_eq!(keys.get("shape").map(String::as_str), Some("default"));
}

#[test]
fn s8d1_jsonl_done_without_an_exit_code_is_refused() {
    let err = parse_line(r#"{"schema_version":1,"event":"done","run_config":"/n/run.json"}"#)
        .expect_err("a done line needs its exit code");
    assert_eq!(err.key, "strata-line-bad");
}

#[test]
fn s8d1_jsonl_error_without_a_message_is_refused() {
    let err = parse_line(r#"{"schema_version":1,"event":"error","exit_code":1}"#)
        .expect_err("an error line needs its message");
    assert_eq!(err.key, "strata-line-bad");
}

#[test]
fn s8d1_jsonl_non_json_line_is_ignored() {
    assert_eq!(parse_line("Downloading shard 1 ..."), Ok(None));
}

#[test]
fn s8d1_run_config_over_one_mib_is_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let padding = "x".repeat(1 << 20);
    let mut config: serde_json::Value =
        serde_json::from_str(&swift_run_config(&root, &ple)).expect("json");
    config["padding"] = serde_json::json!(padding);
    let err = profile_keys(&config.to_string(), &root, std::slice::from_ref(&ple))
        .expect_err("over the cap");
    assert_eq!(err.key, "strata-run-config-bad");
}

#[test]
fn s8d1_run_config_relative_file_argument_is_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = std::fs::canonicalize(tmp.path()).expect("canonical");
    let (root, ple) = swift_tree(&base);
    let mut config: serde_json::Value =
        serde_json::from_str(&swift_run_config(&root, &ple)).expect("json");
    config["args"][1] = serde_json::json!("packs/swift");
    let err =
        profile_keys(&config.to_string(), &root, std::slice::from_ref(&ple)).expect_err("relative");
    assert_eq!(err.key, "strata-placed-path-refused");
}

#[test]
fn s8d1_scan_wrong_typed_fields_fail_closed() {
    let custom_text = SCAN_CUSTOM.replace("\"custom\":true", "\"custom\":\"yes\"");
    let can_start_text = SCAN_CUSTOM.replace("\"can_start\":true", "\"can_start\":\"yes\"");
    let problems_text = SCAN_CUSTOM.replace("\"problems\":[]", "\"problems\":\"none\"");
    assert_ne!(custom_text, SCAN_CUSTOM);
    assert_ne!(can_start_text, SCAN_CUSTOM);
    assert_ne!(problems_text, SCAN_CUSTOM);
    for (case, text) in [
        ("custom", custom_text),
        ("can_start", can_start_text),
        ("problems", problems_text),
    ] {
        let err = parse_scan(&text).expect_err(case);
        assert_eq!(err.key, "strata-scan-failed", "field: {case}");
    }
}

/// CA1: a top-level `catalog` of `{title, repo}` entries is read into the titles, in order.
#[test]
fn ca1_the_catalog_titles_are_read_in_order() {
    let text = r#"{"builds":[],"catalog":[{"title":"Qwen4-35B-A3B","repo":"a/b"},{"title":"Gemma-4","repo":"c/d"}]}"#;
    assert_eq!(
        parse_scan(text).expect("parses").catalog,
        ["Qwen4-35B-A3B", "Gemma-4"]
    );
}

/// CA1: no `catalog`, a catalog of the wrong type, or malformed entries give an empty list and
/// the scan still parses (`builds` stays read-closed). The control proves the builds still read.
#[test]
fn ca1_a_missing_or_malformed_catalog_is_empty_and_never_fails_the_scan() {
    let control = parse_scan(SCAN_UNSLOTH).expect("parses");
    assert_eq!(control.builds.len(), 1, "control: the builds read");
    assert!(control.catalog.is_empty(), "absent: empty");
    for catalog in [
        r#""x""#,
        "7",
        "null",
        r#"{"title":"a"}"#,
        r#"[1,2]"#,
        r#"[{"repo":"a/b"}]"#,
        r#"[{"title":5}]"#,
        r#"[{"title":"ok"},{"title":5}]"#,
    ] {
        let text = format!(r#"{{"builds":[],"catalog":{catalog}}}"#);
        let answer = parse_scan(&text).unwrap_or_else(|_| panic!("{catalog}: the scan fails"));
        assert!(answer.catalog.is_empty(), "{catalog}: {:?}", answer.catalog);
    }
}

/// CA1: an entry whose title is empty or only blanks is dropped, the others kept in order.
#[test]
fn ca1_an_empty_or_blank_title_is_dropped_and_the_rest_kept() {
    let text =
        r#"{"builds":[],"catalog":[{"title":"A"},{"title":""},{"title":"  \t"},{"title":"B"}]}"#;
    assert_eq!(parse_scan(text).expect("parses").catalog, ["A", "B"]);
}
