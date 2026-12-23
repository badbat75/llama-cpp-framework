//! GW6b: the `Switcher`'s table (ARCHITECTURE.md "Switching engines").
//!
//! The interface the tests need:
//! - `Switcher::new(now)`: the manager's own start. `now` is a monotonic `Duration`.
//! - `step(now, node, slots)`: the thread's second. `Node::members` gives each instance
//!   (backend `name`, `group`, `gateway_start`, `rekeying`, `profiles`, unit `state`);
//!   `Node::start` and `stop` only ask. `Slots::is_processing` is `/slots`.
//! - `report(now, {session, epoch, wanted, in_flight, queued}, node) -> {epoch, closed, verdicts}`:
//!   the verb; `verdicts` holds one `Ready`, `Wait` or `Refused{key, retry_after}` per
//!   wanted profile.
//! - `person_stopped(name)`: the manager's Stop verb tells the switcher.
//!
//! Only a marked member with model profiles is ever stopped (GW6d): any other one that is up
//! blocks the switch, and the want is refused. A marked ungrouped instance starts, stopping
//! nothing. The members are closed only once idle, and the close is confirmed within 5 s or
//! reopened.
//!
//! - a wanted profile no eligible instance serves is `refused` `engine-not-startable`;
//! - a multi-member stop that fails in part starts nothing but the members it stopped.
//!
//! Pinned where the design is silent (do nothing):
//! - a member already activating, an unreadable node and an epoch from the future
//!   start, stop and end nothing;
//! - after a person's Stop of the target, a want that never ended starts nothing again.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use super::*;

/// The manager's start, away from zero so "from its own start" is not "from zero".
const T0: u64 = 5000;

fn at(t: u64) -> Duration {
    Duration::from_secs(T0 + t)
}

#[derive(Default)]
struct Fake {
    members: Vec<Member>,
    calls: Vec<String>,
    refuse: BTreeSet<String>,
    unreadable: Cell<bool>,
}

impl Node for Fake {
    fn members(&self) -> Result<Vec<Member>, ServiceError> {
        if self.unreadable.get() {
            return Err(ServiceError("unreadable".into()));
        }
        Ok(self.members.clone())
    }
    fn start(&mut self, name: &str) -> Result<(), ServiceError> {
        self.ask("start", name, UnitState::Activating)
    }
    fn stop(&mut self, name: &str) -> Result<(), ServiceError> {
        self.ask("stop", name, UnitState::Deactivating)
    }
}

impl Fake {
    fn ask(&mut self, verb: &str, name: &str, state: UnitState) -> Result<(), ServiceError> {
        let call = format!("{verb} {name}");
        self.calls.push(call.clone());
        if self.refuse.contains(&call) {
            return Err(ServiceError("refused".into()));
        }
        self.set(name, state);
        Ok(())
    }
    fn set(&mut self, name: &str, state: UnitState) {
        for m in self.members.iter_mut().filter(|m| m.name == name) {
            m.state = state;
        }
    }
}

#[derive(Default)]
/// The engines processing, and those not asked.
struct Busy(BTreeSet<String>, BTreeSet<String>);

impl Slots for Busy {
    fn is_processing(&self, name: &str) -> Option<bool> {
        (!self.1.contains(name)).then(|| self.0.contains(name))
    }
}

/// A marked, stopped member of group `llms` serving `profile`.
fn member(name: &str, profile: &str) -> Member {
    Member {
        name: name.into(),
        group: Some("llms".into()),
        gateway_start: true,
        rekeying: false,
        profiles: vec![profile.into()],
        state: UnitState::Inactive,
    }
}

fn running(name: &str, profile: &str) -> Member {
    Member {
        state: UnitState::Active,
        ..member(name, profile)
    }
}

struct Rig {
    sw: Switcher,
    node: Fake,
    slots: Busy,
    /// The epoch last answered to each session.
    epochs: BTreeMap<String, u64>,
    /// The epoch `g` last reported, which `peek` repeats.
    reported: u64,
}

impl Rig {
    fn new(members: Vec<Member>) -> Self {
        Rig {
            sw: Switcher::new(at(0)),
            node: Fake {
                members,
                ..Fake::default()
            },
            slots: Busy::default(),
            epochs: BTreeMap::new(),
            reported: 0,
        }
    }

    /// `a` runs and serves `small`; `b` is stopped and serves `big`.
    fn pair() -> Self {
        Rig::new(vec![running("a", "small"), member("b", "big")])
    }

    fn send(&mut self, t: u64, report: Report) -> Answer {
        self.sw.report(at(t), &report, &self.node)
    }

    fn sync(&mut self, t: u64, session: &str, wanted: &[&str], flying: &[(&str, u64)]) -> Answer {
        let report = Report {
            session: session.into(),
            epoch: self.epochs.get(session).copied().unwrap_or(0),
            wanted: wanted
                .iter()
                .map(|p| Want {
                    profile: (*p).into(),
                    key_id: Some("k1".into()),
                })
                .collect(),
            in_flight: flying.iter().map(|(n, c)| ((*n).into(), *c)).collect(),
            queued: 0,
            idle: BTreeMap::new(),
        };
        if session == "g" {
            self.reported = report.epoch;
        }
        let answer = self.send(t, report);
        self.epochs.insert(session.into(), answer.epoch);
        answer
    }

    fn step(&mut self, t: u64) {
        self.sw.step(at(t), &mut self.node, &self.slots);
    }

    /// Each second of `from..=to`: one sync of session `g`, then one step.
    fn run(&mut self, from: u64, to: u64, wanted: &[&str]) {
        for t in from..=to {
            self.sync(t, "g", wanted, &[]);
            self.step(t);
        }
    }

    /// Past the stay with `big` wanted: `a` is closed, `g` has not yet reported it.
    fn draining() -> Self {
        let mut r = Rig::pair();
        r.run(0, 121, &["big"]);
        assert_eq!(r.peek(121).closed, ["a"], "draining");
        assert_eq!(r.calls(), [""; 0]);
        r
    }

    /// Reads the answer: `g` wants `big` and repeats the epoch it last reported, so
    /// looking never confirms a new one.
    fn peek(&mut self, t: u64) -> Answer {
        let report = Report {
            session: "g".into(),
            epoch: self.reported,
            wanted: vec![Want {
                profile: "big".into(),
                key_id: None,
            }],
            in_flight: BTreeMap::new(),
            queued: 0,
            idle: BTreeMap::new(),
        };
        self.send(t, report)
    }

    /// Drained, `a` stopped, `b` asked to start at second 123.
    fn starting() -> Self {
        let mut r = Rig::draining();
        r.run(122, 122, &["big"]);
        r.node.set("a", UnitState::Inactive);
        r.run(123, 123, &["big"]);
        assert_eq!(r.calls(), ["stop a", "start b"]);
        r
    }

    fn calls(&self) -> &[String] {
        &self.node.calls
    }
}

fn verdict(answer: &Answer, profile: &str) -> Verdict {
    answer
        .verdicts
        .iter()
        .find(|(p, _)| p == profile)
        .unwrap_or_else(|| panic!("no verdict for {profile}: {answer:?}"))
        .1
}

fn assert_refused(answer: &Answer, profile: &str, want: &str) {
    match verdict(answer, profile) {
        Verdict::Refused { key, retry_after } => {
            assert_eq!(key, want);
            assert!(retry_after > 0, "a Retry-After");
        }
        other => panic!("{profile}: {other:?}, not refused {want}"),
    }
}

// Idle

