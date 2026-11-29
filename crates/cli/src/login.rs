//! The start-at-login entries the configurator left behind, which `pai` removes
//! at each start (ARCHITECTURE.md "Removing pai-config", the decision "Start-at
//! login entries left behind").
//!
//! The release stops shipping the configurator, so an entry that starts it
//! launches nothing (or an old copy) at every login. `pai` removes the entries
//! it can see, and only those naming the configurator's exe: an entry naming
//! any other command, `pai` among them, is the user's own and stays.
//!
//! - **Linux**: the XDG autostart entry of the running user,
//!   `$XDG_CONFIG_HOME/autostart/org.privateai.Config.desktop`, with the
//!   spec's `~/.config` default when the variable is unset or relative.
//! - **Windows**: the per-user Run value `org.privateai.Config`, the one
//!   Task Manager's Startup panel edits. The registry sits behind the
//!   [`RunValue`] seam, so the decision is testable without a registry.
//!
//! Nothing here can stop the command: a missing entry, an unreadable one, and
//! a removal that fails are all silent, because the entry is a leftover and not
//! a state the command acts on.

use std::io;
use std::path::{Path, PathBuf};

/// The autostart entry's file name: the configurator's app id, as the entry was
/// written (freedesktop.org Desktop Application Autostart Specification).
const ENTRY_NAME: &str = "org.privateai.Config.desktop";

/// The per-user Run value the configurator wrote, and the one `pai` removes.
const RUN_VALUE: &str = "org.privateai.Config";

/// The configurator's exe, its extension left off: the name is what an entry
/// names, on both OSes.
const GUI_EXE_STEM: &str = "pai-config";

/// The per-user Run key, behind this seam: `read` answers the value's command
/// line (`None` when there is no value), `delete` removes the value. The
/// Windows leg is the registry itself; the tests answer through a fake, since
/// no test writes a real HKCU.
pub trait RunValue {
    fn read(&self, value: &str) -> Option<String>;
    fn delete(&self, value: &str) -> io::Result<()>;
}

/// The name of the exe a command line runs: its first token, a `\` or `/`
/// separated basename with a `.exe` left off. The token is the exe, so its
/// name decides; a name merely CONTAINING another (`pai-config-gtk`) is a
/// different program. Both separators are read, because a Windows command line
/// is decided here on every OS.
fn exe_name(command: &str) -> Option<&str> {
    let command = command.trim_start();
    let token = match command.strip_prefix('"') {
        // A quoted exe path: a `\` escapes the next character, so a `"` inside
        // the path does not close the quote. An unclosed quote is the token.
        Some(rest) => {
            let mut end = rest.len();
            let mut escaped = false;
            for (i, c) in rest.char_indices() {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    end = i;
                    break;
                }
            }
            &rest[..end]
        }
        None => command.split_whitespace().next()?,
    };
    let base = token.rsplit(['/', '\\']).next()?;
    let stem = match base.rfind('.') {
        Some(dot) if base[dot..].eq_ignore_ascii_case(".exe") => &base[..dot],
        _ => base,
    };
    (!stem.is_empty()).then_some(stem)
}

/// Whether a command line runs the configurator.
fn command_runs_gui(command: &str) -> bool {
    exe_name(command).is_some_and(|name| name.eq_ignore_ascii_case(GUI_EXE_STEM))
}

/// The value of the first `key=` line of an entry's text, as the desktop reads
/// one.
fn entry_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then_some(v.trim())
    })
}

/// Whether a Linux autostart entry's text names the configurator: its `Exec`
/// line's first word is the configurator's exe. Only the `Exec` counts: an
/// entry naming it in its `Name` or `Comment` and running something else is
/// not the configurator's.
pub fn entry_names_gui(text: &str) -> bool {
    entry_value(text, "Exec").is_some_and(command_runs_gui)
}

/// Whether a Windows Run value's command line names the configurator's exe.
pub fn run_value_names_gui(command: &str) -> bool {
    command_runs_gui(command)
}

