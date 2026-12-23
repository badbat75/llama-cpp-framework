//! Strata's keys, checks and render (`ARCHITECTURE.md`, "Strata as the second engine", (2); slice S5).
//!
//! The closed key lists of a Strata server profile, model profile and Shadow, the value checks of
//! each key, and the render of `run@<id>.json` that `strata serve --profile` reads. Pure: the
//! install and the models folder are passed in.

use crate::bind::{self, Bind, Interface};
use crate::checks::{self, Refusal};
use crate::ini;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::ops::RangeInclusive;
use std::path::{Component, Path, PathBuf};

/// The keys a model profile names a file by: a file any Strata model profile names is kept by
/// the llama.cpp delete (ARCHITECTURE.md, (8) decision 12).
pub const FILE_KEYS: [&str; 9] = [
    "pack",
    "native",
    "ple-gguf",
    "native-dense-gguf",
    "mtp",
    "expert-profile",
    "expert-profile-save",
    "tokenizer",
    "mmproj",
];

/// The keys a `[Server]` section of a Strata server profile may name.
const SERVER_KEYS: [&str; 8] = [
    "Name",
    "Backend",
    "Parallel",
    "ShutdownTimeout",
    "AllowedHosts",
    "AnswerRoom",
    "ReasoningCloseRetry",
    "Tags",
];

/// The keys a Strata model profile may name.
pub const MODEL_KEYS: [&str; 21] = [
    "display-name",
    "shape",
    "arch",
    "pack",
    "native",
    "ple-gguf",
    "native-dense-gguf",
    "mtp",
    "expert-profile",
    "expert-profile-save",
    "tokenizer",
    "mmproj",
    "spec",
    "spec-min-p",
    "temperature",
    "top-p",
    "top-k",
    "min-p",
    "presence-penalty",
    "repetition-penalty",
    "reasoning-effort",
];

/// The keys a Strata Shadow (an entry of the instance profile) may name. `same-as` is the reserved
/// name key of the original model profile; the render never writes it.
const SHADOW_KEYS: [&str; 21] = [
    "display-name",
    "same-as",
    "gpu",
    "layer-split",
    "max-context",
    "kv",
    "expert-cache",
    "prefill",
    "vram-reserve-mib",
    "conversation-cache-mib",
    "conversation-cache-slots",
    "conversation-cache-min-free-mib",
    "ram-gib",
    "mmap-experts",
    "vision",
    "split-engine",
    "replicas",
    "adapt-every",
    "adapt-swaps",
    "ple-io",
    "expert-profile-learn",
];

/// The model keys that become engine flags, in strata-start's `FLAGS` order.
pub(crate) const FLAGS: [(&str, &str); 11] = [
    ("pack", "--pack"),
    ("native", "--native"),
    ("ple-gguf", "--ple-gguf"),
    ("expert-profile", "--expert-profile"),
    ("expert-cache", "--expert-cache"),
    ("prefill", "--prefill"),
    ("spec", "--spec"),
    ("spec-min-p", "--spec-min-p"),
    ("mtp", "--mtp"),
    ("max-context", "--max-context"),
    ("kv", "--kv"),
];

/// The keys that become engine flags with a value, after `FLAGS`, in the live run config's order.
pub(crate) const FLAGS_AFTER: [(&str, &str); 6] = [
    ("native-dense-gguf", "--native-dense-gguf"),
    ("vram-reserve-mib", "--vram-reserve-mib"),
    ("conversation-cache-mib", "--conversation-cache-mib"),
    ("conversation-cache-slots", "--conversation-cache-slots"),
    (
        "conversation-cache-min-free-mib",
        "--conversation-cache-min-free-mib",
    ),
    ("ple-io", "--ple-io"),
];

/// The keys that become engine flags with a value, last of the flags before `--vision`.
pub(crate) const FLAGS_LAST: [(&str, &str); 3] = [
    ("expert-profile-save", "--expert-profile-save"),
    ("adapt-every", "--adapt-every"),
    ("adapt-swaps", "--adapt-swaps"),
];

/// The sampling keys of a model profile and the names the run config's `sampling` object takes.
pub(crate) const SAMPLING: [(&str, &str); 6] = [
    ("temperature", "temperature"),
    ("top-p", "top_p"),
    ("top-k", "top_k"),
    ("min-p", "min_p"),
    ("presence-penalty", "presence_penalty"),
    ("repetition-penalty", "repetition_penalty"),
];

/// A parsed `[Server]` section of a Strata server profile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StrataServer {
    /// The backend package the instance runs: the one named, or the only one installed.
    pub backend: String,
    /// `Parallel`, when set.
    pub parallel: Option<i32>,
    /// `ShutdownTimeout` in seconds, when set (the launch takes it; the render does not).
    pub shutdown_timeout: Option<i32>,
    /// `AllowedHosts`, split at its commas.
    pub allowed_hosts: Vec<String>,
    /// `AnswerRoom`: `Some(false)` for off, `Some(true)` for on, `None` when unset.
    pub answer_room: Option<bool>,
    /// `ReasoningCloseRetry`: `Some(true)` for on, `Some(false)` for off, `None` when unset.
    pub reasoning_close_retry: Option<bool>,
}

