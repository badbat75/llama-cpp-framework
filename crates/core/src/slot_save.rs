//! Writing KV-cache snapshots while a running llama-server is still alive.
//!
//! WHY IT EXISTS. Prefill is quadratic in the prompt length, so a long agentic
//! session pays a start cost that dwarfs everything the framework tunes. A
//! snapshot taken while the server runs turns the next start into a load: the
//! conversation is read back from disk instead of recomputed. This module is
//! that write: the conversation of every loaded model is saved to the state
//! directory through the engine's admin endpoint.
//!
//! HOW IT WORKS. One run asks the server, in order, for each model it has
//! loaded, posts the save action to `/slots/0` with the file name the engine
//! should write, and reports each model that lands. Every write goes to a name
//! ending `-partial` first and is renamed to `<model stem>.llamastate` only
//! once the engine has answered the whole save, so an older snapshot of that
//! model is replaced only by a complete newer one: an interrupted save never
//! destroys the snapshot the next start would restore.
//!
//! ONE DEADLINE FOR THE WHOLE RUN. The caller gives a `budget` and it covers
//! everything: the whole run ends at that instant, requests included. The
//! conversation of a model that is still being written when the deadline passes
//! is reported as an error, its dump from an earlier stop stays as it is, and
//! the models that are saved by then are reported as saved. A per-model timeout
//! would be wrong: with several models it lets the run last several budgets,
//! and a stop that waits that long is a stop that never happens.
//!
//! THE PRUNE. Snapshots of models that are no longer loaded are deleted at the
//! end of a run that saved something, so the state directory stays a picture of
//! the last shutdown rather than an accumulating pile. The dump of a model whose
//! save failed is left as it is: it is the snapshot the next start restores. So
//! is the dump of a model that is loading, and of every model the router loads
//! at startup, loaded or not.
//!
//! THE SIDECAR. Beside each dump, `<dump>-from` holds [`sidecar_text`]: what the
//! restore at the next start compares before it posts the dump back. It is
//! written after the rename and removed before it, so a dump with no sidecar is
//! never restored.

use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use crate::flags;
use crate::http::{dial_host, Endpoint};
use crate::ini;
use crate::strings;

/// Extension every dump carries: a file in the state folder with any other
/// extension is not a snapshot, so it is never renamed onto, never pruned, and
/// never a restore candidate. The restore's leg (`pai-app`'s `slot_state.rs`)
/// and the macOS client's restore (`pai-app`'s `slot_state.rs`) look for the same one.
pub const STATE_EXT: &str = "llamastate";

/// The one deadline every caller hands to [`save_all`]: the whole run, requests
/// included. It is the deadline of a save at a stop, so the instance's own stop
/// and the clients' wrapper cannot end up with two different waits. The stop's
/// own bound (the unit's `TimeoutStopSec=`, the Windows preshutdown timeout)
/// sits above it, leaving the server time to exit after the save.
pub const SAVE_BUDGET: Duration = Duration::from_secs(240);

/// The suffix a running save writes under. The engine answers only once the
/// whole state has hit the disk, so the name without the suffix is the promise
/// that the bytes behind it are complete.
const PARTIAL_SUFFIX: &str = "-partial";

/// The suffix of a dump's sidecar: the dump's full name, then this.
const SIDECAR_SUFFIX: &str = "-from";

/// The sidecar of the dump named `dump`.
pub fn sidecar_name(dump: &str) -> String {
    format!("{dump}{SIDECAR_SUFFIX}")
}

/// The slot to snapshot. The framework runs `parallel = 1`, so slot 0 is the
/// only one a child has, and it is the one holding the conversation.
const SLOT_ID: u32 = 0;

/// One model's saved snapshot, as the engine reported it.
#[derive(Debug)]
pub struct Transfer {
    /// The model as the server listed it.
    pub model: String,
    /// Bytes the engine wrote, from its answer.
    pub bytes: u64,
    /// Tokens the engine saved.
    pub tokens: u64,
}

