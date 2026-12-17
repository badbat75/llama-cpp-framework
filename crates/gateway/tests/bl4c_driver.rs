//! BL4c (review defect 1): a driver that ends before a stop ends the service with
//! exit code 1 and the driver's line in the log, as before BL4 (`serve_at` did it
//! in df4c6071; `serve_set` lost it). The driver can end only by a panic of its own
//! loop, and the public `Cadence` is the one seam that makes it panic: a zero probe
//! period (tokio's `interval` refuses it). The stop future is a backstop, so a red
//! is an assertion, not a hang. Waits are bounded.

mod common;

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::{FakeSource, Memory};
use pai_gateway::run::{serve_at, serve_set, Cadence, Net};
use pai_gateway::{LogSink, Source};

/// The text of `gateway-driver-stopped` in crates/core/strings/cli.toml, as a
/// literal: a pin against the same file would be a tautology.
const DRIVER_TEXT: &str = "the gateway's pulls and probes stopped before a stop was asked";

/// The backstop stop: far enough that a driver end is seen first, short enough
/// that a red returns at once.
const BACKSTOP: Duration = Duration::from_secs(2);

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("a loopback port")
        .local_addr()
        .expect("an address")
        .port()
}

/// A `gateway.ini` naming one loopback `Listen`, written to `dir`.
fn ini(dir: &tempfile::TempDir, port: u16) -> PathBuf {
    let path = dir.path().join("gateway.ini");
    std::fs::write(&path, format!("[Gateway]\nListen = 127.0.0.1:{port}\n"))
        .expect("write gateway.ini");
    path
}

/// The pull runs; the probe period is zero, so the driver panics at its start.
fn driver_dies() -> Cadence {
    Cadence {
        pull: Duration::from_millis(10),
        pull_bound: Duration::from_secs(1),
        probe: Duration::ZERO,
        stop_grace: Duration::from_millis(100),
    }
}

/// The one log line with `event` `exit`, parsed: its `error` text.
fn exit_text(lines: &[String]) -> Option<String> {
    lines.iter().find_map(|line| {
        let value: serde_json::Value = serde_json::from_str(line).ok()?;
        (value["event"] == "exit").then(|| value["error"].as_str().unwrap_or_default().to_string())
    })
}

/// Pin 1: `serve_set`, the path with the bind choice, returns the failure when
/// the driver ends before a stop, and logs the driver's line.
#[tokio::test]
async fn bl4c_1_a_driver_ending_before_a_stop_fails_the_service_serve_set() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = ini(&dir, free_port());
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(common::config(&[], vec![])));
    let mem = Arc::new(Memory::default());
    let log: Arc<dyn LogSink> = mem.clone();
    let (_ticks, rx) = tokio::sync::mpsc::unbounded_channel();
    let net = Net {
        interfaces: Box::new(Vec::new as fn() -> Vec<pai_core::bind::Interface>),
        ticks: rx,
        admin_path: None,
        bff_uid: std::sync::Arc::new(|| None),
    };
    let result = serve_set(
        path,
        source,
        log,
        driver_dies(),
        net,
        tokio::time::sleep(BACKSTOP),
    )
    .await;
    assert!(
        matches!(&result, Err((1, text)) if text == DRIVER_TEXT),
        "a driver that ended before a stop must fail the service with exit 1 and the driver's text; got {result:?}"
    );
    assert_eq!(
        exit_text(&mem.lines()).as_deref(),
        Some(DRIVER_TEXT),
        "the driver's end must be logged as an exit line; lines: {:?}",
        mem.lines()
    );
}

/// Guard (green today): `serve_at`, the path the binary runs, keeps the rule.
#[tokio::test]
async fn bl4c_1b_a_driver_ending_before_a_stop_fails_the_service_serve_at() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = ini(&dir, free_port());
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(common::config(&[], vec![])));
    let mem = Arc::new(Memory::default());
    let log: Arc<dyn LogSink> = mem.clone();
    let result = serve_at(
        path,
        source,
        log,
        driver_dies(),
        tokio::time::sleep(BACKSTOP),
    )
    .await;
    assert!(
        matches!(&result, Err((1, text)) if text == DRIVER_TEXT),
        "serve_at must fail with exit 1 and the driver's text; got {result:?}"
    );
    assert_eq!(exit_text(&mem.lines()).as_deref(), Some(DRIVER_TEXT));
}
