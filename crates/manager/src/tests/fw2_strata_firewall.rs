//! FW2 (`ARCHITECTURE.md`, "Windows Firewall follows the bind"): the rules of
//! Strata's instances. A rule admits one program, and each backend of Strata has
//! its own `python.exe`, so each backend has its own rule. Each phase redirects
//! the data root, so each runs as an isolated test (registered in `tests/mod.rs`).

use crate::manager::firewall::{
    GATEWAY_RULE, INSTANCES_RULE, STRATA_CUDA_RULE, STRATA_HIP_RULE, WEB_RULE,
};
use crate::manager::service::fakes::{FakeAuthority, FakeResolver, FakeService};
use crate::manager::service::{ActionLog, Manager};
use pai_core::bind::Raw;
use pai_core::engine::Engine;
use std::sync::{Arc, Mutex};

/// The loopback, and `eno1` with an address of the local network.
fn machine() -> Vec<Raw> {
    let raw = |name: &str, loopback: bool, addr: &str| Raw {
        name: name.into(),
        up: true,
        loopback,
        addrs: vec![addr.parse().expect("an IP address")],
    };
    vec![
        raw("lo", true, "127.0.0.1"),
        raw("eno1", false, "192.168.1.5"),
    ]
}

/// The lines of the manager's log.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl ActionLog for Log {
    fn record(&self, line: &str) {
        self.0.lock().expect("the lines").push(line.into());
    }
}

fn manager() -> Manager<FakeService, FakeAuthority, FakeResolver> {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_interfaces(machine)
}

