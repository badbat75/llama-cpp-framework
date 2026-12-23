use super::*;
use std::path::Path;

fn write_at(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(&path, text).expect("write");
}

/// A display device as sysfs lays it out, bound to `driver`.
fn card(root: &Path, bdf: &str, driver: &str, vram: Option<(&str, &str)>) {
    let dev = format!("sys/bus/pci/devices/{bdf}");
    write_at(root, &format!("{dev}/class"), "0x030000\n");
    write_at(root, &format!("{dev}/vendor"), "0x1002\n");
    std::os::unix::fs::symlink(
        format!("../../../bus/pci/drivers/{driver}"),
        root.join(&dev).join("driver"),
    )
    .expect("symlink");
    if let Some((total, used)) = vram {
        write_at(root, &format!("{dev}/mem_info_vram_total"), total);
        write_at(root, &format!("{dev}/mem_info_vram_used"), used);
    }
}

fn meminfo(root: &Path, text: &str) {
    write_at(root, "proc/meminfo", text);
}

fn stat(root: &Path, text: &str) {
    write_at(root, "proc/stat", text);
}

fn times(busy: u64, total: u64) -> CpuTimes {
    CpuTimes { busy, total }
}

// ---- the readers ----

/// M1: two amdgpu cards are two readings, in bus order, floored to MiB.
#[test]
fn m1_two_amdgpu_cards_give_two_readings() {
    let root = tempfile::tempdir().unwrap();
    card(
        root.path(),
        "0000:07:00.0",
        "amdgpu",
        Some(("34359738368\n", "1073741824\n")),
    );
    card(
        root.path(),
        "0000:03:00.0",
        "amdgpu",
        Some(("1048576999\n", "2097153\n")),
    );
    let gpus = read_gpus(root.path());
    assert_eq!(gpus.len(), 2, "{gpus:?}");
    assert_eq!(gpus[0].pci, "0000:03:00.0");
    assert_eq!(
        gpus[0].memory,
        Ok(LiveMemory {
            total_mib: 1000,
            used_mib: 2
        })
    );
    assert_eq!(gpus[1].pci, "0000:07:00.0");
    assert_eq!(
        gpus[1].memory,
        Ok(LiveMemory {
            total_mib: 32768,
            used_mib: 1024
        })
    );
}

/// M1: a card of another driver has no source; it does not hide the amdgpu one.
#[test]
fn m1_an_nvidia_row_is_memory_no_source() {
    let root = tempfile::tempdir().unwrap();
    card(
        root.path(),
        "0000:03:00.0",
        "amdgpu",
        Some(("1073741824\n", "0\n")),
    );
    card(root.path(), "0000:04:00.0", "nvidia", None);
    let gpus = read_gpus(root.path());
    assert_eq!(gpus.len(), 2, "{gpus:?}");
    assert!(gpus[0].memory.is_ok(), "{gpus:?}");
    assert_eq!(gpus[1].pci, "0000:04:00.0");
    assert_eq!(gpus[1].memory, Err("memory-no-source"));
}

/// M1: an amdgpu card whose file is missing or reads used above total fails
/// that card only.
#[test]
fn m1_a_failed_card_read_is_memory_read_failed_and_spares_the_others() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), "0000:03:00.0", "amdgpu", None);
    card(
        root.path(),
        "0000:04:00.0",
        "amdgpu",
        Some(("1048576\n", "2097152\n")),
    );
    card(
        root.path(),
        "0000:05:00.0",
        "amdgpu",
        Some(("1048576\n", "0\n")),
    );
    let gpus = read_gpus(root.path());
    assert_eq!(gpus[0].memory, Err("memory-read-failed"), "missing file");
    assert_eq!(
        gpus[1].memory,
        Err("memory-read-failed"),
        "used above total"
    );
    assert!(gpus[2].memory.is_ok());
}

/// M1: no sysfs at all is no cards, not an error.
#[test]
fn m1_no_sysfs_is_no_cards() {
    let root = tempfile::tempdir().unwrap();
    assert!(read_gpus(root.path()).is_empty());
}

