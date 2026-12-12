//! GW5: the conversation's key and the table (ARCHITECTURE.md, "The conversation's
//! key"). The clock is the `now` each call is given.

use super::*;
use std::time::Duration;

const CHAT: &str = "/v1/chat/completions";
const COMPLETIONS: &str = "/v1/completions";
const RESPONSES: &str = "/v1/responses";

fn msg(role: &str, text: &str) -> String {
    format!(r#"{{"role":"{role}","content":"{text}"}}"#)
}

fn chat(messages: &[String]) -> Vec<u8> {
    format!(r#"{{"model":"alpha","messages":[{}]}}"#, messages.join(",")).into_bytes()
}

fn key_of(
    a: &Affinity,
    id: &str,
    model: &str,
    route: &str,
    body: &[u8],
) -> Option<ConversationKey> {
    a.key(id, model, route, body)
}

#[test]
fn gw5_growing_turns_give_the_same_key() {
    let a = Affinity::new();
    let first = [msg("system", "s"), msg("user", "hello")];
    let grown = [
        msg("system", "s"),
        msg("user", "hello"),
        msg("assistant", "hi"),
        msg("user", "and then?"),
    ];
    let k1 = key_of(&a, "0000000a", "alpha", CHAT, &chat(&first));
    let k2 = key_of(&a, "0000000a", "alpha", CHAT, &chat(&grown));
    assert!(k1.is_some(), "a chat with a user message has a key");
    assert_eq!(k1, k2, "the history only grows: the same key");
}

#[test]
fn gw5_a_different_first_user_message_gives_another_key() {
    let a = Affinity::new();
    let k1 = key_of(&a, "0000000a", "alpha", CHAT, &chat(&[msg("user", "one")]));
    let k2 = key_of(&a, "0000000a", "alpha", CHAT, &chat(&[msg("user", "two")]));
    assert_ne!(k1, k2);
}

#[test]
fn gw5_a_different_system_message_before_the_first_user_gives_another_key() {
    let a = Affinity::new();
    let k1 = key_of(
        &a,
        "0000000a",
        "alpha",
        CHAT,
        &chat(&[msg("system", "x"), msg("user", "q")]),
    );
    let k2 = key_of(
        &a,
        "0000000a",
        "alpha",
        CHAT,
        &chat(&[msg("system", "y"), msg("user", "q")]),
    );
    assert_ne!(k1, k2, "the raw bytes up to the first user message count");
}

#[test]
fn gw5_a_different_model_or_api_key_id_gives_another_key() {
    let a = Affinity::new();
    let body = chat(&[msg("user", "same")]);
    let base = key_of(&a, "0000000a", "alpha", CHAT, &body);
    assert_ne!(
        base,
        key_of(&a, "0000000a", "beta", CHAT, &body),
        "the model"
    );
    assert_ne!(
        base,
        key_of(&a, "0000000b", "alpha", CHAT, &body),
        "the api key id"
    );
}

#[test]
fn gw5_the_key_hash_is_random_per_process() {
    let body = chat(&[msg("user", "same")]);
    let k1 = Affinity::new().key("0000000a", "alpha", CHAT, &body);
    let k2 = Affinity::new().key("0000000a", "alpha", CHAT, &body);
    assert!(k1.is_some());
    assert_ne!(k1, k2, "two tables hash under their own random key");
}

#[test]
fn gw5_no_user_message_or_a_body_that_is_no_json_has_no_key() {
    let a = Affinity::new();
    assert_eq!(
        key_of(&a, "0000000a", "alpha", CHAT, &chat(&[msg("system", "s")])),
        None
    );
    assert_eq!(key_of(&a, "0000000a", "alpha", CHAT, &chat(&[])), None);
    assert_eq!(key_of(&a, "0000000a", "alpha", CHAT, b"not json {"), None);
}

fn prompt(head: &str, tail: &str) -> Vec<u8> {
    format!(r#"{{"model":"alpha","prompt":"{head}{tail}"}}"#).into_bytes()
}

#[test]
fn gw5_completions_key_on_the_prompts_first_kib() {
    let a = Affinity::new();
    let head = "a".repeat(1024);
    let k1 = key_of(
        &a,
        "0000000a",
        "alpha",
        COMPLETIONS,
        &prompt(&head, " tail one"),
    );
    let k2 = key_of(
        &a,
        "0000000a",
        "alpha",
        COMPLETIONS,
        &prompt(&head, " tail two, longer"),
    );
    assert!(k1.is_some());
    assert_eq!(k1, k2, "bytes past the first KiB do not count");
    let other = format!("b{}", "a".repeat(1023));
    let k3 = key_of(
        &a,
        "0000000a",
        "alpha",
        COMPLETIONS,
        &prompt(&other, " tail one"),
    );
    assert_ne!(k1, k3, "a byte inside the first KiB does");
}

#[test]
fn gw5_responses_key_on_the_input_string_or_a_lists_first_element() {
    let a = Affinity::new();
    let s1 = br#"{"model":"alpha","input":"hello"}"#;
    let s2 = br#"{"model":"alpha","input":"hello there"}"#;
    assert!(key_of(&a, "0000000a", "alpha", RESPONSES, s1).is_some());
    assert_ne!(
        key_of(&a, "0000000a", "alpha", RESPONSES, s1),
        key_of(&a, "0000000a", "alpha", RESPONSES, s2),
        "a short input is taken whole"
    );
    let l1 = br#"{"model":"alpha","input":[{"role":"user","content":"hello"}]}"#;
    let l2 = br#"{"model":"alpha","input":[{"role":"user","content":"hello"},{"role":"assistant","content":"x"},{"role":"user","content":"more"}]}"#;
    let l3 = br#"{"model":"alpha","input":[{"role":"user","content":"other"}]}"#;
    let k1 = key_of(&a, "0000000a", "alpha", RESPONSES, l1);
    assert!(k1.is_some());
    assert_eq!(
        k1,
        key_of(&a, "0000000a", "alpha", RESPONSES, l2),
        "a list's first element"
    );
    assert_ne!(k1, key_of(&a, "0000000a", "alpha", RESPONSES, l3));
}

#[test]
fn gw5_the_keys_debug_shows_no_value() {
    let a = Affinity::new();
    let k1 = key_of(&a, "0000000a", "alpha", CHAT, &chat(&[msg("user", "one")])).unwrap();
    let k2 = key_of(&a, "0000000a", "alpha", CHAT, &chat(&[msg("user", "two")])).unwrap();
    assert_ne!(k1, k2);
    assert_eq!(
        format!("{k1:?}"),
        format!("{k2:?}"),
        "the Debug names no value"
    );
}

fn distinct(a: &Affinity, n: usize) -> ConversationKey {
    key_of(
        a,
        "0000000a",
        "alpha",
        CHAT,
        &chat(&[msg("user", &format!("q{n}"))]),
    )
    .unwrap()
}

#[test]
fn gw5_the_table_answers_what_was_set() {
    let mut a = Affinity::new();
    let now = Instant::now();
    let k = distinct(&a, 1);
    assert_eq!(a.get(k, now), None);
    a.set(k, "b", now);
    assert_eq!(a.get(k, now), Some("b".to_string()));
    a.set(k, "c", now);
    assert_eq!(
        a.get(k, now),
        Some("c".to_string()),
        "a new choice replaces the old"
    );
    assert_eq!(a.len(), 1);
}

#[test]
fn gw5_the_table_holds_4096_entries_and_drops_the_oldest() {
    let mut a = Affinity::new();
    let t0 = Instant::now();
    let keys: Vec<_> = (0..=4096).map(|n| distinct(&a, n)).collect();
    for (n, k) in keys.iter().enumerate() {
        a.set(*k, "a", t0 + Duration::from_millis(n as u64));
    }
    let at = t0 + Duration::from_secs(5);
    assert_eq!(a.len(), 4096, "4097 sets leave 4096");
    assert_eq!(a.get(keys[0], at), None, "the oldest was dropped");
    assert_eq!(a.get(keys[1], at), Some("a".to_string()));
    assert_eq!(a.get(keys[4096], at), Some("a".to_string()));
}

#[test]
fn gw5_an_entry_idle_over_an_hour_is_gone_and_use_keeps_it() {
    let mut a = Affinity::new();
    let t0 = Instant::now();
    let (idle, used) = (distinct(&a, 1), distinct(&a, 2));
    a.set(idle, "a", t0);
    a.set(used, "b", t0);
    assert_eq!(
        a.get(used, t0 + Duration::from_secs(50 * 60)),
        Some("b".to_string())
    );
    assert_eq!(
        a.get(idle, t0 + Duration::from_secs(59 * 60)),
        Some("a".to_string())
    );
    let late = t0 + Duration::from_secs(105 * 60);
    assert_eq!(
        a.get(used, late),
        Some("b".to_string()),
        "50 min after its last use"
    );
    assert_eq!(
        a.get(idle, t0 + Duration::from_secs(3600 + 61 + 59 * 60)),
        None,
        "over an hour idle"
    );
}

/// GW5c: an entry idles out at the table's own TTL, not at one hour: a 120 s
/// table forgets at 120 s, keeps at 119 s, and a use restarts the clock.
#[test]
fn gw5c_an_entry_expires_at_the_tables_ttl() {
    let mut a = Affinity::with_ttl(Duration::from_secs(120));
    let t0 = Instant::now();
    let (idle, used) = (distinct(&a, 1), distinct(&a, 2));
    a.set(idle, "a", t0);
    a.set(used, "b", t0);
    assert_eq!(
        a.get(used, t0 + Duration::from_secs(100)),
        Some("b".to_string()),
        "100 s idle, under 120"
    );
    assert_eq!(
        a.get(used, t0 + Duration::from_secs(200)),
        Some("b".to_string()),
        "100 s after its last use: the use restarted the clock"
    );
    assert_eq!(
        a.get(idle, t0 + Duration::from_secs(121)),
        None,
        "121 s idle, over 120"
    );
    assert_eq!(a.order_len(), a.len(), "the order forgets it too");
}

/// GW5c: a long TTL keeps an entry past the old one hour.
#[test]
fn gw5c_a_long_ttl_keeps_an_entry_past_an_hour() {
    let mut a = Affinity::with_ttl(Duration::from_secs(86400));
    let t0 = Instant::now();
    let k = distinct(&a, 1);
    a.set(k, "a", t0);
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(7200)),
        Some("a".to_string())
    );
}

/// GW5e: the idle time counts from the end of a response: an entry made at t0
/// and touched at t0+200 s (a long answer ended) lives to t0+300 s, 100 s later,
/// and is gone at t0+400 s, 200 s after the touch.
#[test]
fn gw5e_a_touch_at_the_end_of_a_response_restarts_the_clock() {
    let mut a = Affinity::with_ttl(Duration::from_secs(120));
    let t0 = Instant::now();
    let k = distinct(&a, 1);
    a.set(k, "a", t0);
    a.touch(k, t0 + Duration::from_secs(200));
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(300)),
        Some("a".to_string()),
        "100 s after the response ended, under 120"
    );
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(420)),
        None,
        "120 s after that use, the entry is gone"
    );
}

