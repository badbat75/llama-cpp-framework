//! LV2 tests: the observer over a fake journal, a fake peer credential, a fake
//! membership and a fake clock. No child, no socket, no sleep.

use super::*;
use pai_core::client::pipe::{read_frame, write_frame};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, Ordering};

const BFF: u32 = 990;

struct Duplex {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
    reads: usize,
}

impl Duplex {
    fn with(request: &Value) -> Self {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, request.to_string().as_bytes()).unwrap();
        Duplex {
            input: Cursor::new(bytes),
            output: Vec::new(),
            reads: 0,
        }
    }
    /// Every frame the observer wrote, as JSON.
    fn frames(&self) -> Vec<Value> {
        let mut r = Cursor::new(self.output.clone());
        let mut out = Vec::new();
        while let Some(body) = read_frame(&mut r).unwrap() {
            out.push(serde_json::from_slice(&body).unwrap());
        }
        out
    }
}

impl Read for Duplex {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.reads += 1;
        self.input.read(buf)
    }
}
impl Write for Duplex {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.output.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct FakeJournal {
    /// The stdout a tail answers.
    tail_out: Vec<u8>,
    /// The entries a follow yields, each read advancing the clock by `step`.
    follow_lines: Vec<String>,
    step: u64,
    clock: Option<&'static FakeClock>,
    calls: RefCell<Vec<Vec<String>>>,
}

struct FakeClock(AtomicU64);
impl Clock for FakeClock {
    fn now_secs(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Ticking {
    lines: std::vec::IntoIter<String>,
    step: u64,
    clock: &'static FakeClock,
}
impl Read for Ticking {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Ok(0)
    }
}
impl BufRead for Ticking {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        Ok(&[])
    }
    fn consume(&mut self, _: usize) {}
    fn read_line(&mut self, buf: &mut String) -> io::Result<usize> {
        match self.lines.next() {
            Some(l) => {
                self.clock.0.fetch_add(self.step, Ordering::SeqCst);
                buf.push_str(&l);
                buf.push('\n');
                Ok(l.len() + 1)
            }
            None => Ok(0),
        }
    }
}

impl Journal for FakeJournal {
    fn tail(&self, argv: &[String]) -> io::Result<Vec<u8>> {
        self.calls.borrow_mut().push(argv.to_vec());
        Ok(self.tail_out.clone())
    }
    fn follow(&self, argv: &[String]) -> io::Result<Box<dyn BufRead + Send>> {
        self.calls.borrow_mut().push(argv.to_vec());
        Ok(Box::new(Ticking {
            lines: self.follow_lines.clone().into_iter(),
            step: self.step,
            clock: self
                .clock
                .unwrap_or_else(|| Box::leak(Box::new(FakeClock(AtomicU64::new(0))))),
        }))
    }
}

struct FakeMembers {
    /// How many checks answer true before the first false.
    yes: Cell<usize>,
    asked: RefCell<Vec<String>>,
}
impl FakeMembers {
    fn always() -> Self {
        Self::first(usize::MAX)
    }
    fn first(n: usize) -> Self {
        FakeMembers {
            yes: Cell::new(n),
            asked: RefCell::new(Vec::new()),
        }
    }
}
impl Members for FakeMembers {
    fn is_member(&self, principal: &str) -> bool {
        self.asked.borrow_mut().push(principal.to_string());
        let n = self.yes.get();
        if n == 0 {
            return false;
        }
        self.yes.set(n - 1);
        true
    }
}

fn entry(cursor: &str, message: Value) -> String {
    json!({"__CURSOR": cursor, "__REALTIME_TIMESTAMP": "1700000000000000",
           "MESSAGE": message, "PRIORITY": "6"})
    .to_string()
}
fn bytes(s: &str) -> Value {
    json!(s.as_bytes())
}
fn tail_req(log: Value, lines: usize) -> Value {
    json!({"Tail": {"log": log, "principal": "alice", "lines": lines}})
}
fn texts(frame: &Value) -> Vec<String> {
    frame["lines"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|l| l["text"].as_str().unwrap().to_string())
        .collect()
}

/// Run one connection from the bff's uid and give the stream.
fn run(req: &Value, journal: &FakeJournal, members: &FakeMembers, clock: &FakeClock) -> Duplex {
    let mut s = Duplex::with(req);
    let deps = Deps {
        journal,
        members,
        clock,
        sampler: &super::sampler::Sampler::new(std::path::PathBuf::new()),
        store: std::path::Path::new(""),
    };
    let _ = serve_connection(&mut s, BFF, BFF, &deps);
    s
}
fn clock() -> &'static FakeClock {
    Box::leak(Box::new(FakeClock(AtomicU64::new(0))))
}

