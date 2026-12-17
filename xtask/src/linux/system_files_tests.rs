use super::*;
use crate::common::components;

const MANAGER_UNIT: &str = "usr/lib/systemd/system/private-ai-manager.service";
const INSTANCE_UNIT: &str = "usr/lib/systemd/system/llama.cpp@.service";
const DBUS_POLICY: &str = "usr/share/dbus-1/system.d/org.privateai.Manager1.conf";
const POLKIT_POLICY: &str = "usr/share/polkit-1/actions/org.privateai.manager.policy";
const POLKIT_RULES: &str = "usr/share/polkit-1/rules.d/50-private-ai.rules";
const SYSUSERS: &str = "usr/lib/sysusers.d/private-ai.conf";
const BFF_UNIT: &str = "usr/lib/systemd/system/private-ai-bff.service";
const BFF_SYSUSERS: &str = "usr/lib/sysusers.d/private-ai-bff.conf";
const DEFAULT_SERVER: &str = "usr/share/private-ai/llama.cpp/server@default.ini";
const DEFAULT_MODELS: &str = "usr/share/private-ai/llama.cpp/models.ini";
const DEFAULT_INSTANCE_PROFILES: &str = "usr/share/private-ai/llama.cpp/instance-profiles.ini";
const DEFAULT_INSTANCES: &str = "usr/share/private-ai/llama.cpp/instances.ini";
/// RS2: the target every instance is ordered before, and the link that
/// pulls it into the boot transaction (the package's own
/// `multi-user.target.wants/`, the way systemd's static units are).
const TARGET_UNIT: &str = "usr/lib/systemd/system/llama.cpp.target";
const TARGET_LINK: &str = "usr/lib/systemd/system/multi-user.target.wants/llama.cpp.target";

/// The text of the generated file at `path`, from [`files`].
fn file(path: &str) -> String {
    files()
        .into_iter()
        .find(|(p, _)| *p == path)
        .unwrap_or_else(|| panic!("{path} is not among the system files"))
        .1
}

/// The manager's sources, which name the bus, the actions and the unit.
const DBUS_RS: &str = include_str!("../../../crates/manager/src/manager/dbus.rs");
const SERVICE_RS: &str = include_str!("../../../crates/manager/src/manager/service.rs");
const ENGINE_RS: &str = include_str!("../../../crates/core/src/engine.rs");

/// The user of release 2.4's plan, spelled split for the names lint.
const OLD_USER: &str = concat!("llama", "-cpp");

/// The lines of one `[Section]` of a unit file, comments and blanks left out.
fn section<'a>(unit: &'a str, name: &str) -> Vec<&'a str> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in unit.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == name;
            continue;
        }
        if inside && !line.is_empty() && !line.starts_with('#') && !line.starts_with(';') {
            out.push(line);
        }
    }
    out
}

/// The text between `open` and the next `close` after it.
fn between<'a>(text: &'a str, open: &str, close: &str) -> &'a str {
    let start = text
        .find(open)
        .unwrap_or_else(|| panic!("{open} missing:\n{text}"))
        + open.len();
    let len = text[start..]
        .find(close)
        .unwrap_or_else(|| panic!("{close} after {open} missing:\n{text}"));
    &text[start..start + len]
}

// ── Where they go ───────────────────────────────────────────────────

/// The units in the vendor unit directory (systemd.unit(5) "Unit File
/// Load Path": /usr/lib/systemd/system for installed packages), the bus
/// policy where third-party packages put it (dbus-daemon(1):
/// /usr/share/dbus-1/system.d), the actions where polkit reads them,
/// named after their namespace (polkit(8)), the rules deciding
/// `configure` in /usr/share/polkit-1/rules.d (polkit(8)
/// "AUTHORIZATION RULES": an /etc file of the same name runs first, so
/// an administrator can override it), the user in
/// /usr/lib/sysusers.d (sysusers.d(5): "Packages should install their
/// configuration files in /usr/lib/sysusers.d"). Each goes to the
/// core package, which holds pai-manager, but the bff's unit and the
/// sysusers.d entry of its user, which go with pai-bff to the bff's
/// package, and the instance unit, which goes to the engine's package
/// `llama.cpp` (the engine owns its unit; a later engine brings its own).
#[test]
fn the_system_files_go_to_their_directories_in_their_packages() {
    let got: Vec<(&str, String)> = files();
    // Order in `files` is not a fact worth pinning; the set is.
    let mut paths: Vec<&str> = got.iter().map(|(p, _)| *p).collect();
    paths.sort();
    let mut want: Vec<&str> = vec![
        MANAGER_UNIT,
        INSTANCE_UNIT,
        TARGET_UNIT,
        DBUS_POLICY,
        POLKIT_POLICY,
        POLKIT_RULES,
        SYSUSERS,
        BFF_UNIT,
        BFF_SYSUSERS,
        DEFAULT_SERVER,
        DEFAULT_MODELS,
        DEFAULT_INSTANCE_PROFILES,
        DEFAULT_INSTANCES,
        TMPFILES,
        CORE_TMPFILES,
        GATEWAY_UNIT,
        GATEWAY_SYSUSERS,
        GATEWAY_INI,
        OBSERVER_SOCKET,
        OBSERVER_UNIT,
        OBSERVER_SYSUSERS,
    ];
    want.sort();
    assert_eq!(paths, want);
    for (path, text) in &got {
        let owner = match *path {
            BFF_UNIT | BFF_SYSUSERS => Component::Bff,
            GATEWAY_UNIT | GATEWAY_SYSUSERS | GATEWAY_INI => Component::Gateway,
            INSTANCE_UNIT
            | DEFAULT_SERVER
            | DEFAULT_MODELS
            | DEFAULT_INSTANCE_PROFILES
            | DEFAULT_INSTANCES
            | TMPFILES
            | TARGET_UNIT => Component::Llama,
            _ => Component::Core,
        };
        assert_eq!(components::of(path), owner, "{path}");
        let want = match *path {
            MANAGER_UNIT => manager_unit(),
            INSTANCE_UNIT => instance_unit(),
            DBUS_POLICY => dbus_policy(),
            POLKIT_POLICY => polkit_policy(),
            POLKIT_RULES => polkit_rules(),
            BFF_UNIT => bff_unit(),
            GATEWAY_UNIT => gateway_unit(),
            GATEWAY_SYSUSERS => gateway_sysusers(),
            GATEWAY_INI => gateway_config(),
            OBSERVER_SOCKET => observer_socket(),
            OBSERVER_UNIT => observer_unit(),
            OBSERVER_SYSUSERS => observer_sysusers(),
            BFF_SYSUSERS
            | DEFAULT_SERVER
            | DEFAULT_MODELS
            | DEFAULT_INSTANCE_PROFILES
            | DEFAULT_INSTANCES
            | TMPFILES
            | CORE_TMPFILES
            | TARGET_UNIT => text.clone(),
            _ => sysusers(),
        };
        assert_eq!(*text, want, "{path}");
        assert!(!text.contains('\u{2014}'), "no em-dash in {path}:\n{text}");
        assert!(
            !text.contains(OLD_USER),
            "{path} names the old user:\n{text}"
        );
        assert!(!text.contains("/opt/"), "{path}:\n{text}");
    }
}

