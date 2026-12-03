//! M5a: the bff's POST config (`bff_curl_post_config`). Failure path first.
//! The config is text: the caller pipes it on stdin, so no argv is asserted.

use super::*;

const FORM: &str = "application/x-www-form-urlencoded";

#[test]
fn post_url_with_a_control_character_is_refused() {
    let url = "https://huggingface.co/oauth/token\nurl = \"https://evil.example/\"";
    assert!(bff_curl_post_config(url, &[], FORM).is_err());
}

#[test]
fn post_body_is_percent_encoded_on_one_data_raw_line() {
    let config = bff_curl_post_config(
        "https://huggingface.co/oauth/token",
        &[("device_code", "a b&c\"d")],
        FORM,
    )
    .expect("a valid post config");
    assert!(
        config
            .lines()
            .any(|l| l == r#"data-raw = "device_code=a%20b%26c%22d""#),
        "the body rides one data-raw line, values encoded: {config}"
    );
}

#[test]
fn post_config_is_https_only_and_names_no_redirect() {
    let config = bff_curl_post_config(
        "https://huggingface.co/oauth/token",
        &[("client_id", "abc-123")],
        FORM,
    )
    .expect("a valid post config");
    assert!(
        config.lines().any(|l| l == r#"proto = "=https""#),
        "the bff's fixed profile: https only: {config}"
    );
    assert!(
        !config.to_ascii_lowercase().contains("location"),
        "no redirect is followed: {config}"
    );
}

#[test]
fn post_config_carries_the_content_type_header() {
    let config = bff_curl_post_config(
        "https://huggingface.co/oauth/token",
        &[("client_id", "abc-123")],
        FORM,
    )
    .expect("a valid post config");
    assert!(
        config
            .lines()
            .any(|l| l == format!(r#"header = "Content-Type: {FORM}""#)),
        "the form content type rides a header: {config}"
    );
}

// ── Review M5a: the body's encoding ──────────────────────────────────────

fn data_raw(config: &str) -> Option<String> {
    config
        .lines()
        .find_map(|l| l.strip_prefix("data-raw = "))
        .map(str::to_string)
}

#[test]
fn post_two_pairs_are_joined_with_an_ampersand() {
    let config = bff_curl_post_config(
        "https://huggingface.co/oauth/token",
        &[("a", "1"), ("b", "2")],
        FORM,
    )
    .expect("a valid post config");
    assert_eq!(data_raw(&config).as_deref(), Some(r#""a=1&b=2""#));
}

#[test]
fn post_multi_byte_value_is_percent_encoded_byte_by_byte() {
    let config = bff_curl_post_config("https://huggingface.co/oauth/token", &[("k", "é")], FORM)
        .expect("a valid post config");
    assert_eq!(data_raw(&config).as_deref(), Some(r#""k=%C3%A9""#));
}

#[test]
fn post_key_that_needs_encoding_is_encoded() {
    let config = bff_curl_post_config("https://huggingface.co/oauth/token", &[("a b", "1")], FORM)
        .expect("a valid post config");
    assert_eq!(data_raw(&config).as_deref(), Some(r#""a%20b=1""#));
}
