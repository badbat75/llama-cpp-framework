use super::*;
use crate::checks::Refusal;
use crate::client::NodeInfoReply;
use crate::host::OsInfo;
use crate::vulkan::{NodeGpu, Status};
use serde_json::{json, Value};
use std::io::{Cursor, ErrorKind};
use std::sync::Arc;

/// A stream that answers with `input` and records what the client sends;
/// `read_error` / `write_error` make every read / write fail with it.
struct Script {
    input: Cursor<Vec<u8>>,
    sent: Arc<Mutex<Vec<u8>>>,
    read_error: Option<ErrorKind>,
    write_error: Option<ErrorKind>,
}

impl Read for Script {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.read_error {
            Some(kind) => Err(kind.into()),
            None => self.input.read(buf),
        }
    }
}

impl Write for Script {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.write_error {
            Some(kind) => Err(kind.into()),
            None => {
                self.sent.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self.write_error {
            Some(kind) => Err(kind.into()),
            None => Ok(()),
        }
    }
}

/// One frame: the body's length, u32 little-endian, then the body.
fn frame(body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(body);
    out
}

/// The frames of `replies`, one after the other.
fn input(replies: &[Value]) -> Vec<u8> {
    replies
        .iter()
        .flat_map(|r| frame(r.to_string().as_bytes()))
        .collect()
}

/// A client whose stream answers with `bytes`, and what it sends.
fn client_on(bytes: Vec<u8>) -> (PipeClient<Script>, Arc<Mutex<Vec<u8>>>) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let script = Script {
        input: Cursor::new(bytes),
        sent: sent.clone(),
        read_error: None,
        write_error: None,
    };
    (PipeClient::new(script), sent)
}

/// The frames in `bytes`, each body parsed as JSON; a short or
/// non-JSON frame fails the test.
fn frames(bytes: &[u8]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        assert!(rest.len() >= 4, "a short length prefix: {rest:?}");
        let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        assert!(rest.len() >= 4 + len, "a short body: {rest:?}");
        let body = std::str::from_utf8(&rest[4..4 + len]).expect("a UTF-8 body");
        out.push(serde_json::from_str(body).expect("a JSON body"));
        rest = &rest[4 + len..];
    }
    out
}

fn sent_frames(sent: &Arc<Mutex<Vec<u8>>>) -> Vec<Value> {
    frames(&sent.lock().unwrap())
}

fn error_reply(kind: &str, message: &str) -> Value {
    json!({"error": {"name": format!("org.privateai.Manager1.Error.{kind}"), "message": message}})
}

/// One client method, its error when it fails.
type Call = fn(&PipeClient<Script>) -> Option<ClientError>;

/// The list one tags call sends.
fn tags() -> Vec<String> {
    vec!["edge".to_string(), "v2".to_string()]
}

const EVERY_METHOD: [(&str, Call); 22] = [
    ("list_instances", |c| c.list_instances().err()),
    ("instances", |c| c.instances().err()),
    ("devices", |c| c.devices().err()),
    ("node_info", |c| c.node_info().err()),
    ("status", |c| c.status("default").err()),
    ("start", |c| c.start("default").err()),
    ("stop", |c| c.stop("default").err()),
    ("restart", |c| c.restart("default").err()),
    ("read_file", |c| c.read_file("models.ini").err()),
    ("write_file", |c| {
        c.write_file("models.ini", "", false).err()
    }),
    ("boot_enabled", |c| c.boot_enabled("default").err()),
    ("set_boot_enabled", |c| {
        c.set_boot_enabled("default", true).err()
    }),
    ("set_instance_profile_server", |c| {
        c.set_instance_profile_server("default", "Qwen 3 (v2) é")
            .err()
    }),
    ("add_instance_profile_shadow", |c| {
        c.add_instance_profile_shadow("default", "Qwen 3 (v2) é", "Qwen 3 (v2) é", "", "")
            .err()
    }),
    ("set_instance_tags", |c| {
        c.set_instance_tags("lan-2", &tags()).err()
    }),
    ("set_instance_label", |c| {
        c.set_instance_label("lan-2", "Coding box").err()
    }),
    ("authenticate", |c| {
        c.authenticate("alice", "s3cret-Pw").err()
    }),
    ("set_hf_token", |c| {
        c.set_hf_token("alice", &hf_record()).err()
    }),
    ("clear_hf_token", |c| c.clear_hf_token("alice").err()),
    ("hf_credentials", |c| c.hf_credentials().err()),
    ("refresh_hf_token", |c| {
        c.refresh_hf_token(&"0".repeat(64), &hf_record()).err()
    }),
    ("version", |c| c.version().err()),
];

// ── Failures first ──────────────────────────────────────────────────

#[test]
fn the_frame_cap_is_one_mebibyte() {
    assert_eq!(MAX_FRAME, 1024 * 1024);
}

/// The configurator holds its client as `Box<dyn ManagerClient + Send + Sync>`.
#[test]
fn the_client_can_be_shared_across_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<PipeClient<Script>>();
    #[cfg(unix)]
    shared::<PipeClient<std::os::unix::net::UnixStream>>();
}

/// A manager that closed the stream before replying: no manager to ask.
#[test]
fn no_reply_at_all_is_unavailable() {
    for (method, f) in EVERY_METHOD {
        let (client, _) = client_on(Vec::new());
        assert_eq!(f(&client), Some(ClientError::Unavailable), "{method}");
    }
}

#[test]
fn a_stream_that_ends_inside_a_frame_is_unavailable() {
    let whole = frame(json!({"ok": null}).to_string().as_bytes());
    for cut in [1, 3, 4, whole.len() - 1] {
        let (client, _) = client_on(whole[..cut].to_vec());
        assert_eq!(
            client.start("default"),
            Err(ClientError::Unavailable),
            "cut after {cut} bytes"
        );
    }
}

#[test]
fn a_stream_that_fails_is_unavailable() {
    for kind in [
        ErrorKind::BrokenPipe,
        ErrorKind::ConnectionReset,
        ErrorKind::TimedOut,
        ErrorKind::WouldBlock,
    ] {
        for (method, f) in EVERY_METHOD {
            // The request cannot be sent.
            let script = Script {
                input: Cursor::new(input(&[json!({"ok": null})])),
                sent: Arc::new(Mutex::new(Vec::new())),
                read_error: None,
                write_error: Some(kind),
            };
            let client = PipeClient::new(script);
            assert_eq!(
                f(&client),
                Some(ClientError::Unavailable),
                "{method}, write {kind:?}"
            );
            // The reply cannot be read (a read timeout included).
            let script = Script {
                input: Cursor::new(Vec::new()),
                sent: Arc::new(Mutex::new(Vec::new())),
                read_error: Some(kind),
                write_error: None,
            };
            let client = PipeClient::new(script);
            assert_eq!(
                f(&client),
                Some(ClientError::Unavailable),
                "{method}, read {kind:?}"
            );
        }
    }
}

/// The other end gone: a socket pair whose server end is closed.
#[cfg(unix)]
#[test]
fn a_closed_peer_is_unavailable() {
    use std::os::unix::net::UnixStream;
    for (method, call) in [
        (
            "list_instances",
            (|c| c.list_instances().err()) as fn(&PipeClient<UnixStream>) -> Option<ClientError>,
        ),
        ("status", |c| c.status("default").err()),
        ("start", |c| c.start("default").err()),
        ("write_file", |c| {
            c.write_file("models.ini", "x", false).err()
        }),
    ] {
        let (server, client) = UnixStream::pair().expect("socket pair");
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .expect("read timeout");
        drop(server);
        let client = PipeClient::new(client);
        assert_eq!(call(&client), Some(ClientError::Unavailable), "{method}");
    }
}

/// A request whose frame would be over the cap is refused before
/// anything is sent: the server would answer BadRequest and hang up,
/// which the client could read as the manager gone. The stream stays in
/// step for the next call.
#[test]
fn a_request_over_the_cap_is_other_and_sends_nothing() {
    let (client, sent) = client_on(input(&[json!({"ok": null})]));
    let huge = "x".repeat(MAX_FRAME as usize);
    match client.write_file("models.ini", &huge, false) {
        Err(ClientError::Other(detail)) => assert!(!detail.is_empty()),
        other => panic!("a request over the cap: {other:?}"),
    }
    assert!(sent.lock().unwrap().is_empty(), "nothing sent");
    assert_eq!(
        client.start("default"),
        Ok(()),
        "the next call has its reply"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "Start", "id": "default"})]
    );
}

/// A reply whose frame is over the cap is refused, not read.
#[test]
fn a_reply_over_the_cap_is_other() {
    let mut bytes = (MAX_FRAME + 1).to_le_bytes().to_vec();
    bytes.extend_from_slice(b"{\"ok\":null}");
    let (client, _) = client_on(bytes);
    match client.start("default") {
        Err(ClientError::Other(detail)) => assert!(!detail.is_empty()),
        other => panic!("a reply over the cap: {other:?}"),
    }
    let (client, _) = client_on(u32::MAX.to_le_bytes().to_vec());
    assert!(
        matches!(client.list_instances(), Err(ClientError::Other(_))),
        "a 4 GiB length"
    );
}

#[test]
fn a_reply_that_is_not_json_is_other() {
    for body in [
        &b""[..],
        b"not json",
        b"{\"ok\":",
        b"\xff\xfe{\"ok\":null}",
        b"[\"ok\", null]",
    ] {
        let (client, _) = client_on(frame(body));
        assert!(
            matches!(client.start("default"), Err(ClientError::Other(_))),
            "{body:?}"
        );
    }
}

/// The list `Instances` answers, read as it is: the two tag lists kept
/// apart and in the order the manager gave them, every row kept, and a
/// manager with no instance answered an empty list. The display name of UL1b
/// rides the row as the manager wrote it, and a row of a manager that answers
/// no `display` field reads empty, the way the label's missing field reads no
/// label.
#[test]
fn the_instances_reply_is_the_list_the_manager_answers() {
    let (client, _) = client_on(input(&[json!({"ok": [
        {"id": "default", "engine": "llama.cpp", "server_profile": "big", "port": 8080, "profile_tags": ["edge", "v2"], "instance_tags": [], "display": "Coding box"},
        {"id": "lan-2", "engine": "llama.cpp", "server_profile": "edge-2", "port": 8081, "profile_tags": [], "instance_tags": ["gpu"]},
        {"id": "solo", "engine": "llama.cpp", "server_profile": "", "port": 0, "profile_tags": [], "instance_tags": []},
    ]})]));
    assert_eq!(
        client.instances().expect("the list"),
        vec![
            InstanceInfo {
                urls: Vec::new(),
                bind: String::new(),
                dynamic_port: false,
                id: "default".into(),
                engine: "llama.cpp".into(),
                server_profile: Some("big".into()),
                port: 8080,
                profile_tags: vec!["edge".into(), "v2".into()],
                instance_tags: vec![],
                label: None,
                converged: true,
                reason: None,
                pending_restart: false,
                // The row sent carries neither of the fields appended in
                // IP4b, and they read as none.
                instance_profile: None,
                hostname: None,
                // UL1b: the manager's row carries the display name, and the
                // client hands it over as it is.
                display: "Coding box".into(),
                ..Default::default()
            },
            InstanceInfo {
                urls: Vec::new(),
                bind: String::new(),
                dynamic_port: false,
                id: "lan-2".into(),
                engine: "llama.cpp".into(),
                server_profile: Some("edge-2".into()),
                port: 8081,
                profile_tags: vec![],
                instance_tags: vec!["gpu".into()],
                label: None,
                converged: true,
                reason: None,
                pending_restart: false,
                instance_profile: None,
                hostname: None,
                // UL1b: a row of a manager that answers no `display` is a row
                // like any other, with no display on it.
                display: String::new(),
                ..Default::default()
            },
        ],
        "the row's fields, in the manager's order"
    );
    let (client, _) = client_on(input(&[json!({"ok": []})]));
    assert_eq!(
        client.instances().expect("no instances"),
        Vec::<InstanceInfo>::new(),
        "no instance is an empty list"
    );
}

/// The row of slice 13 carries `server_profile`, the `ServerProfile` of
/// the instance's section: every client that reads a server file needs the
/// name, because `server@<id>.ini` is not the file the instance uses. A
/// row of an older manager, which answers no such field, is not a row with
/// an empty profile: it is a reply the client cannot use, said as `Other`
/// like every row of the wrong shape, so no client reads or writes a
/// `server@.ini`.
#[test]
fn an_instances_row_without_the_server_profile_is_the_old_shape() {
    let (client, _) = client_on(input(&[json!({"ok": [
        {"id": "default", "engine": "llama.cpp", "port": 8080, "profile_tags": [], "instance_tags": []},
    ]})]));
    let got = client.instances();
    assert!(
        matches!(got, Err(ClientError::Other(_))),
        "an older manager's list, a row naming no profile, is refused: {got:?}"
    );
}

/// The `label` of slice IL1, read as the design answers it: the text the
/// manager wrote, `null` for a section with no `Label` key (the web UI
/// falls back to the engine and the port), and a row of an older manager
/// that answers no field at all is no label, not a refused list. A field
/// that is no text and not `null` is a reply of the wrong shape, said as
/// `Other` like every other one.
#[test]
fn an_instances_row_label_is_the_text_null_or_no_field() {
    let row = |label: &str| {
        format!(
            "{{\"id\": \"default\", \"engine\": \"llama.cpp\", \"server_profile\": \"big\", \
             \"port\": 8080, \"profile_tags\": [], \"instance_tags\": [], \"label\": {label}}}"
        )
    };
    for (body, want) in [
        (row("\"Coding box\""), Some("Coding box")),
        (row("null"), None),
    ] {
        let (client, _) = client_on(input(&[
            json!({"ok": [serde_json::from_str::<serde_json::Value>(&body).expect("row")]}),
        ]));
        let rows = client.instances().expect("the list");
        assert_eq!(
            rows[0].label.as_deref(),
            want,
            "the row reads {want:?} out of {body}"
        );
    }
    // The field is new: a manager that does not know it answers no field,
    // and its list is still a list, with no label on any row.
    let (client, _) = client_on(input(&[json!({"ok": [
        {"id": "default", "engine": "llama.cpp", "server_profile": "big", "port": 8080, "profile_tags": [], "instance_tags": []},
    ]})]));
    let rows = client.instances().expect("the older manager's list");
    assert_eq!(
        rows.len(),
        1,
        "a row with no label field is a row like any other"
    );
    assert_eq!(
        rows[0].label, None,
        "no field is no label, not a failure of the list"
    );
    for label in ["5", "true", "[]", "{}"] {
        let (client, _) = client_on(input(&[
            json!({"ok": [serde_json::from_str::<serde_json::Value>(&row(label)).expect("row")]}),
        ]));
        assert!(
            matches!(client.instances(), Err(ClientError::Other(_))),
            "a label that is no text: {label}"
        );
    }
}

// ── The node's devices (G2, ARCHITECTURE.md 1) ──────────────────────

/// The device list `Devices` answers, read as it is: every row kept, in the
/// manager's order, with the id, the product name, the backend, both sizes,
/// the moment of the probe, and the host's inventory R1 adds beside the
/// list: `ram_mib`, the host's total RAM in MiB, and `cpu_threads`, its
/// logical CPUs (ARCHITECTURE.md (1) "The node inventory").
#[test]
fn the_devices_reply_is_the_list_the_manager_answers() {
    let (client, sent) = client_on(input(&[json!({"ok": {
        "probed_at": 1_766_271_243u64,
        "ram_mib": 3_932_160u64,
        "cpu_threads": 8u64,
        "devices": [
            {"id": "ROCm0", "name": "AMD Radeon AI PRO R9700", "backend": "ROCm", "total_mib": 32624u64, "free_mib": 32420u64},
            {"id": "CUDA0", "name": "NVIDIA GeForce RTX 4070 SUPER", "backend": "CUDA", "total_mib": 12281u64, "free_mib": 10844u64},
            {"id": "Vulkan0", "name": "AMD Radeon AI PRO R9700", "backend": "Vulkan", "total_mib": 32624u64, "free_mib": 32420u64},
        ],
    }})]));
    assert_eq!(
        client.devices().expect("the device list"),
        NodeDevices {
            probed_at: Some(1_766_271_243),
            ram_mib: 3_932_160,
            cpu_threads: 8,
            devices: vec![
                DeviceInfo {
                    id: "ROCm0".into(),
                    name: "AMD Radeon AI PRO R9700".into(),
                    backend: "ROCm".into(),
                    total_mib: 32624,
                    free_mib: 32420,
                },
                DeviceInfo {
                    id: "CUDA0".into(),
                    name: "NVIDIA GeForce RTX 4070 SUPER".into(),
                    backend: "CUDA".into(),
                    total_mib: 12281,
                    free_mib: 10844,
                },
                DeviceInfo {
                    id: "Vulkan0".into(),
                    name: "AMD Radeon AI PRO R9700".into(),
                    backend: "Vulkan".into(),
                    total_mib: 32624,
                    free_mib: 32420,
                },
            ],
        },
        "the row's fields, in the manager's order"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "Devices"})],
        "the plain method, with no argument"
    );
}

