//! GW6b: the `Switcher` (ARCHITECTURE.md "Switching engines"), pure over a clock given as a
//! value, the service seam [`Node`] and the `/slots` seam [`Slots`]. The interface is
//! written down in `switcher_tests.rs`.
//!
//! Where the design is silent, the safe side:
//! - a group with a member activating or deactivating begins no switch;
//! - a close reopens when the target is no longer eligible, is started by hand or changes
//!   group, or another member of the group appears;
//! - a target moved to another group during the stops is not started;
//! - a want refused `engine-failed` or `engine-not-startable` by a switch starts nothing
//!   again until it has ended;
//! - a member a person stopped is not started again by the switch;
//! - a target no longer eligible once the others are inactive is not started;
//! - a restore ends the switch when the target, once seen down, is started by hand;
//! - an unreadable node starts, stops and ends nothing;
//! - a session past [`MAX_SESSIONS`] live ones is answered and not remembered.
//!
//! It writes no log: it queues [`Record`]s, which its caller takes once unlocked.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use pai_core::gateway_cfg::SWITCH_KEYS;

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
    /// `None`: the engine was not asked.
    fn is_processing(&self, name: &str) -> Option<bool>;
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
    /// The requests waiting for a place: their model is unknown.
    pub queued: u64,
    /// Whole seconds since the last request of a backend ended.
    pub idle: BTreeMap<String, u64>,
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

/// The figures that rule a switch (ARCHITECTURE.md "The switching figures as settings").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Figures {
    pub stay: Duration,
    /// How long an engine has had no work before a switch may stop it.
    pub idle: Duration,
    pub cooling: Duration,
    pub close: Duration,
    pub stop: Duration,
    pub start: Duration,
    /// Seconds.
    pub retry_after: u64,
}

impl Figures {
    /// The manager's figures among the values of [`SWITCH_KEYS`], in the table's order.
    pub fn of(values: [u32; SWITCH_KEYS.len()]) -> Self {
        let [stay, idle, cooling, close, stop, start, _wait, _held, retry_after] =
            values.map(u64::from);
        Figures {
            stay: Duration::from_secs(stay),
            idle: Duration::from_secs(idle),
            cooling: Duration::from_secs(cooling),
            close: Duration::from_secs(close),
            stop: Duration::from_secs(stop),
            start: Duration::from_secs(start),
            retry_after,
        }
    }
}

impl Default for Figures {
    fn default() -> Self {
        Figures::of(SWITCH_KEYS.map(|key| key.default))
    }
}