/// M1: RAM used is MemTotal minus MemAvailable, in whole MiB.
#[test]
fn m1_ram_used_is_total_minus_available() {
    let root = tempfile::tempdir().unwrap();
    meminfo(
        root.path(),
        "MemTotal:       65536000 kB\nMemFree:         1000 kB\nMemAvailable:   32768000 kB\nBuffers: 5 kB\n",
    );
    assert_eq!(
        read_ram(root.path()),
        Ok(RamUse {
            total_mib: 64000,
            used_mib: 32000
        })
    );
}

/// M1: a missing file, a missing key, a non-number and available above total
/// are each `ram-read-failed`.
#[test]
fn m1_a_bad_meminfo_is_ram_read_failed() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(read_ram(root.path()), Err("ram-read-failed"), "no file");
    for text in [
        "MemTotal: 1000 kB\n",
        "MemAvailable: 1000 kB\n",
        "MemTotal: lots kB\nMemAvailable: 1 kB\n",
        "MemTotal: 1000 kB\nMemAvailable: 2000 kB\n",
        "",
    ] {
        meminfo(root.path(), text);
        assert_eq!(read_ram(root.path()), Err("ram-read-failed"), "{text:?}");
    }
}

/// M1: the aggregate `cpu` line is read: busy is total minus idle and iowait;
/// guest columns (already inside user) are not added; `cpu0` is not the line.
#[test]
fn m1_cpu_times_come_from_the_aggregate_line() {
    let root = tempfile::tempdir().unwrap();
    stat(
        root.path(),
        "cpu  100 10 50 800 40 0 0 0 7 7\ncpu0 1 1 1 1 1 0 0 0 0 0\nintr 5\n",
    );
    // total = 100+10+50+800+40 = 1000; busy = 1000 - 800 - 40 = 160
    assert_eq!(read_cpu_times(root.path()), Ok(times(160, 1000)));
}

/// M1: a missing file, no aggregate line, or a short or non-numeric line is
/// `cpu-read-failed`.
#[test]
fn m1_a_bad_stat_is_cpu_read_failed() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(
        read_cpu_times(root.path()),
        Err("cpu-read-failed"),
        "no file"
    );
    for text in ["", "cpu0 1 2 3 4 5\n", "cpu  1 2\n", "cpu  a b c d e\n"] {
        stat(root.path(), text);
        assert_eq!(
            read_cpu_times(root.path()),
            Err("cpu-read-failed"),
            "{text:?}"
        );
    }
}

// ---- the CPU difference ----

/// M1: per mille from the difference of two reads.
#[test]
fn m1_cpu_permille_is_the_busy_share_of_the_difference() {
    assert_eq!(cpu_permille(times(160, 1000), times(460, 1600)), Ok(500));
    assert_eq!(cpu_permille(times(0, 100), times(100, 200)), Ok(1000));
    assert_eq!(cpu_permille(times(5, 100), times(5, 200)), Ok(0));
}

/// M1: a counter that did not move (a zero difference) is no division; it is
/// a failed read for that sample.
#[test]
fn m1_a_counter_that_did_not_move_is_cpu_read_failed() {
    assert_eq!(
        cpu_permille(times(160, 1000), times(160, 1000)),
        Err("cpu-read-failed")
    );
}

/// M1: a counter that went backwards (a reset, a wrap) is a failed read, not
/// an underflow, in the total or in the busy count alone.
#[test]
fn m1_a_counter_that_went_backwards_is_cpu_read_failed() {
    assert_eq!(
        cpu_permille(times(160, 1000), times(10, 500)),
        Err("cpu-read-failed"),
        "total back"
    );
    assert_eq!(
        cpu_permille(times(160, 1000), times(100, 2000)),
        Err("cpu-read-failed"),
        "busy back"
    );
}

// ---- the sample ----

fn full_tree(root: &Path, stat_line: &str) {
    card(
        root,
        "0000:03:00.0",
        "amdgpu",
        Some(("1073741824\n", "1048576\n")),
    );
    meminfo(root, "MemTotal: 2048 kB\nMemAvailable: 1024 kB\n");
    stat(root, stat_line);
}