/// A manager that never got a probe answered: `probed_at` 0 is no time
/// (None), and no device is an empty list. The page shows the empty list
/// with no time, never an error. The host's inventory is answered all the
/// same: it is the host's, not the engine's, so a node with no probe
/// reports what it is.
#[test]
fn a_devices_reply_of_no_probe_is_no_time_and_an_empty_list() {
    for (probed_at, devices) in [
        (0u64, json!([])),
        (
            0u64,
            json!([{"id": "CPU", "name": "CPU", "backend": "CPU", "total_mib": 0u64, "free_mib": 0u64}]),
        ),
    ] {
        let (client, _) = client_on(input(&[json!({"ok": {
            "probed_at": probed_at,
            "ram_mib": 3_932_160u64,
            "cpu_threads": 8u64,
            "devices": devices,
        }})]));
        let got = client.devices().expect("the empty device list");
        assert_eq!(got.probed_at, None, "0 is no probe ({probed_at})");
        assert_eq!(got.devices.len(), devices.as_array().unwrap().len());
        assert_eq!(
            (got.ram_mib, got.cpu_threads),
            (3_932_160, 8),
            "no probe leaves the inventory answered ({probed_at})"
        );
    }
}

/// A device row of the wrong shape is Other, like every other row: a client
/// that guessed at a missing field would show a card that is not there. The
/// inventory is read the same way: a reply with no `ram_mib`, no
/// `cpu_threads`, one of them not a number, a negative one, or a thread
/// count past a uint32, is refused (R1). The pair ships with protocol 3,
/// which is in no release, so a reply without it is an incomprehensible
/// shape, not an older manager to answer.
#[test]
fn a_devices_row_of_the_wrong_shape_is_other() {
    for row in [
        json!({"id": "ROCm0", "name": "AMD", "backend": "ROCm", "total_mib": 1u64}),
        json!({"id": "ROCm0", "name": "AMD", "total_mib": 1u64, "free_mib": 1u64}),
        json!({"name": "AMD", "backend": "ROCm", "total_mib": 1u64, "free_mib": 1u64}),
        json!({"id": "ROCm0", "name": "AMD", "backend": 1u64, "total_mib": 1u64, "free_mib": 1u64}),
        json!({"id": "ROCm0", "name": "AMD", "backend": "ROCm", "total_mib": "1", "free_mib": 1u64}),
        json!({"id": "ROCm0", "name": "AMD", "backend": "ROCm", "total_mib": -1i64, "free_mib": 1u64}),
        json!("not a row"),
    ] {
        let (client, _) = client_on(input(&[json!({"ok": {
            "probed_at": 1u64,
            "ram_mib": 1u64,
            "cpu_threads": 1u64,
            "devices": [row],
        }})]));
        let got = client.devices();
        assert!(
            matches!(got, Err(ClientError::Other(_))),
            "{row}: a row of the wrong shape is refused: {got:?}"
        );
    }
    // The reply itself of the wrong shape: not an object, no devices list,
    // a devices list that is not a list, no probed_at, and no inventory.
    for reply in [
        json!({"ok": []}),
        json!({"ok": null}),
        json!({"ok": {"devices": []}}),
        json!({"ok": {"probed_at": 1u64}}),
        json!({"ok": {"probed_at": 1u64, "devices": {}}}),
        json!({"ok": {"probed_at": "1", "devices": []}}),
        json!({"ok": {"probed_at": 1u64, "devices": [], "cpu_threads": 1u64}}),
        json!({"ok": {"probed_at": 1u64, "devices": [], "ram_mib": 1u64}}),
        json!({"ok": {"probed_at": 1u64, "devices": [], "ram_mib": "64 GiB", "cpu_threads": 1u64}}),
        json!({"ok": {"probed_at": 1u64, "devices": [], "ram_mib": -1i64, "cpu_threads": 1u64}}),
        json!({"ok": {"probed_at": 1u64, "devices": [], "ram_mib": 1u64, "cpu_threads": -1i64}}),
        json!({"ok": {"probed_at": 1u64, "devices": [], "ram_mib": 1u64, "cpu_threads": 4294967296u64}}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let got = client.devices();
        assert!(
            matches!(got, Err(ClientError::Other(_))),
            "{reply}: a reply of the wrong shape is refused: {got:?}"
        );
    }
}

/// A client acting for the signed-in user asks `DevicesAs`, with the
/// principal: the manager reads the devices for a member of `pai`, and the
/// bff always asks this way.
#[test]
fn an_acting_client_asks_the_devices_for_the_signed_in_user() {
    let (client, sent) = client_on(input(&[json!({"ok": {
        "probed_at": 0u64,
        "ram_mib": 0u64,
        "cpu_threads": 0u64,
        "devices": [],
    }})]));
    let bound = client.acting_for("alice");
    assert_eq!(
        bound.devices().expect("the empty device list").devices,
        Vec::<DeviceInfo>::new()
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "DevicesAs", "principal": "alice"})],
        "the As form, with the principal as given"
    );
}

/// The refusals of the devices read cross the wire like every other
/// method's: the gate's `NotAuthorized` for a caller without `control`, and
/// the same word for a `DevicesAs` principal who is no member of `pai`
/// (the bff answers that 403 and ends the session). The client's own
/// `Unavailable` is the manager gone, pinned for this method by
/// `no_reply_at_all_is_unavailable`: the wire has no kind for it, so
/// nothing here asks for one.
#[test]
fn a_devices_refusal_is_the_error_the_manager_sent() {
    let (client, _) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
    assert_eq!(
        client.devices(),
        Err(ClientError::NotAuthorized),
        "the plain form, refused by the quiet `control` check"
    );
    let (client, sent) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
    let bound = client.acting_for("alice");
    assert_eq!(
        bound.devices(),
        Err(ClientError::NotAuthorized),
        "the As form, refused for a principal outside `pai`"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "DevicesAs", "principal": "alice"})],
        "the refusal answers the As call"
    );
}

// ── The node's info (AN3, ARCHITECTURE.md "About and node info") ──────
//
// The document the design answers: `os` (`name`, `version`, `kernel`),
// `vulkan` (one of `ok`, `none`, `failed`) and `gpus` (rows of `pci`,
// `vendor`, `name`, `driver`, `version` and the `vulkan` pair `driver`,
// `info`), every text a string or null. Names the tests assume, the
// contract for the coder: the stream's `NodeInfo` / `NodeInfoAs` and
// `ManagerClient::node_info()`. The manager's serializer writes every key,
// so a key that is not there is the shape of no manager, not a fact the
// host left out: the one that is answered with nothing is the `null`.

/// The document of a node with two kernel GPUs, one of them carrying a
/// Vulkan device, and a third row of a Vulkan device no kernel row carries
/// (no bus id, so nothing to join it onto).
fn node_info_document() -> Value {
    json!({
        "os": {"name": "Ubuntu", "version": "26.04", "kernel": "6.14.0-24-generic"},
        "vulkan": "ok",
        "gpus": [
            {"pci": "0000:03:00.0", "vendor": "1002", "name": "AMD Radeon AI PRO R9700",
             "driver": "amdgpu", "version": "2.5.0",
             "vulkan": {"driver": "RADV", "info": "Mesa 25.2.0"}},
            {"pci": "0000:08:00.0", "vendor": "10de", "name": null, "driver": "nvidia",
             "version": null, "vulkan": null},
            {"pci": null, "vendor": null, "name": "NVIDIA GeForce RTX 4070 SUPER",
             "driver": null, "version": null,
             "vulkan": {"driver": "NVIDIA", "info": "560.35.03"}},
        ],
    })
}

/// The node's info `NodeInfo` answers, read as it is: the OS the host
/// named, the Vulkan word the child answered, and every row in the
/// manager's order with its bus id, its vendor, its name, its kernel
/// driver and version, and the Vulkan driver joined onto it. A `null` of
/// the document is a fact the host did not answer, so it arrives as `None`
/// (the page shows a hole, never a guess).
#[test]
fn the_node_info_reply_is_the_document_the_manager_answers() {
    let (client, sent) = client_on(input(&[json!({"ok": node_info_document()})]));
    assert_eq!(
        client.node_info().expect("the node's info"),
        NodeInfoReply {
            os: OsInfo {
                name: Some("Ubuntu".into()),
                version: Some("26.04".into()),
                kernel: Some("6.14.0-24-generic".into()),
            },
            vulkan: Status::Ok,
            gpus: vec![
                NodeGpu {
                    pci: Some("0000:03:00.0".into()),
                    vendor: Some("1002".into()),
                    name: Some("AMD Radeon AI PRO R9700".into()),
                    driver: Some("amdgpu".into()),
                    version: Some("2.5.0".into()),
                    vulkan: Some(crate::vulkan::Driver {
                        driver: Some("RADV".into()),
                        info: Some("Mesa 25.2.0".into()),
                    }),
                },
                NodeGpu {
                    pci: Some("0000:08:00.0".into()),
                    vendor: Some("10de".into()),
                    name: None,
                    driver: Some("nvidia".into()),
                    version: None,
                    vulkan: None,
                },
                NodeGpu {
                    pci: None,
                    vendor: None,
                    name: Some("NVIDIA GeForce RTX 4070 SUPER".into()),
                    driver: None,
                    version: None,
                    vulkan: Some(crate::vulkan::Driver {
                        driver: Some("NVIDIA".into()),
                        info: Some("560.35.03".into()),
                    }),
                },
            ],
        },
        "every field of the document, in the manager's order, the reading and the read moment included (LM3)"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "NodeInfo"})],
        "the plain method, with no argument"
    );
}

/// The three words of the contract, each read as itself: a node with no
/// loader and no ICD answers `none` and no row, a read that gave nothing to
/// trust answers `failed`, and the OS of a node that reads nothing is all
/// `null`. None of them is an error the caller has to answer: the page
/// shows what the node is.
#[test]
fn the_three_vulkan_words_and_their_nulls_are_answers() {
    for (word, status) in [
        ("ok", Status::Ok),
        ("none", Status::None),
        ("failed", Status::Failed),
    ] {
        let (client, sent) = client_on(input(&[json!({"ok": {
            "os": {"name": null, "version": null, "kernel": null},
            "vulkan": word,
            "gpus": [],
        }})]));
        let info = client.node_info().expect("the empty node info");
        assert_eq!(info.vulkan, status, "`{word}` is the word of the contract");
        assert!(info.gpus.is_empty(), "`{word}` with no row");
        assert_eq!(
            info.os,
            OsInfo {
                name: None,
                version: None,
                kernel: None,
            },
            "`{word}`: a null OS field is no value, never a guessed one"
        );
        assert_eq!(
            sent_frames(&sent),
            vec![json!({"method": "NodeInfo"})],
            "`{word}` asked plainly"
        );
    }
}

/// A reply of the wrong shape is Other, like every other reply: a client
/// that guessed at a missing key would show a driver the node does not
/// have. The whole reply, the `os` object, the `vulkan` word, the `gpus`
/// list, one row and the `vulkan` pair of a row, are each judged.
#[test]
fn a_node_info_reply_of_the_wrong_shape_is_other() {
    // Positive control first: the document of the fixture IS read, so a
    // refusal below is the shape's fault and not the method's absence.
    // Like every reply in this file, it rides as the value of `ok`.
    let (client, _) = client_on(input(&[json!({"ok": node_info_document()})]));
    let good = client.node_info().expect("the fixture's document");
    assert_eq!(good.gpus.len(), 3, "the fixture has three rows");
    assert_eq!(good.vulkan, Status::Ok, "the fixture reads `ok`");
    // The whole reply.
    for reply in [
        json!({"ok": null}),
        json!({"ok": []}),
        json!({"ok": {"vulkan": "ok", "gpus": []}}),
        json!({"ok": {"os": {}, "gpus": []}}),
        json!({"ok": {"os": {}, "vulkan": "ok"}}),
        json!({"ok": {"os": {}, "vulkan": "ok", "gpus": {}}}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let got = client.node_info();
        assert!(
            matches!(got, Err(ClientError::Other(_))),
            "{reply}: a reply of the wrong shape is refused: {got:?}"
        );
    }
    // The `os` object and the `vulkan` word.
    for os in [
        json!(null),
        json!("Ubuntu"),
        json!({"version": "26.04", "kernel": "6.14.0"}),
        json!({"name": "Ubuntu", "kernel": "6.14.0"}),
        json!({"name": "Ubuntu", "version": "26.04"}),
        json!({"name": 1, "version": "26.04", "kernel": "6.14.0"}),
        json!({"name": "Ubuntu", "version": ["26.04"], "kernel": "6.14.0"}),
    ] {
        let (client, _) = client_on(input(&[json!({"ok": {
            "os": os, "vulkan": "ok", "gpus": [],
        }})]));
        let got = client.node_info();
        assert!(
            matches!(got, Err(ClientError::Other(_))),
            "os {os}: refused: {got:?}"
        );
    }
    for vulkan in [
        json!(null),
        json!("OK"),
        json!("unknown"),
        json!(1),
        json!([]),
    ] {
        let (client, _) = client_on(input(&[json!({"ok": {
            "os": {"name": null, "version": null, "kernel": null},
            "vulkan": vulkan,
            "gpus": [],
        }})]));
        let got = client.node_info();
        assert!(
            matches!(got, Err(ClientError::Other(_))),
            "`vulkan` {vulkan}: not one of the three words, refused: {got:?}"
        );
    }
    // One row, and the `vulkan` pair of a row.
    let good_row = json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null,
                         "driver": "amdgpu", "version": null, "vulkan": null});
    let keys = |v: &Value| -> Vec<String> {
        let mut k: Vec<String> = v
            .as_object()
            .expect("a row is an object")
            .keys()
            .cloned()
            .collect();
        k.sort();
        k
    };
    // Every row of the fixture carries exactly the keys this loop cuts, so
    // a cut row is a fixture row with one thing broken, not a shape the
    // manager never answers.
    for (n, fixture) in node_info_document()["gpus"]
        .as_array()
        .expect("the rows")
        .iter()
        .enumerate()
    {
        assert_eq!(
            keys(fixture),
            keys(&good_row),
            "row {n} of the fixture answers the keys of the good row"
        );
    }
    for row in [
        json!("not a row"),
        json!(null),
        // A key of the row missing, whatever it is: the manager answers all
        // of them, so a missing one is no shape to read a row out of.
        json!({"vendor": "1002", "name": null, "driver": "amdgpu", "version": null, "vulkan": null}),
        json!({"pci": "0000:03:00.0", "name": null, "driver": "amdgpu", "version": null, "vulkan": null}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "driver": "amdgpu", "version": null, "vulkan": null}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null, "version": null, "vulkan": null}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null, "driver": "amdgpu", "vulkan": null}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null, "driver": "amdgpu", "version": null}),
        // A text that is neither a string nor null.
        json!({"pci": 3, "vendor": "1002", "name": null, "driver": "amdgpu", "version": null, "vulkan": null}),
        json!({"pci": "0000:03:00.0", "vendor": 0x1002, "name": null, "driver": "amdgpu", "version": null, "vulkan": null}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": {"a": 1}, "driver": "amdgpu", "version": null, "vulkan": null}),
        // The `vulkan` of a row: null, an object of the two texts, nothing else.
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null, "driver": "amdgpu", "version": null, "vulkan": "RADV"}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null, "driver": "amdgpu", "version": null, "vulkan": {}}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null, "driver": "amdgpu", "version": null, "vulkan": {"driver": "RADV"}}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null, "driver": "amdgpu", "version": null, "vulkan": {"driver": "RADV", "info": 25}}),
        json!({"pci": "0000:03:00.0", "vendor": "1002", "name": null, "driver": "amdgpu", "version": null, "vulkan": []}),
    ] {
        let (client, _) = client_on(input(&[json!({"ok": {
            "os": {"name": null, "version": null, "kernel": null},
            "vulkan": "ok",
            "gpus": [row],
        }})]));
        let got = client.node_info();
        assert!(
            matches!(got, Err(ClientError::Other(_))),
            "{row}: a row of the wrong shape is refused: {got:?}"
        );
    }
}

