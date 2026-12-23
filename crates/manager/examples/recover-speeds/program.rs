//! The program. A journal line carries other people's data: only counts, sums,
//! ids and served names are printed, never a message.

use pai_core::speeds::{spread, Answer, Sums};
use pai_manager::observer::speeds::{fold_answer, NAME_MAX_CHARS};
use pai_manager::observer::store;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

const GATEWAY_UNIT: &str = "private-ai-gateway.service";
/// The store's folder on a node, unless `--store` names another.
const STORE_DIR: &str = "/var/lib/private-ai-observer";
/// The copy of the store as it was, beside it.
const BACKUP: &str = "metrics.db.before-sh9";
/// How far apart an engine's line and the gateway's line of one answer are.
const APART_US: u64 = 3_000_000;
/// How long the write waits for a store another holds.
const WRITE_WAIT: Duration = Duration::from_secs(5);

/// The lines of one unit's journal, as `journalctl -o json` prints them.
pub type Lines = Box<dyn Iterator<Item = String>>;

type Journal<'a> = dyn FnMut(&str, u64) -> std::io::Result<Lines> + 'a;
/// The lines dropped, by reason.
type Dropped = BTreeMap<String, u64>;

struct Tie {
    config: String,
    engine: &'static str,
    instance: String,
    from_s: u64,
    name: Option<String>,
}

struct Args {
    ties: Vec<Tie>,
    gateway_since: u64,
    write: bool,
}

/// An ended answer as an engine's journal says it.
struct Ran {
    at_us: u64,
    written: u64,
    said: Said,
}

enum Said {
    Llama {
        name: Option<String>,
        read: u64,
        read_ms: f64,
        written_ms: f64,
        /// The slot's tokens at the release.
        held: Option<u64>,
    },
    Strata {
        /// Tokens per second; None when the line says no usable one.
        speed: Option<f64>,
        cancelled: bool,
    },
}

/// A request line of the gateway.
struct Request {
    at_us: u64,
    written: u64,
    done: bool,
    has_config: bool,
    prompt: Option<u64>,
    ms: Option<u64>,
    name: Option<String>,
}

#[derive(Default)]
struct Gateway {
    /// By backend, oldest first.
    requests: HashMap<String, Vec<Request>>,
    /// The first line with `config`.
    cut_us: Option<u64>,
}

/// What goes into one series.
#[derive(Default)]
struct Found {
    engine: &'static str,
    name: String,
    first_s: u64,
    last_s: u64,
    sums: BTreeMap<(usize, u64), Sums>,
}

/// The report's figures of one configuration and day.
#[derive(Default)]
struct Day {
    total: Sums,
    hours: BTreeSet<u64>,
}

#[derive(Default)]
struct Recovered {
    series: BTreeMap<(String, String), Found>,
    days: BTreeMap<(String, u64), Day>,
    dropped: Dropped,
    /// The second of the first recorded answer: every recovered one is before.
    cut_s: u64,
}