// ---- euid 0

#[test]
fn lv2_euid_zero_is_refused_and_another_uid_runs() {
    assert_eq!(check_euid(0), Err(ObserverError::Euid0));
    assert_eq!(check_euid(998), Ok(()));
}

// ---- argv

const BASE: [&str; 7] = [
    "-u",
    "UNIT",
    "-o",
    "json",
    "--output-fields=MESSAGE,PRIORITY",
    "--no-pager",
    "-q",
];
fn argv(unit: &str, extra: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = BASE.iter().map(|x| x.replace("UNIT", unit)).collect();
    v.extend(extra.iter().map(|x| x.to_string()));
    v
}

#[test]
fn lv2_tail_argv_is_exact_for_each_log() {
    pai_core::isolated::isolated(
        "observer::tests::lv2_tail_argv_is_exact_for_each_log",
        lv2_tail_argv_is_exact_for_each_log_phase,
    );
}

/// The tail argv of each log. A Strata instance reads Strata's record, so the data root is redirected and the phase runs isolated.
fn lv2_tail_argv_is_exact_for_each_log_phase() {
    let _root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(_root.path());
    let cases = [
        (
            Log::Instance("a1b2c3d4".into()),
            "llama.cpp@a1b2c3d4.service",
        ),
        (Log::Gateway, "private-ai-gateway.service"),
        (Log::Manager, "private-ai-manager.service"),
        (Log::Web, "private-ai-bff.service"),
    ];
    for (log, unit) in cases {
        assert_eq!(
            tail_argv(&log, 500),
            Ok(argv(unit, &["-n", "500"])),
            "{unit}"
        );
    }
}

#[test]
fn lv2_follow_argv_is_exact_with_and_without_a_cursor() {
    let log = Log::Gateway;
    let u = "private-ai-gateway.service";
    assert_eq!(
        follow_argv(&log, Some("s=ab;i=1;b=2")),
        Ok(argv(u, &["--after-cursor=s=ab;i=1;b=2", "-f"]))
    );
    assert_eq!(follow_argv(&log, None), Ok(argv(u, &["-n", "0", "-f"])));
}

#[test]
fn lv2_an_invalid_instance_id_is_refused_before_any_child() {
    let long = "a".repeat(33);
    for id in [
        "",
        "A",
        "a*",
        "a?",
        "a[b]",
        "../x",
        "-a",
        "a b",
        "a.service",
        long.as_str(),
    ] {
        assert_eq!(
            tail_argv(&Log::Instance(id.into()), 10),
            Err(ObserverError::BadRequest),
            "{id:?}"
        );
        let j = FakeJournal::default();
        let st = run(
            &tail_req(json!({"instance": id}), 10),
            &j,
            &FakeMembers::always(),
            clock(),
        );
        assert!(j.calls.borrow().is_empty(), "child spawned for {id:?}");
        assert!(
            st.frames().last().is_some_and(|f| f["error"].is_string()),
            "{id:?}"
        );
    }
}

#[test]
fn lv2_a_bad_cursor_is_refused_before_any_child() {
    let long = "a".repeat(513);
    for c in ["", "a b", "a\nb", "a\"b", "a$b", "é", long.as_str()] {
        assert_eq!(
            follow_argv(&Log::Web, Some(c)),
            Err(ObserverError::BadCursor),
            "{c:?}"
        );
        let j = FakeJournal::default();
        let req = json!({"Follow": {"log": "web", "principal": "alice", "after": c}});
        let st = run(&req, &j, &FakeMembers::always(), clock());
        assert!(j.calls.borrow().is_empty(), "child spawned for {c:?}");
        assert_eq!(st.frames().last().unwrap()["error"], "log-bad-cursor");
    }
    let edge = "a".repeat(512);
    assert!(follow_argv(&Log::Web, Some(&edge)).is_ok());
    assert!(follow_argv(&Log::Web, Some("s=A;i=1_b-2")).is_ok());
}

