//! OW3: one connection over a real pipe of the test's own, and the sensors of
//! cards that have no sysfs.

use super::*;
use crate::observer::sensors::{Reading, Sensors, Source};
use crate::observer::shown_frames;
use pai_core::client::pipe::{read_frame, write_frame, CLIENT_ACCESS};
use pai_core::client::timed_pipe::Listener;
use pai_core::node_sample::Sample;
use pai_core::node_sensors::{CardReading, SENSOR_PENDING};
use serde_json::{json, Value};
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const BOUND: Duration = Duration::from_secs(20);

struct Only(&'static str);
impl Members for Only {
    fn is_member(&self, principal: &str) -> bool {
        principal == self.0
    }
}

fn ask(test: &str, request: &Value) -> Vec<Value> {
    ask_in(test, Path::new(""), request, usize::MAX)
}

/// The frames the request is answered with, the logs in `logs`: up to a done
/// or an error frame, or to `most` of them.
fn ask_in(test: &str, logs: &Path, request: &Value, most: usize) -> Vec<Value> {
    let logs = logs.to_path_buf();
    let name = format!(r"\\.\pipe\pai-test-observer-{test}-{}", std::process::id());
    let mut listener = Listener::bind(&name, "D:(A;;GA;;;WD)").expect("bind");
    let server = std::thread::spawn(move || {
        let sampler = Sampler::with_reader(
            "".into(),
            Box::new(|_, _| Sample {
                gpus: Vec::new(),
                ram: Err("ram-read-failed"),
                cpu: Ok(250),
            }),
        );
        sampler.step(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000));
        let store = tempfile::tempdir().unwrap();
        let pipe = listener.accept(BOUND).expect("accept");
        let path = |log: &Log| match log {
            Log::Instance(_) => Ok(logs.join("i.log")),
            Log::Manager => Ok(logs.join("m.log")),
            _ => Ok(logs.join("none.log")),
        };
        let live = Live::of_files(Box::new(|| Some(Vec::new())));
        let files = FileLogs(path, Some(Box::leak(Box::new(live))));
        serve_pipe(pipe, &files, &sampler, &Only("alice"), store.path());
    });
    let mut client = std::fs::OpenOptions::new()
        .access_mode(CLIENT_ACCESS)
        .open(&name)
        .expect("open");
    write_frame(&mut client, request.to_string().as_bytes()).expect("ask");
    let mut frames: Vec<Value> = Vec::new();
    let over = |frames: &[Value]| {
        frames
            .last()
            .is_some_and(|f| f["done"] == true || f.get("error").is_some())
    };
    while !over(&frames) && frames.len() < most {
        let body = read_frame(&mut client).expect("read").expect("a frame");
        frames.push(serde_json::from_slice(&body).expect("json"));
    }
    drop(client);
    // A follow sees its client gone at its next heartbeat: not waited for.
    if over(&frames) {
        server.join().unwrap();
    }
    frames
}

#[test]
fn ow3_the_live_sample_crosses_the_pipe() {
    let frames = ask("live", &json!({ "Live": { "principal": "alice" } }));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["sample"]["time"], 1_700_000_000);
    assert_eq!(frames[0]["sample"]["cpu"]["busy_permille"], 250);
}

/// The speeds of the last 5 minutes are answered here too: silence, not an
/// error, when no engine wrote.
#[test]
fn ow5_the_live_speeds_cross_the_pipe() {
    let frames = ask(
        "speeds",
        &json!({ "Speeds": { "principal": "alice", "range": "5m" } }),
    );
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["configurations"], json!([]), "{frames:?}");
}

#[test]
fn ow3_a_principal_outside_pai_is_refused() {
    let frames = ask("member", &json!({ "Live": { "principal": "bob" } }));
    assert_eq!(frames, [json!({ "error": "not-authorized" })]);
}

fn tail_of(log: Value) -> Value {
    json!({ "Tail": { "log": log, "lines": 10, "principal": "alice" } })
}

fn write(path: &Path, text: &str) {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    std::io::Write::write_all(&mut file, text.as_bytes()).unwrap();
}

