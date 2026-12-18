//! S8d1 (`ARCHITECTURE.md`, "Strata's model files: scan, prepare, download", (7), slice S8d1): the pure
//! parts of a Strata prepare. The answer of `strata scan --output json`, the jsonl lines of
//! `strata install --output jsonl`, the argv of that install, and the run config's keys with the path
//! rule. Pure: no process, no file read except the canonical check of a path.

use crate::checks::{self, Refusal};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The longest jsonl line `strata install` may print: a line over it is refused, not read.
pub const LINE_CAP: usize = 1 << 20;

/// The longest run config the prepare reads.
pub const RUN_CONFIG_CAP: usize = 1 << 20;

/// The file flags of a run config's `args`, and the Strata model profile key each one is.
const FILE_FLAGS: [(&str, &str); 5] = [
    ("--pack", "pack"),
    ("--native", "native"),
    ("--native-dense-gguf", "native-dense-gguf"),
    ("--ple-gguf", "ple-gguf"),
    ("--expert-profile", "expert-profile"),
];

/// The shape of Strata's inkling component, which is named differently from its shape.
const INKLING_SHAPE: &str = "inkling2";

/// The components that are not a shape's: Strata's own programs, which the shape of a run config
/// never takes (`shape_engine.py`, `RESERVED`).
const RESERVED: [&str; 8] = [
    "strata-engine",
    "strata-dsv41",
    "strata-control",
    "strata-vision",
    "strata-device",
    "strata-terminal",
    "strata-app",
    "strata-drafter",
];

/// The answer of `strata scan --output json`, the parts the preview and the job read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanAnswer {
    pub builds: Vec<ScanBuild>,
    pub problems: Vec<String>,
    /// The titles of Strata's catalog, as the scan lists them (CA1).
    pub catalog: Vec<String>,
}

/// One build the scan found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanBuild {
    pub family: String,
    pub model: String,
    pub title: String,
    /// A fine-tune Strata has no pin for.
    pub custom: bool,
    pub can_start: bool,
    pub files: Vec<ScanFile>,
    pub missing: Vec<ScanMissing>,
    pub optional_missing: Vec<ScanMissing>,
    pub prepared: Vec<ScanPrepared>,
}

/// A file the scan found, by role (`model`, `shard1`, `shard2`, `ple`, `mtp`, `vision`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanFile {
    pub role: String,
    pub name: String,
    pub path: String,
    pub bytes: u64,
}

/// A file the build needs and the scan did not find.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanMissing {
    pub name: String,
    pub role: String,
    pub bytes: Option<u64>,
}

/// A derived file an install would write.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanPrepared {
    pub what: String,
    pub name: String,
    pub bytes: u64,
}

/// One event of `strata install --output jsonl` the job reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Step {
        n: u64,
        title: String,
    },
    Progress {
        label: String,
        done_bytes: u64,
        total_bytes: u64,
    },
    Error {
        message: String,
    },
    Done {
        exit_code: i64,
        run_config: Option<String>,
    },
}

/// The inputs of one `strata install` argv.
pub struct InstallArgs<'a> {
    pub family: &'a str,
    pub model: &'a str,
    pub gguf_dir: &'a Path,
    /// The GGUF files by role, in the order the job gives them: `shard1`, `shard2`, `mmproj`.
    pub gguf_files: &'a [(&'a str, PathBuf)],
    /// `<ModelsDir>/strata`; the models folder is its `models` subfolder.
    pub data_dir: &'a Path,
    pub mtp: bool,
    pub vision: bool,
    /// The name of a `custom` build, else `None`.
    pub custom_label: Option<&'a str>,
}

/// The answer of `strata scan --output json`, read into its parts. Any field of the wrong type
/// refuses the whole answer: the scan is read closed, never guessed at.
pub fn parse_scan(text: &str) -> Result<ScanAnswer, Refusal> {
    let value: Value = serde_json::from_str(text).map_err(|_| refusal("strata-scan-failed"))?;
    let builds = value
        .get("builds")
        .and_then(Value::as_array)
        .and_then(|list| list.iter().map(scan_build).collect())
        .ok_or_else(|| refusal("strata-scan-failed"))?;
    let problems = match value.get("problems") {
        None => Vec::new(),
        Some(list) => list
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .ok_or_else(|| refusal("strata-scan-failed"))?,
    };
    Ok(ScanAnswer {
        builds,
        problems,
        catalog: catalog_titles(&value),
    })
}

/// The titles of the top-level `catalog` array, in order; any other shape is an empty list
/// (the catalog is advice, never a reason to fail the scan).
fn catalog_titles(value: &Value) -> Vec<String> {
    value
        .get("catalog")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .map(|item| text_of(item, "title"))
                .collect::<Option<Vec<String>>>()
        })
        .unwrap_or_default()
        .into_iter()
        .filter(|title| !title.trim().is_empty())
        .collect()
}

fn refusal(key: &'static str) -> Refusal {
    Refusal {
        key,
        values: Vec::new(),
    }
}

