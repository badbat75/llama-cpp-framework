//! The relay (ARCHITECTURE.md, "The relay"): the body read whole under its bounds,
//! the model named in it, the backend chosen, one retry before any byte reached the
//! client, and the answer streamed back as it arrives. The body goes up byte for
//! byte (but for a `model` that asks for a tag); only the headers the design lists go either way.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use axum::http::header::{
    ACCEPT, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, RETRY_AFTER, TRANSFER_ENCODING,
};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper::body::{Body as HttpBody, Bytes, Frame, SizeHint};
use pai_core::strings::t;
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::{Instant, Sleep};

use crate::affinity::{self, ConversationKey};
use crate::balance::{Choice, Slot, Tagged};
use crate::client::{self, Reply};
use crate::comments;
use crate::hold::{self, Held};
use crate::line::RequestLine;
use crate::metrics::{Timings, Usage};
use crate::probe::Outcome;
use crate::router::{refusal, LOOP_HEADER};
use crate::state::Served;
use crate::traffic::Phase;
use crate::Shared;

/// The most bytes of an answer kept to read its token counts from.
const SNIFF_BYTES: usize = 1024 * 1024;

/// The routes whose held stream is kept alive with comments (GW7b1).
const KEPT_ROUTES: &[&str] = &["/v1/chat/completions", "/v1/completions", "/v1/responses"];

/// A `model` that starts with this asks for a tag, not a name.
const TAG_PREFIX: &str = "tag:";

/// What the relay reads of a request's body: the model it names and whether it
/// asks for a stream.
struct Head {
    model: String,
    stream: bool,
}

/// The value of `stream`: true only for the JSON `true`; any other value is read
/// past without being kept.
struct Flag(bool);

impl<'de> Deserialize<'de> for Flag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Flag, D::Error> {
        struct FlagVisitor;
        impl<'de> Visitor<'de> for FlagVisitor {
            type Value = Flag;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("any JSON value")
            }

            fn visit_bool<E>(self, value: bool) -> Result<Flag, E> {
                Ok(Flag(value))
            }

            fn visit_i64<E>(self, _: i64) -> Result<Flag, E> {
                Ok(Flag(false))
            }

            fn visit_u64<E>(self, _: u64) -> Result<Flag, E> {
                Ok(Flag(false))
            }

            fn visit_f64<E>(self, _: f64) -> Result<Flag, E> {
                Ok(Flag(false))
            }

            fn visit_str<E>(self, _: &str) -> Result<Flag, E> {
                Ok(Flag(false))
            }

            fn visit_unit<E>(self) -> Result<Flag, E> {
                Ok(Flag(false))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Flag, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Flag(false))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Flag, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Flag(false))
            }
        }
        deserializer.deserialize_any(FlagVisitor)
    }
}

impl<'de> Deserialize<'de> for Head {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Head, D::Error> {
        struct HeadVisitor;
        impl<'de> Visitor<'de> for HeadVisitor {
            type Value = Head;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object with a string model")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Head, A::Error> {
                let mut model: Option<String> = None;
                let mut stream = false;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "model" if model.is_some() => {
                            return Err(serde::de::Error::duplicate_field("model"))
                        }
                        "model" => model = Some(map.next_value()?),
                        "stream" => stream = map.next_value::<Flag>()?.0,
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                let model = model.ok_or_else(|| serde::de::Error::missing_field("model"))?;
                Ok(Head { model, stream })
            }
        }
        deserializer.deserialize_map(HeadVisitor)
    }
}

/// Why a request's body did not read.
enum ReadError {
    TooLarge,
    Failed,
}

/// The body read into one growing buffer, up to `limit` bytes, reserved from the
/// exact size the client declared (never more than the limit).
async fn read_body(mut body: Body, limit: usize) -> Result<Bytes, ReadError> {
    let declared = body.size_hint().exact().unwrap_or(0);
    let mut bytes: Vec<u8> =
        Vec::with_capacity(usize::try_from(declared).map_or(limit, |n| n.min(limit)));
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| ReadError::Failed)?;
        if let Some(data) = frame.data_ref() {
            if bytes.len() + data.len() > limit {
                return Err(ReadError::TooLarge);
            }
            bytes.extend_from_slice(data);
        }
    }
    Ok(Bytes::from(bytes.into_boxed_slice()))
}

/// Why no answer came from a backend.
enum Refused {
    NotListed,
    NoneUp,
    /// Only an engine that is not serving could answer.
    Hold,
    /// No connection gave an answer.
    Failed,
    Timeout,
}

