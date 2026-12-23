//! LV2c tests: the observer's runtime. Pure functions first (the systemd fd,
//! the bounded line reader, the schedules), then the real journal child over
//! a fake program (`sh -c <script> sh <argv>`, never journalctl), then one
//! tail and one follow end to end over a real `UnixStream::pair`. No fixed
//! sleeps: every wait is on a condition with a bound.

use super::*;
use pai_core::client::pipe::{read_frame, write_frame};
use serde_json::{json, Value};
use std::io::{BufReader, Cursor};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

const BOUND: Duration = Duration::from_secs(10);

fn me() -> u32 {
    nix::unistd::geteuid().as_raw()
}

/// A journal whose "journalctl" is `sh -c <script> sh <argv...>`.
fn sh(script: &str, kill_ms: u64, line_max: usize) -> ChildJournal {
    ChildJournal {
        program: "sh".into(),
        prefix: vec!["-c".into(), script.into(), "sh".into()],
        tail_kill: Duration::from_millis(kill_ms),
        line_max,
    }
}

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn entry(cursor: &str, message: &str) -> String {
    json!({"__CURSOR": cursor, "MESSAGE": message}).to_string()
}

// ---- sd_listen_fds

#[test]
fn lv2c_listen_fds_gives_fd_3_when_the_pid_matches_and_one_fd_is_passed() {
    assert_eq!(listen_fds(4242, Some("4242"), Some("1")).unwrap(), 3);
}

#[test]
fn lv2c_listen_fds_refuses_a_missing_wrong_or_malformed_environment() {
    let cases: [(Option<&str>, Option<&str>); 8] = [
        (None, Some("1")),
        (Some("4242"), None),
        (Some("1"), Some("1")),
        (Some("4242"), Some("0")),
        (Some("4242"), Some("2")),
        (Some("4242"), Some("one")),
        (Some("pid"), Some("1")),
        (Some(""), Some("")),
    ];
    for (pid, fds) in cases {
        assert!(listen_fds(4242, pid, fds).is_err(), "{pid:?} {fds:?}");
    }
}

// ---- the bounded line reader

fn lines_of(input: &[u8], max: usize, capacity: usize) -> Vec<String> {
    let mut r = BoundedLines::new(
        BufReader::with_capacity(capacity, Cursor::new(input.to_vec())),
        max,
    );
    let mut out = Vec::new();
    loop {
        let mut line = String::new();
        let n = r.read_line(&mut line).unwrap();
        if n == 0 {
            return out;
        }
        assert!(
            line.len() <= max + 1,
            "a line of {} bytes was held",
            line.len()
        );
        out.push(line);
    }
}

#[test]
fn lv2c_a_line_over_the_bound_is_dropped_whole_and_the_next_is_intact() {
    let input = format!("short\n{}\nnext\n", "x".repeat(100));
    // A tiny buffer: the long line spans many fills.
    assert_eq!(
        lines_of(input.as_bytes(), 10, 4),
        ["short\n", "\n", "next\n"]
    );
}

#[test]
fn lv2c_a_line_of_exactly_the_bound_is_kept() {
    let input = format!("{}\nz\n", "y".repeat(10));
    assert_eq!(
        lines_of(input.as_bytes(), 10, 4),
        [format!("{}\n", "y".repeat(10)), "z\n".to_string()]
    );
}

#[test]
fn lv2c_an_over_long_last_line_with_no_newline_ends_the_stream() {
    let input = format!("a\n{}", "x".repeat(100));
    let got = lines_of(input.as_bytes(), 10, 4);
    assert_eq!(got[0], "a\n");
    assert!(
        got.len() <= 2 && got[1..].iter().all(|l| l.trim().is_empty()),
        "{got:?}"
    );
}

#[test]
fn lv2c_a_64_mib_line_is_never_held_whole() {
    let big = std::io::repeat(b'x').take(64 * 1024 * 1024);
    let rest = Cursor::new(b"\nok\n".to_vec());
    let mut r = BoundedLines::new(BufReader::new(big.chain(rest)), 1024);
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    assert!(line.len() <= 1025, "{}", line.len());
    assert!(line.capacity() < 1024 * 1024, "{}", line.capacity());
    let mut next = String::new();
    r.read_line(&mut next).unwrap();
    assert_eq!(next, "ok\n");
}

// ---- the follow's schedule

#[test]
fn lv2c_the_schedule_heartbeats_every_15s_and_rechecks_every_60s() {
    let mut s = FollowSchedule::new(100);
    let none = Tick {
        heartbeat: false,
        recheck: false,
    };
    let hb = Tick {
        heartbeat: true,
        recheck: false,
    };
    assert_eq!(s.tick(114), none);
    assert_eq!(s.tick(115), hb);
    assert_eq!(s.tick(129), none);
    assert_eq!(s.tick(130), hb);
    assert_eq!(
        s.tick(160),
        Tick {
            heartbeat: true,
            recheck: true
        }
    );
    assert_eq!(s.tick(174), none);
    assert_eq!(s.tick(175), hb);
    // Each fire is 15 s or more after its own last: 190 is due, 219 (29 s
    // on) is due, and the recheck (last at 160) is not yet due at 219.
    assert_eq!(s.tick(189), none);
    assert_eq!(s.tick(190), hb);
    assert_eq!(s.tick(219), hb);
    // 220 is 60 s after the recheck at 160, 1 s after the heartbeat at 219.
    assert_eq!(
        s.tick(220),
        Tick {
            heartbeat: false,
            recheck: true
        }
    );
}

