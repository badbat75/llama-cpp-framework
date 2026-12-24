//! GW4a review pins: the cases the review found untested. Each test is one
//! behaviour; waits are bounded. Some have no injected bound in the design yet,
//! named where they are used.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use common::*;
use pai_gateway::listener::serve;
use pai_gateway::{Gateway, Limits, LogSink};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{oneshot, Notify};

const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;

fn limits(f: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits::DESIGN;
    f(&mut limits);
    limits
}

fn request_lines(log: &Memory) -> Vec<Value> {
    log.lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["event"] == "request")
        .collect()
}

/// Waits (bounded) until a request line `pick` accepts, and returns it.
async fn wait_line(log: &Memory, pick: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(WAIT, async {
        loop {
            if let Some(line) = request_lines(log).into_iter().find(|v| pick(v)) {
                return line;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("no request line matched within the bound")
}

/// A listener over a gateway whose source lists `up`'s backends (none when empty).
async fn listening(
    members: &[(&str, &Upstream)],
    limits: Limits,
) -> (
    std::net::SocketAddr,
    oneshot::Sender<()>,
    tokio::task::JoinHandle<std::io::Result<()>>,
    Arc<Memory>,
) {
    let memory = Arc::new(Memory::default());
    let log: Arc<dyn LogSink> = memory.clone();
    let gateway = Arc::new(Gateway::new(log.clone()).with_limits(limits));
    let key = drawn("0000000a", 0xa1);
    let backends = members
        .iter()
        .map(|(name, up)| backend(name, up.addr, "running", &[("alpha", "p1")]))
        .collect();
    let source = FakeSource::answering(config(&[&key], backends));
    gateway.pull(&source);
    gateway.probe_round().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let serving = tokio::spawn(serve(listener, gateway, limits, log, async {
        let _ = stop_rx.await;
    }));
    (addr, stop_tx, serving, memory)
}

/// Reads until `count` status lines `HTTP/1.1 401` are in, pausing `pause` between reads.
async fn read_401s(socket: &mut TcpStream, count: usize, pause: Duration) -> usize {
    let mut seen = Vec::new();
    let mut chunk = [0u8; 4096];
    let done = tokio::time::timeout(WAIT, async {
        loop {
            let found = String::from_utf8_lossy(&seen)
                .matches("HTTP/1.1 401")
                .count();
            if found >= count {
                return found;
            }
            let n = socket.read(&mut chunk).await.unwrap_or(0);
            if n == 0 {
                return found;
            }
            seen.extend_from_slice(&chunk[..n]);
            tokio::time::sleep(pause).await;
        }
    })
    .await;
    done.unwrap_or(0)
}

// 1. A client that pipelines and never reads.

#[tokio::test]
async fn gw4_a_client_that_never_reads_is_closed_within_the_stall_bound() {
    // Each keyed `GET /v1/models` answers a listing of 2000 names (about 70 KB), so the
    // answers fill the buffers of the socket after a few requests, and the writes stall.
    let names: Vec<String> = (0..2000).map(|i| format!("model-{i:04}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let pairs: Vec<(&str, &str)> = refs.iter().map(|n| (*n, "p1")).collect();
    let up = Upstream::start(&refs, json_answer("{}")).await;
    let key = drawn("0000000a", 0xa1);
    let answer = config(&[&key], vec![backend("llm", up.addr, "running", &pairs)]);
    let memory = Arc::new(Memory::default());
    let log: Arc<dyn LogSink> = memory.clone();
    let gateway = Arc::new(
        Gateway::new(log.clone()).with_limits(limits(|l| l.stall = Duration::from_millis(300))),
    );
    gateway.pull(&FakeSource::answering(answer));
    gateway.probe_round().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let limits = limits(|l| l.stall = Duration::from_millis(300));
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let _serving = tokio::spawn(serve(listener, gateway, limits, log, async {
        let _ = stop_rx.await;
    }));
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    let socket = socket.connect(addr).await.unwrap();
    let (reader, mut writer) = socket.into_split();
    // Never read from `reader`. The writer finishes only if the gateway keeps reading.
    let request = format!(
        "GET /v1/models HTTP/1.1\r\nHost: g\r\nAuthorization: Bearer {}\r\n\r\n",
        key.text
    );
    let writing = tokio::spawn(async move {
        for _ in 0..300_000 {
            if writer.write_all(request.as_bytes()).await.is_err() {
                return Err(());
            }
        }
        Ok(())
    });
    let result = tokio::time::timeout(WAIT, writing)
        .await
        .expect("the gateway kept a client that never reads")
        .unwrap();
    assert!(result.is_err(), "the client's writes were never refused");
    drop(reader);
    let _ = stop_tx.send(());
}

#[tokio::test]
async fn gw4_a_client_request_with_both_content_length_and_transfer_encoding_is_refused() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let mut socket = TcpStream::connect(rig.addr).await.unwrap();
    let request = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: g\r\nAuthorization: {}\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\n",
        rig.bearer()
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(WAIT, socket.read_to_end(&mut answer)).await;
    let text = String::from_utf8_lossy(&answer).into_owned();
    let status: u16 = text
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no status line: {text:?}"));
    // Assumption: hyper refuses the request as malformed (400); the point is that it is not relayed.
    assert!(
        (400..500).contains(&status),
        "a request with both framings was not refused: {status}"
    );
    assert_eq!(up.hits(), 0, "the request was relayed");
}

#[tokio::test]
async fn gw4_a_slow_but_reading_client_is_not_closed() {
    let (addr, _stop, _serving, _log) =
        listening(&[], limits(|l| l.stall = Duration::from_millis(500))).await;
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let mut pipelined = Vec::new();
    for _ in 0..30 {
        pipelined.extend_from_slice(b"GET /v1/models HTTP/1.1\r\nHost: g\r\n\r\n");
    }
    socket.write_all(&pipelined).await.unwrap();
    let answers = read_401s(&mut socket, 30, Duration::from_millis(50)).await;
    assert_eq!(answers, 30, "a reading client lost its answers");
}

// 2. The head is sent, then the backend's body stops.

#[tokio::test]
async fn gw4_a_backend_body_that_stops_after_its_head_ends_the_client_body_in_error_and_frees_the_place(
) {
    // Assumption: the injected idle bound after the head is `first_byte` (the design gives
    // no bound for a stream after its head; see the report).
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {}\n\n".to_vec(),
            rest: Vec::new(),
            release: Arc::new(Notify::new()),
        },
    )
    .await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.first_byte = Duration::from_millis(300);
        })),
    )
    .await;
    let auth = rig.bearer();
    let mut live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA.into(),
    )
    .await
    .unwrap();
    let first = tokio::time::timeout(WAIT, live.next_chunk())
        .await
        .expect("no first chunk");
    assert!(
        first.is_some_and(|c| c.is_ok()),
        "the first chunk did not arrive"
    );
    let next = tokio::time::timeout(WAIT, live.next_chunk())
        .await
        .expect("the stopped body did not end within the bound");
    assert!(
        matches!(next, Some(Err(_))),
        "the client's body ended cleanly, not in error: {next:?}"
    );
    let line = wait_line(&rig.log, |v| v["outcome"] == "upstream-error").await;
    assert_eq!(line["status"], 200);
    up.set(json_answer("{}"));
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200, "the place was not freed");
}

