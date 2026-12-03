//! Generated ids and display names (`ARCHITECTURE.md`, "Amendment: generated
//! ids, instances named by label or engine:port" and "Amendment: generated
//! ids for every profile"): every id is 8 random lowercase hex digits, drawn
//! against the ids of the same kind, and an instance is shown by its label,
//! else `<engine> :<port>`, else its id. Pure code: the randomness is injected,
//! no path is read (UL1a, UR1).

/// Draw an id: for each 4-byte chunk of `random`, the chunk's 8 lowercase hex
/// digits with the bytes in order (the bytes `3f 9a 2c 1e` give `3f9a2c1e`),
/// skipping every chunk whose id `taken` says the node already holds. `None`
/// when the source runs out before an untaken id turns up. The caller draws
/// under the manager's `writing` lock and answers `taken` from every id of the
/// same kind on the node, so two concurrent creates never share an id
/// (`ARCHITECTURE.md`, "Collisions"). Every drawn id passes
/// `paths::valid_instance_id`.
pub fn generate_id(
    taken: impl Fn(&str) -> bool,
    random: &mut dyn Iterator<Item = [u8; 4]>,
) -> Option<String> {
    for chunk in random {
        let id: String = chunk.iter().map(|byte| format!("{byte:02x}")).collect();
        if !taken(&id) {
            return Some(id);
        }
    }
    None
}

/// True when `id` has the shape [`generate_id`] draws: 8 lowercase hex digits.
pub fn is_generated_id(id: &str) -> bool {
    id.len() == 8 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The name an instance is shown by, in the record `record` (the text of
/// `instances.ini`): its section's `Label` when set (a blank value is no
/// label, as the manager reads it), else `<engine> :<port>`, spelled with one
/// space (`llama.cpp :23620`), with the engine the section's `Engine` key
/// names, `llama.cpp` when it names none, and the port its `Port` key holds;
/// a section naming no port has no address to show, so it is shown by `id`.
pub fn instance_display(record: &str, id: &str) -> String {
    let keys = crate::ini::parse_sections(record)
        .into_iter()
        .find(|section| section.id == id)
        .map(|section| section.keys)
        .unwrap_or_default();
    let named = |key: &str| {
        keys.get(key)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    named("Label").unwrap_or_else(|| {
        // A section with no `Port` has no address to name: its id is the
        // name, the last fallback of the rule.
        let Some(port) = named("Port") else {
            return id.to_string();
        };
        let engine = named("Engine").unwrap_or_else(|| "llama.cpp".to_string());
        format!("{engine} :{port}")
    })
}

#[cfg(test)]
#[path = "ids_tests.rs"]
mod tests;
