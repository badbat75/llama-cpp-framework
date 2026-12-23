//! GM2: the sampler reads the sensors on threads of their own. The reader and
//! the clock are injected; the cards and their `power/` files are a fixture.

use super::sampler::{Reader, Sampler};
use super::sensors::{Clock, Reading, SensorReader, Source};
use super::store;
use pai_core::node_sample::{sample, Bucket, History};
use pai_core::node_sensors::CardReading;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const A: &str = "0000:03:00.0";
const B: &str = "0000:04:00.0";
const C: &str = "0000:05:00.0";
const WALL: u64 = 1_700_000_000;

fn write_at(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn card(root: &Path, pci: &str, driver: &str, status: &str, usage: &str) {
    let dev = format!("sys/bus/pci/devices/{pci}");
    write_at(root, &format!("{dev}/class"), "0x030000\n");
    write_at(root, &format!("{dev}/vendor"), "0x1002\n");
    std::os::unix::fs::symlink(
        format!("../../../bus/pci/drivers/{driver}"),
        root.join(&dev).join("driver"),
    )
    .unwrap();
    write_at(root, &format!("{dev}/mem_info_vram_total"), "1073741824\n");
    write_at(root, &format!("{dev}/mem_info_vram_used"), "1048576\n");
    write_at(root, &format!("{dev}/power/runtime_status"), status);
    write_at(root, &format!("{dev}/power/runtime_usage"), usage);
    write_at(root, &format!("{dev}/power/autosuspend_delay_ms"), "5000\n");
}

/// The injected clock, in seconds.
#[derive(Clone, Default)]
struct Now(Arc<AtomicU64>);

impl Now {
    fn set(&self, secs: u64) {
        self.0.store(secs, Ordering::SeqCst);
    }
    fn get(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Each read as it started: the source and the clock.
type Calls = Arc<Mutex<Vec<(Source, u64)>>>;

fn sampler(
    root: &Path,
    now: &Now,
    read: impl Fn(&Source, u64, usize) -> Reading + Send + Sync + 'static,
) -> (Sampler, Calls) {
    let calls: Calls = Arc::default();
    let log = calls.clone();
    let at_read = now.clone();
    let sensors: SensorReader = Arc::new(move |_, source| {
        let secs = at_read.get();
        let nth = {
            let mut log = log.lock().unwrap();
            log.push((source.clone(), secs));
            log.iter().filter(|(s, _)| s == source).count()
        };
        read(source, secs, nth)
    });
    let at_step = now.clone();
    let clock: Clock = Arc::new(move || Duration::from_secs(at_step.get()));
    let reader: Reader = Box::new(sample);
    let s = Sampler::with_sensors(root.to_path_buf(), reader, sensors, clock);
    (s, calls)
}

/// A card's reading with every figure `v`.
fn all(v: u32) -> Reading {
    Reading::Card(CardReading {
        busy: Ok(v),
        temp: Ok(v),
        vram_temp: Ok(v),
    })
}

fn step(s: &Sampler, secs: u64) {
    s.step(SystemTime::UNIX_EPOCH + Duration::from_secs(WALL + secs));
}

/// Steps until the `Live` sample satisfies `done`, within a bound: the reads
/// finish on their own threads.
fn settle(s: &Sampler, secs: u64, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        step(s, secs);
        let sample = s.live()["sample"].clone();
        if done(&sample) {
            return sample;
        }
        assert!(Instant::now() < end, "never {what}: {sample}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn gpu<'a>(sample: &'a Value, pci: &str) -> &'a Value {
    sample["gpus"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["pci"] == pci)
        .expect("the card's row")
}

fn count(s: &Sampler, series: &str, secs: u64) -> u64 {
    s.with_history(|h| {
        h.buckets(series, 4, WALL + secs)
            .iter()
            .map(|b| b.count)
            .sum()
    })
}

fn times(calls: &Calls, source: &Source) -> Vec<u64> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(s, _)| s == source)
        .map(|(_, t)| *t)
        .collect()
}

/// GM2: a read stuck on one card leaves the samples and the other card fresh,
/// starts no second read of it, and its last figure turns into the failed
/// reason after 20 s. A source with no finished read is `sensor-pending`.
#[test]
fn gm2_a_stuck_card_holds_up_nothing_and_goes_failed_after_20s() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), A, "amdgpu", "active", "1");
    card(root.path(), B, "amdgpu", "active", "1");
    let now = Now::default();
    let (release, blocked) = mpsc::channel::<()>();
    let blocked = Mutex::new(blocked);
    let (s, calls) = sampler(root.path(), &now, move |source, secs, nth| {
        let stuck = match source {
            Source::Cpu => true,
            Source::Card(pci) => pci == A && nth > 1,
            Source::Ram => false,
        };
        if stuck {
            let _ = blocked
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10));
        }
        match source {
            Source::Card(_) => all(40 + secs as u32),
            _ => Reading::Temp(Ok(40)),
        }
    });
    let started = Instant::now();
    let first = settle(&s, 0, "both cards read", |v| {
        gpu(v, A)["temp"] == json!({"celsius": 40}) && gpu(v, B)["temp"] == json!({"celsius": 40})
    });
    assert_eq!(first["cpu_temp"], json!({"reason": "sensor-pending"}));
    for t in [5, 10, 15] {
        now.set(t);
        let v = settle(&s, t, "the other card fresh", |v| {
            gpu(v, B)["temp"] == json!({"celsius": 40 + t})
                && times(&calls, &Source::Card(A.into())).len() == 2
        });
        assert_eq!(v["time"], WALL + t);
        assert_eq!(gpu(&v, A)["temp"], json!({"celsius": 40}), "at {t}");
    }
    now.set(19);
    step(&s, 19);
    assert_eq!(
        gpu(&s.live()["sample"], A)["busy"],
        json!({"permille": 40}),
        "the reading stands before 20 s"
    );
    now.set(20);
    settle(&s, 20, "the other card at 20", |v| {
        gpu(v, B)["temp"] == json!({"celsius": 60})
    });
    now.set(26);
    let v = settle(&s, 26, "the other card at 26", |v| {
        gpu(v, B)["temp"] == json!({"celsius": 66})
    });
    let stuck = gpu(&v, A);
    assert_eq!(stuck["busy"], json!({"reason": "busy-read-failed"}));
    assert_eq!(stuck["temp"], json!({"reason": "temperature-read-failed"}));
    assert_eq!(
        stuck["vram_temp"],
        json!({"reason": "temperature-read-failed"})
    );
    assert_eq!(stuck["used_mib"], 1, "its memory is still sampled");
    assert_eq!(
        times(&calls, &Source::Card(A.into())),
        [0, 5],
        "no second read of a source in flight"
    );
    let series = format!("gpu:{A}");
    let before = count(&s, &series, 26);
    step(&s, 26);
    assert_eq!(count(&s, &series, 26), before, "a reason folds nothing");
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "a step waited on the stuck read"
    );
    drop(release);
}

