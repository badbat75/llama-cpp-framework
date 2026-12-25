//! The `pai-bff` executable as the service runs it. Every run gets its own
//! data root (`PRIVATE_AI_DATA_ROOT`, set on the child only, so no other test
//! races it): its `bff.ini` is `<root>/system-config/bff.ini`
//! (`paths::system_config_dir` under the redirect), never the real system
//! config. No run here binds the default port: a server run names a free
//! port in its `bff.ini` (loopback, and the wildcard for the off-loopback
//! run), every other run must exit before binding.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(60);

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_pai-bff"));
    c.args(args)
        .env("PRIVATE_AI_DATA_ROOT", root)
        .env(
            "DBUS_SYSTEM_BUS_ADDRESS",
            format!("unix:path={}", root.join("no-bus").display()),
        )
        // Not the repo: the page must come from the binary, not a file
        // beside the working directory.
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

/// `pai-bff <args>` that must exit on its own, killed after the deadline.
fn pai_bff(root: &Path, args: &[&str]) -> Run {
    let mut child = command(root, args).spawn().expect("spawn pai-bff");
    let deadline = Instant::now() + DEADLINE;
    while child.try_wait().expect("try_wait").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "pai-bff {}: still running after {DEADLINE:?} (serving instead of refusing?)",
                args.join(" ")
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().expect("pai-bff output");
    Run {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Where the bff reads its config under the redirect.
fn bff_ini(root: &Path) -> PathBuf {
    root.join("system-config").join("bff.ini")
}

fn write_bff_ini(root: &Path, listen: &str) -> PathBuf {
    let path = bff_ini(root);
    std::fs::create_dir_all(path.parent().expect("system-config")).expect("system-config");
    std::fs::write(&path, format!("[Bff]\nListen = {listen}\n")).expect("write bff.ini");
    path
}

/// A port free a moment ago on every interface.
fn free_wildcard_port() -> u16 {
    TcpListener::bind("0.0.0.0:0")
        .expect("bind an ephemeral port on every interface")
        .local_addr()
        .expect("local addr")
        .port()
}

/// A loopback port free a moment ago.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("bind an ephemeral port")
        .local_addr()
        .expect("local addr")
        .port()
}

/// A text printed by the binary came out of the strings file: no `{N}` left
/// unfilled and not a bare key (`strings::fill` gives the key back when it is
/// missing).
fn assert_filled(text: &str) {
    assert!(!text.contains("{0}"), "an unfilled placeholder: {text:?}");
    let first = text.trim().trim_start_matches("Error: ");
    assert!(
        first.contains(' '),
        "a sentence, not a bare strings key: {text:?}"
    );
}

/// The child killed and reaped when the test ends, pass or fail.
struct Serving(Child);

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// One HTTP/1.1 GET over a plain socket: (status line, headers, body).
fn get(addr: SocketAddr, path: &str) -> std::io::Result<(String, String, String)> {
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )?;
    let mut raw = String::new();
    s.read_to_string(&mut raw)?;
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let (status, headers) = head.split_once("\r\n").unwrap_or((head, ""));
    Ok((
        status.to_string(),
        headers.to_ascii_lowercase(),
        body.to_string(),
    ))
}

// ── Failure paths first ─────────────────────────────────────────────────

/// An unknown argument is a usage error (exit 2) naming it, before
/// anything binds.
#[test]
fn an_unknown_argument_is_a_usage_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let r = pai_bff(dir.path(), &["--bogus"]);
    assert_eq!(r.code, Some(2), "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("--bogus"), "{}", r.stderr);
    assert_filled(&r.stderr);
}

/// A `Listen` that is not an address stops the service with exit 1, a
/// message naming the value and the file, and nothing served.
#[test]
fn a_bad_listen_value_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_bff_ini(dir.path(), "not-an-address");
    let r = pai_bff(dir.path(), &[]);
    assert_eq!(r.code, Some(1), "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("not-an-address"), "{}", r.stderr);
    assert!(
        r.stderr.contains(&path.display().to_string()),
        "names {}: {}",
        path.display(),
        r.stderr
    );
    assert_filled(&r.stderr);
}

/// A port another process holds: exit 1 with the address named, not a
/// panic or a hang.
#[test]
fn a_port_in_use_is_reported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let holder = TcpListener::bind("127.0.0.1:0").expect("hold a port");
    let taken = holder.local_addr().expect("local addr").to_string();
    write_bff_ini(dir.path(), &taken);
    let r = pai_bff(dir.path(), &[]);
    drop(holder);
    assert_eq!(r.code, Some(1), "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains(&taken), "names {taken}: {}", r.stderr);
    assert!(!r.stderr.contains("panicked"), "{}", r.stderr);
    assert_filled(&r.stderr);
}

