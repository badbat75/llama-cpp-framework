//! LT1 (ARCHITECTURE.md, "The live traffic of each path"): the requests under way per
//! path, model and backend, streamed as whole snapshots on the admin socket. The gateway
//! is run by `serve_set`, so every test goes through the listener and the socket. Every
//! wait is for a condition, with a bound.

#![cfg(unix)]

mod common;

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::relay::{json_answer, Script, Upstream};
use common::*;
use pai_core::bind::Interface;
use pai_core::client::GatewayBackend;
use pai_gateway::run::{serve_set, Cadence, Net};
use pai_gateway::{LogSink, Source};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};
use tokio::sync::{oneshot, Notify};

const WAIT: Duration = Duration::from_secs(10);
const STARTS: u32 = 5;
type Ended = Result<(), (i32, String)>;
const CHAT: &str = "/v1/chat/completions";
const EMBEDDINGS: &str = "/v1/embeddings";
const MODELS: &str = "/v1/models";
const A: &str = "llama.cpp-0000000a";
const B: &str = "llama.cpp-0000000b";
const ALPHA: &[(&str, &str)] = &[("alpha", "p1")];
const PHASES: [&str; 6] = [
    "queued",
    "receiving",
    "held",
    "reading",
    "working",
    "answering",
];

struct Node {
    addr: SocketAddr,
    admin: PathBuf,
    key: Drawn,
    source: Arc<FakeSource>,
    stop: Option<oneshot::Sender<()>>,
    _dir: tempfile::TempDir,
}

/// A running gateway over `rows`, with `ini` lines added to `[Gateway]`, served once
/// its `routes` read lists `listed`.
async fn node(rows: Vec<GatewayBackend>, ini: &str, listed: &[&str]) -> Node {
    node_for(rows, ini, listed, true).await
}

async fn node_for(rows: Vec<GatewayBackend>, ini: &str, listed: &[&str], own: bool) -> Node {
    // The port is free when chosen, not reserved: another socket may take it
    // before the gateway binds it, which ends the service. Then start again.
    let mut ended = None;
    for _ in 0..STARTS {
        match start(rows.clone(), ini, listed, own).await {
            Ok(node) => return node,
            Err(end) => ended = Some(end),
        }
    }
    panic!("the gateway did not start: {ended:?}");
}

/// One start over a chosen port; `Err` with the service's end when it ended.
async fn start(
    rows: Vec<GatewayBackend>,
    ini: &str,
    listed: &[&str],
    own: bool,
) -> Result<Node, Ended> {
    let dir = tempfile::tempdir().unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let admin = dir.path().join("admin.sock");
    let path = dir.path().join("gateway.ini");
    std::fs::write(
        &path,
        format!("[Gateway]\nBind = lo-test\nPort = {port}\n{ini}"),
    )
    .unwrap();
    let uid = std::fs::metadata(dir.path()).unwrap().uid() + u32::from(!own);
    let lo = Interface {
        name: "lo-test".to_string(),
        addrs: vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
    };
    let (tick, ticks) = tokio::sync::mpsc::unbounded_channel();
    let net = Net {
        interfaces: Box::new(move || {
            let _keep = &tick;
            vec![lo.clone()]
        }),
        ticks,
        admin_path: Some(admin.clone()),
        bff_uid: Arc::new(move || Some(uid)),
    };
    let key = drawn("c4d5e6f7", 0xa1);
    let source = Arc::new(FakeSource::answering(config(&[&key], rows)));
    let log = Arc::new(Memory::default());
    let sink: Arc<dyn LogSink> = log;
    let (stop, stopped) = oneshot::channel::<()>();
    let dynamic: Arc<dyn Source> = source.clone();
    let cadence = Cadence {
        pull: Duration::from_millis(10),
        pull_bound: Duration::from_secs(1),
        probe: Duration::from_millis(10),
        stop_grace: Duration::from_millis(100),
    };
    let serving = tokio::spawn(serve_set(path, dynamic, sink, cadence, net, async {
        let _ = stopped.await;
    }));
    let node = Node {
        addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
        admin,
        key,
        source,
        stop: Some(stop),
        _dir: dir,
    };
    let deadline = Instant::now() + WAIT;
    loop {
        if serving.is_finished() {
            return Err(serving.await.expect("the service's task"));
        }
        if TcpStream::connect(node.addr).await.is_ok() {
            if !own {
                return Ok(node);
            }
            // `{"error":"not-ready"}` before the first pull has no `available`.
            if let Some(routes) = node.routes().await {
                if let Some(available) = routes["available"].as_array() {
                    if listed.iter().all(|name| available.contains(&json!(name))) {
                        return Ok(node);
                    }
                }
            }
        }
        assert!(Instant::now() < deadline, "the gateway did not come up");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// One frame of the admin socket, `None` when it closed.
async fn read_frame(stream: &mut UnixStream) -> Option<Value> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).await.ok()?;
    let mut body = vec![0u8; u32::from_le_bytes(len) as usize];
    stream.read_exact(&mut body).await.ok()?;
    Some(serde_json::from_slice(&body).expect("a JSON frame"))
}

