//! CM4 (ARCHITECTURE.md "An instance serves only its own model profiles", decision 6):
//! no download key in a model profile write. A create, a save (`models.ini` through
//! `WriteFileIf`) and an instance profile's entry save are refused with
//! `model-profile-download-key` when the section holds one of `DOWNLOAD_KEYS` or
//! `hf-file`; a section without them passes. Redirects the data root and runs through
//! `isolated` (the `#[test]` of `mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError};
use pai_core::checks::DOWNLOAD_KEYS;

const REFUSED: &str = "model-profile-download-key";

/// The refusal key of a refused answer, `None` for an accepted one.
fn refused<T>(answer: Result<T, ManagerError>) -> Option<&'static str> {
    match answer {
        Err(ManagerError::Invalid(refusal)) => Some(refusal.key),
        _ => None,
    }
}

fn vals(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Every key rule 6 refuses: the download keys and `hf-file`.
fn refused_keys() -> Vec<&'static str> {
    DOWNLOAD_KEYS.iter().copied().chain(["hf-file"]).collect()
}

/// A value each key takes in a section: a repository for the repository keys, a URL
/// for the URL keys, a file name for `hf-file`.
fn value_of(key: &str) -> &'static str {
    match key {
        "hf-file" => "m-Q8_0.gguf",
        "model-url" | "mmproj-url" => "https://huggingface.co/org/repo/resolve/main/m.gguf",
        "docker-repo" => "ai/model:latest",
        _ => "org/repo:Q4",
    }
}

pub(crate) fn cm4_1_download_keys_are_refused_on_every_write() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    // A model file that exists, so a clean section's `model` is not judged missing.
    let model = dir.path().join("x.gguf");
    std::fs::write(&model, "gguf").expect("model file");
    let model = model.to_string_lossy().into_owned();

    let bff = Caller(":1.9".into());
    let desktop = Caller(":1.42".into());
    let manager = || {
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).quietly(true).bff(&bff),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new())
    };

    // ── A create: each key refused under its own id; the repository key alone, as
    // the Hugging Face pick sends it (a pick takes one source), the others beside a
    // model file.
    for (i, key) in refused_keys().into_iter().enumerate() {
        let id = format!("cm4-new-{i}");
        let sent: Vec<(&str, &str)> = if key == "hf-repo" {
            vec![(key, value_of(key))]
        } else {
            vec![("model", model.as_str()), (key, value_of(key))]
        };
        assert_eq!(
            refused(manager().create_model_profile(&desktop, &id, "", &vals(&sent))),
            Some(REFUSED),
            "a create holding {key}"
        );
    }
    assert_eq!(
        manager().create_model_profile(&desktop, "cm4-clean", "", &vals(&[("model", &model)])),
        Ok(()),
        "a create with a model file and no download key passes"
    );

    // ── A save: `models.ini` written with a new section holding each key. The
    // expected text is the file as it is, so the compare passes and the rule answers.
    let seed = "[seed]\nmodel = /m/seed.gguf\n";
    std::fs::write(sys.join("models.ini"), seed).expect("models.ini");
    for (i, key) in refused_keys().into_iter().enumerate() {
        let text = format!(
            "{seed}\n[cm4-save-{i}]\nmodel = {model}\n{key} = {}\n",
            value_of(key)
        );
        assert_eq!(
            refused(manager().write_file_if(&desktop, "models.ini", &text, seed)),
            Some(REFUSED),
            "a save holding {key}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(sys.join("models.ini")).expect("models.ini"),
        seed,
        "a refused save writes nothing"
    );
    let clean = format!("{seed}\n[cm4-save-clean]\nmodel = {model}\n");
    assert!(
        manager()
            .write_file_if(&desktop, "models.ini", &clean, seed)
            .is_ok(),
        "a save of a section without a download key passes"
    );

    // ── An entry save: an instance profile `p` listing the model `m`; each key in the
    // entry's values is refused, and a placement key alone passes.
    let pool = "[p]\nServerProfile = p\n\n[p/m]\nsame-as = m\n";
    std::fs::write(sys.join("instance-profiles.ini"), pool).expect("instance-profiles.ini");
    for key in refused_keys() {
        assert_eq!(
            refused(manager().set_instance_profile_model(
                &desktop,
                "p",
                "m",
                &vals(&[(key, value_of(key))]),
                pool,
            )),
            Some(REFUSED),
            "an entry save holding {key}"
        );
    }
    assert!(
        manager()
            .set_instance_profile_model(&desktop, "p", "m", &vals(&[("n-gpu-layers", "10")]), pool)
            .is_ok(),
        "an entry save of a placement key alone passes"
    );
}
