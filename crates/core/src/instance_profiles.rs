//! The instance profiles: the pool file `instance-profiles.ini`, one `[<p>]`
//! section per instance profile holding its `ServerProfile`, and one `[<p>/<m>]`
//! section per model profile the profile lists, holding that model's placement
//! and memory keys (`ARCHITECTURE.md`, "Instance profiles", the placement and
//! memory amendment). The entry sections ARE the model list, in their order: the
//! file holds no `Models` key. Pure code: texts in, texts out, no path read.
//!
//! The readers and the section edits are pure: `parse` answers the text as
//! profiles, and every edit answers a text of the same shape, in the file's
//! own line-ending style, leaving what it does not touch where it is.

use crate::assign;
use crate::ini;
use crate::profile_ids;
use std::collections::{BTreeMap, BTreeSet};

/// The key of a `[<p>]` section that names the server profile, spelled as the
/// instance record spells its key of the same name.
const SERVER_PROFILE: &str = "ServerProfile";

/// One model entry `[<p>/<m>]`: the model profile id and the entry's keys, in
/// the file's own order. An entry with no keys is a member of the profile all
/// the same (membership is the presence of the section).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub model: String,
    pub keys: Vec<(String, String)>,
    /// The model profile id a Shadow names with `same-as`; None for a plain
    /// entry.
    pub same_as: Option<String>,
    /// The served name a Shadow names with `display-name`.
    pub name: Option<String>,
    /// False when the entry carries `enabled = false` (any letter case).
    pub enabled: bool,
}

/// The key naming the original a Shadow copies.
pub const SAME_AS: &str = "same-as";

/// The key switching a Shadow off: `false` (any letter case) reads as off, any
/// other value, or no line, as on.
pub const ENABLED: &str = "enabled";

/// The Shadows of `original` in `text`: each entry whose `same-as` names it
/// (any letter case), as (instance profile id, entry id), in the file's order.
pub fn shadows_of(text: &str, original: &str) -> Vec<(String, String)> {
    parse(text)
        .into_iter()
        .flat_map(|profile| {
            let id = profile.id.clone();
            profile
                .entries
                .into_iter()
                .filter(|entry| {
                    entry
                        .same_as
                        .as_deref()
                        .is_some_and(|same| same.eq_ignore_ascii_case(original))
                })
                .map(move |entry| (id.clone(), entry.model))
        })
        .collect()
}

/// What an argument naming an entry of one instance profile answers (STEP 31).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryMatch {
    /// The one entry it names, by its section id.
    One(String),
    /// No entry of the profile answers to it.
    None,
    /// Several Shadows of one model: their ids, in the file's order.
    Several(Vec<String>),
}

/// The entry of the instance profile `profile` that `arg` names in `text`: an
/// entry id, else the entries whose Shadow name or whose model id (`same-as`) is
/// `arg`, in any letter case; one entry is `One`, several (a name that is also
/// another Shadow's model id, for one) are [`EntryMatch::Several`].
pub fn resolve_entry(text: &str, profile: &str, arg: &str) -> EntryMatch {
    let Some(found) = parse(text)
        .into_iter()
        .find(|p| p.id.eq_ignore_ascii_case(profile))
    else {
        return EntryMatch::None;
    };
    if let Some(entry) = found
        .entries
        .iter()
        .find(|entry| entry.model.eq_ignore_ascii_case(arg))
    {
        return EntryMatch::One(entry.model.clone());
    }
    let hits = matching(&found.entries, |entry| {
        let named = entry
            .name
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case(arg));
        let served = entry
            .same_as
            .as_deref()
            .is_some_and(|same| same.eq_ignore_ascii_case(arg));
        named || served
    });
    if hits.is_empty() {
        EntryMatch::None
    } else {
        several_or_one(hits)
    }
}

/// The ids of the entries `keep` accepts, in the file's order.
fn matching(entries: &[Entry], keep: impl Fn(&Entry) -> bool) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| keep(entry))
        .map(|entry| entry.model.clone())
        .collect()
}

/// One id is `One`; several are `Several`, in the file's order.
fn several_or_one(mut ids: Vec<String>) -> EntryMatch {
    if ids.len() == 1 {
        EntryMatch::One(ids.remove(0))
    } else {
        EntryMatch::Several(ids)
    }
}

