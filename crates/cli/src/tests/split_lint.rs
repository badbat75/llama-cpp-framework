//! `pai` carries the command line the configurator had, as its own console
//! executable: checked on the sources, by path (a binary root no test can
//! call). The GUI's own half of this split lint went with its crate (GR3).

use std::path::{Path, PathBuf};

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(crates().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The code lines of a source, `//` comments left out.
fn code(source: &str) -> String {
    source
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

/// `pai` is a console executable: no `windows_subsystem`, so a terminal gets
/// its output with no console attach (which the GUI binary no longer has
/// either).
#[test]
fn pai_is_a_console_executable() {
    let main = code(&read("cli/src/main.rs"));
    assert!(
        main.contains("fn main("),
        "crates/cli/src/main.rs has a main"
    );
    assert!(
        !main.contains("windows_subsystem"),
        "pai is a console executable: no windows_subsystem"
    );
    assert!(!main.contains("AttachConsole"), "no console attach in pai");
}

/// `pai` moves the 2.4 trees and login entry before anything reads them, as
/// the GUI does, and reads the CLI's strings file (`cli.toml`) whatever the
/// command.
#[test]
fn pai_migrates_before_it_parses_and_reads_the_cli_strings() {
    let main = code(&read("cli/src/main.rs"));
    let migrate = main
        .find("migration::run()")
        .expect("crates/cli/src/main.rs runs migration::run()");
    let parse = main
        .find("parse(")
        .expect("crates/cli/src/main.rs parses the command line");
    assert!(migrate < parse, "migrate before the command line is parsed");
    assert!(
        main.contains("Reader::Cli"),
        "pai reads strings/cli.toml: strings::set_reader(Reader::Cli)"
    );
    assert!(
        !main.contains("Reader::Gui"),
        "pai never reads the GUI's strings"
    );
}

/// GR7a (ARCHITECTURE.md, the GUI removal section): the MSI's graceful stop is a
/// plain stop. The verb that also closed a running GUI, the event that asked it
/// to close, the module that signalled it and the text it printed are all gone,
/// and `stop` alone stops the server (the manager's stop, pinned by
/// `manager_stop_stops_default_and_waits_until_it_is_gone` in
/// `crates/app/src/server_control_tests.rs`).
#[test]
fn stop_and_close_is_gone() {
    let verb = concat!("Stop", "And", "Close");
    let kebab = concat!("stop", "-and-", "close");
    let module = concat!("gui", "_close");
    let signal = concat!("signal", "_close");
    let text = concat!("server-stopped", "-gui-closed");

    let mut files = Vec::new();
    for c in ["app", "cli"] {
        rust_files(&crates().join(c).join("src"), &mut files);
    }
    files.push(crates().join("cli/tests/pai_binary.rs"));
    files.push(crates().join("core/strings/cli.toml"));
    let mut hits = Vec::new();
    if crates().join(format!("app/src/{module}.rs")).exists() {
        hits.push(format!("app/src/{module}.rs: the module"));
    }
    for file in files {
        let source = std::fs::read_to_string(&file).expect("read source");
        for needle in [verb, kebab, module, signal, text] {
            if source.contains(needle) {
                let rel = file
                    .strip_prefix(crates())
                    .unwrap_or(file.as_path())
                    .to_string_lossy()
                    .replace('\\', "/");
                hits.push(format!("{rel}: {needle}"));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "GR7a: the GUI's close is gone with the GUI:\n  {}",
        hits.join("\n  ")
    );
}

/// A command a message tells the user to run is a `pai` command now: no text
/// of either strings file names the retired GUI's command.
#[test]
fn the_strings_name_pai_for_commands() {
    let gui = concat!("pai", "-config");
    let mut hits = Vec::new();
    {
        let file = "cli.toml";
        let text = read(&format!("core/strings/{file}"));
        for (n, line) in text.lines().enumerate() {
            for cmd in [
                "server",
                "model-profile",
                "preset",
                "control",
                "bench",
                "config",
            ] {
                if line.contains(&format!("{gui} {cmd}")) {
                    hits.push(format!("{file}:{}: {line}", n + 1));
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "say `pai <command>`:\n  {}",
        hits.join("\n  ")
    );
}

/// The command is `pai model-profile` now, the old `pai preset` is gone: no
/// text of either strings file tells the user to run the retired name.
#[test]
fn the_strings_never_name_the_retired_command() {
    let mut hits = Vec::new();
    {
        let file = "cli.toml";
        let text = read(&format!("core/strings/{file}"));
        for (n, line) in text.lines().enumerate() {
            if line.contains("pai preset") {
                hits.push(format!("{file}:{}: {line}", n + 1));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "the command is `pai model-profile`:\n  {}",
        hits.join("\n  ")
    );
}