#[test]
fn lv2_an_unknown_log_name_is_refused() {
    let j = FakeJournal::default();
    let st = run(
        &tail_req(json!("kernel"), 10),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    assert!(j.calls.borrow().is_empty());
    assert!(st.frames().last().unwrap()["error"].is_string());
}

// ---- peer, membership

#[test]
fn lv2_a_peer_of_another_uid_is_closed_unread() {
    let j = FakeJournal::default();
    let m = FakeMembers::always();
    let c = clock();
    let mut st = Duplex::with(&tail_req(json!("gateway"), 10));
    let deps = Deps {
        journal: &j,
        members: &m,
        clock: c,
        sampler: &super::sampler::Sampler::new(std::path::PathBuf::new()),
        store: std::path::Path::new(""),
    };
    let _ = serve_connection(&mut st, BFF + 1, BFF, &deps);
    assert_eq!(st.reads, 0, "a byte was read from a foreign peer");
    assert!(
        st.output.is_empty(),
        "something was written to a foreign peer"
    );
    assert!(j.calls.borrow().is_empty());
    assert!(m.asked.borrow().is_empty());
}

#[test]
fn lv2_a_non_member_is_refused_with_no_child_for_tail_and_follow() {
    for req in [
        tail_req(json!("gateway"), 10),
        json!({"Follow": {"log": "gateway", "principal": "mallory", "after": null}}),
    ] {
        let j = FakeJournal::default();
        let m = FakeMembers::first(0);
        let st = run(&req, &j, &m, clock());
        assert!(j.calls.borrow().is_empty());
        let f = st.frames();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0]["error"], "not-authorized");
    }
}

#[test]
fn lv2_a_follow_ends_when_membership_drops_at_the_60s_recheck() {
    let c = clock();
    let lines: Vec<String> = (1..=10)
        .map(|i| entry(&format!("c{i}"), json!(format!("line-{i}"))))
        .collect();
    let j = FakeJournal {
        follow_lines: lines,
        step: 30,
        clock: Some(c),
        ..Default::default()
    };
    // The check at the start passes; the next one (60 s on) fails.
    let m = FakeMembers::first(1);
    let req = json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}});
    let st = run(&req, &j, &m, c);
    let f = st.frames();
    let all: Vec<String> = f.iter().flat_map(texts).collect();
    assert!(all.contains(&"line-1".to_string()), "{all:?}");
    assert!(
        !all.contains(&"line-5".to_string()),
        "followed past the re-check: {all:?}"
    );
    assert_eq!(f.last().unwrap()["error"], "not-authorized");
    assert_eq!(m.asked.borrow().len(), 2, "one start check, one re-check");
}

#[test]
fn lv2_a_follow_does_not_recheck_before_60s() {
    let c = clock();
    let lines: Vec<String> = (1..=5)
        .map(|i| entry(&format!("c{i}"), json!(format!("line-{i}"))))
        .collect();
    let j = FakeJournal {
        follow_lines: lines,
        step: 10,
        clock: Some(c),
        ..Default::default()
    };
    let m = FakeMembers::first(1);
    let req = json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}});
    let st = run(&req, &j, &m, c);
    let all: Vec<String> = st.frames().iter().flat_map(texts).collect();
    assert_eq!(all.len(), 5, "{all:?}");
    assert_eq!(m.asked.borrow().len(), 1);
}

// ---- tail answers and caps

