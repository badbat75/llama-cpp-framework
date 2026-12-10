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
/// `ip:port`, never a host name. No section, no key: the default, what the
/// service listens at when the file is silent. A key with nothing after the
/// `=` is a value, and a value that is not an address is refused.
///
/// The error is the value as written, which is not a socket address: the
/// caller puts it in a message of its own, the service naming its key.
pub fn parse_listen(text: &str) -> Result<SocketAddr, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value = crate::ini::parse_sections(text)
        .into_iter()
        .filter(|s| s.id.eq_ignore_ascii_case("Bff"))
        .find_map(|s| s.keys.get("Listen").cloned());
    let Some(value) = value else {
        return Ok(DEFAULT_LISTEN);
    };
    value.parse().map_err(|_| value)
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
    /// service will not start on it either.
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
}
