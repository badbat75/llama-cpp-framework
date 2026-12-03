//! The stderr line of a manager `Service` failure (LO2): one line, the
//! message quoted, so no message can forge a second line.

use super::*;

#[test]
fn a_service_failure_line_names_the_verb_and_quotes_the_message() {
    let line = service_failure_line("start", "Unit not found.");
    assert!(line.contains("start"), "{line:?}");
    assert!(
        line.contains(&format!("{:?}", "Unit not found.")),
        "{line:?}"
    );
}

#[test]
fn a_newline_in_the_message_stays_on_one_line() {
    let line = service_failure_line("start", "first\nsecond");
    assert!(!line.contains('\n'), "{line:?}");
    assert!(line.contains(&format!("{:?}", "first\nsecond")), "{line:?}");
}

#[test]
fn a_line_separator_in_the_message_is_escaped() {
    let line = service_failure_line("start", "a\u{2028}b\u{2029}c");
    assert!(
        !line.contains('\u{2028}') && !line.contains('\u{2029}'),
        "{line:?}"
    );
    assert!(
        line.contains(&format!("{:?}", "a\u{2028}b\u{2029}c")),
        "{line:?}"
    );
}
