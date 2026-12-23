//! GQ2b (ARCHITECTURE.md, "Waiting for a place"): the limits a parsed `gateway.ini`
//! sets, read without a socket through `run::limits_from`.

use std::time::Duration;

use pai_core::gateway_cfg::parse;
use pai_gateway::run::limits_from;
use pai_gateway::Limits;

/// A file with no figure keys takes the design's figures: each field of the
/// limits, then the whole struct.
#[test]
fn gq2b_the_file_defaults_are_the_design_limits() {
    let limits = limits_from(&parse("").expect("an empty file parses"));
    let design = Limits::DESIGN;
    assert_eq!(limits.in_flight, design.in_flight, "InFlight default");
    assert_eq!(
        limits.queue_length, design.queue_length,
        "QueueLength default"
    );
    assert_eq!(limits.queue_wait, design.queue_wait, "QueueWait default");
    assert_eq!(limits.body_bytes, design.body_bytes, "BodySize default");
    assert_eq!(
        limits.connections, design.connections,
        "connections default"
    );
    assert_eq!(limits, design, "every other field");
}

/// `QueueWait` is whole seconds: 7 is a wait of 7 s, not 7 ms.
#[test]
fn gq2b_queue_wait_is_read_in_seconds() {
    let limits = limits_from(&parse("[Gateway]\nQueueWait = 7\n").expect("the file parses"));
    assert_eq!(limits.queue_wait, Duration::from_secs(7));
}

/// The connections cap is in_flight + queue_length + 16 held (GW7a2) + 32 (GQ1,
/// GQ2a): 5 + 9 + 16 + 32.
#[test]
fn gq2b_connections_are_in_flight_plus_queue_length_plus_16_held_plus_32() {
    let limits =
        limits_from(&parse("[Gateway]\nInFlight = 5\nQueueLength = 9\n").expect("the file parses"));
    assert_eq!(limits.connections, 5 + 9 + 16 + 32);
}

/// GW5c: the design's sticky idle time is one hour, so nothing changes unasked,
/// and a file without `AffinityTtl` carries it.
#[test]
fn gw5c_the_affinity_ttl_defaults_to_one_hour() {
    assert_eq!(Limits::DESIGN.affinity_ttl, Duration::from_secs(3600));
    let limits = limits_from(&parse("").expect("an empty file parses"));
    assert_eq!(limits.affinity_ttl, Duration::from_secs(3600));
}

/// GW5c: `AffinityTtl` is whole seconds: 7200 is two hours.
#[test]
fn gw5c_the_affinity_ttl_is_read_in_seconds() {
    let limits = limits_from(&parse("[Gateway]\nAffinityTtl = 7200\n").expect("the file parses"));
    assert_eq!(limits.affinity_ttl, Duration::from_secs(7200));
}
