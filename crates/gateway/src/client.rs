//! The HTTP client of the probes and the relay (ARCHITECTURE.md, "The relay",
//! "Client"): one request on one connection to a backend's address. No pool,
//! redirect, proxy, resolver or TLS. The connection belongs to the answer: when
//! the answer is dropped, the connection is closed.

use std::net::SocketAddr;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::client::conn::http1;
use hyper::header::{CONNECTION, HOST};
use hyper::{HeaderMap, Request, Response};
use hyper_util::rt::TokioIo;
use tokio::net::TcpStream;

use crate::{keepalive, Keepalive};

/// The time a probe's connection may take to open. The whole request is bounded
/// by the caller.
const CONNECT_BOUND: Duration = Duration::from_secs(2);

/// Why a request failed, by the stage it failed at.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The connection was refused: the backend is not listening.
    ConnectRefused,
    /// The connection did not open in time, or the protocol did not start.
    ConnectFailed,
    /// The request was sent, and the connection ended before any response header.
    LostBeforeHeaders,
    /// The body did not read whole, or passed its bound.
    BodyFailed,
}

/// The connection task, stopped when its answer is dropped.
struct Connection(tokio::task::JoinHandle<()>);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// An answer's head, and its body. The body owns the connection: dropping the
/// answer closes it.
pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Incoming,
    _connection: Connection,
}

/// Sends `request` to `address` on a new connection (opened within `connect`),
/// and answers its head. The request's `Host` is the address, and it asks the
/// connection to close after the answer. `keepalive` is the TCP keepalive of
/// the connection (GQ7a); `None` leaves it as the OS ships it, and the probes
/// pass `None`.
pub async fn open(
    address: SocketAddr,
    mut request: Request<Full<Bytes>>,
    connect: Duration,
    keepalive: Option<Keepalive>,
) -> Result<Reply, Error> {
    let stream = match tokio::time::timeout(connect, TcpStream::connect(address)).await {
        Err(_) => return Err(Error::ConnectFailed),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
            return Err(Error::ConnectRefused)
        }
        Ok(Err(_)) => return Err(Error::ConnectFailed),
        Ok(Ok(stream)) => stream,
    };
    let _ = stream.set_nodelay(true);
    keepalive::apply(&stream, keepalive);
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|_| Error::ConnectFailed)?;
    let connection = Connection(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let headers = request.headers_mut();
    headers.insert(
        HOST,
        address
            .to_string()
            .parse()
            .map_err(|_| Error::ConnectFailed)?,
    );
    headers.insert(CONNECTION, hyper::header::HeaderValue::from_static("close"));
    let response: Response<Incoming> = sender
        .send_request(request)
        .await
        .map_err(|_| Error::LostBeforeHeaders)?;
    let (parts, body) = response.into_parts();
    Ok(Reply {
        status: parts.status.as_u16(),
        headers: parts.headers,
        body,
        _connection: connection,
    })
}

/// `GET path` on `address`: the status and the body, the body read up to
/// `max_bytes` (a longer one is `BodyFailed`).
pub async fn get(
    address: SocketAddr,
    path: &str,
    max_bytes: usize,
) -> Result<(u16, Vec<u8>), Error> {
    let request = Request::get(path)
        .body(Full::new(Bytes::new()))
        .map_err(|_| Error::ConnectFailed)?;
    let Reply {
        status,
        body,
        _connection,
        ..
    } = open(address, request, CONNECT_BOUND, None).await?;
    let bytes = Limited::new(body, max_bytes)
        .collect()
        .await
        .map_err(|_| Error::BodyFailed)?
        .to_bytes();
    Ok((status, bytes.to_vec()))
}
