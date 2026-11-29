//! IP4f (`ARCHITECTURE.md` "Instance profiles", slice IP4 part f): the
//! assignment record and the two verbs that wrote it are retired.
//!
//! Pinned as a text check of every crate's production sources, the same scope
//! rule as `gt5a_windows_gate.rs`: the files are read whole, whole-line and
//! trailing comments are dropped (the record's name in a comment documents the
//! migration, and a comment cannot write a file), and each file stops at its
//! first `#[cfg(test)]`, so the e2e phases' fixtures, which write the record as
//! data, are out of its scope. A `src/tests/` directory and a `*_tests.rs`
//! file are test code and out of it too.
//!
//! What is checked:
//! - No production source names `assignments.ini` outside the two that own
//!   what is left of it: `pai-core`'s migration, which reads the record and
//!   backs it up, and the manager, which refuses a `WriteFile` of it. The
//!   record's writer is gone, so no caller of the manager names it.
//! - No source of the client names the retired verbs, in the wire's spelling
//!   or the client's own: the trait's methods and both transports' call sites
//!   go with the routes that called them.
//!
//! The two checks are the criterion of the slice, and both are red today: the
//! bff's association routes still read the record, and the client still calls
//! the verbs.

use std::path::{Path, PathBuf};

/// The production sources that may name the record, repo-relative.
const RECORD_ALLOWED: [&str; 2] = [
    "crates/core/src/migrate_model.rs",
    "crates/manager/src/manager/service.rs",
];

/// The client: its trait and its two transports.
const CLIENT_FILES: [&str; 3] = [
    "crates/core/src/client.rs",
    "crates/core/src/client/dbus.rs",
    "crates/core/src/client/pipe.rs",
];

/// The retired verbs, as the wire spells them and as the client does. The
/// `As` forms carry the same name, so they are matched here too.
const RETIRED_VERBS: [&str; 4] = [
    "SetModelProfile",
    "SetServerProfile",
    "set_model_profile",
    "set_server_profile",
];

/// The repo root, as the other lint tests of this workspace find it.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The file's code: comments dropped, and nothing after its first
/// `#[cfg(test)]` line.
fn code(path: &Path) -> String {
    let text = std::fs::read_to_string(path).expect("source");
    let mut kept: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("#[cfg(test)]") {
            break;
        }
        let code = match line.find("//") {
            Some(i) => &line[..i],
            None => line,
        };
        kept.push(code);
    }
    kept.join("\n")
}

/// Every production source of every crate under `crates/`: a `src` tree with
/// the test files and test directories left out.
fn production_sources() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack: Vec<PathBuf> = Vec::new();
    let crates = root().join("crates");
    for crate_dir in std::fs::read_dir(&crates).expect("crates/") {
        let src = crate_dir.expect("a crate").path().join("src");
        if src.is_dir() {
            stack.push(src);
        }
    }
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                // A `tests` module's tree holds test code.
                if path.file_name().map(|n| n != "tests") == Some(true) {
                    stack.push(path);
                }
                continue;
            }
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            if name
                .as_deref()
                .is_some_and(|n| n.ends_with(".rs") && !n.ends_with("_tests.rs"))
            {
                found.push(path);
            }
        }
    }
    found
}

/// `path` repo-relative, with the repo root's separators.
fn shown(path: &Path) -> String {
    path.strip_prefix(root())
        .unwrap_or(path)
        .display()
        .to_string()
}

#[test]
fn no_production_code_names_the_assignment_record() {
    let named: Vec<String> = production_sources()
        .iter()
        .filter(|path| code(path).contains("assignments.ini"))
        .map(|path| shown(path))
        .filter(|name| !RECORD_ALLOWED.contains(&name.as_str()))
        .collect();
    assert!(
        named.is_empty(),
        "the assignment record is retired: its reader and its writers are gone, so \
         only the migration's read and backup and the manager's refusal of a write \
         name it. These name it: {named:?}"
    );
}

#[test]
fn the_client_names_no_retired_verb() {
    for file in CLIENT_FILES {
        let path = root().join(file);
        let text = code(&path);
        for verb in RETIRED_VERBS {
            assert!(
                !text.contains(verb),
                "{file} still names the retired verb {verb}: the association routes \
                 that called it are removed"
            );
        }
    }
}
