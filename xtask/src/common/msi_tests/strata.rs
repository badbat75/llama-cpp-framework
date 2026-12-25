//! Strata's own MSI, `installer/strata.wxs` (`ARCHITECTURE.md` (12), "S10f:
//! our MSI", points 1, 7, 8 and 9): its version and names, its record, when
//! its scripts run, what it refuses. Read as XML; nothing here builds an MSI.
//! Its two backends' features are in `features.rs`, its scripts run in
//! `instance_scripts.rs`.

use super::engine_lifecycle::{holds, ps_code, runs_in, script_action};
use super::two_installers::{
    by_id, custom, engine_upgrade_code, is_guid, package, quiet_exec, FRAMEWORK_UPGRADE_CODE,
};
use super::*;
use crate::common::msi::{strata_file_name, strata_product_version, STRATA_WXS};
use crate::Backend;

const SCRIPTS: [&str; 3] = [
    "installer/msi-strata-stop-instances.ps1",
    "installer/msi-strata-start-instances.ps1",
    "installer/msi-strata-remove-instances.ps1",
];

// ── Version and names ───────────────────────────────────────────────────

/// Windows Installer compares three fields: a tag's fourth number must still
/// make a higher version.
#[test]
fn s10f7_a_fourth_number_goes_into_the_third_field() {
    for (tag, want) in [
        ("v0.2.44", "0.2.4400"),
        ("v0.2.36.1", "0.2.3601"),
        ("v0.2.36.99", "0.2.3699"),
        ("v255.255.654.99", "255.255.65499"),
    ] {
        assert_eq!(strata_product_version(tag).unwrap(), want, "{tag}");
    }
}

#[test]
fn s10f7_a_tag_no_msi_version_can_hold_is_refused_by_name() {
    for tag in [
        "v0.2.36.100",
        "v0.2.655",
        "v256.0.0",
        "v0.256.0",
        "0.2.44",
        "v0.2",
        "v0.2.44-rc1",
        "v0.2.3.4.5",
    ] {
        let err = strata_product_version(tag).expect_err(tag).to_string();
        assert!(err.contains(tag), "{tag}: {err}");
    }
}

/// The package version, `+pai<N>` included; a package of one backend, for
/// tests, names it and so never passes for the whole one.
#[test]
fn s10f7_the_file_name_says_the_version_and_a_lone_backend() {
    let name = |backend| strata_file_name("0.2.44+pai1", backend, "x64");
    assert_eq!(name(None), "strata-v0.2.44+pai1-x64.msi");
    assert_eq!(name(Some(Backend::Hip)), "strata-hip-v0.2.44+pai1-x64.msi");
    assert_eq!(
        name(Some(Backend::Cuda)),
        "strata-cuda-v0.2.44+pai1-x64.msi"
    );
}

// ── The installer source ────────────────────────────────────────────────

/// An identity of its own; a repackage (the same ProductVersion) replaces the
/// installed one, an older release is refused.
#[test]
fn s10f7_the_msi_has_its_own_identity_and_upgrades_itself() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let p = package(&doc);
    let code = p.attribute("UpgradeCode").unwrap_or_default();
    assert!(is_guid(code), "UpgradeCode {code:?}");
    assert_ne!(code, FRAMEWORK_UPGRADE_CODE);
    assert_ne!(code, engine_upgrade_code());
    assert_eq!(p.attribute("Version"), Some("$(var.Version)"));
    assert_eq!(p.attribute("Scope"), Some("perMachine"));
    assert_eq!(p.attribute("ProductCode"), None, "generated per build");
    let major = elements(&doc, "MajorUpgrade");
    assert_eq!(major.len(), 1, "one MajorUpgrade");
    assert_eq!(major[0].attribute("AllowSameVersionUpgrades"), Some("yes"));
    assert_ne!(major[0].attribute("AllowDowngrades"), Some("yes"));
    let refusal = major[0].attribute("DowngradeErrorMessage");
    assert!(refusal.is_some_and(|m| m.contains("Strata")), "{refusal:?}");
}

