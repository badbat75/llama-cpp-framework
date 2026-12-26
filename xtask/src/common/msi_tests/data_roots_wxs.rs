//! Where the three MSIs run `installer/msi-check-data-roots.ps1`
//! (`ARCHITECTURE.md`, "Machine folders made before ours (DG)", point 3): the
//! check twice, ending an install over a bad root, and the deletion behind the
//! removal page's checkbox. The script itself is run in `data_roots.rs`.

use super::data_roots::{var, CHECK, DELETE, SCRIPT};
use super::engine_lifecycle::{runs_in, script_action};
use super::two_installers::{by_id, custom, ENGINE_WXS};
use super::*;
use crate::common::msi::{data_roots_script, data_roots_vars, wix_defines, STRATA_WXS};

const DOWNGRADE: &str = "downgrade: xtask install removes the newer release";

/// The custom actions that run the script embedded as `$(var.<var>)`: each with
/// the SetProperty that gives it its command line.
fn runs<'a, 'i>(doc: &'a Document<'i>, var: &str) -> Vec<(Node<'a, 'i>, Node<'a, 'i>)> {
    let value = format!("$(var.{var})");
    let holder = elements(doc, "Property")
        .into_iter()
        .find(|p| p.attribute("Value") == Some(value.as_str()))
        .unwrap_or_else(|| panic!("no Property holds {value}"));
    assert_eq!(holder.attribute("Hidden"), Some("yes"), "{value}");
    let command = format!("-EncodedCommand [{}]", holder.attribute("Id").unwrap());
    elements(doc, "SetProperty")
        .into_iter()
        .filter(|s| s.attribute("Value").is_some_and(|v| v.contains(&command)))
        .map(|set| {
            let id = set.attribute("Before").expect("Before its action");
            assert_eq!(set.attribute("Sequence"), Some("execute"), "{id}");
            let action = by_id(doc, "CustomAction", id);
            super::starter::assert_starts_through_its_library(action);
            (set, action)
        })
        .collect()
}

/// Early, as the installing user, before an upgrade removes the old release;
/// then as SYSTEM, before any action of ours that writes in a root. Both end
/// the install, and neither runs in an uninstall: that is never refused.
#[test]
fn dg2_each_msi_checks_its_roots_twice_and_ends_on_a_bad_one() {
    for wxs in [ENGINE_WXS, WXS, STRATA_WXS] {
        let text = read(wxs);
        let doc = Document::parse(&text).expect("the .wxs is XML");
        let (deferred, early): (Vec<_>, Vec<_>) = runs(&doc, CHECK)
            .into_iter()
            .partition(|(_, action)| action.attribute("Execute") == Some("deferred"));
        assert_eq!((early.len(), deferred.len()), (1, 1), "{wxs}");

        for (_, action) in early.iter().chain(&deferred) {
            let id = action.attribute("Id").unwrap();
            assert_eq!(action.attribute("Return"), Some("check"), "{wxs}: {id}");
            let mut ran = runs_in(&doc, id);
            if wxs == WXS {
                // Only the engines' MSIs know KEEPINSTANCES.
                ran.retain(|s| *s != DOWNGRADE);
            }
            let mut wanted = vec![
                "first install",
                "repair",
                "upgrade: the new release installed",
                DOWNGRADE,
                "change: a component added",
                "change: a component removed",
            ];
            wanted.retain(|s| wxs != WXS || *s != DOWNGRADE);
            assert_eq!(ran, wanted, "{wxs}: {id}");
        }

        let (set, action) = early[0];
        let id = action.attribute("Id").unwrap();
        assert_eq!(action.attribute("Execute"), Some("immediate"), "{wxs}");
        assert_ne!(action.attribute("Impersonate"), Some("no"), "{wxs}");
        // Where an immediate WixQuietExec reads its command line.
        assert_eq!(set.attribute("Id"), Some("WixQuietExecCmdLine"), "{wxs}");
        // The framework's StopProcesses reads the same property: were its value
        // set before our check runs, the check would run StopProcesses' script.
        let next = elements(&doc, "SetProperty")
            .into_iter()
            .find(|s| s.attribute("Before") == Some("StopProcesses"))
            .map(|s| match s.attribute("Action") {
                Some(action) => action.to_string(),
                None => format!("Set{}", s.attribute("Id").unwrap()),
            });
        let next = next.unwrap_or("InstallValidate".to_string());
        let place = custom(&doc, id).attribute("Before");
        assert_eq!(place, Some(next.as_str()), "{wxs}");

        let id = deferred[0].1.attribute("Id").unwrap();
        assert_eq!(deferred[0].0.attribute("Id"), Some(id), "{wxs}");
        assert_eq!(deferred[0].1.attribute("Impersonate"), Some("no"), "{wxs}");
        let first: Vec<_> = elements(&doc, "Custom")
            .into_iter()
            .filter(|c| c.attribute("After") == Some("InstallInitialize"))
            .filter_map(|c| c.attribute("Action"))
            .collect();
        assert_eq!(first, [id], "{wxs}: alone right after InstallInitialize");
    }
}

