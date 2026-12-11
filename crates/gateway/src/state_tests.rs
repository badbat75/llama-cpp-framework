//! GW3a: the answer's `Debug` holds no key hash (the review pin of GW3a).

use super::*;
use pai_core::client::{GatewayConfig, GatewayKey};
use serde_json::json;

#[test]
fn gw3_debug_of_the_answer_holds_no_hash() {
    let text = pai_core::api_keys::generate("0000000a", &[0xa1; 32]);
    let hash = pai_core::api_keys::hash(text.as_str());
    let config = GatewayConfig {
        revision: "rev-1".into(),
        keys: vec![GatewayKey {
            id: "0000000a".into(),
            sha256: hash.clone(),
        }],
        options: json!({}),
        backends: vec![],
        keyless: false,
    };
    let answer = Answer::from_config(&config).expect("a good answer");
    let debug = format!("{answer:?}");
    assert!(
        !debug.contains(&hash),
        "the Debug of the answer holds the hash: {debug}"
    );
}
