//! Which backend serves a request (ARCHITECTURE.md, "Balancing"): the healthy
//! backends that serve the name under one profile; the model loaded or sleeping
//! first, then loading, then the rest; the fewest requests in flight; then the one
//! served longest ago, then the name. What a backend has in
//! flight is counted by a [`Slot`], released when it is dropped.

use std::net::SocketAddr;
use std::sync::Arc;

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
pub(crate) struct Slot {
    shared: Arc<Shared>,
    backend: String,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut table = self.shared.lock();
        if let Some(load) = table.load.get_mut(&self.backend) {
            load.in_flight = load.in_flight.saturating_sub(1);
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
        }
    }

    /// The backend for `model`, other than the `tried` ones, under `profile` when
    /// one is given (a retry keeps the first choice's); the choice is counted in
    /// flight at once, under the same lock.
    pub(crate) fn choose(
        self: &Arc<Self>,
        model: &str,
        tried: &[String],
        profile: Option<&str>,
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
            .filter(|backend| table.routable(backend).contains(model))
            .filter_map(|backend| {
                let profile = backend.models.iter().find(|m| m.name == model)?;
                Some((backend, profile.profile.as_str()))
            })
            .collect();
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
        let rank = |backend: &Backend| {
            table
                .health
                .get(&backend.name)
                .and_then(|health| health.listed()?.get(model).copied())
        };
        let best = serving
            .iter()
            .filter(|(backend, profile)| *profile == group && !tried.contains(&backend.name))
            .min_by_key(|(backend, _)| {
                let load = table.load.get(&backend.name);
                (
                    rank(backend),
                    load.map_or(0, |l| l.in_flight),
                    load.map_or(0, |l| l.last_served),
                )
            })
            .map(|(backend, _)| (backend.name.clone(), backend.address));
        let Some((name, address)) = best else {
            return Choice::NoneLeft;
        };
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
            },
            name,
            address,
            profile: group.to_string(),
            generation,
        })
    }
}
