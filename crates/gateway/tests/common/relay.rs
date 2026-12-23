//! GW4a fixtures: scripted upstream backends on loopback (they answer the probes
//! `GET /v1/models` and what their `Script` says to a relayed request), a hyper
//! client that keeps the answer's body, and a rig that serves a gateway with its
//! limits. Waits are bounded; nothing sleeps for a fixed time.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::client::conn::http1;
use hyper::{HeaderMap, Request};
use hyper_util::rt::TokioIo;
use pai_core::client::GatewayConfig;
use pai_gateway::{Gateway, Limits};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

use super::{backend, config, drawn, new_gateway_with, Drawn, FakeSource, Memory};

/// The longest a test waits for a condition before it fails.
pub const WAIT: Duration = Duration::from_secs(10);

/// One request an upstream received (never a probe).
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn has(&self, name: &str) -> bool {
        self.header(name).is_some()
    }
}

/// What an upstream does with a relayed request.
#[derive(Clone)]
pub enum Script {
    /// Answers at once with this status, headers and body.
    Answer {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// Answers its head and `first`, waits for `release`, then sends `rest` and ends.
    Stream {
        first: Vec<u8>,
        rest: Vec<u8>,
        release: Arc<Notify>,
    },
    /// Waits for `release`, then answers as `Answer` does.
    Gated {
        release: Arc<Notify>,
        status: u16,
        body: Vec<u8>,
    },
    /// Reads the request and closes the connection with no answer.
    Lost,
    /// Reads the request and writes these bytes exactly, then closes.
    Raw(Vec<u8>),
    /// Reads the request and never answers; `gone` is notified when the gateway
    /// closes its socket.
    Hang,
}

/// A 200 JSON answer with `body`.
pub fn json_answer(body: &str) -> Script {
    Script::Answer {
        status: 200,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: body.as_bytes().to_vec(),
    }
}

/// A listing that makes the upstream read a probe and never answer it.
pub const SILENT: &str = "silent";

/// A scripted upstream on a loopback ephemeral port. Dropping it, or `stop`, closes
/// its listener: a later connect is refused.
pub struct Upstream {
    pub addr: SocketAddr,
    /// Probes (`GET /v1/models`) answered so far.
    probes: Arc<std::sync::atomic::AtomicUsize>,
    /// Set by `stop`: the listener is closed.
    stopped: Arc<std::sync::atomic::AtomicBool>,
    script: Arc<Mutex<Script>>,
    listing: Arc<Mutex<String>>,
    seen: Arc<Mutex<Vec<Seen>>>,
    /// Notified (one permit) each time a `Hang` or a `Stream` sees the gateway close.
    pub gone: Arc<Notify>,
    task: tokio::task::JoinHandle<()>,
}

impl Upstream {
    /// An upstream that lists `models` on `GET /v1/models` and answers relayed
    /// requests as `script` says.
    pub async fn start(models: &[&str], script: Script) -> Upstream {
        Upstream::start_with_status(models, "loaded", script).await
    }

