use super::CARGO_EXES;
use roxmltree::{Document, Node};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the repo root")
        .to_path_buf()
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

const WXS: &str = "installer/private-ai-framework.wxs";

fn elements<'a, 'i>(doc: &'a Document<'i>, tag: &str) -> Vec<Node<'a, 'i>> {
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == tag)
        .collect()
}

fn children<'a, 'i>(node: Node<'a, 'i>, tag: &str) -> Vec<Node<'a, 'i>> {
    node.children()
        .filter(|n| n.is_element() && n.tag_name().name() == tag)
        .collect()
}

/// The manager's own service name, as the manager registers its
/// dispatcher (`MANAGER_SERVICE` in the manager's Windows module).
fn manager_service() -> String {
    let src = read("crates/manager/src/manager/windows.rs");
    let line = src
        .lines()
        .find(|l| l.starts_with("pub const MANAGER_SERVICE: &str = "))
        .expect("MANAGER_SERVICE in the manager's Windows module");
    line.split('"').nth(1).expect("a quoted name").to_string()
}

/// The one `ServiceInstall` of the manager.
fn manager_service_install<'a, 'i>(doc: &'a Document<'i>) -> Node<'a, 'i> {
    let name = manager_service();
    let found: Vec<_> = elements(doc, "ServiceInstall")
        .into_iter()
        .filter(|n| n.attribute("Name") == Some(name.as_str()))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "one ServiceInstall Name=\"{name}\" in the .wxs, found {}",
        found.len()
    );
    found[0]
}

fn component_of<'a, 'i>(node: Node<'a, 'i>) -> Node<'a, 'i> {
    node.ancestors()
        .find(|n| n.is_element() && n.tag_name().name() == "Component")
        .expect("inside a Component")
}

/// The folder a `Shortcut` lands in: WiX names it with the Shortcut's own
/// `Directory` attribute, or with the `Directory` of the component holding
/// it (the shape the Start Menu shortcut uses).
fn shortcut_dir<'a, 'i>(s: Node<'a, 'i>) -> Option<&'a str> {
    s.attribute("Directory").or_else(|| {
        s.ancestors()
            .find(|n| n.is_element() && n.tag_name().name() == "Component")
            .and_then(|c| c.attribute("Directory"))
    })
}

/// The framework's one `Shortcut` that lands in the folder `dir`.
fn shortcut_in<'a, 'i>(doc: &'a Document<'i>, dir: &str) -> Node<'a, 'i> {
    let found: Vec<_> = elements(doc, "Shortcut")
        .into_iter()
        .filter(|s| shortcut_dir(*s) == Some(dir))
        .collect();
    assert_eq!(found.len(), 1, "one Shortcut in folder {dir}");
    found[0]
}

/// The component's key path: the one child marked `KeyPath="yes"`.
fn key_path<'a, 'i>(component: Node<'a, 'i>) -> Node<'a, 'i> {
    let found: Vec<_> = component
        .children()
        .filter(|n| n.is_element() && n.attribute("KeyPath") == Some("yes"))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "one key path in Component {:?}",
        component.attribute("Id")
    );
    found[0]
}

/// The one `Feature` that installs the component `id` (the component
/// nested in it, or a `ComponentRef` naming it), not the features around it.
fn feature_for_component<'a, 'i>(doc: &'a Document<'i>, id: &str) -> Node<'a, 'i> {
    let found: Vec<_> = elements(doc, "Feature")
        .into_iter()
        .filter(|f| {
            f.children().any(|n| {
                n.is_element()
                    && matches!(n.tag_name().name(), "Component" | "ComponentRef")
                    && n.attribute("Id") == Some(id)
            })
        })
        .collect();
    assert_eq!(found.len(), 1, "one feature installs component {id}");
    found[0]
}

/// Whether the component `id` is installed by the feature `Main`:
/// nested in it, referenced by it, or in a group it references. Not by a
/// feature inside it, which the user can leave out.
fn in_main_feature(doc: &Document, id: &str) -> bool {
    let Some(main) = elements(doc, "Feature")
        .into_iter()
        .find(|f| f.attribute("Id") == Some("Main"))
    else {
        return false;
    };
    let groups: Vec<&str> = main
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "ComponentGroupRef")
        .filter_map(|n| n.attribute("Id"))
        .collect();
    let in_group = elements(doc, "ComponentGroup")
        .into_iter()
        .filter(|g| g.attribute("Id").is_some_and(|g| groups.contains(&g)))
        .any(|g| {
            g.descendants().any(|n| {
                n.is_element()
                    && matches!(n.tag_name().name(), "Component" | "ComponentRef")
                    && n.attribute("Id") == Some(id)
            })
        });
    in_group
        || main.children().any(|n| {
            n.is_element()
                && matches!(n.tag_name().name(), "Component" | "ComponentRef")
                && n.attribute("Id") == Some(id)
        })
}

// ── SDDL, read as Windows applies it ─────────────────────────────────

/// One ACE of a DACL: its type (`A` allow, `D` deny), flags, access mask
/// and trustee SID.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ace {
    kind: String,
    flags: String,
    mask: u32,
    sid: String,
}

/// A DACL: whether it is protected (inherits nothing from the parent
/// folder) and its ACEs.
#[derive(Debug)]
struct Dacl {
    protected: bool,
    aces: Vec<Ace>,
}

/// The SID behind an SDDL alias, or the SID string itself. Only the
/// aliases that could appear here; any other one fails the test so it
/// is looked up rather than guessed.
/// learn.microsoft.com/windows/win32/secauthz/sid-strings
fn sid_of(s: &str) -> String {
    if s.starts_with("S-1-") {
        return s.to_string();
    }
    match s {
        "SY" => "S-1-5-18",
        "BA" => "S-1-5-32-544",
        "BU" => "S-1-5-32-545",
        "BG" => "S-1-5-32-546",
        "PU" => "S-1-5-32-547",
        "AU" => "S-1-5-11",
        "WD" => "S-1-1-0",
        "IU" => "S-1-5-4",
        "NU" => "S-1-5-2",
        "SU" => "S-1-5-6",
        "AN" => "S-1-5-7",
        "LS" => "S-1-5-19",
        "NS" => "S-1-5-20",
        "CO" => "S-1-3-0",
        "OW" => "S-1-3-4",
        other => panic!("SDDL alias {other:?} is not known to this test"),
    }
    .to_string()
}

/// The access mask of an SDDL rights string: a hex number or a
/// concatenation of two-letter rights.
/// learn.microsoft.com/windows/win32/secauthz/ace-strings (file rights
/// FA/FR/FW/FX, the generic rights mapped to them for files, the
/// standard rights and the directory-service letters, which are the
/// same low bits on a file).
fn mask_of(rights: &str) -> u32 {
    if let Some(hex) = rights
        .strip_prefix("0x")
        .or_else(|| rights.strip_prefix("0X"))
    {
        return u32::from_str_radix(hex, 16).expect("hex rights");
    }
    assert!(rights.len().is_multiple_of(2), "rights {rights:?}");
    (0..rights.len())
        .step_by(2)
        .map(|i| match &rights[i..i + 2] {
            "FA" | "GA" => 0x001F_01FF,
            "FR" | "GR" => 0x0012_0089,
            "FW" | "GW" => 0x0012_0116,
            "FX" | "GX" => 0x0012_00A0,
            "SD" => 0x0001_0000,
            "RC" => 0x0002_0000,
            "WD" => 0x0004_0000,
            "WO" => 0x0008_0000,
            "CC" => 0x1,
            "DC" => 0x2,
            "LC" => 0x4,
            "SW" => 0x8,
            "RP" => 0x10,
            "WP" => 0x20,
            "DT" => 0x40,
            "LO" => 0x80,
            "CR" => 0x100,
            other => panic!("SDDL right {other:?} is not known to this test"),
        })
        .fold(0, |a, b| a | b)
}

fn dacl(sddl: &str) -> Dacl {
    let d = sddl
        .find("D:")
        .unwrap_or_else(|| panic!("no DACL in {sddl:?}"));
    let rest = &sddl[d + 2..];
    let open = rest.find('(').unwrap_or(rest.len());
    // A SACL after the DACL would start with S:, never inside the flags.
    let flags = &rest[..open];
    let mut aces = Vec::new();
    let mut body = &rest[open..];
    while let Some(stripped) = body.strip_prefix('(') {
        let close = stripped.find(')').expect("ACE closed");
        let fields: Vec<&str> = stripped[..close].split(';').collect();
        assert_eq!(fields.len(), 6, "ACE {:?}", &stripped[..close]);
        aces.push(Ace {
            kind: fields[0].to_string(),
            flags: fields[1].to_string(),
            mask: mask_of(fields[2]),
            sid: sid_of(fields[5]),
        });
        body = &stripped[close + 1..];
    }
    Dacl {
        protected: flags.contains('P'),
        aces,
    }
}

const SYSTEM: &str = "S-1-5-18";
const ADMINISTRATORS: &str = "S-1-5-32-544";
const USERS: &str = "S-1-5-32-545";
/// `NT SERVICE\ALL SERVICES`: every service process, the instances'
/// virtual accounts `NT SERVICE\llama.cpp_<id>` included.
const ALL_SERVICES: &str = "S-1-5-80-0";
/// Full control (`FA`).
const FULL: u32 = 0x001F_01FF;
/// Read and execute: `FILE_GENERIC_READ | FILE_GENERIC_EXECUTE`.
const READ: u32 = 0x0012_00A9;
/// Modify: read, write, execute and delete, no `WRITE_DAC` /
/// `WRITE_OWNER` / `FILE_DELETE_CHILD`.
const MODIFY: u32 = 0x0013_01BF;
/// Every bit that changes a file or folder: write data / add file,
/// append / add subdirectory, write EA, delete child, write attributes,
/// delete, write DAC, write owner.
const WRITE_BITS: u32 = 0x2 | 0x4 | 0x10 | 0x40 | 0x100 | 0x0001_0000 | 0x0004_0000 | 0x0008_0000;

