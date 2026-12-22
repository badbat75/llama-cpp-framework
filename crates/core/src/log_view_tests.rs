use super::*;

/// The shown text of `text` as one string, one line after the other.
fn shown(text: &str, engine: bool) -> String {
    display_lines(text, engine).join("\n")
}

/// LV1: a debug line of an engine log is dropped, its text never shown.
#[test]
fn lv1_a_debug_line_of_the_engine_is_dropped() {
    let text = "0.00.148.546 I srv  kept-before\n\
                0.00.149.000 D srv  request: debug-body-text\n\
                0.00.150.000 I srv  kept-after\n";
    let out = shown(text, true);
    assert!(!out.contains("debug-body-text"), "{out}");
    assert!(out.contains("kept-before"), "{out}");
    assert!(out.contains("kept-after"), "{out}");
}

/// LV1: a debug line the router forwards with its `[<port>] ` prefix is dropped.
#[test]
fn lv1_a_debug_line_with_a_router_port_prefix_is_dropped() {
    let text = "[8580] 0.00.149.000 D srv  request: prefixed-body-text\n\
                [8580] 0.00.150.000 I srv  kept-after\n";
    let out = shown(text, true);
    assert!(!out.contains("prefixed-body-text"), "{out}");
    assert!(out.contains("kept-after"), "{out}");
}

/// LV1: the unprefixed continuation lines of a dropped debug line are dropped
/// too, up to the next prefixed line, which is kept.
#[test]
fn lv1_the_continuation_of_a_dropped_debug_line_is_dropped() {
    let text = "0.00.149.000 D srv  converted request: {\n\
                \x20 \"messages\": [\"continuation-body-text\"]\n\
                }\n\
                0.00.150.000 I srv  kept-after\n";
    let out = shown(text, true);
    assert!(!out.contains("continuation-body-text"), "{out}");
    assert!(out.contains("kept-after"), "{out}");
}

/// LV1: the I, W and E lines of an engine log are kept.
#[test]
fn lv1_info_warning_and_error_lines_are_kept() {
    let text = "0.00.001.000 I srv  info-message\n\
                0.00.002.000 W srv  warn-message\n\
                0.00.003.000 E srv  error-message\n";
    let out = shown(text, true);
    for message in ["info-message", "warn-message", "error-message"] {
        assert!(out.contains(message), "{message} in {out}");
    }
}

/// LV1: a line of a log that is not the engine's is never dropped as debug.
#[test]
fn lv1_a_debug_looking_line_of_another_log_is_kept() {
    let out = shown("0.00.149.000 D srv  kept-when-not-engine\n", false);
    assert!(out.contains("kept-when-not-engine"), "{out}");
}

/// LV1: escape sequences are removed whole, their text kept.
#[test]
fn lv1_escape_sequences_are_stripped() {
    let out = shown(
        "0.00.184.151 \x1b[0;31mE srv  start: colour-text\x1b[0m\n",
        true,
    );
    assert!(out.contains("colour-text"), "{out:?}");
    assert!(!out.contains('\u{1b}'), "{out:?}");
    assert!(!out.contains("[0;31m"), "{out:?}");
}

/// LV1: control characters (here a bell and a NUL) are removed.
#[test]
fn lv1_control_characters_are_removed() {
    let out = shown("0.00.184.151 I srv  ctl\x07-text\x00\n", true);
    assert!(out.contains("ctl-text"), "{out:?}");
    assert!(!out.chars().any(char::is_control), "{out:?}");
}

/// LV1: the userinfo (user and password) of a URL is dropped, host kept.
#[test]
fn lv1_the_userinfo_of_a_url_is_masked() {
    let out = shown(
        "0.00.184.151 I srv  load: https://alice:hunter2@example.com/m.gguf\n",
        true,
    );
    assert!(out.contains("example.com/m.gguf"), "{out}");
    assert!(!out.contains("hunter2"), "{out}");
    assert!(!out.contains("alice"), "{out}");
}