// ── What it does ────────────────────────────────────────────────────────

/// `--version` names the executable: `pai-bff <framework version>`.
#[test]
fn version_names_pai_bff() {
    let dir = tempfile::tempdir().expect("tempdir");
    let r = pai_bff(dir.path(), &["--version"]);
    assert_eq!(r.code, Some(0), "stderr: {}", r.stderr);
    assert_eq!(r.stdout, format!("pai-bff {}\n", env!("CARGO_PKG_VERSION")));
}

/// Started with a `bff.ini` naming a loopback port, it serves the router
/// there: the session gate's 401 of `/api/version` and the page at `/`, out of
/// the binary. The page is open; the reads are not.
#[test]
fn it_serves_on_the_configured_address() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (_child, addr) = serving(dir.path());
    let (status, headers, body) = get(addr, "/api/version").expect("GET /api/version");
    assert!(status.contains(" 401 "), "{status}\n{body}");
    assert!(
        headers.contains("content-type: application/json"),
        "{headers}"
    );
    assert!(!headers.contains("set-cookie"), "{headers}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(
        json,
        serde_json::json!({ "key": "session-required", "args": [] }),
        "{body}"
    );

    let (status, headers, body) = get(addr, "/").expect("GET /");
    assert!(status.contains(" 200 "), "{status}\n{body}");
    assert!(headers.contains("content-type: text/html"), "{headers}");
    assert!(body.to_ascii_lowercase().contains("</html>"), "{body}");

    let (status, _, _) = get(addr, "/no-such-page").expect("GET /no-such-page");
    assert!(status.contains(" 404 "), "{status}");
}

/// An address off loopback is the administrator's choice (`listen.rs`): with
/// `Listen = 0.0.0.0:<port>` the service binds every interface and serves, so
/// it answers on this machine's own address. Plain HTTP, no authentication
/// gate on the address; the session gate is the same here as on loopback.
#[test]
fn it_serves_on_a_wildcard_address() {
    let dir = tempfile::tempdir().expect("tempdir");
    let port = free_wildcard_port();
    write_bff_ini(dir.path(), &format!("0.0.0.0:{port}"));
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().expect("addr");
    let mut child = Serving(command(dir.path(), &[]).spawn().expect("spawn pai-bff"));

    let deadline = Instant::now() + DEADLINE;
    let (status, headers, body) = loop {
        if let Some(status) = child.0.try_wait().expect("try_wait") {
            let mut err = String::new();
            if let Some(mut e) = child.0.stderr.take() {
                let _ = e.read_to_string(&mut err);
            }
            panic!("pai-bff exited ({status}) instead of serving on 0.0.0.0:{port}: {err}");
        }
        match get(addr, "/api/version") {
            Ok(reply) => break reply,
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("nothing served on 0.0.0.0:{port} after {DEADLINE:?}: {e}"),
        }
    };
    assert!(status.contains(" 401 "), "{status}\n{body}");
    assert!(
        headers.contains("content-type: application/json"),
        "{headers}"
    );
    assert!(!headers.contains("set-cookie"), "{headers}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(
        json,
        serde_json::json!({ "key": "session-required", "args": [] }),
        "{body}"
    );

    let (status, headers, body) = get(addr, "/").expect("GET /");
    assert!(status.contains(" 200 "), "{status}\n{body}");
    assert!(headers.contains("content-type: text/html"), "{headers}");
}

// ── Stopping as a service ───────────────────────────────────────────────

/// A pai-bff serving on a free loopback port, once it answers
/// `/api/version` (so the signal reaches a running server, not one still
/// starting), and the address it serves on.
fn serving(root: &Path) -> (Serving, SocketAddr) {
    serving_from(root, &[], free_port)
}

/// `serving` with more environment, the ports taken from `pick`. A port is
/// picked, then released, before the child binds it: another process may take
/// it in between. The child then exits with "address in use" (10048 on
/// Windows) and is started again on the next port, a bounded number of times.
/// Any other exit fails at once with the child's own text.
fn serving_from(
    root: &Path,
    env: &[(&str, &str)],
    mut pick: impl FnMut() -> u16,
) -> (Serving, SocketAddr) {
    let mut last = String::new();
    for _ in 0..5 {
        let addr: SocketAddr = format!("127.0.0.1:{}", pick()).parse().expect("addr");
        write_bff_ini(root, &addr.to_string());
        let mut cmd = command(root, &[]);
        cmd.envs(env.iter().copied());
        let mut child = Serving(cmd.spawn().expect("spawn pai-bff"));
        let deadline = Instant::now() + DEADLINE;
        loop {
            if let Some(status) = child.0.try_wait().expect("try_wait") {
                last.clear();
                if let Some(mut e) = child.0.stderr.take() {
                    let _ = e.read_to_string(&mut last);
                }
                assert!(
                    last.contains("Address already in use") || last.contains("os error 10048"),
                    "pai-bff exited ({status}) instead of serving: {last}"
                );
                break;
            }
            match get(addr, "/api/version") {
                // A port's other holder may hang up without an HTTP answer.
                Ok(reply) if reply.0.starts_with("HTTP/") => return (child, addr),
                _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
                other => panic!("nothing served on {addr} after {DEADLINE:?}: {other:?}"),
            }
        }
    }
    panic!("pai-bff never started on a free port: {last}");
}

