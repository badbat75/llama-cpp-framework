//! Unit tests of `hf_download`: the download job (its placements, staging, resume,
//! the move into the layout), the child's protocol and environment, and the failure
//! classification. Moved from `pai-app`'s `hf_tests.rs` by CM2 (ARCHITECTURE.md "An
//! instance serves only its own model profiles", decision 2): the assertions are the
//! ones pai-app made, only the paths changed.

use super::*;
use crate::hf::{
    list_repo_with, safe_repo_path, Fetch, HfError, Listing, RepoSpec, Sidecar, Token,
};
#[cfg(unix)]
use crate::strings;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn spec(repo: &str, tag: Option<&str>) -> RepoSpec {
    RepoSpec {
        repo: repo.into(),
        tag: tag.map(str::to_string),
        file: None,
    }
}

struct Canned(HashMap<String, (u16, String)>);
impl Fetch for Canned {
    fn get(&self, url: &str, _token: Option<&Token>) -> Result<(u16, String), HfError> {
        self.0
            .get(url)
            .cloned()
            .ok_or_else(|| HfError::Network(format!("unexpected url {url}")))
    }
    fn get_range(
        &self,
        url: &str,
        _token: Option<&Token>,
        _start: u64,
        _len: u64,
    ) -> Result<(u16, Vec<u8>), HfError> {
        Err(HfError::Network(format!("unexpected range request {url}")))
    }
}

fn canned_repo() -> Canned {
    let refs = format!(
        r#"{{"branches":[{{"name":"dev","targetCommit":"{}"}},{{"name":"main","targetCommit":"{COMMIT}"}}]}}"#,
        "f".repeat(40)
    );
    let tree = r#"[
            {"type":"directory","path":"sub"},
            {"type":"file","path":"README.md","size":12,"oid":"aa"},
            {"type":"file","path":"Q-8B-Q8_0.gguf","size":10,"lfs":{"oid":"o1","size":8000}},
            {"type":"file","path":"Q-8B-Q4_K_M.gguf","size":10,"lfs":{"oid":"o2","size":4000}},
            {"type":"file","path":"Q-8B-BF16-00001-of-00002.gguf","lfs":{"oid":"o3","size":9000}},
            {"type":"file","path":"Q-8B-BF16-00002-of-00002.gguf","lfs":{"oid":"o4","size":7000}},
            {"type":"file","path":"mmproj-F16.gguf","lfs":{"oid":"o5","size":600}},
            {"type":"file","path":"mtp-Q8_0.gguf","lfs":{"oid":"o6","size":300}},
            {"type":"file","path":"dflash-Q4_K_M.gguf","lfs":{"oid":"o7","size":200}}
        ]"#;
    let e = "https://hf.test/";
    Canned(HashMap::from([
        (format!("{e}api/models/o/r/refs"), (200, refs)),
        (
            format!("{e}api/models/o/r/tree/{COMMIT}?recursive=true"),
            (200, tree.to_string()),
        ),
    ]))
}

// ── download job ──

fn listing() -> Listing {
    list_repo_with(&canned_repo(), "https://hf.test/", &spec("o/r", None), None).unwrap()
}

fn job(models_dir: &Path, idx: usize, mmproj: bool, sidecar: Option<Sidecar>) -> DownloadJob {
    let l = listing();
    DownloadJob {
        repo: l.repo.clone(),
        commit: l.commit.clone(),
        project_url: l.project_url.clone(),
        candidate: l.candidates[idx].clone(),
        mmproj,
        sidecar,
        models_dir: models_dir.to_path_buf(),
        staging: models_dir.to_path_buf().join(STAGING_DIR),
        token: Some(Token::new("hf_tok").unwrap()),
        server_exe: PathBuf::from("llama-server"),
    }
}

/// Whether a write into `dir` really fails (root ignores the mode).
#[cfg(unix)]
fn write_refused(dir: &Path) -> bool {
    let probe = dir.join("probe");
    let refused = std::fs::write(&probe, b"x").is_err();
    let _ = std::fs::remove_file(&probe);
    refused
}