/// The inputs of one instance's render.
pub struct RunInputs<'a> {
    /// The instance id (`run@<id>.json`).
    pub id: &'a str,
    /// The server profile of the instance.
    pub server: &'a StrataServer,
    /// The record's address.
    pub host: &'a str,
    /// The record's port.
    pub port: u16,
    /// The id of the model profile the Shadow belongs to.
    pub original_id: &'a str,
    /// The model profile's keys, key to value.
    pub profile: &'a BTreeMap<String, String>,
    /// The one Shadow switched on, its keys, key to value.
    pub shadow: &'a BTreeMap<String, String>,
    /// The node's models folder.
    pub models: &'a Path,
    /// The folder holding `<backend>/` (`/opt/strata` on a node).
    pub install: &'a Path,
    /// The instance's state folder (`state/<id>`).
    pub state: &'a Path,
}

/// The digest of what a launch starts with (`ARCHITECTURE.md` (10), "The drift read of a Strata
/// row"): SHA-256 in lowercase hex over a length-prefixed encoding, in a fixed order, of the server
/// profile, the model profile's and the Shadow's keys, the original profile id, the host, the
/// port, the models folder and the backend. It reads no file and leaves out the state folder, so
/// the learnt expert profile never moves it.
pub fn inputs_digest(inputs: &RunInputs) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;

    fn field(h: &mut Sha256, text: &str) {
        h.update((text.len() as u64).to_le_bytes());
        h.update(text.as_bytes());
    }
    fn count(h: &mut Sha256, n: usize) {
        h.update((n as u64).to_le_bytes());
    }
    fn opt(h: &mut Sha256, text: Option<String>) {
        match text {
            Some(t) => {
                h.update([1]);
                field(h, &t);
            }
            None => h.update([0]),
        }
    }
    fn map(h: &mut Sha256, m: &BTreeMap<String, String>) {
        count(h, m.len());
        for (k, v) in m {
            field(h, k);
            field(h, v);
        }
    }

    let s = inputs.server;
    let mut h = Sha256::new();
    field(&mut h, &s.backend);
    opt(&mut h, s.parallel.map(|v| v.to_string()));
    opt(&mut h, s.shutdown_timeout.map(|v| v.to_string()));
    count(&mut h, s.allowed_hosts.len());
    for host in &s.allowed_hosts {
        field(&mut h, host);
    }
    opt(&mut h, s.answer_room.map(|v| v.to_string()));
    opt(&mut h, s.reasoning_close_retry.map(|v| v.to_string()));
    field(&mut h, inputs.original_id);
    map(&mut h, inputs.profile);
    map(&mut h, inputs.shadow);
    field(&mut h, inputs.host);
    field(&mut h, &inputs.port.to_string());
    field(&mut h, &inputs.models.to_string_lossy());
    h.finalize().iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// A refusal of `key` with its values, in the order the text takes them.
fn refusal(key: &'static str, values: &[&dyn Display]) -> Refusal {
    Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    }
}

/// `text`, the value of a key, as a whole number in `range`.
fn whole(key: &str, text: &str, range: &RangeInclusive<i32>) -> Result<i32, Refusal> {
    ini::parse_int_in(text, range).ok_or_else(|| {
        refusal(
            "not-whole-number-in-range",
            &[&key, &text.trim(), range.start(), range.end()],
        )
    })
}

/// `text`, the value of a key, as a finite number.
fn decimal(key: &str, text: &str) -> Result<f64, Refusal> {
    ini::parse_float(text)
        .filter(|v| v.is_finite())
        .ok_or_else(|| refusal("not-a-number", &[&key, &text.trim()]))
}

/// `text`, the value of a key, as a number from 0 to 1.
fn unit_share(key: &str, text: &str) -> Result<(), Refusal> {
    if (0.0..=1.0).contains(&decimal(key, text)?) {
        Ok(())
    } else {
        Err(refusal("share-out-of-range", &[&key, &text.trim()]))
    }
}

/// `text`, the value of a sampling key, as a finite number `inside` accepts.
fn sampling_range(key: &str, text: &str, inside: impl Fn(f64) -> bool) -> Result<(), Refusal> {
    if inside(decimal(key, text)?) {
        Ok(())
    } else {
        Err(refusal(
            "strata-sampling-out-of-range",
            &[&key, &text.trim()],
        ))
    }
}

/// The card indices of a gpu value: a comma list of whole numbers, `None` when it is not one.
fn gpu_indices(text: &str) -> Option<Vec<u32>> {
    text.split(',')
        .map(|part| part.trim().parse().ok())
        .collect()
}

/// `flag` and its value, when the key is set.
fn push_flag(args: &mut Vec<String>, flag: &str, value: Option<&str>) {
    if let Some(value) = value {
        args.push(flag.to_string());
        args.push(value.to_string());
    }
}

/// A JSON value as its text.
fn js(value: impl Into<Value>) -> String {
    value.into().to_string()
}

/// A path as the text the render writes.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A JSON object with its keys written in the order given (`serde_json`'s map sorts them). Each
/// value is already JSON text.
fn ordered(entries: &[(&str, String)], open: &str, sep: &str, close: &str) -> String {
    let body: Vec<String> = entries
        .iter()
        .map(|(key, value)| format!("\"{key}\": {value}"))
        .collect();
    format!("{open}{}{close}", body.join(sep))
}

