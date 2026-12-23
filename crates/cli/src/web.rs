//! `pai web`: open the framework's web UI in the user's own browser, at the
//! address the service is configured for (ARCHITECTURE.md's GUI-removal
//! section, the decision "The Start Menu shortcut").
//!
//! The Start Menu shortcut and the user on a headless box both run this
//! command: it reads the service's address from the framework's `bff.ini` at
//! each click (`[Bff] Bind` and `Port` through `bff_cfg::parse_listen`, an
//! earlier `[Bff] Listen` when there is no `Bind`), so an administrator who
//! moves the service moves the shortcut with it. A wildcard host (`0.0.0.0`,
//! `[::]`) says which address the service answers on, not which one to open,
//! so it becomes loopback; any other host is opened as it is written, the
//! administrator having chosen it.
//!
//! The opener is the system's own handler (`xdg-open` on Linux,
//! `ShellExecuteW` on Windows), behind the [`Opener`] seam: no test starts a
//! browser.

use anyhow::{Context, Result};
use pai_core::bff_cfg;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// The system's handler for a URL, behind this seam: `open` asks it to show
/// `url`. The real one is `xdg-open` (Linux) or `ShellExecuteW` (Windows);
/// the tests record what they were given.
pub trait Opener {
    fn open(&self, url: &str) -> io::Result<()>;
}

/// The handler stand-in: every URL it was given, and whether it refuses (no
/// handler installed for a URL).
#[cfg(test)]
pub(crate) struct FakeOpener {
    urls: std::cell::RefCell<Vec<String>>,
    fails: bool,
}

#[cfg(test)]
impl FakeOpener {
    pub(crate) fn new() -> Self {
        Self {
            urls: std::cell::RefCell::new(Vec::new()),
            fails: false,
        }
    }
    pub(crate) fn failing() -> Self {
        Self {
            fails: true,
            ..Self::new()
        }
    }
    pub(crate) fn urls(&self) -> Vec<String> {
        self.urls.borrow().clone()
    }
    pub(crate) fn clear(&self) {
        self.urls.borrow_mut().clear();
    }
}

#[cfg(test)]
impl Opener for FakeOpener {
    fn open(&self, url: &str) -> io::Result<()> {
        self.urls.borrow_mut().push(url.to_string());
        if self.fails {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no handler for the URL",
            ));
        }
        Ok(())
    }
}

/// The address to open, from the one the service listens at: a wildcard host
/// becomes loopback, its port kept; every other host is kept as written.
pub fn openable_address(addr: SocketAddr) -> SocketAddr {
    let host = match addr.ip() {
        IpAddr::V4(v4) if v4.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(v6) if v6.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        host => host,
    };
    SocketAddr::new(host, addr.port())
}

/// The URL to open: `http://<address>/`, the address as the service's own
/// (`[::1]:8590` keeps its brackets, a wildcard host first becoming loopback).
pub fn web_url(addr: SocketAddr) -> String {
    format!("http://{}/", openable_address(addr))
}

/// The command's leg: the address of the service as its `bff.ini` has it (the
/// default when the file says nothing), opened with `opener`.
pub fn run_web_with(opener: &dyn Opener) -> Result<()> {
    let path = bff_cfg::config_path();
    let listen = match std::fs::read_to_string(&path) {
        Ok(text) => bff_cfg::parse_listen(&text).map_err(|value| {
            anyhow::anyhow!(pai_core::strings::fill(
                "web-bad-listen",
                &[&path.display(), &value]
            ))
        })?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => bff_cfg::DEFAULT_LISTEN,
        Err(e) => anyhow::bail!(pai_core::strings::fill(
            "web-unreadable-bff",
            &[&path.display(), &e]
        )),
    };
    let url = web_url(listen);
    opener.open(&url).with_context(|| url)?;
    Ok(())
}

/// `pai web`, with the system's own handler.
pub fn run_web() -> Result<()> {
    run_web_with(&system::SystemHandler)
}

/// The system's own handler, everywhere but Windows: `xdg-open` is the
/// desktop's opener for a URL, `open` is macOS's. Spawned and left: the handler
/// hands the URL to a browser, and the command has nothing to read back.
#[cfg(not(windows))]
mod system {
    use super::Opener;
    use std::io;

    pub(crate) struct SystemHandler;

    impl Opener for SystemHandler {
        fn open(&self, url: &str) -> io::Result<()> {
            let handler = if cfg!(target_os = "macos") {
                "open"
            } else {
                "xdg-open"
            };
            std::process::Command::new(handler)
                .arg(url)
                .spawn()
                .map(|_| ())
        }
    }
}

/// Windows: the shell's own open, which is what a browser registered as the
/// handler for `http` answers.
#[cfg(windows)]
mod system {
    use super::Opener;
    use std::io;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    pub(crate) struct SystemHandler;

