//! M4 tests: the observer's SQLite store over a temp dir (no thread, no
//! sleep, no real root). ARCHITECTURE.md, "Where: in memory, and SQLite in the
//! observer's `StateDirectory`".

use super::super::sampler::{Reader, Sampler};
use super::super::sensors::{Clock, Reading, SensorReader, Source};
use super::super::store::{
    commit_due, load, save, Committer, Outcome, StreakLog, BUSY_TIMEOUT_MS, COMMIT_EVERY_S,
};
use pai_core::node_sample::Bucket;
use pai_core::node_sample::{GpuSample, History, RamUse, Sample, TIERS};
use pai_core::node_sensors::{CardReading, BUSY_NO_SOURCE, TEMP_NO_SOURCE};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const T0: u64 = 1_700_000_000;

fn series() -> [&'static str; 3] {
    ["cpu", "ram", "vram:0000:03:00.0"]
}

/// `secs` seconds of data, one value a second per series, ending at `T0 + secs`.
fn filled(secs: u64) -> History {
    let mut h = History::new();
    for t in 0..secs {
        for (i, s) in series().iter().enumerate() {
            h.add(s, T0 + t, (t * 7919 + i as u64 * 104_729) % 100_003);
        }
    }
    h
}

fn same_buckets(a: &History, b: &History, now: u64) {
    assert_eq!(a.series_names(), b.series_names());
    for name in a.series_names() {
        for tier in 0..TIERS.len() {
            assert_eq!(
                a.buckets(&name, tier, now),
                b.buckets(&name, tier, now),
                "{name} tier {tier}"
            );
        }
    }
}

fn seeded_sampler() -> Sampler {
    let reader: Reader = Box::new(|_, _| Sample {
        gpus: vec![GpuSample {
            pci: "0000:03:00.0".into(),
            memory: Ok(pai_core::host::LiveMemory {
                total_mib: 100,
                used_mib: 42,
            }),
        }],
        ram: Ok(RamUse {
            total_mib: 1000,
            used_mib: 500,
        }),
        cpu: Ok(250),
    });
    sealed_sampler(reader)
}

/// A sampler whose sensors answer nothing: the system's would read this
/// machine's cards, and a card at a fixture's PCI address would add series.
fn sealed_sampler(reader: Reader) -> Sampler {
    let sensors: SensorReader = Arc::new(|_, source| match source {
        Source::Card(_) => Reading::Card(CardReading::none(BUSY_NO_SOURCE, TEMP_NO_SOURCE)),
        Source::Cpu | Source::Ram => Reading::Temp(Err(TEMP_NO_SOURCE)),
    });
    let clock: Clock = Arc::new(|| Duration::ZERO);
    Sampler::with_sensors(std::path::PathBuf::new(), reader, sensors, clock)
}

fn at(t: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(t)
}

/// A path that cannot be a store: a plain file where the directory should be.
fn not_a_dir() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("occupied");
    std::fs::write(&p, b"x").unwrap();
    (tmp, p)
}

#[test]
fn m4_the_commit_cadence_is_sixty_seconds() {
    assert_eq!(COMMIT_EVERY_S, 60);
    assert!(!commit_due(1000, 1000));
    assert!(!commit_due(1000, 1059));
    assert!(commit_due(1000, 1060));
    assert!(commit_due(1000, 5000));
}

/// D4: a wall clock that stepped back makes the next tick due, and the
/// cadence restarts from the new time.
#[test]
fn m4_a_clock_that_went_back_is_due_and_the_cadence_restarts() {
    assert!(commit_due(1000, 900));
    let tmp = tempfile::tempdir().unwrap();
    let sampler = seeded_sampler();
    sampler.step(at(T0));
    let mut c = Committer::new(tmp.path(), T0);
    assert_eq!(c.tick(&sampler, T0 + 60), Outcome::Committed);
    let back = T0 - 10_000;
    assert_eq!(c.tick(&sampler, back), Outcome::Committed);
    assert_eq!(c.tick(&sampler, back + 59), Outcome::NotDue);
    assert_eq!(c.tick(&sampler, back + 60), Outcome::Committed);
    assert_eq!(c.tick(&sampler, back + 119), Outcome::NotDue);
    assert_eq!(c.tick(&sampler, back + 120), Outcome::Committed);
}