impl Transfer {
    /// The model, then the size and token count, in the framework's wording:
    /// the unit is spelled out, the MiB figure has no decimal. Numbers are not
    /// user text, so they stay in the code.
    pub fn describe(&self) -> String {
        format!(
            "{}: {} MiB, {} tokens",
            self.model,
            self.bytes / (1024 * 1024),
            self.tokens
        )
    }
}

/// The one save: every model the server has loaded, its conversation written
/// to `dir`, within one `budget` for the whole run.
///
/// Returns the models that landed and a per-model error list; a partial result
/// is still worth reporting, since one model failing says nothing about the
/// others. Dumps of models that are no longer loaded are pruned at the end of a
/// run that saved something, and the prune is reported in that same list.
pub fn save_all(ep: Endpoint, dir: &Path, budget: Duration) -> (Vec<Transfer>, Vec<String>) {
    let deadline = Instant::now() + budget;
    let mut errors = Vec::new();

    // The folder is the launch's to make, never this run's. llama.cpp validates
    // `--slot-save-path` while PARSING the flag, so a folder that is missing
    // now was never the one the engine was started with, and a dump written
    // where the launch did not point is a dump no start will look at.
    if let Err(e) = std::fs::metadata(dir) {
        errors.push(strings::fill("state-dir-failed", &[&e]));
        return (Vec::new(), errors);
    }

    // The model list is the run's first request, so it gets what is left of the
    // budget, which at this point is all of it.
    let Some(left) = remaining(deadline) else {
        errors.push(out_of_budget(ep.port, budget));
        return (Vec::new(), errors);
    };
    let listed = match listed_models(&ep, left) {
        Ok(listed) => listed,
        Err(e) => {
            errors.push(e);
            return (Vec::new(), errors);
        }
    };
    if listed.is_empty() {
        return (Vec::new(), errors);
    }

    // The dumps a run keeps: a live model (loaded, or loading: a stop during its
    // restore must not lose the dump), and every model the router loads at
    // startup, loaded or not, since its dump is the one the next start reads.
    let keep: Vec<String> = listed
        .iter()
        .filter(|m| m.status == "loaded" || m.status == "loading" || m.startup())
        .map(|m| dump_file_name(&m.id))
        .collect();
    // The models asked are the loaded ones, the dumps a start reads first: the
    // sort is stable, so the router's order holds within each group.
    let mut asked: Vec<&Listed> = listed.iter().filter(|m| m.status == "loaded").collect();
    asked.sort_by_key(|m| !m.startup());
    let mut done = Vec::new();
    for entry in asked {
        // A model behind the deadline is never asked: asking it would spend the
        // budget a second time, and a stop that waits twice is a stop that
        // never happens.
        let Some(left) = remaining(deadline) else {
            break;
        };
        let model = &entry.id;
        let name = dump_file_name(model);
        let partial = format!("{name}{PARTIAL_SUFFIX}");
        match save_one(&ep, model, &partial, left, budget, deadline) {
            // A save of 0 tokens: the slot held no conversation. The partial is
            // removed, the dump of an earlier stop stays, and it is neither a
            // saved model nor a failure.
            Ok(transfer) if transfer.tokens == 0 => {
                let _ = std::fs::remove_file(dir.join(&partial));
            }
            Ok(transfer) => {
                // The old sidecar goes before the dump's rename, so a crash or a
                // failed rename leaves a dump with no sidecar, which is not restored.
                let _ = std::fs::remove_file(dir.join(sidecar_name(&name)));
                match std::fs::rename(dir.join(&partial), dir.join(&name)) {
                    Ok(()) => {
                        done.push(transfer);
                        // A sidecar that cannot be written costs the restore check,
                        // never the save: the dump is saved and reported as such.
                        let text = sidecar_text(&entry.preset);
                        if let Err(e) = ini::atomic_write(&dir.join(sidecar_name(&name)), &text) {
                            errors.push(strings::fill("snapshot-sidecar-failed", &[model, &e]));
                        }
                    }
                    // The engine wrote, so a rename that failed is the framework's
                    // own failure to report, and the file it left is not a snapshot.
                    Err(e) => {
                        let _ = std::fs::remove_file(dir.join(&partial));
                        errors.push(strings::fill("snapshot-rename-failed", &[model, &name, &e]));
                    }
                }
            }
            Err(e) => {
                // The dump of an earlier stop stays exactly as it is; a save
                // that did not complete leaves no half-written file for the
                // restore read under the dump's name.
                let _ = std::fs::remove_file(dir.join(&partial));
                errors.push(e);
            }
        }
    }

    if !done.is_empty() {
        prune(dir, &keep);
    }
    (done, errors)
}

