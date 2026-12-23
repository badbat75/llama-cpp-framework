//! LV2f tests: the tail as amended (ARCHITECTURE.md "Amended after the built
//! observer met LV4's tests", LV2f): `lines` 1 to 10 000, the answer in frames
//! ending `done`, each line `{text, time}`, the read capped at `lines` and
//! 5 MiB keeping the newest, a killed child answering what it wrote with
//! `truncated: true`; and the follow queue counting every line as a byte.
//! A fake journal, no sleeps; the real child only where the kill is the
//! behaviour (`sh`, never journalctl).

use super::*;

const MIB5: usize = 5 * 1024 * 1024;

fn stamped(cursor: &str, text: &str, ts: Option<Value>) -> String {
    let mut v = json!({"__CURSOR": cursor, "MESSAGE": text, "PRIORITY": "6"});
    if let Some(ts) = ts {
        v["__REALTIME_TIMESTAMP"] = ts;
    }
    v.to_string()
}

fn tailed(out: Vec<String>, lines: usize) -> (Duplex, FakeJournal) {
    let j = FakeJournal {
        tail_out: out.join("\n").into_bytes(),
        ..Default::default()
    };
    let st = run(
        &tail_req(json!("gateway"), lines),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    (st, j)
}

fn numbered(n: usize, width: usize) -> Vec<String> {
    (1..=n)
        .map(|i| {
            let text = format!("{i:06} {}", "x".repeat(width));
            stamped(&format!("c{i}"), &text, None)
        })
        .collect()
}

fn all_texts(frames: &[Value]) -> Vec<String> {
    frames.iter().flat_map(texts).collect()
}

// ---- the bound on `lines`

#[test]
fn lv2f_a_tail_of_10000_lines_is_accepted_and_10001_is_refused_with_no_child() {
    let ok = tail_argv(&Log::Gateway, 10_000).expect("10 000 lines accepted");
    assert!(
        ok.ends_with(&["-n".to_string(), "10000".to_string()]),
        "{ok:?}"
    );
    assert_eq!(
        tail_argv(&Log::Gateway, 10_001),
        Err(ObserverError::BadRequest)
    );
    assert_eq!(tail_argv(&Log::Gateway, 0), Err(ObserverError::BadRequest));
    for lines in [0u64, 10_001, u64::MAX] {
        let j = FakeJournal::default();
        let req = json!({"Tail": {"log": "gateway", "principal": "alice", "lines": lines}});
        let st = run(&req, &j, &FakeMembers::always(), clock());
        assert!(j.calls.borrow().is_empty(), "a child ran for {lines} lines");
        let f = st.frames();
        assert_eq!(f.len(), 1, "{lines}");
        assert_eq!(f[0]["error"], "log-bad-request", "{lines}");
    }
}

#[test]
fn lv2f_a_tail_of_10000_lines_is_served_with_the_argv_asking_10000() {
    let (st, j) = tailed(numbered(3, 5), 10_000);
    assert_eq!(j.calls.borrow().len(), 1);
    assert!(j.calls.borrow()[0].ends_with(&["-n".to_string(), "10000".to_string()]));
    assert_eq!(all_texts(&st.frames()).len(), 3);
}

// ---- frames and `done`

#[test]
fn lv2f_a_long_tail_is_several_frames_in_order_only_the_last_done() {
    // 3000 lines of about 700 bytes: about 2.1 MB of text, over two frames.
    let (st, _) = tailed(numbered(3000, 700), 3000);
    let frames = st.frames();
    assert!(frames.len() >= 3, "{} frames", frames.len());
    for size in frame_sizes(&st) {
        assert!(size <= MAX_FRAME as usize, "{size}");
    }
    let got = all_texts(&frames);
    let want: Vec<String> = (1..=3000)
        .map(|i| format!("{i:06} {}", "x".repeat(700)))
        .collect();
    assert_eq!(got, want, "the frames' lines are not the log in order");
    let (last, rest) = frames.split_last().unwrap();
    for f in rest {
        assert_ne!(f["done"], true, "a frame before the last is done");
    }
    assert_eq!(last["done"], true);
    assert_eq!(last["cursor"], "c3000");
    assert_eq!(last["truncated"], false);
}

#[test]
fn lv2f_an_empty_log_is_one_frame_with_done() {
    let (st, _) = tailed(Vec::new(), 500);
    let frames = st.frames();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["lines"], json!([]));
    assert_eq!(frames[0]["cursor"], Value::Null);
    assert_eq!(frames[0]["truncated"], false);
    assert_eq!(frames[0]["done"], true);
}

