//! M4: the observer's SQLite store (ARCHITECTURE.md, "Where: in memory, and
//! SQLite in the observer's `StateDirectory`"): the history's stored buckets
//! in one table keyed by (series, tier, slot), written with `INSERT OR
//! REPLACE`, one commit a minute. The store never stops the observer: a
//! missing or corrupt store reads as an empty history, a failed commit leaves
//! the live sample answering, and a file that is not a database, whose table
//! holds another schema, or whose data pages fail the store's check is set
//! aside as `metrics.db.bad` and replaced.

use super::engine_lines::{Run, Runs};
use super::sampler::Sampler;
use super::speeds::{Batch, Feed, Position, Saved, Values, SERIES_MAX};
use pai_core::node_sample::{Bucket, History, TIERS};
use pai_core::speeds::{Step, Sums, TIERS as SPEED_TIERS};
use rusqlite::{params, Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The busy timeout in ms the store's connection waits on a store another
/// connection holds: short enough that a locked store fails the commit
/// instead of stalling the observer, set so a momentary lock does not fail
/// it (M4d's review).
pub const BUSY_TIMEOUT_MS: u64 = 250;

/// The page size a new store is created with: the pragma runs before the
/// first page is written (M4e). An existing store keeps its own size: the
/// pragma changes nothing there, the size changing only under a VACUUM,
/// which never runs.
const PAGE_SIZE: i64 = 1024;

/// The journal bound in bytes a store's connection carries (M4e2), set by
/// [`set_journal_bound`] once the state is known.
const JOURNAL_SIZE_LIMIT: i64 = 1_048_576;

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

/// The speeds' tables (SH3; DATA-MODEL.md 3.2), each as SQLite holds its
/// creating statement, which the check of an existing store compares against.
const SPEED_TABLES: [(&str, &str); 6] = [
    (
        "speed_series",
        "CREATE TABLE speed_series (id INTEGER PRIMARY KEY, config TEXT NOT NULL, \
         instance TEXT NOT NULL, engine TEXT NOT NULL, name TEXT NOT NULL, \
         first INTEGER NOT NULL, last INTEGER NOT NULL, UNIQUE (config, instance))",
    ),
    (
        "speeds",
        "CREATE TABLE speeds (series INTEGER NOT NULL, tier INTEGER NOT NULL, \
         start INTEGER NOT NULL, prompt_tokens REAL NOT NULL, prompt_s REAL NOT NULL, \
         cached_tokens REAL NOT NULL, gen_tokens REAL NOT NULL, gen_s REAL NOT NULL, \
         prompt_ctx REAL NOT NULL, gen_ctx REAL NOT NULL, answers INTEGER NOT NULL, \
         untimed INTEGER NOT NULL, PRIMARY KEY (series, tier, start)) WITHOUT ROWID",
    ),
    (
        "speed_cursor",
        "CREATE TABLE speed_cursor (id INTEGER PRIMARY KEY CHECK (id = 1), \
         cursor TEXT NOT NULL, at INTEGER NOT NULL)",
    ),
    (
        "speed_marks",
        "CREATE TABLE speed_marks (series INTEGER NOT NULL, at INTEGER NOT NULL, \
         engine_version TEXT, settings TEXT, PRIMARY KEY (series, at)) WITHOUT ROWID",
    ),
    (
        "speed_spans",
        "CREATE TABLE speed_spans (series INTEGER NOT NULL, at INTEGER NOT NULL, \
         prompt_tokens REAL NOT NULL, prompt_s REAL NOT NULL, prompt_ctx REAL NOT NULL, \
         gen_tokens REAL NOT NULL, gen_s REAL NOT NULL, gen_ctx REAL NOT NULL, \
         answers INTEGER NOT NULL, PRIMARY KEY (series, at)) WITHOUT ROWID",
    ),
    (
        "speed_runs",
        "CREATE TABLE speed_runs (run TEXT PRIMARY KEY, instance TEXT NOT NULL, \
         engine TEXT NOT NULL, last INTEGER NOT NULL, state TEXT NOT NULL)",
    ),
];

/// How long a mark is kept; the newest before it stays, as the value to
/// compare with.
const MARKS_KEPT_S: u64 = 366 * 86_400;

/// What a commit writes of the speeds: the batch read since the last one,
/// if any, and the time the rows expire at.
struct SpeedsCommit {
    batch: Option<Batch>,
    now_s: u64,
}

/// The oldest start a speeds' tier keeps at `now_s`.
pub(super) fn oldest_start(tier: &Step, now_s: u64) -> u64 {
    (now_s / tier.step_s).saturating_sub(tier.steps - 1) * tier.step_s
}

/// What the speeds of the store in `dir` go up to and the runs there; nothing
/// with no store, one to be set aside, or one that does not read.
pub(super) fn speed_saved(dir: &Path) -> Saved {
    read_saved(dir).unwrap_or_default()
}

fn read_saved(dir: &Path) -> Option<Saved> {
    let conn =
        Connection::open_with_flags(dir.join(FILE), OpenFlags::SQLITE_OPEN_READ_WRITE).ok()?;
    conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
        .ok()?;
    match store_state(&conn, &mut OpenStats::default()) {
        StoreState::Good => saved(&conn).ok(),
        StoreState::Replace | StoreState::Failed(_) => None,
    }
}

/// The same for the live read, made every few seconds: the store is not
/// checked whole. Nothing with no store or one with no speeds yet; None when
/// it cannot be read.
pub(super) fn speed_read(dir: &Path) -> Option<Saved> {
    let path = dir.join(FILE);
    if !path.try_exists().ok()? {
        return Some(Saved::default());
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).ok()?;
    conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
        .ok()?;
    let held: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'speed_cursor')",
            [],
            |r| r.get(0),
        )
        .ok()?;
    if !held {
        return Some(Saved::default());
    }
    saved(&conn).ok()
}

