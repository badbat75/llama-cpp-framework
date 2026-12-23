/// E2E phase for the D-Bus interface, for one of this crate's isolated phase
/// tests to call (`src/tests/mod.rs`): it runs in a child process of its own
/// (`pai_core::isolated::isolated`), where it sets the process-wide
/// `PRIVATE_AI_DATA_ROOT` redirect.
/// The interface is served over a peer-to-peer connection on a Unix socket
/// pair inside the test, never a bus; the seams are the core's fakes. A
/// client given a unique name stamps it as the sender of its calls, as the
/// bus daemon would; one without has none.
#[cfg(test)]
pub(crate) fn manager_dbus_e2e() {
    use super::super::service::fakes::{Call, FakeAuthority, FakeResolver, FakeService};
    use super::super::service::real_model_files;
    use super::super::service::Action;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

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
    // An instance is a section of the record, not a file: the fixture hands
    // the manager the `instances.ini` it reads. lan-2 starts as a section with
    // no `server@lan-2.ini`, the instance the accepted write below gives its
    // file.
    let record = "[default]\nServerProfile = default\n\n[broken]\nServerProfile = broken\n\n[lan-2]\nServerProfile = lan-2\n";
    std::fs::write(sys.join("server@default.ini"), default_ini).expect("write default");
    std::fs::write(sys.join("server@broken.ini"), broken_ini).expect("write broken");
    std::fs::write(sys.join("models.ini"), &model_profiles).expect("write presets");
    std::fs::write(sys.join("instances.ini"), record).expect("write instances");
    // A start loads the instance's render and refuses one with nothing to run;
    // these pins are about the transport, so each instance gets a render.
    for id in ["default", "broken", "lan-2"] {
        std::fs::write(
            sys.join(format!("models@{id}.ini")),
            "[seed]\nmodel = /models/seed.gguf\n",
        )
        .expect("render");
    }

    // Serve `core` on one end of a socket pair, the server built on its own
    // thread (both ends handshake at once); the client on the other end,
    // stamping `sender` when given. Every call has a deadline: a stub that
    // panics in the server must fail the test, not hang it.
    let connect = |core: &Arc<Core>, sender: Option<&str>| -> (Connection, Connection) {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let iface = ManagerInterface::new(core.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let client = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        // The bus would stamp the sender; on a p2p client it is set by hand.
        if let Some(name) = sender {
            client.inner().set_unique_name(name).expect("unique name");
        }
        (server.join().expect("server thread"), client)
    };
    let core_in = |state: UnitState, authority: bool, failing: &[&str]| -> Arc<Core> {
        let mut service = FakeService::new();
        service.state = state;
        service.failing = failing.iter().map(|s| s.to_string()).collect();
        Arc::new(
            Manager::new(service, FakeAuthority::new(authority), FakeResolver::lan())
                .with_group(crate::manager::service::fakes::FakeGroup::new()),
        )
    };
    let core = |authority: bool, failing: &[&str]| core_in(UnitState::Active, authority, failing);
    // A method call: Ok(reply), or Err((error name, message)).
    fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<zbus::Message, (String, String)>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                zbus::Error::FDO(e) => {
                    use zbus::DBusError;
                    (
                        e.name().to_string(),
                        e.description().unwrap_or_default().to_string(),
                    )
                }
                other => panic!("{method}: not a method error reply: {other:?}"),
            })
    }
    fn body<T: for<'de> zbus::zvariant::DynamicDeserialize<'de>>(m: &zbus::Message) -> T {
        m.body().deserialize().expect("reply body")
    }
    let err_name = |kind: &str| format!("org.privateai.Manager1.Error.{kind}");
    let calls = |c: &Arc<Core>| c.service().calls.lock().unwrap().clone();
    let asked = |c: &Arc<Core>| c.authority().asked.lock().unwrap().clone();
    let alice = Caller(":1.42".into());

    // ── No sender: every change refused before polkit is even asked ──────
    {
        let c = core(true, &[]);
        let (_server, client) = connect(&c, None);
        for (method, id) in [
            ("Start", "default"),
            ("Stop", "default"),
            ("Restart", "default"),
        ] {
            let e = call(&client, method, &(id,)).expect_err(method);
            assert_eq!(e.0, err_name("NotAuthorized"), "{method} without a sender");
        }
        let e = call(
            &client,
            "WriteFile",
            &("models.ini", "[x]\nmodel = /m/x.gguf\n", false),
        )
        .expect_err("WriteFile");
        assert_eq!(e.0, err_name("NotAuthorized"), "WriteFile without a sender");
        assert_eq!(
            std::fs::read_to_string(sys.join("models.ini")).unwrap(),
            model_profiles,
            "a refused write leaves the file"
        );
        let e = call(&client, "SetInstanceLabel", &("default", "Coding box"))
            .expect_err("SetInstanceLabel");
        assert_eq!(
            e.0,
            err_name("NotAuthorized"),
            "SetInstanceLabel without a sender"
        );
        let e = call(&client, "SetInstanceProfileServer", &("gpu", "alt"))
            .expect_err("SetInstanceProfileServer");
        assert_eq!(
            e.0,
            err_name("NotAuthorized"),
            "SetInstanceProfileServer without a sender"
        );
        assert!(
            !sys.join("assignments.ini").exists(),
            "an assignment refused with no identity writes nothing"
        );
        assert_eq!(calls(&c), vec![], "nothing reached the service manager");
        assert_eq!(asked(&c), vec![], "a call with no sender asks nobody");

        // Reads need no caller.
        let r = call(&client, "ListInstances", &()).expect("ListInstances");
        assert_eq!(
            body::<Vec<String>>(&r),
            vec!["broken", "default", "lan-2"],
            "the sections of instances.ini are the instances: lan-2 has no profile file of its own"
        );
        let r = call(&client, "Status", &("default",)).expect("Status");
        assert_eq!(body::<String>(&r), "active");
        let r = call(&client, "ReadFile", &("models.ini",)).expect("ReadFile");
        assert_eq!(
            body::<(bool, String, bool)>(&r),
            (true, model_profiles.to_string(), false)
        );
        assert_eq!(calls(&c), vec![Call::Status("default".into())]);

        // Start at boot: the read needs no caller, the change one.
        let e = call(&client, "SetBootEnabled", &("default", true)).expect_err("SetBootEnabled");
        assert_eq!(
            e.0,
            err_name("NotAuthorized"),
            "SetBootEnabled without a sender"
        );
        let r = call(&client, "BootEnabled", &("default",)).expect("BootEnabled");
        assert!(!body::<bool>(&r), "a new instance starts disabled");
        assert_eq!(
            calls(&c),
            vec![
                Call::Status("default".into()),
                Call::BootEnabled("default".into())
            ]
        );
        assert_eq!(asked(&c), vec![], "a call with no sender asks nobody");
    }

    // SSP-D-PRE-1 BEGIN
    // ── A caller polkit refuses: asked with its bus name, nothing done ───
    {
        let c = core(false, &[]);
        let record = std::fs::read_to_string(sys.join("instances.ini")).expect("record");
        let (_server, client) = connect(&c, Some(":1.42"));
        let e = call(&client, "Start", &("default",)).expect_err("Start");
        assert_eq!(e.0, err_name("NotAuthorized"));
        let e = call(&client, "WriteFile", &("models.ini", "", false)).expect_err("WriteFile");
        assert_eq!(e.0, err_name("NotAuthorized"));
        let e = call(&client, "SetBootEnabled", &("default", true)).expect_err("SetBootEnabled");
        assert_eq!(e.0, err_name("NotAuthorized"));
        let e = call(&client, "SetInstanceLabel", &("default", "Coding box"))
            .expect_err("SetInstanceLabel");
        assert_eq!(e.0, err_name("NotAuthorized"));
        let e = call(&client, "SetInstanceProfileServer", &("gpu", "alt"))
            .expect_err("SetInstanceProfileServer");
        assert_eq!(e.0, err_name("NotAuthorized"));
        assert_eq!(calls(&c), vec![], "a refused caller starts nothing");
        assert_eq!(
            asked(&c),
            vec![
                (alice.clone(), Action::Control),
                (alice.clone(), Action::Tune),
                (alice.clone(), Action::Configure),
                (alice.clone(), Action::Configure),
                (alice.clone(), Action::Configure)
            ],
            "polkit is asked about the sender, per action"
        );
        assert!(
            !sys.join("assignments.ini").exists(),
            "a refused assignment writes nothing"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("models.ini")).unwrap(),
            model_profiles
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            record,
            "a refused caller writes no instance record"
        );
    }
    // SSP-D-PRE-1 END

    // ── An authorized caller: each method reaches the core ───────────────
    {
        let c = core(true, &["broken"]);
        let (_server, client) = connect(&c, Some(":1.42"));

        for method in ["Start", "Stop", "Restart"] {
            call(&client, method, &("default",)).unwrap_or_else(|e| panic!("{method}: {e:?}"));
        }
        assert_eq!(
            calls(&c),
            vec![
                Call::Start("default".into()),
                Call::Stop("default".into()),
                Call::Restart("default".into())
            ]
        );
        assert_eq!(asked(&c), vec![(alice.clone(), Action::Control); 3]);

        // Start at boot, changed and read back.
        call(&client, "SetBootEnabled", &("default", true)).expect("SetBootEnabled on");
        let r = call(&client, "BootEnabled", &("default",)).expect("BootEnabled");
        assert!(body::<bool>(&r), "enabled");
        call(&client, "SetBootEnabled", &("default", false)).expect("SetBootEnabled off");
        let r = call(&client, "BootEnabled", &("default",)).expect("BootEnabled");
        assert!(!body::<bool>(&r), "disabled again");
        assert_eq!(
            calls(&c)[3..],
            [
                Call::SetBootEnabled("default".into(), true),
                Call::BootEnabled("default".into()),
                Call::SetBootEnabled("default".into(), false),
                Call::BootEnabled("default".into()),
            ]
        );
        assert_eq!(
            asked(&c)[3..],
            [
                (alice.clone(), Action::Configure),
                (alice.clone(), Action::Configure)
            ],
            "only the changes ask, for configure"
        );
        for method in ["BootEnabled", "SetBootEnabled"] {
            // A valid id no section of `instances.ini` names: an instance is a
            // section of the record, so `nope` is no instance (lan-2 IS one,
            // the record has its section).
            let e = if method == "BootEnabled" {
                call(&client, method, &("nope",))
            } else {
                call(&client, method, &("nope", true))
            }
            .expect_err(method);
            assert_eq!(
                e.0,
                err_name("NoInstance"),
                "{method} of an id the record has no section for"
            );
            let e = if method == "BootEnabled" {
                call(&client, method, &("../x",))
            } else {
                call(&client, method, &("../x", true))
            }
            .expect_err(method);
            assert_eq!(e.0, err_name("InvalidId"), "{method} of an invalid id");
            let e = if method == "BootEnabled" {
                call(&client, method, &("broken",))
            } else {
                call(&client, method, &("broken", true))
            }
            .expect_err(method);
            assert_eq!(e.0, err_name("Service"), "{method} of a failing unit");
            assert!(e.1.contains("llama.cpp@broken.service failed"), "{e:?}");
        }

        // Refusals of the core, each with its own error name.
        for method in ["Status", "Start", "Stop", "Restart"] {
            for bad in ["", "../x", "Default", "a_b"] {
                let e = call(&client, method, &(bad,)).expect_err(method);
                assert_eq!(e.0, err_name("InvalidId"), "{method} {bad:?}");
            }
        }
        for method in ["Start", "Restart"] {
            let e = call(&client, method, &("nope",)).expect_err(method);
            assert_eq!(
                e.0,
                err_name("NoInstance"),
                "{method} of an id the record has no section for"
            );
        }
        let e = call(&client, "Start", &("broken",)).expect_err("Start broken");
        assert_eq!(e.0, err_name("Service"));
        assert!(
            e.1.contains("llama.cpp@broken.service failed"),
            "the service manager's own message: {e:?}"
        );

        // Files.
        for bad in [
            "../x",
            "server.ini",
            "settings.ini",
            "/etc/passwd",
            "server@Bad.ini",
        ] {
            let e = call(&client, "ReadFile", &(bad,)).expect_err("ReadFile");
            assert_eq!(e.0, err_name("BadFileName"), "ReadFile {bad:?}");
            let e = call(&client, "WriteFile", &(bad, "x", false)).expect_err("WriteFile");
            assert_eq!(e.0, err_name("BadFileName"), "WriteFile {bad:?}");
            let e = call(&client, "WriteFileIf", &(bad, "x", "")).expect_err("WriteFileIf");
            assert_eq!(e.0, err_name("BadFileName"), "WriteFileIf {bad:?}");
        }
        assert!(!dir.path().join("x").exists() && !sys.join("server.ini").exists());
        let r = call(&client, "ReadFile", &("models.ini.disabled",)).expect("ReadFile");
        assert_eq!(
            body::<(bool, String, bool)>(&r),
            (false, String::new(), false),
            "a missing file"
        );

        let e = call(
            &client,
            "WriteFile",
            &(
                "server@lan-2.ini",
                "[Server]\nPort = 8080\nHostname = 127.0.0.1\n",
                false,
            ),
        )
        .expect_err("colliding WriteFile");
        assert_eq!(e.0, err_name("AddressInUse"));
        assert!(e.1.contains("default"), "names the other instance: {e:?}");
        let e = call(
            &client,
            "WriteFile",
            &(
                "server@lan-2.ini",
                "[Server]\nPort = 8081\nHostname = nowhere.invalid\n",
                false,
            ),
        )
        .expect_err("unresolvable WriteFile");
        assert_eq!(e.0, err_name("UnresolvableHost"));
        assert!(e.1.contains("nowhere.invalid"), "names the host: {e:?}");
        assert!(
            !sys.join("server@lan-2.ini").exists(),
            "refused writes write nothing"
        );

        let lan2 = "[Server]\nPort = 8081\nHostname = gpu-box.lan\n";
        call(&client, "WriteFile", &("server@lan-2.ini", lan2, false)).expect("WriteFile lan-2");
        assert_eq!(
            std::fs::read_to_string(sys.join("server@lan-2.ini")).unwrap(),
            lan2
        );
        let r = call(&client, "ListInstances", &()).expect("ListInstances");
        assert_eq!(body::<Vec<String>>(&r), vec!["broken", "default", "lan-2"]);
        let r = call(&client, "ReadFile", &("server@lan-2.ini",)).expect("ReadFile");
        assert_eq!(
            body::<(bool, String, bool)>(&r),
            (true, lan2.to_string(), false)
        );

        // A read that fails for another reason than a missing file.
        std::fs::create_dir(sys.join("models.ini.disabled")).expect("dir in the way");
        let e = call(&client, "ReadFile", &("models.ini.disabled",)).expect_err("ReadFile dir");
        assert_eq!(e.0, err_name("Io"));
        std::fs::remove_dir(sys.join("models.ini.disabled")).unwrap();

        // IP4f (`ARCHITECTURE.md` "Instance profiles", slice IP4 part f): the
        // two assignment verbs are retired, so the interface exports neither
        // name. A call to each, in the verb's own body shape, is answered
        // `UnknownMethod` by the connection itself, with nothing asked of
        // polkit, nothing asked of the service manager and no record written.
        {
            let record = std::fs::read_to_string(sys.join("instances.ini")).expect("record");
            let asked_before = asked(&c).len();
            let calls_before = calls(&c).len();
            let e = call(
                &client,
                "SetModelProfile",
                &("default", "Qwen3.8-27B", "on"),
            )
            .expect_err("SetModelProfile is retired");
            assert_eq!(
                e.0, "org.freedesktop.DBus.Error.UnknownMethod",
                "the retired assignment verb is no method on the bus: {e:?}"
            );
            let e = call(&client, "SetServerProfile", &("lan-2", "alt"))
                .expect_err("SetServerProfile is retired");
            assert_eq!(
                e.0, "org.freedesktop.DBus.Error.UnknownMethod",
                "the retired server profile verb is no method on the bus: {e:?}"
            );
            assert_eq!(
                std::fs::read_to_string(sys.join("instances.ini")).expect("record"),
                record,
                "a call to a retired verb writes no record"
            );
            assert_eq!(
                asked(&c).len(),
                asked_before,
                "a call to a retired verb asks polkit nothing"
            );
            assert_eq!(
                calls(&c).len(),
                calls_before,
                "a call to a retired verb asks the service manager nothing"
            );
        }
    }

    // ── Instances and the tags of an instance: `(a(sssqasassssssb))` and `(sas)` ─
    // `Instances` answers one row per instance: id, engine, the name of the
    // server profile its section names, port, the tags of that profile, the
    // tags of its own section, the label of slice IL1 and the instance profile
    // and the host IP4b appended (the bus has no null, so a section naming
    // none answers the empty string), and UL1b appends the display name: the
    // label, else `<engine> :<port>`. The name is there because the file the instance
    // runs is not named after the instance, and a client that reads a server
    // file cannot invent it. It asks nobody anything, as the list of ids does.
    // `SetInstanceTags` answers the unit and writes one key of one section.
    {
        // The section names its own Port: UL1b's display fallback reads the
        // section's port, so a row shown by engine and port names one.
        let seeded = "[default]\nServerProfile = default\nPort = 8080\nTags = gpu , edge \n";
        std::fs::write(sys.join("instances.ini"), seeded).expect("record");
        std::fs::write(
            sys.join("server@default.ini"),
            "[Server]\nPort = 8080\nHostname = 127.0.0.1\nTags = edge,v2\n",
        )
        .expect("profile");
        let c = Arc::new(Manager::new(
            FakeService::new(),
            FakeAuthority::new(true),
            FakeResolver::lan(),
        ));
        let (_server, client) = connect(&c, Some(":1.42"));

        let r = call(&client, "Instances", &()).expect("Instances");
        assert_eq!(
            r.body().signature().to_string(),
            "a(sssqasassssssbas)",
            "an array of a struct of two strings, the server profile, a uint16, two \
             arrays of strings, the label, the instance profile, the host, the display \
             name, the bind choice and the dynamic port flag: {r:?}"
        );
        // Rust compares tuples of at most 12 fields: the row's first 12 are
        // compared as before, its `urls` (BL5u) on their own below.
        let (rows12, urls): (Vec<_>, Vec<_>) = body::<
            Vec<(
                String,
                String,
                String,
                u16,
                Vec<String>,
                Vec<String>,
                String,
                String,
                String,
                String,
                String,
                bool,
                Vec<String>,
            )>,
        >(&r)
        .into_iter()
        .map(|row| {
            (
                (
                    row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9, row.10,
                    row.11,
                ),
                row.12,
            )
        })
        .unzip();
        assert_eq!(
            rows12,
            vec![(
                "default".to_string(),
                "llama.cpp".to_string(),
                "default".to_string(),
                8080u16,
                vec!["edge".to_string(), "v2".to_string()],
                vec!["gpu".to_string(), "edge".to_string()],
                String::new(),
                String::new(),
                String::new(),
                // UL1b: the section has no label, so the row's display is the
                // engine and the port of the same row.
                "llama.cpp :8080".to_string(),
                // BL3b: the section sets no bind and no dynamic port.
                String::new(),
                false,
            )],
            "the server profile the section names, the port of that profile, its tags, \
             and the section's own trimmed, and no label, instance profile or host: the \
             bus has no null"
        );
        // BL5u: no bind, so no urls.
        assert_eq!(urls, vec![Vec::<String>::new()], "BL5u: the row's urls");
        assert_eq!(
            *c.authority().asked.lock().unwrap(),
            vec![],
            "the list asks polkit nothing"
        );
        let (_server, anon) = connect(&c, None);
        assert!(
            call(&anon, "Instances", &()).is_ok(),
            "a client with no sender reads the tags as it reads the ids"
        );

        let r = call(
            &client,
            "SetInstanceTags",
            &("default", vec!["edge".to_string(), "a-1".to_string()]),
        )
        .expect("SetInstanceTags of default");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            "[default]\nServerProfile = default\nPort = 8080\nTags = edge,a-1\n",
            "the section's own Tags replaced in place, the list joined with a comma"
        );

        let e = call(
            &client,
            "SetInstanceTags",
            &("a_b", vec!["edge".to_string()]),
        )
        .expect_err("an invalid id");
        assert_eq!(e.0, err_name("InvalidId"), "{e:?}");
        let e = call(
            &client,
            "SetInstanceTags",
            &("default", vec!["Edge".to_string()]),
        )
        .expect_err("a tag of bad characters");
        assert_eq!(e.0, err_name("Invalid"), "{e:?}");
        assert!(
            e.1.contains("server-bad-tags"),
            "the refusal key travels in the message: {e:?}"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            "[default]\nServerProfile = default\nPort = 8080\nTags = edge,a-1\n",
            "a refused list wrote nothing"
        );

        // The signature is `(sas)`: an id and an array of strings. zbus
        // answers a shape mismatch with its own error, never one of the
        // manager's, and the record is untouched.
        for e in [
            call(&client, "SetInstanceTags", &("default",)).expect_err("one string"),
            call(&client, "SetInstanceTags", &("default", "edge"))
                .expect_err("a string where an array belongs"),
            call(&client, "SetInstanceTags", &("default", vec![7u32]))
                .expect_err("a number where a string belongs"),
        ] {
            assert!(
                !e.0.starts_with("org.privateai.Manager1."),
                "not the manager's error: {e:?}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            "[default]\nServerProfile = default\nPort = 8080\nTags = edge,a-1\n",
            "a body the method does not take writes nothing"
        );
        std::fs::write(
            sys.join("instances.ini"),
            "[default]\nServerProfile = default\n",
        )
        .expect("restore the record");
    }

    // ── The label of an instance (IL1): the text the web UI shows beside the id
    // `SetInstanceLabel(ss)` answers the unit: the text trimmed at both ends
    // into the section's `Label` key, the empty text REMOVING the key. The
    // `Instances` row grows one field at the end, `s label`: the bus has no
    // null, so the empty string is "this section has no label", and the UI falls
    // back to the engine and the port of the same row. A label another instance
    // carries, ignoring case, is `instance-label-taken`; a text the rule refuses
    // is `instance-bad-label` and one with a `;` or a `#` is `comment-markers`,
    // each with the record untouched. A body of the wrong shape is zbus's own
    // error, never one of the manager's.
    {
        // The two files this block rewrites, as the blocks before left them,
        // so the blocks after read what they read without this block.
        let fixture = std::fs::read_to_string(sys.join("instances.ini")).expect("record");
        let profile = std::fs::read_to_string(sys.join("server@default.ini")).expect("profile");
        let seeded = "[default]\nServerProfile = default\nPort = 8080\n\n[gpu-1]\nServerProfile = gpu-1\nLabel = GPU box\nnote = keep me\n";
        std::fs::write(sys.join("instances.ini"), seeded).expect("record");
        std::fs::write(
            sys.join("server@default.ini"),
            "[Server]\nPort = 8080\nHostname = 127.0.0.1\n",
        )
        .expect("profile");
        let c = Arc::new(Manager::new(
            FakeService::new(),
            FakeAuthority::new(true),
            FakeResolver::lan(),
        ));
        let (_server, client) = connect(&c, Some(":1.42"));
        type Rows = (
            String,
            String,
            String,
            u16,
            Vec<String>,
            Vec<String>,
            String,
            String,
            String,
            String,
            String,
            bool,
            Vec<String>,
        );
        type RowList = Vec<Rows>;
        let row = |id: &str, profile: &str, port: u16, label: &str, display: &str| {
            (
                id.to_string(),
                "llama.cpp".to_string(),
                profile.to_string(),
                port,
                Vec::<String>::new(),
                Vec::<String>::new(),
                label.to_string(),
                String::new(),
                String::new(),
                display.to_string(),
                String::new(),
                false,
            )
        };

        let r = call(&client, "Instances", &()).expect("Instances");
        assert_eq!(
            r.body().signature().to_string(),
            "a(sssqasassssssbas)",
            "the row grows by the label, the instance profile, the host, the display \
             name, the bind choice and the dynamic port flag at its end"
        );
        // Rust compares tuples of at most 12 fields: the first 12 are compared
        // here, the row's `urls` (BL5u) on their own below.
        let (rows12, urls): (Vec<_>, Vec<_>) = body::<RowList>(&r)
            .into_iter()
            .map(|row| {
                (
                    (
                        row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9,
                        row.10, row.11,
                    ),
                    row.12,
                )
            })
            .unzip();
        assert_eq!(
            rows12,
            vec![
                row("default", "default", 8080, "", "llama.cpp :8080"),
                row("gpu-1", "gpu-1", 0, "GPU box", "GPU box"),
            ],
            "a section with no Label is the empty string, and its display is the engine \
             and the port of the same row; a labelled section's display is its label"
        );
        // BL5u: no bind, so no urls on either row.
        assert_eq!(
            urls,
            vec![Vec::<String>::new(), Vec::<String>::new()],
            "BL5u: the rows' urls"
        );

        let r = call(&client, "SetInstanceLabel", &("default", "  Coding box "))
            .expect("SetInstanceLabel of default");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            "[default]\nServerProfile = default\nPort = 8080\nLabel = Coding box\n\n[gpu-1]\nServerProfile = gpu-1\nLabel = GPU box\nnote = keep me\n",
            "the key written trimmed, every other byte of the record kept"
        );
        assert_eq!(
            body::<RowList>(&call(&client, "Instances", &()).expect("Instances"))[0].9,
            "Coding box",
            "UL1b: the row's display is the label the write just landed"
        );

        assert!(
            matches!(
                call(&client, "SetInstanceLabel", &("default", ""))
                    .ok()
                    .map(|r| r.body().signature().to_string()),
                Some(s) if s.is_empty()
            ),
            "the empty text is accepted, and answers the unit"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            seeded,
            "the empty text removed the Label line, not left it empty"
        );
        let after_clear = body::<RowList>(&call(&client, "Instances", &()).expect("Instances"));
        assert_eq!(
            (after_clear[0].6.as_str(), after_clear[0].9.as_str()),
            ("", "llama.cpp :8080"),
            "the row answers no label after the clear, and its display is the engine and \
             the port of the row"
        );

        for (args, kind, needle) in [
            (("default", "GPU BOX"), "Invalid", "instance-label-taken"),
            (("default", "a;b"), "Invalid", "comment-markers"),
            (("default", "Coding #1"), "Invalid", "comment-markers"),
            (
                ("default", "z".repeat(65).as_str()),
                "Invalid",
                "instance-bad-label",
            ),
            (("default", "two\nlines"), "Invalid", "instance-bad-label"),
            (("lan-3", "Coding box"), "NoInstance", ""),
            (("a_b", "Coding box"), "InvalidId", ""),
        ] {
            let e =
                call(&client, "SetInstanceLabel", &args).expect_err(&format!("{args:?} refused"));
            assert_eq!(e.0, err_name(kind), "{args:?}: {e:?}");
            if !needle.is_empty() {
                assert!(
                    e.1.contains(needle),
                    "the refusal key travels in the message: {args:?}: {e:?}"
                );
            }
        }
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            seeded,
            "every refusal above wrote nothing"
        );

        // The rule is unique among OTHER instances: gpu-1 carries `GPU box`, so
        // the same text in another case is its own label. The bus accepts it,
        // writes the new case, and the row reads it back.
        assert!(
            matches!(
                call(&client, "SetInstanceLabel", &("gpu-1", "GPU BOX"))
                    .ok()
                    .map(|r| r.body().signature().to_string()),
                Some(s) if s.is_empty()
            ),
            "an instance relabelling the case of its own label is no clash: ()"
        );
        assert_eq!(
            body::<RowList>(&call(&client, "Instances", &()).expect("Instances"))[1].6,
            "GPU BOX",
            "the row carries the new case of gpu-1"
        );
        assert_eq!(
            body::<RowList>(&call(&client, "Instances", &()).expect("Instances"))[1].9,
            "GPU BOX",
            "UL1b: and its display is that label"
        );
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            seeded.replacen("Label = GPU box", "Label = GPU BOX", 1),
            "the new case, and every other byte kept"
        );
        std::fs::write(sys.join("instances.ini"), seeded).expect("restore the record");

        // The signature is `(ss)`: an id and a text. zbus answers a shape
        // mismatch with its own error, never one of the manager's.
        for e in [
            call(&client, "SetInstanceLabel", &("default",)).expect_err("one string"),
            call(&client, "SetInstanceLabel", &("default", 7u32))
                .expect_err("a number where a string belongs"),
            call(
                &client,
                "SetInstanceLabel",
                &("default", vec!["x".to_string()]),
            )
            .expect_err("an array where a string belongs"),
        ] {
            assert!(
                !e.0.starts_with("org.privateai.Manager1."),
                "not the manager's error: {e:?}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(sys.join("instances.ini")).unwrap(),
            seeded,
            "a body the method does not take writes nothing"
        );
        std::fs::write(sys.join("instances.ini"), fixture).expect("restore the record");
        std::fs::write(sys.join("server@default.ini"), profile).expect("restore the profile");
    }

    // ── ReadFile says when it withheld the API key ───────────────────────
    // The reply is (exists, text, withheld): an older client expecting
    // (exists, text) fails to read it instead of taking the blanked file
    // for one with no key.
    {
        let keyed = "[Server]\nPort = 8082\nHostname = 127.0.0.1\nOpencodeApiKey = sk-local-3f9a\n";
        std::fs::write(sys.join("server@keyed.ini"), keyed).expect("write keyed");
        let quiet = |configure: bool| {
            Arc::new(
                Manager::new(
                    FakeService::new(),
                    FakeAuthority::new(true).quietly(configure),
                    FakeResolver::lan(),
                )
                .with_group(crate::manager::service::fakes::FakeGroup::new()),
            )
        };
        let c = quiet(false);
        let (_server, client) = connect(&c, Some(":1.42"));
        let r = call(&client, "ReadFile", &("server@keyed.ini",)).expect("ReadFile");
        assert_eq!(
            body::<(bool, String, bool)>(&r),
            (
                true,
                "[Server]\nPort = 8082\nHostname = 127.0.0.1\nOpencodeApiKey =\n".to_string(),
                true
            ),
            "a caller without configure: the key blanked and withheld said"
        );
        assert!(
            r.body().deserialize::<(bool, String)>().is_err(),
            "an older client cannot read the reply as (exists, text)"
        );
        assert_eq!(
            *c.authority().asked_quietly.lock().unwrap(),
            vec![(alice.clone(), Action::Configure)],
            "configure asked of the sender, without a prompt"
        );

        let c = quiet(true);
        let (_server, client) = connect(&c, Some(":1.42"));
        let r = call(&client, "ReadFile", &("server@keyed.ini",)).expect("ReadFile");
        assert_eq!(
            body::<(bool, String, bool)>(&r),
            (true, keyed.to_string(), false),
            "an administrator: the file as saved"
        );
        std::fs::remove_file(sys.join("server@keyed.ini")).expect("remove keyed");
    }

    // ── Status names every unit state as systemd does ────────────────────
    for (state, name) in [
        (UnitState::Inactive, "inactive"),
        (UnitState::Failed, "failed"),
        (UnitState::Activating, "activating"),
        (UnitState::Deactivating, "deactivating"),
    ] {
        let c = core_in(state, true, &[]);
        let (_server, client) = connect(&c, None);
        let r = call(&client, "Status", &("default",)).expect("Status");
        assert_eq!(body::<String>(&r), name, "{state:?}");
    }

    // ── WriteFileIf: the compare and swap over D-Bus ──────────────────────
    // The content on the wire is the file's own bytes, read from disk: the
    // caller that holds them writes, a caller holding a content the file no
    // longer holds is refused `org.privateai.Manager1.Error.Changed` with the
    // file left as the landed write left it, and a file that is not there is
    // `Changed` as well (the core's rule).
    {
        // IP4f: the record the migration wrote. The instance profile `default`
        // runs the server profile `default`, the file the accepted write below
        // saves, so that write moves the launch half of the instance's pair.
        // The entry gives the pair a model list that stands across the write,
        // and the record of the pair the launch started with (IP3c) is what the
        // drift compare reads: `default` is the only instance with one, so it is
        // the only one whose move can ask a unit for its state.
        std::fs::write(
            sys.join("instances.ini"),
            "[default]\nInstanceProfile = default\n",
        )
        .expect("write the migrated record");
        std::fs::write(
            sys.join("instance-profiles.ini"),
            "[default]\nServerProfile = default\n\n[default/Qwen3.8-27B]\nsame-as = Qwen3.8-27B\nctx-size = 1024\n",
        )
        .expect("write the instance profiles");
        let c = core(true, &[]);
        assert!(
            c.render_failures().is_empty(),
            "the migrated fixture renders, so the pair its launch records is the pair on disk"
        );
        super::super::service::write_applied("default").expect("the applied record");
        let (_server, client) = connect(&c, Some(":1.42"));
        let base = std::fs::read_to_string(sys.join("server@default.ini")).expect("read default");
        let first = "[Server]\nPort = 8080\nHostname = 127.0.0.1\n";
        let second = "[Server]\nPort = 8083\nHostname = 127.0.0.1\n";
        call(
            &client,
            "WriteFileIf",
            &("server@default.ini", first, base.as_str()),
        )
        .expect("a caller holding the file's content writes");
        assert_eq!(
            std::fs::read_to_string(sys.join("server@default.ini")).unwrap(),
            first,
            "the fresh content landed"
        );
        let e = call(
            &client,
            "WriteFileIf",
            &("server@default.ini", second, base.as_str()),
        )
        .expect_err("a caller holding a content the file no longer holds");
        assert_eq!(e.0, err_name("Changed"), "the name of a stale content");
        assert!(!e.1.trim().is_empty(), "the reply carries a message: {e:?}");
        assert_eq!(
            std::fs::read_to_string(sys.join("server@default.ini")).unwrap(),
            first,
            "the refused write changed nothing on the way to the error"
        );
        let e = call(&client, "WriteFileIf", &("server@nope.ini", "x", ""))
            .expect_err("a file that is not there");
        assert_eq!(e.0, err_name("Changed"), "no file, no match");
        assert_eq!(
            asked(&c),
            vec![(alice.clone(), Action::Configure); 3],
            "the write is the guarded call it is: configure asked of the sender, every call"
        );
        assert_eq!(
            calls(&c),
            vec![Call::Status("default".into())],
            "IP3c: the accepted compare and swap answers the apply, whose drift compare asks \
             the state of `default`, the one instance whose pair the new server profile moves; \
             the refusals ask nothing, no unit verb"
        );
        std::fs::write(sys.join("server@default.ini"), default_ini).expect("restore default");
    }
}