#[test]
fn lv2f_a_short_tail_is_one_frame_with_done() {
    let (st, _) = tailed(numbered(3, 5), 500);
    let frames = st.frames();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["done"], true);
    assert_eq!(frames[0]["cursor"], "c3");
}

// ---- `time`

#[test]
fn lv2f_each_tail_line_carries_its_time_in_whole_seconds_or_null() {
    let out = vec![
        stamped("c1", "a", Some(json!("1700000000000000"))),
        stamped("c2", "b", Some(json!("1700000042999999"))),
        stamped("c3", "no time", None),
        stamped("c4", "bad time", Some(json!("soon"))),
        stamped("c5", "negative", Some(json!("-5"))),
    ];
    let (st, _) = tailed(out, 500);
    let lines = st.frames()[0]["lines"].clone();
    let times: Vec<Value> = lines
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["time"].clone())
        .collect();
    assert_eq!(
        times,
        [
            json!(1_700_000_000u64),
            json!(1_700_000_042u64),
            Value::Null,
            Value::Null,
            Value::Null
        ]
    );
    assert_eq!(lines[0]["text"], "a");
}

#[test]
fn lv2f_every_line_of_a_multi_line_entry_carries_the_entry_time() {
    let out = vec![stamped("c1", "one\ntwo", Some(json!("1700000007000000")))];
    let (st, _) = tailed(out, 500);
    let lines = st.frames()[0]["lines"].clone();
    assert_eq!(lines.as_array().unwrap().len(), 2);
    for l in lines.as_array().unwrap() {
        assert_eq!(l["time"], json!(1_700_000_007u64), "{l}");
    }
}

#[test]
fn lv2f_each_follow_line_carries_its_time_too() {
    let c = clock();
    let j = FakeJournal {
        follow_lines: vec![
            stamped("c1", "timed", Some(json!("1700000009000000"))),
            stamped("c2", "bare", None),
        ],
        step: 1,
        clock: Some(c),
        ..Default::default()
    };
    let req = json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}});
    let st = run(&req, &j, &FakeMembers::always(), c);
    let lines: Vec<Value> = st
        .frames()
        .iter()
        .flat_map(|f| f["lines"].as_array().cloned().unwrap_or_default())
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0]["text"], "timed");
    assert_eq!(lines[0]["time"], json!(1_700_000_009u64));
    assert_eq!(lines[1]["text"], "bare");
    assert_eq!(lines[1]["time"], Value::Null);
}

// ---- the caps

#[test]
fn lv2f_a_tail_keeps_the_newest_lines_up_to_the_asked_count() {
    // The journal gave 150 for the 100 asked: the newest 100 stay.
    let (st, _) = tailed(numbered(150, 5), 100);
    let frames = st.frames();
    let got = all_texts(&frames);
    assert_eq!(got.len(), 100);
    assert!(got[0].starts_with("000051"), "{}", got[0]);
    assert!(got[99].starts_with("000150"));
    assert_eq!(frames.last().unwrap()["truncated"], true);
    assert_eq!(frames.last().unwrap()["done"], true);
}

#[test]
fn lv2f_a_tail_of_6_mib_keeps_5_mib_of_text_newest_first_kept() {
    // 4400 lines of 1500 bytes: 6.6 MB of text, over the 5 MiB cap.
    let (st, _) = tailed(numbered(4400, 1500), 10_000);
    let frames = st.frames();
    for size in frame_sizes(&st) {
        assert!(size <= MAX_FRAME as usize, "{size}");
    }
    let got = all_texts(&frames);
    let total: usize = got.iter().map(|t| t.len()).sum();
    assert!(total <= MIB5, "{total} bytes of text kept");
    assert!(
        total > MIB5 - 2 * 1507,
        "{total}: far under the cap, more was dropped"
    );
    assert!(
        got.last().unwrap().starts_with("004400"),
        "the newest line was dropped"
    );
    assert!(!got[0].starts_with("000001"), "the oldest line was kept");
    let first: usize = got[0][..6].parse().unwrap();
    for (i, t) in got.iter().enumerate() {
        assert!(t.starts_with(&format!("{:06}", first + i)), "gap at {i}");
    }
    let last = frames.last().unwrap();
    assert_eq!(last["truncated"], true);
    assert_eq!(last["done"], true);
    assert_eq!(last["cursor"], "c4400");
}

