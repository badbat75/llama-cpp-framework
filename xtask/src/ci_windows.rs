//! The Windows installer workflow (`.github/workflows/installers-windows.yml`)
//! and the prerequisites script's `-Minimal` switch it runs, pinned as text:
//! a workflow runs only on GitHub, so what it must keep doing is checked here.
//! It builds the CI-only minimal llama.cpp (`xtask configure --minimal`),
//! packages both MSIs, installs them on the runner, runs the automatable
//! steps of the installer test plan (`installer/AGENTS.md`), uninstalls, and
//! uploads the MSIs and the msiexec logs. Started by hand only: every run
//! needs the user's go-ahead.

use std::path::{Path, PathBuf};

const WORKFLOW: &str = ".github/workflows/installers-windows.yml";
const PREREQ: &str = "scripts/00-install-prerequisites.ps1";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the repo root")
        .to_path_buf()
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The workflow's lines without comment lines (YAML's and PowerShell's `#`),
/// so a comment naming a trigger or a secret does not count.
fn code_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect()
}

fn workflow() -> String {
    code_lines(&read(WORKFLOW)).join("\n")
}

/// The keys directly under a top-level key (`on:`, `permissions:`), as the
/// trimmed lines of its indented block; an inline value (`on: x`, `on: [x]`)
/// is returned as its one line.
fn top_level_block(text: &str, key: &str) -> Vec<String> {
    let head = format!("{key}:");
    let lines = code_lines(text);
    let start = lines
        .iter()
        .position(|l| l.starts_with(&head))
        .unwrap_or_else(|| panic!("{WORKFLOW}: no top-level `{key}:`"));
    let inline = lines[start][head.len()..].trim();
    if !inline.is_empty() {
        return vec![inline.to_string()];
    }
    lines[start + 1..]
        .iter()
        .take_while(|l| l.is_empty() || l.starts_with(' '))
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string())
        .collect()
}

/// Byte offset of the first `needle` at or after `from`, panicking with what
/// was looked for: the order checks read as "A, then B".
fn after(text: &str, from: usize, needle: &str, what: &str) -> usize {
    text[from..]
        .find(needle)
        .map(|i| from + i)
        .unwrap_or_else(|| panic!("{WORKFLOW}: {what} (`{needle}`) missing or out of order"))
}

/// Offsets (from `from`) of an msiexec switch such as `/x` or `/f`: the
/// switch after a space, a quote or a comma, followed by a space, a quote or
/// (for `/f`) its lowercase repair letters (`/fa`, `/famus`).
fn switches(text: &str, from: usize, switch: &str) -> Vec<usize> {
    text[from..]
        .match_indices(switch)
        .map(|(i, _)| from + i)
        .filter(|&i| {
            let before = text[..i].chars().next_back();
            let next = text[i + switch.len()..].chars().next();
            matches!(before, Some(' ' | '"' | '\'' | ','))
                && next.is_some_and(|c| {
                    matches!(c, ' ' | '"' | '\'' | ',')
                        || (switch == "/f" && c.is_ascii_lowercase())
                })
        })
        .collect()
}

/// Started by hand only: `workflow_dispatch` and no automatic trigger, so a
/// push, a pull request or a schedule never spends a runner on it.
#[test]
fn installers_windows_is_started_by_hand_only() {
    let on = top_level_block(&read(WORKFLOW), "on");
    let keys: Vec<String> = on
        .iter()
        .filter(|l| !l.starts_with('-'))
        .map(|l| {
            l.trim_matches(|c| c == '[' || c == ']')
                .split(':')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string()
        })
        .collect();
    // The direct children only: `workflow_dispatch:` may carry inputs below
    // it, more deeply indented, which the first line alone stands for.
    assert_eq!(
        keys.first().map(String::as_str),
        Some("workflow_dispatch"),
        "on: {on:?}"
    );
    for trigger in [
        "push",
        "pull_request",
        "pull_request_target",
        "schedule",
        "workflow_run",
        "repository_dispatch",
        "release",
    ] {
        assert!(
            !on.iter().any(|l| l.starts_with(&format!("{trigger}:"))
                || l.trim_matches(|c| c == '[' || c == ']')
                    .split(',')
                    .any(|t| t.trim() == trigger)),
            "on: has the automatic trigger `{trigger}`: {on:?}"
        );
    }
}

/// Read-only token: the job builds and installs on its own runner and
/// writes nothing to the repository.
#[test]
fn installers_windows_token_reads_contents_only() {
    let perms = top_level_block(&read(WORKFLOW), "permissions");
    assert_eq!(perms, vec!["contents: read".to_string()], "permissions:");
    let text = workflow();
    assert!(
        !text.contains(": write") && !text.contains("write-all"),
        "a permission grants write somewhere in the workflow"
    );
}

/// No secret reaches the job: a public repository's workflow needs none to
/// build and install, and none can leak into an uploaded log.
#[test]
fn installers_windows_uses_no_secrets() {
    let text = workflow();
    for needle in ["secrets.", "secrets[", "github.token", "GITHUB_TOKEN"] {
        assert!(!text.contains(needle), "the workflow uses `{needle}`");
    }
}

/// Every job runs on the pinned Windows Server 2025 image, never a moving
/// `windows-latest`.
#[test]
fn installers_windows_runs_on_windows_2025() {
    let text = workflow();
    let runs_on: Vec<&str> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("runs-on:"))
        .map(str::trim)
        .collect();
    assert!(!runs_on.is_empty(), "no runs-on:");
    for r in &runs_on {
        assert_eq!(*r, "windows-2025", "runs-on: {r}");
    }
}

/// The prerequisites script with `-Minimal`, then the cargo phases in order:
/// configure with `--minimal` (no GPU SDK: the runner has none), build both
/// products, package both MSIs, install them.
#[test]
fn installers_windows_runs_the_minimal_phases_in_order() {
    let text = workflow();
    let prereq = text
        .find("00-install-prerequisites.ps1")
        .expect("the workflow runs scripts/00-install-prerequisites.ps1");
    let prereq_line = text[prereq..].lines().next().unwrap_or_default();
    assert!(
        prereq_line.contains("-Minimal"),
        "the prerequisites script runs without -Minimal: {prereq_line}"
    );
    let configure = after(&text, prereq, "xtask -- configure", "xtask configure");
    let configure_line = text[configure..].lines().next().unwrap_or_default();
    assert!(
        configure_line.contains("--minimal"),
        "xtask configure runs without --minimal: {configure_line}"
    );
    let build = after(&text, configure, "xtask -- build", "xtask build");
    let package = after(&text, build, "xtask -- package", "xtask package");
    after(&text, package, "xtask -- install", "xtask install");
    // Both products, the default: a product argument would leave one MSI out.
    for (at, phase) in [(build, "build"), (package, "package")] {
        let line = text[at..].lines().next().unwrap_or_default();
        assert!(
            !line.contains(" llama") && !line.contains(" framework"),
            "xtask {phase} names one product: {line}"
        );
    }
}

/// WiX v7 builds nothing until its EULA is accepted once per user, and the
/// prerequisites script never accepts it on anyone's behalf: the workflow
/// does, explicitly, before the package phase.
#[test]
fn installers_windows_accepts_the_wix_eula_before_packaging() {
    let text = workflow();
    let eula = after(&text, 0, "wix eula accept wix7", "the WiX EULA acceptance");
    after(
        &text,
        eula,
        "xtask -- package",
        "xtask package after the EULA",
    );
}

/// Test plan step 2, before anything is installed: the framework alone is
/// refused with exit code 1603, the launch condition on llama.cpp.
#[test]
fn installers_windows_checks_the_framework_alone_is_refused() {
    let text = workflow();
    let package = after(&text, 0, "xtask -- package", "xtask package");
    let install = after(&text, package, "xtask -- install", "xtask install");
    let between = &text[package..install];
    assert!(
        between.contains("msiexec") && between.contains("1603"),
        "no framework-alone install expecting exit 1603 between package and install"
    );
}

/// Test plan step 2 asks for "the message in the log" and nothing changed:
/// exit 1603 alone is any fatal error (a broken package too), so the refusal
/// is proven by the launch condition's message in the verbose log, and no
/// `%ProgramFiles%\private-ai` or `%ProgramData%\private-ai` is left.
#[test]
fn installers_windows_framework_alone_shows_the_launch_message_and_leaves_no_folder() {
    let text = workflow();
    let package = after(&text, 0, "xtask -- package", "xtask package");
    let install = after(&text, package, "xtask -- install", "xtask install");
    let between = &text[package..install];
    for needle in [
        "must be installed first",
        r"ProgramFiles\private-ai",
        r"ProgramData\private-ai",
    ] {
        assert!(
            between.contains(needle),
            "the framework-alone check does not look for `{needle}`"
        );
    }
}

/// After the install, from the installed folders (each product's
/// `InstallDir` in its HKLM key): `pai.exe --version` and
/// `llama-server.exe --version` run, both services run, the engine's
/// defaults are in `%ProgramData%\llama.cpp\config`, and the web service
/// answers on its default address.
#[test]
fn installers_windows_checks_the_installed_products() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let rest = &text[install..];
    for needle in [
        r"Software\private-ai",
        r"Software\llama.cpp",
        "InstallDir",
        "pai.exe",
        "llama-server.exe",
        "--version",
        "private-ai-manager",
        "private-ai-bff",
        r"NT SERVICE\private-ai-observer",
        "Running",
        "ProgramData",
        "Get-DefaultServerFile",
        "models.ini",
        "instance-profiles.ini",
        "instances.ini",
        "127.0.0.1:23601",
    ] {
        assert!(
            rest.contains(needle),
            "no check after the install names `{needle}`"
        );
    }
}

/// A repair of the installed products (`msiexec /f...`) after the checks and
/// before the uninstall, with the services running again after it.
#[test]
fn installers_windows_repairs_before_uninstalling() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let repair = *switches(&text, install, "/f")
        .first()
        .expect("no msiexec /f repair after the install");
    let uninstall = *switches(&text, repair, "/x")
        .first()
        .expect("no msiexec /x uninstall after the repair");
    assert!(
        text[repair..uninstall].contains("Running"),
        "the services are not checked running again after the repair"
    );
}

/// Test plan step 7: the engine's defaults are copied back only when missing.
/// The files exist before the repair, so seeing them after it proves nothing:
/// `models.ini` and the pair `instances.ini` with its pool
/// `instance-profiles.ini` are deleted before the repair (they must come
/// back: the record is missing, so the pair copies) and
/// `server@default.ini` changed (the change must stay).
#[test]
fn installers_windows_repair_restores_a_deleted_default_and_keeps_a_changed_one() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let repair = *switches(&text, install, "/f")
        .first()
        .expect("no msiexec /f repair after the install");
    let step_start = text[..repair].rfind("\n      - ").unwrap_or(install);
    let before_repair = &text[step_start..repair];
    for name in ["models.ini", "instances.ini", "instance-profiles.ini"] {
        assert!(
            before_repair.contains("Remove-Item") && before_repair.contains(name),
            "{name} is not deleted before the repair"
        );
    }
    assert!(
        ["Add-Content", "Set-Content", "Out-File"]
            .iter()
            .any(|w| before_repair.contains(w))
            && before_repair.contains("Get-DefaultServerFile"),
        "the server profile file of default (resolved through the record and the pool) \
         is not changed before the repair"
    );
    // The file changed is the file checked after the repair: the same variable.
    let changed = before_repair
        .lines()
        .find(|l| {
            ["Add-Content", "Set-Content", "Out-File"]
                .iter()
                .any(|w| l.contains(w))
        })
        .expect("the change line");
    let kept = text[repair..]
        .lines()
        .find(|l| l.contains("SimpleMatch $marker"))
        .expect("the repair's check of the change");
    let var = changed
        .split_whitespace()
        .find(|w| w.starts_with("$serverFile"))
        .expect("the change writes the resolved file");
    assert!(
        kept.contains(var),
        "the repair checks `{kept}`, not the file changed before it (`{var}`)"
    );
}

/// Test plan step 7: the first check after the install awaits the server profile
/// of the instance `default`: the manager says `Running` before its start has
/// re-keyed the files, so the check polls `Get-DefaultServerFile` for 30 s (15
/// tries, 2 s apart) and throws with the last value it read when none appears.
#[test]
fn installers_windows_checks_the_default_server_file_polls_thirty_seconds() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let rest = &text[install..];
    let call = rest
        .find("= Get-DefaultServerFile")
        .expect("no poll of Get-DefaultServerFile after the install");
    let loop_at = rest[..call]
        .rfind("foreach ($try in 1..15)")
        .expect("the file is read outside a bounded poll (15 tries)");
    let poll = &rest[loop_at..loop_at + rest[loop_at..].find("\n          }\n").unwrap_or(600)];
    assert!(
        poll.contains("Get-DefaultServerFile") && poll.contains("Start-Sleep -Seconds 2"),
        "the poll does not call Get-DefaultServerFile every 2 s: {poll}"
    );
    let throw = rest[loop_at..]
        .lines()
        .find(|l| l.contains("did not appear in 30 s"))
        .expect("no throw when the file does not appear in 30 s");
    assert!(
        throw.contains("throw") && throw.contains("$last"),
        "the throw does not name the last value read: {throw}"
    );
}

/// NB9e: the manager's first start on a fresh install writes the model profile record, and the
/// job waits for it (the manager says Running before its start has written the files).
#[test]
fn installers_windows_checks_the_model_profile_record_after_the_install() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let repair = after(
        &text,
        install,
        "msiexec.exe",
        "the first msiexec after the install",
    );
    let rest = &text[install..repair];
    let throw = rest
        .lines()
        .find(|l| l.contains("throw") && l.contains("model-profiles.ini"))
        .expect("no throw after the install when model-profiles.ini is missing");
    let path = "$env:ProgramData\\private-ai\\config\\model-profiles.ini";
    assert!(
        rest.contains(path),
        "the record is not looked for at {path}: {throw}"
    );
    let loop_at = rest[..rest.find(throw).expect("the line")]
        .rfind("foreach ($try in 1..15)")
        .expect("the record is read outside a bounded poll (15 tries)");
    assert!(
        rest[loop_at..].contains("Start-Sleep -Seconds 2"),
        "the poll does not wait 2 s"
    );
}

/// Test plan step 7, the MSI repair of ARCHITECTURE.md IP8 (IP8b, decided
/// 2026-11-29): a component's condition is judged at its first install only, so
/// a second repair of the engine with the record `instances.ini` standing and
/// only the pool `instance-profiles.ini` deleted RESTORES the pool, with the
/// default file's bytes, and leaves the record as it was (a hash before and
/// after). `migrate_model` closes the trap on a tree not migrated yet.
#[test]
fn installers_windows_repair_restores_the_pool_beside_a_record() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let repairs = switches(&text, install, "/f");
    assert!(
        repairs.len() >= 3,
        "the second repair of the engine is missing: {} /f after the install",
        repairs.len()
    );
    let second = *repairs.last().unwrap();
    let setup = &text[repairs[1]..second];
    assert!(
        setup.contains("Remove-Item") && setup.contains("instance-profiles.ini"),
        "the pool is not deleted before the second repair"
    );
    for line in setup.lines() {
        assert!(
            !(line.contains("Remove-Item") && line.contains("instances.ini")),
            "the second case deletes the record: {line}"
        );
    }
    let hashes = |t: &str, name: &str| {
        t.lines()
            .filter(|l| l.contains("Get-FileHash") && l.contains(name))
            .count()
    };
    assert!(
        hashes(setup, "instances.ini") >= 1,
        "the record's hash is not taken before the second repair"
    );
    assert!(
        hashes(setup, "instance-profiles.ini") >= 1 || setup.contains("defaults"),
        "the default bytes of the pool are not known before the second repair"
    );
    let uninstall = *switches(&text, second, "/x")
        .first()
        .expect("no msiexec /x after the second repair");
    let checks = &text[second..uninstall];
    assert!(
        checks.lines().any(|l| l.contains("Test-Path")
            && l.contains("instance-profiles.ini")
            && l.contains("-not")
            && l.contains("throw")),
        "nothing after the second repair throws when the pool did not come back"
    );
    assert!(
        hashes(checks, "instances.ini") >= 1 && hashes(checks, "instance-profiles.ini") >= 1,
        "the record's and the pool's bytes are not compared after the second repair"
    );
    assert!(
        !checks.contains("alone, beside the standing record"),
        "the old pair-rule check is still there"
    );
}

