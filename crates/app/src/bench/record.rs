//! A benchmark run's way into bench.db: the impure glue between `exec` (which
//! measures) and `db` (which stores).
//!
//! One `Recorder` per tab run or sweep leg. It detects the machine and the
//! software once, then holds one run per model profile as the engine reaches it and
//! writes it when that model profile is done, so the order of the runs in the
//! campaign is the order the model profiles were measured in (the tab's baseline is
//! the first). A run that fails or is cancelled is never written, and neither
//! is a campaign with no finished run (`db` module header).
//!
//! Recording is NEVER allowed to fail a benchmark: a database that cannot be
//! opened or written turns into one warning in the report and the run goes on.
//! The measurement is the expensive part; losing its index is recoverable,
//! losing the measurement is not.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::db::{self, Sample};
use super::{Mode, Plan, Point};
use crate::server_control::{self, ConfigFile};
use crate::{gguf, model_profiles, runstate, server_cfg};
use pai_core::gguf_shape::shard_set;

/// Which campaign a run lands in, and under which label. `None` in the plan
/// means "a campaign of its own", named after the run's stamp.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Campaign {
    pub name: String,
    pub question: String,
    /// The run's label when the plan has ONE model profile (a sweep leg's
    /// `key=value`); the model profile id otherwise.
    pub label: Option<String>,
}

pub struct Recorder {
    path: PathBuf,
    plan: Plan,
    spec: Campaign,
    started: String,
    machine: db::Machine,
    software: db::Software,
    current: Option<Pending>,
    /// Per model profile name, the hardware keys the measured instance runs
    /// it with (`set_entries`).
    entries: Vec<(String, Vec<(String, String)>)>,
}

/// The engine's preset of the model profile `id`: its section, the measured
/// instance's entry winning.
pub(super) fn engine_preset(
    id: &str,
    entry: &[(String, String)],
) -> std::collections::BTreeMap<String, String> {
    let mut preset = server_control::read_section(ConfigFile::Models, id);
    preset.extend(entry.iter().cloned());
    preset
}

/// The run being measured, held in memory until it is committed or dropped.
struct Pending {
    model_profile: String,
    label: String,
    started_utc: String,
    /// When the last sample landed: the run's end, read off the clock.
    ended_utc: String,
    /// `None` for a model file that cannot be read: the run is not recorded.
    model: Option<db::Model>,
    params: Vec<(&'static str, Vec<(String, String)>)>,
    gpus: Vec<(String, String)>,
    samples: Vec<Sample>,
    log: Arc<Mutex<String>>,
    /// The model profile's `device` ids: recorded in `run_device` even when no
    /// buffer line names them.
    pinned: Vec<String>,
    /// `run_device`, read once after the first measured prompt (`read_memory`).
    devices: Vec<db::DeviceMemory>,
}

impl Recorder {
    /// `stamp` is the run's `yyyymmdd-hhmmss`, the default campaign's name.
    /// Opens the database once, so one that cannot be written is reported
    /// before the measuring starts rather than lost after it.
    pub fn begin(path: &Path, plan: &Plan, stamp: &str) -> Result<Recorder, String> {
        db::open(path)?;
        let mut spec = plan.campaign.clone().unwrap_or_else(|| Campaign {
            name: format!("bench-{stamp}"),
            question: default_question(plan),
            label: None,
        });
        if plan.model_profiles.len() != 1 {
            spec.label = None;
        }
        Ok(Recorder {
            path: path.to_path_buf(),
            plan: plan.clone(),
            spec,
            started: iso_date(stamp),
            machine: super::host::machine(),
            software: super::host::software(),
            current: None,
            entries: Vec::new(),
        })
    }

    /// The measured instance's entry of each model profile, read once per run.
    pub fn set_entries(&mut self, entries: Vec<(String, Vec<(String, String)>)>) {
        self.entries = entries;
    }

    /// Hold a new run for one model profile, with every parameter it runs with. Read
    /// NOW, not at commit: a sweep rewrites the model profile between legs.
    pub fn start(
        &mut self,
        model_profile: &model_profiles::ModelProfile,
        cfg: &server_cfg::ServerConfig,
        devices: &[(String, String)],
        started_utc: &str,
    ) {
        let pairs = |m: std::collections::BTreeMap<String, String>| -> Vec<(String, String)> {
            m.into_iter().collect()
        };
        let gpus: Vec<(String, String)> = if devices.is_empty() {
            // No `device` key: llama.cpp uses every GPU it found.
            crate::devices::probed()
                .into_iter()
                .filter(|d| !d.is_cpu())
                .map(|d| (d.id, d.name))
                .collect()
        } else {
            devices.to_vec()
        };
        let entry = self.entries.iter().find(|(n, _)| *n == model_profile.name);
        let mut preset = engine_preset(&model_profile.id, entry.map_or(&[], |(_, k)| k));
        preset.retain(|k, _| !pai_core::profile_ids::is_name_key(k));
        self.current = Some(Pending {
            model_profile: model_profile.name.clone(),
            label: self
                .spec
                .label
                .clone()
                .unwrap_or_else(|| model_profile.name.clone()),
            started_utc: started_utc.to_string(),
            ended_utc: String::new(),
            model: model_row(Path::new(&model_profile.model)),
            params: vec![
                ("preset", pairs(preset)),
                (
                    "server",
                    pairs(server_control::read_section(ConfigFile::Server, "Server")),
                ),
                ("env", runstate::env_vars(cfg)),
                ("bench", plan_params(&self.plan)),
            ],
            gpus,
            samples: Vec::new(),
            log: Arc::new(Mutex::new(String::new())),
            pinned: devices.iter().map(|(id, _)| id.clone()).collect(),
            devices: Vec::new(),
        });
    }

