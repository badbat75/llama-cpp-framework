//! SH11b (`ARCHITECTURE.md` (11)(a) to (d) and (i)): what the engines' own
//! journal lines say. A run is one start of an engine's unit; its launch line
//! names what it serves, and the engine's figures of an ended answer are then
//! read from it (Strata's after its `speeds` start line). Of a line in no known
//! form nothing is kept, and no line is ever printed or stored.

use super::speeds::{valid_said, Values, SERIES_MAX};
use pai_core::engine::Engine;
use pai_core::speeds::{
    Answer, LLAMA_EVAL, LLAMA_PROMPT, LLAMA_READING, LLAMA_READING_S, LLAMA_SPAWN,
    LLAMA_SPAWN_PORT, LLAMA_STOP, LLAMA_TASK, LLAMA_WRITING, LLAMA_WRITING_RATE,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How far a run's file was read.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Place {
    pub offset: u64,
    /// When the process on each child port started, in microseconds.
    pub starts: Vec<(u16, u64)>,
}

/// The most runs held, in a batch and in the store.
const RUNS_MAX: usize = 128;
/// The most child ports and open requests a run holds.
const PORTS_MAX: usize = 64;
const OPEN_MAX: usize = 64;
/// How long a run with a newer one of its instance stays after its last line.
const SUPERSEDED_KEPT_S: u64 = 600;
/// Past this a progress line's tokens are no engine's.
const TOKENS_MAX: u64 = 10_000_000;
/// Past this a progress line's seconds are no engine's either.
const SECONDS_MAX: f64 = 86_400.0;
/// The most characters of an invocation id, and of a request's.
const RUN_ID_MAX: usize = 64;
/// The timed gateway answers in a row, with none from the journal, that show
/// the run's figures are not being read ((11)(f)2).
const UNREAD_AFTER: u64 = 20;
/// Before the JSON of Strata's lines (`patches/strata/README.md`).
const STRATA_SPEEDS: &str = "[strata] speeds ";

/// The engine and instance of the engine's unit `unit`; None for any other.
pub(super) fn instance_of(unit: &str) -> Option<(&'static str, &str)> {
    let (engine, instance) = unit.strip_suffix(".service")?.split_once('@')?;
    let engine = ["llama.cpp", "strata"].into_iter().find(|e| *e == engine)?;
    pai_core::paths::valid_instance_id(instance).then_some((engine, instance))
}

/// Whether the manager's record names `instance`, or cannot be read.
fn exists(engine: &str, instance: &str) -> bool {
    let engine = [Engine::LlamaCpp, Engine::Strata]
        .into_iter()
        .find(|e| e.name() == engine);
    let Some(engine) = engine else {
        return true;
    };
    pai_core::paths::try_instance_ids_of(engine)
        .map_or(true, |ids| ids.iter().any(|id| id == instance))
}

/// One model the launch line names.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Model {
    config: String,
    settings: Option<String>,
    name: String,
    usage: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Launch {
    version: Option<String>,
    models: Vec<Model>,
}

/// A request under way: what was read and written, as (tokens, ms).
#[derive(Debug, Clone, PartialEq)]
struct Open {
    port: u16,
    task: u64,
    read: Option<(u64, f64)>,
    written: Option<(u64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Run {
    pub instance: String,
    pub engine: &'static str,
    /// The second of its last line.
    pub last_s: u64,
    since_us: u64,
    launch: Option<Launch>,
    /// Strata's `speeds` start line was seen.
    started: bool,
    /// The gateway's answers since the last one the journal gave.
    unread: u64,
    /// The served name on each child port, the oldest first.
    ports: Vec<(u16, String)>,
    open: Vec<Open>,
    /// How far its file was read, where the logs are files (OW5).
    place: Option<Place>,
}

/// What an engine's line says of a request.
pub(super) enum Said {
    Progress(Progress),
    Ended(Ended),
}

/// What a request under way has read or written so far.
pub(super) struct Progress {
    pub config: String,
    pub instance: String,
    pub engine: &'static str,
    pub name: String,
    /// The request, within its run.
    pub request: String,
    /// llama.cpp's tokens and the seconds it took for them; Strata says the
    /// tokens alone.
    pub read: Option<(u64, Option<f64>)>,
    pub written: Option<(u64, Option<f64>)>,
}

/// An answer the journal of its own engine gave.
pub(super) struct Ended {
    pub request: String,
    pub config: String,
    pub instance: String,
    pub engine: &'static str,
    pub name: String,
    pub values: Values,
    pub answer: Answer,
}

/// A model a run's launch line names.
pub(super) struct Named<'a> {
    pub config: &'a str,
    pub name: &'a str,
    pub usage: Option<&'a str>,
    pub instance: &'a str,
    pub engine: &'static str,
    pub since_us: u64,
    /// Whether the run is the newest of its instance.
    pub newest: bool,
    pub speaks: bool,
}

/// The runs, by invocation id.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Runs(pub BTreeMap<String, Run>);

impl Run {
    /// Whether its answers count from its own lines.
    fn speaks(&self) -> bool {
        (self.engine == "llama.cpp" || self.started)
            && self.launch.as_ref().is_some_and(|l| !l.models.is_empty())
    }