#[test]
fn m4_save_then_load_gives_equal_buckets_for_every_tier() {
    let tmp = tempfile::tempdir().unwrap();
    let now = T0 + 7200;
    let h = filled(7200);
    save(tmp.path(), &h).unwrap();
    let back = load(tmp.path(), now);
    assert_eq!(back.series_count(), 3);
    same_buckets(&h, &back, now);
    // Not vacuous: real counts came back.
    assert!(back.buckets("cpu", 0, now).iter().any(|b| b.count > 0));
}

#[test]
fn m4_a_second_save_overwrites_in_place() {
    let tmp = tempfile::tempdir().unwrap();
    save(tmp.path(), &filled(600)).unwrap();
    let bigger = filled(1200);
    save(tmp.path(), &bigger).unwrap();
    same_buckets(&bigger, &load(tmp.path(), T0 + 1200), T0 + 1200);
}

#[test]
fn m4_the_downtime_reads_as_a_gap() {
    let tmp = tempfile::tempdir().unwrap();
    let h = filled(1800);
    save(tmp.path(), &h).unwrap();
    // Back up 10 minutes after the last sample.
    let now = T0 + 1800 + 600;
    let back = load(tmp.path(), now);
    let b = back.buckets("cpu", 0, now);
    let down: Vec<_> = b.iter().filter(|b| b.start >= T0 + 1800).collect();
    assert!(!down.is_empty());
    assert!(down.iter().all(|b| b.count == 0), "{down:?}");
    let kept = b.iter().filter(|b| b.count > 0).count();
    assert_eq!(kept, 1800 / 5, "the data before the stop stays");
    // New samples after the restart land beside the gap, not in it.
    let mut back = back;
    back.add("cpu", now, 9);
    let b = back.buckets("cpu", 0, now);
    assert_eq!(b.last().unwrap().count, 1);
    assert_eq!(b[b.len() - 2].count, 0);
}

#[test]
fn m4_data_older_than_a_tiers_retention_is_dropped_at_load() {
    let tmp = tempfile::tempdir().unwrap();
    save(tmp.path(), &filled(600)).unwrap();
    let now = T0 + 600 + 2 * 3600; // two hours later: past the 1 h tier
    let back = load(tmp.path(), now);
    assert!(back.buckets("cpu", 0, now).iter().all(|b| b.count == 0));
    assert!(back.buckets("cpu", 1, now).iter().any(|b| b.count > 0));
    assert!(back.buckets("cpu", 4, now).iter().any(|b| b.count > 0));
}

#[test]
fn m4_buckets_after_the_restore_time_are_dropped() {
    // A clock that ran ahead when the store was written.
    let tmp = tempfile::tempdir().unwrap();
    save(tmp.path(), &filled(1000)).unwrap();
    let now = T0 + 500;
    let mut back = load(tmp.path(), now);
    for tier in 0..TIERS.len() {
        assert!(
            back.buckets("cpu", tier, now)
                .iter()
                .all(|b| b.count == 0 || b.start <= now),
            "tier {tier}"
        );
    }
    // The ring did not keep the future: a new value there starts at count 1.
    back.add("cpu", T0 + 900, 5);
    let b = back.buckets("cpu", 0, T0 + 900);
    assert_eq!(b.last().unwrap().count, 1);
}

#[test]
fn m4_a_missing_or_unreadable_store_loads_empty() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(load(&tmp.path().join("absent"), T0).series_count(), 0);
    assert_eq!(load(tmp.path(), T0).series_count(), 0);
    std::fs::write(tmp.path().join("metrics.db"), b"not a database at all").unwrap();
    assert_eq!(load(tmp.path(), T0).series_count(), 0);
}

#[test]
fn m4_save_to_a_path_that_is_a_file_fails_without_panic() {
    let (_tmp, p) = not_a_dir();
    assert!(save(&p, &filled(60)).is_err());
}

#[cfg(unix)]
#[test]
fn m4_save_to_a_read_only_dir_fails_without_panic() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
    let denied = std::fs::File::create(tmp.path().join("probe")).is_err();
    let r = save(tmp.path(), &filled(60));
    std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    if denied {
        assert!(r.is_err());
    } // running as root: nothing can be read-only, nothing to pin
}

