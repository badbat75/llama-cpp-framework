//! LV6: the Windows log reader's pure core (ARCHITECTURE.md, "LV", "Windows"):
//! an instance's `llama-server@<id>.previous.log` and `.log` read as files, the
//! tail across both, the follow by cursor, `restarted` when the current file is
//! not the one the cursor names, every line through `pai_core::log_view`. The
//! Windows runtime reads every log through it (OW6); its tests run on Linux too.
//! A Strata log's lines carry the launcher's stamp ([`View::Stamped`]), which
//! comes off as the line's time.
//!
//! The cursor is `<file id>_<offset>`, both decimal (the stream's
//! `Last-Event-ID` charset `[A-Za-z0-9=;_-]` forbids the colon the first draft
//! of the design used). The file id is the inode on unix and the file's index
//! from `GetFileInformationByHandle` on Windows (the design names it; the
//! volume serial the call returns too cannot join one decimal number with the
//! index, and both log files share the volume, so the index alone tells them
//! apart). The offset is the byte position after the last complete line: a
//! partial last line is never shown and the cursor stays before it, so a line
//! split across reads is shown whole once its newline arrives. A read ending
//! on a debug line (or inside its body) carries a `;d` suffix: the next read
//! from the cursor drops its leading unprefixed lines, the body's
//! continuation, so the dropping runs across the reads. A follow's read fills
//! its cap with one partial line and no complete line moves the cursor past
//! the cap, so later complete lines show. On an engine log whose prefix is
//! switched off the regions past the first show nothing: every region that does
//! not reach the file's start enters with the dropping running, and a line with
//! no prefix drops with it.

#[cfg(test)]
#[path = "log_files_tests.rs"]
mod tests;

use pai_core::file_log::stamp_us;
use pai_core::log_view::{display_lines, display_lines_state};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Why a read failed.
#[derive(Debug, PartialEq, Eq)]
pub enum LogFileError {
    NotFound,
    Unavailable,
    BadCursor,
}

impl From<LogFileError> for super::ObserverError {
    fn from(error: LogFileError) -> Self {
        match error {
            LogFileError::NotFound => Self::LogUnknown,
            LogFileError::Unavailable => Self::LogUnavailable,
            LogFileError::BadCursor => Self::BadCursor,
        }
    }
}

/// How a log's lines are read. A `bool` is llama.cpp's flag of `log_view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The lines as they are.
    Plain,
    /// llama.cpp's: the debug lines dropped.
    Engine,
    /// Strata's: the stamp in front of a line is its time, and no line drops.
    Stamped,
}

impl From<bool> for View {
    fn from(engine: bool) -> Self {
        if engine {
            Self::Engine
        } else {
            Self::Plain
        }
    }
}

/// A shown line and its time in whole seconds after 1970, when it carries one.
type Line = (String, Option<u64>);

/// The screen's tail: the shown lines (oldest first), the cursor to follow
/// from, and whether older lines were cut by a cap.
#[derive(Debug, PartialEq, Eq)]
pub struct Tail {
    pub lines: Vec<String>,
    /// Each line's time, in the order of `lines`.
    pub times: Vec<Option<u64>>,
    pub cursor: String,
    pub truncated: bool,
}

/// One follow step: the new shown lines, the cursor after them, and
/// `restarted` when the lines were read from offset 0 of a different (or
/// shrunk) file.
#[derive(Debug, PartialEq, Eq)]
pub struct Followed {
    pub lines: Vec<String>,
    /// Each line's time, in the order of `lines`.
    pub times: Vec<Option<u64>>,
    pub cursor: String,
    pub restarted: bool,
    /// True when the read skipped an over-cap partial line: the cursor moved
    /// past it, so those bytes are never shown and the client's view has a gap.
    pub gap: bool,
}

/// The tail's cursor when the current file does not exist: no file is named,
/// so a follow finds the file missing (404) or a new one (restarted, read from
/// offset 0).
const NO_FILE_CURSOR: &str = "0_0";

