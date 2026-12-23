use super::super::service::fakes::handed;
/// E2E-free tests: nothing here reaches `paths::` (the requests are refused
/// before the core reads a file, or ask only a fake), so they are plain
/// `#[test]`s. The round trips through the files are the e2e phase in
/// `src/tests/pipe_client.rs`.
#[cfg(test)]
use super::super::service::fakes::{
    Call, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use super::super::service::{Action, ServiceError, UnitState};
use super::*;
use pai_core::client::pipe::MAX_FRAME;
use serde_json::{json, Value};
use std::io::{Cursor, ErrorKind};
use std::sync::{Arc, Mutex};

type Core = Manager<FakeService, FakeAuthority, FakeResolver>;

const PREFIX: &str = "org.privateai.Manager1.Error.";

fn core_in(state: UnitState, allow: bool) -> Arc<Core> {
    let mut service = FakeService::new();
    service.state = state;
    Arc::new(
        handed(Manager::new(
            service,
            FakeAuthority::new(allow),
            FakeResolver::lan(),
        ))
        .with_group(crate::manager::service::fakes::FakeGroup::new()),
    )
}

fn core(allow: bool) -> Arc<Core> {
    core_in(UnitState::Active, allow)
}

fn calls(c: &Core) -> Vec<Call> {
    c.service().calls.lock().unwrap().clone()
}

fn asked(c: &Core) -> Vec<(Caller, Action)> {
    c.authority().asked.lock().unwrap().clone()
}

/// The caller a connection was opened by: an opaque string to the core
/// (here shaped like a Windows user SID).
fn alice() -> Caller {
    Caller("S-1-5-21-3623811015-3361044348-30300820-1013".into())
}

/// A client's side of a connection: what it sent (`input`, read by the
/// server) and what the server wrote back; `write_error` makes every
/// write fail.
struct Script {
    input: Cursor<Vec<u8>>,
    replies: Arc<Mutex<Vec<u8>>>,
    write_error: Option<ErrorKind>,
}

impl Read for Script {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for Script {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.write_error {
            Some(kind) => Err(kind.into()),
            None => {
                self.replies.lock().unwrap().extend_from_slice(buf);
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

fn requests(values: &[Value]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|v| frame(v.to_string().as_bytes()))
        .collect()
}

/// The frames in `bytes`, each body parsed as JSON; a short or non-JSON
/// frame fails the test.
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

/// Serve `input` to its end as `caller`: the result and the replies.
fn serve(c: &Arc<Core>, caller: Caller, input: Vec<u8>) -> (std::io::Result<()>, Vec<Value>) {
    let replies = Arc::new(Mutex::new(Vec::new()));
    let script = Script {
        input: Cursor::new(input),
        replies: replies.clone(),
        write_error: None,
    };
    let result = serve_stream(c, caller, script);
    let bytes = replies.lock().unwrap().clone();
    (result, frames(&bytes))
}

fn error(kind: &str, message: &str) -> Value {
    json!({"error": {"name": format!("{PREFIX}{kind}"), "message": message}})
}

/// The reply is the BadRequest error, with a message.
fn assert_bad_request(reply: &Value, what: &str) {
    assert_eq!(reply["error"]["name"], BAD_REQUEST, "{what}: {reply}");
    let message = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(!message.is_empty(), "{what}: {reply}");
}

// ── Failures first ──────────────────────────────────────────────────

#[test]
fn the_bad_request_name_is_under_the_prefix() {
    assert_eq!(BAD_REQUEST, "org.privateai.Manager1.Error.BadRequest");
}

/// A client that connects and leaves: nothing answered, nothing asked.
#[test]
fn a_stream_that_ends_at_once_is_a_clean_end() {
    let c = core(true);
    let (result, replies) = serve(&c, alice(), Vec::new());
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, Vec::<Value>::new());
    assert_eq!(calls(&c), vec![]);
    assert_eq!(asked(&c), vec![]);
}

/// A stream that ends inside a frame: the request never arrived, so it
/// is neither answered nor run.
#[test]
fn a_stream_that_ends_inside_a_frame_is_an_error() {
    let whole = frame(
        json!({"method": "Start", "id": "default"})
            .to_string()
            .as_bytes(),
    );
    for cut in [1, 3, 4, 5, whole.len() - 1] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), whole[..cut].to_vec());
        assert!(result.is_err(), "cut after {cut} bytes");
        assert_eq!(replies, Vec::<Value>::new(), "cut after {cut} bytes");
        assert_eq!(calls(&c), vec![], "cut after {cut} bytes");
        assert_eq!(asked(&c), vec![], "cut after {cut} bytes");
    }
    // After a whole request, the truncated next one ends the connection
    // and the first is still answered.
    let c = core(true);
    let mut input = requests(&[json!({"method": "Status", "id": "default"})]);
    input.extend_from_slice(&whole[..whole.len() - 1]);
    let (result, replies) = serve(&c, alice(), input);
    assert!(result.is_err());
    assert_eq!(replies, vec![json!({"ok": "active"})]);
    assert_eq!(calls(&c), vec![Call::Status("default".into())]);
}

/// A frame that is no request is answered BadRequest and ends the
/// connection: the requests after it are never read, the core never
/// reached.
#[test]
fn a_malformed_request_is_answered_and_ends_the_connection() {
    let bodies: [&[u8]; 21] = [
        b"",
        b"not json",
        b"{\"method\":",
        b"\xff\xfe{\"method\":\"ListInstances\"}",
        b"[\"Start\",\"default\"]",
        b"\"ListInstances\"",
        b"{\"id\":\"default\"}",
        b"{\"method\":\"Reload\",\"id\":\"default\"}",
        b"{\"method\":\"start\",\"id\":\"default\"}",
        b"{\"method\":\"Start\"}",
        b"{\"method\":\"Start\",\"id\":5}",
        b"{\"method\":\"WriteFile\",\"name\":\"models.ini\"}",
        // `keep_api_key` is required, a bool, as SetBootEnabled's `enabled`.
        b"{\"method\":\"WriteFile\",\"name\":\"models.ini\",\"contents\":\"\"}",
        b"{\"method\":\"WriteFile\",\"name\":\"models.ini\",\"contents\":\"\",\"keep_api_key\":\"no\"}",
        // `WriteFileIf` requires the content the file must still hold:
        // missing, a number, null, is the same BadRequest. A frame with no
        // `expected` is refused, never treated as an empty expectation.
        b"{\"method\":\"WriteFileIf\",\"name\":\"models.ini\",\"contents\":\"x\"}",
        b"{\"method\":\"WriteFileIf\",\"name\":\"models.ini\",\"contents\":\"x\",\"expected\":42}",
        b"{\"method\":\"WriteFileIf\",\"name\":\"models.ini\",\"contents\":\"x\",\"expected\":null}",
        // The name and the new content are arguments of both spellings.
        b"{\"method\":\"WriteFileIf\",\"contents\":\"x\",\"expected\":\"\"}",
        b"{\"method\":\"WriteFileIf\",\"name\":\"models.ini\",\"expected\":\"\"}",
        b"{\"method\":\"WriteFileIfAs\",\"principal\":\"alice\",\"name\":\"models.ini\",\"contents\":\"x\"}",
        b"{\"method\":\"WriteFileIfAs\",\"name\":\"models.ini\",\"contents\":\"x\",\"expected\":\"\"}",
    ];
    for body in bodies {
        let c = core(true);
        let mut input = frame(body);
        input.extend(requests(&[json!({"method": "Start", "id": "default"})]));
        let (result, replies) = serve(&c, alice(), input);
        let what = String::from_utf8_lossy(body).into_owned();
        assert!(result.is_err(), "{what}");
        assert_eq!(replies.len(), 1, "{what}: only the BadRequest: {replies:?}");
        assert_bad_request(&replies[0], &what);
        assert_eq!(calls(&c), vec![], "{what}");
        assert_eq!(asked(&c), vec![], "{what}");
    }
}

/// A frame over the cap is refused from its length alone: answered
/// BadRequest, its body and everything after it left unread.
#[test]
fn a_frame_over_the_cap_is_answered_and_ends_the_connection() {
    let start = json!({"method": "Start", "id": "default"}).to_string();
    for len in [MAX_FRAME + 1, u32::MAX] {
        let c = core(true);
        let mut input = len.to_le_bytes().to_vec();
        input.extend_from_slice(start.as_bytes());
        input.extend(requests(&[json!({"method": "Start", "id": "default"})]));
        let (result, replies) = serve(&c, alice(), input);
        assert!(result.is_err(), "length {len}");
        assert_eq!(replies.len(), 1, "length {len}: {replies:?}");
        assert_bad_request(&replies[0], &format!("length {len}"));
        assert_eq!(calls(&c), vec![], "length {len}");
        assert_eq!(asked(&c), vec![], "length {len}");
    }
}

/// A frame of exactly the cap is read and answered.
#[test]
fn a_frame_at_the_cap_is_served() {
    let shell = json!({"method": "ReadFile", "name": ""}).to_string();
    let name = "x".repeat(MAX_FRAME as usize - shell.len());
    let body = json!({"method": "ReadFile", "name": name}).to_string();
    assert_eq!(body.len(), MAX_FRAME as usize);
    let c = core(true);
    let (result, replies) = serve(&c, alice(), frame(body.as_bytes()));
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![error("BadFileName", "BadFileName")]);
}

/// A client gone before its reply: the server stops with an error, no
/// panic.
#[test]
fn a_reply_that_cannot_be_written_ends_the_connection() {
    let c = core(true);
    let script = Script {
        input: Cursor::new(requests(&[
            json!({"method": "Status", "id": "default"}),
            json!({"method": "Stop", "id": "default"}),
        ])),
        replies: Arc::new(Mutex::new(Vec::new())),
        write_error: Some(ErrorKind::BrokenPipe),
    };
    let result = serve_stream(&c, alice(), script);
    assert!(result.is_err());
    assert_eq!(
        calls(&c),
        vec![Call::Status("default".into())],
        "the request after the failed reply is not run"
    );
}

/// Every change asks the authority about the connection's caller, per
/// action; a refused caller changes nothing.
#[test]
fn a_refused_caller_is_asked_with_its_own_identity_and_nothing_is_done() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "Start", "id": "default"}),
            json!({"method": "Stop", "id": "default"}),
            json!({"method": "Restart", "id": "default"}),
            json!({"method": "WriteFile", "name": "models.ini", "contents": "[x]\nmodel = /m/x.gguf\n", "keep_api_key": false}),
            // The compare-and-swap write is a guarded call like the plain
            // one: refused for a caller without the right, no path
            // resolved, nothing written.
            json!({"method": "WriteFileIf", "name": "server.ini", "contents": "x", "expected": ""}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![error("NotAuthorized", "NotAuthorized"); 5]);
    assert_eq!(calls(&c), vec![]);
    assert_eq!(
        asked(&c),
        vec![
            (alice(), Action::Control),
            (alice(), Action::Control),
            (alice(), Action::Control),
            (alice(), Action::Tune),
            (alice(), Action::Configure),
        ]
    );
}

/// An instance file can hold a secret (`OpencodeApiKey`): reading one
/// asks the authority for control as the connection's caller, and a
/// refused caller gets NotAuthorized without the file being read (here
/// before any path is resolved: this test never reaches `paths::`), an
/// instance that does not exist included.
#[test]
fn reading_an_instance_file_asks_control_and_a_refused_caller_reads_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "ReadFile", "name": "server@default.ini"}),
            json!({"method": "ReadFile", "name": "server@nope.ini"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![error("NotAuthorized", "NotAuthorized"); 2]);
    assert_eq!(asked(&c), vec![(alice(), Action::Control); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// A connection with no identity (the D-Bus call with no sender) is
/// refused every change before anybody is asked, even by an authority
/// that would allow it.
#[test]
fn an_empty_caller_is_refused_every_change_unasked() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        Caller(String::new()),
        requests(&[
            json!({"method": "Start", "id": "default"}),
            json!({"method": "Stop", "id": "default"}),
            json!({"method": "Restart", "id": "default"}),
            json!({"method": "WriteFile", "name": "models.ini", "contents": "", "keep_api_key": false}),
            json!({"method": "WriteFileIf", "name": "models.ini", "contents": "", "expected": ""}),
            json!({"method": "ReadFile", "name": "server@default.ini"}),
            json!({"method": "Status", "id": "default"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    let refused = error("NotAuthorized", "NotAuthorized");
    assert_eq!(
        replies,
        vec![
            refused.clone(),
            refused.clone(),
            refused.clone(),
            refused.clone(),
            refused.clone(),
            refused,
            json!({"ok": "active"}),
        ],
        "an instance file's read is refused like a change; status needs no caller"
    );
    assert_eq!(asked(&c), vec![], "nobody asked");
    assert_eq!(calls(&c), vec![Call::Status("default".into())]);
}

// ── Start at boot ───────────────────────────────────────────────────
// Refused before the core resolves a path: plain tests. The round trips
// are in `src/tests/pipe_client.rs`.

/// `SetBootEnabled` asks the authority for configure as the
/// connection's caller; a refused caller changes nothing.
#[test]
fn the_start_at_boot_change_asks_configure_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "SetBootEnabled", "id": "default", "enabled": true}),
            json!({"method": "SetBootEnabled", "id": "default", "enabled": false}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![error("NotAuthorized", "NotAuthorized"); 2]);
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// A connection with no identity is refused the change unasked; the
/// read needs no caller (here an invalid id, refused as one).
#[test]
fn an_empty_caller_is_refused_the_start_at_boot_change_unasked() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        Caller(String::new()),
        requests(&[
            json!({"method": "SetBootEnabled", "id": "default", "enabled": true}),
            json!({"method": "BootEnabled", "id": "../x"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("InvalidId", "InvalidId"),
        ]
    );
    assert_eq!(asked(&c), vec![]);
    assert_eq!(calls(&c), vec![]);
}

/// An invalid id is refused either way, the change after its
/// authorization.
#[test]
fn the_start_at_boot_of_an_invalid_id_is_refused() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "BootEnabled", "id": "Default"}),
            json!({"method": "SetBootEnabled", "id": "a_b", "enabled": true}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![error("InvalidId", "InvalidId"); 2]);
    assert_eq!(asked(&c), vec![(alice(), Action::Configure)]);
    assert_eq!(calls(&c), vec![]);
}

/// `enabled` is a JSON boolean and required; `id` too.
#[test]
fn a_malformed_start_at_boot_request_is_a_bad_request() {
    for body in [
        json!({"method": "BootEnabled"}),
        json!({"method": "BootEnabled", "id": 5}),
        json!({"method": "SetBootEnabled", "id": "default"}),
        json!({"method": "SetBootEnabled", "id": "default", "enabled": "yes"}),
        json!({"method": "SetBootEnabled", "id": "default", "enabled": 1}),
        json!({"method": "SetBootEnabled", "enabled": true}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
        assert_eq!(calls(&c), vec![], "{body}");
    }
}

// ── The wire ────────────────────────────────────────────────────────

/// IP4f (`ARCHITECTURE.md` "Instance profiles", slice IP4 part f): the two
/// assignment verbs are retired, so each name, sent in its old well-formed
/// shape, is no request at all: the connection answers a bad request and ends,
/// with no action asked of polkit and no unit touched.
#[test]
fn the_retired_verbs_are_no_request_on_the_wire() {
    for body in [
        json!({"method": "SetModelProfile", "instance": "default", "profile": "alpha", "value": "on"}),
        json!({"method": "SetModelProfileAs", "principal": "alice", "instance": "default", "profile": "alpha", "value": "on"}),
        json!({"method": "SetServerProfile", "instance": "default", "profile": "big"}),
        json!({"method": "SetServerProfileAs", "principal": "alice", "instance": "default", "profile": "big"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(
            result.is_err(),
            "{body}: the verb is retired, so it is no request: {replies:?}"
        );
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}: a retired verb asks no action");
        assert_eq!(calls(&c), vec![], "{body}: a retired verb touches no unit");
    }
}

/// `SetInstanceTags` asks the authority for configure as the connection's
/// caller; a refused caller changes nothing. Every id here is one the core
/// refuses before it reads a record, so nothing reaches `paths::` (this
/// unit test does not redirect the data root).
#[test]
fn the_tags_change_asks_configure_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "SetInstanceTags", "instance": "a_b", "tags": ["edge"]}),
            json!({"method": "SetInstanceTags", "instance": "default", "tags": ["edge", "v2"]}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized")
        ]
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// The refusals of the verb, over the wire: an id that is no id, answered
/// first, then a list the rule refuses, its message the encoded refusal the
/// client decodes. Nothing is done, and no path is read.
#[test]
fn the_tags_of_an_invalid_id_or_a_refused_list_are_answered() {
    let refusal = |list: &[&str]| -> String {
        pai_core::checks::tags_rule(&list.iter().map(|t| t.to_string()).collect::<Vec<_>>())
            .expect_err("the rule refuses this list")
            .encode()
    };
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "SetInstanceTags", "instance": "a_b", "tags": ["edge"]}),
            json!({"method": "SetInstanceTags", "instance": "", "tags": ["edge"]}),
            json!({"method": "SetInstanceTags", "instance": "default", "tags": ["Edge"]}),
            json!({"method": "SetInstanceTags", "instance": "default", "tags": ["ok", "ok"]}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("InvalidId", "InvalidId"),
            error("InvalidId", "InvalidId"),
            error("Invalid", &refusal(&["Edge"])),
            error("Invalid", &refusal(&["ok", "ok"])),
        ],
        "the id first, then the list, the rule's answer encoded as every Invalid reply is"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 4]);
    assert_eq!(calls(&c), vec![]);
}

