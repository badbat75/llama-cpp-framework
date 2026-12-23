//! M2 tests: the sampler's step over a fixture root and given wall times, and
//! the `Live` answer over a fake stream. No thread, no sleep.

use super::*;
use crate::observer::sampler::{next_deadline, Reader, Sampler};
use pai_core::node_sample::sample;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering as AtOrd};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Instant;
use std::time::{Duration, SystemTime};

fn write_at(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// One amdgpu card (1024 MiB total, 1 used), RAM 2 MiB total and 1 used, and
/// the aggregate cpu line given.
fn tree(root: &Path, stat_line: &str) {
    let dev = "sys/bus/pci/devices/0000:03:00.0";
    write_at(root, &format!("{dev}/class"), "0x030000\n");
    write_at(root, &format!("{dev}/vendor"), "0x1002\n");
    let link = root.join(dev).join("driver");
    if link.symlink_metadata().is_err() {
        std::os::unix::fs::symlink("../../../bus/pci/drivers/amdgpu", link).unwrap();
    }
    write_at(root, &format!("{dev}/mem_info_vram_total"), "1073741824\n");
    write_at(root, &format!("{dev}/mem_info_vram_used"), "1048576\n");
    write_at(
        root,
        "proc/meminfo",
        "MemTotal: 2048 kB\nMemAvailable: 1024 kB\n",
    );
    write_at(root, "proc/stat", stat_line);
}

const FIRST: &str = "cpu  100 0 0 900 0 0 0 0\n";
/// 300 busy of 1000 more jiffies than FIRST: 300 per mille.
const SECOND: &str = "cpu  400 0 0 1600 0 0 0 0\n";

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn live(sampler: &Sampler, members: &FakeMembers, req: &Value) -> Duplex {
    let mut s = Duplex::with(req);
    let j = FakeJournal::default();
    let c = clock();
    let deps = Deps {
        journal: &j,
        members,
        clock: c,
        sampler,
        store: std::path::Path::new(""),
    };
    let _ = serve_connection(&mut s, BFF, BFF, &deps);
    s
}

fn live_req() -> Value {
    json!({"Live": {"principal": "alice"}})
}

/// M2: before any step the answer is one frame, a null sample, done.
#[test]
fn m2_live_before_any_step_is_null() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let sampler = Sampler::new(root.path().to_path_buf());
    let st = live(&sampler, &FakeMembers::always(), &live_req());
    assert_eq!(st.frames(), vec![json!({"sample": null, "done": true})]);
}

/// M2: after two steps it is the second sample, in the wire shape, `time` the
/// second stamp and `cpu` a per mille.
#[test]
fn m2_live_after_two_steps_is_the_second_sample() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let sampler = Sampler::new(root.path().to_path_buf());
    sampler.step(at(1000));
    tree(root.path(), SECOND);
    sampler.step(at(1001));
    let st = live(&sampler, &FakeMembers::always(), &live_req());
    let mut frames = st.frames();
    // The sensor readings arrive from their own threads: gm2_tests pins them.
    let sample = frames[0]["sample"].as_object_mut().expect("a sample");
    sample.remove("cpu_temp");
    sample.remove("ram_temp");
    for card in sample["gpus"].as_array_mut().expect("gpus") {
        let card = card.as_object_mut().expect("a card");
        for key in ["busy", "temp", "vram_temp"] {
            card.remove(key);
        }
    }
    assert_eq!(
        frames,
        vec![json!({"sample": {
            "time": 1001,
            "gpus": [{"pci": "0000:03:00.0", "total_mib": 1024, "used_mib": 1}],
            "ram": {"total_mib": 2, "used_mib": 1},
            "cpu": {"busy_permille": 300},
        }, "done": true})]
    );
}

/// M2: the first sample has no CPU baseline: its reason key, the rest there.
#[test]
fn m2_live_after_one_step_carries_the_cpu_reason() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let sampler = Sampler::new(root.path().to_path_buf());
    sampler.step(at(1000));
    let st = live(&sampler, &FakeMembers::always(), &live_req());
    let f = st.frames();
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["sample"]["cpu"], json!({"reason": "cpu-no-baseline"}));
    assert_eq!(f[0]["sample"]["time"], 1000);
}

/// M2: a source with no file is its reason key on the wire, never a failed answer.
#[test]
fn m2_live_with_an_empty_root_carries_every_reason() {
    let root = tempfile::tempdir().unwrap();
    let sampler = Sampler::new(root.path().to_path_buf());
    sampler.step(at(1000));
    let st = live(&sampler, &FakeMembers::always(), &live_req());
    let f = st.frames();
    assert_eq!(f.len(), 1, "{f:?}");
    let s = &f[0]["sample"];
    assert_eq!(s["gpus"], json!([]));
    assert_eq!(s["ram"], json!({"reason": "ram-read-failed"}));
    assert_eq!(s["cpu"], json!({"reason": "cpu-read-failed"}));
}

