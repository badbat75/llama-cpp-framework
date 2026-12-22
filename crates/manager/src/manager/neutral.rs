//! NB4 (`ARCHITECTURE.md`, "Engine-neutral model profiles", point 10): the manager's call of
//! the migration's pure half (`pai_core::neutral`), llama.cpp's pool first, then Strata's;
//! the writes, the backups and the `applied` re-stamp are `Manager::migrate_neutral`'s.

use pai_core::engine::Engine;
pub(super) use pai_core::neutral::{id_in_both, Plan};
use pai_core::neutral::{NoFreeName, Note};

pub(super) fn plan(record: &str, pools: [&str; 2], shadows: [&str; 2]) -> Result<Plan, String> {
    let pools = [(Engine::LlamaCpp, pools[0]), (Engine::Strata, pools[1])];
    pai_core::neutral::plan(record, pools, shadows)
        .map_err(|NoFreeName(id)| format!("no free name for {id}"))
}

/// The action log's line of a note.
pub(super) fn line(note: &Note) -> String {
    match note {
        Note::Renamed { id, old, new } => format!("{id}: renamed {old} to {new}"),
        Note::Kept {
            id,
            key,
            neutral,
            held,
        } => format!("{id}: {key} kept in the form, the record holds {neutral} = {held}"),
    }
}
