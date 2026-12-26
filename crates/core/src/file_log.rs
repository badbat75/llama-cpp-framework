//! A log file of a Windows service, which has no console: whole lines appended,
//! the file moved aside at a cap. The manager's record of who acted and the
//! gateway's requests go to one each; on Linux the journal takes both.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The size at which [`FileLog`] renames its file aside, before the line that
/// would grow it past the cap: 10 MiB.
const DEFAULT_CAP: u64 = 10 * 1024 * 1024;

/// Appends each line to `path`, creating the file and its parent directory when
/// missing and never truncating what is already there. Once the file holds the
/// cap it is renamed to `<name>.previous.log`, replacing the one there. Lines
/// written at once never interleave: one lock is held from the open to the
/// write, and each line goes out as one append write.
pub struct FileLog {
    path: PathBuf,
    /// The size, in bytes, from which the file is rotated.
    cap: u64,
    /// Serializes the lines of this process: the open and the write are one
    /// step, never a window another thread writes into.
    writing: Mutex<()>,
}

impl FileLog {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self::with_cap(path, DEFAULT_CAP)
    }

    /// The log rotating at `cap` bytes instead of the default.
    pub fn with_cap(path: impl Into<PathBuf>, cap: u64) -> Self {
        Self {
            path: path.into(),
            cap,
            writing: Mutex::new(()),
        }
    }

    /// The file the lines are appended to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Renames the file to its `.previous.log` sibling, replacing it, once it
    /// holds `cap` bytes or more. A rename that fails (a reader holds the
    /// file) leaves it in place: the line is appended all the same, and the
    /// next one tries again.
    fn rotate_if_full(&self) {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return;
        };
        if meta.len() >= self.cap {
            let _ = std::fs::rename(&self.path, self.path.with_extension("previous.log"));
        }
    }

    /// Appends `line` and a newline. Every step is best effort: a directory that
    /// cannot be made, a file that cannot be opened or written loses this line,
    /// what it describes stands. A lock a panic poisoned keeps logging.
    pub fn append(&self, line: &str) {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        self.rotate_if_full();
        let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        else {
            return;
        };
        // The line with its newline, sent as ONE write. An append-mode file
        // places a single write whole at its end, so this is what keeps a
        // line from being split between two writers; `writeln!` would be two
        // writes and leave that window open.
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
}

/// The moment `secs` after 1970 as every log and page of the framework writes
/// it, `2026-11-20T09:14:03Z`: UTC and whole seconds. `None` for a count no
/// civil calendar reaches.
pub fn utc_text(secs: u64) -> Option<String> {
    let secs = i64::try_from(secs).ok()?;
    let (days, seconds) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    ))
}

/// The year, month and day of a count of days from 1970-01-01, counting
/// backwards into the negative, on the proleptic Gregorian calendar (the
/// civil-calendar half of Howard Hinnant's `DaysToCivil` algorithm, the one
/// every UTC clock of this size writes).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_of_year = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_of_year + 2) / 5 + 1;
    let month = if month_of_year < 10 {
        month_of_year + 3
    } else {
        month_of_year - 9
    };
    (year + i64::from(month <= 2), month as u32, day as u32)
}

/// The time a line of an engine's log carries, `2026-12-26T11:01:47.123456Z`,
/// of `at_us` microseconds after 1970: UTC, always 27 characters. `None` past
/// the year 9999, which the form cannot hold.
pub fn stamp_text(at_us: u64) -> Option<String> {
    let seconds = utc_text(at_us / 1_000_000).filter(|text| text.len() == 20)?;
    Some(format!(
        "{}.{:06}Z",
        seconds.trim_end_matches('Z'),
        at_us % 1_000_000
    ))
}

/// The microseconds after 1970 of a stamp; `None` for anything else.
pub fn stamp_us(stamp: &str) -> Option<u64> {
    let part = |from: usize, to: usize| stamp.get(from..to)?.parse::<i64>().ok();
    let days = days_from_civil(part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let seconds = days * 86_400 + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?;
    let at_us = u64::try_from(seconds * 1_000_000 + part(20, 26)?).ok()?;
    // Only the exact form of a real date and time reads back as itself.
    (stamp_text(at_us)? == stamp).then_some(at_us)
}

/// The count of days from 1970-01-01 of a civil date, the inverse of
/// [`civil_from_days`] (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let (era, year_of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
#[path = "file_log_tests.rs"]
mod tests;
