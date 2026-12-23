//! M3 tests: the `History` answer over a fake stream, from a sampler stepped
//! with a fake reader (no thread, no sleep, no real root).

use super::*;
use crate::observer::sampler::{Reader, Sampler};
use pai_core::node_sample::{GpuSample, RamUse, Sample, TIERS};
use std::sync::atomic::{AtomicU64, Ordering as AtOrd};
use std::time::{Duration, SystemTime};

const NOW: u64 = 1_700_000_000;
const RANGES: [(&str, usize); 5] = [("1h", 0), ("4h", 1), ("24h", 2), ("7d", 3), ("30d", 4)];

/// A sampler whose reader answers `cards` cards, cpu and ram, with wide
/// values that change at every read; stepped `steps` times, 5 s apart, the
/// last at `NOW`.
fn seeded(cards: usize, steps: u64) -> Sampler {
    let n = AtomicU64::new(0);
    let reader: Reader = Box::new(move |_, _| {
        let k = n.fetch_add(1, AtOrd::SeqCst);
        Sample {
            gpus: (0..cards)
                .map(|i| GpuSample {
                    pci: format!("0000:{i:02x}:00.0"),
                    memory: Ok(pai_core::host::LiveMemory {
                        total_mib: 10_000_000_000_000,
                        used_mib: 1_000_000_000_000 + (i as u64) * 7_919 + k * 104_729,
                    }),
                })
                .collect(),
            ram: Ok(RamUse {
                total_mib: 10_000_000_000_000,
                used_mib: 2_000_000_000_000 + k * 31_337,
            }),
            cpu: Ok(((k * 37) % 1000) as u32),
        }
    });
    let sampler = Sampler::with_reader(std::path::PathBuf::new(), reader);
    for i in 0..steps {
        let t = NOW - (steps - 1 - i) * 5;
        sampler.step(SystemTime::UNIX_EPOCH + Duration::from_secs(t));
    }
    sampler
}

fn ask(sampler: &Sampler, members: &FakeMembers, req: &Value) -> Duplex {
    let mut s = Duplex::with(req);
    let j = FakeJournal::default();
    let c = clock();
    c.0.store(NOW, AtOrd::SeqCst);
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

fn req(range: Value) -> Value {
    json!({"History": {"principal": "alice", "range": range}})
}

/// The series of the frames, flattened, with the frame each came in.
fn flat(frames: &[Value]) -> Vec<(usize, &Value)> {
    let mut out = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        for s in f["series"].as_array().expect("series array") {
            out.push((i, s));
        }
    }
    out
}

/// What History holds for `name` at `tier`, in the wire shape.
fn expected(sampler: &Sampler, name: &str, tier: usize) -> Value {
    sampler.with_history(|h| {
        Value::Array(
            h.buckets(name, tier, NOW)
                .iter()
                .map(|b| json!([b.start, b.min, b.avg, b.max, b.count]))
                .collect(),
        )
    })
}

/// M3: each range answers its tier: the step, the bucket count and the
/// buckets History holds for that tier at the observer's wall time.
#[test]
fn m3_each_range_picks_its_tier() {
    let sampler = seeded(2, 720);
    for (range, tier) in RANGES {
        let st = ask(&sampler, &FakeMembers::always(), &req(json!(range)));
        let frames = st.frames();
        assert!(!frames.is_empty(), "{range}");
        for f in &frames {
            assert_eq!(f["step"], TIERS[tier].step_s, "{range}");
        }
        let series = flat(&frames);
        let names: Vec<&str> = series
            .iter()
            .map(|(_, s)| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            ["cpu", "ram", "vram:0000:00:00.0", "vram:0000:01:00.0"],
            "{range}"
        );
        for (_, s) in series {
            let name = s["name"].as_str().unwrap();
            let buckets = s["buckets"].as_array().unwrap();
            assert_eq!(buckets.len(), TIERS[tier].buckets, "{range} {name}");
            assert_eq!(
                s["buckets"],
                expected(&sampler, name, tier),
                "{range} {name}"
            );
        }
    }
}