/// The tail reads the previous run's file and the current one, an engine's
/// debug lines dropped, the manager's lines as they are.
#[test]
fn ow6a_a_tail_crosses_the_pipe() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("i.previous.log"), "0.00.001.000 I old\n");
    let debug = "0.00.001.000 D hidden\n0.00.002.000 I new\n";
    write(&dir.path().join("i.log"), debug);
    write(&dir.path().join("m.log"), "action=\"start\"\n");
    let frames = ask_in(
        "tail",
        dir.path(),
        &tail_of(json!({ "instance": "ab12cd34" })),
        1,
    );
    let texts: Vec<_> = frames[0]["lines"].as_array().unwrap().iter().collect();
    assert_eq!(texts.len(), 2, "{frames:?}");
    assert!(texts[0]["text"].as_str().unwrap().contains("old"));
    assert_eq!(texts[0]["time"], Value::Null);
    let frames = ask_in("tail-m", dir.path(), &tail_of(json!("manager")), 1);
    assert_eq!(frames[0]["lines"][0]["text"], "action=\"start\"");
}

#[test]
fn ow6a_a_log_with_no_file_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let frames = ask_in("none", dir.path(), &tail_of(json!("web")), 1);
    assert_eq!(frames, [json!({ "error": "log-unknown" })]);
    let follow = json!({ "Follow": { "log": "web", "principal": "alice" } });
    let frames = ask_in("none-f", dir.path(), &follow, 1);
    assert_eq!(frames, [json!({ "error": "log-unknown" })]);
}

/// From a cursor of another file: the new file's lines, said to be a restart.
#[test]
fn ow6a_a_follow_says_the_log_restarted() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("m.log"), "one\n");
    let follow = json!({ "Follow": { "log": "manager", "principal": "alice", "after": "7_9" } });
    let frames = ask_in("restart", dir.path(), &follow, 3);
    assert_eq!(frames[0], json!({ "heartbeat": true }));
    let restart = json!({ "lines": [], "cursor": null, "restarted": true });
    assert_eq!(frames[1], restart);
    assert_eq!(frames[2]["lines"][0]["text"], "one");
    // The cursor given out is one the next request may carry.
    let follow = json!({ "Follow": {
        "log": "manager", "principal": "alice", "after": frames[2]["cursor"]
    } });
    write(&dir.path().join("m.log"), "two\n");
    let frames = ask_in("resume", dir.path(), &follow, 2);
    assert_eq!(frames[1]["lines"][0]["text"], "two");
    assert_eq!(frames[1].get("restarted"), None);
}

/// The cursor is past every line of a read: only its last frame carries it.
#[test]
fn ow6a_the_last_frame_of_a_read_carries_the_cursor() {
    let mut shown = Shown {
        lines: vec!["x".to_string(); 201],
        cursor: "7_9".to_string(),
        restarted: true,
        gap: true,
    };
    let frames = shown_frames(&shown);
    let cursors: Vec<_> = frames.iter().map(|f| f["cursor"].clone()).collect();
    assert_eq!(
        cursors,
        [json!(null), json!(null), json!(null), json!("7_9")]
    );
    assert_eq!(frames[1], json!({ "gap": true }));
    shown.lines.clear();
    assert_eq!(shown_frames(&shown)[0]["cursor"], "7_9");
}

/// GW8f: the gateway's lines, each a JSON object with its moment, are shown
/// whole, the file it moved aside before its current one.
#[test]
fn gw8f_the_gateway_s_lines_are_shown_whole() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("private-ai-gateway.log");
    let line = |ms: u32| {
        format!(r#"{{"time":"2026-12-25T10:00:00Z","event":"request","ms":{ms},"outcome":"done"}}"#)
    };
    std::fs::write(previous_log(&file), line(1) + "\n").unwrap();
    std::fs::write(&file, line(2) + "\n").unwrap();
    let logs = FileLogs(move |_: &Log| Ok(file.clone()), None);
    let tail = logs.read_tail(&Log::Gateway, 10).unwrap();
    let shown: Vec<_> = tail.lines.into_iter().map(|(text, _)| text).collect();
    assert_eq!(shown, [line(1), line(2)]);
}

