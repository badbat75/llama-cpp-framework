use super::*;

/// The fixture secret: the 32 bytes `00 01 .. 1f`, as lowercase hex.
const SECRET_BYTES: [u8; 32] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
];
const SECRET_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const ID: &str = "3f9a2c1e";
const KEY: &str = "pai_3f9a2c1e_000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

/// SHA-256 of `abc` (FIPS 180-4), checked with `sha256sum`.
const SHA_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
/// SHA-256 of the empty text, checked with `sha256sum`.
const SHA_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// A record text of one well-formed section, the hash being SHA-256 of `abc`.
fn record_text(id: &str) -> String {
    format!("[{id}]\nName = ci\nSha256 = {SHA_ABC}\nCreated = 1800000000\nCreatedBy = admin\n")
}

/// GW1: a generated key is `pai_<id>_<secret>`: the id as given, then the 32
/// secret bytes as 64 lowercase hex digits, in order.
#[test]
fn gw1_generated_key_has_the_pai_id_secret_shape() {
    let key = generate(ID, &SECRET_BYTES);
    assert_eq!(key.as_str(), KEY, "pai_, the id, _, the secret in hex");
}

/// GW1: the id of a well-formed key is read back from it.
#[test]
fn gw1_key_id_reads_the_id_of_a_well_formed_key() {
    assert_eq!(
        key_id(KEY),
        Some(ID),
        "the id is the 8 hex digits after pai_"
    );
}

/// GW1: a text that is not the key shape has no id: a wrong prefix, an id that
/// is not 8 lowercase hex digits, a secret that is not 64 lowercase hex digits,
/// an upper-case digit, a trailing character, an empty text.
#[test]
fn gw1_key_id_refuses_a_text_of_the_wrong_shape() {
    let short_id = KEY.replacen("3f9a2c1e", "3f9a2c1", 1);
    let upper = KEY.to_uppercase();
    let short_secret = &KEY[..KEY.len() - 1];
    let trailing = format!("{KEY}x");
    let prefix = KEY.replacen("pai_", "pae_", 1);
    for bad in [
        short_id.as_str(),
        upper.as_str(),
        short_secret,
        trailing.as_str(),
        prefix.as_str(),
        "",
    ] {
        assert_eq!(key_id(bad), None, "a malformed key has no id: {bad:?}");
    }
}

/// GW1: the hash of a key text is the SHA-256 of its bytes, as 64 lowercase hex
/// digits (the FIPS 180-4 vector for `abc`).
#[test]
fn gw1_hash_is_sha256_of_the_key_text_in_lowercase_hex() {
    assert_eq!(hash("abc"), SHA_ABC, "SHA-256 of abc");
}

/// GW1: the hash of the empty text is the SHA-256 of nothing: the hash takes
/// the bytes it is given and no framing.
#[test]
fn gw1_hash_of_the_empty_text_is_the_sha256_of_nothing() {
    assert_eq!(hash(""), SHA_EMPTY, "SHA-256 of the empty text");
}

/// GW1: a key verifies against the hash made from it.
#[test]
fn gw1_a_key_verifies_against_its_own_hash() {
    let key = generate(ID, &SECRET_BYTES);
    assert!(
        verify(key.as_str(), &hash(key.as_str())),
        "the key the hash came from verifies"
    );
}

/// GW1: one hex digit changed in the secret does not verify, the hash of the
/// original key being the record's.
#[test]
fn gw1_one_hex_digit_changed_does_not_verify() {
    let record = hash(KEY);
    let changed = KEY.replacen("_000102", "_100102", 1);
    assert_ne!(changed, KEY, "fixture: one digit differs");
    assert!(
        !verify(&changed, &record),
        "a key with one digit changed is refused"
    );
}

/// GW1: a key of the wrong shape verifies nobody, even against its own hash;
/// a stored hash that is not 64 lowercase hex digits verifies nobody.
#[test]
fn gw1_malformed_key_or_hash_verifies_nobody() {
    let junk = "pai_zz_junk";
    assert!(!verify(junk, &hash(junk)), "a malformed key is refused");
    assert!(!verify(KEY, ""), "an empty stored hash verifies nobody");
    assert!(
        !verify(KEY, &SHA_ABC[..63]),
        "a stored hash one digit short verifies nobody"
    );
}

