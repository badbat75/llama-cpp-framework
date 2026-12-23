//! SH11e (`ARCHITECTURE.md` (11)(e); brief 138 section 5): the live 5 minutes,
//! made by the observer from the journals when asked, over `serve_connection`.
//! The fake `journalctl` of the live read is its own (`live-entries`,
//! `live-argv`) and honours `--since=@` and `-n`; the store is filled through
//! SH3's minute read. Both clocks are given; the lines are invented, in the
//! engines' shapes.

use super::runtime::ChildJournal;
use super::sh3_tests::{msg, reading, sampler, Node, A, B, NOW, T};
use super::speeds::{JournalReader, Live};
use super::*;
use pai_core::client::pipe::{read_frame, write_frame};
use serde_json::{json, Value};
use std::io::{Cursor, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const BFF: u32 = 997;
/// The first place of the window at `NOW`.
const S: u64 = NOW - 295;
const I1: &str = "11111111";
const I3: &str = "33333333";
const U1: &str = "llama.cpp@11111111.service";
const U3: &str = "llama.cpp@33333333.service";
const US: &str = "strata@22222222.service";
const R1: &str = "0123456789abcdef0123456789abcdef";
const R2: &str = "fedcba9876543210fedcba9876543210";
const R3: &str = "00000000000000000000000000000003";

const FAKE: &str = r#"dir=$1; shift
printf '%s\n' "$*" >> "$dir/live-argv"
since=0; n=1000000; prev=
for a in "$@"; do
  case "$a" in --since=@*) since=${a#--since=@};; --lines=*) n=${a#--lines=};; -n[0-9]*) n=${a#-n};; esac
  case "$prev" in -n|--lines) n=$a;; esac
  prev=$a
done
awk -v since="$since" 'match($0, /"__REALTIME_TIMESTAMP":"[0-9]+"/) {
  if (substr($0, RSTART + 24, RLENGTH - 25) / 1000000 >= since) print }' "$dir/live-entries" | tail -n "$n"
if [ -f "$dir/hang" ]; then exec sleep 120; fi
if [ -f "$dir/fail" ]; then exit 1; fi
"#;

fn said(unit: &str, run: &str, at: u64, message: &str) -> String {
    json!({"__CURSOR": "", "__REALTIME_TIMESTAMP": (at * 1_000_000).to_string(),
        "_SYSTEMD_UNIT": unit, "_SYSTEMD_INVOCATION_ID": run, "MESSAGE": message})
    .to_string()
}

fn numbered(lines: &[String]) -> String {
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let mut v: Value = serde_json::from_str(l).unwrap();
            v["__CURSOR"] = json!(format!("s=1;i={i}"));
            v.to_string() + "\n"
        })
        .collect()
}

fn model(config: &str, name: &str, usage: &str) -> Value {
    json!({"config": config, "settings": "df4f53c2", "name": name, "use": usage})
}

fn launch(models: &[Value]) -> String {
    json!({"event": "launch", "version": "1:1.2.0+b1", "models": models}).to_string()
}

fn spawn(name: &str, port: u16) -> String {
    format!("0.03.235.402 I srv          load: spawning server instance with name={name} on port {port}")
}

fn slot(port: u16, task: u64, what: &str) -> String {
    format!("[{port}] 0.44.046.443 I slot print_timing: id  0 | task {task} | {what}")
}

fn progress(port: u16, task: u64, tokens: u64, secs: u64) -> String {
    let what = format!(
        "prompt processing, n_tokens = {tokens:>6}, progress = 0.50, t = {secs:>6}.00 s / {:.2} tokens per second",
        tokens as f64 / secs as f64
    );
    slot(port, task, &what)
}

fn writing(port: u16, task: u64, tokens: u64, rate: u64) -> String {
    let what = format!("n_gen = {tokens:>6}, tg = {rate:>6}.00 t/s, tg_3s = {rate:>6}.00 t/s");
    slot(port, task, &what)
}

/// The three lines that end an answer: read `read` tokens in `read_ms`, wrote
/// `written` in `written_ms`.
fn ending(port: u16, task: u64, read: (u64, u64), written: (u64, u64)) -> [String; 3] {
    let timing = |what: &str, (ms, tokens): (u64, u64)| {
        slot(
            port,
            task,
            &format!("{what} = {ms:>10}.00 ms / {tokens:>5} tokens (    3.33 ms per token)"),
        )
    };
    let held = read.1 + written.1 - 1;
    [
        timing("prompt eval time", read),
        timing("       eval time", written),
        slot(
            port,
            task,
            &format!("stop processing: n_tokens = {held}, truncated = 0"),
        ),
    ]
}

/// Each message of `unit`'s run at the second `at`.
fn at(unit: &str, run: &str, at: u64, messages: &[String]) -> Vec<String> {
    messages.iter().map(|m| said(unit, run, at, m)).collect()
}

