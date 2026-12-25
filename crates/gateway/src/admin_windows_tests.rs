//! GW8e: the admin pipe (ARCHITECTURE.md, "The gateway on Windows (GW8)", 9). Every pipe
//! has a name of the test's own, open to this account; the service's own descriptor is pinned.

use super::{pipe_sddl, serve};
use crate::{Gateway, LogSink, Shared};
use pai_core::client::pipe::{pipe_owner, read_frame, write_frame, CLIENT_ACCESS};
use pai_core::client::timed_pipe::TimedPipe;
use serde_json::{json, Value};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const LONG: Duration = Duration::from_secs(20);
const EVERYONE: &str = "D:(A;;GA;;;WD)";

struct NullLog;

impl LogSink for NullLog {
    fn line(&self, _line: &str) {}
}

fn shared() -> Arc<Shared> {
    Gateway::new(Arc::new(NullLog)).shared.clone()
}

fn name(test: &str) -> PathBuf {
    format!(r"\\.\pipe\pai-test-gateway-{test}-{}", std::process::id()).into()
}

/// A client whose reads have a bound, over a pipe of this account's.
fn connect(name: &std::path::Path) -> TimedPipe {
    let plain = std::fs::OpenOptions::new()
        .access_mode(CLIENT_ACCESS)
        .open(name)
        .expect("open");
    let owner = pipe_owner(&plain).expect("the owner");
    drop(plain);
    TimedPipe::connect(name.to_str().unwrap(), &owner, LONG).expect("connect")
}

fn send(pipe: &mut TimedPipe, request: &Value) {
    write_frame(pipe, request.to_string().as_bytes()).expect("write");
}

fn frame(pipe: &mut TimedPipe) -> Value {
    let body = read_frame(pipe).expect("read").expect("a frame");
    serde_json::from_slice(&body).expect("JSON")
}

/// Each client in turn gets its one whole answer: the name stays, whoever was served.
#[tokio::test(flavor = "multi_thread")]
async fn gw8e_each_client_gets_its_answer_over_the_pipe() {
    let name = name("answers");
    let _task = serve(name.clone(), shared(), EVERYONE).await.unwrap();
    for (request, answer) in [
        (json!({"read": "routes"}), "not-ready"),
        (json!({"read": "keys"}), "unknown-read"),
    ] {
        let mut pipe = connect(&name);
        send(&mut pipe, &request);
        assert_eq!(frame(&mut pipe), json!({"error": answer, "done": true}));
    }
}

/// The traffic stream: a snapshot at once, another at a change.
#[tokio::test(flavor = "multi_thread")]
async fn gw8e_the_traffic_streams_over_the_pipe() {
    let (name, shared) = (name("traffic"), shared());
    let _task = serve(name.clone(), shared.clone(), EVERYONE).await.unwrap();
    let mut pipe = connect(&name);
    send(&mut pipe, &json!({"read": "traffic"}));
    assert_eq!(frame(&mut pipe)["traffic"], json!([]));
    shared.traffic.listed();
    assert_eq!(frame(&mut pipe)["traffic"][0]["answered"], 1);
}

/// A name another process serves already is a failure, not a second server.
#[tokio::test(flavor = "multi_thread")]
async fn gw8e_a_name_already_served_is_refused() {
    let name = name("taken");
    let _task = serve(name.clone(), shared(), EVERYONE).await.unwrap();
    assert!(serve(name, shared(), EVERYONE).await.is_err());
}

/// The gateway's account owns the pipe, which only its own token may say; the bff's
/// account has the client's rights; no administrator and no user has any.
#[tokio::test]
async fn gw8e_the_service_s_pipe_lets_the_bff_alone_in() {
    let gateway = "S-1-5-80-2204959170-1039471563-1536988270-1261409399-75162194";
    let bff = "S-1-5-80-4088784262-1422927641-1363593751-33154763-2531830098";
    assert_eq!(
        pipe_sddl(),
        format!("O:{gateway}D:P(D;;GA;;;NU)(A;;GA;;;{gateway})(A;;{CLIENT_ACCESS:#x};;;{bff})")
    );
    assert!(serve(name("owner"), shared(), &pipe_sddl()).await.is_err());
}