fn scan_build(v: &Value) -> Option<ScanBuild> {
    Some(ScanBuild {
        family: text_of(v, "family")?,
        model: text_of(v, "model")?,
        title: text_of(v, "title").unwrap_or_default(),
        custom: flag_of(v, "custom")?,
        can_start: flag_of(v, "can_start")?,
        files: list(v, "files", scan_file)?,
        missing: list(v, "missing", scan_missing)?,
        optional_missing: list(v, "optional_missing", scan_missing)?,
        prepared: list(v, "prepared", scan_prepared)?,
    })
}

fn scan_file(v: &Value) -> Option<ScanFile> {
    Some(ScanFile {
        role: text_of(v, "role")?,
        name: text_of(v, "name")?,
        path: text_of(v, "path")?,
        bytes: v.get("bytes")?.as_u64()?,
    })
}

fn scan_missing(v: &Value) -> Option<ScanMissing> {
    Some(ScanMissing {
        name: text_of(v, "name")?,
        role: text_of(v, "role")?,
        bytes: v.get("bytes").and_then(Value::as_u64),
    })
}

fn scan_prepared(v: &Value) -> Option<ScanPrepared> {
    Some(ScanPrepared {
        what: text_of(v, "what")?,
        name: text_of(v, "name")?,
        bytes: v.get("bytes")?.as_u64()?,
    })
}

/// The string under `key`; None when it is absent or not a string.
fn text_of(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().map(str::to_string)
}

/// The boolean under `key`: false when absent; None when it is not a boolean.
fn flag_of(v: &Value, key: &str) -> Option<bool> {
    match v.get(key) {
        None => Some(false),
        Some(flag) => flag.as_bool(),
    }
}

/// The array under `key` read item by item; an absent key is an empty list, any other shape None.
fn list<T>(v: &Value, key: &str, item: fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    match v.get(key) {
        None => Some(Vec::new()),
        Some(array) => array.as_array()?.iter().map(item).collect(),
    }
}

/// One jsonl line of `strata install`. `Ok(None)` for a line that is not JSON and for an event the
/// job does not read; a known event (`step`, `progress`, `error`, `done`) missing a field the job
/// reads is refused; a line over the cap is refused.
pub fn parse_line(line: &str) -> Result<Option<Event>, Refusal> {
    if line.len() > LINE_CAP {
        return Err(refusal("strata-line-over-cap"));
    }
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Ok(None);
    };
    let read = match value.get("event").and_then(Value::as_str) {
        Some("step") => step_event(&value),
        Some("progress") => progress_event(&value),
        Some("error") => error_event(&value),
        Some("done") => done_event(&value),
        _ => return Ok(None),
    };
    read.map(Some).ok_or_else(|| refusal("strata-line-bad"))
}

fn step_event(v: &Value) -> Option<Event> {
    Some(Event::Step {
        n: v.get("n")?.as_u64()?,
        title: text_of(v, "title")?,
    })
}

fn progress_event(v: &Value) -> Option<Event> {
    Some(Event::Progress {
        label: text_of(v, "label")?,
        done_bytes: v.get("done_bytes")?.as_u64()?,
        total_bytes: v.get("total_bytes")?.as_u64()?,
    })
}

fn error_event(v: &Value) -> Option<Event> {
    Some(Event::Error {
        message: text_of(v, "message")?,
    })
}

fn done_event(v: &Value) -> Option<Event> {
    Some(Event::Done {
        exit_code: v.get("exit_code")?.as_i64()?,
        run_config: text_of(v, "run_config"),
    })
}

/// The argv of `strata install`, every argument one entry, the program itself not included.
pub fn install_argv(args: &InstallArgs) -> Vec<String> {
    let mut argv = vec!["install".to_string(), "--".to_string()];
    flag(&mut argv, "--family", args.family);
    flag(&mut argv, "--model", args.model);
    flag(
        &mut argv,
        "--gguf-dir",
        &args.gguf_dir.display().to_string(),
    );
    for (role, path) in args.gguf_files {
        flag(
            &mut argv,
            "--gguf-file",
            &format!("{role}={}", path.display()),
        );
    }
    flag(
        &mut argv,
        "--data-dir",
        &args.data_dir.display().to_string(),
    );
    flag(
        &mut argv,
        "--models-dir",
        &args.data_dir.join("models").display().to_string(),
    );
    argv.push("--yes".to_string());
    argv.push("--no-start".to_string());
    flag(&mut argv, "--output", "jsonl");
    flag(&mut argv, "--mtp", if args.mtp { "on" } else { "off" });
    flag(
        &mut argv,
        "--vision",
        if args.vision { "gpu" } else { "no" },
    );
    flag(&mut argv, "--draft-vocab", "cjk");
    flag(&mut argv, "--source", "huggingface");
    if let Some(label) = args.custom_label {
        flag(&mut argv, "--custom-label", label);
    }
    argv
}

fn flag(argv: &mut Vec<String>, name: &str, value: &str) {
    argv.push(name.to_string());
    argv.push(value.to_string());
}

