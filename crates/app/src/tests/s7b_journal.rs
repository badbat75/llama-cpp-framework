//! S7b wiring (`ARCHITECTURE.md`, "Strata as the second engine", Logs): the log source of an
//! instance names the unit of the engine its id is in, read from Strata's record directly, with
//! no manager call. Redirects the data tree, so it runs isolated (`tests/mod.rs`).

#[cfg(target_os = "linux")]
use crate::server_control::fake::{self, FakeClient};
#[cfg(target_os = "linux")]
use crate::server_control::read_log;
use crate::server_control::{log_source_for, Kind, LogSource, Os};
#[cfg(target_os = "linux")]
use pai_core::client::InstanceState;
#[cfg(target_os = "linux")]
use pai_core::engine::Engine;

#[cfg(target_os = "linux")]
const ID: &str = "a1b2c3d4";

#[cfg(target_os = "linux")]
/// Strata's record holding `text` under the redirect.
fn write_strata_record(text: &str) {
    let dir = crate::paths::engine_config_dir_of(Engine::Strata);
    std::fs::create_dir_all(&dir).expect("strata config dir");
    std::fs::write(dir.join("instances.ini"), text).expect("strata record");
}

#[cfg(target_os = "linux")]
/// The log source of instance `ID`, and whether the manager was asked anything.
fn log_source_and_calls() -> (LogSource, Vec<String>) {
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Active).with_instance(ID, "kitchen", 8581);
    let source = fake::backend(c).for_instance(ID).log_source();
    let calls = log.lock().unwrap().clone();
    (source, calls)
}

/// S7b.pai_4: an id Strata's record holds reads `strata@<id>.service`, with no manager call.
#[cfg(target_os = "linux")]
pub(crate) fn s7b_pai_4_a_strata_record_id_log_source_is_its_strata_unit_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(root.path());
    write_strata_record(&format!("[{ID}]\nPort = 8581\n"));
    let (source, calls) = log_source_and_calls();
    assert_eq!(
        source,
        LogSource::Journal {
            unit: format!("strata@{ID}.service")
        }
    );
    assert!(
        calls.is_empty(),
        "no manager call to know the engine: {calls:?}"
    );
}

/// S7b.pai_5: an id outside Strata's record reads `llama.cpp@<id>.service` (a guard).
#[cfg(target_os = "linux")]
pub(crate) fn s7b_pai_5_an_id_outside_strata_record_log_source_is_llama_cpp_unit_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(root.path());
    write_strata_record("[ffff0000]\nPort = 8580\n");
    let (source, _calls) = log_source_and_calls();
    assert_eq!(
        source,
        LogSource::Journal {
            unit: format!("llama.cpp@{ID}.service")
        }
    );
}

/// Under the manager the log is the unit's journal on Linux and the
/// service's file `llama-server@default.log` on Windows, read by the file
/// tail; `Direct` reads the per-user file on every OS. (The Windows
/// file's directory is pinned in `server_control_e2e`, under the redirect.)
pub(crate) fn the_log_is_the_journal_on_linux_and_the_services_file_on_windows_e2e() {
    let _root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(_root.path());
    match log_source_for(Kind::Manager, Os::Windows) {
        LogSource::File(p) => {
            assert_eq!(p.file_name().unwrap(), "llama-server@default.log", "{p:?}")
        }
        other => panic!("Windows manager reads the service's file, got {other:?}"),
    }
    for os in [Os::Linux, Os::Windows, Os::MacOs] {
        match log_source_for(Kind::Direct, os) {
            LogSource::File(p) => {
                assert_eq!(p.file_name().unwrap(), "llama-server.log", "{os:?}: {p:?}")
            }
            other => panic!("{os:?}: Direct reads a file, got {other:?}"),
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn the_manager_reads_the_log_from_the_units_journal_without_a_call_e2e() {
    let _root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(_root.path());
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Active));
    assert_eq!(
        b.log_source(),
        LogSource::Journal {
            unit: "llama.cpp@default.service".into()
        }
    );
    assert!(
        log.lock().unwrap().is_empty(),
        "no manager call to know where the log is"
    );
}

#[cfg(target_os = "linux")]
pub(crate) fn v3a_the_journal_unit_is_the_given_instances_e2e() {
    let _root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(_root.path());
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Active).with_instance("kitchen", "kitchen", 8581);
    let b = fake::backend(c).for_instance("kitchen");
    assert_eq!(
        b.log_source(),
        LogSource::Journal {
            unit: "llama.cpp@kitchen.service".into()
        }
    );
}

#[cfg(target_os = "linux")]
/// S7b.pai_6: a Strata record that cannot be read gives an unreadable source, and the read
/// refuses without running journalctl.
pub(crate) fn s7b_pai_6_an_unreadable_strata_record_reads_nothing_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(root.path());
    let dir = crate::paths::engine_config_dir_of(Engine::Strata);
    std::fs::create_dir_all(dir.join("instances.ini")).expect("record as a directory");
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Active).with_instance(ID, "kitchen", 8581);
    let source = fake::backend(c).for_instance(ID).log_source();
    assert!(
        matches!(source, LogSource::Unreadable { .. }),
        "an unreadable record is an unreadable source, got {source:?}"
    );
    let ran = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Vec<String>>::new()));
    let seen = ran.clone();
    let run = move |args: &[String]| {
        seen.lock().unwrap().push(args.to_vec());
        Err(std::io::Error::other("journalctl must not run"))
    };
    assert!(
        read_log(&source, None, 4096, &run).is_err(),
        "the read is refused"
    );
    assert!(
        ran.lock().unwrap().is_empty(),
        "no journalctl ran: {:?}",
        ran.lock().unwrap()
    );
}

/// S7b.pai_7: an id the record cannot hold (`../x`) is refused before the record is read or a
/// unit is built: the reason is the invalid-id text, not the record's read error, and no manager
/// call is made. The record is a directory, so reading it would fail with another reason.
#[cfg(target_os = "linux")]
pub(crate) fn s7b_pai_7_an_invalid_id_is_refused_before_the_record_is_read_e2e() {
    let root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(root.path());
    let dir = crate::paths::engine_config_dir_of(Engine::Strata);
    std::fs::create_dir_all(dir.join("instances.ini")).expect("record as a directory");
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Active);
    let source = fake::backend(c).for_instance("../x").log_source();
    assert_eq!(
        source,
        LogSource::Unreadable {
            reason: pai_core::strings::t("client-invalid-id"),
        },
        "an invalid id is refused by its key"
    );
    assert!(
        log.lock().unwrap().is_empty(),
        "no manager call for an invalid id"
    );
}

/// The manager's log on Linux is the unit's journal.
#[cfg(target_os = "linux")]
pub(crate) fn the_log_is_the_journal_on_linux_e2e() {
    let _root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(_root.path());
    assert_eq!(
        log_source_for(Kind::Manager, Os::Linux),
        LogSource::Journal {
            unit: "llama.cpp@default.service".into()
        }
    );
}