const SESSION_SILENCE: Duration = Duration::from_secs(15);
const MAX_SESSIONS: usize = 16;
/// The key ids one want keeps: a gateway's invented ones take no more memory.
const MAX_KEYS: usize = 1024;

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

    /// Up with nothing that could start it again: no switch stops it.
    fn blocks(&self) -> bool {
        !self.is_down()
            && self.state != UnitState::Deactivating
            && (!self.gateway_start || self.profiles.is_empty())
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

/// Whether a request could bring `target` up: it may start, and no member blocks it.
fn eligible(members: &[Member], target: &Member) -> bool {
    target.may_start() && !others_up(members, target).any(Member::blocks)
}

struct Session {
    heard: Duration,
    epoch: u64,
    wanted: BTreeSet<String>,
    in_flight: BTreeMap<String, u64>,
    queued: u64,
}

/// One line of the action log about a switch, by backend names.
pub struct Record {
    pub target: String,
    /// The key ids of the target's wants, `-` for a request with no key.
    pub keys: BTreeSet<String>,
    pub stopped: Vec<String>,
    pub outcome: &'static str,
}

struct Wanted {
    since: Duration,
    keys: BTreeSet<String>,
    /// Set: this want starts nothing more.
    refused: Option<&'static str>,
}

/// One switch: what it starts and what it stops for that.
struct Switch {
    target: String,
    profiles: Vec<String>,
    group: Option<String>,
    members: Vec<String>,
    /// The key ids of the first record.
    keys: BTreeSet<String>,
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
    Closing(Switch, Duration),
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
    figures: Figures,
    phase: Phase,
    sessions: BTreeMap<String, Session>,
    wants: BTreeMap<String, Wanted>,
    /// When each active member was first seen so.
    active_since: BTreeMap<String, Duration>,
    /// The last work seen at a member, or the end of its last answer as a report tells it.
    worked: BTreeMap<String, Duration>,
    /// When each target that failed did so: it is not started before the pause has passed.
    cooling: BTreeMap<String, Duration>,
    records: Vec<Record>,
    /// The instances of the last report or step, for [`Self::shown`].
    members: Vec<Member>,
}

/// One switch as a page shows it, by backend names.
pub struct Shown {
    pub phase: &'static str,
    pub target: String,
    pub stopping: Vec<String>,
}

impl Switcher {
    /// The epoch starts at the clock, so that one a gateway kept from before a restart
    /// of the manager does not confirm a new close.
    pub fn new(now: Duration) -> Self {
        Switcher {
            epoch: now.as_secs(),
            ..Switcher::default()
        }
    }

    /// The figures every judgement from now on goes by.
    pub fn set_figures(&mut self, figures: Figures) {
        self.figures = figures;
    }

    /// What is left of the pause of a target that failed.
    fn cooling_left(&self, now: Duration, name: &str) -> Option<Duration> {
        let failed = *self.cooling.get(name)?;
        (failed + self.figures.cooling)
            .checked_sub(now)
            .filter(|left| !left.is_zero())
    }

    /// The verb: remember what the session says, answer the state.
    pub fn report(&mut self, now: Duration, report: &Report, node: &dyn Node) -> Answer {
        let members = node.members().ok();
        self.remember(now, report, members.as_deref());
        if let Some(members) = &members {
            self.members.clone_from(members);
        }
        let closed = match &self.phase {
            Phase::Closing(switch, _) | Phase::Stopping(switch, _) => switch.members.clone(),
            _ => Vec::new(),
        };
        let mut answered = BTreeSet::new();
        let verdicts = report
            .wanted
            .iter()
            .filter(|w| answered.insert(w.profile.as_str()))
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
        for w in report.wanted.iter().filter(|w| wanted.contains(&w.profile)) {
            let want = self.wants.entry(w.profile.clone()).or_insert(Wanted {
                since: now,
                keys: BTreeSet::new(),
                refused: None,
            });
            if want.keys.len() < MAX_KEYS {
                let key = w.key_id.clone().unwrap_or_else(|| "-".to_string());
                want.keys.insert(key);
            }
        }
        let session = Session {
            heard: now,
            epoch: report.epoch,
            wanted,
            in_flight,
            queued: report.queued,
        };
        self.sessions.insert(report.session.clone(), session);
        self.end_wants();
        let Some(members) = members else {
            return;
        };
        self.see_work(now, members);
        for (name, age) in &report.idle {
            if find(members, name).is_some() {
                self.worked_at(name, now.saturating_sub(Duration::from_secs(*age)));
            }
        }
    }

    /// Restarts the idle clock of each member the reports show work at; a queued request,
    /// whose model is unknown, restarts none.
    fn see_work(&mut self, now: Duration, members: &[Member]) {
        for m in members {
            if self.has_work(now, m) {
                self.worked_at(&m.name, now);
            }
        }
    }

    /// The clock never goes back.
    fn worked_at(&mut self, name: &str, when: Duration) {
        let last = self.worked.entry(name.to_string()).or_default();
        *last = (*last).max(when);
    }

    /// Whether any of `members` is processing a request, one not asked counted so; each
    /// seen processing restarts its clock.
    fn processing<'a>(
        &mut self,
        now: Duration,
        slots: &dyn Slots,
        members: impl Iterator<Item = &'a Member>,
    ) -> bool {
        let mut any = false;
        for m in members {
            let busy = slots.is_processing(&m.name);
            if busy == Some(true) {
                self.worked_at(&m.name, now);
            }
            any |= busy.unwrap_or(true);
        }
        any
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
        let startable = || serving().filter(|m| eligible(members, m));
        if startable().next().is_none() {
            return refused(NOT_STARTABLE, self.figures.retry_after);
        }
        if let Some(key) = self.wants.get(profile).and_then(|w| w.refused) {
            return refused(key, self.figures.retry_after);
        }
        if startable().all(|m| self.cooling_left(now, &m.name).is_some()) {
            let soonest = serving().filter_map(|m| self.cooling_left(now, &m.name));
            let secs = soonest.min().map_or(0, |d| d.as_secs());
            return refused("engine-cooling", secs);
        }
        Verdict::Wait
    }

    /// The switch to show: the one under way, else the one the oldest want waits for, its
    /// members stayed or idle or not. A restore shows none.
    pub fn shown(&self, now: Duration) -> Option<Shown> {
        let shown = |phase, switch: &Switch, stopping: &[String]| Shown {
            phase,
            target: switch.target.clone(),
            stopping: stopping.to_vec(),
        };
        match &self.phase {
            Phase::Closing(switch, _) => Some(shown("waiting", switch, &switch.members)),
            Phase::Stopping(switch, _) => Some(shown("stopping", switch, &switch.members)),
            Phase::Starting(switch, _) => Some(shown("starting", switch, &[])),
            Phase::Restoring { .. } => None,
            Phase::Idle => self.waiting(now),
        }
    }

    fn waiting(&self, now: Duration) -> Option<Shown> {
        let members = &self.members;
        let mut wants: Vec<_> = self
            .wants
            .iter()
            .filter(|(_, w)| w.refused.is_none())
            .map(|(p, w)| (w.since, p))
            .collect();
        wants.sort();
        wants.into_iter().find_map(|(_, profile)| {
            let up = |m: &Member| {
                m.serves(profile) && matches!(m.state, UnitState::Active | UnitState::Activating)
            };
            if members.iter().any(up) {
                return None;
            }
            let target = members
                .iter()
                .filter(|m| {
                    m.serves(profile)
                        && m.is_down()
                        && eligible(members, m)
                        && self.cooling_left(now, &m.name).is_none()
                        && others_up(members, m).next().is_some()
                })
                .min_by_key(|m| (others_up(members, m).count(), &m.name))?;
            Some(Shown {
                phase: "waiting",
                target: target.name.clone(),
                stopping: others_up(members, target).map(|m| m.name.clone()).collect(),
            })
        })
    }

    /// Whether a profile is wanted or a switch is under way.
    pub fn is_busy(&self) -> bool {
        !self.wants.is_empty() || !self.is_idle()
    }

    /// Whether no switch is under way.
    pub fn is_idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    /// The members whose `/slots` the next [`Self::step`] would look at: those a switch
    /// could stop, once the reports show no work there.
    pub fn probes(&self, now: Duration, members: &[Member]) -> Vec<String> {
        let targets = match &self.phase {
            Phase::Idle => self.watched(now, members),
            Phase::Closing(switch, _) => find(members, &switch.target)
                .filter(|target| {
                    self.confirmed(now) && others_up(members, target).all(|m| self.quiet(now, m))
                })
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        let names: BTreeSet<&String> = targets
            .into_iter()
            .flat_map(|target| others_up(members, target))
            .map(|m| &m.name)
            .collect();
        names.into_iter().cloned().collect()
    }

    fn live(&self, now: Duration) -> impl Iterator<Item = &Session> {
        self.sessions
            .values()
            .filter(move |s| now.saturating_sub(s.heard) < SESSION_SILENCE)
    }

    /// Whether the reports show no work at `member`: nothing in flight there, nothing
    /// queued, and no want it serves.
    fn quiet(&self, now: Duration, member: &Member) -> bool {
        self.live(now).all(|s| s.queued == 0) && !self.has_work(now, member)
    }

    /// A request in flight at `member`, or a want it serves.
    fn has_work(&self, now: Duration, member: &Member) -> bool {
        self.live(now)
            .any(|s| s.in_flight.get(&member.name).is_some_and(|n| *n > 0))
            || self.wants.keys().any(|p| member.serves(p))
    }

    /// Whether every live session has seen the current close.
    fn confirmed(&self, now: Duration) -> bool {
        self.live(now).all(|s| s.epoch == self.epoch)
    }

    /// The records queued since the last take.
    pub fn take_records(&mut self) -> Vec<Record> {
        std::mem::take(&mut self.records)
    }

    fn keys_of(&self, profiles: &[String]) -> BTreeSet<String> {
        profiles
            .iter()
            .filter_map(|p| self.wants.get(p))
            .flat_map(|w| w.keys.iter().cloned())
            .collect()
    }

    fn log(&mut self, switch: &Switch, outcome: &'static str) {
        self.records.push(Record {
            target: switch.target.clone(),
            keys: switch.keys.clone(),
            stopped: switch.members.clone(),
            outcome,
        });
    }

    /// The first line of a switch: its first stop or, with none, its start is asked.
    fn log_asked(&mut self, switch: &mut Switch) {
        switch.keys = self.keys_of(&switch.profiles);
        self.log(switch, "asked");
    }

    /// The thread's second.
    pub fn step(&mut self, now: Duration, node: &mut dyn Node, slots: &dyn Slots) {
        let Ok(members) = node.members() else {
            return;
        };
        self.observe(now, &members);
        self.members.clone_from(&members);
        self.phase = match std::mem::take(&mut self.phase) {
            Phase::Idle => self.begin(now, node, slots, &members),
            Phase::Closing(switch, since) => {
                self.closing(now, node, slots, &members, switch, since)
            }
            Phase::Stopping(switch, since) => self.stopping(now, node, &members, switch, since),
            Phase::Starting(switch, since) => self.starting(now, node, &members, switch, since),
            Phase::Restoring {
                switch,
                after_target,
                since,
            } => {
                let limit = self.figures.stop;
                restoring(now, node, &members, switch, after_target, since, limit)
            }
        };
    }

    fn observe(&mut self, now: Duration, members: &[Member]) {
        self.expire_sessions(now);
        self.end_wants();
        let pause = self.figures.cooling;
        self.cooling.retain(|_, failed| *failed + pause > now);
        let active = |name: &str| find(members, name).is_some_and(|m| m.state == UnitState::Active);
        self.active_since.retain(|name, _| active(name));
        self.worked.retain(|name, _| active(name));
        for m in members.iter().filter(|m| m.state == UnitState::Active) {
            self.active_since.entry(m.name.clone()).or_insert(now);
        }
        self.see_work(now, members);
    }

    /// Whether a switch to `target` may begin now, its members' `/slots` apart.
    fn can_begin(&self, now: Duration, members: &[Member], target: &Member) -> bool {
        // The stay counts from the first sight of active, the idle time from the latest
        // of that and the last work.
        let rested = |m: &Member| {
            self.active_since.get(&m.name).is_some_and(|since| {
                let quiet_since = self.worked.get(&m.name).map_or(*since, |w| *since.max(w));
                now.saturating_sub(*since) >= self.figures.stay
                    && now.saturating_sub(quiet_since) >= self.figures.idle
            })
        };
        self.could_begin(now, members, target)
            && others_up(members, target).all(|m| rested(m) && self.quiet(now, m))
    }

    /// [`Self::can_begin`], however long the others have run or been without work.
    fn could_begin(&self, now: Duration, members: &[Member], target: &Member) -> bool {
        target.may_start()
            && target.is_down()
            && self.cooling_left(now, &target.name).is_none()
            && others_up(members, target)
                .all(|m| m.state == UnitState::Active && !m.rekeying && !m.blocks())
    }

    /// The targets whose others have their `/slots` looked at with no switch under way.
    /// With an idle time, a request seen there restarts the clock, so they are looked at
    /// while it runs too.
    fn watched<'a>(&self, now: Duration, members: &'a [Member]) -> Vec<&'a Member> {
        match self.figures.idle.is_zero() {
            true => self.candidates(now, members, Self::can_begin),
            false => self.candidates(now, members, Self::could_begin),
        }
    }

    /// The targets a switch could begin with: the profile wanted longest first; of its
    /// instances the one that stops fewest, then the lowest id.
    fn candidates<'a>(
        &self,
        now: Duration,
        members: &'a [Member],
        fits: fn(&Self, Duration, &[Member], &Member) -> bool,
    ) -> Vec<&'a Member> {
        let mut wants: Vec<_> = self
            .wants
            .iter()
            .filter(|(_, w)| w.refused.is_none())
            .map(|(p, w)| (w.since, p))
            .collect();
        wants.sort();
        wants
            .into_iter()
            .flat_map(|(_, profile)| {
                let up = |m: &Member| {
                    m.serves(profile)
                        && matches!(m.state, UnitState::Active | UnitState::Activating)
                };
                let mut targets: Vec<&Member> = match members.iter().any(up) {
                    true => Vec::new(),
                    false => members
                        .iter()
                        .filter(|m| m.serves(profile) && fits(self, now, members, m))
                        .collect(),
                };
                targets.sort_by_key(|m| (others_up(members, m).count(), &m.name));
                targets
            })
            .collect()
    }

    fn begin(
        &mut self,
        now: Duration,
        node: &mut dyn Node,
        slots: &dyn Slots,
        members: &[Member],
    ) -> Phase {
        if !self.figures.idle.is_zero() {
            let watched = self.watched(now, members);
            let others = watched.iter().flat_map(|t| others_up(members, t));
            self.processing(now, slots, others);
        }
        let target = self
            .candidates(now, members, Self::can_begin)
            .into_iter()
            .find(|target| !self.processing(now, slots, others_up(members, target)));
        let Some(target) = target else {
            return Phase::Idle;
        };
        let mut switch = Switch {
            keys: BTreeSet::new(),
            target: target.name.clone(),
            profiles: target.profiles.clone(),
            group: target.group.clone(),
            members: others_up(members, target).map(|m| m.name.clone()).collect(),
            asked: Vec::new(),
            by_hand: BTreeSet::new(),
        };
        if switch.members.is_empty() {
            self.log_asked(&mut switch);
            return self.start_target(now, node, switch);
        }
        self.epoch = self.epoch.saturating_add(1);
        Phase::Closing(switch, now)
    }

    /// The members are closed: they are stopped on the confirmation, and any work there
    /// reopens them.
    fn closing(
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
        let others: Vec<&Member> = others_up(members, target).collect();
        if !self.wants.keys().any(|p| target.serves(p))
            || !target.may_start()
            || !target.is_down()
            || target.group != switch.group
            || switch.joined(members)
            || others.iter().any(|m| m.blocks() || !self.quiet(now, m))
        {
            return Phase::Idle;
        }
        if !self.confirmed(now) || others.iter().any(|m| m.state != UnitState::Active) {
            return match now.saturating_sub(since) < self.figures.close {
                true => Phase::Closing(switch, since),
                false => Phase::Idle,
            };
        }
        if self.processing(now, slots, others.iter().copied()) {
            return Phase::Idle;
        }
        switch.members = others.iter().map(|m| m.name.clone()).collect();
        self.log_asked(&mut switch);
        for name in &switch.members {
            if node.stop(name).is_err() {
                self.fail_stop(now, &switch);
                return restore(switch, false, now);
            }
            switch.asked.push(name.clone());
        }
        Phase::Stopping(switch, now)
    }

    fn stopping(
        &mut self,
        now: Duration,
        node: &mut dyn Node,
        members: &[Member],
        switch: Switch,
        since: Duration,
    ) -> Phase {
        let moved = find(members, &switch.target).is_some_and(|m| m.group != switch.group);
        if moved || switch.joined(members) {
            self.log(&switch, "abandoned");
            return Phase::Idle;
        }
        if all_down(members, &switch.asked) {
            if find(members, &switch.target).is_some_and(Member::may_start) {
                return self.start_target(now, node, switch);
            }
            self.log(&switch, "abandoned");
            return restore(switch, false, now);
        }
        if now.saturating_sub(since) < self.figures.stop {
            return Phase::Stopping(switch, since);
        }
        self.fail_stop(now, &switch);
        restore(switch, false, now)
    }

    fn fail_stop(&mut self, now: Duration, switch: &Switch) {
        self.log(switch, "failed");
        self.refuse(&switch.profiles, FAILED);
        self.cooling.insert(switch.target.clone(), now);
    }

    fn start_target(&mut self, now: Duration, node: &mut dyn Node, switch: Switch) -> Phase {
        if node.start(&switch.target).is_ok() {
            return Phase::Starting(switch, now);
        }
        // Nothing came up, so the restore waits for nothing.
        self.fail_start(now, node, &switch);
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
            Some(UnitState::Active) => {
                self.log(&switch, "ok");
                return Phase::Idle;
            }
            // A load that fails reads `failed`: this is a person's stop.
            Some(UnitState::Inactive) => {
                self.log(&switch, "person");
                self.refuse(&switch.profiles, NOT_STARTABLE);
                return Phase::Idle;
            }
            Some(UnitState::Failed) | None => {}
            _ if now.saturating_sub(since) < self.figures.start => {
                return Phase::Starting(switch, since)
            }
            _ => {}
        }
        self.fail_start(now, node, &switch);
        restore(switch, true, now)
    }

    fn fail_start(&mut self, now: Duration, node: &mut dyn Node, switch: &Switch) {
        self.log(switch, "failed");
        // A stop that cannot be asked leaves the cooling to hold the target.
        let _ = node.stop(&switch.target);
        self.cooling.insert(switch.target.clone(), now);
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
        match std::mem::take(&mut self.phase) {
            Phase::Idle => {}
            // A close has written no line yet, so it ends with none.
            Phase::Closing(switch, _) if switch.target == name => {
                self.refuse(&switch.profiles, NOT_STARTABLE);
            }
            Phase::Stopping(switch, _) | Phase::Starting(switch, _) if switch.target == name => {
                self.log(&switch, "person");
                self.refuse(&switch.profiles, NOT_STARTABLE);
            }
            // A restore has given its target up: its members are still brought back.
            mut phase => {
                if let Phase::Closing(switch, _)
                | Phase::Stopping(switch, _)
                | Phase::Starting(switch, _)
                | Phase::Restoring { switch, .. } = &mut phase
                {
                    switch.by_hand.insert(name.to_string());
                }
                self.phase = phase;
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
    limit: Duration,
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
    if switch.asked.is_empty() || now.saturating_sub(since) >= limit {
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