/// `key` of a model profile, required by the render.
fn required<'a>(
    profile: &'a BTreeMap<String, String>,
    key: &'static str,
) -> Result<&'a str, Refusal> {
    profile
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| refusal("strata-model-key-missing", &[&key]))
}

/// A key outside `keys` is refused by name.
fn check_key(keys: &[&str], key: &str, refused: &'static str) -> Result<(), Refusal> {
    if keys.contains(&key) {
        Ok(())
    } else {
        Err(refusal(refused, &[&key]))
    }
}

/// The key of a server profile is one it may name.
pub fn check_server_key(key: &str) -> Result<(), Refusal> {
    check_key(&SERVER_KEYS, key, "server-unknown-key")
}

/// The key of a model profile is one it may name.
pub fn check_model_key(key: &str) -> Result<(), Refusal> {
    check_key(&MODEL_KEYS, key, "model-profile-unknown-key")
}

/// The key of a Shadow is one it may name.
pub fn check_shadow_key(key: &str) -> Result<(), Refusal> {
    check_key(&SHADOW_KEYS, key, "model-profile-unknown-key")
}

/// The keys and the `kv` value of a whole model profile are ones its shape takes.
pub fn check_model_profile(profile: &BTreeMap<String, String>) -> Result<(), Refusal> {
    let shape = profile.get("shape").map_or("default", String::as_str);
    check_shape(shape, profile.iter(), profile.get("kv"))
}

/// The engine-flag keys a shape's program takes, and its `kv` values; a shape not listed takes all
/// of `FLAGS`, `FLAGS_AFTER` and `FLAGS_LAST` and the default's `kv`.
fn shape_flags(shape: &str) -> Option<&'static [&'static str]> {
    match shape {
        "hy4" => Some(&["native", "max-context", "kv"]),
        "inkling2" => Some(&["native", "max-context", "kv", "vram-reserve-mib"]),
        "nemochonk" => Some(&[
            "pack",
            "max-context",
            "conversation-cache-mib",
            "conversation-cache-slots",
            "ram-gib",
        ]),
        _ => None,
    }
}

/// The `kv` values a shape's program takes.
fn shape_kv(shape: &str) -> &'static [&'static str] {
    match shape {
        "q4_lite" => &["fp16", "int8", "q4_0", "k8v4", "fp8"],
        "hy4" => &["fp16", "q8", "auto"],
        "inkling2" => &["auto", "fp16", "fp8"],
        "nemochonk" => &[],
        _ => &["fp16", "int8", "q4_0", "k8v4"],
    }
}

/// Whether a key with this value becomes an engine flag (the switches only when on).
fn emits_flag(key: &str, value: &str) -> bool {
    match key {
        "mmap-experts" => value == "true",
        "expert-profile-learn" => value == "on",
        "ram-gib" => true,
        _ => FLAGS
            .iter()
            .chain(&FLAGS_AFTER)
            .chain(&FLAGS_LAST)
            .any(|(name, _)| *name == key),
    }
}

/// Each flag key is one the shape's program takes, and each `kv` is one it takes.
fn check_shape<'a>(
    shape: &str,
    pairs: impl Iterator<Item = (&'a String, &'a String)>,
    kv: impl IntoIterator<Item = &'a String>,
) -> Result<(), Refusal> {
    let allowed = shape_flags(shape);
    for (key, value) in pairs {
        // nemochonk splits no layers; any other value only disturbs serve's card order.
        let split = shape == "nemochonk" && key == "layer-split" && value != "auto";
        if split || key == "ram-gib" && allowed.is_none() {
            return Err(refusal("strata-shape-key", &[key, &shape]));
        }
        if let Some(allowed) = allowed {
            if emits_flag(key, value) && !allowed.contains(&key.as_str()) {
                return Err(refusal("strata-shape-key", &[key, &shape]));
            }
        }
    }
    for value in kv {
        if !shape_kv(shape).contains(&value.as_str()) {
            return Err(refusal("strata-kv-value", &[value, &shape]));
        }
    }
    Ok(())
}

/// The value of a model profile key is one the engine takes.
pub fn check_model_value(key: &str, value: &str) -> Result<(), Refusal> {
    match key {
        "shape" => checks::one_of(
            key,
            value,
            &["default", "q4_lite", "hy4", "inkling2", "nemochonk"],
        ),
        "top-k" => checks::whole_number(key, value, &(1..=64)),
        "temperature" | "presence-penalty" => sampling_range(key, value, |v| v >= 0.0),
        "repetition-penalty" => sampling_range(key, value, |v| v > 0.0),
        "top-p" => sampling_range(key, value, |v| v > 0.0 && v <= 1.0),
        "min-p" => sampling_range(key, value, |v| (0.0..=1.0).contains(&v)),
        "spec-min-p" => unit_share(key, value),
        _ => Ok(()),
    }
}

