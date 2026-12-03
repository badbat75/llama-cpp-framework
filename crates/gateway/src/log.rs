//! The gateway's log lines (ARCHITECTURE.md, "The request log"): one JSON object
//! per line, built by serde_json, so a value that carries a newline or a quote is
//! escaped and cannot forge a line. Values are cut to a fixed length, by
//! characters, and a key text found in one is redacted.

use serde_json::{json, Map, Value};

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

/// The line of one request, written when it ends: its route (the path only), its
/// status, its outcome, its time, and the user agent, the key id and the peer when
/// the request had them. A key's text is never in it.
pub fn request(
    route: &str,
    status: Option<u16>,
    outcome: &str,
    ms: u128,
    user_agent: Option<&str>,
    key: Option<&str>,
    client: Option<&str>,
) -> String {
    let mut fields = Map::new();
    fields.insert("event".into(), json!("request"));
    fields.insert("route".into(), json!(value(route)));
    if let Some(status) = status {
        fields.insert("status".into(), json!(status));
    }
    fields.insert("outcome".into(), json!(outcome));
    fields.insert("ms".into(), json!(ms));
    if let Some(agent) = user_agent {
        fields.insert("user_agent".into(), json!(value(agent)));
    }
    if let Some(id) = key {
        fields.insert("key".into(), json!(id));
    }
    if let Some(peer) = client {
        fields.insert("client".into(), json!(peer));
    }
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