/// Where the snapshot machinery talks, read out of the launch arguments.
///
/// `None` when the arguments have no `--slot-save-path`: snapshots are off, the
/// state machinery must not run, and the folder named by the key in
/// `server.ini` is not the one the engine writes to.
///
/// The port is read from the arguments too, never from `server.ini`: the
/// arguments are the live truth of a running instance, a file the user has
/// edited since is not. No `--port` in them means the engine's own default.
///
/// Only the space form (`--flag value`) is read: that is the form `launch.rs`
/// writes, and a `--flag=value` in an argument list the framework did not build
/// is an argument the framework cannot trust to mean what the engine read.
pub fn slot_target(args: &[String]) -> Option<(Endpoint, PathBuf)> {
    let dir = flag_value(args, "--slot-save-path")?;
    // The engine takes the next argument as the value, so a list that ENDS with
    // the flag names no folder, and a key set to nothing is snapshots off
    // rather than "the working directory". Guessing either would write dumps
    // where no start will look.
    if dir.is_empty() || dir.starts_with('-') {
        return None;
    }
    let port = match flag_value(args, "--port") {
        Some(text) => text.parse::<u16>().ok().filter(|p| *p != 0)?,
        None => crate::server_cfg::DEFAULT_PORT as u16,
    };
    let host = dial_host(flag_value(args, "--host").unwrap_or_default());
    Some((Endpoint { host, port }, PathBuf::from(dir)))
}

/// The value of a launch flag in its space form, the LAST occurrence when the
/// flag appears twice: the engine keeps the last, so the snapshot machinery
/// looks at the same one. A flag with nothing after it has no value.
fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let mut value = None;
    for pair in args.windows(2) {
        if pair[0] == flag {
            value = Some(pair[1].as_str());
        }
    }
    value
}

/// What is left of the run's one deadline, `None` once it is spent. Every
/// request's read timeout is this, so the deadline bounds the whole run and not
/// one request.
pub(crate) fn remaining(deadline: Instant) -> Option<Duration> {
    let now = Instant::now();
    (now < deadline).then_some(deadline - now)
}

/// The report for a model the run could not finish inside its budget. The
/// snapshot on disk is the one from the last stop that did finish, which is why
/// the text says the file stays.
pub(crate) fn out_of_budget(port: u16, budget: Duration) -> String {
    strings::fill("no-answer-within", &[&port, &budget.as_secs()])
}

/// One model as the server lists it in `GET /models`: its id, its
/// `status.value` (one of the strings in `server_model_status_to_string`) and
/// its `status.preset`, the INI text of its section.
pub(crate) struct Listed {
    pub(crate) id: String,
    pub(crate) status: String,
    pub(crate) preset: String,
    /// `status.failed`: a load that failed, which the router reports as `unloaded`.
    pub(crate) failed: bool,
}

impl Listed {
    /// The router loads this model at a start: its `load-on-startup`, read as
    /// llama-server reads it ([`flags::load_on_startup_on`]).
    pub(crate) fn startup(&self) -> bool {
        preset_keys(&self.preset)
            .get("load-on-startup")
            .is_some_and(|v| flags::load_on_startup_on(v))
    }
}

