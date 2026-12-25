//! The environment of a process of the system account (`ARCHITECTURE.md`, "Machine folders made
//! before ours (DG)", point 6).

use super::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

const DATA_ROOT: &str = "PRIVATE_AI_DATA_ROOT";

/// A machine whose Windows is on `D:`, and the variables of a process on it.
struct Fake {
    vars: BTreeMap<String, OsString>,
    /// The answer Windows does not give.
    silent: &'static str,
}

impl Fake {
    fn new(vars: &[(&str, &str)]) -> Self {
        let vars = vars.iter().map(|(k, v)| (k.to_string(), v.into()));
        Self {
            vars: vars.collect(),
            silent: "",
        }
    }
}

impl Machine for Fake {
    fn windows_folder(&self) -> std::io::Result<String> {
        if self.silent == "windows" {
            return Err(std::io::ErrorKind::Other.into());
        }
        Ok(r"D:\Windows".into())
    }

    fn program_data(&self) -> std::io::Result<String> {
        let drive = self.vars.get("SystemDrive").and_then(|v| v.to_str());
        match drive {
            _ if self.silent == "empty data" => Ok(String::new()),
            Some(drive) if self.silent != "data" => Ok(format!(r"{drive}\ProgramData")),
            _ => Err(std::io::ErrorKind::Other.into()),
        }
    }

    fn var(&self, name: &str) -> Option<OsString> {
        self.vars.get(name).cloned()
    }

    fn set(&mut self, name: &str, value: &OsStr) {
        self.vars.insert(name.into(), value.into());
    }

    fn remove(&mut self, name: &str) {
        self.vars.remove(name);
    }
}

/// Every variable that names one of Windows' folders, each somewhere else.
const THEIRS: [(&str, &str); 6] = [
    ("SystemDrive", "X:"),
    ("SystemRoot", r"X:\theirs"),
    ("windir", r"X:\theirs"),
    ("ProgramData", r"X:\theirs"),
    ("ALLUSERSPROFILE", r"X:\theirs"),
    ("Path", r"X:\kept"),
];

/// Every command but `uninstall-services`.
fn others() -> Vec<ManagerCommand> {
    use ManagerCommand::*;
    let (id, folder) = (|| "0a1b2c3d".to_string(), || PathBuf::from("folder"));
    vec![
        RunInstance(id()),
        RunStrata(id()),
        SaveSlots(id()),
        WaitReady(id()),
        RestoreSlots(id()),
        Serve,
        Observer,
        VulkanProbe,
        DownloadJob(id(), id(), id(), folder()),
        RemoveFiles(folder(), vec![folder()]),
        AdoptCache(folder(), folder()),
        ProbeModelsDir(folder()),
    ]
}

/// The machine's program data is asked for once the system drive is right: from another drive the
/// answer is another folder. Variables that are missing are set too, or `netsh` is not found.
#[test]
fn dg6_as_system_the_folders_are_windows_own_whatever_the_variables_say() {
    let mut commands = others();
    commands.push(ManagerCommand::UninstallServices);
    for command in commands {
        for vars in [&THEIRS[..], &THEIRS[5..]] {
            let mut machine = Fake::new(vars);
            assert_eq!(own_environment(true, &command, &mut machine), Ok(()));
            let wanted = Fake::new(&[
                ("SystemDrive", "D:"),
                ("SystemRoot", r"D:\Windows"),
                ("windir", r"D:\Windows"),
                ("ProgramData", r"D:\ProgramData"),
                ("ALLUSERSPROFILE", r"D:\ProgramData"),
                ("Path", r"X:\kept"),
            ]);
            assert_eq!(machine.vars, wanted.vars, "{command:?}");
        }
    }
}