fn drop_line(dropped: &mut Dropped, why: impl Into<String>) {
    *dropped.entry(why.into()).or_default() += 1;
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut ties: Vec<Tie> = Vec::new();
    let mut gateway_since = None;
    let mut write = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--write" => write = true,
            "--tie" => {
                let value = args.next().ok_or("--tie takes a value")?;
                let tie = parse_tie(value).ok_or_else(|| format!("not a tie: {value}"))?;
                let twice = ties.iter().any(|t| {
                    t.engine == tie.engine
                        && t.instance == tie.instance
                        && (t.name.is_none() || tie.name.is_none() || t.name == tie.name)
                });
                if twice {
                    return Err(format!("two ties take the same answers: {value}"));
                }
                ties.push(tie);
            }
            "--gateway-since" => {
                let value = args.next().and_then(|v| v.parse::<u64>().ok());
                let value = value.ok_or("--gateway-since takes Unix seconds")?;
                if gateway_since.replace(value).is_some() {
                    return Err("--gateway-since is given twice".into());
                }
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if ties.is_empty() {
        return Err("at least one --tie <config>,<engine>-<instance>,<from>[,<name>]".into());
    }
    Ok(Args {
        ties,
        gateway_since: gateway_since.ok_or("--gateway-since <Unix seconds> is required")?,
        write,
    })
}

fn parse_tie(value: &str) -> Option<Tie> {
    let mut parts = value.splitn(4, ',');
    let (config, backend, from) = (parts.next()?, parts.next()?, parts.next()?);
    let (engine, instance) = ["llama.cpp", "strata"]
        .into_iter()
        .find_map(|engine| Some((engine, backend.strip_prefix(engine)?.strip_prefix('-')?)))?;
    if !pai_core::ids::is_generated_id(config) || !pai_core::paths::valid_instance_id(instance) {
        return None;
    }
    Some(Tie {
        config: config.to_string(),
        engine,
        instance: instance.to_string(),
        from_s: from.parse().ok()?,
        name: parts.next().map(str::to_string),
    })
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= NAME_MAX_CHARS
        && !name.chars().any(char::is_control)
}

/// The time and message of each line of `unit`'s journal that is the unit's
/// own; the others are counted.
fn each_message(
    lines: Lines,
    unit: &str,
    dropped: &mut Dropped,
    mut take: impl FnMut(u64, &str, &mut Dropped),
) {
    for line in lines {
        let Ok(entry) = serde_json::from_str::<Value>(&line) else {
            drop_line(dropped, "journal line that is not JSON");
            continue;
        };
        if entry["_SYSTEMD_UNIT"] != unit {
            drop_line(dropped, "journal line of another unit");
            continue;
        }
        let at_us = entry["__REALTIME_TIMESTAMP"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok());
        match (at_us, entry["MESSAGE"].as_str()) {
            (Some(at_us), Some(message)) => take(at_us, message, dropped),
            _ => drop_line(dropped, "journal line with no time or no text"),
        }
    }
}

fn read_gateway(lines: Lines, dropped: &mut Dropped) -> Gateway {
    let mut found = Gateway::default();
    each_message(lines, GATEWAY_UNIT, dropped, |at_us, message, dropped| {
        let Ok(m) = serde_json::from_str::<Value>(message) else {
            drop_line(dropped, "gateway message that is not JSON");
            return;
        };
        if m["event"] != "request" {
            return;
        }
        let has_config = m["config"].is_string();
        if has_config {
            found.cut_us = Some(found.cut_us.map_or(at_us, |cut| cut.min(at_us)));
        }
        let (Some(backend), Some(written)) =
            (m["backend"].as_str(), m["completion_tokens"].as_u64())
        else {
            return;
        };
        found
            .requests
            .entry(backend.to_string())
            .or_default()
            .push(Request {
                at_us,
                written,
                done: m["outcome"] == "done",
                has_config,
                prompt: m["prompt_tokens"].as_u64(),
                ms: m["ms"].as_u64(),
                name: m["model"]
                    .as_str()
                    .filter(|n| valid_name(n))
                    .map(str::to_string),
            });
    });
    for requests in found.requests.values_mut() {
        requests.sort_by_key(|r| r.at_us);
    }
    found
}

/// The `<milliseconds> ms / <tokens> tokens` after the `=` of a timing.
fn timing(text: &str) -> Option<(f64, u64)> {
    let mut words = text.split_once('=')?.1.split_whitespace();
    let ms = words.next()?.parse().ok()?;
    let tokens = words.nth(2)?.parse().ok()?;
    Some((ms, tokens))
}

/// llama.cpp's router and its children: each child's served name by its port,
/// and the timings of each ended task.
#[derive(Default)]
struct Router {
    names: HashMap<u16, String>,
    /// By (port, task): the tokens read and the milliseconds.
    reading: HashMap<(u16, u64), (f64, u64)>,
    /// By (port, task): the answer waiting for its release.
    ended: HashMap<(u16, u64), usize>,
    ran: Vec<Ran>,
}

impl Router {
    fn line(&mut self, at_us: u64, message: &str, dropped: &mut Dropped) {
        if let Some((_, spawned)) = message.split_once("spawning server instance with name=") {
            if let Some((name, port)) = spawned.rsplit_once(" on port ") {
                if let Ok(port) = port.trim().parse::<u16>() {
                    self.reading.retain(|key, _| key.0 != port);
                    self.ended.retain(|key, _| key.0 != port);
                    if valid_name(name) {
                        self.names.insert(port, name.to_string());
                    } else {
                        self.names.remove(&port);
                    }
                }
            }
            return;
        }
        let timed = message.contains("slot print_timing:");
        if !timed && !message.contains("stop processing: n_tokens = ") {
            return;
        }
        let port = message
            .strip_prefix('[')
            .and_then(|m| m.split_once(']'))
            .and_then(|(port, _)| port.parse::<u16>().ok());
        let task = message.split_once("| task ").and_then(|(_, rest)| {
            let (task, rest) = rest.split_once(" |")?;
            Some((task.trim().parse::<u64>().ok()?, rest.trim_start()))
        });
        let (Some(port), Some((task, rest))) = (port, task) else {
            drop_line(dropped, "engine line with no port or task");
            return;
        };
        let key = (port, task);
        if !timed {
            let held = rest
                .split_once("n_tokens = ")
                .and_then(|(_, n)| n.split(',').next()?.trim().parse().ok());
            if let Some(Said::Llama { held: slot, .. }) = self
                .ended
                .remove(&key)
                .and_then(|i| self.ran.get_mut(i))
                .map(|ran| &mut ran.said)
            {
                *slot = held;
            }
        } else if rest.starts_with("prompt eval time") {
            match timing(rest) {
                Some(read) => drop(self.reading.insert(key, read)),
                None => drop_line(dropped, "engine timing that does not parse"),
            }
        } else if rest.starts_with("eval time") {
            let Some(((written_ms, written), (read_ms, read))) =
                timing(rest).zip(self.reading.remove(&key))
            else {
                drop_line(dropped, "engine timing that does not parse");
                return;
            };
            self.ended.insert(key, self.ran.len());
            self.ran.push(Ran {
                at_us,
                written,
                said: Said::Llama {
                    name: self.names.get(&port).cloned(),
                    read,
                    read_ms,
                    written_ms,
                    held: None,
                },
            });
        }
    }
}

/// `[strata] done: N tokens in S s (R tok/s) (<finish>, cancel=..)`.
fn strata_line(at_us: u64, message: &str) -> Option<Ran> {
    let done = message.strip_prefix("[strata] done: ")?;
    let written = done.split_once(" tokens in ")?.0.parse().ok()?;
    let speed = done
        .split_once('(')
        .and_then(|(_, rest)| rest.split_once(" tok/s)"))
        .and_then(|(speed, _)| speed.parse::<f64>().ok())
        .filter(|speed| speed.is_finite() && *speed > 0.0);
    Some(Ran {
        at_us,
        written,
        said: Said::Strata {
            speed,
            cancelled: !done.contains("cancel=False"),
        },
    })
}

fn read_engine(lines: Lines, engine: &str, unit: &str, dropped: &mut Dropped) -> Vec<Ran> {
    let mut router = Router::default();
    each_message(lines, unit, dropped, |at_us, message, dropped| {
        if engine != "strata" {
            router.line(at_us, message, dropped);
        } else if message.starts_with("[strata] done: ") {
            match strata_line(at_us, message) {
                Some(ran) => router.ran.push(ran),
                None => drop_line(dropped, "engine timing that does not parse"),
            }
        }
    });
    router.ran
}

/// For each answer of `ran`, how many gateway lines could be its own, and
/// the one when there is one and no other answer could be that line's.
fn match_up<'a>(ran: &[Ran], requests: &'a [Request]) -> Vec<(usize, Option<&'a Request>)> {
    let mut claims = vec![0u32; requests.len()];
    let candidates: Vec<Vec<usize>> = ran
        .iter()
        .map(|r| {
            let from = requests.partition_point(|q| q.at_us < r.at_us.saturating_sub(APART_US));
            let near: Vec<usize> = (from..requests.len())
                .take_while(|&i| requests[i].at_us <= r.at_us.saturating_add(APART_US))
                .filter(|&i| requests[i].written == r.written)
                .collect();
            near.iter().for_each(|&i| claims[i] += 1);
            near
        })
        .collect();
    candidates
        .iter()
        .map(|near| {
            let one = match near[..] {
                [i] if claims[i] == 1 => Some(&requests[i]),
                _ => None,
            };
            (near.len(), one)
        })
        .collect()
}

