//! GW7a1 (ARCHITECTURE.md "Switching engines", "In the gateway"): the gateway's
//! sync with the manager. It reports what is in flight and queued, sends no want
//! yet, and admits no new request to a backend the answer says is `closed`.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::relay::*;
use common::{backend, config, FakeSource, Memory};
use pai_core::client::{ClientError, GatewayConfig, InstanceState, ManagerClient, ManagerFile};
use pai_gateway::manager::{Client, ManagerSource};
use pai_gateway::run::{drive, Cadence};
use pai_gateway::{Gateway, Limits, Source};
use serde_json::{json, Value};
use tokio::sync::{oneshot, Notify};
use tokio::task::JoinHandle;

const PATH: &str = "/v1/chat/completions";
const BODY: &str = r#"{"model":"alpha","messages":[{"role":"user","content":"hi"}]}"#;
const ALPHA: &[(&str, &str)] = &[("alpha", "p1")];
const A: &str = "llama.cpp-0000000a";
const B: &str = "llama.cpp-0000000b";

/// The manager's answer.
fn answer(epoch: u64, closed: &[&str]) -> Result<String, ClientError> {
    Ok(json!({"epoch": epoch, "closed": closed, "verdicts": []}).to_string())
}

fn report(gateway: &Gateway) -> Value {
    let text = gateway.sync_report();
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("not JSON ({e}): {text}"))
}

/// The requests in flight a report gives for `name`; an absent entry is none.
fn in_flight(report: &Value, name: &str) -> u64 {
    report["in_flight"][name].as_u64().unwrap_or(0)
}

async fn ask(rig: &Rig) -> (u16, String) {
    let auth = rig.bearer();
    let (status, _, text) = post(rig.addr, PATH, &[("authorization", &auth)], BODY).await;
    (status, text)
}

fn ask_later(rig: &Rig) -> JoinHandle<Result<Live, String>> {
    let (addr, auth) = (rig.addr, rig.bearer());
    tokio::spawn(async move {
        send(
            addr,
            "POST",
            PATH,
            &[("authorization", &auth)],
            BODY.as_bytes().to_vec(),
        )
        .await
    })
}

