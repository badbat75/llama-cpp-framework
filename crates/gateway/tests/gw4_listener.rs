//! GW4a: the listener's bounds (ARCHITECTURE.md, "The listener"): the header read
//! timeout, the idle keep-alive, the head cap (431), the connection cap, the stop.
//! Served through `listener::serve` with injected limits. Waits are bounded; the
//! two negative waits (nothing answered, nothing closed) are short and named.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use common::*;
use pai_gateway::listener::serve;
use pai_gateway::{Gateway, Limits, LogSink};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Notify};

fn limits(f: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits::DESIGN;
    f(&mut limits);
    limits
}

/// The listener over a gateway that lists `up`'s `alpha`; returns the address,
/// the stop sender, the serve task and the log.
async fn listening(
    up: Option<&Upstream>,
    limits: Limits,
) -> (
    SocketAddr,
    oneshot::Sender<()>,
    tokio::task::JoinHandle<std::io::Result<()>>,
    Arc<Memory>,
) {
    let memory = Arc::new(Memory::default());
    let log: Arc<dyn LogSink> = memory.clone();
    let gateway = Arc::new(Gateway::new(log.clone()).with_limits(limits));
    // The source answers (an empty answer when no backend is given), so requests
    // meet the key check, not the "no answer yet" refusal.
    let key = drawn("0000000a", 0xa1);
    let backends = match up {
        Some(up) => vec![backend("llm", up.addr, "running", &[("alpha", "p1")])],
        None => Vec::new(),
    };
    let source = FakeSource::answering(config(&[&key], backends));
    gateway.pull(&source);
    gateway.probe_round().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let serving = tokio::spawn(serve(listener, gateway, limits, log, async {
        let _ = stop_rx.await;
    }));
    (addr, stop_tx, serving, memory)
}

/// Reads one response head from `socket` and returns its status code.
async fn status_of(socket: &mut TcpStream) -> u16 {
    let mut buf = Vec::new();
    tokio::time::timeout(WAIT, async {
        let mut chunk = [0u8; 1024];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = socket.read(&mut chunk).await.unwrap();
            assert!(n > 0, "the connection closed before any answer head");
            buf.extend_from_slice(&chunk[..n]);
        }
    })
    .await
    .expect("no answer head within the bound");
    let text = String::from_utf8_lossy(&buf).into_owned();
    text.split(' ').nth(1).unwrap().parse().unwrap()
}

/// Reads until the peer closes, within `within`: true when it closed.
async fn closes_within(socket: &mut TcpStream, within: Duration) -> bool {
    let mut sink = Vec::new();
    tokio::time::timeout(within, socket.read_to_end(&mut sink))
        .await
        .is_ok()
}

const MODELS: &[u8] = b"GET /v1/models HTTP/1.1\r\nHost: gateway\r\n";

#[tokio::test]
async fn gw4_a_silent_connection_is_closed_at_the_header_timeout() {
    let (addr, _stop, _serving, _log) = listening(
        None,
        limits(|l| l.header_timeout = Duration::from_millis(300)),
    )
    .await;
    let mut socket = TcpStream::connect(addr).await.unwrap();
    assert!(
        closes_within(&mut socket, WAIT).await,
        "a silent connection stayed open"
    );
}

#[tokio::test]
async fn gw4_a_half_head_is_closed_at_the_header_timeout() {
    let (addr, _stop, _serving, _log) = listening(
        None,
        limits(|l| l.header_timeout = Duration::from_millis(300)),
    )
    .await;
    let mut socket = TcpStream::connect(addr).await.unwrap();
    socket.write_all(MODELS).await.unwrap();
    assert!(
        closes_within(&mut socket, WAIT).await,
        "a half head stayed open"
    );
}

#[tokio::test]
async fn gw4_an_idle_keep_alive_connection_is_closed_at_the_header_timeout() {
    let (addr, _stop, _serving, _log) = listening(
        None,
        limits(|l| l.header_timeout = Duration::from_millis(300)),
    )
    .await;
    let mut socket = TcpStream::connect(addr).await.unwrap();
    socket.write_all(MODELS).await.unwrap();
    socket.write_all(b"\r\n").await.unwrap();
    assert_eq!(status_of(&mut socket).await, 401);
    // No second request follows: the wait for it is bounded by the header timeout.
    assert!(
        closes_within(&mut socket, WAIT).await,
        "an idle keep-alive stayed open"
    );
}