/// The answer to record and its served name, or why it is left out.
fn answer_of(
    ran: &Ran,
    near: usize,
    request: Option<&Request>,
    gateway_since_us: u64,
    cut_us: u64,
) -> Result<(Answer, String), &'static str> {
    if let Said::Llama { name: None, .. } = ran.said {
        return Err("child's served name not known");
    }
    match request {
        Some(q) if !q.done => return Err("cancelled or failed"),
        Some(q) if q.has_config => return Err("recorded by the observer"),
        Some(q) if q.at_us >= cut_us => return Err("after the cut"),
        Some(_) => {}
        None if near > 0 => return Err("not one to one with a gateway line"),
        None if ran.at_us >= gateway_since_us => return Err("no gateway line"),
        None => {}
    }
    let end_us = request.map_or(ran.at_us, |q| q.at_us);
    let (answer, name) = match &ran.said {
        Said::Llama {
            name,
            read,
            read_ms,
            written_ms,
            held,
        } => {
            let (cache_n, ms) = match request {
                Some(q) => (
                    q.prompt
                        .ok_or("gateway line with no prompt tokens")?
                        .saturating_sub(*read),
                    q.ms.ok_or("gateway line with no time")?,
                ),
                None => (
                    held.ok_or("no n_tokens before the gateway")?
                        .saturating_add(1)
                        .saturating_sub(ran.written)
                        .saturating_sub(*read),
                    (read_ms + written_ms) as u64,
                ),
            };
            let answer = Answer {
                end_us,
                ms,
                prompt_n: Some(*read),
                prompt_ms: Some(*read_ms),
                cache_n: Some(cache_n),
                predicted_n: Some(ran.written),
                predicted_ms: Some(*written_ms),
            };
            (answer, name.clone())
        }
        Said::Strata { speed, cancelled } => {
            if *cancelled {
                return Err("cancelled or failed");
            }
            let q = request.ok_or("Strata before the gateway, no context")?;
            let speed = speed.ok_or("Strata line with no speed")?;
            let answer = Answer {
                end_us,
                ms: q.ms.ok_or("gateway line with no time")?,
                prompt_n: Some(q.prompt.ok_or("gateway line with no prompt tokens")?),
                predicted_n: Some(ran.written),
                predicted_ms: Some(ran.written as f64 / speed * 1000.0),
                ..Answer::default()
            };
            (answer, q.name.clone())
        }
    };
    Ok((answer, name.ok_or("gateway line with no served name")?))
}