/// Test plan step 12: after the framework's uninstall the engine is still
/// installed (checked before the engine's own uninstall), and after both the
/// program folders under `%ProgramFiles%` are gone.
#[test]
fn installers_windows_checks_the_engine_survives_the_framework_and_the_folders_go() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let uninstalls = switches(&text, install, "/x");
    assert!(uninstalls.len() >= 2, "both products need an msiexec /x");
    let between = &text[uninstalls[0]..uninstalls[1]];
    assert!(
        between.contains(r"Software\llama.cpp"),
        "the engine is not checked still installed between the two uninstalls"
    );
    let left = &text[*uninstalls.last().unwrap()..];
    for needle in [r"ProgramFiles\private-ai", r"ProgramFiles\llama.cpp"] {
        assert!(
            left.contains(needle),
            "nothing after the last uninstall checks `{needle}` is gone"
        );
    }
}

/// Test plan step 12: the framework's machine tree is "still there with its
/// files" after a silent uninstall. Nothing writes into
/// `%ProgramData%\private-ai\config` on the runner, and Windows Installer
/// removes the empty folders it created, so a file is put there before the
/// first uninstall (a `bff.ini` with its `[Bff]` section, the file that
/// folder holds) and checked still there after the last.
#[test]
fn installers_windows_keeps_a_file_in_the_framework_config_across_the_uninstall() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let uninstalls = switches(&text, install, "/x");
    assert!(uninstalls.len() >= 2, "both products need an msiexec /x");
    let before = &text[install..uninstalls[0]];
    assert!(
        before.contains(r"private-ai\config") && before.contains("bff.ini"),
        "no bff.ini is put into ProgramData\\private-ai\\config before the first uninstall"
    );
    assert!(
        ["Set-Content", "Add-Content", "Out-File"]
            .iter()
            .any(|w| before.contains(w)),
        "bff.ini is not written before the first uninstall"
    );
    assert!(
        before.contains("[Bff]"),
        "the bff.ini written before the first uninstall has no [Bff] section"
    );
    let left = &text[*uninstalls.last().unwrap()..];
    assert!(
        left.contains("bff.ini") && left.contains("Test-Path"),
        "nothing after the last uninstall checks bff.ini is still there"
    );
}

/// Test plan step 12: the framework's own uninstall removes what it
/// installed, checked right after it and before the engine's uninstall, so
/// a leftover is pinned on the framework and not hidden by the engine's
/// removal: its two services, `HKLM\Software\private-ai` and
/// `%ProgramFiles%\private-ai`.
#[test]
fn installers_windows_checks_the_framework_is_gone_before_the_engine_uninstall() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let uninstalls = switches(&text, install, "/x");
    assert!(uninstalls.len() >= 2, "both products need an msiexec /x");
    let between = &text[uninstalls[0]..uninstalls[1]];
    for needle in [
        "private-ai-manager",
        "private-ai-bff",
        "private-ai-observer",
        r"Software\private-ai",
        r"ProgramFiles\private-ai",
    ] {
        assert!(
            between.contains(needle),
            "nothing between the framework's and the engine's uninstall checks `{needle}` is gone"
        );
    }
}

/// Both products uninstalled silently, then what is left is checked: the
/// framework's services and every instance service gone, the machine data
/// trees under `%ProgramData%` as the plan says.
#[test]
fn installers_windows_uninstalls_both_and_checks_what_is_left() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let uninstalls = switches(&text, install, "/x");
    assert!(
        uninstalls.len() >= 2,
        "{} msiexec /x after the install, both products need one",
        uninstalls.len()
    );
    for &x in &uninstalls {
        let line = text[x..].lines().next().unwrap_or_default();
        assert!(line.contains("/qn"), "uninstall not silent: {line}");
    }
    let left = &text[*uninstalls.last().unwrap()..];
    for needle in [
        "private-ai-manager",
        "private-ai-bff",
        "private-ai-observer",
        "llama.cpp_",
        "ProgramData",
    ] {
        assert!(
            left.contains(needle),
            "nothing after the last uninstall checks `{needle}`"
        );
    }
}

/// Every msiexec the workflow runs itself keeps a verbose log (`/l*v`),
/// which the artifact step uploads; xtask install writes its own.
#[test]
fn installers_windows_logs_every_msiexec() {
    let text = workflow();
    let calls: Vec<&str> = text
        .lines()
        .filter(|l| l.to_ascii_lowercase().contains("msiexec"))
        .collect();
    assert!(!calls.is_empty(), "the workflow runs no msiexec of its own");
    for l in calls {
        assert!(l.contains("/l*v"), "msiexec without /l*v: {l}");
    }
}

/// The steps of the job, each as its lines from its `      - ` entry to the
/// next one (or the end of `steps:`).
fn steps(text: &str) -> Vec<Vec<&str>> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    for l in text.lines() {
        if l.starts_with("      - ") {
            out.push(vec![l]);
        } else if let Some(step) = out.last_mut() {
            step.push(l);
        }
    }
    out
}

/// Every step that runs msiexec (install, repair, uninstall) or `xtask
/// install` has its own `timeout-minutes` of at most 30: a modal Windows
/// Installer dialog (error 1939's Retry/Cancel under /qb) waits for a click
/// forever, and without a step timeout it eats the whole job's 180 minutes.
#[test]
fn installers_windows_gives_every_msiexec_step_its_own_timeout() {
    let text = workflow();
    let installing: Vec<Vec<&str>> = steps(&text)
        .into_iter()
        .filter(|s| {
            s.iter().any(|l| {
                l.to_ascii_lowercase().contains("msiexec") || l.contains("xtask -- install")
            })
        })
        .collect();
    assert!(
        installing.len() >= 4,
        "expected the framework-alone, install, repair and uninstall steps, found {}",
        installing.len()
    );
    for s in installing {
        let minutes: Vec<u32> = s
            .iter()
            .filter_map(|l| l.strip_prefix("        timeout-minutes:"))
            .map(|v| {
                v.trim()
                    .parse()
                    .unwrap_or_else(|_| panic!("timeout-minutes `{v}` in `{}`", s[0].trim()))
            })
            .collect();
        assert_eq!(
            minutes.len(),
            1,
            "{WORKFLOW}: no timeout-minutes of its own on `{}`",
            s[0].trim()
        );
        assert!(
            (1..=30).contains(&minutes[0]),
            "{WORKFLOW}: timeout-minutes {} on `{}`",
            minutes[0],
            s[0].trim()
        );
    }
}

/// The MSIs and the logs (the workflow's own and xtask install's
/// `build\windows\msi-*.log`) are uploaded whether the job passed or failed.
#[test]
fn installers_windows_uploads_msis_and_logs_always() {
    let text = workflow();
    let at = after(&text, 0, "actions/upload-artifact@", "the artifact upload");
    // The step around the `uses:` line: from the `- ` that opens it to the
    // next step or the end.
    let open = text[..at].rfind("\n      - ").unwrap_or(0);
    let close = text[at..]
        .find("\n      - ")
        .map(|i| at + i)
        .unwrap_or(text.len());
    let step = &text[open..close];
    assert!(step.contains("if: always()"), "upload not always(): {step}");
    assert!(step.contains(".msi"), "upload takes no .msi: {step}");
    assert!(step.contains(".log"), "upload takes no .log: {step}");
    assert!(
        step.contains("msi-") || text.contains(r"build\windows") || text.contains("build/windows"),
        "xtask install's logs under build/windows are not uploaded: {step}"
    );
}

/// The runner's disk is the limit of a llama.cpp + Rust build: the free
/// space is printed, so a failed run shows whether it ran out.
#[test]
fn installers_windows_reports_free_disk_space() {
    let text = workflow();
    assert!(
        ["Get-PSDrive", "Get-Volume", "fsutil volume diskfree"]
            .iter()
            .any(|n| text.contains(n)),
        "the workflow never prints the free disk space"
    );
}

/// `-Minimal` on the prerequisites script: the toolchain without the GPU SDKs,
/// for the CI-only minimal build. Nothing is looked up at AMD, NVIDIA or
/// LunarG, so no ROCm, CUDA or Vulkan dist is installed.
#[test]
fn prerequisites_script_has_a_minimal_switch_without_gpu_dists() {
    let script = read(PREREQ);
    let param_end = script.find("\n)").expect("the script's param() block");
    assert!(
        script[..param_end].contains("[switch]$Minimal"),
        "{PREREQ}: no [switch]$Minimal in param()"
    );
    let lines: Vec<&str> = script.lines().collect();
    // Each call site of a vendor lookup (not its definition) carries
    // `$Minimal` on its own line or sits inside an `if (-not $Minimal) {`.
    let gated_blocks: Vec<(usize, usize)> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains("if (-not $Minimal)") && l.trim_end().ends_with('{'))
        .map(|(start, _)| {
            let mut depth = 0i32;
            for (i, l) in lines.iter().enumerate().skip(start) {
                depth += l.matches('{').count() as i32 - l.matches('}').count() as i32;
                if depth <= 0 {
                    return (start, i);
                }
            }
            (start, lines.len())
        })
        .collect();
    for lookup in [
        "Get-RocmLatestPublished",
        "Get-CudaLatestPublished",
        "Get-VulkanLatestPublished",
    ] {
        let calls: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                l.contains(lookup)
                    && !l.trim_start().starts_with("function ")
                    && !l.trim_start().starts_with('#')
            })
            .map(|(i, _)| i)
            .collect();
        assert!(!calls.is_empty(), "{PREREQ}: {lookup} is never called");
        for i in calls {
            let gated =
                lines[i].contains("$Minimal") || gated_blocks.iter().any(|&(s, e)| s < i && i < e);
            assert!(
                gated,
                "{PREREQ}:{}: {lookup} runs under -Minimal: {}",
                i + 1,
                lines[i].trim()
            );
        }
    }
}

/// The value after `option` on `line`: the next whitespace-separated token,
/// its quotes removed; `None` when the option is absent.
fn option_value(line: &str, option: &str) -> Option<String> {
    let mut tokens = line.split_whitespace();
    tokens.find(|t| *t == option)?;
    tokens
        .next()
        .map(|v| v.trim_matches(|c| c == '"' || c == '\'').to_string())
}

/// The runner has no `E:` drive, the default dist root of
/// `installer/dist-sources.psd1` (run 43644178525 stopped in the
/// prerequisites step at `Join-Path $DistRoot`): every prerequisites call
/// passes `-DistRoot` and `xtask configure` passes `--dist-root`, both naming
/// the same directory under `$env:RUNNER_TEMP`.
#[test]
fn installers_windows_points_the_dist_root_at_the_runner_temp() {
    // Both options exist with these spellings.
    let script = read(PREREQ);
    let param_end = script.find("\n)").expect("the script's param() block");
    assert!(
        script[..param_end].contains("[string]$DistRoot"),
        "{PREREQ}: no [string]$DistRoot in param()"
    );
    let main = read("xtask/src/main.rs");
    let configure = main
        .find("    Configure {")
        .expect("xtask/src/main.rs: no Configure phase");
    let block_end = configure
        + main[configure..]
            .find("\n    },")
            .expect("end of Configure");
    let block = &main[configure..block_end];
    let field = block
        .find("dist_root: Option<PathBuf>")
        .expect("xtask configure has no dist_root field (--dist-root)");
    assert!(
        block[..field]
            .trim_end()
            .lines()
            .last()
            .is_some_and(|l| l.contains("#[arg(long)]")),
        "xtask configure's dist_root is not a plain --dist-root option"
    );

    let text = workflow();
    let prereq_lines: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("00-install-prerequisites.ps1"))
        .collect();
    assert!(
        !prereq_lines.is_empty(),
        "the workflow never runs the prerequisites script"
    );
    let configure_line = text
        .lines()
        .find(|l| l.contains("xtask -- configure"))
        .expect("the workflow runs xtask configure");
    let root = option_value(configure_line, "--dist-root")
        .unwrap_or_else(|| panic!("xtask configure runs without --dist-root: {configure_line}"));
    assert!(
        root.starts_with("$env:RUNNER_TEMP\\") && root.len() > "$env:RUNNER_TEMP\\".len(),
        "--dist-root is not a directory under $env:RUNNER_TEMP: {root}"
    );
    for line in prereq_lines {
        assert_eq!(
            option_value(line, "-DistRoot").as_deref(),
            Some(root.as_str()),
            "the prerequisites call does not pass -DistRoot {root}: {}",
            line.trim()
        );
    }
}

/// Under `-Minimal` the script never installs or upgrades
/// `Microsoft.PowerShell`, the winget package of the shell running it: run
/// 43644571519 upgraded the step's own pwsh.exe (7.6.9 to 7.6.10) and the
/// step ended with exit code 1 right after. The entry stays in
/// `$wingetPackages` for a local run and is dropped from it, under
/// `$Minimal`, before the list is first read (the pre-state capture that
/// splits it into the packages to install and to upgrade).
#[test]
fn prerequisites_script_leaves_powershell_alone_under_minimal() {
    let script = read(PREREQ);
    let lines: Vec<&str> = script.lines().collect();
    let code = |l: &str| !l.trim_start().starts_with('#');
    let list_start = lines
        .iter()
        .position(|l| l.trim_start().starts_with("$wingetPackages = @("))
        .unwrap_or_else(|| panic!("{PREREQ}: no `$wingetPackages = @(` list"));
    let list_end = list_start
        + lines[list_start..]
            .iter()
            .position(|l| l.trim() == ")")
            .unwrap_or_else(|| panic!("{PREREQ}: the `$wingetPackages` list never closes"));
    assert!(
        lines[list_start..list_end]
            .iter()
            .any(|l| code(l) && l.contains("'Microsoft.PowerShell'")),
        "{PREREQ}: Microsoft.PowerShell left the winget list: a local run still installs it"
    );
    let first_use = list_end
        + lines[list_end..]
            .iter()
            .position(|l| code(l) && l.contains("foreach ($p in $wingetPackages)"))
            .unwrap_or_else(|| panic!("{PREREQ}: `$wingetPackages` is never iterated"));
    let dropped = lines[list_end..first_use].iter().any(|l| {
        code(l)
            && l.contains("$Minimal")
            && l.contains("$wingetPackages =")
            && l.contains("Microsoft.PowerShell")
    });
    assert!(
        dropped,
        "{PREREQ}: under -Minimal Microsoft.PowerShell is not dropped from `$wingetPackages` \
         before line {}: the script upgrades the pwsh.exe running it",
        first_use + 1
    );
}

