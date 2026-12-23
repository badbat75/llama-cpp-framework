//! LT1b: the parsing and the arithmetic of the tokens per second, with the
//! readings' times given, so no test waits. The bodies have the shape of
//! llama.cpp v1.2.0 `server_slot::to_json` without `prompt`/`generated`
//! (server-context.cpp) and of Strata 0.2.40 `metrics()` and `slots_view()`
//! (terminal/serve/server.py).

use std::time::{Duration, Instant};

use pai_core::speeds::Answer;
use serde_json::{json, Value};

use crate::metrics::Timings;
use crate::speed::{last, Chart, Meter, Reading, Sum};

type Rates = (Option<f64>, Option<f64>);

/// A slot of `/slots` serving `task`.
fn slot(id: u64, task: u64, read: u64, written: u64) -> Value {
    json!({"id": id, "n_ctx": 4096, "speculative": false, "is_processing": true,
        "id_task": task, "n_prompt_tokens": 9000, "n_prompt_tokens_processed": read,
        "n_prompt_tokens_cache": 700, "params": {},
        "next_token": [{"has_next_token": true, "has_new_line": false,
            "n_remain": -1, "n_decoded": written}]})
}

fn llama(slots: &[Value]) -> Option<Reading> {
    Reading::llama(json!(slots).to_string().as_bytes())
}

/// A slot of Strata's `live.slots`: `prompt_read` is null once it decodes.
fn strata_slot(slot: u64, prompt: u64, read: Option<u64>, written: u64) -> Value {
    json!({"slot": slot, "state": if read.is_some() { "reading" } else { "decoding" },
        "prompt_tokens": prompt, "prompt_read": read, "generated": written,
        "elapsed_s": 3.0, "tok_s": null})
}

fn strata_live(live: Value) -> Option<Reading> {
    let body = json!({"engine": {"model": "m"}, "live": live, "requests": []});
    Reading::strata(body.to_string().as_bytes())
}

fn strata(slots: Vec<Value>) -> Option<Reading> {
    strata_live(
        json!({"state": "generating", "queued": 0, "prompt_tokens": 9000,
        "prompt_read": null, "generated": 1, "parallel": 2, "slots": slots}),
    )
}

/// The rates after each of `readings`, taken at their milliseconds.
fn rates(readings: Vec<(u64, Option<Reading>)>) -> Vec<Rates> {
    let start = Instant::now();
    let mut meter = Meter::default();
    readings
        .into_iter()
        .map(|(ms, reading)| meter.add(start + Duration::from_millis(ms), reading))
        .collect()
}

fn near(got: Option<f64>, want: f64) -> bool {
    got.is_some_and(|got| (got - want).abs() < 1e-6)
}

fn answering(got: Rates, want: f64) {
    assert!(got.0.is_none() && near(got.1, want), "{got:?}, {want}");
}

fn reading(got: Rates, want: f64) {
    assert!(near(got.0, want) && got.1.is_none(), "{got:?}, {want}");
}

const NONE: Rates = (None, None);

#[test]
fn lt1b_llama_counts_the_answer_and_the_prompt_apart() {
    let got = rates(vec![
        (0, llama(&[slot(0, 1, 2048, 0)])),
        (2000, llama(&[slot(0, 1, 6144, 0)])),
    ]);
    assert_eq!(got[0], NONE);
    reading(got[1], 2048.0);
    let got = rates(vec![
        (0, llama(&[slot(0, 1, 9000, 10)])),
        (2000, llama(&[slot(0, 1, 9000, 90)])),
    ]);
    answering(got[1], 40.0);
}

#[test]
fn lt1b_strata_counts_the_answer_and_the_prompt_apart() {
    let got = rates(vec![
        (0, strata(vec![strata_slot(0, 9000, Some(1000), 0)])),
        (2000, strata(vec![strata_slot(0, 9000, Some(5000), 0)])),
    ]);
    reading(got[1], 2000.0);
    let got = rates(vec![
        (0, strata(vec![strata_slot(0, 9000, None, 10)])),
        (2000, strata(vec![strata_slot(0, 9000, None, 90)])),
    ]);
    answering(got[1], 40.0);
}

