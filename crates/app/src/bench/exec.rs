//! Running a benchmark: the impure half of the Benchmark tab (the planning and
//! aggregation live in `bench.rs`). One worker thread per run, reporting through
//! a callback; the GUI wraps that callback in `invoke_from_event_loop`.
//!
//! ## The two preflights are OPPOSITE, and neither is cosmetic
//!
//! The live mode needs llama-server UP: it measures that process. The synthetic
//! mode needs it DOWN, because llama-server holds the whole model resident and
//! benching alongside it does not fail cleanly: the second copy spills into
//! shared memory over PCIe and the numbers read as a backend regression rather
//! than as a mistake, which is why this is a hard stop and not a warning.
//!
//! ## A model profile is written when it is done, and only then
//!
//! Everything a run produces goes into bench.db (`db` module header): each
//! model profile's run is committed, points, samples, parameters and the engine's log
//! together, when the engine moves past it, so a run that dies at its third
//! model profile keeps the first two. A model profile that fails or is cancelled is dropped
//! (the database holds measurements, not attempts); its error message carries
//! the tail of the engine's output instead. The markdown report is rendered at
//! the end of a successful run and stored with its campaign.
//!
//! ## Why the live mode warms up, and why it groups by model profile
//!
//! llama-server's router loads a model on demand, so the FIRST request for a
//! model profile pays a model load of tens of seconds; measuring that would put a disk
//! read in a tokens-per-second column. A throwaway request with a two-word
//! prompt loads it without prefilling anything worth timing. And the reps of one
//! model profile run together rather than interleaved, because switching model profile is
//! another model load: the cost of interleaving is minutes per switch, the cost
//! of grouping is that a thermal drift is charged to the last model profile, which the
//! report says out loud.

use crate::strings;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use super::db::Sample;
use super::record::Recorder;
use super::{Mode, Plan, Point, RunMeta};
use crate::{http, model_profiles, paths, proc, runstate, server_cfg};
use pai_core::{assign, instance_profiles};

/// Deadline of one live request: connect, write and every read share it. The
/// base `live_timeout` extends for the output cap. Generous for the same reason
/// the snapshot transfer's is: a cold prefill of a long prompt on a big model
/// runs into minutes, and the cost of guessing low is a completed measurement
/// reported as a timeout.
const LIVE_TIMEOUT: Duration = Duration::from_secs(900);

/// The silence the warm-up may keep before the engine counts as hung. The warm-up
/// is a tiny request whose wait is the model's load: a cold load of a large model
/// can be silent for minutes, so this bound is long.
const WARMUP_IDLE: Duration = Duration::from_secs(600);

/// How often the synthetic runner looks up from the output pipe to notice a
/// cancel. Short enough to feel immediate, long enough not to spin.
const CANCEL_POLL: Duration = Duration::from_millis(200);

/// What the runner reports back, on the worker thread.
pub enum Event {
    /// One line of human-readable progress for the status area.
    Progress(String),
    /// The whole current result set. The UI replaces its table with it rather
    /// than patching rows: a live point is revised as its repetitions land.
    Points(Vec<Point>),
    /// The run ended: its bench.db campaign, or why it did not.
    Done(Result<String, String>),
}

/// A running benchmark. Dropping it does NOT stop the run (the worker owns its
/// own state); `cancel()` does, at the next repetition or test boundary.
pub struct Handle {
    cancel: Arc<AtomicBool>,
}

impl Handle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

/// Start a run on its own thread. `emit` is called from that thread.
pub fn spawn(plan: Plan, emit: impl Fn(Event) + Send + 'static) -> Handle {
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || {
        let result = run(&plan, &flag, &emit);
        emit(Event::Done(result));
    });
    Handle { cancel }
}

/// One plan of a run made of several (a spec's prompt x pass x scenario, or
/// `concurrency all`), with the model profile keys it needs written for its length.
pub struct Step {
    /// Prefixed to every result row of the step, so the table tells them apart.
    pub label: String,
    /// Written to every model profile of the plan before the step, put back after it.
    pub overrides: Vec<(String, String)>,
    pub plan: Plan,
}

/// Run `steps` one after another on their own thread, all into one campaign
/// (each plan names it). A step with overrides restarts llama-server before it
/// (the router reads models.ini only at start), and so does the first step
/// after one; the server is left as it was found. `Done` carries the campaign,
/// or every step's error joined.
pub fn spawn_steps(
    steps: Vec<Step>,
    campaign: String,
    emit: impl Fn(Event) + Send + 'static,
) -> Handle {
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || {
        let result = run_steps(steps, &campaign, &flag, &emit);
        emit(Event::Done(result));
    });
    Handle { cancel }
}