/// GW1: the digest comparison helper answers equal bytes as equal.
#[test]
fn gw1_eq_digest_equal_bytes_are_equal() {
    assert!(eq_digest(b"0123", b"0123"), "equal bytes compare equal");
}

/// GW1: the digest comparison looks at the last byte too: a difference there
/// is a difference (the helper has no early exit that could skip it).
#[test]
fn gw1_eq_digest_differs_at_the_last_byte() {
    assert!(
        !eq_digest(b"0123", b"012x"),
        "a last-byte difference is seen"
    );
}

/// GW1: the digest comparison looks at the first byte too.
#[test]
fn gw1_eq_digest_differs_at_the_first_byte() {
    assert!(
        !eq_digest(b"x123", b"0123"),
        "a first-byte difference is seen"
    );
}

/// GW1: the digest comparison answers different lengths as different, a prefix
/// never equal to its whole.
#[test]
fn gw1_eq_digest_different_lengths_are_different() {
    assert!(!eq_digest(b"012", b"0123"), "a prefix is not the whole");
    assert!(!eq_digest(b"", b"0"), "an empty text is not one byte");
}

/// GW1: a `gateway-keys.ini` text with no sections holds no keys.
#[test]
fn gw1_empty_records_text_holds_no_keys() {
    assert_eq!(parse_records(""), Ok(Vec::new()), "no sections: no keys");
}

/// GW1: a well-formed record is read with its id and each of its four keys.
#[test]
fn gw1_a_record_reads_its_name_hash_created_and_creator() {
    let records = parse_records(&record_text(ID)).expect("a well-formed record parses");
    assert_eq!(
        records,
        vec![KeyRecord {
            id: ID.to_string(),
            name: "ci".to_string(),
            sha256: SHA_ABC.to_string(),
            created: 1_800_000_000,
            created_by: "admin".to_string(),
        }]
    );
}

/// GW1: rendered records parse back to the same records.
#[test]
fn gw1_render_then_parse_gives_the_same_records() {
    let records = parse_records(&record_text(ID)).expect("parses");
    let text = render_records(&records).expect("renders");
    assert_eq!(
        parse_records(&text),
        Ok(records),
        "a round trip keeps every field"
    );
}

/// GW1: the record holds the hash and never the key: the rendered text has the
/// hash and no `pai_` key text.
#[test]
fn gw1_rendered_record_holds_the_hash_and_no_key() {
    let key = generate(ID, &SECRET_BYTES);
    let record = KeyRecord {
        id: ID.to_string(),
        name: "ci".to_string(),
        sha256: hash(key.as_str()),
        created: 1_800_000_000,
        created_by: "admin".to_string(),
    };
    let text = render_records(&[record]).expect("renders");
    assert!(
        text.contains(&hash(key.as_str())),
        "the hash is in the record"
    );
    assert!(!text.contains("pai_"), "no key text in the record: {text}");
    assert!(!text.contains(SECRET_HEX), "no secret in the record");
}

/// GW1: a section with no `Sha256` is refused, naming the field.
#[test]
fn gw1_a_section_without_its_hash_is_refused() {
    let text = format!("[{ID}]\nName = ci\nCreated = 1800000000\nCreatedBy = admin\n");
    assert_eq!(
        parse_records(&text),
        Err(RecordError { field: "Sha256" }),
        "a record with no hash authenticates nobody"
    );
}

/// GW1: a section whose id is not 8 lowercase hex digits is refused.
#[test]
fn gw1_a_section_id_that_is_not_a_generated_id_is_refused() {
    assert!(
        parse_records(&record_text("default")).is_err(),
        "a section named default is no key id"
    );
}

/// GW1: the same section twice is refused, not read over the first one.
#[test]
fn gw1_a_repeated_section_is_refused() {
    let text = format!("{}{}", record_text(ID), record_text(ID));
    assert!(
        parse_records(&text).is_err(),
        "a repeated key id is refused"
    );
}

