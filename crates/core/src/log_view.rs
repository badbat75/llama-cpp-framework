//! LV1: the lines of a log as the log screen shows them (ARCHITECTURE.md, "LV: the
//! log screen, read by a small observer service", "The lines: dropped, cleaned,
//! masked"). The same function serves every log, the Windows reader too.

#[cfg(test)]
#[path = "log_view_tests.rs"]
mod tests;

/// The most characters a shown line keeps, after the masking (ARCHITECTURE.md,
/// LV "Bounds": each line cut at 2 048 characters).
const LINE_CAP: usize = 2048;

/// The lines of `text` to show: the debug lines of an engine log dropped (with
/// their unprefixed continuations), the rest cleaned of escapes and control
/// characters, masked and cut at 2 048 characters. The level is read on the
/// cleaned line, so a leading colour code, control character or tab does not
/// hide a debug line or its continuation.
pub fn display_lines(text: &str, engine: bool) -> Vec<String> {
    display_lines_state(text, engine, false).0
}

/// [`display_lines`] entering with `dropping` already running: the text is the
/// continuation of a log whose earlier piece ended on a debug line, so its
/// leading unprefixed lines are the dropped body's and drop with it. Answers
/// the shown lines and whether the dropping still runs at the text's end, so a
/// reader of a file carries the state to its next piece. The state exists only
/// for engine logs: with `engine` false it is ignored and the answer's state is
/// false.
pub fn display_lines_state(text: &str, engine: bool, dropping: bool) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    let mut dropping = dropping && engine;
    for line in text.lines() {
        let cleaned = clean(line);
        if engine {
            match engine_level(&cleaned) {
                Some('D') => {
                    dropping = true;
                    continue;
                }
                Some(_) => dropping = false,
                None => {
                    if dropping {
                        continue;
                    }
                }
            }
        }
        out.push(mask(&cleaned).chars().take(LINE_CAP).collect());
    }
    (out, dropping)
}

/// The llama.cpp level of a line: `I`, `W`, `E` or `D`, `None` when the line
/// carries no real llama.cpp prefix. The optional router prefix comes off
/// first ([`without_router_prefix`]), then leading whitespace, then the stamp
/// in the exact shape `common/log.cpp` writes it ([`past_stamp`]), one space,
/// then the level on its own word. A prompt line such as `1. I think` carries
/// no such stamp and stays inside a dropped body.
fn engine_level(line: &str) -> Option<char> {
    let rest = without_router_prefix(line).trim_start();
    // A strict stamp shape keeps a prompt line inside a dropped body. A
    // hostile prompt writing a real-looking stamp line cannot be told apart
    // from the engine's own line: it ends the dropped body, and the lines
    // after it stay shown. That is the residual risk of the shape.
    let rest = past_stamp(rest)?;
    let level = rest.chars().next()?;
    if !matches!(level, 'I' | 'W' | 'E' | 'D') {
        return None;
    }
    let after = &rest[1..];
    if after.is_empty() || after.starts_with(char::is_whitespace) {
        Some(level)
    } else {
        None
    }
}

/// The rest of `line` past a stamp of the exact shape `common/log.cpp` writes
/// (`%d.%02d.%03d.%03d`, then one space): one or more digits, `.`, exactly
/// two digits, `.`, exactly three digits, `.`, exactly three digits. `None`
/// when `line` does not start with that shape.
fn past_stamp(line: &str) -> Option<&str> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    for count in [2usize, 3, 3] {
        if bytes.get(i) != Some(&b'.') {
            return None;
        }
        i += 1;
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i - start != count {
            return None;
        }
    }
    if bytes.get(i) != Some(&b' ') {
        return None;
    }
    line.get(i + 1..)
}

/// The line without its router prefix, the `[<port>] ` the router prints in
/// front of the child's line it forwards (`server-models.cpp`): the port is
/// right-aligned in five columns, so it may carry padding spaces. A line
/// without that shape comes back as it is.
fn without_router_prefix(line: &str) -> &str {
    let Some(after_open) = line.strip_prefix('[') else {
        return line;
    };
    let Some(close) = after_open.find(']') else {
        return line;
    };
    let (port, rest) = (&after_open[..close], &after_open[close + 1..]);
    let digits = port.trim_start_matches(' ');
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return line;
    }
    rest.trim_start()
}

