//! The Windows half: the process, its pipe and the installer's log.

use std::fs::File;
use std::io::{BufRead, BufReader, Error, Read};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{
    SetHandleInformation, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE, HANDLE_FLAG_INHERIT,
    WAIT_OBJECT_0,
};
use windows_sys::Win32::Globalization::{GetOEMCP, MultiByteToWideChar};
use windows_sys::Win32::System::ApplicationInstallationAndServicing::{
    MsiCloseHandle, MsiCreateRecord, MsiGetPropertyW, MsiProcessMessage, MsiRecordSetStringW,
    INSTALLMESSAGE_INFO, MSIHANDLE,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, UpdateProcThreadAttribute, WaitForSingleObject,
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, INFINITE,
    PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESTDHANDLES, STARTUPINFOEXW,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramData, FOLDERID_ProgramFiles, SHGetKnownFolderPath,
};

use crate::{block, environment, guarded, program, temp_folder, INSTALL_FAILURE};

/// Starts the command line and waits for its end; every line it writes, on
/// either stream, goes to `log`. The program's exit code, or why it did not
/// start.
pub fn run(
    command_line: &str,
    log: &mut dyn FnMut(&str) -> Result<(), String>,
) -> Result<u32, String> {
    let program = program(command_line)
        .ok_or("the command line does not start with a quoted absolute path")?;
    let windows = windows_folder()?;
    // The data folder's path is written in terms of this variable.
    std::env::set_var("SystemDrive", &windows[..2]);
    let temp = temp_folder(&windows, |p| Path::new(p).is_dir());
    let data = known_folder(&FOLDERID_ProgramData, "the machine's data folder")?;
    let programs = known_folder(&FOLDERID_ProgramFiles, "Program Files")?;
    let variables = environment(&windows, &temp, &data, &programs)
        .ok_or("a folder of Windows is not a path that starts with a drive")?;
    let variables = block(&variables);

    let (process, output) = start(
        program,
        command_line,
        &variables,
        &format!(r"{windows}\System32"),
    )?;
    log_lines(output, log);
    let mut code = 0;
    // SAFETY: the handle is the process' own, open until this function ends.
    let ended = unsafe {
        WaitForSingleObject(process.as_raw_handle(), INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(process.as_raw_handle(), &mut code) != 0
    };
    ended.then_some(code).ok_or_else(|| last_error("its end"))
}

/// The bytes of one line that are held at once: a longer line is logged in
/// pieces of this size.
const LINE_LIMIT: usize = 64 * 1024;

/// Every line of `output`, up to its end.
fn log_lines(output: impl Read, log: &mut dyn FnMut(&str) -> Result<(), String>) {
    // SAFETY: it takes nothing and answers a number.
    let code_page = unsafe { GetOEMCP() };
    let mut output = BufReader::new(output);
    let mut piece = Vec::new();
    let mut continues = false;
    loop {
        piece.clear();
        let read = output
            .by_ref()
            .take(LINE_LIMIT as u64)
            .read_until(b'\n', &mut piece);
        if !matches!(read, Ok(1..)) {
            return;
        }
        let ends = piece.last() == Some(&b'\n');
        let text = decode(&piece, code_page);
        let text = text.trim_end_matches(['\r', '\n']);
        // Nothing but the line's end was left after its last piece.
        if !(continues && text.is_empty()) {
            // A log that cannot be written stops nothing.
            let _ = log(text);
        }
        continues = !ends;
    }
}

/// A line as text: UTF-8, else in the code page given (the OEM one, which
/// Windows' console programs write).
fn decode(line: &[u8], code_page: u32) -> String {
    if let Ok(text) = std::str::from_utf8(line) {
        return text.to_string();
    }
    // One UTF-16 unit for each byte is room enough; where it is not, or the
    // code page is unknown, the answer is 0 and what is not UTF-8 is replaced.
    let mut text = vec![0u16; line.len()];
    let size = line.len() as i32;
    // SAFETY: both buffers are as long as `size` says.
    let length =
        unsafe { MultiByteToWideChar(code_page, 0, line.as_ptr(), size, text.as_mut_ptr(), size) };
    match text.get(..length as usize) {
        Some(text) if length > 0 => String::from_utf16_lossy(text),
        _ => String::from_utf8_lossy(line).into_owned(),
    }
}

/// Windows' own folder, from a drive on.
fn windows_folder() -> Result<String, String> {
    let mut path = [0u16; 260];
    // SAFETY: the buffer and its length match.
    let length = unsafe { GetSystemWindowsDirectoryW(path.as_mut_ptr(), path.len() as u32) };
    // 0 is a failure; more than the buffer is the size it would take.
    let path = path
        .get(..length as usize)
        .map(String::from_utf16_lossy)
        .unwrap_or_default();
    if path.as_bytes().get(1) != Some(&b':') {
        return Err(last_error("Windows' folder"));
    }
    Ok(path)
}

/// A known folder's path; `what` names it in the error.
fn known_folder(id: &GUID, what: &str) -> Result<String, String> {
    let mut path = null_mut();
    // SAFETY: on success `path` is a string ended by a NUL; it is freed once,
    // whatever the answer, as the function asks.
    unsafe {
        let answer = SHGetKnownFolderPath(id, 0, null_mut(), &mut path);
        let folder = if answer == 0 {
            let length = (0..).take_while(|&i| *path.add(i) != 0).count();
            Ok(String::from_utf16_lossy(std::slice::from_raw_parts(
                path, length,
            )))
        } else {
            Err(format!("{what}: error {answer:#x}"))
        };
        CoTaskMemFree(path.cast());
        folder
    }
}

/// Starts the program with these variables, in this folder, without a window.
/// The process, and what it writes on both streams: the one handle it inherits.
fn start(
    program: &str,
    command_line: &str,
    variables: &[u16],
    folder: &str,
) -> Result<(OwnedHandle, File), String> {
    let (mut read, mut write) = (null_mut(), null_mut());
    // SAFETY: both are written on success, and then owned here alone.
    let (output, input) = unsafe {
        if CreatePipe(&mut read, &mut write, null(), 0) == 0 {
            return Err(last_error("the pipe"));
        }
        (File::from_raw_handle(read), File::from_raw_handle(write))
    };
    let inherited: [HANDLE; 1] = [input.as_raw_handle()];
    // SAFETY: the handle is open.
    if unsafe { SetHandleInformation(inherited[0], HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0
    {
        return Err(last_error("the pipe"));
    }

    // SAFETY: the list lies in a buffer of the size Windows asked, aligned as
    // a pointer; it, `inherited` and the strings outlive the call that reads
    // them. The structures are plain data, valid when zeroed.
    unsafe {
        let mut size = 0;
        InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
        let mut list = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = list.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0 {
            return Err(last_error("the attributes"));
        }
        let mut startup: STARTUPINFOEXW = std::mem::zeroed();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdOutput = inherited[0];
        startup.StartupInfo.hStdError = inherited[0];
        startup.lpAttributeList = list;
        let mut process: PROCESS_INFORMATION = std::mem::zeroed();
        let started = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            inherited.as_ptr().cast(),
            size_of_val(&inherited),
            null_mut(),
            null(),
        ) != 0
            && CreateProcessW(
                wide(program).as_ptr(),
                wide(command_line).as_mut_ptr(),
                null(),
                null(),
                1,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                variables.as_ptr().cast(),
                wide(folder).as_ptr(),
                &startup.StartupInfo,
                &mut process,
            ) != 0;
        let failed = (!started).then(|| last_error(program));
        DeleteProcThreadAttributeList(list);
        if let Some(why) = failed {
            return Err(why);
        }
        drop(OwnedHandle::from_raw_handle(process.hThread));
        // `input` closes here: the output ends when the program's copy does.
        Ok((OwnedHandle::from_raw_handle(process.hProcess), output))
    }
}

/// `run` as a custom action answers: 0, or `INSTALL_FAILURE` for any other
/// exit code and for a program that did not start, which is said in the log.
pub fn run_action(command_line: &str, log: &mut dyn FnMut(&str) -> Result<(), String>) -> u32 {
    let why = match run(command_line, log) {
        Ok(0) => return 0,
        Ok(code) => format!("RunClean: the program ended with exit code {code}"),
        Err(why) => format!("RunClean: the program did not run: {why}"),
    };
    let _ = log(&why);
    INSTALL_FAILURE
}

/// The custom action: `CustomActionData` is the command line.
#[no_mangle]
#[allow(non_snake_case)]
pub extern "system" fn RunClean(install: MSIHANDLE) -> u32 {
    guarded(|| {
        let mut log = |line: &str| log_info(install, line);
        match property(install, "CustomActionData") {
            Ok(command_line) => run_action(&command_line, &mut log),
            Err(why) => {
                let _ = log(&format!("RunClean: {why}"));
                INSTALL_FAILURE
            }
        }
    })
}

/// The value of an installer's property.
fn property(install: MSIHANDLE, name: &str) -> Result<String, String> {
    let name_wide = wide(name);
    // The first call asks the length alone, which comes back without the NUL.
    let mut value = vec![0u16; 1];
    let mut length = 0;
    // SAFETY: the name ends with a NUL; `length` is never more than the buffer.
    let mut answer =
        unsafe { MsiGetPropertyW(install, name_wide.as_ptr(), value.as_mut_ptr(), &mut length) };
    if answer == ERROR_MORE_DATA {
        length += 1;
        value.resize(length as usize, 0);
        // SAFETY: as above.
        answer = unsafe {
            MsiGetPropertyW(install, name_wide.as_ptr(), value.as_mut_ptr(), &mut length)
        };
    }
    if answer != ERROR_SUCCESS {
        return Err(format!("{name} cannot be read: error {answer}"));
    }
    Ok(String::from_utf16_lossy(&value[..length as usize]))
}

/// One line in the installer's log. The text is the record's field 1, and
/// field 0, the format, names it: brackets in the text stay as they are.
fn log_info(install: MSIHANDLE, line: &str) -> Result<(), String> {
    // SAFETY: the strings end with a NUL; the record is closed once.
    let written = unsafe {
        let record = MsiCreateRecord(1);
        let written = record != 0
            && MsiRecordSetStringW(record, 0, wide("[1]").as_ptr()) == ERROR_SUCCESS
            && MsiRecordSetStringW(record, 1, wide(line).as_ptr()) == ERROR_SUCCESS
            && MsiProcessMessage(install, INSTALLMESSAGE_INFO, record) >= 0;
        MsiCloseHandle(record);
        written
    };
    written
        .then_some(())
        .ok_or_else(|| "the log was not written".to_string())
}

/// UTF-16, ended by a NUL.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn last_error(what: &str) -> String {
    format!("{what}: {}", Error::last_os_error())
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