/// GW5e: a touch of a key with no entry makes none.
#[test]
fn gw5e_a_touch_of_an_unknown_key_makes_no_entry() {
    let mut a = Affinity::with_ttl(Duration::from_secs(120));
    let k = distinct(&a, 1);
    a.touch(k, Instant::now());
    assert_eq!(a.len(), 0);
}

/// GW5e: an entry with a request in flight is never expired by `get`, however old.
#[test]
fn gw5e_an_entry_in_flight_is_not_expired() {
    let mut a = Affinity::with_ttl(Duration::from_secs(120));
    let t0 = Instant::now();
    let k = distinct(&a, 1);
    a.set(k, "a", t0);
    a.hold(k);
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(5000)),
        Some("a".to_string()),
        "5000 s old, a request in flight"
    );
}

/// GW5e: two requests in flight hold the entry until both are released; the
/// last release restarts the clock, then the entry idles out as usual.
#[test]
fn gw5e_the_entry_is_held_until_the_last_request_ends() {
    let mut a = Affinity::with_ttl(Duration::from_secs(120));
    let t0 = Instant::now();
    let k = distinct(&a, 1);
    a.set(k, "a", t0);
    a.hold(k);
    a.hold(k);
    a.release(k, t0 + Duration::from_secs(200));
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(1000)),
        Some("a".to_string()),
        "one request still in flight"
    );
    a.release(k, t0 + Duration::from_secs(1100));
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(1200)),
        Some("a".to_string()),
        "100 s after the last release, under 120"
    );
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(1400)),
        None,
        "200 s after the last use, nothing in flight: gone"
    );
}

/// GW5h guard: `set` on a key whose entry is held keeps the hold: the entry is
/// still not expired by `get` past the TTL, and the release afterwards works as
/// before.
#[test]
fn gw5h_affinity_a_set_on_a_held_entry_keeps_the_hold() {
    let mut a = Affinity::with_ttl(Duration::from_secs(120));
    let t0 = Instant::now();
    let k = distinct(&a, 1);
    a.set(k, "a", t0);
    a.hold(k);
    a.set(k, "b", t0 + Duration::from_secs(10));
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(2000)),
        Some("b".to_string()),
        "held: the entry is not expired and names the new backend"
    );
    a.release(k, t0 + Duration::from_secs(2000));
    assert_eq!(
        a.get(k, t0 + Duration::from_secs(2121)),
        None,
        "121 s after the release, nothing in flight: gone"
    );
}