/// Reads and relays one request that passed the checks before the body: answers
/// with the backend's answer, or with the design's refusal.
pub(crate) async fn forward(
    shared: &Arc<Shared>,
    mut line: RequestLine,
    permit: OwnedSemaphorePermit,
    parts: &Parts,
    body: Body,
) -> Response<Body> {
    let limits = shared.limits;
    let read = tokio::time::timeout(limits.body_time, read_body(body, limits.body_bytes)).await;
    let bytes = match read {
        Err(_) => {
            return line.send(refusal(
                StatusCode::REQUEST_TIMEOUT,
                "invalid_request_error",
                "request_timeout",
                t("gateway-request-timeout"),
            ))
        }
        Ok(Err(ReadError::TooLarge)) => {
            return line.send(refusal(
                StatusCode::PAYLOAD_TOO_LARGE,
                "invalid_request_error",
                "request_too_large",
                t("gateway-request-too-large"),
            ))
        }
        Ok(Err(ReadError::Failed)) => {
            // The client's body ended with its connection: nobody reads this answer.
            line.outcome = Some("client-closed");
            return invalid_body();
        }
        Ok(Ok(bytes)) => bytes,
    };
    let mut bytes = bytes;
    let Ok(mut head) = serde_json::from_slice::<Head>(&bytes) else {
        return line.send(invalid_body());
    };
    line.stream = Some(head.stream);
    line.model = Some(head.model.clone());
    // GW9c (ARCHITECTURE.md, "Tags on model profiles", (6)): a tag is turned into
    // one served name here, once, and from here on the request is for that name.
    if let Some(tag) = head.model.strip_prefix(TAG_PREFIX) {
        // The name is written over the value of a `model` key as the body spells
        // it: an escaped key is not found.
        let span = affinity::object_value(&bytes, 0, bytes.len(), "model", true);
        let Some((start, end)) = span else {
            return line.send(invalid_body());
        };
        let name = match shared.resolve(tag) {
            Tagged::Name(name) => name,
            Tagged::NoneUp => return respond(line, Err(Refused::NoneUp), None, limits.first_byte),
            Tagged::NotListed => {
                return respond(line, Err(Refused::NotListed), None, limits.first_byte)
            }
        };
        let value = Value::from(name.as_str()).to_string();
        bytes = [&bytes[..start], value.as_bytes(), &bytes[end..]]
            .concat()
            .into();
        line.tag = Some(tag.to_string());
        line.model = Some(name.clone());
        head.model = name;
    }
    // GW5 (ARCHITECTURE.md, "The conversation's key"): the conversation the body
    // starts, keyed on the API key's id (blank when the node holds no key); the
    // key itself never reaches the log.
    let conversation = shared.conversation_key(
        line.key.as_deref().unwrap_or(""),
        &head.model,
        parts.uri.path(),
        &bytes,
    );
    let connected = connect(
        shared,
        &mut line,
        &head.model,
        parts,
        &bytes,
        conversation,
        &mut None,
    )
    .await;
    // A tag never holds: an engine closed since it was resolved is one not up.
    let connected = match connected {
        Err(Refused::Hold) if line.tag.is_some() => Err(Refused::NoneUp),
        other => other,
    };
    if !matches!(connected, Err(Refused::Hold)) {
        return respond(line, connected, Some(permit), limits.first_byte);
    }
    let kept = head.stream && KEPT_ROUTES.contains(&parts.uri.path());
    let (waiting, started) = (line.waiting.clone(), Instant::from_std(line.started));
    let mut answered = Box::pin(held_answer(
        shared.clone(),
        line,
        parts.clone(),
        head.model,
        bytes,
        conversation,
        Some(permit),
    ));
    if kept {
        // The answer first: its first poll is what tells that the request is held.
        tokio::select! {
            biased;
            response = &mut answered => return response,
            () = tokio::time::sleep_until(started + limits.stream_after) => {}
        }
        // Let go by now, it is relayed like any other, however long the engine takes.
        if waiting.held.load(Ordering::SeqCst) {
            waiting.kept.store(true, Ordering::SeqCst);
            return comments::keep(answered, limits.comment_every);
        }
    }
    answered.await
}

