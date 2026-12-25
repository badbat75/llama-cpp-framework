//! LV6: the file reader over temp files (ARCHITECTURE.md, "LV", "Windows").
//! Assumed where the design is silent: a cursor is opaque but holds only
//! `[A-Za-z0-9=;_-]` (the stream's `Last-Event-ID` judgement refuses a colon);
//! a partial last line is never shown and the cursor stays before it; a
//! shrunk or replaced current file is `restarted` and read from offset 0.

use super::*;
use std::fs;
use std::io::Write;
use tempfile::TempDir;

struct Pair {
    _dir: TempDir,
    previous: std::path::PathBuf,
    current: std::path::PathBuf,
}

fn pair() -> Pair {
    let dir = TempDir::new().unwrap();
    let previous = dir.path().join("llama-server@ab12cd34.previous.log");
    let current = dir.path().join("llama-server@ab12cd34.log");
    Pair {
        _dir: dir,
        previous,
        current,
    }
}

fn numbered(from: usize, to: usize) -> String {
    (from..=to).map(|n| format!("I line {n}\n")).collect()
}

fn read(p: &Pair, lines: usize) -> Tail {
    tail(&p.previous, &p.current, lines, 1 << 20, true).unwrap()
}

fn append(path: &Path, text: &str) {
    let mut f = fs::OpenOptions::new().append(true).open(path).unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

#[test]
fn lv6_1_both_files_missing_is_not_found_with_the_log_unknown_key() {
    use crate::observer::{error_key, ObserverError};
    let p = pair();
    let err = tail(&p.previous, &p.current, 500, 1 << 20, true).unwrap_err();
    assert_eq!(err, LogFileError::NotFound);
    let key = |e: LogFileError| error_key(&ObserverError::from(e));
    assert_eq!(key(err), "log-unknown");
    assert_eq!(key(LogFileError::Unavailable), "log-unavailable");
    assert_eq!(key(LogFileError::BadCursor), "log-bad-cursor");
}

#[test]
fn lv6_2_an_unreadable_current_file_is_unavailable_not_not_found() {
    let p = pair();
    fs::create_dir(&p.current).unwrap();
    let err = tail(&p.previous, &p.current, 500, 1 << 20, true).unwrap_err();
    assert_eq!(err, LogFileError::Unavailable);
}

#[test]
fn lv6_3_a_missing_previous_file_reads_the_current_alone() {
    let p = pair();
    fs::write(&p.current, numbered(1, 3)).unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines, ["I line 1", "I line 2", "I line 3"]);
    assert!(!t.truncated);
}

#[test]
fn lv6_4_a_missing_current_file_with_a_previous_reads_the_previous() {
    let p = pair();
    fs::write(&p.previous, numbered(1, 2)).unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines, ["I line 1", "I line 2"]);
}

#[test]
fn lv6_5_the_tail_runs_across_previous_then_current_newest_last() {
    let p = pair();
    fs::write(&p.previous, numbered(1, 3)).unwrap();
    fs::write(&p.current, numbered(4, 6)).unwrap();
    let t = read(&p, 500);
    let want: Vec<String> = (1..=6).map(|n| format!("I line {n}")).collect();
    assert_eq!(t.lines, want);
    assert!(!t.truncated);
    // The last 4 reach back into the previous file.
    let t = read(&p, 4);
    assert_eq!(t.lines, ["I line 3", "I line 4", "I line 5", "I line 6"]);
    assert!(t.truncated);
}

#[test]
fn lv6_6_the_line_cap_keeps_the_newest_and_says_truncated() {
    let p = pair();
    fs::write(&p.current, numbered(1, 600)).unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines.len(), 500);
    assert_eq!(t.lines[0], "I line 101");
    assert_eq!(t.lines[499], "I line 600");
    assert!(t.truncated);
}

#[test]
fn lv6_7_the_byte_cap_drops_the_oldest_lines_and_says_truncated() {
    let p = pair();
    // 100 lines of 10 text bytes each; a 55 byte cap holds at most 5.
    let text: String = (100..200).map(|n| format!("I line {n}\n")).collect();
    fs::write(&p.current, text).unwrap();
    let t = tail(&p.previous, &p.current, 10_000, 55, true).unwrap();
    assert!(!t.lines.is_empty() && t.lines.len() <= 5, "{:?}", t.lines);
    assert_eq!(t.lines.last().unwrap(), "I line 199");
    assert!(t.truncated);
    let bytes: usize = t.lines.iter().map(String::len).sum();
    assert!(bytes <= 55);
}

#[test]
fn lv6_9_the_cursor_is_a_valid_last_event_id() {
    let p = pair();
    fs::write(&p.current, numbered(1, 2)).unwrap();
    let c = read(&p, 500).cursor;
    assert!(!c.is_empty() && c.len() <= 512, "{c}");
    assert!(!c.starts_with('-'), "{c}");
    assert!(
        c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"=;_-".contains(&b)),
        "{c}"
    );
}