#[test]
fn m4_the_committer_commits_when_due_and_not_before() {
    let tmp = tempfile::tempdir().unwrap();
    let sampler = seeded_sampler();
    sampler.step(at(T0));
    let mut c = Committer::new(tmp.path(), T0);
    assert_eq!(c.tick(&sampler, T0 + 59), Outcome::NotDue);
    assert_eq!(c.tick(&sampler, T0 + 60), Outcome::Committed);
    assert_eq!(c.tick(&sampler, T0 + 61), Outcome::NotDue);
    assert_eq!(c.tick(&sampler, T0 + 119), Outcome::NotDue);
    assert_eq!(c.tick(&sampler, T0 + 120), Outcome::Committed);
}

#[test]
fn m4_a_restart_keeps_the_tiers() {
    let tmp = tempfile::tempdir().unwrap();
    let a = seeded_sampler();
    for t in 0..120 {
        a.step(at(T0 + t));
    }
    let mut c = Committer::new(tmp.path(), T0);
    assert_eq!(c.tick(&a, T0 + 120), Outcome::Committed);
    drop((a, c));
    // The new process: a fresh sampler, restored, a minute later.
    let b = seeded_sampler();
    let now = T0 + 180;
    b.restore(load(tmp.path(), now));
    let tiers = |s: &Sampler| {
        s.with_history(|h| {
            (0..TIERS.len())
                .map(|t| h.buckets("cpu", t, now))
                .collect::<Vec<_>>()
        })
    };
    let restored = tiers(&b);
    assert!(restored[0].iter().any(|b| b.count > 0));
    assert_eq!(b.with_history(|h| h.series_count()), 3);
    // And Live is empty until the first second.
    assert!(b.live()["sample"].is_null());
}

#[test]
fn m4_an_unwritable_store_fails_the_commit_and_live_keeps_answering() {
    let (_tmp, p) = not_a_dir();
    let sampler = seeded_sampler();
    sampler.step(at(T0));
    let mut c = Committer::new(&p, T0);
    assert_eq!(c.tick(&sampler, T0 + 60), Outcome::Failed);
    // The next attempt is a minute later, not at once.
    assert_eq!(c.tick(&sampler, T0 + 61), Outcome::NotDue);
    sampler.step(at(T0 + 62));
    assert_eq!(sampler.live()["sample"]["time"], T0 + 62);
    assert_eq!(sampler.with_history(|h| h.series_count()), 3);
    assert_eq!(c.tick(&sampler, T0 + 120), Outcome::Failed);
}

/// The steady-state size and write volume of one simulated hour: 34 series
/// with full rings, a sample a second, a `Committer` ticking each second, so
/// 60 commits (the first writes everything, the others the touched slots).
/// Prints `M4 MEASURE`: the commits, the store's bytes (the dir's files, a
/// WAL included) and the bytes this process wrote during the ticks only
/// (`wchar`, other tests add noise). The bound is a generous ceiling.
#[test]
fn m4_one_simulated_hour_file_size_and_bytes_written() {
    fn wchar() -> u64 {
        std::fs::read_to_string("/proc/self/io")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find_map(|l| l.strip_prefix("wchar: ")?.trim().parse().ok())
            })
            .unwrap_or(0)
    }
    let tmp = tempfile::tempdir().unwrap();
    let sampler = wide_sampler();
    sampler.restore(full_rings());
    let mut c = Committer::new(tmp.path(), T0);
    let mut written = 0u64;
    let mut commits = 0;
    let mut steady_rows = 0;
    for t in 0..3600u64 {
        sampler.step(at(T0 + t));
        let before = wchar();
        let outcome = c.tick(&sampler, T0 + t);
        let after = wchar();
        if outcome == Outcome::Committed {
            commits += 1;
            written += after.saturating_sub(before);
            if commits > 1 {
                steady_rows += c.rows_written();
            }
        }
    }
    let size: u64 = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum();
    eprintln!(
        "M4 MEASURE: {commits} commits, store {size} bytes in the dir, {written} bytes \
         written by the commits (wchar), {steady_rows} rows written after the first commit"
    );
    assert_eq!(commits, 59);
    assert!(size > 0 && size < 64 * 1024 * 1024, "{size}");
    assert!(written < 512 * 1024 * 1024, "{written}");
}

// ---- M4c: the review's four defects ----

fn pci(i: usize) -> String {
    format!("0000:{i:02x}:00.0")
}

