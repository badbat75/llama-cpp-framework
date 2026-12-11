//! AU5 guard (review of aacf82ff): the bench database path is read in two
//! places only, `bench/db.rs` (`work_path`, `run_path`) and `settings.rs`
//! (`Settings::bench_db_path`, the definition). Any other caller of
//! `bench_db_path(` in `pai-app` or `pai-cli` could write an unattended run
//! into settings.ini's `BenchDb` behind `bench run --db`, so a new caller
//! fails this scan and is moved behind `work_path` or `run_path` instead.
//!
//! A scan of the text: `//` comments are dropped first, so a comment naming
//! the function does not count as a call. This file is left out of the scan
//! because it names the function in its own fixtures.

use std::path::{Path, PathBuf};

/// The needle: a call or a definition of the function, method or free.
const NEEDLE: &str = "bench_db_path(";

/// The files allowed to name it, relative to `crates` with `/` separators.
const ALLOWED: [&str; 2] = ["app/src/bench/db.rs", "app/src/settings.rs"];

/// The file that holds these fixtures, excluded from the scan.
const SELF_FILE: &str = "app/src/tests/au5g_lint.rs";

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

/// The `<file>:<line>` of every line of `files` that calls the needle, outside
/// the allowed files and outside `//` comments. `files` pairs a path relative
/// to `crates` with its text.
fn offenders(files: &[(&str, &str)]) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in files {
        if ALLOWED.contains(path) || *path == SELF_FILE {
            continue;
        }
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains(NEEDLE) {
                found.push(format!("{path}:{}", i + 1));
            }
        }
    }
    found
}

/// Every production-tree `.rs` of `pai-app` and `pai-cli`, paired with its
/// text and named relative to `crates`.
fn sources() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crates dir above crates/app");
    let mut out = Vec::new();
    for krate in ["app", "cli"] {
        let src = crates.join(krate).join("src");
        let mut files = Vec::new();
        rust_files(&src, &mut files);
        for path in files {
            let rel = path
                .strip_prefix(crates)
                .expect("a file under crates")
                .to_string_lossy()
                .replace('\\', "/");
            let text = std::fs::read_to_string(&path).expect("a source file");
            out.push((rel, text));
        }
    }
    out
}

#[test]
fn au5g_only_the_bench_db_and_settings_read_bench_db_path() {
    let files = sources();
    let pairs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let found = offenders(&pairs);
    assert!(
        found.is_empty(),
        "bench_db_path( is called outside bench/db.rs and settings.rs, \
         so a run could land in BenchDb past `bench run --db`:\n  {}",
        found.join("\n  ")
    );
}

#[test]
fn au5g_the_scan_flags_a_call_outside_the_two_files_and_no_other() {
    let found = offenders(&[
        ("app/src/bench/sweep.rs", "let p = cfg.bench_db_path();\n"),
        ("app/src/bench/db.rs", "    cfg.bench_db_path()\n"),
        ("app/src/settings.rs", "pub fn bench_db_path(&self) {}\n"),
        ("cli/src/cli.rs", "// bench_db_path(\nlet x = 1;\n"),
        ("cli/src/run.rs", "let q = s.bench_db_path(); // note\n"),
    ]);
    assert_eq!(
        found,
        vec![
            "app/src/bench/sweep.rs:1".to_string(),
            "cli/src/run.rs:1".to_string(),
        ],
    );
}
