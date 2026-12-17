//! The two `model-profile` phases of this crate's e2e (TS2c), run as isolated
//! tests of `mod.rs`: each writes its own files under the data root its child
//! process redirects to, and drives `crate::cli::run` as the command line does.
use clap::Parser;
use pai_core::paths;

/// `model-profile delete <typo>` errors instead of a false "Removed", and
/// `model-profile disable|enable` is the same move the Models tab's switch makes: a
/// case-insensitive lookup acting on the STORED id, opencode.json untouched
/// (only the Integrations tab's Save writes it). The switch is the direct
/// backend's (IP7f): the commands run in a `Backend::Direct` scope, where the
/// pool is the per-user pair of files under the redirect.
pub(crate) fn model_profile_commands_e2e() {
    use pai_app::model_profiles;
    let dir = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(dir.path());
    let ini = paths::models_ini();
    std::fs::create_dir_all(ini.parent().expect("config dir")).expect("config dir");
    std::fs::write(&ini, "[e2e]\nmodel = /models/e2e-Q8_0.gguf\n").expect("models.ini");
    let opencode = paths::opencode_user_config();
    std::fs::create_dir_all(opencode.parent().expect("opencode dir")).expect("opencode dir");
    let opencode_text = concat!(
        "{\n  \"provider\": {\n    \"llama.cpp\": {\n",
        "      \"models\": { \"e2e\": { \"name\": \"e2e\" } }\n    }\n  }\n}\n"
    );
    std::fs::write(&opencode, opencode_text).expect("opencode.json");

    let pai = |args: &[&str]| {
        let argv: Vec<&str> = std::iter::once("pai").chain(args.iter().copied()).collect();
        let cli = crate::cli::Cli::try_parse_from(&argv)
            .unwrap_or_else(|e| panic!("pai {}: {e}", args.join(" ")));
        crate::server_control::fake::scoped(crate::server_control::Backend::Direct, || {
            crate::cli::run(cli)
        })
    };

    assert!(
        pai(&["model-profile", "delete", "no-such-preset"]).is_err(),
        "deleting a nonexistent preset must error, not report success"
    );
    assert!(
        model_profiles::load_all().iter().any(|p| p.id == "e2e"),
        "nothing deleted"
    );

    pai(&["model-profile", "disable", "E2E"]).expect("model-profile disable");
    assert!(model_profiles::load_all().iter().all(|p| p.id != "e2e"));
    assert!(model_profiles::load_listed()
        .iter()
        .any(|l| l.model_profile.id == "e2e" && !l.enabled));
    assert_eq!(
        std::fs::read_to_string(&opencode).expect("opencode.json"),
        opencode_text,
        "the CLI never touches opencode.json: only the Integrations tab's Save does"
    );
    pai(&["model-profile", "disable", "e2e"]).expect("already off is not an error");
    pai(&["model-profile", "enable", "e2e"]).expect("model-profile enable");
    assert!(model_profiles::load_all().iter().any(|p| p.id == "e2e"));
    assert!(
        pai(&["model-profile", "enable", "no-such-preset"]).is_err(),
        "an unknown id must error"
    );
}

