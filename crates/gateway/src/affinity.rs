//! The conversation's key and the table of sticky backends (ARCHITECTURE.md,
//! "The gateway", "The conversation's key"): a SipHash of the API key's id, the
//! model, the route and the raw bytes that start the conversation, mapped to the
//! backend each conversation last chose. Held in memory only: bounded, idle out
//! after the table's own TTL (GW5c), never logged.

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::{Duration, Instant};

/// The most entries the table keeps.
pub(crate) const MAX_ENTRIES: usize = 4096;

/// How long an entry may go unused before it is gone, in a table built
/// without [`Affinity::with_ttl`] (GW5c: the running service builds its table
/// with the file's `AffinityTtl`).
const IDLE: Duration = Duration::from_secs(3600);

/// The most bytes of a `prompt`, or of a string `input`, the key takes: the
/// value's first KiB.
const VALUE_BYTES: usize = 1024;

/// A conversation's key. Its `Debug` shows no value.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ConversationKey(u64);

impl std::fmt::Debug for ConversationKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let _ = self.0;
        f.write_str("ConversationKey")
    }
}

/// One entry: the backend the conversation last chose, when it last chose one,
/// and how many of its requests are in flight (GW5e).
struct Entry {
    backend: String,
    last_used: Instant,
    held: usize,
}

/// The sticky table. The key's hash state lives with `Shared`, outside the
/// table lock (GW5 review: a body can be long to scan); the table holds one of
/// its own for the tests' entry point `key`.
pub(crate) struct Affinity {
    #[cfg(test)]
    hasher: RandomState,
    entries: HashMap<ConversationKey, Entry>,
    /// The keys in the order they were inserted, for the drop of the oldest.
    order: VecDeque<ConversationKey>,
    /// How long an entry may go unused before it is gone (GW5c): the table's
    /// own TTL, the file's `AffinityTtl` in the running service.
    ttl: Duration,
}

impl Default for Affinity {
    fn default() -> Affinity {
        Affinity::new()
    }
}

impl Affinity {
    /// A table with its own random hash key, for the tests' `key`.
    pub(crate) fn new() -> Affinity {
        Affinity {
            #[cfg(test)]
            hasher: RandomState::new(),
            entries: HashMap::new(),
            order: VecDeque::new(),
            ttl: IDLE,
        }
    }

    /// A table whose entries idle out after `ttl` (GW5c).
    pub(crate) fn with_ttl(ttl: Duration) -> Affinity {
        Affinity {
            ttl,
            ..Affinity::new()
        }
    }

    /// The key of one request under this table's hash key, as [`key_of`] does.
    #[cfg(test)]
    pub(crate) fn key(
        &self,
        api_key_id: &str,
        model: &str,
        route: &str,
        body: &[u8],
    ) -> Option<ConversationKey> {
        key_of(&self.hasher, api_key_id, model, route, body)
    }

    /// The backend the conversation last chose, while its entry is there: the
    /// entry's idle time restarts at `now`; an entry idle past the table's TTL
    /// is gone, key and insertion order entry both (GW5 review: the two must
    /// agree, or a later `set` pushes the key a second time and the stale copy
    /// drops a live entry at the cap).
    pub(crate) fn get(&mut self, key: ConversationKey, now: Instant) -> Option<String> {
        // GW5e: a request in flight holds the entry, however old it is.
        let expired = self.entries.get(&key).is_some_and(|entry| {
            entry.held == 0 && now.duration_since(entry.last_used) >= self.ttl
        });
        if expired {
            self.entries.remove(&key);
            self.order.retain(|held| *held != key);
            return None;
        }
        let entry = self.entries.get_mut(&key)?;
        entry.last_used = now;
        Some(entry.backend.clone())
    }

