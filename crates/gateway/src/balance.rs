//! Which backend serves a request (ARCHITECTURE.md, "Balancing"): the healthy
//! backends that serve the name under one profile; the model loaded or sleeping
//! first, then loading, then the rest; the fewest requests in flight; then the one
//! served longest ago, then the name. When no healthy backend serves the name, a
//! Strata backend that lists nothing and is configured for it, so that the request
//! starts its engine again. What a backend has in
//! flight is counted by a [`Slot`], released when it is dropped.

use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use crate::affinity::ConversationKey;
use crate::state::{Answer, Backend, BackendState, Model, Served};
use crate::{Shared, Table};

/// What this gateway has in flight at one backend, and when it last chose it.
#[derive(Default)]
pub(crate) struct Load {
    in_flight: usize,
    last_served: u64,
    /// When a request last left it.
    last_ended: Option<Instant>,
}

impl Load {
    /// The requests this gateway has in flight at the backend now.
    pub(crate) fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// Whole seconds from the end of the last request to `now`; `None` before the first.
    pub(crate) fn idle_secs(&self, now: Instant) -> Option<u64> {
        Some(now.saturating_duration_since(self.last_ended?).as_secs())
    }
}

/// A request in flight at a backend: the count falls when the slot is dropped.
/// The conversation key of the request (GW5e), when the choice made one: the
/// entry's clock restarts and its hold lifts when the slot is dropped.
pub(crate) struct Slot {
    shared: Arc<Shared>,
    backend: String,
    conversation: Option<ConversationKey>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut table = self.shared.lock();
        if let Some(load) = table.load.get_mut(&self.backend) {
            load.in_flight = load.in_flight.saturating_sub(1);
            load.last_ended = Some(Instant::now());
        }
        if let Some(key) = self.conversation {
            table.affinity.release(key, Instant::now());
        }
    }
}

/// The backend a request goes to, with the slot that counts it.
pub(crate) struct Chosen {
    pub name: String,
    pub address: SocketAddr,
    /// The profile the name is served under here: a retry keeps it.
    pub profile: String,
    /// What serves the name here, fixed at the choice.
    pub served: Box<Served>,
    /// The generation of the backend's health when it was chosen.
    pub generation: u64,
    pub slot: Slot,
    /// Set when this retry re-stamped the conversation's entry.
    pub restamped: Option<Restamp>,
}

/// A retry's re-stamp: the conversation and the backend its entry named before.
pub(crate) struct Restamp {
    pub key: ConversationKey,
    pub before: Option<String>,
}

/// The outcome of a choice.
pub(crate) enum Choice {
    Chosen(Chosen),
    /// No running backend lists the name.
    NotListed,
    /// A running backend lists it, none is up.
    NoneUp,
    /// Every backend that serves it has been tried.
    NoneLeft,
    /// Only an engine that is not serving could answer: the request is held.
    Hold,
}

/// What a tag asked for resolves to.
pub(crate) enum Tagged {
    /// The served name the request goes on with.
    Name(String),
    /// Names carry the tag, none can be served now.
    NoneUp,
    /// No name a request could find carries it.
    NotListed,
}

/// Every row of each name, the backends by name.
fn rows_by_name(answer: &Answer) -> HashMap<&str, Vec<&Model>> {
    let mut backends: Vec<&Backend> = answer.backends.iter().collect();
    backends.sort_by(|a, b| a.name.cmp(&b.name));
    let mut rows: HashMap<&str, Vec<&Model>> = HashMap::new();
    for model in backends.into_iter().flat_map(|backend| &backend.models) {
        rows.entry(&model.name).or_default().push(model);
    }
    rows
}

