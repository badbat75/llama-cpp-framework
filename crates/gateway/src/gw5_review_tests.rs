//! GW5 review: the conversation key is computed outside the table lock and stops
//! at the first user message; the sticky table's bookkeeping agrees with its
//! entries after an expiry; the failover, single-backend, profile and API key
//! pins of `choose`.

use crate::affinity::{Affinity, ConversationKey};
use crate::balance::Choice;
use crate::probe::{Health, Outcome, Rank};
use crate::state::{Answer, Backend, BackendState, Model};
use crate::{Gateway, LogSink, Shared};
use std::collections::BTreeMap;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

const CHAT: &str = "/v1/chat/completions";

struct NullLog;
impl LogSink for NullLog {
    fn line(&self, _line: &str) {}
}

fn chat(first: &str) -> Vec<u8> {
    format!(r#"{{"model":"alpha","messages":[{{"role":"user","content":"{first}"}}]}}"#)
        .into_bytes()
}

/// A shared state whose backends (name, models as (model, profile)) are running
/// and listed up.
fn shared_with(backends: &[(&str, &[(&str, &str)])]) -> Arc<Shared> {
    let gateway = Gateway::new(Arc::new(NullLog));
    let shared = gateway.shared.clone();
    let mut rows = Vec::new();
    for (i, (name, models)) in backends.iter().enumerate() {
        rows.push(Backend {
            name: name.to_string(),
            address: format!("127.0.0.1:{}", 20000 + i).parse().unwrap(),
            state: BackendState::Running,
            startable: false,
            models: models
                .iter()
                .map(|(m, p)| Model {
                    name: m.to_string(),
                    profile: p.to_string(),
                    tags: Vec::new(),
                    usage: None,
                    config: None,
                })
                .collect(),
        });
    }
    shared.install(Answer {
        keys: vec![],
        backends: rows.clone(),
        keyless: true,
    });
    let mut table = shared.lock();
    for row in &rows {
        let mut health = Health::new(row.address, 1);
        let listed: BTreeMap<String, Rank> = row
            .models
            .iter()
            .map(|m| (m.name.clone(), Rank::Ready))
            .collect();
        health.apply(Outcome::Listed(listed));
        table.health.insert(row.name.clone(), health);
    }
    drop(table);
    // Keep the gateway's shared state alive past the gateway.
    shared
}

fn pick(
    shared: &Arc<Shared>,
    tried: &[String],
    profile: Option<&str>,
    key: Option<ConversationKey>,
) -> String {
    match shared.choose("alpha", tried, profile, key) {
        Choice::Chosen(chosen) => chosen.name.clone(),
        _ => panic!("a backend was expected"),
    }
}

fn two() -> Arc<Shared> {
    shared_with(&[("a", &[("alpha", "p1")]), ("b", &[("alpha", "p1")])])
}

fn table_len(shared: &Arc<Shared>) -> usize {
    shared.lock().affinity.len()
}

#[test]
fn gw5_the_key_is_computed_outside_the_table_lock_review_a() {
    let shared = two();
    let guard = shared.lock();
    let (tx, rx) = mpsc::channel();
    let worker = shared.clone();
    let handle = std::thread::spawn(move || {
        let key = worker.conversation_key("0000000a", "alpha", CHAT, &chat("hello"));
        let _ = tx.send(key.is_some());
    });
    let answered = rx.recv_timeout(Duration::from_secs(2));
    drop(guard);
    handle.join().unwrap();
    assert_eq!(
        answered,
        Ok(true),
        "conversation_key must not wait for the table lock"
    );
}

#[test]
fn gw5_garbage_after_the_first_user_message_gives_the_same_key_review_b() {
    let shared = two();
    let clean = chat("hello");
    let garbage =
        br#"{"model":"alpha","messages":[{"role":"user","content":"hello"}, {"role":"assistant","content":"unterminated"#;
    let k1 = shared.conversation_key("0000000a", "alpha", CHAT, &clean);
    let k2 = shared.conversation_key("0000000a", "alpha", CHAT, garbage);
    assert!(k1.is_some());
    assert_eq!(k1, k2, "the scan ends at the first user message");
}

fn distinct(shared: &Arc<Shared>, n: usize) -> ConversationKey {
    shared
        .conversation_key("0000000a", "alpha", CHAT, &chat(&format!("q{n}")))
        .unwrap()
}

#[test]
fn gw5_expire_and_reset_cycles_do_not_grow_the_order_review_2() {
    let shared = two();
    let k = distinct(&shared, 1);
    let mut a = Affinity::new();
    let t0 = Instant::now();
    a.set(k, "a", t0);
    for n in 1..=50u64 {
        let at = t0 + Duration::from_secs(3601 * n);
        assert_eq!(a.get(k, at), None, "idle over an hour is gone");
        a.set(k, "b", at);
    }
    assert_eq!(a.len(), 1);
    assert_eq!(
        a.order_len(),
        a.len(),
        "the insertion order agrees with the entries (order_len is a test accessor)"
    );
}

#[test]
fn gw5_a_reset_key_is_not_dropped_early_by_its_stale_copy_review_2() {
    let shared = two();
    let keys: Vec<_> = (0..=4096).map(|n| distinct(&shared, n)).collect();
    let mut a = Affinity::new();
    let t0 = Instant::now();
    let k = keys[0];
    a.set(k, "a", t0);
    for (n, key) in keys[1..4096].iter().enumerate() {
        a.set(
            *key,
            "a",
            t0 + Duration::from_secs(3000) + Duration::from_millis(n as u64),
        );
    }
    assert_eq!(a.len(), 4096);
    let at = t0 + Duration::from_secs(3601);
    assert_eq!(a.get(k, at), None, "K idled out");
    a.set(k, "b", at);
    a.set(keys[4096], "a", at);
    let later = at + Duration::from_secs(1);
    assert_eq!(a.get(k, later), Some("b".to_string()), "K is live");
    assert_eq!(a.get(keys[1], later), None, "the oldest live key went");
    assert_eq!(a.get(keys[4096], later), Some("a".to_string()));
}

#[test]
fn gw5_a_failover_never_repicks_the_sticky_backend_review_c() {
    let shared = two();
    let key = distinct(&shared, 1);
    let first = pick(&shared, &[], None, Some(key));
    let second = pick(&shared, std::slice::from_ref(&first), None, Some(key));
    assert_ne!(first, second, "a tried backend is not chosen again");
    let third = pick(&shared, &[], None, Some(key));
    assert_eq!(
        third, second,
        "the retry moved the entry to the backend it chose"
    );
}

/// GW5h: a retry (a choice with `tried` naming the first backend) lands on
/// another backend of the same profile, and the affinity entry for the key
/// names the NEW backend, so the conversation's next first choice is sticky to
/// it, not to the backend that failed. The retry takes no hold and its slot
/// has no conversation, as now.
#[test]
fn gw5h_balance_a_retry_moves_the_affinity_entry_to_the_new_backend() {
    let shared = two();
    let key = distinct(&shared, 1);
    let first = pick(&shared, &[], None, Some(key));
    let second = pick(&shared, std::slice::from_ref(&first), None, Some(key));
    assert_ne!(first, second, "the retry lands on the other backend");
    assert_eq!(
        shared.lock().affinity.get(key, Instant::now()).as_deref(),
        Some(second.as_str()),
        "the entry names the backend the retry chose, not the one that failed"
    );
    assert_eq!(
        pick(&shared, &[], None, Some(key)),
        second,
        "the next first choice is sticky to the new backend"
    );
}

#[test]
fn gw5_a_model_served_by_one_backend_stores_no_entry_review_d() {
    let shared = shared_with(&[("a", &[("alpha", "p1")]), ("b", &[("beta", "p1")])]);
    let key = distinct(&shared, 1);
    assert_eq!(pick(&shared, &[], None, Some(key)), "a");
    assert_eq!(table_len(&shared), 0);
}

#[test]
fn gw5_a_sticky_backend_in_another_profile_is_not_chosen_review_e() {
    let shared = shared_with(&[
        ("a", &[("alpha", "p1")]),
        ("b", &[("alpha", "p1")]),
        ("c", &[("alpha", "p2")]),
    ]);
    let key = distinct(&shared, 1);
    shared.lock().affinity.set(key, "c", Instant::now());
    for _ in 0..4 {
        let name = pick(&shared, &[], Some("p1"), Some(key));
        assert_ne!(name, "c", "c serves p2, the request's group is p1");
    }
}

#[test]
fn gw5_two_api_key_ids_with_one_first_message_do_not_share_an_entry_review_f() {
    let shared = two();
    let body = chat("same first message");
    let k1 = shared.conversation_key("0000000a", "alpha", CHAT, &body);
    let k2 = shared.conversation_key("0000000b", "alpha", CHAT, &body);
    assert_ne!(k1, k2);
    pick(&shared, &[], None, k1);
    pick(&shared, &[], None, k2);
    assert_eq!(table_len(&shared), 2, "one entry per api key id");
}
