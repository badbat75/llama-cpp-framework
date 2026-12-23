use super::{architecture_known, Engine};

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

/// LA2: a listed name is known, an unlisted one is not.
#[test]
fn la2_a_listed_architecture_is_known_and_an_unlisted_one_is_not() {
    let list = "llama\nqwen3moe\ngemma4\n";
    assert_eq!(architecture_known(list, "qwen3moe"), Some(true));
    assert_eq!(architecture_known(list, "mamba"), Some(false));
}

/// LA2: the compare is exact after trimming each line and the asked name (CRLF and padding
/// count for nothing), case-sensitive (llama.cpp's names are lowercase), with no prefix match;
/// blank lines are ignored.
#[test]
fn la2_the_compare_trims_ignores_blank_lines_and_is_exact() {
    let list = "llama\r\n\n  qwen3moe  \n\t\ngemma4";
    assert_eq!(
        architecture_known(list, "qwen3moe"),
        Some(true),
        "trimmed line"
    );
    assert_eq!(architecture_known(list, "llama"), Some(true), "CRLF");
    assert_eq!(
        architecture_known(list, " gemma4 "),
        Some(true),
        "trimmed name"
    );
    assert_eq!(
        architecture_known(list, "Llama"),
        Some(false),
        "case-sensitive"
    );
    assert_eq!(
        architecture_known(list, "qwen3"),
        Some(false),
        "no prefix match"
    );
    assert_eq!(
        architecture_known(list, ""),
        Some(false),
        "an empty name is no architecture"
    );
}

/// LA2: a list with no name (empty, blank lines only) or that is not text a list (a NUL byte
/// or a line with spaces inside) says nothing: `None`, never a false "unknown".
#[test]
fn la2_an_empty_or_malformed_list_says_nothing() {
    for list in ["", "\n\n  \n", "llama\0qwen", "two words\nllama"] {
        assert_eq!(architecture_known(list, "llama"), None, "{list:?}");
    }
}

/// LT2: the system service of an instance, per engine and OS.
#[test]
fn lt2_the_service_of_an_instance_is_named_as_the_os_names_it() {
    let at = if cfg!(windows) { '_' } else { '@' };
    assert_eq!(
        Engine::LlamaCpp.service("0f902a3d"),
        format!("llama.cpp{at}0f902a3d")
    );
    assert_eq!(
        Engine::Strata.service("0f902a3d"),
        format!("strata{at}0f902a3d")
    );
}