/// A reader with 32 cards: 34 series.
fn wide_sampler() -> Sampler {
    let reader: Reader = Box::new(|_, _| Sample {
        gpus: (0..32)
            .map(|i| GpuSample {
                pci: pci(i),
                memory: Ok(pai_core::host::LiveMemory {
                    total_mib: 100,
                    used_mib: 42,
                }),
            })
            .collect(),
        ram: Ok(RamUse {
            total_mib: 1000,
            used_mib: 500,
        }),
        cpu: Ok(250),
    });
    sealed_sampler(reader)
}

/// 34 series with every slot of every tier held, ending at `T0`.
fn full_rings() -> History {
    let mut h = History::new();
    let mut names: Vec<String> = vec!["cpu".into(), "ram".into()];
    names.extend((0..32).map(|i| format!("vram:{}", pci(i))));
    for name in &names {
        for (tier, t) in TIERS.iter().enumerate() {
            let current = T0 / t.step_s;
            for k in 0..t.buckets as u64 {
                let start = (current - k) * t.step_s;
                assert!(h.insert(
                    name,
                    tier,
                    Bucket {
                        start,
                        min: 1,
                        avg: 2.0,
                        max: 3,
                        count: 1
                    }
                ));
            }
        }
    }
    assert_eq!(h.series_count(), 34);
    h
}

/// D1: the first commit writes every slot, the next ones only the slots the
/// minute touched, and a load after several commits still equals the history.
#[test]
fn m4c_a_commit_writes_only_the_slots_touched_since_the_last() {
    let tmp = tempfile::tempdir().unwrap();
    let sampler = wide_sampler();
    sampler.restore(full_rings());
    let mut c = Committer::new(tmp.path(), T0);
    for t in 0..60 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 60), Outcome::Committed);
    assert!(
        c.rows_written() >= 34 * 3000,
        "the first commit writes the rings: {}",
        c.rows_written()
    );
    for round in 1..=3u64 {
        for t in 0..60 {
            sampler.step(at(T0 + 60 * round + t));
        }
        assert_eq!(c.tick(&sampler, T0 + 60 * (round + 1)), Outcome::Committed);
        let w = c.rows_written();
        assert!(w > 0, "the touched slots are written");
        assert!(w <= 34 * 20, "round {round}: {w} rows");
    }
    let now = T0 + 240;
    let back = load(tmp.path(), now);
    sampler.with_history(|h| same_buckets(h, &back, now));
}

/// D2: a failure prints once per streak, with the error text.
#[test]
fn m4c_the_streak_line_prints_once_and_carries_the_error() {
    let mut log = StreakLog::new();
    let line = log
        .note(&Outcome::Failed, "disk full")
        .expect("first failure prints");
    assert!(line.contains("disk full"), "{line}");
    assert!(!line.contains("{error}"), "{line}");
    assert_eq!(log.note(&Outcome::NotDue, ""), None);
    assert_eq!(
        log.note(&Outcome::Failed, "disk full"),
        None,
        "NotDue does not end a streak"
    );
    assert_eq!(log.note(&Outcome::Committed, ""), None);
    let again = log
        .note(&Outcome::Failed, "read-only")
        .expect("a new streak prints");
    assert!(again.contains("read-only"), "{again}");
}

/// D2: the string has a slot for the error.
#[test]
fn m4c_the_store_failed_string_has_an_error_slot() {
    let strings = include_str!("../../../core/strings/cli.toml");
    let line = strings
        .lines()
        .find(|l| l.starts_with("observer-store-failed"))
        .expect("the key");
    assert!(line.contains("({0})"), "{line}");
    assert!(!line.contains("{error}"), "{line}");
}

fn good_history() -> History {
    filled(900)
}

/// D3: a file that is not a database is set aside as `.bad` and a fresh
/// store takes the save.
#[test]
fn m4c_a_garbage_store_is_renamed_bad_and_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("metrics.db"),
        b"garbage, not sqlite at all, 0123456789",
    )
    .unwrap();
    let h = good_history();
    save(tmp.path(), &h).expect("the save recovers");
    assert!(tmp.path().join("metrics.db.bad").exists());
    same_buckets(&h, &load(tmp.path(), T0 + 900), T0 + 900);
}

/// D3: a `buckets` table of another schema is set aside the same way.
#[test]
fn m4c_a_store_with_another_schema_is_renamed_bad_and_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let conn = rusqlite::Connection::open(tmp.path().join("metrics.db")).unwrap();
        conn.execute_batch("CREATE TABLE buckets (x TEXT); INSERT INTO buckets VALUES ('a');")
            .unwrap();
    }
    let h = good_history();
    save(tmp.path(), &h).expect("the save recovers");
    assert!(tmp.path().join("metrics.db.bad").exists());
    same_buckets(&h, &load(tmp.path(), T0 + 900), T0 + 900);
}

