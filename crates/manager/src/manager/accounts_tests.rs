//! SI2: PAM's verdict. `verdict` is the pure part of `check_password`: it
//! takes the status PAM returned, the step that failed, PAM's text, the name
//! the caller typed and what `pam_get_item(PAM_USER)` read back (`None` for a
//! NULL or a failed read). No test calls PAM.

use super::*;

/// Linux-PAM's `PAM_MAXTRIES` (`libpam/include/security/_pam_types.h`).
const MAXTRIES: c_int = 11;

#[test]
fn si2_equal_name_signs_in() {
    let verdict = verdict(
        PAM_SUCCESS,
        "pam_acct_mgmt",
        "Success",
        "alice",
        Some(b"alice"),
    );
    assert_eq!(verdict, Ok(true));
}

#[test]
fn si2_case_folded_name_is_refused() {
    // PAM_USER is the canonical spelling a module may map to; the typed one
    // differs in case, so the session would be named by another spelling.
    let verdict = verdict(
        PAM_SUCCESS,
        "pam_acct_mgmt",
        "Success",
        "Alice",
        Some(b"alice"),
    );
    assert_eq!(verdict, Ok(false));
}

#[test]
fn si2_other_name_is_refused() {
    let verdict = verdict(
        PAM_SUCCESS,
        "pam_acct_mgmt",
        "Success",
        "alice",
        Some(b"bob"),
    );
    assert_eq!(verdict, Ok(false));
}

#[test]
fn si2_null_pam_user_is_refused() {
    let verdict = verdict(PAM_SUCCESS, "pam_acct_mgmt", "Success", "alice", None);
    assert_eq!(verdict, Ok(false));
}

#[test]
fn si2_non_utf8_pam_user_is_refused() {
    // "café" typed (UTF-8), PAM_USER read back as Latin-1 bytes: not the
    // typed name byte for byte, so refused rather than compared as text.
    let verdict = verdict(
        PAM_SUCCESS,
        "pam_acct_mgmt",
        "Success",
        "caf\u{e9}",
        Some(b"caf\xe9"),
    );
    assert_eq!(verdict, Ok(false));
}

#[test]
fn si2_maxtries_is_a_refusal_not_an_error() {
    let verdict = verdict(
        MAXTRIES,
        "pam_authenticate",
        "Maximum number of tries exceeded",
        "alice",
        Some(b"alice"),
    );
    assert_eq!(verdict, Ok(false));
}

#[test]
fn si2_auth_error_stays_a_refusal() {
    let verdict = verdict(
        PAM_AUTH_ERR,
        "pam_authenticate",
        "Authentication failure",
        "alice",
        Some(b"alice"),
    );
    assert_eq!(verdict, Ok(false));
}

#[test]
fn si2_unknown_status_stays_an_error() {
    let verdict = verdict(99, "pam_acct_mgmt", "boom", "alice", Some(b"alice"));
    assert_eq!(
        verdict,
        Err(PasswordError("pam_acct_mgmt: boom".to_string()))
    );
}