/// With every slot idle, or with none (no `slots` key), the request is in `live`.
#[test]
fn lt1b_strata_reads_live_when_no_slot_serves() {
    for slots in [
        Some(json!([{"slot": 0, "state": "idle", "held_tokens": 50}])),
        None,
    ] {
        let live = |written: u64| {
            let mut live = json!({"state": "generating", "prompt_tokens": 9000,
                "prompt_read": null, "generated": written});
            if let Some(slots) = &slots {
                live["slots"] = slots.clone();
            }
            strata_live(live)
        };
        let got = rates(vec![(0, live(10)), (2000, live(90))]);
        answering(got[1], 40.0);
    }
}

#[test]
fn lt1b_two_slots_add_up_and_one_reads_while_one_writes() {
    let both = |a, b| llama(&[slot(0, 1, 9000, a), slot(1, 2, 9000, b)]);
    let got = rates(vec![(0, both(10, 20)), (2000, both(90, 140))]);
    answering(got[1], 100.0);
    let mixed = |read, written| {
        strata(vec![
            strata_slot(0, 8000, Some(read), 0),
            strata_slot(1, 9000, None, written),
        ])
    };
    let got = rates(vec![(0, mixed(1000, 10)), (2000, mixed(3000, 90))]);
    assert!(
        near(got[1].0, 1000.0) && near(got[1].1, 40.0),
        "{:?}",
        got[1]
    );
}

/// Only the same request seen in both readings counts: another task (llama.cpp),
/// another prompt (Strata) or a counter gone back gives nothing, and the next
/// reading of that request counts again. An idle slot keeps its last task's
/// counters and counts for nothing.
#[test]
fn lt1b_another_request_in_the_slot_and_a_counter_gone_back_give_none() {
    let got = rates(vec![
        (0, llama(&[slot(0, 1, 100, 100)])),
        (2000, llama(&[slot(0, 2, 500, 500)])),
        (4000, llama(&[slot(0, 2, 500, 580)])),
    ]);
    assert_eq!(got[1], NONE, "a new task");
    assert!(near(got[2].1, 40.0), "{:?}", got[2]);
    let got = rates(vec![
        (0, llama(&[slot(0, 1, 500, 500)])),
        (2000, llama(&[slot(0, 1, 100, 100)])),
        (4000, llama(&[slot(0, 1, 100, 180)])),
    ]);
    assert_eq!(got[1], NONE, "a counter gone back");
    assert!(near(got[2].1, 40.0), "{:?}", got[2]);
    let got = rates(vec![
        (0, strata(vec![strata_slot(0, 8000, None, 100)])),
        (2000, strata(vec![strata_slot(0, 9000, None, 500)])),
        (4000, strata(vec![strata_slot(0, 9000, None, 580)])),
    ]);
    assert_eq!(got[1], NONE, "another prompt");
    assert!(near(got[2].1, 40.0), "{:?}", got[2]);
    let idle = |written| {
        let mut done = slot(1, 7, 9000, written);
        done["is_processing"] = json!(false);
        llama(&[slot(0, 1, 9000, written), done])
    };
    let got = rates(vec![(0, idle(10)), (2000, idle(90))]);
    answering(got[1], 40.0);
}

#[test]
fn lt1b_less_than_a_second_and_no_growth_are_no_figure() {
    let at = |written| llama(&[slot(0, 1, 9000, written)]);
    let got = rates(vec![(0, at(10)), (0, at(20))]);
    assert_eq!(got[1], NONE, "no time between the readings");
    let got = rates(vec![(0, at(10)), (900, at(30)), (2000, at(90))]);
    assert_eq!(got[1], NONE, "less than a second");
    assert!(near(got[2].1, 40.0), "{:?}", got[2]);
    let got = rates(vec![
        (0, at(10)),
        (2000, at(90)),
        (4000, at(90)),
        (6000, at(90)),
    ]);
    assert!(near(got[1].1, 40.0), "{:?}", got[1]);
    assert_eq!(got[3], NONE, "no growth is no figure, never 0");
}

/// The answer's window is the last 4 s; the prompt's, which grows a batch at a
/// time, the last 10 s.
#[test]
fn lt1b_the_answer_is_over_four_seconds_and_the_prompt_over_ten() {
    let at = |written| llama(&[slot(0, 1, 9000, written)]);
    let got = rates(vec![
        (0, at(0)),
        (1900, at(380)),
        (3800, at(418)),
        (5700, at(456)),
    ]);
    assert!(near(got[3].1, 20.0), "{:?}", got[3]);
    let at = |read| llama(&[slot(0, 1, read, 0)]);
    let got = rates(vec![
        (0, at(0)),
        (1900, at(1900)),
        (3800, at(1900)),
        (5700, at(1900)),
        (7600, at(3800)),
    ]);
    reading(got[4], 500.0);
}

