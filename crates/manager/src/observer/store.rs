//! M4: the observer's SQLite store (ARCHITECTURE.md, "Where: in memory, and
//! SQLite in the observer's `StateDirectory`"): the history's stored buckets
//! in one table keyed by (series, tier, slot), written with `INSERT OR
//! REPLACE`, one commit a minute. The store never stops the observer: a
//! missing or corrupt store reads as an empty history, a failed commit leaves
//! the live sample answering, and a file that is not a database, whose table
//! holds another schema, or whose data pages fail the store's check is set
//! aside as `metrics.db.bad` and replaced.

use super::sampler::Sampler;
use pai_core::node_sample::{Bucket, History, TIERS};
use rusqlite::{params, Connection, ErrorCode};
use std::io;
use std::path::{Path, PathBuf};

/// Seconds between two commits.
pub const COMMIT_EVERY_S: u64 = 60;

/// True when `COMMIT_EVERY_S` have passed since `last_commit_s`, or the wall
/// clock went back before it: a clock that stepped back makes the next commit
/// due, and the cadence restarts from the new time.
pub fn commit_due(last_commit_s: u64, now_s: u64) -> bool {
    now_s >= last_commit_s.saturating_add(COMMIT_EVERY_S) || now_s < last_commit_s
}

/// The store's file name inside the state directory.
pub const FILE: &str = "metrics.db";
/// The name a store set aside takes: an older `.bad` gives way.
const FILE_BAD: &str = "metrics.db.bad";
/// The store's WAL files: SQLite names them `<file>-wal` and `<file>-shm`,
/// and they belong to the store they sit beside.
const FILE_WAL: &str = "metrics.db-wal";
const FILE_SHM: &str = "metrics.db-shm";

/// The one table: every stored bucket of every series and tier, keyed by
/// (series, tier, slot), the slot the tier's ring holds the bucket in
/// (`start / step_s % buckets`), so a commit replaces the row of every slot
/// it writes and the table holds one row per slot. The figures are the ring's,
/// the whole seconds and MiB or per mille they hold; `avg` is the average the
/// bucket reads, and the sum it was folded from comes back from it at the
/// restore (node_sample's `insert`).
const TABLE: &str = "CREATE TABLE IF NOT EXISTS buckets (\
     series TEXT NOT NULL, \
     tier INTEGER NOT NULL, \
     slot INTEGER NOT NULL, \
     start INTEGER NOT NULL, \
     min INTEGER NOT NULL, \
     avg REAL NOT NULL, \
     max INTEGER NOT NULL, \
     count INTEGER NOT NULL, \
     PRIMARY KEY (series, tier, slot)) WITHOUT ROWID";

/// `TABLE` as SQLite holds it in `sqlite_master`: the stored creating
/// statement drops its `IF NOT EXISTS`, and the schema check of an existing
/// store compares the held text against this.
const TABLE_HELD: &str = "CREATE TABLE buckets (\
     series TEXT NOT NULL, \
     tier INTEGER NOT NULL, \
     slot INTEGER NOT NULL, \
     start INTEGER NOT NULL, \
     min INTEGER NOT NULL, \
     avg REAL NOT NULL, \
     max INTEGER NOT NULL, \
     count INTEGER NOT NULL, \
     PRIMARY KEY (series, tier, slot)) WITHOUT ROWID";

/// One stored row: the series' name, the tier's index and the bucket.
type Row = (String, usize, Bucket);

/// Writes `history` to `<dir>/metrics.db`, in one commit: the stored buckets
/// in, the ones stored before out. Any failure is an `io::Error`, never a
/// panic.
pub fn save(dir: &Path, history: &History) -> io::Result<()> {
    let rows: Vec<Row> = history
        .stored()
        .map(|(name, tier, bucket)| (name.to_string(), tier, bucket))
        .collect();
    write_rows(dir, &rows, true)
}

/// Writes `rows` to `<dir>/metrics.db` in one commit, each row replacing the
/// row of its (series, tier, slot) key. With `fresh`, the table is emptied
/// first: the store then holds exactly these rows. A write that fails with
/// the store corrupt or not a database sets it aside and writes once more
/// into a fresh store; any other failure leaves the store as it is.
fn write_rows(dir: &Path, rows: &[Row], fresh: bool) -> io::Result<()> {
    let mut conn = open_store(dir)?;
    match insert_rows(&mut conn, rows, fresh) {
        Ok(()) => Ok(()),
        Err(e) if is_bad_store(&e) => {
            // The store is corrupt or not a database after all: set it aside,
            // a fresh store takes its place, the write runs once more. The
            // old connection goes first: its close cleans the WAL files of
            // the store as it stands, before the rename.
            drop(conn);
            set_aside(dir)?;
            let mut conn = open_store(dir)?;
            insert_rows(&mut conn, rows, fresh).map_err(store_error)
        }
        Err(e) => Err(store_error(e)),
    }
}