/// LV1: the value of a `token=` parameter is masked.
#[test]
fn lv1_a_token_value_is_masked() {
    let out = shown("0.00.184.151 I srv  load: GET /a?token=abc123\n", true);
    assert!(out.contains("token=***"), "{out}");
    assert!(!out.contains("abc123"), "{out}");
}

/// LV1: the value of an `api_key=` parameter is masked.
#[test]
fn lv1_an_api_key_value_is_masked() {
    let out = shown("0.00.184.151 I srv  load: GET /a?api_key=sek456\n", true);
    assert!(out.contains("api_key=***"), "{out}");
    assert!(!out.contains("sek456"), "{out}");
}

/// LV1: a standalone `key=` parameter is masked: `key=abc` shows no `abc`.
#[test]
fn lv1_a_standalone_key_value_is_masked() {
    let out = shown("0.00.184.151 I srv  load: key=abc\n", true);
    assert!(out.contains("key=***"), "{out}");
    assert!(!out.contains("abc"), "{out}");
}

/// LV1: `size_key=32` stays readable, `_` counting as part of a name (user,
/// 2026-12-11).
#[test]
fn lv1_size_key_is_kept() {
    let out = shown("0.00.184.151 I srv  load: size_key=32\n", true);
    assert!(out.contains("size_key=32"), "{out}");
}

/// LV1: a gateway key text (`pai_<8 hex>_<64 hex>`) is masked whole.
#[test]
fn lv1_a_gateway_key_text_is_masked() {
    let key = format!("pai_1a2b3c4d_{}", "f".repeat(64));
    let out = shown(&format!("0.00.184.151 E gw  request used {key}\n"), true);
    assert!(!out.contains(&key), "{out}");
    assert!(!out.contains(&"f".repeat(64)), "{out}");
}

/// LV1: a bare run of 64 lowercase hex digits is masked.
#[test]
fn lv1_a_64_hex_value_is_masked() {
    let hex = "ab".repeat(32);
    let out = shown(&format!("0.00.184.151 I gw  digest {hex}\n"), true);
    assert!(!out.contains(&hex), "{out}");
}

/// LV1: the value after `Bearer ` is masked.
#[test]
fn lv1_a_bearer_value_is_masked() {
    let out = shown("0.00.184.151 I srv  auth: Bearer tok123\n", true);
    assert!(out.contains("Bearer ***"), "{out}");
    assert!(!out.contains("tok123"), "{out}");
}

/// LV1: the value after `Authorization:` is masked.
#[test]
fn lv1_an_authorization_value_is_masked() {
    let out = shown("0.00.184.151 I srv  auth: Authorization: cred99\n", true);
    assert!(out.contains("Authorization: ***"), "{out}");
    assert!(!out.contains("cred99"), "{out}");
}

/// LV1: a line is cut at 2 048 characters (a 3 000-character line keeps 2 048).
#[test]
fn lv1_a_line_is_cut_at_2048_characters() {
    let line = "x".repeat(3000);
    let out = display_lines(&line, false);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].chars().count(), 2048);
}

/// LV1b (review D1): a body line that starts with digits and a dot is not the
/// next prefix: `1. I think`, `2024 I am` and `3 E x` stay in the dropped body.
#[test]
fn lv1b_body_lines_that_look_like_a_prefix_stay_dropped() {
    let text = "0.00.149.000 D srv  request: body-start\n\
                1. I think lv1b-list-body\n\
                2024 I am lv1b-year-body\n\
                3 E x lv1b-short-body\n\
                0.00.150.000 I srv  kept-after\n";
    let out = shown(text, true);
    for body in ["lv1b-list-body", "lv1b-year-body", "lv1b-short-body"] {
        assert!(!out.contains(body), "{body} in {out}");
    }
    assert!(out.contains("kept-after"), "{out}");
}

/// LV1b (review D1): the router prefix is `[%5d] `, so a padded `[   80] `
/// still ends a dropped debug line, and its debug text is dropped.
#[test]
fn lv1b_a_padded_router_prefix_is_dropped() {
    let text = "[   80] 0.00.149.000 D srv  padded-body-text\n\
                [   80] 0.00.150.000 I srv  kept-after\n";
    let out = shown(text, true);
    assert!(!out.contains("padded-body-text"), "{out}");
    assert!(out.contains("kept-after"), "{out}");
}

