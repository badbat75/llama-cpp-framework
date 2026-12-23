//! Engine-neutral model profiles (`ARCHITECTURE.md`, "Engine-neutral model profiles", NB1):
//! the neutral vocabulary, the split of an engine pool into the record and the form, and the
//! view that joins them back into the text of today's pool.

use crate::checks::{self, Refusal};
use crate::engine::Engine;
use crate::{ini, strata_cfg};

/// The neutral keys of a model profile record, in the design's order.
pub const NEUTRAL_KEYS: [&str; 8] = [
    "display-name",
    "temperature",
    "top-k",
    "top-p",
    "min-p",
    "presence-penalty",
    "repetition-penalty",
    "reasoning-effort",
];

/// llama.cpp's spellings that differ from the neutral key: (neutral, llama.cpp).
const LLAMA_CPP_NAMES: [(&str, &str); 2] = [
    ("temperature", "temp"),
    ("repetition-penalty", "repeat-penalty"),
];

/// The engine's own spelling of a neutral key; `None` for a key that is not neutral.
pub fn engine_key(engine: Engine, neutral: &str) -> Option<&'static str> {
    let neutral = NEUTRAL_KEYS.iter().find(|k| **k == neutral)?;
    if engine == Engine::LlamaCpp {
        if let Some((_, own)) = LLAMA_CPP_NAMES.iter().find(|(n, _)| n == neutral) {
            return Some(own);
        }
    }
    Some(neutral)
}

/// The neutral key an engine's spelling stands for; `None` for any other key.
pub fn neutral_key(engine: Engine, key: &str) -> Option<&'static str> {
    NEUTRAL_KEYS
        .iter()
        .find(|neutral| engine_key(engine, neutral) == Some(key))
        .copied()
}

/// One section of a text: its id (`None` for the lines before the first header) and its lines,
/// the header first, each with its own line ending.
struct Chunk<'a> {
    id: Option<String>,
    lines: Vec<&'a str>,
}

fn chunks(text: &str) -> Vec<Chunk<'_>> {
    // A byte order mark is a piece of its own before the first header: written
    // back first, never part of a record's section.
    let (mark, body) = ini::split_bom(text);
    let mut out = vec![Chunk {
        id: None,
        lines: vec![mark],
    }];
    for line in body.split_inclusive('\n') {
        let t = line.trim();
        match t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            Some(name) => out.push(Chunk {
                id: Some(name.trim().to_string()),
                lines: vec![line],
            }),
            None => out.last_mut().expect("a chunk").lines.push(line),
        }
    }
    out
}

/// The key and the whole right-hand side of a key line, verbatim but for the edges (an inline
/// comment, a `#` or a `;` in the value stay). Never a header or a comment line.
fn key_line(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    if t.starts_with('[') || t.starts_with(';') || t.starts_with('#') {
        return None;
    }
    let (key, rest) = t.split_once('=')?;
    Some((key.trim().to_string(), rest.trim().to_string()))
}

/// `[*]` is llama.cpp's form-level defaults: never split into the record. In a Strata pool it
/// is a section like any other.
fn is_global(engine: Engine, chunk: &Chunk) -> bool {
    engine == Engine::LlamaCpp && chunk.id.as_deref() == Some("*")
}

/// The neutral key a line's key stands for in a profile section: the engine's own spelling, or
/// the neutral one (llama-server reads `temperature` as `--temp`).
fn moved_key(engine: Engine, key: &str) -> Option<&'static str> {
    neutral_key(engine, key).or_else(|| NEUTRAL_KEYS.iter().find(|n| **n == key).copied())
}