#[test]
fn lv6_10_follow_from_the_tail_cursor_returns_only_the_new_lines() {
    let p = pair();
    fs::write(&p.previous, numbered(1, 2)).unwrap();
    fs::write(&p.current, numbered(3, 4)).unwrap();
    let t = read(&p, 500);
    let quiet = follow(&p.current, &t.cursor, true).unwrap();
    assert!(quiet.lines.is_empty() && !quiet.restarted);
    assert_eq!(quiet.cursor, t.cursor);
    append(&p.current, &numbered(5, 6));
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert_eq!(f.lines, ["I line 5", "I line 6"]);
    assert!(!f.restarted);
    // The new cursor moves on: nothing is delivered twice.
    let again = follow(&p.current, &f.cursor, true).unwrap();
    assert!(again.lines.is_empty() && !again.restarted);
}

#[test]
fn lv6_11_a_partial_last_line_is_held_until_its_newline_arrives() {
    let p = pair();
    fs::write(&p.current, "I line 1\nI line 2 half").unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines, ["I line 1"]);
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert!(f.lines.is_empty() && !f.restarted);
    append(&p.current, " done\nI line 3\nI lin");
    let f = follow(&p.current, &f.cursor, true).unwrap();
    assert_eq!(f.lines, ["I line 2 half done", "I line 3"]);
    append(&p.current, "e 4\n");
    let g = follow(&p.current, &f.cursor, true).unwrap();
    assert_eq!(g.lines, ["I line 4"]);
}

#[test]
fn lv6_12_a_file_that_shrinks_is_restarted_and_read_from_offset_zero() {
    let p = pair();
    fs::write(&p.current, numbered(1, 5)).unwrap();
    let t = read(&p, 500);
    fs::write(&p.current, "I fresh\n").unwrap();
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert!(f.restarted);
    assert_eq!(f.lines, ["I fresh"]);
    let next = follow(&p.current, &f.cursor, true).unwrap();
    assert!(!next.restarted && next.lines.is_empty());
}

#[test]
fn lv6_13_a_new_file_id_is_restarted_even_when_it_is_longer() {
    let p = pair();
    fs::write(&p.current, numbered(1, 2)).unwrap();
    let t = read(&p, 500);
    // The service renames the run's file to .previous.log and starts a new one.
    fs::rename(&p.current, &p.previous).unwrap();
    fs::write(&p.current, numbered(10, 20)).unwrap();
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert!(f.restarted);
    assert_eq!(f.lines.len(), 11);
    assert_eq!(f.lines[0], "I line 10");
    let next = follow(&p.current, &f.cursor, true).unwrap();
    assert!(!next.restarted && next.lines.is_empty());
}

#[test]
fn lv6_14_follow_on_a_missing_file_is_not_found_and_a_bad_cursor_is_refused() {
    let p = pair();
    fs::write(&p.current, numbered(1, 1)).unwrap();
    let c = read(&p, 500).cursor;
    for bad in [
        "",
        "nonsense",
        "x;y",
        "1-",
        "-1-2",
        "99999999999999999999999999-5",
    ] {
        assert_eq!(
            follow(&p.current, bad, true).unwrap_err(),
            LogFileError::BadCursor,
            "{bad:?}"
        );
    }
    fs::remove_file(&p.current).unwrap();
    assert_eq!(
        follow(&p.current, &c, true).unwrap_err(),
        LogFileError::NotFound
    );
}

#[test]
fn lv6_15_log_view_drops_debug_lines_and_masks_secrets_in_tail_and_follow() {
    let p = pair();
    let first = "1.00.000.001 I start api_key=SECRET1\n\
                 1.00.000.002 D prompt body\n\
                 continuation of the prompt\n\
                 1.00.000.003 W after\n";
    fs::write(&p.current, first).unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines.len(), 2, "{:?}", t.lines);
    assert!(t.lines[0].contains("***") && !t.lines[0].contains("SECRET1"));
    assert!(t.lines[1].ends_with("W after"));
    append(
        &p.current,
        "1.00.000.004 D more\n1.00.000.005 I Authorization: Bearer TOKEN2\n",
    );
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert_eq!(f.lines.len(), 1, "{:?}", f.lines);
    assert!(!f.lines[0].contains("TOKEN2") && f.lines[0].contains("***"));
}

#[test]
fn lv6_16_crlf_lines_lose_the_return_and_offsets_count_every_byte() {
    let p = pair();
    fs::write(&p.current, "I one\r\nI two\r\n").unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines, ["I one", "I two"]);
    append(&p.current, "I three\r\n");
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert_eq!(f.lines, ["I three"]);
}