#[test]
fn gw6b_idle_a_served_profile_is_ready_and_switches_nothing() {
    // `c` serves `small` too and is stopped: a running server is preferred.
    let mut r = Rig::new(vec![running("a", "small"), member("c", "small")]);
    r.run(0, 200, &["small"]);
    let answer = r.sync(201, "g", &["small"], &[]);
    assert_eq!(verdict(&answer, "small"), Verdict::Ready);
    assert!(answer.closed.is_empty());
    assert_eq!(r.calls(), [""; 0]);
}

#[test]
fn gw6b_idle_the_mark_decides_who_starts_and_the_group_who_stops() {
    let target = |edit: fn(&mut Member)| {
        let mut b = member("b", "big");
        edit(&mut b);
        vec![running("a", "small"), b]
    };
    let with = |extra: Member| vec![running("a", "small"), member("b", "big"), extra];
    let unmarked_running = Member {
        gateway_start: false,
        ..running("d", "other")
    };
    let starting_by_hand = Member {
        state: UnitState::Activating,
        ..member("d", "other")
    };
    type Row<'a> = (&'a str, Vec<Member>, &'a [&'a str]);
    let table: [Row; 7] = [
        ("unmarked target", target(|b| b.gateway_start = false), &[]),
        ("ungrouped target", target(|b| b.group = None), &["start b"]),
        ("target being re-keyed", target(|b| b.rekeying = true), &[]),
        ("no instance serves it", target(|b| b.profiles.clear()), &[]),
        ("unmarked running member", with(unmarked_running), &[]),
        ("a member starting by hand", with(starting_by_hand), &[]),
        ("eligible", target(|_| ()), &["stop a"]),
    ];
    for (row, members, expected) in table {
        let mut r = Rig::new(members);
        r.run(0, 200, &["big"]);
        let mut calls = r.calls().to_vec();
        calls.sort();
        assert_eq!(calls, expected, "{row}");
    }
}

#[test]
fn gw6b_idle_a_profile_no_eligible_instance_serves_is_refused() {
    type Edit = fn(&mut Member);
    let table: [(&str, Edit); 3] = [
        ("unmarked", |b| b.gateway_start = false),
        ("being re-keyed", |b| b.rekeying = true),
        ("served by none", |b| b.profiles.clear()),
    ];
    for (row, edit) in table {
        let mut b = member("b", "big");
        edit(&mut b);
        let mut r = Rig::new(vec![running("a", "small"), b]);
        r.run(0, 2, &["big"]);
        let answer = r.sync(3, "g", &["big", "small"], &[]);
        assert_eq!(verdict(&answer, "small"), Verdict::Ready, "{row}");
        assert_refused(&answer, "big", "engine-not-startable");
        assert_eq!(r.calls(), [""; 0], "{row}");
    }
}

