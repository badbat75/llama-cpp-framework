//! The key a request presents (ARCHITECTURE.md, "Authentication: API keys"): an
//! `Authorization: Bearer` key, or `X-Api-Key` when there is no `Authorization`,
//! checked against the answer's hashes in constant time.

use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderName};

use crate::state::Answer;

/// The id of the key a request presents, when it is one of the answer's keys;
/// `None` for every other request: no key, a malformed one, a wrong one, a deleted
/// one, or a header given twice.
pub fn authenticate(answer: &Answer, headers: &HeaderMap) -> Option<String> {
    let token = presented(headers)?;
    let id = pai_core::api_keys::key_id(token)?;
    let key = answer.keys.iter().find(|key| key.id == id)?;
    pai_core::api_keys::verify(token, &key.sha256).then(|| id.to_string())
}

/// The key the request carries: `Authorization` decides alone when it is not
/// empty; `X-Api-Key` is read only without it.
fn presented(headers: &HeaderMap) -> Option<&str> {
    match one(headers, &AUTHORIZATION)? {
        Some(value) if !value.is_empty() => bearer(value),
        _ => one(headers, &HeaderName::from_static("x-api-key"))?.filter(|key| !key.is_empty()),
    }
}

/// The one value of `name`: `None` when it is given twice or is not text, `Some(None)`
/// when it is not given.
fn one<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<Option<&'a str>> {
    let mut values = headers.get_all(name).iter();
    match (values.next(), values.next()) {
        (None, _) => Some(None),
        (Some(value), None) => value.to_str().ok().map(Some),
        (Some(_), Some(_)) => None,
    }
}

/// The token of a `Bearer` credential: the scheme in any letter case, the token as
/// it is.
fn bearer(value: &str) -> Option<&str> {
    let (scheme, token) = value.split_once(' ')?;
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token.trim())
}
