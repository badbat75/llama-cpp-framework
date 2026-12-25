use super::*;
use crate::client::pipe::{read_frame, write_frame};
use std::io::ErrorKind;
use std::time::Instant;

/// Everyone in, the owner this account's default.
const OPEN: &str = "D:(A;;GA;;;WD)";
const LONG: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(100);

fn name(test: &str) -> String {
    format!(r"\\.\pipe\pai-test-timed-{test}-{}", std::process::id())
}

/// The owner this account's pipes get.
fn owner(name: &str) -> String {
    use std::os::windows::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .access_mode(crate::client::pipe::CLIENT_ACCESS)
        .open(name)
        .expect("a plain open");
    crate::client::pipe::pipe_owner(&file).expect("the owner")
}

/// A connected pair on a pipe of its own.
fn pair(test: &str, server: Duration, client: Duration) -> (TimedPipe, TimedPipe) {
    let name = name(test);
    let mut listener = Listener::bind(&name, OPEN).expect("bind");
    let owner = owner(&name);
    // The plain open above took the first instance.
    drop(listener.accept(server).expect("the plain open"));
    let connect = {
        let name = name.clone();
        std::thread::spawn(move || TimedPipe::connect(&name, &owner, client))
    };
    let served = listener.accept(server).expect("accept");
    (served, connect.join().unwrap().expect("connect"))
}

/// Frames larger than the pipe's buffers cross both ways, and the last one is
/// read whole although the server has nothing more to do.
#[test]
fn frames_cross_and_the_last_is_not_lost() {
    let (mut served, mut client) = pair("frames", LONG, LONG);
    let big = vec![b'x'; 900_000];
    let answer = big.clone();
    let server = std::thread::spawn(move || {
        let asked = read_frame(&mut served).expect("read").expect("a frame");
        write_frame(&mut served, &answer).expect("write");
        served.finish();
        asked
    });
    write_frame(&mut client, b"ask").expect("ask");
    let got = read_frame(&mut client).expect("read").expect("a frame");
    assert!(got == big);
    drop(client);
    assert_eq!(server.join().unwrap(), b"ask");
}

#[test]
fn a_silent_peer_times_the_read_out_and_the_pipe_goes_on() {
    let (mut served, mut client) = pair("silent", SHORT, LONG);
    let asked = Instant::now();
    let error = served.read(&mut [0; 8]).expect_err("nothing was sent");
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    assert!(asked.elapsed() < LONG / 2);
    // The cancelled read takes nothing of what comes later.
    client.write_all(b"late").expect("write");
    served.set_bound(LONG);
    let mut got = [0; 4];
    served.read_exact(&mut got).expect("read");
    assert_eq!(&got, b"late");
}

#[test]
fn a_peer_that_reads_nothing_times_the_write_out() {
    let (mut served, _client) = pair("full", SHORT, LONG);
    let error = served
        .write_all(&vec![0; 8 << 20])
        .expect_err("nobody reads");
    assert_eq!(error.kind(), ErrorKind::TimedOut);
}

#[test]
fn a_closed_peer_ends_the_read() {
    let (mut served, client) = pair("closed", LONG, LONG);
    drop(client);
    assert_eq!(served.read(&mut [0; 8]).expect("the end"), 0);
}

#[test]
fn a_pipe_of_another_owner_is_refused() {
    let name = name("owner");
    let _listener = Listener::bind(&name, OPEN).expect("bind");
    let refused = TimedPipe::connect(&name, OBSERVER_SID, LONG).err();
    assert_eq!(
        refused.expect("not the observer's").kind(),
        ErrorKind::PermissionDenied
    );
}

#[test]
fn a_name_served_already_is_not_bound_again() {
    let name = name("twice");
    let _first = Listener::bind(&name, OPEN).expect("bind");
    assert!(Listener::bind(&name, OPEN).is_err());
}

#[test]
fn a_pipe_nobody_serves_is_not_found_at_once() {
    let error = TimedPipe::connect(&name("absent"), OBSERVER_SID, LONG).err();
    assert_eq!(error.expect("no pipe").kind(), ErrorKind::NotFound);
}

/// Every instance taken: the open waits for one, and no longer than its bound.
#[test]
fn a_busy_pipe_is_waited_for_within_the_bound() {
    let name = name("busy");
    let _listener = Listener::bind(&name, OPEN).expect("bind");
    let owner = owner(&name);
    let error = TimedPipe::connect(&name, &owner, SHORT).err();
    assert_eq!(error.expect("busy").kind(), ErrorKind::TimedOut);
}