/// A commit that panics does not kill the caller: the guarded tick answers
/// Failed, and the next due tick still works.
#[test]
fn m4c_a_panicking_commit_does_not_kill_the_caller() {
    let tmp = tempfile::tempdir().unwrap();
    let sampler = seeded_sampler();
    sampler.step(at(T0));
    let mut c = Committer::with_saver(tmp.path(), T0, Box::new(|| panic!("saver exploded")));
    assert_eq!(c.tick_guarded(&sampler, T0 + 60), Outcome::Failed);
    assert_eq!(c.tick_guarded(&sampler, T0 + 61), Outcome::NotDue);
    assert_eq!(c.tick_guarded(&sampler, T0 + 120), Outcome::Failed);
    assert_eq!(sampler.live()["sample"]["time"], T0);
}

// ---- M4d: the second re-review ----

/// How a seamed commit answers: 0 takes, 1 fails, 2 panics.
fn modal_saver(mode: std::sync::Arc<std::sync::atomic::AtomicU8>) -> super::super::store::Saver {
    use std::sync::atomic::Ordering::SeqCst;
    Box::new(move || match mode.load(SeqCst) {
        0 => Ok(()),
        1 => Err(std::io::Error::other("seamed failure")),
        _ => panic!("seamed panic"),
    })
}

fn stored_rows(s: &Sampler) -> usize {
    s.with_history(|h| h.stored().count())
}

/// X1: after a failed commit the next one writes every slot, whatever
/// samples closed their buckets meanwhile.
#[test]
fn m4d_the_commit_after_a_failed_one_writes_everything() {
    use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
    let tmp = tempfile::tempdir().unwrap();
    let mode = std::sync::Arc::new(AtomicU8::new(0));
    let sampler = seeded_sampler();
    let mut c = Committer::with_saver(tmp.path(), T0, modal_saver(mode.clone()));
    for t in 0..60 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 60), Outcome::Committed);
    mode.store(1, SeqCst);
    for t in 60..120 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 120), Outcome::Failed);
    mode.store(0, SeqCst);
    for t in 120..180 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 180), Outcome::Committed);
    assert_eq!(c.rows_written(), stored_rows(&sampler));
}

/// X1: the same after a commit that panicked, and its error text is not empty.
#[test]
fn m4d_the_commit_after_a_panicked_one_writes_everything() {
    use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
    let tmp = tempfile::tempdir().unwrap();
    let mode = std::sync::Arc::new(AtomicU8::new(0));
    let sampler = seeded_sampler();
    let mut c = Committer::with_saver(tmp.path(), T0, modal_saver(mode.clone()));
    for t in 0..60 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick_guarded(&sampler, T0 + 60), Outcome::Committed);
    mode.store(2, SeqCst);
    for t in 60..120 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick_guarded(&sampler, T0 + 120), Outcome::Failed);
    let e = c.last_error().expect("a panic leaves an error text");
    assert!(e.contains("seamed panic"), "{e:?}");
    mode.store(0, SeqCst);
    for t in 120..180 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick_guarded(&sampler, T0 + 180), Outcome::Committed);
    assert_eq!(c.rows_written(), stored_rows(&sampler));
}

/// X1 end to end: the store's directory goes away for a failed commit and
/// comes back; the next load equals the history. Not on Windows: it lets
/// nobody move the folder of a file SQLite holds open.
#[cfg(unix)]
#[test]
fn m4d_a_store_that_was_unreachable_for_a_commit_catches_up() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("store");
    let away = tmp.path().join("store.away");
    std::fs::create_dir(&dir).unwrap();
    let sampler = seeded_sampler();
    let mut c = Committer::new(&dir, T0);
    for t in 0..60 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 60), Outcome::Committed);
    std::fs::rename(&dir, &away).unwrap();
    for t in 60..120 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 120), Outcome::Failed);
    std::fs::rename(&away, &dir).unwrap();
    for t in 120..180 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 180), Outcome::Committed);
    let now = T0 + 180;
    let back = load(&dir, now);
    sampler.with_history(|h| same_buckets(h, &back, now));
}