/// The chunk the backward read starts at, doubling each round to
/// [`CHUNK_MAX`].
const CHUNK: usize = 64 * 1024;
const CHUNK_MAX: usize = 8 * 1024 * 1024;
/// The most bytes one backward read holds: a file whose last lines hold fewer
/// shown lines than asked reads no further, and the answer says `truncated`.
const READ_CAP: usize = 16 * 1024 * 1024;
/// The most bytes one follow reads at once: a larger append is read in pieces,
/// the cursor staying at the last complete line read, so the next follow
/// continues where this one stopped.
const FOLLOW_READ_CAP: usize = 16 * 1024 * 1024;

/// The last `lines` shown lines across `previous` then `current`, within
/// `max_bytes` of text (the oldest dropped first), read as `view` says. A
/// missing `previous` is fine; both missing is `NotFound`.
pub fn tail(
    previous: &Path,
    current: &Path,
    lines: usize,
    max_bytes: usize,
    view: impl Into<View>,
) -> Result<Tail, LogFileError> {
    let view = view.into();
    let mut current_file = open_log(current)?;
    let mut previous_file = open_log(previous)?;
    if current_file.is_none() && previous_file.is_none() {
        return Err(LogFileError::NotFound);
    }
    let mut shown: Vec<Line> = Vec::new();
    let mut truncated = false;
    // The current file, the newest: up to `lines` of its shown lines, read
    // from its end backwards.
    let mut cursor: Option<(u64, u64, bool)> = None;
    if let Some(ref mut file) = current_file {
        let state = file_state(file).map_err(|_| LogFileError::Unavailable)?;
        let region =
            Region::read(file, state.size, lines, view).map_err(|_| LogFileError::Unavailable)?;
        cursor = Some((
            state.id,
            region.start + complete_end(&region.bytes) as u64,
            region.dropping,
        ));
        if !region.from_start {
            truncated = true;
        }
        shown.extend(region.shown);
    }
    // The previous file is older: it fills what the current one did not, its
    // lines ahead of the current one's.
    let remaining = lines.saturating_sub(shown.len());
    if remaining > 0 {
        if let Some(ref mut file) = previous_file {
            let state = file_state(file).map_err(|_| LogFileError::Unavailable)?;
            let region = Region::read(file, state.size, remaining, view)
                .map_err(|_| LogFileError::Unavailable)?;
            if !region.from_start {
                truncated = true;
            }
            let mut front = region.shown;
            front.extend(shown);
            shown = front;
        }
    }
    // The caps, the oldest cut first, as the observer's (the Linux path).
    let cut = cut_to_caps(&mut shown, lines, max_bytes);
    let (shown, times) = shown.into_iter().unzip();
    Ok(Tail {
        lines: shown,
        times,
        cursor: match cursor {
            Some((id, end, dropping)) => format_cursor(id, end, dropping),
            None => NO_FILE_CURSOR.to_string(),
        },
        truncated: truncated || cut,
    })
}

/// The lines of `current` after `cursor` (a cursor this module gave out).
pub fn follow(
    current: &Path,
    cursor: &str,
    view: impl Into<View>,
) -> Result<Followed, LogFileError> {
    let (cursor_id, offset, dropping) = parse_cursor(cursor)?;
    let Some(mut file) = open_log(current)? else {
        return Err(LogFileError::NotFound);
    };
    let state = file_state(&file).map_err(|_| LogFileError::Unavailable)?;
    // A different file, or a shrunk one: read from offset 0 and say so. A
    // restart's file is a new file: the old cursor's dropping state does not
    // carry into it.
    let (start, restarted) = if state.id != cursor_id || state.size < offset {
        (0, true)
    } else {
        (offset, false)
    };
    file.seek(SeekFrom::Start(start))
        .map_err(|_| LogFileError::Unavailable)?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(FOLLOW_READ_CAP as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| LogFileError::Unavailable)?;
    // The complete lines only: the trailing partial line is held until its
    // newline arrives.
    let complete = complete_end(&bytes);
    let text = String::from_utf8_lossy(&bytes[..complete]);
    let (shown, dropping) = shown_lines(&text, view.into(), dropping && !restarted);
    let (shown, times) = shown.into_iter().unzip();
    // A read holding no complete line and filling the cap is one partial line
    // longer than the cap: the cursor moves past the cap, so later complete
    // lines show (the partial line's tail shows once its newline arrives). The
    // cursor moving past the last complete line is the gap: those bytes are a
    // partial line this read skipped, never shown.
    let end = if complete == 0 && bytes.len() == FOLLOW_READ_CAP {
        bytes.len()
    } else {
        complete
    };
    let gap = end > complete;
    Ok(Followed {
        lines: shown,
        times,
        cursor: format_cursor(state.id, start + end as u64, dropping),
        restarted,
        gap,
    })
}