#[test]
fn gw6b_an_ungrouped_or_other_group_instance_is_never_stopped() {
    let ungrouped = Member {
        group: None,
        ..running("c", "embed")
    };
    let other = Member {
        group: Some("rerank".into()),
        ..running("d", "rank")
    };
    let mut r = Rig::new(vec![
        running("a", "small"),
        member("b", "big"),
        ungrouped,
        other,
    ]);
    r.run(0, 130, &["big"]);
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_an_unreadable_node_starts_and_stops_nothing() {
    let mut r = Rig::draining();
    r.node.unreadable.set(true);
    r.run(122, 140, &["big"]);
    assert_eq!(r.calls(), [""; 0]);
    r.node.unreadable.set(false);
    r.run(141, 146, &["big"]);
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_nothing_to_stop_starts_at_once_and_is_ready_when_active() {
    let mut r = Rig::new(vec![member("a", "small"), member("b", "big")]);
    r.run(0, 3, &["big"]);
    assert_eq!(r.calls(), ["start b"]);
    assert_eq!(
        verdict(&r.sync(4, "g", &["big"], &[]), "big"),
        Verdict::Wait
    );
    r.node.set("b", UnitState::Active);
    r.step(4);
    assert_eq!(
        verdict(&r.sync(5, "g", &["big"], &[]), "big"),
        Verdict::Ready
    );
    assert_eq!(r.calls(), ["start b"]);
}

#[test]
fn gw6b_the_stay_counts_from_the_managers_start_or_the_first_sight_of_active() {
    let mut r = Rig::pair();
    r.run(0, 119, &["big"]);
    assert!(r.peek(119).closed.is_empty(), "inside the stay");
    r.run(120, 121, &["big"]);
    assert_eq!(r.peek(121).closed, ["a"]);

    let mut r = Rig::new(vec![member("a", "small"), member("b", "big")]);
    r.run(0, 49, &[]);
    r.node.set("a", UnitState::Active);
    r.run(50, 169, &["big"]);
    assert!(r.peek(169).closed.is_empty(), "active for 119 s");
    r.run(170, 171, &["big"]);
    assert_eq!(r.peek(171).closed, ["a"]);
}

// Which target

#[test]
fn gw6b_the_profile_wanted_longest_by_the_managers_clock_wins() {
    let node = || vec![member("a", "alpha"), member("z", "zeta")];
    // `zeta` first; `alpha` later, though listed first.
    let mut r = Rig::new(node());
    r.sync(1, "g", &["zeta"], &[]);
    r.sync(2, "g", &["alpha", "zeta"], &[]);
    r.step(2);
    assert_eq!(r.calls(), ["start z"]);
    // A want that ended and came back is young again.
    let mut r = Rig::new(node());
    r.sync(1, "g", &["zeta"], &[]);
    r.sync(2, "g", &["alpha"], &[]);
    r.sync(3, "g", &["alpha", "zeta"], &[]);
    r.step(3);
    assert_eq!(r.calls(), ["start a"]);
}

#[test]
fn gw6b_among_instances_the_fewest_stops_then_the_lowest_id() {
    let other = |name: &str| Member {
        group: Some("other".into()),
        ..member(name, "big")
    };
    let mut r = Rig::new(vec![
        running("a", "small"),
        member("b", "big"),
        other("d"),
        other("c"),
    ]);
    r.run(0, 2, &["big"]);
    assert_eq!(r.calls(), ["start c"]);
}

#[test]
fn gw6b_one_switch_at_a_time() {
    let other = Member {
        group: Some("other".into()),
        ..member("c", "rank")
    };
    let mut r = Rig::new(vec![member("a", "small"), member("b", "big"), other]);
    r.run(0, 0, &["big"]);
    r.run(1, 5, &["big", "rank"]);
    assert_eq!(r.calls(), ["start b"]);
    let answer = r.sync(6, "g", &["big", "rank"], &[]);
    assert_eq!(verdict(&answer, "rank"), Verdict::Wait);
    r.node.set("b", UnitState::Active);
    r.run(6, 8, &["big", "rank"]);
    assert_eq!(r.calls(), ["start b", "start c"]);
}

// Closing

#[test]
fn gw6b_draining_closes_the_members_and_raises_the_epoch() {
    let mut r = Rig::pair();
    let before = r.sync(0, "g", &["big"], &[]).epoch;
    r.run(1, 121, &["big"]);
    let answer = r.sync(122, "g", &["big", "small"], &[("a", 1)]);
    assert_eq!(answer.closed, ["a"]);
    assert!(answer.epoch > before, "{answer:?}");
    assert_eq!(verdict(&answer, "big"), Verdict::Wait);
    assert_eq!(
        verdict(&answer, "small"),
        Verdict::Wait,
        "closed is not ready"
    );
}

#[test]
fn gw6b_closing_stops_only_on_the_epoch_it_raised() {
    let mut r = Rig::draining();
    let new = r.peek(121).epoch;
    let report = |epoch: u64| Report {
        session: "g".into(),
        epoch,
        wanted: vec![Want {
            profile: "big".into(),
            key_id: None,
        }],
        in_flight: BTreeMap::new(),
        queued: 0,
        idle: BTreeMap::new(),
    };
    for (t, (row, epoch)) in (122..).zip([("an old epoch", new - 1), ("never answered", new + 5)]) {
        r.send(t, report(epoch));
        r.step(t);
        assert_eq!(r.calls(), [""; 0], "{row}");
    }
    r.send(124, report(new));
    r.step(124);
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_closing_reopens_after_5_s_without_confirmation_and_costs_nothing() {
    // Closed at second 120; `peek` keeps repeating the old epoch.
    let mut r = Rig::draining();
    for t in 122..=124 {
        r.peek(t);
        r.step(t);
    }
    assert_eq!(r.peek(124).closed, ["a"], "under 5 s");
    r.step(125);
    let answer = r.peek(125);
    assert!(answer.closed.is_empty(), "5 s: {answer:?}");
    assert_eq!(verdict(&answer, "big"), Verdict::Wait);
    // The next idle second closes again.
    r.step(126);
    assert_eq!(r.peek(126).closed, ["a"]);
    r.run(127, 129, &["big"]);
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_closing_reopens_for_a_request_that_slipped_in_and_serves_it_first() {
    let table: [(&str, u64, bool, &[&str]); 4] = [
        ("one in flight", 1, false, &["big"]),
        ("a nonsense count", u64::MAX, false, &["big"]),
        ("`/slots` busy", 0, true, &["big"]),
        ("held for the closed member", 0, false, &["big", "small"]),
    ];
    for (row, flying, busy, wanted) in table {
        let mut r = Rig::draining();
        if busy {
            r.slots.0.insert("a".into());
        }
        // This report confirms the new epoch.
        r.sync(122, "g", wanted, &[("a", flying)]);
        r.step(122);
        assert_eq!(r.calls(), [""; 0], "{row}");
        let answer = r.peek(122);
        assert!(answer.closed.is_empty(), "{row}: {answer:?}");
        // Served: no work there any more, and it is closed and stopped again.
        r.slots.0.clear();
        r.run(123, 126, &["big"]);
        assert_eq!(r.calls(), ["stop a"], "{row}: no penalty");
    }
}

#[test]
fn gw6b_a_silent_sessions_in_flight_counts_until_it_is_gone_after_15_s() {
    let mut r = Rig::draining();
    // `h` holds a request on `a`, wants nothing, and is last heard at 122.
    r.sync(122, "h", &[], &[("a", 1)]);
    r.run(122, 136, &["big"]);
    assert_eq!(r.calls(), [""; 0], "silent for 14 s");
    assert!(r.peek(136).closed.is_empty(), "work there: open");
    r.run(137, 141, &["big"]);
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_closing_reopens_when_no_one_wants_the_target() {
    let mut r = Rig::draining();
    r.sync(122, "g", &[], &[]);
    r.step(122);
    assert!(r.sync(123, "g", &[], &[]).closed.is_empty());
    r.run(123, 130, &[]);
    assert_eq!(r.calls(), [""; 0]);
}

#[test]
fn gw6b_idle_any_work_keeps_the_engine_open_and_the_want_waiting() {
    type Row<'a> = (&'a str, &'a [&'a str], u64, u64, bool);
    let table: [Row; 4] = [
        ("in flight", &["big"], 1, 0, false),
        ("in flight at another gateway", &["big"], 0, 1, false),
        ("`/slots` of a direct client", &["big"], 0, 0, true),
        ("a want `a` serves", &["big", "small"], 0, 0, false),
    ];
    for (row, wanted, own, other, busy) in table {
        let mut r = Rig::pair();
        if busy {
            r.slots.0.insert("a".into());
        }
        // Past the 15 min a request waits: the manager sets no bound.
        for t in 0..=1000 {
            r.sync(t, "h", &[], &[("a", other)]);
            let answer = r.sync(t, "g", wanted, &[("a", own)]);
            assert!(answer.closed.is_empty(), "{row} at {t}: {answer:?}");
            assert_eq!(verdict(&answer, "big"), Verdict::Wait, "{row} at {t}");
            r.step(t);
        }
        assert_eq!(r.calls(), [""; 0], "{row}");
        // The first idle second closes, then stops.
        r.slots.0.clear();
        r.sync(1001, "h", &[], &[]);
        r.sync(1001, "g", &["big"], &[]);
        r.step(1001);
        assert_eq!(r.peek(1001).closed, ["a"], "{row}");
        // Every live session confirms the close, `h` too.
        for t in 1002..=1003 {
            r.sync(t, "h", &[], &[]);
            r.run(t, t, &["big"]);
        }
        assert_eq!(r.calls(), ["stop a"], "{row}");
    }
}

#[test]
fn gw6b_a_queued_request_is_work_for_every_member() {
    let mut r = Rig::draining();
    let send = |r: &mut Rig, t: u64, queued: u64| {
        let report = Report {
            session: "g".into(),
            epoch: r.epochs["g"],
            wanted: vec![Want {
                profile: "big".into(),
                key_id: None,
            }],
            in_flight: BTreeMap::new(),
            queued,
            idle: BTreeMap::new(),
        };
        let answer = r.send(t, report);
        r.epochs.insert("g".into(), answer.epoch);
        r.step(t);
        answer
    };
    // It confirms the close and reopens it.
    send(&mut r, 122, 1);
    for t in 123..=400 {
        let queued = if t == 200 { u64::MAX } else { 1 };
        let answer = send(&mut r, t, queued);
        assert!(answer.closed.is_empty(), "at {t}: {answer:?}");
    }
    assert_eq!(r.calls(), [""; 0]);
    for t in 401..=403 {
        send(&mut r, t, 0);
    }
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_a_member_that_cannot_be_asked_for_again_blocks_and_refuses_at_once() {
    let d = |state: UnitState, edit: fn(&mut Member)| {
        let mut d = Member {
            state,
            ..member("d", "other")
        };
        edit(&mut d);
        vec![running("a", "small"), member("b", "big"), d]
    };
    let table: [(&str, Vec<Member>); 3] = [
        (
            "unmarked",
            d(UnitState::Active, |m| m.gateway_start = false),
        ),
        (
            "no model profile",
            d(UnitState::Active, |m| m.profiles.clear()),
        ),
        (
            "unmarked and on its way up",
            d(UnitState::Activating, |m| m.gateway_start = false),
        ),
    ];
    for (row, members) in table {
        let mut r = Rig::new(members);
        let answer = r.sync(1, "g", &["big"], &[]);
        assert_eq!(
            verdict(&answer, "big"),
            Verdict::Refused {
                key: "engine-not-startable",
                retry_after: 30
            },
            "{row}"
        );
        r.run(2, 200, &["big"]);
        assert!(r.peek(200).closed.is_empty(), "{row}");
        assert_eq!(r.calls(), [""; 0], "{row}: nothing is stopped");
    }
}

#[test]
fn gw6b_a_member_on_its_way_down_or_being_re_keyed_only_delays() {
    for row in ["unmarked, going down", "being re-keyed"] {
        let mut d = running("d", "other");
        if row == "being re-keyed" {
            d.rekeying = true;
        } else {
            d.gateway_start = false;
            d.state = UnitState::Deactivating;
        }
        let mut r = Rig::new(vec![running("a", "small"), member("b", "big"), d]);
        r.run(0, 200, &["big"]);
        assert_eq!(r.calls(), [""; 0], "{row}");
        let answer = r.sync(201, "g", &["big"], &[]);
        assert_eq!(verdict(&answer, "big"), Verdict::Wait, "{row}");
        r.node.members[2].rekeying = false;
        if row != "being re-keyed" {
            r.node.set("d", UnitState::Inactive);
        }
        r.run(202, 206, &["big"]);
        assert!(r.calls().contains(&"stop a".to_string()), "{row}");
    }
}

#[test]
fn gw6b_a_blocked_instance_leaves_another_group_to_serve_the_want() {
    let blocker = Member {
        gateway_start: false,
        ..running("d", "other")
    };
    let elsewhere = Member {
        group: Some("free".into()),
        ..member("c", "big")
    };
    let mut r = Rig::new(vec![member("b", "big"), blocker, elsewhere]);
    let answer = r.sync(1, "g", &["big"], &[]);
    assert_eq!(verdict(&answer, "big"), Verdict::Wait);
    r.step(1);
    assert_eq!(r.calls(), ["start c"]);
}

#[test]
fn gw6b_the_older_want_on_a_group_wins_the_idle_second() {
    let mut r = Rig::new(vec![
        running("a", "small"),
        member("c", "rank"),
        member("b", "big"),
    ]);
    r.slots.0.insert("a".into());
    r.run(0, 130, &["big"]);
    r.run(131, 200, &["big", "rank"]);
    r.slots.0.clear();
    r.run(201, 203, &["big", "rank"]);
    r.node.set("a", UnitState::Inactive);
    r.run(204, 204, &["big", "rank"]);
    assert_eq!(r.calls(), ["stop a", "start b"]);
}

#[test]
fn gw6b_a_want_waiting_for_idle_does_not_hold_up_one_with_nothing_to_stop() {
    let free = Member {
        group: Some("other".into()),
        ..member("c", "rank")
    };
    let mut r = Rig::new(vec![running("a", "small"), member("b", "big"), free]);
    r.slots.0.insert("a".into());
    r.run(0, 130, &["big"]);
    r.run(131, 133, &["big", "rank"]);
    assert_eq!(r.calls(), ["start c"]);
}

#[test]
fn gw6b_a_member_that_lost_its_turn_comes_back_at_the_others_first_idle() {
    for row in ["one manager", "a manager restarted in between"] {
        let mut r = Rig::starting();
        r.node.set("a", UnitState::Inactive);
        r.node.set("b", UnitState::Active);
        r.run(124, 124, &["big"]);
        if row != "one manager" {
            r.sw = Switcher::new(at(125));
        }
        r.slots.0.insert("b".into());
        for t in 125..=400 {
            let answer = r.sync(t, "g", &["small"], &[]);
            assert!(answer.closed.is_empty(), "{row} at {t}: {answer:?}");
            assert_eq!(verdict(&answer, "small"), Verdict::Wait, "{row} at {t}");
            r.step(t);
        }
        r.slots.0.clear();
        r.run(401, 403, &["small"]);
        r.node.set("b", UnitState::Inactive);
        r.run(404, 404, &["small"]);
        assert_eq!(r.calls()[2..], ["stop b", "start a"], "{row}");
    }
}

#[test]
fn gw6b_a_mark_removed_before_the_stop_reopens_and_refuses() {
    for (row, who) in [("the member's", 0), ("the target's", 1)] {
        let mut r = Rig::draining();
        r.node.members[who].gateway_start = false;
        r.run(122, 130, &["big"]);
        let answer = r.peek(130);
        assert!(answer.closed.is_empty(), "{row}: {answer:?}");
        assert_refused(&answer, "big", "engine-not-startable");
        assert_eq!(r.calls(), [""; 0], "{row}");
    }
}

#[test]
fn gw6b_a_members_mark_removed_after_the_stop_is_asked_lets_the_switch_complete() {
    for (row, end, calls) in [
        ("good", UnitState::Active, &["stop a", "start b"][..]),
        (
            "failed",
            UnitState::Failed,
            &["stop a", "start b", "stop b", "start a"][..],
        ),
    ] {
        let mut r = Rig::draining();
        r.run(122, 122, &["big"]);
        r.node.members[0].gateway_start = false;
        r.node.set("a", UnitState::Inactive);
        r.run(123, 123, &["big"]);
        r.node.set("b", end);
        r.run(124, 124, &["big"]);
        if end == UnitState::Failed {
            r.node.set("b", UnitState::Inactive);
        }
        r.run(125, 400, &["big"]);
        assert_eq!(r.calls(), calls, "{row}");
    }
}

#[test]
fn gw6b_a_targets_mark_removed_after_the_stop_is_asked_brings_the_member_back() {
    let mut r = Rig::draining();
    r.run(122, 122, &["big"]);
    r.node.members[1].gateway_start = false;
    r.node.set("a", UnitState::Inactive);
    r.run(123, 130, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start a"]);
}

#[test]
fn gw6b_a_target_moved_to_another_group_stops_no_member_it_did_not_close() {
    let other = || Member {
        group: Some("other".into()),
        ..running("d", "rank")
    };
    let members = || vec![running("a", "small"), member("b", "big"), other()];

    // During the close: `d` gets a close of its own before its stop.
    let mut r = Rig::new(members());
    r.run(0, 121, &["big"]);
    assert_eq!(r.peek(121).closed, ["a"]);
    r.node.members[1].group = Some("other".into());
    r.run(122, 122, &["big"]);
    assert_eq!(r.calls(), [""; 0], "`d` was never closed");
    r.step(123);
    assert_eq!(r.peek(123).closed, ["d"]);
    r.run(124, 126, &["big"]);
    assert_eq!(r.calls(), ["stop d"]);

    // During the stops: the switch ends, and the target is not started beside `d`.
    let mut r = Rig::new(members());
    r.run(0, 122, &["big"]);
    r.node.members[1].group = Some("other".into());
    r.node.set("a", UnitState::Inactive);
    r.run(123, 123, &["big"]);
    assert_eq!(r.calls(), ["stop a"]);
}

// Stopping

#[test]
fn gw6b_stopping_starts_the_target_only_when_the_others_are_inactive() {
    let mut r = Rig::draining();
    r.run(122, 130, &["big"]);
    assert_eq!(r.calls(), ["stop a"], "still deactivating");
    assert_eq!(r.peek(130).closed, ["a"]);
    // A unit that ends failed is stopped too.
    r.node.set("a", UnitState::Failed);
    r.run(131, 132, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b"]);
}

#[test]
fn gw6b_stopping_completes_the_switch_though_no_one_wants_it_any_more() {
    let mut r = Rig::draining();
    r.run(122, 122, &["big"]);
    r.run(123, 140, &[]);
    r.node.set("a", UnitState::Inactive);
    r.run(141, 142, &[]);
    assert_eq!(r.calls(), ["stop a", "start b"]);
}

#[test]
fn gw6b_stopping_fails_when_a_member_is_still_up_after_340_s() {
    let mut r = Rig::draining();
    r.run(122, 460, &["big"]);
    assert_eq!(verdict(&r.peek(460), "big"), Verdict::Wait, "under 340 s");
    r.run(461, 464, &["big"]);
    assert_refused(&r.peek(464), "big", "engine-failed");
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_stopping_fails_when_the_stop_cannot_be_asked() {
    let mut r = Rig::draining();
    r.node.refuse.insert("stop a".into());
    r.sync(122, "g", &["big"], &[]);
    r.step(122);
    let answer = r.sync(123, "g", &["big"], &[]);
    assert_refused(&answer, "big", "engine-failed");
    assert!(answer.closed.is_empty(), "{answer:?}");
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_stopping_that_fails_in_part_starts_again_only_what_it_stopped() {
    for row in ["a stop refused", "a member still up after 340 s"] {
        let other = running("d", "other");
        let mut r = Rig::new(vec![running("a", "small"), member("b", "big"), other]);
        if row == "a stop refused" {
            r.node.refuse.insert("stop d".into());
        }
        r.run(0, 122, &["big"]);
        assert_eq!(r.calls()[..2], ["stop a", "stop d"], "{row}");
        r.node.set("a", UnitState::Inactive);
        // The waiters leave: the switch still ends, and nothing asks for another.
        r.run(123, 480, &[]);
        assert_eq!(r.calls(), ["stop a", "stop d", "start a"], "{row}");
    }
}

#[test]
fn gw6b_stopping_that_fails_in_part_refuses_the_target() {
    let other = running("d", "other");
    let mut r = Rig::new(vec![running("a", "small"), member("b", "big"), other]);
    r.node.refuse.insert("stop d".into());
    r.run(0, 121, &["big"]);
    r.sync(122, "g", &["big"], &[]);
    r.step(122);
    assert_refused(&r.sync(123, "g", &["big"], &[]), "big", "engine-failed");
}

#[test]
fn gw6b_a_want_still_held_after_a_failed_stop_starts_and_stops_nothing() {
    for row in ["the stop cannot be asked", "still up after 340 s"] {
        let mut r = Rig::draining();
        if row == "the stop cannot be asked" {
            r.node.refuse.insert("stop a".into());
        }
        r.run(122, 465, &["big"]);
        // The member runs on, past its stay and the cooling, with the same want held.
        r.node.set("a", UnitState::Active);
        r.run(466, 1100, &["big"]);
        assert_eq!(r.calls(), ["stop a"], "{row}");
        let answer = r.sync(1101, "g", &["big"], &[]);
        assert_refused(&answer, "big", "engine-failed");
        assert!(answer.closed.is_empty(), "{row}: {answer:?}");
        // The want ends; a new one is tried.
        r.run(1102, 1103, &[]);
        r.run(1104, 1110, &["big"]);
        assert_eq!(r.calls(), ["stop a", "stop a"], "{row}");
    }
}

#[test]
fn gw6b_a_member_a_person_stopped_is_not_started_again() {
    for row in ["while stopping", "while starting", "while restoring"] {
        let other = running("d", "other");
        let mut r = Rig::new(vec![running("a", "small"), member("b", "big"), other]);
        let stop_a = |r: &mut Rig, now: &str| {
            if row == now {
                r.sw.person_stopped("a");
            }
        };
        r.run(0, 122, &["big"]);
        stop_a(&mut r, "while stopping");
        r.node.set("a", UnitState::Inactive);
        r.node.set("d", UnitState::Inactive);
        r.run(123, 123, &["big"]);
        stop_a(&mut r, "while starting");
        r.node.set("b", UnitState::Failed);
        r.run(124, 124, &["big"]);
        stop_a(&mut r, "while restoring");
        r.node.set("b", UnitState::Inactive);
        r.run(125, 130, &["big"]);
        let calls = ["stop a", "stop d", "start b", "stop b", "start d"];
        assert_eq!(r.calls(), calls, "{row}");
    }
}

/// `a` and `d` run, both asked to stop for `b` at second 122.
fn stopping_two() -> Rig {
    let other = running("d", "other");
    let mut r = Rig::new(vec![running("a", "small"), member("b", "big"), other]);
    r.run(0, 122, &["big"]);
    assert_eq!(r.calls(), ["stop a", "stop d"]);
    r
}

#[test]
fn gw6b_a_member_down_after_the_switch_gave_up_is_started_as_soon_as_it_is_down() {
    let mut r = stopping_two();
    r.run(123, 500, &[]);
    assert_eq!(r.calls(), ["stop a", "stop d"], "both still going down");
    r.node.set("a", UnitState::Inactive);
    r.run(501, 502, &[]);
    assert_eq!(r.calls()[2..], ["start a"], "while d is still up");
    r.node.set("d", UnitState::Inactive);
    r.run(700, 705, &[]);
    assert_eq!(r.calls()[2..], ["start a", "start d"]);
}

#[test]
fn gw6b_a_late_member_is_waited_for_340_s_and_no_longer() {
    let mut r = stopping_two();
    // The switch gives up at 462.
    r.run(123, 790, &[]);
    r.node.set("a", UnitState::Inactive);
    r.run(791, 792, &[]);
    assert_eq!(r.calls()[2..], ["start a"], "330 s later");
    r.run(793, 810, &[]);
    r.node.set("d", UnitState::Inactive);
    r.run(811, 830, &[]);
    assert_eq!(r.calls()[2..], ["start a"], "past 340 s more");
}

#[test]
fn gw6b_a_member_asked_to_stop_before_a_refused_one_is_waited_for_too() {
    let other = running("d", "other");
    let mut r = Rig::new(vec![running("a", "small"), member("b", "big"), other]);
    r.node.refuse.insert("stop d".into());
    r.run(0, 122, &["big"]);
    r.run(123, 440, &[]);
    r.node.set("a", UnitState::Inactive);
    r.run(441, 445, &[]);
    assert_eq!(r.calls(), ["stop a", "stop d", "start a"]);
}

#[test]
fn gw6b_a_member_a_person_brings_up_ends_the_switch() {
    let by_hand = || Member {
        gateway_start: false,
        ..member("c", "third")
    };
    let members = || vec![running("a", "small"), member("b", "big"), by_hand()];

    let mut r = Rig::new(members());
    r.run(0, 122, &["big"]);
    r.node.set("c", UnitState::Activating);
    r.run(123, 124, &["big"]);
    r.node.set("a", UnitState::Inactive);
    r.run(125, 150, &["big"]);
    assert_eq!(r.calls(), ["stop a"], "while stopping");

    let mut r = Rig::new(members());
    r.run(0, 122, &["big"]);
    r.node.set("a", UnitState::Inactive);
    r.run(123, 123, &["big"]);
    r.node.set("b", UnitState::Failed);
    r.run(124, 124, &["big"]);
    r.node.set("c", UnitState::Active);
    r.run(125, 126, &["big"]);
    r.node.set("b", UnitState::Inactive);
    r.run(127, 150, &["big"]);
    assert_eq!(
        r.calls(),
        ["stop a", "start b", "stop b"],
        "while waiting for the failed target"
    );
}

#[test]
fn gw6b_a_failed_stop_cools_the_target_10_minutes() {
    for (row, failed_at) in [
        ("the stop cannot be asked", 122),
        ("still up after 340 s", 462),
    ] {
        let mut r = Rig::draining();
        if failed_at == 122 {
            r.node.refuse.insert("stop a".into());
        }
        r.run(122, failed_at + 2, &["big"]);
        r.node.set("a", UnitState::Active);
        // The client leaves and asks again.
        r.run(failed_at + 3, failed_at + 4, &[]);
        r.run(failed_at + 5, failed_at + 590, &["big"]);
        assert_eq!(r.calls(), ["stop a"], "{row}");
        let answer = r.sync(failed_at + 591, "g", &["big"], &[]);
        assert_refused(&answer, "big", "engine-cooling");
        r.run(failed_at + 592, failed_at + 610, &["big"]);
        assert_eq!(r.calls(), ["stop a", "stop a"], "{row}: cooled");
    }
}

// Sessions and names

#[test]
fn gw6b_a_17th_live_session_is_answered_and_not_remembered() {
    for (others, expected) in [(15, &["start b"][..]), (16, &[][..])] {
        let mut r = Rig::new(vec![member("b", "big")]);
        for n in 0..others {
            r.sync(1, &format!("s{n}"), &[], &[]);
        }
        let answer = r.sync(1, "g", &["big"], &[]);
        assert_eq!(answer.verdicts.len(), 1, "{others} others");
        r.step(1);
        assert_eq!(r.calls(), expected, "{others} others");
    }
}

#[test]
fn gw6b_an_unknown_profile_or_backend_in_a_report_is_ignored() {
    let mut r = Rig::new(vec![member("a", "alpha"), member("z", "none yet")]);
    let answer = r.sync(1, "g", &["zeta"], &[("no such backend", 7)]);
    assert_refused(&answer, "zeta", "engine-not-startable");
    // The profile appears: its want is as old as the first report that knew it.
    r.node.members[1].profiles = vec!["zeta".into()];
    r.sync(2, "g", &["alpha", "zeta"], &[]);
    r.step(2);
    assert_eq!(r.calls(), ["start a"]);

    let mut r = Rig::draining();
    r.sync(122, "g", &["big"], &[("no such backend", 7)]);
    r.step(122);
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn gw6b_starting_a_target_that_reads_inactive_was_stopped_by_a_person() {
    let mut r = Rig::starting();
    r.node.set("b", UnitState::Inactive);
    r.run(124, 900, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b"], "nothing restarted");
    let answer = r.sync(901, "g", &["big"], &[]);
    assert_refused(&answer, "big", "engine-not-startable");

    // Going down is waited for: `failed` then brings the members back.
    let mut r = Rig::starting();
    r.node.set("b", UnitState::Deactivating);
    r.run(124, 140, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b"]);
    r.node.set("b", UnitState::Failed);
    r.run(141, 141, &["big"]);
    r.node.set("b", UnitState::Inactive);
    r.run(142, 145, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b", "stop b", "start a"]);
}

#[test]
fn gw6b_a_persons_stop_of_the_failed_target_keeps_the_restore() {
    let mut r = Rig::starting();
    r.node.set("b", UnitState::Failed);
    r.run(124, 124, &["big"]);
    r.sw.person_stopped("b");
    r.run(125, 130, &["big"]);
    r.node.set("b", UnitState::Inactive);
    r.run(131, 135, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b", "stop b", "start a"]);
}

#[test]
fn gw6b_the_given_up_target_started_by_hand_ends_the_restore() {
    let mut r = stopping_two();
    // Both members still going down when the switch gives up at 462.
    r.run(123, 470, &[]);
    r.node.set("b", UnitState::Activating);
    r.run(471, 472, &[]);
    r.node.set("a", UnitState::Inactive);
    r.node.set("d", UnitState::Inactive);
    r.run(473, 480, &[]);
    assert_eq!(r.calls(), ["stop a", "stop d"]);
}

// Starting

#[test]
fn gw6b_starting_ends_when_the_target_is_active() {
    let mut r = Rig::starting();
    r.node.set("b", UnitState::Active);
    r.run(124, 125, &["big"]);
    let answer = r.sync(126, "g", &["big"], &[]);
    assert_eq!(verdict(&answer, "big"), Verdict::Ready);
    assert!(answer.closed.is_empty(), "{answer:?}");
    // The new member has its own stay.
    r.run(126, 240, &["small"]);
    assert_eq!(r.calls(), ["stop a", "start b"]);
    r.run(241, 248, &["small"]);
    assert_eq!(r.calls(), ["stop a", "start b", "stop b"]);
}

#[test]
fn gw6b_a_failed_start_restores_what_was_stopped_once_and_cools_the_target() {
    for row in ["the unit fails", "not active after 670 s"] {
        let mut r = Rig::starting();
        let (from, failed_at) = if row == "the unit fails" {
            r.node.set("b", UnitState::Failed);
            (124, 124)
        } else {
            r.run(124, 790, &["big"]);
            assert_eq!(r.calls(), ["stop a", "start b"], "{row}: under 670 s");
            (791, 794)
        };
        r.run(from, failed_at, &["big"]);
        r.node.set("b", UnitState::Inactive);
        r.run(failed_at + 1, failed_at + 2, &["big"]);
        let restored = ["stop a", "start b", "stop b", "start a"];
        assert_eq!(r.calls(), restored, "{row}");
        r.node.set("a", UnitState::Active);
        r.run(failed_at + 3, failed_at + 590, &["big"]);
        let answer = r.sync(failed_at + 591, "g", &["big"], &[]);
        assert_refused(&answer, "big", "engine-cooling");
        assert!(answer.closed.is_empty(), "{row}: {answer:?}");
        assert_eq!(r.calls(), restored, "{row}: cooling");
        r.run(failed_at + 592, failed_at + 610, &["big"]);
        assert_eq!(r.calls()[4..], ["stop a"], "{row}: cooled");
    }
}

#[test]
fn gw6b_a_start_or_a_restore_that_cannot_be_asked_is_not_repeated() {
    let mut r = Rig::draining();
    r.node.refuse.insert("start b".into());
    r.node.refuse.insert("start a".into());
    r.run(122, 122, &["big"]);
    r.node.set("a", UnitState::Inactive);
    r.run(123, 140, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b", "stop b", "start a"]);
    assert_refused(&r.sync(141, "g", &["big"], &[]), "big", "engine-cooling");
}

// A person

#[test]
fn gw6b_a_persons_stop_of_the_target_wins_while_draining() {
    let mut r = Rig::draining();
    r.sw.person_stopped("b");
    r.run(122, 300, &["big"]);
    assert!(r.peek(300).closed.is_empty());
    assert_eq!(r.calls(), [""; 0]);
}

#[test]
fn gw6b_a_persons_stop_of_the_target_wins_while_starting() {
    let mut r = Rig::starting();
    r.sw.person_stopped("b");
    r.node.set("b", UnitState::Inactive);
    r.run(124, 900, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b"], "nothing restarted");
    // A new want, after the old one ended, may start it: the mark is the hold.
    r.run(901, 902, &[]);
    r.run(903, 905, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b", "start b"]);
}

// SW2: the figures, changed while the switcher runs

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

impl Rig {
    fn figures(&mut self, change: impl FnOnce(&mut Figures)) {
        let mut figures = Figures::default();
        change(&mut figures);
        self.sw.set_figures(figures);
    }
}

#[test]
fn sw2_the_default_figures_are_the_settings_defaults() {
    let of = |member: &str| {
        let keys = pai_core::gateway_cfg::SWITCH_KEYS;
        let key = keys.iter().find(|k| k.member == member).expect(member);
        u64::from(key.default)
    };
    let expected = Figures {
        stay: secs(of("switchStay")),
        idle: secs(of("switchIdle")),
        cooling: secs(of("switchCooling")),
        close: secs(of("switchClose")),
        stop: secs(of("switchStop")),
        start: secs(of("switchStart")),
        retry_after: of("switchRetryAfter"),
    };
    assert_eq!(Figures::default(), expected);
}

#[test]
fn sw2_a_stay_changed_meanwhile_rules_the_next_judgement() {
    // Lowered below the time already passed.
    let mut r = Rig::pair();
    r.run(0, 60, &["big"]);
    assert!(r.peek(60).closed.is_empty());
    r.figures(|f| f.stay = secs(30));
    r.step(61);
    assert_eq!(r.peek(61).closed, ["a"], "shorter");

    // Raised before the old one ends: still counted from the same start.
    let mut r = Rig::pair();
    r.run(0, 100, &["big"]);
    r.figures(|f| f.stay = secs(300));
    r.run(101, 299, &["big"]);
    assert!(r.peek(299).closed.is_empty(), "longer");
    r.step(300);
    assert_eq!(r.peek(300).closed, ["a"], "at 300 s");
}

#[test]
fn sw2_a_close_under_way_follows_a_changed_limit() {
    // Closed at second 120; `peek` never confirms.
    let mut r = Rig::draining();
    r.figures(|f| f.close = secs(30));
    for t in 122..=149 {
        r.peek(t);
        r.step(t);
    }
    assert_eq!(r.peek(149).closed, ["a"], "under 30 s");
    r.step(150);
    assert!(r.peek(150).closed.is_empty(), "30 s");
}

#[test]
fn sw2_a_stop_under_way_follows_a_changed_limit() {
    let mut r = Rig::draining();
    r.run(122, 200, &["big"]);
    r.figures(|f| f.stop = secs(500));
    // The stop was asked at second 122.
    r.run(201, 621, &["big"]);
    assert_eq!(verdict(&r.peek(621), "big"), Verdict::Wait, "under 500 s");
    r.run(622, 623, &["big"]);
    assert_refused(&r.peek(623), "big", "engine-failed");
}

#[test]
fn sw2_a_load_under_way_follows_a_changed_limit() {
    // Start asked at second 123.
    let mut r = Rig::starting();
    r.run(124, 300, &["big"]);
    r.figures(|f| f.start = secs(100));
    r.run(301, 301, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b", "stop b"], "shorter");

    let mut r = Rig::starting();
    r.figures(|f| f.start = secs(900));
    r.run(124, 1022, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b"], "longer: under 900 s");
    r.run(1023, 1024, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b", "stop b"], "at 900 s");
}

/// `b` failed to start at second 124 and `a` is back, running, at second 126.
fn cooling_b() -> Rig {
    let mut r = Rig::starting();
    r.node.set("b", UnitState::Failed);
    r.run(124, 124, &["big"]);
    r.node.set("b", UnitState::Inactive);
    r.run(125, 125, &["big"]);
    assert_eq!(r.calls(), ["stop a", "start b", "stop b", "start a"]);
    r.node.set("a", UnitState::Active);
    r.run(126, 300, &["big"]);
    assert_refused(&r.peek(300), "big", "engine-cooling");
    r
}

#[test]
fn sw2_a_cooling_already_running_follows_a_changed_pause() {
    let mut r = cooling_b();
    r.figures(|f| f.cooling = secs(30));
    r.run(301, 303, &["big"]);
    assert_eq!(r.calls()[4..], ["stop a"], "a shorter pause has ended");

    let mut r = cooling_b();
    r.figures(|f| f.cooling = secs(1000));
    r.run(301, 800, &["big"]);
    assert_eq!(
        verdict(&r.peek(800), "big"),
        Verdict::Refused {
            key: "engine-cooling",
            retry_after: 124 + 1000 - 800,
        },
        "a longer pause, counted from the failure"
    );
    assert_eq!(r.calls().len(), 4, "still cooling past 600 s");
    r.run(801, 1130, &["big"]);
    assert_eq!(r.calls()[4..], ["stop a"], "cooled");
}

#[test]
fn sw2_retry_after_is_the_figure_where_no_timer_ends_the_refusal() {
    let mut r = Rig::new(vec![member("b", "big")]);
    r.figures(|f| f.retry_after = 7);
    let answer = r.sync(1, "g", &["nobody's"], &[]);
    assert_eq!(
        verdict(&answer, "nobody's"),
        Verdict::Refused {
            key: "engine-not-startable",
            retry_after: 7,
        }
    );

    let mut r = Rig::draining();
    r.node.refuse.insert("stop a".into());
    r.figures(|f| f.retry_after = 7);
    r.run(122, 122, &["big"]);
    assert_eq!(
        verdict(&r.peek(123), "big"),
        Verdict::Refused {
            key: "engine-failed",
            retry_after: 7,
        }
    );
}

#[test]
fn sw2_a_restore_under_way_follows_a_changed_stop_limit() {
    let mut r = stopping_two();
    // The switch gives up at 462, and the restore counts from there.
    r.run(123, 470, &[]);
    r.figures(|f| f.stop = secs(500));
    r.run(471, 900, &[]);
    r.node.set("a", UnitState::Inactive);
    r.run(901, 902, &[]);
    assert_eq!(r.calls()[2..], ["start a"], "past 340 s, under 500 s");
    r.run(903, 965, &[]);
    r.node.set("d", UnitState::Inactive);
    r.run(966, 975, &[]);
    assert_eq!(r.calls()[2..], ["start a"], "past 500 s");
}

// SW4: the idle time

impl Rig {
    /// No stay, so that only the idle time holds a switch back.
    fn idle_of(seconds: u64) -> Self {
        let mut r = Rig::pair();
        r.figures(|f| {
            f.stay = Duration::ZERO;
            f.idle = secs(seconds);
        });
        r
    }

    /// One report of `g` with the ages the gateway gives, then one step.
    fn aged(&mut self, t: u64, wanted: &[&str], idle: &[(&str, u64)]) {
        self.report_aged("g", t, wanted, idle);
        self.step(t);
    }

    fn report_aged(&mut self, session: &str, t: u64, wanted: &[&str], idle: &[(&str, u64)]) {
        let report = Report {
            session: session.into(),
            epoch: self.epochs.get(session).copied().unwrap_or(0),
            wanted: wanted
                .iter()
                .map(|p| Want {
                    profile: (*p).into(),
                    key_id: None,
                })
                .collect(),
            in_flight: BTreeMap::new(),
            queued: 0,
            idle: idle.iter().map(|(n, s)| ((*n).into(), *s)).collect(),
        };
        if session == "g" {
            self.reported = report.epoch;
        }
        let answer = self.send(t, report);
        self.epochs.insert(session.into(), answer.epoch);
    }

    /// No close at second `t - 1`, and one at second `t`, `big` wanted all along.
    fn assert_closes_at(&mut self, from: u64, t: u64, why: &str) {
        self.run(from, t - 1, &["big"]);
        assert!(self.peek(t - 1).closed.is_empty(), "{why}: before {t}");
        self.run(t, t, &["big"]);
        assert_eq!(self.peek(t).closed, ["a"], "{why}: at {t}");
    }
}

#[test]
fn sw4_the_idle_figure_is_the_setting_in_seconds() {
    let values = pai_core::gateway_cfg::SWITCH_KEYS.map(|key| match key.member {
        "switchIdle" => 60,
        _ => key.default,
    });
    assert_eq!(Figures::of(values).idle, secs(60));
}

#[test]
fn sw4_an_idle_time_of_zero_switches_at_once() {
    let mut r = Rig::idle_of(0);
    r.aged(0, &["big"], &[("a", 0)]);
    assert_eq!(r.peek(0).closed, ["a"]);
}

#[test]
fn sw4_no_switch_before_the_idle_time_and_one_after() {
    let mut r = Rig::idle_of(60);
    r.assert_closes_at(0, 60, "from the first sight of active");
    // The close asks only that the engine is still idle, not for the time again.
    r.figures(|f| {
        f.stay = Duration::ZERO;
        f.idle = secs(600);
    });
    // The report of 61 still has the epoch of before the close.
    r.run(61, 62, &["big"]);
    assert_eq!(r.calls(), ["stop a"]);
}

#[test]
fn sw4_slots_are_asked_while_the_idle_clock_runs() {
    let mut r = Rig::idle_of(60);
    r.run(0, 29, &["big"]);
    let members = r.node.members.clone();
    assert_eq!(r.sw.probes(at(30), &members), ["a"], "during the clock");
    // A direct client's request, seen by one look and gone at the next.
    r.slots.0.insert("a".into());
    r.run(30, 30, &["big"]);
    r.slots.0.clear();
    r.assert_closes_at(31, 90, "60 s after the request seen at 30");
}

#[test]
fn sw4_no_slots_are_asked_with_nothing_wanted() {
    let mut r = Rig::idle_of(60);
    r.run(0, 30, &[]);
    let members = r.node.members.clone();
    assert_eq!(r.sw.probes(at(30), &members), [""; 0]);
    assert_eq!(r.sw.probes(at(90), &members), [""; 0]);
}

#[test]
fn sw4_at_zero_the_looks_at_slots_are_those_of_the_stay_alone() {
    let mut r = Rig::pair();
    r.figures(|f| f.idle = Duration::ZERO);
    r.run(0, 119, &["big"]);
    let members = r.node.members.clone();
    assert_eq!(r.sw.probes(at(119), &members), [""; 0], "before the stay");
    assert_eq!(r.sw.probes(at(120), &members), ["a"], "at the stay");
}

#[test]
fn sw4_a_request_in_flight_in_a_report_restarts_the_clock() {
    for (row, wanted) in [("big wanted", &["big"][..]), ("nothing wanted", &[])] {
        let mut r = Rig::idle_of(60);
        r.run(0, 39, wanted);
        r.sync(40, "g", wanted, &[("a", 1)]);
        r.step(40);
        r.run(41, 49, wanted);
        r.assert_closes_at(50, 100, row);
    }
}

#[test]
fn sw4_a_want_the_engine_serves_restarts_the_clock() {
    let mut r = Rig::idle_of(60);
    r.run(0, 39, &["big"]);
    r.run(40, 40, &["big", "small"]);
    r.assert_closes_at(41, 100, "after a want for `small`");
}

#[test]
fn sw4_busy_slots_restart_the_clock() {
    // Seen by the round that would have closed.
    let mut r = Rig::idle_of(60);
    r.run(0, 59, &["big"]);
    r.slots.0.insert("a".into());
    r.run(60, 60, &["big"]);
    r.slots.0.clear();
    r.assert_closes_at(61, 120, "slots while idle");

    // Seen by the round that would have stopped.
    let mut r = Rig::idle_of(60);
    r.assert_closes_at(0, 60, "first");
    r.slots.0.insert("a".into());
    r.run(61, 62, &["big"]);
    r.slots.0.clear();
    assert!(r.calls().is_empty(), "reopened");
    r.assert_closes_at(63, 122, "slots while closing");
}

#[test]
fn sw4_the_age_of_the_last_request_alone_restarts_the_clock() {
    // A request that ended between two reports: seen at 70, ended at 60.
    let mut r = Rig::idle_of(60);
    r.run(0, 69, &[]);
    r.aged(70, &["big"], &[("a", 10)]);
    r.assert_closes_at(71, 120, "ended at 60");

    // A short request each 20 s, the last at second 180.
    let mut r = Rig::idle_of(60);
    for t in 0..=239 {
        let age = if t < 180 { t % 20 } else { t - 180 };
        r.aged(t, &["big"], &[("a", age)]);
    }
    assert!(r.peek(239).closed.is_empty(), "under 60 s after the last");
    assert!(r.calls().is_empty(), "never stopped");
    r.aged(240, &["big"], &[("a", 60)]);
    assert_eq!(r.peek(240).closed, ["a"], "60 s after the last");
}

#[test]
fn sw4_an_old_request_does_not_shorten_the_time_since_first_seen_active() {
    let mut r = Rig::idle_of(60);
    for t in 0..=59 {
        r.aged(t, &["big"], &[("a", 3600)]);
    }
    assert!(r.peek(59).closed.is_empty());
    r.aged(60, &["big"], &[("a", 3600)]);
    assert_eq!(r.peek(60).closed, ["a"]);
}

#[test]
fn sw4_a_queued_request_holds_the_moment_and_does_not_restart_the_clock() {
    let mut r = Rig::idle_of(60);
    let queued = |r: &mut Rig, t: u64| {
        let report = Report {
            session: "g".into(),
            epoch: 0,
            wanted: vec![Want {
                profile: "big".into(),
                key_id: None,
            }],
            in_flight: BTreeMap::new(),
            queued: 1,
            idle: BTreeMap::new(),
        };
        r.send(t, report);
        r.step(t);
    };
    r.run(0, 39, &["big"]);
    queued(&mut r, 40);
    r.run(41, 59, &["big"]);
    queued(&mut r, 60);
    queued(&mut r, 61);
    assert!(r.peek(61).closed.is_empty(), "queued holds it");
    r.run(62, 62, &["big"]);
    assert_eq!(r.peek(62).closed, ["a"], "at once, the 60 s long past");
}

#[test]
fn sw4_an_engine_not_asked_blocks_the_switch_and_keeps_its_clock() {
    // During the clock, then at the round that would have closed.
    let mut r = Rig::idle_of(60);
    r.run(0, 29, &["big"]);
    r.slots.1.insert("a".into());
    r.run(30, 30, &["big"]);
    r.slots.1.clear();
    r.run(31, 59, &["big"]);
    r.slots.1.insert("a".into());
    r.run(60, 60, &["big"]);
    assert!(r.peek(60).closed.is_empty(), "not asked: busy");
    r.slots.1.clear();
    r.run(61, 61, &["big"]);
    assert_eq!(r.peek(61).closed, ["a"], "the clock was not restarted");

    // At the round that would have stopped.
    r.slots.1.insert("a".into());
    r.run(62, 63, &["big"]);
    assert!(r.calls().is_empty(), "not asked: not stopped");
    assert!(r.peek(63).closed.is_empty(), "reopened");
    r.slots.1.clear();
    r.run(64, 64, &["big"]);
    assert_eq!(r.peek(64).closed, ["a"], "at once, the 60 s long past");
}

#[test]
fn sw4_of_two_sessions_ages_the_newest_end_wins() {
    for (row, first, second) in [("newest first", 10, 30), ("newest last", 30, 10)] {
        let mut r = Rig::idle_of(60);
        r.run(0, 69, &[]);
        r.report_aged("g", 70, &["big"], &[("a", first)]);
        r.report_aged("h", 70, &[], &[("a", second)]);
        r.step(70);
        r.assert_closes_at(71, 120, row);
    }
}

#[test]
fn sw4_work_in_a_report_that_no_round_saw_restarts_the_clock() {
    let mut r = Rig::idle_of(60);
    r.run(0, 39, &["big"]);
    // The next report, before any step, no longer shows it.
    r.sync(40, "g", &["big"], &[("a", 1)]);
    r.sync(40, "g", &["big"], &[]);
    r.assert_closes_at(41, 100, "seen by the report alone");
}
