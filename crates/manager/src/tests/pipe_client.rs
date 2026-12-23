//! pai-core's stream client of the manager (`pai_core::client::pipe`)
//! against the real server (`manager::pipe::serve_stream`) over the core's
//! fakes, joined by a Unix socket pair: the named pipe's OS-neutral half.
//! Every client stream has a read deadline: a server that panics or hangs
//! fails the test, not hangs it.

use crate::manager::pipe::serve_stream;
use crate::manager::service::fakes::render_bound;
use crate::manager::service::fakes::{Call, FakeAuthority, FakeResolver, FakeService};
use crate::manager::service::{
    plain, real_model_files, withheld, Action, Caller, Manager, UnitState,
};
use pai_core::checks::Refusal;
use pai_core::client::pipe::PipeClient;
use pai_core::client::{ClientError, InstanceState, ManagerClient};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

/// The longest a client waits for a reply.
const DEADLINE: Duration = Duration::from_secs(10);

/// `core` served as `caller` on one end of a socket pair, on its own
/// thread; pai-core's client on the other end. The server's thread ends
/// with the connection.
pub(crate) fn connect(
    core: &Arc<Core>,
    caller: &Caller,
) -> (JoinHandle<std::io::Result<()>>, PipeClient<UnixStream>) {
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    s1.set_read_timeout(Some(DEADLINE)).expect("read timeout");
    let core = core.clone();
    let caller = caller.clone();
    let server = std::thread::spawn(move || serve_stream(&core, caller, s0));
    (server, PipeClient::new(s1))
}

fn core_in(state: UnitState, allow: bool, failing: &[&str]) -> Arc<Core> {
    let mut service = FakeService::new();
    service.state = state;
    service.failing = failing.iter().map(|s| s.to_string()).collect();
    Arc::new(
        Manager::new(service, FakeAuthority::new(allow), FakeResolver::lan())
            .with_group(crate::manager::service::fakes::FakeGroup::new()),
    )
}

/// A core whose units are seen `state`, except the ids in `running`, seen
/// active, with the ids in `failing` failing every call.
fn core_units(state: UnitState, allow: bool, failing: &[&str], running: &[&str]) -> Arc<Core> {
    let mut service = FakeService::new().running(running);
    service.state = state;
    service.failing = failing.iter().map(|s| s.to_string()).collect();
    Arc::new(
        Manager::new(service, FakeAuthority::new(allow), FakeResolver::lan())
            .with_group(crate::manager::service::fakes::FakeGroup::new()),
    )
}

pub(crate) fn core(allow: bool, failing: &[&str]) -> Arc<Core> {
    core_in(UnitState::Active, allow, failing)
}

fn calls(c: &Arc<Core>) -> Vec<Call> {
    c.service().calls.lock().unwrap().clone()
}

/// The calls that are not unit state reads: decision PR makes every list ask one `Status` per row,
/// so a pin that a write touches no unit leaves those out.
fn unit_calls(c: &Arc<Core>) -> Vec<Call> {
    calls(c)
        .into_iter()
        .filter(|call| !matches!(call, Call::Status(_)))
        .collect()
}

fn asked(c: &Arc<Core>) -> Vec<(Caller, Action)> {
    c.authority().asked.lock().unwrap().clone()
}

