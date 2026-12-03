//! The restore of the conversation snapshots at an instance's start: each model
//! the router loads at startup gets its dump back, when the dump matches the
//! weights it is loaded from. See ARCHITECTURE.md, "The restore at the instance's
//! start".

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::http::Endpoint;
use crate::slot_save::{
    dump_file_name, listed_models, out_of_budget, remaining, sidecar_name, sidecar_text, slot_post,
    Listed, Transfer,
};
use crate::strings;

/// How often the router's model states are read while models are still loading.
const POLL: Duration = Duration::from_secs(2);

/// The largest sidecar read. A sidecar is a few lines per weights file, so a
/// bigger one is not one the save wrote, and it is a mismatch.
const SIDECAR_MAX: u64 = 64 * 1024;

/// The query of a restore. `autoload=false` makes the router refuse a model it
/// has not loaded, rather than load it: only a model the router already loads
/// at startup is restored.
const RESTORE_QUERY: &str = "action=restore&autoload=false";

/// The one restore at a start: every model the router loads at startup whose
/// dump in `dir` matches, posted back within one `budget` for the whole run.
pub fn restore_startup(ep: Endpoint, dir: &Path, budget: Duration) -> (Vec<Transfer>, Vec<String>) {
    restore_startup_polling(ep, dir, budget, POLL)
}

/// [`restore_startup`] with the interval between two reads of the model states
/// given by the caller: the tests read them far more often than a start does.
pub(crate) fn restore_startup_polling(
    ep: Endpoint,
    dir: &Path,
    budget: Duration,
    poll: Duration,
) -> (Vec<Transfer>, Vec<String>) {
    let deadline = Instant::now() + budget;
    let listed = match remaining(deadline) {
        Some(left) => listed_models(&ep, left),
        None => Err(out_of_budget(ep.port, budget)),
    };
    let listed = match listed {
        Ok(listed) => listed,
        Err(e) => return (Vec::new(), vec![e]),
    };

    // The candidates are judged ONCE, before the wait, by design: a dump whose
    // sidecar or name cannot be restored is one line now, and only the rest are
    // waited for. The weights do not change during the wait, so the judgment holds.
    let mut lines = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    let mut reported = BTreeSet::new();
    for model in listed.iter().filter(|m| m.startup()) {
        let name = dump_file_name(&model.id);
        if !is_regular(&dir.join(&name)) {
            continue;
        }
        // Two listed ids that sanitize alike share one dump: it is not theirs
        // alone, so neither is restored from it.
        if let Some(other) = listed
            .iter()
            .find(|o| o.id != model.id && dump_file_name(&o.id) == name)
        {
            if reported.insert(name.clone()) {
                lines.push(strings::fill("restore-ambiguous", &[&model.id, &other.id]));
            }
            continue;
        }
        if !sidecar_matches(dir, &name, &model.preset) {
            lines.push(strings::fill("restore-mismatch", &[&model.id]));
            continue;
        }
        pending.push(model.id.clone());
    }

    let mut done = Vec::new();
    let mut first = Some(listed);
    while !pending.is_empty() {
        let Some(left) = remaining(deadline) else {
            break;
        };
        // The first read is the one the candidates were judged on, so the
        // loaded models among them go before any wait.
        let states = match first.take() {
            Some(states) => Some(states),
            None => listed_models(&ep, left).ok(),
        };
        // A read that fails mid-poll is tolerated: the next one is due after one poll.
        if let Some(states) = states {
            settle(&ep, &states, &mut pending, deadline, &mut done, &mut lines);
        }
        if pending.is_empty() {
            break;
        }
        let Some(left) = remaining(deadline) else {
            break;
        };
        std::thread::sleep(poll.min(left));
    }
    for id in &pending {
        lines.push(strings::fill("restore-unfinished", &[id]));
    }
    (done, lines)
}

/// One read of the router's states: every pending model that reads `loaded` is
/// posted, one at a time, in the router's order; `failed` (a load that failed,
/// reported as `unloaded` with `status.failed`) and `sleeping` are one line and
/// dropped; `unloaded` and `loading` keep waiting. A pending model the
/// list no longer holds is one line and dropped.
fn settle(
    ep: &Endpoint,
    states: &[Listed],
    pending: &mut Vec<String>,
    deadline: Instant,
    done: &mut Vec<Transfer>,
    lines: &mut Vec<String>,
) {
    for entry in states {
        if !pending.contains(&entry.id) {
            continue;
        }
        if entry.failed || entry.status == "sleeping" {
            pending.retain(|p| p != &entry.id);
            let state = if entry.failed { "failed" } else { "sleeping" };
            lines.push(strings::fill("restore-not-loaded", &[&entry.id, &state]));
            continue;
        }
        // `unloaded` and `loading` are not loaded yet: they keep waiting.
        if entry.status == "loaded" {
            // A model behind the deadline stays pending: it is one line at the end.
            let Some(left) = remaining(deadline) else {
                return;
            };
            pending.retain(|p| p != &entry.id);
            let name = dump_file_name(&entry.id);
            match slot_post(ep, RESTORE_QUERY, &entry.id, &name, left) {
                Ok(transfer) => done.push(transfer),
                Err(e) => lines.push(e),
            }
        }
    }
    pending.retain(|p| {
        let listed = states.iter().any(|e| &e.id == p);
        if !listed {
            lines.push(strings::fill("restore-gone", &[p]));
        }
        listed
    });
}

/// Whether `path` is a regular file: a symlink or a folder is not a dump, nor a
/// sidecar.
fn is_regular(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}

/// Whether the sidecar of the dump `name` matches the weights the router
/// reports in `preset` now. A missing, unreadable, oversized or different
/// sidecar does not match.
fn sidecar_matches(dir: &Path, name: &str, preset: &str) -> bool {
    let path = dir.join(sidecar_name(name));
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    if !meta.is_file() || meta.len() > SIDECAR_MAX {
        return false;
    }
    std::fs::read_to_string(&path).is_ok_and(|text| text == sidecar_text(preset))
}

#[cfg(test)]
#[path = "slot_restore_tests.rs"]
mod tests;