/// M3: 34 series of 720 buckets are more than one frame holds: every frame is
/// at most `MAX_FRAME`, only the last says `done`, no series is split or
/// repeated, and together they are exactly History's buckets, in name order.
#[test]
fn m3_34_series_of_720_buckets_split_over_frames() {
    let sampler = seeded(32, 720);
    assert_eq!(sampler.with_history(|h| h.series_count()), 34);
    let st = ask(&sampler, &FakeMembers::always(), &req(json!("1h")));
    let sizes = frame_sizes(&st);
    let frames = st.frames();
    assert_eq!(sizes.len(), frames.len());
    let total: usize = sizes.iter().sum();
    assert!(
        total > MAX_FRAME as usize,
        "the fixture must not fit one frame: {total}"
    );
    assert!(frames.len() >= 2, "{sizes:?}");
    for size in &sizes {
        assert!(*size <= MAX_FRAME as usize, "{sizes:?}");
    }
    let last = frames.len() - 1;
    for (i, f) in frames.iter().enumerate() {
        assert_eq!(f["done"] == json!(true), i == last, "frame {i}");
        assert_eq!(f["step"], 5, "frame {i}");
        assert!(
            !f["series"].as_array().unwrap().is_empty(),
            "frame {i} is empty"
        );
    }
    let series = flat(&frames);
    let names: Vec<String> = series
        .iter()
        .map(|(_, s)| s["name"].as_str().unwrap().to_string())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(names, sorted, "name order, each series once");
    assert_eq!(names.len(), 34);
    for (_, s) in series {
        let name = s["name"].as_str().unwrap();
        assert_eq!(s["buckets"], expected(&sampler, name, 0), "{name}");
        assert_eq!(s["buckets"].as_array().unwrap().len(), 720, "{name}");
    }
}

/// M3: a history of a few series is one frame, with `done`.
#[test]
fn m3_a_small_history_is_one_frame_with_done() {
    let sampler = seeded(1, 10);
    let st = ask(&sampler, &FakeMembers::always(), &req(json!("4h")));
    let frames = st.frames();
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0]["done"], true);
    assert_eq!(frames[0]["step"], 20);
    assert_eq!(frames[0]["series"].as_array().unwrap().len(), 3);
}

/// M3: an empty history is one frame: the tier's step, no series, `done`.
#[test]
fn m3_an_empty_history_is_one_frame_with_done() {
    let sampler = Sampler::new(std::path::PathBuf::new());
    for (range, tier) in RANGES {
        let st = ask(&sampler, &FakeMembers::always(), &req(json!(range)));
        assert_eq!(
            st.frames(),
            vec![json!({"step": TIERS[tier].step_s, "series": [], "done": true})],
            "{range}"
        );
    }
}

/// M3: a gap is a count-0 bucket (a series sampled only for the last minute
/// has the rest of the hour as gaps), `avg` a number, the others integers.
#[test]
fn m3_gaps_are_count_zero_buckets_and_the_types_are_numbers() {
    let sampler = seeded(1, 3);
    let st = ask(&sampler, &FakeMembers::always(), &req(json!("1h")));
    let frames = st.frames();
    let cpu = frames[0]["series"][0]["buckets"].as_array().unwrap();
    assert_eq!(cpu.len(), 720);
    assert_eq!(cpu[0][4], 0);
    let b = cpu.last().unwrap().as_array().unwrap();
    assert_eq!(b.len(), 5);
    assert_eq!(b[0], NOW / 5 * 5);
    for i in [0, 1, 3, 4] {
        assert!(b[i].is_u64(), "{b:?}");
    }
    assert!(b[2].is_number(), "{b:?}");
}