/// The client's connection closed: the server's thread ends cleanly.
pub(crate) fn hang_up(server: JoinHandle<std::io::Result<()>>, client: PipeClient<UnixStream>) {
    drop(client);
    let deadline = std::time::Instant::now() + DEADLINE;
    while !server.is_finished() {
        assert!(
            std::time::Instant::now() < deadline,
            "the server did not end with its connection"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = server.join().expect("the server thread panicked");
    assert!(
        result.is_ok(),
        "a client that hangs up is a clean end: {result:?}"
    );
}

/// E2E phase for the stream client against the server, for one of this crate's
/// isolated phase tests to call (`src/tests/mod.rs`): it runs in a child
/// process of its own (`pai_core::isolated::isolated`), where it sets the
/// process-wide `PRIVATE_AI_DATA_ROOT` redirect.
pub(crate) fn manager_pipe_client_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    let default_ini = "[Server]\nPort = 8080\nHostname = 0.0.0.0\n";
    let broken_ini = "[Server]\nPort = 8090\nHostname = 127.0.0.1\n";
    let model_profiles = real_model_files(
        dir.path(),
        "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
    );
    let record = "[default]\nServerProfile = default\n\n[broken]\nServerProfile = broken\n\n[lan-2]\nServerProfile = big\n";
    std::fs::write(sys.join("server@default.ini"), default_ini).expect("write default");
    std::fs::write(sys.join("server@broken.ini"), broken_ini).expect("write broken");
    std::fs::write(sys.join("models.ini"), &model_profiles).expect("write presets");
    std::fs::write(sys.join("instances.ini"), record).expect("write instances");
    // The instance profiles (IP4b: `CreateInstance` names one). `pipe-i` and
    // `pipe-n` are the names the create block gives, on server profiles of
    // their own; `default` and `broken` are the profiles of the record's own
    // instances, so the create's refusal of a profile in use has one.
    std::fs::write(
        sys.join("instance-profiles.ini"),
        "[pipe-i]\nServerProfile = pipe-i\n\n[pipe-n]\nServerProfile = pipe-n\n\n[default]\nServerProfile = default\n\n[broken]\nServerProfile = broken\n",
    )
    .expect("write instance profiles");
    // A start loads the instance's render and refuses one with nothing to run.
    // The render is the manager's, from the pool and the assignment, so the
    // fixture assigns the profile and writes the render it renders.
    std::fs::write(
        sys.join("assignments.ini"),
        "[default]\nQwen3.8-27B = on\n\n[broken]\nQwen3.8-27B = on\n",
    )
    .expect("write assignments");
    for id in ["default", "broken"] {
        std::fs::write(
            sys.join(format!("models@{id}.ini")),
            "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
        )
        .expect("write render");
    }
    // Each of the two launched on the pair standing now (IP3c): its `applied`
    // record is what makes a later write's drift compare answer a real launch.
    // `lan-2` has no render of its own (its server profile has no file), so it
    // applied nothing and its state is asked for nothing.
    for id in ["default", "broken"] {
        crate::manager::service::write_applied(id).expect("the applied record");
    }
    // Opaque to the core; shaped like the Windows user SIDs the pipe's
    // client token will give.
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let bob = Caller("S-1-5-21-3623811015-3361044348-30300820-1014".into());

    // ── A connection with no identity: every change refused, nobody asked
    {
        let c = core(true, &[]);
        let (server, client) = connect(&c, &Caller(String::new()));
        assert_eq!(client.start("default"), Err(ClientError::NotAuthorized));
        assert_eq!(client.stop("default"), Err(ClientError::NotAuthorized));
        assert_eq!(client.restart("default"), Err(ClientError::NotAuthorized));
        assert_eq!(
            client.write_file("models.ini", "[x]\nmodel = /m/x.gguf\n", false),
            Err(ClientError::NotAuthorized)
        );
        // The compare and swap write is the same guarded call: no identity,
        // no write, nobody asked.
        assert_eq!(
            client.write_file_if("models.ini", "[x]\nmodel = /m/x.gguf\n", ""),
            Err(ClientError::NotAuthorized)
        );
        // An instance file can hold a secret (OpencodeApiKey): its read
        // needs the control authorization, refused here unasked.
        assert_eq!(
            client.read_file("server@default.ini"),
            Err(ClientError::NotAuthorized),
            "an instance file read with no identity"
        );
        assert_eq!(
            client.read_file("server@nope.ini"),
            Err(ClientError::NotAuthorized),
            "refused before it is known whether the instance exists"
        );
        assert_eq!(calls(&c), vec![]);
        assert_eq!(asked(&c), vec![]);
        // The model profile files, list and status need no caller.
        assert_eq!(
            client.list_instances(),
            Ok(vec![
                "broken".to_string(),
                "default".to_string(),
                "lan-2".to_string()
            ]),
            "the sections of instances.ini are the instances: lan-2 has no profile file of its own"
        );
        assert_eq!(client.status("default"), Ok(InstanceState::Active));
        // `Instances` is answered with no identity too, and its rows name the
        // server profile of each instance: the client reads the server file as
        // `server@<server_profile>.ini`, which is not `server@<id>.ini`.
        assert_eq!(
            client
                .instances()
                .expect("the rows")
                .iter()
                .map(|i| (i.id.as_str(), i.server_profile.as_deref(), i.port))
                .collect::<Vec<_>>(),
            vec![
                ("broken", Some("broken"), 8090),
                ("default", Some("default"), 8080),
                ("lan-2", Some("big"), 0),
            ],
            "each row names the profile its section names, the port read from that \
             profile's file: lan-2's profile has no file, so port 0"
        );
        assert_eq!(
            client.read_file("models.ini"),
            Ok(Some(plain(&model_profiles)))
        );
        assert_eq!(
            client.read_file("instances.ini"),
            Ok(Some(plain(record))),
            "the instance record, read with no identity, as assignments.ini"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("models.ini")).unwrap(),
            model_profiles,
            "a refused write leaves the file"
        );
        // Start at boot: the change needs an identity, the read none.
        assert_eq!(
            client.set_boot_enabled("default", true),
            Err(ClientError::NotAuthorized)
        );
        assert_eq!(client.boot_enabled("default"), Ok(false));
        assert_eq!(asked(&c), vec![], "nobody asked");
        hang_up(server, client);
    }

    // ── The API key withheld from a caller without configure ────────────
    // The client hands back what the manager said: the key line blanked
    // and `withheld`, or the file as saved for an administrator.
    {
        let keyed = "[Server]\nPort = 8082\nHostname = 127.0.0.1\nOpencodeApiKey = sk-local-3f9a\n";
        std::fs::write(sys.join("server@keyed.ini"), keyed).expect("write keyed");
        for configure in [false, true] {
            let c = Arc::new(
                Manager::new(
                    FakeService::new(),
                    FakeAuthority::new(true).quietly(configure),
                    FakeResolver::lan(),
                )
                .with_group(crate::manager::service::fakes::FakeGroup::new()),
            );
            let (server, client) = connect(&c, &alice);
            let expected = if configure {
                plain(keyed)
            } else {
                withheld("[Server]\nPort = 8082\nHostname = 127.0.0.1\nOpencodeApiKey =\n")
            };
            assert_eq!(
                client.read_file("server@keyed.ini"),
                Ok(Some(expected)),
                "configure: {configure}"
            );
            assert_eq!(
                client.read_file("models.ini"),
                Ok(Some(plain(&model_profiles))),
                "a preset file is never withheld"
            );
            hang_up(server, client);
        }
        std::fs::remove_file(sys.join("server@keyed.ini")).expect("remove keyed");
    }

    // ── A write that keeps the API key the caller never saw ──────────────
    // The client passes `keep_api_key` through: the blanked line saved back
    // takes the manager's key; without it the key is dropped, as before.
    {
        let keyed = "[Server]\nPort = 8082\nHostname = 127.0.0.1\nOpencodeApiKey = sk-local-3f9a\n";
        let blanked = "[Server]\nPort = 8083\nHostname = 127.0.0.1\nOpencodeApiKey =\n";
        for keep in [true, false] {
            std::fs::write(sys.join("server@keyed.ini"), keyed).expect("write keyed");
            let c = core(true, &[]);
            let (server, client) = connect(&c, &alice);
            assert_eq!(
                client.write_file("server@keyed.ini", blanked, keep),
                Ok(()),
                "keep: {keep}"
            );
            let expected = if keep {
                blanked.replace("OpencodeApiKey =\n", "OpencodeApiKey = sk-local-3f9a\n")
            } else {
                blanked.to_string()
            };
            assert_eq!(
                std::fs::read_to_string(sys.join("server@keyed.ini")).expect("read keyed"),
                expected,
                "keep: {keep}"
            );
            hang_up(server, client);
        }
        std::fs::remove_file(sys.join("server@keyed.ini")).expect("remove keyed");
    }

    // ── A caller the authority refuses: asked as the connection's caller ─
    {
        let c = core(false, &[]);
        let (server, client) = connect(&c, &alice);
        assert_eq!(client.start("default"), Err(ClientError::NotAuthorized));
        assert_eq!(
            client.write_file("models.ini", "", false),
            Err(ClientError::NotAuthorized)
        );
        assert_eq!(
            client.read_file("server@default.ini"),
            Err(ClientError::NotAuthorized),
            "a refused caller reads no instance file"
        );
        assert_eq!(calls(&c), vec![], "a refused caller starts nothing");
        assert_eq!(
            asked(&c),
            vec![
                (alice.clone(), Action::Control),
                (alice.clone(), Action::Tune),
                (alice.clone(), Action::Control)
            ]
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("models.ini")).unwrap(),
            model_profiles
        );
        // Start at boot: refused under configure, nothing changed.
        assert_eq!(
            client.set_boot_enabled("default", true),
            Err(ClientError::NotAuthorized)
        );
        assert_eq!(asked(&c)[3..], [(alice.clone(), Action::Configure)]);
        assert_eq!(calls(&c), vec![], "a refused caller enables nothing");
        assert_eq!(client.boot_enabled("default"), Ok(false));
        hang_up(server, client);
    }

    // ── Two connections on one core: each asks as its own caller ─────────
    {
        let c = core(true, &[]);
        let (server_a, client_a) = connect(&c, &alice);
        let (server_b, client_b) = connect(&c, &bob);
        assert_eq!(client_a.start("default"), Ok(()));
        assert_eq!(client_b.stop("default"), Ok(()));
        assert_eq!(client_a.restart("default"), Ok(()));
        assert_eq!(
            asked(&c),
            vec![
                (alice.clone(), Action::Control),
                (bob.clone(), Action::Control),
                (alice.clone(), Action::Control)
            ]
        );
        assert_eq!(
            calls(&c),
            vec![
                Call::Start("default".into()),
                Call::Stop("default".into()),
                Call::Restart("default".into())
            ]
        );
        hang_up(server_a, client_a);
        hang_up(server_b, client_b);
    }

    // ── An authorized caller: every method round-trips ───────────────────
    {
        let c = core(true, &["broken"]);
        let (server, client) = connect(&c, &alice);

        assert_eq!(client.start("default"), Ok(()));
        assert_eq!(client.stop("default"), Ok(()));
        assert_eq!(client.restart("default"), Ok(()));
        assert_eq!(
            calls(&c),
            vec![
                Call::Start("default".into()),
                Call::Stop("default".into()),
                Call::Restart("default".into())
            ]
        );
        assert_eq!(asked(&c), vec![(alice.clone(), Action::Control); 3]);

        assert_eq!(
            client.read_file("models.ini"),
            Ok(Some(plain(&model_profiles)))
        );
        assert_eq!(
            client.read_file("models.ini.disabled"),
            Ok(None),
            "a missing file"
        );
        // A file whose text is empty is not a missing one.
        std::fs::write(sys.join("models.ini.disabled"), "").expect("empty file");
        assert_eq!(client.read_file("models.ini.disabled"), Ok(Some(plain(""))));
        std::fs::remove_file(sys.join("models.ini.disabled")).unwrap();

        let lan2 = "[Server]\nPort = 8081\nHostname = gpu-box.lan\n";
        assert_eq!(client.write_file("server@lan-2.ini", lan2, false), Ok(()));
        assert_eq!(
            std::fs::read_to_string(sys.join("server@lan-2.ini")).unwrap(),
            lan2
        );
        assert_eq!(
            client.list_instances(),
            Ok(vec![
                "broken".to_string(),
                "default".to_string(),
                "lan-2".to_string()
            ])
        );
        assert_eq!(client.read_file("server@lan-2.ini"), Ok(Some(plain(lan2))));

        // The instance record: a client reads it and never writes it.
        let swapped = "[default]\nServerProfile = big\n";
        assert_eq!(
            client.read_file("instances.ini"),
            Ok(Some(plain(record))),
            "an authorized client reads the record"
        );
        assert_eq!(
            client.write_file("instances.ini", swapped, false),
            Err(ClientError::BadFileName),
            "the record is not writable"
        );
        assert_eq!(
            client.write_file_if("instances.ini", swapped, ""),
            Err(ClientError::BadFileName),
            "not through the compare and swap write either"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).expect("read instances"),
            record,
            "a refused write leaves the record"
        );

        // Every refusal of the manager, as its own error, as over D-Bus.
        for bad in ["", "../x", "Default", "a_b"] {
            assert_eq!(
                client.status(bad),
                Err(ClientError::InvalidId),
                "status {bad:?}"
            );
            assert_eq!(
                client.start(bad),
                Err(ClientError::InvalidId),
                "start {bad:?}"
            );
        }
        assert_eq!(client.start("lan-3"), Err(ClientError::NoInstance));
        assert_eq!(client.restart("lan-3"), Err(ClientError::NoInstance));
        match client.start("broken") {
            Err(ClientError::Service(m)) => assert!(
                m.contains("llama.cpp@broken.service failed"),
                "the service manager's own message: {m:?}"
            ),
            other => panic!("start broken: {other:?}"),
        }
        for bad in ["../x", "server.ini", "settings.ini", "/etc/passwd"] {
            assert_eq!(
                client.read_file(bad),
                Err(ClientError::BadFileName),
                "{bad:?}"
            );
            assert_eq!(
                client.write_file(bad, "x", false),
                Err(ClientError::BadFileName),
                "{bad:?}"
            );
        }
        // The address check judges a profile an instance runs, so the record
        // names lan-3 and its profile while these writes are made, and the
        // record goes back to what it was once they are done.
        std::fs::write(
            sys.join("instances.ini"),
            format!("{record}\n[lan-3]\nServerProfile = lan-3\n"),
        )
        .expect("write record with lan-3");
        assert_eq!(
            client.write_file(
                "server@lan-3.ini",
                "[Server]\nPort = 8080\nHostname = 127.0.0.1\n",
                false
            ),
            Err(ClientError::AddressInUse("default".into()))
        );
        assert_eq!(
            client.write_file(
                "server@lan-3.ini",
                "[Server]\nPort = 8082\nHostname = nowhere.invalid\n",
                false
            ),
            Err(ClientError::UnresolvableHost("nowhere.invalid".into()))
        );
        assert_eq!(
            client.write_file(
                "server@default.ini",
                "[Server]\nPort = 70000\nHostname = 127.0.0.1\n",
                false
            ),
            Err(ClientError::Invalid(Refusal {
                key: "not-whole-number-in-range",
                values: vec!["Port".into(), "70000".into(), "1".into(), "65535".into()],
            }))
        );
        // Values with spaces, a backslash and a non-ASCII letter come back whole.
        assert_eq!(
            client.write_file(
                "models.ini",
                "[Qwen 3 (v2) é]\nmodel = /models/q.gguf\n",
                false
            ),
            Err(ClientError::Invalid(Refusal {
                key: "invalid-model-profile-id",
                values: vec!["Qwen 3 (v2) é".into()],
            }))
        );
        assert_eq!(
            client.write_file(
                "models.ini",
                &format!(
                    "{model_profiles}[m]\nmodel = /models/m.gguf\noverride-tensor = blk\\.0\\.ffn_up_exps\n"
                ), false
            ),
            Err(ClientError::Invalid(Refusal {
                key: "override-no-device",
                values: vec!["1".into(), r"blk\.0\.ffn_up_exps".into()],
            }))
        );
        assert!(
            !sys.join("server@lan-3.ini").exists(),
            "refused writes write nothing"
        );
        std::fs::write(sys.join("instances.ini"), record).expect("restore the record");
        assert_eq!(
            client.list_instances(),
            Ok(vec![
                "broken".to_string(),
                "default".to_string(),
                "lan-2".to_string()
            ]),
            "the record is back to its three sections"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("server@default.ini")).unwrap(),
            default_ini
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("models.ini")).unwrap(),
            model_profiles
        );

        // A read that fails for another reason than a missing file.
        std::fs::create_dir(sys.join("models.ini.disabled")).expect("dir in the way");
        match client.read_file("models.ini.disabled") {
            Err(ClientError::Io(kind)) => assert!(!kind.is_empty(), "the kind"),
            other => panic!("read of a directory: {other:?}"),
        }
        std::fs::remove_dir(sys.join("models.ini.disabled")).unwrap();

        // Start at boot, both ways, and its refusals, as over D-Bus.
        assert_eq!(client.boot_enabled("default"), Ok(false));
        assert_eq!(client.set_boot_enabled("default", true), Ok(()));
        assert_eq!(client.boot_enabled("default"), Ok(true));
        assert_eq!(client.set_boot_enabled("default", false), Ok(()));
        assert_eq!(client.boot_enabled("default"), Ok(false));
        assert_eq!(client.boot_enabled("lan-3"), Err(ClientError::NoInstance));
        assert_eq!(
            client.set_boot_enabled("lan-3", true),
            Err(ClientError::NoInstance)
        );
        assert_eq!(client.boot_enabled("../x"), Err(ClientError::InvalidId));
        assert_eq!(
            client.set_boot_enabled("Default", true),
            Err(ClientError::InvalidId)
        );
        match client.set_boot_enabled("broken", true) {
            Err(ClientError::Service(m)) => assert!(
                m.contains("llama.cpp@broken.service failed"),
                "the service manager's own message: {m:?}"
            ),
            other => panic!("set_boot_enabled broken: {other:?}"),
        }

        // A file of non-ASCII text with every JSON escape round-trips whole.
        let tricky = "[m]\nmodel = /models/é \"q\"\\\t\u{1}.gguf\n";
        std::fs::write(sys.join("models.ini.disabled"), tricky).expect("tricky file");
        assert_eq!(
            client.read_file("models.ini.disabled"),
            Ok(Some(plain(tricky)))
        );
        std::fs::remove_file(sys.join("models.ini.disabled")).unwrap();
        hang_up(server, client);
    }

    // ── Every state the manager reports ──────────────────────────────────
    for (state, expected) in [
        (UnitState::Inactive, InstanceState::Inactive),
        (UnitState::Failed, InstanceState::Failed),
        (UnitState::Activating, InstanceState::Activating),
        (UnitState::Deactivating, InstanceState::Deactivating),
    ] {
        let c = core_in(state, true, &[]);
        let (server, client) = connect(&c, &alice);
        assert_eq!(client.status("default"), Ok(expected), "{state:?}");
        hang_up(server, client);
    }

    // ── The compare and swap write, end to end ────────────────────────────
    // The same rule as over D-Bus, over the named pipe's frame: the content
    // on the wire is the file's own bytes, a caller holding a content the
    // file no longer holds gets `ClientError::Changed` with the file left
    // alone, and a file that is not there is `Changed` too.
    {
        let c = core(true, &[]);
        let (server, client) = connect(&c, &alice);
        let base = std::fs::read_to_string(sys.join("models.ini")).expect("read presets");
        let more = format!("{base}[Qwen3.8-14B]\nmodel = /models/Qwen3.8-14B-Q4_K_M.gguf\n");
        assert_eq!(
            client.write_file_if("models.ini", &more, &base).map(|_| ()),
            Ok(()),
            "a caller holding the file's content writes"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("models.ini")).unwrap(),
            more,
            "the fresh content landed"
        );
        assert_eq!(
            client.write_file_if("models.ini", &base, &base),
            Err(ClientError::Changed),
            "a caller holding a content the file no longer holds"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("models.ini")).unwrap(),
            more,
            "the refused write changed nothing on the way to the error"
        );
        assert_eq!(
            client.write_file_if(
                "server@nope.ini",
                "[Server]\nPort = 8080\nHostname = 127.0.0.1\n",
                ""
            ),
            Err(ClientError::Changed),
            "no file, no match"
        );
        assert_eq!(
            asked(&c),
            vec![
                (alice.clone(), Action::Tune),
                (alice.clone(), Action::Tune),
                (alice.clone(), Action::Configure),
            ],
            "the guarded call the plain write is, at every call"
        );
        assert_eq!(
            calls(&c),
            vec![
                Call::Status("default".into()),
                Call::Status("broken".into()),
            ],
            "IP3c: the accepted compare-and-swap answers the apply, whose drift compare asks \
             the state of the two instances whose pair moved off the pair their launch \
             recorded, in the record's order, and asks no unit verb; `lan-2` has no pair, so it \
             applied nothing and is asked for nothing; the two refused writes ask nothing"
        );
        hang_up(server, client);
        std::fs::write(sys.join("models.ini"), model_profiles).expect("restore presets");
    }

    // ── The label of an instance, end to end ─────────────────────────────
    // The same verb as over D-Bus, over the named pipe's frame: `Instances`
    // answers the label beside the id, the accepted text lands trimmed, the
    // empty text REMOVES the key, and every refusal is the core's own error
    // with the record untouched. The label is metadata: no unit is touched and
    // the instance runs the whole time. UL1b adds the display name to the row:
    // the label, else `<engine> :<port>` of the section.
    {
        let seeded =
            "[default]\nServerProfile = default\nPort = 8080\n\n[lan-2]\nServerProfile = big\nLabel = GPU box\n";
        std::fs::write(sys.join("instances.ini"), seeded).expect("record");
        let text_of = |name: &str| std::fs::read_to_string(sys.join(name)).expect(name);

        // No identity, no write, as every guarded verb.
        let c = core(true, &[]);
        let (server, client) = connect(&c, &Caller(String::new()));
        assert_eq!(
            client.set_instance_label("default", "Coding box"),
            Err(ClientError::NotAuthorized),
            "no identity, no label change"
        );
        assert_eq!(
            text_of("instances.ini"),
            seeded,
            "a refused call writes no record"
        );
        assert_eq!(asked(&c), vec![], "a call with no identity asks nobody");
        hang_up(server, client);

        let c = core(true, &[]);
        let (server, client) = connect(&c, &alice);
        assert_eq!(
            client
                .instances()
                .expect("instances")
                .iter()
                .map(|r| (r.id.as_str(), r.label.as_deref(), r.display.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("default", None, "llama.cpp :8080"),
                ("lan-2", Some("GPU box"), "GPU box")
            ],
            "the label of the section, and no label for a section that names none: the row's \
             display is that label, else the engine and the port of the section"
        );
        assert_eq!(asked(&c), vec![], "the list is answered with no identity");

        assert_eq!(
            client.set_instance_label("default", "  Coding box "),
            Ok(()),
            "a text with hanging space"
        );
        assert_eq!(
            text_of("instances.ini"),
            "[default]\nServerProfile = default\nPort = 8080\nLabel = Coding box\n\n[lan-2]\nServerProfile = big\nLabel = GPU box\n",
            "the key written trimmed, every other byte of the record kept"
        );
        assert_eq!(
            asked(&c),
            vec![(alice.clone(), Action::Configure)],
            "the guarded call a write is: configure asked of the caller"
        );
        assert_eq!(unit_calls(&c), vec![], "a relabel touches no unit");
        let after_write = client.instances().expect("instances");
        assert_eq!(
            (
                after_write[0].label.as_deref(),
                after_write[0].display.as_str()
            ),
            (Some("Coding box"), "Coding box"),
            "the write reads back over the same frame: the label, and the display that is the \
             label"
        );

        assert_eq!(
            client.set_instance_label("default", ""),
            Ok(()),
            "the empty text clears the label"
        );
        assert_eq!(
            text_of("instances.ini"),
            seeded,
            "the Label line is removed, never left empty"
        );
        let after_clear = client.instances().expect("instances");
        assert_eq!(
            (
                after_clear[0].label.as_deref(),
                after_clear[0].display.as_str()
            ),
            (None, "llama.cpp :8080"),
            "the cleared label is no label, and the row's display is the engine and the port of \
             the section"
        );

        // An instance writing the label it already carries is not a clash with
        // itself.
        assert_eq!(
            client.set_instance_label("lan-2", "GPU box"),
            Ok(()),
            "the label of the instance itself"
        );
        assert_eq!(
            client.set_instance_label("lan-3", "Coding box"),
            Err(ClientError::NoInstance),
            "lan-3 is no instance"
        );
        for bad in ["", "../x", "Default", "a_b"] {
            assert_eq!(
                client.set_instance_label(bad, "Coding box"),
                Err(ClientError::InvalidId),
                "id {bad:?}"
            );
        }
        for text in [
            "z".repeat(pai_core::checks::LABEL_MAX + 1),
            "two\nlines".to_string(),
            "a;b".to_string(),
            "Box #1".to_string(),
        ] {
            let got = client
                .set_instance_label("default", &text)
                .expect_err("the rule");
            let want =
                pai_core::checks::instance_label(&text).expect_err("the rule refuses it too");
            match got {
                ClientError::Invalid(refusal) => assert_eq!(
                    (refusal.key, refusal.values.as_slice()),
                    (want.key, want.values.as_slice()),
                    "{text:?}: the client decodes the rule's own refusal"
                ),
                other => panic!("{text:?}: {other:?}"),
            }
        }
        assert_eq!(
            client.set_instance_label("default", "GPU BOX"),
            Err(ClientError::Invalid(Refusal {
                key: "instance-label-taken",
                values: vec!["GPU BOX".to_string(), "lan-2".to_string()],
            })),
            "the label lan-2 carries, ignoring case, is taken, and the refusal names who holds it"
        );
        assert_eq!(
            text_of("instances.ini"),
            seeded,
            "refused calls write nothing"
        );

        // (IL1 review D1) The label is unique among OTHER instances, over the
        // frame too: lan-2 changing only the letter case of its own label
        // relabels itself, and the new case stays taken for the neighbours.
        assert_eq!(
            client.set_instance_label("lan-2", "GPU BOX"),
            Ok(()),
            "lan-2 carries `GPU box`: the same text in another case is its own \
             label, not a label another instance holds"
        );
        assert_eq!(
            text_of("instances.ini"),
            "[default]\nServerProfile = default\nPort = 8080\n\n[lan-2]\nServerProfile = big\nLabel = GPU BOX\n",
            "the file holds the new case, every other byte kept"
        );
        assert_eq!(
            client.instances().expect("instances")[1].label.as_deref(),
            Some("GPU BOX"),
            "the new case reads back over the same frame"
        );
        assert_eq!(
            client.set_instance_label("default", "gpu box"),
            Err(ClientError::Invalid(Refusal {
                key: "instance-label-taken",
                values: vec!["gpu box".to_string(), "lan-2".to_string()],
            })),
            "the new case is still taken by lan-2 for another instance"
        );
        assert_eq!(
            text_of("instances.ini"),
            "[default]\nServerProfile = default\nPort = 8080\n\n[lan-2]\nServerProfile = big\nLabel = GPU BOX\n",
            "the refusal wrote nothing"
        );
        hang_up(server, client);
        std::fs::write(sys.join("instances.ini"), record.as_bytes()).expect("restore instances");
    }

    // ── Creating, listing and deleting a server profile, end to end ──────
    // The three new verbs as the client methods of slice 14, over the frame:
    // the file a create writes, the answers of every refusal, and the rows of
    // the list, with `instance` read from the empty string.
    {
        let c = core(true, &[]);
        let (server, client) = connect(&c, &alice);
        let seed = std::fs::read_to_string(sys.join("instances.ini")).expect("seed");
        type Row = (String, String, u16, Vec<String>, Option<String>);
        let rows = |client: &PipeClient<UnixStream>| -> Vec<Row> {
            client
                .server_profiles()
                .expect("server_profiles")
                .iter()
                .map(|r| {
                    (
                        r.id.clone(),
                        r.engine.clone(),
                        r.port,
                        r.tags.clone(),
                        r.instance.clone(),
                    )
                })
                .collect()
        };
        let bytes = |name: &str| std::fs::read_to_string(sys.join(name)).expect("profile");
        use std::os::unix::fs::PermissionsExt;

        assert_eq!(
            client.create_server_profile("llama.cpp", "pipe-p", Some(8123)),
            Ok(()),
            "a name that is nothing yet"
        );
        assert!(
            bytes("server@pipe-p.ini").contains("Port = 8123"),
            "the port of the call, in the file: {:?}",
            bytes("server@pipe-p.ini")
        );
        assert_eq!(
            std::fs::metadata(sys.join("server@pipe-p.ini"))
                .expect("metadata")
                .permissions()
                .mode()
                & 0o7777,
            0o640,
            "the mode of a served profile, over the stream as over the bus"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).expect("record"),
            seed,
            "a create writes no instance record"
        );
        assert_eq!(
            client
                .server_profiles()
                .expect("server_profiles")
                .iter()
                .find(|r| r.id == "pipe-p")
                .map(|r| (r.engine.clone(), r.port, r.instance.clone())),
            Some(("llama.cpp".to_string(), 8123u16, None)),
            "the new file is a row of the list, and an unused one: the client reads \
             the empty instance of the frame as None"
        );
        assert_eq!(
            client.create_server_profile("llama.cpp", "pipe-p", Some(9001)),
            Err(ClientError::ServerProfileExists("pipe-p".into())),
            "a second create of the same name, the message naming it"
        );
        assert!(
            bytes("server@pipe-p.ini").contains("Port = 8123"),
            "the file kept its bytes"
        );
        assert_eq!(
            client.create_server_profile("llama.cpp", "pipe-zero", None),
            Ok(()),
            "port None is 0 on the wire"
        );
        assert!(
            !bytes("server@pipe-zero.ini")
                .lines()
                .any(|l| l.trim_start().starts_with("Port ")),
            "port 0 leaves no Port key: {:?}",
            bytes("server@pipe-zero.ini")
        );

        // The refusals, over the frame: the engine, the name, and the delete's
        // own answers.
        assert_eq!(
            client.create_server_profile("vllm", "pipe-q", Some(8123)),
            Err(ClientError::Invalid(Refusal {
                key: "unknown-engine",
                values: vec!["vllm".into()],
            })),
            "the engine the manager does not serve"
        );
        for name in ["../x", "X", "a_b", ""] {
            assert_eq!(
                client.create_server_profile("llama.cpp", name, Some(8123)),
                Err(ClientError::Invalid(Refusal {
                    key: "server-profile-bad-id",
                    values: vec![name.into()],
                })),
                "name {name:?}"
            );
        }
        assert!(
            !sys.join("server@pipe-q.ini").exists() && !sys.join("x.ini").exists(),
            "a refused create created nothing, and no path outside the engine's directory"
        );
        assert_eq!(
            client.delete_server_profile("llama.cpp", "default"),
            Err(ClientError::ServerProfileInUse(
                "default".into(),
                "default".into()
            )),
            "the profile the section names, and the instance naming it"
        );
        assert_eq!(
            client.delete_server_profile("llama.cpp", "nope"),
            Err(ClientError::NoServerProfile("nope".into())),
            "no file, no profile"
        );
        assert_eq!(
            client.delete_server_profile("vllm", "default"),
            Err(ClientError::Invalid(Refusal {
                key: "unknown-engine",
                values: vec!["vllm".into()],
            })),
            "the engine, before the file"
        );
        assert_eq!(
            client.delete_server_profile("llama.cpp", "pipe-p"),
            Ok(()),
            "an unused profile goes"
        );
        assert!(
            !sys.join("server@pipe-p.ini").exists(),
            "its file is gone: the create and the delete round trip over the frame"
        );
        assert!(
            !rows(&client)
                .iter()
                .any(|r| r.0 == "pipe-p" || r.0 == "pipe-q" || r.0 == "as-p"),
            "the list is the files that are profiles, after the delete"
        );
        std::fs::write(sys.join("server@X.ini"), "[Server]\nPort = 1\n").expect("bad name");
        let ids = rows(&client)
            .iter()
            .map(|r| r.0.clone())
            .collect::<Vec<_>>();
        assert!(
            !ids.contains(&"X".to_string()),
            "a name the engine refuses is no row: {ids:?}"
        );
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted, "the rows are sorted by id");
        assert_eq!(
            rows(&client)
                .iter()
                .find(|r| r.0 == "broken")
                .map(|r| (r.2, r.4.clone())),
            Some((8090u16, Some("broken".to_string()))),
            "the used profile carries its port and its instance"
        );
        assert_eq!(
            rows(&client)
                .iter()
                .find(|r| r.0 == "pipe-zero")
                .map(|r| (r.2, r.4.clone())),
            Some((
                u16::try_from(pai_core::server_cfg::DEFAULT_PORT).expect("DEFAULT_PORT"),
                None
            )),
            "a file with no Port is the default port, and an unused profile no instance"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).expect("record"),
            seed,
            "a delete of an unused profile writes no record"
        );
        let _ = std::fs::remove_file(sys.join("server@pipe-zero.ini"));
        let _ = std::fs::remove_file(sys.join("server@X.ini"));
        hang_up(server, client);
    }

    // ── The `As` names of the new verbs: the bound client picks them ──────
    {
        let passwords = crate::manager::service::fakes::FakePasswords::new();
        let asked_admin = passwords.asked_admin.clone();
        let (c, _) = auth_core(passwords);
        let (server, client) = connect(&c, &Caller(BFF_SID.into()));
        assert_eq!(
            client
                .acting_for("alice")
                .create_server_profile("llama.cpp", "as-p", Some(8123)),
            Ok(()),
            "the member's create, vouched for by the bff"
        );
        assert!(
            sys.join("server@as-p.ini").is_file(),
            "the file the member's create wrote"
        );
        assert_eq!(
            client
                .acting_for("bob")
                .create_server_profile("llama.cpp", "as-q", Some(8123)),
            Err(ClientError::NotAuthorized),
            "bob is no member of the administrators"
        );
        assert!(
            !sys.join("server@as-q.ini").exists(),
            "the refused `As` create wrote nothing"
        );
        assert_eq!(
            client
                .acting_for("alice")
                .delete_server_profile("llama.cpp", "as-p"),
            Ok(()),
            "and the member's delete of it"
        );
        assert_eq!(
            client
                .acting_for("bob")
                .delete_server_profile("llama.cpp", "default"),
            Err(ClientError::NotAuthorized),
            "the same for a delete"
        );
        assert!(
            sys.join("server@default.ini").is_file(),
            "the refused `As` delete removed nothing"
        );
        assert_eq!(
            *asked_admin.lock().unwrap(),
            vec![
                "alice".to_string(),
                "bob".into(),
                "alice".into(),
                "bob".into()
            ],
            "the membership of the vouched name, per call"
        );
        hang_up(server, client);
    }
    // A caller that is not the bff, vouching for a member: the `As` name is
    // sent, and refused.
    {
        let passwords = crate::manager::service::fakes::FakePasswords::new();
        let asked_admin = passwords.asked_admin.clone();
        let (c, _) = auth_core(passwords);
        let (server, client) = connect(&c, &alice);
        assert_eq!(
            client
                .acting_for("alice")
                .create_server_profile("llama.cpp", "as-r", Some(8123)),
            Err(ClientError::NotAuthorized),
            "only the bff vouches"
        );
        assert_eq!(
            client
                .acting_for("alice")
                .delete_server_profile("llama.cpp", "default"),
            Err(ClientError::NotAuthorized),
            "the same for a delete"
        );
        assert_eq!(
            *asked_admin.lock().unwrap(),
            Vec::<String>::new(),
            "the caller gate refused before any membership question"
        );
        assert!(
            !sys.join("server@as-r.ini").exists() && sys.join("server@default.ini").is_file(),
            "a caller that is not the bff writes and removes nothing"
        );
        hang_up(server, client);
    }

    // ── Creating and removing an instance, end to end ────────────────────
    // The two verbs of slice 16 as the client methods, over the frame: the
    // section and the render a create writes, the answer of every refusal, and
    // what a remove takes away and leaves.
    {
        // The units are seen stopped, so a remove runs, and `lan-2` seen
        // active: one of the remove's refusals is a running instance.
        let c = core_units(UnitState::Inactive, true, &[], &["lan-2"]);
        let (server, client) = connect(&c, &alice);
        let seed = std::fs::read_to_string(sys.join("instances.ini")).expect("seed");
        let presets = std::fs::read_to_string(sys.join("models.ini")).expect("presets");
        let profile = sys.join("server@pipe-i.ini");
        std::fs::write(&profile, "[Server]\nPort = 8123\nHostname = 127.0.0.1\n")
            .expect("free profile");
        let text_of = |name: &str| std::fs::read_to_string(sys.join(name)).expect(name);

        let (id, port) = client
            .create_instance("llama.cpp", "pipe-i", "", "", 0)
            .expect("a create of an instance profile the pool has");
        assert_eq!(
            port, 23620,
            "the create answers the port it proposed, beside the id it drew"
        );
        assert_eq!(
            id.len(),
            8,
            "the id is drawn by the manager, 8 lowercase hex digits: {id}"
        );
        assert!(
            id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "{id}"
        );
        let render = sys.join(format!("models@{id}.ini"));
        assert_eq!(
            *calls(&c),
            Vec::<Call>::new(),
            "the create runs no service call: the template serves a new id and \
             its boot is off"
        );
        assert_eq!(
            &text_of("instances.ini")[seed.len()..],
            format!("[{id}]\nInstanceProfile = pipe-i\nPort = 23620\nEngine = llama.cpp\nBind = localhost\nDynamicPort = true\n"),
            "the section is appended, naming the instance profile and carrying the port the \
             create proposed (the first free one of the range, from 23620 on: no section of this \
             seed's record holds a `Port`), every byte before it the seed's"
        );
        assert_eq!(
            text_of(&format!("models@{id}.ini")),
            pai_core::assign::render(&presets, "", None),
            "the render is the pool with the new instance assigned nothing"
        );
        assert!(
            !pai_core::launch::has_model_profiles_in(&render),
            "the new instance has no model profile"
        );
        assert!(
            !sys.join(format!("models@{id}.ini.tmp")).exists(),
            "no temp file is left"
        );
        assert_eq!(
            client.boot_enabled(&id),
            Ok(false),
            "a new instance starts at boot off"
        );
        let rows = client.instances().expect("instances");
        let new = rows.iter().find(|r| r.id == id).expect("listed");
        assert_eq!(
            (new.engine.as_str(), new.server_profile.as_deref(), new.port),
            ("llama.cpp", Some("pipe-i"), 23620),
            "the new instance is listed with the profile and the record's port, the \
             one the create proposed, not the 8123 of the profile it names"
        );

        // Every refusal, over the frame: the engine, the id, the name taken,
        // the profile that is not there and the one already in use. Each writes
        // no record and no render: the record stays as the create left it.
        let seeded = text_of("instances.ini");
        for (answer, want) in [
            (
                client.create_instance("vllm", "pipe-i", "", "", 0),
                Err(ClientError::Invalid(Refusal {
                    key: "unknown-engine",
                    values: vec!["vllm".into()],
                })),
            ),
            (
                client.create_instance("llama.cpp", "nosuch", "", "", 0),
                Err(ClientError::NoInstanceProfile("nosuch".into())),
            ),
            (
                client.create_instance("llama.cpp", "broken", "", "", 0),
                Err(ClientError::ServerProfileInUse(
                    "broken".into(),
                    "broken".into(),
                )),
            ),
        ] {
            assert_eq!(answer, want, "{want:?}");
            assert_eq!(text_of("instances.ini"), seeded, "{want:?}");
            assert!(!sys.join("models@pipe-z.ini").exists(), "{want:?}");
        }
        // The remove: the record's section and the render go, the profile, the
        // pool, and every other instance stay.
        let before = calls(&c);
        assert_eq!(client.remove_instance(&id), Ok(()));
        assert_eq!(
            calls(&c)[before.len()..],
            [Call::Status(id.clone()), Call::Remove(id.clone())],
            "the state is read before the unit is removed, once"
        );
        assert_eq!(
            text_of("instances.ini"),
            seed,
            "the section is gone and every other byte is the seed's"
        );
        assert!(!render.exists(), "the render is gone");
        assert!(profile.is_file(), "the server profile is the pool's");
        assert_eq!(
            text_of("models.ini"),
            presets,
            "the model profiles are nobody's to delete here"
        );
        assert_eq!(
            text_of("server@broken.ini"),
            broken_ini,
            "another instance's profile is its own"
        );
        assert_eq!(
            client.remove_instance(&id),
            Err(ClientError::NoInstance),
            "a second remove has nothing to remove"
        );

        // The remove's refusals: a running one, an id the rule refuses, and no
        // such instance. The running one is refused because its state is read:
        // the status is asked for it, and it alone.
        for (answer, want) in [
            (
                client.remove_instance("lan-2"),
                Err(ClientError::Invalid(Refusal {
                    key: "instance-running",
                    values: vec!["lan-2".into()],
                })),
            ),
            (client.remove_instance("../x"), Err(ClientError::InvalidId)),
            (client.remove_instance("nope"), Err(ClientError::NoInstance)),
        ] {
            assert_eq!(answer, want, "{want:?}");
            assert_eq!(text_of("instances.ini"), seed, "{want:?}");
        }
        assert_eq!(
            calls(&c)[before.len()..],
            [
                Call::Status(id.clone()),
                Call::Remove(id.clone()),
                Call::Status("lan-2".into()),
            ],
            "the refusals remove no unit: the state read is the one of `lan-2`, \
             the refusal is that it is running"
        );
        let _ = std::fs::remove_file(&profile);
        hang_up(server, client);
    }

    // ── The `As` names of the instance verbs: the bff vouches for a member ─
    {
        let passwords = crate::manager::service::fakes::FakePasswords::new();
        let asked_admin = passwords.asked_admin.clone();
        let (c, _) = auth_core(passwords);
        let (server, client) = connect(&c, &Caller(BFF_SID.into()));
        let seed = std::fs::read_to_string(sys.join("instances.ini")).expect("seed");

        // The checks are the principal's own: a member's id the rule refuses
        // answers the check, a principal outside `pai` is refused.
        assert_eq!(
            client
                .acting_for("alice")
                .create_instance("vllm", "default", "", "", 0),
            Err(ClientError::Invalid(Refusal {
                key: "unknown-engine",
                values: vec!["vllm".into()],
            })),
            "the member's create reaches the core's own check"
        );
        assert_eq!(
            client.acting_for("alice").remove_instance("../x"),
            Err(ClientError::InvalidId),
            "and the remove's own answer for an id the rule refuses"
        );
        assert_eq!(
            client
                .acting_for("bob")
                .create_instance("llama.cpp", "default", "", "", 0),
            Err(ClientError::NotAuthorized),
            "bob is no member of the administrators"
        );
        assert_eq!(
            client.acting_for("bob").remove_instance("default"),
            Err(ClientError::NotAuthorized),
            "the same for a remove"
        );
        assert_eq!(
            *asked_admin.lock().unwrap(),
            vec![
                "alice".to_string(),
                "alice".into(),
                "bob".into(),
                "bob".into()
            ],
            "the membership of the vouched name, per call"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).expect("record"),
            seed,
            "nothing was written: no create of an unknown engine, nothing for a \
             principal outside `pai`"
        );
        hang_up(server, client);
    }

    // ── A create over a record whose last line has no final newline ──────
    // The create appends its section after every byte that is there, and the
    // design says a newline goes FIRST when the text does not end with one:
    // the section the administrator left as the file's last line keeps its
    // own keys, and the new instance's header starts a line of its own, so
    // the list reads it. The CRLF style is the file's own (every other
    // writer of the record, `pai_core::ini`, keeps the style it finds), so a
    // record edited on Windows arrives in it.
    for (style, record) in [
        (
            "LF",
            "[default]\nServerProfile = default\n\n[tail]\nServerProfile = tail",
        ),
        (
            "CRLF",
            "[default]\r\nServerProfile = default\r\n\r\n[tail]\r\nServerProfile = tail",
        ),
    ] {
        let c = core_units(UnitState::Inactive, true, &[], &[]);
        let (server, client) = connect(&c, &alice);
        std::fs::write(
            sys.join("server@pipe-n.ini"),
            "[Server]\nPort = 8127\nHostname = 127.0.0.1\n",
        )
        .expect("free profile");
        std::fs::write(sys.join("instances.ini"), record).expect("record with no final newline");

        let (new_id, port) = client
            .create_instance("llama.cpp", "pipe-n", "", "", 0)
            .expect("a create over a record with no final newline");
        assert_eq!(port, 23620, "{style}: the port the create proposed");
        let text = std::fs::read_to_string(sys.join("instances.ini")).expect("record");
        assert!(
            text.starts_with(record),
            "{style}: every byte of the record is left as it was: {text:?}"
        );
        let sections = pai_core::ini::parse_sections(&text);
        let key_of = |id: &str, key: &str| -> Option<String> {
            sections
                .iter()
                .find(|section| section.id == id)
                .and_then(|section| section.keys.get(key))
                .map(|name| name.trim().to_string())
        };
        assert_eq!(
            key_of("tail", "ServerProfile").as_deref(),
            Some("tail"),
            "{style}: the section that ended the file keeps the profile it names, \
             the appended header lands on a line of its own: {text:?}"
        );
        assert_eq!(
            key_of(&new_id, "InstanceProfile").as_deref(),
            Some("pipe-n"),
            "{style}: the record has a section of the new instance, naming the instance \
             profile the create was given: {text:?}"
        );
        assert!(
            client
                .instances()
                .expect("instances")
                .iter()
                .any(|row| row.id == new_id),
            "{style}: the new instance is listed: {text:?}"
        );
        hang_up(server, client);
    }

    // ── The layer facts of a saved model profile (ModelInfo / ModelInfoAs) ──
    // L1 of "Layers, MoE and tensor placement on the web model profile page"
    // (ARCHITECTURE.md (1)): the reply the bff reads (`model`, `info`,
    // `reason`), over the stream, gated as reading `models.ini` is. The read
    // opens a file under this phase's redirect, so it lives here.
    {
        use crate::manager::service::write_gguf_kv;
        use pai_core::client::{ModelFacts, Reason, TensorRow};

        let row = |name: &str, bytes: u64| TensorRow {
            name: name.into(),
            bytes,
        };

        let models = dir.path().join("info-models");
        std::fs::create_dir_all(&models).expect("models dir");
        // A MoE file: the header's counts are the reply, `moe` from the
        // routed-expert tensors.
        let gguf = models.join("stream.gguf");
        write_gguf_kv(
            &gguf,
            "qwen3moe",
            &[
                ("qwen3moe.block_count", 40),
                ("qwen3moe.expert_count", 128),
                ("qwen3moe.expert_used_count", 8),
            ],
            &[
                ("token_embd.weight", 1 << 20),
                ("blk.0.ffn_gate_exps.weight", 1 << 20),
                ("blk.1.ffn_gate_exps.weight", 1 << 20),
                ("output.weight", 1 << 20),
            ],
        );
        let gone = models.join("gone.gguf");
        // 20 000 tensors of long names: the reply's tensor list is bounded by
        // bytes (J1), and the bound exists for THIS stream, whose frame is
        // `MAX_FRAME`.
        let long = models.join("long-names.gguf");
        let long_names: Vec<String> = (0..20_000)
            .map(|i| format!("t{i:05}{}", "w".repeat(94)))
            .collect();
        write_gguf_kv(
            &long,
            "llama",
            &[("llama.block_count", 1)],
            &long_names
                .iter()
                .map(|name| (name.as_str(), 4096u64))
                .collect::<Vec<(&str, u64)>>(),
        );
        std::fs::write(
            sys.join("models.ini"),
            format!(
                "[stream]\nmodel = {}\n\n[fetched]\nhf-repo = the-org/the-model\n\n[gone]\nmodel = {}\n\n[longnames]\nmodel = {}\n",
                gguf.display(),
                gone.display(),
                long.display()
            ),
        )
        .expect("models.ini");
        // M36a 2: a model whose header embeds MTP heads, its section read as
        // any other: the heads ride the reply beside the counts.
        {
            let mtp = models.join("mtp.gguf");
            write_gguf_kv(
                &mtp,
                "qwen35",
                &[
                    ("qwen35.block_count", 40),
                    ("qwen35.nextn_predict_layers", 1),
                ],
                &[
                    ("token_embd.weight", 1 << 20),
                    ("blk.0.attn_q.weight", 1 << 20),
                ],
            );
            let mut text = std::fs::read_to_string(sys.join("models.ini")).expect("models.ini");
            text.push_str(&format!("\n[mtp]\nmodel = {}\n", mtp.display()));
            std::fs::write(sys.join("models.ini"), text).expect("models.ini");
        }
        let facts = ModelFacts {
            mtp_heads: 0,
            architecture: Some("qwen3moe".into()),
            architecture_known: None,
            block_count: 40,
            moe: true,
            expert_count: 128,
            expert_used: 8,
            // J1: the tensor list crosses the stream with the counts, so the
            // bff's page has the names to place.
            tensors: vec![
                row("token_embd.weight", 1 << 20),
                row("blk.0.ffn_gate_exps.weight", 1 << 20),
                row("blk.1.ffn_gate_exps.weight", 1 << 20),
                row("output.weight", 1 << 20),
            ],
            tensors_truncated: false,
        };
        let same = |got: &str, want: &std::path::Path| {
            std::fs::canonicalize(got).ok() == std::fs::canonicalize(want).ok()
        };

        // The bff's own read, and the member's read it vouches for.
        let (c, asked) = devices_core(true);
        let (server, client) = connect(&c, &Caller(BFF_SID.into()));
        let got = client.model_info("stream").expect("the bff's own read");
        assert_eq!(
            got.info,
            Some(facts.clone()),
            "the facts, in the fields of the design, on the wire"
        );
        assert!(
            got.model.as_deref().is_some_and(|p| same(p, &gguf)),
            "`model` is the resolved absolute path the read opened: {got:?}"
        );
        assert_eq!(got.reason, None, "facts: no reason");
        assert_eq!(
            *c.authority().asked_quietly.lock().unwrap(),
            vec![(Caller(BFF_SID.into()), Action::Control)],
            "control asked without interaction"
        );
        assert_eq!(
            *c.authority().asked.lock().unwrap(),
            Vec::<(Caller, Action)>::new(),
            "never asked with a prompt"
        );
        let mtp = client
            .model_info("mtp")
            .expect("the bff's read of an MTP model");
        assert_eq!(
            mtp.info.map(|f| f.mtp_heads),
            Some(1),
            "M36a 2: the stream carries the header's nextn_predict_layers as mtp_heads"
        );

        // LA3: `architectureKnown` follows the installed llama.cpp's list, read at the
        // path the redirect gives: listed true, unlisted false, and null whenever the
        // list is missing, empty or malformed (never a false "unknown").
        {
            let share = dir.path().join("llama-share");
            let list = share.join("architectures.txt");
            let known = |text: Option<&str>| {
                match text {
                    Some(t) => {
                        std::fs::create_dir_all(&share).expect("share dir");
                        std::fs::write(&list, t).expect("the list");
                    }
                    None => {
                        let _ = std::fs::remove_file(&list);
                    }
                }
                let info = client
                    .model_info("stream")
                    .expect("the read")
                    .info
                    .expect("facts");
                assert_eq!(info.architecture.as_deref(), Some("qwen3moe"));
                info.architecture_known
            };
            assert_eq!(known(Some("llama\nqwen3moe\n")), Some(true), "listed");
            assert_eq!(known(Some("llama\nmamba\n")), Some(false), "unlisted");
            assert_eq!(known(Some("")), None, "an empty list");
            assert_eq!(
                known(Some("two words\nqwen3moe\n")),
                None,
                "a malformed list"
            );
            assert_eq!(known(None), None, "no list file");
            // D1, S2: a header whose architecture is empty, blank, over 64 bytes or holds a
            // control character is no name to look up, and none is relayed: both fields null,
            // never `Some(false)`, with the list present.
            std::fs::create_dir_all(&share).expect("share dir");
            std::fs::write(&list, "llama\n").expect("the list");
            let long_arch = "a".repeat(65);
            let cases: [(&str, &str); 4] = [
                ("emptyarch", ""),
                ("wsarch", "  "),
                ("longarch", long_arch.as_str()),
                ("ctlarch", "ab\u{7}c"),
            ];
            for (id, arch) in cases {
                let file = models.join(format!("{id}.gguf"));
                write_gguf_kv(&file, arch, &[], &[("token_embd.weight", 1 << 20)]);
                let mut text = std::fs::read_to_string(sys.join("models.ini")).expect("models.ini");
                text.push_str(&format!("\n[{id}]\nmodel = {}\n", file.display()));
                std::fs::write(sys.join("models.ini"), text).expect("models.ini");
                let info = client
                    .model_info(id)
                    .expect("the read")
                    .info
                    .unwrap_or_else(|| panic!("{id}: facts"));
                assert_eq!(
                    (info.architecture, info.architecture_known),
                    (None, None),
                    "{id}: an unusable architecture is relayed as null and never asked"
                );
            }
            let _ = std::fs::remove_file(&list);
        }
        assert_eq!(
            client
                .acting_for("alice")
                .model_info("stream")
                .map(|got| (got.info, got.reason)),
            Ok((Some(facts.clone()), None)),
            "the member's read, vouched for by the bff: the same facts"
        );
        assert_eq!(
            client.acting_for("bob").model_info("stream"),
            Err(ClientError::NotAuthorized),
            "bob is no member of `pai`: no facts, and no path of the profile's file"
        );
        assert_eq!(
            *asked.lock().unwrap(),
            Vec::<String>::new(),
            "the read asks the manager's own seam for nothing"
        );
        hang_up(server, client);

        // A caller that is not the bff, vouching for a member: refused.
        let (c, _) = devices_core(true);
        let (server, client) = connect(&c, &alice);
        assert_eq!(
            client.acting_for("alice").model_info("stream"),
            Err(ClientError::NotAuthorized),
            "only the bff's account vouches"
        );
        hang_up(server, client);

        // A caller polkit refuses the quiet check: refused.
        let (c, _) = devices_core(false);
        let (server, client) = connect(&c, &alice);
        assert_eq!(
            client.model_info("stream"),
            Err(ClientError::NotAuthorized),
            "no control, no facts"
        );
        hang_up(server, client);

        // The reasons are answers of a call that worked, and an id the pool has
        // no section for is the keyed refusal (the page's 404).
        let (c, _) = devices_core(true);
        let (server, client) = connect(&c, &Caller(BFF_SID.into()));
        assert_eq!(
            client
                .acting_for("alice")
                .model_info("fetched")
                .map(|got| (got.info, got.reason)),
            Ok((
                None,
                Some(Reason {
                    key: "model-info-fetched".into(),
                    args: vec!["hf-repo".into()],
                })
            )),
            "a model to fetch has no facts, and the key the section names"
        );
        assert_eq!(
            client
                .acting_for("alice")
                .model_info("gone")
                .map(|got| got.reason),
            Ok(Some(Reason {
                key: "model-info-missing".into(),
                args: vec![gone.to_string_lossy().into_owned()],
            })),
            "a file that is not there: the resolved path, as the page shows it"
        );
        assert_eq!(
            client.acting_for("alice").model_info("nope"),
            Err(ClientError::Invalid(Refusal {
                key: "no-model-profile-named",
                values: vec!["nope".into()],
            })),
            "no section named `nope`: the keyed refusal"
        );
        hang_up(server, client);

        // The byte bound of the tensor list, ON the stream (J1's follow-up,
        // `ARCHITECTURE.md` 5): 20 000 tensors of long names answer the rows
        // that fit 917 504 bytes of the rows' JSON, and the flag, and the reply
        // is a frame the client reads: the rows as the pipe spells them leave
        // 128 KiB of the 1 MiB frame for the reply's other fields.
        {
            use pai_core::client::pipe::MAX_FRAME;
            let (c, _) = devices_core(true);
            let (server, client) = connect(&c, &Caller(BFF_SID.into()));
            let got = client
                .model_info("longnames")
                .expect("the bounded tensor list crosses the stream in one frame");
            let facts = got
                .info
                .as_ref()
                .unwrap_or_else(|| panic!("no facts: {got:?}"));
            assert!(
                facts.tensors_truncated,
                "20 000 tensors of long names: the list on the wire is cut, and says so"
            );
            assert!(
                facts.tensors.len() < 20_000,
                "the byte bound cuts this list before the row bound: {} rows crossed",
                facts.tensors.len()
            );
            assert_eq!(
                facts
                    .tensors
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<Vec<_>>(),
                long_names
                    .iter()
                    .take(facts.tensors.len())
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                "what crossed is the front of the file's order: {} rows",
                facts.tensors.len()
            );
            let rows = serde_json::to_string(
                &facts
                    .tensors
                    .iter()
                    .map(|row| serde_json::json!({ "name": &row.name, "bytes": row.bytes }))
                    .collect::<Vec<_>>(),
            )
            .expect("rows json");
            assert!(
                rows.len() + 128 * 1024 <= MAX_FRAME as usize,
                "the rows as the pipe spells them are {} bytes of the {MAX_FRAME} frame: the \
                 reply's other fields must keep 128 KiB",
                rows.len()
            );
            hang_up(server, client);
        }
    }
}

