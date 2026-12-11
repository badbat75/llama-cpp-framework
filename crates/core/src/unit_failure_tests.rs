use super::*;

/// The journal of an instance whose bind failed (2026-12-11, `journalctl -o cat`):
/// the `W` lines before the bind line are not errors, the `E` of the bind line
/// comes first, and the `exiting due to` line that follows is an `E` too.
const JOURNAL: &str = "\
0.00.148.546 I cmn  common_param: system_info: n_threads = 12 (n_threads_batch = 12)
0.00.184.103 W srv  server_setup: security: no API key is set and CORS allows all origins
0.00.184.111 W srv  server_setup: security: router mode enabled - do not expose to untrusted environments
0.00.184.151 E srv         start: couldn't bind HTTP server socket, hostname: ::, port: 8580
0.00.184.153 I srv    operator(): operator(): cleaning up before exit...
0.00.184.210 E srv  server_run_r: exiting due to HTTP server error
";

const BIND: &str = "couldn't bind HTTP server socket, hostname: ::, port: 8580";

fn failed(result: &str, status: i32, code: i32) -> UnitFailure {
    UnitFailure {
        result: result.to_string(),
        status,
        code,
        line: None,
    }
}

/// BLs3: the first `E` line of the journal text is the bind failure, not the
/// `exiting due to` line after it, and the warnings before it are not errors.
#[test]
fn bls3_the_first_error_line_is_the_bind_failure() {
    let line = first_error_line(JOURNAL).expect("an E line");
    assert!(line.contains(BIND), "{line}");
    assert!(!line.contains("exiting due to"), "{line}");
}

/// BLs3: the error line loses its timestamp and its level, keeping the
/// module name llama-server printed before the message.
#[test]
fn bls3_the_error_line_loses_its_timestamp_and_level() {
    let line = first_error_line(JOURNAL).expect("an E line");
    assert!(line.starts_with("srv"), "{line}");
    assert!(!line.starts_with("0.00"), "{line}");
    assert!(!line.contains("0.00.184.151"), "{line}");
}

/// BLs3: a text with no `E` line, or none at all, has no error line: the
/// reason then falls back to the unit's result.
#[test]
fn bls3_a_text_with_no_error_line_has_none() {
    let warnings_only = "0.00.184.103 W srv  server_setup: security: no API key\n\
                         0.00.184.153 I srv    operator(): cleaning up before exit...\n";
    assert_eq!(first_error_line(warnings_only), None);
    assert_eq!(first_error_line(""), None);
}

/// BLs3: the level is the `E` of the line, not the letter E inside a message.
#[test]
fn bls3_an_e_inside_a_message_is_not_an_error_level() {
    assert_eq!(
        first_error_line("0.00.001.000 I load_tensors: model E8 block layout\n"),
        None
    );
}

/// BLs3: an error line carrying colour codes (llama.cpp colours its level
/// on a terminal) reads without the escape sequences, whole, not only their
/// escape byte.
#[test]
fn bls3_the_error_line_loses_its_escape_sequences() {
    let text = "0.00.184.151 \x1b[0;31mE srv  start: couldn't bind HTTP server socket\x1b[0m\n";
    let line = first_error_line(text).expect("an E line");
    assert!(line.contains("couldn't bind HTTP server socket"), "{line}");
    assert!(!line.contains('\u{1b}'), "{line:?}");
    assert!(!line.contains("[0;31m"), "{line:?}");
    assert!(!line.contains("[0m"), "{line:?}");
}

/// BLs3: an error line is cut at 300 characters, so a long one cannot
/// flood the answer.
#[test]
fn bls3_the_error_line_is_capped_at_300_characters() {
    let long = "x".repeat(400);
    let text = format!("0.00.184.151 E srv  start: {long}\n");
    let line = first_error_line(&text).expect("an E line");
    assert!(
        line.chars().count() <= 300,
        "{} characters",
        line.chars().count()
    );
    assert!(line.starts_with("srv"), "{line}");
}