impl Dacl {
    /// What `sid` is allowed on this folder and on everything created in
    /// it: the allow ACEs that apply to the folder (not inherit-only) and
    /// are inherited by files and subfolders (OI and CI).
    fn granted(&self, sid: &str) -> u32 {
        self.aces
            .iter()
            .filter(|a| a.kind == "A" && a.sid == sid)
            .filter(|a| a.flags.contains("OI") && a.flags.contains("CI") && !a.flags.contains("IO"))
            .fold(0, |m, a| m | a.mask)
    }

    /// The trustees any allow ACE gives a write bit to.
    fn writers(&self) -> Vec<String> {
        let mut w: Vec<String> = self
            .aces
            .iter()
            .filter(|a| a.kind == "A" && a.mask & WRITE_BITS != 0)
            .map(|a| a.sid.clone())
            .collect();
        w.sort();
        w.dedup();
        w
    }

    fn names(&self, sid: &str) -> bool {
        self.aces.iter().any(|a| a.sid == sid)
    }
}

#[test]
fn sddl_reads_aliases_hex_and_protection() {
    let d = dacl("O:SYG:SYD:PAI(A;OICI;FA;;;SY)(A;OICI;0x1301bf;;;S-1-5-80-0)(A;OICI;FRFX;;;BU)");
    assert!(d.protected);
    assert_eq!(d.granted(SYSTEM), FULL);
    assert_eq!(d.granted(ALL_SERVICES), MODIFY);
    assert_eq!(d.granted(USERS), READ);
    assert_eq!(
        d.writers(),
        vec![SYSTEM.to_string(), ALL_SERVICES.to_string()]
    );
    assert!(!dacl("D:AI(A;OICI;FA;;;SY)").protected);
    // Inherit-only does not reach the folder itself.
    assert_eq!(dacl("D:P(A;OICIIO;FA;;;BU)").granted(USERS), 0);
}

// ── Staging: the framework's programs ────────────────────────────────

/// The staged executables are the manager, the command line, the
/// web service and the gateway: the manager's service runs it (`serve`), and so do the
/// instances' services (`run-instance <id>`), by the path of the running
/// manager. No `pai-config.exe`: the GUI is retired (ARCHITECTURE.md,
/// "Removing pai-config", slice GR4).
#[test]
fn cargo_exes_stage_the_programs_and_no_gui() {
    let programs = [
        "pai-manager.exe",
        "pai.exe",
        "pai-bff.exe",
        "pai-gateway.exe",
    ];
    assert_eq!(CARGO_EXES, programs);
    assert!(
        !CARGO_EXES.contains(&"pai-config.exe"),
        "the package still stages the retired GUI: {CARGO_EXES:?}"
    );
}

/// The Windows package phase stages the list above, not one
/// hard-coded configurator.
#[test]
fn the_windows_package_stages_every_cargo_exe() {
    let package = read("xtask/src/windows/package.rs");
    assert!(
        package.contains("CARGO_EXES"),
        "xtask/src/windows/package.rs does not stage msi::CARGO_EXES"
    );
    assert!(
        !package.contains(r#"r"cargo-target\release\pai-config.exe""#),
        "xtask/src/windows/package.rs still stages pai-config.exe alone"
    );
}

/// The MSI carries no trace of the retired GUI: the text names no
/// `pai-config` and no configurator, in a component, a dialog, a
/// description or a comment (ARCHITECTURE.md, "Removing pai-config",
/// slice GR4). An install over an older version loses the old
/// `pai-config.exe` to MajorUpgrade, which removes the previous product
/// first.
#[test]
fn the_msi_carries_no_trace_of_the_retired_gui() {
    let text = read(WXS);
    for gone in ["pai-config", "configurator"] {
        assert!(
            !text.to_lowercase().contains(gone),
            "private-ai-framework.wxs still names {gone}"
        );
    }
}

/// The Start Menu shortcut opens the web UI: `pai.exe` with argument
/// `web`, `Show="minimized"` so the console never covers the desktop
/// (`pai web` reads `[Bff] Listen` at each click). Its Name and
/// Description come from the MSI's own text and name the web UI, never
/// the retired configurator.
#[test]
fn the_start_menu_shortcut_opens_the_web_ui() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    // The count moved to `the_two_shortcuts_are_the_only_icons`: DS1 adds
    // the desktop icon beside this one.
    let s = shortcut_in(&doc, "StartMenuDir");
    assert_eq!(s.attribute("Target"), Some("[BINFOLDER]pai.exe"));
    assert_eq!(s.attribute("Arguments"), Some("web"));
    assert_eq!(s.attribute("Show"), Some("minimized"));
    for attr in ["Name", "Description"] {
        let text = s
            .attribute(attr)
            .unwrap_or_else(|| panic!("the shortcut has no {attr}"));
        assert!(
            !text.to_lowercase().contains("config"),
            "the shortcut's {attr} names the configurator: {text}"
        );
    }
}

/// DS1: the desktop icon is the Start Menu shortcut in the user's desktop
/// folder: `pai.exe` with `web`, minimized so the console it runs from
/// never covers the desktop, and named the same.
#[test]
fn the_desktop_shortcut_opens_the_web_ui_minimized() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let start = shortcut_in(&doc, "StartMenuDir");
    let desk = shortcut_in(&doc, "DesktopFolder");
    for (attr, want) in [
        ("Target", "[BINFOLDER]pai.exe"),
        ("Arguments", "web"),
        ("Show", "minimized"),
        ("WorkingDirectory", "BINFOLDER"),
        ("Icon", "llama.ico"),
    ] {
        assert_eq!(
            desk.attribute(attr),
            Some(want),
            "the desktop shortcut's {attr}"
        );
    }
    let name = desk
        .attribute("Name")
        .expect("the desktop shortcut has a Name");
    assert_eq!(name, "Private AI Framework", "the icon's words");
    assert_eq!(
        desk.attribute("Name"),
        start.attribute("Name"),
        "the desktop icon is named as the Start Menu one"
    );
    for attr in ["WorkingDirectory", "Icon"] {
        assert_eq!(
            desk.attribute(attr),
            start.attribute(attr),
            "the desktop shortcut's {attr} is the Start Menu one's"
        );
    }
}

/// DS1: the desktop folder is a WiX standard directory, the way
/// `ProgramMenuFolder` is for the Start Menu icon (WiX's
/// `StandardDirectoryType` names `DesktopFolder`): Windows Installer
/// resolves it to the current user's desktop, and to the All Users desktop
/// when the package runs per-machine (`DesktopFolder` property).
#[test]
fn the_desktop_folder_is_a_standard_directory() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    assert!(
        elements(&doc, "StandardDirectory")
            .into_iter()
            .any(|d| d.attribute("Id") == Some("DesktopFolder")),
        "no StandardDirectory Id=\"DesktopFolder\""
    );
}

/// DS1: ICE38 and ICE43: a component installed under the user's profile,
/// and any component with a non-advertised shortcut, must use a registry
/// value under HKCU as its key path, and each icon needs a value of its
/// own: sharing one makes the second icon a component Windows Installer
/// already sees as installed for the next user.
#[test]
fn the_desktop_shortcut_component_is_per_user() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let start = component_of(shortcut_in(&doc, "StartMenuDir"));
    let desk = component_of(shortcut_in(&doc, "DesktopFolder"));
    assert_ne!(
        desk.attribute("Id"),
        start.attribute("Id"),
        "the desktop icon is not its own component"
    );
    let key = key_path(desk);
    assert_eq!(
        key.tag_name().name(),
        "RegistryValue",
        "ICE38: the key path is not a registry value"
    );
    assert_eq!(key.attribute("Root"), Some("HKCU"), "ICE38: HKCU");
    assert_eq!(key.attribute("Key"), Some(r"Software\private-ai"));
    assert_ne!(
        key.attribute("Name"),
        key_path(start).attribute("Name"),
        "the desktop key path reuses the Start Menu's value"
    );
    assert_ne!(
        key.attribute("Name"),
        Some("SystemPath"),
        "the desktop key path reuses the PATH entry's value"
    );
}

/// DS1: the desktop icon goes with its component on uninstall (the Shortcut
/// row is removed with the component), and the component asks to remove no
/// folder: `DesktopFolder` is the Public Desktop, not ours, and a
/// `RemoveFolder` there could delete it should it be empty. The Start Menu
/// component, whose folder is the product's own, keeps its `RemoveFolder` on
/// `StartMenuDir`.
#[test]
fn the_desktop_shortcut_is_removed_on_uninstall() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let desk = component_of(shortcut_in(&doc, "DesktopFolder"));
    assert!(
        children(desk, "RemoveFolder").is_empty(),
        "the desktop component removes a folder on uninstall: the Public Desktop is not ours"
    );
    let start = component_of(shortcut_in(&doc, "StartMenuDir"));
    let removed: Vec<_> = children(start, "RemoveFolder")
        .into_iter()
        .filter(|r| r.attribute("On") == Some("uninstall"))
        .collect();
    assert_eq!(
        removed.len(),
        1,
        "the Start Menu component keeps its RemoveFolder"
    );
    let target = removed[0]
        .attribute("Directory")
        .unwrap_or_else(|| start.attribute("Directory").unwrap_or_default());
    assert_eq!(
        target, "StartMenuDir",
        "the Start Menu folder removed on uninstall"
    );
}

