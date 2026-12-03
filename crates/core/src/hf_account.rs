//! The web service's Hugging Face account (ARCHITECTURE.md, "(9) M5"): the
//! record the manager keeps in `hf.ini`, the answers of the device flow and of
//! the refresh, and the rules that judge them. Pure: no network, no file.

use crate::hf::Token;
use crate::ini;
use std::fmt;

#[cfg(test)]
#[path = "hf_account_tests.rs"]
mod tests;

/// The OAuth app's client id, `None` until the user has registered the app.
pub const DEFAULT_CLIENT_ID: Option<&str> = None;

/// The scopes the app may ask for and the record may hold.
const SCOPES: [&str; 3] = ["gated-repos", "openid", "profile"];

/// The one scope the device request asks for.
const REQUESTED_SCOPE: &str = "gated-repos";

/// The longest token the record and the answers accept, in bytes.
const TOKEN_MAX_BYTES: usize = 8192;

/// The longest account name, in bytes.
const ACCOUNT_MAX_BYTES: usize = 96;

/// The interval a device answer without one is polled at, in seconds.
const DEFAULT_INTERVAL: u64 = 5;

/// The longest poll interval a device answer may ask for, in seconds.
const INTERVAL_MAX: u64 = 300;

/// The longest lifetime an answer or a record may give a token, in seconds: a
/// year.
const LIFETIME_MAX: u64 = 31_536_000;

/// The longest user code, in bytes.
const USER_CODE_MAX_BYTES: usize = 64;

/// The keys of the `[Hf]` section, each read once.
const KEYS: [&str; 7] = [
    "AccessToken",
    "RefreshToken",
    "IssuedAt",
    "ExpiresAt",
    "Scopes",
    "Account",
    "ClientId",
];

/// The longest gap between two refreshes, in seconds.
const REFRESH_CAP: i64 = 24 * 60 * 60;

/// The page a device code is entered on: the only host a flow may send the
/// user to.
const VERIFICATION_PREFIX: &str = "https://huggingface.co/";

/// One account's record: the `[Hf]` section of `hf.ini`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub access: Token,
    pub refresh: Token,
    pub issued_at: i64,
    pub expires_at: i64,
    pub scopes: Vec<String>,
    pub account: String,
    pub client_id: String,
}

/// A record that fails a rule. It names the field, never the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordError {
    pub field: &'static str,
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::strings::fill("hf-record-invalid", &[&self.field]))
    }
}

/// Parses the `[Hf]` section of an `hf.ini` text.
pub fn parse_record(text: &str) -> Result<Record, RecordError> {
    for key in ["AccessToken", "RefreshToken"] {
        if cut_value(text, key) {
            return Err(RecordError { field: key });
        }
    }
    // One section, and each key once: a repeated line would be read over the
    // first one without a word.
    let sections = ini::parse_sections(text);
    let mut hf = sections.iter().filter(|s| s.id.eq_ignore_ascii_case("Hf"));
    let section = hf.next().ok_or(RecordError { field: "Hf" })?;
    if hf.next().is_some() {
        return Err(RecordError { field: "Hf" });
    }
    let lines = ini::section_keys(text, "Hf");
    for key in KEYS {
        if lines.iter().filter(|(k, _)| k.as_str() == key).count() > 1 {
            return Err(RecordError { field: key });
        }
    }
    let get = |key: &'static str| {
        section
            .keys
            .get(key)
            .cloned()
            .ok_or(RecordError { field: key })
    };
    let time = |key: &'static str| {
        get(key)?
            .parse::<i64>()
            .map_err(|_| RecordError { field: key })
    };
    let record = Record {
        access: Token(get("AccessToken")?),
        refresh: Token(get("RefreshToken")?),
        issued_at: time("IssuedAt")?,
        expires_at: time("ExpiresAt")?,
        scopes: get("Scopes")?
            .split_whitespace()
            .map(str::to_string)
            .collect(),
        account: get("Account")?,
        client_id: get("ClientId")?,
    };
    check(&record)?;
    Ok(record)
}

/// Whether a raw line of `text` under `key` holds a `;` or `#`. The INI reader
/// cuts a value at one, so a token that holds one would be read short: the
/// raw line is refused instead.
fn cut_value(text: &str, key: &str) -> bool {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .any(|(k, v)| k.trim() == key && (v.contains(';') || v.contains('#')))
}

/// The access token and its expiry of an `hf-token` file (the manager's
/// writer: the `[Hf]` section with `AccessToken` and `ExpiresAt`), `None` when
/// the file does not hold them as a token and a number.
pub fn parse_access_file(text: &str) -> Option<(Token, i64)> {
    if cut_value(text, "AccessToken") {
        return None;
    }
    let section = ini::parse_sections(text)
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case("Hf"))?;
    let access = section.keys.get("AccessToken").filter(|t| valid_token(t))?;
    let expires_at = section.keys.get("ExpiresAt")?.parse::<i64>().ok()?;
    Some((Token(access.clone()), expires_at))
}

