//! GW3b: the driver (ARCHITECTURE.md, "The gateway (R11", "Pull, not push" and
//! "The table and health"): the pull at its cadence in the background under a
//! bound, the probes at theirs, a probe right after a pull with new rows, and the
//! stop. Cadences are injected; every wait is a bounded condition.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use common::*;
use pai_core::client::GatewayConfig;
use pai_gateway::run::{drive, Cadence};
use pai_gateway::{Gateway, Source};

const WAIT: Duration = Duration::from_secs(10);

/// Waits, bounded, until `cond` holds.
async fn until(what: &str, mut cond: impl FnMut() -> bool) {
    tokio::time::timeout(WAIT, async {
        while !cond() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}"));
}

/// A source that counts its pulls and answers `answer`.
struct Counting {
    calls: AtomicUsize,
    answer: GatewayConfig,
}

impl Source for Counting {
    fn gateway_config(&self) -> Result<GatewayConfig, pai_core::client::ClientError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.answer.clone())
    }
}

/// A source that answers once, then blocks each call until a message on `release`.
/// It counts its calls and the most that were in flight at once.
struct Hung {
    calls: AtomicUsize,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    first: Mutex<Option<GatewayConfig>>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl Source for Hung {
    fn gateway_config(&self) -> Result<GatewayConfig, pai_core::client::ClientError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(now, Ordering::SeqCst);
        if let Some(answer) = self.first.lock().unwrap().take() {
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            return Ok(answer);
        }
        let _ = self.release.lock().unwrap().recv();
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        Err(pai_core::client::ClientError::Other("released".into()))
    }
}

fn cadence(pull: Duration, probe: Duration) -> Cadence {
    Cadence {
        pull,
        pull_bound: Duration::from_secs(1),
        probe,
        stop_grace: Duration::from_secs(5),
    }
}

fn empty() -> GatewayConfig {
    config(&[], vec![])
}