/// M3: a range outside the five is `metrics-bad-request`, and nobody is asked.
#[test]
fn m3_a_bad_range_is_metrics_bad_request_before_membership() {
    let sampler = seeded(1, 3);
    for range in [
        json!("2h"),
        json!("1H"),
        json!(""),
        json!(" 1h"),
        json!("1h "),
        json!("30D"),
        json!("90d"),
        json!(1),
        json!(null),
        json!(["1h"]),
    ] {
        let m = FakeMembers::always();
        let st = ask(&sampler, &m, &req(range.clone()));
        assert_eq!(
            st.frames(),
            vec![json!({"error": "metrics-bad-request"})],
            "{range}"
        );
        assert!(m.asked.borrow().is_empty(), "{range}");
    }
}

/// M3: a missing range, a missing or non-string principal and a body that is
/// no object are the same refusal, before any membership check.
#[test]
fn m3_a_malformed_body_is_metrics_bad_request_before_membership() {
    let sampler = seeded(1, 3);
    for body in [
        json!({"History": {"principal": "alice"}}),
        json!({"History": {"range": "1h"}}),
        json!({"History": {"principal": 7, "range": "1h"}}),
        json!({"History": {"principal": null, "range": "1h"}}),
        json!({"History": {}}),
        json!({"History": null}),
        json!({"History": "1h"}),
        json!({"History": ["alice", "1h"]}),
    ] {
        let m = FakeMembers::always();
        let st = ask(&sampler, &m, &body);
        assert_eq!(
            st.frames(),
            vec![json!({"error": "metrics-bad-request"})],
            "{body}"
        );
        assert!(m.asked.borrow().is_empty(), "{body}");
    }
}

/// M3: a non-member is `not-authorized`, whatever the history holds, and the
/// principal asked about is the one in the request.
#[test]
fn m3_a_non_member_is_not_authorized() {
    let sampler = seeded(1, 3);
    let m = FakeMembers::first(0);
    let st = ask(&sampler, &m, &req(json!("1h")));
    assert_eq!(st.frames(), vec![json!({"error": "not-authorized"})]);
    assert_eq!(*m.asked.borrow(), vec!["alice".to_string()]);
}

/// M3: a peer that is not the bff is closed unread: nothing written.
#[test]
fn m3_a_foreign_peer_gets_nothing() {
    let sampler = seeded(1, 3);
    let mut s = Duplex::with(&req(json!("1h")));
    let j = FakeJournal::default();
    let m = FakeMembers::always();
    let deps = Deps {
        journal: &j,
        members: &m,
        clock: clock(),
        sampler: &sampler,
        store: std::path::Path::new(""),
    };
    let _ = serve_connection(&mut s, BFF + 1, BFF, &deps);
    assert!(s.output.is_empty());
    assert!(m.asked.borrow().is_empty());
}

/// M3: the History tag does not change Live's or the logs' refusals (a body
/// with none of the tags keeps `log-bad-request`).
#[test]
fn m3_a_body_with_no_known_tag_keeps_log_bad_request() {
    let sampler = seeded(1, 3);
    let st = ask(&sampler, &FakeMembers::always(), &json!({"Hist": {}}));
    assert_eq!(st.frames(), vec![json!({"error": "log-bad-request"})]);
}

/// M3: each range spans its duration, `step * buckets` seconds, read from the
/// served frames alone (the step of the frame and the bucket count of a
/// series): 1h, 4h, 24h, 7d and 30d. A reordered or retuned `TIERS` turns it red.
#[test]
fn m3_each_range_spans_its_duration() {
    const SPANS: [(&str, u64); 5] = [
        ("1h", 3_600),
        ("4h", 14_400),
        ("24h", 86_400),
        ("7d", 604_800),
        ("30d", 2_592_000),
    ];
    let sampler = seeded(1, 3);
    for (range, span) in SPANS {
        let st = ask(&sampler, &FakeMembers::always(), &req(json!(range)));
        let frames = st.frames();
        let series = flat(&frames);
        assert!(!series.is_empty(), "{range}");
        let step = frames[0]["step"].as_u64().expect("step");
        let buckets = series[0].1["buckets"].as_array().expect("buckets").len() as u64;
        assert_eq!(step * buckets, span, "{range}");
    }
}

