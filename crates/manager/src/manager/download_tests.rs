//! CM3 (ARCHITECTURE.md "An instance serves only its own model profiles", slice
//! CM3): the pure parts of a download's job. The profile a placement becomes,
//! the path check before a profile names a file, the origin row, and the text
//! of the child's spawn (the instance account's ids, as DW2 pins them).
//!
//! No test here reaches `paths::`: every path is a temp dir the test names.

use super::*;
use pai_core::hf::Sidecar;
use pai_core::ini::section_keys;
use std::collections::BTreeSet;
use std::path::PathBuf;

const REPO: &str = "ggml-org/Qwen4-35B-A3B-GGUF";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const MODEL_REL: &str = "models/ggml-org/Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-Q8_0.gguf";

/// The production text of this file: everything before its test module.
#[cfg(unix)]
fn production_text() -> &'static str {
    include_str!("download.rs")
        .split("#[cfg(test)]")
        .next()
        .expect("split yields one part")
}

/// A placement under `models`: the model, a projector when `mmproj`, a drafter
/// of kind `draft` in its own subfolder.
fn placed(models: &Path, mmproj: bool, draft: Option<Sidecar>) -> Downloaded {
    let draft_dir = match draft {
        Some(Sidecar::Mtp) => "mtps",
        Some(Sidecar::Dflash) | Some(Sidecar::Dspark) => "dflashs",
        None => "mtps",
    };
    Downloaded {
        repo: REPO.into(),
        project_url: String::new(),
        model: models.join(MODEL_REL),
        mmproj: mmproj.then(|| {
            models.join("mmprojs/ggml-org/Qwen4-35B-A3B-GGUF/mmproj-Qwen4-35B-A3B-Q8_0.gguf")
        }),
        draft: draft.map(|s| {
            (
                s,
                models.join(format!(
                    "{draft_dir}/ggml-org/Qwen4-35B-A3B-GGUF/drafter-Q8_0.gguf"
                )),
            )
        }),
    }
}

/// The keys of a profile's values.
fn keys(values: &[(String, String)]) -> BTreeSet<String> {
    values.iter().map(|(k, _)| k.clone()).collect()
}

/// The value of `key` in `values`, if any.
fn value<'a>(values: &'a [(String, String)], key: &str) -> Option<&'a str> {
    values
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// A regular file at `path`, its parent folders made.
fn file_at(path: &Path) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(path, "gguf").expect("write");
}

// ── Failure paths first: the path check ──────────────────────────────────────

#[test]
fn cm3_a_placed_path_outside_the_subfolders_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("ModelsDir");
    // A real file, but at ModelsDir's root: not in any of the four subfolders.
    let stray = models.join("Qwen4-35B-A3B-Q8_0.gguf");
    file_at(&stray);
    let d = Downloaded {
        model: stray,
        ..placed(&models, false, None)
    };
    assert!(
        check_placed(&d, &models).is_err(),
        "CM3: a file directly under ModelsDir is not a placed file"
    );
}

#[test]
fn cm3_a_placed_path_that_is_missing_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("ModelsDir");
    let d = placed(&models, false, None);
    assert!(
        check_placed(&d, &models).is_err(),
        "CM3: a path the job reports that is not on disk names nothing"
    );
}

#[test]
#[cfg(unix)]
fn cm3_a_placed_path_that_is_a_link_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("ModelsDir");
    let outside = dir.path().join("elsewhere.gguf");
    file_at(&outside);
    let d = placed(&models, false, None);
    std::fs::create_dir_all(d.model.parent().expect("parent")).expect("mkdir");
    std::os::unix::fs::symlink(&outside, &d.model).expect("symlink");
    assert!(
        check_placed(&d, &models).is_err(),
        "CM3: a link at a placed path is refused, its target is not read"
    );
}

// ── The check's acceptance (green by the stub: a day-one guard) ──────────────