#[test]
fn lt1b_a_failed_missing_or_strange_reading_gives_no_figure() {
    let good = || llama(&[slot(0, 1, 9000, 10)]);
    let mut got = rates(vec![
        (0, good()),
        (2000, llama(&[slot(0, 1, 9000, 90)])),
        (4000, None),
    ]);
    assert!(near(got[1].1, 40.0), "{:?}", got[1]);
    assert_eq!(got.pop(), Some(NONE), "a failed read");

    let strange: [&[u8]; 8] = [
        b"",
        b"not json",
        b"{}",
        b"[1,2]",
        b"[{\"is_processing\":true}]",
        b"{\"live\":null}",
        b"{\"live\":{\"slots\":\"x\",\"generated\":\"90\"}}",
        b"[{\"is_processing\":true,\"id_task\":1,\"n_prompt_tokens_processed\":-1,\"next_token\":[]}]",
    ];
    for body in strange {
        let text = String::from_utf8_lossy(body);
        for parsed in [Reading::llama(body), Reading::strata(body)] {
            let got = rates(vec![(0, good()), (2000, parsed)]);
            assert_eq!(got[1], NONE, "{text}");
        }
    }
}

/// The last answer's speed, from its `timings`: for 2 tokens or more, and never
/// over no time.
#[test]
fn lt1b_the_last_speed_comes_from_the_timings() {
    let timings = |prompt_n, prompt_ms, predicted_n, predicted_ms| Timings {
        prompt_n,
        prompt_ms,
        predicted_n,
        predicted_ms,
        ..Timings::default()
    };
    let (read, answer) = last(&timings(Some(800), Some(1000.0), Some(88), Some(2000.0)));
    assert!(
        near(read, 800.0) && near(answer, 44.0),
        "{read:?} {answer:?}"
    );
    let (read, answer) = last(&timings(Some(2), Some(4.0), Some(1), Some(0.8)));
    assert!(near(read, 500.0) && answer.is_none(), "{read:?} {answer:?}");
    assert_eq!(last(&timings(Some(8), Some(0.0), Some(8), None)), NONE);
    assert_eq!(last(&Timings::default()), NONE);
}

/// LT6a: a reading taken before Strata's `RESUME` says 0 read; the reused part
/// of the prompt then arriving at once was not read, so it gives no speed.
#[test]
fn lt6a_strata_a_reused_prompt_arriving_at_once_is_no_speed() {
    let at = |read| strata(vec![strata_slot(0, 30000, Some(read), 0)]);
    let got = rates(vec![(0, at(0)), (2000, at(20480)), (4000, at(24576))]);
    assert_eq!(got[1], NONE, "the reused part");
    reading(got[2], 2048.0);
}

// SH5 (ARCHITECTURE.md, "The history of the engines' speeds, and the live
// charts", (4)): the live points. Every time is given, so no test waits.

/// A multiple of the step, in Unix seconds.
const B: u64 = 1_800_000_000;

fn metered(readings: Vec<(u64, Option<Reading>)>) -> (Meter, Rates) {
    let start = Instant::now();
    let mut meter = Meter::default();
    let mut last = NONE;
    for (ms, reading) in readings {
        last = meter.add(start + Duration::from_millis(ms), reading);
    }
    (meter, last)
}

fn rate_of(sum: Option<Sum>) -> Option<f64> {
    sum.map(|(tokens, seconds)| tokens / seconds)
}

#[test]
fn sh5_two_requests_at_40_give_40_per_request_and_80_in_all() {
    let (meter, all) = metered(vec![
        (0, llama(&[slot(0, 1, 9000, 10), slot(1, 2, 9000, 10)])),
        (2000, llama(&[slot(0, 1, 9000, 90), slot(1, 2, 9000, 90)])),
    ]);
    assert!(near(all.1, 80.0), "the figure of (2b): {all:?}");
    let (prompt, generation) = meter.per_request();
    assert_eq!((prompt, generation), (None, Some((160.0, 4.0))));
}

#[test]
fn sh5_one_that_reads_beside_one_that_writes_gives_each_chart_its_own() {
    let (meter, _) = metered(vec![
        (0, llama(&[slot(0, 1, 1000, 0), slot(1, 2, 9000, 10)])),
        (2000, llama(&[slot(0, 1, 5000, 0), slot(1, 2, 9000, 90)])),
    ]);
    let (prompt, generation) = meter.per_request();
    assert_eq!(rate_of(prompt), Some(2000.0), "{prompt:?}");
    assert_eq!(rate_of(generation), Some(40.0), "{generation:?}");
}

