//! The web service's own address: the one place it is parsed, so that the
//! manager, which judges a server address against it, reads the same value
//! the service itself listens at.
//!
//! The service owns its file (`bff.ini`, in the system config directory) and
//! reads it with a `load` of its own (`crates/bff/src/listen.rs`), which
//! parses through [`parse_listen`] and reports a file it cannot read, or a
//! `Listen` it cannot parse, as its own failure: `pai-bff`'s `ListenError`.
//! [`listen_at`] is the manager's read of that same file.
//! The manager asks the same questions: whose address is in use is the
//! service's address. Where there is no file, there is no answer, and the
//! default is the right one: the service uses it too. A file that cannot be
//! read, or a value that cannot be parsed, answers nothing: the service will
//! not start on that file, and no address can be claimed from it.

use std::net::SocketAddr;
use std::path::Path;

/// The web service's own name, the one the installer registers it under and the
/// manager names it by when an address it holds is refused.
pub const SERVICE_NAME: &str = "private-ai-bff";

/// The service SID of `NT SERVICE\private-ai-bff`, its account on Windows
/// (`sc showsid private-ai-bff`).
pub const SERVICE_SID: &str = "S-1-5-80-4088784262-1422927641-1363593751-33154763-2531830098";

/// The address the service listens at when the file says nothing: the loopback
/// port it was given. It stays 8590, not the new range's 23601: an install made
/// before the range has no `bff.ini` (or none with a `Listen`), so a change
/// would move it; only a first install writes the new port into the file. It
/// is a [`std::net::SocketAddr`], so a value read from the file and this one
/// are the same kind, and the default answers the same questions as a value
/// that is there.
pub const DEFAULT_LISTEN: SocketAddr = SocketAddr::V4(std::net::SocketAddrV4::new(
    std::net::Ipv4Addr::LOCALHOST,
    8590,
));

/// The address a first install writes into the file (the `Listen` the packages
/// ship in `bff.ini`): the loopback port of the new range. An empty
/// `web.listen` save writes it, judged and probed as that value
/// (ARCHITECTURE.md step 13f, "NS5 as designed on what NS4 built"). It is the
/// packages', the manager's, the bff's and `pai`'s one constant
/// (`xtask::common::INSTALL_LISTEN` reads it); [`DEFAULT_LISTEN`] stays what a
/// file with no line listens at, so an upgrade moves nothing.
pub const INSTALL_LISTEN: SocketAddr = SocketAddr::V4(std::net::SocketAddrV4::new(
    std::net::Ipv4Addr::LOCALHOST,
    23601,
));

/// The service's file: `bff.ini`, in the system config directory (it is the
/// service's own, so it stays there, not in the engine's tree).
pub fn config_path() -> std::path::PathBuf {
    crate::paths::system_config_dir().join("bff.ini")
}

/// The address an INI text sets: the `Listen` of its `[Bff]` section, an
/// `ip:port`, never a host name, or, when the section holds a `Bind`, the one
/// address the choice resolves to on the file's `Port` (BL2b D1: the
/// single-address reading `pai web` and the manager's port and address
/// judgments take; the service opens the choice's whole list ([`parse_bind`]
/// and [`crate::bind::resolve`]; [`listen_set_over`] gives the same list in
/// one call). No section, no key: the default, what the service listens at
/// when the file is silent. A key with nothing after the `=` is a value, and
/// a value that is not an address is refused.
///
/// The error is the value as written, which is not a socket address: the
/// caller puts it in a message of its own, the service naming its key.
pub fn parse_listen(text: &str) -> Result<SocketAddr, String> {
    parse_listen_given(text, None)
}

/// The address an INI text sets, the bind form resolved over `interfaces` (the
/// machine's list, as the judgement reads it) (BL2b D1).
pub fn parse_listen_over(
    text: &str,
    interfaces: &[crate::bind::Interface],
) -> Result<SocketAddr, String> {
    parse_listen_given(text, Some(interfaces))
}

