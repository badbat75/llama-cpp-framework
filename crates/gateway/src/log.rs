//! The gateway's log lines (ARCHITECTURE.md, "The request log"): one JSON object
//! per line, built by serde_json, so a value that carries a newline or a quote is
//! escaped and cannot forge a line. Values are cut to a fixed length, by
//! characters, and a key text found in one is redacted.

use serde_json::{json, Map, Value};

use crate::metrics::Timings;

/// The most characters a route or a user agent keeps in a line.
const VALUE_MAX_CHARS: usize = 256;

/// The length of a key text, `pai_<8 hex>_<64 hex>`.
const KEY_TEXT_LEN: usize = 4 + 8 + 1 + 64;

/// What a key text becomes in a line.
const REDACTED: &str = "pai_<redacted>";

/// `text` with each key text in it redacted, cut to the line's length.
fn value(text: &str) -> String {
    redact(text).chars().take(VALUE_MAX_CHARS).collect()
}

/// `text` with every key text replaced by [`REDACTED`].
pub(crate) fn redact(text: &str) -> String {
    redact_hex(&redact_keys(text))
}

/// `text` with every run of 64 lowercase hex digits replaced by `<redacted>`: a
/// bare secret, a SHA-256 of a key's text among them.
fn redact_hex(text: &str) -> String {
    fn flush(out: &mut String, run: &mut String) {
        if run.len() >= 64 {
            out.push_str("<redacted>");
        } else {
            out.push_str(run);
        }
        run.clear();
    }
    let mut out = String::new();
    let mut run = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ('a'..='f').contains(&ch) {
            run.push(ch);
        } else {
            flush(&mut out, &mut run);
            out.push(ch);
        }
    }
    flush(&mut out, &mut run);
    out
}