/// LV1b (review D2): a debug line with a leading colour escape is dropped, and
/// so is its continuation.
#[test]
fn lv1b_a_coloured_debug_line_is_dropped() {
    let text = "\x1b[32m0.00.149.000 D srv  coloured-body-text\x1b[0m\n\
                \x20 coloured-continuation-text\n\
                0.00.150.000 I srv  kept-after\n";
    let out = shown(text, true);
    assert!(!out.contains("coloured-body-text"), "{out}");
    assert!(!out.contains("coloured-continuation-text"), "{out}");
    assert!(out.contains("kept-after"), "{out}");
}

/// LV1b (review D2): a debug line with a leading control character (here a
/// C1 control, U+0085) is dropped, and so is its continuation.
#[test]
fn lv1b_a_debug_line_after_a_leading_control_is_dropped() {
    let text = "\u{85}0.00.149.000 D srv  control-body-text\n\
                \x20 control-continuation-text\n\
                0.00.150.000 I srv  kept-after\n";
    let out = shown(text, true);
    assert!(!out.contains("control-body-text"), "{out}");
    assert!(!out.contains("control-continuation-text"), "{out}");
    assert!(out.contains("kept-after"), "{out}");
}

/// LV1b (review D2): a debug line with a leading tab is dropped, and so is its
/// continuation.
#[test]
fn lv1b_a_debug_line_after_a_leading_tab_is_dropped() {
    let text = "\t0.00.149.000 D srv  tab-body-text\n\
                \x20 tab-continuation-text\n\
                0.00.150.000 I srv  kept-after\n";
    let out = shown(text, true);
    assert!(!out.contains("tab-body-text"), "{out}");
    assert!(!out.contains("tab-continuation-text"), "{out}");
    assert!(out.contains("kept-after"), "{out}");
}

/// LV1b (review D3): `bearer` and `BEARER` are matched without case, the value
/// after either masked.
#[test]
fn lv1b_bearer_is_matched_without_case() {
    let text = "0.00.184.151 I srv  auth: bearer lowTok1\n\
                0.00.184.152 I srv  auth: BEARER UpTok2\n";
    let out = shown(text, true);
    assert!(!out.contains("lowTok1"), "{out}");
    assert!(!out.contains("UpTok2"), "{out}");
    assert!(out.contains("***"), "{out}");
}

/// LV1b (review D3): `authorization:` is matched without case.
#[test]
fn lv1b_authorization_header_is_matched_without_case() {
    let out = shown("0.00.184.151 I srv  auth: authorization: lowCred3\n", true);
    assert!(!out.contains("lowCred3"), "{out}");
    assert!(out.contains("***"), "{out}");
}

/// LV1b (review D3): the JSON form `"authorization":"<value>"` has its value
/// masked.
#[test]
fn lv1b_json_authorization_value_is_masked() {
    let out = shown(
        "0.00.184.151 I srv  body: {\"authorization\":\"jsonCred4\"}\n",
        true,
    );
    assert!(!out.contains("jsonCred4"), "{out}");
    assert!(out.contains("***"), "{out}");
    assert!(out.contains("{\"authorization\":\"***\"}"), "{out}");
}

/// LV1b (coordinator): a 64-hex run in upper case is masked too.
#[test]
fn lv1b_an_upper_case_64_hex_value_is_masked() {
    let hex = "AB".repeat(32);
    let out = shown(&format!("0.00.184.151 I gw  digest {hex}\n"), true);
    assert!(!out.contains(&hex), "{out}");
}

/// LV1b (coordinator): the named secrets `access_token=`, `refresh_token=`,
/// `hf_token=`, `client_secret=` and `password=` are masked: the `_` before a
/// name must not stop `token=` masking.
#[test]
fn lv1b_named_secret_parameters_are_masked() {
    let names = [
        ("access_token", "accTokV1"),
        ("refresh_token", "refTokV2"),
        ("hf_token", "hfTokV3"),
        ("client_secret", "cliSecV4"),
        ("password", "pwdV5"),
    ];
    for (name, value) in names {
        let out = shown(
            &format!("0.00.184.151 I srv  load: ?{name}={value}\n"),
            true,
        );
        assert!(!out.contains(value), "{name} in {out}");
    }
}