/// The line cleaned for the screen: its escape sequences removed whole
/// ([`strip_escapes`]) and its control characters gone, so no line forges
/// another in the page or in the download (ARCHITECTURE.md, LV step 2).
pub(crate) fn clean(line: &str) -> String {
    strip_escapes(line)
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// The text without its escape sequences whole: an escape is `ESC [`, the
/// parameter and intermediate bytes and the final byte that ends the sequence
/// (the colours llama.cpp writes are of this shape), or `ESC` and the one byte
/// after it. The bytes of a sequence go whole, so no bracket of a colour
/// survives.
pub(crate) fn strip_escapes(text: &str) -> String {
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

/// A line without its secrets (ARCHITECTURE.md, LV step 3): the userinfo of a
/// URL, the values of the secret parameters ([`SECRET_PARAMS`]), the value
/// after `Bearer ` and after `Authorization:` (its JSON form too), a gateway
/// key text and any run of 64 hex digits, each replaced by `***`. BLs3's
/// failure line ([`crate::unit_failure`]) shares it: the user decided on
/// 2026-12-11 that `_` counts as part of a parameter name, so llama.cpp's
/// `size_key=32` stays readable.
pub(crate) fn mask(line: &str) -> String {
    let line = mask_secrets(line);
    let line = mask_bearer(&line);
    let line = mask_authorization(&line);
    let line = mask_key_texts(&line);
    mask_hex_runs(&line)
}

/// The parameter names whose value is a secret, masked in a line, in the
/// `name=value` form and the JSON form (`"name": value`, LV1d): the short
/// names, and the named secrets a provider writes with `_` in the name. The
/// `_` boundary skips `token=` inside `access_token=`, so each of those
/// carries its own entry; `size_key=` stays no `key=`.
const SECRET_PARAMS: [&str; 8] = [
    "api_key",
    "token",
    "key",
    "access_token",
    "refresh_token",
    "hf_token",
    "client_secret",
    "password",
];

/// A line without the secrets of its URLs and its secret parameters: the
/// userinfo (user and password) of a `scheme://user:pass@host` URL dropped, the
/// scheme and host kept, and the value of every parameter of [`SECRET_PARAMS`]
/// replaced by `***`. Plain string scanning: a URL's authority ends at
/// its path, query, fragment or the first whitespace and its userinfo ends at
/// the last `@` of the authority, a parameter's name matches case-insensitively
/// at a word boundary only (the char before it is the text's start, not
/// ASCII-alphanumeric and not `_`, the user's decision of 2026-12-11, so
/// `size_key=` is no `key=` and `monkey=` no `key=`). The `name=value` form's
/// value ends at the next `&` or whitespace; the JSON form's (`"name": value`,
/// the name in quotes of either kind, LV1d) is quoted, to the quote that
/// closes it ([`closing_quote`], an escaped quote not ending it, unclosed to
/// the end of the line), or unquoted, to the next `,`, `}` or whitespace. A
/// line that is itself a JSON string escapes its quotes (LV1e): a backslash
/// before a quote of the name and before the value's opening one is accepted,
/// and the escaped value ends at its closing `\"` ([`escaped_closing_quote`],
/// unclosed to the end of the line). A value that is a JSON object or a list
/// is masked only to its first separator, a known limit.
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
    // starts a word (the char before it is the text's start, not
    // ASCII-alphanumeric and not `_`), so `monkey=` is no `key=`.
    let mut masked = out;
    for name in SECRET_PARAMS {
        let lower = masked.to_ascii_lowercase();
        let bytes = masked.as_bytes();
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
            if name_start > 0 {
                let before = bytes[name_start - 1];
                if before.is_ascii_alphanumeric() || before == b'_' {
                    continue;
                }
            }
            // The `name=value` form: the `=` kept, the value to the next `&`
            // or whitespace goes.
            if bytes.get(name_end) == Some(&b'=') {
                let end = rest[1..]
                    .find(|c: char| c == '&' || c.is_whitespace())
                    .unwrap_or(rest.len() - 1);
                next.push_str(&rest[..1]);
                next.push_str("***");
                rest = &rest[end + 1..];
                start += end + 1;
                continue;
            }
            // The JSON form (LV1d): the name in quotes of one kind, the
            // closing quote here and the opening one before the name, then
            // optional whitespace, a colon and optional whitespace.
            if name_start == 0 {
                continue;
            }
            let open = bytes[name_start - 1];
            // The escaped form (LV1e): a backslash before the name's closing
            // quote, a line that is itself a JSON string escaping its quotes.
            let mut qe = name_end;
            if bytes.get(qe) == Some(&b'\\') {
                qe += 1;
            }
            let Some(&quote) = bytes.get(qe) else {
                continue;
            };
            if (quote != b'"' && quote != b'\'') || open != quote {
                continue;
            }
            let mut i = qe + 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if bytes.get(i) != Some(&b':') {
                continue;
            }
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            // The value: quoted, to the quote that closes it (an escaped
            // quote does not end it, [`closing_quote`]); escaped-quoted (a
            // backslash before the quote, LV1e), to its closing `\"`
            // ([`escaped_closing_quote`]); unquoted, to the next `,`, `}` or
            // whitespace.
            let vs = i - name_end;
            match bytes.get(i) {
                Some(&vq @ (b'"' | b'\'')) => {
                    let close = closing_quote(bytes, i, vq);
                    next.push_str(&rest[..vs + 1]);
                    next.push_str("***");
                    rest = &rest[close - name_end..];
                    start = close;
                }
                Some(&b'\\') if matches!(bytes.get(i + 1), Some(b'"' | b'\'')) => {
                    let close = escaped_closing_quote(bytes, i + 1);
                    next.push_str(&rest[..vs + 2]);
                    next.push_str("***");
                    rest = &rest[close - name_end..];
                    start = close;
                }
                _ => {
                    let end = rest[vs..]
                        .find(|c: char| c == ',' || c == '}' || c.is_whitespace())
                        .map_or(rest.len(), |p| vs + p);
                    next.push_str(&rest[..vs]);
                    next.push_str("***");
                    rest = &rest[end..];
                    start += end;
                }
            }
        }
        // The rest of the line, the whole line when the name is not in it.
        next.push_str(rest);
        masked = next;
    }
    masked
}

