//! S8b (`ARCHITECTURE.md`, "Import of a `strata.conf`", (9), the mapping table): a Strata `strata.conf`
//! and its `PROFILE` run config become a server profile, a model profile and a Shadow. Pure: the two
//! texts in, the key lists out.

use crate::checks::Refusal;
use crate::strata_cfg::{self, FLAGS, FLAGS_AFTER, FLAGS_LAST, SAMPLING};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;

/// What the import makes of a conf and its run config (`ARCHITECTURE.md`, (9), decision 7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// The served name: the object names of the import.
    pub name: String,
    /// The `[Server]` keys of the server profile, key to value.
    pub server: BTreeMap<String, String>,
    /// The model profile's keys, key to value.
    pub model: BTreeMap<String, String>,
    /// The one Shadow's keys, key to value.
    pub shadow: BTreeMap<String, String>,
    /// Each key not carried: its name, and why.
    pub dropped: Vec<(String, Reason)>,
}

/// Why a key is not carried. S8c prints each through its own text in `cli.toml`, by `word`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The API key: decision 2 of the design, never kept.
    ApiKey,
    /// The address: decision 3, the instance takes a drawn port.
    Address,
    /// The engine log: the render sets the instance's own.
    Log,
    /// Derived by the render from the install and the profile.
    Derived,
    /// The learnt state file: the Shadow learns into the instance's own folder.
    LearntState,
}

impl Reason {
    /// The reason word the output shows for this reason.
    pub fn word(self) -> &'static str {
        match self {
            Reason::ApiKey => "api-key",
            Reason::Address => "address",
            Reason::Log => "log",
            Reason::Derived => "derived",
            Reason::LearntState => "learnt-state",
        }
    }
}

/// The conf keys the import maps; `ENV_` names and `API_KEY` are handled apart.
const CONF_KEYS: &[&str] = &[
    "HOST",
    "PORT",
    "ALLOWED_HOSTS",
    "MODEL_NAME",
    "LOG",
    "ANSWER_ROOM",
    "REASONING_CLOSE_RETRY",
    "PROFILE",
    "BACKEND",
];

/// The run config's top-level keys the import maps or drops (`api_key` is dropped before this check).
const RUN_KEYS: &[&str] = &[
    "exe",
    "backend",
    "cwd",
    "lib_dirs",
    "open_browser",
    "gpus_asked",
    "host",
    "port",
    "log",
    "model_name",
    "allowed_hosts",
    "parallel",
    "answer_room",
    "reasoning_close_retry",
    "env",
    "gpu",
    "layer_split",
    "replicas",
    "split_engine",
    "arch",
    "tokenizer",
    "sampling",
    "reasoning_effort",
    "args",
    "user_args",
    "vision",
    "qwen4_mtp",
    "nemochonk_vision",
    "nemochonk_vision_device",
];

/// A refusal of `key` with its values: key names, flags and positions, never a value of an unknown key.
fn refusal(key: &'static str, values: &[&dyn Display]) -> Refusal {
    Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    }
}

/// `value` without one pair of matching quotes.
fn unquote(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    value
}

/// The conf's `KEY=value` pairs in file order. `API_KEY` is dropped by name before its value is read.
fn conf_pairs(
    conf: &str,
    dropped: &mut Vec<(String, Reason)>,
) -> Result<Vec<(String, String)>, Refusal> {
    let mut pairs = Vec::new();
    for (number, raw) in conf.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(refusal(
                "strata-import-key",
                &[&format!("line {}", number + 1)],
            ));
        };
        let key = key.trim();
        if key == "API_KEY" {
            dropped.push((key.to_string(), Reason::ApiKey));
            continue;
        }
        pairs.push((key.to_string(), unquote(value.trim()).to_string()));
    }
    Ok(pairs)
}

/// A scalar of the run config as its text: a string or a number. Anything else is refused by its key.
fn text_of(key: &str, value: &Value) -> Result<String, Refusal> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number.to_string()),
        _ => Err(refusal("strata-import-key", &[&key])),
    }
}