/// M1: the first sample has no CPU reading (no baseline); the second has it;
/// the other sources are there from the first.
#[test]
fn m1_the_first_sample_has_no_cpu_and_the_second_has() {
    let root = tempfile::tempdir().unwrap();
    full_tree(root.path(), "cpu  100 0 0 900 0 0 0 0\n");
    let mut prev = None;
    let first = sample(root.path(), &mut prev);
    assert_eq!(first.cpu, Err("cpu-no-baseline"));
    assert_eq!(
        first.ram,
        Ok(RamUse {
            total_mib: 2,
            used_mib: 1
        })
    );
    assert_eq!(first.gpus.len(), 1);
    assert_eq!(prev, Some(times(100, 1000)));
    stat(root.path(), "cpu  400 0 0 1600 0 0 0 0\n");
    let second = sample(root.path(), &mut prev);
    assert_eq!(second.cpu, Ok(300), "300 busy of 1000");
    assert_eq!(prev, Some(times(400, 2000)));
}

/// M1: a sample never fails: with no file at all, each source carries its
/// reason.
#[test]
fn m1_a_sample_of_an_empty_root_carries_every_reason() {
    let root = tempfile::tempdir().unwrap();
    let mut prev = None;
    let s = sample(root.path(), &mut prev);
    assert!(s.gpus.is_empty());
    assert_eq!(s.ram, Err("ram-read-failed"));
    assert_eq!(s.cpu, Err("cpu-read-failed"));
    assert_eq!(prev, None);
}

/// M1: the series of a sample are the sources that have a reading.
#[test]
fn m1_series_are_cpu_ram_and_one_vram_per_card_with_a_reading() {
    let s = Sample {
        gpus: vec![
            GpuSample {
                pci: "0000:03:00.0".into(),
                memory: Ok(LiveMemory {
                    total_mib: 100,
                    used_mib: 7,
                }),
            },
            GpuSample {
                pci: "0000:04:00.0".into(),
                memory: Err("memory-no-source"),
            },
        ],
        ram: Ok(RamUse {
            total_mib: 10,
            used_mib: 4,
        }),
        cpu: Ok(250),
    };
    let mut got = series_values(&s);
    got.sort();
    assert_eq!(
        got,
        vec![
            ("cpu".to_string(), 250),
            ("ram".to_string(), 4),
            ("vram:0000:03:00.0".to_string(), 7),
        ]
    );
    let none = Sample {
        gpus: vec![],
        ram: Err("ram-read-failed"),
        cpu: Err("cpu-no-baseline"),
    };
    assert!(series_values(&none).is_empty());
}

// ---- the fold ----

/// M1: 13d's tiers, in code.
#[test]
fn m1_the_tiers_are_13ds_defaults() {
    let got: Vec<(u64, usize)> = TIERS.iter().map(|t| (t.step_s, t.buckets)).collect();
    assert_eq!(
        got,
        vec![(5, 720), (20, 720), (120, 720), (900, 672), (3600, 720)]
    );
    let retention: Vec<u64> = TIERS.iter().map(|t| t.step_s * t.buckets as u64).collect();
    assert_eq!(
        retention,
        vec![3600, 4 * 3600, 24 * 3600, 7 * 86400, 30 * 86400],
        "1 h, 4 h, 24 h, 7 d, 30 d"
    );
    assert_eq!(MAX_SERIES, 4 + 4 * 32);
}

/// M1: samples in one 5 s bucket give its min, average, max and count; a
/// sample in the next bucket does not mix in.
#[test]
fn m1_a_bucket_holds_min_average_max_and_count() {
    let mut h = History::new();
    for (i, v) in [10u64, 20, 30, 40, 50].iter().enumerate() {
        assert!(h.add("cpu", 100 + i as u64, *v));
    }
    h.add("cpu", 105, 900);
    let b = h.buckets("cpu", 0, 105);
    assert_eq!(b.len(), 720);
    let last = b[719];
    assert_eq!(
        (last.start, last.min, last.max, last.count),
        (105, 900, 900, 1)
    );
    let prev = b[718];
    assert_eq!(
        (prev.start, prev.min, prev.max, prev.count),
        (100, 10, 50, 5)
    );
    assert!((prev.avg - 30.0).abs() < 1e-9, "{}", prev.avg);
}