/// A run of llama.cpp with one child, `name` on port 40001, launched at `t`.
fn started(unit: &str, run: &str, t: u64, config: &str, name: &str) -> Vec<String> {
    at(
        unit,
        run,
        t,
        &[launch(&[model(config, name, "text")]), spawn(name, 40001)],
    )
}

/// The usual answer (read 900 in 3 s, wrote 101 in 10 s), ended at `T + 12`.
fn answered(unit: &str, run: &str) -> Vec<String> {
    at(
        unit,
        run,
        T + 12,
        &ending(40001, 5, (3000, 900), (10_000, 101)),
    )
}

struct Mono(AtomicU64);

impl Clock for Mono {
    fn now_secs(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct LiveJournal(Arc<Live>);

impl Journal for LiveJournal {
    fn tail(&self, _: &[String]) -> io::Result<Vec<u8>> {
        panic!("no log tail")
    }
    fn follow(&self, _: &[String]) -> io::Result<Box<dyn BufRead + Send>> {
        panic!("no follow")
    }
    fn live(&self) -> Option<&super::speeds::Live> {
        Some(&self.0)
    }
}

struct Pai(bool);

impl Members for Pai {
    fn is_member(&self, _: &str) -> bool {
        self.0
    }
}

struct Duplex {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl Read for Duplex {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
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

/// The one frame answering a `Speeds` request of `5m` with `extra` in it.
fn ask(live: &Arc<Live>, store: &std::path::Path, mono: u64, member: bool, extra: Value) -> Value {
    let mut args = json!({"principal": "alice", "range": "5m"});
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    let wall = sampler();
    wall.step(SystemTime::UNIX_EPOCH + Duration::from_secs(NOW));
    let mut bytes = Vec::new();
    write_frame(&mut bytes, json!({ "Speeds": args }).to_string().as_bytes()).unwrap();
    let mut stream = Duplex {
        input: Cursor::new(bytes),
        output: Vec::new(),
    };
    let journal = LiveJournal(Arc::clone(live));
    let deps = Deps {
        journal: &journal,
        members: &Pai(member),
        clock: &Mono(AtomicU64::new(mono)),
        sampler: &wall,
        store,
    };
    let _ = serve_connection(&mut stream, BFF, BFF, &deps);
    let mut out = Cursor::new(stream.output);
    let body = read_frame(&mut out).unwrap().expect("a frame");
    assert!(read_frame(&mut out).unwrap().is_none(), "one frame");
    serde_json::from_slice(&body).unwrap()
}

struct Lab {
    node: Node,
    live: Arc<Live>,
}

impl Lab {
    /// Over a live read bounded to `max_entries` and `kill_after`.
    fn bounded(max_entries: usize, kill_after: Duration) -> Lab {
        let node = Node::new();
        let dir = node.tmp.path();
        std::fs::write(dir.join("live.sh"), FAKE).unwrap();
        std::fs::write(dir.join("live-entries"), "").unwrap();
        let prefix = [dir.join("live.sh"), dir.into()];
        let reader = JournalReader {
            program: "/bin/sh".into(),
            prefix: prefix.iter().map(|p| p.to_str().unwrap().into()).collect(),
            max_entries,
            kill_after,
            line_max: 64 * 1024,
        };
        Lab {
            node,
            live: Arc::new(Live::new(reader)),
        }
    }

    fn new() -> Lab {
        Lab::bounded(50_000, Duration::from_secs(5))
    }

    fn journal(&self, lines: &[String]) {
        std::fs::write(self.node.tmp.path().join("live-entries"), numbered(lines)).unwrap();
    }

    /// The minute read has these in the store.
    fn stored(&mut self, lines: &[String]) {
        let numbered = numbered(lines);
        let lines: Vec<String> = numbered.lines().map(str::to_string).collect();
        self.node.journal(&lines);
        self.node.minute();
    }

    fn flag(&self, name: &str) {
        std::fs::write(self.node.tmp.path().join(name), "").unwrap();
    }

    fn children(&self) -> Vec<String> {
        std::fs::read_to_string(self.node.tmp.path().join("live-argv"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn ask_at(&self, mono: u64, extra: Value) -> Value {
        ask(&self.live, &self.node.store, mono, true, extra)
    }

    /// A good answer of its own, past the cache of the one before.
    fn answer(&self, extra: Value) -> Value {
        static MONO: AtomicU64 = AtomicU64::new(100);
        let frame = self.ask_at(MONO.fetch_add(100, Ordering::SeqCst), extra);
        assert_eq!(frame["done"], true, "{frame}");
        assert!(frame["configurations"].is_array(), "{frame}");
        frame
    }

    fn all(&self) -> Value {
        self.answer(json!({}))
    }
}

fn entry<'a>(frame: &'a Value, config: &str) -> &'a Value {
    let all = frame["configurations"].as_array().expect("configurations");
    all.iter()
        .find(|c| c["config"] == config)
        .unwrap_or_else(|| panic!("no {config} in {frame}"))
}

fn configs(frame: &Value) -> Vec<String> {
    let all = frame["configurations"].as_array().expect("configurations");
    let mut ids: Vec<String> = all
        .iter()
        .map(|c| c["config"].as_str().unwrap().into())
        .collect();
    ids.sort();
    ids
}

/// The rates of the places of `chart` that are not `null`, by their index.
fn rates(frame: &Value, config: &str, chart: &str) -> Vec<(u64, f64)> {
    let places = entry(frame, config)[chart].as_array().expect(chart);
    assert_eq!(places.len(), 60, "{chart}");
    (0..)
        .zip(places)
        .filter(|(_, p)| !p.is_null())
        .map(|(i, p): (u64, _)| {
            assert_eq!(p["t"], S + 5 * i, "{p}");
            assert!(p["context"].is_null(), "{p}");
            (i, p["rate"].as_f64().expect("a rate"))
        })
        .collect()
}

#[track_caller]
fn near(got: &[(u64, f64)], want: &[(u64, f64)], slack: f64) {
    let places: Vec<u64> = got.iter().map(|p| p.0).collect();
    let expected: Vec<u64> = want.iter().map(|p| p.0).collect();
    assert_eq!(places, expected, "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g.1 - w.1).abs() <= slack, "{got:?} is not {want:?}");
    }
}

/// The place of the second `t`.
fn place(t: u64) -> u64 {
    (t - S) / 5
}

const USUAL_PROMPT: [(u64, f64); 2] = [(46, 300.0), (47, 300.0)];
const USUAL_GENERATION: [(u64, f64); 3] = [(47, 10.0), (48, 10.0), (49, 10.0)];

#[test]
fn sh11e_a_short_answer_fills_the_steps_it_took_in_the_shape_of_the_route() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    lines.extend(answered(U1, R1));
    lab.journal(&lines);
    let frame = lab.all();
    near(&rates(&frame, A, "prefill"), &USUAL_PROMPT, 0.01);
    near(&rates(&frame, A, "generation"), &USUAL_GENERATION, 0.01);
    let mut rest = frame.clone();
    let one = rest["configurations"][0].as_object_mut().unwrap();
    one.remove("prefill");
    one.remove("generation");
    assert_eq!(
        rest,
        json!({"range": "5m", "step": 5, "start": S, "unread": [], "done": true,
            "configurations": [{"config": A, "name": "alpha", "engine": "llama.cpp",
                "instances": [I1], "current": [I1], "use": "text",
                "untimed": 0, "average": null, "marks": []}]})
    );
}

/// One `--since` of the last 6 minutes of the two programs' journals.
#[test]
fn sh11e_the_read_asks_the_last_six_minutes() {
    let lab = Lab::new();
    lab.all();
    let children = lab.children();
    assert_eq!(children.len(), 1, "{children:?}");
    let argv: Vec<&str> = children[0].split(' ').collect();
    for want in [
        "SYSLOG_IDENTIFIER=pai-manager",
        "SYSLOG_IDENTIFIER=pai-gateway",
        "--all",
        "--output-fields=MESSAGE,_SYSTEMD_UNIT,_SYSTEMD_INVOCATION_ID",
        &format!("--since=@{}", NOW - 360),
    ] {
        assert!(argv.contains(&want), "no {want} in {argv:?}");
    }
}

#[test]
fn sh11e_a_prompt_read_in_five_lines_gives_its_own_speed_in_each_step() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    let read = [(500, 5), (1500, 10), (3000, 15), (5000, 20), (7500, 25)];
    for (tokens, secs) in read {
        let line = progress(40001, 5, tokens, secs);
        lines.push(said(U1, R1, T - 30 + secs, &line));
    }
    // The ending gives what remains: 500 tokens in 2 s, just before the
    // writing began, at T + 4.
    let end = ending(40001, 5, (27_000, 8000), (10_000, 101));
    lines.extend(at(U1, R1, T + 14, &end));
    lab.journal(&lines);
    let frame = lab.all();
    let first = place(T - 30);
    let mut own: Vec<(u64, f64)> = (0..5)
        .map(|i| (first + i, 100.0 * (i + 1) as f64))
        .collect();
    own.push((place(T + 2), 250.0));
    near(&rates(&frame, A, "prefill"), &own, 0.5);
    let writing = [(47, 10.0), (48, 10.0), (49, 10.0)];
    near(&rates(&frame, A, "generation"), &writing, 0.01);
}

/// 120 tokens in its first 3 s, then nothing said until the ending: the 240
/// left and their 7 s lie just before it.
#[test]
fn sh11e_what_an_ending_adds_to_the_writing_lies_just_before_it() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    lines.push(said(U1, R1, T, &writing(40001, 5, 120, 40)));
    let end = ending(40001, 5, (1000, 100), (10_000, 361));
    lines.extend(at(U1, R1, T + 20, &end));
    lab.journal(&lines);
    let got = rates(&lab.all(), A, "generation");
    let left = 240.0 / 7.0;
    near(&got, &[(46, 40.0), (49, left), (50, left)], 0.5);
}

#[test]
fn sh11e_a_long_answer_shows_while_it_runs() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    for (i, later) in [(1, 0), (2, 3), (3, 6)] {
        lines.push(said(U1, R1, T + later, &writing(40001, 5, 120 * i, 40)));
    }
    lab.journal(&lines);
    let frame = lab.all();
    near(
        &rates(&frame, A, "generation"),
        &[(46, 40.0), (47, 40.0), (48, 40.0)],
        1.0,
    );
    near(&rates(&frame, A, "prefill"), &[], 0.0);
}

#[test]
fn sh11e_two_requests_side_by_side_at_40_give_40() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    for (i, later) in [(1, 0), (2, 3)] {
        for task in [5, 6] {
            lines.push(said(U1, R1, T + later, &writing(40001, task, 120 * i, 40)));
        }
    }
    for task in [5, 6] {
        let end = ending(40001, task, (1000, 100), (9000, 361));
        lines.extend(at(U1, R1, T + 6, &end));
    }
    lab.journal(&lines);
    let got = rates(&lab.all(), A, "generation");
    near(&got, &[(46, 40.0), (47, 40.0), (48, 40.0)], 1.0);
}