#[test]
fn prerequisites_script_does_not_upgrade_openssl_under_minimal() {
    let script = read(PREREQ);
    let lines: Vec<&str> = script.lines().collect();
    let code = |l: &str| !l.trim_start().starts_with('#');
    let capture = lines
        .iter()
        .position(|l| code(l) && l.contains("foreach ($p in $wingetPackages)"))
        .unwrap_or_else(|| panic!("{PREREQ}: no capture loop over `$wingetPackages`"));
    let upgrade = capture
        + lines[capture..]
            .iter()
            .position(|l| code(l) && l.contains("foreach ($p in $present)"))
            .unwrap_or_else(|| panic!("{PREREQ}: `$present` is never iterated"));
    let dropped = lines[capture..upgrade].iter().any(|l| {
        code(l)
            && l.contains("$Minimal")
            && l.contains("$present =")
            && l.contains("ShiningLight.OpenSSL.Dev")
    });
    assert!(
        dropped,
        "{PREREQ}: under -Minimal ShiningLight.OpenSSL.Dev is not dropped from `$present` \
         before line {}: the script upgrades the OpenSSL already on the runner",
        upgrade + 1
    );
    let dropped_from_list = lines.iter().any(|l| {
        code(l)
            && l.contains("$Minimal")
            && l.contains("$wingetPackages =")
            && l.contains("ShiningLight.OpenSSL.Dev")
    });
    assert!(
        !dropped_from_list,
        "{PREREQ}: under -Minimal ShiningLight.OpenSSL.Dev leaves `$wingetPackages`: a missing \
         OpenSSL would not be installed"
    );
}

/// The body of a PowerShell function, from `function <name> {` to the next
/// line that is a lone `}` at column 0.
fn ps_function<'a>(script: &'a str, name: &str) -> &'a str {
    let head = format!("function {name} {{");
    let start = script
        .find(&head)
        .unwrap_or_else(|| panic!("{PREREQ}: no `{head}`"));
    let end = script[start..]
        .find("\n}")
        .map(|i| start + i)
        .unwrap_or_else(|| panic!("{PREREQ}: `{head}` never closes"));
    &script[start..end]
}

/// WiX 7's `wix extension list -g` exits 2 with no output when no global
/// extension is installed (a fresh runner, run 43645109145): `Install-Wix`
/// reads that as no extensions and goes on to `extension add`, failing only
/// on a non-zero exit WITH output (WIX7015, the EULA, first).
#[test]
fn prerequisites_script_reads_an_empty_wix_list_as_no_extensions() {
    let script = read(PREREQ);
    let body = ps_function(&script, "Install-Wix");
    let pos = |needle: &str| {
        body.find(needle)
            .unwrap_or_else(|| panic!("{PREREQ}: Install-Wix has no `{needle}`"))
    };
    let list = pos("extension list -g");
    let failed = pos("wix extension list failed");
    let add = pos("extension add -g");
    let empty = list
        + body[list..failed]
            .find("IsNullOrWhiteSpace($list)")
            .unwrap_or_else(|| {
                panic!(
                    "{PREREQ}: Install-Wix returns `wix extension list failed` on any non-zero exit; \
                     an empty output (`[string]::IsNullOrWhiteSpace($list)`) must mean no extensions"
                )
            });
    assert!(
        list < empty && failed < add,
        "{PREREQ}: Install-Wix out of order"
    );
}

/// The EULA step accepts the EULA (checked), then only prints `wix --version`
/// and the global extension list for the log: the list exits 2 when empty,
/// so neither its exit code nor the step's last exit code may fail the job
/// (the runner's pwsh wrapper exits with `$LASTEXITCODE`: the step ends with
/// `exit 0`).
#[test]
fn installers_windows_eula_step_prints_the_wix_list_without_failing_on_it() {
    let text = workflow();
    let start = after(&text, 0, "name: Accept the WiX EULA", "the WiX EULA step");
    let end = text[start + 1..]
        .find("- name:")
        .map(|i| start + 1 + i)
        .unwrap_or(text.len());
    let step = &text[start..end];
    let accept = step
        .find("wix eula accept wix7")
        .expect("the EULA step no longer accepts the EULA");
    assert!(
        step[accept..].contains("throw \"wix eula accept failed"),
        "the EULA acceptance is no longer checked"
    );
    assert!(
        step.contains("wix --version"),
        "the EULA step does not print `wix --version`"
    );
    let list = step
        .find("wix extension list -g")
        .expect("the EULA step does not print `wix extension list -g`");
    assert!(
        !step[list..].contains("throw"),
        "the EULA step throws after `wix extension list -g`: it exits 2 when no extension is installed"
    );
    let last = step
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or_default();
    assert_eq!(last, "exit 0", "the EULA step does not end with `exit 0`");
}

/// The Check step, whole.
fn check_step(text: &str) -> String {
    steps(text)
        .into_iter()
        .find(|s| s[0].contains("Check the installed products"))
        .unwrap_or_else(|| panic!("{WORKFLOW}: no `Check the installed products` step"))
        .join("\n")
}

/// CI2 (the sign-in rule, AGENTS.md overview): without a session only `/`,
/// `/assets/*` and the three session routes answer, so the runner, which has no
/// password of a `pai` member, waits for the web UI's root and expects the 200
/// there: the retry loop reads `/`, not an API route, and a request to
/// `Invoke-RestMethod` (which throws on a 401) is not what asks.
#[test]
fn ci2_the_check_waits_for_the_ui_root_to_answer_200() {
    let step = check_step(&workflow());
    let root = step
        .lines()
        .position(|l| {
            l.contains("http://127.0.0.1:23601/'") || l.contains("http://127.0.0.1:23601/\"")
        })
        .unwrap_or_else(|| {
            panic!("{WORKFLOW}: the check step never asks for `http://127.0.0.1:23601/`")
        });
    let lines: Vec<&str> = step.lines().collect();
    let near = lines[root.saturating_sub(3)..(root + 6).min(lines.len())].join("\n");
    assert!(
        near.contains("Start-Sleep") && near.contains("1..") && near.contains("200"),
        "{WORKFLOW}: the request for `/` is not a bounded wait for a 200:\n{near}"
    );
    assert!(
        !step.contains("Invoke-RestMethod"),
        "{WORKFLOW}: `Invoke-RestMethod` throws on the 401 every API route answers without a session"
    );
}

/// CI2: both API routes the step used to read answer 401 with the key
/// `session-required` with no session, and the step pins exactly that, with
/// `-SkipHttpErrorCheck` so a 401 is an answer and not an exception.
#[test]
fn ci2_the_api_routes_answer_401_session_required_without_a_session() {
    let step = check_step(&workflow());
    for route in ["/api/version", "/api/instances"] {
        let at = step
            .find(route)
            .unwrap_or_else(|| panic!("{WORKFLOW}: the check step never asks for {route}"));
        let line = step[at..].lines().next().unwrap_or_default();
        assert!(
            line.contains("-SkipHttpErrorCheck"),
            "{WORKFLOW}: {route} is asked without -SkipHttpErrorCheck: {line}"
        );
        let after = &step[at..];
        let end = after[route.len()..]
            .find("/api/")
            .map_or(after.len(), |i| route.len() + i);
        let checks = &after[..end];
        assert!(
            checks.contains("401") && checks.contains("session-required"),
            "{WORKFLOW}: {route} is not checked for 401 `session-required`:\n{checks}"
        );
    }
    assert!(
        !step.contains("/api/version says"),
        "{WORKFLOW}: the version is still read from /api/version"
    );
}

/// CI2: the framework version is `pai.exe --version`'s output, compared with
/// Cargo.toml's `[workspace.package]` version, since `/api/version` is behind
/// the sign-in now.
#[test]
fn ci2_the_framework_version_is_pai_exe_version_against_cargo_toml() {
    let step = check_step(&workflow());
    let line = step
        .lines()
        .find(|l| l.contains("pai.exe") && l.contains("--version"))
        .expect("the step runs pai.exe --version");
    let var = line
        .split('=')
        .next()
        .map(|v| v.trim().to_string())
        .filter(|v| v.starts_with('$') && !v.contains(' '))
        .unwrap_or_else(|| {
            panic!("{WORKFLOW}: `pai.exe --version` output is not captured in a variable: {line}")
        });
    let from = step.find(line).expect("the line") + line.len();
    let rest = &step[from..];
    assert!(
        rest.lines()
            .any(|l| l.contains(&var) && l.contains("throw") && l.contains("Cargo.toml")),
        "{WORKFLOW}: no check compares {var} with Cargo.toml's version"
    );
}

/// CI2: no other step asks the web service for an API route, which would
/// answer 401 (the repair and the uninstall check files, services and the
/// group, not the API).
#[test]
fn ci2_no_other_step_calls_an_api_route() {
    let text = workflow();
    let check = check_step(&text);
    let others = text.replace(&check, "");
    assert!(
        !others.contains("127.0.0.1:23601/api") && !others.contains("Invoke-RestMethod"),
        "{WORKFLOW}: a step beside the check step asks the web service"
    );
}

/// Step 10 slice 6b part 2b: the framework's MSI creates the local group
/// `pai` and never removes it (`installer/private-ai-framework.wxs`, its
/// `util:Group`), which only a real install shows. After `xtask install` the
/// group exists; a member is added before the repairs (the runner's own
/// account, `$env:USERNAME`) and is still in it after them and after the
/// framework's uninstall, checked before the engine's uninstall. Between
/// install and repair: the repair runs the group's custom action again on an
/// existing group.
#[test]
fn installers_windows_checks_the_pai_group_and_its_members_outlive_repair_and_uninstall() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let repair = *switches(&text, install, "/f")
        .first()
        .expect("no msiexec /f repair after the install");
    let uninstalls = switches(&text, repair, "/x");
    assert!(uninstalls.len() >= 2, "both products need an msiexec /x");
    let before_repair = &text[install..repair];
    let exists = after(
        before_repair,
        0,
        "Get-LocalGroup -Name pai",
        "the group pai checked after the install",
    );
    after(
        before_repair,
        exists,
        "Add-LocalGroupMember -Group pai",
        "a member added to pai before the repair",
    );
    let line = before_repair[before_repair
        .find("Add-LocalGroupMember -Group pai")
        .unwrap()..]
        .lines()
        .next()
        .unwrap_or_default();
    assert!(
        line.contains("$env:USERNAME"),
        "the member added is not the runner's account: {line}"
    );
    for (what, span) in [
        ("after the repair", &text[repair..uninstalls[0]]),
        (
            "between the framework's and the engine's uninstall",
            &text[uninstalls[0]..uninstalls[1]],
        ),
    ] {
        assert!(
            span.contains("Get-LocalGroupMember -Group pai") && span.contains("$env:USERNAME"),
            "nothing {what} checks the runner's account is still in pai"
        );
    }
}

/// AU4: the framework's MSI also creates the empty local group
/// `pai-automation` and never removes it (`installer/private-ai-framework.wxs`).
/// After `xtask install` the group exists and has no member; it still exists
/// after the repair and after the framework's uninstall, checked before the
/// engine's uninstall, as `pai` does.
#[test]
fn au4_installers_windows_checks_the_pai_automation_group_is_empty_and_outlives_repair_and_uninstall(
) {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let repair = *switches(&text, install, "/f")
        .first()
        .expect("no msiexec /f repair after the install");
    let uninstalls = switches(&text, repair, "/x");
    assert!(uninstalls.len() >= 2, "both products need an msiexec /x");
    let before_repair = &text[install..repair];
    let exists = after(
        before_repair,
        0,
        "Get-LocalGroup -Name pai-automation",
        "the group pai-automation checked after the install",
    );
    after(
        before_repair,
        exists,
        "Get-LocalGroupMember -Group pai-automation",
        "the members of pai-automation read after the install, to show it empty",
    );
    assert!(
        !text.contains("Add-LocalGroupMember -Group pai-automation"),
        "{WORKFLOW}: a member is added to pai-automation: the package must leave it empty"
    );
    for (what, span) in [
        ("after the repair", &text[repair..uninstalls[0]]),
        (
            "between the framework's and the engine's uninstall",
            &text[uninstalls[0]..uninstalls[1]],
        ),
    ] {
        assert!(
            span.contains("Get-LocalGroup -Name pai-automation"),
            "nothing {what} checks pai-automation still exists"
        );
    }
}

/// CI1: the runner image's MSVC STL (VS 18, STL 14.52) refuses a Clang older
/// than 22 ("STL1000: Unexpected compiler version"), and `xtask configure`
/// picks the Clang on PATH or in `Program Files\LLVM`. The workflow makes the
/// Clang that configure finds a new enough one: before the configure step it
/// brings LLVM up to date and checks `clang --version` itself. The mechanism
/// (choco, winget) and the version number stay the coder's, so the pin does
/// not go stale: the step's presence and its place before configure.
#[test]
fn ci1_the_workflow_brings_clang_up_before_configure() {
    let text = workflow();
    let configure = after(&text, 0, "xtask -- configure", "xtask configure");
    let before = text[..configure].to_lowercase();
    assert!(
        before.contains("llvm") && before.contains("clang --version"),
        "{WORKFLOW}: no step before `xtask configure` upgrades LLVM and checks \
         `clang --version`, so configure takes the runner's old Clang and the MSVC STL \
         refuses it (STL1000)"
    );
}

/// GR7b: the generated `.cargo/config.toml` (the literal in
/// `windows/configure.rs`) carries no `/force:multiple`. Its only reason was
/// Slint's Skia, which linked ICU statically beside the `windows` crate's
/// system one; with Slint gone, a duplicate symbol in the shipped binary must be
/// caught, not accepted, so neither the flag nor a comment that justifies it
/// is left.
#[test]
fn gr7b_the_generated_cargo_config_has_no_force_multiple() {
    let text = read("xtask/src/windows/configure.rs");
    assert!(
        !text.contains("force:multiple"),
        "xtask/src/windows/configure.rs still writes (or justifies) `/force:multiple`"
    );
    assert!(
        !text.contains("rustflags"),
        "the generated config still sets rustflags, whose only content was the flag"
    );
}

/// P4: after the repair (`msiexec /f`) and before the uninstall, the run
/// asks the web UI's root on 127.0.0.1:23601 again: the address the first
/// install wrote is still the one the web UI answers on. The repair keeps
/// `bff.ini` as the first install left it; NeverOverwrite is what protects a
/// changed file.
#[test]
fn p4_the_repair_asks_the_web_ui_root_on_23611_again() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let repair = *switches(&text, install, "/f")
        .first()
        .expect("no msiexec /f repair after the install");
    let uninstall = *switches(&text, repair, "/x")
        .first()
        .expect("no msiexec /x uninstall after the repair");
    let region = &text[repair..uninstall];
    assert!(
        region.contains("127.0.0.1:23611/"),
        "{WORKFLOW}: the repair does not ask 127.0.0.1:23611/ again"
    );
    assert!(
        region
            .lines()
            .any(|l| l.contains("$bffChanged") && (l.contains(" -eq ") || l.contains(" -ne "))),
        "{WORKFLOW}: the repair does not compare the root with $bffChanged"
    );
}