/// Split an engine pool into `(record, form)`.
pub fn split(engine: Engine, pool: &str) -> (String, String) {
    let eol = ini::detect_eol(pool);
    let (mut record, mut form) = (String::new(), String::new());
    for chunk in chunks(pool) {
        let global = is_global(engine, &chunk);
        let mut neutral: Vec<(&'static str, String)> = Vec::new();
        for line in &chunk.lines {
            let found = if chunk.id.is_none() {
                None
            } else {
                key_line(line).and_then(|(key, value)| {
                    let n = if global {
                        neutral_key(engine, &key)
                    } else {
                        moved_key(engine, &key)
                    };
                    n.map(|n| (n, value))
                })
            };
            match found {
                // `[*]` stays in the form, its engine spellings renamed to the neutral ones.
                Some((n, value)) if global => {
                    let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
                    form.push_str(&format!("{n} = {value}{ending}"));
                }
                Some(found) => neutral.push(found),
                None => form.push_str(line),
            }
        }
        if let (Some(id), false) = (&chunk.id, neutral.is_empty()) {
            if !record.is_empty() {
                record.push_str(eol);
            }
            record.push_str(&format!("[{id}]{eol}"));
            for (key, value) in neutral {
                record.push_str(&format!("{key} = {value}{eol}"));
            }
        }
    }
    (record, form)
}

/// The text of the engine's pool from its record and form: each form section followed by the
/// record's neutral keys of the same id in the engine's names (once, in the first section of
/// that id), llama.cpp's `[*]` section's neutral keys translated to those names in place. A
/// record section with no form section is no section of the pool.
pub fn view(engine: Engine, record: &str, form: &str) -> String {
    let eol = ini::detect_eol(form);
    let records = chunks(record);
    let mut done: Vec<String> = Vec::new();
    let mut out = String::new();
    for chunk in chunks(form) {
        let Some(id) = &chunk.id else {
            chunk.lines.iter().for_each(|l| out.push_str(l));
            continue;
        };
        if is_global(engine, &chunk) {
            for line in &chunk.lines {
                match key_line(line)
                    .and_then(|(key, value)| engine_key(engine, &key).map(|own| (own, value)))
                {
                    Some((own, value)) => {
                        let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
                        out.push_str(&format!("{own} = {value}{ending}"));
                    }
                    None => out.push_str(line),
                }
            }
            continue;
        }
        let added: Vec<String> = if done.iter().any(|d| d.eq_ignore_ascii_case(id)) {
            Vec::new()
        } else {
            records
                .iter()
                .filter(|r| r.id.as_ref().is_some_and(|r| r.eq_ignore_ascii_case(id)))
                .flat_map(|r| r.lines.iter())
                .filter_map(|line| key_line(line))
                .filter_map(|(key, value)| {
                    engine_key(engine, &key).map(|own| format!("{own} = {value}{eol}"))
                })
                .collect()
        };
        done.push(id.clone());
        let body = chunk.lines.concat();
        if added.is_empty() {
            out.push_str(&body);
            continue;
        }
        let trimmed = body.trim_end_matches(['\r', '\n']);
        out.push_str(trimmed);
        out.push_str(eol);
        added.iter().for_each(|l| out.push_str(l));
        // The first line ending of the tail is the one already written above.
        let tail = &body[trimmed.len()..];
        let rest = tail
            .strip_prefix("\r\n")
            .or_else(|| tail.strip_prefix('\n'));
        out.push_str(rest.unwrap_or(tail));
    }
    out
}

/// The first key line of `text` that names llama.cpp's old spelling of a neutral key: the key
/// and the neutral one. Judged first, wherever it appears.
fn old_spelling(text: &str) -> Option<Refusal> {
    text.lines().filter_map(key_line).find_map(|(key, _)| {
        let neutral = neutral_key(Engine::LlamaCpp, &key).filter(|n| *n != key)?;
        Some(refusal(
            "model-profile-neutral-name",
            vec![key, neutral.to_string()],
        ))
    })
}

/// A record holding any key that is not neutral is refused.
pub fn check_record(record: &str) -> Result<(), Refusal> {
    if let Some(refused) = old_spelling(record) {
        return Err(refused);
    }
    match record
        .lines()
        .filter_map(key_line)
        .find(|(key, _)| !NEUTRAL_KEYS.contains(&key.as_str()))
    {
        Some((key, _)) => Err(refusal("model-profile-engine-key", vec![key])),
        None => Ok(()),
    }
}

/// A form holding a neutral key, or a llama.cpp form naming an engine spelling of one, is refused.
/// llama.cpp's `[*]` may hold neutral keys (never the old spellings).
pub fn check_form(engine: Engine, form: &str) -> Result<(), Refusal> {
    if engine == Engine::LlamaCpp {
        if let Some(refused) = old_spelling(form) {
            return Err(refused);
        }
    }
    for chunk in chunks(form) {
        if is_global(engine, &chunk) {
            continue;
        }
        if let Some((key, _)) = chunk
            .lines
            .iter()
            .filter_map(|l| key_line(l))
            .find(|(key, _)| NEUTRAL_KEYS.contains(&key.as_str()))
        {
            return Err(refusal("model-profile-neutral-in-form", vec![key]));
        }
    }
    Ok(())
}

/// `engine`'s value rules on the neutral key `key`, the refusal naming the neutral key.
pub fn check_value(engine: Engine, key: &str, value: &str) -> Result<(), Refusal> {
    if engine == Engine::Strata {
        return strata_cfg::check_model_value(key, value);
    }
    let Some(own) = engine_key(engine, key) else {
        return Ok(());
    };
    checks::model_key_value(own, value).map_err(|mut refused| {
        // The key the rule names comes first; a value spelled like it stays.
        if let Some(named) = refused.values.iter_mut().find(|named| *named == own) {
            *named = key.to_string();
        }
        refused
    })
}

fn refusal(key: &'static str, values: Vec<String>) -> Refusal {
    Refusal { key, values }
}

#[cfg(test)]
#[path = "model_pool_tests.rs"]
mod tests;
