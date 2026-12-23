//! SH4 and SH7 (ARCHITECTURE.md, "The history of the engines' speeds, and the
//! live charts", (7)): the reads of the store's speeds. Each takes a connection
//! of its own on the serving thread, so neither the 1 s sampling nor the commit
//! waits for it; a store that is missing or does not read is an empty answer.

use super::live::{Place, Window, PLACES, STEP_S};
use super::speeds::Values;
use super::store;
use pai_core::speeds::TIERS;
use rusqlite::{params, Connection, OpenFlags};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Duration;

/// One series of a configuration.
struct Series {
    id: i64,
    config: String,
    instance: String,
    engine: String,
    name: String,
    first: i64,
    last: i64,
}

/// The sums of one step, or of several added.
#[derive(Default, Clone, Copy)]
struct Sums {
    prompt: Phase,
    generation: Phase,
}

/// The tokens, the seconds and the context by the seconds of one phase.
#[derive(Default, Clone, Copy)]
pub(super) struct Phase {
    pub tokens: f64,
    pub seconds: f64,
    context: f64,
}

impl Phase {
    fn add(&mut self, other: Phase) {
        self.tokens += other.tokens;
        self.seconds += other.seconds;
        self.context += other.context;
    }

    /// The speed and the context, `None` with no work: never a speed of 0.
    fn figures(&self) -> Option<(f64, f64)> {
        (self.tokens > 0.0 && self.seconds > 0.0)
            .then(|| (self.tokens / self.seconds, self.context / self.seconds))
    }
}

/// The answers a side of a change needs for a figure.
const SIDE_ANSWERS_MIN: i64 = 20;

/// The sums of the answers of one stretch between two changes (SH10).
#[derive(Default, Clone, Copy)]
struct Side {
    sums: Sums,
    answers: i64,
}

/// What a mark says of one side: `null` when no sums are held, the count alone
/// with too few answers for a figure.
fn side(side: Option<Side>) -> Value {
    let Some(side) = side else {
        return Value::Null;
    };
    let figures = |phase: Phase| {
        phase
            .figures()
            .filter(|_| side.answers >= SIDE_ANSWERS_MIN)
            .map(|(rate, context)| json!({"rate": rate, "context": context}))
    };
    json!({
        "answers": side.answers,
        "prefill": figures(side.sums.prompt),
        "generation": figures(side.sums.generation),
    })
}

/// The sums of the series `id`, by the time of their mark.
fn spans(conn: &Connection, id: i64) -> rusqlite::Result<HashMap<i64, Side>> {
    conn.prepare(
        "SELECT at, prompt_tokens, prompt_s, prompt_ctx, gen_tokens, gen_s, gen_ctx, answers \
         FROM speed_spans WHERE series = ?1",
    )?
    .query_map([id], |r| {
        let phase = |first: usize| -> rusqlite::Result<Phase> {
            Ok(Phase {
                tokens: r.get(first)?,
                seconds: r.get(first + 1)?,
                context: r.get(first + 2)?,
            })
        };
        let sums = Sums {
            prompt: phase(1)?,
            generation: phase(4)?,
        };
        let answers = r.get(7)?;
        Ok((r.get(0)?, Side { sums, answers }))
    })?
    .collect()
}

fn open(dir: &Path) -> Option<Connection> {
    let conn =
        Connection::open_with_flags(dir.join(store::FILE), OpenFlags::SQLITE_OPEN_READ_WRITE)
            .ok()?;
    conn.busy_timeout(Duration::from_millis(store::BUSY_TIMEOUT_MS))
        .ok()?;
    Some(conn)
}

/// The series of `config`, or all of them, the one heard from last at the end.
fn series(conn: &Connection, config: Option<&str>) -> rusqlite::Result<Vec<Series>> {
    conn.prepare(
        "SELECT id, config, instance, engine, name, first, last FROM speed_series \
         WHERE ?1 IS NULL OR config = ?1 ORDER BY last, id",
    )?
    .query_map([config], |r| {
        Ok(Series {
            id: r.get(0)?,
            config: r.get(1)?,
            instance: r.get(2)?,
            engine: r.get(3)?,
            name: r.get(4)?,
            first: r.get(5)?,
            last: r.get(6)?,
        })
    })?
    .collect()
}

/// What `of`, the series of one configuration, say of it: the name and engine
/// of the one heard from last, and every instance.
fn head(of: &[&Series]) -> Option<Value> {
    let latest = of.last()?;
    let instances: BTreeSet<&str> = of.iter().map(|s| s.instance.as_str()).collect();
    Some(json!({
        "config": latest.config, "name": latest.name, "engine": latest.engine,
        "instances": instances,
    }))
}