/// Open a log file: `Ok(None)` when it is missing, `Err(Unavailable)` when it
/// exists but is no readable file (a directory, a refusal). A file removed
/// between the check and the open reads as missing.
fn open_log(path: &Path) -> Result<Option<File>, LogFileError> {
    match std::fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(LogFileError::Unavailable),
        Ok(metadata) if !metadata.is_file() => return Err(LogFileError::Unavailable),
        Ok(_) => {}
    }
    match File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(LogFileError::Unavailable),
    }
}

/// The cursor this module gives out: `<file id>_<offset>`, both decimal, the
/// `;d` suffix when the read that gave it ended dropping a debug body, so the
/// next read drops its leading unprefixed lines. Both forms stay within the
/// stream's `Last-Event-ID` charset.
fn format_cursor(id: u64, offset: u64, dropping: bool) -> String {
    if dropping {
        format!("{id}_{offset};d")
    } else {
        format!("{id}_{offset}")
    }
}

/// The cursor's two numbers and its dropping state (the module header). A
/// cursor this module did not give out is [`LogFileError::BadCursor`].
fn parse_cursor(cursor: &str) -> Result<(u64, u64, bool), LogFileError> {
    let (id, rest) = cursor.split_once('_').ok_or(LogFileError::BadCursor)?;
    let number = |part: &str| -> Option<u64> {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let (offset, dropping) = match rest.strip_suffix(";d") {
        Some(offset) => (offset, true),
        None => (rest, false),
    };
    match (number(id), number(offset)) {
        (Some(id), Some(offset)) => Ok((id, offset, dropping)),
        _ => Err(LogFileError::BadCursor),
    }
}

/// The bytes of the last complete line and its newline, 0 when the bytes hold
/// no complete line: a partial last line is held, never shown.
fn complete_end(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |at| at + 1)
}

/// The caps on the shown lines, the oldest cut first: down to the asked
/// `lines`, then to `max_bytes` of text. The same cut as the observer's
/// (`crates/manager/src/observer/mod.rs`), so both systems answer alike. True
/// when a line was cut.
fn cut_to_caps(shown: &mut Vec<Line>, lines: usize, max_bytes: usize) -> bool {
    let mut cut = false;
    if shown.len() > lines {
        shown.drain(..shown.len() - lines);
        cut = true;
    }
    let mut bytes: usize = shown.iter().map(|(text, _)| text.len()).sum();
    let mut start = 0;
    while start < shown.len() && bytes > max_bytes {
        bytes -= shown[start].0.len();
        start += 1;
        cut = true;
    }
    if start > 0 {
        shown.drain(..start);
    }
    cut
}

/// The file's identity and size: the inode on unix, the file's index from
/// `GetFileInformationByHandle` on Windows (see the module header).
struct FileState {
    id: u64,
    size: u64,
}

#[cfg(unix)]
fn file_state(file: &File) -> std::io::Result<FileState> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    Ok(FileState {
        id: metadata.ino(),
        size: metadata.len(),
    })
}

#[cfg(windows)]
fn file_state(file: &File) -> std::io::Result<FileState> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // The handle is the file's own: the call reads it and closes nothing.
    let done = unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) };
    if done == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let info = unsafe { info.assume_init() };
    Ok(FileState {
        id: ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
        size: ((info.nFileSizeHigh as u64) << 32) | info.nFileSizeLow as u64,
    })
}