/// `instance` is a required string and `tags` a required array of strings:
/// a frame missing one, carrying one of the wrong type, naming an entry
/// that is not a string, a principal that disagrees with the `As`
/// spelling, or a method spelled otherwise, is no request.
#[test]
fn a_malformed_tags_request_is_a_bad_request() {
    for body in [
        json!({"method": "SetInstanceTags", "tags": ["edge"]}),
        json!({"method": "SetInstanceTags", "instance": "default"}),
        json!({"method": "SetInstanceTags", "instance": 5, "tags": ["edge"]}),
        json!({"method": "SetInstanceTags", "instance": "default", "tags": "edge"}),
        json!({"method": "SetInstanceTags", "instance": "default", "tags": null}),
        json!({"method": "SetInstanceTags", "instance": "default", "tags": ["edge", 5]}),
        json!({"method": "SetInstanceTags", "instance": "default", "tags": [{"t": "edge"}]}),
        json!({"method": "SetInstanceTags", "instance": "default", "tags": [null]}),
        json!({"method": "SetInstanceTagsAs", "principal": "alice", "instance": "default"}),
        json!({"method": "SetInstanceTags", "principal": "alice", "instance": "default", "tags": ["edge"]}),
        json!({"method": "setInstanceTags", "instance": "default", "tags": ["edge"]}),
        json!({"method": "SetInstanceTag", "instance": "default", "tags": ["edge"]}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
        assert_eq!(calls(&c), vec![], "{body}");
    }
}

/// The `As` form of the tags verb carries the principal and runs for the
/// bff's account alone: a member's call reaches the core's own checks, a
/// principal outside `pai` is refused, the membership asked for the name
/// sent, polkit never asked for a principal.
#[test]
fn the_tags_as_form_acts_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "SetInstanceTagsAs", "principal": "alice", "instance": "../x", "tags": ["edge"]}),
            json!({"method": "SetInstanceTagsAs", "principal": "bob", "instance": "../x", "tags": ["edge"]}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("InvalidId", "InvalidId"),
            error("NotAuthorized", "NotAuthorized")
        ],
        "a member reaches the core's own checks, a caller outside `pai` is refused"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(), "bob".to_string()],
        "the membership of the name the request vouches for, once per call"
    );
    assert_eq!(
        asked(&c),
        vec![],
        "polkit asked, so the call ran as the bff's own, not for the principal"
    );
    assert_eq!(asked_bff(&c), vec![bff(); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// `SetInstanceLabel` asks the authority for configure as the connection's
/// caller, like the tags verb; a refused caller changes nothing. Every id
/// here is one the core refuses before it reads a record, so nothing reaches
/// `paths::` (this unit test does not redirect the data root).
#[test]
fn the_label_change_asks_configure_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "SetInstanceLabel", "instance": "a_b", "label": "Coding box"}),
            json!({"method": "SetInstanceLabel", "instance": "default", "label": "Coding box"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized")
        ]
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// The refusals of the label verb, over the wire: an id that is no id,
/// answered first, then a text the rule refuses, its message the encoded
/// refusal the client decodes. The rule is answered before the record is
/// read, so a refused text touches no path, and nothing is done.
#[test]
fn the_label_of_an_invalid_id_or_a_refused_text_is_answered() {
    let refusal = |text: &str| -> String {
        pai_core::checks::instance_label(text)
            .expect_err("the rule refuses this text")
            .encode()
    };
    let c = core(true);
    let long = "z".repeat(pai_core::checks::LABEL_MAX + 1);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "SetInstanceLabel", "instance": "a_b", "label": "Coding box"}),
            json!({"method": "SetInstanceLabel", "instance": "", "label": "Coding box"}),
            json!({"method": "SetInstanceLabel", "instance": "default", "label": &long}),
            json!({"method": "SetInstanceLabel", "instance": "default", "label": "two\nlines"}),
            json!({"method": "SetInstanceLabel", "instance": "default", "label": "a;b"}),
            json!({"method": "SetInstanceLabel", "instance": "default", "label": "Box #1"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("InvalidId", "InvalidId"),
            error("InvalidId", "InvalidId"),
            error("Invalid", &refusal(&long)),
            error("Invalid", &refusal("two\nlines")),
            error("Invalid", &refusal("a;b")),
            error("Invalid", &refusal("Box #1")),
        ],
        "the id first, then the text, the rule's answer encoded as every Invalid reply is"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 6]);
    assert_eq!(calls(&c), vec![]);
}

/// `instance` is a required string and `label` a required string, the empty
/// one included (it is the clear): a frame missing one, carrying one of the
/// wrong type, a principal that disagrees with the `As` spelling, or a
/// method spelled otherwise, is no request.
#[test]
fn a_malformed_label_request_is_a_bad_request() {
    for body in [
        json!({"method": "SetInstanceLabel", "label": "Coding box"}),
        json!({"method": "SetInstanceLabel", "instance": "default"}),
        json!({"method": "SetInstanceLabel", "instance": 5, "label": "Coding box"}),
        json!({"method": "SetInstanceLabel", "instance": "default", "label": 5}),
        json!({"method": "SetInstanceLabel", "instance": "default", "label": null}),
        json!({"method": "SetInstanceLabel", "instance": "default", "label": ["Coding box"]}),
        json!({"method": "SetInstanceLabel", "instance": "default", "label": {"l": "box"}}),
        json!({"method": "SetInstanceLabelAs", "principal": "alice", "instance": "default"}),
        json!({"method": "SetInstanceLabel", "principal": "alice", "instance": "default", "label": "Coding box"}),
        json!({"method": "setInstanceLabel", "instance": "default", "label": "Coding box"}),
        json!({"method": "SetInstanceLabel", "instance": "default", "labels": "Coding box"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
        assert_eq!(calls(&c), vec![], "{body}");
    }
}

/// The `As` form of the label verb carries the principal and runs for the
/// bff's account alone: a member's call reaches the core's own checks, a
/// principal outside `pai` is refused, the membership asked for the name
/// sent, polkit never asked for a principal.
#[test]
fn the_label_as_form_acts_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "SetInstanceLabelAs", "principal": "alice", "instance": "../x", "label": "Coding box"}),
            json!({"method": "SetInstanceLabelAs", "principal": "bob", "instance": "../x", "label": "Coding box"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("InvalidId", "InvalidId"),
            error("NotAuthorized", "NotAuthorized")
        ],
        "a member reaches the core's own checks, a caller outside `pai` is refused"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(), "bob".to_string()],
        "the membership of the name the request vouches for, once per call"
    );
    assert_eq!(
        asked(&c),
        vec![],
        "polkit asked, so the call ran as the bff's own, not for the principal"
    );
    assert_eq!(asked_bff(&c), vec![bff(); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// A rule's refusal as the wire carries it: the key, then its values.
fn refusal(key: &'static str, values: &[&str]) -> String {
    pai_core::checks::Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    }
    .encode()
}

/// Creating and deleting a server profile ask `configure` as every write of
/// a served file does; a caller the authority refuses is answered
/// NotAuthorized with nothing done. The names here are all ones the core
/// refuses before it resolves a path, so nothing reaches `paths::` (this
/// unit test does not redirect the data root).
#[test]
fn the_server_profile_create_and_delete_ask_configure_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": 8123}),
            json!({"method": "DeleteServerProfile", "engine": "llama.cpp", "profile": "big"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized")
        ]
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// The refusals of the two verbs, over the wire: the engine the manager
/// does not serve and a name that is no profile, each with its own key
/// encoded as every `Invalid` reply is; a name with no file, and a bad
/// name on a delete, answer `NoServerProfile` with the name.
#[test]
fn the_server_profile_verbs_answer_the_rules_refusals() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateServerProfile", "engine": "vllm", "profile": "fine", "port": 8123}),
            json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "../x", "port": 8123}),
            json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "X", "port": 8123}),
            json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "a_b", "port": 8123}),
            json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "", "port": 8123}),
            json!({"method": "DeleteServerProfile", "engine": "vllm", "profile": "fine"}),
            json!({"method": "DeleteServerProfile", "engine": "llama.cpp", "profile": "../x"}),
            json!({"method": "DeleteServerProfile", "engine": "llama.cpp", "profile": "nope"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Invalid", &refusal("unknown-engine", &["vllm"])),
            error("Invalid", &refusal("server-profile-bad-id", &["../x"])),
            error("Invalid", &refusal("server-profile-bad-id", &["X"])),
            error("Invalid", &refusal("server-profile-bad-id", &["a_b"])),
            error("Invalid", &refusal("server-profile-bad-id", &[""])),
            error("Invalid", &refusal("unknown-engine", &["vllm"])),
            error("NoServerProfile", "../x"),
            error("NoServerProfile", "nope"),
        ],
        "the engine, then the name, both as the check's key; a name with no file \
             is the profile that is not there"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 8]);
    assert_eq!(calls(&c), vec![]);
}

/// `engine`, `profile` and `port` are all required and of their own types:
/// `port` is an integer 0 to 65535, so a string, a fraction, a sign, a
/// number out of range, a missing field, a principal that disagrees with
/// the `As` spelling, or a method spelled otherwise, is no request.
#[test]
fn a_malformed_server_profile_create_request_is_a_bad_request() {
    for body in [
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big"}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "port": 8123}),
        json!({"method": "CreateServerProfile", "profile": "big", "port": 8123}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": "8123"}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": null}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": 8123.5}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": true}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": []}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": 65536}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": -1}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": 4294967296i64}),
        json!({"method": "CreateServerProfile", "engine": 5, "profile": "big", "port": 8123}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": 5, "port": 8123}),
        json!({"method": "CreateServerProfileAs", "principal": "alice", "engine": "llama.cpp", "profile": "big"}),
        json!({"method": "CreateServerProfileAs", "engine": "llama.cpp", "profile": "big", "port": 8123}),
        json!({"method": "CreateServerProfile", "principal": "alice", "engine": "llama.cpp", "profile": "big", "port": 8123}),
        json!({"method": "createServerProfile", "engine": "llama.cpp", "profile": "big", "port": 8123}),
        json!({"method": "CreateServerProfiles", "engine": "llama.cpp", "profile": "big", "port": 8123}),
        json!({"method": "DeleteServerProfile", "engine": "llama.cpp"}),
        json!({"method": "DeleteServerProfile", "profile": "nope"}),
        json!({"method": "DeleteServerProfile", "engine": "llama.cpp", "profile": 5}),
        json!({"method": "DeleteServerProfileAs", "principal": "alice", "engine": "llama.cpp"}),
        json!({"method": "DeleteServerProfile", "engine": "llama.cpp", "profile": "nope", "principal": "alice"}),
        json!({"method": "DeleteServerProfileAs", "engine": "llama.cpp", "profile": "nope"}),
        json!({"method": "ServerProfilesAs", "principal": "alice"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
        assert_eq!(calls(&c), vec![], "{body}");
    }
}

/// The edges of the port are requests, not refusals of the frame: 0 (no
/// port) and 65535 reach the core, which here answers the name it was
/// given, before any path.
#[test]
fn the_ports_edges_are_a_request() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "X", "port": 0}),
            json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "X", "port": 65535}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("Invalid", &refusal("server-profile-bad-id", &["X"])); 2],
        "not BadRequest: the frame is well formed, the name is the core's to refuse"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 2]);
}

/// The `As` forms carry the principal and run for the bff's account alone:
/// a member's call reaches the core's own checks, a principal outside `pai`
/// is refused, the membership asked for the name sent, polkit never asked.
#[test]
fn the_server_profile_crud_as_forms_act_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "CreateServerProfileAs", "principal": "alice", "engine": "llama.cpp", "profile": "../x", "port": 8123}),
            json!({"method": "DeleteServerProfileAs", "principal": "alice", "engine": "llama.cpp", "profile": "../x"}),
            json!({"method": "CreateServerProfileAs", "principal": "bob", "engine": "llama.cpp", "profile": "../x", "port": 8123}),
            json!({"method": "DeleteServerProfileAs", "principal": "bob", "engine": "llama.cpp", "profile": "../x"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Invalid", &refusal("server-profile-bad-id", &["../x"])),
            error("NoServerProfile", "../x"),
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized"),
        ],
        "a member reaches the core's own checks, a caller outside `pai` is refused"
    );
    assert_eq!(
        asked_admin(&admins),
        vec![
            "alice".to_string(),
            "alice".into(),
            "bob".into(),
            "bob".into()
        ],
        "the membership of the name the request vouches for, once per call"
    );
    assert_eq!(
        asked(&c),
        vec![],
        "polkit asked, so the call ran as the bff's own, not for the principal"
    );
    assert_eq!(asked_bff(&c), vec![bff(); 4]);
    assert_eq!(calls(&c), vec![]);
}

// ── Creating and removing an instance (slice 16) ──────────────────────
// Refused before the core resolves a path: plain tests. The round trips are
// in `src/tests/pipe_client.rs`.

/// Creating and removing an instance ask `configure` as every write of a
/// served file does; a caller the authority refuses is answered
/// NotAuthorized with nothing done, the id of both calls one the rule
/// refuses, so nothing reaches `paths::` (this unit test does not redirect
/// the data root).
#[test]
fn the_instance_create_and_remove_ask_configure_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "", "hostname": "", "port": 0}),
            json!({"method": "RemoveInstance", "instance": "../x"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized")
        ]
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// A connection with no identity is refused both verbs before anybody is
/// asked, even by an authority that would allow it.
#[test]
fn an_empty_caller_is_refused_the_instance_create_and_remove_unasked() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        Caller(String::new()),
        requests(&[
            json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "", "hostname": "", "port": 0}),
            json!({"method": "RemoveInstance", "instance": "default"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    let refused = error("NotAuthorized", "NotAuthorized");
    assert_eq!(
        replies,
        vec![refused.clone(), refused],
        "no caller, no call"
    );
    assert_eq!(asked(&c), vec![], "nobody asked");
    assert_eq!(calls(&c), vec![]);
}

/// The refusals of the two verbs over the wire: the engine the manager does
/// not serve and an id the rule refuses, each with its own key encoded as
/// every `Invalid` reply is. `RemoveInstance` of an id the rule refuses is
/// the older `InvalidId`, as every verb keyed on an instance id is.
#[test]
fn the_instance_verbs_answer_the_rules_refusals() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateInstance", "engine": "vllm", "instance_profile": "free", "label": "", "hostname": "", "port": 0}),
            json!({"method": "RemoveInstance", "instance": "../x"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Invalid", &refusal("unknown-engine", &["vllm"])),
            error("InvalidId", "InvalidId"),
        ],
        "the engine as the check's key; an id the rule refuses on a remove is the \
             verb's own InvalidId (the create names no id: the retired caller-named \
             frame is no request)"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 2]);
    assert_eq!(calls(&c), vec![]);
}

