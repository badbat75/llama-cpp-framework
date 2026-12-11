//! BLs3: the reason of a failed instance run (ARCHITECTURE.md, "BLs: a start
//! that fails at once is reported as failed", BLs3). The first error line of
//! the run's journal, or else the keyed result of the unit: `Result`,
//! `ExecMainStatus` and `ExecMainCode` of the unit's service.

#[cfg(test)]
#[path = "unit_failure_tests.rs"]
mod tests;

/// What systemd and the journal say about the last run of a failed unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitFailure {
    /// The unit's `Result` ("exit-code", "signal", "timeout", ...).
    pub result: String,
    /// The unit's `ExecMainStatus`: the exit status, or the signal number.
    pub status: i32,
    /// The unit's `ExecMainCode`: the `si_code` of the last main process exit.
    pub code: i32,
    /// The first error line of the run, `None` when the journal has none.
    pub line: Option<String>,
}

/// The reason shown for a failed run: the engine's line, or a key of the
/// strings file with its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureReason {
    Line(String),
    Keyed {
        key: &'static str,
        args: Vec<String>,
    },
}

/// BLs4: the wire key of [`FailureReason::Line`]: a line is the engine's own
/// text, so it crosses the wire as data under a key that says what it is, the
/// line its one argument. A reader that fills a text for the key translates
/// it with the line (`fe/src/strings`, BLs5); no strings file key is asked
/// for it, which is why it is a plain constant and not a [`crate::strings`]
/// key.
pub const LINE_KEY: &str = "instance-failed-line";

/// A reason as it crosses the wire: its key and its arguments, the flat
/// `{key, args}` shape the stream, the bus and the bff's rows carry.
pub fn wire_parts(reason: &FailureReason) -> (&'static str, Vec<String>) {
    match reason {
        FailureReason::Line(text) => (LINE_KEY, vec![text.clone()]),
        FailureReason::Keyed { key, args } => (key, args.clone()),
    }
}

/// The reason a wire pair of key and arguments stands for, `None` for a key
/// this protocol does not know: the reader turns it into the error a reply
/// that cannot be read is. The keyed keys are interned against the strings
/// file, so a key from the wire is never trusted as one of its own.
pub fn wire_reason(key: &str, args: Vec<String>) -> Option<FailureReason> {
    if key == LINE_KEY {
        let mut args = args.into_iter();
        let text = args.next()?;
        return args.next().is_none().then_some(FailureReason::Line(text));
    }
    let keyed = match key {
        "instance-failed-exit-code" => crate::strings::key("instance-failed-exit-code"),
        "instance-failed-signal" => crate::strings::key("instance-failed-signal"),
        "instance-failed-timeout" => crate::strings::key("instance-failed-timeout"),
        "instance-failed-other" => crate::strings::key("instance-failed-other"),
        _ => return None,
    };
    Some(FailureReason::Keyed { key: keyed, args })
}

/// How many characters of an error line the answer keeps, so a long one
/// cannot flood it (ARCHITECTURE.md, BLs decision 4).
const ERROR_LINE_CAP: usize = 300;

/// The first `E` (error) line of llama-server's journal text, the timestamp
/// and the level stripped, control characters and escape sequences removed,
/// secrets masked, cut at 300 characters. An `E` line that cleans to nothing
/// is skipped. `None` when no line is an error with text.
pub fn first_error_line(text: &str) -> Option<String> {
    strip_escapes(text)
        .lines()
        .filter_map(error_message)
        .map(|message| {
            let cleaned: String = message.chars().filter(|c| !c.is_control()).collect();
            mask_secrets(cleaned.trim())
                .chars()
                .take(ERROR_LINE_CAP)
                .collect::<String>()
        })
        .find(|cleaned| !cleaned.is_empty())
}

/// The text after the level of an error line: the timestamp and the level
/// stripped, `None` when the line's level is not `E`. The level is the `E`
/// right after llama.cpp's timestamp (`common/log.cpp` writes its colour
/// before it, gone with the escape sequences), of its own word: an `E` inside
/// a message is not a level.
fn error_message(line: &str) -> Option<&str> {
    // The timestamp `M.ss.mmm.mmm` (digits and dots), when the line carries
    // one.
    let line = line.trim_start();
    let end = line
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(line.len());
    let rest = line[end..].trim_start();
    // The level, then the rest of the line, when the level is the `E` and
    // nothing of the message follows it on the same word.
    let mut chars = rest.chars();
    if chars.next()? != 'E' {
        return None;
    }
    let after = &rest[1..];
    if after.is_empty() || after.starts_with(char::is_whitespace) {
        Some(after)
    } else {
        None
    }
}