/// The rows into `conn`'s `buckets` table in one transaction: with `fresh`
/// the table is emptied first, so the store then holds exactly these rows.
fn insert_rows(conn: &mut Connection, rows: &[Row], fresh: bool) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(TABLE)?;
    if fresh {
        tx.execute("DELETE FROM buckets", [])?;
    }
    {
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO buckets (series, tier, slot, start, min, avg, max, count) \
                  VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for (series, tier, bucket) in rows {
            let Some(t) = TIERS.get(*tier) else {
                continue;
            };
            let slot = (bucket.start / t.step_s) % t.buckets as u64;
            stmt.execute(params![
                series,
                *tier as i64,
                slot as i64,
                bucket.start as i64,
                bucket.min as i64,
                bucket.avg,
                bucket.max as i64,
                bucket.count as i64,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Opens `<dir>/metrics.db` for writing. A file that is not a database,
/// whose `buckets` table holds another schema, or whose data pages fail
/// `PRAGMA quick_check` is set aside as `metrics.db.bad` (an older `.bad`
/// gives way, and the WAL files go with the store they belong to) and a
/// fresh store takes its place, so the save writes into this version's
/// schema. A path that cannot be opened at all (a file where the directory
/// should be, a read-only directory), or a check that itself fails, is an
/// error and leaves the store as it is.
fn open_store(dir: &Path) -> io::Result<Connection> {
    let path = dir.join(FILE);
    let mut conn = Connection::open(&path).map_err(store_error)?;
    match store_state(&conn) {
        StoreState::Good => {}
        // Not a database, another schema, or corrupt data: set aside, a
        // fresh store takes its place.
        StoreState::Replace => {
            drop(conn);
            set_aside(dir)?;
            conn = Connection::open(&path).map_err(store_error)?;
        }
        // The check itself failed (the store locked by another connection,
        // an I/O error): the store stays, the failure is plain.
        StoreState::Failed(e) => return Err(store_error(e)),
    }
    // WAL with synchronous NORMAL: the commit is a minute's figures, a crash
    // may lose the last one, and the store never fsyncs on every commit.
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(store_error)?;
    conn.pragma_update(None, "synchronous", "NORMAL")
        .map_err(store_error)?;
    Ok(conn)
}

/// What the state of an open store says: a database of this version's schema
/// whose data passes the check ([`StoreState::Good`]); a file to set aside
/// and replace, not a database, another schema, or data the check fails
/// ([`StoreState::Replace`]); or a check that itself failed, with the error,
/// the store left as it is ([`StoreState::Failed`]).
enum StoreState {
    Good,
    Replace,
    Failed(rusqlite::Error),
}

/// The state of `conn`: the `buckets` table is absent (a fresh store takes
/// the schema above) or its creating statement is `TABLE` as SQLite holds it
/// (`TABLE_HELD`), and the data pages pass `PRAGMA quick_check`, run once per
/// open: [`StoreState::Good`]. The file is not a database, the table holds
/// another schema, or the check answers anything but `ok`:
/// [`StoreState::Replace`], set aside. A check that itself fails (the store
/// locked by another connection, an I/O error): [`StoreState::Failed`], the
/// store left as it is.
fn store_state(conn: &Connection) -> StoreState {
    match conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'buckets'",
        [],
        |row| row.get::<_, String>(0),
    ) {
        Ok(sql) => {
            if sql != TABLE_HELD {
                return StoreState::Replace;
            }
        }
        // No `buckets` table yet: a fresh store.
        Err(rusqlite::Error::QueryReturnedNoRows) => {}
        // Not a database, or corrupt: set aside.
        Err(e) if is_bad_store(&e) => return StoreState::Replace,
        // Locked, or an I/O error: the store stays as it is.
        Err(e) => return StoreState::Failed(e),
    }
    match conn.query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0)) {
        Ok(text) if text == "ok" => StoreState::Good,
        Ok(_) => StoreState::Replace,
        Err(e) if is_bad_store(&e) => StoreState::Replace,
        Err(e) => StoreState::Failed(e),
    }
}

/// Sets the store in `dir` aside: an older `.bad` gives way, the WAL files
/// go with the store they belong to, and the store itself takes the name
/// `metrics.db.bad`.
fn set_aside(dir: &Path) -> io::Result<()> {
    let _ = std::fs::remove_file(dir.join(FILE_BAD));
    let _ = std::fs::remove_file(dir.join(FILE_WAL));
    let _ = std::fs::remove_file(dir.join(FILE_SHM));
    std::fs::rename(dir.join(FILE), dir.join(FILE_BAD))
        .map_err(|e| io::Error::other(format!("setting the store aside failed: {e}")))?;
    Ok(())
}

/// True when the error says the store itself is not usable: the file is not
/// a database, or it is corrupt. Such a store is set aside and replaced;
/// every other error (busy, I/O, full) leaves it as it is.
fn is_bad_store(e: &rusqlite::Error) -> bool {
    matches!(
        e,
        rusqlite::Error::SqliteFailure(err, _)
            if matches!(err.code, ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    )
}

/// The history stored in `<dir>/metrics.db`, kept as of `now_s`: whatever is
/// older than its tier's retention or starts after `now_s` is dropped; a
/// missing or unreadable store gives an empty history.
pub fn load(dir: &Path, now_s: u64) -> History {
    match Connection::open(dir.join(FILE)) {
        Ok(conn) => read(&conn, now_s).unwrap_or_else(|_| History::new()),
        Err(_) => History::new(),
    }
}

/// The stored rows into a history as of `now_s`: a bucket whose start is
/// after `now_s`, or whose tier's ring can no longer name it (it is past the
/// tier's retention), is dropped; a row that does not read is an error, and
/// the caller gives an empty history.
fn read(conn: &Connection, now_s: u64) -> rusqlite::Result<History> {
    let mut stmt = conn.prepare("SELECT series, tier, start, min, avg, max, count FROM buckets")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, f64>(4)?,
            row.get::<_, i64>(5)?,
            row.get::<_, i64>(6)?,
        ))
    })?;
    let mut history = History::new();
    for row in rows {
        let (series, tier, start, min, avg, max, count) = row?;
        let Some(tier) = usize::try_from(tier).ok() else {
            continue;
        };
        let Some(t) = TIERS.get(tier) else {
            continue;
        };
        let (Ok(start), Ok(min), Ok(max), Ok(count)) = (
            u64::try_from(start),
            u64::try_from(min),
            u64::try_from(max),
            u64::try_from(count),
        ) else {
            continue;
        };
        if count == 0 || start > now_s {
            continue;
        }
        // A bucket the ring can no longer name is older than the tier
        // retains.
        let current = now_s / t.step_s;
        if start / t.step_s < current.saturating_sub(t.buckets as u64 - 1) {
            continue;
        }
        history.insert(
            &series,
            tier,
            Bucket {
                start,
                min,
                avg,
                max,
                count,
            },
        );
    }
    Ok(history)
}