/// The install-to-first-repair region and the rest of the workflow, from
/// the workflow's text: the P4 checks below read them by position.
fn p4_regions(text: &str) -> (&str, &str, &str) {
    let install = after(text, 0, "xtask -- install", "xtask install");
    let repair = *switches(text, install, "/f")
        .first()
        .expect("no msiexec /f repair after the install");
    let uninstall = *switches(text, repair, "/x")
        .first()
        .expect("no msiexec /x uninstall after the repair");
    let last = *switches(text, uninstall, "/x").last().unwrap_or(&uninstall);
    (
        &text[install..repair],
        &text[repair..uninstall],
        &text[last..],
    )
}

/// P4: the workflow names no 8590 anywhere: the web UI's default port is
/// 23601 on a first install.
#[test]
fn p4_the_workflow_names_no_port_8590() {
    let raw = read(WORKFLOW);
    assert!(!raw.contains("8590"), "{WORKFLOW} still names port 8590");
}

/// P4: after the install the run reads `bff.ini`'s ACL (the file's own
/// DACL, `Get-Acl`), not just its existence.
#[test]
fn p4_the_check_reads_the_bff_ini_acl_after_the_install() {
    let text = workflow();
    let (install_to_repair, repair, _) = p4_regions(&text);
    assert!(
        install_to_repair.contains("Assert-BffIniAcl") && install_to_repair.contains("bff.ini"),
        "{WORKFLOW}: no Assert-BffIniAcl of bff.ini between the install and the repair"
    );
    assert!(
        repair.contains("Assert-BffIniAcl") && repair.contains("bff.ini"),
        "{WORKFLOW}: no Assert-BffIniAcl of bff.ini after the repair"
    );
}

/// P4: after the install a non-administrator reads `bff.ini` (the
/// `Users` read of its own DACL): the step runs the read under a plain
/// local account (`-Credential`).
#[test]
fn p4_a_non_admin_reads_bff_ini_after_the_install() {
    let text = workflow();
    let (install_to_repair, _, _) = p4_regions(&text);
    assert!(
        install_to_repair.contains("-Credential") && install_to_repair.contains("bff.ini"),
        "{WORKFLOW}: no read of bff.ini as a non-admin between the install and the repair"
    );
}

/// BL8b: the install's `bff.ini` is checked for `Bind = localhost` and
/// `Port = 23601` (the first install writes no `Listen` line any more).
#[test]
fn bl8b_the_install_bff_ini_says_bind_localhost_port_23601() {
    let text = workflow();
    let (install_to_repair, _, _) = p4_regions(&text);
    assert!(
        install_to_repair.contains("Bind = localhost")
            && install_to_repair.contains("Port = 23601"),
        "{WORKFLOW}: the install's bff.ini is not checked for Bind = localhost and Port = 23601"
    );
    assert!(
        !install_to_repair.contains("Listen = 127.0.0.1:23601"),
        "{WORKFLOW}: the install's bff.ini is still checked for Listen = 127.0.0.1:23601"
    );
}

/// BL8b: the repair step writes the `bff.ini` the test changes in the form
/// the first install writes now (`Bind` and `Port`, no `Listen`).
#[test]
fn bl8b_the_repair_writes_bind_localhost_port_23611() {
    let text = workflow();
    let (install_to_repair, _, _) = p4_regions(&text);
    let line = install_to_repair
        .lines()
        .find(|l| l.contains("$bffChanged = "))
        .expect("the repair step has no $bffChanged line");
    assert!(
        line.contains("Bind = localhost") && line.contains("Port = 23611"),
        "{WORKFLOW}: the repair's $bffChanged is not Bind = localhost and Port = 23611: {line}"
    );
    assert!(
        !line.contains("Listen"),
        "{WORKFLOW}: the repair's $bffChanged still writes a Listen line: {line}"
    );
}

/// BL8b: the restore after the repair writes `bff.ini` back in the first
/// install's form, `Bind = localhost` and `Port = 23601`.
#[test]
fn bl8b_the_restore_after_the_repair_writes_bind_localhost_port_23601() {
    let text = workflow();
    let (_, repair, _) = p4_regions(&text);
    let line = repair
        .lines()
        .find(|l| l.contains("Set-Content -LiteralPath $bffIni -Value \"[Bff]"))
        .expect("the repair step has no restore of bff.ini");
    assert!(
        line.contains("Bind = localhost") && line.contains("Port = 23601"),
        "{WORKFLOW}: the restore does not write Bind = localhost and Port = 23601: {line}"
    );
    assert!(
        !line.contains("Listen"),
        "{WORKFLOW}: the restore still writes a Listen line: {line}"
    );
}

/// BL8b: the uninstall check accepts `bff.ini` in either form, the
/// `Listen` line or `Bind` with `Port`, and names the address when it fails.
#[test]
fn bl8b_the_uninstall_check_accepts_listen_or_bind_and_port() {
    let text = workflow();
    let (_, _, after_last) = p4_regions(&text);
    let line = after_last
        .lines()
        .find(|l| l.contains("-SimpleMatch 'Listen = 127.0.0.1:23601'"))
        .expect("the uninstall does not check bff.ini for Listen = 127.0.0.1:23601");
    assert!(
        line.contains("-or")
            && line.contains("-SimpleMatch 'Bind = localhost'")
            && line.contains("-SimpleMatch 'Port = 23601'"),
        "{WORKFLOW}: the uninstall check does not accept Bind = localhost with Port = 23601 as well: {line}"
    );
}

/// BL8b: when the uninstall check fails, its message names the address
/// `127.0.0.1:23601` and no longer the `Listen` line.
#[test]
fn bl8b_the_uninstall_check_names_the_address_not_the_listen_line() {
    let text = workflow();
    let (_, _, after_last) = p4_regions(&text);
    let line = after_last
        .lines()
        .find(|l| l.contains("-SimpleMatch 'Listen = 127.0.0.1:23601'"))
        .expect("the uninstall does not check bff.ini for Listen = 127.0.0.1:23601");
    assert!(
        line.contains("throw") && line.contains("127.0.0.1:23601") && !line.contains("Listen line"),
        "{WORKFLOW}: the uninstall check's message does not name 127.0.0.1:23601 instead of the Listen line: {line}"
    );
}

/// P4: the repair runs against a `bff.ini` whose port was set to another
/// value first, and the same value is still there after the repair.
#[test]
fn p4_the_repair_keeps_another_port_set_before_it() {
    let text = workflow();
    let (install_to_repair, repair, _) = p4_regions(&text);
    assert!(
        install_to_repair.contains("bff.ini")
            && install_to_repair
                .lines()
                .any(|l| { l.contains("Bind = localhost") && l.contains("Port = 23611") }),
        "{WORKFLOW}: no Bind = localhost and Port = 23611 are written to bff.ini before the repair"
    );
    assert!(
        repair.contains("bff.ini")
            && repair.lines().any(|l| {
                l.contains("$bffChanged") && (l.contains(" -eq ") || l.contains(" -ne "))
            }),
        "{WORKFLOW}: the repair does not compare bff.ini with the port 23611 it wrote"
    );
    assert!(
        repair.contains("127.0.0.1:23611/"),
        "{WORKFLOW}: the repair does not ask 127.0.0.1:23611/ after it"
    );
}

/// P4: the pins the uninstall region owes `bff.ini`: the whole file compared
/// with the copy taken before the first uninstall, and the address
/// 127.0.0.1:23601 in its Listen form or its Bind + Port form.
fn p4_bff_uninstall_gaps(region: &str) -> Vec<&'static str> {
    let mut gaps = Vec::new();
    if !region.contains("(Get-Content -LiteralPath $bffIni -Raw) -ne $bffBefore") {
        gaps.push("the whole-file compare with $bffBefore");
    }
    let listen = region.contains("Listen = 127.0.0.1:23601");
    let bind_port = region.contains("Bind = localhost") && region.contains("Port = 23601");
    if !listen && !bind_port {
        gaps.push("the address 127.0.0.1:23601 in either form");
    }
    gaps
}

/// P4: after the last uninstall the run compares the whole `bff.ini` with the
/// copy taken before the uninstalls, and the address 127.0.0.1:23601 is still
/// there in either form.
#[test]
fn p4_the_uninstall_keeps_the_bff_ini_content() {
    let text = workflow();
    let (_, _, after_last) = p4_regions(&text);
    assert!(
        text.contains("$bffBefore = Get-Content -LiteralPath $bffIni -Raw"),
        "{WORKFLOW}: the copy of bff.ini is not taken before the uninstalls"
    );
    let gaps = p4_bff_uninstall_gaps(after_last);
    assert!(
        gaps.is_empty(),
        "{WORKFLOW}: the uninstall region does not pin bff.ini: {gaps:?}"
    );
}

/// P4: the check this test replaced (a `bff.ini` mention and the word
/// `Listen`) is not enough: a literal copy of it is refused.
#[test]
fn p4_the_uninstall_keeps_the_bff_ini_content_rejects_the_old_check() {
    let old = "if (-not (Test-Path -LiteralPath $bffIni)) { throw 'bff.ini is gone' }\n\
               if (-not (Select-String -LiteralPath $bffIni -SimpleMatch 'Listen' -Quiet)) { throw 'bff.ini lost its Listen line' }";
    assert!(
        !p4_bff_uninstall_gaps(old).is_empty(),
        "P4: the old Listen-only check passes the uninstall pins"
    );
}

/// CM9w: the delete by handle runs on real NTFS only here: its tests and the
/// Windows phase of CM3b 10, after the build (`xtask configure` writes what
/// `cargo test` links with there).
#[test]
fn installers_windows_tests_the_delete_by_handle_after_the_build() {
    let text = workflow();
    let build = after(&text, 0, "xtask -- build", "xtask build");
    after(
        &text,
        build,
        "cargo test -p pai-manager --lib -- remove_by_handle cm3b_10 ns6w1 ns6w2 \
         --skip ns6w1_a_real_service_token_holds_the_five_sids",
        "the delete-by-handle tests",
    );
}

/// The value of the key `key:` of a step, as `steps` gives its lines.
fn step_key<'a>(step: &[&'a str], key: &str) -> Option<&'a str> {
    let head = format!("{key}:");
    step.iter().enumerate().find_map(|(i, l)| {
        let l = if i == 0 {
            l.strip_prefix("      - ")?
        } else {
            l.strip_prefix("        ")?
        };
        Some(l.strip_prefix(&head)?.trim())
    })
}

/// A unit test that fails before the packaging does not throw away a run the user approved: the
/// installer steps still run, and the job's last step turns it red. The build and the packaging,
/// which everything after them needs, still stop the job.
#[test]
fn installers_windows_goes_on_past_a_failed_test_before_packaging_and_fails_at_the_end() {
    let text = workflow();
    let steps = steps(&text);
    let at = |needle: &str| {
        steps
            .iter()
            .position(|s| s.iter().any(|l| l.trim() == needle))
            .unwrap_or_else(|| panic!("{WORKFLOW}: no step runs `{needle}`"))
    };
    let (build, package) = (
        at("cargo run -p xtask -- build"),
        at("cargo run -p xtask -- package"),
    );
    for i in [build, package] {
        assert_eq!(
            step_key(&steps[i], "continue-on-error"),
            None,
            "a failed build or packaging goes on"
        );
    }
    let tests: Vec<&Vec<&str>> = steps[..package]
        .iter()
        .filter(|s| {
            let s = s.join("\n");
            s.contains("cargo test") && !s.contains("cargo run")
        })
        .collect();
    assert!(!tests.is_empty(), "no test-only step before the packaging");
    for step in &tests {
        assert_eq!(
            step_key(step, "continue-on-error"),
            Some("true"),
            "a failed test skips the installer steps: {}",
            step[0]
        );
    }

    let last = steps.last().expect("a step");
    assert!(
        matches!(step_key(last, "if"), Some("always()" | "${{ always() }}")),
        "the last step does not run always: {}",
        last[0]
    );
    assert_eq!(step_key(last, "continue-on-error"), None, "{}", last[0]);
    let said = last.join("\n");
    assert!(
        said.contains("'failure'") && (said.contains("throw") || said.contains("exit 1")),
        "the last step does not fail on a failure:\n{said}"
    );
    // Whatever goes on after failing, a later one too, is answered for at the end.
    for step in steps
        .iter()
        .filter(|s| step_key(s, "continue-on-error").is_some())
    {
        let id = step_key(step, "id")
            .unwrap_or_else(|| panic!("a step that goes on has no id: {}", step[0]));
        // `outcome`, not `conclusion`, which continue-on-error turns to success.
        assert!(
            said.contains(&format!("steps.{id}.outcome")),
            "the last step does not ask `{id}`:\n{said}"
        );
    }
}

/// NS6w: the reading of a real service's token runs as the job's last step but the verdict on
/// the tests, whatever failed before it (unless cancelled), so that its failure skips nothing.
#[test]
fn installers_windows_reads_a_real_service_token_in_a_last_step_of_its_own() {
    let text = workflow();
    let steps = steps(&text);
    let last = steps[steps.len() - 2].join("\n");
    for needle in [
        "if: ${{ !cancelled() }}",
        "timeout-minutes:",
        "cargo test -p pai-manager --lib -- ns6w1_a_real_service_token_holds_the_five_sids",
        "if ($LASTEXITCODE -ne 0)",
    ] {
        assert!(
            last.contains(needle),
            "the last step lacks `{needle}`:\n{last}"
        );
    }
}

/// CM9w: on the installed products, after the web address move and before the
/// second engine repair, a member of `pai` deletes a model profile with its
/// files, and one behind a junction keeps the file outside.
#[test]
fn installers_windows_deletes_a_model_profile_with_its_files() {
    let text = workflow();
    let moved = after(&text, 0, "web-listen", "the web address move");
    let delete = after(
        &text,
        moved,
        "'--delete-files', 'all'",
        "the delete with files",
    );
    let repair = after(
        &text,
        delete,
        "ci-repair-llama.cpp-pair.log",
        "the second engine repair",
    );
    let step = &text[moved..repair];
    for needle in [
        "mklink /J",
        "the file outside the junction",
        r"models\models",
    ] {
        assert!(step.contains(needle), "the delete step lacks `{needle}`");
    }
}

/// S10d's real child on a pipe and its Windows paths run only in this workflow.
#[test]
fn s10d_the_windows_tests_of_strata_s_launch_run_in_the_workflow() {
    let text = workflow();
    for krate in ["pai-core", "pai-manager"] {
        let line = text
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with(&format!("cargo test -p {krate} --lib -- s10b")))
            .unwrap_or_else(|| panic!("{WORKFLOW}: no S10 test line of {krate}"));
        assert!(line.split_whitespace().any(|w| w == "s10d"), "{line}");
    }
}

/// GW8d: the refusal of a pipe another account made runs on Windows only here.
#[test]
fn gw8d_the_windows_test_of_the_pipe_owner_runs_in_the_workflow() {
    let text = workflow();
    assert!(
        text.lines().map(str::trim).any(|l| {
            l.starts_with("cargo test -p pai-core --lib -- ")
                && l.split_whitespace().any(|w| w == "gw8d")
        }),
        "{WORKFLOW}: no `cargo test -p pai-core --lib` line runs gw8d"
    );
}