    impl Opener for SystemHandler {
        fn open(&self, url: &str) -> io::Result<()> {
            let url = url
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<_>>();
            // SAFETY: a NUL-terminated URL held by a live vector, nulls for the
            // parts left to the shell's defaults (the verb is `open`).
            let ret = unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    url.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                )
            };
            // An answer above 32 is the launched thing's instance handle; at or
            // below it the answer is the Win32 error.
            if ret as isize > 32 {
                Ok(())
            } else {
                Err(io::Error::from_raw_os_error(ret as i32))
            }
        }
    }
}

/// E2E phase (an isolated test of `src/tests/mod.rs`): the URL `pai web`
/// opens is the address the framework's `bff.ini` names (`[Bff] Bind` and
/// `Port` through `bff_cfg::parse_listen`, an earlier `Listen` when there is
/// no `Bind`; this phase pins the `Listen` form), the default with no file,
/// and a wildcard host loopback with its own port.
#[cfg(test)]
pub(crate) fn web_open_e2e() {
    let dir = crate::paths::system_config_dir();
    std::fs::create_dir_all(&dir).expect("system config dir");
    let ini = dir.join("bff.ini");
    let opener = FakeOpener::new();

    let opened = || {
        opener.clear();
        run_web_with(&opener).expect("`pai web` opens");
        opener.urls()
    };

    // No file: the address the service uses when its file is silent.
    let _ = std::fs::remove_file(&ini);
    assert_eq!(opened(), ["http://127.0.0.1:8590/"], "no bff.ini");

    for (listen, wanted) in [
        ("127.0.0.1:9999", "http://127.0.0.1:9999/"),
        ("10.0.5.9:8590", "http://10.0.5.9:8590/"),
        ("0.0.0.0:9999", "http://127.0.0.1:9999/"),
    ] {
        std::fs::write(&ini, format!("[Bff]\nListen = {listen}\n")).expect("bff.ini");
        assert_eq!(opened(), [wanted], "Listen = {listen}");
    }

    // A wildcard IPv6 host: loopback, the same port, either family's loopback.
    std::fs::write(&ini, "[Bff]\nListen = [::]:9999\n").expect("bff.ini");
    let urls = opened();
    assert_eq!(urls.len(), 1, "{urls:?}");
    assert!(
        urls[0] == "http://127.0.0.1:9999/" || urls[0] == "http://[::1]:9999/",
        "[::]:9999 opens {} (loopback, same port)",
        urls[0]
    );

    // A `Listen` the service refuses to start on (nothing after the `=`, or not an
    // address) or a file that cannot be read is no reason to guess: `pai web`
    // fails, opens nothing and names bff.ini and the value in a cli.toml
    // sentence. PROPOSED key `web-bad-listen`: "{0} does not give an address the
    // service can listen on: Listen = {1}", {0} the path of bff.ini.
    for bad in ["", "nowhere", "localhost:8590"] {
        std::fs::write(&ini, format!("[Bff]\nListen = {bad}\n")).expect("bff.ini");
        opener.clear();
        let err = run_web_with(&opener).expect_err("a Listen that is no address fails");
        assert!(
            opener.urls().is_empty(),
            "Listen = {bad:?} opened {:?}",
            opener.urls()
        );
        let text = format!("{err:#}");
        assert!(
            text.contains(&ini.display().to_string()),
            "Listen = {bad:?}: the message names bff.ini's path: {text}"
        );
        assert_eq!(
            text,
            pai_core::strings::fill("web-bad-listen", &[&ini.display(), &bad]),
            "Listen = {bad:?}: the sentence is the strings file's"
        );
    }

    // A bff.ini that cannot be read (a directory in its place): the same failure.
    let _ = std::fs::remove_file(&ini);
    std::fs::create_dir(&ini).expect("a directory named bff.ini");
    opener.clear();
    let err = run_web_with(&opener).expect_err("an unreadable bff.ini fails");
    assert!(opener.urls().is_empty(), "nothing opened");
    assert!(
        format!("{err:#}").contains(&ini.display().to_string()),
        "the message names bff.ini's path: {err:#}"
    );
    std::fs::remove_dir(&ini).expect("remove the directory");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::gate_lint;
    use std::net::Ipv6Addr;

    /// The address written as the service's file writes it.
    fn addr(text: &str) -> SocketAddr {
        text.parse()
            .unwrap_or_else(|e| panic!("not an address: {text}: {e}"))
    }

    // (3) The URL is http, the address as the service has it, and the path is
    // the root: a bare host:port opens the UI's front page.
    #[test]
    fn gr2b3_the_url_is_http_over_the_address_at_its_root() {
        for (address, wanted) in [
            ("127.0.0.1:8590", "http://127.0.0.1:8590/"),
            ("10.0.5.9:8590", "http://10.0.5.9:8590/"),
            ("192.168.1.20:9999", "http://192.168.1.20:9999/"),
            ("[::1]:8590", "http://[::1]:8590/"),
        ] {
            assert_eq!(web_url(addr(address)), wanted, "{address}");
        }
    }

    // (3) A wildcard host says which address the service answers on, not which
    // one to open: it becomes loopback, and the port it was given stays.
    #[test]
    fn gr2b3_a_wildcard_host_becomes_loopback_with_the_same_port() {
        assert_eq!(
            web_url(addr("0.0.0.0:8590")),
            "http://127.0.0.1:8590/",
            "the IPv4 wildcard"
        );
        assert_eq!(
            web_url(addr("0.0.0.0:9999")),
            "http://127.0.0.1:9999/",
            "the port is the file's, not the default"
        );
        let v6 = web_url(SocketAddr::new(
            std::net::IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            9999,
        ));
        assert!(
            v6 == "http://127.0.0.1:9999/" || v6 == "http://[::1]:9999/",
            "the IPv6 wildcard opens {v6} (loopback, same port)"
        );
        assert!(
            !v6.contains("[::]"),
            "a wildcard host is never opened: {v6}"
        );
    }

    // (3) A handler that refuses is the command failing: the user asked for the
    // UI and did not get it, and a silent success would hide that.
    #[test]
    fn gr2b3_an_opener_failure_is_the_command_failing() {
        let _no_config = pai_core::paths::no_machine_config();
        let opener = FakeOpener::failing();
        assert!(
            run_web_with(&opener).is_err(),
            "no handler must not read as an opened UI"
        );
        assert_eq!(opener.urls().len(), 1, "the URL was asked for once");
    }

    // (3) `web` is a command of `pai`: the Start Menu shortcut runs
    // `pai.exe web`, so the word is the command's name.
    #[test]
    fn gr2b3_web_is_a_command_of_pai() {
        use clap::Parser;
        let cli = crate::cli::Cli::try_parse_from(["pai", "web"])
            .expect("pai web parses: there is no `web` command");
        let command = format!("{:?}", cli.command);
        assert!(command.starts_with("Web"), "the command is {command}");
    }

    // (3) The command reaches the real opener, and the real opener is the
    // system's own handler on each OS. Text check: no test opens a browser.
    #[test]
    fn gr2b3_the_web_command_opens_with_the_system_handler() {
        let cli = gate_lint::strip_comments(
            include_str!("cli.rs")
                .split("\n#[cfg(test)]\n")
                .next()
                .unwrap_or_default(),
        );
        let at = cli
            .find("Command::Web =>")
            .expect("`pai web` is not dispatched");
        let arm = &cli[at..at + 120];
        assert!(arm.contains("run_web("), "the arm is {arm}");

        let code = production_code();
        let body = fn_body(&code, "run_web");
        assert!(
            body.contains("run_web_with("),
            "`pai web` does not go through the opener seam"
        );
        assert!(code.contains("xdg-open"), "the Linux handler is xdg-open");
        assert!(
            code.contains("ShellExecuteW"),
            "the Windows handler is ShellExecuteW"
        );
    }

    // The module's own code, its tests left out: a test literal cannot satisfy
    // a text check.
    fn production_code() -> String {
        gate_lint::strip_comments(
            include_str!("web.rs")
                .split("\n#[cfg(test)]\nmod tests")
                .next()
                .unwrap_or_default(),
        )
    }

    // The body of the top-level `fn <name>` (a `pub fn` included, as
    // `gate_lint::fn_body` takes only a plain `fn`).
    fn fn_body(code: &str, name: &str) -> String {
        let at = ["\npub fn ", "\nfn "]
            .iter()
            .find_map(|head| code.find(&format!("{head}{name}(")))
            .unwrap_or_else(|| panic!("no top-level `{name}` in the source"));
        let rest = &code[at..];
        let open = rest.find('{').expect("no body");
        let mut depth = 0_i64;
        for (i, c) in rest.char_indices().skip(open) {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return rest[open + 1..i].to_string();
                    }
                }
                _ => {}
            }
        }
        panic!("unbalanced body for `{name}`");
    }

    // No text of the user's in the code: a word `pai web` shows goes in
    // cli.toml, keyed.
    #[test]
    fn gr2b3_the_module_prints_no_text_of_its_own() {
        let code = production_code();
        for print in ["println!(", "eprintln!("] {
            assert!(
                !code.contains(print),
                "`pai web` prints {print} inline, not through a cli.toml key"
            );
        }
    }
}