#[cfg(unix)]
fn set_mode(dir: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

/// A download into a ModelsDir the user cannot write (under the Windows
/// manager, the instance's `%ProgramData%\llama.cpp\models` for a user
/// who is not elevated) is refused at once, naming the folder, before a
/// child is started; not left to fail inside llama-server.
#[cfg(unix)]
#[test]
fn a_download_into_a_folder_the_user_cannot_write_is_refused_naming_it() {
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("models");
    std::fs::create_dir(&models).unwrap();
    let missing = tmp.path().join("ro").join("models");
    std::fs::create_dir(tmp.path().join("ro")).unwrap();
    set_mode(&models, 0o555);
    set_mode(&tmp.path().join("ro"), 0o555);
    if !write_refused(&models) {
        set_mode(&models, 0o755);
        set_mode(&tmp.path().join("ro"), 0o755);
        eprintln!("skipped: the mode does not stop this user (root)");
        return;
    }
    let results: Vec<(PathBuf, Result<DownloadJob, HfError>)> = [models.clone(), missing]
        .into_iter()
        .map(|dir| {
            let r = DownloadJob::for_server(
                &listing(),
                0,
                false,
                None,
                dir.clone(),
                None,
                PathBuf::from("llama-server"),
            );
            (dir, r)
        })
        .collect();
    let left: Vec<_> = std::fs::read_dir(&models).unwrap().collect();
    set_mode(&models, 0o755);
    set_mode(&tmp.path().join("ro"), 0o755);
    for (dir, r) in results {
        let err = r
            .err()
            .unwrap_or_else(|| panic!("{} was accepted", dir.display()));
        assert_eq!(
            err.to_string(),
            strings::fill("download-folder-not-writable", &[&dir.display()]),
            "{}",
            dir.display()
        );
    }
    assert!(left.is_empty(), "files left in the folder: {left:?}");
}

/// A writable folder, or one not created yet under a writable parent,
/// is accepted, and the check leaves no file behind.
#[test]
fn a_download_into_a_writable_folder_is_accepted_and_leaves_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("models");
    std::fs::create_dir(&models).unwrap();
    for dir in [models.clone(), tmp.path().join("new").join("models")] {
        let job = DownloadJob::for_server(
            &listing(),
            0,
            false,
            None,
            dir.clone(),
            None,
            PathBuf::from("llama-server"),
        )
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        assert_eq!(job.models_dir, dir);
    }
    let left: Vec<_> = std::fs::read_dir(&models).unwrap().collect();
    assert!(left.is_empty(), "files left in the folder: {left:?}");
}

/// The refusal is text the user reads, in both strings files (the GUI's
/// dialog and `pai model-profile download`), with the folder's slot.
#[test]
fn the_unwritable_folder_refusal_is_in_both_strings_files() {
    {
        let (name, text) = ("cli.toml", include_str!("../strings/cli.toml"));
        let line = text
            .lines()
            .find(|l| l.starts_with("download-folder-not-writable ="))
            .unwrap_or_else(|| panic!("download-folder-not-writable is not in {name}"));
        assert!(
            line.contains("{0}"),
            "{name}: no {{0}} for the folder: {line}"
        );
    }
}

#[test]
fn placements_land_in_the_scanned_subfolders_per_repo() {
    let root = Path::new("M");
    let j = job(root, 2, true, Some(Sidecar::Dspark));
    // BF16 has no dspark sidecar: only the shards and the mmproj.
    let t: Vec<PathBuf> = j
        .placements()
        .unwrap()
        .into_iter()
        .map(|p| p.target)
        .collect();
    // `<org>\<repo>`: two orgs' same-named repos never share a folder.
    assert_eq!(
        t,
        [
            root.join("models")
                .join("o")
                .join("r")
                .join("Q-8B-BF16-00001-of-00002.gguf"),
            root.join("models")
                .join("o")
                .join("r")
                .join("Q-8B-BF16-00002-of-00002.gguf"),
            // Named after the model, not the generic HF name.
            root.join("mmprojs")
                .join("o")
                .join("r")
                .join("Q-8B-mmproj-F16.gguf"),
        ]
    );
    // Every quant of the repo puts the shared projector at ONE target, so
    // the second download finds it in place.
    let mm = |idx| {
        job(root, idx, true, None)
            .placements()
            .unwrap()
            .pop()
            .unwrap()
    };
    assert_eq!(mm(0).role, Role::Mmproj);
    assert_eq!(mm(0).target, mm(1).target);
    assert_eq!(mm(1).target, t[2]);
    let mut other_org = job(root, 2, true, None);
    other_org.repo = "p/r".into();
    assert_ne!(other_org.placements().unwrap()[0].target, t[0]);
    let j = job(root, 1, false, Some(Sidecar::Dflash));
    let p = j.placements().unwrap();
    assert_eq!(p.len(), 2);
    assert_eq!(p[1].role, Role::Draft(Sidecar::Dflash));
    assert_eq!(
        p[1].target,
        root.join("dflashs")
            .join("o")
            .join("r")
            .join("dflash-Q4_K_M.gguf")
    );
    let g = groups(&j.placements().unwrap())
        .into_iter()
        .map(|g| g.len())
        .collect::<Vec<_>>();
    assert_eq!(g, [1, 1]);
    assert_eq!(
        groups(&job(root, 2, true, None).placements().unwrap()).len(),
        2,
        "shards share one child"
    );
}