/// The bff's account on Windows, `NT SERVICE\private-ai-bff`, by its
/// service SID.
pub(crate) const BFF_SID: &str = "S-1-5-80-4088784262-1422927641-1363593751-33154763-2531830098";

/// A core taking the bff's SID for the bff's account over the fake
/// accounts (alice an administrator, bob not), and its checker's log.
pub(crate) fn auth_core(
    passwords: crate::manager::service::fakes::FakePasswords,
) -> (Arc<Core>, crate::manager::service::fakes::Checked) {
    let checked = passwords.checked.clone();
    let core = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&Caller(BFF_SID.into())),
        FakeResolver::lan(),
    )
    .with_group(crate::manager::service::fakes::FakeGroup::new())
    .with_passwords(passwords);
    (Arc::new(core), checked)
}

/// pai-core's `authenticate` against the stream server, as the bff, then as
/// another user and over a failing checker; no file is read, so a plain test.
#[test]
fn the_pipe_client_authenticates_as_the_bff() {
    use crate::manager::service::fakes::FakePasswords;
    let (c, checked) = auth_core(FakePasswords::new());
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    assert_eq!(client.authenticate("alice", "s3cret-Pw"), Ok((true, true)));
    assert_eq!(client.authenticate("bob", "hunter2!"), Ok((true, false)));
    assert_eq!(client.authenticate("alice", "wrong"), Ok((false, false)));
    assert_eq!(
        client.authenticate("mallory", "s3cret-Pw"),
        Ok((false, false))
    );
    assert_eq!(client.authenticate("alice", ""), Ok((false, false)));
    assert_eq!(checked.lock().unwrap().len(), 4);
    hang_up(server, client);

    let (c, checked) = auth_core(FakePasswords::new());
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.authenticate("alice", "s3cret-Pw"),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(*checked.lock().unwrap(), vec![]);
    hang_up(server, client);

    let failure = "LogonUserW: ERROR_NO_LOGON_SERVERS (1311)";
    let (c, _) = auth_core(FakePasswords::failing(failure));
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    assert_eq!(
        client.authenticate("alice", "s3cret-Pw"),
        Err(ClientError::Service(failure.into()))
    );
    hang_up(server, client);
}

// ── The node's device list over a stream (G2, ARCHITECTURE.md 1) ─────────
//
// The same answer the bus gives (`tests/dbus_client.rs`): the list the probe
// answered, in the probe's order, with its moment. `Devices` is the caller's
// own read, gated on `control` asked WITHOUT interaction; `DevicesAs` is the
// bff's, for a current member of `pai`. A refused read runs no engine: the
// seam's counter stays empty. Names the tests assume, the contract for the
// coder: `ManagerClient::devices()` and the pipe's `Devices` / `DevicesAs`.

/// The moment the seam's probe answered.
const PROBED_AT: u64 = 1_766_271_243;

/// The host's inventory the seam answers beside the list (R1): figures no real
/// host has, so a reply carrying them came from the fake, and nothing read
/// `/proc/meminfo`, `GlobalMemoryStatusEx` or the CPU count.
const RAM_MIB: u64 = 3_932_160;
const CPU_THREADS: u32 = 8;

/// The device list the seam answers: three entries, in the probe's order.
fn cards() -> crate::manager::service::fakes::FakeGpus {
    crate::manager::service::fakes::FakeGpus::new(&[("CUDA0", 12281)])
        .with_devices(
            Some(PROBED_AT),
            &[
                (
                    "CUDA0",
                    "NVIDIA GeForce RTX 4070 SUPER",
                    "CUDA",
                    12281u64,
                    10844u64,
                ),
                (
                    "Vulkan0",
                    "AMD Radeon(TM) Graphics",
                    "Vulkan",
                    33593u64,
                    31913u64,
                ),
                (
                    "Vulkan1",
                    "NVIDIA GeForce RTX 4070 SUPER",
                    "Vulkan",
                    11997u64,
                    10844u64,
                ),
            ],
        )
        .with_inventory(RAM_MIB, CPU_THREADS)
}

/// The list the client must hand back for [`cards`].
fn listed() -> pai_core::client::NodeDevices {
    pai_core::client::NodeDevices {
        probed_at: Some(PROBED_AT),
        ram_mib: RAM_MIB,
        cpu_threads: CPU_THREADS,
        devices: [
            (
                "CUDA0",
                "NVIDIA GeForce RTX 4070 SUPER",
                "CUDA",
                12281u64,
                10844u64,
            ),
            (
                "Vulkan0",
                "AMD Radeon(TM) Graphics",
                "Vulkan",
                33593u64,
                31913u64,
            ),
            (
                "Vulkan1",
                "NVIDIA GeForce RTX 4070 SUPER",
                "Vulkan",
                11997u64,
                10844u64,
            ),
        ]
        .iter()
        .map(
            |(id, name, backend, total, free)| pai_core::client::DeviceInfo {
                id: (*id).to_string(),
                name: (*name).to_string(),
                backend: (*backend).to_string(),
                total_mib: *total,
                free_mib: *free,
            },
        )
        .collect(),
    }
}

/// A core answering the device list of [`cards`], with the bff's SID as the
/// bff's account over the fake accounts (alice a member of `pai`, bob not),
/// and polkit allowing the quiet check as `quiet`.
fn devices_core(quiet: bool) -> (Arc<Core>, Arc<std::sync::Mutex<Vec<String>>>) {
    use crate::manager::service::fakes::FakePasswords;
    let seam = cards();
    let asked = seam.asked.clone();
    let core = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true)
            .quietly(quiet)
            .bff(&Caller(BFF_SID.into())),
        FakeResolver::lan(),
    )
    .with_group(crate::manager::service::fakes::FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_gpus(seam);
    (Arc::new(core), asked)
}

/// pai-core's `devices` against the stream server: the bff's own read, the
/// member's read vouched for, and both refusals. No file is read, so a plain
/// test.
#[test]
fn the_pipe_client_reads_the_node_devices() {
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());

    // The bff's own read, and the member's read it vouches for.
    let (c, asked) = devices_core(true);
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    assert_eq!(
        client.devices(),
        Ok(listed()),
        "the list the probe answered, in its order"
    );
    assert_eq!(
        *c.authority().asked_quietly.lock().unwrap(),
        vec![(Caller(BFF_SID.into()), Action::Control)],
        "control asked without interaction"
    );
    assert_eq!(
        *c.authority().asked.lock().unwrap(),
        Vec::<(Caller, Action)>::new(),
        "never asked with a prompt"
    );
    assert_eq!(
        client.acting_for("alice").devices(),
        Ok(listed()),
        "the member's read, vouched for by the bff"
    );
    assert_eq!(
        client.acting_for("bob").devices(),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`"
    );
    assert_eq!(
        *asked.lock().unwrap(),
        vec!["devices".to_string(); 2],
        "one probe per accepted call, none for the refusal"
    );
    assert_eq!(
        *c.service().calls.lock().unwrap(),
        Vec::<Call>::new(),
        "the read reaches no service manager"
    );
    hang_up(server, client);

    // A caller polkit refuses the quiet check: refused, and no probe.
    let (c, asked) = devices_core(false);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.devices(),
        Err(ClientError::NotAuthorized),
        "no control, no list"
    );
    assert_eq!(
        *asked.lock().unwrap(),
        Vec::<String>::new(),
        "a refused read runs no engine"
    );
    hang_up(server, client);

    // A caller that is not the bff, vouching for a member: refused, no probe.
    let (c, asked) = devices_core(true);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.acting_for("alice").devices(),
        Err(ClientError::NotAuthorized),
        "only the bff's account vouches"
    );
    assert_eq!(
        *asked.lock().unwrap(),
        Vec::<String>::new(),
        "a forged pair runs no engine"
    );
    hang_up(server, client);
}

// ── The node's own info over a stream (AN3, ARCHITECTURE.md "About and node
// info") ───────────────────────────────────────────────────────────────────
//
// The same answer the bus gives (`tests/dbus_client.rs`): the node's operating
// system, the word its Vulkan read answered, and the kernel's GPU rows with the
// Vulkan driver joined onto the row whose bus id the device names. `NodeInfo`
// is the caller's own read, gated on `control` asked WITHOUT interaction;
// `NodeInfoAs` is the bff's, for a current member of `pai`. A refused read
// spawns no Vulkan child: the seam's counter stays empty. Names the tests
// assume, the contract for the coder: `ManagerClient::node_info()` and the
// stream's `NodeInfo` / `NodeInfoAs`.

/// The node the seam answers, and the document the client must hand back: the
/// same fixture and the same joined rows the bus block pins.
fn node_facts() -> crate::manager::service::fakes::FakeNodeFacts {
    crate::manager::service::fakes::FakeNodeFacts::new("Ubuntu", "26.04", "6.14.0-24-generic")
        .with_kernel_rows(&[
            ("0000:03:00.0", "1002", "", "amdgpu", "2.5.0"),
            ("0000:08:00.0", "10de", "", "nvidia", ""),
        ])
        .with_vulkan(
            pai_core::vulkan::Status::Ok,
            &[
                (
                    "0000:03:00.0",
                    "AMD Radeon AI PRO R9700",
                    false,
                    "RADV",
                    "Mesa 25.2.0",
                ),
                (
                    "0000:08:00.0",
                    "NVIDIA GeForce RTX 4070 SUPER",
                    false,
                    "NVIDIA",
                    "560.35.03",
                ),
                ("", "Asus Vega", false, "RADV", "Mesa 25.1.0"),
                ("", "llvmpipe", true, "llvmpipe", "Mesa 25.2.0"),
            ],
        )
}

/// One GPU row of the answer, `None` texts written out.
fn gpu_row(
    pci: Option<&str>,
    vendor: Option<&str>,
    name: &str,
    driver: Option<&str>,
    version: Option<&str>,
    vulkan: Option<(&str, &str)>,
) -> pai_core::vulkan::NodeGpu {
    let text = |one: Option<&str>| one.map(str::to_string);
    pai_core::vulkan::NodeGpu {
        pci: text(pci),
        vendor: text(vendor),
        name: Some(name.to_string()),
        driver: text(driver),
        version: text(version),
        vulkan: vulkan.map(|(driver, info)| pai_core::vulkan::Driver {
            driver: Some(driver.to_string()),
            info: Some(info.to_string()),
        }),
    }
}

/// The document the client must hand back for [`node_facts`]: the kernel's rows
/// with the Vulkan driver joined onto the row whose bus id the device names,
/// their names filled from `deviceName`, and the device with no bus id appended
/// as its own row. The CPU device is not a row.
fn node_document() -> pai_core::client::NodeInfoReply {
    pai_core::client::NodeInfoReply {
        os: pai_core::host::OsInfo {
            name: Some("Ubuntu".into()),
            version: Some("26.04".into()),
            kernel: Some("6.14.0-24-generic".into()),
        },
        vulkan: pai_core::vulkan::Status::Ok,
        gpus: vec![
            gpu_row(
                Some("0000:03:00.0"),
                Some("1002"),
                "AMD Radeon AI PRO R9700",
                Some("amdgpu"),
                Some("2.5.0"),
                Some(("RADV", "Mesa 25.2.0")),
            ),
            gpu_row(
                Some("0000:08:00.0"),
                Some("10de"),
                "NVIDIA GeForce RTX 4070 SUPER",
                Some("nvidia"),
                None,
                Some(("NVIDIA", "560.35.03")),
            ),
            gpu_row(
                None,
                None,
                "Asus Vega",
                None,
                None,
                Some(("RADV", "Mesa 25.1.0")),
            ),
        ],
    }
}

/// A core answering the node facts of [`node_facts`], with the bff's account
/// known over the fake accounts (alice a member of `pai`, bob not), and polkit
/// allowing the quiet check as `quiet`. The seam's `asked` list comes back.
fn node_info_core(quiet: bool) -> (Arc<Core>, Arc<std::sync::Mutex<Vec<String>>>) {
    node_info_core_of(node_facts(), quiet)
}

/// [`node_info_core`] over the seam `seam`, for a test that sets a card's memory
/// (LM3).
fn node_info_core_of(
    seam: crate::manager::service::fakes::FakeNodeFacts,
    quiet: bool,
) -> (Arc<Core>, Arc<std::sync::Mutex<Vec<String>>>) {
    use crate::manager::service::fakes::{FakeGroup, FakePasswords};
    let asked = seam.asked.clone();
    let core = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true)
            .quietly(quiet)
            .bff(&Caller(BFF_SID.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
    .with_node_facts(seam);
    (Arc::new(core), asked)
}

/// The seam's `asked` list after `calls` accepted reads: each one reads the OS,
/// the kernel's rows and the Vulkan answer, in that order.
fn read_parts(calls: usize) -> Vec<String> {
    (0..calls)
        .flat_map(|_| ["os", "gpus", "vulkan"])
        .map(str::to_string)
        .collect()
}

/// pai-core's `node_info` against the stream server: the bff's own read, the
/// member's read vouched for, and both refusals. No file is read, so a plain
/// test.
#[test]
fn the_pipe_client_reads_the_node_info() {
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());

    // The bff's own read, and the member's read it vouches for.
    let (c, asked) = node_info_core(true);
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    assert_eq!(
        client.node_info(),
        Ok(node_document()),
        "the document of the fakes, joined and in bus id order"
    );
    assert_eq!(
        *c.authority().asked_quietly.lock().unwrap(),
        vec![(Caller(BFF_SID.into()), Action::Control)],
        "control asked without interaction"
    );
    assert_eq!(
        *c.authority().asked.lock().unwrap(),
        Vec::<(Caller, Action)>::new(),
        "never asked with a prompt"
    );
    assert_eq!(
        client.acting_for("alice").node_info(),
        Ok(node_document()),
        "the member's read, vouched for by the bff"
    );
    assert_eq!(
        client.acting_for("bob").node_info(),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`"
    );
    assert_eq!(
        *asked.lock().unwrap(),
        read_parts(2),
        "one read of each part per accepted call, none for the refusal"
    );
    assert_eq!(
        *c.service().calls.lock().unwrap(),
        Vec::<Call>::new(),
        "the read reaches no service manager"
    );
    hang_up(server, client);

    // A caller polkit refuses the quiet check: refused, and no child.
    let (c, asked) = node_info_core(false);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.node_info(),
        Err(ClientError::NotAuthorized),
        "no control, no node info"
    );
    assert_eq!(
        *asked.lock().unwrap(),
        Vec::<String>::new(),
        "a refused read spawns no Vulkan child"
    );
    hang_up(server, client);

    // A caller that is not the bff, vouching for a member: refused, no child.
    let (c, asked) = node_info_core(true);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.acting_for("alice").node_info(),
        Err(ClientError::NotAuthorized),
        "only the bff's account vouches"
    );
    assert_eq!(
        *asked.lock().unwrap(),
        Vec::<String>::new(),
        "a forged pair spawns no Vulkan child"
    );
    hang_up(server, client);
}

