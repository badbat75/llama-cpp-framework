//! What ends a service whose work ends only by failing.

use super::*;

/// The exit code of a service whose work is `run`, None when it is still
/// running after 5 s. As in a service, the control handler keeps a sender.
fn exit_of(
    run: impl FnOnce() -> std::io::Result<()> + Send + 'static,
    stop: bool,
) -> Option<ServiceExitCode> {
    let (tx, rx) = mpsc::channel();
    let handler = tx.clone();
    if stop {
        handler.send(End::Stop).unwrap();
    }
    let (done, exit) = mpsc::channel();
    std::thread::spawn(move || done.send(work_exit(tx, &rx, run)));
    let exit = exit.recv_timeout(Duration::from_secs(5)).ok();
    drop(handler);
    exit
}

#[test]
fn od1_work_that_panics_ends_the_service_as_failed() {
    let exit = exit_of(|| panic!("the work's own panic"), false);
    let exit = exit.expect("the service is still running after its work panicked");
    assert_ne!(exit, ServiceExitCode::NO_ERROR);
}

#[test]
fn od1_a_failure_is_the_exit_code_and_a_stop_is_clean() {
    let failed = exit_of(|| Err(std::io::Error::from_raw_os_error(5)), false);
    assert_eq!(failed, Some(ServiceExitCode::Win32(5)));
    let working = || {
        std::thread::park_timeout(Duration::from_secs(10));
        Ok(())
    };
    assert_eq!(exit_of(working, true), Some(ServiceExitCode::NO_ERROR));
}
