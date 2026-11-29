//! GR2 (ARCHITECTURE.md "Removing pai-config", "What `pai-app` keeps"): the
//! reference audit, as a source scan. `pai-app` keeps what a reader left in the
//! workspace reads; `pai-config` was the reader of everything else, and it is
//! gone (GR3).
//!
//! A reader is production code only: `*_tests.rs`, anything under a `tests`
//! folder, and everything below `#[cfg(test)]\nmod tests` are left out, so a
//! module kept alive by its own tests is reported as having no reader. Only
//! `pai-cli` depends on `pai-app` (`crates/cli/Cargo.toml`: `pai-manager` and
//! `pai-bff` read `pai-core` alone), so a reader is a `use pai_app::{..}` list
//! or a `pai_app::<name>::` path in `pai-cli`, or a `crate::<name>::` path or a
//! `use crate::{..}` list beside it inside `pai-app`. A module read only by
//! another `pai-app` module counts as read, and the audit's own set is the
//! table below, so a chain from a module that is itself read by nobody is
//! reported by that module.

use std::path::{Path, PathBuf};

/// Every `pub mod` of `pai-app` that has a reader: what GR2 leaves in `lib.rs`.
/// A module added to `lib.rs` must be added here, and a module whose reader
/// goes goes out of both.
const KEPT: [&str; 23] = [
    "bench",
    "devices",
    "gguf",
    "gpu_split",
    "gui_close",
    "hf",
    "hf_fit",
    "http",
    "hwmon",
    "linked_files",
    "migration",
    "model_profiles",
    "model_scan",
    "moe_cache",
    "runstate",
    "server_cfg",
    "server_control",
    "server_version",
    "settings",
    "sha256",
    "slot_state",
    "startup",
    "tensor_override",
];

/// The modules GR2 deletes: `pai-config` read them, and nothing else does.
/// `integrations` joined them in GR2's tester pass: its only reader left is its
/// own e2e (`api_key_withheld_e2e`) and doc comments, so it goes with that e2e.
const GUI_ONLY: [&str; 3] = ["kv_cache", "tensor_picker", "integrations"];

/// The module paths that name a module of `pai-app`, per crate.
const ROOTS: [(&str, &[&str]); 2] = [
    ("app", &["crate", "super", "self", "pai_app"]),
    ("cli", &["pai_app"]),
];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn src_of(krate: &str) -> PathBuf {
    crates_dir().join(krate).join("src")
}

fn lib_rs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs")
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

/// Every `.rs` under `dir`.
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

/// The production sources of `pai-app` and of the one crate that reads it, as
/// `<crate>/<rest>` under `crates`.
fn sources() -> Vec<String> {
    let mut out = Vec::new();
    for (krate, _) in ROOTS {
        let mut files = Vec::new();
        rust_files(&src_of(krate), &mut files);
        for path in files {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let in_src = path
                .strip_prefix(src_of(krate))
                .unwrap_or(path.as_path())
                .to_string_lossy()
                .replace('\\', "/");
            let test = name.ends_with("_tests.rs")
                || in_src
                    .split('/')
                    .any(|part| part == "tests" || part.ends_with("_tests.rs"));
            if !test {
                out.push(format!("{krate}/src/{in_src}"));
            }
        }
    }
    out
}

fn read(rel: &str) -> String {
    code(&std::fs::read_to_string(crates_dir().join(rel)).expect("read source"))
}

/// The names of a `use <root>::{a, b::c, d};` statement.
fn names_of_use_list(statement: &str, root: &str) -> Vec<String> {
    let head = format!("{root}::{{");
    let Some(at) = statement.find(&head) else {
        return Vec::new();
    };
    let open = at + head.len();
    let Some(close) = statement[open..].find('}') else {
        return Vec::new();
    };
    statement[open..open + close]
        .split(',')
        .map(|item| {
            item.trim_start()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect()
        })
        .collect()
}

/// `true` when this source names `module` as a module of `pai-app`: a path
/// `<root>::<module>` (used as a path, or imported bare), or a braced `use`
/// list of one of this crate's roots that imports it.
fn names_module(code: &str, module: &str, roots: &[&str]) -> bool {
    for root in roots {
        let path = format!("{root}::{module}");
        let mut from = 0;
        while let Some(at) = code[from..].find(&path) {
            let after = code[from + at + path.len()..].chars().next();
            // A path (`::`), a bare import (`,` `;` `}`), or the end of a line:
            // not the head of a longer name.
            if after.is_none_or(|c| {
                c == ':' || c == ',' || c == ';' || c == '}' || c == ' ' || c == '\n'
            }) {
                return true;
            }
            from = at + path.len();
        }
        for statement in code.split(';') {
            let statement = statement.trim_start();
            if !(statement.starts_with("use ") || statement.starts_with("pub use ")) {
                continue;
            }
            if names_of_use_list(statement, root)
                .iter()
                .any(|name| name == module)
            {
                return true;
            }
        }
    }
    false
}

/// The sources that read `module`, as `<crate>/<rest>`. The module's own file,
/// its own folder, and `pai-app`'s `lib.rs` (which declares them) are not
/// readers.
fn readers(module: &str) -> Vec<String> {
    let mut out = Vec::new();
    for rel in sources() {
        let krate = rel.split('/').next().unwrap_or("");
        let roots = ROOTS
            .iter()
            .find(|(name, _)| *name == krate)
            .map(|(_, roots)| *roots)
            .unwrap_or(&[]);
        if rel == "app/src/lib.rs"
            || rel == format!("{krate}/src/{module}.rs")
            || rel.starts_with(&format!("{krate}/src/{module}/"))
        {
            continue;
        }
        if names_module(&read(&rel), module, roots) {
            out.push(rel);
        }
    }
    out
}

/// The `pub mod` names declared in `pai-app`'s `lib.rs`.
fn declared_modules() -> Vec<String> {
    code(&std::fs::read_to_string(lib_rs()).expect("read lib.rs"))
        .lines()
        .filter_map(|l| l.trim().strip_prefix("pub mod "))
        .map(|l| l.trim().trim_end_matches(';').to_string())
        .collect()
}

/// GR2 3: the modules only `pai-config` read are out of `pai-app`, and the rest
/// of the audit is what is left: the module list of `lib.rs` is exactly the
/// kept set.
#[test]
fn gr2_3_the_gui_only_modules_are_out_of_pai_app() {
    let declared = declared_modules();
    for gone in GUI_ONLY {
        assert!(
            !declared.iter().any(|m| m == gone),
            "GR2 3: `pai_app::{gone}` is read by nothing outside the deleted GUI: it goes out of \
             crates/app/src/lib.rs, with crates/app/src/{gone}.rs"
        );
    }
    let mut have = declared;
    have.sort();
    let mut want: Vec<&str> = KEPT.to_vec();
    want.sort();
    assert_eq!(
        have, want,
        "GR2 3: the module list of crates/app/src/lib.rs is the audit: every module needs its \
         reader named in KEPT, and a module with no reader goes"
    );
}

/// GR2 3: every module `pai-app` declares has a reader among the crates left in
/// the workspace (the command line, or another `pai-app` module): a module with
/// no reader is GUI code left behind with the GUI's crate.
#[test]
fn gr2_3_every_module_of_pai_app_has_a_reader() {
    let mut orphaned = Vec::new();
    for module in declared_modules() {
        if readers(&module).is_empty() {
            orphaned.push(module);
        }
    }
    assert!(
        orphaned.is_empty(),
        "GR2 3: pai-app modules with no reader left: {orphaned:?}"
    );
}
