//! The probe's reading of a backend's `GET /v1/models`. llama.cpp lists only its
//! router rows with `source: preset`. A Strata backend lists its rows without a
//! `source` key; for it a row with no source is listed too. A row whose `source`
//! is present and not `preset` is never listed.

use super::*;
use crate::state::{Answer, Backend, BackendState, Model};
use crate::{Gateway, LogSink};
use std::net::SocketAddr;
use std::sync::Arc;

const MODEL: &str = "swift-qwen4-35b-a3b-Q8_K_XL";

/// Strata's answer shape for one loaded model: no `source` key on the row.
const STRATA: &str = r#"{"object":"list","data":[{"id":"swift-qwen4-35b-a3b-Q8_K_XL","object":"model","created":0,"owned_by":"strata","status":{"value":"loaded"},"max_model_len":262144,"context_length":262144}]}"#;

fn listed(body: &str, strata: bool) -> Option<BTreeMap<String, Rank>> {
    listing(body.as_bytes(), strata)
}

fn one(name: &str, rank: Rank) -> BTreeMap<String, Rank> {
    BTreeMap::from([(name.to_string(), rank)])
}

#[test]
fn a_strata_row_without_a_source_is_listed_at_its_status_rank() {
    assert_eq!(
        listed(STRATA, true),
        Some(one(MODEL, Rank::Ready)),
        "a Strata backend lists its row with no `source` key; status loaded ranks Ready"
    );
}

#[test]
fn a_llama_cpp_row_without_a_source_is_not_listed() {
    assert_eq!(
        listed(STRATA, false),
        Some(BTreeMap::new()),
        "a llama.cpp backend lists only `preset` rows"
    );
}

#[test]
fn a_llama_cpp_preset_row_is_still_listed() {
    let body = r#"{"object":"list","data":[{"id":"alpha","source":"preset","status":{"value":"loaded"}}]}"#;
    assert_eq!(listed(body, false), Some(one("alpha", Rank::Ready)));
}

#[test]
fn a_row_whose_source_is_present_and_not_preset_is_dropped() {
    let body = r#"{"object":"list","data":[{"id":"cached","source":"cache","status":{"value":"loaded"}},{"id":"nulled","source":null,"status":{"value":"loaded"}}]}"#;
    assert_eq!(listed(body, false), Some(BTreeMap::new()));
    assert_eq!(listed(body, true), Some(BTreeMap::new()));
}

#[test]
fn a_body_that_is_no_listing_is_no_answer() {
    assert_eq!(listing(b"not json", true), None);
    assert_eq!(listed(r#"{"object":"list"}"#, true), None);
}

struct NullLog;

impl LogSink for NullLog {
    fn line(&self, _line: &str) {}
}

#[test]
fn a_strata_backend_is_routable_once_its_probe_answer_is_strata_shape() {
    let gateway = Gateway::new(Arc::new(NullLog));
    let shared = gateway.shared.clone();
    let address: SocketAddr = "127.0.0.1:20000".parse().unwrap();
    let backend = Backend {
        name: "strata-00000001".into(),
        address,
        state: BackendState::Running,
        startable: false,
        models: vec![Model {
            name: MODEL.into(),
            profile: "p1".into(),
            tags: Vec::new(),
            usage: None,
            config: None,
        }],
    };
    shared.install(Answer {
        keys: vec![],
        backends: vec![backend.clone()],
        keyless: true,
    });
    let mut health = Health::new(address, 1);
    health.apply(Outcome::Listed(listed(STRATA, true).expect("a listing")));
    shared
        .lock()
        .health
        .insert("strata-00000001".into(), health);
    let routable = shared.lock().routable(&backend);
    assert!(
        routable.contains(MODEL),
        "a Strata backend naming {MODEL} is not routable: {routable:?}"
    );
}
