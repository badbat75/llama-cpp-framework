//! The manager's `Service` error, as the bff logs it: the reply carries only
//! the key, so the manager's own text goes to stderr, one quoted line per
//! failure, where it cannot forge a second line.

use crate::session::error;
use axum::http::StatusCode;
use axum::response::Response;
use pai_core::client::ClientError;

/// The stderr line for a failed manager call: the verb, then the manager's
/// message `{:?}`-quoted on one line.
pub(crate) fn service_failure_line(verb: &str, message: &str) -> String {
    format!("{verb}: {message:?}")
}

/// The reply of a manager `Service` failure: its message goes to stderr as one
/// line ([`service_failure_line`]), the client gets 502 `client-service-failed`
/// and no detail.
pub(crate) fn service_failed(verb: &str, message: &str) -> Response {
    eprintln!("{}", service_failure_line(verb, message));
    error(StatusCode::BAD_GATEWAY, "client-service-failed", &[])
}

/// The reply of a manager failure a route has no answer of its own for: a
/// write the manager was sent and may have done is 504 `client-timeout` (its
/// outcome unknown), a manager that did not answer is 503 `client-unavailable`,
/// and anything else is 502 `client-other`. `write_asked` is false for a read.
pub(crate) fn manager_failure(failure: ClientError, write_asked: bool) -> Response {
    match failure {
        ClientError::Unavailable if write_asked => {
            error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[])
        }
        ClientError::Unavailable => {
            error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[])
        }
        _ => error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

#[cfg(test)]
#[path = "manager_errors_tests.rs"]
mod tests;