/// DS1: the desktop icon is in a feature that is on by default (`Level="1"`),
/// like the Start Menu's, so a plain install puts the icon there.
#[test]
fn the_desktop_shortcut_installs_by_default() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let desk = component_of(shortcut_in(&doc, "DesktopFolder"));
    let id = desk
        .attribute("Id")
        .expect("the desktop component has an Id");
    let feature = feature_for_component(&doc, id);
    assert_eq!(feature.attribute("Level"), Some("1"), "on by default");
}

/// DS1: the two icons are the only shortcuts the framework's MSI creates,
/// one in each folder (llama.cpp's MSI creates none:
/// `the_engine_msi_holds_nothing_of_the_framework`).
#[test]
fn the_two_shortcuts_are_the_only_icons() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let mut dirs: Vec<String> = elements(&doc, "Shortcut")
        .into_iter()
        .map(|s| shortcut_dir(s).unwrap_or_default().to_string())
        .collect();
    dirs.sort();
    assert_eq!(dirs, ["DesktopFolder", "StartMenuDir"], "{dirs:?}");
}

/// DS1: the removal page's summary names everything the uninstall takes
/// away, so it names the desktop icon beside the programs, the PATH entry
/// and the Start Menu shortcut.
#[test]
fn the_removal_dialog_names_the_desktop_icon() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let body = control_in(&doc, "LlamaRemoveDlg", "Text")
        .attribute("Text")
        .expect("the summary has a Text");
    let lower = body.to_lowercase();
    for word in ["program", "path entry", "start menu", "desktop"] {
        assert!(lower.contains(word), "{body:?} names no {word}");
    }
}

/// Already true: the build phase compiles the manager with the
/// configurator on every OS, so it is in cargo's release dir for the
/// package phase.
#[test]
fn the_build_compiles_the_manager_with_the_configurator() {
    let build = read("xtask/src/common/configurator.rs");
    assert!(
        build.contains(r#""pai-manager""#),
        "common/configurator.rs no longer builds pai-manager"
    );
}

// ── The manager's executable and its service ─────────────────────────

/// Windows Installer needs the service's executable as the key path of
/// the component that installs the service (ServiceInstall table,
/// `Component_`): `pai-manager.exe` is left out of the harvest of `bin\`
/// and declared in that component instead, never twice.
#[test]
fn the_manager_exe_is_not_harvested() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let bin = elements(&doc, "Files")
        .into_iter()
        .find(|f| f.attribute("Directory") == Some("BINFOLDER"))
        .expect("the harvest of bin\\");
    let excluded: Vec<&str> = children(bin, "Exclude")
        .into_iter()
        .filter_map(|e| e.attribute("Files"))
        .collect();
    assert!(
        excluded
            .iter()
            .any(|f| f.ends_with(r"\bin\pai-manager.exe")),
        "bin\\pai-manager.exe is still harvested: Exclude {excluded:?}"
    );
}

#[test]
fn the_manager_exe_is_the_key_path_of_its_service_component() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let files: Vec<_> = elements(&doc, "File")
        .into_iter()
        .filter(|f| {
            f.attribute("Source")
                .is_some_and(|s| s.ends_with(r"\bin\pai-manager.exe"))
        })
        .collect();
    assert_eq!(files.len(), 1, "one File for bin\\pai-manager.exe");
    let file = files[0];
    assert!(
        file.attribute("Source")
            .is_some_and(|s| s.starts_with("$(var.StagingDir)")),
        "{:?}",
        file.attribute("Source")
    );
    assert_eq!(file.attribute("KeyPath"), Some("yes"));
    let component = component_of(file);
    assert_eq!(
        file.attribute("Directory")
            .or_else(|| component.attribute("Directory")),
        Some("BINFOLDER")
    );
    let install = manager_service_install(&doc);
    assert_eq!(
        component_of(install).attribute("Id"),
        component.attribute("Id"),
        "the ServiceInstall is not in pai-manager.exe's component"
    );
}

/// LocalSystem (the manager creates, starts and deletes the instances'
/// services and owns `%ProgramData%\private-ai\config`), its own
/// process, started at boot, `pai-manager serve`. No password: the
/// StartName of LocalSystem is null (ServiceInstall table).
#[test]
fn the_manager_service_runs_serve_as_local_system_at_boot() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let s = manager_service_install(&doc);
    assert_eq!(s.attribute("Type"), Some("ownProcess"));
    assert_eq!(s.attribute("Start"), Some("auto"));
    assert_eq!(s.attribute("ErrorControl"), Some("normal"));
    assert_eq!(s.attribute("Arguments"), Some("serve"));
    assert!(
        matches!(s.attribute("Account"), None | Some("LocalSystem")),
        "Account {:?}",
        s.attribute("Account")
    );
    assert_eq!(s.attribute("Password"), None);
    assert_ne!(s.attribute("Interactive"), Some("yes"));
    // A service that did not install fails the install (Vital, yes by default).
    assert_ne!(s.attribute("Vital"), Some("no"));
}

/// The names Services (services.msc) shows: system text in English,
/// the display name the Linux unit's Description.
#[test]
fn the_manager_service_has_an_english_display_name_and_description() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let s = manager_service_install(&doc);
    assert_eq!(
        s.attribute("DisplayName"),
        Some("Private AI Framework manager")
    );
    let description = s.attribute("Description").unwrap_or_default();
    assert!(description.len() > 20, "Description {description:?}");
    assert!(description.is_ascii(), "Description {description:?}");
    assert!(
        !description.contains('\u{2014}'),
        "em-dash in {description:?}"
    );
    assert_ne!(s.attribute("EraseDescription"), Some("yes"));
}

/// The counterpart of the Linux unit's `Restart=on-failure`: a crashed
/// manager comes back, or the pipe is gone until the next boot.
#[test]
fn the_manager_service_restarts_after_a_failure() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let s = manager_service_install(&doc);
    assert_restarts_through_util_service_config(s, &manager_service());
}

/// Started at the end of the install, stopped before its files are
/// replaced or removed (install covers the new product of an upgrade and
/// a repair; uninstall the old product of an upgrade), deleted on
/// uninstall. The SCM stops it: nothing kills it.
#[test]
fn the_manager_service_starts_on_install_stops_on_both_and_goes_on_uninstall() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let name = manager_service();
    let controls: Vec<_> = elements(&doc, "ServiceControl")
        .into_iter()
        .filter(|c| c.attribute("Name") == Some(name.as_str()))
        .collect();
    assert_eq!(controls.len(), 1, "one ServiceControl Name=\"{name}\"");
    let c = controls[0];
    assert_eq!(c.attribute("Start"), Some("install"));
    assert_eq!(c.attribute("Stop"), Some("both"));
    assert_eq!(c.attribute("Remove"), Some("uninstall"));
    assert_ne!(c.attribute("Wait"), Some("no"));
    let install = manager_service_install(&doc);
    assert_eq!(
        component_of(c).attribute("Id"),
        component_of(install).attribute("Id")
    );
}

#[test]
fn the_manager_service_is_part_of_the_main_feature() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let component = component_of(manager_service_install(&doc));
    let id = component.attribute("Id").expect("the component has an Id");
    assert!(in_main_feature(&doc, id), "component {id} is not in Main");
}

// ── Removing the instances' services ─────────────────────────────────