/// E2E phase for the D-Bus interface while polkit waits for a user to
/// authenticate, for one of this crate's isolated phase tests to call
/// (`src/tests/mod.rs`, which runs it in a child process of its own, where it
/// sets the process-wide `PRIVATE_AI_DATA_ROOT` redirect). On the system bus
/// every caller reaches the service over its one connection; here one p2p
/// connection carries both calls: a `Status` must answer while a `Start` on
/// the same connection waits for polkit, and the `Start` then gets its own
/// reply.
#[cfg(test)]
pub(crate) fn manager_dbus_waits_e2e() {
    use super::super::service::fakes::{FakeResolver, FakeService, Gate, GateAuthority, GATE_WAIT};
    use super::super::service::on_thread;
    use super::super::service::real_model_files;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    let model_profiles = real_model_files(
        dir.path(),
        "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
    );
    std::fs::write(
        sys.join("server@default.ini"),
        "[Server]\nPort = 8080\nHostname = 127.0.0.1\n",
    )
    .expect("write default");
    std::fs::write(sys.join("models.ini"), &model_profiles).expect("write presets");
    // An instance is a section of the record, not a file: the Start this phase
    // waits at polkit for is an instance only once `instances.ini` has it.
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n",
    )
    .expect("write instances");
    // ... and a render with a model profile to load, so that Start is a start.
    std::fs::write(
        sys.join("models@default.ini"),
        "[seed]\nmodel = /models/seed.gguf\n",
    )
    .expect("write render");

    let alice = Caller(":1.42".into());
    let gate = Gate::new();
    let core = Manager::new(
        FakeService::new(),
        GateAuthority::new(&alice, &gate, &[(&alice, true)]),
        FakeResolver::lan(),
    )
    .with_group(crate::manager::service::fakes::FakeGroup::new());
    let iface = ManagerInterface::new(Arc::new(core));

    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let server = std::thread::spawn(move || {
        Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at(OBJECT_PATH, iface)
            .expect("serve_at")
            .build()
            .expect("server connection")
    });
    // The client's deadline is past the gate's, so a held Start fails on the
    // gate's own timeout, never hangs.
    let client = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(GATE_WAIT + Duration::from_secs(5))
        .build()
        .expect("client connection");
    client
        .inner()
        .set_unique_name(alice.0.as_str())
        .expect("unique name");
    let _server = server.join().expect("server thread");

    // A call on its own thread, its reply decoded as `T`, or the error.
    fn call<T, B>(
        client: &zbus::blocking::Connection,
        method: &'static str,
        body: B,
    ) -> std::sync::mpsc::Receiver<Result<T, String>>
    where
        T: for<'de> zbus::zvariant::DynamicDeserialize<'de> + Send + 'static,
        B: serde::ser::Serialize + zbus::zvariant::DynamicType + Send + 'static,
    {
        let client = client.clone();
        on_thread(move || {
            client
                .call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, &body)
                .map_err(|e| e.to_string())
                .and_then(|r| r.body().deserialize::<T>().map_err(|e| e.to_string()))
        })
    }
    // The result on `rx`, which must come while the Start is held at the
    // gate. On a timeout the gate is opened first, so nothing is left
    // waiting, then the test fails.
    fn answer<T>(gate: &Gate, what: &str, rx: std::sync::mpsc::Receiver<T>) -> T {
        let deadline = Duration::from_secs(2);
        rx.recv_timeout(deadline).unwrap_or_else(|_| {
            gate.open();
            panic!("{what}: no reply within {deadline:?} while a Start waited for polkit")
        })
    }

    let start = call::<(), _>(&client, "Start", ("default",));
    assert!(gate.arrived(1), "the Start reached polkit");

    let status = answer(
        &gate,
        "Status",
        call::<String, _>(&client, "Status", ("default",)),
    );
    assert_eq!(status, Ok("active".to_string()), "Status replies");
    let read = answer(
        &gate,
        "ReadFile",
        call::<(bool, String, bool), _>(&client, "ReadFile", ("models.ini",)),
    );
    assert_eq!(
        read,
        Ok((true, model_profiles.to_string(), false)),
        "ReadFile replies"
    );

    assert!(
        start.try_recv().is_err(),
        "the Start is still waiting for polkit"
    );
    gate.open();
    let started = start
        .recv_timeout(GATE_WAIT + Duration::from_secs(5))
        .expect("the Start replies once polkit answers");
    assert!(started.is_ok(), "the Start's own reply: {started:?}");
}

/// E2E phase for a refused write's reply over D-Bus, for one of this crate's
/// isolated phase tests to call (`src/tests/mod.rs`, which runs it in a child
/// process of its own, where it sets the process-wide
/// `PRIVATE_AI_DATA_ROOT` redirect): the client gets
/// `org.privateai.Manager1.Error.Invalid` and reads the refusal back, key and
/// values, with `Refusal::decode`.
#[cfg(test)]
pub(crate) fn manager_dbus_checks_e2e() {
    use super::super::service::fakes::{FakeAuthority, FakeResolver, FakeService};
    use super::super::service::real_model_files;
    use pai_core::checks::Refusal;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    let default_ini = "[Server]\nPort = 8080\nHostname = 127.0.0.1\n";
    let model_profiles = real_model_files(
        dir.path(),
        "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
    );
    std::fs::write(sys.join("server@default.ini"), default_ini).expect("write default");
    std::fs::write(sys.join("models.ini"), &model_profiles).expect("write presets");
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n",
    )
    .expect("write instances");

    let core = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true),
            FakeResolver::lan(),
        )
        .with_group(crate::manager::service::fakes::FakeGroup::new()),
    );
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let iface = ManagerInterface::new(core);
    let server = std::thread::spawn(move || {
        Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at(OBJECT_PATH, iface)
            .expect("serve_at")
            .build()
            .expect("server connection")
    });
    let client = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(Duration::from_secs(10))
        .build()
        .expect("client connection");
    client
        .inner()
        .set_unique_name(":1.42")
        .expect("unique name");
    let _server = server.join().expect("server thread");

    // A WriteFile: Ok, or Err((error name, message)).
    let write = |name: &str, contents: &str| -> Result<(), (String, String)> {
        client
            .call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "WriteFile",
                &(name, contents, false),
            )
            .map(|_| ())
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                other => panic!("WriteFile: not a method error reply: {other:?}"),
            })
    };
    let refusal = |key: &'static str, values: &[&str]| Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    };
    let invalid = "org.privateai.Manager1.Error.Invalid";

    let (name, message) = write(
        "server@default.ini",
        "[Server]\nPort = 70000\nHostname = 127.0.0.1\n",
    )
    .expect_err("an invalid port");
    assert_eq!(name, invalid);
    assert_eq!(
        Refusal::decode(&message),
        Some(refusal(
            "not-whole-number-in-range",
            &["Port", "70000", "1", "65535"]
        )),
        "{message:?}"
    );
    assert_eq!(
        std::fs::read_to_string(sys.join("server@default.ini")).unwrap(),
        default_ini,
        "refused: the file kept"
    );

    // A value with spaces, a backslash and a non-ASCII letter comes back whole.
    let hostile = "[Qwen 3 (v2) é]\nmodel = /models/q.gguf\n";
    let (name, message) = write("models.ini", hostile).expect_err("an invalid id");
    assert_eq!(name, invalid);
    assert_eq!(
        Refusal::decode(&message),
        Some(refusal("invalid-model-profile-id", &["Qwen 3 (v2) é"])),
        "{message:?}"
    );
    let (name, message) = write(
        "models.ini",
        &format!("{model_profiles}[m]\nmodel = /models/m.gguf\noverride-tensor = blk\\.0\\.ffn_up_exps\n"),
    )
    .expect_err("an override with no device");
    assert_eq!(name, invalid);
    assert_eq!(
        Refusal::decode(&message),
        Some(refusal(
            "override-no-device",
            &["1", r"blk\.0\.ffn_up_exps"]
        )),
        "{message:?}"
    );
    assert_eq!(
        std::fs::read_to_string(sys.join("models.ini")).unwrap(),
        model_profiles,
        "refused: the file kept"
    );
    // A valid write still goes through.
    let more = format!("{model_profiles}[m]\nmodel = /models/m.gguf\nctx-size = 8192\n");
    assert_eq!(write("models.ini", &more), Ok(()));
}

/// E2E phase for the D-Bus face acting for a signed-in user: the bff's
/// account naming a `pai` member through the `As` methods, over the instance
/// files a guarded call touches, so it redirects the data root
/// (`src/tests/mod.rs`). Served peer to peer on a socket pair, never a bus;
/// every seam is a fake: no polkit, no systemd, no real account is asked.
#[cfg(test)]
pub(crate) fn manager_dbus_principal_e2e() {
    use super::super::service::fakes::{
        Call, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    use super::super::service::real_model_files;
    use std::os::unix::net::UnixStream;
    use std::sync::Mutex;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    type Core = Manager<FakeService, FakeAuthority, FakeResolver>;
    /// The membership questions a core over [`FakePasswords`] asks.
    type Admins = Arc<Mutex<Vec<String>>>;

    /// The bff's bus name in this phase.
    const BFF: &str = ":1.9";
    const PREFIX: &str = "org.privateai.Manager1.Error.";

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let ini = "[Server]\nPort = 8080\nHostname = 127.0.0.1\nOpencodeApiKey = sk-local-3f9a\n";
    let model_profiles = real_model_files(
        dir.path(),
        "[Qwen3.8-27B]\nmodel = /m/Qwen3.8-27B-Q8_0.gguf\n",
    );
    let more = real_model_files(
        dir.path(),
        &format!("{model_profiles}[Qwen3.8-14B]\nmodel = /m/Qwen3.8-14B-Q4_K_M.gguf\n"),
    );
    std::fs::write(sys.join("server@default.ini"), ini).expect("instance file");
    std::fs::write(sys.join("models.ini"), model_profiles).expect("presets file");
    // An instance is a section of the record: the `As` verbs of this phase
    // reach the service manager only for an id `instances.ini` names.
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n",
    )
    .expect("instances.ini");
    // A start loads the instance's render, which the manager renders from the
    // pool and the assignment: these pins are about the caller, so `default`
    // has a model profile assigned and the render that names it.
    std::fs::write(
        sys.join("assignments.ini"),
        "[default]\nQwen3.8-27B = on\nQwen3.8-14B = on\n",
    )
    .expect("assignments.ini");
    std::fs::write(
        sys.join("models@default.ini"),
        "[Qwen3.8-27B]\nmodel = /m/Qwen3.8-27B-Q8_0.gguf\n",
    )
    .expect("models@default.ini");
    // The launch of `default` recorded the pair standing now (IP3c): the writes
    // below move a pair off a real record, so their drift compare asks its state.
    super::super::service::write_applied("default").expect("the applied record");
    let text_of = |name: &str| std::fs::read_to_string(sys.join(name)).expect("read");

    // `core` served on one end of a socket pair (the server built on its own
    // thread: both ends handshake at once), a client on the other stamping
    // `sender` as the bus would. Every call has a deadline: a stub that
    // panics in the server fails the test, not hangs it.
    fn connect(core: &Arc<Core>, sender: Option<&str>) -> (Connection, Connection) {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let iface = ManagerInterface::new(core.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let client = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        if let Some(name) = sender {
            client.inner().set_unique_name(name).expect("unique name");
        }
        (server.join().expect("server thread"), client)
    }
    // A method call: Ok(reply), or Err((error name, message)).
    fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<zbus::Message, (String, String)>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                zbus::Error::FDO(e) => {
                    use zbus::DBusError;
                    (
                        e.name().to_string(),
                        e.description().unwrap_or_default().to_string(),
                    )
                }
                other => panic!("{method}: not a method error reply: {other:?}"),
            })
    }
    fn body<T: for<'de> zbus::zvariant::DynamicDeserialize<'de>>(m: &zbus::Message) -> T {
        m.body().deserialize().expect("reply body")
    }

    let bff = Caller(BFF.into());
    // The accounts: alice a member of `pai`, bob not. The membership log is
    // taken before the fake moves into the core.
    let passwords = FakePasswords::new();
    let admins = passwords.asked_admin.clone();
    // polkit refuses this caller everything, and would challenge it for
    // `configure`: a call for a member needs no right of the bff's own, so a
    // call that ran as the bff's own is refused here.
    let c = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(false).quietly(false).bff(&bff),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(passwords),
    );
    let calls = |c: &Arc<Core>| c.service().calls.lock().unwrap().clone();
    let polkit = |c: &Arc<Core>| c.authority().asked.lock().unwrap().clone();
    let polkit_quiet = |c: &Arc<Core>| c.authority().asked_quietly.lock().unwrap().clone();
    let bff_checks = |c: &Arc<Core>| c.authority().asked_bff.lock().unwrap().clone();
    let asked_admin = |a: &Admins| a.lock().unwrap().clone();

    let (_server, client) = connect(&c, Some(BFF));

    // ── The bff acting for a member: the control calls run ───────────────
    // The principal is the first argument, as in the design's
    // `StartAs(s principal, s id)`: an implementation taking them the other
    // way fails here, naming an instance "alice".
    call(&client, "StartAs", &("alice", "default")).expect("StartAs for a member");
    call(&client, "StopAs", &("alice", "default")).expect("StopAs for a member");
    call(&client, "RestartAs", &("alice", "default")).expect("RestartAs for a member");
    call(&client, "SetBootEnabledAs", &("alice", "default", true))
        .expect("SetBootEnabledAs for a member");
    let r = call(&client, "BootEnabled", &("default",)).expect("BootEnabled");
    assert!(
        body::<bool>(&r),
        "the member's change of the start at boot landed"
    );
    assert_eq!(
        calls(&c),
        vec![
            Call::Start("default".into()),
            Call::Stop("default".into()),
            Call::Restart("default".into()),
            Call::SetBootEnabled("default".into(), true),
            Call::BootEnabled("default".into()),
        ],
        "every call reaches the service manager"
    );
    assert_eq!(
        polkit(&c),
        vec![],
        "polkit asked, so the call ran as the bff's own, not for the principal"
    );
    assert_eq!(
        bff_checks(&c),
        vec![bff.clone(); 4],
        "the caller is checked first, at every call"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(); 4],
        "the membership of the principal, never of the caller"
    );

    // ── A member's write lands, and their read is never withheld ─────────
    // The bff is a caller polkit would challenge for `configure` here: the
    // key stays because the member may configure, so a read that fell back to
    // the caller's own would blank it and log the quiet question.
    call(
        &client,
        "WriteFileAs",
        &("alice", "models.ini", more.as_str(), false),
    )
    .expect("WriteFileAs for a member");
    assert_eq!(text_of("models.ini"), more, "the member's write landed");
    let read = call(&client, "ReadFileAs", &("alice", "server@default.ini"))
        .expect("ReadFileAs for a member");
    assert_eq!(
        body::<(bool, String, bool)>(&read),
        (true, ini.to_string(), false),
        "the key kept and nothing withheld from a member's read"
    );
    let model_profile =
        call(&client, "ReadFileAs", &("alice", "models.ini")).expect("ReadFileAs of a preset file");
    let plain = call(&client, "ReadFile", &("models.ini",)).expect("ReadFile of a preset file");
    assert_eq!(
        model_profile.body().signature(),
        plain.body().signature(),
        "the As reply has the plain method's shape"
    );
    assert_eq!(
        polkit_quiet(&c),
        vec![],
        "configure asked to decide the read: the read ran as the bff's own"
    );
    assert_eq!(polkit(&c), vec![], "control is not asked either");
    assert_eq!(
        calls(&c),
        vec![
            Call::Start("default".into()),
            Call::Stop("default".into()),
            Call::Restart("default".into()),
            Call::SetBootEnabled("default".into(), true),
            Call::BootEnabled("default".into()),
        ],
        "a file call reaches no service"
    );
    assert_eq!(
        bff_checks(&c),
        vec![bff.clone(); 7],
        "one check per As call"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(); 7],
        "the membership asked at every call, never cached"
    );

    // ── A principal who is no member: refused, nothing done ──────────────
    let refused = |e: (String, String), method: &str| {
        assert_eq!(e.0, format!("{PREFIX}NotAuthorized"), "{method} for bob");
    };
    refused(
        call(&client, "StartAs", &("bob", "default")).expect_err("StartAs for a non-member"),
        "StartAs",
    );
    refused(
        call(
            &client,
            "WriteFileAs",
            &("bob", "models.ini", "junk\n", false),
        )
        .expect_err("WriteFileAs for a non-member"),
        "WriteFileAs",
    );
    refused(
        call(&client, "ReadFileAs", &("bob", "server@default.ini"))
            .expect_err("ReadFileAs for a non-member"),
        "ReadFileAs",
    );
    assert_eq!(
        text_of("models.ini"),
        more,
        "a refused write leaves the file"
    );
    assert_eq!(
        text_of("server@default.ini"),
        ini,
        "a refused read changes nothing"
    );
    assert_eq!(
        calls(&c),
        vec![
            Call::Start("default".into()),
            Call::Stop("default".into()),
            Call::Restart("default".into()),
            Call::SetBootEnabled("default".into(), true),
            Call::BootEnabled("default".into()),
        ],
        "a non-member's refused calls started nothing"
    );
    assert_eq!(polkit(&c), vec![], "a refused principal asks nobody");
    let mut asked = vec!["alice".to_string(); 7];
    asked.extend(["bob", "bob", "bob"].map(String::from));
    assert_eq!(
        asked_admin(&admins),
        asked,
        "the membership of the name the caller vouches for"
    );

    // ── A caller that is not the bff naming a member: refused, nothing started ──
    {
        let (_server, other) = connect(&c, Some(":1.42"));
        for (method, args) in [
            ("StartAs", ("alice", "default")),
            ("StopAs", ("alice", "default")),
            ("RestartAs", ("alice", "default")),
        ] {
            let e = call(&other, method, &args)
                .expect_err(&format!("{method} from a caller that is not the bff"));
            assert_eq!(e.0, format!("{PREFIX}NotAuthorized"), "{method}");
        }
        let e = call(
            &other,
            "WriteFileAs",
            &("alice", "models.ini", "junk\n", false),
        )
        .expect_err("WriteFileAs from a caller that is not the bff");
        assert_eq!(e.0, format!("{PREFIX}NotAuthorized"));
        let e = call(&other, "ReadFileAs", &("alice", "server@default.ini"))
            .expect_err("ReadFileAs from a caller that is not the bff");
        assert_eq!(e.0, format!("{PREFIX}NotAuthorized"));
        assert_eq!(
            text_of("models.ini"),
            more,
            "a refused write leaves the file"
        );
        assert!(
            text_of("server@default.ini").contains("sk-local-3f9a"),
            "a refused read answered the file to a caller with no right"
        );
        assert_eq!(
            calls(&c),
            vec![
                Call::Start("default".into()),
                Call::Stop("default".into()),
                Call::Restart("default".into()),
                Call::SetBootEnabled("default".into(), true),
                Call::BootEnabled("default".into()),
            ],
            "a caller that is not the bff started nothing"
        );
        assert_eq!(
            polkit(&c),
            vec![],
            "the refusal is the principal gate's: not a polkit refusal, and never the caller's own call"
        );
        assert_eq!(
            asked_admin(&admins),
            asked,
            "no membership looked up for a caller that is not the bff"
        );
    }

    // ── The member's compare and swap write, vouched for by the bff ───────
    // `WriteFileIfAs` with the content the file holds lands as the member's
    // own write; the same call with a content the file no longer holds is
    // `Changed`, with the file left as the landed write left it. The counts
    // are relative: this phase's log already carries every call above.
    {
        let admins_before = asked_admin(&admins).len();
        let bff_before = bff_checks(&c).len();
        let base = text_of("models.ini");
        let next = format!("{base}[Qwen3.5-9B]\nmodel = /m/Qwen3.5-9B-Q4_K_M.gguf\n");
        call(
            &client,
            "WriteFileIfAs",
            &("alice", "models.ini", next.as_str(), base.as_str()),
        )
        .expect("a member's compare and swap write, holding the file's content");
        assert_eq!(
            text_of("models.ini"),
            next,
            "the member's fresh content landed"
        );
        let e = call(
            &client,
            "WriteFileIfAs",
            &("alice", "models.ini", base.as_str(), base.as_str()),
        )
        .expect_err("the same call with a content the file no longer holds");
        assert_eq!(
            e.0,
            format!("{PREFIX}Changed"),
            "the name of a stale content"
        );
        assert_eq!(
            text_of("models.ini"),
            next,
            "the refused write changed nothing on the way to the error"
        );
        assert_eq!(
            calls(&c),
            vec![
                Call::Start("default".into()),
                Call::Stop("default".into()),
                Call::Restart("default".into()),
                Call::SetBootEnabled("default".into(), true),
                Call::BootEnabled("default".into()),
                // IP3c: the accepted compare and swap answers the apply, whose drift
                // compare asks the state of `default`, the record's one instance.
                Call::Status("default".into()),
            ],
            "the file writes start, stop and restart no unit; the accepted one answers \
             the apply, whose drift compare asks the state"
        );
        assert_eq!(polkit(&c), vec![], "a principal call asks polkit nothing");
        assert_eq!(
            asked_admin(&admins).len(),
            admins_before + 2,
            "the membership of the vouched name, asked once per write"
        );
        assert_eq!(
            bff_checks(&c).len(),
            bff_before + 2,
            "the caller checked once per principal call"
        );
    }

    // ── The member's tags of an instance, vouched by the bff ──────────────
    // `SetInstanceTagsAs(s principal, s instance, as tags)`: the tags verb
    // with a principal. The principal is the first argument: an
    // implementation taking them the other way answers InvalidId for
    // "alice". A member's call reaches the core's own checks; a non-member
    // is refused and writes nothing; a caller that is not the bff vouches
    // for nobody.
    {
        std::fs::write(
            sys.join("instances.ini"),
            "[default]\nServerProfile = default\n",
        )
        .expect("instances.ini");
        std::fs::write(sys.join("server@default.ini"), ini).expect("server@default.ini");
        let record_of = |name: &str| std::fs::read_to_string(sys.join(name)).expect(name);

        let r = call(
            &client,
            "SetInstanceTagsAs",
            &("alice", "default", vec!["edge".to_string()]),
        )
        .expect("SetInstanceTagsAs for a member");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert_eq!(
            record_of("instances.ini"),
            "[default]\nServerProfile = default\nTags = edge\n",
            "a member's list lands"
        );

        let e = call(
            &client,
            "SetInstanceTagsAs",
            &("bob", "default", vec!["gpu".to_string()]),
        )
        .expect_err("SetInstanceTagsAs for a non-member");
        assert_eq!(e.0, format!("{PREFIX}NotAuthorized"), "{e:?}");
        assert_eq!(
            record_of("instances.ini"),
            "[default]\nServerProfile = default\nTags = edge\n",
            "the refused call wrote nothing"
        );

        // The `As` spelling is the only one carrying a principal: the plain
        // verb takes two arguments, `(sas)`.
        let e = call(
            &client,
            "SetInstanceTags",
            &("alice", "default", vec!["edge".to_string()]),
        )
        .expect_err("the plain verb with three arguments");
        assert!(
            !e.0.starts_with("org.privateai.Manager1."),
            "not the manager's error: {e:?}"
        );

        // The record as the phase's fixture has it, for the blocks after.
        std::fs::write(
            sys.join("instances.ini"),
            "[default]\nServerProfile = default\n",
        )
        .expect("restore the record");
    }

    // ── The member's label of an instance, vouched by the bff ─────────────
    // `SetInstanceLabelAs(s principal, s instance, s label)`: the principal
    // first, as every `As` method has it. An implementation taking the
    // principal last reads "alice" as the instance id and answers InvalidId, so
    // the shape is pinned. A member's text reaches the core's own rule; a
    // non-member is refused and writes nothing.
    {
        std::fs::write(
            sys.join("instances.ini"),
            "[default]\nServerProfile = default\n\n[gpu-1]\nServerProfile = gpu-1\nLabel = GPU box\n",
        )
        .expect("instances.ini");
        std::fs::write(sys.join("server@default.ini"), ini).expect("server@default.ini");
        let record_of = |name: &str| std::fs::read_to_string(sys.join(name)).expect(name);

        let r = call(
            &client,
            "SetInstanceLabelAs",
            &("alice", "default", "  Coding box "),
        )
        .expect("SetInstanceLabelAs for a member");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert_eq!(
            record_of("instances.ini"),
            "[default]\nServerProfile = default\nLabel = Coding box\n\n[gpu-1]\nServerProfile = gpu-1\nLabel = GPU box\n",
            "a member's label lands, trimmed, and the other section is kept"
        );

        let e = call(
            &client,
            "SetInstanceLabelAs",
            &("bob", "default", "Office box"),
        )
        .expect_err("SetInstanceLabelAs for a non-member");
        assert_eq!(e.0, format!("{PREFIX}NotAuthorized"), "{e:?}");

        // The rule runs for the vouched caller as it does for a plain one: a
        // label the node already has, ignoring case, is refused.
        let e = call(
            &client,
            "SetInstanceLabelAs",
            &("alice", "default", "GPU BOX"),
        )
        .expect_err("a label gpu-1 already carries");
        assert_eq!(e.0, format!("{PREFIX}Invalid"), "{e:?}");
        assert!(
            e.1.contains("instance-label-taken"),
            "the refusal key travels in the message: {e:?}"
        );
        assert_eq!(
            record_of("instances.ini"),
            "[default]\nServerProfile = default\nLabel = Coding box\n\n[gpu-1]\nServerProfile = gpu-1\nLabel = GPU box\n",
            "the refused calls wrote nothing"
        );

        // The `As` spelling is the only one carrying a principal: the plain
        // verb takes two arguments, `(ss)`.
        let e = call(
            &client,
            "SetInstanceLabel",
            &("alice", "default", "Coding box"),
        )
        .expect_err("the plain verb with three arguments");
        assert!(
            !e.0.starts_with("org.privateai.Manager1."),
            "not the manager's error: {e:?}"
        );

        // The record as the phase's fixture has it, for the blocks after.
        std::fs::write(
            sys.join("instances.ini"),
            "[default]\nServerProfile = default\n",
        )
        .expect("restore the record");
    }
}