fn run_steps(
    steps: Vec<Step>,
    campaign: &str,
    cancel: &Arc<AtomicBool>,
    emit: &impl Fn(Event),
) -> Result<String, String> {
    let ep = crate::server_control::reach()?;
    let was_running = crate::server_control::backend().is_running();
    // models.ini differs from what the running router read.
    let mut dirty = false;
    let mut shown: Vec<Point> = Vec::new();
    let mut problems = Vec::new();
    let total = steps.len();
    for (i, step) in steps.into_iter().enumerate() {
        if cancelled(cancel) {
            problems.push("Cancelled.".to_string());
            break;
        }
        emit(Event::Progress(strings::fill(
            "step-progress",
            &[&(i + 1), &total, &step.label],
        )));
        let mut held = Vec::new();
        for model_profile in &step.plan.model_profiles {
            match super::spec::apply_overrides(model_profile, &step.overrides) {
                Ok(r) => held.push((model_profile.clone(), r)),
                Err(e) => problems.push(e),
            }
        }
        if !step.overrides.is_empty() {
            dirty = true;
        }
        let ran = if !problems.is_empty() {
            Err(strings::t("override-not-written"))
        } else if dirty {
            super::sweep::prepare_server(Mode::Live, &ep).map(|()| dirty = false)
        } else {
            Ok(())
        }
        .and_then(|()| {
            let base = shown.clone();
            let last = std::cell::RefCell::new(Vec::new());
            let label = step.label.clone();
            let relabel = |points: Vec<Point>| -> Vec<Point> {
                points
                    .into_iter()
                    .map(|p| Point {
                        test: format!("{label} · {}", p.test),
                        ..p
                    })
                    .collect()
            };
            let r = run(&step.plan, cancel, &|ev| match ev {
                Event::Points(p) => {
                    let p = relabel(p);
                    *last.borrow_mut() = p.clone();
                    emit(Event::Points(base.iter().cloned().chain(p).collect()));
                }
                other => emit(other),
            });
            shown.extend(last.into_inner());
            r.map(|_| ())
        });
        if let Err(e) = ran {
            problems.push(format!("{}: {e}", step.label));
        }
        for (model_profile, restore) in held {
            if let Err(e) = super::spec::restore_overrides(&model_profile, restore) {
                // A key not put back is a model profile left measuring something
                // else: stop rather than run the next step on top of it.
                problems.push(e);
                return Err(problems.join("; "));
            }
        }
        if !step.overrides.is_empty() {
            dirty = true;
        }
        if problems.iter().any(|p| p.ends_with("Cancelled.")) {
            break;
        }
    }
    if dirty {
        if let Err(e) = super::sweep::restore_server(was_running) {
            problems.push(e);
        }
    }
    if problems.is_empty() {
        Ok(campaign.to_string())
    } else {
        Err(problems.join("; "))
    }
}

/// Everything one run owns, plus the accumulating results.
struct Run {
    plan: Plan,
    meta: RunMeta,
    points: Vec<Point>,
    /// The flash-attention setting each model profile RESOLVED to, read back off
    /// llama-bench's rows. A model profile that pins nothing runs at `auto`, which
    /// resolves per backend, so two legs of a comparison can silently land on
    /// different kernels; `flash_attn_mismatch` turns that into a warning at the
    /// top of the report.
    flash_attn: std::collections::BTreeMap<String, String>,
    /// bench.db: where every finished model profile goes. An `Option` only so a
    /// failed model profile can be dropped through the same path.
    rec: Option<Recorder>,
    /// What each model profile's device ids resolved to, for its db run.
    resolved: Vec<(String, Vec<(String, String)>)>,
}

impl Run {
    /// Record (or revise) one point: into memory and out to the UI.
    fn put(&mut self, point: Point, emit: &impl Fn(Event)) {
        match self
            .points
            .iter_mut()
            .find(|p| p.model_profile == point.model_profile && p.test == point.test)
        {
            Some(slot) => *slot = point,
            None => self.points.push(point),
        }
        emit(Event::Points(self.points.clone()));
    }

    fn note(&self, text: &str) {
        if let Some(rec) = &self.rec {
            rec.log(text);
        }
    }

    /// Hold the db run for the model profile about to be measured, committing the one
    /// before it: the engine only moves on after a model profile is done.
    fn begin_model_profile(
        &mut self,
        model_profile: &model_profiles::ModelProfile,
        cfg: &server_cfg::ServerConfig,
    ) {
        self.commit_model_profile();
        let devices = self
            .resolved
            .iter()
            .find(|(name, _)| *name == model_profile.name)
            .map(|(_, d)| d.clone())
            .unwrap_or_default();
        let started = super::stamp_human(super::now_secs());
        if let Some(rec) = &mut self.rec {
            rec.start(model_profile, cfg, &devices, &started);
        }
    }

    fn commit_model_profile(&mut self) {
        let Some(model_profile) = self
            .rec
            .as_ref()
            .and_then(|r| r.current_model_profile().map(str::to_string))
        else {
            return;
        };
        let notes = self.db_notes(&model_profile);
        let points: Vec<Point> = self
            .points
            .iter()
            .filter(|p| p.model_profile == model_profile)
            .cloned()
            .collect();
        if let Some(Err(e)) = self.rec.as_mut().map(|r| r.commit(&notes, &points)) {
            self.meta
                .warnings
                .push(format!("bench.db: {e}; this run is not in the database."));
        }
    }

    fn sample(&mut self, s: Sample) {
        if let Some(rec) = &mut self.rec {
            rec.sample(s);
        }
    }

    /// A db run's notes: the run's warnings, the machine state the report's
    /// Environment table carries, and what flash-attention resolved to.
    fn db_notes(&self, model_profile: &str) -> String {
        let mut lines: Vec<String> = self.meta.warnings.clone();
        for (label, value) in &self.meta.env {
            if !label.starts_with("devices (") {
                lines.push(format!("{label}: {value}"));
            }
        }
        if let Some(fa) = self.flash_attn.get(model_profile) {
            lines.push(format!("flash-attn: {fa}"));
        }
        lines.join("\n")
    }

    /// The last model profile is committed only when the run as a whole succeeded;
    /// a failed or cancelled one is dropped (`db` module header).
    fn close_db(&mut self, outcome: &Result<(), String>) {
        match outcome {
            Ok(()) => self.commit_model_profile(),
            Err(_) => {
                if let Some(rec) = &mut self.rec {
                    rec.discard();
                }
            }
        }
    }
}