/// Waits (bounded) until `ok` holds.
async fn until(what: &str, bound: Duration, mut ok: impl FnMut() -> bool) {
    let done = tokio::time::timeout(bound, async {
        while !ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(done.is_ok(), "{what} within {bound:?}");
}

/// The configuration a rig's gateway pulled, to pull it again.
fn same_config(rig: &Rig, members: &[(&str, &Upstream)]) -> GatewayConfig {
    let rows = members
        .iter()
        .map(|(name, up)| backend(name, up.addr, "running", ALPHA))
        .collect();
    config(&[&rig.key], rows)
}

/// GW7a2: a request only a closed backend could serve is held, not refused; it
/// leaves again here.
async fn assert_closed(rig: &Rig) {
    let request = ask_later(rig);
    until("the request is held", WAIT, || rig.gateway.held() == 1).await;
    request.abort();
    until("the held request left", WAIT, || rig.gateway.held() == 0).await;
}

fn event_lines(log: &Memory) -> usize {
    log.lines()
        .iter()
        .filter(|l| !l.contains("\"event\":\"request\""))
        .count()
}

#[tokio::test]
async fn gw7a1_the_report_counts_in_flight_and_queued_wants_nothing_and_keeps_its_session() {
    let release = Arc::new(Notify::new());
    let gated = Script::Gated {
        release: release.clone(),
        status: 200,
        body: b"{}".to_vec(),
    };
    let up = Upstream::start(&["alpha"], gated).await;
    let mut limits = Limits::DESIGN;
    limits.in_flight = 1;
    let rig = rig(&[(A, &up, ALPHA)], Some(limits)).await;

    let first = report(&rig.gateway);
    let session = first["session"].as_str().expect("a session").to_string();
    assert!(
        !session.is_empty()
            && session.len() <= 64
            && session.bytes().all(|b| (0x20..0x7f).contains(&b)),
        "the manager's rule for a session: {session:?}"
    );
    assert_eq!(first["epoch"], json!(0), "{first}");
    assert_eq!(first["wanted"], json!([]), "{first}");
    assert_eq!(first["queued"], json!(0), "{first}");
    assert_eq!(in_flight(&first, A), 0, "{first}");

    let held = ask_later(&rig);
    up.wait_hits(1).await;
    let waiter = ask_later(&rig);
    until("a request waiting for a place", WAIT, || {
        rig.gateway.queued() == 1
    })
    .await;
    let busy = report(&rig.gateway);
    assert_eq!(in_flight(&busy, A), 1, "{busy}");
    assert_eq!(busy["queued"], json!(1), "{busy}");
    assert_eq!(busy["wanted"], json!([]), "{busy}");
    assert_eq!(busy["session"], json!(session), "{busy}");

    up.set(json_answer("{}"));
    release.notify_one();
    assert_eq!(held.await.unwrap().unwrap().all().await, b"{}");
    assert_eq!(waiter.await.unwrap().unwrap().all().await, b"{}");

    let (other, _) = common::new_gateway();
    assert_ne!(
        report(&other)["session"],
        json!(session),
        "a session is drawn at each start"
    );
}

#[tokio::test]
async fn gw7a1_a_closed_backend_gets_no_new_request_and_its_epoch_comes_with_the_running_one() {
    let release = Arc::new(Notify::new());
    let gated = Script::Gated {
        release: release.clone(),
        status: 200,
        body: b"{}".to_vec(),
    };
    let up = Upstream::start(&["alpha"], gated).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let held = ask_later(&rig);
    up.wait_hits(1).await;

    rig.gateway.apply_sync(answer(3, &[A]), Instant::now());
    let closing = report(&rig.gateway);
    assert_eq!(closing["epoch"], json!(3), "{closing}");
    assert_eq!(
        in_flight(&closing, A),
        1,
        "admitted before the close: still counted: {closing}"
    );
    assert_closed(&rig).await;
    assert_eq!(up.hits(), 1);
    let auth = rig.bearer();
    let listed = send(
        rig.addr,
        "GET",
        "/v1/models",
        &[("authorization", &auth)],
        Vec::new(),
    )
    .await
    .unwrap();
    let listed = String::from_utf8_lossy(&listed.all().await).into_owned();
    assert!(
        listed.contains("\"alpha\""),
        "a closed backend's name does not vanish: {listed}"
    );

    release.notify_one();
    assert_eq!(held.await.unwrap().unwrap().all().await, b"{}");
    until("the finished request leaves the count", WAIT, || {
        in_flight(&report(&rig.gateway), A) == 0
    })
    .await;
    assert_eq!(report(&rig.gateway)["epoch"], json!(3));
}

#[tokio::test]
async fn gw7a1_a_reopened_backend_gets_nothing_before_a_pull_started_after_the_answer() {
    /// A pull during which the manager's reopening answer is applied.
    struct Overtaken {
        gateway: Arc<Gateway>,
        config: GatewayConfig,
    }
    impl Source for Overtaken {
        fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
            self.gateway.apply_sync(answer(4, &[]), Instant::now());
            Ok(self.config.clone())
        }
    }

    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let same = same_config(&rig, &[(A, &up)]);
    rig.gateway.apply_sync(answer(3, &[A]), Instant::now());
    assert_closed(&rig).await;

    rig.gateway.pull(&Overtaken {
        gateway: rig.gateway.clone(),
        config: same.clone(),
    });
    assert_closed(&rig).await;
    assert_eq!(
        up.hits(),
        0,
        "that pull's rows may be older than the answer"
    );

    rig.gateway.pull(&FakeSource::answering(same));
    assert_eq!(ask(&rig).await.0, 200);
}

#[tokio::test]
async fn gw7a1_closed_binds_the_sticky_entry() {
    let a = Upstream::start(&["alpha"], json_answer("{\"at\":\"a\"}")).await;
    let b = Upstream::start(&["alpha"], json_answer("{\"at\":\"b\"}")).await;
    let rig = rig(&[(A, &a, ALPHA), (B, &b, ALPHA)], None).await;
    assert_eq!(ask(&rig).await.0, 200);
    let (stuck, name, other) = if a.hits() == 1 {
        (&a, A, &b)
    } else {
        (&b, B, &a)
    };
    rig.gateway.apply_sync(answer(1, &[name]), Instant::now());
    assert_eq!(ask(&rig).await.0, 200, "the open twin serves it");
    assert_eq!((stuck.hits(), other.hits()), (1, 1));
}

#[tokio::test]
async fn gw7a1_closed_binds_the_retry() {
    let a = Upstream::start(&["alpha"], json_answer("{}")).await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &a, ALPHA), (B, &b, ALPHA)], None).await;
    rig.gateway.apply_sync(answer(1, &[B]), Instant::now());
    a.stop();
    let (status, text) = ask(&rig).await;
    assert_ne!(status, 200, "{text}");
    assert_eq!(b.hits(), 0, "the retry went to a closed backend");
}