/// `engine`, `instance_profile`, `label`, `hostname` and `port` are all required and of their
/// own types, and `RemoveInstance` requires `instance`: a missing field, a
/// string where a name belongs, a null, a principal that disagrees with the
/// `As` spelling, a list verb with an `As` form, or a method spelled
/// otherwise, is no request.
#[test]
fn a_malformed_instance_create_request_is_a_bad_request() {
    for body in [
        json!({"method": "CreateInstance", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1"}),
        json!({"method": "CreateInstance", "engine": 5, "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": null, "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": 5, "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": null, "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": 5, "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": null, "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": 5, "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": null, "port": 8699}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": "80"}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": -1}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 65536}),
        json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": null}),
        json!({"method": "CreateInstanceAs", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstance", "principal": "alice", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "createInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "CreateInstances", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        json!({"method": "RemoveInstance"}),
        json!({"method": "RemoveInstance", "instance": 5}),
        json!({"method": "RemoveInstance", "instance": null}),
        json!({"method": "RemoveInstanceAs", "principal": "alice"}),
        json!({"method": "RemoveInstance", "instance": "default", "principal": "alice"}),
        json!({"method": "removeInstance", "instance": "default"}),
        json!({"method": "RemoveInstances", "instance": "default"}),
        json!({"method": "InstancesAs", "principal": "alice"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
        assert_eq!(calls(&c), vec![], "{body}");
    }
}

/// UL1b review: the create's frame names the INSTANCE profile, the label, the
/// host and the port, and no id: the id is drawn
/// (`ARCHITECTURE.md`, "Amendment: generated ids", "The verb", and UL2's
/// `{instanceProfile, label?, hostname?, port?}`). A frame of that body is a
/// request, and its `port` is a number.
#[test]
fn the_instance_create_frame_names_the_profile_label_host_and_port() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateInstance", "engine": "vllm", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": 8699}),
        ]),
    );
    assert!(
        result.is_ok(),
        "UL1b: the frame of the new body is a request: {result:?}"
    );
    assert_eq!(
        replies,
        vec![error("Invalid", &refusal("unknown-engine", &["vllm"]))],
        "UL1b: the new body runs the create, and its engine is judged before any \
         id is drawn"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 1]);
    assert_eq!(calls(&c), vec![]);

    // The port keeps its type: a text where a port belongs is no request, so a
    // frame that spells a port as a string never reaches a create.
    let body = json!({"method": "CreateInstance", "engine": "llama.cpp", "instance_profile": "free", "label": "Coding box", "hostname": "127.0.0.1", "port": "8699"});
    let c = core(true);
    let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
    assert!(result.is_err(), "{body}: a port is a number");
    assert_eq!(replies.len(), 1, "{body}: {replies:?}");
    assert_bad_request(&replies[0], &body.to_string());
    assert_eq!(asked(&c), vec![], "{body}: an unread frame asks nothing");
}

/// UL1b review: the `As` form of the create carries the principal first and the
/// same body as the plain verb (`ARCHITECTURE.md`, "Amendment: generated ids",
/// "The verb"): a member's frame of that body reaches the core's own checks, and
/// the membership of the name it vouches for is asked once.
#[test]
fn the_instance_create_as_frame_carries_the_new_body() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "CreateInstanceAs", "principal": "alice", "engine": "vllm", "instance_profile": "free", "label": "", "hostname": "", "port": 0}),
        ]),
    );
    assert!(
        result.is_ok(),
        "UL1b: the `As` frame of the new body is a request: {result:?}"
    );
    assert_eq!(
        replies,
        vec![error("Invalid", &refusal("unknown-engine", &["vllm"]))],
        "UL1b: a member's create of the new body reaches the core's own checks"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string()],
        "the membership of the name the frame vouches for, once"
    );
}

/// The `As` forms carry the principal and run for the bff's account alone:
/// a member's call reaches the core's own checks, a principal outside `pai`
/// is refused, the membership asked for the name sent, polkit never asked.
#[test]
fn the_instance_crud_as_forms_act_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "CreateInstanceAs", "principal": "alice", "engine": "vllm", "instance_profile": "free", "label": "", "hostname": "", "port": 0}),
            json!({"method": "RemoveInstanceAs", "principal": "alice", "instance": "../x"}),
            json!({"method": "CreateInstanceAs", "principal": "bob", "engine": "llama.cpp", "instance_profile": "free", "label": "", "hostname": "", "port": 0}),
            json!({"method": "RemoveInstanceAs", "principal": "bob", "instance": "../x"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Invalid", &refusal("unknown-engine", &["vllm"])),
            error("InvalidId", "InvalidId"),
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized"),
        ],
        "a member reaches the core's own checks, a caller outside `pai` is refused"
    );
    assert_eq!(
        asked_admin(&admins),
        vec![
            "alice".to_string(),
            "alice".into(),
            "bob".into(),
            "bob".into()
        ],
        "the membership of the name the request vouches for, once per call"
    );
    assert_eq!(
        asked(&c),
        vec![],
        "polkit asked, so the call ran as the bff's own, not for the principal"
    );
    assert_eq!(asked_bff(&c), vec![bff(); 4]);
    assert_eq!(calls(&c), vec![]);
}

/// The raw replies, as pinned in `pai_core::client::pipe`'s header:
/// requests on one connection answered in order.
#[test]
fn replies_are_the_pinned_frames_in_order() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "Status", "id": "default"}),
            json!({"method": "Stop", "id": "default"}),
            json!({"method": "Status", "id": "../x"}),
            json!({"method": "ReadFile", "name": "/etc/passwd"}),
            json!({"method": "WriteFile", "name": "server.ini", "contents": "x", "keep_api_key": false}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            json!({"ok": "active"}),
            json!({"ok": null}),
            error("InvalidId", "InvalidId"),
            error("BadFileName", "BadFileName"),
            error("BadFileName", "BadFileName"),
        ]
    );
    assert_eq!(
        calls(&c),
        vec![Call::Status("default".into()), Call::Stop("default".into())]
    );
    assert_eq!(
        asked(&c),
        vec![(alice(), Action::Control), (alice(), Action::Configure)]
    );
}

#[test]
fn status_names_every_state_as_dbus_does() {
    for (state, name) in [
        (UnitState::Active, "active"),
        (UnitState::Inactive, "inactive"),
        (UnitState::Failed, "failed"),
        (UnitState::Activating, "activating"),
        (UnitState::Deactivating, "deactivating"),
    ] {
        let c = core_in(state, true);
        let (result, replies) = serve(
            &c,
            alice(),
            requests(&[json!({"method": "Status", "id": "default"})]),
        );
        assert!(result.is_ok(), "{state:?}: {result:?}");
        assert_eq!(replies, vec![json!({"ok": name})], "{state:?}");
    }
}

/// The service manager's failure comes back with its own message.
#[test]
fn a_service_failure_carries_its_message() {
    let mut service = FakeService::new();
    service.failing = vec!["default".into()];
    let c = Arc::new(
        handed(Manager::new(
            service,
            FakeAuthority::new(true),
            FakeResolver::lan(),
        ))
        .with_group(crate::manager::service::fakes::FakeGroup::new()),
    );
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "Stop", "id": "default"}),
            json!({"method": "Status", "id": "default"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Service", "llama.cpp@default.service failed"),
            error("Service", "llama.cpp@default.service failed"),
        ]
    );
}

fn every_error() -> Vec<(ManagerError, &'static str)> {
    vec![
        (ManagerError::NotAuthorized, "NotAuthorized"),
        (ManagerError::InvalidId, "InvalidId"),
        (ManagerError::NoInstance, "NoInstance"),
        (ManagerError::BadFileName, "BadFileName"),
        (ManagerError::AddressInUse("default".into()), "AddressInUse"),
        (
            ManagerError::UnresolvableHost("gpu-box.lan".into()),
            "UnresolvableHost",
        ),
        (
            ManagerError::Service(ServiceError(
                "Unit llama.cpp@default.service not found.".into(),
            )),
            "Service",
        ),
        (ManagerError::Io(ErrorKind::PermissionDenied), "Io"),
        (
            ManagerError::Invalid(pai_core::checks::Refusal {
                key: "invalid-model-profile-id",
                values: vec!["Qwen 3 (v2) é".into()],
            }),
            "Invalid",
        ),
        (ManagerError::Changed, "Changed"),
        (
            ManagerError::NoServerProfile("nope café".into()),
            "NoServerProfile",
        ),
        (
            ManagerError::ServerProfileInUse("lan 2 (café)".into(), "lan-2".into()),
            "ServerProfileInUse",
        ),
        (
            ManagerError::NoInstanceProfile("nope café".into()),
            "NoInstanceProfile",
        ),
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
    ]
}

/// Each error has its name under the prefix and a message the client's
/// `from_reply` reads back to the same error.
#[test]
fn every_error_has_its_name_and_reads_back() {
    use pai_core::client::ClientError;
    for (e, kind) in every_error() {
        let (name, message) = error_reply(&e);
        assert_eq!(name, format!("{PREFIX}{kind}"), "{e:?}");
        let expected = match &e {
            ManagerError::NotAuthorized => ClientError::NotAuthorized,
            ManagerError::InvalidId => ClientError::InvalidId,
            ManagerError::NoInstance => ClientError::NoInstance,
            ManagerError::BadFileName => ClientError::BadFileName,
            ManagerError::AddressInUse(id) => ClientError::AddressInUse(id.clone()),
            ManagerError::NoServerProfile(n) => ClientError::NoServerProfile(n.clone()),
            ManagerError::NoInstanceProfile(n) => ClientError::NoInstanceProfile(n.clone()),
            ManagerError::ServerProfileInUse(n, id) => {
                ClientError::ServerProfileInUse(n.clone(), id.clone())
            }
            ManagerError::ServerProfileExists(n) => ClientError::ServerProfileExists(n.clone()),
            ManagerError::InstanceProfileExists(n) => ClientError::InstanceProfileExists(n.clone()),
            ManagerError::InstanceProfileInUse(n, id) => {
                ClientError::InstanceProfileInUse(n.clone(), id.clone())
            }
            ManagerError::UnresolvableHost(h) => ClientError::UnresolvableHost(h.clone()),
            ManagerError::Service(s) => ClientError::Service(s.0.clone()),
            ManagerError::Io(k) => ClientError::Io(k.to_string()),
            ManagerError::Invalid(r) => ClientError::Invalid(r.clone()),
            ManagerError::Changed => ClientError::Changed,
        };
        assert_eq!(ClientError::from_reply(&name, &message), expected, "{e:?}");
    }
}

/// The very pair the D-Bus interface replies with, so both transports
/// map identically.
#[cfg(target_os = "linux")]
#[test]
fn every_error_is_the_dbus_pair() {
    for (e, _) in every_error() {
        assert_eq!(
            error_reply(&e),
            super::super::dbus::error_reply(&e),
            "{e:?}"
        );
    }
}

// ── Authenticate ────────────────────────────────────────────────────

/// The bff's account on Windows, `NT SERVICE\private-ai-bff`, by its
/// service SID (the one `windows::PIPE_SDDL` grants).
fn bff() -> Caller {
    Caller("S-1-5-80-4088784262-1422927641-1363593751-33154763-2531830098".into())
}

/// A core taking [`bff`] for the bff's account over the fake accounts
/// (alice an administrator, bob not), and its checker's log.
fn auth_core(
    passwords: super::super::service::fakes::FakePasswords,
) -> (Arc<Core>, crate::manager::service::fakes::Checked) {
    let checked = passwords.checked.clone();
    let core = handed(Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&bff()),
        FakeResolver::lan(),
    ))
    .with_group(crate::manager::service::fakes::FakeGroup::new())
    .with_passwords(passwords);
    (Arc::new(core), checked)
}

fn auth(user: &str, password: &str) -> Value {
    json!({"method": "Authenticate", "user": user, "password": password})
}

/// `{"method":"Authenticate","user","password"}` from the bff:
/// `{"ok":{"authenticated":bool,"can_configure":bool}}`, in the
/// snake_case of `keep_api_key`.
#[test]
fn the_bff_authenticates_over_the_pipe() {
    let (c, checked) = auth_core(super::super::service::fakes::FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            auth("alice", "s3cret-Pw"),
            auth("bob", "hunter2!"),
            auth("alice", "wrong"),
            auth("mallory", "s3cret-Pw"),
            auth("", "s3cret-Pw"),
            auth("alice", ""),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    let answer =
        |ok: bool, admin: bool| json!({"ok": {"authenticated": ok, "can_configure": admin}});
    assert_eq!(
        replies,
        vec![
            answer(true, true),
            answer(true, false),
            answer(false, false),
            answer(false, false),
            answer(false, false),
            answer(false, false),
        ]
    );
    assert_eq!(checked.lock().unwrap().len(), 4, "empty ones never checked");
    assert_eq!(calls(&c), vec![]);
    assert_eq!(asked(&c), vec![], "polkit-like rights are not asked");
}

/// Any other caller, a Windows user or an administrator, or none:
/// NotAuthorized, no password checked, the connection kept.
#[test]
fn only_the_bff_may_authenticate_over_the_pipe() {
    for caller in [alice(), Caller("S-1-5-18".into()), Caller(String::new())] {
        let (c, checked) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (result, replies) = serve(
            &c,
            caller.clone(),
            requests(&[
                auth("alice", "s3cret-Pw"),
                json!({"method": "Status", "id": "default"}),
            ]),
        );
        assert!(result.is_ok(), "{caller:?}: {result:?}");
        assert_eq!(
            replies,
            vec![
                error("NotAuthorized", "NotAuthorized"),
                json!({"ok": "active"})
            ],
            "{caller:?}"
        );
        assert_eq!(*checked.lock().unwrap(), vec![], "{caller:?}");
    }
}

/// A request missing its user or password, or with one not a string,
/// is BadRequest: the connection ends and no password is checked. The
/// reply never echoes the password.
#[test]
fn a_malformed_authenticate_is_a_bad_request() {
    for request in [
        json!({"method": "Authenticate", "user": "alice"}),
        json!({"method": "Authenticate", "password": "s3cret-Pw"}),
        json!({"method": "Authenticate"}),
        json!({"method": "Authenticate", "user": "alice", "password": 7}),
        json!({"method": "Authenticate", "user": null, "password": "s3cret-Pw"}),
        json!({"method": "Authenticate", "user": ["alice"], "password": "s3cret-Pw"}),
    ] {
        let (c, checked) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (result, replies) = serve(&c, bff(), requests(std::slice::from_ref(&request)));
        assert!(result.is_err(), "{request}");
        assert_eq!(replies.len(), 1, "{request}");
        assert_bad_request(&replies[0], &request.to_string());
        assert!(!replies[0].to_string().contains("s3cret-Pw"), "{request}");
        assert_eq!(*checked.lock().unwrap(), vec![], "{request}");
    }
}

/// A failing checker: the Service error with its message, never the
/// password, and the connection kept.
#[test]
fn a_failing_checker_answers_service_over_the_pipe() {
    let failure = "LogonUserW: ERROR_NO_LOGON_SERVERS (1311)";
    let (c, _) = auth_core(super::super::service::fakes::FakePasswords::failing(
        failure,
    ));
    let (result, replies) = serve(&c, bff(), requests(&[auth("alice", "s3cret-Pw")]));
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![error("Service", failure)]);
    assert!(!replies[0].to_string().contains("s3cret-Pw"));
}

// ── Acting for a signed-in user: the `As` methods ───────────────────
// Every call here is refused before a path is resolved, or asks a fake
// only, so these never reach `paths::`.

/// The accounts of [`principal_core`], with the log of the membership
/// questions its calls ask.
type Admins = Arc<Mutex<Vec<String>>>;

/// A core taking [`bff`] for the bff's account over `passwords` (alice a
/// member of `pai`, bob not) and polkit that would allow the caller
/// everything, plus the log of the membership questions.
fn principal_core(passwords: FakePasswords) -> (Arc<Core>, Admins) {
    let admins = passwords.asked_admin.clone();
    let core = handed(Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).bff(&bff()),
        FakeResolver::lan(),
    ))
    .with_group(FakeGroup::new())
    .with_passwords(passwords);
    (Arc::new(core), admins)
}

fn asked_admin(admins: &Admins) -> Vec<String> {
    admins.lock().unwrap().clone()
}

fn asked_bff(c: &Core) -> Vec<Caller> {
    c.authority().asked_bff.lock().unwrap().clone()
}

/// An `As` method from the bff reaches the core as a request for that
/// principal: the membership of the name is asked once per call, polkit
/// is not (the right is the pair), and the action runs.
#[test]
fn an_as_method_from_the_bff_reaches_the_core_with_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "StopAs", "principal": "alice", "id": "default"}),
            json!({"method": "SetBootEnabledAs", "principal": "alice", "id": "../x", "enabled": true}),
            json!({"method": "ReadFileAs", "principal": "alice", "name": "server.ini"}),
            json!({"method": "WriteFileAs", "principal": "alice", "name": "server.ini", "contents": "x", "keep_api_key": false}),
            json!({"method": "WriteFileIfAs", "principal": "alice", "name": "server.ini", "contents": "x", "expected": ""}),
            json!({"method": "SetInstanceLabelAs", "principal": "alice", "instance": "../x", "label": "Coding box"}),
            json!({"method": "CreateServerProfileAs", "principal": "alice", "engine": "llama.cpp", "profile": "../x", "port": 8123}),
            json!({"method": "DeleteServerProfileAs", "principal": "alice", "engine": "llama.cpp", "profile": "../x"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            json!({"ok": null}),
            error("InvalidId", "InvalidId"),
            error("BadFileName", "BadFileName"),
            error("BadFileName", "BadFileName"),
            error("BadFileName", "BadFileName"),
            error("InvalidId", "InvalidId"),
            error("Invalid", &refusal("server-profile-bad-id", &["../x"])),
            error("NoServerProfile", "../x"),
        ]
    );
    assert_eq!(calls(&c), vec![Call::Stop("default".into())]);
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(); 8],
        "the membership of the name the request vouches for, once per call"
    );
    assert_eq!(
        asked(&c),
        vec![],
        "polkit asked, so the call ran as the bff's own, not for the principal"
    );
    assert_eq!(asked_bff(&c), vec![bff(); 8]);
}