/// The last lines of the held run's log, for an error message: a failed
/// model profile is not recorded, so this is where its evidence goes.
fn log_tail(run: &Run, lines: usize) -> String {
    let Some(sink) = run.rec.as_ref().and_then(Recorder::log_sink) else {
        return String::new();
    };
    let log = sink.lock().map(|l| l.clone()).unwrap_or_default();
    let tail: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    tail[tail.len().saturating_sub(lines)..].join("\n")
}

fn run(plan: &Plan, cancel: &Arc<AtomicBool>, emit: &impl Fn(Event)) -> Result<String, String> {
    if let Some(problem) = super::validate(plan) {
        return Err(problem);
    }
    // The model profiles by their NAMES from here on (V4c): the plan, the points
    // and the db run carry the name, which the engine serves them under.
    let all = model_profiles::load_all();
    let chosen: Vec<model_profiles::ModelProfile> = plan
        .model_profiles
        .iter()
        .filter_map(|given| {
            model_profiles::position_named(&all, given, |p| p).map(|i| all[i].clone())
        })
        .collect();
    if chosen.len() != plan.model_profiles.len() {
        return Err(
            "A selected model profile is no longer in models.ini. Refresh (F5) and \
                    re-select."
                .into(),
        );
    }
    let named = Plan {
        model_profiles: chosen.iter().map(|p| p.name.clone()).collect(),
        ..plan.clone()
    };
    let plan = &named;
    // An image prompt's images, read, checked and fitted into the run's size
    // once, before anything is measured, so every request sends the same
    // bytes. bench.db records the prompt as pinned (`as_pinned`), the image
    // by its sha256 inside it, and the size as the run's `image-size`.
    let as_pinned = plan;
    let resolved;
    let plan = if plan.mode == Mode::Live {
        let dir = plan
            .prompt_file
            .as_deref()
            .and_then(std::path::Path::parent)
            .map_or_else(paths::config_dir, std::path::Path::to_path_buf);
        resolved = Plan {
            prompt: super::resolve_images(
                &plan.prompt,
                &dir,
                plan.image_size,
                plan.image.as_deref(),
            )?,
            ..plan.clone()
        };
        &resolved
    } else {
        plan
    };
    let cfg = server_cfg::load().unwrap_or_default();
    let running = crate::server_control::backend().is_running();
    match plan.mode {
        Mode::Live if !running => {
            return Err(
                "llama-server is not running. The live mode measures the running \
                        server, so start it first (the Start button on the left)."
                    .into(),
            )
        }
        Mode::Synthetic if running => {
            return Err(
                "llama-server is running and holds the model in VRAM. Stop it first: \
                        benching alongside it does not fail, it spills into shared memory \
                        and reads as a backend regression."
                    .into(),
            )
        }
        _ => {}
    }

    let dir = super::bench_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| strings::fill("cannot-create", &[&dir.display(), &e]))?;
    let stamp = super::stamp(super::now_secs());
    // Opened BEFORE anything is measured: a database that cannot be written is
    // a run whose results would have nowhere to go.
    let mut rec = Recorder::begin(&super::db::work_path(), as_pinned, &stamp)
        .map_err(|e| strings::fill("bench-db-unwritable", &[&e]))?;
    for p in &chosen {
        if super::record::size_bytes(std::path::Path::new(&p.model)).is_none() {
            let file = if p.model.is_empty() {
                &p.hf_repo
            } else {
                &p.model
            };
            emit(Event::Progress(strings::fill(
                "bench-model-unreadable",
                &[&p.name, file],
            )));
        }
    }

    // Once per run, so a sweep leg reads the entry it wrote.
    let measured = measured(&chosen)?;
    rec.set_entries(
        measured
            .iter()
            .map(|m| (m.name.clone(), m.keys.clone()))
            .collect(),
    );

    // What each model profile's device ids point at RIGHT NOW. Recorded because the ids
    // move with driver state, so "ROCm0" in a six-week-old report is not
    // necessarily the card you are comparing against today.
    let devs = crate::devices::probed();
    let resolved: Vec<(String, Vec<(String, String)>)> = chosen
        .iter()
        .map(|p| {
            let device = measured
                .iter()
                .find(|m| m.name == p.name)
                .and_then(|m| m.key("device"))
                .unwrap_or(&p.device);
            (p.name.clone(), super::device_names(device.trim(), &devs))
        })
        .collect();
    let mut warnings = Vec::new();
    if let Some(w) = super::unknown_device_warning(&resolved) {
        warnings.push(w);
    }

    let now = super::now_secs();
    let mut env = super::env::stamp(now);
    for (model_profile, ids) in &resolved {
        if ids.is_empty() {
            continue;
        }
        let listed: Vec<String> = ids
            .iter()
            .map(|(id, name)| {
                if name.is_empty() {
                    format!("{id} (not detected)")
                } else {
                    format!("{id} = {name}")
                }
            })
            .collect();
        env.push((format!("devices ({model_profile})"), listed.join(", ")));
    }

    let meta = RunMeta {
        stamp: super::stamp_human(now),
        server_version: crate::server_version::probe().unwrap_or_default(),
        bench_build: None,
        exe: match plan.mode {
            Mode::Live => paths::llama_server_exe(),
            Mode::Synthetic => paths::llama_bench_exe(),
        }
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default(),
        env,
        warnings,
    };

    let campaign = rec.campaign().to_string();
    let mut run = Run {
        plan: plan.clone(),
        meta,
        points: Vec::new(),
        flash_attn: std::collections::BTreeMap::new(),
        rec: Some(rec),
        resolved,
    };

    let outcome = match plan.mode {
        Mode::Live => run_live(&mut run, &cfg, &chosen, &measured, cancel, emit),
        Mode::Synthetic => run_synthetic(&mut run, &cfg, &chosen, &measured, cancel, emit),
    };

    // Read back off the rows rather than assumed from the model profiles: a model profile that
    // pins nothing runs at `auto`, and what `auto` became is a property of the
    // backend, not of the INI.
    if let Some(w) = super::flash_attn_mismatch(&run.flash_attn) {
        run.meta.warnings.push(w);
    }
    run.close_db(&outcome);
    for (model_profile, fa) in &run.flash_attn {
        run.meta
            .env
            .push((format!("flash-attn ({model_profile})"), fa.clone()));
    }

    outcome?;
    // A sweep leg's campaign is the sweep's, whose report is the sweep digest.
    if plan.campaign.is_none() {
        let report = super::render_report(&run.plan, &run.points, &run.meta);
        let conn = super::db::open(&super::db::work_path())?;
        super::db::set_report(&conn, &campaign, &report).map_err(|e| format!("bench.db: {e}"))?;
    }
    Ok(campaign)
}