/// The rules a record holds to, whether it is read or written.
fn check(r: &Record) -> Result<(), RecordError> {
    if !valid_token(&r.access.0) {
        return Err(RecordError {
            field: "AccessToken",
        });
    }
    if !valid_token(&r.refresh.0) {
        return Err(RecordError {
            field: "RefreshToken",
        });
    }
    if r.issued_at < 0 {
        return Err(RecordError { field: "IssuedAt" });
    }
    if r.issued_at >= r.expires_at || r.expires_at - r.issued_at > LIFETIME_MAX as i64 {
        return Err(RecordError { field: "ExpiresAt" });
    }
    if !r.scopes.iter().all(|s| SCOPES.contains(&s.as_str())) {
        return Err(RecordError { field: "Scopes" });
    }
    if !is_account(&r.account) {
        return Err(RecordError { field: "Account" });
    }
    if !is_client_id(&r.client_id) {
        return Err(RecordError { field: "ClientId" });
    }
    Ok(())
}

impl Record {
    /// Renders the record as `hf.ini` text, refusing one that fails a rule.
    pub fn render(&self) -> Result<String, RecordError> {
        check(self)?;
        Ok(format!(
            "[Hf]\nAccessToken = {}\nRefreshToken = {}\nIssuedAt = {}\nExpiresAt = {}\nScopes = {}\nAccount = {}\nClientId = {}\n",
            self.access.0,
            self.refresh.0,
            self.issued_at,
            self.expires_at,
            self.scopes.join(" "),
            self.account,
            self.client_id,
        ))
    }
}

/// A token as the record and the answers hold it: printable ASCII, no quote,
/// backslash, `;` or `#`, and at most `TOKEN_MAX_BYTES` bytes.
fn valid_token(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= TOKEN_MAX_BYTES
        && t.bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b';' | b'#'))
}

/// A client id: `[A-Za-z0-9-]{1,64}`.
pub fn is_client_id(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// An account name: `[A-Za-z0-9._-]{0,96}`.
fn is_account(s: &str) -> bool {
    s.len() <= ACCOUNT_MAX_BYTES
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// One device code's answer: what the user is shown and how the poll goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub device_code: Token,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// A token answer: the access and refresh tokens and their lifetime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: Token,
    pub refresh: Token,
    pub expires_in: u64,
    pub scopes: Vec<String>,
}

/// Why an answer of Hugging Face is refused: a bad answer (502
/// `hf-bad-answer`), or a scope wider than the app asks for (revoked, then
/// `hf-scope-too-wide`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerError {
    /// A bad answer. A token answer refused for its lifetime or a field carries
    /// the token to revoke: its refresh token when well formed, else its access
    /// token when well formed, else none. Its `Debug` is `***`.
    Bad(Option<Token>),
    /// The token that came with the wider scope (the new refresh token, else
    /// the access token), so the caller can revoke it. Its `Debug` is `***`.
    ScopeTooWide(Token),
}

/// The answer's JSON object, `Bad` when it is not JSON.
fn answer(body: &str) -> Result<serde_json::Value, AnswerError> {
    serde_json::from_str(body).map_err(|_| AnswerError::Bad(None))
}

/// The string under `key`, `None` when it is absent or not a string.
fn text_of(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().map(str::to_string)
}

/// The `expires_in` of an answer: a whole number of seconds, a year at most.
fn lifetime_of(v: &serde_json::Value) -> Result<u64, AnswerError> {
    v.get("expires_in")
        .and_then(serde_json::Value::as_u64)
        .filter(|n| (1..=LIFETIME_MAX).contains(n))
        .ok_or(AnswerError::Bad(None))
}

/// A user code: 1 to 64 printable ASCII characters, no space.
fn is_user_code(s: &str) -> bool {
    (1..=USER_CODE_MAX_BYTES).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
}

/// The page a device code is entered on: https on the Hugging Face host, and
/// no character that could break out of a quoted value.
fn is_verification_uri(s: &str) -> bool {
    s.starts_with(VERIFICATION_PREFIX)
        && s.bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b'<' | b'>'))
}

/// Parses the answer of `POST /oauth/device`.
pub fn parse_device(body: &str) -> Result<Device, AnswerError> {
    let v = answer(body)?;
    let device_code = text_of(&v, "device_code").ok_or(AnswerError::Bad(None))?;
    let user_code = text_of(&v, "user_code").ok_or(AnswerError::Bad(None))?;
    let verification_uri = text_of(&v, "verification_uri").ok_or(AnswerError::Bad(None))?;
    if !is_user_code(&user_code) || !is_verification_uri(&verification_uri) {
        return Err(AnswerError::Bad(None));
    }
    let expires_in = lifetime_of(&v)?;
    let interval = match v.get("interval") {
        None => DEFAULT_INTERVAL,
        Some(i) => i
            .as_u64()
            .filter(|n| (1..=INTERVAL_MAX).contains(n))
            .ok_or(AnswerError::Bad(None))?,
    };
    Ok(Device {
        device_code: Token(device_code),
        user_code,
        verification_uri,
        expires_in,
        interval,
    })
}