fn recover(args: &Args, journal: &mut Journal, now_s: u64) -> Result<Recovered, String> {
    let unread = |unit: &str, e: std::io::Error| format!("journal of {unit}: {e}");
    let mut out = Recovered::default();
    let lines = journal(GATEWAY_UNIT, args.gateway_since).map_err(|e| unread(GATEWAY_UNIT, e))?;
    let gateway = read_gateway(lines, &mut out.dropped);
    let cut_us = gateway
        .cut_us
        .ok_or("no gateway line with `config`: there is no cut")?;
    // In whole seconds: a recovered `first` is then always before a recorded
    // one, which is what says a series is already recovered.
    out.cut_s = cut_us / 1_000_000;
    let cut_us = out.cut_s * 1_000_000;
    let since = args.ties.iter().map(|t| t.from_s).min().unwrap_or(0);
    let instances: BTreeSet<(&str, &str)> = args
        .ties
        .iter()
        .map(|t| (t.engine, t.instance.as_str()))
        .collect();
    for (engine, instance) in instances {
        let unit = format!("{engine}@{instance}.service");
        let lines = journal(&unit, since).map_err(|e| unread(&unit, e))?;
        let mut ran = read_engine(lines, engine, &unit, &mut out.dropped);
        ran.sort_by_key(|r| r.at_us);
        let backend = format!("{engine}-{instance}");
        let requests = gateway
            .requests
            .get(&backend)
            .map_or(&[][..], Vec::as_slice);
        for (ran, (near, request)) in ran.iter().zip(match_up(&ran, requests)) {
            let since_us = args.gateway_since.saturating_mul(1_000_000);
            let (answer, name) = match answer_of(ran, near, request, since_us, cut_us) {
                Ok(found) => found,
                Err(why) => {
                    drop_line(&mut out.dropped, why);
                    continue;
                }
            };
            let end_s = answer.end_us / 1_000_000;
            let tie = args.ties.iter().find(|t| {
                t.engine == engine
                    && t.instance == instance
                    && t.name.as_ref().is_none_or(|n| *n == name)
                    && t.from_s <= end_s
            });
            let Some(tie) = tie else {
                drop_line(&mut out.dropped, format!("no tie: {backend} {name}"));
                continue;
            };
            let hours = spread(&answer, 3600);
            if hours.values().any(|s| s.untimed > 0) {
                drop_line(&mut out.dropped, "untimed");
                continue;
            }
            let day = out
                .days
                .entry((tie.config.clone(), end_s / 86_400))
                .or_default();
            for (hour, sums) in hours {
                day.hours.insert(hour);
                day.total += sums;
            }
            let series = out
                .series
                .entry((tie.config.clone(), instance.to_string()))
                .or_insert_with(|| Found {
                    first_s: end_s,
                    ..Found::default()
                });
            series.engine = tie.engine;
            series.first_s = series.first_s.min(end_s);
            if end_s >= series.last_s {
                series.last_s = end_s;
                series.name = name;
            }
            fold_answer(&mut series.sums, &answer, now_s);
        }
    }
    Ok(out)
}