/// The models the server lists, in the order it lists them. Only `loaded`
/// models are asked to save: `loading` has no slot to snapshot yet and
/// `sleeping` has released its KV cache, so asking either answers an error,
/// not a dump.
pub(crate) fn listed_models(ep: &Endpoint, timeout: Duration) -> Result<Vec<Listed>, String> {
    let res = ep.request("GET", "/models", None, timeout)?;
    if res.status != 200 {
        return Err(strings::fill("models-status", &[&res.status]));
    }
    let parsed: serde_json::Value =
        serde_json::from_str(&res.body).map_err(|e| strings::fill("models-unreadable", &[&e]))?;
    let Some(items) = parsed.get("data").and_then(|d| d.as_array()) else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|m| {
            let id = m.get("id")?.as_str()?;
            let status = m.get("status");
            let text = |key: &str| {
                status
                    .and_then(|s| s.get(key))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            Some(Listed {
                id: id.to_string(),
                status: text("value"),
                preset: text("preset"),
                failed: status
                    .and_then(|s| s.get("failed"))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect())
}

/// The keys of a `status.preset` INI text, every section merged: the router
/// answers one model's section, so this reads that one.
fn preset_keys(preset: &str) -> BTreeMap<String, String> {
    ini::parse_sections(preset)
        .into_iter()
        .flat_map(|s| s.keys)
        .collect()
}

/// The keys of a preset that a restore compares: the weights, the repository,
/// the adapters and control vectors, and the `rope-` and `yarn-` keys. Sampling,
/// context, cache types and placement are not among them: changing those and
/// restarting is the normal use, and llama-server itself refuses what no longer
/// fits.
const WEIGHT_KEYS: [&str; 8] = [
    "model",
    "hf-repo",
    "hf-file",
    "model-url",
    "lora",
    "lora-scaled",
    "control-vector",
    "control-vector-scaled",
];

/// The local files a preset value names, in the order the value lists them: a
/// plain path (`model`), a comma list of paths (`lora`, `control-vector`), or a
/// comma list of `FNAME:SCALE` entries (`lora-scaled`, `control-vector-scaled`),
/// whose path is cut at the LAST colon, so a folder with a colon in its name
/// still names its file. The manager renders absolute paths, so each one is
/// read as it stands. Any other key names no file.
fn named_files(key: &str, value: &str) -> Vec<PathBuf> {
    let entries = || value.split(',').map(str::trim).filter(|e| !e.is_empty());
    match key {
        "model" => vec![PathBuf::from(value)],
        "lora" | "control-vector" => entries().map(PathBuf::from).collect(),
        "lora-scaled" | "control-vector-scaled" => entries()
            .map(|e| PathBuf::from(e.rsplit_once(':').map_or(e, |(path, _)| path)))
            .collect(),
        _ => Vec::new(),
    }
}

/// The sidecar of a model's dump, from its `status.preset` text: the weight and
/// rope/yarn keys as `key = value` lines, and for each local file those keys
/// name, its `<key>.<index>.size` and `<key>.<index>.mtime` (nanoseconds since
/// the epoch; the index is the file's place in the value), sorted by key. A file
/// that cannot be read is `missing` in both. The restore computes this same text
/// from the router's preset and compares the two byte for byte.
pub fn sidecar_text(preset: &str) -> String {
    let mut lines: BTreeMap<String, String> = BTreeMap::new();
    for (key, value) in preset_keys(preset) {
        if WEIGHT_KEYS.contains(&key.as_str())
            || key.starts_with("rope-")
            || key.starts_with("yarn-")
        {
            for (index, file) in named_files(&key, &value).iter().enumerate() {
                let (size, mtime) = file_stamp(file);
                lines.insert(format!("{key}.{index}.size"), size);
                lines.insert(format!("{key}.{index}.mtime"), mtime);
            }
            lines.insert(key, value);
        }
    }
    lines.iter().map(|(k, v)| format!("{k} = {v}\n")).collect()
}

/// The size and mtime of a local file, as sidecar text: `missing` for either
/// that cannot be read.
fn file_stamp(path: &Path) -> (String, String) {
    let Ok(meta) = path.metadata() else {
        return ("missing".to_string(), "missing".to_string());
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or_else(|| "missing".to_string(), |d| d.as_nanos().to_string());
    (meta.len().to_string(), mtime)
}

/// Ask one model to write `partial`: `POST /slots/{SLOT_ID}?action=save`,
/// through the ROUTER, which proxies it to the child that owns the model.
fn save_one(
    ep: &Endpoint,
    model: &str,
    partial: &str,
    left: Duration,
    budget: Duration,
    deadline: Instant,
) -> Result<Transfer, String> {
    slot_post(ep, "action=save", model, partial, left).map_err(|e| {
        // A read that ran past the deadline is the budget spent, not a broken
        // pipe: the engine may well still be writing.
        if Instant::now() >= deadline {
            out_of_budget(ep.port, budget)
        } else {
            e
        }
    })
}

/// One slot request through the ROUTER, `POST /slots/{SLOT_ID}?{query}` with
/// `query` the action and its options (`action=save`, `action=restore&autoload=false`):
/// the router's `proxy_post` reads `model` out of the body
/// (`server-models.cpp`), while the child reads `filename` from the same body
/// and the action from the query string, which the proxy forwards verbatim.
/// `timeout` is the read timeout of this one request.
pub fn slot_post(
    ep: &Endpoint,
    query: &str,
    model: &str,
    filename: &str,
    timeout: Duration,
) -> Result<Transfer, String> {
    let body = serde_json::json!({ "filename": filename, "model": model }).to_string();
    let path = format!("/slots/{SLOT_ID}?{query}");
    let res = ep.request("POST", &path, Some(&body), timeout)?;

    let parsed: serde_json::Value =
        serde_json::from_str(&res.body).unwrap_or(serde_json::Value::Null);
    if res.status != 200 {
        // llama-server's error body is `{"error": {"message": "..."}}`; fall
        // back to the raw body so a proxy or gateway reply is not swallowed.
        let msg = parsed
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
            .map_or_else(|| res.body.trim().to_string(), str::to_string);
        return Err(format!("{model}: {msg}"));
    }
    Ok(transfer_from_json(model, &parsed))
}

/// Pull the counts out of a save or restore reply: `n_saved` (or `n_restored`)
/// counts TOKENS and `n_written` (or `n_read`) bytes
/// (`server_task_result_slot_save_load::to_json`). The two are easy to get
/// backwards and there is no `n_tokens` to ask for, so a wrong key reads as a
/// silent zero.
fn transfer_from_json(model: &str, parsed: &serde_json::Value) -> Transfer {
    let num = |k: &str| parsed.get(k).and_then(serde_json::Value::as_u64);
    Transfer {
        model: model.to_string(),
        bytes: num("n_written").or_else(|| num("n_read")).unwrap_or(0),
        tokens: num("n_saved").or_else(|| num("n_restored")).unwrap_or(0),
    }
}

/// The file name the engine writes for a model: the WHOLE model id sanitized,
/// because a model id is usually a path and the engine's save endpoint validates
/// the name with `fs_validate_filename`, which refuses a separator. The id's last
/// component would do that, but two ids that differ only in their folder would
/// then land on one file. Sanitized to the characters that call takes
/// (`[A-Za-z0-9._-]`, every other one becomes `_`, leading and trailing dots
/// trimmed, an id that leaves nothing is `model`) so an odd id never surfaces as
/// a mysterious failed save; the same name is what the prune compares and what
/// the restore of the `pai-app` leg looks for.
pub fn dump_file_name(model: &str) -> String {
    let stem: String = model
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = stem.trim_matches('.');
    let stem = if stem.is_empty() { "model" } else { stem };
    format!("{stem}.{STATE_EXT}")
}

/// Drop the dumps of models that are no longer loaded, so the state folder
/// stays a picture of the last shutdown. A model that was asked and refused is
/// loaded, so its dump stays: it is the snapshot the next start restores. A file
/// that is not a dump is nobody's to touch, and a half-written `-partial` name
/// is not a dump.
fn prune(dir: &Path, keep: &[String]) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some(STATE_EXT) {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !keep.iter().any(|k| k == name) {
            let _ = std::fs::remove_file(&path);
            // A dropped dump takes its sidecar with it.
            let _ = std::fs::remove_file(dir.join(sidecar_name(name)));
        }
    }
}

#[cfg(test)]
#[path = "slot_save_tests.rs"]
mod tests;