/// BLs3: a failed run with an error line reads the line, whatever its result.
#[test]
fn bls3_a_failed_run_with_an_error_line_reads_the_line() {
    let failure = UnitFailure {
        line: Some(BIND.to_string()),
        ..failed("exit-code", 1, 1)
    };
    assert_eq!(
        failure_reason(&failure),
        FailureReason::Line(BIND.to_string())
    );
}

/// BLs3: `exit-code` with no line reads the key with the exit status.
#[test]
fn bls3_an_exit_code_with_no_line_reads_the_exit_code_key() {
    assert_eq!(
        failure_reason(&failed("exit-code", 1, 1)),
        FailureReason::Keyed {
            key: "instance-failed-exit-code",
            args: vec!["1".to_string()],
        }
    );
}

/// BLs3 (assumed): `signal` with no line reads the signal key, the signal
/// number (ExecMainStatus, 9 for SIGKILL) among its arguments.
#[test]
fn bls3_a_signal_with_no_line_reads_the_signal_key() {
    let FailureReason::Keyed { key, args } = failure_reason(&failed("signal", 9, 2)) else {
        panic!("a keyed reason");
    };
    assert_eq!(key, "instance-failed-signal");
    assert_eq!(args, vec!["9".to_string()]);
}

/// BLs3: `timeout` with no line reads the timeout key, no argument.
#[test]
fn bls3_a_timeout_with_no_line_reads_the_timeout_key() {
    assert_eq!(
        failure_reason(&failed("timeout", 0, 0)),
        FailureReason::Keyed {
            key: "instance-failed-timeout",
            args: vec![],
        }
    );
}

/// BLs3: any other result (`start-limit-hit`, `oom-kill`, `core-dump`, ...)
/// reads the other key with the result as its argument.
#[test]
fn bls3_another_result_reads_the_other_key_with_the_result() {
    for result in ["start-limit-hit", "oom-kill", "core-dump", "watchdog"] {
        assert_eq!(
            failure_reason(&failed(result, 0, 0)),
            FailureReason::Keyed {
                key: "instance-failed-other",
                args: vec![result.to_string()],
            },
            "{result}"
        );
    }
}

/// BLs3 (brief 1): an `E` line whose message cleans to nothing (only an escape
/// sequence here) is no answer: the first error line with text is the one read.
#[test]
fn bls3_1_an_error_line_that_cleans_to_empty_is_skipped() {
    let text = "0.00.001.000 E \x1b[0m\n0.00.002.000 E srv  start: couldn't bind\n";
    assert_eq!(
        first_error_line(text).as_deref(),
        Some("srv  start: couldn't bind")
    );
}

/// BLs3 (brief 2): an unterminated `ESC [` ends at its line: the scan does not
/// run on into the next line, so that line's `E` level is still read.
#[test]
fn bls3_2_an_unterminated_csi_does_not_swallow_the_next_line() {
    let text = "0.00.001.000 W srv  \x1b[0;31\n0.00.002.000 E srv  start: real\n";
    assert_eq!(first_error_line(text).as_deref(), Some("srv  start: real"));
}

/// BLs3 (brief 2): a two-byte escape (`ESC` and one byte, here `ESC =`) is
/// removed whole, and the line's level is still read after it.
#[test]
fn bls3_2_a_two_byte_escape_is_removed() {
    let text = "0.00.184.151 \x1b=E srv  start: real\n";
    assert_eq!(first_error_line(text).as_deref(), Some("srv  start: real"));
}

/// BLs3 (brief 3): the cap counts characters: 400 two-byte `é` are kept to
/// 300 characters (600 bytes), not cut at 300 bytes.
#[test]
fn bls3_3_the_cap_counts_characters_not_bytes() {
    let text = format!("0.00.184.151 E {}\n", "é".repeat(400));
    let line = first_error_line(&text).expect("an E line");
    assert_eq!(line.chars().count(), 300);
    assert!(line.chars().all(|c| c == 'é'), "{line}");
}

