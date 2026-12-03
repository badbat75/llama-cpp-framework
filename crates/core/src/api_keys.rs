//! The gateway's API keys (ARCHITECTURE.md, "The gateway (R11", "Authentication:
//! API keys"): the key's shape, its SHA-256 hash, the constant-time comparison
//! of a hash, and the `gateway-keys.ini` record the manager keeps (its
//! `CreateApiKey`, `ListApiKeys`, `DeleteApiKey` verbs write it). Pure: no file,
//! no randomness (the caller draws the 32 secret bytes), no network.

use crate::ids;
use crate::ini;
use crate::profile_ids::{self, Kind};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fmt;

#[cfg(test)]
#[path = "api_keys_tests.rs"]
mod tests;

/// The most keys the record holds (ARCHITECTURE.md: "At most 64 keys").
pub const MAX_KEYS: usize = 64;

/// The field name an error gives for a section (its id, or its place in the file).
const SECTION: &str = "section";

/// The field name an error gives for a key outside the record's four.
const KEY: &str = "key";

/// A key as it is handed out once: its text is `pai_<id>_<secret>`. Its secret
/// never leaves through `Debug` or `Display`.
#[derive(Clone)]
pub struct Key {
    id: String,
    text: String,
}

impl Key {
    /// The whole key text: the one value the caller sends to its client.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key {{ id: {:?} }}", self.id)
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pai_{}_<redacted>", self.id)
    }
}

/// The key of record `id` with the 32 secret bytes `secret`, as lowercase hex
/// after `pai_<id>_`.
pub fn generate(id: &str, secret: &[u8; 32]) -> Key {
    let hex: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
    Key {
        id: id.to_string(),
        text: format!("pai_{id}_{hex}"),
    }
}

/// The key a text is, when the text is a well-formed key: how a client reads the
/// key text a create answers. `None` for any other text, which is never echoed.
pub fn parse(text: &str) -> Option<Key> {
    let id = key_id(text)?;
    Some(Key {
        id: id.to_string(),
        text: text.to_string(),
    })
}

/// The id of a well-formed key text (`pai_<8 lowercase hex>_<64 lowercase hex>`),
/// `None` for any other text.
pub fn key_id(key: &str) -> Option<&str> {
    let (id, secret) = key.strip_prefix("pai_")?.split_once('_')?;
    (ids::is_generated_id(id) && is_lower_hex(secret, 64)).then_some(id)
}

/// The SHA-256 of a key text, as 64 lowercase hex digits: the only form a key
/// takes in the record.
pub fn hash(key: &str) -> String {
    Sha256::digest(key.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether `key` is the key `record_hash` was made from: its hash, compared by
/// [`eq_digest`]. A malformed key or a malformed hash verifies nobody.
pub fn verify(key: &str, record_hash: &str) -> bool {
    key_id(key).is_some()
        && is_lower_hex(record_hash, 64)
        && eq_digest(hash(key).as_bytes(), record_hash.as_bytes())
}

/// Compares two byte strings over every byte, without an early exit at the
/// first difference: `false` for different lengths too.
pub fn eq_digest(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let difference = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(difference) == 0
}

/// One key's record: a `[<id>]` section of `gateway-keys.ini`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRecord {
    pub id: String,
    pub name: String,
    pub sha256: String,
    pub created: i64,
    pub created_by: String,
}

/// A record that fails a rule. It names the field, never the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordError {
    pub field: &'static str,
}

/// Parses the text of `gateway-keys.ini`: one record per section. Empty text is no
/// keys. A section that is malformed, a repeated section or key, or more than
/// [`MAX_KEYS`] sections is an error, never skipped.
pub fn parse_records(text: &str) -> Result<Vec<KeyRecord>, RecordError> {
    let sections = ini::strict_sections(text).map_err(|_| RecordError { field: SECTION })?;
    let records = sections
        .iter()
        .map(|(id, keys)| record_of(id, keys))
        .collect::<Result<Vec<_>, _>>()?;
    check_all(&records)?;
    Ok(records)
}

/// Renders the records as `gateway-keys.ini` text, refusing one that fails a rule
/// or more than [`MAX_KEYS`] records.
pub fn render_records(records: &[KeyRecord]) -> Result<String, RecordError> {
    check_all(records)?;
    let mut text = String::new();
    for record in records {
        text.push_str(&format!(
            "[{}]\nName = {}\nSha256 = {}\nCreated = {}\nCreatedBy = {}\n\n",
            record.id, record.name, record.sha256, record.created, record.created_by
        ));
    }
    Ok(text)
}

/// The four keys of a record section, each given once.
const RECORD_KEYS: [&str; 4] = ["Name", "Sha256", "Created", "CreatedBy"];

/// The record of section `id` with the key lines `keys`: each of the four keys
/// present, no other key, `Created` read as whole seconds.
fn record_of(id: &str, keys: &[(String, String)]) -> Result<KeyRecord, RecordError> {
    if keys
        .iter()
        .any(|(key, _)| !RECORD_KEYS.contains(&key.as_str()))
    {
        return Err(RecordError { field: KEY });
    }
    Ok(KeyRecord {
        id: id.to_string(),
        name: value(keys, "Name")?.to_string(),
        sha256: value(keys, "Sha256")?.to_string(),
        created: parse_created(value(keys, "Created")?)?,
        created_by: value(keys, "CreatedBy")?.to_string(),
    })
}

/// The value of `key` in `keys`, which the strict reader has already kept to one.
fn value<'a>(keys: &'a [(String, String)], key: &'static str) -> Result<&'a str, RecordError> {
    keys.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
        .ok_or(RecordError { field: key })
}

/// `Created` as unix seconds: digits only, so no sign and no words.
fn parse_created(text: &str) -> Result<i64, RecordError> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RecordError { field: "Created" });
    }
    text.parse().map_err(|_| RecordError { field: "Created" })
}

/// Every record of one file: at most [`MAX_KEYS`], each valid, no id twice.
fn check_all(records: &[KeyRecord]) -> Result<(), RecordError> {
    if records.len() > MAX_KEYS {
        return Err(RecordError { field: SECTION });
    }
    let mut ids = BTreeSet::new();
    for record in records {
        check_record(record)?;
        if !ids.insert(record.id.as_str()) {
            return Err(RecordError { field: SECTION });
        }
    }
    Ok(())
}

/// One record's rules: its id, its name and its creator's name (both
/// [`plain_name`]), its hash, its time.
fn check_record(record: &KeyRecord) -> Result<(), RecordError> {
    if !ids::is_generated_id(&record.id) {
        return Err(RecordError { field: SECTION });
    }
    if !plain_name(&record.name) {
        return Err(RecordError { field: "Name" });
    }
    if !is_lower_hex(&record.sha256, 64) {
        return Err(RecordError { field: "Sha256" });
    }
    if record.created < 0 {
        return Err(RecordError { field: "Created" });
    }
    if !plain_name(&record.created_by) {
        return Err(RecordError { field: "CreatedBy" });
    }
    Ok(())
}

/// A name the way `Name` and `CreatedBy` are kept: the profile name rule, and no
/// space at either end (the strict reader keeps a value whole, so such a space
/// would be written and read back, not dropped).
pub fn plain_name(text: &str) -> bool {
    text.trim() == text && profile_ids::check_name(Kind::Server, text).is_ok()
}

/// True when `text` is exactly `len` lowercase hex digits.
fn is_lower_hex(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