#[tokio::test]
async fn gw7a1_closed_binds_the_dead_engines_fallback() {
    const DEAD: &str = "strata-0000000d";
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    up.set_listing(r#"{"object":"list","data":[]}"#);
    let rig = rig(&[(DEAD, &up, ALPHA)], None).await;
    assert_eq!(ask(&rig).await.0, 200, "the fallback, while open");
    rig.gateway.apply_sync(answer(1, &[DEAD]), Instant::now());
    assert_closed(&rig).await;
    assert_eq!(up.hits(), 1);
}

#[tokio::test]
async fn gw7a1_a_malformed_answer_changes_nothing() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let now = Instant::now();
    rig.gateway.apply_sync(answer(3, &[A]), now);
    for text in [
        "nope",
        "{}",
        r#"{"epoch":9}"#,
        r#"{"closed":[],"verdicts":[]}"#,
        r#"{"epoch":"9","closed":[],"verdicts":[]}"#,
        r#"{"epoch":9,"closed":"all","verdicts":[]}"#,
        r#"{"epoch":9,"closed":[1],"verdicts":[]}"#,
    ] {
        rig.gateway.apply_sync(Ok(text.to_string()), now);
        assert_eq!(report(&rig.gateway)["epoch"], json!(3), "{text}");
        assert_closed(&rig).await;
    }
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw7a1_fifteen_seconds_with_no_answer_reopen_a_closed_backend() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let t0 = Instant::now();
    let at = |secs| t0 + Duration::from_secs(secs);
    let gone = || Err(ClientError::Unavailable);
    rig.gateway.apply_sync(answer(3, &[A]), t0);
    rig.gateway.apply_sync(gone(), at(1));
    rig.gateway.apply_sync(gone(), at(14));
    assert_closed(&rig).await;
    // A malformed answer is no answer: it does not start the 15 s again.
    rig.gateway.apply_sync(Ok("nope".into()), at(14));
    rig.gateway.apply_sync(gone(), at(17));
    let (status, text) = ask(&rig).await;
    assert_eq!(status, 200, "no manager: requests go on as today: {text}");
}

#[tokio::test]
async fn gw7a1_an_older_manager_changes_nothing_but_one_log_line() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let before = event_lines(&rig.log);
    let t0 = Instant::now();
    let older = || Err(ClientError::Other("no such method".into()));
    for secs in [0, 5, 20, 25] {
        rig.gateway
            .apply_sync(older(), t0 + Duration::from_secs(secs));
    }
    assert_eq!(ask(&rig).await.0, 200);
    assert_eq!(report(&rig.gateway)["epoch"], json!(0));
    assert_eq!(event_lines(&rig.log), before + 1, "{:?}", rig.log.lines());

    // The next time it stops answering is told again.
    rig.gateway
        .apply_sync(answer(1, &[]), t0 + Duration::from_secs(30));
    rig.gateway
        .apply_sync(older(), t0 + Duration::from_secs(35));
    assert_eq!(event_lines(&rig.log), before + 2, "{:?}", rig.log.lines());
}

/// A manager whose pull and sync the driver test watches and can hold.
struct Manager {
    config: GatewayConfig,
    answer: Mutex<String>,
    pulls: AtomicUsize,
    syncs: Mutex<Vec<(Instant, Value)>>,
    /// Held calls wait here until the test drops the sender.
    hold_pull: Option<Mutex<mpsc::Receiver<()>>>,
    hold_sync: Option<Mutex<mpsc::Receiver<()>>>,
}

impl Manager {
    fn new(config: GatewayConfig) -> Manager {
        Manager {
            config,
            answer: Mutex::new(answer(0, &[]).unwrap()),
            pulls: AtomicUsize::new(0),
            syncs: Mutex::default(),
            hold_pull: None,
            hold_sync: None,
        }
    }

    fn pulls(&self) -> usize {
        self.pulls.load(Ordering::SeqCst)
    }

    fn syncs(&self) -> usize {
        self.syncs.lock().unwrap().len()
    }
}

impl Source for Manager {
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
        self.pulls.fetch_add(1, Ordering::SeqCst);
        if let Some(hold) = &self.hold_pull {
            let _ = hold.lock().unwrap().recv();
        }
        Ok(self.config.clone())
    }

    fn engine_sync(&self, report: &str) -> Result<String, ClientError> {
        let report = serde_json::from_str(report).unwrap_or(Value::Null);
        self.syncs.lock().unwrap().push((Instant::now(), report));
        if let Some(hold) = &self.hold_sync {
            let _ = hold.lock().unwrap().recv();
        }
        Ok(self.answer.lock().unwrap().clone())
    }
}

