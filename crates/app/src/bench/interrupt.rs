//! Ctrl-C (or SIGTERM, or a closed terminal) during `bench run`: put back what
//! the run changed, then exit.
//!
//! A run edits models.ini and owns llama-server for hours; left alone, the
//! signal ends the process with the model profile on a leg's value, and the next
//! restart serves that. Every key a run changes is registered here beside its
//! pending marker. The handler restores them newest first, removes their
//! markers and leaves llama-server as the run found it. A kill -9 or a power cut
//! never gets here: the markers are still what tells the next run.
//!
//! The one mutex is also the gate for whatever the main thread does to the
//! model profile and the server. The handler takes it and never lets go, so the main
//! thread, still running a leg, stops at its next edit or restart and cannot
//! undo the restore.

use crate::strings;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

struct Held {
    model_profile: String,
    key: String,
    restore: String,
    marker: PathBuf,
    /// `<profile>/<model>`: the entry holding the original, for a moved key.
    entry: Option<String>,
}

#[derive(Default)]
pub struct State {
    held: Vec<Held>,
    /// Whether llama-server ran before the first leg; `None` until then, when
    /// the run has not touched it.
    was_running: Option<bool>,
}

static STATE: Mutex<State> = Mutex::new(State {
    held: Vec::new(),
    was_running: None,
});

/// Hold this across an edit of models.ini or a stop or start of the server.
pub fn gate() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Call before the key changes, once its marker is on disk.
pub fn hold(model_profile: &str, key: &str, restore: &str, marker: PathBuf, entry: Option<String>) {
    gate().held.push(Held {
        model_profile: model_profile.to_string(),
        key: key.to_string(),
        restore: restore.to_string(),
        marker,
        entry,
    });
}

/// The key is back: forget it and remove its marker.
pub fn release(marker: &Path) {
    let mut state = gate();
    state.held.retain(|h| h.marker != marker);
    let _ = std::fs::remove_file(marker);
}

/// Only the first call counts: a later sweep of the same run sees the server
/// the previous sweep put back, the first one sees the machine as it was.
pub fn note_server(was_running: bool) {
    gate().was_running.get_or_insert(was_running);
}

/// For `bench run`, before anything else it does.
pub fn install() -> Result<(), String> {
    ctrlc::set_handler(|| {
        println!("\n{}", strings::t("interrupted-putting-back"));
        let code = restore(&mut gate());
        std::process::exit(code);
    })
    .map_err(|e| strings::fill("interrupt-handler-failed", &[&e]))
}

/// Returns the exit code. A key that cannot be put back keeps its marker.
pub(super) fn restore(state: &mut State) -> i32 {
    let mut code = 130;
    for h in state.held.iter().rev() {
        match super::sweep::write_key_at(&h.model_profile, &h.key, &h.restore, h.entry.as_deref()) {
            Ok(()) => {
                let _ = std::fs::remove_file(&h.marker);
                println!(
                    "{}",
                    strings::fill(
                        "sweep-key-restored",
                        &[
                            &h.key,
                            &h.restore,
                            &super::sweep::place_label(h.entry.as_deref())
                        ]
                    )
                );
            }
            Err(e) => {
                println!(
                    "{}",
                    strings::fill(
                        "interrupted-not-restored",
                        &[&h.key, &h.restore, &e, &h.marker.display()]
                    )
                );
                code = 1;
            }
        }
    }
    if let Some(was_running) = state.was_running {
        if let Err(e) = super::sweep::put_server_back(was_running) {
            println!("{e}");
            code = 1;
        }
    }
    code
}