fn cancelled(cancel: &Arc<AtomicBool>) -> bool {
    cancel.load(Ordering::SeqCst)
}

// ── Live ─────────────────────────────────────────────────────────────────

fn run_live(
    run: &mut Run,
    cfg: &server_cfg::ServerConfig,
    chosen: &[model_profiles::ModelProfile],
    measured: &[Measured],
    cancel: &Arc<AtomicBool>,
    emit: &impl Fn(Event),
) -> Result<(), String> {
    let ep = crate::server_control::reach()?;
    let plan = run.plan.clone();

    for (model_profile, measured) in chosen.iter().zip(measured) {
        let served = &measured.served;
        if cancelled(cancel) {
            return Err("Cancelled.".into());
        }
        run.begin_model_profile(model_profile, cfg);
        emit(Event::Progress(strings::fill(
            "loading-warm-up",
            &[&model_profile.name],
        )));
        // Discarded on purpose, its answer and its errors too (see `warm_up_outcome`):
        // a router that cannot warm the model will fail the first real repetition
        // too, with a message about the actual request rather than about a warm-up.
        let warm = warmup_body(served);
        warm_up_outcome(
            ep.request_idle("POST", super::LIVE_PATH, Some(&warm), WARMUP_IDLE),
            WARMUP_IDLE,
        )?;

        if plan.concurrency != super::Concurrency::Single {
            run_concurrent(run, &ep, model_profile, served, &plan, cancel, emit)?;
            continue;
        }

        // An agent step: the slot primed with the prefix before every
        // repetition (the last one left the whole turn in it), the turn sent
        // with the cache on and pinned to that slot.
        let prefix = if plan.warm_prefix {
            let text = super::prompt_prefix(&plan.prompt)
                .ok_or_else(|| strings::fill("warm-needs-assistant", &[&model_profile.name]))?;
            Some(super::live_body_slot(
                served,
                &Plan {
                    prompt: text,
                    ..plan.clone()
                },
                0,
                true,
                1,
            ))
        } else {
            None
        };
        let body = if plan.warm_prefix {
            super::live_body_slot(served, &plan, 0, true, plan.max_tokens)
        } else {
            super::live_body(served, &plan)
        };
        let mut first_token: Vec<f64> = Vec::new();
        let mut turn: Vec<f64> = Vec::new();
        let mut prefill: Vec<f64> = Vec::new();
        let mut decode: Vec<f64> = Vec::new();
        let mut cache_seen: i64 = 0;
        let mut draft_n: i64 = 0;
        let mut draft_ok: i64 = 0;
        // The two decode phases, per repetition: (rate, span) pairs, kept only
        // for repetitions where the span has a rate.
        let mut reasoning: Vec<(f64, super::Phase)> = Vec::new();
        let mut answer: Vec<(f64, super::Phase)> = Vec::new();

        for rep in 1..=plan.reps {
            if cancelled(cancel) {
                return Err("Cancelled.".into());
            }
            emit(Event::Progress(strings::fill(
                "repetition",
                &[&model_profile.name, &rep, &plan.reps],
            )));
            if let Some(prime) = &prefix {
                let res = ep
                    .request("POST", super::LIVE_PATH, Some(prime), live_timeout(&plan))
                    .map_err(|e| strings::fill("priming-failed", &[&model_profile.name, &e]))?;
                if res.status != 200 {
                    let body: String = res.body.chars().take(600).collect();
                    return Err(strings::fill(
                        "priming-http",
                        &[&model_profile.name, &res.status, &body],
                    ));
                }
            }
            let sent = std::time::Instant::now();
            let res = ep
                .request("POST", super::LIVE_PATH, Some(&body), live_timeout(&plan))
                .map_err(|e| format!("{}: {e}", model_profile.name))?;
            if res.status != 200 {
                let body: String = res.body.chars().take(600).collect();
                return Err(strings::fill(
                    "server-http",
                    &[&model_profile.name, &res.status, &body],
                ));
            }
            let wall = sent.elapsed().as_secs_f64();
            let s = super::parse_stream(&res.body)
                .map_err(|e| format!("{}: {e}", model_profile.name))?;
            fail_if_cut(&ep, model_profile, served, &plan, &s)?;
            let t = &s.timings;
            prefill.push(t.prompt_tps);
            decode.push(t.predicted_tps);
            if plan.warm_prefix {
                first_token.push(t.prompt_ms / 1e3);
                turn.push(wall);
            } else {
                cache_seen = cache_seen.max(t.cache_n);
            }
            draft_n += t.draft_n;
            draft_ok += t.draft_accepted;
            if let Some(split) = &s.split {
                if let Some(r) = split.reasoning.tps() {
                    reasoning.push((r, split.reasoning.clone()));
                }
                if let Some(a) = split.answer.tps() {
                    answer.push((a, split.answer.clone()));
                }
            }

            run.sample(Sample {
                rep: rep as i64,
                temperature: plan.temp,
                cache_prompt: Some(plan.warm_prefix),
                prompt_tokens: Some(t.prompt_n),
                prefill_tps: Some(t.prompt_tps),
                gen_tokens: Some(t.predicted_n),
                decode_tps: Some(t.predicted_tps),
                draft_gen: (t.draft_n > 0).then_some(t.draft_n),
                draft_acc: (t.draft_n > 0).then_some(t.draft_accepted),
                cache_n: Some(t.cache_n),
                reasoning_tps: s.split.as_ref().and_then(|p| p.reasoning.tps()),
                answer_tps: s.split.as_ref().and_then(|p| p.answer.tps()),
                detail: Some(
                    serde_json::json!({
                        "warm": if plan.warm_prefix { "prefix" } else { "none" },
                        "prompt_ms": t.prompt_ms,
                        "predicted_ms": t.predicted_ms,
                        "wall_s": wall,
                        "phases": s.split.as_ref().map(super::phases_json),
                        "trace": super::trace_json(&s.trace),
                    })
                    .to_string(),
                ),
                ..Default::default()
            });
            // After a REAL prefill, not the warm-up: the free memory the
            // probe reads then includes what the first long prompt grew.
            if rep == 1 {
                if let Some(rec) = &mut run.rec {
                    rec.read_memory(served);
                }
            }

            let (mean, sd) = super::mean_sd(&prefill);
            run.put(
                Point {
                    model_profile: model_profile.name.clone(),
                    test: super::LIVE_PREFILL.into(),
                    mean,
                    sd,
                    n: prefill.len() as i32,
                    // The one note that invalidates the number it hangs off:
                    // the request asked for no prefix reuse, so a cache hit
                    // means this row is not a cold prefill rate.
                    note: if cache_seen > 0 {
                        format!("{cache_seen} prompt tokens came from the cache")
                    } else {
                        String::new()
                    },
                },
                emit,
            );
            let (mean, sd) = super::mean_sd(&decode);
            run.put(
                Point {
                    model_profile: model_profile.name.clone(),
                    test: super::LIVE_DECODE.into(),
                    mean,
                    sd,
                    n: decode.len() as i32,
                    note: if draft_n > 0 {
                        format!(
                            "draft accepted {:.0}%",
                            100.0 * draft_ok as f64 / draft_n as f64
                        )
                    } else {
                        String::new()
                    },
                },
                emit,
            );
            for (test, spans) in [
                (super::LIVE_DECODE_REASONING, &reasoning),
                (super::LIVE_DECODE_ANSWER, &answer),
            ] {
                if let Some(point) = super::phase_point(&model_profile.name, test, spans) {
                    run.put(point, emit);
                }
            }
            for (test, values) in [
                (super::LIVE_FIRST_TOKEN, &first_token),
                (super::LIVE_TURN, &turn),
            ] {
                if values.is_empty() {
                    continue;
                }
                let (mean, sd) = super::mean_sd(values);
                run.put(
                    Point {
                        model_profile: model_profile.name.clone(),
                        test: test.into(),
                        mean,
                        sd,
                        n: values.len() as i32,
                        note: String::new(),
                    },
                    emit,
                );
            }
        }
    }
    Ok(())
}