    /// The state the store keeps beside the columns.
    pub(super) fn state(&self) -> String {
        let launch = self.launch.as_ref().map(|l| {
            let models: Vec<Value> = l
                .models
                .iter()
                .map(|m| {
                    json!({"config": m.config, "settings": m.settings, "name": m.name,
                        "use": m.usage})
                })
                .collect();
            json!({"version": l.version, "models": models})
        });
        let open: Vec<Value> = self
            .open
            .iter()
            .map(|o| json!([o.port, o.task, o.read, o.written]))
            .collect();
        let mut state = json!({"since": self.since_us, "launch": launch, "ports": self.ports,
            "open": open, "started": self.started, "unread": self.unread});
        if let Some(place) = &self.place {
            state["file"] = json!([place.offset, place.starts]);
        }
        state.to_string()
    }

    /// The run of a stored row; a state that does not read is an empty one.
    pub(super) fn stored(instance: String, engine: &str, last_s: u64, state: &str) -> Option<Run> {
        let engine = ["llama.cpp", "strata"].into_iter().find(|e| *e == engine)?;
        let state: Value = serde_json::from_str(state).unwrap_or_default();
        let ports = state["ports"].as_array().into_iter().flatten();
        let open = state["open"].as_array().into_iter().flatten();
        let phase = |v: &Value| Some((v[0].as_u64()?, v[1].as_f64()?));
        Some(Run {
            instance,
            engine,
            last_s,
            since_us: state["since"].as_u64().unwrap_or(0),
            launch: state["launch"]
                .is_object()
                .then(|| launch(&state["launch"])),
            started: state["started"].as_bool().unwrap_or(false),
            unread: state["unread"].as_u64().unwrap_or(0),
            ports: ports
                .filter_map(|p| {
                    let port = u16::try_from(p[0].as_u64()?).ok()?;
                    Some((port, p[1].as_str()?.to_string()))
                })
                .collect(),
            open: open
                .filter_map(|o| {
                    Some(Open {
                        port: u16::try_from(o[0].as_u64()?).ok()?,
                        task: o[1].as_u64()?,
                        read: phase(&o[2]),
                        written: phase(&o[3]),
                    })
                })
                .collect(),
            place: state["file"][0].as_u64().map(|offset| Place {
                offset,
                starts: serde_json::from_value(state["file"][1].clone()).unwrap_or_default(),
            }),
        })
    }
}

/// The models and version of a launch line; a model not in its own form is
/// left out, a use not known reads as not said.
fn launch(line: &Value) -> Launch {
    let models = line["models"].as_array().into_iter().flatten();
    Launch {
        version: line["version"]
            .as_str()
            .filter(|v| valid_said(v))
            .map(str::to_string),
        models: models
            .filter_map(|m| {
                Some(Model {
                    config: m["config"]
                        .as_str()
                        .filter(|c| pai_core::ids::is_generated_id(c))?
                        .to_string(),
                    settings: m["settings"]
                        .as_str()
                        .filter(|s| pai_core::ids::is_generated_id(s))
                        .map(str::to_string),
                    name: m["name"].as_str().filter(|n| valid_said(n))?.to_string(),
                    usage: m["use"]
                        .as_str()
                        .filter(|u| ["text", "embedding", "rerank"].contains(u))
                        .map(str::to_string),
                })
            })
            .take(SERIES_MAX)
            .collect(),
    }
}

impl Runs {
    /// Whether the newest run of the instance reports its own answers: its
    /// gateway lines then count nothing.
    pub(super) fn speaks(&self, engine: &str, instance: &str) -> bool {
        self.0
            .values()
            .filter(|r| r.engine == engine && r.instance == instance)
            .max_by_key(|r| r.since_us)
            .is_some_and(Run::speaks)
    }