/// Creating and deleting a model profile over the stream, with pai-core's
/// client (slice MP1, its rules of IP3b): the three sources of a create, the
/// clone keeping the source's lines, every rule's refusal decoded by the client,
/// the delete's section alone out of the pool, a caller the authority refuses
/// answered NotAuthorized with nothing done, and the `As` forms for a member of
/// `pai` and an outsider. A create writes the pool and joins no entry, so it
/// moves no render; a model an entry lists is not free.
pub(crate) fn manager_pipe_client_model_profiles_e2e() {
    use crate::manager::service::fakes::FakePasswords;
    use pai_core::client::ModelProfileSource;
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    // The record: two instances, both running the instance profile `gpu`.
    const RECORD: &str = "[default]\nInstanceProfile = gpu\nPort = 8080\n\n[lan-2]\nInstanceProfile = gpu\nPort = 8081\n";
    // The entries ARE the model list: `gpu` lists three of the pool's models,
    // each in its own letter case, and `plain` lists none.
    const PROFILES: &str = "[gpu]\nServerProfile = gpu\n\n[gpu/On-One]\nsame-as = On-One\n\n[gpu/twin]\nsame-as = twin\n\n[gpu/two-places]\nsame-as = two-places\n\n[plain]\nServerProfile = plain\n";
    std::fs::write(sys.join("instances.ini"), RECORD).expect("record");
    std::fs::write(sys.join("instance-profiles.ini"), PROFILES).expect("instance profiles");
    for name in ["gpu", "plain"] {
        std::fs::write(
            sys.join(format!("server@{name}.ini")),
            "[Server]\nDevices = CUDA0\n",
        )
        .expect("server profile");
    }
    // The pool: `On-One`, `twin` and `two-places` are listed by an entry,
    // `off-one` and `free-me` by none. The retired `models.ini.disabled` holds
    // `Retired` and the retired `assignments.ini` names `two-places`: neither is
    // read, so neither blocks a delete, and the test pins neither is written.
    let pool = real_model_files(
        dir.path(),
        "[On-One]\nmodel = /models/on1.gguf\n\n[Twin]\nmodel = /models/twin.gguf\n\n[off-one]\n; a note\ntemp = 0.3\nmodel = /models/off1.gguf\n\n[two-places]\nmodel = /models/two.gguf\n\n[free-me]\nmodel = /models/free.gguf\n",
    );
    let retired = real_model_files(dir.path(), "[Retired]\nmodel = /models/retired.gguf\n");
    std::fs::write(sys.join("models.ini"), &pool).expect("models.ini");
    std::fs::write(sys.join("models.ini.disabled"), &retired).expect("models.ini.disabled");
    let keys = "[default]\ntwo-places = inherit\n\n[lan-2]\ntwo-places = off\n";
    std::fs::write(sys.join("assignments.ini"), keys).expect("assignments.ini");
    let section = |text: &str, id: &str| -> String {
        pai_core::ini::text::section_text(text, id).unwrap_or_default()
    };
    for id in ["default", "lan-2"] {
        std::fs::write(
            sys.join(format!("models@{id}.ini")),
            render_bound(&pool, PROFILES, "gpu", "CUDA0"),
        )
        .expect("render");
    }
    let text_of = |name: &str| std::fs::read_to_string(sys.join(name)).expect("read");
    let pool_text = || text_of("models.ini");
    // Every render, by instance with its bytes: a create joins no entry, and the
    // delete below takes a model no entry listed.
    let renders = || -> Vec<(String, Vec<u8>)> {
        ["default", "lan-2"]
            .iter()
            .map(|id| {
                (
                    id.to_string(),
                    std::fs::read(sys.join(format!("models@{id}.ini"))).expect("render"),
                )
            })
            .collect()
    };
    let renders_before = renders();
    let refused = |key: &'static str, values: &[&str]| -> ClientError {
        ClientError::Invalid(Refusal {
            key,
            values: values.iter().map(|v| v.to_string()).collect(),
        })
    };

    let c = core(true, &[]);
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &alice);

    // ── The three sources ──────────────────────────────────────────────────
    assert_eq!(
        client.create_model_profile(
            "pipe-model",
            &ModelProfileSource::Model("/models/pipe-model.gguf".into())
        ),
        Ok(()),
        "a profile of a model file of the node"
    );
    assert_eq!(
        section(&pool_text(), "pipe-model"),
        "[pipe-model]\nmodel = /models/pipe-model.gguf\n",
        "the new section, at the end of the pool: {}",
        pool_text()
    );
    assert_eq!(
        std::fs::metadata(sys.join("models.ini"))
            .expect("metadata")
            .permissions()
            .mode()
            & 0o7777,
        0o644,
        "the mode of the pool file a create writes, over the stream as over the bus"
    );
    // CM4 (decision 6): a Hugging Face pick is a download key, refused on a create
    // over this transport; nothing is written, the pool unchanged.
    let before = pool_text();
    let refused_key = |answer: Result<(), ClientError>| match answer {
        Err(ClientError::Invalid(refusal)) => refusal.key,
        _ => "other",
    };
    assert_eq!(
        refused_key(client.create_model_profile(
            "pipe-hf",
            &ModelProfileSource::Hf {
                repo: "org/repo".into(),
                file: Some("Q4_K_M.gguf".into()),
            }
        )),
        "model-profile-download-key",
        "a profile of a Hugging Face pick with a file is refused"
    );
    assert_eq!(
        refused_key(client.create_model_profile(
            "pipe-repo",
            &ModelProfileSource::Hf {
                repo: "org/other".into(),
                file: None,
            }
        )),
        "model-profile-download-key",
        "a profile of a repository with no file named is refused"
    );
    assert_eq!(
        pool_text(),
        before,
        "a refused pick writes no section: {}",
        pool_text()
    );

    // ── The clone: the source's lines, kept ────────────────────────────────
    assert_eq!(
        client.create_model_profile("pipe-clone", &ModelProfileSource::From("off-one".into())),
        Ok(()),
        "a copy of a model no entry lists"
    );
    assert_eq!(
        section(&pool_text(), "pipe-clone"),
        // The source's lines with its trailing blank separator left out
        // (MP1, ARCHITECTURE.md done-when): the copy ends with one ending.
        format!(
            "[pipe-clone]\n{}\n",
            section(&pool, "off-one")["[off-one]\n".len()..].trim_end_matches('\n')
        ),
        "the source's comment, keys and order, under the new header, no blank at the \
         end: {}",
        pool_text()
    );
    assert_eq!(
        client.create_model_profile("pipe-on-clone", &ModelProfileSource::From("On-One".into())),
        Ok(()),
        "the source of a model an entry lists: the copy joins no entry, so it serves nobody"
    );
    assert_eq!(
        section(&pool_text(), "pipe-on-clone"),
        format!(
            "[pipe-on-clone]\n{}\n",
            section(&pool, "On-One")["[On-One]\n".len()..].trim_end_matches('\n')
        ),
        "the source's lines, in the pool: {}",
        pool_text()
    );
    assert_eq!(
        text_of("models.ini.disabled"),
        retired,
        "the retired switched-off file keeps every byte: a create writes the pool"
    );
    assert_eq!(
        text_of("assignments.ini"),
        keys,
        "a create writes no key of the retired record"
    );
    assert_eq!(
        text_of("instance-profiles.ini"),
        PROFILES,
        "and joins no entry: a new model is in no instance's list until a page writes it"
    );
    assert_eq!(
        text_of("instances.ini"),
        RECORD,
        "and writes no instance record"
    );
    assert_eq!(
        renders(),
        renders_before,
        "no create joined an entry, so no instance's render moved"
    );

    // ── Every rule's refusal, decoded by the client ────────────────────────
    for (id, source, want, why) in [
        (
            "OFF-ONE",
            ModelProfileSource::Model("/m/x.gguf".into()),
            Err(refused("model-profile-name-taken", &["OFF-ONE"])),
            "a name the pool holds in the other case",
        ),
        (
            "a b",
            ModelProfileSource::Model("/m/x.gguf".into()),
            Err(refused("invalid-model-profile-id", &["a b"])),
            "an id with a space",
        ),
        (
            "pipe-nosuch",
            ModelProfileSource::From("no-such-profile".into()),
            Err(refused("no-model-profile-named", &["no-such-profile"])),
            "a source the pool does not hold",
        ),
    ] {
        assert_eq!(
            client.create_model_profile(id, &source),
            want,
            "{why}: the refusal the client decodes"
        );
    }
    assert!(
        !pool_text().contains("[pipe-nosuch]"),
        "a refused create wrote nothing: {}",
        pool_text()
    );

    // ── The delete: the section alone, out of the pool ─────────────────────
    assert_eq!(
        client.delete_model_profile("free-me").map(|_| ()),
        Ok(()),
        "a model no entry lists"
    );
    assert_eq!(section(&pool_text(), "free-me"), "", "its section is gone");
    assert!(
        section(&pool_text(), "pipe-clone").contains("a note"),
        "the neighbour's section is kept: {}",
        pool_text()
    );
    for (id, want, why) in [
        (
            "On-One",
            Err(refused("model-profile-assigned", &["On-One", "gpu"])),
            "the entry `[gpu/On-One]` lists it",
        ),
        (
            "twin",
            Err(refused("model-profile-assigned", &["twin", "gpu"])),
            "the entry `[gpu/twin]`, naming the profile once though two instances run it",
        ),
        (
            "TWO-PLACES",
            Err(refused("model-profile-assigned", &["TWO-PLACES", "gpu"])),
            "the entry `[gpu/two-places]`, in the other letter case: the retired record's \
             keys are no rule",
        ),
        (
            "Retired",
            Err(refused("no-model-profile-named", &["Retired"])),
            "a section of the retired switched-off file is no proof it exists",
        ),
        (
            "gone",
            Err(refused("no-model-profile-named", &["gone"])),
            "a model the pool does not hold",
        ),
        (
            "*",
            Err(refused("no-model-profile-named", &["*"])),
            "no id: the pool's refusal, not the id rule",
        ),
    ] {
        assert_eq!(client.delete_model_profile(id), want, "{why}");
    }
    assert_eq!(
        text_of("assignments.ini"),
        keys,
        "neither the create nor the delete of a free model writes a key of the retired record"
    );
    assert_eq!(
        renders(),
        renders_before,
        "and no render moved: the deleted model was in no entry, so in no render"
    );
    assert_eq!(
        asked(&c),
        vec![(alice.clone(), Action::Tune); 15],
        "every verb asked tune of the connection's caller, once per call"
    );
    assert_eq!(
        calls(&c),
        vec![],
        "no verb of a model profile touches a unit"
    );
    hang_up(server, client);

    // ── A caller the authority refuses ─────────────────────────────────────
    let c = core(false, &[]);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.create_model_profile("pipe-no", &ModelProfileSource::Model("/m/a.gguf".into())),
        Err(ClientError::NotAuthorized),
        "a caller polkit refuses configure"
    );
    assert_eq!(
        client.delete_model_profile("pipe-clone"),
        Err(ClientError::NotAuthorized),
        "the same for a delete"
    );
    assert!(
        !pool_text().contains("[pipe-no]")
            && section(&pool_text(), "pipe-clone").contains("a note"),
        "the refused calls wrote and removed nothing: {}",
        pool_text()
    );
    hang_up(server, client);

    // ── The `As` names: a member's calls, vouched for by the bff ───────────
    let passwords = FakePasswords::new();
    let asked_admin = passwords.asked_admin.clone();
    let (c, _checked) = auth_core(passwords);
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    assert_eq!(
        client.acting_for("alice").create_model_profile(
            "as-mp",
            &ModelProfileSource::Model("/models/as.gguf".into())
        ),
        Ok(()),
        "the member's create, vouched for by the bff"
    );
    assert_eq!(
        section(&pool_text(), "as-mp"),
        "[as-mp]\nmodel = /models/as.gguf\n",
        "the profile the member's create wrote, in the pool: {}",
        pool_text()
    );
    assert_eq!(
        client
            .acting_for("bob")
            .create_model_profile("as-bob", &ModelProfileSource::Model("/m/b.gguf".into())),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`"
    );
    assert_eq!(
        client
            .acting_for("alice")
            .delete_model_profile("two-places"),
        Err(ClientError::Invalid(Refusal {
            key: "model-profile-assigned",
            values: vec!["two-places".into(), "gpu".into()],
        })),
        "the member's delete of a model an entry lists is the rule's refusal, naming the \
         instance profile that lists it"
    );
    assert_eq!(
        client
            .acting_for("alice")
            .delete_model_profile("as-mp")
            .map(|_| ()),
        Ok(()),
        "and the member's delete of its own profile"
    );
    assert_eq!(
        client.acting_for("bob").delete_model_profile("pipe-clone"),
        Err(ClientError::NotAuthorized),
        "the same for a delete"
    );
    assert!(
        !pool_text().contains("[as-bob]") && section(&pool_text(), "pipe-clone").contains("a note"),
        "a refusal of the `As` form wrote and removed nothing: {}",
        pool_text()
    );
    assert_eq!(
        *asked_admin.lock().unwrap(),
        vec![
            "alice".to_string(),
            "bob".into(),
            "alice".into(),
            "alice".into(),
            "bob".into()
        ],
        "the membership of the vouched name, asked once per call, never cached"
    );
    assert_eq!(
        calls(&c),
        vec![],
        "no verb of a model profile touches a unit, for a member either"
    );
    hang_up(server, client);
}

/// The instance profile verbs over the stream, with pai-core's client (IP3a,
/// `ARCHITECTURE.md` "Instance profiles", slice IP3 part a): what the client
/// hands back of each answer (the list rows, the single read with the pool's
/// text as its revision), every refusal decoded into its `ClientError`
/// (`NoInstanceProfile`, `InstanceProfileExists`, `InstanceProfileInUse` with
/// the profile and the instance, `NoServerProfile`, `NoInstance`, `Changed`,
/// `AddressInUse` with who holds the address, `Invalid` with the key and the
/// values), and the bytes each accepted verb leaves in `instance-profiles.ini`
/// and `instances.ini`. Every verb asks polkit `configure` of the connection's
/// caller once; the `As` forms, vouched for by the bff, ask polkit nothing and
/// ask the membership of the name once per call.
pub(crate) fn manager_pipe_client_instance_profiles_e2e() {
    use crate::manager::service::fakes::FakePasswords;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    let pool_seed = "[default]\nServerProfile = default\n\n[default/alpha]\nsame-as = alpha\ndevice = cuda0\n\n[lab]\nServerProfile = lab\n\n[lab/alpha]\nsame-as = alpha\n\n[unassigned]\nServerProfile = default\n";
    let record_seed = "[default]\nInstanceProfile = default\nHostname = 127.0.0.1\nPort = 23620\n\n[lab]\nInstanceProfile = lab\nHostname = 0.0.0.0\nPort = 8681\n";
    std::fs::write(sys.join("instance-profiles.ini"), pool_seed).expect("pool");
    std::fs::write(sys.join("instances.ini"), record_seed).expect("record");
    for (name, port) in [("default", 23620), ("lab", 8681), ("edge", 8700)] {
        std::fs::write(
            sys.join(format!("server@{name}.ini")),
            format!("[Server]\nHostname = 127.0.0.1\nPort = {port}\n"),
        )
        .expect("server profile");
    }
    std::fs::write(
        sys.join("models.ini"),
        real_model_files(
            dir.path(),
            "[alpha]\nmodel = /models/alpha.gguf\n\n[beta]\nmodel = /models/beta.gguf\n\n[gamma]\nmodel = /models/gamma.gguf\n",
        )
    )
    .expect("models.ini");
    std::fs::write(sys.join("models.ini.disabled"), "").expect("models.ini.disabled");
    for id in ["default", "lab"] {
        std::fs::write(sys.join(format!("models@{id}.ini")), "").expect("render");
    }
    // Each of the two launched on the pair standing now (IP3c), the render the
    // fixture wrote: every write that renders moves a pair off that record, so
    // the writes below answer a real drift and ask those instances' states.
    for id in ["default", "lab"] {
        crate::manager::service::write_applied(id).expect("the applied record");
    }

    let pool = || std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool");
    let record = || std::fs::read_to_string(sys.join("instances.ini")).expect("record");
    let key_of = |text: &str, section: &str, key: &str| -> Option<String> {
        pai_core::ini::section_keys(text, section)
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    };
    let sections = |text: &str| -> Vec<String> {
        pai_core::ini::parse_sections(text)
            .into_iter()
            .map(|s| s.id)
            .collect()
    };
    let refused = |key: &'static str, values: &[&str]| -> ClientError {
        ClientError::Invalid(Refusal {
            key,
            values: values.iter().map(|v| v.to_string()).collect(),
        })
    };
    let bad_port = |port: &str| {
        ClientError::Invalid(Refusal {
            key: "not-whole-number-in-range",
            values: vec!["Port".into(), port.into()],
        })
    };

    let c = core(true, &[]);
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &alice);

    // ── The reads: the list, and one profile with the pool's text ─────────
    assert_eq!(
        client
            .instance_profiles()
            .expect("instance_profiles")
            .into_iter()
            .map(|p| (p.id, p.server_profile, p.entries, p.revision))
            .collect::<Vec<_>>(),
        vec![
            (
                "default".to_string(),
                "default".to_string(),
                vec!["alpha".to_string()],
                String::new()
            ),
            (
                "lab".to_string(),
                "lab".to_string(),
                vec!["alpha".to_string()],
                String::new()
            ),
            (
                "unassigned".to_string(),
                "default".to_string(),
                Vec::new(),
                String::new()
            ),
        ],
        "the list answers each profile with its server profile and its entries, in \
         the file's order, and no revision: the pool is one text"
    );
    let one = client
        .instance_profile("default")
        .expect("instance_profile");
    assert_eq!(
        (
            one.id.as_str(),
            one.server_profile.as_str(),
            one.entries.as_slice()
        ),
        ("default", "default", &["alpha".to_string()][..]),
        "the read answers the profile it was asked for"
    );
    assert_eq!(
        one.revision, pool_seed,
        "the revision is the text of `instance-profiles.ini` the read returned"
    );
    assert_eq!(
        client.instance_profile("nope"),
        Err(ClientError::NoInstanceProfile("nope".into())),
        "a profile the pool has no section for, decoded by the client"
    );

    // ── The create: the refusals first, the pool untouched ────────────────
    assert_eq!(
        client.create_instance_profile("Bad Id", "lab"),
        Err(refused("instance-profile-bad-id", &["Bad Id"])),
        "an id the rule refuses"
    );
    assert_eq!(
        client.create_instance_profile("default", "lab"),
        Err(ClientError::InstanceProfileExists("default".into())),
        "a name the pool has"
    );
    assert_eq!(
        client.create_instance_profile("edge", "nope"),
        Err(ClientError::NoServerProfile("nope".into())),
        "no server profile of that name"
    );
    assert_eq!(pool(), pool_seed, "every refused create wrote the pool");
    assert_eq!(record(), record_seed, "and no record");
    assert_eq!(
        client.create_instance_profile("edge", "lab"),
        Ok(()),
        "the create of a new name lands"
    );
    assert_eq!(
        pool(),
        pai_core::instance_profiles::add_profile(pool_seed, "edge", "lab"),
        "the section is appended, every byte before it the file's own"
    );

    // ── The entry add and remove ──────────────────────────────────────────
    assert_eq!(
        client
            .add_instance_profile_shadow("nope", "alpha", "alpha", "", "")
            .map(|(_, affected)| affected),
        Err(ClientError::NoInstanceProfile("nope".into())),
        "an entry of no profile"
    );
    assert_eq!(
        client
            .add_instance_profile_shadow("default", "nope", "nope", "", "")
            .map(|(_, affected)| affected),
        Err(refused("no-model-profile-named", &["nope"])),
        "an entry of no model profile"
    );
    let before = pool();
    assert_eq!(
        client
            .add_instance_profile_shadow("default", "beta", "beta", "", "")
            .map(|_| ()),
        Ok(()),
        "the entry add lands"
    );
    // STEP 31 superseded pin: the add appends a Shadow under a drawn id.
    assert!(
        pool().starts_with(&before),
        "the Shadow is appended, every byte before it the file's own"
    );
    assert_eq!(
        pai_core::ini::section_keys(
            &pool(),
            &format!("default/{}", shadow_id(&pool(), "default", "beta"))
        ),
        vec![
            ("same-as".to_string(), "beta".to_string()),
            ("display-name".to_string(), "beta".to_string()),
        ],
        "the appended Shadow names its model and its name"
    );
    let render = std::fs::read_to_string(sys.join("models@default.ini")).expect("render");
    assert!(
        sections(&render).contains(&"beta".to_string()),
        "the entry add re-renders the instance that runs the profile: {:?}",
        sections(&render)
    );
    let before = pool();
    assert_eq!(
        client
            .remove_instance_profile_model("default", "alpha")
            .map(|_| ()),
        Ok(()),
        "the entry removal lands"
    );
    assert_eq!(
        pool(),
        pai_core::ini::text::delete_section(&before, "default/alpha")
            .expect("the entry the pool held"),
        "the entry section is cut out, every other byte kept"
    );
    assert!(
        pool().contains(&format!(
            "[default/{}]",
            shadow_id(&pool(), "default", "beta")
        )),
        "the removal leaves the profile's other entries: {}",
        pool()
    );
    let kept = pool();
    assert_eq!(
        client.remove_instance_profile_model("default", "gone"),
        Err(refused("no-instance-profile-model", &["default", "gone"])),
        "removing an entry the profile does not list is its own conflict, naming the \
         profile and the model"
    );
    assert_eq!(pool(), kept, "and it wrote no byte");

    // ── `SetInstanceProfile`: the record's pointer, the pool's text ───────
    let rev = pool();
    assert_eq!(
        client.set_instance_profile("ghost", "default", &rev),
        Err(ClientError::NoInstance),
        "an instance the record has no section for"
    );
    assert_eq!(
        client.set_instance_profile("lab", "nope", &rev),
        Err(ClientError::NoInstanceProfile("nope".into())),
        "a profile the pool has no section for"
    );
    assert_eq!(
        client.set_instance_profile("lab", "default", "STALE TEXT"),
        Err(ClientError::Changed),
        "a revision the pool no longer holds"
    );
    assert_eq!(
        record(),
        record_seed,
        "every refused switch wrote no record"
    );
    assert_eq!(
        client
            .set_instance_profile("lab", "default", &rev)
            .map(|_| ()),
        Ok(()),
        "the switch of `lab` to `default` lands"
    );
    let rec = record();
    assert_eq!(
        (
            key_of(&rec, "lab", "InstanceProfile").as_deref(),
            key_of(&rec, "lab", "Port").as_deref(),
            key_of(&rec, "default", "InstanceProfile").as_deref(),
        ),
        (Some("default"), Some("8681"), Some("default")),
        "the section names the new profile, keeps its address and leaves every \
         other section alone"
    );
    assert_eq!(pool(), rev, "the switch never writes the pool");
    let render = std::fs::read_to_string(sys.join("models@lab.ini")).expect("render");
    assert!(
        sections(&render).contains(&"beta".to_string()),
        "the switch re-renders the instance as the profile it now runs: {:?}",
        sections(&render)
    );

    // ── `SetInstanceAddress`: the record's address, the record's text ─────
    let rec = record();
    assert_eq!(
        client.set_instance_address("ghost", "127.0.0.1", "8595", &rec),
        Err(ClientError::NoInstance),
        "an instance the record has no section for"
    );
    assert_eq!(
        client.set_instance_address("default", "127.0.0.1", "8595", "STALE TEXT"),
        Err(ClientError::Changed),
        "a revision the record no longer holds"
    );
    for port in ["not-a-port", "0", "70000"] {
        let answer = client.set_instance_address("default", "127.0.0.1", port, &rec);
        match answer {
            // The key, the key's name and the value: the bounds are the check's.
            Err(ClientError::Invalid(r)) => {
                let want = match bad_port(port) {
                    ClientError::Invalid(want) => want,
                    _ => unreachable!(),
                };
                assert_eq!(r.key, want.key, "the port `{port}`: {r:?}");
                assert_eq!(
                    (
                        r.values.first().map(String::as_str),
                        r.values.get(1).map(String::as_str)
                    ),
                    (
                        want.values.first().map(String::as_str),
                        want.values.get(1).map(String::as_str)
                    ),
                    "the refusal names the key and the value: {r:?}"
                );
            }
            other => panic!(
                "the port `{port}` is refused as {other:?}, not as a \
                            number out of range"
            ),
        }
    }
    assert_eq!(
        client.set_instance_address("default", "127.0.0.1", "8681", &rec),
        Err(ClientError::AddressInUse("llama.cpp :8681".into())),
        "the address another instance holds, naming it by its display name (`lab` binds \
         127.0.0.1:8681)"
    );
    assert_eq!(
        client.set_instance_address("default", "127.0.0.1", "8590", &rec),
        Err(ClientError::AddressInUse("private-ai-bff".into())),
        "the web service's address, named as its own"
    );
    assert_eq!(record(), rec, "every refused address wrote no record");
    assert_eq!(
        client
            .set_instance_address("default", "127.0.0.1", "8595", &rec)
            .map(|_| ()),
        Ok(()),
        "a free address lands"
    );
    let rec = record();
    assert_eq!(
        (
            key_of(&rec, "default", "Hostname").as_deref(),
            key_of(&rec, "default", "Port").as_deref(),
            key_of(&rec, "lab", "Port").as_deref(),
        ),
        (Some("127.0.0.1"), Some("8595"), Some("8681")),
        "the section carries the address, every other section kept"
    );
    // The empty host removes the key, the port still lands.
    assert_eq!(
        client
            .set_instance_address("lab", "", "8692", &rec)
            .map(|_| ()),
        Ok(()),
        "the empty host is accepted"
    );
    let rec = record();
    assert!(
        !pai_core::ini::section_keys(&rec, "lab")
            .iter()
            .any(|(k, _)| k == "Hostname"),
        "the empty host removes `Hostname`: {:?}",
        pai_core::ini::section_keys(&rec, "lab")
    );
    assert_eq!(
        key_of(&rec, "lab", "Port").as_deref(),
        Some("8692"),
        "the clear of the host still sets the port"
    );

    // ── The delete: the profile an instance runs first ────────────────────
    assert_eq!(
        client.delete_instance_profile("nope"),
        Err(ClientError::NoInstanceProfile("nope".into())),
        "a profile the pool has no section for"
    );
    assert_eq!(
        client.delete_instance_profile("default"),
        Err(ClientError::InstanceProfileInUse(
            "default".into(),
            "llama.cpp :8595".into()
        )),
        "the profile an instance runs, naming the instance's display name"
    );
    assert_eq!(
        client.delete_instance_profile("lab"),
        Err(ClientError::InstanceProfileInUse(
            "default".into(),
            "llama.cpp :8692".into()
        )),
        "`lab` runs `default` since the switch above: the refusal names that instance"
    );
    let before = pool();
    let rec_before = record();
    assert_eq!(
        client.delete_instance_profile("unassigned"),
        Ok(()),
        "a profile nobody runs is removed"
    );
    assert_eq!(
        pool(),
        pai_core::ini::text::delete_section(&before, "unassigned")
            .expect("the profile the pool held"),
        "the section is cut out, every other byte kept"
    );
    assert_eq!(record(), rec_before, "the delete writes no record");
    assert!(
        client
            .instance_profiles()
            .expect("instance_profiles")
            .iter()
            .all(|p| p.id != "unassigned"),
        "the list no longer answers the removed profile"
    );

    // ── `CreateInstance` proposes the port ────────────────────────────────
    // The node's instances sit on 8595 (`default`, moved above) and 8692
    // (`lab`, moved above) and the web service on 8590, so the first free port
    // of the range, from 23620 on is 23620, and the next create takes the next free one.
    let (new_one, port) = client
        .create_instance("llama.cpp", "edge", "", "", 0)
        .expect("the create lands");
    assert_eq!(port, 23620, "the create answers the first free port");
    assert_eq!(
        key_of(&record(), &new_one, "Port").as_deref(),
        Some("23620"),
        "the record's section carries the proposed port"
    );
    assert_eq!(
        key_of(&record(), &new_one, "Hostname").as_deref(),
        None,
        "the create names no host: the profile's bind stands"
    );
    let (new_two, port) = client
        .create_instance("llama.cpp", "edge", "", "", 0)
        .expect("the second create lands");
    assert_eq!(port, 23621, "the second create is given the next free port");
    assert_eq!(
        key_of(&record(), &new_two, "Port").as_deref(),
        Some("23621"),
        "the second create is given the next free port, not 23620 again"
    );

    let (tune, configure) = (
        (alice.clone(), Action::Tune),
        (alice.clone(), Action::Configure),
    );
    assert_eq!(
        asked(&c),
        [
            vec![tune.clone(); 3],
            vec![configure.clone(); 4],
            vec![tune.clone(); 5],
            vec![configure.clone(); 17],
            vec![tune.clone()],
            vec![configure.clone(); 2],
        ]
        .concat(),
        "the reads and the entry adds and removes ask tune, the pool's read after \
         the deletes too; every other verb asks configure, once per call, in order"
    );
    let states: Vec<String> = calls(&c)
        .into_iter()
        .map(|call| match call {
            Call::Status(id) => id,
            other => panic!("IP3c: a save of this phase asks a state, no unit verb: {other:?}"),
        })
        .collect();
    assert!(
        states.iter().all(|id| id == "default" || id == "lab")
            && states.iter().any(|id| id == "default")
            && states.iter().any(|id| id == "lab"),
        "IP3c: every ask is the state of one of the record's two instances, each of which the \
         fixture launched on the pair standing then: `pipe-new` and `pipe-new2` are created by \
         this phase, so they applied nothing and no save asks them. Which write answers which \
         pair, in record order, is pinned with every pair named in `tests::convergence` and \
         `tests::instance_profile_entries`: {states:?}"
    );
    hang_up(server, client);

    // ── A caller the authority refuses ────────────────────────────────────
    let c = core(false, &[]);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.create_instance_profile("pipe-no", "lab"),
        Err(ClientError::NotAuthorized),
        "a caller polkit refuses configure"
    );
    assert_eq!(
        client.delete_instance_profile("edge"),
        Err(ClientError::NotAuthorized),
        "the same for a delete"
    );
    assert_eq!(
        client.set_instance_profile("lab", "edge", pool_seed),
        Err(ClientError::NotAuthorized),
        "and for the switch"
    );
    assert_eq!(
        client.instance_profiles(),
        Err(ClientError::NotAuthorized),
        "and for the list"
    );
    assert!(
        !pool().contains("[pipe-no]") && pool().contains("[edge]"),
        "the refused calls wrote and removed nothing: {}",
        pool()
    );
    hang_up(server, client);

    // ── The `As` names: a member's calls, vouched for by the bff ──────────
    let passwords = FakePasswords::new();
    let asked_admin = passwords.asked_admin.clone();
    let (c, _checked) = auth_core(passwords);
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    assert_eq!(
        client
            .acting_for("alice")
            .create_instance_profile("as-ip", "lab"),
        Ok(()),
        "the member's create, vouched for by the bff"
    );
    assert!(
        pool().contains("[as-ip]\nServerProfile = lab\n"),
        "the profile the member's create wrote: {}",
        pool()
    );
    assert_eq!(
        client.acting_for("alice").instance_profile("as-ip"),
        Ok(pai_core::client::InstanceProfileInfo {
            id: "as-ip".into(),
            server_profile: "lab".into(),
            entries: Vec::new(),
            revision: pool(),
        }),
        "the member's read answers the profile, with the pool's text as its revision"
    );
    assert_eq!(
        client
            .acting_for("alice")
            .add_instance_profile_shadow("as-ip", "gamma", "gamma", "", "")
            .map(|_| ()),
        Ok(()),
        "the member's entry add"
    );
    assert_eq!(
        client
            .acting_for("alice")
            .set_instance_profile("lab", "as-ip", pool().as_str())
            .map(|_| ()),
        Ok(()),
        "the member's switch of `lab` onto the member's profile"
    );
    assert_eq!(
        client.delete_instance_profile("as-ip"),
        Err(ClientError::InstanceProfileInUse(
            "as-ip".into(),
            "llama.cpp :8692".into()
        )),
        "the profile the instance now runs is refused, naming it: the plain verb on \
         the bff's own connection is authorized as the bff"
    );
    let gamma = shadow_id(&pool(), "as-ip", "gamma");
    assert_eq!(
        client
            .acting_for("alice")
            .remove_instance_profile_model("as-ip", &gamma)
            .map(|_| ()),
        Ok(()),
        "the member's entry removal"
    );
    assert_eq!(
        client
            .acting_for("alice")
            .set_instance_address("lab", "127.0.0.1", "8699", record().as_str())
            .map(|_| ()),
        Ok(()),
        "the member's address write"
    );
    assert_eq!(
        (
            key_of(&record(), "lab", "Hostname").as_deref(),
            key_of(&record(), "lab", "Port").as_deref()
        ),
        (Some("127.0.0.1"), Some("8699")),
        "the record carries the address the member asked for"
    );
    assert_eq!(
        client
            .acting_for("bob")
            .create_instance_profile("as-bob", "lab"),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`"
    );
    assert_eq!(
        client.acting_for("bob").delete_instance_profile("as-ip"),
        Err(ClientError::NotAuthorized),
        "the same for a delete"
    );
    assert_eq!(
        client.acting_for("bob").instance_profiles(),
        Err(ClientError::NotAuthorized),
        "and for a read"
    );
    assert!(
        !pool().contains("[as-bob]") && pool().contains("[as-ip]"),
        "a refusal of the `As` form wrote and removed nothing: {}",
        pool()
    );
    assert_eq!(
        *asked_admin.lock().unwrap(),
        vec![
            "alice".to_string(),
            "alice".into(),
            "alice".into(),
            "alice".into(),
            "alice".into(),
            "alice".into(),
            "bob".into(),
            "bob".into(),
            "bob".into()
        ],
        "the membership of the vouched name, asked once per call, never cached"
    );
    assert_eq!(
        asked(&c),
        vec![(Caller(BFF_SID.into()), Action::Configure)],
        "the `As` calls ask polkit nothing: only the plain verb on the bff's own \
         connection asked, of the bff"
    );
    let states: Vec<String> = calls(&c)
        .into_iter()
        .map(|call| match call {
            Call::Status(id) => id,
            other => panic!("IP3c: a save of this phase asks a state, no unit verb: {other:?}"),
        })
        .collect();
    assert!(
        states.iter().all(|id| id == "default" || id == "lab")
            && states.iter().any(|id| id == "default")
            && states.iter().any(|id| id == "lab"),
        "IP3c: every ask is the state of one of the two instances that recorded the pair their \
         launch started with: `pipe-new` and `pipe-new2` were created by this phase, so they \
         applied nothing and no save asks them. The exact set each write answers, in record \
         order, is pinned with every pair named in `tests::convergence` and \
         `tests::instance_profile_entries`: {states:?}"
    );
    hang_up(server, client);
}