/// Its first line says 100 s of work, which began before the window.
#[test]
fn sh11e_a_request_begun_before_the_window_starts_from_its_first_line() {
    let mut lab = Lab::new();
    let mut lines = started(U1, R1, T - 1000, A, "alpha");
    for (later, i) in [(0, 0), (5, 1)] {
        lines.push(said(
            U1,
            R1,
            S + 5 + later,
            &progress(40001, 5, 50_000 + 1000 * i, 100 + later),
        ));
        lines.push(said(
            U1,
            R1,
            S + 5 + later,
            &writing(40001, 6, 4000 + 200 * i, 40),
        ));
    }
    // The launch is older than what the live read asks for: the store has it.
    lab.stored(&lines[..2]);
    lab.journal(&lines);
    let frame = lab.all();
    near(&rates(&frame, A, "prefill"), &[(1, 200.0)], 0.5);
    near(&rates(&frame, A, "generation"), &[(1, 40.0)], 1.0);
}

#[test]
fn sh11e_stratas_progress_lines_give_points_while_it_runs() {
    let lab = Lab::new();
    let strata = |event: Value| format!("[strata] speeds {event}");
    let mut lines = vec![
        said(US, R1, T - 100, &launch(&[model(A, "alpha", "text")])),
        said(US, R1, T - 100, &strata(json!({"event": "start"}))),
    ];
    let mut progress = |id: &str, t: u64, read: Value, generated: u64| {
        let line = json!({"event": "progress", "id": id, "prompt_read": read,
            "generated": generated});
        lines.push(said(US, R1, t, &strata(line)));
    };
    // The first value only sets the base.
    progress("r1", T - 11, Value::Null, 0);
    progress("r1", T - 10, json!(100), 0);
    progress("r1", T - 9, json!(600), 0);
    progress("r1", T - 8, json!(1100), 0);
    progress("r1", T, json!(1100), 0);
    progress("r1", T + 1, json!(1100), 40);
    progress("r1", T + 2, json!(1100), 80);
    // One lower than before only sets the base.
    progress("r2", T + 20, json!(5000), 0);
    progress("r2", T + 21, json!(300), 0);
    progress("r2", T + 22, json!(1300), 0);
    lab.journal(&lines);
    let frame = lab.all();
    near(
        &rates(&frame, A, "prefill"),
        &[(place(T - 10), 500.0), (place(T + 20), 1000.0)],
        0.5,
    );
    near(&rates(&frame, A, "generation"), &[(place(T), 40.0)], 0.5);
    assert_eq!(entry(&frame, A)["current"], json!(["22222222"]), "{frame}");
    assert_eq!(entry(&frame, A)["engine"], "strata");
}