// ---- the follow loop, a fake source and a fake clock

struct Clk(Arc<AtomicU64>);
impl super::super::Clock for Clk {
    fn now_secs(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Pai {
    yes: std::cell::Cell<bool>,
    asked: std::cell::Cell<usize>,
}
impl Members for Pai {
    fn is_member(&self, _: &str) -> bool {
        self.asked.set(self.asked.get() + 1);
        self.yes.get()
    }
}

struct NoJournal;
impl Journal for NoJournal {
    fn tail(&self, _: &[String]) -> io::Result<Vec<u8>> {
        panic!("no child expected")
    }
    fn follow(&self, _: &[String]) -> io::Result<Box<dyn BufRead + Send>> {
        panic!("no child expected")
    }
}

/// Each poll advances the clock by `step` then gives the next canned answer;
/// past the list, End.
struct Script {
    clock: Arc<AtomicU64>,
    step: u64,
    answers: std::vec::IntoIter<Polled>,
}
impl FollowSource for Script {
    fn next_line(&mut self, _: Duration) -> io::Result<Polled> {
        self.clock.fetch_add(self.step, Ordering::SeqCst);
        Ok(self.answers.next().unwrap_or(Polled::End))
    }
}

fn frames_of(bytes: &[u8]) -> Vec<Value> {
    let mut r = Cursor::new(bytes.to_vec());
    let mut out = Vec::new();
    while let Some(b) = read_frame(&mut r).unwrap() {
        out.push(serde_json::from_slice(&b).unwrap());
    }
    out
}

fn drive(
    step: u64,
    answers: Vec<Polled>,
    engine: bool,
    yes: bool,
) -> (Result<(), ObserverError>, Vec<Value>, usize) {
    let clock = Arc::new(AtomicU64::new(0));
    let mut src = Script {
        clock: clock.clone(),
        step,
        answers: answers.into_iter(),
    };
    let members = Pai {
        yes: std::cell::Cell::new(yes),
        asked: std::cell::Cell::new(0),
    };
    let clk = Clk(clock);
    let deps = Deps {
        journal: &NoJournal,
        members: &members,
        clock: &clk,
        sampler: &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
        store: std::path::Path::new(""),
    };
    let mut out = Vec::new();
    let r = follow_loop(&mut out, &mut src, engine, "alice", &deps);
    (r, frames_of(&out), members.asked.get())
}

#[test]
fn lv2c_a_quiet_log_gets_a_heartbeat_frame_every_15s() {
    // The opening heartbeat, then polls at 15, 30, 45 are quiet, the next ends the child.
    let mut answers = vec![Polled::Quiet; 3];
    answers.push(Polled::End);
    let clock = Arc::new(AtomicU64::new(0));
    let mut src = Script {
        clock: clock.clone(),
        step: 15,
        answers: answers.into_iter(),
    };
    let members = Pai {
        yes: std::cell::Cell::new(true),
        asked: std::cell::Cell::new(0),
    };
    let clk = Clk(clock);
    let deps = Deps {
        journal: &NoJournal,
        members: &members,
        clock: &clk,
        sampler: &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
        store: std::path::Path::new(""),
    };
    let mut out = Vec::new();
    follow_loop(&mut out, &mut src, false, "alice", &deps).unwrap();
    let f = frames_of(&out);
    assert_eq!(f.len(), 4, "{f:?}");
    assert!(f.iter().all(|fr| fr["heartbeat"] == true), "{f:?}");
}

#[test]
fn lv2c_a_quiet_log_rechecks_the_membership_at_60s_and_ends_when_it_drops() {
    let (r, f, asked) = drive(15, vec![Polled::Quiet; 10], false, false);
    assert_eq!(r, Err(ObserverError::NotAuthorized));
    assert_eq!(f.last().unwrap()["error"], "not-authorized", "{f:?}");
    assert_eq!(asked, 1);
    assert!(
        f[..f.len() - 1].iter().all(|fr| fr["heartbeat"] == true),
        "{f:?}"
    );
}

#[test]
fn lv2c_a_quiet_log_does_not_recheck_before_60s() {
    let (r, _, asked) = drive(15, vec![Polled::Quiet; 3], false, false);
    assert!(r.is_ok());
    assert_eq!(asked, 0);
}

#[test]
fn lv2c_the_follow_loop_frames_a_line_with_its_cursor_and_drops_engine_debug() {
    let lines = vec![
        Polled::Line(entry("c1", "0.00.001.000 D debug only")),
        Polled::Line(entry("c2", "0.00.002.000 I kept")),
    ];
    let (r, f, _) = drive(1, lines, true, true);
    assert!(r.is_ok());
    assert_eq!(f.len(), 2, "{f:?}");
    assert_eq!(f[0]["heartbeat"], true, "{f:?}");
    assert_eq!(f[1]["cursor"], "c2");
    assert_eq!(f[1]["lines"][0]["text"], "0.00.002.000 I kept");
}

// ---- the real journal child, over a fake program

#[test]
fn lv2c_a_tail_runs_the_program_with_the_argv_and_gives_its_stdout() {
    let j = sh(r#"printf '%s\n' "$@""#, 5000, 1 << 20);
    let out = j.tail(&argv(&["-u", "a b", "-n", "3"])).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "-u\na b\n-n\n3\n");
}

#[test]
fn lv2c_a_missing_program_is_an_io_error() {
    let j = ChildJournal {
        program: "/nonexistent/journalctl-lv2c".into(),
        prefix: vec![],
        tail_kill: Duration::from_secs(1),
        line_max: 1024,
    };
    assert!(j.tail(&argv(&["-n", "1"])).is_err());
    assert!(j.follow(&argv(&["-f"])).is_err());
}

#[test]
fn lv2c_a_tail_child_is_killed_at_the_bound_and_its_partial_output_comes_back() {
    let j = sh("echo partial; exec sleep 30", 300, 1 << 20);
    let t = Instant::now();
    let out = j.tail(&argv(&[])).unwrap();
    assert!(t.elapsed() < BOUND, "{:?}", t.elapsed());
    assert!(
        t.elapsed() >= Duration::from_millis(300),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(String::from_utf8(out).unwrap(), "partial\n");
}

/// The streamed tail keeps the newest entries within the asked `lines`
/// (ARCHITECTURE.md, LV2g): the read of the real child, line by line, drops
/// the oldest as it goes and says `truncated`. (The 5 MiB text cut is
/// `lv2g_raw_output_with_over_5_mib_of_text_*`.)
#[test]
fn lv2c_a_tail_answer_keeps_the_newest_entries_within_the_asked_lines() {
    let j = sh(
        r#"i=1; while [ $i -le 1000 ]; do printf '{"__CURSOR":"c%d","MESSAGE":"L%d"}\n' $i $i; i=$((i+1)); done"#,
        5000,
        1 << 20,
    );
    let a = j.tail_answer(&argv(&[]), 100, false).unwrap();
    assert_eq!(a.lines.len(), 100);
    assert_eq!(a.lines.first().unwrap().0, "L901");
    assert_eq!(a.lines.last().unwrap().0, "L1000");
    assert_eq!(a.cursor.as_deref(), Some("c1000"));
    assert!(a.truncated);
}

#[test]
fn lv2c_a_huge_tail_stdout_is_bounded() {
    let j = sh("head -c 20000000 /dev/zero | tr '\\0' x", 8000, 1 << 20);
    let t = Instant::now();
    let out = j.tail(&argv(&[])).unwrap();
    assert!(out.len() <= 4096, "{}", out.len());
    assert!(t.elapsed() < BOUND);
}

#[test]
fn lv2c_a_follow_reads_the_childs_lines_through_the_bounded_reader() {
    let script = r#"echo ok1; head -c 1000000 /dev/zero | tr '\0' x; echo; echo ok2"#;
    let j = sh(script, 5000, 100);
    let mut r = j.follow(&argv(&[])).unwrap();
    let mut got = Vec::new();
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).unwrap() == 0 {
            break;
        }
        assert!(line.len() <= 101, "{}", line.len());
        got.push(line);
    }
    assert_eq!(got, ["ok1\n", "\n", "ok2\n"]);
}

fn alive(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => false,
        Ok(stat) => !stat.contains(") Z"),
    }
}

fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let t = Instant::now();
    while !cond() {
        assert!(t.elapsed() < BOUND, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn lv2c_dropping_a_follow_kills_its_child() {
    let dir = tempfile::tempdir().unwrap();
    let pidfile = dir.path().join("pid");
    let j = sh(r#"echo $$ > "$1"; exec sleep 30"#, 5000, 1 << 20);
    let r = j.follow(&argv(&[pidfile.to_str().unwrap()])).unwrap();
    wait_for("pid file", || {
        std::fs::read_to_string(&pidfile)
            .map(|s| s.ends_with('\n'))
            .unwrap_or(false)
    });
    let pid: u32 = std::fs::read_to_string(&pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(alive(pid));
    drop(r);
    wait_for("child gone", || !alive(pid));
}

#[test]
fn lv2c_a_follow_source_says_quiet_then_the_line_then_end() {
    let j = sh("sleep 0.4; echo late", 5000, 1 << 20);
    let mut s = j.follow_source(&argv(&[])).unwrap();
    assert_eq!(
        s.next_line(Duration::from_millis(50)).unwrap(),
        Polled::Quiet
    );
    let t = Instant::now();
    let got = loop {
        match s.next_line(Duration::from_millis(100)).unwrap() {
            Polled::Quiet => assert!(t.elapsed() < BOUND, "never arrived"),
            other => break other,
        }
    };
    assert_eq!(got, Polled::Line("late".to_string()));
    let t = Instant::now();
    let end = loop {
        match s.next_line(Duration::from_millis(100)).unwrap() {
            Polled::Quiet => assert!(t.elapsed() < BOUND, "never ended"),
            other => break other,
        }
    };
    assert_eq!(end, Polled::End);
}

// ---- accounts and the group database

#[test]
fn lv2c_the_peer_uid_is_the_peers_by_so_peercred() {
    let (a, b) = UnixStream::pair().unwrap();
    assert_eq!(peer_uid(&a).unwrap(), me());
    assert_eq!(peer_uid(&b).unwrap(), me());
}

#[test]
fn lv2c_an_account_resolves_to_its_uid_and_a_missing_one_to_none() {
    assert_eq!(uid_of_account("root"), Some(0));
    assert_eq!(uid_of_account("no-such-account-lv2c"), None);
}

#[test]
fn lv2c_membership_reads_the_group_database() {
    // root's primary group is `root` on every Linux this runs on.
    assert!(SystemMembers {
        group: "root".into()
    }
    .is_member("root"));
    assert!(!SystemMembers {
        group: "no-such-group-lv2c".into()
    }
    .is_member("root"));
    assert!(!SystemMembers {
        group: "root".into()
    }
    .is_member("no-such-account-lv2c"));
    assert!(!SystemMembers {
        group: "root".into()
    }
    .is_member(""));
}

// ---- one connection over a real socket pair

struct Yes;
impl Members for Yes {
    fn is_member(&self, _: &str) -> bool {
        true
    }
}
struct No;
impl Members for No {
    fn is_member(&self, _: &str) -> bool {
        false
    }
}

fn ask(client: &mut UnixStream, request: &Value) {
    client.set_read_timeout(Some(BOUND)).unwrap();
    write_frame(client, request.to_string().as_bytes()).unwrap();
}

fn read_json(client: &mut UnixStream) -> Option<Value> {
    read_frame(client)
        .unwrap()
        .map(|b| serde_json::from_slice(&b).unwrap())
}

fn two_entries() -> String {
    format!(
        "printf '%s\\n' '{}' '{}'",
        entry("c1", "alpha"),
        entry("c2", "beta")
    )
}

#[test]
fn lv2c_a_tail_end_to_end_over_a_socket_pair() {
    let (mut srv, mut cli) = UnixStream::pair().unwrap();
    let j = sh(&two_entries(), 5000, 1 << 20);
    let res = std::thread::scope(|s| {
        let h = s.spawn(|| {
            serve_unix_with_sampler(
                &mut srv,
                me(),
                BOUND,
                &j,
                &Yes,
                &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
            )
        });
        ask(
            &mut cli,
            &json!({"Tail": {"log": "gateway", "principal": "alice", "lines": 10}}),
        );
        let frame = read_json(&mut cli).unwrap();
        assert_eq!(frame["cursor"], "c2");
        let t: Vec<&str> = frame["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["text"].as_str().unwrap())
            .collect();
        assert_eq!(t, ["alpha", "beta"]);
        h.join().unwrap()
    });
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn lv2c_a_follow_end_to_end_over_a_socket_pair_ends_with_the_child() {
    let (mut srv, mut cli) = UnixStream::pair().unwrap();
    let j = sh(&two_entries(), 5000, 1 << 20);
    let res = std::thread::scope(|s| {
        let h = s.spawn(|| {
            serve_unix_with_sampler(
                &mut srv,
                me(),
                BOUND,
                &j,
                &Yes,
                &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
            )
        });
        ask(
            &mut cli,
            &json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}}),
        );
        let mut cursors = Vec::new();
        while let Some(f) = read_json(&mut cli) {
            if f.get("heartbeat").is_some() {
                continue;
            }
            cursors.push(f["cursor"].as_str().unwrap().to_string());
            if cursors.len() == 2 {
                break;
            }
        }
        assert_eq!(cursors, ["c1", "c2"]);
        h.join().unwrap()
    });
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn lv2c_a_non_member_gets_the_not_authorized_frame_over_the_socket() {
    let (mut srv, mut cli) = UnixStream::pair().unwrap();
    let j = sh("exit 7", 5000, 1 << 20);
    let res = std::thread::scope(|s| {
        let h = s.spawn(|| {
            serve_unix_with_sampler(
                &mut srv,
                me(),
                BOUND,
                &j,
                &No,
                &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
            )
        });
        ask(
            &mut cli,
            &json!({"Tail": {"log": "gateway", "principal": "mallory", "lines": 10}}),
        );
        assert_eq!(read_json(&mut cli).unwrap()["error"], "not-authorized");
        h.join().unwrap()
    });
    assert_eq!(res, Err(ObserverError::NotAuthorized));
}

#[test]
fn lv2c_a_peer_of_another_uid_is_closed_unread_over_the_socket() {
    let (mut srv, mut cli) = UnixStream::pair().unwrap();
    let j = sh("exit 7", 5000, 1 << 20);
    ask(
        &mut cli,
        &json!({"Tail": {"log": "gateway", "principal": "alice", "lines": 10}}),
    );
    let res = serve_unix_with_sampler(
        &mut srv,
        me() + 1,
        BOUND,
        &j,
        &Yes,
        &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
    );
    assert!(res.is_ok(), "{res:?}");
    drop(srv);
    assert!(
        !matches!(read_frame(&mut cli), Ok(Some(_))),
        "an answer reached a foreign peer"
    );
}

#[test]
fn lv2c_a_silent_peer_times_out_and_frees_its_slot() {
    let (mut srv, _cli) = UnixStream::pair().unwrap();
    let j = sh("exit 7", 5000, 1 << 20);
    let t = Instant::now();
    let res = serve_unix_with_sampler(
        &mut srv,
        me(),
        Duration::from_millis(150),
        &j,
        &Yes,
        &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
    );
    match res {
        Err(ObserverError::Io(e)) => assert!(
            matches!(
                e.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ),
            "{e:?}"
        ),
        other => panic!("{other:?}"),
    }
    assert!(t.elapsed() < BOUND);
}

// ---- LV2e: the production dispatch of a follow on a quiet log. A child that
// prints one entry then stays silent, the connection served by
// `serve_connection` over a real socket pair with an injected clock and
// membership. The server thread is detached (never joined before the asserts)
// so a red ends at the client's read bound, not in a hang.

/// Members: yes for the request's own check, then `after` answers.
struct Drops {
    asked: std::sync::atomic::AtomicUsize,
}
impl Members for Drops {
    fn is_member(&self, _: &str) -> bool {
        self.asked.fetch_add(1, Ordering::SeqCst) == 0
    }
}

/// Start a follow of a quiet log; the first entry's frame has arrived (so the
/// follow's schedule has started at clock 0) when this returns.
fn lv2e_quiet_follow(
    members: Arc<dyn Members + Send + Sync>,
) -> (
    UnixStream,
    Arc<AtomicU64>,
    std::thread::JoinHandle<Result<(), ObserverError>>,
) {
    let (mut srv, mut cli) = UnixStream::pair().unwrap();
    let clock = Arc::new(AtomicU64::new(0));
    let handle = {
        let clock = clock.clone();
        std::thread::spawn(move || {
            let script = format!("printf '%s\\n' '{}'; exec sleep 30", entry("c1", "first"));
            let journal = sh(&script, 5000, 1 << 20);
            let clk = Clk(clock);
            let deps = Deps {
                journal: &journal,
                members: &*members,
                clock: &clk,
                sampler: &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
                store: std::path::Path::new(""),
            };
            serve_connection(&mut srv, me(), me(), &deps)
        })
    };
    cli.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write_frame(
        &mut cli,
        json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    let opening = read_json(&mut cli).expect("the opening heartbeat");
    assert_eq!(opening["heartbeat"], true, "{opening:?}");
    let first = read_json(&mut cli).expect("the first entry's frame");
    assert_eq!(first["cursor"], "c1", "{first:?}");
    (cli, clock, handle)
}

#[test]
fn lv2e_a_quiet_follow_gets_a_heartbeat_at_the_15s_tick_through_the_production_dispatch() {
    let (mut cli, clock, server) = lv2e_quiet_follow(Arc::new(Yes));
    clock.store(15, Ordering::SeqCst);
    let frame = read_frame(&mut cli)
        .unwrap_or_else(|e| panic!("no heartbeat frame on a quiet log at the 15 s tick: {e:?}"))
        .expect("the stream ended instead of a heartbeat");
    let frame: Value = serde_json::from_slice(&frame).unwrap();
    assert_eq!(frame["heartbeat"], true, "{frame:?}");
    // End the detached serve thread, so its socket fd does not outlive the
    // test (it would hold fd 3 against the listen_fds test): the client
    // closes, the next multiple of 15 s heartbeats into the closed socket.
    drop(cli);
    clock.store(900, Ordering::SeqCst);
    wait_for("the follow's serve thread ends", || server.is_finished());
}

#[test]
fn lv2e_a_membership_drop_ends_a_quiet_follow_at_the_60s_tick_with_not_authorized() {
    let members = Arc::new(Drops {
        asked: Default::default(),
    });
    let (mut cli, clock, server) = lv2e_quiet_follow(members.clone());
    clock.store(60, Ordering::SeqCst);
    // Heartbeats may come first; the end is the not-authorized frame.
    let mut seen = Vec::new();
    loop {
        let frame = read_frame(&mut cli)
            .unwrap_or_else(|e| {
                panic!(
                    "no not-authorized frame on a quiet log at the 60 s tick: {e:?}, saw {seen:?}"
                )
            })
            .expect("the stream ended with no not-authorized frame");
        let frame: Value = serde_json::from_slice(&frame).unwrap();
        if frame.get("error").is_some() {
            assert_eq!(frame["error"], "not-authorized", "{frame:?}");
            break;
        }
        seen.push(frame);
    }
    assert_eq!(server.join().unwrap(), Err(ObserverError::NotAuthorized));
    assert_eq!(members.asked.load(Ordering::SeqCst), 2);
}

// ---- LV2e: the connection slots, the accept errors, the inherited fd 3, the write
// timeout.

static LIMIT_SEQ: Mutex<()> = Mutex::new(());

fn leaked_limit(max: usize) -> &'static super::super::ConnLimit {
    Box::leak(Box::new(super::super::ConnLimit::new(max)))
}

fn real_spawn(job: Box<dyn FnOnce() + Send>) -> io::Result<()> {
    std::thread::Builder::new().spawn(job).map(|_| ())
}

#[test]
fn lv2e_a_connection_refused_for_lack_of_a_slot_leaves_the_limit_unchanged() {
    let _g = LIMIT_SEQ.lock().unwrap_or_else(|e| e.into_inner());
    let limit = leaked_limit(1);
    let _held = limit.try_acquire().expect("the one slot");
    let served = Arc::new(AtomicU64::new(0));
    let s = served.clone();
    handle_accept(
        (),
        limit,
        move |_| {
            s.fetch_add(1, Ordering::SeqCst);
        },
        real_spawn,
    );
    assert_eq!(served.load(Ordering::SeqCst), 0, "a refused one was served");
    assert!(limit.try_acquire().is_none(), "the held slot was lost");
}

#[test]
fn lv2e_a_panicking_connection_still_frees_its_slot() {
    let _g = LIMIT_SEQ.lock().unwrap_or_else(|e| e.into_inner());
    let limit = leaked_limit(1);
    let (tx, rx) = std::sync::mpsc::channel();
    handle_accept(
        (),
        limit,
        |_| panic!("lv2e: a connection thread panics"),
        move |job| {
            let h = std::thread::Builder::new().spawn(job)?;
            tx.send(h).unwrap();
            Ok(())
        },
    );
    // The thread has ended (a panic is its Err); then the count is closed.
    let _ = rx.recv_timeout(BOUND).unwrap().join();
    assert!(limit.try_acquire().is_some(), "its slot was not freed");
}

#[test]
fn lv2e_a_failed_thread_spawn_drops_the_connection_without_a_panic() {
    let _g = LIMIT_SEQ.lock().unwrap_or_else(|e| e.into_inner());
    let limit = leaked_limit(1);
    let dropped = Arc::new(AtomicU64::new(0));
    struct Mark(Arc<AtomicU64>);
    impl Drop for Mark {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        handle_accept(
            Mark(dropped.clone()),
            limit,
            |_| panic!("never served"),
            |_job| Err(io::Error::other("no threads")),
        );
    }));
    assert!(r.is_ok(), "a failed spawn panicked");
    assert_eq!(
        dropped.load(Ordering::SeqCst),
        1,
        "the stream was not dropped"
    );
    assert!(limit.try_acquire().is_some(), "its slot was not freed");
}

#[test]
fn lv2e_an_interrupted_or_aborted_accept_does_not_end_the_role() {
    for kind in [io::ErrorKind::Interrupted, io::ErrorKind::ConnectionAborted] {
        assert!(
            !accept_error_ends_the_role(&io::Error::from(kind)),
            "{kind:?}"
        );
    }
    // A real failure still ends it.
    assert!(accept_error_ends_the_role(&io::Error::from(
        io::ErrorKind::PermissionDenied
    )));
}

static ENV_AND_FD3: Mutex<()> = Mutex::new(());

#[test]
fn lv2e_listen_fds_marks_fd_3_close_on_exec_and_removes_the_listen_variables() {
    // Fd 3 must be free, and the other tests of this process leak sockets for
    // its whole life (listeners, detached serve threads): the body runs in a
    // child process of its own, where nothing else holds it.
    const MARK: &str = "PAI_LV2E_FD3_CHILD";
    if std::env::var_os(MARK).is_none() {
        let name = concat!(
            module_path!(),
            "::lv2e_listen_fds_marks_fd_3_close_on_exec_and_removes_the_listen_variables"
        );
        let name = name.strip_prefix("pai_manager::").unwrap_or(name);
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture", "--test-threads=1"])
            .env(MARK, "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() && text.contains("1 passed"),
            "the fd 3 child failed: {text}"
        );
        return;
    }
    fd3_body();
}

fn fd3_body() {
    use nix::fcntl::{fcntl, FcntlArg, FdFlag};
    use std::os::fd::AsRawFd;
    let _g = ENV_AND_FD3.lock().unwrap_or_else(|e| e.into_inner());
    // Stand a socket on fd 3 (as systemd passes it), without CLOEXEC.
    let (sock, _peer) = UnixStream::pair().unwrap();
    let raw = sock.as_raw_fd();
    if raw == 3 {
        // The pair's own fd is the 3: it is closed below with `close(3)`.
        std::mem::forget(sock);
    } else {
        // Detached serve threads of sibling tests may hold fd 3 a few
        // seconds past their test: retry with a bound until it is free.
        // Other tests open and close fds all the time, so poll tightly.
        let t = Instant::now();
        loop {
            let fd = unsafe { libc_dup_from_3(raw) };
            if fd == 3 {
                break;
            }
            let _ = nix::unistd::close(fd);
            assert!(
                t.elapsed() < BOUND,
                "timed out: fd 3 free in the test process"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    // systemd passes it inheritable: clear the flag the pair's fd came with.
    nix::fcntl::fcntl(
        unsafe { std::os::fd::BorrowedFd::borrow_raw(3) },
        FcntlArg::F_SETFD(FdFlag::empty()),
    )
    .unwrap();
    std::env::set_var("LISTEN_PID", std::process::id().to_string());
    std::env::set_var("LISTEN_FDS", "1");
    let pid = std::process::id();
    let fd = listen_fds(
        pid,
        std::env::var("LISTEN_PID").ok().as_deref(),
        std::env::var("LISTEN_FDS").ok().as_deref(),
    );
    let flags = fcntl(
        unsafe { std::os::fd::BorrowedFd::borrow_raw(3) },
        FcntlArg::F_GETFD,
    );
    let _ = nix::unistd::close(3);
    let pid_left = std::env::var("LISTEN_PID").is_ok();
    let fds_left = std::env::var("LISTEN_FDS").is_ok();
    std::env::remove_var("LISTEN_PID");
    std::env::remove_var("LISTEN_FDS");
    assert_eq!(fd.unwrap(), 3);
    let flags = FdFlag::from_bits_truncate(flags.unwrap());
    assert!(
        flags.contains(FdFlag::FD_CLOEXEC),
        "fd 3 would reach the journalctl child"
    );
    assert!(!pid_left, "LISTEN_PID stays in the environment");
    assert!(!fds_left, "LISTEN_FDS stays in the environment");
}

/// `fcntl(F_DUPFD, 3)` on `fd`: the lowest free fd of 3 or more.
unsafe fn libc_dup_from_3(fd: i32) -> i32 {
    use nix::fcntl::{fcntl, FcntlArg};
    use std::os::fd::BorrowedFd;
    fcntl(BorrowedFd::borrow_raw(fd), FcntlArg::F_DUPFD(3)).unwrap_or(-1)
}

#[test]
fn lv2e_serve_unix_sets_a_write_timeout_on_the_stream() {
    let (mut srv, mut cli) = UnixStream::pair().unwrap();
    let j = sh("exit 7", 5000, 1 << 20);
    ask(
        &mut cli,
        &json!({"Tail": {"log": "gateway", "principal": "mallory", "lines": 10}}),
    );
    let _ = serve_unix_with_sampler(
        &mut srv,
        me(),
        BOUND,
        &j,
        &No,
        &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
    );
    let t = srv.write_timeout().unwrap();
    assert!(t.is_some(), "no write timeout on the served stream");
}

#[test]
fn lv2e_a_peer_that_stops_reading_ends_its_follow_within_a_bound() {
    let (mut srv, mut cli) = UnixStream::pair().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Entries of about 1.5 KiB, endlessly: the peer never reads.
        let big = "x".repeat(1500);
        let script = format!("while :; do printf '%s\\n' '{}'; done", entry("c", &big));
        let j = sh(&script, 5000, 1 << 20);
        let r = serve_unix_with_sampler(
            &mut srv,
            me(),
            BOUND,
            &j,
            &Yes,
            &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
        );
        let _ = tx.send(r);
    });
    ask(
        &mut cli,
        &json!({"Follow": {"log": "gateway", "principal": "alice", "after": null}}),
    );
    // Never read a frame: the writer stalls on the full socket.
    match rx.recv_timeout(Duration::from_secs(12)) {
        Ok(Err(ObserverError::Io(_))) => {}
        Ok(other) => panic!("{other:?}"),
        Err(_) => panic!("a stalled writer still held its connection after 12 s"),
    }
}

// ---- LV2e': the follow queue is bounded, the idle exit is gone

/// The follow queue holds at most this many bytes of lines (one follow frame,
/// ARCHITECTURE.md "Amended after the built observer met LV4's tests": 1 MiB
/// a frame); the child, blocked on its full pipe, is the backpressure.
const FOLLOW_QUEUE_BYTES: usize = 1 << 20;
/// What may sit outside the queue: the pipe buffer, the reader's buffer and
/// the line in hand.
const PIPE_SLACK_BYTES: usize = 256 * 1024;

#[test]
fn lv2e_a_follow_nobody_reads_stops_its_child_at_a_bounded_queue_and_goes_on_when_read() {
    let dir = tempfile::tempdir().unwrap();
    let counter = dir.path().join("written");
    // 1.5 KiB entries, 20 000 of them (30 MB), the count of lines written
    // kept in a file; a child blocked on a full pipe stops counting.
    let big = "x".repeat(1500);
    let line = entry("c", &big);
    let line_len = line.len() + 1;
    let total = 20_000u64;
    let script = format!(
        "i=0; while [ $i -lt {total} ]; do printf '%s\\n' '{line}'; i=$((i+1)); echo $i > \"$1\"; done"
    );
    let j = sh(&script, 5000, 1 << 20);
    let mut source = j
        .follow_source(&argv(&[counter.to_str().unwrap()]))
        .unwrap();
    let read = || {
        std::fs::read_to_string(&counter)
            .ok()
            .and_then(|t| t.trim().parse::<u64>().ok())
            .unwrap_or(0)
    };
    // Nobody calls next_line: wait until the count stops moving (or ends).
    let mut last = (0, Instant::now());
    let t = Instant::now();
    loop {
        let now = read();
        if now != last.0 {
            last = (now, Instant::now());
        }
        if now == total || (now > 0 && last.1.elapsed() > Duration::from_millis(500)) {
            break;
        }
        assert!(t.elapsed() < BOUND, "the count never settled at {now}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let written = read() as usize * line_len;
    assert!(
        written <= FOLLOW_QUEUE_BYTES + PIPE_SLACK_BYTES,
        "an unread follow let its child write {written} bytes: the queue is unbounded"
    );
    assert!(written > 0, "the child wrote nothing");
    // Reading frees it: the child goes on and the lines come in order.
    let before = read();
    let mut got = 0;
    while got < 2000 {
        match source.next_line(BOUND).unwrap() {
            Polled::Line(l) => {
                assert!(l.contains("\"c\""), "{l}");
                got += 1;
            }
            other => panic!("{other:?} after {got} lines"),
        }
    }
    wait_for("the child resumes after the queue was read", || {
        read() > before
    });
}

#[test]
fn lv2e_the_runtime_has_no_idle_exit_left() {
    let all = include_str!("runtime.rs");
    for gone in ["IDLE_EXIT_SECS", "struct Idle", "IdleClose"] {
        assert!(!all.contains(gone), "{gone} is still in runtime.rs");
    }
}

#[test]
fn lv2e_a_clock_that_skips_the_exact_second_still_sends_the_heartbeat_and_rechecks() {
    let none = Tick {
        heartbeat: false,
        recheck: false,
    };
    let mut s = FollowSchedule::new(0);
    assert_eq!(s.tick(0), none);
    assert_eq!(s.tick(14), none);
    // 15 was never read: the heartbeat is due at 16, once.
    assert_eq!(
        s.tick(16),
        Tick {
            heartbeat: true,
            recheck: false
        }
    );
    assert_eq!(s.tick(17), none, "the heartbeat fired twice");
    // The next heartbeats are due 15 s after the last (31, 46); read 46.
    let t = s.tick(46);
    assert!(t.heartbeat && !t.recheck, "{t:?}");
    // 60 was never read: the recheck is due at 61; 59 asks for none.
    let t = s.tick(59);
    assert!(!t.recheck, "{t:?}");
    let t = s.tick(61);
    assert!(t.recheck, "no recheck at 61 after skipping 60");
    assert!(!s.tick(62).recheck, "the recheck fired twice");
}

// ---- LV5c: a follow says it is alive before anything else

/// A writer the test can read while the loop still owns it.
#[derive(Clone, Default)]
struct Shared(Arc<std::sync::Mutex<Vec<u8>>>);
impl io::Write for Shared {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// On its first poll, a source copies what the loop had written by then;
/// it then gives its canned answers (the clock never moves).
struct Snapshot {
    out: Shared,
    seen: Arc<std::sync::Mutex<Option<Vec<u8>>>>,
    answers: std::vec::IntoIter<Polled>,
}
impl FollowSource for Snapshot {
    fn next_line(&mut self, _: Duration) -> io::Result<Polled> {
        let mut seen = self.seen.lock().unwrap();
        if seen.is_none() {
            *seen = Some(self.out.0.lock().unwrap().clone());
        }
        Ok(self.answers.next().unwrap_or(Polled::End))
    }
}

/// What the loop had written when it first asked its source for a line.
fn written_before_first_poll(answers: Vec<Polled>) -> Vec<Value> {
    let out = Shared::default();
    let seen = Arc::new(std::sync::Mutex::new(None));
    let mut src = Snapshot {
        out: out.clone(),
        seen: seen.clone(),
        answers: answers.into_iter(),
    };
    let members = Pai {
        yes: std::cell::Cell::new(true),
        asked: std::cell::Cell::new(0),
    };
    let clk = Clk(Arc::new(AtomicU64::new(0)));
    let deps = Deps {
        journal: &NoJournal,
        members: &members,
        clock: &clk,
        sampler: &crate::observer::sampler::Sampler::new(std::path::PathBuf::new()),
        store: std::path::Path::new(""),
    };
    let mut w = out;
    follow_loop(&mut w, &mut src, false, "alice", &deps).unwrap();
    let bytes = seen
        .lock()
        .unwrap()
        .clone()
        .expect("the source was never polled");
    frames_of(&bytes)
}

#[test]
fn lv5c_a_follow_on_a_quiet_log_sends_a_heartbeat_before_its_first_wait() {
    let f = written_before_first_poll(vec![Polled::Quiet]);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["heartbeat"], true, "{f:?}");
}

#[test]
fn lv5c_a_follow_with_lines_waiting_still_sends_the_heartbeat_first() {
    let f = written_before_first_poll(vec![Polled::Line(entry("c1", "0.00.001.000 I hi"))]);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["heartbeat"], true, "{f:?}");
}

#[test]
fn lv5c_the_lines_follow_the_first_heartbeat() {
    let (r, f, _) = drive(
        1,
        vec![Polled::Line(entry("c1", "0.00.001.000 I hi"))],
        false,
        true,
    );
    assert!(r.is_ok());
    assert_eq!(f.len(), 2, "{f:?}");
    assert_eq!(f[0]["heartbeat"], true, "{f:?}");
    assert_eq!(f[1]["cursor"], "c1", "{f:?}");
}

#[test]
fn lv5c_the_first_heartbeat_does_not_repeat_before_15s() {
    // One poll at 14 s: only the opening heartbeat is out.
    let (r, f, _) = drive(14, vec![Polled::Quiet], false, true);
    assert!(r.is_ok());
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["heartbeat"], true, "{f:?}");
}

#[test]
fn lv5c_the_cadence_after_the_first_heartbeat_is_every_15s() {
    // Quiet polls at 15, 30, 45: the opening heartbeat plus one each.
    let (r, f, _) = drive(15, vec![Polled::Quiet; 3], false, true);
    assert!(r.is_ok());
    assert_eq!(f.len(), 4, "{f:?}");
    assert!(f.iter().all(|fr| fr["heartbeat"] == true), "{f:?}");
}