/// M2: a non-member gets `not-authorized`, whatever the sampler holds.
#[test]
fn m2_live_non_member_is_not_authorized() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let sampler = Sampler::new(root.path().to_path_buf());
    sampler.step(at(1000));
    let st = live(&sampler, &FakeMembers::first(0), &live_req());
    assert_eq!(st.frames(), vec![json!({"error": "not-authorized"})]);
}

/// M2: a principal that is no string is `metrics-bad-request`, and nobody is asked.
#[test]
fn m2_live_numeric_principal_is_metrics_bad_request() {
    let sampler = Sampler::new(std::path::PathBuf::new());
    let m = FakeMembers::always();
    let st = live(&sampler, &m, &json!({"Live": {"principal": 7}}));
    assert_eq!(st.frames(), vec![json!({"error": "metrics-bad-request"})]);
    assert!(m.asked.borrow().is_empty());
}

/// M2: a Live body with no principal, or a body that is no object, is the same refusal.
#[test]
fn m2_live_without_a_principal_is_metrics_bad_request() {
    for body in [
        json!({"Live": {}}),
        json!({"Live": null}),
        json!({"Live": "alice"}),
    ] {
        let sampler = Sampler::new(std::path::PathBuf::new());
        let st = live(&sampler, &FakeMembers::always(), &body);
        assert_eq!(
            st.frames(),
            vec![json!({"error": "metrics-bad-request"})],
            "{body}"
        );
    }
}

/// M2: a step folds the series into the history at the wall time: cpu only
/// from the second step, ram and the card from both, in one 5 s bucket.
#[test]
fn m2_a_step_folds_the_series_into_the_history() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let sampler = Sampler::new(root.path().to_path_buf());
    sampler.step(at(1000));
    tree(root.path(), SECOND);
    sampler.step(at(1001));
    sampler.with_history(|h| {
        let cpu = h.buckets("cpu", 0, 1001);
        let last = cpu.last().unwrap();
        assert_eq!(
            (last.start, last.min, last.max, last.count),
            (1000, 300, 300, 1)
        );
        let ram = h.buckets("ram", 0, 1001);
        assert_eq!((ram.last().unwrap().max, ram.last().unwrap().count), (1, 2));
        let vram = h.buckets("vram:0000:03:00.0", 0, 1001);
        assert_eq!(vram.last().unwrap().count, 2);
    });
}

/// M2: the latest wall clock wins: a step back keeps sampling, Live carries
/// the later-taken sample's stamp and the earlier bucket folds the new value.
#[test]
fn m2_a_step_back_of_30s_still_samples_and_folds() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let sampler = Sampler::new(root.path().to_path_buf());
    sampler.step(at(1000));
    tree(root.path(), SECOND);
    sampler.step(at(1001));
    sampler.step(at(971));
    sampler.with_history(|h| {
        let ram = h.buckets("ram", 0, 971);
        assert_eq!(ram.last().unwrap().start, 970);
        assert_eq!(ram.last().unwrap().count, 1);
    });
    let st = live(&sampler, &FakeMembers::always(), &live_req());
    assert_eq!(st.frames()[0]["sample"]["time"], 971);
}

/// M2: a stamp before the epoch is not folded; the Live sample still updates.
#[test]
fn m2_a_stamp_before_the_epoch_is_not_folded_but_is_live() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let sampler = Sampler::new(root.path().to_path_buf());
    sampler.step(SystemTime::UNIX_EPOCH - Duration::from_secs(5));
    sampler.with_history(|h| assert_eq!(h.series_count(), 0));
    let st = live(&sampler, &FakeMembers::always(), &live_req());
    let f = st.frames();
    assert_eq!(f.len(), 1);
    assert!(f[0]["sample"].is_object(), "{f:?}");
    assert_eq!(f[0]["sample"]["time"], 0);
}