/// 500 in 1 s, then still for 5 s and up by 2000: 400 t/s, not 2000.
#[test]
fn sh11e_stratas_prompt_that_stood_still_is_not_made_faster() {
    let lab = Lab::new();
    let strata = |event: Value| format!("[strata] speeds {event}");
    let mut lines = vec![
        said(US, R1, T - 100, &launch(&[model(A, "alpha", "text")])),
        said(US, R1, T - 100, &strata(json!({"event": "start"}))),
    ];
    let reads = [
        (29, 100),
        (30, 600),
        (31, 600),
        (33, 600),
        (34, 600),
        (35, 2600),
    ];
    for (later, read) in reads {
        let line = json!({"event": "progress", "id": "r1", "prompt_read": read,
            "generated": 0});
        lines.push(said(US, R1, T + later, &strata(line)));
    }
    lab.journal(&lines);
    near(
        &rates(&lab.all(), A, "prefill"),
        &[(place(T + 29), 500.0), (place(T + 30), 400.0)],
        0.5,
    );
}

#[test]
fn sh11e_lines_of_nonsense_give_no_point() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    for (i, what) in [
        "n_gen =    200, tg =   0.00 t/s, tg_3s =   0.00 t/s",
        "n_gen =    abc, tg =  40.00 t/s",
        "n_gen =    200, tg =    nan t/s",
        "n_gen = 99999999999999999999999, tg = 40.00 t/s",
        "prompt processing, n_tokens =   -500, progress = 0.50, t =   5.00 s / 0 tokens per second",
        "prompt processing, n_tokens =    500, progress = 0.50, t =   0.00 s / inf tokens per second",
        "prompt processing, n_tokens =    500, progress = 0.50, t =  -5.00 s / 0 tokens per second",
        "prompt processing",
    ]
    .iter()
    .enumerate()
    {
        lines.push(said(U1, R1, T - 60, &slot(40001, 100 + i as u64, what)));
    }
    lines.extend(answered(U1, R1));
    lab.journal(&lines);
    let frame = lab.all();
    near(&rates(&frame, A, "prefill"), &USUAL_PROMPT, 0.01);
    near(&rates(&frame, A, "generation"), &USUAL_GENERATION, 0.01);
}