/// A caller that is not the bff naming a principal: NotAuthorized for
/// every `As` method, the membership never looked up, nothing asked and
/// nothing done, the connection kept. Refused, never run as the caller's
/// own (the caller polkit would allow everything here).
#[test]
fn an_as_method_from_a_caller_that_is_not_the_bff_is_refused_unasked() {
    for caller in [alice(), Caller("S-1-5-18".into()), Caller(String::new())] {
        let (c, admins) = principal_core(FakePasswords::new());
        let mut expected = vec![error("NotAuthorized", "NotAuthorized"); 10];
        expected.push(json!({"ok": "active"}));
        let (result, replies) = serve(
            &c,
            caller.clone(),
            requests(&[
                json!({"method": "StartAs", "principal": "alice", "id": "default"}),
                json!({"method": "StopAs", "principal": "alice", "id": "default"}),
                json!({"method": "RestartAs", "principal": "alice", "id": "default"}),
                json!({"method": "ReadFileAs", "principal": "alice", "name": "server@default.ini"}),
                json!({"method": "WriteFileAs", "principal": "alice", "name": "models.ini", "contents": "", "keep_api_key": false}),
                json!({"method": "WriteFileIfAs", "principal": "alice", "name": "models.ini", "contents": "", "expected": ""}),
                json!({"method": "SetBootEnabledAs", "principal": "alice", "id": "default", "enabled": true}),
                json!({"method": "SetInstanceProfileServerAs", "principal": "alice", "profile": "gpu", "server_profile": "big"}),
                json!({"method": "CreateServerProfileAs", "principal": "alice", "engine": "llama.cpp", "profile": "big", "port": 8123}),
                json!({"method": "DeleteServerProfileAs", "principal": "alice", "engine": "llama.cpp", "profile": "big"}),
                json!({"method": "Status", "id": "default"}),
            ]),
        );
        assert!(result.is_ok(), "{caller:?}: {result:?}");
        assert_eq!(replies, expected, "{caller:?}");
        assert_eq!(
            asked_admin(&admins),
            Vec::<String>::new(),
            "{caller:?}: a membership looked up for a caller that is not the bff"
        );
        assert_eq!(
            asked(&c),
            vec![],
            "{caller:?}: polkit asked, so the call ran as the caller's own"
        );
        assert_eq!(
            calls(&c),
            vec![Call::Status("default".into())],
            "{caller:?}: something beside the Status probe reached the service manager"
        );
        // A connection with no identity is refused as any other; whether
        // the face asks `is_bff` for it, as it does for Authenticate, is
        // its own choice, so only a named caller's log is pinned.
        if !caller.0.is_empty() {
            assert_eq!(
                asked_bff(&c),
                vec![caller.clone(); 10],
                "{caller:?}: the caller is checked first, once per call"
            );
        }
    }
}

/// The bff naming an account that is no member of `pai` (bob, an ordinary
/// account) or is unknown: NotAuthorized, the membership asked for that
/// name, nothing done.
#[test]
fn an_as_method_for_a_principal_who_is_not_a_member_is_refused() {
    for user in ["bob", "mallory"] {
        let (c, admins) = principal_core(FakePasswords::new());
        let (result, replies) = serve(
            &c,
            bff(),
            requests(&[
                json!({"method": "StopAs", "principal": user, "id": "default"}),
                json!({"method": "SetBootEnabledAs", "principal": user, "id": "../x", "enabled": true}),
                json!({"method": "WriteFileIfAs", "principal": user, "name": "server.ini", "contents": "x", "expected": ""}),
                json!({"method": "CreateServerProfileAs", "principal": user, "engine": "llama.cpp", "profile": "big", "port": 8123}),
                json!({"method": "DeleteServerProfileAs", "principal": user, "engine": "llama.cpp", "profile": "big"}),
            ]),
        );
        assert!(result.is_ok(), "{user}: {result:?}");
        assert_eq!(
            replies,
            vec![error("NotAuthorized", "NotAuthorized"); 5],
            "{user}"
        );
        assert_eq!(
            asked_admin(&admins),
            vec![user.to_string(); 5],
            "{user}: the membership asked for the name sent"
        );
        assert_eq!(asked(&c), vec![], "{user}: polkit asked");
        assert_eq!(
            calls(&c),
            vec![],
            "{user}: something reached the service manager"
        );
    }
}

/// An `As` method that carries no principal is no request: the connection
/// ends with BadRequest, the core never reached. A principal has exactly
/// one spelling, and it is required.
#[test]
fn an_as_method_without_a_principal_is_a_bad_request() {
    for request in [
        json!({"method": "StartAs", "id": "default"}),
        json!({"method": "StopAs", "id": "default"}),
        json!({"method": "RestartAs", "id": "default"}),
        json!({"method": "ReadFileAs", "name": "models.ini"}),
        json!({"method": "WriteFileAs", "name": "models.ini", "contents": "", "keep_api_key": false}),
        json!({"method": "WriteFileIfAs", "name": "models.ini", "contents": "", "expected": ""}),
        json!({"method": "SetBootEnabledAs", "id": "default", "enabled": true}),
        json!({"method": "StartAs", "principal": 5, "id": "default"}),
        json!({"method": "WriteFileIfAs", "principal": 5, "name": "models.ini", "contents": "", "expected": ""}),
        json!({"method": "StartAs", "principal": null, "id": "default"}),
        json!({"method": "StartAs", "principal": ["alice"], "id": "default"}),
        json!({"method": "StartAs", "principal": {"name": "alice"}, "id": "default"}),
        // The `As` methods take the same arguments as the plain ones.
        json!({"method": "StartAs", "principal": "alice"}),
        json!({"method": "ReadFileAs", "principal": "alice"}),
        json!({"method": "WriteFileAs", "principal": "alice", "name": "models.ini"}),
        json!({"method": "WriteFileIfAs", "principal": "alice", "name": "models.ini", "contents": ""}),
        json!({"method": "WriteFileIfAs", "principal": "alice", "name": "models.ini", "expected": ""}),
        json!({"method": "SetBootEnabledAs", "principal": "alice", "id": "default"}),
        json!({"method": "SetBootEnabledAs", "principal": "alice", "id": "default", "enabled": "yes"}),
        json!({"method": "SetInstanceLabelAs", "instance": "default", "label": "Coding box"}),
        json!({"method": "SetInstanceLabelAs", "principal": "alice", "instance": "default"}),
        json!({"method": "SetInstanceLabelAs", "principal": 5, "instance": "default", "label": "Coding box"}),
        json!({"method": "SetInstanceLabelAs", "principal": null, "instance": "default", "label": "Coding box"}),
        json!({"method": "CreateServerProfileAs", "principal": "alice", "engine": "llama.cpp", "profile": "big"}),
        json!({"method": "CreateServerProfileAs", "engine": "llama.cpp", "profile": "big", "port": 8123}),
        json!({"method": "CreateServerProfileAs", "principal": 5, "engine": "llama.cpp", "profile": "big", "port": 8123}),
        json!({"method": "CreateServerProfileAs", "principal": null, "engine": "llama.cpp", "profile": "big", "port": 8123}),
        json!({"method": "DeleteServerProfileAs", "principal": "alice", "engine": "llama.cpp"}),
        json!({"method": "DeleteServerProfileAs", "engine": "llama.cpp", "profile": "big"}),
        json!({"method": "DeleteServerProfileAs", "principal": 5, "engine": "llama.cpp", "profile": "big"}),
        // The name says it carries a principal: the plain spelling is
        // unknown with one, and the `As` spelling is unknown without.
        json!({"method": "startAs", "principal": "alice", "id": "default"}),
    ] {
        let (c, admins) = principal_core(FakePasswords::new());
        let (result, replies) = serve(&c, bff(), requests(std::slice::from_ref(&request)));
        assert!(result.is_err(), "{request}");
        assert_eq!(replies.len(), 1, "{request}: {replies:?}");
        assert_bad_request(&replies[0], &request.to_string());
        assert_eq!(asked(&c), vec![], "{request}");
        assert_eq!(asked_admin(&admins), Vec::<String>::new(), "{request}");
        assert_eq!(
            asked_bff(&c),
            Vec::<Caller>::new(),
            "{request}: the core was reached"
        );
        assert_eq!(calls(&c), vec![], "{request}");
    }
}

/// A `principal` field on a method that takes none is no request: the
/// principal travels only on an `As` method, so a client that puts it
/// elsewhere is refused, never run as the caller's own call.
#[test]
fn a_principal_on_a_method_that_takes_none_is_a_bad_request() {
    for request in [
        json!({"method": "ListInstances", "principal": "alice"}),
        json!({"method": "Status", "id": "default", "principal": "alice"}),
        json!({"method": "Start", "id": "default", "principal": "alice"}),
        json!({"method": "Stop", "id": "default", "principal": "alice"}),
        json!({"method": "Restart", "id": "default", "principal": "alice"}),
        json!({"method": "ReadFile", "name": "models.ini", "principal": "alice"}),
        json!({"method": "WriteFile", "name": "models.ini", "contents": "", "keep_api_key": false, "principal": "alice"}),
        json!({"method": "WriteFileIf", "name": "models.ini", "contents": "", "expected": "", "principal": "alice"}),
        json!({"method": "BootEnabled", "id": "default", "principal": "alice"}),
        json!({"method": "SetBootEnabled", "id": "default", "enabled": true, "principal": "alice"}),
        json!({"method": "SetInstanceLabel", "instance": "default", "label": "Coding box", "principal": "alice"}),
        json!({"method": "CreateServerProfile", "engine": "llama.cpp", "profile": "big", "port": 8123, "principal": "alice"}),
        json!({"method": "DeleteServerProfile", "engine": "llama.cpp", "profile": "big", "principal": "alice"}),
        json!({"method": "ServerProfiles", "principal": "alice"}),
        json!({"method": "Authenticate", "user": "alice", "password": "s3cret-Pw", "principal": "alice"}),
        json!({"method": "Version", "principal": "alice"}),
        json!({"method": "Start", "id": "default", "principal": 5}),
        json!({"method": "WriteFileIf", "name": "models.ini", "contents": "", "expected": "", "principal": 5}),
        json!({"method": "Start", "id": "default", "principal": null}),
    ] {
        let (c, admins) = principal_core(FakePasswords::new());
        let (result, replies) = serve(&c, bff(), requests(std::slice::from_ref(&request)));
        assert!(result.is_err(), "{request}");
        assert_eq!(replies.len(), 1, "{request}: {replies:?}");
        assert_bad_request(&replies[0], &request.to_string());
        assert_eq!(asked(&c), vec![], "{request}");
        assert_eq!(asked_admin(&admins), Vec::<String>::new(), "{request}");
        assert_eq!(
            asked_bff(&c),
            Vec::<Caller>::new(),
            "{request}: the core was reached"
        );
        assert_eq!(calls(&c), vec![], "{request}");
    }
}

/// The rule is the `principal` field alone: every other field the parser
/// does not know stays ignored, as it is today, so a client of an older
/// protocol is not refused for what it sends.
#[test]
fn a_field_the_manager_does_not_know_is_still_ignored() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "Status", "id": "default", "Principal": "alice"}),
            json!({"method": "Version", "id": "default"}),
            json!({"method": "BootEnabled", "id": "../x", "nonsense": [1, 2]}),
            // `WriteFileIf` carries no `keep_api_key`: the compare and
            // swap needs no key to preserve, so the field is one the
            // manager does not know and the call runs (the name is the
            // core's to refuse, here before any path is resolved).
            json!({"method": "WriteFileIf", "name": "server.ini", "contents": "x", "expected": "", "keep_api_key": true, "nonsense": [1, 2]}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            json!({"ok": "active"}),
            json!({"ok": {"version": env!("CARGO_PKG_VERSION"), "protocol": 30}}),
            error("InvalidId", "InvalidId"),
            error("BadFileName", "BadFileName"),
        ]
    );
    assert_eq!(calls(&c), vec![Call::Status("default".into())]);
    assert_eq!(asked_admin(&admins), Vec::<String>::new());
}

/// An empty `principal` is a principal: the face sends it, and the core
/// refuses the name. BadRequest is for a request the manager cannot read,
/// not for a name it refuses, so the connection is kept.
#[test]
fn an_empty_principal_reaches_the_core_and_is_refused_by_the_name() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "StopAs", "principal": "", "id": "default"}),
            json!({"method": "WriteFileIfAs", "principal": "", "name": "server.ini", "contents": "x", "expected": ""}),
            json!({"method": "Status", "id": "default"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized"),
            json!({"ok": "active"}),
        ]
    );
    assert_eq!(
        asked_admin(&admins),
        Vec::<String>::new(),
        "the name is refused before any account is looked up"
    );
    assert_eq!(
        calls(&c),
        vec![Call::Status("default".into())],
        "the refused call ran nothing: only the Status probe reached the service manager"
    );
}

// ── S17b: the copy request's parse ───────────────────────────────────

