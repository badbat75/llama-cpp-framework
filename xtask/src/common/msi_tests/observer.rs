//! The observer's service and its store's folder in the framework's MSI
//! (step 54, OW4). Read from the `.wxs` as XML; nothing here builds or runs
//! an MSI.

use super::*;

/// The value of a `pub const <name>: &str = "...";` of a source file.
pub(super) fn constant(file: &str, name: &str) -> String {
    let src = read(file);
    let head = format!("pub const {name}: &str = ");
    let line = src
        .lines()
        .find(|l| l.starts_with(&head))
        .unwrap_or_else(|| panic!("{name} in {file}"));
    line.split('"').nth(1).expect("a quoted value").to_string()
}

fn service() -> String {
    constant("crates/manager/src/manager/windows.rs", "OBSERVER_SERVICE")
}

fn service_install<'a, 'i>(doc: &'a Document<'i>) -> Node<'a, 'i> {
    let name = service();
    let found: Vec<_> = elements(doc, "ServiceInstall")
        .into_iter()
        .filter(|n| n.attribute("Name") == Some(name.as_str()))
        .collect();
    assert_eq!(found.len(), 1, "one ServiceInstall Name=\"{name}\"");
    found[0]
}

/// `pai-manager observer` at boot, as its own virtual account: the pipe's
/// owner the bff checks, and the one service that writes the store.
#[test]
fn ow4_the_observer_runs_as_its_virtual_account_at_boot() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let s = service_install(&doc);
    assert_eq!(s.attribute("Type"), Some("ownProcess"));
    assert_eq!(s.attribute("Start"), Some("auto"));
    assert_eq!(s.attribute("ErrorControl"), Some("normal"));
    assert_eq!(s.attribute("Arguments"), Some("observer"));
    let account = format!(r"NT SERVICE\{}", service());
    assert_eq!(s.attribute("Account"), Some(account.as_str()));
    assert_eq!(s.attribute("Password"), None, "no password: NULL");
    assert_restarts_through_util_service_config(s, &service());
}

/// These services report their failures: `SERVICE_STOPPED` with an error code,
/// which the SCM restarts only with `SERVICE_CONFIG_FAILURE_ACTIONS_FLAG` set.
/// Util's `ServiceConfig` has no attribute for it, WiX's own has.
#[test]
fn od2_a_reported_failure_restarts_the_service_too() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let services = [
        manager_service_install(&doc),
        service_install(&doc),
        bff_service_install(&doc),
    ];
    let without: Vec<_> = services
        .into_iter()
        .filter(|s| {
            !s.children().any(|c| {
                c.tag_name().name() == "ServiceConfig"
                    && c.tag_name().namespace() == s.tag_name().namespace()
                    && c.attribute("FailureActionsWhen") == Some("failedToStopOrReturnedError")
                    && c.attribute("OnInstall") == Some("yes")
                    && c.attribute("OnReinstall") == Some("yes")
            })
        })
        .filter_map(|s| s.attribute("Name"))
        .collect();
    assert!(without.is_empty(), "not restarted: {without:?}");
}

/// Its executable is the manager's, the key path of the manager's component:
/// Windows Installer runs a service from its component's key path, so both
/// services are in that one component, and the observer is always installed.
#[test]
fn ow4_the_observer_is_installed_with_the_manager() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    assert_eq!(
        component_of(service_install(&doc)).attribute("Id"),
        component_of(manager_service_install(&doc)).attribute("Id")
    );
}

#[test]
fn ow4_the_observer_starts_on_install_stops_on_both_and_goes_on_uninstall() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let name = service();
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
}

/// The history is the observer's alone: no other service and no user reads
/// it, the bff asks over the pipe.
#[test]
fn ow4_the_store_s_folder_is_the_observer_s_alone() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ids = data_dirs(&doc);
    let d = folder_dacl(&doc, &ids["observer"]);
    let observer = constant("crates/core/src/client/timed_pipe.rs", "OBSERVER_SID");
    assert!(d.protected, "observer\\ inherits from its parent");
    assert_eq!(d.granted(SYSTEM) & FULL, FULL);
    assert_eq!(d.granted(ADMINISTRATORS) & FULL, FULL);
    assert_eq!(d.granted(&observer), MODIFY);
    assert_eq!(
        d.writers(),
        [SYSTEM, ADMINISTRATORS, observer.as_str()].map(String::from)
    );
    for other in [USERS, ALL_SERVICES, "S-1-5-11", "S-1-1-0", "S-1-5-4"] {
        assert!(!d.names(other), "observer\\ names {other}");
    }
}

/// The web service writes its log, the observer reads it, no user does: as on
/// Linux, where the journal is not every user's.
#[test]
fn ow6b_the_web_s_log_folder_is_written_by_the_web_service_alone() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ids = data_dirs(&doc);
    let d = folder_dacl(&doc, &ids["web"]);
    let observer = constant("crates/core/src/client/timed_pipe.rs", "OBSERVER_SID");
    let web = constant("crates/core/src/bff_cfg.rs", "SERVICE_SID");
    assert!(d.protected, "web\\ inherits from its parent");
    assert_eq!(d.granted(&web), MODIFY);
    assert_eq!(d.granted(&observer), 0x12_00a9);
    assert_eq!(
        d.writers(),
        [SYSTEM, ADMINISTRATORS, web.as_str()].map(String::from)
    );
    for other in [USERS, ALL_SERVICES, "S-1-5-11", "S-1-1-0", "S-1-5-4"] {
        assert!(!d.names(other), "web\\ names {other}");
    }
}