/// The node's server profiles over D-Bus (slice 14): the signatures of the three
/// verbs and their `As` forms, and the answers on the wire. `CreateServerProfile`
/// is `(ssq)` and its reply is the unit; a name that is anything already answers
/// the new `ServerProfileExists` with the name, and a rule's refusal carries its
/// encoded key, as a write's does. `DeleteServerProfile` is `(ss)`, its in-use
/// refusal the profile and the instance split by the separator. `ServerProfiles`
/// answers `a(ssqass)`, sorted, to a caller with no sender. A body that is not
/// the signature is zbus's own error, never one of the manager's, and writes
/// nothing.
#[cfg(test)]
pub(crate) fn manager_dbus_server_profiles_e2e() {
    use super::super::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
    use pai_core::checks::Refusal;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("system config dir");
    let default_ini = "[Server]\nPort = 8080\nHostname = 127.0.0.1\nTags = edge,v2\n";
    std::fs::write(sys.join("server@default.ini"), default_ini).expect("default profile");
    std::fs::write(
        sys.join("server@spare.ini"),
        "[Server]\nHostname = 127.0.0.1\n",
    )
    .expect("spare profile");
    std::fs::write(sys.join("server@X.ini"), "[Server]\nPort = 1\n").expect("bad name");
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n",
    )
    .expect("record");

    // Serve `core` peer to peer on a socket pair, the client stamping `sender`
    // when given: the bus would stamp it.
    let connect = |core: &Arc<Core>, sender: Option<&str>| -> (Connection, Connection) {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let iface = ManagerInterface::new(core.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let client = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        if let Some(name) = sender {
            client.inner().set_unique_name(name).expect("unique name");
        }
        (server.join().expect("server thread"), client)
    };
    let core = || -> Arc<Core> {
        Arc::new(
            Manager::new(
                FakeService::new(),
                FakeAuthority::new(true),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new()),
        )
    };
    // A method call: Ok(reply), or Err((error name, message)).
    fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<zbus::Message, (String, String)>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                zbus::Error::FDO(e) => {
                    use zbus::DBusError;
                    (
                        e.name().to_string(),
                        e.description().unwrap_or_default().to_string(),
                    )
                }
                other => panic!("{method}: not a method error reply: {other:?}"),
            })
    }
    fn body<T: for<'de> zbus::zvariant::DynamicDeserialize<'de>>(m: &zbus::Message) -> T {
        m.body().deserialize().expect("reply body")
    }
    let err_name = |kind: &str| format!("org.privateai.Manager1.Error.{kind}");
    let refusal = |key: &'static str, values: &[&str]| Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    };
    let profile_text = |name: &str| {
        std::fs::read_to_string(sys.join(format!("server@{name}.ini"))).expect("profile")
    };
    // A key of the `[Server]` section, counting only real keys: the render
    // leaves a commented hint line for a key the file does not set.
    let key_line = |text: &str, key: &str| -> bool {
        text.lines()
            .any(|line| line.trim_start().starts_with(&format!("{key} ")))
    };
    let listing = || -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&sys)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    };

    // ── A caller with no sender: the verbs refused, the list answered ─────
    {
        let c = core();
        let (_server, client) = connect(&c, None);
        let e = call(
            &client,
            "CreateServerProfile",
            &("llama.cpp", "db-1", 8123u16),
        )
        .expect_err("CreateServerProfile");
        assert_eq!(e.0, err_name("NotAuthorized"), "a create with no sender");
        let e = call(&client, "DeleteServerProfile", &("llama.cpp", "spare"))
            .expect_err("DeleteServerProfile");
        assert_eq!(e.0, err_name("NotAuthorized"), "a delete with no sender");
        assert!(
            !sys.join("server@db-1.ini").exists(),
            "the refused create wrote nothing"
        );
        assert!(
            sys.join("server@spare.ini").exists(),
            "the refused delete removed nothing"
        );

        let r = call(&client, "ServerProfiles", &()).expect("ServerProfiles with no sender");
        assert_eq!(
            r.body().signature().to_string(),
            "a(ssqass)",
            "an array of a struct of the id, the engine, a uint16, the tags and the instance"
        );
        assert_eq!(
            body::<Vec<(String, String, u16, Vec<String>, String)>>(&r),
            vec![
                (
                    "default".to_string(),
                    "llama.cpp".to_string(),
                    8080u16,
                    vec!["edge".to_string(), "v2".to_string()],
                    "default".to_string(),
                ),
                (
                    "spare".to_string(),
                    "llama.cpp".to_string(),
                    u16::try_from(pai_core::server_cfg::DEFAULT_PORT).expect("DEFAULT_PORT"),
                    Vec::new(),
                    String::new(),
                ),
            ],
            "sorted, the empty string for a profile no section names, and no row for \
             `server@X.ini`: a name the engine refuses is no profile"
        );
    }

    // ── An authorized caller: the verbs, their answers and their signatures ─
    {
        let c = core();
        let (_server, client) = connect(&c, Some(":1.42"));

        let r = call(
            &client,
            "CreateServerProfile",
            &("llama.cpp", "db-1", 8123u16),
        )
        .expect("CreateServerProfile of a new name");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert!(
            key_line(&profile_text("db-1"), "Port") && profile_text("db-1").contains("Port = 8123"),
            "the port of the call, in the file: {}",
            profile_text("db-1")
        );
        call(
            &client,
            "CreateServerProfile",
            &("llama.cpp", "zero-d", 0u16),
        )
        .expect("port 0");
        assert!(
            !key_line(&profile_text("zero-d"), "Port"),
            "port 0 on the wire leaves no Port key at all: {}",
            profile_text("zero-d")
        );

        let e = call(
            &client,
            "CreateServerProfile",
            &("llama.cpp", "db-1", 9001u16),
        )
        .expect_err("a second create of the same name");
        assert_eq!(e.0, err_name("ServerProfileExists"), "{e:?}");
        assert_eq!(e.1, "db-1", "the message names the profile");
        assert!(
            profile_text("db-1").contains("Port = 8123"),
            "and the file kept its bytes"
        );

        let e = call(&client, "CreateServerProfile", &("vllm", "db-2", 8123u16))
            .expect_err("an engine the manager does not serve");
        assert_eq!(e.0, err_name("Invalid"), "the engine, as a check's refusal");
        assert_eq!(
            Refusal::decode(&e.1),
            Some(refusal("unknown-engine", &["vllm"])),
            "{:?}",
            e.1
        );
        for name in ["../x", "X", "a_b", ""] {
            let e = call(
                &client,
                "CreateServerProfile",
                &("llama.cpp", name, 8123u16),
            )
            .expect_err("a name that is no profile");
            assert_eq!(e.0, err_name("Invalid"), "{name:?}");
            assert_eq!(
                Refusal::decode(&e.1),
                Some(refusal("server-profile-bad-id", &[name])),
                "{name:?}: {:?}",
                e.1
            );
        }
        assert!(
            !sys.join("server@db-2.ini").exists() && !sys.join("x.ini").exists(),
            "a refused create created nothing, and no path outside the engine's directory"
        );

        // The delete: in use, missing, unused.
        let e = call(&client, "DeleteServerProfile", &("llama.cpp", "default"))
            .expect_err("a profile a section names");
        assert_eq!(e.0, err_name("ServerProfileInUse"), "{e:?}");
        assert_eq!(
            e.1, "default\u{1f}default",
            "the profile and the instance, split by the separator Refusal::encode uses"
        );
        assert!(
            sys.join("server@default.ini").is_file(),
            "the file of an in-use profile is kept"
        );
        let e = call(&client, "DeleteServerProfile", &("llama.cpp", "nope"))
            .expect_err("a profile that is no file");
        assert_eq!(e.0, err_name("NoServerProfile"), "{e:?}");
        assert_eq!(e.1, "nope", "the message names the profile");
        call(&client, "DeleteServerProfile", &("llama.cpp", "db-1"))
            .expect("the delete of an unused profile");
        assert!(
            !sys.join("server@db-1.ini").exists(),
            "its file is gone: the create and the delete round-trip over the bus"
        );

        // The `As` forms are there, with the principal first, and gated: this
        // caller is not the bff's account.
        let e = call(
            &client,
            "CreateServerProfileAs",
            &("alice", "llama.cpp", "db-as", 8123u16),
        )
        .expect_err("CreateServerProfileAs from a caller that is not the bff");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        let e = call(
            &client,
            "DeleteServerProfileAs",
            &("alice", "llama.cpp", "spare"),
        )
        .expect_err("DeleteServerProfileAs from a caller that is not the bff");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        assert!(
            !sys.join("server@db-as.ini").exists() && sys.join("server@spare.ini").is_file(),
            "a refused `As` form writes and removes nothing"
        );

        // The signatures: no less, no more, and of the agreed types. zbus
        // answers a shape mismatch with its own error, never one of the
        // manager's.
        let before = listing();
        for e in [
            call(&client, "CreateServerProfile", &("llama.cpp", "db-3")).expect_err("one string"),
            call(
                &client,
                "CreateServerProfile",
                &("llama.cpp", "db-3", "8080"),
            )
            .expect_err("a string where a uint16 belongs"),
            call(
                &client,
                "CreateServerProfile",
                &("llama.cpp", "db-3", 8123u16, "more"),
            )
            .expect_err("four arguments"),
            call(&client, "DeleteServerProfile", &("llama.cpp",)).expect_err("one argument"),
            call(
                &client,
                "DeleteServerProfile",
                &("llama.cpp", "spare", "more"),
            )
            .expect_err("three arguments"),
            // `ServerProfiles` takes nothing, so an extra argument is no rule of
            // ours: zbus answers a 0-parameter method with an argument of its own
            // accord. The shape the design fixes is pinned where the list is
            // answered: a call of no argument, answering `a(ssqass)`.
            call(
                &client,
                "CreateServerProfileAs",
                &("alice", "llama.cpp", "db-3"),
            )
            .expect_err("the port missing"),
            call(
                &client,
                "DeleteServerProfileAs",
                &("alice", "llama.cpp", "spare", "more"),
            )
            .expect_err("four arguments"),
        ] {
            assert!(
                !e.0.starts_with("org.privateai.Manager1."),
                "not the manager's error: {e:?}"
            );
        }
        assert_eq!(listing(), before, "a call of the wrong shape wrote nothing");
    }
}

/// Creating and removing an instance over D-Bus (slice 16):
/// `CreateInstance(engine, id, serverProfile)` is `(sss)` and its reply the
/// unit, `RemoveInstance(id)` is `(s)` and its reply the unit, and their
/// `As` forms carry the principal first: `(ssss)` and `(ss)`. A rule's
/// refusal crosses as the keyed `Invalid` refusal, decoded to the key and
/// the id (`instance-bad-id`, `instance-exists`, `instance-protected`,
/// `instance-running`, `instance-no-model-profiles`); the older names keep
/// their own wire form (`NoServerProfile`, `ServerProfileInUse` with the
/// separator, `AddressInUse`, `NoInstance`, `InvalidId`). A body that is
/// not the signature is zbus's own error and writes nothing, and a caller
/// with no sender is refused.
#[cfg(test)]
pub(crate) fn manager_dbus_instance_crud_e2e() {
    use super::super::service::fakes::{
        FakeActionLog, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    use pai_core::checks::Refusal;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n\n[lan-2]\nServerProfile = lan-2\n",
    )
    .expect("record");
    for (name, port) in [
        ("default", 8080),
        ("lan-2", 8081),
        ("free", 8123),
        ("dupe", 8081),
    ] {
        std::fs::write(
            sys.join(format!("server@{name}.ini")),
            format!("[Server]\nPort = {port}\nHostname = 127.0.0.1\n"),
        )
        .expect("profile");
    }
    std::fs::write(
        sys.join("server@badhost.ini"),
        "[Server]\nPort = 8124\nHostname = nowhere.invalid\n",
    )
    .expect("profile");
    // The instance profiles (IP4b: the create's third name is one of these, and
    // its section names the server profile the new instance runs).
    std::fs::write(
        sys.join("instance-profiles.ini"),
        "[default]\nServerProfile = default\n\n[lan-2]\nServerProfile = lan-2\n\n\
         [free]\nServerProfile = free\n\n[dupe]\nServerProfile = dupe\n\n\
         [badhost]\nServerProfile = badhost\n",
    )
    .expect("instance-profiles.ini");
    std::fs::write(
        sys.join("models.ini"),
        "[*]\non = true\n\n[qwen]\nmodel = qwen.gguf\n",
    )
    .expect("pool");
    for id in ["default", "lan-2"] {
        std::fs::write(
            sys.join(format!("models@{id}.ini")),
            "[*]\non = true\n\n[qwen]\nmodel = qwen.gguf\n",
        )
        .expect("render");
    }

    let connect = |core: &Arc<Core>, sender: Option<&str>| -> (Connection, Connection) {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let iface = ManagerInterface::new(core.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let client = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        if let Some(name) = sender {
            client.inner().set_unique_name(name).expect("unique name");
        }
        (server.join().expect("server thread"), client)
    };
    // The GPU pool the render's memory check measures against: a create renders
    // the new instance, and a check that measures a card pool probes the engine.
    // The cards are roomy: these phases are about the verbs, not about memory.
    let gpus = || crate::manager::service::fakes::FakeGpus::new(&[("CUDA0", 400_000)]);
    let core = || -> Arc<Core> {
        Arc::new(
            Manager::new(
                // The units seen stopped: a remove refuses a running instance,
                // and these phases are about the verbs, not about the state.
                FakeService::new().stopped(),
                FakeAuthority::new(true),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_gpus(gpus()),
        )
    };
    // The bff's own account, vouching for a member of `pai`.
    let core_bff = || -> Arc<Core> {
        Arc::new(
            Manager::new(
                FakeService::new().stopped(),
                FakeAuthority::new(true).bff(&Caller(":1.9".into())),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_gpus(gpus())
            .with_passwords(FakePasswords::new())
            .with_log(FakeActionLog::new()),
        )
    };
    fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<zbus::Message, (String, String)>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                zbus::Error::FDO(e) => {
                    use zbus::DBusError;
                    (
                        e.name().to_string(),
                        e.description().unwrap_or_default().to_string(),
                    )
                }
                other => panic!("{method}: not a method error reply: {other:?}"),
            })
    }
    fn body<T: for<'de> zbus::zvariant::DynamicDeserialize<'de>>(m: &zbus::Message) -> T {
        m.body().deserialize().expect("reply body")
    }
    let err_name = |kind: &str| format!("org.privateai.Manager1.Error.{kind}");
    let refusal = |key: &'static str, values: &[&str]| Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    };
    let record = || std::fs::read_to_string(sys.join("instances.ini")).expect("record");
    let listing = || -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&sys)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    };

    // ── A caller with no sender ───────────────────────────────────────
    {
        let c = core();
        let (_server, client) = connect(&c, None);
        let e = call(
            &client,
            "CreateInstance",
            &("llama.cpp", "free", "", "", 0u16),
        )
        .expect_err("CreateInstance with no sender");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        let e = call(&client, "RemoveInstance", &("lan-2",)).expect_err("no sender");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        assert!(
            record().contains("[lan-2]") && !sys.join("models@db-1.ini").exists(),
            "a caller with no sender wrote and removed nothing"
        );
    }

    // ── An authorized caller: the verbs, their answers, their shapes ───
    {
        let c = core();
        let (_server, client) = connect(&c, Some(":1.42"));

        let r = call(
            &client,
            "CreateInstance",
            &("llama.cpp", "free", "", "", 0u16),
        )
        .expect("CreateInstance of a new instance");
        assert_eq!(
            r.body().signature().to_string(),
            "(sq)",
            "the reply is the drawn id beside the port the create proposed (UL1b): \
             a string and a uint16"
        );
        let (id, port) = body::<(String, u16)>(&r);
        assert_eq!(
            port, 23620,
            "the first free port of the range, from 23620 on"
        );
        assert_eq!(
            record(),
            format!(
                "[default]\nServerProfile = default\n\n[lan-2]\nServerProfile = lan-2\n\
                 [{id}]\nInstanceProfile = free\nPort = {port}\nEngine = llama.cpp\n\
                 Bind = localhost\nDynamicPort = true\n"
            ),
            "the record gained the section naming the instance profile the create was \
             given (IP4b), the port the create proposed (IP3A: the first free one at or \
             above 23620, this node's instances sitting on 8080 and 8081 and the web \
             service on 8590), and the engine the drawn id runs (UL1b)"
        );
        assert!(
            sys.join(format!("models@{id}.ini")).is_file(),
            "and the render the launch reads"
        );

        let after_create = record();
        let files_after_create = listing();

        // The refusals the drawn create can answer: the id is drawn after every
        // check, so the caller's id rules (`instance-exists`, `instance-bad-id`)
        // are no call of this verb.
        for (body, kind, want, why) in [
            (
                ("vllm", "free", "", "", 0u16),
                "Invalid",
                Some(refusal("unknown-engine", &["vllm"])),
                "an engine the manager does not serve",
            ),
            (
                ("llama.cpp", "gone", "", "", 0u16),
                "NoInstanceProfile",
                None,
                "no instance profile of that name",
            ),
            (
                ("llama.cpp", "lan-2", "", "", 0u16),
                "ServerProfileInUse",
                None,
                "the profile an instance runs",
            ),
            (
                ("llama.cpp", "dupe", "", "", 0u16),
                "AddressInUse",
                None,
                "the address of another instance",
            ),
            (
                ("llama.cpp", "badhost", "", "", 0u16),
                "UnresolvableHost",
                None,
                "a host that does not resolve",
            ),
        ] {
            let e = call(&client, "CreateInstance", &body).expect_err(why);
            assert_eq!(e.0, err_name(kind), "{why}: {e:?}");
            if let Some(want) = want {
                assert_eq!(
                    Refusal::decode(&e.1),
                    Some(want),
                    "{why}: the refusal crosses encoded: {:?}",
                    e.1
                );
            }
        }
        assert_eq!(
            record(),
            after_create,
            "every refused create left the record as it was, the proposed port \
             included"
        );
        assert_eq!(
            listing(),
            files_after_create,
            "every refused create wrote no file"
        );

        // The remove, of a unit seen stopped.
        let r = call(&client, "RemoveInstance", &(id.as_str(),)).expect("RemoveInstance");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert!(
            !record().contains(&format!("[{id}]"))
                && !sys.join(format!("models@{id}.ini")).exists(),
            "the section and the render are gone"
        );
        for (id, kind, want, why) in [
            ("nope", "NoInstance", None, "an id the record has not"),
            ("../x", "InvalidId", None, "an id the rule refuses"),
        ] {
            let e = call(&client, "RemoveInstance", &(id,)).expect_err(why);
            assert_eq!(e.0, err_name(kind), "{why}: {e:?}");
            if let Some(want) = want {
                assert_eq!(Refusal::decode(&e.1), Some(want), "{why}: {:?}", e.1);
            }
        }
        assert!(
            record().contains("[default]") && record().contains("[lan-2]"),
            "a refused remove removed no section"
        );

        // The `As` forms are there, with the principal first, and gated:
        // this caller is not the bff's account.
        let before_as = listing();
        let e = call(
            &client,
            "CreateInstanceAs",
            &("alice", "llama.cpp", "free", "", "", 0u16),
        )
        .expect_err("CreateInstanceAs from a caller that is not the bff");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        let e = call(&client, "RemoveInstanceAs", &("alice", "lan-2"))
            .expect_err("RemoveInstanceAs from a caller that is not the bff");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        assert_eq!(
            listing(),
            before_as,
            "a refused `As` form wrote and removed nothing"
        );

        // The signatures: no less, no more, and of the agreed types.
        let before = listing();
        for e in [
            call(&client, "CreateInstance", &("llama.cpp", "free", "", ""))
                .expect_err("a body of (ssss)"),
            call(
                &client,
                "CreateInstance",
                &("llama.cpp", "free", "", "", 0u16, "more"),
            )
            .expect_err("a body of (ssssq) plus one"),
            call(&client, "CreateInstance", &(8080u16, "free", "", "", 0u16))
                .expect_err("a uint16 where the engine belongs"),
            call(&client, "RemoveInstance", &()).expect_err("no argument"),
            call(&client, "RemoveInstance", &("lan-2", "more")).expect_err("a body of (ss)"),
            call(
                &client,
                "CreateInstanceAs",
                &("alice", "llama.cpp", "free", "", ""),
            )
            .expect_err("the port missing"),
            call(&client, "RemoveInstanceAs", &("alice",)).expect_err("the id missing"),
        ] {
            assert!(
                !e.0.starts_with("org.privateai.Manager1."),
                "not the manager's error: {e:?}"
            );
        }
        assert_eq!(listing(), before, "a call of the wrong shape wrote nothing");
    }

    // ── The state is asked first ──────────────────────────────────────
    {
        let mut service = FakeService::new();
        service.state = super::super::service::UnitState::Active;
        let c = Arc::new(
            Manager::new(service, FakeAuthority::new(true), FakeResolver::lan())
                .with_group(FakeGroup::new()),
        );
        let (_server, client) = connect(&c, Some(":1.42"));
        let e = call(&client, "RemoveInstance", &("lan-2",)).expect_err("a running instance");
        assert_eq!(e.0, err_name("Invalid"), "{e:?}");
        assert_eq!(
            Refusal::decode(&e.1),
            Some(refusal("instance-running", &["lan-2"])),
            "the running instance's refusal: {:?}",
            e.1
        );
        assert!(
            record().contains("[lan-2]") && sys.join("models@lan-2.ini").is_file(),
            "nothing removed"
        );
    }

    // ── The `As` forms, answered to the bff's account ─────────────────
    {
        let c = core_bff();
        let (_server, client) = connect(&c, Some(":1.9"));
        let r = call(
            &client,
            "CreateInstanceAs",
            &("alice", "llama.cpp", "free", "", "", 0u16),
        )
        .expect("CreateInstanceAs for a member of pai");
        let (created, _) = body::<(String, u16)>(&r);
        assert!(
            record().contains(&format!("[{created}]"))
                && sys.join(format!("models@{created}.ini")).is_file(),
            "the create for the principal wrote"
        );
        call(&client, "RemoveInstanceAs", &("alice", created.as_str()))
            .expect("RemoveInstanceAs for a member of pai");
        assert!(
            !record().contains(&format!("[{created}]"))
                && !sys.join(format!("models@{created}.ini")).exists(),
            "and its remove, for the principal, undid it"
        );
        let e = call(
            &client,
            "CreateInstanceAs",
            &("bob", "llama.cpp", "free", "", "", 0u16),
        )
        .expect_err("a principal outside pai");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        let e = call(&client, "RemoveInstanceAs", &("bob", "lan-2"))
            .expect_err("a principal outside pai");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        assert!(
            record().contains("[lan-2]"),
            "and nothing was written for them"
        );
    }
}

