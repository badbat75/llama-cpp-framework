//! A held stream kept alive (ARCHITECTURE.md "Switching engines", "Keeping the
//! client"): the client has its 200, then a comment at once and at each pace
//! until the engine's first byte. From then on the engine's stream passes as it
//! is; any other answer becomes one `data:` event and the end. All of it lives in
//! this body, in no task: a client that leaves drops it, and with it the hold,
//! the place and the backend's connection.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONNECTION, CONTENT_TYPE};
use axum::http::{HeaderValue, Response, StatusCode};
use hyper::body::{Body as HttpBody, Bytes, Frame};
use pai_core::strings::t;
use serde_json::Value;
use tokio::time::{Instant, Sleep};

use crate::router::error_body;

/// An SSE comment: a line a client reads past.
const COMMENT: &str = ": waiting\n\n";

/// The most bytes of an answer that is no stream that an event carries on.
const ERROR_BYTES: usize = 1024 * 1024;

type Answering = Pin<Box<dyn Future<Output = Response<Body>> + Send>>;

/// The 200 of a request still held, and its body that waits for `answering`.
pub(crate) fn keep(
    answering: impl Future<Output = Response<Body>> + Send + 'static,
    every: Duration,
) -> Response<Body> {
    let body = Kept {
        next: Next::Answering(Box::pin(answering)),
        comment: Box::pin(tokio::time::sleep(Duration::ZERO)),
        every,
    };
    let mut response = Response::new(Body::new(body));
    *response.status_mut() = StatusCode::OK;
    for (name, value) in [
        (CONTENT_TYPE, "text/event-stream"),
        (CACHE_CONTROL, "no-store"),
        (CONNECTION, "close"),
    ] {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

/// What the body is at.
enum Next {
    /// No answer head yet.
    Answering(Answering),
    /// The engine's stream; `begun` once a byte of it has passed.
    Stream {
        body: Body,
        begun: bool,
    },
    /// An answer that is no 200 stream, being read; `over` past the bound.
    Other {
        body: Body,
        read: Vec<u8>,
        over: bool,
    },
    Done,
}

impl Next {
    fn of(answer: Response<Body>) -> Next {
        let stream = answer.status() == StatusCode::OK
            && answer
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|text| text.starts_with("text/event-stream"));
        let body = answer.into_body();
        if stream {
            Next::Stream { body, begun: false }
        } else {
            Next::Other {
                body,
                read: Vec::new(),
                over: false,
            }
        }
    }
}

struct Kept {
    next: Next,
    /// Due when the next comment is.
    comment: Pin<Box<Sleep>>,
    every: Duration,
}

impl HttpBody for Kept {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        let this = &mut *self;
        loop {
            match &mut this.next {
                Next::Answering(answering) => {
                    if let Poll::Ready(answer) = answering.as_mut().poll(cx) {
                        this.next = Next::of(answer);
                        continue;
                    }
                }
                Next::Stream { body, begun } => match Pin::new(body).poll_frame(cx) {
                    Poll::Ready(Some(Ok(frame))) => {
                        *begun |= frame.data_ref().is_some_and(|data| !data.is_empty());
                        return Poll::Ready(Some(Ok(frame)));
                    }
                    // Lost before its first byte: it can still be told.
                    Poll::Ready(Some(Err(_))) if !*begun => {
                        this.next = Next::Done;
                        return event(failed());
                    }
                    Poll::Ready(Some(Err(error))) => return Poll::Ready(Some(Err(error))),
                    Poll::Ready(None) => {
                        this.next = Next::Done;
                        continue;
                    }
                    Poll::Pending if *begun => return Poll::Pending,
                    Poll::Pending => {}
                },
                // Read to its end, past the bound too: the request's line ends
                // with the answer.
                Next::Other { body, read, over } => match Pin::new(body).poll_frame(cx) {
                    Poll::Ready(Some(Ok(frame))) => {
                        if let Some(data) = frame.data_ref() {
                            *over |= read.len() + data.len() > ERROR_BYTES;
                            if !*over {
                                read.extend_from_slice(data);
                            }
                        }
                        continue;
                    }
                    Poll::Ready(end) => {
                        let told = match end {
                            None if !*over => error_of(read),
                            _ => None,
                        };
                        this.next = Next::Done;
                        return event(told.unwrap_or_else(failed));
                    }
                    Poll::Pending => {}
                },
                Next::Done => return Poll::Ready(None),
            }
            // Nothing of the engine's yet.
            if this.comment.as_mut().poll(cx).is_pending() {
                return Poll::Pending;
            }
            this.comment.as_mut().reset(Instant::now() + this.every);
            let comment = Bytes::from_static(COMMENT.as_bytes());
            return Poll::Ready(Some(Ok(Frame::data(comment))));
        }
    }

    fn is_end_stream(&self) -> bool {
        matches!(self.next, Next::Done)
    }
}

/// `text` when it is JSON with an `error`, on one line: in JSON a line break is
/// only ever space between tokens.
fn error_of(text: &[u8]) -> Option<String> {
    serde_json::from_slice::<Value>(text).ok()?.get("error")?;
    Some(String::from_utf8_lossy(text).replace(['\r', '\n'], " "))
}

fn failed() -> String {
    let message = t("gateway-upstream-failed");
    error_body("server_error", "upstream_failed", message).to_string()
}

fn event(data: String) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
    let event = Bytes::from(format!("data: {data}\n\n"));
    Poll::Ready(Some(Ok(Frame::data(event))))
}