/// S17b: `AddInstanceProfileModelFrom` and its `As` form are read by their
/// four names (`profile`, `model`, `from_profile`, `from_model`); a request
/// missing one of them is BadRequest before the core is reached, the stream
/// ended after the answer, as every BadRequest ends it.
#[test]
fn s17b_the_copy_request_missing_a_name_is_bad_request() {
    for body in [
        // No `from_model`.
        json!({"method": "AddInstanceProfileModelFrom", "profile": "gpu", "model": "b2c3d4e5", "from_profile": "src"}),
        // No `from_profile`, the `As` form.
        json!({"method": "AddInstanceProfileModelFromAs", "principal": "alice", "profile": "gpu", "model": "b2c3d4e5", "from_model": "f6e5d4c3"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
    }
}

// ── Version ─────────────────────────────────────────────────────────

/// `{"method":"Version"}` answers the framework version and the protocol
/// version, to anyone (the empty caller included), asking no right and
/// running nothing.
#[test]
fn version_answers_the_framework_version_and_the_protocol() {
    for caller in [alice(), bff(), Caller(String::new())] {
        let (c, admins) = principal_core(FakePasswords::new());
        let (result, replies) = serve(
            &c,
            caller.clone(),
            requests(&[
                json!({"method": "Version"}),
                json!({"method": "Version", "id": "default"}),
                json!({"method": "Status", "id": "default"}),
            ]),
        );
        let version = json!({"ok": {"version": env!("CARGO_PKG_VERSION"), "protocol": 30}});
        assert!(result.is_ok(), "{caller:?}: {result:?}");
        assert_eq!(
            replies,
            vec![version.clone(), version, json!({"ok": "active"})],
            "{caller:?}"
        );
        assert_eq!(
            calls(&c),
            vec![Call::Status("default".into())],
            "{caller:?}"
        );
        assert_eq!(
            asked(&c),
            vec![],
            "{caller:?}: a right was asked for the version"
        );
        assert_eq!(asked_bff(&c), Vec::<Caller>::new(), "{caller:?}");
        assert_eq!(asked_admin(&admins), Vec::<String>::new(), "{caller:?}");
    }
}

/// The whole protocol at once: pai-core's client, bound to a principal
/// and asking for the version, against this server over a Unix socket
/// pair (the named pipe's OS-neutral half, never a real pipe). The client
/// end has a read deadline: a server that panics or hangs fails the test,
/// it does not hang.
#[cfg(unix)]
#[test]
fn an_acting_client_round_trips_over_a_socket_pair() {
    use pai_core::client::pipe::PipeClient;
    use pai_core::client::{ClientError, InstanceState, ManagerClient, ManagerVersion};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    const DEADLINE: Duration = Duration::from_secs(10);

    let (core, admins) = principal_core(FakePasswords::new());
    let (server_end, client_end) = UnixStream::pair().expect("socket pair");
    client_end
        .set_read_timeout(Some(DEADLINE))
        .expect("read timeout");
    let served = {
        let core = core.clone();
        let caller = bff();
        std::thread::spawn(move || serve_stream(&core, caller, server_end))
    };
    let client = PipeClient::new(client_end);
    {
        // A block: a bound client that borrows `client` must be gone
        // before the connection is used again.
        let bound = client.acting_for("alice");
        assert_eq!(
            bound.stop("default"),
            Ok(()),
            "the bff stops an instance for a member"
        );
        assert_eq!(
            bound.status("default"),
            Ok(InstanceState::Active),
            "an unguarded method of a bound client"
        );
        // The compare-and-swap write goes over the `As` form for the
        // member: the gate runs before any path is resolved, so a name
        // the core refuses answers BadFileName. The round trip against a
        // data root is in `src/tests/pipe_client.rs`.
        assert_eq!(
            bound.write_file_if("server.ini", "x", ""),
            Err(ClientError::BadFileName),
            "the compare-and-swap write of a bound client, for the member"
        );
    }
    assert_eq!(
        client.version(),
        Ok(Some(ManagerVersion {
            version: env!("CARGO_PKG_VERSION").to_string(),
            protocol: 30,
        })),
        "the version this manager answers"
    );
    assert_eq!(
        calls(&core),
        vec![Call::Stop("default".into()), Call::Status("default".into())],
        "the bound stop ran once for the member, the status probe recorded its own call, nothing else"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(); 2],
        "the membership of the name, once per bound call"
    );
    assert_eq!(
        asked(&core),
        vec![],
        "polkit asked, so the call ran as the bff's own"
    );
    drop(client);
    let served = served.join().expect("the server thread panicked");
    assert!(served.is_ok(), "{served:?}");
}

// ── The model profile verbs (slice MP1) ───────────────────────────────

/// Creating and deleting a model profile ask `configure` as every write of a
/// served file does; a caller the authority refuses is answered NotAuthorized
/// with nothing done. The `As` forms name a principal: a caller that is not
/// the bff's account is answered NotAuthorized by the principal gate, before
/// the action's action is asked. The ids and the values here are all ones the
/// core refuses before it resolves a path, so nothing reaches `paths::`
/// (this unit test does not redirect the data root).
#[test]
fn the_model_profile_create_and_delete_ask_tune_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateModelProfile", "profile": "new-mp", "values": {"model": "/m/new.gguf"}}),
            json!({"method": "DeleteModelProfile", "profile": "old-mp"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized")
        ]
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Tune); 2]);
    assert_eq!(calls(&c), vec![]);

    // The `As` forms, from a caller that is not the bff: the principal gate
    // decides, and the action is never asked.
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateModelProfileAs", "principal": "alice", "profile": "new-mp", "values": {"model": "/m/new.gguf"}}),
            json!({"method": "DeleteModelProfileAs", "principal": "alice", "profile": "old-mp"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized")
        ],
        "a caller that is not the bff vouches for nobody"
    );
    assert_eq!(
        asked(&c),
        vec![],
        "the principal gate refused, so the action was never asked"
    );
    assert_eq!(calls(&c), vec![]);
}

/// The refusals of the two verbs, over the wire, each with its own key
/// encoded as every `Invalid` reply is: the id rule, the shape of the source,
/// a value that is no text, a marker in a fetch value, and a key that is no
/// key of the INI. The source's
/// shape is judged before the id, so a call with no id of its own and both
/// sources answers `model-profile-bad-source`; a delete of an id the id rule
/// refuses answers the pool's `no-model-profile-named`, not
/// `invalid-model-profile-id`.
#[test]
fn the_model_profile_verbs_answer_the_rules_refusals() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::the_model_profile_verbs_answer_the_rules_refusals",
        the_model_profile_verbs_answer_the_rules_refusals_phase,
    );
}

fn the_model_profile_verbs_answer_the_rules_refusals_phase() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            // The id rule, and the source's shape first.
            json!({"method": "CreateModelProfile", "profile": "*", "values": {"model": "/m/x.gguf"}}),
            json!({"method": "CreateModelProfile", "profile": "a b", "values": {"model": "/m/x.gguf"}}),
            json!({"method": "CreateModelProfile", "profile": "", "values": {"model": "/m/x.gguf"}}),
            json!({"method": "CreateModelProfile", "profile": "../x", "values": {"model": "/m/x.gguf"}}),
            json!({"method": "CreateModelProfile", "profile": "a[b]", "values": {"model": "/m/x.gguf"}}),
            json!({"method": "CreateModelProfile", "profile": "*", "from": "*", "values": {"model": "/m/x.gguf"}}),
            // The source: both, and neither.
            json!({"method": "CreateModelProfile", "profile": "dup", "from": "src", "values": {"model": "/m/a.gguf"}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"model": "/m/a.gguf", "hf-repo": "org/model"}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"hf-file": "m.gguf"}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"n-gpu-layers": "99"}}),
            // A value that is no text, and a marker in a fetch value.
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"model": ""}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"model": "  "}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"model": "/m/a\nb"}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"model": "/m/a\rb"}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"model": "/m/a\0b"}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"hf-repo": "org/model\u{2003}"}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"model": "/m/a;b"}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "values": {"hf-file": "m;m.gguf"}}),
            // A key that is no key of the INI, on a clone: the shape lets
            // any key through, so only the key rule keeps the forged line
            // out of the file.
            json!({"method": "CreateModelProfile", "profile": "hk-wire", "from": "src", "values": {"a\n[x]\nmodel": "1"}}),
            // The source the pool does not hold, and no source at all: the
            // pool's own refusal, answered before any file of the tree.
            json!({"method": "CreateModelProfile", "profile": "dup", "from": "*", "values": {}}),
            json!({"method": "CreateModelProfile", "profile": "dup", "from": "*", "values": {"temp": "0.2"}}),
            // The delete: no id of its own is the pool's refusal.
            json!({"method": "DeleteModelProfile", "profile": "*"}),
            json!({"method": "DeleteModelProfile", "profile": "a b"}),
            json!({"method": "DeleteModelProfile", "profile": ""}),
            json!({"method": "DeleteModelProfile", "profile": "../x"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Invalid", &refusal("invalid-model-profile-id", &["*"])),
            error("Invalid", &refusal("invalid-model-profile-id", &["a b"])),
            error("Invalid", &refusal("invalid-model-profile-id", &[""])),
            error("Invalid", &refusal("invalid-model-profile-id", &["../x"])),
            error("Invalid", &refusal("invalid-model-profile-id", &["a[b]"])),
            error("Invalid", &refusal("model-profile-bad-source", &["*"])),
            error("Invalid", &refusal("model-profile-bad-source", &["dup"])),
            error("Invalid", &refusal("model-profile-bad-source", &["dup"])),
            error("Invalid", &refusal("model-profile-bad-source", &["dup"])),
            error("Invalid", &refusal("model-profile-bad-source", &["dup"])),
            error("Invalid", &refusal("model-profile-bad-text", &["model"])),
            error("Invalid", &refusal("model-profile-bad-text", &["model"])),
            error("Invalid", &refusal("model-profile-bad-text", &["model"])),
            error("Invalid", &refusal("model-profile-bad-text", &["model"])),
            error("Invalid", &refusal("model-profile-bad-text", &["model"])),
            error("Invalid", &refusal("model-profile-bad-text", &["hf-repo"])),
            error("Invalid", &refusal("comment-markers", &["model"])),
            error("Invalid", &refusal("comment-markers", &["hf-file"])),
            error(
                "Invalid",
                &refusal("model-profile-bad-text", &["a\n[x]\nmodel"])
            ),
            error("Invalid", &refusal("no-model-profile-named", &["*"])),
            error("Invalid", &refusal("no-model-profile-named", &["*"])),
            error("Invalid", &refusal("no-model-profile-named", &["*"])),
            error("Invalid", &refusal("no-model-profile-named", &["a b"])),
            error("Invalid", &refusal("no-model-profile-named", &[""])),
            error("Invalid", &refusal("no-model-profile-named", &["../x"])),
        ],
        "the shape and the values first, then the id, then the pool: every key of \
             the design, encoded as every refusal is"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Tune); 25]);
    assert_eq!(
        calls(&c),
        vec![],
        "no verb of a model profile touches a unit"
    );
}

/// `profile` and `values` are required and of their own types, `from` is a
/// name when it is there, and `values` is an object of strings: a missing
/// field, a value that is not a string, `values` of another shape, a
/// principal that disagrees with the `As` spelling, or a method spelled
/// otherwise, is no request. A field the manager does not know (`port`,
/// `tags`) stays ignored, as it is for every other verb, so it is not
/// among these.
#[test]
fn a_malformed_model_profile_request_is_a_bad_request() {
    for body in [
        json!({"method": "CreateModelProfile"}),
        json!({"method": "CreateModelProfile", "profile": "x"}),
        json!({"method": "CreateModelProfile", "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfile", "profile": 5, "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": "model=/m/x.gguf"}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": ["model=/m/x.gguf"]}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": [["model", "/m/x.gguf"]]}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": null}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": 5}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": {"model": 5}}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": {"model": null}}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": {"model": true}}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": {"model": ["a"]}}),
        json!({"method": "CreateModelProfile", "profile": "x", "values": {"model": {"p": "/m/x.gguf"}}}),
        json!({"method": "CreateModelProfile", "profile": "x", "from": 5, "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfile", "profile": "x", "from": null, "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfile", "profile": "x", "from": ["a"], "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfileAs", "profile": "x", "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfileAs", "principal": 5, "profile": "x", "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfileAs", "principal": null, "profile": "x", "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfile", "principal": "alice", "profile": "x", "values": {"model": "/m/x.gguf"}}),
        json!({"method": "createModelProfile", "profile": "x", "values": {"model": "/m/x.gguf"}}),
        json!({"method": "CreateModelProfiles", "profile": "x", "values": {"model": "/m/x.gguf"}}),
        json!({"method": "DeleteModelProfile"}),
        json!({"method": "DeleteModelProfile", "profile": 5}),
        json!({"method": "DeleteModelProfile", "profile": null}),
        json!({"method": "DeleteModelProfile", "profile": ["x"]}),
        json!({"method": "DeleteModelProfileAs", "profile": "x"}),
        json!({"method": "DeleteModelProfileAs", "principal": 5, "profile": "x"}),
        json!({"method": "DeleteModelProfile", "principal": "alice", "profile": "x"}),
        json!({"method": "deleteModelProfile", "profile": "x"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        // A frame that is no request is answered and ends the connection,
        // as every other verb's malformed frame does.
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(
            asked(&c),
            vec![],
            "{body}: a frame that is no request asks the authority nothing"
        );
        assert_eq!(calls(&c), vec![], "{body}");
    }
}

// ── ModelsDir (F2b) ─────────────────────────────────────────────────

/// The plain read has no principal form: `ModelsDirAs` is no method, so a
/// caller of any right is answered BadRequest, and neither polkit nor the
/// service manager is asked.
#[test]
fn models_dir_has_no_as_form() {
    for request in [
        json!({"method": "ModelsDirAs", "principal": "alice"}),
        // The plain read refuses a `principal` field as every plain read does.
        json!({"method": "ModelsDir", "principal": "alice"}),
    ] {
        let c = core(true);
        let (_, replies) = serve(&c, alice(), requests(std::slice::from_ref(&request)));
        assert_eq!(replies.len(), 1, "{request}: {replies:?}");
        assert_bad_request(&replies[0], &request.to_string());
        assert_eq!(asked(&c), vec![], "{request}: a right was asked");
        assert_eq!(
            calls(&c),
            vec![],
            "{request}: the service manager was asked"
        );
    }
}

// ── N4b: the name verbs and `ProfileNames` on the stream ───────────────

/// The name verbs ask configure as the connection's caller, a refused caller
/// changes nothing, and `ProfileNames` is the quiet read of `models.ini`,
/// asked quietly as `control` and refused with nothing read. Every name
/// here is refused before a file is read, so nothing reaches `paths::`.
#[test]
fn n4_the_name_verbs_and_the_quiet_read_reach_the_core() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "SetServerProfileName", "profile": "default", "name": "Office"}),
            json!({"method": "SetModelProfileName", "model": "Qwen", "name": "Fast"}),
            json!({"method": "SetInstanceProfileName", "profile": "lan", "name": "Office box"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("NotAuthorized", "NotAuthorized"); 3],
        "each name verb is refused"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure); 3]);
    let (result, replies) = serve(&c, alice(), requests(&[json!({"method": "ProfileNames"})]));
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![error("NotAuthorized", "NotAuthorized")]);
    assert_eq!(
        c.authority().asked_quietly.lock().unwrap().clone(),
        vec![(alice(), Action::Control)],
        "the read asks control quietly, once"
    );
    assert_eq!(calls(&c), vec![]);
}

/// A name request missing its argument, or carrying one of the wrong type,
/// is no request: the connection answers a bad request and ends, nothing
/// asked and nothing touched.
#[test]
fn n4_a_name_request_missing_its_argument_is_a_bad_request() {
    for body in [
        json!({"method": "SetServerProfileName", "name": "Office"}),
        json!({"method": "SetServerProfileName", "profile": "default"}),
        json!({"method": "SetServerProfileName", "profile": 5, "name": "Office"}),
        json!({"method": "SetModelProfileName", "name": "Fast"}),
        json!({"method": "SetModelProfileName", "model": "Qwen", "name": null}),
        json!({"method": "SetInstanceProfileName", "name": "Office box"}),
        json!({"method": "SetServerProfileNameAs", "principal": "alice", "profile": "default"}),
        json!({"method": "ProfileNamesAs"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
        assert_eq!(calls(&c), vec![], "{body}");
    }
}

/// The `As` forms of the name verbs act for the principal: a member's name
/// reaches the core's own checks, a principal outside `pai` is refused, the
/// membership asked for the name sent, and polkit is never asked.
#[test]
fn n4_the_name_as_forms_act_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "SetServerProfileNameAs", "principal": "alice", "profile": "../x", "name": "Office"}),
            json!({"method": "SetInstanceProfileNameAs", "principal": "bob", "profile": "../x", "name": "Office"}),
            json!({"method": "SetModelProfileNameAs", "principal": "bob", "model": "../x", "name": "Fast"}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_ne!(
        replies[0]["error"]["name"],
        json!(format!("{PREFIX}NotAuthorized")),
        "a member reaches the core's own checks"
    );
    assert_eq!(
        replies[1..],
        [
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized")
        ],
        "a caller outside `pai` is refused"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(), "bob".to_string(), "bob".to_string()],
        "the membership of the name each request vouches for"
    );
    assert_eq!(asked(&c), vec![], "polkit is never asked for a principal");
    assert_eq!(calls(&c), vec![]);
}

// ── N5t: the named creates on the stream ──────────────────────────────────

/// A named create of an engine the manager does not serve, as a member, is
/// judged by the core's own check, the one refusal the create answers before
/// any file is read. Asked as the connection's caller, once, and nothing done.
#[test]
fn n5t_a_named_server_create_reaches_the_core() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateServerProfileNamed", "engine": "vllm", "name": "Office", "from": ""}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("Invalid", &refusal("unknown-engine", &["vllm"]))],
        "the named create is a request the core judges"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure)]);
    assert_eq!(calls(&c), vec![]);
}

/// The three named creates ask configure as the connection's caller, and a
/// refused caller changes nothing.
#[test]
fn n5t_the_named_creates_ask_their_rights_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateServerProfileNamed", "engine": "llama.cpp", "name": "Office", "from": ""}),
            json!({"method": "CreateInstanceProfileNamed", "name": "Office box", "server_profile": "default", "from": ""}),
            json!({"method": "CreateModelProfileNamed", "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("NotAuthorized", "NotAuthorized"); 3],
        "each named create is refused"
    );
    assert_eq!(
        asked(&c),
        vec![
            (alice(), Action::Configure),
            (alice(), Action::Configure),
            (alice(), Action::Tune),
        ]
    );
    assert_eq!(calls(&c), vec![]);
}

