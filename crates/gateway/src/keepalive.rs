//! The TCP keepalive of the gateway's sockets (ARCHITECTURE.md, "TCP keepalive
//! on the gateway's sockets"): `SO_KEEPALIVE` and the three figures on every
//! socket the gateway accepts and opens, through `socket2`. A failure to set
//! an option is ignored, as `set_nodelay`'s is: it is not a security control,
//! and failing the connection for it would turn a convenience into an outage.

use std::time::Duration;

use tokio::net::TcpStream;

/// The three figures of one keepalive: the idle time before the first probe,
/// the time between probes and the probes before the connection is dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keepalive {
    pub idle: Duration,
    pub interval: Duration,
    pub count: u32,
}

/// Sets `setting` on `stream`, beside the socket's other options: `None` (the
/// switch off) sets nothing, `SO_KEEPALIVE` staying as the OS ships it. With a
/// setting, `SO_KEEPALIVE` and the three figures go on one call: on Windows
/// the idle time and the interval are written together in milliseconds
/// (`SIO_KEEPALIVE_VALS`), so both are always passed, and the count through
/// `TCP_KEEPCNT` (absent before Windows 10 1703, whose error is ignored as
/// above: the count there is the system's fixed 10).
pub(crate) fn apply(stream: &TcpStream, setting: Option<Keepalive>) {
    let Some(keepalive) = setting else {
        return;
    };
    let tcp = socket2::TcpKeepalive::new()
        .with_time(keepalive.idle)
        .with_interval(keepalive.interval)
        .with_retries(keepalive.count);
    let _ = socket2::SockRef::from(stream).set_tcp_keepalive(&tcp);
}