/// The body of [`parse_listen`] and [`parse_listen_over`]: no list given, the
/// bind form's interface members resolve over the machine's own interfaces.
fn parse_listen_given(
    text: &str,
    given: Option<&[crate::bind::Interface]>,
) -> Result<SocketAddr, String> {
    match parse_bind(text)? {
        Setting::Listen(addr) => Ok(addr),
        Setting::Bind { bind, port } => {
            let interfaces: std::borrow::Cow<'_, [crate::bind::Interface]> = match given {
                Some(list) => std::borrow::Cow::Borrowed(list),
                None if crate::bind::names_interface(&bind) => {
                    std::borrow::Cow::Owned(crate::bind::machine_interfaces())
                }
                None => std::borrow::Cow::Borrowed(&[]),
            };
            Ok(SocketAddr::new(
                crate::bind::single_socket_ip(&bind, &interfaces),
                port,
            ))
        }
    }
}

/// The full resolved list the service opens, one socket per address (BL4): a
/// `Bind` choice on its `Port`, `localhost` both loopbacks, `all` the one
/// dual-stack wildcard, an interface its routable addresses; a file with no
/// `Bind` lists its `Listen` address alone. Fails closed: a choice that
/// resolves to no address lists nothing, never the wildcard. A `Bind` with
/// `Port` 0 is refused (each socket would take its own port).
pub fn listen_set_over(
    text: &str,
    interfaces: &[crate::bind::Interface],
) -> Result<Vec<SocketAddr>, String> {
    match parse_bind(text)? {
        Setting::Listen(addr) => Ok(vec![addr]),
        Setting::Bind { bind, port } => {
            if port == 0 {
                return Err("0".to_string());
            }
            Ok(crate::bind::resolve(&bind, interfaces)
                .into_iter()
                .map(|ip| SocketAddr::new(ip, port))
                .collect())
        }
    }
}

/// The address the service listens at, read from `path`: the value's, the
/// file's, or the default when there is no file. `None` when the file cannot
/// be read, or names no address: nothing can be judged from a file the service
/// itself refuses to start on.
pub fn listen_at(path: &Path) -> Option<SocketAddr> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_listen(&text).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(DEFAULT_LISTEN),
        Err(_) => None,
    }
}

/// The address the service listens at, at its own file.
pub fn listen() -> Option<SocketAddr> {
    listen_at(&config_path())
}

/// The folder of the version files of the installed packages, in the engine's
/// machine tree, beside the server config files the manager owns: on Linux
/// `/usr/share/private-ai/llama.cpp/versions`, on Windows the engine's
/// `<InstallDir>\share\versions` (the layout both OSes' packages write:
/// `xtask/src/common/components.rs`). `None` where the tree is not this
/// install's, the caller answering with no engine: a folder that is not there
/// is no version of anything, so it answers the same as an empty one.
pub fn versions_dir() -> Option<std::path::PathBuf> {
    engine_share_dir(&crate::paths::engine_config_dir())
}

/// The folder holding the links to the GPU runtimes llama.cpp was built with,
/// `None` where an install has none: anywhere but Linux, and under the test
/// redirect.
pub fn runtimes_dir() -> Option<std::path::PathBuf> {
    (cfg!(target_os = "linux") && crate::paths::data_root_override().is_none())
        .then(|| std::path::PathBuf::from("/usr/lib/private-ai/lib"))
}