    /// The model profile being measured, if a run is held.
    pub fn current_model_profile(&self) -> Option<&str> {
        self.current.as_ref().map(|p| p.model_profile.as_str())
    }

    pub fn sample(&mut self, s: Sample) {
        if let Some(p) = &mut self.current {
            p.samples.push(s);
            p.ended_utc = super::stamp_human(super::now_secs());
        }
    }

    /// Where the engine's output goes, for a thread that outlives a borrow.
    pub fn log_sink(&self) -> Option<Arc<Mutex<String>>> {
        self.current.as_ref().map(|p| p.log.clone())
    }

    pub fn log(&self, text: &str) {
        if let Some(sink) = self.log_sink() {
            push_line(&sink, text);
        }
    }

    /// The held run's memory per device, read once, after its first measured
    /// prompt: the buffers of the model profile's latest load off llama-server's log
    /// (`buffer_sizes`), and the free memory a fresh device probe reports now,
    /// a real prefill after the load. The live engine calls it; llama-bench
    /// is its own process and its output carries no load lines to read.
    /// `served` is the name the router logs the model under.
    pub fn read_memory(&mut self, served: &str) {
        let Some(p) = &mut self.current else {
            return;
        };
        if !p.devices.is_empty() {
            return;
        }
        let buffers = model_profile_buffers(
            &|since, max| server_control::backend().log_text(since, max),
            served,
        );
        #[cfg(windows)]
        let adapters = Some(crate::hwmon::adapters_free());
        #[cfg(not(windows))]
        let adapters: Option<Vec<crate::devices::AdapterFree>> = None;
        p.devices = device_rows(
            buffers,
            &p.pinned,
            &crate::devices::list(),
            adapters.as_deref(),
        );
    }

    /// Drop the held run: it failed or was cancelled.
    pub fn discard(&mut self) {
        self.current = None;
    }

    /// Write the held run, and whatever it needs (campaign, machine, software,
    /// model, prompt), in one transaction. A run without a single result is
    /// dropped like a failed one: there is nothing in it to compare.
    pub fn commit(&mut self, notes: &str, points: &[Point]) -> Result<(), String> {
        let Some(p) = self.current.take() else {
            return Ok(());
        };
        if p.samples.is_empty() {
            return Ok(());
        }
        let Some(model) = &p.model else {
            return Ok(());
        };
        let mut conn = db::open(&self.path)?;
        let e = |e: rusqlite::Error| format!("{}: {e}", self.path.display());
        let tx = conn.transaction().map_err(e)?;
        let campaign =
            db::campaign_id(&tx, &self.spec.name, &self.spec.question, &self.started).map_err(e)?;
        let machine = db::machine_id(&tx, &self.machine).map_err(e)?;
        let software = db::software_id(&tx, &self.software).map_err(e)?;
        let model = db::model_id(&tx, model).map_err(e)?;
        let prompt = match self.plan.mode {
            Mode::Live => {
                Some(db::prompt_id(&tx, &prompt_name(&self.plan), &self.plan.prompt).map_err(e)?)
            }
            Mode::Synthetic => None,
        };
        let log = p.log.lock().map(|l| l.clone()).unwrap_or_default();
        let run = db::insert_run(
            &tx,
            &db::NewRun {
                campaign,
                label: &p.label,
                started_utc: &p.started_utc,
                ended_utc: &p.ended_utc,
                machine,
                software,
                model,
                tool: match self.plan.mode {
                    Mode::Live => "live",
                    Mode::Synthetic => "llama-bench",
                },
                notes,
                log: &log,
                points: &points_json(points),
            },
        )
        .map_err(e)?;
        for (scope, kv) in &p.params {
            db::add_params(&tx, run, scope, kv).map_err(e)?;
        }
        db::add_gpus(&tx, run, &p.gpus).map_err(e)?;
        db::add_devices(&tx, run, &p.devices).map_err(e)?;
        for s in &p.samples {
            let s = Sample {
                prompt,
                ..s.clone()
            };
            if let (Some(id), Some(n)) = (prompt, s.prompt_tokens) {
                db::prompt_tokens(&tx, id, n).map_err(e)?;
            }
            db::add_sample(&tx, run, &s).map_err(e)?;
        }
        tx.commit().map_err(e)
    }

