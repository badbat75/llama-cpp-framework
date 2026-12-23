//! The pure half of the migration to the model profile record (`ARCHITECTURE.md`,
//! "Engine-neutral model profiles", points 10 and 12). [`plan`] reads the texts of the record,
//! two pools and two Shadow pools, and answers the texts to write; the writes and the backups
//! are the caller's: the manager over both engines' pools, `pai` on macOS over its two
//! per-user files.

use crate::engine::Engine;
use crate::ini::{parse_sections, text};
use crate::instance_profiles::{shadow_name_candidates, SAME_AS};
use crate::model_pool::{neutral_key, split, NEUTRAL_KEYS};
use std::collections::BTreeMap;

/// The record's sections in file order: id and neutral keys.
type Record = Vec<(String, BTreeMap<String, String>)>;

/// What a run renamed or kept, for the caller to word.
#[derive(Debug)]
pub enum Note {
    /// The record name `old` of `id` was taken: it is `new` now.
    Renamed {
        id: String,
        old: String,
        new: String,
    },
    /// The form line `key` of `id` stays: the record holds `neutral` as `held`.
    Kept {
        id: String,
        key: String,
        neutral: &'static str,
        held: String,
    },
}

/// The profile whose name and every `_cpNN` of it are taken.
#[derive(Debug)]
pub struct NoFreeName(pub String);

/// What a run writes: `None` is a text that stays as it is. In the order of the pools given.
#[derive(Debug, Default)]
pub struct Plan {
    pub record: Option<String>,
    pub forms: [Option<String>; 2],
    pub shadows: [Option<String>; 2],
    /// One per rename or kept conflict.
    pub log: Vec<Note>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.record.is_none()
            && self.forms.iter().all(Option::is_none)
            && self.shadows.iter().all(Option::is_none)
    }
}

fn record_of(text: &str) -> Record {
    parse_sections(text)
        .into_iter()
        .map(|s| (s.id, s.keys))
        .collect()
}

fn record_text(record: &Record) -> String {
    let mut out = String::new();
    for (id, keys) in record {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("[{id}]\n"));
        for name in NEUTRAL_KEYS {
            if let Some(value) = keys.get(name) {
                out.push_str(&format!("{name} = {value}\n"));
            }
        }
    }
    out
}

/// `pool` with every neutral line whose key the record holds with another value replaced by a
/// comment line `; nb4-keep-<n>`, so the split leaves it in the form; `kept` holds the lines.
/// Where the record holds none, an earlier section of the pool (its id in another letter case)
/// holds the value for the later one.
/// A real comment collides only by spelling this exact marker; `restore` ignores a number that
/// indexes no kept line.
fn guard(
    engine: Engine,
    pool: &str,
    record: &Record,
    kept: &mut Vec<String>,
    notes: &mut Vec<Note>,
) -> String {
    let (mark, body) = crate::ini::split_bom(pool);
    let mut out = mark.to_string();
    let mut section: Option<String> = None;
    // The neutral values of the sections before this one, and of this one.
    let (mut earlier, mut own): (Record, Record) = (Vec::new(), Vec::new());
    for line in body.split_inclusive('\n') {
        let t = line.trim();
        if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            section = Some(name.trim().to_string());
            earlier.append(&mut own);
        } else if let (Some(id), Some((key, value)), false) = (
            &section,
            t.split_once('='),
            t.starts_with(';') || t.starts_with('#'),
        ) {
            let key = key.trim();
            let neutral = neutral_key(engine, key)
                .or_else(|| NEUTRAL_KEYS.iter().find(|n| **n == key).copied());
            let global = engine == Engine::LlamaCpp && id == "*";
            // A blank name is no name: the line goes, the record takes nothing from it.
            if neutral == Some("display-name") && value.trim().is_empty() && !global {
                continue;
            }
            let held = neutral.and_then(|n| {
                record
                    .iter()
                    .chain(&earlier)
                    .filter(|(rid, _)| rid.eq_ignore_ascii_case(id))
                    .find_map(|(_, keys)| keys.get(n))
                    .map(|v| (n, v))
            });
            if let (Some((n, held)), false) = (held, global) {
                if held != value.trim() && !is_own_rename(n, held, value.trim()) {
                    notes.push(Note::Kept {
                        id: id.clone(),
                        key: key.to_string(),
                        neutral: n,
                        held: held.clone(),
                    });
                    let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
                    out.push_str(&format!("; nb4-keep-{}{ending}", kept.len()));
                    kept.push(line.to_string());
                    continue;
                }
            }
            if let Some(n) = neutral {
                let value = BTreeMap::from([(n.to_string(), value.trim().to_string())]);
                own.push((id.clone(), value));
            }
        }
        out.push_str(line);
    }
    out
}

