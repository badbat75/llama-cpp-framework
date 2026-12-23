//! Which backend serves a request (ARCHITECTURE.md, "Balancing"): the healthy
//! backends that serve the name under one profile; the model loaded or sleeping
//! first, then loading, then the rest; the fewest requests in flight; then the one
//! served longest ago, then the name. When no healthy backend serves the name, a
//! Strata backend that lists nothing and is configured for it, so that the request
//! starts its engine again. What a backend has in
//! flight is counted by a [`Slot`], released when it is dropped.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use crate::affinity::ConversationKey;
use crate::state::Backend;
use crate::Shared;

/// What this gateway has in flight at one backend, and when it last chose it.
#[derive(Default)]
pub(crate) struct Load {
    in_flight: usize,
    last_served: u64,
}

impl Load {
    /// The requests this gateway has in flight at the backend now.
    pub(crate) fn in_flight(&self) -> usize {
        self.in_flight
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
}

impl Shared {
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
        let listed = answer.backends.iter().any(|backend| {
            backend.state == crate::state::BackendState::Running
                && backend.models.iter().any(|m| m.name == model)
        });
        let mut serving: Vec<(&Backend, &str)> = answer
            .backends
            .iter()
            .filter(|backend| {
                !table.gate.blocks(&backend.name) && table.routable(backend).contains(model)
            })
            .filter_map(|backend| {
                let profile = backend.models.iter().find(|m| m.name == model)?;
                Some((backend, profile.profile.as_str()))
            })
            .collect();
        // The fallback: only with no healthy backend, and never one already tried.
        if serving.is_empty() {
            serving = answer
                .backends
                .iter()
                .filter(|backend| {
                    !table.gate.blocks(&backend.name)
                        && table.answers_empty(backend)
                        && !tried.contains(&backend.name)
                })
                .filter_map(|backend| {
                    let profile = backend.models.iter().find(|m| m.name == model)?;
                    Some((backend, profile.profile.as_str()))
                })
                .collect();
        }
        serving.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        // One name on two profiles is one profile's: the first backend by name decides.
        let Some(&(_, first)) = serving.first() else {
            return if listed {
                Choice::NoneUp
            } else {
                Choice::NotListed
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
            generation,
            restamped,
        })
    }
}
