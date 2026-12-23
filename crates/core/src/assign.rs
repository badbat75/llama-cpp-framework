// The render of one instance's `models@<id>.ini`: the `models.ini` pool cut to
// the model profiles the instance profile the record names lists, its `[<p>/<m>]`
// entry sections of `instance-profiles.ini` being that list (`render_profile`).
// A record the migration has not written names no instance profile, and the
// instance's section of `assignments.ini` cuts the pair `models.ini` and
// `models.ini.disabled` instead (`render`, the pre-IP4f shape).
//
// The manager owns that file: it renders it after the writes that re-render, and
// every instance again at its own start. The renders here are pure: texts in,
// text out.

use crate::ini;
use crate::instance_profiles;
use crate::profile_ids;
use std::collections::{BTreeMap, BTreeSet};

/// The text of one instance's `models@<id>.ini`.
///
/// - `enabled`: the text of `models.ini`, the pool's switched-on model profiles
/// - `disabled`: the text of `models.ini.disabled`, the switched-off ones
/// - `assignment`: the instance's section of `assignments.ini` as
///   `ini::text::section_text` hands it (its `[<id>]` header line included),
///   or `None` when the instance has no section. One key per assigned model profile
///   id: `inherit` follows the global switch, `on` and `off` are the explicit
///   override. The key `*` assigns every model profile of the pool, and an explicit
///   key wins over it. A header of its own is optional: a bare list of key
///   lines is the assignment. A key whose value is none of those three words
///   (a hand-edited `none`) is an absent key.
///
/// The pool's global `[*]` section comes first, always (assigned or not, and
/// taken from the file that holds it), then every assigned model profile that is in
/// effect on, in the pool's own order (`enabled` first, then `disabled`), each
/// section copied byte for byte from the file that holds it. A model profile with no
/// key and no `*` is not assigned, so it is not rendered; an assigned id the
/// pool does not hold renders nothing, so an instance with no assignment
/// section is given `[*]` alone. `*` is never a model profile id, so it never becomes
/// a section of its own. One id is one model profile, so an id the two pool files
/// both hold, or written twice in one file, in any letter case, is rendered
/// once, from the first copy: `models.ini` before `models.ini.disabled`.
///
/// The file opens with the one comment line saying it is generated, in the
/// ending style of `enabled`, or of `disabled` when `enabled` is empty
/// (`ini::detect_eol`). The copied sections keep their own bytes, and a
/// section whose last line has no ending of its own, the last one of a file
/// left unterminated, is given the render's, so the section that follows it
/// opens a line of its own.
pub fn render(enabled: &str, disabled: &str, assignment: Option<&str>) -> String {
    // The ending style comes from the pool's file that holds text, so an empty
    // `models.ini` takes the style of the file that has the pool.
    let eol = if enabled.is_empty() {
        ini::detect_eol(disabled)
    } else {
        ini::detect_eol(enabled)
    };
    let keys = assigned(assignment);
    let star = keys.get("*").map(String::as_str);
    let mut out = format!("{HEADER}{eol}");
    for pool in [enabled, disabled] {
        if let Some(text) = ini::text::section_text(pool, "*") {
            push_section(&mut out, &text, eol);
            break;
        }
    }
    // The ids rendered so far, lowered: the reader finds a section ignoring the
    // letter case, so a second copy of an id is the same model profile and renders
    // nothing.
    let mut rendered: BTreeSet<String> = BTreeSet::new();
    for (in_enabled, pool) in [(true, enabled), (false, disabled)] {
        // The global switch of this file's model profiles: the file that holds them
        // (`enabled` is the switched-on half of the pool), with `on` and `off`
        // under `*` replacing it for every model profile of the pool.
        let global = match star {
            Some("on") => true,
            Some("off") => false,
            _ => in_enabled,
        };
        for id in pool_ids(pool) {
            let on = match keys.get(&id) {
                // The model profile's own key wins over `*`; `inherit` follows the
                // global switch.
                Some(value) => is_on(value, global),
                None => keys.contains_key("*") && global,
            };
            if on && rendered.insert(id.to_lowercase()) {
                if let Some(text) = ini::text::section_text(pool, &id) {
                    push_section(&mut out, &text, eol);
                }
            }
        }
    }
    out
}

/// A copied section, and the render's line ending when the section's text ends
/// in the middle of a line (the last section of a file with no final break), so
/// the section written after it opens a line of its own.
fn push_section(out: &mut String, text: &str, eol: &'static str) {
    out.push_str(text);
    if !text.ends_with('\n') {
        out.push_str(eol);
    }
}

/// The header line of the generated file. Text written into a file, not shown
/// to anyone, so it stays here rather than in a strings file.
const HEADER: &str = "; Generated by pai-manager from the model profile pool: do not edit.";

/// One assignment value as a switch: `on` and `off` as the manager writes them,
/// `inherit` as the global one. Only these three reach here, `assigned` drops
/// the rest.
fn is_on(value: &str, global: bool) -> bool {
    match value {
        "on" => true,
        "off" => false,
        _ => global,
    }
}