/// The position and the runs `conn` holds. With no position there are no
/// runs: the journal is read again from the start.
pub(super) fn saved(conn: &Connection) -> rusqlite::Result<Saved> {
    let Some(position) = position(conn)? else {
        return Ok(Saved::default());
    };
    let mut runs = Runs::default();
    // A store of an earlier observer has no such table.
    let held: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'speed_runs')",
        [],
        |r| r.get(0),
    )?;
    if held {
        let mut stmt = conn.prepare("SELECT run, instance, engine, last, state FROM speed_runs")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let engine: String = r.get(2)?;
            let state: String = r.get(4)?;
            let last = r.get::<_, i64>(3)? as u64;
            if let Some(run) = Run::stored(r.get(1)?, &engine, last, &state) {
                runs.0.insert(r.get(0)?, run);
            }
        }
    }
    Ok(Saved {
        position: Some(position),
        runs,
    })
}

fn position(conn: &Connection) -> rusqlite::Result<Option<Position>> {
    conn.query_row(
        "SELECT cursor, at FROM speed_cursor WHERE id = 1",
        [],
        |r| {
            Ok(Position {
                cursor: r.get(0)?,
                at_us: r.get::<_, i64>(1)? as u64,
            })
        },
    )
    .optional()
}

/// The speeds' part of the transaction `tx`: the batch added when it was read
/// after the position the store holds, so no line counts twice and a lost
/// store is read again; then the bounds. Answers what is now held.
fn insert_speeds(tx: &Transaction, speeds: &SpeedsCommit) -> rusqlite::Result<Saved> {
    for (name, held) in SPEED_TABLES {
        tx.execute_batch(&held.replacen(
            &format!("CREATE TABLE {name}"),
            &format!("CREATE TABLE IF NOT EXISTS {name}"),
            1,
        ))?;
    }
    // The expiry's way to the old rows without reading them all.
    tx.execute_batch("CREATE INDEX IF NOT EXISTS speeds_age ON speeds (tier, start)")?;
    let held = position(tx)?;
    if let Some(batch) = speeds.batch.as_ref().filter(|b| b.from == held) {
        for ((config, instance), series) in &batch.series {
            let id: i64 = tx.query_row(
                "INSERT INTO speed_series (config, instance, engine, name, first, last) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (config, instance) DO UPDATE SET \
                 engine = excluded.engine, name = excluded.name, \
                 first = min(first, excluded.first), last = max(last, excluded.last) \
                 RETURNING id",
                params![
                    config,
                    instance,
                    series.engine,
                    series.name,
                    series.first_s as i64,
                    series.last_s as i64,
                ],
                |r| r.get(0),
            )?;
            add_sums(tx, id, &series.sums)?;
            insert_marks(tx, id, &series.values)?;
        }
        tx.execute("DELETE FROM speed_runs", [])?;
        for (id, run) in &batch.runs.0 {
            tx.execute(
                "INSERT INTO speed_runs VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, run.instance, run.engine, run.last_s as i64, run.state()],
            )?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO speed_cursor (id, cursor, at) VALUES (1, ?1, ?2)",
            params![batch.to.cursor, batch.to.at_us as i64],
        )?;
    }
    for (tier, t) in SPEED_TIERS.iter().enumerate() {
        tx.execute(
            "DELETE FROM speeds WHERE tier = ?1 AND start < ?2",
            params![tier as i64, oldest_start(t, speeds.now_s) as i64],
        )?;
    }
    tx.execute(
        "DELETE FROM speed_marks WHERE at < (SELECT MAX(at) FROM speed_marks AS later \
         WHERE later.series = speed_marks.series AND later.at < ?1)",
        [speeds.now_s.saturating_sub(MARKS_KEPT_S) as i64],
    )?;
    // The series past the bound go, the most silent first, with their rows;
    // then the series with no row left. Each looks rows up by their series.
    let gone: Vec<i64> = tx
        .prepare(
            "DELETE FROM speed_series WHERE id NOT IN \
             (SELECT id FROM speed_series ORDER BY last DESC, id DESC LIMIT ?1) RETURNING id",
        )?
        .query_map([SERIES_MAX as i64], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in gone {
        tx.execute("DELETE FROM speeds WHERE series = ?1", [id])?;
    }
    tx.execute(
        "DELETE FROM speed_series WHERE NOT EXISTS \
         (SELECT 1 FROM speeds WHERE series = speed_series.id)",
        [],
    )?;
    // A later series may take the id of one gone.
    tx.execute(
        "DELETE FROM speed_marks WHERE series NOT IN (SELECT id FROM speed_series)",
        [],
    )?;
    // The sums of a mark go with it.
    tx.execute(
        "DELETE FROM speed_spans WHERE NOT EXISTS (SELECT 1 FROM speed_marks AS m \
         WHERE m.series = speed_spans.series AND m.at = speed_spans.at)",
        [],
    )?;
    saved(tx)
}

/// Adds `sums` to the rows of the series `id`, by (tier, start of the step).
fn add_sums(
    conn: &Connection,
    id: i64,
    sums: &BTreeMap<(usize, u64), Sums>,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO speeds VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
         ON CONFLICT (series, tier, start) DO UPDATE SET \
         prompt_tokens = prompt_tokens + excluded.prompt_tokens, \
         prompt_s = prompt_s + excluded.prompt_s, \
         cached_tokens = cached_tokens + excluded.cached_tokens, \
         gen_tokens = gen_tokens + excluded.gen_tokens, \
         gen_s = gen_s + excluded.gen_s, \
         prompt_ctx = prompt_ctx + excluded.prompt_ctx, \
         gen_ctx = gen_ctx + excluded.gen_ctx, \
         answers = answers + excluded.answers, \
         untimed = untimed + excluded.untimed",
    )?;
    for ((tier, start), s) in sums {
        stmt.execute(params![
            id,
            *tier as i64,
            *start as i64,
            s.prompt_tokens,
            s.prompt_s,
            s.cached_tokens,
            s.gen_tokens,
            s.gen_s,
            s.prompt_ctx,
            s.gen_ctx,
            s.answers as i64,
            s.untimed as i64,
        ])?;
    }
    Ok(())
}