/// The files are the observer's to name: an id that is no id names none.
#[test]
fn ow6a_the_logs_paths() {
    let _no_config = pai_core::paths::no_machine_config();
    let manager = log_path(&Log::Manager).unwrap();
    assert!(manager.ends_with(r"logs\private-ai-manager.log"));
    let web = log_path(&Log::Web).unwrap();
    assert!(web.ends_with(r"web\private-ai-bff.log"));
    let gateway = log_path(&Log::Gateway).unwrap();
    assert!(gateway.ends_with(r"gateway\private-ai-gateway.log"));
    let bad = log_path(&Log::Instance(r"..\x".into()));
    assert_eq!(bad, Err(ObserverError::BadRequest));
}

/// Runs `test` with the data tree in a folder of its own and llama.cpp's
/// record naming one instance.
fn with_records(name: &str, test: impl FnOnce()) {
    let module = module_path!().split_once("::").unwrap().1;
    pai_core::isolated::isolated(&format!("{module}::{name}"), || {
        let root = tempfile::tempdir().unwrap();
        pai_core::paths::redirect_for_tests(root.path());
        record(Engine::LlamaCpp, "[a1b2c3d4]\n");
        test();
    });
}

fn record(engine: Engine, text: &str) {
    let config = pai_core::paths::engine_config_dir_of(engine);
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("instances.ini"), text).unwrap();
}

/// Each log as (engine, instance, file).
fn listed() -> Vec<(Engine, String, PathBuf)> {
    let logs = engine_logs().expect("the logs");
    logs.into_iter()
        .map(|l| (l.engine, l.instance, l.file))
        .collect()
}

fn of(engine: Engine, id: &str) -> (Engine, String, PathBuf) {
    let file = pai_core::paths::instance_log_of(engine, id).unwrap();
    (engine, id.to_string(), file)
}

#[test]
fn st2_the_speeds_are_read_from_both_engines_logs() {
    with_records("st2_the_speeds_are_read_from_both_engines_logs", || {
        record(Engine::Strata, "[22222222]\n");
        let logs = listed();
        assert_eq!(logs.len(), 2, "{logs:?}");
        assert!(logs.contains(&of(Engine::LlamaCpp, "a1b2c3d4")), "{logs:?}");
        assert!(logs.contains(&of(Engine::Strata, "22222222")), "{logs:?}");
    });
}

#[test]
fn st2_no_strata_record_leaves_llama_cpps_logs() {
    with_records("st2_no_strata_record_leaves_llama_cpps_logs", || {
        assert_eq!(listed(), [of(Engine::LlamaCpp, "a1b2c3d4")]);
    });
}

#[test]
fn st2_a_strata_record_that_cannot_be_read_is_a_failure() {
    with_records(
        "st2_a_strata_record_that_cannot_be_read_is_a_failure",
        || {
            let config = pai_core::paths::engine_config_dir_of(Engine::Strata);
            std::fs::create_dir_all(config.join("instances.ini")).unwrap();
            assert!(engine_logs().is_err());
        },
    );
}
/// A card is read at the sensors' own pace with no sysfs to ask first.
#[test]
fn ow3_a_card_s_sensors_are_read() {
    let read = CardReading {
        busy: Ok(900),
        temp: Ok(60),
        vram_temp: Err("temperature-no-source"),
    };
    let answer = read.clone();
    let mut sensors = Sensors::new(
        Arc::new(move |_, source| match source {
            Source::Card(_) => Reading::Card(answer.clone()),
            _ => Reading::Temp(Err("temperature-no-source")),
        }),
        Arc::new(|| Duration::ZERO),
    );
    let started = Instant::now();
    loop {
        let standing = sensors.step(Path::new(""), ["0000:03:00.0"].into_iter());
        if standing.cards[0].busy != Err(SENSOR_PENDING) {
            assert_eq!(standing.cards, [read]);
            return;
        }
        assert!(started.elapsed() < BOUND, "the read never ended");
        std::thread::yield_now();
    }
}

/// The whole of it on this machine: the readings, in the shape of the wire.
#[test]
fn ow3_the_production_sampler_reads_this_machine() {
    let sampler = Sampler::new("".into());
    sampler.step(SystemTime::now());
    let live = sampler.live();
    let total = live["sample"]["ram"]["total_mib"].as_u64();
    assert!(total.is_some_and(|mib| mib > 0), "{live}");
}