/// The driver over `manager`, pulling each `pull`; dropping the sender stops it.
fn driven(rig: &Rig, manager: Arc<Manager>, pull: Duration) -> oneshot::Sender<()> {
    let (stop, stopped) = oneshot::channel::<()>();
    let cadence = Cadence {
        pull,
        pull_bound: Duration::from_secs(5),
        probe: Duration::from_secs(60),
        stop_grace: Duration::from_secs(1),
    };
    let gateway = rig.gateway.clone();
    tokio::spawn(drive(gateway, manager, cadence, async move {
        let _ = stopped.await;
    }));
    stop
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a1_with_nothing_closed_a_sync_goes_with_each_pull_and_wants_nothing() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let manager = Arc::new(Manager::new(same_config(&rig, &[(A, &up)])));
    let _stop = driven(&rig, manager.clone(), Duration::from_millis(20));
    until(
        "three syncs at the pull's pace",
        Duration::from_millis(900),
        || manager.syncs() >= 3,
    )
    .await;
    assert!(manager
        .syncs
        .lock()
        .unwrap()
        .iter()
        .all(|(_, report)| report["wanted"] == json!([])));
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a1_a_raised_epoch_is_reported_at_once_and_a_closed_backend_each_second_then_a_pull() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let manager = Arc::new(Manager::new(same_config(&rig, &[(A, &up)])));
    *manager.answer.lock().unwrap() = answer(7, &[A]).unwrap();
    // The next pull and its sync are a minute away.
    let _stop = driven(&rig, manager.clone(), Duration::from_secs(60));

    until("a second sync", WAIT, || manager.syncs() >= 2).await;
    {
        let syncs = manager.syncs.lock().unwrap();
        assert_eq!(syncs[1].1["epoch"], json!(7));
        let gap = syncs[1].0 - syncs[0].0;
        assert!(gap < Duration::from_millis(800), "not at once: {gap:?}");
    }
    until(
        "a sync each second while closed",
        Duration::from_secs(3),
        || manager.syncs() >= 3,
    )
    .await;
    assert_closed(&rig).await;

    let pulls = manager.pulls();
    *manager.answer.lock().unwrap() = answer(7, &[]).unwrap();
    until(
        "a pull asked at the reopening",
        Duration::from_secs(3),
        || manager.pulls() > pulls,
    )
    .await;
    let auth = rig.bearer();
    let reopened = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let (status, _, _) = post(rig.addr, PATH, &[("authorization", &auth)], BODY).await;
            if status == 200 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(reopened.is_ok(), "reopened once that pull is applied");
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a1_a_sync_that_hangs_delays_no_pull_and_no_request_and_is_one_at_a_time() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let (release, held) = mpsc::channel::<()>();
    let mut manager = Manager::new(same_config(&rig, &[(A, &up)]));
    manager.hold_sync = Some(Mutex::new(held));
    let manager = Arc::new(manager);
    let _stop = driven(&rig, manager.clone(), Duration::from_millis(20));
    until("pulls beside a held sync", WAIT, || {
        manager.syncs() >= 1 && manager.pulls() >= 5
    })
    .await;
    assert_eq!(ask(&rig).await.0, 200);
    assert_eq!(manager.syncs(), 1, "one call at a time");
    drop(release);
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a1_a_pull_that_hangs_delays_no_sync() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let (release, held) = mpsc::channel::<()>();
    let mut manager = Manager::new(same_config(&rig, &[(A, &up)]));
    manager.hold_pull = Some(Mutex::new(held));
    let manager = Arc::new(manager);
    let _stop = driven(&rig, manager.clone(), Duration::from_millis(20));
    until("syncs beside a held pull", WAIT, || {
        manager.pulls() == 1 && manager.syncs() >= 3
    })
    .await;
    drop(release);
}

/// A manager client whose sync hangs and whose pull answers.
struct HeldSync {
    entered: mpsc::Sender<()>,
    release: Arc<Mutex<mpsc::Receiver<()>>>,
}

impl ManagerClient for HeldSync {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
        Ok(config(&[], Vec::new()))
    }
    fn engine_sync(&self, _report: &str) -> Result<String, ClientError> {
        let _ = self.entered.send(());
        let _ = self.release.lock().unwrap().recv();
        answer(0, &[])
    }
}