/// The `Speeds` answer: `config`, of `instance` alone when given, over the
/// steps of the tier `tier` that end with the one `now_s` is in.
pub(super) fn speeds(
    dir: &Path,
    now_s: u64,
    range: &str,
    tier: usize,
    config: &str,
    instance: Option<&str>,
) -> Value {
    let step = TIERS[tier];
    let start = store::oldest_start(&step, now_s);
    let conn = open(dir);
    let entry = conn.as_ref().and_then(|conn| {
        configuration(conn, now_s, tier, start, config, instance)
            .ok()
            .flatten()
    });
    json!({
        "range": range, "step": step.step_s, "start": start,
        "configurations": entry.into_iter().collect::<Vec<_>>(),
        "unread": unread(conn.as_ref(), instance),
        "done": true,
    })
}

fn configuration(
    conn: &Connection,
    now_s: u64,
    tier: usize,
    start: u64,
    config: &str,
    instance: Option<&str>,
) -> rusqlite::Result<Option<Value>> {
    let all = series(conn, Some(config))?;
    let asked: Vec<&Series> = all
        .iter()
        .filter(|s| instance.is_none_or(|i| i == s.instance))
        .collect();
    let (Some(mut entry), false) = (head(&all.iter().collect::<Vec<_>>()), asked.is_empty()) else {
        return Ok(None);
    };
    let step = TIERS[tier];
    let mut places = vec![Sums::default(); step.steps as usize];
    let mut total = Sums::default();
    let mut untimed = 0;
    let mut read = conn.prepare(
        "SELECT start, prompt_tokens, prompt_s, prompt_ctx, gen_tokens, gen_s, gen_ctx, untimed \
         FROM speeds WHERE series = ?1 AND tier = ?2 AND start >= ?3 AND start <= ?4",
    )?;
    for one in &asked {
        let mut rows = read.query(params![one.id, tier as i64, start as i64, now_s as i64])?;
        while let Some(row) = rows.next()? {
            let at = (row.get::<_, i64>(0)? as u64).saturating_sub(start) / step.step_s;
            let phase = |first: usize| -> rusqlite::Result<Phase> {
                Ok(Phase {
                    tokens: row.get(first)?,
                    seconds: row.get(first + 1)?,
                    context: row.get(first + 2)?,
                })
            };
            let (prompt, generation) = (phase(1)?, phase(4)?);
            untimed += row.get::<_, i64>(7)?;
            total.prompt.add(prompt);
            total.generation.add(generation);
            if let Some(place) = places.get_mut(at as usize) {
                place.prompt.add(prompt);
                place.generation.add(generation);
            }
        }
    }
    let points = |phase: fn(&Sums) -> Phase| -> Vec<Value> {
        (0..)
            .zip(&places)
            .map(|(i, sums): (u64, _)| match phase(sums).figures() {
                Some((rate, context)) => {
                    json!({"t": start + i * step.step_s, "rate": rate, "context": context})
                }
                None => Value::Null,
            })
            .collect()
    };
    let average = |phase: Phase| {
        phase
            .figures()
            .map(|(rate, context)| json!({"rate": rate, "context": context}))
    };
    entry["untimed"] = json!(untimed);
    entry["average"] = json!({
        "prefill": average(total.prompt),
        "generation": average(total.generation),
    });
    entry["prefill"] = points(|sums| sums.prompt).into();
    entry["generation"] = points(|sums| sums.generation).into();
    // A store written before the marks has no table of them.
    entry["marks"] = marks(conn, &asked, start).unwrap_or_default().into();
    Ok(Some(entry))
}

/// The changes at or after `start`, newest first: each row against the one
/// before it of its series.
fn marks(conn: &Connection, of: &[&Series], start: u64) -> rusqlite::Result<Vec<Value>> {
    let mut read = conn.prepare(
        "SELECT at, engine_version, settings FROM speed_marks WHERE series = ?1 ORDER BY at",
    )?;
    let mut found: Vec<(u64, Value)> = Vec::new();
    for one in of {
        let rows = read.query_map([one.id], |r| {
            Ok((
                r.get::<_, i64>(0)? as u64,
                Values {
                    engine_version: r.get(1)?,
                    settings: r.get(2)?,
                },
            ))
        })?;
        // A store written before the sums has no table of them.
        let spans = spans(conn, one.id).unwrap_or_default();
        // The stretches between changes, and each mark with the one it opens.
        let mut stretches: Vec<Option<Side>> = vec![None];
        let mut opened: Vec<(u64, Value, usize)> = Vec::new();
        let mut before = Values::default();
        for row in rows {
            let (at, now) = row?;
            let changed = |was: &Option<String>, is: &Option<String>| was.is_some() && was != is;
            let version = changed(&before.engine_version, &now.engine_version);
            let settings = changed(&before.settings, &now.settings);
            if version || settings {
                stretches.push(None);
            }
            let stretch = stretches.len() - 1;
            if let Some(span) = spans.get(&(at as i64)) {
                let sum = stretches[stretch].get_or_insert_with(Side::default);
                sum.sums.prompt.add(span.sums.prompt);
                sum.sums.generation.add(span.sums.generation);
                sum.answers += span.answers;
            }
            let mut mark = |kind: &str, version: Option<&String>| {
                let mark = json!({"t": at, "instance": one.instance, "kind": kind,
                    "version": version});
                opened.push((at, mark, stretch));
            };
            if at >= start && version {
                mark("version", now.engine_version.as_ref());
            }
            if at >= start && settings {
                mark("settings", None);
            }
            before = now;
        }
        for (at, mut mark, stretch) in opened {
            mark["before"] = side(stretches[stretch - 1]);
            mark["after"] = side(stretches[stretch]);
            found.push((at, mark));
        }
    }
    found.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    Ok(found.into_iter().map(|(_, mark)| mark).collect())
}

