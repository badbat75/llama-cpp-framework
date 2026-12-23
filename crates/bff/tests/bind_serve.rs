//! BL4: the web service listens on a bind choice, one socket per resolved
//! address, and follows an interface's addresses on each re-read (ARCHITECTURE.md,
//! "Bind addresses as a choice, and a dynamic port", BL4). The interface list is
//! fake and the re-read is a tick the test sends: no real sleep decides anything,
//! and every wait is polled against a bound.

mod hermetic;

use pai_bff::serve::{serve_set, Net, ServeError};
use pai_core::bind::{Bind, Interface, Member};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(10);

/// A loopback port nothing listens on, just now.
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

/// The machine's list the test changes: `net` reads it, `tick` asks for a re-read.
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
    };
    (net, Machine { list, ticks })
}

impl Machine {
    /// Replaces the list and asks for a re-read.
    fn set_and_reread(&self, list: Vec<Interface>) {
        *self.list.lock().expect("the list") = list;
        self.ticks.send(()).expect("the service takes ticks");
    }
}

/// The service on its own thread, served until its stop is sent.
struct Served {
    thread: JoinHandle<Result<(), ServeError>>,
    stop: tokio::sync::oneshot::Sender<()>,
}

fn start(bind: Bind, port: u16, net: Net) -> Served {
    hermetic::redirect();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let thread = std::thread::spawn(move || {
        serve_set(&bind, port, net, async {
            let _ = stopped.await;
        })
    });
    Served { thread, stop }
}

impl Served {
    fn finish(self) {
        let _ = self.stop.send(());
        self.thread
            .join()
            .expect("the service thread")
            .expect("the service ends cleanly at a stop");
    }
}

/// Polls until a connect to `addr` answers, or the service has ended.
fn until_listening(addr: SocketAddr, served: &Served) {
    let deadline = Instant::now() + WAIT;
    loop {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
            return;
        }
        assert!(
            !served.thread.is_finished(),
            "the service ended before {addr} listened"
        );
        assert!(
            Instant::now() < deadline,
            "nothing listens on {addr} within the bound"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Polls until a connect to `addr` is refused: no socket is open there.
fn until_refused(addr: SocketAddr) {
    let deadline = Instant::now() + WAIT;
    while TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
        assert!(
            Instant::now() < deadline,
            "{addr} still accepts within the bound"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// One request on `addr` with `Host: host`, the whole answer as text.
fn answer(addr: SocketAddr, host: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("the socket accepts");
    stream.set_read_timeout(Some(WAIT)).expect("a read bound");
    write!(
        stream,
        "GET /api/version HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .expect("the request is written");
    let mut out = Vec::new();
    stream.read_to_end(&mut out).expect("the answer is read");
    String::from_utf8_lossy(&out).into_owned()
}

fn has_ipv6_loopback() -> bool {
    TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_ok()
}

/// BL4 2: `localhost` serves on both loopback sockets, each answering.
#[test]
fn bl4_2_a_localhost_choice_serves_each_loopback_socket() {
    if !has_ipv6_loopback() {
        eprintln!("skipped: ::1 cannot be bound on this machine");
        return;
    }
    let port = free_port();
    let lo = iface(
        "lo",
        vec![v4(127, 0, 0, 1), IpAddr::V6(Ipv6Addr::LOCALHOST)],
    );
    let (net, _machine) = machine(vec![lo]);
    let served = start(Bind::Members(vec![Member::Localhost]), port, net);
    let v4_addr = SocketAddr::new(v4(127, 0, 0, 1), port);
    let v6_addr = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port);
    until_listening(v4_addr, &served);
    until_listening(v6_addr, &served);
    for addr in [v4_addr, v6_addr] {
        let text = answer(addr, &format!("localhost:{port}"));
        assert!(
            text.starts_with("HTTP/1.1 401") && text.contains("session-required"),
            "{addr} answers the service with no session: {text}"
        );
    }
    served.finish();
}

/// BL4 4: an interface that gains an address gets a socket on it, and one that
/// loses its address closes its socket, on the next re-read.
#[test]
fn bl4_4_the_listener_set_follows_an_interface_that_changes_address() {
    let port = free_port();
    let (net, machine) = machine(vec![iface("wlan-test", vec![v4(127, 0, 0, 2)])]);
    let served = start(
        Bind::Members(vec![Member::Interface("wlan-test".into())]),
        port,
        net,
    );
    let old = SocketAddr::new(v4(127, 0, 0, 2), port);
    let new = SocketAddr::new(v4(127, 0, 0, 3), port);
    until_listening(old, &served);
    machine.set_and_reread(vec![iface("wlan-test", vec![v4(127, 0, 0, 3)])]);
    until_listening(new, &served);
    until_refused(old);
    served.finish();
}

/// BL4 4, fails closed: an interface with no address at the start listens on
/// nothing, the service stays up, and the wildcard is never opened for it. The
/// address it gets on a later re-read is served.
#[test]
fn bl4_4_an_interface_with_no_address_listens_on_nothing_until_it_gets_one() {
    let port = free_port();
    let (net, machine) = machine(vec![iface("wlan-test", vec![])]);
    let served = start(
        Bind::Members(vec![Member::Interface("wlan-test".into())]),
        port,
        net,
    );
    machine.set_and_reread(vec![iface("wlan-test", vec![v4(127, 0, 0, 2)])]);
    until_listening(SocketAddr::new(v4(127, 0, 0, 2), port), &served);
    until_refused(SocketAddr::new(v4(127, 0, 0, 1), port));
    served.finish();
}

/// BL4 5: the Host guard answers on every socket, not only the first: a
/// request with a foreign `Host` is refused on each loopback socket.
#[test]
fn bl4_5_the_host_guard_refuses_a_foreign_host_on_every_socket() {
    if !has_ipv6_loopback() {
        eprintln!("skipped: ::1 cannot be bound on this machine");
        return;
    }
    let port = free_port();
    let lo = iface(
        "lo",
        vec![v4(127, 0, 0, 1), IpAddr::V6(Ipv6Addr::LOCALHOST)],
    );
    let (net, _machine) = machine(vec![lo]);
    let served = start(Bind::Members(vec![Member::Localhost]), port, net);
    let v4_addr = SocketAddr::new(v4(127, 0, 0, 1), port);
    let v6_addr = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port);
    until_listening(v4_addr, &served);
    until_listening(v6_addr, &served);
    for addr in [v4_addr, v6_addr] {
        let text = answer(addr, "evil.example");
        assert!(
            text.starts_with("HTTP/1.1 403") && text.contains("request-bad-host"),
            "{addr} refuses a foreign Host: {text}"
        );
    }
    served.finish();
}