/// The value of a Shadow key is one the engine takes.
pub fn check_shadow_value(key: &str, value: &str) -> Result<(), Refusal> {
    match key {
        "split-engine" => match value {
            "off" => Ok(()),
            "auto" | "on" => Err(refusal("strata-split-engine-off-only", &[&value])),
            _ => checks::one_of(key, value, &["off"]),
        },
        "vision" => checks::one_of(key, value, &["off", "cpu", "gpu"]),
        "mmap-experts" => checks::one_of(key, value, &["true", "false"]),
        "ple-io" => checks::one_of(key, value, &["direct", "mmap", "ram"]),
        "expert-profile-learn" => checks::one_of(key, value, &["on", "off"]),
        "ram-gib" | "conversation-cache-min-free-mib" => {
            checks::whole_number(key, value, &ini::INT_NON_NEGATIVE)
        }
        "gpu" => gpu_indices(value)
            .map(|_| ())
            .ok_or_else(|| refusal("strata-gpu-list", &[&value])),
        "replicas" => checks::whole_number(key, value, &ini::INT_POSITIVE),
        _ => Ok(()),
    }
}

/// A path the engine writes is absolute, has no `..`, and lies under one of `folders`.
pub fn check_write_path(key: &str, value: &str, folders: &[&Path]) -> Result<(), Refusal> {
    let path = Path::new(value);
    let inside = folders.iter().any(|folder| path.starts_with(*folder));
    let climbs = path.components().any(|c| c == Component::ParentDir);
    // A file the engine would write through a link a `pai` member planted: the link is the
    // final component, so the parent check cannot see it.
    let link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    if path.is_absolute() && !climbs && inside && !link {
        Ok(())
    } else {
        Err(refusal("strata-write-path", &[&key, &value]))
    }
}

/// The `[Server]` values of a Strata server profile, each judged by its key and then by
/// `checks::model_value_text`: its keys and their values, not its
/// backend (`server_from_ini` resolves that against the installed packages).
pub fn server_values(text: &str) -> Result<StrataServer, Refusal> {
    let keys = server_keys(text);
    let mut server = StrataServer::default();
    for (key, value) in &keys {
        check_server_key(key)?;
        match key.as_str() {
            "Backend" => checks::one_of(key, value, &["hip", "cuda"])?,
            "Parallel" => server.parallel = Some(whole(key, value, &ini::INT_POSITIVE)?),
            "ShutdownTimeout" => server.shutdown_timeout = Some(whole(key, value, &(0..=300))?),
            "AnswerRoom" | "ReasoningCloseRetry" => {
                checks::one_of(key, value, &["on", "off"])?;
                let on = value == "on";
                if key == "AnswerRoom" {
                    server.answer_room = Some(on);
                } else {
                    server.reasoning_close_retry = Some(on);
                }
            }
            "AllowedHosts" => {
                server.allowed_hosts = value
                    .split(',')
                    .map(str::trim)
                    .filter(|host| !host.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            _ => {}
        }
        checks::model_value_text(key, value)?;
    }
    Ok(server)
}

/// The `[Server]` section of a Strata server profile, checked: its keys, its values, and the
/// backend it runs. `installed` names the backend packages on the node.
pub fn server_from_ini(text: &str, installed: &[&str]) -> Result<StrataServer, Refusal> {
    let keys = server_keys(text);
    let mut server = server_values(text)?;
    server.backend = match keys.get("Backend") {
        Some(named) if installed.contains(&named.as_str()) => named.clone(),
        Some(named) => return Err(refusal("strata-backend-not-installed", &[&named])),
        None => match installed {
            [only] => only.to_string(),
            [] => return Err(refusal("strata-backend-not-installed", &[&"hip or cuda"])),
            _ => {
                let names: Vec<&dyn Display> =
                    installed.iter().map(|n| n as &dyn Display).collect();
                return Err(refusal("strata-backend-unset", &names));
            }
        },
    };
    Ok(server)
}

/// The keys of the `[Server]` section of a server profile text.
fn server_keys(text: &str) -> std::collections::BTreeMap<String, String> {
    ini::parse_sections(text)
        .into_iter()
        .find(|section| section.id == "Server")
        .map(|section| section.keys)
        .unwrap_or_default()
}

/// At most one Shadow is switched on in a Strata instance profile.
pub fn check_one_model(enabled: usize) -> Result<(), Refusal> {
    if enabled > 1 {
        Err(Refusal {
            key: "strata-one-model",
            values: Vec::new(),
        })
    } else {
        Ok(())
    }
}

/// A Bind of a Strata instance is the wildcard, or resolves to one address.
pub fn check_one_address(value: &str, interfaces: &[Interface]) -> Result<(), Refusal> {
    let bind = bind::parse(value)?;
    // A named interface that holds no address is refused by its name, not read as a Bind of no address.
    if let Bind::Members(members) = &bind {
        for member in members {
            if let bind::Member::Interface(name) = member {
                if !interfaces
                    .iter()
                    .any(|i| &i.name == name && !i.addrs.is_empty())
                {
                    return Err(Refusal {
                        key: "strata-bind-interface-absent",
                        values: vec![name.clone()],
                    });
                }
            }
        }
    }
    // `localhost` alone is the IPv4 loopback socket: the IPv6 one beside it on a dual-stack
    // loopback is not a second address of the choice.
    let localhost_alone =
        matches!(&bind, Bind::Members(m) if m.as_slice() == [bind::Member::Localhost]);
    if matches!(bind, Bind::All) || localhost_alone || bind::resolve(&bind, interfaces).len() <= 1 {
        Ok(())
    } else {
        Err(Refusal {
            key: "strata-one-address",
            values: Vec::new(),
        })
    }
}

/// The engine file a shape's folder holds: `strata`, except the shapes that ship their own name.
pub(crate) fn engine_file(shape: &str) -> &'static str {
    match shape {
        "hy4" => "strata-hy4",
        "inkling2" => "strata-inkling",
        "nemochonk" => "strata-nemochonk",
        _ => "strata",
    }
}

/// The engine folder of a shape: `shapes/<shape>/engine/<package>` with the shape's engine file in
/// the installed backend, or the backend's own `engine` folder for the default shape.
fn engine_folder(
    base: &Path,
    shape: &str,
    backend: &str,
    layout: Layout,
) -> Result<PathBuf, Refusal> {
    if shape == "default" {
        return Ok(base.join("engine"));
    }
    let root = base.join("shapes").join(shape).join("engine");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|folder| folder.join(layout.program(engine_file(shape))).is_file())
        .collect();
    if found.len() != 1 {
        return Err(refusal("strata-shape-engine", &[&shape, &backend]));
    }
    Ok(found.remove(0))
}

