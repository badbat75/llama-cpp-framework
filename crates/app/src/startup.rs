//! The start-at-login entries of release 2.4 and earlier, which this release
//! removes.
//!
//! Nothing writes a login entry: the program the entries of 2.4 and earlier
//! launched is out of the framework, and the `gui` command an earlier build of
//! this release wrote is no command of it, so an entry carried over to the new
//! app id would launch nothing at every login. What is left is the removal of
//! the entry named by `pai_core::migrate::OLD_LOGIN_ENTRY`:
//!
//! - **Windows**: the per-user Run value of `HKCU\Software\Microsoft\Windows\
//!   CurrentVersion\Run` (the one Task Manager's Startup panel edits), with
//!   Task Manager's on/off value beside it in `...\Explorer\StartupApproved\Run`.
//! - **Linux**: the XDG autostart file `<old name>.desktop` under
//!   `$XDG_CONFIG_HOME/autostart` (the spec's `~/.config` default), removed
//!   whether the desktop was told to run it or to skip it.
//!
//! The entry of this release's own app id is removed by `pai` at each start,
//! in `crates/cli/src/login.rs`. This module removes the 2.4 one, once, from
//! `migration::run`, and answers whether an old entry was found.
//!
//! The Windows registry reads stay here because this module already owned
//! them: `machine_reg_sz` and `machine_reg_dword` answer `HKLM` for the
//! benchmark's environment stamp (`bench::env`) and for the HW Monitor
//! (`hwmon::windows`), so there is one copy of the registry code. Windows: the
//! registry through `windows-sys`. Linux: a plain file. Elsewhere the
//! migration finds no entry.

use std::io;

/// Remove the login entry of release 2.4 and earlier
/// (`pai_core::migrate::OLD_LOGIN_ENTRY`: the HKCU Run value on Windows, the
/// `<name>.desktop` XDG autostart file on Linux), with its StartupApproved
/// value on Windows. Nothing is written in its place: the command the old entry
/// launched is not a command of this release, so a carried-over entry would
/// launch nothing at every login. `Ok(true)` when an old entry was found; with
/// none, nothing is touched. Unsupported platforms: `Ok(false)`.
pub fn migrate_old_entry() -> io::Result<bool> {
    #[cfg(windows)]
    {
        win::migrate_old_entry()
    }
    #[cfg(target_os = "linux")]
    {
        let new = linux::entry_path();
        let old = new.with_file_name(format!("{}.desktop", pai_core::migrate::OLD_LOGIN_ENTRY));
        linux::migrate_entry(&old, &new)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Ok(false)
    }
}

#[cfg(windows)]
pub use win::{machine_reg_dword, machine_reg_sz};

/// The XDG autostart entry (freedesktop.org Desktop Application Autostart
/// Specification): a `.desktop` file in `$XDG_CONFIG_HOME/autostart`, run by
/// the desktop session at login.
#[cfg(target_os = "linux")]
mod linux {
    use super::io;
    use std::path::{Path, PathBuf};

    const ENTRY_NAME: &str = "org.privateai.Config.desktop";

    /// Where this release's own autostart entry sits: `$XDG_CONFIG_HOME/
    /// autostart/org.privateai.Config.desktop`, with the spec's `~/.config`
    /// default. Under the e2e redirect `home_dir()` is the temp tree and
    /// `XDG_CONFIG_HOME` is ignored, so a test can never touch the developer's
    /// real autostart directory. The old entry sits beside it, under its own
    /// name, which is where `migrate_entry` looks.
    pub(super) fn entry_path() -> PathBuf {
        let redirected = std::env::var_os("PRIVATE_AI_DATA_ROOT").is_some();
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !redirected && !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| crate::paths::home_dir().join(".config"));
        config.join("autostart").join(ENTRY_NAME)
    }

    /// The Linux half of `migrate_old_entry`, on explicit paths: the 2.4 entry
    /// at `old` is removed, on and switched-off entries alike. Nothing is
    /// written at `new`, which is where this release's entry would sit: no
    /// command of this release runs at login, so the login is left with no
    /// entry. `Ok(true)` when the old file was there, `Ok(false)` when it was
    /// not; an old entry that cannot be removed is the error.
    pub(super) fn migrate_entry(old: &Path, _new: &Path) -> io::Result<bool> {
        match std::fs::remove_file(old) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}

