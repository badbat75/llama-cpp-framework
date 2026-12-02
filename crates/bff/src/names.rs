//! The display names of the profile pools (V1a): `name` on each row of the
//! three lists and on each profile's page, read from the manager's
//! `ProfileNames` as the signed-in user.
//!
//! [`with_names`] is the route's read and the names read, on one connect and
//! under one deadline: the names are asked after the route's own answer, on the
//! same connection, and whatever is left of the bound is all they get. A late
//! or failing names read leaves every name `null`; it never takes the route's
//! answer down. A refusal of the signed-in user is the one failure that is not
//! best effort: it comes back as the route's failure, and the route answers it
//! as every `As` refusal (403 `session-not-administrator`, the session ends).

use crate::Connect;
use pai_core::client::{ClientError, ManagerClient, ProfileName};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::time::Instant;

/// What `ProfileNames` answered: `None` when the read failed or ran past the
/// deadline, so every name is `null`.
pub(crate) type Names = Option<Vec<ProfileName>>;

/// The route's read `ask`, on a connect as `user`, then the names on the same
/// connect, all within `timeout`. The names are read only when `named` says the
/// answer shows a profile (a page of a missing section is a 404 with no names
/// asked). Answers the read's value with the names, or the failure of the read:
/// an unreachable manager or a read past the bound is
/// [`ClientError::Unavailable`], a refusal of `user` is `NotAuthorized` (from
/// either read), and any other failure of the read is what it was.
pub(crate) async fn with_names<T: Send + 'static>(
    connect: Connect,
    timeout: Duration,
    user: String,
    ask: impl FnOnce(&dyn ManagerClient) -> Result<T, ClientError> + Send + 'static,
    named: fn(&T) -> bool,
) -> Result<(T, Names), ClientError> {
    let deadline = Instant::now() + timeout;
    let task = tokio::task::spawn_blocking(move || -> Result<(T, crate::Client), ClientError> {
        let client = connect(Some(user.as_str()))?;
        let value = ask(&*client)?;
        Ok((value, client))
    });
    let (value, client) = match tokio::time::timeout_at(deadline, task).await {
        Ok(Ok(answer)) => answer?,
        Ok(Err(_)) => return Err(ClientError::Other("the read stopped".into())),
        Err(_) => return Err(ClientError::Unavailable),
    };
    if !named(&value) {
        return Ok((value, None));
    }
    let names = match tokio::time::timeout_at(deadline, names_of(client)).await {
        Ok(Ok(Ok(names))) => Some(names),
        Ok(Ok(Err(ClientError::NotAuthorized))) => return Err(ClientError::NotAuthorized),
        _ => None,
    };
    Ok((value, names))
}

/// `ProfileNames` on the connect the route holds, as a blocking task of its own
/// so the deadline can stop waiting for it.
fn names_of(
    client: crate::Client,
) -> tokio::task::JoinHandle<Result<Vec<ProfileName>, ClientError>> {
    tokio::task::spawn_blocking(move || client.profile_names())
}

/// Sets `name` on the object of the profile `id` of `kind`: its display name,
/// or its id when the answer does not hold it, `null` when no answer came.
pub(crate) fn put_name(object: &mut Value, kind: &str, id: &str, names: &Names) {
    object["name"] = match names {
        None => Value::Null,
        Some(held) => held
            .iter()
            .find(|profile| profile.kind == kind && profile.id.eq_ignore_ascii_case(id))
            .map_or_else(|| json!(id), |profile| json!(profile.name)),
    };
}

/// [`put_name`] on the object itself, read by its own `id`: the spelling the
/// file holds, so a page asked in another letter case names the same profile.
pub(crate) fn put_own_name(object: &mut Value, kind: &str, names: &Names) {
    let id = object["id"].as_str().unwrap_or_default().to_owned();
    put_name(object, kind, &id, names);
}

/// [`put_own_name`] on each object of the array `rows`.
pub(crate) fn put_rows(rows: &mut Value, kind: &str, names: &Names) {
    for row in rows.as_array_mut().into_iter().flatten() {
        put_own_name(row, kind, names);
    }
}