/// Where a request for a name stands (ARCHITECTURE.md "Switching engines", "In the
/// gateway"): the first of the five rules that applies.
pub(crate) enum Stance {
    /// A backend can be chosen now.
    Go,
    /// A running backend that is not closed is down, or up without the name.
    Down,
    /// Closed, not probed yet, on its way up or down, or startable: the request
    /// wants `profile`, the first such row's by name.
    Hold { profile: String, closed: bool },
    /// No backend that could serve it.
    NotListed,
}

impl Table {
    /// The backends that could be chosen for `model` now, by name, each with the
    /// profile it serves it under.
    fn serving<'a>(
        &self,
        answer: &'a Answer,
        model: &str,
        tried: &[String],
    ) -> Vec<(&'a Backend, &'a str)> {
        let under = |backend: &'a Backend| {
            let profile = backend.models.iter().find(|m| m.name == model)?;
            Some((backend, profile.profile.as_str()))
        };
        let mut serving: Vec<(&Backend, &str)> = answer
            .backends
            .iter()
            .filter(|backend| {
                !self.gate.blocks(&backend.name) && self.routable(backend).contains(model)
            })
            .filter_map(under)
            .collect();
        // The fallback: only with no healthy backend, and never one already tried.
        if serving.is_empty() {
            serving = answer
                .backends
                .iter()
                .filter(|backend| {
                    !self.gate.blocks(&backend.name)
                        && self.answers_empty(backend)
                        && !tried.contains(&backend.name)
                })
                .filter_map(under)
                .collect();
        }
        serving.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        serving
    }

    /// The tags of `name`, whose rows are `rows`: those of the profile the
    /// balance would serve it under now, else of the one a held request would
    /// want, else of the first row. The balance is asked only for a name whose
    /// rows disagree, so a long list stays one pass.
    fn tags_under<'a>(&self, answer: &Answer, name: &str, rows: &[&'a Model]) -> &'a [String] {
        let mut row = rows.first();
        if rows.iter().any(|other| other.tags != rows[0].tags) {
            let profile = match self.serving(answer, name, &[]).first() {
                Some(&(_, profile)) => Some(profile.to_string()),
                None => match self.stance(answer, name) {
                    Stance::Hold { profile, .. } => Some(profile),
                    _ => None,
                },
            };
            if let Some(profile) = profile {
                row = rows.iter().find(|model| model.profile == profile);
            }
        }
        row.map_or(&[], |model| &model.tags)
    }

    pub(crate) fn stance(&self, answer: &Answer, model: &str) -> Stance {
        if !self.serving(answer, model, &[]).is_empty() {
            return Stance::Go;
        }
        let unprobed = |backend: &Backend| {
            self.health
                .get(&backend.name)
                .is_none_or(|health| health.address != backend.address || health.unprobed())
        };
        let mut held: Vec<(&str, &str, bool)> = Vec::new();
        for backend in &answer.backends {
            let Some(row) = backend.models.iter().find(|m| m.name == model) else {
                continue;
            };
            let closed = self.gate.blocks(&backend.name);
            let waits = closed
                || match backend.state {
                    BackendState::Running if unprobed(backend) => true,
                    BackendState::Running => return Stance::Down,
                    BackendState::Starting | BackendState::Stopping => true,
                    BackendState::Stopped | BackendState::Failed => backend.startable,
                };
            if waits {
                held.push((&backend.name, &row.profile, closed));
            }
        }
        match held.iter().min_by_key(|(name, ..)| *name) {
            Some((_, profile, _)) => Stance::Hold {
                profile: (*profile).to_string(),
                closed: held.iter().any(|(.., closed)| *closed),
            },
            None => Stance::NotListed,
        }
    }

    /// Whether a backend can be chosen now for a name it serves under `profile`.
    pub(crate) fn serves_now(&self, profile: &str) -> bool {
        let Some(answer) = &self.answer else {
            return false;
        };
        answer
            .backends
            .iter()
            .flat_map(|backend| &backend.models)
            .filter(|model| model.profile == profile)
            .any(|model| !self.serving(answer, &model.name, &[]).is_empty())
    }
}

