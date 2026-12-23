//! S10b (`ARCHITECTURE.md`, "Strata on Windows"): the per-engine state and log paths.

use crate::engine::Engine;
use crate::paths;

pub(crate) fn s10b_7_instance_paths_take_the_engine_e2e() {
    let id = "aaaaaaaa";
    // llama.cpp's values are the ones in use, and Strata's state folder is the one the launch
    // uses today.
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        assert_eq!(
            paths::instance_state_of(engine, id),
            Some(paths::instance_state_dir().join(id)),
            "state of {engine:?}"
        );
    }
    assert_eq!(
        paths::instance_log_of(Engine::LlamaCpp, id),
        paths::instance_log(id)
    );
    let log = paths::instance_log_of(Engine::Strata, id).expect("Strata's log");
    assert_eq!(
        log.file_name().and_then(|n| n.to_str()),
        Some("strata@aaaaaaaa.log")
    );
}

pub(crate) fn s10b_8_an_invalid_id_names_no_path_e2e() {
    // The positive control: without it a function answering nothing passes.
    assert!(paths::instance_state_of(Engine::Strata, "aaaaaaaa").is_some());
    assert!(paths::instance_log_of(Engine::Strata, "aaaaaaaa").is_some());
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        for bad in ["", "..", "../x", r"a\b", "a/b"] {
            assert_eq!(paths::instance_state_of(engine, bad), None, "{bad:?}");
            assert_eq!(paths::instance_log_of(engine, bad), None, "{bad:?}");
        }
    }
}
