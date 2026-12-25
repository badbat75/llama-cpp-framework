//! The components the user picks in the two installers: one checkbox each on
//! our own page, all ticked on a first install. The engine's GPU backends in
//! llama.cpp's MSI, the command line and the web UI in the framework's: the
//! counterpart of the separate Linux packages. Read from the `.wxs` as XML;
//! nothing here builds or runs an MSI.

use super::two_installers::{by_id, engine_text};
use super::*;
use crate::common::msi::{backend_of, windows_loads_image, STRATA_WXS};

/// The sizes measured on Windows 11: the largest image that loaded, the
/// smallest that was refused (error 193), and the ggml-hip.dll whose backend
/// was missing after an install that reported nothing.
#[test]
fn an_image_too_large_for_the_windows_loader_is_known() {
    assert!(windows_loads_image(0x76FF_1000));
    assert!(!windows_loads_image(0x7700_1000));
    assert!(!windows_loads_image(2_032_607_232));
}

/// The optional features of a `.wxs` as its page offers them: (feature,
/// checkbox property, the property of the checkbox it depends on).
type Choice = (&'static str, &'static str, Option<&'static str>);

const ENGINE: [Choice; 3] = [
    ("RocmFeature", "InstallRocm", None),
    ("CudaFeature", "InstallCuda", None),
    ("VulkanFeature", "InstallVulkan", None),
];

const FRAMEWORK: [Choice; 6] = [
    ("CliFeature", "InstallCli", None),
    ("SystemPathFeature", "InstallPath", Some("InstallCli")),
    ("WebFeature", "InstallWeb", None),
    ("StartMenuFeature", "InstallStartMenu", Some("InstallWeb")),
    ("DesktopFeature", "InstallDesktop", Some("InstallWeb")),
    ("GatewayFeature", "InstallGateway", None),
];

const STRATA: [Choice; 2] = [
    ("HipFeature", "InstallHip", None),
    ("CudaFeature", "InstallCuda", None),
];

const PAGE: &str = "ComponentsDlg";

/// The `Publish` elements of `control` on `dialog`, wherever they are written:
/// inside the control, or in the UI naming both.
fn publishes<'a, 'i>(doc: &'a Document<'i>, dialog: &str, control: &str) -> Vec<Node<'a, 'i>> {
    elements(doc, "Publish")
        .into_iter()
        .filter(|p| {
            if p.attribute("Dialog").is_some() {
                return p.attribute("Dialog") == Some(dialog)
                    && p.attribute("Control") == Some(control);
            }
            let parent = p.parent_element().expect("a Publish has a parent");
            parent.attribute("Id") == Some(control)
                && parent
                    .ancestors()
                    .any(|a| a.has_tag_name_local("Dialog") && a.attribute("Id") == Some(dialog))
        })
        .collect()
}

/// `has_tag_name` without the WiX namespace.
pub(super) trait LocalName {
    fn has_tag_name_local(&self, name: &str) -> bool;
}

impl LocalName for Node<'_, '_> {
    fn has_tag_name_local(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name() == name
    }
}

fn each_msi(check: impl Fn(&Document, &str, &[Choice])) {
    let engine = engine_text();
    let framework = read(WXS);
    check(
        &Document::parse(&engine).expect("llama.cpp.wxs is XML"),
        "LlamaCppWelcomeDlg",
        &ENGINE,
    );
    check(
        &Document::parse(&framework).expect("the .wxs is XML"),
        "LlamaWelcomeDlg",
        &FRAMEWORK,
    );
}

/// Besides the required `Main`, the features are the choices of the page,
/// all installed unless the user says otherwise (a silent install included).
#[test]
fn every_optional_feature_is_on_by_default() {
    each_msi(on_by_default);
}

fn on_by_default(doc: &Document, _: &str, choices: &[Choice]) {
    let mut found: Vec<&str> = elements(doc, "Feature")
        .into_iter()
        .filter_map(|f| f.attribute("Id"))
        .filter(|id| *id != "Main")
        .collect();
    let mut want: Vec<&str> = choices.iter().map(|c| c.0).collect();
    found.sort();
    want.sort();
    assert_eq!(found, want);
    for id in want {
        let f = by_id(doc, "Feature", id);
        assert_eq!(f.attribute("Level"), Some("1"), "{id}");
        assert_ne!(f.attribute("AllowAbsent"), Some("no"), "{id}");
    }
    assert_eq!(
        by_id(doc, "Feature", "Main").attribute("AllowAbsent"),
        Some("no")
    );
}

/// Windows Installer installs a feature's parents with it, so inside `Main` a
/// choice named alone (`ADDLOCAL=WebFeature`) never goes in without the
/// product: beside `Main` it did, on a real machine, and left no manager.
#[test]
fn every_optional_feature_brings_the_required_one() {
    each_msi(inside_main);
}

fn inside_main(doc: &Document, _: &str, choices: &[Choice]) {
    for (id, ..) in choices {
        let inside = by_id(doc, "Feature", id)
            .ancestors()
            .skip(1)
            .any(|a| a.attribute("Id") == Some("Main"));
        assert!(inside, "{id} is not inside Main");
    }
}

/// Each choice is a checkbox of the components page, greyed out while the
/// choice it depends on is cleared.
#[test]
fn every_optional_feature_has_its_checkbox() {
    each_msi(has_its_checkbox);
}

fn has_its_checkbox(doc: &Document, _: &str, choices: &[Choice]) {
    let page = by_id(doc, "Dialog", PAGE);
    let boxes: Vec<_> = children(page, "Control")
        .into_iter()
        .filter(|c| c.attribute("Type") == Some("CheckBox"))
        .collect();
    let found: Vec<&str> = boxes
        .iter()
        .filter_map(|c| c.attribute("Property"))
        .collect();
    let want: Vec<&str> = choices.iter().map(|c| c.1).collect();
    assert_eq!(found, want);
    for (b, (_, prop, parent)) in boxes.iter().zip(choices) {
        assert_eq!(b.attribute("CheckBoxValue"), Some("1"), "{prop}");
        let enable = parent.map(|p| p.to_string());
        let disable = parent.map(|p| format!("NOT {p}"));
        assert_eq!(b.attribute("EnableCondition"), enable.as_deref(), "{prop}");
        assert_eq!(
            b.attribute("DisableCondition"),
            disable.as_deref(),
            "{prop}"
        );
    }
}

/// Next turns each checkbox into its feature's action: added when it is
/// ticked (with the one it depends on), removed otherwise.
#[test]
fn next_applies_every_checkbox() {
    each_msi(applied_by_next);
}

fn applied_by_next(doc: &Document, _: &str, choices: &[Choice]) {
    let next = publishes(doc, PAGE, "Next");
    for (feature, prop, parent) in choices {
        let (add, remove) = match parent {
            Some(p) => (format!("{prop} AND {p}"), format!("NOT {prop} OR NOT {p}")),
            None => (prop.to_string(), format!("NOT {prop}")),
        };
        for (event, want) in [("AddLocal", add), ("Remove", remove)] {
            let found: Vec<_> = next
                .iter()
                .filter(|p| {
                    p.attribute("Event") == Some(event) && p.attribute("Value") == Some(*feature)
                })
                .collect();
            assert_eq!(found.len(), 1, "one {event} {feature}");
            assert_eq!(
                found[0].attribute("Condition"),
                Some(want.as_str()),
                "{event} {feature}"
            );
        }
    }
}

/// The page opens on what is there: the features an upgrade carries over and
/// those installed in maintenance, not on every box ticked. Set by the button
/// of the page before it, on a first run and in maintenance.
#[test]
fn the_page_opens_on_the_features_state() {
    each_msi(opened_on_the_state);
}

fn opened_on_the_state(doc: &Document, welcome: &str, choices: &[Choice]) {
    for (dialog, control) in [(welcome, "Next"), ("MaintenanceTypeDlg", "ChangeButton")] {
        let sets = publishes(doc, dialog, control);
        for (feature, prop, _) in choices {
            let on = format!("&{feature} = 3 OR (&{feature} = -1 AND !{feature} = 3)");
            let off = format!("NOT ({on})");
            let found: Vec<_> = sets
                .iter()
                .filter(|p| p.attribute("Property") == Some(*prop))
                .map(|p| (p.attribute("Value"), p.attribute("Condition")))
                .collect();
            assert_eq!(
                found,
                [(Some("1"), Some(on.as_str())), (None, Some(off.as_str()))],
                "{dialog} {control} {prop}"
            );
        }
    }
}

/// Our page takes the place of WixUI's feature tree on every path.
#[test]
fn the_components_page_replaces_the_feature_tree() {
    each_msi(on_every_path);
}

fn on_every_path(doc: &Document, _: &str, _: &[Choice]) {
    assert!(elements(doc, "Publish")
        .into_iter()
        .all(|p| p.attribute("Dialog") != Some("CustomizeDlg")
            && p.attribute("Value") != Some("CustomizeDlg")));
    for (dialog, control) in [
        ("LicenseAgreementDlg", "Next"),
        ("MaintenanceTypeDlg", "ChangeButton"),
        ("VerifyReadyDlg", "Back"),
    ] {
        assert!(
            publishes(doc, dialog, control)
                .iter()
                .any(|p| p.attribute("Value") == Some(PAGE)),
            "{dialog} {control} does not lead to {PAGE}"
        );
    }
}

/// Strata's MSI offers its two backends by the same rules.
#[test]
fn s10f7_strata_s_backends_are_a_checkbox_each() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    let rules: [fn(&Document, &str, &[Choice]); 6] = [
        on_by_default,
        inside_main,
        has_its_checkbox,
        applied_by_next,
        opened_on_the_state,
        on_every_path,
    ];
    for rule in rules {
        rule(&doc, "StrataWelcomeDlg", &STRATA);
    }
}

