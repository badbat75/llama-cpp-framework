//! BL4: the gateway listens on a bind choice, one socket per resolved address,
//! and follows an interface's addresses on each re-read (ARCHITECTURE.md, "Bind
//! addresses as a choice, and a dynamic port", BL4). The interface list is fake and
//! the re-read is a tick the test sends; every wait is polled against a bound.

mod common;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::*;
use pai_core::bind::Interface;
use pai_gateway::run::{serve_set, Cadence, Net};
use pai_gateway::{LogSink, Source};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream as AsyncStream;

const WAIT: Duration = Duration::from_secs(10);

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

/// A `gateway.ini` in `dir` with `text`.
fn ini(dir: &tempfile::TempDir, text: &str) -> PathBuf {
    let path = dir.path().join("gateway.ini");
    std::fs::write(&path, text).expect("write gateway.ini");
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

/// The machine the test changes: `net` reads it, `tick` asks for a re-read.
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

/// One `GET /v1/models` on `addr`, with `auth` as the Authorization header when
/// given; the status line of the answer.
async fn status_on(addr: SocketAddr, auth: Option<&str>) -> std::io::Result<String> {
    let mut stream = AsyncStream::connect(addr).await?;
    let header = auth
        .map(|key| format!("Authorization: Bearer {key}\r\n"))
        .unwrap_or_default();
    let request =
        format!("GET /v1/models HTTP/1.1\r\nHost: gateway\r\n{header}Connection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await?;
    Ok(String::from_utf8_lossy(&response)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string())
}

/// Polls until `addr` answers `200` to the keyed request, or the bound passes.
async fn until_200(addr: SocketAddr, key: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(line) = status_on(addr, Some(key)).await {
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

/// Polls until a connect to `addr` is refused.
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

fn has_ipv6_loopback() -> bool {
    std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_ok()
}

/// BL4 2: `localhost` serves on both loopback sockets, the keyed listing on each.
#[tokio::test]
async fn bl4_2_a_localhost_choice_serves_each_loopback_socket() {
    if !has_ipv6_loopback() {
        eprintln!("skipped: ::1 cannot be bound on this machine");
        return;
    }
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(
        &dir,
        &format!("[Gateway]\nBind = localhost\nPort = {port}\n"),
    );
    let key = drawn("0000000b", 0xb2);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let lo = iface(
        "lo",
        vec![v4(127, 0, 0, 1), IpAddr::V6(Ipv6Addr::LOCALHOST)],
    );
    let (net, _machine) = machine(vec![lo]);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(path, source, log, cadence(), net, async {
        let _ = stop_rx.await;
    }));
    for addr in [
        SocketAddr::new(v4(127, 0, 0, 1), port),
        SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port),
    ] {
        until_200(addr, &key.text).await;
    }
    let _ = stop_tx.send(());
    serving
        .await
        .expect("serve did not panic")
        .expect("serve ends cleanly at a stop");
}

/// BL4 4: an interface that changes address moves its listener on the next
/// re-read: the new address serves, the old one is refused.
#[tokio::test]
async fn bl4_4_the_gateway_follows_an_interface_that_changes_address() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(
        &dir,
        &format!("[Gateway]\nBind = wlan-test\nPort = {port}\n"),
    );
    let key = drawn("0000000c", 0xc3);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let (net, machine) = machine(vec![iface("wlan-test", vec![v4(127, 0, 0, 2)])]);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(path, source, log, cadence(), net, async {
        let _ = stop_rx.await;
    }));
    let old = SocketAddr::new(v4(127, 0, 0, 2), port);
    let new = SocketAddr::new(v4(127, 0, 0, 3), port);
    until_200(old, &key.text).await;
    machine.set_and_reread(vec![iface("wlan-test", vec![v4(127, 0, 0, 3)])]);
    until_200(new, &key.text).await;
    until_refused(old).await;
    let _ = stop_tx.send(());
    serving
        .await
        .expect("serve did not panic")
        .expect("serve ends cleanly at a stop");
}

/// BL4 5: the key check answers on every socket: a keyless request on the IPv6
/// loopback socket is refused with 401 while the keyed one is listed.
#[tokio::test]
async fn bl4_5_the_key_check_answers_on_every_socket() {
    if !has_ipv6_loopback() {
        eprintln!("skipped: ::1 cannot be bound on this machine");
        return;
    }
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(
        &dir,
        &format!("[Gateway]\nBind = localhost\nPort = {port}\n"),
    );
    let key = drawn("0000000d", 0xd4);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let lo = iface(
        "lo",
        vec![v4(127, 0, 0, 1), IpAddr::V6(Ipv6Addr::LOCALHOST)],
    );
    let (net, _machine) = machine(vec![lo]);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(path, source, log, cadence(), net, async {
        let _ = stop_rx.await;
    }));
    let v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port);
    until_200(v6, &key.text).await;
    let line = status_on(v6, None).await.expect("the socket answers");
    assert!(line.starts_with("HTTP/1.1 401"), "no key on [::1]: {line}");
    let _ = stop_tx.send(());
    serving
        .await
        .expect("serve did not panic")
        .expect("serve ends cleanly at a stop");
}

/// Waits, within the bound, until the log holds `count` lines of `key`'s text.
async fn until_logged(log: &Memory, key: &str, count: usize) {
    let text = pai_core::strings::t(key);
    let deadline = Instant::now() + WAIT;
    while log.lines().iter().filter(|l| l.contains(&text)).count() != count {
        assert!(
            Instant::now() < deadline,
            "{key} x{count} never logged: {:?}",
            log.lines()
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// BL4: a choice with no address listens on nothing and says so once; the
/// address that comes back is served with one line; an address that goes
/// closes its socket and empties the set again.
#[tokio::test]
async fn bl4_an_empty_set_says_so_and_again_when_it_comes_back_and_goes() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(
        &dir,
        &format!("[Gateway]\nBind = wlan-test\nPort = {port}\n"),
    );
    let key = drawn("0000000e", 0xe5);
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[&key], vec![])));
    let log = Arc::new(Memory::default());
    let (net, machine) = machine(vec![iface("wlan-test", vec![])]);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(
        path,
        source,
        log.clone(),
        cadence(),
        net,
        async {
            let _ = stop_rx.await;
        },
    ));
    let addr = SocketAddr::new(v4(127, 0, 0, 2), port);
    until_logged(&log, "bind-set-empty", 1).await;
    machine.set_and_reread(vec![iface("wlan-test", vec![v4(127, 0, 0, 2)])]);
    until_200(addr, &key.text).await;
    until_logged(&log, "bind-set-back", 1).await;
    machine.set_and_reread(vec![iface("wlan-test", vec![])]);
    until_refused(addr).await;
    until_logged(&log, "bind-set-empty", 2).await;
    let _ = stop_tx.send(());
    serving
        .await
        .expect("serve did not panic")
        .expect("serve ends cleanly at a stop");
}