/// OD2: the flag that restarts a service after a failure it reports, read on
/// the three services that have it, after the install and after the repair.
#[test]
fn od2_the_restart_flag_is_checked_after_the_install_and_the_repair() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let repair = after(&text, install, "ci-repair-framework.log", "the repair");
    let uninstall = after(&text, repair, "/x", "the uninstall");
    for (when, part) in [
        ("install", &text[install..repair]),
        ("repair", &text[repair..uninstall]),
    ] {
        let checked = part.split("foreach ($svc in ").skip(1).any(|rest| {
            let (services, body) = rest.split_once(") {").expect("a loop");
            let body = body.split("\n          }").next().unwrap_or_default();
            ["manager", "bff", "observer"]
                .iter()
                .all(|s| services.contains(&format!("'private-ai-{s}'")))
                && body.contains(".FailureActionsOnNonCrashFailures -ne 1) {")
                && body.contains("throw")
        });
        assert!(checked, "{WORKFLOW}: no check of the flag after the {when}");
    }
}

/// One `cargo test <tests>` line of the workflow has every one of `filters`.
fn assert_workflow_tests(tests: &str, filters: &[&str]) {
    let run = workflow().lines().map(str::trim).any(|l| {
        let words: Vec<_> = l.split_whitespace().collect();
        l.starts_with(&format!("cargo test {tests} -- "))
            && filters.iter().all(|f| words.contains(f))
    });
    assert!(run, "{WORKFLOW}: no `cargo test {tests}` runs {filters:?}");
}

/// OD1, OD3, OD4, GW10: how the services end, and what they keep.
#[test]
fn od_the_windows_tests_of_the_services_run_in_the_workflow() {
    assert_workflow_tests("-p pai-manager --lib", &["od1", "od3", "od4"]);
    assert_workflow_tests("-p pai-gateway --lib --bins", &["gw10"]);
}

/// S10f10: the record of Strata's MSI, and the switches it holds.
#[test]
fn s10f10_the_windows_tests_of_strata_s_upgrade_record_run_in_the_workflow() {
    assert_workflow_tests("-p pai-core --lib", &["s10f10"]);
    assert_workflow_tests("-p pai-manager --lib", &["s10f10"]);
}

const STRATA_SCRIPT: &str = "installer/ci/strata_instance.ps1";
const STRATA_FAKE: &str = "installer/ci/strata_fake_server.py";

/// S10e: the installed products drive a Strata instance, on the Terminal S10a pinned, before
/// anything is uninstalled and before the repair that leaves llama.cpp's record and pool apart.
#[test]
fn s10e_the_workflow_runs_a_strata_instance_on_the_pinned_terminal() {
    let text = workflow();
    let install = after(&text, 0, "xtask -- install", "xtask install");
    let at = after(&text, install, STRATA_SCRIPT, "the Strata instance script");
    after(
        &text,
        at,
        "ci-repair-llama.cpp-pair.log",
        "the second engine repair",
    );
    let open = text[..at].rfind("\n      - ").unwrap_or(0);
    let close = text[at..].find("\n      - ").map_or(text.len(), |i| at + i);
    let step = &text[open..close];
    for needle in ["timeout-minutes:", "$LASTEXITCODE"] {
        assert!(step.contains(needle), "the Strata step lacks `{needle}`");
    }
    // The Terminal is downloaded where the fake build packs it (S10f11).
    let step = strata_step(&text, STRATA_FAKE_BUILD);
    let contract = read(".github/workflows/strata-windows-contract.yml");
    for key in ["URL: https://", "SHA256: "] {
        let pin = contract
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with(key))
            .unwrap_or_else(|| panic!("the contract workflow has no {key}"));
        assert!(step.contains(pin), "the step lacks `{pin}`");
    }
    assert!(step.contains("Get-FileHash"), "the download is not checked");
}

const STRATA_FAKE_BUILD: &str = "installer/ci/strata_fake_build.ps1";

/// The one step of the workflow that has `needle`.
fn strata_step(text: &str, needle: &str) -> String {
    let found: Vec<String> = steps(text)
        .into_iter()
        .map(|s| s.join("\n"))
        .filter(|s| s.contains(needle))
        .collect();
    assert_eq!(found.len(), 1, "{WORKFLOW}: steps with `{needle}`");
    found[0].clone()
}

/// The line that has `needle`, and the next one fails the step on its exit code.
fn assert_checked(step: &str, needle: &str) {
    let lines: Vec<&str> = step.lines().map(str::trim).collect();
    let found: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].contains(needle))
        .collect();
    assert!(!found.is_empty(), "{WORKFLOW}: no `{needle}`");
    for i in found {
        let next = lines.get(i + 1).copied().unwrap_or_default();
        assert!(
            next.contains("$LASTEXITCODE") && next.contains("throw"),
            "a failed `{needle}` does not fail the step: {next}"
        );
    }
}

/// S10f11: the MSI is made of stand-ins by our own `package strata`, both backends, after the
/// other two products are installed, and installed beside them by `xtask install strata`.
#[test]
fn s10f11_the_workflow_packages_and_installs_strata_from_a_fake_build() {
    let text = workflow();
    let installed = after(&text, 0, "xtask -- install", "xtask install");
    let fake = after(&text, installed, STRATA_FAKE_BUILD, "the fake build");
    let package = after(&text, fake, "xtask -- package strata", "Strata's MSI");
    let install = after(&text, package, "xtask -- install strata", "its install");
    after(&text, install, STRATA_SCRIPT, "the Strata instance script");

    let step = strata_step(&text, STRATA_FAKE_BUILD);
    let call = step
        .lines()
        .find(|l| l.contains(STRATA_FAKE_BUILD))
        .expect("the call");
    for needle in [
        "-BuildRoot",
        r"build\windows",
        "-Config",
        r"build\windows\config-build.psd1",
        "-Terminal",
    ] {
        assert!(call.contains(needle), "`{call}` lacks `{needle}`");
    }
    assert!(
        step.contains("timeout-minutes:"),
        "the fake build has no timeout"
    );
    for needle in [
        STRATA_FAKE_BUILD,
        "xtask -- package strata",
        "xtask -- install strata",
    ] {
        assert_checked(&strata_step(&text, needle), needle);
    }
    assert!(
        !text.contains("package strata --backend"),
        "a one-backend MSI leaves no backend to take off"
    );
}

/// S10f11: the fake build names its own ROCm dist in the job's config, which the later
/// `package pai` reads too: the step puts the configured one back, whatever happens, once both
/// of Strata's packages are made.
#[test]
fn s10f11_the_workflow_puts_the_config_back_after_strata_s_packages() {
    let step = strata_step(&workflow(), STRATA_FAKE_BUILD);
    let (made, back) = step
        .rsplit_once("finally {")
        .expect("no finally puts the config back");
    assert!(
        made.contains("config-build.psd1") && made.contains("Copy-Item"),
        "no copy of the config is kept"
    );
    assert!(
        back.contains("Copy-Item") || back.contains("Move-Item"),
        "the config is not put back"
    );
    // The second package, a same-version replacement, is another product: what upgrades.
    assert_eq!(
        made.matches("xtask -- package strata").count(),
        2,
        "no second build of the same version for the upgrade, or one outside the try"
    );
    let first = made.find("xtask -- package strata").expect("counted");
    let install = after(made, first, "xtask -- install strata", "its install");
    after(made, install, "xtask -- package strata", "the second build");
}

/// S10f11: the fake dists stand under the job's dist root, where the later packaging looks for
/// the newest CUDA and ROCm: the step removes them, whatever happens.
#[test]
fn s10f11_the_workflow_removes_the_fake_dists() {
    let script = read(STRATA_FAKE_BUILD);
    let made: Vec<&str> = code_lines(&script)
        .into_iter()
        .filter_map(|l| l.split_once("Join-Path $distRoot '")?.1.split_once('\''))
        .map(|(path, _)| path.trim_end_matches(r"\windows"))
        .collect();
    assert_eq!(made.len(), 2, "one fake dist a backend: {made:?}");
    let step = strata_step(&workflow(), STRATA_FAKE_BUILD);
    let (_, back) = step.rsplit_once("finally {").expect("a finally block");
    assert!(back.contains("Remove-Item"), "the step removes nothing");
    for dist in made {
        assert!(back.contains(dist), "the finally leaves {dist}");
    }
}

/// S10f11: CUDA taken off and put back stops the instance and starts it again: a new server,
/// or `active` alone would pass over one that never stopped.
#[test]
fn s10f11_the_strata_script_sees_a_new_server_after_each_cuda_change() {
    let code = strata_code();
    let off = after(&code, 0, "REMOVE=CudaFeature", "CUDA taken off");
    let on = after(&code, off, "ADDLOCAL=CudaFeature", "CUDA put back");
    let end = after(&code, on, "'pai stops it to remove it'", "the stop");
    for (what, part) in [("off", &code[off..on]), ("back", &code[on..end])] {
        assert!(
            part.contains(".pid -ne"),
            "CUDA {what}: no new server is asked"
        );
    }
}

/// S10f11: the second run of the tests that read the built MSIs, with Strata's in dist: its
/// scripts are their sources and what SYSTEM runs goes through our starter (pai-msi).
#[test]
fn s10f11_the_workflow_reads_strata_s_built_msi() {
    let text = workflow();
    let package = after(&text, 0, "xtask -- package strata", "Strata's MSI");
    let read = "cargo test -p xtask -- --ignored dg2_the_built_msis_hold_their_scripts dg8_the_built_msis_start_what_system_runs_through_the_starter";
    after(
        &text,
        package,
        read,
        "the built MSIs' tests over Strata's too",
    );
    assert_checked(&text[package..], read);
}

/// S10f11: the script gets the MSI that `package strata` names, by its own name rule.
#[test]
fn s10f11_the_workflow_gives_the_strata_script_the_second_build() {
    let text = workflow();
    let call = text
        .lines()
        .find(|l| l.contains(STRATA_SCRIPT))
        .expect("the call");
    for needle in ["-Upgrade", "-Logs"] {
        assert!(call.contains(needle), "`{call}` lacks `{needle}`");
    }
    assert!(!call.contains("-Terminal"), "the tree is the MSI's: {call}");
    let glob = crate::common::msi::strata_file_name("*", None, "x64");
    let step = strata_step(&text, STRATA_SCRIPT);
    assert!(step.contains(&glob), "the step does not look for {glob}");
}

/// The script's code, and where `needle` first stands in it at or after `from`.
fn strata_code() -> String {
    code_lines(&read(STRATA_SCRIPT)).join("\n")
}

/// S10f11: the instance runs on the tree the MSI laid: no hand-laid tree or record, the
/// InstallDir without the trailing backslash an MSI writes (the process filter would match
/// nothing), and the manager restarted by the install, not by the script.
#[test]
fn s10f11_the_strata_script_runs_on_the_tree_the_msi_laid() {
    let code = strata_code();
    for gone in [
        "'no earlier Strata on the runner'",
        "New-Item -Path $key",
        r#"Copy-Item -Recurse -Force "$Terminal"#,
        r#"Set-Content "$tree\hip\engine\strata.exe""#,
    ] {
        assert!(!code.contains(gone), "the script still lays `{gone}`");
    }
    assert!(
        code.lines()
            .any(|l| l.contains("$tree =") && l.contains("InstallDir") && l.contains("TrimEnd('")),
        "$tree is not the installed InstallDir without its backslash"
    );
    let made = after(&code, 0, "the manager makes Strata", "the folders' check");
    assert!(
        !code[..made].contains("Restart-Service private-ai-manager"),
        "the script restarts the manager the install must restart"
    );
}

/// S10f11: the same-version replacement, a repair, CUDA taken off and put back, the uninstall:
/// each an msiexec that is logged where the upload looks, with the instance running after.
#[test]
fn s10f11_the_strata_script_upgrades_repairs_changes_and_uninstalls_the_msi() {
    let code = strata_code();
    let upgrade = after(&code, 0, "$Upgrade`", "the upgrade's msiexec");
    let kept = after(
        &code,
        upgrade,
        "'the upgrade keeps the instance running'",
        "its instance",
    );
    let repair = *switches(&code, kept, "/f")
        .first()
        .expect("no repair after the upgrade");
    let repaired = after(
        &code,
        repair,
        "'a repair keeps the instance running'",
        "its instance",
    );
    let off = after(&code, repaired, "REMOVE=CudaFeature", "CUDA taken off");
    let taken = after(&code, off, "'CUDA is taken off alone'", "its check");
    let on = after(&code, taken, "ADDLOCAL=CudaFeature", "CUDA put back");
    let put = after(&code, on, "'CUDA is put back'", "its check");
    let uninstall = *switches(&code, put, "/x").first().expect("no uninstall");
    after(
        &code,
        uninstall,
        "'the uninstall leaves no Strata'",
        "its check",
    );
    for line in code.lines().filter(|l| l.contains("msiexec.exe")) {
        assert!(
            line.contains("/qn") && line.contains("/l*v") && line.contains("ci-"),
            "an msiexec that is not silent and logged for the upload: {line}"
        );
    }
    // An upgrade to the same MSI is a repair and proves nothing: another product is there.
    after(
        &code,
        upgrade,
        "'the upgrade installed another package'",
        "the ProductCode's check",
    );
    // A new server, not the one the msiexec left alone.
    for (from, to) in [(upgrade, kept), (repair, repaired)] {
        let line_end = code[to..].find('\n').map_or(code.len(), |i| to + i);
        assert!(
            code[from..line_end].contains(".pid -ne"),
            "no new server is asked"
        );
    }
    // The check that CUDA is refused holds only while it is not installed.
    let refused = after(&code, off, "strata-backend-not-installed", "the refusal");
    assert!(refused < on, "CUDA is installed when its refusal is asked");
    assert_eq!(
        code.matches("strata-backend-not-installed").count(),
        1,
        "the refusal is asked with CUDA installed"
    );
}

/// S10f11: the uninstall has something to remove, and leaves no service, record or tree, while
/// llama.cpp, the framework and the instances' data stay.
#[test]
fn s10f11_the_strata_script_shows_what_the_uninstall_leaves() {
    let code = strata_code();
    let put = after(&code, 0, "ADDLOCAL=CudaFeature", "CUDA put back");
    let uninstall = *switches(&code, put, "/x").first().expect("no uninstall");
    assert!(
        code[put..uninstall].contains("'an instance service stands before the uninstall'"),
        "no service stands, so none left proves nothing"
    );
    let end = after(
        &code,
        uninstall,
        "'the uninstall leaves llama.cpp and the framework'",
        "the other products",
    );
    let end = code[end..].find("} catch").map_or(code.len(), |i| end + i);
    let part = &code[uninstall..end];
    for needle in [
        "Get-Service 'strata_*'",
        "Test-Path $key",
        r"Uninstall\strata",
        "Test-Path $tree",
        "instances.running",
        r#"Test-Path "$data\config""#,
        "Get-LlamaServices",
        "private-ai-manager",
    ] {
        assert!(
            part.contains(needle),
            "after the uninstall nothing asks `{needle}`"
        );
    }
}

/// S10f11: the manager's own rule for Strata, opened by a bind beyond localhost, stands before
/// the uninstall and goes after it. A rule made by hand would not be the manager's to remove.
#[test]
fn s10f11_the_strata_script_sees_the_firewall_rule_go() {
    let rules = read("crates/manager/src/manager/firewall.rs");
    let name = "Private AI Strata instances (HIP)";
    assert!(rules.contains(name), "the manager's rule has another name");
    let code = strata_code();
    assert!(!code.contains("New-NetFirewallRule"), "a hand-made rule");
    let ask = format!("Get-NetFirewallRule -DisplayName '{name}'");
    assert!(
        code.contains(&ask) || code.contains(name),
        "nothing looks for the rule"
    );
    let stands = after(
        &code,
        0,
        "'the Strata rule of the firewall stands'",
        "the rule",
    );
    let uninstall = *switches(&code, stands, "/x").first().expect("no uninstall");
    let gone = after(
        &code,
        uninstall,
        "'the uninstall takes the rule of the firewall'",
        "its going",
    );
    for at in [stands, gone] {
        let line = code[at..].lines().next().unwrap_or_default();
        assert!(line.contains("Wait-For"), "no bounded wait: {line}");
    }
}

