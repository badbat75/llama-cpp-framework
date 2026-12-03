//! GW3b: the service end to end over a real loopback socket (ARCHITECTURE.md,
//! "The request log": the line holds the client; "At a stop": no new
//! connections, open requests get the grace and are dropped). Waits are bounded.
//! Not pinned here: the grace of a request already in its handler at the stop is
//! GW4's (a request whose headers are incomplete at the stop is not an accepted one).

mod common;

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use pai_gateway::run::{serve_at, Cadence};
use pai_gateway::{LogSink, Source};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const WAIT: Duration = Duration::from_secs(10);

/// A loopback port nothing listens on, just now.
async fn free_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

/// A `gateway.ini` in `dir` that listens at `addr`.
fn ini_at(dir: &tempfile::TempDir, addr: SocketAddr) -> PathBuf {
    let path = dir.path().join("gateway.ini");
    std::fs::write(&path, format!("[Gateway]\nListen = {addr}\n")).unwrap();
    path
}

fn cadence() -> Cadence {
    Cadence {
        pull: Duration::from_millis(10),
        pull_bound: Duration::from_secs(1),
        probe: Duration::from_millis(10),
        stop_grace: Duration::from_millis(100),
    }
}

/// `GET /v1/models` with `key` over one connection: the stream and the response text.
async fn get_models(addr: SocketAddr, key: &str) -> std::io::Result<(TcpStream, String)> {
    let mut stream = TcpStream::connect(addr).await?;
    let request = format!(
        "GET /v1/models HTTP/1.1\r\nHost: gateway\r\nAuthorization: Bearer {key}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await?;
    Ok((stream, String::from_utf8_lossy(&response).into_owned()))
}

#[tokio::test]
async fn gw3b_a_bind_that_fails_exits_with_a_text_naming_the_address() {
    let busy = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = busy.local_addr().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = ini_at(&dir, addr);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[], vec![])));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let (code, text) = serve_at(path.clone(), source, log, cadence(), std::future::pending())
        .await
        .expect_err("a busy address is refused");
    assert_eq!(code, 1);
    assert!(text.contains(&addr.port().to_string()), "{text}");
    drop(busy);
}

#[tokio::test]
async fn gw3b_an_end_to_end_request_over_a_loopback_socket_is_logged_with_its_client() {
    let (backend_addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let key = drawn("0000000a", 0xa1);
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            backend_addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let dir = tempfile::tempdir().unwrap();
    let addr: SocketAddr = format!("127.0.0.1:{}", free_port().await).parse().unwrap();
    let path = ini_at(&dir, addr);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(answer));
    let memory = Arc::new(Memory::default());
    let log: Arc<dyn LogSink> = memory.clone();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_at(path.clone(), source, log, cadence(), async {
        let _ = stop_rx.await;
    }));

    // Until the listing shows the model: the first pull and probe have run.
    let (client_addr, body) = tokio::time::timeout(WAIT, async {
        loop {
            if let Ok((stream, body)) = get_models(addr, &key.text).await {
                if body.contains("alpha") {
                    return (stream.local_addr().unwrap(), body);
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the model was never listed over the socket");
    assert!(body.starts_with("HTTP/1.1 200"), "{body}");

    let line = memory
        .lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["event"] == "request" && v["client"] == client_addr.to_string())
        .expect("no request line holds the address of the client that got the listing");
    assert_eq!(line["status"], 200, "{line}");

    let _ = stop_tx.send(());
    tokio::time::timeout(Duration::from_secs(5), serving)
        .await
        .expect("serve did not end within the stop's bound")
        .expect("serve panicked")
        .expect("serve failed");
}

#[tokio::test]
async fn gw3b_a_stop_refuses_new_connections_and_closes_an_open_partial_request() {
    let dir = tempfile::tempdir().unwrap();
    let addr: SocketAddr = format!("127.0.0.1:{}", free_port().await).parse().unwrap();
    let path = ini_at(&dir, addr);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[], vec![])));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_at(path.clone(), source, log, cadence(), async {
        let _ = stop_rx.await;
    }));
    tokio::time::timeout(WAIT, async {
        while TcpStream::connect(addr).await.is_err() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the gateway never listened");

    // A request that never completes its headers is open when the stop comes.
    let mut open = TcpStream::connect(addr).await.unwrap();
    open.write_all(b"GET /v1/models HTTP/1.1\r\nHost: gateway\r\n")
        .await
        .unwrap();
    let _ = stop_tx.send(());

    tokio::time::timeout(WAIT, async {
        loop {
            match TcpStream::connect(addr).await {
                Err(e) if e.kind() == ErrorKind::ConnectionRefused => break,
                _ => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    })
    .await
    .expect("the gateway still accepted connections after the stop");

    let mut rest = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), open.read_to_end(&mut rest))
        .await
        .expect("the open request was not dropped within the grace");
    tokio::time::timeout(Duration::from_secs(5), serving)
        .await
        .expect("serve did not end within the stop's bound")
        .expect("serve panicked")
        .expect("serve failed");
}