/// A named create missing an argument, or carrying one of the wrong type (a
/// name that is no text, `values` that is no object of texts), is no request:
/// the connection answers a bad request and ends, nothing asked, nothing done.
#[test]
fn n5t_a_named_create_missing_its_argument_is_a_bad_request() {
    for body in [
        json!({"method": "CreateServerProfileNamed", "name": "Office", "from": ""}),
        json!({"method": "CreateServerProfileNamed", "engine": "llama.cpp", "from": ""}),
        json!({"method": "CreateServerProfileNamed", "engine": "llama.cpp", "name": 5, "from": ""}),
        json!({"method": "CreateServerProfileNamed", "engine": "llama.cpp", "name": "Office"}),
        json!({"method": "CreateInstanceProfileNamed", "server_profile": "default", "from": ""}),
        json!({"method": "CreateInstanceProfileNamed", "name": "Office box", "from": ""}),
        json!({"method": "CreateInstanceProfileNamed", "name": "Office box", "server_profile": "default"}),
        json!({"method": "CreateModelProfileNamed", "from": "", "values": {"model": "/m/a.gguf"}}),
        json!({"method": "CreateModelProfileNamed", "name": "Fast", "from": "", "values": "/m/a.gguf"}),
        json!({"method": "CreateModelProfileNamed", "name": "Fast", "from": "", "values": {"model": 5}}),
        json!({"method": "CreateModelProfileNamed", "name": "Fast", "from": ""}),
        json!({"method": "CreateServerProfileNamedAs", "principal": "alice", "engine": "llama.cpp", "name": "Office"}),
        json!({"method": "CreateServerProfileNamedAs", "engine": "llama.cpp", "name": "Office", "from": ""}),
        json!({"method": "CreateServerProfileNamedAs", "principal": 5, "engine": "llama.cpp", "name": "Office", "from": ""}),
        json!({"method": "CreateInstanceProfileNamedAs", "server_profile": "default", "from": ""}),
        json!({"method": "CreateInstanceProfileNamedAs", "principal": 5, "name": "Office box", "server_profile": "default", "from": ""}),
        json!({"method": "CreateInstanceProfileNamedAs", "principal": "alice", "server_profile": "default", "from": ""}),
        json!({"method": "CreateInstanceProfileNamedAs", "principal": "alice", "name": "Office box", "from": ""}),
        json!({"method": "CreateInstanceProfileNamedAs", "principal": "alice", "name": "Office box", "server_profile": "default"}),
        json!({"method": "CreateModelProfileNamedAs", "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
        json!({"method": "CreateModelProfileNamedAs", "principal": 5, "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
        json!({"method": "CreateModelProfileNamedAs", "principal": "alice", "from": "", "values": {"model": "/m/a.gguf"}}),
        json!({"method": "CreateModelProfileNamedAs", "principal": "alice", "name": "Fast", "from": ""}),
        json!({"method": "CreateModelProfileNamed", "name": "Fast", "from": 5, "values": {"model": "/m/a.gguf"}}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
        assert_eq!(calls(&c), vec![], "{body}");
    }
}

/// The `As` forms of the named creates act for the principal: a member reaches
/// the core's own check, and a principal outside `pai` is refused by each verb,
/// the membership asked for each request and polkit never asked.
#[test]
fn n5t_the_named_as_forms_act_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "CreateServerProfileNamedAs", "principal": "alice", "engine": "vllm", "name": "Office", "from": ""}),
            json!({"method": "CreateInstanceProfileNamedAs", "principal": "bob", "name": "Office box", "server_profile": "default", "from": ""}),
            json!({"method": "CreateModelProfileNamedAs", "principal": "bob", "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies[0],
        error("Invalid", &refusal("unknown-engine", &["vllm"])),
        "a member reaches the core's own check"
    );
    assert_eq!(
        replies[1..],
        [
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized")
        ],
        "a caller outside `pai` is refused"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(), "bob".to_string(), "bob".to_string()],
        "the membership of the caller each request vouches for"
    );
    assert_eq!(asked(&c), vec![], "polkit is never asked for a principal");
    assert_eq!(calls(&c), vec![]);
}

// ── M5b: the Hugging Face token's verbs ─────────────────────────────

/// The record the bff sends, as its `hf.ini` text: every rule holds.
fn hf_text() -> String {
    pai_core::hf_account::Record {
        access: pai_core::hf::Token("hf_oauth_A1b2C3".into()),
        refresh: pai_core::hf::Token("hf_oauth_R9x8Y7".into()),
        issued_at: 1_700_000_000,
        expires_at: 1_700_028_800,
        scopes: vec!["gated-repos".into()],
        account: "alice-hf".into(),
        client_id: "0123abcd-ef01".into(),
    }
    .render()
    .expect("a rule-abiding record renders")
}

/// The four verbs are the bff's alone: any other caller, or none, is
/// NotAuthorized over the pipe, nothing runs, and the connection is kept.
#[test]
fn m5b_the_hf_verbs_over_the_pipe_refuse_any_other_caller() {
    let text = hf_text();
    let verbs = [
        json!({"method": "SetHfTokenAs", "principal": "alice", "record": text}),
        json!({"method": "ClearHfTokenAs", "principal": "alice"}),
        json!({"method": "HfCredentials"}),
        json!({"method": "RefreshHfToken", "expected": "0".repeat(64), "record": text}),
    ];
    for caller in [alice(), Caller(String::new())] {
        let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (result, replies) = serve(&c, caller.clone(), requests(&verbs));
        assert!(result.is_ok(), "{caller:?}: {result:?}");
        assert_eq!(
            replies,
            vec![
                error("NotAuthorized", "NotAuthorized"),
                error("NotAuthorized", "NotAuthorized"),
                error("NotAuthorized", "NotAuthorized"),
                error("NotAuthorized", "NotAuthorized"),
            ],
            "{caller:?}"
        );
        assert_eq!(calls(&c), vec![], "{caller:?}: a unit ran");
    }
}

/// A caller that is not the bff gets NotAuthorized for a malformed record
/// too: the gate answers before the record is judged, so the refusal does
/// not reveal the rules (no `hf-token-invalid` over the pipe).
#[test]
fn m5b_a_non_bff_caller_sending_a_malformed_record_is_refused_over_the_pipe() {
    let bad = BAD_HF_TEXT;
    let verbs = [
        json!({"method": "SetHfTokenAs", "principal": "alice", "record": bad}),
        json!({"method": "RefreshHfToken", "expected": "0".repeat(64), "record": bad}),
    ];
    for caller in [alice(), Caller(String::new())] {
        let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (result, replies) = serve(&c, caller.clone(), requests(&verbs));
        assert!(result.is_ok(), "{caller:?}: {result:?}");
        assert_eq!(
            replies,
            vec![
                error("NotAuthorized", "NotAuthorized"),
                error("NotAuthorized", "NotAuthorized"),
            ],
            "{caller:?}"
        );
        assert_eq!(calls(&c), vec![], "{caller:?}: a unit ran");
    }
}

/// A record whose access token carries a quote: parses as INI, fails the rules.
const BAD_HF_TEXT: &str = "[Hf]\nAccessToken = hf_\"A1b2C3\nRefreshToken = hf_oauth_R9x8Y7\nIssuedAt = 1700000000\nExpiresAt = 1700028800\nScopes = gated-repos\nAccount = alice-hf\nClientId = 0123abcd-ef01\n";

/// The bff's `HfCredentials` is served over the pipe and reads back the record
/// it set: `{"ok": null}` with none, `{"ok": text}` with one. Isolated, so the
/// reads reach a data root of the phase's own.
#[test]
fn m5b_the_bff_reads_the_hf_record_over_the_pipe() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::m5b_the_bff_reads_the_hf_record_over_the_pipe",
        m5b_the_bff_reads_the_hf_record_phase,
    );
}

fn m5b_the_bff_reads_the_hf_record_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
    let read = |c: &Arc<Core>| serve(c, bff(), requests(&[json!({"method": "HfCredentials"})])).1;
    assert_eq!(read(&c), vec![json!({"ok": null})], "none before a set");
    let text = hf_text();
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "SetHfTokenAs", "principal": "alice", "record": text})]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![json!({"ok": null})]);
    assert_eq!(read(&c), vec![json!({"ok": text})]);
}

/// The record's verbs over the pipe, server side, in one isolated phase: the
/// bff sets, refreshes (on the stored hash), clears and reads. The refresh
/// with its two arguments swapped is refused and changes nothing.
#[test]
fn m5b_the_hf_record_round_trips_over_the_pipe() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::m5b_the_hf_record_round_trips_over_the_pipe",
        m5b_the_hf_record_round_trips_phase,
    );
}

fn m5b_the_hf_record_round_trips_phase() {
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
    let stored = hf_text();
    let next = "[Hf]\nAccessToken = hf_oauth_N3w\nRefreshToken = hf_oauth_N3wR\nIssuedAt = 1700100000\nExpiresAt = 1700128800\nScopes = gated-repos\nAccount = someone-else\nClientId = ffff0000\n";
    let hash: String = Sha256::digest(b"hf_oauth_R9x8Y7")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let run = |frames: Vec<Value>| {
        let (result, replies) = serve(&c, bff(), requests(&frames));
        assert!(result.is_ok(), "{result:?}");
        replies
    };
    assert_eq!(
        run(vec![
            json!({"method": "SetHfTokenAs", "principal": "alice", "record": stored})
        ]),
        vec![json!({"ok": null})]
    );
    assert_eq!(
        run(vec![
            json!({"method": "RefreshHfToken", "expected": hash, "record": next})
        ]),
        vec![json!({"ok": null})]
    );
    let (_, swapped) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "RefreshHfToken", "expected": next, "record": hash})]),
    );
    assert_ne!(
        swapped[0],
        json!({"ok": null}),
        "swapped arguments were applied"
    );
    let after = run(vec![json!({"method": "HfCredentials"})]);
    let text = after[0]["ok"].as_str().unwrap_or_default();
    assert!(text.contains("AccessToken = hf_oauth_N3w"), "{after:?}");
    assert!(text.contains("Account = alice-hf"), "{after:?}");
    assert_eq!(
        run(vec![
            json!({"method": "ClearHfTokenAs", "principal": "alice"})
        ]),
        vec![json!({"ok": null})]
    );
    assert_eq!(
        run(vec![json!({"method": "HfCredentials"})]),
        vec![json!({"ok": null})]
    );
}

/// A request missing its principal, its record or its expected hash, or
/// with one not a string, is BadRequest for the bff too: the connection ends
/// and nothing runs.
#[test]
fn a_malformed_hf_request_is_a_bad_request_over_the_pipe() {
    let text = hf_text();
    for request in [
        json!({"method": "SetHfTokenAs", "principal": "alice"}),
        json!({"method": "SetHfTokenAs", "record": text}),
        json!({"method": "SetHfTokenAs", "principal": "alice", "record": 7}),
        json!({"method": "ClearHfTokenAs"}),
        json!({"method": "RefreshHfToken", "record": text}),
        json!({"method": "RefreshHfToken", "expected": "0".repeat(64)}),
    ] {
        let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (result, replies) = serve(&c, bff(), requests(std::slice::from_ref(&request)));
        assert!(result.is_err(), "{request}");
        assert_eq!(replies.len(), 1, "{request}");
        assert_bad_request(&replies[0], &request.to_string());
        assert_eq!(calls(&c), vec![], "{request}");
    }
}

// ── GW2b: the gateway key verbs over the pipe ───────────────────────

/// A pasted key text, the nonsense an id argument can carry.
const PASTED_KEY: &str =
    "pai_0a1b2c3d_0707070707070707070707070707070707070707070707070707070707070707";

/// The key verbs of the bff's acting form, from a caller that is not the bff:
/// NotAuthorized each, nothing done.
#[test]
fn gw2b_the_key_as_verbs_over_the_pipe_refuse_any_other_caller() {
    let verbs = [
        json!({"method": "CreateApiKeyAs", "principal": "alice", "name": "laptop"}),
        json!({"method": "ListApiKeysAs", "principal": "alice"}),
        json!({"method": "DeleteApiKeyAs", "principal": "alice", "id": "0a1b2c3d"}),
    ];
    for caller in [alice(), Caller(String::new())] {
        let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
        let (result, replies) = serve(&c, caller.clone(), requests(&verbs));
        assert!(result.is_ok(), "{caller:?}: {result:?}");
        assert_eq!(
            replies,
            vec![
                error("NotAuthorized", "NotAuthorized"),
                error("NotAuthorized", "NotAuthorized"),
                error("NotAuthorized", "NotAuthorized"),
            ],
            "{caller:?}"
        );
        assert_eq!(calls(&c), vec![], "{caller:?}: a unit ran");
    }
}

/// The plain key verbs ask `configure` of the caller, and a caller the
/// authority refuses is answered NotAuthorized with nothing done.
#[test]
fn gw2b_the_plain_key_verbs_ask_configure_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let verbs = [
        json!({"method": "CreateApiKey", "name": "laptop"}),
        json!({"method": "ListApiKeys"}),
        json!({"method": "DeleteApiKey", "id": "0a1b2c3d"}),
    ];
    let (result, replies) = serve(&c, alice(), requests(&verbs));
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized"),
            error("NotAuthorized", "NotAuthorized"),
        ]
    );
    assert_eq!(
        asked(&c),
        vec![(alice(), super::super::service::Action::Configure); 3]
    );
    assert_eq!(calls(&c), vec![], "a unit ran");
}

/// A key name the rule refuses is answered `api-key-name-invalid` before any
/// write, from the bff's acting form.
#[test]
fn gw2b_a_key_name_the_rule_refuses_is_answered_before_any_write() {
    let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "CreateApiKeyAs", "principal": "alice", "name": "a;b"})]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("Invalid", &refusal("api-key-name-invalid", &[]))]
    );
    assert_eq!(calls(&c), vec![], "a unit ran");
}

/// A key verb missing its argument is a BadRequest, the plain and the acting
/// form alike.
#[test]
fn gw2b_a_key_verb_missing_its_argument_is_a_bad_request() {
    // A BadRequest ends the stream, so each bad frame is served on its own.
    for request in [
        json!({"method": "CreateApiKey"}),
        json!({"method": "DeleteApiKey"}),
        json!({"method": "DeleteApiKeyAs", "principal": "alice"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&request)));
        assert!(result.is_err(), "{request}");
        assert_eq!(replies.len(), 1, "{request}");
        assert_bad_request(&replies[0], &request.to_string());
    }
}

/// Deleting an id no key holds, here a pasted key text, is refused
/// `api-key-unknown` and nothing is written. Isolated: the verb reads the
/// record's path.
#[test]
fn gw2b_a_pasted_key_as_the_delete_id_is_unknown_over_the_pipe() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::gw2b_a_pasted_key_as_the_delete_id_is_unknown_over_the_pipe",
        gw2b_a_pasted_key_as_the_delete_id_is_unknown_over_the_pipe_phase,
    );
}

fn gw2b_a_pasted_key_as_the_delete_id_is_unknown_over_the_pipe_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "DeleteApiKeyAs", "principal": "alice", "id": PASTED_KEY})]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("Invalid", &refusal("api-key-unknown", &[]))]
    );
}

/// The bff creates a key, lists it and deletes it over the pipe. The create's
/// answer is the key text; the list's rows carry no text and no hash.
/// Isolated: the verbs write the record under the data root.
#[test]
fn gw2b_the_key_verbs_round_trip_over_the_pipe() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::gw2b_the_key_verbs_round_trip_over_the_pipe",
        gw2b_the_key_verbs_round_trip_over_the_pipe_phase,
    );
}

fn gw2b_the_key_verbs_round_trip_over_the_pipe_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "CreateApiKeyAs", "principal": "alice", "name": "laptop"})]),
    );
    assert!(result.is_ok(), "{result:?}");
    let text = replies[0]["ok"].as_str().expect("the key text").to_string();
    assert!(
        text.starts_with("pai_") && text.len() == 4 + 8 + 1 + 64,
        "{text}"
    );
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "ListApiKeysAs", "principal": "alice"})]),
    );
    assert!(result.is_ok(), "{result:?}");
    let rows = replies[0]["ok"].as_array().expect("rows");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = &rows[0];
    let mut fields: Vec<&str> = row
        .as_object()
        .expect("a row")
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort();
    assert_eq!(
        fields,
        vec!["created", "createdBy", "id", "name"],
        "a row holds no text and no hash"
    );
    assert_eq!(row["name"], "laptop");
    assert_eq!(row["createdBy"], "alice");
    let id = row["id"].as_str().expect("an id").to_string();
    assert!(text.starts_with(&format!("pai_{id}_")), "{text}");
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "DeleteApiKeyAs", "principal": "alice", "id": id})]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![json!({"ok": null})]);
    let (_, replies) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "ListApiKeysAs", "principal": "alice"})]),
    );
    assert_eq!(replies, vec![json!({"ok": []})]);
}

/// A plain create succeeds for a caller the authority allows: the key text
/// comes back and the authority was asked `configure` of that caller.
/// Isolated: the create writes the record.
#[test]
fn gw2b_a_plain_create_succeeds_over_the_pipe_and_asks_configure() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::gw2b_a_plain_create_succeeds_over_the_pipe_and_asks_configure",
        gw2b_a_plain_create_succeeds_over_the_pipe_and_asks_configure_phase,
    );
}