/// X2: samples added after the wall clock stepped back are written.
#[test]
fn m4d_samples_after_a_clock_step_back_are_written() {
    let tmp = tempfile::tempdir().unwrap();
    let sampler = seeded_sampler();
    let mut c = Committer::new(tmp.path(), T0);
    for t in 0..60 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 60), Outcome::Committed);
    // The clock goes back 30 s: new samples land in buckets already stored.
    for t in 30..46 {
        sampler.step(at(T0 + t));
    }
    assert_eq!(c.tick(&sampler, T0 + 46), Outcome::Committed);
    let now = T0 + 46;
    let back = load(tmp.path(), now);
    sampler.with_history(|h| same_buckets(h, &back, now));
}

/// X3: healthy stores are never set aside (a day-one guard).
#[test]
fn m4d_two_saves_in_a_row_leave_no_bad_file() {
    let tmp = tempfile::tempdir().unwrap();
    let h = filled(900);
    save(tmp.path(), &h).unwrap();
    save(tmp.path(), &h).unwrap();
    assert!(!tmp.path().join("metrics.db.bad").exists());
    same_buckets(&h, &load(tmp.path(), T0 + 900), T0 + 900);
}

/// X3: a store another connection holds locked is a failed commit, not a
/// reason to set the healthy file aside.
#[test]
fn m4d_a_locked_store_is_not_set_aside() {
    let tmp = tempfile::tempdir().unwrap();
    let h = filled(900);
    save(tmp.path(), &h).unwrap();
    let other = rusqlite::Connection::open(tmp.path().join("metrics.db")).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let started = std::time::Instant::now();
    let saved = save(tmp.path(), &filled(1200));
    eprintln!("M4E locked-store save took {:?}", started.elapsed());
    assert!(saved.is_err(), "a locked store is a failed save");
    assert!(
        started.elapsed() < Duration::from_millis(BUSY_TIMEOUT_MS + 1500),
        "{:?}",
        started.elapsed()
    );
    assert!(!tmp.path().join("metrics.db.bad").exists());
    drop(other);
    same_buckets(&h, &load(tmp.path(), T0 + 900), T0 + 900);
}

/// X3: a store whose schema reads but whose data pages are corrupt is set
/// aside and replaced.
#[test]
fn m4d_a_store_with_corrupt_data_pages_is_recovered() {
    use std::io::{Seek, SeekFrom, Write};
    let tmp = tempfile::tempdir().unwrap();
    save(tmp.path(), &filled(1800)).unwrap();
    let path = tmp.path().join("metrics.db");
    let len = std::fs::metadata(&path).unwrap().len();
    assert!(len > 8192, "{len}");
    let mut f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.seek(SeekFrom::Start(4096)).unwrap();
    f.write_all(&vec![0xAB; (len - 4096) as usize]).unwrap();
    drop(f);
    let h = filled(900);
    save(tmp.path(), &h).expect("the save recovers");
    assert!(tmp.path().join("metrics.db.bad").exists());
    same_buckets(&h, &load(tmp.path(), T0 + 900), T0 + 900);
}

// ---- M4e: the low-priority follow-ups of M4d's review ----

/// 1: one connection across commits: the store is opened once and
/// `quick_check` runs once per open, however many commits follow.
#[test]
fn m4e_the_store_is_opened_once_across_commits() {
    let tmp = tempfile::tempdir().unwrap();
    let sampler = seeded_sampler();
    let mut c = Committer::new(tmp.path(), T0);
    for t in 0..600u64 {
        sampler.step(at(T0 + t));
        c.tick(&sampler, T0 + t);
    }
    assert_eq!(c.opens(), 1, "nine commits, one open");
    assert_eq!(c.quick_checks(), 1, "one check per open");
}

/// 1: a set-aside store is reopened and checked once more, and then the
/// connection stays: the counts do not grow with later commits.
#[test]
fn m4e_a_set_aside_reopens_then_the_connection_stays() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("metrics.db"), b"not a database at all").unwrap();
    let sampler = seeded_sampler();
    let mut c = Committer::new(tmp.path(), T0);
    let due = T0 + COMMIT_EVERY_S;
    sampler.step(at(due));
    assert_eq!(c.tick(&sampler, due), Outcome::Committed);
    assert!(tmp.path().join("metrics.db.bad").exists());
    let (opens, checks) = (c.opens(), c.quick_checks());
    assert!(opens >= 1 && checks >= 1, "{opens} {checks}");
    for t in 1..300u64 {
        sampler.step(at(due + t));
        c.tick(&sampler, due + t);
    }
    assert_eq!((c.opens(), c.quick_checks()), (opens, checks));
}