// ---- a killed child

#[cfg(target_os = "linux")]
fn killed_journal(script: &str, kill_ms: u64) -> super::super::runtime::ChildJournal {
    super::super::runtime::ChildJournal {
        program: "sh".into(),
        prefix: vec!["-c".into(), script.into(), "sh".into()],
        tail_kill: Duration::from_millis(kill_ms),
        line_max: 1 << 20,
    }
}

#[cfg(target_os = "linux")]
fn serve_with(j: &dyn Journal) -> Duplex {
    let mut s = Duplex::with(&tail_req(json!("gateway"), 500));
    let m = FakeMembers::always();
    let deps = Deps {
        journal: j,
        members: &m,
        clock: clock(),
        sampler: &super::super::sampler::Sampler::new(std::path::PathBuf::new()),
        store: std::path::Path::new(""),
    };
    let _ = serve_connection(&mut s, BFF, BFF, &deps);
    s
}

#[cfg(target_os = "linux")]
#[test]
fn lv2f_a_child_killed_at_the_bound_answers_what_it_wrote_truncated() {
    let script = r#"printf '%s\n' '{"__CURSOR":"c1","MESSAGE":"one"}' '{"__CURSOR":"c2","MESSAGE":"two"}'; exec sleep 30"#;
    let st = serve_with(&killed_journal(script, 300));
    let frames = st.frames();
    assert_eq!(all_texts(&frames), ["one", "two"]);
    let last = frames.last().unwrap();
    assert_eq!(
        last["truncated"], true,
        "a killed child is not marked truncated"
    );
    assert_eq!(last["done"], true);
    assert_eq!(last["cursor"], "c2");
}

#[cfg(target_os = "linux")]
#[test]
fn lv2f_a_child_that_ends_by_itself_is_not_truncated() {
    let script = r#"printf '%s\n' '{"__CURSOR":"c1","MESSAGE":"one"}'"#;
    let st = serve_with(&killed_journal(script, 5000));
    let frames = st.frames();
    assert_eq!(all_texts(&frames), ["one"]);
    assert_eq!(frames.last().unwrap()["truncated"], false);
    assert_eq!(frames.last().unwrap()["done"], true);
}

// ---- the follow queue counts every line

