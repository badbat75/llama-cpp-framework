//! MT1: the pure reads and writes of `model-tags.ini` (`model_tags.rs`).

use super::{prune, set, tags_of};

fn list(tags: &[&str]) -> Vec<String> {
    tags.iter().map(|t| t.to_string()).collect()
}

#[test]
fn tags_of_reads_the_tags_of_the_section() {
    assert_eq!(
        tags_of("[qwen]\nTags = coding,fast\n", "qwen"),
        list(&["coding", "fast"])
    );
}

#[test]
fn tags_of_matches_the_id_in_any_letter_case() {
    assert_eq!(
        tags_of("[qwen]\nTags = coding,fast\n", "QWEN"),
        list(&["coding", "fast"])
    );
}

#[test]
fn tags_of_an_absent_section_is_no_tags() {
    assert_eq!(tags_of("[other]\nTags = x\n", "qwen"), Vec::<String>::new());
}

#[test]
fn tags_of_shows_a_hand_written_list_as_read() {
    assert_eq!(
        tags_of("[qwen]\nTags = Coding, ,fast\n", "qwen"),
        list(&["Coding", "fast"])
    );
}

#[test]
fn set_replaces_the_key_and_keeps_every_other_byte() {
    let record = "# keep\n[a]\nTags = x\n\n[qwen]\nTags = old\nmodel = m\n\n[b]\nk = 1\n";
    assert_eq!(
        set(record, "qwen", &list(&["new"])),
        "# keep\n[a]\nTags = x\n\n[qwen]\nTags = new\nmodel = m\n\n[b]\nk = 1\n"
    );
}

#[test]
fn set_appends_a_new_section_after_a_newline() {
    let out = set("[a]\nk = 1", "qwen", &list(&["x"]));
    assert!(out.starts_with("[a]\nk = 1\n"), "{out:?}");
    assert_eq!(tags_of(&out, "qwen"), list(&["x"]));
}

#[test]
fn set_with_no_tags_removes_the_section_and_keeps_the_rest() {
    let record = "# keep\n[a]\nTags = x\n\n[qwen]\nTags = old\n\n[b]\nk = 1\n";
    assert_eq!(
        set(record, "qwen", &[]),
        "# keep\n[a]\nTags = x\n\n[b]\nk = 1\n"
    );
}

#[test]
fn set_with_no_tags_on_an_absent_section_writes_nothing() {
    let record = "[a]\nk = 1\n";
    assert_eq!(set(record, "qwen", &[]), record);
}

#[test]
fn prune_drops_the_sections_of_ids_in_neither_pool_text() {
    let record = "[qwen]\nTags = a\n[gone]\nTags = b\n";
    assert_eq!(prune(record, "[QWEN]\ntemp = 0.7\n"), "[qwen]\nTags = a\n");
}

#[test]
fn prune_keeps_the_record_when_every_id_is_in_the_pool() {
    let record = "[qwen]\nTags = a\n";
    assert_eq!(prune(record, "[qwen]\nmodel = m\n"), record);
}