/// M3 of "Choosing the model file on the web": `ModelFiles` / `ModelFilesAs`
/// over the stream, with pai-core's client. The frame the picker reads crosses:
/// the folder as an absolute path, every row with its path, size, shard count
/// and category (null for a file of the folder itself), the flag saying the
/// walk stopped at its bound, and the folder's keyed why INSIDE a success. The
/// client reads every key strictly, so this is the frame's pin; the listing's
/// rules are pinned by `manager_model_files_e2e`. The read opens a folder under
/// this phase's redirect, so it lives in the e2e.
pub(crate) fn manager_pipe_client_model_files_e2e() {
    use crate::manager::service::fakes::{FakeGroup, FakePasswords};
    use pai_core::client::{ModelFileRow, Reason};

    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let models = crate::paths::default_models_dir();
    std::fs::create_dir_all(&models).expect("models dir");
    let file = |rel: &str, bytes: usize| {
        let p = models.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("parent dir");
        std::fs::write(&p, vec![b'g'; bytes]).expect("file");
    };
    file("loose.gguf", 5);
    file("models/big-00001-of-00003.gguf", 1000);
    file("models/big-00002-of-00003.gguf", 1000);
    file("mmprojs/mm.GGUF", 30);
    file("notes.txt", 9);
    file(".hf-staging/staged.gguf", 99);

    let core = |quiet: bool, entries: usize| {
        Arc::new(
            Manager::new(
                FakeService::new(),
                FakeAuthority::new(true)
                    .quietly(quiet)
                    .bff(&Caller(BFF_SID.into())),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_passwords(FakePasswords::new())
            .with_walk_max_entries(entries),
        )
    };
    let row = |rel: &str, size: u64, shards: u64, category: Option<&str>| ModelFileRow {
        path: models.join(rel).to_string_lossy().into_owned(),
        size,
        shards,
        category: category.map(str::to_string),
    };
    let sorted = |rows: Vec<ModelFileRow>| -> Vec<ModelFileRow> {
        let mut rows = rows;
        rows.sort_by(|a, b| a.path.cmp(&b.path));
        rows
    };
    let want = || {
        sorted(vec![
            row("loose.gguf", 5, 1, None),
            row("mmprojs/mm.GGUF", 30, 1, Some("mmprojs")),
            row("models/big-00001-of-00003.gguf", 1000, 3, Some("models")),
        ])
    };
    let frame = |got: pai_core::client::ModelFilesReply| {
        (got.dir, sorted(got.files), got.truncated, got.error)
    };

    // ── The bff's own read, and the member's read it vouches for ───────────
    let c = core(true, 50_000);
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    assert_eq!(
        client.model_files().map(frame),
        Ok((models.to_string_lossy().into_owned(), want(), false, None)),
        "the folder, the three rows with every field (the second shard, the txt \
         and the dot-folder left out), the flag false and no why"
    );
    assert_eq!(
        *c.authority().asked_quietly.lock().unwrap(),
        vec![(Caller(BFF_SID.into()), Action::Control)],
        "control asked without interaction"
    );
    assert_eq!(
        *c.authority().asked.lock().unwrap(),
        Vec::<(Caller, Action)>::new(),
        "never asked with a prompt: a file list is worth no challenge"
    );
    assert_eq!(
        client.acting_for("alice").model_files().map(frame),
        Ok((models.to_string_lossy().into_owned(), want(), false, None)),
        "the member's read, vouched for by the bff: the same rows"
    );
    assert_eq!(
        client.acting_for("bob").model_files(),
        Err(ClientError::NotAuthorized),
        "bob is no member of `pai`: no paths of the node's models folder"
    );
    assert_eq!(
        *c.authority().asked_quietly.lock().unwrap(),
        vec![(Caller(BFF_SID.into()), Action::Control)],
        "the principal gate decides the right: polkit is asked nothing more"
    );
    assert_eq!(
        *c.service().calls.lock().unwrap(),
        Vec::<Call>::new(),
        "the read reaches no service manager"
    );
    hang_up(server, client);

    // ── A caller that is not the bff, vouching for a member: refused ───────
    let c = core(true, 50_000);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.acting_for("alice").model_files(),
        Err(ClientError::NotAuthorized),
        "only the bff's account vouches"
    );
    hang_up(server, client);

    // ── A caller polkit refuses the quiet check: refused ───────────────────
    let c = core(false, 50_000);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.model_files(),
        Err(ClientError::NotAuthorized),
        "no control, no list"
    );
    hang_up(server, client);

    // ── The flag: a walk that stops at its bound says so across the stream ──
    let c = core(true, 2);
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    let got = client.model_files().expect("served");
    assert!(
        got.truncated,
        "the walk stopped after 2 entries of the 5 the folder holds: {got:?}"
    );
    assert!(
        got.files.len() <= 2,
        "the list is cut with the flag: {}",
        got.files.len()
    );
    hang_up(server, client);

    // ── A folder that is not there: the keyed why inside a success ─────────
    let c = core(true, 50_000);
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    std::fs::remove_dir_all(&models).expect("remove models dir");
    assert_eq!(
        client.model_files(),
        Ok(pai_core::client::ModelFilesReply {
            dir: models.to_string_lossy().into_owned(),
            files: Vec::new(),
            truncated: false,
            error: Some(Reason {
                key: "models-dir-unreadable".into(),
                args: vec![models.to_string_lossy().into_owned()],
            }),
        }),
        "the stream carries the why as the keyed pair, a null being the folder \
         having read: the picker shows an empty list with a text"
    );
    hang_up(server, client);
}