/// The `expert-profile-save` path is under the models folder or the state folder, both lexically
/// and on the canonical path of its parent, so a link a `pai` member plants cannot point it
/// elsewhere. Fails closed when the parent does not exist.
fn check_save_path(path: &str, models: &Path, state: &Path) -> Result<(), Refusal> {
    check_write_path("expert-profile-save", path, &[models, state])?;
    let refused = || refusal("strata-write-path", &[&"expert-profile-save", &path]);
    let parent = Path::new(path)
        .parent()
        .and_then(|parent| std::fs::canonicalize(parent).ok())
        .ok_or_else(refused)?;
    let inside = [models, state].iter().any(|folder| {
        std::fs::canonicalize(folder).is_ok_and(|canonical| parent.starts_with(canonical))
    });
    if inside {
        Ok(())
    } else {
        Err(refused())
    }
}

/// The `vision` object of strata-start: the picture reader beside the engine.
fn vision_object(
    vision: &str,
    mmproj: &str,
    native: &str,
    engine: &Path,
    backend: &str,
    layout: Layout,
) -> String {
    let program = |name: &str| js(text(&engine.join(layout.program(name))));
    let mut out = vec![("mmproj", js(mmproj)), ("model", js(native))];
    if vision == "gpu" {
        if backend == "cuda" {
            out.push(("exe", program("strata-vision")));
        } else {
            out.push(("exe", program("strata-vision-hip")));
            out.push(("cpu_exe", program("strata-vision")));
        }
        out.push(("gpu", js(true)));
        out.push(("max_tokens", js(1024)));
    } else {
        let threads = std::thread::available_parallelism().map_or(8, |n| n.get()) / 2;
        out.push(("exe", program("strata-vision")));
        out.push(("gpu", js(false)));
        out.push(("max_tokens", js(300)));
        out.push(("threads", js(threads.clamp(1, 16))));
    }
    ordered(&out, "{", ", ", "}")
}

/// Which install tree a render and a backend marker read (`ARCHITECTURE.md`, "Strata on Windows").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Linux,
    Windows,
}

impl Layout {
    /// The layout of the system this program is built for.
    pub const HOST: Layout = if cfg!(windows) {
        Layout::Windows
    } else {
        Layout::Linux
    };

    /// The file name of the program `name`.
    fn program(self, name: &str) -> String {
        match self {
            Layout::Linux => name.to_string(),
            Layout::Windows => format!("{name}.exe"),
        }
    }
}

/// The folders the Windows HIP engine's libraries are in: `lib_dirs` of the engine folder's
/// `BUILD.json`, joined to the folder. No file or no key is none; an entry that could leave the
/// folder is refused.
fn build_lib_dirs(engine: &Path) -> Result<Vec<String>, Refusal> {
    let file = engine.join("BUILD.json");
    let bad = |why: &dyn Display| refusal("strata-build-json", &[&file.display(), why]);
    let contents = match std::fs::read_to_string(&file) {
        Ok(contents) => contents,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(bad(&e)),
    };
    let build: Value = serde_json::from_str(&contents).map_err(|e| bad(&e))?;
    let entries = match build.get("lib_dirs") {
        None => return Ok(Vec::new()),
        Some(value) => value
            .as_array()
            .and_then(|list| list.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
            .ok_or_else(|| bad(&"lib_dirs"))?,
    };
    entries
        .into_iter()
        .map(|entry| {
            // A drive or a root in either spelling, and `..` between either separator.
            let parts = || entry.split(['/', '\\']);
            if entry.starts_with(['/', '\\']) || entry.contains(':') || parts().any(|p| p == "..") {
                return Err(refusal("strata-lib-dir", &[&entry, &file.display()]));
            }
            let mut dir = engine.to_path_buf();
            dir.extend(parts().filter(|p| !p.is_empty()));
            Ok(text(&dir))
        })
        .collect()
}

/// What the Windows service starts: program, argv, current folder and the environment's changes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowsLaunch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(&'static str, String)>,
    pub env_remove: Vec<&'static str>,
}

