//! GS111g2: the admin socket (ARCHITECTURE.md, "The routing synopsis for the web UI").
//! Every socket sits under a temp dir; the peer rule is tested as a pure function and the
//! socket with the test's own uid injected as the bff's.

use crate::admin::{admits, serve};
use crate::state::{Answer, Backend, BackendState, Model};
use crate::{Gateway, LogSink, Shared};
use pai_core::client::pipe::{read_frame, write_frame};
use serde_json::{json, Value};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

struct NullLog;

impl LogSink for NullLog {
    fn line(&self, _line: &str) {}
}

fn own_uid(dir: &Path) -> u32 {
    std::fs::metadata(dir).unwrap().uid()
}

fn ready_shared() -> Arc<Shared> {
    let shared = Gateway::new(Arc::new(NullLog)).shared.clone();
    shared.install(Answer {
        keys: vec![],
        backends: vec![Backend {
            name: "llama.cpp-0f902a3d".into(),
            address: "127.0.0.1:20000".parse().unwrap(),
            state: BackendState::Stopped,
            startable: false,
            models: vec![Model {
                name: "alpha".into(),
                profile: "p1".into(),
                tags: Vec::new(),
                usage: None,
                config: None,
            }],
        }],
        keyless: true,
    });
    shared
}

fn connect(path: &Path) -> UnixStream {
    let stream = UnixStream::connect(path).expect("the socket exists");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

/// One request frame, then the answer frame as JSON; `None` when the peer closed with no frame.
fn ask(path: &Path, request: &Value) -> Option<Value> {
    let mut stream = connect(path);
    let _ = write_frame(&mut stream, request.to_string().as_bytes());
    match read_frame(&mut stream) {
        Ok(Some(body)) => Some(serde_json::from_slice(&body).expect("a JSON frame")),
        _ => None,
    }
}

fn fixed(uid: Option<u32>) -> crate::admin::BffUid {
    Arc::new(move || uid)
}

fn sock(dir: &Path) -> PathBuf {
    dir.join("admin.sock")
}

#[test]
fn gs111_admits_the_bff_uid_only_and_never_root() {
    assert!(admits(990, Some(990)));
    assert!(!admits(1000, Some(990)));
    assert!(!admits(0, Some(0)), "root is not served");
    assert!(!admits(0, Some(990)));
    assert!(!admits(990, None), "an unknown bff refuses everyone");
    assert!(!admits(0, None));
}

#[tokio::test(flavor = "multi_thread")]
async fn gs111_the_bff_gets_one_answer_frame_with_done() {
    let dir = tempfile::tempdir().unwrap();
    let shared = ready_shared();
    let _task = serve(
        sock(dir.path()),
        shared.clone(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    let answer = ask(&sock(dir.path()), &json!({"read": "routes"})).expect("an answer frame");
    assert_eq!(answer["done"], true);
    let mut expected = shared.synopsis().unwrap();
    expected["done"] = json!(true);
    assert_eq!(answer, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn gs111_no_answer_from_the_source_yet_is_not_ready() {
    let dir = tempfile::tempdir().unwrap();
    let shared = Gateway::new(Arc::new(NullLog)).shared.clone();
    let _task = serve(sock(dir.path()), shared, fixed(Some(own_uid(dir.path()))))
        .await
        .unwrap();
    let answer = ask(&sock(dir.path()), &json!({"read": "routes"})).expect("an error frame");
    assert_eq!(answer, json!({"error": "not-ready", "done": true}));
}

#[tokio::test(flavor = "multi_thread")]
async fn gs111_another_request_is_unknown_read() {
    let dir = tempfile::tempdir().unwrap();
    let _task = serve(
        sock(dir.path()),
        ready_shared(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    for request in [
        json!({"read": "keys"}),
        // SH11f: the live charts come from the observer.
        json!({"read": "speeds"}),
        json!({"write": "routes"}),
        json!([1]),
    ] {
        let answer = ask(&sock(dir.path()), &request).expect("an error frame");
        assert_eq!(
            answer,
            json!({"error": "unknown-read", "done": true}),
            "{request}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn gs111_another_uid_is_closed_with_no_frame() {
    let dir = tempfile::tempdir().unwrap();
    let other = own_uid(dir.path()) + 1;
    let _task = serve(sock(dir.path()), ready_shared(), fixed(Some(other)))
        .await
        .unwrap();
    assert_eq!(ask(&sock(dir.path()), &json!({"read": "routes"})), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn gs111_an_unknown_bff_refuses_everyone() {
    let dir = tempfile::tempdir().unwrap();
    let _task = serve(sock(dir.path()), ready_shared(), fixed(None))
        .await
        .unwrap();
    assert_eq!(ask(&sock(dir.path()), &json!({"read": "routes"})), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn gs111_a_stale_file_at_the_path_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(sock(dir.path()), b"left by a crash").unwrap();
    let _task = serve(
        sock(dir.path()),
        ready_shared(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    assert!(ask(&sock(dir.path()), &json!({"read": "routes"})).is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn gs111_the_socket_mode_is_0666() {
    let dir = tempfile::tempdir().unwrap();
    let _task = serve(
        sock(dir.path()),
        ready_shared(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    let mode = std::fs::metadata(sock(dir.path()))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o666, "mode {mode:o}");
}

#[tokio::test(flavor = "multi_thread")]
async fn gs111_the_fifth_concurrent_connection_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let _task = serve(
        sock(dir.path()),
        ready_shared(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    // four connections held open, each waiting for its request
    let mut held: Vec<UnixStream> = (0..4).map(|_| connect(&sock(dir.path()))).collect();
    // the fifth is closed at accept: no frame, even though it sends a good request
    assert_eq!(ask(&sock(dir.path()), &json!({"read": "routes"})), None);
    // the four are still served
    for stream in &mut held {
        write_frame(stream, br#"{"read":"routes"}"#).unwrap();
        let body = read_frame(stream)
            .unwrap()
            .expect("a served connection answers");
        let answer: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(answer["done"], true);
    }
}

/// GS111g2 review D2: the uid is asked at each connection, not once at start: a lookup that
/// first answers `None` refuses the first connection and serves the second.
#[tokio::test(flavor = "multi_thread")]
async fn gs111_the_bff_uid_is_looked_up_at_each_connection() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = tempfile::tempdir().unwrap();
    let own = own_uid(dir.path());
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = asked.clone();
    let lookup: crate::admin::BffUid = Arc::new(move || {
        // the first answer is "no such account yet", every later one the test's uid
        (counter.fetch_add(1, Ordering::SeqCst) > 0).then_some(own)
    });
    let _task = serve(sock(dir.path()), ready_shared(), lookup)
        .await
        .unwrap();
    assert_eq!(
        ask(&sock(dir.path()), &json!({"read": "routes"})),
        None,
        "the first is refused"
    );
    let second = ask(&sock(dir.path()), &json!({"read": "routes"}));
    assert!(second.is_some(), "the second is served with no restart");
    assert_eq!(asked.load(Ordering::SeqCst), 2, "one lookup per connection");
}

/// GS111g2 review: a connection that sends nothing is closed within the 2 s bound and its
/// place is freed.
#[tokio::test(flavor = "multi_thread")]
async fn gs111_a_silent_connection_is_closed_within_the_bound_and_frees_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let _task = serve(
        sock(dir.path()),
        ready_shared(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    let started = std::time::Instant::now();
    let mut held: Vec<UnixStream> = (0..4).map(|_| connect(&sock(dir.path()))).collect();
    for stream in &mut held {
        assert!(
            !matches!(read_frame(stream), Ok(Some(_))),
            "a silent connection gets no frame"
        );
    }
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "closed by the bound: {:?}",
        started.elapsed()
    );
    let answer = ask(&sock(dir.path()), &json!({"read": "routes"}));
    assert!(
        answer.is_some(),
        "the freed places serve a fifth connection"
    );
}

/// GS111g2 review: a request frame over 1 KiB closes with no frame.
#[tokio::test(flavor = "multi_thread")]
async fn gs111_a_request_over_one_kib_is_closed_with_no_frame() {
    let dir = tempfile::tempdir().unwrap();
    let _task = serve(
        sock(dir.path()),
        ready_shared(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    let padded = json!({"read": "routes", "pad": "x".repeat(2000)});
    assert_eq!(ask(&sock(dir.path()), &padded), None);
    // positive control: a normal request on a new connection is served
    assert!(ask(&sock(dir.path()), &json!({"read": "routes"})).is_some());
}

/// LT1: with nobody watching no traffic frame is built, however many requests pass;
/// `Gateway::traffic_frames` counts the frames built.
#[tokio::test(flavor = "multi_thread")]
async fn lt1_no_frame_is_built_with_no_watcher() {
    use axum::body::Body;
    use tower::ServiceExt;
    let dir = tempfile::tempdir().unwrap();
    let gateway = Gateway::new(Arc::new(NullLog));
    gateway.shared.install(Answer {
        keys: vec![],
        backends: vec![],
        keyless: true,
    });
    let _task = serve(
        sock(dir.path()),
        gateway.shared.clone(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    for _ in 0..3 {
        let request = axum::http::Request::post("/v1/chat/completions")
            .body(Body::from(r#"{"model":"none"}"#))
            .unwrap();
        let response = gateway.router().oneshot(request).await.unwrap();
        assert_eq!(response.status(), 404);
    }
    assert_eq!(gateway.traffic_frames(), 0, "built for nobody");
    // positive control: a watcher's first frame is a built one
    let path = sock(dir.path());
    let frame = tokio::task::spawn_blocking(move || ask(&path, &json!({"read": "traffic"})))
        .await
        .unwrap()
        .expect("a frame");
    assert!(frame["traffic"].is_array(), "{frame}");
    assert!(gateway.traffic_frames() > 0);
}

/// An engine that lists `alpha` and never sends a first byte of any other answer.
async fn silent_engine() -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut head = [0u8; 4096];
            let n = socket.read(&mut head).await.unwrap_or(0);
            if head[..n].starts_with(b"GET ") {
                let body = r#"{"data":[{"id":"alpha","source":"preset"}]}"#;
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
            } else {
                held.push(socket);
            }
        }
    });
    address
}

/// The stream's next traffic frames, up to the first that satisfies `ok`.
fn frames_until(stream: &mut UnixStream, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut last = Value::Null;
    while std::time::Instant::now() < deadline {
        let Ok(Some(body)) = read_frame(stream) else {
            break;
        };
        let frame: Value = serde_json::from_slice(&body).expect("a JSON frame");
        if frame.get("heartbeat").is_some() {
            continue;
        }
        if ok(&frame) {
            return frame;
        }
        last = frame;
    }
    panic!("never {what}; the last frame: {last}");
}

/// The row counted on the model `alpha`.
fn alpha_row(frame: &Value) -> &Value {
    let rows = frame["traffic"].as_array().expect("traffic");
    rows.iter()
        .find(|row| row["model"] == "alpha")
        .unwrap_or(&Value::Null)
}

/// LT1: a request that runs into the first-byte limit is no longer under way.
#[tokio::test(flavor = "multi_thread")]
async fn lt1_an_engine_with_no_first_byte_leaves_nothing_under_way() {
    use axum::body::Body;
    use tower::ServiceExt;
    let dir = tempfile::tempdir().unwrap();
    let mut limits = crate::Limits::DESIGN;
    limits.first_byte = Duration::from_secs(1);
    let gateway = Gateway::new(Arc::new(NullLog)).with_limits(limits);
    let mut answer = ready_shared().lock().answer.as_deref().unwrap().clone();
    answer.backends[0].state = BackendState::Running;
    answer.backends[0].address = silent_engine().await;
    gateway.shared.install(answer);
    gateway.probe_round().await;
    let _task = serve(
        sock(dir.path()),
        gateway.shared.clone(),
        fixed(Some(own_uid(dir.path()))),
    )
    .await
    .unwrap();
    let mut stream = connect(&sock(dir.path()));
    write_frame(&mut stream, br#"{"read":"traffic"}"#).unwrap();

    let request = axum::http::Request::post("/v1/chat/completions")
        .body(Body::from(r#"{"model":"alpha"}"#))
        .unwrap();
    let asked = tokio::spawn(gateway.router().oneshot(request));
    // Positive control: the request is counted while the engine is silent.
    let mut stream = tokio::task::spawn_blocking(move || {
        frames_until(&mut stream, "working", |f| alpha_row(f)["working"] == 1);
        stream
    })
    .await
    .unwrap();
    let response = asked.await.unwrap().unwrap();
    assert_eq!(response.status(), 504);
    drop(response);
    tokio::task::spawn_blocking(move || {
        frames_until(&mut stream, "idle after the timeout", |f| {
            let row = alpha_row(f);
            row["sent"] == 1
                && [
                    "queued",
                    "receiving",
                    "held",
                    "reading",
                    "working",
                    "answering",
                ]
                .iter()
                .all(|phase| {
                    f["traffic"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|r| r[*phase] == 0)
                })
        })
    })
    .await
    .unwrap();
}