/// E2E phase: IP4a, over the stream. The same install and the same pins as
/// `manager_dbus_client_ip4a_e2e`: every write that re-renders answers `running`
/// and `notConverged` (IP3c put the JSON object on the frame's `ok`), and here
/// pai-core's stream client turns it back into `pai_core::client::Affected`,
/// pinned against the rows the manager itself reports at the moment of the answer.
/// The two methods IP4a adds, the entry save and the server profile switch, are
/// asked of the frame: the entry save, whose arm the stream has never had, with
/// the entry's own refusals, and the switch, whose card taken away is no refusal
/// but a not-converged row of the instance that kept its last good pair.
#[cfg(target_os = "linux")]
pub(crate) fn manager_pipe_client_ip4a_e2e() {
    use crate::manager::service::fakes::{FakeGpus, FakeGroup, FakePasswords};
    use crate::manager::service::ManagerError;
    use pai_core::client::{Affected, NotConvergedRow};

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    // The install of the D-Bus phase: `desk` runs `1a5c0001` on `CUDA0`, `lab`
    // runs `1a5c0002` on `CUDA1`, both entries grown to 131 072 tokens, `free` on
    // the roomy card and `tight` on the card a switch takes away.
    let path = crate::tests::dbus_client::seed_ip4a(dir.path(), &sys);
    let (big, small) = crate::tests::dbus_client::cards_ip4a(&path);
    let service = FakeService {
        running: vec!["desk".to_string()],
        state: UnitState::Inactive,
        ..FakeService::new()
    };
    let c = Arc::new(
        Manager::new(service, FakeAuthority::new(true), FakeResolver::lan())
            .with_group(FakeGroup::new())
            .with_gpus(FakeGpus::new(&[("CUDA0", big), ("CUDA1", small)])),
    );
    c.start_up();
    assert_eq!(
        c.render_failures()
            .iter()
            .map(|(id, err)| {
                (
                    id.clone(),
                    match err {
                        ManagerError::Invalid(r) => r.key.to_string(),
                        other => format!("{other:?}"),
                    },
                )
            })
            .collect::<Vec<_>>(),
        vec![("lab".to_string(), "model-profile-over-memory".to_string())],
        "IP4a: the seeded install renders `desk` and leaves `lab` over its memory"
    );
    crate::manager::service::write_applied("desk").expect("the applied record");
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &alice);

    let pool = || std::fs::read_to_string(sys.join("models.ini")).expect("models.ini");
    let profiles = || {
        std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("instance-profiles.ini")
    };
    let record = || std::fs::read_to_string(sys.join("instances.ini")).expect("instances.ini");
    let entry = |section: &str| -> Vec<(String, String)> {
        pai_core::ini::section_keys(&profiles(), section)
    };
    let key_of = |text: &str, section: &str, key: &str| -> Option<String> {
        pai_core::ini::section_keys(text, section)
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    };
    let refused = |key: &'static str, values: &[&str]| -> Result<Affected, ClientError> {
        Err(ClientError::Invalid(Refusal {
            key,
            values: values.iter().map(|v| v.to_string()).collect(),
        }))
    };
    let vals = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    };
    // The rows the design says a write answers, read from the manager at the
    // moment of the answer: `running` is the running instances the write touched
    // (`scope`, its render set) that drift from the pair they launched with, in id
    // order; the not-converged rows are every instance that kept its last good
    // pair, with the key of the check that stopped it and that check's args.
    let running_ids = ["desk"];
    let rows = |m: &Arc<Core>, scope: &[&str]| -> Affected {
        Affected {
            running: m
                .instances()
                .iter()
                .filter(|i| {
                    i.pending_restart
                        && scope.contains(&i.id.as_str())
                        && running_ids.contains(&i.id.as_str())
                })
                .map(|i| i.id.clone())
                .collect(),
            not_converged: m
                .render_failures()
                .iter()
                .map(|(id, err)| match err {
                    ManagerError::Invalid(r) => NotConvergedRow {
                        instance: id.clone(),
                        key: r.key.to_string(),
                        args: r.values.clone(),
                    },
                    other => panic!("IP4a: the install's refusals are keyed: {other:?}"),
                })
                .collect(),
        }
    };
    let row_of = |got: &Affected, id: &str| -> NotConvergedRow {
        got.not_converged
            .iter()
            .find(|r| r.instance == id)
            .unwrap_or_else(|| panic!("IP4a: the answer carries no row for {id}: {got:?}"))
            .clone()
    };
    let pin = |what: &str, got: &Affected, m: &Arc<Core>, scope: &[&str]| {
        assert_eq!(
            got,
            &rows(m, scope),
            "IP4a {what}: the client decodes the rows the manager reports at the moment \
             of the answer"
        );
    };

    // ── The pool's compare and swap: the rows of a write that re-renders both ─
    // A form key: the sampling is in the record after the start, not in the pool.
    let warm = pool().replacen("alpha.gguf\n", "alpha.gguf\nchat-template = chatml\n", 1);
    assert_ne!(warm, pool(), "IP4a: the pool write is a real change");
    let moved = client
        .write_file_if("models.ini", &warm, &pool())
        .expect("IP4a: the compare and swap lands and answers its rows");
    pin("the pool save", &moved, &c, &["desk", "lab"]);
    assert_eq!(
        moved.running,
        vec!["desk".to_string()],
        "IP4a: the save moved the pair of the running `desk` off the pair it launched \
         with: {moved:?}"
    );
    assert_eq!(
        row_of(&moved, "lab").key,
        "model-profile-over-memory",
        "IP4a: `lab` kept its last good pair, and the client's row carries the key that \
         stopped it: {moved:?}"
    );
    let lab = row_of(&moved, "lab");
    assert_eq!(
        (lab.args.first(), lab.args.get(1)),
        (Some(&"a1fa0001".to_string()), Some(&"lab".to_string())),
        "IP4a: the row carries the check's own args, naming the model and the instance profile \
         that do not fit: {moved:?}"
    );

    // ── The entry add and remove: the same rows, the render set of one profile ─
    let added = client
        .add_instance_profile_shadow("1a5c0001", "a1fa0002", "a1fa0002", "", "")
        .map(|(_, affected)| affected)
        .expect("IP4a: the entry add lands and answers its rows");
    pin("the entry add", &added, &c, &["desk"]);
    let shadow = shadow_id(&profiles(), "1a5c0001", "a1fa0002");
    assert!(
        profiles().contains(&format!("[1a5c0001/{shadow}]")),
        "IP4a: the add wrote the entry of the profile `desk` runs: {}",
        profiles()
    );
    let removed = client
        .remove_instance_profile_model("1a5c0001", &shadow)
        .expect("IP4a: the entry removal lands and answers its rows");
    pin("the entry remove", &removed, &c, &["desk"]);
    assert!(
        !profiles().contains(&format!("[1a5c0001/{shadow}]")),
        "IP4a: the removal cut the entry: {}",
        profiles()
    );

    // ── The record's two writes answer the rows too ───────────────────────
    // The switch's revision is the pool's text (the profile's own), the address's
    // is the record's: each is the file the write compares against.
    let switched = client
        .set_instance_profile("desk", "1a5c0002", &profiles())
        .expect("IP4a: the switch lands and answers its rows");
    pin("the record's switch", &switched, &c, &["desk"]);
    assert_eq!(
        key_of(&record(), "desk", "InstanceProfile").as_deref(),
        Some("1a5c0002"),
        "IP4a: the record points `desk` at the profile the client asked for"
    );
    let back_on = client
        .set_instance_profile("desk", "1a5c0001", &profiles())
        .expect("IP4a: the switch back lands and answers its rows");
    pin("the record's switch back", &back_on, &c, &["desk"]);
    let rec = record();
    let addressed = client
        .set_instance_address("desk", "127.0.0.1", "8595", &rec)
        .expect("IP4a: the address lands and answers its rows");
    pin("the address", &addressed, &c, &["desk"]);

    // ── The server profile switch: a method IP4a adds ─────────────────────
    assert_eq!(
        client.set_instance_profile_server("ghost", "5e4f0003"),
        Err(ClientError::NoInstanceProfile("ghost".into())),
        "IP4a: a profile the pool has no section for, decoded by the client"
    );
    assert_eq!(
        client.set_instance_profile_server("1a5c0002", "ghost"),
        Err(ClientError::NoServerProfile("ghost".into())),
        "IP4a: a server profile the node has no file for, decoded by the client"
    );
    let onto = client
        .set_instance_profile_server("1a5c0002", "5e4f0003")
        .expect("IP4a: the switch lands and answers its rows");
    pin("the switch onto the roomy card", &onto, &c, &["lab"]);
    assert!(
        onto.not_converged.is_empty(),
        "IP4a: the switch moves the ground of every entry of the profile, and `free`'s \
         card finds the grown entry, so `lab` converges: {onto:?}"
    );
    assert_eq!(
        key_of(&profiles(), "1a5c0002", "ServerProfile").as_deref(),
        Some("5e4f0003"),
        "IP4a: the switch wrote the `ServerProfile` of the instance profile"
    );
    let tight = client
        .set_instance_profile_server("1a5c0001", "5e4f0004")
        .expect("IP4a: a switch that takes a card away is no refusal");
    pin("the switch onto the tight card", &tight, &c, &["desk"]);
    assert_eq!(
        row_of(&tight, "desk").key,
        "model-profile-over-memory",
        "IP4a: the instance the switch left over the card is reported with the key that \
         stopped its render: {tight:?}"
    );
    let back = client
        .set_instance_profile_server("1a5c0001", "5e4f0001")
        .expect("IP4a: the switch back lands");
    pin("the switch back", &back, &c, &["desk"]);
    assert!(
        back.not_converged.is_empty(),
        "IP4a: the switch back onto `desk`'s card converges `desk` again: {back:?}"
    );

    // ── The entry save: a method IP4a adds, with the entry's own refusals ──
    let rev = client
        .instance_profile("1a5c0001")
        .expect("IP4a: the profile read")
        .revision;
    assert_eq!(
        rev,
        profiles(),
        "IP4a: the revision the read answers is the text of `instance-profiles.ini`"
    );
    let kept = profiles();
    assert_eq!(
        client.set_instance_profile_model("ghost", "a1fa0001", &[], &rev),
        Err(ClientError::NoInstanceProfile("ghost".into())),
        "IP4a: an entry of a profile the pool has no section for, decoded by the client"
    );
    assert_eq!(
        client.set_instance_profile_model("1a5c0001", "zeta", &[], &rev),
        refused("no-instance-profile-model", &["1a5c0001", "zeta"]),
        "IP4a: the profile lists no such model, and the refusal names the profile and \
         the model"
    );
    assert_eq!(
        client.set_instance_profile_model("1a5c0001", "a1fa0001", &[], "STALE TEXT"),
        Err(ClientError::Changed),
        "IP4a: a revision the pool no longer holds writes nothing"
    );
    match client.set_instance_profile_model(
        "1a5c0001",
        "a1fa0001",
        &vals(&[("ctx-size", "abc")]),
        &rev,
    ) {
        Err(ClientError::Invalid(r)) => {
            assert_eq!(
                r.key, "not-whole-number-in-range",
                "IP4a: a value the entry's checks refuse is the keyed refusal, and it is \
                 not a row: {r:?}"
            );
            assert_eq!(
                r.values.first().map(String::as_str),
                Some("ctx-size"),
                "IP4a: the refusal names the key it stopped on: {r:?}"
            );
        }
        other => {
            panic!("IP4a: the entry save of a nonsense value answers a keyed refusal: {other:?}")
        }
    }
    assert_eq!(profiles(), kept, "IP4a: every refused save wrote no byte");
    let landed = client
        .set_instance_profile_model("1a5c0001", "a1fa0001", &vals(&[("ctx-size", "1024")]), &rev)
        .expect("IP4a: the entry save lands over the frame");
    pin("the entry save", &landed, &c, &["desk"]);
    assert_eq!(
        landed.running,
        vec!["desk".to_string()],
        "IP4a: the entry the save shrank moved the pair of the running `desk`: {landed:?}"
    );
    assert!(
        entry("1a5c0001/a1fa0001")
            .iter()
            .any(|(k, v)| k == "ctx-size" && v == "1024"),
        "IP4a: the save wrote the entry of [1a5c0001/a1fa0001]: {}",
        profiles()
    );
    assert!(
        entry("1a5c0002/a1fa0001")
            .iter()
            .any(|(k, v)| k == "ctx-size" && v == "131072"),
        "IP4a: the save of one profile left the other profile's entry alone: {}",
        profiles()
    );
    let render = std::fs::read_to_string(sys.join("models@desk.ini")).expect("the render");
    assert!(
        render.contains("ctx-size = 1024"),
        "IP4a: the entry the client saved rides the render of every instance running the \
         profile: {render}"
    );
    hang_up(server, client);

    // ── The authorization of the two methods IP4a adds ──────────────────
    // The two verbs are guarded as every write of a served file is, so over the
    // frame the principal gate and the `configure` right reach them too: a
    // `pai` member's call, vouched for by the bff's connection, lands; a name
    // outside `pai` is refused with no byte written; the plain name of the two
    // verbs, asked by a caller the authority refuses (outside `pai`), is refused.
    // A manager of its own over the same install.
    {
        let passwords = FakePasswords::new();
        let asked_admin = passwords.asked_admin.clone();
        let as_core = Arc::new(
            Manager::new(
                FakeService::new().running(&["desk"]),
                FakeAuthority::new(true).bff(&Caller(BFF_SID.into())),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_passwords(passwords)
            .with_gpus(FakeGpus::new(&[("CUDA0", big), ("CUDA1", small)])),
        );
        let (server, client) = connect(&as_core, &Caller(BFF_SID.into()));

        // The switch: the member's lands, the outsider's writes nothing.
        client
            .acting_for("alice")
            .set_instance_profile_server("1a5c0001", "5e4f0003")
            .map(|_| ())
            .expect("IP4a review: the member's switch lands over the frame, the bff vouching");
        assert_eq!(
            key_of(&profiles(), "1a5c0001", "ServerProfile").as_deref(),
            Some("5e4f0003"),
            "IP4a review: the member's `As` switch wrote the profile's `ServerProfile`"
        );
        let kept = profiles();
        assert_eq!(
            client
                .acting_for("bob")
                .set_instance_profile_server("1a5c0001", "5e4f0001")
                .map(|_| ()),
            Err(ClientError::NotAuthorized),
            "IP4a review: the `As` switch of a name outside `pai` is refused"
        );
        assert_eq!(
            profiles(),
            kept,
            "IP4a review: the refused `As` switch wrote no byte: {kept}"
        );

        // The entry save: the member's lands, the outsider's writes nothing.
        let rev = client
            .acting_for("alice")
            .instance_profile("1a5c0001")
            .expect("IP4a review: the member reads the profile, the bff vouching")
            .revision;
        assert_eq!(
            rev,
            profiles(),
            "IP4a review: the read's revision is the text of `instance-profiles.ini`"
        );
        client
            .acting_for("alice")
            .set_instance_profile_model(
                "1a5c0001",
                "a1fa0001",
                &vals(&[("ctx-size", "4096")]),
                &rev,
            )
            .map(|_| ())
            .expect("IP4a review: the member's entry save lands over the frame, the bff vouching");
        assert!(
            entry("1a5c0001/a1fa0001")
                .iter()
                .any(|(k, v)| k == "ctx-size" && v == "4096"),
            "IP4a review: the member's `As` save wrote the entry: {}",
            profiles()
        );
        let kept = profiles();
        assert_eq!(
            client
                .acting_for("bob")
                .set_instance_profile_model(
                    "1a5c0001",
                    "a1fa0001",
                    &vals(&[("ctx-size", "512")]),
                    &rev
                )
                .map(|_| ()),
            Err(ClientError::NotAuthorized),
            "IP4a review: the `As` entry save of a name outside `pai` is refused"
        );
        assert_eq!(
            profiles(),
            kept,
            "IP4a review: the refused `As` calls wrote no byte: {kept}"
        );
        assert_eq!(
            *asked_admin.lock().unwrap(),
            vec![
                "alice".to_string(),
                "bob".into(),
                "alice".into(),
                "alice".into(),
                "bob".into(),
            ],
            "IP4a review: the membership of the vouched name, asked once per `As` call, the \
             switch pair then the read and the entry-save pair"
        );
        assert_eq!(
            asked(&as_core),
            vec![],
            "IP4a review: the `As` calls ask polkit nothing: the right is the pair (the bff's \
             connection, a current member)"
        );
        hang_up(server, client);
    }

    // The plain names of the two verbs, asked by a caller outside `pai` (the
    // authority refuses it `configure`): refused, polkit asked of the caller,
    // no byte written.
    {
        let plain_core = Arc::new(
            Manager::new(
                FakeService::new(),
                FakeAuthority::new(false),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new()),
        );
        let (server, client) = connect(&plain_core, &alice);
        let kept = profiles();
        assert_eq!(
            client
                .set_instance_profile_server("1a5c0001", "5e4f0004")
                .map(|_| ()),
            Err(ClientError::NotAuthorized),
            "IP4a review: the plain switch of a caller outside `pai` is refused"
        );
        assert_eq!(
            client
                .set_instance_profile_model(
                    "1a5c0001",
                    "a1fa0001",
                    &vals(&[("ctx-size", "512")]),
                    &profiles()
                )
                .map(|_| ()),
            Err(ClientError::NotAuthorized),
            "IP4a review: the plain entry save of a caller outside `pai` is refused"
        );
        assert_eq!(
            profiles(),
            kept,
            "IP4a review: the plain refusals wrote no byte: {kept}"
        );
        assert_eq!(
            asked(&plain_core),
            [
                (alice.clone(), Action::Configure),
                (alice.clone(), Action::Tune),
            ],
            "IP4a review: each plain call asks polkit of the caller"
        );
        hang_up(server, client);
    }
}

// ── IP4b: the row's instance profile and host, the port a create answers ────
// ── (ARCHITECTURE.md, the IP4 entry, "Slices", IP4b) ────────────────────────

/// One raw frame asked of the server, on a connection of its own: the reply's
/// `ok` value. The row's keys are the frame's own, so the two new fields are
/// pinned where they cross the wire, not only where the client decodes them.
fn ask_raw(core: &Arc<Core>, caller: &Caller, request: serde_json::Value) -> serde_json::Value {
    use pai_core::client::pipe::{read_frame, write_frame};

    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let core = core.clone();
    let caller = caller.clone();
    let server = std::thread::spawn(move || serve_stream(&core, caller, s0));
    let mut stream = s1;
    stream
        .set_read_timeout(Some(DEADLINE))
        .expect("read timeout");
    write_frame(&mut stream, request.to_string().as_bytes()).expect("write frame");
    let body = read_frame(&mut stream)
        .expect("read frame")
        .expect("the server answers");
    let reply: serde_json::Value = serde_json::from_slice(&body).expect("the reply is JSON");
    drop(stream);
    server
        .join()
        .expect("the server thread")
        .expect("a clean end");
    reply
        .get("ok")
        .cloned()
        .unwrap_or_else(|| panic!("an ok reply: {reply}"))
}

/// IP4b 3: `Version` answers, beside the framework version, the protocol number
/// of the methods this manager speaks. Nothing is read, so a plain test.
#[test]
fn the_pipe_client_reads_the_managers_protocol() {
    use pai_core::client::ManagerVersion;

    let c = core(true, &[]);
    let caller = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &caller);
    assert_eq!(
        client.version(),
        Ok(Some(ManagerVersion {
            version: env!("CARGO_PKG_VERSION").to_string(),
            // IP4b 3: the row grew `instanceProfile` and `hostname` and
            // `CreateInstance` answers the port, so the protocol is the one the manager's PROTOCOL names.
            protocol: 30,
        })),
        "the protocol the pipe client reads"
    );
    hang_up(server, client);
}

/// E2E phase: IP4b, over the stream. The same pins as
/// `manager_dbus_client_ip4b_e2e`, on the frame's own shape: the rows of
/// `Instances` and `ListInstances` carry the instance profile the section runs
/// and the host it sets, beside the states of the apply they already carried,
/// and pai-core's stream client decodes all five. `CreateInstance` takes the
/// instance profile and answers the port: 8581 on an empty record, 8582 with
/// 8581 taken, and a name the pool has no section for is the keyed refusal.
#[cfg(target_os = "linux")]
pub(crate) fn manager_pipe_client_ip4b_e2e() {
    use crate::manager::service::fakes::{FakeGpus, FakeGroup};
    use serde_json::{json, Value};

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    crate::tests::dbus_client::seed_ip4b(dir.path(), &sys);
    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_gpus(FakeGpus::new(&[("CUDA0", 400_000), ("CUDA1", 400_000)])),
    );
    c.start_up();
    // `desk` launched on a pair nobody launched with: converged, and drifting.
    let state = crate::paths::instance_state_dir().join("desk");
    std::fs::create_dir_all(&state).expect("the state folder");
    std::fs::write(state.join("applied"), "0".repeat(64)).expect("the applied record");
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &alice);

    // The row's key for the instance profile: the design names it
    // `instanceProfile` and the row's older keys are snake_case
    // (`server_profile`), so the pin accepts either spelling and pins the VALUE,
    // which is the rule.
    let profile_keys = ["instanceProfile", "instance_profile"];
    let row_of = |rows: &[Value], id: &str| -> Value {
        rows.iter()
            .find(|row| row.get("id").and_then(Value::as_str) == Some(id))
            .unwrap_or_else(|| panic!("IP4b: the rows carry {id}: {rows:?}"))
            .clone()
    };
    // The key is there, and its value: `null` is no host (the pipe has a null,
    // as the label's does), and the empty string says the same.
    let field = |row: &Value, names: &[&str]| -> Option<String> {
        let value = names
            .iter()
            .find_map(|name| row.get(*name))
            .unwrap_or_else(|| panic!("IP4b: the row carries a key of {names:?}: {row}"));
        match value {
            Value::Null => None,
            Value::String(text) => Some(text.clone()),
            other => panic!("IP4b: the field is text or null: {other}"),
        }
    };

    // ── IP4b 1: both frames' rows carry both fields, beside the states ─────
    for method in ["Instances", "ListInstances"] {
        let answer = ask_raw(&c, &alice, json!({"method": method}));
        let rows = answer
            .as_array()
            .expect("IP4b: the answer is an array of rows");
        let desk = row_of(rows, "desk");
        let lab = row_of(rows, "lab");
        assert_eq!(
            (
                field(&desk, &profile_keys).as_deref(),
                field(&desk, &["hostname"]).as_deref()
            ),
            (Some("1a5c0004"), None),
            "IP4b: {method} carries the instance profile `desk` runs, and no host: its \
             section sets Bind = localhost after the first start: {rows:?}"
        );
        assert_eq!(
            field(&lab, &profile_keys).as_deref(),
            Some("1a5c0003"),
            "IP4b: {method} carries the profile of the section that names no host: {rows:?}"
        );
        assert!(
            matches!(field(&lab, &["hostname"]).as_deref(), None | Some("")),
            "IP4b: {method} answers `lab` with no host, not with a host of the node's own: \
             {lab}"
        );
        assert_eq!(
            (
                desk.get("converged").and_then(Value::as_bool),
                desk.get("pendingRestart").and_then(Value::as_bool),
                field(&desk, &["reason"]),
            ),
            (Some(true), Some(true), None),
            "IP4b: the two new fields ride the row beside the states it already carried: \
             {desk}"
        );
        assert_eq!(
            (
                lab.get("converged").and_then(Value::as_bool),
                lab.get("pendingRestart").and_then(Value::as_bool),
                lab.get("reason")
                    .and_then(|r| r.get("key"))
                    .and_then(Value::as_str),
            ),
            (
                Some(false),
                Some(false),
                Some("model-profile-device-outside")
            ),
            "IP4b: the render the device check stopped rides its key on the same row: {lab}"
        );
        let args: Vec<&str> = lab
            .get("reason")
            .and_then(|r| r.get("args"))
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        assert!(
            args.contains(&"lab") && args.contains(&"CUDA1"),
            "IP4b: the reason's args name the instance and the card it stopped on: {args:?}"
        );
    }

    // ── IP4b 1: the client decodes both fields and the states, in one read ──
    let rows = client.instances().expect("IP4b: instances");
    let row = |id: &str| {
        rows.iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("IP4b: the list carries {id}: {rows:?}"))
            .clone()
    };
    let desk = row("desk");
    assert_eq!(
        (
            desk.instance_profile.as_deref(),
            desk.hostname.as_deref(),
            desk.server_profile.as_deref(),
            desk.port
        ),
        (Some("1a5c0004"), None, Some("5e4f0001"), 8581),
        "IP4b: the client's row carries the instance profile it runs, and no host: the \
         section sets Bind = localhost after the first start (BL3), beside the fields it carried"
    );
    assert_eq!(
        (desk.converged, desk.pending_restart, desk.reason.is_none()),
        (true, true, true),
        "IP4b: the new fields ride the row beside the states, in the one read"
    );
    let lab = row("lab");
    assert_eq!(
        (lab.instance_profile.as_deref(), lab.hostname.as_deref()),
        (Some("1a5c0003"), None),
        "IP4b: a record that sets no host is answered as no host"
    );
    assert_eq!(
        (lab.converged, lab.pending_restart),
        (false, false),
        "IP4b: `lab` reads not converged, and not drifting: {lab:?}"
    );
    assert_eq!(
        lab.reason.as_ref().map(|r| r.key.as_str()),
        Some("model-profile-device-outside"),
        "IP4b: and its row carries the keyed reason"
    );

    // ── IP4b 2: the create answers the port, from the instance profile ──────
    std::fs::write(sys.join("instances.ini"), "").expect("the record emptied");
    let record = || std::fs::read_to_string(sys.join("instances.ini")).expect("instances.ini");
    let key_of = |text: &str, section: &str, key: &str| -> Option<String> {
        pai_core::ini::section_keys(text, section)
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    };
    let (first, port) = client
        .create_instance("llama.cpp", "1a5c0005", "", "", 0)
        .expect("IP4b 2: a create on an empty record");
    assert_eq!(
        port, 23620,
        "IP4b 2: a create on an empty record answers 23620"
    );
    assert_eq!(
        (
            key_of(&record(), &first, "InstanceProfile").as_deref(),
            key_of(&record(), &first, "Port").as_deref(),
            key_of(&record(), &first, "ServerProfile"),
            key_of(&record(), &first, "Hostname"),
        ),
        (Some("1a5c0005"), Some("23620"), None, None),
        "IP4b 2: the section names the instance profile the create was given and carries \
         the port it answered: no server profile, no host"
    );
    let (second, port) = client
        .create_instance("llama.cpp", "1a5c0005", "", "", 0)
        .expect("IP4b 2: the second create");
    assert_eq!(
        port, 23621,
        "IP4b 2: with 23620 taken, the create answers the next free one, and two instances \
         of one instance profile is no refusal"
    );
    assert_eq!(
        client
            .create_instance("llama.cpp", "nope", "", "", 0)
            .map(|_| ()),
        Err(ClientError::NoInstanceProfile("nope".into())),
        "IP4b 2: the third name is judged as an instance profile, and the refusal names it"
    );
    assert_eq!(
        pai_core::ini::parse_sections(&record())
            .into_iter()
            .map(|s| s.id)
            .collect::<Vec<_>>(),
        vec![first.clone(), second.clone()],
        "IP4b 2: the refused create wrote no section"
    );
    hang_up(server, client);
}