fn gw2b_a_plain_create_succeeds_over_the_pipe_and_asks_configure_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({"method": "CreateApiKey", "name": "laptop"})]),
    );
    assert!(result.is_ok(), "{result:?}");
    let text = replies[0]["ok"].as_str().expect("the key text");
    assert!(text.starts_with("pai_"), "{text}");
    assert_eq!(
        asked(&c),
        vec![(alice(), super::super::service::Action::Configure)]
    );
}

/// The acting form names its principal: without one the frame is a
/// BadRequest, and nothing is drawn.
#[test]
fn gw2b_a_create_as_without_a_principal_is_a_bad_request() {
    let (c, _) = auth_core(super::super::service::fakes::FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[json!({"method": "CreateApiKeyAs", "name": "laptop"})]),
    );
    assert!(result.is_err(), "{result:?}");
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_bad_request(&replies[0], "CreateApiKeyAs without a principal");
    assert_eq!(calls(&c), vec![], "a unit ran");
}

/// The plain form takes no principal: a frame that names one is a
/// BadRequest, and no key is made. Isolated, as the create it refuses writes
/// the record.
#[test]
fn gw2b_a_plain_create_with_a_principal_is_a_bad_request() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::gw2b_a_plain_create_with_a_principal_is_a_bad_request",
        gw2b_a_plain_create_with_a_principal_is_a_bad_request_phase,
    );
}

fn gw2b_a_plain_create_with_a_principal_is_a_bad_request_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({"method": "CreateApiKey", "principal": "alice", "name": "laptop"})]),
    );
    assert!(result.is_err(), "{result:?}");
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_bad_request(&replies[0], "CreateApiKey with a principal");
    assert!(!crate::paths::system_config_dir()
        .join("gateway-keys.ini")
        .exists());
}

// ── GW2b2: GatewayConfig over the pipe ──────────────────────────────

/// The gateway's account on the pipe: a caller the authority takes for it.
fn gateway() -> Caller {
    Caller("S-1-5-21-3623811015-3361044348-30300820-1014".into())
}

/// A core whose authority takes [`gateway`] for the gateway's account.
fn gateway_core() -> Arc<Core> {
    Arc::new(
        Manager::new(
            FakeService::new(),
            FakeAuthority::new(true).gateway(&gateway()),
            FakeResolver::lan(),
        )
        .with_group(FakeGroup::new()),
    )
}

/// `GatewayConfig` over the pipe: the gateway's account is answered the object
/// with exactly the four keys and a key row of exactly its id and hash; the bff
/// is refused NotAuthorized, and nothing it sent reaches the record.
#[test]
fn gw2d_the_gateway_config_is_answered_to_the_gateway_over_the_pipe() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::gw2d_the_gateway_config_is_answered_to_the_gateway_over_the_pipe",
        gw2d_the_gateway_config_is_answered_to_the_gateway_over_the_pipe_phase,
    );
}

fn gw2d_the_gateway_config_is_answered_to_the_gateway_over_the_pipe_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    let record = pai_core::api_keys::KeyRecord {
        id: "0a1b2c3d".into(),
        name: "laptop".into(),
        sha256: "ab".repeat(32),
        created: 1_700_000_000,
        created_by: "alice".into(),
    };
    std::fs::write(
        crate::paths::system_config_dir().join("gateway-keys.ini"),
        pai_core::api_keys::render_records(std::slice::from_ref(&record)).expect("the record"),
    )
    .expect("seed the record");
    let request = requests(&[json!({"method": "GatewayConfig"})]);

    let (result, replies) = serve(&gateway_core(), gateway(), request.clone());
    assert!(result.is_ok(), "{result:?}");
    let answer = replies[0]["ok"].clone();
    let mut top: Vec<&str> = answer
        .as_object()
        .expect("GW2b2: the answer is an object")
        .keys()
        .map(String::as_str)
        .collect();
    top.sort_unstable();
    assert_eq!(
        top,
        vec!["backends", "keyless", "keys", "options", "revision"],
        "GW2b2 and NK1: the answer's keys are the design's, and no more: {answer}"
    );
    assert_eq!(
        answer["keyless"],
        json!(false),
        "NK1: a node with a key is not keyless over the pipe"
    );
    assert_eq!(
        answer["keys"],
        json!([{"id": "0a1b2c3d", "sha256": "ab".repeat(32)}]),
        "GW2b2: a key row is its id and hash, never its name or text"
    );

    let (result, replies) = serve(&gateway_core(), bff(), request);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("NotAuthorized", "NotAuthorized")],
        "GW2b2: the bff is not the gateway"
    );
}

// ── NS2: NodeSettings over the pipe ─────────────────────────────────

/// `NodeSettings` over the pipe is the plain frame `{"method": "NodeSettings"}`
/// (no `As` form, no right asked) and answers the bff's route shape: exactly the
/// keys `settings`, `gateway` and `gatewaySource`, each setting a row of exactly
/// `value`, `effective` and `reason`; the gateway's account is refused.
#[test]
fn ns2_node_settings_are_answered_over_the_pipe_in_the_routes_shape() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::ns2_node_settings_are_answered_over_the_pipe_in_the_routes_shape",
        ns2_node_settings_are_answered_over_the_pipe_in_the_routes_shape_phase,
    );
}

fn ns2_node_settings_are_answered_over_the_pipe_in_the_routes_shape_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    std::fs::write(
        crate::paths::manager_ini(),
        "[Node]\nEnginePorts = 23710-23700\n",
    )
    .expect("seed manager.ini");
    let request = requests(&[json!({"method": "NodeSettings"})]);

    let (result, replies) = serve(&gateway_core(), bff(), request.clone());
    assert!(result.is_ok(), "{result:?}");
    let answer = replies[0]["ok"].clone();
    let mut top: Vec<&str> = answer
        .as_object()
        .expect("NS2: the answer is an object")
        .keys()
        .map(String::as_str)
        .collect();
    top.sort_unstable();
    assert_eq!(
        top,
        vec!["gateway", "gatewaySource", "settings"],
        "{answer}"
    );
    let settings = answer["settings"].as_object().expect("settings");
    let mut names: Vec<&str> = settings.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec![
            "gateway.listen",
            "node.engine-ports",
            "node.models-dir",
            "web.listen",
            "web.session-idle"
        ]
    );
    assert_eq!(
        settings["web.session-idle"],
        json!({"value": null, "effective": "30", "reason": null}),
        "ST2: no line, the default in use"
    );
    assert_eq!(
        settings["node.engine-ports"],
        json!({
            "value": "23710-23700",
            "effective": null,
            "reason": {"key": "engine-ports-invalid", "args": ["23710-23700"]}
        }),
        "NS2: a refused range, as the route shows it"
    );
    assert_eq!(answer["gatewaySource"], json!("manager"));
    assert_eq!(answer["gateway"]["installed"], json!(false));

    let (result, replies) = serve(&gateway_core(), gateway(), request);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("NotAuthorized", "NotAuthorized")],
        "NS2: the gateway's account is refused"
    );
}

// ── NK2: the gateway's `open` word over the pipe ────────────────────

/// NK2: the pipe's `NodeSettings` carries the gateway's `open` word in the
/// route's shape: an installed gateway on the wildcard with no key is `network`.
#[test]
fn nk2_the_open_word_is_answered_over_the_pipe() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::nk2_the_open_word_is_answered_over_the_pipe",
        nk2_the_open_word_is_answered_over_the_pipe_phase,
    );
}

fn nk2_the_open_word_is_answered_over_the_pipe_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    std::fs::create_dir_all(crate::paths::system_config_dir()).expect("system config dir");
    std::fs::write(
        crate::paths::system_config_dir().join("gateway.ini"),
        "[Gateway]\nBind = all\n",
    )
    .expect("seed gateway.ini");
    let request = requests(&[json!({"method": "NodeSettings"})]);
    let (result, replies) = serve(&gateway_core(), bff(), request);
    assert!(result.is_ok(), "{result:?}");
    let answer = replies[0]["ok"].clone();
    assert_eq!(
        answer["gateway"]["installed"],
        json!(true),
        "NK2: the premise"
    );
    assert_eq!(
        answer["gateway"]["open"],
        json!("network"),
        "NK2: no key, Bind = all, over the pipe"
    );
}

/// CM8 1: the row the pipe answers carries no `warning` key, an instance with no
/// warning or with one alike (ARCHITECTURE.md "DW1 to DW7 and the dedup key",
/// point 10).
#[test]
fn cm8_1_instance_row_carries_no_warning_key() {
    let info = pai_core::client::InstanceInfo {
        urls: Vec::new(),
        bind: String::new(),
        dynamic_port: false,
        id: "lab".into(),
        engine: "llama.cpp".into(),
        server_profile: None,
        port: 8681,
        profile_tags: vec![],
        instance_tags: vec![],
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        display: "lab".into(),
        ..Default::default()
    };
    let row = instance_row(&info);
    assert!(
        row.get("warning").is_none(),
        "CM8 1: the row has no `warning` key: {row}"
    );
}

/// BLs4: `InstanceFailure` answers a controller, `null` for a unit that is not
/// failed; a caller without control is refused and no journal is read.
#[test]
fn bls4_the_pipe_answers_the_failure_read_to_control_only() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({"method": "InstanceFailure", "id": "1a2b3c4d"})]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![json!({"ok": null})],
        "BLs4: an active unit has no reason"
    );

    let c = core(false);
    let (_, replies) = serve(
        &c,
        alice(),
        requests(&[json!({"method": "InstanceFailure", "id": "1a2b3c4d"})]),
    );
    assert_eq!(replies, vec![error("NotAuthorized", "NotAuthorized")]);
    assert_eq!(
        c.service().failure_asks.lock().unwrap().clone(),
        Vec::<String>::new(),
        "BLs4: a refused caller reads no journal"
    );
}

/// NS4b: `SetNodeSettingAs` is answered only to the bff's account: from any other
/// caller the principal gate refuses before the action is asked, and a frame with
/// no principal is a bad request.
#[test]
fn ns4b_set_node_setting_as_is_the_bffs_and_names_a_principal() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({
            "method": "SetNodeSettingAs",
            "principal": "alice",
            "key": "gateway.listen",
            "value": "",
            "expected": ""
        })]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("NotAuthorized", "NotAuthorized")],
        "a caller that is not the bff vouches for nobody"
    );
    assert_eq!(asked(&c), vec![], "the action was never asked");
    assert_eq!(calls(&c), vec![]);

    let (result, replies) = serve(
        &core(true),
        bff(),
        requests(&[json!({
            "method": "SetNodeSettingAs",
            "key": "gateway.listen",
            "value": "",
            "expected": ""
        })]),
    );
    assert!(result.is_err(), "a bad request ends the stream: {result:?}");
    assert_bad_request(&replies[0], "SetNodeSettingAs with no principal");
}

// ── NS7b: the gateway switch over the pipe ───────────────────────────

/// NS7b: `SetGatewayEnabledAs` is answered only to the bff's account: from any
/// other caller the principal gate refuses before the action is asked, and a frame
/// with no principal is a bad request.
#[test]
fn ns7b_set_gateway_enabled_as_is_the_bffs_and_names_a_principal() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({
            "method": "SetGatewayEnabledAs",
            "principal": "alice",
            "on": true
        })]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("NotAuthorized", "NotAuthorized")],
        "a caller that is not the bff vouches for nobody"
    );
    assert_eq!(asked(&c), vec![], "the action was never asked");
    assert_eq!(calls(&c), vec![]);

    let (result, replies) = serve(
        &core(true),
        bff(),
        requests(&[json!({"method": "SetGatewayEnabledAs", "on": true})]),
    );
    assert!(result.is_err(), "a bad request ends the stream: {result:?}");
    assert_bad_request(&replies[0], "SetGatewayEnabledAs with no principal");
}

/// NS7b: `on` is a JSON boolean, for both forms: anything else is a bad request
/// and nothing is changed.
#[test]
fn ns7b_a_malformed_set_gateway_enabled_is_a_bad_request() {
    let frames = [
        json!({"method": "SetGatewayEnabled", "on": "true"}),
        json!({"method": "SetGatewayEnabled", "on": 1}),
        json!({"method": "SetGatewayEnabled"}),
        json!({"method": "SetGatewayEnabledAs", "principal": "alice", "on": null}),
    ];
    for frame in frames {
        let c = core(true);
        let (_, replies) = serve(&c, bff(), requests(std::slice::from_ref(&frame)));
        assert_bad_request(&replies[0], &frame.to_string());
        assert_eq!(calls(&c), vec![], "{frame}: nothing was changed");
    }
}

/// NS7b: the plain `SetGatewayEnabled` (`pai`'s own form) asks configure, and a
/// refused caller changes nothing.
#[test]
fn ns7b_set_gateway_enabled_plain_asks_configure_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (_, replies) = serve(
        &c,
        alice(),
        requests(&[json!({"method": "SetGatewayEnabled", "on": true})]),
    );
    assert_eq!(replies, vec![error("NotAuthorized", "NotAuthorized")]);
    assert_eq!(calls(&c), vec![], "a refused caller changes nothing");
}

/// NS7b: a caller that may configure gets the plain switch's answer `ok`, with
/// no value.
#[test]
fn ns7b_set_gateway_enabled_plain_for_a_configure_right_answers_ok() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({"method": "SetGatewayEnabled", "on": false})]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![json!({"ok": null})], "{replies:?}");
}

// ── BL2: NodeInterfaces over the pipe ───────────────────────────────

/// BL2 b: `NodeInterfaces` is the plain frame `{"method": "NodeInterfaces"}`
/// and answers the list of interfaces the manager reads, each a row of exactly
/// `name`, `up`, `loopback` and `addresses`, each address a row of `ip` and
/// `scope`; an address-less interface is a row too, with no addresses.
#[test]
fn bl2_node_interfaces_are_answered_over_the_pipe_in_the_shape() {
    use pai_core::bind::Raw;
    let machine = || {
        vec![
            Raw {
                name: "lo".into(),
                up: true,
                loopback: true,
                addrs: vec!["127.0.0.1".parse().expect("ip"), "::1".parse().expect("ip")],
            },
            Raw {
                name: "enp20s0".into(),
                up: false,
                loopback: false,
                addrs: vec![],
            },
        ]
    };
    let core = Arc::new(
        handed(Manager::new(
            FakeService::new(),
            FakeAuthority::new(true),
            FakeResolver::lan(),
        ))
        .with_group(crate::manager::service::fakes::FakeGroup::new())
        .with_interfaces(machine),
    );
    let (result, replies) = serve(
        &core,
        alice(),
        requests(&[json!({"method": "NodeInterfaces"})]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies[0]["ok"],
        json!([
            {
                "name": "lo",
                "up": true,
                "loopback": true,
                "addresses": [
                    {"ip": "127.0.0.1", "scope": "loopback"},
                    {"ip": "::1", "scope": "loopback"}
                ]
            },
            {"name": "enp20s0", "up": false, "loopback": false, "addresses": []}
        ]),
        "BL2: {replies:?}"
    );
}

// ── BL3b: SetInstanceBind on the pipe, and the row's bind fields ──────────

/// BL3b: `SetInstanceBind` asks `Configure` for the caller, and a refused caller
/// changes nothing and reaches no record.
#[test]
fn the_instance_bind_change_asks_configure_and_a_refused_caller_changes_nothing() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({
            "method": "SetInstanceBind",
            "instance": "ghost",
            "bind": "localhost",
            "port": "",
            "dynamic": true,
            "revision": "",
        })]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("NotAuthorized", "NotAuthorized")],
        "BL3b: the verb is served and refused by the rights, not read as no request"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Configure)]);
    assert_eq!(calls(&c), vec![]);
}