/// A store failure as an `io::Error` carrying the store's own text.
fn store_error(e: rusqlite::Error) -> io::Error {
    io::Error::other(e.to_string())
}

/// What one `tick` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    NotDue,
    Committed,
    Failed,
}

/// A replacement for the store's write, a test seam: called after the rows
/// are exported, its error is the commit's failure.
pub type Saver = Box<dyn Fn() -> io::Result<()> + Send>;

/// Commits the sampler's history to `dir` once a minute.
pub struct Committer {
    dir: PathBuf,
    last_commit_s: u64,
    /// The rows the last commit wrote.
    rows_written: usize,
    /// False until a commit wrote every non-empty slot: the first commit,
    /// any after a failed one, and any after the clock stepped back write
    /// them all.
    wrote_all: bool,
    /// The write step: `None` writes the store.
    saver: Option<Saver>,
    /// The last failed commit's error text, for the streak's line.
    last_error: Option<String>,
}

/// Prints a failure once per streak. `note` is given each tick's outcome and
/// the error text of a failed one, and answers the line to print (the
/// `observer-store-failed` text with the error in its `{0}` slot) or None:
/// a Failed prints the first time of its streak, a NotDue neither prints nor
/// ends the streak, a Committed ends it.
#[derive(Default)]
pub struct StreakLog {
    /// A failure already printed in the streak now running.
    printed: bool,
}