/// LV1b (coordinator): a line of more than 2 048 non-ASCII characters gives
/// exactly 2 048 characters, without a panic on a character boundary.
#[test]
fn lv1b_a_non_ascii_line_is_cut_at_2048_characters() {
    let line = "é".repeat(3000);
    let out = display_lines(&line, false);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].chars().count(), 2048);
}

/// LV1b (coordinator): a secret split by an inserted ESC or control character
/// is still masked once the escape and the control are removed.
#[test]
fn lv1b_a_secret_split_by_an_escape_or_control_is_masked() {
    let text = "0.00.184.151 I srv  load: ?to\x1b[0mken=escSecV6\n\
                0.00.184.152 I srv  load: ?pass\x07word=ctlSecV7\n";
    let out = shown(text, true);
    assert!(!out.contains("escSecV6"), "{out}");
    assert!(!out.contains("ctlSecV7"), "{out}");
}

/// LV1c (coordinator): the JSON form of `Authorization` with a space after its
/// colon: the value is masked, the name kept.
#[test]
fn lv1c_json_authorization_with_a_space_after_the_colon_is_masked() {
    let out = shown(
        "0.00.184.151 I srv  body: {\"Authorization\": \"Basic dXNlcjpwdw==\"}\n",
        true,
    );
    assert!(!out.contains("dXNlcjpwdw=="), "{out}");
    assert!(out.contains("\"Authorization\""), "{out}");
    assert!(out.contains("***"), "{out}");
}

/// LV1c (coordinator): the single-quoted form `'authorization': 'value'` is
/// masked, the name kept.
#[test]
fn lv1c_single_quoted_authorization_is_masked() {
    let out = shown(
        "0.00.184.151 I srv  body: {'authorization': 'sqTokV8'}\n",
        true,
    );
    assert!(!out.contains("sqTokV8"), "{out}");
    assert!(out.contains("'authorization'"), "{out}");
    assert!(out.contains("***"), "{out}");
}

/// LV1c (coordinator): a space between the name and its colon
/// (`"authorization" : "value"`) is masked, the name kept.
#[test]
fn lv1c_authorization_with_a_space_before_the_colon_is_masked() {
    let out = shown(
        "0.00.184.151 I srv  body: {\"authorization\" : \"spcTokV9\"}\n",
        true,
    );
    assert!(!out.contains("spcTokV9"), "{out}");
    assert!(out.contains("\"authorization\""), "{out}");
    assert!(out.contains("***"), "{out}");
}

/// LV1c (coordinator): a line of about 512 KiB of `bearer x ` is masked within
/// one second, and its shown text is at most 2 048 characters. The bound is
/// generous: the quadratic scan this pins takes far longer on a long line.
#[test]
fn lv1c_a_long_bearer_line_is_masked_within_a_second() {
    let line = "bearer x ".repeat(512 * 1024 / 9);
    let started = std::time::Instant::now();
    let out = display_lines(&line, false);
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(1), "took {took:?}");
    assert_eq!(out.len(), 1);
    assert!(
        out[0].chars().count() <= 2048,
        "{} chars",
        out[0].chars().count()
    );
    assert!(!out[0].contains("bearer x"), "{}", out[0]);
}

/// LV1c (coordinator): a line of about 512 KiB of `"authorization":"x"` is
/// masked within one second, and its shown text is at most 2 048 characters.
#[test]
fn lv1c_a_long_json_authorization_line_is_masked_within_a_second() {
    let line = "\"authorization\":\"x\"".repeat(512 * 1024 / 19);
    let started = std::time::Instant::now();
    let out = display_lines(&line, false);
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(1), "took {took:?}");
    assert_eq!(out.len(), 1);
    assert!(
        out[0].chars().count() <= 2048,
        "{} chars",
        out[0].chars().count()
    );
    assert!(!out[0].contains("\"x\""), "{}", out[0]);
}