/// `yyyy-mm-dd` of a day since the Unix epoch, in UTC.
fn date(day: u64) -> String {
    // Howard Hinnant's civil_from_days, years counted from 1 March.
    let z = day + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn report(found: &Recovered, out: &mut dyn Write) -> std::io::Result<()> {
    let speed = |tokens: f64, s: f64| {
        if s > 0.0 {
            format!("{:.1}", tokens / s)
        } else {
            "-".into()
        }
    };
    writeln!(
        out,
        "config    day (UTC)   answers     read  written  prefill t/s  gen t/s  hours"
    )?;
    for ((config, day), d) in &found.days {
        let t = &d.total;
        writeln!(
            out,
            "{config}  {}  {:7} {:8.0} {:8.0} {:>12} {:>8} {:6}",
            date(*day),
            t.answers,
            t.prompt_tokens,
            t.gen_tokens,
            speed(t.prompt_tokens, t.prompt_s),
            speed(t.gen_tokens, t.gen_s),
            d.hours.len(),
        )?;
    }
    writeln!(out, "left out:")?;
    for (why, n) in &found.dropped {
        writeln!(out, "{n:8}  {why}")?;
    }
    Ok(())
}

/// Every series in one transaction; the ones already recovered are skipped.
fn add_all(
    conn: &Connection,
    found: &Recovered,
    skipped: &mut Vec<String>,
) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    for ((config, instance), series) in &found.series {
        if series.sums.is_empty() {
            continue;
        }
        let first: Option<i64> = tx
            .query_row(
                "SELECT first FROM speed_series WHERE config = ?1 AND instance = ?2",
                [config, instance],
                |r| r.get(0),
            )
            .optional()?;
        if first.is_some_and(|first| first < found.cut_s as i64) {
            skipped.push(format!("{config} on {instance}"));
            continue;
        }
        let id: i64 = tx.query_row(
            "INSERT INTO speed_series (config, instance, engine, name, first, last) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (config, instance) DO UPDATE SET \
             first = min(first, excluded.first) RETURNING id",
            rusqlite::params![
                config,
                instance,
                series.engine,
                series.name,
                series.first_s as i64,
                series.last_s as i64,
            ],
            |r| r.get(0),
        )?;
        store::add_sums(&tx, id, &series.sums)?;
    }
    tx.commit()
}