/// A client acting for the signed-in user asks `NodeInfoAs`, with the
/// principal: the bff always asks this way, and the manager reads the node
/// for a current member of `pai`.
#[test]
fn an_acting_client_asks_the_node_info_for_the_signed_in_user() {
    let (client, sent) = client_on(input(&[json!({"ok": {
        "os": {"name": null, "version": null, "kernel": null},
        "vulkan": "none",
        "gpus": [],
    }})]));
    let bound = client.acting_for("alice");
    assert_eq!(
        bound.node_info().map(|i| i.vulkan).ok(),
        Some(Status::None),
        "the empty node info, answered to the As form"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "NodeInfoAs", "principal": "alice"})],
        "the As form, with the principal as given"
    );
}

/// The refusals of the node's info cross the wire like every other
/// method's: the gate's `NotAuthorized` for a caller without quiet
/// `control`, and the same word for a `NodeInfoAs` principal who is no
/// member of `pai` (the bff answers that 403 and ends the session). The
/// read may spawn a child, so a refusal is the caller's last word: the
/// client answers the error and nothing else.
#[test]
fn a_node_info_refusal_is_the_error_the_manager_sent() {
    let (client, _) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
    assert_eq!(
        client.node_info(),
        Err(ClientError::NotAuthorized),
        "the plain form, refused by the quiet `control` check"
    );
    let (client, sent) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
    let bound = client.acting_for("alice");
    assert_eq!(
        bound.node_info(),
        Err(ClientError::NotAuthorized),
        "the As form, refused for a principal outside `pai`"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "NodeInfoAs", "principal": "alice"})],
        "the refusal answers the As call"
    );
}

/// The model facts of one saved profile (L1, ARCHITECTURE.md (1)) cross the
/// stream as the three fields of the design: `model` the resolved absolute
/// path (null when the section names none), `info` the four counts and the
/// tensor list 2j adds (J1: `tensors` rows of `name` and `bytes`, and
/// `tensorsTruncated`, in the stream's snake_case `tensors_truncated`),
/// `reason` the keyed why. Exactly one of `info` and `reason` is there; the
/// counts are read as the manager's own `Shape` fields, the way every row of
/// this protocol is spelled. The frame a plain (not acting) client sends is
/// `ModelInfo` with the profile.
#[test]
fn the_model_info_reply_is_the_facts_or_the_reason_the_manager_answered() {
    use crate::client::{ModelFacts, ModelInfoReply, Reason, TensorRow};

    let (client, sent) = client_on(input(&[json!({"ok": {
        "model": "/var/lib/llama.cpp/models/m.gguf",
        "info": {
            "block_count": 40u64, "moe": true, "expert_count": 128u64, "expert_used": 8u64,
            "tensors": [
                {"name": "token_embd.weight", "bytes": 1048576u64},
                {"name": "blk.0.ffn_gate_exps.weight", "bytes": 2048u64},
            ],
            "tensors_truncated": false,
        },
        "reason": null,
    }})]));
    assert_eq!(
        client.model_info("moe-abs"),
        Ok(ModelInfoReply {
            model: Some("/var/lib/llama.cpp/models/m.gguf".into()),
            info: Some(ModelFacts {
                mtp_heads: 0,
                architecture: None,
                architecture_known: None,
                block_count: 40,
                moe: true,
                expert_count: 128,
                expert_used: 8,
                tensors: vec![
                    TensorRow {
                        name: "token_embd.weight".into(),
                        bytes: 1048576,
                    },
                    TensorRow {
                        name: "blk.0.ffn_gate_exps.weight".into(),
                        bytes: 2048,
                    },
                ],
                tensors_truncated: false,
            }),
            reason: None,
        }),
        "the facts, in the manager's order, with the path it read, and the tensor list \
         row by row"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "ModelInfo", "profile": "moe-abs"})],
        "the plain form, with the profile as given"
    );

    // No facts: a fetch key, with the key as the reason's only value.
    let (client, _) = client_on(input(&[json!({"ok": {
        "model": "/var/lib/llama.cpp/models/x.gguf",
        "info": null,
        "reason": {"key": "model-info-fetched", "args": ["hf-repo"]},
    }})]));
    assert_eq!(
        client.model_info("fetched").map(|r| (r.model, r.reason)),
        Ok((
            Some("/var/lib/llama.cpp/models/x.gguf".into()),
            Some(Reason {
                key: "model-info-fetched".into(),
                args: vec!["hf-repo".into()],
            })
        )),
        "the reason is data of a call that worked, not an error"
    );

    // A profile with no `model`: no path at all.
    let (client, _) = client_on(input(&[json!({"ok": {
        "model": null,
        "info": null,
        "reason": {"key": "model-profile-no-model", "args": ["no-model"]},
    }})]));
    let got = client.model_info("no-model").expect("an answer");
    assert_eq!(got.model, None);
    assert_eq!(got.info, None);
    assert_eq!(
        got.reason.map(|r| (r.key, r.args)),
        Some((
            "model-profile-no-model".to_string(),
            vec!["no-model".to_string()]
        ))
    );

    // A path with no shard of it: the reason names the path.
    let (client, _) = client_on(input(&[json!({"ok": {
        "model": "/m/x-00001-of-00002.gguf",
        "info": null,
        "reason": {"key": "model-info-missing", "args": ["/m/x-00002-of-00002.gguf"]},
    }})]));
    let got = client.model_info("shards").expect("an answer");
    assert_eq!(
        got.reason.map(|r| r.args),
        Some(vec!["/m/x-00002-of-00002.gguf".to_string()])
    );

    // Past the cap: the flag travels as the manager answered it, so the
    // page knows the list it shows is not the whole model.
    let (client, _) = client_on(input(&[json!({"ok": {
        "model": "/m/many.gguf",
        "info": {
            "block_count": 1u64, "moe": false, "expert_count": 0u64, "expert_used": 0u64,
            "tensors": [{"name": "t00000", "bytes": 4096u64}],
            "tensors_truncated": true,
        },
        "reason": null,
    }})]));
    assert_eq!(
        client.model_info("many").map(|r| {
            let facts = r.info.expect("facts");
            (facts.tensors.len(), facts.tensors_truncated)
        }),
        Ok((1, true)),
        "the flag is the manager's answer, not the client's guess"
    );
}

/// A `ModelInfo` reply of the wrong shape is `Other`, like every other
/// row: a page that read a half-reply would show 0 blocks for a model with
/// 64, the sliders on the wrong end. Every field is read strictly: `model`
/// a string or null, `info` and `reason` an object or null, exactly one of
/// them, the counts numbers that are neither negative nor text, `args` a
/// list of strings.
#[test]
fn a_model_info_reply_of_the_wrong_shape_is_other() {
    let ok = |reply: serde_json::Value| json!({"ok": reply});
    for reply in [
        // Not an object, and no fields at all.
        ok(json!([])),
        ok(json!(null)),
        ok(json!({})),
        // Both, and neither: the reply says nothing about what it read.
        json!({"ok": {
            "model": null,
            "info": {"block_count": 1u64, "moe": false, "expert_count": 0u64, "expert_used": 0u64},
            "reason": {"key": "model-info-missing", "args": []},
        }}),
        json!({"ok": {"model": "/m/x.gguf", "info": null, "reason": null}}),
        // `model` of the wrong type.
        json!({"ok": {"model": 1, "info": null, "reason": {"key": "k", "args": []}}}),
        json!({"ok": {"model": true, "info": null, "reason": {"key": "k", "args": []}}}),
        // The tensor list 2j adds (J1): the manager writes it with every
        // read, so a `tensors` that is not a list of `{name, bytes}` rows,
        // a row missing one of its two, or a `tensors_truncated` that is
        // not a bool, is the shape of no manager.
        json!({"ok": {"model": "/m/x.gguf", "reason": null, "info": {
            "block_count": 1u64, "moe": false, "expert_count": 0u64, "expert_used": 0u64,
            "tensors_truncated": false,
        }}}),
        json!({"ok": {"model": "/m/x.gguf", "reason": null, "info": {
            "block_count": 1u64, "moe": false, "expert_count": 0u64, "expert_used": 0u64,
            "tensors": "token_embd.weight", "tensors_truncated": false,
        }}}),
        json!({"ok": {"model": "/m/x.gguf", "reason": null, "info": {
            "block_count": 1u64, "moe": false, "expert_count": 0u64, "expert_used": 0u64,
            "tensors": [{"name": "token_embd.weight"}], "tensors_truncated": false,
        }}}),
        json!({"ok": {"model": "/m/x.gguf", "reason": null, "info": {
            "block_count": 1u64, "moe": false, "expert_count": 0u64, "expert_used": 0u64,
            "tensors": [{"name": "token_embd.weight", "bytes": "1024"}],
            "tensors_truncated": false,
        }}}),
        json!({"ok": {"model": "/m/x.gguf", "reason": null, "info": {
            "block_count": 1u64, "moe": false, "expert_count": 0u64, "expert_used": 0u64,
            "tensors": [],
        }}}),
        // `info` of the wrong shape: a field missing, a text count, a
        // negative one, `moe` not a bool, `info` not an object.
        json!({"ok": {"model": null, "info": {"moe": false, "expert_count": 0u64, "expert_used": 0u64}, "reason": null}}),
        json!({"ok": {"model": null, "info": {"block_count": "40", "moe": false, "expert_count": 0u64, "expert_used": 0u64}, "reason": null}}),
        json!({"ok": {"model": null, "info": {"block_count": -1i64, "moe": false, "expert_count": 0u64, "expert_used": 0u64}, "reason": null}}),
        json!({"ok": {"model": null, "info": {"block_count": 1u64, "moe": "yes", "expert_count": 0u64, "expert_used": 0u64}, "reason": null}}),
        json!({"ok": {"model": null, "info": [], "reason": null}}),
        // `reason` of the wrong shape: no key, a key that is not a string,
        // no args, args not a list, a value that is not a string.
        json!({"ok": {"model": null, "info": null, "reason": {"args": []}}}),
        json!({"ok": {"model": null, "info": null, "reason": {"key": 1, "args": []}}}),
        json!({"ok": {"model": null, "info": null, "reason": {"key": "k"}}}),
        json!({"ok": {"model": null, "info": null, "reason": {"key": "k", "args": {}}}}),
        json!({"ok": {"model": null, "info": null, "reason": {"key": "k", "args": [1]}}}),
        json!({"ok": {"model": null, "info": null, "reason": "model-info-missing"}}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let got = client.model_info("p");
        assert!(
            matches!(got, Err(ClientError::Other(_))),
            "{reply}: a reply of the wrong shape is refused: {got:?}"
        );
    }
}

/// A client acting for the signed-in user asks `ModelInfoAs`, with the
/// principal: the bff always asks this way, and the manager reads the file
/// for a member of `pai`.
#[test]
fn an_acting_client_asks_the_model_info_for_the_signed_in_user() {
    let (client, sent) = client_on(input(&[json!({"ok": {
        "model": null,
        "info": null,
        "reason": {"key": "model-profile-no-model", "args": ["p"]},
    }})]));
    let bound = client.acting_for("alice");
    assert!(
        bound.model_info("p").is_ok(),
        "an answer of no facts is still an answer"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "ModelInfoAs", "principal": "alice", "profile": "p"})],
        "the As form, with the principal as given"
    );
}

/// The refusals of the model-info read cross the wire like every other
/// method's: the gate's `NotAuthorized` for a caller without `control` (and
/// for an `As` principal outside `pai`), and the keyed
/// `no-model-profile-named` for an id the pool has no section for, which is
/// the page's 404.
#[test]
fn a_model_info_refusal_is_the_error_the_manager_sent() {
    let (client, _) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
    assert_eq!(
        client.model_info("moe-abs"),
        Err(ClientError::NotAuthorized),
        "the plain form, refused by the quiet `control` check"
    );
    let (client, sent) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
    assert_eq!(
        client.acting_for("bob").model_info("moe-abs"),
        Err(ClientError::NotAuthorized),
        "the As form, refused for a principal outside `pai`"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "ModelInfoAs", "principal": "bob", "profile": "moe-abs"})],
        "the refusal answers the As call"
    );
    let (client, _) = client_on(input(&[error_reply(
        "Invalid",
        &Refusal {
            key: "no-model-profile-named",
            values: vec!["nope".into()],
        }
        .encode(),
    )]));
    assert_eq!(
        client.model_info("nope"),
        Err(ClientError::Invalid(Refusal {
            key: "no-model-profile-named",
            values: vec!["nope".into()],
        })),
        "the keyed refusal, with the id it names, is the page's 404"
    );
}

/// A reply that is neither a value nor an error, or the wrong value for
/// the method, is Other, never a panic.
#[test]
fn a_reply_of_the_wrong_shape_is_other() {
    let cases: [(&str, Call, Value); 16] = [
        (
            "boot_enabled",
            |c| c.boot_enabled("default").err(),
            json!({"ok": "enabled"}),
        ),
        (
            "boot_enabled",
            |c| c.boot_enabled("default").err(),
            json!({"ok": null}),
        ),
        (
            "boot_enabled",
            |c| c.boot_enabled("default").err(),
            json!({"ok": 1}),
        ),
        (
            "set_boot_enabled",
            |c| c.set_boot_enabled("default", true).err(),
            json!({"ok": true}),
        ),
        (
            "list_instances",
            |c| c.list_instances().err(),
            json!({"ok": "default"}),
        ),
        (
            "list_instances",
            |c| c.list_instances().err(),
            json!({"ok": [1, 2]}),
        ),
        (
            "list_instances",
            |c| c.list_instances().err(),
            json!({"ok": null}),
        ),
        ("status", |c| c.status("default").err(), json!({"ok": 5})),
        ("status", |c| c.status("default").err(), json!({"ok": null})),
        (
            "read_file",
            |c| c.read_file("models.ini").err(),
            json!({"ok": true}),
        ),
        ("start", |c| c.start("default").err(), json!({})),
        (
            "start",
            |c| c.start("default").err(),
            json!({"error": "NotAuthorized"}),
        ),
        (
            "start",
            |c| c.start("default").err(),
            json!({"error": {"name": "org.privateai.Manager1.Error.NotAuthorized"}}),
        ),
        (
            "instances",
            |c| c.instances().err(),
            json!({"ok": "default"}),
        ),
        (
            "instances",
            |c| c.instances().err(),
            json!({"ok": [{"id": "default", "engine": "llama.cpp"}]}),
        ),
        (
            "instances",
            |c| c.instances().err(),
            json!({"ok": [{"id": "default", "engine": "llama.cpp", "port": 8080, "profile_tags": "edge", "instance_tags": []}]}),
        ),
    ];
    for (method, f, reply) in cases {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(f(&client), Some(ClientError::Other(_))),
            "{method} given {reply}"
        );
    }
}

