//! What the three MSIs run as SYSTEM goes through `RunClean` of `pai-msi`
//! (`crates/msi/`), which gives it an environment of its own
//! (`ARCHITECTURE.md`, "Before the first line"). Each action's command, place,
//! condition and `Return` are pinned where the action is, in the other files.

use super::two_installers::{by_id, ENGINE_WXS};
use super::*;
use crate::common::msi::{starter_build, STARTER_DLL, STRATA_WXS};
use crate::common::util::resolve_cargo_target_dir;

/// The starter's id in the Binary table.
const STARTER: &str = "PaiMsi";

/// Checks that a custom action that starts a program does it through the right
/// library: the starter when SYSTEM runs it, WiX's own when the user does.
pub(super) fn assert_starts_through_its_library(action: Node) {
    let id = action.attribute("Id").unwrap();
    // Without Execute an action is immediate, and an immediate one runs as the
    // user whatever Impersonate says.
    let deferred = matches!(
        action.attribute("Execute"),
        Some("deferred" | "rollback" | "commit")
    );
    let as_system = deferred && action.attribute("Impersonate") == Some("no");
    let wanted = if as_system {
        (Some(STARTER), Some("RunClean"))
    } else {
        (Some("Wix4UtilCA_X64"), Some("WixQuietExec"))
    };
    let library = (action.attribute("BinaryRef"), action.attribute("DllEntry"));
    assert_eq!(library, wanted, "{id}");
}

/// Every action, one added later included. The starter takes only a program
/// named by a quoted absolute path; the user's actions are named one by one.
#[test]
fn dg8_all_that_runs_as_system_goes_through_the_starter() {
    let mut wrong = Vec::new();
    for (wxs, users) in [
        (ENGINE_WXS, &["CheckDataRoots"][..]),
        (WXS, &["CheckDataRoots", "StopProcesses", "DeleteUserData"]),
        (STRATA_WXS, &["CheckDataRoots"]),
    ] {
        let text = read(wxs);
        let doc = Document::parse(&text).expect("the .wxs is XML");
        let binary = elements(&doc, "Binary")
            .into_iter()
            .find(|b| b.attribute("Id") == Some(STARTER))
            .and_then(|b| b.attribute("SourceFile"));
        if binary != Some("$(var.StarterDll)") {
            wrong.push(format!("{wxs}: the Binary {STARTER} is {binary:?}"));
        }
        let mut as_user = Vec::new();
        for action in elements(&doc, "CustomAction") {
            let id = action.attribute("Id").unwrap();
            let starter = (action.attribute("BinaryRef"), action.attribute("DllEntry"))
                == (Some(STARTER), Some("RunClean"));
            if !starter {
                as_user.push(id);
                continue;
            }
            if action.attribute("Impersonate") != Some("no") {
                wrong.push(format!("{wxs}: {id} runs as the user"));
            }
            let command = by_id(&doc, "SetProperty", id).attribute("Value").unwrap();
            if !["\"[System64Folder]", "\"[BINFOLDER]"]
                .iter()
                .any(|folder| command.starts_with(folder))
            {
                wrong.push(format!("{wxs}: {id} starts no absolute path: {command}"));
            }
        }
        if as_user != users {
            wrong.push(format!("{wxs}: not through the starter: {as_user:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Text in the `.wxs` has not the scripts' first lines.
#[test]
fn dg8_no_msi_runs_powershell_text_as_system_but_its_scripts() {
    let mut inline = Vec::new();
    for wxs in [ENGINE_WXS, WXS, STRATA_WXS] {
        let text = read(wxs);
        let doc = Document::parse(&text).expect("the .wxs is XML");
        for action in elements(&doc, "CustomAction") {
            if action.attribute("Impersonate") != Some("no") {
                continue;
            }
            let id = action.attribute("Id").unwrap();
            let command = by_id(&doc, "SetProperty", id).attribute("Value").unwrap();
            if command.contains("powershell.exe") && !command.contains(" -EncodedCommand [") {
                inline.push(format!("{wxs}: {id}"));
            }
        }
    }
    assert!(inline.is_empty(), "{inline:?}");
}

/// The C runtime is in the DLL: a clean PC may have none when the first action
/// runs. The flag is that build's alone, in a target folder of its own, or it
/// would build the framework's programs again. An exported
/// `CARGO_ENCODED_RUSTFLAGS` wins over every other way to give a flag, so the
/// build sets that one.
#[test]
fn dg8_the_starter_is_built_with_a_static_runtime_in_a_target_folder_of_its_own() {
    let root = Path::new("root").join("windows");
    let build = starter_build(&root);
    let env = |name: &str| {
        let found = build.env.iter().find(|(n, _)| *n == name);
        found.map(|(_, value)| value.as_str()).unwrap_or_default()
    };
    let target = PathBuf::from(env("CARGO_TARGET_DIR"));
    assert!(target.starts_with(&root), "{target:?}");
    assert!(!target.starts_with(resolve_cargo_target_dir(&root)));
    assert_eq!(build.dll, target.join("release").join(STARTER_DLL));
    assert_eq!(
        env("CARGO_ENCODED_RUSTFLAGS"),
        "-Ctarget-feature=+crt-static"
    );
    assert_eq!(build.args, ["build", "--release", "-p", "pai-msi"]);
}

/// The package phases build on Windows alone, so they are read as text. The
/// check is of the DLL by itself: nothing is installed when it first runs.
#[test]
fn dg8_the_package_phases_build_check_and_embed_the_starter() {
    let code = |file: &str| {
        let text = read(&format!("xtask/src/windows/{file}"));
        let lines = text.lines().filter(|l| !l.trim_start().starts_with("//"));
        lines.map(|l| format!("{l}\n")).collect::<String>()
    };
    let package = code("package.rs");
    let at = package
        .find("fn build_starter(")
        .expect("package.rs: no build_starter");
    let body = &package[at..];
    let body = &body[..body.find("\n}\n").expect("its end")];
    for step in ["msi::starter_build(", "windows_imports::check(&[("] {
        assert!(body.contains(step), "build_starter: no `{step}`: {body}");
    }
    let run = &package[package.find("pub fn run(").expect("run")..];
    for (file, run) in [
        ("package.rs", run),
        ("package_strata.rs", &code("package_strata.rs")),
    ] {
        for step in ["build_starter(", "\"StarterDll\""] {
            assert!(run.contains(step), "{file}: no `{step}`");
        }
    }
    assert!(run.contains("msi::STARTER_DLL"), "its licences are named");
}
