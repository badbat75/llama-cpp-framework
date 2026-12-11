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

fn nk5_config(keyless: bool, with_key: bool) -> GatewayConfig {
    let keys = if with_key {
        vec![GatewayKey {
            id: "0000000a".into(),
            sha256: pai_core::api_keys::hash("x"),
        }]
    } else {
        vec![]
    };
    GatewayConfig {
        revision: "rev-1".into(),
        keys,
        options: json!({}),
        backends: vec![],
        keyless,
    }
}

#[test]
fn nk5_from_config_takes_keyless_true_with_no_key() {
    let answer = Answer::from_config(&nk5_config(true, false)).expect("a good answer");
    assert!(answer.keyless, "NK5: keyless true is carried");
}

#[test]
fn nk5_from_config_takes_keyless_false_with_no_key() {
    let answer = Answer::from_config(&nk5_config(false, false)).expect("a good answer");
    assert!(
        !answer.keyless,
        "NK5: no keyless field and no keys is closed"
    );
}

#[test]
fn nk5_from_config_refuses_keyless_with_a_key() {
    assert!(
        Answer::from_config(&nk5_config(true, true)).is_none(),
        "NK5: keyless true with a key is a contradiction, no answer"
    );
}