/// BLs3 (brief 4): the userinfo (user and password) of a URL in the line is
/// dropped, the scheme and host kept.
#[test]
fn bls3_4_the_userinfo_of_a_url_is_dropped() {
    let text = "0.00.184.151 E srv  load: fetching https://alice:hunter2@example.com/m.gguf\n";
    let line = first_error_line(text).expect("an E line");
    assert!(line.contains("https://example.com/m.gguf"), "{line}");
    assert!(!line.contains("hunter2"), "{line}");
    assert!(!line.contains("alice"), "{line}");
}

/// BLs3 (brief 4): the values of `token=`, `key=` and `api_key=` query
/// parameters are masked, the other parameters kept.
#[test]
fn bls3_4_secret_query_values_are_masked() {
    let text = "0.00.184.151 E srv  load: GET https://example.com/a?token=abc123&key=xyz789&api_key=sek456&page=2\n";
    let line = first_error_line(text).expect("an E line");
    assert!(line.contains("token=***"), "{line}");
    assert!(line.contains("key=***"), "{line}");
    assert!(line.contains("api_key=***"), "{line}");
    assert!(line.contains("page=2"), "{line}");
    for secret in ["abc123", "xyz789", "sek456"] {
        assert!(!line.contains(secret), "{line}");
    }
}

/// BLs3 (reviewer): a parameter whose name merely ends in a secret name is
/// not a secret: `monkey=`, `turkey=` and `hotkey=` keep their values.
#[test]
fn bls3_8_a_name_ending_in_a_secret_name_is_kept() {
    let text = "0.00.184.151 E srv  load: monkey=1 turkey=2 hotkey=3\n";
    assert_eq!(
        first_error_line(text).as_deref(),
        Some("srv  load: monkey=1 turkey=2 hotkey=3")
    );
}

/// BLs3 (reviewer): the secret names are masked wherever they start a
/// parameter: after a space, after `?`, after `&`, at the line's start of a
/// word, and as the `api_key` name. Guards the lookalike fix against
/// over-masking nothing and under-masking these.
#[test]
fn bls3_8_the_secret_names_are_masked_at_every_position() {
    let text = "0.00.184.151 E srv  load: key=x ?key=x &key=x key=x api_key=x\n";
    assert_eq!(
        first_error_line(text).as_deref(),
        Some("srv  load: key=*** ?key=*** &key=*** key=*** api_key=***")
    );
}

/// BLs3 (reviewer): secret parameter names match case-insensitively, and the
/// name keeps the casing it was written with (`TOKEN=***`).
#[test]
fn bls3_9_secret_names_match_case_insensitively() {
    let text = "0.00.184.151 E srv  load: Token=abc TOKEN=abc API_KEY=abc Key=abc\n";
    assert_eq!(
        first_error_line(text).as_deref(),
        Some("srv  load: Token=*** TOKEN=*** API_KEY=*** Key=***")
    );
}

/// BLs3 (reviewer): a lone ESC right before a newline does not swallow the
/// newline: the line after it is still read, and its error found. Layout as
/// the other BLs3 fixtures (timestamp, then level).
#[test]
fn bls3_10_a_lone_escape_before_a_newline_keeps_the_next_line() {
    let text = "0.00.000.000 W srv  warn\x1b\n0.00.000.001 E srv  real\n";
    assert_eq!(first_error_line(text).as_deref(), Some("srv  real"));
}

/// BLs3 (reviewer): a password containing `@` is dropped whole: the userinfo
/// ends at the last `@` of the authority, so no part of the password stays.
#[test]
fn bls3_11_the_userinfo_ends_at_the_last_at_sign() {
    let text = "0.00.184.151 E srv  load: https://user:p@ss@host/m.gguf\n";
    assert_eq!(
        first_error_line(text).as_deref(),
        Some("srv  load: https://host/m.gguf")
    );
}

/// LV1 (shared masking): a `size_key=` parameter is no secret: `_` counts as part
/// of a name, so llama-server's `size_key=32` stays readable in the failure line.
#[test]
fn lv1_bls3_the_failure_line_keeps_size_key() {
    let line =
        first_error_line("0.00.184.151 E srv  load: size_key=32 too small\n").expect("an E line");
    assert!(line.contains("size_key=32"), "{line}");
}