/// `model-profile delete --delete-files` follows the Models tab's delete dialog: a
/// file another model profile links is refused before anything changes, unless
/// `--even-if-shared`; the picked files go with the Hugging Face repo folders
/// they leave empty under ModelsDir; without the flag every file stays.
pub(crate) fn model_profile_delete_files_e2e() {
    use pai_app::model_profiles::{self, ModelProfile};
    let dir = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(dir.path());
    // F5: under the manager the folder the prune acts on is the node's, the
    // default under this redirect; a profile's own ModelsDir is not used.
    let models_dir = paths::default_models_dir();
    // The Direct backend's folder is the per-user server.ini's ModelsDir (or the
    // home default, not the redirect), so the pruning folder is named here.
    let server = paths::server_ini();
    std::fs::create_dir_all(server.parent().expect("config dir")).expect("config dir");
    std::fs::write(
        &server,
        format!("[Server]\nModelsDir = {}\n", models_dir.display()),
    )
    .expect("server.ini");

    let path = |p: &std::path::Path| p.to_string_lossy().into_owned();
    let touch = |p: &std::path::Path, n: usize| {
        std::fs::create_dir_all(p.parent().expect("folder")).expect("folder");
        std::fs::write(p, vec![0u8; n]).expect("file");
    };
    let repo = |sub: &str, name: &str| models_dir.join(sub).join("org").join(name);
    let cli_model = repo("models", "Cli-GGUF").join("cli.gguf");
    let cli_draft = repo("mtps", "Cli-GGUF").join("cli-mtp.gguf");
    let other_model = repo("models", "Other-GGUF").join("other.gguf");
    touch(&cli_model, 2);
    touch(&cli_draft, 1);
    touch(&other_model, 3);
    model_profiles::save(&ModelProfile {
        id: "cli-del".into(),
        model: path(&cli_model),
        model_draft: path(&cli_draft),
        ..ModelProfile::default()
    })
    .expect("save cli-del");
    model_profiles::save(&ModelProfile {
        id: "cli-other".into(),
        model: path(&other_model),
        model_draft: path(&cli_draft),
        ..ModelProfile::default()
    })
    .expect("save cli-other");

    // PLAN 26: under the manager the files verb deletes the files, and the
    // DiskClient stand-in has no such verb (the trait default answers `Other`), so
    // these steps run on `Backend::Direct`, where the client's own delete is the
    // behaviour pinned here. The manager's path is pinned by `p26_1` and `p26_2`
    // (cli_tests.rs).
    let pai = |args: &[&str]| {
        let argv: Vec<&str> = std::iter::once("pai").chain(args.iter().copied()).collect();
        let cli = crate::cli::Cli::try_parse_from(&argv)
            .unwrap_or_else(|e| panic!("pai {}: {e}", args.join(" ")));
        crate::server_control::fake::scoped(crate::server_control::Backend::Direct, || {
            crate::cli::run(cli)
        })
    };
    let listed = |id: &str| {
        model_profiles::load_listed()
            .iter()
            .any(|l| l.model_profile.id == id)
    };

    let err = pai(&[
        "model-profile",
        "delete",
        "cli-del",
        "--delete-files",
        "all",
    ])
    .expect_err("a shared drafter is refused");
    assert!(err.to_string().contains("[cli-other]"), "{err}");
    assert!(
        listed("cli-del") && cli_model.exists() && cli_draft.exists(),
        "a refusal changes nothing"
    );
    pai(&[
        "model-profile",
        "delete",
        "cli-del",
        "--delete-files",
        "all",
        "--even-if-shared",
    ])
    .expect("forced");
    assert!(!listed("cli-del") && !cli_model.exists() && !cli_draft.exists());
    assert!(!repo("models", "Cli-GGUF").exists() && !repo("mtps", "Cli-GGUF").exists());
    // Without the flag, every file stays.
    pai(&["model-profile", "delete", "cli-other"]).expect("plain delete");
    assert!(!listed("cli-other") && other_model.exists());
}

/// 26 (3), a guard: without a manager (`Backend::Direct`, macOS) `model-profile delete
/// --delete-files model` keeps the local delete: the section goes, and the picked file
/// goes from the client, as before PLAN 26.
pub(crate) fn p26_3_direct_delete_files_stays_local_e2e() {
    use pai_app::model_profiles::{self, ModelProfile};
    let dir = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(dir.path());
    let model = paths::default_models_dir()
        .join("models")
        .join("Guard-GGUF")
        .join("guard.gguf");
    std::fs::create_dir_all(model.parent().expect("folder")).expect("folder");
    std::fs::write(&model, b"gguf").expect("file");
    model_profiles::save(&ModelProfile {
        id: "guard-del".into(),
        model: model.to_string_lossy().into_owned(),
        ..ModelProfile::default()
    })
    .expect("save guard-del");
    let argv = [
        "pai",
        "model-profile",
        "delete",
        "guard-del",
        "--delete-files",
        "model",
    ];
    let cli = crate::cli::Cli::try_parse_from(argv).expect("parses");
    crate::server_control::fake::scoped(crate::server_control::Backend::Direct, || {
        crate::cli::run(cli)
    })
    .expect("the direct delete");
    assert!(
        !model_profiles::load_listed()
            .iter()
            .any(|l| l.model_profile.id == "guard-del"),
        "the section is gone"
    );
    assert!(
        !model.exists(),
        "the direct backend deletes the picked file in the client"
    );
}