// 3. A backend's own 503 or 502 is relayed; failed connections alone are our 502.

#[tokio::test]
async fn gw4_a_lone_backends_503_is_relayed_with_its_retry_after() {
    let up = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 503,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Retry-After".into(), "2".into()),
            ],
            body: br#"{"error":"loading"}"#.to_vec(),
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA.into(),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 503);
    assert_eq!(live.headers.get("retry-after").unwrap(), "2");
    assert_eq!(live.all().await, br#"{"error":"loading"}"#);
}

#[tokio::test]
async fn gw4_a_lone_backends_502_is_relayed_as_it_is() {
    let up = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 502,
            headers: vec![],
            body: b"bad gateway".to_vec(),
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 502);
    assert_eq!(body, "bad gateway", "the backend's 502 was replaced");
}

#[tokio::test]
async fn gw4_two_backends_both_answering_503_relay_the_second_answer() {
    let answer = |body: &'static [u8]| Script::Answer {
        status: 503,
        headers: vec![],
        body: body.to_vec(),
    };
    let a = Upstream::start(&["alpha"], answer(b"A")).await;
    let b = Upstream::start(&["alpha"], answer(b"B")).await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 503);
    assert_eq!(body, "B", "the second backend's answer is the one relayed");
    assert_eq!((a.hits(), b.hits()), (1, 1));
}

#[tokio::test]
async fn gw4_failed_connections_alone_are_502_upstream_failed() {
    let a = Upstream::start(&["alpha"], json_answer("{}")).await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    a.stop();
    b.stop();
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 502);
    assert!(body.contains("upstream_failed"), "{body}");
}