/// OB1: the History answer buckets the samples by their wall time, the time
/// the sampler stepped with, never the monotonic clock of `Deps` (seconds
/// since the process started). A sampler stepped at a real epoch second,
/// answered by a clock that reads 900, counts that sample's bucket.
#[test]
fn ob1_history_buckets_by_the_wall_time_of_the_steps_not_the_monotonic_clock() {
    const WALL: u64 = 1_797_508_000;
    let reader: Reader = Box::new(|_, _| Sample {
        gpus: Vec::new(),
        ram: Err("no-source"),
        cpu: Ok(42),
    });
    let sampler = Sampler::with_reader(std::path::PathBuf::new(), reader);
    sampler.step(SystemTime::UNIX_EPOCH + Duration::from_secs(WALL));
    let clock = FakeClock(AtomicU64::new(900));
    let members = FakeMembers::always();
    let journal = FakeJournal::default();
    let mut s = Duplex::with(&req(json!("1h")));
    let deps = Deps {
        journal: &journal,
        members: &members,
        clock: &clock,
        sampler: &sampler,
        store: std::path::Path::new(""),
    };
    let _ = serve_connection(&mut s, BFF, BFF, &deps);
    let frames = s.frames();
    let cpu = flat(&frames)
        .into_iter()
        .find(|(_, s)| s["name"] == "cpu")
        .expect("a cpu series")
        .1;
    let step = TIERS[0].step_s;
    let counted: Vec<&Value> = cpu["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b[4] != 0)
        .collect();
    assert_eq!(counted.len(), 1, "{cpu:?}");
    assert_eq!(counted[0][4], 1, "{cpu:?}");
    assert_eq!(counted[0][0], WALL / step * step, "{cpu:?}");
}

/// M3b: the cap is inclusive: a body of exactly `MAX_FRAME` is one frame, one
/// byte more splits it, and no body passes the cap.
#[test]
fn m3b_a_history_body_of_exactly_max_frame_is_one_frame_and_one_byte_more_two() {
    let cap = MAX_FRAME as usize;
    let skeleton = history_body(5, &[], true).len();
    // Two series and the comma between them fill the cap exactly.
    let first = "a".repeat(1000);
    let second = "b".repeat(cap - skeleton - first.len() - 1);
    let frames = history_frames(5, &[first.clone(), second.clone()]);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].len(), cap);
    let frames = history_frames(5, &[first, second + "b"]);
    assert_eq!(frames.len(), 2);
    assert!(frames.iter().all(|f| f.len() <= cap));
}

/// M3b: a series name holding a quote or a backslash travels as itself in a
/// frame that is still JSON.
#[test]
fn m3b_a_series_name_with_a_quote_or_backslash_reads_back_as_written() {
    let pci = "0000:\"a\\b";
    let reader: Reader = Box::new(move |_, _| Sample {
        gpus: vec![GpuSample {
            pci: pci.to_string(),
            memory: Ok(pai_core::host::LiveMemory {
                total_mib: 100,
                used_mib: 1,
            }),
        }],
        ram: Ok(RamUse {
            total_mib: 100,
            used_mib: 1,
        }),
        cpu: Ok(0),
    });
    let sampler = Sampler::with_reader(std::path::PathBuf::new(), reader);
    sampler.step(SystemTime::UNIX_EPOCH + Duration::from_secs(NOW));
    let st = ask(&sampler, &FakeMembers::always(), &req(json!("1h")));
    let frames = st.frames();
    let names: Vec<&str> = flat(&frames)
        .iter()
        .map(|(_, s)| s["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, ["cpu", "ram", "vram:0000:\"a\\b"]);
}