/// The Windows launch of one instance (`ARCHITECTURE.md`, "Strata on Windows", decision 4). `state`
/// is the instance's own state folder; `q4_chosen` says the service's environment already names
/// one of Strata's R9700 variables.
pub fn windows_launch(
    install: &Path,
    run: &Path,
    host: &str,
    port: u16,
    server: &StrataServer,
    state: &Path,
    q4_chosen: bool,
) -> WindowsLaunch {
    let cwd = install
        .join(&server.backend)
        .join("terminal")
        .join("current");
    let mut args: Vec<String> = ["-m", "serve.server", "--engine", "strata", "--config"]
        .map(str::to_string)
        .to_vec();
    args.push(run.to_string_lossy().into_owned());
    // The rest is what `strata serve` takes after its profile, then the owner's pipe.
    args.extend(serve_args(run, host, port, server).into_iter().skip(3));
    args.extend(["--owner-fd", "0"].map(str::to_string));
    let home = state.join("home").to_string_lossy().into_owned();
    let mut env = vec![
        ("PYTHONUTF8", "1".to_string()),
        ("PYTHONNOUSERSITE", "1".to_string()),
        ("STRATA_NO_ACQUIRE", "1".to_string()),
        ("LOCALAPPDATA", home.clone()),
        ("APPDATA", home),
    ];
    // As on Linux: Strata's "fast" R9700 path hangs on long prompts.
    if server.backend == "hip" && !q4_chosen {
        env.push(("STRATA_R9700_Q4_EXACT", "1".to_string()));
    }
    WindowsLaunch {
        program: cwd.join("python").join("python.exe"),
        args,
        cwd,
        env,
        env_remove: vec!["PYTHONHOME", "PYTHONPATH"],
    }
}

/// The render of `run@<id>.json`: the server profile's keys, the record's address, then the one
/// Shadow switched on with its model's keys, in the live run config's fixed order.
pub fn render_run(inputs: &RunInputs) -> Result<String, Refusal> {
    render_run_for(inputs, Layout::HOST)
}

