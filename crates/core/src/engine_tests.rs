use super::Engine;

/// S4.1: the names as files and the wire write them.
#[test]
fn s4_1_engine_names_are_as_written_in_files() {
    assert_eq!(Engine::LlamaCpp.name(), "llama.cpp");
    assert_eq!(Engine::Strata.name(), "strata");
}

/// S4.2: a known name parses to its engine.
#[test]
fn s4_2_a_known_engine_name_parses_to_its_engine() {
    assert_eq!(Engine::from_name("llama.cpp"), Some(Engine::LlamaCpp));
    assert_eq!(Engine::from_name("strata"), Some(Engine::Strata));
}

/// S4.3: a name no engine has is refused, whatever its spelling.
#[test]
fn s4_3_an_unknown_engine_name_is_refused() {
    for bad in ["", "Strata", "llama-cpp", "vllm", " strata"] {
        assert_eq!(Engine::from_name(bad), None, "{bad:?} names no engine");
    }
}

/// S4.16: each engine's service unit is named by the engine.
#[test]
fn s4_16_each_engine_names_its_own_unit() {
    assert_eq!(
        Engine::LlamaCpp.unit("ab12cd34"),
        "llama.cpp@ab12cd34.service"
    );
    assert_eq!(Engine::Strata.unit("ab12cd34"), "strata@ab12cd34.service");
}

/// S4.17: each engine's package names its version file (`versions/strata`, `versions/llama.cpp`).
#[test]
fn s4_17_each_engine_names_its_own_package() {
    assert_eq!(Engine::LlamaCpp.package(), "llama.cpp");
    assert_eq!(Engine::Strata.package(), "strata");
}