/// Where the running user's autostart entry is: `xdg` (`$XDG_CONFIG_HOME`)
/// when it names an absolute path, else `<home>/.config`, both followed by
/// `autostart/org.privateai.Config.desktop`. Pure, so the XDG rules are
/// testable without a process environment of one's own.
pub fn autostart_entry_path(xdg: Option<&Path>, home: &Path) -> PathBuf {
    let config = match xdg {
        // The spec ignores a value that is not an absolute path.
        Some(xdg) if xdg.is_absolute() => xdg.to_path_buf(),
        _ => home.join(".config"),
    };
    config.join("autostart").join(ENTRY_NAME)
}

/// Remove the autostart entry at `path` when it names the configurator:
/// `true` when the file is gone. Infallible by shape: a missing, unreadable
/// or unremovable entry answers `false` and says nothing.
pub fn remove_stale_autostart_at(path: &Path) -> bool {
    let names_gui = std::fs::read_to_string(path).is_ok_and(|text| entry_names_gui(&text));
    names_gui && std::fs::remove_file(path).is_ok()
}

/// Remove the running user's autostart entry, at the path the environment
/// gives (see [`autostart_entry_path`]). `true` when it was removed.
pub fn remove_stale_autostart() -> bool {
    let xdg = std::env::var_os("XDG_CONFIG_HOME");
    remove_stale_autostart_at(&autostart_entry_path(
        xdg.as_deref().map(Path::new),
        &crate::paths::home_dir(),
    ))
}

/// Remove the Run value `org.privateai.Config` of `reg` when it names the
/// configurator: `true` when it is gone. A removal that fails answers
/// `false`: the error is dropped, the command goes on.
pub fn remove_stale_run_entry(reg: &dyn RunValue) -> bool {
    let names_gui = reg
        .read(RUN_VALUE)
        .is_some_and(|command| run_value_names_gui(&command));
    names_gui && reg.delete(RUN_VALUE).is_ok()
}

/// What every start of `pai` does to the login entries it can see: the
/// autostart file, and on Windows the HKCU Run value. Silent, and it never
/// fails: there is no answer to give the user about an entry that is not there.
pub fn remove_stale_login_entries() {
    #[cfg(target_os = "linux")]
    remove_stale_autostart();
    #[cfg(windows)]
    remove_stale_run_entry(&hkcu::HkcuRun);
}

/// The Windows leg: the per-user Run key, the seam's real side. Linux has no
/// registry, so this is compiled only there.
#[cfg(windows)]
mod hkcu {
    use super::{io, RunValue};
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ,
    };

    /// The key Task Manager's Startup panel edits.
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    /// The per-user Run key.
    pub(crate) struct HkcuRun;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The `REG_SZ` value `value`, or `None` when there is none. Two calls:
    /// size the buffer, then read.
    fn read(value: &str) -> Option<String> {
        let (sub, name) = (wide(RUN_KEY), wide(value));
        let mut kind: u32 = 0;
        let mut byte_len: u32 = 0;
        // SAFETY: NUL-terminated names, live locals, a buffer of `byte_len` bytes.
        unsafe {
            if RegGetValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                &mut kind,
                std::ptr::null_mut(),
                &mut byte_len,
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let mut buf: Vec<u16> = vec![0; byte_len as usize / 2 + 1];
            if RegGetValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                &mut kind,
                buf.as_mut_ptr().cast(),
                &mut byte_len,
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let mut text = String::from_utf16_lossy(&buf[..byte_len as usize / 2]);
            while text.ends_with('\0') {
                text.pop();
            }
            Some(text)
        }
    }

    /// Remove `value`; an absent one is a success, as the goal state is what
    /// was asked for.
    fn delete(value: &str) -> io::Result<()> {
        let (sub, name) = (wide(RUN_KEY), wide(value));
        // SAFETY: NUL-terminated names.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), name.as_ptr()) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            other => Err(io::Error::from_raw_os_error(other as i32)),
        }
    }

    impl RunValue for HkcuRun {
        fn read(&self, value: &str) -> Option<String> {
            read(value)
        }
        fn delete(&self, value: &str) -> io::Result<()> {
            delete(value)
        }
    }
}

