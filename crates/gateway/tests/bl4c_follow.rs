//! BL4c (review defects a and b): a follow that closes a socket (an interface lost
//! an address) must never end the service, and must let the requests in flight on
//! that socket finish under the stop grace. The fix sets a per-socket `closed` flag
//! before the stop signal, notes a socket's end only when the flag is false, and
//! aborts nothing. Interface list and re-read ticks are fake; every wait is bounded.

mod common;

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::relay::*;
use common::*;
use pai_core::bind::Interface;
use pai_gateway::run::{serve_set, Cadence, Net};
use pai_gateway::{LogSink, Source};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream as AsyncStream;

const WAIT: Duration = Duration::from_secs(10);

/// How long a closed socket's serve may take to return on its own: a bounded wait
/// past the tick. A service that is still running after it has not ended.
const QUIET: Duration = Duration::from_millis(100);

/// Cycles of remove and add: enough for the close and its end note to race.
const CYCLES: usize = 20;

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("a loopback port")
        .local_addr()
        .expect("an address")
        .port()
}

fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(a, b, c, d))
}

fn iface(name: &str, addrs: Vec<IpAddr>) -> Interface {
    Interface {
        name: name.to_string(),
        addrs,
    }
}

/// A `gateway.ini` in `dir` with a `Bind` on the interface `wlan-test` and `port`.
fn ini(dir: &tempfile::TempDir, port: u16) -> PathBuf {
    let path = dir.path().join("gateway.ini");
    std::fs::write(
        &path,
        format!("[Gateway]\nBind = wlan-test\nPort = {port}\n"),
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

/// The machine the test changes: `net` reads it, `set_and_reread` asks for a re-read.
struct Machine {
    list: Arc<Mutex<Vec<Interface>>>,
    ticks: tokio::sync::mpsc::UnboundedSender<()>,
}

fn machine(list: Vec<Interface>) -> (Net, Machine) {
    let list = Arc::new(Mutex::new(list));
    let (ticks, rx) = tokio::sync::mpsc::unbounded_channel();
    let read = list.clone();
    let net = Net {
        interfaces: Box::new(move || read.lock().expect("the list").clone()),
        ticks: rx,
        admin_path: None,
        bff_uid: std::sync::Arc::new(|| None),
    };
    (net, Machine { list, ticks })
}

impl Machine {
    fn set_and_reread(&self, list: Vec<Interface>) {
        *self.list.lock().expect("the list") = list;
        self.ticks.send(()).expect("the gateway takes ticks");
    }
}

/// One `GET /v1/models` on `addr` with `key` as the bearer; the status line.
async fn status_on(addr: SocketAddr, key: &str) -> std::io::Result<String> {
    let mut stream = AsyncStream::connect(addr).await?;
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

/// Polls until `addr` answers 200 to the keyed listing, or the bound passes.
async fn until_200(addr: SocketAddr, key: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(line) = status_on(addr, key).await {
            if line.starts_with("HTTP/1.1 200") {
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "{addr} never answered 200 within the bound"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Polls until a connect to `addr` is refused, or the bound passes.
async fn until_refused(addr: SocketAddr) {
    let deadline = Instant::now() + WAIT;
    while TcpStream::connect(addr).is_ok() {
        assert!(
            Instant::now() < deadline,
            "{addr} still accepts within the bound"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Pin 1 (review a): on the multi-thread runtime, closing one socket by a follow
/// never ends `serve_set`, and the socket that stays keeps answering. Each cycle
/// removes `127.0.0.3` on a re-read and adds it back on the next. A red is the
/// service ending (its `ended` note of a socket the follow closed) within the bound.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bl4c_1_a_follow_close_never_ends_the_service() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(&dir, port);
    let key = drawn("0000000e", 0xe5);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let both = vec![v4(127, 0, 0, 2), v4(127, 0, 0, 3)];
    let (net, machine) = machine(vec![iface("wlan-test", both.clone())]);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let mut serving = tokio::spawn(serve_set(
        path,
        source,
        log,
        cadence(Duration::from_millis(100)),
        net,
        async {
            let _ = stop_rx.await;
        },
    ));
    let kept = SocketAddr::new(v4(127, 0, 0, 2), port);
    let moved = SocketAddr::new(v4(127, 0, 0, 3), port);
    until_200(kept, &key.text).await;
    until_200(moved, &key.text).await;
    for cycle in 0..CYCLES {
        machine.set_and_reread(vec![iface("wlan-test", vec![v4(127, 0, 0, 2)])]);
        until_refused(moved).await;
        if let Ok(ended) = tokio::time::timeout(QUIET, &mut serving).await {
            panic!(
                "cycle {cycle}: serve_set ended after a follow closed {moved}; it returned {ended:?}"
            );
        }
        until_200(kept, &key.text).await;
        machine.set_and_reread(vec![iface("wlan-test", both.clone())]);
        until_200(moved, &key.text).await;
    }
    let _ = stop_tx.send(());
    tokio::time::timeout(WAIT, serving)
        .await
        .expect("serve_set did not end at the stop")
        .expect("serve_set did not panic")
        .expect("serve_set ends cleanly at a stop");
}

/// Pin 2 (review b): a request in flight on a socket that a follow closes completes:
/// the close gives it the stop grace, it is not aborted. The upstream holds the
/// answer until the test releases it, after the socket is already closed. Today the
/// abort drops the connection, so the client never gets the answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bl4c_2_a_request_in_flight_on_a_closed_socket_completes() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(&dir, port);
    let key = drawn("0000000f", 0xf6);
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
    let (net, machine) = machine(vec![iface("wlan-test", vec![v4(127, 0, 0, 2)])]);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(
        path,
        source,
        log,
        cadence(Duration::from_secs(5)),
        net,
        async {
            let _ = stop_rx.await;
        },
    ));
    let old = SocketAddr::new(v4(127, 0, 0, 2), port);
    let new = SocketAddr::new(v4(127, 0, 0, 3), port);
    until_200(old, &key.text).await;
    let deadline = Instant::now() + WAIT;
    while up.probes() == 0 {
        assert!(Instant::now() < deadline, "the upstream was never probed");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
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
    // The follow moves the interface to 127.0.0.3: the new socket answers, so the
    // re-read is done, and the old socket is closed while the request is held.
    machine.set_and_reread(vec![iface("wlan-test", vec![v4(127, 0, 0, 3)])]);
    until_200(new, &key.text).await;
    until_refused(old).await;
    release.notify_one();
    let live = tokio::time::timeout(WAIT, in_flight)
        .await
        .expect("the in-flight request did not finish within the bound")
        .expect("the request task did not panic")
        .expect("the in-flight request got an answer head on the closed socket");
    assert_eq!(
        live.status, 200,
        "a request in flight on a closed socket must complete"
    );
    let body = live.all().await;
    assert!(
        String::from_utf8_lossy(&body).contains("done"),
        "the answer's body must arrive whole"
    );
    let _ = stop_tx.send(());
    tokio::time::timeout(WAIT, serving)
        .await
        .expect("serve_set did not end at the stop")
        .expect("serve_set did not panic")
        .expect("serve_set ends cleanly at a stop");
}