    /// An upstream whose listing says each model has `status` (`loaded`, `loading`, ...).
    pub async fn start_with_status(models: &[&str], status: &str, script: Script) -> Upstream {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let script = Arc::new(Mutex::new(script));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let gone = Arc::new(Notify::new());
        let listing = Arc::new(Mutex::new(listing_of(models, status)));
        let probes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (s, v, g) = (script.clone(), seen.clone(), gone.clone());
        let (p, served) = (probes.clone(), listing.clone());
        let task = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                let (s, v, g, l, p) = (s.clone(), v.clone(), g.clone(), served.clone(), p.clone());
                tokio::spawn(async move { serve_conn(socket, s, v, g, l, p).await });
            }
        });
        Upstream {
            addr,
            probes,
            stopped,
            script,
            listing,
            seen,
            gone,
            task,
        }
    }

    pub fn set(&self, script: Script) {
        *self.script.lock().unwrap() = script;
    }

    /// The body `GET /v1/models` answers from now on.
    pub fn set_listing(&self, body: &str) {
        *self.listing.lock().unwrap() = body.to_string();
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    pub fn hits(&self) -> usize {
        self.seen().len()
    }

    /// Waits (bounded) until the upstream has received `n` relayed requests.
    pub async fn wait_hits(&self, n: usize) {
        let ok = tokio::time::timeout(WAIT, async {
            while self.hits() < n {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
        assert!(
            ok.is_ok(),
            "the upstream received {} of {n} requests",
            self.hits()
        );
    }

    /// Closes the listener: connections to it are refused from now on.
    pub fn stop(&self) {
        self.stopped
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.task.abort();
    }

    /// Whether `stop` was called.
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Probes answered so far.
    pub fn probes(&self) -> usize {
        self.probes.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Drop for Upstream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn listing_of(models: &[&str], status: &str) -> String {
    let rows: Vec<serde_json::Value> = models
        .iter()
        .map(|m| serde_json::json!({"id": m, "status": {"value": status}, "source": "preset"}))
        .collect();
    serde_json::json!({"object": "list", "data": rows}).to_string()
}

/// Reads one request: its head, its body, the rest of the bytes read past it.
async fn read_request(socket: &mut TcpStream) -> Option<Seen> {
    let mut buf = Vec::new();
    let head_end = loop {
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        let mut chunk = [0u8; 4096];
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let path = first.next()?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_string(), v.trim().to_string()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body: Vec<u8> = buf[head_end + 4..].to_vec();
    while body.len() < length {
        let mut chunk = [0u8; 4096];
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    Some(Seen {
        method,
        path,
        headers,
        body,
    })
}

fn head_bytes(status: u16, headers: &[(String, String)], length: Option<usize>) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} X\r\nConnection: close\r\n");
    for (name, value) in headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(length) = length {
        out.push_str(&format!("Content-Length: {length}\r\n"));
    }
    out.push_str("\r\n");
    out.into_bytes()
}

/// Waits until the peer closes its side (or the socket fails).
async fn wait_eof(socket: &mut TcpStream) {
    let mut sink = [0u8; 1024];
    loop {
        match socket.read(&mut sink).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

async fn serve_conn(
    mut socket: TcpStream,
    script: Arc<Mutex<Script>>,
    seen: Arc<Mutex<Vec<Seen>>>,
    gone: Arc<Notify>,
    listing: Arc<Mutex<String>>,
    probes: Arc<std::sync::atomic::AtomicUsize>,
) {
    let Some(request) = read_request(&mut socket).await else {
        return;
    };
    if request.path == "/v1/models" {
        let body = listing.lock().unwrap().clone().into_bytes();
        if body == SILENT.as_bytes() {
            wait_eof(&mut socket).await;
            return;
        }
        let head = head_bytes(
            200,
            &[("Content-Type".into(), "application/json".into())],
            Some(body.len()),
        );
        let _ = socket.write_all(&head).await;
        let _ = socket.write_all(&body).await;
        probes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        return;
    }
    seen.lock().unwrap().push(request);
    let current = script.lock().unwrap().clone();
    match current {
        Script::Answer {
            status,
            headers,
            body,
        } => {
            let _ = socket
                .write_all(&head_bytes(status, &headers, Some(body.len())))
                .await;
            let _ = socket.write_all(&body).await;
        }
        Script::Gated {
            release,
            status,
            body,
        } => {
            release.notified().await;
            let _ = socket
                .write_all(&head_bytes(status, &[], Some(body.len())))
                .await;
            let _ = socket.write_all(&body).await;
        }
        Script::Lost => {}
        Script::Raw(bytes) => {
            let _ = socket.write_all(&bytes).await;
        }
        Script::Hang => {
            wait_eof(&mut socket).await;
            gone.notify_one();
        }
        Script::Stream {
            first,
            rest,
            release,
        } => {
            let head = head_bytes(
                200,
                &[("Content-Type".into(), "text/event-stream".into())],
                None,
            );
            let _ = socket.write_all(&head).await;
            let _ = socket.write_all(&first).await;
            tokio::select! {
                () = release.notified() => {
                    let _ = socket.write_all(&rest).await;
                }
                () = wait_eof(&mut socket) => gone.notify_one(),
            }
        }
    }
}

/// A client's answer: the status, the headers and the body, read as it arrives.
/// Dropping it closes the connection.
pub struct Live {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Incoming,
    _conn: Conn,
}

/// The connection task, aborted when its answer or request is dropped.
struct Conn(tokio::task::JoinHandle<()>);

impl Drop for Conn {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Live {
    /// The next chunk of the body, `None` at its end.
    pub async fn next_chunk(&mut self) -> Option<Result<Bytes, String>> {
        loop {
            match self.body.frame().await? {
                Ok(frame) => match frame.into_data() {
                    Ok(data) => return Some(Ok(data)),
                    Err(_) => continue,
                },
                Err(e) => return Some(Err(e.to_string())),
            }
        }
    }

    /// The whole body, bounded by `WAIT`.
    pub async fn all(mut self) -> Vec<u8> {
        let read = tokio::time::timeout(WAIT, async {
            let mut out = Vec::new();
            while let Some(chunk) = self.next_chunk().await {
                out.extend_from_slice(&chunk.expect("the body failed"));
            }
            out
        })
        .await;
        read.expect("the body did not end within the bound")
    }
}

/// One request through the gateway at `addr`: returns once the answer's head is in.
pub async fn send(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Vec<u8>,
) -> Result<Live, String> {
    send_within(WAIT, addr, method, path, headers, body).await
}

/// [`send`] with the head's bound given, for an answer the gateway keeps longer
/// than `WAIT`.
pub async fn send_within(
    bound: Duration,
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Vec<u8>,
) -> Result<Live, String> {
    let stream = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|e| e.to_string())?;
    let conn = Conn(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", addr.to_string())
        .header("connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request
        .body(Full::new(Bytes::from(body)))
        .map_err(|e| e.to_string())?;
    let response = tokio::time::timeout(bound, sender.send_request(request))
        .await
        .map_err(|_| "no answer head within the bound".to_string())?
        .map_err(|e| e.to_string())?;
    let (parts, body) = response.into_parts();
    Ok(Live {
        status: parts.status.as_u16(),
        headers: parts.headers,
        body,
        _conn: conn,
    })
}

/// A request sent and answered in full: the status, the headers and the body.
pub async fn post(
    addr: SocketAddr,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, HeaderMap, String) {
    let live = send(addr, "POST", path, headers, body.as_bytes().to_vec())
        .await
        .expect("the request failed");
    let status = live.status;
    let head = live.headers.clone();
    let text = String::from_utf8_lossy(&live.all().await).into_owned();
    (status, head, text)
}

/// A gateway's router served on a loopback ephemeral port by `axum::serve`.
pub async fn serve_router(gateway: Arc<Gateway>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = gateway
        .router()
        .into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

/// What a rig's gateway is serving: its key, its log and its address.
pub struct Rig {
    pub key: Drawn,
    pub log: Arc<Memory>,
    pub gateway: Arc<Gateway>,
    pub addr: SocketAddr,
}

impl Rig {
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.key.text)
    }
}

/// One backend of a rig: its name, its upstream and its models as (name, profile).
pub type Member<'a> = (&'a str, &'a Upstream, &'a [(&'a str, &'a str)]);

/// A gateway over `members` (name, upstream, models as (name, profile)), with
/// `limits`, pulled and probed once, served on loopback. Every member is running.
pub async fn rig(members: &[Member<'_>], limits: Option<Limits>) -> Rig {
    let key = drawn("0000000a", 0xa1);
    let backends = members
        .iter()
        .map(|(name, upstream, models)| backend(name, upstream.addr, "running", models))
        .collect();
    let answer: GatewayConfig = config(&[&key], backends);
    let live: Vec<(&str, &Upstream)> = members
        .iter()
        .filter(|(_, up, _)| !up.is_stopped())
        .map(|(name, up, _)| (*name, *up))
        .collect();
    let source = FakeSource::answering(answer);
    let (gateway, log) = new_gateway_with(limits.unwrap_or(Limits::DESIGN));
    let gateway = Arc::new(gateway);
    gateway.pull(&source);
    // A slow probe must not leave a member unknown: probe until each live member has answered.
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        gateway.probe_round().await;
        let missing: Vec<&str> = live
            .iter()
            .filter(|(_, up)| up.probes() == 0)
            .map(|(name, _)| *name)
            .collect();
        if missing.is_empty() {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the probe never answered for member {missing:?}"
        );
    }
    let addr = serve_router(gateway.clone()).await;
    Rig {
        key,
        log,
        gateway,
        addr,
    }
}