#[test]
fn cm3_a_regular_file_in_each_subfolder_is_accepted() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("ModelsDir");
    let d = placed(&models, true, Some(Sidecar::Mtp));
    file_at(&d.model);
    file_at(d.mmproj.as_ref().expect("a projector"));
    file_at(&d.draft.as_ref().expect("a drafter").1);
    assert!(
        check_placed(&d, &models).is_ok(),
        "CM3: regular files under the four subfolders are placed files"
    );
}

// ── The profile a placement becomes (decision 4) ─────────────────────────────

#[test]
fn cm3_profile_of_a_model_only_download_names_the_model_and_nothing_else() {
    let models = PathBuf::from("/ModelsDir");
    let values = profile_values(&placed(&models, false, None));
    let expected: BTreeSet<String> = ["model".to_string()].into_iter().collect();
    assert_eq!(keys(&values), expected, "CM3: only `model` is written");
    assert_eq!(
        value(&values, "model"),
        Some(models.join(MODEL_REL).display().to_string().as_str()),
        "CM3: `model` names the placed first shard by its absolute path"
    );
}

#[test]
fn cm3_profile_of_a_download_with_a_projector_names_the_mmproj() {
    let models = PathBuf::from("/ModelsDir");
    let d = placed(&models, true, None);
    let values = profile_values(&d);
    assert_eq!(
        value(&values, "mmproj"),
        d.mmproj
            .as_ref()
            .map(|p| p.display().to_string())
            .as_deref(),
        "CM3: `mmproj` names the placed projector"
    );
    assert!(
        value(&values, "model-draft").is_none() && value(&values, "spec-type").is_none(),
        "CM3: no drafter key without a drafter"
    );
}

#[test]
fn cm3_profile_of_a_download_with_a_drafter_names_it_and_its_spec_type() {
    let models = PathBuf::from("/ModelsDir");
    for (kind, spec) in [
        (Sidecar::Mtp, "draft-mtp"),
        (Sidecar::Dflash, "draft-dflash"),
        (Sidecar::Dspark, "draft-dspark"),
    ] {
        let d = placed(&models, false, Some(kind));
        let values = profile_values(&d);
        let drafter = d.draft.as_ref().expect("a drafter").1.display().to_string();
        assert_eq!(
            value(&values, "model-draft"),
            Some(drafter.as_str()),
            "CM3: `model-draft` names the placed drafter ({spec})"
        );
        assert_eq!(
            value(&values, "spec-type"),
            Some(spec),
            "CM3: `spec-type` follows the drafter kind, as `-hf` sets it"
        );
    }
}

#[test]
fn cm3_profile_of_a_download_never_carries_a_download_key() {
    let models = PathBuf::from("/ModelsDir");
    let values = profile_values(&placed(&models, true, Some(Sidecar::Mtp)));
    for banned in [
        "hf-repo",
        "hf-file",
        "hf-repo-draft",
        "model-url",
        "mmproj-url",
    ] {
        assert!(
            !keys(&values).contains(banned),
            "CM3: a profile written from a download never names `{banned}`"
        );
    }
}

// ── The origin row (decision 5) ──────────────────────────────────────────────

