//! M5a: the Hugging Face account's pure rules (ARCHITECTURE.md, "(9) M5").
//! Failure paths first. No network, no file, no data root.

use super::*;
use crate::ini;

/// A record every rule accepts; each test breaks one field of it.
fn record() -> Record {
    Record {
        access: Token("hf_oauth_access.one".into()),
        refresh: Token("hf_oauth_refresh.two".into()),
        issued_at: 1_000,
        expires_at: 29_800,
        scopes: vec!["gated-repos".into()],
        account: "example-user".into(),
        client_id: "abc-123".into(),
    }
}

const RECORD_TEXT: &str = "[Hf]\n\
AccessToken = hf_oauth_access.one\n\
RefreshToken = hf_oauth_refresh.two\n\
IssuedAt = 1000\n\
ExpiresAt = 29800\n\
Scopes = gated-repos\n\
Account = example-user\n\
ClientId = abc-123\n";

// ── The record: the writer's rules ───────────────────────────────────────

#[test]
fn record_token_with_a_newline_a_quote_or_another_forbidden_character_is_refused() {
    for bad in [
        "hf_oauth_a\nb",
        "hf_oauth_a\"b",
        "hf_oauth_a\\b",
        "hf_oauth_a;b",
        "hf_oauth_a#b",
        "hf_oauth_a b",
    ] {
        let mut r = record();
        r.access = Token(bad.into());
        assert!(
            r.render().is_err(),
            "a token with {bad:?} must not be written"
        );
    }
}

#[test]
fn record_token_over_8192_bytes_is_refused() {
    let mut r = record();
    // "hf_oauth_" is 9 bytes.
    r.refresh = Token(format!("hf_oauth_{}", "a".repeat(8192 - 9)));
    assert_eq!(r.refresh.0.len(), 8192, "fixture: exactly 8192 bytes");
    assert!(r.render().is_ok(), "8192 bytes is the most a token may be");
    r.refresh = Token(format!("{}a", r.refresh.0));
    assert!(r.render().is_err(), "8193 bytes is refused");
}

#[test]
fn record_scope_outside_gated_repos_openid_profile_is_refused() {
    let mut r = record();
    r.scopes = vec!["gated-repos".into(), "write-repos".into()];
    assert!(r.render().is_err());
}

#[test]
fn record_expires_at_not_after_issued_at_is_refused() {
    let mut r = record();
    r.expires_at = r.issued_at;
    assert!(r.render().is_err());
}

#[test]
fn record_client_id_outside_its_pattern_is_refused() {
    let long = "a".repeat(65);
    for bad in ["", "abc_123", "a b", "a.b", long.as_str()] {
        let mut r = record();
        r.client_id = bad.into();
        assert!(r.render().is_err(), "client id {bad:?} must not be written");
    }
}

#[test]
fn record_account_outside_its_pattern_is_refused() {
    let mut r = record();
    r.account = "a b".into();
    assert!(r.render().is_err(), "a space is no account character");
    r.account = "a".repeat(97);
    assert!(r.render().is_err(), "97 bytes is over the 96 allowed");
}

#[test]
fn record_refusal_names_the_field_and_never_the_token() {
    let mut r = record();
    r.access = Token("hf_oauth_SECRETabc\"def".into());
    let err = r.render().expect_err("a quote is refused");
    assert!(
        !err.to_string().contains("SECRETabc"),
        "the refusal is shown to the user: no token text in it"
    );
    assert_eq!(
        err.to_string(),
        crate::strings::fill("hf-record-invalid", &[&"AccessToken"]),
        "the refusal text is the cli.toml key's text, with the field name"
    );
}

// ── The record: the reader's rules ───────────────────────────────────────

#[test]
fn record_missing_a_key_is_refused_on_parse() {
    let text = RECORD_TEXT.replace("RefreshToken = hf_oauth_refresh.two\n", "");
    assert!(parse_record(&text).is_err());
}

#[test]
fn record_time_that_is_not_an_integer_is_refused_on_parse() {
    let text = RECORD_TEXT.replace("ExpiresAt = 29800", "ExpiresAt = soon");
    assert!(parse_record(&text).is_err());
}

#[test]
fn record_token_with_an_inline_comment_marker_is_refused_on_parse() {
    // The INI reader cuts a value at the first `;`, so this token would be
    // read short and accepted: the reader must refuse the raw value instead.
    let text = RECORD_TEXT.replace("hf_oauth_access.one", "hf_oauth_access;cut");
    assert!(parse_record(&text).is_err());
}