/// E2E phase: CP1, the copy verbs over the stream, on the frame
/// (`ARCHITECTURE.md` "Profile copy", slice CP1): the same pins as the D-Bus
/// phase, `CopyServerProfile` / `CopyServerProfileAs` and
/// `CopyInstanceProfile` / `CopyInstanceProfileAs`. The copies cross as plain
/// successes and the bytes land on disk; every refusal crosses decoded with
/// its name. The `As` form rides the bff's account, and the pair decides the
/// right: polkit is asked nothing. No copy renders, probes a state, or
/// reaches a unit verb.
pub(crate) fn manager_pipe_client_cp1_copy_profile_e2e() {
    use crate::manager::service::fakes::FakePasswords;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    const POOL: &str = "[lab]\nServerProfile = lab\n\n[lab/alpha]\nsame-as = alpha\ndevice = cuda0\n\n[lab/gamma]\nsame-as = gamma\ngpu_split = \"0/1,1/2\"\n\n[unassigned]\nServerProfile = lab\n";
    const RECORD: &str =
        "[default]\nInstanceProfile = unassigned\nHostname = 127.0.0.1\nPort = 8581\n";
    const LAB: &str = "[Server]\nHostname = 0.0.0.0\nPort = 8681\nOpencodeApiKey = sk-local-3f9a\n";
    std::fs::write(sys.join("instance-profiles.ini"), POOL).expect("pool");
    std::fs::write(sys.join("instances.ini"), RECORD).expect("record");
    std::fs::write(sys.join("server@lab.ini"), LAB).expect("server profile");
    std::fs::write(sys.join("server@default.ini"), "[Server]\nPort = 8581\n")
        .expect("server profile");

    let pool = || std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool");
    let record = || std::fs::read_to_string(sys.join("instances.ini")).expect("record");
    let bytes_of = |name: &str| std::fs::read(sys.join(name)).expect("read");
    let section =
        |text: &str, id: &str| pai_core::ini::text::section_text(text, id).unwrap_or_default();
    // A section read as a copy leaves it, in two parts: `header_of` is its
    // header line, which the copy renames to the new id, `body_of` the text
    // after the header. `section_text` starts AT the header line, so a copy's
    // whole section can never equal the source's; what a copy owes is its own
    // header and the source's body. The body's trailing line endings are off
    // the comparison because the last section of a copy ends the file, where
    // the same section of the source ends at a blank line.
    let header_of = |text: &str, id: &str| -> String {
        section(text, id)
            .split_once('\n')
            .map(|(line, _)| line.to_string())
            .unwrap_or_default()
    };
    let body_of = |text: &str, id: &str| -> String {
        section(text, id)
            .split_once('\n')
            .map(|(_, rest)| rest.trim_end_matches(['\r', '\n']).to_string())
            .unwrap_or_default()
    };
    let ids_of = |text: &str| -> Vec<String> {
        pai_core::ini::parse_sections(text)
            .into_iter()
            .map(|s| s.id)
            .collect()
    };
    let refused = |key: &'static str, values: &[&str]| -> ClientError {
        ClientError::Invalid(Refusal {
            key,
            values: values.iter().map(|v| v.to_string()).collect(),
        })
    };

    // ── The plain form, answered to a caller with configure ──────────────
    {
        let c = core(true, &[]);
        let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
        let (server, client) = connect(&c, &alice);

        assert_eq!(
            client.copy_server_profile("llama.cpp", "lab", "team"),
            Ok(()),
            "the copy of a server profile lands"
        );
        assert_eq!(
            bytes_of("server@team.ini"),
            LAB.as_bytes(),
            "the bytes cross inside the manager: the copy is the source byte for \
             byte, the API key line included"
        );
        assert_eq!(
            client.copy_server_profile("llama.cpp", "nope", "team2"),
            Err(ClientError::NoServerProfile("nope".into())),
            "a source with no file, decoded with the name"
        );
        assert_eq!(
            client.copy_server_profile("llama.cpp", "lab", "default"),
            Err(ClientError::ServerProfileExists("default".into())),
            "a target the engine has, decoded with the name"
        );
        assert_eq!(
            client.copy_server_profile("llama.cpp", "lab", "Bad Id"),
            Err(refused("server-profile-bad-id", &["Bad Id"])),
            "a target the rule refuses, decoded as the keyed refusal"
        );
        assert_eq!(
            client.copy_server_profile("vllm", "lab", "team3"),
            Err(refused("unknown-engine", &["vllm"])),
            "the engine is asked first, as the create answers it"
        );
        assert_eq!(
            client.copy_instance_profile("lab", "team"),
            Ok(()),
            "the copy of an instance profile lands"
        );
        let p = pool();
        assert!(
            p.starts_with(POOL),
            "the pool's own bytes keep their place: {p}"
        );
        // STEP 31 (e): the copied entries are Shadows under the ids the copy drew.
        let team_alpha = format!("team/{}", shadow_id(&p, "team", "alpha"));
        let team_gamma = format!("team/{}", shadow_id(&p, "team", "gamma"));
        for id in ["team", team_alpha.as_str(), team_gamma.as_str()] {
            assert_eq!(
                header_of(&p, id),
                format!("[{id}]"),
                "each copied section carries the header of the new id"
            );
        }
        assert_eq!(
            body_of(&p, "team"),
            body_of(POOL, "lab"),
            "the section crosses as the source's, keys included"
        );
        assert_eq!(
            body_of(&p, &team_alpha),
            body_of(POOL, "lab/alpha"),
            "the first entry crosses with its keys"
        );
        assert_eq!(
            body_of(&p, &team_gamma),
            body_of(POOL, "lab/gamma"),
            "the second entry crosses with its keys"
        );
        assert_eq!(
            ids_of(&p),
            vec![
                "lab",
                "lab/alpha",
                "lab/gamma",
                "unassigned",
                "team",
                team_alpha.as_str(),
                team_gamma.as_str()
            ],
            "the copied sections append at the file's end, the profile first, \
             then its entries in the source's order"
        );
        assert_eq!(
            client.copy_instance_profile("nope", "t1"),
            Err(ClientError::NoInstanceProfile("nope".into())),
            "a source the pool has no section for, decoded with the name"
        );
        assert_eq!(
            client.copy_instance_profile("lab", "unassigned"),
            Err(ClientError::InstanceProfileExists("unassigned".into())),
            "a target the pool has, decoded with the name"
        );
        assert_eq!(
            client.copy_instance_profile("lab", "Bad Id"),
            Err(refused("instance-profile-bad-id", &["Bad Id"])),
            "a target the rule refuses, decoded as the keyed refusal"
        );
        assert_eq!(record(), RECORD, "no copy wrote the record");
        assert_eq!(
            calls(&c),
            vec![],
            "the copies render nothing: no state probe, no unit verb"
        );
        assert_eq!(
            asked(&c),
            vec![(alice.clone(), Action::Configure); 9],
            "every verb asked configure of the connection's caller, once per call"
        );
        assert!(
            !sys.join("server@team2.ini").exists()
                && !sys.join("server@team3.ini").exists()
                && !pool().contains("[t1]"),
            "the refused copies wrote nothing"
        );
        hang_up(server, client);
    }

    // ── The `As` form, on the bff's account ──────────────────────────────
    {
        let passwords = FakePasswords::new();
        let asked_admin = passwords.asked_admin.clone();
        let (c, _checked) = auth_core(passwords);
        let (server, client) = connect(&c, &Caller(BFF_SID.into()));

        let member = client.acting_for("alice");
        assert_eq!(
            member.copy_server_profile("llama.cpp", "lab", "as-team"),
            Ok(()),
            "a member's copy, vouched for by the bff: the right is the pair, \
             not polkit"
        );
        assert_eq!(
            bytes_of("server@as-team.ini"),
            LAB.as_bytes(),
            "the member's copy is the source, byte for byte"
        );
        assert_eq!(
            member.copy_instance_profile("lab", "as-ip"),
            Ok(()),
            "the member's instance profile copy"
        );
        let p = pool();
        assert_eq!(
            header_of(&p, "as-ip"),
            "[as-ip]",
            "the member's copy carries the header of the new id"
        );
        assert_eq!(
            body_of(&p, "as-ip"),
            body_of(POOL, "lab"),
            "the member's copy carries the section: {p}"
        );
        // STEP 31 (e): the entry is a Shadow under the id the copy drew.
        let as_alpha = format!("as-ip/{}", shadow_id(&p, "as-ip", "alpha"));
        assert_eq!(
            header_of(&p, &as_alpha),
            format!("[{as_alpha}]"),
            "and the entry's header"
        );
        assert_eq!(
            body_of(&p, &as_alpha),
            body_of(POOL, "lab/alpha"),
            "and the entry"
        );

        let outsider = client.acting_for("bob");
        assert_eq!(
            outsider.copy_server_profile("llama.cpp", "lab", "bob-team"),
            Err(ClientError::NotAuthorized),
            "bob is no member of `pai`"
        );
        assert_eq!(
            outsider.copy_instance_profile("lab", "bob-ip"),
            Err(ClientError::NotAuthorized),
            "the same for the instance profile copy"
        );
        assert!(
            !sys.join("server@bob-team.ini").exists() && !pool().contains("[bob-ip]"),
            "a refusal of the `As` form wrote nothing"
        );

        assert_eq!(
            asked(&c),
            Vec::<(Caller, Action)>::new(),
            "an `As` call asks polkit nothing: the pair decides"
        );
        assert_eq!(
            *c.authority().asked_bff.lock().unwrap(),
            vec![Caller(BFF_SID.into()); 4],
            "the caller checked once per `As` call"
        );
        assert_eq!(
            asked_admin.lock().unwrap().clone(),
            vec![
                "alice".to_string(),
                "alice".into(),
                "bob".into(),
                "bob".into()
            ],
            "the membership of the vouched name, asked once per call, never cached"
        );
        assert_eq!(calls(&c), vec![], "and nothing reaches the service manager");
        // The bound clients share the connection: the stream stays open while
        // any of them lives, so they go before the hang up.
        drop(member);
        drop(outsider);
        hang_up(server, client);
    }
}

/// F2b of "Choosing the model file on the web": `ModelsDir` over the stream,
/// with pai-core's client. The answer is the text of `[Node] ModelsDir` in
/// `manager.ini`: the setting's folder when the key is there, the empty text
/// when the file is absent or the section has no key. Nothing asks polkit and
/// nothing reaches the service manager. The read goes through the file under
/// this phase's redirect, so it lives in the e2e.
pub(crate) fn manager_pipe_client_models_dir_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let ini = crate::paths::manager_ini();
    std::fs::create_dir_all(ini.parent().expect("parent")).expect("config dir");

    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let c = core(true, &[]);
    let (server, client) = connect(&c, &alice);

    std::fs::write(&ini, "[Node]\nModelsDir = /x\n").expect("manager.ini");
    assert_eq!(
        client.models_dir(),
        Ok("/x".to_string()),
        "the setting's folder, as written"
    );

    std::fs::remove_file(&ini).expect("remove manager.ini");
    assert_eq!(
        client.models_dir(),
        Ok(crate::paths::default_models_dir().display().to_string()),
        "no manager.ini: the default folder"
    );

    std::fs::write(&ini, "[Other]\nModelsDir = /x\n").expect("manager.ini");
    assert_eq!(
        client.models_dir(),
        Ok(crate::paths::default_models_dir().display().to_string()),
        "no [Node] ModelsDir key: the default folder"
    );

    assert_eq!(
        *c.authority().asked_quietly.lock().unwrap(),
        Vec::<(Caller, Action)>::new(),
        "the plain read asks polkit nothing"
    );
    assert_eq!(
        *c.authority().asked.lock().unwrap(),
        Vec::<(Caller, Action)>::new(),
        "the plain read asks polkit nothing, not even with a prompt"
    );
    assert_eq!(
        *c.service().calls.lock().unwrap(),
        Vec::<Call>::new(),
        "the plain read reaches no service manager"
    );
    hang_up(server, client);
}

/// The bff's SID in the N4b phase and another caller's, which is no bff.
const N4_OTHER_SID: &str = "S-1-5-21-3623811015-3361044348-30300820-1042";

/// pai-core's stream client, N4b: the three name verbs and `ProfileNames`,
/// the same pins as the D-Bus phase (`manager_dbus_client_n4_names_e2e`) on
/// the frame: plain, acting for a member, refused for a non-member, refused
/// once the member is struck, refused for a plain caller.
pub(crate) fn manager_pipe_client_n4_names_e2e() {
    use crate::manager::service::fakes::{FakeGroup, FakePasswords};
    use pai_core::client::Affected;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(
        sys.join("server@default.ini"),
        "[Server]\nPort = 8080\nHostname = 127.0.0.1\n",
    )
    .expect("default");
    std::fs::write(
        sys.join("models.ini"),
        "[Qwen]\nmodel = /models/Qwen.gguf\n",
    )
    .expect("models");
    std::fs::write(
        sys.join("instance-profiles.ini"),
        "[lan]\nServerProfile = default\n",
    )
    .expect("pool");
    let names = |client: &PipeClient<UnixStream>| -> Vec<(String, String, String)> {
        let mut rows: Vec<_> = client
            .profile_names()
            .expect("profile_names")
            .into_iter()
            .map(|r| (r.kind, r.id, r.name))
            .collect();
        rows.sort();
        rows
    };
    let want = |server: &str, model: &str, instance: &str| {
        vec![
            (
                "instance".to_string(),
                "lan".to_string(),
                instance.to_string(),
            ),
            ("model".to_string(), "Qwen".to_string(), model.to_string()),
            (
                "server".to_string(),
                "default".to_string(),
                server.to_string(),
            ),
        ]
    };

    let passwords = FakePasswords::new();
    let admins = passwords.admins.clone();
    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).bff(&Caller(BFF_SID.into())),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(passwords),
    );

    // 1. A plain caller writes each name and reads each back; a model's save
    // answers `Affected`, empty here since nothing runs.
    let (server, client) = connect(&c, &Caller(N4_OTHER_SID.into()));
    client
        .set_server_profile_name("default", "Office")
        .expect("the server profile's name");
    assert_eq!(
        client
            .set_model_profile_name("Qwen", "Qwen-Fast")
            .expect("the model's name"),
        Affected::default(),
        "a model's name answers the save's Affected"
    );
    client
        .set_instance_profile_name("lan", "Office box")
        .expect("the instance profile's name");
    assert_eq!(
        names(&client),
        want("Office", "Qwen-Fast", "Office box"),
        "each name read back over the frame, the id where none is set"
    );

    // 2. The bff acting for a member: the `As` forms write and read the names.
    let (bff_server, bff) = connect(&c, &Caller(BFF_SID.into()));
    let bound = bff.acting_for("alice");
    bound
        .set_server_profile_name("default", "Desk")
        .expect("the server profile's name, for alice");
    assert_eq!(
        bound
            .set_model_profile_name("Qwen", "Desk-Qwen")
            .expect("the model's name, for alice"),
        Affected::default(),
    );
    bound
        .set_instance_profile_name("lan", "Desk box")
        .expect("the instance profile's name, for alice");
    assert_eq!(
        names(&bound),
        want("Desk", "Desk-Qwen", "Desk box"),
        "the acting form writes and reads the same names"
    );
    drop(bound);

    // 3. A principal who is no current member of `pai` is refused by each
    // verb; once alice is struck from the admins, her calls are refused too.
    let bob = bff.acting_for("bob");
    assert_eq!(
        bob.set_server_profile_name("default", "Bob"),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        bob.set_model_profile_name("Qwen", "Bob"),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        bob.set_instance_profile_name("lan", "Bob"),
        Err(ClientError::NotAuthorized)
    );
    drop(bob);
    admins.lock().unwrap().remove("alice");
    let gone = bff.acting_for("alice");
    assert_eq!(
        gone.set_server_profile_name("default", "Gone"),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        gone.set_model_profile_name("Qwen", "Gone"),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        gone.set_instance_profile_name("lan", "Gone"),
        Err(ClientError::NotAuthorized)
    );
    drop(gone);
    assert_eq!(
        names(&client),
        want("Desk", "Desk-Qwen", "Desk box"),
        "the refused principals wrote no name"
    );
    hang_up(bff_server, bff);
    hang_up(server, client);

    // 4. A plain caller the manager refuses reads nothing and writes nothing.
    let denied = core(false, &[]);
    let (denied_server, refused) = connect(&denied, &Caller(N4_OTHER_SID.into()));
    let before = (
        std::fs::read_to_string(sys.join("server@default.ini")).expect("server"),
        std::fs::read_to_string(sys.join("models.ini")).expect("models"),
        std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool"),
    );
    assert_eq!(refused.profile_names(), Err(ClientError::NotAuthorized));
    assert_eq!(
        refused.set_server_profile_name("default", "Nope"),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        refused.set_model_profile_name("Qwen", "Nope"),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        refused.set_instance_profile_name("lan", "Nope"),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        (
            std::fs::read_to_string(sys.join("server@default.ini")).expect("server"),
            std::fs::read_to_string(sys.join("models.ini")).expect("models"),
            std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool"),
        ),
        before,
        "the refused calls wrote no file"
    );
    hang_up(denied_server, refused);
}

/// pai-core's stream client, N5t: the three named creates, the same pins as the
/// D-Bus phase (`manager_dbus_client_n5t_named_creates_e2e`) on the frame: each
/// created plain and acting for a member, a copy, a clash and every refusal
/// writing nothing.
pub(crate) fn manager_pipe_client_n5t_named_creates_e2e() {
    use crate::manager::service::fakes::{FakeGroup, FakePasswords};

    fn is_id(id: &str) -> bool {
        id.len() == 8 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(
        sys.join("server@default.ini"),
        "[Server]\nPort = 8080\nHostname = 127.0.0.1\n",
    )
    .expect("default");
    std::fs::write(
        sys.join("models.ini"),
        "[Qwen]\nmodel = /models/Qwen.gguf\n",
    )
    .expect("models");
    std::fs::write(
        sys.join("instance-profiles.ini"),
        "[lan]\nServerProfile = default\n",
    )
    .expect("pool");
    let names = |client: &PipeClient<UnixStream>| -> Vec<(String, String, String)> {
        client
            .profile_names()
            .expect("profile_names")
            .into_iter()
            .map(|r| (r.kind, r.id, r.name))
            .collect()
    };
    let row =
        |kind: &str, id: &str, name: &str| (kind.to_string(), id.to_string(), name.to_string());
    let state = || {
        let mut entries: Vec<String> = std::fs::read_dir(&sys)
            .expect("engine config dir")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        entries.sort();
        (
            entries,
            std::fs::read_to_string(sys.join("server@default.ini")).expect("server"),
            std::fs::read_to_string(sys.join("models.ini")).expect("models"),
            std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool"),
        )
    };

    let passwords = FakePasswords::new();
    let admins = passwords.admins.clone();
    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).bff(&Caller(BFF_SID.into())),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(passwords),
    );

    // 1. A plain caller creates each profile and reads the names back.
    let (server, client) = connect(&c, &Caller(N4_OTHER_SID.into()));
    let made = client
        .create_server_profile_named("llama.cpp", "Office", "")
        .expect("the server profile, named");
    assert!(is_id(&made), "the id is 8 hex digits: {made}");
    let instance = client
        .create_instance_profile_named("Office box", "default", "")
        .expect("the instance profile, named");
    assert!(is_id(&instance), "{instance}");
    let model = client
        .create_model_profile_named("Fast", "", &[("model".into(), "/models/Fast.gguf".into())])
        .expect("the model profile, named");
    assert!(is_id(&model), "{model}");
    let rows = names(&client);
    assert!(rows.contains(&row("server", &made, "Office")), "{rows:?}");
    assert!(
        rows.contains(&row("instance", &instance, "Office box")),
        "{rows:?}"
    );
    assert!(rows.contains(&row("model", &model, "Fast")), "{rows:?}");

    // A copy of the server profile just made is a new id, named as asked.
    let copy = client
        .create_server_profile_named("llama.cpp", "Desk", &made)
        .expect("a copy, named");
    assert!(is_id(&copy) && copy != made, "{copy}");
    assert!(names(&client).contains(&row("server", &copy, "Desk")));

    // A clash with a name taken is refused, and nothing is written.
    let before = state();
    assert!(
        client
            .create_server_profile_named("llama.cpp", "Office", "")
            .is_err(),
        "a name taken is refused"
    );
    assert_eq!(state(), before, "the clash wrote no file");

    // 2. The bff acting for a member (`As` form) creates the same kinds.
    let (bff_server, bff) = connect(&c, &Caller(BFF_SID.into()));
    let bound = bff.acting_for("alice");
    let desk = bound
        .create_server_profile_named("llama.cpp", "Desk srv", "")
        .expect("the server profile, for alice");
    let desk_box = bound
        .create_instance_profile_named("Desk box", "default", "")
        .expect("the instance profile, for alice");
    let desk_model = bound
        .create_model_profile_named(
            "Desk-Model",
            "",
            &[("model".into(), "/models/Desk.gguf".into())],
        )
        .expect("the model profile, for alice");
    let rows = names(&bound);
    assert!(rows.contains(&row("server", &desk, "Desk srv")), "{rows:?}");
    assert!(
        rows.contains(&row("instance", &desk_box, "Desk box")),
        "{rows:?}"
    );
    assert!(
        rows.contains(&row("model", &desk_model, "Desk-Model")),
        "{rows:?}"
    );
    drop(bound);
    hang_up(bff_server, bff);

    // 3. A refused caller, plain or acting, creates nothing.
    let before = state();
    let denied = core(false, &[]);
    let (denied_server, refused) = connect(&denied, &Caller(N4_OTHER_SID.into()));
    assert_eq!(
        refused.create_server_profile_named("llama.cpp", "Nope", ""),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        refused.create_instance_profile_named("Nope", "default", ""),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        refused.create_model_profile_named(
            "Nope",
            "",
            &[("model".into(), "/models/N.gguf".into())]
        ),
        Err(ClientError::NotAuthorized)
    );
    hang_up(denied_server, refused);
    let (denied_bff_server, denied_bff) = connect(&denied, &Caller(BFF_SID.into()));
    assert_eq!(
        denied_bff
            .acting_for("mallory")
            .create_server_profile_named("llama.cpp", "Nope", ""),
        Err(ClientError::NotAuthorized),
        "a principal the manager refuses creates nothing"
    );
    hang_up(denied_bff_server, denied_bff);
    assert_eq!(state(), before, "the refused calls wrote no file");

    // 4. A principal who is no current member of `pai` is refused by each verb;
    // alice, struck from the admins after her calls above, is refused too.
    let (bob_server, bob_bff) = connect(&c, &Caller(BFF_SID.into()));
    let bob = bob_bff.acting_for("bob");
    assert_eq!(
        bob.create_server_profile_named("llama.cpp", "Bob", ""),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        bob.create_instance_profile_named("Bob box", "default", ""),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        bob.create_model_profile_named("Bob", "", &[("model".into(), "/models/B.gguf".into())]),
        Err(ClientError::NotAuthorized)
    );
    drop(bob);
    hang_up(bob_server, bob_bff);
    admins.lock().unwrap().remove("alice");
    let (gone_server, gone_bff) = connect(&c, &Caller(BFF_SID.into()));
    let gone = gone_bff.acting_for("alice");
    assert_eq!(
        gone.create_server_profile_named("llama.cpp", "Gone", ""),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        gone.create_instance_profile_named("Gone box", "default", ""),
        Err(ClientError::NotAuthorized)
    );
    assert_eq!(
        gone.create_model_profile_named("Gone", "", &[("model".into(), "/models/G.gguf".into())]),
        Err(ClientError::NotAuthorized)
    );
    drop(gone);
    hang_up(gone_server, gone_bff);
    hang_up(server, client);
    assert_eq!(
        state(),
        before,
        "the principals outside pai created nothing"
    );
}

/// MT1b (pipe client): `SetModelProfileTags` and its `As` form through
/// pai-core's pipe client and the real pipe server: the same answers as the
/// D-Bus client, a refused list and an unknown id writing nothing.
pub(crate) fn mt1_tags_pipe_client_e2e() {
    const BFF_SID: &str = ":1.9";
    const OTHER_SID: &str = ":1.42";

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join("models.ini"), "[Qwen]\nmodel = /m/qwen.gguf\n").expect("pool");
    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).bff(&Caller(BFF_SID.into())),
            FakeResolver::lan(),
        )
        .with_group(crate::manager::service::fakes::FakeGroup::new())
        .with_passwords(crate::manager::service::fakes::FakePasswords::new()),
    );
    let record = || std::fs::read_to_string(sys.join("model-tags.ini")).ok();

    let (_server, client) = connect(&c, &Caller(OTHER_SID.into()));
    client
        .set_model_profile_tags("Qwen", &["gpu".to_string()])
        .expect("a plain caller's tags of a model profile");
    assert_eq!(
        record().as_deref(),
        Some("[Qwen]\nTags = gpu\n"),
        "MT1b pipe client: the record holds the section under the pool's spelling"
    );
    assert_eq!(
        client.set_model_profile_tags("gone", &["x".to_string()]),
        Err(ClientError::Invalid(Refusal {
            key: "no-model-profile-named",
            values: vec!["gone".to_string()],
        })),
        "MT1b pipe client: an id in neither pool file"
    );

    let (_bff_server, bff) = connect(&c, &Caller(BFF_SID.into()));
    let bound = bff.acting_for("alice");
    bound
        .set_model_profile_tags("Qwen", &["cpu".to_string()])
        .expect("the bff acting for a member writes the tags");
    assert_eq!(
        record().as_deref(),
        Some("[Qwen]\nTags = cpu\n"),
        "MT1b pipe client: the acting form writes the same record"
    );
    drop(bound);
}

/// GW2b: the pipe client's key verbs as the bff (acting for alice): create
/// answers the key text, the list names the row, delete removes it. Isolated:
/// the verbs write the record under the data root.
pub(crate) fn gw2b_the_pipe_client_round_trips_the_keys() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let (c, _) = auth_core(crate::manager::service::fakes::FakePasswords::new());
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    let acting = client.acting_for("alice");
    let key = acting.create_api_key("laptop").expect("a key");
    let text = key.as_str().to_string();
    assert!(text.starts_with("pai_") && text.len() == 77, "{text}");
    let rows = acting.list_api_keys().expect("rows");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].name, "laptop");
    assert_eq!(rows[0].created_by, "alice");
    let id = rows[0].id.clone();
    assert!(text.starts_with(&format!("pai_{id}_")), "{text}");
    assert_eq!(acting.delete_api_key(&id), Ok(()));
    assert_eq!(acting.list_api_keys(), Ok(vec![]));
    drop(acting);
    hang_up(server, client);
}

/// GW2b: the pipe client's delete of an id no key holds is the refusal
/// `api-key-unknown`, decoded. Isolated, as the round trip.
pub(crate) fn gw2b_the_pipe_client_refuses_an_unknown_key_id_as_its_refusal() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let (c, _) = auth_core(crate::manager::service::fakes::FakePasswords::new());
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    let acting = client.acting_for("alice");
    assert_eq!(
        acting.delete_api_key("0a1b2c3d"),
        Err(ClientError::Invalid(Refusal {
            key: "api-key-unknown",
            values: Vec::new(),
        }))
    );
    drop(acting);
    hang_up(server, client);
}

/// NS4: the pipe client writes `gateway.listen` through `SetNodeSetting` (the
/// file's one line changes), and a value that is no address comes back decoded
/// as its `Invalid` refusal, the key and its value, with the file untouched.
pub(crate) fn ns4_the_pipe_client_writes_a_node_setting_and_decodes_its_refusal() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let gateway = crate::paths::system_config_dir().join("gateway.ini");
    let seeded = "[Gateway]\nListen = 127.0.0.1:23600\n";
    std::fs::write(&gateway, seeded).expect("seed gateway.ini");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind a loopback port")
        .local_addr()
        .expect("local addr")
        .port();
    let c = core(true, &[]);
    let (server, client) = connect(&c, &Caller(":1.42".into()));
    assert_eq!(
        client.set_node_setting(
            "gateway.listen",
            &format!("127.0.0.1:{port}"),
            "127.0.0.1:23600"
        ),
        Ok(()),
        "NS4: the pipe client's write answers ok"
    );
    assert_eq!(
        std::fs::read_to_string(&gateway).expect("read gateway.ini"),
        format!("[Gateway]\nListen = 127.0.0.1:{port}\n"),
        "NS4: the one line is written"
    );
    assert_eq!(
        client.set_node_setting("gateway.listen", "localhost:23605", "127.0.0.1:23600"),
        Err(ClientError::Invalid(Refusal {
            key: "node-listen-invalid",
            values: vec!["localhost:23605".into()],
        })),
        "NS4: a host name is decoded as its refusal"
    );
    hang_up(server, client);
}