/// GM2: a read that panics is a failed read, and the next one is started.
#[test]
fn gm2_a_panicking_read_is_a_failed_read() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), A, "amdgpu", "active", "1");
    let now = Now::default();
    let (s, _) = sampler(root.path(), &now, |source, _, nth| match source {
        Source::Card(_) if nth == 1 => panic!("injected sensor panic"),
        Source::Card(_) => all(41),
        _ => Reading::Temp(Ok(40)),
    });
    let v = settle(&s, 0, "the panic as a failed read", |v| {
        gpu(v, A)["temp"] == json!({"reason": "temperature-read-failed"})
    });
    assert_eq!(gpu(&v, A)["busy"], json!({"reason": "busy-read-failed"}));
    now.set(5);
    settle(&s, 5, "the next read", |v| {
        gpu(v, A)["temp"] == json!({"celsius": 41})
    });
}

/// GM2: a held card, the CPU and the RAM are read every 5 s, a card nobody
/// holds every 15 s, a sleeping card never.
#[test]
fn gm2_reads_fall_at_5s_and_15s() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), A, "amdgpu", "active", "1");
    card(root.path(), B, "amdgpu", "active", "0");
    card(root.path(), C, "amdgpu", "suspended", "0");
    let now = Now::default();
    let (s, calls) = sampler(root.path(), &now, |source, secs, _| match source {
        Source::Card(_) => all(40 + secs as u32),
        _ => Reading::Temp(Ok(40 + secs as u32)),
    });
    for t in 0..=30u64 {
        now.set(t);
        if t % 5 != 0 {
            step(&s, t);
            continue;
        }
        let want = json!({"celsius": 40 + t});
        settle(&s, t, "the reads of this second", |v| {
            gpu(v, A)["temp"] == want
                && v["cpu_temp"] == want
                && v["ram_temp"] == want
                && (t % 15 != 0 || gpu(v, B)["temp"] == want)
        });
    }
    let fives = [0, 5, 10, 15, 20, 25, 30];
    assert_eq!(times(&calls, &Source::Card(A.into())), fives);
    assert_eq!(times(&calls, &Source::Cpu), fives);
    assert_eq!(times(&calls, &Source::Ram), fives);
    assert_eq!(times(&calls, &Source::Card(B.into())), [0, 15, 30]);
    assert!(times(&calls, &Source::Card(C.into())).is_empty());
    let v = s.live()["sample"].clone();
    assert_eq!(gpu(&v, C)["busy"], json!({"reason": "card-idle"}));
    assert_eq!(gpu(&v, C)["temp"], json!({"reason": "card-idle"}));
    assert_eq!(gpu(&v, C)["vram_temp"], json!({"reason": "card-idle"}));
}