#[test]
fn lv2_a_tail_answers_lines_and_the_last_cursor() {
    let out = [entry("c1", json!("one")), entry("c2", json!("two"))].join("\n");
    let j = FakeJournal {
        tail_out: out.into_bytes(),
        ..Default::default()
    };
    let st = run(
        &tail_req(json!("manager"), 500),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    let f = st.frames();
    assert_eq!(f.len(), 1);
    assert_eq!(texts(&f[0]), ["one", "two"]);
    assert_eq!(f[0]["cursor"], "c2");
    assert_eq!(f[0]["truncated"], false);
    assert_eq!(
        j.calls.borrow()[0],
        argv("private-ai-manager.service", &["-n", "500"])
    );
}

#[test]
fn lv2_a_tail_is_capped_at_500_lines() {
    let out: Vec<String> = (1..=600)
        .map(|i| entry(&format!("c{i}"), json!(format!("l{i}"))))
        .collect();
    let j = FakeJournal {
        tail_out: out.join("\n").into_bytes(),
        ..Default::default()
    };
    let st = run(
        &tail_req(json!("gateway"), 500),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    let f = &st.frames()[0];
    assert_eq!(texts(f).len(), 500);
    assert_eq!(f["truncated"], true);
}

#[test]
fn lv2_a_line_is_cut_at_2048_characters() {
    let out = entry("c1", json!("y".repeat(3000)));
    let j = FakeJournal {
        tail_out: out.into_bytes(),
        ..Default::default()
    };
    let st = run(
        &tail_req(json!("web"), 10),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    assert_eq!(texts(&st.frames()[0])[0].chars().count(), 2048);
}

#[test]
fn lv2_the_17th_connection_is_refused_and_a_released_slot_is_reusable() {
    let limit = ConnLimit::new(16);
    let held: Vec<_> = (0..16)
        .map(|_| limit.try_acquire().expect("within 16"))
        .collect();
    assert!(limit.try_acquire().is_none());
    drop(held);
    assert!(limit.try_acquire().is_some());
}

// ---- display_lines on the journal's MESSAGE

#[test]
fn lv2_a_byte_array_message_goes_through_display_lines() {
    let _no_config = pai_core::paths::no_machine_config();
    let out = [
        entry("c1", bytes("0.00.001.000 D prompt: my secret question")),
        entry("c2", bytes("0.00.002.000 I \u{1b}[31mkept\u{1b}[0m")),
        entry("c3", json!("0.00.003.000 D plain string debug")),
        entry("c4", json!("0.00.004.000 W warn")),
        entry("c5", json!([0x66, 0xff, 0x6f])),
    ]
    .join("\n");
    let j = FakeJournal {
        tail_out: out.into_bytes(),
        ..Default::default()
    };
    let st = run(
        &tail_req(json!({"instance": "a1b2c3d4"}), 500),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    let t = texts(&st.frames()[0]);
    assert_eq!(t[..2], ["0.00.002.000 I kept", "0.00.004.000 W warn"]);
    assert_eq!(t[2], "f\u{fffd}o", "invalid UTF-8 is decoded lossily");
    assert_eq!(t.len(), 3);
}

#[test]
fn lv2_only_the_engine_log_drops_debug_lines() {
    let out = entry("c1", json!("0.00.001.000 D kept in a gateway log"));
    let j = FakeJournal {
        tail_out: out.into_bytes(),
        ..Default::default()
    };
    let st = run(
        &tail_req(json!("gateway"), 10),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    assert_eq!(texts(&st.frames()[0]).len(), 1);
}

// ---- LV2b: the bounds of the tail and of the follow

#[test]
fn lv2b_a_tail_line_count_out_of_bounds_is_refused_before_any_child() {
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
fn lv2b_a_journal_entry_of_600_lines_is_capped_at_500() {
    let message: Vec<String> = (1..=600).map(|i| format!("line{i}")).collect();
    let j = FakeJournal {
        tail_out: entry("c1", json!(message.join("\n"))).into_bytes(),
        ..Default::default()
    };
    let st = run(
        &tail_req(json!("gateway"), 500),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    let f = &st.frames()[0];
    assert!(texts(f).len() <= 500, "{}", texts(f).len());
    assert_eq!(f["truncated"], true);
    assert_eq!(texts(f).first().unwrap(), "line101");
    assert_eq!(texts(f).last().unwrap(), "line600");
}

#[test]
fn lv2b_a_line_cut_keeps_the_newest_lines() {
    let out: Vec<String> = (1..=600)
        .map(|i| entry(&format!("c{i}"), json!(format!("l{i:03}"))))
        .collect();
    let j = FakeJournal {
        tail_out: out.join("\n").into_bytes(),
        ..Default::default()
    };
    let st = run(
        &tail_req(json!("gateway"), 500),
        &j,
        &FakeMembers::always(),
        clock(),
    );
    let f = &st.frames()[0];
    let t = texts(f);
    assert_eq!(f["truncated"], true);
    assert_eq!(t.len(), 500);
    assert_eq!(t.first().unwrap(), "l101");
    assert_eq!(t.last().unwrap(), "l600");
    assert_eq!(f["cursor"], "c600");
}

#[test]
fn lv2b_a_follow_entry_of_many_lines_is_split_into_frames_of_200() {
    let message: Vec<String> = (1..=450).map(|i| format!("m{i}")).collect();
    let j = FakeJournal {
        follow_lines: vec![entry("c1", json!(message.join("\n")))],
        ..Default::default()
    };
    let req = json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}});
    let st = run(&req, &j, &FakeMembers::always(), clock());
    let f = st.frames();
    let sizes: Vec<usize> = f.iter().map(|fr| texts(fr).len()).collect();
    assert!(sizes.iter().all(|&n| n <= 200), "{sizes:?}");
    let all: Vec<String> = f.iter().flat_map(texts).collect();
    assert_eq!(all, message);
}

/// The display cut and the stream going on, over the fake's whole line. It
/// does NOT pin the memory bound: the line is read whole here. The bound on
/// the read itself is `runtime_tests.rs` (`lv2c_*bounded*`).
#[test]
fn lv2b_an_over_long_follow_line_is_cut_for_display_and_the_stream_goes_on() {
    let huge = entry("c1", json!("x".repeat(2 * 1024 * 1024)));
    let j = FakeJournal {
        follow_lines: vec![huge, entry("c2", json!("after"))],
        ..Default::default()
    };
    let req = json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}});
    let st = run(&req, &j, &FakeMembers::always(), clock());
    // The opening heartbeat (LV5c) is not a line frame.
    let f: Vec<_> = st
        .frames()
        .into_iter()
        .filter(|fr| fr.get("heartbeat").is_none())
        .collect();
    assert_eq!(f.len(), 2, "{f:?}");
    let first_bytes: usize = texts(&f[0]).iter().map(|t| t.len()).sum();
    assert!(first_bytes <= 512 * 1024, "{first_bytes}");
    assert_eq!(texts(&f[1]), ["after"]);
    assert_eq!(f[1]["cursor"], "c2");
}

#[test]
fn lv2b_a_debug_entry_of_an_engine_follow_adds_no_line() {
    let _no_config = pai_core::paths::no_machine_config();
    let j = FakeJournal {
        follow_lines: vec![
            entry("c1", json!("0.00.001.000 D debug only")),
            entry("c2", json!("0.00.002.000 I kept")),
        ],
        ..Default::default()
    };
    let req =
        json!({"Follow": {"log": {"instance": "a1b2c3d4"}, "principal": "alice", "after": null}});
    let st = run(&req, &j, &FakeMembers::always(), clock());
    // The opening heartbeat (LV5c) is not a line frame.
    let f: Vec<_> = st
        .frames()
        .into_iter()
        .filter(|fr| fr.get("heartbeat").is_none())
        .collect();
    assert_eq!(f.len(), 1, "a debug-only entry must emit no frame: {f:?}");
    for fr in &f {
        assert!(fr["lines"].is_array(), "{fr:?}");
        assert!(fr["cursor"].is_string(), "{fr:?}");
        assert!(fr.get("error").is_none(), "{fr:?}");
    }
    let all: Vec<String> = f.iter().flat_map(texts).collect();
    assert_eq!(all, ["0.00.002.000 I kept"]);
}

// ---- LV2d: no frame over MAX_FRAME

/// The byte length of every frame body the observer wrote, read off the
/// length prefixes (u32 little-endian), never through `read_frame`, which
/// refuses an over-long one.
fn frame_sizes(st: &Duplex) -> Vec<usize> {
    let mut sizes = Vec::new();
    let mut at = 0usize;
    while at + 4 <= st.output.len() {
        let n = u32::from_le_bytes(st.output[at..at + 4].try_into().unwrap()) as usize;
        sizes.push(n);
        at += 4 + n;
    }
    sizes
}

#[test]
fn lv2d_a_follow_frame_of_wide_characters_is_at_most_max_frame() {
    let max = pai_core::client::pipe::MAX_FRAME as usize;
    let line = "\u{4f60}".repeat(2048);
    let message: Vec<String> = (0..200).map(|_| line.clone()).collect();
    let j = FakeJournal {
        follow_lines: vec![entry("c1", json!(message.join("\n")))],
        ..Default::default()
    };
    let req = json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}});
    let st = run(&req, &j, &FakeMembers::always(), clock());
    let sizes = frame_sizes(&st);
    assert!(!sizes.is_empty());
    assert!(sizes.iter().all(|&n| n <= max), "{sizes:?}");
    // Nothing is lost: every line still arrives, in order.
    let f = st.frames();
    assert_eq!(f.iter().flat_map(texts).count(), 200);
}

