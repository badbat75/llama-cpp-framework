//! The listener (ARCHITECTURE.md, "The listener"): the serve loop that bounds what
//! a host with no key can hold. `axum::serve` sets no header timer, has no cap and
//! leaves its connections to tasks nothing can end, so this loop takes a permit
//! before each accept, reads heads under a timeout and cap, and ends every
//! connection at a stop.

use std::future::Future;
use std::io::IoSlice;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::extract::ConnectInfo;
use axum::serve::Listener;
use axum::Extension;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpListener;
use tokio::sync::{watch, Semaphore};
use tokio::task::JoinSet;
use tokio::time::Sleep;

use crate::{keepalive, line, log, Gateway, Limits, LogSink};

/// The least time between two `connections` lines: the cap is told once as it is
/// reached, not at every refill.
const FULL_LINE_FLOOR: Duration = Duration::from_secs(60);

/// A connection whose writes end it when one makes no progress for `bound`: a
/// client that stops reading holds nothing past it. The timer runs only while a
/// write is pending, and a write that completes clears it.
struct Stalled<T> {
    io: T,
    bound: Duration,
    timer: Option<Pin<Box<Sleep>>>,
}

impl<T> Stalled<T> {
    /// Settles a write poll: a finished one clears the timer, a pending one arms it.
    fn settle<R>(
        &mut self,
        cx: &mut Context<'_>,
        polled: Poll<std::io::Result<R>>,
    ) -> Poll<std::io::Result<R>> {
        if polled.is_ready() {
            self.timer = None;
            return polled;
        }
        let bound = self.bound;
        let timer = self
            .timer
            .get_or_insert_with(|| Box::pin(tokio::time::sleep(bound)));
        if timer.as_mut().poll(cx).is_ready() {
            self.timer = None;
            return Poll::Ready(Err(std::io::ErrorKind::TimedOut.into()));
        }
        Poll::Pending
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Stalled<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Stalled<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let polled = Pin::new(&mut self.io).poll_write(cx, buf);
        self.settle(cx, polled)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<std::io::Result<usize>> {
        let polled = Pin::new(&mut self.io).poll_write_vectored(cx, bufs);
        self.settle(cx, polled)
    }

    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let polled = Pin::new(&mut self.io).poll_flush(cx);
        self.settle(cx, polled)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

/// Serves `gateway`'s router on `listener` until `stop` resolves; then it stops
/// accepting, gives the open connections `limits.stop_grace`, and cuts the rest.
pub async fn serve(
    listener: TcpListener,
    gateway: Arc<Gateway>,
    limits: Limits,
    log: Arc<dyn LogSink>,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let places = Arc::new(Semaphore::new(limits.connections));
    serve_sharing(listener, gateway, limits, places, log, stop).await
}

/// [`serve`] with the connections cap's places given: the sockets of one set
/// share them (BL4d).
pub(crate) async fn serve_sharing(
    mut listener: TcpListener,
    gateway: Arc<Gateway>,
    limits: Limits,
    places: Arc<Semaphore>,
    log: Arc<dyn LogSink>,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let app = gateway.router();
    let (ending, ended) = watch::channel(false);
    let mut connections = JoinSet::new();
    let mut full_told: Option<Instant> = None;
    // Raised for this socket's requests alone, not the set's other sockets'.
    let cut = Arc::new(AtomicBool::new(false));
    tokio::pin!(stop);
    loop {
        // A place is taken before the accept: past the cap, connections wait in the
        // kernel's backlog. Finished connection tasks are reaped as they come.
        let place = match places.clone().try_acquire_owned() {
            Ok(place) => place,
            Err(_) => {
                if full_told.is_none_or(|told| told.elapsed() >= FULL_LINE_FLOOR) {
                    full_told = Some(Instant::now());
                    log.line(&log::connections_full());
                }
                tokio::select! {
                    () = &mut stop => break,
                    Some(_) = connections.join_next(), if !connections.is_empty() => continue,
                    place = places.clone().acquire_owned() => match place {
                        Ok(place) => place,
                        Err(_) => break,
                    },
                }
            }
        };
        let (stream, peer): (_, SocketAddr) = tokio::select! {
            () = &mut stop => break,
            Some(_) = connections.join_next(), if !connections.is_empty() => continue,
            accepted = Listener::accept(&mut listener) => accepted,
        };
        let _ = stream.set_nodelay(true);
        keepalive::apply(&stream, limits.keepalive);
        let io = Stalled {
            io: stream,
            bound: limits.stall,
            timer: None,
        };
        let service = TowerToHyperService::new(
            app.clone()
                .layer(Extension(ConnectInfo(peer)))
                .layer(Extension(line::Cut(cut.clone()))),
        );
        let connection = http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(limits.header_timeout)
            .max_buf_size(limits.max_head)
            .serve_connection(TokioIo::new(io), service);
        let mut ended = ended.clone();
        connections.spawn(async move {
            let _place = place;
            tokio::pin!(connection);
            tokio::select! {
                _ = connection.as_mut() => {}
                () = async { let _ = ended.wait_for(|ending| *ending).await; } => {
                    connection.as_mut().graceful_shutdown();
                    let _ = connection.await;
                }
            }
        });
    }
    drop(listener);
    let _ = ending.send(true);
    let drained = tokio::time::timeout(limits.stop_grace, drain(&mut connections)).await;
    if drained.is_err() {
        // What is still served is cut with the flag up, so each request's line says so.
        cut.store(true, Ordering::SeqCst);
        connections.abort_all();
        drain(&mut connections).await;
    }
    Ok(())
}

/// Waits for every connection task to end.
async fn drain(connections: &mut JoinSet<()>) {
    while connections.join_next().await.is_some() {}
}
