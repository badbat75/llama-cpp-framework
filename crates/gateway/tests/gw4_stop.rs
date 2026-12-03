//! GW4a: the stop of the service with a request in its handler (ARCHITECTURE.md,
//! "At a stop", "The listener"): the grace, the cut, and the line `shutdown`.
//! Served through `serve_at`, with its own gateway.

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use common::*;
use pai_gateway::run::{serve_at, Cadence};
use pai_gateway::{LogSink, Source};
use serde_json::Value;
use tokio::sync::{oneshot, Notify};

const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;

fn cadence(grace: Duration) -> Cadence {
    Cadence {
        pull: Duration::from_millis(10),
        pull_bound: Duration::from_secs(1),
        probe: Duration::from_millis(10),
        stop_grace: grace,
    }
}

async fn free_addr() -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap()
}

fn ini_at(dir: &tempfile::TempDir, addr: SocketAddr) -> PathBuf {
    let path = dir.path().join("gateway.ini");
    std::fs::write(&path, format!("[Gateway]\nListen = {addr}\n")).unwrap();
    path
}

/// Starts the service over one `alpha` upstream; returns its address, the stop
/// sender, the serve task and the log.
async fn service(
    up: &Upstream,
    grace: Duration,
) -> (
    SocketAddr,
    oneshot::Sender<()>,
    tokio::task::JoinHandle<Result<(), (i32, String)>>,
    Arc<Memory>,
    String,
    tempfile::TempDir,
) {
    let key = drawn("0000000a", 0xa1);
    let answer = config(
        &[&key],
        vec![backend("llm", up.addr, "running", &[("alpha", "p1")])],
    );
    let dir = tempfile::tempdir().unwrap();
    let addr = free_addr().await;
    let path = ini_at(&dir, addr);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(answer));
    let memory = Arc::new(Memory::default());
    let log: Arc<dyn LogSink> = memory.clone();
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let serving = tokio::spawn(serve_at(path, source, log, cadence(grace), async {
        let _ = stop_rx.await;
    }));
    let bearer = format!("Bearer {}", key.text);
    // Until the model is listed: the first pull and probe have run.
    tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(live) = send(
                addr,
                "GET",
                "/v1/models",
                &[("authorization", &bearer)],
                Vec::new(),
            )
            .await
            {
                let body = String::from_utf8_lossy(&live.all().await).into_owned();
                if body.contains("alpha") {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the model was never listed");
    (addr, stop_tx, serving, memory, bearer, dir)
}

fn shutdown_lines(log: &Memory) -> Vec<Value> {
    log.lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["outcome"] == "shutdown")
        .collect()
}

#[tokio::test]
async fn gw4_a_request_in_its_handler_finishes_within_the_grace() {
    let gate = Arc::new(Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: gate.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let (addr, stop_tx, serving, _log, bearer, _dir) = service(&up, Duration::from_secs(5)).await;
    let held = tokio::spawn(async move {
        send(
            addr,
            "POST",
            "/v1/chat/completions",
            &[("authorization", &bearer)],
            ALPHA.into(),
        )
        .await
    });
    up.wait_hits(1).await;
    let _ = stop_tx.send(());
    gate.notify_one();
    let live = tokio::time::timeout(WAIT, held)
        .await
        .expect("the held request did not end")
        .unwrap()
        .expect("the held request was cut inside the grace");
    assert_eq!(live.status, 200);
    tokio::time::timeout(Duration::from_secs(6), serving)
        .await
        .expect("serve did not end within the grace")
        .unwrap()
        .expect("serve failed");
}

#[tokio::test]
async fn gw4_a_request_still_in_its_handler_after_the_grace_is_cut_and_logged_shutdown() {
    let up = Upstream::start(&["alpha"], Script::Hang).await;
    let (addr, stop_tx, serving, log, bearer, _dir) =
        service(&up, Duration::from_millis(300)).await;
    let held = tokio::spawn(async move {
        send(
            addr,
            "POST",
            "/v1/chat/completions",
            &[("authorization", &bearer)],
            ALPHA.into(),
        )
        .await
    });
    up.wait_hits(1).await;
    let _ = stop_tx.send(());
    tokio::time::timeout(Duration::from_secs(3), up.gone.notified())
        .await
        .expect("the backend socket of the cut request stayed open");
    let _ = tokio::time::timeout(WAIT, held).await;
    tokio::time::timeout(Duration::from_secs(5), serving)
        .await
        .expect("serve did not end within the bound")
        .unwrap()
        .expect("serve failed");
    tokio::time::timeout(WAIT, async {
        while shutdown_lines(&log).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("no request line with outcome shutdown");
}