/// The value `name` of the key `HKLM\<key>`, and the component writing it.
fn registry_value(doc: &Document, key: &str, name: &str) -> (String, String) {
    let holder = elements(doc, "RegistryKey")
        .into_iter()
        .find(|k| k.attribute("Root") == Some("HKLM") && k.attribute("Key") == Some(key))
        .unwrap_or_else(|| panic!("RegistryKey HKLM {key}"));
    let value = children(holder, "RegistryValue")
        .into_iter()
        .find(|v| v.attribute("Name") == Some(name))
        .and_then(|v| v.attribute("Value"))
        .unwrap_or_else(|| panic!("{key} has no {name}"));
    let component = component_of(holder).attribute("Id").expect("component Id");
    (value.to_string(), component.to_string())
}

/// The record the manager finds Strata by (`paths::strata_install_dir`), with
/// either backend.
#[test]
fn s10f7_the_required_part_records_the_install_folder() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let (dir, component) = registry_value(&doc, r"Software\strata", "InstallDir");
    assert_eq!(dir, "[INSTALLFOLDER]");
    assert!(in_main_feature(&doc, &component), "{component} not in Main");
}

/// The ProductVersion is not the release (0.2.4400): the Apps entry shows the
/// package version, which `xtask install` compares.
#[test]
fn s10f7_the_apps_entry_shows_the_package_version_not_the_product_version() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\strata";
    let (shown, _) = registry_value(&doc, key, "DisplayVersion");
    assert_eq!(shown, "$(var.PackageVersion)");
    let hidden = by_id(&doc, "Property", "ARPSYSTEMCOMPONENT");
    assert_eq!(hidden.attribute("Value"), Some("1"), "one entry, ours");
}

/// Strata installs alone, but not beside a framework that cannot start its
/// shapes: found by its UpgradeCode, never removed.
#[test]
fn s10f7_only_an_older_framework_is_refused() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let upgrade = by_id(&doc, "Upgrade", FRAMEWORK_UPGRADE_CODE);
    let versions = children(upgrade, "UpgradeVersion");
    assert_eq!(versions.len(), 1, "one UpgradeVersion");
    let old = versions[0];
    assert_eq!(old.attribute("OnlyDetect"), Some("yes"));
    assert_eq!(old.attribute("Maximum"), Some("$(var.FrameworkMin)"));
    assert_eq!(old.attribute("IncludeMaximum"), Some("no"));
    assert_eq!(old.attribute("Minimum"), None, "any older release");
    let found = old.attribute("Property").expect("Property");
    let launches = elements(&doc, "Launch");
    let passes = |props: &[(&str, &str)]| {
        launches
            .iter()
            .all(|l| holds(l.attribute("Condition").unwrap_or_default(), props))
    };
    let code = "{0D3B5C1E-7A2F-4E9B-9C41-5E8F2A6B7C3D}";
    assert!(passes(&[]), "no framework, or a newer one");
    assert!(!passes(&[(found, code)]), "an older framework");
    assert!(
        passes(&[(found, code), ("Installed", "1")]),
        "maintenance is never refused"
    );
    let message = launches
        .iter()
        .find(|l| l.attribute("Condition").is_some_and(|c| c.contains(found)))
        .and_then(|l| l.attribute("Message"))
        .unwrap_or_default();
    assert!(message.contains("Private AI Framework"), "{message:?}");
    assert!(message.is_ascii() && message.len() <= 255, "{message:?}");
}

// ── When the scripts run ────────────────────────────────────────────────

const REPLACED: [&str; 5] = [
    "repair",
    "upgrade: the old release removed",
    "downgrade: xtask install removes the newer release",
    "change: a component added",
    "change: a component removed",
];

#[test]
fn s10f7_the_instances_stop_before_every_replacement_of_the_files() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let id = script_action(&doc, "StopInstancesCmd");
    assert_eq!(runs_in(&doc, &id), REPLACED);
    assert_eq!(
        custom(&doc, &id).attribute("Before"),
        Some("DeleteServices")
    );
}

#[test]
fn s10f7_the_instances_start_again_after_everything_but_a_removal() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let id = script_action(&doc, "StartInstancesCmd");
    assert_eq!(
        runs_in(&doc, &id),
        [
            "first install",
            "repair",
            "upgrade: the new release installed",
            "change: a component added",
            "change: a component removed",
        ]
    );
    assert_eq!(custom(&doc, &id).attribute("After"), Some("StartServices"));
}