fn open(dir: &Path, flags: OpenFlags) -> Result<Connection, String> {
    let conn = Connection::open_with_flags(dir.join(store::FILE), flags)
        .map_err(|e| format!("the store: {e}"))?;
    conn.busy_timeout(WRITE_WAIT)
        .map_err(|e| format!("the store: {e}"))?;
    if !store::is_current(&conn) {
        return Err("the store's tables are not today's, or it does not read".into());
    }
    Ok(conn)
}

/// The copy of the store as it was, then the sums. A failure removes the copy
/// this run made, so it can be run again.
fn write(dir: &Path, found: &Recovered, skipped: &mut Vec<String>) -> Result<(), String> {
    let conn = open(dir, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let copy = dir.join(BACKUP);
    if copy.exists() {
        return Err(format!("{} is already there", copy.display()));
    }
    let path = copy.to_str().ok_or("the store's path is not UTF-8")?;
    conn.execute("VACUUM INTO ?1", [path])
        .map_err(|e| format!("the copy: {e}"))
        .and_then(|_| add_all(&conn, found, skipped).map_err(|e| format!("the write: {e}")))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&copy);
        })
}

/// The program without the process: `args` without the program's name,
/// `store_dir` the folder of `metrics.db`, `journal` the lines of a unit since
/// a time in Unix seconds, `now_s` the wall time, `out` what is printed.
pub fn run(
    args: &[String],
    store_dir: &Path,
    journal: &mut dyn FnMut(&str, u64) -> std::io::Result<Lines>,
    now_s: u64,
    out: &mut dyn Write,
) -> Result<(), String> {
    let args = parse_args(args)?;
    // Refused before the journals are read.
    drop(open(store_dir, OpenFlags::SQLITE_OPEN_READ_ONLY)?);
    let found = recover(&args, journal, now_s)?;
    let printed = |e: std::io::Error| format!("the report: {e}");
    report(&found, out).map_err(printed)?;
    if !args.write {
        return writeln!(out, "dry run: nothing written").map_err(printed);
    }
    let mut skipped = Vec::new();
    write(store_dir, &found, &mut skipped)?;
    for series in &skipped {
        writeln!(out, "already recovered, skipped: {series}").map_err(printed)?;
    }
    writeln!(out, "written").map_err(printed)
}

/// `journalctl`'s lines, streamed. A read that fails ends the process: all the
/// journals are read before anything is written.
fn journalctl(unit: &str, since_s: u64) -> std::io::Result<Lines> {
    let mut child = Command::new("journalctl")
        .args(["-u", unit, "-o", "json"])
        .args(["--output-fields=MESSAGE,_SYSTEMD_UNIT", "--no-pager", "-q"])
        .arg(format!("--since=@{since_s}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("no output"))?;
    let mut lines = BufReader::new(stdout).split(b'\n');
    let unit = unit.to_string();
    Ok(Box::new(std::iter::from_fn(move || match lines.next() {
        Some(Ok(line)) => Some(String::from_utf8_lossy(&line).into_owned()),
        end => {
            if end.is_some() || !child.wait().is_ok_and(|status| status.success()) {
                eprintln!("journalctl of {unit} failed: nothing written");
                std::process::exit(1);
            }
            None
        }
    })))
}

pub fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut dir = PathBuf::from(STORE_DIR);
    if let Some(at) = args.iter().position(|a| a == "--store") {
        if at + 1 >= args.len() {
            eprintln!("--store takes a folder");
            std::process::exit(2);
        }
        dir = PathBuf::from(args.remove(at + 1));
        args.remove(at);
    }
    let now_s = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut out = std::io::stdout();
    if let Err(why) = run(&args, &dir, &mut journalctl, now_s, &mut out) {
        eprintln!("{why}");
        std::process::exit(1);
    }
}
