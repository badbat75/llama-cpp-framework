//! The gateway in the framework's MSI (step 54, GW8g; ARCHITECTURE.md, "The
//! gateway on Windows (GW8)"). Read from the `.wxs` as XML; nothing here builds
//! or runs an MSI.

use super::features::LocalName;
use super::observer::constant;
use super::*;

const SERVICE: &str = "private-ai-gateway";
const FEATURE: &str = "GatewayFeature";

fn named<'a, 'i>(doc: &'a Document<'i>, tag: &str, name: &str) -> Node<'a, 'i> {
    let found: Vec<_> = elements(doc, tag)
        .into_iter()
        .filter(|n| n.attribute("Name") == Some(name))
        .collect();
    assert_eq!(found.len(), 1, "one {tag} Name=\"{name}\"");
    found[0]
}

fn in_the_gateway_s_feature(doc: &Document, component: Node) -> bool {
    elements(doc, "ComponentRef").into_iter().any(|r| {
        r.attribute("Id") == component.attribute("Id")
            && r.parent_element().is_some_and(|f| {
                f.has_tag_name_local("Feature") && f.attribute("Id") == Some(FEATURE)
            })
    })
}

fn gateway_sid() -> String {
    constant("crates/core/src/gateway_cfg.rs", "SERVICE_SID")
}

/// Shipped off, as on Linux: on demand, started by nothing here. The start type
/// is the switch.
#[test]
fn gw8g_the_service_is_installed_off_as_its_virtual_account() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let s = named(&doc, "ServiceInstall", SERVICE);
    assert_eq!(s.attribute("Type"), Some("ownProcess"));
    assert_eq!(s.attribute("Start"), Some("demand"));
    assert_eq!(s.attribute("ErrorControl"), Some("normal"));
    assert_eq!(s.attribute("Arguments"), Some("service"));
    assert_eq!(
        s.attribute("Account"),
        Some(r"NT SERVICE\private-ai-gateway")
    );
    assert_eq!(s.attribute("Password"), None, "no password: NULL");
    assert_restarts_through_util_service_config(s, SERVICE);
    let c = named(&doc, "ServiceControl", SERVICE);
    assert_eq!(c.attribute("Start"), None);
    assert_eq!(c.attribute("Stop"), Some("both"));
    assert_eq!(c.attribute("Remove"), Some("uninstall"));
}

/// The service runs its component's key path, in the feature of its checkbox.
#[test]
fn gw8g_the_program_is_the_key_path_of_the_gateway_s_component() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    assert!(CARGO_EXES.contains(&"pai-gateway.exe"), "{CARGO_EXES:?}");
    let source = r"$(var.StagingDir)\bin\pai-gateway.exe";
    let component = component_of(named(&doc, "ServiceInstall", SERVICE));
    let files = children(component, "File");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].attribute("Source"), Some(source));
    assert_eq!(files[0].attribute("KeyPath"), Some("yes"));
    assert!(in_the_gateway_s_feature(&doc, component));
    assert!(
        elements(&doc, "Exclude")
            .iter()
            .any(|e| e.attribute("Files") == Some(source)),
        "{source} is harvested too"
    );
}

/// An upgrade from a version with no gateway lays the file down, so it has no
/// first-install condition; one that is there is never touched.
#[test]
fn gw8g_the_settings_are_laid_down_once_and_kept() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let component = component_of(named(&doc, "File", "gateway.ini"));
    let ids = data_dirs(&doc);
    assert_eq!(
        component.attribute("Directory"),
        Some(ids["config"].as_str())
    );
    assert_eq!(component.attribute("NeverOverwrite"), Some("yes"));
    assert_eq!(component.attribute("Permanent"), Some("yes"));
    assert_eq!(component.attribute("Condition"), None);
    assert!(in_the_gateway_s_feature(&doc, component));
}

/// The staged file says what the gateway does with none.
#[test]
fn gw8g_the_staged_settings_are_the_defaults() {
    let set = |text| pai_core::gateway_cfg::listen_set_over(text, &[]);
    let defaults = set("").expect("the defaults");
    assert_eq!(set(crate::common::msi::GATEWAY_INI), Ok(defaults));
    assert!(crate::common::msi::GATEWAY_INI.contains("Bind = localhost"));
    let package = read("xtask/src/windows/package.rs");
    assert!(package.contains(r#"config.join("gateway.ini")"#));
}

/// The log holds client addresses: the gateway writes it, the observer reads
/// it, no user does.
#[test]
fn gw8g_the_log_s_folder_is_written_by_the_gateway_alone() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let ids = data_dirs(&doc);
    let d = folder_dacl(&doc, &ids["gateway"]);
    let observer = constant("crates/core/src/client/timed_pipe.rs", "OBSERVER_SID");
    let gateway = gateway_sid();
    assert!(d.protected, "gateway\\ inherits from its parent");
    assert_eq!(d.granted(&gateway), MODIFY);
    assert_eq!(d.granted(&observer), 0x12_00a9);
    assert_eq!(
        d.writers(),
        [SYSTEM, ADMINISTRATORS, gateway.as_str()].map(String::from)
    );
    for other in [USERS, ALL_SERVICES, "S-1-5-11", "S-1-1-0", "S-1-5-4"] {
        assert!(!d.names(other), "gateway\\ names {other}");
    }
}

/// Windows Installer writes the package's start type at every upgrade and
/// repair: the one that was there is read before the old service goes, and a
/// gateway that was on is set so again and started.
#[test]
fn gw8g_a_gateway_that_was_on_stays_on() {
    let text = read(WXS);
    let doc = Document::parse(&text).expect("the .wxs is XML");
    let search = named(&doc, "RegistrySearch", "Start");
    assert_eq!(
        search.attribute("Key"),
        Some(r"SYSTEM\CurrentControlSet\Services\private-ai-gateway")
    );
    assert_eq!(search.attribute("Type"), Some("raw"));
    let property = search.parent_element().expect("its Property");
    assert_eq!(property.attribute("Id"), Some("GATEWAYSTART"));
    assert_eq!(property.attribute("Secure"), Some("yes"));

    let service = component_of(named(&doc, "ServiceInstall", SERVICE));
    let on = format!(
        "GATEWAYSTART = \"#2\" AND ${} = 3",
        service.attribute("Id").expect("Id")
    );
    for (action, after, command) in [
        (
            "KeepGatewayOn",
            "InstallServices",
            "config private-ai-gateway start= auto",
        ),
        ("StartGateway", "StartServices", "start private-ai-gateway"),
    ] {
        let by_attr = |tag: &str, attr: &str| {
            elements(&doc, tag)
                .into_iter()
                .find(|n| n.attribute(attr) == Some(action))
                .unwrap_or_else(|| panic!("{tag} {attr}=\"{action}\""))
        };
        let custom = by_attr("Custom", "Action");
        assert_eq!(custom.attribute("After"), Some(after));
        assert_eq!(custom.attribute("Condition"), Some(on.as_str()));
        let def = by_attr("CustomAction", "Id");
        assert_eq!(def.attribute("Execute"), Some("deferred"));
        assert_eq!(def.attribute("Impersonate"), Some("no"));
        assert_eq!(def.attribute("Return"), Some("ignore"));
        assert_eq!(
            by_attr("SetProperty", "Id").attribute("Value"),
            Some(format!("\"[System64Folder]sc.exe\" {command}").as_str())
        );
    }
}