#[test]
fn record_parse_reads_the_seven_keys_of_the_hf_section() {
    assert_eq!(parse_record(RECORD_TEXT), Ok(record()));
}

// ── The record: the rendered text ────────────────────────────────────────

#[test]
fn record_render_reads_back_through_parse() {
    let text = record().render().expect("a valid record renders");
    assert_eq!(parse_record(&text), Ok(record()));
}

#[test]
fn record_render_writes_one_hf_section_with_the_seven_keys() {
    let text = record().render().expect("a valid record renders");
    let sections = ini::parse_sections(&text);
    assert_eq!(sections.len(), 1, "one section");
    assert!(sections[0].id.eq_ignore_ascii_case("Hf"));
    let mut keys: Vec<&str> = sections[0].keys.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "AccessToken",
            "Account",
            "ClientId",
            "ExpiresAt",
            "IssuedAt",
            "RefreshToken",
            "Scopes"
        ]
    );
}

// ── Debug of every type that holds a secret ──────────────────────────────

#[test]
fn debug_of_record_device_and_tokens_shows_no_secret() {
    let device = Device {
        device_code: Token("DEVCODE-xyz".into()),
        user_code: "WDJB-MJHT".into(),
        verification_uri: "https://huggingface.co/device".into(),
        expires_in: 900,
        interval: 5,
    };
    let tokens = Tokens {
        access: Token("hf_oauth_TOKACC".into()),
        refresh: Token("hf_oauth_TOKREF".into()),
        expires_in: 28_800,
        scopes: vec!["gated-repos".into()],
    };
    let shown = format!("{:?} {:?} {:?}", record(), device, tokens);
    for secret in [
        "hf_oauth_access.one",
        "DEVCODE-xyz",
        "hf_oauth_TOKACC",
        "hf_oauth_TOKREF",
    ] {
        assert!(!shown.contains(secret), "Debug shows {secret}: {shown}");
    }
    assert!(shown.contains("***"), "a secret prints as ***: {shown}");
}

// ── The device answer ────────────────────────────────────────────────────

#[test]
fn device_answer_reads_its_codes_and_expiry() {
    let body = r#"{"device_code":"dev-abc","user_code":"WDJB-MJHT","verification_uri":"https://huggingface.co/device","expires_in":900,"interval":5}"#;
    let d = parse_device(body).expect("a device answer");
    assert_eq!(d.device_code, Token("dev-abc".into()));
    assert_eq!(d.user_code, "WDJB-MJHT");
    assert_eq!(d.verification_uri, "https://huggingface.co/device");
    assert_eq!(d.expires_in, 900);
    assert_eq!(d.interval, 5);
}

#[test]
fn device_answer_without_an_interval_polls_every_five_seconds() {
    let body = r#"{"device_code":"dev-abc","user_code":"WDJB-MJHT","verification_uri":"https://huggingface.co/device","expires_in":900}"#;
    assert_eq!(parse_device(body).map(|d| d.interval), Ok(5));
}

#[test]
fn device_verification_uri_off_huggingface_is_a_bad_answer() {
    let body = r#"{"device_code":"dev-abc","user_code":"WDJB-MJHT","verification_uri":"https://huggingface.co.example.org/device","expires_in":900,"interval":5}"#;
    assert!(matches!(parse_device(body), Err(AnswerError::Bad(_))));
}

#[test]
fn device_answer_without_a_device_code_is_a_bad_answer() {
    let body = r#"{"user_code":"WDJB-MJHT","verification_uri":"https://huggingface.co/device","expires_in":900,"interval":5}"#;
    assert!(matches!(parse_device(body), Err(AnswerError::Bad(_))));
}

// ── The token answer ─────────────────────────────────────────────────────

#[test]
fn token_answer_without_a_refresh_token_is_a_bad_answer() {
    let body = r#"{"access_token":"hf_oauth_a.b","expires_in":28800,"scope":"gated-repos"}"#;
    assert!(matches!(parse_tokens(body), Err(AnswerError::Bad(_))));
}

#[test]
fn token_answer_without_expires_in_is_a_bad_answer() {
    let body =
        r#"{"access_token":"hf_oauth_a.b","refresh_token":"hf_oauth_r.c","scope":"gated-repos"}"#;
    assert!(matches!(parse_tokens(body), Err(AnswerError::Bad(_))));
}

