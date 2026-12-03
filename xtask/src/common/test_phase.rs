//! `xtask test`: the full suite the user runs on main before installing
//! (BD4): the workspace's cargo tests in the debug profile, then the web
//! UI's npm steps in `fe/`. It stops at the first failing step.

use crate::common::ui;
use crate::common::util::{self, cmd, run as run_cmd};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The cargo arguments of the suite's first step.
const TEST_CARGO_ARGS: &[&str] = &["test", "--workspace"];

/// The npm arguments of the web UI steps, run in `fe/`, in order.
const TEST_FE_STEPS: &[&[&str]] = &[&["ci"], &["test"]];

/// One step of the suite: a program, its arguments, its working directory
/// and the environment set on its own Command (BD4 review F1).
#[derive(Debug)]
pub struct Step {
    /// The program to run.
    pub program: PathBuf,
    /// Its arguments.
    pub args: Vec<String>,
    /// The working directory.
    pub cwd: PathBuf,
    /// Environment variables set on the child's own Command, never
    /// process-wide (BD4 review F1).
    pub env: Vec<(String, String)>,
}

/// The suite's steps in order: the cargo workspace test run in the repo,
/// then the web UI's npm steps in `fe/`. Pure: every path arrives through
/// the arguments, nothing is read from the environment or the disk. Cargo
/// carries the target dir and the clone dir in the step's own env, on its
/// Command.
pub fn steps(
    cargo: &Path,
    npm: &Path,
    repo: &Path,
    target: &Path,
    llama_cpp_dir: &Path,
) -> Vec<Step> {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let fe = repo.join("fe");
    vec![
        Step {
            program: cargo.to_path_buf(),
            args: args(TEST_CARGO_ARGS),
            cwd: repo.to_path_buf(),
            env: vec![
                ("CARGO_TARGET_DIR".to_string(), target.display().to_string()),
                (
                    "PRIVATE_AI_LLAMA_CPP_DIR".to_string(),
                    llama_cpp_dir.display().to_string(),
                ),
            ],
        },
        Step {
            program: npm.to_path_buf(),
            args: args(TEST_FE_STEPS[0]),
            cwd: fe.clone(),
            env: Vec::new(),
        },
        Step {
            program: npm.to_path_buf(),
            args: args(TEST_FE_STEPS[1]),
            cwd: fe,
            env: Vec::new(),
        },
    ]
}

/// Windows: `cargo test` links only with the generated `.cargo/config.toml`
/// that `xtask configure` writes, so the suite must fail early naming
/// `xtask configure` when that file is missing. Pure: the caller reads the
/// OS and the file.
pub fn cargo_config_guard(is_windows: bool, has_config: bool) -> Result<()> {
    if is_windows && !has_config {
        bail!("no .cargo/config.toml: run `xtask configure` first (cargo test links only with it)");
    }
    Ok(())
}

/// The Command of a step: its program, arguments and working directory, with
/// its env set on this child alone, never on the process (BD4 review F1).
fn command(step: &Step) -> Command {
    let mut c = cmd(&step.program);
    c.current_dir(&step.cwd).args(&step.args);
    for (key, value) in &step.env {
        c.env(key, value);
    }
    c
}

/// The clone the build phase compiles from: the `llama_cpp_dir` the recorded
/// config names (`linux/mod.rs`, `windows/mod.rs`, `macos/build_llama.rs`),
/// else `<build root>/llama.cpp`, where configure puts it. A config that cannot
/// be read is no answer, as `util`'s build root reads it.
fn llama_cpp_dir() -> PathBuf {
    // A blank recorded value is no answer either.
    let recorded = recorded_llama_cpp_dir();
    if recorded.is_empty() {
        util::build_root().join("llama.cpp")
    } else {
        PathBuf::from(recorded)
    }
}

