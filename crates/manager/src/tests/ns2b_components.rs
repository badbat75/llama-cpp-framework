//! NS2b of "Settings for PAI's own components" (ARCHITECTURE.md, step 13f): the
//! real `ComponentControl` for systemd, its read half (state, enabled), and the
//! production wiring that uses it.
//!
//! Names the tests assume, the contract for the coder:
//! - `dbus::SystemdComponents::new(Connection)` implements `ComponentControl`
//!   over the systemd client the instances use. `state` asks `LoadUnit` for
//!   `<SERVICE_NAME>.service` (`bff_cfg` / `gateway_cfg` constants), then the
//!   unit's `LoadState` and `ActiveState`: `LoadState` "not-found" is `Ok(None)`,
//!   else the `ActiveState` as `SystemdService::status` maps it. `enabled` is
//!   `GetUnitFileState` == "enabled". A refused call is `Err(ServiceError)`.
//! - `dbus::build_manager(Connection)` is the manager `serve()` wires (serve
//!   calls it with the system connection), with `SystemdComponents` as its
//!   components. A p2p connection stands in for the bus here.
//! - A gateway.ini the gateway's own parser refuses (a repeated `Listen`, the
//!   strict reader refuses a key given twice) answers value `None`, effective
//!   `None` and reason `node-file-unreadable [gateway.ini]`: no line is trusted
//!   from a file the gateway would not start on.
//!
//! The systemd stand-in is a p2p peer, never the system bus.

use crate::manager::dbus::{build_manager, SystemdComponents};
use crate::manager::service::{Caller, Component, ComponentControl, UnitState};
use pai_core::client::Reason;
use std::sync::{Arc, Mutex};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

type Log = Arc<Mutex<Vec<String>>>;

/// One unit of the stand-in: what systemd answers for it.
#[derive(Clone)]
struct Unit {
    name: String,
    load: &'static str,
    active: &'static str,
    file: &'static str,
}

struct FakeManager {
    log: Log,
    units: Vec<Unit>,
}

fn path_of(name: &str) -> String {
    format!(
        "/org/freedesktop/systemd1/unit/{}",
        name.replace(['-', '.'], "_")
    )
}

#[zbus::interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn load_unit(&self, name: String) -> zbus::fdo::Result<OwnedObjectPath> {
        self.log.lock().unwrap().push(format!("LoadUnit {name}"));
        let known = self.units.iter().any(|u| u.name == name);
        let path = if known {
            path_of(&name)
        } else {
            path_of("none")
        };
        Ok(OwnedObjectPath::try_from(path).unwrap())
    }

    fn get_unit_file_state(&self, file: String) -> zbus::fdo::Result<String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("GetUnitFileState {file}"));
        self.units
            .iter()
            .find(|u| u.name == file)
            .map(|u| u.file.to_string())
            .ok_or_else(|| zbus::fdo::Error::FileNotFound(file))
    }
}

struct FakeUnit {
    load: &'static str,
    active: &'static str,
}

#[zbus::interface(name = "org.freedesktop.systemd1.Unit")]
impl FakeUnit {
    #[zbus(property)]
    fn load_state(&self) -> String {
        self.load.to_string()
    }
    #[zbus(property)]
    fn active_state(&self) -> String {
        self.active.to_string()
    }
}

fn unit(name: &str, load: &'static str, active: &'static str, file: &'static str) -> Unit {
    Unit {
        name: format!("{name}.service"),
        load,
        active,
        file,
    }
}

fn gateway_unit() -> String {
    format!("{}.service", pai_core::gateway_cfg::SERVICE_NAME)
}

fn bff_unit() -> String {
    format!("{}.service", pai_core::bff_cfg::SERVICE_NAME)
}

