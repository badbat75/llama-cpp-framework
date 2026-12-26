use super::*;
use crate::server_cfg::ServerConfig;
use crate::tests::gate_lint;

// The only guard on `server set`'s schema mirror: every other server-field
// spot (server_cfg load/save, the form conversions) has a round-trip test,
// but `apply` is the CLI-only copy; an omitted field here is silent.

/// `pai model-profile download` and `pai model-profile delete --delete-files`
/// resolve ModelsDir through pai-app's resolver (`effective_models_dir` in
/// its server_cfg), from the server profile the command already read: under
/// the Windows manager an unset one is the instance's folder (and the
/// download writes no `~\.llama.cpp` into the manager's file). The single
/// wire read and the folder it names are pinned by the `ip7a2_c` and
/// `ip7a2_d` runs; this text pin covers what a Linux run cannot reach: the
/// Windows branch, which only type-checks on Linux, and the choice of the
/// resolver over the CLI reading `cfg.models_dir` itself (the two differ
/// where ModelsDir is unset). No code line calls `server_cfg::models_dir()`:
/// it reads the profile a second time and swallows a refusal into the
/// defaults. Checked on the text, comments stripped: a comment naming the
/// call must not satisfy the pin.
#[test]
fn the_cli_resolves_models_dir_for_the_backend_and_os() {
    let code = gate_lint::strip_comments(
        include_str!("cli.rs")
            .split("\n#[cfg(test)]\n")
            .next()
            .unwrap_or_default(),
    );
    let old = concat!("models_dir_or", "_default()");
    assert!(!code.contains(old), "cli.rs still calls {old}");
    assert!(
        !code.contains(concat!("server_cfg::", "models_dir(")),
        "cli.rs still calls server_cfg::models_dir(): it reads the profile a second time"
    );
    let resolver = concat!("server_cfg::", "models_dir_from(");
    assert_eq!(
        code.matches(resolver).count(),
        2,
        "the download and the delete must each resolve the folder through the resolver"
    );
    // PLAN 36a: one helper holds the server profile reads, per backend; both
    // commands bind the profile from it and resolve the folder from that.
    let helper = gate_lint::fn_body(&code, "model_profile_folder_cfg");
    assert_eq!(
        helper
            .matches(concat!(
                "read_config(",
                "server_control::ConfigFile::Server)"
            ))
            .count(),
        1,
        "the helper reads the server profile once, through the backend"
    );
    assert_eq!(
        helper.matches(concat!("server_cfg::", "load(")).count(),
        1,
        "the helper reads the Direct backend's server file once"
    );
    assert!(
        helper.contains("ClientError::NoInstance"),
        "the helper must tolerate only NoInstance from the manager's read"
    );
    assert!(
        helper.contains("refused("),
        "the helper must refuse every other error from the manager's read"
    );
    for f in ["run_model_profile_delete", "run_model_profile_download"] {
        let body = gate_lint::fn_body(&code, f);
        assert!(
            body.contains("let cfg = model_profile_folder_cfg()?;"),
            "{f} must bind the profile from the helper"
        );
        assert!(
            !body.contains(concat!("server_cfg::", "load(")),
            "{f} must not read the server profile itself"
        );
        let at = body
            .find(resolver)
            .unwrap_or_else(|| panic!("{f} does not call the resolver"));
        let args = body[at + resolver.len()..].trim_start();
        assert!(
            args.starts_with("&cfg,"),
            "{f}: the folder must resolve from the loaded profile, got: {args}"
        );
    }
}

/// Under the manager the instance saves the slot snapshots at its own
/// stop, so a stop from the command line saves none of its own: the
/// decision comes from the backend the command acts on, and the save (and
/// the progress line printed with it) sits behind it. Checked on the text:
/// a `Direct` stop in a test would send SIGTERM to a llama-server that is
/// really running. The local backend's save (macOS) stays.
#[test]
fn the_cli_saves_snapshots_only_on_the_local_backend() {
    let code = gate_lint::strip_comments(
        include_str!("cli.rs")
            .split("\n#[cfg(test)]\n")
            .next()
            .unwrap_or_default(),
    );
    const GATE: &str = "client_saves_snapshots(";
    let save = gate_lint::fn_body(&code, "snapshot_before_stop");
    assert!(
        save.contains(GATE),
        "snapshot_before_stop never asks who saves the snapshots"
    );
    for call in ["slot_state::save_all(", "snapshot-saving"] {
        assert!(
            gate_lint::call_behind_gate(&save, GATE, call),
            "the save's {call:?} is not behind the decision: {save}"
        );
    }
    assert!(
        save.contains("slot_state::save_all("),
        "the local backend must still save the snapshots"
    );
    let control = gate_lint::fn_body(&code, "run_control_with");
    assert!(
        control.contains("snapshot_before_stop(server)"),
        "the stop commands do not give the decision the backend they act on"
    );
}

/// 9d-4 (A): under the manager the start restores nothing, no request and no
/// text: the instance restores at its own start (Linux `restore-slots`, the
/// Windows thread). The restore sits behind the same decision as the save,
/// `client_saves_snapshots`, and Direct (macOS) keeps restoring
/// (`server_control_tests`). Checked on the text, as the save above: a start
/// in a test would run llama-server.
#[test]
fn s9d4_the_cli_restores_snapshots_only_on_the_local_backend() {
    let code = gate_lint::strip_comments(
        include_str!("cli.rs")
            .split("\n#[cfg(test)]\n")
            .next()
            .unwrap_or_default(),
    );
    const GATE: &str = "client_saves_snapshots(";
    let restore = gate_lint::fn_body(&code, "snapshot_after_start");
    assert!(
        restore.contains(GATE),
        "snapshot_after_start never asks who restores the snapshots: under the manager it restores at start"
    );
    for call in ["restore_newest_with(", "snapshot-restoring"] {
        assert!(
            gate_lint::call_behind_gate(&restore, GATE, call),
            "the restore's {call:?} is not behind the decision: {restore}"
        );
    }
}

/// The CLI calls itself `pai`, the executable's name: in `--version`,
/// `--help` and its errors.
#[test]
fn the_cli_is_named_pai() {
    use clap::CommandFactory;
    let mut cmd = Cli::command();
    assert_eq!(cmd.get_name(), "pai");
    assert_eq!(
        cmd.render_version(),
        format!("pai {}\n", env!("CARGO_PKG_VERSION"))
    );
    let help = cmd.render_help().to_string();
    assert!(!help.contains(concat!("llama.cpp", "-framework")), "{help}");
    assert!(!help.contains(concat!("llama-cpp", "-config")), "{help}");
}

/// The control verbs are the three the manager answers, and `stop` is the
/// stop: the GUI's verb that stopped and asked the GUI to close is gone with
/// the GUI (GR7a).
#[test]
fn control_stop_parses_and_the_guis_verb_does_not() {
    assert!(matches!(
        Cli::try_parse_from(["pai", "control", "stop"]).map(|c| c.command),
        Ok(Command::Control(ControlCmd::Stop))
    ));
    for verb in [
        concat!("stop", "-and-", "close"),
        concat!("stop", "_and_", "close"),
    ] {
        assert!(
            Cli::try_parse_from(["pai", "control", verb]).is_err(),
            "`pai control {verb}` parses: the GUI's verb is gone"
        );
    }
}

// ── server boot ─────────────────────────────────────────────────────
// The start at boot of the instance, the service manager's own state
// read and changed through the manager (the GUI's Settings toggle).

fn boot_cmd(args: &[&str]) -> Result<Option<OnOff>, clap::Error> {
    let mut argv = vec!["pai", "server", "boot"];
    argv.extend_from_slice(args);
    match Cli::try_parse_from(argv)?.command {
        Command::Server(ServerCmd::Boot { state }) => Ok(state),
        other => panic!("not server boot: {other:?}"),
    }
}

#[test]
fn server_boot_takes_on_off_or_nothing() {
    assert_eq!(boot_cmd(&[]).expect("show"), None);
    assert_eq!(boot_cmd(&["on"]).expect("on"), Some(OnOff::On));
    assert_eq!(boot_cmd(&["off"]).expect("off"), Some(OnOff::Off));
}

#[test]
fn server_boot_refuses_anything_but_on_or_off() {
    for bad in [&["maybe"][..], &["yes"], &["1"], &["on", "off"]] {
        assert!(boot_cmd(bad).is_err(), "{bad:?}");
    }
}

/// The printed line by content: `strings::t` gives back a missing key.
fn boot_line(on: bool) -> String {
    let key = if on {
        "server-boot-on"
    } else {
        "server-boot-off"
    };
    let text = strings::t(key);
    assert!(
        !text.starts_with(key) && text.contains("when the system starts"),
        "{key}: {text:?}"
    );
    text
}

#[test]
fn server_boot_shows_the_managers_state_and_changes_nothing() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    for on in [true, false] {
        let log = fake::log();
        let c = FakeClient::new(&log, InstanceState::Inactive);
        *c.boot.lock().unwrap() = on;
        let b = fake::backend(c);
        assert_eq!(run_server_boot_with(None, &b).expect("show"), boot_line(on));
        assert_eq!(log.lock().unwrap().clone(), ["boot_enabled default"]);
    }
}

#[test]
fn server_boot_on_or_off_sets_it_through_the_manager() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    for (state, on, word) in [(OnOff::On, true, "on"), (OnOff::Off, false, "off")] {
        let log = fake::log();
        let c = FakeClient::new(&log, InstanceState::Inactive);
        *c.boot.lock().unwrap() = !on;
        let boot = c.boot.clone();
        let b = fake::backend(c);
        assert_eq!(
            run_server_boot_with(Some(state), &b).expect("set"),
            boot_line(on)
        );
        assert_eq!(
            fake::actions(&log),
            [format!("set_boot_enabled default {word}")]
        );
        assert_eq!(*boot.lock().unwrap(), on);
    }
}

/// A user without `configure` is refused with the manager's reason, as
/// the GUI shows it; nothing changes.
#[test]
fn server_boot_refused_is_an_error_with_the_managers_reason() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::{ClientError, InstanceState};
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_set_boot = Some(ClientError::NotAuthorized);
    let boot = c.boot.clone();
    let b = fake::backend(c);
    let e = run_server_boot_with(Some(OnOff::On), &b).expect_err("refused");
    assert!(
        format!("{e:#}").contains(&ClientError::NotAuthorized.text()),
        "{e:#}"
    );
    assert!(!*boot.lock().unwrap(), "nothing changed");
}

#[test]
fn server_boot_with_no_manager_is_an_error_that_says_so() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::{ClientError, InstanceState};
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_boot = Some(ClientError::Unavailable);
    c.fail_set_boot = Some(ClientError::Unavailable);
    let b = fake::backend(c);
    for state in [None, Some(OnOff::On)] {
        let e = run_server_boot_with(state, &b).expect_err("no manager");
        assert!(
            format!("{e:#}").contains(&ClientError::Unavailable.text()),
            "{state:?}: {e:#}"
        );
    }
}

/// The executable is `pai`: the Cargo `[[bin]]` name, which is the
/// file every package installs.
#[test]
fn the_executable_is_named_pai() {
    let manifest = include_str!("../Cargo.toml");
    let bin = manifest.split("[[bin]]").nth(1).expect("a [[bin]] table");
    let name = bin
        .lines()
        .find_map(|l| l.trim().strip_prefix("name = "))
        .expect("a bin name");
    assert_eq!(name, "\"pai\"");
}

/// `model-profile delete` keeps every file unless asked, takes the files as a
/// comma list, and the shared override only beside a file list.
#[test]
fn model_profile_delete_parses_its_file_flags() {
    let parse = |args: &[&str]| {
        let mut argv = vec!["pai", "model-profile", "delete", "p"];
        argv.extend_from_slice(args);
        Cli::try_parse_from(argv).map(|c| match c.command {
            Command::ModelProfile(ModelProfileCmd::Delete {
                delete_files,
                even_if_shared,
                ..
            }) => (delete_files, even_if_shared),
            _ => panic!("not a preset delete"),
        })
    };
    assert_eq!(parse(&[]).unwrap(), (vec![], false), "keep is the default");
    assert_eq!(
        parse(&["--delete-files", "model,draft"]).unwrap(),
        (vec![FileKind::Model, FileKind::Draft], false)
    );
    assert_eq!(
        parse(&["--delete-files", "all", "--even-if-shared"]).unwrap(),
        (vec![FileKind::All], true)
    );
    assert!(
        parse(&["--even-if-shared"]).is_err(),
        "the override needs a file list"
    );
    assert!(
        parse(&["--delete-files", "weights"]).is_err(),
        "an unknown kind"
    );
}

#[test]
fn model_profile_delete_picks_by_kind_and_refuses_shared_files() {
    use crate::linked_files::{LinkedFile, Role};
    let lf = |role: Role, name: &str, used: &[&str]| LinkedFile {
        role,
        path: name.into(),
        files: vec![name.into()],
        size: 1,
        used_by: used.iter().map(|u| u.to_string()).collect(),
    };
    let linked = vec![
        lf(Role::Model, "m.gguf", &[]),
        lf(Role::Mmproj, "p.gguf", &["vision", "other"]),
        lf(Role::Draft, "d.gguf", &[]),
    ];
    let roles = |which: &[FileKind]| -> Vec<Role> {
        pick_files(&linked, which).iter().map(|f| f.role).collect()
    };
    assert!(roles(&[]).is_empty());
    assert_eq!(
        roles(&[FileKind::All]),
        [Role::Model, Role::Mmproj, Role::Draft]
    );
    assert_eq!(
        roles(&[FileKind::Draft, FileKind::Model]),
        [Role::Model, Role::Draft]
    );
    assert_eq!(
        shared_refusal(&pick_files(&linked, &[FileKind::Model, FileKind::Draft])),
        None
    );
    let refusal = shared_refusal(&pick_files(&linked, &[FileKind::All])).expect("refused");
    assert!(
        refusal.contains("p.gguf is used by [vision], [other]")
            && refusal.contains("--even-if-shared"),
        "{refusal}"
    );
}

/// `model-profile download` takes the spec positionally and every choice as a
/// flag, so a script can run it end to end without a prompt.
#[test]
fn model_profile_download_parses_its_flags() {
    let cli = Cli::try_parse_from([
        "pai",
        "model-profile",
        "download",
        "unsloth/Qwen3-8B-GGUF:Q4_K_M",
        "--no-mmproj",
        "--draft",
        "mtp",
        "--id",
        "q3",
    ])
    .unwrap();
    let Command::ModelProfile(ModelProfileCmd::Download(a)) = cli.command else {
        panic!("not a preset download");
    };
    assert_eq!(a.spec, "unsloth/Qwen3-8B-GGUF:Q4_K_M");
    assert!(a.no_mmproj && !a.list);
    assert_eq!(
        (a.draft.as_deref(), a.id.as_deref(), a.quant.as_deref()),
        (Some("mtp"), Some("q3"), None)
    );
    assert!(!a.search && a.limit == crate::hf::SEARCH_LIMIT);
    assert!(Cli::try_parse_from(["pai", "model-profile", "download"]).is_err());
    // Words search; --search forces it, --limit caps the rows.
    let cli = Cli::try_parse_from([
        "pai",
        "model-profile",
        "download",
        "unsloth/Qwen3",
        "--search",
        "--limit",
        "5",
    ])
    .unwrap();
    let Command::ModelProfile(ModelProfileCmd::Download(a)) = cli.command else {
        panic!("not a preset download");
    };
    assert!(a.search && a.limit == 5 && a.spec == "unsloth/Qwen3");
}

/// IP7c: `--instance-profile <p>` asks the download to add the model to that
/// instance profile and save the fit's placement into its entry; left out,
/// the placement stays advice. Without the flag field the parse itself fails.
#[test]
fn model_profile_download_takes_the_instance_profile_flag() {
    let cli = Cli::try_parse_from([
        "pai",
        "model-profile",
        "download",
        "unsloth/Qwen3-8B-GGUF:Q4_K_M",
        "--instance-profile",
        "desk",
    ])
    .expect("--instance-profile parses");
    let Command::ModelProfile(ModelProfileCmd::Download(a)) = cli.command else {
        panic!("not a preset download");
    };
    assert_eq!(a.instance_profile.as_deref(), Some("desk"));
    // Left out, the download adds nothing to any instance profile.
    let cli =
        Cli::try_parse_from(["pai", "model-profile", "download", "unsloth/Qwen3-8B-GGUF"]).unwrap();
    let Command::ModelProfile(ModelProfileCmd::Download(a)) = cli.command else {
        panic!("not a preset download");
    };
    assert_eq!(a.instance_profile, None);
}

// ── the fit of a local file (step 40) ───────────────────────────────────────

/// `model-profile fit` takes the file's path positionally and nothing else:
/// it reads the local file's headers, prints the placement estimate, and
/// saves nothing.
#[test]
fn model_profile_fit_parses_its_path() {
    let cli = Cli::try_parse_from(["pai", "model-profile", "fit", "/x/m.gguf"])
        .expect("the fit of a path parses");
    let Command::ModelProfile(ModelProfileCmd::Fit { path }) = cli.command else {
        panic!("not a preset fit");
    };
    assert_eq!(path, std::path::Path::new("/x/m.gguf"));
    assert!(
        Cli::try_parse_from(["pai", "model-profile", "fit"]).is_err(),
        "the path is required"
    );
}

/// The verb is on the model-profile help, named `fit`.
#[test]
fn model_profile_fit_is_named_in_the_help() {
    let h = Cli::try_parse_from(["pai", "model-profile", "--help"])
        .expect_err("step 40: --help stops the parse")
        .to_string();
    assert!(
        h.lines()
            .any(|l| l.trim_start().split(' ').next() == Some("fit")),
        "the model-profile help must name the fit subcommand:\n{h}"
    );
}

/// `model-profile fit`'s print: the placement keys the profile carries, one
/// line each, then the note's line; without a placement (no GPU budget) the
/// one line that says so, the download's own estimate line with the same
/// reason. Pure, so the pin needs no stdout capture; the verb prints exactly
/// these lines. A local fit carries no mmproj and no drafter, so no mmproj or
/// draft key ever prints, and an unset key (`n-gpu-layers` here) prints none.
#[test]
fn fit_lines_print_the_placement_keys_and_the_note() {
    let mut p = model_profiles::ModelProfile::new_default("m".into(), "m.gguf".into());
    p.device = "ROCm1,CUDA0".into();
    p.tensor_split = "3,2".into();
    p.n_cpu_moe = Some(1);
    p.ctx_size = Some(4096);
    p.placement_note = "estimated at download for a 4k context".into();
    assert_eq!(
        fit_lines(&p),
        [
            "device = ROCm1,CUDA0",
            "tensor-split = 3,2",
            "n-cpu-moe = 1",
            "ctx-size = 4096",
            "estimated at download for a 4k context",
        ]
    );
    // Without a GPU budget the profile carries no placement, and the print
    // says so. The frame is the download's line (literal here, so a missing
    // key or a new sentence goes red); the reason is the strings file's.
    let blind = model_profiles::ModelProfile::new_default("m".into(), "m.gguf".into());
    assert_eq!(
        fit_lines(&blind),
        [format!(
            "Placement estimate unavailable: {}.",
            strings::t("no-gpu-reported")
        )]
    );
}

/// The fit's input IS the file: one the GGUF header reader cannot read (junk
/// with no magic, or no file at all) ends the verb with an error naming the
/// path, where a download would leave the placement out and derive the
/// profile anyway. Run on the scoped fake manager: the refusal is the file's,
/// the manager is never asked.
#[test]
fn model_profile_fit_of_an_unreadable_file_names_the_path() {
    let dir = tempfile::tempdir().unwrap();
    let junk = dir.path().join("junk.gguf");
    std::fs::write(&junk, b"gguf").unwrap();
    let missing = dir.path().join("missing.gguf");
    for f in [&junk, &missing] {
        let e = ip7a_run(
            Ip7aServerRefused::new(Default::default()),
            &["model-profile", "fit", &f.to_string_lossy()],
        )
        .expect_err("an unreadable file must end the fit");
        let msg = format!("{e:#}");
        assert!(
            msg.contains(&f.display().to_string()),
            "the error must name the path: {msg}"
        );
    }
}

/// The fit saves nothing: on a readable file the verb answers Ok, the
/// manager's file map gains nothing, and the redirected data root holds no
/// model profile pool file. Isolated, because the root redirect is
/// process-wide. In the test process no llama-server sits beside the test
/// binary (`paths::llama_bin` walks up from it), so the machine's budget is
/// None: the run the verb must survive, with the placement left out.
#[test]
fn model_profile_fit_saves_nothing_anywhere() {
    pai_core::isolated::isolated(
        "cli::tests::model_profile_fit_saves_nothing_anywhere",
        fit_saves_nothing_phase,
    );
}

fn fit_saves_nothing_phase() {
    use crate::hf_fit::tests::{gguf, write_sparse, W};
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m-Q4_K_M.gguf");
    // A minimal GGUF the header reader reads: the architecture alone, no
    // tensors. Nothing more of the file is needed without a GPU budget.
    let (h, size) = gguf(&[("general.architecture", W::Str("qwen3moe"))], &[]);
    write_sparse(&model, &h, size);
    let files: Ip7aFiles = Default::default();
    ip7a_run(
        Ip7aServerRefused::new(files.clone()),
        &["model-profile", "fit", &model.to_string_lossy()],
    )
    .expect("the fit of a readable file runs");
    assert!(
        files.lock().unwrap().is_empty(),
        "the fit wrote to the manager's files: {:?}",
        files.lock().unwrap().keys().collect::<Vec<_>>()
    );
    // No pool file anywhere in the redirected tree: models.ini, nor its
    // parked twin.
    let root = std::env::var("PRIVATE_AI_DATA_ROOT")
        .expect("the isolated phase runs with the data root redirected");
    let mut found = Vec::new();
    walk_files(std::path::Path::new(&root), &mut found);
    assert!(
        !found.iter().any(|f| {
            let n = f.file_name().and_then(|n| n.to_str());
            n == Some("models.ini") || n == Some("models.ini.disabled")
        }),
        "the fit left a model profile pool file behind: {found:?}"
    );
}

/// Every file under `root`, depth first.
fn walk_files(root: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// The search rows: aligned repo column, downloads, quant tags, sidecars,
/// access; a hint to go on, or one line when nothing matched.
#[test]
fn search_report_prints_repo_downloads_and_quants_per_row() {
    let hit = |repo: &str, downloads: u64, quants: &[&str], mmproj: bool, gated: bool| {
        crate::hf::SearchHit {
            repo: repo.into(),
            downloads,
            likes: 0,
            updated: None,
            gated,
            private: false,
            quants: quants.iter().map(|q| q.to_string()).collect(),
            mmproj,
            drafters: Vec::new(),
            kind: crate::hf::ModelKind::Unknown,
            params: None,
        }
    };
    let lines = search_report(
        "gemma 3",
        &[
            hit("ggml-org/tinygemma3-GGUF", 73_988, &["Q8_0"], true, false),
            hit(
                "google/gemma-3-4b-it-qat-q4_0-gguf",
                3_330,
                &["Q4_0"],
                true,
                true,
            ),
            hit("o/r", 5, &[], false, false),
        ],
    );
    assert_eq!(lines.len(), 5);
    assert!(lines[0].contains("\"gemma 3\""));
    assert_eq!(
        lines[1],
        "  ggml-org/tinygemma3-GGUF              74.0k  Q8_0  [mmproj]"
    );
    assert_eq!(
        lines[2],
        "  google/gemma-3-4b-it-qat-q4_0-gguf     3.3k  Q4_0  [mmproj]  gated"
    );
    assert_eq!(
        lines[3],
        format!("  {:<34}  {:>7}  no GGUF model file", "o/r", "5")
    );
    assert!(lines[4].starts_with("Pick one: pai model-profile download <org/repo>"));
    assert_eq!(
        search_report("zzz", &[]),
        ["No GGUF repository matches \"zzz\"."]
    );

    // With the search's gguf summary: an aligned model column.
    let with_kind = |repo: &str, kind, params| crate::hf::SearchHit {
        kind,
        params,
        ..hit(repo, 10, &["Q4_K_M"], false, false)
    };
    let lines = search_report(
        "qwen3",
        &[
            with_kind(
                "o/Qwen3-30B-A3B-GGUF",
                crate::hf::ModelKind::Moe,
                Some(30_532_122_624),
            ),
            with_kind(
                "o/Qwen3-8B-GGUF",
                crate::hf::ModelKind::Dense,
                Some(8_190_735_360),
            ),
            with_kind(
                "o/Llama-GGUF",
                crate::hf::ModelKind::Unknown,
                Some(8_030_261_312),
            ),
            with_kind("o/x", crate::hf::ModelKind::Unknown, None),
        ],
    );
    assert_eq!(
        lines[1],
        "  o/Qwen3-30B-A3B-GGUF       10  MoE 30.5B                Q4_K_M"
    );
    assert_eq!(
        lines[2],
        "  o/Qwen3-8B-GGUF            10  dense 8.2B               Q4_K_M"
    );
    assert_eq!(
        lines[3],
        "  o/Llama-GGUF               10  8.0B, dense/MoE unknown  Q4_K_M"
    );
    assert_eq!(
        lines[4],
        "  o/x                        10                           Q4_K_M"
    );
}

/// `--list`: a placement line under every row, the basis, and the
/// recommendation; without an estimate, the plain rows.
#[test]
fn list_report_adds_the_estimate_and_the_recommendation() {
    use crate::hf::{Candidate, Listing, RepoFile};
    use crate::hf_fit::{Budget, Gpu, Layer, Shape};
    use std::sync::Arc;
    const GIB: u64 = 1 << 30;
    let cand = |tag: &str, size: u64| Candidate {
        tag: tag.into(),
        shards: vec![RepoFile {
            path: format!("m-{tag}.gguf"),
            size,
            oid: String::new(),
        }],
        size,
        mmproj: None,
        mtp: None,
        dflash: None,
        dspark: None,
    };
    let l = Listing {
        repo: "o/r".into(),
        commit: "c".repeat(40),
        project_url: String::new(),
        candidates: vec![
            cand("Q4_K_M", 5 * GIB),
            cand("Q8_0", 9 * GIB),
            cand("BF16", 17 * GIB),
        ],
        default: 0,
    };
    let shape = |gib: u64| {
        Arc::new(Shape {
            arch: "qwen3".into(),
            moe: false,
            total: gib * GIB,
            token_embd: 0,
            output_head: false,
            globals: 0,
            layers: vec![
                Layer {
                    experts: 0,
                    other: gib * GIB / 4
                };
                4
            ],
            kv: GIB,
            ctx: 32768,
            trained_ctx: 32768,
            kv_f16_per_token: Some(GIB / 32768),
            block_count: 4,
            expert_count: 0,
            expert_used_count: 0,
            mtp_heads: 0,
        })
    };
    let b = Budget {
        gpus: vec![Gpu {
            id: "CUDA0".into(),
            name: "G".into(),
            total_mib: 14 << 10,
        }],
        ram: Some(28 * GIB),
        ram_total: Some(32 * GIB),
    };
    let shapes = vec![
        Ok(shape(5)),
        Ok(shape(9)),
        Err("network error: boom".to_string()),
    ];
    let lines = list_report(&l, Some((&b, &shapes, &[])));
    assert_eq!(lines[0], format!("o/r @ {}", "c".repeat(12)));
    assert!(lines[1].starts_with("* Q4_K_M"));
    assert_eq!(
        lines[2],
        "    all on GPU: 6.0 of 12.0 GiB with a 32k context"
    );
    assert_eq!(lines[4], "    recommended, the best quality that fits in GPU memory: all on GPU: 10.0 of 12.0 GiB with a 32k context");
    assert_eq!(lines[6], "    estimate unavailable: network error: boom");
    assert!(
        lines[7].starts_with("Estimated for G (12.0 GiB usable) and 32.0 GiB of RAM"),
        "{}",
        lines[7]
    );
    assert_eq!(lines[8], "Recommended here: Q8_0 (the best quality that fits in GPU memory); download it with --quant Q8_0");
    assert_eq!(lines.len(), 9);
    // A 2 GiB image encoder taken with every row (2.5 GiB with its
    // compute): the Q8_0 no longer fits beside it, so its encoder goes to
    // the CPU and the recommendation falls back to the Q4_K_M, which
    // keeps it on the card.
    let mmproj = hf_fit_extras(2 * GIB);
    let lines = list_report(
        &l,
        Some((&b, &shapes, &[mmproj.clone(), mmproj.clone(), mmproj])),
    );
    assert_eq!(
        lines[2],
        "    recommended, the best quality that fits in GPU memory: all on GPU: 8.5 of 12.0 GiB with a 32k context; \
         with the image encoder (2.5 GiB) on CUDA0"
    );
    assert_eq!(lines[4], "    all on GPU: 10.0 of 12.0 GiB with a 32k context; with the image encoder (2.0 GiB) on the CPU");
    assert_eq!(lines[8], "Recommended here: Q4_K_M (the best quality that fits in GPU memory); download it with --quant Q4_K_M");
    // Two cards of 7 and 5 GiB usable: every row names the card or the
    // cut it would write. 6 GiB fits the first alone; the 9 GiB file (four
    // blocks of 2.25 GiB plus 0.25 of KV) fits neither, so it is cut 2 + 3
    // (the output layer on the last card).
    let pair = Budget {
        gpus: vec![
            Gpu {
                id: "ROCm1".into(),
                name: "AMD Radeon AI PRO R9700".into(),
                total_mib: 9 << 10,
            },
            Gpu {
                id: "CUDA0".into(),
                name: "NVIDIA GeForce RTX 4070 SUPER".into(),
                total_mib: 7 << 10,
            },
        ],
        ram: Some(28 * GIB),
        ram_total: Some(32 * GIB),
    };
    let lines = list_report(&l, Some((&pair, &shapes, &[])));
    assert_eq!(
        lines[2],
        "    all on GPU with a 32k context: AI PRO R9700 (ROCm1) 6.0 GiB"
    );
    assert_eq!(
        lines[4],
        "    recommended, the best quality that fits in GPU memory: all on GPU with a 32k context: \
         AI PRO R9700 (ROCm1) 5.0 GiB + RTX 4070 SUPER (CUDA0) 5.0 GiB, tensor-split 2,3"
    );
    assert!(lines[7].starts_with("Estimated for 2 GPUs in split order, AMD Radeon AI PRO R9700 (ROCm1, 7.0 GiB usable) then "), "{}", lines[7]);

    // What a download prints once the model profile is saved.
    let mut p = model_profiles::ModelProfile::new_default("m".into(), "m.gguf".into());
    assert_eq!(placement_line(&p), None, "left to the fit: nothing to say");
    p.device = "ROCm1,CUDA0".into();
    p.tensor_split = "2,3".into();
    p.n_cpu_moe = Some(18);
    p.ctx_size = Some(32768);
    p.placement_note = "estimated at download".into();
    assert_eq!(
        placement_line(&p).unwrap(),
        "Placement: device = ROCm1,CUDA0, tensor-split = 2,3, n-cpu-moe = 18, ctx-size = 32768 (estimated at download)"
    );
    let plain = list_report(&l, None);
    assert_eq!(plain.len(), 4, "no estimate lines without --list");
    // The encoder moved by the placement shows too.
    p.mmproj = "mm.gguf".into();
    p.mmproj_device = "CUDA0".into();
    p.device_draft = "CUDA0".into();
    assert_eq!(
        placement_line(&p).unwrap(),
        "Placement: device = ROCm1,CUDA0, tensor-split = 2,3, n-cpu-moe = 18, ctx-size = 32768, device-draft = CUDA0, \
         mmproj-device = CUDA0 (estimated at download)"
    );
    p.mmproj_device.clear();
    p.mmproj_offload = Some(false);
    assert!(placement_line(&p)
        .unwrap()
        .contains(", device-draft = CUDA0, mmproj-offload = false ("));
}

/// The extras of an image encoder of `size` bytes alone.
fn hf_fit_extras(size: u64) -> crate::hf_fit::Extras {
    crate::hf_fit::Extras {
        mmproj: size,
        drafter: None,
    }
}

/// A `--id` is refused BEFORE the download when it is not a valid section
/// name or names an existing model profile in any case (headers match
/// case-insensitively): a multi-GB transfer must not end in a save error.
#[test]
fn download_id_is_checked_up_front() {
    let existing = vec!["qwen3-8b".to_string()];
    assert!(check_download_id("q3", &existing).is_ok());
    assert!(check_download_id("Qwen3-8B", &existing)
        .unwrap_err()
        .to_string()
        .contains("already exists"));
    assert!(check_download_id("bad id", &existing).is_err());
    assert!(check_download_id("", &existing).is_err());
}

/// `--prompt` and `--prompt-file` are two ways to set one field, so clap
/// has to refuse both at once rather than letting the later assignment win
/// silently: a sweep that measured a prompt the caller did not intend is
/// indistinguishable from one that measured the right one.
#[test]
fn prompt_and_prompt_file_are_mutually_exclusive() {
    let base = [
        "pai",
        "bench",
        "run",
        "--model-profile",
        "P",
        "--key",
        "spec-draft-n-max",
        "--values",
        "2,3",
    ];
    assert!(Cli::try_parse_from(base).is_ok());
    let mut with_both = base.to_vec();
    with_both.extend(["--prompt", "hi", "--prompt-file", "p.txt"]);
    assert!(Cli::try_parse_from(with_both).is_err());
    let mut with_file = base.to_vec();
    with_file.extend(["--prompt-file", "p.txt"]);
    assert!(Cli::try_parse_from(with_file).is_ok());
}

/// `--key` and `--values` come together or not at all: neither is the
/// model profile as it is, one without the other is a sweep with half its axis.
#[test]
fn key_and_values_come_together() {
    let base = ["pai", "bench", "run", "--model-profile", "P"];
    assert!(Cli::try_parse_from(base).is_ok());
    let mut key_only = base.to_vec();
    key_only.extend(["--key", "spec-draft-n-max"]);
    assert!(Cli::try_parse_from(key_only).is_err());
    let mut values_only = base.to_vec();
    values_only.extend(["--values", "2,3"]);
    assert!(Cli::try_parse_from(values_only).is_err());
    let mut restore_only = base.to_vec();
    restore_only.extend(["--restore-to", "3"]);
    assert!(Cli::try_parse_from(restore_only).is_err());
}

/// The profile `bench run` measures is named by `--model-profile`. The
/// flag's old name is not kept as a hidden alias, the way the retired
/// `pai preset` subcommand is not: clap's own refusal is what tells the
/// user the name changed, and it must name the flag it refused.
#[test]
fn bench_run_names_the_model_profile_flag() {
    let accepted = Cli::try_parse_from(["pai", "bench", "run", "--model-profile", "P"]);
    assert!(
        accepted.is_ok(),
        "--model-profile must parse: {:?}",
        accepted.err().map(|e| e.to_string())
    );
    let refused = Cli::try_parse_from(["pai", "bench", "run", "--preset", "P"])
        .expect_err("--preset is the retired name: clap must refuse it");
    let text = refused.to_string();
    assert!(
        text.contains("unexpected argument '--preset' found"),
        "the refusal must name the retired flag: {text}"
    );
}

/// The two refusals a model profile save can end on, byte for byte in the
/// file `pai` reads, next step included: the sentence names the keys of
/// `models.ini`, the file the command edits. And the text `main` prints when
/// a write is refused carries that next step (a test has no entry point to
/// pick `cli.toml`, so the printed text is the window's file: the next step
/// is the same step in both).
#[test]
fn the_two_resource_refusals_say_the_next_step_pai_prints() {
    use pai_core::client::ClientError;
    const CLI_OVER_MEMORY: &str = "`{0}` does not fit the GPU memory of instance `{1}`: it needs {2} MiB, the node has {3} MiB. To make it fit, lower its ctx-size, or pick a smaller cache-type-k or cache-type-v.";
    const CLI_MODEL_MISSING: &str = "`{0}` names a model file that is not there: `{2}` is missing for instance `{1}`. Put the file at that path on the server machine, or set the profile's model to another file.";
    let cli = pai_core::strings::parse(include_str!("../../core/strings/cli.toml"));
    assert_eq!(
        cli.get("model-profile-over-memory")
            .expect("model-profile-over-memory in cli.toml"),
        CLI_OVER_MEMORY,
        "cli.toml: model-profile-over-memory"
    );
    assert_eq!(
        cli.get("model-profile-model-missing")
            .expect("model-profile-model-missing in cli.toml"),
        CLI_MODEL_MISSING,
        "cli.toml: model-profile-model-missing"
    );
    let printed = |key: &'static str, values: &[&str]| {
        let r = pai_core::checks::Refusal {
            key,
            values: values.iter().map(|s| s.to_string()).collect(),
        };
        ClientError::Invalid(r).text()
    };
    let over = printed(
        "model-profile-over-memory",
        &["qwen", "default", "1446", "512"],
    );
    assert!(
        over.starts_with("`qwen` does not fit the GPU memory of instance `default`: it needs 1446 MiB, the node has 512 MiB. ")
            && over.contains("To make it fit, lower its"),
        "the refused save prints no next step: {over:?}"
    );
    let missing = printed(
        "model-profile-model-missing",
        &["qwen", "default", "/models/qwen.gguf"],
    );
    assert!(
        missing.starts_with(
            "`qwen` names a model file that is not there: `/models/qwen.gguf` is missing for instance `default`. "
        ) && missing.contains("Put the file at that path on the server machine"),
        "the refused save prints no next step: {missing:?}"
    );
}

#[test]
fn server_set_apply_copies_every_field() {
    let set = ServerSet {
        port: Some(9000),
        hostname: Some("0.0.0.0".into()),
        threads: Some(8),
        threads_batch: Some(16),
        models_max: Some(3),
        models_memory_margin: Some(1024),
        models_dir: Some("D:\\models".into()),
        // The tri-state arrives as its WORD (clap refuses anything else) and
        // must land as the matching Option<bool>.
        rocblas_use_hipblaslt: Some("off".into()),
        // The GTT switch arrives as its word as well: `on` must land as the
        // explicit true (the state an unset key already means at launch).
        rocm_host_memory_gtt: Some("on".into()),
        cuda_allreduce: Some("none".into()),
        nccl_socket_ifname: Some("eth0".into()),
        cuda_disable_graphs: Some(true),
        attn_rot_disable: Some(true),
        rocprof_attach: Some(true),
        webui: Some(false),
        webui_mcp_proxy: Some(false),
        log_verbosity: Some(2),
        save_state_on_shutdown: Some(true),
        state_dir: Some(r"E:\llama-state".into()),
        opencode_base_url: Some("https://llm.example.com".into()),
        opencode_api_key: Some("sk-test-key".into()),
    };
    // The tags arrive from the file, not from a flag: `server set` has no
    // `--tags`, so `apply` must leave the list it was handed untouched.
    let mut cfg = ServerConfig {
        tags: vec!["edge".into(), "v2".into()],
        ..Default::default()
    };
    set.apply(&mut cfg);
    // Whole-struct equality against a second exhaustive literal: the
    // compiler forces a value for a new field in BOTH literals, and the
    // equality fails until `apply` actually copies it; an initialized-
    // but-never-copied field can't slip through.
    let expected = ServerConfig {
        port: Some(9000),
        hostname: Some("0.0.0.0".into()),
        threads: Some(8),
        threads_batch: Some(16),
        models_max: Some(3),
        models_memory_margin: Some(1024),
        // The GPUs: as with the tags below, no flag carries them, so
        // `apply` leaves the list the loaded config had (None here: every
        // GPU); `server_set_keeps_the_devices_the_file_has` pins a file
        // that names some.
        devices: None,
        models_dir: Some("D:\\models".into()),
        rocblas_use_hipblaslt: Some(false),
        // The GTT switch: the flag's word `on` lands as the explicit true.
        rocm_host_memory_gtt: Some(true),
        moe_cache_direct_io: None,
        cuda_allreduce: Some("none".into()),
        nccl_socket_ifname: Some("eth0".into()),
        cuda_disable_graphs: true,
        attn_rot_disable: true,
        rocprof_attach: true,
        webui: Some(false),
        webui_mcp_proxy: Some(false),
        log_verbosity: Some(2),
        save_state_on_shutdown: Some(true),
        state_dir: Some(r"E:\llama-state".into()),
        opencode_base_url: Some("https://llm.example.com".into()),
        opencode_api_key: Some("sk-test-key".into()),
        // No flag sets them: the list the config file had, kept.
        tags: vec!["edge".into(), "v2".into()],
    };
    assert_eq!(cfg, expected);
}

/// `pai server set` rewrites the WHOLE server profile from the config it
/// loaded, so a field no flag carries must survive the save. The GPUs of
/// R2, pinned from the file's text, as `load()` reads it, to the text
/// `save()` renders.
#[test]
fn server_set_keeps_the_devices_the_file_has() {
    let loaded = server_cfg::from_text("[Server]\nPort = 8580\nDevices = ROCm0,ROCm1\n");
    assert_eq!(
        loaded.devices.as_deref(),
        Some("ROCm0,ROCm1"),
        "the fixture must be a file that names GPUs"
    );
    let mut cfg = loaded.clone();
    ServerSet {
        port: Some(9000),
        ..ServerSet::default()
    }
    .apply(&mut cfg);
    assert_eq!(cfg.port, Some(9000), "the flag landed");
    assert_eq!(
        cfg.devices, loaded.devices,
        "server set erased the GPUs the file had"
    );
    let text = server_cfg::render(&cfg);
    assert!(
        text.contains("Devices = ROCm0,ROCm1"),
        "the written file has no Devices line:\n{text}"
    );
}

// The Show leg of the 3-spot CLI fan-out: every field set in a rich config
// must surface in `server show`'s output. Complements the `apply` test
// above so neither CLI leg can silently drop a new server field.
#[test]
fn show_lines_prints_every_field() {
    let cfg = ServerConfig {
        port: Some(9000),
        hostname: Some("0.0.0.0".into()),
        threads: Some(8),
        threads_batch: Some(16),
        models_max: Some(3),
        models_memory_margin: Some(1024),
        // The GPUs: `server show` has no row for them, so the fixture
        // keeps them unset (every GPU) and `needles` names nothing.
        devices: None,
        models_dir: Some(r"D:\models".into()),
        rocblas_use_hipblaslt: Some(false),
        // The GTT switch: on explicitly (unset is the same for the launch),
        // the state the row must print as `on`, not as a placeholder.
        rocm_host_memory_gtt: Some(true),
        moe_cache_direct_io: Some(false),
        cuda_allreduce: Some("none".into()),
        cuda_disable_graphs: true,
        attn_rot_disable: true,
        rocprof_attach: true,
        webui: Some(false),
        webui_mcp_proxy: Some(false),
        log_verbosity: Some(2),
        save_state_on_shutdown: Some(true),
        state_dir: Some(r"E:\llama-state".into()),
        opencode_base_url: Some("https://llm.example.com".into()),
        opencode_api_key: Some("sk-test-key".into()),
        nccl_socket_ifname: Some("eth0".into()),
        // The profile's tags: a list the CLI reads and shows, never one it
        // passes to llama-server.
        tags: vec!["edge".into(), "v2".into()],
    };
    // The exhaustive destructure breaks compilation the moment a field is
    // added, until this test decides what to do with it, but the
    // assertions come from the hand-maintained `needles` array below:
    // bind the new field AND add its needle, or its Show row goes
    // unguarded (binding alone, or `field: _`, compiles fine).
    let ServerConfig {
        // The address is the instance's record since IP7e: under the manager
        // these two keys of the profile print nothing (the record's address
        // does), so `needles` names neither.
        port: _,
        hostname: _,
        threads,
        threads_batch,
        models_max,
        models_memory_margin,
        devices: _, // No GPUs row in `server show`, so no needle to bind.
        models_dir,
        rocblas_use_hipblaslt,
        rocm_host_memory_gtt,
        moe_cache_direct_io,
        cuda_allreduce,
        nccl_socket_ifname,
        cuda_disable_graphs,
        attn_rot_disable,
        rocprof_attach,
        webui,
        webui_mcp_proxy,
        log_verbosity,
        save_state_on_shutdown,
        state_dir,
        opencode_base_url,
        opencode_api_key,
        tags,
    } = cfg.clone();
    let needles = [
        ("Threads:", threads.unwrap().to_string()),
        ("ThreadsBatch:", threads_batch.unwrap().to_string()),
        ("ModelsMax:", models_max.unwrap().to_string()),
        (
            "ModelsMemoryMargin:",
            format!("{} MiB", models_memory_margin.unwrap()),
        ),
        ("ModelsDir:", models_dir.unwrap()),
        // The row prints the tri-state's WORD, not the bool's `to_string()`:
        // "false" would read as a value the CLI can't even be given.
        (
            "RocblasUseHipblaslt:",
            if rocblas_use_hipblaslt.unwrap() {
                "on".to_string()
            } else {
                "off".to_string()
            },
        ),
        // The GTT row prints the state the launch acts on (unset reads as
        // on), so the needle comes from the fixture's own value: a row
        // printing a placeholder for `Some(true)` fails here.
        (
            "RocmHostMemoryGtt:",
            if rocm_host_memory_gtt.unwrap() {
                "on (GTT)".to_string()
            } else {
                "off (the runtime's defaults)".to_string()
            },
        ),
        // 36a: the row prints the switch's word, as the one above it does.
        (
            "MoeCacheDirectIo:",
            if moe_cache_direct_io.unwrap() {
                "on".to_string()
            } else {
                "off".to_string()
            },
        ),
        ("CudaAllreduce:", cuda_allreduce.unwrap()),
        ("NcclSocketIfname:", nccl_socket_ifname.unwrap()),
        ("CudaDisableGraphs:", cuda_disable_graphs.to_string()),
        ("AttnRotDisable:", attn_rot_disable.to_string()),
        ("RocprofAttach:", rocprof_attach.to_string()),
        ("Webui:", webui.unwrap().to_string()),
        ("WebuiMcpProxy:", webui_mcp_proxy.unwrap().to_string()),
        ("LogVerbosity:", log_verbosity.unwrap().to_string()),
        (
            "SaveStateOnShutdown:",
            save_state_on_shutdown.unwrap().to_string(),
        ),
        ("StateDir:", state_dir.unwrap()),
        ("OpencodeBaseUrl:", opencode_base_url.unwrap()),
        ("OpencodeApiKey:", opencode_api_key.unwrap()),
        // The list prints with the file's own spelling (`Tags = a,b` in the
        // ini), the text the user reads back in the profile.
        ("Tags:", tags.join(",")),
    ];
    let out = show_lines_for(
        &cfg,
        server_control::Kind::Manager,
        server_control::Os::Linux,
        Path::new(LINUX_INSTANCE_MODELS),
        Path::new(LINUX_INSTANCE_STATE),
        false,
    );
    for (label, value) in needles {
        // Label and value must share a LINE: two separate contains() could
        // both pass off other fields (e.g. ModelsMax "3" matching inside
        // TensorSplit's "3,1") while this field's row prints a placeholder.
        assert!(
            out.lines().any(|l| l.contains(label) && l.contains(&value)),
            "no line pairs {label:?} with {value:?} in:\n{out}"
        );
    }
}

// ── server show: the folders an unset ModelsDir / StateDir mean ────────

use std::path::Path;

/// The instances' defaults as `paths::` gives them on each OS; passed
/// in, so no unit test reads `paths::`. The Windows ones split, so the
/// names lint does not read the engine's folder as the old user tree.
const LINUX_INSTANCE_MODELS: &str = "/var/lib/llama.cpp/models";
const LINUX_INSTANCE_STATE: &str = "/var/lib/private-ai/.local/share/private-ai/state";
const WINDOWS_INSTANCE_MODELS: &str = concat!(r"C:\ProgramData\llama", r".cpp\models");
const WINDOWS_INSTANCE_STATE: &str = concat!(r"C:\ProgramData\llama", r".cpp\state");

/// The value of `server show`'s row `label` (the text after the label).
fn row<'a>(out: &'a str, label: &str) -> &'a str {
    out.lines()
        .find_map(|l| l.trim_start().strip_prefix(label))
        .map(str::trim)
        .unwrap_or_else(|| panic!("no {label} row in:\n{out}"))
}

fn unset_dirs() -> [ServerConfig; 2] {
    [
        ServerConfig::default(),
        ServerConfig {
            models_dir: Some("  ".into()),
            state_dir: Some(String::new()),
            ..ServerConfig::default()
        },
    ]
}

/// Under the manager (Linux and Windows) an unset or blank ModelsDir or
/// StateDir is shown as the folder the instance uses (the one its launch
/// fills in), marked "(default)": not the user's `~/.llama.cpp` or data
/// root, which the instance's account never reads.
#[test]
fn server_show_names_the_instance_defaults_under_the_manager() {
    for (os, models, state) in [
        (
            server_control::Os::Linux,
            LINUX_INSTANCE_MODELS,
            LINUX_INSTANCE_STATE,
        ),
        (
            server_control::Os::Windows,
            WINDOWS_INSTANCE_MODELS,
            WINDOWS_INSTANCE_STATE,
        ),
    ] {
        for cfg in unset_dirs() {
            let out = show_lines_for(
                &cfg,
                server_control::Kind::Manager,
                os,
                Path::new(models),
                Path::new(state),
                false,
            );
            assert_eq!(
                row(&out, "ModelsDir:"),
                format!("{models} (default)"),
                "{os:?} {cfg:?}"
            );
            assert_eq!(
                row(&out, "StateDir:"),
                format!("{state} (default)"),
                "{os:?} {cfg:?}"
            );
        }
    }
}

/// A configured folder is shown as set, with no "(default)", under every
/// backend and OS.
#[test]
fn server_show_prints_configured_dirs_as_set() {
    let cfg = ServerConfig {
        models_dir: Some("/srv/llm".into()),
        state_dir: Some("/srv/llama-state".into()),
        ..ServerConfig::default()
    };
    for kind in [server_control::Kind::Manager, server_control::Kind::Direct] {
        for os in [
            server_control::Os::Linux,
            server_control::Os::Windows,
            server_control::Os::MacOs,
        ] {
            let out = show_lines_for(
                &cfg,
                kind,
                os,
                Path::new(LINUX_INSTANCE_MODELS),
                Path::new(LINUX_INSTANCE_STATE),
                false,
            );
            assert_eq!(row(&out, "ModelsDir:"), "/srv/llm", "{kind:?} {os:?}");
            assert_eq!(
                row(&out, "StateDir:"),
                "/srv/llama-state",
                "{kind:?} {os:?}"
            );
        }
    }
}

/// Elsewhere (macOS, a direct launch) neither row names the instance's
/// folders, and an unset StateDir stays the user's default marked
/// "(default)", as before.
#[test]
fn server_show_elsewhere_keeps_the_user_defaults() {
    for (kind, os) in [
        (server_control::Kind::Manager, server_control::Os::MacOs),
        (server_control::Kind::Direct, server_control::Os::Linux),
        (server_control::Kind::Direct, server_control::Os::Windows),
        (server_control::Kind::Direct, server_control::Os::MacOs),
    ] {
        for cfg in unset_dirs() {
            let out = show_lines_for(
                &cfg,
                kind,
                os,
                Path::new(LINUX_INSTANCE_MODELS),
                Path::new(LINUX_INSTANCE_STATE),
                false,
            );
            for label in ["ModelsDir:", "StateDir:"] {
                let value = row(&out, label);
                assert!(
                    !value.contains(LINUX_INSTANCE_MODELS) && !value.contains(LINUX_INSTANCE_STATE),
                    "{kind:?} {os:?} {label} {value}"
                );
            }
            let state = row(&out, "StateDir:");
            assert!(
                state.ends_with(" (default)") && state.len() > " (default)".len(),
                "{kind:?} {os:?}: {state}"
            );
        }
    }
}

/// A key the manager withheld (the caller may not configure) is shown
/// as set and withheld, never as "(none)": the file holds one. The row
/// is what scripts read, so its value is literal, like "(none)".
#[test]
fn server_show_says_a_withheld_key_is_set() {
    let withheld = ServerConfig::default();
    let out = show_lines_for(
        &withheld,
        server_control::Kind::Manager,
        server_control::Os::Linux,
        Path::new(LINUX_INSTANCE_MODELS),
        Path::new(LINUX_INSTANCE_STATE),
        true,
    );
    assert_eq!(row(&out, "OpencodeApiKey:"), "(set, withheld)");
    let out = show_lines_for(
        &withheld,
        server_control::Kind::Manager,
        server_control::Os::Linux,
        Path::new(LINUX_INSTANCE_MODELS),
        Path::new(LINUX_INSTANCE_STATE),
        false,
    );
    assert_eq!(row(&out, "OpencodeApiKey:"), "(none)", "nothing withheld");
}

/// `pai server show` prints through the pure rule above for the real
/// backend and OS and the instances' real folders. The Windows branch
/// only type-checks on Linux, hence a check on the text.
#[test]
fn server_show_resolves_the_dirs_for_the_backend_and_os() {
    let code = include_str!("cli.rs");
    let start = code.find("\nfn run_server(").expect("fn run_server");
    let rest = &code[start..];
    let body = &rest[..rest.find("\n}\n").expect("end of fn")];
    let show = &body[body.find("ServerCmd::Show").expect("Show arm")..];
    let mut show = show[..show.find("ServerCmd::Set").expect("Set arm")].to_string();
    // The arm may print through `show_lines(&cfg)`, which then resolves.
    if show.contains("show_lines(") {
        let start = code.find("\nfn show_lines(").expect("fn show_lines");
        let rest = &code[start..];
        show.push_str(&rest[..rest.find("\n}\n").expect("end of fn")]);
    }
    for want in [
        "show_lines_for(",
        ".kind()",
        "Os::current()",
        "default_models_dir()",
        "instance_state_dir()",
        "api_key_withheld()",
    ] {
        assert!(show.contains(want), "server show has no {want}:\n{show}");
    }
    // The state folder shown as the default is the folder of the instance
    // the command drives, as the launch passes it: the engine's state root
    // joined with the instance's id, never the bare root (the root holds
    // the folders of every instance).
    let state = &show[show
        .find("instance_state_dir()")
        .expect("instance_state_dir()")..];
    let arg = &state[..state.find(',').expect("the end of the state-dir argument")];
    assert!(
        arg.contains(".join("),
        "the state default is the engine's root, not the instance's folder:\n{show}"
    );
}

// The tri-state's own clearing rule: `--rocblas-use-hipblaslt default` is the
// ONLY way back to unset from the CLI, and unset is what keeps the env var
// off the child entirely. A bool flag could not express it.
#[test]
fn server_set_rocblas_hipblaslt_takes_all_three_states() {
    for (word, expected) in [("on", Some(true)), ("off", Some(false)), ("default", None)] {
        let mut cfg = ServerConfig {
            rocblas_use_hipblaslt: Some(true),
            ..Default::default()
        };
        ServerSet {
            rocblas_use_hipblaslt: Some(word.into()),
            ..Default::default()
        }
        .apply(&mut cfg);
        assert_eq!(cfg.rocblas_use_hipblaslt, expected, "{word}");
    }
}

// GT3: the GTT switch has the same three CLI states as its neighbour,
// because the file's commented default (the on state) is a state the user
// reaches: `default` clears the key back to it, which a bool flag cannot
// express. The GUI and the web UI both write a bool; the CLI is the only
// way back to "no line".
#[test]
fn server_set_rocm_host_memory_gtt_takes_all_three_states() {
    for (word, expected) in [("on", Some(true)), ("off", Some(false)), ("default", None)] {
        let mut cfg = ServerConfig {
            rocm_host_memory_gtt: Some(false),
            ..Default::default()
        };
        ServerSet {
            rocm_host_memory_gtt: Some(word.into()),
            ..Default::default()
        }
        .apply(&mut cfg);
        assert_eq!(cfg.rocm_host_memory_gtt, expected, "{word}");
    }
}

#[test]
fn server_set_apply_leaves_unset_flags_untouched() {
    let before = ServerConfig {
        port: Some(1234),
        hostname: Some("localhost".into()),
        threads: Some(6),
        ..Default::default()
    };
    let mut cfg = before.clone();
    ServerSet::default().apply(&mut cfg); // all flags None
    assert_eq!(cfg, before);
}

#[test]
fn server_set_apply_clears_overrides_on_nonpositive_and_blank() {
    let mut cfg = ServerConfig {
        hostname: Some("0.0.0.0".into()),
        threads: Some(8),
        threads_batch: Some(4),
        models_dir: Some(r"D:\models".into()),
        ..Default::default()
    };
    let set = ServerSet {
        hostname: Some("  ".into()),
        threads: Some(0),
        threads_batch: Some(0),
        models_dir: Some(String::new()),
        ..Default::default()
    };
    set.apply(&mut cfg);
    assert_eq!(cfg.hostname, None);
    assert_eq!(cfg.threads, None);
    assert_eq!(cfg.threads_batch, None);
    assert_eq!(cfg.models_dir, None);
}

// 13.2: a hand-edited `ModelsMax = -1` is repairable from the CLI. A negative
// `--models-max` clears the key (as a negative `--models-memory-margin` does),
// so the file checks again; 0 stays "unlimited", not a clear.
#[test]
fn s13_2a_negative_models_max_clears_the_key() {
    for negative in [-1, -5, i32::MIN] {
        let mut cfg = ServerConfig {
            models_max: Some(3),
            ..Default::default()
        };
        ServerSet {
            models_max: Some(negative),
            ..Default::default()
        }
        .apply(&mut cfg);
        assert_eq!(cfg.models_max, None, "--models-max {negative}");
    }
}

#[test]
fn s13_2b_zero_models_max_stays_unlimited_and_positive_is_kept() {
    for (value, expected) in [(0, Some(0)), (2, Some(2))] {
        let mut cfg = ServerConfig {
            models_max: Some(3),
            ..Default::default()
        };
        ServerSet {
            models_max: Some(value),
            ..Default::default()
        }
        .apply(&mut cfg);
        assert_eq!(cfg.models_max, expected, "--models-max {value}");
    }
}

#[test]
fn s13_2c_a_file_with_negative_models_max_is_repaired_by_the_flag() {
    // The file as a hand edit left it: `check` refuses it, so every save
    // (here an unrelated `--threads`) would fail until the key is cleared.
    let mut cfg = ServerConfig {
        models_max: Some(-1),
        ..Default::default()
    };
    assert!(pai_core::server_cfg::check(&cfg, 1024).is_err());
    ServerSet {
        models_max: Some(-1),
        ..Default::default()
    }
    .apply(&mut cfg);
    assert_eq!(pai_core::server_cfg::check(&cfg, 1024), Ok(()));
}

#[test]
fn s13_2d_models_max_help_says_a_negative_value_clears_the_key() {
    use clap::CommandFactory;
    let cmd = Cli::command();
    let server = cmd.find_subcommand("server").expect("server");
    let set = server.find_subcommand("set").expect("server set");
    let arg = set
        .get_arguments()
        .find(|a| a.get_id() == "models_max")
        .expect("the --models-max flag");
    let help = arg.get_help().map(|h| h.to_string()).unwrap_or_default();
    assert!(!help.contains("Stored as-is"), "{help:?}");
    assert!(help.contains("negative clears the key"), "{help:?}");
}

// ── IP7a: the download bug, where the exit code is decided. Under the
// manager the instance's server profile is read through the instance's
// record; a refused read (polkit: the instance file needs `control`/
// `configure`, not granted outside the active session) is an error, never
// the defaults. `server_cfg::load` swallows every refusal today, so the
// download and `delete --delete-files` run on the instance default as if
// the file had said so. The `ip7a2` pins below are red on today's code;
// the app-side resolver rules (IP7a 1 and 3) are pinned in
// pai-app's `instance_profile_tests.rs`.

/// The manager's files as a map a test reads after the command ran.
type Ip7aFiles = std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>;

/// A manager that answers the model profile files and refuses the
/// instance's server file (`server@<profile>.ini`) with the polkit
/// refusal, the way an SSH shell is refused outside the active session.
/// `refuse_after` refuses only the reads AFTER the first `n`, so a command
/// that reads the profile twice is seen: the first read answers, the second
/// is refused.
struct Ip7aServerRefused {
    files: Ip7aFiles,
    /// What `ModelsDir()` answers (F3a): `""` is no answer, an error a failed call.
    models_dir: Result<String, pai_core::client::ClientError>,
    /// The reads of `server@*` so far, counted on every one, refused or not.
    server_reads: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    refuse_after: Option<usize>,
    /// The delete verbs asked, in order: `delete_model_profile:<id>` and
    /// `delete_model_profile_with_files:<id>:<roles>:<even_if_shared>`.
    calls: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// What the manager refuses a delete with, both verbs (`None`: it deletes).
    refuse_delete: Option<pai_core::client::ClientError>,
}

impl Ip7aServerRefused {
    /// The fake refusing every server-file read.
    fn new(files: Ip7aFiles) -> Self {
        Self {
            files,
            models_dir: Ok(String::new()),
            server_reads: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            refuse_after: None,
            calls: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            refuse_delete: None,
        }
    }
}

impl pai_core::client::ManagerClient for Ip7aServerRefused {
    fn linked_files(
        &self,
        profile: &str,
    ) -> Result<Vec<pai_core::client::LinkedFileRow>, pai_core::client::ClientError> {
        manager_linked_files(
            &self
                .files
                .lock()
                .unwrap()
                .get("models.ini")
                .cloned()
                .unwrap_or_default(),
            profile,
        )
    }
    fn models_dir(&self) -> Result<String, pai_core::client::ClientError> {
        self.models_dir.clone()
    }
    fn list_instances(&self) -> Result<Vec<String>, pai_core::client::ClientError> {
        Ok(vec!["default".into()])
    }
    fn status(
        &self,
        _id: &str,
    ) -> Result<pai_core::client::InstanceState, pai_core::client::ClientError> {
        Ok(pai_core::client::InstanceState::Inactive)
    }
    fn start(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn read_file(
        &self,
        name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, pai_core::client::ClientError> {
        use pai_core::client::ClientError;
        if name.starts_with("server@") {
            let seen = self
                .server_reads
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.refuse_after.is_none_or(|n| seen >= n) {
                return Err(ClientError::NotAuthorized);
            }
        }
        Ok(self
            .files
            .lock()
            .unwrap()
            .get(name)
            .map(|text| pai_core::client::ManagerFile {
                text: text.clone(),
                withheld: false,
            }))
    }
    fn delete_model_profile(
        &self,
        profile: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("delete_model_profile:{profile}"));
        if let Some(refusal) = &self.refuse_delete {
            return Err(refusal.clone());
        }
        // The section goes out of the served `models.ini`, as the manager removes it.
        let mut files = self.files.lock().unwrap();
        let text = files.get("models.ini").cloned().unwrap_or_default();
        if let Some(rest) = pai_core::ini::text::delete_section(&text, profile) {
            files.insert("models.ini".to_string(), rest);
        }
        Ok(pai_core::client::Affected::default())
    }
    fn delete_model_profile_with_files(
        &self,
        profile: &str,
        roles: &[pai_core::linked_files::Role],
        even_if_shared: bool,
    ) -> Result<pai_core::client::DeletedFiles, pai_core::client::ClientError> {
        let words: Vec<&str> = roles
            .iter()
            .map(|r| pai_core::client::role_word(*r))
            .collect();
        self.calls.lock().unwrap().push(format!(
            "delete_model_profile_with_files:{profile}:{}:{even_if_shared}",
            words.join(",")
        ));
        if let Some(refusal) = &self.refuse_delete {
            return Err(refusal.clone());
        }
        // The manager removes the section, then the files it was asked for; this
        // fake removes the section only and reports no file, as a manager with
        // nothing to delete would.
        let mut files = self.files.lock().unwrap();
        let text = files.get("models.ini").cloned().unwrap_or_default();
        if let Some(rest) = pai_core::ini::text::delete_section(&text, profile) {
            files.insert("models.ini".to_string(), rest);
        }
        Ok(pai_core::client::DeletedFiles {
            outcome: pai_core::linked_files::Outcome::default(),
            outside: Vec::new(),
            kept: Vec::new(),
        })
    }
    fn write_file(
        &self,
        name: &str,
        contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        self.files
            .lock()
            .unwrap()
            .insert(name.to_string(), contents.to_string());
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn set_boot_enabled(
        &self,
        _id: &str,
        _enabled: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn authenticate(
        &self,
        _user: &str,
        _password: &str,
    ) -> Result<(bool, bool), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn instances(
        &self,
    ) -> Result<Vec<pai_core::client::InstanceInfo>, pai_core::client::ClientError> {
        Ok(vec![pai_core::client::InstanceInfo {
            urls: Vec::new(),
            bind: String::new(),
            dynamic_port: false,
            id: "default".into(),
            engine: "llama.cpp".into(),
            server_profile: Some("big".into()),
            port: 0,
            profile_tags: vec![],
            instance_tags: vec![],
            label: None,
            converged: true,
            reason: None,
            pending_restart: false,
            instance_profile: None,
            hostname: None,
            // UL1 STUB fill (UL1b): the fixture's row carries no display.
            display: String::new(),
            ..Default::default()
        }])
    }
}

/// The fixture: model profile `ip7a` with its file under a temp dir, and
/// a server profile the instance record names (`big`) that sets
/// `ModelsDir` to that temp dir: read, it is the target; refused, the
/// swallow answers the machine's instance default, so every write of a
/// run that keeps going lands away from the fixture, never in it.
fn ip7a_delete_fixture() -> (tempfile::TempDir, Ip7aFiles, std::path::PathBuf, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let model = dir
        .path()
        .join("models")
        .join("org")
        .join("Ip7a-GGUF")
        .join("ip7a.gguf");
    std::fs::create_dir_all(model.parent().expect("folder")).expect("folder");
    std::fs::write(&model, b"gguf").expect("file");
    let ini = format!("[ip7a]\nmodel = {}\n", model.display());
    let files = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
    {
        let mut map = files.lock().unwrap();
        map.insert(
            "server@big.ini".to_string(),
            format!(
                "[Server]\nModelsDir = {}\n",
                dir.path().join("models").display()
            ),
        );
        map.insert("models.ini".to_string(), ini.clone());
    }
    (dir, files, model, ini)
}

/// Run `args` (the words after `pai`) on `client`, on this thread's backend.
fn ip7a_run(client: Ip7aServerRefused, args: &[&str]) -> anyhow::Result<()> {
    let _no_config = pai_core::paths::no_machine_config();
    use crate::server_control::{Backend, Client, ManagerBackend};
    let client = std::sync::Mutex::new(Some(client));
    let b = Backend::Manager(ManagerBackend::new(Box::new(move || {
        let c = client.lock().unwrap().take().expect("connected twice");
        Ok(Box::new(c) as Client)
    })));
    crate::server_control::fake::scoped(b, || {
        let mut argv = vec!["pai"];
        argv.extend_from_slice(args);
        let cli = Cli::try_parse_from(argv).expect("parses");
        crate::cli::run(cli)
    })
}

/// `pai model-profile delete ip7a --delete-files all` on the refusing
/// manager, on this thread's backend.
fn ip7a_run_delete(files: Ip7aFiles) -> anyhow::Result<()> {
    ip7a_run(
        Ip7aServerRefused::new(files),
        &["model-profile", "delete", "ip7a", "--delete-files", "all"],
    )
}

/// IP7a 2 (red): with the instance's server profile read refused,
/// `model-profile delete --delete-files` exits with an error. Today the
/// refusal is swallowed, the command resolves the instance default and
/// reports success: `Ok`.
#[test]
fn ip7a2_delete_files_with_the_server_read_refused_exits_with_an_error() {
    let (_dir, files, _model, _ini) = ip7a_delete_fixture();
    ip7a_run_delete(files).expect_err("a refused server-profile read must end the command");
}

/// IP7a 2 (red): the error names the manager's refusal. Today the
/// command does not fail at all.
#[test]
fn ip7a2_delete_files_with_the_server_read_refused_names_the_refusal() {
    use pai_core::client::ClientError;
    let (_dir, files, _model, _ini) = ip7a_delete_fixture();
    let e = ip7a_run_delete(files).expect_err("a refused server-profile read must end the command");
    assert!(
        format!("{e:#}").contains(&ClientError::NotAuthorized.text()),
        "the error must name the refusal: {e:#}"
    );
}

/// IP7a 2 (red): the refusal writes nothing: the model profile section
/// stays in `models.ini` and its file on disk. Today the command deletes
/// the section and the file before ever asking for the target.
#[test]
fn ip7a2_delete_files_with_the_server_read_refused_changes_nothing() {
    let (_dir, files, model, ini) = ip7a_delete_fixture();
    let _ = ip7a_run_delete(files.clone());
    let map = files.lock().unwrap();
    assert_eq!(
        map.get("models.ini").map(String::as_str),
        Some(ini.as_str()),
        "a refusal leaves the model profile in models.ini"
    );
    assert!(model.exists(), "a refusal leaves the file on disk");
}

/// IP7a 2: the download resolves the target through the checked read BEFORE
/// fetching anything, so the refusal ends the command with the manager's own
/// words: no byte is asked for (the endpoint's log stays empty), no model
/// profile is written, nothing lands under any models folder.
///
/// An isolated phase: the download's endpoint is chosen by `HF_ENDPOINT`,
/// read from the process environment, and its files go under the process-wide
/// data root, so the phase runs alone in a child of its own, with the endpoint
/// pointed at a loopback stand-in that answers 404 to anything.
#[test]
fn ip7a2_b_a_refused_server_read_ends_the_download_naming_it_and_fetching_nothing() {
    pai_core::isolated::isolated(
        "cli::tests::ip7a2_b_a_refused_server_read_ends_the_download_naming_it_and_fetching_nothing",
        ip7a2_download_refused_phase,
    );
}

fn ip7a2_download_refused_phase() {
    use pai_core::client::ClientError;
    let asked = crate::server_control::fake::log();
    let port = ip7a2_hf_stub(&asked);
    std::env::set_var("HF_ENDPOINT", format!("http://127.0.0.1:{port}/"));
    let (_dir, files, model, ini) = ip7a_delete_fixture();
    let e = ip7a_run_download(files.clone(), "org/Ip7a-GGUF")
        .expect_err("a refused server-profile read must end the download");
    assert!(
        format!("{e:#}").contains(&ClientError::NotAuthorized.text()),
        "the error must name the refusal: {e:#}"
    );
    let asked = asked.lock().unwrap().clone();
    assert!(
        asked.is_empty(),
        "the refusal must end the download before a byte is asked for: {asked:?}"
    );
    let map = files.lock().unwrap();
    assert_eq!(
        map.get("models.ini").map(String::as_str),
        Some(ini.as_str()),
        "the download wrote no model profile"
    );
    drop(map);
    assert!(
        model.exists(),
        "the download wrote no file under the profile's ModelsDir"
    );
    let mut landed: Vec<std::path::PathBuf> = Vec::new();
    ip7a2_ggufs(&crate::paths::default_models_dir(), &mut landed);
    assert!(
        landed.is_empty(),
        "the download wrote nothing under the default folder: {landed:?}"
    );
}

/// Every `.gguf` under `dir`, for the "wrote nothing" assertions.
fn ip7a2_ggufs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            ip7a2_ggufs(&p, out);
        } else if p.extension().is_some_and(|e| e == "gguf") {
            out.push(p);
        }
    }
}

/// A Hugging Face stand-in on a free loopback port: records every request as
/// `"<METHOD> <path>"` in `log` (the download must never reach it) and
/// answers 404, so a request that did happen fails as a listing error and
/// never as a success. Its thread lives as long as the test binary.
fn ip7a2_hf_stub(log: &crate::server_control::fake::Log) -> u16 {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let log = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let head_end = loop {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break None,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
                if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break Some(i + 4);
                }
            };
            if head_end.is_none() {
                continue;
            }
            let head = String::from_utf8_lossy(&raw).to_string();
            let line = head.lines().next().unwrap_or("").to_string();
            let mut parts = line.split(' ');
            log.lock().unwrap().push(format!(
                "{} {}",
                parts.next().unwrap_or(""),
                parts.next().unwrap_or("")
            ));
            let _ = write!(
                s,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\
                 Connection: close\r\n\r\n"
            );
        }
    });
    port
}

/// `pai model-profile download <spec>` on the refusing manager, in the
/// isolated child.
fn ip7a_run_download(files: Ip7aFiles, spec: &str) -> anyhow::Result<()> {
    ip7a_run(
        Ip7aServerRefused::new(files),
        &["model-profile", "download", spec],
    )
}

/// IP7a 4 (red): the delete reads the instance's server profile ONCE, and
/// the folder it acts on is the one that profile names. The command already
/// read the profile to check the refusal: `models_dir()` reads it a SECOND
/// time, and a manager that refuses that read is swallowed into the defaults,
/// so the folders pruned are the instance default's, not the profile's (the
/// download's bug, the same swallow at `server_cfg::models_dir`). The
/// fixture's profile names `<temp>/models`, the file sits in
/// `<temp>/models/models/org/Ip7a-GGUF`, and the second server-file read is
/// refused.
#[test]
fn ip7a2_c_the_delete_resolves_the_folder_from_the_read_it_already_made() {
    pai_core::isolated::isolated(
        "cli::tests::ip7a2_c_the_delete_resolves_the_folder_from_the_read_it_already_made",
        ip7a2_c_delete_phase,
    );
}

/// The body of the test above, isolated: the node's default folder is the
/// redirect's, so the delete never touches the machine's own folders (F5: the
/// profile's ModelsDir, a decoy here, is not the folder acted on).
fn ip7a2_c_delete_phase() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = tempfile::tempdir().expect("tempdir");
    pai_core::paths::redirect_for_tests(dir.path());
    let models = crate::paths::default_models_dir();
    let repo = models.join("models").join("org").join("Ip7a-GGUF");
    let model = repo.join("ip7a.gguf");
    std::fs::create_dir_all(&repo).expect("folder");
    std::fs::write(&model, b"gguf").expect("file");
    let files = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
    files.lock().unwrap().insert(
        "server@big.ini".to_string(),
        format!(
            "[Server]\nModelsDir = {}\n",
            dir.path().join("decoy").display()
        ),
    );
    files.lock().unwrap().insert(
        "models.ini".to_string(),
        format!("[ip7a]\nmodel = {}\n", model.display()),
    );
    let reads = std::sync::Arc::new(AtomicUsize::new(0));
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let client = Ip7aServerRefused {
        files,
        server_reads: reads.clone(),
        refuse_after: Some(1),
        models_dir: Ok(String::new()),
        calls: calls.clone(),
        refuse_delete: None,
    };
    ip7a_run(
        client,
        &["model-profile", "delete", "ip7a", "--delete-files", "all"],
    )
    .expect("the delete needs no second read of the server profile");
    // PLAN 26: under the manager the files verb deletes the files and the folders
    // it empties; the client removes nothing, so the folder pin moved to the manager.
    assert!(
        model.exists(),
        "the client deletes no file: the manager's files verb does"
    );
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["delete_model_profile_with_files:ip7a:model:false".to_string()]
    );
    assert_eq!(
        reads.load(Ordering::SeqCst),
        1,
        "the delete reads the instance's server profile once, the read it checks"
    );
}

/// IP7a 4 (red): the download, like the delete, reads the instance's server
/// profile ONCE, the read it checks. `models_dir()` reads it a SECOND time,
/// and a manager that refuses that read is swallowed into the defaults, so
/// the folder the files would land in is the instance default, not the one
/// the profile names. The second read refused here must change nothing: the
/// download runs on the folder of the read that answered, and reaches the
/// endpoint.
#[test]
fn ip7a2_d_the_download_reads_the_instance_server_profile_once() {
    pai_core::isolated::isolated(
        "cli::tests::ip7a2_d_the_download_reads_the_instance_server_profile_once",
        ip7a2_download_once_phase,
    );
}

fn ip7a2_download_once_phase() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let asked = crate::server_control::fake::log();
    let port = ip7a2_hf_stub(&asked);
    std::env::set_var("HF_ENDPOINT", format!("http://127.0.0.1:{port}/"));
    let (_dir, files, model, _ini) = ip7a_delete_fixture();
    let reads = std::sync::Arc::new(AtomicUsize::new(0));
    let client = Ip7aServerRefused {
        files: files.clone(),
        server_reads: reads.clone(),
        refuse_after: Some(1),
        models_dir: Ok(String::new()),
        calls: Default::default(),
        refuse_delete: None,
    };
    let r = ip7a_run(client, &["model-profile", "download", "org/Ip7a-GGUF"]);
    assert!(
        !asked.lock().unwrap().is_empty(),
        "a download whose server-profile read answered fetches the listing: {r:?}"
    );
    assert_eq!(
        reads.load(Ordering::SeqCst),
        1,
        "the download reads the instance's server profile once, the read it checks"
    );
    let mut landed: Vec<std::path::PathBuf> = Vec::new();
    ip7a2_ggufs(&crate::paths::default_models_dir(), &mut landed);
    assert!(
        landed.is_empty(),
        "the download wrote nothing under the default folder: {landed:?}"
    );
    assert!(model.exists(), "the download wrote nothing in the fixture");
}

// ── F3a: the folder the manager names, for the writes into it ───────

/// The F3a delete fixture: model profile `ip7a` with its file under
/// `<temp>/x/models/org/Ip7a-GGUF`, where the manager's `ModelsDir()` names
/// `<temp>/x` (a prune reaches only below its `models` subfolder),
/// and the instance's server profile naming `<temp>/models`, the folder the
/// profile's own rule would give.
fn f3a_delete_fixture() -> (tempfile::TempDir, Ip7aFiles, std::path::PathBuf, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir
        .path()
        .join("x")
        .join("models")
        .join("org")
        .join("Ip7a-GGUF");
    let model = folder.join("ip7a.gguf");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(&model, b"gguf").expect("file");
    let ini = format!("[ip7a]\nmodel = {}\n", model.display());
    let files = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
    {
        let mut map = files.lock().unwrap();
        map.insert(
            "server@big.ini".to_string(),
            format!(
                "[Server]\nModelsDir = {}\n",
                dir.path().join("models").display()
            ),
        );
        map.insert("models.ini".to_string(), ini.clone());
    }
    (dir, files, model, ini)
}

/// The refusing fake of the IP7a runs, its server profile readable, and
/// `ModelsDir()` answering `answer`.
fn f3a_client(
    files: &Ip7aFiles,
    answer: Result<String, pai_core::client::ClientError>,
) -> Ip7aServerRefused {
    Ip7aServerRefused {
        files: files.clone(),
        server_reads: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        refuse_after: Some(1000),
        models_dir: answer,
        calls: Default::default(),
        refuse_delete: None,
    }
}

/// F3a 3 (red): `model-profile delete --delete-files` prunes under the folder
/// the manager's `ModelsDir()` names, not the profile's: the file sits under
/// `<temp>/x/models` and the folders it empties are `<temp>/x`'s.
#[test]
fn f3a3_a_the_delete_prunes_under_the_managers_folder() {
    let (dir, files, model, _ini) = f3a_delete_fixture();
    let x = dir.path().join("x");
    let client = f3a_client(&files, Ok(x.display().to_string()));
    let calls = client.calls.clone();
    ip7a_run(
        client,
        &["model-profile", "delete", "ip7a", "--delete-files", "all"],
    )
    .expect("the delete runs through the manager's files verb");
    // PLAN 26: the manager prunes under its own ModelsDir; the client deletes nothing.
    assert!(
        model.exists(),
        "the client deletes no file: the manager's files verb does"
    );
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["delete_model_profile_with_files:ip7a:model:false".to_string()]
    );
}

/// F3a 3 (red): a failed `ModelsDir()` call ends the delete, naming the
/// refusal.
#[test]
fn f3a3_b_a_failed_models_dir_call_ends_the_delete_with_an_error() {
    let (_dir, files, _model, _ini) = ip7a_delete_fixture();
    let client = f3a_client(&files, Err(pai_core::client::ClientError::NotAuthorized));
    let e = ip7a_run(
        client,
        &["model-profile", "delete", "ip7a", "--delete-files", "all"],
    )
    .expect_err("a failed ModelsDir() call must end the delete");
    assert!(
        format!("{e:#}").contains(&pai_core::client::ClientError::NotAuthorized.text()),
        "the error must name the refusal: {e:#}"
    );
}

/// F3a 3 (red): a failed `ModelsDir()` call deletes neither the model profile
/// nor its file.
#[test]
fn f3a3_c_a_failed_models_dir_call_deletes_neither_the_profile_nor_the_file() {
    let (_dir, files, model, ini) = ip7a_delete_fixture();
    let client = f3a_client(&files, Err(pai_core::client::ClientError::NotAuthorized));
    let _ = ip7a_run(
        client,
        &["model-profile", "delete", "ip7a", "--delete-files", "all"],
    );
    let map = files.lock().unwrap();
    assert_eq!(
        map.get("models.ini").map(String::as_str),
        Some(ini.as_str()),
        "a failed call leaves the model profile in models.ini"
    );
    assert!(model.exists(), "a failed call leaves the file on disk");
}

/// F3a 2 (red): a failed `ModelsDir()` call ends the download before any
/// byte is asked for, naming the refusal, and writes no model profile.
///
/// An isolated phase, as the IP7a download runs are: the endpoint comes from
/// `HF_ENDPOINT`, read from the process environment.
#[test]
fn f3a2_a_a_failed_models_dir_call_ends_the_download_before_any_fetch() {
    pai_core::isolated::isolated(
        "cli::tests::f3a2_a_a_failed_models_dir_call_ends_the_download_before_any_fetch",
        f3a2_download_failed_phase,
    );
}

fn f3a2_download_failed_phase() {
    let asked = crate::server_control::fake::log();
    let port = ip7a2_hf_stub(&asked);
    std::env::set_var("HF_ENDPOINT", format!("http://127.0.0.1:{port}/"));
    let (_dir, files, _model, ini) = ip7a_delete_fixture();
    let client = f3a_client(&files, Err(pai_core::client::ClientError::NotAuthorized));
    let r = ip7a_run(client, &["model-profile", "download", "org/Ip7a-GGUF"]);
    let asked = asked.lock().unwrap().clone();
    assert!(
        asked.is_empty(),
        "a failed ModelsDir() call must end the download before a byte is asked for: {asked:?}"
    );
    let e = r.expect_err("a failed ModelsDir() call must end the download");
    assert!(
        format!("{e:#}").contains(&pai_core::client::ClientError::NotAuthorized.text()),
        "the error must name the refusal: {e:#}"
    );
    let map = files.lock().unwrap();
    assert_eq!(
        map.get("models.ini").map(String::as_str),
        Some(ini.as_str()),
        "the download wrote no model profile"
    );
}

/// IP7a 2 (day-one guard): an error out of `run` exits the command
/// non-zero.
#[test]
fn ip7a2_a_run_error_exits_the_command_nonzero() {
    let main = include_str!("main.rs");
    assert!(
        main.contains("std::process::exit(1)"),
        "a failed run must exit non-zero: {main}"
    );
}

// ── IP7d: `pai instance-profile` ────────────────────────────────────
//
// The seven verbs over the manager's instance profile methods, against a
// fake manager: the call each verb makes, the refusal keys each answers
// with, and the `running` and `notConverged` lines a write that re-renders
// prints. Every run here is red today: the command does not exist, so it
// stops at the parse, and `cli.toml` has no line for the two rows.

/// The pool text the fake answers, `instance-profiles.ini` verbatim: `ip7dp`
/// running `ip7dsrv`, with the entry `[ip7dp/ip7dmodel]` holding two
/// placement keys. The placement sends this text back as the revision it
/// read.
const IP7D_POOL: &str = "[default]\nServerProfile = default\n\n[ip7dp]\nServerProfile = ip7dsrv\n\n[ip7dp/ip7dmodel]\nn-gpu-layers = 20\ntensor-split = 1,1\n";

/// The entry `[ip7dp/ip7dmodel]` of [`IP7D_POOL`], as the pairs of a
/// `set_instance_profile_model` call.
const IP7D_ENTRY: [(&str, &str); 2] = [("n-gpu-layers", "20"), ("tensor-split", "1,1")];

/// The whole pool's words, for the verbs' arguments.
const IP7D_PROFILE: &str = "ip7dp";
const IP7D_SERVER: &str = "ip7dsrv";
const IP7D_MODEL: &str = "ip7dmodel";
/// The profile `instance-profile create --from` copies (CP2).
const IP7D_SOURCE: &str = "ip7dsrc";
/// The model profile of the source entry the add copies (S17d).
const IP7D_SOURCE_MODEL: &str = "ip7dsrcmodel";
/// The Shadow id the fake manager draws for an add (STEP 31 slice 3).
const IP7D_SHADOW: &str = "5a1b2c3d";

/// [`IP7D_POOL`] with `ip7dp` holding, beside its plain entry, a Shadow of
/// `ip7dmodel` named `name`.
fn ip7d_shadow_pool(name: &str) -> String {
    format!(
        "{IP7D_POOL}\n[{IP7D_PROFILE}/{IP7D_SHADOW}]\nsame-as = {IP7D_MODEL}\ndisplay-name = {name}\n"
    )
}

/// The pool with `ip7dp` holding only a Shadow of `ip7dmodel`, named
/// `Qwen3.8-27B`: no plain entry of the model.
fn ip7d_only_shadow_pool() -> String {
    format!(
        "[default]\nServerProfile = default\n\n[{IP7D_PROFILE}]\nServerProfile = {IP7D_SERVER}\n\n\
         [{IP7D_PROFILE}/{IP7D_SHADOW}]\nsame-as = {IP7D_MODEL}\ndisplay-name = Qwen3.8-27B\n"
    )
}

/// One `set_instance_profile_model` call, as the fake recorded it: the
/// command's whole entry and the text it sent as the revision.
#[derive(Clone)]
struct Ip7dEntry {
    profile: String,
    model: String,
    values: Vec<(String, String)>,
    revision: String,
}

/// One `set_instance_profile` call, as the fake recorded it: the whole text
/// of the pool it was sent as the revision (IP7e).
#[derive(Clone)]
struct Ip7eProfile {
    instance: String,
    profile: String,
    revision: String,
}

/// One `set_instance_address` call, as the fake recorded it: the host and port
/// it sent, and the whole text of the record it sent as the revision (IP7e).
/// The instance is in the recorded call, not here.
#[derive(Clone)]
struct Ip7eAddress {
    host: String,
    port: String,
    revision: String,
}

/// A manager that answers the instance profile pool and records every verb
/// it is asked for, in order. `fail` refuses every verb with one key;
/// `fail_entry` refuses the entry save alone, so a placement's stale
/// revision is seen on its own. `fail_profile` and `fail_address` do the same
/// for the two instance writes of IP7e.
struct Ip7dManager {
    calls: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    entries: std::sync::Arc<std::sync::Mutex<Vec<Ip7dEntry>>>,
    /// IP7e: the two instance writes, recorded with the text they sent.
    profiles: std::sync::Arc<std::sync::Mutex<Vec<Ip7eProfile>>>,
    addresses: std::sync::Arc<std::sync::Mutex<Vec<Ip7eAddress>>>,
    /// IP7e: the rows `instances()` answers.
    instances: Vec<pai_core::client::InstanceInfo>,
    /// IP7e: the files `read_file` answers, `instances.ini` aside.
    files: std::collections::HashMap<String, String>,
    /// What every write that re-renders answers.
    affected: pai_core::client::Affected,
    fail: Option<pai_core::client::ClientError>,
    fail_entry: Option<pai_core::client::ClientError>,
    fail_profile: Option<pai_core::client::ClientError>,
    fail_address: Option<pai_core::client::ClientError>,
    /// V4a: the rows `profile_names` answers.
    names: std::sync::Arc<std::sync::Mutex<Vec<pai_core::client::ProfileName>>>,
    /// V4a: the pool text `instance_profile` answers as its revision.
    pool: std::sync::Arc<std::sync::Mutex<String>>,
    /// V4a: what `profile_names` fails with (the names cannot be read).
    fail_names: Option<pai_core::client::ClientError>,
    /// V4b: what `delete_model_profile` fails with.
    fail_model_delete: Option<pai_core::client::ClientError>,
    /// What `status` answers per instance id; an id not named is `Inactive`.
    states: std::collections::HashMap<
        String,
        Result<pai_core::client::InstanceState, pai_core::client::ClientError>,
    >,
}

/// V4a: one row of the names a manager answers.
fn v4a_row(kind: &str, id: &str, name: &str) -> pai_core::client::ProfileName {
    pai_core::client::ProfileName {
        kind: kind.into(),
        id: id.into(),
        name: name.into(),
    }
}

/// V4a: the rows of an install where no profile has a name key: each name is
/// the id.
fn ip7d_default_names() -> Vec<pai_core::client::ProfileName> {
    [
        ("instance", IP7D_PROFILE),
        ("server", IP7D_SERVER),
        ("model", IP7D_MODEL),
        ("instance", IP7D_SOURCE),
        ("instance", IP7E_PROFILE),
        ("instance", "default"),
        ("server", "default"),
    ]
    .iter()
    .map(|(kind, id)| v4a_row(kind, id, id))
    .collect()
}

impl Ip7dManager {
    fn new() -> Self {
        Self {
            calls: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            entries: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            profiles: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            addresses: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            instances: Vec::new(),
            files: std::collections::HashMap::new(),
            affected: pai_core::client::Affected::default(),
            fail: None,
            fail_entry: None,
            fail_profile: None,
            fail_address: None,
            names: std::sync::Arc::new(std::sync::Mutex::new(ip7d_default_names())),
            pool: std::sync::Arc::new(std::sync::Mutex::new(IP7D_POOL.to_string())),
            fail_names: None,
            fail_model_delete: None,
            states: std::collections::HashMap::new(),
        }
    }
    /// V4a: the profiles named `(kind, id, name)`, instead of the defaults.
    fn with_names(self, rows: &[(&str, &str, &str)]) -> Self {
        *self.names.lock().unwrap() = rows.iter().map(|(k, i, n)| v4a_row(k, i, n)).collect();
        self
    }
    /// V4a: the pool text `instance_profile` answers.
    fn with_pool(self, text: &str) -> Self {
        *self.pool.lock().unwrap() = text.to_string();
        self
    }
    /// V4a: the names cannot be read: `profile_names` fails with `e`.
    fn refusing_names(mut self, e: pai_core::client::ClientError) -> Self {
        self.fail_names = Some(e);
        self
    }
    /// V4b: refuses `delete_model_profile` with `e`.
    fn refusing_model_delete(mut self, e: pai_core::client::ClientError) -> Self {
        self.fail_model_delete = Some(e);
        self
    }
    /// Answers `affected` to every write that re-renders.
    fn with_affected(mut self, affected: pai_core::client::Affected) -> Self {
        self.affected = affected;
        self
    }
    /// Answers `instances()` with `rows` (IP7e).
    fn with_instances(mut self, rows: Vec<pai_core::client::InstanceInfo>) -> Self {
        self.instances = rows;
        self
    }
    /// Answers `read_file` of `name` with `text` (IP7e).
    fn with_file(mut self, name: &str, text: &str) -> Self {
        self.files.insert(name.to_string(), text.to_string());
        self
    }
    /// Refuses every verb, the way the manager refuses a caller without
    /// `configure`, a name that is not there, a compare that lost.
    fn refusing(mut self, e: pai_core::client::ClientError) -> Self {
        self.fail = Some(e);
        self
    }
    /// Refuses the entry save alone.
    fn refusing_entry(mut self, e: pai_core::client::ClientError) -> Self {
        self.fail_entry = Some(e);
        self
    }
    /// Refuses the instance's profile switch alone (IP7e).
    fn refusing_profile(mut self, e: pai_core::client::ClientError) -> Self {
        self.fail_profile = Some(e);
        self
    }
    /// Refuses the instance's address write alone (IP7e).
    fn refusing_address(mut self, e: pai_core::client::ClientError) -> Self {
        self.fail_address = Some(e);
        self
    }
    fn call(&self, what: &str) {
        self.calls.lock().unwrap().push(what.to_string());
    }
    fn refused(&self) -> Result<(), pai_core::client::ClientError> {
        self.fail.as_ref().map_or(Ok(()), |e| Err(e.clone()))
    }
}

impl Ip7dManager {
    /// The plain add, recorded with the name it was sent (STEP 31 slice 3).
    fn add_model(
        &self,
        profile: &str,
        model: &str,
        name: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call(&format!(
            "add_instance_profile_shadow {profile} {model} {name}"
        ));
        self.refused()?;
        Ok(self.affected.clone())
    }
    /// S17d: the copy is recorded with the four ids it sent, and answers the
    /// affected answer like the plain add.
    fn add_model_from(
        &self,
        profile: &str,
        model: &str,
        from_profile: &str,
        from_model: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call(&format!(
            "add_instance_profile_model_from {profile} {model} {from_profile} {from_model}"
        ));
        self.refused()?;
        Ok(self.affected.clone())
    }
}

impl pai_core::client::ManagerClient for Ip7dManager {
    fn set_instance_group(
        &self,
        instance: &str,
        group: &str,
    ) -> Result<(), pai_core::client::ClientError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("set_instance_group {instance} [{group}]"));
        Ok(())
    }
    fn set_instance_gateway_start(
        &self,
        instance: &str,
        on: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("set_instance_gateway_start {instance} {on}"));
        Ok(())
    }
    fn linked_files(
        &self,
        profile: &str,
    ) -> Result<Vec<pai_core::client::LinkedFileRow>, pai_core::client::ClientError> {
        manager_linked_files(
            &self.files.get("models.ini").cloned().unwrap_or_default(),
            profile,
        )
    }
    fn list_instances(&self) -> Result<Vec<String>, pai_core::client::ClientError> {
        Ok(vec!["default".into()])
    }
    fn status(
        &self,
        id: &str,
    ) -> Result<pai_core::client::InstanceState, pai_core::client::ClientError> {
        self.states
            .get(id)
            .cloned()
            .unwrap_or(Ok(pai_core::client::InstanceState::Inactive))
    }
    fn start(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Ok(())
    }
    fn stop(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Ok(())
    }
    fn restart(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Ok(())
    }
    fn read_file(
        &self,
        name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, pai_core::client::ClientError> {
        self.call(&format!("read_file {name}"));
        self.refused()?;
        if name == "instances.ini" {
            return Ok(Some(pai_core::client::ManagerFile {
                text: self
                    .files
                    .get(name)
                    .map_or(IP7E_RECORD, String::as_str)
                    .into(),
                withheld: false,
            }));
        }
        Ok(self
            .files
            .get(name)
            .map(|text| pai_core::client::ManagerFile {
                text: text.clone(),
                withheld: false,
            }))
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Ok(())
    }
    fn models_dir(&self) -> Result<String, pai_core::client::ClientError> {
        Ok(String::new())
    }
    fn delete_model_profile(
        &self,
        profile: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call(&format!("delete_model_profile {profile}"));
        if let Some(e) = &self.fail_model_delete {
            return Err(e.clone());
        }
        Ok(self.affected.clone())
    }
    fn delete_model_profile_with_files(
        &self,
        profile: &str,
        _roles: &[pai_core::linked_files::Role],
        _even_if_shared: bool,
    ) -> Result<pai_core::client::DeletedFiles, pai_core::client::ClientError> {
        self.call(&format!("delete_model_profile_with_files {profile}"));
        if let Some(e) = &self.fail_model_delete {
            return Err(e.clone());
        }
        Ok(pai_core::client::DeletedFiles {
            outcome: pai_core::linked_files::Outcome::default(),
            outside: Vec::new(),
            kept: Vec::new(),
        })
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, pai_core::client::ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(
        &self,
        _id: &str,
        _enabled: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Ok(())
    }
    fn authenticate(
        &self,
        _user: &str,
        _password: &str,
    ) -> Result<(bool, bool), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn instance_profiles(
        &self,
    ) -> Result<Vec<pai_core::client::InstanceProfileInfo>, pai_core::client::ClientError> {
        self.call("instance_profiles");
        self.refused()?;
        Ok(vec![
            pai_core::client::InstanceProfileInfo {
                id: "default".into(),
                server_profile: "default".into(),
                entries: vec![],
                revision: String::new(),
            },
            pai_core::client::InstanceProfileInfo {
                id: IP7D_PROFILE.into(),
                server_profile: IP7D_SERVER.into(),
                entries: vec![IP7D_MODEL.into()],
                revision: String::new(),
            },
        ])
    }
    fn instance_profile(
        &self,
        profile: &str,
    ) -> Result<pai_core::client::InstanceProfileInfo, pai_core::client::ClientError> {
        self.call(&format!("instance_profile {profile}"));
        self.refused()?;
        Ok(pai_core::client::InstanceProfileInfo {
            id: profile.to_string(),
            server_profile: IP7D_SERVER.into(),
            entries: vec![IP7D_MODEL.into()],
            revision: self.pool.lock().unwrap().clone(),
        })
    }
    fn create_instance_profile(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<(), pai_core::client::ClientError> {
        self.call(&format!(
            "create_instance_profile {profile} {server_profile}"
        ));
        self.refused()
    }
    fn copy_instance_profile(
        &self,
        from: &str,
        profile: &str,
    ) -> Result<(), pai_core::client::ClientError> {
        self.call(&format!("copy_instance_profile {from} {profile}"));
        self.refused()
    }
    fn delete_instance_profile(&self, profile: &str) -> Result<(), pai_core::client::ClientError> {
        self.call(&format!("delete_instance_profile {profile}"));
        self.refused()
    }
    fn set_instance_profile_server(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call(&format!(
            "set_instance_profile_server {profile} {server_profile}"
        ));
        self.refused()?;
        Ok(self.affected.clone())
    }
    fn add_instance_profile_shadow(
        &self,
        profile: &str,
        original: &str,
        name: &str,
        from_profile: &str,
        from_entry: &str,
    ) -> Result<(String, pai_core::client::Affected), pai_core::client::ClientError> {
        // The manager's judgements before its write: the name's charset (an
        // empty name too), then the name another Shadow of the profile holds.
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(pai_core::client::ClientError::Invalid(
                pai_core::checks::Refusal {
                    key: "invalid-model-profile-id",
                    values: vec![name.to_string()],
                },
            ));
        }
        let taken = pai_core::instance_profiles::parse(&self.pool.lock().unwrap())
            .into_iter()
            .filter(|p| p.id.eq_ignore_ascii_case(profile))
            .flat_map(|p| p.entries)
            .any(|e| e.name.is_some_and(|held| held.eq_ignore_ascii_case(name)));
        if taken {
            return Err(pai_core::client::ClientError::Invalid(
                pai_core::checks::Refusal {
                    key: "profile-name-taken",
                    values: vec![name.to_string()],
                },
            ));
        }
        let affected = if from_profile.is_empty() {
            self.add_model(profile, original, name)?
        } else {
            self.add_model_from(profile, original, from_profile, from_entry)?
        };
        // The manager's write: the Shadow `[profile/SHADOW]`, `same-as` the
        // original and `display-name` the name.
        let mut text = self.pool.lock().unwrap().clone();
        text.push_str(&format!(
            "\n[{profile}/{IP7D_SHADOW}]\nsame-as = {original}\ndisplay-name = {name}\n"
        ));
        *self.pool.lock().unwrap() = text;
        Ok((IP7D_SHADOW.to_string(), affected))
    }
    fn remove_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call(&format!("remove_instance_profile_model {profile} {model}"));
        self.refused()?;
        Ok(self.affected.clone())
    }
    fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        revision: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call("set_instance_profile_model");
        self.entries.lock().unwrap().push(Ip7dEntry {
            profile: profile.to_string(),
            model: model.to_string(),
            values: values.to_vec(),
            revision: revision.to_string(),
        });
        if let Some(e) = &self.fail_entry {
            return Err(e.clone());
        }
        self.refused()?;
        Ok(self.affected.clone())
    }
    // ── V4a: the names, and the create by name ─────────────────────
    /// The rows of the names: read, not recorded, as `instance_profiles` is.
    fn profile_names(
        &self,
    ) -> Result<Vec<pai_core::client::ProfileName>, pai_core::client::ClientError> {
        if let Some(e) = &self.fail_names {
            return Err(e.clone());
        }
        Ok(self.names.lock().unwrap().clone())
    }
    /// V4a: the create by name is recorded with the name and the ids it sent;
    /// the manager draws `ip7ddrawn`.
    fn create_instance_profile_named(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
    ) -> Result<String, pai_core::client::ClientError> {
        self.call(&format!(
            "create_instance_profile_named name={name} server={server_profile} from={from}"
        ));
        self.refused()?;
        Ok("ip7ddrawn".into())
    }
    /// S20b-4: the create that carries, recorded with the name, the server
    /// profile, the source and the carry list as sent; it answers the drawn id
    /// as the create by name does.
    fn create_instance_profile_named_carrying(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
        carry: &[&str],
    ) -> Result<String, pai_core::client::ClientError> {
        self.call(&format!(
            "create_instance_profile_named_carrying name={name} server={server_profile} from={from} carry=[{}]",
            carry.join(",")
        ));
        self.refused()?;
        Ok("ip7ddrawn".into())
    }
    // ── IP7e: the instances' record, and the two writes of a row ──────
    fn instances(
        &self,
    ) -> Result<Vec<pai_core::client::InstanceInfo>, pai_core::client::ClientError> {
        self.refused()?;
        Ok(self.instances.clone())
    }
    fn set_instance_profile(
        &self,
        instance: &str,
        profile: &str,
        revision: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call(&format!(
            "set_instance_profile {instance} {profile} {}",
            if revision.is_empty() {
                "no-revision"
            } else {
                "revision"
            }
        ));
        self.profiles.lock().unwrap().push(Ip7eProfile {
            instance: instance.to_string(),
            profile: profile.to_string(),
            revision: revision.to_string(),
        });
        if let Some(e) = &self.fail_profile {
            return Err(e.clone());
        }
        self.refused()?;
        Ok(self.affected.clone())
    }
    fn set_instance_address(
        &self,
        instance: &str,
        host: &str,
        port: &str,
        revision: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call(&format!(
            "set_instance_address {instance} {host} {port} {}",
            if revision.is_empty() {
                "no-revision"
            } else {
                "revision"
            }
        ));
        self.addresses.lock().unwrap().push(Ip7eAddress {
            host: host.to_string(),
            port: port.to_string(),
            revision: revision.to_string(),
        });
        if let Some(e) = &self.fail_address {
            return Err(e.clone());
        }
        self.refused()?;
        Ok(self.affected.clone())
    }
    /// BL5: `SetInstanceBind`, recorded with its bind, port, flag and revision.
    fn set_instance_bind(
        &self,
        instance: &str,
        bind: &str,
        port: &str,
        dynamic: bool,
        revision: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.call(&format!(
            "set_instance_bind {instance} bind={bind} port={port} dynamic={dynamic} {}",
            if revision.is_empty() {
                "no-revision"
            } else {
                "revision"
            }
        ));
        self.refused()?;
        Ok(self.affected.clone())
    }
}

/// Run `args` (the words after `pai`) on `client`, on this thread's backend.
fn ip7d_run(client: Ip7dManager, args: &[&str]) -> anyhow::Result<()> {
    let _no_config = pai_core::paths::no_machine_config();
    use crate::server_control::{Backend, Client, ManagerBackend};
    let client = std::sync::Mutex::new(Some(client));
    let b = Backend::Manager(ManagerBackend::new(Box::new(move || {
        let c = client.lock().unwrap().take().expect("connected twice");
        Ok(Box::new(c) as Client)
    })));
    crate::server_control::fake::scoped(b, || {
        let mut argv = vec!["pai"];
        argv.extend_from_slice(args);
        let cli = Cli::try_parse_from(argv).expect("IP7d: `pai instance-profile` parses");
        crate::cli::run(cli)
    })
}

/// The words `args` print, run on `client` in a child process of this test
/// binary: the CLI prints to the process's stdout, and taking that over in a
/// test process is the unstable `std::io::set_output_capture`, so the
/// printing is seen from outside. The child runs `body` and answers `None`
/// (the parent asserts); the parent spawns the child and answers what it
/// printed.
fn ip7d_out(
    test_path: &str,
    client: impl Send + FnOnce() -> Ip7dManager,
    args: &[&str],
) -> Option<String> {
    const MARKER: &str = "PAI_IP7D_CHILD";
    if std::env::var(MARKER).is_ok_and(|m| m == test_path) {
        ip7d_run(client(), args).expect("the child runs the verb");
        return None;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", test_path, "--nocapture"])
        .env(MARKER, test_path)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child for {test_path} did not run exactly one passing test (exit {:?}):\n{stdout}{stderr}",
        run.status.code()
    );
    Some(stdout)
}

/// The lines a write that re-renders prints for `affected`: one per running
/// instance, with the restart command, and one per instance whose render the
/// write did not leave, with the text of the check that stopped it. Pinned to
/// keys of `cli.toml`: `strings::fill` gives back a missing key, so this
/// fails while the strings are not there.
fn ip7d_affected_lines(affected: &pai_core::client::Affected) -> Vec<String> {
    let mut out = Vec::new();
    for id in &affected.running {
        let key = "instance-profile-running";
        // {1} is the command's value, unquoted: the template quotes it.
        let line = strings::fill(key, &[id, id]);
        assert!(!line.starts_with(key), "cli.toml has no {key}: {line:?}");
        out.push(line);
    }
    for row in &affected.not_converged {
        let args: Vec<&dyn std::fmt::Display> = row
            .args
            .iter()
            .map(|a| a as &dyn std::fmt::Display)
            .collect();
        let reason = strings::fill(&row.key, &args);
        let key = "instance-profile-not-converged";
        let line = strings::fill(key, &[&row.instance, &reason]);
        assert!(!line.starts_with(key), "cli.toml has no {key}: {line:?}");
        out.push(line);
    }
    out
}

/// A write whose render left `default` running on the old pair and one
/// instance refused: the answer every re-rendering verb prints.
fn ip7d_affected() -> pai_core::client::Affected {
    pai_core::client::Affected {
        running: vec!["default".into()],
        not_converged: vec![pai_core::client::NotConvergedRow {
            instance: "ip7dother".into(),
            key: "instance-no-model-profiles".into(),
            args: vec!["ip7dother".into()],
        }],
    }
}

// ── list, show ──────────────────────────────────────────────────────

#[test]
fn ip7d_list_prints_the_pool_of_profiles() {
    let out = ip7d_out(
        "cli::tests::ip7d_list_prints_the_pool_of_profiles",
        Ip7dManager::new,
        &["instance-profile", "list"],
    );
    let Some(out) = out else { return };
    for word in [IP7D_PROFILE, IP7D_SERVER, IP7D_MODEL] {
        assert!(out.contains(word), "{word} is not in the list:\n{out}");
    }
}

#[test]
fn ip7d_show_prints_the_sections_as_ini() {
    let out = ip7d_out(
        "cli::tests::ip7d_show_prints_the_sections_as_ini",
        Ip7dManager::new,
        &["instance-profile", "show", IP7D_PROFILE],
    );
    let Some(out) = out else { return };
    for line in [
        &format!("[{IP7D_PROFILE}]"),
        &format!("ServerProfile = {IP7D_SERVER}"),
        &format!("[{IP7D_PROFILE}/{IP7D_MODEL}]"),
        "n-gpu-layers = 20",
    ] {
        assert!(out.contains(line), "{line:?} is not in the show:\n{out}");
    }
}

#[test]
fn ip7d_show_of_a_profile_that_is_not_there_says_so() {
    use pai_core::client::ClientError;
    let c = Ip7dManager::new().refusing(ClientError::NoInstanceProfile(IP7D_PROFILE.into()));
    let e = ip7d_run(c, &["instance-profile", "show", IP7D_PROFILE]).expect_err("refused");
    assert!(
        format!("{e:#}").contains(&ClientError::NoInstanceProfile(IP7D_PROFILE.into()).text()),
        "{e:#}"
    );
}

// ── create, delete ──────────────────────────────────────────────────

#[test]
fn ip7d_create_sends_the_profile_and_the_server_profile() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--server",
            IP7D_SERVER,
        ],
    )
    .expect("create");
    // V4a: the create by name, with the server profile's id.
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "create_instance_profile_named name={IP7D_PROFILE} server={IP7D_SERVER} from="
        )]
    );
}

#[test]
fn ip7d_create_needs_the_server_profile() {
    use clap::Parser;
    let good = Cli::try_parse_from([
        "pai",
        "instance-profile",
        "create",
        IP7D_PROFILE,
        "--server",
        IP7D_SERVER,
    ]);
    assert!(good.is_ok(), "the whole create does not parse");
    assert!(
        Cli::try_parse_from(["pai", "instance-profile", "create", IP7D_PROFILE]).is_err(),
        "a create with no server profile is a usage error"
    );
}

#[test]
fn ip7d_create_over_an_existing_profile_names_it() {
    use pai_core::client::ClientError;
    let c = Ip7dManager::new().refusing(ClientError::InstanceProfileExists(IP7D_PROFILE.into()));
    let e = ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--server",
            IP7D_SERVER,
        ],
    )
    .expect_err("refused");
    assert!(
        format!("{e:#}").contains(&ClientError::InstanceProfileExists(IP7D_PROFILE.into()).text()),
        "{e:#}"
    );
}

// ── create as a copy (CP2: brief 26 §12 CP.0, ARCHITECTURE.md) ──────

/// CP2: `pai instance-profile create <p> --from <q>` copies: the manager's
/// `CopyInstanceProfile` is asked with the source first and the new profile
/// second, as `CopyInstanceProfile(from, profile)` reads, and no create.
#[test]
fn ip7d_create_from_a_source_copies_it() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--from",
            IP7D_SOURCE,
        ],
    )
    .expect("create --from");
    // V4a: the copy is a create by name that names the source's id.
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "create_instance_profile_named name={IP7D_PROFILE} server= from={IP7D_SOURCE}"
        )]
    );
}

/// CP2: `--from` stands on its own: the create parses without `--server`.
#[test]
fn ip7d_create_from_needs_no_server_profile() {
    use clap::Parser;
    let parsed = Cli::try_parse_from([
        "pai",
        "instance-profile",
        "create",
        IP7D_PROFILE,
        "--from",
        IP7D_SOURCE,
    ]);
    assert!(parsed.is_ok(), "create --from does not parse");
    assert!(
        Cli::try_parse_from(["pai", "instance-profile", "create", IP7D_PROFILE]).is_err(),
        "a create naming no source is a usage error"
    );
}

/// CP2: `--from` beside `--server` names two sources, and one create takes
/// one: a usage error, so the CLI never sends the pair the bff refuses 422
/// `instance-profile-bad-source`.
#[test]
fn ip7d_create_refuses_a_source_beside_a_server_profile() {
    use clap::Parser;
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--server",
            IP7D_SERVER,
            "--from",
            IP7D_SOURCE,
        ])
        .is_err(),
        "both sources at once is a usage error"
    );
}

/// CP2: the source is not in the pool: the manager's refusal is the words the
/// command answers, its key untouched.
#[test]
fn ip7d_create_from_a_source_that_is_not_there_names_it() {
    use pai_core::client::ClientError;
    let c = Ip7dManager::new().refusing(ClientError::NoInstanceProfile(IP7D_SOURCE.into()));
    let e = ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--from",
            IP7D_SOURCE,
        ],
    )
    .expect_err("refused");
    assert!(
        format!("{e:#}").contains(&ClientError::NoInstanceProfile(IP7D_SOURCE.into()).text()),
        "{e:#}"
    );
}

// ── S20b-4: the copy carries a chosen subset ─────────────────────────
//
// `--model-profile` on `instance-profile create --from`: each occurrence is
// one entry of the source to carry, resolved by name or id as the positional
// arguments are, the list sent as given (the manager renders the source's
// order), and zero occurrences leaving today's create by name (pinned by
// `ip7d_create_from_a_source_copies_it`, which stays green). Every run with
// the flag is red today: the flag does not exist, so it stops at the parse.

#[test]
fn s20b4_create_model_profile_needs_from() {
    use clap::Parser;
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--from",
            IP7D_SOURCE,
            "--model-profile",
            IP7D_MODEL,
        ])
        .is_ok(),
        "the flag beside --from parses"
    );
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--model-profile",
            IP7D_MODEL,
        ])
        .is_err(),
        "the flag without --from is a usage error"
    );
}

#[test]
fn s20b4_create_model_profile_resolves_names_to_ids() {
    let c = v4a_named();
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            "Copy",
            "--from",
            "Source",
            "--model-profile",
            "Qwen 7B",
        ],
    )
    .expect("the carry runs");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "create_instance_profile_named_carrying name=Copy server= from={IP7D_SOURCE} carry=[{IP7D_MODEL}]"
        )],
        "the model profile's id reaches the manager, not its name"
    );
}

#[test]
fn s20b4_create_model_profile_passes_the_list_as_given() {
    let c = Ip7dManager::new().with_names(&[
        ("instance", IP7D_SOURCE, IP7D_SOURCE),
        ("model", "mb", "Bee"),
        ("model", "ma", "Ay"),
    ]);
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--from",
            IP7D_SOURCE,
            "--model-profile",
            "mb",
            "--model-profile",
            "ma",
        ],
    )
    .expect("the carry runs");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "create_instance_profile_named_carrying name={IP7D_PROFILE} server= from={IP7D_SOURCE} carry=[mb,ma]"
        )],
        "the list goes as the caller listed it, order and all"
    );
}

#[test]
fn s20b4_create_model_profile_of_a_name_that_is_not_there_sends_no_write() {
    let c = v4a_named();
    let calls = c.calls.clone();
    let e = ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            "Copy",
            "--from",
            "Source",
            "--model-profile",
            "nosuch",
        ],
    )
    .expect_err("a name that is not there");
    let msg = format!("{e:#}");
    assert!(
        !msg.contains("profile-no-match"),
        "cli.toml has no profile-no-match: {msg}"
    );
    assert!(
        calls.lock().unwrap().is_empty(),
        "the resolution stops before the verb: {:?}",
        calls.lock().unwrap()
    );
}

#[test]
fn s20b4_create_model_profile_second_unresolved_sends_no_write() {
    let c = Ip7dManager::new().with_names(&[
        ("instance", IP7D_SOURCE, IP7D_SOURCE),
        ("model", "mb", "Bee"),
    ]);
    let calls = c.calls.clone();
    let e = ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--from",
            IP7D_SOURCE,
            "--model-profile",
            "mb",
            "--model-profile",
            "nosuch",
        ],
    )
    .expect_err("the second name that is not there");
    let msg = format!("{e:#}");
    assert!(
        msg.contains("no model profile is called `nosuch`. The model profiles are: Bee"),
        "the filled profile-no-match text: {msg}"
    );
    assert!(!msg.contains("profile-no-match"), "the raw key: {msg}");
    assert!(
        calls.lock().unwrap().is_empty(),
        "the resolution stops before the verb: {:?}",
        calls.lock().unwrap()
    );
}

#[test]
fn s20b4_create_carry_prints_the_copied_line() {
    let out = ip7d_out(
        "cli::tests::s20b4_create_carry_prints_the_copied_line",
        Ip7dManager::new,
        &[
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--from",
            IP7D_SOURCE,
            "--model-profile",
            IP7D_MODEL,
        ],
    );
    let Some(out) = out else { return };
    let line = strings::fill("instance-profile-copied", &[&IP7D_PROFILE, &IP7D_SOURCE]);
    assert!(!line.starts_with("instance-profile-copied"), "{line:?}");
    assert!(out.contains(&line), "{line:?} is not printed:\n{out}");
}

#[test]
fn ip7d_delete_removes_the_profile() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "delete", IP7D_PROFILE]).expect("delete");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!("delete_instance_profile {IP7D_PROFILE}")]
    );
}

#[test]
fn ip7d_delete_of_the_profile_an_instance_runs_names_the_instance() {
    use pai_core::client::ClientError;
    let in_use = ClientError::InstanceProfileInUse(IP7D_PROFILE.into(), "default".into());
    let c = Ip7dManager::new().refusing(in_use.clone());
    let e = ip7d_run(c, &["instance-profile", "delete", IP7D_PROFILE]).expect_err("refused");
    assert!(format!("{e:#}").contains(&in_use.text()), "{e:#}");
}

// ── server, add, remove ─────────────────────────────────────────────

#[test]
fn ip7d_server_switches_the_server_profile() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &["instance-profile", "server", IP7D_PROFILE, IP7D_SERVER],
    )
    .expect("server");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "set_instance_profile_server {IP7D_PROFILE} {IP7D_SERVER}"
        )]
    );
}

#[test]
fn ip7d_server_of_a_server_profile_that_is_not_there_says_so() {
    use pai_core::client::ClientError;
    let missing = ClientError::NoServerProfile(IP7D_SERVER.into());
    let c = Ip7dManager::new().refusing(missing.clone());
    let e = ip7d_run(
        c,
        &["instance-profile", "server", IP7D_PROFILE, IP7D_SERVER],
    )
    .expect_err("refused");
    assert!(format!("{e:#}").contains(&missing.text()), "{e:#}");
}

#[test]
fn ip7d_add_gives_the_profile_the_model() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "add", IP7D_PROFILE, IP7D_MODEL]).expect("add");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "add_instance_profile_shadow {IP7D_PROFILE} {IP7D_MODEL} {IP7D_MODEL}"
        )]
    );
}

#[test]
fn ip7d_add_with_a_name_another_shadow_holds_is_the_managers_refusal() {
    use pai_core::checks::Refusal;
    use pai_core::client::ClientError;
    let taken = ClientError::Invalid(Refusal {
        key: "profile-name-taken",
        values: vec!["Qwen3.8-27B".into()],
    });
    let c = Ip7dManager::new().with_pool(&ip7d_shadow_pool("Qwen3.8-27B"));
    let e = ip7d_run(
        c,
        &[
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--name",
            "Qwen3.8-27B",
        ],
    )
    .expect_err("refused");
    assert!(format!("{e:#}").contains(&taken.text()), "{e:#}");
}

#[test]
fn ip7d_remove_takes_the_model_away() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "remove", IP7D_PROFILE, IP7D_MODEL]).expect("remove");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "remove_instance_profile_model {IP7D_PROFILE} {IP7D_MODEL}"
        )]
    );
}

#[test]
fn ip7d_add_prints_the_running_and_the_not_converged() {
    let out = ip7d_out(
        "cli::tests::ip7d_add_prints_the_running_and_the_not_converged",
        || Ip7dManager::new().with_affected(ip7d_affected()),
        &["instance-profile", "add", IP7D_PROFILE, IP7D_MODEL],
    );
    let Some(out) = out else { return };
    for line in &ip7d_affected_lines(&ip7d_affected()) {
        assert!(out.contains(line), "{line:?} is not printed:\n{out}");
    }
}

// ── S17d: the add's source pair ─────────────────────────────────────

#[test]
fn s17d_add_needs_both_source_flags() {
    use clap::Parser;
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--from-profile",
            IP7D_SOURCE,
            "--from-model",
            IP7D_SOURCE_MODEL,
        ])
        .is_ok(),
        "the pair parses"
    );
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--from-profile",
            IP7D_SOURCE,
        ])
        .is_err(),
        "--from-profile alone is a usage error"
    );
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--from-model",
            IP7D_SOURCE_MODEL,
        ])
        .is_err(),
        "--from-model alone is a usage error"
    );
}

#[test]
fn s17d_add_copies_the_source_entry_the_names_point_at() {
    let c = Ip7dManager::new().with_names(&[
        ("instance", IP7D_PROFILE, "dstprofile"),
        ("model", IP7D_MODEL, "dstmodel"),
        ("instance", IP7D_SOURCE, "srcprofile"),
        ("model", IP7D_SOURCE_MODEL, "srcmodel"),
    ]);
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "add",
            "dstprofile",
            "dstmodel",
            "--from-profile",
            "srcprofile",
            "--from-model",
            "srcmodel",
        ],
    )
    .expect("the copy runs");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "add_instance_profile_model_from {IP7D_PROFILE} {IP7D_MODEL} {IP7D_SOURCE} {IP7D_SOURCE_MODEL}"
        )],
        "the four resolved ids reach the manager"
    );
}

#[test]
fn s17d_add_prints_the_running_and_the_not_converged() {
    let out = ip7d_out(
        "cli::tests::s17d_add_prints_the_running_and_the_not_converged",
        || {
            Ip7dManager::new()
                .with_names(&[
                    ("instance", IP7D_PROFILE, IP7D_PROFILE),
                    ("server", IP7D_SERVER, IP7D_SERVER),
                    ("model", IP7D_MODEL, IP7D_MODEL),
                    ("instance", IP7D_SOURCE, IP7D_SOURCE),
                    ("model", IP7D_SOURCE_MODEL, IP7D_SOURCE_MODEL),
                ])
                .with_affected(ip7d_affected())
        },
        &[
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--from-profile",
            IP7D_SOURCE,
            "--from-model",
            IP7D_SOURCE_MODEL,
        ],
    );
    let Some(out) = out else { return };
    for line in &ip7d_affected_lines(&ip7d_affected()) {
        assert!(out.contains(line), "{line:?} is not printed:\n{out}");
    }
}

#[test]
fn s17d_add_without_the_flags_is_the_plain_add() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "add", IP7D_PROFILE, IP7D_MODEL]).expect("add");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "add_instance_profile_shadow {IP7D_PROFILE} {IP7D_MODEL} {IP7D_MODEL}"
        )]
    );
}

// ── placement ───────────────────────────────────────────────────────

/// The entry `[ip7dp/ip7dmodel]` with `changes` applied: the pairs of the
/// text in the text's order, a key of `changes` carrying the new value, a
/// key the entry has and `changes` names with an empty value gone, and every
/// key of `changes` the text has not appended last.
fn ip7d_entry_with(changes: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, v) in IP7D_ENTRY {
        match changes.iter().find(|(ck, _)| *ck == k) {
            Some((_, "")) => continue,
            Some((_, nv)) => out.push((k.to_string(), nv.to_string())),
            None => out.push((k.to_string(), v.to_string())),
        }
    }
    out.extend(
        changes
            .iter()
            .filter(|(k, v)| !IP7D_ENTRY.iter().any(|(ek, _)| *ek == *k) && !v.is_empty())
            .map(|(k, v)| (k.to_string(), v.to_string())),
    );
    out
}

/// `pai instance-profile placement ip7dp ip7dmodel <changes>`.
fn ip7d_placement(c: Ip7dManager, changes: &[&str]) -> anyhow::Result<()> {
    let mut args = vec!["instance-profile", "placement", IP7D_PROFILE, IP7D_MODEL];
    args.extend_from_slice(changes);
    ip7d_run(c, &args)
}

#[test]
fn ip7d_placement_sends_the_entry_with_the_change_applied() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    let saved = c.entries.clone();
    ip7d_placement(c, &["n-gpu-layers=35"]).expect("placement");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [
            format!("instance_profile {IP7D_PROFILE}"),
            "set_instance_profile_model".to_string()
        ],
        "the entry is read from the pool text, then saved"
    );
    let rows = saved.lock().unwrap();
    assert_eq!(rows.len(), 1, "one save");
    let row = &rows[0];
    assert_eq!(row.profile, IP7D_PROFILE);
    assert_eq!(row.model, IP7D_MODEL);
    assert_eq!(
        row.values,
        ip7d_entry_with(&[("n-gpu-layers", "35")]),
        "the whole entry, the changed key carrying the new value"
    );
    assert_eq!(
        row.revision, IP7D_POOL,
        "the text just read, as the revision"
    );
}

#[test]
fn ip7d_placement_appends_a_key_the_entry_has_not() {
    let c = Ip7dManager::new();
    let saved = c.entries.clone();
    ip7d_placement(c, &["moe-cache-mib=2048"]).expect("placement");
    let rows = saved.lock().unwrap();
    assert_eq!(
        rows[0].values,
        ip7d_entry_with(&[("moe-cache-mib", "2048")]),
        "the new key joins the entry, the keys it has stay"
    );
}

#[test]
fn ip7d_placement_removes_the_key_named_with_no_value() {
    let c = Ip7dManager::new();
    let saved = c.entries.clone();
    ip7d_placement(c, &["tensor-split="]).expect("placement");
    let rows = saved.lock().unwrap();
    assert_eq!(
        rows[0].values,
        ip7d_entry_with(&[("tensor-split", "")]),
        "the key named with no value leaves the entry"
    );
}

#[test]
fn ip7d_placement_of_an_entry_that_is_not_there_says_so() {
    use pai_core::checks::Refusal;
    use pai_core::client::ClientError;
    let missing = ClientError::Invalid(Refusal {
        key: "no-instance-profile-model",
        values: vec![IP7D_PROFILE.into(), IP7D_MODEL.into()],
    });
    let c = Ip7dManager::new().refusing_entry(missing.clone());
    let e = ip7d_placement(c, &["n-gpu-layers=35"]).expect_err("refused");
    assert!(format!("{e:#}").contains(&missing.text()), "{e:#}");
}

#[test]
fn ip7d_placement_a_stale_revision_is_reported_never_retried() {
    use pai_core::client::ClientError;
    let c = Ip7dManager::new().refusing_entry(ClientError::Changed);
    let calls = c.calls.clone();
    let e = ip7d_placement(c, &["n-gpu-layers=35"]).expect_err("stale");
    assert!(
        format!("{e:#}").contains(&ClientError::Changed.text()),
        "{e:#}"
    );
    assert_eq!(
        calls.lock().unwrap().clone(),
        [
            format!("instance_profile {IP7D_PROFILE}"),
            "set_instance_profile_model".to_string()
        ],
        "the pool is read once and the save is sent once: no re-read, no retry"
    );
}

#[test]
fn ip7d_placement_prints_the_running_and_the_not_converged() {
    let out = ip7d_out(
        "cli::tests::ip7d_placement_prints_the_running_and_the_not_converged",
        || Ip7dManager::new().with_affected(ip7d_affected()),
        &[
            "instance-profile",
            "placement",
            IP7D_PROFILE,
            IP7D_MODEL,
            "n-gpu-layers=35",
        ],
    );
    let Some(out) = out else { return };
    for line in &ip7d_affected_lines(&ip7d_affected()) {
        assert!(out.contains(line), "{line:?} is not printed:\n{out}");
    }
}

// ── every verb, with no manager ─────────────────────────────────────

#[test]
fn ip7d_every_verb_with_no_manager_says_so() {
    use pai_core::client::ClientError;
    let verbs: [&[&str]; 7] = [
        &["instance-profile", "list"],
        &["instance-profile", "show", IP7D_PROFILE],
        &[
            "instance-profile",
            "create",
            IP7D_PROFILE,
            "--server",
            IP7D_SERVER,
        ],
        &["instance-profile", "delete", IP7D_PROFILE],
        &["instance-profile", "server", IP7D_PROFILE, IP7D_SERVER],
        &["instance-profile", "add", IP7D_PROFILE, IP7D_MODEL],
        &["instance-profile", "remove", IP7D_PROFILE, IP7D_MODEL],
    ];
    for verb in verbs {
        let c = Ip7dManager::new().refusing(ClientError::Unavailable);
        let e = ip7d_run(c, verb).expect_err("no manager");
        assert!(
            format!("{e:#}").contains(&ClientError::Unavailable.text()),
            "{verb:?}: {e:#}"
        );
    }
}

// ── IP7e: `pai instance list|profile|address` ───────────────────────
//
// The three verbs over the manager's record of the instances, against the same
// fake: the row the list prints, the text each write sends as the revision (the
// one it has just read, as the bff does), the refusal keys each answers with,
// and the `running` and `notConverged` lines the two writes print. The
// re-rendering writes print the same two lines IP7d pinned, so those pins reuse
// `ip7d_affected_lines`. `server set --port|--hostname` and the `server show`
// lines for them are retired under the manager: the address is the instance's.

/// The record the fake answers for `instances.ini`: `ip7einst` runs `ip7ep` at
/// `127.0.0.1:8595`, `default` sits at `localhost:9931`. The address verb reads
/// this text, sends it back as the revision, and takes from it the host or the
/// port the caller did not name.
const IP7E_RECORD: &str = "[default]\nInstanceProfile = default\nHostname = localhost\nPort = 9931\n\n[ip7einst]\nInstanceProfile = ip7ep\nHostname = 127.0.0.1\nPort = 8595\n";

const IP7E_INSTANCE: &str = "ip7einst";
const IP7E_PROFILE: &str = "ip7ep";
/// The address the record holds for `ip7einst`.
const IP7E_HOST: &str = "127.0.0.1";
const IP7E_PORT: &str = "8595";

/// V4a: the manager of the address and profile verbs, with the instance
/// `IP7E_INSTANCE` in its record, so the instance argument resolves to it.
fn ip7e_manager() -> Ip7dManager {
    Ip7dManager::new().with_instances(vec![ip7e_row(IP7E_INSTANCE)])
}

/// One row of the record, every field the list prints set: each test moves the
/// one its criterion is about. `label` carries the id, so a row's own label is
/// never the text of another row's.
fn ip7e_row(id: &str) -> pai_core::client::InstanceInfo {
    pai_core::client::InstanceInfo {
        urls: Vec::new(),
        bind: String::new(),
        dynamic_port: false,
        id: id.into(),
        engine: "llama.cpp".into(),
        server_profile: Some("default".into()),
        port: 8595,
        profile_tags: vec![],
        instance_tags: vec![],
        label: Some(format!("{id}-label")),
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: Some(IP7E_PROFILE.into()),
        hostname: Some(IP7E_HOST.into()),
        display: format!("{id}-label"),
        ..Default::default()
    }
}

/// The line the list printed for `id`: one line per instance is the shape the
/// criteria give, so every field of a row is pinned on its own line.
fn ip7e_line(out: &str, id: &str) -> String {
    out.lines()
        .find(|l| l.contains(id))
        .unwrap_or_else(|| panic!("no line names {id}:\n{out}"))
        .to_string()
}

/// `pai instance address ip7einst <flags>` on `c`, answering the calls it made
/// and the address rows it sent.
type Ip7eCalls = std::sync::Arc<std::sync::Mutex<Vec<String>>>;
type Ip7eAddressRows = std::sync::Arc<std::sync::Mutex<Vec<Ip7eAddress>>>;

fn ip7e_address(c: Ip7dManager, flags: &[&str]) -> (Ip7eCalls, Ip7eAddressRows) {
    let (calls, rows) = (c.calls.clone(), c.addresses.clone());
    let mut args = vec!["instance", "address", IP7E_INSTANCE];
    args.extend_from_slice(flags);
    ip7d_run(c, &args).expect("address");
    (calls, rows)
}

/// The address call the fake recorded, named with the host and port it sent.
fn ip7e_address_call(host: &str, port: &str) -> String {
    format!("set_instance_address {IP7E_INSTANCE} {host} {port} revision")
}

// ── list ────────────────────────────────────────────────────────────

#[test]
fn ip7e_list_prints_the_record_of_every_instance() {
    let mut plain = ip7e_row("ip7eplain");
    plain.label = None;
    plain.display = "llama.cpp :8596".into();
    plain.instance_profile = None;
    plain.hostname = None;
    plain.port = 8596;
    plain.converged = false;
    plain.reason = Some(pai_core::client::NotConverged {
        key: "instance-no-model-profiles".into(),
        args: vec!["ip7eplain".into()],
    });
    let out = ip7d_out(
        "cli::tests::ip7e_list_prints_the_record_of_every_instance",
        move || Ip7dManager::new().with_instances(vec![ip7e_row("ip7elist"), plain]),
        &["instance", "list"],
    );
    let Some(out) = out else { return };
    let id = "ip7eplain".to_string();
    let reason = strings::fill("instance-no-model-profiles", &[&id]);
    assert!(
        !reason.starts_with("instance-no-model-profiles"),
        "cli.toml has no instance-no-model-profiles: {reason:?}"
    );
    // The full row: the id, its label, the instance profile it runs, and its
    // address, each on the line naming that instance.
    let full = ip7e_line(&out, "ip7elist");
    for word in ["ip7elist-label", IP7E_PROFILE, IP7E_HOST, IP7E_PORT] {
        assert!(full.contains(word), "{word} is not in {full:?}");
    }
    // A row whose label, profile and host the record names none of: the fields
    // it does answer, the reason as its text, and no `None` leaking through.
    let row = ip7e_line(&out, "ip7eplain");
    assert!(row.contains("8596"), "the port is not in {row:?}");
    assert!(
        row.contains(&reason),
        "the reason of the row is not its text:\n{out}"
    );
    assert!(
        !row.contains("None"),
        "an unset field prints as `None`: {row:?}"
    );
}

#[test]
fn ip7e_list_marks_the_instance_that_needs_a_restart() {
    let mut drift = ip7e_row("ip7eb");
    drift.pending_restart = true;
    let out = ip7d_out(
        "cli::tests::ip7e_list_marks_the_instance_that_needs_a_restart",
        move || Ip7dManager::new().with_instances(vec![ip7e_row("ip7ea"), drift]),
        &["instance", "list"],
    );
    let Some(out) = out else { return };
    // The two rows answer every other field the same, so the only thing that
    // can tell their lines apart is the mark of the restart that is owed. The
    // id is stripped: every row names itself.
    let a = ip7e_line(&out, "ip7ea").replace("ip7ea", "");
    let b = ip7e_line(&out, "ip7eb").replace("ip7eb", "");
    assert_ne!(
        a, b,
        "the row of the instance that owes a restart reads as the one that does not:\n{out}"
    );
}

/// BLs: the words of the list's state cell, and "unknown" for the rest.
#[test]
fn bls_the_state_words() {
    for (key, word) in [
        ("instance-state-running", "running"),
        ("instance-state-starting", "starting"),
        ("instance-state-stopping", "stopping"),
        ("instance-state-stopped", "stopped"),
        ("instance-state-failed", "failed"),
        ("unknown", "unknown"),
    ] {
        assert_eq!(strings::t(key), word, "{key}");
    }
}

/// BLs (red): every row of `pai instance list` carries its instance's state,
/// which the start and restart lines send the reader to. A state the program
/// does not know, and one the manager cannot answer, read "unknown", and the
/// list is still answered.
#[test]
fn bls_instance_list_ends_each_row_with_its_state() {
    use pai_core::client::{ClientError, InstanceState};
    let rows = [
        ("on", Ok(InstanceState::Active), "instance-state-running"),
        (
            "loading",
            Ok(InstanceState::Activating),
            "instance-state-starting",
        ),
        (
            "closing",
            Ok(InstanceState::Deactivating),
            "instance-state-stopping",
        ),
        ("off", Ok(InstanceState::Inactive), "instance-state-stopped"),
        ("broken", Ok(InstanceState::Failed), "instance-state-failed"),
        (
            "odd",
            Ok(InstanceState::Other("reloading".into())),
            "unknown",
        ),
        ("mute", Err(ClientError::Unavailable), "unknown"),
    ];
    let infos = rows
        .iter()
        .map(|(id, _, _)| v4a_instance(id, &format!("row {id}")))
        .collect();
    let states = rows
        .iter()
        .map(|(id, state, _)| (id.to_string(), state.clone()))
        .collect();
    let Some(out) = ip7d_out(
        "cli::tests::bls_instance_list_ends_each_row_with_its_state",
        move || {
            let mut c = Ip7dManager::new().with_instances(infos);
            c.states = states;
            c
        },
        &["instance", "list"],
    ) else {
        return;
    };
    for (id, _, key) in &rows {
        let line = ip7e_line(&out, &format!("row {id}  "));
        assert_eq!(
            line.split("  ").last(),
            Some(strings::t(key).as_str()),
            "{id}: {out}"
        );
    }
}

/// The download warning DW7 printed under a row before CM8 retired it: the
/// keyed text of `models-dir-not-writable` with its four values filled
/// (cli.toml). Pinned as a literal: the strings file is the production side.
const RETIRED_WARNING_TEXT: &str = "Model profile dl1234ab cannot be downloaded by instance ip7ewarn: its account llama cannot write /var/lib/private-ai/models, so the engine cannot fetch the model there. Give llama write access to /var/lib/private-ai/models and start the instance again.";

/// CM8 1: `pai instance list` prints no download warning line, even for a row
/// the manager answers with one (ARCHITECTURE.md "DW1 to DW7 and the dedup
/// key", point 10): no row carries a warning any more.
#[test]
fn cm8_1_list_prints_no_download_warning_line() {
    let warned = ip7e_row("ip7ewarn");
    let out = ip7d_out(
        "cli::tests::cm8_1_list_prints_no_download_warning_line",
        move || Ip7dManager::new().with_instances(vec![warned]),
        &["instance", "list"],
    );
    let Some(out) = out else { return };
    assert!(
        !out.contains(RETIRED_WARNING_TEXT) && !out.contains("cannot be downloaded by instance"),
        "CM8 1: the list prints a download warning line:\n{out}"
    );
}

// ── profile ─────────────────────────────────────────────────────────

#[test]
fn ip7e_profile_points_the_instance_at_the_profile() {
    let c = ip7e_manager();
    let calls = c.calls.clone();
    let sent = c.profiles.clone();
    ip7d_run(c, &["instance", "profile", IP7E_INSTANCE, IP7E_PROFILE]).expect("profile");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [
            format!("instance_profile {IP7E_PROFILE}"),
            format!("set_instance_profile {IP7E_INSTANCE} {IP7E_PROFILE} revision")
        ],
        "the pool is read for its text, then the switch is sent"
    );
    let rows = sent.lock().unwrap();
    assert_eq!(rows.len(), 1, "one switch");
    assert_eq!(rows[0].instance, IP7E_INSTANCE);
    assert_eq!(rows[0].profile, IP7E_PROFILE);
    assert_eq!(
        rows[0].revision, IP7D_POOL,
        "the pool text just read, as the revision"
    );
}

#[test]
fn ip7e_profile_of_a_profile_the_pool_has_not_says_so() {
    use pai_core::client::ClientError;
    let missing = ClientError::NoInstanceProfile(IP7E_PROFILE.into());
    let c = ip7e_manager().refusing(missing.clone());
    let calls = c.calls.clone();
    let e =
        ip7d_run(c, &["instance", "profile", IP7E_INSTANCE, IP7E_PROFILE]).expect_err("refused");
    assert!(format!("{e:#}").contains(&missing.text()), "{e:#}");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!("instance_profile {IP7E_PROFILE}")],
        "a pool with no such section stops there: no write"
    );
}

#[test]
fn ip7e_profile_a_stale_pool_text_is_reported_never_retried() {
    use pai_core::client::ClientError;
    let c = ip7e_manager().refusing_profile(ClientError::Changed);
    let calls = c.calls.clone();
    let e = ip7d_run(c, &["instance", "profile", IP7E_INSTANCE, IP7E_PROFILE]).expect_err("stale");
    assert!(
        format!("{e:#}").contains(&ClientError::Changed.text()),
        "{e:#}"
    );
    assert_eq!(
        calls.lock().unwrap().clone(),
        [
            format!("instance_profile {IP7E_PROFILE}"),
            format!("set_instance_profile {IP7E_INSTANCE} {IP7E_PROFILE} revision")
        ],
        "the pool is read once and the switch sent once: no re-read, no retry"
    );
}

#[test]
fn ip7e_profile_prints_the_running_and_the_not_converged() {
    let out = ip7d_out(
        "cli::tests::ip7e_profile_prints_the_running_and_the_not_converged",
        || ip7e_manager().with_affected(ip7d_affected()),
        &["instance", "profile", IP7E_INSTANCE, IP7E_PROFILE],
    );
    let Some(out) = out else { return };
    for line in &ip7d_affected_lines(&ip7d_affected()) {
        assert!(out.contains(line), "{line:?} is not printed:\n{out}");
    }
}

// ── address ─────────────────────────────────────────────────────────

#[test]
fn ip7e_address_sends_the_host_with_the_port_the_record_has() {
    let (calls, rows) = ip7e_address(ip7e_manager(), &["--host", "10.20.30.40"]);
    assert_eq!(
        calls.lock().unwrap().clone(),
        [
            "read_file instances.ini".to_string(),
            ip7e_address_call("10.20.30.40", IP7E_PORT)
        ],
        "the record is read for its text, then the address is sent"
    );
    let rows = rows.lock().unwrap();
    assert_eq!(rows.len(), 1, "one write");
    assert_eq!(rows[0].host, "10.20.30.40");
    assert_eq!(rows[0].port, IP7E_PORT, "no --port: the record's port");
    assert_eq!(
        rows[0].revision, IP7E_RECORD,
        "the record text just read, as the revision"
    );
}

#[test]
fn ip7e_address_sends_the_port_with_the_host_the_record_has() {
    let (calls, rows) = ip7e_address(ip7e_manager(), &["--port", "8600"]);
    assert_eq!(
        calls.lock().unwrap().clone(),
        [
            "read_file instances.ini".to_string(),
            ip7e_address_call(IP7E_HOST, "8600")
        ],
        "the record is read for its text, then the address is sent"
    );
    assert_eq!(
        rows.lock().unwrap()[0].host,
        IP7E_HOST,
        "no --host: the record's host"
    );
}

#[test]
fn ip7e_clear_host_sends_the_empty_host() {
    let (calls, rows) = ip7e_address(ip7e_manager(), &["--clear-host"]);
    assert_eq!(
        calls.lock().unwrap().clone(),
        [
            "read_file instances.ini".to_string(),
            ip7e_address_call("", IP7E_PORT)
        ],
        "the empty host is what takes the record's key away"
    );
    assert_eq!(rows.lock().unwrap()[0].port, IP7E_PORT, "the port stays");
}

/// S6d: each engine keeps its instances' sections in its own record, so on a node with both, an
/// instance's record is the revision the manager compares and the source of the host the caller
/// left out (as the web route does).
#[test]
fn s6d_each_instance_address_is_sent_against_its_engines_record() {
    let strata_record = "[5a7a0001]\nInstanceProfile = ip7ep\nHostname = 127.0.0.2\nPort = 8581\n";
    let mut strata = ip7e_row("5a7a0001");
    strata.engine = "strata".into();
    for (id, record, host) in [
        (IP7E_INSTANCE, IP7E_RECORD, IP7E_HOST),
        ("5a7a0001", strata_record, "127.0.0.2"),
    ] {
        let c = Ip7dManager::new()
            .with_instances(vec![ip7e_row(IP7E_INSTANCE), strata.clone()])
            .with_file("strata/instances.ini", strata_record);
        let rows = c.addresses.clone();
        ip7d_run(c, &["instance", "address", id, "--port", "8600"]).expect("address");
        let rows = rows.lock().unwrap();
        assert_eq!(rows.len(), 1, "one write for {id}");
        assert_eq!(
            (rows[0].revision.as_str(), rows[0].host.as_str()),
            (record, host),
            "{id}: its own engine's record is the revision and holds the host"
        );
    }
}

// ── address of an instance whose record holds a bind choice ─────────

/// The record of `IP7E_INSTANCE` holding the choice `bind` and no `Hostname`.
fn bind_record(id: &str, bind: &str) -> String {
    format!("[{id}]\nInstanceProfile = ip7ep\nBind = {bind}\nPort = 23621\nDynamicPort = true\n")
}

/// The row the manager answers for such a record.
fn bind_row(id: &str, bind: &str) -> pai_core::client::InstanceInfo {
    let mut row = ip7e_row(id);
    row.bind = bind.into();
    row.hostname = None;
    row.port = 23621;
    row.dynamic_port = true;
    row
}

/// The writes `pai instance address <id> <flags>` sends on a node whose
/// llama.cpp instance holds `localhost` and whose Strata instance holds `eno1`.
fn bind_address_writes(id: &str, flags: &[&str]) -> Vec<String> {
    let mut strata = bind_row("5a7a0001", "eno1");
    strata.engine = "strata".into();
    let c = Ip7dManager::new()
        .with_instances(vec![bind_row(IP7E_INSTANCE, "localhost"), strata])
        .with_file("instances.ini", &bind_record(IP7E_INSTANCE, "localhost"))
        .with_file("strata/instances.ini", &bind_record("5a7a0001", "eno1"));
    let calls = c.calls.clone();
    let mut args = vec!["instance", "address", id];
    args.extend_from_slice(flags);
    ip7d_run(c, &args).expect("address");
    let calls = calls.lock().unwrap();
    calls
        .iter()
        .filter(|c| c.starts_with("set_"))
        .cloned()
        .collect()
}

#[test]
fn address_port_alone_keeps_the_bind_choice_of_each_engine() {
    for (id, bind) in [(IP7E_INSTANCE, "localhost"), ("5a7a0001", "eno1")] {
        assert_eq!(
            bind_address_writes(id, &["--port", "8600"]),
            [format!(
                "set_instance_bind {id} bind={bind} port=8600 dynamic=false revision"
            )],
            "{id}: only the port moves, the choice stays"
        );
    }
}

#[test]
fn address_host_or_clear_host_replaces_the_bind_choice() {
    for (flags, host) in [
        (&["--host", "10.20.30.40"][..], "10.20.30.40"),
        (&["--clear-host"][..], ""),
    ] {
        assert_eq!(
            bind_address_writes(IP7E_INSTANCE, flags),
            [ip7e_address_call(host, "23621")],
            "{flags:?}: the explicit host is the address verb"
        );
    }
}

/// The flag's help names a port beside `--bind`: alone it is a usage error.
#[test]
fn address_bind_without_a_port_is_a_usage_error() {
    assert!(Cli::try_parse_from([
        "pai",
        "instance",
        "address",
        IP7E_INSTANCE,
        "--bind",
        "localhost"
    ])
    .is_err());
}

/// The list's address cell names the choice where the record names no host,
/// in the web UI's words.
#[test]
fn list_shows_the_bind_choice_beside_the_port() {
    let Some(out) = ip7d_out(
        "cli::tests::list_shows_the_bind_choice_beside_the_port",
        || {
            Ip7dManager::new().with_instances(vec![
                bind_row("ip7elocal", "localhost"),
                bind_row("ip7etwo", "localhost, eno1"),
                bind_row("ip7eall", "all"),
            ])
        },
        &["instance", "list"],
    ) else {
        return;
    };
    for (id, cell) in [
        ("ip7elocal", "localhost:23621"),
        ("ip7etwo", "localhost, eno1:23621"),
        ("ip7eall", "all interfaces:23621"),
    ] {
        assert_eq!(
            ip7e_line(&out, id).split("  ").nth(2),
            Some(cell),
            "{id}:\n{out}"
        );
    }
}

/// A record edited by hand may hold both keys: the launch lets `Bind` win, so
/// the list shows it and a new port alone keeps it.
#[test]
fn bind_wins_over_a_hostname_in_the_same_record() {
    let both = || {
        let mut row = bind_row(IP7E_INSTANCE, "localhost");
        row.hostname = Some(IP7E_HOST.into());
        let record = format!(
            "{}Hostname = {IP7E_HOST}\n",
            bind_record(IP7E_INSTANCE, "localhost")
        );
        Ip7dManager::new()
            .with_instances(vec![row])
            .with_file("instances.ini", &record)
    };
    let Some(out) = ip7d_out(
        "cli::tests::bind_wins_over_a_hostname_in_the_same_record",
        both,
        &["instance", "list"],
    ) else {
        return;
    };
    let c = both();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance", "address", IP7E_INSTANCE, "--port", "8600"]).expect("address");
    let writes: Vec<String> = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.starts_with("set_"))
        .cloned()
        .collect();
    assert_eq!(
        (
            ip7e_line(&out, IP7E_INSTANCE).split("  ").nth(2),
            writes.as_slice()
        ),
        (
            Some("localhost:23621"),
            &[format!(
                "set_instance_bind {IP7E_INSTANCE} bind=localhost port=8600 dynamic=false revision"
            )][..]
        ),
        "{out}"
    );
}

/// V4a: the instance argument is resolved first, by name or id: one the record
/// does not hold is refused there, and no write is sent.
#[test]
fn ip7e_address_of_an_instance_that_is_not_there_says_so() {
    let c = ip7e_manager();
    let calls = c.calls.clone();
    let e = ip7d_run(c, &["instance", "address", "ip7eghost", "--port", "8600"])
        .expect_err("no such instance");
    let msg = format!("{e:#}");
    assert!(
        !msg.contains("instance-no-match"),
        "cli.toml has no instance-no-match: {msg}"
    );
    assert!(msg.contains("ip7eghost"), "{msg}");
    let sent = calls.lock().unwrap().clone();
    assert!(
        sent.iter().all(|c| !c.starts_with("set_")),
        "a write was sent: {sent:?}"
    );
}

#[test]
fn ip7e_address_an_address_another_instance_holds_says_so() {
    use pai_core::client::ClientError;
    let taken = ClientError::AddressInUse("ip7eother".into());
    let c = ip7e_manager().refusing_address(taken.clone());
    let e = ip7d_run(
        c,
        &[
            "instance",
            "address",
            IP7E_INSTANCE,
            "--host",
            "10.20.30.40",
        ],
    )
    .expect_err("refused");
    assert!(format!("{e:#}").contains(&taken.text()), "{e:#}");
}

#[test]
fn ip7e_address_a_stale_record_is_reported_never_retried() {
    use pai_core::client::ClientError;
    let c = ip7e_manager().refusing_address(ClientError::Changed);
    let calls = c.calls.clone();
    let e =
        ip7d_run(c, &["instance", "address", IP7E_INSTANCE, "--port", "8600"]).expect_err("stale");
    assert!(
        format!("{e:#}").contains(&ClientError::Changed.text()),
        "{e:#}"
    );
    assert_eq!(
        calls.lock().unwrap().clone(),
        [
            "read_file instances.ini".to_string(),
            ip7e_address_call(IP7E_HOST, "8600")
        ],
        "the record is read once and the address sent once: no re-read, no retry"
    );
}

#[test]
fn ip7e_address_prints_the_running_and_the_not_converged() {
    let out = ip7d_out(
        "cli::tests::ip7e_address_prints_the_running_and_the_not_converged",
        || ip7e_manager().with_affected(ip7d_affected()),
        &["instance", "address", IP7E_INSTANCE, "--port", "8600"],
    );
    let Some(out) = out else { return };
    for line in &ip7d_affected_lines(&ip7d_affected()) {
        assert!(out.contains(line), "{line:?} is not printed:\n{out}");
    }
}

#[test]
fn ip7e_address_host_and_clear_host_are_one_choice() {
    use clap::Parser;
    let good = Cli::try_parse_from([
        "pai",
        "instance",
        "address",
        IP7E_INSTANCE,
        "--host",
        "10.20.30.40",
    ]);
    assert!(good.is_ok(), "the whole address does not parse");
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance",
            "address",
            IP7E_INSTANCE,
            "--host",
            "10.20.30.40",
            "--clear-host"
        ])
        .is_err(),
        "a host given and cleared at once is a usage error"
    );
}

#[test]
fn ip7e_address_needs_one_of_its_flags() {
    use clap::Parser;
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance",
            "address",
            IP7E_INSTANCE,
            "--port",
            "8600"
        ])
        .is_ok(),
        "a port alone parses"
    );
    assert!(
        Cli::try_parse_from(["pai", "instance", "address", IP7E_INSTANCE]).is_err(),
        "an address naming nothing to change is a usage error"
    );
}

// ── retired: `server set --port|--hostname`, `server show`'s lines ───

#[test]
fn ip7e_server_set_the_address_flags_under_the_manager_name_instance_address() {
    let log = crate::server_control::fake::log();
    for flags in [
        vec!["--port", "8642"],
        vec!["--hostname", "0.0.0.0"],
        vec!["--port", "8642", "--hostname", "0.0.0.0"],
    ] {
        let c = crate::server_control::fake::FakeClient::new(
            &log,
            pai_core::client::InstanceState::Inactive,
        )
        .with_file("server@default.ini", "[Server]\nPort = 8080\n");
        let files = c.files.clone();
        let before = files.lock().unwrap().clone();
        let mut args = vec!["x", "server", "set"];
        args.extend(flags.iter().copied());
        let cli = Cli::try_parse_from(args.clone()).expect("parses");
        let e =
            crate::server_control::fake::scoped(crate::server_control::fake::backend(c), || {
                crate::cli::run(cli)
            })
            .expect_err("the address of an instance is not a server profile key");
        let msg = format!("{e:#}");
        assert!(
            msg.contains("pai instance address"),
            "{args:?}: {msg} names where the address lives"
        );
        assert_eq!(*files.lock().unwrap(), before, "{args:?}: nothing written");
    }
}

#[test]
fn ip7e_server_show_prints_the_address_the_record_holds() {
    let out = ip7d_out(
        "cli::tests::ip7e_server_show_prints_the_address_the_record_holds",
        || {
            let mut row = ip7e_row("default");
            row.hostname = Some("localhost".into());
            row.port = 9931;
            Ip7dManager::new().with_instances(vec![row]).with_file(
                "server@default.ini",
                "[Server]\nPort = 8080\nHostname = 0.0.0.0\n",
            )
        },
        &["server", "show"],
    );
    let Some(out) = out else { return };
    for word in ["localhost", "9931"] {
        assert!(
            out.contains(word),
            "the record's address word {word} is not shown:\n{out}"
        );
    }
    for word in ["8080", "0.0.0.0"] {
        assert!(
            !out.contains(word),
            "the server profile's own {word} is still shown:\n{out}"
        );
    }
}

/// Where the CLI owns the file (macOS, no manager), the address stays a key of
/// the server profile: `server show` prints the profile's own Port and
/// Hostname. The manager's shape is the e2e pin above.
#[test]
fn ip7e_direct_show_keeps_the_profile_address() {
    let cfg = ServerConfig {
        port: Some(9000),
        hostname: Some("0.0.0.0".into()),
        ..ServerConfig::default()
    };
    let out = show_lines_for(
        &cfg,
        server_control::Kind::Direct,
        server_control::Os::MacOs,
        Path::new(LINUX_INSTANCE_MODELS),
        Path::new(LINUX_INSTANCE_STATE),
        false,
    );
    for (label, value) in [("Port:", "9000"), ("Hostname:", "0.0.0.0")] {
        assert!(
            out.lines().any(|l| l.contains(label) && l.contains(value)),
            "no line pairs {label:?} with {value:?} in:\n{out}"
        );
    }
}

// ── every verb, with no manager ─────────────────────────────────────

#[test]
fn ip7e_every_verb_with_no_manager_says_so() {
    use pai_core::client::ClientError;
    let verbs: [&[&str]; 3] = [
        &["instance", "list"],
        &["instance", "profile", IP7E_INSTANCE, IP7E_PROFILE],
        &["instance", "address", IP7E_INSTANCE, "--port", "8600"],
    ];
    for verb in verbs {
        let c = Ip7dManager::new().refusing(ClientError::Unavailable);
        let e = ip7d_run(c, verb).expect_err("no manager");
        assert!(
            format!("{e:#}").contains(&ClientError::Unavailable.text()),
            "{verb:?}: {e:#}"
        );
    }
}

// ── IP7f: the list's switched-off mark retired under the manager ────

/// IP7f: under the manager a model profile has no switch state, so
/// `model-profile list` prints both pool files' rows plain: no row carries
/// the switched-off mark, and no line names the switched-off file. The CLI
/// prints to stdout, so the words are seen through the child capture
/// (`ip7d_out`): the two rows are day-one guards, the two absences are this
/// slice's reds.
#[test]
fn ip7f_model_profile_list_under_the_manager_prints_no_switched_off_mark() {
    let out = ip7d_out(
        "cli::tests::ip7f_model_profile_list_under_the_manager_prints_no_switched_off_mark",
        || {
            Ip7dManager::new()
                .with_file("models.ini", "[ip7f-on]\nmodel = /models/ip7f-on.gguf\n")
                .with_file(
                    "models.ini.disabled",
                    "[ip7f-off]\nmodel = /models/ip7f-off.gguf\n",
                )
        },
        &["model-profile", "list"],
    );
    let Some(out) = out else { return };
    for row in ["[ip7f-on]", "[ip7f-off]"] {
        assert!(out.contains(row), "{row} is not in the list:\n{out}");
    }
    assert!(
        !out.contains("(off"),
        "IP7f: the switched-off mark is retired under the manager:\n{out}"
    );
    assert!(
        !out.contains("switched off:"),
        "IP7f: the list names the switched-off file:\n{out}"
    );
}

/// V3b: `--instance` is a global option, before or after the subcommand, and
/// takes the id or the name of an instance.
#[test]
fn v3b_parse_the_global_instance_flag() {
    use clap::Parser;
    assert!(Cli::try_parse_from(["pai", "--instance", "kitchen", "server", "show"]).is_ok());
    assert!(Cli::try_parse_from(["pai", "server", "show", "--instance", "kitchen"]).is_ok());
}

// ── V4a: `pai instance-profile` and `pai instance profile` take profiles by
// name and print names (ARCHITECTURE.md "Addressing and showing") ─────────
//
// Every profile argument resolves through the manager's names (the id when a
// profile has no name key), the manager is called with ids, and what is printed
// is the name. `v4a_named()` names the three profiles of the pool, and an
// instance profile `IP7E_PROFILE` the instance record runs.

/// The profiles of the named tests: `Desk` is `IP7D_PROFILE`, `Big server` the
/// server profile `IP7D_SERVER`, `Qwen 7B` the model `IP7D_MODEL`, `Source`
/// the instance profile `IP7D_SOURCE`.
fn v4a_named() -> Ip7dManager {
    Ip7dManager::new().with_names(&[
        ("instance", IP7D_PROFILE, "Desk"),
        ("server", IP7D_SERVER, "Big server"),
        ("model", IP7D_MODEL, "Qwen 7B"),
        ("instance", IP7D_SOURCE, "Source"),
    ])
}

/// The pool of the show test: the name key of `ip7dp` is written, and must not
/// be printed.
const V4A_POOL: &str = "[default]\nServerProfile = default\n\n[ip7dp]\nName = Desk\nServerProfile = ip7dsrv\n\n[ip7dp/ip7dmodel]\nn-gpu-layers = 20\ntensor-split = 1,1\n";

/// The writing verbs, as argument lists over the names of [`v4a_named`].
const V4A_WRITES: [&[&str]; 8] = [
    &["instance-profile", "delete", "nosuch"],
    &["instance-profile", "server", "Desk", "nosuch"],
    &["instance-profile", "server", "nosuch", "Big server"],
    &["instance-profile", "add", "Desk", "nosuch"],
    &["instance-profile", "remove", "nosuch", "Qwen 7B"],
    &[
        "instance-profile",
        "placement",
        "Desk",
        "nosuch",
        "n-gpu-layers=1",
    ],
    &["instance-profile", "create", "Desk2", "--server", "nosuch"],
    &["instance-profile", "create", "Copy", "--from", "nosuch"],
];

#[test]
fn v4a_list_prints_the_names_and_no_ids() {
    let out = ip7d_out(
        "cli::tests::v4a_list_prints_the_names_and_no_ids",
        v4a_named,
        &["instance-profile", "list"],
    );
    let Some(out) = out else { return };
    let line = out
        .lines()
        .find(|l| l.contains("Desk"))
        .unwrap_or_else(|| panic!("no line names Desk:\n{out}"));
    for name in ["Big server", "Qwen 7B"] {
        assert!(line.contains(name), "{name} is not in {line:?}");
    }
    for id in [IP7D_PROFILE, IP7D_SERVER, IP7D_MODEL] {
        assert!(!out.contains(id), "the id {id} is printed:\n{out}");
    }
}

#[test]
fn v4a_show_prints_the_names_in_the_headers_and_no_name_keys() {
    let out = ip7d_out(
        "cli::tests::v4a_show_prints_the_names_in_the_headers_and_no_name_keys",
        || v4a_named().with_pool(V4A_POOL),
        &["instance-profile", "show", "Desk"],
    );
    let Some(out) = out else { return };
    for line in [
        "[Desk]",
        "ServerProfile = Big server",
        "[Desk/Qwen 7B]",
        "n-gpu-layers = 20",
    ] {
        assert!(out.contains(line), "{line:?} is not in the show:\n{out}");
    }
    assert!(
        !out.lines().any(|l| l.starts_with("Name")),
        "a name key is printed:\n{out}"
    );
    for id in [IP7D_PROFILE, IP7D_SERVER, IP7D_MODEL] {
        assert!(!out.contains(id), "the id {id} is printed:\n{out}");
    }
}

#[test]
fn v4a_show_by_name_reads_the_profile_by_its_id() {
    let c = v4a_named();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "show", "Desk"]).expect("show");
    let sent = calls.lock().unwrap().clone();
    assert!(
        sent.contains(&format!("instance_profile {IP7D_PROFILE}")),
        "{sent:?}"
    );
}

#[test]
fn v4a_delete_by_name_sends_the_id() {
    let c = v4a_named();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "delete", "Desk"]).expect("delete");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!("delete_instance_profile {IP7D_PROFILE}")]
    );
}

#[test]
fn v4a_delete_by_name_prints_the_name() {
    let out = ip7d_out(
        "cli::tests::v4a_delete_by_name_prints_the_name",
        v4a_named,
        &["instance-profile", "delete", "Desk"],
    );
    let Some(out) = out else { return };
    let line = strings::fill("instance-profile-deleted", &[&"Desk"]);
    assert!(!line.starts_with("instance-profile-deleted"), "{line:?}");
    assert!(out.contains(&line), "{line:?} is not printed:\n{out}");
    assert!(!out.contains(IP7D_PROFILE), "the id is printed:\n{out}");
}

#[test]
fn v4a_server_by_names_sends_both_ids() {
    let c = v4a_named();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "server", "Desk", "Big server"]).expect("server");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "set_instance_profile_server {IP7D_PROFILE} {IP7D_SERVER}"
        )]
    );
}

#[test]
fn v4a_add_and_remove_by_names_send_both_ids() {
    let cases = [
        (
            vec![
                "instance-profile",
                "add",
                "Desk",
                "Qwen 7B",
                "--name",
                "Qwen7B",
            ],
            format!("add_instance_profile_shadow {IP7D_PROFILE} {IP7D_MODEL} Qwen7B"),
        ),
        (
            vec!["instance-profile", "remove", "Desk", "Qwen 7B"],
            format!("remove_instance_profile_model {IP7D_PROFILE} {IP7D_MODEL}"),
        ),
    ];
    for (args, call) in cases {
        let c = v4a_named();
        let calls = c.calls.clone();
        ip7d_run(c, &args).expect("add or remove");
        assert_eq!(calls.lock().unwrap().clone(), [call], "{args:?}");
    }
}

#[test]
fn v4a_placement_by_names_writes_the_entry_of_the_ids() {
    let c = v4a_named();
    let saved = c.entries.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "placement",
            "Desk",
            "Qwen 7B",
            "n-gpu-layers=10",
        ],
    )
    .expect("placement");
    let rows = saved.lock().unwrap();
    assert_eq!(rows.len(), 1, "one entry sent");
    assert_eq!(rows[0].profile, IP7D_PROFILE);
    assert_eq!(rows[0].model, IP7D_MODEL);
    assert_eq!(
        rows[0].revision, IP7D_POOL,
        "the pool text read, as the revision"
    );
}

#[test]
fn v4a_create_by_name_sends_the_typed_name_and_the_server_id() {
    let c = v4a_named();
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "create",
            "Desk2",
            "--server",
            "Big server",
        ],
    )
    .expect("create");
    assert_eq!(
        calls.lock().unwrap().clone(),
        ["create_instance_profile_named name=Desk2 server=ip7dsrv from="]
    );
}

#[test]
fn v4a_create_prints_the_typed_name_and_never_the_drawn_id() {
    let out = ip7d_out(
        "cli::tests::v4a_create_prints_the_typed_name_and_never_the_drawn_id",
        v4a_named,
        &[
            "instance-profile",
            "create",
            "Desk2",
            "--server",
            "Big server",
        ],
    );
    let Some(out) = out else { return };
    let line = strings::fill("instance-profile-created", &[&"Desk2", &"Big server"]);
    assert!(!line.starts_with("instance-profile-created"), "{line:?}");
    assert!(out.contains(&line), "{line:?} is not printed:\n{out}");
    assert!(
        !out.contains("ip7ddrawn"),
        "the drawn id is printed:\n{out}"
    );
}

#[test]
fn v4a_create_from_a_name_sends_the_source_id() {
    let c = v4a_named();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "create", "Copy", "--from", "Desk"]).expect("copy");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "create_instance_profile_named name=Copy server= from={IP7D_PROFILE}"
        )]
    );
}

#[test]
fn v4a_create_from_a_name_prints_both_names() {
    let out = ip7d_out(
        "cli::tests::v4a_create_from_a_name_prints_both_names",
        v4a_named,
        &["instance-profile", "create", "Copy", "--from", "Desk"],
    );
    let Some(out) = out else { return };
    let line = strings::fill("instance-profile-copied", &[&"Copy", &"Desk"]);
    assert!(!line.starts_with("instance-profile-copied"), "{line:?}");
    assert!(out.contains(&line), "{line:?} is not printed:\n{out}");
}

#[test]
fn v4a_an_unresolved_name_sends_no_write() {
    // STEP 31 amended pin: an unresolved name is looked up in the pool first
    // (a Shadow's name lives only there), so the pool's reads are allowed; what
    // must not be sent is a WRITE. Every call that is not a read of the
    // instance profile (`instance_profile`, `instance_profiles`) is a write.
    for args in V4A_WRITES {
        let c = v4a_named();
        let calls = c.calls.clone();
        let e = ip7d_run(c, args)
            .err()
            .unwrap_or_else(|| panic!("{args:?} was accepted: {:?}", calls.lock().unwrap()));
        let msg = format!("{e:#}");
        assert!(
            !msg.contains("profile-no-match"),
            "cli.toml has no profile-no-match: {msg}"
        );
        // Review 3 item 4: an entry the pool does not hold is the keyed
        // `no-instance-profile-model`, naming the profile and the argument.
        if args[1] == "placement" {
            let want = pai_core::checks::Refusal {
                key: "no-instance-profile-model",
                values: vec![IP7D_PROFILE.into(), "nosuch".into()],
            };
            assert!(msg.contains(&want.text()), "{args:?}: {msg}");
        }
        let writes: Vec<String> = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| !c.starts_with("instance_profile"))
            .cloned()
            .collect();
        assert!(writes.is_empty(), "{args:?} sent {writes:?}");
    }
}

/// STEP 31 review A: a placement on a Shadow sends the entry's own keys only:
/// `same-as` and the name are the Shadow's identity, which the manager refuses
/// to change (`model-profile-stay-key`), so the command must not send them.
#[test]
fn v4a_placement_on_a_shadow_sends_no_identity_key() {
    let c = Ip7dManager::new().with_pool(&ip7d_shadow_pool("Qwen3.8-27B"));
    let saved = c.entries.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "placement",
            IP7D_PROFILE,
            IP7D_SHADOW,
            "n-gpu-layers=7",
        ],
    )
    .expect("the placement of a Shadow is accepted");
    let saved = saved.lock().unwrap();
    assert_eq!(saved.len(), 1, "one entry is saved");
    let keys: Vec<&str> = saved[0].values.iter().map(|(k, _)| k.as_str()).collect();
    assert!(
        keys.contains(&"n-gpu-layers"),
        "the change is sent: {keys:?}"
    );
    for stay in ["same-as", "display-name"] {
        assert!(
            !keys.contains(&stay),
            "the placement of a Shadow sent `{stay}`, which the manager refuses to change: {keys:?}"
        );
    }
}

/// STEP 31 review B: `add --from-profile <q> --from-model <Shadow of q>` names a
/// source by a Shadow's id, which is no model profile's name or id. The command
/// must send the copy to the manager (which resolves the source entry), not
/// refuse it locally.
#[test]
fn v4a_copy_from_a_shadow_reaches_the_manager() {
    let c = Ip7dManager::new().with_pool(&ip7d_shadow_pool("Qwen3.8-27B"));
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--name",
            "Copy2",
            "--from-profile",
            IP7D_PROFILE,
            "--from-model",
            IP7D_SHADOW,
        ],
    )
    .expect("a copy from a Shadow by its id is accepted");
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == &format!("add_instance_profile_model_from {IP7D_PROFILE} {IP7D_MODEL} {IP7D_PROFILE} {IP7D_SHADOW}")),
        "the copy is sent with the Shadow's id as given: {:?}",
        calls.lock().unwrap()
    );
}

#[test]
fn v4a_an_ambiguous_name_names_each_id_and_sends_no_write() {
    let c = Ip7dManager::new().with_names(&[
        ("instance", IP7D_PROFILE, "Desk"),
        ("instance", "ip7dq", "Desk"),
    ]);
    let calls = c.calls.clone();
    let e = ip7d_run(c, &["instance-profile", "delete", "Desk"]).expect_err("two match");
    let msg = format!("{e:#}");
    assert!(
        !msg.contains("profile-ambiguous"),
        "cli.toml has no profile-ambiguous: {msg}"
    );
    assert!(
        msg.contains(&format!("Desk ({IP7D_PROFILE})")) && msg.contains("Desk (ip7dq)"),
        "{msg}"
    );
    assert!(calls.lock().unwrap().is_empty(), "a delete was sent");
}

#[test]
fn v4a_a_profile_with_no_name_key_is_named_by_its_id() {
    // Today's installs: no name key, so the name is the id and the old
    // commands keep working by it.
    let out = ip7d_out(
        "cli::tests::v4a_a_profile_with_no_name_key_is_named_by_its_id",
        Ip7dManager::new,
        &["instance-profile", "show", IP7D_PROFILE],
    );
    let Some(out) = out else { return };
    assert!(out.contains(&format!("[{IP7D_PROFILE}]")), "{out}");
    assert!(
        out.contains(&format!("ServerProfile = {IP7D_SERVER}")),
        "{out}"
    );
}

#[test]
fn v4a_the_names_that_cannot_be_read_stop_the_verb() {
    use pai_core::client::ClientError;
    let c = v4a_named().refusing_names(ClientError::Unavailable);
    let calls = c.calls.clone();
    let e = ip7d_run(c, &["instance-profile", "delete", "Desk"]).expect_err("no names");
    assert!(
        format!("{e:#}").contains(&ClientError::Unavailable.text()),
        "{e:#}"
    );
    assert!(calls.lock().unwrap().is_empty(), "a delete was sent");
}

// ── V4a: `pai instance` takes instances and instance profiles by name ──

/// The record row of `id` shown as `display`: the manager sets the display
/// name to the label when there is one, so the label is `display` too.
fn v4a_instance(id: &str, display: &str) -> pai_core::client::InstanceInfo {
    let mut row = ip7e_row(id);
    row.label = Some(display.into());
    row.display = display.into();
    row
}

#[test]
fn v4a_instance_list_prints_the_display_name_and_the_profile_name() {
    let mut owed = v4a_instance("ip7eothr", "Desk two");
    owed.pending_restart = true;
    let rows = vec![v4a_instance("ip7einst", "Desk box"), owed];
    let out = ip7d_out(
        "cli::tests::v4a_instance_list_prints_the_display_name_and_the_profile_name",
        move || {
            Ip7dManager::new()
                .with_names(&[("instance", IP7E_PROFILE, "Desk")])
                .with_instances(rows)
        },
        &["instance", "list"],
    );
    let Some(out) = out else { return };
    // The cells: the display name, the profile's name, the address, then the
    // state word and the restart mark. No id and no label cell.
    let cells_of = |start: &str| -> Vec<String> {
        let line = out
            .lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line starts with {start}:\n{out}"));
        line.split("  ").map(str::to_string).collect()
    };
    let stopped = strings::t("instance-state-stopped");
    assert_eq!(
        cells_of("Desk box"),
        ["Desk box", "Desk", "127.0.0.1:8595", stopped.as_str()],
        "{out}"
    );
    let restart = strings::t("instance-list-restart");
    assert!(!restart.starts_with("instance-list-restart"), "{restart:?}");
    assert_eq!(
        cells_of("Desk two"),
        [
            "Desk two",
            "Desk",
            "127.0.0.1:8595",
            stopped.as_str(),
            restart.as_str()
        ],
        "{out}"
    );
}

#[test]
fn v4a_instance_profile_takes_the_instance_and_the_profile_by_name() {
    let c = Ip7dManager::new()
        .with_names(&[("instance", IP7E_PROFILE, "Desk")])
        .with_instances(vec![v4a_instance("ip7einst", "Desk box")]);
    let calls = c.calls.clone();
    ip7d_run(c, &["instance", "profile", "Desk box", "Desk"]).expect("profile");
    let sent = calls.lock().unwrap().clone();
    assert!(
        sent.contains(&format!(
            "set_instance_profile {IP7E_INSTANCE} {IP7E_PROFILE} revision"
        )),
        "{sent:?}"
    );
}

#[test]
fn v4a_instance_address_takes_the_instance_by_its_display_name() {
    let c = Ip7dManager::new().with_instances(vec![v4a_instance("ip7einst", "Desk box")]);
    let calls = c.calls.clone();
    ip7d_run(c, &["instance", "address", "Desk box", "--port", "8600"]).expect("address");
    let sent = calls.lock().unwrap().clone();
    assert!(
        sent.contains(&ip7e_address_call(IP7E_HOST, "8600")),
        "{sent:?}"
    );
}

#[test]
fn v4a_an_instance_name_that_is_not_there_sends_no_write() {
    let cases: [&[&str]; 2] = [
        &["instance", "profile", "nosuch", "Desk"],
        &["instance", "address", "nosuch", "--port", "8600"],
    ];
    for args in cases {
        let c = Ip7dManager::new()
            .with_names(&[("instance", IP7E_PROFILE, "Desk")])
            .with_instances(vec![v4a_instance("ip7einst", "Desk box")]);
        let calls = c.calls.clone();
        let e = ip7d_run(c, args).expect_err("no such instance");
        let msg = format!("{e:#}");
        assert!(
            !msg.contains("instance-no-match"),
            "cli.toml has no instance-no-match: {msg}"
        );
        let sent = calls.lock().unwrap().clone();
        assert!(
            sent.iter().all(|c| !c.starts_with("set_")),
            "{args:?} sent {sent:?}"
        );
    }
}

#[test]
fn v4a_the_restart_line_names_the_instance_by_its_display_name() {
    let c = Ip7dManager::new()
        .with_names(&[("instance", IP7E_PROFILE, "Desk")])
        .with_instances(vec![v4a_instance("ip7einst", "Desk box")])
        .with_affected(pai_core::client::Affected {
            running: vec![IP7E_INSTANCE.into()],
            not_converged: vec![],
        });
    let out = ip7d_out(
        "cli::tests::v4a_the_restart_line_names_the_instance_by_its_display_name",
        move || c,
        &["instance", "profile", "Desk box", "Desk"],
    );
    let Some(out) = out else { return };
    let line = out
        .lines()
        .find(|l| l.contains("Desk box"))
        .unwrap_or_else(|| panic!("no line names Desk box:\n{out}"));
    assert!(!line.contains(IP7E_INSTANCE), "the id is printed: {line:?}");
}

/// The restart line `instance profile <display> Desk` prints for the running
/// instance `ip7einst` shown as `display` (V4a).
fn v4a_restart_line(test_path: &str, display: &str) -> String {
    let c = Ip7dManager::new()
        .with_names(&[("instance", IP7E_PROFILE, "Desk")])
        .with_instances(vec![v4a_instance(IP7E_INSTANCE, display)])
        .with_affected(pai_core::client::Affected {
            running: vec![IP7E_INSTANCE.into()],
            not_converged: vec![],
        });
    let out = ip7d_out(
        test_path,
        move || c,
        &["instance", "profile", display, "Desk"],
    );
    let Some(out) = out else { return String::new() };
    out.lines()
        .find(|l| l.contains("--instance"))
        .unwrap_or_else(|| panic!("no restart line for {display:?}:\n{out}"))
        .to_string()
}

/// A plain display name is the command's value, quoted.
#[test]
fn v4a_restart_command_quotes_the_name_when_it_is_plain() {
    let path = "cli::tests::v4a_restart_command_quotes_the_name_when_it_is_plain";
    let line = v4a_restart_line(path, "Desk box");
    if line.is_empty() {
        return;
    }
    assert!(
        line.contains("--instance \"Desk box\""),
        "the command is not quoted by name: {line:?}"
    );
}

/// A label with `"`, `$` or a backtick is not plain: the command names the id,
/// and the sentence still names the display name.
#[test]
fn v4a_restart_command_quotes_the_id_when_the_name_is_not_safe() {
    let path = "cli::tests::v4a_restart_command_quotes_the_id_when_the_name_is_not_safe";
    let display = "a\"b$c";
    let line = v4a_restart_line(path, display);
    if line.is_empty() {
        return;
    }
    assert!(
        line.contains("--instance \"ip7einst\""),
        "the command is not quoted by id: {line:?}"
    );
    assert!(
        line.contains(display),
        "{display:?} is not named in {line:?}"
    );
}

#[test]
fn v4a_show_maps_the_server_key_whatever_its_case() {
    let pool = "[default]\nServerProfile = default\n\n[ip7dp]\nserverprofile = ip7dsrv\n\n[ip7dp/ip7dmodel]\nn-gpu-layers = 20\n";
    let out = ip7d_out(
        "cli::tests::v4a_show_maps_the_server_key_whatever_its_case",
        move || v4a_named().with_pool(pool),
        &["instance-profile", "show", "Desk"],
    );
    let Some(out) = out else { return };
    assert!(
        out.contains("Big server"),
        "the server profile is not named in the show:\n{out}"
    );
    assert!(
        !out.contains(IP7D_SERVER),
        "the server profile's id is printed:\n{out}"
    );
}

// ── V4b: `pai model-profile` takes a profile by its NAME and prints it ──────
// Under the manager a section is named by its id (8 hex) and carries
// `display-name = <name>`. Both profiles of `V4B_MODELS` share one model file,
// so deleting one is refused while the other lists it.

const V4B_MODELS: &str = "[abc12345]\ndisplay-name = Fast\nmodel = /m/shared.gguf\n\n[bbbbbbbb]\ndisplay-name = Other\nmodel = /m/shared.gguf\n";

/// The id `abc12345` is named `Fast`, the id `bbbbbbbb` `Other`.
fn v4b_named() -> Ip7dManager {
    Ip7dManager::new()
        .with_file("models.ini", V4B_MODELS)
        .with_instances(vec![ip7e_row("default")])
}

/// V4b 7 (guard): a text no name or id matches keeps today's refusal.
#[test]
fn v4b_show_of_a_profile_that_is_not_there_keeps_its_text() {
    let e = ip7d_run(v4b_named(), &["model-profile", "show", "nosuch"])
        .expect_err("no profile matches");
    let text = strings::fill("model-profile-not-listed", &[&"nosuch"]);
    assert!(format!("{e:#}").contains(&text), "{e:#}");
}

/// V4b 8 (red): `list` prints the name in brackets and never the id.
#[test]
fn v4b_list_prints_the_name_and_no_id() {
    let out = ip7d_out(
        "cli::tests::v4b_list_prints_the_name_and_no_id",
        v4b_named,
        &["model-profile", "list"],
    );
    let Some(out) = out else { return };
    assert!(out.contains("[Fast]  model=/m/shared.gguf"), "{out}");
    assert!(!out.contains("abc12345"), "the id is printed:\n{out}");
}

/// V4b 9 (red): `show` takes the name and prints it as the header, with no
/// display-name line and no id.
#[test]
fn v4b_show_by_name_prints_the_name_as_the_header() {
    let out = ip7d_out(
        "cli::tests::v4b_show_by_name_prints_the_name_as_the_header",
        v4b_named,
        &["model-profile", "show", "Fast"],
    );
    let Some(out) = out else { return };
    assert!(out.contains("[Fast]"), "{out}");
    assert!(
        !out.contains("display-name"),
        "a name key is printed:\n{out}"
    );
    assert!(!out.contains("abc12345"), "the id is printed:\n{out}");
}

/// V4b 10 (red): a name matches ignoring case.
#[test]
fn v4b_show_by_name_ignores_case() {
    let out = ip7d_out(
        "cli::tests::v4b_show_by_name_ignores_case",
        v4b_named,
        &["model-profile", "show", "fast"],
    );
    let Some(out) = out else { return };
    assert!(out.contains("[Fast]"), "{out}");
}

/// V4b 11 (guard): an id is the profile it names before any name equal to it.
#[test]
fn v4b_an_id_is_the_profile_before_a_name_equal_to_it() {
    let clash = "[aaaaaaaa]\ndisplay-name = Xname\nmodel = /m/x.gguf\n\n[bbbbbbbb]\ndisplay-name = aaaaaaaa\nmodel = /m/y.gguf\n";
    let out = ip7d_out(
        "cli::tests::v4b_an_id_is_the_profile_before_a_name_equal_to_it",
        || Ip7dManager::new().with_file("models.ini", clash),
        &["model-profile", "show", "aaaaaaaa"],
    );
    let Some(out) = out else { return };
    assert!(
        out.contains("model = /m/x.gguf"),
        "not the id's profile:\n{out}"
    );
    assert!(!out.contains("/m/y.gguf"), "the name's profile:\n{out}");
}

/// V4b 12 (red): `delete` by name asks the manager's `delete_model_profile`
/// for the id.
#[test]
fn v4b_delete_by_name_asks_the_manager_for_the_id() {
    let c = v4b_named();
    let calls = c.calls.clone();
    ip7d_run(c, &["model-profile", "delete", "Fast"]).expect("delete");
    let sent = calls.lock().unwrap().clone();
    assert!(
        sent.contains(&"delete_model_profile abc12345".to_string()),
        "{sent:?}"
    );
}

/// V4b 13 (red): the manager's refusal of a delete is shown.
#[test]
fn v4b_delete_shows_the_managers_refusal() {
    use pai_core::client::ClientError;
    let refusal = ClientError::Other("V4b refusal".into());
    let c = v4b_named().refusing_model_delete(refusal.clone());
    let e = ip7d_run(c, &["model-profile", "delete", "Fast"]).expect_err("refused");
    assert!(format!("{e:#}").contains(&refusal.text()), "{e:#}");
}

/// V4b 14 (red): the delete's message names the profile, never its id.
#[test]
fn v4b_delete_by_name_prints_the_name_and_no_id() {
    let out = ip7d_out(
        "cli::tests::v4b_delete_by_name_prints_the_name_and_no_id",
        v4b_named,
        &["model-profile", "delete", "Fast"],
    );
    let Some(out) = out else { return };
    assert!(out.contains("Fast"), "{out}");
    assert!(!out.contains("abc12345"), "the id is printed:\n{out}");
}

/// V4b 15 (red): a delete refused for a shared file, under the manager, is the
/// manager's refusal and never shows an id. The model is a real file in a tempdir,
/// referenced by both profiles; the refusal leaves it on disk. The manager's words
/// name the file and the other profile that links it (`model-profile-file-shared`).
#[test]
fn v4b_delete_refused_while_shared_names_the_other_profile() {
    // PLAN 26: under the manager the manager judges sharing (its files verb answers
    // `model-profile-file-shared` for the file another profile links); the client's
    // own check runs only on Direct. The refusal reaches the user as the manager's
    // words, names the shared file, and touches nothing.
    let dir = tempfile::tempdir().expect("tempdir");
    let shared = dir.path().join("shared.gguf");
    std::fs::write(&shared, b"gguf").expect("the shared file");
    let file = shared.display();
    let text = format!(
        "[abc12345]\ndisplay-name = Fast\nmodel = {file}\n\n[bbbbbbbb]\ndisplay-name = Other\nmodel = {file}\n"
    );
    let refusal = pai_core::client::ClientError::Invalid(pai_core::checks::Refusal {
        key: "model-profile-file-shared",
        values: vec![file.to_string()],
    });
    let c = Ip7dManager::new()
        .with_file("models.ini", &text)
        .with_instances(vec![ip7e_row("default")])
        .refusing_model_delete(refusal.clone());
    let calls = c.calls.clone();
    let e = ip7d_run(
        c,
        &["model-profile", "delete", "Fast", "--delete-files", "all"],
    )
    .expect_err("the manager refuses the shared file");
    let t = format!("{e:#}");
    assert!(
        t.contains(&refusal.text()),
        "the manager's words reach the user: {t}"
    );
    assert!(!t.contains("[bbbbbbbb]"), "the refusal prints the id: {t}");
    assert!(shared.exists(), "the refused delete removed the file");
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "delete_model_profile_with_files abc12345"),
        "the manager's files verb is asked: {:?}",
        calls.lock().unwrap()
    );
}

/// V4b 15b (red): when the manager refuses the delete, `--delete-files` removes
/// no file: the section goes first, so a refusal ends the command before any
/// file is touched.
#[test]
fn v4b_a_manager_refusal_of_the_delete_removes_no_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let model = dir.path().join("fast.gguf");
    std::fs::write(&model, b"gguf").expect("the model file");
    let text = format!(
        "[abc12345]\ndisplay-name = Fast\nmodel = {}\n",
        model.display()
    );
    let refusal = pai_core::client::ClientError::Other("V4b refusal".into());
    let c = Ip7dManager::new()
        .with_file("models.ini", &text)
        .with_instances(vec![ip7e_row("default")])
        .refusing_model_delete(refusal.clone());
    let e = ip7d_run(
        c,
        &["model-profile", "delete", "Fast", "--delete-files", "all"],
    )
    .expect_err("the manager refuses");
    assert!(format!("{e:#}").contains(&refusal.text()), "{e:#}");
    assert!(model.exists(), "a refused delete removed the file");
}

/// V4b 16 (red): `server show` prints the name of the server profile the
/// instance runs (the default instance's `default`, the one the names answer).
#[test]
fn v4b_server_show_prints_the_name_of_its_server_profile() {
    let out = ip7d_out(
        "cli::tests::v4b_server_show_prints_the_name_of_its_server_profile",
        || {
            Ip7dManager::new()
                .with_names(&[("server", "default", "Main box")])
                .with_instances(vec![ip7e_row("default")])
        },
        &["server", "show"],
    );
    let Some(out) = out else { return };
    assert!(out.lines().any(|l| l.contains("Main box")), "{out}");
}

/// V4b 17 (guard): a names read that fails does not fail `server show`.
#[test]
fn v4b_server_show_still_answers_when_the_names_cannot_be_read() {
    use pai_core::client::ClientError;
    let c = Ip7dManager::new()
        .with_instances(vec![ip7e_row("default")])
        .refusing_names(ClientError::Other("V4b names".into()));
    ip7d_run(c, &["server", "show"]).expect("the command answers without the name");
}

/// V4b 18 (red): `download --id` is checked against the NAMES: a name of a
/// profile another id holds is taken. The refusal comes before any fetch; the
/// endpoint is a closed port, so nothing reaches the network.
#[test]
fn v4b_download_id_is_checked_against_the_names() {
    std::env::set_var("HF_ENDPOINT", "http://127.0.0.1:9/");
    let e = ip7d_run(
        v4b_named(),
        &["model-profile", "download", "org/repo", "--id", "Fast"],
    )
    .expect_err("the name is taken");
    let text = strings::fill("id-flag-taken", &[&"Fast"]);
    assert!(format!("{e:#}").contains(&text), "{e:#}");
}

/// V4b 19 (guard): `download --id` still refuses an id a profile holds.
#[test]
fn v4b_download_id_still_refuses_an_id_taken() {
    std::env::set_var("HF_ENDPOINT", "http://127.0.0.1:9/");
    let e = ip7d_run(
        v4b_named(),
        &["model-profile", "download", "org/repo", "--id", "abc12345"],
    )
    .expect_err("the id is taken");
    let text = strings::fill("id-flag-taken", &[&"abc12345"]);
    assert!(format!("{e:#}").contains(&text), "{e:#}");
}

/// V4b 20 (red): the `--id` help's first sentence says the value is a name
/// (today's first sentence says "id"; "file name" alone is not enough).
#[test]
fn v4b_download_id_help_says_it_is_the_name() {
    use clap::CommandFactory;
    let cmd = Cli::command();
    let download = cmd
        .find_subcommand("model-profile")
        .and_then(|m| m.find_subcommand("download"))
        .expect("model-profile download");
    let arg = download
        .get_arguments()
        .find(|a| a.get_id() == "id")
        .expect("the --id flag");
    let help = arg.get_help().map(|h| h.to_string()).unwrap_or_default();
    let first = help.split('.').next().unwrap_or("").to_lowercase();
    assert!(first.contains("name"), "{help:?}");
}

// ── F3b: `server set --models-dir` refused, `server show` names the node's folder ──

/// A manager fake whose server profile `server@default.ini` holds `profile`
/// and whose `ModelsDir()` answers `models`.
fn f3b_manager(
    profile: &str,
    models: Result<String, pai_core::client::ClientError>,
) -> crate::server_control::fake::FakeClient {
    let log = crate::server_control::fake::log();
    let mut c = crate::server_control::fake::FakeClient::new(
        &log,
        pai_core::client::InstanceState::Inactive,
    )
    .with_file("server@default.ini", profile);
    c.models_dir = models;
    c
}

/// `args` run on `client`'s manager backend, on this thread.
fn f3b_run(client: crate::server_control::fake::FakeClient, args: &[&str]) -> anyhow::Result<()> {
    let _no_config = pai_core::paths::no_machine_config();
    crate::server_control::fake::scoped(crate::server_control::fake::backend(client), || {
        let mut argv = vec!["pai"];
        argv.extend_from_slice(args);
        crate::cli::run(Cli::try_parse_from(argv).expect("F3b: the command parses"))
    })
}

/// The words `args` print on `client`'s manager, run in a child process of
/// this test binary (the CLI prints to the process's stdout; see `ip7d_out`).
/// `None` in the child, which runs the body and asserts nothing.
fn f3b_out(
    test_path: &str,
    client: impl Send + FnOnce() -> crate::server_control::fake::FakeClient,
    args: &[&str],
) -> Option<String> {
    const MARKER: &str = "PAI_F3B_CHILD";
    if std::env::var(MARKER).is_ok_and(|m| m == test_path) {
        f3b_run(client(), args).expect("the child runs the verb");
        return None;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", test_path, "--nocapture"])
        .env(MARKER, test_path)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child for {test_path} did not run exactly one passing test (exit {:?}):\n{stdout}{stderr}",
        run.status.code()
    );
    Some(stdout)
}

/// F3b (red, failure path): under the manager `server set --models-dir` is
/// refused before any write, naming `manager.ini` and its path. A blank value
/// is refused too: the flag itself is the retired key.
#[test]
fn f3b_server_set_models_dir_is_refused_under_the_manager() {
    let _no_config = pai_core::paths::no_machine_config();
    for args in [
        vec!["server", "set", "--models-dir", "/srv/node"],
        vec!["server", "set", "--models-dir", ""],
    ] {
        let c = f3b_manager("[Server]\nPort = 8080\n", Ok("/srv/node".into()));
        let files = c.files.clone();
        let before = files.lock().unwrap().clone();
        let log = c.log.clone();
        let e = f3b_run(c, &args).expect_err("the node's folder is not a server profile key");
        let msg = format!("{e:#}");
        assert!(msg.contains("manager.ini"), "{args:?}: {msg}");
        assert!(
            msg.contains(&crate::paths::manager_ini().display().to_string()),
            "{args:?}: {msg} names the path of manager.ini"
        );
        assert!(
            crate::server_control::fake::writes(&log).is_empty(),
            "{args:?}: nothing written"
        );
        assert_eq!(*files.lock().unwrap(), before, "{args:?}: no file changed");
    }
}

/// F3b (red): under the manager `server show` prints the node's folder, the
/// `ModelsDir()` answer, not the server profile's `ModelsDir` key.
#[test]
fn f3b_show_prints_the_node_folder_under_the_manager() {
    let Some(out) = f3b_out(
        "cli::tests::f3b_show_prints_the_node_folder_under_the_manager",
        || {
            f3b_manager(
                "[Server]\nModelsDir = /srv/profile\n",
                Ok("/srv/node".into()),
            )
        },
        &["server", "show"],
    ) else {
        return;
    };
    assert_eq!(row(&out, "ModelsDir:"), "/srv/node", "{out}");
}

/// F3b (red, failure path): a failed `ModelsDir()` call does not fail `server
/// show`: the rest of the rows print, and the ModelsDir row says why it has no
/// value (the call's refusal), rather than showing the profile's key as the
/// node's folder.
#[test]
fn f3b_show_with_a_failed_node_call_says_so_and_prints_the_rest() {
    let Some(out) = f3b_out(
        "cli::tests::f3b_show_with_a_failed_node_call_says_so_and_prints_the_rest",
        || {
            f3b_manager(
                "[Server]\nModelsDir = /srv/profile\n",
                Err(pai_core::client::ClientError::NotAuthorized),
            )
        },
        &["server", "show"],
    ) else {
        return;
    };
    assert!(out.contains("Threads:"), "the other rows print:\n{out}");
    let value = row(&out, "ModelsDir:");
    assert!(
        value.contains(&pai_core::client::ClientError::NotAuthorized.text()),
        "the row says the call failed: {value}"
    );
    assert!(!value.contains("/srv/profile"), "{value}");
}

/// F5: under the manager the profile's own ModelsDir is not used, so an empty
/// `ModelsDir()` answer (no node setting) shows the default folder, not the
/// profile's key. (Was F3b's pin of the profile's key.)
#[test]
fn f5_show_with_an_empty_node_answer_prints_the_default_folder() {
    let Some(out) = f3b_out(
        "cli::tests::f5_show_with_an_empty_node_answer_prints_the_default_folder",
        || f3b_manager("[Server]\nModelsDir = /srv/profile\n", Ok(String::new())),
        &["server", "show"],
    ) else {
        return;
    };
    let value = row(&out, "ModelsDir:");
    assert!(value.ends_with("(default)"), "{out}");
    assert!(!value.contains("/srv/profile"), "{out}");
}

/// F3b (day-one guard): an empty answer with no key in the profile prints the
/// instance's default folder, marked "(default)", as before.
#[test]
fn f3b_show_with_an_empty_node_answer_and_no_key_prints_the_default() {
    let Some(out) = f3b_out(
        "cli::tests::f3b_show_with_an_empty_node_answer_and_no_key_prints_the_default",
        || f3b_manager("[Server]\nPort = 8080\n", Ok(String::new())),
        &["server", "show"],
    ) else {
        return;
    };
    assert_eq!(
        row(&out, "ModelsDir:"),
        format!("{} (default)", crate::paths::default_models_dir().display()),
        "the default folder, marked: {out}"
    );
}

/// F3b (day-one guard, Direct unchanged): on macOS, `server set --models-dir`
/// writes the profile's own key, as before. Isolated: the write is the user's
/// `server.ini`.
#[test]
fn f3b_direct_server_set_still_writes_the_profile_key() {
    pai_core::isolated::isolated(
        "cli::tests::f3b_direct_server_set_still_writes_the_profile_key",
        f3b_direct_set_phase,
    );
}

fn f3b_direct_set_phase() {
    let cli = Cli::try_parse_from(["pai", "server", "set", "--models-dir", "/srv/llm"])
        .expect("F3b: the command parses");
    crate::server_control::fake::scoped(crate::server_control::Backend::Direct, || {
        crate::cli::run(cli)
    })
    .expect("the direct set runs");
    let cfg = crate::server_cfg::load().expect("the user's server.ini reads back");
    assert_eq!(cfg.models_dir.as_deref(), Some("/srv/llm"));
}

/// F3b (red, help): the flag's help names `manager.ini`, so a user who runs
/// `pai server set --help` learns where the node's folder lives.
#[test]
fn f3b_models_dir_help_names_the_manager_file() {
    use clap::CommandFactory;
    let cmd = Cli::command();
    let set = cmd
        .find_subcommand("server")
        .and_then(|s| s.find_subcommand("set"))
        .expect("server set");
    let arg = set
        .get_arguments()
        .find(|a| a.get_id().as_str() == "models_dir")
        .expect("the --models-dir flag");
    let help = arg.get_help().map(|h| h.to_string()).unwrap_or_default();
    assert!(help.contains("manager.ini"), "help: {help:?}");
}

// ── GW2c: `pai key create | list | delete`. The keys are the manager's: the
// verbs go through the client (`create_api_key`, `list_api_keys`,
// `delete_api_key`). The key text is printed once, by create, on stdout; the
// list never prints a secret. Parse pins first.

/// A well-formed key text: `pai_<8 hex>_<64 hex>`. Its secret is not real.
const GW2C_KEY: &str = concat!(
    "pai_0a1b2c3d_",
    "00112233445566778899aabbccddeeff",
    "00112233445566778899aabbccddeeff"
);

/// The manager's key verbs as a fake keeps them: the rows it lists, the text
/// `create` answers, one refusal every verb answers when set, and the calls
/// it took (`create <name>`, `list`, `delete <id>`).
struct GatewayKeys {
    calls: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    rows: Vec<pai_core::client::ApiKeyInfo>,
    created: String,
    refuse: Option<pai_core::client::ClientError>,
    /// NK3: the gateway's unit as `node_settings` reads it back; `None` is a
    /// manager that cannot answer the read.
    gateway: Option<pai_core::client::GatewayUnit>,
}

impl GatewayKeys {
    fn new(rows: Vec<pai_core::client::ApiKeyInfo>) -> Self {
        Self {
            calls: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            rows,
            created: GW2C_KEY.to_string(),
            refuse: None,
            gateway: None,
        }
    }
}

impl pai_core::client::ManagerClient for GatewayKeys {
    fn create_api_key(
        &self,
        name: &str,
    ) -> Result<pai_core::api_keys::Key, pai_core::client::ClientError> {
        self.calls.lock().unwrap().push(format!("create {name}"));
        if let Some(e) = &self.refuse {
            return Err(e.clone());
        }
        Ok(pai_core::api_keys::parse(&self.created).expect("a well-formed key text"))
    }
    fn list_api_keys(
        &self,
    ) -> Result<Vec<pai_core::client::ApiKeyInfo>, pai_core::client::ClientError> {
        self.calls.lock().unwrap().push("list".into());
        match &self.refuse {
            Some(e) => Err(e.clone()),
            None => Ok(self.rows.clone()),
        }
    }
    fn delete_api_key(&self, id: &str) -> Result<(), pai_core::client::ClientError> {
        self.calls.lock().unwrap().push(format!("delete {id}"));
        if let Some(e) = &self.refuse {
            return Err(e.clone());
        }
        // The manager's own answer to an id no key holds (`DeleteApiKey`).
        if self.rows.iter().any(|row| row.id == id) {
            Ok(())
        } else {
            Err(gw2c_unknown_key())
        }
    }
    /// NK3: the read-back `key delete` makes.
    fn node_settings(
        &self,
    ) -> Result<pai_core::client::NodeSettingsReply, pai_core::client::ClientError> {
        match &self.gateway {
            Some(g) => {
                let mut reply = ns4b_reply();
                reply.gateway = g.clone();
                Ok(reply)
            }
            None => Err(pai_core::client::ClientError::Unavailable),
        }
    }
    // The rest of the trait is not the keys' business: unreachable here.
    fn list_instances(&self) -> Result<Vec<String>, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn status(
        &self,
        _id: &str,
    ) -> Result<pai_core::client::InstanceState, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn start(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn read_file(
        &self,
        _name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, pai_core::client::ClientError> {
        Ok(None)
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn set_boot_enabled(
        &self,
        _id: &str,
        _enabled: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn authenticate(
        &self,
        _user: &str,
        _password: &str,
    ) -> Result<(bool, bool), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
}

/// The refusal the manager gives for an id no key holds.
fn gw2c_unknown_key() -> pai_core::client::ClientError {
    pai_core::client::ClientError::Invalid(pai_core::checks::Refusal {
        key: "api-key-unknown",
        values: Vec::new(),
    })
}

/// One key row: id `0a1b2c3d`, name `laptop`, created 2026-12-03 10:00 UTC, by `admin`.
fn gw2c_row() -> pai_core::client::ApiKeyInfo {
    pai_core::client::ApiKeyInfo {
        id: "0a1b2c3d".into(),
        name: "laptop".into(),
        created: 1_796_292_000,
        created_by: "admin".into(),
    }
}

/// `args` run on `backend`, on this thread; the parsed command must parse.
fn gw2c_run_on(backend: crate::server_control::Backend, args: &[&str]) -> anyhow::Result<()> {
    crate::server_control::fake::scoped(backend, || {
        let mut argv = vec!["pai"];
        argv.extend_from_slice(args);
        crate::cli::run(Cli::try_parse_from(argv).expect("GW2c: the command parses"))
    })
}

/// `args` run on `client`'s manager, on this thread.
fn gw2c_run(client: GatewayKeys, args: &[&str]) -> anyhow::Result<()> {
    use crate::server_control::{Backend, Client, ManagerBackend};
    let client = std::sync::Mutex::new(Some(client));
    let b = Backend::Manager(ManagerBackend::new(Box::new(move || {
        let c = client.lock().unwrap().take().expect("connected twice");
        Ok(Box::new(c) as Client)
    })));
    gw2c_run_on(b, args)
}

/// The stdout and stderr of `args` run on `client`'s manager, in a child
/// process of this test binary (the CLI prints to the process's streams; see
/// `f3b_out`). `None` in the child, which runs the body and asserts nothing.
fn gw2c_out(
    test_path: &str,
    client: impl Send + FnOnce() -> GatewayKeys,
    args: &[&str],
) -> Option<(String, String)> {
    const MARKER: &str = "PAI_GW2C_CHILD";
    if std::env::var(MARKER).is_ok_and(|m| m == test_path) {
        gw2c_run(client(), args).expect("the child runs the verb");
        return None;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", test_path, "--nocapture"])
        .env(MARKER, test_path)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child for {test_path} did not run exactly one passing test (exit {:?}):\n{stdout}{stderr}",
        run.status.code()
    );
    // The harness's own lines out: what the command printed is what is left.
    let harness = |l: &str| {
        l.trim().is_empty()
            || l.starts_with("running 1 test")
            || l.starts_with("test cli::")
            || l.starts_with("test result:")
    };
    let printed = |text: &str| {
        text.lines()
            .filter(|l| !harness(l))
            .collect::<Vec<_>>()
            .join("\n")
    };
    Some((printed(&stdout), printed(&stderr)))
}

/// GW2c parse: `pai key create <name>` takes one name, and the parsed command
/// carries it.
#[test]
fn gw2c_parse_create_takes_one_name() {
    let cli = Cli::try_parse_from(["pai", "key", "create", "laptop"]).expect("one name parses");
    assert!(
        matches!(&cli.command, Command::Key(KeyCmd::Create { name }) if name == "laptop"),
        "{:?}",
        cli.command
    );
}

/// GW2c parse: `create` with no name, or with two, is clap's usage error.
#[test]
fn gw2c_parse_create_refuses_a_missing_or_extra_name() {
    assert!(Cli::try_parse_from(["pai", "key", "create"]).is_err());
    assert!(Cli::try_parse_from(["pai", "key", "create", "laptop", "phone"]).is_err());
}

/// GW2c parse: `pai key list` takes no argument.
#[test]
fn gw2c_parse_list_takes_no_argument() {
    let cli = Cli::try_parse_from(["pai", "key", "list"]).expect("list parses");
    assert!(matches!(cli.command, Command::Key(KeyCmd::List)));
    assert!(Cli::try_parse_from(["pai", "key", "list", "laptop"]).is_err());
}

/// GW2c parse: `pai key delete <id>` takes one id, and no more.
#[test]
fn gw2c_parse_delete_takes_one_id() {
    let cli = Cli::try_parse_from(["pai", "key", "delete", "0a1b2c3d"]).expect("one id parses");
    assert!(
        matches!(&cli.command, Command::Key(KeyCmd::Delete { id }) if id == "0a1b2c3d"),
        "{:?}",
        cli.command
    );
    assert!(Cli::try_parse_from(["pai", "key", "delete"]).is_err());
    assert!(Cli::try_parse_from(["pai", "key", "delete", "0a1b2c3d", "0a1b2c3e"]).is_err());
}

/// GW2c parse: `pai key` alone names no verb: clap's usage error.
#[test]
fn gw2c_parse_key_alone_is_a_usage_error() {
    assert!(Cli::try_parse_from(["pai", "key"]).is_err());
}

/// GW2c: `create` sends the name as the user gave it, to the manager's
/// `CreateApiKey`, and nothing else.
#[test]
fn gw2c_create_sends_the_name_as_given() {
    let client = GatewayKeys::new(vec![]);
    let calls = client.calls.clone();
    gw2c_run(client, &["key", "create", "laptop"]).expect("create succeeds");
    assert_eq!(*calls.lock().unwrap(), ["create laptop"]);
}

/// GW2c: `create` prints the key text once, on stdout.
#[test]
fn gw2c_create_prints_the_key_text_once_on_stdout() {
    let Some((stdout, _)) = gw2c_out(
        "cli::tests::gw2c_create_prints_the_key_text_once_on_stdout",
        || GatewayKeys::new(vec![]),
        &["key", "create", "laptop"],
    ) else {
        return;
    };
    assert_eq!(stdout, GW2C_KEY, "stdout is the key text and nothing else");
}

/// GW2c: `create` says on stderr that the key is not shown again, and the
/// key text is not on stderr.
#[test]
fn gw2c_create_notes_on_stderr_that_the_key_is_not_shown_again() {
    let Some((_, stderr)) = gw2c_out(
        "cli::tests::gw2c_create_notes_on_stderr_that_the_key_is_not_shown_again",
        || GatewayKeys::new(vec![]),
        &["key", "create", "laptop"],
    ) else {
        return;
    };
    assert!(stderr.contains("again"), "stderr: {stderr}");
    assert!(!stderr.contains(GW2C_KEY), "stderr: {stderr}");
    assert!(
        stderr.contains("0a1b2c3d"),
        "the note names the id: {stderr}"
    );
    assert!(
        !stderr.contains("00112233"),
        "the note has no secret: {stderr}"
    );
}

/// GW2c: `delete` prints a text that names the id it removed.
#[test]
fn gw2c_delete_prints_a_text_naming_the_id() {
    let Some((stdout, _)) = gw2c_out(
        "cli::tests::gw2c_delete_prints_a_text_naming_the_id",
        || GatewayKeys::new(vec![gw2c_row()]),
        &["key", "delete", "0a1b2c3d"],
    ) else {
        return;
    };
    assert!(stdout.contains("0a1b2c3d"), "stdout: {stdout}");
}

/// GW2c: `list` prints each key's id, name, creation time (UTC date) and
/// creator, and never a key text.
#[test]
fn gw2c_list_prints_id_name_time_and_creator_and_no_secret() {
    let Some((stdout, _)) = gw2c_out(
        "cli::tests::gw2c_list_prints_id_name_time_and_creator_and_no_secret",
        || GatewayKeys::new(vec![gw2c_row()]),
        &["key", "list"],
    ) else {
        return;
    };
    for part in ["0a1b2c3d", "laptop", "2026-12-03", "admin"] {
        assert!(stdout.contains(part), "{part} missing: {stdout}");
    }
    assert!(!stdout.contains("pai_"), "a key text in the list: {stdout}");
    assert!(
        !stdout.contains("00112233"),
        "a secret in the list: {stdout}"
    );
}

/// GW2c: `list` with no keys prints a text, not nothing.
#[test]
fn gw2c_list_with_no_keys_prints_a_text() {
    let Some((stdout, _)) = gw2c_out(
        "cli::tests::gw2c_list_with_no_keys_prints_a_text",
        || GatewayKeys::new(vec![]),
        &["key", "list"],
    ) else {
        return;
    };
    assert!(!stdout.trim().is_empty(), "an empty list: {stdout:?}");
}

/// GW2c: `delete` sends the id as given, to the manager's `DeleteApiKey`.
#[test]
fn gw2c_delete_sends_the_id_as_given() {
    let client = GatewayKeys::new(vec![gw2c_row()]);
    let calls = client.calls.clone();
    gw2c_run(client, &["key", "delete", "0a1b2c3d"]).expect("delete succeeds");
    assert_eq!(*calls.lock().unwrap(), ["delete 0a1b2c3d"]);
}

/// GW2c: `delete` of an id no key holds shows the manager's refusal, through
/// the strings file's text.
#[test]
fn gw2c_delete_of_an_unknown_id_names_the_refusal() {
    let e = gw2c_run(
        GatewayKeys::new(vec![gw2c_row()]),
        &["key", "delete", "ffffffff"],
    )
    .expect_err("an unknown id is refused");
    assert!(
        format!("{e:#}").contains("no API key has this id"),
        "the error must name the refusal: {e:#}"
    );
}

/// GW2c: a pasted key text given to `delete` is refused as an unknown id,
/// and the error never echoes the text or its secret.
#[test]
fn gw2c_delete_with_a_pasted_key_text_is_refused_without_echo() {
    let e = gw2c_run(
        GatewayKeys::new(vec![gw2c_row()]),
        &["key", "delete", GW2C_KEY],
    )
    .expect_err("a key text is no id");
    let text = format!("{e:#}");
    assert!(text.contains("no API key has this id"), "{text}");
    assert!(!text.contains("pai_"), "the key text was echoed: {text}");
    assert!(!text.contains("00112233"), "the secret was echoed: {text}");
}

/// GW2c: the manager's refusal that a name is not valid reaches the user as
/// the strings file's text.
#[test]
fn gw2c_create_with_an_invalid_name_names_the_refusal() {
    let mut client = GatewayKeys::new(vec![]);
    client.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "api-key-name-invalid",
            values: Vec::new(),
        },
    ));
    let e = gw2c_run(client, &["key", "create", "a;b"]).expect_err("an invalid name is refused");
    assert!(
        format!("{e:#}").contains("the key name is not valid"),
        "the error must name the refusal: {e:#}"
    );
}

/// GW2c: a caller outside `pai` is refused by every key verb, with the
/// refusal the other commands show.
#[test]
fn gw2c_not_in_pai_is_refused_by_every_key_verb() {
    use pai_core::client::ClientError;
    let refusal = ClientError::NotAuthorized.text();
    for args in [
        &["key", "create", "laptop"][..],
        &["key", "list"],
        &["key", "delete", "0a1b2c3d"],
    ] {
        let mut client = GatewayKeys::new(vec![gw2c_row()]);
        client.refuse = Some(ClientError::NotAuthorized);
        let e = gw2c_run(client, args).expect_err("a non-member is refused");
        assert!(
            format!("{e:#}").contains(&refusal),
            "pai {}: {e:#}",
            args.join(" ")
        );
    }
}

/// GW2c: with no manager (macOS, or a connect that fails) every key verb is
/// refused with the text the other commands give.
#[test]
fn gw2c_no_manager_is_refused_as_the_other_commands_are() {
    use crate::server_control::{Backend, Client, ManagerBackend};
    use pai_core::client::ClientError;
    let unavailable = ClientError::Unavailable.text();
    for args in [
        &["key", "create", "laptop"][..],
        &["key", "list"],
        &["key", "delete", "0a1b2c3d"],
    ] {
        let direct = gw2c_run_on(Backend::Direct, args).expect_err("no manager");
        assert!(
            format!("{direct:#}").contains(&unavailable),
            "pai {}: {direct:#}",
            args.join(" ")
        );
        let unreachable = Backend::Manager(ManagerBackend::new(Box::new(|| {
            Err::<Client, _>(ClientError::Unavailable)
        })));
        let e = gw2c_run_on(unreachable, args).expect_err("unreachable manager");
        assert!(
            format!("{e:#}").contains(&unavailable),
            "pai {}: {e:#}",
            args.join(" ")
        );
    }
}

/// GW2c: `create` whose stdout cannot take the key (`/dev/full`, a full disk)
/// ends with an error that names the key's id and never its secret. The child
/// writes the error to a file: libtest's own output fails on a full stdout, so
/// the child first lets libtest write its header to a null stdout, then moves
/// fd 1 onto `/dev/full` inside the body.
#[cfg(target_os = "linux")]
#[test]
fn gw2c_create_with_a_failed_stdout_names_the_id_and_not_the_secret() {
    const MARKER: &str = "PAI_GW2C_FULL_CHILD";
    const ERR_FILE: &str = "PAI_GW2C_FULL_ERR";
    let test_path = "cli::tests::gw2c_create_with_a_failed_stdout_names_the_id_and_not_the_secret";
    if std::env::var(MARKER).is_ok_and(|m| m == test_path) {
        extern "C" {
            fn dup2(old: i32, new: i32) -> i32;
        }
        use std::os::unix::io::AsRawFd;
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .expect("/dev/full");
        // SAFETY: both descriptors are open; fd 1 is this process's stdout.
        assert!(unsafe { dup2(full.as_raw_fd(), 1) } >= 0, "dup2 failed");
        let e = gw2c_run(GatewayKeys::new(vec![]), &["key", "create", "laptop"])
            .expect_err("a failed write of the key is an error");
        let file = std::env::var(ERR_FILE).expect("the error file");
        std::fs::write(file, format!("{e:#}")).expect("the error file is written");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("err.txt");
    std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", test_path])
        .env(MARKER, test_path)
        .env(ERR_FILE, &file)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("spawn the child");
    let text = std::fs::read_to_string(&file).expect("the child wrote its error");
    assert!(
        text.contains("0a1b2c3d"),
        "the error must name the id: {text}"
    );
    assert!(
        !text.contains(GW2C_KEY) && !text.contains("00112233"),
        "the error must not carry the secret: {text}"
    );
}

// ── Brief 47: `pai server set --nccl-socket-ifname` and its show row ──

/// NS.13: the flag parses into the field, as typed.
#[test]
fn server_set_takes_the_nccl_socket_ifname_flag() {
    let cli = Cli::try_parse_from(["pai", "server", "set", "--nccl-socket-ifname", "eth0"])
        .expect("the flag parses");
    match cli.command {
        Command::Server(ServerCmd::Set(s)) => {
            assert_eq!(s.nccl_socket_ifname.as_deref(), Some("eth0"));
        }
        _ => panic!("not server set"),
    }
}

/// NS.13: the value lands trimmed, the rule's form.
#[test]
fn server_set_apply_sets_the_nccl_socket_ifname_trimmed() {
    let mut cfg = ServerConfig::default();
    ServerSet {
        nccl_socket_ifname: Some(" eth0 ".into()),
        ..ServerSet::default()
    }
    .apply(&mut cfg);
    assert_eq!(cfg.nccl_socket_ifname.as_deref(), Some("eth0"));
}

/// NS.13: a blank value clears the name back to the commented line, as
/// `--state-dir ""` does.
#[test]
fn server_set_apply_blank_nccl_socket_ifname_clears_it() {
    let mut cfg = ServerConfig {
        nccl_socket_ifname: Some("eth0".into()),
        ..Default::default()
    };
    ServerSet {
        nccl_socket_ifname: Some("  ".into()),
        ..ServerSet::default()
    }
    .apply(&mut cfg);
    assert_eq!(cfg.nccl_socket_ifname, None);
}

/// NS.15: `server show` prints the row right after `CudaAllreduce:`, and
/// `lo (default)` when the name is unset.
#[test]
fn show_prints_the_nccl_socket_ifname_row_after_cuda_allreduce_as_lo_when_unset() {
    let show = |cfg: &ServerConfig| {
        show_lines_for(
            cfg,
            server_control::Kind::Manager,
            server_control::Os::Linux,
            Path::new(LINUX_INSTANCE_MODELS),
            Path::new(LINUX_INSTANCE_STATE),
            false,
        )
    };
    let out = show(&ServerConfig::default());
    let lines: Vec<&str> = out.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.trim_start().starts_with("NcclSocketIfname:"))
        .unwrap_or_else(|| panic!("no NcclSocketIfname row:\n{out}"));
    assert!(
        lines[at].ends_with("lo (default)"),
        "unset is not lo (default): {:?}",
        lines[at]
    );
    assert!(
        lines[at - 1].trim_start().starts_with("CudaAllreduce:"),
        "the row is not right after CudaAllreduce: {:?}",
        lines[at - 1]
    );
}

/// NS.13: the flag's `--help` line, literal (`--help` is not a strings key).
#[test]
fn server_set_nccl_socket_ifname_help_line_is_the_brief_s() {
    use clap::CommandFactory;
    let cmd = Cli::command();
    let set = cmd
        .find_subcommand("server")
        .and_then(|s| s.find_subcommand("set"))
        .expect("pai server set");
    let arg = set
        .get_arguments()
        .find(|a| a.get_id() == "nccl_socket_ifname")
        .expect("a --nccl-socket-ifname flag");
    assert_eq!(arg.get_long(), Some("nccl-socket-ifname"));
    assert_eq!(
        arg.get_help().map(|h| h.to_string()).as_deref(),
        Some(
            "Bootstrap interface of RCCL/NCCL (env NCCL_SOCKET_IFNAME), exported with --cuda-allreduce nccl or default; empty = lo."
        ),
    );
}

// ── NS4b: `pai node show | set`. The settings are the manager's: the verbs go
// through the client (`node_settings`, `set_node_setting`). Parse pins first.

/// The node's settings as the fake answers them, the reply's rows in the order
/// `node show` prints them.
fn ns4b_reply() -> pai_core::client::NodeSettingsReply {
    use pai_core::client::{GatewayUnit, NodeSettingRow, NodeSettingsReply};
    let row = |name: &str, value: Option<&str>, effective: Option<&str>| NodeSettingRow {
        name: name.into(),
        value: value.map(str::to_string),
        effective: effective.map(str::to_string),
        reason: None,
        bind: None,
        port: None,
        legacy: None,
        revision: Some(format!("rev-{name}")),
        urls: Vec::new(),
    };
    NodeSettingsReply {
        settings: vec![
            row("web.listen", Some("0.0.0.0:24601"), Some("0.0.0.0:24601")),
            row(
                "gateway.listen",
                Some("127.0.0.1:23600"),
                Some("127.0.0.1:23600"),
            ),
            row("node.engine-ports", None, Some("23620-23699")),
            row("node.models-dir", None, None),
            row("web.session-idle", Some("45"), Some("45")),
        ],
        gateway: GatewayUnit {
            open: "no".into(),
            installed: true,
            enabled: false,
            state: "failed".into(),
        },
        gateway_source: "manager".into(),
        gateway_row: None,
    }
}

/// The manager's node settings as a fake keeps them: the reply, the calls it
/// took (`node_settings`, `set_node_setting|<key>|<value>|<expected>`), and one
/// refusal the write answers when set.
struct NodeSettingsFake {
    calls: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    reply: pai_core::client::NodeSettingsReply,
    refuse: Option<pai_core::client::ClientError>,
    /// NK3: when set, every `node_settings` read after the first fails.
    later_reads_fail: bool,
}

impl NodeSettingsFake {
    fn new(reply: pai_core::client::NodeSettingsReply) -> Self {
        Self {
            calls: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            reply,
            refuse: None,
            later_reads_fail: false,
        }
    }
}

impl pai_core::client::ManagerClient for NodeSettingsFake {
    fn node_settings(
        &self,
    ) -> Result<pai_core::client::NodeSettingsReply, pai_core::client::ClientError> {
        let mut calls = self.calls.lock().unwrap();
        let again = calls.iter().any(|c| c == "node_settings");
        calls.push("node_settings".into());
        if self.later_reads_fail && again {
            return Err(pai_core::client::ClientError::Unavailable);
        }
        Ok(self.reply.clone())
    }
    fn set_node_setting(
        &self,
        key: &str,
        value: &str,
        expected: &str,
    ) -> Result<(), pai_core::client::ClientError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("set_node_setting|{key}|{value}|{expected}"));
        match &self.refuse {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
    /// NS7b: the switch is recorded, and refused when `refuse` is set.
    fn set_gateway_enabled(&self, on: bool) -> Result<(), pai_core::client::ClientError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("set_gateway_enabled|{on}"));
        match &self.refuse {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
    // The rest of the trait is not the node settings' business: unreachable here.
    fn list_instances(&self) -> Result<Vec<String>, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn status(
        &self,
        _id: &str,
    ) -> Result<pai_core::client::InstanceState, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn start(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn read_file(
        &self,
        _name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn write_file(
        &self,
        _name: &str,
        _text: &str,
        _keep_api_key: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn set_boot_enabled(
        &self,
        _id: &str,
        _enabled: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn authenticate(
        &self,
        _user: &str,
        _password: &str,
    ) -> Result<(bool, bool), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
}

/// `args` run on `client`'s manager, on this thread, as `gw2c_run` does.
fn ns4b_run(client: NodeSettingsFake, args: &[&str]) -> anyhow::Result<()> {
    use crate::server_control::{Backend, Client, ManagerBackend};
    let client = std::sync::Mutex::new(Some(client));
    let b = Backend::Manager(ManagerBackend::new(Box::new(move || {
        let c = client.lock().unwrap().take().expect("connected twice");
        Ok(Box::new(c) as Client)
    })));
    gw2c_run_on(b, args)
}

/// NS4b parse pins: `show`, `set` with its value (an empty value included, the
/// removal), and a set with no value or a setting outside the closed list, refused.
#[test]
fn ns4b_the_node_commands_parse() {
    for args in [
        vec!["pai", "node", "show"],
        vec!["pai", "node", "set", "gateway-listen", "127.0.0.1:23605"],
        vec!["pai", "node", "set", "gateway-listen", ""],
        vec!["pai", "node", "set", "engine-ports", "23620-23699"],
    ] {
        assert!(Cli::try_parse_from(&args).is_ok(), "NS4b: {args:?} parses");
    }
    assert!(
        Cli::try_parse_from(["pai", "node", "set", "gateway-listen"]).is_err(),
        "NS4b: a set needs its value"
    );
    assert!(
        Cli::try_parse_from(["pai", "node", "set", "no-such-setting", "x"]).is_err(),
        "NS4b: a setting outside the closed list is refused at parse"
    );
}

/// NS4b: `pai node set gateway-listen <value>` writes through `set_node_setting`
/// with the line the page read as `expected` (read first, through `node_settings`).
#[test]
fn ns4b_pai_node_set_writes_with_the_line_it_read_as_expected() {
    let fake = NodeSettingsFake::new(ns4b_reply());
    let calls = fake.calls.clone();
    ns4b_run(fake, &["node", "set", "gateway-listen", "127.0.0.1:23605"])
        .expect("NS4b: the write answers ok");
    assert_eq!(
        *calls.lock().unwrap(),
        vec![
            "node_settings".to_string(),
            "set_node_setting|gateway.listen|127.0.0.1:23605|rev-gateway.listen".to_string(),
        ]
    );
}

/// NS4b: an empty value is sent as the empty text, which removes the line.
#[test]
fn ns4b_pai_node_set_with_an_empty_value_sends_the_removal() {
    let fake = NodeSettingsFake::new(ns4b_reply());
    let calls = fake.calls.clone();
    ns4b_run(fake, &["node", "set", "gateway-listen", ""]).expect("NS4b: the removal answers ok");
    assert!(
        calls
            .lock()
            .unwrap()
            .contains(&"set_node_setting|gateway.listen||127.0.0.1:23600".to_string()),
        "NS4b: the removal is the empty value: {:?}",
        calls.lock().unwrap()
    );
}

/// NS4b: a refused value fails the command with the refusal's text, naming the
/// value and not the bare key.
#[test]
fn ns4b_pai_node_set_refusal_names_the_value_in_its_text() {
    let mut fake = NodeSettingsFake::new(ns4b_reply());
    fake.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "node-listen-invalid",
            values: vec!["localhost:23605".into()],
        },
    ));
    let err = ns4b_run(fake, &["node", "set", "gateway-listen", "localhost:23605"])
        .expect_err("NS4b: a refused value fails the command");
    let text = format!("{err:#}");
    assert!(
        text.contains("localhost:23605"),
        "NS4b: the refusal names the value: {text:?}"
    );
    assert!(
        !text.contains("node-listen-invalid"),
        "NS4b: the text is not the bare key: {text:?}"
    );
}

/// NS4b: `pai node show` prints each setting with its effective value and the
/// gateway's state. Read in a child process, as `gw2c_out` does (stdout).
#[test]
fn ns4b_pai_node_show_prints_each_setting_with_its_effective_value() {
    const MARKER: &str = "PAI_NS4B_CHILD";
    const PATH: &str =
        "cli::tests::ns4b_pai_node_show_prints_each_setting_with_its_effective_value";
    if std::env::var(MARKER).is_ok_and(|m| m == PATH) {
        ns4b_run(NodeSettingsFake::new(ns4b_reply()), &["node", "show"])
            .expect("NS4b: show answers");
        return;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", PATH, "--nocapture"])
        .env(MARKER, PATH)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child did not run exactly one passing test:\n{stdout}"
    );
    for needle in [
        "gateway.listen",
        "127.0.0.1:23600",
        "node.engine-ports",
        "23620-23699",
        "failed",
    ] {
        assert!(
            stdout.contains(needle),
            "NS4b: show prints {needle:?}: {stdout}"
        );
    }
}

/// NS4b leftover: a row's `reason` reaches `pai node show` as its text, the
/// key's cli.toml entry with its values filled in (the row travels the wire as
/// `{key, args}`, the CLI renders it). Read in a child process, as the show pin
/// above does.
#[test]
fn ns4b_pai_node_show_prints_a_rows_reason_as_its_text() {
    const MARKER: &str = "PAI_NS4B_REASON_CHILD";
    const PATH: &str = "cli::tests::ns4b_pai_node_show_prints_a_rows_reason_as_its_text";
    if std::env::var(MARKER).is_ok_and(|m| m == PATH) {
        let mut reply = ns4b_reply();
        // The third row is `node.engine-ports`, the key `engine-ports-invalid`
        // belongs to, with one `{0}` in cli.toml.
        reply.settings[2].reason = Some(pai_core::client::Reason {
            key: "engine-ports-invalid".into(),
            args: vec!["9-1".into()],
        });
        ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("NS4b: show answers");
        return;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", PATH, "--nocapture"])
        .env(MARKER, PATH)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child did not run exactly one passing test:\n{stdout}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let value = "9-1".to_string();
    let expected = strings::fill("engine-ports-invalid", &[&value]);
    assert!(
        stdout.contains(&expected),
        "NS4b: the reason is printed as its text, want {expected:?}: {stdout}"
    );
}

/// NS5c: `web-listen` is a `pai node set` setting, and the parse of its value
/// takes the address as the other settings do.
#[test]
fn ns5c_pai_node_set_web_listen_parses() {
    assert!(
        Cli::try_parse_from(["pai", "node", "set", "web-listen", "127.0.0.1:23611"]).is_ok(),
        "NS5c: web-listen with its address parses"
    );
}

/// The child-process leg of the NS5c output pins: `path` is this test's full
/// path, run in a child with `--nocapture` so its stdout can be read. The child
/// is the one that runs the test body (the marker says so).
fn ns5c_in_child(path: &str) -> bool {
    std::env::var("PAI_NS5C_CHILD").is_ok_and(|m| m == path)
}

/// The child's stdout, and a check that the child ran exactly one passing test.
fn ns5c_child_stdout(path: &str) -> String {
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", path, "--nocapture"])
        .env("PAI_NS5C_CHILD", path)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child did not run exactly one passing test:\n{stdout}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    stdout
}

/// The text of the restart notice, which must exist under its key in cli.toml
/// (`node-set-restart`, the key NS5c names): `strings::t` gives back a missing key.
fn ns5c_restart_notice() -> String {
    const KEY: &str = "node-set-restart";
    let text = strings::t(KEY);
    assert!(text != KEY, "NS5c: {KEY} is in cli.toml: {text:?}");
    text
}

/// NS5c: `pai node set web-listen <addr>` writes the address, its `expected`
/// read first, and prints the restart notice and the url of the new address
/// (loopback for a loopback address).
#[test]
fn ns5c_pai_node_set_web_listen_prints_the_restart_notice_and_the_url() {
    const PATH: &str =
        "cli::tests::ns5c_pai_node_set_web_listen_prints_the_restart_notice_and_the_url";
    if ns5c_in_child(PATH) {
        let fake = NodeSettingsFake::new(ns4b_reply());
        let calls = fake.calls.clone();
        ns4b_run(fake, &["node", "set", "web-listen", "127.0.0.1:23611"])
            .expect("NS5c: the write answers ok");
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                "node_settings".to_string(),
                "set_node_setting|web.listen|127.0.0.1:23611|rev-web.listen".to_string(),
            ]
        );
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    let notice = ns5c_restart_notice();
    assert!(
        stdout.contains(&notice),
        "NS5c: the notice is printed: {stdout}"
    );
    assert!(
        stdout.contains("http://127.0.0.1:23611/"),
        "NS5c: the url of the new address is printed: {stdout}"
    );
}

/// NS5c: a wildcard address is shown as loopback, the url a browser on this
/// machine can open: `0.0.0.0:23611` prints `http://127.0.0.1:23611/`.
#[test]
fn ns5c_pai_node_set_web_listen_wildcard_is_shown_as_loopback() {
    const PATH: &str = "cli::tests::ns5c_pai_node_set_web_listen_wildcard_is_shown_as_loopback";
    if ns5c_in_child(PATH) {
        let fake = NodeSettingsFake::new(ns4b_reply());
        ns4b_run(fake, &["node", "set", "web-listen", "0.0.0.0:23611"])
            .expect("NS5c: the wildcard write answers ok");
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    assert!(
        stdout.contains("http://127.0.0.1:23611/"),
        "NS5c: the wildcard is shown as loopback: {stdout}"
    );
    assert!(
        !stdout.contains("http://0.0.0.0"),
        "NS5c: the wildcard is never a link: {stdout}"
    );
}

/// NS5c: a LAN address is shown as it is, with the new port.
#[test]
fn ns5c_pai_node_set_web_listen_lan_address_is_shown_as_it_is() {
    const PATH: &str = "cli::tests::ns5c_pai_node_set_web_listen_lan_address_is_shown_as_it_is";
    if ns5c_in_child(PATH) {
        let fake = NodeSettingsFake::new(ns4b_reply());
        ns4b_run(fake, &["node", "set", "web-listen", "192.168.1.5:23611"])
            .expect("NS5c: the LAN write answers ok");
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    assert!(
        stdout.contains("http://192.168.1.5:23611/"),
        "NS5c: the LAN url is printed: {stdout}"
    );
}

/// NS5c (assumed): a value equal to the line the node already has changes
/// nothing, so no restart notice is printed. Its precondition is the key's text.
#[test]
fn ns5c_pai_node_set_web_listen_unchanged_prints_no_restart_notice() {
    const PATH: &str =
        "cli::tests::ns5c_pai_node_set_web_listen_unchanged_prints_no_restart_notice";
    if ns5c_in_child(PATH) {
        let fake = NodeSettingsFake::new(ns4b_reply());
        ns4b_run(fake, &["node", "set", "web-listen", "0.0.0.0:24601"])
            .expect("NS5c: the unchanged write answers ok");
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    let notice = ns5c_restart_notice();
    assert!(
        !stdout.contains(&notice),
        "NS5c: an unchanged value prints no notice: {stdout}"
    );
}

/// NS5c (architect review): an empty `web-listen` value is the install's
/// 127.0.0.1:23601. With that line already in place nothing moved, so no restart
/// notice is printed (the CLI compares the raw value, which is the defect).
#[test]
fn ns5c_pai_node_set_web_listen_empty_on_the_install_line_prints_no_restart_notice() {
    const PATH: &str = "cli::tests::ns5c_pai_node_set_web_listen_empty_on_the_install_line_prints_no_restart_notice";
    if ns5c_in_child(PATH) {
        let mut reply = ns4b_reply();
        reply.settings[0].value = Some("127.0.0.1:23601".into());
        reply.settings[0].effective = Some("127.0.0.1:23601".into());
        let fake = NodeSettingsFake::new(reply);
        let calls = fake.calls.clone();
        ns4b_run(fake, &["node", "set", "web-listen", ""])
            .expect("NS5c: the empty write answers ok");
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                "node_settings".to_string(),
                "set_node_setting|web.listen||127.0.0.1:23601".to_string(),
            ]
        );
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    let notice = ns5c_restart_notice();
    assert!(
        !stdout.contains(&notice),
        "NS5c: an empty value that is the install line prints no notice; child stdout:\n{stdout}"
    );
}

// ── NS7b: `pai gateway on|off` through the manager's switch. Parse pins first.

/// NS7b: `pai gateway on` switches the gateway on through `set_gateway_enabled`
/// with `true`, and `off` with `false`.
#[test]
fn ns7b_pai_gateway_on_and_off_switch_through_the_manager() {
    let fake = NodeSettingsFake::new(ns4b_reply());
    let calls = fake.calls.clone();
    ns4b_run(fake, &["gateway", "on"]).expect("NS7b: the switch on answers ok");
    let fake = NodeSettingsFake::new(ns4b_reply());
    let off_calls = fake.calls.clone();
    ns4b_run(fake, &["gateway", "off"]).expect("NS7b: the switch off answers ok");
    let sets = |c: &std::sync::Arc<std::sync::Mutex<Vec<String>>>| -> Vec<String> {
        c.lock()
            .unwrap()
            .iter()
            .filter(|call| call.starts_with("set_gateway_enabled"))
            .cloned()
            .collect()
    };
    assert_eq!(sets(&calls), vec!["set_gateway_enabled|true".to_string()]);
    assert_eq!(
        sets(&off_calls),
        vec!["set_gateway_enabled|false".to_string()]
    );
}

/// NS7b: `pai gateway` with no word, or a word that is neither `on` nor `off`, is
/// refused before the manager is asked (`run_gateway` checks the word, clap does not).
#[test]
fn ns7b_pai_gateway_with_no_on_or_off_is_refused_before_the_manager_is_asked() {
    for args in [&["gateway"][..], &["gateway", "maybe"][..]] {
        let fake = NodeSettingsFake::new(ns4b_reply());
        let calls = fake.calls.clone();
        assert!(ns4b_run(fake, args).is_err(), "NS7b: {args:?} is refused");
        assert!(
            calls.lock().unwrap().is_empty(),
            "NS7b: {args:?}: {:?}",
            calls.lock().unwrap()
        );
    }
}

/// NS7b: a refused switch fails the command with the cli.toml text of its key, not
/// the bare key.
#[test]
fn ns7b_pai_gateway_refusal_prints_its_text_not_the_key() {
    let mut fake = NodeSettingsFake::new(ns4b_reply());
    fake.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "gateway-not-installed",
            values: vec![],
        },
    ));
    let err = ns4b_run(fake, &["gateway", "on"]).expect_err("NS7b: a refused switch fails");
    let text = format!("{err:#}");
    let expected = strings::t("gateway-not-installed");
    assert!(
        expected != "gateway-not-installed",
        "NS7b: the key is in cli.toml"
    );
    assert!(
        text.contains(&expected),
        "NS7b: the refusal's text: {text:?}"
    );
    assert!(
        !text.contains("gateway-not-installed"),
        "NS7b: not the bare key: {text:?}"
    );
}

/// NS7b: `pai gateway on` prints the state the gateway is in after the switch: the
/// child process runs this test with its stdout kept.
#[test]
fn ns7b_pai_gateway_on_prints_the_state_after_the_switch() {
    const PATH: &str = "cli::tests::ns7b_pai_gateway_on_prints_the_state_after_the_switch";
    const MARKER: &str = "PAI_NS7B_CHILD";
    if std::env::var(MARKER).is_ok_and(|m| m == PATH) {
        let mut reply = ns4b_reply();
        reply.gateway = pai_core::client::GatewayUnit {
            installed: true,
            enabled: true,
            state: "active".into(),
            open: "no".into(),
        };
        ns4b_run(NodeSettingsFake::new(reply), &["gateway", "on"])
            .expect("NS7b: the switch answers");
        return;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", PATH, "--nocapture"])
        .env(MARKER, PATH)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child did not run exactly one passing test:\n{stdout}"
    );
    assert!(
        stdout.contains("active"),
        "NS7b: the state after the switch is printed: {stdout}"
    );
}

// ── NS6b: `pai node set models-dir <path>`, an empty path removing the line.

/// The NS4b reply with `node.models-dir` holding `models_dir`.
fn ns6b_reply(models_dir: Option<&str>) -> pai_core::client::NodeSettingsReply {
    let mut reply = ns4b_reply();
    assert_eq!(reply.settings[3].name, "node.models-dir");
    reply.settings[3].value = models_dir.map(str::to_string);
    reply
}

/// `args` run on `client`'s manager, parsed as `pai` parses them (NS6b).
fn ns6b_run(client: NodeSettingsFake, args: &[&str]) -> anyhow::Result<()> {
    use crate::server_control::{Backend, Client, ManagerBackend};
    let client = std::sync::Mutex::new(Some(client));
    let b = Backend::Manager(ManagerBackend::new(Box::new(move || {
        let c = client.lock().unwrap().take().expect("connected twice");
        Ok(Box::new(c) as Client)
    })));
    crate::server_control::fake::scoped(b, || {
        let mut argv = vec!["pai"];
        argv.extend_from_slice(args);
        crate::cli::run(Cli::try_parse_from(argv).expect("NS6b: the command parses"))
    })
}

/// NS6b parse pins: a folder, and the empty folder that removes the line.
#[test]
fn ns6b_the_models_dir_command_parses() {
    for args in [
        vec!["pai", "node", "set", "models-dir", "/srv/models"],
        vec!["pai", "node", "set", "models-dir", ""],
    ] {
        assert!(Cli::try_parse_from(&args).is_ok(), "NS6b: {args:?} parses");
    }
}

/// NS6b: `pai node set models-dir <path>` reads the line first and writes the
/// path as `node.models-dir`, with the folder it read as `expected`.
#[test]
fn ns6b_pai_node_set_models_dir_writes_with_the_folder_it_read_as_expected() {
    let fake = NodeSettingsFake::new(ns6b_reply(Some("/srv/old-models")));
    let calls = fake.calls.clone();
    ns6b_run(fake, &["node", "set", "models-dir", "/srv/models"])
        .expect("NS6b: the write answers ok");
    assert_eq!(
        *calls.lock().unwrap(),
        vec![
            "node_settings".to_string(),
            "set_node_setting|node.models-dir|/srv/models|/srv/old-models".to_string(),
        ]
    );
}

/// NS6b: an empty path is sent as the empty text, which removes the line.
#[test]
fn ns6b_pai_node_set_models_dir_empty_sends_the_removal() {
    let fake = NodeSettingsFake::new(ns6b_reply(Some("/srv/old-models")));
    let calls = fake.calls.clone();
    ns6b_run(fake, &["node", "set", "models-dir", ""]).expect("NS6b: the removal answers ok");
    assert!(
        calls
            .lock()
            .unwrap()
            .contains(&"set_node_setting|node.models-dir||/srv/old-models".to_string()),
        "NS6b: the removal is the empty value: {:?}",
        calls.lock().unwrap()
    );
}

/// NS6b: a refused folder fails the command with its `cli.toml` text, naming the
/// folder and the account, and not the bare key.
#[test]
fn ns6b_pai_node_set_models_dir_refusal_names_the_folder_and_the_account() {
    let mut fake = NodeSettingsFake::new(ns6b_reply(None));
    fake.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "node-models-dir-no-access",
            values: vec!["/srv/locked".into(), "private-ai".into()],
        },
    ));
    let err = ns6b_run(fake, &["node", "set", "models-dir", "/srv/locked"])
        .expect_err("NS6b: a refused folder fails the command");
    let text = format!("{err:#}");
    assert!(
        text.contains("/srv/locked") && text.contains("private-ai"),
        "NS6b: the refusal names the folder and the account: {text:?}"
    );
    assert!(
        !text.contains("node-models-dir-no-access"),
        "NS6b: the text is not the bare key: {text:?}"
    );
}

// ── BL5: `pai node set <web|gateway>-listen --bind`, `pai instance address --bind` ──

/// BL5 parse pins: the bind flags beside the literal form, and their clap
/// conflicts. The pins that name a conflict pass today only because the flag is
/// unknown (a day-one green guard).
#[test]
fn bl5_1_node_set_bind_parses_with_a_port() {
    for args in [
        vec![
            "pai",
            "node",
            "set",
            "web-listen",
            "--bind",
            "localhost",
            "--port",
            "23611",
        ],
        vec![
            "pai",
            "node",
            "set",
            "gateway-listen",
            "--bind",
            "eno1",
            "--port",
            "23612",
        ],
    ] {
        assert!(Cli::try_parse_from(&args).is_ok(), "BL5: {args:?} parses");
    }
}

#[test]
fn bl5_1_node_set_bind_and_a_literal_value_are_one_choice() {
    assert!(
        Cli::try_parse_from([
            "pai",
            "node",
            "set",
            "web-listen",
            "127.0.0.1:23611",
            "--bind",
            "localhost"
        ])
        .is_err(),
        "BL5: a literal value and --bind are a usage error"
    );
}

#[test]
fn bl5_1_node_set_port_needs_a_bind() {
    // Assumption: a port alone names no choice.
    assert!(
        Cli::try_parse_from(["pai", "node", "set", "web-listen", "--port", "23611"]).is_err(),
        "BL5: --port without --bind is a usage error"
    );
}

#[test]
fn bl5_2_instance_address_bind_parses_with_a_port_or_dynamic() {
    for flags in [
        vec!["--bind", "localhost", "--port", "8601"],
        vec!["--bind", "localhost", "--dynamic-port"],
    ] {
        let mut args = vec!["pai", "instance", "address", IP7E_INSTANCE];
        args.extend_from_slice(&flags);
        assert!(Cli::try_parse_from(&args).is_ok(), "BL5: {args:?} parses");
    }
}

#[test]
fn bl5_2_instance_address_bind_conflicts_with_host_and_clear_host() {
    for flags in [
        vec!["--bind", "localhost", "--host", "10.0.0.1"],
        vec!["--bind", "localhost", "--clear-host"],
    ] {
        let mut args = vec!["pai", "instance", "address", IP7E_INSTANCE];
        args.extend_from_slice(&flags);
        assert!(
            Cli::try_parse_from(&args).is_err(),
            "BL5: {args:?} is a usage error"
        );
    }
}

#[test]
fn bl5_2_instance_address_port_and_dynamic_port_conflict() {
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance",
            "address",
            IP7E_INSTANCE,
            "--bind",
            "localhost",
            "--port",
            "8601",
            "--dynamic-port"
        ])
        .is_err(),
        "BL5: a port and a dynamic port are one choice"
    );
}

#[test]
fn bl5_2_instance_address_dynamic_port_needs_a_bind() {
    // Assumption: the dynamic port is a flag of a bind choice.
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance",
            "address",
            IP7E_INSTANCE,
            "--dynamic-port"
        ])
        .is_err(),
        "BL5: --dynamic-port without --bind is a usage error"
    );
}

#[test]
fn bl5_3_node_interfaces_parses() {
    assert!(
        Cli::try_parse_from(["pai", "node", "interfaces"]).is_ok(),
        "BL5: pai node interfaces parses"
    );
}

/// BL5: `pai node set web-listen --bind localhost --port 23611` writes the value
/// as the JSON object `{"bind", "port"}` through `set_node_setting`.
#[test]
fn bl5_1_node_set_bind_sends_the_json_object() {
    let fake = NodeSettingsFake::new(ns4b_reply());
    let calls = fake.calls.clone();
    ns4b_run(
        fake,
        &[
            "node",
            "set",
            "web-listen",
            "--bind",
            "localhost",
            "--port",
            "23611",
        ],
    )
    .expect("BL5: the write answers ok");
    let calls = calls.lock().unwrap().clone();
    let sent = calls
        .iter()
        .find(|c| c.starts_with("set_node_setting|web.listen|"))
        .unwrap_or_else(|| panic!("BL5: no write of web.listen: {calls:?}"));
    // The value is the JSON object of exactly `bind` and `port` (no serde_json
    // in this crate): the two members, each as its own pair.
    let value = sent.split('|').nth(2).expect("the value");
    assert!(
        value.starts_with('{') && value.ends_with('}'),
        "BL5: {value:?}"
    );
    assert_eq!(
        value.matches("\":").count(),
        2,
        "BL5: two members: {value:?}"
    );
    assert!(value.contains("\"bind\":\"localhost\""), "BL5: {value:?}");
    assert!(value.contains("\"port\":23611"), "BL5: {value:?}");
}

/// BL5c: a bind text with a quote and a backslash is sent as valid JSON: the
/// `"` and the `\` are escaped, the `bind` member is the input exactly, and the
/// object still has its two members (`a"b\c` is the text `a\"b\\c` in JSON).
#[test]
fn bl5_1c_node_set_bind_escapes_quote_and_backslash() {
    let fake = NodeSettingsFake::new(ns4b_reply());
    let calls = fake.calls.clone();
    ns4b_run(
        fake,
        &[
            "node",
            "set",
            "web-listen",
            "--bind",
            "a\"b\\c",
            "--port",
            "23601",
        ],
    )
    .expect("BL5c: the write answers ok");
    let calls = calls.lock().unwrap().clone();
    let sent = calls
        .iter()
        .find(|c| c.starts_with("set_node_setting|web.listen|"))
        .unwrap_or_else(|| panic!("BL5c: no write of web.listen: {calls:?}"));
    let value = sent.split('|').nth(2).expect("the value");
    assert_eq!(
        value, r#"{"bind":"a\"b\\c","port":23601}"#,
        "BL5c: the bind text is escaped as JSON: {value:?}"
    );
}

/// BL5: a refused bind choice fails the command with the refusal's text, which
/// names the interface and not the bare key (the cli.toml text is `bind-interface-unknown`).
#[test]
fn bl5_1_node_set_bind_refusal_names_the_interface() {
    let mut fake = NodeSettingsFake::new(ns4b_reply());
    fake.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "bind-interface-unknown",
            values: vec!["wlan9".into()],
        },
    ));
    let err = ns4b_run(
        fake,
        &[
            "node",
            "set",
            "web-listen",
            "--bind",
            "wlan9",
            "--port",
            "23611",
        ],
    )
    .expect_err("BL5: a refused choice fails the command");
    let text = format!("{err:#}");
    assert!(
        text.contains("wlan9"),
        "BL5: the text names the interface: {text:?}"
    );
    assert!(
        !text.contains("bind-interface-unknown"),
        "BL5: the text is not the bare key: {text:?}"
    );
}

/// BL5: `pai instance address I --bind localhost --port 8601` calls
/// `set_instance_bind` with the bind, the port and the record as the revision.
#[test]
fn bl5_2_instance_address_bind_calls_set_instance_bind() {
    let c = ip7e_manager();
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance",
            "address",
            IP7E_INSTANCE,
            "--bind",
            "localhost",
            "--port",
            "8601",
        ],
    )
    .expect("BL5: the address answers ok");
    let calls = calls.lock().unwrap().clone();
    assert!(
        calls.contains(&format!(
            "set_instance_bind {IP7E_INSTANCE} bind=localhost port=8601 dynamic=false revision"
        )),
        "BL5: {calls:?}"
    );
}

/// BL5: `--dynamic-port` in place of a port asks the manager for a dynamic port.
#[test]
fn bl5_2_instance_address_dynamic_port_sends_the_flag() {
    let c = ip7e_manager();
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance",
            "address",
            IP7E_INSTANCE,
            "--bind",
            "localhost",
            "--dynamic-port",
        ],
    )
    .expect("BL5: the address answers ok");
    let calls = calls.lock().unwrap().clone();
    assert!(
        calls.iter().any(|c| c.starts_with(&format!(
            "set_instance_bind {IP7E_INSTANCE} bind=localhost port= dynamic=true"
        ))),
        "BL5: {calls:?}"
    );
}

/// BL5: a refused bind choice of an instance fails the command with its text,
/// naming the value of the refusal, not the bare key.
#[test]
fn bl5_2_instance_address_bind_refusal_is_text_not_key() {
    let mut c = ip7e_manager();
    c.fail = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "bind-no-address",
            values: vec![],
        },
    ));
    let err = ip7d_run(
        c,
        &[
            "instance",
            "address",
            IP7E_INSTANCE,
            "--bind",
            "localhost",
            "--port",
            "8601",
        ],
    )
    .expect_err("BL5: a refused choice fails the command");
    let text = format!("{err:#}");
    assert!(!text.contains("bind-no-address"), "BL5: bare key: {text:?}");
}

// ── BL5b: `pai node interfaces` and the interface list's failure ──────────

/// A manager whose only answer is the interface list (`answer`); every other
/// call is refused, as an unreachable manager refuses it.
struct Bl5bIfaces {
    answer: Result<Vec<pai_core::bind::NodeInterface>, pai_core::client::ClientError>,
}

impl pai_core::client::ManagerClient for Bl5bIfaces {
    fn list_instances(&self) -> Result<Vec<String>, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn status(
        &self,
        _id: &str,
    ) -> Result<pai_core::client::InstanceState, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn start(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn read_file(
        &self,
        _name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn write_file(
        &self,
        _name: &str,
        _text: &str,
        _keep_api_key: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn set_boot_enabled(
        &self,
        _id: &str,
        _enabled: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn authenticate(
        &self,
        _user: &str,
        _password: &str,
    ) -> Result<(bool, bool), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn node_interfaces(
        &self,
    ) -> Result<Vec<pai_core::bind::NodeInterface>, pai_core::client::ClientError> {
        self.answer.clone()
    }
}

/// `args` run on a manager that answers the interface list `answer`, on this thread.
fn bl5b_run(
    answer: Result<Vec<pai_core::bind::NodeInterface>, pai_core::client::ClientError>,
    args: &[&str],
) -> anyhow::Result<()> {
    use crate::server_control::{Backend, Client, ManagerBackend};
    let client = std::sync::Mutex::new(Some(Bl5bIfaces { answer }));
    let b = Backend::Manager(ManagerBackend::new(Box::new(move || {
        let c = client.lock().unwrap().take().expect("connected twice");
        Ok(Box::new(c) as Client)
    })));
    crate::server_control::fake::scoped(b, || {
        let mut argv = vec!["pai"];
        argv.extend_from_slice(args);
        let cli = Cli::try_parse_from(argv).expect("BL5b: the command parses");
        crate::cli::run(cli)
    })
}

/// The stdout of `pai node interfaces` on a manager that lists `interfaces`,
/// captured by a child process (`--nocapture`), as the other output pins do.
fn bl5b_interfaces_out(test_path: &str, interfaces: Vec<pai_core::bind::NodeInterface>) -> String {
    const MARKER: &str = "PAI_BL5B_CHILD";
    if std::env::var(MARKER).is_ok_and(|m| m == test_path) {
        bl5b_run(Ok(interfaces), &["node", "interfaces"]).expect("BL5b: the list prints");
        return String::new();
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", test_path, "--nocapture"])
        .env(MARKER, test_path)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child for {test_path} did not run exactly one passing test (exit {:?}):\n{stdout}{stderr}",
        run.status.code()
    );
    stdout
}

/// `eno1` up with a private IPv4 and a global IPv6, `wlan0` down with none.
fn bl5b_machine() -> Vec<pai_core::bind::NodeInterface> {
    use pai_core::bind::{NodeAddress, NodeInterface, Scope};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    vec![
        NodeInterface {
            name: "eno1".into(),
            up: true,
            loopback: false,
            addresses: vec![
                NodeAddress {
                    ip: IpAddr::V4(Ipv4Addr::new(192, 168, 50, 210)),
                    scope: Scope::Private,
                },
                NodeAddress {
                    ip: IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 7)),
                    scope: Scope::Public,
                },
            ],
        },
        NodeInterface {
            name: "wlan0".into(),
            up: false,
            loopback: false,
            addresses: vec![],
        },
    ]
}

/// `pai node interfaces` prints one line per interface: its name, its state
/// and its addresses.
#[test]
fn bl5b_1_node_interfaces_prints_one_line_per_interface() {
    const PATH: &str = "cli::tests::bl5b_1_node_interfaces_prints_one_line_per_interface";
    let out = bl5b_interfaces_out(PATH, bl5b_machine());
    if out.is_empty() {
        return;
    }
    let up = strings::t("node-interfaces-up");
    let down = strings::t("node-interfaces-down");
    assert!(up != "node-interfaces-up" && down != "node-interfaces-down");
    let lines: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with("eno1") || l.starts_with("wlan0"))
        .collect();
    assert_eq!(lines.len(), 2, "one line per interface: {out}");
    let eno1 = lines.iter().find(|l| l.starts_with("eno1")).unwrap();
    assert!(eno1.contains(&up), "eno1 is up: {eno1:?}");
    assert!(eno1.contains("192.168.50.210"), "{eno1:?}");
    assert!(eno1.contains("2001:db8::7"), "{eno1:?}");
    let wlan0 = lines.iter().find(|l| l.starts_with("wlan0")).unwrap();
    assert!(wlan0.contains(&down), "wlan0 is down: {wlan0:?}");
}

/// An interface with no address prints no address (a `-` in the line, the
/// assumed mark: the design names the three fields, not the mark).
#[test]
fn bl5b_2_node_interfaces_prints_no_address_for_an_addressless_interface() {
    const PATH: &str =
        "cli::tests::bl5b_2_node_interfaces_prints_no_address_for_an_addressless_interface";
    let out = bl5b_interfaces_out(PATH, bl5b_machine());
    if out.is_empty() {
        return;
    }
    let wlan0 = out
        .lines()
        .find(|l| l.starts_with("wlan0"))
        .unwrap_or_else(|| panic!("no line for wlan0: {out}"));
    assert!(
        !wlan0.contains('.') && !wlan0.contains(':'),
        "wlan0 holds no address: {wlan0:?}"
    );
}

/// A manager that does not answer the list fails `pai node interfaces` with
/// its text, and prints no interface line.
#[test]
fn bl5b_3_node_interfaces_with_the_manager_down_fails_with_its_text() {
    let err = bl5b_run(
        Err(pai_core::client::ClientError::Unavailable),
        &["node", "interfaces"],
    )
    .expect_err("BL5b: a manager that does not answer fails the command");
    let text = format!("{err:#}");
    assert!(!text.is_empty(), "BL5b: the failure has a text");
}

// ── BL5s: `pai node set --bind` sends the row's revision and prints the restart
// notice only when the choice or the port moved (brief 66 section 0, P1; the
// rows of `NodeSettings` carry `bind`, `port` and `revision`).

/// The node's settings with the web UI on `localhost, 23611`, its revision `r1`.
fn bl5s_reply() -> pai_core::client::NodeSettingsReply {
    let mut reply = ns4b_reply();
    let web = &mut reply.settings[0];
    web.bind = Some("localhost".into());
    web.port = Some(23611);
    web.revision = Some("r1".into());
    reply
}

/// The restart notice's text as `cli.toml` writes it (`node-set-restart`).
const BL5S_NOTICE: &str = "The web UI restarts to listen there; open it at:";

/// bl5s 3: the bind form sends the row's `revision` as `expected`, not the
/// row's value, and the value as the JSON object of `bind` and `port`.
#[test]
fn bl5s_3_the_bind_form_sends_the_rows_revision_as_expected() {
    let fake = NodeSettingsFake::new(bl5s_reply());
    let calls = fake.calls.clone();
    ns4b_run(
        fake,
        &[
            "node",
            "set",
            "web-listen",
            "--bind",
            "localhost",
            "--port",
            "23611",
        ],
    )
    .expect("bl5s 3: the write answers ok");
    assert_eq!(
        *calls.lock().unwrap(),
        vec![
            "node_settings".to_string(),
            "set_node_setting|web.listen|{\"bind\":\"localhost\",\"port\":23611}|r1".to_string(),
        ]
    );
}

/// bl5s 4a: a choice the node already holds (same bind, same port) prints no
/// restart notice. Run in a child process, as the NS5c pins do, since the
/// notice goes to stdout.
#[test]
fn bl5s_4a_an_unchanged_bind_choice_prints_no_restart_notice() {
    const PATH: &str = "cli::tests::bl5s_4a_an_unchanged_bind_choice_prints_no_restart_notice";
    if ns5c_in_child(PATH) {
        let fake = NodeSettingsFake::new(bl5s_reply());
        ns4b_run(
            fake,
            &[
                "node",
                "set",
                "web-listen",
                "--bind",
                "localhost",
                "--port",
                "23611",
            ],
        )
        .expect("bl5s 4a: the write answers ok");
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    assert!(
        !stdout.contains(BL5S_NOTICE),
        "bl5s 4a: an unchanged choice prints no notice: {stdout}"
    );
}

/// bl5s 4b (guard, green on the code as it is): a moved port prints the restart
/// notice and the url of the choice's first address.
#[test]
fn bl5s_4b_a_moved_port_prints_the_restart_notice() {
    const PATH: &str = "cli::tests::bl5s_4b_a_moved_port_prints_the_restart_notice";
    if ns5c_in_child(PATH) {
        let fake = NodeSettingsFake::new(bl5s_reply());
        ns4b_run(
            fake,
            &[
                "node",
                "set",
                "web-listen",
                "--bind",
                "localhost",
                "--port",
                "23612",
            ],
        )
        .expect("bl5s 4b: the write answers ok");
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    assert!(
        stdout.contains(BL5S_NOTICE),
        "bl5s 4b: a moved port prints the notice: {stdout}"
    );
}

/// BL5s leftover: a legacy row (the file holds the earlier `Listen` line and no
/// `Bind`: the row carries `legacy` and no `bind`) prints the restart notice:
/// the choice the save writes is a new address for the node whatever the line
/// it replaces. Run in a child process, as the 4a and 4b pins do.
#[test]
fn bl5s_4c_a_legacy_row_prints_the_restart_notice() {
    const PATH: &str = "cli::tests::bl5s_4c_a_legacy_row_prints_the_restart_notice";
    if ns5c_in_child(PATH) {
        let mut reply = ns4b_reply();
        // The manager's legacy row (`listen_choice`): no `Bind`, the `Listen`
        // literal as `legacy` and as the value, its port, the section's
        // revision.
        let web = &mut reply.settings[0];
        web.value = Some("0.0.0.0:24601".into());
        web.effective = Some("0.0.0.0:24601".into());
        web.bind = None;
        web.port = Some(24601);
        web.legacy = Some("0.0.0.0:24601".into());
        web.revision = Some("r1".into());
        ns4b_run(
            NodeSettingsFake::new(reply),
            &[
                "node",
                "set",
                "web-listen",
                "--bind",
                "localhost",
                "--port",
                "23611",
            ],
        )
        .expect("BL5s leftover: the write answers ok");
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    assert!(
        stdout.contains(BL5S_NOTICE),
        "BL5s leftover: a legacy row prints the notice: {stdout}"
    );
}

/// BL5s leftover: a missing row (the `bff.ini` file absent, the manager
/// answering the row with no value, no bind, no port and no revision) prints
/// the restart notice: no choice is held, so whatever the save writes moves the
/// node. Run in a child process, as the 4a and 4b pins do.
#[test]
fn bl5s_4d_a_missing_row_prints_the_restart_notice() {
    const PATH: &str = "cli::tests::bl5s_4d_a_missing_row_prints_the_restart_notice";
    if ns5c_in_child(PATH) {
        let mut reply = ns4b_reply();
        // The manager's row for an absent file (`listen_row` with no text): no
        // value, the install's default as effective, no choice fields.
        let web = &mut reply.settings[0];
        web.value = None;
        web.effective = Some("127.0.0.1:23601".into());
        web.bind = None;
        web.port = None;
        web.legacy = None;
        web.revision = None;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &[
                "node",
                "set",
                "web-listen",
                "--bind",
                "localhost",
                "--port",
                "23611",
            ],
        )
        .expect("BL5s leftover: the write answers ok");
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    assert!(
        stdout.contains(BL5S_NOTICE),
        "BL5s leftover: a missing row prints the notice: {stdout}"
    );
}

/// BL5 review leftover: the notice follows the choice or the port, either one:
/// a moved choice (a different bind, the same port) prints the restart notice
/// too. Run in a child process, as the 4a and 4b pins do.
#[test]
fn bl5s_4e_a_moved_choice_prints_the_restart_notice() {
    const PATH: &str = "cli::tests::bl5s_4e_a_moved_choice_prints_the_restart_notice";
    if ns5c_in_child(PATH) {
        // The row holds `localhost, 23611`; the save writes `eno1` on the same
        // port: the choice moved, the port did not.
        ns4b_run(
            NodeSettingsFake::new(bl5s_reply()),
            &[
                "node",
                "set",
                "web-listen",
                "--bind",
                "eno1",
                "--port",
                "23611",
            ],
        )
        .expect("BL5s 4e: the write answers ok");
        return;
    }
    let stdout = ns5c_child_stdout(PATH);
    assert!(
        stdout.contains(BL5S_NOTICE),
        "BL5s 4e: a moved choice prints the notice: {stdout}"
    );
}

// ── BL5n: `pai node show` prints a listen row's choice. A row with a `bind`
// prints `<name>  <bind> :<port>  <url>, <url>`; a `legacy` row or a missing
// file prints its address as it did before (brief 66 section 0, BL5n).

/// The node's settings with the web UI's row as `bind`, `port` and `urls` give
/// it; the other rows are the NS4b reply's.
fn bl5n_reply(
    bind: Option<&str>,
    port: Option<u16>,
    legacy: Option<&str>,
    effective: Option<&str>,
    urls: &[&str],
) -> pai_core::client::NodeSettingsReply {
    let mut reply = ns4b_reply();
    let web = &mut reply.settings[0];
    web.value = Some("0.0.0.0:24601".into());
    web.effective = effective.map(str::to_string);
    web.bind = bind.map(str::to_string);
    web.port = port;
    web.legacy = legacy.map(str::to_string);
    web.revision = Some("r1".into());
    web.urls = urls.iter().map(|u| u.to_string()).collect();
    reply
}

/// Runs `node show` over `reply` in a child process (the test's own path, as
/// NS4b does) and returns the child's stdout. In the child it runs the command
/// and returns `None`, so the caller returns at once.
fn bl5n_show(path: &str, reply: pai_core::client::NodeSettingsReply) -> Option<String> {
    const MARKER: &str = "PAI_BL5N_CHILD";
    if std::env::var(MARKER).is_ok_and(|m| m == path) {
        ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("BL5n: show answers");
        return None;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", path, "--nocapture"])
        .env(MARKER, path)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child did not run exactly one passing test:\n{stdout}"
    );
    Some(stdout)
}

/// The printed line of the `web.listen` row, trailing blanks dropped.
fn bl5n_web_line(stdout: &str) -> String {
    stdout
        .lines()
        .find(|l| l.starts_with("web.listen"))
        .unwrap_or_else(|| panic!("BL5n: show prints a web.listen row: {stdout}"))
        .trim_end()
        .to_string()
}

/// BL5n 1: a `localhost` row prints the bind, the port and every url, joined by ", ".
#[test]
fn bl5n_1_localhost_row_prints_its_bind_port_and_urls() {
    const PATH: &str = "cli::tests::bl5n_1_localhost_row_prints_its_bind_port_and_urls";
    let reply = bl5n_reply(
        Some("localhost"),
        Some(23601),
        None,
        Some("0.0.0.0:24601"),
        &["http://localhost:23601", "http://[::1]:23601"],
    );
    let Some(stdout) = bl5n_show(PATH, reply) else {
        return;
    };
    assert_eq!(
        bl5n_web_line(&stdout),
        "web.listen  localhost :23601  http://localhost:23601, http://[::1]:23601",
        "BL5n: a localhost row prints its bind, port and urls"
    );
}

/// BL5n 2: a `localhost, eno1` row prints both members as the bind.
#[test]
fn bl5n_2_localhost_and_interface_row_prints_its_bind_port_and_urls() {
    const PATH: &str =
        "cli::tests::bl5n_2_localhost_and_interface_row_prints_its_bind_port_and_urls";
    let reply = bl5n_reply(
        Some("localhost, eno1"),
        Some(23601),
        None,
        Some("0.0.0.0:24601"),
        &["http://localhost:23601", "http://192.168.1.5:23601"],
    );
    let Some(stdout) = bl5n_show(PATH, reply) else {
        return;
    };
    assert_eq!(
        bl5n_web_line(&stdout),
        "web.listen  localhost, eno1 :23601  http://localhost:23601, http://192.168.1.5:23601",
        "BL5n: a localhost-and-interface row prints its bind, port and urls"
    );
}

/// BL5n 3: an `all` row prints `all` as its bind, not the effective wildcard address.
#[test]
fn bl5n_3_all_row_prints_its_bind_port_and_urls() {
    const PATH: &str = "cli::tests::bl5n_3_all_row_prints_its_bind_port_and_urls";
    let reply = bl5n_reply(
        Some("all"),
        Some(23601),
        None,
        Some("0.0.0.0:24601"),
        &["http://localhost:23601", "http://192.168.1.5:23601"],
    );
    let Some(stdout) = bl5n_show(PATH, reply) else {
        return;
    };
    assert_eq!(
        bl5n_web_line(&stdout),
        "web.listen  all :23601  http://localhost:23601, http://192.168.1.5:23601",
        "BL5n: an all row prints all, its port and its urls"
    );
}

/// BL5n guard 4: a `legacy` row (a `Listen` literal, no `bind`) prints its
/// address as it did before. Green today; it pins that the new form is not
/// applied to it.
#[test]
fn bl5n_4_legacy_row_prints_its_address_as_today() {
    const PATH: &str = "cli::tests::bl5n_4_legacy_row_prints_its_address_as_today";
    let reply = bl5n_reply(
        None,
        None,
        Some("0.0.0.0:24601"),
        Some("0.0.0.0:24601"),
        &[],
    );
    let Some(stdout) = bl5n_show(PATH, reply) else {
        return;
    };
    assert_eq!(
        bl5n_web_line(&stdout),
        "web.listen  0.0.0.0:24601",
        "BL5n: a legacy row prints its address as today"
    );
}

/// BL5n guard 5: a missing file (no value, no bind) prints the address the node
/// uses, as today. Green today; the assumption is that the missing row still
/// carries its effective default address.
#[test]
fn bl5n_5_missing_file_prints_its_address_as_today() {
    const PATH: &str = "cli::tests::bl5n_5_missing_file_prints_its_address_as_today";
    let mut reply = bl5n_reply(None, None, None, Some("0.0.0.0:24601"), &[]);
    reply.settings[0].value = None;
    reply.settings[0].revision = None;
    let Some(stdout) = bl5n_show(PATH, reply) else {
        return;
    };
    assert_eq!(
        bl5n_web_line(&stdout),
        "web.listen  0.0.0.0:24601",
        "BL5n: a missing file prints its address as today"
    );
}

/// BL5n 6: a bind whose interfaces hold no address (empty urls) prints `-` in
/// the urls place, as the other rows print `-` for no value.
#[test]
fn bl5n_6_bind_without_urls_prints_a_dash_in_the_urls_place() {
    const PATH: &str = "cli::tests::bl5n_6_bind_without_urls_prints_a_dash_in_the_urls_place";
    let reply = bl5n_reply(Some("eno1"), Some(23601), None, Some("0.0.0.0:24601"), &[]);
    let Some(stdout) = bl5n_show(PATH, reply) else {
        return;
    };
    assert_eq!(
        bl5n_web_line(&stdout),
        "web.listen  eno1 :23601  -",
        "BL5n: a bind with no url prints - in the urls place"
    );
}

/// AU5: `pai bench run --db <path>` parses and carries the path, so an
/// unattended run can name a database other than settings.ini's BenchDb.
#[test]
fn au5_bench_run_parses_the_db_flag() {
    let cli = Cli::try_parse_from([
        "pai",
        "bench",
        "run",
        "--model-profile",
        "P",
        "--db",
        "/nonexistent-au5/flag.db",
    ])
    .expect("--db must parse on bench run");
    let got = match cli.command {
        Command::Bench(BenchCmd::Run(a)) => a.db,
        _ => panic!("not a bench run"),
    };
    assert_eq!(
        got.as_deref(),
        Some(std::path::Path::new("/nonexistent-au5/flag.db"))
    );
}

/// AU5: the flag takes a value; a bare `--db` is refused by clap rather than
/// read as "the default database".
#[test]
fn au5_bench_run_db_flag_needs_a_path() {
    let bare = Cli::try_parse_from(["pai", "bench", "run", "--model-profile", "P", "--db"]);
    assert!(bare.is_err(), "a bare --db must be refused");
}

// ── BLs4: `pai instance list` prints the reason of a failed instance ──

/// The variable that makes the child test run its command (the parent sets it).
const BLS4_CHILD: &str = "PAI_BLS4_LIST_CHILD";
/// The reason the fake's instance failed with.
const BLS4_REASON: &str = "bind: address already in use";

/// One instance, failed, whose journal names [`BLS4_REASON`].
struct Bls4Failed;

impl pai_core::client::ManagerClient for Bls4Failed {
    fn list_instances(&self) -> Result<Vec<String>, pai_core::client::ClientError> {
        Ok(vec!["1a2b3c4d".into()])
    }
    fn status(
        &self,
        _id: &str,
    ) -> Result<pai_core::client::InstanceState, pai_core::client::ClientError> {
        Ok(pai_core::client::InstanceState::Failed)
    }
    fn instances(
        &self,
    ) -> Result<Vec<pai_core::client::InstanceInfo>, pai_core::client::ClientError> {
        Ok(vec![pai_core::client::InstanceInfo {
            id: "1a2b3c4d".into(),
            engine: "llama.cpp".into(),
            server_profile: Some("default".into()),
            port: 8600,
            profile_tags: vec![],
            instance_tags: vec![],
            label: None,
            converged: true,
            reason: None,
            pending_restart: false,
            instance_profile: None,
            hostname: None,
            display: "llama.cpp :8600".into(),
            bind: String::new(),
            dynamic_port: false,
            urls: vec![],
            ..Default::default()
        }])
    }
    fn instance_failure(
        &self,
        _id: &str,
    ) -> Result<Option<pai_core::unit_failure::FailureReason>, pai_core::client::ClientError> {
        Ok(Some(pai_core::unit_failure::FailureReason::Line(
            BLS4_REASON.into(),
        )))
    }
    fn profile_names(
        &self,
    ) -> Result<Vec<pai_core::client::ProfileName>, pai_core::client::ClientError> {
        Ok(Vec::new())
    }
    fn read_file(
        &self,
        _name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, pai_core::client::ClientError> {
        Ok(None)
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn start(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn set_boot_enabled(
        &self,
        _id: &str,
        _enabled: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn authenticate(
        &self,
        _user: &str,
        _password: &str,
    ) -> Result<(bool, bool), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
}

/// BLs4 (the child): runs `pai instance list` against the failed fake and prints to
/// its own stdout. It does nothing unless the parent sets [`BLS4_CHILD`].
#[test]
fn bls4_child_runs_instance_list_on_a_failed_instance() {
    if std::env::var_os(BLS4_CHILD).is_none() {
        return;
    }
    let b = crate::server_control::Backend::Manager(crate::server_control::ManagerBackend::new(
        Box::new(|| Ok(Box::new(Bls4Failed) as crate::server_control::Client)),
    ));
    gw2c_run_on(b, &["instance", "list"]).expect("BLs4: instance list answers");
}

/// BLs4: `pai instance list` prints the reason of a failed instance on an indented
/// line after its row. The output is read from a child test process (libtest
/// captures a test's own stdout), so this runs the child with [`BLS4_CHILD`] set.
#[test]
fn bls4_pai_instance_list_prints_the_failure_reason() {
    let module = module_path!().split_once("::").map_or("", |(_, rest)| rest);
    let child = format!("{module}::bls4_child_runs_instance_list_on_a_failed_instance");
    let out = std::process::Command::new(std::env::current_exe().expect("the test binary"))
        .args([child.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(BLS4_CHILD, "1")
        .output()
        .expect("spawn the test binary");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "BLs4: the child failed: {stdout} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with(char::is_whitespace) && line.contains(BLS4_REASON)),
        "BLs4: the reason is printed on an indented line after the row, got: {stdout}"
    );
}

// ── NK3: the warning of a gateway open to the network with no key. `pai gateway
// on`, `pai key delete <id>` and `pai node set gateway-listen` print it once,
// on stdout after their own line, when the read-back (`node_settings`) says
// `open == "network"` with the unit enabled, and never otherwise. Assumed:
// stdout (the commands' own lines are there, so "after" is observable).

/// A distinctive piece of the warning's text (literal, so the pin has teeth).
const NK3_WARNING: &str = "the gateway listens on the network";

fn nk3_unit(open: &str, enabled: bool) -> pai_core::client::GatewayUnit {
    pai_core::client::GatewayUnit {
        installed: true,
        enabled,
        state: if enabled { "active" } else { "inactive" }.into(),
        open: open.into(),
    }
}

/// The stdout of `body` run in a child of this test binary for the case
/// `open`/`enabled`; the body runs in the child with the case's unit.
fn nk3_stdout(
    test_path: &str,
    open: &str,
    enabled: bool,
    body: impl FnOnce(pai_core::client::GatewayUnit),
) -> Option<String> {
    const MARKER: &str = "PAI_NK3_CHILD";
    const CASE: &str = "PAI_NK3_CASE";
    if std::env::var(MARKER).is_ok_and(|m| m == test_path) {
        let case = std::env::var(CASE).expect("the case");
        let (o, e) = case.split_once('|').expect("open|enabled");
        // Only the body of this case: a test with several cases (and bodies)
        // runs its whole function in the child, and a body that is not the
        // child's case would add its own output to the child's stdout.
        if o == open && e == enabled.to_string() {
            body(nk3_unit(o, e == "true"));
        }
        return None;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", test_path, "--nocapture"])
        .env(MARKER, test_path)
        .env(CASE, format!("{open}|{enabled}"))
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "the child for {test_path} ({open}, {enabled}) did not run one passing test:\n{stdout}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    Some(stdout)
}

/// The cases in which no warning may print.
const NK3_QUIET: [(&str, bool); 6] = [
    ("no", true),
    ("loopback", true),
    ("network", false),
    ("no", false),
    ("loopback", false),
    ("", true),
];

/// Asserts `stdout` holds the warning once, after the line `own`.
fn nk3_assert_once_after(stdout: &str, own: &str) {
    assert_eq!(
        stdout.matches(NK3_WARNING).count(),
        1,
        "NK3: the warning prints exactly once: {stdout}"
    );
    let own_at = stdout
        .find(own)
        .unwrap_or_else(|| panic!("NK3: {own:?} in {stdout}"));
    let warn_at = stdout.find(NK3_WARNING).unwrap();
    assert!(
        own_at < warn_at,
        "NK3: after the command's own line: {stdout}"
    );
}

/// NK3: `pai gateway on` with the read-back network and enabled prints the
/// warning once, after the state line.
#[test]
fn nk3_gateway_on_warns_once_after_its_line_when_open_to_the_network() {
    const PATH: &str =
        "cli::tests::nk3_gateway_on_warns_once_after_its_line_when_open_to_the_network";
    let run = |g| {
        let mut reply = ns4b_reply();
        reply.gateway = g;
        ns4b_run(NodeSettingsFake::new(reply), &["gateway", "on"]).expect("gateway on");
    };
    if let Some(out) = nk3_stdout(PATH, "network", true, run) {
        nk3_assert_once_after(&out, "gateway: active");
    }
}

/// NK3: `pai gateway on` prints no warning when the read-back is not network
/// with the unit enabled (the loopback, no, disabled and unknown cases).
#[test]
fn nk3_gateway_on_prints_no_warning_otherwise() {
    const PATH: &str = "cli::tests::nk3_gateway_on_prints_no_warning_otherwise";
    for (open, enabled) in NK3_QUIET {
        let run = |g| {
            let mut reply = ns4b_reply();
            reply.gateway = g;
            ns4b_run(NodeSettingsFake::new(reply), &["gateway", "on"]).expect("gateway on");
        };
        if let Some(out) = nk3_stdout(PATH, open, enabled, run) {
            assert!(
                !out.contains(NK3_WARNING),
                "NK3: no warning for ({open:?}, {enabled}): {out}"
            );
        }
    }
}

/// NK3: `pai key delete` with network and enabled prints the warning once,
/// after the deleted line.
#[test]
fn nk3_key_delete_warns_once_after_its_line_when_open_to_the_network() {
    const PATH: &str =
        "cli::tests::nk3_key_delete_warns_once_after_its_line_when_open_to_the_network";
    let run = |g| {
        let mut keys = GatewayKeys::new(vec![gw2c_row()]);
        keys.gateway = Some(g);
        gw2c_run(keys, &["key", "delete", "0a1b2c3d"]).expect("key delete");
    };
    if let Some(out) = nk3_stdout(PATH, "network", true, run) {
        nk3_assert_once_after(&out, &strings::fill("key-deleted", &[&"0a1b2c3d"]));
    }
}

/// NK3: `pai key delete` prints no warning in the quiet cases.
#[test]
fn nk3_key_delete_prints_no_warning_otherwise() {
    const PATH: &str = "cli::tests::nk3_key_delete_prints_no_warning_otherwise";
    for (open, enabled) in NK3_QUIET {
        let run = |g| {
            let mut keys = GatewayKeys::new(vec![gw2c_row()]);
            keys.gateway = Some(g);
            gw2c_run(keys, &["key", "delete", "0a1b2c3d"]).expect("key delete");
        };
        if let Some(out) = nk3_stdout(PATH, open, enabled, run) {
            assert!(
                !out.contains(NK3_WARNING),
                "NK3: no warning for ({open:?}, {enabled}): {out}"
            );
        }
    }
}

/// NK3: a read-back that fails does not fail the delete, and prints no warning
/// (the delete is done; the warning is a courtesy).
#[test]
fn nk3_key_delete_with_an_unreadable_gateway_still_succeeds_without_a_warning() {
    const PATH: &str =
        "cli::tests::nk3_key_delete_with_an_unreadable_gateway_still_succeeds_without_a_warning";
    let run = |_g| {
        let keys = GatewayKeys::new(vec![gw2c_row()]);
        gw2c_run(keys, &["key", "delete", "0a1b2c3d"]).expect("the delete succeeds");
    };
    if let Some(out) = nk3_stdout(PATH, "network", true, run) {
        assert!(
            out.contains(&strings::fill("key-deleted", &[&"0a1b2c3d"])),
            "{out}"
        );
        assert!(!out.contains(NK3_WARNING), "NK3: no warning: {out}");
    }
}

/// NK3: `pai node set gateway-listen <addr>` with network and enabled after
/// the write prints the warning once (the command's own answer is silent, so
/// the warning is the only line).
#[test]
fn nk3_node_set_gateway_listen_warns_once_when_open_to_the_network() {
    const PATH: &str =
        "cli::tests::nk3_node_set_gateway_listen_warns_once_when_open_to_the_network";
    let run = |g| {
        let mut reply = ns4b_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway-listen", "0.0.0.0:23600"],
        )
        .expect("node set");
    };
    if let Some(out) = nk3_stdout(PATH, "network", true, run) {
        assert_eq!(out.matches(NK3_WARNING).count(), 1, "NK3: once: {out}");
    }
}

/// NK3: the warning follows the state the command leaves, not what it changed:
/// writing the address the node already holds (`ns4b_reply`'s) with the
/// gateway open to the network and enabled warns once. The command prints no
/// line of its own, so there is no "after" to pin.
#[test]
fn nk3_node_set_gateway_listen_with_the_held_value_still_warns_once() {
    const PATH: &str =
        "cli::tests::nk3_node_set_gateway_listen_with_the_held_value_still_warns_once";
    let run = |g| {
        let mut reply = ns4b_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway-listen", "127.0.0.1:23600"],
        )
        .expect("node set");
    };
    if let Some(out) = nk3_stdout(PATH, "network", true, run) {
        assert_eq!(out.matches(NK3_WARNING).count(), 1, "NK3: once: {out}");
    }
}

/// NK3: a read-back that fails does not fail `node set gateway-listen`, and
/// prints no warning.
#[test]
fn nk3_node_set_gateway_listen_with_an_unreadable_gateway_still_succeeds_without_a_warning() {
    const PATH: &str = "cli::tests::nk3_node_set_gateway_listen_with_an_unreadable_gateway_still_succeeds_without_a_warning";
    let run = |g| {
        let mut reply = ns4b_reply();
        reply.gateway = g;
        let mut fake = NodeSettingsFake::new(reply);
        fake.later_reads_fail = true;
        ns4b_run(fake, &["node", "set", "gateway-listen", "0.0.0.0:23600"])
            .expect("the write succeeds");
    };
    if let Some(out) = nk3_stdout(PATH, "network", true, run) {
        assert!(!out.contains(NK3_WARNING), "NK3: no warning: {out}");
    }
}

/// NK3: `pai node set gateway-listen` prints no warning in the quiet cases,
/// and `pai node set engine-ports` never prints it (it leaves the address alone).
#[test]
fn nk3_node_set_prints_no_warning_otherwise() {
    const PATH: &str = "cli::tests::nk3_node_set_prints_no_warning_otherwise";
    for (open, enabled) in NK3_QUIET {
        let run = |g| {
            let mut reply = ns4b_reply();
            reply.gateway = g;
            ns4b_run(
                NodeSettingsFake::new(reply),
                &["node", "set", "gateway-listen", "127.0.0.1:23601"],
            )
            .expect("node set");
        };
        if let Some(out) = nk3_stdout(PATH, open, enabled, run) {
            assert!(
                !out.contains(NK3_WARNING),
                "NK3: no warning for ({open:?}, {enabled}): {out}"
            );
        }
    }
    let run = |g| {
        let mut reply = ns4b_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "engine-ports", "23620-23699"],
        )
        .expect("node set");
    };
    if let Some(out) = nk3_stdout(PATH, "network", true, run) {
        assert!(!out.contains(NK3_WARNING), "NK3: engine-ports: {out}");
    }
}

/// NK3: `pai node show` prints `open` on the gateway's line.
#[test]
fn nk3_node_show_prints_open_on_the_gateway_line() {
    const PATH: &str = "cli::tests::nk3_node_show_prints_open_on_the_gateway_line";
    for open in ["network", "loopback"] {
        let run = |g| {
            let mut reply = ns4b_reply();
            reply.gateway = g;
            ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("node show");
        };
        if let Some(out) = nk3_stdout(PATH, open, true, run) {
            let line = out
                .lines()
                .find(|l| l.starts_with("gateway:"))
                .unwrap_or_else(|| panic!("NK3: a gateway line: {out}"));
            assert!(line.contains(open), "NK3: {open:?} on the line: {line}");
        }
    }
}

// ── GQ4: `pai node set gateway` and the four figures (ARCHITECTURE.md "Today's
// `gateway.listen` writers"). The value is one JSON text, the members in the
// order bind, port, inFlight, queueLength, queueWait, bodySize (assumed: the
// crate has no serde_json, so the text is pinned whole), only the flags given;
// `default` is `null`; `expected` is the `gateway` row's section revision.
// A "usage error" is a parse refusal or a failed run with no write sent.

/// The reply with a `gateway` row whose revision is `gq4-rev`; the figures
/// are numbers no default produces (17, 257, 31, 65), the queue length with no
/// line in the file.
fn gq4_reply() -> pai_core::client::NodeSettingsReply {
    use pai_core::node_settings::{Figure, GatewayFigures};
    let mut reply = ns4b_reply();
    reply.gateway_row = Some(GatewayFigures {
        in_flight: Figure {
            value: Some("17".into()),
            effective: 17,
        },
        queue_length: Figure {
            value: None,
            effective: 257,
        },
        queue_wait: Figure {
            value: Some("31".into()),
            effective: 31,
        },
        body_size: Figure {
            value: Some("65".into()),
            effective: 65,
        },
        affinity_ttl: Figure {
            value: None,
            effective: 3600,
        },
        // GQ7b: the four keepalive members with lines no default produces;
        // the switch off, so `--keepalive on` is a change and `--keepalive
        // off` is not. Its `value` the line's boolean (its row member is
        // {value: bool | null, effective: bool}).
        keepalive: pai_core::node_settings::FlagFigure {
            value: Some(false),
            effective: false,
        },
        keepalive_idle: Figure {
            value: Some("37".into()),
            effective: 37,
        },
        keepalive_interval: Figure {
            value: Some("7".into()),
            effective: 7,
        },
        keepalive_count: Figure {
            value: Some("5".into()),
            effective: 5,
        },
        switch: pai_core::gateway_cfg::SWITCH_KEYS.map(|key| pai_core::node_settings::Figure {
            value: None,
            effective: key.default,
        }),
        revision: "gq4-rev".into(),
        reason: None,
    });
    reply
}

/// The calls the fake took for `args` run on `gq4_reply()`, with the run's
/// result.
fn gq4_calls(args: &[&str]) -> (Vec<String>, anyhow::Result<()>) {
    let fake = NodeSettingsFake::new(gq4_reply());
    let calls = fake.calls.clone();
    let result = ns4b_run(fake, args);
    let taken = calls.lock().unwrap().clone();
    (taken, result)
}

/// The one write `args` sends, `key|value|expected`, after the read.
fn gq4_write(args: &[&str]) -> String {
    let (calls, result) = gq4_calls(args);
    result.unwrap_or_else(|e| panic!("GQ4: {args:?} answers ok: {e:#}"));
    assert_eq!(calls.len(), 2, "GQ4: one read and one write: {calls:?}");
    assert_eq!(calls[0], "node_settings");
    calls[1]
        .strip_prefix("set_node_setting|")
        .unwrap_or_else(|| panic!("GQ4: the second call is the write: {calls:?}"))
        .to_string()
}

/// GQ4 1: one flag sends a value with that one field and the row's revision
/// as `expected`, under the manager's name `gateway`.
#[test]
fn gq4_one_flag_sends_that_one_field_and_the_rows_revision() {
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--in-flight", "8"]),
        "gateway|{\"inFlight\":8}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--body-size", "100"]),
        "gateway|{\"bodySize\":100}|gq4-rev"
    );
}

/// GQ4 2: several flags are one write, one value.
#[test]
fn gq4_several_flags_are_one_value() {
    assert_eq!(
        gq4_write(&[
            "node", "set", "gateway", "--bind", "localhost", "--port", "23605", "--in-flight",
            "8", "--queue-length", "0", "--queue-wait", "5", "--body-size", "100",
        ]),
        "gateway|{\"bind\":\"localhost\",\"port\":23605,\"inFlight\":8,\"queueLength\":0,\"queueWait\":5,\"bodySize\":100}|gq4-rev"
    );
}

/// GQ4 3: `--bind` and `--port` go together, in a value of the address alone.
#[test]
fn gq4_the_address_flags_alone_are_one_value() {
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--bind", "all", "--port", "23605"]),
        "gateway|{\"bind\":\"all\",\"port\":23605}|gq4-rev"
    );
}

/// GQ4 4: `default` sends `null` for that figure, the others as given.
#[test]
fn gq4_default_sends_null() {
    assert_eq!(
        gq4_write(&[
            "node", "set", "gateway", "--in-flight", "default", "--queue-wait", "9",
            "--queue-length", "default", "--body-size", "default",
        ]),
        "gateway|{\"inFlight\":null,\"queueLength\":null,\"queueWait\":9,\"bodySize\":null}|gq4-rev"
    );
}

/// GQ4 5: usage errors send nothing: no flag at all, `--bind` without
/// `--port`, `--port` without `--bind`, a figure that is neither a number nor
/// `default`, a literal value after `gateway`.
#[test]
fn gq4_usage_errors_write_nothing() {
    for args in [
        vec!["node", "set", "gateway"],
        vec!["node", "set", "gateway", "--bind", "all"],
        vec!["node", "set", "gateway", "--port", "23605"],
        vec!["node", "set", "gateway", "--in-flight", "many"],
        vec!["node", "set", "gateway", "--queue-wait", ""],
        vec!["node", "set", "gateway", "127.0.0.1:23605"],
    ] {
        let wrote = match Cli::try_parse_from(std::iter::once("pai").chain(args.iter().copied())) {
            Err(_) => false,
            Ok(_) => {
                let (calls, result) = gq4_calls(&args);
                assert!(result.is_err(), "GQ4: {args:?} is refused");
                calls.iter().any(|c| c.starts_with("set_node_setting"))
            }
        };
        assert!(!wrote, "GQ4: {args:?} writes nothing");
    }
    // The flags are the gateway's: a setting that takes none refuses them.
    assert!(
        Cli::try_parse_from(["pai", "node", "set", "engine-ports", "--in-flight", "8"]).is_err(),
        "GQ4: --in-flight belongs to `gateway`"
    );
}

/// GQ4 6: `gateway-listen --bind --port` is the same `gateway` write with the
/// two fields; its literal form keeps writing `gateway.listen`.
#[test]
fn gq4_gateway_listen_bind_is_the_gateway_write() {
    assert_eq!(
        gq4_write(&[
            "node",
            "set",
            "gateway-listen",
            "--bind",
            "localhost",
            "--port",
            "23605"
        ]),
        "gateway|{\"bind\":\"localhost\",\"port\":23605}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway-listen", "127.0.0.1:23605"]),
        "gateway.listen|127.0.0.1:23605|rev-gateway.listen"
    );
}

/// GQ4 7: a refusal of a figure prints its `cli.toml` text, naming the value.
#[test]
fn gq4_a_refused_figure_prints_its_text() {
    let mut fake = NodeSettingsFake::new(gq4_reply());
    fake.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "gateway-in-flight-invalid",
            values: vec!["5000".into()],
        },
    ));
    let err = ns4b_run(fake, &["node", "set", "gateway", "--in-flight", "5000"])
        .expect_err("GQ4: a refused figure fails the command");
    let text = format!("{err:#}");
    assert!(text.contains("5000"), "GQ4: names the value: {text:?}");
    assert!(
        !text.contains("gateway-in-flight-invalid"),
        "GQ4: not the bare key: {text:?}"
    );
}

/// The words the restart line carries (proposed key `node-set-gateway-restarted`).
const GQ4_RESTARTED: &str = "gateway was restarted";

/// GQ4 8: the restart line prints once for an active gateway, after the write,
/// for both spellings of the write, and never for an inactive one.
#[test]
fn gq4_the_restart_line_prints_only_when_the_gateway_was_active() {
    const PATH: &str = "cli::tests::gq4_the_restart_line_prints_only_when_the_gateway_was_active";
    let spellings: [&[&str]; 2] = [
        &["node", "set", "gateway", "--in-flight", "8"],
        &[
            "node",
            "set",
            "gateway-listen",
            "--bind",
            "localhost",
            "--port",
            "23605",
        ],
    ];
    for args in spellings {
        let run = |g| {
            let mut reply = gq4_reply();
            reply.gateway = g;
            ns4b_run(NodeSettingsFake::new(reply), args).expect("GQ4: the write answers ok");
        };
        if let Some(out) = nk3_stdout(PATH, "loopback", true, run) {
            // The child runs both spellings of the case: either printing it is enough.
            assert!(out.contains(GQ4_RESTARTED), "GQ4: active restarts: {out}");
        }
        let run = |g| {
            let mut reply = gq4_reply();
            reply.gateway = g;
            ns4b_run(NodeSettingsFake::new(reply), args).expect("GQ4: the write answers ok");
        };
        if let Some(out) = nk3_stdout(PATH, "loopback", false, run) {
            assert!(
                !out.contains(GQ4_RESTARTED),
                "GQ4: an inactive gateway prints no restart line: {out}"
            );
        }
    }
}

/// GQ4 9: NK3's warning follows `node set gateway` and the bind form of
/// `gateway-listen` when the gateway is enabled and open to the network, once.
#[test]
fn gq4_the_network_warning_follows_the_gateway_write() {
    const PATH: &str = "cli::tests::gq4_the_network_warning_follows_the_gateway_write";
    let run = |g| {
        let mut reply = gq4_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway", "--in-flight", "8"],
        )
        .expect("GQ4: the write answers ok");
    };
    if let Some(out) = nk3_stdout(PATH, "network", true, run) {
        assert_eq!(out.matches(NK3_WARNING).count(), 1, "GQ4: once: {out}");
    }
    let run = |g| {
        let mut reply = gq4_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway", "--in-flight", "8"],
        )
        .expect("GQ4: the write answers ok");
    };
    if let Some(out) = nk3_stdout(PATH, "loopback", true, run) {
        assert!(!out.contains(NK3_WARNING), "GQ4: loopback is quiet: {out}");
    }
}

/// GQ4 10: `node show` prints the four figures in use, each under the web
/// UI's label (brief 68 section 6); a node with no `gateway` row prints none.
#[test]
fn gq4_node_show_prints_the_four_figures() {
    const PATH: &str = "cli::tests::gq4_node_show_prints_the_four_figures";
    let with_row = |g| {
        let mut reply = gq4_reply();
        reply.gateway = g;
        ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("GQ4: show answers");
    };
    if let Some(out) = nk3_stdout(PATH, "no", false, with_row) {
        for (label, figure) in [
            ("Requests in flight", "17"),
            ("Queue length", "257"),
            ("Queue wait", "31"),
            ("Body size limit", "65"),
        ] {
            let line = out
                .lines()
                .find(|l| l.contains(label))
                .unwrap_or_else(|| panic!("GQ4: a line labelled {label:?}: {out}"));
            assert!(
                line.contains(figure),
                "GQ4: {label:?} shows {figure}: {line:?}"
            );
        }
    }
}

/// GQ4 11: no `gateway` row (not installed), no figure lines; the show still
/// answers. A day-one guard.
#[test]
fn gq4_node_show_without_a_gateway_row_prints_no_figures() {
    const PATH: &str = "cli::tests::gq4_node_show_without_a_gateway_row_prints_no_figures";
    let run = |g| {
        let mut reply = ns4b_reply();
        reply.gateway = g;
        ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("GQ4: show answers");
    };
    if let Some(out) = nk3_stdout(PATH, "no", false, run) {
        for label in [
            "Requests in flight",
            "Queue length",
            "Queue wait",
            "Body size limit",
        ] {
            assert!(!out.contains(label), "GQ4: no {label:?} line: {out}");
        }
    }
}

/// GW5c (written after the code, green on day one): `--affinity-ttl` sends the
/// member `affinityTtl` alone, and `default` sends `null`.
#[test]
fn gw5c_affinity_ttl_flag_sends_the_member() {
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--affinity-ttl", "7200"]),
        "gateway|{\"affinityTtl\":7200}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--affinity-ttl", "default"]),
        "gateway|{\"affinityTtl\":null}|gq4-rev"
    );
}

/// GW5c (written after the code, green on day one): `node show` prints the
/// stickiness line with the effective seconds; 7201 is no default.
#[test]
fn gw5c_node_show_prints_the_stickiness_line() {
    const PATH: &str = "cli::tests::gw5c_node_show_prints_the_stickiness_line";
    let run = |g| {
        let mut reply = gq4_reply();
        reply.gateway = g;
        reply.gateway_row.as_mut().unwrap().affinity_ttl.effective = 7201;
        ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("GW5c: show answers");
    };
    if let Some(out) = nk3_stdout(PATH, "no", false, run) {
        assert!(
            out.lines().any(|l| l.trim() == "Stickiness: 7201 s"),
            "GW5c: the stickiness line: {out}"
        );
    }
}

/// GW5c (written after the code, green on day one): the flag alone is a change
/// that needs the gateway's restart line.
#[test]
fn gw5c_the_affinity_ttl_flag_alone_prints_the_restart_line() {
    const PATH: &str = "cli::tests::gw5c_the_affinity_ttl_flag_alone_prints_the_restart_line";
    let run = |g| {
        let mut reply = gq4b_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway", "--affinity-ttl", "7200"],
        )
        .expect("GW5c: the write answers ok");
    };
    if let Some(out) = nk3_stdout(PATH, "loopback", true, run) {
        assert!(out.contains(GQ4_RESTARTED), "GW5c: restart line: {out}");
    }
}

// ── GQ7b: the keepalive flags, the show's four lines and the setting's text

/// GQ7b: `--keepalive on|off|default` sends the member `keepalive` as
/// `true`, `false` or `null`; `--keepalive-idle`, `--keepalive-interval` and
/// `--keepalive-count` send their number or `null`, each flag alone under the
/// row's revision.
#[test]
fn gq7b_the_keepalive_flags_send_the_members() {
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive", "on"]),
        "gateway|{\"keepalive\":true}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive", "off"]),
        "gateway|{\"keepalive\":false}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive", "default"]),
        "gateway|{\"keepalive\":null}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive-idle", "37"]),
        "gateway|{\"keepaliveIdle\":37}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive-idle", "default"]),
        "gateway|{\"keepaliveIdle\":null}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive-interval", "7"]),
        "gateway|{\"keepaliveInterval\":7}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive-interval", "default"]),
        "gateway|{\"keepaliveInterval\":null}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive-count", "5"]),
        "gateway|{\"keepaliveCount\":5}|gq4-rev"
    );
    assert_eq!(
        gq4_write(&["node", "set", "gateway", "--keepalive-count", "default"]),
        "gateway|{\"keepaliveCount\":null}|gq4-rev"
    );
}

/// GQ7b: a keepalive flag alone (no address flag) is a change that needs the
/// gateway's restart line; the row holds `Keepalive = false` (gq4_reply), so
/// `--keepalive on` changes it.
#[test]
fn gq7b_a_keepalive_flag_alone_prints_the_restart_line() {
    const PATH: &str = "cli::tests::gq7b_a_keepalive_flag_alone_prints_the_restart_line";
    let run = |g| {
        let mut reply = gq4b_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway", "--keepalive", "on"],
        )
        .expect("GQ7b: the write answers ok");
    };
    if let Some(out) = nk3_stdout(PATH, "loopback", true, run) {
        assert!(out.contains(GQ4_RESTARTED), "GQ7b: restart line: {out}");
    }
}

/// GQ7b: the flag the row already holds is no change, and prints no restart
/// line: `--keepalive off` against the row's `Keepalive = false`.
#[test]
fn gq7b_a_keepalive_flag_matching_the_row_prints_no_restart_line() {
    const PATH: &str = "cli::tests::gq7b_a_keepalive_flag_matching_the_row_prints_no_restart_line";
    let run = |g| {
        let mut reply = gq4b_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway", "--keepalive", "off"],
        )
        .expect("GQ7b: the write answers ok");
    };
    if let Some(out) = nk3_stdout(PATH, "loopback", true, run) {
        assert!(
            !out.contains(GQ4_RESTARTED),
            "GQ7b: no restart line for no change: {out}"
        );
    }
}

/// GQ7b: `node show` prints the four keepalive lines, each from its own key
/// of `cli.toml` (the names pinned here, after `node-show-gateway-affinity-
/// ttl`): the switch's line the word on or off, the figures their seconds and
/// count in use. The row holds off, 37 s, 7 s and 5 (gq4_reply).
#[test]
fn gq7b_node_show_prints_the_four_keepalive_lines() {
    const PATH: &str = "cli::tests::gq7b_node_show_prints_the_four_keepalive_lines";
    let run = |g| {
        let mut reply = gq4_reply();
        reply.gateway = g;
        ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("GQ7b: show answers");
    };
    if let Some(out) = nk3_stdout(PATH, "no", false, run) {
        let lines: [(&str, String); 4] = [
            ("node-show-gateway-keepalive", "off".to_string()),
            ("node-show-gateway-keepalive-idle", "37".to_string()),
            ("node-show-gateway-keepalive-interval", "7".to_string()),
            ("node-show-gateway-keepalive-count", "5".to_string()),
        ];
        for (key, arg) in lines {
            let line = strings::fill(key, &[&arg]);
            assert!(!line.starts_with(key), "cli.toml has no {key}: {line:?}");
            assert!(
                out.contains(line.as_str()),
                "GQ7b: the {key} line in: {out}"
            );
        }
    }
}

/// GQ7b: the `gateway-setting-invalid` text names the four keepalive members
/// beside the seven it already names (the switch's name stands on its own,
/// not only inside the three figures').
#[test]
fn gq7b_the_gateway_setting_text_names_the_four_keepalive_members() {
    let text = strings::t("gateway-setting-invalid");
    assert!(
        !text.starts_with("gateway-setting-invalid"),
        "cli.toml has the key"
    );
    for member in ["keepaliveIdle", "keepaliveInterval", "keepaliveCount"] {
        assert!(
            text.contains(member),
            "GQ7b: gateway-setting-invalid names {member}: {text}"
        );
    }
    let alone = text.match_indices("keepalive").any(|(at, _)| {
        text[at + "keepalive".len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphabetic())
    });
    assert!(alone, "GQ7b: the switch itself is named: {text}");
}

// ── GQ4b: the review's follow-up. The restart line follows a change the CLI
// can see (the figures against the `gateway` row's saved `value`s, the address
// against the `gateway.listen` row's saved `bind` and `port`, the fields the
// reply carries for the address), the help names no slice, and the gaps.

/// The reply with the gateway saved at `localhost` :23605 (the `gateway.listen`
/// row's `bind` and `port`) and the figures of `gq4_reply()`: the in-flight
/// line 17, no queue length line, the wait line 31, the body size line 65.
fn gq4b_reply() -> pai_core::client::NodeSettingsReply {
    let mut reply = gq4_reply();
    let listen = &mut reply.settings[1];
    listen.bind = Some("localhost".into());
    listen.port = Some(23605);
    reply.gateway.state = "active".into();
    reply.gateway.enabled = true;
    reply
}

/// The cases: the args after `node set gateway`, and whether the restart line
/// prints. The fixture's active gateway means only a seen change restarts.
const GQ4B_CASES: [(&[&str], bool); 11] = [
    (&["--in-flight", "17"], false),
    (&["--queue-length", "default"], false),
    (&["--in-flight", "17", "--queue-wait", "31"], false),
    (
        &[
            "--bind",
            "localhost",
            "--port",
            "23605",
            "--in-flight",
            "17",
        ],
        false,
    ),
    (&["--in-flight", "18"], true),
    (&["--in-flight", "default"], true),
    (&["--queue-length", "257"], true),
    (&["--in-flight", "17", "--body-size", "66"], true),
    (&["--bind", "localhost", "--port", "23606"], true),
    (&["--bind", "all", "--port", "23605"], true),
    (
        &[
            "--bind",
            "localhost",
            "--port",
            "23605",
            "--queue-wait",
            "default",
        ],
        true,
    ),
];

/// GQ4b D1: the restart line prints exactly when something the CLI can see
/// changes. One child per case; the child runs only its case.
#[test]
fn gq4b_the_restart_line_follows_a_visible_change() {
    const PATH: &str = "cli::tests::gq4b_the_restart_line_follows_a_visible_change";
    const MARKER: &str = "PAI_GQ4B_CHILD";
    const CASE: &str = "PAI_GQ4B_CASE";
    if std::env::var(MARKER).is_ok_and(|m| m == PATH) {
        let n: usize = std::env::var(CASE).unwrap().parse().unwrap();
        let mut args = vec!["node", "set", "gateway"];
        args.extend_from_slice(GQ4B_CASES[n].0);
        ns4b_run(NodeSettingsFake::new(gq4b_reply()), &args).expect("GQ4b: the write answers ok");
        return;
    }
    for (n, (flags, restarts)) in GQ4B_CASES.iter().enumerate() {
        let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
            .args(["--exact", PATH, "--nocapture"])
            .env(MARKER, PATH)
            .env(CASE, n.to_string())
            .output()
            .expect("spawn the child");
        let out = String::from_utf8_lossy(&run.stdout).to_string();
        assert!(
            run.status.success() && out.contains("1 passed"),
            "GQ4b: the child for {flags:?} did not pass:\n{out}{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            out.contains(GQ4_RESTARTED),
            *restarts,
            "GQ4b: {flags:?} restart line expected {restarts}: {out}"
        );
    }
}

/// GQ4b D1 (the value is still sent): a write equal to the file is sent as
/// before, the manager being the one that judges it unchanged.
#[test]
fn gq4b_an_unchanged_value_is_still_sent() {
    let fake = NodeSettingsFake::new(gq4b_reply());
    let calls = fake.calls.clone();
    ns4b_run(fake, &["node", "set", "gateway", "--in-flight", "17"]).expect("GQ4b: ok");
    let taken = calls.lock().unwrap().clone();
    let writes: Vec<_> = taken
        .iter()
        .filter(|c| c.starts_with("set_node_setting"))
        .collect();
    assert_eq!(
        writes,
        vec!["set_node_setting|gateway|{\"inFlight\":17}|gq4-rev"]
    );
}

/// GQ4b 2: `pai node set --help` carries no slice id and no file name.
#[test]
fn gq4b_the_help_names_no_slice_or_design_file() {
    for args in [
        vec!["pai", "node", "set", "--help"],
        vec!["pai", "node", "set", "gateway", "--help"],
    ] {
        let text = Cli::try_parse_from(&args)
            .expect_err("GQ4b: --help stops the parse")
            .to_string();
        assert!(
            text.contains("gateway"),
            "GQ4b: the help is the node set's: {text}"
        );
        for banned in ["GQ4", "ARCHITECTURE.md"] {
            assert!(
                !text.contains(banned),
                "GQ4b: {args:?} help carries {banned}: {text}"
            );
        }
    }
}

/// GQ4b 3a: with no `gateway` row (not installed) the write is sent with an
/// empty `expected` and the manager's refusal text is the command's error.
#[test]
fn gq4b_no_gateway_row_sends_an_empty_expected_and_passes_the_refusal() {
    let mut fake = NodeSettingsFake::new(ns4b_reply());
    fake.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "gateway-not-installed",
            values: Vec::new(),
        },
    ));
    let calls = fake.calls.clone();
    let err = ns4b_run(fake, &["node", "set", "gateway", "--in-flight", "8"])
        .expect_err("GQ4b: the refusal fails the command");
    assert_eq!(
        calls.lock().unwrap().last().unwrap(),
        "set_node_setting|gateway|{\"inFlight\":8}|"
    );
    let text = format!("{err:#}");
    assert!(text.contains("not installed"), "GQ4b: the text: {text:?}");
    assert!(
        !text.contains("gateway-not-installed"),
        "GQ4b: not the key: {text:?}"
    );
}

/// GQ4b 3b: a port outside 1 to 65535 is a usage error with no write (the
/// design names no port rule for the gateway beyond the instances' 1 to
/// 65535, assumed; clap's `u16` alone accepts 0).
#[test]
fn gq4b_a_port_outside_1_to_65535_writes_nothing() {
    for port in ["0", "65536"] {
        for setting in ["gateway", "gateway-listen"] {
            let args = ["node", "set", setting, "--bind", "all", "--port", port];
            let wrote = match Cli::try_parse_from(std::iter::once("pai").chain(args)) {
                Err(_) => false,
                Ok(_) => {
                    let (calls, result) = gq4_calls(&args);
                    assert!(result.is_err(), "GQ4b: {args:?} is refused");
                    calls.iter().any(|c| c.starts_with("set_node_setting"))
                }
            };
            assert!(!wrote, "GQ4b: {args:?} writes nothing");
        }
    }
}

/// GQ4b 3c: the literal form of `gateway-listen` prints no restart line, the
/// gateway active or not.
#[test]
fn gq4b_the_literal_gateway_listen_prints_no_restart_line() {
    const PATH: &str = "cli::tests::gq4b_the_literal_gateway_listen_prints_no_restart_line";
    let run = |g| {
        let mut reply = gq4b_reply();
        reply.gateway = g;
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway-listen", "127.0.0.1:23606"],
        )
        .expect("GQ4b: the write answers ok");
    };
    if let Some(out) = nk3_stdout(PATH, "loopback", true, run) {
        assert!(!out.contains(GQ4_RESTARTED), "GQ4b: no restart line: {out}");
    }
}

// ── GQ7c: the review's follow-ups on GQ7b. The show's switch word is text of
// the strings file, and `--keepalive default` over a refused `Keepalive` line
// is a change (the manager removes the line when the value holds
// `keepalive: null`).

/// GQ7c 1: the `node show` switch line holds its word from `cli.toml`
/// (`node-show-gateway-keepalive-on` / `-off`), never a literal of the code:
/// both keys are read from the file with its own parser (as the strings lint
/// does), and the printed line of an on row holds the on key's value, of an
/// off row the off key's value. Red today: the two keys are not in the file,
/// and the read below panics on the first. One child per row, each running
/// only its own body (distinct cases).
#[test]
fn gq7c_node_show_prints_the_keepalive_switch_word_from_the_strings_file() {
    const PATH: &str =
        "cli::tests::gq7c_node_show_prints_the_keepalive_switch_word_from_the_strings_file";
    let table = strings::parse(include_str!("../../core/strings/cli.toml"));
    let word = |key: &str| {
        table
            .get(key)
            .unwrap_or_else(|| panic!("{key} missing from cli.toml"))
            .clone()
    };
    let (on, off) = (
        word("node-show-gateway-keepalive-on"),
        word("node-show-gateway-keepalive-off"),
    );
    let show = |g, switch: bool| {
        let mut reply = gq4_reply();
        reply.gateway = g;
        reply.gateway_row.as_mut().expect("GQ7c: the row").keepalive =
            pai_core::node_settings::FlagFigure {
                value: Some(switch),
                effective: switch,
            };
        ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("GQ7c: show answers");
    };
    if let Some(out) = nk3_stdout(PATH, "no", false, |g| show(g, true)) {
        let line = strings::fill("node-show-gateway-keepalive", &[&on]);
        assert!(
            out.contains(line.as_str()),
            "GQ7c: the on row's switch line holds the on word {on:?}: {out}"
        );
    }
    if let Some(out) = nk3_stdout(PATH, "loopback", true, |g| show(g, false)) {
        let line = strings::fill("node-show-gateway-keepalive", &[&off]);
        assert!(
            out.contains(line.as_str()),
            "GQ7c: the off row's switch line holds the off word {off:?}: {out}"
        );
    }
}

/// GQ7c 2: `--keepalive default` over a refused `Keepalive` line is a change:
/// the manager removes the line when the value holds `keepalive: null` (a
/// different text from the refused one), so an active gateway restarts and
/// prints the restart line. The row is as `figures()` answers a refused line:
/// the switch's `value` null, the design's `true` in use, and the reason
/// naming the key with the refused text (built as the neighbouring tests build
/// a refused row's reason).
#[test]
fn gq7c_a_keepalive_default_over_a_refused_line_prints_the_restart_line() {
    const PATH: &str =
        "cli::tests::gq7c_a_keepalive_default_over_a_refused_line_prints_the_restart_line";
    let run = |g| {
        let mut reply = gq4b_reply();
        reply.gateway = g;
        let row = reply.gateway_row.as_mut().expect("GQ7c: the gateway row");
        row.keepalive = pai_core::node_settings::FlagFigure {
            value: None,
            effective: true,
        };
        row.reason = Some(pai_core::client::Reason {
            key: "gateway-keepalive-invalid".into(),
            args: vec!["maybe".into()],
        });
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway", "--keepalive", "default"],
        )
        .expect("GQ7c: the write answers ok");
    };
    if let Some(out) = nk3_stdout(PATH, "loopback", true, run) {
        assert!(
            out.contains(GQ4_RESTARTED),
            "GQ7c: removing the refused line restarts: {out}"
        );
    }
}

/// GQ7c 2 guard (a day-one green guard): `--keepalive default` over a
/// genuinely absent line (the switch's `value` null and no reason naming the
/// key) is no change: the manager removes nothing, no restart line.
#[test]
fn gq7c_a_keepalive_default_over_an_absent_line_prints_no_restart_line() {
    const PATH: &str =
        "cli::tests::gq7c_a_keepalive_default_over_an_absent_line_prints_no_restart_line";
    let run = |g| {
        let mut reply = gq4b_reply();
        reply.gateway = g;
        reply
            .gateway_row
            .as_mut()
            .expect("GQ7c: the gateway row")
            .keepalive = pai_core::node_settings::FlagFigure {
            value: None,
            effective: true,
        };
        ns4b_run(
            NodeSettingsFake::new(reply),
            &["node", "set", "gateway", "--keepalive", "default"],
        )
        .expect("GQ7c: the write answers ok");
    };
    if let Some(out) = nk3_stdout(PATH, "loopback", true, run) {
        assert!(
            !out.contains(GQ4_RESTARTED),
            "GQ7c: no restart line for an absent line: {out}"
        );
    }
}

// ── STEP 31 slice 3: Shadows in the command line ─────────────────────────

/// STEP 31 cli 1: `pai instance-profile add` takes an optional `--name`.
#[test]
fn s31_3_cli_1_the_add_takes_an_optional_name() {
    use clap::Parser;
    assert!(
        Cli::try_parse_from([
            "pai",
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--name",
            "gamma_box",
        ])
        .is_ok(),
        "the name parses"
    );
}

/// STEP 31 cli 2: the name given is the name the manager is asked to give the
/// Shadow.
#[test]
fn s31_3_cli_2_the_add_sends_the_name_it_is_given() {
    let c = Ip7dManager::new();
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--name",
            "gamma_box",
        ],
    )
    .expect("add");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "add_instance_profile_shadow {IP7D_PROFILE} {IP7D_MODEL} gamma_box"
        )]
    );
}

/// STEP 31 cli 3: without `--name` the Shadow takes the model profile's served
/// name (its display name), never its id.
#[test]
fn s31_3_cli_3_the_default_name_is_the_served_name_of_the_model() {
    let c = Ip7dManager::new().with_names(&[
        ("instance", IP7D_PROFILE, IP7D_PROFILE),
        ("server", IP7D_SERVER, IP7D_SERVER),
        ("model", IP7D_MODEL, "Qwen3.8-27B"),
    ]);
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "add", IP7D_PROFILE, IP7D_MODEL]).expect("add");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "add_instance_profile_shadow {IP7D_PROFILE} {IP7D_MODEL} Qwen3.8-27B"
        )]
    );
}

/// STEP 31 cli 4: when the served name is taken in the profile, the default is
/// the first free one, `_cp01`.
#[test]
fn s31_3_cli_4_the_default_name_skips_a_taken_one() {
    let c = Ip7dManager::new()
        .with_names(&[
            ("instance", IP7D_PROFILE, IP7D_PROFILE),
            ("server", IP7D_SERVER, IP7D_SERVER),
            ("model", IP7D_MODEL, "Qwen3.8-27B"),
        ])
        .with_pool(&ip7d_shadow_pool("Qwen3.8-27B"));
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "add", IP7D_PROFILE, IP7D_MODEL]).expect("add");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "add_instance_profile_shadow {IP7D_PROFILE} {IP7D_MODEL} Qwen3.8-27B_cp01"
        )]
    );
}

/// STEP 31 cli 5: the add prints the id the manager drew for the Shadow.
#[test]
fn s31_3_cli_5_the_add_prints_the_drawn_id() {
    let out = ip7d_out(
        "cli::tests::s31_3_cli_5_the_add_prints_the_drawn_id",
        Ip7dManager::new,
        &[
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--name",
            "gamma_box",
        ],
    );
    if let Some(out) = out {
        assert!(out.contains(IP7D_SHADOW), "the drawn id is printed: {out}");
    }
}

/// STEP 31 cli 6: `--from-model` is sent as the model it names, not as the
/// Shadow behind it: the manager resolves the source entry (a model with one
/// Shadow copies that Shadow's settings).
#[test]
fn s31_3_cli_6_a_copy_from_a_model_with_one_shadow_copies_the_shadow() {
    let pool = format!(
        "{IP7D_POOL}\n[{IP7D_SOURCE}/{IP7D_SHADOW}]\nsame-as = {IP7D_SOURCE_MODEL}\ndisplay-name = srcname\n"
    );
    let c = Ip7dManager::new()
        .with_names(&[
            ("instance", IP7D_PROFILE, IP7D_PROFILE),
            ("server", IP7D_SERVER, IP7D_SERVER),
            ("model", IP7D_MODEL, IP7D_MODEL),
            ("instance", IP7D_SOURCE, IP7D_SOURCE),
            ("model", IP7D_SOURCE_MODEL, IP7D_SOURCE_MODEL),
        ])
        .with_pool(&pool);
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "add",
            IP7D_PROFILE,
            IP7D_MODEL,
            "--from-profile",
            IP7D_SOURCE,
            "--from-model",
            IP7D_SOURCE_MODEL,
        ],
    )
    .expect("copy");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "add_instance_profile_model_from {IP7D_PROFILE} {IP7D_MODEL} {IP7D_SOURCE} {IP7D_SOURCE_MODEL}"
        )],
        "the source model is sent as given; the manager picks its one Shadow"
    );
}

/// STEP 31 cli 7: `remove` on a model that a profile serves only as a Shadow
/// sends the model as given; the manager takes its one Shadow away.
#[test]
fn s31_3_cli_7_remove_takes_the_shadow_of_the_model() {
    let c = Ip7dManager::new().with_pool(&ip7d_only_shadow_pool());
    let calls = c.calls.clone();
    ip7d_run(c, &["instance-profile", "remove", IP7D_PROFILE, IP7D_MODEL]).expect("remove");
    assert_eq!(
        calls.lock().unwrap().clone(),
        [format!(
            "remove_instance_profile_model {IP7D_PROFILE} {IP7D_MODEL}"
        )],
        "the model is sent as given"
    );
}

/// STEP 31 cli 8: `placement` on a model that a profile serves only as a Shadow
/// writes that Shadow's entry.
#[test]
fn s31_3_cli_8_placement_writes_the_shadow_entry() {
    let c = Ip7dManager::new().with_pool(&ip7d_only_shadow_pool());
    let saved = c.entries.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "placement",
            IP7D_PROFILE,
            IP7D_MODEL,
            "n-gpu-layers=7",
        ],
    )
    .expect("placement");
    let rows = saved.lock().unwrap();
    assert_eq!(rows.len(), 1, "one entry sent");
    assert_eq!(
        rows[0].model, IP7D_SHADOW,
        "the Shadow's entry is the one written"
    );
}

/// STEP 31 R1: `remove` takes a Shadow's served name as given, the manager
/// resolving it: the command line does not refuse a name the names do not hold.
#[test]
fn s31_3_r1_remove_takes_a_shadow_by_its_name() {
    let c = Ip7dManager::new().with_pool(&ip7d_only_shadow_pool());
    let calls = c.calls.clone();
    ip7d_run(
        c,
        &["instance-profile", "remove", IP7D_PROFILE, "Qwen3.8-27B"],
    )
    .expect("remove by the Shadow's name");
    // The pool read that resolves the name is allowed (review 3: an ambiguous
    // name is refused locally, which needs the pool); only the one remove verb
    // is a write.
    let writes: Vec<String> = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| !c.starts_with("instance_profile"))
        .cloned()
        .collect();
    assert_eq!(
        writes,
        [format!(
            "remove_instance_profile_model {IP7D_PROFILE} Qwen3.8-27B"
        )],
        "the name is sent as given"
    );
}

/// STEP 31 R1: `placement` takes a Shadow's served name: the entry the pool holds
/// under that name is the one written.
#[test]
fn s31_3_r1_placement_takes_a_shadow_by_its_name() {
    let c = Ip7dManager::new().with_pool(&ip7d_only_shadow_pool());
    let saved = c.entries.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "placement",
            IP7D_PROFILE,
            "Qwen3.8-27B",
            "n-gpu-layers=7",
        ],
    )
    .expect("placement by the Shadow's name");
    let rows = saved.lock().unwrap();
    assert_eq!(rows.len(), 1, "one entry sent");
    assert_eq!(
        rows[0].model, IP7D_SHADOW,
        "the Shadow the name names is the entry written"
    );
}

// ── STEP 31 review 3: a name that resolves to several Shadows writes nothing ──

/// The pool of review 3: `aaaaaaaa` is named `beta` and serves `alpha`;
/// `bbbbbbbb` serves `beta` (its model id), so `beta` names two entries.
fn ip7d_review3_pool() -> String {
    format!(
        "{IP7D_POOL}\n[{IP7D_PROFILE}/aaaaaaaa]\nsame-as = alpha\ndisplay-name = beta\n\n\
         [{IP7D_PROFILE}/bbbbbbbb]\nsame-as = beta\ndisplay-name = gamma\n"
    )
}

/// Review 3 item 3: a placement by a display name that is also another
/// Shadow's model id sends no write and refuses `instance-profile-model-several`
/// with both ids.
#[test]
fn s31_review3_placement_by_a_several_name_writes_nothing() {
    use pai_core::checks::Refusal;
    let c = Ip7dManager::new().with_pool(&ip7d_review3_pool());
    let calls = c.calls.clone();
    let saved = c.entries.clone();
    let e = ip7d_run(
        c,
        &[
            "instance-profile",
            "placement",
            IP7D_PROFILE,
            "beta",
            "n-gpu-layers=7",
        ],
    )
    .expect_err("a name that is several entries is refused");
    let want = Refusal {
        key: "instance-profile-model-several",
        values: vec!["aaaaaaaa".into(), "bbbbbbbb".into()],
    };
    assert!(format!("{e:#}").contains(&want.text()), "{e:#}");
    assert!(saved.lock().unwrap().is_empty(), "an entry was saved");
    let writes: Vec<String> = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| !c.starts_with("instance_profile"))
        .cloned()
        .collect();
    assert!(writes.is_empty(), "a write was sent: {writes:?}");
}

/// Review 3 item 3: `remove` by the same several name is refused by the CLI
/// itself: no remove verb is sent.
#[test]
fn s31_review3_remove_by_a_several_name_writes_nothing() {
    use pai_core::checks::Refusal;
    let c = Ip7dManager::new().with_pool(&ip7d_review3_pool());
    let calls = c.calls.clone();
    let e = ip7d_run(c, &["instance-profile", "remove", IP7D_PROFILE, "beta"])
        .expect_err("a name that is several entries is refused");
    let want = Refusal {
        key: "instance-profile-model-several",
        values: vec!["aaaaaaaa".into(), "bbbbbbbb".into()],
    };
    assert!(format!("{e:#}").contains(&want.text()), "{e:#}");
    let writes: Vec<String> = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| !c.starts_with("instance_profile"))
        .cloned()
        .collect();
    assert!(writes.is_empty(), "a remove was sent: {writes:?}");
}

/// Review 3 item 3 (guard, green today): a placement by a Shadow's display name
/// that only one Shadow carries writes that Shadow's entry.
#[test]
fn s31_review3_placement_by_a_shadow_display_name_writes_that_entry() {
    let c = Ip7dManager::new().with_pool(&ip7d_shadow_pool("beta"));
    let saved = c.entries.clone();
    ip7d_run(
        c,
        &[
            "instance-profile",
            "placement",
            IP7D_PROFILE,
            "beta",
            "n-gpu-layers=7",
        ],
    )
    .expect("the placement by the display name is accepted");
    let rows = saved.lock().unwrap();
    assert_eq!(rows.len(), 1, "one save");
    assert_eq!(rows[0].model, IP7D_SHADOW, "the Shadow's own entry");
}

/// Review 3 item 5: an empty identity value (`same-as=`, `display-name=`) is
/// refused locally with `model-profile-stay-key`, and nothing is saved.
#[test]
fn s31_review3_an_empty_identity_value_is_refused_locally() {
    use pai_core::checks::Refusal;
    for key in ["same-as", "display-name"] {
        let c = Ip7dManager::new();
        let saved = c.entries.clone();
        let calls = c.calls.clone();
        let change = format!("{key}=");
        let e =
            ip7d_placement(c, &[change.as_str()]).expect_err("an identity key cannot be emptied");
        let want = Refusal {
            key: "model-profile-stay-key",
            values: vec![key.into()],
        };
        assert!(format!("{e:#}").contains(&want.text()), "{key}: {e:#}");
        assert!(
            saved.lock().unwrap().is_empty(),
            "{key}: an entry was saved"
        );
        assert!(
            !calls
                .lock()
                .unwrap()
                .iter()
                .any(|c| c == "set_instance_profile_model"),
            "{key}: the save was sent"
        );
    }
}

/// A manager of the instances `ids`, every one running the server profile
/// `big` (the fixture's `server@big.ini` sets `ModelsDir`). It answers the
/// model profile files and the instances' records; nothing is refused.
struct Step36aInstances {
    files: Ip7aFiles,
    ids: Vec<String>,
}

impl pai_core::client::ManagerClient for Step36aInstances {
    fn linked_files(
        &self,
        profile: &str,
    ) -> Result<Vec<pai_core::client::LinkedFileRow>, pai_core::client::ClientError> {
        manager_linked_files(
            &self
                .files
                .lock()
                .unwrap()
                .get("models.ini")
                .cloned()
                .unwrap_or_default(),
            profile,
        )
    }
    fn models_dir(&self) -> Result<String, pai_core::client::ClientError> {
        Ok(String::new())
    }
    fn list_instances(&self) -> Result<Vec<String>, pai_core::client::ClientError> {
        Ok(self.ids.clone())
    }
    fn status(
        &self,
        _id: &str,
    ) -> Result<pai_core::client::InstanceState, pai_core::client::ClientError> {
        Ok(pai_core::client::InstanceState::Inactive)
    }
    fn start(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn read_file(
        &self,
        name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, pai_core::client::ClientError> {
        Ok(self
            .files
            .lock()
            .unwrap()
            .get(name)
            .map(|text| pai_core::client::ManagerFile {
                text: text.clone(),
                withheld: false,
            }))
    }
    fn write_file(
        &self,
        name: &str,
        contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        self.files
            .lock()
            .unwrap()
            .insert(name.to_string(), contents.to_string());
        Ok(())
    }
    fn delete_model_profile(
        &self,
        profile: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        let mut files = self.files.lock().unwrap();
        let text = files.get("models.ini").cloned().unwrap_or_default();
        if let Some(rest) = pai_core::ini::text::delete_section(&text, profile) {
            files.insert("models.ini".to_string(), rest);
        }
        Ok(pai_core::client::Affected::default())
    }
    fn delete_model_profile_with_files(
        &self,
        profile: &str,
        roles: &[pai_core::linked_files::Role],
        _even_if_shared: bool,
    ) -> Result<pai_core::client::DeletedFiles, pai_core::client::ClientError> {
        // As the manager does it: the picked model file goes with the section.
        let mut files = self.files.lock().unwrap();
        let text = files.get("models.ini").cloned().unwrap_or_default();
        if roles.contains(&pai_core::linked_files::Role::Model) {
            if let Some(model) = text.lines().find_map(|l| l.strip_prefix("model = ")) {
                let _ = std::fs::remove_file(model.trim());
            }
        }
        if let Some(rest) = pai_core::ini::text::delete_section(&text, profile) {
            files.insert("models.ini".to_string(), rest);
        }
        Ok(pai_core::client::DeletedFiles {
            outcome: pai_core::linked_files::Outcome::default(),
            outside: Vec::new(),
            kept: Vec::new(),
        })
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn set_boot_enabled(
        &self,
        _id: &str,
        _enabled: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn authenticate(
        &self,
        _user: &str,
        _password: &str,
    ) -> Result<(bool, bool), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn instances(
        &self,
    ) -> Result<Vec<pai_core::client::InstanceInfo>, pai_core::client::ClientError> {
        Ok(self
            .ids
            .iter()
            .map(|id| pai_core::client::InstanceInfo {
                urls: Vec::new(),
                bind: String::new(),
                dynamic_port: false,
                id: id.clone(),
                engine: "llama.cpp".into(),
                server_profile: Some("big".into()),
                port: 0,
                profile_tags: vec![],
                instance_tags: vec![],
                label: None,
                converged: true,
                reason: None,
                pending_restart: false,
                instance_profile: None,
                hostname: None,
                display: String::new(),
                ..Default::default()
            })
            .collect())
    }
}

/// Run `args` (the words after `pai`) on a manager of the instances `ids`
/// over `files`, on this thread's backend.
fn step36a_run(files: &Ip7aFiles, ids: &[&str], args: &[&str]) -> anyhow::Result<()> {
    let _no_config = pai_core::paths::no_machine_config();
    use crate::server_control::{Backend, Client, ManagerBackend};
    let client = std::sync::Mutex::new(Some(Step36aInstances {
        files: files.clone(),
        ids: ids.iter().map(|s| s.to_string()).collect(),
    }));
    let b = Backend::Manager(ManagerBackend::new(Box::new(move || {
        let c = client.lock().unwrap().take().expect("connected twice");
        Ok(Box::new(c) as Client)
    })));
    crate::server_control::fake::scoped(b, || {
        let mut argv = vec!["pai"];
        argv.extend_from_slice(args);
        let cli = Cli::try_parse_from(argv).expect("parses");
        crate::cli::run(cli)
    })
}

/// Step 36a 1 (red): on a manager whose instances are `e3c2f44b` and
/// `39740683` (none named `default`), `model-profile delete --delete-files all`
/// with no `--instance` removes the section and the file. Today the command
/// reads the server profile of the instance `default` before the delete and
/// ends with `client-no-instance`.
#[test]
fn step36a_1_delete_with_files_without_a_default_instance_succeeds() {
    let (_dir, files, model, _ini) = ip7a_delete_fixture();
    step36a_run(
        &files,
        &["e3c2f44b", "39740683"],
        &["model-profile", "delete", "ip7a", "--delete-files", "all"],
    )
    .expect("the delete must succeed on a manager with no instance named default");
    let map = files.lock().unwrap();
    let models = map.get("models.ini").cloned().unwrap_or_default();
    assert!(
        !models.contains("[ip7a]"),
        "the section must leave models.ini: {models:?}"
    );
    assert!(!model.exists(), "the picked file must be deleted");
}

/// Step 36a 2 (red): `--instance e3c2f44b`, an instance the record lists,
/// names the instance the delete reads the server profile of, so the same
/// delete with files succeeds and removes the section and the file.
#[test]
fn step36a_2_delete_with_files_and_an_instance_flag_naming_an_existing_instance_succeeds() {
    let (_dir, files, model, _ini) = ip7a_delete_fixture();
    step36a_run(
        &files,
        &["e3c2f44b", "39740683"],
        &[
            "--instance",
            "e3c2f44b",
            "model-profile",
            "delete",
            "ip7a",
            "--delete-files",
            "all",
        ],
    )
    .expect("the delete must succeed when --instance names an existing instance");
    let map = files.lock().unwrap();
    let models = map.get("models.ini").cloned().unwrap_or_default();
    assert!(
        !models.contains("[ip7a]"),
        "the section must leave models.ini: {models:?}"
    );
    assert!(!model.exists(), "the picked file must be deleted");
}

/// Step 36a 3 (red): `model-profile download` on a manager whose instances are
/// `e3c2f44b` and `39740683` (none named `default`) reaches the fetch: the
/// server profile read ends with `NoInstance` for the instance `default`
/// before anything is asked for. The stand-in answers 404, so a request that
/// happens fails as a listing error, never as `client-no-instance`.
#[test]
fn step36a_3_download_on_a_manager_with_no_default_instance_reaches_the_fetch() {
    pai_core::isolated::isolated(
        "cli::tests::step36a_3_download_on_a_manager_with_no_default_instance_reaches_the_fetch",
        step36a_download_phase,
    );
}

/// The phase of `step36a_3`: its own child process, with the endpoint pointed
/// at the loopback stand-in through `HF_ENDPOINT`.
fn step36a_download_phase() {
    use pai_core::client::ClientError;
    let asked = crate::server_control::fake::log();
    let port = ip7a2_hf_stub(&asked);
    std::env::set_var("HF_ENDPOINT", format!("http://127.0.0.1:{port}/"));
    let (_dir, files, _model, _ini) = ip7a_delete_fixture();
    let outcome = step36a_run(
        &files,
        &["e3c2f44b", "39740683"],
        &["model-profile", "download", "org/Ip7a-GGUF"],
    );
    if let Err(e) = &outcome {
        assert!(
            !format!("{e:#}").contains(&ClientError::NoInstance.text()),
            "the download must not end with the default instance's NoInstance: {e:#}"
        );
    }
    let asked = asked.lock().unwrap().clone();
    assert!(
        !asked.is_empty(),
        "the download must reach the fetch: nothing was asked for"
    );
}

// ── DL1: `model-profile download` under the manager starts the manager's
// download job (`StartDownload`, then `Downloads`) and fetches no file itself.
// The Hub is read through a loopback stand-in (`HF_ENDPOINT`): its refs and
// tree answer, any other path (a `resolve`, the file itself) answers 404 and
// is logged. Verdicts are read from the fake and the stand-in, after the
// calls, and the isolated phases get HOME and XDG dirs of their own.

/// A `StartDownload` the fake received: repo, file, sidecars, name.
type Dl1Start = (String, String, Vec<String>, String);

/// A `SetInstanceProfileModel` the fake received: instance profile, entry, keys.
type Dl1Set = (String, String, Vec<(String, String)>);

/// A manager that answers the download verbs with a scripted start and one
/// row per poll (the last row repeats). Its files are the served
/// `server@big.ini` and `models.ini`; the download verbs it is asked are counted.
#[derive(Clone)]
struct Dl1Manager {
    files: Ip7aFiles,
    models_dir: String,
    start: Result<String, pai_core::client::ClientError>,
    rows: Vec<pai_core::client::DownloadJob>,
    /// The `add_instance_profile_shadow` calls: (instance profile, model profile).
    shadows: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
    /// When set, the add refuses with this error.
    shadow_refusal: Option<pai_core::client::ClientError>,
    /// When set, the save into an entry refuses with this error.
    set_refusal: Option<pai_core::client::ClientError>,
    starts: std::sync::Arc<std::sync::Mutex<Vec<Dl1Start>>>,
    sets: std::sync::Arc<std::sync::Mutex<Vec<Dl1Set>>>,
    polls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    creates: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl pai_core::client::ManagerClient for Dl1Manager {
    fn models_dir(&self) -> Result<String, pai_core::client::ClientError> {
        Ok(self.models_dir.clone())
    }
    fn list_instances(&self) -> Result<Vec<String>, pai_core::client::ClientError> {
        Ok(vec!["default".into()])
    }
    fn status(
        &self,
        _id: &str,
    ) -> Result<pai_core::client::InstanceState, pai_core::client::ClientError> {
        Ok(pai_core::client::InstanceState::Inactive)
    }
    fn start(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn read_file(
        &self,
        name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, pai_core::client::ClientError> {
        Ok(self
            .files
            .lock()
            .unwrap()
            .get(name)
            .map(|text| pai_core::client::ManagerFile {
                text: text.clone(),
                withheld: false,
            }))
    }
    fn write_file(
        &self,
        name: &str,
        contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        self.files
            .lock()
            .unwrap()
            .insert(name.to_string(), contents.to_string());
        Ok(())
    }
    fn profile_names(
        &self,
    ) -> Result<Vec<pai_core::client::ProfileName>, pai_core::client::ClientError> {
        let files = self.files.lock().unwrap();
        let text = files.get("models.ini").cloned().unwrap_or_default();
        Ok(text
            .lines()
            .filter_map(|l| l.trim().strip_prefix('[')?.strip_suffix(']'))
            .map(|s| pai_core::client::ProfileName {
                kind: "model".into(),
                id: s.to_string(),
                name: s.to_string(),
            })
            .collect())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn set_boot_enabled(
        &self,
        _id: &str,
        _enabled: bool,
    ) -> Result<(), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn authenticate(
        &self,
        _user: &str,
        _password: &str,
    ) -> Result<(bool, bool), pai_core::client::ClientError> {
        Err(pai_core::client::ClientError::Unavailable)
    }
    fn instances(
        &self,
    ) -> Result<Vec<pai_core::client::InstanceInfo>, pai_core::client::ClientError> {
        Ok(vec![pai_core::client::InstanceInfo {
            urls: Vec::new(),
            bind: String::new(),
            dynamic_port: false,
            id: "default".into(),
            engine: "llama.cpp".into(),
            server_profile: Some("big".into()),
            port: 0,
            profile_tags: vec![],
            instance_tags: vec![],
            label: None,
            converged: true,
            reason: None,
            pending_restart: false,
            instance_profile: None,
            hostname: None,
            display: String::new(),
            ..Default::default()
        }])
    }
    fn create_model_profile(
        &self,
        _profile: &str,
        _source: &pai_core::client::ModelProfileSource,
    ) -> Result<(), pai_core::client::ClientError> {
        self.creates
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
    fn instance_profile(
        &self,
        profile: &str,
    ) -> Result<pai_core::client::InstanceProfileInfo, pai_core::client::ClientError> {
        Ok(pai_core::client::InstanceProfileInfo {
            id: profile.to_string(),
            server_profile: "big".into(),
            entries: vec!["shadow-1".into()],
            revision: "rev-1".into(),
        })
    }
    fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        _revision: &str,
    ) -> Result<pai_core::client::Affected, pai_core::client::ClientError> {
        self.sets
            .lock()
            .unwrap()
            .push((profile.to_string(), model.to_string(), values.to_vec()));
        match &self.set_refusal {
            Some(e) => Err(e.clone()),
            None => Ok(pai_core::client::Affected::default()),
        }
    }
    fn add_instance_profile_shadow(
        &self,
        profile: &str,
        original: &str,
        _name: &str,
        _from_profile: &str,
        _from_entry: &str,
    ) -> Result<(String, pai_core::client::Affected), pai_core::client::ClientError> {
        self.shadows
            .lock()
            .unwrap()
            .push((profile.to_string(), original.to_string()));
        match &self.shadow_refusal {
            Some(e) => Err(e.clone()),
            None => Ok(("shadow-1".into(), pai_core::client::Affected::default())),
        }
    }
    fn start_download(
        &self,
        repo: &str,
        file: &str,
        sidecars: &[String],
        name: &str,
    ) -> Result<String, pai_core::client::ClientError> {
        self.starts.lock().unwrap().push((
            repo.to_string(),
            file.to_string(),
            sidecars.to_vec(),
            name.to_string(),
        ));
        self.start.clone()
    }
    fn downloads(
        &self,
    ) -> Result<Vec<pai_core::client::DownloadJob>, pai_core::client::ClientError> {
        let n = self.polls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(vec![self.rows[n.min(self.rows.len() - 1)].clone()])
    }
}

/// The Hub's refs and trees: `org/Dl1-GGUF` (a Q8_K_XL model, its mmproj and a
/// drafter), `org/Dl1-NoMtp-GGUF` (no drafter), `org/Dl1Odd-GGUF` (a file
/// name with a space and parentheses).
const DL1_REFS: &str =
    r#"{"branches":[{"name":"main","targetCommit":"0123456789abcdef0123456789abcdef01234567"}]}"#;
const DL1_TREE: &str = r#"[{"type":"file","path":"Dl1-Q8_K_XL.gguf","size":1000,"oid":"aa"},{"type":"file","path":"mmproj-F16.gguf","size":10,"oid":"bb"},{"type":"file","path":"mtp-Dl1-Q8_K_XL.gguf","size":20,"oid":"cc"}]"#;
const DL1_TREE_NO_MTP: &str = r#"[{"type":"file","path":"Dl1-Q8_K_XL.gguf","size":1000,"oid":"aa"},{"type":"file","path":"mmproj-F16.gguf","size":10,"oid":"bb"}]"#;
const DL1_TREE_ODD: &str =
    r#"[{"type":"file","path":"Dl1 Odd (v2)-Q8_K_XL.gguf","size":1000,"oid":"aa"}]"#;

/// The tree a request to `target` reads.
fn dl1_tree_for(target: &str) -> &'static str {
    if target.contains("NoMtp") {
        DL1_TREE_NO_MTP
    } else if target.contains("Odd") {
        DL1_TREE_ODD
    } else {
        DL1_TREE
    }
}

/// The loopback Hub stand-in; every request line is logged. Returns its port.
fn dl1_hub(log: std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> u16 {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
                if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let head = String::from_utf8_lossy(&raw).to_string();
            let line = head.lines().next().unwrap_or("").to_string();
            let target = line.split(' ').nth(1).unwrap_or("").to_string();
            log.lock().unwrap().push(line);
            let body = if target.contains("/refs") {
                Some(DL1_REFS)
            } else if target.contains("/tree/") {
                Some(dl1_tree_for(&target))
            } else {
                None
            };
            let reply = match body {
                Some(b) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
                    b.len()
                ),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string(),
            };
            let _ = s.write_all(reply.as_bytes());
        }
    });
    port
}

/// The isolated phase's setup: the endpoints pointed at the stand-in, HOME and
/// the XDG dirs under the test's temp dir (no real home, no HF token read), a
/// models folder the instance's server file names.
fn dl1_setup() -> (
    tempfile::TempDir,
    Ip7aFiles,
    String,
    std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) {
    std::env::remove_var("MODEL_ENDPOINT");
    std::env::remove_var("HF_TOKEN");
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let port = dl1_hub(log.clone());
    std::env::set_var("HF_ENDPOINT", format!("http://127.0.0.1:{port}/"));
    let dir = tempfile::tempdir().expect("tempdir");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
    std::env::set_var("XDG_DATA_HOME", home.join("data"));
    std::env::set_var("XDG_CACHE_HOME", home.join("cache"));
    let models = dir.path().join("models");
    std::fs::create_dir_all(&models).expect("models folder");
    let files = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
    files.lock().unwrap().insert(
        "server@big.ini".to_string(),
        format!("[Server]\nModelsDir = {}\n", models.display()),
    );
    (dir, files, models.display().to_string(), log)
}

/// How many requests the Hub stand-in got for a file (a `resolve`).
fn dl1_fetches(log: &std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> usize {
    log.lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains("/resolve/"))
        .count()
}

/// A fake for one run: `start` answers `StartDownload`, `rows` the polls.
fn dl1_fake(
    files: Ip7aFiles,
    models: String,
    start: Result<String, pai_core::client::ClientError>,
    rows: Vec<pai_core::client::DownloadJob>,
) -> Dl1Manager {
    Dl1Manager {
        files,
        models_dir: models,
        start,
        rows,
        shadows: Default::default(),
        shadow_refusal: None,
        set_refusal: None,
        starts: Default::default(),
        sets: Default::default(),
        polls: Default::default(),
        creates: Default::default(),
    }
}

/// One download job's row: `state`, the bytes written, the error it carries
/// and the profile it created.
fn dl1_row(
    state: pai_core::client::DownloadState,
    done: u64,
    error: Option<&str>,
    profile: Option<&str>,
) -> pai_core::client::DownloadJob {
    pai_core::client::DownloadJob {
        job: "dl1-job".into(),
        name: "Dl1".into(),
        repo: "org/Dl1-GGUF".into(),
        state,
        done,
        total: 100,
        profile: profile.map(str::to_string),
        error: error.map(str::to_string),
        engine: "llama.cpp".into(),
        phase: None,
        shadow: None,
        source: None,
        shadow_name: None,
    }
}

/// The job that finishes at once, creating profile `a1b2c3d4`.
fn dl1_done() -> Vec<pai_core::client::DownloadJob> {
    vec![dl1_row(
        pai_core::client::DownloadState::Done,
        100,
        None,
        Some("a1b2c3d4"),
    )]
}

/// `pai <args>` on `fake`, on this thread's manager backend.
fn dl1_run(fake: Dl1Manager, args: &[&str]) -> anyhow::Result<()> {
    use crate::server_control::{Backend, Client, ManagerBackend};
    let b = Backend::Manager(ManagerBackend::new(Box::new(move || {
        Ok(Box::new(fake.clone()) as Client)
    })));
    crate::server_control::fake::scoped(b, || {
        let mut argv = vec!["pai"];
        argv.extend_from_slice(args);
        let cli = Cli::try_parse_from(argv).expect("parses");
        crate::cli::run(cli)
    })
}

/// The download words of the spec `org/Dl1-GGUF` at `--quant Q8_K_XL`.
const DL1_ARGS: [&str; 5] = [
    "model-profile",
    "download",
    "org/Dl1-GGUF",
    "--quant",
    "Q8_K_XL",
];

/// The marker of a child that prints its output for its parent to read.
const DL1_PRINT_CHILD: &str = "DL1_PRINT_CHILD";

/// Runs the test `name` of this binary in a child process, whose stdout the
/// parent reads: the CLI's own printed lines cannot be captured in-process.
fn dl1_child_output(name: &str) -> std::process::Output {
    std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args([
            format!("cli::tests::{name}").as_str(),
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(DL1_PRINT_CHILD, "1")
        .output()
        .expect("spawn the child")
}

/// DL1 f1: a refused `StartDownload` (no right to configure) ends the command
/// with the manager's own words, and nothing is polled.
#[test]
fn dl1_f1_a_refused_start_ends_with_the_managers_text() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_f1_a_refused_start_ends_with_the_managers_text",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let fake = dl1_fake(
                files,
                models,
                Err(pai_core::client::ClientError::NotAuthorized),
                dl1_done(),
            );
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(
                probe.starts.lock().unwrap().len(),
                1,
                "the start is asked once"
            );
            assert_eq!(probe.polls.load(std::sync::atomic::Ordering::SeqCst), 0);
            assert_eq!(dl1_fetches(&log), 0);
            let e = r.expect_err("a refused start must end the download");
            assert!(
                format!("{e:#}").contains(&pai_core::client::ClientError::NotAuthorized.text()),
                "the error must carry the manager's refusal: {e:#}"
            );
        },
    );
}

/// DL1 f2: `download-busy` (a second job while one runs) ends the command
/// with the manager's text, and no job is polled.
#[test]
fn dl1_f2_download_busy_ends_with_the_managers_text() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_f2_download_busy_ends_with_the_managers_text",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let busy = pai_core::client::ClientError::Invalid(pai_core::checks::Refusal {
                key: "download-busy",
                values: Vec::new(),
            });
            let fake = dl1_fake(files, models, Err(busy.clone()), dl1_done());
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(
                probe.starts.lock().unwrap().len(),
                1,
                "the start is asked once"
            );
            assert_eq!(probe.polls.load(std::sync::atomic::Ordering::SeqCst), 0);
            assert_eq!(dl1_fetches(&log), 0);
            let e = r.expect_err("a busy node must end the download");
            assert!(
                format!("{e:#}").contains(&busy.text()),
                "the error must carry the manager's text: {e:#}"
            );
        },
    );
}

/// DL1 f3: a job that fails ends the command with the error its row carries.
#[test]
fn dl1_f3_a_failed_job_ends_with_its_error() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_f3_a_failed_job_ends_with_its_error",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let rows = vec![dl1_row(
                pai_core::client::DownloadState::Failed,
                40,
                Some("disk full on the node"),
                None,
            )];
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), rows);
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(
                probe.starts.lock().unwrap().len(),
                1,
                "the start is asked once"
            );
            assert!(probe.polls.load(std::sync::atomic::Ordering::SeqCst) >= 1);
            assert_eq!(dl1_fetches(&log), 0);
            let e = r.expect_err("a failed job must end the download");
            assert!(
                format!("{e:#}").contains("disk full on the node"),
                "the error must be the row's: {e:#}"
            );
        },
    );
}

/// DL1 f4: a start that cannot reach the manager ends the command and polls
/// nothing: there is no job to follow.
#[test]
fn dl1_f4_an_unreachable_start_polls_nothing() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_f4_an_unreachable_start_polls_nothing",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let fake = dl1_fake(
                files,
                models,
                Err(pai_core::client::ClientError::Unavailable),
                dl1_done(),
            );
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(
                probe.starts.lock().unwrap().len(),
                1,
                "the start is asked once"
            );
            assert_eq!(probe.polls.load(std::sync::atomic::Ordering::SeqCst), 0);
            assert_eq!(dl1_fetches(&log), 0);
            assert!(r.is_err(), "an unreachable start ends the download");
        },
    );
}

/// DL1 f5: `--id` under the manager is refused with the text of
/// `download-id-under-manager` (the verb carries only a display name), before
/// any start or file fetch. Not on Windows, whose download keeps `--id`.
#[cfg(not(windows))]
#[test]
fn dl1_f5_id_is_refused_under_the_manager_with_its_key_text() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_f5_id_is_refused_under_the_manager_with_its_key_text",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let mut args = DL1_ARGS.to_vec();
            args.extend_from_slice(&["--id", "qwen-dl1"]);
            let r = dl1_run(fake, &args);
            assert!(probe.starts.lock().unwrap().is_empty(), "no start");
            assert_eq!(dl1_fetches(&log), 0, "no file fetch");
            let key = "download-id-under-manager";
            let text = pai_core::strings::t(key);
            assert_ne!(text, key, "the key has a text in cli.toml");
            let e = r.expect_err("--id must be refused under the manager");
            assert_eq!(format!("{e:#}"), text);
        },
    );
}

/// DL1 f6: a `--quant` no GGUF of the repository matches ends the command
/// with the listing's keyed text (`hf-no-match`), and starts nothing.
#[test]
fn dl1_f6_an_unknown_quant_ends_with_the_listings_text() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_f6_an_unknown_quant_ends_with_the_listings_text",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let r = dl1_run(
                fake,
                &[
                    "model-profile",
                    "download",
                    "org/Dl1-GGUF",
                    "--quant",
                    "Q9_NOPE",
                ],
            );
            assert!(probe.starts.lock().unwrap().is_empty(), "no start");
            assert_eq!(dl1_fetches(&log), 0, "no file fetch");
            let e = r.expect_err("an unknown quant must end the download");
            assert_eq!(
                format!("{e:#}"),
                "org/Dl1-GGUF has no GGUF matching the tag Q9_NOPE"
            );
        },
    );
}

/// DL1 1: one `StartDownload` for the candidate the spec resolves: its first
/// file, its mmproj as the sidecar, a display name for the profile it creates.
#[test]
fn dl1_1_one_start_for_the_candidate_file_and_its_mmproj() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_1_one_start_for_the_candidate_file_and_its_mmproj",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            let starts = probe.starts.lock().unwrap().clone();
            assert_eq!(starts.len(), 1, "one start: {starts:?}");
            let (repo, file, sidecars, name) = &starts[0];
            assert_eq!(repo, "org/Dl1-GGUF");
            assert_eq!(file, "Dl1-Q8_K_XL.gguf");
            assert_eq!(sidecars, &vec!["mmproj".to_string()]);
            assert!(
                !name.trim().is_empty(),
                "the job names the profile it creates"
            );
            assert_eq!(dl1_fetches(&log), 0, "the manager fetches, not the CLI");
            r.expect("a done job ends the download");
        },
    );
}

/// DL1 2: the CLI fetches no file itself: the start is the download, and the
/// Hub stand-in gets no `resolve` request.
#[test]
fn dl1_2_the_cli_reads_the_hub_and_fetches_no_file() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_2_the_cli_reads_the_hub_and_fetches_no_file",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(probe.starts.lock().unwrap().len(), 1, "the start is asked");
            assert_eq!(
                dl1_fetches(&log),
                0,
                "no resolve request: {:?}",
                log.lock().unwrap()
            );
            r.expect("a done job ends the download");
        },
    );
}

/// DL1 3: a running job is followed until it is done: three polls for three
/// rows, then the command ends ok.
#[test]
fn dl1_3_a_running_job_is_polled_until_done() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_3_a_running_job_is_polled_until_done",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let rows = vec![
                dl1_row(pai_core::client::DownloadState::Running, 10, None, None),
                dl1_row(pai_core::client::DownloadState::Running, 60, None, None),
                dl1_row(
                    pai_core::client::DownloadState::Done,
                    100,
                    None,
                    Some("a1b2c3d4"),
                ),
            ];
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), rows);
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(probe.starts.lock().unwrap().len(), 1, "the start is asked");
            assert_eq!(
                probe.polls.load(std::sync::atomic::Ordering::SeqCst),
                3,
                "polled until the row is done, no more"
            );
            assert_eq!(dl1_fetches(&log), 0);
            r.expect("the done job ends the download ok");
        },
    );
}

/// DL1 4: the job creates the profile; the CLI writes no second one.
#[test]
fn dl1_4_a_done_job_creates_no_second_profile() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_4_a_done_job_creates_no_second_profile",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(probe.starts.lock().unwrap().len(), 1, "the start is asked");
            assert_eq!(
                probe.creates.load(std::sync::atomic::Ordering::SeqCst),
                0,
                "the manager's job created the profile"
            );
            r.expect("a done job ends the download ok");
        },
    );
}

/// DL1 5: `--no-mmproj` asks for no sidecar.
#[test]
fn dl1_5_no_mmproj_asks_for_no_sidecar() {
    pai_core::isolated::isolated("cli::tests::dl1_5_no_mmproj_asks_for_no_sidecar", || {
        let (_dir, files, models, _log) = dl1_setup();
        let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
        let probe = fake.clone();
        let mut args = DL1_ARGS.to_vec();
        args.push("--no-mmproj");
        let r = dl1_run(fake, &args);
        let starts = probe.starts.lock().unwrap().clone();
        assert_eq!(starts.len(), 1, "one start: {starts:?}");
        assert!(starts[0].2.is_empty(), "no sidecar: {:?}", starts[0].2);
        r.expect("a done job ends the download ok");
    });
}

/// DL1 6: `--draft mtp` names the drafter as a sidecar beside the mmproj.
#[test]
fn dl1_6_draft_names_its_drafter_as_a_sidecar() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_6_draft_names_its_drafter_as_a_sidecar",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let mut args = DL1_ARGS.to_vec();
            args.extend_from_slice(&["--draft", "mtp"]);
            let r = dl1_run(fake, &args);
            let starts = probe.starts.lock().unwrap().clone();
            assert_eq!(starts.len(), 1, "one start: {starts:?}");
            let mut sidecars = starts[0].2.clone();
            sidecars.sort();
            assert_eq!(sidecars, vec!["mmproj".to_string(), "mtp".to_string()]);
            r.expect("a done job ends the download ok");
        },
    );
}

/// DL1 r1: the name the job gets is a valid profile name whatever the file's
/// stem holds (a space, parentheses).
#[test]
fn dl1_r1_the_job_name_is_a_valid_profile_name() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_r1_the_job_name_is_a_valid_profile_name",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let r = dl1_run(
                fake,
                &[
                    "model-profile",
                    "download",
                    "org/Dl1Odd-GGUF",
                    "--quant",
                    "Q8_K_XL",
                ],
            );
            let starts = probe.starts.lock().unwrap().clone();
            assert_eq!(starts.len(), 1, "one start: {starts:?}");
            let name = &starts[0].3;
            assert!(
                pai_core::profile_ids::check_name(pai_core::profile_ids::Kind::Model, name).is_ok(),
                "the name {name:?} is not a valid profile name"
            );
            r.expect("a done job ends the download ok");
        },
    );
}

/// DL1 r2: a name another model profile holds is not sent again: the second
/// download's name differs from the first's and from every pool section.
#[test]
fn dl1_r2_a_taken_name_is_not_sent_again() {
    pai_core::isolated::isolated("cli::tests::dl1_r2_a_taken_name_is_not_sent_again", || {
        let (_dir, files, models, _log) = dl1_setup();
        let first = dl1_fake(
            files.clone(),
            models.clone(),
            Ok("dl1-job".into()),
            dl1_done(),
        );
        let probe1 = first.clone();
        dl1_run(first, &DL1_ARGS).expect("a done job ends the download ok");
        let n1 = probe1.starts.lock().unwrap()[0].3.clone();
        files.lock().unwrap().insert(
            "models.ini".to_string(),
            format!("[{n1}]\nmodel = x.gguf\n"),
        );
        let second = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
        let probe2 = second.clone();
        dl1_run(second, &DL1_ARGS).expect("a done job ends the download ok");
        let n2 = probe2.starts.lock().unwrap()[0].3.clone();
        assert_ne!(n2, n1, "a name the pool holds is sent again");
        assert!(
            pai_core::profile_ids::check_name(pai_core::profile_ids::Kind::Model, &n2).is_ok(),
            "the name {n2:?} is not a valid profile name"
        );
    });
}

/// DL1 r3: a `--draft mtp` on a repository with no mtp drafter is refused
/// with the local path's text before any start, and nothing is fetched.
#[test]
fn dl1_r3_a_draft_without_its_drafter_is_refused_before_any_start() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_r3_a_draft_without_its_drafter_is_refused_before_any_start",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let r = dl1_run(
                fake,
                &[
                    "model-profile",
                    "download",
                    "org/Dl1-NoMtp-GGUF",
                    "--quant",
                    "Q8_K_XL",
                    "--draft",
                    "mtp",
                ],
            );
            assert!(probe.starts.lock().unwrap().is_empty(), "no start");
            assert_eq!(dl1_fetches(&log), 0, "no file fetch");
            let e = r.expect_err("a missing drafter must end the download");
            assert_eq!(format!("{e:#}"), "this quantization has no MTP file");
        },
    );
}

/// DL1 r4: a manager that answers `not-on-this-os` (Windows) hands the
/// download to the local path: the start is asked once, nothing is polled,
/// and the refusal's own text is not what the command ends with.
#[test]
fn dl1_r4_not_on_this_os_takes_the_local_path() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_r4_not_on_this_os_takes_the_local_path",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let not_here = pai_core::client::ClientError::Invalid(pai_core::checks::Refusal {
                key: "not-on-this-os",
                values: Vec::new(),
            });
            let fake = dl1_fake(files, models, Err(not_here), dl1_done());
            let probe = fake.clone();
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(
                probe.starts.lock().unwrap().len(),
                1,
                "the start is asked once"
            );
            assert_eq!(probe.polls.load(std::sync::atomic::Ordering::SeqCst), 0);
            if let Err(e) = r {
                assert!(
                    !format!("{e:#}")
                        .contains("this action is not available on this operating system"),
                    "the local path, not the refusal's text: {e:#}"
                );
            }
        },
    );
}

/// DL1 r5: a cancelled job ends the command with `download-cancelled`.
#[test]
fn dl1_r5_a_cancelled_job_ends_with_its_text() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_r5_a_cancelled_job_ends_with_its_text",
        || {
            let (_dir, files, models, log) = dl1_setup();
            let rows = vec![dl1_row(
                pai_core::client::DownloadState::Cancelled,
                20,
                None,
                None,
            )];
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), rows);
            let r = dl1_run(fake, &DL1_ARGS);
            assert_eq!(dl1_fetches(&log), 0);
            let e = r.expect_err("a cancelled job must end the download");
            assert_eq!(format!("{e:#}"), "download cancelled");
        },
    );
}

/// DL1 r6: a job whose row has vanished ends the command with `download-unknown`.
#[test]
fn dl1_r6_a_vanished_job_ends_with_its_text() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_r6_a_vanished_job_ends_with_its_text",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let mut row = dl1_row(pai_core::client::DownloadState::Running, 5, None, None);
            row.job = "gone".into();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), vec![row]);
            let r = dl1_run(fake, &DL1_ARGS);
            let e = r.expect_err("a vanished job must end the download");
            assert_eq!(
                format!("{e:#}"),
                "no download job named dl1-job: it was dropped or the manager was restarted"
            );
        },
    );
}

/// DL1 r7: a failed job with no error still ends with `download-failed`.
#[test]
fn dl1_r7_a_failed_job_with_no_error_ends_with_download_failed() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_r7_a_failed_job_with_no_error_ends_with_download_failed",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let rows = vec![dl1_row(
                pai_core::client::DownloadState::Failed,
                0,
                None,
                None,
            )];
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), rows);
            let r = dl1_run(fake, &DL1_ARGS);
            let e = r.expect_err("a failed job must end the download");
            assert!(
                format!("{e:#}").starts_with("download failed"),
                "the failure text: {e:#}"
            );
        },
    );
}

/// DL1 r8 (prints): a done job that names no profile prints no profile line.
/// Child process: the CLI's lines are read from its stdout.
#[test]
fn dl1_r8_a_done_job_without_a_profile_prints_no_profile_line() {
    if std::env::var_os(DL1_PRINT_CHILD).is_none() {
        let out = dl1_child_output("dl1_r8_a_done_job_without_a_profile_prints_no_profile_line");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "the child failed:\n{stdout}");
        assert!(
            !stdout.contains("Created model profile []"),
            "a profile line with no profile: {stdout}"
        );
        return;
    }
    pai_core::isolated::isolated(
        "cli::tests::dl1_r8_a_done_job_without_a_profile_prints_no_profile_line",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let rows = vec![dl1_row(
                pai_core::client::DownloadState::Done,
                100,
                None,
                None,
            )];
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), rows);
            let probe = fake.clone();
            let _ = dl1_run(fake, &DL1_ARGS);
            assert_eq!(probe.starts.lock().unwrap().len(), 1, "the start is asked");
        },
    );
}

/// DL1 r9 (prints): a started job says that Ctrl+C stops only this command.
/// Child process: the line is read from its stdout.
#[test]
fn dl1_r9_a_started_job_says_ctrl_c_stops_only_the_command() {
    if std::env::var_os(DL1_PRINT_CHILD).is_none() {
        let out = dl1_child_output("dl1_r9_a_started_job_says_ctrl_c_stops_only_the_command");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "the child failed:\n{stdout}");
        assert!(
            stdout.contains("Ctrl+C stops only this command"),
            "the detached line is not printed: {stdout}"
        );
        return;
    }
    pai_core::isolated::isolated(
        "cli::tests::dl1_r9_a_started_job_says_ctrl_c_stops_only_the_command",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let _ = dl1_run(fake, &DL1_ARGS);
            assert_eq!(probe.starts.lock().unwrap().len(), 1, "the start is asked");
        },
    );
}

/// DL1 r10: `--instance-profile` after a done job adds the job's model profile
/// to that instance profile's pool.
#[test]
fn dl1_r10_instance_profile_adds_the_entry_after_done() {
    pai_core::isolated::isolated(
        "cli::tests::dl1_r10_instance_profile_adds_the_entry_after_done",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            let probe = fake.clone();
            let mut args = DL1_ARGS.to_vec();
            args.extend_from_slice(&["--instance-profile", "pi1"]);
            let r = dl1_run(fake, &args);
            assert_eq!(
                probe.shadows.lock().unwrap().clone(),
                vec![("pi1".to_string(), "a1b2c3d4".to_string())],
                "the entry is added for the created profile"
            );
            r.expect("a done job ends the download ok");
        },
    );
}

/// DL1 r11 (prints): a refused entry prints the manager's text for it.
/// Child process: the line is read from its stdout.
#[test]
fn dl1_r11_a_refused_entry_prints_the_managers_text() {
    if std::env::var_os(DL1_PRINT_CHILD).is_none() {
        let out = dl1_child_output("dl1_r11_a_refused_entry_prints_the_managers_text");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "the child failed:\n{stdout}");
        let text = pai_core::client::ClientError::NoInstanceProfile("pi1".into()).text();
        assert!(
            stdout.contains(&text),
            "the refusal is not printed: {stdout}"
        );
        return;
    }
    pai_core::isolated::isolated(
        "cli::tests::dl1_r11_a_refused_entry_prints_the_managers_text",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let mut fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            fake.shadow_refusal = Some(pai_core::client::ClientError::NoInstanceProfile(
                "pi1".into(),
            ));
            let probe = fake.clone();
            let mut args = DL1_ARGS.to_vec();
            args.extend_from_slice(&["--instance-profile", "pi1"]);
            let _ = dl1_run(fake, &args);
            assert_eq!(probe.shadows.lock().unwrap().len(), 1, "the add is asked");
        },
    );
}

/// DL1 r12 (prints): a done job that names no profile with `--instance-profile`
/// prints `download-job-no-entry` for that instance profile and adds nothing.
/// Child process: the line is read from its stdout.
#[test]
fn dl1_r12_a_done_job_without_a_profile_names_the_entry_it_did_not_change() {
    if std::env::var_os(DL1_PRINT_CHILD).is_none() {
        let out = dl1_child_output(
            "dl1_r12_a_done_job_without_a_profile_names_the_entry_it_did_not_change",
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "the child failed:\n{stdout}");
        assert!(
            stdout.contains(
                "The download finished but the manager named no model profile, so pi1 was not changed."
            ),
            "the no-entry line is not printed: {stdout}"
        );
        return;
    }
    pai_core::isolated::isolated(
        "cli::tests::dl1_r12_a_done_job_without_a_profile_names_the_entry_it_did_not_change",
        || {
            let (_dir, files, models, _log) = dl1_setup();
            let rows = vec![dl1_row(
                pai_core::client::DownloadState::Done,
                100,
                None,
                None,
            )];
            let fake = dl1_fake(files, models, Ok("dl1-job".into()), rows);
            let probe = fake.clone();
            let mut args = DL1_ARGS.to_vec();
            args.extend_from_slice(&["--instance-profile", "pi1"]);
            let _ = dl1_run(fake, &args);
            assert!(probe.shadows.lock().unwrap().is_empty(), "no add call");
        },
    );
}

// ── PLAN 35: under the manager, `--instance-profile` also saves the fit's
// placement into the entry, derived from the files the created profile's section
// names. The machine's budget is injected (`p35_budget_override`), a machine
// with no GPU included: an installed llama-server would list the real cards.

thread_local! {
    static P35_BUDGET: std::cell::RefCell<Option<Option<crate::hf_fit::Budget>>> =
        const { std::cell::RefCell::new(None) };
}

/// What a test set on this thread, read by `machine_budget`: `Some(None)` is
/// a machine with no GPU.
pub(super) fn p35_budget_override() -> Option<Option<crate::hf_fit::Budget>> {
    P35_BUDGET.with(|b| b.borrow().clone())
}

/// One 8 GiB card and 64 GiB of RAM, set as this thread's budget.
fn p35_set_budget() -> crate::hf_fit::Budget {
    let devs = crate::devices::parse(
        "Available devices:\n  CUDA0: NVIDIA GeForce RTX 4070 (8192 MiB, 8000 MiB free)\n",
    );
    let budget = crate::hf_fit::budget(&devs, Some(64 << 30)).expect("a budget");
    P35_BUDGET.with(|b| *b.borrow_mut() = Some(Some(budget.clone())));
    budget
}

/// A sparse GGUF of a dense model: eight blocks of 1 GiB, more than the card.
fn p35_write_model(path: &std::path::Path) {
    use std::io::Write;
    fn text(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as u64).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    let numbers = [
        ("qwen2.block_count", 8u32),
        ("qwen2.context_length", 32768),
        ("qwen2.embedding_length", 1024),
        ("qwen2.attention.head_count", 16),
        ("qwen2.attention.head_count_kv", 4),
    ];
    let mut tensors: Vec<(String, u64)> = vec![("token_embd.weight".into(), 100 << 20)];
    for b in 0..8 {
        tensors.push((format!("blk.{b}.ffn_up.weight"), 1 << 30));
    }
    let mut out = b"GGUF".to_vec();
    out.extend_from_slice(&3u32.to_le_bytes());
    out.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
    out.extend_from_slice(&(numbers.len() as u64 + 1).to_le_bytes());
    text(&mut out, "general.architecture");
    out.extend_from_slice(&8u32.to_le_bytes());
    text(&mut out, "qwen2");
    for (key, value) in numbers {
        text(&mut out, key);
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    let mut offset = 0u64;
    for (name, bytes) in &tensors {
        text(&mut out, name);
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&4096u64.to_le_bytes());
        out.extend_from_slice(&(bytes / 4096).to_le_bytes());
        out.extend_from_slice(&12u32.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += bytes;
    }
    let size = (out.len() as u64).div_ceil(32) * 32 + offset;
    let mut file = std::fs::File::create(path).expect("model file");
    file.write_all(&out).expect("header");
    file.set_len(size).expect("sparse size");
}

/// The files the manager wrote for `a1b2c3d4`: in a folder and under names the
/// CLI could not guess from the repository or the job.
fn p35_files(dir: &std::path::Path, files: &Ip7aFiles) -> crate::hf::Downloaded {
    let folder = dir.join("written-by-the-manager");
    std::fs::create_dir_all(&folder).expect("folder");
    let model = folder.join("weights-a.gguf");
    let mmproj = folder.join("eyes-b.gguf");
    let draft = folder.join("helper-c.gguf");
    p35_write_model(&model);
    for (path, size) in [(&mmproj, 2u64 << 30), (&draft, 1u64 << 30)] {
        std::fs::File::create(path)
            .and_then(|f| f.set_len(size))
            .expect("sidecar file");
    }
    files.lock().unwrap().insert(
        "models.ini".to_string(),
        format!(
            "[a1b2c3d4]\nmodel = {}\nmmproj = {}\nmodel-draft = {}\nspec-type = draft-mtp\n",
            model.display(),
            mmproj.display(),
            draft.display()
        ),
    );
    crate::hf::Downloaded {
        repo: String::new(),
        project_url: String::new(),
        model,
        mmproj: Some(mmproj),
        draft: Some((crate::hf::Sidecar::Mtp, draft)),
    }
}

/// The placement keys a save of `p` sends to an entry, sorted.
fn p35_keys(p: &model_profiles::ModelProfile) -> Vec<(String, String)> {
    let mut keys: Vec<(String, String)> =
        pai_core::ini::section_keys(&model_profiles::render_section(p), &p.id)
            .into_iter()
            .filter(|(key, _)| pai_core::checks::placement_key(key))
            .collect();
    keys.sort();
    keys
}

/// The marker of an expected line the child hands its parent.
const P35_EXPECT: &str = "P35-EXPECT:";

/// Runs `name` in a child and asserts every line it announced as expected was
/// also printed, whole, by the command.
fn p35_assert_printed(name: &str, lines: usize) {
    let out = dl1_child_output(name);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the child failed:\n{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let expected: Vec<&str> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix(P35_EXPECT))
        .collect();
    assert_eq!(
        expected.len(),
        lines,
        "lines announced by the child:\n{stdout}"
    );
    for line in expected {
        assert!(
            stdout.lines().any(|l| l == line),
            "the line {line:?} is not printed:\n{stdout}"
        );
    }
}

/// The download of the model, its mmproj and its mtp drafter into `pi1`.
fn p35_args() -> Vec<&'static str> {
    let mut args = DL1_ARGS.to_vec();
    args.extend_from_slice(&["--draft", "mtp", "--instance-profile", "pi1"]);
    args
}

/// 35 (1): after the entry is added, the fit's placement of the files the new
/// profile names is saved into it, and the saved line says so.
#[test]
fn p35_1_the_fit_placement_is_saved_into_the_added_entry() {
    let name = "p35_1_the_fit_placement_is_saved_into_the_added_entry";
    if std::env::var_os(DL1_PRINT_CHILD).is_none() {
        p35_assert_printed(name, 1);
        return;
    }
    pai_core::isolated::isolated(&format!("cli::tests::{name}"), || {
        let (dir, files, models, _log) = dl1_setup();
        let budget = p35_set_budget();
        let written = p35_files(dir.path(), &files);
        let want = crate::hf::model_profile_from_download(&written, &[], Some(&budget));
        // The fixture: the projector and the drafter each change the answer.
        for less in [
            crate::hf::Downloaded {
                mmproj: None,
                ..written.clone()
            },
            crate::hf::Downloaded {
                draft: None,
                ..written.clone()
            },
        ] {
            let other = crate::hf::model_profile_from_download(&less, &[], Some(&budget));
            assert_ne!(placement_parts(&other), placement_parts(&want), "fixture");
        }
        let (keys, note) = placement_parts(&want).expect("fixture: a placement");
        println!(
            "\n{P35_EXPECT}{}",
            strings::fill("placement-in-entry", &[&"pi1", &keys, &note])
        );
        let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
        let probe = fake.clone();
        dl1_run(fake, &p35_args()).expect("a done job ends the download ok");
        let mut sets = probe.sets.lock().unwrap().clone();
        assert_eq!(sets.len(), 1, "one save into the entry: {sets:?}");
        sets[0].2.sort();
        assert_eq!(sets[0], ("pi1".into(), "shadow-1".into(), p35_keys(&want)));
    });
}

/// 35 (2): the entry is added with no placement and the command succeeds. With
/// no GPU budget the line says the estimate is unavailable; with one, a model
/// file or a new profile that cannot be read is named instead, and no missing
/// GPU is claimed.
#[test]
fn p35_2_without_an_estimate_the_entry_has_no_placement_and_says_so() {
    let name = "p35_2_without_an_estimate_the_entry_has_no_placement_and_says_so";
    if std::env::var_os(DL1_PRINT_CHILD).is_none() {
        let out = dl1_child_output(name);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "the child failed:\n{stdout}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let unavailable = stdout
            .lines()
            .filter(|l| l.starts_with("Placement estimate unavailable: "))
            .count();
        assert_eq!(unavailable, 1, "only the run with no GPU:\n{stdout}");
        let failed: Vec<&str> = stdout
            .lines()
            .filter_map(|l| {
                l.strip_prefix("No placement estimate for ")?.strip_suffix(
                    ": its file could not be read or the model does not fit this machine.",
                )
            })
            .collect();
        assert_eq!(failed.len(), 2, "the file, then the profile:\n{stdout}");
        assert!(
            failed[0].ends_with("weights-a.gguf") || failed[0] == "a1b2c3d4",
            "the model is named: {failed:?}"
        );
        assert_eq!(failed[1], "a1b2c3d4", "the profile is named");
        return;
    }
    pai_core::isolated::isolated(&format!("cli::tests::{name}"), || {
        let (dir, files, models, _log) = dl1_setup();
        let written = p35_files(dir.path(), &files);
        let run = || {
            let fake = dl1_fake(
                files.clone(),
                models.clone(),
                Ok("dl1-job".into()),
                dl1_done(),
            );
            let probe = fake.clone();
            dl1_run(fake, &p35_args()).expect("the download succeeds without an estimate");
            assert_eq!(probe.shadows.lock().unwrap().len(), 1, "the entry is added");
            assert!(probe.sets.lock().unwrap().is_empty(), "no placement");
        };
        P35_BUDGET.with(|b| *b.borrow_mut() = Some(None));
        run();
        p35_set_budget();
        std::fs::remove_file(&written.model).expect("the model the fit cannot read");
        run();
        files.lock().unwrap().remove("models.ini");
        run();
    });
}

/// 35 (3): a refused add writes no placement.
#[test]
fn p35_3_a_refused_entry_gets_no_placement() {
    pai_core::isolated::isolated(
        "cli::tests::p35_3_a_refused_entry_gets_no_placement",
        || {
            let (dir, files, models, _log) = dl1_setup();
            p35_set_budget();
            p35_files(dir.path(), &files);
            let mut fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
            fake.shadow_refusal = Some(pai_core::client::ClientError::NoInstanceProfile(
                "pi1".into(),
            ));
            let probe = fake.clone();
            dl1_run(fake, &p35_args()).expect("the download succeeds");
            assert_eq!(probe.shadows.lock().unwrap().len(), 1, "the add is asked");
            assert!(probe.sets.lock().unwrap().is_empty(), "no placement");
        },
    );
}

/// 35 (4): without `--instance-profile` the placement is printed as advice.
#[test]
fn p35_4_without_an_instance_profile_the_placement_is_advice() {
    let name = "p35_4_without_an_instance_profile_the_placement_is_advice";
    if std::env::var_os(DL1_PRINT_CHILD).is_none() {
        p35_assert_printed(name, 2);
        return;
    }
    pai_core::isolated::isolated(&format!("cli::tests::{name}"), || {
        let (dir, files, models, _log) = dl1_setup();
        let budget = p35_set_budget();
        let written = p35_files(dir.path(), &files);
        let want = crate::hf::model_profile_from_download(&written, &[], Some(&budget));
        println!(
            "\n{P35_EXPECT}{}",
            placement_line(&want).expect("fixture: a placement")
        );
        println!("\n{P35_EXPECT}{}", strings::t("placement-advice"));
        let fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
        let probe = fake.clone();
        let mut args = DL1_ARGS.to_vec();
        args.extend_from_slice(&["--draft", "mtp"]);
        dl1_run(fake, &args).expect("a done job ends the download ok");
        assert!(probe.sets.lock().unwrap().is_empty(), "nothing saved");
    });
}

/// 35 (5): the entry is added but the save of its placement is refused: the
/// command succeeds and says the model was added without it, never that the
/// entry was refused.
#[test]
fn p35_5_a_refused_placement_says_the_model_was_added_without_it() {
    let name = "p35_5_a_refused_placement_says_the_model_was_added_without_it";
    if std::env::var_os(DL1_PRINT_CHILD).is_none() {
        let out = dl1_child_output(name);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "the child failed:\n{stdout}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = pai_core::client::ClientError::NotAuthorized.text();
        let want = format!("The model was added to pi1, but its placement was not saved: {text}");
        let said: Vec<&str> = stdout.lines().filter(|l| l.contains(&text)).collect();
        assert_eq!(said, [want.as_str()], "the refused save:\n{stdout}");
        return;
    }
    pai_core::isolated::isolated(&format!("cli::tests::{name}"), || {
        let (dir, files, models, _log) = dl1_setup();
        p35_set_budget();
        p35_files(dir.path(), &files);
        let mut fake = dl1_fake(files, models, Ok("dl1-job".into()), dl1_done());
        fake.set_refusal = Some(pai_core::client::ClientError::NotAuthorized);
        let probe = fake.clone();
        dl1_run(fake, &p35_args()).expect("the download succeeds");
        assert_eq!(probe.sets.lock().unwrap().len(), 1, "the save is asked");
    });
}

// ── pai strata import (S8c) ─────────────────────────────────────────
// The command reads one conf path; the parse is pinned on the words, the types come with the wiring.

/// `pai strata import <conf>` parses, with the conf path it was given; the command takes no
/// other argument, so a bare `import` is a usage error.
#[test]
fn strata_import_parses_its_conf_path() {
    let cli = Cli::try_parse_from(["pai", "strata", "import", "/srv/strata/strata.conf"])
        .expect("pai strata import <conf> parses");
    let shown = format!("{:?}", cli.command);
    assert!(shown.contains("Strata"), "{shown}");
    assert!(shown.contains("/srv/strata/strata.conf"), "{shown}");
    assert!(
        Cli::try_parse_from(["pai", "strata", "import"]).is_err(),
        "a conf path is required"
    );
}

// ── PLAN 26 (CM9): `model-profile delete --delete-files` under the manager asks the
// manager's files verb and deletes no file in the client. `p26_client` is the fake
// above with the server file readable (`refuse_after` never reached).

/// A manager answering the model profile files, with the server file readable.
fn p26_client(files: Ip7aFiles) -> Ip7aServerRefused {
    let mut client = Ip7aServerRefused::new(files);
    client.refuse_after = Some(usize::MAX);
    client
}

/// `pai model-profile delete ip7a --delete-files model` on `client`.
fn p26_run_delete(client: Ip7aServerRefused) -> anyhow::Result<()> {
    ip7a_run(
        client,
        &["model-profile", "delete", "ip7a", "--delete-files", "model"],
    )
}

/// 26 (1): under the manager, `model-profile delete --delete-files model` asks the
/// manager's files verb for the model role, not shared, and deletes no file itself.
#[test]
fn p26_1_delete_files_under_the_manager_asks_the_manager_and_deletes_no_file() {
    let (_dir, files, model, _ini) = ip7a_delete_fixture();
    let client = p26_client(files);
    let calls = client.calls.clone();
    p26_run_delete(client).expect("the manager's delete answers");
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["delete_model_profile_with_files:ip7a:model:false".to_string()],
        "one call: the files verb with the model role, and no plain delete before it"
    );
    assert!(
        model.exists(),
        "the client deletes no file itself: the manager does it"
    );
}

/// 26 (2): while an instance profile lists the model, the manager refuses the delete
/// (`model-profile-assigned`): the command ends with the refusal's text, and no file
/// or section changes. The red is the call: the command must ask the files verb.
#[test]
fn p26_2_delete_files_refused_while_an_instance_profile_lists_the_model() {
    let (_dir, files, model, ini) = ip7a_delete_fixture();
    let mut client = p26_client(files.clone());
    client.refuse_delete = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "model-profile-assigned",
            values: vec!["ip7a".into(), "llama.cpp :8080".into()],
        },
    ));
    let calls = client.calls.clone();
    let err = p26_run_delete(client).expect_err("an assigned model profile is refused");
    assert_eq!(
        err.to_string(),
        "The model profile `ip7a` is used by the instance profiles llama.cpp :8080: remove it from them before deleting it",
    );
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "delete_model_profile_with_files:ip7a:model:false"),
        "the refusal comes from the files verb: {:?}",
        calls.lock().unwrap()
    );
    assert!(model.exists(), "a refusal leaves the file on disk");
    assert_eq!(
        files.lock().unwrap().get("models.ini").map(String::as_str),
        Some(ini.as_str()),
        "a refusal leaves the section in models.ini"
    );
}

/// 26 (4): `--even-if-shared` reaches the manager's files verb as `true`.
#[test]
fn p26_4_even_if_shared_is_forwarded_to_the_files_verb() {
    let (_dir, files, _model, _ini) = ip7a_delete_fixture();
    let client = p26_client(files);
    let calls = client.calls.clone();
    ip7a_run(
        client,
        &[
            "model-profile",
            "delete",
            "ip7a",
            "--delete-files",
            "model",
            "--even-if-shared",
        ],
    )
    .expect("the manager's delete answers");
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["delete_model_profile_with_files:ip7a:model:true".to_string()]
    );
}

/// 26 (5), red: under the manager the client's own shared check does not run. The
/// client sees the model file as shared with `[other]`; the manager is the judge, and
/// its files verb answers Ok, so the command succeeds and asks the verb.
#[test]
fn p26_5_under_the_manager_the_client_shared_view_does_not_refuse() {
    let (_dir, files, model, _ini) = ip7a_delete_fixture();
    let p = model.display().to_string();
    files.lock().unwrap().insert(
        "models.ini".to_string(),
        format!("[ip7a]\nmodel = {p}\n\n[other]\nmodel = {p}\n"),
    );
    let client = p26_client(files);
    let calls = client.calls.clone();
    p26_run_delete(client).expect("the manager judges sharing, not the client");
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["delete_model_profile_with_files:ip7a:model:false".to_string()],
        "the files verb is asked: the client's shared check must not refuse first"
    );
}

/// A manager whose only instance, `default`, is of `engine`, stopped (so a
/// start starts it, and a stop and a restart find nothing left to wait for).
fn control_client(engine: &str) -> crate::server_control::fake::FakeClient {
    use crate::server_control::fake::{self, FakeClient};
    let mut c = FakeClient::new(&fake::log(), pai_core::client::InstanceState::Inactive)
        .with_instance("default", "default", 8080);
    c.instances[0].engine = engine.into();
    c
}

/// The line `pai control <verb>` prints for an instance of `engine`, `None`
/// in the child (see `ip7d_out`).
fn control_line(test_path: &str, engine: &'static str, verb: &str) -> Option<String> {
    f3b_out(
        test_path,
        move || control_client(engine),
        &["control", verb],
    )
}

/// CT1 (red): start, stop and restart of a Strata instance name Strata, not
/// llama-server. The keys are the proposal; the wording is pinned literally.
const CT_STRATA_KEYS: [(&str, &str); 3] = [
    ("server-starting-strata", "Strata"),
    ("server-stopped-strata", "Strata"),
    ("server-restarting-strata", "Strata"),
];

/// BLs decision 1 (red): under the manager a start or restart only queues the
/// job, so the line says the engine is starting and where its state reads.
/// `server-started` and `server-restarted` stay for the backend that runs
/// llama-server itself, which returns once the process survived its launch.
#[test]
fn bls_the_control_texts_claim_no_more_than_the_backend_knows() {
    for (key, sentence) in [
        (
            "server-starting",
            "llama-server is starting: pai instance list shows its state.",
        ),
        (
            "server-starting-strata",
            "Strata is starting: pai instance list shows its state.",
        ),
        (
            "server-restarting",
            "llama-server is restarting: pai instance list shows its state.",
        ),
        (
            "server-restarting-strata",
            "Strata is restarting: pai instance list shows its state.",
        ),
        ("server-started", "llama-server started."),
        ("server-restarted", "llama-server restarted."),
    ] {
        assert_eq!(strings::t(key), sentence, "{key}");
    }
}

/// BLs (guard, green today): a start of a running instance says it runs, not
/// that it is starting.
#[test]
fn bls_control_start_of_a_running_instance_still_says_already_running() {
    const PATH: &str =
        "cli::tests::bls_control_start_of_a_running_instance_still_says_already_running";
    let Some(out) = f3b_out(
        PATH,
        || {
            use crate::server_control::fake::{self, FakeClient};
            FakeClient::new(&fake::log(), pai_core::client::InstanceState::Active)
                .with_instance("default", "default", 8080)
        },
        &["control", "start"],
    ) else {
        return;
    };
    assert!(
        out.lines()
            .any(|l| l == strings::t("server-already-running")),
        "{out}"
    );
    assert!(!out.contains("is starting"), "{out}");
}

#[test]
fn ct1_the_control_texts_for_strata_name_strata() {
    for (key, word) in CT_STRATA_KEYS {
        let text = strings::t(key);
        assert!(text != key, "cli.toml has no {key}");
        assert!(text.contains(word), "{key}: {text:?} must name {word}");
        assert!(!text.contains("llama-server"), "{key}: {text:?}");
    }
}

#[test]
fn ct2_control_start_of_a_strata_instance_prints_the_strata_wording() {
    let Some(out) = control_line(
        "cli::tests::ct2_control_start_of_a_strata_instance_prints_the_strata_wording",
        "strata",
        "start",
    ) else {
        return;
    };
    assert!(
        out.lines()
            .any(|l| l == strings::t("server-starting-strata")),
        "{out}"
    );
    assert!(!out.contains("llama-server"), "{out}");
    assert!(!out.contains("Strata started."), "{out}");
}

#[test]
fn ct3_control_stop_of_a_strata_instance_prints_the_strata_wording() {
    let Some(out) = control_line(
        "cli::tests::ct3_control_stop_of_a_strata_instance_prints_the_strata_wording",
        "strata",
        "stop",
    ) else {
        return;
    };
    assert!(
        out.lines()
            .any(|l| l == strings::t("server-stopped-strata")),
        "{out}"
    );
    assert!(!out.contains("llama-server stopped."), "{out}");
}

#[test]
fn ct4_control_restart_of_a_strata_instance_prints_the_strata_wording() {
    let Some(out) = control_line(
        "cli::tests::ct4_control_restart_of_a_strata_instance_prints_the_strata_wording",
        "strata",
        "restart",
    ) else {
        return;
    };
    assert!(
        out.lines()
            .any(|l| l == strings::t("server-restarting-strata")),
        "{out}"
    );
    assert!(!out.contains("llama-server"), "{out}");
    assert!(!out.contains("Strata restarted."), "{out}");
}

/// CT5: a llama.cpp instance's lines name llama-server; under the manager
/// start and restart say it is starting, not that it has started (BLs).
#[test]
fn ct5_control_of_a_llama_cpp_instance_keeps_the_llama_server_wording() {
    for (verb, key) in [
        ("start", "server-starting"),
        ("stop", "server-stopped"),
        ("restart", "server-restarting"),
    ] {
        // One child per verb: the test path is the same, the verb travels in the env.
        let path = "cli::tests::ct5_control_of_a_llama_cpp_instance_keeps_the_llama_server_wording";
        const VERB: &str = "PAI_CT5_VERB";
        if std::env::var("PAI_F3B_CHILD").is_ok_and(|m| m == path) {
            let v = std::env::var(VERB).expect("verb");
            f3b_run(control_client("llama.cpp"), &["control", &v]).expect("child runs");
            return;
        }
        let run = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args(["--exact", path, "--nocapture"])
            .env("PAI_F3B_CHILD", path)
            .env(VERB, verb)
            .output()
            .expect("spawn");
        let out = String::from_utf8_lossy(&run.stdout).to_string();
        assert!(run.status.success(), "{verb}: {out}");
        assert!(
            out.lines().any(|l| l == strings::t(key)),
            "{verb}: no {key} line in {out}"
        );
    }
}

// ── NB9c: `model-profile` on a node whose manager holds the record.

fn nb9c_manager() -> crate::server_control::fake::FakeClient {
    let log = crate::server_control::fake::log();
    crate::server_control::fake::FakeClient::new(&log, pai_core::client::InstanceState::Inactive)
        .migrated()
}

/// The values of `key` among the lines `show` printed, comments left out.
fn nb9c_values<'a>(out: &'a str, key: &str) -> Vec<&'a str> {
    out.lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim())
        .collect()
}

#[test]
fn nb9c_show_by_name_prints_the_neutral_names() {
    let out = f3b_out(
        "cli::tests::nb9c_show_by_name_prints_the_neutral_names",
        nb9c_manager,
        &[
            "model-profile",
            "show",
            crate::server_control::fake::MIGRATED_NAME,
        ],
    );
    let Some(out) = out else { return };
    assert!(out.contains("[Qwen3.8-27B]"), "{out}");
    assert_eq!(nb9c_values(&out, "temperature"), ["0.6"], "{out}");
    assert_eq!(nb9c_values(&out, "repetition-penalty"), ["1.1"], "{out}");
    assert!(nb9c_values(&out, "temp").is_empty(), "{out}");
    assert!(nb9c_values(&out, "repeat-penalty").is_empty(), "{out}");
}

#[test]
fn nb9c_show_with_no_record_prints_llama_cpps_names() {
    let out = f3b_out(
        "cli::tests::nb9c_show_with_no_record_prints_llama_cpps_names",
        || {
            let log = crate::server_control::fake::log();
            crate::server_control::fake::FakeClient::new(
                &log,
                pai_core::client::InstanceState::Inactive,
            )
            .with_file(
                "models.ini",
                "[Qwen3.8-27B]\nmodel = /models/q.gguf\ntemp = 0.6\nrepeat-penalty = 1.1\n",
            )
        },
        &["model-profile", "show", "Qwen3.8-27B"],
    );
    let Some(out) = out else { return };
    assert_eq!(nb9c_values(&out, "temp"), ["0.6"], "{out}");
    assert_eq!(nb9c_values(&out, "repeat-penalty"), ["1.1"], "{out}");
    assert!(nb9c_values(&out, "temperature").is_empty(), "{out}");
}

#[test]
fn nb9c_delete_by_the_records_name_sends_the_id() {
    let c = nb9c_manager();
    let log = c.log.clone();
    f3b_run(
        c,
        &[
            "model-profile",
            "delete",
            crate::server_control::fake::MIGRATED_NAME,
        ],
    )
    .expect("delete by name");
    let asked = crate::server_control::fake::actions(&log);
    assert!(
        asked.contains(&format!(
            "delete_model_profile {}",
            crate::server_control::fake::MIGRATED_ID
        )),
        "{asked:?}"
    );
}

// ── NS6w-2: the files of a delete are the ones the MANAGER sees. A models folder may be
// closed to the user who types the command, who then finds no file there himself.

/// A folder only the manager sees into: no file of it exists for the client.
const MANAGER_ONLY: &str = "/srv/manager-only";
/// A model under it makes the manager refuse to list the profile's files.
const MANAGER_REFUSES: &str = "/srv/manager-refuses";

/// `LinkedFiles` as these fakes' manager answers it: the files it finds, the ones under
/// [`MANAGER_ONLY`] among them.
fn manager_linked_files(
    pool: &str,
    profile: &str,
) -> Result<Vec<pai_core::client::LinkedFileRow>, pai_core::client::ClientError> {
    use pai_core::linked_files::{LinkedFile, Role};
    let sections = pai_core::ini::parse_sections(pool);
    let Some(target) = sections.iter().find(|s| s.id.eq_ignore_ascii_case(profile)) else {
        return Ok(Vec::new());
    };
    let mut files = pai_core::linked_files::linked_files(target, &sections);
    let model = target.keys.get("model").map_or("", String::as_str);
    if model.starts_with(MANAGER_REFUSES) {
        return Err(pai_core::client::ClientError::NotAuthorized);
    }
    if model.starts_with(MANAGER_ONLY) {
        files.push(LinkedFile {
            role: Role::Model,
            path: model.into(),
            files: vec![model.into()],
            size: 4,
            used_by: Vec::new(),
        });
    }
    Ok(files
        .into_iter()
        .map(|file| pai_core::client::LinkedFileRow {
            file,
            deletable: true,
        })
        .collect())
}

/// The fixture of [`ip7a_delete_fixture`] with `ip7a`'s model under `folder`, which the
/// client cannot look into.
fn ns6w2_unseen_model(folder: &str) -> (tempfile::TempDir, Ip7aFiles) {
    let (dir, files, _model, _ini) = ip7a_delete_fixture();
    files.lock().unwrap().insert(
        "models.ini".to_string(),
        format!("[ip7a]\nmodel = {folder}/models/org/repo/ip7a.gguf\n"),
    );
    (dir, files)
}

/// NS6w-2: `--delete-files` takes the files the manager lists, though the user who runs
/// the command cannot see them; today the section goes alone and nothing is said.
#[test]
fn ns6w2_delete_files_asks_for_the_files_the_manager_lists_not_the_ones_the_user_sees() {
    let (_dir, files) = ns6w2_unseen_model(MANAGER_ONLY);
    let client = p26_client(files);
    let calls = client.calls.clone();
    p26_run_delete(client).expect("the manager's delete answers");
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["delete_model_profile_with_files:ip7a:model:false".to_string()]
    );
}

/// NS6w-2: the manager's refusal to list the files ends the command before the section goes.
#[test]
fn ns6w2_a_refused_file_list_ends_the_delete_with_nothing_removed() {
    let (_dir, files) = ns6w2_unseen_model(MANAGER_REFUSES);
    let client = p26_client(files);
    let calls = client.calls.clone();
    let e = p26_run_delete(client).expect_err("a refused list ends the command");
    assert!(
        format!("{e:#}").contains(&pai_core::client::ClientError::NotAuthorized.text()),
        "{e:#}"
    );
    assert!(
        calls.lock().unwrap().is_empty(),
        "{:?}",
        calls.lock().unwrap()
    );
}

/// GW6a: `pai instance group` and `gateway-start` ask the manager; no word is
/// the blank that removes the group; an instance no row names asks nothing.
#[test]
fn gw6a_instance_group_and_gateway_start_ask_the_manager() {
    let id = IP7E_INSTANCE;
    let cases: [(&[&str], String); 4] = [
        (
            &["group", id, "llms"],
            format!("set_instance_group {id} [llms]"),
        ),
        (&["group", id], format!("set_instance_group {id} []")),
        (
            &["gateway-start", id, "on"],
            format!("set_instance_gateway_start {id} true"),
        ),
        (
            &["gateway-start", id, "off"],
            format!("set_instance_gateway_start {id} false"),
        ),
    ];
    for (args, call) in cases {
        let c = ip7e_manager();
        let calls = c.calls.clone();
        let mut argv = vec!["instance"];
        argv.extend_from_slice(args);
        ip7d_run(c, &argv).unwrap_or_else(|e| panic!("{args:?}: {e:#}"));
        let calls = calls.lock().unwrap();
        assert!(calls.contains(&call), "{args:?}: {calls:?}");
    }
    let c = ip7e_manager();
    let calls = c.calls.clone();
    ip7d_run(c, &["instance", "group", "no-such", "llms"]).expect_err("no such instance");
    let calls = calls.lock().unwrap();
    assert!(
        !calls.iter().any(|c| c.starts_with("set_instance")),
        "{calls:?}"
    );
}

/// CM2 (guard): `placement <profile> <entry> same-as=<id>` sends the id with the entry's keys.
#[test]
fn cm2_placement_sends_same_as_with_the_entry() {
    let c = Ip7dManager::new();
    let saved = c.entries.clone();
    ip7d_placement(c, &["same-as=ip7dsrcmodel"]).expect("placement");
    assert_eq!(
        saved.lock().unwrap()[0].values,
        ip7d_entry_with(&[("same-as", IP7D_SOURCE_MODEL)])
    );
}

/// CM2: the help of `placement` names `same-as`.
#[test]
fn cm2_placement_help_names_same_as() {
    use clap::CommandFactory;
    let mut command = Cli::command();
    let help = command
        .find_subcommand_mut("instance-profile")
        .and_then(|c| c.find_subcommand_mut("placement"))
        .expect("instance-profile placement")
        .render_long_help()
        .to_string();
    assert!(help.contains("same-as="), "{help}");
}

// ── ST2: `pai node set session-idle` and its row in `pai node show` ──

/// ST2: minutes, `default` and the empty value parse; no value does not.
#[test]
fn st2_the_session_idle_command_parses() {
    for value in ["60", "default", ""] {
        let args = ["pai", "node", "set", "session-idle", value];
        assert!(Cli::try_parse_from(args).is_ok(), "ST2: {args:?} parses");
    }
    assert!(Cli::try_parse_from(["pai", "node", "set", "session-idle"]).is_err());
}

/// ST2: the write sends the line the node holds as `expected`; `default` and
/// the empty value both send the removal.
#[test]
fn st2_pai_node_set_session_idle_writes_with_the_line_it_read() {
    for (typed, sent) in [("60", "60"), ("default", ""), ("", "")] {
        let fake = NodeSettingsFake::new(ns4b_reply());
        let calls = fake.calls.clone();
        ns6b_run(fake, &["node", "set", "session-idle", typed]).expect("ST2: the write");
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                "node_settings".to_string(),
                format!("set_node_setting|web.session-idle|{sent}|45"),
            ],
            "ST2: {typed:?}"
        );
    }
}

/// ST2: a refused value fails the command with its text: the value and range.
#[test]
fn st2_pai_node_set_session_idle_refusal_names_the_value_and_range() {
    let mut fake = NodeSettingsFake::new(ns4b_reply());
    fake.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "session-idle-invalid",
            values: vec!["14".into(), "15".into(), "1440".into()],
        },
    ));
    let err = ns6b_run(fake, &["node", "set", "session-idle", "14"])
        .expect_err("ST2: a refused value fails the command");
    let text = format!("{err:#}");
    for part in ["14", "15", "1440"] {
        assert!(text.contains(part), "ST2: {part} in {text:?}");
    }
    assert!(!text.contains("session-idle-invalid"), "ST2: {text:?}");
}

/// ST2: `pai node show` prints the row with the minutes in use.
#[test]
fn st2_pai_node_show_prints_the_session_idle() {
    const MARKER: &str = "PAI_ST2_CHILD";
    const PATH: &str = "cli::tests::st2_pai_node_show_prints_the_session_idle";
    if std::env::var(MARKER).is_ok_and(|m| m == PATH) {
        ns4b_run(NodeSettingsFake::new(ns4b_reply()), &["node", "show"]).expect("ST2: show");
        return;
    }
    let run = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", PATH, "--nocapture"])
        .env(MARKER, PATH)
        .output()
        .expect("spawn the child");
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(
        run.status.success() && stdout.contains("1 passed"),
        "{stdout}"
    );
    assert!(stdout.contains("web.session-idle  45"), "ST2: {stdout}");
}

// ── SW5: the switching figures on the command line (ARCHITECTURE.md "The
// switching figures as settings").

/// Flag, member of the `gateway` value, the label `node show` prints (the web
/// UI's, brief 133), an effective value that does not contain the default, and
/// the default; all figures in the key's own unit.
const SW5: [(&str, &str, &str, u32, u32); 9] = [
    (
        "--switch-stay",
        "switchStay",
        "Minimum running time",
        77,
        120,
    ),
    (
        "--switch-idle",
        "switchIdle",
        "Quiet time after the last answer",
        41,
        0,
    ),
    (
        "--switch-cooling",
        "switchCooling",
        "Pause after a failed start",
        777,
        600,
    ),
    (
        "--switch-close",
        "switchClose",
        "Last check before a stop",
        9,
        5,
    ),
    (
        "--switch-stop",
        "switchStop",
        "Time limit to stop",
        499,
        340,
    ),
    (
        "--switch-start",
        "switchStart",
        "Time limit to start",
        88,
        670,
    ),
    (
        "--switch-wait",
        "switchWait",
        "Longest wait for an instance",
        955,
        900,
    ),
    (
        "--switch-held",
        "switchHeld",
        "Requests waiting for an instance",
        99,
        16,
    ),
    (
        "--switch-retry-after",
        "switchRetryAfter",
        "Retry advice to clients",
        44,
        30,
    ),
];

/// SW5: each of the nine flags sends its one member, `default` as `null`; a
/// text that is no number is refused with nothing written.
#[test]
fn sw5_each_flag_sends_its_member_and_refuses_a_non_number() {
    for (flag, member, ..) in SW5 {
        let base = ["node", "set", "gateway", flag];
        for (given, sent) in [("61", "61"), ("default", "null")] {
            let args = [&base[..], &[given]].concat();
            assert_eq!(
                gq4_write(&args),
                format!("gateway|{{\"{member}\":{sent}}}|gq4-rev"),
                "SW5: {flag} {given}"
            );
        }
        let args = [&["pai"][..], &base[..], &["many"]].concat();
        assert!(
            Cli::try_parse_from(args).is_err(),
            "SW5: {flag} many is a usage error"
        );
    }
}

/// SW5: the manager's refusal of a switching figure prints its text, naming
/// the field.
#[test]
fn sw5_a_refused_figure_names_the_field() {
    let mut fake = NodeSettingsFake::new(gq4_reply());
    fake.refuse = Some(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "gateway-switch-invalid",
            values: pai_core::gateway_cfg::SWITCH_KEYS[0].refusal_values("90000"),
        },
    ));
    let err = ns4b_run(fake, &["node", "set", "gateway", "--switch-stay", "90000"])
        .expect_err("SW5: a refused figure fails the command");
    let text = format!("{err:#}");
    assert!(
        text.contains("switchStay"),
        "SW5: names the field: {text:?}"
    );
    assert!(text.contains("90000"), "SW5: names the value: {text:?}");
    assert!(
        !text.contains("gateway-switch-invalid"),
        "SW5: not the bare key: {text:?}"
    );
}

/// SW5: switching figures alone print no restart line on an active gateway;
/// with another figure changed beside them, it prints.
#[test]
fn sw5_the_restart_line_is_not_printed_for_switching_figures_alone() {
    const PATH: &str =
        "cli::tests::sw5_the_restart_line_is_not_printed_for_switching_figures_alone";
    let run = |args: Vec<&'static str>| {
        move |g| {
            let mut reply = gq4_reply();
            reply.gateway = g;
            ns4b_run(NodeSettingsFake::new(reply), &args).expect("SW5: the write answers ok");
        }
    };
    let mut alone = vec!["node", "set", "gateway"];
    for (flag, ..) in SW5 {
        alone.extend([flag, "61"]);
    }
    let mut mixed = alone.clone();
    mixed.extend(["--in-flight", "8"]);
    // Two cases, so each body's output is read apart; both gateways active.
    if let Some(out) = nk3_stdout(PATH, "loopback", true, run(alone)) {
        assert!(!out.contains(GQ4_RESTARTED), "SW5: no restart: {out}");
    }
    if let Some(out) = nk3_stdout(PATH, "no", true, run(mixed)) {
        assert!(out.contains(GQ4_RESTARTED), "SW5: restarts: {out}");
    }
}

/// SW5: `node show` prints each switching figure, its value in use and its
/// default, on one line.
#[test]
fn sw5_node_show_prints_each_figure_with_its_default() {
    const PATH: &str = "cli::tests::sw5_node_show_prints_each_figure_with_its_default";
    let run = |g| {
        let mut reply = gq4_reply();
        reply.gateway = g;
        let row = reply.gateway_row.as_mut().expect("the gateway row");
        for (key, figure) in pai_core::gateway_cfg::SWITCH_KEYS
            .iter()
            .zip(row.switch.iter_mut())
        {
            let (.., value, default) = SW5
                .into_iter()
                .find(|case| case.1 == key.member)
                .expect("a case for each key");
            assert_eq!(default, key.default, "SW5: the table's default");
            figure.value = Some(value.to_string());
            figure.effective = value;
        }
        ns4b_run(NodeSettingsFake::new(reply), &["node", "show"]).expect("SW5: show answers");
    };
    if let Some(out) = nk3_stdout(PATH, "no", false, run) {
        for (_, _, label, value, default) in SW5 {
            let line = out
                .lines()
                .find(|l| l.contains(label))
                .unwrap_or_else(|| panic!("SW5: a line labelled {label:?}: {out}"));
            let numbers: Vec<&str> = line
                .split(|c: char| !c.is_ascii_digit())
                .filter(|n| !n.is_empty())
                .collect();
            assert_eq!(
                numbers,
                [value.to_string(), default.to_string()],
                "SW5: {label:?} shows the value in use, then the default: {line:?}"
            );
        }
    }
}