struct Watcher(UnixStream);

impl Watcher {
    /// The next frame that is not a heartbeat, `None` when the stream ended.
    async fn next(&mut self) -> Option<Value> {
        loop {
            let frame = tokio::time::timeout(WAIT, read_frame(&mut self.0))
                .await
                .expect("no frame within the bound")?;
            if frame.get("heartbeat").is_none() {
                return Some(frame);
            }
        }
    }

    /// The first frame, from the next one on, that satisfies `ok`.
    async fn until(&mut self, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let mut last = Value::Null;
        let found = tokio::time::timeout(WAIT, async {
            loop {
                let frame = self.next().await.expect("the stream ended");
                assert!(frame["traffic"].is_array(), "not a traffic frame: {frame}");
                if ok(&frame) {
                    return frame;
                }
                last = frame;
            }
        })
        .await;
        match found {
            Ok(frame) => frame,
            Err(_) => panic!("never {what}; the last frame: {last}"),
        }
    }
}

impl Node {
    async fn read(&self, what: &str) -> Option<UnixStream> {
        let mut stream = UnixStream::connect(&self.admin).await.ok()?;
        let body = json!({ "read": what }).to_string();
        let mut frame = u32::try_from(body.len()).unwrap().to_le_bytes().to_vec();
        frame.extend_from_slice(body.as_bytes());
        stream.write_all(&frame).await.ok()?;
        Some(stream)
    }

    async fn routes(&self) -> Option<Value> {
        let mut stream = self.read("routes").await?;
        tokio::time::timeout(WAIT, read_frame(&mut stream))
            .await
            .ok()?
    }

    async fn watch(&self) -> Watcher {
        Watcher(self.read("traffic").await.expect("the admin socket"))
    }

    /// A client's connection that has sent the head of a `POST` and `sent` bytes of
    /// `body`. Dropping it is the client hanging up.
    async fn post_part(&self, path: &str, body: &str, sent: usize) -> TcpStream {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: gateway\r\nAuthorization: Bearer {}\r\nUser-Agent: agent-secret-ua\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.key.text,
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(&body.as_bytes()[..sent]).await.unwrap();
        stream
    }

    async fn post(&self, path: &str, body: &str) -> TcpStream {
        self.post_part(path, body, body.len()).await
    }

    /// A whole request: the answer's status line.
    async fn answered(&self, path: &str, body: &str) -> String {
        answer_of(self.post(path, body).await).await
    }
}

async fn answer_of(mut stream: TcpStream) -> String {
    let mut response = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut response))
        .await
        .expect("no answer within the bound")
        .unwrap();
    String::from_utf8_lossy(&response)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

