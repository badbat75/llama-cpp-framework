//! GS111g2 review: the admin socket through `serve_set` (ARCHITECTURE.md, "The routing
//! synopsis for the web UI"): the path and the bff uid lookup are injected through `Net`,
//! so no test touches `/run`. Every wait is polled against a bound.

#![cfg(unix)]

mod common;

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use pai_core::bind::Interface;
use pai_core::client::pipe::{read_frame, write_frame};
use pai_gateway::run::{serve_set, Cadence, Net};
use pai_gateway::{LogSink, Source};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const WAIT: Duration = Duration::from_secs(10);
const REAL_SOCKET: &str = "/run/private-ai-gateway/admin.sock";

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn cadence() -> Cadence {
    Cadence {
        pull: Duration::from_millis(10),
        pull_bound: Duration::from_secs(1),
        probe: Duration::from_millis(10),
        stop_grace: Duration::from_millis(100),
    }
}

fn net(admin_path: Option<PathBuf>, uid: Option<u32>) -> Net {
    let (_tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let lo = Interface {
        name: "lo-test".to_string(),
        addrs: vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
    };
    Net {
        interfaces: Box::new(move || vec![lo.clone()]),
        ticks: rx,
        admin_path,
        bff_uid: Arc::new(move || uid),
    }
}

fn ini(dir: &Path, port: u16) -> PathBuf {
    let path = dir.join("gateway.ini");
    std::fs::write(&path, format!("[Gateway]\nBind = lo-test\nPort = {port}\n")).unwrap();
    path
}

fn own_uid(dir: &Path) -> u32 {
    std::fs::metadata(dir).unwrap().uid()
}

/// The frame the socket answers to `{"read":"routes"}`, `None` when it is closed with none.
fn ask(path: &Path) -> Option<serde_json::Value> {
    let mut stream = UnixStream::connect(path).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let _ = write_frame(&mut stream, br#"{"read":"routes"}"#);
    match read_frame(&mut stream) {
        Ok(Some(body)) => serde_json::from_slice(&body).ok(),
        _ => None,
    }
}

async fn until_answers(path: PathBuf) -> serde_json::Value {
    let deadline = Instant::now() + WAIT;
    loop {
        let p = path.clone();
        if let Some(value) = tokio::task::spawn_blocking(move || ask(&p)).await.unwrap() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "{path:?} never answered within the bound"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn status_on(addr: SocketAddr, key: &str) -> std::io::Result<String> {
    let mut stream = tokio::net::TcpStream::connect(addr).await?;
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
        if status_on(addr, key)
            .await
            .is_ok_and(|l| l.starts_with("HTTP/1.1 200"))
        {
            return;
        }
        assert!(Instant::now() < deadline, "{addr} never answered 200");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn real_socket_identity() -> Option<(u64, i64)> {
    std::fs::metadata(REAL_SOCKET)
        .ok()
        .map(|m| (m.ino(), m.ctime()))
}

#[tokio::test]
async fn gs111_serve_set_binds_the_injected_admin_path_and_nothing_under_run() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let admin = dir.path().join("admin.sock");
    let before = real_socket_identity();
    let key = drawn("0000000b", 0xb2);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log = Arc::new(Memory::default());
    let sink: Arc<dyn LogSink> = log.clone();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(
        ini(dir.path(), port),
        source,
        sink,
        cadence(),
        net(Some(admin.clone()), Some(own_uid(dir.path()))),
        async {
            let _ = stop_rx.await;
        },
    ));
    let answer = until_answers(admin.clone()).await;
    assert_eq!(answer["done"], true);
    assert_eq!(
        real_socket_identity(),
        before,
        "the real socket under /run is untouched"
    );
    let _ = stop_tx.send(());
    serving.await.unwrap().expect("a clean stop");
    // GS111g2 review (6): after the stop the socket no longer answers
    let gone = tokio::task::spawn_blocking(move || ask(&admin))
        .await
        .unwrap();
    assert_eq!(gone, None, "the admin socket still answers after the stop");
    assert!(
        !log.lines()
            .iter()
            .any(|l| l.contains("admin socket cannot be opened")),
        "no admin line when the socket opened: {:?}",
        log.lines()
    );
}

#[tokio::test]
async fn gs111_a_socket_path_in_a_missing_directory_is_a_line_and_the_listeners_go_on() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let admin = dir.path().join("missing").join("admin.sock");
    let key = drawn("0000000c", 0xc3);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log = Arc::new(Memory::default());
    let sink: Arc<dyn LogSink> = log.clone();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(
        ini(dir.path(), port),
        source,
        sink,
        cadence(),
        net(Some(admin.clone()), Some(own_uid(dir.path()))),
        async {
            let _ = stop_rx.await;
        },
    ));
    until_200(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
        &key.text,
    )
    .await;
    assert!(
        log.lines()
            .iter()
            .any(|l| l.contains("admin socket cannot be opened")),
        "the failure is a log line: {:?}",
        log.lines()
    );
    assert!(!admin.exists());
    let _ = stop_tx.send(());
    serving.await.unwrap().expect("a clean stop");
}