/// The instance profile verbs over D-Bus (IP3a, `ARCHITECTURE.md` "Instance
/// profiles", slice IP3 part a): the wire shapes, the answers and the bytes they
/// leave. `InstanceProfiles` is `()` answering `a(ssas)`: the id, the server
/// profile and the entries, in the file's order, and no revision (the pool is
/// one text, so only one read carries it). `GetInstanceProfile` is `(s)`
/// answering `(sass)`: the server profile, the entries and the revision, the
/// text of `instance-profiles.ini` the read returned. `CreateInstanceProfile` is
/// `(ss)` (the id and the server profile it runs), `AddInstanceProfileModel` and
/// `RemoveInstanceProfileModel` are `(ss)`, `DeleteInstanceProfile` is `(s)`,
/// `SetInstanceProfile` is `(sss)` (the instance, the profile, the revision) and
/// `SetInstanceAddress` is `(ssss)` (the instance, the host, the port as text,
/// the revision): every write's reply is the unit. Their `As` forms carry the
/// principal first and are answered only to the bff's account. The refusals on
/// the wire: `InstanceProfileExists` with the name, `InstanceProfileInUse` with
/// the profile and the instance split by the separator, `NoInstanceProfile` with
/// the name, `NoServerProfile`, `NoInstance`, `Changed`, `AddressInUse` with who
/// holds the address, and `Invalid` with the encoded key
/// (`instance-profile-bad-id`, `no-model-profile-named`,
/// `not-whole-number-in-range`). A body that is not the signature is zbus's own
/// error and writes nothing, and a caller with no sender is refused.
#[cfg(test)]
pub(crate) fn manager_dbus_ip3a_instance_profiles_e2e() {
    use super::super::service::fakes::{
        FakeActionLog, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    use super::super::service::real_model_files;
    use pai_core::checks::Refusal;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let pool_seed = "[default]\nServerProfile = default\n\n[default/alpha]\nsame-as = alpha\ndevice = cuda0\n\n[lab]\nServerProfile = lab\n\n[lab/alpha]\nsame-as = alpha\n\n[unassigned]\nServerProfile = default\n";
    let record_seed = "[default]\nInstanceProfile = default\nHostname = 127.0.0.1\nPort = 23620\n\n[lab]\nInstanceProfile = lab\nHostname = 0.0.0.0\nPort = 8681\n";
    std::fs::write(sys.join("instance-profiles.ini"), pool_seed).expect("pool");
    std::fs::write(sys.join("instances.ini"), record_seed).expect("record");
    std::fs::write(
        sys.join("server@default.ini"),
        "[Server]\nPort = 23620\nHostname = 127.0.0.1\nModelsMax = 3\n",
    )
    .expect("server@default.ini");
    std::fs::write(
        sys.join("server@lab.ini"),
        "[Server]\nPort = 8681\nHostname = 0.0.0.0\n",
    )
    .expect("server@lab.ini");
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

    // Serve `core` peer to peer on a socket pair, the client stamping `sender`.
    let connect = |core: &Arc<Core>, sender: Option<&str>| -> (Connection, Connection) {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let iface = ManagerInterface::new(core.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let client = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        if let Some(name) = sender {
            client.inner().set_unique_name(name).expect("unique name");
        }
        (server.join().expect("server thread"), client)
    };
    let core = || -> Arc<Core> {
        Arc::new(
            Manager::new(
                FakeService::new(),
                FakeAuthority::new(true),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new()),
        )
    };
    // The bff's own account, vouching for a member of `pai`.
    let core_bff = || -> Arc<Core> {
        Arc::new(
            Manager::new(
                FakeService::new(),
                FakeAuthority::new(true).bff(&Caller(":1.9".into())),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_passwords(FakePasswords::new())
            .with_log(FakeActionLog::new()),
        )
    };
    fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<zbus::Message, (String, String)>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                zbus::Error::FDO(e) => {
                    use zbus::DBusError;
                    (
                        e.name().to_string(),
                        e.description().unwrap_or_default().to_string(),
                    )
                }
                other => panic!("{method}: not a method error reply: {other:?}"),
            })
    }
    fn body<T: for<'de> zbus::zvariant::DynamicDeserialize<'de>>(m: &zbus::Message) -> T {
        m.body().deserialize().expect("reply body")
    }
    let err_name = |kind: &str| format!("org.privateai.Manager1.Error.{kind}");
    let refusal = |key: &'static str, values: &[&str]| Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    };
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
    type Rows = Vec<(String, String, Vec<String>)>;
    let rows = |c: &Connection| -> Rows {
        body::<Rows>(&call(c, "InstanceProfiles", &()).expect("InstanceProfiles"))
    };
    // The ids the create below draws, for the later blocks to name.
    let mut drawn: Vec<(String, u16)> = Vec::new();

    // ── A caller with no sender: every verb is a configure write ───────────
    {
        let c = core();
        let (_server, client) = connect(&c, None);
        for e in [
            call(&client, "InstanceProfiles", &()).expect_err("InstanceProfiles"),
            call(&client, "GetInstanceProfile", &("default",)).expect_err("GetInstanceProfile"),
            call(&client, "CreateInstanceProfile", &("edge", "lab"))
                .expect_err("CreateInstanceProfile"),
            call(&client, "DeleteInstanceProfile", &("edge",)).expect_err("DeleteInstanceProfile"),
            call(
                &client,
                "AddInstanceProfileShadow",
                &("default", "beta", "beta", "", ""),
            )
            .expect_err("AddInstanceProfileShadow"),
            call(&client, "RemoveInstanceProfileModel", &("default", "beta"))
                .expect_err("RemoveInstanceProfileModel"),
            call(&client, "SetInstanceProfile", &("lab", "default", "REV"))
                .expect_err("SetInstanceProfile"),
            call(
                &client,
                "SetInstanceAddress",
                &("lab", "127.0.0.1", "8595", "REV"),
            )
            .expect_err("SetInstanceAddress"),
        ] {
            assert_eq!(e.0, err_name("NotAuthorized"), "no sender: {e:?}");
        }
        assert_eq!(
            (pool(), record()),
            (pool_seed.to_string(), record_seed.to_string()),
            "a caller with no sender wrote nothing"
        );
    }

    // ── An authorized caller: the shapes, the answers, the bytes ───────────
    {
        let c = core();
        let (_server, client) = connect(&c, Some(":1.42"));

        let r = call(&client, "InstanceProfiles", &()).expect("InstanceProfiles");
        assert_eq!(
            r.body().signature().to_string(),
            "a(ssas)",
            "an array of the id, the server profile and the entries: no revision, \
             the pool is one text"
        );
        assert_eq!(
            body::<Rows>(&r),
            vec![
                (
                    "default".to_string(),
                    "default".to_string(),
                    vec!["alpha".to_string()]
                ),
                (
                    "lab".to_string(),
                    "lab".to_string(),
                    vec!["alpha".to_string()]
                ),
                ("unassigned".to_string(), "default".to_string(), Vec::new()),
            ],
            "in the file's order, each entry section a model of its profile"
        );

        let r = call(&client, "GetInstanceProfile", &("default",)).expect("GetInstanceProfile");
        assert_eq!(
            r.body().signature().to_string(),
            "(sass)",
            "the server profile, the entries and the revision"
        );
        assert_eq!(
            body::<(String, Vec<String>, String)>(&r),
            (
                "default".to_string(),
                vec!["alpha".to_string()],
                pool_seed.to_string()
            ),
            "the revision is the text of `instance-profiles.ini` the read returned"
        );
        let e = call(&client, "GetInstanceProfile", &("nope",))
            .expect_err("GetInstanceProfile of no profile");
        assert_eq!(e.0, err_name("NoInstanceProfile"), "{e:?}");
        assert_eq!(e.1, "nope", "the refusal names the profile");

        // The create: the refusals first, the pool untouched.
        let e = call(&client, "CreateInstanceProfile", &("Bad Id", "lab"))
            .expect_err("an id the rule refuses");
        assert_eq!(e.0, err_name("Invalid"), "{e:?}");
        assert_eq!(
            Refusal::decode(&e.1),
            Some(refusal("instance-profile-bad-id", &["Bad Id"])),
            "the keyed refusal: {:?}",
            e.1
        );
        let e = call(&client, "CreateInstanceProfile", &("default", "lab"))
            .expect_err("a name the pool has");
        assert_eq!(e.0, err_name("InstanceProfileExists"), "{e:?}");
        assert_eq!(e.1, "default", "the refusal names the profile");
        let e = call(&client, "CreateInstanceProfile", &("edge", "nope"))
            .expect_err("no server profile of that name");
        assert_eq!(e.0, err_name("NoServerProfile"), "{e:?}");
        assert_eq!(
            pool(),
            pool_seed.to_string(),
            "every refused create wrote the pool"
        );

        let r = call(&client, "CreateInstanceProfile", &("edge", "lab"))
            .expect("CreateInstanceProfile of a new name");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert_eq!(
            pool(),
            pai_core::instance_profiles::add_profile(pool_seed, "edge", "lab"),
            "the section is appended, every byte before it the file's own"
        );
        assert_eq!(record(), record_seed, "the create writes no record");

        // The entry add and remove.
        let e = call(
            &client,
            "AddInstanceProfileShadow",
            &("nope", "alpha", "alpha", "", ""),
        )
        .expect_err("an entry of no profile");
        assert_eq!(e.0, err_name("NoInstanceProfile"), "{e:?}");
        let e = call(
            &client,
            "AddInstanceProfileShadow",
            &("default", "nope", "nope", "", ""),
        )
        .expect_err("an entry of no model profile");
        assert_eq!(e.0, err_name("Invalid"), "{e:?}");
        assert_eq!(
            Refusal::decode(&e.1),
            Some(refusal("no-model-profile-named", &["nope"])),
            "the keyed refusal: {:?}",
            e.1
        );
        let before = pool();
        let r = call(
            &client,
            "AddInstanceProfileShadow",
            &("default", "beta", "beta", "", ""),
        )
        .expect("AddInstanceProfileShadow of beta");
        // STEP 31: the Shadow add answers the new id and the affected answer
        // (`(sa{sv})`: the apply's `running` and `notConverged`), not the answer
        // object of the retired add.
        assert_eq!(
            r.body().signature().to_string(),
            "(sa{sv})",
            "the Shadow add answers its id and the affected answer"
        );
        let (beta, _running): (
            String,
            std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        ) = r.body().deserialize().expect("the Shadow's id decodes");
        assert!(
            pool().starts_with(&before)
                && pai_core::instance_profiles::shadows_of(&pool(), "beta")
                    .contains(&("default".to_string(), beta.clone())),
            "the Shadow is appended under the id the add drew, every byte before it the file's own"
        );
        let render = std::fs::read_to_string(sys.join("models@default.ini")).expect("render");
        assert!(
            sections(&render).contains(&"beta".to_string()),
            "the entry add re-renders the instance with the model: {:?}",
            sections(&render)
        );
        let before = pool();
        call(&client, "RemoveInstanceProfileModel", &("default", "alpha"))
            .expect("RemoveInstanceProfileModel of alpha");
        assert_eq!(
            pool(),
            pai_core::ini::text::delete_section(&before, "default/alpha")
                .expect("the entry the pool held"),
            "the entry section is cut out, every other byte kept"
        );
        assert!(
            pool().contains(&format!("[default/{beta}]")),
            "the removal leaves the profile's other entries: {}",
            pool()
        );

        // `SetInstanceProfile`: the record's pointer, the pool's text as revision.
        let rev = pool();
        let e = call(
            &client,
            "SetInstanceProfile",
            &("ghost", "default", rev.as_str()),
        )
        .expect_err("an instance the record has no section for");
        assert_eq!(e.0, err_name("NoInstance"), "{e:?}");
        let e = call(
            &client,
            "SetInstanceProfile",
            &("lab", "nope", rev.as_str()),
        )
        .expect_err("a profile the pool has no section for");
        assert_eq!(e.0, err_name("NoInstanceProfile"), "{e:?}");
        let e = call(
            &client,
            "SetInstanceProfile",
            &("lab", "default", "STALE TEXT"),
        )
        .expect_err("a revision the pool no longer holds");
        assert_eq!(e.0, err_name("Changed"), "{e:?}");
        assert_eq!(
            record(),
            record_seed,
            "every refused switch wrote no record"
        );
        call(
            &client,
            "SetInstanceProfile",
            &("lab", "default", rev.as_str()),
        )
        .expect("SetInstanceProfile of lab");
        let rec = record();
        assert_eq!(
            (
                key_of(&rec, "lab", "InstanceProfile").as_deref(),
                key_of(&rec, "lab", "Port").as_deref(),
                key_of(&rec, "default", "InstanceProfile").as_deref(),
            ),
            (Some("default"), Some("8681"), Some("default")),
            "the section names the new profile, its address and every other \
             section kept"
        );
        assert_eq!(pool(), rev, "the switch never writes the pool");

        // `SetInstanceAddress`: the record's address, the record's text as revision.
        let e = call(
            &client,
            "SetInstanceAddress",
            &("ghost", "127.0.0.1", "8595", rec.as_str()),
        )
        .expect_err("an instance the record has no section for");
        assert_eq!(e.0, err_name("NoInstance"), "{e:?}");
        let e = call(
            &client,
            "SetInstanceAddress",
            &("default", "127.0.0.1", "8595", "STALE TEXT"),
        )
        .expect_err("a revision the record no longer holds");
        assert_eq!(e.0, err_name("Changed"), "{e:?}");
        for e in [
            call(&client, "SetInstanceAddress", &("default",)).expect_err("three strings"),
            call(
                &client,
                "SetInstanceAddress",
                &("default", "127.0.0.1", 8595u16, rec.as_str()),
            )
            .expect_err("a uint16 where the port text belongs"),
            call(
                &client,
                "SetInstanceAddress",
                &("default", "127.0.0.1", "8595", 8595u32),
            )
            .expect_err("a number where the revision belongs"),
        ] {
            assert!(
                !e.0.starts_with("org.privateai.Manager1."),
                "the port travels as text: a shape mismatch is zbus's own error, \
                 not one of the manager's: {e:?}"
            );
        }
        assert_eq!(
            record(),
            rec,
            "a body the method does not take writes nothing"
        );
        let e = call(
            &client,
            "SetInstanceAddress",
            &("default", "127.0.0.1", "not-a-port", rec.as_str()),
        )
        .expect_err("a port that is no number");
        assert_eq!(e.0, err_name("Invalid"), "{e:?}");
        let r = Refusal::decode(&e.1).expect("the keyed refusal");
        assert_eq!(r.key, "not-whole-number-in-range", "{r:?}");
        assert_eq!(
            (
                r.values.first().map(String::as_str),
                r.values.get(1).map(String::as_str)
            ),
            (Some("Port"), Some("not-a-port")),
            "the refusal names the key and the value: {r:?}"
        );
        let e = call(
            &client,
            "SetInstanceAddress",
            &("default", "127.0.0.1", "8681", rec.as_str()),
        )
        .expect_err("the address another instance holds (`lab` binds 0.0.0.0:8681)");
        assert_eq!(e.0, err_name("AddressInUse"), "{e:?}");
        assert_eq!(
            e.1, "llama.cpp :8681",
            "the refusal names who holds it, by its display name"
        );
        let e = call(
            &client,
            "SetInstanceAddress",
            &("default", "127.0.0.1", "8590", rec.as_str()),
        )
        .expect_err("the web service's address");
        assert_eq!(e.0, err_name("AddressInUse"), "{e:?}");
        assert_eq!(e.1, "private-ai-bff", "named as its own");
        assert_eq!(record(), rec, "every refused address wrote no record");
        call(
            &client,
            "SetInstanceAddress",
            &("default", "127.0.0.1", "8595", rec.as_str()),
        )
        .expect("SetInstanceAddress of a free port");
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

        // The delete: the profile an instance runs first.
        let e = call(&client, "DeleteInstanceProfile", &("nope",))
            .expect_err("a profile the pool has no section for");
        assert_eq!(e.0, err_name("NoInstanceProfile"), "{e:?}");
        assert_eq!(e.1, "nope", "the refusal names the profile");
        let e = call(&client, "DeleteInstanceProfile", &("default",))
            .expect_err("the profile an instance runs");
        assert_eq!(e.0, err_name("InstanceProfileInUse"), "{e:?}");
        let parts = e.1.split('\u{1f}').collect::<Vec<_>>();
        assert_eq!(
            (parts.first().copied(), parts.get(1).copied()),
            (Some("default"), Some("llama.cpp :8595")),
            "the profile and the instance that runs it, split by the separator: {e:?}"
        );
        let e = call(&client, "DeleteInstanceProfile", &("lab",))
            .expect_err("the profile `lab` runs: `default`, the one above");
        assert_eq!(e.0, err_name("InstanceProfileInUse"), "{e:?}");
        assert_eq!(
            e.1.split('\u{1f}').collect::<Vec<_>>(),
            ["default", "llama.cpp :8681"],
            "the refusal names the instance the record points at `default`"
        );
        let before = pool();
        let rec_before = record();
        call(&client, "DeleteInstanceProfile", &("unassigned",))
            .expect("DeleteInstanceProfile of a profile nobody runs");
        assert_eq!(
            pool(),
            pai_core::ini::text::delete_section(&before, "unassigned")
                .expect("the profile the pool held"),
            "the section is cut out, every other byte kept"
        );
        assert_eq!(record(), rec_before, "the delete writes no record");
        assert!(
            rows(&client).iter().all(|r| r.0 != "unassigned"),
            "the list no longer answers the removed profile: {:?}",
            rows(&client)
        );

        // `CreateInstance` proposes the port: `default` sits on 8595 (moved
        // above) and `lab` on 8681, so the first free port of the range, from 23620 on is
        // 23620, and the next create takes the next free one.
        let r = call(
            &client,
            "CreateInstance",
            &("llama.cpp", "lab", "", "", 0u16),
        )
        .expect("CreateInstance of a new instance");
        drawn.push(body::<(String, u16)>(&r));
        assert_eq!(
            key_of(&record(), &drawn[0].0, "Port").as_deref(),
            Some("23620"),
            "the record's section carries the proposed port"
        );
        assert_eq!(
            key_of(&record(), &drawn[0].0, "Hostname").as_deref(),
            None,
            "the create names no host: the profile's bind stands"
        );
        let r = call(
            &client,
            "CreateInstance",
            &("llama.cpp", "lab", "", "", 0u16),
        )
        .expect("the second create");
        drawn.push(body::<(String, u16)>(&r));
        assert_eq!(
            key_of(&record(), &drawn[1].0, "Port").as_deref(),
            Some("23621"),
            "the second create is given the next free port, not 23620 again"
        );
    }

    // ── The `As` forms, answered to the bff's account ──────────────────────
    {
        let c = core_bff();
        let (_server, client) = connect(&c, Some(":1.9"));

        call(
            &client,
            "CreateInstanceProfileAs",
            &("alice", "edge-as", "lab"),
        )
        .expect("CreateInstanceProfileAs for a member of pai");
        assert!(
            pool().contains("[edge-as]"),
            "the member's create wrote: {}",
            pool()
        );
        let r = call(&client, "GetInstanceProfileAs", &("alice", "edge-as"))
            .expect("GetInstanceProfileAs");
        assert_eq!(
            r.body().signature().to_string(),
            "(sass)",
            "the `As` read answers the same shape"
        );
        let (gamma, _): (
            String,
            std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        ) = call(
            &client,
            "AddInstanceProfileShadowAs",
            &("alice", "edge-as", "gamma", "gamma", "", ""),
        )
        .expect("AddInstanceProfileShadowAs")
        .body()
        .deserialize()
        .expect("the Shadow's id decodes");
        assert!(
            pool().contains(&format!("[edge-as/{gamma}]")),
            "the member's entry add wrote: {}",
            pool()
        );

        // The instance switched onto the member's profile: deleting it is now
        // the in-use refusal, and the address verb answers through `As`.
        let rev = pool();
        call(
            &client,
            "SetInstanceProfileAs",
            &("alice", "lab", "edge-as", rev.as_str()),
        )
        .expect("SetInstanceProfileAs");
        assert_eq!(
            key_of(&record(), "lab", "InstanceProfile").as_deref(),
            Some("edge-as"),
            "the member's switch wrote the record"
        );
        let e = call(&client, "DeleteInstanceProfileAs", &("alice", "edge-as"))
            .expect_err("the profile the instance now runs");
        assert_eq!(e.0, err_name("InstanceProfileInUse"), "{e:?}");
        assert_eq!(
            e.1.split('\u{1f}').collect::<Vec<_>>(),
            ["edge-as", "llama.cpp :8681"],
            "the refusal names the instance's display, the one that runs it"
        );
        call(
            &client,
            "SetInstanceAddressAs",
            &("alice", "lab", "127.0.0.1", "8699", record().as_str()),
        )
        .expect("SetInstanceAddressAs");
        assert_eq!(
            (
                key_of(&record(), "lab", "Hostname").as_deref(),
                key_of(&record(), "lab", "Port").as_deref()
            ),
            (Some("127.0.0.1"), Some("8699")),
            "the member's address write wrote the record"
        );
        assert_eq!(
            key_of(&record(), &drawn[0].0, "Port").as_deref(),
            Some("23620"),
            "and leaves every other section alone"
        );
        for e in [
            call(
                &client,
                "RemoveInstanceProfileModelAs",
                &("bob", "edge-as", "gamma"),
            )
            .expect_err("RemoveInstanceProfileModelAs for a principal outside pai"),
            call(&client, "DeleteInstanceProfileAs", &("bob", "edge-as"))
                .expect_err("DeleteInstanceProfileAs for a principal outside pai"),
        ] {
            assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        }
        assert!(
            pool().contains(&format!("[edge-as/{gamma}]")),
            "nothing was written for a principal outside pai: {}",
            pool()
        );
    }

    // ── A caller that is not the bff: the `As` forms are refused ───────────
    {
        let c = core();
        let (_server, client) = connect(&c, Some(":1.42"));
        let before = pool();
        for e in [
            call(
                &client,
                "CreateInstanceProfileAs",
                &("alice", "edge-x", "lab"),
            )
            .expect_err("CreateInstanceProfileAs not from the bff"),
            call(&client, "DeleteInstanceProfileAs", &("alice", "edge-as"))
                .expect_err("DeleteInstanceProfileAs not from the bff"),
            call(
                &client,
                "AddInstanceProfileShadowAs",
                &("alice", "default", "beta", "beta", "", ""),
            )
            .expect_err("AddInstanceProfileShadowAs not from the bff"),
            call(
                &client,
                "RemoveInstanceProfileModelAs",
                &("alice", "default", "beta"),
            )
            .expect_err("RemoveInstanceProfileModelAs not from the bff"),
            call(
                &client,
                "SetInstanceProfileAs",
                &("alice", "lab", "default", "x"),
            )
            .expect_err("SetInstanceProfileAs not from the bff"),
            call(
                &client,
                "SetInstanceAddressAs",
                &("alice", "lab", "127.0.0.1", "8699", "x"),
            )
            .expect_err("SetInstanceAddressAs not from the bff"),
            call(&client, "InstanceProfilesAs", &("alice",))
                .expect_err("InstanceProfilesAs not from the bff"),
            call(&client, "GetInstanceProfileAs", &("alice", "default"))
                .expect_err("GetInstanceProfileAs not from the bff"),
        ] {
            assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        }
        assert_eq!(pool(), before, "a caller that is not the bff wrote nothing");
    }
}