/// [`render_run`] for the install tree of `layout`.
pub fn render_run_for(inputs: &RunInputs, layout: Layout) -> Result<String, Refusal> {
    let (profile, shadow, server) = (inputs.profile, inputs.shadow, inputs.server);
    // Every key and value the render reads is checked first, so an unknown word is refused here
    // and never written into the run config.
    for (key, value) in profile {
        check_model_key(key)?;
        check_model_value(key, value)?;
    }
    for (key, value) in shadow {
        check_shadow_key(key)?;
        check_shadow_value(key, value)?;
    }
    check_serveable(profile, shadow)?;
    let shape = profile.get("shape").map_or("default", String::as_str);
    let get = |key: &str| {
        shadow
            .get(key)
            .or_else(|| profile.get(key))
            .map(String::as_str)
    };
    // Learning on (S8a): the instance saves into its own state folder, and the model profile may
    // not also name a save, so there is one writer of the learnt file.
    let learning = shadow.get("expert-profile-learn").map(String::as_str) == Some("on");
    if learning && profile.contains_key("expert-profile-save") {
        return Err(refusal("strata-expert-profile-save-twice", &[]));
    }
    // One file per model profile: a table learnt on one model says nothing of another.
    let learn_file = format!("expert-profile-{}.bin", inputs.original_id);
    let learn_path = text(&inputs.state.join(learn_file));
    // The engine writes the learnt file, so a link planted there is refused, not followed.
    if learning {
        check_write_path("expert-profile-learn", &learn_path, &[inputs.state])?;
    }
    // A learnt file that is a regular file seeds the run; anything else seeds from the model.
    let learnt = learning && std::fs::symlink_metadata(&learn_path).is_ok_and(|m| m.is_file());
    let seed = if learnt {
        Some(learn_path.as_str())
    } else {
        get("expert-profile")
    };
    let own_flags = shape_flags(shape).is_some();
    // nemochonk's program is the ncx runtime: it takes the pack as `--model` and no native
    // (ARCHITECTURE.md, "The shape engines", nemochonk's render).
    let nemochonk = shape == "nemochonk";
    let pack = if own_flags && !nemochonk {
        None
    } else {
        Some(required(profile, "pack")?)
    };
    let native = if nemochonk {
        None
    } else {
        Some(required(profile, "native")?)
    };
    let vision = shadow.get("vision").map_or("off", String::as_str);
    if vision != "off" {
        required(profile, "mmproj")?;
    }

    let backend = server.backend.as_str();
    let base = inputs.install.join(backend);
    let not_installed = || refusal("strata-backend-not-installed", &[&backend]);
    if !base.is_dir() {
        return Err(not_installed());
    }
    let engine = engine_folder(&base, shape, backend, layout)?;
    check_shape(
        shape,
        profile.iter().chain(shadow.iter()),
        profile.get("kv").into_iter().chain(shadow.get("kv")),
    )?;
    let own_tokenizer = if own_flags {
        Some(required(profile, "tokenizer")?)
    } else {
        None
    };
    let terminal = std::fs::canonicalize(base.join("terminal").join("current"))
        .map_err(|_| not_installed())?;
    let terminal = crate::paths::strip_extended_prefix(terminal);
    let exe = engine.join(layout.program(engine_file(shape)));

    let mut args: Vec<String> = Vec::new();
    if nemochonk {
        // nemochonk's own flag names, in the design's order; the vision goes through the run
        // config's keys, never the args.
        push_flag(&mut args, "--model", pack);
        push_flag(&mut args, "--ctx", get("max-context"));
        push_flag(
            &mut args,
            "--conversation-cache-mib",
            get("conversation-cache-mib"),
        );
        push_flag(
            &mut args,
            "--conversation-cache-slots",
            get("conversation-cache-slots"),
        );
    } else {
        for (key, flag) in FLAGS.into_iter().chain(FLAGS_AFTER) {
            let value = if key == "expert-profile" {
                seed
            } else {
                get(key)
            };
            push_flag(&mut args, flag, value);
        }
        if get("mmap-experts") == Some("true") {
            args.push("--mmap-experts".to_string());
        }
        if !learning {
            if let Some(path) = get("expert-profile-save") {
                check_save_path(path, inputs.models, inputs.state)?;
            }
        }
        for (key, flag) in FLAGS_LAST {
            let value = if key == "expert-profile-save" && learning {
                Some(learn_path.as_str())
            } else {
                get(key)
            };
            push_flag(&mut args, flag, value);
        }
        if vision != "off" {
            args.push("--vision".to_string());
            // A shape with its own program takes the picture reader's file, no run-config object.
            if own_flags {
                args.push(required(profile, "mmproj")?.to_string());
            }
        }
        if vision == "gpu" && !own_flags && get("vram-reserve-mib").is_none() {
            args.push("--vram-reserve-mib".to_string());
            args.push("700".to_string());
        }
    }

    let gpu = match get("gpu") {
        Some(value) => {
            Some(gpu_indices(value).ok_or_else(|| refusal("strata-gpu-list", &[&value]))?)
        }
        None => None,
    };
    let tokenizer = match (own_tokenizer, profile.get("tokenizer"), pack) {
        (Some(set), ..) => set.to_string(),
        (None, Some(set), _) => set.clone(),
        (None, None, pack) => text(&Path::new(pack.unwrap_or_default()).join("tokenizer")),
    };

    let mut sampling: Vec<(&str, String)> = Vec::new();
    for (key, name) in SAMPLING {
        if let Some(value) = profile.get(key) {
            let number = if key == "top-k" {
                js(whole(key, value, &(1..=64))?)
            } else {
                js(decimal(key, value)?)
            };
            sampling.push((name, number));
        }
    }

    let mut entries: Vec<(&str, String)> = vec![
        ("exe", js(text(&exe))),
        ("args", js(args)),
        ("cwd", js(text(&terminal))),
        ("tokenizer", js(tokenizer)),
        (
            "lib_dirs",
            js(if backend == "cuda" {
                vec![text(&engine)]
            } else if layout == Layout::Windows {
                build_lib_dirs(&engine)?
            } else {
                Vec::new()
            }),
        ),
    ];
    if nemochonk {
        let ram_gib = shadow.get("ram-gib").map_or("0", String::as_str);
        entries.insert(
            2,
            (
                "user_args",
                js(vec!["--ram-gib".to_string(), ram_gib.to_string()]),
            ),
        );
    }
    if let Some(arch) = profile.get("arch") {
        entries.push(("arch", js(arch.as_str())));
    } else if shape == "q4_lite" {
        entries.push(("arch", js("qwen4exp_q4_lite")));
    } else if nemochonk {
        entries.push(("arch", js("nemochonk")));
    }
    if let Some(gpu) = gpu {
        entries.push(("gpu", js(gpu)));
        entries.push(("gpus_asked", js(true)));
    }
    if let Some(split) = shadow.get("layer-split") {
        entries.push(("layer_split", js(split.as_str())));
    }
    if let Some(parallel) = server.parallel {
        entries.push(("parallel", js(parallel)));
    }
    if let Some(replicas) = shadow.get("replicas") {
        entries.push((
            "replicas",
            js(whole("replicas", replicas, &ini::INT_POSITIVE)?),
        ));
    }
    entries.push(("split_engine", js("off")));
    if !sampling.is_empty() {
        entries.push(("sampling", ordered(&sampling, "{", ", ", "}")));
    }
    if let Some(effort) = profile.get("reasoning-effort") {
        entries.push(("reasoning_effort", js(effort.as_str())));
    }
    if vision != "off" && !own_flags {
        let mmproj = required(profile, "mmproj")?;
        let native = native.unwrap_or_default();
        entries.push((
            "vision",
            vision_object(vision, mmproj, native, &engine, backend, layout),
        ));
    }
    if nemochonk && vision != "off" {
        // strata's serve rebuilds the picture reader's flags from these run-config keys
        // (nemochonk_kind.py `_pack_keys`); the args never carry them.
        entries.push(("nemochonk_vision", js(required(profile, "mmproj")?)));
        entries.push(("nemochonk_vision_device", js(vision)));
    }
    let model_name = shadow
        .get("display-name")
        .or_else(|| profile.get("display-name"))
        .map_or(inputs.original_id, String::as_str);
    entries.push(("model_name", js(model_name)));
    entries.push(("log", js(text(&inputs.state.join("strata.log")))));
    entries.push(("port", js(inputs.port)));
    entries.push(("backend", js(backend)));
    entries.push(("host", js(inputs.host)));
    entries.push(("open_browser", js(false)));
    if !server.allowed_hosts.is_empty() {
        entries.push(("allowed_hosts", js(server.allowed_hosts.clone())));
    }
    if server.answer_room == Some(false) {
        entries.push(("answer_room", js(false)));
    }
    if server.reasoning_close_retry == Some(true) {
        entries.push(("reasoning_close_retry", js(true)));
    }
    Ok(ordered(&entries, "{\n  ", ",\n  ", "\n}\n"))
}