/// Every error reply maps exactly as over D-Bus, through `from_reply`.
#[test]
fn error_replies_map_like_dbus() {
    let refusal = Refusal {
        key: "not-whole-number-in-range",
        values: vec!["Port".into(), "70000".into(), "1".into(), "65535".into()],
    };
    let cases = [
        (
            error_reply("NotAuthorized", "NotAuthorized"),
            ClientError::NotAuthorized,
        ),
        (
            error_reply("InvalidId", "InvalidId"),
            ClientError::InvalidId,
        ),
        (
            error_reply("NoInstance", "NoInstance"),
            ClientError::NoInstance,
        ),
        (
            error_reply("BadFileName", "BadFileName"),
            ClientError::BadFileName,
        ),
        (
            error_reply("AddressInUse", "default"),
            ClientError::AddressInUse("default".into()),
        ),
        (
            error_reply("UnresolvableHost", "nowhere.invalid"),
            ClientError::UnresolvableHost("nowhere.invalid".into()),
        ),
        (
            error_reply("Service", "llama.cpp@broken.service failed"),
            ClientError::Service("llama.cpp@broken.service failed".into()),
        ),
        (
            error_reply("Io", "permission denied"),
            ClientError::Io("permission denied".into()),
        ),
        (
            error_reply("Invalid", &refusal.encode()),
            ClientError::Invalid(refusal.clone()),
        ),
        (
            error_reply("NoServerProfile", "nope café"),
            ClientError::NoServerProfile("nope café".into()),
        ),
        (
            // The profile and the instance, split at the separator the
            // refusal's encode uses.
            error_reply("ServerProfileInUse", "lan 2 (café)\u{1f}lan-2"),
            ClientError::ServerProfileInUse("lan 2 (café)".into(), "lan-2".into()),
        ),
        (
            // A name the pair is not there for: the message is the
            // profile's own name, and nothing is split.
            error_reply("NoServerProfile", "lan-2\u{1f}lan-2"),
            ClientError::NoServerProfile("lan-2\u{1f}lan-2".into()),
        ),
    ];
    for (reply, expected) in cases {
        for (method, f) in EVERY_METHOD {
            let (client, _) = client_on(input(std::slice::from_ref(&reply)));
            assert_eq!(f(&client), Some(expected.clone()), "{method} given {reply}");
        }
    }
    // A name this client does not know, the manager's malformed-request
    // reply among them, keeps its name and message.
    for (name, message) in [
        ("org.privateai.Manager1.Error.BadRequest", "not a request"),
        ("org.privateai.Manager1.Error.NewKind", "detail"),
    ] {
        let reply = json!({"error": {"name": name, "message": message}});
        let (client, _) = client_on(input(&[reply]));
        match client.start("default") {
            Err(ClientError::Other(detail)) => {
                assert!(
                    detail.contains(name) && detail.contains(message),
                    "{detail:?}"
                )
            }
            other => panic!("{name}: {other:?}"),
        }
    }
}

// ── The wire ────────────────────────────────────────────────────────

/// Each method sends one frame, its request named and shaped as pinned
/// in the module header, and reads one reply.
#[test]
fn every_method_sends_its_request() {
    let contents = "[Qwen 3 (v2) é]\nmodel = /models/q.gguf\n";
    let cases: [(Call, Value); 18] = [
        (
            |c| c.boot_enabled("lan-2").err(),
            json!({"method": "BootEnabled", "id": "lan-2"}),
        ),
        (
            |c| c.set_boot_enabled("lan-2", true).err(),
            json!({"method": "SetBootEnabled", "id": "lan-2", "enabled": true}),
        ),
        (
            |c| c.set_boot_enabled("lan-2", false).err(),
            json!({"method": "SetBootEnabled", "id": "lan-2", "enabled": false}),
        ),
        (
            |c| c.list_instances().err(),
            json!({"method": "ListInstances"}),
        ),
        (
            |c| c.status("lan-2").err(),
            json!({"method": "Status", "id": "lan-2"}),
        ),
        (
            |c| c.start("lan-2").err(),
            json!({"method": "Start", "id": "lan-2"}),
        ),
        (
            |c| c.stop("lan-2").err(),
            json!({"method": "Stop", "id": "lan-2"}),
        ),
        (
            |c| c.restart("lan-2").err(),
            json!({"method": "Restart", "id": "lan-2"}),
        ),
        (
            |c| c.read_file("server@lan-2.ini").err(),
            json!({"method": "ReadFile", "name": "server@lan-2.ini"}),
        ),
        (
            |c| {
                c.write_file(
                    "models.ini",
                    "[Qwen 3 (v2) é]\nmodel = /models/q.gguf\n",
                    false,
                )
                .err()
            },
            json!({"method": "WriteFile", "name": "models.ini", "contents": contents, "keep_api_key": false}),
        ),
        (
            |c| {
                c.write_file("server@lan-2.ini", "[Server]\nOpencodeApiKey =\n", true)
                    .err()
            },
            json!({"method": "WriteFile", "name": "server@lan-2.ini", "contents": "[Server]\nOpencodeApiKey =\n", "keep_api_key": true}),
        ),
        (
            |c| {
                c.write_file_if(
                    "models.ini",
                    "[Qwen 3 (v2) é]\nmodel = /models/q.gguf\n",
                    "",
                )
                .err()
            },
            // The compare and swap: the file's name, the new content and
            // the content it must still hold, and no `keep_api_key`.
            json!({"method": "WriteFileIf", "name": "models.ini", "contents": contents, "expected": ""}),
        ),
        (
            |c| {
                c.set_instance_profile_server("default", "Qwen 3 (v2) é")
                    .err()
            },
            json!({"method": "SetInstanceProfileServer", "profile": "default", "server_profile": "Qwen 3 (v2) é"}),
        ),
        (
            |c| {
                c.add_instance_profile_shadow("default", "Qwen 3 (v2) é", "Qwen 3 (v2) é", "", "")
                    .err()
            },
            json!({"method": "AddInstanceProfileShadow", "profile": "default", "original": "Qwen 3 (v2) é", "name": "Qwen 3 (v2) é", "from_profile": "", "from_entry": ""}),
        ),
        (|c| c.instances().err(), json!({"method": "Instances"})),
        (
            |c| c.set_instance_tags("lan-2", &tags()).err(),
            json!({"method": "SetInstanceTags", "instance": "lan-2", "tags": ["edge", "v2"]}),
        ),
        (
            |c| c.set_instance_label("lan-2", "Coding box").err(),
            json!({"method": "SetInstanceLabel", "instance": "lan-2", "label": "Coding box"}),
        ),
        (
            |c| c.set_model_profile_tags("qwen", &tags()).err(),
            json!({"method": "SetModelProfileTags", "profile": "qwen", "tags": ["edge", "v2"]}),
        ),
    ];
    for (f, request) in cases {
        // Any reply will do: what is pinned here is the request.
        let (client, sent) = client_on(input(&[error_reply("InvalidId", "InvalidId")]));
        assert_eq!(f(&client), Some(ClientError::InvalidId), "{request}");
        assert_eq!(sent_frames(&sent), vec![request.clone()], "{request}");
    }
}

#[test]
fn every_value_reply_is_read() {
    let (client, _) = client_on(input(&[json!({"ok": ["broken", "default", "lan-2"]})]));
    assert_eq!(
        client.list_instances(),
        Ok(vec!["broken".into(), "default".into(), "lan-2".into()])
    );
    let (client, _) = client_on(input(&[json!({"ok": []})]));
    assert_eq!(client.list_instances(), Ok(vec![]));

    for (name, state) in [
        ("active", InstanceState::Active),
        ("inactive", InstanceState::Inactive),
        ("failed", InstanceState::Failed),
        ("activating", InstanceState::Activating),
        ("deactivating", InstanceState::Deactivating),
        ("maintenance", InstanceState::Other("maintenance".into())),
    ] {
        let (client, _) = client_on(input(&[json!({"ok": name})]));
        assert_eq!(client.status("default"), Ok(state), "{name}");
    }

    for (method, f) in [
        (
            "start",
            (|c| c.start("default")) as fn(&PipeClient<Script>) -> Result<(), ClientError>,
        ),
        ("stop", |c| c.stop("default")),
        ("restart", |c| c.restart("default")),
        ("write_file", |c| {
            c.write_file("models.ini", "[m]\nmodel = /m.gguf\n", false)
        }),
    ] {
        let (client, _) = client_on(input(&[json!({"ok": null})]));
        assert_eq!(f(&client), Ok(()), "{method}");
    }

    for enabled in [true, false] {
        let (client, _) = client_on(input(&[json!({"ok": enabled})]));
        assert_eq!(client.boot_enabled("default"), Ok(enabled));
        let (client, _) = client_on(input(&[json!({"ok": null})]));
        assert_eq!(client.set_boot_enabled("default", enabled), Ok(()));
    }

    let text = "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n";
    let file = |text: &str, withheld: bool| ManagerFile {
        text: text.into(),
        withheld,
    };
    let (client, _) = client_on(input(&[json!({"ok": {"text": text, "withheld": false}})]));
    assert_eq!(client.read_file("models.ini"), Ok(Some(file(text, false))));
    let (client, _) = client_on(input(&[json!({"ok": null})]));
    assert_eq!(
        client.read_file("models.ini.disabled"),
        Ok(None),
        "no such file"
    );
    let (client, _) = client_on(input(&[json!({"ok": {"text": "", "withheld": false}})]));
    assert_eq!(
        client.read_file("models.ini.disabled"),
        Ok(Some(file("", false))),
        "an empty file is not a missing one"
    );
    let blanked = "[Server]\nPort = 8080\nOpencodeApiKey =\n";
    let (client, _) = client_on(input(&[json!({"ok": {"text": blanked, "withheld": true}})]));
    assert_eq!(
        client.read_file("server@default.ini"),
        Ok(Some(file(blanked, true))),
        "the manager withheld the API key"
    );
}

/// A ReadFile reply in another shape is no file: the bare text of an
/// older manager (which would not say whether it withheld the API key),
/// an object missing a member or with a member of the wrong type.
#[test]
fn a_read_file_reply_of_another_shape_is_other() {
    for reply in [
        json!({"ok": "[Server]\nPort = 8080\n"}),
        json!({"ok": {"text": "[Server]\n"}}),
        json!({"ok": {"withheld": false}}),
        json!({"ok": {"text": "[Server]\n", "withheld": "no"}}),
        json!({"ok": {"text": 7, "withheld": false}}),
        json!({"ok": true}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(
                client.read_file("server@default.ini"),
                Err(ClientError::Other(_))
            ),
            "{reply}"
        );
    }
}

/// Calls in a row each read their own reply, in order, on one stream.
#[test]
fn calls_in_a_row_read_their_own_replies() {
    let (client, sent) = client_on(input(&[
        json!({"ok": ["default"]}),
        error_reply("NotAuthorized", "NotAuthorized"),
        json!({"ok": "inactive"}),
    ]));
    assert_eq!(client.list_instances(), Ok(vec!["default".to_string()]));
    assert_eq!(client.start("default"), Err(ClientError::NotAuthorized));
    assert_eq!(client.status("default"), Ok(InstanceState::Inactive));
    assert_eq!(
        sent_frames(&sent),
        vec![
            json!({"method": "ListInstances"}),
            json!({"method": "Start", "id": "default"}),
            json!({"method": "Status", "id": "default"}),
        ]
    );
}

// ── The named pipe (Windows) ─────────────────────────────────────────

/// Pipe Names: `\\.\pipe\<name>`, the name without a backslash, at
/// most 256 characters in all.
#[test]
fn the_pipe_is_the_manager_s_local_pipe() {
    assert_eq!(PIPE_NAME, r"\\.\pipe\private-ai-manager");
    let name = PIPE_NAME.strip_prefix(r"\\.\pipe\").expect("a local pipe");
    assert!(!name.is_empty() && !name.contains('\\'), "{PIPE_NAME}");
    assert!(PIPE_NAME.len() <= 256);
}

#[test]
fn the_client_asks_to_read_and_write_data_only() {
    const FILE_GENERIC_READ: u32 = 0x0012_0089;
    const FILE_WRITE_DATA: u32 = 0x2;
    const FILE_CREATE_PIPE_INSTANCE: u32 = 0x4;
    assert_eq!(CLIENT_ACCESS, FILE_GENERIC_READ | FILE_WRITE_DATA);
    assert_eq!(CLIENT_ACCESS & FILE_CREATE_PIPE_INSTANCE, 0);
}

#[test]
fn the_client_lets_the_server_identify_it_only() {
    const SECURITY_SQOS_PRESENT: u32 = 0x0010_0000;
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    assert_eq!(
        CLIENT_FLAGS,
        SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION
    );
}

#[test]
fn no_pipe_means_no_manager() {
    // ERROR_FILE_NOT_FOUND: the manager is not running.
    assert_eq!(open_error(2), OpenError::Fail(ClientError::Unavailable));
}

/// The security descriptor keeps out everyone but SYSTEM,
/// Administrators and interactive users: a service account or a network
/// logon is refused at the open.
#[test]
fn a_refused_open_is_not_authorized() {
    assert_eq!(open_error(5), OpenError::Fail(ClientError::NotAuthorized));
}

#[test]
fn a_busy_pipe_is_waited_for() {
    assert_eq!(open_error(231), OpenError::Busy);
}

#[test]
fn any_other_open_failure_names_its_code() {
    for code in [3, 87, 1450] {
        assert_eq!(
            open_error(code),
            OpenError::Fail(ClientError::Other(format!("Win32 error {code}")))
        );
    }
}

// ── The pipe's owner (GW8d) ─────────────────────────────────────────
// ARCHITECTURE.md, "The gateway on Windows (GW8)", (4): while the manager is
// down any local user may create its pipe's name.

/// LocalSystem, the manager's account.
#[test]
fn gw8d_a_pipe_owned_by_local_system_is_taken() {
    assert_eq!(check_pipe_owner(Some("S-1-5-18")), Ok(()));
}

/// A refused owner reads as an unreachable manager.
fn assert_owner_refused(owner: Option<&str>) {
    assert_eq!(
        check_pipe_owner(owner),
        Err(ClientError::Unavailable),
        "{owner:?}"
    );
}

#[test]
fn gw8d_a_pipe_a_user_owns_is_refused() {
    assert_owner_refused(Some("S-1-5-21-1004336348-1177238915-682003330-1001"));
}

#[test]
fn gw8d_a_pipe_the_administrators_group_owns_is_refused() {
    assert_owner_refused(Some("S-1-5-32-544"));
}

#[test]
fn gw8d_an_empty_or_unreadable_owner_is_refused() {
    assert_owner_refused(None);
    assert_owner_refused(Some(""));
}

/// The whole SID is compared.
#[test]
fn gw8d_a_sid_that_only_resembles_local_system_s_is_refused() {
    for owner in [
        "S-1-5-180",
        "S-1-5-18-1001",
        "S-1-5-1",
        "S-1-5-19",
        "S-1-5-20",
    ] {
        assert_owner_refused(Some(owner));
    }
}

/// The Windows open reads the owner and applies the rule before it makes a
/// client, the only thing that can send a byte. Read as text: the open
/// compiles on Windows only.
#[test]
fn gw8d_the_open_checks_the_owner_before_it_makes_a_client() {
    let src = include_str!("pipe.rs");
    let start = src.find("\nfn connect_at(").expect("fn connect_at");
    let body = &src[start..];
    let body = &body[..body.find("\n}").expect("end of connect_at")];
    let check = body.find("check_pipe_owner(").expect("the owner rule");
    let client = body.find("PipeClient::new(").expect("the client");
    assert!(check < client, "{body}");
    assert!(src.contains("GetSecurityInfo"), "the owner is never read");
}

/// A pipe this test's account made, so never LocalSystem's (CI's user, or the
/// Administrators group for its elevated token): the open is refused.
#[cfg(windows)]
#[test]
fn gw8d_a_pipe_another_account_made_is_refused_at_the_open() {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows_sys::Win32::System::Pipes::{CreateNamedPipeW, PIPE_UNLIMITED_INSTANCES};

    let name = format!(r"\\.\pipe\pai-test-gw8d-{}", std::process::id());
    let wide: Vec<u16> = std::ffi::OsStr::new(&name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let instance = || {
        // SAFETY: a NUL-terminated name, the default security attributes.
        let h = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                0,
                PIPE_UNLIMITED_INSTANCES,
                4096,
                4096,
                0,
                std::ptr::null(),
            )
        };
        assert_ne!(
            h,
            INVALID_HANDLE_VALUE,
            "{}",
            std::io::Error::last_os_error()
        );
        // SAFETY: a handle just created and owned by nothing else.
        unsafe { OwnedHandle::from_raw_handle(h as _) }
    };
    let _served = (instance(), instance());
    // The control: the pipe is there and lets this account in.
    let _open = std::fs::OpenOptions::new()
        .access_mode(CLIENT_ACCESS)
        .custom_flags(CLIENT_FLAGS)
        .open(&name)
        .expect("a plain open");
    assert!(matches!(connect_at(&name), Err(ClientError::Unavailable)));
}