    /// A timed gateway answer of a run that speaks, serving `config`; true
    /// when it is the one that shows the run is not being read. Embedders and
    /// rerankers end with no figures in their journal, so theirs do not count.
    pub(super) fn missed(&mut self, engine: &str, instance: &str, config: &str) -> bool {
        let newest = self
            .0
            .values_mut()
            .filter(|r| r.engine == engine && r.instance == instance)
            .max_by_key(|r| r.since_us);
        let Some(run) = newest else {
            return false;
        };
        let textless = run.launch.iter().flat_map(|l| &l.models).any(|m| {
            m.config == config && matches!(m.usage.as_deref(), Some("embedding" | "rerank"))
        });
        if textless || run.unread >= UNREAD_AFTER {
            return false;
        }
        run.unread += 1;
        run.unread == UNREAD_AFTER
    }

    /// Each model each run's launch line names.
    pub(super) fn named(&self) -> impl Iterator<Item = Named<'_>> {
        let newest = self.newest();
        self.0.values().flat_map(move |r| {
            let is_newest = r.since_us >= newest[&(r.engine, r.instance.as_str())];
            let models = r.launch.iter().flat_map(|l| &l.models);
            models.map(move |m| Named {
                config: &m.config,
                name: &m.name,
                usage: m.usage.as_deref(),
                instance: &r.instance,
                engine: r.engine,
                since_us: r.since_us,
                newest: is_newest,
                speaks: r.speaks(),
            })
        })
    }

    /// The instances whose newest run is not being read and that the record
    /// still names; all of them when it does not read.
    pub(super) fn unread(&self) -> BTreeSet<&str> {
        let newest = self.newest();
        self.0
            .values()
            .filter(|r| {
                r.unread >= UNREAD_AFTER && r.since_us >= newest[&(r.engine, r.instance.as_str())]
            })
            .filter(|r| exists(r.engine, &r.instance))
            .map(|r| r.instance.as_str())
            .collect()
    }

    /// One line of the engine's unit in the invocation `id`; what it says of
    /// a request, if anything.
    pub(super) fn line(
        &mut self,
        (engine, instance): (&'static str, &str),
        id: &str,
        at_us: u64,
        message: &str,
    ) -> Option<Said> {
        if id.is_empty() || id.len() > RUN_ID_MAX || !id.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return None;
        }
        if !self.0.contains_key(id) {
            if self.0.len() >= RUNS_MAX {
                self.evict();
            }
            let run = Run {
                instance: instance.to_string(),
                engine,
                last_s: 0,
                since_us: at_us,
                launch: None,
                started: false,
                unread: 0,
                ports: Vec::new(),
                open: Vec::new(),
                place: None,
            };
            self.0.insert(id.to_string(), run);
        }
        let run = self.0.get_mut(id)?;
        // A unit's invocation is one instance's.
        if run.engine != engine || run.instance != instance {
            return None;
        }
        run.last_s = run.last_s.max(at_us / 1_000_000);
        if message.starts_with('{') {
            // The first launch line counts and no later one.
            if run.launch.is_none() {
                if let Ok(m) = serde_json::from_str::<Value>(message) {
                    if m["event"] == "launch" {
                        run.launch = Some(launch(&m));
                    }
                }
            }
            return None;
        }
        let said = if run.engine == "strata" {
            run.strata(at_us, message)
        } else if run.speaks() {
            run.llama(at_us, message)
        } else {
            None
        };
        if matches!(said, Some(Said::Ended(_))) {
            run.unread = 0;
        }
        said
    }