/// How long one live request may take: the fixed budget plus 0.1 s per
/// allowed output token (a 10 t/s floor), so an output cap set high to let the
/// model stop on its own is not cut by the clock instead; with no cap, the
/// budget of 100k tokens (a runaway reply still ends at the slot's context).
fn live_timeout(plan: &Plan) -> Duration {
    let tokens = if plan.max_tokens > 0 {
        plan.max_tokens
    } else {
        100_000
    };
    LIVE_TIMEOUT + Duration::from_millis(100 * tokens as u64)
}

/// How the measured instance serves one model profile: the first Shadow of it
/// switched on in its instance profile (file order).
struct Measured {
    /// The model profile's name.
    name: String,
    /// The Shadow's served name, else the model profile's own.
    served: String,
    /// The Shadow's hardware keys.
    keys: Vec<(String, String)>,
}

impl Measured {
    fn key(&self, key: &str) -> Option<&str> {
        self.keys
            .iter()
            .find(|(k, v)| k == key && !v.trim().is_empty())
            .map(|(_, v)| v.as_str())
    }
}

/// The instance profile the measured instance runs; the inner error says why it
/// runs none.
pub(super) fn running_profile(
    backend: &crate::server_control::Backend,
) -> Result<Result<String, String>, String> {
    let id = backend.instance_id();
    let instance = backend
        .instances()
        .map_err(|e| e.text())?
        .into_iter()
        .find(|i| i.id == id);
    Ok(match instance {
        None => Err(strings::t("client-no-instance")),
        Some(i) => i
            .instance_profile
            .ok_or_else(|| strings::t("client-no-instance-profile")),
    })
}

/// The entries of the instance profile `profile`.
pub(super) fn profile_entries(
    backend: &crate::server_control::Backend,
    profile: &str,
) -> Result<Vec<instance_profiles::Entry>, String> {
    // The revision is that profile's pool text.
    let pool = backend
        .instance_profile_detail(profile)
        .map_err(|e| e.text())?
        .revision;
    Ok(instance_profiles::parse(&pool)
        .into_iter()
        .find(|p| p.id.eq_ignore_ascii_case(profile))
        .map(|p| p.entries)
        .unwrap_or_default())
}