/// The keys of an assignment section, exact case, its values read the way
/// `ini::parse_sections` reads them (trimmed, an inline comment dropped). No
/// section, no keys. A key whose value is not one of the three words the
/// manager writes is dropped: it assigns nothing, as if it were absent.
fn assigned(assignment: Option<&str>) -> BTreeMap<String, String> {
    let Some(text) = assignment else {
        return BTreeMap::new();
    };
    // A header of its own in front of the text: `parse_sections` keeps the
    // lines before the first header nowhere, so a key list written without one
    // (a hand-edited file) reads as nothing. The section the text has, if any,
    // is the LAST one and holds its keys.
    let sections = ini::parse_sections(&format!("[keys]\n{text}"));
    let mut keys = sections
        .last()
        .map(|section| section.keys.clone())
        .unwrap_or_default();
    keys.retain(|_, value| matches!(value.as_str(), "inherit" | "on" | "off"));
    keys
}

/// The model profile ids of a pool file, in the file's own order, `[*]` aside.
fn pool_ids(pool: &str) -> Vec<String> {
    ini::parse_sections(pool)
        .into_iter()
        .map(|section| section.id)
        .filter(|id| id != "*")
        .collect()
}

/// One model profile of the pool, with what one instance's assignment makes of
/// it: the `id` as the pool spells it, `value` the explicit key of
/// `assignments.ini` (`none` when the id has no key of its own, or a word the
/// render ignores), `via_all` true when the id has no key of its own and the
/// key `*` stands in for it, and `effective` true when the render emits the
/// id's section.
pub struct AssignmentRow {
    pub id: String,
    pub value: String,
    pub via_all: bool,
    pub effective: bool,
}

/// The pool and one instance's assignment, read as the rows the web UI lists:
/// the `*` the page shows (`inherit` when the render honours the key `*`,
/// `none` when it does not) and one row per model profile of the pool, in
/// `render`'s own order.
///
/// One rule, the render's: a row is effective when `render` emits the id's
/// section, so the effective rows are exactly the rendered sections, in the
/// render's order, and a page never needs a second copy of the render. The
/// spelling of the row is the pool's, of the first file that holds the id.
pub fn rows(
    enabled: &str,
    disabled: &str,
    assignment: Option<&str>,
) -> (String, Vec<AssignmentRow>) {
    let keys = assigned(assignment);
    let star = keys.get("*").map(String::as_str);
    let all = if keys.contains_key("*") {
        "inherit"
    } else {
        "none"
    }
    .to_string();
    let mut out: Vec<AssignmentRow> = Vec::new();
    // The ids of the rows so far, lowered, with their place: one id is one
    // model profile, so a copy in the other file, or a second spelling, is not
    // a row of its own.
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (in_enabled, pool) in [(true, enabled), (false, disabled)] {
        // The global switch, as `render` reads it.
        let global = match star {
            Some("on") => true,
            Some("off") => false,
            _ => in_enabled,
        };
        for id in pool_ids(pool) {
            // The id's own key, exact case, as `render` looks it up.
            let key = keys.get(&id);
            let on = match key {
                Some(value) => is_on(value, global),
                None => keys.contains_key("*") && global,
            };
            let row = AssignmentRow {
                id: id.clone(),
                value: key.cloned().unwrap_or_else(|| "none".to_string()),
                via_all: key.is_none() && keys.contains_key("*"),
                effective: on,
            };
            let lower = id.to_lowercase();
            if let Some(at) = seen.get(&lower) {
                // The row is the first copy of the id, where it sits in the
                // pool: the section `render` copies is that one. A second copy
                // the render emits makes the row effective.
                if on {
                    out[*at].effective = true;
                }
            } else {
                seen.insert(lower, out.len());
                out.push(row);
            }
        }
    }
    (all, out)
}

