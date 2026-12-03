//! SI4: the manager's log file is rotated at a cap. Every test runs in its
//! own temp folder and passes a small cap through `FileActionLog::with_cap`,
//! except the two default-cap tests, which use `FileActionLog::new` on a file
//! sized to 10 MiB with `File::set_len`.

use super::*;
use std::fs;
use tempfile::TempDir;

/// The record's file name, split as in the module's other tests.
const LOG: &str = concat!("private-ai", "-manager", ".log");
/// The rotated file: the same name with `.previous` before `.log`.
const PREVIOUS: &str = concat!("private-ai", "-manager", ".previous.log");

/// Every record is `rec-NNNN` plus its newline: 9 bytes, so a cap of 4
/// records is 36 bytes.
const RECORD_BYTES: u64 = 9;

fn record(n: usize) -> String {
    format!("rec-{n:04}")
}

fn lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn paths(dir: &TempDir) -> (PathBuf, PathBuf) {
    (dir.path().join(LOG), dir.path().join(PREVIOUS))
}

fn records(range: std::ops::RangeInclusive<usize>) -> Vec<String> {
    range.map(record).collect()
}

#[test]
fn si4_just_under_the_cap_does_not_rotate() {
    let dir = TempDir::new().unwrap();
    let (path, previous) = paths(&dir);
    // Four records are 36 bytes, under a 37-byte cap: the fifth appends too.
    let log = FileActionLog::with_cap(&path, 4 * RECORD_BYTES + 1);
    for n in 1..=5 {
        log.record(&record(n));
    }
    assert!(!previous.exists(), "no rotation below the cap");
    assert_eq!(lines(&path), records(1..=5));
}

#[test]
fn si4_at_the_cap_rotates_before_the_next_record_and_keeps_it() {
    let dir = TempDir::new().unwrap();
    let (path, previous) = paths(&dir);
    let log = FileActionLog::with_cap(&path, 4 * RECORD_BYTES);
    for n in 1..=5 {
        log.record(&record(n));
    }
    assert_eq!(
        lines(&previous),
        records(1..=4),
        "the full file is the previous one"
    );
    assert_eq!(
        lines(&path),
        records(5..=5),
        "the triggering record is in the new file"
    );
}

#[test]
fn si4_second_rotation_replaces_the_previous_file() {
    let dir = TempDir::new().unwrap();
    let (path, previous) = paths(&dir);
    let log = FileActionLog::with_cap(&path, 4 * RECORD_BYTES);
    for n in 1..=9 {
        log.record(&record(n));
    }
    assert_eq!(
        lines(&previous),
        records(5..=8),
        "records 1 to 4 are replaced, not kept"
    );
    assert_eq!(lines(&path), records(9..=9));
}

#[test]
fn si4_failed_rename_still_appends_the_record() {
    let dir = TempDir::new().unwrap();
    let (path, previous) = paths(&dir);
    // A non-empty folder under the previous name: the rename cannot replace it.
    fs::create_dir(&previous).unwrap();
    fs::write(previous.join("held"), b"a reader holds it").unwrap();
    let log = FileActionLog::with_cap(&path, 4 * RECORD_BYTES);
    for n in 1..=5 {
        log.record(&record(n));
    }
    assert_eq!(
        lines(&path),
        records(1..=5),
        "no record dropped when the rotation fails"
    );
}

#[test]
fn si4_rotation_is_tried_again_at_the_next_record() {
    let dir = TempDir::new().unwrap();
    let (path, previous) = paths(&dir);
    fs::create_dir(&previous).unwrap();
    fs::write(previous.join("held"), b"a reader holds it").unwrap();
    let log = FileActionLog::with_cap(&path, 4 * RECORD_BYTES);
    for n in 1..=5 {
        log.record(&record(n));
    }
    fs::remove_dir_all(&previous).unwrap();
    log.record(&record(6));
    assert_eq!(
        lines(&previous),
        records(1..=5),
        "the held file rotates once the hold is gone"
    );
    assert_eq!(lines(&path), records(6..=6));
}

#[test]
fn si4_default_cap_rotates_at_ten_mib() {
    let dir = TempDir::new().unwrap();
    let (path, previous) = paths(&dir);
    fs::File::create(&path)
        .unwrap()
        .set_len(10 * 1024 * 1024)
        .unwrap();
    FileActionLog::new(&path).record(&record(1));
    assert!(previous.exists(), "a file of 10 MiB is rotated");
    assert_eq!(lines(&path), records(1..=1));
}

#[test]
fn si4_default_cap_does_not_rotate_one_byte_under_ten_mib() {
    let dir = TempDir::new().unwrap();
    let (path, previous) = paths(&dir);
    fs::File::create(&path)
        .unwrap()
        .set_len(10 * 1024 * 1024 - 1)
        .unwrap();
    FileActionLog::new(&path).record(&record(1));
    assert!(!previous.exists(), "a file under 10 MiB is not rotated");
}