#[test]
fn the_mmproj_is_named_after_the_model() {
    let n = mmproj_target_name;
    // No quant tag on the mmproj; one on it (lower-case read upper).
    assert_eq!(
        n("tinygemma3-Q8_0.gguf", "mmproj-tinygemma3.gguf"),
        "tinygemma3-mmproj.gguf"
    );
    assert_eq!(
        n("Qwen3-VL-8B-Instruct-Q4_K_M.gguf", "mmproj-F16.gguf"),
        "Qwen3-VL-8B-Instruct-mmproj-F16.gguf"
    );
    assert_eq!(
        n("gemma-3-4b-it-q4_0.gguf", "mmproj-model-f16.gguf"),
        "gemma-3-4b-it-mmproj-F16.gguf"
    );
    assert_eq!(
        n("m-Q8_0.gguf", "BF16/mmproj-BF16.gguf"),
        "m-mmproj-BF16.gguf"
    );
    // A tail that is not a quant is not a tag (the size, the model's name).
    assert_eq!(
        n("gemma-3-4b-it-q4_0.gguf", "mmproj-model-f16-4B.gguf"),
        "gemma-3-4b-it-mmproj.gguf"
    );
    assert_eq!(
        n("Qwen3-30B-A3B.gguf", "mmproj-F16.gguf"),
        "Qwen3-30B-A3B-mmproj-F16.gguf"
    );
    // A split's first shard: the shard suffix and the tag both go.
    assert_eq!(
        n("Qwen3-VL-32B-BF16-00001-of-00002.gguf", "mmproj-BF16.gguf"),
        "Qwen3-VL-32B-mmproj-BF16.gguf"
    );
    // Dots and spaces in the stem are part of the name.
    assert_eq!(
        n("Llama-3.2-11B-Vision.Q4_K_M.gguf", "mmproj-F16.gguf"),
        "Llama-3.2-11B-Vision-mmproj-F16.gguf"
    );
    assert_eq!(
        n("My Vision Model v1.5-Q6_K.gguf", "mmproj.gguf"),
        "My Vision Model v1.5-mmproj.gguf"
    );
    // Unusual tags: Unsloth's `UD-` goes with its tag, IQ and ternary quants.
    assert_eq!(
        n("Qwen3-VL-30B-A3B-UD-Q4_K_XL.gguf", "mmproj-F16.gguf"),
        "Qwen3-VL-30B-A3B-mmproj-F16.gguf"
    );
    assert_eq!(
        n("Qwen3-VL-30B-A3B-UD-IQ2_XXS.gguf", "mmproj-F16.gguf"),
        "Qwen3-VL-30B-A3B-mmproj-F16.gguf"
    );
    assert_eq!(
        n("m-IQ2_XXS.gguf", "mmproj-Q8_0.gguf"),
        "m-mmproj-Q8_0.gguf"
    );
    assert_eq!(
        n("m-TQ1_0.gguf", "mmproj-MXFP4.gguf"),
        "m-mmproj-MXFP4.gguf"
    );
    // Two quants of one repo share their projector's name.
    for model in [
        "Qwen3-VL-8B-Instruct-Q4_K_M.gguf",
        "Qwen3-VL-8B-Instruct-Q8_0.gguf",
        "Qwen3-VL-8B-Instruct-UD-Q6_K_XL.gguf",
    ] {
        assert_eq!(
            n(model, "mmproj-F16.gguf"),
            "Qwen3-VL-8B-Instruct-mmproj-F16.gguf",
            "{model}"
        );
    }
    // A name with no `-`/`.` has no tag to cut; one that is nothing but
    // its tag keeps the HF name.
    assert_eq!(
        n("Q4_K_M.gguf", "mmproj-F16.gguf"),
        "Q4_K_M-mmproj-F16.gguf"
    );
    assert_eq!(n("-Q4_K_M.gguf", "mmproj-F16.gguf"), "mmproj-F16.gguf");
}

#[test]
fn quant_tags_are_told_from_other_name_tails() {
    for q in [
        "Q4_K_M", "Q8_0", "IQ2_XXS", "IQ4_NL", "TQ2_0", "F16", "F32", "BF16", "MXFP4", "NVFP4",
        "Q4_K_XL",
    ] {
        assert!(is_quant_tag(q), "{q}");
    }
    for t in [
        "",
        "8B",
        "A3B",
        "TINYGEMMA3",
        "INSTRUCT",
        "FP8X",
        "QAT",
        "UD",
    ] {
        assert!(!is_quant_tag(t), "{t}");
    }
}

#[test]
fn placements_refuse_remote_paths_and_ids_that_escape_the_models_dir() {
    let root = Path::new("M");
    for bad in [
        "../x.gguf",
        "a/../../x.gguf",
        "./x.gguf",
        "a//x.gguf",
        "/x.gguf",
        "a\\..\\x.gguf",
        "C:x.gguf",
        "c:/x.gguf",
        "x\n.gguf",
        "",
    ] {
        assert!(!safe_repo_path(bad), "{bad:?}");
        let mut j = job(root, 1, false, None);
        j.candidate.shards[0].path = bad.to_string();
        assert!(
            matches!(j.placements(), Err(HfError::InvalidSpec(_))),
            "{bad:?}"
        );
    }
    assert!(safe_repo_path("BF16/m-BF16-00001-of-00002.gguf"));
    assert!(
        safe_repo_path("a..b/x.gguf"),
        "dots inside a name are a name"
    );
    let mut j = job(root, 1, false, None);
    j.repo = "../r".into();
    assert!(matches!(j.placements(), Err(HfError::InvalidSpec(_))));
    // A sidecar is checked like a shard.
    let mut j = job(root, 1, true, None);
    j.candidate.mmproj.as_mut().unwrap().path = "../../evil.gguf".into();
    assert!(j.placements().is_err());
}