/// GM2: `Live` carries a figure or a reason for each sensor, and only a figure
/// is folded, once a step, into its series.
#[test]
fn gm2_live_carries_the_sensors_and_only_figures_are_folded() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), A, "amdgpu", "active", "1");
    card(root.path(), B, "nvidia", "active", "1");
    let now = Now::default();
    let (s, calls) = sampler(root.path(), &now, |source, _, _| match source {
        Source::Card(_) => Reading::Card(CardReading {
            busy: Ok(420),
            temp: Err("temperature-read-failed"),
            vram_temp: Ok(50),
        }),
        Source::Cpu => Reading::Temp(Ok(61)),
        Source::Ram => Reading::Temp(Err("temperature-no-source")),
    });
    let v = settle(&s, 0, "the readings", |v| {
        gpu(v, A)["busy"] == json!({"permille": 420})
            && v["cpu_temp"] == json!({"celsius": 61})
            && v["ram_temp"] == json!({"reason": "temperature-no-source"})
    });
    let a = gpu(&v, A);
    assert_eq!(a["temp"], json!({"reason": "temperature-read-failed"}));
    assert_eq!(a["vram_temp"], json!({"celsius": 50}));
    let other = gpu(&v, B);
    assert_eq!(other["busy"], json!({"reason": "busy-no-source"}));
    assert_eq!(other["temp"], json!({"reason": "temperature-no-source"}));
    assert_eq!(
        other["vram_temp"],
        json!({"reason": "temperature-no-source"})
    );
    assert!(times(&calls, &Source::Card(B.into())).is_empty());

    let series = [
        (format!("gpu:{A}"), 420),
        (format!("vram-temp:{A}"), 50),
        ("cpu-temp".to_string(), 61),
    ];
    let before: Vec<u64> = series.iter().map(|(n, _)| count(&s, n, 0)).collect();
    step(&s, 0);
    step(&s, 0);
    for ((name, value), before) in series.iter().zip(before) {
        assert_eq!(count(&s, name, 0), before + 2, "{name}");
        let last = s.with_history(|h| *h.buckets(name, 0, WALL).last().unwrap());
        assert_eq!((last.min, last.max), (*value, *value), "{name}");
    }
    let names = s.with_history(History::series_names);
    for absent in [
        format!("gpu-temp:{A}"),
        "ram-temp".to_string(),
        format!("gpu:{B}"),
    ] {
        assert!(!names.contains(&absent), "{absent} in {names:?}");
    }
}