fn body(model: &str, stream: bool) -> String {
    json!({"model": model, "stream": stream, "messages": [{"role": "user", "content": "prompt-secret"}]})
        .to_string()
}

fn rows(frame: &Value) -> &Vec<Value> {
    frame["traffic"].as_array().expect("traffic")
}

/// The sum of `field` over the rows of `path`.
fn sum(frame: &Value, path: &str, field: &str) -> u64 {
    rows(frame)
        .iter()
        .filter(|row| row["path"] == path)
        .map(|row| {
            row[field]
                .as_u64()
                .unwrap_or_else(|| panic!("{field}: {row}"))
        })
        .sum()
}

/// The sum of `field` over the rows of `path`, `model` and `backend`.
fn at(frame: &Value, path: &str, model: Value, backend: Value, field: &str) -> u64 {
    rows(frame)
        .iter()
        .filter(|r| r["path"] == path && r["model"] == model && r["backend"] == backend)
        .map(|r| r[field].as_u64().unwrap_or_else(|| panic!("{field}: {r}")))
        .sum()
}

/// Exactly one request under way, in `phase`, on the row of `path`, `model`, `backend`.
fn only(frame: &Value, path: &str, model: Value, backend: Value, phase: &str) -> bool {
    let total: u64 = PHASES.iter().map(|p| sum(frame, path, p)).sum();
    total == 1 && at(frame, path, model, backend, phase) == 1
}

fn idle(frame: &Value) -> bool {
    rows(frame)
        .iter()
        .all(|row| PHASES.iter().all(|p| row[*p] == 0))
}

fn row(name: &str, up: &Upstream, models: &[(&str, &str)]) -> GatewayBackend {
    backend(name, up.addr, "running", models)
}

fn gated(release: &Arc<Notify>) -> Script {
    Script::Gated {
        release: release.clone(),
        status: 200,
        body: br#"{"ok":true}"#.to_vec(),
    }
}

/// A stream that sends `first` and stays open.
fn open_stream(first: &str, release: &Arc<Notify>) -> Script {
    Script::Stream {
        first: first.as_bytes().to_vec(),
        rest: b"data: end\n\n".to_vec(),
        release: release.clone(),
    }
}

/// A gateway with one running backend `A` that serves `alpha` as `script` says.
async fn one(script: Script, ini: &str) -> (Node, Upstream) {
    let up = Upstream::start(&["alpha"], script).await;
    let node = node(vec![row(A, &up, ALPHA)], ini, &["alpha"]).await;
    (node, up)
}

/// A gateway whose only backend is stopped and startable: a request is held.
async fn holding() -> Node {
    let mut row = backend(A, refused_address().await, "stopped", ALPHA);
    row.startable = true;
    node(vec![row], "", &[]).await
}

#[tokio::test]
async fn lt1_the_first_frame_of_an_idle_gateway_has_no_row() {
    let (node, _up) = one(json_answer("{}"), "").await;
    let frame = node.watch().await.next().await.expect("a frame");
    assert_eq!(frame["traffic"], json!([]), "{frame}");
}

#[tokio::test]
async fn lt1_a_body_being_read_is_receiving_and_a_hang_up_ends_it() {
    let (node, _up) = one(json_answer("{}"), "").await;
    let mut watcher = node.watch().await;
    let body = body("alpha", true);
    let client = node.post_part(CHAT, &body, 10).await;
    watcher
        .until("receiving", |f| {
            only(f, CHAT, Value::Null, Value::Null, "receiving")
        })
        .await;
    drop(client);
    watcher.until("idle", idle).await;
}