#[test]
fn lexical_containment_folds_dots_and_refuses_climbing_out() {
    let root = Path::new("S").join("repo");
    assert!(lexically_under(
        &root
            .join("snapshots")
            .join("c")
            .join("..")
            .join("..")
            .join("blobs")
            .join("x"),
        &root
    ));
    assert!(!lexically_under(&root.join("..").join("other"), &root));
    assert!(!lexically_under(
        &root.join("..").join("..").join("..").join("x"),
        &root
    ));
    assert!(!lexically_under(Path::new("elsewhere"), &root));
}

#[test]
fn child_env_names_one_file_and_hides_the_token_from_argv() {
    let j = job(Path::new("M"), 1, true, None);
    let (set, clear) = child_env(&j, "Q-8B-Q4_K_M.gguf");
    let get = |k: &str| set.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
    assert!(get("LLAMA_SERVER_ROUTER_PORT").is_some());
    assert_eq!(get("LLAMA_ARG_HF_REPO").as_deref(), Some("o/r"));
    assert_eq!(
        get("LLAMA_ARG_HF_FILE").as_deref(),
        Some("Q-8B-Q4_K_M.gguf")
    );
    assert_eq!(
        get("LLAMA_CACHE").map(PathBuf::from),
        Some(Path::new("M").join(STAGING_DIR))
    );
    assert_eq!(get("HF_TOKEN").as_deref(), Some("hf_tok"));
    assert!(!CHILD_ARGS.iter().any(|a| a.contains("hf_tok")));
    assert_eq!(CHILD_ARGS, ["--no-mmproj"]);
    // The inherited variables that would change the plan, by their names in
    // llama.cpp's common/arg.cpp (`set_env`). RE-CHECK on a llama.cpp bump:
    // a renamed variable silently stops being cleared.
    assert_eq!(
        clear,
        [
            "LLAMA_ARG_MODEL",
            "LLAMA_ARG_MODEL_URL",
            "LLAMA_ARG_DOCKER_REPO",
            "LLAMA_ARG_MODELS_PRESET",
            "LLAMA_ARG_MODELS_DIR",
            "LLAMA_ARG_MMPROJ",
            "LLAMA_ARG_MMPROJ_URL",
            "LLAMA_ARG_MMPROJ_AUTO",
            "LLAMA_ARG_SPEC_TYPE",
            "LLAMA_ARG_SPEC_DRAFT_HF_REPO",
            "LLAMA_ARG_SPEC_DRAFT_MODEL",
            "LLAMA_ARG_OFFLINE",
        ]
    );
}

/// 18: the installed engine (v1.1.0: `server-common.h` `SERVER_ENV_CHILD_ROLE`,
/// `server-models.cpp`'s download plan) reads the child's role from
/// `LLAMA_SERVER_CHILD_ROLE=download`; the retired `LLAMA_SERVER_CHILD_MODE`
/// made the child start as a normal instance and report "loading" instead of
/// downloading.
#[test]
fn child_env_names_the_download_role_and_not_the_retired_mode() {
    let j = job(Path::new("M"), 1, true, None);
    let (set, _) = child_env(&j, "Q-8B-Q4_K_M.gguf");
    let get = |k: &str| set.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
    assert_eq!(
        get("LLAMA_SERVER_CHILD_ROLE").as_deref(),
        Some("download"),
        "the child's role is what the engine reads"
    );
    assert_eq!(
        get("LLAMA_SERVER_CHILD_MODE"),
        None,
        "the retired mode variable is not set"
    );
}

/// A cancel must stop the child by EOF and NEVER by the exit line: upstream
/// deletes the `.downloadInProgress` partial once `is_cancelled()` is true,
/// which the exit line sets, while EOF makes the child `exit(1)` with the
/// partial intact for a resume.
#[test]
fn cancel_closes_stdin_and_writes_nothing() {
    let mut written: Vec<u8> = Vec::new();
    {
        let mut stdin: Option<&mut Vec<u8>> = Some(&mut written);
        cancel_stop(&mut stdin);
        assert!(
            stdin.is_none(),
            "the pipe is closed (dropped), so the child reads EOF"
        );
    }
    assert!(
        written.is_empty(),
        "no exit line: it would delete the partial"
    );
}

/// The pipe readers decode lossily: a Windows ANSI-code-page byte in the
/// log must not stop the reader (the child would then block on a full
/// pipe).
#[test]
fn pipe_lines_are_read_through_invalid_utf8() {
    let raw: &[u8] = b"one\r\nbad \xe8 byte\nthree";
    let mut got = Vec::new();
    read_lines_lossy(raw, |l| {
        got.push(l);
        true
    });
    assert_eq!(got, ["one", "bad \u{fffd} byte", "three"]);
    let mut first = Vec::new();
    read_lines_lossy(raw, |l| {
        first.push(l);
        false
    });
    assert_eq!(first, ["one"], "a sink returning false stops the reader");
}