/// GW1: a key given twice in one section is refused.
#[test]
fn gw1_a_repeated_key_in_a_section_is_refused() {
    let text = format!("{}Name = other\n", record_text(ID));
    assert!(parse_records(&text).is_err(), "a repeated Name is refused");
}

/// GW1: a hash that is not 64 lowercase hex digits is refused, and the error
/// names the field, never the value: a key's secret placed in the field must
/// not reach the error's text.
#[test]
fn gw1_a_bad_hash_is_refused_and_the_error_holds_no_value() {
    let text =
        format!("[{ID}]\nName = ci\nSha256 = {KEY}\nCreated = 1800000000\nCreatedBy = admin\n");
    let err = parse_records(&text).expect_err("a key in the hash field is refused");
    assert_eq!(err.field, "Sha256", "the field is named");
    let shown = format!("{err:?}");
    assert!(
        !shown.contains(SECRET_HEX),
        "the error shows no secret: {shown}"
    );
}

/// GW1: a `Created` that is not a whole number of seconds is refused.
#[test]
fn gw1_a_non_numeric_created_is_refused() {
    let text =
        format!("[{ID}]\nName = ci\nSha256 = {SHA_ABC}\nCreated = yesterday\nCreatedBy = admin\n");
    assert_eq!(
        parse_records(&text),
        Err(RecordError { field: "Created" }),
        "Created is seconds"
    );
}

/// GW1: a blank name is refused: the name follows the profile name rule
/// (`profile_ids::check_name`).
#[test]
fn gw1_a_blank_name_is_refused() {
    let text =
        format!("[{ID}]\nName =\nSha256 = {SHA_ABC}\nCreated = 1800000000\nCreatedBy = admin\n");
    assert!(
        parse_records(&text).is_err(),
        "a key with no name is refused"
    );
}

/// GW1: at most 64 keys are read: a 65th record is refused on the read path.
#[test]
fn gw1_more_than_64_records_are_refused_on_read() {
    let text: String = (0..=MAX_KEYS)
        .map(|i| record_text(&format!("{i:08x}")))
        .collect();
    assert!(parse_records(&text).is_err(), "65 records: refused");
}

/// GW1: at most 64 keys are written: a 65th record is refused on the write path.
#[test]
fn gw1_more_than_64_records_are_refused_on_write() {
    let one = parse_records(&record_text(ID)).expect("parses").remove(0);
    let records: Vec<KeyRecord> = (0..=MAX_KEYS)
        .map(|i| KeyRecord {
            id: format!("{i:08x}"),
            ..one.clone()
        })
        .collect();
    assert!(render_records(&records).is_err(), "65 records: refused");
}

/// GW1: a key's Debug and Display print neither its secret nor the whole key.
#[test]
fn gw1_key_debug_and_display_show_no_secret() {
    let key = generate(ID, &SECRET_BYTES);
    let debug = format!("{key:?}");
    let display = format!("{key}");
    for shown in [debug, display] {
        assert!(!shown.contains(SECRET_HEX), "no secret in {shown:?}");
        assert!(!shown.contains(KEY), "no whole key in {shown:?}");
    }
}

/// A record text of one section with the given `Name`, `Created` and
/// `CreatedBy` values, the hash being SHA-256 of `abc`.
fn record_with(name: &str, created: &str, created_by: &str) -> String {
    format!(
        "[{ID}]\nName = {name}\nSha256 = {SHA_ABC}\nCreated = {created}\nCreatedBy = {created_by}\n"
    )
}

/// GW1: `Created` is unix seconds, never negative: a negative value is refused
/// on read.
#[test]
fn gw1_a_negative_created_is_refused() {
    assert_eq!(
        parse_records(&record_with("ci", "-1", "admin")),
        Err(RecordError { field: "Created" }),
        "a negative time is no unix time"
    );
}

/// GW1: a 65-character name is refused on read (the name rule's 64 is the
/// profile name rule, `profile_ids::check_name`).
#[test]
fn gw1_a_65_character_name_is_refused_on_read() {
    let name = "n".repeat(65);
    assert!(
        parse_records(&record_with(&name, "1800000000", "admin")).is_err(),
        "a 65-character name is refused"
    );
}