    /// Records the backend a conversation chose: its idle time starts now. The
    /// cap drops the oldest inserted entry, a held one included: the key stays a
    /// key, a later request starts a new entry (GW5e).
    pub(crate) fn set(&mut self, key: ConversationKey, backend: &str, now: Instant) {
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.backend = backend.to_string();
            entry.last_used = now;
            return;
        }
        self.entries.insert(
            key,
            Entry {
                backend: backend.to_string(),
                last_used: now,
                held: 0,
            },
        );
        self.order.push_back(key);
        while self.entries.len() > MAX_ENTRIES {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    /// Undoes a `set` of `from`: the entry goes back to `before`, or is gone
    /// when there was none; an entry changed since is left as it is.
    pub(crate) fn restore(&mut self, key: ConversationKey, from: &str, before: Option<&str>) {
        let Some(entry) = self.entries.get_mut(&key) else {
            return;
        };
        if entry.backend != from {
            return;
        }
        match before {
            Some(backend) => entry.backend = backend.to_string(),
            None => {
                self.entries.remove(&key);
                self.order.retain(|held| *held != key);
            }
        }
    }

    /// Restarts the idle time of the key's entry at `now`, the moment a response
    /// ends (GW5e); nothing for a key with no entry.
    pub(crate) fn touch(&mut self, key: ConversationKey, now: Instant) {
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = now;
        }
    }

    /// Marks one more request of the conversation in flight (GW5e): `get` never
    /// expires the entry while one is. A key with no entry has no request.
    pub(crate) fn hold(&mut self, key: ConversationKey) {
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.held += 1;
        }
    }

    /// One request of the conversation ended at `now` (GW5e): one fewer in
    /// flight, and the idle time restarts as [`touch`](Self::touch) does.
    pub(crate) fn release(&mut self, key: ConversationKey, now: Instant) {
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.held = entry.held.saturating_sub(1);
        }
        self.touch(key, now);
    }

    /// The entries the table holds now.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The keys the insertion order holds now (a test accessor).
    #[cfg(test)]
    pub(crate) fn order_len(&self) -> usize {
        self.order.len()
    }
}

/// The conversation key of one request under a hasher state of its own
/// ([`RandomState`], per process): `None` when the route names no part of a
/// conversation, or the body holds no first user message. The state lives where
/// it is used without the table lock (`Shared`, GW5 review): the scan of a body
/// runs to `body_bytes` and must not block the requests, the metrics and the
/// probes.
pub(crate) fn key_of(
    hasher_state: &RandomState,
    api_key_id: &str,
    model: &str,
    route: &str,
    body: &[u8],
) -> Option<ConversationKey> {
    let start: &[u8] = match route {
        "/v1/chat/completions" => conversation_start(body)?,
        "/v1/completions" => prompt_head(body)?,
        "/v1/responses" => input_head(body)?,
        _ => return None,
    };
    let mut hasher = hasher_state.build_hasher();
    for part in [
        api_key_id.as_bytes(),
        model.as_bytes(),
        route.as_bytes(),
        start,
    ] {
        hasher.write(part);
        // A separator: no two ways of splitting the fields share their bytes.
        hasher.write(&[0]);
    }
    Some(ConversationKey(hasher.finish()))
}

/// The bytes of the `messages` array from its `[` up to and including its first
/// element whose `role` is `user`: the history only grows, so every turn of a
/// conversation gives the same bytes. The array's own end is never scanned: a
/// body whose later messages are unterminated gives the same bytes (GW5 review).
fn conversation_start(body: &[u8]) -> Option<&[u8]> {
    let (start, _) = object_value(body, 0, body.len(), "messages", false)?;
    if body.get(start) != Some(&b'[') {
        return None;
    }
    let mut i = skip_ws(body, start + 1);
    loop {
        if body.get(i) == Some(&b']') {
            return None;
        }
        let end = value_end(body, i)?;
        if body.get(i) == Some(&b'{') && role_is_user(body, i, end) {
            return Some(&body[start..end]);
        }
        i = skip_ws(body, end);
        if body.get(i) != Some(&b',') {
            return None;
        }
        i = skip_ws(body, i + 1);
    }
}