/// The answer to a request only an engine that is not serving could give at its
/// arrival: held, then relayed or refused. It owns all it needs, so that it can
/// go on inside the body of an answer already begun.
async fn held_answer(
    shared: Arc<Shared>,
    mut line: RequestLine,
    parts: Parts,
    model: String,
    bytes: Bytes,
    conversation: Option<ConversationKey>,
    mut place: Option<OwnedSemaphorePermit>,
) -> Response<Body> {
    let mut held = None;
    let connected = loop {
        if let Some(refused) = hold::wait(&shared, &mut line, &model, &mut place, &mut held).await {
            return line.send(refused);
        }
        let connected = connect(
            &shared,
            &mut line,
            &model,
            &parts,
            &bytes,
            conversation,
            &mut held,
        )
        .await;
        if !matches!(connected, Err(Refused::Hold)) {
            break connected;
        }
    };
    respond(line, connected, place, shared.limits.first_byte)
}

/// The client's answer to what `connect` gave.
fn respond(
    mut line: RequestLine,
    connected: Result<(Reply, Slot), Refused>,
    place: Option<OwnedSemaphorePermit>,
    first_byte: Duration,
) -> Response<Body> {
    match connected {
        // A backend is chosen only with a place: the first one, or `wait`'s.
        Ok((reply, slot)) => match place {
            Some(permit) => answer(line, reply, slot, permit, first_byte),
            None => upstream_failed(line),
        },
        // `connect` answered `Hold` above.
        Err(Refused::Hold) => upstream_failed(line),
        Err(Refused::NotListed) => line.send(refusal(
            StatusCode::NOT_FOUND,
            "not_found_error",
            "model_not_found",
            t("gateway-model-not-found"),
        )),
        Err(Refused::NoneUp) => line.send(refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable_error",
            "model_unavailable",
            t("gateway-model-unavailable"),
        )),
        Err(Refused::Failed) => upstream_failed(line),
        Err(Refused::Timeout) => {
            line.outcome = Some("upstream-error");
            line.send(refusal(
                StatusCode::GATEWAY_TIMEOUT,
                "server_error",
                "upstream_timeout",
                t("gateway-upstream-timeout"),
            ))
        }
    }
}

/// The backend's answer head, with the slot that counts it, after at most one
/// failover (before any byte reached the client): on a failed connect, a
/// connection lost before the head, or a 502 or 503 answer. The first try's 502 or
/// 503 is kept (its slot released) and is the answer whenever the second try gives
/// none of its own; a second 502 or 503 is relayed as it is. A timeout of the first
/// try is not retried.
async fn connect(
    shared: &Arc<Shared>,
    line: &mut RequestLine,
    model: &str,
    parts: &Parts,
    body: &Bytes,
    conversation: Option<ConversationKey>,
    hold: &mut Option<Held>,
) -> Result<(Reply, Slot), Refused> {
    let limits = shared.limits;
    let mut tried: Vec<String> = Vec::new();
    let mut profile: Option<String> = None;
    let mut held: Option<(Reply, String, Served)> = None;
    loop {
        let chosen = match shared.choose(model, &tried, profile.as_deref(), conversation) {
            Choice::Chosen(chosen) => chosen,
            Choice::Hold if tried.is_empty() => return Err(Refused::Hold),
            Choice::NotListed if tried.is_empty() => return Err(Refused::NotListed),
            Choice::NoneUp if tried.is_empty() => return Err(Refused::NoneUp),
            _ => return give_up(shared, line, held),
        };
        // It has a place and a backend: held no longer.
        *hold = None;
        line.end_wait();
        line.backend = Some(chosen.name.clone());
        line.served = (*chosen.served).clone();
        line.retried = Some(!tried.is_empty());
        let request = upstream_request(parts, body).ok_or(Refused::Failed)?;
        line.flow
            .sent(unanswered(line.stream), Some(model), &chosen.name);
        let opened = tokio::time::timeout(
            limits.first_byte,
            client::open(chosen.address, request, limits.connect, limits.keepalive),
        )
        .await;
        let second = !tried.is_empty();
        // A retry with no usable answer leaves the conversation's entry as it was.
        let failed = match &opened {
            Ok(Ok(reply)) => reply.status < 200 || framing_conflict(reply),
            _ => true,
        };
        if let Some(restamp) = chosen.restamped.filter(|_| failed) {
            shared
                .lock()
                .affinity
                .restore(restamp.key, &chosen.name, restamp.before.as_deref());
        }
        match opened {
            Err(_) if held.is_some() => return give_up(shared, line, held),
            Err(_) => return Err(Refused::Timeout),
            Ok(Ok(reply)) if reply.status < 200 || framing_conflict(&reply) => {
                if second {
                    return give_up(shared, line, held);
                }
                return Err(Refused::Failed);
            }
            Ok(Ok(reply)) if second || !matches!(reply.status, 502 | 503) => {
                return Ok((reply, chosen.slot))
            }
            Ok(Ok(reply)) => held = Some((reply, chosen.name.clone(), *chosen.served)),
            Ok(Err(error)) => {
                if error == client::Error::ConnectRefused {
                    // The backend is down at once, as a refused probe says.
                    shared.finish_probe(
                        &chosen.name,
                        chosen.address,
                        chosen.generation,
                        Outcome::Refused,
                    );
                }
                if second {
                    return give_up(shared, line, held);
                }
            }
        }
        tried.push(chosen.name);
        profile = Some(chosen.profile);
    }
}