/// `text` with each key text in it redacted (`redact` also redacts bare hex runs).
fn redact_keys(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("pai_") {
        out.push_str(&rest[..at]);
        let candidate = &rest[at..];
        match candidate.get(..KEY_TEXT_LEN) {
            Some(key) if pai_core::api_keys::key_id(key).is_some() => {
                out.push_str(REDACTED);
                rest = &candidate[KEY_TEXT_LEN..];
            }
            _ => {
                out.push_str("pai_");
                rest = &candidate[4..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn line(fields: Map<String, Value>) -> String {
    Value::Object(fields).to_string()
}

/// What the line of one request holds. A field the request never reached is `None`
/// and absent from the line.
pub struct Request<'a> {
    pub route: &'a str,
    pub status: Option<u16>,
    pub outcome: &'a str,
    pub ms: u128,
    pub user_agent: Option<&'a str>,
    pub key: Option<&'a str>,
    pub client: Option<&'a str>,
    pub model: Option<&'a str>,
    pub tag: Option<&'a str>,
    pub backend: Option<&'a str>,
    pub retried: Option<bool>,
    pub queued_ms: Option<u128>,
    pub waited_ms: Option<u128>,
    pub stream: Option<bool>,
    pub first_byte_ms: Option<u128>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub config: Option<&'a str>,
    pub engine_version: Option<&'a str>,
    pub settings: Option<&'a str>,
    pub(crate) timings: Option<Timings>,
}

/// The line of one request, written when it ends: its route (the path only), its
/// status, its outcome, its time, and what the request had of the rest. A key's
/// text, a prompt and a reply are never in it.
pub fn request(fields: &Request) -> String {
    let mut out = Map::new();
    out.insert("event".into(), json!("request"));
    out.insert("route".into(), json!(value(fields.route)));
    if let Some(status) = fields.status {
        out.insert("status".into(), json!(status));
    }
    out.insert("outcome".into(), json!(fields.outcome));
    out.insert("ms".into(), json!(fields.ms));
    if let Some(agent) = fields.user_agent {
        out.insert("user_agent".into(), json!(value(agent)));
    }
    if let Some(id) = fields.key {
        out.insert("key".into(), json!(id));
    }
    if let Some(peer) = fields.client {
        out.insert("client".into(), json!(peer));
    }
    if let Some(model) = fields.model {
        out.insert("model".into(), json!(value(model)));
    }
    if let Some(tag) = fields.tag {
        out.insert("tag".into(), json!(value(tag)));
    }
    if let Some(backend) = fields.backend {
        out.insert("backend".into(), json!(value(backend)));
    }
    if let Some(retried) = fields.retried {
        out.insert("retried".into(), json!(retried));
    }
    if let Some(ms) = fields.queued_ms {
        out.insert("queued_ms".into(), json!(ms));
    }
    if let Some(ms) = fields.waited_ms {
        out.insert("waited_ms".into(), json!(ms));
    }
    if let Some(stream) = fields.stream {
        out.insert("stream".into(), json!(stream));
    }
    if let Some(ms) = fields.first_byte_ms {
        out.insert("first_byte_ms".into(), json!(ms));
    }
    if let Some(tokens) = fields.prompt_tokens {
        out.insert("prompt_tokens".into(), json!(tokens));
    }
    if let Some(tokens) = fields.completion_tokens {
        out.insert("completion_tokens".into(), json!(tokens));
    }
    if let Some(config) = fields.config {
        out.insert("config".into(), json!(value(config)));
    }
    if let Some(version) = fields.engine_version {
        out.insert("engine_version".into(), json!(value(version)));
    }
    if let Some(settings) = fields.settings {
        out.insert("settings".into(), json!(value(settings)));
    }
    if let Some(timings) = fields.timings {
        // The engines' own names; a time below 0 is no time.
        let time = |ms: Option<f64>| ms.filter(|ms| ms.is_finite() && *ms >= 0.0);
        for (name, count) in [
            ("prompt_n", timings.prompt_n),
            ("cache_n", timings.cache_n),
            ("predicted_n", timings.predicted_n),
        ] {
            if let Some(count) = count {
                out.insert(name.into(), json!(count));
            }
        }
        for (name, ms) in [
            ("prompt_ms", time(timings.prompt_ms)),
            ("predicted_ms", time(timings.predicted_ms)),
        ] {
            if let Some(ms) = ms {
                out.insert(name.into(), json!(ms));
            }
        }
    }
    line(out)
}

/// The line written once when the listener's connections are all taken.
pub fn connections_full() -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("connections"));
    fields.insert("state".into(), json!("full"));
    line(fields)
}

/// The line of a backend's change of health: `up` or `down`.
pub fn backend(name: &str, up: bool) -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("backend"));
    fields.insert("backend".into(), json!(value(name)));
    fields.insert("state".into(), json!(if up { "up" } else { "down" }));
    line(fields)
}

/// The line of a configuration that is refused or a bind that fails: its text, the
/// same text the caller returns, through the same value rule as the request lines.
pub fn config_error(text: &str) -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("config"));
    fields.insert("error".into(), json!(value(text)));
    line(fields)
}

/// The line of a bind event (BL4): the set going empty or coming back, or a
/// new address the bind could not be opened on. Its text, through the same
/// value rule as the request lines.
pub fn bind(text: &str) -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("bind"));
    fields.insert("text".into(), json!(value(text)));
    line(fields)
}

/// The line of the service ending without a stop: its text.
pub fn exit(text: &str) -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("exit"));
    fields.insert("error".into(), json!(value(text)));
    line(fields)
}

/// The line of a source's answer that is no answer, written when it begins: `no
/// reply` when the call failed, `bad answer` when the answer fails the checks. It
/// carries no answer content.
pub fn source(outcome: &str) -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("source"));
    fields.insert("outcome".into(), json!(outcome));
    line(fields)
}

/// The line of a run of `EngineSync` calls with no good answer, written when it begins.
pub fn engine_sync(outcome: &str) -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("engine-sync"));
    fields.insert("outcome".into(), json!(outcome));
    line(fields)
}

/// The line of the auth mode of the installed answer, written when the mode
/// changes, the first answer included (ARCHITECTURE.md, "No key, no header"):
/// `open` when the node holds no key, `keys` when it does.
pub fn auth_mode(open: bool) -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("auth"));
    fields.insert("mode".into(), json!(if open { "open" } else { "keys" }));
    line(fields)
}