/// The name a Shadow takes when none is given (STEP 31): the model profile's
/// served name, each character outside the model profile id charset replaced by
/// `-`.
pub fn default_shadow_name(served: &str) -> String {
    served
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// The default name of a Shadow of the model profile `model` (STEP 31): the
/// model profile's served name in `names`, sanitised by [`default_shadow_name`];
/// the model's id when the names hold no such profile.
pub fn default_shadow_name_of(names: &[crate::client::ProfileName], model: &str) -> String {
    let served = names
        .iter()
        .find(|n| n.kind == "model" && n.id.eq_ignore_ascii_case(model))
        .map_or(model, |n| n.name.as_str());
    default_shadow_name(served)
}

/// The names a Shadow with a default name tries in order (STEP 31): `base`
/// itself, then `<base>_cp01`, `<base>_cp02`, up to `_cp99`.
pub fn shadow_name_candidates(base: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(base.to_string()).chain((1..=99).map(move |n| format!("{base}_cp{n:02}")))
}

/// `text` with every entry migrated to a Shadow: an entry `[<p>/<m>]` with no
/// `same-as` whose `<m>` is a section of `pool` becomes `[<p>/<s>]`, `<s>` an
/// id drawn from `random` that no entry of `<p>` holds, with `same-as = <m>`
/// and `display-name` = the served name of `<m>` (its pool `display-name`,
/// else `<m>`) first, its hardware keys after. An entry whose `<m>` is not in
/// `pool` is dropped; a Shadow whose `same-as` names no pool section is
/// pruned. None when `random` runs out before an id is drawn, and when `pool`
/// holds no section at all (nothing to convert to).
pub fn migrate_to_shadows(
    text: &str,
    pool: &str,
    random: &mut dyn Iterator<Item = [u8; 4]>,
) -> Option<String> {
    // A pool with no section holds no model to convert an entry to: answer
    // nothing rather than drop or prune every entry.
    if ini::parse_sections(pool).is_empty() {
        return None;
    }
    let eol = ini::detect_eol(text);
    // The text in blocks: the lines before the first header, then each section
    // with its header line.
    let mut blocks: Vec<(Option<&str>, Vec<&str>)> = vec![(None, Vec::new())];
    let (mark, unmarked) = ini::split_bom(text);
    for line in unmarked.split_inclusive('\n') {
        if header_name(line).is_some() {
            blocks.push((Some(line), Vec::new()));
        } else if let Some((_, body)) = blocks.last_mut() {
            body.push(line);
        }
    }
    // The ids the node holds, lowered: every instance profile id and every model
    // part of the text (Shadows included), and every section id of the pool. A
    // drawn id is one of none of them, so it is unique on the node.
    let mut taken: BTreeSet<String> = ini::parse_sections(pool)
        .into_iter()
        .map(|section| section.id.to_lowercase())
        .collect();
    for (head, _) in &blocks {
        if let Some(name) = head.and_then(header_name) {
            let (profile, model) = name.split_once('/').unwrap_or((name, ""));
            taken.insert(profile.to_lowercase());
            if !model.is_empty() {
                taken.insert(model.to_lowercase());
            }
        }
    }
    let mut out = mark.to_string();
    for (head, body) in &blocks {
        let Some(head) = head else {
            out.extend(body.iter().copied());
            continue;
        };
        let Some((profile, model)) = entry_of_header(head) else {
            out.push_str(head);
            out.extend(body.iter().copied());
            continue;
        };
        match same_as_of(body) {
            // A Shadow stays while the pool still holds its original.
            Some(original) => {
                if ini::text::section_text(pool, &original).is_none() {
                    continue;
                }
                out.push_str(head);
                out.extend(body.iter().copied());
            }
            None => {
                if ini::text::section_text(pool, model).is_none() {
                    continue;
                }
                let id = draw_id(&mut taken, random)?;
                let name = assign::served_name(pool, model).unwrap_or_else(|| {
                    // The served name is the pool header's spelling, as the render writes it.
                    ini::parse_sections(pool)
                        .into_iter()
                        .find(|section| section.id.eq_ignore_ascii_case(model))
                        .map_or_else(|| model.to_string(), |section| section.id)
                });
                out.push_str(&format!("[{profile}/{id}]{eol}"));
                out.push_str(&format!("{SAME_AS} = {model}{eol}"));
                out.push_str(&format!("{} = {name}{eol}", profile_ids::MODEL_NAME_KEY));
                // The entry's own name and `same-as` lines are the ones written above.
                out.extend(body.iter().copied().filter(|line| {
                    !ini::key_of_line(line).is_some_and(|(key, _)| {
                        profile_ids::is_name_key(&key) || key.eq_ignore_ascii_case(SAME_AS)
                    })
                }));
            }
        }
    }
    Some(out)
}

/// The name a section header line names, trimmed; None for a line that is not
/// a header.
fn header_name(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .map(str::trim)
}

/// The profile and entry ids a `[<p>/<m>]` header line names; None for any
/// other header.
fn entry_of_header(line: &str) -> Option<(&str, &str)> {
    header_name(line)?.split_once('/')
}

/// The `same-as` a section's body names, when it names one.
fn same_as_of(body: &[&str]) -> Option<String> {
    body.iter().find_map(|line| {
        ini::key_of_line(line)
            .filter(|(key, value)| key.eq_ignore_ascii_case(SAME_AS) && !value.is_empty())
            .map(|(_, value)| value)
    })
}

/// The draws `draw_id` makes at most before it gives up on a source that keeps
/// answering ids the node holds.
const DRAW_TRIES: usize = 64;

/// An id not in `taken`, drawn from `random` and recorded in `taken`; None when
/// `random` runs out first, or when [`DRAW_TRIES`] draws in a row all hold a
/// taken id.
fn draw_id(
    taken: &mut BTreeSet<String>,
    random: &mut dyn Iterator<Item = [u8; 4]>,
) -> Option<String> {
    for _ in 0..DRAW_TRIES {
        let chunk = random.next()?;
        let id: String = chunk.iter().map(|byte| format!("{byte:02x}")).collect();
        if taken.insert(id.clone()) {
            return Some(id);
        }
    }
    None
}

/// One instance profile `[<p>]`: its id, its `ServerProfile` (None when the
/// section carries no such key), and its entries, in the file's own order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub server_profile: Option<String>,
    pub entries: Vec<Entry>,
}

/// The text of `instance-profiles.ini` as profiles, in the file's own order.
/// A `[<p>/<m>]` section is the entry `m` of the profile `p`, and opens `p`
/// when the file opens it nowhere, so an entry is never orphaned. A key of a
/// `[<p>]` section is read only when it is [`SERVER_PROFILE`]: the section
/// holds nothing else in this shape.
pub fn parse(text: &str) -> Vec<Profile> {
    let mut out: Vec<Profile> = Vec::new();
    // Each profile's id, lowered, and its place in `out`: one id is one
    // profile, as the section writers find one (any letter case).
    let mut places: BTreeMap<String, usize> = BTreeMap::new();
    // The section the lines read so far belong to: the profile's place, and the
    // entry its key lines feed (`None` for a `[<p>]` section).
    let mut current: Option<(usize, Option<usize>)> = None;
    for line in ini::split_bom(text).1.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(name) = t.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            let name = name.trim();
            let (id, model) = match name.split_once('/') {
                Some((profile, model)) => (profile, Some(model)),
                None => (name, None),
            };
            let place = *places.entry(id.to_lowercase()).or_insert_with(|| {
                out.push(Profile {
                    id: id.to_string(),
                    server_profile: None,
                    entries: Vec::new(),
                });
                out.len() - 1
            });
            let entry = match model {
                None => None,
                Some(model) => match out[place]
                    .entries
                    .iter()
                    .position(|e| e.model.eq_ignore_ascii_case(model))
                {
                    Some(at) => Some(at),
                    None => {
                        out[place].entries.push(Entry {
                            model: model.to_string(),
                            keys: Vec::new(),
                            same_as: None,
                            name: None,
                            enabled: true,
                        });
                        Some(out[place].entries.len() - 1)
                    }
                },
            };
            current = Some((place, entry));
            continue;
        }
        let Some((place, entry)) = current else {
            continue;
        };
        let Some((key, value)) = ini::key_of_line(t) else {
            continue;
        };
        match entry {
            None => {
                if key == SERVER_PROFILE {
                    out[place].server_profile = Some(value);
                }
            }
            Some(at) => {
                let entry = &mut out[place].entries[at];
                if key.eq_ignore_ascii_case(SAME_AS) {
                    entry.same_as = Some(value);
                } else if key.eq_ignore_ascii_case(profile_ids::MODEL_NAME_KEY) {
                    entry.name = Some(value);
                } else if key.eq_ignore_ascii_case(ENABLED) {
                    entry.enabled = !value.eq_ignore_ascii_case("false");
                } else {
                    entry.keys.push((key, value));
                }
            }
        }
    }
    out
}

/// The section name of `model`'s entry under `profile`.
pub(crate) fn entry_name(profile: &str, model: &str) -> String {
    format!("{profile}/{model}")
}

/// The whole text in `eol`'s style: the section writers normalise, and a file
/// of one style stays a file of that style.
fn normalize(text: &str, eol: &'static str) -> String {
    let lf = text.replace("\r\n", "\n");
    if eol == "\r\n" {
        lf.replace('\n', "\r\n")
    } else {
        lf
    }
}

/// `text` with a section `[section]` holding `lines` appended, in the file's
/// own line-ending style `eol`, with a blank line in front when the file is
/// not empty ([`ini::text::push_separator`]). Every writer here answers a file `parse` reads.
fn append_section(text: &str, eol: &'static str, section: &str, lines: &[String]) -> String {
    let mut out = normalize(text, eol);
    ini::text::push_separator(&mut out, eol);
    out.push_str(&format!("[{section}]{eol}"));
    for line in lines {
        out.push_str(line);
        out.push_str(eol);
    }
    out
}

