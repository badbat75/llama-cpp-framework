//! The source's answer, typed and checked (ARCHITECTURE.md, "Where its
//! configuration comes from"). A field that fails its rule makes the whole answer
//! no answer, so a half-read answer never replaces the last good one.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::net::SocketAddr;

use pai_core::client::GatewayConfig;

/// The state word of a backend, as the manager names it. Only `running` is probed
/// and routed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendState {
    Running,
    Starting,
    Stopping,
    Stopped,
    Failed,
}

impl BackendState {
    /// The word the source names the state by.
    #[cfg(unix)]
    pub(crate) fn word(self) -> &'static str {
        match self {
            BackendState::Running => "running",
            BackendState::Starting => "starting",
            BackendState::Stopping => "stopping",
            BackendState::Stopped => "stopped",
            BackendState::Failed => "failed",
        }
    }

    fn from_word(word: &str) -> Option<BackendState> {
        Some(match word {
            "running" => BackendState::Running,
            "starting" => BackendState::Starting,
            "stopping" => BackendState::Stopping,
            "stopped" => BackendState::Stopped,
            "failed" => BackendState::Failed,
            _ => return None,
        })
    }
}

/// A key the source holds: its id and the SHA-256 of its text. Its `Debug` leaves
/// the hash out.
#[derive(Clone)]
pub struct Key {
    pub id: String,
    pub sha256: String,
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Key")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// A model an instance serves: the name clients send and the profile it is.
#[derive(Debug, Clone)]
pub struct Model {
    pub name: String,
    pub profile: String,
    /// The configuration's id (the Shadow's), when the source says it.
    pub config: Option<String>,
    pub tags: Vec<String>,
    /// What the model is used for, as the source says it.
    // Read by the synopsis alone, which is not on Windows yet (GW8e).
    #[cfg_attr(not(unix), allow(dead_code))]
    pub usage: Option<String>,
}

/// What a request's line says of what serves it: fixed when the backend is
/// picked, so a change during the answer does not move it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Served {
    /// The configuration of the served name (SH2).
    pub config: Option<String>,
    pub engine_version: Option<String>,
    pub settings: Option<String>,
}

/// The engine version and settings hash the source says of each name, by
/// (backend, name); the configuration is the model's own.
pub(crate) fn said(config: &GatewayConfig) -> HashMap<(String, String), Served> {
    let mut all = HashMap::new();
    for backend in &config.backends {
        for model in &backend.models {
            let served = Served {
                config: None,
                engine_version: backend.engine_version.clone(),
                settings: model.settings.clone(),
            };
            all.insert((backend.name.clone(), model.name.clone()), served);
        }
    }
    all
}

/// One instance of the answer.
#[derive(Debug, Clone)]
pub struct Backend {
    pub name: String,
    pub address: SocketAddr,
    pub state: BackendState,
    pub models: Vec<Model>,
    /// The manager's word that a request may start it.
    pub startable: bool,
}

/// The whole answer: the keys and the backends, every field checked.
#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub keys: Vec<Key>,
    pub backends: Vec<Backend>,
    /// The node holds no key (ARCHITECTURE.md, "No key, no header"): a keyless
    /// answer carries no keys, and its requests pass without a credential.
    pub keyless: bool,
}

impl Answer {
    /// The answer the source gave, when every field passes its rule; `None` when
    /// one does not, when `keyless` is set with a key, or when a key id or a
    /// backend name is given twice.
    pub fn from_config(config: &GatewayConfig) -> Option<Answer> {
        if config.keyless && !config.keys.is_empty() {
            return None;
        }
        let keys = config
            .keys
            .iter()
            .map(|key| {
                (pai_core::ids::is_generated_id(&key.id) && is_hash(&key.sha256)).then(|| Key {
                    id: key.id.clone(),
                    sha256: key.sha256.clone(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let backends = config
            .backends
            .iter()
            .map(|backend| {
                if backend.name.is_empty() {
                    return None;
                }
                let models = backend
                    .models
                    .iter()
                    .map(|model| {
                        (!model.name.is_empty() && !model.profile.is_empty()).then(|| Model {
                            name: model.name.clone(),
                            profile: model.profile.clone(),
                            config: model.config.clone(),
                            tags: model.tags.clone(),
                            usage: model.usage.clone(),
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                let address: SocketAddr = backend.address.parse().ok()?;
                (address.port() != 0).then_some(())?;
                Some(Backend {
                    name: backend.name.clone(),
                    address,
                    state: BackendState::from_word(&backend.state)?,
                    models,
                    startable: backend.startable,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let key_ids: BTreeSet<&str> = keys.iter().map(|key| key.id.as_str()).collect();
        let backend_names: BTreeSet<&str> = backends.iter().map(|b| b.name.as_str()).collect();
        if key_ids.len() != keys.len() || backend_names.len() != backends.len() {
            return None;
        }
        Some(Answer {
            keys,
            backends,
            keyless: config.keyless,
        })
    }
}

/// Whether `text` is a SHA-256 in lowercase hex, as the record keeps it.
fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