/// The text of a key of the run config, when it is set.
fn text_at(run: &Map<String, Value>, key: &str) -> Result<Option<String>, Refusal> {
    run.get(key).map(|value| text_of(key, value)).transpose()
}

/// A switch as S5 writes it: `true` and `false` are `on` and `off`, anything else is taken as written.
fn switch_word(text: &str) -> String {
    match text {
        "true" => "on".to_string(),
        "false" => "off".to_string(),
        other => other.to_string(),
    }
}

/// A conf switch: `on` or `off` in any letter case, written lower-case. Anything else is refused by
/// its key alone: the value is not echoed, since a mistyped switch may be a secret.
fn conf_switch(key: &str, text: &str) -> Result<String, Refusal> {
    let lower = text.to_ascii_lowercase();
    match lower.as_str() {
        "on" | "off" => Ok(lower),
        _ => Err(refusal("strata-import-switch", &[&key])),
    }
}

/// A switch of the run config: a boolean or a string.
fn switch_of(key: &str, value: &Value) -> Result<String, Refusal> {
    match value {
        Value::Bool(on) => Ok(String::from(if *on { "on" } else { "off" })),
        _ => text_of(key, value).map(|text| switch_word(&text)),
    }
}

/// A list of the run config as its items' texts.
fn list_of(key: &str, value: &Value) -> Result<Vec<String>, Refusal> {
    let Value::Array(items) = value else {
        return Err(refusal("strata-import-key", &[&key]));
    };
    items.iter().map(|item| text_of(key, item)).collect()
}

/// The shape an `exe` names: `.../shapes/<shape>/engine/<package>/<engine file>` gives `<shape>`
/// when the file is the shape's own (`strata_cfg::engine_file`), and `.../engine/strata` gives
/// `default`. Any other path is None.
fn shape_of_exe(exe: &str) -> Option<String> {
    let parts: Vec<&str> = exe.split('/').collect();
    let n = parts.len();
    if n >= 2 && parts[n - 1] == "strata" && parts[n - 2] == "engine" {
        return Some("default".to_string());
    }
    if n >= 5
        && parts[n - 3] == "engine"
        && parts[n - 5] == "shapes"
        && parts[n - 1] == strata_cfg::engine_file(parts[n - 4])
    {
        return Some(parts[n - 4].to_string());
    }
    None
}

/// The engine flag a key of S5's lists takes, by its name without `--`.
fn flag_key(name: &str) -> Option<&'static str> {
    let flag = format!("--{name}");
    FLAGS
        .into_iter()
        .chain(FLAGS_AFTER)
        .chain(FLAGS_LAST)
        .find(|(_, f)| *f == flag)
        .map(|(key, _)| key)
}