#[test]
fn sh5_strata_slots_give_each_chart_its_own_per_request() {
    let (meter, _) = metered(vec![
        (
            0,
            strata(vec![
                strata_slot(0, 9000, Some(1000), 0),
                strata_slot(1, 800, None, 10),
            ]),
        ),
        (
            2000,
            strata(vec![
                strata_slot(0, 9000, Some(5000), 0),
                strata_slot(1, 800, None, 90),
            ]),
        ),
    ]);
    let (prompt, generation) = meter.per_request();
    assert_eq!(rate_of(prompt), Some(2000.0), "{prompt:?}");
    assert_eq!(rate_of(generation), Some(40.0), "{generation:?}");
}

/// A request that writes counts for no prompt, and the time before its first
/// token counts for no generation.
#[test]
fn sh5_a_reading_counts_only_in_its_own_phase() {
    let mut readings = vec![
        (0, llama(&[slot(0, 1, 1000, 0)])),
        (2000, llama(&[slot(0, 1, 3000, 0)])),
    ];
    let (meter, _) = metered(readings);
    assert_eq!(rate_of(meter.per_request().0), Some(1000.0));
    readings = vec![
        (0, llama(&[slot(0, 1, 1000, 0)])),
        (2000, llama(&[slot(0, 1, 3000, 0)])),
        (4000, llama(&[slot(0, 1, 3000, 20)])),
    ];
    let (meter, _) = metered(readings);
    assert_eq!(meter.per_request(), (None, None), "the first token alone");
    readings = vec![
        (0, llama(&[slot(0, 1, 1000, 0)])),
        (2000, llama(&[slot(0, 1, 3000, 0)])),
        (4000, llama(&[slot(0, 1, 3000, 20)])),
        (6000, llama(&[slot(0, 1, 3000, 100)])),
    ];
    let (meter, _) = metered(readings);
    assert_eq!(meter.per_request(), (None, Some((80.0, 2.0))));
}

#[test]
fn sh5_silence_is_no_figure_never_0() {
    let (meter, _) = metered(vec![
        (0, llama(&[slot(0, 1, 9000, 50)])),
        (2000, llama(&[slot(0, 1, 9000, 50)])),
    ]);
    assert_eq!(meter.per_request(), (None, None));
    let (meter, _) = metered(vec![(0, llama(&[slot(0, 1, 9000, 50)])), (2000, None)]);
    assert_eq!(meter.per_request(), (None, None), "a failed reading");
}

/// An answer of 1 s that ends at `end_s`: 100 tokens read and 20 written in
/// half a second each.
fn ended(end_s: u64) -> Answer {
    Answer {
        end_us: end_s * 1_000_000,
        ms: 1000,
        prompt_n: Some(100),
        prompt_ms: Some(500.0),
        cache_n: None,
        predicted_n: Some(21),
        predicted_ms: Some(500.0),
    }
}

/// The places that hold a figure, by their index.
fn held(points: &[Option<Sum>]) -> Vec<(usize, Sum)> {
    points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.map(|p| (i, p)))
        .collect()
}

#[test]
fn sh5_a_chart_has_60_places_each_silent_one_none() {
    let (prompt, generation) = Chart::default().points(B);
    assert_eq!((prompt.len(), generation.len()), (60, 60));
    assert_eq!((held(&prompt), held(&generation)), (vec![], vec![]));
}

#[test]
fn sh5_the_last_place_is_the_step_still_filling_and_old_steps_leave() {
    let mut chart = Chart::default();
    chart.live(B + 1, (None, Some((80.0, 2.0))));
    assert_eq!(held(&chart.points(B + 4).1), [(59, (80.0, 2.0))]);
    assert_eq!(held(&chart.points(B + 5).1), [(58, (80.0, 2.0))]);
    assert_eq!(held(&chart.points(B + 299).1), [(0, (80.0, 2.0))]);
    let (prompt, generation) = chart.points(B + 300);
    assert_eq!((prompt.len(), generation.len()), (60, 60));
    assert_eq!(held(&generation), []);
}