/// LV1c (coordinator): two secret parameters with no space between them
/// (`token=a&key=b`) are both masked.
#[test]
fn lv1c_adjacent_secret_parameters_are_both_masked() {
    let out = shown(
        "0.00.184.151 I srv  load: token=adjSecA1&key=adjSecB2\n",
        true,
    );
    assert!(!out.contains("adjSecA1"), "{out}");
    assert!(!out.contains("adjSecB2"), "{out}");
}

/// LV1c (coordinator): a gateway key text between multibyte characters is
/// masked whole, the characters around it kept.
#[test]
fn lv1c_a_gateway_key_next_to_multibyte_characters_is_masked() {
    let key = format!("pai_1a2b3c4d_{}", "f".repeat(64));
    let out = shown(&format!("0.00.184.151 I gw  key é{key}é ok\n"), true);
    assert!(!out.contains(&key), "{out}");
    assert!(out.contains("é***é ok"), "{out}");
}

/// LV1d: a JSON value with an escaped quote is masked to its real closing
/// quote, the text after it kept.
#[test]
fn lv1d_an_escaped_quote_does_not_end_the_masked_value() {
    let out = shown(
        "0.00.184.151 I srv  body: {\"Authorization\": \"tok\\\"LEAKone LEAKtwo\", \"next\": \"kept\"}\n",
        true,
    );
    assert!(!out.contains("LEAKone"), "{out}");
    assert!(!out.contains("LEAKtwo"), "{out}");
    assert!(out.contains("\"Authorization\""), "{out}");
    assert!(out.contains("\"next\": \"kept\""), "{out}");
}

/// LV1d: an escaped backslash before a quote does not escape it: the value
/// ends there.
#[test]
fn lv1d_an_escaped_backslash_before_the_quote_ends_the_value() {
    let out = shown(
        "0.00.184.151 I srv  body: {\"Authorization\": \"LEAKthree\\\\\", \"next\": \"kept\"}\n",
        true,
    );
    assert!(!out.contains("LEAKthree"), "{out}");
    assert!(out.contains("\"next\": \"kept\""), "{out}");
}

/// LV1d: an unquoted JSON value is masked up to the next `,`, `}` or
/// whitespace, the name and the text after it kept.
#[test]
fn lv1d_an_unquoted_json_value_is_masked() {
    let cases = [
        (
            "{\"api_key\": LEAKfour, \"model\": \"m\"}",
            "\"model\": \"m\"",
        ),
        ("{\"token\":LEAKfive}", "\"token\""),
        ("{\"api_key\": LEAKsix rest-kept", "rest-kept"),
        ("{\"token\": LEAKseven}", "}"),
    ];
    for (body, kept) in cases {
        let out = shown(&format!("0.00.184.151 I srv  body: {body}\n"), true);
        assert!(!out.contains("LEAK"), "{body} -> {out}");
        assert!(out.contains(kept), "{body} -> {out}");
    }
}

/// LV1d: an unclosed value is masked to the end of the line, the text before
/// it kept.
#[test]
fn lv1d_an_unclosed_value_is_masked_to_the_end_of_the_line() {
    let out = shown(
        "0.00.184.151 I srv  body: before-kept {\"Authorization\": \"LEAKeight and more LEAKnine\n",
        true,
    );
    assert!(!out.contains("LEAK"), "{out}");
    assert!(out.contains("before-kept"), "{out}");
    assert!(out.contains("\"Authorization\""), "{out}");
}

/// LV1d: quotes of both kinds in one line: a single-quoted value holding a
/// double quote ends at its single quote, a double-quoted one holding a
/// single quote at its double quote.
#[test]
fn lv1d_mixed_quotes_end_each_value_at_its_own_kind() {
    let out = shown(
        "0.00.184.151 I srv  body: {'authorization': 'LEAKten\"LEAKeleven', \"Authorization\": \"LEAKtwelve'LEAKthirteen\", \"next\": \"kept\"}\n",
        true,
    );
    assert!(!out.contains("LEAK"), "{out}");
    assert!(out.contains("\"next\": \"kept\""), "{out}");
}