/// The version files of `engine`'s package: on Linux `/usr/share/private-ai/<package>/versions`,
/// under the test redirect `<root>/versions/<package>`; on Windows llama.cpp's
/// install folder (`versions_dir`) and Strata's recorded one. `None` where the install
/// ships none.
pub fn versions_dir_of(engine: crate::engine::Engine) -> Option<std::path::PathBuf> {
    let package = engine.package();
    if let Some(root) = crate::paths::data_root_override() {
        return Some(root.join("versions").join(package));
    }
    #[cfg(target_os = "linux")]
    {
        Some(
            std::path::Path::new("/usr/share/private-ai")
                .join(package)
                .join("versions"),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        match engine {
            crate::engine::Engine::LlamaCpp => versions_dir(),
            crate::engine::Engine::Strata => crate::paths::strata_install_dir()
                .map(|install| crate::paths::windows_strata_versions_dir(&install)),
        }
    }
}

/// The engine's share folder, from its config folder: `versions` beside it on
/// Linux (the config folder is `/etc/llama.cpp`, and the share folder lives
/// under `/usr/share`), and `share\versions` under the engine's install
/// folder on Windows. `None` when the layout is neither: a tree build, where
/// the engine ships no version files.
#[cfg(target_os = "linux")]
fn engine_share_dir(config_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let share = std::path::Path::new("/usr/share/private-ai/llama.cpp");
    if config_dir == std::path::Path::new("/etc/llama.cpp") {
        Some(share.join("versions"))
    } else {
        None
    }
}

/// The Windows answer: the engine's install folder, the one its MSI registers,
/// is the root of `share\versions`.
#[cfg(target_os = "windows")]
fn engine_share_dir(_config_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    Some(
        crate::paths::engine_install_dir()?
            .join("share")
            .join("versions"),
    )
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn engine_share_dir(_config_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    None
}

/// What the service listens on, as its file gives it (BL1): a literal `Listen`
/// address, or a bind choice with its port (`Bind` and `Port`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Listen(SocketAddr),
    Bind { bind: crate::bind::Bind, port: u16 },
}

/// The listen setting of an INI text (BL1): `Bind` with `Port` when the `[Bff]`
/// section has `Bind` (its port: `Port`, else `Listen`'s, else the default),
/// `Listen` otherwise. The error is the value as written.
pub fn parse_bind(text: &str) -> Result<Setting, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let section = crate::ini::parse_sections(text)
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case("Bff"));
    let Some(section) = section else {
        return Ok(Setting::Listen(DEFAULT_LISTEN));
    };
    let keys = &section.keys;
    let bind = match keys.get("Bind") {
        Some(value) => Some(crate::bind::parse(value).map_err(|_| value.clone())?),
        None => None,
    };
    match bind {
        Some(bind) => {
            let port = if let Some(port) = keys.get("Port") {
                port.parse::<u16>().map_err(|_| port.clone())?
            } else if let Some(listen) = keys.get("Listen") {
                listen
                    .parse::<SocketAddr>()
                    .map_err(|_| listen.clone())?
                    .port()
            } else {
                DEFAULT_LISTEN.port()
            };
            Ok(Setting::Bind { bind, port })
        }
        None => match keys.get("Listen") {
            Some(value) => Ok(Setting::Listen(value.parse().map_err(|_| value.clone())?)),
            None => Ok(Setting::Listen(DEFAULT_LISTEN)),
        },
    }
}

/// The `[Hf] ClientId` of an INI text: `None` when blank or absent, the value
/// when it is a client id, `Err` with the value as written otherwise.
pub fn hf_client_id(text: &str) -> Result<Option<String>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value = crate::ini::parse_sections(text)
        .into_iter()
        .filter(|s| s.id.eq_ignore_ascii_case("Hf"))
        .find_map(|s| s.keys.get("ClientId").cloned());
    match value {
        None => Ok(None),
        Some(v) if v.is_empty() => Ok(None),
        Some(v) if crate::hf_account::is_client_id(&v) => Ok(Some(v)),
        Some(v) => Err(v),
    }
}

/// The session's idle limit in minutes (`[Bff] SessionIdle`): the default and
/// the range.
pub const SESSION_IDLE: u32 = 30;
pub const SESSION_IDLE_MIN: u32 = 15;
pub const SESSION_IDLE_MAX: u32 = 1440;