#[test]
fn sh5_the_last_live_reading_of_a_step_is_its_point() {
    let mut chart = Chart::default();
    chart.live(B, (None, Some((80.0, 2.0))));
    chart.live(B + 2, (Some((500.0, 1.0)), Some((30.0, 1.0))));
    let (prompt, generation) = chart.points(B + 3);
    assert_eq!(held(&prompt), [(59, (500.0, 1.0))]);
    assert_eq!(held(&generation), [(59, (30.0, 1.0))]);
}

#[test]
fn sh5_an_answer_of_1_s_fills_its_step_at_its_end() {
    let mut chart = Chart::default();
    chart.ended(&ended(B + 2));
    let (prompt, generation) = chart.points(B + 2);
    assert_eq!(held(&prompt), [(59, (100.0, 0.5))]);
    assert_eq!(held(&generation), [(59, (20.0, 0.5))]);
    chart.ended(&ended(B + 4));
    let (prompt, generation) = chart.points(B + 4);
    assert_eq!(held(&prompt), [(59, (200.0, 1.0))], "answers of a step add");
    assert_eq!(held(&generation), [(59, (40.0, 1.0))]);
}

#[test]
fn sh5_an_ended_answer_does_not_touch_a_live_reading() {
    let mut chart = Chart::default();
    // No figure is no live reading.
    chart.live(B, (None, None));
    chart.live(B + 1, (None, Some((80.0, 2.0))));
    chart.ended(&ended(B + 2));
    let (prompt, generation) = chart.points(B + 3);
    assert_eq!(held(&generation), [(59, (80.0, 2.0))]);
    assert_eq!(held(&prompt), [(59, (100.0, 0.5))], "each chart apart");
}

#[test]
fn sh5_a_live_reading_takes_the_place_an_answer_filled() {
    let mut chart = Chart::default();
    chart.ended(&ended(B + 1));
    chart.live(B + 2, (None, Some((80.0, 2.0))));
    chart.ended(&ended(B + 3));
    assert_eq!(held(&chart.points(B + 3).1), [(59, (80.0, 2.0))]);
}

#[test]
fn sh5_a_long_answer_is_spread_over_its_steps_but_the_live_ones() {
    let mut chart = Chart::default();
    chart.live(B + 1, (None, Some((7.0, 1.0))));
    chart.ended(&Answer {
        end_us: (B + 7) * 1_000_000,
        ms: 10_000,
        predicted_n: Some(101),
        predicted_ms: Some(10_000.0),
        ..Answer::default()
    });
    let got = held(&chart.points(B + 7).1);
    assert_eq!(
        got,
        [(57, (30.0, 3.0)), (58, (7.0, 1.0)), (59, (20.0, 2.0))]
    );
}

/// A clock set back leaves no step later than now to come back later.
#[test]
fn sh5_a_clock_set_back_drops_the_later_steps() {
    let mut chart = Chart::default();
    chart.live(B + 100, (Some((500.0, 1.0)), Some((80.0, 2.0))));
    chart.live(B, (None, Some((30.0, 1.0))));
    let (prompt, generation) = chart.points(B + 100);
    assert_eq!(held(&generation), [(39, (30.0, 1.0))]);
    assert_eq!(held(&prompt), []);
}

/// The clock set back and only an ended answer: the later steps go, so a later
/// answer adds onto none of their sums.
#[test]
fn sh5_an_answer_after_a_clock_set_back_drops_the_later_steps() {
    let mut chart = Chart::default();
    chart.live(B + 100, (None, Some((80.0, 2.0))));
    chart.ended(&ended(B + 105));
    chart.ended(&ended(B));
    assert_eq!(held(&chart.points(B + 105).1), [(37, (20.0, 0.5))]);
    chart.ended(&ended(B + 105));
    let (prompt, generation) = chart.points(B + 105);
    assert_eq!(held(&generation), [(37, (20.0, 0.5)), (58, (20.0, 0.5))]);
    assert_eq!(held(&prompt), [(37, (100.0, 0.5)), (58, (100.0, 0.5))]);
}

/// An answer that ends at the very start of the current step, its time all
/// before it, leaves that step's live reading.
#[test]
fn sh5_an_answer_that_ends_keeps_the_live_reading_of_the_current_step() {
    let mut chart = Chart::default();
    chart.live(B + 5, (None, Some((80.0, 2.0))));
    chart.ended(&ended(B + 5));
    let got = held(&chart.points(B + 5).1);
    assert_eq!(got, [(58, (20.0, 0.5)), (59, (80.0, 2.0))]);
}
