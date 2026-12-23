//! GW6b: the `Switcher` (ARCHITECTURE.md "Switching engines"), pure over a clock given as a
//! value, the service seam [`Node`] and the `/slots` seam [`Slots`]. The interface is
//! written down in `switcher_tests.rs`.
//!
//! Where the design is silent, the safe side:
//! - a group with a member activating or deactivating begins no switch;
//! - a drain reopens when the target is no longer eligible or is started by hand, or
//!   another member of the group appears;
//! - a want refused `engine-failed` or `engine-not-startable` by a switch starts nothing
//!   again until it has ended;
//! - a member a person stopped is not started again by the switch;
//! - a target no longer eligible once the others are inactive is not started;
//! - a restore ends the switch when the target, once seen down, is started by hand;
//! - an unreadable node starts, stops and ends nothing;
//! - a session past [`MAX_SESSIONS`] live ones is answered and not remembered.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use super::service::{ServiceError, UnitState};

/// One instance as the manager sees it: its record section, its models and its unit.
#[derive(Debug, Clone)]
pub struct Member {
    /// The gateway's backend name of the instance.
    pub name: String,
    pub group: Option<String>,
    pub gateway_start: bool,
    pub rekeying: bool,
    pub profiles: Vec<String>,
    pub state: UnitState,
}

/// The service seam. `start` and `stop` only ask: the outcome is read by `members`.
pub trait Node {
    fn members(&self) -> Result<Vec<Member>, ServiceError>;
    fn start(&mut self, name: &str) -> Result<(), ServiceError>;
    fn stop(&mut self, name: &str) -> Result<(), ServiceError>;
}

/// The `/slots` seam: whether an instance is processing a request.
pub trait Slots {
    fn is_processing(&self, name: &str) -> bool;
}

#[derive(Debug, Clone)]
pub struct Want {
    pub profile: String,
    pub key_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub session: String,
    pub epoch: u64,
    pub wanted: Vec<Want>,
    pub in_flight: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ready,
    Wait,
    Refused { key: &'static str, retry_after: u64 },
}

#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub epoch: u64,
    pub closed: Vec<String>,
    /// One per wanted profile of the report.
    pub verdicts: Vec<(String, Verdict)>,
}

/// Each limit of the design's state table.
const STAY: Duration = Duration::from_secs(120);
const DRAIN_LIMIT: Duration = Duration::from_secs(300);
const DRAIN_HOLD: Duration = Duration::from_secs(60);
const STOP_LIMIT: Duration = Duration::from_secs(340);
const START_LIMIT: Duration = Duration::from_secs(670);
const COOLING: Duration = Duration::from_secs(600);
const SESSION_SILENCE: Duration = Duration::from_secs(15);
const MAX_SESSIONS: usize = 16;
/// The `Retry-After` of a refusal that no timer ends.
const RETRY_AFTER: u64 = 30;

const NOT_STARTABLE: &str = "engine-not-startable";
const FAILED: &str = "engine-failed";

impl Member {
    /// Neither running nor on its way up or down.
    fn is_down(&self) -> bool {
        matches!(self.state, UnitState::Inactive | UnitState::Failed)
    }

    /// Whether a request may start it: the mark, and no re-key.
    fn may_start(&self) -> bool {
        self.gateway_start && !self.rekeying
    }

    fn serves(&self, profile: &str) -> bool {
        self.profiles.iter().any(|p| p == profile)
    }
}

fn find<'a>(members: &'a [Member], name: &str) -> Option<&'a Member> {
    members.iter().find(|m| m.name == name)
}

/// A member that is gone is down too.
fn all_down(members: &[Member], names: &[String]) -> bool {
    names
        .iter()
        .all(|n| find(members, n).is_none_or(Member::is_down))
}

/// The others of `target`'s group that are not down: what its start has to stop.
fn others_up<'a>(members: &'a [Member], target: &'a Member) -> impl Iterator<Item = &'a Member> {
    members.iter().filter(move |m| {
        target.group.is_some() && m.group == target.group && m.name != target.name && !m.is_down()
    })
}