/// The entry a run of the model profile `model` measures: the first Shadow of it
/// switched on (file order).
pub(super) fn measured_entry<'a>(
    entries: &'a [instance_profiles::Entry],
    model: &str,
) -> Option<&'a instance_profiles::Entry> {
    entries.iter().find(|e| {
        e.enabled
            && e.same_as
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(model))
    })
}

/// [`Measured`] for each of `chosen`; no Shadow, and `Direct`, give the model
/// profile's own name and no keys.
fn measured(chosen: &[model_profiles::ModelProfile]) -> Result<Vec<Measured>, String> {
    let backend = crate::server_control::backend();
    let mut entries = Vec::new();
    let mut models = String::new();
    if backend.kind() == crate::server_control::Kind::Manager {
        if let Ok(profile) = running_profile(backend)? {
            entries = profile_entries(backend, &profile)?;
        }
        models = backend
            .read_config(crate::server_control::ConfigFile::Models)?
            .unwrap_or_default();
    }
    Ok(chosen
        .iter()
        .map(|model_profile| {
            let entry = measured_entry(&entries, &model_profile.id);
            Measured {
                name: model_profile.name.clone(),
                served: entry
                    .and_then(|e| {
                        assign::shadow_served_name(&models, e.name.as_deref(), &model_profile.id)
                    })
                    .unwrap_or_else(|| model_profile.name.clone()),
                keys: entry.map(|e| e.keys.clone()).unwrap_or_default(),
            }
        })
        .collect())
}

/// Fail the leg on a reply the slot's context cut: its answer is short and its
/// rates are not the ones of the configuration (`bench::cut_by_context`). The
/// slot size is asked for only here, so a normal repetition sends nothing extra.
fn fail_if_cut(
    ep: &http::Endpoint,
    model_profile: &model_profiles::ModelProfile,
    served: &str,
    plan: &Plan,
    s: &super::Streamed,
) -> Result<(), String> {
    let cap = super::output_cap(plan, model_profile);
    if !super::cut_by_context(s, cap) {
        return Ok(());
    }
    let path = format!("/props?model={}", crate::hf::percent_encode(served));
    let n_ctx = ep
        .request("GET", &path, None, http::CONNECT_TIMEOUT)
        .ok()
        .filter(|r| r.status == 200)
        .and_then(|r| super::props_n_ctx(&r.body));
    Err(format!(
        "{}: {}",
        model_profile.name,
        super::context_cut_error(s, cap, n_ctx)
    ))
}

/// One request of a concurrent repetition, as it came back.
struct SlotReply {
    slot: usize,
    warm: bool,
    /// Seconds from the repetition's common start to this request's send.
    sent: f64,
    /// Seconds from its send to the last byte of its reply.
    wall: f64,
    streamed: super::Streamed,
}