impl Shared {
    /// Where a request for `model` stands now.
    pub(crate) fn stance(&self, model: &str) -> Stance {
        let table = self.lock();
        match &table.answer {
            Some(answer) => table.stance(answer, model),
            None => Stance::NotListed,
        }
    }

    /// Each of `names` with the tags it is listed with ([`Table::tags_under`]).
    pub(crate) fn tagged(&self, names: BTreeSet<String>) -> Vec<(String, Vec<String>)> {
        let table = self.lock();
        let Some(answer) = &table.answer else {
            return names.into_iter().map(|name| (name, Vec::new())).collect();
        };
        let rows = rows_by_name(answer);
        names
            .into_iter()
            .map(|name| {
                let rows = rows.get(name.as_str()).map_or(&[][..], Vec::as_slice);
                let tags = table.tags_under(answer, &name, rows).to_vec();
                (name, tags)
            })
            .collect()
    }

    /// The one name a request for `tag` goes on with, among those a backend can
    /// serve now: the readiest, a backend that lists nothing last, then the first
    /// by name. It holds and wants nothing.
    pub(crate) fn resolve(&self, tag: &str) -> Tagged {
        let table = self.lock();
        let Some(answer) = &table.answer else {
            return Tagged::NotListed;
        };
        let carries = |tags: &[String]| tags.iter().any(|held| held == tag);
        let mut best = None;
        let mut known = false;
        for (name, rows) in rows_by_name(answer) {
            if !rows.iter().any(|row| carries(&row.tags))
                || !carries(table.tags_under(answer, name, &rows))
            {
                continue;
            }
            let serving = table.serving(answer, name, &[]);
            let Some(&(_, first)) = serving.first() else {
                known |= !matches!(table.stance(answer, name), Stance::NotListed);
                continue;
            };
            let rank = serving
                .iter()
                .filter(|(_, profile)| *profile == first)
                .filter_map(|(backend, _)| {
                    table
                        .health
                        .get(&backend.name)?
                        .listed()?
                        .get(name)
                        .copied()
                })
                .min();
            let candidate = (rank.is_none(), rank, name);
            if best.is_none_or(|held| candidate < held) {
                best = Some(candidate);
            }
        }
        match best {
            Some((.., name)) => Tagged::Name(name.to_string()),
            None if known => Tagged::NoneUp,
            None => Tagged::NotListed,
        }
    }

    /// Adds to `names` those a request would be held for now. A name already in
    /// it is not judged again.
    pub(crate) fn add_held_names(&self, names: &mut BTreeSet<String>) {
        let table = self.lock();
        let Some(answer) = &table.answer else {
            return;
        };
        for model in answer.backends.iter().flat_map(|backend| &backend.models) {
            if !names.contains(&model.name)
                && matches!(table.stance(answer, &model.name), Stance::Hold { .. })
            {
                names.insert(model.name.clone());
            }
        }
    }

    /// A slot at `backend` again, for an answer already in hand.
    pub(crate) fn occupy(self: &Arc<Self>, backend: &str) -> Slot {
        let mut table = self.lock();
        table.load.entry(backend.to_string()).or_default().in_flight += 1;
        drop(table);
        Slot {
            shared: self.clone(),
            backend: backend.to_string(),
            conversation: None,
        }
    }