#[test]
fn lv2d_a_tail_of_escaped_characters_is_at_most_max_frame() {
    let max = pai_core::client::pipe::MAX_FRAME as usize;
    for ch in ["\"", "\\"] {
        // 512 KiB of text in lines of 2048 (the line cap), every character
        // escaped on the wire: the frame is over 1 MiB unless the tail is cut.
        let message: Vec<String> = (0..256).map(|_| ch.repeat(2048)).collect();
        let j = FakeJournal {
            tail_out: entry("c1", json!(message.join("\n"))).into_bytes(),
            ..Default::default()
        };
        let st = run(
            &tail_req(json!("gateway"), 500),
            &j,
            &FakeMembers::always(),
            clock(),
        );
        // 256 lines of 2 048 escaped characters is over 1 MiB on the wire:
        // the answer is several frames, each within the cap, no line lost
        // (LV2f: the cap is 5 MiB of text), only the last `done`.
        let sizes = frame_sizes(&st);
        assert!(sizes.len() >= 2, "{ch}: {sizes:?}");
        assert!(sizes.iter().all(|&n| n <= max), "{ch}: {sizes:?}");
        let f = st.frames();
        assert_eq!(f.iter().flat_map(texts).count(), 256, "{ch}");
        assert_eq!(f.last().unwrap()["cursor"], "c1", "{ch}");
        assert_eq!(f.last().unwrap()["done"], true, "{ch}");
    }
}