/// The Strata model profile keys of a run config, from its file arguments and its own keys. A run
/// config over the cap, not JSON, or not an object is refused before anything else is read.
pub fn profile_keys(
    run_config: &str,
    root: &Path,
    given: &[PathBuf],
) -> Result<BTreeMap<String, String>, Refusal> {
    if run_config.len() > RUN_CONFIG_CAP {
        return Err(refusal("strata-run-config-bad"));
    }
    let config: Value =
        serde_json::from_str(run_config).map_err(|_| refusal("strata-run-config-bad"))?;
    if !config.is_object() {
        return Err(refusal("strata-run-config-bad"));
    }
    let shape = config
        .get("exe")
        .and_then(Value::as_str)
        .map_or_else(|| "default".to_string(), shape_of_exe);
    let place = |value: &str| placed_path(value, root, given).map(|p| p.display().to_string());
    let mut keys = BTreeMap::new();
    keys.insert("shape".to_string(), shape);
    if let Some(arch) = config.get("arch").and_then(Value::as_str) {
        checks::model_value_text("arch", arch)?;
        keys.insert("arch".to_string(), arch.to_string());
    }
    if let Some(args) = config.get("args").and_then(Value::as_array) {
        for pair in args.windows(2) {
            let (Some(flag), Some(value)) = (pair[0].as_str(), pair[1].as_str()) else {
                continue;
            };
            if let Some((_, key)) = FILE_FLAGS.iter().find(|(name, _)| *name == flag) {
                keys.insert(key.to_string(), place(value)?);
            }
        }
    }
    if let Some(tokenizer) = config.get("tokenizer").and_then(Value::as_str) {
        keys.insert("tokenizer".to_string(), place(tokenizer)?);
    }
    if let Some(mtp) = config.get("qwen4_mtp").and_then(Value::as_str) {
        keys.insert("mtp".to_string(), place(mtp)?);
    }
    if let Some(mmproj) = config
        .get("vision")
        .and_then(|v| v.get("mmproj"))
        .and_then(Value::as_str)
    {
        keys.insert("mmproj".to_string(), place(mmproj)?);
    }
    Ok(keys)
}

/// The shape an `exe` names, `component:strata-<shape>/<program>` or a bare component: anything that
/// is not a shape's component (a path, a reserved program, a missing component) is the default.
fn shape_of_exe(exe: &str) -> String {
    let component = exe.strip_prefix("component:").unwrap_or(exe);
    let component = component.split('/').next().unwrap_or(component);
    shape_of_component(component).unwrap_or_else(|| "default".to_string())
}

/// `strata-q4-lite` gives `q4_lite`; `strata-inkling` gives `inkling2`; `strata-engine` and every
/// component that does not round-trip to itself give None (`shape_engine.py`, `shape_of_component`).
fn shape_of_component(component: &str) -> Option<String> {
    let name = component.strip_prefix("strata-")?;
    if name == "inkling" {
        return Some(INKLING_SHAPE.to_string());
    }
    let shape = name.replace('-', "_");
    let ok =
        valid_shape(&shape) && component_id(&shape) == component && !RESERVED.contains(&component);
    ok.then_some(shape)
}

/// `q4_lite` gives `strata-q4-lite`; `inkling2` gives `strata-inkling`.
fn component_id(shape: &str) -> String {
    if shape == INKLING_SHAPE {
        "strata-inkling".to_string()
    } else {
        format!("strata-{}", shape.replace('_', "-"))
    }
}

/// `shape_engine.py`'s `SHAPE_RE` (`[a-z][a-z0-9_]{1,21}[a-z0-9]`) and no double underscore.
fn valid_shape(shape: &str) -> bool {
    let b = shape.as_bytes();
    (3..=23).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && (b[b.len() - 1].is_ascii_lowercase() || b[b.len() - 1].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
        && !shape.contains("__")
}

/// A path a run config names, checked against the root and the given files. It must be absolute,
/// hold no control character, edge space, blank or bracket, and resolve (symlinks included) to a
/// regular file or folder that is either one of the given files or strictly under the root.
pub fn placed_path(value: &str, root: &Path, given: &[PathBuf]) -> Result<PathBuf, Refusal> {
    let refused = || Refusal {
        key: "strata-placed-path-refused",
        values: vec![value.to_string()],
    };
    if !Path::new(value).is_absolute()
        || checks::model_value_text("path", value).is_err()
        || value.contains(['[', ']'])
    {
        return Err(refused());
    }
    let real = std::fs::canonicalize(value).map_err(|_| refused())?;
    let kind = std::fs::metadata(&real).map_err(|_| refused())?;
    if !(kind.is_file() || kind.is_dir()) {
        return Err(refused());
    }
    let is_given = given
        .iter()
        .any(|g| std::fs::canonicalize(g).is_ok_and(|c| c == real));
    if is_given {
        return Ok(real);
    }
    let root = std::fs::canonicalize(root).map_err(|_| refused())?;
    if real != root && real.starts_with(&root) {
        Ok(real)
    } else {
        Err(refused())
    }
}

#[cfg(test)]
#[path = "strata_prepare_tests.rs"]
mod tests;