    /// The backend for `model`, other than the `tried` ones, under `profile` when
    /// one is given (a retry keeps the first choice's); the choice is counted in
    /// flight at once, under the same lock. `key` is the conversation's (GW5): a
    /// first choice goes to the backend the conversation last chose while that
    /// backend still serves the model, and the choice is stored.
    pub(crate) fn choose(
        self: &Arc<Self>,
        model: &str,
        tried: &[String],
        profile: Option<&str>,
        key: Option<ConversationKey>,
    ) -> Choice {
        let mut table = self.lock();
        let Some(answer) = table.answer.clone() else {
            return Choice::NotListed;
        };
        let serving = table.serving(&answer, model, tried);
        // One name on two profiles is one profile's: the first backend by name decides.
        let Some(&(_, first)) = serving.first() else {
            return match table.stance(&answer, model) {
                Stance::Hold { .. } => Choice::Hold,
                Stance::NotListed => Choice::NotListed,
                Stance::Go | Stance::Down => Choice::NoneUp,
            };
        };
        let group = profile.unwrap_or(first);
        // GW5 (ARCHITECTURE.md, "Balancing"): the conversation's stickiness, only
        // when two or more backends serve the model under the profile: with one
        // backend the usual choice lands there anyway. A first choice (no `tried`)
        // goes to the backend the conversation last chose; a retry keeps the
        // profile, skips what failed, and re-stamps the entry on the backend it
        // chose (GW5h).
        let stickiness = serving
            .iter()
            .filter(|(_, profile)| *profile == group)
            .count()
            >= 2;
        let mut affinity = false;
        let mut sticky = None;
        if let Some(key) = key.filter(|_| tried.is_empty()) {
            affinity = stickiness;
            if affinity {
                sticky = table.affinity.get(key, Instant::now()).filter(|name| {
                    serving
                        .iter()
                        .any(|(backend, profile)| backend.name == *name && *profile == group)
                });
            }
        }
        let rank = |backend: &Backend| {
            table
                .health
                .get(&backend.name)
                .and_then(|health| health.listed()?.get(model).copied())
        };
        let best = sticky
            .as_deref()
            .and_then(|name| {
                serving
                    .iter()
                    .copied()
                    .find(|(backend, profile)| backend.name == *name && *profile == group)
            })
            .or_else(|| {
                serving
                    .iter()
                    .copied()
                    .filter(|(backend, profile)| {
                        *profile == group && !tried.contains(&backend.name)
                    })
                    .min_by_key(|(backend, _)| {
                        let load = table.load.get(&backend.name);
                        (
                            rank(backend),
                            load.map_or(0, |l| l.in_flight),
                            load.map_or(0, |l| l.last_served),
                        )
                    })
            })
            .map(|(backend, _)| (backend.name.clone(), backend.address));
        let Some((name, address)) = best else {
            return Choice::NoneLeft;
        };
        let mut restamped = None;
        if let Some(key) = key.filter(|_| affinity) {
            table.affinity.set(key, &name, Instant::now());
            // GW5e: the request holds the entry until its slot drops.
            table.affinity.hold(key);
        } else if let Some(key) = key.filter(|_| !tried.is_empty() && stickiness) {
            // GW5h: a retry re-stamps the entry on the backend it chose, so the
            // conversation's next turn sticks to it. The retry takes no hold and
            // its slot carries no conversation: it moves the entry, it does not
            // open a new turn.
            let before = table.affinity.get(key, Instant::now());
            restamped = Some(Restamp { key, before });
            table.affinity.set(key, &name, Instant::now());
        }
        let mut what = table
            .said
            .get(&(name.clone(), model.to_string()))
            .cloned()
            .unwrap_or_default();
        what.config = serving
            .iter()
            .find(|(backend, _)| backend.name == name)
            .and_then(|(backend, _)| backend.models.iter().find(|m| m.name == model))
            .and_then(|m| m.config.clone());
        let generation = table
            .health
            .get(&name)
            .map_or(0, |health| health.generation());
        table.served += 1;
        let served = table.served;
        let load = table.load.entry(name.clone()).or_default();
        load.in_flight += 1;
        load.last_served = served;
        drop(table);
        Choice::Chosen(Chosen {
            slot: Slot {
                shared: self.clone(),
                backend: name.clone(),
                conversation: key.filter(|_| affinity),
            },
            name,
            address,
            profile: group.to_string(),
            served: Box::new(what),
            generation,
            restamped,
        })
    }
}