impl StreakLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn note(&mut self, outcome: &Outcome, error: &str) -> Option<String> {
        match outcome {
            Outcome::Failed => {
                if self.printed {
                    return None;
                }
                self.printed = true;
                Some(crate::strings::fill("observer-store-failed", &[&error]))
            }
            Outcome::NotDue => None,
            Outcome::Committed => {
                self.printed = false;
                None
            }
        }
    }
}

impl Committer {
    /// Starts counting at `start_s`; never fails (a store that cannot be
    /// written shows as `Outcome::Failed` at each commit).
    pub fn new(dir: &Path, start_s: u64) -> Self {
        Committer {
            dir: dir.to_path_buf(),
            last_commit_s: start_s,
            rows_written: 0,
            wrote_all: false,
            saver: None,
            last_error: None,
        }
    }

    /// As `new`, the write replaced by `saver`: the rows are exported and the
    /// slots taken as the real write would, then `saver` stands in for the
    /// store's write.
    pub fn with_saver(dir: &Path, start_s: u64, saver: Saver) -> Self {
        let mut committer = Self::new(dir, start_s);
        committer.saver = Some(saver);
        committer
    }

    /// A `tick` that survives a panic in the commit: a panic answers
    /// `Outcome::Failed`, its message the last error, and the cadence and
    /// the next commit's rows move as a failed commit's do.
    pub fn tick_guarded(&mut self, sampler: &Sampler, now_s: u64) -> Outcome {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.tick(sampler, now_s))) {
            Ok(outcome) => outcome,
            Err(payload) => {
                self.rows_written = 0;
                // `&*payload`, not `&payload`: the latter coerces to a
                // reference to the `Box` itself, whose `Any` type is the
                // `Box`, not the payload.
                self.last_error = Some(panic_text(&*payload));
                // As a failed commit: the store may hold less than the
                // history, so the next commit writes every slot again.
                self.wrote_all = false;
                Outcome::Failed
            }
        }
    }

    /// The rows the last commit wrote to the store.
    pub fn rows_written(&self) -> usize {
        self.rows_written
    }

    /// The error text of the last failed commit, for the streak's line; None
    /// after a commit that took, and before the first one.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Commits when due at `now_s`; a failure is logged, never a panic, and
    /// the next attempt is a minute later. The history is read through
    /// `with_history` and its rows exported under the lock; the write runs
    /// after the lock is released. The first commit, any after a failed one,
    /// and any after the clock stepped back write every non-empty slot; the
    /// later ones only the slots whose bucket is still open at the last
    /// commit's time: a bucket whose window closed before then took no
    /// sample since, and the store holds its row.
    pub fn tick(&mut self, sampler: &Sampler, now_s: u64) -> Outcome {
        if !commit_due(self.last_commit_s, now_s) {
            return Outcome::NotDue;
        }
        let since_s = self.last_commit_s;
        self.last_commit_s = now_s;
        // A failed commit may have left the store short of rows, and a clock
        // that stepped back makes samples land in buckets already stored:
        // both write every slot, as the first commit does.
        let write_all = !self.wrote_all || now_s < since_s;
        // The filter runs under the lock, so only the rows to write are
        // cloned out of the history.
        let rows: Vec<Row> = sampler.with_history(|history| {
            history
                .stored()
                .filter(|(_, tier, bucket)| write_all || touched_since(bucket, *tier, since_s))
                .map(|(name, tier, bucket)| (name.to_string(), tier, bucket))
                .collect()
        });
        let written = rows.len();
        let result = match &self.saver {
            Some(saver) => saver(),
            None => write_rows(&self.dir, &rows, write_all),
        };
        match result {
            Ok(()) => {
                self.rows_written = written;
                self.last_error = None;
                self.wrote_all = true;
                Outcome::Committed
            }
            Err(e) => {
                self.rows_written = 0;
                self.last_error = Some(e.to_string());
                // The store may hold less than the history: the next commit
                // writes every slot again.
                self.wrote_all = false;
                Outcome::Failed
            }
        }
    }
}

/// A panic's payload as the last error's text: the message of a `&str` or
/// `String` panic, a fixed text for any other payload.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "the commit panicked".to_string()
    }
}

/// True when the bucket may have changed since the commit at `since_s`: its
/// window is still open at or after `since_s`. A bucket whose window closed
/// before `since_s` took no sample since the commit at `since_s` wrote it,
/// and the store holds its row.
fn touched_since(bucket: &Bucket, tier: usize, since_s: u64) -> bool {
    TIERS
        .get(tier)
        .is_none_or(|t| bucket.start.saturating_add(t.step_s) > since_s)
}
