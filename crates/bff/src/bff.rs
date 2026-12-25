//! The `pai-bff` entry point.

use crate::listen::{self, ListenError};
use crate::serve::{self, ServeError};
use pai_core::strings;

/// Runs the service, returning the exit code. A failure prints one error
/// line on stderr.
pub fn main() -> i32 {
    strings::set_reader(strings::Reader::Cli);
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err((code, message)) => {
            eprintln!("{}", strings::fill("error-line", &[&message]));
            code
        }
    }
}

/// What `main` does, its failure as an exit code and a message.
fn run(args: &[String]) -> Result<i32, (i32, String)> {
    let service = args.first().is_some_and(|a| a == "service");
    if let Some(arg) = args.first() {
        if arg == "--version" && args.len() == 1 {
            let version = env!("CARGO_PKG_VERSION");
            println!("{}", strings::fill("bff-version", &[&version]));
            return Ok(0);
        }
        if !(service && args.len() == 1) {
            let known = arg == "--version" || service;
            let unknown = if known { &args[1] } else { arg };
            return Err((2, strings::fill("bff-unknown-argument", &[unknown])));
        }
    }
    #[cfg(not(windows))]
    if service {
        return Err((1, strings::t("bff-service-unavailable")));
    }
    // Before the config is read: its error is the one to find there. Where the
    // log cannot be opened the messages stay on standard error.
    #[cfg(windows)]
    if service && pai_core::service_log::redirect_stderr(&pai_core::paths::web_log()).is_ok() {
        let version = env!("CARGO_PKG_VERSION");
        eprintln!("{}", strings::fill("bff-starts", &[&now(), &version]));
    }
    let path = listen::config_path();
    let setting = listen::load_setting(&path).map_err(|e| {
        let text = match e {
            ListenError::Invalid(value) => {
                strings::fill("bff-listen-invalid", &[&value, &path.display()])
            }
            ListenError::Unreadable(detail) => {
                strings::fill("bff-config-unreadable", &[&path.display(), &detail])
            }
        };
        (1, text)
    })?;
    #[cfg(windows)]
    if service {
        use crate::serve::windows::{self, ServiceError};
        return match windows::run(setting) {
            Ok(()) => Ok(0),
            Err(ServiceError::NotAService) => Err((1, strings::t("bff-service-unavailable"))),
            Err(ServiceError::Dispatcher(e)) => Err((1, strings::fill("bff-serve-failed", &[&e]))),
        };
    }
    // BL4: a bind choice serves every address it resolves to, followed on
    // each re-read; a literal `Listen` is the one address it always was.
    let at = address(&setting);
    match setting {
        pai_core::bff_cfg::Setting::Listen(addr) => serve::serve(addr, serve::stop_signal()),
        pai_core::bff_cfg::Setting::Bind { bind, port } => {
            serve::serve_set(&bind, port, serve::machine_net(), serve::stop_signal())
        }
    }
    .map_err(|e| (1, failure(&e, &at)))?;
    Ok(0)
}

/// The time of a line in the service's log, which on Linux the journal gives.
#[cfg(windows)]
fn now() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| pai_core::file_log::utc_text(d.as_secs()))
        .unwrap_or_default()
}

/// The address or the bind choice of `setting`, as a failure names it.
pub(crate) fn address(setting: &pai_core::bff_cfg::Setting) -> String {
    match setting {
        pai_core::bff_cfg::Setting::Listen(addr) => addr.to_string(),
        pai_core::bff_cfg::Setting::Bind { bind, .. } => {
            pai_core::bind::canonical(bind).to_string()
        }
    }
}

/// Why serving at `at` failed.
fn failure(error: &ServeError, at: &str) -> String {
    match error {
        ServeError::Bind(e) => strings::fill("bff-bind-failed", &[&at, e]),
        ServeError::Key(e) => strings::fill("bff-revision-key-failed", &[e]),
        ServeError::Runtime(e) | ServeError::Serve(e) => strings::fill("bff-serve-failed", &[e]),
    }
}

/// The service's last line in its log, after serving at `at` ended as `outcome`.
#[cfg(windows)]
pub(crate) fn last_line(outcome: &Result<(), ServeError>, at: &str) -> String {
    match outcome {
        Ok(()) => strings::fill("bff-stopped", &[&now()]),
        Err(e) => strings::fill("error-line", &[&failure(e, at)]),
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::{last_line, ServeError};

    /// Only a clean end says "stopped": a failure says why, and nothing after.
    #[test]
    fn ow6b_the_service_s_last_line_tells_a_stop_from_a_failure() {
        let failed = Err(ServeError::Serve(std::io::Error::other("the socket broke")));
        assert_eq!(
            last_line(&failed, "127.0.0.1:1"),
            "Error: the service stopped serving: the socket broke"
        );
        let line = last_line(&Ok(()), "127.0.0.1:1");
        let (time, words) = line.split_once(' ').expect("a time, then the words");
        assert!(time.len() == 20 && time.ends_with('Z'), "{line}");
        assert_eq!(words, "pai-bff stopped");
    }
}
