//! BL4d: the leftovers of the gateway's serve set: one connection cap for all
//! its sockets, one line for an address that keeps failing to open, a socket
//! that ends on its own fails the service, and a stop that waits for the
//! sockets a follow closed. Interface list and ticks are fake; waits are bounded.

mod common;

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::relay::*;
use common::*;
use pai_core::bind::Interface;
use pai_gateway::run::{serve_set, Cadence, Net};
use pai_gateway::{LogSink, Source};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const WAIT: Duration = Duration::from_secs(10);

/// `InFlight` 1 and `QueueLength` 0: a cap of 1 + 0 + 256 held + 32 connections.
const CAP: usize = 289;

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("a loopback port")
        .local_addr()
        .expect("an address")
        .port()
}

fn at(last: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(127, 0, 0, last))
}

fn wlan(lasts: &[u8]) -> Vec<Interface> {
    vec![Interface {
        name: "wlan-test".to_string(),
        addrs: lasts.iter().map(|last| at(*last)).collect(),
    }]
}

fn ini(dir: &tempfile::TempDir, port: u16, more: &str) -> PathBuf {
    let path = dir.path().join("gateway.ini");
    std::fs::write(
        &path,
        format!("[Gateway]\nBind = wlan-test\nPort = {port}\n{more}"),
    )
    .expect("write gateway.ini");
    path
}

fn cadence(stop_grace: Duration) -> Cadence {
    Cadence {
        pull: Duration::from_millis(10),
        pull_bound: Duration::from_secs(1),
        probe: Duration::from_millis(10),
        stop_grace,
    }
}

struct Machine {
    list: Arc<Mutex<Vec<Interface>>>,
    reads: Arc<AtomicUsize>,
    ticks: tokio::sync::mpsc::UnboundedSender<()>,
}

fn machine(list: Vec<Interface>) -> (Net, Machine) {
    let list = Arc::new(Mutex::new(list));
    let reads = Arc::new(AtomicUsize::new(0));
    let (ticks, rx) = tokio::sync::mpsc::unbounded_channel();
    let (read, count) = (list.clone(), reads.clone());
    let net = Net {
        interfaces: Box::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
            read.lock().expect("the list").clone()
        }),
        ticks: rx,
        admin_path: None,
        bff_uid: Arc::new(|| None),
    };
    (net, Machine { list, reads, ticks })
}

impl Machine {
    fn set_and_reread(&self, list: Vec<Interface>) {
        *self.list.lock().expect("the list") = list;
        self.ticks.send(()).expect("the gateway takes ticks");
    }

