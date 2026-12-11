//! GW3b: the manager as the source (ARCHITECTURE.md, "One node: the manager"):
//! `ManagerSource` hands the client's `GatewayConfig` on, and its failure too.

mod common;

use pai_core::client::{ClientError, GatewayConfig, InstanceState, ManagerClient, ManagerFile};
use pai_gateway::manager::ManagerSource;
use pai_gateway::Source;
use serde_json::json;

/// A manager client that answers `gateway_config` and refuses every other call.
struct Fake {
    answer: Result<GatewayConfig, ClientError>,
}

impl ManagerClient for Fake {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Err(ClientError::Unavailable)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Err(ClientError::Unavailable)
    }
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
        self.answer.clone()
    }
}

#[test]
fn gw3b_manager_source_passes_the_answer_on() {
    let answer = GatewayConfig {
        revision: "rev-7".into(),
        keys: vec![],
        options: json!({}),
        backends: vec![],
        keyless: false,
    };
    let source = ManagerSource::new(Box::new(Fake {
        answer: Ok(answer.clone()),
    }));
    assert_eq!(source.gateway_config(), Ok(answer));
}

#[test]
fn gw3b_manager_source_passes_a_failed_call_on() {
    let source = ManagerSource::new(Box::new(Fake {
        answer: Err(ClientError::Unavailable),
    }));
    assert_eq!(source.gateway_config(), Err(ClientError::Unavailable));
}

#[test]
fn gw3b_manager_source_connects_when_the_manager_comes_later() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let answer = GatewayConfig {
        revision: "rev-9".into(),
        keys: vec![],
        options: json!({}),
        backends: vec![],
        keyless: false,
    };
    let up = Arc::new(AtomicBool::new(false));
    let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let source = {
        let up = up.clone();
        let attempts = attempts.clone();
        let answer = answer.clone();
        ManagerSource::with_connector(move || {
            attempts.fetch_add(1, Ordering::SeqCst);
            if up.load(Ordering::SeqCst) {
                Ok(Box::new(Fake {
                    answer: Ok(answer.clone()),
                }) as Box<dyn ManagerClient + Send + Sync>)
            } else {
                Err(ClientError::Unavailable)
            }
        })
    };
    assert_eq!(
        source.gateway_config(),
        Err(ClientError::Unavailable),
        "the manager is down"
    );
    up.store(true, Ordering::SeqCst);
    assert_eq!(
        source.gateway_config(),
        Ok(answer),
        "the manager came up later"
    );
}

#[test]
fn gw3b_manager_source_reuses_its_connection() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let answer = GatewayConfig {
        revision: "rev-10".into(),
        keys: vec![],
        options: json!({}),
        backends: vec![],
        keyless: false,
    };
    let attempts = Arc::new(AtomicUsize::new(0));
    let source = {
        let attempts = attempts.clone();
        ManagerSource::with_connector(move || {
            attempts.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Fake {
                answer: Ok(answer.clone()),
            }) as Box<dyn ManagerClient + Send + Sync>)
        })
    };
    assert!(source.gateway_config().is_ok());
    assert!(source.gateway_config().is_ok());
    assert_eq!(
        attempts.load(Ordering::SeqCst),
        1,
        "a live connection was connected again"
    );
}

#[test]
fn gw3b_manager_source_keeps_its_connection_after_a_not_authorized_answer() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let attempts = Arc::new(AtomicUsize::new(0));
    let source = {
        let attempts = attempts.clone();
        ManagerSource::with_connector(move || {
            attempts.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Fake {
                answer: Err(ClientError::NotAuthorized),
            }) as Box<dyn ManagerClient + Send + Sync>)
        })
    };
    assert_eq!(source.gateway_config(), Err(ClientError::NotAuthorized));
    assert_eq!(source.gateway_config(), Err(ClientError::NotAuthorized));
    assert_eq!(
        attempts.load(Ordering::SeqCst),
        1,
        "a refused call dropped the connection"
    );
}

#[test]
fn gw3b_manager_source_drops_its_connection_after_an_unavailable_call() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let attempts = Arc::new(AtomicUsize::new(0));
    let source = {
        let attempts = attempts.clone();
        ManagerSource::with_connector(move || {
            attempts.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Fake {
                answer: Err(ClientError::Unavailable),
            }) as Box<dyn ManagerClient + Send + Sync>)
        })
    };
    assert_eq!(source.gateway_config(), Err(ClientError::Unavailable));
    assert_eq!(source.gateway_config(), Err(ClientError::Unavailable));
    assert_eq!(
        attempts.load(Ordering::SeqCst),
        2,
        "a failed call kept the connection"
    );
}

#[test]
fn gw3b_a_not_authorized_pull_is_logged_as_refused() {
    let key = common::drawn("0000000a", 0xa1);
    let (gw, log) = common::new_gateway();
    let source = common::FakeSource::answering(common::config(&[&key], vec![]));
    source.set(Err(ClientError::NotAuthorized));
    gw.pull(&source);
    let lines = log.lines();
    assert!(
        lines.iter().any(|l| l.contains("\"outcome\":\"refused\"")),
        "{lines:?}"
    );
}