/// E2E phase (an isolated test of `src/tests/mod.rs`): at a redirected tree, a
/// stale autostart entry naming the configurator goes, and every entry naming
/// another command stays byte for byte. The phase pins where the entry is read
/// (the `$XDG_CONFIG_HOME` one when that is set, `~/.config` otherwise) and
/// that a tree with no entry is left with none.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn login_entries_e2e() {
    let home = crate::paths::home_dir();
    let xdg = home.join("xdg-config");

    let gui = "[Desktop Entry]\nType=Application\nName=Private AI Framework\n\
               Exec=\"/usr/bin/pai-config\" gui --minimized\nIcon=org.privateai.Config\n\
               Terminal=false\nX-GNOME-Autostart-enabled=true\n";
    let web = "[Desktop Entry]\nType=Application\nName=Private AI web UI\n\
               Exec=\"/usr/bin/pai\" web\nTerminal=false\n";
    let other = "[Desktop Entry]\nType=Application\nName=Text Editor\n\
                 Exec=/usr/bin/gedit\nTerminal=false\n";
    let fixtures = [
        ("org.privateai.Config.desktop", gui),
        ("org.privateai.Web.desktop", web),
        ("org.gnome.gedit.desktop", other),
    ];
    let dirs = [
        xdg.join("autostart"),
        home.join(".config").join("autostart"),
    ];
    for dir in dirs.iter() {
        std::fs::create_dir_all(dir).expect("autostart dir");
        for (name, text) in fixtures {
            std::fs::write(dir.join(name), text).expect("fixture entry");
        }
    }
    let kept = |dir: &std::path::Path, name: &str| std::fs::read_to_string(dir.join(name)).ok();

    // `$XDG_CONFIG_HOME` names the entry that runs: the file there goes, the
    // same-named file under `~/.config` (not the running user's entry) stays.
    std::env::set_var("XDG_CONFIG_HOME", &xdg);
    remove_stale_login_entries();
    assert!(
        !dirs[0].join("org.privateai.Config.desktop").exists(),
        "the entry naming the configurator is gone: {}",
        dirs[0].display()
    );
    for (dir, names) in [(&dirs[0], &fixtures[1..]), (&dirs[1], &fixtures[..])] {
        for (name, text) in names {
            assert_eq!(
                kept(dir, name).as_deref(),
                Some(*text),
                "{name} in {}",
                dir.display()
            );
        }
    }

    // Without the variable: the spec's default, `~/.config`.
    std::env::remove_var("XDG_CONFIG_HOME");
    remove_stale_login_entries();
    assert!(
        !dirs[1].join("org.privateai.Config.desktop").exists(),
        "the entry under `~/.config` goes when the variable is unset: {}",
        dirs[1].display()
    );
    for (name, text) in &fixtures[1..] {
        assert_eq!(kept(&dirs[1], name).as_deref(), Some(*text), "{name}");
    }

    // Nothing there at all: the start is silent, and creates no entry.
    for dir in dirs.iter() {
        for (name, _) in fixtures {
            let _ = std::fs::remove_file(dir.join(name));
        }
    }
    remove_stale_login_entries();
    for dir in dirs.iter() {
        assert_eq!(
            std::fs::read_dir(dir).expect("autostart dir").count(),
            0,
            "no entry: nothing written at {}",
            dir.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::gate_lint;
    use std::cell::{Cell, RefCell};

    /// The entry the configurator wrote on Linux, and the stale one a dev build
    /// left: both name `/…/pai-config`, one quoted, one not.
    const GUI_ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Private AI Framework\n\
        Exec=\"/usr/bin/pai-config\" gui --minimized\nIcon=org.privateai.Config\n\
        Terminal=false\nX-GNOME-Autostart-enabled=true\n";
    /// The entry this release's own shortcut writes: `pai web`, not the
    /// configurator.
    const WEB_ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Private AI web UI\n\
        Exec=\"/usr/bin/pai\" web\nTerminal=false\n";

    /// The registry stand-in: one value, and what it was asked to read and
    /// delete. `delete_fails` stands for a key the user's profile will not
    /// write.
    struct FakeReg {
        value: RefCell<Option<String>>,
        reads: RefCell<Vec<String>>,
        deletes: RefCell<Vec<String>>,
        delete_fails: Cell<bool>,
    }

    impl FakeReg {
        fn with(value: &str) -> Self {
            Self {
                value: RefCell::new(Some(value.to_string())),
                reads: RefCell::new(Vec::new()),
                deletes: RefCell::new(Vec::new()),
                delete_fails: Cell::new(false),
            }
        }
        fn empty() -> Self {
            Self {
                value: RefCell::new(None),
                reads: RefCell::new(Vec::new()),
                deletes: RefCell::new(Vec::new()),
                delete_fails: Cell::new(false),
            }
        }
        fn refusing(value: &str) -> Self {
            Self {
                delete_fails: Cell::new(true),
                ..Self::with(value)
            }
        }
        fn stored(&self) -> Option<String> {
            self.value.borrow().clone()
        }
        /// `(read, deleted)`: the value names it was asked for, in order.
        fn asked(&self) -> (Vec<String>, Vec<String>) {
            (self.reads.take(), self.deletes.take())
        }
    }

    impl RunValue for FakeReg {
        fn read(&self, value: &str) -> Option<String> {
            self.reads.borrow_mut().push(value.to_string());
            self.value.borrow().clone()
        }
        fn delete(&self, value: &str) -> io::Result<()> {
            self.deletes.borrow_mut().push(value.to_string());
            if self.delete_fails.get() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the key cannot be written",
                ));
            }
            self.value.replace(None);
            Ok(())
        }
    }

    // (1) An autostart entry is a stale configurator entry when its Exec line is
    // the configurator's exe, and not when it runs anything else, `pai` among
    // them. The name is the exe's own: an exe merely containing it is another.
    #[test]
    fn gr2b1_only_an_exec_naming_pai_config_names_the_configurator() {
        assert!(entry_names_gui(GUI_ENTRY), "the installed entry");
        assert!(
            entry_names_gui("[Desktop Entry]\nExec=\"/home/dev/tree/debug/pai-config\" gui\n"),
            "a dev build's entry"
        );
        assert!(
            entry_names_gui("[Desktop Entry]\nExec=/usr/bin/pai-config gui\n"),
            "an unquoted Exec"
        );
        for kept in [
            WEB_ENTRY,
            "[Desktop Entry]\nExec=/usr/bin/xdg-open https://example.com\n",
            "[Desktop Entry]\nExec=/opt/pai-config-tools/launcher\n",
            "[Desktop Entry]\nExec=/opt/bin/pai-config-gtk\n",
            "[Desktop Entry]\nName=pai-config\nComment=pai-config\nExec=\"/usr/bin/pai\" web\n",
            "[Desktop Entry]\nType=Application\nName=pai-config\n",
            "",
        ] {
            assert!(!entry_names_gui(kept), "kept: {kept}");
        }
    }

    // (1) The entry is the running user's, under $XDG_CONFIG_HOME when that
    // names an absolute path: the XDG spec ignores an empty or relative value,
    // and the default is `~/.config`.
    #[test]
    fn gr2b1_the_autostart_path_follows_an_absolute_xdg_config_home() {
        let home = Path::new("/home/dev");
        let wanted =
            |base: &str| PathBuf::from(format!("{base}/autostart/org.privateai.Config.desktop"));
        assert_eq!(
            autostart_entry_path(Some(Path::new("/home/dev/xdg")), home),
            wanted("/home/dev/xdg"),
            "the variable names an absolute path"
        );
        assert_eq!(
            autostart_entry_path(None, home),
            wanted("/home/dev/.config"),
            "unset: the spec's default"
        );
        for ignored in ["", "relative/config", "."] {
            assert_eq!(
                autostart_entry_path(Some(Path::new(ignored)), home),
                wanted("/home/dev/.config"),
                "the spec ignores {ignored:?}"
            );
        }
    }

    // (1) The file naming the configurator is removed, and nothing else in its
    // directory is touched.
    #[test]
    fn gr2b1_an_entry_naming_pai_config_is_removed_and_its_neighbours_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("org.privateai.Config.desktop");
        let neighbour = dir.path().join("org.gnome.gedit.desktop");
        std::fs::write(&path, GUI_ENTRY).expect("gui entry");
        std::fs::write(&neighbour, "[Desktop Entry]\nExec=/usr/bin/gedit\n").expect("neighbour");
        assert!(
            remove_stale_autostart_at(&path),
            "the entry naming the configurator is removed"
        );
        assert!(!path.exists(), "the file is gone");
        assert!(neighbour.is_file(), "the neighbour is untouched");
        assert_eq!(std::fs::read_dir(dir.path()).expect("dir").count(), 1);
    }

    // (1) A file naming any other command is kept byte for byte, including one
    // naming `pai` itself, which this release's shortcut writes.
    #[test]
    fn gr2b1_an_entry_naming_anything_else_is_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("org.privateai.Config.desktop");
        for text in [
            WEB_ENTRY,
            "[Desktop Entry]\nExec=/opt/bin/pai-config-gtk gui\n",
            "[Desktop Entry]\nName=pai-config\nExec=\"/usr/bin/pai\" web\n",
        ] {
            std::fs::write(&path, text).expect("entry");
            assert!(!remove_stale_autostart_at(&path), "nothing removed: {text}");
            assert_eq!(
                std::fs::read_to_string(&path).expect("entry"),
                text,
                "{text}"
            );
        }
    }

    // (1) No entry at all: silent, nothing created.
    #[test]
    fn gr2b1_a_missing_entry_is_silent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir
            .path()
            .join("autostart")
            .join("org.privateai.Config.desktop");
        assert!(
            !remove_stale_autostart_at(&path),
            "nothing to remove is not a failure"
        );
        assert!(!path.exists(), "no entry is created");
    }

    // (1) The entry cannot be removed (its directory is read only): the start
    // goes on with no word and no failure, and the entry stays.
    #[cfg(target_os = "linux")]
    #[test]
    fn gr2b1_a_failed_removal_is_silent() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("org.privateai.Config.desktop");
        std::fs::write(&path, GUI_ENTRY).expect("entry");
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555))
            .expect("chmod dir");
        if std::fs::remove_file(&path).is_ok() {
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755))
                .expect("chmod back");
            eprintln!("skipped: running as root, a mode-555 directory is still writable");
            return;
        }
        // The directory stays read only across the call; the guard puts it back
        // afterwards, panic or not, so the tempdir can be cleaned.
        struct Writable<'a>(&'a std::path::Path);
        impl Drop for Writable<'_> {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let _writable = Writable(dir.path());
        assert!(
            !remove_stale_autostart_at(&path),
            "a removal that fails removes nothing"
        );
        assert!(path.exists(), "the entry stays");
        drop(_writable);
        assert_eq!(std::fs::read_to_string(&path).expect("entry"), GUI_ENTRY);
    }

    // (1) The removal happens at every start, before the command is run.
    #[test]
    fn gr2b1_pai_removes_the_login_entry_at_each_start() {
        let main = gate_lint::strip_comments(include_str!("main.rs"));
        assert!(
            main.contains("remove_stale_login_entries("),
            "main.rs never removes the stale login entry, so the entry survives every start"
        );
    }

    // (2) The Run value naming the configurator is removed, and the seam is
    // asked for the one value the configurator wrote.
    #[test]
    fn gr2b2_a_run_value_naming_pai_config_is_removed() {
        let gui = r#""C:\Program Files\private-ai\bin\pai-config.exe" gui --minimized"#;
        let reg = FakeReg::with(gui);
        assert!(
            remove_stale_run_entry(&reg),
            "the value naming the configurator"
        );
        assert_eq!(reg.stored(), None, "the value is gone");
        assert_eq!(
            reg.asked(),
            (
                vec!["org.privateai.Config".to_string()],
                vec!["org.privateai.Config".to_string()]
            ),
            "the configurator's own value, by name"
        );
    }

    // (2) A Run value naming any other command is kept, `pai web` (this
    // release's own shortcut) above all.
    #[test]
    fn gr2b2_a_run_value_naming_anything_else_is_kept() {
        for kept in [
            r#""C:\Program Files\private-ai\bin\pai.exe" web"#,
            r#""C:\Tools\my-pai-config\launch.exe" gui"#,
            r#""C:\Windows\System32\notepad.exe""#,
        ] {
            let reg = FakeReg::with(kept);
            assert!(!remove_stale_run_entry(&reg), "kept: {kept}");
            assert_eq!(reg.stored().as_deref(), Some(kept), "kept: {kept}");
            assert_eq!(
                reg.asked().1,
                Vec::<String>::new(),
                "nothing deleted: {kept}"
            );
        }
    }

    // (2) No Run value: silent, nothing asked for.
    #[test]
    fn gr2b2_a_missing_run_value_is_silent() {
        let reg = FakeReg::empty();
        assert!(!remove_stale_run_entry(&reg), "no value is not a failure");
        assert_eq!(reg.stored(), None);
        assert_eq!(reg.asked().1, Vec::<String>::new(), "nothing deleted");
    }

    // (2) The value cannot be deleted: the error is dropped, the command goes
    // on, and the value stays.
    #[test]
    fn gr2b2_a_failed_run_value_removal_is_silent() {
        let gui = r#""C:\Program Files\private-ai\bin\pai-config.exe" gui"#;
        let reg = FakeReg::refusing(gui);
        assert!(
            !remove_stale_run_entry(&reg),
            "a deletion that fails removes nothing"
        );
        assert_eq!(reg.stored().as_deref(), Some(gui), "the value stays");
    }

    // (2) The Windows leg is the registry itself, compiled only there, on the
    // HKCU Run key, and the start reaches it beside the Linux file. Text check:
    // Linux runs no registry.
    #[test]
    fn gr2b2_the_windows_leg_is_the_hkcu_run_key_behind_the_seam() {
        let code = production_code();
        for want in [
            "HKEY_CURRENT_USER",
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "org.privateai.Config",
        ] {
            assert!(code.contains(want), "no Windows leg names {want}");
        }
        let at = code
            .find("impl RunValue for")
            .expect("no implementation of the RunValue seam");
        let gate = code[..at]
            .rfind("#[cfg(")
            .expect("the seam implementation is not behind a cfg");
        assert!(
            code[gate..at].contains("windows"),
            "the registry seam implementation is compiled outside Windows"
        );
        let hook = fn_body(&code, "remove_stale_login_entries");
        assert!(
            hook.contains("remove_stale_run_entry("),
            "the start never removes the Windows Run value"
        );
        assert!(
            hook.contains("remove_stale_autostart("),
            "the start never removes the Linux autostart entry"
        );
    }

    // The module's own code, its tests left out: a test literal cannot satisfy
    // a text check.
    fn production_code() -> String {
        gate_lint::strip_comments(
            include_str!("login.rs")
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

    // No text of the user's in this module: it is silent by design, and any
    // word it shows goes in cli.toml.
    #[test]
    fn gr2b2_the_module_prints_no_text_of_its_own() {
        let code = production_code();
        for print in ["println!(", "eprintln!(", "strings::t(", "strings::fill("] {
            assert!(
                !code.contains(print),
                "the login entry removal is silent: it prints {print}"
            );
        }
    }
}
