//! GQ7a: `keepalive::apply` on a loopback pair, read back with socket2's getters.

use std::time::Duration;

#[cfg(target_os = "linux")]
use socket2::SockRef;
#[cfg(target_os = "linux")]
use tokio::net::{TcpListener, TcpStream};

#[cfg(target_os = "linux")]
use super::keepalive::apply;
use super::keepalive::Keepalive;

/// A connected loopback pair: (client side, accepted side).
#[cfg(target_os = "linux")]
async fn pair() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (client, accepted) = tokio::join!(TcpStream::connect(addr), listener.accept());
    (client.unwrap(), accepted.unwrap().0)
}

/// Not the shipped 30, 10, 3 and not the kernel's 7200, 75, 9.
#[cfg(target_os = "linux")]
const SETTING: Keepalive = Keepalive {
    idle: Duration::from_secs(37),
    interval: Duration::from_secs(7),
    count: 5,
};

/// GQ7a: a setting turns `SO_KEEPALIVE` on and sets the three figures.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn gq7a_apply_sets_the_switch_and_the_three_figures() {
    let (stream, _peer) = pair().await;
    let sock = SockRef::from(&stream);
    assert!(!sock.keepalive().unwrap(), "a new socket has it off");
    apply(&stream, Some(SETTING));
    assert!(sock.keepalive().unwrap(), "SO_KEEPALIVE is on");
    assert_eq!(sock.tcp_keepalive_time().unwrap(), SETTING.idle);
    assert_eq!(sock.tcp_keepalive_interval().unwrap(), SETTING.interval);
    assert_eq!(sock.tcp_keepalive_retries().unwrap(), SETTING.count);
}

/// GQ7a: the figures reach the accepted side as well as the connecting one
/// (each socket is set on its own).
#[cfg(target_os = "linux")]
#[tokio::test]
async fn gq7a_apply_works_on_the_accepted_socket_too() {
    let (_client, accepted) = pair().await;
    apply(&accepted, Some(SETTING));
    let sock = SockRef::from(&accepted);
    assert!(sock.keepalive().unwrap());
    assert_eq!(sock.tcp_keepalive_time().unwrap(), SETTING.idle);
}

/// GQ7a: `None` (the switch off) sets nothing: `SO_KEEPALIVE` stays off and
/// the kernel's figures are kept.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn gq7a_apply_with_the_switch_off_leaves_keepalive_off() {
    let (stream, _peer) = pair().await;
    let sock = SockRef::from(&stream);
    let before = sock.tcp_keepalive_time().unwrap();
    apply(&stream, None);
    assert!(!sock.keepalive().unwrap(), "SO_KEEPALIVE stays off");
    assert_eq!(sock.tcp_keepalive_time().unwrap(), before, "no figure set");
}

/// GQ7a: the design's figures are on, 30 s, 10 s, 3 probes.
#[test]
fn gq7a_the_design_limits_hold_keepalive_30_10_3() {
    assert_eq!(
        crate::Limits::DESIGN.keepalive,
        Some(Keepalive {
            idle: Duration::from_secs(30),
            interval: Duration::from_secs(10),
            count: 3,
        })
    );
}
