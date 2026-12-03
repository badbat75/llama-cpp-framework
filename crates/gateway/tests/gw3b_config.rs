//! GW3b: the bootstrap file (ARCHITECTURE.md, "The gateway (R11", "Bootstrap"):
//! no file is the defaults, a bad one is an exit code with its text, the error
//! is logged without the pasted value, `Source = director` is refused.

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;

use common::Memory;
use pai_core::gateway_cfg::{Source as ConfigSource, DEFAULT_LISTEN};
use pai_gateway::run::load_config;
use serde_json::Value;

fn file_in(dir: &tempfile::TempDir, text: &str) -> PathBuf {
    let path = dir.path().join("gateway.ini");
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn gw3b_an_absent_gateway_ini_gives_the_default_listen_and_the_manager() {
    let dir = tempfile::tempdir().unwrap();
    let log = Memory::default();
    let config =
        load_config(&dir.path().join("gateway.ini"), &log).expect("an absent file is not an error");
    assert_eq!(config.listen, DEFAULT_LISTEN);
    assert_eq!(
        config.listen,
        "127.0.0.1:23600".parse::<SocketAddr>().unwrap()
    );
    assert_eq!(config.source, ConfigSource::Manager);
}

#[test]
fn gw3b_a_bad_gateway_ini_is_an_exit_code_and_a_text_that_holds_no_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = file_in(&dir, "[Gateway]\nListen = not-an-address-7x9\n");
    let (code, text) = load_config(&path, &Memory::default()).expect_err("a bad Listen is refused");
    assert_eq!(code, 1);
    assert!(text.contains("Listen"), "{text}");
    assert!(
        !text.contains("7x9"),
        "the pasted value is in the text: {text}"
    );
}

#[test]
fn gw3b_a_config_error_is_logged_once_without_the_pasted_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = file_in(&dir, "[Gateway]\nListen = not-an-address-7x9\n");
    let log = Memory::default();
    let _ = load_config(&path, &log);
    let lines = log.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("Listen"), "{lines:?}");
    assert!(!lines.iter().any(|line| line.contains("7x9")), "{lines:?}");
}

#[test]
fn gw3b_source_director_is_refused_with_a_text_naming_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = file_in(&dir, "[Gateway]\nSource = director\n");
    let (code, text) = load_config(&path, &Memory::default()).expect_err("director is refused");
    assert_eq!(code, 1);
    assert!(text.contains("Source"), "{text}");
}

#[test]
fn gw3b_a_config_error_is_logged_as_a_config_line_holding_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = file_in(&dir, "[Gateway]\nSource = director\n");
    let log = Memory::default();
    let (_, text) = load_config(&path, &log).expect_err("director is refused");
    let lines = log.lines();
    let line: Value =
        serde_json::from_str(lines.first().expect("no config line")).expect("a JSON line");
    assert_eq!(line["event"], "config", "{lines:?}");
    assert_eq!(line["error"], text.as_str(), "{lines:?}");
}

#[test]
fn gw3b_a_key_pasted_as_a_section_name_is_redacted_in_the_text_and_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let key = common::drawn("0000000a", 0xa1);
    let path = file_in(&dir, &format!("[{}]\nListen = 127.0.0.1:8591\n", key.text));
    let log = Memory::default();
    let (_, text) = load_config(&path, &log).expect_err("a section that is no Gateway is refused");
    let secret = &key.text[key.text.len() - 64..];
    assert!(
        !text.contains(&key.text) && !text.contains(secret),
        "the key is in the text: {text}"
    );
    for line in log.lines() {
        assert!(
            !line.contains(&key.text) && !line.contains(secret),
            "the key is in the log: {line}"
        );
    }
}

#[test]
fn gw3b_an_unreadable_gateway_ini_exits_1_with_a_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gateway.ini");
    std::fs::create_dir(&path).unwrap();
    let (code, text) = load_config(&path, &Memory::default()).expect_err("a folder is not a file");
    assert_eq!(code, 1);
    assert!(text.contains("gateway.ini"), "{text}");
}

#[test]
fn gw3b_a_key_pasted_as_a_key_name_is_redacted_in_the_text_and_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let key = common::drawn("0000000a", 0xa1);
    let path = file_in(&dir, &format!("[Gateway]\n{} = 1\n", key.text));
    let log = Memory::default();
    let (_, text) = load_config(&path, &log).expect_err("a key that is no Gateway key is refused");
    let secret = &key.text[key.text.len() - 64..];
    assert!(
        !text.contains(&key.text) && !text.contains(secret),
        "the key is in the text: {text}"
    );
    for line in log.lines() {
        assert!(
            !line.contains(&key.text) && !line.contains(secret),
            "the key is in the log: {line}"
        );
    }
}