// ── Authenticate ────────────────────────────────────────────────────

/// `authenticate` sends `{"method":"Authenticate","user","password"}`,
/// both exactly as given (nothing trimmed), one frame.
#[test]
fn authenticate_sends_its_request() {
    for (user, password) in [
        ("alice", "s3cret-Pw"),
        (" Alice ", " pässwörd \u{1f511}\"\\\n"),
        ("", ""),
    ] {
        let (client, sent) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
        assert_eq!(
            client.authenticate(user, password),
            Err(ClientError::NotAuthorized)
        );
        assert_eq!(
            sent_frames(&sent),
            vec![json!({"method": "Authenticate", "user": user, "password": password})],
            "{user:?}"
        );
    }
}

/// The reply `{"ok":{"authenticated":bool,"can_configure":bool}}` is
/// (ok, can_configure).
#[test]
fn authenticate_reads_its_reply() {
    for (ok, admin) in [(true, true), (true, false), (false, false), (false, true)] {
        let (client, _) = client_on(input(&[
            json!({"ok": {"authenticated": ok, "can_configure": admin}}),
        ]));
        assert_eq!(client.authenticate("alice", "s3cret-Pw"), Ok((ok, admin)));
    }
}

/// A reply of another shape is Other, never a sign-in: a bare boolean,
/// a member missing or of the wrong type, null, the D-Bus pair as an
/// array, the camelCase spelling.
#[test]
fn an_authenticate_reply_of_another_shape_is_other() {
    for reply in [
        json!({"ok": true}),
        json!({"ok": null}),
        json!({"ok": [true, true]}),
        json!({"ok": {"authenticated": true}}),
        json!({"ok": {"can_configure": true}}),
        json!({"ok": {"authenticated": "yes", "can_configure": false}}),
        json!({"ok": {"authenticated": true, "can_configure": 1}}),
        json!({"ok": {"ok": true, "canConfigure": true}}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(
                client.authenticate("alice", "s3cret-Pw"),
                Err(ClientError::Other(_))
            ),
            "{reply}"
        );
    }
}

/// No error the client gives back holds the password: an error reply
/// that does not echo it, a broken stream, a reply of the wrong shape.
#[test]
fn an_authenticate_error_never_holds_the_password() {
    for bytes in [
        input(&[error_reply("Service", "pam_start failed")]),
        input(&[json!({"ok": "nope"})]),
        Vec::new(),
        frame(b"not json"),
    ] {
        let (client, _) = client_on(bytes);
        let e = client
            .authenticate("alice", "s3cret-Pw")
            .expect_err("an error");
        assert!(!format!("{e:?}").contains("s3cret-Pw"), "{e:?}");
        assert!(!e.text().contains("s3cret-Pw"), "{e:?}");
    }
}

// ── Acting for a signed-in user: the `As` forms ─────────────────────

/// The one frame a client bound to `principal` sends for `act`, on a
/// stream answering `reply`. `act` takes `&dyn ManagerClient`, so the
/// bound client's own type stays the implementation's.
fn frame_sent_for(
    principal: &str,
    reply: Value,
    act: fn(&dyn ManagerClient) -> Option<ClientError>,
) -> Value {
    let (client, sent) = client_on(input(&[reply]));
    let bound = client.acting_for(principal);
    act(&bound);
    let frames = sent_frames(&sent);
    assert_eq!(frames.len(), 1, "one request per call");
    frames[0].clone()
}

/// One row of the frame tables below: the method's name (to name a
/// failure), the call to make on the bound client, the frame it must
/// send. Named: the bare tuple trips clippy::type_complexity.
type Case<'a> = (
    &'a str,
    fn(&dyn ManagerClient) -> Option<ClientError>,
    Value,
);

/// A client acting for `alice` sends the `As` form of every guarded
/// method: the principal is one named field of the request, beside the
/// method's own arguments, and the method's name says it carries one.
#[test]
fn an_acting_client_sends_the_as_forms() {
    let refused = error_reply("InvalidId", "InvalidId");
    let cases: [Case; 12] = [
        (
            "start",
            |c| c.start("default").err(),
            json!({"method": "StartAs", "principal": "alice", "id": "default"}),
        ),
        (
            "stop",
            |c| c.stop("lan-2").err(),
            json!({"method": "StopAs", "principal": "alice", "id": "lan-2"}),
        ),
        (
            "restart",
            |c| c.restart("lan-2").err(),
            json!({"method": "RestartAs", "principal": "alice", "id": "lan-2"}),
        ),
        (
            "read_file",
            |c| c.read_file("server@lan-2.ini").err(),
            json!({"method": "ReadFileAs", "principal": "alice", "name": "server@lan-2.ini"}),
        ),
        (
            "write_file",
            |c| {
                c.write_file("models.ini", "[m]\nmodel = /m/x.gguf\n", false)
                    .err()
            },
            json!({"method": "WriteFileAs", "principal": "alice", "name": "models.ini", "contents": "[m]\nmodel = /m/x.gguf\n", "keep_api_key": false}),
        ),
        (
            "write_file_if",
            |c| {
                c.write_file_if("models.ini", "[m]\nmodel = /m/x.gguf\n", "")
                    .err()
            },
            // The `expected` content travels beside the new one, and no
            // `keep_api_key`: the caller that holds the file's text has
            // no key to preserve.
            json!({"method": "WriteFileIfAs", "principal": "alice", "name": "models.ini", "contents": "[m]\nmodel = /m/x.gguf\n", "expected": ""}),
        ),
        (
            "set_boot_enabled",
            |c| c.set_boot_enabled("lan-2", true).err(),
            json!({"method": "SetBootEnabledAs", "principal": "alice", "id": "lan-2", "enabled": true}),
        ),
        (
            "set_instance_profile_server",
            |c| {
                c.set_instance_profile_server("default", "Qwen 3 (v2) é")
                    .err()
            },
            json!({"method": "SetInstanceProfileServerAs", "principal": "alice", "profile": "default", "server_profile": "Qwen 3 (v2) é"}),
        ),
        (
            "add_instance_profile_shadow",
            |c| {
                c.add_instance_profile_shadow("default", "Qwen 3 (v2) é", "Qwen 3 (v2) é", "", "")
                    .err()
            },
            json!({"method": "AddInstanceProfileShadowAs", "principal": "alice", "profile": "default", "original": "Qwen 3 (v2) é", "name": "Qwen 3 (v2) é", "from_profile": "", "from_entry": ""}),
        ),
        (
            "set_instance_tags",
            |c| c.set_instance_tags("lan-2", &tags()).err(),
            json!({"method": "SetInstanceTagsAs", "principal": "alice", "instance": "lan-2", "tags": ["edge", "v2"]}),
        ),
        (
            "set_instance_label",
            |c| c.set_instance_label("lan-2", "Coding box").err(),
            json!({"method": "SetInstanceLabelAs", "principal": "alice", "instance": "lan-2", "label": "Coding box"}),
        ),
        (
            "set_model_profile_tags",
            |c| c.set_model_profile_tags("qwen", &tags()).err(),
            json!({"method": "SetModelProfileTagsAs", "principal": "alice", "profile": "qwen", "tags": ["edge", "v2"]}),
        ),
    ];
    for (method, act, request) in cases {
        assert_eq!(
            frame_sent_for("alice", refused.clone(), act),
            request,
            "{method}"
        );
    }
}

/// The methods that need no right are unchanged by acting for a
/// principal: no principal in the request, the same frame as the
/// unbound client's.
#[test]
fn an_acting_client_sends_the_unguarded_methods_unchanged() {
    let cases: [Case; 5] = [
        (
            "list_instances",
            |c| c.list_instances().err(),
            json!({"method": "ListInstances"}),
        ),
        (
            "status",
            |c| c.status("lan-2").err(),
            json!({"method": "Status", "id": "lan-2"}),
        ),
        (
            "boot_enabled",
            |c| c.boot_enabled("lan-2").err(),
            json!({"method": "BootEnabled", "id": "lan-2"}),
        ),
        (
            "authenticate",
            |c| c.authenticate("alice", "s3cret-Pw").err(),
            json!({"method": "Authenticate", "user": "alice", "password": "s3cret-Pw"}),
        ),
        (
            "instances",
            |c| c.instances().err(),
            json!({"method": "Instances"}),
        ),
    ];
    for (method, act, request) in cases {
        assert_eq!(
            frame_sent_for("alice", error_reply("InvalidId", "InvalidId"), act),
            request,
            "{method}"
        );
    }
}

/// The principal travels exactly as given: nothing trimmed, folded,
/// shortened or dropped, the empty name and the longest one included (the
/// manager is the one that refuses a name).
#[test]
fn an_acting_client_sends_the_principal_as_given() {
    let long = "a".repeat(256);
    for principal in ["alice", " Alice ", "root", "pässwörd é", "", "a\nb", &long] {
        assert_eq!(
            frame_sent_for(principal, error_reply("InvalidId", "InvalidId"), |c| c
                .start("default")
                .err()),
            json!({"method": "StartAs", "principal": principal, "id": "default"}),
            "{principal:?}"
        );
    }
}

/// S17b: the pipe client's copy sends one frame, the four names beside the
/// method's own, and reads the reply like any other.
#[test]
fn s17b_the_pipe_client_sends_the_copy_request() {
    let (client, sent) = client_on(input(&[error_reply("InvalidId", "InvalidId")]));
    assert_eq!(
        client
            .add_instance_profile_shadow("gpu", "b2c3d4e5", "b2c3d4e5", "src", "f6e5d4c3")
            .err(),
        Some(ClientError::InvalidId),
        "the reply is read as the error it is"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![
            json!({"method": "AddInstanceProfileShadow", "profile": "gpu", "original": "b2c3d4e5", "name": "b2c3d4e5", "from_profile": "src", "from_entry": "f6e5d4c3"})
        ]
    );
}

/// S17b: acting for a principal, the copy rides the `As` form, the principal
/// one named field of the request.
#[test]
fn s17b_the_pipe_client_sends_the_copy_as_form() {
    let frame = frame_sent_for("alice", error_reply("InvalidId", "InvalidId"), |c| {
        c.add_instance_profile_shadow("gpu", "b2c3d4e5", "b2c3d4e5", "src", "f6e5d4c3")
            .err()
    });
    assert_eq!(
        frame,
        json!({"method": "AddInstanceProfileShadowAs", "principal": "alice", "profile": "gpu", "original": "b2c3d4e5", "name": "b2c3d4e5", "from_profile": "src", "from_entry": "f6e5d4c3"})
    );
}

/// S20b-2: the pipe client's carrying copy sends one frame, the carry list
/// beside the two names, and reads the reply like any other.
#[test]
fn s20b2_the_pipe_client_sends_the_carrying_copy_request() {
    let (client, sent) = client_on(input(&[error_reply("InvalidId", "InvalidId")]));
    assert_eq!(
        client
            .copy_instance_profile_carrying("lab", "team", &["gamma", "alpha"])
            .err(),
        Some(ClientError::InvalidId),
        "the reply is read as the error it is"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![
            json!({"method": "CopyInstanceProfileCarrying", "from": "lab", "profile": "team", "carry": ["gamma", "alpha"]})
        ]
    );
}

/// S20b-2: acting for a principal, the carrying copy rides the `As` form, the
/// principal one named field of the request.
#[test]
fn s20b2_the_pipe_client_sends_the_carrying_copy_as_form() {
    let frame = frame_sent_for("alice", error_reply("InvalidId", "InvalidId"), |c| {
        c.copy_instance_profile_carrying("lab", "team", &["gamma"])
            .err()
    });
    assert_eq!(
        frame,
        json!({"method": "CopyInstanceProfileCarryingAs", "principal": "alice", "from": "lab", "profile": "team", "carry": ["gamma"]})
    );
}

/// S20b-2 (DEFECT 2): the pipe client's named carrying create sends one frame:
/// the name, the server profile, the source and the carry list, and reads the
/// drawn id back out of the reply.
#[test]
fn s20b2_the_pipe_client_sends_the_named_carrying_create_request() {
    let (client, sent) = client_on(input(&[json!({"ok": "0a1b2c3d"})]));
    assert_eq!(
        client.create_instance_profile_named_carrying("Carried", "lab", "lab", &["gamma", "alpha"]),
        Ok("0a1b2c3d".to_string()),
        "the reply is the drawn id, read back"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![
            json!({"method": "CreateInstanceProfileNamedCarrying", "name": "Carried", "server_profile": "lab", "from": "lab", "carry": ["gamma", "alpha"]})
        ]
    );
}

/// S20b-2 (DEFECT 2): acting for a principal, the named carrying create rides
/// the `As` form, the principal one named field of the request, first.
#[test]
fn s20b2_the_pipe_client_sends_the_named_carrying_create_as_form() {
    let frame = frame_sent_for("alice", json!({"ok": "0a1b2c3d"}), |c| {
        c.create_instance_profile_named_carrying("Carried", "lab", "lab", &["gamma"])
            .err()
    });
    assert_eq!(
        frame,
        json!({"method": "CreateInstanceProfileNamedCarryingAs", "principal": "alice", "name": "Carried", "server_profile": "lab", "from": "lab", "carry": ["gamma"]})
    );
}

/// S20b-2 (DEFECT 1, the dropped client-side gate): a manager answering
/// protocol 13 is read through, `version()` answering it as every protocol:
/// the loud refusal of an old manager is the manager's unknown-method answer
/// at the carrying verb's call, not a gate here.
#[test]
fn s20b2_the_pipe_client_reads_a_protocol_13_answer_through() {
    let (client, sent) = client_on(input(&[
        json!({"ok": {"version": "0.0.0", "protocol": 13, "extra": "an older manager"}}),
    ]));
    assert_eq!(
        client.version(),
        Ok(Some(ManagerVersion {
            version: "0.0.0".to_string(),
            protocol: 13,
        })),
        "a protocol-13 answer is read through, not refused"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "Version"})],
        "one request"
    );
}

/// A bound client is a `ManagerClient` a service can hand to its handler
/// threads, and it shares the connection of the client it was made from:
/// every call of either, in order, has its own reply.
#[test]
fn a_bound_client_shares_the_connection() {
    fn shared<C: ManagerClient + Send + Sync>(c: C) -> C {
        c
    }
    let (client, sent) = client_on(input(&[
        json!({"ok": null}),
        json!({"ok": null}),
        json!({"ok": "inactive"}),
    ]));
    assert_eq!(client.stop("default"), Ok(()), "the client's own call");
    let bound = shared(client.acting_for("alice"));
    assert_eq!(bound.stop("default"), Ok(()), "the bound client's call");
    assert_eq!(
        bound.status("default"),
        Ok(InstanceState::Inactive),
        "an unguarded method of the bound client"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![
            json!({"method": "Stop", "id": "default"}),
            json!({"method": "StopAs", "principal": "alice", "id": "default"}),
            json!({"method": "Status", "id": "default"}),
        ]
    );
}

// ── Version ─────────────────────────────────────────────────────────

/// The reply of a manager that has no method it is asked for: after it
/// the server closes the connection.
const BAD_REQUEST: &str = "org.privateai.Manager1.Error.BadRequest";

/// `version` sends `{"method":"Version"}` and reads
/// `{"ok":{"version","protocol"}}`. A protocol this client does not know
/// (a newer manager) and a reply field it does not know are read through,
/// not refused: the protocol grows with each additive change.
#[test]
fn version_sends_its_request_and_reads_its_reply() {
    for (version, protocol) in [("2.99.1", 1), ("3.0.0", 2), ("", 0)] {
        let (client, sent) = client_on(input(&[json!({
            "ok": {"version": version, "protocol": protocol, "extra": "a newer manager"},
        })]));
        assert_eq!(
            client.version(),
            Ok(Some(ManagerVersion {
                version: version.to_string(),
                protocol,
            })),
            "{version} {protocol}"
        );
        assert_eq!(
            sent_frames(&sent),
            vec![json!({"method": "Version"})],
            "{version}"
        );
    }
}

