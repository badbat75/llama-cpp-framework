//! The manager as the gateway's source (ARCHITECTURE.md, "One node: the
//! manager"): the `GatewayConfig` read over the manager's client. A source made
//! with `with_connector` holds no connection until its first call, and drops the one a
//! failed call used, so the next call connects again.

use std::sync::Mutex;

use pai_core::client::{ClientError, GatewayConfig, ManagerClient};

use crate::Source;

/// A connection to the manager.
pub type Client = Box<dyn ManagerClient + Send + Sync>;

/// How a source connects to the manager, called when it has no connection.
pub type Connect = Box<dyn Fn() -> Result<Client, ClientError> + Send + Sync>;

/// The source that reads the answer from the manager, through its client.
pub struct ManagerSource {
    client: Mutex<Option<Client>>,
    /// `EngineSync`'s own connection: a pull may take seconds.
    sync_client: Mutex<Option<Client>>,
    connect: Option<Connect>,
}

impl ManagerSource {
    /// The source over `client`, the manager's connection of this process.
    pub fn new(client: Client) -> ManagerSource {
        ManagerSource {
            client: Mutex::new(Some(client)),
            sync_client: Mutex::new(None),
            connect: None,
        }
    }

    /// The source that connects with `connect` when it has no connection.
    pub fn with_connector(
        connect: impl Fn() -> Result<Client, ClientError> + Send + Sync + 'static,
    ) -> ManagerSource {
        ManagerSource {
            client: Mutex::new(None),
            sync_client: Mutex::new(None),
            connect: Some(Box::new(connect)),
        }
    }

    /// `ask` over the connection in `slot`, made first when there is none.
    fn over<T>(
        &self,
        slot: &Mutex<Option<Client>>,
        ask: impl FnOnce(&Client) -> Result<T, ClientError>,
    ) -> Result<T, ClientError> {
        let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            let connect = self.connect.as_ref().ok_or(ClientError::Unavailable)?;
            *slot = Some(connect()?);
        }
        let Some(client) = slot.as_ref() else {
            return Err(ClientError::Unavailable);
        };
        let answer = ask(client);
        // A refusal is the manager's answer on a live connection; any other failure
        // may have lost the connection, so the next call connects again.
        let lost = match &answer {
            Ok(_) | Err(ClientError::NotAuthorized) => false,
            Err(_) => true,
        };
        if lost && self.connect.is_some() {
            *slot = None;
        }
        answer
    }
}

impl Source for ManagerSource {
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
        self.over(&self.client, |client| client.gateway_config())
    }

    fn engine_sync(&self, report: &str) -> Result<String, ClientError> {
        self.over(&self.sync_client, |client| client.engine_sync(report))
    }
}