/// The instances whose journals are not being read, or `instance` alone.
fn unread(conn: Option<&Connection>, instance: Option<&str>) -> Value {
    let saved = conn
        .and_then(|conn| store::saved(conn).ok())
        .unwrap_or_default();
    let unread = saved.runs.unread();
    let asked = unread
        .into_iter()
        .filter(|id| instance.is_none_or(|i| i == *id));
    json!(asked.collect::<Vec<_>>())
}

/// The `5m` answer (`ARCHITECTURE.md` (11)(e)): every configuration with a
/// point or named by the newest run of an instance, `config` alone when given,
/// with the points of `instance` alone when given.
pub(super) fn live(window: &Window, config: Option<&str>, instance: Option<&str>) -> Value {
    let named: Vec<_> = window.runs.named().collect();
    let mut all: BTreeSet<&str> = window.series.keys().map(|(c, _)| c.as_str()).collect();
    all.extend(named.iter().filter(|n| n.newest).map(|n| n.config));
    let configurations: Vec<Value> = all
        .into_iter()
        .filter(|id| config.is_none_or(|asked| asked == *id))
        .filter_map(|id| {
            let series: Vec<_> = window.series.iter().filter(|(k, _)| k.0 == id).collect();
            let of: Vec<_> = named.iter().filter(|n| n.config == id).collect();
            let newest = of.iter().filter(|n| n.newest);
            let current: BTreeSet<&str> = newest
                .clone()
                .filter(|n| n.speaks)
                .map(|n| n.instance)
                .collect();
            let mut instances: BTreeSet<&str> = newest.map(|n| n.instance).collect();
            instances.extend(series.iter().map(|(k, _)| k.1.as_str()));
            let asked = |i: &str| instance.is_none_or(|asked| asked == i);
            if instance
                .is_some_and(|i| !current.contains(i) && !series.iter().any(|(k, _)| k.1 == i))
            {
                return None;
            }
            // The launch line says it best; a configuration on the gateway's
            // lines alone has no launch.
            let latest = of.iter().max_by_key(|n| n.since_us);
            let (name, engine) = match latest {
                Some(n) => (n.name, n.engine),
                None => series.first().map(|(_, s)| (s.name.as_str(), s.engine))?,
            };
            let mut places = [Place::default(); PLACES];
            for (_, one) in series.iter().filter(|(k, _)| asked(&k.1)) {
                for (sum, place) in places.iter_mut().zip(&one.places) {
                    sum.prompt.add(place.prompt);
                    sum.generation.add(place.generation);
                }
            }
            let points = |phase: fn(&Place) -> Phase| -> Vec<Value> {
                (0..)
                    .zip(&places)
                    .map(|(i, place): (u64, _)| match phase(place).figures() {
                        Some((rate, _)) => {
                            let t = window.start + i * STEP_S;
                            json!({"t": t, "rate": rate, "context": null})
                        }
                        None => Value::Null,
                    })
                    .collect()
            };
            Some(json!({
                "config": id, "name": name, "engine": engine, "instances": instances,
                "current": current, "use": latest.and_then(|n| n.usage),
                "untimed": 0, "average": null, "marks": [],
                "prefill": points(|p| p.prompt), "generation": points(|p| p.generation),
            }))
        })
        .collect();
    let unread: Vec<&String> = window
        .unread
        .iter()
        .filter(|id| instance.is_none_or(|i| i == id.as_str()))
        .collect();
    json!({"range": "5m", "step": STEP_S, "start": window.start,
        "configurations": configurations, "unread": unread, "done": true})
}

/// The `SpeedsList` answer: each configuration the store holds, once.
pub(super) fn list(dir: &Path) -> Value {
    let conn = open(dir);
    let all = conn
        .as_ref()
        .and_then(|conn| series(conn, None).ok())
        .unwrap_or_default();
    let mut by_config: BTreeMap<&str, Vec<&Series>> = BTreeMap::new();
    for one in &all {
        by_config.entry(&one.config).or_default().push(one);
    }
    let configurations: Vec<Value> = by_config
        .into_values()
        .filter_map(|of| {
            let mut entry = head(&of)?;
            entry["first"] = json!(of.iter().map(|s| s.first).min());
            entry["last"] = json!(of.iter().map(|s| s.last).max());
            Some(entry)
        })
        .collect();
    json!({"configurations": configurations, "unread": unread(conn.as_ref(), None), "done": true})
}