/// A manager with no `Version` method answers `BadRequest`: that is no
/// version (None), not a failure.
#[test]
fn version_is_none_against_a_manager_without_the_method() {
    let (client, sent) = client_on(input(&[json!({
        "error": {"name": BAD_REQUEST, "message": "not a request"},
    })]));
    assert_eq!(client.version(), Ok(None));
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "Version"})],
        "one request"
    );
}

/// Only `BadRequest` is "no such method": every other failure is the
/// failure it is, and a reply of another shape is Other.
#[test]
fn a_version_reply_of_another_shape_is_not_none() {
    for reply in [
        json!({"ok": null}),
        json!({"ok": "2.99.1"}),
        json!({"ok": [1]}),
        json!({"ok": {"version": "2.99.1"}}),
        json!({"ok": {"protocol": 1}}),
        json!({"ok": {"version": 1, "protocol": 1}}),
        json!({"ok": {"version": "2.99.1", "protocol": "1"}}),
        json!({"ok": {"version": "2.99.1", "protocol": -1}}),
        json!({"ok": {"version": "2.99.1", "protocol": 4294967296u64}}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(client.version(), Err(ClientError::Other(_))),
            "{reply}"
        );
    }
    for (reply, expected) in [
        (
            error_reply("NotAuthorized", "NotAuthorized"),
            ClientError::NotAuthorized,
        ),
        (
            error_reply("Service", "boom"),
            ClientError::Service("boom".into()),
        ),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert_eq!(client.version(), Err(expected), "{reply}");
    }
    let (client, _) = client_on(Vec::new());
    assert_eq!(
        client.version(),
        Err(ClientError::Unavailable),
        "no manager"
    );
}

/// UL1b round 6: `create_instance` sends the NEW frame, which names no instance
/// id (the manager draws it): the engine, the instance profile, the label, the
/// hostname and the port, each its own field; and it answers the drawn id
/// beside the port (`ARCHITECTURE.md`, "Amendment: generated ids", "The API").
/// Written against the new shape `create_instance(engine, instance_profile,
/// label, hostname, port) -> Result<(String, u16), ClientError>`.
#[test]
fn create_instance_sends_no_id_and_answers_the_drawn_id_and_port() {
    let (client, sent) = client_on(input(&[json!({"ok": {"id": "0a1b2c3d", "port": 8581}})]));
    let answer = client.create_instance("llama.cpp", "alpha", "Coding box", "127.0.0.1", 0);
    assert_eq!(
        answer.expect("the create answers"),
        ("0a1b2c3d".to_string(), 8581),
        "UL1b: the client answers the id the manager drew and the port"
    );
    let frames = sent_frames(&sent);
    assert_eq!(frames.len(), 1, "UL1b: one frame is sent: {frames:?}");
    assert!(
        frames[0].get("instance").is_none(),
        "UL1b: the create frame names no instance id: {}",
        frames[0]
    );
    assert_eq!(
        frames[0],
        json!({
            "method": "CreateInstance",
            "engine": "llama.cpp",
            "instance_profile": "alpha",
            "label": "Coding box",
            "hostname": "127.0.0.1",
            "port": 0,
        }),
        "UL1b: the frame carries the engine, the instance profile, the label, \
         the hostname and the port"
    );
}

// ── ModelsDir (F2b) ─────────────────────────────────────────────────

/// `models_dir` sends `{"method":"ModelsDir"}` with no argument and no
/// principal, and reads the text of `{"ok": "<folder>"}`.
#[test]
fn models_dir_sends_its_request_and_reads_its_text() {
    let (client, sent) = client_on(input(&[json!({"ok": "/x"})]));
    assert_eq!(client.models_dir(), Ok("/x".to_string()));
    assert_eq!(sent_frames(&sent), vec![json!({"method": "ModelsDir"})]);
}

/// An empty text is the manager's answer for "no setting": it stays the
/// empty text, it is not an error and not a guessed folder.
#[test]
fn models_dir_empty_text_stays_empty() {
    let (client, sent) = client_on(input(&[json!({"ok": ""})]));
    assert_eq!(client.models_dir(), Ok(String::new()));
    assert_eq!(sent_frames(&sent), vec![json!({"method": "ModelsDir"})]);
}

/// An answer that is not one text is an error, never a folder picked from
/// the shape it has.
#[test]
fn a_models_dir_answer_of_another_shape_is_other() {
    for reply in [json!({"ok": {"path": "/x"}}), json!({"ok": 5})] {
        let (client, sent) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(client.models_dir(), Err(ClientError::Other(_))),
            "{reply}"
        );
        assert_eq!(
            sent_frames(&sent),
            vec![json!({"method": "ModelsDir"})],
            "{reply}: one request"
        );
    }
}

// ── N4b: the name verbs and `ProfileNames` on the client ──────────────────

/// Each name verb and the read send their request, the `As` form when the
/// client acts for a principal (`frame_sent_for`).
#[test]
fn n4_the_name_verbs_and_the_quiet_read_send_their_request() {
    let cases: [(Call, Value); 4] = [
        (
            |c| c.set_server_profile_name("default", "Office").err(),
            json!({"method": "SetServerProfileName", "profile": "default", "name": "Office"}),
        ),
        (
            |c| c.set_model_profile_name("Qwen", "Fast").err(),
            json!({"method": "SetModelProfileName", "model": "Qwen", "name": "Fast"}),
        ),
        (
            |c| c.set_instance_profile_name("lan", "Office box").err(),
            json!({"method": "SetInstanceProfileName", "profile": "lan", "name": "Office box"}),
        ),
        (
            |c| c.profile_names().err(),
            json!({"method": "ProfileNames"}),
        ),
    ];
    for (f, request) in cases {
        let (client, sent) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
        assert_eq!(f(&client), Some(ClientError::NotAuthorized), "{request}");
        assert_eq!(sent_frames(&sent), vec![request.clone()], "{request}");
    }
}

/// Acting for `alice`, each name verb and the read send their `As` form.
#[test]
fn n4_the_name_verbs_act_for_the_principal() {
    let cases: [Case<'_>; 4] = [
        (
            "set_server_profile_name",
            |c| c.set_server_profile_name("default", "Office").err(),
            json!({"method": "SetServerProfileNameAs", "principal": "alice", "profile": "default", "name": "Office"}),
        ),
        (
            "set_model_profile_name",
            |c| c.set_model_profile_name("Qwen", "Fast").err(),
            json!({"method": "SetModelProfileNameAs", "principal": "alice", "model": "Qwen", "name": "Fast"}),
        ),
        (
            "set_instance_profile_name",
            |c| c.set_instance_profile_name("lan", "Office box").err(),
            json!({"method": "SetInstanceProfileNameAs", "principal": "alice", "profile": "lan", "name": "Office box"}),
        ),
        (
            "profile_names",
            |c| c.profile_names().err(),
            json!({"method": "ProfileNamesAs", "principal": "alice"}),
        ),
    ];
    for (method, act, request) in cases {
        assert_eq!(
            frame_sent_for("alice", error_reply("NotAuthorized", "NotAuthorized"), act),
            request,
            "{method}"
        );
    }
}

/// The rows of `ProfileNames` (one object each: kind, id, name) and the
/// `Affected` of a model's name decode, each in the `ok` envelope; a name
/// verb's `ok: null` is done.
#[test]
fn n4_the_name_rows_and_the_model_answer_decode() {
    let (client, _) = client_on(input(&[json!({"ok": [
        {"kind": "server", "id": "default", "name": "Office"},
        {"kind": "model", "id": "Qwen", "name": "Qwen-Fast"},
    ]})]));
    assert_eq!(
        client.profile_names(),
        Ok(vec![
            crate::client::ProfileName {
                kind: "server".into(),
                id: "default".into(),
                name: "Office".into(),
            },
            crate::client::ProfileName {
                kind: "model".into(),
                id: "Qwen".into(),
                name: "Qwen-Fast".into(),
            },
        ])
    );
    let (client, _) = client_on(input(&[
        json!({"ok": {"running": ["default"], "notConverged": []}}),
    ]));
    assert_eq!(
        client.set_model_profile_name("Qwen", "Fast"),
        Ok(Affected {
            running: vec!["default".into()],
            not_converged: vec![],
        })
    );
    let (client, _) = client_on(input(&[json!({"ok": null})]));
    assert_eq!(client.set_server_profile_name("default", "Office"), Ok(()));
}

/// A wrong-shaped name answer, in the `ok` envelope, is `Other`, whatever the
/// verb: not a list of rows, a row without its name or with a kind that is no
/// text, a model answer that is no `Affected`, a name verb answering a value.
#[test]
fn n4_wrong_shaped_name_answers_are_other() {
    for reply in [
        json!({"ok": "nope"}),
        json!({"ok": {"kind": "server"}}),
        json!({"ok": [{"kind": "server", "id": "default"}]}),
        json!({"ok": [{"kind": 5, "id": "x", "name": "y"}]}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(client.profile_names(), Err(ClientError::Other(_))),
            "{reply}"
        );
    }
    let (client, _) = client_on(input(&[json!({"ok": {"running": "x"}})]));
    assert!(matches!(
        client.set_model_profile_name("Qwen", "Fast"),
        Err(ClientError::Other(_))
    ));
    let (client, _) = client_on(input(&[json!({"ok": ["Office"]})]));
    assert!(matches!(
        client.set_server_profile_name("default", "Office"),
        Err(ClientError::Other(_))
    ));
}

// ── N5t: the named creates on the client ──────────────────────────────────