/// S10e: what the script must keep asking of the product, and that it takes its record and tree
/// away however it ends.
/// KF4: the two elevated tests of the opening are ignored everywhere but here.
#[test]
fn kf4_the_elevated_tests_of_the_opening_run_by_name() {
    assert_workflow_tests(
        "-p pai-manager --lib",
        &[
            "--ignored",
            "kf1_elevated_a_folder_that_denies_its_owner_is_opened",
            "kf1_elevated_the_thread_holds_no_privilege_afterwards",
        ],
    );
    // Names that match nothing end with exit code 0: the step counts what passed.
    let step = strata_step(&workflow(), "kf1_elevated_");
    let run = after(&step, 0, "kf1_elevated_", "the tests");
    let shown = after(&step, run, "Tee-Object -Variable kf1", "their output");
    let code = after(&step, shown, "$LASTEXITCODE -ne 0", "cargo's exit code");
    after(
        &step,
        code,
        r"if (-not ($kf1 -match 'test result: ok\. 2 passed')) { throw",
        "the count",
    );
}

/// KF4: the fake engine closes `home\Strata` with the Terminal's own code, as the real one does.
#[test]
fn kf4_the_fake_engine_closes_its_folder_as_the_terminal_does() {
    let fake = read(STRATA_FAKE);
    for needle in [
        "from strata_control.private_files import restrict_to_current_user",
        r#"Path(os.environ["LOCALAPPDATA"]) / "Strata""#,
        "restrict_to_current_user(closed, directory=True)",
    ] {
        assert!(fake.contains(needle), "the fake server lacks `{needle}`");
    }
}

/// KF4: the instance starts again over its closed folder, and the manager's removal takes it.
#[test]
fn kf4_the_strata_script_starts_twice_and_removes_a_closed_folder() {
    let code = strata_code();
    let closed = after(
        &code,
        0,
        r"'the engine closed home\Strata'",
        "the closed folder",
    );
    let again = after(&code, closed, "'control', 'restart'", "the second start");
    let opened = after(
        &code,
        again,
        "'the second start found its folder closed and wrote in it'",
        "the second start's own write",
    );
    let removed = after(&code, opened, "'RemoveInstance'", "the removal");
    after(&code, removed, "'the state is gone'", "the state's check");
}

/// KF4: a second instance's closed folder stands through the silent uninstall, which keeps the
/// data; the MSI's deletion script, filled in and run as SYSTEM, then leaves no `strata` folder.
#[test]
fn kf4_the_strata_script_runs_the_deletion_as_system_after_the_uninstall() {
    let code = strata_code();
    let second = after(
        &code,
        0,
        "'the second instance is up'",
        "the second instance",
    );
    let shut = after(
        &code,
        second,
        r"Expect-Closed 'the second instance closed home\Strata'",
        "its closed folder",
    );
    let uninstall = after(&code, shut, "Invoke-Msi 'uninstall'", "the uninstall");
    after(&code, 0, "function Expect-Closed", "the shared check");
    after(
        &code,
        0,
        r"Expect-Closed 'the engine closed home\Strata'",
        "the first one's",
    );
    let kept = after(
        &code,
        uninstall,
        "'the silent uninstall keeps the closed folder'",
        "the data's check",
    );
    let script = after(&code, kept, "msi-check-data-roots.ps1", "the script");
    let end = code.rfind("finally {").expect("a finally block");
    assert!(script < end, "the deletion is in the cleanup");
    let part = &code[script..end];
    for needle in [
        r#"Replace("'{ROOTS}'", "'private-ai'")"#,
        r#"Replace("'{DELETE}'", "'private-ai\strata'")"#,
        "-User 'SYSTEM'",
        "0 S-1-5-18",
        "'the deletion as SYSTEM leaves no strata folder'",
    ] {
        assert!(part.contains(needle), "the deletion lacks `{needle}`");
    }
}

#[test]
fn s10e_the_strata_script_drives_the_whole_life_and_cleans_up() {
    let script = read(STRATA_SCRIPT);
    let code = code_lines(&script).join("\n");
    for needle in [
        "CreateServerProfileNamed",
        "strata-backend-not-installed",
        "CreateModelProfileInEngine",
        "CreateInstance",
        "'control', 'start'",
        r"NT SERVICE\strata_",
        "/health",
        "api/logs/instance/",
        "'control', 'restart'",
        "'control', 'stop'",
        "RemoveInstance",
        "llama.cpp_",
    ] {
        assert!(code.contains(needle), "the script lacks `{needle}`");
    }
    let cleanup = &code[code.rfind("finally {").expect("a finally block")..];
    for needle in [r"HKLM:\Software\strata", "$tree", "Remove-LocalUser"] {
        assert!(cleanup.contains(needle), "the cleanup lacks `{needle}`");
    }
    let fake = read(STRATA_FAKE);
    for needle in ["--owner-fd", "STRATA_OWNER_ATTEST_KEY", "/health"] {
        assert!(fake.contains(needle), "the fake server lacks `{needle}`");
    }
}

/// GW8h: a request through the gateway stops one engine and starts the other,
/// both ways, and what it needed is taken back however it ends.
#[test]
fn gw8h_the_strata_script_switches_engines_through_the_gateway() {
    let code = code_lines(&read(STRATA_SCRIPT)).join("\n");
    let at = code
        .find("SwitchStay")
        .expect("the switch does not wait for the default stay");
    for needle in [
        "'a request for Strata stops llama.cpp and is answered'",
        "'a request for llama.cpp brings it back'",
        "'the two engines are never up together'",
    ] {
        assert!(code[at..].contains(needle), "the script lacks `{needle}`");
    }
    // Run 51832708146: the switch reused the name, which the end of the script matches with.
    assert_eq!(code.matches("$row = ").count(), 1, "$row is set twice");
    let undo = &code[at + code[at..].find("finally {").expect("the switch's undo")..];
    for needle in [
        "'gateway', 'off'",
        "'gateway-start', $llamaId, 'off'",
        "'instance', 'group', $llamaId",
        "'instance-profile', 'remove'",
        "'model-profile', 'delete'",
    ] {
        assert!(undo.contains(needle), "the undo lacks `{needle}`");
    }
    let fake = read(STRATA_FAKE);
    for needle in ["/v1/models", "/v1/chat/completions"] {
        assert!(fake.contains(needle), "the fake server lacks `{needle}`");
    }
}

/// GW8a, what only Windows shows: a port held by a foreign listener stays `activating`, a Stop
/// ends that load, and a restart is never read `inactive`.
#[test]
fn gw8a_the_strata_script_checks_loading_and_restarting() {
    let script = read(STRATA_SCRIPT);
    let code = code_lines(&script).join("\n");
    for needle in [
        "ci-hold",
        "http.server",
        "'a foreign listener stays activating'",
        "'a stop ends a loading instance'",
        "'a restart never reads inactive'",
        "'the manager says active' ([bool](Wait-For",
    ] {
        assert!(code.contains(needle), "the script lacks `{needle}`");
    }
    let fake = read(STRATA_FAKE);
    assert!(fake.contains("ci-hold"), "the fake server cannot hold back");
}

/// GW8b: the restart's sampling fails without the pending gate, which reads
/// `deactivating` while the first stop is under way; and two Restarts in a row,
/// the first stop held long enough for the second to meet it, leave the
/// instance running.
#[test]
fn gw8b_the_strata_script_restarts_twice_and_refuses_deactivating() {
    let script = read(STRATA_SCRIPT);
    let code = code_lines(&script).join("\n");
    let sampled = code
        .lines()
        .find(|l| l.contains("'a restart never reads inactive'"))
        .expect("the sampling's expectation");
    for needle in ["-notcontains 'inactive'", "-notcontains 'deactivating'"] {
        assert!(sampled.contains(needle), "the sampling lacks `{needle}`");
    }
    for needle in ["ci-slow-stop", "'two restarts in a row leave it running'"] {
        assert!(code.contains(needle), "the script lacks `{needle}`");
    }
    let fake = read(STRATA_FAKE);
    assert!(
        fake.contains("ci-slow-stop"),
        "the fake server cannot stop slowly"
    );
}

/// GW8b: the stand-in is a launcher whose child listens and has a child of its
/// own that outlives a clean stop; the tree is gone when the service reads
/// stopped, and when the service's `pai-manager` is killed.
#[test]
fn gw8b_the_strata_script_shows_the_whole_tree_gone() {
    let fake = read(STRATA_FAKE);
    for needle in [
        "subprocess.Popen",
        "CI_FAKE_CHILD",
        "straggler",
        "time.sleep(",
    ] {
        assert!(fake.contains(needle), "the fake server lacks `{needle}`");
    }
    let script = read(STRATA_SCRIPT);
    let code = code_lines(&script).join("\n");
    for needle in [
        "'the tree is a child with a child'",
        "'no process left'",
        "Stop-Process -Id $service.ProcessId",
        "'the tree dies with pai-manager'",
    ] {
        assert!(code.contains(needle), "the script lacks `{needle}`");
    }
}

const GATEWAY_SCRIPT: &str = "installer/ci/gateway.ps1";

/// GW8g: the gateway of the installed products, with a second build of the
/// framework's MSI as the upgrade.
#[test]
fn gw8g_the_workflow_runs_the_gateway_s_checks_over_a_second_build() {
    let text = workflow();
    let installed = after(&text, 0, "xtask -- install", "xtask install");
    let build = after(&text, installed, "xtask -- package pai", "the second build");
    let at = after(&text, build, GATEWAY_SCRIPT, "the gateway script");
    after(&text, at, "ci-uninstall-framework.log", "the uninstall");
    let line = text[at..].lines().next().unwrap_or_default();
    for needle in ["-Upgrade", "-Logs", "-Member"] {
        assert!(line.contains(needle), "{line}");
    }
}

/// GW8g: the runs that install the service again, with the gateway on and off.
#[test]
fn gw8g_the_gateway_script_checks_the_switch_across_repairs_and_an_upgrade() {
    let code = code_lines(&read(GATEWAY_SCRIPT)).join("\n");
    for needle in [
        "'a repair keeps it on'",
        "'an upgrade keeps it on'",
        "'a repair keeps it off'",
        "'pai gateway off'",
        "'key', 'delete'",
    ] {
        assert!(code.contains(needle), "the script lacks `{needle}`");
    }
}

/// FW1: a failed wait for the open port skips the reset of its own block, so the cleanup puts the
/// bind back on localhost: before the key goes, or every interface has a gateway that asks for none,
/// and while the gateway is still on.
#[test]
fn fw1_the_gateway_script_s_cleanup_puts_the_bind_back_on_localhost() {
    let code = code_lines(&read(GATEWAY_SCRIPT)).join("\n");
    let cleanup = &code[code.rfind("finally {").expect("a finally block")..];
    let reset = cleanup
        .find("'gateway-listen', '--bind', 'localhost', '--port', '23600'")
        .expect("the cleanup leaves the gateway's bind as it is");
    let key = cleanup.find("'key', 'delete'").expect("the key's deletion");
    assert!(reset < key, "the bind is reset after the key is deleted");
    let off = cleanup.find("'gateway', 'off'").expect("the switch-off");
    assert!(reset < off, "the bind is reset after the switch-off");
}

/// The tests that run the MSI's stop and start scripts are Windows-only, so nothing but this
/// workflow runs them on GitHub.
#[test]
fn the_workflow_runs_the_tests_of_the_instance_scripts() {
    let text = workflow();
    let mut lines = text.lines().map(str::trim);
    lines
        .find(|l| {
            l.starts_with("cargo test -p xtask ")
                && l.split_whitespace().any(|w| w == "_script_run_")
        })
        .unwrap_or_else(|| panic!("{WORKFLOW}: no `cargo test -p xtask` line runs _script_run_"));
    let next = lines.next().unwrap_or_default();
    assert!(
        next.contains("$LASTEXITCODE") && next.contains("throw"),
        "a red test does not fail the step: {next}"
    );
}

/// The step that uninstalls both products, cut at the framework's `msiexec /x` and at the engine's.
fn around_the_framework_uninstall(text: &str) -> (String, String) {
    let step = steps(text)
        .into_iter()
        .find(|s| s[0].contains("Uninstall both"))
        .expect("the uninstall step")
        .join("\n");
    let uninstalls = switches(&step, 0, "/x");
    assert_eq!(uninstalls.len(), 2, "one msiexec /x for each product");
    (
        step[..uninstalls[0]].to_string(),
        step[uninstalls[0]..uninstalls[1]].to_string(),
    )
}

/// FW1: the framework's uninstall leaves none of its firewall rules.
#[test]
fn fw1_the_workflow_fails_on_a_firewall_rule_the_framework_uninstall_left() {
    let (_, after_it) = around_the_framework_uninstall(&workflow());
    let look = after_it
        .find("Get-NetFirewallRule -DisplayName 'Private AI*'")
        .expect("nothing looks for the rules after the framework's uninstall");
    assert!(
        after_it[look..]
            .lines()
            .any(|l| l.contains("throw") && l.contains("firewall")),
        "a rule left does not fail the step"
    );
}

/// FW1: every bind is back on localhost by then, so no rule is open: one is made under a name of
/// the framework's, or the check after the uninstall would pass with nothing removed.
#[test]
fn fw1_the_workflow_has_a_firewall_rule_to_remove_at_the_framework_uninstall() {
    let (before, _) = around_the_framework_uninstall(&workflow());
    assert!(
        before.contains("New-NetFirewallRule -DisplayName 'Private AI "),
        "no rule of the framework stands before its uninstall"
    );
}

const MODELS_SCRIPT: &str = "installer/ci/models_folder.ps1";

/// NS6w-2: the installed products save the models folder, on the Python of the Terminal the
/// Strata step unpacks, before the repair that leaves llama.cpp's record and pool apart.
#[test]
fn ns6w2_the_workflow_saves_the_models_folder_through_the_installed_framework() {
    let text = workflow();
    let terminal = after(&text, 0, STRATA_SCRIPT, "the Terminal is unpacked");
    let at = after(&text, terminal, MODELS_SCRIPT, "the models folder script");
    after(
        &text,
        at,
        "ci-repair-llama.cpp-pair.log",
        "the second engine repair",
    );
    let open = text[..at].rfind("\n      - ").unwrap_or(0);
    let close = text[at..].find("\n      - ").map_or(text.len(), |i| at + i);
    let step = &text[open..close];
    for needle in [
        "timeout-minutes:",
        r"strata-terminal\python",
        "$LASTEXITCODE",
    ] {
        assert!(
            step.contains(needle),
            "the models folder step lacks `{needle}`"
        );
    }
}

