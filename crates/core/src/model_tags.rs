//! The tags of the model profiles: `model-tags.ini`, one section per model
//! profile id, its `Tags` key the list (pure, MT1; `ARCHITECTURE.md` "Tags on
//! model profiles"). Texts in and out; the manager reads and writes the file,
//! and no other code reads it.

use crate::checks;
use crate::ini::{self, text};

/// The tags of profile `id` in `record`, as the list the key carries: an
/// absent section is no tags. The id matches in any letter case, the first
/// section of that id wins, and the list is read as [`checks::tags_list`]
/// reads it (a hand-written bad list is shown as read).
pub fn tags_of(record: &str, id: &str) -> Vec<String> {
    tags_in(&ini::parse_sections(record), id)
}

/// [`tags_of`] on a record already parsed.
pub fn tags_in(sections: &[ini::Section], id: &str) -> Vec<String> {
    sections
        .iter()
        .find(|section| section.id.eq_ignore_ascii_case(id))
        .and_then(|section| section.keys.get("Tags").map(|raw| checks::tags_list(raw)))
        .unwrap_or_default()
}

/// `record` with the `Tags` key of section `id` replaced by `tags`, joined with
/// `,`; an empty list removes the section. Every other byte stays. The section
/// is the one the record spells, in any letter case; a profile with no section
/// is appended under `id` as given, after a newline when the text lacks one.
pub fn set(record: &str, id: &str, tags: &[String]) -> String {
    let held = ini::parse_sections(record)
        .into_iter()
        .find(|section| section.id.eq_ignore_ascii_case(id))
        .map(|section| section.id);
    match (held, tags.is_empty()) {
        (Some(spelled), true) => text::delete_section(record, &spelled).unwrap_or_default(),
        (Some(spelled), false) => text::set_key(record, &spelled, "Tags", &tags.join(",")),
        (None, true) => record.to_string(),
        (None, false) => {
            // The record's own CRLF stays; any other text takes LF, as the
            // manager writes it.
            let eol = if record.contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            let mut out = record.to_string();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(eol);
            }
            out.push_str(&format!("[{id}]{eol}Tags = {}{eol}", tags.join(",")));
            out
        }
    }
}

/// `record` without the sections whose id is in neither text of `pool` (the
/// text of `models.ini`), any letter case; the other bytes stay. A record
/// whose every id the pool holds comes back equal.
pub fn prune(record: &str, pool: &str) -> String {
    let in_pool: Vec<String> = ini::parse_sections(pool)
        .into_iter()
        .map(|section| section.id.to_ascii_lowercase())
        .collect();
    let orphans: Vec<String> = ini::parse_sections(record)
        .into_iter()
        .map(|section| section.id)
        .filter(|id| !in_pool.contains(&id.to_ascii_lowercase()))
        .collect();
    let mut out = record.to_string();
    for id in orphans {
        while let Some(text) = text::delete_section(&out, &id) {
            out = text;
        }
    }
    out
}

#[cfg(test)]
#[path = "model_tags_tests.rs"]
mod tests;