/// The ports of `rule`; `None` when the answer does not name it, so a rule an
/// earlier read made would never be removed.
fn ports(rule: &str) -> Option<Vec<u16>> {
    let all = manager().open_ports().expect("the files are read");
    all.get(rule).map(|ports| ports.iter().copied().collect())
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn write(engine: Engine, name: &str, text: impl AsRef<[u8]>) {
    let dir = crate::paths::engine_config_dir_of(engine);
    std::fs::create_dir_all(&dir).expect("the engine's config folder");
    std::fs::write(dir.join(name), text).expect("seed a file");
}

fn install(backend: &str) {
    let root = crate::paths::strata_install_dir().expect("an install folder under the redirect");
    super::mark_strata_backend(&root.join(backend));
}

/// Strata's record of `(id, instance profile, bind, port)`, with the profiles
/// `on-hip`, `on-cuda` and `on-any`, whose server profile names no backend.
fn seed(instances: &[(&str, &str, &str, u16)]) {
    let mut pool = String::new();
    for (name, backend) in [
        ("hip", "Backend = hip\n"),
        ("cuda", "Backend = cuda\n"),
        ("any", ""),
    ] {
        pool += &format!("[on-{name}]\nServerProfile = {name}\n");
        let server = format!("[Server]\n{backend}");
        write(Engine::Strata, &format!("server@{name}.ini"), server);
    }
    write(Engine::Strata, "instance-profiles.ini", pool);
    let record: String = instances
        .iter()
        .map(|(id, profile, bind, port)| {
            format!(
                "[{id}]\nInstanceProfile = {profile}\nBind = {bind}\nPort = {port}\nEngine = strata\n"
            )
        })
        .collect();
    write(Engine::Strata, "instances.ini", record);
}

/// Each backend's rule has the ports of its own instances beyond the loopback,
/// and llama.cpp's rule its own alone. A profile that names no backend runs the
/// one installed; an instance whose backend cannot be told opens nothing.
pub(crate) fn fw2_each_backend_has_its_own_ports_phase() {
    let _root = fresh_root();
    write(
        Engine::LlamaCpp,
        "server@4d5e6f70.ini",
        "[Server]\nHostname = 127.0.0.1\n",
    );
    write(
        Engine::LlamaCpp,
        "instance-profiles.ini",
        "[3c4d5e6f]\nServerProfile = 4d5e6f70\n",
    );
    write(
        Engine::LlamaCpp,
        "instances.ini",
        "[1a2b3c4d]\nInstanceProfile = 3c4d5e6f\nBind = all\nPort = 23630\n",
    );
    seed(&[
        ("5a7a0001", "on-hip", "all", 23641),
        ("5a7a0002", "on-cuda", "eno1", 23642),
        ("5a7a0003", "on-hip", "localhost", 23643),
        ("5a7a0004", "on-any", "eno1", 23644),
    ]);
    install("hip");
    assert_eq!(ports(STRATA_HIP_RULE), Some(vec![23641, 23644]));
    assert_eq!(ports(STRATA_CUDA_RULE), Some(vec![]), "not installed");
    install("cuda");
    assert_eq!(ports(STRATA_HIP_RULE), Some(vec![23641]));
    assert_eq!(ports(STRATA_CUDA_RULE), Some(vec![23642]));
    assert_eq!(ports(INSTANCES_RULE), Some(vec![23630]));
}

/// No Strata on the machine, or its instances on the loopback alone: no port,
/// and no error.
pub(crate) fn fw2_no_strata_beyond_the_loopback_opens_nothing_phase() {
    let _root = fresh_root();
    let both = || [ports(STRATA_HIP_RULE), ports(STRATA_CUDA_RULE)];
    assert_eq!(both(), [Some(vec![]), Some(vec![])], "no Strata");
    install("hip");
    seed(&[("5a7a0003", "on-hip", "localhost", 23643)]);
    assert_eq!(both(), [Some(vec![]), Some(vec![])], "localhost alone");
}

/// A file of Strata's that cannot be read leaves Strata's rules out of the
/// answer, so they stay as they are, and the other rules are answered as always.
pub(crate) fn fw2_an_unreadable_strata_record_says_nothing_phase() {
    let _root = fresh_root();
    install("hip");
    for file in ["instances.ini", "instance-profiles.ini", "server@hip.ini"] {
        seed(&[("5a7a0001", "on-hip", "all", 23641)]);
        write(Engine::Strata, file, [0xff, 0xfe]);
        let all = manager().open_ports();
        let all = all.unwrap_or_else(|e| panic!("{file} takes every rule with it: {e}"));
        let named: Vec<&str> = all.into_keys().collect();
        assert_eq!(named, [GATEWAY_RULE, INSTANCES_RULE, WEB_RULE], "{file}");
    }
}

/// The files are read every few seconds: the same failure is one line of the log.
pub(crate) fn fw2_an_unreadable_strata_record_is_logged_once_phase() {
    let _root = fresh_root();
    write(Engine::Strata, "instances.ini", [0xff, 0xfe]);
    let log = Log::default();
    let manager = manager().with_log(log.clone());
    for _ in 0..3 {
        let _ = manager.open_ports();
    }
    let lines = log.0.lock().expect("the lines").clone();
    assert_eq!(lines.len(), 1, "{lines:?}");
}

/// Each rule admits its backend's own server, by the path Windows shows for it;
/// a backend that is not installed opens nothing.
#[cfg(windows)]
pub(crate) fn fw2_each_rule_admits_its_backend_s_python_phase() {
    use crate::manager::windows::firewall::opening;
    let _root = fresh_root();
    let root = crate::paths::strata_install_dir().expect("an install folder under the redirect");
    let program = |rule: &str| opening(rule, [23641].into()).program.display().to_string();
    let python = |backend: &str| {
        let root = root.display();
        format!(r"{root}\{backend}\terminal\current\python\python.exe")
    };
    install("hip");
    assert_eq!(program(STRATA_HIP_RULE), python("hip"));
    assert!(opening(STRATA_CUDA_RULE, [23642].into()).ports.is_empty());
    install("cuda");
    assert_eq!(program(STRATA_CUDA_RULE), python("cuda"));
}