/// The offset of the quote that closes a value: from the opening quote (`from`),
/// a backslash escapes the byte after it, so `\"` inside a double-quoted value
/// does not close it and `\\"` does; the first byte equal to `quote` that is
/// not escaped closes it. [`bytes::len`] when no quote closes it: the value
/// then runs to the end of the line.
fn closing_quote(bytes: &[u8], from: usize, quote: u8) -> usize {
    let mut i = from + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
        } else if bytes[i] == quote {
            return i;
        } else {
            i += 1;
        }
    }
    bytes.len()
}

/// The offset of the backslash of the `\"` that closes an escaped value
/// (LV1e): from the opening quote's position (`from`), the first `"` whose
/// preceding byte is a backslash closes it; [`bytes::len`] when none does, the
/// value then running to the end of the line.
fn escaped_closing_quote(bytes: &[u8], from: usize) -> usize {
    let mut i = from + 1;
    while i < bytes.len() {
        if bytes[i] == b'"' && bytes[i - 1] == b'\\' {
            return i - 1;
        }
        i += 1;
    }
    bytes.len()
}

/// The line with the value after the word `Bearer`, matched without case,
/// replaced by `***`: the word keeps its place and the casing it was written
/// with, the run of non-whitespace characters past the whitespace after the
/// word goes, when a value follows; a word with no value after it stays.
fn mask_bearer(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    // The word is found in a lowercase copy of the line, which keeps the byte
    // offsets, as in [`mask_secrets`]: the copy is made once and the scan
    // carries its offset, so a long line is not copied again at every match.
    let lower = line.to_ascii_lowercase();
    let mut pushed = 0;
    let mut scan = 0;
    while let Some(pos) = lower[scan..].find("bearer") {
        let at = scan + pos;
        let word_end = at + "bearer".len();
        let after = &line[word_end..];
        // The value is the run of non-whitespace characters past the
        // whitespace after the word; the word needs no whitespace of its own,
        // so a value glued to the word goes too.
        let ws = after.len() - after.trim_start().len();
        let value = &after[ws..];
        let value_end = value
            .find(|c: char| c.is_whitespace())
            .unwrap_or(value.len());
        if value_end == 0 {
            // No value after the word: the word stays, the scan goes on.
            out.push_str(&line[pushed..word_end]);
            pushed = word_end;
            scan = word_end;
            continue;
        }
        out.push_str(&line[pushed..word_end]);
        out.push_str(&after[..ws]);
        out.push_str("***");
        pushed = word_end + ws + value_end;
        scan = pushed;
    }
    out.push_str(&line[pushed..]);
    out
}