struct Session {
    heard: Duration,
    epoch: u64,
    wanted: BTreeSet<String>,
    in_flight: BTreeMap<String, u64>,
}

struct Wanted {
    since: Duration,
    /// Set: this want starts nothing more.
    refused: Option<&'static str>,
}

/// One switch: what it starts and what it stops for that.
struct Switch {
    target: String,
    profiles: Vec<String>,
    group: Option<String>,
    members: Vec<String>,
    /// Those whose stop was asked and that are not started again yet.
    asked: Vec<String>,
    /// Members a person stopped meanwhile.
    by_hand: BTreeSet<String>,
}

impl Switch {
    /// Whether a member of the group outside the switch is up: a person's choice.
    fn joined(&self, members: &[Member]) -> bool {
        self.group.is_some()
            && members.iter().any(|m| {
                m.group == self.group
                    && m.name != self.target
                    && !m.is_down()
                    && !self.members.contains(&m.name)
            })
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Draining(Switch, Duration),
    Stopping(Switch, Duration),
    Starting(Switch, Duration),
    /// Each asked member is started once, as soon as it is down.
    Restoring {
        switch: Switch,
        /// The failed target is not down yet.
        after_target: bool,
        since: Duration,
    },
}

#[derive(Default)]
pub struct Switcher {
    epoch: u64,
    phase: Phase,
    sessions: BTreeMap<String, Session>,
    wants: BTreeMap<String, Wanted>,
    /// When each active member was first seen so.
    active_since: BTreeMap<String, Duration>,
    /// Targets not to be started before an instant.
    cooling: BTreeMap<String, Duration>,
    /// Groups not to be drained before an instant.
    held: BTreeMap<String, Duration>,
}

impl Switcher {
    /// The epoch starts at the clock, so that one a gateway kept from before a restart
    /// of the manager does not confirm a new drain.
    pub fn new(now: Duration) -> Self {
        Switcher {
            epoch: now.as_secs(),
            ..Switcher::default()
        }
    }

    /// The verb: remember what the session says, answer the state.
    pub fn report(&mut self, now: Duration, report: &Report, node: &dyn Node) -> Answer {
        let members = node.members().ok();
        self.remember(now, report, members.as_deref());
        let closed = match &self.phase {
            Phase::Draining(switch, _) | Phase::Stopping(switch, _) => switch.members.clone(),
            _ => Vec::new(),
        };
        let verdicts = report
            .wanted
            .iter()
            .map(|w| {
                let verdict = match &members {
                    Some(members) => self.verdict(now, &w.profile, members, &closed),
                    None => Verdict::Wait,
                };
                (w.profile.clone(), verdict)
            })
            .collect();
        Answer {
            epoch: self.epoch,
            closed,
            verdicts,
        }
    }

    /// Only the profiles and backends the node has are kept, so a caller's inventions
    /// take no memory. With the node unreadable, the wants already known.
    fn remember(&mut self, now: Duration, report: &Report, members: Option<&[Member]>) {
        self.expire_sessions(now);
        if self.sessions.len() >= MAX_SESSIONS && !self.sessions.contains_key(&report.session) {
            return;
        }
        let known = |p: &str| match members {
            Some(members) => members.iter().any(|m| m.serves(p)),
            None => self.wants.contains_key(p),
        };
        let wanted: BTreeSet<String> = report
            .wanted
            .iter()
            .filter(|w| known(&w.profile))
            .map(|w| w.profile.clone())
            .collect();
        let in_flight = report
            .in_flight
            .iter()
            .filter(|(name, _)| members.is_none_or(|m| find(m, name).is_some()))
            .map(|(name, count)| (name.clone(), *count))
            .collect();
        for profile in &wanted {
            self.wants.entry(profile.clone()).or_insert(Wanted {
                since: now,
                refused: None,
            });
        }
        let session = Session {
            heard: now,
            epoch: report.epoch,
            wanted,
            in_flight,
        };
        self.sessions.insert(report.session.clone(), session);
        self.end_wants();
    }