/// Each backend's tree, its version file included, goes in with its own
/// feature, and a package of one backend has no feature for the other.
#[test]
fn s10f7_each_strata_backend_is_harvested_by_its_own_feature() {
    let text = read(STRATA_WXS);
    let doc = Document::parse(&text).expect("strata.wxs is XML");
    for (var, group, feature) in [
        ("HipDir", "HipPayload", "HipFeature"),
        ("CudaDir", "CudaPayload", "CudaFeature"),
    ] {
        let files = children(by_id(&doc, "ComponentGroup", group), "Files");
        assert!(!files.is_empty(), "{group} harvests nothing");
        for f in files {
            let include = f.attribute("Include").unwrap_or_default();
            assert!(include.starts_with(&format!("$(var.{var})")), "{include}");
        }
        let refs: Vec<_> = children(by_id(&doc, "Feature", feature), "ComponentGroupRef")
            .into_iter()
            .filter_map(|r| r.attribute("Id"))
            .collect();
        assert_eq!(refs, [group], "{feature}");
        assert!(text.contains(&format!("<?ifdef {var} ?>")), "{var}");
    }
}

/// Each backend's tree goes in with its own feature, and a build without the
/// backend (the minimal one) has neither.
#[test]
fn each_backend_is_harvested_by_its_own_feature() {
    let text = engine_text();
    let doc = Document::parse(&text).expect("llama.cpp.wxs is XML");
    for (var, group, feature) in [
        ("RocmDir", "RocmPayload", "RocmFeature"),
        ("CudaDir", "CudaPayload", "CudaFeature"),
        ("VulkanDir", "VulkanPayload", "VulkanFeature"),
    ] {
        let harvested: Vec<_> = children(by_id(&doc, "ComponentGroup", group), "Files")
            .into_iter()
            .filter_map(|f| f.attribute("Include"))
            .collect();
        for sub in ["bin", "share"] {
            let want = format!(r"$(var.{var})\{sub}\**");
            assert!(harvested.contains(&want.as_str()), "{want}: {harvested:?}");
        }
        assert!(harvested
            .iter()
            .all(|i| i.starts_with(&format!("$(var.{var})"))));
        let refs = children(by_id(&doc, "Feature", feature), "ComponentGroupRef");
        assert_eq!(refs.len(), 1, "{feature}");
        assert_eq!(refs[0].attribute("Id"), Some(group));
        assert!(text.contains(&format!("<?ifdef {var} ?>")), "{var}");
    }
}