/// The first KiB of the `prompt` value, its bytes as they are in the body.
fn prompt_head(body: &[u8]) -> Option<&[u8]> {
    let (start, end) = object_value(body, 0, body.len(), "prompt", true)?;
    Some(&body[start..end.min(start + VALUE_BYTES)])
}

/// The `input` of a `/v1/responses` body: a string's first KiB, or the array's
/// bytes up to and including its first element.
fn input_head(body: &[u8]) -> Option<&[u8]> {
    let (start, end) = object_value(body, 0, body.len(), "input", true)?;
    match body.get(start)? {
        b'"' => Some(&body[start..end.min(start + VALUE_BYTES)]),
        b'[' => {
            let first = skip_ws(body, start + 1);
            if body.get(first) == Some(&b']') {
                return None;
            }
            Some(&body[start..value_end(body, first)?])
        }
        _ => None,
    }
}

/// Whether the object spanning `body[from..to]` has `"role": "user"`.
fn role_is_user(body: &[u8], from: usize, to: usize) -> bool {
    object_value(body, from, to, "role", true)
        .is_some_and(|(start, end)| body.get(start..end) == Some(&b"\"user\""[..]))
}

/// The span of the value of the first `name` key of the object spanning
/// `body[from..to]`: its value's first byte and the byte past its end. With
/// `scan` false the matched value is not scanned and the end is its first byte
/// (GW5 review): the `messages` array runs to the end of the body and can be
/// unterminated past the first user message, which `conversation_start` then
/// walks element by element.
pub(crate) fn object_value(
    body: &[u8],
    from: usize,
    to: usize,
    name: &str,
    scan: bool,
) -> Option<(usize, usize)> {
    let mut i = skip_ws(body, from);
    if body.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;
    loop {
        i = skip_ws(body, i);
        if i >= to {
            return None;
        }
        match body[i] {
            b'}' => return None,
            b'"' => {}
            _ => return None,
        }
        let key_end = string_end(body, i)?;
        let key = std::str::from_utf8(body.get(i + 1..key_end - 1)?).ok()?;
        i = skip_ws(body, key_end);
        if body.get(i) != Some(&b':') {
            return None;
        }
        let start = skip_ws(body, i + 1);
        if key == name && !scan {
            return Some((start, start));
        }
        let end = value_end(body, start)?;
        if end > to {
            return None;
        }
        if key == name {
            return Some((start, end));
        }
        i = skip_ws(body, end);
        if body.get(i) != Some(&b',') {
            return None;
        }
        i += 1;
    }
}

/// The index of the first byte at or after `i` that is no JSON whitespace.
fn skip_ws(body: &[u8], mut i: usize) -> usize {
    while matches!(body.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        i += 1;
    }
    i
}

/// The index just past the string that starts at `body[i]` (a quote): the index
/// of its closing quote plus one. `None` when the string does not end.
fn string_end(body: &[u8], i: usize) -> Option<usize> {
    let mut j = i + 1;
    while j < body.len() {
        match body[j] {
            b'"' => return Some(j + 1),
            b'\\' => j += 2,
            _ => j += 1,
        }
    }
    None
}

/// The index just past the JSON value that starts at or after `i`.
fn value_end(body: &[u8], i: usize) -> Option<usize> {
    let i = skip_ws(body, i);
    match body.get(i)? {
        b'"' => string_end(body, i),
        b'{' | b'[' => {
            let close = if body[i] == b'{' { b'}' } else { b']' };
            let mut depth = 0usize;
            let mut j = i;
            while j < body.len() {
                match body[j] {
                    b'"' => {
                        j = string_end(body, j)?;
                        continue;
                    }
                    c if c == body[i] => depth += 1,
                    c if c == close => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            None
        }
        // A number, `true`, `false` or `null`: up to the next separator.
        _ => {
            let mut j = i;
            while j < body.len()
                && !matches!(body[j], b',' | b']' | b'}' | b' ' | b'\t' | b'\r' | b'\n')
            {
                j += 1;
            }
            Some(j)
        }
    }
}
#[cfg(test)]
#[path = "affinity_tests.rs"]
mod tests;
