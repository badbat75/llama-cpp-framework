//! GQ7a (ARCHITECTURE.md, "TCP keepalive on the gateway's sockets"): the file's
//! four keys reach `Limits`, and the gateway's two sockets of a held request, the
//! one it accepted and the one it opened to the backend, carry the keepalive
//! (Linux: read back from the test process's own descriptors).

mod common;

use std::time::Duration;

use pai_core::gateway_cfg::parse;
use pai_gateway::run::limits_from;
use pai_gateway::{Keepalive, Limits};

/// A file with no keepalive key carries the design's: on, 30 s, 10 s, 3.
#[test]
fn gq7a_the_file_default_is_the_design_keepalive() {
    let limits = limits_from(&parse("").expect("an empty file parses"));
    assert_eq!(limits.keepalive, Limits::DESIGN.keepalive);
    assert!(limits.keepalive.is_some(), "on by default");
}

/// The three figures are read in seconds and probes.
#[test]
fn gq7a_the_file_figures_reach_the_limits() {
    let limits = limits_from(
        &parse("[Gateway]\nKeepaliveIdle = 37\nKeepaliveInterval = 7\nKeepaliveCount = 5\n")
            .expect("the file parses"),
    );
    assert_eq!(
        limits.keepalive,
        Some(Keepalive {
            idle: Duration::from_secs(37),
            interval: Duration::from_secs(7),
            count: 5,
        })
    );
}

/// `Keepalive = false` is `None`, whatever the three figures say.
#[test]
fn gq7a_the_switch_off_is_none() {
    let limits = limits_from(
        &parse("[Gateway]\nKeepalive = false\nKeepaliveIdle = 37\n").expect("the file parses"),
    );
    assert_eq!(limits.keepalive, None);
}

#[cfg(target_os = "linux")]
mod wiring {
    use std::net::SocketAddr;
    use std::os::fd::BorrowedFd;
    use std::sync::Arc;

    use super::*;
    use crate::common::relay::*;
    use crate::common::*;
    use pai_gateway::listener::serve;
    use pai_gateway::{Gateway, LogSink};
    use socket2::SockRef;
    use tokio::io::AsyncWriteExt;
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::{oneshot, Notify};

    /// What one of the process's sockets reads back.
    #[derive(Debug, PartialEq, Eq)]
    struct Seen {
        on: bool,
        idle: Duration,
        interval: Duration,
        count: u32,
    }

    /// The process's own sockets whose local and peer addresses `want` accepts,
    /// read back. One `unsafe` borrow of a descriptor number the directory
    /// lists, used at once, so no production hook is needed.
    fn sockets(want: impl Fn(SocketAddr, SocketAddr) -> bool) -> Vec<Seen> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir("/proc/self/fd").expect("the fd directory") {
            let Ok(entry) = entry else { continue };
            let Ok(number) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            // SAFETY: the number was listed a moment ago; the borrow lives
            // for this iteration only, and a descriptor closed meanwhile
            // makes the calls below fail, never read memory.
            let fd = unsafe { BorrowedFd::borrow_raw(number) };
            let sock = SockRef::from(&fd);
            let (Ok(local), Ok(peer)) = (sock.local_addr(), sock.peer_addr()) else {
                continue;
            };
            let (Some(local), Some(peer)) = (local.as_socket(), peer.as_socket()) else {
                continue;
            };
            if !want(local, peer) {
                continue;
            }
            found.push(Seen {
                on: sock.keepalive().unwrap(),
                idle: sock.tcp_keepalive_time().unwrap(),
                interval: sock.tcp_keepalive_interval().unwrap(),
                count: sock.tcp_keepalive_retries().unwrap(),
            });
        }
        found
    }

    /// Serves a gateway with `limits` over one gated upstream through
    /// `listener::serve`, holds one request, and returns the figures of the
    /// accepted socket and of the socket to the backend.
    async fn held_request(limits: Limits) -> (Vec<Seen>, Vec<Seen>) {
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
        let memory = Arc::new(Memory::default());
        let log: Arc<dyn LogSink> = memory.clone();
        let gateway = Arc::new(Gateway::new(log.clone()).with_limits(limits));
        let key = drawn("0000000a", 0xa1);
        let source = FakeSource::answering(config(
            &[&key],
            vec![backend("llm", up.addr, "running", &[("alpha", "p1")])],
        ));
        gateway.pull(&source);
        gateway.probe_round().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let serving = tokio::spawn(serve(listener, gateway, limits, log, async {
            let _ = stop_rx.await;
        }));
        // The client: its own socket, so its local address is known.
        let mut client = TcpStream::connect(addr).await.unwrap();
        let body = r#"{"model":"alpha"}"#;
        let request = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: gateway\r\nAuthorization: {}\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            bearer(&key),
            body.len()
        );
        client.write_all(request.as_bytes()).await.unwrap();
        // The upstream holds the request: both sockets are open now.
        up.wait_hits(1).await;
        let client_local = client.local_addr().unwrap();
        let accepted = sockets(|local, peer| local == addr && peer == client_local);
        let to_backend = sockets(|_, peer| peer == up.addr);
        release.notify_one();
        let _ = stop_tx.send(());
        let _ = tokio::time::timeout(WAIT, serving).await;
        (accepted, to_backend)
    }

    /// The figures no default produces.
    fn custom() -> Limits {
        let mut limits = Limits::DESIGN;
        limits.keepalive = Some(Keepalive {
            idle: Duration::from_secs(37),
            interval: Duration::from_secs(7),
            count: 5,
        });
        limits
    }

    /// With the setting on, the accepted socket and the one to the backend both
    /// carry it.
    #[tokio::test]
    async fn gq7a_the_accepted_and_the_backend_socket_carry_the_keepalive() {
        let (accepted, to_backend) = held_request(custom()).await;
        let want = || Seen {
            on: true,
            idle: Duration::from_secs(37),
            interval: Duration::from_secs(7),
            count: 5,
        };
        assert_eq!(
            (accepted, to_backend),
            (vec![want()], vec![want()]),
            "the accepted socket, then the socket to the backend"
        );
    }

    /// With the switch off, neither socket has `SO_KEEPALIVE`.
    #[tokio::test]
    async fn gq7a_with_the_switch_off_neither_socket_has_keepalive() {
        let mut limits = custom();
        limits.keepalive = None;
        let (accepted, to_backend) = held_request(limits).await;
        assert_eq!(accepted.len(), 1, "the accepted socket was found");
        assert_eq!(to_backend.len(), 1, "the socket to the backend was found");
        assert!(!accepted[0].on, "accepted: SO_KEEPALIVE off");
        assert!(!to_backend[0].on, "to the backend: SO_KEEPALIVE off");
    }
}