/// Whether `held` is the migration's own rename of `value`: the record's name is the form's
/// with a `_cpNN` suffix, which an earlier run wrote before it stopped.
fn is_own_rename(key: &str, held: &str, value: &str) -> bool {
    key == "display-name"
        && held
            .strip_prefix(value)
            .and_then(|rest| rest.strip_prefix("_cp"))
            .is_some_and(|n| n.len() >= 2 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A real `; nb4-keep-<n>` comment is replaced only when `n` indexes a kept line.
fn restore(form: &str, kept: &[String]) -> String {
    let mut out = String::new();
    for line in form.split_inclusive('\n') {
        let n = line
            .trim()
            .strip_prefix("; nb4-keep-")
            .and_then(|n| n.parse::<usize>().ok());
        match n.and_then(|n| kept.get(n)) {
            Some(original) => out.push_str(original),
            None => out.push_str(line),
        }
    }
    out
}

/// The id the two `pools` both hold, in any letter case: what the first migration refuses, as
/// one record section cannot be split out of two unrelated profiles. On a tree with the record
/// it is one profile with a form on each engine.
pub fn id_in_both(pools: [&str; 2]) -> Option<String> {
    let ids = |pool: &str| -> Vec<String> {
        parse_sections(pool)
            .into_iter()
            .map(|s| s.id)
            .filter(|id| id != "*")
            .collect()
    };
    let second = ids(pools[1]);
    ids(pools[0])
        .into_iter()
        .find(|id| second.iter().any(|other| other.eq_ignore_ascii_case(id)))
}

/// The plan for `record`, `pools` and `shadows`; an `Err` stops the step with nothing written.
pub fn plan(
    record: &str,
    pools: [(Engine, &str); 2],
    shadows: [&str; 2],
) -> Result<Plan, NoFreeName> {
    let before = record_of(record);
    let mut model = before.clone();
    let mut plan = Plan::default();
    for (i, (engine, pool)) in pools.into_iter().enumerate() {
        let mut kept = Vec::new();
        let guarded = guard(engine, pool, &model, &mut kept, &mut plan.log);
        let (rec, form) = split(engine, &guarded);
        for (id, keys) in record_of(&rec) {
            match model
                .iter_mut()
                .find(|(have, _)| have.eq_ignore_ascii_case(&id))
            {
                Some((_, held)) => {
                    for (key, value) in keys {
                        held.entry(key).or_insert(value);
                    }
                }
                None => model.push((id, keys)),
            }
        }
        let form = restore(&form, &kept);
        if form != pool {
            plan.forms[i] = Some(form);
        }
    }
    // The names: the earlier record keeps its name, the later one takes the first free
    // `<name>_cp01`; the Shadow without a name keeps the served one.
    let mut seen: Vec<String> = Vec::new();
    let mut renamed: Vec<(String, String)> = Vec::new();
    for (id, keys) in model.iter_mut() {
        let Some(name) = keys.get("display-name").cloned() else {
            continue;
        };
        if seen.contains(&name.to_lowercase()) {
            let free = shadow_name_candidates(&name)
                .find(|c| !seen.contains(&c.to_lowercase()))
                .ok_or_else(|| NoFreeName(id.clone()))?;
            plan.log.push(Note::Renamed {
                id: id.clone(),
                old: name.clone(),
                new: free.clone(),
            });
            renamed.push((id.clone(), name));
            keys.insert("display-name".to_string(), free.clone());
            seen.push(free.to_lowercase());
        } else {
            seen.push(name.to_lowercase());
        }
    }
    if model != before {
        plan.record = Some(record_text(&model));
    }
    for (i, text_in) in shadows.iter().enumerate() {
        let mut next = text_in.to_string();
        for section in parse_sections(text_in) {
            let named = section
                .keys
                .get(SAME_AS)
                .and_then(|same| renamed.iter().find(|(id, _)| id.eq_ignore_ascii_case(same)));
            if let (Some((_, old)), false) = (named, section.keys.contains_key("display-name")) {
                next = text::set_key(&next, &section.id, "display-name", old);
            }
        }
        if next != *text_in {
            plan.shadows[i] = Some(next);
        }
    }
    Ok(plan)
}