/// The SCM services `llama.cpp_<id>` are the manager's, created at run
/// time, so Windows Installer does not know them: `pai-manager
/// uninstall-services` stops and deletes them (deferred, as LocalSystem)
/// whenever the manager's files are removed or repaired, after the
/// manager has stopped and before the files go. That includes the old
/// product's removal in an upgrade: the new manager recreates them from
/// the instances on disk when it starts (and starts those set to start
/// at boot), so the config and the instances are kept. A failure never
/// rolls the uninstall back.
#[test]
fn the_instance_services_are_removed_before_the_files() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let set: Vec<_> = elements(&doc, "SetProperty")
        .into_iter()
        .filter(|s| {
            s.attribute("Value")
                .is_some_and(|v| v.contains(r#"[BINFOLDER]pai-manager.exe" uninstall-services"#))
        })
        .collect();
    assert_eq!(
        set.len(),
        1,
        "one SetProperty running pai-manager.exe uninstall-services"
    );
    let set = set[0];
    let id = set.attribute("Id").expect("SetProperty Id");
    assert_eq!(set.attribute("Sequence"), Some("execute"));
    assert_eq!(set.attribute("Before"), Some(id));
    let ca = elements(&doc, "CustomAction")
        .into_iter()
        .find(|c| c.attribute("Id") == Some(id))
        .unwrap_or_else(|| panic!("CustomAction {id}"));
    starter::assert_starts_through_its_library(ca);
    assert_eq!(ca.attribute("Execute"), Some("deferred"));
    assert_eq!(ca.attribute("Impersonate"), Some("no"));
    assert_eq!(ca.attribute("Return"), Some("ignore"));
    let custom = elements(&doc, "Custom")
        .into_iter()
        .find(|c| c.attribute("Action") == Some(id))
        .unwrap_or_else(|| panic!("Custom Action=\"{id}\" in a sequence"));
    assert_eq!(
        custom.parent_element().map(|p| p.tag_name().name()),
        Some("InstallExecuteSequence")
    );
    let anchored = matches!(
        (custom.attribute("After"), custom.attribute("Before")),
        (Some("StopServices" | "DeleteServices"), None)
            | (None, Some("DeleteServices" | "RemoveFiles"))
    );
    assert!(
        anchored,
        "{id} must run after StopServices and before RemoveFiles: After {:?} Before {:?}",
        custom.attribute("After"),
        custom.attribute("Before")
    );
    let condition = custom.attribute("Condition").unwrap_or_default();
    assert!(
        condition.contains(r#"REMOVE~="ALL""#),
        "Condition {condition:?}"
    );
    assert!(condition.contains("REINSTALL"), "Condition {condition:?}");
    assert!(
        !condition.contains("UPGRADINGPRODUCTCODE"),
        "the old product of an upgrade removes them too: {condition:?}"
    );
}

// ── pai, the command line ────────────────────────────────────────────

/// `pai.exe`, the console command line, is staged into `bin\` beside
/// the GUI and the manager.
#[test]
fn cargo_exes_stage_the_command_line_beside_the_configurator() {
    assert!(
        CARGO_EXES.contains(&"pai.exe"),
        "pai.exe not in {CARGO_EXES:?}"
    );
}

/// `pai.exe` is a component of its own, left out of the harvest of `bin\`:
/// the user chooses the command line, and the icons, which run it, bring it
/// with them (`features.rs`).
#[test]
fn the_command_line_is_its_own_component() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let bin = elements(&doc, "Files")
        .into_iter()
        .find(|f| f.attribute("Directory") == Some("BINFOLDER"))
        .expect("the harvest of bin\\");
    assert!(
        children(bin, "Exclude").into_iter().any(|e| e
            .attribute("Files")
            .is_some_and(|f| f.ends_with(r"\bin\pai.exe"))),
        "bin\\pai.exe is still harvested"
    );
    let files: Vec<_> = elements(&doc, "File")
        .into_iter()
        .filter(|f| {
            f.attribute("Source")
                .is_some_and(|s| s.ends_with(r"\bin\pai.exe"))
        })
        .collect();
    assert_eq!(files.len(), 1, "one File for bin\\pai.exe");
    assert_eq!(files[0].attribute("KeyPath"), Some("yes"));
    assert_eq!(component_of(files[0]).attribute("Id"), Some("PaiExe"));
}

/// Already true, kept so: `bin\` (where `pai` now is) is appended to
/// the machine PATH by a feature that is on by default, and removed
/// again on uninstall (not Permanent), so `pai` runs from any console.
#[test]
fn bin_is_appended_to_the_machine_path_until_uninstall() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let path: Vec<_> = elements(&doc, "Environment")
        .into_iter()
        .filter(|e| e.attribute("Name") == Some("PATH"))
        .collect();
    assert_eq!(path.len(), 1, "one Environment Name=\"PATH\"");
    let env = path[0];
    for (attr, want) in [
        ("Value", "[BINFOLDER]"),
        ("Part", "last"),
        ("Action", "set"),
        ("System", "yes"),
    ] {
        assert_eq!(env.attribute(attr), Some(want), "{attr}");
    }
    assert_ne!(env.attribute("Permanent"), Some("yes"));
    let component = component_of(env).attribute("Id").expect("component id");
    let feature = elements(&doc, "Feature")
        .into_iter()
        .find(|f| {
            children(*f, "ComponentRef")
                .into_iter()
                .any(|r| r.attribute("Id") == Some(component))
        })
        .expect("a feature installs the PATH component");
    assert_eq!(feature.attribute("Level"), Some("1"), "on by default");
}

/// The graceful stop runs `pai.exe control stop` (GR7b: the snapshot of the
/// conversation first, then llama-server, through the manager: `control` is
/// any interactive user's). `stop-and-close` is retired with the GUI it
/// closed, so the word is nowhere in the script, comments included, and no
/// wait is left for a GUI's exit (the final Stop-Process ends an older GUI).
/// The fallback to `pai-config.exe` serves only an upgrade: this MSI ships no GUI (slice GR4), and an older install's running GUI
/// must be stopped before MajorUpgrade removes its files. No fallback to
/// the 2.4 configurator: llama.cpp's MSI, installed first, removes a 2.4
/// install, so none is left to stop.
#[test]
fn the_graceful_stop_runs_pai_and_an_older_install_s_gui() {
    let stopper = read("installer/msi-stop-processes.ps1");
    let assignments: Vec<&str> = stopper
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("$exe = Join-Path $bin "))
        .collect();
    let want = [
        "$exe = Join-Path $bin 'pai.exe'",
        "if (-not (Test-Path -LiteralPath $exe)) { $exe = Join-Path $bin 'pai-config.exe' }",
    ];
    assert!(
        !stopper.contains(concat!("llama-cpp", "-config.exe")),
        "the stopper still falls back to the 2.4 configurator"
    );
    assert_eq!(assignments, want, "{stopper}");
    let start = stopper
        .lines()
        .find(|l| l.contains("Start-Process"))
        .expect("the graceful stop's Start-Process");
    assert!(
        start.contains("-FilePath $exe -ArgumentList 'control', 'stop' -WindowStyle"),
        "{start}"
    );
    assert!(
        !stopper.contains("stop-and-close"),
        "the script still names the retired `stop-and-close`"
    );
    assert!(
        !stopper.contains("$deadline"),
        "the script still waits for a GUI's exit: `control stop` sends no close signal"
    );
}

/// A `pai` running from the installed `bin\` (a benchmark in a console)
/// holds `pai.exe`: it is stopped with the framework's other programs.
/// `pai-config` stays in the list for an upgrade: an older install's GUI
/// must be stopped before MajorUpgrade removes its files.
#[test]
fn the_process_stopper_stops_a_running_pai() {
    let stopper = read("installer/msi-stop-processes.ps1");
    let get = stopper
        .lines()
        .find(|l| l.contains("Get-Process -Name"))
        .expect("the stopper's Get-Process");
    let names: Vec<&str> = get
        .split("-Name")
        .nth(1)
        .and_then(|r| r.split("-ErrorAction").next())
        .unwrap_or_default()
        .split(',')
        .map(|n| n.trim().trim_matches('\''))
        .collect();
    assert!(names.contains(&"pai"), "{get}");
    assert!(names.contains(&"pai-config"), "{get}");
}

/// The framework's MSI replaces only its own executables: the one a user
/// runs (`pai`) and the legacy GUI of an older install (`pai-config`,
/// stopped only so MajorUpgrade can remove its files) are the stopper's,
/// the two services (`pai-manager`, `pai-bff`) the SCM's. llama-server is
/// not in the framework's `bin\` any more: it is llama.cpp's, in its own
/// install folder, run by the instance services, which the framework's
/// `pai-manager uninstall-services` and llama.cpp's own MSI stop. Nor is
/// release 2.4's configurator: llama.cpp's MSI removes a 2.4 install
/// before this one runs. So the stopper names exactly `pai` and
/// `pai-config`, and no line of its code names llama-server.
#[test]
fn the_process_stopper_stops_only_the_framework_s_user_programs() {
    let stopper = read("installer/msi-stop-processes.ps1");
    let get = stopper
        .lines()
        .find(|l| l.contains("Get-Process -Name"))
        .expect("the stopper's Get-Process");
    let names: Vec<&str> = get
        .split("-Name")
        .nth(1)
        .and_then(|r| r.split("-ErrorAction").next())
        .unwrap_or_default()
        .split(',')
        .map(|n| n.trim().trim_matches('\''))
        .collect();
    assert_eq!(names, ["pai", "pai-config"], "{get}");
    let code: Vec<&str> = stopper
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    let code = code.join("\n");
    assert!(
        !code.to_lowercase().contains("llama-server"),
        "the stopper still looks for llama-server:\n{code}"
    );
    let header: Vec<&str> = stopper
        .lines()
        .take_while(|l| l.trim_start().starts_with('#'))
        .collect();
    let header = header.join("\n");
    assert!(
        !header.contains("and llama-server"),
        "the header still says it stops llama-server:\n{header}"
    );
}

/// Already true, kept so: the process stopper stops the user's programs,
/// never the manager, whose service the SCM stops
/// (ServiceControl); and it stays immediate, before InstallValidate.
#[test]
fn the_process_stopper_leaves_the_manager_to_the_scm() {
    let stopper = read("installer/msi-stop-processes.ps1");
    let get = stopper
        .lines()
        .find(|l| l.contains("Get-Process -Name"))
        .expect("the stopper's Get-Process");
    assert!(!get.contains("pai-manager"), "{get}");
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ca = elements(&doc, "CustomAction")
        .into_iter()
        .find(|c| c.attribute("Id") == Some("StopProcesses"))
        .expect("StopProcesses");
    assert_eq!(ca.attribute("Execute"), Some("immediate"));
    let custom = elements(&doc, "Custom")
        .into_iter()
        .find(|c| c.attribute("Action") == Some("StopProcesses"))
        .expect("StopProcesses sequenced");
    assert_eq!(custom.attribute("Before"), Some("InstallValidate"));
}

// ── pai-bff, the web service ─────────────────────────────────────────

/// The bff's SCM service, the Linux unit's name without `.service`.
const BFF_SERVICE: &str = "private-ai-bff";

/// The one `ServiceInstall` of the bff.
fn bff_service_install<'a, 'i>(doc: &'a Document<'i>) -> Node<'a, 'i> {
    let found: Vec<_> = elements(doc, "ServiceInstall")
        .into_iter()
        .filter(|n| n.attribute("Name") == Some(BFF_SERVICE))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "one ServiceInstall Name=\"{BFF_SERVICE}\" in the .wxs, found {}",
        found.len()
    );
    found[0]
}

/// `pai-bff.exe` is staged into `bin\` from cargo's release dir, beside
/// the manager.
#[test]
fn cargo_exes_stage_the_bff_beside_the_manager() {
    assert!(
        CARGO_EXES.contains(&"pai-bff.exe"),
        "pai-bff.exe not in {CARGO_EXES:?}"
    );
}