/// NS6w-2: what the script must keep asking of the product, and what it cleans up.
#[test]
fn ns6w2_the_models_folder_script_asks_every_refusal_and_cleans_up() {
    let script = read(MODELS_SCRIPT);
    let code = code_lines(&script).join("\n");
    for needle in [
        "New-LocalUser",
        "-Group pai ",
        "pipe_call.py",
        "SetNodeSetting",
        "node-models-dir-services-no-read",
        "node-models-dir-link",
        "node-models-dir-not-local",
        r"\\localhost\c$",
        "mklink /J",
        "0x1F",
        "S-1-5-80-0:(OI)(CI)M",
        ".Sddl",
        "Get-FileHash",
        "ModelFiles",
        "'node', 'set', 'models-dir'",
        "'--delete-files', 'all'",
        "pai says what it did with the file",
    ] {
        assert!(code.contains(needle), "the script lacks `{needle}`");
    }
    let cleanup = &code[code.rfind("finally {").expect("a finally block")..];
    for needle in ["'models-dir'", "Remove-LocalUser", "rmdir"] {
        assert!(cleanup.contains(needle), "the cleanup lacks `{needle}`");
    }
}

const ROOTS_SCRIPT: &str = "installer/ci/data_roots.ps1";
const PROBE_WXS: &str = "installer/ci/environment_probe.wxs";

/// DG3: the manager's check of the machine folders reads real owners and rights on Windows alone.
/// DG6: so does a child process find the machine's folder whatever its variables name.
#[test]
fn dg4_the_windows_tests_of_the_folders_check_run_in_the_workflow() {
    assert_workflow_tests("-p pai-manager --lib", &["dg3", "dg6"]);
}

/// The place in the workflow of the one step that runs `phase` of the folders' script.
fn roots_step(text: &str, phase: &str) -> usize {
    let call = format!("{ROOTS_SCRIPT} -Phase {phase} ");
    let found: Vec<_> = steps(text)
        .into_iter()
        .map(|s| s.join("\n"))
        .filter(|s| s.contains(&call))
        .collect();
    assert_eq!(found.len(), 1, "{WORKFLOW}: steps that run `{call}`");
    // The script runs msiexec out of the sight of the test on every msiexec step.
    let minutes = found[0]
        .lines()
        .find_map(|l| l.strip_prefix("        timeout-minutes: "))
        .and_then(|m| m.trim().parse::<u32>().ok());
    assert!(
        minutes.is_some_and(|m| (1..=30).contains(&m)),
        "{phase}: {minutes:?}"
    );
    let ran = found[0].find(&call).expect("the call");
    assert!(
        found[0][ran..]
            .lines()
            .nth(1)
            .is_some_and(|l| l.contains("$LASTEXITCODE") && l.contains("throw")),
        "{phase}: a failed expectation does not fail the step"
    );
    text.find(&call).expect("the call")
}

/// DG4: each phase stands where the runner is in the state it needs: nothing installed; just
/// installed; a second build to upgrade to, before the repair that leaves llama.cpp's record and
/// pool apart; everything uninstalled and checked, the logs still to upload.
#[test]
fn dg4_the_workflow_runs_each_phase_of_the_folders_check_in_its_place() {
    let text = workflow();
    let alone = after(&text, 0, "must be installed first", "the framework alone");
    let install = after(&text, alone, "xtask -- install", "xtask install");
    let checked = after(&text, install, "- name: Check the installed", "the check");
    let repair = after(&text, checked, "- name: Repair both", "the repair");
    let gateway = after(&text, repair, GATEWAY_SCRIPT, "the gateway script");
    let pair = after(&text, gateway, "ci-repair-llama.cpp-pair.log", "the pair");
    let gone = after(&text, pair, "ci-uninstall-llama.cpp.log", "the uninstall");
    let upload = after(&text, gone, "actions/upload-artifact@", "the upload");
    for (phase, from, to) in [
        ("first", alone, install),
        ("installed", checked, repair),
        ("refused", gateway, pair),
        ("uninstall", gone, upload),
    ] {
        let at = roots_step(&text, phase);
        assert!(from < at && at < to, "{phase} is out of its place");
    }
    let refused = roots_step(&text, "refused");
    assert!(
        text[gateway..refused].contains("xtask -- package pai"),
        "no build of the framework's MSI that is not the installed one"
    );
}

/// DG4: what the script must keep asking of the product.
#[test]
fn dg4_the_folders_script_asks_each_thing_of_the_design() {
    let code = code_lines(&read(ROOTS_SCRIPT)).join("\n");
    for name in [
        // first
        "a root another account made refuses the first install",
        "a root that is a link refuses the first install",
        // installed
        "SYSTEM or the Administrators own the roots and their folders",
        "a standard account can add nothing to the roots",
        // refused
        "a repair is refused",
        "an upgrade is refused",
        "the installed release still answers",
        "the manager does not run over a refused root",
        "handed back, the manager starts by itself",
        "handed back, the upgrade passes",
        // uninstall
        "a root another account made refuses the framework",
        "an uninstall over refused roots goes through",
        "an uninstall over refused roots keeps what they hold",
        "the deletion as SYSTEM keeps a refused root",
        "the deletion as SYSTEM deletes a good root",
    ] {
        let expectation = format!("Expect '{name}'");
        assert!(code.contains(&expectation), "no `{expectation}`");
    }
    // 1603 is any fatal error: the script's own message, with the folder, proves the refusal.
    for needle in ["1603", "Refused: the folder ", "mklink /J", "Get-FileHash"] {
        assert!(code.contains(needle), "the script lacks `{needle}`");
    }
}

/// DG4: the SCM starts the manager again once the root is handed back, not the script.
#[test]
fn dg4_the_folders_script_leaves_the_manager_s_start_to_the_scm() {
    let code = code_lines(&read(ROOTS_SCRIPT)).join("\n");
    let (_, rest) = code
        .split_once("Expect 'the manager does not run over a refused root'")
        .expect("the refused manager");
    let (between, _) = rest
        .split_once("Expect 'handed back, the manager starts by itself'")
        .expect("the manager handed back");
    for start in ["Start-Service", "Restart-Service", "sc.exe start"] {
        assert!(!between.contains(start), "`{start}` starts the manager");
    }
}

/// DG4: the steps after a phase find the owners, the account and the environment as they were.
#[test]
fn dg4_the_folders_script_takes_back_what_it_changed() {
    let code = code_lines(&read(ROOTS_SCRIPT)).join("\n");
    assert!(code.contains("New-LocalUser"), "no standard account");
    let cleanup = &code[code.rfind("finally {").expect("a finally block")..];
    for needle in ["Restore-Owners", "Remove-LocalUser", "Remove-Marker"] {
        assert!(cleanup.contains(needle), "the cleanup lacks `{needle}`");
    }
}

/// DG9: what SYSTEM's programs get through the installers' starter. A package of the job's own
/// runs `set` through it, with the DLL the job built, after the upload so that a bad answer skips
/// no other step.
#[test]
fn dg9_the_workflow_runs_the_probe_with_the_job_s_own_starter() {
    let text = workflow();
    let upload = after(&text, 0, "actions/upload-artifact@", "the upload");
    let at = roots_step(&text, "environment");
    assert!(upload < at, "the probe is before the upload");
    let start = text[..at].rfind("\n      - ").expect("its step");
    let step = text[at..]
        .find("\n      - ")
        .map_or(&text[start..], |end| &text[start..at + end]);
    // Where xtask leaves it, with the runner's build root.
    let built = crate::common::msi::starter_build(Path::new("build/windows")).dll;
    let dll = built.to_string_lossy().replace('\\', "/");
    let condition = format!("if: ${{{{ !cancelled() && hashFiles('{dll}') != '' }}}}");
    assert!(step.contains(&condition), "no `{condition}`");
    assert!(
        step.contains("-Starter ") && step.replace('\\', "/").contains(&format!("$PWD/{dll}")),
        "the step does not give the script the built DLL: {step}"
    );
}

#[test]
fn dg9_the_probe_starts_set_through_the_starter_and_notes_wixquietexec() {
    let wxs = read(PROBE_WXS);
    for needle in [
        r#"<Binary Id="PaiMsi" SourceFile="$(var.StarterDll)" />"#,
        r#"<CustomAction Id="PrintSystemEnvironment" BinaryRef="PaiMsi" DllEntry="RunClean" Execute="deferred" Impersonate="no" Return="check" />"#,
        r#"<CustomAction Id="PrintQuietEnvironment" BinaryRef="Wix4UtilCA_X64" DllEntry="WixQuietExec" Execute="deferred" Impersonate="no" Return="ignore" />"#,
        r#"cmd.exe&quot; /d /c echo ci-probe system begin&amp; (set&amp; "#,
        r#"cmd.exe&quot; /d /c echo ci-probe quiet begin&amp; (set&amp; "#,
    ] {
        assert!(wxs.contains(needle), "the probe lacks `{needle}`");
    }
    for gone in [r#"Execute="immediate""#, "ci-probe user"] {
        assert!(!wxs.contains(gone), "the probe still has `{gone}`");
    }
}

#[test]
fn dg9_the_folders_script_asks_the_starter_s_list_of_system() {
    let code = code_lines(&read(ROOTS_SCRIPT)).join("\n");
    assert!(
        !code.contains("CI_PROBE_PROCESS"),
        "CI_PROBE_PROCESS is left"
    );
    assert!(code.contains("[string]$Starter"), "no -Starter");
    let phase = roots_function("Test-Environment");
    for needle in [
        "environment_probe.wxs",
        "StarterDll=$Starter",
        // The persistent one, of the installing user.
        "SetEnvironmentVariable($markers[0], 'ci', 'User')",
        r"crates\msi\src\lib.rs",
        "Get-ProbeNames ",
        // Windows' own folders, not what the variables say.
        "GetFolderPath(",
        "Get-ProbeNote ",
        "Get-ProbeFault ",
        // The probe installed, names were read and the answer is good.
        "Expect 'SYSTEM gets the variables we wrote alone' ($exit -eq 0 -and $names.Count -gt 0 -and -not $fault) ",
    ] {
        assert!(phase.contains(needle), "the phase lacks `{needle}`");
    }
}

/// A function of the folders' script, to the brace that closes it at the start of a line.
fn roots_function(name: &str) -> String {
    let code = code_lines(&read(ROOTS_SCRIPT)).join("\n");
    let (_, rest) = code
        .split_once(&format!("\nfunction {name}"))
        .unwrap_or_else(|| panic!("the script has no {name}"));
    rest.split("\n}").next().unwrap_or_default().to_string()
}