/// NS4b: an acting client writes `gateway.listen` as the bff vouching for a `pai`
/// member (`SetNodeSettingAs`): the one line changes. The same call for a name
/// outside `pai` is `NotAuthorized` and the file is untouched.
pub(crate) fn ns4b_the_pipe_client_as_form_writes_for_a_member_and_refuses_a_non_member() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let gateway = crate::paths::system_config_dir().join("gateway.ini");
    let seeded = "[Gateway]\nListen = 127.0.0.1:23600\n";
    std::fs::write(&gateway, seeded).expect("seed gateway.ini");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind a loopback port")
        .local_addr()
        .expect("local addr")
        .port();
    // Polkit refuses the bff's own call, so a plain `SetNodeSetting` would be
    // refused for the member too: only the `As` form can write.
    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(false).bff(&Caller(BFF_SID.into())),
            FakeResolver::lan(),
        )
        .with_group(crate::manager::service::fakes::FakeGroup::new())
        .with_passwords(crate::manager::service::fakes::FakePasswords::new()),
    );
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    let value = format!("127.0.0.1:{port}");
    let member = client.acting_for("alice");
    assert_eq!(
        member.set_node_setting("gateway.listen", &value, "127.0.0.1:23600"),
        Ok(()),
        "NS4b: the bff's write for a member answers ok"
    );
    drop(member);
    assert_eq!(
        std::fs::read_to_string(&gateway).expect("read gateway.ini"),
        format!("[Gateway]\nListen = 127.0.0.1:{port}\n"),
        "NS4b: the one line is written"
    );
    let outsider = client.acting_for("bob");
    assert_eq!(
        outsider.set_node_setting("gateway.listen", "127.0.0.1:23605", &value),
        Err(ClientError::NotAuthorized),
        "NS4b: a name outside pai is NotAuthorized"
    );
    drop(outsider);
    assert_eq!(
        std::fs::read_to_string(&gateway).expect("read gateway.ini"),
        format!("[Gateway]\nListen = 127.0.0.1:{port}\n"),
        "NS4b: the refused write leaves the file as it was"
    );
    hang_up(server, client);
}

/// GQ2c: over the pipe a client reads the `gateway` row, saves `gateway` with the
/// row's revision (plain, then as the bff for a member), reads the new row, and
/// the stale revision is `Changed` with the file untouched. No `gateway.ini`
/// reads no row.
pub(crate) fn gq2c_the_pipe_client_reads_the_row_and_saves_with_its_revision() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).bff(&Caller(BFF_SID.into())),
            FakeResolver::lan(),
        )
        .with_group(crate::manager::service::fakes::FakeGroup::new())
        .with_passwords(crate::manager::service::fakes::FakePasswords::new()),
    );
    let (server, client) = connect(&c, &Caller(BFF_SID.into()));
    assert_eq!(
        client.node_settings().expect("reads").gateway_row,
        None,
        "GQ2c: no gateway.ini, no row"
    );
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let gateway = crate::paths::system_config_dir().join("gateway.ini");
    std::fs::write(
        &gateway,
        "[Gateway]\nBind = localhost\nPort = 23600\nInFlight = 16\n",
    )
    .expect("seed gateway.ini");
    let row = client
        .node_settings()
        .expect("reads")
        .gateway_row
        .expect("GQ2c: the row crosses the pipe");
    assert_eq!(row.in_flight.value.as_deref(), Some("16"));
    assert_eq!(row.queue_length.effective, 256);
    let member = client.acting_for("alice");
    assert_eq!(
        member.set_node_setting("gateway", r#"{"inFlight": 8}"#, &row.revision),
        Ok(()),
        "GQ2c: the row's revision is the one the save judges"
    );
    drop(member);
    let after = client
        .node_settings()
        .expect("reads")
        .gateway_row
        .expect("the row");
    assert_eq!(after.in_flight.value.as_deref(), Some("8"));
    assert_ne!(after.revision, row.revision, "GQ2c: the save moved it");
    let written = std::fs::read_to_string(&gateway).expect("read");
    let stale = client.acting_for("alice");
    assert_eq!(
        stale.set_node_setting("gateway", r#"{"inFlight": 4}"#, &row.revision),
        Err(ClientError::Changed),
        "GQ2c: a stale revision is Changed"
    );
    drop(stale);
    assert_eq!(std::fs::read_to_string(&gateway).expect("read"), written);
    hang_up(server, client);
}

/// S17b: over the pipe the client's copy lands the whole entry and answers
/// the affected answer, a source the pool does not hold is the keyed refusal
/// and writes nothing, and the `As` form rides the bff's account: a member's
/// copy lands, a name outside `pai` is NotAuthorized.
pub(crate) fn s17b_the_pipe_client_round_trips_the_model_copy() {
    use crate::manager::service::fakes::FakePasswords;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    const POOL: &str = "[gpu]\nServerProfile = srv1\n\n[src]\nServerProfile = srcsrv\n\n[src/f6e5d4c3]\nsame-as = f6e5d4c3\nn-gpu-layers = 20\ndevice = ROCm1\n";
    std::fs::write(sys.join("instance-profiles.ini"), POOL).expect("pool");
    std::fs::write(
        sys.join("server@srv1.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8699\nDevices = ROCm0,ROCm1\n",
    )
    .expect("server@srv1.ini");
    std::fs::write(
        sys.join("server@srcsrv.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8700\n",
    )
    .expect("server@srcsrv.ini");
    std::fs::write(
        sys.join("models.ini"),
        real_model_files(
            dir.path(),
            "[b2c3d4e5]\nmodel = /models/b2c3d4e5.gguf\n\n[a1b2c3d4]\nmodel = /models/a1b2c3d4.gguf\n",
        ),
    )
    .expect("models.ini");
    let pool = || std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool");
    let refused = |key: &'static str, values: &[&str]| -> ClientError {
        ClientError::Invalid(Refusal {
            key,
            values: values.iter().map(|v| v.to_string()).collect(),
        })
    };

    // ── The plain form: the entry, the answer, the refusal ───────────────
    {
        let c = core(true, &[]);
        let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
        let (server, client) = connect(&c, &alice);
        assert_eq!(
            client
                .add_instance_profile_shadow("gpu", "b2c3d4e5", "b2c3d4e5", "src", "f6e5d4c3")
                .map(|(_, affected)| affected),
            Ok(pai_core::client::Affected::default()),
            "the copy lands and answers the affected answer of a node with no \
             instance running the profile"
        );
        assert_eq!(
            pai_core::ini::section_keys(
                &pool(),
                &format!("gpu/{}", shadow_id(&pool(), "gpu", "b2c3d4e5"))
            )
            .into_iter()
            .filter(|(k, _)| k != "same-as" && k != "display-name")
            .collect::<Vec<_>>(),
            vec![
                ("n-gpu-layers".to_string(), "20".to_string()),
                ("device".to_string(), "ROCm1".to_string()),
            ],
            "the entry holds the source's keys in the source's order: {}",
            pool()
        );
        let before = pool();
        assert_eq!(
            client
                .add_instance_profile_shadow("gpu", "a1b2c3d4", "a1b2c3d4", "src", "ghost")
                .map(|(_, affected)| affected),
            Err(refused("no-instance-profile-model", &["src", "ghost"])),
            "a source model the source profile does not list, decoded as the \
             keyed refusal"
        );
        assert_eq!(pool(), before, "the refused copy wrote the pool");
        hang_up(server, client);
    }

    // ── The `As` form, on the bff's account ──────────────────────────────
    {
        let (c, _checked) = auth_core(FakePasswords::new());
        let (server, client) = connect(&c, &Caller(BFF_SID.into()));
        let member = client.acting_for("alice");
        assert_eq!(
            member
                .add_instance_profile_shadow("gpu", "a1b2c3d4", "a1b2c3d4", "src", "f6e5d4c3")
                .map(|(_, affected)| affected),
            Ok(pai_core::client::Affected::default()),
            "the member's copy, vouched for by the bff"
        );
        drop(member);
        let outsider = client.acting_for("bob");
        assert_eq!(
            outsider
                .add_instance_profile_shadow("gpu", "b2c3d4e5", "b2c3d4e5", "src", "f6e5d4c3")
                .map(|(_, affected)| affected),
            Err(ClientError::NotAuthorized),
            "a name outside pai is NotAuthorized"
        );
        drop(outsider);
        hang_up(server, client);
    }
}

/// S20b-2: over the pipe the client's carrying copy lands only the entries the
/// carry list names, in the source's order, and answers the unit: the carry
/// list crosses the wire and the copy's result comes back.
pub(crate) fn s20b2_the_pipe_client_round_trips_the_carrying_copy() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    const POOL: &str = "[lab]\nServerProfile = lab\n\n[lab/alpha]\nsame-as = alpha\ndevice = cuda0\n\n[lab/gamma]\nsame-as = gamma\ngpu_split = \"0/1,1/2\"\n";
    std::fs::write(sys.join("instance-profiles.ini"), POOL).expect("pool");
    let pool = || std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool");
    let section =
        |text: &str, id: &str| pai_core::ini::text::section_text(text, id).unwrap_or_default();
    let body_of = |text: &str, id: &str| -> String {
        section(text, id)
            .split_once('\n')
            .map(|(_, rest)| rest.trim_end_matches(['\r', '\n']).to_string())
            .unwrap_or_default()
    };
    let ids_of = |text: &str| -> Vec<String> {
        pai_core::ini::parse_sections(text)
            .into_iter()
            .map(|s| s.id)
            .collect()
    };

    let c = core(true, &[]);
    let caller = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &caller);
    assert_eq!(
        client.copy_instance_profile_carrying("lab", "team", &["gamma"]),
        Ok(()),
        "the carrying copy lands and answers the unit of a copy that renders nothing"
    );
    let p = pool();
    assert!(
        p.starts_with(POOL),
        "the source's bytes keep their place: {p}"
    );
    // STEP 31 (e): the carried entry is a Shadow under the id the copy drew.
    let team_gamma = format!("team/{}", shadow_id(&p, "team", "gamma"));
    assert_eq!(
        ids_of(&p),
        vec!["lab", "lab/alpha", "lab/gamma", "team", team_gamma.as_str()],
        "the carried entry alone appends, after the profile's own section: {p}"
    );
    assert_eq!(
        body_of(&p, "team"),
        body_of(POOL, "lab"),
        "the section crosses as the source's, keys included"
    );
    assert_eq!(
        body_of(&p, &team_gamma),
        body_of(POOL, "lab/gamma"),
        "the carried entry crosses with its keys"
    );
    hang_up(server, client);
}

/// S20b-2 (DEFECT 2): over the pipe the client's named carrying create lands
/// the drawn id: the carried entries in the source's order, the new name taken
/// and the source's dropped, the source untouched.
pub(crate) fn s20b2_the_pipe_client_round_trips_the_named_carrying_create() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    const POOL: &str = "[lab]\nServerProfile = lab\nName = Source\n\n[lab/alpha]\nsame-as = alpha\ndevice = cuda0\n\n[lab/gamma]\nsame-as = gamma\ngpu_split = \"0/1,1/2\"\n";
    std::fs::write(sys.join("instance-profiles.ini"), POOL).expect("pool");
    let pool = || std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool");
    let ids_of = |text: &str| -> Vec<String> {
        pai_core::ini::parse_sections(text)
            .into_iter()
            .map(|s| s.id)
            .collect()
    };
    let body_of = |text: &str, id: &str| -> String {
        pai_core::ini::text::section_text(text, id)
            .unwrap_or_default()
            .split_once('\n')
            .map(|(_, rest)| rest.trim_end_matches(['\r', '\n']).to_string())
            .unwrap_or_default()
    };

    let c = core(true, &[]);
    let caller = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &caller);
    // The list names the carried entries against the source's order.
    let answer =
        client.create_instance_profile_named_carrying("Carried", "lab", "lab", &["gamma", "alpha"]);
    let drawn = answer.expect("S20b-2: the named carrying create lands");
    assert!(
        drawn.len() == 8
            && drawn
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "S20b-2: the reply is the drawn id: {drawn}"
    );
    let p = pool();
    assert!(
        p.starts_with(POOL),
        "S20b-2: the source's bytes keep their place: {p}"
    );
    let ids = ids_of(&p);
    let alpha_section = format!("{drawn}/{}", shadow_id(&p, &drawn, "alpha"));
    let gamma_section = format!("{drawn}/{}", shadow_id(&p, &drawn, "gamma"));
    let alpha = ids.iter().position(|id| id == &alpha_section);
    let gamma = ids.iter().position(|id| id == &gamma_section);
    assert!(
        matches!((alpha, gamma), (Some(a), Some(g)) if a < g),
        "S20b-2: the carried entries render in the source's order, not the list's: {ids:?}"
    );
    let names = pai_core::ini::section_keys(&p, &drawn);
    assert!(
        names.contains(&("Name".to_string(), "Carried".to_string())),
        "S20b-2: the copy carries the new name: {names:?}"
    );
    assert!(
        !names.contains(&("Name".to_string(), "Source".to_string())),
        "S20b-2: the source's name is dropped: {names:?}"
    );
    assert_eq!(
        body_of(&p, &gamma_section),
        body_of(POOL, "lab/gamma"),
        "S20b-2: the carried entry crosses with its keys"
    );
    hang_up(server, client);
}

/// The id of the Shadow of `model` in `profile` of the pool text: the add draws
/// it (STEP 31).
fn shadow_id(pool: &str, profile: &str, model: &str) -> String {
    pai_core::instance_profiles::shadows_of(pool, model)
        .into_iter()
        .find(|(p, _)| p == profile)
        .map(|(_, id)| id)
        .expect("a Shadow of the model in the profile")
}

/// S7m3.12 (`ARCHITECTURE.md`, "Strata as the second engine", (8) decision 3): a `strata/models.ini`
/// save over the stream lands in Strata's pool. The data root is redirected, so this runs as an
/// isolated phase (`src/tests/mod.rs`).
pub(crate) fn manager_pipe_client_s7m3_strata_write_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let strata = crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata);
    std::fs::create_dir_all(&strata).expect("Strata's folder");
    let pool = "[swift]\ndisplay-name = Swift\ntemperature = 0.7\n";
    std::fs::write(strata.join("models.ini"), pool).expect("Strata's pool");
    let warmer = pool.replace("0.7", "0.9");
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let c = core(true, &[]);
    let (server, client) = connect(&c, &alice);
    assert_eq!(
        client.write_file("strata/models.ini", &warmer, false),
        Ok(()),
        "S7m3.12: a pool save of a `strata/` name over the stream lands"
    );
    assert_eq!(
        std::fs::read_to_string(strata.join("models.ini")).expect("Strata's pool"),
        warmer,
        "S7m3.12: the save is in Strata's pool"
    );
    hang_up(server, client);
}

/// pai-core's stream client, S7m4: the engine create on the frame. A plain caller's create of a
/// Strata profile lands in Strata's pool; the bff acting for a member does the same through the
/// `As` form; an engine this node does not serve is refused `unknown-engine`.
pub(crate) fn manager_pipe_client_s7m4_engine_create_e2e() {
    use crate::manager::service::fakes::{FakeGroup, FakePasswords};

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let strata = crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata);
    std::fs::create_dir_all(&strata).expect("Strata's folder");
    std::fs::write(strata.join("models.ini"), "[swift]\ndisplay-name = Swift\n").expect("pool");
    let versions = pai_core::bff_cfg::versions_dir_of(pai_core::engine::Engine::Strata)
        .expect("a version folder");
    std::fs::create_dir_all(&versions).expect("version folder");
    std::fs::write(versions.join("strata"), "0.2.31\n").expect("version file");
    let pool = || std::fs::read_to_string(strata.join("models.ini")).expect("Strata's pool");

    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).bff(&Caller(BFF_SID.into())),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new()),
    );

    let (server, client) = connect(&c, &Caller(N4_OTHER_SID.into()));
    let plain = client
        .create_model_profile_in_engine("strata", "Fast", "", &[])
        .expect("S7m4: the Strata create lands");
    assert!(
        pool().contains(&format!("[{plain}]")),
        "S7m4: the plain caller's profile is in Strata's pool"
    );
    let refused = client.create_model_profile_in_engine("vllm", "Fast", "", &[]);
    assert!(
        matches!(&refused, Err(ClientError::Invalid(r)) if r.key == "unknown-engine"),
        "S7m4: an engine not served is refused, got {refused:?}"
    );
    hang_up(server, client);

    let (bff_server, bff) = connect(&c, &Caller(BFF_SID.into()));
    let bound = bff.acting_for("alice");
    let desk = bound
        .create_model_profile_in_engine("strata", "Desk", "", &[])
        .expect("S7m4: the bff's create for alice lands");
    assert!(
        pool().contains(&format!("[{desk}]")) && desk != plain,
        "S7m4: the acting create is a new Strata profile"
    );
    drop(bound);
    hang_up(bff_server, bff);
}

/// NB5: a migrated tree under the redirected data root: the record names `1111111a` (llama.cpp)
/// `Alpha`; Strata holds a form of it that an instance profile of Strata holds a Shadow of.
pub(crate) fn nb5_migrated_tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let strata = crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata);
    for d in [
        crate::paths::engine_config_dir(),
        strata.clone(),
        crate::paths::system_config_dir(),
    ] {
        std::fs::create_dir_all(d).expect("folder");
    }
    let write = |p: std::path::PathBuf, t: &str| std::fs::write(p, t).expect("file");
    write(
        crate::paths::engine_config_dir().join("models.ini"),
        "[1111111a]\nmodel = /m/a.gguf\n",
    );
    write(strata.join("models.ini"), "[1111111a]\nnative = /m/a\n");
    write(
        strata.join("instance-profiles.ini"),
        "[q]\nServerProfile = s\n[q/1111111a]\nsame-as = 1111111a\n",
    );
    write(
        crate::paths::model_profiles_ini(),
        "[1111111a]\ndisplay-name = Alpha\ntemperature = 0.3\n",
    );
    dir
}

/// NB5 (h): the two new verbs over one transport: a stale revision is `Changed`, a Shadowed form
/// is refused, and the save with the current revision lands.
pub(crate) fn nb5_the_new_verbs_over(client: &dyn ManagerClient) {
    let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
    assert!(
        matches!(
            client.remove_model_profile_form("1111111a", "strata"),
            Err(ClientError::Invalid(r)) if r.key == "model-profile-assigned"
        ),
        "RemoveModelProfileForm on a Shadowed form"
    );
    assert_eq!(
        client
            .update_model_profile(
                "1111111a",
                "llama.cpp",
                &[pair("temperature", "0.5")],
                &[pair("model", "/m/a.gguf")],
                "[1111111a]\nmodel = /m/old.gguf\n",
            )
            .map(|_| ()),
        Err(ClientError::Changed),
        "UpdateModelProfile with a stale revision"
    );
    let revision = pai_core::ini::text::section_text(
        &pai_core::model_pool::view(
            pai_core::engine::Engine::LlamaCpp,
            &std::fs::read_to_string(crate::paths::model_profiles_ini()).expect("record"),
            &std::fs::read_to_string(crate::paths::engine_config_dir().join("models.ini"))
                .expect("pool"),
        ),
        "1111111a",
    )
    .expect("the profile");
    client
        .update_model_profile(
            "1111111a",
            "llama.cpp",
            &[pair("temperature", "0.5")],
            &[pair("model", "/m/a.gguf")],
            &revision,
        )
        .expect("UpdateModelProfile with the current revision");
    assert!(
        std::fs::read_to_string(crate::paths::model_profiles_ini())
            .expect("record")
            .contains("temperature = 0.5"),
        "the record was written"
    );
}

/// NB5 (h), over the stream.
pub(crate) fn nb5_pipe_the_new_verbs_e2e() {
    let _dir = nb5_migrated_tree();
    let c = core(true, &[]);
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &alice);
    nb5_the_new_verbs_over(&client);
    hang_up(server, client);
}

/// NB5: the pipe's `UpdateModelProfile` carries `values` and `form` as arrays of `[key, value]`
/// pairs, so the form is written in the order sent (a JSON object has none to keep).
pub(crate) fn nb5_q_the_pipe_update_keeps_the_sent_form_order_e2e() {
    let _dir = nb5_migrated_tree();
    let pool = crate::paths::engine_config_dir().join("models.ini");
    let record = std::fs::read_to_string(crate::paths::model_profiles_ini()).expect("record");
    let revision = pai_core::ini::text::section_text(
        &pai_core::model_pool::view(
            pai_core::engine::Engine::LlamaCpp,
            &record,
            &std::fs::read_to_string(&pool).expect("pool"),
        ),
        "1111111a",
    )
    .expect("the profile");
    let c = core(true, &[]);
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    ask_raw(
        &c,
        &alice,
        serde_json::json!({
            "method": "UpdateModelProfile",
            "profile": "1111111a",
            "engine": "llama.cpp",
            "values": [["top-k", "20"], ["temperature", "0.5"]],
            "form": [["model", "/m/a.gguf"], ["chat-template", "chatml"], ["alias", "a"]],
            "revision": revision,
        }),
    );
    assert_eq!(
        std::fs::read_to_string(&pool).expect("pool"),
        "[1111111a]\nmodel = /m/a.gguf\nchat-template = chatml\nalias = a\n",
        "the form in the order sent"
    );
}

/// NB6 (e): `ModelInfo` of one form over one transport: each form of `1111111a` names a file
/// that is missing (so both answer `model-info-missing`), an engine with no form is refused.
pub(crate) fn nb6_model_info_over(client: &dyn ManagerClient) {
    let reason = |engine: &str| {
        client
            .model_info_of("1111111a", engine)
            .expect("an answer")
            .reason
            .map(|r| r.key)
    };
    assert_eq!(reason("strata").as_deref(), Some("model-info-missing"));
    assert_eq!(reason("llama.cpp").as_deref(), Some("model-info-missing"));
    assert!(matches!(
        client.model_info_of("1111111z", "strata"),
        Err(ClientError::Invalid(r)) if r.key == "no-model-profile-named"
    ));
}

/// NB6 (e), over the stream.
pub(crate) fn nb6_pipe_model_info_takes_an_engine_e2e() {
    let _dir = nb5_migrated_tree();
    let c = core(true, &[]);
    let alice = Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into());
    let (server, client) = connect(&c, &alice);
    nb6_model_info_over(&client);
    hang_up(server, client);
}

/// GW6a: the two verbs over the stream, plain and `As` for a member; a
/// non-member vouched for is refused.
pub(crate) fn gw6a_the_pipe_client_sets_group_and_gateway_start() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let record = sys.join("instances.ini");
    let seeded = "[default]\nServerProfile = default\n";
    std::fs::write(&record, seeded).expect("record");
    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).bff(&Caller(":1.9".into())),
            FakeResolver::lan(),
        )
        .with_group(crate::manager::service::fakes::FakeGroup::new())
        .with_passwords(crate::manager::service::fakes::FakePasswords::new()),
    );
    {
        let (server, client) = connect(&c, &Caller("S-1-5-21-1".into()));
        let text = || std::fs::read_to_string(&record).expect("record");
        assert_eq!(client.set_instance_group("default", "llms"), Ok(()));
        assert_eq!(client.set_instance_gateway_start("default", true), Ok(()));
        assert_eq!(
            text(),
            format!("{seeded}ExclusiveGroup = llms\nGatewayStart = true\n")
        );
        hang_up(server, client);
    }
    let (server, bff) = connect(&c, &Caller(":1.9".into()));
    {
        let alice = bff.acting_for("alice");
        assert_eq!(alice.set_instance_group("default", ""), Ok(()));
        assert_eq!(alice.set_instance_gateway_start("default", false), Ok(()));
        assert_eq!(std::fs::read_to_string(&record).expect("record"), seeded);
        let bob = bff.acting_for("bob");
        assert_eq!(
            bob.set_instance_group("default", "llms"),
            Err(ClientError::NotAuthorized)
        );
        assert_eq!(
            bob.set_instance_gateway_start("default", true),
            Err(ClientError::NotAuthorized)
        );
    }
    hang_up(server, bff);
}