    /// `n` re-reads of the same list, then one more read: the first `n` are done.
    async fn reread_done(&self, n: usize) {
        let from = self.reads.load(Ordering::SeqCst);
        for _ in 0..=n {
            self.ticks.send(()).expect("the gateway takes ticks");
        }
        let deadline = Instant::now() + WAIT;
        while self.reads.load(Ordering::SeqCst) < from + n + 1 {
            assert!(Instant::now() < deadline, "the re-reads never ran");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

async fn status_on(addr: SocketAddr, key: &str) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(addr).await?;
    let request = format!(
        "GET /v1/models HTTP/1.1\r\nHost: gateway\r\nAuthorization: Bearer {key}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await?;
    Ok(String::from_utf8_lossy(&response)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string())
}

async fn until_200(addr: SocketAddr, key: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(line) = status_on(addr, key).await {
            if line.starts_with("HTTP/1.1 200") {
                return;
            }
        }
        assert!(Instant::now() < deadline, "{addr} never answered 200");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn until_refused(addr: SocketAddr) {
    let deadline = Instant::now() + WAIT;
    while std::net::TcpStream::connect(addr).is_ok() {
        assert!(Instant::now() < deadline, "{addr} still accepts");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Waits until the gateway's own listing names `model`: a probe the upstream
/// answered may not be applied yet.
async fn until_listed(addr: SocketAddr, auth: &str, model: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        let live = send(
            addr,
            "GET",
            "/v1/models",
            &[("authorization", auth)],
            Vec::new(),
        )
        .await
        .expect("an answer");
        let listing: serde_json::Value =
            serde_json::from_slice(&live.all().await).expect("a JSON listing");
        let listed = listing["data"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["id"] == model));
        if listed {
            return;
        }
        assert!(Instant::now() < deadline, "{model} never listed: {listing}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bl4d_a_the_connection_cap_is_one_for_every_socket_of_the_set() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(&dir, port, "InFlight = 1\nQueueLength = 0\n");
    let key = drawn("00000010", 0x10);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let (net, _machine) = machine(wlan(&[2, 3]));
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(
        path,
        source,
        log,
        cadence(Duration::from_millis(100)),
        net,
        async {
            let _ = stop_rx.await;
        },
    ));
    let addrs = [SocketAddr::new(at(2), port), SocketAddr::new(at(3), port)];
    for addr in addrs {
        until_200(addr, &key.text).await;
    }
    // More than half the cap of kept-alive connections on each socket, so that the
    // two together pass it; every answered one still holds its place.
    let request = format!(
        "GET /v1/models HTTP/1.1\r\nHost: gateway\r\nAuthorization: Bearer {}\r\n\r\n",
        key.text
    );
    let mut asked = tokio::task::JoinSet::new();
    for addr in addrs {
        for _ in 0..CAP / 2 + 16 {
            let mut stream = TcpStream::connect(addr).await.expect("connects");
            stream.write_all(request.as_bytes()).await.expect("written");
            asked.spawn(async move {
                let mut first = [0u8; 1];
                let got =
                    tokio::time::timeout(Duration::from_secs(1), stream.read(&mut first)).await;
                (matches!(got, Ok(Ok(1))), stream)
            });
        }
    }
    let mut held = Vec::new();
    let mut answered = 0;
    while let Some(done) = asked.join_next().await {
        let (got, stream) = done.expect("the reader ran");
        answered += usize::from(got);
        held.push(stream);
    }
    assert!(
        (CAP - 1..=CAP).contains(&answered),
        "two sockets served {answered} connections at once; the set's cap is {CAP}"
    );
    drop(held);
    let _ = stop_tx.send(());
    tokio::time::timeout(WAIT, serving)
        .await
        .expect("serve_set ends at the stop")
        .expect("no panic")
        .expect("a clean stop");
}

#[tokio::test]
async fn bl4d_c_an_address_that_keeps_failing_is_logged_once() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(&dir, port, "");
    let key = drawn("00000011", 0x11);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log = Arc::new(Memory::default());
    let (net, machine) = machine(wlan(&[2]));
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(
        path,
        source,
        log.clone(),
        cadence(Duration::from_millis(100)),
        net,
        async {
            let _ = stop_rx.await;
        },
    ));
    let held_addr = SocketAddr::new(at(3), port);
    until_200(SocketAddr::new(at(2), port), &key.text).await;
    let text = pai_core::strings::fill("gateway-listen-bind", &[&held_addr]);
    let told = || log.lines().iter().filter(|l| l.contains(&text)).count();
    let holder = TcpListener::bind(held_addr).expect("holds the port");
    machine.set_and_reread(wlan(&[2, 3]));
    machine.reread_done(4).await;
    assert_eq!(
        told(),
        1,
        "one line for the address, not one per retry: {:?}",
        log.lines()
    );
    // It opens, goes, and fails once more: that is a new failure.
    drop(holder);
    machine.reread_done(1).await;
    until_200(held_addr, &key.text).await;
    machine.set_and_reread(wlan(&[2]));
    until_refused(held_addr).await;
    let _holder = TcpListener::bind(held_addr).expect("holds the port again");
    machine.set_and_reread(wlan(&[2, 3]));
    machine.reread_done(4).await;
    assert_eq!(told(), 2, "a new failure is told again: {:?}", log.lines());
    let _ = stop_tx.send(());
    tokio::time::timeout(WAIT, serving)
        .await
        .expect("serve_set ends at the stop")
        .expect("no panic")
        .expect("a clean stop");
}

/// The test seam: a sink that panics on the cap's line, which the serve loop of
/// a socket writes itself, so that socket's task ends on its own.
struct PanicsWhenFull;

impl LogSink for PanicsWhenFull {
    fn line(&self, line: &str) {
        assert!(
            !line.contains("\"connections\""),
            "BL4d: the socket's serve dies here, on purpose"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bl4d_f_a_socket_that_ends_on_its_own_fails_the_service() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(&dir, port, "InFlight = 1\nQueueLength = 0\n");
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[], vec![])));
    let (net, _machine) = machine(wlan(&[2]));
    let serving = tokio::spawn(serve_set(
        path,
        source,
        Arc::new(PanicsWhenFull),
        cadence(Duration::from_millis(100)),
        net,
        std::future::pending::<()>(),
    ));
    let addr = SocketAddr::new(at(2), port);
    let deadline = Instant::now() + WAIT;
    let mut held = Vec::new();
    while held.len() <= CAP {
        match TcpStream::connect(addr).await {
            Ok(stream) => held.push(stream),
            // The socket is not up yet, or already gone.
            Err(_) if held.is_empty() => {
                assert!(Instant::now() < deadline, "{addr} never listened");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            Err(_) => break,
        }
    }
    let result = tokio::time::timeout(Duration::from_secs(5), serving)
        .await
        .expect("a socket ended on its own and serve_set kept running")
        .expect("serve_set itself did not panic");
    let expected = pai_core::strings::t("gateway-server-stopped");
    assert!(
        matches!(&result, Err((1, text)) if *text == expected),
        "got {result:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bl4d_g_a_stop_waits_for_a_request_on_a_socket_a_follow_closed() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(&dir, port, "");
    let key = drawn("00000012", 0x12);
    let release = Arc::new(tokio::sync::Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: br#"{"answer":"done"}"#.to_vec(),
        },
    )
    .await;
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(
        &[&key],
        vec![backend("llm", up.addr, "running", &[("alpha", "p1")])],
    )));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let (net, machine) = machine(wlan(&[2]));
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let mut serving = tokio::spawn(serve_set(path, source, log, cadence(WAIT), net, async {
        let _ = stop_rx.await;
    }));
    let old = SocketAddr::new(at(2), port);
    until_200(old, &key.text).await;
    until_listed(old, &bearer(&key), "alpha").await;
    let auth = bearer(&key);
    let in_flight = tokio::spawn(async move {
        send(
            old,
            "POST",
            "/v1/chat/completions",
            &[
                ("authorization", &auth),
                ("content-type", "application/json"),
            ],
            br#"{"model":"alpha"}"#.to_vec(),
        )
        .await
    });
    up.wait_hits(1).await;
    machine.set_and_reread(wlan(&[3]));
    until_200(SocketAddr::new(at(3), port), &key.text).await;
    until_refused(old).await;
    let _ = stop_tx.send(());
    let early = tokio::time::timeout(Duration::from_millis(500), &mut serving).await;
    assert!(
        early.is_err(),
        "serve_set returned at the stop with a request still on a closed socket: {early:?}"
    );
    release.notify_one();
    let live = tokio::time::timeout(WAIT, in_flight)
        .await
        .expect("the request finishes")
        .expect("no panic")
        .expect("an answer");
    assert_eq!(live.status, 200);
    tokio::time::timeout(WAIT, serving)
        .await
        .expect("serve_set ends once the request is done")
        .expect("no panic")
        .expect("a clean stop");
}

/// The request lines of the relayed route, once there are `n` (bounded).
async fn chat_lines(log: &Memory, n: usize) -> Vec<serde_json::Value> {
    let deadline = Instant::now() + WAIT;
    loop {
        let lines: Vec<serde_json::Value> = log
            .lines()
            .iter()
            .filter_map(|line| serde_json::from_str(line).ok())
            .filter(|v: &serde_json::Value| v["route"] == "/v1/chat/completions")
            .collect();
        if lines.len() >= n {
            return lines;
        }
        assert!(
            Instant::now() < deadline,
            "{n} request lines never came: {:?}",
            log.lines()
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bl4d_h_a_cut_on_a_closed_socket_does_not_mark_later_cancels_shutdown() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(&dir, port, "");
    let key = drawn("00000013", 0x13);
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: Arc::new(tokio::sync::Notify::new()),
            status: 200,
            body: br#"{"answer":"never"}"#.to_vec(),
        },
    )
    .await;
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(
        &[&key],
        vec![backend("llm", up.addr, "running", &[("alpha", "p1")])],
    )));
    let log = Arc::new(Memory::default());
    let (net, machine) = machine(wlan(&[2, 3]));
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(
        path,
        source,
        log.clone(),
        cadence(Duration::from_millis(100)),
        net,
        async {
            let _ = stop_rx.await;
        },
    ));
    let gone = SocketAddr::new(at(2), port);
    let kept = SocketAddr::new(at(3), port);
    until_200(gone, &key.text).await;
    until_200(kept, &key.text).await;
    until_listed(kept, &bearer(&key), "alpha").await;
    let ask = |addr: SocketAddr, auth: String| {
        tokio::spawn(async move {
            send(
                addr,
                "POST",
                "/v1/chat/completions",
                &[
                    ("authorization", &auth),
                    ("content-type", "application/json"),
                ],
                br#"{"model":"alpha"}"#.to_vec(),
            )
            .await
        })
    };

    // In flight on the interface that goes, past the grace: the gateway cuts it.
    let cut = ask(gone, bearer(&key));
    up.wait_hits(1).await;
    machine.set_and_reread(wlan(&[3]));
    let lines = chat_lines(&log, 1).await;
    assert_eq!(
        lines[0]["outcome"], "shutdown",
        "the cut request: {lines:?}"
    );

    // A client that leaves a request on the other address, with no stop asked.
    let left = ask(kept, bearer(&key));
    up.wait_hits(2).await;
    left.abort();
    let lines = chat_lines(&log, 2).await;
    assert_eq!(
        lines[1]["outcome"], "client-closed",
        "a cancel on an address still served: {lines:?}"
    );

    cut.abort();
    let _ = stop_tx.send(());
    tokio::time::timeout(WAIT, serving)
        .await
        .expect("serve_set ends at the stop")
        .expect("no panic")
        .expect("a clean stop");
}