/// As for the manager: the service's executable is the key path of the
/// component that installs the service, so `pai-bff.exe` is left out of
/// the harvest of `bin\` and declared once, there.
#[test]
fn the_bff_exe_is_not_harvested() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let bin = elements(&doc, "Files")
        .into_iter()
        .find(|f| f.attribute("Directory") == Some("BINFOLDER"))
        .expect("the harvest of bin\\");
    let excluded: Vec<&str> = children(bin, "Exclude")
        .into_iter()
        .filter_map(|e| e.attribute("Files"))
        .collect();
    assert!(
        excluded.iter().any(|f| f.ends_with(r"\bin\pai-bff.exe")),
        "bin\\pai-bff.exe is still harvested: Exclude {excluded:?}"
    );
}

#[test]
fn the_bff_exe_is_the_key_path_of_its_own_service_component() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let files: Vec<_> = elements(&doc, "File")
        .into_iter()
        .filter(|f| {
            f.attribute("Source")
                .is_some_and(|s| s.ends_with(r"\bin\pai-bff.exe"))
        })
        .collect();
    assert_eq!(files.len(), 1, "one File for bin\\pai-bff.exe");
    let file = files[0];
    assert!(
        file.attribute("Source")
            .is_some_and(|s| s.starts_with("$(var.StagingDir)")),
        "{:?}",
        file.attribute("Source")
    );
    assert_eq!(file.attribute("KeyPath"), Some("yes"));
    let component = component_of(file);
    assert_eq!(
        file.attribute("Directory")
            .or_else(|| component.attribute("Directory")),
        Some("BINFOLDER")
    );
    let install = bff_service_install(&doc);
    assert_eq!(
        component_of(install).attribute("Id"),
        component.attribute("Id"),
        "the ServiceInstall is not in pai-bff.exe's component"
    );
    assert_ne!(
        component.attribute("Id"),
        component_of(manager_service_install(&doc)).attribute("Id"),
        "the bff has a component of its own, not the manager's"
    );
}

/// Its own process, started at boot, `pai-bff service` (the entry that
/// hands the process to the service dispatcher), as its virtual account
/// `NT SERVICE\private-ai-bff`, the way the instances run as `NT
/// SERVICE\llama.cpp_<id>`: it then carries the same `NT SERVICE\ALL
/// SERVICES` read on `config\` (where `bff.ini` is) that the instances
/// rely on. CreateService (lpServiceStartName): "If the service is
/// configured to use a virtual account, specify the name as NT
/// SERVICE\ServiceName"; lpPassword: "If the account name ... is the name
/// of a managed service account or virtual account name, the lpPassword
/// parameter must be NULL". The ServiceInstall table's StartName and
/// Password are CreateService's parameters.
#[test]
fn the_bff_service_runs_service_as_its_virtual_account_at_boot() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let s = bff_service_install(&doc);
    assert_eq!(s.attribute("Type"), Some("ownProcess"));
    assert_eq!(s.attribute("Start"), Some("auto"));
    assert_eq!(s.attribute("ErrorControl"), Some("normal"));
    assert_eq!(s.attribute("Arguments"), Some("service"));
    assert_eq!(
        s.attribute("Account"),
        Some(format!(r"NT SERVICE\{BFF_SERVICE}").as_str())
    );
    assert_eq!(s.attribute("Password"), None, "no password: NULL");
    assert_ne!(s.attribute("Interactive"), Some("yes"));
    assert_ne!(s.attribute("Vital"), Some("no"));
}

/// The names Services shows, in English: the display name the Linux
/// unit's Description (linux/system_files.rs).
#[test]
fn the_bff_service_has_an_english_display_name_and_description() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let s = bff_service_install(&doc);
    assert_eq!(
        s.attribute("DisplayName"),
        Some("Private AI Framework web service")
    );
    let description = s.attribute("Description").unwrap_or_default();
    assert!(description.len() > 20, "Description {description:?}");
    assert!(description.is_ascii(), "Description {description:?}");
    assert!(
        !description.contains('\u{2014}'),
        "em-dash in {description:?}"
    );
    assert_ne!(s.attribute("EraseDescription"), Some("yes"));
}

/// The counterpart of the Linux unit's `Restart=on-failure`.
#[test]
fn the_bff_service_restarts_after_a_failure() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let s = bff_service_install(&doc);
    assert_restarts_through_util_service_config(s, BFF_SERVICE);
}

const UTIL_NS: &str = "http://wixtoolset.org/schemas/v4/wxs/util";

/// The service's failure actions come from the Util extension's
/// `util:ServiceConfig`, nested in its `ServiceInstall`: restart on every
/// failure after 5 s, the count back to zero after a day without one.
/// Not the built-in `ServiceConfigFailureActions`: its
/// MsiServiceConfigFailureActions opens the service without
/// SERVICE_START, which a restart action needs, so the install fails
/// with error 1939 (a modal Retry/Cancel under basic UI: the fourth
/// Windows CI run hung on it). The Util custom action opens it with
/// SERVICE_CHANGE_CONFIG | SERVICE_START.
fn assert_restarts_through_util_service_config(s: Node, name: &str) {
    let configs: Vec<_> = s
        .children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "ServiceConfig"
                && n.tag_name().namespace() == Some(UTIL_NS)
        })
        .collect();
    assert_eq!(
        configs.len(),
        1,
        "one util:ServiceConfig inside the ServiceInstall of {name}, found {}",
        configs.len()
    );
    let c = configs[0];
    for attr in [
        "FirstFailureActionType",
        "SecondFailureActionType",
        "ThirdFailureActionType",
    ] {
        assert_eq!(c.attribute(attr), Some("restart"), "{name}: {attr}");
    }
    assert_eq!(
        c.attribute("RestartServiceDelayInSeconds"),
        Some("5"),
        "{name}: RestartServiceDelayInSeconds"
    );
    assert_eq!(
        c.attribute("ResetPeriodInDays"),
        Some("1"),
        "{name}: ResetPeriodInDays"
    );
    assert!(
        children(s, "ServiceConfigFailureActions").is_empty(),
        "{name}: a ServiceConfigFailureActions beside util:ServiceConfig"
    );
}

/// Neither MSI uses the built-in failure actions (error 1939, above):
/// the framework's services take `util:ServiceConfig`, and llama.cpp's
/// instance services are created by the manager, not by the MSI.
#[test]
fn no_msi_uses_the_built_in_service_failure_actions() {
    for wxs in [WXS, "installer/llama.cpp.wxs"] {
        let text = read(wxs);
        let doc = Document::parse(&text).expect("the .wxs is XML");
        let found = elements(&doc, "ServiceConfigFailureActions").len();
        assert_eq!(found, 0, "{wxs}: ServiceConfigFailureActions");
    }
}

/// The framework's `Wix` root declares the Util namespace its
/// `util:ServiceConfig` elements are in.
#[test]
fn the_framework_wxs_declares_the_util_namespace() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "Wix");
    assert!(
        root.namespaces()
            .any(|ns| ns.name() == Some("util") && ns.uri() == UTIL_NS),
        "{WXS}: no xmlns:util=\"{UTIL_NS}\" on the Wix root"
    );
}

/// The group whose members may configure, as the manager names it
/// (`PAI_GROUP` in the manager's service module).
fn configure_group() -> String {
    let src = read("crates/manager/src/manager/service.rs");
    let line = src
        .lines()
        .find(|l| l.contains("const PAI_GROUP: &str = "))
        .expect("PAI_GROUP in the manager's service module");
    line.split('"').nth(1).expect("a quoted name").to_string()
}

/// The `util:Group` elements of a document.
fn util_groups<'a, 'i>(doc: &'a Document<'i>) -> Vec<Node<'a, 'i>> {
    doc.descendants()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "Group"
                && n.tag_name().namespace() == Some(UTIL_NS)
        })
        .collect()
}

/// The framework's MSI creates the empty local group `pai`, whose
/// members the manager lets configure (step 10 slice 6b part 2b, as the
/// Linux packages' sysusers.d group): Util's `Group` nested in a
/// component of the feature `Main` is created at install
/// (docs.firegiant.com/wix/schema/util/group/). Local (no `Domain`); an
/// existing `pai` (an earlier install's, or the administrator's own) is
/// taken as it is: no `FailIfExists`, no `UpdateIfExists`, created
/// (`CreateGroup` not "no") and vital (a failed creation fails the
/// install, else nobody could ever configure). Never removed:
/// `RemoveOnUninstall="no"`. Util's default removes the group whenever it
/// exists at uninstall, members or not (`scagroup.cpp`, `RemoveGroup`),
/// and a MajorUpgrade uninstalls the old package, so every upgrade would
/// empty the group the administrator filled. No members are added.
/// The checks every framework group shares, for the `util:Group` named `name`.
fn assert_group_created_empty_and_kept(name: &str) {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let groups: Vec<_> = util_groups(&doc)
        .into_iter()
        .filter(|g| g.attribute("Name") == Some(name))
        .collect();
    assert_eq!(
        groups.len(),
        1,
        "one util:Group named {name} in {WXS}, found {}",
        groups.len()
    );
    let g = groups[0];
    for (attr, refused) in [
        ("RemoveOnUninstall", None),
        ("CreateGroup", Some("no")),
        ("FailIfExists", Some("yes")),
        ("Vital", Some("no")),
    ] {
        match refused {
            None => assert_eq!(g.attribute(attr), Some("no"), "{attr}"),
            Some(bad) => assert_ne!(g.attribute(attr), Some(bad), "{attr}"),
        }
    }
    // Without it WiX 7.0.1 fails the install over a group that exists, so
    // every upgrade: seen on Windows 11, 2026-12-24.
    assert_eq!(g.attribute("UpdateIfExists"), Some("yes"));
    assert_eq!(g.attribute("Domain"), None, "a local group has no Domain");
    assert!(
        g.children().all(|c| !c.is_element()),
        "the group is created empty: {:?}",
        g.children()
            .filter(|c| c.is_element())
            .map(|c| c.tag_name().name())
            .collect::<Vec<_>>()
    );
    let parent = g.parent_element().expect("a parent");
    assert_eq!(
        parent.tag_name().name(),
        "Component",
        "nested in a Component, else it is only a reference"
    );
    let component = parent.attribute("Id").expect("component Id");
    assert!(
        in_main_feature(&doc, component),
        "the component {component} is not installed by the feature Main"
    );
    assert!(
        children(parent, "Condition").is_empty() && parent.attribute("Condition").is_none(),
        "the group's component is conditioned"
    );
    assert!(
        elements(&doc, "User")
            .iter()
            .all(|u| u.tag_name().namespace() != Some(UTIL_NS)),
        "the MSI adds no user to any group"
    );
}