/// GW1: a 65-character name is refused on write.
#[test]
fn gw1_a_65_character_name_is_refused_on_write() {
    let mut record = parse_records(&record_text(ID)).expect("parses").remove(0);
    record.name = "n".repeat(65);
    assert!(
        render_records(&[record]).is_err(),
        "a 65-character name is refused"
    );
}

/// GW1: a `;`, a `#` or a control character in `Name` or `CreatedBy` is refused
/// on read: the INI reader cuts a value at a marker, and a control character
/// would be a second line.
#[test]
fn gw1_a_marker_or_control_character_is_refused_on_read() {
    for bad in ["a;b", "a#b", "a\u{7}b", "a\tb"] {
        assert!(
            parse_records(&record_with(bad, "1800000000", "admin")).is_err(),
            "a bad Name {bad:?} is refused"
        );
        assert!(
            parse_records(&record_with("ci", "1800000000", bad)).is_err(),
            "a bad CreatedBy {bad:?} is refused"
        );
    }
}

/// GW1: a `;`, a `#` or a control character in `Name` or `CreatedBy` is refused
/// on write.
#[test]
fn gw1_a_marker_or_control_character_is_refused_on_write() {
    let base = parse_records(&record_text(ID)).expect("parses").remove(0);
    for bad in ["a;b", "a#b", "a\u{7}b"] {
        let mut by_name = base.clone();
        by_name.name = bad.to_string();
        assert!(
            render_records(&[by_name]).is_err(),
            "a bad Name {bad:?} is refused"
        );
        let mut by_creator = base.clone();
        by_creator.created_by = bad.to_string();
        assert!(
            render_records(&[by_creator]).is_err(),
            "a bad CreatedBy {bad:?} is refused"
        );
    }
}

/// GW1: the same key id twice is refused on write, as on read: the id is the
/// key of the record.
#[test]
fn gw1_a_repeated_id_is_refused_on_write() {
    let one = parse_records(&record_text(ID)).expect("parses").remove(0);
    assert!(
        render_records(&[one.clone(), one]).is_err(),
        "two records with one id are refused"
    );
}

/// GW1: exactly 64 records are read: the cap refuses the 65th, not the 64th.
#[test]
fn gw1_exactly_64_records_are_read() {
    let text: String = (0..MAX_KEYS)
        .map(|i| record_text(&format!("{i:08x}")))
        .collect();
    let records = parse_records(&text).expect("64 records parse");
    assert_eq!(records.len(), MAX_KEYS, "all 64 are read");
}

/// GW1: exactly 64 records are written: the cap refuses the 65th, not the 64th.
#[test]
fn gw1_exactly_64_records_are_written() {
    let one = parse_records(&record_text(ID)).expect("parses").remove(0);
    let records: Vec<KeyRecord> = (0..MAX_KEYS)
        .map(|i| KeyRecord {
            id: format!("{i:08x}"),
            ..one.clone()
        })
        .collect();
    assert!(render_records(&records).is_ok(), "64 records are written");
}

/// GW1 review: `CreatedBy` follows the rule of `Name` on read: a 65-character
/// value, a blank one, or one with a leading or trailing space is refused.
#[test]
fn gw1_created_by_is_refused_on_read_by_the_name_rule() {
    for bad in [
        "c".repeat(65),
        String::new(),
        " admin".to_string(),
        "admin ".to_string(),
    ] {
        assert!(
            parse_records(&record_with("ci", "1800000000", &bad)).is_err(),
            "a bad CreatedBy {bad:?} is refused on read"
        );
    }
}

/// GW1 review: `CreatedBy` follows the rule of `Name` on write.
#[test]
fn gw1_created_by_is_refused_on_write_by_the_name_rule() {
    let base = parse_records(&record_text(ID)).expect("parses").remove(0);
    for bad in [
        "c".repeat(65),
        String::new(),
        " admin".to_string(),
        "admin ".to_string(),
    ] {
        let mut record = base.clone();
        record.created_by = bad.clone();
        assert!(
            render_records(&[record]).is_err(),
            "a bad CreatedBy {bad:?} is refused on write"
        );
    }
}

