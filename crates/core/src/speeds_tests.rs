//! SH3: the steps and the spread (ARCHITECTURE.md, "The history of the engines'
//! speeds, and the live charts", (3) and (6)).

use super::*;

/// 10:00:00 UTC of a day.
const T: u64 = 1_800_007_200;

fn answer() -> Answer {
    Answer {
        end_us: (T + 12) * 1_000_000,
        ms: 13_000,
        prompt_n: Some(900),
        prompt_ms: Some(3000.0),
        cache_n: Some(100),
        predicted_n: Some(101),
        predicted_ms: Some(10_000.0),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn sh3_the_tiers_are_the_nodes_five_and_a_year_of_days() {
    let got: Vec<(u64, u64)> = TIERS.iter().map(|t| (t.step_s, t.steps)).collect();
    assert_eq!(
        got,
        [
            (5, 720),
            (20, 720),
            (120, 720),
            (900, 672),
            (3600, 720),
            (86_400, 366)
        ]
    );
}

/// Reading from 09:59:59 to 10:00:02, writing from 10:00:02 to 10:00:12.
#[test]
fn sh3_an_answer_is_spread_over_the_time_it_took() {
    let got = spread(&answer(), 5);
    let starts: Vec<u64> = got.keys().copied().collect();
    assert_eq!(starts, [T - 5, T, T + 5, T + 10]);
    let want = [
        // prompt_tokens, prompt_s, gen_tokens, gen_s, prompt_ctx, gen_ctx
        [300.0, 1.0, 0.0, 0.0, 1000.0, 0.0],
        [600.0, 2.0, 30.0, 3.0, 2000.0, 3000.0],
        [0.0, 0.0, 50.0, 5.0, 0.0, 5000.0],
        [0.0, 0.0, 20.0, 2.0, 0.0, 2000.0],
    ];
    for ((start, s), w) in got.iter().zip(want) {
        let g = [
            s.prompt_tokens,
            s.prompt_s,
            s.gen_tokens,
            s.gen_s,
            s.prompt_ctx,
            s.gen_ctx,
        ];
        assert!(
            g.iter().zip(w).all(|(a, b)| near(*a, b)),
            "step {start}: {g:?}, not {w:?}"
        );
    }
    // Whole, to the step of its end.
    let whole: Vec<(f64, u64, u64)> = got
        .values()
        .map(|s| (s.cached_tokens, s.answers, s.untimed))
        .collect();
    assert_eq!(
        whole,
        [(0.0, 0, 0), (0.0, 0, 0), (0.0, 0, 0), (100.0, 1, 0)]
    );
}

fn total(a: &Answer) -> Sums {
    let mut got = spread(a, 86_400).into_values();
    let one = got.next().unwrap_or_default();
    assert_eq!(got.next(), None);
    one
}

/// Both times together past the request's own `ms` by more than 1 s: the
/// answer is counted, and none of its figures.
#[test]
fn sh3_times_longer_than_the_request_are_untimed() {
    let at_the_bound = total(&Answer {
        ms: 12_000,
        ..answer()
    });
    assert_eq!((at_the_bound.answers, at_the_bound.untimed), (1, 0));
    let past = total(&Answer {
        ms: 11_999,
        ..answer()
    });
    assert_eq!(
        past,
        Sums {
            untimed: 1,
            ..Sums::default()
        }
    );
}

#[test]
fn sh3_an_answer_without_timings_is_untimed_at_its_end() {
    let got = spread(
        &Answer {
            end_us: (T + 12) * 1_000_000,
            ms: 50,
            ..Answer::default()
        },
        5,
    );
    let untimed = Sums {
        untimed: 1,
        ..Sums::default()
    };
    assert_eq!(got.into_iter().collect::<Vec<_>>(), [(T + 10, untimed)]);
}

/// Lines of llama.cpp's `server-context.cpp`, `server-models.cpp` and
/// `server-common.h` that hold what the parser looks for.
const LLAMA_SOURCE: &str = r#"
SLT_INF(*this, "stop processing: n_tokens = %d, truncated = %d\n", prompt.n_tokens(), truncated);
"prompt eval time = %10.2f ms / %5d tokens (%8.2f ms per token, %8.2f tokens per second)\n",
"       eval time = %10.2f ms / %5d tokens (%8.2f ms per token, %8.2f tokens per second)\n",
void print_timings() const {
SLT_INF(*this, "prompt processing, n_tokens = %6d, progress = %.2f, t = %6.2f s / %.2f tokens per second\n",
SLT_INF(*this, "n_gen = %6d, tg = %6.2f t/s, tg_3s = %6.2f t/s\n", (int) stats.n_gen, n_gen_second, n_gen_second_win);
#define SLT_INF(slot, fmt, ...) LOG_INF("slot %12.*s: id %2d | task %d | " fmt, 12, __func__, (slot).id, ((slot).task ? (slot).task->id : -1), __VA_ARGS__)
LOG("[%5d] %s", c.port, line.c_str()); // forward log
SRV_INF("spawning server instance with name=%s on port %d\n", inst.meta.name.c_str(), inst.meta.port);
"#;

#[test]
fn sh11b_the_texts_the_parser_needs_are_one_list_found_in_the_source() {
    for need in [
        "stop processing: n_tokens = ",
        "prompt eval time = ",
        "eval time = ",
        "spawning server instance with name=",
        " on port ",
        "| task ",
        "[%5d] %s",
        "prompt processing, n_tokens = ",
        "n_gen = ",
        "tg = ",
    ] {
        assert!(
            LLAMA_SPEED_TEXTS.iter().any(|t| t.contains(need)),
            "not listed: {need:?} in {LLAMA_SPEED_TEXTS:?}"
        );
    }
    for text in LLAMA_SPEED_TEXTS {
        assert!(LLAMA_SOURCE.contains(text), "not in the source: {text:?}");
    }
}