#[test]
fn s10f7_only_a_real_uninstall_deletes_the_services() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let id = script_action(&doc, "RemoveInstancesCmd");
    assert_eq!(
        runs_in(&doc, &id),
        ["uninstall from Apps", "silent uninstall"]
    );
    // Without Secure the property never reaches the elevated half.
    let keep = by_id(&doc, "Property", "KEEPINSTANCES");
    assert_eq!(keep.attribute("Secure"), Some("yes"));
    assert_eq!(keep.attribute("Value"), None);
}

/// The manager makes Strata's folders only at its own start. A manager that
/// is stopped is left stopped. Whether an upgrade restarts it too is not
/// pinned: the folders are there already.
#[test]
fn s10f7_an_install_restarts_a_running_manager_before_the_instances_start() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let (command, action) = quiet_exec(&doc, &manager_service());
    assert!(command.contains("Restart-Service"), "{command}");
    assert!(command.contains("Running"), "only a running one: {command}");
    assert_eq!(action.attribute("Execute"), Some("deferred"));
    assert_eq!(action.attribute("Impersonate"), Some("no"));
    assert_eq!(action.attribute("Return"), Some("ignore"));
    let id = action.attribute("Id").unwrap();
    let mut runs = runs_in(&doc, id);
    runs.retain(|s| *s != "upgrade: the new release installed");
    assert_eq!(runs, ["first install"]);
    let start = script_action(&doc, "StartInstancesCmd");
    assert_eq!(custom(&doc, id).attribute("Before"), Some(start.as_str()));
}

/// The folders are the manager's: the MSI makes none, and deletes them only
/// when the box, cleared at first, is ticked in a full-UI uninstall.
#[test]
fn s10f7_the_data_goes_only_when_its_box_is_ticked() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let boxes: Vec<_> = children(by_id(&doc, "Dialog", "StrataRemoveDlg"), "Control")
        .into_iter()
        .filter(|c| c.attribute("Type") == Some("CheckBox"))
        .collect();
    assert_eq!(boxes.len(), 1, "one checkbox");
    assert_eq!(boxes[0].attribute("CheckBoxValue"), Some("1"));
    let ticked = boxes[0].attribute("Property").expect("its Property");
    let property = by_id(&doc, "Property", ticked);
    assert_eq!(property.attribute("Value"), None, "starts cleared");
    assert_eq!(property.attribute("Secure"), Some("yes"));

    let (command, action) = quiet_exec(&doc, "rd /s /q");
    // Never the framework's own tree around it.
    assert!(
        command.ends_with(r#""[CommonAppDataFolder]private-ai\strata""#),
        "{command}"
    );
    let id = action.attribute("Id").unwrap();
    assert!(runs_in(&doc, id).is_empty(), "the box not ticked");
    let entry = custom(&doc, id);
    assert_eq!(entry.attribute("After"), Some("RemoveFiles"));
    let condition = entry.attribute("Condition").unwrap_or_default();
    let uninstall = |more: &[(&str, &str)]| {
        let base = [("Installed", "1"), ("REMOVE", "ALL"), (ticked, "1")];
        holds(condition, &[&base, more].concat())
    };
    assert!(uninstall(&[("UILevel", "5")]));
    assert!(!uninstall(&[("UILevel", "2")]), "a silent uninstall");
    assert!(
        !uninstall(&[("UILevel", "5"), ("UPGRADINGPRODUCTCODE", "{X}")]),
        "the old half of an upgrade"
    );
    assert!(elements(&doc, "CreateFolder").is_empty());
}

/// As `a_silent_run_never_restarts_the_machine`.
#[test]
fn s10f7_a_silent_run_of_strata_s_msi_never_restarts_the_machine() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let set = by_id(&doc, "SetProperty", "REBOOT");
    assert_eq!(set.attribute("Value"), Some("ReallySuppress"));
    assert_eq!(set.attribute("Condition"), Some("UILevel = 2"));
    assert_eq!(set.attribute("Sequence"), Some("execute"));
    assert_eq!(set.attribute("Before"), Some("CostInitialize"));
}

/// What the text alone shows, on every OS: ASCII for Windows PowerShell 5.1
/// (`ps_code`), an end that never fails the run, no other engine's name.
#[test]
fn s10f7_the_scripts_end_well_and_name_no_other_engine() {
    for script in SCRIPTS {
        let code = ps_code(script);
        assert!(code.ends_with("exit 0"), "{script}: {code}");
        assert!(!code.contains("llama.cpp"), "{script}: {code}");
    }
}