/// Creating and deleting a model profile over D-Bus (slice MP1, its rules of
/// IP3b): `CreateModelProfile(s profile, s from, a(ss) values)` and its `As`
/// form with the principal first, `(sssa(ss))`; `DeleteModelProfile(s profile)`
/// and `DeleteModelProfileAs(ss)`, whose reply is the apply's rows (IP4a). The
/// create's reply is the unit: it writes the pool and joins no entry, so it
/// moves no render; a model an entry lists is not free. A rule's refusal
/// crosses as the keyed `Invalid` (decoded to
/// `model-profile-name-taken`, `invalid-model-profile-id`,
/// `model-profile-bad-source`, `model-profile-bad-text`,
/// `model-profile-assigned`, `no-model-profile-named`), the guard's refusal as
/// `NotAuthorized`. A body that is not the signature is zbus's own error and
/// writes nothing, and a caller with no sender is refused.
#[cfg(test)]
pub(crate) fn manager_dbus_model_profiles_e2e() {
    use super::super::service::fakes::render_bound;
    use super::super::service::fakes::{
        FakeActionLog, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    use super::super::service::real_model_files;
    use pai_core::checks::Refusal;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    // The record: two instances, both running the instance profile `gpu`.
    const RECORD: &str = "[default]\nInstanceProfile = gpu\nPort = 8080\n\n[lan-2]\nInstanceProfile = gpu\nPort = 8081\n";
    // The instance profiles: the entries ARE the model list. `gpu` lists two of
    // the pool's models, each in the other letter case; `plain` lists none.
    const PROFILES: &str = "[gpu]\nServerProfile = gpu\n\n[gpu/On-One]\nsame-as = On-One\n\n[gpu/TWO-PLACES]\nsame-as = TWO-PLACES\n\n[plain]\nServerProfile = plain\n";
    std::fs::write(sys.join("instances.ini"), RECORD).expect("record");
    std::fs::write(sys.join("instance-profiles.ini"), PROFILES).expect("instance profiles");
    for name in ["gpu", "plain"] {
        std::fs::write(
            sys.join(format!("server@{name}.ini")),
            "[Server]\nDevices = CUDA0\n",
        )
        .expect("server profile");
    }
    // The pool holds `Twin`, `On-One`, `two-places`, `Star-Served` and `free-me`:
    // two of them listed by an entry, three of them by none. The retired
    // `models.ini.disabled` holds `Retired` and the retired `assignments.ini`
    // names `two-places`: neither file is read, so neither blocks a delete and
    // the test pins that neither is written.
    let pool = real_model_files(
        dir.path(),
        "[Twin]\nmodel = /models/twin.gguf\n\n[On-One]\nmodel = /models/on1.gguf\n\n[two-places]\nmodel = /models/two.gguf\n\n[Star-Served]\nmodel = /models/star.gguf\n\n[free-me]\nmodel = /models/free.gguf\n",
    );
    let retired = real_model_files(dir.path(), "[Retired]\nmodel = /models/retired.gguf\n");
    std::fs::write(sys.join("models.ini"), &pool).expect("models.ini");
    std::fs::write(sys.join("models.ini.disabled"), &retired).expect("models.ini.disabled");
    std::fs::write(
        sys.join("assignments.ini"),
        "[default]\ntwo-places = inherit\n\n[lan-2]\ntwo-places = off\n* = on\n",
    )
    .expect("assignments.ini");
    // Each instance's render, as the entries write it.
    for id in ["default", "lan-2"] {
        std::fs::write(
            sys.join(format!("models@{id}.ini")),
            render_bound(&pool, PROFILES, "gpu", "CUDA0"),
        )
        .expect("render");
    }

    let connect = |core: &Arc<Core>, sender: Option<&str>| -> (Connection, Connection) {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let iface = ManagerInterface::new(core.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let client = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        if let Some(name) = sender {
            client.inner().set_unique_name(name).expect("unique name");
        }
        (server.join().expect("server thread"), client)
    };
    let core = |allow: bool| -> Arc<Core> {
        Arc::new(
            Manager::new(
                FakeService::new(),
                FakeAuthority::new(allow)
                    .quietly(true)
                    .bff(&Caller(":1.9".into())),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_passwords(FakePasswords::new())
            .with_log(FakeActionLog::new()),
        )
    };
    fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<zbus::Message, (String, String)>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                zbus::Error::FDO(e) => {
                    use zbus::DBusError;
                    (
                        e.name().to_string(),
                        e.description().unwrap_or_default().to_string(),
                    )
                }
                other => panic!("{method}: not a method error reply: {other:?}"),
            })
    }
    let err_name = |kind: &str| format!("org.privateai.Manager1.Error.{kind}");
    let refusal = |key: &'static str, values: &[&str]| Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    };
    let v = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, value)| (k.to_string(), value.to_string()))
            .collect()
    };
    let pool_text = || std::fs::read_to_string(sys.join("models.ini")).expect("pool");
    let retired_off =
        || std::fs::read_to_string(sys.join("models.ini.disabled")).expect("the retired off file");
    let section = |id: &str| -> String {
        pai_core::ini::text::section_text(&pool_text(), id).unwrap_or_default()
    };
    let listing = || -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&sys)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    };
    // Every render, by name with its bytes: a create joins no entry, so it moves
    // no render, and a delete moves only those of a profile that lists the model.
    let renders = || -> Vec<(String, Vec<u8>)> {
        listing()
            .into_iter()
            .filter(|name| name.starts_with("models@"))
            .map(|name| {
                (
                    name.clone(),
                    std::fs::read(sys.join(&name)).expect("render"),
                )
            })
            .collect()
    };

    // ── A caller with no sender: both verbs refused, nothing touched ───────
    {
        let c = core(true);
        let (_server, client) = connect(&c, None);
        let e = call(
            &client,
            "CreateModelProfile",
            &("nope", "", v(&[("model", "/m/nope.gguf")])),
        )
        .expect_err("CreateModelProfile with no sender");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        let e = call(&client, "DeleteModelProfile", &("free-me"))
            .expect_err("DeleteModelProfile with no sender");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        assert!(
            !section("nope").contains("nope.gguf") && section("free-me").contains("free.gguf"),
            "a call with no sender wrote and removed nothing: {}",
            pool_text()
        );
    }

    // ── An authorized caller: the verbs, their answers, their refusals ─────
    {
        let c = core(true);
        let (_server, client) = connect(&c, Some(":1.42"));
        // The renders as the entries wrote them: no create here joins an entry,
        // and the delete below takes away a model no entry lists.
        let renders_before = renders();

        let r = call(
            &client,
            "CreateModelProfile",
            &("bus-x", "", v(&[("model", "/m/bus-x.gguf")])),
        )
        .expect("CreateModelProfile of a new id");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert_eq!(
            section("bus-x"),
            "[bus-x]\nmodel = /m/bus-x.gguf\n",
            "the section of the call, in the pool: {}",
            pool_text()
        );

        // The `from` of the wire is a name, the values pairs: a clone carries
        // the source's lines and the call's own.
        let r = call(
            &client,
            "CreateModelProfile",
            &("bus-clone", "bus-x", v(&[("temp", "0.2")])),
        )
        .expect("CreateModelProfile cloning a profile");
        assert_eq!(
            r.body().signature().to_string(),
            String::new(),
            "the reply is the unit: ()"
        );
        assert_eq!(
            section("bus-clone"),
            "[bus-clone]\nmodel = /m/bus-x.gguf\ntemp = 0.2\n",
            "the source's lines, then the call's: {}",
            pool_text()
        );

        // A rule's refusal of a create crosses as the keyed `Invalid`.
        for (id, from, values, want, why) in [
            (
                "TWIN",
                "",
                v(&[("model", "/m/twin.gguf")]),
                refusal("model-profile-name-taken", &["TWIN"]),
                "an id the pool holds in the other case",
            ),
            (
                "*",
                "",
                v(&[("model", "/m/x.gguf")]),
                refusal("invalid-model-profile-id", &["*"]),
                "an id of no id",
            ),
            (
                "both",
                "bus-x",
                v(&[("model", "/m/both.gguf"), ("hf-repo", "org/repo")]),
                refusal("model-profile-bad-source", &["both"]),
                "a model and a fetch at once",
            ),
            (
                "lf",
                "",
                v(&[("model", "/m/a\ngguf")]),
                refusal("model-profile-bad-text", &["model"]),
                "a value with a line ending",
            ),
            (
                "hk-key",
                "bus-x",
                v(&[("a\n[x]\nmodel", "1")]),
                refusal("model-profile-bad-text", &["a\n[x]\nmodel"]),
                "a clone override key of no key: written raw it forges a second \
                 section the name, id and source checks never saw",
            ),
            (
                "nowhere",
                "no-such-profile",
                v(&[("model", "/m/x.gguf")]),
                refusal("model-profile-bad-source", &["nowhere"]),
                "a model of its own beside a clone's source, judged before the pool",
            ),
            (
                "clone-missing",
                "no-such-profile",
                v(&[]),
                refusal("no-model-profile-named", &["no-such-profile"]),
                "a clone whose source the pool does not hold",
            ),
        ] {
            let e = call(&client, "CreateModelProfile", &(id, from, values))
                .expect_err("a create refused by a rule");
            assert_eq!(e.0, err_name("Invalid"), "{why}: {e:?}");
            assert_eq!(
                Refusal::decode(&e.1),
                Some(want),
                "{why}: the refusal crosses encoded: {:?}",
                e.1
            );
        }
        assert!(
            !pool_text().contains("[both]")
                && !pool_text().contains("[lf]")
                && !pool_text().contains("[hk-key]")
                && !pool_text().contains("[nowhere]")
                && !pool_text().contains("[clone-missing]"),
            "a refused create wrote nothing: {}",
            pool_text()
        );
        assert_eq!(
            renders(),
            renders_before,
            "no create joined an entry, so no instance's render moved"
        );

        // A rule's refusal of a delete, the same. An entry that lists the model
        // is the refusal, naming the instance profile that lists it, in the
        // pool's own order; the retired record and the retired switched-off
        // file name and hold sections, and are no proof a model is listed.
        for (id, want, why) in [
            (
                "On-One",
                refusal("model-profile-assigned", &["On-One", "gpu"]),
                "a model the entry `[gpu/On-One]` lists",
            ),
            (
                "on-one",
                refusal("model-profile-assigned", &["on-one", "gpu"]),
                "the same entry, in the other letter case",
            ),
            (
                "TWO-PLACES",
                refusal("model-profile-assigned", &["TWO-PLACES", "gpu"]),
                "the entry `[gpu/TWO-PLACES]`, naming the profile once though two \
                 instances run it",
            ),
            (
                "gone",
                refusal("no-model-profile-named", &["gone"]),
                "a profile the pool does not hold",
            ),
            (
                "Retired",
                refusal("no-model-profile-named", &["Retired"]),
                "a section of the retired switched-off file is no proof it exists",
            ),
            (
                "*",
                refusal("no-model-profile-named", &["*"]),
                "no id: the pool's refusal, not the id rule",
            ),
        ] {
            let e =
                call(&client, "DeleteModelProfile", &(id)).expect_err("a delete refused by a rule");
            assert_eq!(e.0, err_name("Invalid"), "{why}: {e:?}");
            assert_eq!(
                Refusal::decode(&e.1),
                Some(want),
                "{why}: the refusal crosses encoded: {:?}",
                e.1
            );
        }
        assert!(
            section("Twin").contains("twin.gguf")
                && section("On-One").contains("on1.gguf")
                && section("Star-Served").contains("star.gguf")
                && retired_off().contains("[Retired]"),
            "a refused delete removed nothing, from the pool or from the retired file: {} / {}",
            pool_text(),
            retired_off()
        );

        // The accepted delete: a model no entry lists, the section alone, out.
        // The retired record's keys are nobody's rule any more: no write of it
        // is needed for a profile to be free.
        call(&client, "DeleteModelProfile", &("free-me")).expect("the delete of a free profile");
        assert_eq!(
            section("free-me"),
            "",
            "the profile is gone: {}",
            pool_text()
        );
        assert!(
            section("Star-Served").contains("star.gguf"),
            "the neighbour is kept: {}",
            pool_text()
        );
        assert_eq!(
            retired_off(),
            retired,
            "the retired switched-off file keeps every byte"
        );
        assert_eq!(
            renders(),
            renders_before,
            "no instance's render moves for a model no entry listed"
        );

        // The `As` forms are there, with the principal first, and gated: this
        // caller is not the bff's account.
        let e = call(
            &client,
            "CreateModelProfileAs",
            &("alice", "bus-as", "", v(&[("model", "/m/as.gguf")])),
        )
        .expect_err("CreateModelProfileAs from a caller that is not the bff");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        let e = call(&client, "DeleteModelProfileAs", &("alice", "Star-Served"))
            .expect_err("DeleteModelProfileAs from a caller that is not the bff");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        assert!(
            !pool_text().contains("[bus-as]") && section("Star-Served").contains("star.gguf"),
            "a refused `As` form writes and removes nothing: {}",
            pool_text()
        );

        // The shape: no less, no more, and of the agreed types. zbus answers a
        // mismatch with its own error, never one of the manager's.
        let before = listing();
        for e in [
            call(&client, "CreateModelProfile", &("x", "")).expect_err("the values missing"),
            call(
                &client,
                "CreateModelProfile",
                &("x", "", vec!["model".to_string()]),
            )
            .expect_err("an array of strings where pairs belong"),
            call(
                &client,
                "CreateModelProfile",
                &("x", "", v(&[("model", "/m/x.gguf")]), "more"),
            )
            .expect_err("four arguments"),
            call(&client, "DeleteModelProfile", &())
                .expect_err("DeleteModelProfile with no argument"),
            call(&client, "DeleteModelProfile", &("a", "b"))
                .expect_err("DeleteModelProfile with two"),
            call(&client, "CreateModelProfileAs", &("alice", "x", ""))
                .expect_err("the As create missing the values"),
            call(&client, "DeleteModelProfileAs", &("alice"))
                .expect_err("the As delete missing the profile"),
        ] {
            assert!(
                !e.0.starts_with("org.privateai.Manager1."),
                "not the manager's error: {e:?}"
            );
        }
        assert_eq!(listing(), before, "a call of the wrong shape wrote nothing");
    }

    // ── The bff's account: a member's call lands, an outsider's is refused ─
    {
        let c = core(true);
        let (_server, client) = connect(&c, Some(":1.9"));

        // CM4 (decision 6): a member's create holding a download key is refused with
        // the keyed refusal, and writes nothing.
        let e = call(
            &client,
            "CreateModelProfileAs",
            &("alice", "member-mp", "", v(&[("hf-repo", "org/repo")])),
        )
        .expect_err("CreateModelProfileAs with a download key is refused");
        assert_eq!(e.0, err_name("Invalid"), "{e:?}");
        assert_eq!(
            Refusal::decode(&e.1).map(|r| r.key),
            Some("model-profile-download-key"),
            "the download key is refused for a member: {:?}",
            e.1
        );
        assert!(
            !pool_text().contains("[member-mp]"),
            "a refused create wrote nothing: {}",
            pool_text()
        );

        // The member's profile is created from a model file, so the delete below has
        // a profile to take.
        call(
            &client,
            "CreateModelProfileAs",
            &("alice", "member-mp", "", v(&[("model", "/m/member.gguf")])),
        )
        .expect("CreateModelProfileAs for a member of `pai`");
        assert_eq!(
            section("member-mp"),
            "[member-mp]\nmodel = /m/member.gguf\n",
            "the member's profile, from a model file: {}",
            pool_text()
        );

        let e = call(
            &client,
            "CreateModelProfileAs",
            &("bob", "outsider-mp", "", v(&[("model", "/m/bob.gguf")])),
        )
        .expect_err("CreateModelProfileAs for a caller outside `pai`");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");

        call(&client, "DeleteModelProfileAs", &("alice", "member-mp"))
            .expect("DeleteModelProfileAs for a member of `pai`");
        assert_eq!(
            section("member-mp"),
            "",
            "the member's delete landed: {}",
            pool_text()
        );
        let e = call(&client, "DeleteModelProfileAs", &("bob", "Star-Served"))
            .expect_err("DeleteModelProfileAs for a caller outside `pai`");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        assert!(
            !pool_text().contains("[outsider-mp]") && section("Star-Served").contains("star.gguf"),
            "a refusal of the `As` form wrote and removed nothing: {}",
            pool_text()
        );
    }
}

#[cfg(test)]
use super::*;
use std::io::ErrorKind;

const PREFIX: &str = "org.privateai.Manager1.Error.";
#[test]
fn names_are_the_agreed_ones() {
    assert_eq!(BUS_NAME, "org.privateai.Manager1");
    assert_eq!(OBJECT_PATH, "/org/privateai/Manager1");
    assert_eq!(INTERFACE, "org.privateai.Manager1");
}

/// polkit's `CheckAuthorizationFlags`: `None` (0) for the quiet question,
/// so a caller who would need to authenticate comes back a challenge
/// (not authorized) without a prompt; `AllowUserInteraction` (1) for
/// the question that may prompt. freedesktop.org polkit docs,
/// org.freedesktop.PolicyKit1.Authority.
#[test]
fn the_quiet_check_allows_no_interaction() {
    assert_eq!(check_flags(false), 0);
    assert_eq!(check_flags(true), 1);
}

#[test]
fn a_call_without_a_sender_is_refused() {
    assert_eq!(caller(None), Err(ManagerError::NotAuthorized));
    assert_eq!(caller(Some("")), Err(ManagerError::NotAuthorized));
}

#[test]
fn the_sender_is_the_caller() {
    assert_eq!(caller(Some(":1.42")), Ok(Caller(":1.42".into())));
    assert_eq!(caller(Some(":1.7")), Ok(Caller(":1.7".into())));
}

#[test]
fn every_error_has_its_own_name_under_the_prefix() {
    let cases = [
        (ManagerError::NotAuthorized, "NotAuthorized"),
        (ManagerError::InvalidId, "InvalidId"),
        (ManagerError::NoInstance, "NoInstance"),
        (ManagerError::BadFileName, "BadFileName"),
        (ManagerError::AddressInUse("default".into()), "AddressInUse"),
        (
            ManagerError::NoServerProfile("nope café".into()),
            "NoServerProfile",
        ),
        (
            ManagerError::NoInstanceProfile("nope café".into()),
            "NoInstanceProfile",
        ),
        (
            ManagerError::UnresolvableHost("gpu-box.lan".into()),
            "UnresolvableHost",
        ),
        (
            ManagerError::Service(super::super::service::ServiceError(
                "Unit llama.cpp@default.service not found.".into(),
            )),
            "Service",
        ),
        (ManagerError::Io(ErrorKind::PermissionDenied), "Io"),
        (
            ManagerError::Invalid(pai_core::checks::Refusal {
                key: "comment-markers",
                values: vec!["ModelsDir".into()],
            }),
            "Invalid",
        ),
        (ManagerError::Changed, "Changed"),
        (
            ManagerError::ServerProfileExists("big café".into()),
            "ServerProfileExists",
        ),
        // The instance profile pair.
        (
            ManagerError::InstanceProfileExists("big café".into()),
            "InstanceProfileExists",
        ),
        (
            ManagerError::InstanceProfileInUse("big café".into(), "lab-2".into()),
            "InstanceProfileInUse",
        ),
    ];
    for (error, kind) in cases {
        let (name, message) = error_reply(&error);
        assert_eq!(name, format!("{PREFIX}{kind}"), "name of {error:?}");
        assert!(!message.trim().is_empty(), "message of {error:?} is empty");
    }
}

#[test]
fn error_messages_carry_the_detail() {
    let (_, m) = error_reply(&ManagerError::AddressInUse("lan-2".into()));
    assert!(m.contains("lan-2"), "the other instance's id: {m:?}");
    let (_, m) = error_reply(&ManagerError::UnresolvableHost("gpu-box.lan".into()));
    assert!(m.contains("gpu-box.lan"), "the host: {m:?}");
    let text = "Unit llama.cpp@default.service not found.";
    let (_, m) = error_reply(&ManagerError::Service(super::super::service::ServiceError(
        text.into(),
    )));
    assert!(m.contains(text), "systemd's own message: {m:?}");
    for kind in [
        ErrorKind::PermissionDenied,
        ErrorKind::IsADirectory,
        ErrorKind::StorageFull,
    ] {
        let (_, m) = error_reply(&ManagerError::Io(kind));
        assert!(m.contains(&kind.to_string()), "io kind {kind:?}: {m:?}");
    }
}

/// The client reads the refusal back from the message, key and values.
#[test]
fn an_invalid_reply_carries_the_refusal() {
    use pai_core::checks::Refusal;
    for refusal in [
        Refusal {
            key: "load-on-startup-over-max",
            values: vec!["3".into(), "2".into()],
        },
        Refusal {
            key: "moe-cache-with-tensor-split",
            values: vec![],
        },
        Refusal {
            key: "comment-markers",
            values: vec!["OpencodeApiKey".into()],
        },
    ] {
        let (name, message) = error_reply(&ManagerError::Invalid(refusal.clone()));
        assert_eq!(name, format!("{PREFIX}Invalid"));
        assert_eq!(Refusal::decode(&message), Some(refusal), "{message:?}");
    }
}

// ── SystemdService against a stand-in for systemd ───────────────────

/// What the stand-in for systemd was asked, one line per call.
type Log = Arc<std::sync::Mutex<Vec<String>>>;

/// systemd's list of changes: (type, symlink, destination).
type Changes = Vec<(String, String, String)>;

/// The stand-in's answers in systemd's own error namespace: `NoSuchUnit` is
/// what real systemd answers for a unit it has not loaded (step 42), and
/// `UnitMasked` (D1 review S1) its answer for a unit whose file is masked
/// (`bus_unit_validate_load_state`'s `UNIT_MASKED` branch, its message
/// `Unit <unit> is masked.`). The `Other` variant carries every answer that
/// names itself in its own namespace (the fdo denial the `refuse` knobs
/// answer).
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.systemd1")]
enum FakeSystemdError {
    NoSuchUnit(String),
    /// D1 review S1: systemd's answer for a unit whose file is masked, a
    /// second name in its own namespace, for the exactness pin.
    UnitMasked(String),
    /// Any other answer, replied with the name of the error it carries.
    #[zbus(error)]
    Other(zbus::Error),
}

/// `org.freedesktop.systemd1.Manager` as far as the start at boot needs
/// it (org.freedesktop.systemd1(5)): `GetUnitFileState` answers `state`,
/// `EnableUnitFiles` and `DisableUnitFiles` record their arguments (or
/// fail with `refuse`, as systemd refuses a caller without the right),
/// `Reload` is recorded, and `ResetFailedUnit` is recorded (or fails with
/// `refuse_reset`, as systemd answers a unit it does not have). Step 42:
/// `not_loaded` makes `ResetFailedUnit` and `StopUnit` answer `NoSuchUnit`
/// (D1 review: that models the RESET's answer only, systemd's no-op for a
/// unit it has unloaded; the OFF path keeps the stop's answer strict), and
/// `refuse_stop` makes `StopUnit` answer a refusal, so a test can pin what
/// the switch tolerates. D1 review S1: `masked_reset` makes
/// `ResetFailedUnit` answer `UnitMasked`, a second name in systemd's own
/// namespace.
struct FakeSystemd {
    log: Log,
    state: String,
    refuse: Option<String>,
    refuse_reset: Option<String>,
    /// Step 42: the unit is not loaded, `NoSuchUnit` for its reset and
    /// stop. D1 review: on real systemd that is the RESET's answer for a
    /// unit it has unloaded (nothing to reset); the stop's is a unit file
    /// gone mid-call, which the OFF path keeps strict.
    not_loaded: bool,
    /// Step 42: a refusal of `StopUnit` that is not the not-loaded answer.
    refuse_stop: Option<String>,
    /// D1 review S1: the unit's file is masked, `ResetFailedUnit` answering
    /// `UnitMasked`, a second name in systemd's own namespace.
    masked_reset: bool,
}

/// BLs2: the unit object of the stand-in, at [`UNIT_PATH`] whatever the unit
/// is named: its `ActiveState`, and a `Job` when one is queued (the job at
/// [`JOB_PATH`], its `JobType` the type given).
const UNIT_PATH: &str = "/org/freedesktop/systemd1/unit/llama_2ecpp_40e3c2f44b_2eservice";
const JOB_PATH: &str = "/org/freedesktop/systemd1/job/1";

struct FakeUnit {
    active: String,
    job: Option<String>,
    invocation: Vec<u8>,
    /// BLs2b: the path the `Job` property points at (a path nothing serves
    /// answers no `JobType`).
    job_path: String,
    /// BLs2b: when set, the queued job stays queued until this flag is true.
    gate: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

#[zbus::interface(name = "org.freedesktop.systemd1.Unit")]
impl FakeUnit {
    #[zbus(property)]
    fn load_state(&self) -> String {
        "loaded".into()
    }

    #[zbus(property)]
    fn active_state(&self) -> String {
        self.active.clone()
    }

    /// BLs3: the invocation the test gave the unit (empty: no journal run).
    #[zbus(property, name = "InvocationID")]
    fn invocation_id(&self) -> Vec<u8> {
        self.invocation.clone()
    }

    #[zbus(property)]
    fn job(&self) -> (u32, OwnedObjectPath) {
        let released = self
            .gate
            .as_ref()
            .is_some_and(|g| g.load(std::sync::atomic::Ordering::SeqCst));
        match self.job {
            Some(_) if !released => (
                1,
                OwnedObjectPath::try_from(self.job_path.as_str()).unwrap(),
            ),
            _ => (0, OwnedObjectPath::try_from("/").unwrap()),
        }
    }
}

struct FakeJob {
    kind: String,
}

#[zbus::interface(name = "org.freedesktop.systemd1.Job")]
impl FakeJob {
    #[zbus(property)]
    fn job_type(&self) -> String {
        self.kind.clone()
    }
}

#[zbus::interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeSystemd {
    /// BLs2: every name loads to the stand-in's one unit.
    fn load_unit(&self, _name: String) -> OwnedObjectPath {
        OwnedObjectPath::try_from(UNIT_PATH).unwrap()
    }

    fn get_unit_file_state(&self, file: String) -> String {
        self.log
            .lock()
            .unwrap()
            .push(format!("GetUnitFileState {file}"));
        self.state.clone()
    }

    fn enable_unit_files(
        &self,
        files: Vec<String>,
        runtime: bool,
        force: bool,
    ) -> zbus::fdo::Result<(bool, Changes)> {
        self.log.lock().unwrap().push(format!(
            "EnableUnitFiles {files:?} runtime={runtime} force={force}"
        ));
        if let Some(m) = &self.refuse {
            return Err(zbus::fdo::Error::AccessDenied(m.clone()));
        }
        let link = format!("/etc/systemd/system/multi-user.target.wants/{}", files[0]);
        let target = "/usr/lib/systemd/system/llama.cpp@.service".to_string();
        Ok((true, vec![("symlink".into(), link, target)]))
    }

    fn disable_unit_files(&self, files: Vec<String>, runtime: bool) -> zbus::fdo::Result<Changes> {
        self.log
            .lock()
            .unwrap()
            .push(format!("DisableUnitFiles {files:?} runtime={runtime}"));
        if let Some(m) = &self.refuse {
            return Err(zbus::fdo::Error::AccessDenied(m.clone()));
        }
        let link = format!("/etc/systemd/system/multi-user.target.wants/{}", files[0]);
        Ok(vec![("unlink".into(), link, String::new())])
    }

    fn reload(&self) {
        self.log.lock().unwrap().push("Reload".into());
    }

    /// Step 42: answers `NoSuchUnit` for a unit not loaded, where the real
    /// systemd answers the same for a unit it has unloaded. D1 review S1:
    /// `masked_reset` answers `UnitMasked` instead, systemd's answer for a
    /// unit whose file is masked.
    fn reset_failed_unit(&self, name: String) -> Result<(), FakeSystemdError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("ResetFailedUnit {name}"));
        if self.not_loaded {
            return Err(FakeSystemdError::NoSuchUnit(format!(
                "Unit {name} not loaded."
            )));
        }
        if self.masked_reset {
            return Err(FakeSystemdError::UnitMasked(format!(
                "Unit {name} is masked."
            )));
        }
        if let Some(m) = &self.refuse_reset {
            return Err(FakeSystemdError::Other(zbus::Error::FDO(Box::new(
                zbus::fdo::Error::AccessDenied(m.clone()),
            ))));
        }
        Ok(())
    }

    fn restart_unit(&self, name: String, mode: String) -> zbus::fdo::Result<OwnedObjectPath> {
        self.log
            .lock()
            .unwrap()
            .push(format!("RestartUnit {name} {mode}"));
        Ok(OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap())
    }

    fn try_restart_unit(&self, name: String, mode: String) -> zbus::fdo::Result<OwnedObjectPath> {
        self.log
            .lock()
            .unwrap()
            .push(format!("TryRestartUnit {name} {mode}"));
        Ok(OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap())
    }

    /// NS7a: recorded for the gateway's `start`.
    fn start_unit(&self, name: String, mode: String) -> zbus::fdo::Result<OwnedObjectPath> {
        self.log
            .lock()
            .unwrap()
            .push(format!("StartUnit {name} {mode}"));
        Ok(OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap())
    }

    /// NS7a: recorded for the gateway's `stop`. Step 42: answers `NoSuchUnit`
    /// for a unit not loaded (D1 review: on real systemd that answer means a
    /// unit file gone mid-call, which the OFF path keeps strict), and
    /// `refuse_stop`'s denial otherwise.
    fn stop_unit(&self, name: String, mode: String) -> Result<OwnedObjectPath, FakeSystemdError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("StopUnit {name} {mode}"));
        if self.not_loaded {
            return Err(FakeSystemdError::NoSuchUnit(format!(
                "Unit {name} not loaded."
            )));
        }
        if let Some(m) = &self.refuse_stop {
            return Err(FakeSystemdError::Other(zbus::Error::FDO(Box::new(
                zbus::fdo::Error::AccessDenied(m.clone()),
            ))));
        }
        Ok(OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap())
    }
}

/// A [`SystemdService`] over a peer-to-peer connection to a
/// [`FakeSystemd`] (never the system bus), the server connection to keep
/// alive, and the log. Every call has a deadline.
fn systemd(state: &str, refuse: Option<&str>) -> (Connection, SystemdService, Log) {
    systemds(state, refuse, None)
}

/// The same, with `ResetFailedUnit` answering `refuse_reset`.
fn systemds(
    state: &str,
    refuse: Option<&str>,
    refuse_reset: Option<&str>,
) -> (Connection, SystemdService, Log) {
    systemd_facts(state, refuse, refuse_reset, "inactive", None)
}