    fn expire_sessions(&mut self, now: Duration) {
        self.sessions
            .retain(|_, s| now.saturating_sub(s.heard) < SESSION_SILENCE);
    }

    /// A want ends when no live session lists it.
    fn end_wants(&mut self) {
        let sessions = &self.sessions;
        self.wants
            .retain(|p, _| sessions.values().any(|s| s.wanted.contains(p)));
    }

    fn verdict(
        &self,
        now: Duration,
        profile: &str,
        members: &[Member],
        closed: &[String],
    ) -> Verdict {
        let serving = || members.iter().filter(|m| m.serves(profile));
        let active = || serving().filter(|m| m.state == UnitState::Active);
        if active().any(|m| !closed.contains(&m.name)) {
            return Verdict::Ready;
        }
        if active().next().is_some() || serving().any(|m| m.state == UnitState::Activating) {
            return Verdict::Wait;
        }
        let refused = |key, retry_after: u64| Verdict::Refused {
            key,
            retry_after: retry_after.max(1),
        };
        if !serving().any(Member::may_start) {
            return refused(NOT_STARTABLE, RETRY_AFTER);
        }
        if let Some(key) = self.wants.get(profile).and_then(|w| w.refused) {
            return refused(key, RETRY_AFTER);
        }
        let left = |until: Option<&Duration>| until.and_then(|u| u.checked_sub(now));
        let warm = || {
            serving()
                .filter(|m| m.may_start())
                .filter(|m| left(self.cooling.get(&m.name)).is_none())
        };
        if warm().next().is_none() {
            let soonest = serving().filter_map(|m| left(self.cooling.get(&m.name)));
            let secs = soonest.min().map_or(0, |d| d.as_secs());
            return refused("engine-cooling", secs);
        }
        let hold = |m: &Member| {
            others_up(members, m).next()?;
            left(m.group.as_ref().and_then(|g| self.held.get(g)))
        };
        match warm().map(hold).collect::<Option<Vec<_>>>() {
            Some(holds) => {
                let secs = holds.into_iter().min().map_or(0, |d| d.as_secs());
                refused("engine-busy", secs)
            }
            None => Verdict::Wait,
        }
    }

    /// The thread's second.
    pub fn step(&mut self, now: Duration, node: &mut dyn Node, slots: &dyn Slots) {
        let Ok(members) = node.members() else {
            return;
        };
        self.observe(now, &members);
        self.phase = match std::mem::take(&mut self.phase) {
            Phase::Idle => self.begin(now, node, &members),
            Phase::Draining(switch, since) => self.drain(now, node, slots, &members, switch, since),
            Phase::Stopping(switch, since) => self.stopping(now, node, &members, switch, since),
            Phase::Starting(switch, since) => self.starting(now, node, &members, switch, since),
            Phase::Restoring {
                switch,
                after_target,
                since,
            } => restoring(now, node, &members, switch, after_target, since),
        };
    }

    fn observe(&mut self, now: Duration, members: &[Member]) {
        self.expire_sessions(now);
        self.end_wants();
        self.cooling.retain(|_, until| *until > now);
        self.held.retain(|_, until| *until > now);
        let active = |name: &str| find(members, name).is_some_and(|m| m.state == UnitState::Active);
        self.active_since.retain(|name, _| active(name));
        for m in members.iter().filter(|m| m.state == UnitState::Active) {
            self.active_since.entry(m.name.clone()).or_insert(now);
        }
    }

    /// Whether a switch to `target` may begin now.
    fn can_begin(&self, now: Duration, members: &[Member], target: &Member) -> bool {
        let stayed = |m: &Member| {
            m.state == UnitState::Active
                && self
                    .active_since
                    .get(&m.name)
                    .is_some_and(|since| now.saturating_sub(*since) >= STAY)
        };
        let held = target
            .group
            .as_ref()
            .is_some_and(|g| self.held.contains_key(g));
        target.may_start()
            && target.is_down()
            && !self.cooling.contains_key(&target.name)
            && others_up(members, target).all(stayed)
            && !(held && others_up(members, target).next().is_some())
    }