#[test]
fn the_framework_creates_the_local_group_pai_and_never_removes_it() {
    assert_group_created_empty_and_kept(&configure_group());
}

/// AU4 (ARCHITECTURE.md "Unattended clients"): the same for the group of the
/// unattended clients, `pai-automation`, in a component of its own (two
/// groups may not share a key path), so a repair or an upgrade never
/// empties what the administrator filled.
#[test]
fn au4_the_framework_creates_the_local_group_pai_automation_and_never_removes_it() {
    assert_group_created_empty_and_kept("pai-automation");
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let comp = |name: &str| {
        util_groups(&doc)
            .into_iter()
            .find(|g| g.attribute("Name") == Some(name))
            .and_then(|g| g.parent_element())
            .and_then(|c| c.attribute("Id").map(str::to_string))
    };
    assert_ne!(
        comp("pai-automation"),
        comp("pai"),
        "a component of its own"
    );
}

/// The engine's MSI leaves accounts alone: `pai` is the framework's.
#[test]
fn the_engine_msi_creates_no_group() {
    let text = read("installer/llama.cpp.wxs");
    let doc = Document::parse(&text).expect("the .wxs is XML");
    assert!(
        util_groups(&doc).is_empty(),
        "a util:Group in llama.cpp.wxs"
    );
}

/// Started at the end of the install, stopped before its files are
/// replaced or removed, deleted on uninstall, by the SCM.
#[test]
fn the_bff_service_starts_on_install_stops_on_both_and_goes_on_uninstall() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let controls: Vec<_> = elements(&doc, "ServiceControl")
        .into_iter()
        .filter(|c| c.attribute("Name") == Some(BFF_SERVICE))
        .collect();
    assert_eq!(
        controls.len(),
        1,
        "one ServiceControl Name=\"{BFF_SERVICE}\""
    );
    let c = controls[0];
    assert_eq!(c.attribute("Start"), Some("install"));
    assert_eq!(c.attribute("Stop"), Some("both"));
    assert_eq!(c.attribute("Remove"), Some("uninstall"));
    assert_ne!(c.attribute("Wait"), Some("no"));
    assert_eq!(
        component_of(c).attribute("Id"),
        component_of(bff_service_install(&doc)).attribute("Id")
    );
}

/// The web service is the web UI's feature, which the user can leave out.
#[test]
fn the_bff_service_is_part_of_the_web_feature() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let component = component_of(bff_service_install(&doc));
    let id = component.attribute("Id").expect("the component has an Id");
    assert_eq!(
        feature_for_component(&doc, id).attribute("Id"),
        Some("WebFeature")
    );
}

/// The SCM stops the bff (ServiceControl), never the process stopper.
#[test]
fn the_process_stopper_leaves_the_bff_to_the_scm() {
    let stopper = read("installer/msi-stop-processes.ps1");
    assert!(!stopper.contains("pai-bff"), "the stopper names pai-bff");
}

// ── %ProgramData%\private-ai ─────────────────────────────────────────

/// The ids of `%ProgramData%\<root>` (key "") and of its folders `subs`;
/// fails when `root` holds any other folder.
fn data_dirs_in(doc: &Document, root: &str, subs: &[&str]) -> BTreeMap<String, String> {
    let common = elements(doc, "StandardDirectory")
        .into_iter()
        .find(|d| d.attribute("Id") == Some("CommonAppDataFolder"))
        .expect("StandardDirectory CommonAppDataFolder (%ProgramData%)");
    let dir = children(common, "Directory")
        .into_iter()
        .find(|d| d.attribute("Name") == Some(root))
        .unwrap_or_else(|| panic!("Directory Name=\"{root}\" under CommonAppDataFolder"));
    let mut ids = BTreeMap::new();
    ids.insert(String::new(), dir.attribute("Id").expect("Id").to_string());
    let names: Vec<&str> = children(dir, "Directory")
        .into_iter()
        .filter_map(|d| d.attribute("Name"))
        .collect();
    assert_eq!(names, subs, "the folders of %ProgramData%\\{root}");
    for name in subs {
        let d = children(dir, "Directory")
            .into_iter()
            .find(|d| d.attribute("Name") == Some(*name))
            .expect("listed above");
        ids.insert(name.to_string(), d.attribute("Id").expect("Id").to_string());
    }
    ids
}

/// The framework's machine tree: `%ProgramData%\private-ai\config`
/// (`bff.ini`), `models` (the node's models folder, F4a), `observer`
/// (the observer's history, OW4) and `web` (the web service's log, OW6b); the
/// instances' config, logs and models are the engine's, under
/// `%ProgramData%\llama.cpp` (llama.cpp's own MSI).
fn data_dirs(doc: &Document) -> BTreeMap<String, String> {
    let subs = ["config", "gateway", "models", "observer", "web"];
    data_dirs_in(doc, "private-ai", &subs)
}

/// The CreateFolder of folder `id`, in a component of `Main`.
fn create_folder<'a, 'i>(doc: &'a Document<'i>, id: &str) -> Node<'a, 'i> {
    let folders: Vec<_> = elements(doc, "CreateFolder")
        .into_iter()
        .filter(|f| {
            f.attribute("Directory")
                .or_else(|| component_of(*f).attribute("Directory"))
                == Some(id)
        })
        .collect();
    assert_eq!(folders.len(), 1, "one CreateFolder for {id}");
    let folder = folders[0];
    let component = component_of(folder).attribute("Id").expect("component Id");
    assert!(
        in_main_feature(doc, component),
        "component {component} is not in Main"
    );
    folder
}

/// The DACL the MSI sets on folder `id` (a CreateFolder with one WiX
/// PermissionEx, MsiLockPermissionsEx), in a component of `Main`. The Util
/// `util:PermissionEx` beside it is not counted here.
fn folder_dacl(doc: &Document, id: &str) -> Dacl {
    let folder = create_folder(doc, id);
    let perms: Vec<_> = children(folder, "PermissionEx")
        .into_iter()
        .filter(|p| p.tag_name().namespace() != Some(UTIL_NS))
        .collect();
    assert_eq!(perms.len(), 1, "one PermissionEx on {id}");
    assert_eq!(
        perms[0].attribute("Condition"),
        None,
        "{id}: always applied"
    );
    dacl(perms[0].attribute("Sddl").expect("Sddl"))
}

#[test]
fn the_machine_data_tree_is_under_programdata() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ids = data_dirs(&doc);
    assert_eq!(ids.len(), 6, "{ids:?}");
}

/// Protected (nothing inherited from `%ProgramData%`, whose default ACL
/// lets any user create files), SYSTEM and Administrators in full, users
/// read (they browse to logs\ and models\), nobody else writes.
#[test]
fn the_data_root_is_written_by_system_and_administrators_only() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ids = data_dirs(&doc);
    let d = folder_dacl(&doc, &ids[""]);
    assert!(d.protected, "the root's DACL inherits from %ProgramData%");
    assert_eq!(d.granted(SYSTEM) & FULL, FULL);
    assert_eq!(d.granted(ADMINISTRATORS) & FULL, FULL);
    assert_eq!(d.granted(USERS) & READ, READ);
    assert_eq!(
        d.writers(),
        vec![SYSTEM.to_string(), ADMINISTRATORS.to_string()]
    );
}

/// config\: the manager (SYSTEM) writes, Administrators too, the
/// instances' virtual accounts read their `server@<id>.ini` and
/// `models.ini`; users have no ACE at all: they read and write through
/// the manager, and `OpencodeApiKey` is in there.
#[test]
fn the_config_folder_is_read_by_the_services_and_no_user() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ids = data_dirs(&doc);
    let d = folder_dacl(&doc, &ids["config"]);
    assert!(d.protected, "config\\ inherits from its parent");
    assert_eq!(d.granted(SYSTEM) & FULL, FULL);
    assert_eq!(d.granted(ADMINISTRATORS) & FULL, FULL);
    assert_eq!(d.granted(ALL_SERVICES) & READ, READ);
    assert_eq!(
        d.writers(),
        vec![SYSTEM.to_string(), ADMINISTRATORS.to_string()]
    );
    for user in [USERS, "S-1-5-11", "S-1-1-0", "S-1-5-4"] {
        assert!(!d.names(user), "config\\ names {user}");
    }
}