#[tokio::test]
async fn lt1_a_stream_asked_and_not_answered_is_reading_and_a_hang_up_ends_it() {
    let release = Arc::new(Notify::new());
    let (node, _up) = one(gated(&release), "").await;
    let mut watcher = node.watch().await;
    let client = node.post(CHAT, &body("alpha", true)).await;
    let frame = watcher
        .until("reading", |f| {
            only(f, CHAT, json!("alpha"), json!(A), "reading")
        })
        .await;
    assert_eq!(sum(&frame, CHAT, "sent"), 1, "{frame}");
    assert_eq!(sum(&frame, CHAT, "answered"), 0, "{frame}");
    drop(client);
    watcher.until("idle", idle).await;
}

#[tokio::test]
async fn lt1_a_whole_answer_asked_is_working_and_a_hang_up_ends_it() {
    let release = Arc::new(Notify::new());
    let (node, _up) = one(gated(&release), "").await;
    let mut watcher = node.watch().await;
    let client = node.post(CHAT, &body("alpha", false)).await;
    watcher
        .until("working", |f| {
            only(f, CHAT, json!("alpha"), json!(A), "working")
        })
        .await;
    drop(client);
    watcher.until("idle", idle).await;
}

#[tokio::test]
async fn lt1_the_first_byte_is_answering_and_a_hang_up_ends_it() {
    let release = Arc::new(Notify::new());
    let (node, _up) = one(open_stream("data: one\n\n", &release), "").await;
    let mut watcher = node.watch().await;
    let client = node.post(CHAT, &body("alpha", true)).await;
    let frame = watcher
        .until("answering", |f| {
            only(f, CHAT, json!("alpha"), json!(A), "answering")
        })
        .await;
    assert_eq!(sum(&frame, CHAT, "answered"), 1, "{frame}");
    drop(client);
    watcher.until("idle", idle).await;
}

#[tokio::test]
async fn lt1_a_comment_does_not_start_answering() {
    let release = Arc::new(Notify::new());
    let (node, _up) = one(open_stream(": ping\n\n", &release), "").await;
    let mut client = node.post(CHAT, &body("alpha", true)).await;
    // The comment has passed the gateway once the client holds it.
    let mut got = Vec::new();
    tokio::time::timeout(WAIT, async {
        while !String::from_utf8_lossy(&got).contains(": ping") {
            let mut chunk = [0u8; 512];
            let n = client.read(&mut chunk).await.unwrap();
            assert!(n > 0, "the answer ended");
            got.extend_from_slice(&chunk[..n]);
        }
    })
    .await
    .expect("the comment within the bound");
    let frame = node.watch().await.next().await.expect("a frame");
    assert!(
        only(&frame, CHAT, json!("alpha"), json!(A), "reading"),
        "{frame}"
    );
    assert_eq!(sum(&frame, CHAT, "answered"), 0, "{frame}");
    release.notify_one();
}

#[tokio::test]
async fn lt1_a_request_with_no_place_is_queued_and_a_hang_up_ends_it() {
    let release = Arc::new(Notify::new());
    let (node, up) = one(gated(&release), "InFlight = 1\n").await;
    let _first = node.post(CHAT, &body("alpha", false)).await;
    up.wait_hits(1).await;
    let mut watcher = node.watch().await;
    let second = node.post(CHAT, &body("alpha", false)).await;
    watcher
        .until("queued", |f| {
            at(f, CHAT, Value::Null, Value::Null, "queued") == 1
                && at(f, CHAT, json!("alpha"), json!(A), "working") == 1
        })
        .await;
    drop(second);
    watcher
        .until("only the first", |f| {
            only(f, CHAT, json!("alpha"), json!(A), "working")
        })
        .await;
}

#[tokio::test]
async fn lt1_a_wait_for_a_place_that_runs_out_leaves_nothing_queued() {
    let release = Arc::new(Notify::new());
    let (node, up) = one(gated(&release), "InFlight = 1\nQueueWait = 1\n").await;
    let _first = node.post(CHAT, &body("alpha", false)).await;
    up.wait_hits(1).await;
    let mut watcher = node.watch().await;
    let second = node.post(CHAT, &body("alpha", false)).await;
    watcher
        .until("queued", |f| sum(f, CHAT, "queued") == 1)
        .await;
    assert!(answer_of(second).await.contains("429"));
    watcher
        .until("only the first", |f| {
            only(f, CHAT, json!("alpha"), json!(A), "working")
        })
        .await;
}