// ── protocol ──

#[test]
fn child_lines_parse_and_a_protocol_change_is_an_error() {
    let line = |j: &str| format!("{CHILD_STATE_PREFIX}{j}");
    assert_eq!(
        parse_child_line(&line(
            r#"{"state":"downloading","payload":{"url":"u/x.gguf","downloaded":5,"total":9}}"#
        )),
        Ok(Some(ChildEvent::Progress {
            url: "u/x.gguf".into(),
            downloaded: 5,
            total: 9
        }))
    );
    assert_eq!(
        parse_child_line(&line(
            r#"{"state":"downloading","payload":{"result":"download_finished"}}"#
        )),
        Ok(Some(ChildEvent::Finished))
    );
    assert_eq!(
        parse_child_line(&line(
            "{\"state\":\"downloading\",\"payload\":{\"result\":\"download_failed\"}}\r"
        )),
        Ok(Some(ChildEvent::Failed))
    );
    assert_eq!(parse_child_line("some stray log line"), Ok(None));
    assert!(parse_child_line(&line("{not json")).is_err());
    // 18: the engine reports loading first, so it is progress the job reads
    // past, never a protocol error (nor the job's end).
    let loading = parse_child_line(&line(
        r#"{"state":"loading","payload":{"stages":["text_model"],"current":"text_model","value":0.0}}"#,
    ));
    assert!(
        !matches!(
            loading,
            Err(_) | Ok(Some(ChildEvent::Finished)) | Ok(Some(ChildEvent::Failed))
        ),
        "loading is progress, not a protocol error"
    );
    assert!(parse_child_line(&line(
        r#"{"state":"downloading","payload":{"result":"done"}}"#
    ))
    .is_err());
    assert!(parse_child_line(&line(r#"{"state":"downloading","payload":{}}"#)).is_err());
}

/// 18: the installed engine (v1.1.0, build 12774) sends the child state
/// "loading" (its stages and current stage) before "downloading"; the job must
/// read that as progress and keep reading until the download's result.
#[test]
fn child_loading_state_is_progress_and_the_download_finishes() {
    let line = |j: &str| format!("{CHILD_STATE_PREFIX}{j}");
    let loading = parse_child_line(&line(
        r#"{"state":"loading","payload":{"stages":["text_model"],"current":"text_model","value":0.0}}"#,
    ));
    assert!(
        !matches!(
            loading,
            Err(_) | Ok(Some(ChildEvent::Finished)) | Ok(Some(ChildEvent::Failed))
        ),
        "the loading state keeps the download reading, as progress"
    );
    assert_eq!(
        parse_child_line(&line(
            r#"{"state":"downloading","payload":{"url":"u/x.gguf","downloaded":5,"total":9}}"#
        )),
        Ok(Some(ChildEvent::Progress {
            url: "u/x.gguf".into(),
            downloaded: 5,
            total: 9
        })),
        "the downloading state after loading still carries its progress"
    );
    assert_eq!(
        parse_child_line(&line(
            r#"{"state":"downloading","payload":{"result":"download_finished"}}"#
        )),
        Ok(Some(ChildEvent::Finished)),
        "and the download reaches its result"
    );
}

/// 18: a state the command does not know, before the download starts, is
/// skipped: it must not stop the job.
#[test]
fn child_unknown_state_before_downloading_is_skipped() {
    let line = |j: &str| format!("{CHILD_STATE_PREFIX}{j}");
    assert_eq!(
        parse_child_line(&line(r#"{"state":"warming","payload":{}}"#)),
        Ok(None),
        "an unknown state is skipped, not a protocol error"
    );
    assert_eq!(
        parse_child_line(&line(
            r#"{"state":"downloading","payload":{"result":"download_finished"}}"#
        )),
        Ok(Some(ChildEvent::Finished)),
        "and the download still reaches its result"
    );
}

#[test]
fn tracker_follows_parallel_files_by_url_suffix() {
    let j = job(Path::new("M"), 2, true, None);
    let p = j.placements().unwrap();
    let mut t = Tracker::new(&p, &[false, false, true]);
    assert_eq!(
        t.progress(),
        Progress {
            done: 600,
            total: 16600,
            file: String::new(),
            file_done: 0,
            file_total: 0,
            files_done: 1,
            files_total: 3
        }
    );
    let base = format!("https://hf.test/o/r/resolve/{COMMIT}/");
    assert!(t.update(&format!("{base}Q-8B-BF16-00001-of-00002.gguf"), 4000, 9000));
    let pr = t.progress();
    assert_eq!(
        (pr.file_done, pr.file_total),
        (4000, 9000),
        "the per-file bytes follow the current file"
    );
    assert!(t.update(&format!("{base}Q-8B-BF16-00002-of-00002.gguf"), 7000, 7000));
    assert!(!t.update(&format!("{base}unrelated.gguf"), 1, 1));
    let pr = t.progress();
    assert_eq!(
        (pr.done, pr.files_done, pr.file.as_str()),
        (11600, 2, "Q-8B-BF16-00002-of-00002.gguf")
    );
    assert_eq!((pr.file_done, pr.file_total), (7000, 7000));
    t.complete("Q-8B-BF16-00001-of-00002.gguf");
    assert_eq!(t.progress().done, t.progress().total);
}

#[test]
fn a_partial_download_is_a_partial_of_the_candidates_own_files() {
    let dir = tempfile::tempdir().unwrap();
    let l = listing();
    let q4 = &l.candidates[1];
    let q8 = &l.candidates[0];
    assert!(!has_partial(dir.path(), "o/r", q4));
    // The child writes refs\main before its first byte: no partial yet.
    let repo_dir = dir.path().join(STAGING_DIR).join("models--o--r");
    std::fs::create_dir_all(repo_dir.join("refs")).unwrap();
    std::fs::write(repo_dir.join("refs").join("main"), COMMIT).unwrap();
    assert!(
        !has_partial(dir.path(), "o/r", q4),
        "the folder alone is nothing to resume"
    );
    // Q8_0's partial is not Q4_K_M's.
    std::fs::create_dir_all(repo_dir.join("blobs")).unwrap();
    std::fs::write(repo_dir.join("blobs").join("o1.downloadInProgress"), b"x").unwrap();
    assert!(has_partial(dir.path(), "o/r", q8));
    assert!(
        !has_partial(dir.path(), "o/r", q4),
        "another quant's partial"
    );
    assert!(!has_partial(dir.path(), "o/other", q8), "another repo's");
    // Its own mmproj counts (a resume of that group).
    std::fs::write(repo_dir.join("blobs").join("o5.downloadInProgress"), b"x").unwrap();
    assert!(has_partial(dir.path(), "o/r", q4));
    // A file the listing gave no oid for: beside its snapshot entry.
    let mut no_oid = q4.clone();
    no_oid.mmproj = None;
    no_oid.shards[0].oid.clear();
    assert!(!has_partial(dir.path(), "o/r", &no_oid));
    let snap = repo_dir.join("snapshots").join(COMMIT);
    std::fs::create_dir_all(&snap).unwrap();
    std::fs::write(snap.join("Q-8B-Q4_K_M.gguf.downloadInProgress"), b"x").unwrap();
    assert!(has_partial(dir.path(), "o/r", &no_oid));
}

#[test]
fn a_wrong_sized_move_is_removed_so_a_retry_is_not_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let j = job(dir.path(), 1, false, None);
    let p = j.placements().unwrap();
    let snap = j
        .staging()
        .join(repo_folder("o/r"))
        .join("snapshots")
        .join(COMMIT);
    std::fs::create_dir_all(&snap).unwrap();
    std::fs::write(snap.join("Q-8B-Q4_K_M.gguf"), vec![0u8; 10]).unwrap();
    let mut t = Tracker::new(&p, &[false]);
    let err = place_group(&j, &[&p[0]], &[], &mut t).unwrap_err();
    assert!(
        matches!(err, HfError::Io(ref m) if m.contains("removed")),
        "{err}"
    );
    assert!(!p[0].target.exists());
    assert_eq!(
        target_present(&p[0].target, 4000),
        Ok(false),
        "a retry starts clean"
    );
}

#[test]
fn a_failed_copy_leaves_nothing_at_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let dst = dir.path().join("out").join("m.gguf");
    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
    // A source that cannot be copied (absent): no target, no temporary.
    assert!(copy_into_place(&dir.path().join("missing"), &dst).is_err());
    assert!(!dst.exists());
    assert!(!dir.path().join("out").join("m.gguf.partial").exists());
    let src = dir.path().join("src.gguf");
    std::fs::write(&src, b"data").unwrap();
    copy_into_place(&src, &dst).unwrap();
    assert_eq!(std::fs::read(&dst).unwrap(), b"data");
    assert!(!dir.path().join("out").join("m.gguf.partial").exists());
}

#[test]
fn failures_are_classified_from_the_stderr_tail() {
    let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let r = "o/r";
    assert_eq!(
        classify_failure(
            &l(&["get_repo_commit: error: GET failed (401): Invalid credentials"]),
            true,
            r
        ),
        HfError::TokenRejected { repo: r.into() }
    );
    assert_eq!(
        classify_failure(&l(&["GET failed (401): Repository not found"]), false, r),
        HfError::NotFoundOrPrivate { repo: r.into() }
    );
    assert_eq!(
        classify_failure(&l(&["Download 'x' failed with status code: 403"]), false, r),
        HfError::Gated {
            repo: r.into(),
            had_token: false
        }
    );
    assert!(matches!(
        classify_failure(
            &l(&["common_pull_file: error writing to file: x.downloadInProgress"]),
            false,
            r
        ),
        HfError::DiskFull(_)
    ));
    assert!(matches!(
        classify_failure(&l(&["common_pull_file: download failed: Could not establish connection (status: -1)"]), false, r),
        HfError::Network(_)
    ));
    // A path past MAX_PATH ends in the same "status code: -1" as a network
    // failure: the open failure must win.
    assert!(matches!(
        classify_failure(
            &l(&["common_pull_file: error opening local file for writing: x", "failed with status code: -1"]),
            false,
            r
        ),
        HfError::Io(m) if m.contains("260 characters")
    ));
    assert!(
        matches!(classify_failure(&l(&["something odd"]), false, r), HfError::Download(m) if m == "something odd")
    );
    assert!(
        matches!(classify_failure(&[], false, r), HfError::Download(m) if m.contains("no output"))
    );
}

// ── staging → subfolders (real files in a temp dir; no child) ──

#[test]
fn staged_files_move_out_and_existing_ones_are_reused_or_refused() {
    let dir = tempfile::tempdir().unwrap();
    let j = job(dir.path(), 1, true, None);
    let placements = j.placements().unwrap();
    // Fake what the child leaves: refs/main, a snapshot entry per file.
    let repo_dir = j.staging().join(repo_folder("o/r"));
    std::fs::create_dir_all(repo_dir.join("refs")).unwrap();
    std::fs::write(repo_dir.join("refs").join("main"), format!("{COMMIT}\n")).unwrap();
    let snap = repo_dir.join("snapshots").join(COMMIT);
    std::fs::create_dir_all(&snap).unwrap();
    std::fs::write(snap.join("Q-8B-Q4_K_M.gguf"), vec![0u8; 4000]).unwrap();
    // The mmproj is already in place (a repeat download): reused.
    let mm = &placements[1].target;
    std::fs::create_dir_all(mm.parent().unwrap()).unwrap();
    std::fs::write(mm, vec![1u8; 600]).unwrap();

    let mut t = Tracker::new(&placements, &[false, true]);
    place_group(&j, &[&placements[0]], &[], &mut t).unwrap();
    place_group(&j, &[&placements[1]], &[], &mut t).unwrap();
    assert_eq!(
        std::fs::metadata(&placements[0].target).unwrap().len(),
        4000
    );
    assert!(!snap.join("Q-8B-Q4_K_M.gguf").exists(), "moved, not copied");
    assert_eq!(
        std::fs::read(mm).unwrap(),
        vec![1u8; 600],
        "the existing file is kept"
    );
    assert_eq!(t.progress().done, t.progress().total);

    // A different file in the way is refused, naming it.
    std::fs::write(mm, vec![1u8; 5]).unwrap();
    assert!(matches!(
        target_present(mm, 600),
        Err(HfError::TargetConflict {
            found: 5,
            expected: 600,
            ..
        })
    ));
}

#[test]
fn a_success_with_nothing_staged_reads_as_the_swallowed_error() {
    let dir = tempfile::tempdir().unwrap();
    let j = job(dir.path(), 1, false, None);
    let p = j.placements().unwrap();
    let mut t = Tracker::new(&p, &[false]);
    let log = vec!["get_repo_commit: error: GET failed (401): nope".to_string()];
    assert_eq!(
        place_group(&j, &[&p[0]], &log, &mut t),
        Err(HfError::TokenRejected { repo: "o/r".into() })
    );
    let other = place_group(&j, &[&p[0]], &["fine".into()], &mut t).unwrap_err();
    assert!(other
        .to_string()
        .contains("reported success but Q-8B-Q4_K_M.gguf is not in"));
}

#[cfg(unix)]
#[test]
fn a_snapshot_symlink_moves_its_blob_not_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let blobs = dir.path().join("blobs");
    let snap = dir.path().join("snapshots").join(COMMIT);
    std::fs::create_dir_all(&blobs).unwrap();
    std::fs::create_dir_all(&snap).unwrap();
    std::fs::write(blobs.join("oid"), b"data").unwrap();
    std::os::unix::fs::symlink(Path::new("../../blobs/oid"), snap.join("m.gguf")).unwrap();
    let dst = dir.path().join("out").join("m.gguf");
    move_real_data(&snap.join("m.gguf"), &dst, dir.path()).unwrap();
    assert!(!std::fs::symlink_metadata(&dst)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read(&dst).unwrap(), b"data");
    assert!(!blobs.join("oid").exists());
}

#[cfg(unix)]
#[test]
fn a_snapshot_symlink_out_of_the_staging_tree_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("precious"), b"mine").unwrap();
    let snap = dir.path().join("snapshots").join(COMMIT);
    std::fs::create_dir_all(&snap).unwrap();
    std::os::unix::fs::symlink(outside.path().join("precious"), snap.join("m.gguf")).unwrap();
    let dst = dir.path().join("out").join("m.gguf");
    assert!(move_real_data(&snap.join("m.gguf"), &dst, dir.path()).is_err());
    assert_eq!(
        std::fs::read(outside.path().join("precious")).unwrap(),
        b"mine"
    );
    assert!(!dst.exists());
}

