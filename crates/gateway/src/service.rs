//! GW8c (ARCHITECTURE.md, "The gateway on Windows (GW8)"): what the gateway
//! needs as a Windows service: a log file whose lines carry their moment, which
//! the journal adds on Linux, and the wait for an address that is not there yet
//! at boot.

use pai_core::file_log::{utc_text, FileLog};
use std::io;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use crate::LogSink;

/// How long a start waits for an address no interface holds yet, and how often
/// it looks.
const ADDRESS_WAIT: Duration = Duration::from_secs(60);
const ADDRESS_LOOK: Duration = Duration::from_secs(1);

/// The service's log: each line in the file, its moment first.
pub struct FileSink(FileLog);

impl FileSink {
    pub fn new(path: PathBuf) -> Self {
        Self(FileLog::new(path))
    }
}

impl LogSink for FileSink {
    fn line(&self, line: &str) {
        let secs = UNIX_EPOCH.elapsed().map_or(0, |since| since.as_secs());
        self.0.append(&stamped(line, secs));
    }
}

/// `line`, a JSON object of the log, with its `time` before the rest.
fn stamped(line: &str, secs: u64) -> String {
    match (line.strip_prefix('{'), utc_text(secs)) {
        (Some(rest), Some(time)) => format!("{{\"time\":\"{time}\",{rest}"),
        _ => line.to_string(),
    }
}

/// Waits until the addresses of the `gateway.ini` at `path` can be opened, or
/// `stopped` answers true. A file that cannot be read or is refused waits for
/// nothing: the serve tells it.
pub fn await_addresses(path: &std::path::Path, stopped: impl FnMut() -> bool) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let open = || {
        let interfaces = pai_core::bind::machine_interfaces();
        let set = pai_core::gateway_cfg::listen_set_over(&text, &interfaces).unwrap_or_default();
        set.iter()
            .try_for_each(|at| pai_core::bind::open_listeners(&[at.ip()], at.port()).map(drop))
    };
    await_address(open, std::thread::sleep, stopped);
}

/// Asks `open` until the address is there: while its error says that no
/// interface holds it, for [`ADDRESS_WAIT`] at most and until `stopped`. What
/// the last try found is for the serve to tell.
fn await_address(
    mut open: impl FnMut() -> io::Result<()>,
    mut pause: impl FnMut(Duration),
    mut stopped: impl FnMut() -> bool,
) {
    let mut waited = Duration::ZERO;
    while waited < ADDRESS_WAIT
        && !stopped()
        && open().is_err_and(|e| e.kind() == io::ErrorKind::AddrNotAvailable)
    {
        pause(ADDRESS_LOOK);
        waited += ADDRESS_LOOK;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gw8c_a_line_carries_its_moment_first() {
        let line = r#"{"event":"request","ms":3}"#;
        assert_eq!(
            stamped(line, 1_798_000_000),
            r#"{"time":"2026-12-23T04:26:40Z","event":"request","ms":3}"#
        );
    }

    #[test]
    fn gw8c_the_file_holds_whole_json_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gateway.log");
        let sink = FileSink::new(path.clone());
        sink.line(r#"{"event":"one"}"#);
        sink.line(r#"{"event":"two"}"#);
        let text = std::fs::read_to_string(path).unwrap();
        let events: Vec<_> = text
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .inspect(|line| assert!(line["time"].is_string(), "{line}"))
            .map(|line| line["event"].clone())
            .collect();
        assert_eq!(events, ["one", "two"]);
    }

    /// The tries it makes and the time it waits when `answers` come in turn, the
    /// last one for ever.
    fn waited(answers: &[Option<io::ErrorKind>]) -> (usize, Duration) {
        let (mut tries, mut slept) = (0, Duration::ZERO);
        let open = || {
            let answer = answers[tries.min(answers.len() - 1)];
            tries += 1;
            answer.map_or(Ok(()), |kind| Err(kind.into()))
        };
        await_address(open, |pause| slept += pause, || false);
        (tries, slept)
    }

    #[test]
    fn gw10_a_stop_ends_the_wait() {
        let slept = std::cell::Cell::new(Duration::ZERO);
        await_address(
            || Err(io::ErrorKind::AddrNotAvailable.into()),
            |pause| slept.set(slept.get() + pause),
            || slept.get() >= ADDRESS_LOOK * 3,
        );
        assert_eq!(slept.get(), ADDRESS_LOOK * 3);
    }

    #[test]
    fn gw8c_an_address_not_there_yet_is_waited_for() {
        let missing = Some(io::ErrorKind::AddrNotAvailable);
        assert_eq!(waited(&[None]), (1, Duration::ZERO));
        assert_eq!(waited(&[missing, missing, None]), (3, ADDRESS_LOOK * 2));
        // A port somebody holds is no address to wait for.
        assert_eq!(waited(&[Some(io::ErrorKind::AddrInUse)]).0, 1);
        assert_eq!(waited(&[missing]).1, ADDRESS_WAIT);
    }
}