/// GM2: a store of a full earlier node (34 series) keeps its rows and takes the
/// new series.
#[test]
fn gm2_an_earlier_store_keeps_its_rows_and_takes_the_new_series() {
    let dir = tempfile::tempdir().unwrap();
    let mut old_names = vec!["cpu".to_string(), "ram".to_string()];
    old_names.extend((0..32).map(|i| format!("vram:0000:{i:02x}:00.0")));
    let stored = Bucket {
        start: WALL - 100,
        min: 7,
        avg: 8.0,
        max: 9,
        count: 2,
    };
    let mut old = History::new();
    for name in &old_names {
        assert!(old.insert(name, 0, stored));
    }
    store::save(dir.path(), &old).unwrap();

    let root = tempfile::tempdir().unwrap();
    card(root.path(), A, "amdgpu", "active", "1");
    let now = Now::default();
    let (s, _) = sampler(root.path(), &now, |source, _, _| match source {
        Source::Card(_) => all(50),
        _ => Reading::Temp(Ok(50)),
    });
    s.restore(store::load(dir.path(), WALL));
    settle(&s, 0, "the readings", |v| {
        gpu(v, A)["temp"] == json!({"celsius": 50})
            && v["cpu_temp"] == json!({"celsius": 50})
            && v["ram_temp"] == json!({"celsius": 50})
    });
    step(&s, 0);
    s.with_history(|h| store::save(dir.path(), h)).unwrap();

    let back = store::load(dir.path(), WALL);
    let names = back.series_names();
    let new = [
        format!("gpu:{A}"),
        format!("gpu-temp:{A}"),
        format!("vram-temp:{A}"),
        "cpu-temp".to_string(),
        "ram-temp".to_string(),
    ];
    for name in old_names.iter().chain(&new) {
        assert!(names.contains(name), "{name} is not in {names:?}");
    }
    for name in &old_names {
        assert!(back.buckets(name, 0, WALL).contains(&stored), "{name}");
    }
}

/// GM2: a read stuck while its card is left to sleep still turns into the
/// failed reason once the card is read again, and no second read is started.
#[test]
fn gm2_a_read_stuck_across_a_sleep_still_goes_failed() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), A, "amdgpu", "active", "1");
    let now = Now::default();
    let (release, blocked) = mpsc::channel::<()>();
    let blocked = Mutex::new(blocked);
    let (s, calls) = sampler(root.path(), &now, move |source, _, nth| match source {
        Source::Card(_) => {
            if nth > 1 {
                let _ = blocked
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10));
            }
            all(40)
        }
        _ => Reading::Temp(Ok(40)),
    });
    let status = format!("sys/bus/pci/devices/{A}/power/runtime_status");
    let source = Source::Card(A.into());
    settle(&s, 0, "the first read", |v| {
        gpu(v, A)["temp"] == json!({"celsius": 40})
    });
    now.set(5);
    settle(&s, 5, "the second read started", |_| {
        times(&calls, &source).len() == 2
    });
    write_at(root.path(), &status, "suspended");
    now.set(6);
    step(&s, 6);
    assert_eq!(
        gpu(&s.live()["sample"], A)["temp"],
        json!({"reason": "card-idle"})
    );
    write_at(root.path(), &status, "active");
    now.set(10);
    step(&s, 10);
    now.set(31);
    step(&s, 31);
    let v = s.live()["sample"].clone();
    let stuck = gpu(&v, A);
    assert_eq!(stuck["busy"], json!({"reason": "busy-read-failed"}));
    assert_eq!(stuck["temp"], json!({"reason": "temperature-read-failed"}));
    assert_eq!(times(&calls, &source), [0, 5], "no second read in flight");
    drop(release);
}