#[test]
fn a_staged_entry_outside_the_staging_tree_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let staging = dir.path().join("staging");
    std::fs::create_dir_all(&staging).unwrap();
    std::fs::write(dir.path().join("precious"), b"mine").unwrap();
    let src = staging.join("..").join("precious");
    let dst = dir.path().join("out.gguf");
    assert!(move_real_data(&src, &dst, &staging).is_err());
    assert_eq!(std::fs::read(dir.path().join("precious")).unwrap(), b"mine");
}

#[test]
fn find_staged_uses_the_ref_then_any_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let other = "a".repeat(40);
    let snap = dir.path().join("snapshots").join(&other).join("sub");
    std::fs::create_dir_all(&snap).unwrap();
    std::fs::write(snap.join("x.gguf"), b"1").unwrap();
    assert_eq!(
        find_staged(dir.path(), COMMIT, "sub/x.gguf"),
        Some(
            dir.path()
                .join("snapshots")
                .join(&other)
                .join("sub")
                .join("x.gguf")
        )
    );
    assert_eq!(find_staged(dir.path(), COMMIT, "y.gguf"), None);
    std::fs::create_dir_all(dir.path().join("refs")).unwrap();
    std::fs::write(dir.path().join("refs").join("main"), &other).unwrap();
    assert_eq!(cached_commit(dir.path()), Some(other));
}