/// The models folder of the framework's tree, `%ProgramData%\private-ai\models`
/// (F4a): the instances' virtual accounts write to it, the local group `pai`
/// writes to it through Util, and users only read it.
#[test]
fn the_models_folder_is_written_by_the_services_and_nobody_else() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let id = models_id(&doc);
    let d = folder_dacl(&doc, &id);
    assert!(d.protected, "models\\ inherits from its parent");
    assert_eq!(d.granted(SYSTEM) & FULL, FULL);
    assert_eq!(d.granted(ADMINISTRATORS) & FULL, FULL);
    assert_eq!(d.granted(ALL_SERVICES) & MODIFY, MODIFY);
    assert_eq!(d.granted(USERS) & READ, READ);
    assert_eq!(
        d.writers(),
        vec![
            SYSTEM.to_string(),
            ADMINISTRATORS.to_string(),
            ALL_SERVICES.to_string()
        ]
    );
    for user in ["S-1-5-11", "S-1-1-0", "S-1-5-4"] {
        assert!(!d.names(user), "models\\ names {user}");
    }
}

/// The local group `pai` modifies the models folder through the one
/// `util:PermissionEx` of its CreateFolder: the rights of `0x1301bf`
/// (modify, what the tests call MODIFY), named as WiX names them
/// (`GenericRead` is not among them: it does not apply to a folder),
/// nothing else. Util sets the trustee's entry and keeps the DACL
/// protected, so a repeat adds no second entry.
#[test]
fn the_models_folder_gives_the_group_pai_modify_through_util() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let folder = create_folder(&doc, &models_id(&doc));
    let perms: Vec<_> = children(folder, "PermissionEx")
        .into_iter()
        .filter(|p| p.tag_name().namespace() == Some(UTIL_NS))
        .collect();
    assert_eq!(perms.len(), 1, "one util:PermissionEx on the models folder");
    let perm = perms[0];
    assert_eq!(perm.attribute("User"), Some("pai"), "User");
    assert_eq!(perm.attribute("Condition"), None, "always applied");
    let mut granted: Vec<&str> = perm
        .attributes()
        .filter(|a| a.value() == "yes")
        .map(|a| a.name())
        .filter(|n| *n != "User")
        .collect();
    granted.sort();
    let mut want = vec![
        "CreateChild",
        "CreateFile",
        "Delete",
        "Read",
        "ReadAttributes",
        "ReadExtendedAttributes",
        "ReadPermission",
        "Synchronize",
        "Traverse",
        "WriteAttributes",
        "WriteExtendedAttributes",
    ];
    want.sort();
    assert_eq!(granted, want, "the rights of modify, and no other");
    assert!(
        perm.attribute("Inheritable") != Some("no"),
        "the entry is inherited by what is created in the folder"
    );
}

/// The `models` directory under `%ProgramData%\private-ai`, by name.
fn models_id(doc: &Document) -> String {
    let dirs: Vec<_> = elements(doc, "Directory")
        .into_iter()
        .filter(|d| d.attribute("Name") == Some("models"))
        .collect();
    assert_eq!(dirs.len(), 1, "one Directory named models");
    dirs[0].attribute("Id").expect("Id").to_string()
}

/// The one `Property` with this id.
fn property<'a, 'i>(doc: &'a Document<'i>, id: &str) -> Node<'a, 'i> {
    let found: Vec<_> = elements(doc, "Property")
        .into_iter()
        .filter(|p| p.attribute("Id") == Some(id))
        .collect();
    assert_eq!(found.len(), 1, "one Property {id}");
    found[0]
}

/// The one `Control` with this id.
fn control<'a, 'i>(doc: &'a Document<'i>, id: &str) -> Node<'a, 'i> {
    let found: Vec<_> = elements(doc, "Control")
        .into_iter()
        .filter(|c| c.attribute("Id") == Some(id))
        .collect();
    assert_eq!(found.len(), 1, "one Control {id}");
    found[0]
}

/// The one `Control` with this id inside the `Dialog` with this id.
fn control_in<'a, 'i>(doc: &'a Document<'i>, dialog: &str, id: &str) -> Node<'a, 'i> {
    let dlg = elements(doc, "Dialog")
        .into_iter()
        .find(|d| d.attribute("Id") == Some(dialog))
        .unwrap_or_else(|| panic!("no Dialog {dialog}"));
    let found: Vec<_> = children(dlg, "Control")
        .into_iter()
        .filter(|c| c.attribute("Id") == Some(id))
        .collect();
    assert_eq!(found.len(), 1, "one Control {id} in Dialog {dialog}");
    found[0]
}

/// Under the manager the per-user tree never holds a `config\server.ini`
/// of this install, so the removal dialog's offer is keyed on the tree
/// itself: a DirectorySearch with no FileSearch below it sets its
/// property to the folder's path when the folder exists (AppSearch: a
/// signature not in the Signature table is a directory search).
#[test]
fn the_user_data_offer_is_found_from_the_per_user_tree_itself() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let found = property(&doc, "LLAMA_USERDATA_FOUND");
    assert_eq!(found.attribute("Secure"), Some("yes"));
    let searches: Vec<_> = found.children().filter(|n| n.is_element()).collect();
    assert_eq!(searches.len(), 1, "one search under the property");
    let search = searches[0];
    assert_eq!(search.tag_name().name(), "DirectorySearch");
    assert_eq!(
        search.attribute("Path"),
        Some("[LocalAppDataFolder]private-ai")
    );
    assert_eq!(search.attribute("Depth"), Some("0"));
    assert!(
        !search.descendants().skip(1).any(|n| n.is_element()),
        "nothing searched below the tree: the folder itself is the signature"
    );
    for n in found.descendants().filter(|n| n.is_element()) {
        for a in n.attributes() {
            assert!(
                !a.value().to_lowercase().contains("server.ini"),
                "{} {}={:?} names server.ini",
                n.tag_name().name(),
                a.name(),
                a.value()
            );
        }
    }
}

/// The removal dialog names what the per-user tree holds under the
/// manager (settings, benchmark results, logs and an earlier install's
/// server settings and model profiles), never that the configuration lives
/// there, and keeps the folder and the "kept unless ticked" promise.
#[test]
fn the_user_data_text_names_what_the_tree_holds_under_the_manager() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ctl = control(&doc, "UserDataText");
    assert_eq!(ctl.attribute("ShowCondition"), Some("LLAMA_USERDATA_FOUND"));
    let body = ctl.attribute("Text").expect("UserDataText has a Text");
    let lower = body.to_lowercase();
    assert!(
        body.contains("\r\n[PRIVATE_AI_USERDATA_DIR]\r\n"),
        "{body:?}"
    );
    assert!(
        body.contains("They are kept unless you tick the box below"),
        "{body:?}"
    );
    for word in [
        "settings",
        "benchmark results",
        "logs",
        "earlier install",
        "model profiles",
    ] {
        assert!(lower.contains(word), "{body:?} names {word}");
    }
    assert!(!lower.contains("configuration"), "{body:?}");
    assert!(
        !lower.contains("preset"),
        "{body:?} says preset, the old word for a model profile"
    );
    let check = control(&doc, "DeleteUserData");
    assert_eq!(
        check.attribute("ShowCondition"),
        Some("LLAMA_USERDATA_FOUND")
    );
    assert_eq!(check.attribute("Property"), Some("LLAMA_DELETEUSERDATA"));
}

/// The machine's config, logs and models outlive an upgrade and an
/// uninstall: Windows Installer removes a CreateFolder folder only when
/// it is empty, and nothing else in the package deletes them.
#[test]
fn nothing_removes_the_machine_data() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ids: Vec<String> = data_dirs(&doc).into_values().collect();
    for tag in ["RemoveFolder", "RemoveFile", "RemoveFolderEx"] {
        for e in elements(&doc, tag) {
            let target = e
                .attribute("Directory")
                .or_else(|| e.attribute("Property"))
                .or_else(|| component_of(e).attribute("Directory"))
                .unwrap_or_default();
            assert!(!ids.iter().any(|id| id == target), "{tag} on {target}");
        }
    }
    for s in elements(&doc, "SetProperty") {
        let value = s.attribute("Value").unwrap_or_default();
        assert!(
            !value.contains("CommonAppDataFolder")
                && !ids.iter().any(|id| value.contains(&format!("[{id}]"))),
            "SetProperty {:?} names the machine data: {value}",
            s.attribute("Id")
        );
    }
}

/// llama.cpp's own MSI and the framework's MSI without llama.cpp. The files
/// sit in `msi_tests/`: a child of a `#[path]` module is looked up beside the
/// file that declares it, so each one names its own path.
#[path = "msi_tests/data_roots.rs"]
mod data_roots;
#[path = "msi_tests/data_roots_wxs.rs"]
mod data_roots_wxs;
#[path = "msi_tests/engine_lifecycle.rs"]
mod engine_lifecycle;
#[path = "msi_tests/environment.rs"]
mod environment;
#[path = "msi_tests/features.rs"]
mod features;
#[path = "msi_tests/gateway.rs"]
mod gateway;
#[cfg(windows)]
#[path = "msi_tests/instance_scripts.rs"]
mod instance_scripts;
#[path = "msi_tests/minimal.rs"]
mod minimal;
#[path = "msi_tests/observer.rs"]
mod observer;
#[path = "msi_tests/starter.rs"]
mod starter;
#[path = "msi_tests/strata.rs"]
mod strata;
#[path = "msi_tests/strata_install.rs"]
mod strata_install;
#[path = "msi_tests/two_installers.rs"]
mod two_installers;

/// The real output of WiX 7.0.1 before `wix eula accept wix7`.
#[test]
fn wix_extension_list_failure_with_wix7015_needs_the_eula() {
    use super::{wix_extension_list, WixExtensionList};
    let text = "wix.exe : error WIX7015: You must accept the Open Source Maintenance Fee EULA to use WiX Toolset v7.\n";
    assert_eq!(
        wix_extension_list(false, text),
        WixExtensionList::EulaNeeded
    );
}