// 4. After a tried backend, nothing left is 502; the retry keeps the first profile.

#[tokio::test]
async fn gw4_after_a_tried_backend_nothing_left_is_502_not_503_or_404() {
    let a = Upstream::start(&["alpha"], Script::Lost).await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    b.stop();
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 502, "{body}");
    assert!(body.contains("upstream_failed"), "{body}");
}

#[tokio::test]
async fn gw4_the_retry_stays_on_the_first_choices_profile() {
    let a = Upstream::start(&["alpha"], Script::Lost).await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p2")][..]),
        ],
        None,
    )
    .await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 502, "the retry went to another profile");
    assert_eq!(b.hits(), 0);
}

// 5. A refused connect takes the backend down at once.
// Unix only, as the gateway is Linux only: Windows retries a refused loopback
// connect for longer than the test's timings allow.

#[cfg(unix)]
#[tokio::test]
async fn gw4_a_refused_connect_takes_the_backend_down_for_the_next_request() {
    let a = Upstream::start(&["alpha"], json_answer("{}")).await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    a.stop();
    let auth = rig.bearer();
    let (first, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(first, 200);
    let (second, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(second, 200);
    let lines: Vec<Value> = request_lines(&rig.log)
        .into_iter()
        .filter(|v| v["route"] == "/v1/chat/completions")
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[1]["retried"], false,
        "the second request met the refused backend again: {lines:?}"
    );
    assert_eq!(lines[1]["backend"], "b");
}

// 6. The full line: once, while at the cap, though places free and refill.

#[tokio::test]
async fn gw4_the_full_line_is_written_once_across_refills() {
    let (addr, _stop, _serving, log) = listening(&[], limits(|l| l.connections = 1)).await;
    let mut holder = TcpStream::connect(addr).await.unwrap();
    holder
        .write_all(b"GET /v1/models HTTP/1.1\r\nHost: g\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(read_401s(&mut holder, 1, Duration::ZERO).await, 1);
    let mut waiting = TcpStream::connect(addr).await.unwrap();
    waiting
        .write_all(b"GET /v1/models HTTP/1.1\r\nHost: g\r\n\r\n")
        .await
        .unwrap();
    let mut later = TcpStream::connect(addr).await.unwrap();
    later
        .write_all(b"GET /v1/models HTTP/1.1\r\nHost: g\r\n\r\n")
        .await
        .unwrap();
    tokio::time::timeout(WAIT, async {
        while !log.lines().iter().any(|l| l.contains(r#""state":"full""#)) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("no full line");
    drop(holder);
    // The waiting connection takes the freed place and keeps it (keep-alive).
    assert_eq!(
        read_401s(&mut waiting, 1, Duration::ZERO).await,
        1,
        "the freed place was not used"
    );
    let count = log
        .lines()
        .iter()
        .filter(|l| l.contains(r#""state":"full""#))
        .count();
    assert_eq!(
        count, 1,
        "the full line was written again after the places refilled"
    );
}

// 7. A non-boolean stream is not streamed, and its body is relayed.

#[tokio::test]
async fn gw4_a_non_boolean_stream_is_not_streamed_and_its_body_is_relayed() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let zeros = vec!["0"; 200_000].join(",");
    for stream in [format!("[{zeros}]"), r#""yes""#.to_string()] {
        let body = format!(r#"{{"model":"alpha","stream":{stream}}}"#);
        let (status, _, _) = post(
            rig.addr,
            "/v1/chat/completions",
            &[("authorization", &rig.bearer())],
            &body,
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(
            up.seen().last().unwrap().body,
            body.as_bytes(),
            "the body was not relayed unchanged"
        );
    }
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    assert_eq!(line["stream"], false);
}

// 8. Tokens of the endpoints that name them differently, the first byte, and overflow.

#[tokio::test]
async fn gw4_the_line_takes_the_prompt_tokens_of_an_embeddings_answer() {
    let up = Upstream::start(
        &["alpha"],
        json_answer(r#"{"object":"list","usage":{"prompt_tokens":5,"total_tokens":5},"data":[]}"#),
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/embeddings",
        &[("authorization", &rig.bearer())],
        r#"{"model":"alpha","input":"x"}"#,
    )
    .await;
    assert_eq!(status, 200);
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/embeddings").await;
    assert_eq!(line["prompt_tokens"], 5);
    assert!(
        line.get("completion_tokens").is_none_or(Value::is_null),
        "{line}"
    );
}

#[tokio::test]
async fn gw4_the_line_takes_input_and_output_tokens_of_a_responses_answer() {
    let up = Upstream::start(
        &["alpha"],
        json_answer(r#"{"object":"response","usage":{"input_tokens":6,"output_tokens":2,"total_tokens":8}}"#),
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/responses",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/responses").await;
    assert_eq!(
        (
            line["prompt_tokens"].clone(),
            line["completion_tokens"].clone()
        ),
        (6.into(), 2.into())
    );
}

#[tokio::test]
async fn gw4_the_line_takes_the_tokens_of_a_streamed_responses_answer() {
    let release = Arc::new(Notify::new());
    release.notify_one();
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {\"type\":\"response.created\"}\n\n".to_vec(),
            rest: b"data: {\"type\":\"response.completed\",\"response\":{\"usage\":{\"input_tokens\":6,\"output_tokens\":2}}}\n\n".to_vec(),
            release,
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/responses",
        &[("authorization", &rig.bearer())],
        r#"{"model":"alpha","stream":true}"#.into(),
    )
    .await
    .unwrap();
    let _ = live.all().await;
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/responses").await;
    assert_eq!(
        (
            line["prompt_tokens"].clone(),
            line["completion_tokens"].clone()
        ),
        (6.into(), 2.into())
    );
}

#[tokio::test]
async fn gw4_the_first_byte_ms_is_the_first_data_byte_not_a_comment() {
    let release = Arc::new(Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b": keep-alive\n\n".to_vec(),
            rest: b"data: [DONE]\n\n".to_vec(),
            release: release.clone(),
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let mut live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        r#"{"model":"alpha","stream":true}"#.into(),
    )
    .await
    .unwrap();
    let _ = tokio::time::timeout(WAIT, live.next_chunk()).await;
    // The first data byte comes 200 ms after the comment.
    tokio::time::sleep(Duration::from_millis(200)).await;
    release.notify_one();
    let _ = live.all().await;
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    let first = line["first_byte_ms"].as_u64().expect("no first_byte_ms");
    assert!(
        first >= 150,
        "first_byte_ms counted the comment: {first} ms"
    );
}

#[tokio::test]
async fn gw4_timings_that_overflow_do_not_panic() {
    let up = Upstream::start(
        &["alpha"],
        json_answer(r#"{"timings":{"prompt_n":18446744073709551615,"cache_n":1,"predicted_n":2}}"#),
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    assert_eq!(line["completion_tokens"], 2);
}

// 9. The 404 line names the model; a client gone mid-body is client-closed.

#[tokio::test]
async fn gw4_the_404_line_names_the_model_cut_to_256_characters() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let name = "m".repeat(300);
    let body = format!(r#"{{"model":"{name}"}}"#);
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        &body,
    )
    .await;
    assert_eq!(status, 404);
    let line = wait_line(&rig.log, |v| v["status"] == 404).await;
    assert_eq!(
        line["model"].as_str().map(|m| m.chars().count()),
        Some(256),
        "{line}"
    );
}

#[tokio::test]
async fn gw4_a_client_gone_mid_body_is_client_closed() {
    let release = Arc::new(Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"{\"partial\":".to_vec(),
            rest: b"1}".to_vec(),
            release,
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let mut live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA.into(),
    )
    .await
    .unwrap();
    let _ = tokio::time::timeout(WAIT, live.next_chunk()).await;
    drop(live);
    let line = wait_line(&rig.log, |v| v["outcome"] == "client-closed").await;
    assert_eq!(line["status"], 200);
}

// 10. A backend's malformed answer.

#[tokio::test]
async fn gw4_a_backend_101_is_upstream_failed() {
    let up = Upstream::start(
        &["alpha"],
        Script::Raw(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: x\r\nConnection: Upgrade\r\n\r\n"
                .to_vec(),
        ),
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 502, "{body}");
    assert!(body.contains("upstream_failed"), "{body}");
}

#[tokio::test]
async fn gw4_an_answer_cut_short_ends_the_client_body_in_error_with_upstream_error() {
    let up = Upstream::start(
        &["alpha"],
        Script::Raw(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 100\r\nConnection: close\r\n\r\n{\"a\":1}".to_vec()),
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let mut live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA.into(),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 200);
    let mut ended_in_error = false;
    while let Some(chunk) = tokio::time::timeout(WAIT, live.next_chunk())
        .await
        .expect("the body did not end")
    {
        if chunk.is_err() {
            ended_in_error = true;
            break;
        }
    }
    assert!(
        ended_in_error,
        "a cut answer ended the client's body cleanly"
    );
    let line = wait_line(&rig.log, |v| v["outcome"] == "upstream-error").await;
    assert_eq!(line["status"], 200);
}

/// Assumption: a response that carries both `Content-Length` and `Transfer-Encoding`
/// is refused as a malformed answer (502), as RFC 9112 section 6.3 requires of a client.
#[tokio::test]
async fn gw4_conflicting_content_length_and_transfer_encoding_is_refused() {
    let up = Upstream::start(
        &["alpha"],
        Script::Raw(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\n".to_vec()),
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 502, "{body}");
}

// 11. Choice order by the probe's status: loaded first, then loading, before in flight.

#[tokio::test]
async fn gw4_a_loaded_instance_is_chosen_before_a_loading_one() {
    let loading = Upstream::start_with_status(&["alpha"], "loading", json_answer("{}")).await;
    let loaded = Upstream::start_with_status(&["alpha"], "loaded", json_answer("{}")).await;
    let rig = rig(
        &[
            ("a", &loading, &[("alpha", "p1")][..]),
            ("b", &loaded, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        (loading.hits(), loaded.hits()),
        (0, 1),
        "a loading instance was chosen before a loaded one"
    );
}

#[tokio::test]
async fn gw4_a_busy_loaded_instance_is_chosen_before_an_idle_loading_one() {
    let release = Arc::new(Notify::new());
    let loaded = Upstream::start_with_status(
        &["alpha"],
        "loaded",
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let loading = Upstream::start_with_status(&["alpha"], "loading", json_answer("{}")).await;
    let rig = rig(
        &[
            ("a", &loaded, &[("alpha", "p1")][..]),
            ("b", &loading, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let auth = rig.bearer();
    let held = tokio::spawn({
        let (addr, auth) = (rig.addr, auth.clone());
        async move {
            send(
                addr,
                "POST",
                "/v1/chat/completions",
                &[("authorization", &auth)],
                ALPHA.into(),
            )
            .await
        }
    });
    loaded.wait_hits(1).await;
    let second = tokio::spawn({
        let (addr, auth) = (rig.addr, auth.clone());
        async move {
            send(
                addr,
                "POST",
                "/v1/chat/completions",
                &[("authorization", &auth)],
                ALPHA.into(),
            )
            .await
        }
    });
    loaded.wait_hits(2).await;
    release.notify_one();
    release.notify_one();
    let _ = held.await;
    let _ = second.await;
    assert_eq!(
        (loaded.hits(), loading.hits()),
        (2, 0),
        "an idle loading instance took the second request"
    );
}

// 12. Driver ending early: not reachable (the driver ends only on a stop or a panic
// of its own loop); no test. The stop test's temp dir is kept by its owner.

// 13. A held 503 is relayed when the second choice cannot answer; our 502 is not used.
// Not pinned: a second choice of NotListed. After a first choice that listed the name,
// some running backend still lists it, so the relay cannot reach NotListed on a retry.

fn held_503(body: &'static [u8]) -> Script {
    Script::Answer {
        status: 503,
        headers: vec![("Retry-After".into(), "2".into())],
        body: body.to_vec(),
    }
}

#[tokio::test]
async fn gw4_after_a_held_503_a_second_choice_with_nothing_up_relays_the_503() {
    let a = Upstream::start(&["alpha"], held_503(b"A503")).await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    b.stop();
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA.into(),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 503, "the held 503 was replaced");
    assert_eq!(live.all().await, b"A503");
    assert_eq!(b.hits(), 0);
}

#[tokio::test]
async fn gw4_after_a_held_503_a_second_reply_of_1xx_relays_the_503() {
    let a = Upstream::start(&["alpha"], held_503(b"A503")).await;
    let b = Upstream::start(
        &["alpha"],
        Script::Raw(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: x\r\nConnection: Upgrade\r\n\r\n"
                .to_vec(),
        ),
    )
    .await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 503, "{body}");
    assert_eq!(body, "A503");
}

#[tokio::test]
async fn gw4_after_a_held_503_a_second_reply_with_both_framings_relays_the_503() {
    let a = Upstream::start(&["alpha"], held_503(b"A503")).await;
    let b = Upstream::start(
        &["alpha"],
        Script::Raw(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\n".to_vec()),
    )
    .await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 503, "{body}");
    assert_eq!(body, "A503");
}
