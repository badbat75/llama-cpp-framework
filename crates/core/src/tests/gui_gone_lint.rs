//! GR7a (ARCHITECTURE.md, the GUI removal section): the retired GUI's name and the
//! code only it read are out of every crate. A source scan, like
//! `strings_lint`: it reads the files under `crates`, so it needs no build and
//! no data root.
//!
//! Every needle is spelled by `concat!` and this file skips itself, so the scan
//! holds on its own source too.

use std::path::{Path, PathBuf};

/// The retired GUI, as its name appears in a text and as a Rust name.
const GUI: &str = concat!("pai", "-config");
const GUI_RUST: &str = concat!("pai", "_config");

/// This file: named by its needles, so it is out of its own scan.
const SELF: &str = "core/src/tests/gui_gone_lint.rs";

/// The functions nothing calls since the GUI's crate went: the scan covers the
/// tests too, so the test that called one goes with it.
const DEAD: [&str; 4] = [
    "toggle_boot",
    "import_offered",
    "repair_entry",
    "signal_close",
];

/// The sampler the HW Monitor window drove, one `sample()` per second. Its
/// module stays: `bench::record` reads `adapters_free` and `hf_fit` reads
/// `system_ram`, so the scan is the sampler name, inside the sampler's files.
const SAMPLER: &str = "Sampler";

/// The sources that may name the retired GUI, each with its reason.
const ALLOWED: [(&str, &str); 4] = [
    (
        "cli/src/login.rs",
        "removes the start-at-login entries whose command names it: the name is the match",
    ),
    (
        "cli/tests/pai_binary.rs",
        "the fixtures for that removal, and the pin that pai's help never names it",
    ),
    (
        "core/src/migrate.rs",
        "the release 2.4 login entry, which the retired GUI wrote",
    ),
    (
        "app/src/model_profiles_tests.rs",
        "a models.ini section as a release 2.4 install saved it, header comment included",
    ),
];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Every `.rs` and `.toml` under `crates`, as `<crate>/<rest>`, sorted.
fn sources() -> Vec<String> {
    let root = crates_dir();
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("crates dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext == "rs" || ext == "toml" {
                let rel = path.strip_prefix(&root).unwrap_or(path.as_path());
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

/// GR7a: the GUI's crate is out of the workspace, so no source under `crates`
/// names it: a comment that points at the configurator sends a reader to a
/// program that no longer exists.
#[test]
fn no_source_names_the_retired_gui() {
    let mut hits = Vec::new();
    for rel in sources() {
        let text = std::fs::read_to_string(crates_dir().join(&rel)).expect("read source");
        if (text.contains(GUI) || text.contains(GUI_RUST))
            && !ALLOWED.iter().any(|(path, _)| *path == rel)
        {
            hits.push(rel);
        }
    }
    assert!(
        hits.is_empty(),
        "GR7a: nothing under crates names the retired GUI. Say `pai`, or add the file to \
         ALLOWED with its reason:\n  {}",
        hits.join("\n  ")
    );
}

/// GR7a: the code only the GUI called is out, its tests with it.
#[test]
fn the_code_only_the_gui_read_is_gone() {
    let mut hits = Vec::new();
    for rel in sources() {
        if rel == SELF {
            continue;
        }
        let text = std::fs::read_to_string(crates_dir().join(&rel)).expect("read source");
        for name in DEAD {
            if text.contains(name) {
                hits.push(format!("{rel}: {name}"));
            }
        }
        if rel.contains("hwmon") && text.contains(SAMPLER) {
            hits.push(format!("{rel}: {SAMPLER}"));
        }
    }
    assert!(
        hits.is_empty(),
        "GR7a: dead with the GUI, caller and test both gone:\n  {}",
        hits.join("\n  ")
    );
}