/// BLs2: a stand-in whose one unit reads `active` as its `ActiveState`, with
/// a queued job of type `job` when given (`start`, `restart`).
fn unit_on(active: &str, job: Option<&str>) -> (Connection, SystemdService, Log) {
    systemd_facts("disabled", None, None, active, job)
}

/// BLs3: the `org.freedesktop.systemd1.Service` properties of a unit whose
/// last run failed: `Result`, `ExecMainStatus`, `ExecMainCode`.
struct FakeServiceFacts {
    result: String,
    status: i32,
    code: i32,
}

#[zbus::interface(name = "org.freedesktop.systemd1.Service")]
impl FakeServiceFacts {
    #[zbus(property)]
    fn result(&self) -> String {
        self.result.clone()
    }

    #[zbus(property)]
    fn exec_main_status(&self) -> i32 {
        self.status
    }

    #[zbus(property)]
    fn exec_main_code(&self) -> i32 {
        self.code
    }
}

fn systemd_facts(
    state: &str,
    refuse: Option<&str>,
    refuse_reset: Option<&str>,
    active: &str,
    job: Option<&str>,
) -> (Connection, SystemdService, Log) {
    systemd_serving(
        state,
        refuse,
        refuse_reset,
        active,
        job,
        None,
        Vec::new(),
        JOB_PATH,
        None,
    )
}

/// BLs3: a stand-in whose one unit reads `active`, with the facts of its last
/// run (`result`, `ExecMainStatus`, `ExecMainCode`).
fn failed_unit(
    active: &str,
    result: &str,
    status: i32,
    code: i32,
) -> (Connection, SystemdService, Log) {
    failed_unit_invoked(active, result, status, code, Vec::new())
}

/// BLs3: a failed unit whose `InvocationID` is `invocation`.
fn failed_unit_invoked(
    active: &str,
    result: &str,
    status: i32,
    code: i32,
    invocation: Vec<u8>,
) -> (Connection, SystemdService, Log) {
    let facts = FakeServiceFacts {
        result: result.to_string(),
        status,
        code,
    };
    systemd_serving(
        "disabled",
        None,
        None,
        active,
        None,
        Some(facts),
        invocation,
        JOB_PATH,
        None,
    )
}

/// BLs2b: the stand-in's unit, its queued job at `job_path` (served at
/// [`JOB_PATH`] only), kept queued while `gate` is false.
#[allow(clippy::too_many_arguments)]
fn systemd_serving(
    state: &str,
    refuse: Option<&str>,
    refuse_reset: Option<&str>,
    active: &str,
    job: Option<&str>,
    facts: Option<FakeServiceFacts>,
    invocation: Vec<u8>,
    job_path: &str,
    gate: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> (Connection, SystemdService, Log) {
    use std::os::unix::net::UnixStream;
    use zbus::blocking::connection::Builder;
    let log = Log::default();
    let fake = FakeSystemd {
        log: log.clone(),
        state: state.to_string(),
        refuse: refuse.map(str::to_string),
        refuse_reset: refuse_reset.map(str::to_string),
        not_loaded: false,
        refuse_stop: None,
        masked_reset: false,
    };
    let unit = FakeUnit {
        active: active.to_string(),
        job: job.map(str::to_string),
        invocation,
        job_path: job_path.to_string(),
        gate,
    };
    let queued = FakeJob {
        kind: job.unwrap_or_default().to_string(),
    };
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let server = std::thread::spawn(move || {
        let builder = Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at("/org/freedesktop/systemd1", fake)
            .expect("serve_at")
            .serve_at(UNIT_PATH, unit)
            .expect("serve unit")
            .serve_at(JOB_PATH, queued)
            .expect("serve job");
        let builder = match facts {
            Some(facts) => builder.serve_at(UNIT_PATH, facts).expect("serve facts"),
            None => builder,
        };
        builder.build().expect("server connection")
    });
    let client = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("client connection");
    (
        server.join().expect("server thread"),
        SystemdService::new(client),
        log,
    )
}

fn logged(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

/// The instance starts at boot when its unit file is enabled, as
/// `systemctl is-enabled llama.cpp@<id>` reads it (systemctl(1) Table 3):
/// "enabled" is the `WantedBy=` symlink in /etc. Every other state reads
/// as not started at boot: "enabled-runtime" is a symlink in /run, gone
/// before the next boot; "disabled", "masked", "linked" and the rest
/// start nothing.
#[test]
fn the_start_at_boot_is_the_unit_file_state_enabled() {
    for (state, enabled) in [
        ("enabled", true),
        ("disabled", false),
        ("enabled-runtime", false),
        ("masked", false),
        ("masked-runtime", false),
        ("linked", false),
        ("linked-runtime", false),
        ("static", false),
        ("indirect", false),
        ("", false),
    ] {
        let (_server, service, log) = systemd(state, None);
        assert_eq!(
            service.boot_enabled(Engine::LlamaCpp, "lan-2"),
            Ok(enabled),
            "{state:?}"
        );
        assert_eq!(
            logged(&log),
            ["GetUnitFileState llama.cpp@lan-2.service"],
            "{state:?}: one question, about the instance's unit"
        );
    }
}

/// `systemctl enable llama.cpp@<id>`: `EnableUnitFiles` on the
/// instance's unit, persistent (runtime false: /etc, not /run) and
/// without replacing other symlinks (force false), then `Reload`, as
/// systemctl reloads after an enable unless told `--no-reload`
/// (systemctl(1)).
#[test]
fn enabling_at_boot_enables_the_instances_unit_persistently_and_reloads() {
    let (_server, service, log) = systemd("disabled", None);
    assert_eq!(
        service.set_boot_enabled(Engine::LlamaCpp, "default", true),
        Ok(())
    );
    assert_eq!(
        logged(&log),
        [
            r#"EnableUnitFiles ["llama.cpp@default.service"] runtime=false force=false"#,
            "Reload",
        ]
    );
}

/// `systemctl disable llama.cpp@<id>`: `DisableUnitFiles` (runtime
/// false), then `Reload`.
#[test]
fn disabling_at_boot_disables_the_instances_unit_and_reloads() {
    let (_server, service, log) = systemd("enabled", None);
    assert_eq!(
        service.set_boot_enabled(Engine::LlamaCpp, "default", false),
        Ok(())
    );
    assert_eq!(
        logged(&log),
        [
            r#"DisableUnitFiles ["llama.cpp@default.service"] runtime=false"#,
            "Reload",
        ]
    );
}

/// Taking an instance's unit away (`systemctl disable` then a reset,
/// systemctl(1), org.freedesktop.systemd1(5)): `DisableUnitFiles` on the
/// instance's unit, persistent (runtime false), so a `wants/` symlink left
/// by hand for a reused id is gone; `Reload`, as systemd must reread after
/// a disable; `ResetFailedUnit` on the unit, so an id used again does not
/// read `failed` from the last run.
#[test]
fn removing_an_instance_disables_its_unit_reloads_and_resets_it() {
    let (_server, service, log) = systemd("enabled", None);
    assert_eq!(service.remove(Engine::LlamaCpp, "lan-2"), Ok(()));
    assert_eq!(
        logged(&log),
        [
            r#"DisableUnitFiles ["llama.cpp@lan-2.service"] runtime=false"#,
            "Reload",
            "ResetFailedUnit llama.cpp@lan-2.service",
        ],
        "the three, in that order, all about the instance's own unit"
    );
}

/// A unit systemd does not have has nothing to reset: `ResetFailedUnit`
/// answering an error is not the remove's failure, and the two steps that
/// come before it are done.
#[test]
fn a_reset_that_fails_is_ignored_and_the_remove_is_done() {
    let not_loaded = "Unit llama.cpp@gone.service not loaded.";
    let (_server, service, log) = systemds("disabled", None, Some(not_loaded));
    assert_eq!(
        service.remove(Engine::LlamaCpp, "gone"),
        Ok(()),
        "the reset's error is systemd's 'not loaded', not a refusal of the removal"
    );
    assert_eq!(
        logged(&log),
        [
            r#"DisableUnitFiles ["llama.cpp@gone.service"] runtime=false"#,
            "Reload",
            "ResetFailedUnit llama.cpp@gone.service",
        ]
    );
}

/// A refusal of `DisableUnitFiles` is the service manager's own failure,
/// its message kept, and the unit is not reloaded nor reset.
#[test]
fn a_refused_disable_of_a_removed_unit_fails_the_remove() {
    let denied = "Access denied";
    let (_server, service, log) = systemd("enabled", Some(denied));
    match service.remove(Engine::LlamaCpp, "lan-2") {
        Err(ServiceError(m)) => assert!(m.contains(denied), "{m:?}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        logged(&log),
        [r#"DisableUnitFiles ["llama.cpp@lan-2.service"] runtime=false"#],
        "nothing after the step that failed"
    );
}

/// A refusal of systemd comes back as the service manager's failure,
/// its own message kept, and nothing is reloaded.
#[test]
fn a_refused_enable_or_disable_is_systemds_failure_and_reloads_nothing() {
    let denied = "Access denied";
    for on in [true, false] {
        let (_server, service, log) = systemd("disabled", Some(denied));
        match service.set_boot_enabled(Engine::LlamaCpp, "default", on) {
            Err(ServiceError(m)) => assert!(m.contains(denied), "{on}: {m:?}"),
            other => panic!("{on}: {other:?}"),
        }
        assert!(
            !logged(&log).iter().any(|l| l == "Reload"),
            "{on}: {:?}",
            logged(&log)
        );
    }
}

/// No systemd on the other end: a failure, never a hang or a panic.
#[test]
fn no_systemd_is_a_failure() {
    let (server, service, _log) = systemd("enabled", None);
    drop(server);
    assert!(service.boot_enabled(Engine::LlamaCpp, "default").is_err());
    assert!(service
        .set_boot_enabled(Engine::LlamaCpp, "default", true)
        .is_err());
}

#[test]
fn states_are_systemd_active_state_names() {
    assert_eq!(state_name(UnitState::Active), "active");
    assert_eq!(state_name(UnitState::Inactive), "inactive");
    assert_eq!(state_name(UnitState::Failed), "failed");
    assert_eq!(state_name(UnitState::Activating), "activating");
    assert_eq!(state_name(UnitState::Deactivating), "deactivating");
}

/// A [`SystemdComponents`] over a peer-to-peer connection to a
/// [`FakeSystemd`] (never the system bus), the server connection to keep
/// alive, and the log. Every call has a deadline. `not_loaded` makes
/// `ResetFailedUnit` and `StopUnit` answer systemd's own `NoSuchUnit` (step
/// 42). The stand-in serves the gateway's one unit, so a manager built over
/// the same connection reads its state.
fn components(not_loaded: bool) -> (Connection, SystemdComponents, Log) {
    let (server, _client, components, log) = components_knobs(not_loaded, None, None, false);
    (server, components, log)
}

/// The same, with the client connection handed back too (the manager of
/// NS7a_10 and NS7a_11 builds its own [`SystemdService`] over the same
/// connection), `ResetFailedUnit` answering `refuse_reset`, `StopUnit`
/// answering `refuse_stop` (refusals other than the not-loaded answer), and
/// `ResetFailedUnit` answering `UnitMasked` when `masked_reset` (D1 review
/// S1).
fn components_knobs(
    not_loaded: bool,
    refuse_reset: Option<&str>,
    refuse_stop: Option<&str>,
    masked_reset: bool,
) -> (Connection, Connection, SystemdComponents, Log) {
    use std::os::unix::net::UnixStream;
    use zbus::blocking::connection::Builder;
    let log = Log::default();
    let fake = FakeSystemd {
        log: log.clone(),
        state: "enabled".to_string(),
        refuse: None,
        refuse_reset: refuse_reset.map(str::to_string),
        not_loaded,
        refuse_stop: refuse_stop.map(str::to_string),
        masked_reset,
    };
    let unit = FakeUnit {
        active: "inactive".to_string(),
        job: None,
        invocation: Vec::new(),
        job_path: JOB_PATH.to_string(),
        gate: None,
    };
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let server = std::thread::spawn(move || {
        Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at("/org/freedesktop/systemd1", fake)
            .expect("serve_at")
            .serve_at(UNIT_PATH, unit)
            .expect("serve unit")
            .build()
            .expect("server connection")
    });
    let client = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("client connection");
    (
        server.join().expect("server thread"),
        client.clone(),
        SystemdComponents::new(client),
        log,
    )
}

/// NS5a: the components' restarts are unit jobs on each component's own
/// unit, mode "replace": `RestartUnit` for `restart`, `TryRestartUnit` for
/// `try_restart` (org.freedesktop.systemd1(5)), the unit named by the
/// service-name constants of `bff_cfg` and `gateway_cfg`.
#[test]
fn a_component_restart_is_a_job_on_the_components_own_unit() {
    use super::super::service::{Component, ComponentControl};
    let (_server, components, log) = components(false);
    assert_eq!(components.restart(Component::Bff), Ok(()));
    assert_eq!(components.try_restart(Component::Gateway), Ok(()));
    assert_eq!(
        logged(&log),
        [
            format!(
                "RestartUnit {}.service replace",
                pai_core::bff_cfg::SERVICE_NAME
            ),
            format!(
                "TryRestartUnit {}.service replace",
                pai_core::gateway_cfg::SERVICE_NAME
            ),
        ]
    );
}

/// NS7a: the gateway's `on` steps are its own unit's calls, in order:
/// `ResetFailedUnit`, `EnableUnitFiles` (runtime and force false, as
/// `systemctl enable` makes it), `Reload`, then `StartUnit` in mode "replace".
#[test]
fn ns7a_8_the_gateways_on_steps_are_its_own_unit_calls_in_order() {
    use super::super::service::{Component, ComponentControl};
    let (_server, components, log) = components(false);
    let unit = format!("{}.service", pai_core::gateway_cfg::SERVICE_NAME);
    assert_eq!(components.reset_failed(Component::Gateway), Ok(()));
    assert_eq!(components.enable(Component::Gateway), Ok(()));
    assert_eq!(components.reload(), Ok(()));
    assert_eq!(components.start(Component::Gateway), Ok(()));
    assert_eq!(
        logged(&log),
        [
            format!("ResetFailedUnit {unit}"),
            format!(r#"EnableUnitFiles ["{unit}"] runtime=false force=false"#),
            "Reload".to_string(),
            format!("StartUnit {unit} replace"),
        ]
    );
}

/// NS7a: the gateway's `off` steps are its own unit's calls, in order:
/// `StopUnit` in mode "replace", `DisableUnitFiles` (runtime false), then
/// `Reload`.
#[test]
fn ns7a_9_the_gateways_off_steps_are_its_own_unit_calls_in_order() {
    use super::super::service::{Component, ComponentControl};
    let (_server, components, log) = components(false);
    let unit = format!("{}.service", pai_core::gateway_cfg::SERVICE_NAME);
    assert_eq!(components.stop(Component::Gateway), Ok(()));
    assert_eq!(components.disable(Component::Gateway), Ok(()));
    assert_eq!(components.reload(), Ok(()));
    assert_eq!(
        logged(&log),
        [
            format!("StopUnit {unit} replace"),
            format!(r#"DisableUnitFiles ["{unit}"] runtime=false"#),
            "Reload".to_string(),
        ]
    );
}

/// NS7a: the switch's verb over the real seam: a manager whose service
/// control and whose components are the real systemd face over one
/// connection to the stand-in (the server connection to keep alive, the log
/// the fake's), the manager's own parts the fakes. `not_loaded` makes the
/// stand-in answer systemd's own `NoSuchUnit` for `ResetFailedUnit` and
/// `StopUnit` (step 42).
fn gateway_switch_manager(
    not_loaded: bool,
) -> (
    Connection,
    Manager<
        SystemdService,
        super::super::service::fakes::FakeAuthority,
        super::super::service::fakes::FakeResolver,
    >,
    Log,
) {
    use super::super::service::fakes::{FakeAuthority, FakeGroup, FakeResolver};
    let (server, client, components, log) = components_knobs(not_loaded, None, None, false);
    let manager = Manager::new(
        SystemdService::new(client),
        FakeAuthority::new(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_components(components);
    (server, manager, log)
}

/// NS7a: the switch's `on` survives systemd's not-loaded answer: a unit the
/// manager has unloaded makes `ResetFailedUnit` answer `NoSuchUnit`, the
/// step is no failure, and the three steps after it still run whole (step
/// 42).
#[test]
fn ns7a_10_the_on_survives_systemds_not_loaded_reset() {
    let (_server, m, log) = gateway_switch_manager(true);
    let caller = Caller(":1.42".into());
    let answer = m.set_gateway_enabled(&caller, true);
    assert!(
        matches!(answer, Ok(())),
        "the on answers ok past the not-loaded reset, got {answer:?}"
    );
    let unit = format!("{}.service", pai_core::gateway_cfg::SERVICE_NAME);
    assert_eq!(
        logged(&log),
        [
            format!("ResetFailedUnit {unit}"),
            format!(r#"EnableUnitFiles ["{unit}"] runtime=false force=false"#),
            "Reload".to_string(),
            format!("StartUnit {unit} replace"),
        ],
        "nothing skipped: the whole on sequence ran"
    );
}

/// NS7a (D1 review): the OFF path keeps systemd's answer strict: `StopUnit`
/// loads the unit from its file (v259 `method_stop_unit` ->
/// `manager_load_unit`), so a `NoSuchUnit` stop answer means a unit file
/// gone mid-call, surfaced, never swallowed. The switch answers the service
/// manager's error with systemd's own name in the message, and the sequence
/// ends at the stop, nothing after it (step 42).
#[test]
fn ns7a_11_the_off_keeps_systemds_not_loaded_stop_strict() {
    let (_server, m, log) = gateway_switch_manager(true);
    let caller = Caller(":1.42".into());
    let unit = format!("{}.service", pai_core::gateway_cfg::SERVICE_NAME);
    match m.set_gateway_enabled(&caller, false) {
        Err(ManagerError::Service(ServiceError(msg))) => assert!(
            msg.contains("org.freedesktop.systemd1.NoSuchUnit"),
            "systemd's own answer travels in the failure: {msg:?}"
        ),
        other => panic!(
            "the stop's not-loaded answer is no ok: {other:?}, log {:?}",
            logged(&log)
        ),
    }
    assert_eq!(
        logged(&log),
        [format!("StopUnit {unit} replace")],
        "the sequence ended at the stop, nothing after it"
    );
}

/// NS7a: only the not-loaded answer is tolerated: a refusal of
/// `ResetFailedUnit` and one of `StopUnit` stay the service manager's own
/// failure, their message kept (step 42).
#[test]
fn the_components_switch_keeps_systemds_other_failures() {
    use super::super::service::{Component, ComponentControl};
    let denied = "Access denied";
    let (_server, _client, components, _log) = components_knobs(false, Some(denied), None, false);
    match components.reset_failed(Component::Gateway) {
        Err(ServiceError(m)) => assert!(m.contains(denied), "{m:?}"),
        other => panic!("{other:?}"),
    }
    let (_server, _client, components, _log) = components_knobs(false, None, Some(denied), false);
    match components.stop(Component::Gateway) {
        Err(ServiceError(m)) => assert!(m.contains(denied), "{m:?}"),
        other => panic!("{other:?}"),
    }
}

/// NS7a (D1 review S1): only `NoSuchUnit` is tolerated, by its exact name:
/// any other error in systemd's own namespace ends the sequence. The
/// stand-in's reset answering `UnitMasked` (systemd's answer for a masked
/// unit, `bus_unit_validate_load_state`'s `UNIT_MASKED` branch, its message
/// `Unit <unit> is masked.`) is the components' failure, message kept.
#[test]
fn the_components_switch_tolerates_only_systemds_no_such_unit() {
    use super::super::service::{Component, ComponentControl};
    let (_server, _client, components, _log) = components_knobs(false, None, None, true);
    match components.reset_failed(Component::Gateway) {
        Err(ServiceError(m)) => assert!(m.contains("masked"), "{m:?}"),
        other => panic!("{other:?}"),
    }
}

// ── Authenticate over D-Bus ─────────────────────────────────────────
type AuthCore = Manager<
    super::super::service::fakes::FakeService,
    super::super::service::fakes::FakeAuthority,
    super::super::service::fakes::FakeResolver,
>;

/// The bff's bus name in these tests.
const BFF: &str = ":1.9";

/// A core taking [`BFF`] for the bff's account, over the fake accounts
/// (alice an administrator, bob not), and its checker's log.
fn auth_core(
    passwords: super::super::service::fakes::FakePasswords,
) -> (Arc<AuthCore>, crate::manager::service::fakes::Checked) {
    use super::super::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
    let checked = passwords.checked.clone();
    let core = super::super::service::fakes::handed(Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&Caller(BFF.into())),
        FakeResolver::lan(),
    ))
    .with_group(FakeGroup::new())
    .with_passwords(passwords);
    (Arc::new(core), checked)
}

/// `core` served peer to peer on a socket pair (never a bus), a client
/// stamping `sender` as the bus would; the server connection to keep.
fn auth_connect(core: &Arc<AuthCore>, sender: Option<&str>) -> (Connection, Connection) {
    use std::os::unix::net::UnixStream;
    use zbus::blocking::connection::Builder;
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let iface = ManagerInterface::new(core.clone());
    let server = std::thread::spawn(move || {
        Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at(OBJECT_PATH, iface)
            .expect("serve_at")
            .build()
            .expect("server connection")
    });
    let client = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("client connection");
    if let Some(name) = sender {
        client.inner().set_unique_name(name).expect("unique name");
    }
    (server.join().expect("server thread"), client)
}

/// `Authenticate(ss)`: the reply body, or the error (name, message).
fn authenticate(
    client: &Connection,
    user: &str,
    password: &str,
) -> Result<zbus::Message, (String, String)> {
    client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "Authenticate",
            &(user, password),
        )
        .map_err(|e| match e {
            zbus::Error::MethodError(name, detail, _) => {
                (name.to_string(), detail.unwrap_or_default())
            }
            zbus::Error::FDO(e) => {
                use zbus::DBusError;
                (
                    e.name().to_string(),
                    e.description().unwrap_or_default().to_string(),
                )
            }
            other => panic!("Authenticate: not a method error reply: {other:?}"),
        })
}

/// From the bff: `Authenticate(ss) -> (bb)`, (ok, can_configure).
#[test]
fn the_bff_authenticates_over_dbus() {
    let (core, checked) = auth_core(super::super::service::fakes::FakePasswords::new());
    let (_server, client) = auth_connect(&core, Some(BFF));
    for (user, password, expected) in [
        ("alice", "s3cret-Pw", (true, true)),
        ("bob", "hunter2!", (true, false)),
        ("alice", "wrong", (false, false)),
        ("mallory", "s3cret-Pw", (false, false)),
        ("", "s3cret-Pw", (false, false)),
        ("alice", "", (false, false)),
    ] {
        let reply =
            authenticate(&client, user, password).unwrap_or_else(|e| panic!("{user:?}: {e:?}"));
        assert_eq!(
            reply.body().signature().to_string(),
            "(bb)",
            "{user:?}: the reply is two booleans"
        );
        let got: (bool, bool) = reply.body().deserialize().expect("(bb)");
        assert_eq!(got, expected, "{user:?} / {password:?}");
    }
    assert_eq!(
        checked.lock().unwrap().len(),
        4,
        "the empty user and password are never checked"
    );
}

/// Any other sender, or none, is NotAuthorized and no password is checked.
#[test]
fn only_the_bff_may_authenticate_over_dbus() {
    for sender in [Some(":1.42"), None] {
        let (core, checked) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (_server, client) = auth_connect(&core, sender);
        let err = authenticate(&client, "alice", "s3cret-Pw").expect_err("refused");
        assert_eq!(err.0, format!("{PREFIX}NotAuthorized"), "{sender:?}");
        assert!(!err.1.contains("s3cret-Pw"), "{err:?}");
        assert_eq!(*checked.lock().unwrap(), vec![], "{sender:?}");
    }
}

/// A failing checker replies Service with its message, never the
/// password.
#[test]
fn a_failing_checker_replies_service_without_the_password() {
    let failure = "pam_start: Critical error - immediate abort";
    let (core, _) = auth_core(super::super::service::fakes::FakePasswords::failing(
        failure,
    ));
    let (_server, client) = auth_connect(&core, Some(BFF));
    let err = authenticate(&client, "alice", "s3cret-Pw").expect_err("a failure");
    assert_eq!(err, (format!("{PREFIX}Service"), failure.to_string()));
}

/// The bff is recognised by its uid alone: the caller's uid must equal
/// the `private-ai-bff` user's, and either unknown is no (no such user
/// installed is nobody, root included).
#[test]
fn the_bff_is_the_caller_with_the_bff_users_uid() {
    assert!(is_bff_uid(Some(990), Some(990)));
    assert!(!is_bff_uid(Some(1000), Some(990)));
    assert!(!is_bff_uid(Some(0), Some(990)), "root is not the bff");
    assert!(!is_bff_uid(None, Some(990)));
    assert!(!is_bff_uid(Some(0), None));
    assert!(!is_bff_uid(Some(990), None));
    assert!(!is_bff_uid(None, None));
}

// ── Acting for a signed-in user: the `As` methods ────────────────────
// Every call here is refused before a path is resolved, or asks a fake
// only, so these never reach `paths::`. The bff's calls that can succeed
// are in `manager_dbus_principal_e2e`.

use super::super::service::fakes;

/// The membership questions [`principal_core`]'s accounts are asked.
type Admins = std::sync::Arc<std::sync::Mutex<Vec<String>>>;
/// One `As` method, called with `principal` as its first argument (the
/// order the design pins: `StartAs(s principal, s id)`).
type AsCall = fn(&Connection, &str) -> Result<zbus::Message, (String, String)>;

/// A method call on the interface: Ok(reply), or Err((name, message)).
fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<zbus::Message, (String, String)>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
{
    conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
        .map_err(|e| match e {
            zbus::Error::MethodError(name, detail, _) => {
                (name.to_string(), detail.unwrap_or_default())
            }
            zbus::Error::FDO(e) => {
                use zbus::DBusError;
                (
                    e.name().to_string(),
                    e.description().unwrap_or_default().to_string(),
                )
            }
            other => panic!("{method}: not a method error reply: {other:?}"),
        })
}

fn body<T: for<'de> zbus::zvariant::DynamicDeserialize<'de>>(m: &zbus::Message) -> T {
    m.body().deserialize().expect("reply body")
}

/// The `As` methods, each with its own arguments after the principal.
fn as_methods() -> [(&'static str, AsCall); 11] {
    [
        ("StartAs", |c, p| call(c, "StartAs", &(p, "default"))),
        ("StopAs", |c, p| call(c, "StopAs", &(p, "default"))),
        ("RestartAs", |c, p| call(c, "RestartAs", &(p, "default"))),
        ("ReadFileAs", |c, p| {
            call(c, "ReadFileAs", &(p, "models.ini"))
        }),
        ("WriteFileAs", |c, p| {
            call(c, "WriteFileAs", &(p, "models.ini", "", false))
        }),
        ("WriteFileIfAs", |c, p| {
            call(c, "WriteFileIfAs", &(p, "models.ini", "", ""))
        }),
        ("SetBootEnabledAs", |c, p| {
            call(c, "SetBootEnabledAs", &(p, "default", true))
        }),
        ("SetInstanceProfileServerAs", |c, p| {
            call(c, "SetInstanceProfileServerAs", &(p, "default", "default"))
        }),
        ("SetInstanceProfileShadowEnabledAs", |c, p| {
            call(
                c,
                "SetInstanceProfileShadowEnabledAs",
                &(p, "gpu", "d4e5f6a7", false),
            )
        }),
        ("CreateServerProfileAs", |c, p| {
            call(
                c,
                "CreateServerProfileAs",
                &(p, "llama.cpp", "db-p", 8123u16),
            )
        }),
        ("DeleteServerProfileAs", |c, p| {
            call(c, "DeleteServerProfileAs", &(p, "llama.cpp", "db-p"))
        }),
    ]
}

/// [`auth_core`] (polkit would allow the caller everything, `alice` is a
/// member of `pai`, `bob` is not), with the log of the membership
/// questions its accounts are asked.
fn principal_core(passwords: fakes::FakePasswords) -> (Arc<AuthCore>, Admins) {
    let admins = passwords.asked_admin.clone();
    let (core, _checked) = auth_core(passwords);
    (core, admins)
}

fn asked_admin(admins: &Admins) -> Vec<String> {
    admins.lock().unwrap().clone()
}
fn asked_bff(c: &AuthCore) -> Vec<Caller> {
    c.authority().asked_bff.lock().unwrap().clone()
}
fn polkit(c: &AuthCore) -> Vec<(Caller, Action)> {
    c.authority().asked.lock().unwrap().clone()
}
fn polkit_quiet(c: &AuthCore) -> Vec<(Caller, Action)> {
    c.authority().asked_quietly.lock().unwrap().clone()
}
fn service_calls(c: &AuthCore) -> Vec<fakes::Call> {
    c.service().calls.lock().unwrap().clone()
}
fn no_calls() -> Vec<fakes::Call> {
    Vec::new()
}

/// A caller that is not the bff naming a principal: NotAuthorized for
/// every `As` method, the membership never looked up, polkit never asked,
/// nothing done. The caller is one polkit would allow everything, so a
/// call downgraded to the caller's own would have gone through.
#[test]
fn an_as_method_from_a_caller_that_is_not_the_bff_is_refused_over_dbus() {
    for sender in [Some(":1.42"), Some(":1.7"), None] {
        let (c, admins) = principal_core(fakes::FakePasswords::new());
        let (_server, client) = auth_connect(&c, sender);
        for (method, f) in as_methods() {
            let e = f(&client, "alice")
                .expect_err(&format!("{method} from a caller that is not the bff"));
            assert_eq!(e.0, format!("{PREFIX}NotAuthorized"), "{method}");
        }
        assert_eq!(
            asked_admin(&admins),
            Vec::<String>::new(),
            "a membership looked up for a caller that is not the bff"
        );
        assert_eq!(
            polkit(&c),
            vec![],
            "polkit asked, so the call ran as the caller's own"
        );
        assert_eq!(polkit_quiet(&c), vec![], "not even the quiet question");
        assert_eq!(
            service_calls(&c),
            no_calls(),
            "a caller that is not the bff started nothing"
        );
        if let Some(name) = sender {
            assert_eq!(
                asked_bff(&c),
                vec![Caller(name.to_string()); as_methods().len()],
                "{sender:?}: the caller is checked first, once per call"
            );
        }
    }
}

/// The bff naming a member reaches the core as that principal's request:
/// the stop runs, the membership is asked once per call and polkit never.
/// The gate runs before the method's own check: the id and the file name
/// are refused after the membership question, and nothing reaches the
/// service manager.
#[test]
fn an_as_method_from_the_bff_reaches_the_core_with_the_principal_over_dbus() {
    let (c, admins) = principal_core(fakes::FakePasswords::new());
    let (_server, client) = auth_connect(&c, Some(BFF));
    call(&client, "StopAs", &("alice", "default")).expect("StopAs for a member");
    let e = call(&client, "SetBootEnabledAs", &("alice", "../x", true))
        .expect_err("SetBootEnabledAs of an invalid id");
    assert_eq!(e.0, format!("{PREFIX}InvalidId"), "the id, after the gate");
    let e = call(&client, "ReadFileAs", &("alice", "server.ini"))
        .expect_err("ReadFileAs of a bad name");
    assert_eq!(
        e.0,
        format!("{PREFIX}BadFileName"),
        "the name, after the gate"
    );
    let e = call(&client, "WriteFileAs", &("alice", "server.ini", "x", false))
        .expect_err("WriteFileAs of a bad name");
    assert_eq!(
        e.0,
        format!("{PREFIX}BadFileName"),
        "the name, after the gate"
    );
    let e = call(&client, "WriteFileIfAs", &("alice", "server.ini", "x", ""))
        .expect_err("WriteFileIfAs of a bad name");
    assert_eq!(
        e.0,
        format!("{PREFIX}BadFileName"),
        "the name, after the gate"
    );
    assert_eq!(
        service_calls(&c),
        vec![fakes::Call::Stop("default".into())],
        "the member's stop ran, nothing else"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(); 5],
        "the membership of the name the caller vouches for, once per call"
    );
    assert_eq!(
        asked_bff(&c),
        vec![Caller(BFF.into()); 5],
        "the caller is checked first, at every call"
    );
    assert_eq!(
        polkit(&c),
        vec![],
        "polkit asked, so the call ran as the bff's own, not for the principal"
    );
    assert_eq!(
        polkit_quiet(&c),
        vec![],
        "not even the quiet question, the one that decides a read"
    );
}

/// The bff naming an account that is no member of `pai` (bob) or is
/// unknown (mallory): NotAuthorized, the membership asked for that name,
/// polkit never, nothing done.
#[test]
fn an_as_method_for_a_principal_who_is_no_member_is_refused_over_dbus() {
    for user in ["bob", "mallory"] {
        let (c, admins) = principal_core(fakes::FakePasswords::new());
        let (_server, client) = auth_connect(&c, Some(BFF));
        for (method, f) in as_methods() {
            let e = f(&client, user).expect_err(&format!("{method} for {user}"));
            assert_eq!(e.0, format!("{PREFIX}NotAuthorized"), "{method} for {user}");
        }
        assert_eq!(
            asked_admin(&admins),
            vec![user.to_string(); as_methods().len()],
            "the membership of {user}: asked once per `As` method, and it says no"
        );
        assert_eq!(
            polkit(&c),
            vec![],
            "polkit asked for a principal it refuses: the call ran as the bff's own"
        );
        assert_eq!(
            service_calls(&c),
            no_calls(),
            "{user}: a refused principal started nothing"
        );
    }
}

/// A principal name the manager will not take is refused before the
/// account behind it is looked up: empty, one with a control character,
/// one over the 256 bytes the bff itself bounds. A name with spaces is
/// well formed, so it is asked about whole: the face may not trim it.
#[test]
fn an_ill_formed_principal_is_refused_before_the_account_is_asked_over_dbus() {
    let long = "x".repeat(257);
    for name in ["", "a\nb", long.as_str()] {
        let (c, admins) = principal_core(fakes::FakePasswords::new());
        let (_server, client) = auth_connect(&c, Some(BFF));
        let e =
            call(&client, "StopAs", &(name, "default")).expect_err("StopAs for an ill-formed name");
        assert_eq!(e.0, format!("{PREFIX}NotAuthorized"), "{name:?}");
        assert_eq!(
            asked_admin(&admins),
            Vec::<String>::new(),
            "the account of {name:?} was looked up"
        );
        assert_eq!(service_calls(&c), no_calls(), "{name:?}");
    }
    let (c, admins) = principal_core(fakes::FakePasswords::new());
    let (_server, client) = auth_connect(&c, Some(BFF));
    let e = call(&client, "StopAs", &(" Alice ", "default"))
        .expect_err("StopAs for a name with spaces");
    assert_eq!(e.0, format!("{PREFIX}NotAuthorized"));
    assert_eq!(
        asked_admin(&admins),
        vec![" Alice ".to_string()],
        "the name travelled whole: no trim, no folding"
    );
}

/// `Version() -> (su)`: the framework version this crate was built with,
/// beside the protocol number of the `As` methods. It needs no right: a
/// named caller, another caller and no sender at all all get it, and it
/// asks nobody anything.
#[test]
fn version_answers_the_framework_version_and_the_protocol_over_dbus() {
    for sender in [Some(BFF), Some(":1.42"), None] {
        let (c, admins) = principal_core(fakes::FakePasswords::new());
        let (_server, client) = auth_connect(&c, sender);
        let reply = call(&client, "Version", &()).expect("Version");
        assert_eq!(
            reply.body().signature().to_string(),
            "(su)",
            "{sender:?}: the reply is a string and a uint32"
        );
        assert_eq!(
            body::<(String, u32)>(&reply),
            (env!("CARGO_PKG_VERSION").to_string(), 30),
            "{sender:?}: the framework version and the protocol"
        );
        assert!(
            polkit(&c).is_empty() && polkit_quiet(&c).is_empty(),
            "{sender:?}: Version asks polkit nothing"
        );
        assert!(
            asked_bff(&c).is_empty() && asked_admin(&admins).is_empty(),
            "{sender:?}: Version checks no account"
        );
        assert!(
            service_calls(&c).is_empty(),
            "{sender:?}: Version touches nothing"
        );
    }
}

/// E2E phase: UL1b review, the shape of the create verb on the bus
/// (`ARCHITECTURE.md`, "Amendment: generated ids", "The verb"): `CreateInstance`
/// takes the engine, the INSTANCE profile, the label, the host and the port, and
/// NO id, so `(ssssq)`, and its reply is the id the manager drew beside the
/// port, `(sq)`. The section it writes carries the drawn id, the label, the
/// engine and the port. The body of the retired verb, `(sss)`, is no call and
/// writes nothing.
#[cfg(test)]
pub(crate) fn manager_ul1b_dbus_create_shape_e2e() {
    use super::super::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\nPort = 8080\n",
    )
    .expect("record");
    for (name, port) in [("default", 8080), ("free", 8123)] {
        std::fs::write(
            sys.join(format!("server@{name}.ini")),
            format!("[Server]\nPort = {port}\nHostname = 127.0.0.1\n"),
        )
        .expect("profile");
    }
    std::fs::write(
        sys.join("instance-profiles.ini"),
        "[default]\nServerProfile = default\n\n[free]\nServerProfile = free\n",
    )
    .expect("instance-profiles.ini");
    std::fs::write(sys.join("models.ini"), "[*]\non = true\n").expect("pool");

    let connect = |core: &Arc<Core>, sender: Option<&str>| -> (Connection, Connection) {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let iface = ManagerInterface::new(core.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let client = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        if let Some(name) = sender {
            client.inner().set_unique_name(name).expect("unique name");
        }
        (server.join().expect("server thread"), client)
    };
    let core = || -> Arc<Core> {
        Arc::new(
            Manager::new(
                FakeService::new().stopped(),
                FakeAuthority::new(true),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_gpus(fakes::FakeGpus::new(&[("CUDA0", 400_000)]))
            .with_id_random(fakes::Draws(&[[0x0a, 0x1b, 0x2c, 0x3d]]).call()),
        )
    };
    fn call<B>(client: &Connection, method: &str, body: &B) -> Result<zbus::Message, zbus::Error>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        client.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
    }
    let record = || std::fs::read_to_string(sys.join("instances.ini")).expect("record");

    let c = core();
    let (_server, client) = connect(&c, Some(":1.42"));

    // The new body: (engine, instance profile, label, host, port).
    let r = call(
        &client,
        "CreateInstance",
        &("llama.cpp", "free", "Coding box", "127.0.0.1", 8699u16),
    )
    .expect("UL1b: CreateInstance of the (ssssq) body");
    assert_eq!(
        r.body().signature().to_string(),
        "(sq)",
        "UL1b: the reply carries the drawn id beside the port"
    );
    let (id, port): (String, u16) = r.body().deserialize().expect("reply body");
    assert_eq!(
        (id.as_str(), port),
        ("0a1b2c3d", 8699),
        "UL1b: the id is the drawn one, the port the one the verb was given"
    );
    let got = record();
    let keys = |key: &str| -> Option<String> {
        pai_core::ini::section_keys(&got, &id)
            .into_iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    };
    assert_eq!(
        (
            keys("InstanceProfile").as_deref(),
            keys("Label").as_deref(),
            keys("Engine").as_deref(),
            keys("Port").as_deref(),
        ),
        (
            Some("free"),
            Some("Coding box"),
            Some("llama.cpp"),
            Some("8699")
        ),
        "UL1b: the section the verb wrote carries the profile, the label, the \
         engine and the port it was given: {got}"
    );

    // The retired shape: a body of (sss) names no verb, and writes nothing.
    let before = record();
    let retired = call(&client, "CreateInstance", &("llama.cpp", "db-1", "free"))
        .expect_err("UL1b: the (sss) body of the retired verb is no call");
    assert!(
        !record().contains("[db-1]"),
        "UL1b: the call of the retired body wrote no record: {retired:?}"
    );
    assert_eq!(
        record(),
        before,
        "UL1b: the call of the retired body left the record as it stood"
    );
}

/// M8: `serve` spawns the re-key loop after the name is owned (after `build`),
/// guarded by `rekey_failed()`, and the spawn runs the loop. The loop is not
/// run inline: `serve` returns the connection.
#[test]
fn m8_serve_spawns_the_rekey_after_the_name_is_owned() {
    let src = include_str!("dbus.rs");
    let at = src.find("pub fn serve() ").expect("serve");
    let rest = &src[at..];
    let end = rest.find("\n}\n").expect("the end of serve");
    let body: String = rest[..end]
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let build = body.find(".build()").expect("the connection is built");
    let guard = body
        .find("rekey_failed()")
        .expect("no rekey_failed() guard");
    assert!(build < guard, "the guard comes after the build:\n{body}");
    let spawn = guard
        + body[guard..]
            .find("spawn(")
            .expect("no spawn after the guard");
    let call = spawn
        + body[spawn..]
            .find("rekey_")
            .expect("the loop is not spawned");
    assert!(call > spawn, "{body}");
}

// ── M5b: the Hugging Face token's verbs over D-Bus ──────────────────

/// The reply's error name of a call, the bus's own name for a refusal.
fn error_name(result: zbus::Result<zbus::Message>) -> String {
    match result {
        Err(zbus::Error::MethodError(name, _, _)) => name.to_string(),
        Err(zbus::Error::FDO(e)) => {
            use zbus::DBusError;
            e.name().to_string()
        }
        other => panic!("not a method error reply: {other:?}"),
    }
}

/// The four verbs answer NotAuthorized to any sender but the bff's, or to no
/// sender, and nothing is run for them.
#[test]
fn m5b_the_hf_verbs_over_dbus_refuse_any_other_sender() {
    let text = pai_core::hf_account::Record {
        access: pai_core::hf::Token("hf_oauth_A1b2C3".into()),
        refresh: pai_core::hf::Token("hf_oauth_R9x8Y7".into()),
        issued_at: 1_700_000_000,
        expires_at: 1_700_028_800,
        scopes: vec!["gated-repos".into()],
        account: "alice-hf".into(),
        client_id: "0123abcd-ef01".into(),
    }
    .render()
    .expect("a rule-abiding record renders");
    let hex = "0".repeat(64);
    for sender in [Some(":1.42"), None] {
        let (core, _) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (_server, client) = auth_connect(&core, sender);
        let names = [
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "SetHfTokenAs",
                &("alice", text.as_str()),
            )),
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "ClearHfTokenAs",
                &"alice",
            )),
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "HfCredentials",
                &(),
            )),
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "RefreshHfToken",
                &(hex.as_str(), text.as_str()),
            )),
        ];
        for name in names {
            assert_eq!(name, format!("{PREFIX}NotAuthorized"), "{sender:?}");
        }
    }
}

