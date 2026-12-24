//! The `pai` executable as a user runs it. Every run gets its own data root
//! (`PRIVATE_AI_DATA_ROOT`, set on the child only, so no other test races it),
//! its own config home (`XDG_CONFIG_HOME`, so a start-at-login entry resolves
//! inside the temp tree) and a system bus that does not exist: nothing here
//! reaches the real tree, the real autostart directory or the real manager.
//! Only commands that read neither are run.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// `pai <args>` with `root` as the whole data tree, killed after a deadline.
fn pai(root: &Path, args: &[&str]) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pai"))
        .args(args)
        .env("PRIVATE_AI_DATA_ROOT", root)
        .env("XDG_CONFIG_HOME", root.join(".config"))
        .env(
            "DBUS_SYSTEM_BUS_ADDRESS",
            format!("unix:path={}", root.join("no-bus").display()),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn pai");
    let deadline = Instant::now() + Duration::from_secs(60);
    while child.try_wait().expect("try_wait").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("pai {}: still running after 60 s", args.join(" "));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().expect("pai output");
    Run {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// `--version` names the executable: `pai <framework version>`.
#[test]
fn version_names_pai() {
    let dir = tempfile::tempdir().expect("tempdir");
    let r = pai(dir.path(), &["--version"]);
    assert_eq!(r.code, Some(0), "stderr: {}", r.stderr);
    assert_eq!(r.stdout, format!("pai {}\n", env!("CARGO_PKG_VERSION")));
}

/// The start of the usage line: clap names the program by its file, `pai.exe`
/// on Windows.
fn usage() -> String {
    format!("Usage: pai{} ", std::env::consts::EXE_SUFFIX)
}

/// `--help` is `pai`'s: the configurator's commands, no `gui` command, and
/// no other name.
#[test]
fn help_lists_the_commands_and_no_gui() {
    let dir = tempfile::tempdir().expect("tempdir");
    let r = pai(dir.path(), &["--help"]);
    assert_eq!(r.code, Some(0), "stderr: {}", r.stderr);
    assert!(r.stdout.contains(&usage()), "{}", r.stdout);
    let commands: Vec<&str> = r
        .stdout
        .lines()
        .skip_while(|l| !l.starts_with("Commands:"))
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    assert_eq!(
        commands,
        [
            "server",
            "web",
            "model-profile",
            "instance-profile",
            "instance",
            "control",
            "bench",
            "config",
            "key",
            "gateway",
            "strata",
            "node",
            "help"
        ],
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("pai-config"), "{}", r.stdout);
    assert!(
        !r.stdout.contains("no args"),
        "no arguments is not the GUI any more: {}",
        r.stdout
    );
}

/// No arguments is not the GUI any more: clap's usage error, exit 2.
#[test]
fn no_arguments_is_a_usage_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let r = pai(dir.path(), &[]);
    assert_eq!(r.code, Some(2), "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains(&usage()), "{}", r.stderr);
}

/// The GUI's own arguments are pai-config's alone: `gui` and the HW
/// Monitor's hidden `sdk-devices` are unknown to `pai`.
#[test]
fn the_gui_arguments_are_not_pai_commands() {
    let dir = tempfile::tempdir().expect("tempdir");
    for args in [&["gui"][..], &["gui", "--minimized"], &["sdk-devices"]] {
        let r = pai(dir.path(), args);
        assert_eq!(r.code, Some(2), "pai {args:?}: {}", r.stderr);
        assert!(
            r.stderr
                .contains(&format!("unrecognized subcommand '{}'", args[0])),
            "pai {args:?}: {}",
            r.stderr
        );
    }
}

/// `preset` was this command's old name, renamed to `model-profile`: the old
/// name is gone, not a hidden alias, so it is clap's unknown-subcommand
/// error and the usage exit code, 2.
#[test]
fn the_retired_model_profile_command_is_unknown() {
    let dir = tempfile::tempdir().expect("tempdir");
    for args in [
        &["preset"][..],
        &["preset", "list"],
        &["preset", "enable", "Qwen3.8-27B"],
    ] {
        let r = pai(dir.path(), args);
        assert_eq!(
            r.code,
            Some(2),
            "pai {}: stdout {} stderr {}",
            args.join(" "),
            r.stdout,
            r.stderr
        );
        assert!(
            r.stderr.contains("unrecognized subcommand 'preset'"),
            "pai {}: {}",
            args.join(" "),
            r.stderr
        );
    }
}

/// `bench run`'s own help names the profile flag: `--model-profile`, with the
/// retired `--preset` gone from the usage and from the options list. The word
/// `preset` does stay in the help as the value of `--temp preset` (leave the
/// model profile's temperature alone), so the pin is the flag, not the word.
#[test]
fn bench_run_help_names_the_model_profile_flag() {
    let dir = tempfile::tempdir().expect("tempdir");
    let r = pai(dir.path(), &["bench", "run", "--help"]);
    assert_eq!(r.code, Some(0), "stderr: {}", r.stderr);
    assert!(r.stdout.contains("--model-profile"), "{}", r.stdout);
    assert!(
        !r.stdout.contains("--preset"),
        "the retired flag must not appear: {}",
        r.stdout
    );
}

/// The configurator no longer ships, so an autostart entry that starts it
/// starts nothing: every start of `pai` removes the entry naming it, and keeps
/// one naming `pai web`, which is this release's own shortcut. The entry is the
/// XDG autostart file, and `pai` resolves it in the run's own config home
/// (`XDG_CONFIG_HOME`, which `pai` sets on the child), never the real one.
#[cfg(target_os = "linux")]
#[test]
fn every_start_removes_a_stale_autostart_entry() {
    let dir = tempfile::tempdir().expect("tempdir");
    let autostart = dir.path().join(".config").join("autostart");
    std::fs::create_dir_all(&autostart).expect("autostart dir");
    let gui = "[Desktop Entry]\nType=Application\nName=Private AI Framework\n\
               Exec=\"/usr/bin/pai-config\" gui --minimized\n";
    let web = "[Desktop Entry]\nType=Application\nName=Private AI web UI\n\
               Exec=\"/usr/bin/pai\" web\n";
    std::fs::write(autostart.join("org.privateai.Config.desktop"), gui).expect("gui entry");
    std::fs::write(autostart.join("org.privateai.Web.desktop"), web).expect("web entry");
    let r = pai(dir.path(), &["--version"]);
    assert_eq!(r.code, Some(0), "stderr: {}", r.stderr);
    assert!(
        !autostart.join("org.privateai.Config.desktop").exists(),
        "the entry that starts the configurator goes: {}{}",
        r.stdout,
        r.stderr
    );
    assert_eq!(
        std::fs::read_to_string(autostart.join("org.privateai.Web.desktop"))
            .ok()
            .as_deref(),
        Some(web),
        "the entry naming `pai web` stays"
    );
}

/// `pai` moves a 2.4 config tree at start, before it parses (so even
/// `--version` does): under the redirect the old tree sits in the redirected
/// home, the new one is `<root>/private-ai/config`.
#[test]
fn pai_moves_the_old_tree_at_start() {
    let dir = tempfile::tempdir().expect("tempdir");
    // Windows had one tree, its config files under `config\`; Linux had two.
    let (old, old_config) = if cfg!(windows) {
        let old = dir.path().join(concat!("llama", ".cpp"));
        (old.clone(), old.join("config"))
    } else {
        let old = dir.path().join(".config").join(concat!("llama", ".cpp"));
        (old.clone(), old)
    };
    std::fs::create_dir_all(&old_config).expect("old tree");
    std::fs::write(
        old_config.join("settings.ini"),
        "[Settings]\nLogRotate = false\n",
    )
    .expect("w");
    let r = pai(dir.path(), &["--version"]);
    assert_eq!(r.code, Some(0), "stderr: {}", r.stderr);
    let new = dir
        .path()
        .join("private-ai")
        .join("config")
        .join("settings.ini");
    assert_eq!(
        std::fs::read_to_string(&new).ok().as_deref(),
        Some("[Settings]\nLogRotate = false\n"),
        "{} moved to {}",
        old.display(),
        new.display()
    );
    assert!(
        !old.exists(),
        "the old tree is removed once the new one is complete"
    );
}

/// `pai strata import` with a conf that does not exist fails before it reaches the manager, and says
/// which path it could not read. On Linux alone: elsewhere the command is refused.
#[cfg(target_os = "linux")]
#[test]
fn strata_import_of_a_missing_conf_fails_and_names_the_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("absent-strata.conf");
    let path = missing.display().to_string();
    let r = pai(dir.path(), &["strata", "import", &path]);
    assert_ne!(r.code, Some(0), "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert!(
        format!("{}{}", r.stdout, r.stderr).contains(&path),
        "stdout: {} stderr: {}",
        r.stdout,
        r.stderr
    );
}
