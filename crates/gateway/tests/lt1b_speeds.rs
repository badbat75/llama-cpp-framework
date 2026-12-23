//! LT1b (ARCHITECTURE.md, "The live traffic of each path", 2b): the gateway reads
//! the engine's counters while somebody watches a model it serves, and each frame
//! says the tokens per second. The arithmetic is in src/speed_tests.rs. Every wait
//! is for a condition, with a bound; a short window is used only to show that
//! something does not happen.

#![cfg(unix)]

mod common;

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use common::*;
use pai_core::bind::Interface;
use pai_core::client::GatewayBackend;
use pai_gateway::run::{serve_set_paced, Cadence, Net};
use pai_gateway::{LogSink, Source};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};
use tokio::sync::{oneshot, Notify};

const WAIT: Duration = Duration::from_secs(10);
const STARTS: u32 = 5;
type Ended = Result<(), (i32, String)>;
const LLAMA: &str = "llama.cpp-0000000a";
const STRATA: &str = "strata-0f902a3d";
/// The period of the readings in these tests.
const EVERY: Duration = Duration::from_millis(50);

/// What the engine answers to a read of its counters.
#[derive(Clone)]
enum Counters {
    Growing,
    Hang,
    NotImplemented,
    TooLong,
    /// This body, whatever the engine.
    Body(Value),
    /// This body, once told.
    Gated(Value, Arc<Notify>),
}

/// How the engine ends a chat.
#[derive(Clone)]
enum Chat {
    Gated,
    Whole(&'static str),
    /// A stream that breaks before its announced length.
    Cut,
}

#[derive(Clone)]
struct Engine {
    counters: Arc<Mutex<Counters>>,
    chat: Arc<Mutex<Chat>>,
    release: Arc<Notify>,
    /// Reads of the counters, and chats received.
    reads: Arc<AtomicU64>,
    chats: Arc<AtomicU64>,
    /// The query of the last read.
    query: Arc<Mutex<String>>,
    born: Instant,
}

impl Engine {
    async fn answer(&self, query: Option<String>, body: impl Fn(u64) -> Value) -> Response {
        self.reads.fetch_add(1, Ordering::SeqCst);
        *self.query.lock().unwrap() = query.unwrap_or_default();
        let counters = self.counters.lock().unwrap().clone();
        // 100 tokens a second, so every figure is above 0.
        let body = body(self.born.elapsed().as_millis() as u64 / 10);
        match counters {
            Counters::Body(set) => set.to_string().into_response(),
            Counters::Gated(set, gate) => {
                gate.notified().await;
                set.to_string().into_response()
            }
            Counters::Growing => body.to_string().into_response(),
            Counters::Hang => std::future::pending().await,
            Counters::NotImplemented => StatusCode::NOT_IMPLEMENTED.into_response(),
            Counters::TooLong => format!("{}{}", " ".repeat(1024 * 1024), body).into_response(),
        }
    }
}

async fn slots(State(engine): State<Engine>, RawQuery(query): RawQuery) -> Response {
    engine
        .answer(query, |n| {
            json!([{"id": 0, "is_processing": true, "id_task": 3,
                "n_prompt_tokens_processed": 500, "prompt": "slot-secret",
                "generated": "slot-secret",
                "next_token": [{"n_decoded": n}]}])
        })
        .await
}

async fn metrics(State(engine): State<Engine>, RawQuery(query): RawQuery) -> Response {
    engine
        .answer(query, |n| {
            json!({"live": {"state": "generating", "slots": [{"slot": 0, "state": "decoding",
                "prompt_tokens": 500, "prompt_read": null, "generated": n}]},
                "requests": []})
        })
        .await
}

async fn chat(State(engine): State<Engine>) -> Response {
    engine.chats.fetch_add(1, Ordering::SeqCst);
    let how = engine.chat.lock().unwrap().clone();
    match how {
        Chat::Gated => {
            engine.release.notified().await;
            "{}".into_response()
        }
        Chat::Whole(body) => ([("content-type", "application/json")], body).into_response(),
        Chat::Cut => {
            let parts: [Result<&str, std::io::Error>; 2] = [
                Ok("data: {\"timings\":{\"prompt_n\":9,\"prompt_ms\":1000,\"predicted_n\":9,\"predicted_ms\":1000}}\n\n"),
                Err(std::io::Error::other("cut")),
            ];
            let stream = Parts(parts.into_iter().collect());
            ([("content-type", "text/event-stream")], Body::new(stream)).into_response()
        }
    }
}

/// A body of the given frames, one at a time.
struct Parts(std::collections::VecDeque<Result<&'static str, std::io::Error>>);

impl hyper::body::Body for Parts {
    type Data = hyper::body::Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(
            self.0
                .pop_front()
                .map(|part| part.map(|text| hyper::body::Frame::data(text.into()))),
        )
    }
}

async fn engine(how: Chat) -> (SocketAddr, Engine) {
    engine_listing(how, &["alpha"]).await
}

async fn engine_listing(how: Chat, names: &'static [&'static str]) -> (SocketAddr, Engine) {
    let engine = Engine {
        counters: Arc::new(Mutex::new(Counters::Growing)),
        chat: Arc::new(Mutex::new(how)),
        release: Arc::default(),
        reads: Arc::default(),
        chats: Arc::default(),
        query: Arc::default(),
        born: Instant::now(),
    };
    let app = Router::new()
        .route(
            "/v1/models",
            get(move || async move { axum::Json(listing_body(names)) }),
        )
        .route("/v1/chat/completions", post(chat))
        .route("/slots", get(slots))
        .route("/metrics", get(metrics))
        .with_state(engine.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, engine)
}