/// The text of one instance's `models@<id>.ini`, rendered from the instance
/// profile's shape (`ARCHITECTURE.md`, "Instance profiles", the placement and
/// memory amendment):
///
/// - `pool`: the text of `models.ini`, the one pool file
/// - `profiles`: the text of `instance-profiles.ini`
/// - `profile`: the instance profile the instance names, whose Shadows are the
///   model profiles it is given, each with its hardware keys
///
/// The pool's global `[*]` section comes first, always, copied byte for byte.
/// Then one section per Shadow of `profile`, in the file's order: the section of
/// its original from `pool` (bytes kept), under the Shadow's own name, followed
/// by the Shadow's hardware key lines. An entry with no `same-as`, whose
/// original the pool does not hold, or that is switched off (`enabled = false`)
/// renders nothing, so a profile with no Shadow is given `[*]` alone.
///
/// The Shadow wins: a key the original's section and the Shadow both name is
/// written ONCE, with the Shadow's value (a pool section that still carries a
/// moved key, from before the migration or from a hand edit, is the second
/// source, and a rendered section of two lines of one key is what the engine
/// reads as one).
///
/// The engine never sees a profile id (`ARCHITECTURE.md`, "Invariant: an engine
/// never sees a profile id"): a Shadow's section is written under its
/// `display-name`, and every key of [`profile_ids::NAME_KEYS`] is left out of
/// the render, the section's own and the Shadow's.
pub fn render_profile(pool: &str, profiles: &str, profile: &str) -> String {
    let eol = ini::detect_eol(pool);
    let mut out = format!("{HEADER}{eol}");
    if let Some(text) = ini::text::section_text(pool, "*") {
        push_section(&mut out, &text, eol);
    }
    let entries = instance_profiles::parse(profiles)
        .into_iter()
        .find(|p| p.id.eq_ignore_ascii_case(profile))
        .map(|p| p.entries)
        .unwrap_or_default();
    // The Shadows render in the pool's order of their originals, and within one
    // original in the file's order.
    let shadows = pool_ids(pool).into_iter().flat_map(|original| {
        entries
            .iter()
            .filter(|shadow| {
                shadow.enabled
                    && shadow
                        .same_as
                        .as_deref()
                        .is_some_and(|same| same.eq_ignore_ascii_case(&original))
            })
            .cloned()
            .collect::<Vec<_>>()
    });
    for shadow in shadows {
        let Some(original) = shadow.same_as.clone() else {
            continue;
        };
        let Some(text) = ini::text::section_text(pool, &original) else {
            continue;
        };
        let keys: Vec<(String, String)> = shadow
            .keys
            .into_iter()
            .filter(|(key, _)| !profile_ids::is_name_key(key))
            .collect();
        let entry_keys: Vec<String> = keys.iter().map(|(key, _)| key.clone()).collect();
        let (head, body) = split_header(&text);
        let name = shadow_served_name(pool, shadow.name.as_deref(), &original);
        let mut section = match name {
            // The header rewritten as the name the engine serves this model
            // under, keeping the header line's own ending.
            Some(name) => format!("[{name}]{}", line_ending(head)),
            None => head.to_string(),
        };
        for line in profile_ids::strip_name_keys(body).split_inclusive('\n') {
            // The section's own line of a key the entry names too: dropped, so
            // the key goes into the render once, with the entry's value. Only a
            // key line counts (the `=` right after the key), never a comment.
            if !entry_keys
                .iter()
                .any(|key| ini::line_starts_with_key(line, key))
            {
                section.push_str(line);
            }
        }
        for (key, value) in keys {
            section.push_str(&format!("{key} = {value}"));
            section.push_str(eol);
        }
        push_section(&mut out, &section, eol);
    }
    out
}

/// Whether two `models@<id>.ini` texts are the same preset (NB2): the same sections in the same
/// order, and in each the same keys with the same values, the repeats of one key in the same
/// order; line order of distinct keys, spacing, comments and line endings do not count.
pub fn same_preset(a: &str, b: &str) -> bool {
    preset_of(a) == preset_of(b)
}

/// The sections of a text in order, each with its keys and, per key, its values in line order.
/// Lines are read as `ini::parse_sections` reads them (a header's id trimmed, comment lines
/// skipped, a value cut at its inline comment); it keeps the repeats of a key, which a map drops.
fn preset_of(text: &str) -> Vec<(String, BTreeMap<String, Vec<String>>)> {
    let mut out: Vec<(String, BTreeMap<String, Vec<String>>)> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            out.push((name.trim().to_string(), BTreeMap::new()));
        } else if let (Some((_, keys)), Some((key, value))) =
            (out.last_mut(), crate::ini::key_of_line(t))
        {
            keys.entry(key).or_default().push(value);
        }
    }
    out
}

/// A section's text as its header line (its own ending included) and the rest.
fn split_header(text: &str) -> (&str, &str) {
    match text.find('\n') {
        Some(at) => text.split_at(at + 1),
        None => (text, ""),
    }
}

/// The line ending a line carries, empty when it has none (the file's last).
fn line_ending(line: &str) -> &str {
    &line[line.trim_end_matches(['\r', '\n']).len()..]
}

/// The name a model profile's section is served under: its
/// [`profile_ids::MODEL_NAME_KEY`] value, trimmed, when the pool has one;
/// `None` when the section has no name line, as a pool written before the
/// re-key, whose sections are already named.
pub fn served_name(pool: &str, id: &str) -> Option<String> {
    ini::section_keys(pool, id)
        .into_iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(profile_ids::MODEL_NAME_KEY))
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The name a Shadow of the model profile `original` is served under: its own
/// (`own`), else the original's [`served_name`]; `None` when neither names it,
/// so it is served under the original's section header.
pub fn shadow_served_name(pool: &str, own: Option<&str>, original: &str) -> Option<String> {
    own.filter(|name| !name.is_empty())
        .map(str::to_string)
        .or_else(|| served_name(pool, original))
}

#[cfg(test)]
#[path = "assign_tests.rs"]
mod tests;
