//! S8d4 unit pins of `finish_done`, the tail of a done prepare: a cancel that came after the
//! `done` line writes nothing, and with no cancel the profile is written. The job comes from
//! `register_job` and the cancel from the public verb, so the pins need no child. Each phase runs
//! isolated (its data root redirected) and is wired by the `#[test]`s below.

use super::finish_done;
use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager};
use pai_core::engine::Engine;
use pai_core::isolated::isolated;

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The bff's account and the member `alice`.
const BFF: &str = ":1.9";

fn manager() -> Core {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
}

/// The keys of a good run, as the run config gives them.
fn keys() -> Vec<(String, String)> {
    vec![
        ("pack".to_string(), "/data/strata/packs/pack".to_string()),
        (
            "native-dense-gguf".to_string(),
            "/data/strata/models/trunk.gguf".to_string(),
        ),
    ]
}

/// A redirected data root with Strata's config folder in it; the guard keeps it alive.
fn redirected() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::engine_config_dir_of(Engine::Strata))
        .expect("Strata's config folder");
    dir
}

/// Strata's model pool as it stands.
fn pool() -> String {
    std::fs::read_to_string(crate::paths::engine_config_dir_of(Engine::Strata).join("models.ini"))
        .unwrap_or_default()
}

/// S8d4.21 (unit): a cancel that came after the done line: `finish_done` answers an error and
/// writes nothing to the pool.
pub(crate) fn s8d4_21_finish_done_after_a_cancel_writes_nothing() {
    let _dir = redirected();
    let core = manager();
    let (job, _models) = core
        .register_job("qwen-cancelled", "", "strata")
        .expect("the job registers");
    core.cancel_download(&Caller(BFF.into()), &job.id())
        .expect("the cancel of a running job");
    let before = pool();
    let answer = finish_done(&core, &job, "qwen-cancelled", None, &keys());
    assert!(
        answer.is_err(),
        "a cancelled job does not finish: {answer:?}"
    );
    assert_eq!(pool(), before, "a cancelled job writes no profile");
}

/// S8d4.22 (unit guard): with no cancel, `finish_done` writes the profile.
pub(crate) fn s8d4_22_finish_done_without_a_cancel_writes_the_profile() {
    let _dir = redirected();
    let core = manager();
    let (job, _models) = core
        .register_job("qwen-clear", "", "strata")
        .expect("the job registers");
    let answer = finish_done(&core, &job, "qwen-clear", None, &keys());
    assert!(answer.is_ok(), "a clear job finishes: {answer:?}");
    assert!(pool().contains("qwen-clear"), "the profile is in the pool");
}

#[test]
fn s8d4_21_unit_finish_done_after_a_cancel() {
    isolated(
        "manager::strata_prepare::tests::s8d4_21_unit_finish_done_after_a_cancel",
        s8d4_21_finish_done_after_a_cancel_writes_nothing,
    );
}

#[test]
fn s8d4_22_unit_finish_done_without_a_cancel() {
    isolated(
        "manager::strata_prepare::tests::s8d4_22_unit_finish_done_without_a_cancel",
        s8d4_22_finish_done_without_a_cancel_writes_the_profile,
    );
}