/// Empty lines weigh nothing in bytes: the queue must count each as at least
/// one, or a child writing only newlines grows it without bound. An awk stage
/// counts the lines it passes on into a file; it stops counting when the
/// reader stops reading (the queue full, the pipe full).
#[cfg(target_os = "linux")]
#[test]
fn lv2f_a_follow_of_empty_lines_is_bounded_by_the_queue_too() {
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let counter = dir.path().join("passed");
    let total = 6_000_000u64;
    let script = format!(
        "yes '' | head -n {total} | awk -v f=\"$1\" '{{ n++; if (n % 1000 == 0) {{ print n > f; close(f) }}; print }}'"
    );
    let j = killed_journal(&script, 5000);
    let source = j
        .follow_source(&[counter.to_str().unwrap().to_string()])
        .unwrap();
    let read = || {
        std::fs::read_to_string(&counter)
            .ok()
            .and_then(|t| t.trim().parse::<u64>().ok())
            .unwrap_or(0)
    };
    let mut last = (0u64, Instant::now());
    let t = Instant::now();
    loop {
        let now = read();
        if now != last.0 {
            last = (now, Instant::now());
        }
        if now >= total - 1000 || (now > 0 && last.1.elapsed() > Duration::from_millis(500)) {
            break;
        }
        assert!(
            t.elapsed() < Duration::from_secs(20),
            "never settled at {now}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // One byte a line: the queue holds 1 MiB of them; the pipes in the
    // chain hold some more.
    let passed = read();
    assert!(passed > 0, "the child wrote nothing");
    assert!(
        passed <= (1 << 20) + 512 * 1024,
        "{passed} empty lines went through an unread follow: the queue is unbounded"
    );
    drop(source);
}

// ---- LV2g: the tail read has no raw-JSON byte cap of its own

/// A real child printing `n` journal entries: a MESSAGE of `width` bytes
/// behind a 6-digit number, and `pad` bytes of another field the tail never
/// shows (journalctl's raw JSON is much bigger than the text).
#[cfg(target_os = "linux")]
fn entries_child(n: usize, width: usize, pad: usize) -> super::super::runtime::ChildJournal {
    let script = format!(
        r#"awk 'BEGIN {{ t = sprintf("%{width}s", ""); gsub(/ /, "t", t); p = sprintf("%{pad}s", ""); gsub(/ /, "p", p); for (i = 1; i <= {n}; i++) printf "{{\"__CURSOR\":\"c%d\",\"MESSAGE\":\"%06d %s\",\"PAD\":\"%s\"}}\n", i, i, t, p }}'"#
    );
    killed_journal(&script, 20_000)
}

#[cfg(target_os = "linux")]
fn tail_of(j: &dyn Journal, lines: usize) -> Vec<Value> {
    let mut s = Duplex::with(&tail_req(json!("gateway"), lines));
    let m = FakeMembers::always();
    let deps = Deps {
        journal: j,
        members: &m,
        clock: clock(),
        sampler: &super::super::sampler::Sampler::new(std::path::PathBuf::new()),
        store: std::path::Path::new(""),
    };
    let _ = serve_connection(&mut s, BFF, BFF, &deps);
    s.frames()
}

#[cfg(target_os = "linux")]
#[test]
fn lv2g_a_raw_read_over_4_mib_with_text_under_the_caps_comes_back_whole() {
    // 3000 entries of about 2.1 KB raw (6.3 MB, over 4 MiB), 6 bytes of text
    // each in the number: every asked line must come back, none cut.
    let frames = tail_of(&entries_child(3000, 0, 2000), 3000);
    let got = all_texts(&frames);
    assert_eq!(got.len(), 3000, "lines lost to a cap on the raw read");
    for (i, t) in got.iter().enumerate() {
        assert!(t.starts_with(&format!("{:06}", i + 1)), "gap at {i}: {t}");
    }
    let last = frames.last().unwrap();
    assert_eq!(last["truncated"], false);
    assert_eq!(last["done"], true);
    assert_eq!(last["cursor"], "c3000");
}

#[cfg(target_os = "linux")]
#[test]
fn lv2g_raw_output_with_over_5_mib_of_text_keeps_the_newest_and_says_truncated() {
    // 4400 entries of 1500 bytes of text plus 500 of padding: 6.6 MB of text.
    let frames = tail_of(&entries_child(4400, 1500, 500), 10_000);
    let got = all_texts(&frames);
    let total: usize = got.iter().map(|t| t.len()).sum();
    assert!(total <= MIB5, "{total} bytes of text kept");
    assert!(total > MIB5 - 2 * 1507, "{total}: far under the cap");
    assert!(
        got.last().unwrap().starts_with("004400"),
        "newest line lost"
    );
    assert!(!got[0].starts_with("000001"), "the oldest line was kept");
    let first: usize = got[0][..6].parse().unwrap();
    for (i, t) in got.iter().enumerate() {
        assert!(t.starts_with(&format!("{:06}", first + i)), "gap at {i}");
    }
    let last = frames.last().unwrap();
    assert_eq!(last["truncated"], true);
    assert_eq!(last["done"], true);
    assert_eq!(last["cursor"], "c4400");
}

#[test]
fn lv2g_a_time_too_big_for_a_u64_is_null_and_a_plus_sign_is_what_u64_parse_gives() {
    let out = vec![
        stamped("c1", "huge", Some(json!("99999999999999999999"))),
        // Rust's `u64::from_str` accepts a leading `+`: 5 microseconds is 0
        // whole seconds. journalctl never prints it; pinned as built, so a
        // change to a stricter digits-only parse is a deliberate edit here.
        stamped("c2", "plus", Some(json!("+5"))),
    ];
    let (st, _) = tailed(out, 500);
    let lines = st.frames()[0]["lines"].clone();
    assert_eq!(lines[0]["time"], Value::Null, "{lines}");
    assert_eq!(lines[1]["time"], json!(0), "{lines}");
}

// ---- LV2h: the child's tail answer is the default path's, entry cuts included

/// The same stdout through the child (`cat <file>`, so the bytes are the same)
/// and through the default path (`answer_from_stdout`).
#[cfg(target_os = "linux")]
fn both(entries: &[String], lines: usize, engine: bool) -> (TailAnswer, TailAnswer) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("stdout");
    let mut bytes = entries.join("\n").into_bytes();
    bytes.push(b'\n');
    std::fs::write(&file, &bytes).unwrap();
    let j = killed_journal(r#"cat "$1""#, 20_000);
    let child = j
        .tail_answer(&[file.to_str().unwrap().to_string()], lines, engine)
        .unwrap();
    (child, answer_from_stdout(&bytes, lines, engine, false))
}

#[cfg(target_os = "linux")]
fn same(child: &TailAnswer, default: &TailAnswer) {
    assert_eq!(
        child.lines, default.lines,
        "lines differ from the default path"
    );
    assert_eq!(child.cursor, default.cursor);
    assert_eq!(child.truncated, default.truncated);
}

#[cfg(target_os = "linux")]
fn texts_of(a: &TailAnswer) -> Vec<&str> {
    a.lines.iter().map(|(t, _)| t.as_str()).collect()
}

#[cfg(target_os = "linux")]
#[test]
fn lv2h_the_lines_cap_falls_inside_an_older_entry_and_the_newest_n_lines_come_back() {
    let entries = vec![
        stamped("cA", "a1\na2\na3\na4", Some(json!("1700000001000000"))),
        stamped("cB", "b1\nb2\nb3", Some(json!("1700000002000000"))),
    ];
    let (child, default) = both(&entries, 5, false);
    assert_eq!(texts_of(&default), ["a3", "a4", "b1", "b2", "b3"]);
    assert_eq!(texts_of(&child), ["a3", "a4", "b1", "b2", "b3"]);
    assert!(child.truncated);
    assert_eq!(child.cursor.as_deref(), Some("cB"));
    // Each kept line keeps its own entry's time.
    assert_eq!(child.lines[0].1, Some(1_700_000_001));
    assert_eq!(child.lines[2].1, Some(1_700_000_002));
    same(&child, &default);
}

#[cfg(target_os = "linux")]
#[test]
fn lv2h_the_5_mib_cap_falls_inside_an_entry_as_in_the_default_path() {
    // 1100 entries of 4 lines of 1500 bytes: 6.6 MB of text, and 5 MiB is
    // not a whole number of 4-line entries.
    let entries: Vec<String> = (0..1100)
        .map(|e| {
            let message: Vec<String> = (0..4)
                .map(|l| format!("{:06} {}", e * 4 + l + 1, "x".repeat(1500 - 7)))
                .collect();
            stamped(&format!("c{e}"), &message.join("\n"), None)
        })
        .collect();
    let (child, default) = both(&entries, 10_000, false);
    let kept = child.lines.len();
    assert!(kept % 4 != 0, "the cap fell on an entry boundary: {kept}");
    assert!(child.truncated);
    assert!(child.lines.last().unwrap().0.starts_with("004400"));
    same(&child, &default);
}

#[cfg(target_os = "linux")]
#[test]
fn lv2h_engine_debug_lines_do_not_count_and_the_answer_matches_the_default_path() {
    let entries = vec![
        stamped(
            "c1",
            "0.00.000.001 I srv a1\n0.00.000.002 D srv dbg1\ncontinuation-of-debug",
            None,
        ),
        stamped("c2", "0.00.000.003 D srv dbg2", None),
        stamped("c3", "0.00.000.004 I srv c1\n0.00.000.005 I srv c2", None),
        stamped("c4", "0.00.000.006 D srv dbg3", None),
    ];
    for (lines, want, truncated) in [
        (
            2usize,
            vec!["0.00.000.004 I srv c1", "0.00.000.005 I srv c2"],
            true,
        ),
        (
            10,
            vec![
                "0.00.000.001 I srv a1",
                "0.00.000.004 I srv c1",
                "0.00.000.005 I srv c2",
            ],
            false,
        ),
    ] {
        let (child, default) = both(&entries, lines, true);
        assert_eq!(texts_of(&child), want, "lines {lines}");
        assert_eq!(child.truncated, truncated, "lines {lines}");
        assert_eq!(child.cursor.as_deref(), Some("c4"));
        same(&child, &default);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn lv2h_a_raw_line_over_the_bound_sets_truncated() {
    let script = r#"printf '%s\n' '{"__CURSOR":"c1","MESSAGE":"first"}'; printf '{"__CURSOR":"c2","MESSAGE":"%s"}\n' "$(head -c 3000 /dev/zero | tr '\0' x)"; printf '%s\n' '{"__CURSOR":"c3","MESSAGE":"last"}'"#;
    let mut j = killed_journal(script, 20_000);
    j.line_max = 500;
    let a = j.tail_answer(&[], 500, false).unwrap();
    assert_eq!(texts_of(&a), ["first", "last"]);
    assert_eq!(a.cursor.as_deref(), Some("c3"));
    assert!(a.truncated, "a dropped raw line left the answer whole");
}