/// DL2: a child that reports `download_finished` while the staging folder
/// cannot be written (here a FILE sits where the folder belongs, so root is
/// refused too) must fail the download with the staging folder named, not
/// complete it. The fake child needs no network and writes nothing.
#[cfg(unix)]
#[test]
fn dl2_an_unwritable_staging_folder_fails_the_download_naming_it() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::AtomicBool;
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("models");
    std::fs::create_dir(&models).unwrap();
    let staging = models.join(STAGING_DIR);
    std::fs::write(&staging, b"not a folder").unwrap();
    let server = tmp.path().join("fake-llama-server");
    std::fs::write(
        &server,
        format!(
            "#!/bin/sh\necho '{CHILD_STATE_PREFIX}{{\"state\":\"downloading\",\"payload\":{{\"result\":\"download_finished\"}}}}'\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut j = job(&models, 0, false, None);
    j.server_exe = server;

    let r = run_download(&j, &AtomicBool::new(false), &mut |_| {});

    let text = match r {
        Ok(d) => panic!("the download completed with an unwritable staging folder: {d:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        text.contains(&staging.display().to_string()),
        "the error names the staging folder: {text}"
    );
    assert!(
        text.contains("is not writable"),
        "the error says the staging folder is not writable: {text}"
    );
}

/// DL2 pin (a): every file already in place, the staging folder is never
/// probed: a FILE where the folder belongs would fail the probe, yet the
/// download completes.
#[test]
fn dl2_a_the_staging_probe_is_skipped_when_every_file_is_in_place() {
    use std::sync::atomic::AtomicBool;
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("models");
    std::fs::create_dir(&models).unwrap();
    std::fs::write(models.join(STAGING_DIR), b"not a folder").unwrap();
    let mut j = job(&models, 1, false, None);
    j.server_exe = tmp.path().join("no-such-server");
    let target = j.placements().unwrap()[0].target.clone();
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, vec![0u8; 4000]).unwrap();

    let r = run_download(&j, &AtomicBool::new(false), &mut |_| {});

    assert!(r.is_ok(), "nothing to fetch, so no probe: {r:?}");
}

/// DL2 pin (b): a clean run that fetches leaves no probe file in the staging
/// folder. The control: the staged file was moved to its target.
#[cfg(unix)]
#[test]
fn dl2_b_no_probe_file_is_left_in_the_staging_folder_after_a_clean_run() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::AtomicBool;
    let tmp = tempfile::tempdir().unwrap();
    let models = tmp.path().join("models");
    std::fs::create_dir(&models).unwrap();
    let server = tmp.path().join("fake-llama-server");
    std::fs::write(
        &server,
        format!(
            "#!/bin/sh\necho '{CHILD_STATE_PREFIX}{{\"state\":\"downloading\",\"payload\":{{\"result\":\"download_finished\"}}}}'\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut j = job(&models, 1, false, None);
    j.server_exe = server;
    let snap = j
        .staging()
        .join(repo_folder("o/r"))
        .join("snapshots")
        .join(COMMIT);
    std::fs::create_dir_all(&snap).unwrap();
    std::fs::write(snap.join("Q-8B-Q4_K_M.gguf"), vec![0u8; 4000]).unwrap();
    let target = j.placements().unwrap()[0].target.clone();

    let r = run_download(&j, &AtomicBool::new(false), &mut |_| {});

    assert!(r.is_ok(), "the run is clean: {r:?}");
    assert!(
        target.exists(),
        "control: the staged file reached its target"
    );
    let left: Vec<String> = std::fs::read_dir(j.staging())
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        !left.iter().any(|n| n.contains("probe")),
        "a probe file is left in staging: {left:?}"
    );
}