/// Which feature a staged file belongs to: a backend's library, what it was
/// bundled with, ROCm's kernel stores and the runtime's version file; all
/// else is the engine's.
#[test]
fn a_staged_file_goes_with_its_backend() {
    let bundled = BTreeMap::from([
        ("ROCm", vec!["amdhip64_7.dll".to_string()]),
        ("CUDA", vec!["cublas64_13.dll".to_string()]),
        ("Vulkan", vec!["vulkan-1.dll".to_string()]),
    ]);
    for (rel, want) in [
        (r"bin\ggml-hip.dll", Some("rocm")),
        (r"bin\AMDHIP64_7.dll", Some("rocm")),
        (
            r"bin\rocblas\library\TensileLibrary_gfx1201.dat",
            Some("rocm"),
        ),
        (r"bin\hipblaslt\library\x.co", Some("rocm")),
        (r".kpack\blas_lib_gfx1201.kpack", Some("rocm")),
        (r"share\versions\llama.cpp-rocm", Some("rocm")),
        (r"bin\ggml-cuda.dll", Some("cuda")),
        (r"bin\cublas64_13.dll", Some("cuda")),
        (r"share\versions\llama.cpp-cuda", Some("cuda")),
        (r"bin\ggml-vulkan.dll", Some("vulkan")),
        (r"bin\vulkan-1.dll", Some("vulkan")),
        (r"share\versions\llama.cpp-vulkan", Some("vulkan")),
        (r"bin\llama-server.exe", None),
        (r"bin\ggml-cpu-haswell.dll", None),
        (r"bin\libssl-4-x64.dll", None),
        (r"lib\ggml.lib", None),
        (r"share\versions\llama.cpp", None),
        (r"share\licenses\README.txt", None),
    ] {
        assert_eq!(backend_of(rel, &bundled), want, "{rel}");
    }
}

