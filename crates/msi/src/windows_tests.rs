//! Tests of the starter on Windows, without an installer and without
//! elevation. The programs it starts are this test binary's own ignored
//! tests, the `role_*` ones; no variable is changed but in a child process.

use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
use windows_sys::Win32::Globalization::GetOEMCP;
use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;

use super::*;
use crate::INSTALL_FAILURE;

/// The longest a program of these tests may take.
const BOUND: Duration = Duration::from_secs(60);

/// The command line that runs one role of this binary, with extra arguments
/// (more test names, for the harness).
fn role(name: &str, extra: &str) -> String {
    let exe = std::env::current_exe().unwrap();
    format!(
        r#""{}" --exact windows::tests::{name} --ignored --nocapture {extra}"#,
        exe.display()
    )
}

fn cmd(rest: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap();
    format!(r#""{root}\System32\cmd.exe" /d /c {rest}"#)
}

/// `run` within the bound, with the lines it logged.
fn run_collect(command_line: String) -> (Result<u32, String>, Vec<String>) {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut lines = Vec::new();
        let result = run(&command_line, &mut |line| {
            lines.push(line.to_string());
            Ok(())
        });
        let _ = send.send((result, lines));
    });
    receive
        .recv_timeout(BOUND)
        .expect("the program ended within the bound")
}

/// What follows `prefix` in the lines that carry it: the harness writes on
/// the same stream.
fn after<'a>(lines: impl IntoIterator<Item = &'a str>, prefix: &str) -> Vec<String> {
    lines
        .into_iter()
        .filter_map(|line| line.split_once(prefix))
        .map(|(_, rest)| rest.to_string())
        .collect()
}

#[test]
#[ignore = "a program the other tests start"]
fn role_print_environment() {
    for (name, value) in std::env::vars() {
        println!("\nenv|{name}={value}");
    }
}

#[test]
#[ignore = "a program the other tests start"]
fn role_start_print_environment() {
    let result = run(&role("role_print_environment", ""), &mut |line| {
        println!("\nlog|{line}");
        Ok(())
    });
    println!("\nresult|{result:?}");
}

#[test]
#[ignore = "a program the other tests start"]
fn role_write_a_lot() {
    let line = [b'x'; 1023];
    for _ in 0..1024 {
        for stream in [
            &mut std::io::stdout() as &mut dyn Write,
            &mut std::io::stderr(),
        ] {
            stream.write_all(&line).unwrap();
            stream.write_all(b"\n").unwrap();
        }
    }
}

#[test]
#[ignore = "a program the other tests start"]
fn role_write_other_alphabets() {
    let mut out = std::io::stdout();
    out.write_all("\nutf|caffè\n".as_bytes()).unwrap();
    out.write_all(b"raw|caff\x8a\xff\n").unwrap();
    out.write_all(b"end|here\n").unwrap();
}

#[test]
#[ignore = "a program the other tests start"]
fn role_print_folder_and_handle() {
    println!("\ncwd|{}", std::env::current_dir().unwrap().display());
    let handle: usize = std::env::args().next_back().unwrap().parse().unwrap();
    let mut path = [0u16; 1024];
    // SAFETY: the buffer and its length match; a handle that is not one is
    // answered with an error.
    let length =
        unsafe { GetFinalPathNameByHandleW(handle as _, path.as_mut_ptr(), path.len() as u32, 0) };
    let length = (length as usize).min(path.len());
    println!("\nhandle|{}", String::from_utf16_lossy(&path[..length]));
}

#[test]
fn dg7_the_program_gets_the_exact_list_whatever_the_starter_was_given() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "windows::tests::role_start_print_environment"])
        .args(["--ignored", "--nocapture"])
        .env("PAI_MSI_TEST_MARKER", "1")
        .env("SystemDrive", "Q:")
        .env("SystemTemp", r"Q:\temp")
        .env("TEMP", r"Q:\temp")
        .env("ProgramData", r"Q:\data")
        .env("ProgramFiles", r"Q:\programs")
        // Windows sets a new process' ProgramFiles from this one.
        .env("ProgramW6432", r"Q:\programs")
        .env("PSModulePath", r"Q:\modules")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(after(text.lines(), "result|"), ["Ok(0)"], "{text}");

    // This process' own variables are the machine's.
    let windows = std::env::var("SystemRoot").unwrap();
    let data = std::env::var("ProgramData").unwrap();
    let programs = std::env::var("ProgramFiles").unwrap();
    let temp = crate::temp_folder(&windows, |p| std::path::Path::new(p).is_dir());
    let expected: Vec<String> = crate::environment(&windows, &temp, &data, &programs)
        .unwrap()
        .iter()
        .map(|(name, value)| format!("{name}={value}").to_lowercase())
        .collect();
    let mut got: Vec<String> = after(text.lines(), "log|env|")
        .iter()
        .map(|line| line.to_lowercase())
        .collect();
    got.sort_by_key(|line| line.split('=').next().unwrap().to_string());
    assert!(!got.is_empty(), "{text}");
    assert_eq!(got, expected);
}

#[test]
fn dg7_the_exit_code_and_both_streams_come_back_line_by_line() {
    let (result, lines) = run_collect(cmd("echo one& echo two>&2& <nul set /p =last& exit 7"));
    assert_eq!(result, Ok(7));
    assert_eq!(lines, ["one", "two", "last"]);
}