/// The values of the series `id` that differ from the last stored, one row at
/// the second of the first answer that says them (SH7), and the answers' sums
/// added to the row they were given under (SH10).
fn insert_marks(tx: &Transaction, id: i64, said: &[(u64, Values, Sums)]) -> rusqlite::Result<()> {
    if said.is_empty() {
        return Ok(());
    }
    let mut last = tx
        .query_row(
            "SELECT at, engine_version, settings FROM speed_marks WHERE series = ?1 \
             ORDER BY at DESC LIMIT 1",
            [id],
            |r| {
                let values = Values {
                    engine_version: r.get(1)?,
                    settings: r.get(2)?,
                };
                Ok((r.get::<_, i64>(0)?, values))
            },
        )
        .optional()?;
    for (at, values, sums) in said {
        let now = values
            .clone()
            .over(&last.as_ref().map(|(_, v)| v.clone()).unwrap_or_default());
        let row = match &last {
            // A row of a store that had no sums gets one with its first answer.
            Some((row, held)) if *held == now => (sums.answers > 0).then_some(*row),
            _ => {
                let at = *at as i64;
                tx.execute(
                    "INSERT OR REPLACE INTO speed_marks VALUES (?1, ?2, ?3, ?4)",
                    params![id, at, now.engine_version, now.settings],
                )?;
                tx.execute(
                    "DELETE FROM speed_spans WHERE series = ?1 AND at = ?2",
                    params![id, at],
                )?;
                last = Some((at, now));
                Some(at)
            }
        };
        if let Some(row) = row {
            add_span(tx, id, row, sums)?;
        }
    }
    Ok(())
}