#[test]
fn token_answer_with_a_quote_in_a_token_is_a_bad_answer() {
    let body = r#"{"access_token":"hf_oauth_a\"b","refresh_token":"hf_oauth_r.c","expires_in":28800,"scope":"gated-repos"}"#;
    assert!(matches!(parse_tokens(body), Err(AnswerError::Bad(_))));
}

#[test]
fn token_answer_with_a_wider_scope_is_too_wide() {
    let body = r#"{"access_token":"hf_oauth_a.b","refresh_token":"hf_oauth_r.c","expires_in":28800,"scope":"gated-repos write-repos"}"#;
    assert!(matches!(
        parse_tokens(body),
        Err(AnswerError::ScopeTooWide(_))
    ));
}

#[test]
fn token_answer_with_a_wider_scope_carries_the_refresh_token_that_came() {
    let body = r#"{"access_token":"hf_oauth_a.b","refresh_token":"hf_oauth_r.c","expires_in":28800,"scope":"gated-repos write-repos"}"#;
    match parse_tokens(body) {
        Err(AnswerError::ScopeTooWide(came)) => {
            assert!(
                came.secret() == "hf_oauth_r.c",
                "the carried token is not the new refresh token"
            );
        }
        _ => panic!("a wider scope is not refused as too wide"),
    }
}

#[test]
fn scope_too_wide_debug_shows_no_token() {
    let body = r#"{"access_token":"hf_oauth_a.b","refresh_token":"hf_oauth_r.c","expires_in":28800,"scope":"gated-repos write-repos"}"#;
    let err = parse_tokens(body).expect_err("a wider scope");
    let shown = format!("{err:?}");
    assert!(
        shown.contains("***"),
        "the Debug of the refusal shows no mask"
    );
    assert!(
        !shown.contains("hf_oauth_r.c") && !shown.contains("hf_oauth_a.b"),
        "the Debug of the refusal shows a token"
    );
}

#[test]
fn refresh_answer_without_a_refresh_token_keeps_the_held_one() {
    let body = r#"{"access_token":"hf_oauth_new.a","expires_in":28800,"scope":"gated-repos"}"#;
    let held = Token("hf_oauth_held.d".to_string());
    let tokens = parse_refresh_tokens(body, &held).expect("a refresh answer");
    assert!(
        tokens.refresh == held,
        "the held refresh token was not kept"
    );
    assert!(
        tokens.access.secret() == "hf_oauth_new.a",
        "the new access token was not read"
    );
}

#[test]
fn refresh_answer_with_a_refresh_token_takes_the_new_one() {
    let body = r#"{"access_token":"hf_oauth_new.a","refresh_token":"hf_oauth_new.r","expires_in":28800,"scope":"gated-repos"}"#;
    let held = Token("hf_oauth_held.d".to_string());
    let tokens = parse_refresh_tokens(body, &held).expect("a refresh answer");
    assert!(
        tokens.refresh.secret() == "hf_oauth_new.r",
        "the new refresh token was not taken"
    );
}

#[test]
fn token_answer_reads_the_tokens_lifetime_and_scopes() {
    let body = r#"{"access_token":"hf_oauth_a.b","refresh_token":"hf_oauth_r.c","expires_in":28800,"scope":"gated-repos"}"#;
    let t = parse_tokens(body).expect("a token answer");
    assert_eq!(t.access, Token("hf_oauth_a.b".into()));
    assert_eq!(t.refresh, Token("hf_oauth_r.c".into()));
    assert_eq!(t.expires_in, 28_800);
    assert_eq!(t.scopes, vec!["gated-repos".to_string()]);
}

// ── whoami ───────────────────────────────────────────────────────────────