/// DG4: the framework's uninstall over a refused root deletes an instance's service and writes no
/// record of it. Only an automatic instance would be recorded, and the engine's own uninstall
/// would hide a service left behind.
#[test]
fn dg4_the_uninstall_over_refused_roots_has_an_automatic_instance_to_forget() {
    let phase = roots_function("Test-Uninstall");
    let mut at = 0;
    for needle in [
        "Expect 'there is one instance, not in the boot record'",
        "-StartupType Automatic",
        // A service says Stopped just before its process ends, which may still write.
        ".ProcessId",
        "Stop-Service ",
        "Expect 'the processes of the services have ended'",
        "Get-Files $roots",
        "Invoke-Msi 'uninstall-framework'",
        "Expect 'the framework takes the service of the instance away'",
        "Invoke-Msi 'uninstall-engine'",
        "Get-Changes ",
        "Expect 'an uninstall over refused roots keeps what they hold'",
    ] {
        at += phase[at..]
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` missing or out of order"));
    }
    // It passed over a file that was added.
    let code = code_lines(&read(ROOTS_SCRIPT)).join("\n");
    assert!(!code.contains("Get-Lost"), "Get-Lost is still used");
}

/// The Strata script's `Invoke-Msi`, RUN with a fake msiexec.
#[cfg(windows)]
mod strata_script_run {
    use super::*;

    /// Loads `Invoke-Msi` and `Expect` of `-Script`, and answers for each exit code whether a run of
    /// msiexec that ends with it fails the job. `Start-Process` is a fake: nothing else may run.
    const HARNESS: &str = r#"
param([string]$Script)
$ErrorActionPreference = 'Stop'
$ast = [Management.Automation.Language.Parser]::ParseFile($Script, [ref]$null, [ref]$null)
foreach ($name in 'Expect', 'Invoke-Msi') {
  $function = @($ast.FindAll({ $args[0] -is [Management.Automation.Language.FunctionDefinitionAst] -and $args[0].Name -eq $name }, $true))
  if ($function.Count -ne 1) { throw "the script has no one function $name" }
  foreach ($c in $function[0].FindAll({ $args[0] -is [Management.Automation.Language.CommandAst] }, $true)) {
    if ('Start-Process', 'Expect', 'Write-Host' -notcontains $c.GetCommandName()) { throw "REFUSED, not known to be harmless: $c" }
  }
  . ([scriptblock]::Create($function[0].Extent.Text))
}
function Start-Process($FilePath, [switch]$PassThru, $ArgumentList) {
  if ($FilePath -ne 'msiexec.exe') { throw "REFUSED: $FilePath" }
  $p = [pscustomobject]@{ Handle = 0; ExitCode = $script:code }
  $p | Add-Member -PassThru ScriptMethod WaitForExit { $true }
}
$Logs = 'none'
$said = foreach ($code in 0, 1603, 3010) {
  $script:code = $code
  $script:failed = @()
  try { Invoke-Msi 'case' '/i none' 6>$null } catch {
    if ("$_" -notlike 'cannot go on after:*') { throw }
  }
  "$code $(if ($script:failed.Count) { 'fails' } else { 'passes' })"
}
$said -join ', '
"#;

    /// Exit 0 alone passes, as in the other two MSIs' CI (the workflow, gateway.ps1,
    /// data_roots.ps1): a 3010 is a file left in use.
    #[test]
    fn s10f11_the_strata_script_run_fails_the_job_on_any_msiexec_exit_but_0() {
        let dir = std::env::temp_dir().join(format!("xtask-s10f11-msi-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("harness.ps1"), HARNESS).unwrap();
        let out = std::process::Command::new("pwsh")
            .args(["-NoProfile", "-NonInteractive"])
            .args(["-ExecutionPolicy", "Bypass", "-File"])
            .arg(dir.join("harness.ps1"))
            .arg("-Script")
            .arg(repo().join(STRATA_SCRIPT))
            .output()
            .expect("pwsh");
        let _ = std::fs::remove_dir_all(&dir);
        let said = String::from_utf8_lossy(&out.stdout);
        let failed = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}{failed}");
        assert_eq!(said.trim(), "0 passes, 1603 fails, 3010 fails");
    }
}

/// Functions of the folders' script that only compute, RUN over fixtures by the PowerShell the
/// workflow uses. Their names hold `_script_run_`, the filter the workflow runs.
#[cfg(windows)]
mod roots_script_run {
    use super::*;

    /// Loads the function `-Name` of `-Script`, those named `Get-Probe*`, which may share their
    /// reading of the log, and `$markers`; prints as JSON what `-Name` answers to each case of
    /// `cases.json`, a list of its arguments, each a list of lines. Refuses a function that could
    /// reach the machine.
    const HARNESS: &str = r#"
param([string]$Script, [string]$Name, [string]$Cases)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$ast = [Management.Automation.Language.Parser]::ParseFile($Script, [ref]$null, [ref]$null)
$functions = @($ast.FindAll({ $args[0] -is [Management.Automation.Language.FunctionDefinitionAst] -and ($args[0].Name -eq $Name -or $args[0].Name -like 'Get-Probe*') }, $true))
if ($functions.Name -notcontains $Name) { throw "the script has no function $Name" }
$harmless = @('Where-Object', 'ForEach-Object', 'Select-Object', 'Sort-Object', 'Compare-Object', 'Select-String') + $functions.Name
$markers = @('CI_PROBE_USER')
foreach ($function in $functions) {
  foreach ($c in $function.FindAll({ $args[0] -is [Management.Automation.Language.CommandAst] }, $true)) {
    if ($harmless -notcontains $c.GetCommandName()) { throw "REFUSED, not known to be harmless: $c" }
  }
  . ([scriptblock]::Create($function.Extent.Text))
}
$said = foreach ($case in (Get-Content -Raw $Cases | ConvertFrom-Json -NoEnumerate)) {
  $lists = @(foreach ($list in $case) { , [string[]]@($list) })
  (& $Name @lists) -join "`n"
}
ConvertTo-Json -Compress -InputObject @($said)
"#;

    /// What the function `name` answers to each case, its lines joined.
    fn ask(name: &str, cases: &[Vec<Vec<String>>]) -> Vec<String> {
        // Tests run in parallel and some ask the same function: a folder for each call.
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = std::process::id();
        let dir = std::env::temp_dir().join(format!("xtask-dg4-{name}-{id}-{call}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("harness.ps1"), HARNESS).unwrap();
        let text = serde_json::to_string(cases).unwrap();
        std::fs::write(dir.join("cases.json"), text).unwrap();
        let out = std::process::Command::new("pwsh")
            .args(["-NoProfile", "-NonInteractive"])
            .args(["-ExecutionPolicy", "Bypass", "-File"])
            .arg(dir.join("harness.ps1"))
            .arg("-Script")
            .arg(repo().join(ROOTS_SCRIPT))
            .args(["-Name", name, "-Cases"])
            .arg(dir.join("cases.json"))
            .output()
            .expect("pwsh");
        let _ = std::fs::remove_dir_all(&dir);
        let said = String::from_utf8_lossy(&out.stdout);
        let failed = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}{failed}");
        let answers: Vec<String> = serde_json::from_str(said.trim()).expect(&said);
        assert_eq!(answers.len(), cases.len(), "{said}");
        answers
    }

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|l| l.to_string()).collect()
    }

    /// `Get-Changes <before> <now>`, two listings of `<hash> <path>`: a line for each file gone,
    /// changed or added, with its path; nothing when they are the same.
    #[test]
    fn dg4_the_folders_script_run_names_every_file_gone_changed_or_added() {
        let two = lines(&[r"AA C:\r\a.ini", r"BB C:\r\b.ini"]);
        let said = ask(
            "Get-Changes",
            &[
                vec![two.clone(), two.clone()],
                vec![two.clone(), lines(&[r"AA C:\r\a.ini"])],
                vec![two.clone(), lines(&[r"AA C:\r\a.ini", r"CC C:\r\b.ini"])],
                vec![
                    two.clone(),
                    lines(&[
                        r"AA C:\r\a.ini",
                        r"BB C:\r\b.ini",
                        r"DD C:\r\instances.boot",
                    ]),
                ],
                vec![two, vec![]],
                vec![vec![], lines(&[r"DD C:\r\instances.boot"])],
            ],
        );
        assert_eq!(said[0], "", "the same files");
        for (case, named) in [
            (1, &["b.ini"][..]),
            (2, &["b.ini"]),
            (3, &["instances.boot"]),
            (4, &["a.ini", "b.ini"]),
            (5, &["instances.boot"]),
        ] {
            for file in ["a.ini", "b.ini", "instances.boot"] {
                assert_eq!(
                    said[case].contains(file),
                    named.contains(&file),
                    "case {case}, {file}: {}",
                    said[case]
                );
            }
        }
    }

    const SYSTEM: &str = "S-1-5-18";
    const MARKER: &str = "CI_PROBE_USER";
    /// Windows' folder, the machine's data folder and Program Files, as Windows gives them.
    const FOLDERS: [&str; 3] = [r"C:\WINDOWS", r"C:\ProgramData", r"C:\Program Files"];

    /// The names `Get-ProbeNames` reads from the starter's source.
    fn names() -> Vec<String> {
        let source = read("crates/msi/src/lib.rs");
        let source = source.lines().map(str::to_string).collect();
        let said = ask("Get-ProbeNames", &[vec![source]]);
        said[0].lines().map(str::to_string).collect()
    }

    /// The value the starter gives `name`, the folders written in another case.
    fn value(name: &str) -> &'static str {
        match name {
            "SystemDrive" => "C:",
            "SystemRoot" | "windir" => r"C:\Windows",
            "ComSpec" => r"C:\Windows\System32\cmd.exe",
            "Path" => r"C:\Windows\System32",
            "PSModulePath" => r"C:\Windows\System32\WindowsPowerShell\v1.0\Modules",
            "TEMP" | "TMP" => r"C:\Windows\SystemTemp",
            "ProgramData" | "ALLUSERSPROFILE" => r"C:\ProgramData",
            "ProgramFiles" => r"C:\Program Files",
            _ => ".COM;.EXE",
        }
    }

    fn variables(names: &[String]) -> Vec<String> {
        names.iter().map(|n| format!("{n}={}", value(n))).collect()
    }

    /// The variables with `name` set to `value`, added when it is not there.
    fn with(names: &[String], name: &str, value: &str) -> Vec<String> {
        let mut all = variables(names);
        all.retain(|v| !v.starts_with(&format!("{name}=")));
        all.push(format!("{name}={value}"));
        all
    }

    /// One answer of the probe: `set` and `whoami`, each line numbered, between two lines of its
    /// own. The starter (`system`) logs lines as they are; WixQuietExec (`quiet`) writes its name
    /// before each.
    fn answer(who: &str, sid: &str, variables: &[String]) -> Vec<String> {
        let mut said = vec![format!("ci-probe {who} begin")];
        said.extend((1..).zip(variables).map(|(n, v)| format!("{n}:{v}")));
        let last = variables.len() + 1;
        said.push(format!(r#"{last}:"nt authority\somebody","{sid}""#));
        said.push(format!("ci-probe {who} end"));
        let by = if who == "quiet" {
            "WixQuietExec:  "
        } else {
            ""
        };
        said.iter().map(|l| format!("{by}{l}")).collect()
    }

    /// A log with these answers. It holds the command lines too, which are no answer.
    fn log(parts: &[Vec<String>]) -> Vec<String> {
        let mut all = lines(&[
            "Property(S): PrintQuietEnvironment = cmd.exe /d /c echo ci-probe quiet begin& set& whoami& echo ci-probe quiet end",
            "CustomActionData=cmd.exe /d /c echo ci-probe system begin& set& whoami& echo ci-probe system end",
        ]);
        all.extend(parts.concat());
        all.push("MainEngineThread is returning 0".to_string());
        all
    }

    /// `Get-ProbeFault <log> <names> <folders>` for each log.
    fn faults(names: &[String], logs: Vec<Vec<String>>) -> Vec<String> {
        let cases: Vec<_> = logs
            .into_iter()
            .map(|l| vec![l, names.to_vec(), lines(&FOLDERS)])
            .collect();
        ask("Get-ProbeFault", &cases)
    }

    #[test]
    fn dg9_the_folders_script_run_reads_the_names_from_the_starter_s_source() {
        let names = names();
        // One on the line of its bracket, two below it.
        for name in ["ALLUSERSPROFILE", "PATHEXT", "PSModulePath", "windir"] {
            assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
        }
        assert_eq!(names.len(), 12, "{names:?}");
    }

    #[test]
    fn dg9_the_folders_script_run_passes_the_exact_list_alone() {
        let names = names();
        let good = answer("system", SYSTEM, &variables(&names));
        let temp = answer("system", SYSTEM, &with(&names, "TEMP", r"C:\Windows\Temp"));
        let prompt = answer("system", SYSTEM, &with(&names, "PROMPT", "$P$G"));
        let said = faults(&names, vec![log(&[good]), log(&[temp]), log(&[prompt])]);
        assert_eq!(said, ["", "", ""]);
    }

    #[test]
    fn dg9_the_folders_script_run_fails_a_name_too_many_and_a_name_missing() {
        let names = names();
        let mut logs = vec![];
        let extra = [MARKER, "FOO", "ProgramFiles(x86)"];
        for name in extra {
            logs.push(log(&[answer("system", SYSTEM, &with(&names, name, "ci"))]));
        }
        for name in &names {
            let mut left = variables(&names);
            left.retain(|v| !v.starts_with(&format!("{name}=")));
            logs.push(log(&[answer("system", SYSTEM, &left)]));
        }
        let said = faults(&names, logs);
        let named = extra.iter().map(|n| n.to_string()).chain(names.clone());
        for (fault, name) in said.iter().zip(named) {
            assert!(fault.contains(&name), "{name}: `{fault}`");
        }
    }

    #[test]
    fn dg9_the_folders_script_run_fails_a_folder_that_is_not_windows_own() {
        let names = names();
        let mut wrong: Vec<(&str, &str)> = names
            .iter()
            .filter(|n| *n != "PATHEXT")
            .map(|n| (n.as_str(), r"D:\elsewhere"))
            .collect();
        wrong.push(("Path", r"C:\Windows\System32;D:\elsewhere"));
        let logs = wrong
            .iter()
            .map(|(n, v)| log(&[answer("system", SYSTEM, &with(&names, n, v))]))
            .collect();
        for (fault, (name, value)) in faults(&names, logs).iter().zip(wrong) {
            assert!(fault.contains(name), "{name}={value}: `{fault}`");
        }
    }

    #[test]
    fn dg9_the_folders_script_run_fails_another_account_and_a_cut_answer() {
        let names = names();
        let good = answer("system", SYSTEM, &variables(&names));
        let mut unnamed = good.clone();
        unnamed.remove(unnamed.len() - 2);
        let other = answer("system", "S-1-5-21-1-2-3-500", &variables(&names));
        let quiet = answer("quiet", SYSTEM, &variables(&names));
        let said = faults(
            &names,
            vec![
                log(&[other]),
                log(&[unnamed]),
                log(&[good[..good.len() - 1].to_vec()]),
                log(&[]),
                log(&[quiet]),
            ],
        );
        for (case, fault) in said.iter().enumerate() {
            assert!(!fault.is_empty(), "case {case} passed");
        }
        assert!(said[0].contains("S-1-5-21-1-2-3-500"), "{}", said[0]);
    }

    /// Lines of Windows Installer's own, as a verbose log has them.
    const INSTALLER: [&str; 3] = [
        "MSI (s) (C0:74) [12:12:04:567]: Executing op: ActionStart(Name=PrintQuietEnvironment,,)",
        "MSI (s) (C0:74) [12:12:04:568]: Executing op: CustomActionSchedule(Action=PrintQuietEnvironment,ActionType=3137,Source=BinaryData,Target=WixQuietExec,)",
        "MSI (s) (C0:68) [12:12:04:569]: Invoking remote custom action. DLL: C:\\Windows\\Installer\\MSI830B.tmp, Entrypoint: RunClean",
    ];

    /// The installer writes its log while the probe's lines are still coming in.
    #[test]
    fn dg9_the_folders_script_run_passes_installer_lines_among_the_probe_s() {
        let names = names();
        let good = answer("system", SYSTEM, &variables(&names));
        // After the begin line, between two variables, before whoami's line, before the end line.
        let logs = [1, 4, good.len() - 2, good.len() - 1].map(|at| {
            let mut among = good.clone();
            among.splice(at..at, lines(&INSTALLER));
            log(&[among, lines(&INSTALLER)])
        });
        assert_eq!(faults(&names, logs.to_vec()), ["", "", "", ""]);
    }

    /// Guard: a variable that only looks like a line of the installer's is still one too many.
    #[test]
    fn dg9_the_folders_script_run_fails_a_name_that_resembles_an_installer_line() {
        let names = names();
        let extra = [
            "MSI",
            "MSI (s)",
            "MSI (s) (C0:74) note",
            "Executing op: ActionStart(Name",
        ];
        let mut logs: Vec<_> = extra
            .iter()
            .map(|n| log(&[answer("system", SYSTEM, &with(&names, n, "ci"))]))
            .collect();
        // A whole installer line as the value of a variable.
        let value = with(&names, "FOO", INSTALLER[0]);
        logs.push(log(&[answer("system", SYSTEM, &value)]));
        let said = faults(&names, logs);
        for (fault, name) in said.iter().zip(extra.iter().copied().chain(["FOO"])) {
            assert_eq!(*fault, format!("a name too many: {name}"));
        }
    }

    /// The `system` command of the probe's own `.wxs`, run here, unelevated and with no MSI:
    /// every variable it is given reaches the verdict.
    #[test]
    fn dg9_the_probe_s_own_command_script_run_shows_every_variable() {
        use std::os::windows::process::CommandExt;
        let windows = std::env::var("SystemRoot").unwrap();
        let system32 = format!(r"{windows}\System32\");
        let wxs = read(PROBE_WXS);
        let value = after(&wxs, 0, r#"Id="PrintSystemEnvironment""#, "the action");
        let value = after(&wxs, value, r#"Value=""#, "its command") + r#"Value=""#.len();
        let command = wxs[value..]
            .split('"')
            .next()
            .unwrap()
            .replace("&quot;", "\"")
            .replace("&amp;", "&")
            .replace("[System64Folder]", &system32);
        let program = format!("{system32}cmd.exe");
        let rest = command
            .strip_prefix(&format!("\"{program}\" "))
            .expect("cmd.exe first");
        let out = std::process::Command::new(&program)
            .raw_arg(rest)
            .env_clear()
            .env("SystemRoot", &windows)
            .env("ComSpec", &program)
            .env(";hidden", "1")
            .env("LONG", "x".repeat(9000))
            .output()
            .expect("cmd");
        let said = String::from_utf8_lossy(&out.stdout);
        // Not SYSTEM here: whoami's answer is given SYSTEM's account, or the verdict stops there.
        let said = said.lines().map(|l| match l.find(r#","S-1-"#) {
            Some(at) => format!(r#"{},"{SYSTEM}""#, &l[..at]),
            None => l.to_string(),
        });
        let fault = faults(&names(), vec![said.collect()]);
        for name in [";hidden", "LONG"] {
            let fault = &fault[0];
            assert!(
                fault.contains(&format!("a name too many: {name}")),
                "{name}: `{fault}`"
            );
        }
    }

    /// `Get-ProbeNote <log>` says what came through WixQuietExec; the verdict does not read it.
    #[test]
    fn dg9_the_folders_script_run_only_notes_what_comes_through_wixquietexec() {
        let names = names();
        let system = answer("system", SYSTEM, &variables(&names));
        let marked = answer("quiet", SYSTEM, &with(&names, MARKER, "ci"));
        let clean = answer("quiet", SYSTEM, &variables(&names));
        let logs = [
            log(&[system.clone(), marked.clone()]),
            log(&[system.clone(), clean]),
            log(std::slice::from_ref(&system)),
            log(&[system, marked[..marked.len() - 1].to_vec()]),
        ];
        assert_eq!(faults(&names, logs.to_vec()), ["", "", "", ""]);
        let notes = ask("Get-ProbeNote", &logs.map(|l| vec![l]));
        assert_eq!(
            notes[..3],
            [
                "through WixQuietExec: CI_PROBE_USER",
                "through WixQuietExec: none",
                "through WixQuietExec: no answer",
            ]
        );
    }
}