#[tokio::test]
async fn gw3b_the_pull_runs_at_its_cadence() {
    let counting = Arc::new(Counting {
        calls: AtomicUsize::new(0),
        answer: empty(),
    });
    let source: Arc<dyn Source> = counting.clone();
    let (gw, _log) = new_gateway();
    let task = tokio::spawn(drive(
        Arc::new(gw),
        source,
        cadence(Duration::from_millis(10), Duration::from_secs(3600)),
        std::future::pending(),
    ));
    until("the source was not pulled three times", || {
        counting.calls.load(Ordering::SeqCst) >= 3
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn gw3b_the_probe_round_runs_at_its_cadence() {
    let (addr, stub) = backend_on_loopback(listing(&["alpha"])).await;
    let key = drawn("0000000a", 0xa1);
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(answer));
    let (gw, _log) = new_gateway();
    let task = tokio::spawn(drive(
        Arc::new(gw),
        source,
        cadence(Duration::from_secs(3600), Duration::from_millis(10)),
        std::future::pending(),
    ));
    until("the backend was not probed three times", || {
        stub.hits() >= 3
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn gw3b_a_probe_runs_right_after_a_pull_with_new_rows() {
    let (addr, stub) = backend_on_loopback(listing(&["alpha"])).await;
    let key = drawn("0000000a", 0xa1);
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(answer));
    let (gw, _log) = new_gateway();
    // The probe round is an hour away: only the probe due after the pull can probe.
    let task = tokio::spawn(drive(
        Arc::new(gw),
        source,
        cadence(Duration::from_millis(10), Duration::from_secs(3600)),
        std::future::pending(),
    ));
    until("the new row was not probed after its pull", || {
        stub.hits() >= 1
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn gw3b_a_hung_source_delays_neither_requests_nor_probes() {
    let (addr, stub) = backend_on_loopback(listing(&["alpha"])).await;
    let key = drawn("0000000a", 0xa1);
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let (release, held) = mpsc::channel();
    // A watchdog of the test, not a wait: once 3 probe rounds ran, or at its bound, it records how many probe rounds
    // ran while the source hung, then frees the source. A pull that blocks the
    // runtime's own thread would otherwise hang the test instead of failing it.
    let watch = Arc::new(AtomicUsize::new(usize::MAX));
    {
        let watch = watch.clone();
        let stub_hits = stub.hits.clone();
        std::thread::spawn(move || {
            // Fires once three probe rounds have reached the backend, or at its bound.
            let started = std::time::Instant::now();
            while stub_hits.load(Ordering::SeqCst) < 3
                && started.elapsed() < Duration::from_secs(10)
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            watch.store(stub_hits.load(Ordering::SeqCst), Ordering::SeqCst);
            // Dropping the last sender frees every call that waits: a recv on a
            // disconnected channel returns at once.
            drop(release);
        });
    }
    let hung = Arc::new(Hung {
        calls: AtomicUsize::new(0),
        in_flight: AtomicUsize::new(0),
        max_in_flight: AtomicUsize::new(0),
        first: Mutex::new(Some(answer)),
        release: Mutex::new(held),
    });
    let source: Arc<dyn Source> = hung.clone();
    let (gw, _log) = new_gateway();
    let gw = Arc::new(gw);
    let task = tokio::spawn(drive(
        gw.clone(),
        source,
        cadence(Duration::from_millis(10), Duration::from_millis(10)),
        std::future::pending(),
    ));
    until("the probes stopped while the source hung", || {
        stub.hits() >= 3
    })
    .await;
    // Many probe rounds pass while the pulls time out: a second pull started while
    // one hangs would show as two calls in flight.
    until("too few probe rounds to judge the pulls", || {
        stub.hits() >= 20
    })
    .await;
    let most = hung.max_in_flight.load(Ordering::SeqCst);
    assert!(most <= 1, "{most} pulls were in flight at once");
    let auth = bearer(&key);
    tokio::time::timeout(WAIT, async {
        loop {
            let (status, body) =
                call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
            if status == axum::http::StatusCode::OK && body.contains("alpha") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("no request was answered while the source hung");
    until("the watchdog did not record the probes", || {
        watch.load(Ordering::SeqCst) != usize::MAX
    })
    .await;
    let probes_while_hung = watch.load(Ordering::SeqCst);
    assert!(
        probes_while_hung >= 3,
        "{probes_while_hung} probe rounds ran while the source hung"
    );
    task.abort();
}

#[tokio::test]
async fn gw3b_a_stop_ends_the_driver() {
    let (gw, _log) = new_gateway();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(empty()));
    let task = tokio::spawn(drive(
        Arc::new(gw),
        source,
        cadence(Duration::from_millis(10), Duration::from_millis(10)),
        async {
            let _ = stop_rx.await;
        },
    ));
    let _ = stop_tx.send(());
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("the driver did not end within the stop's bound")
        .expect("the driver panicked");
}

/// A source that answers only once `release` is sent to, each call.
struct Slow {
    answer: GatewayConfig,
    release: Mutex<mpsc::Receiver<()>>,
}

impl Source for Slow {
    fn gateway_config(&self) -> Result<GatewayConfig, pai_core::client::ClientError> {
        let _ = self.release.lock().unwrap().recv();
        Ok(self.answer.clone())
    }
}

#[tokio::test]
async fn gw3b_a_timed_out_pull_is_logged_no_reply_and_its_late_answer_is_applied() {
    let (addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let key = drawn("0000000a", 0xa1);
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let (release, held) = mpsc::channel();
    let source: Arc<dyn Source> = Arc::new(Slow {
        answer,
        release: Mutex::new(held),
    });
    let (gw, log) = new_gateway();
    let gw = Arc::new(gw);
    let task = tokio::spawn(drive(
        gw.clone(),
        source,
        cadence(Duration::from_millis(10), Duration::from_millis(10)),
        std::future::pending(),
    ));
    until("the timed-out pull was not logged as no reply", || {
        log.lines()
            .iter()
            .any(|l| l.contains("\"outcome\":\"no reply\""))
    })
    .await;
    let _ = release.send(());
    let auth = bearer(&key);
    tokio::time::timeout(WAIT, async {
        loop {
            let (status, body) =
                call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
            if status == axum::http::StatusCode::OK && body.contains("alpha") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the late answer was not applied");
    task.abort();
    for _ in 0..100 {
        let _ = release.send(());
    }
}

#[test]
fn gw3b_the_design_cadences_are_pulls_at_5_s_probes_at_10_s_and_a_5_s_grace() {
    assert_eq!(Cadence::DESIGN.pull, Duration::from_secs(5));
    assert_eq!(Cadence::DESIGN.pull_bound, Duration::from_secs(5));
    assert_eq!(Cadence::DESIGN.probe, Duration::from_secs(10));
    assert_eq!(Cadence::DESIGN.stop_grace, Duration::from_secs(5));
}

/// A source whose first call panics, then answers.
struct PanicOnce {
    calls: AtomicUsize,
    answer: GatewayConfig,
}

impl Source for PanicOnce {
    fn gateway_config(&self) -> Result<GatewayConfig, pai_core::client::ClientError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            panic!("the first pull panics");
        }
        Ok(self.answer.clone())
    }
}

#[tokio::test]
async fn gw3b_a_source_that_panics_once_does_not_stop_the_pulls() {
    let (addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let key = drawn("0000000a", 0xa1);
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let source: Arc<dyn Source> = Arc::new(PanicOnce {
        calls: AtomicUsize::new(0),
        answer,
    });
    let (gw, _log) = new_gateway();
    let gw = Arc::new(gw);
    let task = tokio::spawn(drive(
        gw.clone(),
        source,
        cadence(Duration::from_millis(10), Duration::from_millis(10)),
        std::future::pending(),
    ));
    let auth = bearer(&key);
    tokio::time::timeout(WAIT, async {
        loop {
            let (status, body) =
                call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
            if status == axum::http::StatusCode::OK && body.contains("alpha") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the pulls stopped after the source panicked");
    task.abort();
}

/// A source whose first call fails, then answers.
struct FailThenAnswer {
    calls: AtomicUsize,
    answer: GatewayConfig,
}

impl Source for FailThenAnswer {
    fn gateway_config(&self) -> Result<GatewayConfig, pai_core::client::ClientError> {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(pai_core::client::ClientError::Other("not yet".into()));
        }
        Ok(self.answer.clone())
    }
}

/// A log sink that panics on its first source line, then keeps the lines.
struct PanicOnceLog {
    armed: std::sync::atomic::AtomicBool,
    lines: Memory,
}

impl pai_gateway::LogSink for PanicOnceLog {
    fn line(&self, line: &str) {
        if line.contains("\"event\":\"source\"") && self.armed.swap(false, Ordering::SeqCst) {
            panic!("the log panics once");
        }
        pai_gateway::LogSink::line(&self.lines, line);
    }
}

#[tokio::test]
async fn gw3b_a_log_sink_that_panics_once_does_not_stop_the_pulls() {
    let (addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let key = drawn("0000000a", 0xa1);
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    let source: Arc<dyn Source> = Arc::new(FailThenAnswer {
        calls: AtomicUsize::new(0),
        answer,
    });
    let log = Arc::new(PanicOnceLog {
        armed: std::sync::atomic::AtomicBool::new(true),
        lines: Memory::default(),
    });
    let gw = Arc::new(Gateway::new(log.clone()));
    let task = tokio::spawn(drive(
        gw.clone(),
        source,
        cadence(Duration::from_millis(10), Duration::from_millis(10)),
        std::future::pending(),
    ));
    let auth = bearer(&key);
    tokio::time::timeout(WAIT, async {
        loop {
            let (status, body) =
                call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
            if status == axum::http::StatusCode::OK && body.contains("alpha") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the pulls stopped after the log panicked");
    task.abort();
}
