use super::*;
use std::path::PathBuf;

/// A fresh directory of this test's own under the temp dir.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-arch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A `llama-arch.cpp` in the shape of upstream's: the map with a comment, the dummy `clip`, and
/// the `(unknown)` entry that is no architecture.
const SOURCE: &str = r#"
static const std::map<llm_arch, const char *> LLM_ARCH_NAMES = {
    { LLM_ARCH_CLIP,    "clip"    }, // dummy, only used by llama-quantize
    { LLM_ARCH_LLAMA,   "llama"   },
    { LLM_ARCH_QWEN3MOE, "qwen3moe" },
    { LLM_ARCH_UNKNOWN, "(unknown)" },
};
bool llm_arch_is_recurrent(const llm_arch & arch) { return false; }
"#;

/// LA1: one name per line in the file's order, a newline after the last, `(unknown)` left out.
#[test]
fn la1_the_list_holds_each_name_once_per_line_without_unknown() {
    assert_eq!(list_text(SOURCE).unwrap(), "clip\nllama\nqwen3moe\n");
}

/// LA1: a source without the map, or with an empty one, is an error: the package stops rather than
/// ship a list that says every architecture is unknown.
#[test]
fn la1_a_source_without_the_names_map_is_an_error() {
    assert!(list_text("int main() {}").is_err());
    assert!(
        list_text("LLM_ARCH_NAMES = {\n};\n").is_err(),
        "an empty map"
    );
    assert!(
        list_text("LLM_ARCH_NAMES = {\n    { LLM_ARCH_UNKNOWN, \"(unknown)\" },\n};\n").is_err(),
        "a map of only (unknown)"
    );
}

/// LA1: the stage reads the clone's `src/llama-arch.cpp` and makes the folder.
#[test]
fn la1_the_stage_places_the_list_in_a_folder_it_makes() {
    let clone = scratch("clone");
    std::fs::create_dir_all(clone.join("src")).unwrap();
    std::fs::write(clone.join("src/llama-arch.cpp"), SOURCE).unwrap();
    let dir = scratch("out").join("usr/share/private-ai/llama.cpp");
    stage(&dir, &clone).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("architectures.txt")).unwrap(),
        "clip\nllama\nqwen3moe\n"
    );
}

/// LA1: a clone with no `src/llama-arch.cpp` is an error naming the file, and nothing is written.
#[test]
fn la1_a_clone_without_the_source_is_an_error_naming_it_and_writes_nothing() {
    let clone = scratch("empty");
    let dir = scratch("none").join("share");
    let err = stage(&dir, &clone).unwrap_err().to_string();
    assert!(err.contains("llama-arch.cpp"), "{err}");
    assert!(!dir.join("architectures.txt").exists());
}