/// Each named create sends its request: a fresh profile's `from` is `""`, a
/// copy names its source, and the model's `values` are an object of strings.
#[test]
fn n5t_the_named_creates_send_their_request() {
    let cases: [(Call, Value); 4] = [
        (
            |c| {
                c.create_server_profile_named("llama.cpp", "Office", "")
                    .err()
            },
            json!({"method": "CreateServerProfileNamed", "engine": "llama.cpp", "name": "Office", "from": ""}),
        ),
        (
            |c| {
                c.create_server_profile_named("llama.cpp", "Desk", "a1b2c3d4")
                    .err()
            },
            json!({"method": "CreateServerProfileNamed", "engine": "llama.cpp", "name": "Desk", "from": "a1b2c3d4"}),
        ),
        (
            |c| {
                c.create_instance_profile_named("Office box", "default", "")
                    .err()
            },
            json!({"method": "CreateInstanceProfileNamed", "name": "Office box", "server_profile": "default", "from": ""}),
        ),
        (
            |c| {
                c.create_model_profile_named("Fast", "", &[("model".into(), "/m/a.gguf".into())])
                    .err()
            },
            json!({"method": "CreateModelProfileNamed", "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
        ),
    ];
    for (f, request) in cases {
        let (client, sent) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
        assert_eq!(f(&client), Some(ClientError::NotAuthorized), "{request}");
        assert_eq!(sent_frames(&sent), vec![request.clone()], "{request}");
    }
}

/// Acting for `alice`, each named create sends its `As` form, the principal
/// one named field beside the verb's own arguments.
#[test]
fn n5t_the_named_creates_act_for_the_principal() {
    let cases: [Case<'_>; 3] = [
        (
            "create_server_profile_named",
            |c| {
                c.create_server_profile_named("llama.cpp", "Office", "")
                    .err()
            },
            json!({"method": "CreateServerProfileNamedAs", "principal": "alice", "engine": "llama.cpp", "name": "Office", "from": ""}),
        ),
        (
            "create_instance_profile_named",
            |c| {
                c.create_instance_profile_named("Office box", "default", "")
                    .err()
            },
            json!({"method": "CreateInstanceProfileNamedAs", "principal": "alice", "name": "Office box", "server_profile": "default", "from": ""}),
        ),
        (
            "create_model_profile_named",
            |c| {
                c.create_model_profile_named("Fast", "", &[("model".into(), "/m/a.gguf".into())])
                    .err()
            },
            json!({"method": "CreateModelProfileNamedAs", "principal": "alice", "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
        ),
    ];
    for (method, act, request) in cases {
        assert_eq!(
            frame_sent_for("alice", error_reply("NotAuthorized", "NotAuthorized"), act),
            request,
            "{method}"
        );
    }
}

/// The id each named create answers is the `ok` text of its reply.
#[test]
fn n5t_the_named_creates_answer_the_drawn_id() {
    let (client, _) = client_on(input(&[json!({"ok": "0a1b2c3d"})]));
    assert_eq!(
        client.create_server_profile_named("llama.cpp", "Office", ""),
        Ok("0a1b2c3d".to_string())
    );
    let (client, _) = client_on(input(&[json!({"ok": "1f2e3d4c"})]));
    assert_eq!(
        client.create_instance_profile_named("Office box", "default", ""),
        Ok("1f2e3d4c".to_string())
    );
    let (client, _) = client_on(input(&[json!({"ok": "a0b1c2d3"})]));
    assert_eq!(
        client.create_model_profile_named("Fast", "", &[]),
        Ok("a0b1c2d3".to_string())
    );
}

/// A named create's answer that is no id text, whatever the verb (a number,
/// null, a list, an object, an empty text), is `Other`.
#[test]
fn n5t_a_named_create_answer_of_the_wrong_shape_is_other() {
    for reply in [
        json!({"ok": 5}),
        json!({"ok": null}),
        json!({"ok": ["0a1b2c3d"]}),
        json!({"ok": {"id": "0a1b2c3d"}}),
        json!({"ok": ""}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(
                client.create_server_profile_named("llama.cpp", "Office", ""),
                Err(ClientError::Other(_))
            ),
            "server: {reply}"
        );
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(
                client.create_instance_profile_named("Office box", "default", ""),
                Err(ClientError::Other(_))
            ),
            "instance: {reply}"
        );
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert!(
            matches!(
                client.create_model_profile_named("Fast", "", &[]),
                Err(ClientError::Other(_))
            ),
            "model: {reply}"
        );
    }
}

// ── M5b: the Hugging Face token's verbs ─────────────────────────────

/// The record the bff sends: every rule holds.
fn hf_record() -> crate::hf_account::Record {
    crate::hf_account::Record {
        access: crate::hf::Token("hf_oauth_A1b2C3".into()),
        refresh: crate::hf::Token("hf_oauth_R9x8Y7".into()),
        issued_at: 1_700_000_000,
        expires_at: 1_700_028_800,
        scopes: vec!["gated-repos".into()],
        account: "alice-hf".into(),
        client_id: "0123abcd-ef01".into(),
    }
}

/// `set_hf_token` and `refresh_hf_token` send the record as its `hf.ini` text
/// (`Record::render`), `clear_hf_token` the principal it names, and each
/// reads a success as `null`.
#[test]
fn m5b_the_hf_verbs_send_their_requests() {
    let record = hf_record();
    let text = record.render().expect("a rule-abiding record renders");
    let hex = "0".repeat(64);
    let (client, sent) = client_on(input(&[
        json!({"ok": null}),
        json!({"ok": null}),
        json!({"ok": null}),
    ]));
    assert_eq!(client.set_hf_token("alice", &record), Ok(()));
    assert_eq!(client.clear_hf_token("alice"), Ok(()));
    assert_eq!(client.refresh_hf_token(&hex, &record), Ok(()));
    assert_eq!(
        sent_frames(&sent),
        vec![
            json!({"method": "SetHfTokenAs", "principal": "alice", "record": text}),
            json!({"method": "ClearHfTokenAs", "principal": "alice"}),
            json!({"method": "RefreshHfToken", "expected": hex, "record": text}),
        ]
    );
}

/// `hf_credentials` sends `HfCredentials` with nothing else, and reads the
/// record's text back as the record.
#[test]
fn m5b_hf_credentials_reads_the_record_text() {
    let text = hf_record().render().expect("renders");
    let (client, sent) = client_on(input(&[json!({"ok": text})]));
    assert_eq!(client.hf_credentials(), Ok(Some(hf_record())));
    assert_eq!(sent_frames(&sent), vec![json!({"method": "HfCredentials"})]);
}

/// An unexpected reply shape to `hf_credentials` is refused, and its error
/// (Debug) never holds the reply's body.
#[test]
fn m5b_hf_credentials_error_never_holds_the_reply_body() {
    for reply in [
        json!({"ok": {"secret": "hf_oauth_LEAK"}}),
        json!({"ok": ["hf_oauth_LEAK"]}),
        json!({"ok": "hf_oauth_LEAK not a record"}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let err = client.hf_credentials().expect_err("not a record");
        assert!(
            !format!("{err:?}").contains("hf_oauth_LEAK"),
            "{reply}: {err:?}"
        );
    }
}

// ── GW2b: the gateway key verbs ─────────────────────────────────────

/// A key text of the shape the manager draws: `pai_<id>_<64 hex>`, the secret
/// the 32 bytes of 0x07.
const KEY_TEXT: &str =
    "pai_0a1b2c3d_0707070707070707070707070707070707070707070707070707070707070707";

/// The secret part of [`KEY_TEXT`], which no Debug may show.
const KEY_SECRET: &str = "0707070707070707070707070707070707070707070707070707070707070707";

/// A list row as the manager answers it.
fn key_row() -> Value {
    json!({"id": "0a1b2c3d", "name": "laptop", "created": 1_700_000_000, "createdBy": "alice"})
}

/// The plain key verbs send their own frames: `CreateApiKey` with the name,
/// `ListApiKeys` alone, `DeleteApiKey` with the id.
#[test]
fn gw2b_the_key_verbs_send_their_plain_frames() {
    let (client, sent) = client_on(input(&[
        json!({"ok": KEY_TEXT}),
        json!({"ok": []}),
        json!({"ok": null}),
    ]));
    assert!(client.create_api_key("laptop").is_ok());
    assert_eq!(client.list_api_keys(), Ok(vec![]));
    assert_eq!(client.delete_api_key("0a1b2c3d"), Ok(()));
    assert_eq!(
        sent_frames(&sent),
        vec![
            json!({"method": "CreateApiKey", "name": "laptop"}),
            json!({"method": "ListApiKeys"}),
            json!({"method": "DeleteApiKey", "id": "0a1b2c3d"}),
        ]
    );
}

/// A client acting for a principal sends the `As` forms, the principal first.
#[test]
fn gw2b_the_key_verbs_of_an_acting_client_send_the_as_frames() {
    let (client, sent) = client_on(input(&[
        json!({"ok": KEY_TEXT}),
        json!({"ok": []}),
        json!({"ok": null}),
    ]));
    let acting = client.acting_for("alice");
    assert!(acting.create_api_key("laptop").is_ok());
    assert_eq!(acting.list_api_keys(), Ok(vec![]));
    assert_eq!(acting.delete_api_key("0a1b2c3d"), Ok(()));
    assert_eq!(
        sent_frames(&sent),
        vec![
            json!({"method": "CreateApiKeyAs", "principal": "alice", "name": "laptop"}),
            json!({"method": "ListApiKeysAs", "principal": "alice"}),
            json!({"method": "DeleteApiKeyAs", "principal": "alice", "id": "0a1b2c3d"}),
        ]
    );
}

/// The create's reply is the key text, handed back as the key's `as_str`.
#[test]
fn gw2b_the_create_reply_is_the_key_text() {
    let (client, _) = client_on(input(&[json!({"ok": KEY_TEXT})]));
    let key = client.create_api_key("laptop").expect("a key");
    assert_eq!(key.as_str(), KEY_TEXT);
}

/// The key the create answers shows no secret through `Debug`, nor the
/// answer that carries it.
#[test]
fn gw2b_the_created_key_shows_no_secret_in_debug() {
    let (client, _) = client_on(input(&[json!({"ok": KEY_TEXT})]));
    let key = client.create_api_key("laptop").expect("a key");
    assert!(!format!("{key:?}").contains(KEY_SECRET), "{key:?}");
}

/// A create whose reply is no key text is refused, and the refusal's Debug
/// never holds the reply's body.
#[test]
fn gw2b_a_create_reply_that_is_no_key_text_is_refused_without_its_body() {
    for reply in [
        json!({"ok": {"secret": "pai_LEAK"}}),
        json!({"ok": ["pai_LEAK"]}),
        json!({"ok": "pai_LEAK not a key"}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let err = client.create_api_key("laptop").expect_err("not a key");
        assert!(!format!("{err:?}").contains("LEAK"), "{reply}: {err:?}");
    }
}

/// The list's reply decodes each row into its id, name, creation and creator.
#[test]
fn gw2b_the_list_reply_decodes_its_rows() {
    let (client, _) = client_on(input(&[json!({"ok": [key_row()]})]));
    assert_eq!(
        client.list_api_keys(),
        Ok(vec![crate::client::ApiKeyInfo {
            id: "0a1b2c3d".into(),
            name: "laptop".into(),
            created: 1_700_000_000,
            created_by: "alice".into(),
        }])
    );
}

/// A list reply that is no list of complete rows is refused, its body not in
/// the error's Debug.
#[test]
fn gw2b_a_list_reply_that_is_no_row_list_is_refused_without_its_body() {
    for reply in [
        json!({"ok": "LEAK not rows"}),
        json!({"ok": [{"id": "0a1b2c3d", "secret": "LEAK"}]}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let err = client.list_api_keys().expect_err("not rows");
        assert!(!format!("{err:?}").contains("LEAK"), "{reply}: {err:?}");
    }
}

/// A key verb the manager refuses is decoded as its `api-key-*` refusal.
#[test]
fn gw2b_a_refused_key_verb_is_decoded_as_its_refusal_key() {
    for key in ["api-key-unknown", "api-key-name-invalid"] {
        let refusal = Refusal {
            key,
            values: Vec::new(),
        };
        let reply = json!({"error": {
            "name": "org.privateai.Manager1.Error.Invalid",
            "message": refusal.encode(),
        }});
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        assert_eq!(
            client.delete_api_key("0a1b2c3d"),
            Err(crate::client::ClientError::Invalid(refusal)),
            "{key}"
        );
    }
}

/// A create or list frame that is no answer of its verb (no `ok`, or an error
/// with no name) is refused, and the refusal's Debug never holds its text.
#[test]
fn gw2b_a_key_frame_that_is_no_answer_is_refused_without_its_text() {
    for reply in [
        json!({"key": "pai_LEAK"}),
        json!({"error": {"message": "pai_LEAK"}}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let err = client.create_api_key("laptop").expect_err("no answer");
        assert!(!format!("{err:?}").contains("LEAK"), "{reply}: {err:?}");
    }
    for reply in [
        json!({"key": "LEAK"}),
        json!({"error": {"message": "LEAK"}}),
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let err = client.list_api_keys().expect_err("no answer");
        assert!(!format!("{err:?}").contains("LEAK"), "{reply}: {err:?}");
    }
}

// ── GW2b2: the gateway's configuration over the pipe client ─────────

/// The reply of `GatewayConfig`: one running instance with one model, one
/// stopped with none. Keys carry an id and a hash, nothing else.
fn config_reply() -> Value {
    json!({
        "revision": "r1",
        "keys": [{"id": "0a1b2c3d", "sha256": "ab".repeat(32)}],
        "options": {},
        "backends": [
            {
                "name": "llama.cpp-0a1b2c3d",
                "address": "127.0.0.1:8580",
                "state": "running",
                "group": null,
                "startable": false,
                "models": [{"name": "qwen", "profile": "20000001"}]
            },
            {
                "name": "llama.cpp-5e6f7a8b",
                "address": "127.0.0.1:8581",
                "state": "stopped",
                "group": null,
                "startable": false,
                "models": []
            }
        ],
        "keyless": false
    })
}

/// The request is the plain frame `{"method": "GatewayConfig"}`, and the
/// answer decodes to every field of the reply.
#[test]
fn gw2d_the_gateway_config_request_is_a_plain_frame_and_decodes_every_field() {
    let (client, sent) = client_on(input(&[json!({"ok": config_reply()})]));
    assert_eq!(
        client.gateway_config(),
        Ok(crate::client::GatewayConfig {
            revision: "r1".into(),
            keys: vec![crate::client::GatewayKey {
                id: "0a1b2c3d".into(),
                sha256: "ab".repeat(32),
            }],
            options: json!({}),
            backends: vec![
                crate::client::GatewayBackend {
                    engine_version: None,
                    name: "llama.cpp-0a1b2c3d".into(),
                    address: "127.0.0.1:8580".into(),
                    state: "running".into(),
                    group: None,
                    startable: false,
                    models: vec![crate::client::GatewayModel {
                        settings: None,
                        config: None,
                        name: "qwen".into(),
                        profile: "20000001".into(),
                        tags: Vec::new(),
                        usage: None,
                    }],
                },
                crate::client::GatewayBackend {
                    engine_version: None,
                    name: "llama.cpp-5e6f7a8b".into(),
                    address: "127.0.0.1:8581".into(),
                    state: "stopped".into(),
                    group: None,
                    startable: false,
                    models: vec![],
                },
            ],
            keyless: false,
        })
    );
    assert_eq!(sent_frames(&sent), vec![json!({"method": "GatewayConfig"})]);
}

/// The gateway's account refused by the manager is its refusal, decoded.
#[test]
fn gw2d_a_refused_gateway_config_is_decoded_as_its_refusal_key() {
    let reply = json!({"error": {
        "name": "org.privateai.Manager1.Error.NotAuthorized",
        "message": "NotAuthorized",
    }});
    let (client, _) = client_on(input(std::slice::from_ref(&reply)));
    assert_eq!(
        client.gateway_config(),
        Err(crate::client::ClientError::NotAuthorized)
    );
}

/// A reply that is no complete configuration is refused, its body never in
/// the error's Debug, and no empty configuration is answered for it.
#[test]
fn gw2d_a_gateway_config_reply_that_is_no_configuration_is_refused_without_its_body() {
    // The control: the whole reply decodes, so a refusal below is the reply's shape.
    let (control, _) = client_on(input(&[json!({"ok": config_reply()})]));
    assert!(
        control.gateway_config().is_ok(),
        "the control reply decodes"
    );
    let mut bad_keys = config_reply();
    bad_keys["keys"] = json!("LEAK");
    let mut key_without_hash = config_reply();
    key_without_hash["keys"] = json!([{"id": "0a1b2c3d", "LEAK": 1}]);
    let mut bad_startable = config_reply();
    bad_startable["backends"][0]["startable"] = json!("LEAK");
    let mut bad_model = config_reply();
    bad_model["backends"][0]["models"] = json!(["LEAK"]);
    for reply in [
        json!({"ok": null}),
        json!({"ok": {"revision": "LEAK"}}),
        json!({"key": "LEAK"}),
        bad_keys,
        key_without_hash,
        bad_startable,
        bad_model,
    ] {
        let (client, _) = client_on(input(std::slice::from_ref(&reply)));
        let err = client.gateway_config().expect_err("no configuration");
        assert!(!format!("{err:?}").contains("LEAK"), "{reply}: {err:?}");
    }
}

/// An answer past the bound keeps its first rows in id order, never a row after
/// a left-out one, and every key; an answer within the bound is unchanged.
#[test]
fn gw2d_an_answer_past_the_bound_keeps_its_first_rows_and_every_key() {
    use crate::client::{bound_gateway_answer, GATEWAY_ANSWER_MAX_BYTES};
    let keys: Vec<Value> = (0..64)
        .map(|i| json!({"id": format!("{i:08x}"), "sha256": "ab".repeat(32)}))
        .collect();
    let backends: Vec<Value> = (0..4000)
        .map(|i| {
            json!({
                "name": format!("llama.cpp-{i:08x}"),
                "address": "127.0.0.1:8580",
                "state": "running",
                "group": null,
                "startable": false,
                "models": [{"name": "a-model-with-a-long-display-name", "profile": "20000001"}]
            })
        })
        .collect();
    let answer = json!({"revision": "r1", "keys": keys, "options": {}, "backends": backends});
    let bounded = bound_gateway_answer(answer.clone(), GATEWAY_ANSWER_MAX_BYTES);
    assert!(
        bounded.to_string().len() <= GATEWAY_ANSWER_MAX_BYTES,
        "GW2b2: the answer is within 512 KiB: {} bytes",
        bounded.to_string().len()
    );
    assert_eq!(
        bounded["keys"], answer["keys"],
        "GW2b2: every key is kept, past the bound too"
    );
    let kept = bounded["backends"].as_array().expect("the rows");
    assert!(
        !kept.is_empty() && kept.len() < 4000,
        "GW2b2: some rows are left out, and some are kept: {}",
        kept.len()
    );
    assert_eq!(
        kept.as_slice(),
        &answer["backends"].as_array().expect("the rows")[..kept.len()],
        "GW2b2: the kept rows are the first ones, in id order"
    );
    let small = json!({"revision": "r1", "keys": [], "options": {}, "backends": []});
    assert_eq!(
        bound_gateway_answer(small.clone(), GATEWAY_ANSWER_MAX_BYTES),
        small,
        "GW2b2: an answer within the bound is unchanged"
    );
}

// ── NS2: the manager's node settings over the pipe client ───────────

/// The reply of `NodeSettings`, the shape of the bff's route.
fn node_settings_reply() -> Value {
    json!({
        "settings": {
            "web.listen": {"value": "0.0.0.0:23601", "effective": "0.0.0.0:23601", "reason": null},
            "gateway.listen": {"value": null, "effective": null, "reason": null},
            "node.engine-ports": {
                "value": "9-1",
                "effective": null,
                "reason": {"key": "engine-ports-invalid", "args": ["9-1"]}
            },
            "node.models-dir": {"value": null, "effective": "/var/lib/private-ai/models", "reason": null}
        },
        "gateway": {"installed": false, "enabled": false, "state": "inactive", "open": "no"},
        "gatewaySource": "manager"
    })
}

/// The request is the plain frame `{"method": "NodeSettings"}`; the four rows
/// decode in the design's order with their reasons, then the gateway unit.
#[test]
fn ns2_the_node_settings_request_is_a_plain_frame_and_decodes_every_field() {
    use crate::client::{GatewayUnit, NodeSettingRow, NodeSettingsReply, Reason};
    let (client, sent) = client_on(input(&[json!({"ok": node_settings_reply()})]));
    let row = |name: &str, value: Option<&str>, effective: Option<&str>, reason| NodeSettingRow {
        name: name.into(),
        value: value.map(str::to_string),
        effective: effective.map(str::to_string),
        reason,
        bind: None,
        port: None,
        legacy: None,
        revision: None,
        urls: Vec::new(),
    };
    assert_eq!(
        client.node_settings(),
        Ok(NodeSettingsReply {
            settings: vec![
                row(
                    "web.listen",
                    Some("0.0.0.0:23601"),
                    Some("0.0.0.0:23601"),
                    None
                ),
                row("gateway.listen", None, None, None),
                row(
                    "node.engine-ports",
                    Some("9-1"),
                    None,
                    Some(Reason {
                        key: "engine-ports-invalid".into(),
                        args: vec!["9-1".into()]
                    })
                ),
                row(
                    "node.models-dir",
                    None,
                    Some("/var/lib/private-ai/models"),
                    None
                ),
            ],
            gateway: GatewayUnit {
                open: "no".into(),
                installed: false,
                enabled: false,
                state: "inactive".into()
            },
            gateway_source: "manager".into(),
            gateway_row: None,
        })
    );
    assert_eq!(sent_frames(&sent), vec![json!({"method": "NodeSettings"})]);
}

/// NS4: the pipe client writes a setting as one frame, `key`, `value` and
/// `expected` beside the method, and reads the ok.
#[test]
fn ns4_the_pipe_client_sends_set_node_setting_as_one_frame() {
    let (client, sent) = client_on(input(&[json!({"ok": {"name": "gateway.listen"}})]));
    assert_eq!(
        client.set_node_setting("gateway.listen", "127.0.0.1:23605", "127.0.0.1:23600"),
        Ok(())
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({
            "method": "SetNodeSetting",
            "key": "gateway.listen",
            "value": "127.0.0.1:23605",
            "expected": "127.0.0.1:23600"
        })]
    );
}

/// NS4b: an acting client writes a setting as the `As` frame, the principal beside
/// the key, the value and the expected value.
#[test]
fn ns4b_the_acting_client_sends_set_node_setting_as_one_frame() {
    let (client, sent) = client_on(input(&[json!({"ok": null})]));
    assert_eq!(
        client.acting_for("alice").set_node_setting(
            "gateway.listen",
            "127.0.0.1:23605",
            "127.0.0.1:23600"
        ),
        Ok(())
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({
            "method": "SetNodeSettingAs",
            "principal": "alice",
            "key": "gateway.listen",
            "value": "127.0.0.1:23605",
            "expected": "127.0.0.1:23600"
        })]
    );
}

/// A reply that is no settings document is an error, never a default.
#[test]
fn ns2_a_node_settings_reply_with_no_gateway_is_an_error() {
    let mut reply = node_settings_reply();
    reply.as_object_mut().expect("object").remove("gateway");
    let (client, _sent) = client_on(input(&[json!({"ok": reply})]));
    assert!(client.node_settings().is_err());
}

// ── M7: no memory fields on the node info ────────────────────────────

/// M7 pins the absence of the memory fields: the manager's answer has no
/// `memory`, `memory_reason` or `memory_read_at` (the node's live memory is
/// the observer's), and the client must read the answer without them. Their
/// absence is the manager's shape, not a refusal.
#[test]
fn m7_a_node_answer_with_no_memory_fields_is_read() {
    let (client, _) = client_on(input(&[json!({"ok": {
        "os": {"name": null, "version": null, "kernel": null},
        "vulkan": "ok",
        "gpus": [{"pci": "0000:03:00.0", "vendor": "1002", "name": null,
                  "driver": "amdgpu", "version": null, "vulkan": null}],
    }})]));
    let info = client.node_info().expect("the node's info, no memory keys");
    assert_eq!(info.gpus.len(), 1);
    assert_eq!(info.gpus[0].driver.as_deref(), Some("amdgpu"));
}

// ── NS7b: the gateway switch over the pipe ─────────────────────────

/// NS7b: `set_gateway_enabled` is one plain frame, `on` beside the method, and the
/// manager's `ok` is the success.
#[test]
fn ns7b_the_pipe_client_sends_set_gateway_enabled_as_one_frame() {
    let (client, sent) = client_on(input(&[json!({"ok": null})]));
    assert_eq!(client.set_gateway_enabled(true), Ok(()));
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "SetGatewayEnabled", "on": true})]
    );
}

/// NS7b: an acting client switches the gateway as the `As` frame, the principal
/// beside `on`.
#[test]
fn ns7b_the_acting_client_sends_set_gateway_enabled_as_one_frame() {
    let (client, sent) = client_on(input(&[json!({"ok": null})]));
    assert_eq!(
        client.acting_for("alice").set_gateway_enabled(false),
        Ok(())
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "SetGatewayEnabledAs", "principal": "alice", "on": false})]
    );
}