/// Adds `s` to the sums of the mark at `at` of the series `id`.
fn add_span(tx: &Transaction, id: i64, at: i64, s: &Sums) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO speed_spans VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
         ON CONFLICT (series, at) DO UPDATE SET \
         prompt_tokens = prompt_tokens + excluded.prompt_tokens, \
         prompt_s = prompt_s + excluded.prompt_s, \
         prompt_ctx = prompt_ctx + excluded.prompt_ctx, \
         gen_tokens = gen_tokens + excluded.gen_tokens, \
         gen_s = gen_s + excluded.gen_s, \
         gen_ctx = gen_ctx + excluded.gen_ctx, \
         answers = answers + excluded.answers",
        params![
            id,
            at,
            s.prompt_tokens,
            s.prompt_s,
            s.prompt_ctx,
            s.gen_tokens,
            s.gen_s,
            s.gen_ctx,
            s.answers as i64,
        ],
    )?;
    Ok(())
}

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
    let mut stats = OpenStats::default();
    let mut conn = open_store(dir, &mut stats)?;
    match insert_rows(&mut conn, rows, fresh, None) {
        Ok(_) => Ok(()),
        Err(e) if is_bad_store(&e) => {
            // The store is corrupt or not a database after all: set it aside,
            // a fresh store takes its place, the write runs once more. The
            // old connection goes first: its close cleans the WAL files of
            // the store as it stands, before the rename.
            drop(conn);
            set_aside(dir)?;
            let mut conn = open_store(dir, &mut stats)?;
            insert_rows(&mut conn, rows, fresh, None)
                .map(|_| ())
                .map_err(store_error)
        }
        Err(e) => Err(store_error(e)),
    }
}