/// From a sender that is not the bff's, a malformed record is still
/// NotAuthorized (the gate answers before the record is judged), for
/// `SetHfTokenAs` and `RefreshHfToken`.
#[test]
fn m5b_a_non_bff_sender_with_a_malformed_record_is_refused_over_dbus() {
    let bad = "[Hf]\nAccessToken = hf_\"A1b2C3\nRefreshToken = hf_oauth_R9x8Y7\nIssuedAt = 1700000000\nExpiresAt = 1700028800\nScopes = gated-repos\nAccount = alice-hf\nClientId = 0123abcd-ef01\n";
    let hex = "0".repeat(64);
    for sender in [Some(":1.42"), None] {
        let (core, _) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (_server, client) = auth_connect(&core, sender);
        let names = [
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "SetHfTokenAs",
                &("alice", bad),
            )),
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "RefreshHfToken",
                &(hex.as_str(), bad),
            )),
        ];
        for name in names {
            assert_eq!(name, format!("{PREFIX}NotAuthorized"), "{sender:?}");
        }
    }
}

/// GW2b: the key verbs' acting forms over D-Bus refuse any sender but the
/// bff's, before a key is drawn or a record read.
#[test]
fn gw2b_the_key_as_verbs_over_dbus_refuse_any_other_sender() {
    let hex = "0".repeat(8);
    for sender in [Some(":1.42"), None] {
        let (core, _) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (_server, client) = auth_connect(&core, sender);
        let names = [
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "CreateApiKeyAs",
                &("alice", "laptop"),
            )),
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "ListApiKeysAs",
                &("alice",),
            )),
            error_name(client.call_method(
                None::<&str>,
                OBJECT_PATH,
                Some(INTERFACE),
                "DeleteApiKeyAs",
                &("alice", hex.as_str()),
            )),
        ];
        for name in names {
            assert_eq!(name, format!("{PREFIX}NotAuthorized"), "{sender:?}");
        }
    }
}

/// GW2b: the plain key verbs over D-Bus ask `configure`; a caller the
/// authority refuses is NotAuthorized, with nothing drawn or read.
#[test]
fn gw2b_the_plain_key_verbs_over_dbus_refuse_an_unauthorized_caller() {
    use super::super::service::fakes::{
        handed, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    let core = Arc::new(
        handed(Manager::new(
            FakeService::new(),
            FakeAuthority::new(false).bff(&Caller(BFF.into())),
            FakeResolver::lan(),
        ))
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new()),
    );
    let (_server, client) = auth_connect(&core, Some(":1.42"));
    let names = [
        error_name(client.call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "CreateApiKey",
            &("laptop",),
        )),
        error_name(client.call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "ListApiKeys",
            &(),
        )),
        error_name(client.call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "DeleteApiKey",
            &("0a1b2c3d",),
        )),
    ];
    for name in names {
        assert_eq!(name, format!("{PREFIX}NotAuthorized"));
    }
}

/// GW2b: a key name the rule refuses is answered `Invalid` over D-Bus, from
/// the bff's account for a member of `pai`.
#[test]
fn gw2b_a_bad_key_name_is_invalid_over_dbus() {
    let (core, _) = auth_core(super::super::service::fakes::FakePasswords::new());
    let (_server, client) = auth_connect(&core, Some(BFF));
    let name = error_name(client.call_method(
        None::<&str>,
        OBJECT_PATH,
        Some(INTERFACE),
        "CreateApiKeyAs",
        &("alice", "a;b"),
    ));
    assert_eq!(name, format!("{PREFIX}Invalid"));
}

/// The record's verbs over D-Bus, server side, in one isolated phase: `(ss)`
/// Set and Refresh, `(s)` Clear, `()` HfCredentials answering the text, `""`
/// with none. The refresh with its arguments swapped is refused, nothing changes.
#[test]
fn m5b_the_hf_record_round_trips_over_dbus() {
    pai_core::isolated::isolated(
        "manager::dbus::tests::m5b_the_hf_record_round_trips_over_dbus",
        m5b_the_hf_record_round_trips_over_dbus_phase,
    );
}

fn m5b_the_hf_record_round_trips_over_dbus_phase() {
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let stored = pai_core::hf_account::Record {
        access: pai_core::hf::Token("hf_oauth_A1b2C3".into()),
        refresh: pai_core::hf::Token("hf_oauth_R9x8Y7".into()),
        issued_at: 1_700_000_000,
        expires_at: 1_700_028_800,
        scopes: vec!["gated-repos".into()],
        account: "alice-hf".into(),
        client_id: "0123abcd-ef01".into(),
    }
    .render()
    .expect("renders");
    let next = "[Hf]\nAccessToken = hf_oauth_N3w\nRefreshToken = hf_oauth_N3wR\nIssuedAt = 1700100000\nExpiresAt = 1700128800\nScopes = gated-repos\nAccount = someone-else\nClientId = ffff0000\n";
    let hash: String = Sha256::digest(b"hf_oauth_R9x8Y7")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let (core, _) = auth_core(super::super::service::fakes::FakePasswords::new());
    let (_server, client) = auth_connect(&core, Some(BFF));
    let text = |reply: zbus::Result<zbus::Message>| -> String {
        reply
            .expect("a reply")
            .body()
            .deserialize::<String>()
            .expect("a string")
    };
    client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "SetHfTokenAs",
            &("alice", stored.as_str()),
        )
        .expect("set");
    client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "RefreshHfToken",
            &(hash.as_str(), next),
        )
        .expect("refresh");
    let swapped = client.call_method(
        None::<&str>,
        OBJECT_PATH,
        Some(INTERFACE),
        "RefreshHfToken",
        &(next, hash.as_str()),
    );
    assert!(swapped.is_err(), "swapped arguments were applied");
    let read = text(client.call_method(
        None::<&str>,
        OBJECT_PATH,
        Some(INTERFACE),
        "HfCredentials",
        &(),
    ));
    assert!(read.contains("AccessToken = hf_oauth_N3w"), "{read}");
    assert!(read.contains("Account = alice-hf"), "{read}");
    client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "ClearHfTokenAs",
            &"alice",
        )
        .expect("clear");
    let none = text(client.call_method(
        None::<&str>,
        OBJECT_PATH,
        Some(INTERFACE),
        "HfCredentials",
        &(),
    ));
    assert_eq!(none, "");
}

// ── An older manager answers no Version (LO1) ────────────────────────────

#[cfg(test)]
mod version_unknown_method {
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;

    /// A served object with no `Version`: the manager before the method.
    struct OlderManager;

    #[zbus::interface(name = "org.privateai.Manager1")]
    impl OlderManager {
        fn ping(&self) -> u32 {
            1
        }

        /// The bus's own `UnknownMethod` error, as an older object answers a
        /// method it does not have: the reply is the FDO error, not a method error.
        fn version(&self) -> zbus::fdo::Result<(String, u32)> {
            Err(zbus::fdo::Error::UnknownMethod("no Version".to_string()))
        }
    }

    /// The bus answers the call with `org.freedesktop.DBus.Error.UnknownMethod`,
    /// which the client reads as "no version": `Ok(None)`, not an error.
    #[test]
    fn version_of_an_older_manager_is_none_not_an_error() {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(pai_core::client::dbus::OBJECT_PATH, OlderManager)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let conn = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        let _server = server.join().expect("server thread");
        let client = pai_core::client::dbus::DbusClient::new(conn);
        assert!(client
            .version()
            .expect("an older manager is no error")
            .is_none());
    }
}

/// GW2b: a plain create over D-Bus succeeds for a caller the authority allows,
/// the key text comes back, and the authority was asked `configure` of the
/// sender. Isolated: the create writes the record.
#[test]
fn gw2b_a_plain_create_succeeds_over_dbus_and_asks_configure() {
    pai_core::isolated::isolated(
        "manager::dbus::tests::gw2b_a_plain_create_succeeds_over_dbus_and_asks_configure",
        gw2b_a_plain_create_succeeds_over_dbus_and_asks_configure_phase,
    );
}

fn gw2b_a_plain_create_succeeds_over_dbus_and_asks_configure_phase() {
    use super::super::service::fakes::FakePasswords;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let (core, _) = auth_core(FakePasswords::new());
    let (_server, client) = auth_connect(&core, Some(":1.42"));
    let reply = client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "CreateApiKey",
            &("laptop",),
        )
        .expect("a key");
    let text: String = body(&reply);
    assert!(text.starts_with("pai_"), "{text}");
    assert_eq!(
        *core.authority().asked.lock().unwrap(),
        vec![(Caller(":1.42".into()), Action::Configure)]
    );
}

/// GW2b2: the gateway's uid is the only one `is_gateway_uid` takes. An unknown
/// account (no `private-ai-gateway` user) takes nobody, and root is refused.
#[test]
fn gw2d_the_gateway_is_recognised_by_its_uid_alone() {
    use super::is_gateway_uid;
    assert!(is_gateway_uid(Some(991), Some(991)));
    assert!(!is_gateway_uid(Some(1000), Some(991)));
    assert!(
        !is_gateway_uid(Some(990), Some(991)),
        "the bff is not the gateway"
    );
    assert!(
        !is_gateway_uid(None, Some(991)),
        "a failed lookup is nobody"
    );
    assert!(
        !is_gateway_uid(Some(991), None),
        "no such account takes nobody"
    );
    assert!(!is_gateway_uid(Some(0), Some(0)), "root is not the gateway");
}

/// GW2b2 over D-Bus: `GatewayConfig` answers the gateway's sender a JSON text
/// (the transport's answer, as `EngineSync`'s is), and refuses any other sender.
#[test]
fn gw2d_the_gateway_config_is_answered_over_dbus_to_the_gateway_only() {
    pai_core::isolated::isolated(
        "manager::dbus::tests::gw2d_the_gateway_config_is_answered_over_dbus_to_the_gateway_only",
        gw2d_the_gateway_config_is_answered_over_dbus_to_the_gateway_only_phase,
    );
}

fn gw2d_the_gateway_config_is_answered_over_dbus_to_the_gateway_only_phase() {
    use super::super::service::fakes::{
        FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let core = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).gateway(&Caller(":1.77".into())),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new()),
    );
    let (_server, client) = auth_connect(&core, Some(":1.77"));
    // GW2b2 green guard: the gateway's account stays open to the reads with no gate.
    let listed: Vec<String> = client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "ListInstances",
            &(),
        )
        .expect("GW2b2: the gateway reads the instances")
        .body()
        .deserialize()
        .expect("the list of ids");
    assert!(
        listed.is_empty(),
        "GW2b2: no instances on this fixture: {listed:?}"
    );
    let reply = client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "GatewayConfig",
            &(),
        )
        .expect("the gateway is answered");
    let text: String = reply.body().deserialize().expect("a JSON text");
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("the text is JSON");
    assert_eq!(
        parsed["backends"],
        serde_json::json!([]),
        "GW2b2: a node with no instances answers no backends"
    );
    assert_eq!(
        parsed["keyless"],
        serde_json::json!(true),
        "NK1: a node with no record is keyless over D-Bus"
    );
    drop(client);
    let (_server, other) = auth_connect(&core, Some(":1.42"));
    assert_eq!(
        error_name(other.call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "GatewayConfig",
            &(),
        )),
        format!("{PREFIX}NotAuthorized"),
        "GW2b2: a sender that is not the gateway is refused"
    );
}

/// NS2 over D-Bus: `NodeSettings()` answers any sender a JSON text of the route's
/// shape (no right asked: polkit says no to everything here), and refuses the
/// gateway's sender.
#[test]
fn ns2_node_settings_are_answered_over_dbus_to_any_sender_but_the_gateway() {
    pai_core::isolated::isolated(
        "manager::dbus::tests::ns2_node_settings_are_answered_over_dbus_to_any_sender_but_the_gateway",
        ns2_node_settings_are_answered_over_dbus_to_any_sender_but_the_gateway_phase,
    );
}