/// NS7b: a refused switch (the gate's `NotAuthorized`) is the client's error, not
/// a success.
#[test]
fn ns7b_a_refused_gateway_switch_is_not_authorized() {
    let (client, _) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
    assert_eq!(
        client.set_gateway_enabled(true),
        Err(ClientError::NotAuthorized)
    );
}

// ── BLs4: InstanceFailure over the pipe client ─────────────────────────

/// BLs4: `instance_failure` is one plain frame naming the instance, and the manager's
/// `null` is no reason (`Ok(None)`, not an error).
#[test]
fn bls4_the_pipe_client_asks_the_failure_as_one_plain_frame() {
    let (client, sent) = client_on(input(&[json!({"ok": null})]));
    assert_eq!(client.instance_failure("1a2b3c4d"), Ok(None));
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "InstanceFailure", "id": "1a2b3c4d"})]
    );
}

/// BLs4: an acting client asks the failure as the `As` frame, the principal beside `id`.
#[test]
fn bls4_the_acting_client_asks_the_failure_as_the_as_frame() {
    let (client, sent) = client_on(input(&[json!({"ok": null})]));
    assert_eq!(
        client.acting_for("alice").instance_failure("1a2b3c4d"),
        Ok(None)
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "InstanceFailureAs", "principal": "alice", "id": "1a2b3c4d"})]
    );
}

/// BLs4: a reason whose arguments hold a non-string is a shape the client refuses,
/// never a reason with that argument dropped.
#[test]
fn bls4_a_reason_with_a_non_string_argument_is_other() {
    let (client, _) = client_on(input(&[
        json!({"ok": {"key": "instance-failed-line", "args": ["bind", 5]}}),
    ]));
    assert!(
        matches!(
            client.instance_failure("1a2b3c4d"),
            Err(ClientError::Other(_))
        ),
        "BLs4: a non-string argument is refused"
    );
}

/// BLs4: a row of an older manager that still carries `failure` is read as no
/// reason: the reason travels only through `InstanceFailure`.
#[test]
fn bls4_a_row_that_carries_a_failure_reads_no_failure() {
    let (client, _) = client_on(input(&[json!({"ok": [{
        "id": "default", "engine": "llama.cpp", "server_profile": "big", "port": 8080,
        "profile_tags": [], "instance_tags": [],
        "failure": {"key": "instance-failed-line", "args": ["bind: address already in use"]},
    }]})]));
    let rows = client.instances().expect("the list");
    assert_eq!(
        rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
        vec!["default"],
        "BLs4: the row is read as it is, its failure key ignored"
    );
}

/// BLs4: a refused read is the client's error, never a silent "no reason".
#[test]
fn bls4_a_refused_failure_read_is_an_error_not_no_reason() {
    let (client, _) = client_on(input(&[error_reply("NotAuthorized", "NotAuthorized")]));
    assert_eq!(
        client.instance_failure("1a2b3c4d"),
        Err(ClientError::NotAuthorized)
    );
}

// ── BL2: NodeInterfaces over the pipe client ───────────────────────────

/// BL2 b: `NodeInterfaces` is the plain frame `{"method": "NodeInterfaces"}`,
/// and its reply, a list of interfaces with `name`, `up`, `loopback` and
/// `addresses` (each `ip` and `scope`), decodes into the same values.
#[test]
fn bl2_the_node_interfaces_request_is_a_plain_frame_and_decodes_every_field() {
    use crate::bind::{NodeAddress, NodeInterface, Scope};
    let reply = json!([
        {
            "name": "lo",
            "up": true,
            "loopback": true,
            "addresses": [
                {"ip": "127.0.0.1", "scope": "loopback"},
                {"ip": "::1", "scope": "loopback"}
            ]
        },
        {
            "name": "enp20s0",
            "up": false,
            "loopback": false,
            "addresses": []
        }
    ]);
    let (client, sent) = client_on(input(&[json!({"ok": reply})]));
    assert_eq!(
        client.node_interfaces(),
        Ok(vec![
            NodeInterface {
                name: "lo".into(),
                up: true,
                loopback: true,
                addresses: vec![
                    NodeAddress {
                        ip: "127.0.0.1".parse().expect("ip"),
                        scope: Scope::Loopback,
                    },
                    NodeAddress {
                        ip: "::1".parse().expect("ip"),
                        scope: Scope::Loopback,
                    },
                ],
            },
            NodeInterface {
                name: "enp20s0".into(),
                up: false,
                loopback: false,
                addresses: vec![],
            },
        ])
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "NodeInterfaces"})]
    );
}

// ── BL3b: SetInstanceBind and the row's bind fields ───────────────────────

/// BL3b: `set_instance_bind` sends `SetInstanceBind` with the choice, the port
/// as text, the dynamic flag and the revision, and reads the affected answer.
#[test]
fn bl3b_set_instance_bind_sends_its_request_and_reads_the_affected_answer() {
    let (client, sent) = client_on(input(&[
        json!({"ok": {"running": ["lab"], "notConverged": []}}),
    ]));
    let answer = client.set_instance_bind("lab", "localhost, eno1", "23630", false, "REV");
    assert_eq!(
        answer.expect("the verb answers").running,
        vec!["lab".to_string()],
        "BL3b: the affected answer is read as the other writes read it"
    );
    assert_eq!(
        sent_frames(&sent),
        vec![json!({
            "method": "SetInstanceBind",
            "instance": "lab",
            "bind": "localhost, eno1",
            "port": "23630",
            "dynamic": false,
            "revision": "REV",
        })],
        "BL3b: one frame, the choice and the flag carried as the manager reads them"
    );
}

/// BL3b: a row carries `bind` (the choice, `""` when unset) and `dynamicPort`
/// (the flag, false when unset); a row with neither key reads empty and false.
#[test]
fn bl3b_an_instances_row_carries_its_bind_and_dynamic_port() {
    let (client, _) = client_on(input(&[json!({"ok": [
        {"id": "lab", "engine": "llama.cpp", "server_profile": "big", "port": 23630,
         "profile_tags": [], "instance_tags": [], "bind": "localhost, eno1", "dynamicPort": true},
        {"id": "solo", "engine": "llama.cpp", "server_profile": "big", "port": 8080,
         "profile_tags": [], "instance_tags": []},
    ]})]));
    let rows = client.instances().expect("the list");
    assert_eq!(
        (rows[0].bind.as_str(), rows[0].dynamic_port),
        ("localhost, eno1", true),
        "BL3b: the row's bind and dynamicPort are read"
    );
    assert_eq!(
        (rows[1].bind.as_str(), rows[1].dynamic_port),
        ("", false),
        "BL3b: a row with no bind fields reads as no choice and no dynamic port"
    );
}

/// BL5u: a row carries `urls`, the list its choice gives on its port, read back
/// in the order the manager wrote it.
#[test]
fn bl5u_an_instances_row_carries_its_urls() {
    let (client, _) = client_on(input(&[json!({"ok": [
        {"id": "lab", "engine": "llama.cpp", "server_profile": "big", "port": 23630,
         "profile_tags": [], "instance_tags": [], "bind": "localhost, eno1", "dynamicPort": true,
         "urls": ["http://127.0.0.1:23630/", "http://192.168.1.5:23630/"]},
    ]})]));
    let rows = client.instances().expect("the list");
    assert_eq!(
        rows[0].urls,
        vec![
            "http://127.0.0.1:23630/".to_string(),
            "http://192.168.1.5:23630/".to_string(),
        ],
        "bl5u: the row's urls are read in order"
    );
}

/// BL5u: a row with no `urls` key reads as no urls (an older manager's row).
#[test]
fn bl5u_an_instances_row_without_urls_reads_as_none() {
    let (client, _) = client_on(input(&[json!({"ok": [
        {"id": "solo", "engine": "llama.cpp", "server_profile": "big", "port": 8080,
         "profile_tags": [], "instance_tags": []},
    ]})]));
    let rows = client.instances().expect("the list");
    assert!(
        rows[0].urls.is_empty(),
        "bl5u: a row with no urls key, got {:?}",
        rows[0].urls
    );
}

// ── BLS5D (brief 67 Part D, BLs5d): the pipe client reads the run beside the reason ──

/// 67 SD.1: the pipe client reads the run from the reply's `run` member.
#[test]
fn sd1_the_pipe_client_reads_the_run_beside_the_reason() {
    let (client, _) = client_on(input(&[json!({"ok": {
        "key": "instance-failed-line",
        "args": ["bind: address already in use"],
        "run": "run-1"
    }})]));
    assert_eq!(
        client.instance_failure_read("1a2b3c4d"),
        Ok(Some(crate::unit_failure::FailureRead {
            reason: crate::unit_failure::FailureReason::Line("bind: address already in use".into()),
            run: Some("run-1".into()),
        })),
        "67 SD.1: the run of the reply"
    );
}

/// 67 SD.1: a reply with no `run` member is a reason with no run, never an empty run.
#[test]
fn sd1_the_pipe_client_reads_no_run_when_the_reply_has_none() {
    let (client, _) = client_on(input(&[json!({"ok": {
        "key": "instance-failed-line",
        "args": ["bind: address already in use"]
    }})]));
    assert_eq!(
        client.instance_failure_read("1a2b3c4d"),
        Ok(Some(crate::unit_failure::FailureRead {
            reason: crate::unit_failure::FailureReason::Line("bind: address already in use".into()),
            run: None,
        })),
        "67 SD.1: no run member, no run"
    );
}

/// GQ2c: a pipe reply carrying `settings.gateway` decodes into the row.
#[test]
fn gq2c_the_pipe_reply_carries_the_gateway_row() {
    let mut reply = node_settings_reply();
    reply["settings"]["gateway"] = json!({
        "inFlight": {"value": "16", "effective": 16},
        "queueLength": {"value": null, "effective": 256},
        "queueWait": {"value": null, "effective": 30},
        "bodySize": {"value": "64", "effective": 64},
        "revision": "abc123",
        "reason": null,
    });
    let (client, _sent) = client_on(input(&[json!({"ok": reply})]));
    let row = client
        .node_settings()
        .expect("GQ2c: decodes")
        .gateway_row
        .expect("GQ2c: the row");
    assert_eq!(row.in_flight.value.as_deref(), Some("16"));
    assert_eq!(row.queue_length.value, None);
    assert_eq!(row.queue_length.effective, 256);
    assert_eq!(row.body_size.effective, 64);
    assert_eq!(row.revision, "abc123");
    assert_eq!(row.reason, None);
}

/// GQ2c: an older peer's reply without the row decodes as none.
#[test]
fn gq2c_an_older_pipe_reply_without_the_row_decodes_as_none() {
    let (client, _sent) = client_on(input(&[json!({"ok": node_settings_reply()})]));
    let reply = client.node_settings().expect("GQ2c: decodes");
    assert_eq!(reply.gateway_row, None);
}

/// SD107: a `Downloads` row without the `shadow_name` key (an older manager) and one with it
/// `null` read no Shadow name; a string reads as the name.
#[test]
fn sd107_a_downloads_row_reads_the_shadow_name_missing_or_null_as_none() {
    let row = |extra: Value| {
        let mut row = json!({
            "job": "dl1", "state": "done", "name": "n", "repo": "r/x", "done": 1, "total": 1,
            "profile": "9c0a11e2", "error": null, "engine": "strata", "phase": null,
            "shadow": "ip/9c0a11e2", "source": null
        });
        if let (Some(obj), Some(more)) = (row.as_object_mut(), extra.as_object()) {
            obj.extend(more.clone());
        }
        row
    };
    let read = |row: Value| downloads_of(json!([row])).expect("the row reads").remove(0);
    assert_eq!(read(row(json!({}))).shadow_name, None, "the key missing");
    assert_eq!(
        read(row(json!({"shadow_name": null}))).shadow_name,
        None,
        "the key null"
    );
    assert_eq!(
        read(row(json!({"shadow_name": "Qwen 27B"})))
            .shadow_name
            .as_deref(),
        Some("Qwen 27B"),
        "the key a string"
    );
}

// ── GW7a1: the gateway's `EngineSync` over the pipe client ──────────

/// The report travels as its JSON text in `report`, and the answer's object is
/// handed back as JSON text.
#[test]
fn gw7a1_engine_sync_sends_the_report_as_text_and_answers_the_reply_as_text() {
    let answer = json!({"epoch": 3, "closed": ["llama.cpp-0a1b2c3d"], "verdicts": []});
    let (client, sent) = client_on(input(&[json!({"ok": answer.clone()})]));
    let report = json!({"session": "g", "epoch": 0, "wanted": [], "in_flight": {}}).to_string();
    let text = client.engine_sync(&report).expect("an answer");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), answer);
    assert_eq!(
        sent_frames(&sent),
        vec![json!({"method": "EngineSync", "report": report})]
    );
}

/// SH1: a model's configuration id is read from the reply and written back into it.
#[test]
fn sh1_a_models_config_id_is_decoded_and_encoded() {
    let mut reply = config_reply();
    reply["backends"][0]["models"][0]["config"] = json!("d4e5f6a7");
    let cfg = crate::client::gateway_config_of(&reply).expect("a configuration");
    assert_eq!(
        cfg.backends[0].models[0].config.as_deref(),
        Some("d4e5f6a7"),
        "decoded"
    );
    let again = crate::client::gateway_config_of(&crate::client::gateway_config_json(&cfg));
    assert_eq!(again, Some(cfg), "encoded");
}

/// SH1: an earlier manager says no `config`: the answer still parses, with none.
#[test]
fn sh1_an_answer_without_config_still_parses() {
    let cfg = crate::client::gateway_config_of(&config_reply()).expect("a configuration");
    assert_eq!(cfg.backends[0].models[0].config, None);
}

/// SH1: a `config` that is no text is no answer, as `use` is.
#[test]
fn sh1_a_config_that_is_no_text_is_no_answer() {
    let mut reply = config_reply();
    reply["backends"][0]["models"][0]["config"] = json!(5);
    assert_eq!(crate::client::gateway_config_of(&reply), None);
}