/// Staged, the files land under their paths as plain 0644 files and the
/// split hands each to its package: the bff's unit and user to the
/// bff's, the instance unit to the engine's, every other one to the
/// core package.
#[test]
fn staging_writes_every_system_file_and_the_split_gives_them_to_their_packages() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("xtask-sysfiles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let stage_dir = dir.join("stage");
    stage(&stage_dir).unwrap();
    for (path, text) in files() {
        let p = stage_dir.join(path);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text, "{path}");
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644, "{path}");
    }
    let into = dir.join("into");
    assert_eq!(
        components::split(&stage_dir, &into).unwrap(),
        [
            Component::Bff,
            Component::Core,
            Component::Llama,
            Component::Gateway
        ]
    );
    for (path, _) in files() {
        let owner = components::of(path).suffix();
        assert!(into.join(owner).join(path).is_file(), "{path}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

// ── The manager's unit ──────────────────────────────────────────────

/// The manager owns its bus name, so systemd counts it started once the
/// name is taken (systemd.service(5) Type=dbus, BusName= mandatory with
/// it; dbus.socket is ordered in implicitly). It runs as root: it writes
/// /etc/private-ai and calls systemd and polkit; no User= line. systemd
/// creates /etc/private-ai before the start (systemd.exec(5)
/// ConfigurationDirectory=: owned by root whatever User= says, mode
/// 0755), where the instances read their files. Started at boot through
/// multi-user.target; it starts no instance itself: systemd starts the
/// enabled ones (`instance_unit`). systemd sets no $HOME for a unit
/// without User= (systemd.exec(5) "$USER, $LOGNAME, $HOME, $SHELL"), and
/// the manager's checks resolve a blank ModelsDir from it
/// (`paths::home_dir`, which panics without one): it gets the services'
/// home (systemd.exec(5) Environment=), so a blank ModelsDir means the
/// same directory to the manager as to the instances.
#[test]
fn the_manager_unit_owns_the_bus_name_as_root_and_starts_at_boot() {
    let unit = manager_unit();
    assert!(
        section(&unit, "[Unit]")
            .iter()
            .any(|l| l.starts_with("Description=")),
        "{unit}"
    );
    let service = section(&unit, "[Service]");
    for want in [
        "Type=dbus",
        "BusName=org.privateai.Manager1",
        "ExecStart=/usr/libexec/private-ai/pai-manager serve",
        "Restart=on-failure",
        "Environment=HOME=/var/lib/private-ai",
    ] {
        assert!(service.contains(&want), "{want} missing:\n{unit}");
    }
    for key in ["User=", "Group=", "DynamicUser="] {
        assert!(
            !service.iter().any(|l| l.starts_with(key)),
            "the manager runs as root, no {key}:\n{unit}"
        );
    }
    assert_eq!(
        section(&unit, "[Install]"),
        ["WantedBy=multi-user.target"],
        "{unit}"
    );
}

/// /etc/private-ai stays 0755, set explicitly (systemd.exec(5)
/// ConfigurationDirectoryMode=, whose default is 0755 today): the
/// instances, running as private-ai, must traverse it to read their
/// files, and systemd makes a ConfigurationDirectory= owned by root
/// whatever User= says (so 0750 would lock them out). The secret is kept
/// by the files' own mode instead: the manager writes `server@<id>.ini`
/// 0640 root:private-ai (`service::write_served_file`), and systemd
/// never changes the ownership of what is inside a
/// ConfigurationDirectory= (systemd.exec(5): "Except in case of
/// ConfigurationDirectory=, the innermost specified directories will be
/// owned by the user and group specified in User= and Group=").
/// systemd creates both directories the manager writes before its start:
/// the framework's `/etc/private-ai` (bff.ini) and the engine's
/// `/etc/llama.cpp` (the instance files). ConfigurationDirectory= takes
/// a whitespace-separated list of names relative to /etc
/// (systemd.exec(5)), and its mode, 0755 here, applies to each.
#[test]
fn the_manager_unit_makes_the_framework_s_and_the_engine_s_config_directories() {
    let unit = manager_unit();
    let service = section(&unit, "[Service]");
    let dirs: Vec<Vec<&str>> = service
        .iter()
        .filter_map(|l| l.strip_prefix("ConfigurationDirectory="))
        .map(|v| v.split_whitespace().collect())
        .collect();
    assert_eq!(dirs.len(), 1, "one ConfigurationDirectory= line:\n{unit}");
    let mut got = dirs[0].clone();
    got.sort();
    assert_eq!(got, ["llama.cpp", "private-ai"], "{unit}");
}

#[test]
fn the_config_directory_stays_0755_so_the_instances_reach_their_files() {
    let unit = manager_unit();
    let service = section(&unit, "[Service]");
    let modes: Vec<&&str> = service
        .iter()
        .filter(|l| l.starts_with("ConfigurationDirectoryMode="))
        .collect();
    assert_eq!(modes, [&"ConfigurationDirectoryMode=0755"], "{unit}");
}

/// The names the units spell are the ones the manager uses: its bus name
/// (`dbus::BUS_NAME`) and the unit of an instance
/// (`llama.cpp@<id>.service`). Where pai-manager is placed: package.rs.
#[test]
fn the_units_spell_the_names_the_manager_uses() {
    assert!(
        DBUS_RS.contains(r#"pub const BUS_NAME: &str = "org.privateai.Manager1";"#),
        "the manager's bus name changed: update the unit and the policy"
    );
    assert!(
        ENGINE_RS.contains(r#"format!("{}@{id}.service", self.name())"#),
        "the instance unit's name changed"
    );
    assert!(ENGINE_RS.contains(r#"Engine::LlamaCpp => "llama.cpp","#));
    assert!(ENGINE_RS.contains(r#"Engine::Strata => "strata","#));
    assert!(INSTANCE_UNIT.ends_with("/llama.cpp@.service"));
    let strata = crate::common::strata_package::core_texts("0.0.0")
        .into_iter()
        .any(|(path, _)| path == "usr/lib/systemd/system/strata@.service");
    assert!(
        strata,
        "the strata core package does not ship strata@.service"
    );
}

// ── The instance's unit ─────────────────────────────────────────────

/// `llama.cpp@<id>` runs `pai-manager run-instance <id>` (the instance
/// name is `%i`, systemd.unit(5) "Specifiers") as the service user, in
/// the GPU groups (systemd.exec(5) SupplementaryGroups=, space-separated,
/// extending the user's own groups). Type=exec: the start fails when the
/// launcher cannot be executed (systemd.service(5)). Output to the
/// journal by default (no StandardOutput=/StandardError= other than
/// journal). Restart=on-abnormal: a crash (an unclean signal, a timeout)
/// restarts it, a clean refusal of the launcher (exit code 1 on a missing
/// config) does not, so a broken config does not loop (systemd.service(5)
/// Table 1). Its start at boot is pinned below. At the stop systemd runs
/// the launcher's `save-slots` for the same instance, as the unit's `User=`
/// (systemd.service(5) ExecStop=), and bounds that command with
/// `TimeoutStopSec=`: a save that hangs is killed and the stop goes on, so
/// the snapshot is never what stands between an instance and a stop.
#[test]
fn the_instance_unit_runs_the_launcher_as_the_service_user_in_the_gpu_groups() {
    let unit = instance_unit();
    let head = section(&unit, "[Unit]");
    assert!(
        head.iter()
            .any(|l| l.starts_with("Description=") && l.contains("%i")),
        "{unit}"
    );
    // A Hostname bound to one interface needs the network up.
    for want in ["After=network-online.target", "Wants=network-online.target"] {
        assert!(head.contains(&want), "{want} missing:\n{unit}");
    }
    let service = section(&unit, "[Service]");
    for want in [
        "Type=exec",
        "User=private-ai",
        "Group=private-ai",
        "SupplementaryGroups=render video",
        "ExecStart=/usr/libexec/private-ai/pai-manager run-instance %i",
        "Restart=on-abnormal",
        "RestartSec=5",
        "ExecStop=/usr/libexec/private-ai/pai-manager save-slots %i",
        "TimeoutStopSec=250",
    ] {
        assert!(service.contains(&want), "{want} missing:\n{unit}");
    }
    for l in &service {
        if let Some(v) = l
            .strip_prefix("StandardOutput=")
            .or_else(|| l.strip_prefix("StandardError="))
        {
            assert_eq!(v, "journal", "{unit}");
        }
    }
}

/// S2 (ARCHITECTURE.md, "Amendment: a stop that ends after the save"):
/// systemd's SIGKILL of the router at the end of `TimeoutStopSec=` leaves the
/// unit inactive, not failed. systemd.service(5), "SuccessExitStatus=", its
/// Example 1 spells `SuccessExitStatus=SIGKILL`; an unclean result would mark
/// the stop failed and `Restart=on-abnormal` would restart the instance.
#[test]
fn the_instance_unit_takes_a_sigkill_as_a_clean_exit() {
    let unit = instance_unit();
    let service = section(&unit, "[Service]");
    assert!(
        service.contains(&"SuccessExitStatus=SIGKILL"),
        "SuccessExitStatus=SIGKILL missing:\n{unit}"
    );
}

/// S2 (ARCHITECTURE.md, "Amendment: a stop that ends after the save"): the
/// unit's `TimeoutStopSec=` bounds the save's `ExecStop=` in its own window,
/// so it must leave that save its budget. `SAVE_BUDGET` is 240 s
/// (`crates/core/src/slot_save.rs`); xtask links no pai-core, so the literal
/// stands here. A value at or below the budget would cut a save mid-write.
#[test]
fn the_instance_unit_stops_after_the_save_budget_ends() {
    let unit = instance_unit();
    let line = section(&unit, "[Service]")
        .into_iter()
        .find(|l| l.starts_with("TimeoutStopSec="))
        .unwrap_or_else(|| panic!("TimeoutStopSec= missing:\n{unit}"));
    let value = line
        .strip_prefix("TimeoutStopSec=")
        .unwrap_or_else(|| panic!("TimeoutStopSec= missing:\n{unit}"));
    let secs: u64 = value
        .parse()
        .unwrap_or_else(|e| panic!("TimeoutStopSec={value} is not seconds: {e}\n{unit}"));
    // pai_core::slot_save::SAVE_BUDGET (crates/core/src/slot_save.rs).
    assert!(
        secs > 240,
        "TimeoutStopSec={secs} does not leave SAVE_BUDGET (240 s) a margin:\n{unit}"
    );
}

/// An instance starts at boot when it is enabled (`systemctl enable
/// llama.cpp@<id>`, which the manager does through systemd's
/// `EnableUnitFiles`): the template's `WantedBy=multi-user.target`
/// (systemd.unit(5) [Install]: enabling a template instance links
/// `llama.cpp@<id>.service` into `multi-user.target.wants/`). No
/// `DefaultInstance=`, so enabling the bare template enables nothing,
/// and no header line says the unit is never enabled.
#[test]
fn an_instance_starts_at_boot_once_enabled() {
    let unit = instance_unit();
    assert_eq!(
        section(&unit, "[Install]"),
        ["WantedBy=multi-user.target"],
        "{unit}"
    );
    assert!(!unit.contains("DefaultInstance="), "{unit}");
    assert!(!unit.contains("never enabled"), "{unit}");
}

/// The instance is ordered after the manager, so an enabled instance
/// starting at boot starts once the manager is up: the manager renders
/// every instance's `models@<id>.ini` at its own start, so on the first
/// boot after an upgrade the engine reads a rendered file, never a stale
/// one. Ordering only: the manager is the framework's package, which the
/// engine's package does not ship and must not require, so no `Requires=`,
/// `Requisite=` or `Wants=` names it (systemd.unit(5): `After=` takes a
/// blank-separated list of unit names and orders only the units that
/// start anyway).
#[test]
fn the_instance_unit_starts_after_the_manager() {
    let unit = instance_unit();
    let after = after_targets(&unit);
    assert!(
        after.contains(&MANAGER_SERVICE),
        "the instance is not ordered after the manager: {after:?}\n{unit}"
    );
    for name in requirement_targets(&unit) {
        assert_ne!(
            name, MANAGER_SERVICE,
            "the engine's unit requires the framework's, which it does not ship:\n{unit}"
        );
    }
}

/// The unit names of every `After=` line of a unit's `[Unit]` section.
fn after_targets(unit: &str) -> Vec<&str> {
    section(unit, "[Unit]")
        .into_iter()
        .filter(|l| l.starts_with("After="))
        .flat_map(|l| l["After=".len()..].split_whitespace())
        .collect()
}

/// The unit names of every `Requires=`, `Requisite=` and `Wants=` line of
/// a unit's `[Unit]` section.
fn requirement_targets(unit: &str) -> Vec<&str> {
    section(unit, "[Unit]")
        .into_iter()
        .filter(|l| {
            l.starts_with("Requires=") || l.starts_with("Requisite=") || l.starts_with("Wants=")
        })
        .flat_map(|l| l.split_once('=').expect("key=value").1.split_whitespace())
        .collect()
}

/// A new instance starts disabled, as the old setting defaulted to off:
/// no maintainer script of any package enables an instance, on a first
/// install or an upgrade. (The engine's stop the running ones and start
/// them again, pinned below, which enables nothing.)
#[test]
fn no_package_script_enables_an_instance() {
    for c in [Component::Core, Component::Bff, Component::Llama] {
        let mut texts: Vec<String> = deb_scripts(c).into_iter().map(|(_, t)| t).collect();
        texts.push(rpm_scriptlets(c));
        for text in &texts {
            for line in text.lines().filter(|l| l.contains("llama.cpp@")) {
                assert!(
                    !line.contains("enable") && !line.contains("preset"),
                    "{c:?} enables an instance: {line}"
                );
            }
        }
    }
}

/// The launcher resolves its defaults from the service user's $HOME,
/// which systemd sets from the user database for a unit with User=
/// (systemd.exec(5) "$USER, $LOGNAME, $HOME, $SHELL"): the cwd
/// `$HOME/.local/share/private-ai` (`paths::data_root`, which must exist:
/// the launch sets it as the working directory), `LLAMA_CACHE`
/// `$HOME/.llama.cpp` and the slot states under the data root. The home
/// is /var/lib/private-ai, created by systemd at each start, owned by
/// the user; sysusers.d only records it (sysusers.d(5) "Home Directory").
/// The instance unit's StateDirectory= lists the data root alone: the
/// home's mode is the core's tmpfiles.d line (0751), which the unit's
/// StateDirectoryMode= would otherwise undo at each start.
#[test]
fn the_service_users_home_and_data_root_exist_before_the_launch() {
    let unit = instance_unit();
    let service = section(&unit, "[Service]");
    let dirs = state_directories(&unit);
    assert!(
        dirs.contains(&"private-ai/.local/share/private-ai"),
        "no data root in StateDirectory=:\n{unit}"
    );
    assert!(service.contains(&"StateDirectoryMode=0750"), "{unit}");
    let home = sysusers()
        .lines()
        .find(|l| l.starts_with("u "))
        .and_then(|l| l.split_whitespace().last().map(str::to_string))
        .expect("a u line with a home");
    assert_eq!(home, "/var/lib/private-ai");
    let manager = manager_unit();
    assert!(
        section(&manager, "[Service]").contains(&format!("Environment=HOME={home}").as_str()),
        "the manager resolves defaults from the same home:\n{manager}"
    );
}

/// The entries of the instance unit's one `StateDirectory=` line.
fn state_directories(unit: &str) -> Vec<&str> {
    let lines: Vec<&str> = section(unit, "[Service]")
        .into_iter()
        .filter(|l| l.starts_with("StateDirectory="))
        .collect();
    assert_eq!(lines.len(), 1, "one StateDirectory= line:\n{unit}");
    lines[0]["StateDirectory=".len()..]
        .split_whitespace()
        .collect()
}

/// The engine's tmpfiles.d entry (tmpfiles.d(5): "Packages should
/// install their configuration files in /usr/lib/tmpfiles.d").
const TMPFILES: &str = "usr/lib/tmpfiles.d/llama.cpp.conf";
/// The core's tmpfiles.d entry: the service user's home and the shared
/// models folder of the framework (`paths::models_dir`).
const CORE_TMPFILES: &str = "usr/lib/tmpfiles.d/private-ai.conf";

/// The `.conf` lines of the engine's tmpfiles.d entry, comments and
/// blanks left out.
fn tmpfiles_lines() -> Vec<String> {
    file(TMPFILES)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// An instance whose `server@<id>.ini` leaves ModelsDir unset uses the
/// shared `/var/lib/llama.cpp/models` (`paths::instance_models_dir` on
/// Linux, as `%ProgramData%\llama.cpp\models` on Windows; decided with
/// the user on 2026-11-15): everyone reads it, only the service user
/// and root write it. The engine's package, which owns the instance
/// unit, creates it with a tmpfiles.d entry (`d`: "Create a directory.
/// The mode and ownership will be adjusted if specified", tmpfiles.d(5)),
/// since the unit's one StateDirectoryMode= applies to every
/// StateDirectory= entry (systemd.exec(5)) and the home stays 0750.
#[test]
fn the_engine_ships_a_tmpfiles_entry_for_the_shared_models_folder() {
    assert!(
        files().iter().any(|(p, _)| *p == TMPFILES),
        "no {TMPFILES} among the system files"
    );
    assert_eq!(components::of(TMPFILES), Component::Llama);
    let text = file(TMPFILES);
    assert!(
        text.starts_with(&header_of(Component::Llama, "#")),
        "the engine's header:\n{text}"
    );
    assert_eq!(
        tmpfiles_lines(),
        [
            concat!("d /var/lib/llama", ".cpp 0755 root root -"),
            concat!(
                "d /var/lib/llama",
                ".cpp/models 0755 private-ai private-ai -"
            ),
        ],
        "{text}"
    );
}

/// The instance unit no longer manages the service user's home: its one
/// StateDirectory= lists the data root alone, 0750 (the slot states hold
/// conversations), and nothing under the home stands for the models.
#[test]
fn the_instance_unit_creates_only_the_data_root() {
    let unit = instance_unit();
    assert_eq!(
        state_directories(&unit),
        ["private-ai/.local/share/private-ai"],
        "{unit}"
    );
    let modes = section(&unit, "[Service]")
        .into_iter()
        .filter(|l| l.starts_with("StateDirectoryMode="))
        .collect::<Vec<_>>();
    assert_eq!(modes, ["StateDirectoryMode=0750"], "{unit}");
}

/// RS2: the start job ends only once the router answers. `Type=exec`
/// stays (the main process is llama-server, which `run-instance` execs,
/// so `save-slots` and the signals keep reading `$MAINPID`), and
/// `ExecStartPost=` runs the manager's `wait-ready` for the instance:
/// systemd counts the start done when that command exits and takes it
/// into account for `Before=`/`After=` ordering (systemd.service(5)).
/// No `-` prefix: an old `pai-manager` answers `wait-ready` with its
/// usage text and a non-zero code, and a `-` prefix would hide that
/// behind a start that looks fine; the package keeps the pair honest
/// instead (the `.deb` `Breaks:` and the `.rpm` `Conflicts:` on a core
/// below the framework version, `linux/package.rs`). `TimeoutStartSec=`
/// is the backstop behind the command's own deadline: a systemd start
/// timeout is abnormal and `Restart=on-abnormal` would restart a load
/// that is only slow, so the command's deadline must come first.
#[test]
fn rs2_the_instance_unit_ends_its_start_once_the_router_answers() {
    let unit = instance_unit();
    let service = section(&unit, "[Service]");
    let want = format!("ExecStartPost={MANAGER_EXE} wait-ready %i");
    let posts: Vec<&str> = service
        .iter()
        .copied()
        .filter(|l| l.starts_with("ExecStartPost="))
        .collect();
    assert_eq!(
        posts,
        [want.as_str()],
        "one ExecStartPost=, no '-' prefix:\n{unit}"
    );
    assert!(service.contains(&"TimeoutStartSec=11min"), "{unit}");
    for want in ["Type=exec", "Restart=on-abnormal"] {
        assert!(service.contains(&want), "{want} missing:\n{unit}");
    }
}

/// RS2: `llama.cpp.target` is the one name another unit orders itself
/// after (`After=` takes no globs), so the instance is ordered
/// `Before=llama.cpp.target`. Ordering only: the target pulls no
/// instance in (no `Wants=`/`Requires=` naming it, and the template's
/// `[Install]` keeps `WantedBy=multi-user.target`, so every enabled
/// instance's link stays where it is and the manager's enable and
/// `BootEnabled` read keep working).
#[test]
fn rs2_the_instance_unit_is_ordered_before_the_target_and_keeps_its_boot_link() {
    let unit = instance_unit();
    let head = section(&unit, "[Unit]");
    assert!(
        head.contains(&"Before=llama.cpp.target"),
        "the instance is not ordered before the target:\n{unit}"
    );
    for name in requirement_targets(&unit) {
        assert_ne!(
            name, "llama.cpp.target",
            "the target pulls the instance in, which moves every enabled link:\n{unit}"
        );
    }
    assert_eq!(
        section(&unit, "[Install]"),
        ["WantedBy=multi-user.target"],
        "{unit}"
    );
}

/// RS2: the target ships in the engine's package, static: a
/// `[Unit] Description=` and no `[Install]` section, so nothing enables
/// it and `systemctl start llama.cpp.target` is not what the instances
/// are started through. It has no `PartOf=` tie to the instances:
/// stopping the target must not stop them (the manager starts and stops
/// them one by one).
#[test]
fn rs2_the_engine_ships_a_static_llama_cpp_target() {
    assert!(
        files().iter().any(|(p, _)| *p == TARGET_UNIT),
        "no {TARGET_UNIT} among the system files"
    );
    assert_eq!(
        components::of(TARGET_UNIT),
        Component::Llama,
        "{TARGET_UNIT}"
    );
    let text = file(TARGET_UNIT);
    assert!(
        text.starts_with(&header_of(Component::Llama, "#")),
        "the engine's header:\n{text}"
    );
    assert!(
        section(&text, "[Unit]")
            .iter()
            .any(|l| l.starts_with("Description=")),
        "{text}"
    );
    assert!(!text.contains("[Install]"), "static, no [Install]:\n{text}");
    assert!(!text.contains("WantedBy="), "{text}");
    assert!(
        !section(&text, "[Unit]")
            .iter()
            .any(|l| l.starts_with("PartOf=")),
        "stopping the target would stop the instances:\n{text}"
    );
}

/// RS2: the target is pulled into the boot transaction by the link the
/// package ships under `/usr/lib/systemd/system/multi-user.target.wants/`
/// (the way systemd's own static units are pulled in: no enable step, no
/// state), a symlink to `../llama.cpp.target` and not a copy of the
/// unit, so the two can never drift apart. Staged, it goes with the
/// engine's tree, which is what the `.deb` data archive and the `.rpm`
/// `%files` are built from (`linux/package.rs`).
#[test]
fn rs2_the_engine_ships_the_target_wants_link_as_a_symlink() {
    assert_eq!(
        components::of(TARGET_LINK),
        Component::Llama,
        "{TARGET_LINK}"
    );
    let dir = std::env::temp_dir().join(format!("xtask-rs2-target-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let stage_dir = dir.join("stage");
    stage(&stage_dir).unwrap();
    let want = Path::new("../llama.cpp.target");
    let link = stage_dir.join(TARGET_LINK);
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap_or_else(|e| panic!("{TARGET_LINK}: {e}"))
            .file_type()
            .is_symlink(),
        "{TARGET_LINK} is not a symlink"
    );
    assert_eq!(std::fs::read_link(&link).unwrap(), want);
    // The split hands both to the engine, the link still a symlink.
    let into = dir.join("into");
    assert!(
        components::split(&stage_dir, &into)
            .unwrap()
            .contains(&Component::Llama),
        "the engine's tree is empty"
    );
    let engine = into.join(Component::Llama.suffix());
    let engine_link = engine.join(TARGET_LINK);
    assert!(
        std::fs::symlink_metadata(&engine_link)
            .unwrap_or_else(|e| panic!("{TARGET_LINK}: {e}"))
            .file_type()
            .is_symlink(),
        "the split copied the link"
    );
    assert_eq!(std::fs::read_link(&engine_link).unwrap(), want);
    assert!(
        engine.join(TARGET_UNIT).is_file(),
        "the unit the link points at is not the engine's"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The engine's `.deb` postinst applies its entry on configure, as
/// debhelper's autoscript postinst-init-tmpfiles does (`systemd-tmpfiles
/// ${DPKG_ROOT:+--root="$DPKG_ROOT"} --create <file> || true`, behind
/// `command -v systemd-tmpfiles`, so the engine asks for no systemd
/// package). On a first install the engine is configured before the
/// core (the core depends on it), when the user private-ai does not
/// exist yet: the core's postinst applies the entry again right after
/// systemd-sysusers creates the user.
#[test]
fn the_deb_postinsts_create_the_shared_models_folder() {
    let create = r#"systemd-tmpfiles ${DPKG_ROOT:+--root="$DPKG_ROOT"} --create llama.cpp.conf"#;
    let guard = r#"if [ -x "$(command -v systemd-tmpfiles)" ]; then"#;
    let postinst = |c: Component| {
        deb_scripts(c)
            .into_iter()
            .find(|(n, _)| *n == "postinst")
            .unwrap()
            .1
    };
    let engine = postinst(Component::Llama);
    let configure = at(&engine, r#"if [ "$1" = "configure" ] ||"#);
    let g = at(&engine, guard);
    let tmp = at(&engine, create);
    assert!(configure < g && g < tmp, "{engine}");
    assert_eq!(deb_depends(Component::Llama), "");

    let core = postinst(Component::Core);
    let users = at(
        &core,
        r#"systemd-sysusers ${DPKG_ROOT:+--root="$DPKG_ROOT"} private-ai.conf"#,
    );
    let tmp = at(&core, create);
    assert!(users < tmp, "the folder after its owner exists:\n{core}");
    let running = at(&core, "if [ -d /run/systemd/system ]; then");
    assert!(tmp < running, "before the manager starts:\n{core}");
}

/// The engine's `.rpm` applies its entry in %posttrans, which runs after
/// every package's %post of the transaction, so the core's %post has
/// created the user private-ai by then (the core requires the engine,
/// whose %post runs first), and before the recorded instances start.
#[test]
fn the_engine_rpm_creates_the_shared_models_folder_after_the_user() {
    let text = rpm_scriptlets(Component::Llama);
    let posttrans = scriptlet(&text, "%posttrans");
    let tmp = at(&posttrans, "systemd-tmpfiles --create llama.cpp.conf || :");
    let start = at(&posttrans, "systemctl start");
    assert!(tmp < start, "{posttrans}");
}

/// The core's tmpfiles.d entry creates the framework's models folder and
/// the service user's home (tmpfiles.d(5): `d` adjusts an existing
/// directory's mode and ownership; `a+` adds ACL entries). The home is
/// 0751, so the other users may reach a known path without listing it;
/// the models folder is 2775 under the group `pai`, and the default ACL
/// gives the group write to what either account creates in it. Exactly
/// these three lines: the engine's entry keeps the shared folder of its
/// own, and a StateDirectory= of the instance unit would undo the home's
/// mode at each start (`StateDirectoryMode=`).
#[test]
fn the_core_ships_a_tmpfiles_entry_for_the_models_folder() {
    assert_eq!(components::of(CORE_TMPFILES), Component::Core);
    let text = file(CORE_TMPFILES);
    assert!(
        text.starts_with(&header_of(Component::Core, "#")),
        "the core's header:\n{text}"
    );
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();
    assert_eq!(
        lines,
        [
            "d /var/lib/private-ai :0751 private-ai private-ai -",
            "d /var/lib/private-ai/models 2775 private-ai pai -",
            "a+ /var/lib/private-ai/models - - - - d:group:pai:rwx",
        ],
        "{text}"
    );
}

/// The core's `.deb` postinst applies its entry right after
/// systemd-sysusers creates the user and the group `pai` (a tmpfiles.d
/// line naming an owner or a group that does not exist yet fails), and
/// before the manager starts, as the engine's entry does; the engine's
/// own line stays beside it.
#[test]
fn the_core_deb_postinst_creates_the_models_folder_after_its_users() {
    let create = r#"systemd-tmpfiles ${DPKG_ROOT:+--root="$DPKG_ROOT"} --create private-ai.conf"#;
    let postinst = deb_scripts(Component::Core)
        .into_iter()
        .find(|(n, _)| *n == "postinst")
        .unwrap()
        .1;
    let users = at(
        &postinst,
        r#"systemd-sysusers ${DPKG_ROOT:+--root="$DPKG_ROOT"} private-ai.conf"#,
    );
    let tmp = at(&postinst, create);
    let running = at(&postinst, "if [ -d /run/systemd/system ]; then");
    assert!(users < tmp && tmp < running, "{postinst}");
    assert!(
        postinst.contains("--create llama.cpp.conf"),
        "the engine's entry is kept:\n{postinst}"
    );
}

/// The core's `.rpm` %post applies its entry right after its sysusers
/// line, as the engine's %posttrans does for its own (rpm runs %post
/// before the transaction's %posttrans, and the user exists by then).
#[test]
fn the_core_rpm_creates_the_models_folder_after_its_users() {
    let text = rpm_scriptlets(Component::Core);
    let post = scriptlet(&text, "%post");
    let users = at(&post, "systemd-sysusers private-ai.conf || :");
    let tmp = at(&post, "systemd-tmpfiles --create private-ai.conf || :");
    assert!(users < tmp, "{post}");
}

// ── The service user ────────────────────────────────────────────────

/// One system user and group `private-ai` (sysusers.d(5) `u`: user and
/// group of the same name, login disabled, shell nologin by default; not
/// `u!`, which needs systemd 257), member of the GPU groups (`m user
/// group`, the group created if missing), and the group `pai` of the
/// administrators (sysusers.d(5) `g`: a system group, created if it does
/// not exist yet, `-` an automatic id), created empty: no `m` line adds
/// anyone to it. It goes in the manager's file, since the manager is
/// what checks the membership (`PAI_GROUP`) and the core's postinst
/// already runs `systemd-sysusers private-ai.conf`.
#[test]
fn sysusers_creates_the_service_user_in_the_gpu_groups_and_the_empty_group_pai() {
    assert!(
        SERVICE_RS.contains(r#"const PAI_GROUP: &str = "pai";"#),
        "the manager's administrators' group changed"
    );
    let text = sysusers();
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert_eq!(
        lines,
        [
            r#"u private-ai - "Private AI Framework" /var/lib/private-ai"#,
            "m private-ai render",
            "m private-ai video",
            "g pai -",
            "g pai-automation -",
        ],
        "{text}"
    );
    assert!(
        !lines
            .iter()
            .any(|l| l.starts_with("m ") && l.split_whitespace().nth(2) == Some("pai")),
        "the group pai is created empty:\n{text}"
    );
}

// ── The bus policy ──────────────────────────────────────────────────

/// Only root may own `org.privateai.Manager1`; everyone may call it,
/// since polkit decides inside every call that changes something
/// (dbus-daemon(1): the system bus lets no one own a name or send
/// method calls unless a policy allows it; the example policy there).
#[test]
fn only_root_owns_the_bus_name_and_everyone_may_call_it() {
    let text = dbus_policy();
    assert!(
        text.contains(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\"\n \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">"
        ),
        "{text}"
    );
    let root = between(&text, r#"<policy user="root">"#, "</policy>");
    assert_eq!(
        root.trim(),
        r#"<allow own="org.privateai.Manager1"/>"#,
        "{text}"
    );
    let default = between(&text, r#"<policy context="default">"#, "</policy>");
    assert_eq!(
        default.trim(),
        r#"<allow send_destination="org.privateai.Manager1"/>"#,
        "{text}"
    );
    assert_eq!(text.matches("own=").count(), 1, "{text}");
    assert_eq!(text.matches("<policy").count(), 2, "{text}");
}

// ── The polkit actions ──────────────────────────────────────────────

/// The `<defaults>` of action `id`: (allow_any, allow_inactive, allow_active).
fn defaults(text: &str, id: &str) -> (String, String, String) {
    let action = between(text, &format!(r#"<action id="{id}">"#), "</action>");
    for tag in ["description", "message"] {
        let value = between(action, &format!("<{tag}>"), &format!("</{tag}>"));
        assert!(!value.trim().is_empty(), "{id}: empty {tag}");
    }
    let d = between(action, "<defaults>", "</defaults>");
    let get = |tag: &str| {
        between(d, &format!("<{tag}>"), &format!("</{tag}>"))
            .trim()
            .to_string()
    };
    (get("allow_any"), get("allow_inactive"), get("allow_active"))
}

/// The two actions the manager checks (`Action::id`): start, stop and
/// restart for the active local session without a password, an
/// administrator otherwise (polkit(8) "DECLARING ACTIONS": the doctype,
/// the defaults and their values). Config writes are decided by the
/// rules file ([`polkit_rules`]); the defaults are only what polkit
/// falls back to when no rule returns a value (polkit's duktape
/// authority: "no match, use implicit authorizations"), such as a
/// polkit that reads no rules: `no` everywhere, failing closed. The file
/// is named after the namespace.
#[test]
fn polkit_lets_the_active_session_control_and_refuses_configure_where_no_rule_decides() {
    for id in [
        r#"Action::Control => "org.privateai.manager.control""#,
        r#"Action::Configure => "org.privateai.manager.configure""#,
    ] {
        assert!(
            SERVICE_RS.contains(id),
            "the manager's action ids changed: {id}"
        );
    }
    assert!(POLKIT_POLICY.ends_with("/org.privateai.manager.policy"));
    let text = polkit_policy();
    assert!(
        text.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "<!DOCTYPE policyconfig PUBLIC \"-//freedesktop//DTD polkit Policy Configuration 1.0//EN\"\n\"http://www.freedesktop.org/software/polkit/policyconfig-1.dtd\">"
        ),
        "{text}"
    );
    assert_eq!(text.matches("<action id=").count(), 3, "{text}");
    assert_eq!(
        defaults(&text, "org.privateai.manager.control"),
        ("auth_admin".into(), "auth_admin".into(), "yes".into())
    );
    assert_eq!(
        defaults(&text, "org.privateai.manager.configure"),
        ("no".into(), "no".into(), "no".into())
    );
}

/// What the rules file answers, run by node (a prerequisite of the
/// build, `configure.rs`) against a stand-in `polkit` object with
/// polkit(8)'s `polkit.Result` values: for each (action id, the
/// subject's groups), the value of the first rule that returns one, or
/// `null` when none does (`NOT_HANDLED`, so polkit falls back to the
/// action's defaults).
fn rules_answer(rules: &str, cases: &[(&str, &[&str])]) -> Vec<String> {
    let in_session: Vec<(&str, &[&str], bool, bool)> = cases
        .iter()
        .map(|(id, groups)| (*id, *groups, true, true))
        .collect();
    rules_answer_in(rules, &in_session)
}

/// [`rules_answer`] for a caller in a given session: `local` is polkit's
/// `subject.local`, `active` its `subject.active`.
fn rules_answer_in(rules: &str, cases: &[(&str, &[&str], bool, bool)]) -> Vec<String> {
    use std::io::Write;
    let cases_js: Vec<String> = cases
        .iter()
        .map(|(id, groups, local, active)| {
            let g: Vec<String> = groups.iter().map(|g| format!("{g:?}")).collect();
            format!("[{id:?}, [{}], {local}, {active}]", g.join(", "))
        })
        .collect();
    let script = format!(
        "var rules = [];\n\
             var polkit = {{\n\
               Result: {{ NO: 'no', YES: 'yes', AUTH_SELF: 'auth_self', AUTH_SELF_KEEP: 'auth_self_keep',\n\
                          AUTH_ADMIN: 'auth_admin', AUTH_ADMIN_KEEP: 'auth_admin_keep', NOT_HANDLED: null }},\n\
               addRule: function (f) {{ rules.push(f); }},\n\
               addAdminRule: function (f) {{}},\n\
               log: function (m) {{}}\n\
             }};\n\
             {rules}\n\
             var cases = [{}];\n\
             cases.forEach(function (c) {{\n\
               var action = {{ id: c[0], lookup: function (k) {{ return undefined; }} }};\n\
               var subject = {{ user: 'someone', local: c[2], active: c[3],\n\
                 isInGroup: function (g) {{ return c[1].indexOf(g) >= 0; }},\n\
                 isInNetGroup: function (g) {{ return false; }} }};\n\
               var r = null;\n\
               for (var i = 0; i < rules.length && r === null; i++) {{\n\
                 var v = rules[i](action, subject);\n\
                 if (v !== null && v !== undefined) {{ r = v; }}\n\
               }}\n\
               console.log(r === null ? 'null' : r);\n\
             }});\n",
        cases_js.join(", ")
    );
    let mut child = std::process::Command::new("node")
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node, a prerequisite of the build, runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "the rules do not run:\n{}\n{rules}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The decision of 2026-11-15 (PLAN.md step 10): `configure` is for the
/// members of `pai` only, each with their own password, kept for a
/// while (polkit(8): `AUTH_SELF_KEEP`), and refused to everyone else
/// (`NO`), members of sudo, wheel or adm included; `control` and any
/// other action are left to the defaults (no value returned). polkit
/// runs the rules in ECMAScript 5 (polkit(8)): no `let`, `const` or
/// arrow function. The file names the core package in its header.
#[test]
fn polkit_rules_let_only_pai_members_configure_with_their_own_password() {
    let rules = polkit_rules();
    let configure = "org.privateai.manager.configure";
    let control = "org.privateai.manager.control";
    let cases: [(&str, &[&str]); 7] = [
        (configure, &["pai"]),
        (configure, &["alice", "adm", "pai", "plugdev"]),
        (configure, &["sudo", "wheel", "adm"]),
        (configure, &[]),
        (control, &["pai"]),
        (control, &["users"]),
        ("org.freedesktop.systemd1.manage-units", &["pai"]),
    ];
    assert_eq!(
        rules_answer(&rules, &cases),
        [
            "auth_self_keep",
            "auth_self_keep",
            "no",
            "no",
            "null",
            "null",
            "null"
        ],
        "{rules}"
    );
    assert!(rules.contains("polkit.Result.AUTH_SELF_KEEP"), "{rules}");
    assert!(rules.contains("polkit.Result.NO"), "{rules}");
    for es6 in ["=>", "let ", "const "] {
        assert!(!rules.contains(es6), "not ECMAScript 5: {es6}\n{rules}");
    }
    assert!(
        rules.contains("Installed by the private-ai-framework-core package"),
        "{rules}"
    );
}

// ── AU2: the group pai-automation and the right tune ────────────────

/// `tune` is the third polkit action, `org.privateai.manager.tune`
/// (ARCHITECTURE.md "Unattended clients", "The right: `tune`"): shipped
/// with the defaults `no` `no` `no`, like `configure`, so a polkit that
/// reads no rule refuses it. The design gives no description or message
/// text for it: [`defaults`] pins only that both are non-empty.
#[test]
fn au2_the_policy_ships_tune_with_no_defaults() {
    let text = polkit_policy();
    assert_eq!(
        defaults(&text, "org.privateai.manager.tune"),
        ("no".into(), "no".into(), "no".into()),
        "{text}"
    );
}

/// A member of `pai-automation` holds `control` and `tune` from any
/// session, active or not, with no password (ARCHITECTURE.md, "Who gets
/// `tune`" and "`control`"): the rule answers `yes` for a local active,
/// a local inactive and a remote caller alike.
#[test]
fn au2_a_pai_automation_member_holds_control_and_tune_from_any_session() {
    let rules = polkit_rules();
    let automation: &[&str] = &["pai-automation"];
    let sessions = [(true, true), (true, false), (false, true), (false, false)];
    let mut cases: Vec<(&str, &[&str], bool, bool)> = Vec::new();
    for id in [
        "org.privateai.manager.control",
        "org.privateai.manager.tune",
    ] {
        for (local, active) in sessions {
            cases.push((id, automation, local, active));
        }
    }
    assert_eq!(
        rules_answer_in(&rules, &cases),
        vec!["yes"; cases.len()],
        "{rules}"
    );
}

/// The automation rule covers `control` and `tune` and no other action:
/// a member gets no `configure` (it stays refused to everyone outside
/// `pai`), and another action is left to the defaults (no value).
#[test]
fn au2_the_automation_rule_covers_control_and_tune_and_no_other_action() {
    let rules = polkit_rules();
    let cases: [(&str, &[&str]); 2] = [
        ("org.privateai.manager.configure", &["pai-automation"]),
        ("org.freedesktop.systemd1.manage-units", &["pai-automation"]),
    ];
    assert_eq!(rules_answer(&rules, &cases), ["no", "null"], "{rules}");
}

/// `tune` for a `pai` member asks for its own password and is kept, as
/// `configure` is (`AUTH_SELF_KEEP`); every other caller is refused
/// (`NO`), members of sudo, wheel or adm included.
#[test]
fn au2_tune_asks_a_pai_member_for_its_own_password_and_refuses_everyone_else() {
    let rules = polkit_rules();
    let tune = "org.privateai.manager.tune";
    let cases: [(&str, &[&str]); 4] = [
        (tune, &["pai"]),
        (tune, &["alice", "adm", "pai", "plugdev"]),
        (tune, &["sudo", "wheel", "adm"]),
        (tune, &[]),
    ];
    assert_eq!(
        rules_answer(&rules, &cases),
        ["auth_self_keep", "auth_self_keep", "no", "no"],
        "{rules}"
    );
}

/// The `pai-automation` test comes before the `pai` one (ARCHITECTURE.md:
/// "checked first, so a member of both groups ... gets no prompt"): a
/// member of both holds `tune` and `control` with no prompt, while
/// `configure` still asks its `pai` member for the password.
#[test]
fn au2_a_member_of_pai_and_pai_automation_gets_no_prompt_for_tune_and_control() {
    let rules = polkit_rules();
    let both: &[&str] = &["pai", "pai-automation"];
    let cases: [(&str, &[&str]); 3] = [
        ("org.privateai.manager.tune", both),
        ("org.privateai.manager.control", both),
        ("org.privateai.manager.configure", both),
    ];
    assert_eq!(
        rules_answer(&rules, &cases),
        ["yes", "yes", "auth_self_keep"],
        "{rules}"
    );
}

/// The group `pai-automation` is created empty: a sysusers.d group line
/// after the group `pai` (the design says only "adds"; the position is
/// this pin's assumption), and no member line names it.
#[test]
fn au2_sysusers_creates_the_empty_group_pai_automation_after_pai() {
    let text = sysusers();
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let pai = lines.iter().position(|l| *l == "g pai -");
    let automation = lines.iter().position(|l| *l == "g pai-automation -");
    let (Some(pai), Some(automation)) = (pai, automation) else {
        panic!("no `g pai-automation -` line after `g pai -`:\n{text}");
    };
    assert!(automation > pai, "{text}");
    assert!(
        !lines
            .iter()
            .any(|l| l.starts_with("m ") && l.split_whitespace().nth(2) == Some("pai-automation")),
        "the group pai-automation is shipped empty:\n{text}"
    );
}

// ── The PAM service ─────────────────────────────────────────────────

/// The lines of a PAM file that are not comments or blank, each with
/// its fields joined by one space.
fn pam_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// `/etc/pam.d/private-ai`, the service the manager checks a web
/// sign-in with (`accounts.rs`: `pam_authenticate`, then
/// `pam_acct_mgmt`), so only the `auth` and `account` stacks, taken
/// from the distribution's: Debian's `@include common-auth` and
/// `common-account` (the form of its own /etc/pam.d/other, from
/// libpam-runtime), Fedora's and RHEL's `include system-auth` (the
/// form of the `pam` package's config-util.pamd, src.fedoraproject.org
/// rpms/pam). Without the file PAM falls back to `other`, which on
/// Fedora is pam_deny for every stack (rpms/pam other.pamd). The first
/// line is `#%PAM-1.0`, as in both distributions' files. The file is a
/// conffile the administrator may edit, so its header says so and not
/// "Overwritten on every upgrade".
#[test]
fn the_pam_service_checks_password_and_account_through_the_distribution_s_stack() {
    assert!(
        include_str!("../../../crates/manager/src/manager/accounts.rs")
            .contains(r#"const SERVICE: &CStr = c"private-ai";"#),
        "the manager's PAM service changed"
    );
    assert_eq!(PAM_SERVICE, "etc/pam.d/private-ai");
    for (text, want) in [
        (
            pam_deb(),
            ["@include common-auth", "@include common-account"],
        ),
        (
            pam_rpm(),
            ["auth include system-auth", "account include system-auth"],
        ),
    ] {
        assert_eq!(text.lines().next(), Some("#%PAM-1.0"), "{text}");
        assert_eq!(pam_lines(&text), want, "{text}");
        assert!(
            text.contains("private-ai-framework-core"),
            "names its package:\n{text}"
        );
        assert!(!text.contains("Overwritten on every upgrade"), "{text}");
        assert!(!text.contains('\u{2014}'), "{text}");
    }
}

/// The core's `.deb` ships the PAM service with the `.deb` text, 0644,
/// declared in DEBIAN/conffiles (deb-conffiles(5): one absolute path
/// per line; dpkg-deb marks nothing under /etc a conffile by itself), so
/// an upgrade keeps an administrator's edit; no other package ships it
/// or a conffiles file.
#[test]
fn the_core_deb_ships_the_pam_service_as_a_conffile() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("xtask-pam-deb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let core = dir.join("core");
    std::fs::create_dir_all(&core).unwrap();
    write_deb_scripts(&core, Component::Core).unwrap();
    let p = core.join(PAM_SERVICE);
    assert_eq!(
        std::fs::read_to_string(&p).unwrap_or_default(),
        pam_deb(),
        "{}",
        p.display()
    );
    let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644);
    let conffiles = std::fs::read_to_string(core.join("DEBIAN/conffiles")).unwrap_or_default();
    assert_eq!(
        conffiles.lines().collect::<Vec<_>>(),
        ["/etc/pam.d/private-ai"],
        "{conffiles:?}"
    );
    for c in [Component::Bff, Component::Llama, Component::Cli] {
        let root = dir.join(c.suffix());
        std::fs::create_dir_all(&root).unwrap();
        write_deb_scripts(&root, c).unwrap();
        assert!(!root.join("etc").exists(), "{c:?}");
        assert!(!root.join("DEBIAN/conffiles").exists(), "{c:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The core's `.rpm` gets the `.rpm` text of the PAM service, 0644,
/// replacing the `.deb` one a `.deb` build of the same tree left there;
/// no other package gets it.
#[test]
fn the_core_rpm_gets_its_own_pam_service() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("xtask-pam-rpm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let core = dir.join("core");
    std::fs::create_dir_all(core.join("etc/pam.d")).unwrap();
    std::fs::write(core.join(PAM_SERVICE), "#%PAM-1.0\n@include common-auth\n").unwrap();
    write_rpm_files(&core, Component::Core).unwrap();
    let p = core.join(PAM_SERVICE);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), pam_rpm());
    let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644);
    for c in [Component::Bff, Component::Llama, Component::Cli] {
        let root = dir.join(c.suffix());
        std::fs::create_dir_all(&root).unwrap();
        write_rpm_files(&root, c).unwrap();
        assert!(!root.join("etc").exists(), "{c:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

// ── The maintainer scripts ──────────────────────────────────────────

/// `sh -n`: the script parses, nothing runs.
fn parses(name: &str, script: &str) {
    use std::io::Write;
    let mut child = std::process::Command::new("sh")
        .arg("-n")
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("sh");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{name} does not parse: {}\n{script}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The position of `needle` in `text`, which must hold it.
fn at(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("{needle} missing:\n{text}"))
}

const RELOAD_BUS: &str =
    "busctl call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig";

/// Only the packages with a service have maintainer scripts: the core
/// (the manager), the bff, and the engine (its instance unit). The
/// others install files and nothing else. The engine's scripts call
/// systemctl only with systemd running and create no user, so its
/// `.deb` asks for no systemd package.
#[test]
fn only_the_service_packages_have_maintainer_scripts() {
    for c in [
        Component::Cli,
        Component::Rocm,
        Component::Cuda,
        Component::Vulkan,
    ] {
        assert!(deb_scripts(c).is_empty(), "{c:?}");
        assert_eq!(rpm_scriptlets(c), "", "{c:?}");
        assert_eq!(deb_depends(c), "", "{c:?}");
    }
    assert_eq!(deb_depends(Component::Llama), "");
    for c in [Component::Core, Component::Bff, Component::Llama] {
        let names: Vec<&str> = deb_scripts(c).iter().map(|(n, _)| *n).collect();
        assert_eq!(names, ["postinst", "prerm", "postrm"], "{c:?}");
        for (name, text) in deb_scripts(c) {
            assert!(
                text.starts_with("#!/bin/sh\nset -e\n"),
                "{c:?} {name}:\n{text}"
            );
            assert!(!text.contains('\u{2014}'), "{c:?} {name}");
            parses(name, &text);
        }
    }
}

/// The `.deb` postinst, as dh_installsystemd and dh_installsysusers
/// write it (debhelper's autoscripts postinst-sysusers,
/// postinst-systemd-enable, postinst-systemd-restart): on configure the
/// user first, then the manager enabled unless the administrator
/// disabled it (`deb-systemd-helper was-enabled`), then, with systemd
/// running, a daemon-reload, the bus policy reloaded (dbus' own trigger
/// is `interest-noawait` and may run after this script; without the
/// policy the manager cannot own its name and its Type=dbus start
/// fails), and the manager started on an install or (re)started on an
/// upgrade (its prerm stopped it). The instances are the engine's: the
/// core's scripts never touch them (`the_core_scripts_leave_the_instances_to_the_engine`).
#[test]
fn the_deb_postinst_creates_the_user_enables_and_starts_the_manager() {
    let scripts = deb_scripts(Component::Core);
    let text = &scripts.iter().find(|(n, _)| *n == "postinst").unwrap().1;
    assert!(
        text.contains(r#"if [ "$1" = "configure" ] || [ "$1" = "abort-upgrade" ] || [ "$1" = "abort-deconfigure" ] || [ "$1" = "abort-remove" ] ; then"#),
        "{text}"
    );
    let sysusers = at(
        text,
        r#"systemd-sysusers ${DPKG_ROOT:+--root="$DPKG_ROOT"} private-ai.conf"#,
    );
    let was = at(
        text,
        "deb-systemd-helper --quiet was-enabled private-ai-manager.service",
    );
    at(
        text,
        "deb-systemd-helper enable private-ai-manager.service >/dev/null || true",
    );
    at(
        text,
        "deb-systemd-helper update-state private-ai-manager.service >/dev/null || true",
    );
    let running = at(text, "if [ -d /run/systemd/system ]; then");
    let reload = at(text, "systemctl --system daemon-reload >/dev/null || true");
    let bus = at(text, &format!("{RELOAD_BUS} >/dev/null || true"));
    let start = at(
        text,
        "deb-systemd-invoke start private-ai-manager.service >/dev/null || true",
    );
    assert!(sysusers < was && was < running, "{text}");
    assert!(running < reload && reload < bus, "{text}");
    assert!(bus < start, "{text}");
    assert!(!text.contains("try-restart"), "{text}");
}

/// prerm stops the manager before its files are replaced (on upgrade,
/// removal and deconfigure: the behaviour is pinned with the scripts
/// run, below), never in a chroot install (`DPKG_ROOT`) or without
/// systemd running; postrm reloads systemd after a removal
/// (postrm-systemd-reload-only) and forgets the enablement on purge
/// (postrm-systemd). The configuration in /etc/private-ai is kept, even
/// on purge, except the Hugging Face account's two files (M5h: the only
/// lines that remove anything, see [`hf_removal_lines`]), and the service
/// user's models and states in /var/lib/private-ai are kept, even on purge.
#[test]
fn the_deb_prerm_and_postrm_stop_on_removal_and_keep_the_users_data() {
    let scripts = deb_scripts(Component::Core);
    let prerm = &scripts.iter().find(|(n, _)| *n == "prerm").unwrap().1;
    let guard = at(prerm, r#"[ -z "$DPKG_ROOT" ]"#);
    let running = at(prerm, "[ -d /run/systemd/system ]");
    let manager = at(
        prerm,
        "deb-systemd-invoke stop private-ai-manager.service >/dev/null || true",
    );
    assert!(guard < manager && running < manager, "{prerm}");

    let postrm = &scripts.iter().find(|(n, _)| *n == "postrm").unwrap().1;
    let remove = at(
        postrm,
        r#"if [ "$1" = remove ] && [ -d /run/systemd/system ] ; then"#,
    );
    let reload = at(
        postrm,
        "systemctl --system daemon-reload >/dev/null || true",
    );
    assert!(remove < reload, "{postrm}");
    let purge = at(postrm, r#"if [ "$1" = "purge" ]; then"#);
    let forget = at(
        postrm,
        "deb-systemd-helper purge private-ai-manager.service >/dev/null || true",
    );
    assert!(purge < forget, "{postrm}");
    // The postinst's additive traverse bit on the home (F4a2: the if guard
    // and its chmod o+x, which only adds a bit) is the one exception.
    const HOME_TRAVERSE: [&str; 2] = [
        r#"if [ -d "$DPKG_ROOT/var/lib/private-ai" ]; then"#,
        r#"chmod o+x "$DPKG_ROOT/var/lib/private-ai" || true"#,
    ];
    for (name, text) in &scripts {
        let checked: String = text
            .lines()
            .filter(|l| !(*name == "postinst" && HOME_TRAVERSE.contains(&l.trim())))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !checked.contains("/var/lib/private-ai"),
            "{name} touches /var/lib/private-ai:\n{text}"
        );
        let allowed = if *name == "postrm" {
            hf_removal_lines(true)
        } else {
            Vec::new()
        };
        assert_no_removal_but(&allowed, &checked, name);
    }
}

/// The scripts land in DEBIAN/ as executables, where dpkg-deb takes
/// them (deb-postinst(5): the script must be executable); nothing for a
/// package without them.
#[test]
fn the_deb_scripts_are_written_executable_into_debian() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("xtask-debscripts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let llama = dir.join("core");
    write_deb_scripts(&llama, Component::Core).unwrap();
    for (name, text) in deb_scripts(Component::Core) {
        let p = llama.join("DEBIAN").join(name);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text, "{name}");
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755, "{name}");
    }
    let cli = dir.join("cli");
    std::fs::create_dir_all(&cli).unwrap();
    write_deb_scripts(&cli, Component::Cli).unwrap();
    assert!(!cli.join("DEBIAN/postinst").exists());
    assert!(!cli.join("DEBIAN/prerm").exists());
    assert!(!cli.join("DEBIAN/postrm").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The `.deb` asks for what postinst runs, as dh_installsysusers adds it
/// to misc:Depends (`systemd | systemd-standalone-sysusers |
/// systemd-sysusers`); deb-systemd-helper and deb-systemd-invoke come
/// from init-system-helpers, which is Essential.
#[test]
fn the_core_deb_depends_on_systemd_sysusers() {
    assert_eq!(
        deb_depends(Component::Core),
        "systemd | systemd-standalone-sysusers | systemd-sysusers"
    );
    assert_eq!(deb_depends(Component::Llama), "");
}

/// The body of scriptlet `name` (the lines after `%name` up to the next
/// line starting with `%`).
fn scriptlet(text: &str, name: &str) -> String {
    let mut out = Vec::new();
    let (mut inside, mut found) = (false, false);
    for line in text.lines() {
        if line.starts_with('%') {
            inside = line.trim() == name;
            found |= inside;
            continue;
        }
        if inside {
            out.push(line);
        }
    }
    assert!(found, "{name} missing:\n{text}");
    out.join("\n")
}

/// The `.rpm` scriptlets, Fedora's systemd macros written out (their
/// definitions in systemd's src/rpm/macros.systemd.in: %systemd_post on
/// `$1 -eq 1`, %systemd_preun on `$1 -eq 0`, %systemd_postun_with_restart
/// on `$1 -ge 1`; the macros themselves are not defined where the
/// packages are built, so rpmbuild would leave them as text). Unlike
/// Fedora, which only applies presets, the manager is enabled on the
/// first install, as on Debian: the product is the service. The start
/// or restart is in %posttrans, after the whole transaction: on an
/// upgrade from a release without scriptlets no old %postun would do it,
/// and the files of the old package are gone by then. Only an enabled
/// manager is (re)started, so an administrator's disable holds.
#[test]
fn the_rpm_scriptlets_enable_start_and_stop_the_manager() {
    let text = rpm_scriptlets(Component::Core);
    let names: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with('%'))
        .map(str::trim)
        .collect();
    assert_eq!(
        names,
        ["%pre", "%post", "%preun", "%postun", "%posttrans"],
        "{text}"
    );

    let post = scriptlet(&text, "%post");
    let users = at(&post, "systemd-sysusers private-ai.conf || :");
    let first = at(&post, "if [ $1 -eq 1 ]; then");
    let enable = at(&post, "systemctl enable private-ai-manager.service || :");
    assert!(users < first && first < enable, "{post}");

    let preun = scriptlet(&text, "%preun");
    let removal = at(&preun, "if [ $1 -eq 0 ]");
    let manager = at(
        &preun,
        "systemctl disable --now private-ai-manager.service || :",
    );
    assert!(removal < manager, "{preun}");

    let postun = scriptlet(&text, "%postun");
    at(&postun, "systemctl daemon-reload || :");

    let posttrans = scriptlet(&text, "%posttrans");
    let reload = at(&posttrans, "systemctl daemon-reload || :");
    let bus = at(&posttrans, &format!("{RELOAD_BUS} || :"));
    let enabled = at(
        &posttrans,
        "if systemctl is-enabled --quiet private-ai-manager.service; then",
    );
    let restart = at(
        &posttrans,
        "systemctl restart private-ai-manager.service || :",
    );
    assert!(reload < bus && bus < enabled, "{posttrans}");
    assert!(enabled < restart, "{posttrans}");
    assert!(!text.contains("try-restart"), "{text}");

    for name in ["%pre", "%post", "%preun", "%postun", "%posttrans"] {
        let body = scriptlet(&text, name);
        assert!(
            body.contains("[ -d /run/systemd/system ]") || name == "%post",
            "{name} runs systemctl only with systemd running:\n{body}"
        );
        parses(name, &body);
        let allowed = if name == "%postun" {
            hf_removal_lines(false)
        } else {
            Vec::new()
        };
        assert_no_removal_but(&allowed, &body, name);
    }
}

// ── The bff's unit ──────────────────────────────────────────────────

/// The name Services and `systemctl status` show, the same as the
/// Windows service's DisplayName (common/msi.rs).
const BFF_DESCRIPTION: &str = "Private AI Framework web service";

/// `private-ai-bff.service` runs pai-bff from where the package places
/// it, with no argument (it serves in the foreground; `service` is the
/// Windows entry). Type=exec: the start fails when the executable cannot
/// run (systemd.service(5)).
///
/// It runs as the static system user and group `private-ai-bff`
/// (systemd.exec(5) User=, Group=), not as a DynamicUser=. The bff calls
/// the manager on the system bus, and dbus-daemon drops the connection
/// of a dynamic user at Hello: on Ubuntu 26.04 (dbus-daemon 1.16.2)
/// `systemd-run -p DynamicUser=yes busctl --system call
/// org.freedesktop.DBus ... GetId` fails with "Transport endpoint is
/// not connected" while `-p User=nobody` works, and the installed
/// 2.99.1 answered /api/instances 503 `unavailable`. A known
/// incompatibility of dbus-daemon with dynamic users
/// (https://answers.launchpad.net/bugs/1969976,
/// https://lists.freedesktop.org/archives/systemd-devel/2024-March/050144.html,
/// Arch FS#75738); dbus-broker handles them, but the packages cannot
/// require it. systemd.exec(5) DynamicUser= says a dynamic user "cannot
/// own a D-Bus name" and that this "does not affect calling into other
/// D-Bus services", which dbus-daemon does not hold to.
///
/// It reads `/etc/private-ai/bff.ini`, which the manager's
/// ConfigurationDirectory= keeps 0755, and writes nothing, so no
/// directory of its own or ReadWritePaths=. Restart=on-failure like the
/// manager; started at boot through multi-user.target.
#[test]
fn the_bff_unit_runs_pai_bff_as_its_static_user_and_starts_at_boot() {
    let unit = bff_unit();
    assert!(
        section(&unit, "[Unit]").contains(&format!("Description={BFF_DESCRIPTION}").as_str()),
        "{unit}"
    );
    let service = section(&unit, "[Service]");
    for want in [
        "Type=exec",
        "ExecStart=/usr/libexec/private-ai/pai-bff",
        "User=private-ai-bff",
        "Group=private-ai-bff",
        "Restart=on-failure",
    ] {
        assert!(service.contains(&want), "{want} missing:\n{unit}");
    }
    for key in [
        "DynamicUser=",
        "SupplementaryGroups=",
        "ConfigurationDirectory",
        "StateDirectory",
        "RuntimeDirectory",
        "ReadWritePaths=",
        "BusName=",
    ] {
        assert!(
            !service.iter().any(|l| l.starts_with(key)),
            "no {key} in the bff's unit:\n{unit}"
        );
    }
    assert_eq!(
        section(&unit, "[Install]"),
        ["WantedBy=multi-user.target"],
        "{unit}"
    );
}

/// Hardening that leaves it working (systemd.exec(5)). What DynamicUser=
/// implied is now spelled out: the whole file system read-only
/// (ProtectSystem=strict), a private /tmp and /var/tmp (PrivateTmp=),
/// its IPC objects removed when it stops (RemoveIPC=), no privilege
/// gained through execve (NoNewPrivileges=), no SUID/SGID file made
/// (RestrictSUIDSGID=). /home, /root and /run/user inaccessible
/// (ProtectHome=yes, stricter than the read-only DynamicUser= implied:
/// the bff reads nothing there, its user's home is `/`). Beside them: no
/// capability (CapabilityBoundingSet= empty; the default port 8590 is
/// above 1024 and needs no CAP_NET_BIND_SERVICE), no physical device
/// (PrivateDevices=), kernel tunables, modules and cgroups read-only or
/// out of reach (ProtectKernelTunables=, ProtectKernelModules=,
/// ProtectControlGroups=), and sockets of four families only:
/// AF_INET and AF_INET6 for HTTP, AF_UNIX for the manager's bus,
/// AF_NETLINK for `getifaddrs` (glibc answers it over a netlink socket;
/// without it an interface bind resolves to nothing; ARCHITECTURE.md, the
/// bind section's "Linux units", BL4b) (RestrictAddressFamilies=, an allow
/// list).
#[test]
fn the_bff_unit_is_hardened() {
    let unit = bff_unit();
    let service = section(&unit, "[Service]");
    for want in [
        "ProtectSystem=strict",
        "ProtectHome=yes",
        "PrivateTmp=yes",
        "RemoveIPC=yes",
        "NoNewPrivileges=yes",
        "RestrictSUIDSGID=yes",
        "CapabilityBoundingSet=",
        "PrivateDevices=yes",
        "ProtectKernelTunables=yes",
        "ProtectKernelModules=yes",
        "ProtectControlGroups=yes",
        "RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK",
    ] {
        assert!(service.contains(&want), "{want} missing:\n{unit}");
    }
    // Each set once, so a later line cannot undo it.
    for key in [
        "ProtectSystem=",
        "ProtectHome=",
        "PrivateTmp=",
        "RemoveIPC=",
        "NoNewPrivileges=",
        "RestrictSUIDSGID=",
    ] {
        let n = service.iter().filter(|l| l.starts_with(key)).count();
        assert_eq!(n, 1, "{key} set {n} times:\n{unit}");
    }
    assert!(
        !service
            .iter()
            .any(|l| l.starts_with("AmbientCapabilities=")),
        "{unit}"
    );
}

/// BL4b: the two units whose process calls `getifaddrs` (the bind section
/// of ARCHITECTURE.md, "Linux units") allow AF_NETLINK beside the three
/// families they had. glibc answers `getifaddrs` over a netlink socket, so
/// without it an interface bind resolves to nothing. One line in
/// `[Service]`, set once, the three old families still there.
#[test]
fn bl4b_the_bff_and_gateway_units_allow_netlink_for_getifaddrs() {
    for (name, unit) in [("bff", bff_unit()), ("gateway", gateway_unit())] {
        let service = section(&unit, "[Service]");
        let lines: Vec<&str> = service
            .iter()
            .copied()
            .filter(|l| l.starts_with("RestrictAddressFamilies="))
            .collect();
        assert_eq!(lines.len(), 1, "{name}: {lines:?}\n{unit}");
        let families: Vec<&str> = lines[0]
            .trim_start_matches("RestrictAddressFamilies=")
            .split_whitespace()
            .collect();
        for want in ["AF_UNIX", "AF_INET", "AF_INET6", "AF_NETLINK"] {
            assert!(
                families.contains(&want),
                "{name}: {want} missing from {families:?}\n{unit}"
            );
        }
        assert_eq!(families.len(), 4, "{name}: {families:?}\n{unit}");
    }
}

/// BL4b, the other side: no other shipped unit allows AF_NETLINK. The
/// manager's and the instances' units keep what they have (no
/// RestrictAddressFamilies= at all today), so this is a day-one green guard
/// that the widening stays on the two units that need it. Walks `files()`,
/// so a unit shipped later is covered too.
#[test]
fn bl4b_no_other_unit_allows_netlink() {
    let mut checked = 0;
    for (path, text) in files() {
        let netlink_unit = path.ends_with("private-ai-bff.service")
            || path.ends_with("private-ai-gateway.service");
        if !path.ends_with(".service") || netlink_unit {
            continue;
        }
        checked += 1;
        assert!(
            !text.contains("AF_NETLINK"),
            "{path} allows AF_NETLINK:\n{text}"
        );
    }
    assert!(checked >= 2, "only {checked} other units walked");
}

/// The unit names the package that installs it, the bff's, never the
/// llama.cpp one; no em-dash, no old name, nothing under /opt.
#[test]
fn the_bff_unit_says_which_package_installs_it() {
    let unit = bff_unit();
    assert!(unit.contains("private-ai-framework-bff"), "{unit}");
    assert!(!unit.contains("private-ai-framework-llama"), "{unit}");
    assert!(
        unit.lines().next().is_some_and(|l| l.starts_with('#')),
        "{unit}"
    );
    assert!(!unit.contains('\u{2014}'), "{unit}");
    assert!(!unit.contains(OLD_USER), "{unit}");
    assert!(!unit.contains("/opt/"), "{unit}");
}

// ── The bff's user ──────────────────────────────────────────────────

/// One system user and group `private-ai-bff` (sysusers.d(5) `u`: user
/// and group of the same name, login disabled; not `u!`, which needs
/// systemd 257), with no home and no shell given: sysusers.d(5) "Home
/// Directory" defaults to the root directory and recommends omitting
/// it, "Shell" defaults to /usr/sbin/nologin. In no other group (it
/// touches no GPU), and not the manager's `private-ai`, whose home holds
/// the instances' models and slot states. Its own file, named after the
/// user, in the bff's package, with the bff's header.
#[test]
fn sysusers_creates_the_bffs_static_user_without_home_or_shell() {
    let text = file(BFF_SYSUSERS);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert_eq!(
        lines,
        [r#"u private-ai-bff - "Private AI Framework web service""#],
        "{text}"
    );
    assert!(
        text.starts_with("# Installed by the private-ai-framework-bff package"),
        "{text}"
    );
    assert!(!text.contains('\u{2014}'), "{text}");
    assert!(
        !sysusers().contains("private-ai-bff"),
        "the core's sysusers.d file creates the bff's user:\n{}",
        sysusers()
    );
}

// ── The bff's maintainer scripts ────────────────────────────────────

/// The bff's `.deb` postinst, as dh_installsysusers and
/// dh_installsystemd write it for one unit (debhelper's autoscripts
/// postinst-sysusers, postinst-systemd-enable and
/// postinst-systemd-restart), in the core's shape: on configure its user
/// created first (from its own sysusers.d file, never the core's), then
/// the unit enabled unless the administrator disabled it, then, with
/// systemd running, a daemon-reload and a start on an install or a
/// restart on an upgrade, so the unit never starts before its User=
/// exists. No bus policy to reload, nothing of the manager's or the
/// instances'. The header names the bff's package.
#[test]
fn the_bff_deb_postinst_creates_its_user_enables_and_starts_the_bff() {
    let scripts = deb_scripts(Component::Bff);
    let text = &scripts
        .iter()
        .find(|(n, _)| *n == "postinst")
        .expect("a postinst")
        .1;
    let configure = at(
        text,
        r#"if [ "$1" = "configure" ] || [ "$1" = "abort-upgrade" ] || [ "$1" = "abort-deconfigure" ] || [ "$1" = "abort-remove" ] ; then"#,
    );
    let users = at(
        text,
        r#"systemd-sysusers ${DPKG_ROOT:+--root="$DPKG_ROOT"} private-ai-bff.conf"#,
    );
    let was = at(
        text,
        "deb-systemd-helper --quiet was-enabled private-ai-bff.service",
    );
    at(
        text,
        "deb-systemd-helper enable private-ai-bff.service >/dev/null || true",
    );
    at(
        text,
        "deb-systemd-helper update-state private-ai-bff.service >/dev/null || true",
    );
    let running = at(text, "if [ -d /run/systemd/system ]; then");
    let reload = at(text, "systemctl --system daemon-reload >/dev/null || true");
    let upgrade = at(text, r#"if [ -n "$2" ]; then"#);
    let restart = at(
        text,
        "deb-systemd-invoke restart private-ai-bff.service >/dev/null || true",
    );
    let start = at(
        text,
        "deb-systemd-invoke start private-ai-bff.service >/dev/null || true",
    );
    assert!(configure < users && users < was && was < running, "{text}");
    assert!(running < reload && reload < upgrade, "{text}");
    assert!(upgrade < restart && restart < start, "{text}");
    assert!(text.contains("private-ai-framework-bff"), "{text}");
    for other in [
        " private-ai.conf",
        "busctl",
        "private-ai-manager",
        "llama.cpp@",
        "private-ai-framework-llama",
    ] {
        assert!(
            !text.contains(other),
            "{other} in the bff's postinst:\n{text}"
        );
    }
}

/// prerm stops the bff before its files are replaced (on upgrade and
/// removal: pinned with the scripts run, below), never in a chroot
/// install or without systemd running; postrm reloads
/// systemd after a removal and forgets the enablement on purge
/// (postrm-systemd-reload-only, postrm-systemd). Nothing is deleted.
#[test]
fn the_bff_deb_prerm_and_postrm_stop_it_on_removal() {
    let scripts = deb_scripts(Component::Bff);
    let prerm = &scripts
        .iter()
        .find(|(n, _)| *n == "prerm")
        .expect("a prerm")
        .1;
    let guard = at(prerm, r#"[ -z "$DPKG_ROOT" ]"#);
    let running = at(prerm, "[ -d /run/systemd/system ]");
    let stop = at(
        prerm,
        "deb-systemd-invoke stop private-ai-bff.service >/dev/null || true",
    );
    assert!(guard < stop && running < stop, "{prerm}");

    let postrm = &scripts
        .iter()
        .find(|(n, _)| *n == "postrm")
        .expect("a postrm")
        .1;
    let removed = at(
        postrm,
        r#"if [ "$1" = remove ] && [ -d /run/systemd/system ] ; then"#,
    );
    let reload = at(
        postrm,
        "systemctl --system daemon-reload >/dev/null || true",
    );
    assert!(removed < reload, "{postrm}");
    let purge = at(postrm, r#"if [ "$1" = "purge" ]; then"#);
    let forget = at(
        postrm,
        "deb-systemd-helper purge private-ai-bff.service >/dev/null || true",
    );
    assert!(purge < forget, "{postrm}");
    for (name, text) in &scripts {
        for other in ["private-ai-manager", "llama.cpp@"] {
            assert!(!text.contains(other), "{name} names {other}:\n{text}");
        }
        // The postrm's purge removes bff.ini (p4_the_bff_postrm_removes_bff_ini_on_purge).
        if *name != "postrm" {
            assert!(!text.contains("rm "), "{name} removes a file:\n{text}");
        }
        // The postinst's bff.ini write is the one place /etc/private-ai
        // may appear (p4_the_bff_install_scripts_name_etc_private_ai_only_for_bff_ini).
        if *name != "postinst" && *name != "postrm" {
            assert!(
                !text.contains("/etc/private-ai"),
                "{name} names /etc/private-ai:\n{text}"
            );
        }
    }
}

/// Each package handles its own unit: the core package's scripts
/// never start, stop or forget the bff.
#[test]
fn the_core_scripts_leave_the_bff_alone() {
    for (name, text) in deb_scripts(Component::Core) {
        assert!(!text.contains("private-ai-bff"), "{name}:\n{text}");
    }
    let rpm = rpm_scriptlets(Component::Core);
    assert!(!rpm.contains("private-ai-bff"), "{rpm}");
}

/// The bff's postinst runs systemd-sysusers, so its `.deb` asks for it
/// as the core's does, as dh_installsysusers adds it to misc:Depends;
/// deb-systemd-helper and deb-systemd-invoke come from
/// init-system-helpers, which is Essential.
#[test]
fn the_bff_deb_depends_on_systemd_sysusers() {
    assert_eq!(
        deb_depends(Component::Bff),
        "systemd | systemd-standalone-sysusers | systemd-sysusers"
    );
}

/// The bff's `.rpm` scriptlets, the same shape as the manager's
/// (Fedora's systemd macros written out): its user created from its own
/// sysusers.d file in %post before anything else, enabled on the first install,
/// disabled and stopped on the last removal, a daemon-reload after a
/// removal, and in %posttrans a daemon-reload and a restart of the bff
/// when it is enabled, so an administrator's disable holds. Nothing of
/// the manager's, the instances' or the bus.
#[test]
fn the_bff_rpm_scriptlets_enable_start_and_stop_the_bff() {
    let text = rpm_scriptlets(Component::Bff);
    let names: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with('%'))
        .map(str::trim)
        .collect();
    assert_eq!(
        names,
        ["%pre", "%post", "%preun", "%postun", "%posttrans"],
        "{text}"
    );

    let post = scriptlet(&text, "%post");
    let users = at(&post, "systemd-sysusers private-ai-bff.conf || :");
    let first = at(&post, "if [ $1 -eq 1 ]; then");
    let enable = at(&post, "systemctl enable private-ai-bff.service || :");
    assert!(users < first && first < enable, "{post}");

    let preun = scriptlet(&text, "%preun");
    let removal = at(&preun, "if [ $1 -eq 0 ]");
    let disable = at(
        &preun,
        "systemctl disable --now private-ai-bff.service || :",
    );
    assert!(removal < disable, "{preun}");

    let postun = scriptlet(&text, "%postun");
    at(&postun, "systemctl daemon-reload || :");

    let posttrans = scriptlet(&text, "%posttrans");
    let reload = at(&posttrans, "systemctl daemon-reload || :");
    let enabled = at(
        &posttrans,
        "if systemctl is-enabled --quiet private-ai-bff.service; then",
    );
    let restart = at(&posttrans, "systemctl restart private-ai-bff.service || :");
    assert!(reload < enabled && enabled < restart, "{posttrans}");

    for name in ["%pre", "%post", "%preun", "%postun", "%posttrans"] {
        parses(name, &scriptlet(&text, name));
    }
    for other in [
        " private-ai.conf",
        "busctl",
        "private-ai-manager",
        "llama.cpp@",
        "rm ",
    ] {
        assert!(!text.contains(other), "{other} in:\n{text}");
    }
    // %post's bff.ini write is the one place /etc/private-ai may appear
    // (p4_the_bff_install_scripts_name_etc_private_ai_only_for_bff_ini).
    for name in ["%pre", "%preun", "%postun", "%posttrans"] {
        let body = scriptlet(&text, name);
        assert!(
            !body.contains("/etc/private-ai"),
            "{name} names /etc/private-ai:\n{body}"
        );
    }
}

/// Every generated file of the manager's services, its maintainer
/// scripts included, names the package that installs it now, the
/// core's, never the never-published `-llama`. The instance unit is the
/// engine's (pinned below), and so are its shipped defaults, which carry
/// no header (`the_engine_ships_its_defaults_read_only`), and its
/// `llama.cpp.target`, which carries the engine's header
/// (`rs2_the_engine_ships_a_static_llama_cpp_target`).
#[test]
fn the_system_files_and_scripts_name_the_core_package() {
    let mut texts: Vec<(String, String)> = files()
        .into_iter()
        .filter(|(p, _)| {
            ![
                BFF_UNIT,
                BFF_SYSUSERS,
                GATEWAY_UNIT,
                GATEWAY_SYSUSERS,
                GATEWAY_INI,
                INSTANCE_UNIT,
                TARGET_UNIT,
                DEFAULT_SERVER,
                DEFAULT_MODELS,
                DEFAULT_INSTANCE_PROFILES,
                DEFAULT_INSTANCES,
                TMPFILES,
            ]
            .contains(p)
        })
        .map(|(p, t)| (p.to_string(), t))
        .collect();
    texts.extend(
        deb_scripts(Component::Core)
            .into_iter()
            .map(|(n, t)| (n.to_string(), t)),
    );
    for (name, text) in &texts {
        assert!(
            text.contains("Installed by the private-ai-framework-core package"),
            "{name}:\n{text}"
        );
        assert!(
            !text.contains("private-ai-framework-llama"),
            "{name}:\n{text}"
        );
    }
}

// ── The engine's instance unit and its scripts ──────────────────────

/// The instance unit is the engine's (`llama.cpp`), but runs the
/// framework's launcher, which the engine does not require (the core
/// requires the engine, not the reverse): without pai-manager the unit
/// does not run (systemd.unit(5) ConditionFileIsExecutable=: an unmet
/// condition skips the start, no failure). Its header names the
/// engine's package.
#[test]
fn the_instance_unit_is_the_engines_and_runs_only_with_the_launcher() {
    let unit = instance_unit();
    assert!(
        section(&unit, "[Unit]")
            .contains(&"ConditionFileIsExecutable=/usr/libexec/private-ai/pai-manager"),
        "{unit}"
    );
    assert!(
        unit.contains("Installed by the llama.cpp package"),
        "{unit}"
    );
    assert!(!unit.contains("private-ai-framework-core"), "{unit}");
    assert_eq!(components::of(INSTANCE_UNIT), Component::Llama);
    for (name, text) in deb_scripts(Component::Llama) {
        assert!(
            text.contains("Installed by the llama.cpp package"),
            "{name}:\n{text}"
        );
    }
}

/// Each package handles its own units: the core's scripts handle the
/// manager only, never an instance (the engine's), the engine's never
/// the manager or the bff.
#[test]
fn the_core_scripts_leave_the_instances_to_the_engine() {
    let mut core: Vec<String> = deb_scripts(Component::Core)
        .into_iter()
        .map(|(_, t)| t)
        .collect();
    core.push(rpm_scriptlets(Component::Core));
    for text in &core {
        assert!(!text.contains("llama.cpp@"), "{text}");
    }
    let mut engine: Vec<String> = deb_scripts(Component::Llama)
        .into_iter()
        .map(|(_, t)| t)
        .collect();
    engine.push(rpm_scriptlets(Component::Llama));
    for text in &engine {
        for other in ["private-ai-manager", "private-ai-bff", "busctl", "sysusers"] {
            assert!(!text.contains(other), "{other} in:\n{text}");
        }
    }
}

// ── The scripts run, with fake system tools ─────────────────────────

/// Where the engine's scripts record the instances that were running
/// before an upgrade, one unit name per line, for the scripts that run
/// after the new files are in place. Under /run: a tmpfs, emptied at
/// boot, when the enabled instances start on their own anyway. A file
/// named after the package directly in /run rather than a directory:
/// no unit's RuntimeDirectory= (which systemd removes when that unit
/// stops) can own or clean it, and there is nothing to create first.
const RECORD: &str = "/run/llama.cpp.instances";

/// The engine's configuration directory, where the instance files live
/// (`paths::engine_config_dir` in pai-core).
const ENGINE_ETC: &str = "/etc/llama.cpp";
/// The framework's configuration directory (`paths::system_config_dir`
/// outside Windows), where the Hugging Face account's two files sit
/// (M5h, ARCHITECTURE.md "(9) M5").
const SYSTEM_ETC: &str = "/etc/private-ai";
/// Where the engine's package ships the defaults, read-only.
const ENGINE_DEFAULTS: &str = "/usr/share/private-ai/llama.cpp";
/// The sandbox's stand-in for the shipped server file: the starting
/// values a fresh install needs, no address (the real one is pinned by
/// `the_engine_ships_its_defaults_read_only`).
const SHIPPED_SERVER: &str = "[Server]\n";
/// The sandbox's stand-in for the shipped instance profile pool (the
/// real text is pinned by `the_engine_ships_the_instance_profile_pool`).
const SHIPPED_INSTANCE_PROFILES: &str = "[default]\nServerProfile = default\n";
/// The sandbox's stand-in for the shipped instance record: the instance
/// `default`, its instance profile, and the address it listens on (the
/// real text is pinned by `the_engine_ships_the_instance_record`).
const SHIPPED_INSTANCES: &str =
    "[default]\nInstanceProfile = default\nHostname = localhost\nPort = 9931\n";

/// What `systemctl list-units --plain --no-legend --state=active
/// 'llama.cpp@*.service'` printed on a machine with an instance running
/// (Ubuntu 26.04, systemd 259), with a second instance added.
const ACTIVE: &str = "llama.cpp@default.service  loaded active running llama.cpp server default (Private AI Framework)\n\
                          llama.cpp@gpu1.service     loaded active running llama.cpp server gpu1 (Private AI Framework)\n";

/// A scratch directory with fake `systemctl`, `deb-systemd-invoke`,
/// `deb-systemd-helper`, `systemd-sysusers`, `systemd-tmpfiles` and `busctl`, each logging
/// its name and arguments, a line per call; the fake systemctl answers
/// `list-units` with the lines in `active` and every other call with
/// success (`is-enabled` included).
struct Sandbox {
    dir: std::path::PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("xtask-scripts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.join("systemd")).unwrap();
        let log = dir.join("log");
        for tool in [
            "systemctl",
            "deb-systemd-invoke",
            "deb-systemd-helper",
            "systemd-sysusers",
            "systemd-tmpfiles",
            "busctl",
            "chown",
            "chgrp",
        ] {
            let mut body = if tool == "systemctl" {
                // Each call says whether the engine's server file is in
                // place at that moment (`has-default=yes|no`).
                format!(
                    "#!/bin/sh\nif [ -f \"{}\" ]; then d=yes; else d=no; fi\n\
                         echo \"{tool} $* has-default=$d\" >> \"{}\"\n",
                    dir.join("etc-engine").join("server@default.ini").display(),
                    log.display()
                )
            } else {
                format!("#!/bin/sh\necho \"{tool} $*\" >> \"{}\"\n", log.display())
            };
            if tool == "systemctl" {
                body.push_str(&format!(
                    "case \" $* \" in *\" list-units \"*) cat \"{}\" 2>/dev/null ;; esac\n",
                    dir.join("active").display()
                ));
            }
            body.push_str("exit 0\n");
            let p = bin.join(tool);
            std::fs::write(&p, body).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // getent: the group private-ai exists only once `set_group(true)`.
        let getent = format!(
            "#!/bin/sh\necho \"getent $*\" >> \"{log}\"\n\
                 if [ \"$1\" = group ] && [ \"$2\" = private-ai ] && [ -f \"{flag}\" ]; then\n\
                 \techo 'private-ai:x:990:'\n\texit 0\nfi\nexit 2\n",
            log = log.display(),
            flag = dir.join("group-exists").display()
        );
        // install(1) without the chown a non-root user may not make:
        // logs its arguments, copies (or makes directories) and applies
        // -m; -g and -o are only logged.
        let install = format!(
            "#!/bin/sh\necho \"install $*\" >> \"{log}\"\n{}",
            r#"mode=""; dir=0; parents=0; files=""
while [ $# -gt 0 ]; do
	case "$1" in
		-m|--mode) mode="$2"; shift 2 ;;
		--mode=*) mode="${1#--mode=}"; shift ;;
		-dm*) dir=1; mode="${1#-dm}"; shift ;;
		-Dm*) parents=1; mode="${1#-Dm}"; shift ;;
		-m*) mode="${1#-m}"; shift ;;
		-g|-o|--group|--owner) shift 2 ;;
		-d|--directory) dir=1; shift ;;
		-D) parents=1; shift ;;
		-*) shift ;;
		*) files="$files $1"; shift ;;
	esac
done
if [ "$dir" = 1 ]; then
	for d in $files; do mkdir -p "$d" || exit 1; if [ -n "$mode" ]; then chmod "$mode" "$d"; fi; done
	exit 0
fi
set -- $files
src="$1"; eval dst=\${$#}
if [ -d "$dst" ]; then dst="$dst/$(basename "$src")"; fi
if [ "$parents" = 1 ]; then mkdir -p "$(dirname "$dst")"; fi
cp "$src" "$dst" || exit 1
if [ -n "$mode" ]; then chmod "$mode" "$dst"; fi
exit 0
"#,
            log = log.display()
        );
        for (tool, body) in [("getent", getent), ("install", install)] {
            let p = bin.join(tool);
            std::fs::write(&p, body).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // The engine's shipped defaults, as the package installs them.
        let share = dir.join("share-engine");
        std::fs::create_dir_all(&share).unwrap();
        std::fs::write(share.join("server@default.ini"), SHIPPED_SERVER).unwrap();
        std::fs::write(share.join("models.ini"), "").unwrap();
        std::fs::write(
            share.join("instance-profiles.ini"),
            SHIPPED_INSTANCE_PROFILES,
        )
        .unwrap();
        std::fs::write(share.join("instances.ini"), SHIPPED_INSTANCES).unwrap();
        Sandbox { dir }
    }

    fn record(&self) -> std::path::PathBuf {
        self.dir.join("record")
    }

    /// The sandbox's `/etc/llama.cpp`.
    fn etc(&self) -> std::path::PathBuf {
        self.dir.join("etc-engine")
    }

    /// The sandbox's `/etc/private-ai`.
    fn system_etc(&self) -> std::path::PathBuf {
        self.dir.join("etc-private-ai")
    }

    /// The sandbox's `/etc/systemd/system`.
    fn units(&self) -> std::path::PathBuf {
        self.dir.join("etc-systemd")
    }

    /// Whether the group private-ai exists, for the fake getent.
    fn set_group(&self, exists: bool) {
        let flag = self.dir.join("group-exists");
        if exists {
            std::fs::write(flag, "").unwrap();
        } else {
            let _ = std::fs::remove_file(flag);
        }
    }

    fn set_active(&self, text: &str) {
        std::fs::write(self.dir.join("active"), text).unwrap();
    }

    /// The recorded unit names, None when there is no record.
    fn recorded(&self) -> Option<Vec<String>> {
        std::fs::read_to_string(self.record()).ok().map(|t| {
            t.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect()
        })
    }

    /// Runs `script` with `args`, its /run paths moved into the
    /// sandbox (systemd running unless `systemd` is false), and returns
    /// the calls the fakes logged by this run.
    fn run(
        &self,
        script: &str,
        args: &[&str],
        systemd: bool,
        dpkg_root: Option<&str>,
    ) -> Vec<String> {
        let systemd_dir = if systemd {
            self.dir.join("systemd")
        } else {
            self.dir.join("no-systemd")
        };
        let text = script
            .replace(RECORD, &self.record().display().to_string())
            .replace("/run/systemd/system", &systemd_dir.display().to_string())
            .replace(
                ENGINE_DEFAULTS,
                &self.dir.join("share-engine").display().to_string(),
            )
            .replace(ENGINE_ETC, &self.etc().display().to_string())
            .replace(SYSTEM_ETC, &self.system_etc().display().to_string())
            .replace(SYSTEM_UNITS, &self.units().display().to_string());
        // Nothing may reach the real system: every /run, /etc and
        // /usr/share/private-ai path is moved, and the tools are called
        // through PATH only.
        assert!(
            !text.contains("/run/"),
            "a /run path the test does not move:\n{script}"
        );
        for real in ["/etc/", "/usr/share/private-ai"] {
            assert!(
                !text.contains(real),
                "a {real} path the test does not move:\n{script}"
            );
        }
        self.exec(&text, script, args, dpkg_root)
    }

    /// Runs `script` as dpkg runs it for a chroot install: `DPKG_ROOT`
    /// set to `root` (a directory of the sandbox) and the engine's
    /// paths left as they are, so the script must reach them through
    /// `$DPKG_ROOT`. Refused before it runs when one of them is not
    /// prefixed with it, so the host's /etc is never written. The /run
    /// paths are moved as in [`Sandbox::run`], systemd running.
    fn run_chroot(&self, script: &str, args: &[&str], root: &std::path::Path) -> Vec<String> {
        let text = script
            .replace(RECORD, &self.record().display().to_string())
            .replace(
                "/run/systemd/system",
                &self.dir.join("systemd").display().to_string(),
            );
        assert!(
            !text.contains("/run/"),
            "a /run path the test does not move:\n{script}"
        );
        let mut rest = text.clone();
        for path in [ENGINE_ETC, ENGINE_DEFAULTS, SYSTEM_UNITS, SYSTEM_ETC] {
            for prefix in ["${DPKG_ROOT}", "$DPKG_ROOT"] {
                rest = rest.replace(&format!("{prefix}{path}"), "<root>");
            }
        }
        for real in ["/etc/", "/usr/share/private-ai"] {
            assert!(
                !rest.contains(real),
                "a {real} path not under $DPKG_ROOT in a chroot install:\n{script}"
            );
        }
        self.exec(&text, script, args, Some(&root.display().to_string()))
    }

    /// Writes `text` (the moved `script`) and runs it with `args` and
    /// the fakes first on PATH; returns the calls they logged.
    fn exec(
        &self,
        text: &str,
        script: &str,
        args: &[&str],
        dpkg_root: Option<&str>,
    ) -> Vec<String> {
        for abs in [
            "/bin/systemctl",
            "/usr/bin/deb-systemd",
            "/usr/bin/busctl",
            "/bin/install",
            "/bin/chown",
            "/bin/chgrp",
            "/bin/getent",
        ] {
            assert!(!text.contains(abs), "{abs} bypasses the fakes:\n{script}");
        }
        let file = self.dir.join("script");
        std::fs::write(&file, text).unwrap();
        let log = self.dir.join("log");
        let _ = std::fs::remove_file(&log);
        let mut cmd = std::process::Command::new("sh");
        cmd.arg(&file)
            .args(args)
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.dir.join("bin").display()),
            )
            .env_remove("DPKG_ROOT");
        if let Some(root) = dpkg_root {
            cmd.env("DPKG_ROOT", root);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{args:?} failed: {}\n{text}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }
}

/// The administrator's unit directory, where `systemctl enable` puts
/// the links of an enabled instance (systemd.unit(5), "Unit File Load
/// Path": `/etc/systemd/system`). The sandbox moves it.
const SYSTEM_UNITS: &str = "/etc/systemd/system";

/// Enables instance `id` as `systemctl enable llama.cpp@<id>` does with
/// the template's `WantedBy=multi-user.target`: a link
/// `multi-user.target.wants/llama.cpp@<id>.service` under `units`,
/// pointing at `target` (the template's file, gone once the package's
/// files are removed).
fn enable_instance(units: &std::path::Path, id: &str, target: &std::path::Path) {
    let wants = units.join("multi-user.target.wants");
    std::fs::create_dir_all(&wants).unwrap();
    std::os::unix::fs::symlink(target, wants.join(format!("llama.cpp@{id}.service"))).unwrap();
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn deb(c: Component, name: &str) -> String {
    deb_scripts(c)
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("{c:?} has no {name}"))
        .1
}

/// The index of the first call whose words hold every one of `words`.
fn call(log: &[String], words: &[&str]) -> Option<usize> {
    log.iter().position(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        words.iter().all(|x| w.contains(x))
    })
}

/// The index of the first `install` call naming `name` (the paths on the
/// line are whole paths, so this matches the file name inside them).
fn installs(log: &[String], name: &str) -> Option<usize> {
    log.iter()
        .position(|l| l.split_whitespace().next() == Some("install") && l.contains(name))
}

/// Whether a call starts (or restarts) `unit`.
fn starts(log: &[String], unit: &str) -> bool {
    call(log, &["start", unit]).is_some() || call(log, &["restart", unit]).is_some()
}

/// Whether any call starts or restarts an instance.
fn starts_an_instance(log: &[String]) -> bool {
    log.iter().any(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        (w.contains(&"start") || w.contains(&"restart") || w.contains(&"try-restart"))
            && l.contains("llama.cpp@")
    })
}

/// Whether a call stops the instances (by pattern or by name).
fn stop_instances(log: &[String]) -> Option<usize> {
    log.iter()
        .position(|l| l.split_whitespace().any(|w| w == "stop") && l.contains("llama.cpp@"))
}

/// The engine's prerm, before its files are replaced (deb-prerm(5):
/// `prerm upgrade <new-version>`, `prerm remove`, `prerm deconfigure
/// in-favour <package> <version>`): it records the active instances,
/// one unit name per line, then stops them. `failed-upgrade` (the new
/// package's prerm, after the old one failed) does nothing, nor does a
/// chroot install (`DPKG_ROOT`) or a system without systemd running.
#[test]
fn the_engine_prerm_records_the_running_instances_and_stops_them() {
    let prerm = deb(Component::Llama, "prerm");
    for args in [
        &["upgrade", "1:1.0.1+pai1"][..],
        &["remove"][..],
        &["deconfigure", "in-favour", "llama-cpp-other", "1.0"][..],
    ] {
        let sb = Sandbox::new("engine-prerm");
        sb.set_active(ACTIVE);
        let log = sb.run(&prerm, args, true, None);
        assert_eq!(
            sb.recorded(),
            Some(vec![
                "llama.cpp@default.service".to_string(),
                "llama.cpp@gpu1.service".to_string()
            ]),
            "{args:?}: {log:?}"
        );
        let listed = call(&log, &["list-units"]).unwrap_or_else(|| panic!("{args:?}: {log:?}"));
        let stopped = stop_instances(&log).unwrap_or_else(|| panic!("{args:?}: {log:?}"));
        assert!(listed < stopped, "recorded before the stop: {log:?}");
        assert!(!starts_an_instance(&log), "{log:?}");
    }
    for (args, systemd, root) in [
        (
            &["failed-upgrade", "1:1.0.0+pai1", "1:1.0.1+pai1"][..],
            true,
            None,
        ),
        (&["upgrade", "1:1.0.1+pai1"][..], true, Some("/srv/chroot")),
        (&["upgrade", "1:1.0.1+pai1"][..], false, None),
    ] {
        let sb = Sandbox::new("engine-prerm-none");
        sb.set_active(ACTIVE);
        let log = sb.run(&prerm, args, systemd, root);
        assert_eq!(
            stop_instances(&log),
            None,
            "{args:?} {systemd} {root:?}: {log:?}"
        );
        assert_eq!(sb.recorded(), None, "{args:?} {systemd} {root:?}");
    }
}

/// The engine's postinst, once the new files are in place (configure,
/// or abort-* when an upgrade or removal is rolled back): systemd reads
/// the new unit, the recorded instances start again, each by name, and
/// the record is gone. Without a record nothing starts: an instance
/// that was stopped stays stopped (no try-restart of a pattern).
#[test]
fn the_engine_postinst_starts_again_the_recorded_instances() {
    let postinst = deb(Component::Llama, "postinst");
    for args in [
        &["configure", "1:1.0.0+pai1"][..],
        &["abort-upgrade", "1:1.0.1+pai1"][..],
        &["abort-remove"][..],
    ] {
        let sb = Sandbox::new("engine-postinst");
        std::fs::write(
            sb.record(),
            "llama.cpp@default.service\nllama.cpp@gpu1.service\n",
        )
        .unwrap();
        let log = sb.run(&postinst, args, true, None);
        let reload = call(&log, &["daemon-reload"]).unwrap_or_else(|| panic!("{args:?}: {log:?}"));
        for unit in ["llama.cpp@default.service", "llama.cpp@gpu1.service"] {
            let start = call(&log, &["start", unit])
                .unwrap_or_else(|| panic!("{unit} not started, {args:?}: {log:?}"));
            assert!(reload < start, "{log:?}");
        }
        assert!(
            !log.iter()
                .any(|l| l.contains("try-restart") || l.contains("llama.cpp@*")),
            "{log:?}"
        );
        assert!(!sb.record().exists(), "{args:?}: the record is left");
    }
    for args in [&["configure", "1:1.0.0+pai1"][..], &["configure"][..]] {
        let sb = Sandbox::new("engine-postinst-none");
        let log = sb.run(&postinst, args, true, None);
        assert!(!starts_an_instance(&log), "{args:?}: {log:?}");
    }
}

/// The engine's postrm forgets a record left by a removal, so a later
/// install of the engine starts nothing it did not stop itself.
#[test]
fn the_engine_postrm_forgets_the_record_on_removal() {
    let postrm = deb(Component::Llama, "postrm");
    let sb = Sandbox::new("engine-postrm");
    std::fs::write(sb.record(), "llama.cpp@default.service\n").unwrap();
    let log = sb.run(&postrm, &["remove"], true, None);
    assert!(!sb.record().exists(), "{log:?}");
    assert!(!starts_an_instance(&log), "{log:?}");
}

/// The core's prerm stops the manager before its files are replaced,
/// on upgrade, removal and deconfigure; never on failed-upgrade, in a
/// chroot install or without systemd. Its postinst starts it again on
/// configure with an old version. Neither touches an instance.
#[test]
fn the_core_scripts_stop_the_manager_before_an_upgrade_and_start_it_after() {
    let prerm = deb(Component::Core, "prerm");
    for args in [
        &["upgrade", "2.99.2"][..],
        &["remove"][..],
        &["deconfigure", "in-favour", "other", "1.0"][..],
    ] {
        let sb = Sandbox::new("core-prerm");
        sb.set_active(ACTIVE);
        let log = sb.run(&prerm, args, true, None);
        assert!(
            call(&log, &["stop", "private-ai-manager.service"]).is_some(),
            "{args:?}: {log:?}"
        );
        assert!(!log.iter().any(|l| l.contains("llama.cpp@")), "{log:?}");
    }
    for (args, systemd, root) in [
        (&["failed-upgrade", "2.99.1", "2.99.2"][..], true, None),
        (&["upgrade", "2.99.2"][..], true, Some("/srv/chroot")),
        (&["upgrade", "2.99.2"][..], false, None),
    ] {
        let sb = Sandbox::new("core-prerm-none");
        let log = sb.run(&prerm, args, systemd, root);
        assert_eq!(
            call(&log, &["stop", "private-ai-manager.service"]),
            None,
            "{args:?}: {log:?}"
        );
    }
    let postinst = deb(Component::Core, "postinst");
    let sb = Sandbox::new("core-postinst");
    let log = sb.run(&postinst, &["configure", "2.99.1"], true, None);
    assert!(starts(&log, "private-ai-manager.service"), "{log:?}");
    assert!(!log.iter().any(|l| l.contains("llama.cpp@")), "{log:?}");
}

/// The bff's prerm stops it before its files are replaced, on upgrade
/// and removal (not on failed-upgrade), and its postinst starts it again
/// on configure with an old version.
#[test]
fn the_bff_scripts_stop_it_before_an_upgrade_and_start_it_after() {
    let prerm = deb(Component::Bff, "prerm");
    for args in [&["upgrade", "2.99.2"][..], &["remove"][..]] {
        let sb = Sandbox::new("bff-prerm");
        let log = sb.run(&prerm, args, true, None);
        assert!(
            call(&log, &["stop", "private-ai-bff.service"]).is_some(),
            "{args:?}: {log:?}"
        );
    }
    for (args, systemd, root) in [
        (&["failed-upgrade", "2.99.1", "2.99.2"][..], true, None),
        (&["upgrade", "2.99.2"][..], true, Some("/srv/chroot")),
        (&["upgrade", "2.99.2"][..], false, None),
    ] {
        let sb = Sandbox::new("bff-prerm-none");
        let log = sb.run(&prerm, args, systemd, root);
        assert_eq!(
            call(&log, &["stop", "private-ai-bff.service"]),
            None,
            "{args:?}: {log:?}"
        );
    }
    let postinst = deb(Component::Bff, "postinst");
    let sb = Sandbox::new("bff-postinst");
    let log = sb.run(&postinst, &["configure", "2.99.1"], true, None);
    assert!(starts(&log, "private-ai-bff.service"), "{log:?}");
}

// rpm runs, on an upgrade: the new package's %pretrans and %pre, its
// files installed, its %post, then the old package's %preun, its files
// removed, its %postun, and the new %posttrans last (rpm-scriptlets(7);
// Fedora Packaging Guidelines, "Scriptlets", "Ordering"). The old
// %preun runs after the new files are in place, so the stop before an
// upgrade is in the new package's %pre: its $1 is the number of
// versions installed once it is done, 1 on an install, 2 or more on an
// upgrade; %preun's is 0 on the last removal.

/// The engine's `.rpm`: %pre on an upgrade records the active instances
/// and stops them (nothing on a first install, nothing without
/// systemd); %posttrans starts the recorded ones and forgets the
/// record, and starts nothing without one; %preun on the last removal
/// stops them, and does nothing on the old package's %preun of an
/// upgrade ($1 = 1), when the new %posttrans has yet to run.
#[test]
fn the_engine_rpm_scriptlets_stop_the_instances_and_start_them_again() {
    let text = rpm_scriptlets(Component::Llama);
    let names: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with('%'))
        .map(str::trim)
        .collect();
    for want in ["%pre", "%preun", "%posttrans"] {
        assert!(names.contains(&want), "{want} missing:\n{text}");
    }
    for name in &names {
        parses(name, &scriptlet(&text, name));
    }
    let pre = format!("#!/bin/sh\n{}\n", scriptlet(&text, "%pre"));
    let posttrans = format!("#!/bin/sh\n{}\n", scriptlet(&text, "%posttrans"));
    let preun = format!("#!/bin/sh\n{}\n", scriptlet(&text, "%preun"));

    let sb = Sandbox::new("engine-rpm-pre");
    sb.set_active(ACTIVE);
    let log = sb.run(&pre, &["2"], true, None);
    assert_eq!(
        sb.recorded(),
        Some(vec![
            "llama.cpp@default.service".to_string(),
            "llama.cpp@gpu1.service".to_string()
        ]),
        "{log:?}"
    );
    let listed = call(&log, &["list-units"]).unwrap_or_else(|| panic!("{log:?}"));
    let stopped = stop_instances(&log).unwrap_or_else(|| panic!("{log:?}"));
    assert!(listed < stopped, "{log:?}");

    let log = sb.run(&posttrans, &[], true, None);
    for unit in ["llama.cpp@default.service", "llama.cpp@gpu1.service"] {
        assert!(call(&log, &["start", unit]).is_some(), "{unit}: {log:?}");
    }
    assert!(!sb.record().exists(), "the record is left: {log:?}");
    let log = sb.run(&posttrans, &[], true, None);
    assert!(
        !starts_an_instance(&log),
        "no record, nothing starts: {log:?}"
    );

    for (args, systemd) in [(&["1"][..], true), (&["2"][..], false)] {
        let sb = Sandbox::new("engine-rpm-pre-none");
        sb.set_active(ACTIVE);
        let log = sb.run(&pre, args, systemd, None);
        assert_eq!(stop_instances(&log), None, "{args:?} {systemd}: {log:?}");
        assert_eq!(sb.recorded(), None, "{args:?} {systemd}");
    }

    let sb = Sandbox::new("engine-rpm-preun");
    let log = sb.run(&preun, &["0"], true, None);
    assert!(stop_instances(&log).is_some(), "{log:?}");
    let log = sb.run(&preun, &["1"], true, None);
    assert_eq!(stop_instances(&log), None, "{log:?}");
    assert!(!text.contains("try-restart"), "{text}");
}

/// The core's `.rpm` %pre stops the manager on an upgrade only (the
/// %posttrans restarts it, pinned above); the bff's the same for the bff.
#[test]
fn the_rpm_pre_stops_the_manager_and_the_bff_on_an_upgrade() {
    for (c, unit) in [
        (Component::Core, "private-ai-manager.service"),
        (Component::Bff, "private-ai-bff.service"),
    ] {
        let text = rpm_scriptlets(c);
        let pre = format!("#!/bin/sh\n{}\n", scriptlet(&text, "%pre"));
        let sb = Sandbox::new("rpm-pre");
        let log = sb.run(&pre, &["2"], true, None);
        assert!(call(&log, &["stop", unit]).is_some(), "{c:?}: {log:?}");
        assert!(
            !log.iter().any(|l| l.contains("llama.cpp@")),
            "{c:?}: {log:?}"
        );
        for (args, systemd) in [(&["1"][..], true), (&["2"][..], false)] {
            let log = sb.run(&pre, args, systemd, None);
            assert_eq!(
                call(&log, &["stop", unit]),
                None,
                "{c:?} {args:?} {systemd}: {log:?}"
            );
        }
    }
}

// ── The engine's configuration and its shipped defaults ─────────────

/// The engine's package ships its defaults read-only in
/// /usr/share/private-ai/llama.cpp: `server@default.ini`, the engine's
/// starting values, checked in as
/// `crates/core/defaults/server@default.ini` (pai-core pins its content),
/// and an empty `models.ini`. The server file names no folder: an
/// instance without a ModelsDir uses the shared models folder
/// (`paths::instance_models_dir`), and its snapshots go in
/// `paths::instance_state_dir()/<id>`, both filled in by the launch. The
/// files carry no header: the copy
/// in /etc/llama.cpp is the administrator's and the manager's, never
/// overwritten.
#[test]
fn the_engine_ships_its_defaults_read_only() {
    let checked_in = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/core/defaults/server@default.ini");
    let want = std::fs::read_to_string(&checked_in)
        .unwrap_or_else(|e| panic!("{}: {e}", checked_in.display()));
    let server = file(DEFAULT_SERVER);
    assert_eq!(server, want);
    assert!(server.contains("[Server]"), "{server}");
    assert!(
        !server
            .lines()
            .any(|l| l.trim_start().starts_with("StateDir")),
        "the shipped file sets no StateDir, every instance gets a folder \
             of its own: {server}"
    );
    assert!(
        !server
            .lines()
            .any(|l| l.trim_start().starts_with("ModelsDir")),
        "the shipped file names no models folder: {server}"
    );
    // IP8: the address is not here. A fresh install's `Hostname` and
    // `Port` stand in the instance record, so this file carries none.
    for key in ["Hostname", "Port"] {
        assert!(
            !server
                .lines()
                .any(|l| l.trim_start().starts_with(&format!("{key} = "))),
            "the shipped file sets no {key}, the record answers it: {server}"
        );
    }
    assert_eq!(file(DEFAULT_MODELS), "");
    for path in [DEFAULT_SERVER, DEFAULT_MODELS] {
        assert_eq!(components::of(path), Component::Llama, "{path}");
    }
}

/// Alongside them the engine ships the instance profile pool:
/// `instance-profiles.ini`, one section for the profile `default` with the
/// key `ServerProfile = default` and no model entries, so a fresh install
/// and an upgrade have an instance profile `default` running the server
/// profile `default`, with nothing to write by hand; the record beside it
/// names it in `InstanceProfile`. Checked in as
/// `crates/core/defaults/instance-profiles.ini`, beside the other shipped
/// defaults (the manager owns the file: `pai-core`'s `instance_profiles`
/// pins what the sections and entries mean).
#[test]
fn the_engine_ships_the_instance_profile_pool() {
    let checked_in = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/core/defaults/instance-profiles.ini");
    let want = std::fs::read_to_string(&checked_in)
        .unwrap_or_else(|e| panic!("{}: {e}", checked_in.display()));
    let text = file(DEFAULT_INSTANCE_PROFILES);
    assert_eq!(text, want);
    let keys: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';') && !l.starts_with('#'))
        .collect();
    assert_eq!(keys, ["[default]", "ServerProfile = default"], "{text}");
    assert!(!text.contains("preset"), "an old name: {text}");
    assert!(!text.contains('\u{2014}'), "no em-dash:\n{text}");
    assert!(!text.contains('\r'), "LF, as its siblings: {text:?}");
    assert!(text.is_ascii(), "{text}");
    assert_eq!(components::of(DEFAULT_INSTANCE_PROFILES), Component::Llama);
}

/// The engine ships the instance record beside them: `instances.ini`, one
/// section for the instance `default` with the keys `InstanceProfile =
/// default`, `Hostname = localhost` and `Port = 23620`, so a fresh install
/// and an upgrade have an instance `default` running the instance profile
/// `default` and listening on localhost:23620, with nothing to write by
/// hand (IP8: the address stands in the record, not in the server file).
/// Checked in as `crates/core/defaults/instances.ini`, beside the other
/// shipped defaults: the manager owns the file, it lists the instances
/// from it (`pai-core`'s `paths::instance_ids` pins what the file means).
#[test]
fn the_engine_ships_the_instance_record() {
    let checked_in = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/core/defaults/instances.ini");
    let want = std::fs::read_to_string(&checked_in)
        .unwrap_or_else(|e| panic!("{}: {e}", checked_in.display()));
    let text = file(DEFAULT_INSTANCES);
    assert_eq!(text, want);
    // The file carries a header: the copy in /etc/llama.cpp is the
    // administrator's and the manager's, never overwritten.
    assert!(
        text.lines().next().unwrap_or_default().starts_with("; "),
        "the record carries a header: {text}"
    );
    // The keys, order left out: the section, the profile it runs, and
    // the address the instance listens on.
    let mut keys: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';') && !l.starts_with('#'))
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "Hostname = localhost",
            "InstanceProfile = default",
            "Port = 23620",
            "[default]"
        ],
        "{text}"
    );
    assert!(!text.contains("preset"), "an old name: {text}");
    assert!(!text.contains('\u{2014}'), "no em-dash:\n{text}");
    assert!(!text.contains('\r'), "LF, as its siblings: {text:?}");
    assert!(text.is_ascii(), "{text}");
    assert_eq!(components::of(DEFAULT_INSTANCES), Component::Llama);
}

/// The modes of a file and of a directory.
fn mode(p: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .permissions()
        .mode()
        & 0o7777
}

/// Whether a logged install, chgrp or chown gives `file` the group
/// private-ai.
fn grouped(log: &[String], file: &str) -> bool {
    log.iter().any(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        matches!(
            w.first(),
            Some(&"install") | Some(&"chgrp") | Some(&"chown")
        ) && l.contains(file)
            && w.iter().any(|x| {
                *x == "private-ai"
                    || x.ends_with(":private-ai")
                    || *x == "-gprivate-ai"
                    || *x == "--group=private-ai"
            })
    })
}

/// On configure (an install, or an upgrade from an older version) the
/// engine's postinst copies each shipped default into /etc/llama.cpp
/// when it is missing: the directory 0755, `server@default.ini` 0640
/// with the group private-ai when that group exists (the instances run
/// as its user; the file may later hold a secret), `models.ini` 0644;
/// the record `instances.ini` and the pool `instance-profiles.ini` go
/// as a pair, the pool only when the record is missing (IP8: the two
/// files name one another). So the instance `default` exists from the
/// first install. The copy comes before the recorded instances start
/// again.
#[test]
fn the_engine_postinst_copies_the_defaults_when_missing() {
    let postinst = deb(Component::Llama, "postinst");
    for args in [&["configure"][..], &["configure", "1:1.0.0+pai1"][..]] {
        let sb = Sandbox::new("engine-defaults");
        sb.set_group(true);
        std::fs::write(sb.record(), "llama.cpp@default.service\n").unwrap();
        let log = sb.run(&postinst, args, true, None);
        let etc = sb.etc();
        assert_eq!(mode(&etc), 0o755, "{args:?}: {log:?}");
        assert_eq!(
            std::fs::read_to_string(etc.join("server@default.ini"))
                .ok()
                .as_deref(),
            Some(SHIPPED_SERVER),
            "{args:?}: {log:?}"
        );
        assert_eq!(mode(&etc.join("server@default.ini")), 0o640, "{args:?}");
        assert!(grouped(&log, "server@default.ini"), "{args:?}: {log:?}");
        assert_eq!(
            std::fs::read_to_string(etc.join("models.ini"))
                .ok()
                .as_deref(),
            Some(""),
            "{args:?}: {log:?}"
        );
        assert_eq!(mode(&etc.join("models.ini")), 0o644, "{args:?}");
        assert_eq!(
            std::fs::read_to_string(etc.join("instance-profiles.ini"))
                .ok()
                .as_deref(),
            Some(SHIPPED_INSTANCE_PROFILES),
            "the pool of the pair is copied with the record: {args:?}: {log:?}"
        );
        assert_eq!(mode(&etc.join("instance-profiles.ini")), 0o644, "{args:?}");
        assert_eq!(
            std::fs::read_to_string(etc.join("instances.ini"))
                .ok()
                .as_deref(),
            Some(SHIPPED_INSTANCES),
            "the instance record is copied: {args:?}: {log:?}"
        );
        assert_eq!(mode(&etc.join("instances.ini")), 0o644, "{args:?}");
        let start = call(&log, &["start", "llama.cpp@default.service"])
            .unwrap_or_else(|| panic!("{args:?}: {log:?}"));
        assert!(
            log[start].contains("has-default=yes"),
            "the defaults are copied before the instances start: {log:?}"
        );
        let copied = installs(&log, "instance-profiles.ini").unwrap_or_else(|| {
            panic!("the instance profile pool is not copied: {args:?}: {log:?}")
        });
        assert!(
            copied < start,
            "the instance profile pool is copied before the instances start: {log:?}"
        );
        // The record is read by the manager when it lists the instances,
        // which systemd asks for as they start, so it is in place first.
        assert!(
            !grouped(&log, "instances.ini"),
            "the record is not a secret: {log:?}"
        );
        let copied = installs(&log, "instances.ini")
            .unwrap_or_else(|| panic!("the instance record is not copied: {args:?}: {log:?}"));
        assert!(
            copied < start,
            "the instance record is copied before the instances start: {log:?}"
        );
    }
}

/// Without the group private-ai yet (dpkg configures the engine before
/// the core package, whose postinst creates the user), the server file
/// is copied 0644 root:root: it holds only the shipped defaults, no
/// secret, and the instance's user can read it; the manager's first
/// write makes it 0640 with the group (pai-manager's
/// `a_0644_instance_file_is_0640_after_its_next_write`).
#[test]
fn without_the_group_the_server_file_is_copied_world_readable() {
    let postinst = deb(Component::Llama, "postinst");
    let sb = Sandbox::new("engine-defaults-nogroup");
    sb.set_group(false);
    let log = sb.run(&postinst, &["configure"], true, None);
    let ini = sb.etc().join("server@default.ini");
    assert_eq!(
        std::fs::read_to_string(&ini).ok().as_deref(),
        Some(SHIPPED_SERVER),
        "{log:?}"
    );
    assert_eq!(mode(&ini), 0o644, "{log:?}");
    assert!(!grouped(&log, "server@default.ini"), "{log:?}");
    // The pool of the pair is not a secret and has no group of its
    // own: 0644 with or without the group private-ai.
    let pool = sb.etc().join("instance-profiles.ini");
    assert_eq!(
        std::fs::read_to_string(&pool).ok().as_deref(),
        Some(SHIPPED_INSTANCE_PROFILES),
        "{log:?}"
    );
    assert_eq!(mode(&pool), 0o644, "{log:?}");
    assert!(!grouped(&log, "instance-profiles.ini"), "{log:?}");
    // The record is not a secret either: 0644 with or without the group,
    // and the instances' user reads it through the directory.
    let record = sb.etc().join("instances.ini");
    assert_eq!(
        std::fs::read_to_string(&record).ok().as_deref(),
        Some(SHIPPED_INSTANCES),
        "{log:?}"
    );
    assert_eq!(mode(&record), 0o644, "{log:?}");
    assert!(!grouped(&log, "instances.ini"), "{log:?}");
}

/// What the administrator or the manager wrote is never touched: an
/// upgrade copies only the default that is missing, and leaves every
/// existing file, its content and its mode, as it was (so dpkg asks
/// nothing: the files are no conffiles). The pool is copied only when
/// the record is missing (the IP8 pair): a record in place leaves a
/// missing pool missing. Nothing is moved from the framework's
/// /etc/private-ai.
#[test]
fn the_engine_postinst_never_overwrites_the_configuration() {
    use std::os::unix::fs::PermissionsExt;
    let postinst = deb(Component::Llama, "postinst");
    let sb = Sandbox::new("engine-defaults-kept");
    sb.set_group(true);
    let etc = sb.etc();
    std::fs::create_dir_all(&etc).unwrap();
    let mine = "[Server]\nPort = 8080\nHostname = 0.0.0.0\nOpencodeApiKey = sk-local-3f9a\n";
    let disabled = "[Old]\nmodel = /models/old.gguf\n";
    std::fs::write(etc.join("server@default.ini"), mine).unwrap();
    std::fs::set_permissions(
        etc.join("server@default.ini"),
        std::fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    std::fs::write(etc.join("models.ini.disabled"), disabled).unwrap();
    // The pool of the pair stands with the manager's entries while the
    // record is missing: the pair copy fills the record and leaves the
    // pool that stands.
    let pool = "[default]\nServerProfile = default\n[gpu1]\nServerProfile = small\n";
    std::fs::write(etc.join("instance-profiles.ini"), pool).unwrap();
    let log = sb.run(&postinst, &["configure", "1:1.0.0+pai1"], true, None);
    assert_eq!(
        std::fs::read_to_string(etc.join("server@default.ini")).unwrap(),
        mine,
        "{log:?}"
    );
    assert_eq!(mode(&etc.join("server@default.ini")), 0o640);
    assert_eq!(
        std::fs::read_to_string(etc.join("models.ini.disabled")).unwrap(),
        disabled
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("models.ini"))
            .ok()
            .as_deref(),
        Some(""),
        "the missing one is copied: {log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("instances.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_INSTANCES),
        "the missing record is copied: {log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("instance-profiles.ini")).unwrap(),
        pool,
        "the pair never overwrites the pool that stands: {log:?}"
    );
    // A second run copies nothing over what is now there, and with the
    // record in place the pool is not copied on its own: the pair rule
    // copies it only when the record is missing.
    std::fs::write(etc.join("models.ini"), "[Qwen3.8-27B]\nmodel = /m/q.gguf\n").unwrap();
    let record = "[default]\nInstanceProfile = default\n[gpu1]\nInstanceProfile = default\n";
    std::fs::write(etc.join("instances.ini"), record).unwrap();
    std::fs::remove_file(etc.join("instance-profiles.ini")).unwrap();
    let log = sb.run(&postinst, &["configure", "1:1.0.0+pai1"], true, None);
    assert_eq!(
        std::fs::read_to_string(etc.join("models.ini")).unwrap(),
        "[Qwen3.8-27B]\nmodel = /m/q.gguf\n",
        "{log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("server@default.ini")).unwrap(),
        mine
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("instances.ini")).unwrap(),
        record,
        "the record the manager wrote is never overwritten: {log:?}"
    );
    assert!(
        !etc.join("instance-profiles.ini").exists(),
        "the record stands, so the pool is not copied beside it: {log:?}"
    );
    for text in deb_scripts(Component::Llama)
        .into_iter()
        .map(|(_, t)| t)
        .chain([rpm_scriptlets(Component::Llama)])
    {
        assert!(!text.contains("/etc/private-ai"), "{text}");
    }
}

/// Removing the engine keeps its configuration (Debian Policy 10.7.3:
/// configuration files are preserved on removal and deleted only on
/// purge); purging deletes what the maintainer scripts created and the
/// manager wrote in /etc/llama.cpp, so a later install starts from the
/// shipped defaults.
#[test]
fn the_engine_postrm_keeps_the_configuration_on_remove_and_purges_it() {
    let postrm = deb(Component::Llama, "postrm");
    let files = [
        "server@default.ini",
        "server@gpu1.ini",
        "models.ini",
        "models.ini.disabled",
        "instance-profiles.ini",
        "instances.ini",
    ];
    let fill = |sb: &Sandbox| {
        std::fs::create_dir_all(sb.etc()).unwrap();
        for f in files {
            std::fs::write(sb.etc().join(f), "[Server]\n").unwrap();
        }
    };
    let sb = Sandbox::new("engine-postrm-remove");
    fill(&sb);
    let log = sb.run(&postrm, &["remove"], true, None);
    for f in files {
        assert!(sb.etc().join(f).is_file(), "{f} kept on remove: {log:?}");
    }
    let sb = Sandbox::new("engine-postrm-purge");
    fill(&sb);
    let log = sb.run(&postrm, &["purge"], true, None);
    assert!(!sb.etc().exists(), "/etc/llama.cpp purged: {log:?}");
}

/// D1 (ARCHITECTURE.md D1): `server@default.ini` joins the pair of
/// `instances.ini` and `instance-profiles.ini`. The postinst copies it
/// only while the record is missing, so after the migration removed it
/// (the manager's re-key deletes `server@default.ini` once the record
/// names the profiles) an upgrade with the record in place does not bring
/// it back. `models.ini` keeps its own copy-when-missing rule.
#[test]
fn the_engine_postinst_copies_the_server_file_only_when_the_record_is_missing() {
    let postinst = deb(Component::Llama, "postinst");

    // The record stands (the migrated tree): the server file stays absent,
    // and the pool is not copied beside the record either.
    let sb = Sandbox::new("engine-server-record-present");
    sb.set_group(true);
    std::fs::create_dir_all(sb.etc()).unwrap();
    std::fs::write(sb.etc().join("instances.ini"), SHIPPED_INSTANCES).unwrap();
    let log = sb.run(&postinst, &["configure", "1:1.0.0+pai1"], true, None);
    assert!(
        !sb.etc().join("server@default.ini").exists(),
        "a standing record keeps the server file absent: {log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(sb.etc().join("models.ini"))
            .ok()
            .as_deref(),
        Some(""),
        "models.ini keeps its copy-when-missing rule: {log:?}"
    );

    // No record (a first install): the server file is copied as before.
    let sb = Sandbox::new("engine-server-record-missing");
    sb.set_group(true);
    let log = sb.run(&postinst, &["configure"], true, None);
    assert_eq!(
        std::fs::read_to_string(sb.etc().join("server@default.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_SERVER),
        "a missing record copies the server file: {log:?}"
    );
    assert_eq!(mode(&sb.etc().join("server@default.ini")), 0o640, "{log:?}");
}

/// The `.rpm` does the same in %posttrans, which runs after the whole
/// transaction (the core's user exists by then): each default copied
/// when missing (`server@default.ini` 0640 with the group, `models.ini`
/// 0644, the record and the pool as the IP8 pair), never over an
/// existing file, before the recorded instances start. rpm has no
/// purge: nothing removes /etc/llama.cpp on erase.
#[test]
fn the_engine_rpm_copies_the_defaults_when_missing_and_keeps_them() {
    let text = rpm_scriptlets(Component::Llama);
    let posttrans = format!("#!/bin/sh\n{}\n", scriptlet(&text, "%posttrans"));
    let sb = Sandbox::new("engine-rpm-defaults");
    sb.set_group(true);
    std::fs::write(sb.record(), "llama.cpp@default.service\n").unwrap();
    let log = sb.run(&posttrans, &[], true, None);
    let etc = sb.etc();
    assert_eq!(mode(&etc), 0o755, "{log:?}");
    assert_eq!(
        std::fs::read_to_string(etc.join("server@default.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_SERVER),
        "{log:?}"
    );
    assert_eq!(mode(&etc.join("server@default.ini")), 0o640);
    assert!(grouped(&log, "server@default.ini"), "{log:?}");
    assert_eq!(
        std::fs::read_to_string(etc.join("models.ini"))
            .ok()
            .as_deref(),
        Some("")
    );
    assert_eq!(mode(&etc.join("models.ini")), 0o644);
    assert_eq!(
        std::fs::read_to_string(etc.join("instance-profiles.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_INSTANCE_PROFILES),
        "the pool of the pair is copied with the record: {log:?}"
    );
    assert_eq!(mode(&etc.join("instance-profiles.ini")), 0o644, "{log:?}");
    assert_eq!(
        std::fs::read_to_string(etc.join("instances.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_INSTANCES),
        "the instance record is copied: {log:?}"
    );
    assert_eq!(mode(&etc.join("instances.ini")), 0o644, "{log:?}");
    assert!(!grouped(&log, "instances.ini"), "{log:?}");
    let start =
        call(&log, &["start", "llama.cpp@default.service"]).unwrap_or_else(|| panic!("{log:?}"));
    assert!(log[start].contains("has-default=yes"), "{log:?}");
    let copied = installs(&log, "instance-profiles.ini")
        .unwrap_or_else(|| panic!("the instance profile pool is not copied: {log:?}"));
    assert!(
        copied < start,
        "the instance profile pool is copied before the instances start: {log:?}"
    );
    let copied = installs(&log, "instances.ini")
        .unwrap_or_else(|| panic!("the instance record is not copied: {log:?}"));
    assert!(
        copied < start,
        "the instance record is copied before the instances start: {log:?}"
    );

    std::fs::write(etc.join("server@default.ini"), "[Server]\nPort = 8080\n").unwrap();
    std::fs::write(
        etc.join("instance-profiles.ini"),
        "[default]\nServerProfile = default\n[gpu1]\nServerProfile = on\n",
    )
    .unwrap();
    std::fs::write(
        etc.join("instances.ini"),
        "[default]\nInstanceProfile = big\n",
    )
    .unwrap();
    sb.run(&posttrans, &[], true, None);
    assert_eq!(
        std::fs::read_to_string(etc.join("server@default.ini")).unwrap(),
        "[Server]\nPort = 8080\n",
        "never overwritten"
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("instance-profiles.ini")).unwrap(),
        "[default]\nServerProfile = default\n[gpu1]\nServerProfile = on\n",
        "the pool is never overwritten"
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("instances.ini")).unwrap(),
        "[default]\nInstanceProfile = big\n",
        "the record is never overwritten"
    );

    for name in ["%preun", "%postun"] {
        let body = format!("#!/bin/sh\n{}\n", scriptlet(&text, name));
        sb.run(&body, &["0"], true, None);
        assert!(
            etc.join("server@default.ini").is_file(),
            "{name} on erase keeps the configuration"
        );
    }
}

/// D1 for the `.rpm`: its %posttrans copies `server@default.ini` only while
/// `instances.ini` is missing, the same pair rule as the `.deb`. A record in
/// place leaves the server file absent (the migrated tree), a missing record
/// copies it 0640 with the group.
#[test]
fn the_engine_rpm_copies_the_server_file_only_when_the_record_is_missing() {
    let text = rpm_scriptlets(Component::Llama);
    let posttrans = format!("#!/bin/sh\n{}\n", scriptlet(&text, "%posttrans"));

    let sb = Sandbox::new("engine-rpm-server-record-present");
    sb.set_group(true);
    std::fs::create_dir_all(sb.etc()).unwrap();
    std::fs::write(sb.etc().join("instances.ini"), SHIPPED_INSTANCES).unwrap();
    let log = sb.run(&posttrans, &[], true, None);
    assert!(
        !sb.etc().join("server@default.ini").exists(),
        "a standing record keeps the server file absent: {log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(sb.etc().join("models.ini"))
            .ok()
            .as_deref(),
        Some(""),
        "models.ini keeps its copy-when-missing rule: {log:?}"
    );

    let sb = Sandbox::new("engine-rpm-server-record-missing");
    sb.set_group(true);
    let log = sb.run(&posttrans, &[], true, None);
    assert_eq!(
        std::fs::read_to_string(sb.etc().join("server@default.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_SERVER),
        "a missing record copies the server file: {log:?}"
    );
    assert_eq!(mode(&sb.etc().join("server@default.ini")), 0o640, "{log:?}");
    assert!(grouped(&log, "server@default.ini"), "{log:?}");
}

/// A chroot install (dpkg's `--root`, `DPKG_ROOT` set): the engine's
/// postinst copies the defaults from the chroot's
/// `$DPKG_ROOT/usr/share/private-ai/llama.cpp` into its
/// `$DPKG_ROOT/etc/llama.cpp`, never into the host's /etc; its postrm
/// purges the chroot's `$DPKG_ROOT/etc/llama.cpp` and leaves the host's.
#[test]
fn a_chroot_install_copies_and_purges_the_defaults_inside_dpkg_root() {
    let sb = Sandbox::new("engine-chroot");
    let root = sb.dir.join("root");
    let share = root.join(ENGINE_DEFAULTS.trim_start_matches('/'));
    std::fs::create_dir_all(&share).unwrap();
    std::fs::write(share.join("server@default.ini"), SHIPPED_SERVER).unwrap();
    std::fs::write(share.join("models.ini"), "").unwrap();
    std::fs::write(
        share.join("instance-profiles.ini"),
        SHIPPED_INSTANCE_PROFILES,
    )
    .unwrap();
    std::fs::write(share.join("instances.ini"), SHIPPED_INSTANCES).unwrap();
    let etc = root.join(ENGINE_ETC.trim_start_matches('/'));

    let log = sb.run_chroot(&deb(Component::Llama, "postinst"), &["configure"], &root);
    assert_eq!(
        std::fs::read_to_string(etc.join("server@default.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_SERVER),
        "{log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("models.ini"))
            .ok()
            .as_deref(),
        Some(""),
        "{log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("instance-profiles.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_INSTANCE_PROFILES),
        "the instance profile pool is copied inside the root: {log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(etc.join("instances.ini"))
            .ok()
            .as_deref(),
        Some(SHIPPED_INSTANCES),
        "the instance record is copied inside the root: {log:?}"
    );
    assert_eq!(mode(&etc), 0o755);
    assert!(!sb.etc().exists(), "nothing outside the root: {log:?}");

    let log = sb.run_chroot(&deb(Component::Llama, "postrm"), &["purge"], &root);
    assert!(!etc.exists(), "the chroot's /etc/llama.cpp purged: {log:?}");
    assert!(share.join("server@default.ini").is_file(), "{log:?}");
    assert!(share.join("instance-profiles.ini").is_file(), "{log:?}");
    assert!(
        share.join("instances.ini").is_file(),
        "the purge keeps the read-only copy: {log:?}"
    );
}

/// Whether any call disables a unit.
fn disables(log: &[String]) -> bool {
    log.iter()
        .any(|l| l.split_whitespace().any(|w| w == "disable"))
}

/// The links of the instances `ids` in the sandbox's
/// `multi-user.target.wants`, by whether each is still there.
fn links_left(sb: &Sandbox, ids: &[&str]) -> Vec<(String, bool)> {
    let wants = sb.units().join("multi-user.target.wants");
    ids.iter()
        .map(|id| {
            let link = wants.join(format!("llama.cpp@{id}.service"));
            (id.to_string(), link.symlink_metadata().is_ok())
        })
        .collect()
}

/// The last erase of the engine's `.rpm` (%preun with `$1 = 0`, while
/// the template's unit file still exists) disables every enabled
/// instance, so no `multi-user.target.wants/llama.cpp@<id>.service`
/// link is left dangling once the unit is gone; with systemd not
/// running too, since `systemctl disable` only edits the links (as the
/// core's %preun does). The old package's %preun of an upgrade
/// (`$1 = 1`) disables nothing, and a machine with no enabled instance
/// gets no disable call (no literal `llama.cpp@*.service` from an
/// unmatched glob). Other units' links are not the engine's.
#[test]
fn the_engine_rpm_erase_disables_the_enabled_instances() {
    let text = rpm_scriptlets(Component::Llama);
    let preun = format!("#!/bin/sh\n{}\n", scriptlet(&text, "%preun"));
    let setup = |name: &str| {
        let sb = Sandbox::new(name);
        let template = sb.dir.join("llama.cpp@.service");
        std::fs::write(&template, "[Unit]\n").unwrap();
        for id in ["default", "gpu1"] {
            enable_instance(&sb.units(), id, &template);
        }
        let manager = sb.dir.join("private-ai-manager.service");
        std::fs::write(&manager, "[Unit]\n").unwrap();
        std::os::unix::fs::symlink(
            &manager,
            sb.units()
                .join("multi-user.target.wants")
                .join("private-ai-manager.service"),
        )
        .unwrap();
        sb
    };
    for systemd in [true, false] {
        let sb = setup("engine-rpm-erase");
        let log = sb.run(&preun, &["0"], systemd, None);
        for unit in ["llama.cpp@default.service", "llama.cpp@gpu1.service"] {
            assert!(
                call(&log, &["disable", unit]).is_some(),
                "{unit} disabled on erase (systemd running: {systemd}): {log:?}"
            );
        }
        assert!(
            !log.iter()
                .any(|l| l.contains("disable") && l.contains("private-ai-manager")),
            "{log:?}"
        );
        assert!(
            !log.iter()
                .any(|l| l.contains("disable") && l.contains("llama.cpp@*")),
            "a glob passed as a unit: {log:?}"
        );
    }
    let sb = setup("engine-rpm-erase-upgrade");
    let log = sb.run(&preun, &["1"], true, None);
    assert!(!disables(&log), "nothing disabled on an upgrade: {log:?}");

    let sb = Sandbox::new("engine-rpm-erase-none");
    let log = sb.run(&preun, &["0"], true, None);
    assert!(!disables(&log), "no wants directory: {log:?}");
    std::fs::create_dir_all(sb.units().join("multi-user.target.wants")).unwrap();
    let log = sb.run(&preun, &["0"], true, None);
    assert!(!disables(&log), "no enabled instance: {log:?}");
}

/// The engine's `.deb` follows Debian: an instance's enablement
/// survives `remove` (and every upgrade) and goes on `purge`, as
/// dh_installsystemd's postrm does for a package's own units
/// (`deb-systemd-helper purge` on `purge` only, the autoscript
/// /usr/share/debhelper/autoscripts/postrm-systemd of debhelper 13.31;
/// `purge` is `disable` that also drops the state, /usr/bin/deb-systemd-
/// helper of init-system-helpers 1.69). deb-systemd-helper knows only
/// the units it enabled itself, never an instance the manager enabled,
/// and the template's file is gone by postrm, so the purge removes the
/// links itself: every `multi-user.target.wants/llama.cpp@*.service`
/// (dangling by then), and no other unit's link.
#[test]
fn the_engine_deb_purge_removes_the_instances_enablement_links() {
    let postrm = deb(Component::Llama, "postrm");
    let ids = ["default", "gpu1"];
    let setup = |name: &str| {
        let sb = Sandbox::new(name);
        let gone = sb.dir.join("removed").join("llama.cpp@.service");
        for id in ids {
            enable_instance(&sb.units(), id, &gone);
        }
        let manager = sb.dir.join("private-ai-manager.service");
        std::fs::write(&manager, "[Unit]\n").unwrap();
        std::os::unix::fs::symlink(
            &manager,
            sb.units()
                .join("multi-user.target.wants")
                .join("private-ai-manager.service"),
        )
        .unwrap();
        sb
    };
    for arg in ["remove", "upgrade"] {
        let sb = setup("engine-postrm-links-kept");
        let log = sb.run(&postrm, &[arg], true, None);
        for (id, left) in links_left(&sb, &ids) {
            assert!(left, "{id}'s link kept on {arg}: {log:?}");
        }
    }
    let sb = setup("engine-postrm-links-purged");
    let log = sb.run(&postrm, &["purge"], true, None);
    for (id, left) in links_left(&sb, &ids) {
        assert!(!left, "{id}'s link removed on purge: {log:?}");
    }
    assert!(
        sb.units()
            .join("multi-user.target.wants")
            .join("private-ai-manager.service")
            .symlink_metadata()
            .is_ok(),
        "another unit's link is not the engine's: {log:?}"
    );
    // Nothing enabled: the purge still succeeds (Sandbox::exec asserts it).
    let sb = Sandbox::new("engine-postrm-links-none");
    sb.run(&postrm, &["purge"], true, None);
}

/// A chroot purge (`DPKG_ROOT`) removes the links of the chroot's
/// `$DPKG_ROOT/etc/systemd/system`, never the host's: `run_chroot`
/// refuses an /etc path not under `$DPKG_ROOT` before the script runs.
#[test]
fn a_chroot_purge_removes_the_instances_links_inside_dpkg_root() {
    let sb = Sandbox::new("engine-chroot-links");
    let root = sb.dir.join("root");
    let units = root.join(SYSTEM_UNITS.trim_start_matches('/'));
    enable_instance(&units, "default", &sb.dir.join("removed"));
    let log = sb.run_chroot(&deb(Component::Llama, "postrm"), &["purge"], &root);
    assert!(
        units
            .join("multi-user.target.wants")
            .join("llama.cpp@default.service")
            .symlink_metadata()
            .is_err(),
        "the chroot's link removed on purge: {log:?}"
    );
}

/// The core's `.deb` postinst adds the other users' traverse bit to an
/// existing home right after its tmpfiles.d call (ARCHITECTURE.md "The
/// home's mode": `:0751` creates the home at 0751 only, so an existing
/// mode is left to this additive `chmod o+x`, never narrowed).
#[test]
fn the_core_deb_postinst_adds_other_traverse_to_the_home_after_tmpfiles() {
    let postinst = deb(Component::Core, "postinst");
    let tmp = at(&postinst, "--create private-ai.conf");
    let guard = at(
        &postinst,
        r#"if [ -d "$DPKG_ROOT/var/lib/private-ai" ]; then"#,
    );
    let chmod = at(
        &postinst,
        r#"chmod o+x "$DPKG_ROOT/var/lib/private-ai" || true"#,
    );
    assert!(tmp < guard && guard < chmod, "{postinst}");
}

/// The core's `.rpm` %post does the same as its `.deb` postinst, after
/// its tmpfiles.d call.
#[test]
fn the_core_rpm_post_adds_other_traverse_to_the_home_after_tmpfiles() {
    let post = scriptlet(&rpm_scriptlets(Component::Core), "%post");
    let tmp = at(&post, "systemd-tmpfiles --create private-ai.conf || :");
    let chmod = at(
        &post,
        "[ ! -d /var/lib/private-ai ] || chmod o+x /var/lib/private-ai || :",
    );
    assert!(tmp < chmod, "{post}");
}

/// Guard for the no-narrowing rule (green from the start: no package
/// touches the home's mode yet). Only the core's scripts hold the
/// `o+x` chmod, and every chmod that names the home only adds bits: no
/// absolute mode of the home anywhere, in a script, a unit or a tmpfiles.d
/// line.
#[test]
fn only_the_core_scripts_chmod_the_home_and_only_to_add_a_bit() {
    const HOME: &str = "/var/lib/private-ai";
    let mut texts: Vec<(String, String)> = Vec::new();
    for c in [Component::Core, Component::Bff, Component::Llama] {
        for (name, text) in deb_scripts(c) {
            texts.push((format!("{c:?} deb {name}"), text));
        }
        texts.push((format!("{c:?} rpm"), rpm_scriptlets(c)));
    }
    for (path, text) in files() {
        texts.push((path.to_string(), text));
    }
    for (label, text) in &texts {
        for line in text.lines() {
            if line.contains("chmod") && line.contains(HOME) {
                assert!(
                    line.contains("o+x"),
                    "{label} narrows or sets the home: {line}"
                );
            }
            if line.contains("o+x") {
                assert!(
                    label.starts_with("Core"),
                    "{label} adds to the home: {line}"
                );
            }
        }
    }
}

/// Runs the core's `.deb` postinst on a chroot whose home is `home_mode`
/// (`None`: no home), systemd's tmpfiles faked so it creates nothing, and
/// returns the home's mode afterwards (`None` when there is no home).
fn core_postinst_on_home(name: &str, home_mode: Option<u32>) -> (Option<u32>, Vec<String>) {
    use std::os::unix::fs::PermissionsExt;
    let sb = Sandbox::new(name);
    let root = sb.dir.join("root");
    let home = root.join("var/lib/private-ai");
    if let Some(m) = home_mode {
        std::fs::create_dir_all(&home).unwrap();
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(m)).unwrap();
    }
    let log = sb.run_chroot(&deb(Component::Core, "postinst"), &["configure"], &root);
    let after = home.is_dir().then(|| mode(&home));
    (after, log)
}

/// A home at 0755 stays 0755: the packages never narrow it.
#[test]
fn the_core_postinst_keeps_a_0755_home() {
    let (after, log) = core_postinst_on_home("core-home-0755", Some(0o755));
    assert_eq!(after, Some(0o755), "{log:?}");
}

/// The 0750 an earlier instance start left becomes 0751, the other users'
/// traverse bit added and nothing else removed.
#[test]
fn the_core_postinst_turns_a_0750_home_into_0751() {
    let (after, log) = core_postinst_on_home("core-home-0750", Some(0o750));
    assert_eq!(after, Some(0o751), "{log:?}");
}

/// An admin's 0700 becomes 0701 at the next core install.
#[test]
fn the_core_postinst_turns_a_0700_home_into_0701() {
    let (after, log) = core_postinst_on_home("core-home-0700", Some(0o700));
    assert_eq!(after, Some(0o701), "{log:?}");
}

/// No home: the script creates none (tmpfiles is faked), chmods nothing
/// and still succeeds (`Sandbox::exec` asserts it).
#[test]
fn the_core_postinst_creates_no_home_and_succeeds_without_one() {
    let (after, log) = core_postinst_on_home("core-home-none", None);
    assert_eq!(after, None, "{log:?}");
}

// M5h (ARCHITECTURE.md "(9) M5", Packaging): the core package removes the
// Hugging Face account's two files, `hf.ini` (the record) and `hf-token`
// (the access token), on purge (.deb) and on the last erase (.rpm, `$1` 0),
// and nothing else. An upgrade or a removal keeps both.

/// The account's two files of `paths::system_config_dir`, as the manager's
/// writer names them.
const HF_FILES: [&str; 2] = ["hf.ini", "hf-token"];

/// The temp files a crash between a write and its rename leaves beside them
/// (the manager's writer names them `<name>.tmp`; M5j). Purge and the last
/// erase remove them with the two names.
const HF_TEMP_FILES: [&str; 2] = ["hf.ini.tmp", "hf-token.tmp"];

/// The names in `dir`, sorted.
fn names_in(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `/etc/private-ai` with the account's two files and two framework files
/// that no removal may touch (`bff.ini`, `manager.ini`).
fn seed_system_etc(dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    for (name, text) in [
        ("hf.ini", "[Hf]\nClientId = 0123abcd\n"),
        ("hf-token", "hf_oauth_fixture\n"),
        ("bff.ini", "[Bff]\n"),
        ("manager.ini", "[Node]\n"),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
}

/// The core's `.deb` postrm, its enablement helper's absolute path moved
/// to the sandbox's fake (the sandbox refuses `/usr/bin/deb-systemd-*`).
fn core_postrm(sb: &Sandbox) -> String {
    let helper = sb.dir.join("bin").join("deb-systemd-helper");
    deb(Component::Core, "postrm")
        .replace("/usr/bin/deb-systemd-helper", &helper.display().to_string())
}

/// The core's `.rpm` %postun body.
fn core_rpm_postun() -> String {
    let text = rpm_scriptlets(Component::Core);
    format!("#!/bin/sh\n{}\n", scriptlet(&text, "%postun"))
}

#[test]
fn the_deb_purge_removes_the_hf_account_files() {
    let sb = Sandbox::new("hf-deb-purge");
    let etc = sb.system_etc();
    seed_system_etc(&etc);
    sb.run(&core_postrm(&sb), &["purge"], true, None);
    for name in HF_FILES {
        assert!(!etc.join(name).exists(), "{name} is removed on purge");
    }
}

#[test]
fn the_deb_purge_removes_no_other_file_of_the_framework() {
    let sb = Sandbox::new("hf-deb-purge-others");
    let etc = sb.system_etc();
    seed_system_etc(&etc);
    sb.run(&core_postrm(&sb), &["purge"], true, None);
    assert_eq!(names_in(&etc), ["bff.ini", "manager.ini"]);
}

#[test]
fn the_deb_remove_and_upgrade_keep_the_hf_account_files() {
    for action in ["remove", "upgrade"] {
        let sb = Sandbox::new(&format!("hf-deb-{action}"));
        let etc = sb.system_etc();
        seed_system_etc(&etc);
        sb.run(&core_postrm(&sb), &[action], true, None);
        assert_eq!(
            names_in(&etc),
            ["bff.ini", "hf-token", "hf.ini", "manager.ini"],
            "{action} keeps every file"
        );
    }
}

#[test]
fn the_deb_purge_without_the_hf_account_files_is_no_error() {
    let sb = Sandbox::new("hf-deb-purge-absent");
    let etc = sb.system_etc();
    std::fs::create_dir_all(&etc).unwrap();
    std::fs::write(etc.join("bff.ini"), "[Bff]\n").unwrap();
    sb.run(&core_postrm(&sb), &["purge"], true, None);
    assert_eq!(names_in(&etc), ["bff.ini"]);
}

#[test]
fn the_deb_purge_in_a_chroot_removes_the_hf_account_files_under_dpkg_root() {
    let sb = Sandbox::new("hf-deb-purge-chroot");
    let root = sb.dir.join("chroot");
    let etc = root.join("etc").join("private-ai");
    seed_system_etc(&etc);
    sb.run_chroot(&core_postrm(&sb), &["purge"], &root);
    for name in HF_FILES {
        assert!(
            !etc.join(name).exists(),
            "{name} under DPKG_ROOT is removed"
        );
    }
}

#[test]
fn the_rpm_erase_removes_the_hf_account_files_and_no_other() {
    let sb = Sandbox::new("hf-rpm-erase");
    let etc = sb.system_etc();
    seed_system_etc(&etc);
    sb.run(&core_rpm_postun(), &["0"], true, None);
    assert_eq!(names_in(&etc), ["bff.ini", "manager.ini"]);
}

#[test]
fn the_rpm_upgrade_keeps_the_hf_account_files() {
    let sb = Sandbox::new("hf-rpm-upgrade");
    let etc = sb.system_etc();
    seed_system_etc(&etc);
    sb.run(&core_rpm_postun(), &["1"], true, None);
    assert_eq!(
        names_in(&etc),
        ["bff.ini", "hf-token", "hf.ini", "manager.ini"],
        "an upgrade keeps every file"
    );
}

#[test]
fn the_rpm_erase_without_the_hf_account_files_is_no_error() {
    let sb = Sandbox::new("hf-rpm-erase-absent");
    let etc = sb.system_etc();
    std::fs::create_dir_all(&etc).unwrap();
    std::fs::write(etc.join("bff.ini"), "[Bff]\n").unwrap();
    sb.run(&core_rpm_postun(), &["0"], true, None);
    assert_eq!(names_in(&etc), ["bff.ini"]);
}

/// M5j: the .deb purge removes the temp files a crash left, with the two names.
#[test]
fn the_deb_purge_removes_the_hf_temp_files() {
    let sb = Sandbox::new("hf-temp-deb-purge");
    let etc = sb.system_etc();
    seed_system_etc(&etc);
    for name in HF_TEMP_FILES {
        std::fs::write(etc.join(name), "leftover").unwrap();
    }
    sb.run(&core_postrm(&sb), &["purge"], true, None);
    assert_eq!(names_in(&etc), ["bff.ini", "manager.ini"]);
}

/// M5j: the chroot purge (`$DPKG_ROOT`) removes the temp files too.
#[test]
fn the_deb_purge_in_a_chroot_removes_the_hf_temp_files_under_dpkg_root() {
    let sb = Sandbox::new("hf-temp-deb-purge-chroot");
    let root = sb.dir.join("chroot");
    let etc = root.join("etc").join("private-ai");
    seed_system_etc(&etc);
    for name in HF_TEMP_FILES {
        std::fs::write(etc.join(name), "leftover").unwrap();
    }
    sb.run_chroot(&core_postrm(&sb), &["purge"], &root);
    assert_eq!(names_in(&etc), ["bff.ini", "manager.ini"]);
}

/// M5j: the last .rpm erase removes the temp files too.
#[test]
fn the_rpm_erase_removes_the_hf_temp_files() {
    let sb = Sandbox::new("hf-temp-rpm-erase");
    let etc = sb.system_etc();
    seed_system_etc(&etc);
    for name in HF_TEMP_FILES {
        std::fs::write(etc.join(name), "leftover").unwrap();
    }
    sb.run(&core_rpm_postun(), &["0"], true, None);
    assert_eq!(names_in(&etc), ["bff.ini", "manager.ini"]);
}

/// M5j guard: a removal or an upgrade keeps the temp files as it keeps the
/// two names (purge and the last erase only).
#[test]
fn the_deb_remove_and_upgrade_keep_the_hf_temp_files() {
    for action in ["remove", "upgrade"] {
        let sb = Sandbox::new(&format!("hf-temp-deb-{action}"));
        let etc = sb.system_etc();
        seed_system_etc(&etc);
        for name in HF_TEMP_FILES {
            std::fs::write(etc.join(name), "leftover").unwrap();
        }
        sb.run(&core_postrm(&sb), &[action], true, None);
        assert_eq!(
            names_in(&etc),
            [
                "bff.ini",
                "hf-token",
                "hf-token.tmp",
                "hf.ini",
                "hf.ini.tmp",
                "manager.ini"
            ],
            "{action} keeps every file"
        );
    }
}

/// The only lines a core script may carry that name `/etc/private-ai` or
/// remove a file (M5h): one `rm -f` per account file, its path plain or in
/// double quotes; with `dpkg_root` (the .deb's postrm, a chroot install)
/// also the same path behind `$DPKG_ROOT`. Trimmed, one file per line.
fn hf_removal_lines(dpkg_root: bool) -> Vec<String> {
    let mut out = Vec::new();
    for name in HF_FILES.into_iter().chain(HF_TEMP_FILES) {
        let path = format!("/etc/private-ai/{name}");
        out.push(format!("rm -f {path}"));
        out.push(format!("rm -f \"{path}\""));
        if dpkg_root {
            out.push(format!("rm -f \"$DPKG_ROOT{path}\""));
        }
    }
    out
}

/// Fails on a trimmed line of `text` that names `/etc/private-ai` or
/// contains `rm `, unless it is one of `allowed`.
fn assert_no_removal_but(allowed: &[String], text: &str, label: &str) {
    for line in text.lines().map(str::trim) {
        if line.contains("/etc/private-ai") || line.contains("rm ") {
            assert!(
                allowed.iter().any(|a| a == line),
                "{label} touches the configuration or removes a file: {line}\n{text}"
            );
        }
    }
}

// ── GW4b: pai-gateway's unit, sysusers entry, gateway.ini and scripts ──

const GATEWAY_UNIT: &str = "usr/lib/systemd/system/private-ai-gateway.service";
const GATEWAY_SYSUSERS: &str = "usr/lib/sysusers.d/private-ai-gateway.conf";
const GATEWAY_INI: &str = "etc/private-ai/gateway.ini";

/// The deb maintainer script `name` of the gateway's package.
fn gateway_deb(name: &str) -> String {
    deb_scripts(Component::Gateway)
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, text)| text)
        .unwrap_or_else(|| panic!("the gateway's package has no {name}"))
}

/// The lines of a maintainer script that are not comments.
fn code_lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

/// The body of one rpm scriptlet, `tag` being its header line (`%post\n`).
fn rpm_block<'a>(text: &'a str, tag: &str) -> &'a str {
    let at = text
        .find(tag)
        .unwrap_or_else(|| panic!("{tag:?} missing:\n{text}"));
    let rest = &text[at + tag.len()..];
    &rest[..rest.find("\n%").unwrap_or(rest.len())]
}

/// GW4b: the gateway ships its unit and the sysusers.d entry of its user.
#[test]
fn gw4b_the_gateway_ships_its_unit_and_its_sysusers_entry() {
    assert!(file(GATEWAY_UNIT).contains("[Service]"), "{GATEWAY_UNIT}");
    assert!(file(GATEWAY_SYSUSERS).contains("u private-ai-gateway "));
}

/// GW4b: the gateway runs as its own static user and group.
#[test]
fn gw4b_the_gateway_unit_runs_as_the_gateway_user() {
    let unit = file(GATEWAY_UNIT);
    let service = section(&unit, "[Service]");
    assert!(service.contains(&"User=private-ai-gateway"), "{unit}");
    assert!(service.contains(&"Group=private-ai-gateway"), "{unit}");
}

/// GW4b: the unit starts the binary where the package places it.
#[test]
fn gw4b_the_gateway_unit_runs_pai_gateway_where_the_package_places_it() {
    let unit = file(GATEWAY_UNIT);
    assert!(
        section(&unit, "[Service]").contains(&"ExecStart=/usr/libexec/private-ai/pai-gateway"),
        "{unit}"
    );
}

/// GW4b: the gateway's hardening is the bff's: every directive of the bff
/// unit's hardening is in the gateway unit with the same value.
#[test]
fn gw4b_the_gateway_unit_has_the_bff_hardening() {
    let bff = file(BFF_UNIT);
    let gateway = file(GATEWAY_UNIT);
    let service = section(&gateway, "[Service]");
    let mut checked = 0;
    for line in section(&bff, "[Service]") {
        let key = line.split('=').next().unwrap_or("");
        let hardening = [
            "Protect",
            "Private",
            "Restrict",
            "NoNew",
            "RemoveIPC",
            "CapabilityBoundingSet",
        ]
        .iter()
        .any(|p| key.starts_with(p));
        if hardening {
            checked += 1;
            assert!(
                service.contains(&line),
                "{line} is not in the gateway unit:\n{gateway}"
            );
        }
    }
    assert!(
        checked >= 10,
        "the bff unit's hardening was not read ({checked} lines)"
    );
}

/// GW4b: the gateway writes no file: no directory of its own, no writable path.
#[test]
fn gw4b_the_gateway_unit_grants_no_writable_path() {
    let unit = file(GATEWAY_UNIT);
    for key in [
        "ReadWritePaths=",
        "ReadWriteDirectories=",
        "StateDirectory=",
        "CacheDirectory=",
        "LogsDirectory=",
    ] {
        assert!(
            !section(&unit, "[Service]")
                .iter()
                .any(|l| l.starts_with(key)),
            "{key} in the gateway unit:\n{unit}"
        );
    }
}

/// GW4b: a failure restarts the gateway after 5 s (`Restart=on-failure`).
#[test]
fn gw4b_the_gateway_unit_restarts_on_failure_after_five_seconds() {
    let unit = file(GATEWAY_UNIT);
    let service = section(&unit, "[Service]");
    assert!(service.contains(&"Restart=on-failure"), "{unit}");
    assert!(service.contains(&"RestartSec=5"), "{unit}");
}

/// GW4b: the restarts are bounded, 12 starts in 120 s, in the [Unit] section
/// (systemd.unit(5) lists StartLimitIntervalSec= and StartLimitBurst= there).
#[test]
fn gw4b_the_gateway_unit_bounds_its_starts_to_twelve_in_120_seconds() {
    let unit = file(GATEWAY_UNIT);
    let unit_section = section(&unit, "[Unit]");
    assert!(
        unit_section.contains(&"StartLimitIntervalSec=120"),
        "{unit}"
    );
    assert!(unit_section.contains(&"StartLimitBurst=12"), "{unit}");
}

/// GQ2a: the gateway's file descriptors (its connections, its upstream sockets
/// and its probes) pass systemd's default soft limit of 1024 at the bounds, so
/// the unit raises it to 8192 (ARCHITECTURE.md, "The connections cap follows").
#[test]
fn gq2a_the_gateway_unit_raises_its_open_file_limit_to_8192() {
    let unit = file(GATEWAY_UNIT);
    let service = section(&unit, "[Service]");
    assert!(service.contains(&"LimitNOFILE=8192"), "{unit}");
}

/// GW4b: the gateway waits for the network, the one that a LAN address needs.
#[test]
fn gw4b_the_gateway_unit_waits_for_the_network() {
    let unit = file(GATEWAY_UNIT);
    let unit_section = section(&unit, "[Unit]");
    assert!(
        unit_section.contains(&"Wants=network-online.target"),
        "{unit}"
    );
    assert!(
        unit_section.contains(&"After=network-online.target"),
        "{unit}"
    );
}

/// GW4b: nothing enables or starts the gateway at install or upgrade: it is
/// shipped disabled, and its deb postinst and rpm %post leave it so.
#[test]
fn gw4b_the_gateway_is_shipped_disabled() {
    for line in code_lines(&gateway_deb("postinst")) {
        assert!(
            !line.contains("enable") && !line.contains(" start "),
            "the deb postinst enables or starts it: {line}"
        );
    }
    let rpm = rpm_scriptlets(Component::Gateway);
    for line in code_lines(rpm_block(&rpm, "%post\n")) {
        assert!(
            !line.contains("enable") && !line.contains(" start "),
            "the rpm %post enables or starts it: {line}"
        );
    }
}

/// GW4b: an upgrade restarts the gateway only if it is active: the deb
/// postinst runs `try-restart`, which starts nothing that is stopped.
#[test]
fn gw4b_a_deb_upgrade_try_restarts_the_gateway() {
    let postinst = gateway_deb("postinst");
    assert!(
        postinst.contains("try-restart") && postinst.contains("private-ai-gateway"),
        "{postinst}"
    );
}

/// GW4b: the same for the rpm: %posttrans runs `try-restart` on the gateway.
#[test]
fn gw4b_an_rpm_upgrade_try_restarts_the_gateway() {
    let rpm = rpm_scriptlets(Component::Gateway);
    let posttrans = rpm_block(&rpm, "%posttrans\n");
    assert!(
        posttrans.contains("try-restart") && posttrans.contains("private-ai-gateway"),
        "{rpm}"
    );
}

/// GW4b: an upgrade does not stop the gateway before its postinst or %posttrans
/// restarts it: the deb prerm names no upgrade and the rpm %pre stops nothing,
/// or a stopped gateway would not be restarted.
#[test]
fn gw4b_an_upgrade_does_not_stop_the_gateway() {
    assert!(
        !gateway_deb("prerm").contains("upgrade"),
        "{}",
        gateway_deb("prerm")
    );
    let rpm = rpm_scriptlets(Component::Gateway);
    assert!(!rpm_block(&rpm, "%pre\n").contains("stop"), "{rpm}");
}

/// GW4b: removing the package stops the gateway (the deb prerm, the rpm %preun).
#[test]
fn gw4b_removing_the_package_stops_the_gateway() {
    let prerm = gateway_deb("prerm");
    assert!(
        prerm.contains("stop") && prerm.contains("private-ai-gateway") && prerm.contains("remove"),
        "{prerm}"
    );
    let rpm = rpm_scriptlets(Component::Gateway);
    let preun = rpm_block(&rpm, "%preun\n");
    assert!(
        preun.contains("stop private-ai-gateway")
            || preun.contains("disable --now private-ai-gateway"),
        "{rpm}"
    );
}

/// GW4b: gateway.ini is a conffile of the deb (DEBIAN/conffiles), so an
/// upgrade keeps an edited one.
#[test]
fn gw4b_the_gateway_ini_is_a_deb_conffile() {
    let dir = std::env::temp_dir().join(format!("xtask-gw4b-conffile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_deb_scripts(&dir, Component::Gateway).unwrap();
    let conffiles = std::fs::read_to_string(dir.join("DEBIAN/conffiles"))
        .unwrap_or_else(|e| panic!("no DEBIAN/conffiles: {e}"));
    assert!(
        conffiles
            .lines()
            .any(|l| l == "/etc/private-ai/gateway.ini"),
        "{conffiles}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// GW4b: gateway.ini is staged as a plain 0644 file of its package.
#[test]
fn gw4b_the_gateway_ini_is_staged_as_a_0644_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("xtask-gw4b-mode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    stage(&dir).unwrap();
    let mode = std::fs::metadata(dir.join(GATEWAY_INI))
        .unwrap_or_else(|e| panic!("{GATEWAY_INI} not staged: {e}"))
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o644);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// GW4b: gateway.ini holds one `[Gateway]` section and nothing but its two
/// keys, `Listen` and `Source` (ARCHITECTURE.md: "Nothing else").
#[test]
fn gw4b_the_gateway_ini_holds_only_listen_and_source() {
    let text = file(GATEWAY_INI);
    let lines = code_lines(&text);
    assert_eq!(lines.first(), Some(&"[Gateway]"), "{text}");
    assert_eq!(
        lines.iter().filter(|l| l.starts_with('[')).count(),
        1,
        "{text}"
    );
    for line in &lines[1..] {
        let key = line.split('=').next().unwrap_or("").trim();
        assert!(
            matches!(key, "Listen" | "Source"),
            "{key} in gateway.ini:\n{text}"
        );
    }
}

/// GW4b: the sysusers.d entry creates exactly the account the manager checks
/// for `GatewayConfig` (`GATEWAY_USER` in manager dbus.rs), and no other user.
#[test]
fn gw4b_the_gateway_sysusers_creates_the_account_the_manager_checks() {
    assert!(
        DBUS_RS.contains("const GATEWAY_USER: &str = \"private-ai-gateway\";"),
        "the manager names another gateway account"
    );
    let text = file(GATEWAY_SYSUSERS);
    let users: Vec<&str> = code_lines(&text)
        .into_iter()
        .filter(|l| l.starts_with("u "))
        .collect();
    assert_eq!(users.len(), 1, "{text}");
    assert!(users[0].starts_with("u private-ai-gateway "), "{text}");
}

/// GW4b: the gateway's account is in no group of its own choosing: no
/// membership (`m`) and no extra group (`g`) in its sysusers.d entry.
#[test]
fn gw4b_the_gateway_account_joins_no_other_group() {
    let text = file(GATEWAY_SYSUSERS);
    for line in code_lines(&text) {
        assert!(
            !line.starts_with("m ") && !line.starts_with("g "),
            "{line} in the gateway's sysusers.d entry:\n{text}"
        );
    }
}

/// The nearest `if` line above the first line holding `needle` (empty when
/// there is none): the condition the line runs under.
fn enclosing_if<'a>(text: &'a str, needle: &str) -> &'a str {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("{needle:?} missing:\n{text}"));
    lines[..at]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with("if "))
        .copied()
        .unwrap_or("")
}

/// GW4b: removing the package disables the gateway, so it does not start at
/// the next boot; the deb prerm does it under a remove-only condition, not
/// under the /run/systemd/system test that guards the stop.
#[test]
fn gw4b_the_deb_prerm_disables_the_gateway_on_remove_only() {
    let prerm = gateway_deb("prerm");
    let disable = code_lines(&prerm)
        .into_iter()
        .find(|l| l.contains("disable") && l.contains("private-ai-gateway"))
        .unwrap_or_else(|| panic!("the deb prerm does not disable the gateway:\n{prerm}"));
    let condition = enclosing_if(&prerm, disable);
    assert!(
        condition.contains("remove"),
        "{disable} runs under {condition:?}:\n{prerm}"
    );
    assert!(
        !condition.contains("upgrade"),
        "{disable} runs on upgrade:\n{prerm}"
    );
    assert!(
        !condition.contains("/run/systemd/system"),
        "{disable} is under the /run/systemd/system test:\n{prerm}"
    );
}

/// GW4b: the deb prerm stops the gateway on remove, under a remove-only
/// condition (`deb-systemd-invoke stop` and `systemctl stop` both pass).
#[test]
fn gw4b_the_deb_prerm_stops_the_gateway_on_remove() {
    let prerm = gateway_deb("prerm");
    let stop = code_lines(&prerm)
        .into_iter()
        .find(|l| l.contains("stop") && l.contains("private-ai-gateway"))
        .unwrap_or_else(|| panic!("the deb prerm does not stop the gateway:\n{prerm}"));
    let condition = enclosing_if(&prerm, stop);
    assert!(
        condition.contains("remove") && !condition.contains("upgrade"),
        "{condition:?}\n{prerm}"
    );
}

/// GW4b: the deb postinst restarts the gateway only on an upgrade: its
/// `try-restart` sits under the `-n "$2"` test, which is false on a first
/// install (no old version named), so a fresh install starts nothing.
#[test]
fn gw4b_the_deb_postinst_restarts_only_when_an_old_version_is_named() {
    let postinst = gateway_deb("postinst");
    let condition = enclosing_if(&postinst, "try-restart");
    assert!(
        condition.contains(r#"-n "$2""#),
        "{condition:?}:\n{postinst}"
    );
}

/// GW4b: the shipped gateway.ini states pai-gateway's own defaults, the
/// values `pai_core::gateway_cfg` takes when its file says nothing (xtask
/// does not link pai-core, so the defaults are read from its source).
#[test]
fn gw4b_the_shipped_gateway_ini_states_pai_gateways_defaults() {
    const GATEWAY_CFG_RS: &str = include_str!("../../../crates/core/src/gateway_cfg.rs");
    assert!(
        GATEWAY_CFG_RS.contains("Ipv4Addr::LOCALHOST,\n    23600,"),
        "pai-core's default Listen is no longer 127.0.0.1:23600"
    );
    assert!(
        GATEWAY_CFG_RS.contains("source: Source::Manager,"),
        "pai-core's default Source is no longer manager"
    );
    let text = file(GATEWAY_INI);
    let lines = code_lines(&text);
    assert!(lines.contains(&"Listen = 127.0.0.1:23600"), "{lines:?}");
    assert!(lines.contains(&"Source = manager"), "{lines:?}");
}

/// GW4b: the last removal of the rpm disables the gateway and stops it at
/// once (`disable --now`), in the `$1 -eq 0` branch, so a removed gateway
/// neither runs nor starts at the next boot; an upgrade (`$1` of 1 or more)
/// leaves it as it is.
#[test]
fn gw4b_the_rpm_preun_disables_and_stops_the_gateway_on_the_last_removal() {
    let rpm = rpm_scriptlets(Component::Gateway);
    let preun = rpm_block(&rpm, "%preun\n");
    assert!(preun.contains("disable --now private-ai-gateway"), "{rpm}");
    assert!(
        enclosing_if(preun, "disable --now").contains("$1 -eq 0"),
        "the rpm %preun disables the gateway outside the $1 -eq 0 branch:\n{rpm}"
    );
}

/// P3: the shipped instance record of this Linux package listens on
/// 23620, the first port of the engines' range (ARCHITECTURE.md "Default
/// TCP ports"), read from its checked-in default.
#[test]
fn p3_the_linux_instance_record_listens_on_23620() {
    let checked_in = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/core/defaults/instances.ini");
    let text = std::fs::read_to_string(&checked_in)
        .unwrap_or_else(|e| panic!("{}: {e}", checked_in.display()));
    assert!(text.lines().any(|l| l.trim() == "Port = 23620"), "{text}");
    assert!(!text.contains("9931"), "{text}");
}

/// The web UI's address the packages write into a first install's
/// `bff.ini` (P4), and the file's path under the install root.
const BFF_INI: &str = "etc/private-ai/bff.ini";

/// The non-blank, non-comment lines of a file.
fn data_lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with(';'))
        .collect()
}

/// P4: the first install of the bff (`configure` with no old version
/// named) writes `bff.ini` under an empty root, before anything starts.
#[test]
fn p4_deb_bff_postinst_writes_bff_ini_on_a_first_install() {
    let postinst = deb(Component::Bff, "postinst");
    let sb = Sandbox::new("p4-deb-first");
    let root = sb.dir.join("root");
    std::fs::create_dir_all(&root).unwrap();
    sb.run_chroot(&postinst, &["configure"], &root);
    assert!(root.join(BFF_INI).is_file(), "no {BFF_INI} under the root");
}

/// P4: the `bff.ini` a first install writes names the web UI's address
/// and nothing else (`[Bff]`, `Bind` and `Port`), localhost on the install port.
#[test]
fn p4_deb_bff_ini_states_only_the_web_address() {
    let postinst = deb(Component::Bff, "postinst");
    let sb = Sandbox::new("p4-deb-content");
    let root = sb.dir.join("root");
    std::fs::create_dir_all(&root).unwrap();
    sb.run_chroot(&postinst, &["configure"], &root);
    let text = std::fs::read_to_string(root.join(BFF_INI)).unwrap_or_default();
    let port = format!("Port = {}", pai_core::bff_cfg::INSTALL_LISTEN.port());
    assert_eq!(
        data_lines(&text),
        ["[Bff]", "Bind = localhost", port.as_str()],
        "{text:?}"
    );
}

/// P4: a `bff.ini` already in place (a removal keeps it, an admin may have
/// written it) is never overwritten by a first install.
#[test]
fn p4_deb_bff_postinst_leaves_an_existing_bff_ini_alone() {
    let postinst = deb(Component::Bff, "postinst");
    let sb = Sandbox::new("p4-deb-existing");
    let root = sb.dir.join("root");
    std::fs::create_dir_all(root.join("etc/private-ai")).unwrap();
    let before = "[Bff]\nListen = 127.0.0.1:9999\n";
    std::fs::write(root.join(BFF_INI), before).unwrap();
    sb.run_chroot(&postinst, &["configure"], &root);
    assert_eq!(std::fs::read_to_string(root.join(BFF_INI)).unwrap(), before);
}

/// P4: an upgrade (`configure` with the old version named) writes no
/// `bff.ini`: the install's own file is not the upgrade's to make.
#[test]
fn p4_deb_bff_postinst_writes_no_bff_ini_on_an_upgrade() {
    let postinst = deb(Component::Bff, "postinst");
    let sb = Sandbox::new("p4-deb-upgrade");
    let root = sb.dir.join("root");
    std::fs::create_dir_all(&root).unwrap();
    sb.run_chroot(&postinst, &["configure", "2.99.1"], &root);
    assert!(!root.join(BFF_INI).exists(), "an upgrade wrote {BFF_INI}");
}

/// P4 (absence rule, green from the start for prerm): the bff's prerm
/// names neither `bff.ini`, `/etc/private-ai` nor removes a file; its
/// postrm does so only in the purge branch, so a removal keeps the file.
#[test]
fn p4_the_bff_removal_scripts_never_touch_bff_ini() {
    let prerm = deb(Component::Bff, "prerm");
    for line in code_lines(&prerm) {
        assert!(!line.contains("bff.ini"), "prerm names bff.ini: {line}");
        assert!(
            !line.contains("/etc/private-ai"),
            "prerm names /etc/private-ai: {line}"
        );
        assert!(
            !line.split_whitespace().any(|w| w == "rm"),
            "prerm removes a file: {line}"
        );
    }
    let postrm = deb(Component::Bff, "postrm");
    for line in code_lines(&postrm) {
        let removes = line.contains("bff.ini")
            || line.contains("/etc/private-ai")
            || line.split_whitespace().any(|w| w == "rm");
        if removes {
            assert_eq!(
                enclosing_if(&postrm, line).trim(),
                r#"if [ "$1" = "purge" ]; then"#,
                "postrm touches bff.ini outside the purge-only branch: {line}\n{postrm}"
            );
        }
    }
}

/// P4: a purge of the bff removes its `bff.ini` (the file the removal
/// keeps), in the postrm's purge branch.
#[test]
fn p4_the_bff_postrm_removes_bff_ini_on_purge() {
    let postrm = deb(Component::Bff, "postrm");
    let rm = code_lines(&postrm)
        .into_iter()
        .find(|l| l.contains("bff.ini") && l.split_whitespace().any(|w| w == "rm"))
        .unwrap_or_else(|| panic!("the postrm removes no bff.ini on purge:\n{postrm}"));
    assert_eq!(
        enclosing_if(&postrm, rm).trim(),
        r#"if [ "$1" = "purge" ]; then"#,
        "{rm} is not in the purge-only branch:\n{postrm}"
    );
}

/// The bff's `.rpm` `%post` as a script of its own.
fn bff_rpm_post() -> String {
    format!(
        "#!/bin/sh\n{}\n",
        scriptlet(&rpm_scriptlets(Component::Bff), "%post")
    )
}

/// P4: the bff's `.rpm` `%post` writes `bff.ini` on the first install
/// (`$1` of 1) into an empty `/etc/private-ai`, which it creates.
#[test]
fn p4_rpm_bff_post_writes_bff_ini_on_a_first_install() {
    let post = bff_rpm_post();
    let sb = Sandbox::new("p4-rpm-first");
    sb.run(&post, &["1"], true, None);
    assert!(sb.system_etc().join("bff.ini").is_file(), "{post}");
}

/// P4: the bff's `.rpm` `%post` leaves an existing `bff.ini` as it is on
/// a first install.
#[test]
fn p4_rpm_bff_post_leaves_an_existing_bff_ini_alone() {
    let post = bff_rpm_post();
    let sb = Sandbox::new("p4-rpm-existing");
    std::fs::create_dir_all(sb.system_etc()).unwrap();
    let before = "[Bff]\nListen = 127.0.0.1:9999\n";
    std::fs::write(sb.system_etc().join("bff.ini"), before).unwrap();
    sb.run(&post, &["1"], true, None);
    assert_eq!(
        std::fs::read_to_string(sb.system_etc().join("bff.ini")).unwrap(),
        before
    );
}

/// P4: the bff's `.rpm` `%post` on an upgrade (`$1` of 2) writes no
/// `bff.ini`.
#[test]
fn p4_rpm_bff_post_writes_no_bff_ini_on_an_upgrade() {
    let post = bff_rpm_post();
    let sb = Sandbox::new("p4-rpm-upgrade");
    sb.run(&post, &["2"], true, None);
    assert!(!sb.system_etc().join("bff.ini").exists(), "{post}");
}

/// P4: `/etc/private-ai` is named by the bff's `.deb` postinst and `.rpm`
/// `%post` only in the write of `bff.ini` (its directory's `mkdir` and the
/// `bff.ini` line itself), never in another line of either.
#[test]
fn p4_the_bff_install_scripts_name_etc_private_ai_only_for_bff_ini() {
    let deb_post = deb(Component::Bff, "postinst");
    let rpm_post = scriptlet(&rpm_scriptlets(Component::Bff), "%post");
    for (what, text) in [
        ("deb postinst", deb_post.as_str()),
        ("rpm %post", rpm_post.as_str()),
    ] {
        for line in code_lines(text) {
            if !line.contains("/etc/private-ai") {
                continue;
            }
            assert!(
                line.contains("bff.ini") || line.contains("mkdir -p"),
                "{what} names /etc/private-ai outside the bff.ini write: {line}"
            );
        }
    }
}

/// P4: the first install's `bff.ini` does not follow a link already at its
/// path: a dangling symlink is left as it is and its target not created.
#[test]
fn p4_deb_bff_postinst_does_not_follow_a_dangling_symlink() {
    let postinst = deb(Component::Bff, "postinst");
    let sb = Sandbox::new("p4-deb-symlink");
    let root = sb.dir.join("root");
    std::fs::create_dir_all(root.join("etc/private-ai")).unwrap();
    let target = root.join("elsewhere");
    std::os::unix::fs::symlink(&target, root.join(BFF_INI)).unwrap();
    sb.run_chroot(&postinst, &["configure"], &root);
    assert!(
        !target.exists(),
        "the postinst followed the link to {target:?}"
    );
}

/// P4: under a umask of 077 (the packages' own umask is not the install's
/// to assume) the directory the first install creates is 0755 and the
/// `bff.ini` it writes is 0644.
#[test]
fn p4_deb_bff_writes_0644_in_a_0755_directory_under_umask_077() {
    use std::os::unix::fs::PermissionsExt;
    let postinst = deb(Component::Bff, "postinst");
    let postinst = postinst.replacen("#!/bin/sh\n", "#!/bin/sh\numask 077\n", 1);
    let sb = Sandbox::new("p4-deb-mode");
    let root = sb.dir.join("root");
    std::fs::create_dir_all(&root).unwrap();
    sb.run_chroot(&postinst, &["configure"], &root);
    let dir = std::fs::metadata(root.join("etc/private-ai"))
        .expect("no etc/private-ai under the root")
        .permissions()
        .mode();
    assert_eq!(dir & 0o777, 0o755, "the directory");
    let file = std::fs::metadata(root.join(BFF_INI))
        .unwrap_or_else(|e| panic!("no {BFF_INI}: {e}"))
        .permissions()
        .mode();
    assert_eq!(file & 0o777, 0o644, "the file");
}

/// P4: the same under umask 077 in the rpm `%post`: the directory 0755,
/// the file 0644.
#[test]
fn p4_rpm_bff_post_writes_0644_in_a_0755_directory_under_umask_077() {
    use std::os::unix::fs::PermissionsExt;
    let post = bff_rpm_post().replacen("#!/bin/sh\n", "#!/bin/sh\numask 077\n", 1);
    let sb = Sandbox::new("p4-rpm-mode");
    sb.run(&post, &["1"], true, None);
    let dir = std::fs::metadata(sb.system_etc())
        .expect("no /etc/private-ai")
        .permissions()
        .mode();
    assert_eq!(dir & 0o777, 0o755, "the directory");
    let file = std::fs::metadata(sb.system_etc().join("bff.ini"))
        .expect("no bff.ini")
        .permissions()
        .mode();
    assert_eq!(file & 0o777, 0o644, "the file");
}

/// P4: the deb postinst writes `bff.ini` before it starts the service, so
/// the first start reads the address the install chose.
#[test]
fn p4_deb_bff_postinst_writes_bff_ini_before_the_start() {
    let postinst = deb(Component::Bff, "postinst");
    let write = postinst
        .find("/etc/private-ai/bff.ini")
        .expect("the postinst never writes bff.ini");
    let start = postinst
        .find("deb-systemd-invoke start")
        .expect("the postinst never starts the bff");
    assert!(
        write < start,
        "the start comes before the write:\n{postinst}"
    );
}

// ── BL8b: the first-install bff.ini in the new form ─────────────

/// The port line a first install writes: the one install constant's port.
fn bl8b_port_line() -> String {
    format!("Port = {}", pai_core::bff_cfg::INSTALL_LISTEN.port())
}

#[test]
fn bl8b_the_deb_first_install_writes_bind_localhost_and_the_install_port() {
    let postinst = deb_scripts(Component::Bff)
        .into_iter()
        .find(|(n, _)| *n == "postinst")
        .expect("the bff's deb has a postinst")
        .1;
    assert!(postinst.contains("'Bind = localhost'"), "{postinst}");
    assert!(
        postinst.contains(&format!("'{}'", bl8b_port_line())),
        "{postinst}"
    );
    assert!(!postinst.contains("Listen ="), "{postinst}");
}

#[test]
fn bl8b_the_rpm_first_install_writes_bind_localhost_and_the_install_port() {
    let scriptlets = rpm_scriptlets(Component::Bff);
    let post = between(&scriptlets, "%post\n", "%preun");
    assert!(post.contains("'Bind = localhost'"), "{post}");
    assert!(post.contains(&format!("'{}'", bl8b_port_line())), "{post}");
    assert!(!post.contains("Listen ="), "{post}");
}

#[test]
fn bl8b_the_first_install_guards_stay_noclobber_and_first_install_only() {
    let postinst = deb_scripts(Component::Bff)
        .into_iter()
        .find(|(n, _)| *n == "postinst")
        .expect("the bff's deb has a postinst")
        .1;
    let deb = between(
        &postinst,
        r#"if [ "$1" = "configure" ] && [ -z "$2" ]; then"#,
        "\n\tfi",
    );
    assert!(
        deb.contains(r#"( umask 022 ; mkdir -p "$DPKG_ROOT/etc/private-ai" && set -C && printf '%s\n' '[Bff]' "#),
        "{deb}"
    );
    assert!(
        deb.contains(r#"> "$DPKG_ROOT/etc/private-ai/bff.ini" ) 2>/dev/null || true"#),
        "{deb}"
    );

    let scriptlets = rpm_scriptlets(Component::Bff);
    let post = between(&scriptlets, "%post\n", "%preun");
    let rpm = between(post, "if [ $1 -eq 1 ]; then", "\nfi");
    assert!(
        rpm.contains(
            r#"( umask 022 ; mkdir -p /etc/private-ai && set -C && printf '%s\n' '[Bff]' "#
        ),
        "{rpm}"
    );
    assert!(
        rpm.contains(r#"> /etc/private-ai/bff.ini ) 2>/dev/null || :"#),
        "{rpm}"
    );
}

// ── LV3: the observer's socket, service and sysusers entry (the core) ──

const OBSERVER_SOCKET: &str = "usr/lib/systemd/system/private-ai-observer.socket";
const OBSERVER_UNIT: &str = "usr/lib/systemd/system/private-ai-observer.service";
const OBSERVER_SYSUSERS: &str = "usr/lib/sysusers.d/private-ai-observer.conf";

fn core_postinst() -> String {
    deb_scripts(Component::Core)
        .into_iter()
        .find(|(n, _)| *n == "postinst")
        .unwrap()
        .1
}

/// LV3: the three files ship in the core package.
#[test]
fn lv3_the_observer_files_ship_in_the_core_package() {
    for path in [OBSERVER_SOCKET, OBSERVER_UNIT, OBSERVER_SYSUSERS] {
        assert!(!file(path).is_empty(), "{path} is empty");
        assert_eq!(components::of(path), Component::Core, "{path}");
    }
}

/// LV3: a static system user, no home, no shell (a `u` line with no home
/// field and no group but its own).
#[test]
fn lv3_the_observer_sysusers_entry_declares_its_static_user() {
    let text = file(OBSERVER_SYSUSERS);
    let lines = code_lines(&text);
    let user: Vec<&&str> = lines
        .iter()
        .filter(|l| l.starts_with("u private-ai-observer "))
        .collect();
    assert_eq!(user.len(), 1, "{lines:?}");
    // sysusers.d(5) fields: type name ID GECOS home shell; ID `-` is
    // automatic and the home and shell are left to their defaults.
    assert!(
        user[0].starts_with("u private-ai-observer - \""),
        "{lines:?}"
    );
    assert!(
        !user[0].contains("/var/lib") && !user[0].contains("/home"),
        "no home: {lines:?}"
    );
}

/// LV3: the socket's four directives of the design, in [Socket].
#[test]
fn lv3_the_observer_socket_listens_for_the_bff_group_only() {
    let unit = file(OBSERVER_SOCKET);
    let socket = section(&unit, "[Socket]");
    for line in [
        "ListenStream=/run/private-ai-observer.sock",
        "SocketUser=private-ai-observer",
        "SocketGroup=private-ai-bff",
        "SocketMode=0660",
        "Accept=no",
    ] {
        assert!(socket.contains(&line), "{line} missing:\n{unit}");
    }
}

/// LV3: the service runs as the observer's account, with the journal group
/// and nothing else, and starts the manager binary's observer role.
#[test]
fn lv3_the_observer_service_runs_the_observer_role_as_its_user() {
    let unit = file(OBSERVER_UNIT);
    let service = section(&unit, "[Service]");
    assert!(service.contains(&"User=private-ai-observer"), "{unit}");
    assert!(
        service.contains(&"SupplementaryGroups=systemd-journal"),
        "{unit}"
    );
    assert!(
        service.contains(&"ExecStart=/usr/libexec/private-ai/pai-manager observer"),
        "{unit}"
    );
}

/// LV3: the design's hardening list, each directive with its value.
#[test]
fn lv3_the_observer_service_has_the_designed_hardening() {
    let unit = file(OBSERVER_UNIT);
    let service = section(&unit, "[Service]");
    for line in [
        "ProtectSystem=strict",
        "ProtectHome=yes",
        "PrivateTmp=yes",
        "PrivateDevices=yes",
        "PrivateNetwork=yes",
        "RestrictAddressFamilies=AF_UNIX",
        "NoNewPrivileges=yes",
        "MemoryMax=256M",
        "TasksMax=64",
    ] {
        assert!(service.contains(&line), "{line} missing:\n{unit}");
    }
}

/// M4: the observer's store lives in its `StateDirectory`, private to it.
#[test]
fn m4_the_observer_unit_has_its_state_directory() {
    let unit = file(OBSERVER_UNIT);
    let service = section(&unit, "[Service]");
    assert!(
        service.contains(&"StateDirectory=private-ai-observer"),
        "{unit}"
    );
    assert!(service.contains(&"StateDirectoryMode=0700"), "{unit}");
}

/// LV3: the account is never root and never in `pai`, `private-ai`, `render`
/// or `video`: no `Group=` of those, no `m` line in its sysusers entry.
#[test]
fn lv3_the_observer_has_no_group_but_the_journal() {
    let unit = file(OBSERVER_UNIT);
    for line in section(&unit, "[Service]") {
        if let Some(groups) = line.strip_prefix("SupplementaryGroups=") {
            assert_eq!(groups.trim(), "systemd-journal", "{unit}");
        }
        assert!(!line.starts_with("User=root"), "{unit}");
    }
    assert!(
        !code_lines(&file(OBSERVER_SYSUSERS))
            .iter()
            .any(|l| l.starts_with("m ")),
        "{}",
        file(OBSERVER_SYSUSERS)
    );
}

/// LV3, LV3b: the core's deb postinst creates the observer's user, then
/// enables the socket and the service (the service runs on its own).
#[test]
fn lv3_the_core_deb_postinst_creates_the_user_and_enables_the_socket() {
    let postinst = core_postinst();
    let users = at(&postinst, "private-ai-observer.conf");
    let enable = at(&postinst, "enable private-ai-observer.socket");
    assert!(users < enable, "{postinst}");
    let service = at(
        &postinst,
        "deb-systemd-helper enable private-ai-observer.service >/dev/null || true",
    );
    assert!(users < service, "{postinst}");
    at(
        &postinst,
        "deb-systemd-helper --quiet was-enabled private-ai-observer.service",
    );
    at(
        &postinst,
        "deb-systemd-helper update-state private-ai-observer.service >/dev/null || true",
    );
}

/// LV3, LV3b: the core's rpm %post does the same, the service too.
#[test]
fn lv3_the_core_rpm_creates_the_user_and_enables_the_socket() {
    let post = scriptlet(&rpm_scriptlets(Component::Core), "%post");
    let users = at(&post, "systemd-sysusers private-ai-observer.conf || :");
    let enable = at(&post, "systemctl enable private-ai-observer.socket || :");
    assert!(users < enable, "{post}");
    let service = at(&post, "systemctl enable private-ai-observer.service || :");
    assert!(users < service, "{post}");
}

/// LV3b: the rpm %post enables the observer's socket and service on an
/// upgrade too (`$1 -eq 2` from a release with no observer), not only on
/// the first install, unless they are masked. Fixes the built LV3, which
/// enabled the socket only under `$1 -eq 1`.
#[test]
fn lv3b_the_core_rpm_post_enables_the_observer_on_upgrade_unless_masked() {
    let post = scriptlet(&rpm_scriptlets(Component::Core), "%post");
    for unit in ["private-ai-observer.socket", "private-ai-observer.service"] {
        let enable = at(&post, &format!("systemctl enable {unit} || :"));
        let before = &post[..enable];
        // Not inside an `if [ $1 -eq 1 ]` block that is still open.
        if let Some(first) = before.rfind("if [ $1 -eq 1 ]") {
            assert!(
                before[first..].lines().any(|l| l.trim() == "fi"),
                "{unit} is enabled only on a first install:\n{post}"
            );
        }
        // A masked unit is left alone.
        let masked = before
            .rfind("masked")
            .unwrap_or_else(|| panic!("no masked check before enabling {unit}:\n{post}"));
        assert!(
            before[masked..].contains("if ") || before[..masked].contains("is-enabled"),
            "{post}"
        );
        assert!(before.contains("systemctl is-enabled"), "{post}");
        // The exact guard: an inverted comparison would enable only a masked unit.
        let guard = format!(r#"[ "$(systemctl is-enabled {unit} 2>/dev/null)" != "masked" ]"#);
        let g = at(&post, &guard);
        assert!(g < enable && post[g..enable].contains("then"), "{post}");
    }
}

/// LV3: on removal the core's deb prerm stops the observer's socket and its
/// service, guarded as the manager's stop is (the manager's pattern stops
/// its service, so the observer's service is stopped too). A socket stop
/// probably stops the service as well (the same-name socket gives it an
/// implicit `Requires=`), so the explicit service stop is belt and braces.
#[test]
fn lv3_the_core_deb_prerm_stops_the_observer() {
    let scripts = deb_scripts(Component::Core);
    let prerm = &scripts.iter().find(|(n, _)| *n == "prerm").unwrap().1;
    let guard = at(prerm, r#"[ -z "$DPKG_ROOT" ]"#);
    let running = at(prerm, "[ -d /run/systemd/system ]");
    let socket = at(
        prerm,
        "deb-systemd-invoke stop private-ai-observer.socket >/dev/null || true",
    );
    let service = at(
        prerm,
        "deb-systemd-invoke stop private-ai-observer.service >/dev/null || true",
    );
    assert!(guard < socket && running < socket, "{prerm}");
    assert!(guard < service && running < service, "{prerm}");
}

/// LV3, LV3b: on purge the deb postrm forgets the socket's and the service's
/// enablement (the deb-systemd-helper state), under the same purge guard as
/// the manager's.
#[test]
fn lv3_the_core_deb_postrm_purges_the_observer_socket() {
    let scripts = deb_scripts(Component::Core);
    let postrm = &scripts.iter().find(|(n, _)| *n == "postrm").unwrap().1;
    let purge = at(postrm, r#"if [ "$1" = "purge" ]; then"#);
    let forget = at(
        postrm,
        "deb-systemd-helper purge private-ai-observer.socket >/dev/null || true",
    );
    assert!(purge < forget, "{postrm}");
    let service = at(
        postrm,
        "deb-systemd-helper purge private-ai-observer.service >/dev/null || true",
    );
    assert!(purge < service, "{postrm}");
}

/// LV3, LV3b: on removal (not upgrade) the core's rpm %preun stops and
/// disables the observer's socket and service, as for the manager's service.
#[test]
fn lv3_the_core_rpm_preun_disables_the_observer_socket() {
    let preun = scriptlet(&rpm_scriptlets(Component::Core), "%preun");
    let removal = at(&preun, "if [ $1 -eq 0 ]");
    let socket = at(
        &preun,
        "systemctl disable --now private-ai-observer.socket || :",
    );
    assert!(removal < socket, "{preun}");
    let service = at(
        &preun,
        "systemctl disable --now private-ai-observer.service || :",
    );
    assert!(removal < service, "{preun}");
}

/// The text of `needle` must sit inside a `if [ -d /run/systemd/system ]`
/// block of `text`: the last such opener before it is not yet closed.
fn lv3c_guarded(text: &str, needle: &str) {
    let pos = at(text, needle);
    let before = &text[..pos];
    let open = before
        .rfind("if [ -d /run/systemd/system ]")
        .or_else(|| before.rfind("[ -d /run/systemd/system ]; then"))
        .unwrap_or_else(|| panic!("{needle} is not guarded:\n{text}"));
    let between = &before[open..];
    assert!(
        !between.lines().any(|l| matches!(l.trim(), "fi" | "else")),
        "{needle} is outside the guard:\n{text}"
    );
}

/// LV3c: the observer's sysusers file also declares the bff's group, which
/// the socket's SocketGroup names, so the socket starts on a core-only
/// install or when the core is configured before the bff.
#[test]
fn lv3c_the_observer_sysusers_declares_the_bff_group() {
    let text = file(OBSERVER_SYSUSERS);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    assert!(lines.contains(&"g private-ai-bff -"), "{text}");
}

/// LV3c: the core rpm %pre stops the observer's service on an upgrade, in
/// the manager's guard.
#[test]
fn lv3c_the_core_rpm_pre_stops_the_observer_service_on_upgrade() {
    let pre = scriptlet(&rpm_scriptlets(Component::Core), "%pre");
    let guard = at(&pre, "if [ $1 -ge 2 ] && [ -d /run/systemd/system ]; then");
    let manager = at(&pre, "systemctl stop private-ai-manager.service || :");
    let observer = at(&pre, "systemctl stop private-ai-observer.service || :");
    assert!(guard < manager && guard < observer, "{pre}");
}

/// LV3c, LV3b: the core rpm %preun stops the observer's service on removal
/// (LV3b: `disable --now`, which stops it), and both it and the socket's
/// `disable --now` sit inside the `[ -d /run/systemd/system ]` guard.
#[test]
fn lv3c_the_core_rpm_preun_stops_the_observer_service_in_the_guard() {
    let preun = scriptlet(&rpm_scriptlets(Component::Core), "%preun");
    let removal = at(&preun, "if [ $1 -eq 0 ]");
    let service = "systemctl disable --now private-ai-observer.service || :";
    let socket = "systemctl disable --now private-ai-observer.socket || :";
    assert!(removal < at(&preun, service), "{preun}");
    lv3c_guarded(&preun, service);
    lv3c_guarded(&preun, socket);
}

/// LV3c, LV3b: the core deb postinst starts the observer's socket and then
/// its service on a first install and restarts them on an upgrade, with
/// systemd running.
#[test]
fn lv3c_the_core_deb_postinst_starts_or_restarts_the_observer_socket() {
    let postinst = core_postinst();
    let guard = at(&postinst, "if [ -d /run/systemd/system ]; then");
    let restart = at(
        &postinst,
        "deb-systemd-invoke restart private-ai-observer.socket >/dev/null || true",
    );
    let start = at(
        &postinst,
        "deb-systemd-invoke start private-ai-observer.socket >/dev/null || true",
    );
    assert!(guard < restart && restart < start, "{postinst}");
    let upgrade = postinst[..restart].rfind(r#"if [ -n "$2" ]; then"#);
    assert!(upgrade.is_some_and(|u| u > guard), "{postinst}");
    assert!(postinst[restart..start].contains("else"), "{postinst}");
    let restart_service = at(
        &postinst,
        "deb-systemd-invoke restart private-ai-observer.service >/dev/null || true",
    );
    let start_service = at(
        &postinst,
        "deb-systemd-invoke start private-ai-observer.service >/dev/null || true",
    );
    assert!(
        start < restart_service && restart_service < start_service,
        "{postinst}"
    );
    let upgrade = postinst[..restart_service].rfind(r#"if [ -n "$2" ]; then"#);
    assert!(upgrade.is_some_and(|u| u > start), "{postinst}");
    assert!(
        postinst[restart_service..start_service].contains("else"),
        "{postinst}"
    );
}

/// LV3c, LV3b: the core rpm %posttrans restarts the observer's socket and
/// its service when enabled, after the daemon reload.
#[test]
fn lv3c_the_core_rpm_posttrans_restarts_the_observer_socket_when_enabled() {
    let post = scriptlet(&rpm_scriptlets(Component::Core), "%posttrans");
    let reload = at(&post, "systemctl daemon-reload || :");
    let enabled = at(
        &post,
        "if systemctl is-enabled --quiet private-ai-observer.socket; then",
    );
    let restart = at(&post, "systemctl restart private-ai-observer.socket || :");
    assert!(reload < enabled && enabled < restart, "{post}");
    let enabled = at(
        &post,
        "if systemctl is-enabled --quiet private-ai-observer.service; then",
    );
    let restart = at(&post, "systemctl restart private-ai-observer.service || :");
    assert!(reload < enabled && enabled < restart, "{post}");
}

/// LV3b: the observer's service runs on its own: `[Install]` with
/// `WantedBy=multi-user.target` and `Restart=always` (StateDirectory is M4).
#[test]
fn lv3b_the_observer_service_is_installed_and_always_restarted() {
    let unit = file(OBSERVER_UNIT);
    assert!(
        section(&unit, "[Install]").contains(&"WantedBy=multi-user.target"),
        "{unit}"
    );
    assert!(
        section(&unit, "[Service]").contains(&"Restart=always"),
        "{unit}"
    );
}

/// LV3b: the web service wants the manager and the observer and starts
/// after the manager and the observer's socket.
#[test]
fn lv3b_the_bff_unit_wants_the_manager_and_the_observer() {
    let unit = file(BFF_UNIT);
    let section = section(&unit, "[Unit]");
    let words = |key: &str| -> Vec<&str> {
        section
            .iter()
            .filter_map(|l| l.strip_prefix(key))
            .flat_map(|v| v.split_whitespace())
            .collect()
    };
    let wants = words("Wants=");
    for u in ["private-ai-manager.service", "private-ai-observer.service"] {
        assert!(wants.contains(&u), "{unit}");
    }
    let after = words("After=");
    for u in ["private-ai-manager.service", "private-ai-observer.socket"] {
        assert!(after.contains(&u), "{unit}");
    }
}

/// LV3d: with no systemd running, the rpm %preun still disables the
/// observer's socket and service (no `--now`), in an `else` branch of the
/// `[ -d /run/systemd/system ]` guard, as the manager's has.
#[test]
fn lv3d_the_core_rpm_preun_disables_the_observer_without_systemd() {
    let preun = scriptlet(&rpm_scriptlets(Component::Core), "%preun");
    let now = at(
        &preun,
        "systemctl disable --now private-ai-observer.service || :",
    );
    let rest = &preun[now..];
    let fi = rest.find("\n    fi").unwrap_or_else(|| panic!("{preun}"));
    let branch = &rest[..fi];
    let els = branch
        .find("else")
        .unwrap_or_else(|| panic!("no else branch:\n{preun}"));
    let plain = &branch[els..];
    for unit in ["private-ai-observer.socket", "private-ai-observer.service"] {
        assert!(
            plain.lines().any(|l| l.contains("systemctl disable ")
                && !l.contains("--now")
                && l.contains(unit)),
            "{unit} is not disabled without systemd:\n{preun}"
        );
    }
}

/// LV3d: the observer is strictly always running: a 2 s pause between
/// restarts and no start limit, so a crash loop never fails the unit.
#[test]
fn lv3d_the_observer_service_restarts_after_2_s_with_no_start_limit() {
    let unit = file(OBSERVER_UNIT);
    assert!(
        section(&unit, "[Service]").contains(&"RestartSec=2"),
        "{unit}"
    );
    assert!(
        section(&unit, "[Unit]").contains(&"StartLimitIntervalSec=0"),
        "{unit}"
    );
}

/// OOM1 (ARCHITECTURE.md, Strata design (3)): the instance unit asks
/// systemd-oomd to avoid the engine, once, in `[Service]`.
#[test]
fn oom1_the_instance_unit_asks_oomd_to_avoid_the_engine() {
    let unit = instance_unit();
    let n = section(&unit, "[Service]")
        .iter()
        .filter(|l| **l == "ManagedOOMPreference=avoid")
        .count();
    assert_eq!(n, 1, "ManagedOOMPreference=avoid in [Service]:\n{unit}");
}

/// OOM1: the instance unit sets no other oomd knob (guard, green day one).
#[test]
fn oom1_the_instance_unit_sets_no_other_oomd_knob() {
    let unit = instance_unit();
    for l in unit.lines().map(str::trim) {
        assert!(
            !l.starts_with("ManagedOOMMemoryPressure")
                && !l.starts_with("ManagedOOMSwap")
                && l != "ManagedOOMPreference=omit",
            "unexpected oomd line {l}:\n{unit}"
        );
    }
}

/// OOM1: no other unit of the framework carries an oomd setting (guard).
#[test]
fn oom1_the_framework_s_other_units_carry_no_oomd_setting() {
    for (name, unit) in [
        ("manager", manager_unit()),
        ("bff", bff_unit()),
        ("gateway", gateway_unit()),
        ("observer", observer_unit()),
    ] {
        assert!(
            !unit.lines().any(|l| l.trim().starts_with("ManagedOOM")),
            "the {name} unit sets ManagedOOM*:\n{unit}"
        );
    }
}

#[test]
fn gs111_the_gateway_unit_has_its_runtime_directory() {
    let unit = gateway_unit();
    let service = unit.split("[Service]").nth(1).expect("a [Service] section");
    let service = service.split("[Install]").next().unwrap();
    assert!(
        service
            .lines()
            .any(|l| l == "RuntimeDirectory=private-ai-gateway"),
        "the admin socket's directory: {service}"
    );
}