/// The rows into `conn`'s `buckets` table in one transaction: with `fresh`
/// the table is emptied first, so the store then holds exactly these rows.
/// With `speeds`, theirs are written in the same transaction, and the position
/// the store then holds is answered.
fn insert_rows(
    conn: &mut Connection,
    rows: &[Row],
    fresh: bool,
    speeds: Option<&SpeedsCommit>,
) -> rusqlite::Result<Saved> {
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
    let saved = match speeds {
        Some(speeds) => insert_speeds(&tx, speeds)?,
        None => Saved::default(),
    };
    tx.commit()?;
    Ok(saved)
}

/// The opens and `PRAGMA quick_check` runs a store's open path makes: the
/// committer counts them (M4e: one open and one check per open), the free
/// [`save`] path discards them.
#[derive(Default)]
struct OpenStats {
    opens: usize,
    quick_checks: usize,
}

/// Opens `<dir>/metrics.db` for writing: the busy timeout, the page size of
/// a new store ([`set_page_size`]) and the journal bound
/// ([`set_journal_bound`]), then the journal mode. A file that is
/// not a database, whose tables hold another schema, or whose data
/// pages fail `PRAGMA quick_check` is set aside as `metrics.db.bad` (an
/// older `.bad` gives way, and the WAL files go with the store they belong
/// to) and a fresh store takes its place, checked once more like every open,
/// so the save writes into this version's schema. A path that cannot be
/// opened at all (a file where the directory should be, a read-only
/// directory), or a check that itself fails, is an error and leaves the
/// store as it is.
fn open_store(dir: &Path, stats: &mut OpenStats) -> io::Result<Connection> {
    let conn = open_checked(dir, stats)?;
    // WAL with synchronous NORMAL: the commit is a minute's figures, a crash
    // may lose the last one, and the store never fsyncs on every commit.
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(store_error)?;
    conn.pragma_update(None, "synchronous", "NORMAL")
        .map_err(store_error)?;
    Ok(conn)
}

/// Opens `<dir>/metrics.db` with the busy timeout and reads its state
/// ([`store_state`]), the page size of a new store set once the state is
/// known ([`set_page_size`]) and the journal bound set the same way
/// ([`set_journal_bound`]). A store to set aside is set aside and replaced
/// by a fresh one, checked once more like every open: the Replace path runs
/// the check twice, on the store and then on the fresh one. The fresh store
/// that somehow still needs replacing is left to the write's own recovery,
/// which sets a store aside once more.
fn open_checked(dir: &Path, stats: &mut OpenStats) -> io::Result<Connection> {
    let conn = Connection::open(dir.join(FILE)).map_err(store_error)?;
    stats.opens += 1;
    // The busy timeout before the first statement: a store another
    // connection holds is waited on, not failed at once.
    conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
        .map_err(store_error)?;
    match store_state(&conn, stats) {
        StoreState::Good => {
            set_page_size(&conn)?;
            set_journal_bound(&conn)?;
        }
        // Not a database, another schema, or corrupt data: set aside, a
        // fresh store takes its place.
        StoreState::Replace => {
            drop(conn);
            set_aside(dir)?;
            let conn = Connection::open(dir.join(FILE)).map_err(store_error)?;
            stats.opens += 1;
            conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
                .map_err(store_error)?;
            // The fresh store is checked once more, as every open is: a
            // check that itself fails is the error.
            match store_state(&conn, stats) {
                StoreState::Failed(e) => return Err(store_error(e)),
                StoreState::Good | StoreState::Replace => {}
            }
            set_page_size(&conn)?;
            set_journal_bound(&conn)?;
            return Ok(conn);
        }
        // The check itself failed (the store locked by another connection,
        // an I/O error): the store stays, the failure is plain.
        StoreState::Failed(e) => return Err(store_error(e)),
    }
    Ok(conn)
}

/// The page size a new store is created with, set after the state reads it
/// and before any page is written, the journal mode of [`open_store`]
/// included: switching to WAL writes the header that fixes the size. On an
/// existing store the pragma changes nothing (see [`PAGE_SIZE`]).
fn set_page_size(conn: &Connection) -> io::Result<()> {
    conn.pragma_update(None, "page_size", PAGE_SIZE)
        .map_err(store_error)
}