/// The tail region of one file: the raw bytes read from its end backwards,
/// where they start, whether they reach the file's start, their shown
/// lines, and whether a debug body's dropping still runs at their end.
struct Region {
    /// The raw bytes, oldest first; the first line may be partial (its start
    /// lies before `start`), the last line complete.
    bytes: Vec<u8>,
    /// The file offset the bytes start at.
    start: u64,
    /// True when the region reaches the file's start.
    from_start: bool,
    /// The region's shown lines ([`shown_lines`], complete lines only),
    /// oldest first.
    shown: Vec<Line>,
    /// Whether the dropping still runs at the region's end, the file's end:
    /// the cursor carries it (the `;d` suffix), so the follow drops the
    /// body's continuation lines.
    dropping: bool,
}

impl Region {
    /// Read the file's tail until the region's shown lines reach `need` or the
    /// file's start: chunks read from the end backwards, doubling each round to
    /// [`CHUNK_MAX`], the whole region re-run through [`region_view`] each
    /// round (the dropping of a debug line's body runs forward in the file, so
    /// the region is processed as one). The read stops at [`READ_CAP`] bytes:
    /// further back there may be more shown lines, but the answer says
    /// `truncated` instead.
    fn read(file: &mut File, size: u64, need: usize, view: View) -> std::io::Result<Region> {
        let mut bytes: Vec<u8> = Vec::new();
        let mut start = size;
        let mut chunk = CHUNK;
        loop {
            if start > 0 && bytes.len() < READ_CAP {
                // One more chunk backwards, the region growing at its old end.
                let take = (chunk as u64).min(start) as usize;
                start -= take as u64;
                let mut buf = vec![0u8; take];
                file.seek(SeekFrom::Start(start))?;
                file.read_exact(&mut buf)?;
                let mut next = Vec::with_capacity(bytes.len() + take);
                next.extend_from_slice(&buf);
                next.extend_from_slice(&bytes);
                bytes = next;
                chunk = (chunk * 2).min(CHUNK_MAX);
            }
            let from_start = start == 0;
            let (shown, dropping) = region_view(&bytes, from_start, view);
            if from_start || shown.len() >= need || bytes.len() >= READ_CAP {
                return Ok(Region {
                    bytes,
                    start,
                    from_start,
                    shown,
                    dropping,
                });
            }
        }
    }
}

/// The shown lines of a region and whether a debug body's dropping still runs
/// at the region's end, through [`shown_lines`], lossily for bytes that
/// are no UTF-8. The region's first line is dropped when the region does not
/// reach the file's start: it may be a partial line of one that began before
/// it, and it is the region's oldest line, so dropping it never cuts the asked
/// newest ones. A region not at the file's start enters with the dropping
/// running (an engine log's): its leading unprefixed lines may be a dropped
/// body's that began before the region, and they drop with it.
fn region_view(bytes: &[u8], from_start: bool, view: View) -> (Vec<Line>, bool) {
    let enter = view == View::Engine && !from_start;
    let end = complete_end(bytes);
    let skip = if from_start {
        0
    } else {
        match bytes.iter().position(|&byte| byte == b'\n') {
            Some(at) => at + 1,
            None => return (Vec::new(), enter),
        }
    };
    if skip >= end {
        return (Vec::new(), enter);
    }
    let text = String::from_utf8_lossy(&bytes[skip..end]);
    shown_lines(&text, view, enter)
}

/// The shown lines of `text`, each with its time, and whether a debug body's
/// dropping still runs at its end. A stamp comes off the line as written,
/// before it is cleaned and cut.
fn shown_lines(text: &str, view: View, dropping: bool) -> (Vec<Line>, bool) {
    if view == View::Stamped {
        let lines = text.lines().map(|line| {
            let stamped = line
                .split_once(' ')
                .and_then(|(stamp, rest)| Some((rest, stamp_us(stamp)? / 1_000_000)));
            let (rest, time) = match stamped {
                Some((rest, time)) => (rest, Some(time)),
                None => (line, None),
            };
            // An empty text shows no line: it stays one.
            (display_lines(rest, false).pop().unwrap_or_default(), time)
        });
        return (lines.collect(), false);
    }
    let (lines, dropping) = display_lines_state(text, view == View::Engine, dropping);
    let lines = lines.into_iter().map(|line| (line, None));
    (lines.collect(), dropping)
}