#[tokio::test]
async fn lt1_a_held_request_is_held_and_a_hang_up_ends_it() {
    let node = holding().await;
    let mut watcher = node.watch().await;
    let client = node.post(CHAT, &body("alpha", false)).await;
    watcher
        .until("held", |f| {
            only(f, CHAT, json!("alpha"), Value::Null, "held")
        })
        .await;
    drop(client);
    watcher.until("idle", idle).await;
}

#[tokio::test]
async fn lt1_a_held_request_let_go_moves_to_its_backend() {
    let release = Arc::new(Notify::new());
    let up = Upstream::start(&["alpha"], gated(&release)).await;
    let node = holding().await;
    let mut watcher = node.watch().await;
    let client = node.post(CHAT, &body("alpha", false)).await;
    watcher.until("held", |f| sum(f, CHAT, "held") == 1).await;
    node.source
        .set(Ok(config(&[&node.key], vec![row(A, &up, ALPHA)])));
    watcher
        .until("working", |f| {
            only(f, CHAT, json!("alpha"), json!(A), "working")
        })
        .await;
    release.notify_one();
    assert!(answer_of(client).await.contains("200"));
    watcher.until("idle", idle).await;
}

/// `A` answers 503 at once, `B` as `second` says.
async fn retrying(second: Script) -> (Node, Upstream, Upstream) {
    let first = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 503,
            headers: vec![],
            body: b"busy".to_vec(),
        },
    )
    .await;
    let other = Upstream::start(&["alpha"], second).await;
    let node = node(
        vec![row(A, &first, ALPHA), row(B, &other, ALPHA)],
        "",
        &["alpha"],
    )
    .await;
    (node, first, other)
}

#[tokio::test]
async fn lt1_a_retry_moves_the_count_to_the_second_backend_and_sends_twice() {
    let release = Arc::new(Notify::new());
    let (node, _a, _b) = retrying(gated(&release)).await;
    let mut watcher = node.watch().await;
    let client = node.post(CHAT, &body("alpha", false)).await;
    let frame = watcher
        .until("working at B", |f| {
            only(f, CHAT, json!("alpha"), json!(B), "working")
        })
        .await;
    assert_eq!(sum(&frame, CHAT, "sent"), 2, "{frame}");
    assert_eq!(at(&frame, CHAT, json!("alpha"), json!(B), "sent"), 1);
    release.notify_one();
    assert!(answer_of(client).await.contains("200"));
    watcher.until("idle", idle).await;
}

#[tokio::test]
async fn lt1_the_first_503_given_back_after_a_lost_retry_leaves_nothing() {
    let (node, _a, _b) = retrying(Script::Lost).await;
    assert!(node
        .answered(CHAT, &body("alpha", false))
        .await
        .contains("503"));
    let frame = node
        .watch()
        .await
        .until("two tries", |f| sum(f, CHAT, "sent") == 2)
        .await;
    assert!(idle(&frame), "{frame}");
}

/// After a whole request to `script`: its status, and a frame with nothing under way.
async fn way_out(script: Script, stream: bool, status: &str, sent: u64) {
    let (node, _up) = one(script, "").await;
    let got = node.answered(CHAT, &body("alpha", stream)).await;
    assert!(got.contains(status), "{got}");
    let frame = node
        .watch()
        .await
        .until("counted", |f| sum(f, CHAT, "sent") == sent && idle(f))
        .await;
    assert_eq!(at(&frame, CHAT, json!("alpha"), json!(A), "sent"), sent);
}