fn req_series(range: &str, series: Value) -> Value {
    json!({"History": {"principal": "alice", "range": range, "series": series}})
}

/// The series of an answer that is one frame.
fn one_frame(st: &Duplex) -> Vec<Value> {
    let frames = st.frames();
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0]["done"], true, "{frames:?}");
    frames[0]["series"].as_array().expect("series").clone()
}

/// GM3: `5m` is the finest tier's last 60 buckets, 5 s apart, ending with the
/// one still filling.
#[test]
fn gm3_5m_is_the_last_60_buckets_of_5s_ending_with_the_one_still_filling() {
    let sampler = seeded(1, 80);
    for extra in [1, 2] {
        sampler.step(SystemTime::UNIX_EPOCH + Duration::from_secs(NOW + extra));
    }
    let st = ask(&sampler, &FakeMembers::always(), &req(json!("5m")));
    let series = one_frame(&st);
    assert_eq!(st.frames()[0]["step"], 5);
    assert_eq!(series.len(), 3, "cpu, ram and the card: {series:?}");
    for row in &series {
        let buckets = row["buckets"].as_array().expect("buckets");
        let starts: Vec<u64> = buckets.iter().map(|b| b[0].as_u64().unwrap()).collect();
        let expected: Vec<u64> = (0..60).map(|i| NOW - (59 - i) * 5).collect();
        assert_eq!(starts, expected, "{}", row["name"]);
        assert_eq!(buckets[59][4], 3, "the filling bucket: {}", row["name"]);
        assert_eq!(buckets[58][4], 1, "{}", row["name"]);
    }
}

/// GM3: `series` answers that series alone, its buckets unchanged.
#[test]
fn gm3_a_series_is_answered_alone() {
    let sampler = seeded(1, 3);
    let all = ask(&sampler, &FakeMembers::always(), &req(json!("1h")));
    let all = one_frame(&all);
    for name in ["cpu", "ram", "vram:0000:00:00.0"] {
        let st = ask(
            &sampler,
            &FakeMembers::always(),
            &req_series("1h", json!(name)),
        );
        let held = all.iter().find(|row| row["name"] == name).expect(name);
        assert_eq!(one_frame(&st), vec![held.clone()], "{name}");
    }
}

/// GM3: a name of the grammar that is not held is an empty list.
#[test]
fn gm3_a_series_not_held_is_an_empty_list() {
    let sampler = seeded(1, 3);
    for name in [
        "cpu-temp",
        "ram-temp",
        "vram:0000:0a:00.0",
        "gpu:0000:0a:00.0",
        "gpu-temp:0000:0a:00.0",
        "vram-temp:0000:0a:00.0",
    ] {
        let st = ask(
            &sampler,
            &FakeMembers::always(),
            &req_series("1h", json!(name)),
        );
        assert_eq!(one_frame(&st), Vec::<Value>::new(), "{name}");
    }
}

/// GM3: a name outside the grammar is `metrics-bad-request`, and nobody is
/// asked. The observer reads no percent-encoding.
#[test]
fn gm3_a_series_outside_the_grammar_is_metrics_bad_request() {
    let sampler = seeded(1, 3);
    for name in [
        json!(""),
        json!("disk"),
        json!("CPU"),
        json!("cpu "),
        json!("gpu"),
        json!("gpu:"),
        json!("vram:03:00.0"),
        json!("vram:0000:03:00.0x"),
        json!("vram%3A0000%3A03%3A00.0"),
        json!("cpu-temp:0000:03:00.0"),
        json!(1),
        json!(["cpu"]),
    ] {
        let m = FakeMembers::always();
        let st = ask(&sampler, &m, &req_series("1h", name.clone()));
        assert_eq!(
            st.frames(),
            vec![json!({"error": "metrics-bad-request"})],
            "{name}"
        );
        assert!(m.asked.borrow().is_empty(), "{name}");
    }
}
