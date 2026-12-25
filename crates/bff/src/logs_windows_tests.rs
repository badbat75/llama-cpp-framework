//! OW6: the log routes' reader over a named pipe of the test's own, and the
//! frames only a log file has.

use super::*;
use crate::observer::tests::{bind, talk, LONG};
use pai_core::client::pipe::{read_frame, write_frame};
use pai_core::client::timed_pipe::TimedPipe;

/// A quiet pipe is polled, and a frame that comes after some polls is whole.
#[test]
fn ow6a_a_follow_reads_the_frames_that_come_late() {
    let (name, mut listener, owner) = bind("follow");
    let server = std::thread::spawn(move || {
        let mut pipe = listener.accept(LONG).expect("accept");
        read_frame(&mut pipe).expect("read").expect("the request");
        for text in ["one", "two"] {
            std::thread::sleep(READER_POLL * 3);
            let body = json!({ "lines": [{ "text": text, "time": null }], "cursor": "7_9" });
            write_frame(&mut pipe, body.to_string().as_bytes()).expect("answer");
        }
        pipe.finish();
    });
    let stream = TimedPipe::connect(&name, &owner, LONG).expect("connect");
    let mut texts = Vec::new();
    let end = frames_of(
        stream,
        LONG,
        &json!({}),
        || true,
        |body| {
            if let ObserverFrame::Lines(lines, _) = parse_frame(&body) {
                texts.extend(lines.into_iter().map(|line| line.text));
            }
            texts.len() < 2
        },
    );
    assert!(end.is_none());
    server.join().unwrap();
    assert_eq!(texts, ["one", "two"]);
}

#[test]
fn ow6a_a_restart_and_a_gap_are_frames() {
    let restart = json!({ "lines": [], "cursor": null, "restarted": true });
    assert!(matches!(
        parse_frame(restart.to_string().as_bytes()),
        ObserverFrame::Restarted(lines, Value::Null) if lines.is_empty()
    ));
    let gap = parse_frame(json!({ "gap": true }).to_string().as_bytes());
    assert!(matches!(gap, ObserverFrame::Gap));
}

/// A log with no file, or one that cannot be read, is not a broken answer.
#[test]
fn ow6a_the_refusals_of_a_file() {
    let refused = |test: &str, key: &'static str| {
        talk(test, LONG, move |mut pipe| {
            let _ = read_frame(&mut pipe);
            write_frame(&mut pipe, json!({ "error": key }).to_string().as_bytes()).unwrap();
            pipe.finish();
        })
        .0
    };
    let unknown = refused("unknown", "log-unknown");
    assert!(matches!(unknown, Err(ObserverError::LogUnknown)));
    let unavailable = refused("unavailable", "log-unavailable");
    assert!(matches!(unavailable, Err(ObserverError::Unavailable)));
}