#[tokio::test]
async fn lt1_an_engine_error_leaves_nothing_under_way() {
    let error = Script::Answer {
        status: 500,
        headers: vec![],
        body: b"boom".to_vec(),
    };
    way_out(error, false, "500", 1).await;
}

#[tokio::test]
async fn lt1_a_lost_upstream_leaves_nothing_under_way() {
    way_out(Script::Lost, false, "502", 1).await;
}

#[tokio::test]
async fn lt1_an_answer_cut_midway_leaves_nothing_under_way() {
    let cut = b"HTTP/1.1 200 X\r\nContent-Type: text/event-stream\r\nContent-Length: 500\r\n\r\ndata: one\n\n";
    way_out(Script::Raw(cut.to_vec()), true, "200", 1).await;
}

#[tokio::test]
async fn lt1_a_refused_body_leaves_nothing_and_makes_no_row_of_its_own() {
    let (node, _up) = one(json_answer("{}"), "").await;
    let mut watcher = node.watch().await;
    let client = node.post_part(CHAT, "not json at all", 3).await;
    watcher
        .until("receiving", |f| sum(f, CHAT, "receiving") == 1)
        .await;
    let mut client = client;
    client.write_all(b" json at all").await.unwrap();
    assert!(answer_of(client).await.contains("400"));
    let frame = watcher.until("idle", idle).await;
    assert!(
        rows(&frame)
            .iter()
            .all(|r| r["model"].is_null() && r["backend"].is_null() && r["sent"] == 0),
        "{frame}"
    );
}

#[tokio::test]
async fn lt1_an_unknown_model_and_a_tag_leave_nothing_and_no_row_of_their_name() {
    let (node, _up) = one(json_answer("{}"), "").await;
    for model in ["name-secret", "tag:tag-secret"] {
        assert!(node
            .answered(CHAT, &body(model, false))
            .await
            .contains("404"));
    }
    let frame = node
        .watch()
        .await
        .until("idle with the path", |f| {
            rows(f).iter().any(|r| r["path"] == CHAT) && idle(f)
        })
        .await;
    let text = frame.to_string();
    assert!(!text.contains("name-secret"), "{text}");
    assert!(!text.contains("tag-secret"), "{text}");
}

#[tokio::test]
async fn lt1_a_request_refused_before_its_body_makes_no_row() {
    let (node, _up) = one(json_answer("{}"), "").await;
    assert!(node.answered("/v1/nothing", "{}").await.contains("404"));
    let frame = node.watch().await.next().await.expect("a frame");
    assert_eq!(frame["traffic"], json!([]), "{frame}");
}

#[tokio::test]
async fn lt1_a_short_request_shows_in_the_totals() {
    let (node, _up) = one(json_answer("{}"), "").await;
    let mut watcher = node.watch().await;
    watcher.next().await.expect("the first frame");
    let got = node.answered(EMBEDDINGS, &body("alpha", false)).await;
    assert!(got.contains("200"), "{got}");
    let frame = watcher
        .until("the totals", |f| {
            sum(f, EMBEDDINGS, "sent") == 1 && sum(f, EMBEDDINGS, "answered") == 1 && idle(f)
        })
        .await;
    assert_eq!(
        at(&frame, EMBEDDINGS, json!("alpha"), json!(A), "sent"),
        1,
        "{frame}"
    );
}

#[tokio::test]
async fn lt1_the_model_list_counts_one_sent_and_one_answered() {
    let (node, _up) = one(json_answer("{}"), "").await;
    let mut client = TcpStream::connect(node.addr).await.unwrap();
    let request = format!(
        "GET {MODELS} HTTP/1.1\r\nHost: gateway\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
        node.key.text
    );
    client.write_all(request.as_bytes()).await.unwrap();
    assert!(answer_of(client).await.contains("200"));
    let frame = node
        .watch()
        .await
        .until("the list", |f| {
            sum(f, MODELS, "sent") == 1 && sum(f, MODELS, "answered") == 1
        })
        .await;
    assert!(idle(&frame), "{frame}");
}