/// A port taken between the pick and the bind costs one more start, on the
/// next port.
#[test]
fn a_taken_port_is_retried_on_another() {
    let dir = tempfile::tempdir().expect("tempdir");
    let holder = TcpListener::bind("127.0.0.1:0").expect("hold a port");
    let held = holder.local_addr().expect("local addr").port();
    std::thread::spawn(move || holder.incoming().for_each(drop));
    let mut picked = 0;
    let (_child, addr) = serving_from(dir.path(), &[], || {
        picked += 1;
        if picked == 1 {
            held
        } else {
            free_port()
        }
    });
    assert_eq!(picked, 2);
    assert_ne!(addr.port(), held);
}

/// Sends `signal` (a `kill` name: TERM, INT) to the child and waits for it
/// to exit: (exit code, stderr). None as the code means a signal ended it,
/// not the program.
#[cfg(unix)]
fn stop_with(child: &mut Serving, signal: &str) -> (Option<i32>, String) {
    let pid = child.0.id().to_string();
    let sent = Command::new("kill")
        .args([&format!("-{signal}"), &pid])
        .status()
        .expect("run kill");
    assert!(sent.success(), "kill -{signal} {pid} failed");
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.0.try_wait().expect("try_wait") {
            break status;
        }
        if Instant::now() > deadline {
            panic!("pai-bff still running 10 s after SIG{signal}: no graceful stop");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut err = String::new();
    if let Some(mut e) = child.0.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    (status.code(), err)
}

/// systemd stops a unit with SIGTERM (systemd.kill(5) KillSignal=, SIGTERM
/// by default) and counts any exit other than 0 (or a SIGTERM death it
/// expects) as how it ended: pai-bff stops serving and exits 0 on it, with
/// nothing on stderr (axum's `with_graceful_shutdown`, on a tokio signal).
#[cfg(unix)]
#[test]
fn sigterm_stops_it_with_exit_code_0() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut child, _) = serving(dir.path());
    let (code, stderr) = stop_with(&mut child, "TERM");
    assert_eq!(
        code,
        Some(0),
        "ended by the signal, not by pai-bff: {stderr}"
    );
    assert!(stderr.trim().is_empty(), "{stderr}");
}

/// Ctrl-C in a terminal (SIGINT) stops it the same way.
#[cfg(unix)]
#[test]
fn ctrl_c_stops_it_with_exit_code_0() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut child, _) = serving(dir.path());
    let (code, stderr) = stop_with(&mut child, "INT");
    assert_eq!(
        code,
        Some(0),
        "ended by the signal, not by pai-bff: {stderr}"
    );
    assert!(stderr.trim().is_empty(), "{stderr}");
}

// ── The Windows service entry ───────────────────────────────────────────

/// `pai-bff service` is what the MSI's service runs: the entry that hands
/// the process to the Windows service dispatcher. Outside the SCM (any
/// other OS, or a console on Windows, where the dispatcher refuses at once)
/// it is a known command that cannot run: exit 1 with one filled error
/// line, never the usage error (2) and never serving. A free port is
/// configured, so a run that serves anyway never touches the default one.
#[test]
fn service_outside_the_service_manager_is_refused_without_serving() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_bff_ini(dir.path(), &format!("127.0.0.1:{}", free_port()));
    let r = pai_bff(dir.path(), &["service"]);
    assert_eq!(r.code, Some(1), "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.starts_with("Error: "), "{}", r.stderr);
    assert_filled(&r.stderr);
}

