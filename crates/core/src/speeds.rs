//! SH3 (ARCHITECTURE.md, "The history of the engines' speeds, and the live
//! charts", (3) and (6)): the history's steps and the sums of one answer
//! spread over the time it took.

use std::collections::BTreeMap;

#[cfg(test)]
#[path = "speeds_tests.rs"]
mod tests;

/// One grain of the history: a step's seconds and how many are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub step_s: u64,
    pub steps: u64,
}

/// The history's tiers, the finest first.
pub const TIERS: &[Step] = &[
    step(5, 720),
    step(20, 720),
    step(120, 720),
    step(900, 672),
    step(3600, 720),
    step(86_400, 366),
];

const fn step(step_s: u64, steps: u64) -> Step {
    Step { step_s, steps }
}

/// What llama.cpp's router prints for a child, before the served name.
pub const LLAMA_SPAWN: &str = "spawning server instance with name=";
/// Between the served name and the port on that line.
pub const LLAMA_SPAWN_PORT: &str = " on port ";
/// What a slot's line says before its task's number.
pub const LLAMA_TASK: &str = "| task ";
/// The time and tokens of an answer's reading.
pub const LLAMA_PROMPT: &str = "prompt eval time = ";
/// The time and tokens of an answer's writing.
pub const LLAMA_EVAL: &str = "eval time = ";
/// The end of an answer, before the tokens the slot holds.
pub const LLAMA_STOP: &str = "stop processing: n_tokens = ";
/// A reading under way, before the tokens read so far.
pub const LLAMA_READING: &str = "prompt processing, n_tokens = ";
/// Before the seconds of that reading.
pub const LLAMA_READING_S: &str = ", t = ";
/// A writing under way, before the tokens written so far.
pub const LLAMA_WRITING: &str = "n_gen = ";
/// Before the tokens per second of that writing.
pub const LLAMA_WRITING_RATE: &str = "tg = ";
/// The router's form of a child's line, its port first.
pub const LLAMA_FORWARD: &str = "[%5d] %s";

/// The fixed texts of llama.cpp's log that the speeds are read from, as its
/// server's source writes them (`ARCHITECTURE.md` (11)(f)1).
pub const LLAMA_SPEED_TEXTS: &[&str] = &[
    LLAMA_SPAWN,
    LLAMA_SPAWN_PORT,
    LLAMA_TASK,
    LLAMA_PROMPT,
    LLAMA_EVAL,
    LLAMA_STOP,
    LLAMA_READING,
    LLAMA_READING_S,
    LLAMA_WRITING,
    LLAMA_WRITING_RATE,
    LLAMA_FORWARD,
];

/// Past these an answer's figures are no engine's: no such request exists.
const TOKENS_MAX: u64 = 10_000_000;
const TIME_MAX_MS: f64 = 86_400_000.0;
/// How far the two phases together may go past the request's own time.
const SLACK_MS: f64 = 1000.0;

/// One good answer: when its line was written, the request's own time and the
/// engine's timings.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Answer {
    pub end_us: u64,
    pub ms: u64,
    pub prompt_n: Option<u64>,
    pub prompt_ms: Option<f64>,
    pub cache_n: Option<u64>,
    pub predicted_n: Option<u64>,
    pub predicted_ms: Option<f64>,
}

/// What one step of one series holds.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sums {
    pub prompt_tokens: f64,
    pub prompt_s: f64,
    pub cached_tokens: f64,
    pub gen_tokens: f64,
    pub gen_s: f64,
    pub prompt_ctx: f64,
    pub gen_ctx: f64,
    pub answers: u64,
    pub untimed: u64,
}

impl std::ops::AddAssign for Sums {
    fn add_assign(&mut self, o: Sums) {
        self.prompt_tokens += o.prompt_tokens;
        self.prompt_s += o.prompt_s;
        self.cached_tokens += o.cached_tokens;
        self.gen_tokens += o.gen_tokens;
        self.gen_s += o.gen_s;
        self.prompt_ctx += o.prompt_ctx;
        self.gen_ctx += o.gen_ctx;
        self.answers += o.answers;
        self.untimed += o.untimed;
    }
}