#[test]
fn cm3_origin_row_is_keyed_by_the_placed_file_and_names_repo_tag_and_commit() {
    let text = origin_section(MODEL_REL, REPO, "Q8_0", COMMIT, &[]);
    let row = section_keys(&text, MODEL_REL);
    let got: BTreeSet<String> = row.iter().map(|(k, _)| k.clone()).collect();
    for key in ["repo", "tag", "commit"] {
        assert!(got.contains(key), "CM3: the origin row holds `{key}`");
    }
    let of = |key: &str| {
        row.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    assert_eq!(of("repo"), REPO, "CM3: the origin row names the repository");
    assert_eq!(of("tag"), "Q8_0", "CM3: the origin row names the tag");
    assert_eq!(of("commit"), COMMIT, "CM3: the origin row names the commit");
}

#[test]
fn cm3_origin_row_lists_the_sidecars_the_job_fetched() {
    let text = origin_section(MODEL_REL, REPO, "Q8_0", COMMIT, &["mtp".to_string()]);
    let row = section_keys(&text, MODEL_REL);
    let sidecars = row
        .iter()
        .find(|(k, _)| k == "sidecars")
        .map(|(_, v)| v.clone());
    assert!(
        sidecars.as_deref().is_some_and(|v| v.contains("mtp")),
        "CM3: the origin row lists the sidecar kind it fetched: {sidecars:?}"
    );
}

// ── The child's spawn (decision 2: DW2's privilege drop) ─────────────────────

#[test]
#[cfg(unix)]
fn cm3_the_download_child_runs_as_the_instance_account_in_pre_exec() {
    let text = production_text();
    assert!(text.contains("pre_exec"), "the switch runs in pre_exec");
    for call in ["setgroups", "setgid", "setuid"] {
        assert!(text.contains(call), "pre_exec makes the {call} system call");
    }
    for banned in [".uid(", ".gid(", ".groups("] {
        assert!(
            !text.contains(banned),
            "{banned} would run setgroups(0) or after the switch: use pre_exec"
        );
    }
    assert!(
        text.contains("download-job"),
        "the child is the hidden `pai-manager download-job` subcommand"
    );
}

// ── CM3 review D1: the path check refuses a path that escapes ────────────────

/// CM3 D1a: a `..` component is not a placed file, even when a regular file
/// really sits at the path it resolves to (outside ModelsDir).
#[test]
fn cm3_a_placed_path_with_a_parent_component_is_refused_even_with_a_file_there() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("ModelsDir");
    std::fs::create_dir_all(models.join("models")).expect("mkdir");
    file_at(&dir.path().join("outside/file.gguf"));
    let d = Downloaded {
        model: models.join("models/../../outside/file.gguf"),
        ..placed(&models, false, None)
    };
    assert!(
        check_placed(&d, &models).is_err(),
        "CM3 D1: a path with a `..` component is refused: the file it names is outside ModelsDir"
    );
}

/// CM3 D1b: a placed path through a symlinked org folder is refused: the last
/// component is a regular file, but its folder is a link out of ModelsDir.
#[test]
#[cfg(unix)]
fn cm3_a_placed_path_through_a_symlinked_org_folder_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("ModelsDir");
    let outside = dir.path().join("elsewhere");
    file_at(&outside.join("Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-Q8_0.gguf"));
    let org = models.join("models/ggml-org");
    std::fs::create_dir_all(org.parent().expect("parent")).expect("mkdir");
    std::os::unix::fs::symlink(&outside, &org).expect("symlink");
    let d = placed(&models, false, None);
    assert!(
        check_placed(&d, &models).is_err(),
        "CM3 D1: a path through a symlinked org folder is refused"
    );
}

// ── CM3 review D5: the job stages where the manager discards ─────────────────

/// CM3 D5: the staging folder the real job uses is the partials folder the
/// manager drops on discard (`PARTIALS_DIR`), not pai's `.hf-staging`.
#[test]
#[cfg(unix)]
fn cm3_the_job_stages_in_the_folder_the_manager_discards() {
    use pai_core::hf::{Candidate, Listing, RepoFile};
    use pai_core::hf_download::DownloadJob;
    let dir = tempfile::tempdir().expect("tempdir");
    let models = dir.path().join("ModelsDir");
    let file = RepoFile {
        path: "Qwen4-35B-A3B-Q8_0.gguf".into(),
        size: 4,
        oid: "0".repeat(40),
    };
    let listing = Listing {
        repo: "ggml-org/Qwen4-35B-A3B-GGUF".into(),
        commit: COMMIT.into(),
        project_url: String::new(),
        candidates: vec![Candidate {
            tag: "Q8_0".into(),
            size: file.size,
            shards: vec![file],
            mmproj: None,
            mtp: None,
            dflash: None,
            dspark: None,
        }],
        default: 0,
    };
    let job = DownloadJob::for_server(
        &listing,
        0,
        false,
        None,
        models.clone(),
        None,
        PathBuf::from("/bin/true"),
    )
    .expect("CM3 D5: the job is built");
    assert_eq!(
        job.staging,
        models.join(PARTIALS_DIR),
        "CM3 D5: the job stages in the folder the manager discards, not `.hf-staging`"
    );
}

