//! The warm-up is bounded by silence, not by the whole answer; a repetition keeps
//! the whole-request deadline `live_timeout`, which grows with its output cap.
//! Bug (2026-12-06): a hung llama-server held the warm-up request for ~10 minutes
//! (the whole-request deadline, which the warm-up discarded).

use super::{live_timeout, warm_up_outcome};
use crate::http;
use std::time::Duration;

/// The warm-up's bound is the model's load, so a silent engine fails the leg: the
/// report names the idle bound in seconds, filled (no `{0}` left).
#[test]
fn warm_up_silence_fails_the_leg_with_the_idle_seconds() {
    let got = warm_up_outcome(Err(http::Failure::TimedOut), Duration::from_secs(600));
    match got {
        Err(msg) => assert!(
            msg.contains("600") && !msg.contains("{0}"),
            "the report must name the idle bound in seconds, got {msg:?}"
        ),
        Ok(()) => panic!("a silent warm-up must fail the leg, got Ok"),
    }
}

/// Any other warm-up failure (an unreachable engine, a refused connection) is
/// discarded as before: the first repetition reports it about the real request.
#[test]
fn warm_up_other_failure_is_discarded() {
    let got = warm_up_outcome(
        Err(http::Failure::Other("connection refused".into())),
        Duration::from_secs(600),
    );
    assert_eq!(
        got,
        Ok(()),
        "a warm-up error other than silence is discarded"
    );
}

/// A warm-up answer is discarded whatever its status: the router's refusal of the
/// warm-up is reported by the first real repetition, not by the warm-up.
#[test]
fn warm_up_answer_is_discarded_whatever_its_status() {
    let answer = http::Response {
        status: 500,
        body: "no such model".into(),
    };
    let got = warm_up_outcome(Ok(answer), Duration::from_secs(600));
    assert_eq!(got, Ok(()), "a warm-up answer that is not 200 is discarded");
}

/// A repetition's whole-request deadline grows with its output cap, so a cap set
/// high to let the model stop on its own is not cut by the clock.
#[test]
fn repetition_deadline_grows_with_max_tokens() {
    let small = crate::bench::Plan {
        max_tokens: 1_024,
        ..crate::bench::Plan::default()
    };
    let large = crate::bench::Plan {
        max_tokens: 4_096,
        ..crate::bench::Plan::default()
    };
    assert!(
        live_timeout(&large) > live_timeout(&small),
        "a larger output cap must allow a longer request: {:?} vs {:?}",
        live_timeout(&large),
        live_timeout(&small)
    );
}
