use super::*;
use crate::paths;

/// UL1a: a drawn id is the 8 lowercase hex digits of the 4 bytes drawn, bytes
/// in order (the amendment's example: bytes `3f 9a 2c 1e` give `3f9a2c1e`),
/// and passes the instance-id rule (`paths::valid_instance_id`, the rule the
/// amendment says the id fits unchanged).
#[test]
fn ul1a_drawn_id_is_8_lowercase_hex_and_valid() {
    let mut source = [[0x3f, 0x9a, 0x2c, 0x1e]].into_iter();
    let id = generate_id(|_| false, &mut source).expect("the first chunk gives an id");
    assert_eq!(id, "3f9a2c1e", "the amendment's example bytes, lowercase");
    assert!(
        paths::valid_instance_id(&id),
        "the drawn id passes the id rule: {id:?}"
    );
    // Bytes above `0x7f` stay lowercase hex.
    let mut source = [[0xab, 0xcd, 0xef, 0x01]].into_iter();
    let id = generate_id(|_| false, &mut source).expect("the chunk gives an id");
    assert_eq!(id, "abcdef01");
    // An all-digit id is valid: the id rule starts with a letter OR a digit.
    let mut source = [[0x00, 0x11, 0x22, 0x33]].into_iter();
    let id = generate_id(|_| false, &mut source).expect("the chunk gives an id");
    assert_eq!(id, "00112233");
    assert!(paths::valid_instance_id(&id), "all-digit id: {id:?}");
}

/// UL1a: a drawn id the node already holds is drawn again: the generator
/// skips the chunk whose id `taken` refuses and takes the next chunk
/// (`ARCHITECTURE.md`, "Collisions"; a seeded fake source, no real
/// randomness).
#[test]
fn ul1a_drawn_id_that_clashes_is_drawn_again() {
    let taken = |id: &str| id == "3f9a2c1e";
    let mut source = [[0x3f, 0x9a, 0x2c, 0x1e], [0xab, 0xcd, 0xef, 0x01]].into_iter();
    let id = generate_id(taken, &mut source).expect("the second chunk is untaken");
    assert_eq!(id, "abcdef01", "the clashing chunk was skipped");
    assert!(!taken(&id), "the answer is not a taken id: {id:?}");
}

/// UL1a, the failure path: a source that runs out while every chunk's id is
/// taken answers `None`, never an id the node holds.
#[test]
fn ul1a_draw_returns_none_when_every_chunk_clashes() {
    let mut source = [[0x3f, 0x9a, 0x2c, 0x1e], [0xab, 0xcd, 0xef, 0x01]].into_iter();
    assert_eq!(
        generate_id(|_| true, &mut source),
        None,
        "no id may be answered over a clash"
    );
}

/// UL1a: the display name is the section's `Label` when the record sets one
/// (`instance_display`: "the label, else `<engine> :<port>`").
#[test]
fn ul1a_display_is_the_label_when_set() {
    let record = "[3f9a2c1e]\nLabel = Coding box\nPort = 9000\n";
    assert_eq!(instance_display(record, "3f9a2c1e"), "Coding box");
}

/// UL1a: no label is `<engine> :<port>`, spelled with one space (the fallback
/// the amendment fixes, `llama.cpp :8581`). A blank `Label` value is no
/// label, as the manager's row reads it.
#[test]
fn ul1a_display_falls_back_to_engine_and_port() {
    let no_label = "[3f9a2c1e]\nPort = 8581\n";
    assert_eq!(
        instance_display(no_label, "3f9a2c1e"),
        "llama.cpp :8581",
        "no label: the engine and the port, one space"
    );
    let blank = "[3f9a2c1e]\nLabel =   \nPort = 8581\n";
    assert_eq!(
        instance_display(blank, "3f9a2c1e"),
        "llama.cpp :8581",
        "a blank label is no label"
    );
}

/// UL1b: a record section with no `Label` and no `Port` displays as its id
/// (the rule: the label, else `<engine> :<port>`, else, with no port, the id).
#[test]
fn ul1b_display_falls_back_to_the_id_when_no_port() {
    assert_eq!(
        instance_display("[lan-2]\nServerProfile = default\n", "lan-2"),
        "lan-2",
        "no label and no port: the id"
    );
}

/// UL1a: the fallback names the engine the record's section carries (the
/// amendment's `instance_display(record, id)` takes both from the record, so
/// the name follows the record and no hardcoded engine).
#[test]
fn ul1a_display_engine_comes_from_the_record() {
    let record =
        "[3f9a2c1e]\nEngine = llama.cpp\nPort = 8581\n[a1b2c3d4]\nEngine = othercpp\nPort = 1234\n";
    assert_eq!(instance_display(record, "3f9a2c1e"), "llama.cpp :8581");
    assert_eq!(instance_display(record, "a1b2c3d4"), "othercpp :1234");
}

/// N1 criterion: `is_generated_id` accepts every id the generator draws: 8
/// lowercase hex digits.
#[test]
fn n1_generated_id_accepts_every_drawn_id() {
    for chunk in [
        [0x3f, 0x9a, 0x2c, 0x1e],
        [0x00, 0x11, 0x22, 0x33],
        [0xab, 0xcd, 0xef, 0x01],
        [0xff, 0xff, 0xff, 0xff],
    ] {
        let id = generate_id(|_| false, &mut [chunk].into_iter()).expect("the chunk gives an id");
        assert!(is_generated_id(&id), "a drawn id is refused: {id:?}");
    }
}

/// N1 guard: `is_generated_id` refuses an id that is not 8 characters. Green
/// today only because the stub refuses everything.
#[test]
fn n1_generated_id_refuses_a_wrong_length() {
    for bad in ["3f9a2c1", "3f9a2c1e0", ""] {
        assert!(!is_generated_id(bad), "a wrong length is accepted: {bad:?}");
    }
}

/// N1 guard: `is_generated_id` refuses an uppercase letter or a character
/// outside `0-9a-f`. Green today only because the stub refuses everything.
#[test]
fn n1_generated_id_refuses_a_character_outside_lowercase_hex() {
    for bad in ["3F9A2C1E", "3f9a2c1g"] {
        assert!(
            !is_generated_id(bad),
            "a character outside lowercase hex is accepted: {bad:?}"
        );
    }
}