/// A command line holds 32,767 characters. One of 30,812 in base64 was run by
/// WixQuietExec (2026-12-25).
pub(super) const ENCODED_LIMIT: usize = 30_000;

/// The characters of a script's -EncodedCommand, without its comments and blank
/// lines.
pub(super) fn encoded_length(text: &str) -> usize {
    let code: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect();
    (code.join("\n").len() * 2).div_ceil(3) * 4
}

/// Strata makes nothing in `private-ai`, but installed alone it would leave the
/// name free; the framework's manager writes in both.
#[test]
fn dg2_each_msi_embeds_the_script_for_its_own_roots() {
    let script = read(SCRIPT);
    let package = read("xtask/src/windows/package.rs");
    assert!(package.contains("data_roots_vars("), "package.rs");
    for (wxs, roots, deletes) in [
        (ENGINE_WXS, &["llama.cpp"][..], true),
        (WXS, &["private-ai", "llama.cpp"], false),
        (STRATA_WXS, &["private-ai"], true),
    ] {
        assert_eq!(var(wxs, CHECK), data_roots_script(&script, roots), "{wxs}");
        let vars = data_roots_vars(wxs, &script);
        assert_eq!(vars.iter().any(|(k, _)| *k == DELETE), deletes, "{wxs}");
        for (name, text) in vars {
            assert!(!text.contains("'{"), "{wxs}: {name} is not filled in");
            let encoded = encoded_length(&text);
            assert!(
                encoded < ENCODED_LIMIT,
                "{wxs}: {name}: {encoded} characters"
            );
        }
    }
}

/// The scripts together are longer than a command line may be, so the defines go
/// in a response file, one a line. What WiX 7.0.1 does with a value was tried
/// (2026-12-25): a backslash inside, a lone `%` and an apostrophe stay as they are.
#[test]
fn dg2_the_defines_of_wix_build_are_one_quoted_line_each() {
    let defines = [
        ("StagingDir", r"C:\a b\staging".to_string()),
        ("Label", "it's 100% = done".to_string()),
        ("Empty", String::new()),
    ];
    assert_eq!(
        wix_defines(&defines).unwrap(),
        "-d \"StagingDir=C:\\a b\\staging\"\r\n-d \"Label=it's 100% = done\"\r\n-d \"Empty=\"\r\n"
    );
    let package = read("xtask/src/windows/package.rs");
    assert!(package.contains("msi::wix_defines("), "package.rs");
}

/// The first two end the value elsewhere and swallow the next define; the others
/// WiX replaces by the variable's value, by nothing when there is none.
#[test]
fn dg2_a_define_wix_would_change_is_refused_by_name() {
    for value in [r"C:\a b\", r#"a"b"#, r"C:\%USERNAME%\x", "a%NO_SUCH_1%b"] {
        let defines = [
            ("Version", "1.0.0".to_string()),
            ("StagingDir", value.to_string()),
        ];
        match wix_defines(&defines) {
            Ok(text) => panic!("{value} written: {text:?}"),
            Err(e) => assert!(e.to_string().contains("StagingDir"), "{value}: {e}"),
        }
    }
}