/// The `llama_cpp_dir` of this OS's recorded config, blank when there is none.
fn recorded_llama_cpp_dir() -> String {
    #[cfg(target_os = "linux")]
    if let Some(c) = crate::linux::config::load_optional().ok().flatten() {
        return c.llama_cpp_dir;
    }
    #[cfg(windows)]
    if let Some(c) = crate::windows::WinConfig::load_optional().ok().flatten() {
        return c.llama_cpp_dir;
    }
    #[cfg(target_os = "macos")]
    if let Some(c) = crate::macos::config::load_optional().ok().flatten() {
        return c.llama_cpp_dir;
    }
    String::new()
}

/// Runs the suite: cargo, then the web UI's steps in `fe/`.
pub fn run() -> Result<()> {
    let repo = util::repo_root();

    // Windows links cargo's tests only with the generated .cargo\config.toml,
    // so the suite asks for it before running anything.
    cargo_config_guard(
        cfg!(windows),
        repo.join(".cargo").join("config.toml").is_file(),
    )?;

    // The suite's binaries sit under the build root, where `xtask build`
    // puts them (BD1): an exported CARGO_TARGET_DIR is never read, and the
    // target dir reaches cargo on its own Command, so the run cannot land in
    // another OS's tree. The debug profile: no `--release` (AGENTS.md
    // "Commands").
    let target = util::resolve_cargo_target_dir(&util::build_root());

    // The cargo that runs xtask (cargo run sets CARGO), else PATH, else
    // where rustup installs it: only a NEW login shell has ~/.cargo/bin on
    // PATH (configurator.rs's build).
    let home_cargo = util::home()
        .join(".cargo")
        .join("bin")
        .join(if cfg!(windows) { "cargo.exe" } else { "cargo" });
    let cargo = std::env::var_os("CARGO")
        .map(PathBuf::from)
        .or_else(|| util::which("cargo"))
        .or_else(|| util::is_executable(&home_cargo).then_some(home_cargo))
        .context("cargo not found: the suite is a cargo test run")?;

    // The web UI's steps, in `fe/` with the PATH's npm (npm.cmd on Windows),
    // as `xtask build`'s steps do.
    let npm = util::which("npm").context("npm not found: node + npm test the web UI in fe/")?;
    // The clone the build phase compiles from, the recorded one.
    let steps = steps(&cargo, &npm, &repo, &target, &llama_cpp_dir());

    ui::head("Testing the cargo workspace...");
    let mut c = command(&steps[0]);
    run_cmd(&mut c)?;

    ui::head("Testing the web UI (fe/)...");
    for step in &steps[1..] {
        let mut c = command(step);
        run_cmd(&mut c)?;
    }

    ui::ok("The full suite passed.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{cargo_config_guard, steps, Step};
    use crate::common::util::{resolve_build_root, resolve_cargo_target_dir, OS_DIR};
    use std::path::{Path, PathBuf};

    /// This file's code without its tests, which spell the names they look
    /// for (the pattern in common/configurator.rs's tests).
    fn production() -> String {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/common/test_phase.rs"),
        )
        .unwrap();
        text.split("#[cfg(test)]\nmod tests")
            .next()
            .unwrap()
            .to_string()
    }

    /// The body of `pub fn run`, up to the line closing it.
    fn run_body() -> String {
        production()
            .split("pub fn run(")
            .nth(1)
            .expect("no pub fn run in common/test_phase.rs")
            .split("\n}")
            .next()
            .unwrap()
            .to_string()
    }

    // The pins below read `steps()` directly (BD4 review F3, which retired
    // the source-text greps of run's body: the commands, their order, the
    // cwd and the env are asserted as data).

    /// Every step of the suite, built from fixed paths so the pins are pure.
    fn steps_at(target: &Path, llama_cpp_dir: &Path) -> Vec<Step> {
        steps(
            Path::new("/bin/cargo"),
            Path::new("/bin/npm"),
            Path::new("/repo"),
            target,
            llama_cpp_dir,
        )
    }

    fn target_dir() -> PathBuf {
        resolve_cargo_target_dir(&resolve_build_root(Path::new("/repo"), ""))
    }

    /// The clone under the default root (`build/<os>/llama.cpp`), as the
    /// build phase's configure records it.
    fn llama_dir() -> PathBuf {
        resolve_build_root(Path::new("/repo"), "").join("llama.cpp")
    }

    /// The suite's first step is the whole workspace, in the repo, in the
    /// debug profile: `--release` never appears (the user's rule, AGENTS.md
    /// "Commands").
    #[test]
    fn bd4_the_cargo_step_is_a_workspace_test_run() {
        let st = steps_at(&target_dir(), &llama_dir());
        assert_eq!(st[0].program, PathBuf::from("/bin/cargo"));
        assert_eq!(st[0].cwd, PathBuf::from("/repo"));
        assert_eq!(st[0].args, ["test", "--workspace"]);
        assert!(
            !st[0].args.contains(&"--release".to_string()),
            "the suite runs --release: {:?}",
            st[0].args
        );
    }

    /// The web UI's steps, in order: a clean install from the committed
    /// lock (`npm ci`), then the test run (`npm test`).
    #[test]
    fn bd4_the_web_ui_steps_are_npm_ci_then_npm_test() {
        let st = steps_at(&target_dir(), &llama_dir());
        assert_eq!(st[1].program, PathBuf::from("/bin/npm"));
        assert_eq!(st[1].args, ["ci"]);
        assert_eq!(st[2].program, PathBuf::from("/bin/npm"));
        assert_eq!(st[2].args, ["test"]);
    }

    /// Cargo runs before the web UI: the step list carries the cargo step
    /// first, the npm steps after it.
    #[test]
    fn bd4_the_cargo_step_runs_before_the_web_ui_steps() {
        let st = steps_at(&target_dir(), &llama_dir());
        let programs: Vec<PathBuf> = st.iter().map(|s| s.program.clone()).collect();
        assert_eq!(
            programs,
            [
                PathBuf::from("/bin/cargo"),
                PathBuf::from("/bin/npm"),
                PathBuf::from("/bin/npm"),
            ]
        );
    }

    /// The web UI's npm steps run in `fe/`, as `xtask build`'s do.
    #[test]
    fn bd4_the_web_ui_steps_run_in_fe() {
        let st = steps_at(&target_dir(), &llama_dir());
        assert_eq!(st[0].cwd, PathBuf::from("/repo"));
        assert_eq!(st[1].cwd, PathBuf::from("/repo").join("fe"));
        assert_eq!(st[2].cwd, PathBuf::from("/repo").join("fe"));
    }

    /// Cargo gets the build root's target dir through the step's own env,
    /// set on its Command, never process-wide, and never read from the
    /// environment (BD4 review F1).
    #[test]
    fn bd4_cargo_gets_the_target_dir_under_the_build_root() {
        let prod = production();
        assert!(
            !prod.contains("set_var"),
            "the phase sets a process-wide environment variable (BD4 review F1): {prod}"
        );
        for read in ["var_os(\"CARGO_TARGET_DIR\")", "var(\"CARGO_TARGET_DIR\")"] {
            assert!(
                !prod.contains(read),
                "the phase reads an exported CARGO_TARGET_DIR: {prod}"
            );
        }
        let target = target_dir();
        let st = steps_at(&target, &llama_dir());
        assert_eq!(
            st[0].env,
            vec![
                ("CARGO_TARGET_DIR".to_string(), target.display().to_string()),
                (
                    "PRIVATE_AI_LLAMA_CPP_DIR".to_string(),
                    llama_dir().display().to_string()
                ),
            ]
        );
        assert!(
            st[1].env.is_empty() && st[2].env.is_empty(),
            "the npm steps carry env: {:?} {:?}",
            st[1].env,
            st[2].env
        );
    }

    /// Windows runs cargo test only with the generated `.cargo/config.toml`,
    /// so the suite fails early naming `xtask configure` when it is missing;
    /// off Windows nothing is asked (BD4 review F2).
    #[test]
    fn bd4_windows_refuses_without_the_generated_cargo_config() {
        assert!(
            cargo_config_guard(false, false).is_ok(),
            "off Windows the suite asks for .cargo/config.toml"
        );
        assert!(
            cargo_config_guard(true, true).is_ok(),
            "Windows with the generated file is refused"
        );
        let missing = cargo_config_guard(true, false)
            .expect_err("Windows runs the suite without the generated .cargo/config.toml");
        let msg = missing.to_string();
        assert!(
            msg.contains("xtask configure"),
            "the refusal does not name xtask configure: {msg}"
        );
    }

    /// A configured root: the suite's target dir sits under it, exactly
    /// where the build's binaries are (the BD1 resolution, composed).
    #[test]
    fn bd4_a_configured_root_puts_the_test_target_under_it() {
        assert_eq!(
            resolve_cargo_target_dir(&resolve_build_root(Path::new("/repo"), "/fast/build")),
            Path::new("/fast/build").join("cargo-target")
        );
    }

    /// A recorded root moves the clone the cargo step builds against too:
    /// `PRIVATE_AI_LLAMA_CPP_DIR` names `<root>/llama.cpp`, as the build
    /// phase passes it (configurator.rs), on the cargo step's own env.
    #[test]
    fn bd4_the_cargo_step_points_at_the_clone_under_a_moved_root() {
        let root = resolve_build_root(Path::new("/repo"), "/fast/build");
        let llama = root.join("llama.cpp");
        let st = steps_at(&resolve_cargo_target_dir(&root), &llama);
        assert!(
            st[0].env.contains(&(
                "PRIVATE_AI_LLAMA_CPP_DIR".to_string(),
                llama.display().to_string()
            )),
            "the cargo step's env does not name the moved clone: {:?}",
            st[0].env
        );
    }

    /// The clone dir is set on the cargo step's Command, which overrides an
    /// exported value; the phase never reads it from the environment (ours
    /// wins, as in the build phase).
    #[test]
    fn bd4_the_clone_dir_is_never_read_from_the_environment() {
        let prod = production();
        for read in [
            "var_os(\"PRIVATE_AI_LLAMA_CPP_DIR\")",
            "var(\"PRIVATE_AI_LLAMA_CPP_DIR\")",
        ] {
            assert!(
                !prod.contains(read),
                "the phase reads an exported PRIVATE_AI_LLAMA_CPP_DIR: {prod}"
            );
        }
    }

    /// Nothing recorded: the repo's `build/<os>`, so the suite's target
    /// dir is `build/<os>/cargo-target`.
    #[test]
    fn bd4_a_default_root_puts_the_test_target_under_build_os() {
        assert_eq!(
            resolve_cargo_target_dir(&resolve_build_root(Path::new("/repo"), "")),
            Path::new("/repo")
                .join("build")
                .join(OS_DIR)
                .join("cargo-target")
        );
    }

    /// The phase stops at the first failing step: every step runs through
    /// `run_cmd` and propagates its failure with `?` (a non-zero exit is
    /// an Err from `util::run`); nothing swallows one.
    #[test]
    fn bd4_the_phase_stops_at_the_first_failing_step() {
        let body = run_body();
        let mut rest = body.as_str();
        let mut steps = 0;
        while let Some(i) = rest.find("run_cmd(") {
            let end = rest[i..].find(';').expect("end of the step's statement");
            let stmt = &rest[i..i + end];
            assert!(
                stmt.contains('?'),
                "a step's failure is not propagated: {stmt}"
            );
            steps += 1;
            rest = &rest[i + end..];
        }
        assert!(
            steps >= 2,
            "the phase runs its steps (cargo and the web UI's) through run_cmd: {steps}"
        );
        assert!(
            !body.contains("succeeds("),
            "a step swallows failure (util::succeeds): {body}"
        );
    }
}