/// `add(start of the step, share of the phase, seconds of it)` for each step of
/// `step_s` the phase from `from_us` to `to_us` overlaps; a phase of no length
/// is whole in the step it is at.
pub fn overlap(from_us: u64, to_us: u64, step_s: u64, mut add: impl FnMut(u64, f64, f64)) {
    let step_us = step_s * 1_000_000;
    let start_of = |us: u64| us / step_us * step_s;
    if to_us <= from_us {
        add(start_of(from_us), 1.0, 0.0);
        return;
    }
    let mut at = from_us;
    while at < to_us {
        let next = ((at / step_us + 1) * step_us).min(to_us);
        let part = (next - at) as f64;
        add(start_of(at), part / (to_us - from_us) as f64, part / 1e6);
        at = next;
    }
}

/// The sums of `answer` by the start (Unix seconds) of each step of `step_s`
/// it touches. It ends with generation, reading before that, each shared among
/// the steps by overlap; the cached tokens and the count go to the step of its
/// end. An answer with no phase, or with figures no request could have, is
/// untimed there and adds nothing else.
pub fn spread(answer: &Answer, step_s: u64) -> BTreeMap<u64, Sums> {
    let time = |ms: Option<f64>| ms.filter(|ms| ms.is_finite() && *ms >= 0.0);
    let (prompt_ms, predicted_ms) = (time(answer.prompt_ms), time(answer.predicted_ms));
    let both = prompt_ms.unwrap_or(0.0) + predicted_ms.unwrap_or(0.0);
    let prompt = answer.prompt_n.zip(prompt_ms);
    let generation = answer.predicted_n.zip(predicted_ms);
    let absurd = [answer.prompt_n, answer.cache_n, answer.predicted_n]
        .iter()
        .any(|n| n.is_some_and(|n| n > TOKENS_MAX))
        || [Some(answer.ms as f64), prompt_ms, predicted_ms]
            .iter()
            .any(|ms| ms.is_some_and(|ms| ms > TIME_MAX_MS));

    let step_us = step_s * 1_000_000;
    let start_of = |us: u64| us / step_us * step_s;
    let mut out: BTreeMap<u64, Sums> = BTreeMap::new();
    let end = out.entry(start_of(answer.end_us)).or_default();
    if absurd || both > answer.ms as f64 + SLACK_MS || (prompt.is_none() && generation.is_none()) {
        end.untimed = 1;
        return out;
    }
    end.answers = 1;
    end.cached_tokens = answer.cache_n.unwrap_or(0) as f64;

    let context = (answer.prompt_n.unwrap_or(0) + answer.cache_n.unwrap_or(0)) as f64;
    let gen_from = answer
        .end_us
        .saturating_sub((predicted_ms.unwrap_or(0.0) * 1000.0) as u64);
    let prompt_from = gen_from.saturating_sub((prompt_ms.unwrap_or(0.0) * 1000.0) as u64);
    let mut share = |from: u64, to: u64, add: &dyn Fn(&mut Sums, f64, f64)| {
        overlap(from, to, step_s, |start, part, secs| {
            add(out.entry(start).or_default(), part, secs);
        });
    };
    if let Some((tokens, _)) = prompt {
        share(prompt_from, gen_from, &|s, part, secs| {
            s.prompt_tokens += tokens as f64 * part;
            s.prompt_s += secs;
            s.prompt_ctx += context * secs;
        });
    }
    if let Some((tokens, _)) = generation {
        // The first token is the reading's, as in the gateway's metrics.
        let tokens = tokens.saturating_sub(1) as f64;
        share(gen_from, answer.end_us, &|s, part, secs| {
            s.gen_tokens += tokens * part;
            s.gen_s += secs;
            s.gen_ctx += context * secs;
        });
    }
    out
}