/// M1: a bucket nobody wrote is a gap: count 0 and zero figures.
#[test]
fn m1_a_bucket_with_no_sample_is_a_gap() {
    let mut h = History::new();
    h.add("cpu", 100, 10);
    h.add("cpu", 110, 20);
    let b = h.buckets("cpu", 0, 110);
    let gap = b[718]; // start 105
    assert_eq!(gap.start, 105);
    assert_eq!((gap.min, gap.max, gap.count), (0, 0, 0));
    assert_eq!(gap.avg, 0.0);
    assert_eq!(b[717].count, 1);
}

/// M1: an unknown series has no buckets at all.
#[test]
fn m1_an_unknown_series_has_no_buckets() {
    let h = History::new();
    assert!(h.buckets("cpu", 0, 100).is_empty());
}

/// M1: the ring is the retention: a sample one retention later takes the
/// same slot and replaces the old bucket.
#[test]
fn m1_a_sample_one_retention_later_replaces_the_old_bucket() {
    let mut h = History::new();
    h.add("cpu", 0, 10);
    h.add("cpu", 3600, 99);
    let b = h.buckets("cpu", 0, 3600);
    assert_eq!(b.len(), 720);
    assert_eq!(b[719].start, 3600);
    assert_eq!((b[719].min, b[719].max, b[719].count), (99, 99, 1));
    assert_eq!(
        b[0].start, 5,
        "the window starts one step after the old bucket"
    );
    assert!(
        b.iter().all(|x| !(x.count > 0 && x.min == 10)),
        "old bucket gone"
    );
}

/// M1: the next tier folds whole buckets of the one before: min of mins, max
/// of maxes, the average weighted by count (not an average of averages).
#[test]
fn m1_a_higher_tier_weights_the_average_by_count() {
    let mut h = History::new();
    // 5 samples of 10 in the 5 s bucket at 0, 2 samples of 40 in the one at 5;
    // each tier folds the raw samples directly, with no cascade from the tier
    // below; the sample at 20 only moves the window on to the next bucket.
    for t in 0..5 {
        h.add("ram", t, 10);
    }
    for t in 5..7 {
        h.add("ram", t, 40);
    }
    h.add("ram", 20, 7);
    let b = h.buckets("ram", 1, 20);
    assert_eq!(b.len(), 720);
    let folded = b[718]; // start 0
    assert_eq!(folded.start, 0);
    assert_eq!((folded.min, folded.max, folded.count), (10, 40, 7));
    assert!(
        (folded.avg - 130.0 / 7.0).abs() < 1e-9,
        "weighted 130/7, not 25: {}",
        folded.avg
    );
}

/// M1: every tier gets the samples: the 1 h step holds an hour of them.
#[test]
fn m1_the_last_tier_folds_an_hour() {
    let mut h = History::new();
    for t in 0..3600 {
        h.add("cpu", t, if t == 1234 { 1000 } else { 100 });
    }
    h.add("cpu", 3600, 5);
    let b = h.buckets("cpu", 4, 3600);
    assert_eq!(b.len(), 720);
    let hour = b[718];
    assert_eq!(
        (hour.start, hour.count, hour.min, hour.max),
        (0, 3600, 100, 1000)
    );
}

/// M1: the memory bound: a series past `MAX_SERIES` is refused, the held
/// ones keep folding.
#[test]
fn m1_series_are_bounded() {
    let mut h = History::new();
    for i in 0..MAX_SERIES {
        assert!(h.add(&format!("s{i}"), 1, 1), "series {i}");
    }
    assert!(!h.add("one-too-many", 1, 1));
    assert_eq!(h.series_count(), MAX_SERIES);
    assert!(h.add("s0", 2, 2), "a held series still takes samples");
    assert!(h.buckets("one-too-many", 0, 2).is_empty());
}