/// A fresh runner: no global extension, exit 2 and nothing printed. The
/// extensions must then be added, not the package refused.
#[test]
fn wix_extension_list_failure_with_no_output_is_an_empty_list() {
    use super::{wix_extension_list, WixExtensionList};
    for text in ["", "\r\n", "  \n\t"] {
        match wix_extension_list(false, text) {
            WixExtensionList::Listed(list) => assert!(
                list.trim().is_empty(),
                "{text:?}: listed {list:?}, expected no extension"
            ),
            other => panic!("{text:?}: {other:?}, expected an empty list"),
        }
    }
}

#[test]
fn wix_extension_list_failure_with_other_output_fails_with_that_text() {
    use super::{wix_extension_list, WixExtensionList};
    let text = "wix.exe : error WIX0001: something else broke\n";
    match wix_extension_list(false, text) {
        WixExtensionList::Failed(msg) => assert!(
            msg.contains("WIX0001: something else broke"),
            "the failure drops WiX's text: {msg:?}"
        ),
        other => panic!("{other:?}, expected a failure"),
    }
}

#[test]
fn wix_extension_list_success_is_the_list() {
    use super::{wix_extension_list, WixExtensionList};
    let text = "WixToolset.UI.wixext 7.0.1\nWixToolset.Util.wixext 7.0.1\n";
    match wix_extension_list(true, text) {
        WixExtensionList::Listed(list) => assert!(
            list.contains("WixToolset.UI.wixext 7.0.1")
                && list.contains("WixToolset.Util.wixext 7.0.1"),
            "lines lost: {list:?}"
        ),
        other => panic!("{other:?}, expected the list"),
    }
}

/// `xtask package` reads the list through `wix_extension_list`, the
/// tested decision, instead of its own check on the exit status.
#[test]
fn windows_package_reads_the_wix_list_through_the_tested_function() {
    let src = read("xtask/src/windows/package.rs");
    assert!(
        src.contains("wix_extension_list("),
        "xtask/src/windows/package.rs does not call msi::wix_extension_list"
    );
    assert!(
        !src.contains("contains(\"WIX7015\")"),
        "xtask/src/windows/package.rs still checks WIX7015 itself"
    );
}

/// P3: the shipped instance record of the Windows engine listens on 23620,
/// the same text as the Linux one (ARCHITECTURE.md "Default TCP ports").
#[test]
fn p3_the_windows_instance_record_listens_on_23620() {
    let text = read("crates/core/defaults/windows/instances.ini");
    assert!(text.lines().any(|l| l.trim() == "Port = 23620"), "{text}");
    assert!(!text.contains("9931"), "{text}");
}

/// P4: the framework's `bff.ini` is a File of the main feature, in the
/// config folder `%ProgramData%\private-ai\config`.
#[test]
fn p4_msi_bff_ini_is_a_file_of_the_main_feature_in_the_config_folder() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let component = component_of(bff_ini(&doc));
    let ids = data_dirs(&doc);
    assert_eq!(
        component.attribute("Directory"),
        Some(ids["config"].as_str()),
        "bff.ini is not in config\\"
    );
    let id = component.attribute("Id").expect("component Id");
    assert!(in_main_feature(&doc, id), "component {id} is not in Main");
}

/// P4: the framework's `bff.ini` is installed on a first install only:
/// neither an upgrade (`WIX_UPGRADE_DETECTED`) nor a repair (`Installed`)
/// writes it.
#[test]
fn p4_msi_bff_ini_is_written_on_a_first_install_only() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let component = component_of(bff_ini(&doc));
    assert_eq!(
        component.attribute("Condition"),
        Some("NOT Installed AND NOT WIX_UPGRADE_DETECTED"),
        "bff.ini's component condition"
    );
}

/// P4: `bff.ini` is never overwritten (`NeverOverwrite` on its component)
/// and is permanent (`Permanent` on the same component, so an uninstall
/// leaves it). Only NeverOverwrite protects a changed file on a repair.
#[test]
fn p4_msi_bff_ini_is_never_overwritten_and_survives_the_uninstall() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let component = component_of(bff_ini(&doc));
    assert_eq!(component.attribute("NeverOverwrite"), Some("yes"), "{text}");
    assert_eq!(
        component.attribute("Permanent"),
        Some("yes"),
        "bff.ini's component is not permanent"
    );
}

/// P4: the file's ACE carries no container or object inheritance flags
/// (OI, CI): a file takes no inheritance, and an OICI on a file is a
/// meaningless flag the MSI should not write.
#[test]
fn p4_msi_bff_ini_dacl_carries_no_inheritance_flags() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let file = bff_ini(&doc);
    let sddl = children(file, "PermissionEx")
        .into_iter()
        .find(|p| p.tag_name().namespace() != Some(UTIL_NS))
        .and_then(|p| p.attribute("Sddl"))
        .expect("the File's own PermissionEx Sddl");
    assert!(
        !sddl.contains("OI") && !sddl.contains("CI"),
        "bff.ini's DACL has inheritance flags: {sddl}"
    );
}

/// P4: `bff.ini` carries a DACL of its own (a PermissionEx on the File,
/// not the folder's): SYSTEM and Administrators in full, the web service's
/// virtual account and users read, nobody else writes. Users have no ACE
/// on config\, so this is what lets `pai web` read the file.
#[test]
fn p4_msi_bff_ini_has_its_own_dacl_with_users_read() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let file = bff_ini(&doc);
    let perms: Vec<_> = children(file, "PermissionEx")
        .into_iter()
        .filter(|p| p.tag_name().namespace() != Some(UTIL_NS))
        .collect();
    assert_eq!(perms.len(), 1, "one PermissionEx on bff.ini");
    let d = dacl(perms[0].attribute("Sddl").expect("Sddl"));
    assert!(d.protected, "bff.ini's DACL inherits from config\\");
    // A file's ACEs carry no inheritance flags, so every allow ACE of the
    // trustee counts (granted() is the folder's rule: OI and CI only).
    let file_granted = |sid: &str| {
        d.aces
            .iter()
            .filter(|a| a.kind == "A" && a.sid == sid)
            .fold(0, |m, a| m | a.mask)
    };
    assert_eq!(file_granted(SYSTEM) & FULL, FULL);
    assert_eq!(file_granted(ADMINISTRATORS) & FULL, FULL);
    assert_eq!(file_granted(ALL_SERVICES) & READ, READ);
    assert_eq!(file_granted(USERS) & READ, READ);
    assert_eq!(
        d.writers(),
        vec![SYSTEM.to_string(), ADMINISTRATORS.to_string()]
    );
}

/// The File named `bff.ini` of the framework's `.wxs`, which must exist once.
fn bff_ini<'a, 'i>(doc: &'a Document<'i>) -> Node<'a, 'i> {
    let files: Vec<_> = elements(doc, "File")
        .into_iter()
        .filter(|f| f.attribute("Name") == Some("bff.ini"))
        .collect();
    assert_eq!(files.len(), 1, "one File named bff.ini");
    files[0]
}

// ── BL8b: the MSI's staged first-install bff.ini ────────────────

/// The staging call of the first install's `bff.ini` in `windows/package.rs`:
/// its format literal and its arguments, as written. The source is read as
/// text because that staging compiles on Windows only, and these pins run
/// everywhere.
fn bl8b_staged_call() -> (String, String) {
    let src = read("xtask/src/windows/package.rs");
    let at = src
        .find(r#"config.join("bff.ini")"#)
        .expect("package.rs stages the bff.ini");
    let rest = &src[at..];
    let open = rest.find("format!(").expect("a format! call stages it") + "format!(".len();
    let body = &rest[open..];
    let call = &body[..body
        .find("),")
        .expect("the call closes after its arguments")];
    let (lit, args) = call.split_once(',').expect("a literal and its arguments");
    (lit.trim().to_string(), args.trim().to_string())
}

#[test]
fn bl8b_the_staged_bff_ini_writes_bind_localhost_and_the_install_port() {
    let (lit, args) = bl8b_staged_call();
    assert!(lit.contains(r"[Bff]\r\nBind = localhost"), "{lit}");
    assert!(lit.contains("Port = {}"), "{lit}");
    assert!(
        args.contains("INSTALL_LISTEN"),
        "the port comes from the one constant: {args}"
    );
    assert!(!lit.contains("Listen ="), "{lit}");
}

#[test]
fn bl8b_the_staged_bff_ini_parses_to_localhost_on_the_install_port() {
    let (lit, _) = bl8b_staged_call();
    let port = pai_core::bff_cfg::INSTALL_LISTEN.port();
    let text = lit
        .trim_matches('"')
        .replace(r"\r\n", "\n")
        .replace("{}", &port.to_string());
    assert_eq!(
        pai_core::bff_cfg::parse_bind(&text),
        Ok(pai_core::bff_cfg::Setting::Bind {
            bind: pai_core::bind::Bind::Members(vec![pai_core::bind::Member::Localhost]),
            port,
        }),
        "{text}"
    );
}

#[test]
fn bl8b_the_msi_bff_ini_is_written_only_on_a_first_install() {
    let wxs = read(WXS);
    let line = wxs
        .lines()
        .find(|l| l.contains(r#"Id="BffConfigFile""#))
        .expect("the BffConfigFile component is in the wxs");
    assert!(line.contains(r#"NeverOverwrite="yes""#), "{line}");
    assert!(
        line.contains(r#"Condition="NOT Installed AND NOT WIX_UPGRADE_DETECTED""#),
        "{line}"
    );
}