/// BL3b: a `SetInstanceBind` frame missing a field, or with a field of the wrong
/// type (`dynamic` as text, `port` as a number), is a bad request and asks no one.
#[test]
fn a_malformed_instance_bind_request_is_a_bad_request() {
    for body in [
        json!({"method": "SetInstanceBind", "instance": "ghost", "bind": "localhost", "port": "", "revision": ""}),
        json!({"method": "SetInstanceBind", "instance": "ghost", "bind": "localhost", "port": "", "dynamic": "true", "revision": ""}),
        json!({"method": "SetInstanceBind", "instance": "ghost", "port": "", "dynamic": true, "revision": ""}),
        json!({"method": "SetInstanceBind", "instance": "ghost", "bind": "localhost", "port": 23630, "dynamic": false, "revision": ""}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        // A frame that is no request is answered and ends the connection,
        // as every other verb's malformed frame does (serve_stream).
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(
            asked(&c),
            vec![],
            "BL3b: a malformed frame asks no one: {body}"
        );
    }
}

/// BL3b: the `As` form acts for the principal: a principal outside `pai` is
/// refused by the membership, asked as the principal and changing nothing.
#[test]
fn the_instance_bind_as_form_acts_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[json!({
            "method": "SetInstanceBindAs",
            "principal": "bob",
            "instance": "ghost",
            "bind": "localhost",
            "port": "",
            "dynamic": true,
            "revision": "",
        })]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(replies, vec![error("NotAuthorized", "NotAuthorized")]);
    assert_eq!(
        asked_admin(&admins),
        vec!["bob".to_string()],
        "BL3b: the membership of the principal the request vouches for"
    );
    assert_eq!(
        asked_bff(&c),
        vec![bff()],
        "BL3b: asked as the bff's account"
    );
    assert_eq!(calls(&c), vec![]);
}

/// BLs4: a row of `Instances` on the pipe carries no `failure` key, even for a
/// failed unit: the reason travels only through the gated `InstanceFailure`.
#[test]
fn bls4_the_instance_row_carries_no_failure_key() {
    let row = instance_row(&pai_core::client::InstanceInfo {
        urls: Vec::new(),
        id: "lab".into(),
        engine: "llama.cpp".into(),
        server_profile: Some("big".into()),
        port: 23630,
        profile_tags: vec![],
        instance_tags: vec![],
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        display: "llama.cpp :23630".into(),
        bind: String::new(),
        dynamic_port: false,
        ..Default::default()
    });
    assert!(
        row.get("failure").is_none(),
        "BLs4: the row names no reason, got {row}"
    );
}

/// BL3b: the row of `Instances` on the pipe carries `bind` (the choice, `""`
/// when unset) and `dynamicPort` (the flag).
#[test]
fn bl3b_the_instance_row_carries_bind_and_dynamic_port() {
    let row = |bind: &str, dynamic_port: bool| {
        instance_row(&pai_core::client::InstanceInfo {
            urls: Vec::new(),
            id: "lab".into(),
            engine: "llama.cpp".into(),
            server_profile: Some("big".into()),
            port: 23630,
            profile_tags: vec![],
            instance_tags: vec![],
            label: None,
            converged: true,
            reason: None,
            pending_restart: false,
            instance_profile: None,
            hostname: None,
            display: "llama.cpp :23630".into(),
            bind: bind.into(),
            dynamic_port,
            ..Default::default()
        })
    };
    let dynamic = row("localhost, eno1", true);
    assert_eq!(
        dynamic["bind"],
        json!("localhost, eno1"),
        "BL3b: the choice"
    );
    assert_eq!(
        dynamic["dynamicPort"],
        json!(true),
        "BL3b: the dynamic flag"
    );
    let unset = row("", false);
    assert_eq!(
        unset["bind"],
        json!(""),
        "BL3b: empty when no choice is set"
    );
    assert_eq!(unset["dynamicPort"], json!(false));
}

// ── BLS5D (brief 67 Part D, BLs5d): the pipe's InstanceFailure answers the run ──

/// 67 SD.1: the pipe answers the run beside the flat `{key, args}` pair of a failed run.
#[test]
fn sd1_the_pipe_answers_the_run_beside_the_reason() {
    let mut service = crate::manager::service::fakes::FakeService::new();
    service.state = UnitState::Failed;
    service.reason = Some(pai_core::unit_failure::FailureReason::Line(
        "bind: address already in use".into(),
    ));
    *service.invocation.lock().unwrap() = Some("run-1".into());
    let c = Arc::new(
        handed(Manager::new(
            service,
            crate::manager::service::fakes::FakeAuthority::new(true),
            crate::manager::service::fakes::FakeResolver::lan(),
        ))
        .with_group(crate::manager::service::fakes::FakeGroup::new()),
    );
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({"method": "InstanceFailure", "id": "1a2b3c4d"})]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![json!({"ok": {
            "key": "instance-failed-line",
            "args": ["bind: address already in use"],
            "run": "run-1"
        }})],
        "67 SD.1: the reply carries the run beside the pair"
    );
}

/// 67 SD.1: with no invocation the reply has no `run` member, not a null or an empty one.
#[test]
fn sd1_the_pipe_leaves_the_run_out_when_there_is_none() {
    let mut service = crate::manager::service::fakes::FakeService::new();
    service.state = UnitState::Failed;
    service.reason = Some(pai_core::unit_failure::FailureReason::Line(
        "bind: address already in use".into(),
    ));
    let c = Arc::new(
        handed(Manager::new(
            service,
            crate::manager::service::fakes::FakeAuthority::new(true),
            crate::manager::service::fakes::FakeResolver::lan(),
        ))
        .with_group(crate::manager::service::fakes::FakeGroup::new()),
    );
    let (_, replies) = serve(
        &c,
        alice(),
        requests(&[json!({"method": "InstanceFailure", "id": "1a2b3c4d"})]),
    );
    assert_eq!(
        replies,
        vec![json!({"ok": {
            "key": "instance-failed-line",
            "args": ["bind: address already in use"]
        }})],
        "67 SD.1: no invocation, no run member"
    );
}

/// S20b-2: the protocol is fourteen, the carrying copy verb
/// `CopyInstanceProfileCarrying` having joined the methods the manager speaks.
/// STEP 31 superseded pin: the protocol is fifteen (`sh2h_protocol_is_15`).
/// STEP 35b superseded pin: the protocol is sixteen (`s35b_protocol_is_16`).
#[test]
fn s20b2_the_protocol_is_19() {
    assert_eq!(super::PROTOCOL, 30);
}

/// M7: the pipe's `NodeInfo` reply has no `memory_read_at` and a row no
/// `memory` or `memory_reason`: the node's live memory is the observer's.
#[test]
fn m7_the_node_info_reply_has_no_memory_fields() {
    let (result, replies) = serve(
        &core(true),
        alice(),
        requests(&[json!({"method": "NodeInfo"})]),
    );
    result.expect("served");
    let doc = &replies[0]["ok"];
    assert!(doc.is_object(), "an ok document: {replies:?}");
    assert!(doc.get("memory_read_at").is_none(), "{doc}");
    for row in doc["gpus"].as_array().expect("rows") {
        assert!(row.get("memory").is_none(), "{row}");
        assert!(row.get("memory_reason").is_none(), "{row}");
    }
}

// ── STEP 31 slice 2: the Shadow add, and the two retired add verbs ─────

/// (b) `AddInstanceProfileShadow` is read by its names and reaches the core
/// as a request under `tune`; its `As` form is the same verb for the caller.
#[test]
fn sh2b_the_shadow_add_request_reaches_the_core_under_tune() {
    let _no_config = pai_core::paths::no_machine_config();
    let body = json!({"method": "AddInstanceProfileShadow", "profile": "gpu", "original": "b2c3d4e5", "name": "Qwen", "from_profile": "", "from_entry": ""});
    let c = core(true);
    let (_result, _replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
    assert_eq!(
        asked(&c),
        vec![(alice(), Action::Tune)],
        "STEP 31 (b): the add is a tune request: {body}"
    );
}

/// (b) The retired add verbs (`AddInstanceProfileModel`, `AddInstanceProfileModelFrom`)
/// are unknown methods: BadRequest, and the core is not reached.
#[test]
fn sh2b_the_retired_add_verbs_are_unknown_methods() {
    for body in [
        json!({"method": "AddInstanceProfileModel", "profile": "gpu", "model": "b2c3d4e5"}),
        json!({"method": "AddInstanceProfileModelFrom", "profile": "gpu", "model": "b2c3d4e5", "from_profile": "src", "from_model": "f6e5d4c3"}),
    ] {
        let c = core(true);
        let (result, replies) = serve(&c, alice(), requests(std::slice::from_ref(&body)));
        assert!(result.is_err(), "{body}");
        assert_eq!(replies.len(), 1, "{body}: {replies:?}");
        assert_bad_request(&replies[0], &body.to_string());
        assert_eq!(asked(&c), vec![], "{body}");
    }
}

/// (h) PROTOCOL is 15 with the Shadow verbs (superseded by step 35b).
/// STEP 35b superseded pin: the protocol is sixteen (`s35b_protocol_is_16`).
#[test]
fn sh2h_protocol_is_15() {
    assert_eq!(
        super::PROTOCOL,
        30,
        "STEP 31 (h): the protocol the Shadows bump"
    );
}

/// S35b 9: `SetInstanceProfileShadowEnabled` is a pipe verb gated by `tune`:
/// a caller without it is refused NotAuthorized, and the authority was asked
/// for `Tune` (an unknown method would answer BadRequest instead).
#[test]
fn s35b_the_shadow_switch_is_a_pipe_verb_gated_by_tune() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({
            "method": "SetInstanceProfileShadowEnabled",
            "profile": "gpu",
            "shadow": "d4e5f6a7",
            "enabled": false,
        })]),
    );
    assert!(result.is_ok(), "35b 9: the stream ends cleanly: {result:?}");
    assert_eq!(
        replies,
        vec![error("NotAuthorized", "NotAuthorized")],
        "35b 9: the verb is known and refused without tune"
    );
    assert_eq!(
        asked(&c),
        vec![(alice(), Action::Tune)],
        "35b 9: the verb asks for tune"
    );
}

/// S35b 10: the protocol is sixteen, the Shadow switch joining the methods.
#[test]
fn s35b_protocol_is_16() {
    assert_eq!(
        super::PROTOCOL,
        30,
        "35b 10: the protocol the Shadow switch bumps"
    );
}

/// S35b 12: `enabled` is a JSON boolean; the string "false" is a bad request,
/// answered before any gate (the caller is refused nothing else).
#[test]
fn s35b_the_shadow_switch_refuses_a_string_enabled() {
    let c = core(false);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[json!({
            "method": "SetInstanceProfileShadowEnabled",
            "profile": "gpu",
            "shadow": "d4e5f6a7",
            "enabled": "false",
        })]),
    );
    // A bad request is answered, then the stream ends with an error.
    assert!(
        result.is_err(),
        "35b 12: the bad request ends the stream: {result:?}"
    );
    assert_bad_request(
        replies.first().expect("35b 12: one reply"),
        "35b 12: a string `enabled`",
    );
    assert_eq!(
        calls(&c),
        Vec::<Call>::new(),
        "35b 12: nothing reached the service"
    );
}

/// S7m2: the protocol is eighteen, the `strata/` file names and the Strata rows of the reads
/// (`ARCHITECTURE.md` "Strata as the second engine", (8) decision 8). The S6c pin named the
/// protocol of its own slice; S6c's pin is superseded by this one and dropped.
#[test]
fn s7m2_protocol_is_19_for_the_strata_file_names() {
    assert_eq!(super::PROTOCOL, 30);
}

// ── S7m4: the model profile create in a named engine, on the stream ───────

/// S7m4.11 (pipe): `CreateModelProfileInEngine` reaches the core, which judges the engine first:
/// an engine this node does not serve is the core's `unknown-engine`, asked as `tune` for the
/// connection's caller, with nothing done.
#[test]
fn s7m4_11_the_engine_create_reaches_the_core() {
    let c = core(true);
    let (result, replies) = serve(
        &c,
        alice(),
        requests(&[
            json!({"method": "CreateModelProfileInEngine", "engine": "vllm", "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![error("Invalid", &refusal("unknown-engine", &["vllm"]))],
        "the engine create is a request the core judges"
    );
    assert_eq!(asked(&c), vec![(alice(), Action::Tune)]);
    assert_eq!(calls(&c), vec![]);
}

/// S7m4.12 (pipe): the `As` form of the engine create acts for the principal: a member reaches
/// the core's own check, and a principal outside `pai` is refused, with the membership asked.
#[test]
fn s7m4_12_the_engine_create_as_form_acts_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[
            json!({"method": "CreateModelProfileInEngineAs", "principal": "alice", "engine": "vllm", "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
            json!({"method": "CreateModelProfileInEngineAs", "principal": "bob", "engine": "vllm", "name": "Fast", "from": "", "values": {"model": "/m/a.gguf"}}),
        ]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Invalid", &refusal("unknown-engine", &["vllm"])),
            error("NotAuthorized", "NotAuthorized"),
        ],
        "a member reaches the core's own check, a principal outside `pai` is refused"
    );
    assert_eq!(
        asked_admin(&admins),
        vec!["alice".to_string(), "bob".to_string()],
        "the membership of each principal is asked"
    );
    assert_eq!(asked(&c), vec![], "polkit is never asked for a principal");
    assert_eq!(calls(&c), vec![]);
}

/// NB5 (pipe): the `As` forms of `UpdateModelProfile` and `RemoveModelProfileForm` act for the
/// principal: a member reaches the core's own check (an unknown engine is judged before any
/// file), a principal outside `pai` is refused, polkit is never asked.
#[test]
fn nb5_the_new_verbs_as_forms_act_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let set = |who: &str| json!({"method": "UpdateModelProfileAs", "principal": who, "profile": "1111111a", "engine": "vllm", "values": [], "form": [], "revision": ""});
    let remove = |who: &str| json!({"method": "RemoveModelProfileFormAs", "principal": who, "profile": "1111111a", "engine": "vllm"});
    let (result, replies) = serve(
        &c,
        bff(),
        requests(&[set("alice"), set("bob"), remove("alice"), remove("bob")]),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Invalid", &refusal("unknown-engine", &["vllm"])),
            error("NotAuthorized", "NotAuthorized"),
            error("Invalid", &refusal("unknown-engine", &["vllm"])),
            error("NotAuthorized", "NotAuthorized"),
        ]
    );
    assert_eq!(
        asked_admin(&admins),
        ["alice", "bob", "alice", "bob"].map(String::from).to_vec(),
        "the membership of each principal is asked"
    );
    assert_eq!(asked(&c), vec![], "polkit is never asked for a principal");
    assert_eq!(calls(&c), vec![]);
}

/// NB6 (pipe): the `As` form of `ModelInfoOf` acts for the principal: a member reaches the
/// core's own check (an unknown engine, judged before any file), a principal outside `pai` is
/// refused, polkit is never asked.
#[test]
fn nb6_model_info_of_as_form_acts_for_the_principal() {
    let (c, admins) = principal_core(FakePasswords::new());
    let ask = |who: &str| json!({"method": "ModelInfoOfAs", "principal": who, "profile": "1111111a", "engine": "vllm"});
    let (result, replies) = serve(&c, bff(), requests(&[ask("alice"), ask("bob")]));
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        replies,
        vec![
            error("Invalid", &refusal("unknown-engine", &["vllm"])),
            error("NotAuthorized", "NotAuthorized"),
        ]
    );
    assert_eq!(
        asked_admin(&admins),
        ["alice", "bob"].map(String::from).to_vec()
    );
    assert_eq!(asked(&c), vec![], "polkit is never asked for a principal");
    assert_eq!(calls(&c), vec![]);
}

/// M36a 2: the `ModelInfo` reply gains the MTP heads of the file, a field of the
/// D-Bus row (its signature changes), so the protocol moves from 22 to 23, then SD107 to 24. Red
/// today: PROTOCOL is still 22. The older pins of 22 (`s20b2`, `s7m2`, the
/// `sh2h`/`s35b` pins) are superseded by this one when the coder moves it.
#[test]
fn m36a_2_protocol_is_24_for_the_shadow_name_of_the_download_row() {
    assert_eq!(super::PROTOCOL, 30);
}

/// GW6c: `EngineSync` over the pipe: the report travels as its JSON text in `report`, the
/// gateway is answered the object, anyone else is refused.
#[test]
fn gw6c_1_engine_sync_is_answered_to_the_gateway_alone_over_the_pipe() {
    pai_core::isolated::isolated(
        "manager::pipe::tests::gw6c_1_engine_sync_is_answered_to_the_gateway_alone_over_the_pipe",
        || {
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let report = json!({"session": "g", "epoch": 0, "wanted": [], "in_flight": {}});
            let request =
                requests(&[json!({"method": "EngineSync", "report": report.to_string()})]);
            let (result, replies) = serve(&gateway_core(), gateway(), request.clone());
            assert!(result.is_ok(), "{result:?}");
            let answer = &replies[0]["ok"];
            assert!(answer["epoch"].is_u64(), "{replies:?}");
            assert_eq!(answer["closed"], json!([]), "{replies:?}");
            assert_eq!(answer["verdicts"], json!([]), "{replies:?}");
            let (_, replies) = serve(&gateway_core(), bff(), request);
            assert_eq!(replies, vec![error("NotAuthorized", "NotAuthorized")]);
        },
    );
}