/// M1: a ring never grows: a long run leaves each tier at its bucket count.
#[test]
fn m1_a_long_run_keeps_every_tier_at_its_size() {
    let mut h = History::new();
    for t in (0..40_000u64).step_by(7) {
        h.add("cpu", t, t % 1000);
    }
    for (i, tier) in TIERS.iter().enumerate() {
        assert_eq!(h.buckets("cpu", i, 39_998).len(), tier.buckets, "tier {i}");
    }
}

/// M1b: a `/proc/stat` field at the top of u64 makes the sum overflow: a failed
/// read, not a panic.
#[test]
fn m1b_an_overflowing_busy_sum_is_cpu_read_failed() {
    let root = tempfile::tempdir().unwrap();
    stat(root.path(), "cpu 18446744073709551615 1 0 0 0\n");
    assert_eq!(read_cpu_times(root.path()), Err("cpu-read-failed"));
}

/// M1b: idle plus iowait overflowing is a failed read too.
#[test]
fn m1b_an_overflowing_idle_sum_is_cpu_read_failed() {
    let root = tempfile::tempdir().unwrap();
    stat(root.path(), "cpu 0 0 0 18446744073709551615 1\n");
    assert_eq!(read_cpu_times(root.path()), Err("cpu-read-failed"));
}

/// M1b: two values of u64::MAX in one bucket do not panic; the count is 2.
#[test]
fn m1b_two_huge_values_in_one_bucket_do_not_panic() {
    let mut h = History::new();
    assert!(h.add("cpu", 100, u64::MAX));
    assert!(h.add("cpu", 101, u64::MAX));
    let b = h.buckets("cpu", 0, 101);
    let last = b[719];
    assert_eq!((last.start, last.count), (100, 2));
    assert_eq!(last.max, u64::MAX);
    assert!(last.avg.is_finite() && last.avg > 0.0, "{}", last.avg);
}

/// M1b: a read after the ring has moved on, with no write between, shows the
/// old bucket as a gap: slot 0 holds start 0, the window wants start 3600.
#[test]
fn m1b_a_stale_bucket_reads_as_a_gap() {
    let mut h = History::new();
    h.add("cpu", 0, 10);
    let b = h.buckets("cpu", 0, 4000);
    assert_eq!(b.len(), 720);
    let wanted = b
        .iter()
        .find(|x| x.start == 3600)
        .expect("the window holds 3600");
    assert_eq!(
        (wanted.count, wanted.min, wanted.max),
        (0, 0, 0),
        "{wanted:?}"
    );
    assert!(
        b.iter().all(|x| x.count == 0),
        "no bucket carries the old sample"
    );
}

/// M2: a step back of 30 s still folds: the bucket of the earlier time takes
/// the new value into its min, max and count. (A day-one guard: M1's `add`
/// already judges a slot by its start.)
#[test]
fn m2_a_step_back_of_30s_still_folds() {
    let mut h = History::new();
    assert!(h.add("cpu", 1000, 10));
    assert!(h.add("cpu", 1030, 50));
    assert!(h.add("cpu", 1000, 3));
    let b = h.buckets("cpu", 0, 1000);
    let last = b.last().unwrap();
    assert_eq!(last.start, 1000);
    assert_eq!((last.min, last.max, last.count), (3, 10, 2), "{last:?}");
    assert_eq!(last.avg, 6.5);
}

/// M2: a step forward of 2 h leaves the buckets between as gaps. (A day-one
/// guard, as above.)
#[test]
fn m2_a_step_forward_of_2h_leaves_gaps() {
    let mut h = History::new();
    h.add("cpu", 1000, 10);
    h.add("cpu", 1000 + 7200, 20);
    for tier in [1, 2] {
        let b = h.buckets("cpu", tier, 1000 + 7200);
        let filled: Vec<u64> = b.iter().filter(|x| x.count > 0).map(|x| x.start).collect();
        let step = TIERS[tier].step_s;
        assert_eq!(
            filled,
            vec![1000 / step * step, 8200 / step * step],
            "tier {tier}"
        );
        assert!(b.iter().filter(|x| x.count == 0).count() >= b.len() - 2);
    }
}