#[tokio::test]
async fn lt1_a_frame_holds_the_eleven_fields_and_nothing_of_the_client() {
    let release = Arc::new(Notify::new());
    let (node, up) = one(gated(&release), "").await;
    let _client = node.post(CHAT, &body("alpha", false)).await;
    let frame = node
        .watch()
        .await
        .until("working", |f| sum(f, CHAT, "working") == 1)
        .await;
    let mut keys: Vec<&str> = rows(&frame)[0]
        .as_object()
        .expect("a row")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "answered",
            "answering",
            "backend",
            "held",
            "model",
            "path",
            "queued",
            "reading",
            "receiving",
            "sent",
            "working"
        ]
    );
    let text = frame.to_string();
    let upstream = up.addr.to_string();
    for secret in [
        node.key.text.as_str(),
        node.key.id.as_str(),
        "prompt-secret",
        "agent-secret-ua",
        "127.0.0.1",
        upstream.as_str(),
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[tokio::test]
async fn lt1_a_burst_is_at_most_four_frames_a_second() {
    let (node, _up) = one(json_answer("{}"), "").await;
    let mut watcher = node.watch().await;
    watcher.next().await.expect("the first frame");
    let started = Instant::now();
    let reader = tokio::spawn(async move {
        let mut frames = 0u32;
        loop {
            let frame = watcher.next().await.expect("the stream ended");
            frames += 1;
            if sum(&frame, EMBEDDINGS, "answered") == 100 {
                return (frames, started.elapsed());
            }
        }
    });
    for _ in 0..100 {
        node.answered(EMBEDDINGS, &body("alpha", false)).await;
    }
    let (frames, elapsed) = tokio::time::timeout(WAIT, reader)
        .await
        .expect("the hundredth answer in a frame")
        .expect("the reader");
    let most = elapsed.as_millis() / 250 + 2;
    assert!(
        u128::from(frames) <= most,
        "{frames} frames in {elapsed:?}, at most {most}"
    );
}

#[tokio::test]
async fn lt1_the_ninth_watcher_is_refused_and_routes_still_answers() {
    let (node, _up) = one(json_answer("{}"), "").await;
    let mut held = Vec::new();
    for n in 1..=8 {
        let mut watcher = node.watch().await;
        let frame = watcher.next().await.expect("a frame");
        assert!(frame["traffic"].is_array(), "watcher {n}: {frame}");
        held.push(watcher);
    }
    let ninth = node.watch().await.next().await.expect("an error frame");
    assert_eq!(ninth["error"], "traffic-full", "{ninth}");
    let routes = node.routes().await.expect("routes still answers");
    assert!(routes["backends"].is_array(), "{routes}");
    // A watcher that closes frees its place, with no traffic at all.
    held.pop();
    let deadline = Instant::now() + WAIT;
    loop {
        let frame = node.watch().await.next().await;
        if frame.is_some_and(|f| f["traffic"].is_array()) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the closed watcher kept its place"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn lt1_the_stream_ends_with_the_service() {
    let release = Arc::new(Notify::new());
    let (mut node, _up) = one(gated(&release), "").await;
    let mut watcher = node.watch().await;
    let _client = node.post(CHAT, &body("alpha", false)).await;
    watcher
        .until("working", |f| sum(f, CHAT, "working") == 1)
        .await;
    let _ = node.stop.take().expect("running").send(());
    while watcher.next().await.is_some() {}
}

#[tokio::test]
async fn lt1_another_uid_gets_no_frame() {
    let node = node_for(vec![], "", &[], false).await;
    let mut stream = node.read("traffic").await.expect("the admin socket");
    let got = tokio::time::timeout(WAIT, read_frame(&mut stream))
        .await
        .expect("closed within the bound");
    assert_eq!(got, None);
}