/// The instances, the tests of the crates and a console run as another account.
#[test]
fn dg6_another_account_keeps_its_environment() {
    let mut commands = others();
    commands.push(ManagerCommand::UninstallServices);
    for command in commands {
        let mut machine = Fake::new(&THEIRS);
        machine.set(DATA_ROOT, OsStr::new(r"X:\test"));
        let before = machine.vars.clone();
        assert_eq!(own_environment(false, &command, &mut machine), Ok(()));
        assert_eq!(machine.vars, before, "{command:?}");
    }
}

/// An empty one redirects the folders too.
#[test]
fn dg6_as_system_a_test_s_data_root_ends_every_command_but_the_uninstall() {
    for root in [r"X:\test", ""] {
        for command in others() {
            let mut machine = Fake::new(&THEIRS);
            machine.set(DATA_ROOT, OsStr::new(root));
            let refused = own_environment(true, &command, &mut machine);
            let text = refused.expect_err("the test's data root is used");
            assert!(text.contains(DATA_ROOT), "{command:?}: {text}");
            assert!(text.contains(root), "{command:?}: {text}");
        }
        let mut machine = Fake::new(&THEIRS);
        machine.set(DATA_ROOT, OsStr::new(root));
        let command = ManagerCommand::UninstallServices;
        assert_eq!(own_environment(true, &command, &mut machine), Ok(()));
        assert_eq!(machine.var(DATA_ROOT), None);
        assert_eq!(
            machine.var("ProgramData"),
            Some(r"D:\ProgramData".into()),
            "the uninstall goes on over the machine's folders"
        );
    }
}

/// The manager writes under these folders: it does not start on what the variables say. An empty
/// answer is none: a path on it is relative to the current folder.
#[test]
fn dg6_as_system_the_manager_does_not_start_without_windows_answer() {
    for silent in ["windows", "data", "empty data"] {
        let mut machine = Fake::new(&THEIRS);
        machine.silent = silent;
        let started = own_environment(true, &ManagerCommand::Serve, &mut machine);
        assert!(started.is_err(), "no answer: {silent}");
    }
}

/// Each step of the uninstall says its own name.
struct Steps;

impl Uninstall for Steps {
    fn close_firewall(&mut self) -> Vec<String> {
        vec!["firewall".into()]
    }

    fn remember_boot(&mut self) -> Vec<String> {
        vec!["boot".into()]
    }

    fn delete_services(&mut self) -> Vec<String> {
        vec!["services".into()]
    }
}

/// The services need no folder, and nothing else deletes them. The boot record is read from them,
/// so it is written first.
#[test]
fn dg6_the_uninstall_deletes_the_services_even_with_no_answer_from_windows() {
    assert_eq!(
        uninstall(Ok(()), &mut Steps),
        ["firewall", "boot", "services"]
    );
    let failures = uninstall(Err("the reason".into()), &mut Steps);
    assert_eq!(failures.first().unwrap(), "the reason");
    assert_eq!(failures.last().unwrap(), "services");
    for skipped in ["firewall", "boot"] {
        assert!(!failures.iter().any(|f| f == skipped), "{failures:?}");
    }
}

/// Nobody else says that the rules and the record were left: the uninstall succeeds. The rules
/// are named as Windows Firewall shows them, from their one list.
#[test]
fn dg6_the_uninstall_says_what_it_left_out() {
    use crate::manager::firewall::RULES;
    const TEXT: &str = "manager-uninstall-services-left";
    let failures = uninstall(Err("the reason".into()), &mut Steps);
    let left = crate::strings::fill(TEXT, &[&RULES.join(", ")]);
    assert_eq!(failures, ["the reason", left.as_str(), "services"]);
    for named in RULES.into_iter().chain(["firewall", "start with Windows"]) {
        assert!(left.contains(named), "no `{named}`: {left}");
    }
    let text = crate::strings::t(TEXT);
    for repeated in RULES {
        assert!(!text.contains(repeated), "`{repeated}` is written again");
    }
}