/// LV1d: a tab between the name and its colon is masked like a space.
#[test]
fn lv1d_a_tab_before_the_colon_is_masked() {
    let out = shown(
        "0.00.184.151 I srv  body: {\"Authorization\"\t:\t\"LEAKfourteen\", \"next\": \"kept\"}\n",
        true,
    );
    assert!(!out.contains("LEAKfourteen"), "{out}");
    assert!(out.contains("\"Authorization\""), "{out}");
    assert!(out.contains("\"next\": \"kept\""), "{out}");
}

/// LV1d: a 1 MiB line of secret-name fragments of every shape (escaped,
/// unquoted, unclosed) is masked within a generous bound: the masking stays
/// linear.
#[test]
fn lv1d_a_1_mib_line_of_key_fragments_is_masked_within_a_bound() {
    let fragments = [
        "\"api_key\":\"x\\\"y\",".repeat(1024 * 1024 / 16),
        "\"token\":abc,".repeat(1024 * 1024 / 12),
        "\"authorization\":\"a\\\"b".repeat(1024 * 1024 / 20),
        "\"api_key\":\"".repeat(1024 * 1024 / 11),
        "\\\"token\\\": \\\"a\\\\\\\"b,".repeat(1024 * 1024 / 18),
        "\\\"token\\\": 12,".repeat(1024 * 1024 / 14),
    ];
    for line in fragments {
        let started = std::time::Instant::now();
        let out = display_lines(&line, false);
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(5), "took {took:?}");
        assert_eq!(out.len(), 1);
        assert!(out[0].chars().count() <= 2048);
    }
}

/// 13f, 10: a 1 MiB line flooding the URL and the object or list scans is
/// masked within the same bound.
#[test]
fn s13f_a_1_mib_line_of_urls_and_brackets_is_masked_within_a_bound() {
    let fragments = [
        "://".repeat(1024 * 1024 / 3),
        "://a:x/".repeat(1024 * 1024 / 7),
        "\"token\":[".repeat(1024 * 1024 / 9),
        "\"token\":{\"a\":\"[\"},".repeat(1024 * 1024 / 18),
        format!("\\\"token\\\": [{}", "\\\"".repeat(1024 * 1024 / 2)),
    ];
    for line in fragments {
        let started = std::time::Instant::now();
        let out = display_lines(&line, false);
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(5), "took {took:?}");
        assert_eq!(out.len(), 1);
        assert!(out[0].chars().count() <= 2048);
    }
}

/// LV1e: `mask_secrets` on one line, the guards of the JSON form.
#[test]
fn lv1e_a_json_api_key_is_masked_and_the_next_pair_kept() {
    let out = mask_secrets("{\"api_key\": \"LEAK\", \"next\": \"kept\"}");
    assert!(!out.contains("LEAK"), "{out}");
    assert!(out.contains("***"), "{out}");
    assert!(out.contains("\"next\": \"kept\""), "{out}");
}

#[test]
fn lv1e_a_single_quoted_value_with_an_escaped_quote_is_masked() {
    let out = mask_secrets("{'token': 'a\\'LEAK'}");
    assert!(!out.contains("LEAK"), "{out}");
    assert!(out.contains("***"), "{out}");
}

#[test]
fn lv1e_an_unclosed_quoted_value_is_masked_to_the_end_of_the_line() {
    let out = mask_secrets("before-kept \"password\": \"LEAK and more");
    assert!(!out.contains("LEAK"), "{out}");
    assert!(!out.contains("more"), "{out}");
    assert!(out.starts_with("before-kept "), "{out}");
}

#[test]
fn lv1e_a_value_ending_in_an_escaped_backslash_ends_there() {
    let out = mask_secrets("{\"api_key\": \"x\\\\\", \"k\": \"kept\"}");
    assert!(!out.contains("x\\"), "{out}");
    assert!(out.contains("\"k\": \"kept\""), "{out}");
}