/// The access token of a token answer.
fn access_of(v: &serde_json::Value) -> Result<Token, AnswerError> {
    text_of(v, "access_token")
        .filter(|t| valid_token(t))
        .map(Token)
        .ok_or(AnswerError::Bad(None))
}

/// The refresh token of a token answer.
fn refresh_of(v: &serde_json::Value) -> Result<Token, AnswerError> {
    text_of(v, "refresh_token")
        .filter(|t| valid_token(t))
        .map(Token)
        .ok_or(AnswerError::Bad(None))
}

/// The scopes of a token answer: the requested one when `scope` is absent
/// (RFC 6749 5.1).
fn scopes_of(v: &serde_json::Value) -> Result<Vec<String>, AnswerError> {
    match v.get("scope") {
        None => Ok(vec![REQUESTED_SCOPE.to_string()]),
        Some(s) => Ok(s
            .as_str()
            .ok_or(AnswerError::Bad(None))?
            .split_whitespace()
            .map(str::to_string)
            .collect()),
    }
}

/// Whether every scope of an answer is one the app may hold.
fn in_scope(scopes: &[String]) -> bool {
    scopes.iter().all(|s| SCOPES.contains(&s.as_str()))
}

/// Parses the answer of `POST /oauth/token` (the device flow's exchange).
pub fn parse_tokens(body: &str) -> Result<Tokens, AnswerError> {
    let v = answer(body)?;
    let (access, refresh) = (access_of(&v), refresh_of(&v));
    let carried = match (&refresh, &access) {
        (Ok(refresh), _) => Some(refresh.clone()),
        (Err(_), Ok(access)) => Some(access.clone()),
        (Err(_), Err(_)) => None,
    };
    let (Ok(access), Ok(refresh)) = (access, refresh) else {
        return Err(AnswerError::Bad(carried));
    };
    let expires_in = lifetime_of(&v).map_err(|_| AnswerError::Bad(Some(refresh.clone())))?;
    let scopes = scopes_of(&v).map_err(|_| AnswerError::Bad(Some(refresh.clone())))?;
    if !in_scope(&scopes) {
        return Err(AnswerError::ScopeTooWide(refresh));
    }
    Ok(Tokens {
        access,
        refresh,
        expires_in,
        scopes,
    })
}

/// Parses the answer of a refresh (M5c ruling): a refresh token the answer
/// leaves out keeps `held` (RFC 6749 6). A scope wider than the app's is
/// refused with the token to revoke: the new refresh token when it came and
/// differs from `held`, else the new access token. The held refresh token is
/// never the one carried.
pub fn parse_refresh_tokens(text: &str, held: &Token) -> Result<Tokens, AnswerError> {
    let v = answer(text)?;
    let access = access_of(&v)?;
    // A refresh token the answer leaves out, or sends as null, keeps the held one.
    let refresh = match v.get("refresh_token") {
        None | Some(serde_json::Value::Null) => held.clone(),
        Some(_) => refresh_of(&v)?,
    };
    let expires_in = lifetime_of(&v)?;
    let scopes = scopes_of(&v)?;
    if !in_scope(&scopes) {
        let carried = if refresh == *held { access } else { refresh };
        return Err(AnswerError::ScopeTooWide(carried));
    }
    Ok(Tokens {
        access,
        refresh,
        expires_in,
        scopes,
    })
}

/// The account name of an `api/whoami-v2` answer, `None` when it names none
/// or names one the record would refuse.
pub fn parse_whoami(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    text_of(&v, "name").filter(|n| !n.is_empty() && is_account(n))
}

/// What the device poll does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Wait this many seconds, then poll again.
    Again(u64),
    Denied,
    Expired,
    Failed,
}

/// The next poll step, from the OAuth error code of the last answer (`None`
/// for a timeout or a server error, which carries no code) and the current
/// interval in seconds.
pub fn poll_step(error: Option<&str>, interval: u64) -> Step {
    match error {
        None | Some("authorization_pending") => Step::Again(interval),
        Some("slow_down") => Step::Again(interval.saturating_add(5).min(INTERVAL_MAX)),
        Some("access_denied") => Step::Denied,
        Some("expired_token") => Step::Expired,
        Some(_) => Step::Failed,
    }
}

/// Whether a token is due its refresh at `now` (Unix seconds): less than the
/// smaller of 24 h and half its lifetime is left.
pub fn refresh_due(now: i64, issued_at: i64, expires_at: i64) -> bool {
    let threshold = (expires_at.saturating_sub(issued_at) / 2).min(REFRESH_CAP);
    expires_at.saturating_sub(now) < threshold
}

/// The client id in use: bff.ini's `[Hf] ClientId` when it is set, else
/// `default`. `Err` carries the malformed value bff.ini holds.
pub fn client_id_or_default(
    default: Option<&str>,
    bff_ini: &str,
) -> Result<Option<String>, String> {
    Ok(crate::bff_cfg::hf_client_id(bff_ini)?.or_else(|| default.map(str::to_string)))
}