    /// The campaign this recorder writes into.
    pub fn campaign(&self) -> &str {
        &self.spec.name
    }
}

/// The buffers the model profile's LATEST load allocated, per backend, off
/// llama-server's log. The router logs `spawning server instance with
/// name=<model profile> on port <port>` and hands the child's lines back prefixed
/// `[<port>] `; the load ends at the child's `llama_server: model loaded`, so
/// the reserves a request triggers later are not read. Per device:
///
/// - `model`: every `model buffer` (`load_tensors`: the weights, a separate
///   draft file's included).
/// - `kv`: every `KV buffer` (`llama_kv_cache`, one line per cache: the main
///   one, an iSWA cache's two halves, the MTP draft context's) plus every `RS
///   buffer` (`llama_memory_recurrent`, the recurrent state): all cache state.
/// - `compute`: one `compute buffer` per context, summed over the contexts
///   (`sched_reserve` after each `constructing llama_context`, plus the image
///   encoder's `reserve_compute_meta`). A context's later reserve REPLACES its
///   earlier one: it reports the same scheduler's buffer again.
///
/// `output buffer` (the logits, a few MiB of host memory) is left out.
pub fn buffer_sizes(log: &str, model_profile: &str) -> Vec<db::DeviceMemory> {
    let spawn = format!("spawning server instance with name={model_profile} on port ");
    let mut prefix = String::new();
    let mut done = true;
    let mut ctx = 0usize;
    let mut rows: Vec<db::DeviceMemory> = Vec::new();
    let mut compute: Vec<((usize, String), f64)> = Vec::new();
    for line in log.lines() {
        if let Some((_, port)) = line.split_once(&spawn) {
            prefix = format!("[{}] ", port.trim());
            (done, ctx) = (false, 0);
            rows.clear();
            compute.clear();
            continue;
        }
        let Some(body) = line.strip_prefix(prefix.as_str()).filter(|_| !done) else {
            continue;
        };
        if body.contains("llama_server: model loaded") {
            done = true;
        } else if body.contains("constructing llama_context") {
            ctx += 1;
        }
        let Some((head, tail)) = body.split_once(" buffer size =") else {
            continue;
        };
        let Some(mib) = tail
            .trim()
            .strip_suffix("MiB")
            .and_then(|v| v.trim().parse::<f64>().ok())
        else {
            continue;
        };
        let mut words = head.split_whitespace().rev();
        let (Some(kind), Some(device), Some(func)) = (words.next(), words.next(), words.next())
        else {
            continue;
        };
        match kind {
            "model" => *row(&mut rows, device).model_mib.get_or_insert(0.0) += mib,
            "KV" | "RS" => *row(&mut rows, device).kv_mib.get_or_insert(0.0) += mib,
            "compute" => {
                row(&mut rows, device);
                // The image encoder is a context of its own, never constructed
                // through llama_context.
                let owner = if func == "reserve_compute_meta:" {
                    usize::MAX
                } else {
                    ctx
                };
                let key = (owner, device.to_string());
                match compute.iter_mut().find(|(k, _)| *k == key) {
                    Some(slot) => slot.1 = mib,
                    None => compute.push((key, mib)),
                }
            }
            _ => {}
        }
    }
    for ((_, device), mib) in compute {
        if let Some(r) = rows.iter_mut().find(|r| r.device == device) {
            *r.compute_mib.get_or_insert(0.0) += mib;
        }
    }
    let round = |v: &mut Option<f64>| *v = v.map(|x| (x * 100.0).round() / 100.0);
    for r in &mut rows {
        round(&mut r.model_mib);
        round(&mut r.kv_mib);
        round(&mut r.compute_mib);
    }
    rows
}

/// The most of the instance's log `read_memory` reads, from its end: the
/// model profile's latest load lines are in it.
pub const MEMORY_LOG_MAX: usize = 4 << 20;

/// `buffer_sizes` of the end of the instance's log, read through `read`
/// (`server_control::Backend::log_text`) with no time window and bounded by
/// `MEMORY_LOG_MAX`; none when the log cannot be read.
pub fn model_profile_buffers(
    read: &dyn Fn(Option<std::time::SystemTime>, usize) -> Result<String, String>,
    model_profile: &str,
) -> Vec<db::DeviceMemory> {
    match read(None, MEMORY_LOG_MAX) {
        Ok(log) => buffer_sizes(&log, model_profile),
        Err(_) => Vec::new(),
    }
}

/// The device's row, appended on first sight so the rows keep the log's order.
fn row<'a>(rows: &'a mut Vec<db::DeviceMemory>, device: &str) -> &'a mut db::DeviceMemory {
    let i = match rows.iter().position(|r| r.device == device) {
        Some(i) => i,
        None => {
            rows.push(db::DeviceMemory {
                device: device.to_string(),
                ..Default::default()
            });
            rows.len() - 1
        }
    };
    &mut rows[i]
}

/// `run_device`'s rows: the devices the buffers name, then the model profile's pinned
/// ones no buffer line named, each with the free memory the probe reports for
/// that id (none for a host buffer such as `CPU_Mapped` or `ROCm_Host`, which
/// the probe does not list).
///
/// `adapters` is `Some` on Windows, where the probe cannot answer for ROCm: the
/// free memory HIP gives a fresh process does not show what the server holds.
/// A ROCm row keeps no free memory there, and
/// each adapter of a ROCm device's name gets a row of its own, `pci-14:00.0`,
/// with what the system's counters read. By address and not by id because
/// nothing here ties a ROCm id to an adapter when two cards share one name.
pub fn device_rows(
    mut rows: Vec<db::DeviceMemory>,
    pinned: &[String],
    probe: &[crate::devices::DeviceOption],
    adapters: Option<&[crate::devices::AdapterFree]>,
) -> Vec<db::DeviceMemory> {
    for id in pinned {
        if !rows.iter().any(|r| &r.device == id) {
            rows.push(db::DeviceMemory {
                device: id.clone(),
                ..Default::default()
            });
        }
    }
    for r in &mut rows {
        r.free_mib = probe
            .iter()
            .find(|d| d.id == r.device && d.total_mib > 0)
            .map(|d| d.free_mib as i64);
    }
    if let Some(adapters) = adapters {
        let mut names = Vec::new();
        for r in rows
            .iter_mut()
            .filter(|r| r.free_mib.is_some() && r.device.starts_with("ROCm"))
        {
            r.free_mib = None;
            names.extend(
                probe
                    .iter()
                    .filter(|d| d.id == r.device)
                    .map(|d| d.name.as_str()),
            );
        }
        rows.extend(
            adapters
                .iter()
                .filter(|a| names.contains(&a.name.as_str()))
                .map(|a| db::DeviceMemory {
                    device: format!("pci-{}", a.pci),
                    free_mib: Some(a.free_mib),
                    ..Default::default()
                }),
        );
    }
    rows
}

