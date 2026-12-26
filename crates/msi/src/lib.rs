//! The installers' custom action `RunClean`: it starts the program its
//! `CustomActionData` names with an environment made here, whole, and writes
//! the program's output to the installer's log. Design: `ARCHITECTURE.md`,
//! "Before the first line".

#[cfg(windows)]
mod windows;

/// What a custom action answers when it failed (`ERROR_INSTALL_FAILURE`).
pub const INSTALL_FAILURE: u32 = 1603;

/// The program's variables, from Windows' folder, the temporary folder, the
/// machine's data folder and Program Files: sorted by name, whatever the case.
/// None when one of the folders is not a path that starts with a drive.
pub fn environment(
    windows: &str,
    temp: &str,
    program_data: &str,
    program_files: &str,
) -> Option<Vec<(&'static str, String)>> {
    if ![windows, temp, program_data, program_files]
        .into_iter()
        .all(starts_with_a_drive)
    {
        return None;
    }
    let drive = windows.split('\\').next().unwrap_or_default();
    Some(vec![
        ("ALLUSERSPROFILE", program_data.to_string()),
        ("ComSpec", format!(r"{windows}\System32\cmd.exe")),
        ("Path", format!(r"{windows}\System32")),
        (
            "PATHEXT",
            ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC".to_string(),
        ),
        ("ProgramData", program_data.to_string()),
        ("ProgramFiles", program_files.to_string()),
        (
            "PSModulePath",
            format!(r"{windows}\System32\WindowsPowerShell\v1.0\Modules"),
        ),
        ("SystemDrive", drive.to_string()),
        ("SystemRoot", windows.to_string()),
        ("TEMP", temp.to_string()),
        ("TMP", temp.to_string()),
        ("windir", windows.to_string()),
    ])
}

/// The variables as `CreateProcessW` reads them: `name=value` strings in
/// UTF-16, each ended by a NUL, and one NUL more.
pub fn block(variables: &[(&str, String)]) -> Vec<u16> {
    let mut text: String = variables
        .iter()
        .map(|(name, value)| format!("{name}={value}\0"))
        .collect();
    text.push('\0');
    text.encode_utf16().collect()
}

/// The temporary folder: `SystemTemp` in Windows' folder where there is one,
/// else its `Temp`.
pub fn temp_folder(windows: &str, is_folder: impl Fn(&str) -> bool) -> String {
    let system_temp = format!(r"{windows}\SystemTemp");
    if is_folder(&system_temp) {
        system_temp
    } else {
        format!(r"{windows}\Temp")
    }
}

/// The program a command line starts: its first word, when that is a quoted
/// absolute path, one that starts with a drive.
pub fn program(command_line: &str) -> Option<&str> {
    let (path, _) = command_line.strip_prefix('"')?.split_once('"')?;
    starts_with_a_drive(path).then_some(path)
}

/// Is it an absolute path on a drive, `C:\` and what follows?
fn starts_with_a_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic())
}

/// Runs an action's body: a panic in it is a failed action.
pub fn guarded(body: impl FnOnce() -> u32 + std::panic::UnwindSafe) -> u32 {
    std::panic::catch_unwind(body).unwrap_or(INSTALL_FAILURE)
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