/// M2c: a step stuck in its read does not hold `live()`: the reader signals
/// it started, then blocks until released; `live()` must answer meanwhile.
#[test]
fn m2c_live_answers_while_a_step_is_stuck_in_its_read() {
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let started_tx = Mutex::new(started_tx);
    let release_rx = Mutex::new(release_rx);
    let reader: Reader = Box::new(move |root, prev| {
        let _ = started_tx.lock().unwrap().send(());
        let _ = release_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(10));
        sample(root, prev)
    });
    let sampler = Sampler::with_reader(std::path::PathBuf::new(), reader);
    let (live_tx, live_rx) = mpsc::channel::<Value>();
    let (entered, answered) = std::thread::scope(|s| {
        s.spawn(|| sampler.step(at(1000)));
        let entered = started_rx.recv_timeout(Duration::from_secs(5)).is_ok();
        s.spawn(|| {
            let _ = live_tx.send(sampler.live());
        });
        let answered = live_rx.recv_timeout(Duration::from_secs(2)).ok();
        let _ = release_tx.send(());
        (entered, answered)
    });
    assert!(entered, "the step never reached its reader");
    assert_eq!(
        answered,
        Some(json!({"sample": null, "done": true})),
        "live() did not answer while the step was stuck"
    );
}

/// M2c: a panic inside a step leaves `live()` and `with_history()` answering
/// and the next step folding.
#[test]
fn m2c_a_panicking_step_does_not_break_live_or_the_next_step() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let armed = AtomicBool::new(true);
    let reader: Reader = Box::new(move |root, prev| {
        if armed.swap(false, AtOrd::SeqCst) {
            panic!("injected read panic");
        }
        sample(root, prev)
    });
    let sampler = Sampler::with_reader(root.path().to_path_buf(), reader);
    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sampler.step(at(1000))));
    assert!(first.is_err(), "the injected panic did not reach the step");
    let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sampler.live()));
    assert_eq!(answer.ok(), Some(json!({"sample": null, "done": true})));
    sampler.step(at(1001));
    let live = sampler.live();
    assert_eq!(live["sample"]["time"], 1001, "{live}");
    sampler.with_history(|h| {
        assert_eq!(h.buckets("ram", 0, 1001).last().unwrap().count, 1);
    });
}

/// M2c: after a stall the next deadline is about one period past now, not
/// past the old deadline (no catch-up burst).
#[test]
fn m2c_next_deadline_after_a_long_stall_is_one_period_past_now() {
    let prev = Instant::now();
    let now = prev + Duration::from_secs(30);
    let next = next_deadline(prev, now);
    assert!(next > now + Duration::from_millis(500), "{:?}", next - now);
    assert!(next <= now + Duration::from_secs(1), "{:?}", next - now);
}

/// M2c: on time, or a little late, the period is kept on the old deadline.
#[test]
fn m2c_next_deadline_when_on_time_keeps_the_period() {
    let prev = Instant::now();
    for late in [0, 10, 400] {
        let next = next_deadline(prev, prev + Duration::from_millis(late));
        assert_eq!(next, prev + Duration::from_secs(1), "late {late} ms");
    }
}

/// M2c: a failed CPU read leaves the baseline: the next good read differences
/// over the two seconds. (A day-one guard: M1's `sample` keeps `prev`.)
#[test]
fn m2c_a_failed_cpu_read_then_a_good_one_still_gives_a_figure() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let sampler = Sampler::new(root.path().to_path_buf());
    sampler.step(at(1000));
    std::fs::remove_file(root.path().join("proc/stat")).unwrap();
    sampler.step(at(1001));
    assert_eq!(
        sampler.live()["sample"]["cpu"],
        json!({"reason": "cpu-read-failed"})
    );
    tree(root.path(), SECOND);
    sampler.step(at(1002));
    assert_eq!(
        sampler.live()["sample"]["cpu"],
        json!({"busy_permille": 300})
    );
}

/// M2d: the loop's guarded step catches a panicking read: false, no unwind
/// into the caller; the next call is true and `live()` shows its time.
#[test]
fn m2d_a_guarded_step_catches_a_panic_and_sampling_goes_on() {
    let root = tempfile::tempdir().unwrap();
    tree(root.path(), FIRST);
    let armed = AtomicBool::new(true);
    let reader: Reader = Box::new(move |root, prev| {
        if armed.swap(false, AtOrd::SeqCst) {
            panic!("injected read panic");
        }
        sample(root, prev)
    });
    let sampler = Sampler::with_reader(root.path().to_path_buf(), reader);
    assert!(!sampler.step_guarded(at(1000)), "the panic was not caught");
    assert!(sampler.step_guarded(at(1001)));
    assert_eq!(sampler.live()["sample"]["time"], 1001);
}

/// M2d: the boundary: 999 ms late keeps the period on the old deadline,
/// exactly 1000 ms late is one period past now.
#[test]
fn m2d_next_deadline_boundary_is_a_whole_period_late() {
    let prev = Instant::now();
    let now = prev + Duration::from_millis(999);
    assert_eq!(next_deadline(prev, now), prev + Duration::from_secs(1));
    let now = prev + Duration::from_millis(1000);
    assert_eq!(next_deadline(prev, now), now + Duration::from_secs(1));
}