/// The first try's 502 or 503 answer, if it had one, counted in flight again; else
/// nothing came back.
fn give_up(
    shared: &Arc<Shared>,
    line: &mut RequestLine,
    held: Option<(Reply, String, Served)>,
) -> Result<(Reply, Slot), Refused> {
    let (reply, name, served) = held.ok_or(Refused::Failed)?;
    let slot = shared.occupy(&name);
    line.flow
        .to(unanswered(line.stream), line.model.as_deref(), Some(&name));
    line.backend = Some(name);
    line.served = served;
    line.retried = Some(true);
    Ok((reply, slot))
}

/// The traffic's phase of a request sent and not yet answered.
fn unanswered(stream: Option<bool>) -> Phase {
    if stream == Some(true) {
        Phase::Reading
    } else {
        Phase::Working
    }
}

/// An answer that carries both a length and a transfer encoding: its end cannot be
/// told (RFC 9112, 6.3), so it is no answer.
fn framing_conflict(reply: &Reply) -> bool {
    reply.headers.contains_key(CONTENT_LENGTH) && reply.headers.contains_key(TRANSFER_ENCODING)
}

fn invalid_body() -> Response<Body> {
    refusal(
        StatusCode::BAD_REQUEST,
        "invalid_request_error",
        "invalid_body",
        t("gateway-invalid-body"),
    )
}

/// The 502 for a request no backend answered: nothing was sent to the client.
fn upstream_failed(mut line: RequestLine) -> Response<Body> {
    line.outcome = Some("upstream-error");
    line.send(refusal(
        StatusCode::BAD_GATEWAY,
        "server_error",
        "upstream_failed",
        t("gateway-upstream-failed"),
    ))
}

/// The request a backend gets: the same body, and of the client's headers only
/// `Content-Type` and `Accept`, with the loop guard. `client::open` sets `Host` to
/// the backend's address and hyper sets the length.
fn upstream_request(parts: &Parts, body: &Bytes) -> Option<Request<Full<Bytes>>> {
    let mut request = Request::post(parts.uri.path())
        .header(LOOP_HEADER, "1")
        .body(Full::new(body.clone()))
        .ok()?;
    for name in [CONTENT_TYPE, ACCEPT] {
        if let Some(value) = parts.headers.get(&name) {
            request.headers_mut().insert(name, value.clone());
        }
    }
    Some(request)
}

/// The client's answer: the backend's status, `Content-Type` and `Retry-After`,
/// `Cache-Control: no-store`, and the body as it arrives, each frame due within
/// `idle` of the last.
fn answer(
    mut line: RequestLine,
    reply: Reply,
    slot: Slot,
    permit: OwnedSemaphorePermit,
    idle: Duration,
) -> Response<Body> {
    let Ok(status) = StatusCode::from_u16(reply.status) else {
        return upstream_failed(line);
    };
    line.status = Some(reply.status);
    if reply.status >= 500 {
        line.outcome = Some("upstream-error");
    }
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    for name in [CONTENT_TYPE, RETRY_AFTER] {
        if let Some(value) = reply.headers.get(&name) {
            response.headers_mut().insert(name, value.clone());
        }
    }
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let events = reply
        .headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|text| text.starts_with("text/event-stream"));
    // A client that has its 200 was promised a stream (GW7b1).
    if reply.status == 200 && !events && line.waiting.kept.load(Ordering::SeqCst) {
        line.outcome = Some("upstream-error");
    }
    *response.body_mut() = Body::new(Relayed {
        reply,
        line,
        ended: false,
        idle: Box::pin(tokio::time::sleep(idle)),
        bound: idle,
        sniff: Sniff::new(events),
        _slot: slot,
        _permit: permit,
    });
    response
}