fn ns2_node_settings_are_answered_over_dbus_to_any_sender_but_the_gateway_phase() {
    use super::super::service::fakes::{
        FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let core = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(false).gateway(&Caller(":1.77".into())),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new()),
    );
    let (_server, client) = auth_connect(&core, Some(":1.42"));
    let reply = client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "NodeSettings",
            &(),
        )
        .expect("NS2: any local caller is answered");
    let text: String = reply.body().deserialize().expect("a JSON text");
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("the text is JSON");
    assert_eq!(
        parsed["settings"]["node.engine-ports"],
        serde_json::json!({"value": null, "effective": "23620-23699", "reason": null})
    );
    assert_eq!(parsed["gatewaySource"], serde_json::json!("manager"));
    drop(client);
    let (_server, other) = auth_connect(&core, Some(":1.77"));
    assert_eq!(
        error_name(other.call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "NodeSettings",
            &(),
        )),
        format!("{PREFIX}NotAuthorized"),
        "NS2: the gateway's sender is refused"
    );
}

/// NK2 over D-Bus: the JSON text of `NodeSettings()` carries the gateway's
/// `open` word; an installed gateway on the wildcard with no key is `network`.
#[test]
fn nk2_the_open_word_is_answered_over_dbus() {
    pai_core::isolated::isolated(
        "manager::dbus::tests::nk2_the_open_word_is_answered_over_dbus",
        nk2_the_open_word_is_answered_over_dbus_phase,
    );
}

fn nk2_the_open_word_is_answered_over_dbus_phase() {
    use super::super::service::fakes::{
        FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    std::fs::write(
        crate::paths::system_config_dir().join("gateway.ini"),
        "[Gateway]\nBind = all\n",
    )
    .expect("seed gateway.ini");
    let core = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(false),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new()),
    );
    let (_server, client) = auth_connect(&core, Some(":1.42"));
    let reply = client
        .call_method(
            None::<&str>,
            OBJECT_PATH,
            Some(INTERFACE),
            "NodeSettings",
            &(),
        )
        .expect("NK2: any local caller is answered");
    let text: String = reply.body().deserialize().expect("a JSON text");
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("the text is JSON");
    assert_eq!(
        parsed["gateway"]["installed"],
        serde_json::json!(true),
        "NK2: the premise"
    );
    assert_eq!(
        parsed["gateway"]["open"],
        serde_json::json!("network"),
        "NK2: no key, Bind = all, over D-Bus"
    );
}

/// BL3b: `SetInstanceBind` on the bus is `(sssbs)` (the instance, the choice,
/// the port as text, the dynamic flag, the revision) and its `As` form takes the
/// principal first. A stale revision and an unknown instance are refused, the
/// record kept; the `As` form from a caller that is not the bff vouches for nobody.
pub(crate) fn bl3b_dbus_instance_bind_e2e() {
    use super::super::service::fakes::{
        FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n",
    )
    .expect("instances.ini");
    std::fs::write(
        sys.join("server@default.ini"),
        "[Server]\nPort = 8080\nHostname = 127.0.0.1\n",
    )
    .expect("server@default.ini");
    let record = || std::fs::read_to_string(sys.join("instances.ini")).expect("record");

    let core = Arc::new(
        Manager::new(
            FakeService::new().stopped(),
            FakeAuthority::new(true),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new())
        .with_passwords(FakePasswords::new()),
    );
    // A client on a socket pair, the server end served by the manager's
    // interface; the sender is the desktop's name, not the bff's.
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let iface = ManagerInterface::new(core.clone());
    let server = std::thread::spawn(move || {
        Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at(OBJECT_PATH, iface)
            .expect("serve_at")
            .build()
            .expect("server connection")
    });
    let client = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(Duration::from_secs(10))
        .build()
        .expect("client connection");
    client
        .inner()
        .set_unique_name(":1.42")
        .expect("unique name");
    let _server = server.join().expect("server thread");

    fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<(), (String, String)>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
            .map(|_| ())
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                other => (other.to_string(), String::new()),
            })
    }
    let err_name = |kind: &str| format!("{PREFIX}{kind}");
    let rec = record();

    let e = call(
        &client,
        "SetInstanceBind",
        &("ghost", "localhost", "", true, rec.as_str()),
    )
    .expect_err("BL3b: an instance the record has no section for");
    assert_eq!(e.0, err_name("NoInstance"), "BL3b: {e:?}");

    let e = call(
        &client,
        "SetInstanceBind",
        &("default", "localhost", "", true, "STALE TEXT"),
    )
    .expect_err("BL3b: a stale revision");
    assert_eq!(e.0, err_name("Changed"), "BL3b: {e:?}");

    let e = call(
        &client,
        "SetInstanceBindAs",
        &("bob", "default", "localhost", "", true, rec.as_str()),
    )
    .expect_err("BL3b: the As form from a caller that is not the bff");
    assert_eq!(e.0, err_name("NotAuthorized"), "BL3b: {e:?}");

    assert_eq!(record(), rec, "BL3b: every refused call wrote nothing");
}

// ── BLs2: a start resets a failed unit, a queued job reads as starting ──

/// The unit the stand-in answers for id `e3c2f44b`.
const UNIT: &str = "llama.cpp@e3c2f44b.service";

/// BLs2: a unit with a queued start job reads as starting, over `inactive`
/// and `failed`, and so does a queued restart (the page's "Starting").
#[test]
fn bls2_a_queued_start_or_restart_reads_activating_over_inactive_and_failed() {
    for active in ["inactive", "failed"] {
        for job in ["start", "restart"] {
            assert_eq!(
                super::unit_state_of(active, Some(job)),
                UnitState::Activating,
                "{active} with a queued {job}"
            );
        }
    }
}

/// BLs2: with no queued job the `ActiveState` is the state, as before.
#[test]
fn bls2_without_a_job_the_active_state_is_the_state() {
    for (active, want) in [
        ("active", UnitState::Active),
        ("failed", UnitState::Failed),
        ("inactive", UnitState::Inactive),
        ("activating", UnitState::Activating),
        ("deactivating", UnitState::Deactivating),
    ] {
        assert_eq!(super::unit_state_of(active, None), want, "{active}");
    }
}

/// BLs2: a unit active and ready, its job ended, reads running on the bus.
#[test]
fn bls2_a_unit_active_and_ready_reads_running() {
    let (_conn, service, _log) = unit_on("active", None);
    assert_eq!(
        service.status(Engine::LlamaCpp, "e3c2f44b"),
        Ok(UnitState::Active)
    );
}

/// BLs2: a queued start job reads as starting on the bus, read through the
/// unit's `Job` property (systemd's `Job`, org.freedesktop.systemd1(5)).
#[test]
fn bls2_a_queued_start_job_reads_starting_on_the_bus() {
    let (_conn, service, _log) = unit_on("inactive", Some("start"));
    assert_eq!(
        service.status(Engine::LlamaCpp, "e3c2f44b"),
        Ok(UnitState::Activating)
    );
}

/// BLs2: a start of a unit in the failed state clears the failure first
/// (`ResetFailedUnit`), so the next read does not show the old failure and
/// the next start is not refused by `start-limit-hit`.
#[test]
fn bls2_a_start_of_a_failed_unit_resets_it_before_the_job() {
    let (_conn, service, log) = unit_on("failed", None);
    assert_eq!(service.start(Engine::LlamaCpp, "e3c2f44b"), Ok(()));
    assert_eq!(
        logged(&log),
        vec![
            format!("ResetFailedUnit {UNIT}"),
            format!("StartUnit {UNIT} replace"),
        ]
    );
}

/// BLs2: the same for a restart of a failed unit.
#[test]
fn bls2_a_restart_of_a_failed_unit_resets_it_before_the_job() {
    let (_conn, service, log) = unit_on("failed", None);
    assert_eq!(service.restart(Engine::LlamaCpp, "e3c2f44b"), Ok(()));
    assert_eq!(
        logged(&log),
        vec![
            format!("ResetFailedUnit {UNIT}"),
            format!("RestartUnit {UNIT} replace"),
        ]
    );
}

/// BLs2 (assumed, not in the design): a reset systemd refuses does not stop
/// the start, which is queued as before and answers what systemd answers.
#[test]
fn bls2_a_refused_reset_does_not_stop_the_start() {
    let (_conn, service, log) =
        systemd_facts("disabled", None, Some("no such unit"), "failed", None);
    assert_eq!(service.start(Engine::LlamaCpp, "e3c2f44b"), Ok(()));
    assert!(
        logged(&log).contains(&format!("StartUnit {UNIT} replace")),
        "{:?}",
        logged(&log)
    );
}

/// BLs2: a start answers as soon as systemd queues the job, not when the job
/// ends: the unit stays `activating` with its start job queued, and the call
/// still answers within 5 s (a bounded wait, so a waiting start fails, not hangs).
#[test]
fn bls2_a_start_answers_before_the_job_ends() {
    let (conn, service, _log) = unit_on("activating", Some("start"));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _keep = conn;
        let _ = tx.send(service.start(Engine::LlamaCpp, "e3c2f44b"));
    });
    let answer = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the start answered within 5 s, not after its job");
    assert_eq!(answer, Ok(()));
}

/// BLs2b: a path nothing serves, the `Job` of a unit whose job object is gone.
const DANGLING_JOB_PATH: &str = "/org/freedesktop/systemd1/job/404";

/// BLs2b (item 1): a start answers while its job is still queued. The stand-in
/// keeps the start job queued until the test releases it, so the answer and
/// the read after it can only come before the job ends. A start that waited
/// for the job would never answer: the bounded wait fails, and the release is
/// sent before the assertion, so the blocked thread is freed even then.
#[test]
fn bls2b_a_start_answers_while_its_job_is_still_queued() {
    let released = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (_server, service, _log) = systemd_serving(
        "disabled",
        None,
        None,
        "inactive",
        Some("start"),
        None,
        Vec::new(),
        JOB_PATH,
        Some(released.clone()),
    );
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let answer = service.start(Engine::LlamaCpp, "e3c2f44b");
        let queued = service.status(Engine::LlamaCpp, "e3c2f44b");
        let _ = tx.send((answer, queued));
    });
    let got = rx.recv_timeout(std::time::Duration::from_secs(5));
    released.store(true, std::sync::atomic::Ordering::SeqCst);
    let (answer, queued) = got.expect("the start answered while its job was still queued");
    assert_eq!(answer, Ok(()));
    assert_eq!(queued, Ok(UnitState::Activating));
}

/// BLs2b (item 2): a unit whose `Job` points at an object that answers no
/// `JobType` fails closed: the read takes no job, and the state is the unit's
/// own `ActiveState`, not `Activating`.
#[test]
fn bls2b_a_job_path_that_answers_no_job_type_reads_the_active_state() {
    for (active, want) in [
        ("inactive", UnitState::Inactive),
        ("failed", UnitState::Failed),
    ] {
        let (_server, service, _log) = systemd_serving(
            "disabled",
            None,
            None,
            active,
            Some("start"),
            None,
            Vec::new(),
            DANGLING_JOB_PATH,
            None,
        );
        assert_eq!(
            service.status(Engine::LlamaCpp, "e3c2f44b"),
            Ok(want),
            "{active} with a dangling job"
        );
    }
}

/// BLs2b (item 3): a restart queued over a failed unit reads Activating on the
/// bus, as a start does.
#[test]
fn bls2b_a_restart_queued_over_a_failed_unit_reads_activating_on_the_bus() {
    let (_conn, service, _log) = unit_on("failed", Some("restart"));
    assert_eq!(
        service.status(Engine::LlamaCpp, "e3c2f44b"),
        Ok(UnitState::Activating)
    );
}

/// BLs2b (item 4): a start queued over a failed unit reads Activating on the
/// bus, through the unit's `Job` and the job's `JobType`.
#[test]
fn bls2b_a_queued_start_over_a_failed_unit_reads_activating_on_the_bus() {
    let (_conn, service, _log) = unit_on("failed", Some("start"));
    assert_eq!(
        service.status(Engine::LlamaCpp, "e3c2f44b"),
        Ok(UnitState::Activating)
    );
}

// ── BLs3: the reason of a failed run, read from the unit ──

/// BLs3: a running unit carries no reason.
#[test]
fn bls3_a_running_unit_carries_no_reason() {
    let (_conn, service, _log) = failed_unit("active", "success", 0, 0);
    assert_eq!(service.failure(Engine::LlamaCpp, "e3c2f44b"), Ok(None));
}

/// BLs3: a failed unit whose run exited with a status reads the exit-code
/// key with the status (no invocation, so no journal line to read).
#[test]
fn bls3_a_failed_unit_that_exited_reads_the_exit_code() {
    let (_conn, service, _log) = failed_unit("failed", "exit-code", 1, 1);
    assert_eq!(
        service.failure(Engine::LlamaCpp, "e3c2f44b"),
        Ok(Some(pai_core::unit_failure::FailureReason::Keyed {
            key: "instance-failed-exit-code",
            args: vec!["1".to_string()],
        }))
    );
}

/// BLs3 (assumed): a failed unit killed by a signal reads the signal key,
/// the signal number (ExecMainStatus) among its arguments.
#[test]
fn bls3_a_failed_unit_killed_by_a_signal_reads_the_signal() {
    let (_conn, service, _log) = failed_unit("failed", "signal", 9, 2);
    let Ok(Some(pai_core::unit_failure::FailureReason::Keyed { key, args })) =
        service.failure(Engine::LlamaCpp, "e3c2f44b")
    else {
        panic!("a keyed reason for a signal");
    };
    assert_eq!(key, "instance-failed-signal");
    assert_eq!(args, vec!["9".to_string()]);
}

/// BLs3: a journal read that records the invocations it is asked for and
/// answers `line`.
#[derive(Clone)]
struct FakeJournal {
    asked: std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    line: String,
}

impl UnitJournal for FakeJournal {
    fn error_line(&self, invocation: &[u8]) -> Option<String> {
        self.asked.lock().unwrap().push(invocation.to_vec());
        Some(self.line.clone())
    }
}

/// BLs3 (brief 6): a failed unit with an `InvocationID` reads its first error
/// line from the journal read, which is asked for exactly those bytes.
#[test]
fn bls3_6_a_failed_unit_with_an_invocation_reads_the_journal_line() {
    let invocation = vec![0xe3, 0xc2, 0xf4, 0x4b, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let journal = FakeJournal {
        asked: Default::default(),
        line: "srv  start: couldn't bind".to_string(),
    };
    let (_conn, service, _log) =
        failed_unit_invoked("failed", "exit-code", 1, 1, invocation.clone());
    let service = service.with_journal(journal.clone());
    assert_eq!(
        service.failure(Engine::LlamaCpp, "e3c2f44b"),
        Ok(Some(pai_core::unit_failure::FailureReason::Line(
            "srv  start: couldn't bind".to_string()
        )))
    );
    assert_eq!(*journal.asked.lock().unwrap(), vec![invocation]);
}

/// BLs3 (brief 6): a failed unit with an empty `InvocationID` reads no journal:
/// the journal read is never called, the reason is the unit's keyed result.
#[test]
fn bls3_6_a_failed_unit_with_no_invocation_reads_no_journal() {
    let journal = FakeJournal {
        asked: Default::default(),
        line: "srv  start: couldn't bind".to_string(),
    };
    let (_conn, service, _log) = failed_unit("failed", "exit-code", 1, 1);
    let service = service.with_journal(journal.clone());
    assert_eq!(
        service.failure(Engine::LlamaCpp, "e3c2f44b"),
        Ok(Some(pai_core::unit_failure::FailureReason::Keyed {
            key: "instance-failed-exit-code",
            args: vec!["1".to_string()],
        }))
    );
    assert!(journal.asked.lock().unwrap().is_empty());
}

/// BLs3 (brief 7): the production journal read runs journalctl by its absolute
/// path, not a PATH lookup.
#[test]
fn bls3_7_the_journal_read_runs_the_absolute_journalctl() {
    assert_eq!(journal_program(), "/usr/bin/journalctl");
}

/// M7: the node's live memory is the observer's, so the manager's own
/// `NodeInfo` row carries no memory reason and no total or used MiB, and the
/// reply no read moment: `(sssssbss)` and `(ssssa(sssssbss))`.
#[test]
fn m7_the_node_info_signatures_carry_no_memory_fields() {
    use zbus::zvariant::Type;
    assert_eq!(<NodeGpuRow as Type>::SIGNATURE.to_string(), "(sssssbss)");
    assert_eq!(
        <NodeInfoRow as Type>::SIGNATURE.to_string(),
        "(ssssa(sssssbss))"
    );
}

/// S17b: the copy verb over D-Bus (`AddInstanceProfileModelFrom` and its `As`
/// form, PLAN.md step 17, ARCHITECTURE.md "Copy another model entry's
/// settings when adding a model"): `(ssss)` answers the re-rendering save's
/// answer object `a{sv}`, the target entry lands holding the source's keys in
/// the source's order, a source the pool does not hold is the keyed refusal
/// and writes nothing, and the `As` form answers only to the bff's account
/// for a current member of `pai`. Isolated phase: the data root redirect is
/// process-wide.
#[cfg(test)]
pub(crate) fn manager_dbus_s17b_model_from_e2e() {
    use super::super::service::fakes::{
        FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
    };
    use super::super::service::real_model_files;
    use pai_core::checks::Refusal;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let pool_seed = "[gpu]\nServerProfile = srv1\n\n[src]\nServerProfile = srcsrv\n\n[src/f6e5d4c3]\nsame-as = f6e5d4c3\nn-gpu-layers = 20\ndevice = ROCm1\n";
    std::fs::write(sys.join("instance-profiles.ini"), pool_seed).expect("pool");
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

    let connect = |core: &Arc<Core>, sender: Option<&str>| -> (Connection, Connection) {
        let (s0, s1) = UnixStream::pair().expect("socket pair");
        let iface = ManagerInterface::new(core.clone());
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(s0)
                .server(zbus::Guid::generate())
                .expect("server guid")
                .p2p()
                .serve_at(OBJECT_PATH, iface)
                .expect("serve_at")
                .build()
                .expect("server connection")
        });
        let client = Builder::async_io_unix_stream(s1)
            .p2p()
            .method_timeout(Duration::from_secs(10))
            .build()
            .expect("client connection");
        if let Some(name) = sender {
            client.inner().set_unique_name(name).expect("unique name");
        }
        (server.join().expect("server thread"), client)
    };
    let core = || -> Arc<Core> {
        Arc::new(
            Manager::new(
                FakeService::new(),
                FakeAuthority::new(true),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new()),
        )
    };
    // The bff's own account, vouching for a member of `pai`.
    let core_bff = || -> Arc<Core> {
        Arc::new(
            Manager::new(
                FakeService::new(),
                FakeAuthority::new(true).bff(&Caller(":1.9".into())),
                FakeResolver::lan(),
            )
            .with_group(FakeGroup::new())
            .with_passwords(FakePasswords::new()),
        )
    };
    fn call<B>(conn: &Connection, method: &str, body: &B) -> Result<zbus::Message, (String, String)>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(None::<&str>, OBJECT_PATH, Some(INTERFACE), method, body)
            .map_err(|e| match e {
                zbus::Error::MethodError(name, detail, _) => {
                    (name.to_string(), detail.unwrap_or_default())
                }
                zbus::Error::FDO(e) => {
                    use zbus::DBusError;
                    (
                        e.name().to_string(),
                        e.description().unwrap_or_default().to_string(),
                    )
                }
                other => panic!("{method}: not a method error reply: {other:?}"),
            })
    }
    let err_name = |kind: &str| format!("org.privateai.Manager1.Error.{kind}");
    let refusal = |key: &'static str, values: &[&str]| Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    };
    let pool = || std::fs::read_to_string(sys.join("instance-profiles.ini")).expect("pool");
    let key_of = |text: &str, section: &str, key: &str| -> Option<String> {
        pai_core::ini::section_keys(text, section)
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    };

    // ── An authorized caller: the answer object and the entry's bytes ─────
    {
        let c = core();
        let (_server, client) = connect(&c, Some(":1.42"));
        // STEP 31: the copy is a Shadow add from the source entry; it answers
        // the new Shadow's id and the affected answer (`(sa{sv})`).
        let r = call(
            &client,
            "AddInstanceProfileShadow",
            &("gpu", "b2c3d4e5", "b2c3d4e5", "src", "f6e5d4c3"),
        )
        .expect("AddInstanceProfileShadow");
        assert_eq!(
            r.body().signature().to_string(),
            "(sa{sv})",
            "the copy answers its id and the affected answer"
        );
        let (shadow, _): (
            String,
            std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        ) = r.body().deserialize().expect("the Shadow's id decodes");
        assert_eq!(
            pai_core::ini::section_keys(&pool(), &format!("gpu/{shadow}"))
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
    }

    // ── The refusal: a source the pool does not hold, nothing written ─────
    {
        let c = core();
        let (_server, client) = connect(&c, Some(":1.42"));
        let before = pool();
        let e = call(
            &client,
            "AddInstanceProfileShadow",
            &("gpu", "a1b2c3d4", "a1b2c3d4", "src", "ghost"),
        )
        .expect_err("a source model the source profile does not list");
        assert_eq!(e.0, err_name("Invalid"), "{e:?}");
        assert_eq!(
            Refusal::decode(&e.1),
            Some(refusal("no-instance-profile-model", &["src", "ghost"])),
            "the keyed refusal: {:?}",
            e.1
        );
        assert_eq!(pool(), before, "the refused copy wrote the pool");
    }

    // ── The `As` form, answered to the bff's account ──────────────────────
    {
        let c = core_bff();
        let (_server, client) = connect(&c, Some(":1.9"));
        let (shadow, _): (
            String,
            std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
        ) = call(
            &client,
            "AddInstanceProfileShadowAs",
            &("alice", "gpu", "a1b2c3d4", "a1b2c3d4", "src", "f6e5d4c3"),
        )
        .expect("AddInstanceProfileShadowAs for a member of pai")
        .body()
        .deserialize()
        .expect("the Shadow's id decodes");
        assert_eq!(
            key_of(&pool(), &format!("gpu/{shadow}"), "n-gpu-layers").as_deref(),
            Some("20"),
            "the member's copy wrote: {}",
            pool()
        );
    }

    // ── The `As` forms refused: not the bff, and a name outside `pai` ─────
    {
        let c = core();
        let (_server, client) = connect(&c, Some(":1.42"));
        let before = pool();
        let e = call(
            &client,
            "AddInstanceProfileShadowAs",
            &("alice", "gpu", "b2c3d4e5", "b2c3d4e5", "src", "f6e5d4c3"),
        )
        .expect_err("AddInstanceProfileShadowAs not from the bff");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        let c = core_bff();
        let (_server, client) = connect(&c, Some(":1.9"));
        let e = call(
            &client,
            "AddInstanceProfileShadowAs",
            &("bob", "gpu", "b2c3d4e5", "b2c3d4e5", "src", "f6e5d4c3"),
        )
        .expect_err("AddInstanceProfileShadowAs for a principal outside pai");
        assert_eq!(e.0, err_name("NotAuthorized"), "{e:?}");
        assert_eq!(pool(), before, "the refused copies wrote nothing");
    }
}

/// STEP 31 slice 2 (b), the bus: `AddInstanceProfileShadow` is exported and
/// answers `(shadow id, affected)`: the Shadow's generated id, then the same
/// `a{sv}` of `running` and `notConverged` the old `AddInstanceProfileModel`
/// answered on the bus (so a bus client loses nothing the pipe answers), and the
/// retired `AddInstanceProfileModel` is no method on the bus.
#[cfg(test)]
pub(crate) fn sh2b_bus_shadow_add_e2e() {
    use super::super::service::fakes::{FakeAuthority, FakeGroup, FakeResolver, FakeService};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(
        sys.join("instance-profiles.ini"),
        "[gpu]\nServerProfile = srv1\n\n",
    )
    .expect("pool");
    std::fs::write(
        sys.join("server@srv1.ini"),
        "[Server]\nHostname = 127.0.0.1\nPort = 8699\n",
    )
    .expect("server@srv1.ini");
    std::fs::write(
        sys.join("models.ini"),
        "[b2c3d4e5]\ndisplay-name = GPU model\n",
    )
    .expect("models.ini");
    let core = Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new()),
    );
    let (s0, s1) = UnixStream::pair().expect("socket pair");
    let iface = ManagerInterface::new(core.clone());
    let server = std::thread::spawn(move || {
        Builder::async_io_unix_stream(s0)
            .server(zbus::Guid::generate())
            .expect("server guid")
            .p2p()
            .serve_at(OBJECT_PATH, iface)
            .expect("serve_at")
            .build()
            .expect("server connection")
    });
    let client: Connection = Builder::async_io_unix_stream(s1)
        .p2p()
        .method_timeout(Duration::from_secs(10))
        .build()
        .expect("client connection");
    client.inner().set_unique_name(":1.9").expect("unique name");
    let _server = server.join().expect("server thread");

    let reply = call(
        &client,
        "AddInstanceProfileShadow",
        &("gpu", "b2c3d4e5", "Qwen", "", ""),
    )
    .expect("STEP 31 (b): the bus exports the Shadow add");
    let (id, affected): (
        String,
        std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
    ) = body(&reply);
    assert!(
        pai_core::ids::is_generated_id(&id),
        "STEP 31 (b): the bus answers the Shadow's generated id: {id}"
    );
    let mut keys: Vec<&str> = affected.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec!["notConverged", "running"],
        "STEP 31 (b): the bus answers the apply's `running` and `notConverged` beside the id: {affected:?}"
    );
    let retired = call(&client, "AddInstanceProfileModel", &("gpu", "b2c3d4e5"))
        .expect_err("AddInstanceProfileModel is retired");
    assert_eq!(
        retired.0, "org.freedesktop.DBus.Error.UnknownMethod",
        "STEP 31 (b): the retired add is no method on the bus: {retired:?}"
    );
}

/// GW6c: `EngineSync(s) -> s` over D-Bus: the gateway's sender is answered the JSON text, any
/// other is refused.
#[test]
fn gw6c_1_engine_sync_is_answered_to_the_gateway_alone_over_dbus() {
    pai_core::isolated::isolated(
        "manager::dbus::tests::gw6c_1_engine_sync_is_answered_to_the_gateway_alone_over_dbus",
        || {
            use super::super::service::fakes::{
                FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
            };
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let core = Arc::new(
                Manager::new(
                    FakeService::new(),
                    FakeAuthority::new(true).gateway(&Caller(":1.77".into())),
                    FakeResolver::lan(),
                )
                .with_group(FakeGroup::new())
                .with_passwords(FakePasswords::new()),
            );
            let report = r#"{"session":"g","epoch":0,"wanted":[],"in_flight":{}}"#;
            let (_server, client) = auth_connect(&core, Some(":1.77"));
            let reply = client
                .call_method(
                    None::<&str>,
                    OBJECT_PATH,
                    Some(INTERFACE),
                    "EngineSync",
                    &(report,),
                )
                .expect("the gateway is answered");
            let text: String = reply.body().deserialize().expect("a JSON text");
            let answer: serde_json::Value = serde_json::from_str(&text).expect("JSON");
            assert!(answer["epoch"].is_u64(), "{answer}");
            assert_eq!(answer["closed"], serde_json::json!([]), "{answer}");
            drop(client);
            let (_server, other) = auth_connect(&core, Some(":1.42"));
            assert_eq!(
                error_name(other.call_method(
                    None::<&str>,
                    OBJECT_PATH,
                    Some(INTERFACE),
                    "EngineSync",
                    &(report,),
                )),
                format!("{PREFIX}NotAuthorized")
            );
        },
    );
}