/// `text` with an instance profile `[<id>]` appended, its `ServerProfile` key
/// set to `server_profile`. A profile the text already has is left as it is:
/// its own `ServerProfile` line is its state, and a second section of the same
/// id would be a second source of it.
pub fn add_profile(text: &str, id: &str, server_profile: &str) -> String {
    if ini::text::section_text(text, id).is_some() {
        return text.to_string();
    }
    append_section(
        text,
        ini::detect_eol(text),
        id,
        &[format!("{SERVER_PROFILE} = {server_profile}")],
    )
}

/// `text` with an empty entry `[<profile>/<model>]` appended to `profile`. An
/// entry the text has is left alone, keys and all: adding a model a profile
/// already holds writes nothing.
pub fn add_entry(text: &str, profile: &str, model: &str) -> String {
    let section = entry_name(profile, model);
    if ini::text::section_text(text, &section).is_some() {
        return text.to_string();
    }
    append_section(text, ini::detect_eol(text), &section, &[])
}

/// `text` with the entry `[<profile>/<model>]` holding exactly `keys`, in that
/// order, after the `same-as` and `display-name` lines the entry already has
/// (a Shadow keeps its original and its name). The entry is written whole, so
/// it moves to the end of the file, and a profile that has no such entry gains
/// one.
pub fn set_entry_keys(text: &str, profile: &str, model: &str, keys: &[(String, String)]) -> String {
    let section = entry_name(profile, model);
    let eol = ini::detect_eol(text);
    let reserved = parse(text)
        .into_iter()
        .filter(|p| p.id.eq_ignore_ascii_case(profile))
        .flat_map(|p| p.entries)
        .find(|e| e.model.eq_ignore_ascii_case(model));
    let mut lines: Vec<String> = Vec::new();
    if let Some(entry) = reserved {
        if let Some(same) = entry.same_as {
            lines.push(format!("{SAME_AS} = {same}"));
        }
        if let Some(name) = entry.name {
            lines.push(format!("{} = {name}", profile_ids::MODEL_NAME_KEY));
        }
        if !entry.enabled {
            lines.push(format!("{ENABLED} = false"));
        }
    }
    // The entry's own `same-as`, name and `enabled` lines are written above and
    // stay: a key the caller names with any of them is dropped here.
    lines.extend(
        keys.iter()
            .filter(|(key, _)| {
                !key.eq_ignore_ascii_case(SAME_AS)
                    && !key.eq_ignore_ascii_case(ENABLED)
                    && !profile_ids::is_name_key(key)
            })
            .map(|(key, value)| format!("{key} = {value}")),
    );
    let stripped = ini::text::delete_section(text, &section).unwrap_or_else(|| text.to_string());
    append_section(&stripped, eol, &section, &lines)
}