/// 100 tokens in 1 s on one instance and 100 in 4 s on the other are 40 t/s.
#[test]
fn sh11e_one_configuration_on_two_instances_is_one_series() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    lines.extend(started(U3, R3, T - 100, A, "alpha"));
    lines.extend(at(
        U1,
        R1,
        T + 15,
        &ending(40001, 5, (1000, 100), (1000, 1)),
    ));
    lines.extend(at(
        U3,
        R3,
        T + 15,
        &ending(40001, 5, (4000, 100), (1000, 1)),
    ));
    lab.journal(&lines);
    let frame = lab.all();
    near(&rates(&frame, A, "prefill"), &[(49, 40.0)], 0.01);
    assert_eq!(entry(&frame, A)["instances"], json!([I1, I3]));
    assert_eq!(entry(&frame, A)["current"], json!([I1, I3]));
    let one = lab.answer(json!({ "instance": I3 }));
    near(&rates(&one, A, "prefill"), &[(49, 25.0)], 0.01);
    assert_eq!(entry(&one, A)["instances"], json!([I1, I3]));
    assert_eq!(entry(&one, A)["current"], json!([I1, I3]));
}

#[test]
fn sh11e_a_launched_configuration_with_no_point_is_there_with_its_current_and_use() {
    let mut lab = Lab::new();
    lab.stored(&at(
        U1,
        R1,
        T - 3000,
        &[launch(&[
            model(A, "alpha", "text"),
            model(B, "beta", "embedding"),
        ])],
    ));
    let frame = lab.all();
    assert_eq!(configs(&frame), [A, B], "{frame}");
    for (config, name, usage) in [(A, "alpha", "text"), (B, "beta", "embedding")] {
        let one = entry(&frame, config);
        assert_eq!(one["name"], name);
        assert_eq!(one["engine"], "llama.cpp");
        assert_eq!(one["instances"], json!([I1]));
        assert_eq!(one["current"], json!([I1]));
        assert_eq!(one["use"], usage);
        assert_eq!(one["prefill"], json!(vec![Value::Null; 60]));
        assert_eq!(one["generation"], json!(vec![Value::Null; 60]));
    }
}

#[test]
fn sh11e_a_launch_the_store_does_not_have_yet_is_there() {
    let lab = Lab::new();
    lab.journal(&started(U1, R1, T + 50, A, "alpha"));
    let frame = lab.all();
    assert_eq!(configs(&frame), [A], "{frame}");
    assert_eq!(entry(&frame, A)["current"], json!([I1]));
}

/// A configuration only an earlier run of the instance named has no row.
#[test]
fn sh11e_only_the_newest_run_of_an_instance_names_the_silent_ones() {
    let mut lab = Lab::new();
    let mut lines = started(U1, R1, T - 200, B, "beta");
    lines.extend(started(U1, R2, T - 100, A, "alpha"));
    lab.stored(&lines);
    let frame = lab.all();
    assert_eq!(configs(&frame), [A], "{frame}");
}