/// A client connection to a stand-in systemd holding `units` (any other name
/// loads as `not-found`), the server connection to keep alive, and its log.
fn systemd(units: Vec<Unit>) -> (Connection, Connection, Log) {
    use std::os::unix::net::UnixStream;
    use zbus::blocking::connection::Builder;
    let log = Log::default();
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let served = units.clone();
    let manager = FakeManager {
        log: log.clone(),
        units,
    };
    let server = std::thread::spawn(move || {
        let mut b = Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at("/org/freedesktop/systemd1", manager)
            .expect("serve_at");
        for u in &served {
            b = b
                .serve_at(
                    path_of(&u.name),
                    FakeUnit {
                        load: u.load,
                        active: u.active,
                    },
                )
                .expect("serve unit");
        }
        b = b
            .serve_at(
                path_of("none"),
                FakeUnit {
                    load: "not-found",
                    active: "inactive",
                },
            )
            .expect("serve missing");
        b.build().expect("server connection")
    });
    let client = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("client connection");
    (client, server.join().expect("server thread"), log)
}

fn logged(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

/// NS2b.1: the state of each component's own unit, by the constants' names.
#[test]
fn ns2b_the_state_is_the_active_state_of_the_components_own_unit() {
    let (client, _server, log) = systemd(vec![
        unit(
            pai_core::gateway_cfg::SERVICE_NAME,
            "loaded",
            "active",
            "enabled",
        ),
        unit(
            pai_core::bff_cfg::SERVICE_NAME,
            "loaded",
            "failed",
            "enabled",
        ),
    ]);
    let c = SystemdComponents::new(client);
    assert_eq!(c.state(Component::Gateway), Ok(Some(UnitState::Active)));
    assert_eq!(c.state(Component::Bff), Ok(Some(UnitState::Failed)));
    assert_eq!(
        logged(&log),
        [
            format!("LoadUnit {}", gateway_unit()),
            format!("LoadUnit {}", bff_unit())
        ]
    );
}

/// NS2b.2: every other active state maps as the instances' status does.
#[test]
fn ns2b_the_other_active_states_map_as_an_instance_status_does() {
    for (word, want) in [
        ("inactive", UnitState::Inactive),
        ("activating", UnitState::Activating),
        ("deactivating", UnitState::Deactivating),
        ("reloading", UnitState::Inactive),
    ] {
        let (client, _server, _log) = systemd(vec![unit(
            pai_core::gateway_cfg::SERVICE_NAME,
            "loaded",
            word,
            "disabled",
        )]);
        assert_eq!(
            SystemdComponents::new(client).state(Component::Gateway),
            Ok(Some(want)),
            "{word}"
        );
    }
}

/// NS2b.3: a unit systemd does not have (`LoadState` not-found, which `LoadUnit`
/// answers for any name) is `None`, not inactive.
#[test]
fn ns2b_a_unit_systemd_does_not_have_is_none() {
    let (client, _server, _log) = systemd(vec![]);
    let c = SystemdComponents::new(client);
    assert_eq!(c.state(Component::Gateway), Ok(None));
    assert_eq!(c.state(Component::Bff), Ok(None));
}

/// NS2b.4: enabled is the unit file state "enabled" and nothing else.
#[test]
fn ns2b_enabled_is_the_unit_file_state_enabled() {
    for (word, want) in [
        ("enabled", true),
        ("disabled", false),
        ("masked", false),
        ("enabled-runtime", false),
        ("static", false),
    ] {
        let (client, _server, log) = systemd(vec![unit(
            pai_core::gateway_cfg::SERVICE_NAME,
            "loaded",
            "inactive",
            word,
        )]);
        assert_eq!(
            SystemdComponents::new(client).enabled(Component::Gateway),
            Ok(want),
            "{word}"
        );
        assert_eq!(
            logged(&log),
            [format!("GetUnitFileState {}", gateway_unit())]
        );
    }
}

/// NS2b.5: a dead connection is the call's failure, never a quiet "not installed".
#[test]
fn ns2b_a_dead_systemd_is_an_error_not_none() {
    let (client, server, _log) = systemd(vec![]);
    drop(server);
    let c = SystemdComponents::new(client);
    assert!(c.state(Component::Gateway).is_err());
    assert!(c.enabled(Component::Gateway).is_err());
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn write_system(name: &str, text: &str) {
    let dir = crate::paths::system_config_dir();
    std::fs::create_dir_all(&dir).expect("the system config folder");
    std::fs::write(dir.join(name), text).expect("seed a system file");
}

/// NS2b.6: the manager `serve()` builds reads the gateway unit through systemd:
/// an enabled, active unit with a gateway.ini is installed, enabled and active.
pub(crate) fn ns2b_the_production_manager_reads_the_gateway_unit_through_systemd_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23650\n");
    let (client, _server, log) = systemd(vec![unit(
        pai_core::gateway_cfg::SERVICE_NAME,
        "loaded",
        "active",
        "enabled",
    )]);
    let reply = build_manager(client)
        .node_settings(&Caller(":1.42".into()))
        .expect("answered");
    assert!(reply.gateway.installed, "{reply:?}");
    assert!(reply.gateway.enabled, "{reply:?}");
    assert_eq!(reply.gateway.state, "active");
    assert!(
        logged(&log).contains(&format!("LoadUnit {}", gateway_unit())),
        "systemd was asked about the gateway unit: {:?}",
        logged(&log)
    );
}

/// NS2b.7: the same manager over a systemd with no gateway unit says not installed.
pub(crate) fn ns2b_the_production_manager_with_no_gateway_unit_is_not_installed_phase() {
    let _dir = fresh_root();
    write_system("gateway.ini", "[Gateway]\nListen = 127.0.0.1:23650\n");
    let (client, _server, _log) = systemd(vec![]);
    let reply = build_manager(client)
        .node_settings(&Caller(":1.42".into()))
        .expect("answered");
    assert!(!reply.gateway.installed, "{reply:?}");
    assert_eq!(
        reply.gateway_row, None,
        "GQ2c review: a gateway.ini with no unit gives no row"
    );
}

/// NS2b.8: a gateway.ini with `Listen` twice is refused by the gateway's own
/// parser (a key given twice), so the row carries no value and no effective
/// address, and the file's reason, rather than a value and an address that
/// could come from different lines.
pub(crate) fn ns2b_a_repeated_listen_in_gateway_ini_is_a_refused_file_phase() {
    let _dir = fresh_root();
    write_system(
        "gateway.ini",
        "[Gateway]\nListen = 127.0.0.1:1111\nListen = 127.0.0.1:2222\n",
    );
    let (client, _server, _log) = systemd(vec![unit(
        pai_core::gateway_cfg::SERVICE_NAME,
        "loaded",
        "active",
        "enabled",
    )]);
    let reply = build_manager(client)
        .node_settings(&Caller(":1.42".into()))
        .expect("answered");
    let row = reply
        .settings
        .iter()
        .find(|r| r.name == "gateway.listen")
        .expect("gateway.listen row");
    assert_eq!(row.value, None, "{row:?}");
    assert_eq!(row.effective, None, "{row:?}");
    assert_eq!(
        row.reason,
        Some(Reason {
            key: "node-file-unreadable".into(),
            args: vec!["gateway.ini".into()]
        }),
        "{row:?}"
    );
}

/// NS2b.9 (guard): bff.ini with `Listen` twice is read by the bff's lenient
/// parser, which takes the last line, so value and effective are that line
/// and there is no reason.
pub(crate) fn ns2b_a_repeated_listen_in_bff_ini_answers_the_last_line_phase() {
    let _dir = fresh_root();
    write_system(
        "bff.ini",
        "[Bff]\nListen = 127.0.0.1:1111\nListen = 127.0.0.1:2222\n",
    );
    let (client, _server, _log) = systemd(vec![]);
    let reply = build_manager(client)
        .node_settings(&Caller(":1.42".into()))
        .expect("answered");
    let row = reply
        .settings
        .iter()
        .find(|r| r.name == "web.listen")
        .expect("web.listen row");
    assert_eq!(row.value.as_deref(), Some("127.0.0.1:2222"), "{row:?}");
    assert_eq!(row.effective.as_deref(), Some("127.0.0.1:2222"), "{row:?}");
    assert_eq!(row.reason, None, "{row:?}");
}