/// The repetitions of a `--concurrency` scenario on one model profile: the warm slots
/// are primed once (the prompt, 1 token out, cache on), then every repetition
/// sends one request per slot from its own thread at the same instant. Each
/// reply is a sample of its own (`detail` names slot, role and timing); the
/// points are the per-request means of the role the scenario is about (the
/// cold prefill, the decode, the warm slot's decode in `prefill+decode`) and
/// the totals of `concurrent_totals`.
fn run_concurrent(
    run: &mut Run,
    ep: &http::Endpoint,
    model_profile: &model_profiles::ModelProfile,
    served: &str,
    plan: &Plan,
    cancel: &Arc<AtomicBool>,
    emit: &impl Fn(Event),
) -> Result<(), String> {
    let scenario = plan.concurrency;
    // One request per slot: with a single slot nothing runs concurrently.
    let n = super::sweep::parallel_of(model_profile)?.unwrap_or(super::AUTO_PARALLEL);
    if n < 2 {
        return Err(strings::fill(
            "concurrency-needs-parallel",
            &[&model_profile.name, &scenario.as_str(), &n],
        ));
    }
    let warm = scenario.warm_slots(n as usize);
    let timeout = live_timeout(plan);
    let post = |body: &str| -> Result<super::Streamed, String> {
        let res = ep
            .request("POST", super::LIVE_PATH, Some(body), timeout)
            .map_err(|e| format!("{}: {e}", model_profile.name))?;
        if res.status != 200 {
            let body: String = res.body.chars().take(600).collect();
            return Err(strings::fill(
                "server-http",
                &[&model_profile.name, &res.status, &body],
            ));
        }
        super::parse_stream(&res.body).map_err(|e| format!("{}: {e}", model_profile.name))
    };

    // Warm slots hold the prompt (primed once, every repetition then hits
    // it), or, for an agent step, its prefix: primed before EVERY repetition,
    // since the last one left the whole turn in the slot.
    let prime_plan = if plan.warm_prefix {
        let text = super::prompt_prefix(&plan.prompt)
            .ok_or_else(|| strings::fill("warm-needs-assistant", &[&model_profile.name]))?;
        Plan {
            prompt: text,
            ..plan.clone()
        }
    } else {
        plan.clone()
    };
    let prime = |what: &str| -> Result<(), String> {
        for (slot, &w) in warm.iter().enumerate() {
            if w {
                emit(Event::Progress(strings::fill(
                    "priming-slot",
                    &[&model_profile.name, &slot, &what],
                )));
                post(&super::live_body_slot(served, &prime_plan, slot, true, 1))?;
            }
        }
        Ok(())
    };
    if !plan.warm_prefix {
        prime("prompt")?;
    }
    let mut first_token: Vec<f64> = Vec::new();
    let mut turn: Vec<f64> = Vec::new();

    let mut prefill: Vec<f64> = Vec::new();
    let mut decode: Vec<f64> = Vec::new();
    let mut prefill_total: Vec<f64> = Vec::new();
    let mut decode_total: Vec<f64> = Vec::new();
    let (mut draft_n, mut draft_ok, mut cold_cache) = (0i64, 0i64, 0i64);

    for rep in 1..=plan.reps {
        if cancelled(cancel) {
            return Err("Cancelled.".into());
        }
        if plan.warm_prefix {
            prime("prefix")?;
        }
        emit(Event::Progress(strings::fill(
            "repetition-concurrent",
            &[
                &model_profile.name,
                &rep,
                &plan.reps,
                &scenario.as_str(),
                &warm.len(),
            ],
        )));
        let t0 = std::time::Instant::now();
        let replies: Vec<Result<SlotReply, String>> = std::thread::scope(|sc| {
            let handles: Vec<_> = warm
                .iter()
                .enumerate()
                .map(|(slot, &w)| {
                    let body = super::live_body_slot(served, plan, slot, w, plan.max_tokens);
                    let post = &post;
                    sc.spawn(move || {
                        let sent = t0.elapsed().as_secs_f64();
                        let streamed = post(&body)?;
                        Ok(SlotReply {
                            slot,
                            warm: w,
                            sent,
                            wall: t0.elapsed().as_secs_f64() - sent,
                            streamed,
                        })
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err(strings::t("thread-panicked")))
                })
                .collect()
        });
        let replies: Vec<SlotReply> = replies.into_iter().collect::<Result<_, _>>()?;
        for r in &replies {
            fail_if_cut(ep, model_profile, served, plan, &r.streamed)?;
        }

        for r in &replies {
            let t = &r.streamed.timings;
            let split = r.streamed.split.as_ref();
            // The role the scenario measures: a cold slot's prefill, and the
            // decode of every slot except, in prefill+decode, the cold one
            // (its decode starts after the overlap the scenario is about).
            if !r.warm {
                prefill.push(t.prompt_tps);
                cold_cache = cold_cache.max(t.cache_n);
            }
            if scenario != super::Concurrency::PrefillDecode || r.warm {
                decode.push(t.predicted_tps);
            }
            if plan.warm_prefix && r.warm {
                first_token.push(t.prompt_ms / 1e3);
                turn.push(r.wall);
            }
            draft_n += t.draft_n;
            draft_ok += t.draft_accepted;
            run.sample(Sample {
                rep: rep as i64,
                temperature: plan.temp,
                cache_prompt: Some(r.warm),
                prompt_tokens: Some(t.prompt_n),
                prefill_tps: Some(t.prompt_tps),
                gen_tokens: Some(t.predicted_n),
                decode_tps: Some(t.predicted_tps),
                draft_gen: (t.draft_n > 0).then_some(t.draft_n),
                draft_acc: (t.draft_n > 0).then_some(t.draft_accepted),
                cache_n: Some(t.cache_n),
                reasoning_tps: split.and_then(|p| p.reasoning.tps()),
                answer_tps: split.and_then(|p| p.answer.tps()),
                detail: Some(
                    serde_json::json!({
                        "concurrency": scenario.as_str(),
                        "slot": r.slot,
                        "role": if r.warm { "warm" } else { "cold" },
                        "warm": if plan.warm_prefix && r.warm { "prefix" } else if r.warm { "prompt" } else { "none" },
                        "sent_s": r.sent,
                        "wall_s": r.wall,
                        "prompt_ms": t.prompt_ms,
                        "predicted_ms": t.predicted_ms,
                        "phases": split.map(super::phases_json),
                        "trace": super::trace_json(&r.streamed.trace),
                    })
                    .to_string(),
                ),
                ..Default::default()
            });
        }
        let reqs: Vec<(f64, &super::Timings, bool)> = replies
            .iter()
            .map(|r| (r.sent, &r.streamed.timings, r.warm))
            .collect();
        let (p_total, d_total) = super::concurrent_totals(&reqs);
        prefill_total.extend(p_total);
        decode_total.extend(d_total);
        if rep == 1 {
            if let Some(rec) = &mut run.rec {
                rec.read_memory(served);
            }
        }

        let draft_note = if draft_n > 0 {
            format!(
                "draft accepted {:.0}%",
                100.0 * draft_ok as f64 / draft_n as f64
            )
        } else {
            String::new()
        };
        let series = [
            (
                super::LIVE_PREFILL,
                &prefill,
                if cold_cache > 0 {
                    format!("{cold_cache} prompt tokens of a cold slot came from the cache")
                } else {
                    String::new()
                },
            ),
            (super::LIVE_DECODE, &decode, draft_note),
            (super::LIVE_PREFILL_TOTAL, &prefill_total, String::new()),
            (super::LIVE_DECODE_TOTAL, &decode_total, String::new()),
            (super::LIVE_FIRST_TOKEN, &first_token, String::new()),
            (super::LIVE_TURN, &turn, String::new()),
        ];
        for (test, values, note) in series {
            if values.is_empty() {
                continue;
            }
            let (mean, sd) = super::mean_sd(values);
            run.put(
                Point {
                    model_profile: model_profile.name.clone(),
                    test: test.into(),
                    mean,
                    sd,
                    n: values.len() as i32,
                    note,
                },
                emit,
            );
        }
    }
    Ok(())
}

/// The throwaway request that loads the model. A two-word prompt on purpose:
/// what needs warming is the model load, and prefilling the real prompt here
/// would double the run's cost for a number nobody reads.
fn warmup_body(name: &str) -> String {
    serde_json::json!({
        "model": name,
        "messages": [{ "role": "user", "content": "hi" }],
        "max_tokens": 1,
        "stream": false,
        "cache_prompt": false,
    })
    .to_string()
}

// ── Synthetic ────────────────────────────────────────────────────────────

fn run_synthetic(
    run: &mut Run,
    cfg: &server_cfg::ServerConfig,
    chosen: &[model_profiles::ModelProfile],
    measured: &[Measured],
    cancel: &Arc<AtomicBool>,
    emit: &impl Fn(Event),
) -> Result<(), String> {
    let exe = paths::llama_bench_exe().ok_or_else(|| {
        format!(
            "{} not found next to llama-server. Build llama.cpp first, or \
             reinstall: the installer stages it into bin\\.",
            paths::binary_name("llama-bench")
        )
    })?;
    let plan = run.plan.clone();

    // Two invocations per model profile (prefill, then decode): see
    // `bench::synthetic_sweeps` for why they are not one.
    let sweeps = super::synthetic_sweeps(&plan);
    for (model_profile, measured) in chosen.iter().zip(measured) {
        run.begin_model_profile(model_profile, cfg);
        // llama-bench reads no preset: it is handed the placement the engine runs.
        let placed = model_profiles::ModelProfile {
            name: model_profile.name.clone(),
            ..model_profiles::ModelProfile::from_keys(
                &model_profile.id,
                &super::record::engine_preset(&model_profile.id, &measured.keys),
            )
        };
        for sweep in &sweeps {
            if cancelled(cancel) {
                return Err("Cancelled.".into());
            }
            emit(Event::Progress(strings::fill(
                "llama-bench-sweep",
                &[&model_profile.name, &sweep.name],
            )));
            let argv = super::synthetic_argv(&placed, cfg, &plan, sweep);
            run.note(&format!(
                "\n--- {} / {} ---\n{} {}",
                model_profile.name,
                sweep.name,
                exe.display(),
                argv.join(" ")
            ));
            run_one(run, &exe, &argv, cfg, &placed, cancel, emit)?;
        }
    }
    Ok(())
}

/// One llama-bench invocation, streamed.
#[allow(clippy::too_many_arguments)]
fn run_one(
    run: &mut Run,
    exe: &std::path::Path,
    argv: &[String],
    cfg: &server_cfg::ServerConfig,
    model_profile: &model_profiles::ModelProfile,
    cancel: &Arc<AtomicBool>,
    emit: &impl Fn(Event),
) -> Result<(), String> {
    let reps = run.plan.reps;
    let mut cmd = Command::new(exe);
    cmd.args(argv)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    proc::hide_console(&mut cmd);
    proc::prepend_rocm_path(&mut cmd);
    // The same environment llama-server would get. ROCBLAS_USE_HIPBLASLT is the
    // one that decides whether a BF16/F16 model runs at all on gfx1201, so a
    // bench without it measures a configuration that cannot serve.
    for (k, v) in runstate::env_vars(cfg) {
        cmd.env(k, v);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| strings::fill("cannot-start-llama-bench", &[&e]))?;

    // stderr is llama-bench's own chatter (backend init, model load, the
    // --progress ticks). Tee'd to the run log on its own thread so a run in
    // progress can be watched and a run that dies leaves evidence.
    if let Some(err) = child.stderr.take() {
        // Into the held run's log, which travels with it into bench.db.
        let sink = run.rec.as_ref().and_then(Recorder::log_sink);
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                if let Some(sink) = &sink {
                    super::record::push_line(sink, &line);
                }
            }
        });
    }
    // stdout carries the jsonl rows. Read on a thread so the loop below can
    // still notice a cancel while the pipe is quiet (a single test can take
    // minutes).
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }

    let mut killed = false;
    loop {
        match rx.recv_timeout(CANCEL_POLL) {
            Ok(line) => {
                if run.meta.bench_build.is_none() {
                    run.meta.bench_build = super::parse_bench_build(&line);
                }
                if let Some(point) = super::parse_bench_line(&line, &model_profile.name, reps) {
                    // The row goes into bench.db VERBATIM beside the point
                    // derived from it (`record::bench_samples`): everything
                    // llama-bench measured that the point drops (flash_attn,
                    // n_batch, n_threads, backends, gpu_info) is unrecoverable
                    // otherwise.
                    for sample in super::record::bench_samples(&line) {
                        run.sample(sample);
                    }
                    if let Some(fa) = super::parse_bench_flash_attn(&line) {
                        run.flash_attn.insert(model_profile.name.clone(), fa);
                    }
                    emit(Event::Progress(format!(
                        "{}: {}",
                        model_profile.name, point.test
                    )));
                    run.put(point, emit);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if cancelled(cancel) {
                    let _ = child.kill();
                    killed = true;
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait().map_err(|e| format!("llama-bench: {e}"))?;
    if killed {
        return Err("Cancelled.".into());
    }
    if !status.success() {
        return Err(strings::fill(
            "llama-bench-exited",
            &[&status, &model_profile.name, &log_tail(run, 8)],
        ));
    }
    Ok(())
}

/// The report of an engine silent for `idle`.
fn no_answer(idle: Duration) -> String {
    strings::fill("bench-engine-no-answer", &[&idle.as_secs()])
}

/// What the warm-up's request means for the leg. Its answer is discarded whatever
/// its status, and so is every failure but a silence: a router that cannot warm
/// the model fails the first repetition with a message about the real request. A
/// silent engine is hung, not slow, and fails the leg here.
pub(crate) fn warm_up_outcome(
    r: Result<http::Response, http::Failure>,
    idle: Duration,
) -> Result<(), String> {
    match r {
        Err(http::Failure::TimedOut) => Err(no_answer(idle)),
        Err(http::Failure::Other(_)) | Ok(_) => Ok(()),
    }
}

#[cfg(test)]
#[path = "exec_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "served_name_tests.rs"]
pub(crate) mod served_name_tests;