/// The shutdown timeout `strata serve` takes when the profile leaves `ShutdownTimeout` unset.
pub const DEFAULT_SHUTDOWN_TIMEOUT: i32 = 30;

/// The argv of `strata serve` for one instance (`ARCHITECTURE.md`, "Strata as the second engine", (3)).
pub fn serve_args(profile: &Path, host: &str, port: u16, server: &StrataServer) -> Vec<String> {
    vec![
        "serve".to_string(),
        "--profile".to_string(),
        profile.to_string_lossy().into_owned(),
        "--host".to_string(),
        host.to_string(),
        "--port".to_string(),
        port.to_string(),
        "--offline".to_string(),
        "--shutdown-timeout".to_string(),
        server
            .shutdown_timeout
            .unwrap_or(DEFAULT_SHUTDOWN_TIMEOUT)
            .to_string(),
    ]
}

/// Whether a `GET /health` body says the engine is loaded (`loaded` is the JSON `true`).
pub fn health_is_ready(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| value.get("loaded").and_then(Value::as_bool))
        == Some(true)
}

/// The save of Strata's model profile pool `new` over `old` (S7m1): it adds and removes no
/// section (`strata-pool-sections`; create and delete own that), and every section it changes
/// passes S5's model profile key and value checks and the text rule.
pub fn models_file(new: &str, old: &str) -> Result<(), Refusal> {
    if let Err(e) = ini::strict_sections(new) {
        return Err(refusal("strata-pool-line", &[&e.section, &e.key]));
    }
    let new = ini::parse_sections(new);
    let old = ini::parse_sections(old);
    // Section ids match in any letter case, as the readers match them.
    let ids = |sections: &[ini::Section]| {
        let mut ids: Vec<String> = sections.iter().map(|s| s.id.to_ascii_lowercase()).collect();
        ids.sort();
        ids
    };
    if ids(&new) != ids(&old) {
        return Err(refusal("strata-pool-sections", &[]));
    }
    for section in &new {
        if old
            .iter()
            .any(|o| o.id.eq_ignore_ascii_case(&section.id) && o.keys == section.keys)
        {
            continue;
        }
        for (key, value) in &section.keys {
            check_model_key(key)?;
            check_model_value(key, value)?;
            checks::model_value_text(key, value)?;
        }
        check_model_profile(&section.keys)?;
    }
    Ok(())
}

/// Whether the model profile `profile` merged with the configuration `shadow` is one
/// `strata serve` can start: speculative decoding (`spec`) needs a `prefill` chunk.
pub fn check_serveable(
    profile: &BTreeMap<String, String>,
    shadow: &BTreeMap<String, String>,
) -> Result<(), Refusal> {
    let has = |key: &str| shadow.contains_key(key) || profile.contains_key(key);
    if has("spec") && !has("prefill") {
        return Err(refusal("strata-spec-needs-prefill", &[]));
    }
    Ok(())
}

/// Whether the Shadow keys `shadow` fit the model profile `profile` a save moves the Shadow to:
/// the refusals the start would give on the model's shape and files (`render_run_for`).
pub fn check_new_original(
    profile: &BTreeMap<String, String>,
    shadow: &BTreeMap<String, String>,
) -> Result<(), Refusal> {
    check_shape(
        profile.get("shape").map_or("default", String::as_str),
        profile.iter().chain(shadow.iter()),
        profile.get("kv").into_iter().chain(shadow.get("kv")),
    )?;
    if shadow.get("vision").is_some_and(|vision| vision != "off") {
        required(profile, "mmproj")?;
    }
    let learning = shadow.get("expert-profile-learn").map(String::as_str) == Some("on");
    if learning && profile.contains_key("expert-profile-save") {
        return Err(refusal("strata-expert-profile-save-twice", &[]));
    }
    Ok(())
}

/// The configuration values of a Shadow entry (S7m1): `same-as` and `enabled` are the save's own
/// (`model-profile-stay-key`); any other key is a Shadow key, its value judged by
/// `checks::model_value_text` and then by the key.
pub fn entry_values(values: &BTreeMap<String, String>) -> Result<(), Refusal> {
    for (key, value) in values {
        if matches!(key.as_str(), "same-as" | "enabled") {
            return Err(refusal("model-profile-stay-key", &[key]));
        }
        check_shadow_key(key)?;
        checks::model_value_text(key, value)?;
        check_shadow_value(key, value)?;
    }
    Ok(())
}

/// The whole-number keys of a Shadow entry, judged where the value differs from the held one.
pub fn check_changed_whole_numbers(
    new: &BTreeMap<String, String>,
    held: &BTreeMap<String, String>,
) -> Result<(), Refusal> {
    for (key, range) in [
        ("max-context", ini::INT_POSITIVE),
        ("conversation-cache-mib", ini::INT_NON_NEGATIVE),
        ("conversation-cache-slots", ini::INT_NON_NEGATIVE),
    ] {
        match new.get(key) {
            Some(value) if held.get(key) != Some(value) => {
                checks::whole_number(key, value, &range)?
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "strata_cfg_tests.rs"]
mod tests;