/// The uninstall gets the error and goes on; every other command ends with it.
#[test]
fn dg6_only_the_uninstall_goes_on_without_its_environment() {
    let source = include_str!("../../manager.rs").replace("\r\n", "\n");
    let (_, run) = source.split_once("\nfn run(args: &[String])").unwrap();
    let (before, commands) = run.split_once("match command {").unwrap();
    let (_, call) = before.split_once("environment::").expect("the call");
    assert!(
        call.contains("ManagerCommand::UninstallServices"),
        "the uninstall ends with the error too"
    );
    let (_, arm) = commands
        .split_once("ManagerCommand::UninstallServices => {")
        .expect("the uninstall");
    let arm = &arm[..arm.find("return Ok(0);").expect("its end")];
    assert!(arm.contains("environment::uninstall("), "{arm}");
}

/// `run` calls it before the command does anything, and nothing before it reads a path or starts
/// a thread.
#[test]
fn dg6_the_environment_is_set_before_the_command_does_anything() {
    let source = include_str!("../../manager.rs").replace("\r\n", "\n");
    let body = |open: &str| {
        let at = source.find(open).unwrap_or_else(|| panic!("no `{open}`"));
        let body = &source[at..];
        body[..body.find("\n}\n").expect("its end")].to_string()
    };
    let main = body("\npub fn main() -> i32 {");
    let before = &main[..main.find("run(&args)").expect("main calls run")];
    let run = body("\nfn run(args: &[String])");
    let (_, rest) = run.split_once("parse_args(args)").expect("the arguments");
    let (between, _) = rest
        .split_once("match command {")
        .expect("the command's own work");
    let call = between
        .find("environment::")
        .expect("run does not set the environment before the command");
    for early in [before, &between[..call]] {
        for needle in ["paths::", "thread", "env::var", "spawn("] {
            assert!(!early.contains(needle), "`{needle}` comes first:\n{early}");
        }
    }
}

/// The child of the test below: as the system account would, then where its folders are.
#[cfg(windows)]
const CHILD: &str = "PAI_TEST_DG6_CHILD";

/// A process whose variables name another place, or none, finds the machine's folders and the
/// programs of Windows. It writes nothing.
#[cfg(windows)]
#[test]
fn dg6_a_child_with_another_place_in_its_variables_finds_the_machine_s_folders() {
    if std::env::var_os(CHILD).is_some() {
        let set = own_environment(true, &ManagerCommand::UninstallServices, &mut ThisProcess);
        let var = |name| std::env::var(name).unwrap_or_default();
        let netsh = PathBuf::from(var("SystemRoot")).join(r"System32\netsh.exe");
        println!(
            "dg6: {set:?}|{:?}|{}|{}|{}|{}",
            pai_core::paths::machine_data_dir(),
            var("ALLUSERSPROFILE"),
            var("SystemDrive"),
            var("windir"),
            netsh.is_file()
        );
        return;
    }
    let var = |name| std::env::var(name).expect(name);
    let data = PathBuf::from(var("ProgramData"));
    let wanted = format!(
        "dg6: Ok(())|{:?}|{}|{}|{}|true",
        Some(&data),
        data.display(),
        var("SystemDrive"),
        var("SystemRoot")
    );
    for missing in [false, true] {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "--nocapture"])
            .arg("manager::windows::environment::tests::dg6_a_child_with_another_place_in_its_variables_finds_the_machine_s_folders")
            .env(CHILD, "1")
            .env(DATA_ROOT, r"X:\test");
        for (name, theirs) in &THEIRS[..5] {
            if missing {
                child.env_remove(name);
            } else {
                child.env(name, theirs);
            }
        }
        let out = child.output().expect("this test again");
        let said = String::from_utf8_lossy(&out.stdout);
        let line = said
            .lines()
            .find_map(|l| l.find("dg6: ").map(|at| &l[at..]));
        let line = line.unwrap_or_else(|| panic!("{said}{}", String::from_utf8_lossy(&out.stderr)));
        assert_eq!(line.to_lowercase(), wanted.to_lowercase());
    }
}