struct Node {
    addr: SocketAddr,
    admin: PathBuf,
    key: Drawn,
    log: Arc<Memory>,
    source: Arc<FakeSource>,
    _stop: oneshot::Sender<()>,
    _dir: tempfile::TempDir,
}

/// A running gateway over `row`, served once it lists `alpha` when `listed`.
async fn node(row: GatewayBackend, listed: bool) -> Node {
    // The port is free when chosen, not reserved: another socket may take it
    // before the gateway binds it, which ends the service. Then start again.
    let mut ended = None;
    for _ in 0..STARTS {
        match start(row.clone(), listed).await {
            Ok(node) => return node,
            Err(end) => ended = Some(end),
        }
    }
    panic!("the gateway did not start: {ended:?}");
}

/// One start over a chosen port; `Err` with the service's end when it ended.
async fn start(row: GatewayBackend, listed: bool) -> Result<Node, Ended> {
    let names: Vec<String> = row.models.iter().map(|m| m.name.clone()).collect();
    let dir = tempfile::tempdir().unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let admin = dir.path().join("admin.sock");
    let path = dir.path().join("gateway.ini");
    std::fs::write(&path, format!("[Gateway]\nBind = lo-test\nPort = {port}\n")).unwrap();
    let uid = std::fs::metadata(dir.path()).unwrap().uid();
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
    let source = Arc::new(FakeSource::answering(config(&[&key], vec![row])));
    let dynamic: Arc<dyn Source> = source.clone();
    let log = Arc::new(Memory::default());
    let sink: Arc<dyn LogSink> = log.clone();
    let (stop, stopped) = oneshot::channel::<()>();
    let cadence = Cadence {
        pull: Duration::from_millis(10),
        pull_bound: Duration::from_secs(1),
        probe: Duration::from_millis(10),
        stop_grace: Duration::from_millis(100),
    };
    let serving = tokio::spawn(serve_set_paced(
        path,
        dynamic,
        sink,
        cadence,
        net,
        EVERY,
        async {
            let _ = stopped.await;
        },
    ));
    let node = Node {
        addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
        admin,
        key,
        log,
        source,
        _stop: stop,
        _dir: dir,
    };
    let deadline = Instant::now() + WAIT;
    loop {
        if serving.is_finished() {
            return Err(serving.await.expect("the service's task"));
        }
        let up = TcpStream::connect(node.addr).await.is_ok()
            && match node.read("routes").await {
                Some(mut stream) => read_frame(&mut stream)
                    .await
                    .is_some_and(|r| !listed || r["available"] == json!(names)),
                None => false,
            };
        if up {
            return Ok(node);
        }
        assert!(Instant::now() < deadline, "the gateway did not come up");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn until<F: std::future::Future<Output = bool>>(what: &str, mut ok: impl FnMut() -> F) {
    let deadline = Instant::now() + WAIT;
    while !ok().await {
        assert!(Instant::now() < deadline, "never {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn read_frame(stream: &mut UnixStream) -> Option<Value> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).await.ok()?;
    let mut body = vec![0u8; u32::from_le_bytes(len) as usize];
    stream.read_exact(&mut body).await.ok()?;
    Some(serde_json::from_slice(&body).expect("a JSON frame"))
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

    async fn watch(&self) -> Watcher {
        Watcher(self.read("traffic").await.expect("the admin socket"))
    }

    async fn post(&self, stream: bool) -> TcpStream {
        self.post_to("alpha", stream).await
    }

    async fn post_to(&self, model: &str, stream: bool) -> TcpStream {
        let body = json!({"model": model, "stream": stream, "messages": []}).to_string();
        let mut client = TcpStream::connect(self.addr).await.unwrap();
        let request = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: gateway\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.key.text,
            body.len()
        );
        client.write_all(request.as_bytes()).await.unwrap();
        client
    }
}

/// The whole of an answer, as far as it goes.
async fn answer_of(mut client: TcpStream) -> String {
    let mut got = Vec::new();
    let _ = tokio::time::timeout(WAIT, client.read_to_end(&mut got))
        .await
        .expect("no answer within the bound");
    String::from_utf8_lossy(&got).into_owned()
}

struct Watcher(UnixStream);

impl Watcher {
    /// The first frame, from the next one on, that satisfies `ok`.
    async fn until(&mut self, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let mut last = Value::Null;
        let found = tokio::time::timeout(WAIT, async {
            loop {
                let frame = read_frame(&mut self.0).await.expect("the stream ended");
                if frame.get("heartbeat").is_some() {
                    continue;
                }
                if ok(&frame) {
                    return frame;
                }
                last = frame;
            }
        })
        .await;
        found.unwrap_or_else(|_| panic!("never {what}; the last frame: {last}"))
    }

    /// Every frame of the next `window` names no speed.
    async fn no_speed_for(&mut self, window: Duration) {
        let end = tokio::time::Instant::now() + window;
        while let Ok(frame) = tokio::time::timeout_at(end, read_frame(&mut self.0)).await {
            let frame = frame.expect("the stream ended");
            if frame.get("heartbeat").is_none() {
                assert_eq!(frame["engines"], json!([]), "{frame}");
            }
        }
    }
}

/// The one entry of `engines`, `Null` when there is not exactly one.
fn entry(frame: &Value) -> &Value {
    match frame["engines"].as_array() {
        Some(list) if list.len() == 1 => &list[0],
        _ => &Value::Null,
    }
}

fn live(frame: &Value) -> bool {
    entry(frame)["answeringRate"]
        .as_f64()
        .is_some_and(|r| r > 0.0)
}

fn working(frame: &Value) -> bool {
    frame["traffic"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|r| r["working"] == 1))
}

fn row(name: &str, addr: SocketAddr, state: &str) -> GatewayBackend {
    backend(name, addr, state, &[("alpha", "p1")])
}

/// A whole answer has a live figure; the frame says whose; the slot's text
/// reaches neither a frame nor the log; the figure goes when the request ends.
async fn live_figure(name: &str) -> String {
    let (addr, engine) = engine(Chat::Gated).await;
    let node = node(row(name, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let frame = watcher.until("a first frame", |_| true).await;
    assert_eq!(frame["engines"], json!([]), "{frame}");
    let client = node.post(false).await;
    let frame = watcher.until("a live figure", live).await;
    let got = entry(&frame);
    let mut keys: Vec<&String> = got.as_object().expect("an entry").keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "answeringRate",
            "backend",
            "lastAnsweringRate",
            "lastReadingRate",
            "model",
            "promptRead",
            "promptTotal",
            "readingRate",
            "written"
        ]
    );
    assert_eq!(
        (&got["backend"], &got["model"]),
        (&json!(name), &json!("alpha"))
    );
    assert_eq!(got["readingRate"], Value::Null, "{frame}");
    assert_eq!(got["lastAnsweringRate"], Value::Null, "{frame}");
    assert!(!frame.to_string().contains("slot-secret"), "{frame}");
    engine.release.notify_one();
    assert!(answer_of(client).await.contains("200"));
    watcher
        .until("no live figure", |f| f["engines"] == json!([]))
        .await;
    assert!(!node.log.lines().join("\n").contains("slot-secret"));
    let query = engine.query.lock().unwrap().clone();
    query
}

#[tokio::test]
async fn lt1b_llama_cpp_slots_give_a_live_figure() {
    let query = live_figure(LLAMA).await;
    let mut pairs: Vec<&str> = query.split('&').collect();
    pairs.sort_unstable();
    assert_eq!(pairs, ["autoload=false", "model=alpha"]);
}

#[tokio::test]
async fn lt1b_strata_metrics_give_a_live_figure() {
    live_figure(STRATA).await;
}

#[tokio::test]
async fn lt1b_an_engine_is_read_only_while_watched_and_serving() {
    let (addr, engine) = engine(Chat::Gated).await;
    let node = node(row(LLAMA, addr, "running"), true).await;
    let reads = || engine.reads.load(Ordering::SeqCst);
    let window = EVERY * 6;

    let mut watcher = node.watch().await;
    watcher.until("a first frame", |_| true).await;
    tokio::time::sleep(window).await;
    assert_eq!(reads(), 0, "watched, nothing served");
    drop(watcher);

    let client = node.post(false).await;
    until("the chat at the engine", || async {
        engine.chats.load(Ordering::SeqCst) == 1
    })
    .await;
    tokio::time::sleep(window).await;
    assert_eq!(reads(), 0, "served, nobody watching");

    let watcher = node.watch().await;
    until("a read", || async { reads() > 0 }).await;
    drop(watcher);
    // The closed watcher is seen at once; a read under way may still land.
    tokio::time::sleep(window).await;
    let after = reads();
    tokio::time::sleep(window).await;
    assert_eq!(reads(), after, "the watcher left");

    engine.release.notify_one();
    answer_of(client).await;
}

#[tokio::test]
async fn lt1b_a_stopped_model_with_a_held_request_is_not_read() {
    let (addr, engine) = engine(Chat::Gated).await;
    let mut stopped = row(LLAMA, addr, "stopped");
    stopped.startable = true;
    let node = node(stopped, false).await;
    let mut watcher = node.watch().await;
    let _client = node.post(false).await;
    watcher
        .until("held", |f| {
            f["traffic"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|r| r["held"] == 1))
        })
        .await;
    watcher.no_speed_for(EVERY * 6).await;
    assert_eq!(engine.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn lt1b_four_watchers_ask_once() {
    let (addr, engine) = engine(Chat::Gated).await;
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watchers = Vec::new();
    for _ in 0..4 {
        watchers.push(node.watch().await);
    }
    let _client = node.post(false).await;
    let reads = || engine.reads.load(Ordering::SeqCst);
    until("a read", || async { reads() > 0 }).await;
    let (first, started) = (reads(), Instant::now());
    until("some reads", || async { reads() >= first + 4 }).await;
    tokio::time::sleep(EVERY * 8).await;
    let got = reads() - first;
    let most = started.elapsed().as_millis() / EVERY.as_millis() + 2;
    assert!(u128::from(got) <= most, "{got} reads, at most {most}");
}

#[tokio::test]
async fn lt1b_an_engine_that_does_not_answer_holds_up_no_frame_and_no_request() {
    let (addr, engine) = engine(Chat::Gated).await;
    *engine.counters.lock().unwrap() = Counters::Hang;
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let client = node.post(false).await;
    until("a read that hangs", || async {
        engine.reads.load(Ordering::SeqCst) > 0
    })
    .await;
    // Several periods, all within the bound of the read that hangs.
    tokio::time::sleep(EVERY * 6).await;
    assert_eq!(engine.reads.load(Ordering::SeqCst), 1, "one read in flight");
    let started = Instant::now();
    *engine.chat.lock().unwrap() = Chat::Whole("{}");
    assert!(answer_of(node.post(false).await).await.contains("200"));
    let frame = watcher
        .until("the second answered", |f| {
            working(f)
                && f["traffic"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|r| r["answered"] == 1))
        })
        .await;
    assert_eq!(frame["engines"], json!([]), "{frame}");
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "waited for the read: {:?}",
        started.elapsed()
    );
    engine.release.notify_one();
    assert!(answer_of(client).await.contains("200"));
}

#[tokio::test]
async fn lt1b_a_refusal_and_a_too_long_answer_give_no_figure_and_the_next_round_asks() {
    let (addr, engine) = engine(Chat::Gated).await;
    *engine.counters.lock().unwrap() = Counters::NotImplemented;
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let _client = node.post(false).await;
    watcher.until("working", working).await;
    // Longer than the second a figure needs.
    watcher.no_speed_for(Duration::from_millis(1300)).await;
    *engine.counters.lock().unwrap() = Counters::TooLong;
    watcher.no_speed_for(Duration::from_millis(1300)).await;
    assert!(engine.reads.load(Ordering::SeqCst) > 2, "asked again");
    *engine.counters.lock().unwrap() = Counters::Growing;
    watcher.until("a live figure", live).await;
    assert!(!node.log.lines().join("\n").contains("slots"), "a log line");
}

#[tokio::test]
async fn lt1b_the_last_answers_speed_stays_and_a_cut_answer_leaves_it() {
    let timed =
        r#"{"timings":{"prompt_n":800,"prompt_ms":1000.0,"predicted_n":88,"predicted_ms":2000.0}}"#;
    let (addr, engine) = engine(Chat::Whole(timed)).await;
    let node = node(row(LLAMA, addr, "running"), true).await;
    assert!(answer_of(node.post(false).await).await.contains("200"));
    let want = json!([{"backend": LLAMA, "model": "alpha", "readingRate": null,
        "answeringRate": null, "lastReadingRate": 800.0, "lastAnsweringRate": 44.0,
        "promptRead": null, "promptTotal": null, "written": null}]);
    let mut watcher = node.watch().await;
    watcher
        .until("the last speed", |f| f["engines"] == want)
        .await;
    *engine.chat.lock().unwrap() = Chat::Cut;
    answer_of(node.post(true).await).await;
    let frame = node
        .watch()
        .await
        .until("the cut answer counted", |f| {
            f["traffic"].as_array().is_some_and(|rows| {
                rows.iter()
                    .any(|r| r["sent"] == 2 && r["reading"] == 0 && r["answering"] == 0)
            })
        })
        .await;
    assert_eq!(frame["engines"], want, "{frame}");
}

/// A backend the answer no longer has is not read, so its last live figure does
/// not stay while its request is still under way.
#[tokio::test]
async fn lt1b_a_backend_that_leaves_the_answer_loses_its_live_figure() {
    let (addr, _engine) = engine(Chat::Gated).await;
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let _client = node.post(false).await;
    watcher.until("a live figure", live).await;
    node.source.set(Ok(config(&[&node.key], vec![])));
    watcher
        .until("no live figure, the request still working", |f| {
            working(f) && f["engines"] == json!([])
        })
        .await;
}

// LT6a (ARCHITECTURE.md, "The live traffic of each path", 2c): the tokens of the
// one request reading and of the one writing, judged from the engine's slots.

/// `promptRead`, `promptTotal`, `written` of each entry; all `null` with no entry.
fn counts(frame: &Value) -> Value {
    let got = entry(frame);
    json!([got["promptRead"], got["promptTotal"], got["written"]])
}

/// A llama.cpp slot reading (`written` 0) or writing: 700 tokens kept, 500 read.
fn llama_slot(id: u64, written: u64) -> Value {
    json!({"id": id, "is_processing": true, "id_task": id + 1, "n_prompt_tokens": 1200,
        "n_prompt_tokens_cache": 700, "n_prompt_tokens_processed": 500,
        "prompt": "slot-secret", "generated": "slot-secret",
        "next_token": [{"n_decoded": written}]})
}

fn strata_reading(slot: u64, total: u64) -> Value {
    json!({"slot": slot, "state": "reading", "prompt_tokens": total, "prompt_read": 1200,
        "generated": 0})
}

fn strata_writing(slot: u64, written: u64) -> Value {
    json!({"slot": slot, "state": "decoding", "prompt_tokens": 9000, "prompt_read": null,
        "generated": written})
}

/// Strata's `/metrics` with parallel slots; `more` is laid over `live`.
fn strata_body(slots: Vec<Value>, more: Value) -> Value {
    let mut live = json!({"state": "generating", "running": slots.len(), "outside_slots": 0,
        "slots": slots});
    for (key, value) in more.as_object().expect("an object") {
        live[key] = value.clone();
    }
    json!({"live": live, "requests": [{"prompt": "slot-secret"}]})
}

/// Each body in turn, at one engine serving one request: the frame comes to say
/// its counts. Two neighbours never expect the same, so none passes unread.
async fn counts_of(name: &str, cases: &[(&str, Value, Value)]) {
    let (addr, engine) = engine(Chat::Gated).await;
    *engine.counters.lock().unwrap() = Counters::Body(cases[0].1.clone());
    let node = node(row(name, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let _client = node.post(false).await;
    for (what, body, want) in cases {
        *engine.counters.lock().unwrap() = Counters::Body(body.clone());
        let frame = watcher
            .until(what, |f| working(f) && counts(f) == *want)
            .await;
        assert!(!frame.to_string().contains("slot-secret"), "{frame}");
    }
    assert!(!node.log.lines().join("\n").contains("slot-secret"));
}

#[tokio::test]
async fn lt6a_llama_cpp_counts_one_reader_and_one_writer() {
    let mut no_cache = llama_slot(0, 0);
    no_cache
        .as_object_mut()
        .expect("a slot")
        .remove("n_prompt_tokens_cache");
    let none = json!([null, null, null]);
    counts_of(
        LLAMA,
        &[
            (
                "one reads, one writes, the cached part in, no total",
                json!([llama_slot(0, 0), llama_slot(1, 40)]),
                json!([1200, null, 40]),
            ),
            (
                "no cached count, no promptRead",
                json!([no_cache, llama_slot(1, 41)]),
                json!([null, null, 41]),
            ),
            (
                "two read",
                json!([llama_slot(0, 0), llama_slot(1, 42), llama_slot(2, 0)]),
                json!([null, null, 42]),
            ),
            (
                "two write",
                json!([llama_slot(0, 0), llama_slot(1, 43), llama_slot(2, 44)]),
                json!([1200, null, null]),
            ),
            ("nothing served", json!([]), none),
        ],
    )
    .await;
}

#[tokio::test]
async fn lt6a_strata_counts_come_from_the_slots() {
    let both = |total, written| {
        strata_body(
            vec![strata_reading(0, total), strata_writing(1, written)],
            json!({}),
        )
    };
    let none = json!([null, null, null]);
    let unknown = json!({"slot": 2, "state": "queued", "prompt_tokens": 10,
        "prompt_read": null, "generated": 0});
    counts_of(
        STRATA,
        &[
            (
                "one reads, one writes",
                both(9000, 40),
                json!([1200, 9000, 40]),
            ),
            (
                "a total below the read",
                both(100, 41),
                json!([1200, null, 41]),
            ),
            (
                "an unknown state",
                strata_body(vec![strata_writing(0, 42), unknown], json!({})),
                none.clone(),
            ),
            (
                "two read",
                strata_body(
                    vec![
                        strata_reading(0, 9000),
                        strata_reading(1, 9000),
                        strata_writing(2, 43),
                    ],
                    json!({}),
                ),
                json!([null, null, 43]),
            ),
            (
                "two write",
                strata_body(
                    vec![
                        strata_reading(0, 9000),
                        strata_writing(1, 44),
                        strata_writing(2, 45),
                    ],
                    json!({}),
                ),
                json!([1200, 9000, null]),
            ),
            (
                "a request outside the slots",
                strata_body(
                    vec![strata_reading(0, 9000), strata_writing(1, 46)],
                    json!({"running": 3, "outside_slots": 1}),
                ),
                none,
            ),
        ],
    )
    .await;
}

#[tokio::test]
async fn lt6a_strata_counts_come_from_live_when_no_slot_serves() {
    let live = |state: &str, more: Value| {
        let mut live = json!({"state": state, "prompt_tokens": 7000, "prompt_read": null,
            "prompt_total": null, "generated": 0});
        for (key, value) in more.as_object().expect("an object") {
            live[key] = value.clone();
        }
        json!({"live": live, "requests": []})
    };
    let idle = json!([{"slot": 0, "state": "idle", "held_tokens": 5}]);
    let reading = live(
        "reading",
        json!({"prompt_read": 300, "prompt_total": 9100, "running": 1, "slots": idle}),
    );
    let none = json!([null, null, null]);
    counts_of(
        STRATA,
        &[
            (
                "reading, the total of the same pair",
                reading.clone(),
                json!([300, 9100, null]),
            ),
            (
                "writing",
                live("generating", json!({"generated": 55})),
                json!([null, null, 55]),
            ),
            (
                "an unknown state",
                live("unloaded", json!({"generated": 56, "prompt_read": 300})),
                none.clone(),
            ),
            ("reading again", reading.clone(), json!([300, 9100, null])),
            (
                "two running",
                live(
                    "generating",
                    json!({"generated": 57, "running": 2, "slots": idle}),
                ),
                none.clone(),
            ),
            ("reading once more", reading, json!([300, 9100, null])),
            (
                "replicas and no running",
                live("generating", json!({"generated": 58, "replicas": [{}, {}]})),
                none,
            ),
        ],
    )
    .await;
}

/// One Strata answer is for the whole engine: with two names served there, no
/// count can be told to be either's.
#[tokio::test]
async fn lt6a_two_names_on_a_strata_have_no_counts() {
    let (addr, engine) = engine_listing(Chat::Gated, &["alpha", "beta"]).await;
    *engine.counters.lock().unwrap() =
        Counters::Body(strata_body(vec![strata_writing(0, 40)], json!({})));
    let both = backend(STRATA, addr, "running", &[("alpha", "p1"), ("beta", "p2")]);
    let node = node(both, true).await;
    let mut watcher = node.watch().await;
    let _alpha = node.post(false).await;
    watcher
        .until("one name, its count", |f| entry(f)["written"] == 40)
        .await;
    let _beta = node.post_to("beta", false).await;
    watcher
        .until("two names, no entry", |f| f["engines"] == json!([]))
        .await;
}

#[tokio::test]
async fn lt6a_a_failed_reading_takes_the_counts_away() {
    let (addr, engine) = engine(Chat::Gated).await;
    let body = Counters::Body(json!([llama_slot(0, 40)]));
    *engine.counters.lock().unwrap() = body;
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let _client = node.post(false).await;
    // A count alone is an entry, with no speed yet or ever.
    let frame = watcher
        .until("a count", |f| entry(f)["written"] == 40)
        .await;
    for rate in [
        "readingRate",
        "answeringRate",
        "lastReadingRate",
        "lastAnsweringRate",
    ] {
        assert_eq!(entry(&frame)[rate], Value::Null, "{frame}");
    }
    *engine.counters.lock().unwrap() = Counters::NotImplemented;
    watcher
        .until("no count", |f| working(f) && f["engines"] == json!([]))
        .await;
}

/// The requests of the model this gateway has at the engine, as the frame says.
fn under_way(frame: &Value) -> u64 {
    frame["traffic"].as_array().map_or(0, |rows| {
        rows.iter().filter_map(|r| r["working"].as_u64()).sum()
    })
}

/// A request that enters or leaves the model takes the counts away before the
/// next reading: that reading is held here, so no reading does it.
#[tokio::test]
async fn lt6a_a_request_entering_or_leaving_takes_the_counts_away() {
    let (addr, engine) = engine(Chat::Gated).await;
    let body = Counters::Body(json!([llama_slot(0, 40)]));
    *engine.counters.lock().unwrap() = body.clone();
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let reads = || engine.reads.load(Ordering::SeqCst);
    let hold = || async {
        *engine.counters.lock().unwrap() = Counters::Hang;
        let before = reads();
        until("a held read", || async { reads() > before }).await;
    };
    let first = node.post(false).await;
    watcher
        .until("a count", |f| entry(f)["written"] == 40)
        .await;

    hold().await;
    let _second = node.post(false).await;
    let frame = watcher.until("the second", |f| under_way(f) == 2).await;
    assert_eq!(counts(&frame), json!([null, null, null]), "{frame}");

    // The engine shows one slot for the two: it is the judge.
    *engine.counters.lock().unwrap() = body;
    watcher
        .until("a count again", |f| entry(f)["written"] == 40)
        .await;
    hold().await;
    engine.release.notify_one();
    let frame = watcher.until("one left", |f| under_way(f) == 1).await;
    assert_eq!(counts(&frame), json!([null, null, null]), "{frame}");
    answer_of(first).await;
}

/// The next reading is held, so none can give the count again.
#[tokio::test]
async fn lt6a_the_last_watcher_leaving_takes_the_counts_away() {
    let (addr, engine) = engine(Chat::Gated).await;
    *engine.counters.lock().unwrap() = Counters::Body(json!([llama_slot(0, 40)]));
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let _client = node.post(false).await;
    watcher
        .until("a count", |f| entry(f)["written"] == 40)
        .await;
    *engine.counters.lock().unwrap() = Counters::Hang;
    let reads = || engine.reads.load(Ordering::SeqCst);
    let before = reads();
    until("a held read", || async { reads() > before }).await;
    drop(watcher);
    // As for the reads: the closed watcher is seen within a few periods.
    tokio::time::sleep(EVERY * 4).await;
    let frame = node.watch().await.until("a first frame", |_| true).await;
    assert!(working(&frame), "{frame}");
    assert_eq!(counts(&frame), json!([null, null, null]), "{frame}");
}

/// SH11f: a watcher that comes back after a pause gets no speed made from the
/// counts read before it: the engine grew meanwhile and then stands still.
#[tokio::test]
async fn sh11f_watching_again_after_a_pause_shows_no_jump() {
    let (addr, engine) = engine(Chat::Gated).await;
    *engine.counters.lock().unwrap() = Counters::Body(json!([llama_slot(0, 40)]));
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let _client = node.post(false).await;
    watcher
        .until("a count", |f| entry(f)["written"] == 40)
        .await;
    drop(watcher);
    // The pause: longer than the least span of a speed, shorter than its window.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    *engine.counters.lock().unwrap() = Counters::Body(json!([llama_slot(0, 1000)]));
    let mut watcher = node.watch().await;
    let mut seen = false;
    let end = tokio::time::Instant::now() + EVERY * 10;
    while let Ok(frame) = tokio::time::timeout_at(end, read_frame(&mut watcher.0)).await {
        let frame = frame.expect("the stream ended");
        if frame.get("heartbeat").is_none() {
            assert_eq!(entry(&frame)["answeringRate"], Value::Null, "{frame}");
            seen |= entry(&frame)["written"] == 1000;
        }
    }
    assert!(seen, "never the count of now");
}

/// A backend that left the answer is read no more, so only dropping its counts
/// takes them away.
#[tokio::test]
async fn lt6a_a_backend_that_leaves_the_answer_loses_its_counts() {
    let (addr, engine) = engine(Chat::Gated).await;
    *engine.counters.lock().unwrap() = Counters::Body(json!([llama_slot(0, 40)]));
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let _client = node.post(false).await;
    watcher
        .until("a count", |f| entry(f)["written"] == 40)
        .await;
    node.source.set(Ok(config(&[&node.key], vec![])));
    watcher
        .until("no count, the request still working", |f| {
            working(f) && f["engines"] == json!([])
        })
        .await;
}

/// A reading asked while one request was served, landing when another is, shows
/// the engine as it was then: its count is not the new one's.
#[tokio::test]
async fn lt6a_a_reading_under_way_while_one_request_replaces_another_gives_no_count() {
    let (addr, engine) = engine(Chat::Gated).await;
    let body = json!([llama_slot(0, 40)]);
    *engine.counters.lock().unwrap() = Counters::Body(body.clone());
    let node = node(row(LLAMA, addr, "running"), true).await;
    let mut watcher = node.watch().await;
    let first = node.post(false).await;
    watcher
        .until("a count", |f| entry(f)["written"] == 40)
        .await;

    let gate = Arc::new(Notify::new());
    *engine.counters.lock().unwrap() = Counters::Gated(body, gate.clone());
    let reads = || engine.reads.load(Ordering::SeqCst);
    let before = reads();
    until("a held read", || async { reads() > before }).await;
    let held = Instant::now();
    engine.release.notify_one();
    assert!(answer_of(first).await.contains("200"));
    watcher.until("the first over", |f| under_way(f) == 0).await;
    let _second = node.post(false).await;
    watcher.until("the second", |f| under_way(f) == 1).await;
    *engine.counters.lock().unwrap() = Counters::Hang;
    // Within the bound of a reading, or the gateway has given it up.
    assert!(held.elapsed() < Duration::from_millis(800), "too slow");
    gate.notify_one();

    let end = tokio::time::Instant::now() + EVERY * 10;
    while let Ok(frame) = tokio::time::timeout_at(end, read_frame(&mut watcher.0)).await {
        let frame = frame.expect("the stream ended");
        if frame.get("heartbeat").is_none() {
            assert_eq!(counts(&frame), json!([null, null, null]), "{frame}");
        }
    }
}
