//! OW3: one connection over a real pipe of the test's own, and the sensors of
//! cards that have no sysfs.

use super::*;
use crate::observer::sensors::{Reading, Sensors, Source};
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

/// The frames the request is answered with, up to the connection's end.
fn ask(test: &str, request: &Value) -> Vec<Value> {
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
        serve_pipe(pipe, &sampler, &Only("alice"), store.path());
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
    while !over(&frames) {
        let body = read_frame(&mut client).expect("read").expect("a frame");
        frames.push(serde_json::from_slice(&body).expect("json"));
    }
    drop(client);
    server.join().unwrap();
    frames
}

#[test]
fn ow3_the_live_sample_crosses_the_pipe() {
    let frames = ask("live", &json!({ "Live": { "principal": "alice" } }));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["sample"]["time"], 1_700_000_000);
    assert_eq!(frames[0]["sample"]["cpu"]["busy_permille"], 250);
}

#[test]
fn ow3_a_principal_outside_pai_is_refused() {
    let frames = ask("member", &json!({ "Live": { "principal": "bob" } }));
    assert_eq!(frames, [json!({ "error": "not-authorized" })]);
}

/// The bff reads the logs' files itself there.
#[test]
fn ow3_a_log_is_refused() {
    let tail = json!({ "Tail": { "log": "manager", "lines": 10, "principal": "alice" } });
    assert_eq!(ask("tail", &tail), [json!({ "error": "log-bad-request" })]);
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