fn page_size(path: &std::path::Path) -> i64 {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .unwrap()
}

/// 2: a new store is created with 1024-byte pages.
#[test]
fn m4e_a_new_store_has_1024_byte_pages() {
    let tmp = tempfile::tempdir().unwrap();
    save(tmp.path(), &filled(900)).unwrap();
    assert_eq!(page_size(&tmp.path().join("metrics.db")), 1024);
}

/// 2: an existing store keeps its page size (a day-one guard: no VACUUM).
#[test]
fn m4e_an_existing_store_keeps_its_page_size() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("metrics.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "page_size", 4096).unwrap();
        conn.execute_batch(
            "CREATE TABLE buckets (series TEXT NOT NULL, tier INTEGER NOT NULL, \
             slot INTEGER NOT NULL, start INTEGER NOT NULL, min INTEGER NOT NULL, \
             avg REAL NOT NULL, max INTEGER NOT NULL, count INTEGER NOT NULL, \
             PRIMARY KEY (series, tier, slot)) WITHOUT ROWID",
        )
        .unwrap();
    }
    assert_eq!(page_size(&path), 4096);
    save(tmp.path(), &filled(900)).unwrap();
    assert_eq!(page_size(&path), 4096);
    assert!(!tmp.path().join("metrics.db.bad").exists());
}

/// 3: the store sets a short, non-zero busy timeout.
#[test]
fn m4e_the_busy_timeout_is_short_but_set() {
    let ms = std::hint::black_box(BUSY_TIMEOUT_MS);
    assert!(ms > 0 && ms <= 500, "{ms}");
}

/// 4: the two error texts live in cli.toml, behind keys, not in store.rs.
#[test]
fn m4e_the_store_error_texts_are_in_the_strings_file() {
    let src = include_str!("store.rs");
    let prod = src.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    assert!(!prod.contains("\"the commit panicked\""));
    assert!(!prod.contains("setting the store aside failed"));
    let strings = include_str!("../../../core/strings/cli.toml");
    let panicked = strings
        .lines()
        .find(|l| l.starts_with("observer-commit-panicked"))
        .expect("key observer-commit-panicked");
    assert!(panicked.contains("the commit panicked"), "{panicked}");
    let aside = strings
        .lines()
        .find(|l| l.starts_with("observer-store-aside-failed"))
        .expect("key observer-store-aside-failed");
    assert!(
        aside.contains("setting the store aside failed: {0}"),
        "{aside}"
    );
}

/// 4: a panic with a payload that is no text gives the keyed text.
#[test]
fn m4e_a_non_text_panic_reads_as_the_keyed_text() {
    let tmp = tempfile::tempdir().unwrap();
    let sampler = seeded_sampler();
    sampler.step(at(T0));
    let mut c = Committer::with_saver(tmp.path(), T0, Box::new(|| std::panic::panic_any(7u32)));
    assert_eq!(c.tick_guarded(&sampler, T0 + 60), Outcome::Failed);
    assert_eq!(c.last_error(), Some("the commit panicked"));
}

/// 4: a store that cannot be set aside fails with the keyed text and the
/// OS error in its slot.
#[test]
fn m4e_a_failed_set_aside_reads_as_the_keyed_text() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("metrics.db"), b"garbage").unwrap();
    // A non-empty directory where the `.bad` name goes: the rename fails.
    let bad = tmp.path().join("metrics.db.bad");
    std::fs::create_dir(&bad).unwrap();
    std::fs::write(bad.join("keep"), b"x").unwrap();
    let e = save(tmp.path(), &filled(900)).expect_err("the set-aside fails");
    assert!(
        e.to_string()
            .starts_with("setting the store aside failed: "),
        "{e}"
    );
}

// ---- M4e2: the held connection and the path it was opened on ----

/// A committer started at `T0` that has committed once, at `T0 + 60`.
fn committed_once(dir: &std::path::Path) -> (Committer, Sampler) {
    let sampler = seeded_sampler();
    let mut c = Committer::new(dir, T0);
    commit_at(&mut c, &sampler, T0 + COMMIT_EVERY_S);
    assert_eq!(c.opens(), 1);
    (c, sampler)
}