/// Switches the Shadow `[<profile>/<shadow>]` on or off in `text`. Off writes
/// `enabled = false` after the section's `same-as` and `display-name` lines (or
/// right under its header); on removes the line. A state the Shadow has already
/// changes nothing, and the line ending of the file is kept.
pub fn set_entry_enabled(text: &str, profile: &str, shadow: &str, enabled: bool) -> String {
    let section = entry_name(profile, shadow);
    let eol = ini::detect_eol(text);
    if enabled {
        let out = ini::text::remove_key(text, &section, ENABLED);
        // A switched-off line that was the file's unterminated last line took
        // with it only its own text: the line ending before it is left over,
        // and the file ends as it did before the switch off.
        let last = text.rsplit('\n').next().unwrap_or("");
        let was_last = !text.ends_with('\n')
            && ini::key_of_line(last).is_some_and(|(key, _)| key.eq_ignore_ascii_case(ENABLED))
            && text.len() - out.len() == last.len();
        if was_last {
            if let Some(kept) = out.strip_suffix(eol) {
                return kept.to_string();
            }
        }
        return out;
    }
    let Some((start, end)) = ini::text::section_range(text, &section) else {
        return text.to_string();
    };
    let body = &text[start..end];
    // The state is the last `enabled` line, as `parse` reads it (any letter case).
    let state = body
        .split_inclusive('\n')
        .filter_map(ini::key_of_line)
        .rfind(|(key, _)| key.eq_ignore_ascii_case(ENABLED));
    if let Some((_, value)) = state {
        if value.eq_ignore_ascii_case("false") {
            return text.to_string();
        }
        return ini::text::set_key(text, &section, ENABLED, "false");
    }
    // The insertion point: the end of the last `same-as` or `display-name` line
    // of the section, else the end of its header line.
    let mut at = 0;
    let mut cursor = 0;
    for (index, line) in body.split_inclusive('\n').enumerate() {
        let line_end = cursor + line.len();
        let anchored = index == 0
            || ini::key_of_line(line).is_some_and(|(key, _)| {
                key.eq_ignore_ascii_case(SAME_AS)
                    || key.eq_ignore_ascii_case(profile_ids::MODEL_NAME_KEY)
            });
        if anchored {
            at = line_end;
        }
        cursor = line_end;
    }
    let at = start + at;
    let mut out = String::with_capacity(text.len() + ENABLED.len() + 10);
    out.push_str(&text[..at]);
    if text[..at].ends_with('\n') {
        out.push_str(&format!("{ENABLED} = false{eol}"));
    } else {
        out.push_str(&format!("{eol}{ENABLED} = false"));
    }
    out.push_str(&text[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::{
        add_entry, add_profile, default_shadow_name, migrate_to_shadows, parse, resolve_entry,
        set_entry_enabled, set_entry_keys, shadows_of, EntryMatch,
    };

    /// A pool file in its shape: two profiles, three entries, a comment, an
    /// empty entry, and a `Models` key left from the shape the design first
    /// proposed (the sections are the list, so it names nothing).
    fn fixture() -> String {
        [
            "; instance-profiles.ini",
            "[default]",
            "ServerProfile = default",
            "Models = gamma",
            "",
            "[default/alpha]",
            "; alpha on this deployment",
            "device = cuda0",
            "n-gpu-layers = 99",
            "",
            "[default/beta]",
            "",
            "[lab]",
            "ServerProfile = lab",
            "",
            "[lab/alpha]",
            "device = cpu",
            "",
        ]
        .join("\n")
    }

    /// The entry ids of a profile, in the order the parse read them.
    fn entry_models(profile: &super::Profile) -> Vec<String> {
        profile.entries.iter().map(|e| e.model.clone()).collect()
    }

    /// The entry's keys as pairs, for a readable compare.
    fn keys(entry: &super::Entry) -> Vec<(String, String)> {
        entry.keys.clone()
    }

    /// `ip1` criterion: `parse` reads the `[<p>]` section with its
    /// `ServerProfile` and the `[<p>/<m>]` entries of it, in the file's order;
    /// an empty entry is a member with no keys, a comment is no key, and the
    /// `Models` key of a profile section adds no entry.
    #[test]
    fn ip1_parse_reads_the_profile_and_entry_sections() {
        let profiles = parse(&fixture());
        let ids: Vec<String> = profiles.iter().map(|p| p.id.clone()).collect();
        assert_eq!(ids, ["default", "lab"], "the profiles are not these");
        assert_eq!(
            profiles[0].server_profile.as_deref(),
            Some("default"),
            "the [default] section's ServerProfile is not read"
        );
        assert_eq!(
            entry_models(&profiles[0]),
            ["alpha", "beta"],
            "the entries of [default] are not these, and a Models key adds none"
        );
        assert_eq!(
            keys(&profiles[0].entries[0]),
            [
                ("device".to_string(), "cuda0".to_string()),
                ("n-gpu-layers".to_string(), "99".to_string())
            ],
            "the entry's keys are not these, in the file's order"
        );
        assert!(
            profiles[0].entries[1].keys.is_empty(),
            "the empty [default/beta] entry holds keys: {:?}",
            profiles[0].entries[1]
        );
        assert_eq!(
            profiles[1].server_profile.as_deref(),
            Some("lab"),
            "the [lab] section's ServerProfile is not read"
        );
        assert_eq!(
            keys(&profiles[1].entries[0]),
            [("device".to_string(), "cpu".to_string())],
            "the same model under another profile reads its own entry"
        );
        for p in &profiles {
            assert!(
                !p.id.contains('/'),
                "the name [p/m] is read as a profile named {:?}: it splits",
                p.id
            );
        }
        assert_eq!(
            parse("[solo]\n").first().map(|p| p.id.as_str()),
            Some("solo"),
            "a profile section with no ServerProfile key is read all the same"
        );
        assert_eq!(
            parse("[solo]")
                .first()
                .and_then(|p| p.server_profile.as_deref()),
            None,
            "a profile section with no ServerProfile key reads a profile with none"
        );
        assert!(
            parse("").is_empty(),
            "an empty file reads no instance profile"
        );
    }

    /// `ip1` criterion: the section edit writes the shape `parse` reads: a
    /// profile with its `ServerProfile` line, an empty entry, an entry with
    /// keys in the order given, and a second profile that leaves the first
    /// one's entries where they are.
    #[test]
    fn ip1_the_section_edit_writes_the_shape_the_parse_reads() {
        let one = add_profile("", "default", "default");
        assert!(
            one.contains("ServerProfile = default"),
            "the profile section is not written with the key's own spelling: {one:?}"
        );
        let profiles = parse(&one);
        assert_eq!(
            profiles
                .iter()
                .map(|p| p.id.clone())
                .collect::<Vec<String>>(),
            ["default"],
            "the appended profile is not read back"
        );
        assert_eq!(
            profiles[0].server_profile.as_deref(),
            Some("default"),
            "the appended profile's ServerProfile is not read back"
        );
        assert!(
            profiles[0].entries.is_empty(),
            "a profile section alone holds entries"
        );

        let with_entry = add_entry(&one, "default", "alpha");
        let profiles = parse(&with_entry);
        assert_eq!(
            entry_models(&profiles[0]),
            ["alpha"],
            "the empty entry added is not read back"
        );
        assert!(
            profiles[0].entries[0].keys.is_empty(),
            "the entry added empty holds keys: {:?}",
            profiles[0].entries[0]
        );

        let filled = set_entry_keys(
            &with_entry,
            "default",
            "alpha",
            &[
                ("device".to_string(), "cuda0".to_string()),
                ("n-gpu-layers".to_string(), "99".to_string()),
            ],
        );
        let profiles = parse(&filled);
        assert_eq!(
            keys(&profiles[0].entries[0]),
            [
                ("device".to_string(), "cuda0".to_string()),
                ("n-gpu-layers".to_string(), "99".to_string())
            ],
            "the entry's keys are not the ones written, in that order"
        );

        let two = add_profile(&filled, "lab", "lab");
        let profiles = parse(&two);
        assert_eq!(
            profiles
                .iter()
                .map(|p| p.id.clone())
                .collect::<Vec<String>>(),
            ["default", "lab"],
            "the second profile appended is not read back after the first"
        );
        assert_eq!(
            profiles[1].server_profile.as_deref(),
            Some("lab"),
            "the second profile's ServerProfile is not read"
        );
        assert_eq!(
            entry_models(&profiles[0]),
            ["alpha"],
            "the profile appended after an entry swallowed that entry"
        );
        assert_eq!(
            keys(&profiles[0].entries[0]),
            [
                ("device".to_string(), "cuda0".to_string()),
                ("n-gpu-layers".to_string(), "99".to_string())
            ],
            "the profile appended after an entry moved that entry's keys"
        );
    }

    /// A pool of `alpha`, with the served name `Alpha`, and `beta`, with none.
    fn sh_pool() -> String {
        [
            "[alpha]",
            "display-name = Alpha",
            "model = /models/alpha.gguf",
            "",
            "[beta]",
            "model = /models/beta.gguf",
            "",
        ]
        .join("\n")
    }

    /// The ids a source draws, in order, as the id source of the migration.
    #[allow(clippy::unnecessary_to_owned)]
    fn draws(ids: &[[u8; 4]]) -> std::vec::IntoIter<[u8; 4]> {
        ids.to_vec().into_iter()
    }

    /// The entry ids of `profile` in `text`, in the file's order.
    fn entry_ids(text: &str, profile: &str) -> Vec<String> {
        parse(text)
            .into_iter()
            .find(|p| p.id == profile)
            .map(|p| p.entries.into_iter().map(|e| e.model).collect())
            .unwrap_or_default()
    }

    /// `sh1` criterion (parse): an entry with `same-as` and `display-name` reads
    /// both as the Shadow's original and served name, and its keys are the
    /// hardware keys alone.
    #[test]
    fn sh1_parse_reads_same_as_and_name_and_keeps_only_the_hardware_keys() {
        let text = "[default]\nServerProfile = default\n\n\
                    [default/3f9a2c1e]\nsame-as = alpha\ndisplay-name = Qwen4\ndevice = cuda0\n";
        let profiles = parse(text);
        let entry = &profiles[0].entries[0];
        assert_eq!(
            entry.model, "3f9a2c1e",
            "the Shadow's id is not its entry id"
        );
        assert_eq!(
            entry.same_as.as_deref(),
            Some("alpha"),
            "the Shadow's same-as is not read"
        );
        assert_eq!(
            entry.name.as_deref(),
            Some("Qwen4"),
            "the Shadow's display-name is not read"
        );
        assert_eq!(
            entry.keys,
            [("device".to_string(), "cuda0".to_string())],
            "the reserved lines are read as hardware keys"
        );
    }

    /// `sh1` criterion (shadows_of, failure path): an original no entry names
    /// has no Shadows.
    #[test]
    fn sh1_shadows_of_an_original_nothing_names_is_empty() {
        let text = "[default]\nServerProfile = default\n\n\
                    [default/3f9a2c1e]\nsame-as = alpha\ndisplay-name = Qwen4\n";
        assert_eq!(
            shadows_of(text, "gamma"),
            Vec::<(String, String)>::new(),
            "a Shadow is listed for an original it does not name"
        );
    }

    /// `sh1` criterion (shadows_of): every Shadow of the original, across
    /// instance profiles, in the file's order, whatever the letter case of its
    /// `same-as`; a Shadow of another original is not listed.
    #[test]
    fn sh1_shadows_of_lists_every_shadow_of_the_original_across_profiles() {
        let text = [
            "[default]",
            "ServerProfile = default",
            "",
            "[default/3f9a2c1e]",
            "same-as = alpha",
            "display-name = Qwen4",
            "",
            "[default/0badf00d]",
            "same-as = beta",
            "display-name = Other",
            "",
            "[default/0badf00e]",
            "same-as = Alpha",
            "display-name = Qwen4_v2",
            "",
            "[lab]",
            "ServerProfile = lab",
            "",
            "[lab/5c0ffee0]",
            "same-as = alpha",
            "display-name = Lab",
            "",
        ]
        .join("\n");
        let want: Vec<(String, String)> = vec![
            ("default".to_string(), "3f9a2c1e".to_string()),
            ("default".to_string(), "0badf00e".to_string()),
            ("lab".to_string(), "5c0ffee0".to_string()),
        ];
        assert_eq!(
            shadows_of(&text, "alpha"),
            want,
            "the Shadows of alpha are not these, in the file's order"
        );
    }

    /// `sh1` criterion (set_entry_keys): a save of a Shadow's hardware keys keeps
    /// its `same-as` and `display-name` lines, first in the entry.
    #[test]
    fn sh1_set_entry_keys_keeps_the_same_as_and_name_lines_first() {
        let text = "[default]\nServerProfile = default\n\n\
                    [default/3f9a2c1e]\nsame-as = alpha\ndisplay-name = Qwen4\ndevice = cuda0\n";
        let out = set_entry_keys(
            text,
            "default",
            "3f9a2c1e",
            &[("device".to_string(), "cpu".to_string())],
        );
        assert!(
            out.contains(
                "[default/3f9a2c1e]\nsame-as = alpha\ndisplay-name = Qwen4\ndevice = cpu\n"
            ),
            "the save dropped the Shadow's same-as or display-name, or moved them: {out:?}"
        );
    }

    /// Architect review of afe791fd (data, fail-closed): a pool with no section at
    /// all (the text a `models.ini` absent or empty reads as) must not drop an
    /// entry. The answer is refused (`None`) or the text unchanged, never a
    /// converted or pruned file.
    #[test]
    fn sh1_migrate_keeps_every_entry_when_the_pool_has_no_section_review() {
        let text = "[default]\nServerProfile = default\n\n[default/alpha]\ndevice = cuda0\n";
        for pool in ["", "; models.ini: no model here yet\n"] {
            let out = migrate_to_shadows(text, pool, &mut draws(&[[0x3f, 0x9a, 0x2c, 0x1e]]));
            match out {
                None => {}
                Some(out) => assert_eq!(
                    out, text,
                    "a pool with no section (pool {pool:?}) dropped or converted an entry: {out:?}"
                ),
            }
        }
    }

    /// `sh1` criterion (migration, failure path): an id source that runs out
    /// before an id is drawn gives no migrated text at all.
    #[test]
    fn sh1_migrate_answers_none_when_the_id_source_runs_out() {
        let text = "[default]\nServerProfile = default\n\n[default/alpha]\ndevice = cuda0\n";
        assert_eq!(
            migrate_to_shadows(text, &sh_pool(), &mut draws(&[])),
            None,
            "a migration with no id to draw answers text"
        );
    }

    /// `sh1` criterion (migration): each `[<p>/<m>]` with no `same-as` becomes a
    /// Shadow with a drawn id, `same-as = <m>`, the served name (the pool's
    /// `display-name`, else `<m>`) and its hardware keys kept in order; the
    /// profile keeps its `ServerProfile`.
    #[test]
    fn sh1_migrate_converts_each_listed_model_to_a_shadow_with_its_served_name() {
        let text = "[default]\nServerProfile = default\n\n\
                    [default/alpha]\ndevice = cuda0\nn-gpu-layers = 99\n\n\
                    [default/beta]\n";
        let out = migrate_to_shadows(
            text,
            &sh_pool(),
            &mut draws(&[[0x3f, 0x9a, 0x2c, 0x1e], [0x0b, 0xad, 0xf0, 0x0d]]),
        )
        .expect("the migration answers none with ids to draw");
        let profiles = parse(&out);
        assert_eq!(
            profiles[0].server_profile.as_deref(),
            Some("default"),
            "the migrated profile lost its ServerProfile: {out:?}"
        );
        assert_eq!(
            entry_ids(&out, "default"),
            ["3f9a2c1e", "0badf00d"],
            "the migrated entries are not the drawn ids, in the file's order: {out:?}"
        );
        let alpha = &profiles[0].entries[0];
        assert_eq!(
            alpha.same_as.as_deref(),
            Some("alpha"),
            "same-as of alpha: {out:?}"
        );
        assert_eq!(
            alpha.name.as_deref(),
            Some("Alpha"),
            "served name of alpha: {out:?}"
        );
        assert_eq!(
            alpha.keys,
            [
                ("device".to_string(), "cuda0".to_string()),
                ("n-gpu-layers".to_string(), "99".to_string())
            ],
            "the hardware keys of alpha are not kept in order: {out:?}"
        );
        let beta = &profiles[0].entries[1];
        assert_eq!(
            beta.same_as.as_deref(),
            Some("beta"),
            "same-as of beta: {out:?}"
        );
        assert_eq!(
            beta.name.as_deref(),
            Some("beta"),
            "a model with no pool display-name is served under its own id: {out:?}"
        );
        assert!(beta.keys.is_empty(), "beta gained keys: {out:?}");
    }

    /// `sh1` criterion (migration): an entry whose model the pool does not hold
    /// is dropped, and a Shadow whose `same-as` names no pool section is pruned;
    /// a Shadow the pool still holds stays as it is.
    #[test]
    fn sh1_migrate_drops_an_entry_of_a_missing_model_and_prunes_a_shadow_of_a_gone_original() {
        let text = [
            "[default]",
            "ServerProfile = default",
            "",
            "[default/ghost]",
            "device = cpu",
            "",
            "[default/0badf00d]",
            "same-as = ghost",
            "display-name = Old",
            "device = cpu",
            "",
            "[default/3f9a2c1e]",
            "same-as = alpha",
            "display-name = Alpha",
            "device = cuda0",
            "",
        ]
        .join("\n");
        let out = migrate_to_shadows(&text, &sh_pool(), &mut draws(&[]))
            .expect("nothing to draw, so the migration answers text");
        assert_eq!(
            entry_ids(&out, "default"),
            ["3f9a2c1e"],
            "the entries left are not the Shadow the pool still holds: {out:?}"
        );
    }

    /// `sh1` criterion (migration): the drawn id is one no entry of the same
    /// instance profile holds; a Shadow already there keeps its id.
    #[test]
    fn sh1_migrate_draws_an_id_no_entry_of_the_profile_holds() {
        let text = [
            "[default]",
            "ServerProfile = default",
            "",
            "[default/deadbeef]",
            "same-as = alpha",
            "display-name = Alpha",
            "",
            "[default/beta]",
            "",
        ]
        .join("\n");
        let out = migrate_to_shadows(
            &text,
            &sh_pool(),
            &mut draws(&[[0xde, 0xad, 0xbe, 0xef], [0x0b, 0xad, 0xf0, 0x0d]]),
        )
        .expect("two ids to draw, so the migration answers text");
        assert_eq!(
            entry_ids(&out, "default"),
            ["deadbeef", "0badf00d"],
            "the drawn id clashes with an entry of the profile, or the Shadow lost its id: {out:?}"
        );
    }

    /// `sh1` criterion (migration, node-wide ids): a drawn Shadow id clashes with
    /// no id the node holds: not a section id of the pool, not an entry id of
    /// another instance profile, not an instance profile id; the first free id
    /// drawn is the Shadow's.
    #[test]
    fn sh1_migrate_draws_a_free_id_past_every_id_the_node_holds() {
        let pool = format!("{}[3f9a2c1e]\nmodel = /models/x.gguf\n", sh_pool());
        let text = [
            "[default]",
            "ServerProfile = default",
            "",
            "[default/beta]",
            "device = cpu",
            "",
            "[lab/0badf00d]",
            "same-as = alpha",
            "display-name = Lab",
            "",
            "[cafef00d]",
            "ServerProfile = cafef00d",
            "",
        ]
        .join("\n");
        let out = migrate_to_shadows(
            &text,
            &pool,
            &mut draws(&[
                [0x3f, 0x9a, 0x2c, 0x1e],
                [0x0b, 0xad, 0xf0, 0x0d],
                [0xca, 0xfe, 0xf0, 0x0d],
                [0xde, 0xad, 0xbe, 0xef],
            ]),
        )
        .expect("a free id to draw, so the migration answers text");
        assert_eq!(
            entry_ids(&out, "default"),
            ["deadbeef"],
            "the Shadow took an id the node already holds, or no free one: {out:?}"
        );
    }

    /// `sh1` criterion (set_entry_keys, b): a save of hardware keys does not
    /// rewrite a Shadow's `same-as`: the entry keeps one `same-as` line, its own.
    #[test]
    fn sh1_set_entry_keys_cannot_rewrite_the_same_as() {
        let text = "[default]\nServerProfile = default\n\n\
                    [default/3f9a2c1e]\nsame-as = alpha\ndisplay-name = Qwen4\ndevice = cuda0\n";
        let out = set_entry_keys(
            text,
            "default",
            "3f9a2c1e",
            &[("same-as".to_string(), "beta".to_string())],
        );
        assert_eq!(
            out.lines()
                .filter(|l| l.starts_with("same-as"))
                .collect::<Vec<_>>(),
            ["same-as = alpha"],
            "a save rewrote or doubled the Shadow's same-as: {out:?}"
        );
    }

    /// `sh1` criterion (set_entry_keys, b): a save of hardware keys does not
    /// rewrite a Shadow's `display-name`: the entry keeps one name line, its own.
    #[test]
    fn sh1_set_entry_keys_cannot_rewrite_the_display_name() {
        let text = "[default]\nServerProfile = default\n\n\
                    [default/3f9a2c1e]\nsame-as = alpha\ndisplay-name = Qwen4\ndevice = cuda0\n";
        let out = set_entry_keys(
            text,
            "default",
            "3f9a2c1e",
            &[("display-name".to_string(), "Other".to_string())],
        );
        assert_eq!(
            out.lines()
                .filter(|l| l.starts_with("display-name"))
                .collect::<Vec<_>>(),
            ["display-name = Qwen4"],
            "a save rewrote or doubled the Shadow's display-name: {out:?}"
        );
    }

    /// `sh1` criterion (migration, case): a plain entry whose model spelling
    /// differs in case from its pool section header, with no pool display-name,
    /// becomes a Shadow whose `display-name` is the pool header's spelling.
    #[test]
    fn sh1_migrate_names_the_shadow_with_the_pool_header_spelling() {
        let pool = "[alpha]\nmodel = /models/alpha.gguf\n";
        let text = "[default]\nServerProfile = default\n\n[default/ALPHA]\ndevice = cuda0\n";
        let out = migrate_to_shadows(text, pool, &mut draws(&[[0x3f, 0x9a, 0x2c, 0x1e]]))
            .expect("one id to draw, so the migration answers text");
        let names: Vec<Option<String>> = parse(&out)
            .into_iter()
            .find(|p| p.id == "default")
            .map(|p| p.entries.into_iter().map(|e| e.name).collect())
            .unwrap_or_default();
        assert_eq!(
            names,
            [Some("alpha".to_string())],
            "the Shadow is named with the entry's spelling, not the pool header's: {out:?}"
        );
    }

    /// `sh1` criterion (migration): the migration of its own output is the
    /// output: no entry is left to convert, so it draws no id and writes the
    /// same text.
    #[test]
    fn sh1_migrate_of_its_own_output_is_a_no_op() {
        let text = "[default]\nServerProfile = default\n\n\
                    [default/alpha]\ndevice = cuda0\n\n[default/beta]\n";
        let once = migrate_to_shadows(
            text,
            &sh_pool(),
            &mut draws(&[[0x3f, 0x9a, 0x2c, 0x1e], [0x0b, 0xad, 0xf0, 0x0d]]),
        )
        .expect("two ids to draw, so the migration answers text");
        let twice = migrate_to_shadows(&once, &sh_pool(), &mut draws(&[]))
            .expect("nothing to draw, so the second migration answers text");
        assert_eq!(
            twice, once,
            "the migration of its own output changed the file"
        );
    }

    /// A pool of `gpu` with the entries `(id, display name, same-as)` each.
    fn s31_resolve_pool(entries: &[(&str, &str, &str)]) -> String {
        let mut text = String::from("[gpu]\nServerProfile = srv1\n\n");
        for (id, name, same) in entries {
            text.push_str(&format!(
                "[gpu/{id}]\nsame-as = {same}\ndisplay-name = {name}\n\n"
            ));
        }
        text
    }

    /// STEP 31 R4: an entry id is the first thing `resolve_entry` answers: a
    /// display name equal to another entry's id loses to that id.
    #[test]
    fn s31_r4_resolve_an_entry_id_beats_a_display_name() {
        let text = s31_resolve_pool(&[
            ("d4e5f6a7", "Other", "b2c3d4e5"),
            ("e5f6a7b8", "d4e5f6a7", "b2c3d4e5"),
        ]);
        assert_eq!(
            resolve_entry(&text, "gpu", "d4e5f6a7"),
            EntryMatch::One("d4e5f6a7".into()),
            "the id, not the entry named that way"
        );
    }

    /// STEP 31 R4: names and ids match ignoring letter case, and the profile's id too.
    #[test]
    fn s31_r4_resolve_ignores_case() {
        let text = s31_resolve_pool(&[("d4e5f6a7", "Alpha-tuned", "b2c3d4e5")]);
        assert_eq!(
            resolve_entry(&text, "GPU", "ALPHA-tuned"),
            EntryMatch::One("d4e5f6a7".into())
        );
        assert_eq!(
            resolve_entry(&text, "gpu", "B2C3D4E5"),
            EntryMatch::One("d4e5f6a7".into())
        );
    }

    /// STEP 31 review C: two Shadows whose display names are equal ignoring
    /// case are an ambiguous name, `Several` with both ids in the file's order,
    /// never the first one.
    #[test]
    fn s31_review_c_resolve_a_shared_display_name_is_several() {
        let text = s31_resolve_pool(&[
            ("d4e5f6a7", "Same", "b2c3d4e5"),
            ("e5f6a7b8", "same", "c3d4e5f6"),
        ]);
        assert_eq!(
            resolve_entry(&text, "gpu", "SAME"),
            EntryMatch::Several(vec!["d4e5f6a7".into(), "e5f6a7b8".into()]),
            "two Shadows named alike are not resolved to the first"
        );
    }

    /// STEP 31 R4: a model one Shadow serves is that Shadow; two are `Several`
    /// with their ids in the file's order; nothing else matches.
    #[test]
    fn s31_r4_resolve_one_same_as_is_one_and_two_are_several() {
        let text = s31_resolve_pool(&[
            ("d4e5f6a7", "Alpha-tuned", "b2c3d4e5"),
            ("e5f6a7b8", "Beta-one", "c3d4e5f6"),
            ("f6a7b8c9", "Alpha-small", "b2c3d4e5"),
        ]);
        assert_eq!(
            resolve_entry(&text, "gpu", "c3d4e5f6"),
            EntryMatch::One("e5f6a7b8".into())
        );
        assert_eq!(
            resolve_entry(&text, "gpu", "b2c3d4e5"),
            EntryMatch::Several(vec!["d4e5f6a7".into(), "f6a7b8c9".into()])
        );
        assert_eq!(
            resolve_entry(&text, "gpu", "ffffffff"),
            EntryMatch::None,
            "an argument no entry answers to"
        );
        assert_eq!(
            resolve_entry(&text, "nope", "c3d4e5f6"),
            EntryMatch::None,
            "a profile the pool does not hold"
        );
    }

    /// STEP 31 review 3: an argument that is one Shadow's display name AND the
    /// model id another Shadow serves (`same-as`) is ambiguous: `Several` with
    /// both entries in the file's order, never a silent pick of the named one.
    #[test]
    fn s31_review3_a_name_that_is_another_shadows_same_as_is_several() {
        let text =
            s31_resolve_pool(&[("aaaaaaaa", "beta", "alpha"), ("bbbbbbbb", "gamma", "beta")]);
        assert_eq!(
            resolve_entry(&text, "gpu", "beta"),
            EntryMatch::Several(vec!["aaaaaaaa".into(), "bbbbbbbb".into()]),
            "a display name equal to another Shadow's same-as lists both"
        );
    }

    /// STEP 31 R4: the default name keeps the Shadow name charset and turns
    /// every other character (space, non-ASCII) into `-`.
    #[test]
    fn s31_r4_default_shadow_name_turns_outside_characters_into_dashes() {
        assert_eq!(default_shadow_name("Gamma served"), "Gamma-served");
        assert_eq!(default_shadow_name("a/b:c"), "a-b-c");
        assert_eq!(default_shadow_name("Qwen3.8_27B-v2"), "Qwen3.8_27B-v2");
        assert_eq!(default_shadow_name("Café"), "Caf-");
    }

    /// A Shadow `[default/3f9a2c1e]` of `alpha` served as `Qwen4`, its line
    /// `enabled = <value>` after the name when `enabled` is Some, then one
    /// hardware key.
    fn sw_text(enabled: Option<&str>) -> String {
        let mut lines = vec![
            "[default]".to_string(),
            "ServerProfile = default".to_string(),
            String::new(),
            "[default/3f9a2c1e]".to_string(),
            "same-as = alpha".to_string(),
            "display-name = Qwen4".to_string(),
        ];
        if let Some(value) = enabled {
            lines.push(format!("enabled = {value}"));
        }
        lines.push("device = cuda0".to_string());
        lines.push(String::new());
        lines.join("\n")
    }

    /// 35a criterion (parse, a): `enabled = false` in any letter case reads as
    /// `Entry.enabled == false`, and the line is no key of the entry.
    #[test]
    fn sw35a_parse_reads_enabled_false_in_any_letter_case_and_keeps_it_out_of_keys() {
        for value in ["false", "False", "FALSE"] {
            let profiles = parse(&sw_text(Some(value)));
            let entry = &profiles[0].entries[0];
            assert!(
                !entry.enabled,
                "`enabled = {value}` does not read as a switched-off Shadow"
            );
            assert_eq!(
                entry.keys,
                [("device".to_string(), "cuda0".to_string())],
                "the enabled line of `{value}` reached the entry's keys"
            );
        }
    }

    /// 35a criterion (parse, b): no `enabled` line, or any other value, reads as
    /// on. Day-one guard: the parse reads every Shadow on today.
    #[test]
    fn sw35a_parse_reads_no_line_or_another_value_as_enabled() {
        for value in [None, Some("true"), Some("0"), Some("no"), Some("")] {
            let profiles = parse(&sw_text(value));
            assert!(
                profiles[0].entries[0].enabled,
                "a Shadow with {value:?} for enabled reads as switched off"
            );
        }
    }

    /// 35a criterion (set_entry_keys): the whole-entry save keeps an existing
    /// `enabled = false` line, after the same-as and display-name lines and
    /// before the keys the caller sends.
    #[test]
    fn sw35a_set_entry_keys_keeps_the_enabled_false_line() {
        let out = set_entry_keys(
            &sw_text(Some("false")),
            "default",
            "3f9a2c1e",
            &[("device".to_string(), "cpu".to_string())],
        );
        assert!(
            out.contains(
                "[default/3f9a2c1e]\nsame-as = alpha\ndisplay-name = Qwen4\nenabled = false\ndevice = cpu\n"
            ),
            "the whole-entry save dropped the enabled = false line: {out:?}"
        );
    }

    // ---- 35a group: set_entry_enabled ----

    /// 35a criterion (set_entry_enabled, a): switching a Shadow off adds the
    /// `enabled = false` line, and only that line.
    #[test]
    fn sw35a_set_entry_enabled_off_adds_the_line_and_nothing_else() {
        let out = set_entry_enabled(&sw_text(None), "default", "3f9a2c1e", false);
        assert_eq!(
            out,
            sw_text(Some("false")),
            "switching off does not write the enabled = false line in place"
        );
    }

    /// 35a criterion (set_entry_enabled, b): switching a Shadow on removes the
    /// line again.
    #[test]
    fn sw35a_set_entry_enabled_on_removes_the_line() {
        let out = set_entry_enabled(&sw_text(Some("false")), "default", "3f9a2c1e", true);
        assert_eq!(
            out,
            sw_text(None),
            "switching on does not remove the enabled line"
        );
    }

    /// 35a criterion (set_entry_enabled, c): off then on gives back the original
    /// bytes exactly, in LF and in CRLF files.
    #[test]
    fn sw35a_set_entry_enabled_off_then_on_gives_back_the_original_bytes() {
        for eol in ["\n", "\r\n"] {
            let text = sw_text(None).replace('\n', eol);
            let off = set_entry_enabled(&text, "default", "3f9a2c1e", false);
            let back = set_entry_enabled(&off, "default", "3f9a2c1e", true);
            assert_eq!(back, text, "off then on changed the bytes ({eol:?})");
        }
    }

    /// 35a criterion (set_entry_enabled, d): setting the state a Shadow already
    /// has changes nothing, in either direction.
    #[test]
    fn sw35a_set_entry_enabled_the_same_state_again_changes_nothing() {
        let on = sw_text(None);
        assert_eq!(
            set_entry_enabled(&on, "default", "3f9a2c1e", true),
            on,
            "switching on a Shadow that is on changed the text"
        );
        let off = sw_text(Some("false"));
        assert_eq!(
            set_entry_enabled(&off, "default", "3f9a2c1e", false),
            off,
            "switching off a Shadow that is off changed the text"
        );
    }

    /// A Shadow `[default/3f9a2c1e]` as `sw_text`, with `extra` lines between its
    /// display-name and its hardware key, in the order given.
    fn sw_with_lines(extra: &[&str]) -> String {
        let mut lines = vec![
            "[default]".to_string(),
            "ServerProfile = default".to_string(),
            String::new(),
            "[default/3f9a2c1e]".to_string(),
            "same-as = alpha".to_string(),
            "display-name = Qwen4".to_string(),
        ];
        lines.extend(extra.iter().map(|line| line.to_string()));
        lines.push("device = cuda0".to_string());
        lines.push(String::new());
        lines.join("\n")
    }

    /// 35a criterion: a file whose last line, the Shadow's last key, has no final
    /// newline; off then on gives back its bytes exactly, in LF and in CRLF.
    #[test]
    fn sw35a_set_entry_enabled_off_then_on_without_a_final_newline_gives_back_the_bytes() {
        for eol in ["\n", "\r\n"] {
            let text = sw_text(None).trim_end_matches('\n').replace('\n', eol);
            assert!(
                !text.ends_with('\n'),
                "the fixture still ends with a newline"
            );
            let off = set_entry_enabled(&text, "default", "3f9a2c1e", false);
            let back = set_entry_enabled(&off, "default", "3f9a2c1e", true);
            assert_eq!(
                back, text,
                "off then on of a file with no final newline changed the bytes ({eol:?})"
            );
        }
    }

    /// 35a criterion: a Shadow already off, written `Enabled = False` or
    /// `enabled = FALSE`, is off already: switching it off changes nothing.
    #[test]
    fn sw35a_set_entry_enabled_off_on_a_differently_cased_false_changes_nothing() {
        for line in ["Enabled = False", "enabled = FALSE"] {
            let text = sw_with_lines(&[line]);
            assert_eq!(
                set_entry_enabled(&text, "default", "3f9a2c1e", false),
                text,
                "switching off a Shadow that reads `{line}` changed the bytes"
            );
        }
    }

    /// 35a: switching off over an existing `enabled = true` or `enabled = 0`
    /// line rewrites that line in place: the result is the switched-off text,
    /// with no second enabled line.
    #[test]
    fn sw35a_set_entry_enabled_off_rewrites_an_existing_on_value_in_place() {
        for line in ["enabled = true", "enabled = 0"] {
            let text = sw_with_lines(&[line]);
            let out = set_entry_enabled(&text, "default", "3f9a2c1e", false);
            assert_eq!(
                out,
                sw_text(Some("false")),
                "switching off over `{line}` did not rewrite that line in place"
            );
        }
    }

    /// 35a: a `; enabled = false` comment line is not the key. The parse reads
    /// the Shadow as on, and switching it off keeps the comment and adds the
    /// real line, so switching on again gives the commented text back.
    #[test]
    fn sw35a_a_commented_enabled_line_is_not_the_key() {
        let text = sw_with_lines(&["; enabled = false"]);
        assert!(
            parse(&text)[0].entries[0].enabled,
            "a comment line reads as the enabled key"
        );
        let out = set_entry_enabled(&text, "default", "3f9a2c1e", false);
        assert!(
            !parse(&out)[0].entries[0].enabled,
            "switching off over a commented line did not add the real line: {out:?}"
        );
        assert_eq!(
            out.matches("; enabled = false").count(),
            1,
            "the comment line was lost or doubled: {out:?}"
        );
        assert_eq!(
            set_entry_enabled(&out, "default", "3f9a2c1e", true),
            text,
            "switching back on did not give the commented text back"
        );
    }

    /// 35a criterion: a Shadow whose section ends right after its display-name
    /// line, with no hardware key and no final newline (the anchor line is the
    /// file's last line): off then on gives back its bytes, LF and CRLF.
    #[test]
    fn sw35a_set_entry_enabled_off_then_on_when_the_anchor_line_is_the_last_line() {
        for eol in ["\n", "\r\n"] {
            let text = [
                "[default]",
                "ServerProfile = default",
                "",
                "[default/3f9a2c1e]",
                "same-as = alpha",
                "display-name = Qwen4",
            ]
            .join(eol);
            let off = set_entry_enabled(&text, "default", "3f9a2c1e", false);
            assert!(
                !parse(&off)[0].entries[0].enabled,
                "the switch off of a section ending on its name did not read as off ({eol:?}): {off:?}"
            );
            let back = set_entry_enabled(&off, "default", "3f9a2c1e", true);
            assert_eq!(
                back, text,
                "off then on of a section ending on its name changed the bytes ({eol:?})"
            );
        }
    }

    /// 35a: switching a Shadow that the file does not hold (no section of that
    /// id in the profile) answers the text unchanged.
    #[test]
    fn sw35a_set_entry_enabled_of_an_absent_section_answers_the_text_unchanged() {
        let text = sw_text(None);
        assert_eq!(
            set_entry_enabled(&text, "default", "0badf00d", false),
            text,
            "a switch of an absent section changed the text"
        );
    }

    /// Create a profile with a placed entry, then delete both the way the
    /// manager does (the entry first): the file is what it was.
    #[test]
    fn create_then_delete_a_profile_gives_the_bytes_back() {
        for eol in ["\n", "\r\n"] {
            for blanks in 0..3 {
                let before = format!("[a]\nServerProfile = default\n{}", "\n".repeat(blanks))
                    .replace('\n', eol);
                let keys = [("device".to_string(), "Vulkan0".to_string())];
                let created = add_entry(&add_profile(&before, "p", "default"), "p", "m");
                let placed = set_entry_keys(&created, "p", "m", &keys);
                let entry_gone = crate::ini::text::delete_section(&placed, "p/m").unwrap();
                let after = crate::ini::text::delete_section(&entry_gone, "p").unwrap();
                assert_eq!(after, before);
            }
        }
    }

    #[test]
    fn bom_the_first_entry_is_migrated_to_a_shadow() {
        let pool = "[m]\nmodel = /models/a.gguf\n";
        let text = "[p/m]\nctx-size = 4096\n";
        let migrate = |text: &str| {
            migrate_to_shadows(text, pool, &mut std::iter::once([1, 2, 3, 4])).expect("an id")
        };
        let plain = migrate(text);
        assert_ne!(plain, text, "the fixture migrates");
        assert_eq!(
            migrate(&format!("\u{feff}{text}")),
            format!("\u{feff}{plain}")
        );
    }
}