#[test]
fn sh11e_use_is_the_newest_runs_that_names_it_and_null_when_not_said() {
    let lab = Lab::new();
    let mut unsaid = model(B, "beta", "text");
    unsaid.as_object_mut().unwrap().remove("use");
    let mut lines = vec![said(
        U1,
        R1,
        T - 200,
        &launch(&[model(A, "alpha", "embedding"), unsaid]),
    )];
    lines.push(said(
        U3,
        R3,
        T - 100,
        &launch(&[model(A, "alpha", "rerank")]),
    ));
    lab.journal(&lines);
    let frame = lab.all();
    assert_eq!(entry(&frame, A)["use"], "rerank", "{frame}");
    assert_eq!(entry(&frame, B)["use"], Value::Null, "{frame}");
    assert_eq!(entry(&frame, B).get("use"), Some(&Value::Null));
}

/// A run on the gateway's lines shows its answers, and is in no `current`.
#[test]
fn sh11e_a_run_on_the_gateways_lines_is_in_no_current() {
    let lab = Lab::new();
    let mut strata = msg();
    strata["backend"] = json!("strata-22222222");
    strata["config"] = json!(B);
    let gateway = |m: &Value| said("private-ai-gateway.service", "9999", T + 12, &m.to_string());
    // Named by its launch, with no `speeds` start line; and one with no launch.
    lab.journal(&[
        said(US, R1, T - 100, &launch(&[model(B, "beta", "text")])),
        gateway(&msg()),
        gateway(&strata),
    ]);
    let frame = lab.all();
    for config in [A, B] {
        near(&rates(&frame, config, "prefill"), &USUAL_PROMPT, 0.01);
        near(
            &rates(&frame, config, "generation"),
            &USUAL_GENERATION,
            0.01,
        );
        assert_eq!(entry(&frame, config)["current"], json!([]), "{frame}");
    }
    assert_eq!(entry(&frame, A)["use"], Value::Null);
}

#[test]
fn sh11e_the_gateways_line_of_a_speaking_run_adds_nothing() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    lines.extend(answered(U1, R1));
    let mut other = msg();
    other["prompt_n"] = json!(30_000);
    lines.push(said(
        "private-ai-gateway.service",
        "9999",
        T + 12,
        &other.to_string(),
    ));
    lab.journal(&lines);
    near(&rates(&lab.all(), A, "prefill"), &USUAL_PROMPT, 0.01);
}

#[test]
fn sh11e_one_instance_has_its_own_points_and_current_only() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    lines.extend(at(
        U3,
        R3,
        T - 100,
        &[
            launch(&[model(A, "alpha", "text"), model(B, "beta", "text")]),
            spawn("alpha", 40001),
        ],
    ));
    lines.extend(answered(U3, R3));
    lab.journal(&lines);
    let frame = lab.answer(json!({ "instance": I1 }));
    assert_eq!(configs(&frame), [A], "{frame}");
    near(&rates(&frame, A, "prefill"), &[], 0.0);
    near(&rates(&frame, A, "generation"), &[], 0.0);
    assert_eq!(entry(&frame, A)["instances"], json!([I1, I3]));
    assert_eq!(entry(&frame, A)["current"], json!([I1, I3]));
    let other = lab.answer(json!({ "instance": I3 }));
    assert_eq!(configs(&other), [A, B], "{other}");
    let nobody = lab.answer(json!({"instance": "deadbeef"}));
    assert_eq!(nobody["configurations"], json!([]));
    let one = lab.answer(json!({ "config": B }));
    assert_eq!(configs(&one), [B], "{one}");
    let unknown = lab.answer(json!({"config": "deadbeef"}));
    assert_eq!(unknown["configurations"], json!([]));
}

#[test]
fn sh11e_readers_within_4_seconds_share_one_child() {
    let lab = Lab::new();
    lab.journal(&started(U1, R1, T - 100, A, "alpha"));
    for i in 0..10 {
        let extra = [json!({}), json!({ "config": A }), json!({ "instance": I1 })];
        let frame = lab.ask_at(1000 + i % 4, extra[i as usize % 3].clone());
        assert_eq!(configs(&frame), [A], "{frame}");
    }
    assert_eq!(lab.children().len(), 1, "{:?}", lab.children());
    lab.ask_at(1005, json!({}));
    assert_eq!(lab.children().len(), 2, "read again after 4 s");
}