/// A service has no console: where the installer made the log's folder, its
/// messages go to the file there (OW6b), after the line of its start, so the
/// log of a service with nothing to report is not empty.
#[cfg(windows)]
#[test]
fn ow6b_the_service_s_messages_go_to_its_log() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_bff_ini(dir.path(), &format!("127.0.0.1:{}", free_port()));
    std::fs::create_dir(dir.path().join("web")).expect("web");
    let r = pai_bff(dir.path(), &["service"]);
    assert_eq!(r.code, Some(1), "stdout: {} stderr: {}", r.stdout, r.stderr);
    let log = std::fs::read_to_string(dir.path().join(r"web\private-ai-bff.log")).expect("the log");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    let (time, start) = lines[0].split_once(' ').expect("a time, then the words");
    assert!(time.len() == 20 && time.ends_with('Z'), "{log}");
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(start, format!("pai-bff {version} starts"));
    assert!(lines[1].starts_with("Error: "), "{log}");
    assert_eq!(r.stderr, "");
}

/// `service` takes nothing after it: anything more is a usage error naming
/// the extra argument.
#[test]
fn service_with_an_argument_is_a_usage_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_bff_ini(dir.path(), &format!("127.0.0.1:{}", free_port()));
    let r = pai_bff(dir.path(), &["service", "--bogus"]);
    assert_eq!(r.code, Some(2), "stdout: {} stderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("--bogus"), "{}", r.stderr);
    assert_filled(&r.stderr);
}

// ── The manager, under the test redirect ────────────────────────────────

/// Under `PRIVATE_AI_DATA_ROOT` the shipped router dials no manager, as
/// pai-app's `system_connect` does. With no session the gate answers the reads
/// before it reaches the manager at all: `/api/instances`, `/api/version` and
/// an instance's boot flag are 401 `{"key": "session-required", "args": []}`,
/// with no cookie. The child's system bus is a socket this test listens on, so
/// a bff that dials the bus anyway is caught by the accept, not hidden by a
/// missing socket.
#[cfg(unix)]
#[test]
fn reads_under_the_test_redirect_answer_before_the_manager() {
    use std::os::unix::net::UnixListener;
    let dir = tempfile::tempdir().expect("tempdir");
    let bus = dir.path().join("bus");
    let listener = UnixListener::bind(&bus).expect("listen on the fake bus");
    listener.set_nonblocking(true).expect("nonblocking");
    let bus = format!("unix:path={}", bus.display());
    let (_child, addr) = serving_from(dir.path(), &[("DBUS_SYSTEM_BUS_ADDRESS", &bus)], free_port);
    for (uri, (status, headers, body)) in [
        (
            "/api/instances",
            get(addr, "/api/instances").expect("GET /api/instances"),
        ),
        (
            "/api/version",
            get(addr, "/api/version").expect("GET /api/version"),
        ),
        (
            "/api/instances/default/boot",
            get(addr, "/api/instances/default/boot").expect("GET /api/instances/default/boot"),
        ),
    ] {
        assert!(status.contains(" 401 "), "GET {uri}: {status}\n{body}");
        assert!(
            headers.contains("content-type: application/json"),
            "GET {uri}: {headers}"
        );
        assert!(!headers.contains("set-cookie"), "GET {uri}: {headers}");
        let json: serde_json::Value = serde_json::from_str(&body).expect("a JSON body");
        assert_eq!(
            json,
            serde_json::json!({ "key": "session-required", "args": [] }),
            "GET {uri}: {body}"
        );
    }
    match listener.accept() {
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        Ok(_) => panic!("pai-bff dialed the system bus under the test redirect"),
        Err(e) => panic!("accept on the fake bus: {e}"),
    }
}

/// One HTTP/1.1 POST of a JSON body over a plain socket: (status line,
/// headers, body).
#[cfg(unix)]
fn post_json(
    addr: SocketAddr,
    path: &str,
    body: &str,
) -> std::io::Result<(String, String, String)> {
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        s,
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut raw = String::new();
    s.read_to_string(&mut raw)?;
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let (status, headers) = head.split_once("\r\n").unwrap_or((head, ""));
    Ok((
        status.to_string(),
        headers.to_ascii_lowercase(),
        body.to_string(),
    ))
}

/// The shipped router signs in over a real socket (the lockout reads the
/// client's address, which only the server's connection info gives), and
/// under `PRIVATE_AI_DATA_ROOT` its authenticator asks no real PAM or
/// LogonUser: 503 `{"key": "session-unavailable", "args": []}`, no cookie.
#[cfg(unix)]
#[test]
fn sign_in_under_the_test_redirect_is_unavailable() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut child, addr) = serving(dir.path());
    let r = post_json(
        addr,
        "/api/session",
        r#"{"username": "root", "password": "not-a-real-password"}"#,
    );
    let _ = child.0.kill();
    let (status, headers, body) = r.expect("POST /api/session");
    assert!(status.contains(" 503 "), "{status}\n{body}");
    assert!(!headers.contains("set-cookie"), "{headers}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(
        json,
        serde_json::json!({ "key": "session-unavailable", "args": [] }),
        "{body}"
    );
}