/// The command line's feature holds pai.exe and the benchmark method; the web
/// UI's holds the web service. The icons run `pai.exe web`, so each brings
/// pai.exe with it; the PATH entry goes with the command line.
#[test]
fn the_framework_features_hold_their_programs() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let holds = |feature: &str, component: &str| {
        children(by_id(&doc, "Feature", feature), "ComponentRef")
            .into_iter()
            .any(|r| r.attribute("Id") == Some(component))
    };
    for feature in ["CliFeature", "StartMenuFeature", "DesktopFeature"] {
        assert!(holds(feature, "PaiExe"), "{feature} has no pai.exe");
    }
    assert!(holds("WebFeature", "BffService"));
    assert!(holds("Main", "ManagerService"));
    // Written on a first install only, so it must be there when the web
    // service is added later.
    assert!(holds("Main", "BffConfigFile"));
    assert!(
        children(by_id(&doc, "Feature", "CliFeature"), "ComponentGroupRef")
            .into_iter()
            .any(|r| r.attribute("Id") == Some("Benchmarks"))
    );
    for (child, parent) in [
        ("SystemPathFeature", "CliFeature"),
        ("StartMenuFeature", "WebFeature"),
        ("DesktopFeature", "WebFeature"),
    ] {
        assert_eq!(
            by_id(&doc, "Feature", child)
                .parent_element()
                .and_then(|p| p.attribute("Id")),
            Some(parent),
            "{child}"
        );
    }
}
