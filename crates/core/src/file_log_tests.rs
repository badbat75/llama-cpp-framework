//! ST1 (ARCHITECTURE.md, "The observer on Windows", (5b)): the stamp of an engine's log line.

use super::*;

#[test]
fn st1_a_stamp_reads_back_to_the_same_microsecond() {
    for (at_us, text) in [
        (0, "1970-01-01T00:00:00.000000Z"),
        (1_798_282_907_123_456, "2026-12-26T11:01:47.123456Z"),
        (1_798_282_907_000_007, "2026-12-26T11:01:47.000007Z"),
        (1_835_481_599_999_999, "2028-02-29T23:59:59.999999Z"),
    ] {
        assert_eq!(stamp_text(at_us).as_deref(), Some(text), "{at_us}");
        assert_eq!(stamp_us(text), Some(at_us), "{text}");
    }
}

#[test]
fn st1_a_wrong_stamp_is_none() {
    for wrong in [
        "",
        "2026-12-26T11:01:47Z",
        "2026-12-26T11:01:47.12345Z",
        "2026-12-26T11:01:47.1234567Z",
        "2026-12-26T11:01:47.123456",
        "2026-12-26T11:01:47.123456Z ",
        "2026-12-26 11:01:47.123456Z",
        "2026-13-01T11:01:47.123456Z",
        "2027-02-29T11:01:47.123456Z",
        "2026-12-00T11:01:47.123456Z",
        "2026-12-26T24:01:47.123456Z",
        "2026-12-26T11:60:47.123456Z",
        "2026-12-26T11:01:60.123456Z",
        "2026-12-26T11:01:47.+23456Z",
        "[strata] speeds {\"event\": 1",
        "2026-12-26T11:01:47.1234\u{e9}Z",
    ] {
        assert_eq!(stamp_us(wrong), None, "{wrong:?}");
    }
}