/// The answer's body: the backend's, frame by frame. It owns what the request
/// holds (the connection, the place, the slot, the log line), so each is released
/// when the body ends or is dropped.
struct Relayed {
    reply: Reply,
    line: RequestLine,
    /// The backend's body ended: a body with no length never says so by itself.
    ended: bool,
    /// Runs out when no frame has come for `bound`.
    idle: Pin<Box<Sleep>>,
    bound: Duration,
    sniff: Sniff,
    _slot: Slot,
    _permit: OwnedSemaphorePermit,
}

impl HttpBody for Relayed {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, std::io::Error>>> {
        let this = &mut *self;
        match Pin::new(&mut this.reply.body).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                this.idle.as_mut().reset(Instant::now() + this.bound);
                if let Some(data) = frame.data_ref() {
                    this.sniff.push(data);
                    if this.line.first_byte_ms.is_none() && this.sniff.content {
                        this.line.first_byte_ms = Some(this.line.started.elapsed().as_millis());
                        this.line.flow.answering();
                    }
                }
                Poll::Ready(Some(Ok(frame)))
            }
            Poll::Ready(Some(Err(error))) => {
                this.line.outcome = Some("upstream-error");
                Poll::Ready(Some(Err(std::io::Error::other(error))))
            }
            Poll::Ready(None) => {
                this.ended = true;
                Poll::Ready(None)
            }
            Poll::Pending => {
                if this.idle.as_mut().poll(cx).is_ready() {
                    this.line.outcome = Some("upstream-error");
                    let timed_out = std::io::ErrorKind::TimedOut;
                    return Poll::Ready(Some(Err(timed_out.into())));
                }
                Poll::Pending
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.reply.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.reply.body.size_hint()
    }
}

impl Drop for Relayed {
    /// A body that reached its end finishes the line with the tokens it carried;
    /// one dropped before is a client that left (or a stop).
    fn drop(&mut self) {
        if self.ended || self.reply.body.is_end_stream() {
            self.line.finished = true;
            let (counts, timings, usage) = self.sniff.answer();
            self.line.prompt_tokens = counts.prompt;
            self.line.completion_tokens = counts.completion;
            self.line.timings = timings;
            self.line.usage = usage;
        }
    }
}

/// The token counts an answer names: each is known on its own.
#[derive(Default, Clone, Copy)]
struct Counts {
    prompt: Option<u64>,
    completion: Option<u64>,
}

impl Counts {
    /// Takes the counts `newer` names over the ones held.
    fn take(&mut self, newer: Counts) {
        self.prompt = newer.prompt.or(self.prompt);
        self.completion = newer.completion.or(self.completion);
    }
}

/// What one answer names: the log's token counts, and the metric facts of its
/// `timings` and `usage` (ARCHITECTURE.md, "Metrics").
#[derive(Default)]
struct Facts {
    counts: Counts,
    timings: Option<Timings>,
    usage: Usage,
}

impl Facts {
    /// Takes the facts `newer` names over the ones held, each on its own: a
    /// stream's last event that carries one wins.
    fn take(&mut self, newer: Facts) {
        self.counts.take(newer.counts);
        self.timings = newer.timings.or(self.timings);
        self.usage.prompt = newer.usage.prompt.or(self.usage.prompt);
        self.usage.completion = newer.usage.completion.or(self.usage.completion);
        self.usage.cached = newer.usage.cached.or(self.usage.cached);
    }
}

/// What is kept of an answer to read its token counts and to tell its first byte:
/// the whole of a JSON answer (up to a bound), the events of a stream one line at a
/// time.
struct Sniff {
    events: bool,
    /// A JSON answer so far, or the stream's line in progress.
    kept: Vec<u8>,
    /// The JSON answer passed its bound, or the stream's line is being skipped.
    over: bool,
    facts: Facts,
    /// A byte that is not part of an SSE comment has come.
    content: bool,
    /// The next byte starts a line, or the line in progress is a comment.
    at_start: bool,
    in_comment: bool,
}

impl Sniff {
    fn new(events: bool) -> Sniff {
        Sniff {
            events,
            kept: Vec::new(),
            over: false,
            facts: Facts::default(),
            content: false,
            at_start: true,
            in_comment: false,
        }
    }