fn commit_at(c: &mut Committer, sampler: &Sampler, t: u64) {
    sampler.step(at(t));
    assert_eq!(c.tick(sampler, t), Outcome::Committed, "commit at {t}");
}

/// The newest tier-0 bucket start the store at `path` holds.
fn newest_start(path: &std::path::Path) -> Option<i64> {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row("SELECT MAX(start) FROM buckets WHERE tier = 0", [], |r| {
            r.get(0)
        })
        .unwrap()
}

/// M4e2 (a): a store removed with its WAL files is created again by the
/// next commit, which holds the new rows. Not on Windows, nor the next two:
/// it lets nobody remove or replace a file SQLite holds open.
#[cfg(unix)]
#[test]
fn m4e2_a_removed_store_and_its_wal_files_come_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut c, sampler) = committed_once(tmp.path());
    for f in ["metrics.db", "metrics.db-wal", "metrics.db-shm"] {
        let _ = std::fs::remove_file(tmp.path().join(f));
    }
    let second = T0 + 2 * COMMIT_EVERY_S;
    commit_at(&mut c, &sampler, second);
    assert_eq!(c.opens(), 2);
    assert_eq!(
        newest_start(&tmp.path().join("metrics.db")),
        Some(second as i64)
    );
}

/// M4e2 (b): another store renamed over the path under the held connection:
/// the next commit lands in the file at the path, not in the unlinked inode.
#[cfg(unix)]
#[test]
fn m4e2_a_store_replaced_under_the_connection_gets_the_next_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut c, sampler) = committed_once(tmp.path());
    let other = tempfile::tempdir().unwrap();
    save(other.path(), &filled(30)).unwrap();
    let path = tmp.path().join("metrics.db");
    std::fs::rename(other.path().join("metrics.db"), &path).unwrap();
    // The replacement carries no WAL: the old store's files go with it.
    for f in ["metrics.db-wal", "metrics.db-shm"] {
        let _ = std::fs::remove_file(tmp.path().join(f));
    }
    assert!(
        newest_start(&path) < Some((T0 + COMMIT_EVERY_S) as i64),
        "the replacement, not the first commit"
    );
    let second = T0 + 2 * COMMIT_EVERY_S;
    commit_at(&mut c, &sampler, second);
    assert_eq!(
        newest_start(&path),
        Some(second as i64),
        "the commit is in the file at the path"
    );
    assert_eq!(c.opens(), 2);
}

/// M4e2 (b): the same when the file is deleted and created again by a
/// store of another origin.
#[cfg(unix)]
#[test]
fn m4e2_a_store_deleted_and_recreated_gets_the_next_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut c, sampler) = committed_once(tmp.path());
    let path = tmp.path().join("metrics.db");
    std::fs::remove_file(&path).unwrap();
    save(tmp.path(), &filled(30)).unwrap();
    let second = T0 + 2 * COMMIT_EVERY_S;
    commit_at(&mut c, &sampler, second);
    assert_eq!(newest_start(&path), Some(second as i64));
    assert_eq!(c.opens(), 2);
}

/// M4e2 (c): a write that fails (another connection holds the write lock),
/// then a commit once the cause is gone: one more open, the rows in the store.
#[test]
fn m4e2_a_commit_after_a_failed_write_opens_once_more() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut c, sampler) = committed_once(tmp.path());
    let path = tmp.path().join("metrics.db");
    let other = rusqlite::Connection::open(&path).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let failed = T0 + 2 * COMMIT_EVERY_S;
    sampler.step(at(failed));
    assert_eq!(c.tick(&sampler, failed), Outcome::Failed);
    drop(other);
    let third = T0 + 3 * COMMIT_EVERY_S;
    commit_at(&mut c, &sampler, third);
    assert_eq!(c.opens(), 2);
    assert_eq!(newest_start(&path), Some(third as i64));
}

/// M4e2 (d): the WAL is bounded by `PRAGMA journal_size_limit` of 1 MiB on
/// the committer's connection, read through the accessor (a file size is
/// load dependent: the WAL only shrinks at the next checkpoint).
#[test]
fn m4e2_the_wal_is_bounded_to_one_mib() {
    let tmp = tempfile::tempdir().unwrap();
    let (c, _sampler) = committed_once(tmp.path());
    assert_eq!(c.journal_size_limit(), Some(1_048_576));
}