#[test]
fn whoami_without_a_name_answers_none() {
    assert_eq!(parse_whoami(r#"{"type":"user"}"#), None);
}

#[test]
fn whoami_names_the_account() {
    assert_eq!(
        parse_whoami(r#"{"name":"example-user"}"#),
        Some("example-user".to_string())
    );
}

// ── The device poll ──────────────────────────────────────────────────────

#[test]
fn poll_authorization_pending_waits_the_same_interval() {
    assert_eq!(poll_step(Some("authorization_pending"), 5), Step::Again(5));
}

#[test]
fn poll_slow_down_adds_five_seconds_to_the_interval() {
    assert_eq!(poll_step(Some("slow_down"), 5), Step::Again(10));
}

#[test]
fn poll_access_denied_stops_as_denied() {
    assert_eq!(poll_step(Some("access_denied"), 5), Step::Denied);
}

#[test]
fn poll_expired_token_stops_as_expired() {
    assert_eq!(poll_step(Some("expired_token"), 5), Step::Expired);
}

#[test]
fn poll_any_other_code_stops_as_failed() {
    assert_eq!(poll_step(Some("invalid_grant"), 5), Step::Failed);
    assert_eq!(poll_step(Some("invalid_client"), 5), Step::Failed);
}

#[test]
fn poll_timeout_or_server_error_goes_on() {
    assert!(
        matches!(poll_step(None, 5), Step::Again(_)),
        "a timeout or a 5xx carries no code: the poll goes on"
    );
}

// ── The refresh ──────────────────────────────────────────────────────────

#[test]
fn refresh_of_an_eight_hour_token_is_due_below_half_its_life() {
    // Lifetime 28800 s: half is 14400 s, under the 24 h cap.
    assert!(
        !refresh_due(14_400, 0, 28_800),
        "exactly half left: not yet"
    );
    assert!(refresh_due(14_401, 0, 28_800), "under half left: due");
}

#[test]
fn refresh_of_a_long_token_is_due_within_a_day() {
    // Lifetime 30 days: half is 15 days, so the 24 h cap is the threshold.
    let expires = 2_592_000;
    assert!(
        !refresh_due(expires - 86_400, 0, expires),
        "24 h left: not yet"
    );
    assert!(
        refresh_due(expires - 86_399, 0, expires),
        "under 24 h left: due"
    );
}

#[test]
fn refresh_of_an_expired_token_is_due() {
    assert!(refresh_due(40_000, 0, 28_800));
}

// ── The client id ────────────────────────────────────────────────────────

#[test]
fn bff_ini_client_id_overrides_the_default() {
    assert_eq!(
        client_id_or_default(Some("default-1"), "[Hf]\nClientId = over-2\n"),
        Ok(Some("over-2".to_string()))
    );
}

#[test]
fn blank_bff_ini_client_id_keeps_the_default() {
    assert_eq!(
        client_id_or_default(Some("default-1"), "[Hf]\nClientId =\n"),
        Ok(Some("default-1".to_string()))
    );
}

#[test]
fn no_default_and_no_bff_ini_client_id_is_unset() {
    assert_eq!(client_id_or_default(None, ""), Ok(None));
}

// ── Review M5a: bounds of the device answer ──────────────────────────────

use serde_json::json;

fn device_json(
    interval: serde_json::Value,
    expires_in: serde_json::Value,
    uri: &str,
    code: &str,
) -> String {
    json!({
        "device_code": "dev-abc",
        "user_code": code,
        "verification_uri": uri,
        "expires_in": expires_in,
        "interval": interval,
    })
    .to_string()
}

const DEVICE_URI: &str = "https://huggingface.co/device";

#[test]
fn device_interval_outside_one_to_three_hundred_is_a_bad_answer() {
    for bad in [json!(0), json!(301), json!(u64::MAX)] {
        let body = device_json(bad.clone(), json!(900), DEVICE_URI, "WDJB-MJHT");
        assert!(
            matches!(parse_device(&body), Err(AnswerError::Bad(_))),
            "interval {bad}"
        );
    }
}

#[test]
fn device_interval_at_the_bounds_is_accepted() {
    for ok in [1, 300] {
        let body = device_json(json!(ok), json!(900), DEVICE_URI, "WDJB-MJHT");
        assert_eq!(
            parse_device(&body).map(|d| d.interval),
            Ok(ok),
            "interval {ok}"
        );
    }
}

#[test]
fn device_expires_in_outside_one_to_a_year_is_a_bad_answer() {
    for bad in [json!(0), json!(31_536_001u64), json!(u64::MAX)] {
        let body = device_json(json!(5), bad.clone(), DEVICE_URI, "WDJB-MJHT");
        assert!(
            matches!(parse_device(&body), Err(AnswerError::Bad(_))),
            "expires_in {bad}"
        );
    }
}

#[test]
fn device_expires_in_at_the_bounds_is_accepted() {
    for ok in [1u64, 31_536_000] {
        let body = device_json(json!(5), json!(ok), DEVICE_URI, "WDJB-MJHT");
        assert_eq!(
            parse_device(&body).map(|d| d.expires_in),
            Ok(ok),
            "expires_in {ok}"
        );
    }
}

#[test]
fn device_verification_uri_with_a_forbidden_character_is_a_bad_answer() {
    for bad in [" ", "\t", "\n", "\u{7}", "\"", "\\", "<", ">"] {
        let uri = format!("{DEVICE_URI}{bad}x");
        let body = device_json(json!(5), json!(900), &uri, "WDJB-MJHT");
        assert!(
            matches!(parse_device(&body), Err(AnswerError::Bad(_))),
            "uri with {bad:?}"
        );
    }
}

#[test]
fn device_user_code_outside_one_to_sixty_four_printable_ascii_is_a_bad_answer() {
    let long = "A".repeat(65);
    for bad in ["", "\u{1}", "é", long.as_str()] {
        let body = device_json(json!(5), json!(900), DEVICE_URI, bad);
        assert!(
            matches!(parse_device(&body), Err(AnswerError::Bad(_))),
            "user code {bad:?}"
        );
    }
}

#[test]
fn device_user_code_of_one_and_of_sixty_four_characters_is_accepted() {
    for ok in ["A".to_string(), "A".repeat(64)] {
        let body = device_json(json!(5), json!(900), DEVICE_URI, &ok);
        assert_eq!(
            parse_device(&body).map(|d| d.user_code),
            Ok(ok.clone()),
            "user code {ok:?}"
        );
    }
}

// ── Review M5a: bounds of the token answer ───────────────────────────────

fn token_json(expires_in: serde_json::Value, scope: serde_json::Value) -> String {
    json!({
        "access_token": "hf_oauth_a.b",
        "refresh_token": "hf_oauth_r.c",
        "expires_in": expires_in,
        "scope": scope,
    })
    .to_string()
}

#[test]
fn token_expires_in_outside_one_to_a_year_is_a_bad_answer() {
    for bad in [json!(0), json!(-1), json!(1.5), json!(31_536_001u64)] {
        let body = token_json(bad.clone(), json!("gated-repos"));
        assert!(
            matches!(parse_tokens(&body), Err(AnswerError::Bad(_))),
            "expires_in {bad}"
        );
    }
}

#[test]
fn token_expires_in_at_the_bounds_is_accepted() {
    for ok in [1u64, 31_536_000] {
        let body = token_json(json!(ok), json!("gated-repos"));
        assert_eq!(
            parse_tokens(&body).map(|t| t.expires_in),
            Ok(ok),
            "expires_in {ok}"
        );
    }
}

#[test]
fn token_scope_that_is_not_a_string_is_a_bad_answer() {
    for bad in [json!(5), json!(["gated-repos"])] {
        let body = token_json(json!(28_800), bad.clone());
        assert!(
            matches!(parse_tokens(&body), Err(AnswerError::Bad(_))),
            "scope {bad}"
        );
    }
}

// ── Review M5a: the record's reader ──────────────────────────────────────

#[test]
fn record_negative_issued_at_is_refused_on_parse() {
    let text = RECORD_TEXT.replace("IssuedAt = 1000", "IssuedAt = -1");
    assert!(parse_record(&text).is_err());
}

#[test]
fn record_expires_more_than_a_year_after_issued_at_is_refused_on_parse() {
    // IssuedAt is 1000 in RECORD_TEXT: one year after it is 31537000.
    let far = RECORD_TEXT.replace("ExpiresAt = 29800", "ExpiresAt = 31537001");
    assert!(
        parse_record(&far).is_err(),
        "a year and a second after IssuedAt"
    );
    let edge = RECORD_TEXT.replace("ExpiresAt = 29800", "ExpiresAt = 31537000");
    assert!(
        parse_record(&edge).is_ok(),
        "exactly a year after IssuedAt is accepted"
    );
}

#[test]
fn record_duplicate_hf_section_is_refused_on_parse() {
    let text = format!("{RECORD_TEXT}[Hf]\n");
    assert!(parse_record(&text).is_err());
}

#[test]
fn record_duplicate_key_in_hf_section_is_refused_on_parse() {
    let text = format!("{RECORD_TEXT}Account = other-user\n");
    assert!(parse_record(&text).is_err());
}

#[test]
fn record_hash_or_semicolon_in_either_token_is_refused_on_parse() {
    for (key, value) in [
        ("AccessToken", "hf_oauth_a#b"),
        ("RefreshToken", "hf_oauth_a;b"),
        ("RefreshToken", "hf_oauth_a#b"),
    ] {
        let text = RECORD_TEXT.replace(
            &format!(
                "{key} = {}",
                if key == "AccessToken" {
                    "hf_oauth_access.one"
                } else {
                    "hf_oauth_refresh.two"
                }
            ),
            &format!("{key} = {value}"),
        );
        assert!(
            parse_record(&text).is_err(),
            "{key} = {value} must be refused"
        );
    }
}

// ── Review M5a: refresh and poll at the extremes ─────────────────────────

#[test]
fn refresh_due_does_not_panic_at_the_extremes() {
    let _ = refresh_due(i64::MIN, 0, 28_800);
    let _ = refresh_due(i64::MAX, 0, 28_800);
    let _ = refresh_due(0, i64::MIN, i64::MAX);
    let _ = refresh_due(i64::MAX, i64::MIN, i64::MAX);
}

#[test]
fn poll_slow_down_adds_five_but_never_goes_over_three_hundred() {
    assert_eq!(poll_step(Some("slow_down"), 298), Step::Again(300));
    assert_eq!(poll_step(Some("slow_down"), 300), Step::Again(300));
    assert!(
        matches!(poll_step(Some("slow_down"), u64::MAX), Step::Again(s) if s <= 300),
        "saturating, and never over 300"
    );
}

#[test]
fn refresh_answer_with_a_null_refresh_token_keeps_the_held_one() {
    let body = r#"{"access_token":"hf_oauth_new.a","refresh_token":null,"expires_in":28800,"scope":"gated-repos"}"#;
    let held = Token("hf_oauth_held.d".to_string());
    let tokens = parse_refresh_tokens(body, &held).expect("a refresh answer");
    assert!(
        tokens.refresh == held,
        "a null refresh token did not keep the held one"
    );
}

// ── M5d: the token of a refused token answer (ARCHITECTURE.md, "The flow") ──

#[test]
fn a_bad_lifetime_with_a_well_formed_refresh_token_carries_the_refresh_token() {
    let body = r#"{"access_token":"hf_oauth_a.b","refresh_token":"hf_oauth_r.c","expires_in":0,"scope":"gated-repos"}"#;
    assert_eq!(
        parse_tokens(body),
        Err(AnswerError::Bad(Some(Token("hf_oauth_r.c".into()))))
    );
}

#[test]
fn a_malformed_refresh_token_carries_the_well_formed_access_token() {
    let body = r#"{"access_token":"hf_oauth_a.b","refresh_token":"not a token","expires_in":28800,"scope":"gated-repos"}"#;
    assert_eq!(
        parse_tokens(body),
        Err(AnswerError::Bad(Some(Token("hf_oauth_a.b".into()))))
    );
}

#[test]
fn a_missing_refresh_token_carries_the_well_formed_access_token() {
    let body = r#"{"access_token":"hf_oauth_a.b","expires_in":28800,"scope":"gated-repos"}"#;
    assert_eq!(
        parse_tokens(body),
        Err(AnswerError::Bad(Some(Token("hf_oauth_a.b".into()))))
    );
}

#[test]
fn a_refused_answer_with_no_well_formed_token_carries_none() {
    let body = r#"{"access_token":"not a token","refresh_token":"not a token","expires_in":28800,"scope":"gated-repos"}"#;
    assert_eq!(parse_tokens(body), Err(AnswerError::Bad(None)));
}

#[test]
fn a_refused_token_answer_debug_hides_the_token_it_carries() {
    let refused = AnswerError::Bad(Some(Token("hf_oauth_secret.refresh".into())));
    let shown = format!("{refused:?}");
    assert!(
        !shown.contains("hf_oauth_secret"),
        "a Debug shows the token"
    );
    assert!(shown.contains("***"), "a Debug hides the token with ***");
}

#[test]
fn a_refresh_answer_with_a_bad_lifetime_carries_no_token() {
    let held = Token("hf_oauth_held.r".into());
    let body = r#"{"access_token":"hf_oauth_a.b","refresh_token":"hf_oauth_r.c","expires_in":0,"scope":"gated-repos"}"#;
    assert_eq!(
        parse_refresh_tokens(body, &held),
        Err(AnswerError::Bad(None))
    );
}

#[test]
fn a_refused_device_answer_carries_no_token() {
    let body = r#"{"device_code":"dev.code","user_code":"ABCD-EFGH","verification_uri":"https://huggingface.co/device","expires_in":900,"interval":0}"#;
    assert_eq!(parse_device(body), Err(AnswerError::Bad(None)));
}

#[test]
fn a_refresh_answer_with_a_malformed_refresh_token_carries_no_token() {
    let held = Token("hf_oauth_held.r".into());
    let body = r#"{"access_token":"hf_oauth_a.b","refresh_token":"not a token","expires_in":28800,"scope":"gated-repos"}"#;
    assert_eq!(
        parse_refresh_tokens(body, &held),
        Err(AnswerError::Bad(None))
    );
}