#[test]
fn sh11e_readers_at_once_start_one_child() {
    let lab = Lab::new();
    lab.journal(&started(U1, R1, T - 100, A, "alpha"));
    std::thread::scope(|scope| {
        let all: Vec<_> = (0..10)
            .map(|_| {
                let (live, store) = (&lab.live, &lab.node.store);
                scope.spawn(move || ask(live, store, 50, true, json!({})))
            })
            .collect();
        for one in all {
            assert_eq!(configs(&one.join().unwrap()), [A]);
        }
    });
    assert_eq!(lab.children().len(), 1, "{:?}", lab.children());
}

#[test]
fn sh11e_the_live_read_is_bounded_to_2_s_and_the_newest_50000_lines() {
    let reader = JournalReader::live();
    assert_eq!(reader.program, std::path::PathBuf::from("journalctl"));
    assert!(reader.prefix.is_empty());
    assert_eq!(reader.kill_after, Duration::from_secs(2));
    assert_eq!(reader.max_entries, 50_000);
    assert_eq!(reader.line_max, 64 * 1024);
}

#[test]
fn sh11e_past_the_line_bound_the_newest_lines_count() {
    let mut lab = Lab::bounded(3, Duration::from_secs(5));
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    lab.stored(&lines);
    lines.extend(at(
        U1,
        R1,
        T - 50,
        &ending(40001, 4, (3000, 900), (10_000, 101)),
    ));
    lines.extend(answered(U1, R1));
    lab.journal(&lines);
    let frame = lab.all();
    near(&rates(&frame, A, "prefill"), &USUAL_PROMPT, 0.01);
}

/// Two asks within 4 s: the same refusal, with nothing of what was read.
#[track_caller]
fn refused_twice(lab: &Lab, mono: u64) {
    for at in [mono, mono + 3] {
        let frame = lab.ask_at(at, json!({}));
        assert_eq!(frame["error"], "journal-unavailable", "{frame}");
        assert_eq!(frame.get("configurations"), None, "{frame}");
    }
}