/// The tab's means of one run, as stored in `run.points`; the model profile is the
/// run itself, so it is not repeated.
pub fn points_json(points: &[Point]) -> String {
    serde_json::Value::Array(
        points
            .iter()
            .map(|p| {
                serde_json::json!({
                    "test": p.test, "mean": p.mean, "sd": p.sd, "n": p.n, "note": p.note,
                })
            })
            .collect(),
    )
    .to_string()
}

/// `run.points` back into points, under the run's label as their model profile.
pub fn points_from_json(label: &str, json: &str) -> Vec<Point> {
    let Ok(serde_json::Value::Array(a)) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    a.iter()
        .map(|v| Point {
            model_profile: label.to_string(),
            test: v["test"].as_str().unwrap_or_default().to_string(),
            mean: v["mean"].as_f64().unwrap_or(0.0),
            sd: v["sd"].as_f64().unwrap_or(0.0),
            n: v["n"].as_i64().unwrap_or(0) as i32,
            note: v["note"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

pub fn push_line(sink: &Mutex<String>, text: &str) {
    if let Ok(mut l) = sink.lock() {
        l.push_str(text);
        l.push('\n');
    }
}

fn default_question(plan: &Plan) -> String {
    format!(
        "{} benchmark of {}",
        match plan.mode {
            Mode::Live => "Live",
            Mode::Synthetic => "Synthetic",
        },
        plan.model_profiles.join(", ")
    )
}

/// `20261016-181500` into `2026-10-16`.
pub fn iso_date(stamp: &str) -> String {
    let d = stamp.get(..8).unwrap_or(stamp);
    if d.len() == 8 && d.chars().all(|c| c.is_ascii_digit()) {
        format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])
    } else {
        stamp.to_string()
    }
}

/// The prompt's name: its file's stem, or `inline` for `--prompt`.
fn prompt_name(plan: &Plan) -> String {
    plan.prompt_file
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "inline".into())
}

/// The plan's half that the mode reads, as `bench` parameters.
pub fn plan_params(plan: &Plan) -> Vec<(String, String)> {
    let list = |v: &[i32]| super::render_int_list(v);
    let mut out = vec![
        ("mode".to_string(), plan.mode.as_str().to_string()),
        ("reps".to_string(), plan.reps.to_string()),
    ];
    match &plan.spec {
        None => out.push(("spec".into(), "custom".into())),
        // Overridden from the tab: not the spec's method, so custom, with
        // what it started from and what it changed.
        Some(t) if !t.derived.is_empty() => {
            out.push(("spec".into(), "custom".into()));
            out.push((
                "spec-derived-from".into(),
                format!("{}-{}", t.name, t.version),
            ));
            out.push(("spec-derived-sha256".into(), t.sha256.clone()));
            out.push(("spec-derived-fields".into(), t.derived.join(",")));
            out.push(("spec-pass".into(), t.pass.clone()));
        }
        Some(t) => {
            out.push(("spec".into(), t.name.clone()));
            out.push(("spec-version".into(), t.version.clone()));
            out.push(("spec-sha256".into(), t.sha256.clone()));
            out.push(("spec-pass".into(), t.pass.clone()));
        }
    }
    match plan.mode {
        Mode::Live => {
            out.push((
                "temp".into(),
                plan.temp
                    .map(|t| t.to_string())
                    .unwrap_or_else(|| "preset".into()),
            ));
            out.push((
                "max-tokens".into(),
                if plan.max_tokens > 0 {
                    plan.max_tokens.to_string()
                } else {
                    "none".into()
                },
            ));
            if super::prompt_has_image(&plan.prompt) {
                out.push(("image-size".into(), super::image_size_str(plan.image_size)));
                // An image of the user's in place of the prompt's: no pin
                // covers it, so its name and digest identify it.
                if let Some(img) = &plan.image {
                    out.push((
                        "image".into(),
                        img.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    ));
                    if let Ok(bytes) = std::fs::read(img) {
                        out.push(("image-sha256".into(), crate::sha256::hex(&bytes)));
                    }
                }
            }
            out.push(("concurrency".into(), plan.concurrency.as_str().into()));
            if plan.warm_prefix {
                out.push(("warm".into(), "prefix".into()));
            }
            out.push(("prompt".into(), prompt_name(plan)));
        }
        Mode::Synthetic => {
            out.push(("prompt-lens".into(), list(&plan.prompt_lens)));
            out.push(("depths".into(), list(&plan.depths)));
            out.push(("n-gen".into(), plan.n_gen.to_string()));
        }
    }
    out
}

/// The bytes of the model at `path`, every shard of a split one; `None` when
/// there is no such file or one of them cannot be read by this user, so a size
/// is never a part of the model's.
pub(super) fn size_bytes(path: &Path) -> Option<u64> {
    shard_set(path).iter().try_fold(0, |sum, shard| {
        // The kind first: opening a FIFO waits for a writer.
        let meta = std::fs::metadata(shard).ok().filter(|m| m.is_file())?;
        std::fs::File::open(shard).ok()?;
        Some(sum + meta.len())
    })
}

/// `27B` into 27.0; `35B-A3B` into 35.0. `None` for anything else.
pub fn params_b(size_label: &str) -> Option<f64> {
    let head = size_label.split('-').next()?.trim();
    let (num, mult) = match head.chars().last()? {
        'B' | 'b' => (&head[..head.len() - 1], 1.0),
        'M' | 'm' => (&head[..head.len() - 1], 1e-3),
        'T' | 't' => (&head[..head.len() - 1], 1e3),
        _ => return None,
    };
    let num = num.rsplit('x').next()?;
    num.parse::<f64>().ok().map(|v| v * mult)
}

pub fn model_row(path: &Path) -> Option<db::Model> {
    let size_bytes = size_bytes(path)?;
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = file.trim_end_matches(".gguf");
    let name = match stem.find("-00001-of-") {
        Some(i) => &stem[..i],
        None => stem,
    }
    .to_string();
    let info = gguf::read_model_info(path);
    let opt = |s: &str| (!s.is_empty()).then(|| s.to_string());
    Some(db::Model {
        file,
        size_bytes: size_bytes as i64,
        name,
        arch: info.as_ref().and_then(|i| opt(&i.arch)),
        quant: info.as_ref().and_then(|i| opt(&i.quant)),
        params_b: info.as_ref().and_then(|i| params_b(&i.size_label)),
        layers: info.as_ref().map(|i| i.n_layer as i64).filter(|&n| n > 0),
        experts: info.as_ref().filter(|i| i.is_moe).map(|i| {
            let mut s = format!("{} per layer, {} used", i.expert_count, i.expert_used);
            if i.expert_shared_count > 0 {
                s.push_str(&format!(", plus {} shared", i.expert_shared_count));
            }
            s
        }),
        mtp: info.as_ref().is_some_and(|i| i.nextn_predict_layers > 0),
    })
}

/// One llama-bench jsonl row into one sample per repetition (`samples_ts`),
/// or one sample at the mean when the row carries no per-repetition rates.
/// The verbatim row rides on the first: everything llama-bench measured that
/// the columns drop (flash_attn, n_batch, backends, gpu_info) stays readable.
pub fn bench_samples(line: &str) -> Vec<Sample> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) else {
        return Vec::new();
    };
    let int = |k: &str| v.get(k).and_then(serde_json::Value::as_i64).unwrap_or(0);
    let Some(avg) = v.get("avg_ts").and_then(serde_json::Value::as_f64) else {
        return Vec::new();
    };
    let (n_prompt, n_gen) = (int("n_prompt"), int("n_gen"));
    let test = super::bench_test_label(n_prompt, n_gen, int("n_depth"));
    let rates: Vec<f64> = v
        .get("samples_ts")
        .and_then(serde_json::Value::as_array)
        .map(|a| a.iter().filter_map(serde_json::Value::as_f64).collect())
        .filter(|r: &Vec<f64>| !r.is_empty())
        .unwrap_or_else(|| vec![avg]);
    rates
        .iter()
        .enumerate()
        .map(|(i, &tps)| Sample {
            rep: i as i64 + 1,
            test: Some(test.clone()),
            prompt_tokens: (n_prompt > 0).then_some(n_prompt),
            gen_tokens: (n_gen > 0).then_some(n_gen),
            prefill_tps: (n_prompt > 0).then_some(tps),
            decode_tps: (n_prompt == 0).then_some(tps),
            detail: (i == 0).then(|| v.to_string()),
            ..Default::default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_labels_read_as_billions() {
        assert_eq!(params_b("27B"), Some(27.0));
        assert_eq!(params_b("35B-A3B"), Some(35.0));
        assert_eq!(params_b("8x7B"), Some(7.0));
        assert_eq!(params_b("600M"), Some(0.6));
        assert_eq!(params_b(""), None);
        assert_eq!(params_b("big"), None);
    }

    #[test]
    fn stamps_become_dates() {
        assert_eq!(iso_date("20261016-181500"), "2026-10-16");
        assert_eq!(iso_date("renamed"), "renamed");
    }

    #[test]
    fn a_bench_row_gives_one_sample_per_repetition() {
        let row = r#"{"n_prompt":2048,"n_gen":0,"n_depth":8192,"avg_ts":1000.0,"samples_ts":[990.0,1010.0],"flash_attn":true}"#;
        let s = bench_samples(row);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].test.as_deref(), Some("pp2048 @ d8192"));
        assert_eq!((s[0].rep, s[1].rep), (1, 2));
        assert_eq!(s[1].prefill_tps, Some(1010.0));
        assert_eq!(s[1].decode_tps, None);
        assert!(s[0].detail.as_deref().unwrap().contains("flash_attn"));
        assert!(s[1].detail.is_none());

        let tg = r#"{"n_prompt":0,"n_gen":128,"n_depth":0,"avg_ts":35.5}"#;
        let s = bench_samples(tg);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].decode_tps, Some(35.5));
        assert_eq!(s[0].gen_tokens, Some(128));
        assert!(bench_samples("not json").is_empty());
        assert!(bench_samples(r#"{"build_number":11669}"#).is_empty());
    }

    /// Real lines (llama.cpp v0.7.0, Qwen3.8-27B with MTP heads and an mmproj),
    /// trimmed: an earlier load of the same model profile, another model's child, the
    /// draft context's re-reserve and a request's reserve after the load.
    const LOAD_LOG: &str = "\
0.00.200.000 I srv          load: spawning server instance with name=Qwen3.8-27B on port 40001
[40001] 0.00.615.092 I load_tensors:        ROCm0 model buffer size = 99999.00 MiB
0.02.549.361 I srv          load: spawning server instance with name=Qwen3.8-Flash-Next on port 57115
0.02.549.361 I srv          load: spawning server instance with name=Qwen3.8-27B on port 52043
[57115] 0.00.555.535 I load_tensors:          CPU model buffer size = 10047.07 MiB
[52043] 0.00.615.092 I load_tensors:        CUDA0 model buffer size =  5995.64 MiB
[52043] 0.00.615.093 I load_tensors:    CUDA_Host model buffer size =  1288.28 MiB
[52043] 0.00.615.093 I load_tensors:        ROCm0 model buffer size = 20428.15 MiB
[52043] 0.07.459.188 I llama_context: constructing llama_context
[52043] 0.07.460.048 I llama_context:  ROCm_Host  output buffer size =     3.79 MiB
[52043] 0.07.461.022 I llama_kv_cache:      CUDA0 KV buffer size =  2688.00 MiB
[52043] 0.07.467.479 I llama_kv_cache:      ROCm0 KV buffer size =  8064.00 MiB
[52043] 0.07.484.154 I llama_kv_cache: size = 10752.00 MiB (172032 cells,  16 layers,  1/1 seqs), K (f16): 5376.00 MiB, V (f16): 5376.00 MiB
[52043] 0.07.484.845 I llama_memory_recurrent:      CUDA0 RS buffer size =   149.62 MiB
[52043] 0.07.485.744 I llama_memory_recurrent:      ROCm0 RS buffer size =   448.88 MiB
[52043] 0.07.485.756 I sched_reserve: reserving ...
[52043] 0.07.560.383 I sched_reserve:      CUDA0 compute buffer size =   620.05 MiB
[52043] 0.07.560.386 I sched_reserve:      ROCm0 compute buffer size =   620.03 MiB
[52043] 0.07.560.386 I sched_reserve:  CUDA_Host compute buffer size =   376.05 MiB
[52043] 0.07.747.736 I llama_context: constructing llama_context
[52043] 0.07.749.658 I llama_kv_cache:      ROCm0 KV buffer size =   672.00 MiB
[52043] 0.07.811.618 I sched_reserve:      CUDA0 compute buffer size =    20.00 MiB
[52043] 0.07.811.621 I sched_reserve:      ROCm0 compute buffer size =   472.03 MiB
[52043] 0.07.811.622 I sched_reserve:  CUDA_Host compute buffer size =   356.04 MiB
[52043] 0.08.211.732 I reserve_compute_meta:      ROCm0 compute buffer size =   248.10 MiB
[52043] 0.08.211.734 I reserve_compute_meta:        CPU compute buffer size =    24.93 MiB
[52043] 0.08.214.904 I sched_reserve: reserving ...
[52043] 0.08.291.800 I sched_reserve:      CUDA0 compute buffer size =    20.00 MiB
[52043] 0.08.291.804 I sched_reserve:      ROCm0 compute buffer size =   472.03 MiB
[52043] 0.08.291.805 I sched_reserve:  CUDA_Host compute buffer size =   356.04 MiB
[52043] 0.08.301.600 I srv  llama_server: model loaded
[52043] 0.14.447.694 I sched_reserve:      ROCm0 compute buffer size =  9999.00 MiB
";

    #[test]
    fn buffer_sizes_sum_the_latest_load_per_device() {
        let rows = buffer_sizes(LOAD_LOG, "Qwen3.8-27B");
        let got: Vec<_> = rows
            .iter()
            .map(|r| (r.device.as_str(), r.model_mib, r.kv_mib, r.compute_mib))
            .collect();
        assert_eq!(
            got,
            vec![
                ("CUDA0", Some(5995.64), Some(2837.62), Some(640.05)),
                ("CUDA_Host", Some(1288.28), None, Some(732.09)),
                ("ROCm0", Some(20428.15), Some(9184.88), Some(1340.16)),
                ("CPU", None, None, Some(24.93)),
            ]
        );
        assert!(rows.iter().all(|r| r.free_mib.is_none()));
        assert!(buffer_sizes(LOAD_LOG, "Qwen3.8").is_empty());
        assert!(buffer_sizes("", "Qwen3.8-27B").is_empty());
    }

    // ── The instance's log, through the backend ─────────────────────────
    // Under the manager the instance writes the unit's journal (Linux) or
    // the service's file (Windows), never the per-user `paths::server_log()`:
    // the memory is read through `Backend::log_text`, here a fake reader.

    type Asked = std::sync::Mutex<Vec<(Option<std::time::SystemTime>, usize)>>;

    /// No time window: the model profile's model may have been loaded before its
    /// run started (already loaded when a live run without a restart begins,
    /// or by an earlier step), and `buffer_sizes` keeps only its latest load
    /// anyway. The bound is `MEMORY_LOG_MAX`; the buffers are those of the
    /// log read.
    #[test]
    fn model_profile_buffers_read_the_end_of_the_instances_log_without_a_window() {
        let asked = Asked::default();
        let read = |since, max| {
            asked.lock().unwrap().push((since, max));
            Ok(LOAD_LOG.to_string())
        };
        let rows = model_profile_buffers(&read, "Qwen3.8-27B");
        assert_eq!(rows, buffer_sizes(LOAD_LOG, "Qwen3.8-27B"));
        assert!(!rows.is_empty());
        assert_eq!(*asked.lock().unwrap(), [(None, MEMORY_LOG_MAX)]);
    }

    /// A log that cannot be read (the journal refused, the file unreadable)
    /// leaves the memory empty: recording never fails a benchmark.
    #[test]
    fn a_log_that_cannot_be_read_gives_no_buffers() {
        let read = |_, _| Err(crate::strings::t("log-journal-denied"));
        assert!(model_profile_buffers(&read, "Qwen3.8-27B").is_empty());
    }

    #[test]
    fn device_rows_add_pinned_ids_and_the_probe_free_memory() {
        let dev = |id: &str, total: u64, free: u64| crate::devices::DeviceOption {
            id: id.into(),
            label: String::new(),
            name: String::new(),
            total_mib: total,
            free_mib: free,
        };
        let buffers = buffer_sizes(LOAD_LOG, "Qwen3.8-27B");
        let probe = [
            dev("CUDA0", 11876, 1200),
            dev("ROCm0", 32624, 900),
            dev("CPU", 60857, 30000),
        ];
        let rows = device_rows(buffers, &["ROCm0".into(), "Vulkan2".into()], &probe, None);
        let free: Vec<(&str, Option<i64>)> = rows
            .iter()
            .map(|r| (r.device.as_str(), r.free_mib))
            .collect();
        assert_eq!(
            free,
            vec![
                ("CUDA0", Some(1200)),
                ("CUDA_Host", None),
                ("ROCm0", Some(900)),
                ("CPU", Some(30000)),
                ("Vulkan2", None),
            ]
        );
    }

    #[test]
    fn on_windows_rocm_free_memory_comes_from_the_adapters() {
        let dev = |id: &str, name: &str, free: u64| crate::devices::DeviceOption {
            id: id.into(),
            label: String::new(),
            name: name.into(),
            total_mib: 32624,
            free_mib: free,
        };
        let adapter = |pci: &str, name: &str, free: i64| crate::devices::AdapterFree {
            pci: pci.into(),
            name: name.into(),
            free_mib: free,
        };
        const CARD: &str = "AMD Radeon AI PRO R9700";
        let probe = [
            dev("ROCm0", "AMD Radeon(TM) Graphics", 44507),
            dev("ROCm1", CARD, 32462),
            dev("ROCm2", CARD, 32462),
            dev("CUDA0", "NVIDIA", 1200),
        ];
        let adapters = [
            adapter("03:00.0", CARD, 2912),
            adapter("14:00.0", CARD, 1320),
            adapter("7d:00.0", "AMD Radeon(TM) Graphics", 40000),
        ];
        let rows = device_rows(
            Vec::new(),
            &["ROCm2".into(), "ROCm1".into(), "CUDA0".into()],
            &probe,
            Some(&adapters),
        );
        let free: Vec<(&str, Option<i64>)> = rows
            .iter()
            .map(|r| (r.device.as_str(), r.free_mib))
            .collect();
        // Both cards once, the unused iGPU not at all, CUDA as the probe has it.
        assert_eq!(
            free,
            vec![
                ("ROCm2", None),
                ("ROCm1", None),
                ("CUDA0", Some(1200)),
                ("pci-03:00.0", Some(2912)),
                ("pci-14:00.0", Some(1320)),
            ]
        );
    }

    #[test]
    fn plan_params_follow_the_mode() {
        let live = Plan {
            prompt_file: Some(PathBuf::from("bench-prompt-43k.txt")),
            ..Plan::default()
        };
        let p = plan_params(&live);
        assert!(p.contains(&("prompt".into(), "bench-prompt-43k".into())));
        assert!(p.contains(&("temp".into(), "0".into())));
        assert!(p.contains(&("spec".into(), "custom".into())));
        let tagged = Plan {
            spec: Some(super::super::spec::Tag {
                name: "standard".into(),
                version: "1".into(),
                sha256: "abc".into(),
                pass: "engine".into(),
                derived: Vec::new(),
            }),
            ..live.clone()
        };
        let p = plan_params(&tagged);
        assert!(p.contains(&("spec".into(), "standard".into())));
        assert!(p.contains(&("spec-version".into(), "1".into())));
        assert!(p.contains(&("spec-pass".into(), "engine".into())));
        assert!(!p.iter().any(|(k, _)| k == "depths"));
        let mut derived = tagged.clone();
        derived.spec.as_mut().unwrap().derived = vec!["reps".into()];
        let p = plan_params(&derived);
        assert!(p.contains(&("spec".into(), "custom".into())));
        assert!(p.contains(&("spec-derived-from".into(), "standard-1".into())));
        assert!(p.contains(&("spec-derived-fields".into(), "reps".into())));
        assert!(!p.iter().any(|(k, _)| k == "spec-version"));
        let syn = Plan {
            mode: Mode::Synthetic,
            ..Plan::default()
        };
        assert!(plan_params(&syn).iter().any(|(k, _)| k == "depths"));
    }

    // ── V4c: a run is recorded under the model profile's NAME ──────────────
    // The profile below has id `0a1b2c3d` and display-name `Fast`.

    /// A `Recorder` over a temp database (never bench.db) and a fake backend
    /// whose models.ini holds the profile, started for it.
    fn v4c_started() -> Recorder {
        use crate::server_control::fake::{self, FakeClient};
        use pai_core::client::InstanceState;
        let dir = tempfile::tempdir().expect("tempdir");
        let plan = Plan {
            campaign: Some(Campaign {
                name: "v4c".into(),
                question: "v4c".into(),
                label: None,
            }),
            ..Plan::default()
        };
        let mut rec = Recorder::begin(&dir.path().join("bench.db"), &plan, "20260901-180000")
            .expect("a temp database opens");
        let log = fake::log();
        // A model file that can be read: one that cannot is not recorded.
        let model = dir.path().join("Fast.gguf");
        std::fs::write(&model, b"abc").expect("model");
        let c = FakeClient::new(&log, InstanceState::Inactive).with_file(
            "models.ini",
            &format!(
                "[0a1b2c3d]\nmodel = {}\ndisplay-name = Fast\n",
                model.display()
            ),
        );
        let profile = model_profiles::ModelProfile {
            id: "0a1b2c3d".into(),
            name: "Fast".into(),
            model: model.display().to_string(),
            ..model_profiles::ModelProfile::default()
        };
        fake::scoped(fake::backend(c), || {
            rec.start(
                &profile,
                &server_cfg::ServerConfig::default(),
                &[("GPU0".to_string(), "Test GPU".to_string())],
                "2026-09-01 18:00:00",
            )
        });
        rec
    }

    /// V4c 1 (red): the run's model profile is the profile's name.
    #[test]
    fn v4c_1_a_run_is_recorded_under_the_profiles_name() {
        let rec = v4c_started();
        assert_eq!(rec.current_model_profile(), Some("Fast"));
    }

    /// V4c 2 (red): with no campaign label the run's label is the name.
    #[test]
    fn v4c_2_a_run_label_defaults_to_the_profiles_name() {
        let rec = v4c_started();
        assert_eq!(rec.current.as_ref().map(|p| p.label.as_str()), Some("Fast"));
    }

    /// V4c 3 (red): the stored profile parameters, read by section id, hold no
    /// name key.
    #[test]
    fn v4c_3_the_stored_profile_params_hold_no_name_key() {
        let rec = v4c_started();
        let preset = rec
            .current
            .as_ref()
            .and_then(|p| p.params.iter().find(|(k, _)| *k == "preset"))
            .map(|(_, v)| v.clone())
            .expect("the preset params are stored");
        assert!(
            preset
                .iter()
                .all(|(k, _)| !pai_core::profile_ids::is_name_key(k)),
            "{preset:?}"
        );
    }

    // ── A model file that cannot be read is not recorded ─────────────────
    // bench.db is public and keys a model by (file, size_bytes): a size of 0,
    // or of the shards that happen to be there, is a row that lies for good.

    const FIRST: &str = "Split-00001-of-00002.gguf";
    const SECOND: &str = "Split-00002-of-00002.gguf";

    /// Record one finished run of a profile whose `model` is `FIRST`, the
    /// folder holding `files`: the number of runs in the database and the
    /// `size_bytes` of every model row.
    fn recorded_with(files: &[(&str, &[u8])]) -> (i64, Vec<i64>) {
        use crate::server_control::fake::{self, FakeClient};
        use pai_core::client::InstanceState;
        let dir = tempfile::tempdir().expect("tempdir");
        for (name, bytes) in files {
            std::fs::write(dir.path().join(name), bytes).expect("model file");
        }
        let path = dir.path().join("bench.db");
        let mut rec = Recorder::begin(&path, &Plan::default(), "20260901-180000")
            .expect("a temp database opens");
        let log = fake::log();
        let c = FakeClient::new(&log, InstanceState::Inactive);
        let profile = model_profiles::ModelProfile {
            id: "0a1b2c3d".into(),
            name: "Split".into(),
            model: dir.path().join(FIRST).display().to_string(),
            ..model_profiles::ModelProfile::default()
        };
        fake::scoped(fake::backend(c), || {
            rec.start(
                &profile,
                &server_cfg::ServerConfig::default(),
                &[("GPU0".to_string(), "Test GPU".to_string())],
                "2026-09-01 18:00:00",
            );
            rec.sample(Sample {
                rep: 1,
                decode_tps: Some(1.0),
                ..Sample::default()
            });
        });
        // What `commit` answers is the coder's choice; the database is the pin.
        let _ = rec.commit("", &[]);
        let conn = db::open(&path).expect("bench.db");
        let runs = conn
            .query_row("SELECT count(*) FROM run", [], |r| r.get(0))
            .expect("runs");
        let sizes = conn
            .prepare("SELECT size_bytes FROM model")
            .expect("query")
            .query_map([], |r| r.get(0))
            .expect("rows")
            .map(|r| r.expect("size"))
            .collect();
        (runs, sizes)
    }

    #[test]
    fn a_model_file_that_cannot_be_read_records_nothing() {
        assert_eq!(recorded_with(&[]), (0, Vec::new()));
    }

    #[test]
    fn a_missing_later_shard_is_not_a_smaller_size() {
        assert_eq!(recorded_with(&[(FIRST, b"abc")]), (0, Vec::new()));
    }

    /// Guard: with every shard there, the row holds their sum.
    #[test]
    fn a_readable_split_model_records_the_sum_of_its_shards() {
        assert_eq!(
            recorded_with(&[(FIRST, b"abc"), (SECOND, b"defgh")]),
            (1, vec![8])
        );
    }
}