/// The journal bound of a store whose state check passed (M4e2): the pragma
/// reads the database, so it runs once the state is known, where
/// [`set_page_size`] also runs. In WAL mode the WAL is truncated to the
/// bound after a checkpoint, so the store's WAL file never grows past it.
fn set_journal_bound(conn: &Connection) -> io::Result<()> {
    conn.pragma_update(None, "journal_size_limit", JOURNAL_SIZE_LIMIT)
        .map_err(store_error)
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

/// The state of `conn`: each table is absent (a fresh store takes the schema
/// above) or its creating statement is the one SQLite holds (`TABLE_HELD`,
/// `SPEED_TABLES`), and the data pages pass `PRAGMA quick_check`, run once per
/// call: [`StoreState::Good`]. The file is not a database, a table holds
/// another schema, or the check answers anything but `ok`:
/// [`StoreState::Replace`], set aside. A check that itself fails (the store
/// locked by another connection, an I/O error): [`StoreState::Failed`], the
/// store left as it is.
fn store_state(conn: &Connection, stats: &mut OpenStats) -> StoreState {
    for (name, held) in std::iter::once(("buckets", TABLE_HELD)).chain(SPEED_TABLES) {
        match conn.query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |row| row.get::<_, String>(0),
        ) {
            Ok(sql) => {
                if sql != held {
                    return StoreState::Replace;
                }
            }
            // No such table yet: a fresh store, or an earlier one.
            Err(rusqlite::Error::QueryReturnedNoRows) => {}
            // Not a database, or corrupt: set aside.
            Err(e) if is_bad_store(&e) => return StoreState::Replace,
            // Locked, or an I/O error: the store stays as it is.
            Err(e) => return StoreState::Failed(e),
        }
    }
    stats.quick_checks += 1;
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
    std::fs::rename(dir.join(FILE), dir.join(FILE_BAD)).map_err(|e| {
        io::Error::other(crate::strings::fill("observer-store-aside-failed", &[&e]))
    })?;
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

/// The identity of the file at `path`, `(dev, ino)` (M4e2): the identity
/// taken at the open is compared against the path's current metadata before
/// a held connection is reused, so a store replaced under the connection
/// drops it.
#[cfg(unix)]
fn file_ident(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(path)?;
    Ok((m.dev(), m.ino()))
}

/// On Windows, the volume's serial number and the file's index.
#[cfg(windows)]
fn file_ident(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    // No access asked: the file's facts only.
    let file = std::fs::OpenOptions::new().access_mode(0).open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: an open handle and a live struct.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Ok((u64::from(info.dwVolumeSerialNumber), index))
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

/// The store's connection held across commits (M4e), with the identity of
/// the store file as taken at the open (M4e2), `(dev, ino)`: the connection
/// is reused only while the path still names that file.
struct Held {
    conn: Connection,
    ident: (u64, u64),
}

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
    /// The speeds' batches, written with each commit (SH3).
    speeds: Option<Arc<Feed>>,
    /// The last failed commit's error text, for the streak's line.
    last_error: Option<String>,
    /// The store's connection with the file's identity, held across commits
    /// (M4e): opened at the first due tick, dropped after a failed write or
    /// once the path stops naming the file it was opened on (M4e2), so the
    /// next commit opens afresh.
    held: Option<Held>,
    /// The opens and checks this committer's store opens made (M4e).
    stats: OpenStats,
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
            speeds: None,
            last_error: None,
            held: None,
            stats: OpenStats::default(),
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

    /// The speeds' batches of `feed` are written with each commit (SH3).
    pub fn with_speeds(mut self, feed: Arc<Feed>) -> Self {
        self.speeds = Some(feed);
        self
    }

    /// How many times this committer opened the store (M4e).
    pub fn opens(&self) -> usize {
        self.stats.opens
    }

    /// How many `PRAGMA quick_check` runs this committer's opens made (M4e):
    /// one per open, two on the Replace path, where the store is checked,
    /// set aside and the fresh store checked once more.
    pub fn quick_checks(&self) -> usize {
        self.stats.quick_checks
    }

    /// `PRAGMA journal_size_limit` on the held connection, None while no
    /// connection is held (M4e2).
    pub fn journal_size_limit(&self) -> Option<i64> {
        self.held.as_ref().and_then(|held| {
            held.conn
                .query_row("PRAGMA journal_size_limit", [], |row| row.get(0))
                .ok()
        })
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
        // The seam stands in for the store's write, borrowed so a panic in
        // it leaves the seam in place; the store's write runs on the
        // committer, the held connection being its.
        // Taken even when the write fails: the lines are read again.
        let speeds = self.speeds.as_ref().map(|feed| SpeedsCommit {
            batch: feed.take(),
            now_s,
        });
        let result = match self.saver.as_ref() {
            Some(saver) => saver(),
            None => self.write(&rows, write_all, speeds.as_ref()),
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

    /// Writes `rows` through the held connection, opening the store when no
    /// connection is held. The held connection is reused only while the
    /// path still names the file it was opened on: the file's identity,
    /// `(dev, ino)` taken at the open, matching the path's current metadata
    /// (M4e2). A store removed, or another store renamed over the path,
    /// drops the connection, and the next commit opens the file at the path
    /// afresh. A failed write lets the connection go, so the next commit
    /// opens afresh. A store that turns out corrupt or not a database is set
    /// aside, a fresh store takes its place and the write runs once more.
    fn write(
        &mut self,
        rows: &[Row],
        fresh: bool,
        speeds: Option<&SpeedsCommit>,
    ) -> io::Result<()> {
        let path = self.dir.join(FILE);
        // The path gone, or naming another file, drops the held connection:
        // the next commit opens the file at the path afresh (M4e2).
        if self
            .held
            .as_ref()
            .is_some_and(|held| file_ident(&path).ok() != Some(held.ident))
        {
            self.held = None;
        }
        let (mut conn, ident) = match self.held.take() {
            Some(Held { conn, ident }) => (conn, ident),
            None => {
                let conn = open_store(&self.dir, &mut self.stats)?;
                (conn, file_ident(&path)?)
            }
        };
        match insert_rows(&mut conn, rows, fresh, speeds) {
            Ok(saved) => {
                self.held = Some(Held { conn, ident });
                self.saved(saved);
                Ok(())
            }
            Err(e) if is_bad_store(&e) => {
                // The store is corrupt or not a database after all: set it
                // aside, a fresh store takes its place, the write runs once
                // more. The old connection goes first: its close cleans the
                // WAL files of the store as it stands, before the rename.
                drop(conn);
                set_aside(&self.dir)?;
                let mut reopened = open_store(&self.dir, &mut self.stats)?;
                let reopened_ident = file_ident(&path)?;
                match insert_rows(&mut reopened, rows, fresh, speeds) {
                    Ok(saved) => {
                        self.held = Some(Held {
                            conn: reopened,
                            ident: reopened_ident,
                        });
                        self.saved(saved);
                        Ok(())
                    }
                    Err(e) => {
                        self.held = None;
                        Err(store_error(e))
                    }
                }
            }
            Err(e) => {
                self.held = None;
                Err(store_error(e))
            }
        }
    }

    /// Tells the feed what the store holds after a commit.
    fn saved(&self, saved: Saved) {
        if let Some(feed) = &self.speeds {
            feed.set_saved(saved);
        }
    }
}

/// A panic's payload as the last error's text: the message of a `&str` or
/// `String` panic, the `observer-commit-panicked` text of the strings file
/// for any other payload.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        crate::strings::t("observer-commit-panicked")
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