/// The lines come oldest first, so a stopped read lacks the newest.
#[test]
fn sh11e_a_child_that_hangs_is_ended_and_the_read_refused() {
    let lab = Lab::bounded(50_000, Duration::from_millis(500));
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    lines.extend(answered(U1, R1));
    lab.journal(&lines);
    lab.flag("hang");
    let asked = Instant::now();
    refused_twice(&lab, 10);
    assert!(
        asked.elapsed() < Duration::from_secs(20),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(lab.children().len(), 1, "{:?}", lab.children());
}

#[test]
fn sh11e_a_journal_that_cannot_be_read_is_refused_not_idle() {
    let mut lab = Lab::new();
    lab.stored(&started(U1, R1, T - 100, A, "alpha"));
    lab.flag("fail");
    refused_twice(&lab, 10);
    assert_eq!(lab.children().len(), 1, "{:?}", lab.children());
    lab.ask_at(15, json!({}));
    assert_eq!(lab.children().len(), 2, "tried again after 4 s");
    let mut reader = JournalReader::live();
    reader.program = lab.node.tmp.path().join("no-such-journalctl");
    lab.live = Arc::new(Live::new(reader));
    refused_twice(&lab, 30);
}

#[test]
fn sh11e_an_empty_node_answers_an_empty_list() {
    let frame = Lab::new().all();
    assert_eq!(frame["configurations"], json!([]));
    assert_eq!(frame["unread"], json!([]));
}

#[test]
fn sh11e_the_live_read_writes_nothing() {
    let mut lab = Lab::new();
    let lines = started(U1, R1, T - 100, A, "alpha");
    lab.stored(&lines);
    let held = |lab: &Lab| {
        lab.node.query(
            "SELECT (SELECT COUNT(*) FROM speeds), (SELECT group_concat(state) FROM speed_runs)",
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
    };
    let before = held(&lab);
    let mut all = lines;
    all.extend(answered(U1, R1));
    lab.journal(&all);
    let frame = lab.all();
    near(&rates(&frame, A, "prefill"), &USUAL_PROMPT, 0.01);
    assert_eq!(held(&lab), before);
}

#[test]
fn sh11e_a_refused_reader_starts_no_child() {
    let lab = Lab::new();
    let refused = ask(&lab.live, &lab.node.store, 1, false, json!({}));
    assert_eq!(refused["error"], "not-authorized", "{refused}");
    for bad in [json!({"config": "swift"}), json!({"instance": "../x"})] {
        let refused = lab.ask_at(1, bad);
        assert_eq!(refused["error"], "metrics-bad-request", "{refused}");
    }
    assert_eq!(lab.children(), Vec::<String>::new());
}

/// The role's own journal makes the live answer.
#[test]
fn sh11e_the_roles_journal_makes_the_live_speeds() {
    let journal = ChildJournal {
        program: "journalctl".into(),
        prefix: Vec::new(),
        tail_kill: Duration::from_secs(5),
        line_max: 64 * 1024,
    };
    assert!(Journal::live(&journal).is_some());
}

/// No request has 1e12 s of reading or writes at a millionth of a token a
/// second: such a line is no engine's, lays nothing and moves no base.
#[test]
fn sh11e_a_progress_line_with_impossible_seconds_lays_nothing() {
    let lab = Lab::new();
    let mut lines = started(U1, R1, T - 100, A, "alpha");
    lines.push(said(U1, R1, T - 20, &progress(40001, 6, 500, 5)));
    lines.push(said(
        U1,
        R1,
        T - 17,
        &progress(40001, 6, 1000, 1_000_000_000_000),
    ));
    lines.push(said(U1, R1, T, &writing(40001, 5, 120, 40)));
    let tiny = "n_gen =    200, tg = 0.000001 t/s, tg_3s =   0.00 t/s";
    lines.push(said(U1, R1, T + 3, &slot(40001, 5, tiny)));
    lines.push(said(U1, R1, T + 6, &writing(40001, 5, 360, 40)));
    lab.journal(&lines);
    let frame = lab.all();
    near(&rates(&frame, A, "prefill"), &[(place(T - 25), 100.0)], 0.5);
    near(
        &rates(&frame, A, "generation"),
        &[(46, 40.0), (47, 40.0), (48, 40.0)],
        0.5,
    );
}

/// The flag is what the store holds, as `1h` tells it: an answer of the
/// instance's other model in the last minutes does not hide it at `5m`.
#[test]
fn sh11e_unread_is_told_at_5m_as_at_1h() {
    let module = module_path!().split_once("::").unwrap().1;
    let name = format!("{module}::sh11e_unread_is_told_at_5m_as_at_1h");
    pai_core::isolated::isolated(&name, || {
        let root = tempfile::tempdir().unwrap();
        pai_core::paths::redirect_for_tests(root.path());
        let config = pai_core::paths::engine_config_dir_of(pai_core::engine::Engine::LlamaCpp);
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("instances.ini"), format!("[{I1}]\n")).unwrap();
        let mut lab = Lab::new();
        let launched = [
            launch(&[model(A, "alpha", "text"), model(B, "beta", "text")]),
            spawn("alpha", 40001),
            spawn("beta", 40002),
        ];
        let mut lines = at(U1, R1, T - 200, &launched);
        for i in 0..20 {
            let message = reading(A, 500, 1).to_string();
            lines.push(said(
                "private-ai-gateway.service",
                "9999",
                T - 150 + i,
                &message,
            ));
        }
        lab.stored(&lines);
        let end = ending(40002, 5, (3000, 900), (10_000, 101));
        lines.extend(at(U1, R1, T + 12, &end));
        lab.journal(&lines);
        let hour = lab.answer(json!({"range": "1h", "config": A}));
        assert_eq!(hour["unread"], json!([I1]), "the control: {hour}");
        assert_eq!(lab.all()["unread"], json!([I1]));
    });
}

/// The page whose root `buckets` is on, overwritten: `quick_check` fails, the
/// speeds' tables read.
fn spoil_buckets(store: &std::path::Path) {
    let path = store.join(super::store::FILE);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    let number = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap() as usize;
    let size = number("PRAGMA page_size");
    let root = number("SELECT rootpage FROM sqlite_master WHERE name = 'buckets'");
    drop(conn);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[(root - 1) * size..root * size].fill(0xff);
    std::fs::write(&path, bytes).unwrap();
}

/// A live read is every few seconds: it does not check the whole store, so
/// damage in the node's buckets does not take the runs from it.
#[test]
fn sh11e_the_live_read_does_not_check_the_whole_store() {
    let mut lab = Lab::new();
    lab.stored(&started(U1, R1, T - 3000, A, "alpha"));
    spoil_buckets(&lab.node.store);
    let conn = rusqlite::Connection::open(lab.node.store.join(super::store::FILE)).unwrap();
    let check: rusqlite::Result<String> = conn.query_row("PRAGMA quick_check", [], |r| r.get(0));
    assert!(
        !matches!(check.as_deref(), Ok("ok")),
        "the damage: {check:?}"
    );
    drop(conn);
    let frame = lab.all();
    assert_eq!(configs(&frame), [A], "{frame}");
}

#[test]
fn sh11e_a_store_that_cannot_be_read_is_a_refusal() {
    let mut lab = Lab::new();
    lab.stored(&started(U1, R1, T - 3000, A, "alpha"));
    let path = lab.node.store.join(super::store::FILE);
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(
            lab.node
                .store
                .join(format!("{}{suffix}", super::store::FILE)),
        );
    }
    std::fs::write(&path, vec![b'x'; 8192]).unwrap();
    let frame = lab.ask_at(10, json!({}));
    assert!(frame["error"].is_string(), "{frame}");
    assert_eq!(frame.get("configurations"), None, "{frame}");
}