/// The line with the value after `Authorization:` replaced by `***`, the name
/// matched without case (its written casing kept): the value that follows the
/// name goes whole, to the end of the line (an HTTP header value ends at the
/// line break), when a value follows. The JSON form goes too, matched without
/// case: the name in double or single quotes, optional whitespace, the colon,
/// optional whitespace and the value in quotes of either kind, its value to
/// the quote that closes it, an escaped quote not ending it (LV1d,
/// [`closing_quote`]).
fn mask_authorization(line: &str) -> String {
    // The JSON form first. The name is found in a lowercase copy of the line,
    // which keeps the byte offsets, as in [`mask_secrets`]: the copy is made
    // once and the scan carries its offset, so a long line is not copied
    // again at every match.
    let lower = line.to_ascii_lowercase();
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut pushed = 0;
    let mut scan = 0;
    while let Some(pos) = lower[scan..].find("authorization") {
        let at = scan + pos;
        // The name sits in its quotes: a double or a single quote before it.
        let name_quote = match at.checked_sub(1).and_then(|i| bytes.get(i)) {
            Some(&b'"') => b'"',
            Some(&b'\'') => b'\'',
            _ => {
                scan = at + 1;
                continue;
            }
        };
        let mut i = at + "authorization".len();
        // The name's closing quote, of the same kind as the one before it.
        if bytes.get(i) != Some(&name_quote) {
            scan = i;
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if bytes.get(i) != Some(&b':') {
            scan = i;
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        // The value's opening quote, of either kind; its value goes to the
        // quote that closes it, of the same kind, an escaped quote not ending
        // it (LV1d, [`closing_quote`]).
        let value_quote = match bytes.get(i) {
            Some(&b'"') => b'"',
            Some(&b'\'') => b'\'',
            _ => {
                scan = i;
                continue;
            }
        };
        let value_end = closing_quote(bytes, i, value_quote);
        i += 1;
        out.push_str(&line[pushed..i]);
        out.push_str("***");
        // The scan goes on at the quote that closes the value, kept as it is,
        // or at the end of the line when no quote closes it.
        pushed = value_end;
        scan = pushed;
    }
    out.push_str(&line[pushed..]);
    // The header form: the name, then the value to the end of the line, found
    // in a lowercase copy of the JSON-masked text, made once, as above.
    const HEADER_NAME: &str = "authorization:";
    let json_masked = out;
    let lower = json_masked.to_ascii_lowercase();
    let mut out = String::with_capacity(json_masked.len());
    let mut pushed = 0;
    let mut scan = 0;
    while let Some(pos) = lower[scan..].find(HEADER_NAME) {
        let at = scan + pos;
        let name_end = at + HEADER_NAME.len();
        let after = &json_masked[name_end..];
        let ws = after.len() - after.trim_start().len();
        if ws == after.len() {
            // No value after the name: the name stays, the scan goes on.
            out.push_str(&json_masked[pushed..name_end]);
            pushed = name_end;
            scan = name_end;
            continue;
        }
        out.push_str(&json_masked[pushed..name_end]);
        out.push_str(&after[..ws]);
        out.push_str("***");
        // The value runs to the end of the line: nothing follows it.
        return out;
    }
    out.push_str(&json_masked[pushed..]);
    out
}

/// The length of a gateway key text, `pai_<8 hex>_<64 hex>`.
const KEY_TEXT_LEN: usize = 4 + 8 + 1 + 64;

/// The line with every gateway key text replaced by `***`: the well-formed key
/// texts [`crate::api_keys::key_id`] accepts, redacted as the gateway's own
/// request log redacts them.
fn mask_key_texts(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("pai_") {
        out.push_str(&rest[..at]);
        let candidate = &rest[at..];
        match candidate.get(..KEY_TEXT_LEN) {
            Some(key) if crate::api_keys::key_id(key).is_some() => {
                out.push_str("***");
                rest = &candidate[KEY_TEXT_LEN..];
            }
            _ => {
                out.push_str("pai_");
                rest = &candidate[4..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The line with every run of 64 or more hex digits, upper or lower case,
/// replaced by `***`: a bare secret, a SHA-256 of a key's text among them,
/// redacted as the gateway's own request log redacts them.
fn mask_hex_runs(line: &str) -> String {
    fn flush(out: &mut String, run: &mut String) {
        if run.len() >= 64 {
            out.push_str("***");
        } else {
            out.push_str(run);
        }
        run.clear();
    }
    let mut out = String::with_capacity(line.len());
    let mut run = String::new();
    for ch in line.chars() {
        if ch.is_ascii_hexdigit() {
            run.push(ch);
        } else {
            flush(&mut out, &mut run);
            out.push(ch);
        }
    }
    flush(&mut out, &mut run);
    out
}
