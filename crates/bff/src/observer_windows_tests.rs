//! OW3: the observer's client over a named pipe of the test's own.

use super::*;
use pai_core::client::pipe::{pipe_owner, CLIENT_ACCESS};
use pai_core::client::timed_pipe::{Listener, TimedPipe};
use serde_json::json;
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;

pub(crate) const LONG: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(100);

/// A pipe of this account, and the account's SID as the pipe's owner.
pub(crate) fn bind(test: &str) -> (String, Listener, String) {
    let name = format!(r"\\.\pipe\pai-test-bff-{test}-{}", std::process::id());
    let mut listener = Listener::bind(&name, "D:(A;;GA;;;WD)").expect("bind");
    let file = std::fs::OpenOptions::new()
        .access_mode(CLIENT_ACCESS)
        .open(&name)
        .expect("open");
    let owner = pipe_owner(&file).expect("the owner");
    // That open took the first instance.
    drop(listener.accept(LONG).expect("the plain open"));
    (name, listener, owner)
}

/// What `converse` answers over a connected pipe whose server runs `serve`.
pub(crate) fn talk(
    test: &str,
    bound: Duration,
    serve: impl FnOnce(TimedPipe) + Send + 'static,
) -> (Result<(), ObserverError>, Vec<Value>) {
    let (name, mut listener, owner) = bind(test);
    let server = std::thread::spawn(move || serve(listener.accept(LONG).expect("accept")));
    let stream = TimedPipe::connect(&name, &owner, LONG).expect("connect");
    let mut frames = Vec::new();
    let answer = gather(
        stream,
        Instant::now() + bound,
        MAX_FRAMES,
        &json!({ "Live": { "principal": "alice" } }),
        |frame| {
            frames.push(frame);
            Ok(())
        },
    );
    server.join().unwrap();
    (answer, frames)
}

#[test]
fn ow3_the_observer_answers_over_its_pipe() {
    let (answer, frames) = talk("answer", LONG, |mut pipe| {
        let asked = read_frame(&mut pipe).expect("read").expect("a frame");
        let body =
            json!({ "asked": serde_json::from_slice::<Value>(&asked).unwrap(), "done": true });
        write_frame(&mut pipe, body.to_string().as_bytes()).expect("answer");
        pipe.finish();
    });
    assert!(answer.is_ok());
    assert_eq!(
        frames,
        [json!({ "asked": { "Live": { "principal": "alice" } }, "done": true })]
    );
}

/// The connect's own bound is long: the answer's is what ends the read.
#[test]
fn ow3_an_observer_that_never_answers_is_unavailable_within_the_bound() {
    let asked = Instant::now();
    let (answer, _) = talk("silent", SHORT, |mut pipe| {
        let _ = read_frame(&mut pipe);
        pipe.finish();
    });
    assert!(matches!(answer, Err(ObserverError::Unavailable)));
    assert!(asked.elapsed() < LONG / 2, "{:?}", asked.elapsed());
}

/// GW8e: each service's pipe is taken from that service's account alone.
#[test]
fn gw8e_each_pipe_has_its_own_service_as_owner() {
    use pai_core::client::timed_pipe::OBSERVER_SID;
    use pai_core::gateway_cfg::SERVICE_SID;
    assert_eq!(owner_of(crate::GATEWAY_SOCKET), SERVICE_SID);
    assert_eq!(owner_of(crate::OBSERVER_SOCKET), OBSERVER_SID);
}

/// Any local user may make a pipe of a free name: it is not the observer's.
#[test]
fn ow3_a_pipe_of_another_account_is_asked_nothing() {
    let (name, mut listener, _) = bind("foreign");
    let server = std::thread::spawn(move || {
        let mut pipe = listener.accept(LONG).expect("accept");
        pipe.read(&mut [0; 8]).expect("the client's close")
    });
    let answer = converse(Path::new(&name), LONG, MAX_FRAMES, &json!({}), |_| Ok(()));
    assert!(matches!(answer, Err(ObserverError::Unavailable)));
    assert_eq!(server.join().unwrap(), 0, "no byte was sent");
}
