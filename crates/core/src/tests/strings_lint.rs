//! GR2 (ARCHITECTURE.md's GUI-removal section, "Strings"): the text files of the
//! GUI that went are gone. One file is left, `cli.toml`, and every program that
//! prints a text reads it, so every key any crate asks for lives there.
//!
//! The scan covers every crate of the workspace (each dir under `crates` with a
//! `src`), and only production code: a file named `*_tests.rs`, anything under
//! a `tests` folder, and everything from `#[cfg(test)]\nmod tests` down is left
//! out, so this file's own key names are not data. A key asked through a
//! variable (`checks::text()`'s fallback, a loop over a table) cannot be
//! resolved here: the tables keep literal keys, and `checks_tests.rs` pins
//! those.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The lookups that ask a text by a literal key.
const LOOKUPS: [&str; 3] = ["strings::t(", "strings::fill(", "strings::key("];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn cli_toml() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("strings")
        .join("cli.toml")
}

/// Every `.rs` of every crate's `src`, as `<crate>/<rest>` under `crates`.
fn production_sources() -> Vec<String> {
    let root = crates_dir();
    let mut out = Vec::new();
    for crate_dir in std::fs::read_dir(&root).expect("crates dir") {
        let dir = crate_dir.expect("crate entry").path();
        let src = dir.join("src");
        if !src.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        rust_files(&src, &mut files);
        for path in files {
            let in_src = path.strip_prefix(&src).expect("under src");
            let test = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with("_tests.rs"))
                || in_src.components().any(|c| c.as_os_str() == "tests");
            if !test {
                let rel = path.strip_prefix(&root).unwrap_or(in_src);
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("src dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The code of a source: `//` comments left out, and everything below the
/// crate's own test module left out.
fn code(source: &str) -> String {
    let production = source.split("\n#[cfg(test)]\nmod tests").next();
    production
        .unwrap_or(source)
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The key of a lookup: the string literal that follows the opening bracket,
/// on the same line or the next. `None` when the key is a variable.
fn literal_key(code: &str, open: usize) -> Option<String> {
    let bytes = code.as_bytes();
    let mut i = open;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\n' | b'\t') {
        i += 1;
    }
    if bytes.get(i) != Some(&b'"') {
        return None;
    }
    let start = i + 1;
    let end = code[start..].find('"')? + start;
    Some(code[start..end].to_string())
}

/// Every literal key a source asks for, with the source that asks it.
fn keys_asked(rel: &str) -> Vec<(String, String)> {
    let source = std::fs::read_to_string(crates_dir().join(rel)).expect("read source");
    let text = code(&source);
    let mut out = Vec::new();
    for head in LOOKUPS {
        let mut from = 0;
        while let Some(at) = text[from..].find(head) {
            let open = from + at + head.len();
            if let Some(key) = literal_key(&text, open) {
                out.push((key, rel.to_string()));
            }
            from = open;
        }
    }
    out
}

/// `crates/core/strings/en_US.toml`: the GUI's file, which no program reads
/// once the GUI is out of the workspace.
fn gui_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("strings")
        .join("en_US.toml")
}

/// GR2 1: the GUI's strings file is gone. Nothing reads it: the default reader
/// is `Reader::Cli` (pinned below), and `strings_share::stage` copies every
/// `*.toml` of the folder into the package, so a file left here is shipped to
/// every machine for no reader.
#[test]
fn gr2_1_the_gui_strings_file_is_gone() {
    let path = gui_file();
    assert!(
        !path.exists(),
        "GR2 1: the GUI's strings file is still installed: {}",
        path.display()
    );
}

/// GR2 1: every key a remaining reader fills is in `cli.toml`. The readers left
/// are `pai-core` (the checks' refusals, the client's error texts), `pai-app`,
/// `pai-cli`, `pai-manager` and `pai-bff`, and each of them reads `cli.toml`
/// only: a key that lives only in the GUI's file shows on screen as the key.
#[test]
fn gr2_1_every_key_a_reader_fills_is_in_cli_toml() {
    let table = crate::strings::parse(&std::fs::read_to_string(cli_toml()).expect("read cli.toml"));
    let mut missing: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut asked = 0;
    for rel in production_sources() {
        for (key, site) in keys_asked(&rel) {
            asked += 1;
            if !table.contains_key(&key) {
                missing.entry(key).or_default().insert(site);
            }
        }
    }
    assert!(asked > 400, "the scan asked for {asked} keys: broken");
    let keys: Vec<String> = missing
        .iter()
        .map(|(key, sites)| {
            format!(
                "{key}  <- {}",
                sites.iter().cloned().collect::<Vec<_>>().join(", ")
            )
        })
        .collect();
    assert!(
        keys.is_empty(),
        "GR2 1: {} keys are asked by a remaining reader and missing from cli.toml:\n  {}",
        keys.len(),
        keys.join("\n  ")
    );
}

/// GR2 2: `Reader::Gui` is gone from the strings module: the enum has one
/// reader, and nothing in the production code names the GUI's language.
#[test]
fn gr2_2_the_gui_reader_is_gone() {
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/strings.rs"))
            .expect("read strings.rs");
    let text = code(&source);
    assert!(
        !text.contains("Gui"),
        "GR2 2: strings.rs still names the GUI reader:\n  {}",
        text.lines()
            .filter(|l| l.contains("Gui"))
            .collect::<Vec<_>>()
            .join("\n  ")
    );
    assert!(
        text.contains("enum Reader") && text.contains("Cli"),
        "GR2 2: the CLI reader is the only reader left: {text}"
    );
}

/// GR2 2: the default reader is `Reader::Cli`. A key no program asks, that
/// lived only in the GUI's file, must read as the key: today the default
/// reader is `Reader::Gui`, whose table wins the merge a test build does, so
/// the GUI's text comes back and this is red.
#[test]
fn gr2_2_the_default_reader_reads_cli_toml() {
    const GUI_ONLY: &str = "window-title";
    let cli = crate::strings::parse(&std::fs::read_to_string(cli_toml()).expect("read cli.toml"));
    assert!(
        !cli.contains_key(GUI_ONLY),
        "GR2 2: {GUI_ONLY} is a GUI text no reader asks: it must not be in cli.toml, \
         or this pin reads as itself and proves nothing"
    );
    assert_eq!(
        crate::strings::t(GUI_ONLY),
        GUI_ONLY,
        "GR2 2: the default reader reads the GUI's file, not cli.toml"
    );
}