    /// How far the file of the run `id` was read; None for a run not known.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub(super) fn place(&self, id: &str) -> Option<Place> {
        self.0.get(id).map(|r| r.place.clone().unwrap_or_default())
    }

    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub(super) fn set_place(&mut self, id: &str, place: Place) {
        if let Some(run) = self.0.get_mut(id) {
            run.place = Some(place);
        }
    }

    /// When the newest run of the llama.cpp instance started.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub(super) fn newest_since(&self, instance: &str) -> Option<u64> {
        self.newest().get(&("llama.cpp", instance)).copied()
    }

    /// Makes room for one run: a superseded one goes before the newest of an
    /// instance, the most silent first.
    fn evict(&mut self) {
        let newest = self.newest();
        let silent = self
            .0
            .iter()
            .min_by_key(|(_, r)| {
                (
                    r.since_us >= newest[&(r.engine, r.instance.as_str())],
                    r.last_s,
                )
            })
            .map(|(id, _)| id.clone());
        if let Some(silent) = silent {
            self.0.remove(&silent);
        }
    }

    /// When the newest run of each instance started.
    fn newest(&self) -> BTreeMap<(&'static str, &str), u64> {
        let mut newest = BTreeMap::new();
        for r in self.0.values() {
            let since: &mut u64 = newest.entry((r.engine, r.instance.as_str())).or_default();
            *since = (*since).max(r.since_us);
        }
        newest
    }

    /// Drops the runs a newer one of their instance has replaced and that
    /// have been silent, keeping the newest of each however old.
    pub(super) fn prune(&mut self, now_s: u64) {
        let newest = self.newest();
        let gone: Vec<String> = self
            .0
            .iter()
            .filter(|(_, r)| {
                r.since_us < newest[&(r.engine, r.instance.as_str())]
                    && now_s.saturating_sub(r.last_s) > SUPERSEDED_KEPT_S
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in gone {
            self.0.remove(&id);
        }
    }
}

/// The tokens a progress text begins with, within what a request can hold.
fn count(text: &str) -> Option<u64> {
    let n = text.split(',').next()?.trim().parse().ok()?;
    (n <= TOKENS_MAX).then_some(n)
}

/// The seconds or the speed a progress text begins with: more than 0.
fn figure(text: &str) -> Option<f64> {
    let n: f64 = text.split_whitespace().next()?.parse().ok()?;
    (n.is_finite() && n > 0.0).then_some(n)
}

/// Those seconds, when a request can have taken them.
fn seconds(n: f64) -> Option<f64> {
    (n <= SECONDS_MAX).then_some(n)
}

/// The `<milliseconds> ms / <tokens> tokens` after the `=` of a timing.
fn timing(text: &str) -> Option<(u64, f64)> {
    let mut words = text.split_whitespace();
    let ms = words.next()?.parse().ok()?;
    let tokens = words.nth(2)?.parse().ok()?;
    Some((tokens, ms))
}

impl Run {
    /// One line of llama.cpp's router or of a child of it.
    fn llama(&mut self, at_us: u64, message: &str) -> Option<Said> {
        let Some(child) = message.strip_prefix('[') else {
            self.spawn(message);
            return None;
        };
        let (port, line) = child.split_once(']')?;
        let port: u16 = port.trim().parse().ok()?;
        let (task, rest) = line.split_once(LLAMA_TASK)?.1.split_once(" |")?;
        let task: u64 = task.trim().parse().ok()?;
        let rest = rest.trim_start();
        if let Some(said) = rest.strip_prefix(LLAMA_READING) {
            let secs = seconds(figure(said.split_once(LLAMA_READING_S)?.1)?)?;
            return self.progress(port, task, Some((count(said)?, Some(secs))), None);
        }
        if let Some(said) = rest.strip_prefix(LLAMA_WRITING) {
            let rate = figure(said.split_once(LLAMA_WRITING_RATE)?.1)?;
            let tokens = count(said)?;
            let secs = seconds(tokens as f64 / rate)?;
            return self.progress(port, task, None, Some((tokens, Some(secs))));
        }
        let at = self
            .open
            .iter()
            .position(|o| o.port == port && o.task == task);
        if let Some(said) = rest.strip_prefix(LLAMA_PROMPT) {
            let read = timing(said)?;
            if let Some(i) = at {
                self.open.remove(i);
            }
            if self.open.len() >= OPEN_MAX {
                self.open.remove(0);
            }
            self.open.push(Open {
                port,
                task,
                read: Some(read),
                written: None,
            });
        } else if let Some(said) = rest.strip_prefix(LLAMA_EVAL) {
            self.open[at?].written = Some(timing(said)?);
        } else if let Some(said) = rest.strip_prefix(LLAMA_STOP) {
            // An aborted answer and an embedding end with no `eval time`.
            let open = self.open.remove(at?);
            let held: u64 = said.split(',').next()?.trim().parse().ok()?;
            return self.ended(open, held, at_us).map(Said::Ended);
        }
        None
    }

    /// The served name on `port` and its model, when the launch said it.
    fn model_on(&self, port: u16) -> Option<(&Launch, &Model)> {
        let launch = self.launch.as_ref()?;
        let name = &self.ports.iter().find(|(p, _)| *p == port)?.1;
        Some((launch, launch.models.iter().find(|m| &m.name == name)?))
    }

    fn progress(
        &self,
        port: u16,
        task: u64,
        read: Option<(u64, Option<f64>)>,
        written: Option<(u64, Option<f64>)>,
    ) -> Option<Said> {
        let (_, model) = self.model_on(port)?;
        Some(self.progress_of(model, format!("{port}/{task}"), read, written))
    }

    fn progress_of(
        &self,
        model: &Model,
        request: String,
        read: Option<(u64, Option<f64>)>,
        written: Option<(u64, Option<f64>)>,
    ) -> Said {
        Said::Progress(Progress {
            config: model.config.clone(),
            instance: self.instance.clone(),
            engine: self.engine,
            name: model.name.clone(),
            request,
            read,
            written,
        })
    }

    /// The router's line for a child: the served name on its port.
    fn spawn(&mut self, message: &str) {
        let spawned = message
            .split_once(LLAMA_SPAWN)
            .and_then(|(_, rest)| rest.rsplit_once(LLAMA_SPAWN_PORT));
        let Some((name, port)) = spawned else {
            return;
        };
        let Ok(port) = port.trim().parse::<u16>() else {
            return;
        };
        self.ports.retain(|(p, _)| *p != port);
        self.open.retain(|o| o.port != port);
        // Only a name the launch said is kept: the line's text is the engine's.
        let said = self.launch.iter().flat_map(|l| &l.models);
        if said.into_iter().any(|m| m.name == name) {
            if self.ports.len() >= PORTS_MAX {
                self.ports.remove(0);
            }
            self.ports.push((port, name.to_string()));
        }
    }

    /// The answer of `open`, when its port's name is one the launch said.
    fn ended(&self, open: Open, held: u64, at_us: u64) -> Option<Ended> {
        let ((read, read_ms), (written, written_ms)) = open.read.zip(open.written)?;
        let (launch, model) = self.model_on(open.port)?;
        let cached = held
            .saturating_add(1)
            .saturating_sub(written)
            .saturating_sub(read);
        let answer = Answer {
            end_us: at_us,
            // Nobody else timed the request.
            ms: (read_ms + written_ms).ceil() as u64,
            prompt_n: Some(read),
            prompt_ms: Some(read_ms),
            cache_n: Some(cached),
            predicted_n: Some(written),
            predicted_ms: Some(written_ms),
        };
        let request = format!("{}/{}", open.port, open.task);
        Some(self.answer_of(launch, model, request, answer))
    }

    /// One line of Strata: the JSON after the last marker, to the line's end.
    fn strata(&mut self, at_us: u64, message: &str) -> Option<Said> {
        let (_, said) = message.rsplit_once(STRATA_SPEEDS)?;
        let said: Value = serde_json::from_str(said).ok()?;
        if said["event"] == "start" {
            self.started = true;
        }
        if !self.speaks() {
            return None;
        }
        let request = said["id"].as_str().unwrap_or("");
        if request.len() > RUN_ID_MAX {
            return None;
        }
        if said["event"] == "progress" {
            let model = self.launch.as_ref()?.models.first()?;
            let count = |name: &str| {
                let n = said[name].as_u64().filter(|n| *n <= TOKENS_MAX);
                n.map(|n| (n, None))
            };
            let (read, written) = (count("prompt_read"), count("generated"));
            return Some(self.progress_of(model, request.to_string(), read, written));
        }
        if said["event"] != "end" {
            return None;
        }
        let finish = said["finish"].as_str();
        if matches!(finish, Some("cancel" | "disconnect" | "error")) {
            return None;
        }
        let (prompt_ms, predicted_ms) = (said["prompt_ms"].as_f64(), said["predicted_ms"].as_f64());
        if prompt_ms.is_none() && predicted_ms.is_none() {
            return None;
        }
        let launch = self.launch.as_ref()?;
        let answer = Answer {
            end_us: at_us,
            ms: (prompt_ms.unwrap_or(0.0) + predicted_ms.unwrap_or(0.0)).ceil() as u64,
            prompt_n: said["prompt_n"].as_u64(),
            prompt_ms,
            cache_n: said["cache_n"].as_u64(),
            predicted_n: said["predicted_n"].as_u64(),
            predicted_ms,
        };
        // Strata serves one model.
        let model = launch.models.first()?;
        let request = request.to_string();
        Some(Said::Ended(self.answer_of(launch, model, request, answer)))
    }

    fn answer_of(&self, launch: &Launch, model: &Model, request: String, answer: Answer) -> Ended {
        Ended {
            request,
            config: model.config.clone(),
            instance: self.instance.clone(),
            engine: self.engine,
            name: model.name.clone(),
            values: Values {
                engine_version: launch.version.clone(),
                settings: model.settings.clone(),
            },
            answer,
        }
    }
}