    fn push(&mut self, data: &[u8]) {
        if !self.events {
            self.content |= !data.is_empty();
            if !self.over {
                self.kept.extend_from_slice(data);
                if self.kept.len() > SNIFF_BYTES {
                    self.over = true;
                    self.kept = Vec::new();
                }
            }
            return;
        }
        for &byte in data {
            if byte == b'\n' {
                self.end_line();
                continue;
            }
            if self.at_start {
                self.at_start = false;
                self.in_comment = byte == b':';
            }
            if !self.in_comment && byte != b'\r' {
                self.content = true;
            }
            if self.over {
                continue;
            }
            if self.kept.len() >= SNIFF_BYTES {
                self.over = true;
                self.kept = Vec::new();
            } else {
                self.kept.push(byte);
            }
        }
    }

    /// A stream's line is complete: an event that may hold counts is read.
    fn end_line(&mut self) {
        let line = std::mem::take(&mut self.kept);
        if !self.over {
            if let Some(data) = line.strip_prefix(b"data:") {
                let holds = |word: &[u8]| data.windows(word.len()).any(|w| w == word);
                if holds(b"usage") || holds(b"timings") {
                    self.facts.take(facts_of(data));
                }
            }
        }
        self.over = false;
        self.at_start = true;
        self.in_comment = false;
    }

    /// What the answer named: the log's token counts, and the metric facts of its
    /// `timings` and `usage`.
    fn answer(&self) -> (Counts, Option<Timings>, Usage) {
        if self.events {
            (self.facts.counts, self.facts.timings, self.facts.usage)
        } else if self.over {
            (Counts::default(), None, Usage::default())
        } else {
            let facts = facts_of(&self.kept);
            (facts.counts, facts.timings, facts.usage)
        }
    }
}

/// The token counts and the metric facts of one JSON value: its `usage` (or the
/// `usage` of its `response`, in the events of `/v1/responses`), in either
/// spelling, and llama-server's `timings` (ARCHITECTURE.md, "Metrics", the
/// v1.1.0 fields).
fn facts_of(json: &[u8]) -> Facts {
    let Ok(value) = serde_json::from_slice::<Value>(json) else {
        return Facts::default();
    };
    // Token counts read only as JSON integers: a count written otherwise
    // (`5.0`, `-3`, `1e30`) is absent, from the log as from the counters
    // (ARCHITECTURE.md, "Metrics").
    let number =
        |object: &Value, keys: &[&str]| keys.iter().find_map(|key| object.get(*key)?.as_u64());
    let mut facts = Facts::default();
    let usage = [
        value.get("usage"),
        value.get("response").and_then(|r| r.get("usage")),
    ]
    .into_iter()
    .flatten()
    .find(|usage| usage.is_object());
    if let Some(usage) = usage {
        facts.usage.prompt = number(usage, &["prompt_tokens", "input_tokens"]);
        facts.usage.completion = number(usage, &["completion_tokens", "output_tokens"]);
        facts.usage.cached = [
            usage.get("prompt_tokens_details"),
            usage.get("input_tokens_details"),
        ]
        .into_iter()
        .flatten()
        .find_map(|details| number(details, &["cached_tokens"]));
    }
    if let Some(timings) = value.get("timings").filter(|timings| timings.is_object()) {
        let timings = Timings {
            prompt_n: number(timings, &["prompt_n"]),
            prompt_ms: timings.get("prompt_ms").and_then(Value::as_f64),
            cache_n: number(timings, &["cache_n"]),
            predicted_n: number(timings, &["predicted_n"]),
            predicted_ms: timings.get("predicted_ms").and_then(Value::as_f64),
            draft_n: number(timings, &["draft_n"]),
            draft_n_accepted: number(timings, &["draft_n_accepted"]),
        };
        // A `timings` object from which no field was read is no timings: the
        // answer's `usage` feeds the untimed pair instead.
        if !timings.is_empty() {
            facts.timings = Some(timings);
        }
    }
    // The log's counts, as they were: the usage wins, the timings the fallback
    // (the prompt's own, cache included; checked, an overflowing answer keeps
    // what it has).
    facts.counts.prompt = facts.usage.prompt.or_else(|| {
        let timings = facts.timings.as_ref()?;
        timings.prompt_n?.checked_add(timings.cache_n.unwrap_or(0))
    });
    facts.counts.completion = facts
        .usage
        .completion
        .or_else(|| facts.timings.as_ref().and_then(|t| t.predicted_n));
    facts
}