#[test]
fn lv1e_an_empty_json_value_is_masked_like_an_empty_parameter() {
    assert!(mask_secrets("token=").ends_with("***"));
    let closed = mask_secrets("{\"token\":}");
    assert!(closed.contains("***"), "{closed}");
    assert!(closed.ends_with('}'), "{closed}");
    let at_end = mask_secrets("{\"token\":");
    assert!(at_end.ends_with("***"), "{at_end}");
}

#[test]
fn lv1e_a_secret_name_inside_a_word_is_kept_in_the_json_form() {
    for line in ["{\"size_key\": 5}", "{\"monkey\": \"x\"}"] {
        assert_eq!(mask_secrets(line), line);
    }
}

#[test]
fn lv1e_a_secret_name_inside_a_word_is_kept_in_the_escaped_form() {
    for line in ["{\\\"size_key\\\": 5}", "{\\\"monkey\\\": \\\"x\\\"}"] {
        assert_eq!(mask_secrets(line), line);
    }
}

/// LV1e: a log line that is itself a JSON string escapes its quotes.
#[test]
fn lv1e_an_escaped_quoted_json_value_is_masked_and_the_rest_kept() {
    let out = mask_secrets("{\\\"token\\\": \\\"LEAK\\\", \\\"n\\\": \\\"kept\\\"}");
    assert!(!out.contains("LEAK"), "{out}");
    assert!(out.contains("***"), "{out}");
    assert!(out.contains("\\\"n\\\": \\\"kept\\\""), "{out}");
}

#[test]
fn lv1e_an_escaped_unquoted_json_value_is_masked() {
    let out = mask_secrets("{\\\"token\\\": 123, \\\"n\\\": 7}");
    assert!(!out.contains("123"), "{out}");
    assert!(out.contains("***"), "{out}");
    assert!(out.contains("\\\"n\\\": 7"), "{out}");
}