    /// The profile wanted longest that can be switched to; of its instances the one
    /// that stops fewest, then the lowest id.
    fn begin(&mut self, now: Duration, node: &mut dyn Node, members: &[Member]) -> Phase {
        let mut wants: Vec<_> = self
            .wants
            .iter()
            .filter(|(_, w)| w.refused.is_none())
            .map(|(p, w)| (w.since, p))
            .collect();
        wants.sort();
        let target = wants.into_iter().find_map(|(_, profile)| {
            let up = |m: &Member| {
                m.serves(profile) && matches!(m.state, UnitState::Active | UnitState::Activating)
            };
            if members.iter().any(up) {
                return None;
            }
            members
                .iter()
                .filter(|m| m.serves(profile) && self.can_begin(now, members, m))
                .min_by_key(|m| (others_up(members, m).count(), &m.name))
        });
        let Some(target) = target else {
            return Phase::Idle;
        };
        let switch = Switch {
            target: target.name.clone(),
            profiles: target.profiles.clone(),
            group: target.group.clone(),
            members: others_up(members, target).map(|m| m.name.clone()).collect(),
            asked: Vec::new(),
            by_hand: BTreeSet::new(),
        };
        if switch.members.is_empty() {
            return self.start_target(now, node, switch);
        }
        self.epoch = self.epoch.saturating_add(1);
        Phase::Draining(switch, now)
    }

    fn drain(
        &mut self,
        now: Duration,
        node: &mut dyn Node,
        slots: &dyn Slots,
        members: &[Member],
        mut switch: Switch,
        since: Duration,
    ) -> Phase {
        let Some(target) = find(members, &switch.target) else {
            return Phase::Idle;
        };
        // A want that a closing member serves was made by the closing.
        let closing = |p: &str| {
            let mut closed = switch.members.iter().filter_map(|n| find(members, n));
            closed.any(|m| m.serves(p))
        };
        let wanted = self.wants.keys().any(|p| target.serves(p) && !closing(p));
        if !wanted || !target.may_start() || !target.is_down() || switch.joined(members) {
            return Phase::Idle;
        }
        let active: Vec<&Member> = others_up(members, target)
            .filter(|m| m.state == UnitState::Active)
            .collect();
        let drained = active.len() == others_up(members, target).count()
            && self.sessions.values().all(|s| {
                s.epoch == self.epoch
                    && active
                        .iter()
                        .all(|m| s.in_flight.get(&m.name).is_none_or(|n| *n == 0))
            })
            && !active.iter().any(|m| slots.is_processing(&m.name));
        if drained {
            for m in active {
                if node.stop(&m.name).is_err() {
                    self.fail_stop(now, &switch);
                    return restore(switch, false, now);
                }
                switch.asked.push(m.name.clone());
            }
            switch.members = switch.asked.clone();
            return Phase::Stopping(switch, now);
        }
        if now.saturating_sub(since) >= DRAIN_LIMIT {
            if let Some(group) = switch.group {
                self.held.insert(group, now + DRAIN_HOLD);
            }
            return Phase::Idle;
        }
        Phase::Draining(switch, since)
    }

    fn stopping(
        &mut self,
        now: Duration,
        node: &mut dyn Node,
        members: &[Member],
        switch: Switch,
        since: Duration,
    ) -> Phase {
        if switch.joined(members) {
            return Phase::Idle;
        }
        if all_down(members, &switch.asked) {
            if find(members, &switch.target).is_some_and(Member::may_start) {
                return self.start_target(now, node, switch);
            }
            return restore(switch, false, now);
        }
        if now.saturating_sub(since) < STOP_LIMIT {
            return Phase::Stopping(switch, since);
        }
        self.fail_stop(now, &switch);
        restore(switch, false, now)
    }