/// The `[Bff] SessionIdle` of an INI text, `Err` with the value as written
/// when it is refused (the caller then takes [`SESSION_IDLE`]).
pub fn session_idle(text: &str) -> Result<u32, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value = crate::ini::parse_sections(text)
        .into_iter()
        .filter(|s| s.id.eq_ignore_ascii_case("Bff"))
        .find_map(|s| s.keys.get("SessionIdle").cloned());
    match value {
        None => Ok(SESSION_IDLE),
        Some(v) if v.is_empty() => Ok(SESSION_IDLE),
        Some(v) => match v.parse() {
            Ok(n) if (SESSION_IDLE_MIN..=SESSION_IDLE_MAX).contains(&n) => Ok(n),
            _ => Err(v),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that is really absent is the default address: with no file the
    /// service listens at the default, so the default is the right answer. The
    /// file itself missing and a directory of the path missing are the same
    /// "no such file".
    #[test]
    fn no_file_is_the_default_address() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(
            listen_at(&dir.path().join("bff.ini")),
            Some(DEFAULT_LISTEN),
            "no bff.ini: the service is on the default address"
        );
        assert_eq!(
            listen_at(&dir.path().join("gone").join("bff.ini")),
            Some(DEFAULT_LISTEN),
            "a directory of the path is missing: the same answer"
        );
    }

    /// A file that cannot be read holds no address, the service answering by
    /// not starting: `crates/bff/src/listen.rs` reports the same file as its
    /// own `Unreadable` failure, so the manager, which reads through here,
    /// claims nothing for it. The file is a directory.
    #[test]
    fn a_file_that_cannot_be_read_holds_no_address() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bff.ini");
        std::fs::create_dir(&path).expect("a directory where the file should be");
        assert_eq!(
            listen_at(&path),
            None,
            "a directory is no file to read: no address"
        );
    }

    /// The same for a path whose parent is a regular file: the read fails
    /// because a component of it is no directory, and `Path::exists` is false
    /// for such a path, so "no file, so the default" is the wrong reading: the
    /// service will not start on it either. Unix only: Windows answers "path not
    /// found" there, as for a file that is not there.
    #[cfg(unix)]
    #[test]
    fn a_path_under_a_regular_file_holds_no_address() {
        let dir = tempfile::tempdir().expect("tempdir");
        let blocker = dir.path().join("config");
        std::fs::write(&blocker, "[Bff]\nListen = 127.0.0.1:8590\n").expect("regular file");
        let path = blocker.join("bff.ini");
        assert!(
            !path.exists(),
            "fixture: the reader takes this path as no file"
        );
        assert_eq!(
            listen_at(&path),
            None,
            "a path through a regular file is unreadable, not absent"
        );
    }

    /// The folder of the version files the engine's package writes (the layout
    /// `xtask/src/common/components.rs` ships: `versions/<package>`): the
    /// packaged folder on Linux, and no folder at all for a tree build, whose
    /// engine ships no version files. The service reads nothing then, which is
    /// the same answer as a host with no engine: no version.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_versions_folder_is_the_engines_share_folder() {
        assert_eq!(
            engine_share_dir(std::path::Path::new("/etc/llama.cpp")),
            Some(std::path::PathBuf::from(
                "/usr/share/private-ai/llama.cpp/versions"
            )),
            "the folder the deb and the rpm write is the folder the service reads"
        );
        assert_eq!(
            engine_share_dir(std::path::Path::new("/tmp/redirected/engine-config")),
            None,
            "a redirected config tree is no install: the service reads no folder"
        );
    }

    /// M5a: a blank or absent `[Hf] ClientId` is unset (no client id is sent),
    /// not a malformed value.
    #[test]
    fn hf_client_id_blank_or_absent_is_unset() {
        assert_eq!(
            hf_client_id("[Bff]\nListen = 127.0.0.1:8590\n"),
            Ok(None),
            "no [Hf] section: unset"
        );
        assert_eq!(hf_client_id("[Hf]\nClientId =\n"), Ok(None), "blank: unset");
    }

    /// M5a: a `ClientId` outside `[A-Za-z0-9-]{1,64}` is refused, the value as
    /// written in the error.
    #[test]
    fn hf_client_id_outside_its_pattern_is_refused() {
        let long = "a".repeat(65);
        for bad in ["abc_123", "a b", "a.b", long.as_str()] {
            assert!(
                hf_client_id(&format!("[Hf]\nClientId = {bad}\n")).is_err(),
                "client id {bad:?} must be refused"
            );
        }
    }

    /// M5a: a well-formed `[Hf] ClientId` is read as written.
    #[test]
    fn hf_client_id_reads_the_value() {
        assert_eq!(
            hf_client_id("[Hf]\nClientId = abc-123\n"),
            Ok(Some("abc-123".to_string()))
        );
    }

    /// NS5a: the web service keeps its default address, 127.0.0.1:8590, for an
    /// install with no file (an upgrade must not move it).
    #[test]
    fn default_listen_stays_the_loopback_port_8590() {
        assert_eq!(
            DEFAULT_LISTEN,
            "127.0.0.1:8590".parse::<SocketAddr>().expect("an address"),
            "NS5a 7: DEFAULT_LISTEN is still 8590"
        );
    }

    /// NS5a: the address a first install writes, the loopback port of the new range.
    #[test]
    fn install_listen_is_the_loopback_port_23601_of_the_new_range() {
        assert_eq!(
            INSTALL_LISTEN,
            "127.0.0.1:23601".parse::<SocketAddr>().expect("an address"),
            "NS5a 7: INSTALL_LISTEN is 127.0.0.1:23601"
        );
    }

    // BL1: the bff's `Bind` and `Port`, beside `Listen`.
    use crate::bind::{Bind, Member};

    /// BL1: a `Bind` the grammar refuses is refused with the value as written.
    #[test]
    fn bl1_bff_bind_with_a_bad_value_is_refused_as_written() {
        assert_eq!(
            parse_bind("[Bff]\nBind = all, eno1\n"),
            Err("all, eno1".to_string()),
            "all covers every interface: it takes no other member"
        );
    }

    /// BL1: `Port` is the port of `Bind`.
    #[test]
    fn bl1_bff_bind_takes_the_port_it_names() {
        assert_eq!(
            parse_bind("[Bff]\nBind = localhost\nPort = 23611\n"),
            Ok(Setting::Bind {
                bind: Bind::Members(vec![Member::Localhost]),
                port: 23611,
            }),
        );
    }

    /// BL1: a `Bind` with no `Port` and no `Listen` takes the default port, 8590.
    #[test]
    fn bl1_bff_bind_without_a_port_takes_the_default_port() {
        assert_eq!(
            parse_bind("[Bff]\nBind = localhost\n"),
            Ok(Setting::Bind {
                bind: Bind::Members(vec![Member::Localhost]),
                port: 8590,
            }),
        );
    }

    /// BL1: a `Bind` with no `Port` takes the port of the `Listen` beside it.
    #[test]
    fn bl1_bff_bind_without_a_port_takes_listens_port() {
        assert_eq!(
            parse_bind("[Bff]\nListen = 127.0.0.1:9000\nBind = localhost\n"),
            Ok(Setting::Bind {
                bind: Bind::Members(vec![Member::Localhost]),
                port: 9000,
            }),
        );
    }

    /// BL1: with `Bind` present, `Listen` is not the setting: `Bind` and `Port` win.
    #[test]
    fn bl1_bff_bind_wins_over_listen() {
        assert_eq!(
            parse_bind("[Bff]\nListen = 127.0.0.1:9000\nBind = localhost\nPort = 23611\n"),
            Ok(Setting::Bind {
                bind: Bind::Members(vec![Member::Localhost]),
                port: 23611,
            }),
        );
    }

    /// BL1: with no `Bind`, `Listen` is still read as the literal address.
    #[test]
    fn bl1_bff_listen_alone_is_still_read() {
        assert_eq!(
            parse_bind("[Bff]\nListen = 127.0.0.1:9000\n"),
            Ok(Setting::Listen(
                "127.0.0.1:9000".parse().expect("an address")
            )),
        );
    }

    /// BL1 guard: a `Port` that is not a port is refused with the value as written.
    #[test]
    fn bl1_bff_an_invalid_port_is_refused_as_written() {
        assert_eq!(
            parse_bind("[Bff]\nBind = localhost\nPort = abc\n"),
            Err("abc".to_string()),
        );
        assert_eq!(
            parse_bind("[Bff]\nBind = localhost\nPort = 70000\n"),
            Err("70000".to_string()),
        );
    }

    /// BL1 guard: a file with no `[Bff]` section listens at the default address,
    /// whatever other sections say.
    #[test]
    fn bl1_bff_no_bff_section_is_the_default_listen() {
        assert_eq!(
            parse_bind("[Gateway]\nListen = 127.0.0.1:8591\nBind = all\n"),
            Ok(Setting::Listen(DEFAULT_LISTEN)),
        );
    }

    /// The interface list of the reader tests: `eno1` with an IPv6 global and
    /// link-local beside its IPv4, `wlan0` with an IPv4 only.
    fn machine() -> Vec<crate::bind::Interface> {
        vec![
            crate::bind::Interface {
                name: "eno1".into(),
                addrs: vec![
                    "fe80::1".parse().expect("v6"),
                    "192.168.1.10".parse().expect("v4"),
                    "2001:db8::10".parse().expect("v6"),
                ],
            },
            crate::bind::Interface {
                name: "wlan0".into(),
                addrs: vec!["192.168.2.5".parse().expect("v4")],
            },
        ]
    }

    /// BL2b D1: a bind-form file with no `Listen` gives its port as `Port`, the
    /// IP the choice resolves to: `localhost` the loopback IPv4.
    #[test]
    fn bl2b_d1_parse_listen_reads_localhost_on_the_port() {
        assert_eq!(
            parse_listen("[Bff]\nBind = localhost\nPort = 23601\n"),
            Ok("127.0.0.1:23601".parse().expect("address")),
            "BL2b D1: localhost is 127.0.0.1 on Port"
        );
    }

    /// BL2b D1: `all` reads as the IPv4 wildcard on `Port`.
    #[test]
    fn bl2b_d1_parse_listen_reads_all_as_the_wildcard_on_the_port() {
        assert_eq!(
            parse_listen("[Bff]\nBind = all\nPort = 23601\n"),
            Ok("0.0.0.0:23601".parse().expect("address")),
            "BL2b D1: all is 0.0.0.0 on Port"
        );
    }

    /// BL2b D1: an interface reads as its first IPv4 address, the first named
    /// interface that holds one, on `Port`; the IPv6 addresses are not the IP.
    #[test]
    fn bl2b_d1_parse_listen_over_reads_the_first_ipv4_of_the_first_named_interface() {
        assert_eq!(
            parse_listen_over("[Bff]\nBind = wlan0, eno1\nPort = 23601\n", &machine()),
            Ok("192.168.2.5:23601".parse().expect("address")),
            "BL2b D1: wlan0 is named first, its IPv4 is the address"
        );
    }

    /// BL2b D1: an interface that holds no IPv4 address reads as 127.0.0.1 on
    /// `Port` (the pinned choice: the port is what a bind-form file's reader
    /// must not lose, and the loopback is the one address it may claim).
    #[test]
    fn bl2b_d1_parse_listen_over_an_interface_with_no_ipv4_reads_loopback_on_the_port() {
        let v6_only = vec![crate::bind::Interface {
            name: "eno1".into(),
            addrs: vec!["2001:db8::10".parse().expect("v6")],
        }];
        assert_eq!(
            parse_listen_over("[Bff]\nBind = eno1\nPort = 23601\n", &v6_only),
            Ok("127.0.0.1:23601".parse().expect("address")),
            "BL2b D1: no IPv4 resolves: loopback on Port"
        );
    }

    /// BL2b D1: `listen_at` reads the bind form of a file on disk the same way.
    #[test]
    fn bl2b_d1_listen_at_reads_a_bind_form_file_on_its_port() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bff.ini");
        std::fs::write(&path, "[Bff]\nBind = localhost\nPort = 23601\n").expect("seed");
        assert_eq!(
            listen_at(&path),
            Some("127.0.0.1:23601".parse().expect("address")),
            "BL2b D1: the file's Port, not the default port"
        );
    }

    /// BL2b D1 (guard, green today): a file with only `Listen` reads as it did.
    #[test]
    fn bl2b_d1_a_file_with_only_listen_reads_as_before() {
        assert_eq!(
            parse_listen("[Bff]\nListen = 10.0.0.5:9000\n"),
            Ok("10.0.0.5:9000".parse().expect("address")),
            "BL2b D1: the literal form is unchanged"
        );
    }

    /// The machine of the BL4 reader tests: `lo` with both loopbacks, `eno1`
    /// with a link-local IPv6 beside its IPv4 and its global IPv6.
    fn loopback_machine() -> Vec<crate::bind::Interface> {
        vec![
            crate::bind::Interface {
                name: "lo".into(),
                addrs: vec!["127.0.0.1".parse().expect("v4"), "::1".parse().expect("v6")],
            },
            crate::bind::Interface {
                name: "eno1".into(),
                addrs: vec![
                    "fe80::1".parse().expect("v6"),
                    "192.168.1.10".parse().expect("v4"),
                    "2001:db8::10".parse().expect("v6"),
                ],
            },
        ]
    }

    /// BL4 1: `localhost` gives both loopbacks, each on the choice's port, one
    /// socket for each.
    #[test]
    fn bl4_1_localhost_lists_both_loopbacks_on_the_port() {
        assert_eq!(
            listen_set_over(
                "[Bff]\nBind = localhost\nPort = 23611\n",
                &loopback_machine()
            ),
            Ok(vec![
                "127.0.0.1:23611".parse().expect("address"),
                "[::1]:23611".parse().expect("address"),
            ]),
        );
    }

    /// BL4 1: `all` is the one dual-stack wildcard `[::]` on a machine with IPv6.
    #[test]
    fn bl4_1_all_lists_the_dual_stack_wildcard() {
        assert_eq!(
            listen_set_over("[Bff]\nBind = all\nPort = 23611\n", &loopback_machine()),
            Ok(vec!["[::]:23611".parse().expect("address")]),
        );
    }

    /// BL4 1: an interface lists its IPv4 and its routable IPv6, never the
    /// link-local `fe80::1` (it needs a zone the URLs cannot carry).
    #[test]
    fn bl4_1_an_interface_lists_its_routable_addresses_only() {
        assert_eq!(
            listen_set_over("[Bff]\nBind = eno1\nPort = 23611\n", &loopback_machine()),
            Ok(vec![
                "192.168.1.10:23611".parse().expect("address"),
                "[2001:db8::10]:23611".parse().expect("address"),
            ]),
        );
    }

    /// BL4 1, fails closed: a name the machine does not hold lists nothing, so
    /// no socket opens and the wildcard is never the fallback.
    #[test]
    fn bl4_1_an_unknown_interface_lists_nothing_never_the_wildcard() {
        assert_eq!(
            listen_set_over("[Bff]\nBind = wlan9\nPort = 23611\n", &loopback_machine()),
            Ok(vec![]),
        );
    }

    /// BL4 1: a file with no `Bind` lists its `Listen` address alone.
    #[test]
    fn bl4_1_a_listen_alone_lists_its_one_address() {
        assert_eq!(
            listen_set_over("[Bff]\nListen = 10.0.0.5:9000\n", &loopback_machine()),
            Ok(vec!["10.0.0.5:9000".parse().expect("address")]),
        );
    }

    /// BL4 1 (assumption, from PLAN 13f's leftovers "port 0 refused"): a choice
    /// with port 0 is refused, because each socket would take its own port.
    #[test]
    fn bl4_1_a_bind_on_port_zero_is_refused() {
        assert_eq!(
            listen_set_over("[Bff]\nBind = localhost\nPort = 0\n", &loopback_machine()),
            Err("0".to_string()),
        );
    }

    /// ST1: `[Bff] SessionIdle`, whole minutes: no line or a blank one is the
    /// default, a number from 15 to 1440 is itself, anything else is refused
    /// with the value as written.
    #[test]
    fn st1_session_idle_reads_the_line() {
        let cases: [(&str, Result<u32, &str>); 10] = [
            ("[Bff]\nPort = 1\n", Ok(30)),
            ("[Bff]\nSessionIdle =\n", Ok(30)),
            ("[Bff]\nSessionIdle = 15\n", Ok(15)),
            ("[Bff]\nSessionIdle = 1440\n", Ok(1440)),
            ("\u{feff}[Bff]\nSessionIdle = 45\n", Ok(45)),
            ("[Other]\nSessionIdle = 45\n", Ok(30)),
            ("[Bff]\nSessionIdle = 14\n", Err("14")),
            ("[Bff]\nSessionIdle = 1441\n", Err("1441")),
            ("[Bff]\nSessionIdle = 0\n", Err("0")),
            ("[Bff]\nSessionIdle = never\n", Err("never")),
        ];
        for (text, want) in cases {
            assert_eq!(session_idle(text), want.map_err(str::to_string), "{text:?}");
        }
    }
}