#[test]
fn dg7_a_program_that_writes_a_lot_on_both_streams_ends() {
    let (result, lines) = run_collect(role("role_write_a_lot", ""));
    assert_eq!(result, Ok(0));
    let written: usize = lines.iter().map(|l| l.matches('x').count()).sum();
    assert!(written >= 2 * 1024 * 1023, "{written}");
}

#[test]
fn dg7_a_line_is_utf_8_else_in_the_code_page() {
    assert_eq!(decode("caffè".as_bytes(), 850), "caffè");
    assert_eq!(decode(b"caff\x8a", 850), "caffè");
    assert_eq!(decode(b"", 850), "");
}

#[test]
fn dg7_a_line_outside_ascii_reaches_the_log_in_the_oem_code_page() {
    let (result, lines) = run_collect(role("role_write_other_alphabets", ""));
    assert_eq!(result, Ok(0));
    let lines = || lines.iter().map(String::as_str);
    // SAFETY: it takes nothing and answers a number.
    let oem = unsafe { GetOEMCP() };
    assert_eq!(after(lines(), "utf|"), ["caffè"]);
    assert_eq!(after(lines(), "raw|"), [decode(b"caff\x8a\xff", oem)]);
    assert_eq!(after(lines(), "end|"), ["here"]);
}

#[test]
fn dg7_a_line_over_the_limit_is_logged_in_pieces() {
    let text = format!(
        "{}\n{}\nend\n",
        "x".repeat(2 * LINE_LIMIT + 1),
        "y".repeat(LINE_LIMIT)
    );
    let mut lines = Vec::new();
    log_lines(text.as_bytes(), &mut |line| {
        lines.push((line.chars().next(), line.len()));
        Ok(())
    });
    assert_eq!(
        lines,
        [
            (Some('x'), LINE_LIMIT),
            (Some('x'), LINE_LIMIT),
            (Some('x'), 1),
            (Some('y'), LINE_LIMIT),
            (Some('e'), 3),
        ]
    );
}

#[test]
fn dg7_windows_powershell_finds_the_machines_module_folders_alone() {
    let root = std::env::var("SystemRoot").unwrap();
    let programs = std::env::var("ProgramFiles").unwrap();
    let (result, lines) = run_collect(format!(
        r#""{root}\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command $env:PSModulePath"#
    ));
    assert_eq!(result, Ok(0), "{lines:?}");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let mut got: Vec<String> = lines[0].split(';').map(str::to_lowercase).collect();
    got.sort();
    let mut expected = [
        format!(r"{programs}\WindowsPowerShell\Modules").to_lowercase(),
        format!(r"{root}\System32\WindowsPowerShell\v1.0\Modules").to_lowercase(),
    ];
    expected.sort();
    assert_eq!(got, expected);
}

#[test]
fn dg7_the_program_runs_in_the_system_folder_and_inherits_no_other_handle() {
    let file = tempfile::Builder::new()
        .prefix("pai-msi-handle")
        .tempfile()
        .unwrap();
    let handle = file.as_file().as_raw_handle();
    // SAFETY: the handle is the open file's.
    let set = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    assert_ne!(set, 0);
    let (result, lines) = run_collect(role(
        "role_print_folder_and_handle",
        &(handle as usize).to_string(),
    ));
    assert_eq!(result, Ok(0), "{lines:?}");
    let lines = || lines.iter().map(String::as_str);
    let system = format!(r"{}\System32", std::env::var("SystemRoot").unwrap());
    let folder = after(lines(), "cwd|");
    assert_eq!(folder.len(), 1);
    assert!(folder[0].eq_ignore_ascii_case(&system), "{folder:?}");
    let seen = after(lines(), "handle|");
    assert_eq!(seen.len(), 1);
    assert!(!seen[0].contains("pai-msi-handle"), "{seen:?}");
}

#[test]
fn dg7_a_program_that_does_not_start_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let missing = format!(r#""{}\none.exe""#, folder.path().display());
    let unquoted = cmd("exit 0").replace('"', "");
    for command_line in [
        missing.as_str(),
        unquoted.as_str(),
        r#""cmd.exe" /c exit"#,
        "",
    ] {
        let (result, _) = run_collect(command_line.to_string());
        assert!(result.is_err(), "{command_line:?}: {result:?}");
    }
}

#[test]
fn dg7_the_action_answers_zero_or_install_failure_and_says_why() {
    let mut lines = Vec::new();
    let mut log = |line: &str| {
        lines.push(line.to_string());
        Ok(())
    };
    assert_eq!(run_action(&cmd("exit 0"), &mut log), 0);
    assert_eq!(run_action(&cmd("exit 3"), &mut log), INSTALL_FAILURE);
    lines.clear();
    let mut log = |line: &str| {
        lines.push(line.to_string());
        Ok(())
    };
    assert_eq!(run_action("cmd.exe /c exit", &mut log), INSTALL_FAILURE);
    assert_eq!(lines.len(), 1, "{lines:?}");
}

#[test]
fn dg7_a_log_that_cannot_be_written_changes_no_answer() {
    let mut calls = 0;
    let mut log = |_: &str| {
        calls += 1;
        Err("no log".to_string())
    };
    assert_eq!(run(&cmd("echo one& echo two& exit 7"), &mut log), Ok(7));
    assert_eq!(run_action(&cmd("echo one"), &mut log), 0);
    assert_eq!(calls, 3);
}

#[test]
fn dg7_the_entry_point_without_an_installer_is_a_failed_action() {
    assert_eq!(RunClean(0), INSTALL_FAILURE);
}