#[test]
fn gw7a1_the_manager_source_syncs_on_a_connection_of_its_own() {
    let (entered, in_sync) = mpsc::channel();
    let (release, held) = mpsc::channel::<()>();
    let held = Arc::new(Mutex::new(held));
    let connections = Arc::new(AtomicUsize::new(0));
    let count = connections.clone();
    let source = Arc::new(ManagerSource::with_connector(move || {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(HeldSync {
            entered: entered.clone(),
            release: held.clone(),
        }) as Client)
    }));
    let syncing = source.clone();
    let sync = std::thread::spawn(move || syncing.engine_sync("{}"));
    in_sync
        .recv_timeout(WAIT)
        .expect("the source passes the sync to the client");
    let (pulled, answer_of_pull) = mpsc::channel();
    let pulling = source.clone();
    std::thread::spawn(move || pulled.send(pulling.gateway_config().is_ok()));
    assert_eq!(
        answer_of_pull.recv_timeout(WAIT),
        Ok(true),
        "the pull waited for the sync"
    );
    drop(release);
    assert_eq!(sync.join().unwrap(), answer(0, &[]));
    assert_eq!(connections.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a1_a_sync_that_hangs_reopens_a_closed_backend_once_the_answer_is_stale() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[(A, &up, ALPHA)], None).await;
    let (release, held) = mpsc::channel::<()>();
    let mut manager = Manager::new(same_config(&rig, &[(A, &up)]));
    manager.hold_sync = Some(Mutex::new(held));
    let manager = Arc::new(manager);
    // The last good answer is already older than the 15 s: no real wait.
    let stale = Instant::now()
        .checked_sub(Duration::from_secs(16))
        .expect("an instant 16 s back");
    rig.gateway.apply_sync(answer(1, &[A]), stale);
    assert_closed(&rig).await;

    let (_stop, stopped) = oneshot::channel::<()>();
    let cadence = Cadence {
        pull: Duration::from_secs(60),
        // The bound of one wait for the held sync.
        pull_bound: Duration::from_millis(50),
        probe: Duration::from_secs(60),
        stop_grace: Duration::from_secs(1),
    };
    tokio::spawn(drive(
        rig.gateway.clone(),
        manager.clone(),
        cadence,
        async move {
            let _ = stopped.await;
        },
    ));
    let auth = rig.bearer();
    let reopened = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let (status, _, _) = post(rig.addr, PATH, &[("authorization", &auth)], BODY).await;
            if status == 200 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(reopened.is_ok(), "a hung sync keeps the backend closed");
    assert_eq!(manager.syncs(), 1, "the call is still hanging");
    drop(release);
}

// ── SW4: the age of each backend's last request ─────────────────────

/// The `idle` age a report gives for `name`, `after` from now.
fn idle_age(gateway: &Gateway, name: &str, after: u64) -> Option<u64> {
    let text = gateway.sync_report_at(Instant::now() + Duration::from_secs(after));
    let report: Value = serde_json::from_str(&text).expect("JSON");
    report["idle"][name].as_u64()
}

#[tokio::test]
async fn sw4_the_report_ages_each_backends_last_request_from_its_end() {
    let release = Arc::new(Notify::new());
    let gated = Script::Gated {
        release: release.clone(),
        status: 200,
        body: b"{}".to_vec(),
    };
    let up = Upstream::start(&["alpha"], gated).await;
    let other = Upstream::start(&["beta"], json_answer("{}")).await;
    let beta: &[(&str, &str)] = &[("beta", "p2")];
    let rig = rig(&[(A, &up, ALPHA), (B, &other, beta)], None).await;

    let held = ask_later(&rig);
    up.wait_hits(1).await;
    // The one wait that tells the end of a request from its start.
    let admitted = Instant::now();
    until("a second in flight", WAIT, || {
        admitted.elapsed() >= Duration::from_millis(1100)
    })
    .await;
    release.notify_one();
    assert_eq!(held.await.unwrap().unwrap().all().await, b"{}");
    until("the request leaves the count", WAIT, || {
        in_flight(&report(&rig.gateway), A) == 0
    })
    .await;

    assert_eq!(idle_age(&rig.gateway, A, 0), Some(0), "since its end");
    let later = idle_age(&rig.gateway, A, 100).expect("an age");
    assert!((100..=101).contains(&later), "whole seconds: {later}");
    assert_eq!(idle_age(&rig.gateway, A, 10_000), Some(3600), "up to 3600");
    assert_eq!(idle_age(&rig.gateway, B, 100), None, "it served nothing");
}