#[test]
fn lv6_17_invalid_utf8_is_shown_lossily_not_refused() {
    let p = pair();
    fs::write(&p.current, b"I bad \xff byte\nI ok\n").unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines.len(), 2);
    assert!(t.lines[0].starts_with("I bad ") && t.lines[1] == "I ok");
}

#[test]
fn lv6_18_the_engine_flag_off_keeps_debug_looking_lines() {
    let p = pair();
    fs::write(&p.current, "1.00.000.002 D keep me\n").unwrap();
    let t = tail(&p.previous, &p.current, 500, 1 << 20, false).unwrap();
    assert_eq!(t.lines.len(), 1);
}

const D_LINE: &str = "1.00.000.002 D prompt body\n";
const W_LINE: &str = "1.00.000.009 W after\n";

#[test]
fn lv6_19_a_follow_keeps_dropping_a_debug_body_across_reads_a_d1_review() {
    let p = pair();
    fs::write(&p.current, "1.00.000.001 I start\n").unwrap();
    let t = read(&p, 500);
    append(&p.current, D_LINE);
    let f1 = follow(&p.current, &t.cursor, true).unwrap();
    assert!(f1.lines.is_empty(), "{:?}", f1.lines);
    append(
        &p.current,
        &format!("secret continuation 1\nsecret continuation 2\n{W_LINE}"),
    );
    let f2 = follow(&p.current, &f1.cursor, true).unwrap();
    assert_eq!(f2.lines, ["1.00.000.009 W after"], "{:?}", f2.lines);
}

#[test]
fn lv6_20_a_tail_region_starting_inside_a_dropped_body_hides_it_d1_review() {
    let p = pair();
    // A debug line, then a body longer than the first backward chunk, then a
    // shown line: the region does not reach the file start.
    let mut text = String::from(D_LINE);
    for n in 0..5000 {
        text.push_str(&format!("secret continuation {n:05} padding padding\n"));
    }
    text.push_str(W_LINE);
    assert!(text.len() > 3 * 64 * 1024);
    fs::write(&p.current, text).unwrap();
    let t = read(&p, 500);
    assert!(
        t.lines.iter().all(|l| !l.contains("secret continuation")),
        "leaked {} lines",
        t.lines.len()
    );
    assert_eq!(t.lines.last().unwrap(), "1.00.000.009 W after");
}

#[test]
fn lv6_21_a_follow_after_a_tail_ending_on_a_debug_line_hides_its_body_d1_review() {
    let p = pair();
    fs::write(&p.current, format!("1.00.000.001 I start\n{D_LINE}")).unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines, ["1.00.000.001 I start"]);
    append(&p.current, &format!("secret continuation\n{W_LINE}"));
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert_eq!(f.lines, ["1.00.000.009 W after"], "{:?}", f.lines);
}

#[test]
fn lv6_22_a_cursor_that_carries_the_dropping_state_keeps_the_charset_d1_review() {
    let p = pair();
    fs::write(&p.current, format!("1.00.000.001 I start\n{D_LINE}")).unwrap();
    let c = read(&p, 500).cursor;
    assert!(
        !c.is_empty() && c.len() <= 512 && !c.starts_with('-'),
        "{c}"
    );
    assert!(
        c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"=;_-".contains(&b)),
        "{c}"
    );
}

#[test]
fn lv6_23_a_partial_line_longer_than_the_follow_cap_does_not_stall_the_follow_s3_review() {
    let p = pair();
    fs::write(&p.current, "I start\n").unwrap();
    let t = read(&p, 500);
    // No newline for 66 MiB, then complete lines.
    let block = vec![b'x'; 1 << 20];
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(&p.current)
        .unwrap();
    for _ in 0..66 {
        f.write_all(&block).unwrap();
    }
    f.write_all(b"\nI after one\nI after two\n").unwrap();
    drop(f);
    let mut cursor = t.cursor;
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..6 {
        let step = follow(&p.current, &cursor, true).unwrap();
        seen.extend(step.lines.into_iter().filter(|l| l.len() < 100));
        cursor = step.cursor;
        if seen.iter().any(|l| l == "I after two") {
            break;
        }
    }
    assert!(seen.iter().any(|l| l == "I after one"), "stalled: {seen:?}");
    assert!(seen.iter().any(|l| l == "I after two"), "stalled: {seen:?}");
}

#[test]
fn lv6_24_one_follow_reads_at_most_16_mib_and_the_next_continues_s2_review() {
    let p = pair();
    fs::write(&p.current, "I start\n").unwrap();
    let t = read(&p, 500);
    // 17 complete lines of exactly 1 MiB each.
    let mut line = vec![b'x'; (1 << 20) - 1];
    line[0] = b'I';
    line[1] = b' ';
    line.push(b'\n');
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(&p.current)
        .unwrap();
    for _ in 0..17 {
        f.write_all(&line).unwrap();
    }
    drop(f);
    let first = follow(&p.current, &t.cursor, true).unwrap();
    assert!(first.lines.len() <= 16, "{}", first.lines.len());
    let second = follow(&p.current, &first.cursor, true).unwrap();
    assert_eq!(first.lines.len() + second.lines.len(), 17);
}