/// Asserts, for every case of a table, that no `FAKE` text survives and that
/// every `kept` text does; all the failing cases are reported together.
fn assert_masked(cases: &[(&str, &[&str])]) {
    let mut bad = Vec::new();
    for (line, kept) in cases {
        let out = shown(line, false);
        if out.contains("FAKE") || kept.iter().any(|k| !out.contains(k)) {
            bad.push(format!("{line}  ->  {out}"));
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

/// 13f: a URL password holding `/`, `?`, `#` (and `@`) is dropped with the user.
#[test]
fn s13f_a_url_password_with_delimiters_is_masked() {
    assert_masked(&[
        (
            "load https://FAKEu:FAKEa/FAKEb@example.com/m.gguf ok",
            &["https://", "example.com/m.gguf ok"],
        ),
        (
            "load https://FAKEu:FAKEa?FAKEb@example.com/m.gguf",
            &["example.com/m.gguf"],
        ),
        (
            "load https://FAKEu:FAKEa#FAKEb@example.com/m.gguf",
            &["example.com/m.gguf"],
        ),
        (
            "load scheme://FAKEu:FAKEpa/FAKEss?FAKEw#FAKEd@host/path",
            &["scheme://", "host/path"],
        ),
        (
            "load https://FAKEu:FAKEa@FAKEb/FAKEc@example.com:8443/m",
            &["example.com:8443/m"],
        ),
        ("load https://u:FAKEa]/FAKEb@h/x", &["load https://", "h/x"]),
        (
            r#"{"url":"http://u:FAKEa@host:8080","path":"/a","mail":"bob@x.org","n":1}"#,
            &[r#""url":"http://host:8080","path":"/a","mail":"bob@x.org","n":1}"#],
        ),
        (
            r#"{"url":"http://u:FAKEa/FAKEb@host","path":"/a","mail":"bob@x.org","n":1}"#,
            &[r#""url":"http://host","path":"/a","mail":"bob@x.org","n":1}"#],
        ),
    ]);
}

/// 13f: an escaped quote inside an escaped JSON value does not end it, and the
/// header name `x-api-key` is a secret key in JSON too.
#[test]
fn s13f_a_json_secret_is_masked_whole() {
    assert_masked(&[
        (r#"{"token":"FAKEa\"FAKEb", "n": 7}"#, &[r#""n": 7"#]),
        (r#"{"api_key": "FAKEa FAKEb", "n": 7}"#, &[r#""n": 7"#]),
        (r#"{"password":"FAKEa\\\"FAKEb"}"#, &["password"]),
        (
            r#"{\"token\": \"FAKEa\\\"FAKEb\", \"n\": 7}"#,
            &[r#"\"n\": 7"#],
        ),
        (r#"{"x-api-key": "FAKEa", "n": 7}"#, &[r#""n": 7"#]),
    ]);
}

/// 13f: an `Authorization` header of any scheme and an `X-Api-Key` header.
#[test]
fn s13f_an_auth_header_is_masked() {
    assert_masked(&[
        ("hdr Authorization: Bearer FAKEa", &["hdr Authorization:"]),
        ("hdr Authorization: Basic FAKEa==", &["hdr Authorization:"]),
        (
            "hdr Proxy-Authorization: Digest username=\"FAKEa\", response=\"FAKEb\"",
            &["hdr Proxy-Authorization:"],
        ),
        ("hdr X-Api-Key: FAKEa", &["hdr X-Api-Key:"]),
        ("hdr x-api-key:FAKEa", &["hdr x-api-key:"]),
        (
            r#"{"Authorization": ["Basic FAKEa"], "n": 7}"#,
            &[r#""n": 7"#],
        ),
    ]);
}

/// Step 10: an object or list value of a secret key is masked whole, not up to
/// its first separator; an unclosed one to the end of the line.
#[test]
fn s10_an_object_or_list_value_of_a_secret_key_is_masked() {
    assert_masked(&[
        (r#"{"token": ["FAKEa", "FAKEb"], "n": 7}"#, &[r#""n": 7"#]),
        (
            r#"{"password": {"old": "FAKEa", "new": "FAKEb"}, "n": 7}"#,
            &[r#""n": 7"#],
        ),
        (
            r#"{"api_key": {"a": {"b": 1}, "c": "FAKEa"}, "n": 7}"#,
            &[r#""n": 7"#],
        ),
        (r#"{"token": ["x]", "FAKEa"], "n": 7}"#, &[r#""n": 7"#]),
        (
            r#"{\"token\": [\"FAKEa\", \"FAKEb\"], \"n\": 7}"#,
            &[r#"\"n\": 7"#],
        ),
        (r#"before {"token": ["FAKEa", "FAKEb""#, &["before "]),
    ]);
}

/// 13f, 10: ordinary lines stay whole.
#[test]
fn s13f_ordinary_lines_stay_whole() {
    let lines = [
        "GET http://example.com/a/b?c=d#e done",
        "GET http://example.com/users/bob@example.org",
        "GET http://example.com:8580/a@b?to=bob@example.org#c@d",
        "GET http://[::1]:8580/a@b",
        r#"{"url":"http://host:8080","path":"/a","mail":"bob@x.org","n":1}"#,
        r#"{"url":"http://host","path":"/a","mail":"bob@x.org","n":1}"#,
        "GET https://example.com/m.gguf for bob@example.org",
        "prompt eval time =     123.45 ms /    12 tokens (   10.29 ms per token,    97.20 tokens per second)",
        "       eval time =    1000.00 ms /   100 tokens (   10.00 ms per token,   100.00 tokens per second)",
        "slot print_timing: id  0 | task 0 | n_tokens = 12, t/s = 97.20",
        r#"{"tokens": 12, "n_tokens": [1, 2], "usage": {"prompt_tokens": 3}}"#,
        "llama_model_loader: - tensor    0: token_embd.weight q8_0 [  4096, 151936 ]",
    ];
    let changed: Vec<String> = lines
        .iter()
        .map(|line| (line, shown(line, false)))
        .filter(|(line, out)| **line != out.as_str())
        .map(|(line, out)| format!("{line}  ->  {out}"))
        .collect();
    assert!(changed.is_empty(), "\n{}", changed.join("\n"));
}