/// A job line answering with a drafter: `draft` is its object as the child
/// writes it (`kind` and its own `path`), and the top level has no `path`.
#[cfg(target_os = "linux")]
fn answer_with_draft(draft: serde_json::Value) -> String {
    serde_json::json!({
        "result": {
            "repo": REPO,
            "project_url": "",
            "model": "/m/Qwen4-35B-A3B-Q8_0.gguf",
            "mmproj": null,
            "draft": draft,
            "tag": "Q8_0",
            "commit": COMMIT,
        }
    })
    .to_string()
}

/// CM3 (download child answer, draft object): a result whose drafter sits in
/// its `draft` object (kind and its own `path`, no top-level `path`) parses to
/// the drafter's kind and that path.
#[cfg(target_os = "linux")]
#[test]
fn cm3_result_line_with_a_draft_object_reads_the_drafters_own_path() {
    let line = answer_with_draft(serde_json::json!({
        "kind": "DSpark",
        "path": "/m/dflashs/d.gguf",
    }));
    match parse_job_line(&line) {
        Some(JobLine::Answer(Ok(child))) => {
            let (kind, path) = child
                .downloaded
                .draft
                .expect("CM3: the answer names its drafter");
            assert_eq!(kind, Sidecar::Dspark, "CM3: the drafter's kind");
            assert_eq!(
                path,
                PathBuf::from("/m/dflashs/d.gguf"),
                "CM3: the drafter's path is read from the draft object"
            );
        }
        Some(JobLine::Answer(Err(message))) => {
            panic!("CM3: a result line with a draft object is an answer, got the error: {message}")
        }
        _ => panic!("CM3: a result line with a draft object is an answer"),
    }
}

/// CM3 (download child answer, draft object): a draft object without its own
/// `path` is refused, as the answer is nonsense. The top level carries a `path`
/// (the old wrong source), so only the draft's missing path can refuse it: the
/// error text names the missing path.
#[cfg(target_os = "linux")]
#[test]
fn cm3_result_line_with_a_draft_object_missing_its_path_is_refused() {
    let mut value: serde_json::Value =
        serde_json::from_str(&answer_with_draft(serde_json::json!({ "kind": "DSpark" })))
            .expect("CM3: the fixture is JSON");
    value["result"]["path"] = serde_json::json!("/m/old-top-level.gguf");
    let line = value.to_string();
    match parse_job_line(&line) {
        Some(JobLine::Answer(Err(message))) => assert_eq!(
            message, "the job's answer has no path",
            "CM3: a draft object without a path is refused with the path's error"
        ),
        _ => panic!("CM3: a draft object without a path is an error, not an answer"),
    }
}

// ── A name the profile would read back cut ───────────────────────────────────

/// `pai_core::ini` and llama-server both cut a value at the first `;` or `#`,
/// spaced or not: a placed file so named cannot be written into a profile.
#[test]
fn a_file_name_the_profile_would_read_back_cut_is_not_writable() {
    let accepted = "mmproj-Qwen4, v2 (Q8_0).gguf";
    assert!(writable_result_text(accepted), "refused: {accepted}");
    for name in [
        "Qwen4;Q8_0.gguf",
        "Qwen4#Q8_0.gguf",
        "mmproj-Qwen4;F16.gguf",
        "mmproj-Qwen4 #2.gguf",
        "drafter ;Q8_0.gguf",
        "drafter#Q8_0.gguf",
    ] {
        assert!(!writable_result_text(name), "accepted: {name}");
    }
}