/// Maps a `strata.conf` and its `PROFILE` run config (`run_config`, the JSON text) to the keys of a
/// Strata server profile, model profile and Shadow. The API key is in no field of the result or of a
/// refusal.
pub fn import(conf: &str, run_config: &str) -> Result<Imported, Refusal> {
    let mut out = Imported::default();
    let mut conf_map: BTreeMap<String, String> = BTreeMap::new();
    let mut conf_env: BTreeMap<String, String> = BTreeMap::new();
    for (key, value) in conf_pairs(conf, &mut out.dropped)? {
        if let Some(name) = key.strip_prefix("ENV_") {
            conf_env.insert(name.to_string(), value);
        } else if CONF_KEYS.contains(&key.as_str()) {
            // An empty value is unset, as in strata-start's `if conf.get(KEY)`: it clears an earlier line too.
            if value.is_empty() {
                conf_map.remove(&key);
                continue;
            }
            match key.as_str() {
                "HOST" | "PORT" => out.dropped.push((key.clone(), Reason::Address)),
                "LOG" => out.dropped.push((key.clone(), Reason::Log)),
                _ => {}
            }
            // A repeated key keeps its last value, as strata-start's `read_conf` (a dict) does.
            conf_map.insert(key, value);
        } else {
            return Err(refusal("strata-import-key", &[&key]));
        }
    }
    match conf_map.get("PROFILE") {
        Some(path) if !path.is_empty() => {}
        _ => return Err(refusal("strata-import-no-profile", &[])),
    }

    let parsed: Value =
        serde_json::from_str(run_config).map_err(|_| refusal("strata-run-config-bad", &[]))?;
    let Value::Object(mut run) = parsed else {
        return Err(refusal("strata-run-config-bad", &[]));
    };
    if run.remove("api_key").is_some() {
        out.dropped.push(("api_key".to_string(), Reason::ApiKey));
    }
    if let Some(key) = run.keys().find(|key| !RUN_KEYS.contains(&key.as_str())) {
        return Err(refusal("strata-import-key", &[&key]));
    }
    for (key, reason) in [
        ("host", Reason::Address),
        ("port", Reason::Address),
        ("log", Reason::Log),
        ("cwd", Reason::Derived),
        ("lib_dirs", Reason::Derived),
        ("open_browser", Reason::Derived),
        ("gpus_asked", Reason::Derived),
    ] {
        if run.contains_key(key) {
            out.dropped.push((key.to_string(), reason));
        }
    }

    let name = match conf_map.get("MODEL_NAME") {
        Some(name) if !name.is_empty() => name.clone(),
        _ => text_at(&run, "model_name")?
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "strata".to_string()),
    };
    let mut server: BTreeMap<String, String> = BTreeMap::new();
    let mut model: BTreeMap<String, String> = BTreeMap::new();
    let mut shadow: BTreeMap<String, String> = BTreeMap::new();
    server.insert("Name".to_string(), name.clone());

    let run_backend = text_at(&run, "backend")?;
    if let (Some(conf_backend), Some(run_backend)) = (conf_map.get("BACKEND"), &run_backend) {
        if conf_backend != run_backend {
            return Err(refusal("strata-import-backend", &[&"BACKEND"]));
        }
    }
    if let Some(backend) = conf_map.get("BACKEND").cloned().or(run_backend) {
        server.insert("Backend".to_string(), backend);
    }
    if let Some(parallel) = text_at(&run, "parallel")? {
        server.insert("Parallel".to_string(), parallel);
    }
    let hosts = match conf_map.get("ALLOWED_HOSTS") {
        Some(hosts) => Some(hosts.clone()),
        None => run
            .get("allowed_hosts")
            .map(|hosts| list_of("allowed_hosts", hosts).map(|hosts| hosts.join(",")))
            .transpose()?,
    };
    if let Some(hosts) = hosts.filter(|hosts| !hosts.is_empty()) {
        server.insert("AllowedHosts".to_string(), hosts);
    }
    for (conf_key, run_key, server_key) in [
        ("ANSWER_ROOM", "answer_room", "AnswerRoom"),
        (
            "REASONING_CLOSE_RETRY",
            "reasoning_close_retry",
            "ReasoningCloseRetry",
        ),
    ] {
        let value = match conf_map.get(conf_key) {
            Some(text) => Some(conf_switch(conf_key, text)?),
            None => run
                .get(run_key)
                .map(|value| switch_of(run_key, value))
                .transpose()?,
        };
        if let Some(value) = value {
            server.insert(server_key.to_string(), value);
        }
    }

    if let Some(exe) = text_at(&run, "exe")? {
        let shape = shape_of_exe(&exe).ok_or_else(|| refusal("strata-import-exe", &[&"exe"]))?;
        model.insert("shape".to_string(), shape);
    }
    // nemochonk's launcher and hand-written configs carry the engine's own flag vocabulary
    // (`--model`, `--ctx`); on this shape alone they map to the framework's keys.
    let nemochonk = model.get("shape").map(String::as_str) == Some("nemochonk");
    for (run_key, model_key) in [
        ("arch", "arch"),
        ("tokenizer", "tokenizer"),
        ("reasoning_effort", "reasoning-effort"),
    ] {
        if let Some(value) = text_at(&run, run_key)? {
            model.insert(model_key.to_string(), value);
        }
    }
    if let Some(sampling) = run.get("sampling") {
        let Value::Object(sampling) = sampling else {
            return Err(refusal("strata-import-key", &[&"sampling"]));
        };
        for (member, value) in sampling {
            let key = format!("sampling.{member}");
            let Some((model_key, _)) = SAMPLING
                .iter()
                .find(|(_, run_name)| *run_name == member.as_str())
            else {
                return Err(refusal("strata-import-key", &[&key]));
            };
            model.insert(model_key.to_string(), text_of(&key, value)?);
        }
    }

    if let Some(gpu) = run.get("gpu") {
        shadow.insert("gpu".to_string(), list_of("gpu", gpu)?.join(","));
    }
    for (run_key, shadow_key) in [
        ("layer_split", "layer-split"),
        ("replicas", "replicas"),
        ("split_engine", "split-engine"),
    ] {
        if let Some(value) = text_at(&run, run_key)? {
            shadow.insert(shadow_key.to_string(), value);
        }
    }

    // The environment: the run config's `env`, each name overridden by the conf's `ENV_<NAME>`.
    let mut env: BTreeMap<String, String> = BTreeMap::new();
    if let Some(run_env) = run.get("env") {
        let Value::Object(run_env) = run_env else {
            return Err(refusal("strata-import-key", &[&"env"]));
        };
        for (name, value) in run_env {
            env.insert(name.clone(), text_of("env", value)?);
        }
    }
    env.extend(conf_env);
    let mut ple_env: Option<&'static str> = None;
    for (name, value) in &env {
        match (name.as_str(), value.as_str()) {
            ("STRATA_PLE_AUTO_RAM", "0") => ple_env = Some("direct"),
            ("STRATA_PLE_AUTO_RAM", "1") => {}
            _ => return Err(refusal("strata-import-env", &[&name])),
        }
    }

    let args: Vec<String> = match run.get("args") {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| refusal("strata-import-key", &[&"args"]))
            })
            .collect::<Result<Vec<String>, Refusal>>()?,
        Some(_) => return Err(refusal("strata-import-key", &[&"args"])),
    };
    let user_args: Vec<String> = match run.get("user_args") {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| refusal("strata-import-key", &[&"user_args"]))
            })
            .collect::<Result<Vec<String>, Refusal>>()?,
        Some(_) => return Err(refusal("strata-import-key", &[&"user_args"])),
    };
    let vision = run.get("vision");
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut learn = false;
    let mut index = 0;
    while index < args.len() {
        let Some(name) = args[index].strip_prefix("--") else {
            return Err(refusal(
                "strata-import-flag",
                &[&format!("argument {index}")],
            ));
        };
        if !seen.insert(name) {
            return Err(refusal("strata-import-twice", &[&format!("--{name}")]));
        }
        index += 1;
        match name {
            "mmap-experts" => {
                shadow.insert("mmap-experts".to_string(), "true".to_string());
            }
            "vision" => {
                if vision.is_none() {
                    return Err(refusal("strata-import-key", &[&"--vision"]));
                }
                out.dropped.push(("--vision".to_string(), Reason::Derived));
            }
            _ => {
                let Some(value) = args.get(index).filter(|value| !value.starts_with("--")) else {
                    return Err(refusal("strata-import-flag", &[&format!("--{name}")]));
                };
                index += 1;
                match name {
                    "expert-profile-save" => {
                        learn = true;
                        out.dropped
                            .push(("--expert-profile-save".to_string(), Reason::LearntState));
                    }
                    "ple-io" => {
                        if ple_env.is_some() {
                            return Err(refusal("strata-import-twice", &[&"ple-io"]));
                        }
                        shadow.insert("ple-io".to_string(), value.clone());
                    }
                    "kv" if nemochonk => {
                        return Err(refusal("strata-import-flag", &[&"--kv"]));
                    }
                    _ => {
                        let key = if nemochonk {
                            match name {
                                "model" => Some("pack"),
                                "ctx" => Some("max-context"),
                                "ram-gib" => Some("ram-gib"),
                                _ => None,
                            }
                        } else {
                            None
                        }
                        .or_else(|| flag_key(name))
                        .ok_or_else(|| refusal("strata-import-flag", &[&format!("--{name}")]))?;
                        let target = if strata_cfg::check_model_key(key).is_ok() {
                            &mut model
                        } else {
                            &mut shadow
                        };
                        target.insert(key.to_string(), value.clone());
                    }
                }
            }
        }
    }

    // Only nemochonk's user override is imported, and only its RAM flag. A separate seen set
    // rejects repeats within this list without rejecting the same flag across the two lists.
    let mut user_seen: BTreeSet<&str> = BTreeSet::new();
    let mut user_index = 0;
    while user_index < user_args.len() {
        let Some(name) = user_args[user_index].strip_prefix("--") else {
            return Err(refusal(
                "strata-import-flag",
                &[&format!("argument {user_index}")],
            ));
        };
        if !user_seen.insert(name) {
            return Err(refusal("strata-import-twice", &[&format!("--{name}")]));
        }
        user_index += 1;
        let Some(value) = user_args
            .get(user_index)
            .filter(|value| !value.starts_with("--"))
        else {
            return Err(refusal("strata-import-flag", &[&format!("--{name}")]));
        };
        user_index += 1;
        if !nemochonk || name != "ram-gib" {
            return Err(refusal("strata-import-flag", &[&format!("--{name}")]));
        }
        shadow.insert("ram-gib".to_string(), value.clone());
    }

    if let Some(value) = ple_env {
        shadow.insert("ple-io".to_string(), value.to_string());
    }
    if learn {
        shadow.insert("expert-profile-learn".to_string(), "on".to_string());
    }
    if let Some(mtp) = text_at(&run, "qwen4_mtp")? {
        if model.contains_key("mtp") {
            return Err(refusal("strata-import-twice", &[&"mtp"]));
        }
        model.insert("mtp".to_string(), mtp);
    }

    if let Some(value) = text_at(&run, "nemochonk_vision")? {
        model.insert("mmproj".to_string(), value);
    }
    if let Some(device) = text_at(&run, "nemochonk_vision_device")? {
        if !matches!(device.as_str(), "cpu" | "gpu") {
            return Err(refusal("strata-import-key", &[&"nemochonk_vision_device"]));
        }
        shadow.insert("vision".to_string(), device);
    }

    if nemochonk && shadow.get("layer-split").is_some_and(|v| v != "auto") {
        return Err(refusal("strata-import-key", &[&"layer_split"]));
    }

    if let Some(vision) = vision {
        let Value::Object(vision) = vision else {
            return Err(refusal("strata-import-key", &[&"vision"]));
        };
        if !vision.contains_key("model") {
            return Err(refusal("strata-import-key", &[&"vision.model"]));
        }
        let native = model.get("native").cloned();
        let mut gpu = false;
        for (key, value) in vision {
            let name = format!("vision.{key}");
            match key.as_str() {
                "model" => {
                    if Some(text_of(&name, value)?) != native {
                        return Err(refusal("strata-import-key", &[&name]));
                    }
                }
                "mmproj" => {
                    model.insert("mmproj".to_string(), text_of(&name, value)?);
                }
                "gpu" => match value {
                    Value::Bool(on) => gpu = *on,
                    _ => return Err(refusal("strata-import-key", &[&name])),
                },
                "exe" | "cpu_exe" | "max_tokens" | "threads" => {
                    out.dropped.push((name, Reason::Derived));
                }
                _ => return Err(refusal("strata-import-key", &[&name])),
            }
        }
        let vision_mode = if gpu { "gpu" } else { "cpu" };
        shadow.insert("vision".to_string(), vision_mode.to_string());
    }

    out.name = name;
    out.server = server;
    out.model = model;
    out.shadow = shadow;
    Ok(out)
}

/// The `PROFILE` the conf names, the last one it holds as `import` reads it: the path of the run
/// config. `strata-import-no-profile` when the conf names none, or an empty one.
pub fn profile_of(conf: &str) -> Result<String, Refusal> {
    let mut profile = None;
    for (key, value) in conf_pairs(conf, &mut Vec::new())? {
        if key == "PROFILE" {
            profile = Some(value);
        }
    }
    match profile {
        Some(path) if !path.is_empty() => Ok(path),
        _ => Err(refusal("strata-import-no-profile", &[])),
    }
}

#[cfg(test)]
#[path = "strata_import_tests.rs"]
mod tests;