/// The text without its escape sequences whole: an escape is `ESC [`, the
/// parameter and intermediate bytes and the final byte that ends the sequence
/// (the colours llama.cpp writes are of this shape), or `ESC` and the one byte
/// after it. The bytes of a sequence go whole, so no bracket of a colour
/// survives.
fn strip_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        chars.next();
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'[') {
            chars.next();
            while let Some(&c) = chars.peek() {
                // An unterminated sequence stops at its line end: the scan
                // does not run on into the next line.
                if c == '\n' {
                    break;
                }
                chars.next();
                if ('\u{40}'..='\u{7e}').contains(&c) {
                    break;
                }
            }
        } else if chars.peek() != Some(&'\n') {
            // A lone ESC takes the byte after it, except a newline, which
            // ends the line and is kept.
            chars.next();
        }
    }
    out
}

/// The parameter names whose value is a secret, masked in an error line.
const SECRET_PARAMS: [&str; 3] = ["api_key=", "token=", "key="];

/// A line without its secrets: the userinfo (user and password) of a
/// `scheme://user:pass@host` URL dropped, the scheme and host kept, and the
/// value of every `token=`, `key=` and `api_key=` parameter replaced by
/// `***`. Plain string scanning: a URL's authority ends at its path, query,
/// fragment or the first whitespace and its userinfo ends at the last `@`
/// of the authority, a parameter's name matches at a word boundary only,
/// case-insensitively, its value at the next parameter or at whitespace.
fn mask_secrets(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    // The userinfo of every URL in the line goes.
    while let Some(pos) = rest.find("://") {
        out.push_str(&rest[..pos + 3]);
        let after = &rest[pos + 3..];
        let end = after
            .find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace())
            .unwrap_or(after.len());
        match after[..end].rfind('@') {
            Some(at) => out.push_str(&after[at + 1..end]),
            None => out.push_str(&after[..end]),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    // The value of every secret parameter goes. The name is found in a
    // lowercase copy of the line, which keeps the byte offsets, so the line
    // keeps the casing the name was written with, and only where the name
    // starts a word (the char before it is the text's start or not
    // ASCII-alphanumeric), so `monkey=` is no `key=`.
    let mut masked = out;
    for name in SECRET_PARAMS {
        let lower = masked.to_ascii_lowercase();
        let mut next = String::with_capacity(masked.len());
        let mut start = 0;
        let mut rest = masked.as_str();
        while let Some(pos) = lower[start..].find(name) {
            let name_start = start + pos;
            let name_end = name_start + name.len();
            next.push_str(&rest[..pos + name.len()]);
            rest = &rest[pos + name.len()..];
            start = name_end;
            // A name inside a word is no parameter: its value stays, the
            // scan goes on.
            if name_start > 0 && masked.as_bytes()[name_start - 1].is_ascii_alphanumeric() {
                continue;
            }
            let end = rest
                .find(|c: char| c == '&' || c.is_whitespace())
                .unwrap_or(rest.len());
            next.push_str("***");
            rest = &rest[end..];
            start += end;
        }
        // The rest of the line, the whole line when the name is not in it.
        next.push_str(rest);
        masked = next;
    }
    masked
}

/// The reason of a failed run: its error line when it has one, else the key
/// of its `Result`: `instance-failed-exit-code` (the status),
/// `instance-failed-signal` (the signal), `instance-failed-timeout`, or
/// `instance-failed-other` (the result).
pub fn failure_reason(failure: &UnitFailure) -> FailureReason {
    if let Some(line) = &failure.line {
        return FailureReason::Line(line.clone());
    }
    let status = failure.status.to_string();
    match failure.result.as_str() {
        "exit-code" => FailureReason::Keyed {
            key: crate::strings::key("instance-failed-exit-code"),
            args: vec![status],
        },
        "signal" => FailureReason::Keyed {
            key: crate::strings::key("instance-failed-signal"),
            args: vec![status],
        },
        "timeout" => FailureReason::Keyed {
            key: crate::strings::key("instance-failed-timeout"),
            args: vec![],
        },
        _ => FailureReason::Keyed {
            key: crate::strings::key("instance-failed-other"),
            args: vec![failure.result.clone()],
        },
    }
}