#[tokio::test]
async fn gw4_a_request_held_longer_than_the_header_timeout_is_not_cut() {
    let release = Arc::new(Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let timeout = Duration::from_millis(300);
    let (addr, _stop, _serving, _log) =
        listening(Some(&up), limits(|l| l.header_timeout = timeout)).await;
    let held = tokio::spawn({
        let auth = format!("Bearer {}", drawn("0000000a", 0xa1).text);
        async move {
            send(
                addr,
                "POST",
                "/v1/chat/completions",
                &[("authorization", &auth)],
                br#"{"model":"alpha"}"#.to_vec(),
            )
            .await
        }
    });
    up.wait_hits(1).await;
    // Held for three times the timeout: the header timeout does not run while a request is served.
    tokio::time::sleep(timeout * 3).await;
    release.notify_one();
    let live = tokio::time::timeout(WAIT, held)
        .await
        .expect("held request did not end")
        .unwrap();
    assert_eq!(live.expect("the held request was cut").status, 200);
}

#[tokio::test]
async fn gw4_a_head_over_64_kib_is_431() {
    let (addr, _stop, _serving, _log) = listening(None, Limits::DESIGN).await;
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let mut head = MODELS.to_vec();
    head.extend_from_slice(b"X-Big: ");
    head.extend_from_slice(&vec![b'a'; 70 * 1024]);
    head.extend_from_slice(b"\r\n\r\n");
    let _ = socket.write_all(&head).await;
    assert_eq!(status_of(&mut socket).await, 431);
}

#[tokio::test]
async fn gw4_a_connection_past_the_cap_is_not_served_until_one_closes() {
    let (addr, _stop, _serving, _log) = listening(None, limits(|l| l.connections = 1)).await;
    let mut first = TcpStream::connect(addr).await.unwrap();
    first.write_all(MODELS).await.unwrap();
    first.write_all(b"\r\n").await.unwrap();
    assert_eq!(status_of(&mut first).await, 401);
    // The first connection holds the one place (keep-alive). The second is not answered.
    let mut second = TcpStream::connect(addr).await.unwrap();
    second.write_all(MODELS).await.unwrap();
    second.write_all(b"\r\n").await.unwrap();
    let mut buf = [0u8; 16];
    let answered = tokio::time::timeout(Duration::from_millis(500), second.read(&mut buf)).await;
    assert!(answered.is_err(), "a connection past the cap was served");
    drop(first);
    assert_eq!(
        status_of(&mut second).await,
        401,
        "the waiting connection was not served once a place was free"
    );
}

#[tokio::test]
async fn gw4_the_full_line_is_written_once_when_the_cap_begins() {
    let (addr, _stop, _serving, log) = listening(None, limits(|l| l.connections = 1)).await;
    let mut first = TcpStream::connect(addr).await.unwrap();
    first.write_all(MODELS).await.unwrap();
    first.write_all(b"\r\n").await.unwrap();
    assert_eq!(status_of(&mut first).await, 401);
    let _second = TcpStream::connect(addr).await.unwrap();
    let _third = TcpStream::connect(addr).await.unwrap();
    tokio::time::timeout(WAIT, async {
        while !log.lines().iter().any(|l| l.contains(r#""state":"full""#)) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("no connections line with state full");
    let count = log
        .lines()
        .iter()
        .filter(|l| l.contains(r#""event":"connections""#))
        .count();
    assert_eq!(
        count, 1,
        "one line when the cap begins, not one per waiting connection"
    );
}

#[tokio::test]
async fn gw4_stop_ends_an_idle_connection_at_once() {
    let (addr, stop, serving, _log) = listening(None, Limits::DESIGN).await;
    let mut socket = TcpStream::connect(addr).await.unwrap();
    socket.write_all(MODELS).await.unwrap();
    socket.write_all(b"\r\n").await.unwrap();
    assert_eq!(status_of(&mut socket).await, 401);
    stop.send(()).unwrap();
    assert!(
        closes_within(&mut socket, Duration::from_secs(1)).await,
        "the idle connection outlived the stop"
    );
    tokio::time::timeout(WAIT, serving)
        .await
        .expect("serve did not end")
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn gw4_stop_cuts_a_held_request_logs_shutdown_and_closes_its_backend_socket() {
    let up = Upstream::start(&["alpha"], Script::Hang).await;
    let (addr, stop, serving, log) = listening(
        Some(&up),
        limits(|l| l.stop_grace = Duration::from_millis(300)),
    )
    .await;
    let held = tokio::spawn({
        let auth = format!("Bearer {}", drawn("0000000a", 0xa1).text);
        async move {
            send(
                addr,
                "POST",
                "/v1/chat/completions",
                &[("authorization", &auth)],
                br#"{"model":"alpha"}"#.to_vec(),
            )
            .await
        }
    });
    up.wait_hits(1).await;
    stop.send(()).unwrap();
    tokio::time::timeout(WAIT, up.gone.notified())
        .await
        .expect("the backend socket stayed open after the stop");
    let _ = tokio::time::timeout(WAIT, held).await;
    tokio::time::timeout(WAIT, serving)
        .await
        .expect("serve did not end")
        .unwrap()
        .unwrap();
    assert!(
        log.lines()
            .iter()
            .any(|l| l.contains(r#""outcome":"shutdown""#)),
        "no request line with outcome shutdown: {:?}",
        log.lines()
    );
}