const I_LINE: &str = "1.00.000.002 I shown\n";

#[test]
fn lv6c_1_a_dropping_cursor_with_a_new_file_id_does_not_drop_the_new_files_leading_lines() {
    let p = pair();
    fs::write(&p.current, format!("banner without prefix\n{I_LINE}")).unwrap();
    // A forged-looking but well-formed cursor naming another file, dropping.
    let f = follow(&p.current, "999999999_5;d", true).unwrap();
    assert!(f.restarted);
    assert_eq!(f.lines, ["banner without prefix", "1.00.000.002 I shown"]);
}

#[test]
fn lv6c_2_a_same_file_that_shrank_under_a_dropping_cursor_does_not_drop_either() {
    let p = pair();
    fs::write(&p.current, format!("{D_LINE}x\n")).unwrap();
    let t = read(&p, 500);
    assert!(t.cursor.ends_with(";d"), "{}", t.cursor);
    fs::write(&p.current, "short\n").unwrap();
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert!(f.restarted);
    assert_eq!(f.lines, ["short"]);
}

#[test]
fn lv6c_3_a_forged_double_or_uppercase_dropping_suffix_is_a_bad_cursor() {
    let p = pair();
    fs::write(&p.current, I_LINE).unwrap();
    for cursor in ["1_2;d;d", "1_2;D", "1_2;", "1_;d", "_2;d", "1_2;dd"] {
        assert_eq!(
            follow(&p.current, cursor, true).unwrap_err(),
            LogFileError::BadCursor,
            "{cursor}"
        );
    }
}

#[test]
fn lv6c_4_a_tail_region_from_the_files_start_shows_a_leading_unprefixed_line() {
    let p = pair();
    fs::write(&p.current, format!("banner without prefix\n{I_LINE}")).unwrap();
    let t = read(&p, 500);
    assert_eq!(t.lines, ["banner without prefix", "1.00.000.002 I shown"]);
    assert!(!t.cursor.ends_with(";d"), "{}", t.cursor);
}

#[test]
fn lv6c_5_a_short_previous_file_also_shows_its_leading_unprefixed_line() {
    let p = pair();
    fs::write(&p.previous, format!("old banner\n{I_LINE}")).unwrap();
    fs::write(&p.current, "1.00.000.003 I now\n").unwrap();
    let t = read(&p, 500);
    assert_eq!(
        t.lines,
        ["old banner", "1.00.000.002 I shown", "1.00.000.003 I now"]
    );
}

#[test]
fn lv6c_6_a_prefixed_line_right_after_a_regions_cut_shows() {
    let p = pair();
    // More than one backward chunk of prefixed lines, so the region is cut.
    let mut text = String::new();
    for n in 0..4000 {
        text.push_str(&format!(
            "1.00.000.001 I filler line number {n:05} padding padding\n"
        ));
    }
    assert!(text.len() > 2 * 64 * 1024);
    fs::write(&p.current, &text).unwrap();
    let t = read(&p, 3000);
    assert!(t.truncated || t.lines.len() == 3000);
    assert_eq!(
        t.lines.last().unwrap(),
        "1.00.000.001 I filler line number 03999 padding padding"
    );
    assert!(
        t.lines.len() >= 2900,
        "lines after the cut dropped: {}",
        t.lines.len()
    );
}

#[test]
fn lv6c_7_a_normal_follow_says_no_gap() {
    let p = pair();
    fs::write(&p.current, I_LINE).unwrap();
    let t = read(&p, 500);
    append(&p.current, "1.00.000.004 I more\n");
    let f = follow(&p.current, &t.cursor, true).unwrap();
    assert!(!f.gap);
    assert_eq!(f.lines, ["1.00.000.004 I more"]);
}

#[test]
fn lv6c_8_a_follow_that_skips_an_over_cap_partial_line_says_gap_s_a_review() {
    // One 17 MiB fixture: no newline for more than the 16 MiB follow cap.
    let p = pair();
    fs::write(&p.current, I_LINE).unwrap();
    let t = read(&p, 500);
    let block = vec![b'x'; 1 << 20];
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(&p.current)
        .unwrap();
    for _ in 0..17 {
        f.write_all(&block).unwrap();
    }
    drop(f);
    let step = follow(&p.current, &t.cursor, true).unwrap();
    assert!(step.lines.is_empty());
    assert!(step.gap, "the skipped partial line is not marked");
}