/// The scripts and the starter are read back from the MSIs the workflow just
/// built, before they are installed: the tests are ignored elsewhere, and named
/// in full, since a filter that finds nothing passes.
#[test]
fn dg2_the_workflow_reads_the_scripts_back_from_the_built_msis() {
    let text = read(".github/workflows/installers-windows.yml");
    let package = text.find("xtask -- package").expect("xtask package");
    let call = "cargo test -p xtask -- --ignored dg2_the_built_msis_hold_their_scripts dg8_the_built_msis_start_what_system_runs_through_the_starter";
    let at = text
        .find(call)
        .unwrap_or_else(|| panic!("no step runs `{call}`"));
    let install = text.find("xtask -- install").expect("xtask install");
    assert!(package < at && at < install, "out of its place");
    let next = text[at..].lines().nth(1).unwrap_or_default();
    assert!(
        next.contains("$LASTEXITCODE") && next.contains("throw"),
        "{next}"
    );
    let test = read("xtask/src/windows/built_msi_tests.rs");
    for name in call.split(' ').filter(|w| w.starts_with("dg")) {
        assert!(test.contains(&format!("fn {name}()")), "{name}");
    }
}

/// `rd` as SYSTEM would follow whoever holds the root: the user's own folder
/// alone goes that way, with the user's rights.
#[test]
fn dg2_no_msi_deletes_a_folder_as_system_without_judging_it() {
    for wxs in [ENGINE_WXS, WXS, STRATA_WXS] {
        let text = read(wxs);
        let doc = Document::parse(&text).expect("the .wxs is XML");
        for set in elements(&doc, "SetProperty") {
            let command = set.attribute("Value").unwrap_or_default().to_lowercase();
            if !command.contains("rd /s") && !command.contains("remove-item") {
                continue;
            }
            let id = set.attribute("Before").unwrap();
            let action = by_id(&doc, "CustomAction", id);
            assert_eq!(action.attribute("Impersonate"), Some("yes"), "{wxs}: {id}");
        }
    }
    for wxs in [ENGINE_WXS, STRATA_WXS] {
        let text = read(wxs);
        let doc = Document::parse(&text).expect("the .wxs is XML");
        script_action(&doc, DELETE);
    }
}

/// Nothing tells the person at the end that the data stayed: the page says
/// beforehand when it does.
#[test]
fn dg2_the_removal_page_says_which_folder_is_kept_even_when_ticked() {
    for (wxs, dialog) in [
        (ENGINE_WXS, "LlamaCppRemoveDlg"),
        (STRATA_WXS, "StrataRemoveDlg"),
    ] {
        let text = read(wxs);
        let doc = Document::parse(&text).expect("the .wxs is XML");
        let controls = children(by_id(&doc, "Dialog", dialog), "Control");
        let said = |c: &Node| c.attribute("Text").unwrap_or_default().to_lowercase();
        let sentence = controls
            .iter()
            .find(|c| c.attribute("Type") == Some("Text") && said(c).contains("another account"))
            .unwrap_or_else(|| panic!("{dialog} does not name another account's folder"));
        for word in ["kept", "even", "look"] {
            assert!(said(sentence).contains(word), "{dialog}: no {word}");
        }
        // On the page's body, over nothing else.
        let place = |c: &Node| {
            let n = |a: &str| c.attribute(a).unwrap().parse::<i32>().unwrap();
            (n("X"), n("Y"), n("X") + n("Width"), n("Y") + n("Height"))
        };
        let (left, top, right, bottom) = place(sentence);
        assert!(top > 44 && bottom <= 234, "{dialog}: off the body");
        for other in controls.iter().filter(|c| *c != sentence) {
            let (l, t, r, b) = place(other);
            assert!(
                right <= l || r <= left || bottom <= t || b <= top,
                "{dialog}: over {:?}",
                other.attribute("Id")
            );
        }
    }
}

/// KF3: the deletion runs the framework's `open-strata-state` once the check of
/// the roots has passed and before `rd`, for Strata's folder alone.
#[test]
fn kf3_the_deletion_opens_strata_s_state_after_the_check_and_before_rd() {
    let script = read(super::data_roots::SCRIPT);
    let end = &script[script.find("\nif ($delete) {").expect("the deletion")..];
    let check = end.find("-not $refused -and -not $missing").expect("check");
    let remove = end.find("Remove-Data (Join-Path").expect("rd");
    let open = end.find("Open-StrataState").expect("no Open-StrataState");
    assert!(check < open && open < remove, "{end}");
    for needle in [
        "open-strata-state",
        r"Software\private-ai",
        "InstallDir",
        r"private-ai\strata",
    ] {
        assert!(script.contains(needle), "no {needle}");
    }
}