#[cfg(unix)]
#[path = "m2_tests.rs"]
mod m2;

#[cfg(unix)]
#[path = "m3_tests.rs"]
mod m3;

#[cfg(any(target_os = "linux", windows))]
#[path = "m4_tests.rs"]
mod m4;

#[cfg(unix)]
#[path = "lv2f_tests.rs"]
mod lv2f;

#[test]
fn hyg_3_tail_of_an_id_in_the_redirected_strata_record_reads_strata_unit() {
    pai_core::isolated::isolated(
        "observer::tests::hyg_3_tail_of_an_id_in_the_redirected_strata_record_reads_strata_unit",
        hyg_3_tail_of_an_id_in_the_redirected_strata_record_reads_strata_unit_phase,
    );
}

/// HYG.3: the observer's unit comes from the redirected Strata record, not the real `/etc/strata`
/// (which does not hold this id): a Strata id's tail asks `strata@<id>.service`.
fn hyg_3_tail_of_an_id_in_the_redirected_strata_record_reads_strata_unit_phase() {
    let root = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(root.path());
    let dir = crate::paths::engine_config_dir_of(pai_core::engine::Engine::Strata);
    std::fs::create_dir_all(&dir).expect("Strata folder");
    std::fs::write(
        dir.join("instances.ini"),
        "[5e5e5e5e]\nPort = 23621\nEngine = strata\n",
    )
    .expect("Strata record");
    assert_eq!(
        tail_argv(&Log::Instance("5e5e5e5e".into()), 10),
        Ok(argv("strata@5e5e5e5e.service", &["-n", "10"])),
        "HYG.3: the Strata unit, from the redirected record"
    );
    // OW6: so does the log's file on Windows.
    #[cfg(windows)]
    {
        let file = runtime_windows::log_path(&Log::Instance("5e5e5e5e".into())).expect("a path");
        assert!(file.ends_with("strata@5e5e5e5e.log"), "{file:?}");
    }
}