    fn fail_stop(&mut self, now: Duration, switch: &Switch) {
        self.refuse(&switch.profiles, FAILED);
        self.cooling.insert(switch.target.clone(), now + COOLING);
    }

    fn start_target(&mut self, now: Duration, node: &mut dyn Node, switch: Switch) -> Phase {
        if node.start(&switch.target).is_ok() {
            return Phase::Starting(switch, now);
        }
        // Nothing came up, so the restore waits for nothing.
        self.fail_start(now, node, &switch.target);
        restore(switch, false, now)
    }

    fn starting(
        &mut self,
        now: Duration,
        node: &mut dyn Node,
        members: &[Member],
        switch: Switch,
        since: Duration,
    ) -> Phase {
        match find(members, &switch.target).map(|m| m.state) {
            Some(UnitState::Active) => return Phase::Idle,
            // A load that fails reads `failed`: this is a person's stop.
            Some(UnitState::Inactive) => {
                self.refuse(&switch.profiles, NOT_STARTABLE);
                return Phase::Idle;
            }
            Some(UnitState::Failed) | None => {}
            _ if now.saturating_sub(since) < START_LIMIT => return Phase::Starting(switch, since),
            _ => {}
        }
        self.fail_start(now, node, &switch.target);
        restore(switch, true, now)
    }

    fn fail_start(&mut self, now: Duration, node: &mut dyn Node, target: &str) {
        // A stop that cannot be asked leaves the cooling to hold the target.
        let _ = node.stop(target);
        self.cooling.insert(target.to_string(), now + COOLING);
    }

    fn refuse(&mut self, profiles: &[String], key: &'static str) {
        for profile in profiles {
            if let Some(want) = self.wants.get_mut(profile) {
                want.refused = Some(key);
            }
        }
    }

    /// A person asked to stop this instance.
    pub fn person_stopped(&mut self, name: &str) {
        match &mut self.phase {
            Phase::Idle => {}
            Phase::Draining(switch, _)
            | Phase::Stopping(switch, _)
            | Phase::Starting(switch, _)
                if switch.target == name =>
            {
                let profiles = std::mem::take(&mut switch.profiles);
                self.phase = Phase::Idle;
                self.refuse(&profiles, NOT_STARTABLE);
            }
            // A restore has given its target up: its members are still brought back.
            Phase::Draining(switch, _)
            | Phase::Stopping(switch, _)
            | Phase::Starting(switch, _)
            | Phase::Restoring { switch, .. } => {
                switch.by_hand.insert(name.to_string());
            }
        }
    }
}

/// Starts again what a failed switch stopped, if anything.
fn restore(switch: Switch, after_target: bool, now: Duration) -> Phase {
    if switch.asked.is_empty() {
        return Phase::Idle;
    }
    Phase::Restoring {
        switch,
        after_target,
        since: now,
    }
}

/// One second of a restore.
fn restoring(
    now: Duration,
    node: &mut dyn Node,
    members: &[Member],
    mut switch: Switch,
    mut after_target: bool,
    since: Duration,
) -> Phase {
    let target = find(members, &switch.target);
    let up = target.is_some_and(|m| matches!(m.state, UnitState::Active | UnitState::Activating));
    if switch.joined(members) || (up && !after_target) {
        return Phase::Idle;
    }
    after_target &= !target.is_none_or(Member::is_down);
    if !after_target {
        switch.asked.retain(|name| {
            if switch.by_hand.contains(name) {
                return false;
            }
            let down = find(members, name).is_none_or(Member::is_down);
            if down {
                // Once: a start that cannot be asked is not repeated.
                let _ = node.start(name);
            }
            !down
        });
    }
    if switch.asked.is_empty() || now.saturating_sub(since) >= STOP_LIMIT {
        return Phase::Idle;
    }
    Phase::Restoring {
        switch,
        after_target,
        since,
    }
}

#[cfg(test)]
#[path = "switcher_tests.rs"]
mod tests;