/// GW1 review: a record with a key outside the four is refused, not read past.
#[test]
fn gw1_an_unknown_key_in_a_record_is_refused() {
    let text = format!("{}Extra = x\n", record_text(ID));
    assert!(parse_records(&text).is_err(), "an unknown key is refused");
}

/// GW1 review: a lowercase `sha256` beside the `Sha256` is refused (a key is
/// its exact name; the second spelling is a second key).
#[test]
fn gw1_a_lowercase_duplicate_hash_key_is_refused() {
    let text = format!("{}sha256 = {SHA_ABC}\n", record_text(ID));
    assert!(
        parse_records(&text).is_err(),
        "a lowercase sha256 is refused"
    );
}

/// GW1 review: a section header with trailing text after `]` is refused.
#[test]
fn gw1_a_header_with_trailing_text_is_refused() {
    for header in [format!("[{ID}] note"), format!("[{ID}]x")] {
        let text = record_text(ID).replacen(&format!("[{ID}]"), &header, 1);
        assert!(
            parse_records(&text).is_err(),
            "a header {header:?} is refused"
        );
    }
}

/// GW1 review: a byte-order mark before the first section is stripped.
#[test]
fn gw1_a_bom_before_the_first_section_is_stripped() {
    let records = parse_records(&format!("\u{feff}{}", record_text(ID))).expect("parses");
    assert_eq!(records.len(), 1, "the BOM is no part of the header");
    assert_eq!(records[0].id, ID, "the id reads past the BOM");
}

/// GW1 review: CR or LF in `Name` or `CreatedBy` is refused on write.
#[test]
fn gw1_cr_or_lf_in_name_or_created_by_is_refused_on_write() {
    let base = parse_records(&record_text(ID)).expect("parses").remove(0);
    for bad in ["a\rb", "a\nb"] {
        let mut by_name = base.clone();
        by_name.name = bad.to_string();
        assert!(
            render_records(&[by_name]).is_err(),
            "a Name with {bad:?} is refused"
        );
        let mut by_creator = base.clone();
        by_creator.created_by = bad.to_string();
        assert!(
            render_records(&[by_creator]).is_err(),
            "a CreatedBy with {bad:?} is refused"
        );
    }
}

/// GW1 review: a name and creator holding `=`, brackets and non-ASCII letters
/// render and parse back to the same record.
#[test]
fn gw1_round_trip_keeps_equals_brackets_and_non_ascii() {
    let mut record = parse_records(&record_text(ID)).expect("parses").remove(0);
    record.name = "a=b [x] \u{e9}".to_string();
    record.created_by = "\u{fc}ser=[1]".to_string();
    let text = render_records(std::slice::from_ref(&record)).expect("renders");
    assert_eq!(
        parse_records(&text),
        Ok(vec![record]),
        "every field round-trips"
    );
}

/// GW1 review: a `Created` beyond the i64 range is refused, not wrapped.
#[test]
fn gw1_created_overflowing_i64_is_refused() {
    assert_eq!(
        parse_records(&record_with("ci", "9223372036854775808", "admin")),
        Err(RecordError { field: "Created" }),
        "2^63 is no i64"
    );
}

/// GW1 review: a stored hash in upper case verifies nobody: the record holds
/// lowercase only.
#[test]
fn gw1_verify_with_an_uppercase_stored_hash_is_false() {
    assert!(
        !verify(KEY, &hash(KEY).to_uppercase()),
        "the record's hash is lowercase; an upper-case one is refused"
    );
}

/// GW1 review: a record file with CRLF line endings reads.
#[test]
fn gw1_crlf_input_reads() {
    let text = record_text(ID).replace('\n', "\r\n");
    let records = parse_records(&text).expect("CRLF parses");
    assert_eq!(records.len(), 1, "one record");
    assert_eq!(records[0].name, "ci", "the value has no CR");
}