#[cfg(windows)]
mod win {
    use super::io;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    // Predefined key handles are sentinel values, not real handles; no close.
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteKeyValueW, RegOpenKeyExW, RegQueryValueExW, HKEY as Hkey,
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, REG_DWORD, REG_SZ,
    };

    pub(super) const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Task Manager's on/off switch of each Run value, removed beside it.
    const APPROVED_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Read a `REG_SZ` value from `root\subkey`, or `None` when the key/value is
    /// absent, unreadable, or not a string. Shared by `migrate_old_entry` (HKCU
    /// Run) and `machine_reg_sz` (HKLM InstallDir).
    pub(super) fn read_reg_sz(root: Hkey, subkey: &str, value: &str) -> Option<String> {
        let sub = wide(subkey);
        let mut key: Hkey = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_QUERY_VALUE, &mut key) }
            != ERROR_SUCCESS
        {
            return None;
        }
        let name = wide(value);
        // Two-call pattern: size the buffer, then read. A value grown between
        // the calls fails the second with ERROR_MORE_DATA and reads as None.
        let mut kind: u32 = 0;
        let mut byte_len: u32 = 0;
        let sized = unsafe {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut byte_len,
            )
        };
        if sized != ERROR_SUCCESS || kind != REG_SZ {
            unsafe { RegCloseKey(key) };
            return None;
        }
        let mut buf: Vec<u16> = vec![0; byte_len as usize / 2 + 1];
        let ret = unsafe {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast::<u8>(),
                &mut byte_len,
            )
        };
        unsafe { RegCloseKey(key) };
        if ret != ERROR_SUCCESS {
            return None;
        }
        let mut s = String::from_utf16_lossy(&buf[..byte_len as usize / 2]);
        while s.ends_with('\0') {
            s.pop();
        }
        Some(s)
    }

    /// Read one `REG_SZ` under `HKLM`, for callers outside this module. Exposed
    /// so the benchmark's environment stamp (`bench::env`) can read the display
    /// adapters' driver versions without a second copy of the registry code:
    /// this module already owns it.
    pub fn machine_reg_sz(subkey: &str, value: &str) -> Option<String> {
        read_reg_sz(HKEY_LOCAL_MACHINE, subkey, value)
    }

    /// Read one `REG_DWORD` under `HKLM`.
    pub fn machine_reg_dword(subkey: &str, value: &str) -> Option<u32> {
        let (sub, name) = (wide(subkey), wide(value));
        let mut key: Hkey = std::ptr::null_mut();
        // SAFETY: NUL-terminated names and live locals sized for a DWORD.
        unsafe {
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                sub.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut key,
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let (mut kind, mut data, mut len) = (0u32, 0u32, 4u32);
            let ret = RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                (&mut data as *mut u32).cast::<u8>(),
                &mut len,
            );
            RegCloseKey(key);
            (ret == ERROR_SUCCESS && kind == REG_DWORD).then_some(data)
        }
    }

    /// Delete a value under HKCU; an absent one is a success.
    fn delete_user_value(subkey: &str, value: &str) -> io::Result<()> {
        let (sub, name) = (wide(subkey), wide(value));
        // SAFETY: NUL-terminated names.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), name.as_ptr()) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            other => Err(io::Error::from_raw_os_error(other as i32)),
        }
    }

    /// The Windows half of `super::migrate_old_entry`: the 2.4 Run value is
    /// deleted with its StartupApproved value, and no Run value is written under
    /// the new app id: the command the old value launched is not a command of
    /// this release, so a carried-over entry would launch nothing at every
    /// login. An entry switched off in Task Manager is removed like one that
    /// was on. `Ok(true)` when the old value was there.
    pub fn migrate_old_entry() -> io::Result<bool> {
        let old = pai_core::migrate::OLD_LOGIN_ENTRY;
        if read_reg_sz(HKEY_CURRENT_USER, RUN_KEY, old).is_none() {
            return Ok(false);
        }
        delete_user_value(RUN_KEY, old)?;
        delete_user_value(APPROVED_KEY, old)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    // Only the Linux file legs read the error kind, on the target that has them.
    #[cfg(target_os = "linux")]
    use super::io;

    /// A 2.4 autostart entry, as that release wrote it, `minimized` and
    /// switched on or off by GNOME's startup panel.
    #[cfg(target_os = "linux")]
    fn old_entry_text(minimized: bool, on: bool) -> String {
        let old = pai_core::migrate::OLD_LOGIN_ENTRY;
        let flag = if minimized { " --minimized" } else { "" };
        format!(
            "[Desktop Entry]\nType=Application\nName={}\n\
             Comment=Configure and run llama-server and its model presets\n\
             Exec=\"/usr/bin/{old}\" gui{flag}\nIcon={old}\nTerminal=false\n\
             X-GNOME-Autostart-enabled={on}\n",
            concat!("llama.cpp", " Config")
        )
    }

    // GR7a round 2: with no GUI there is nothing to start at login, so the old
    // entry is NOT carried over. A 2.4 entry that was ON, minimized or not, is
    // removed and nothing is written in its place: the login is left with no
    // entry at all. (This retargets the 2.4 carry-over pin, which asked for a
    // new entry reading (on, minimized): the entry it wrote launched
    // `pai gui`, a command this release does not have, so it failed at every
    // login.)
    #[cfg(target_os = "linux")]
    #[test]
    fn an_old_autostart_entry_is_removed_and_nothing_is_written() {
        use super::linux::migrate_entry;
        for minimized in [true, false] {
            let dir = tempfile::tempdir().expect("tempdir");
            let old = dir
                .path()
                .join(format!("{}.desktop", pai_core::migrate::OLD_LOGIN_ENTRY));
            let new = dir.path().join("org.privateai.Config.desktop");
            std::fs::write(&old, old_entry_text(minimized, true)).expect("old entry");

            assert!(migrate_entry(&old, &new).expect("migrated"), "{minimized}");
            assert!(!old.exists(), "the old entry is removed");
            assert!(!new.exists(), "no new entry is written: {minimized}");
            assert_eq!(
                std::fs::read_dir(dir.path()).expect("dir").count(),
                0,
                "nothing left to run at login: {minimized}"
            );
        }
    }

    // No old entry: nothing is created, and that is not an error.
    #[cfg(target_os = "linux")]
    #[test]
    fn no_old_autostart_entry_creates_nothing() {
        use super::linux::migrate_entry;
        let dir = tempfile::tempdir().expect("tempdir");
        let old = dir
            .path()
            .join(format!("{}.desktop", pai_core::migrate::OLD_LOGIN_ENTRY));
        let new = dir.path().join("org.privateai.Config.desktop");
        assert!(!migrate_entry(&old, &new).expect("no error"));
        assert!(!new.exists());
        assert_eq!(std::fs::read_dir(dir.path()).expect("dir").count(), 0);
    }

    // An old entry the desktop had switched off: the setting was off, so it is
    // removed and nothing is written. (GR7a round 2: the same as for an entry
    // that was on, since nothing is carried over any more.)
    #[cfg(target_os = "linux")]
    #[test]
    fn a_switched_off_old_autostart_entry_is_removed_and_not_enabled() {
        use super::linux::migrate_entry;
        let dir = tempfile::tempdir().expect("tempdir");
        let old = dir
            .path()
            .join(format!("{}.desktop", pai_core::migrate::OLD_LOGIN_ENTRY));
        let new = dir.path().join("org.privateai.Config.desktop");
        std::fs::write(&old, old_entry_text(true, false)).expect("old entry");
        assert!(migrate_entry(&old, &new).expect("no error"));
        assert!(!old.exists() && !new.exists());
        assert_eq!(
            std::fs::read_dir(dir.path()).expect("dir").count(),
            0,
            "nothing left to run at login"
        );
    }

    // The old entry cannot be read (a directory where the file should be): the
    // error comes back and no entry is written. (GR7a round 2 retires the
    // failed-new-entry pin: the migration writes nothing, so a write cannot
    // fail.)
    #[cfg(target_os = "linux")]
    #[test]
    fn an_unreadable_old_autostart_entry_is_an_error_and_writes_nothing() {
        use super::linux::migrate_entry;
        let dir = tempfile::tempdir().expect("tempdir");
        let old = dir
            .path()
            .join(format!("{}.desktop", pai_core::migrate::OLD_LOGIN_ENTRY));
        let new = dir.path().join("org.privateai.Config.desktop");
        std::fs::create_dir(&old).expect("old entry as a directory");
        let err = migrate_entry(&old, &new).expect_err("the old entry cannot be read");
        assert_ne!(err.kind(), io::ErrorKind::NotFound, "{err}");
        assert!(!new.exists(), "nothing is written");
    }

    // MANUAL-ONLY (`cargo test startup -- --ignored`): the old Run value of
    // release 2.4 is removed with its StartupApproved value, and NO new Run
    // value is written (GR7a round 2: the entry it used to carry launched
    // `pai gui`, a command this release does not have, so a carried-over entry
    // failed at every login). Switched on (no StartupApproved value), it is
    // removed and a second run finds nothing; switched off in Task Manager
    // (StartupApproved first byte odd), it is removed with its StartupApproved
    // value. Both cases end with the new Run value absent. A guard records the
    // four values involved first and puts them back in its Drop, so the
    // developer's registry is restored on every path, a failed assertion
    // included.
    #[cfg(windows)]
    #[test]
    #[ignore = "writes the real HKCU Run key; run explicitly with -- --ignored"]
    fn registry_old_entry_migrates_and_restores_initial_state() {
        use super::win::RUN_KEY;
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{
            RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_BINARY,
            REG_SZ, RRF_RT_ANY,
        };
        const APPROVED: &str =
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
        const NEW: &str = "org.privateai.Config";
        let old = pai_core::migrate::OLD_LOGIN_ENTRY;

        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        }
        /// A value as stored: its type and its bytes, or None when absent.
        fn get(sub: &str, name: &str) -> Option<(u32, Vec<u8>)> {
            let (s, n) = (wide(sub), wide(name));
            let (mut kind, mut len) = (0u32, 0u32);
            // SAFETY: NUL-terminated names, live locals, a buffer of `len` bytes.
            unsafe {
                let sized = RegGetValueW(
                    HKEY_CURRENT_USER,
                    s.as_ptr(),
                    n.as_ptr(),
                    RRF_RT_ANY,
                    &mut kind,
                    std::ptr::null_mut(),
                    &mut len,
                );
                if sized != ERROR_SUCCESS {
                    return None;
                }
                let mut buf = vec![0u8; len as usize];
                let read = RegGetValueW(
                    HKEY_CURRENT_USER,
                    s.as_ptr(),
                    n.as_ptr(),
                    RRF_RT_ANY,
                    &mut kind,
                    buf.as_mut_ptr().cast(),
                    &mut len,
                );
                if read != ERROR_SUCCESS {
                    return None;
                }
                buf.truncate(len as usize);
                Some((kind, buf))
            }
        }
        /// Write a value (creating the subkey) or, for None, delete it.
        fn put(sub: &str, name: &str, value: Option<&(u32, Vec<u8>)>) -> u32 {
            let (s, n) = (wide(sub), wide(name));
            // SAFETY: NUL-terminated names and a buffer of the given length.
            let ret = unsafe {
                match value {
                    Some((kind, data)) => RegSetKeyValueW(
                        HKEY_CURRENT_USER,
                        s.as_ptr(),
                        n.as_ptr(),
                        *kind,
                        data.as_ptr().cast(),
                        data.len() as u32,
                    ),
                    None => RegDeleteKeyValueW(HKEY_CURRENT_USER, s.as_ptr(), n.as_ptr()),
                }
            };
            if ret == ERROR_FILE_NOT_FOUND && value.is_none() {
                ERROR_SUCCESS
            } else {
                ret
            }
        }
        fn sz(text: &str) -> (u32, Vec<u8>) {
            (
                REG_SZ,
                wide(text).iter().flat_map(|u| u.to_le_bytes()).collect(),
            )
        }

        /// One value the test touches: its key, its name and its starting
        /// content (type and bytes), `None` when it did not exist.
        type Saved = (&'static str, String, Option<(u32, Vec<u8>)>);
        /// The starting state of every value the test touches, put back on drop.
        struct Restore(Vec<Saved>);
        impl Drop for Restore {
            fn drop(&mut self) {
                for (sub, name, value) in &self.0 {
                    let ret = put(sub, name, value.as_ref());
                    if ret != ERROR_SUCCESS {
                        // No panic in a Drop: it could run during a panic.
                        eprintln!("could not restore {sub}\\{name}: error {ret}");
                    }
                }
            }
        }
        let touched = [
            (RUN_KEY, NEW),
            (RUN_KEY, old),
            (APPROVED, NEW),
            (APPROVED, old),
        ];
        let _restore = Restore(
            touched
                .iter()
                .map(|(sub, name)| (*sub, name.to_string(), get(sub, name)))
                .collect(),
        );
        let clear = || {
            for (sub, name) in touched {
                assert_eq!(put(sub, name, None), ERROR_SUCCESS, "clear {sub}\\{name}");
            }
        };

        // Switched on (GR7a round 2): the old value is removed and NOTHING is
        // written in its place: the command it launched, `pai gui`, is not a
        // command any more. A second run finds nothing.
        clear();
        let command = r#""C:\old\bin\old.exe" gui --minimized"#;
        assert_eq!(put(RUN_KEY, old, Some(&sz(command))), ERROR_SUCCESS);
        assert!(
            super::migrate_old_entry().expect("migrated"),
            "an old value was found"
        );
        assert_eq!(
            get(RUN_KEY, NEW),
            None,
            "no new Run value: a carried-over entry launches nothing"
        );
        assert_eq!(get(RUN_KEY, old), None, "the old value was deleted");
        assert!(
            !super::migrate_old_entry().expect("second run"),
            "nothing left"
        );

        // Switched off in Task Manager: removed with its StartupApproved value,
        // and, as when it was on, no new Run value is written.
        clear();
        assert_eq!(put(RUN_KEY, old, Some(&sz(command))), ERROR_SUCCESS);
        let off = (
            REG_BINARY,
            vec![
                0x03, 0, 0, 0, 0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0x01,
            ],
        );
        assert_eq!(put(APPROVED, old, Some(&off)), ERROR_SUCCESS);
        assert!(
            super::migrate_old_entry().expect("migrated"),
            "an old value was found"
        );
        assert_eq!(get(RUN_KEY, old), None, "the old Run value was deleted");
        assert_eq!(get(APPROVED, old), None, "its StartupApproved value too");
    }
}
