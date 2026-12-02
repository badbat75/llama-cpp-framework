//! V3b: `pai --instance <id or name>` picks the instance a command acts on
//! (ARCHITECTURE.md, the amendment "UR2, F2c, F3b, F3c, F5 and UL0 resliced",
//! item 7). Every phase here redirects the data tree, so each runs isolated
//! (`tests/mod.rs`).

use crate::cli::{run, Cli};
use crate::server_control::fake::{self, FakeClient};
use clap::Parser;
use pai_core::client::{ClientError, InstanceInfo, InstanceState};

fn cli(args: &[&str]) -> Cli {
    Cli::try_parse_from(args).expect("parses")
}

/// A pair of instances: `default` runs the profile `dp` (port 8581), `kitchen`
/// runs `kp` (port 8592, the label `kitchen`), each with its own server file.
fn two_instances(log: &fake::Log) -> FakeClient {
    let mut c = FakeClient::new(log, InstanceState::Inactive)
        .with_instance("default", "dp", 8581)
        .with_file("server@dp.ini", "[Server]\nPort = 8581\n")
        .with_file("server@kp.ini", "[Server]\nPort = 8592\n");
    c.instances[0].display = "llama.cpp :8581".into();
    let mut kitchen: InstanceInfo = c.instances[0].clone();
    kitchen.id = "kitchen".into();
    kitchen.server_profile = Some("kp".into());
    kitchen.port = 8592;
    kitchen.hostname = Some("kitchen.lan".into());
    kitchen.display = "kitchen".into();
    c.instances.push(kitchen);
    c
}

/// The calls of the fake's log that act on an instance (`start kitchen`, ...).
fn acted(log: &fake::Log) -> Vec<String> {
    log.lock()
        .unwrap()
        .iter()
        .filter(|e| e.starts_with("start ") || e.starts_with("stop ") || e.starts_with("restart "))
        .cloned()
        .collect()
}

/// Item 1: `--instance kitchen` on `control start` starts kitchen, not default.
pub(crate) fn v3b_start_reaches_the_given_instance() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let c = two_instances(&log);
    fake::scoped(fake::backend(c), || {
        run(cli(&["pai", "--instance", "kitchen", "control", "start"])).expect("start");
    });
    assert_eq!(acted(&log), ["start kitchen"], "{log:?}");
}

/// Item 1: The choice ends with its command: the next command without the flag
/// stops default (two instances, default present), not kitchen.
pub(crate) fn v3b_the_choice_ends_with_its_command() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let c = two_instances(&log);
    fake::scoped(fake::backend(c), || {
        run(cli(&["pai", "--instance", "kitchen", "control", "stop"])).expect("stop kitchen");
        run(cli(&["pai", "control", "stop"])).expect("stop default");
    });
    assert_eq!(acted(&log), ["stop kitchen", "stop default"], "{log:?}");
}

/// Item 1: `server show` reads the profile file of the chosen instance, not default's.
pub(crate) fn v3b_show_reads_the_chosen_instances_profile() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let c = two_instances(&log);
    fake::scoped(fake::backend(c), || {
        run(cli(&["pai", "--instance", "kitchen", "server", "show"])).expect("show");
    });
    let reads: Vec<String> = log
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.starts_with("read_file "))
        .cloned()
        .collect();
    assert!(
        reads.contains(&"read_file server@kp.ini".to_string()),
        "show did not read kitchen's profile: {reads:?}"
    );
    assert!(
        !reads.contains(&"read_file server@dp.ini".to_string()),
        "show read default's profile: {reads:?}"
    );
}

/// Item 1: A given name shared by two instances is the keyed ambiguity, naming both
/// ids, and nothing is done.
pub(crate) fn v3b_an_ambiguous_name_fails_with_nothing_done() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let mut c = two_instances(&log);
    c.instances[0].display = "kitchen".into();
    c.instances[0].id = "k1".into();
    c.instances[1].id = "k2".into();
    c.instances[0].server_profile = Some("dp".into());
    fake::scoped(fake::backend(c), || {
        let err = run(cli(&["pai", "--instance", "kitchen", "control", "start"]))
            .expect_err("two instances are called kitchen");
        let text = format!("{err:#}");
        assert!(text.contains("k1") && text.contains("k2"), "{text}");
    });
    assert_eq!(acted(&log), Vec::<String>::new(), "{log:?}");
}

/// Item 1: No flag with two instances and no `default` asks: the error names both,
/// and nothing is done.
pub(crate) fn v3b_no_flag_with_two_and_no_default_asks() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let mut c = two_instances(&log);
    c.instances[0].id = "alpha".into();
    c.instances[1].id = "beta".into();
    fake::scoped(fake::backend(c), || {
        let err = run(cli(&["pai", "control", "start"])).expect_err("the command must ask");
        let text = format!("{err:#}");
        assert!(text.contains("alpha") && text.contains("beta"), "{text}");
    });
    assert_eq!(acted(&log), Vec::<String>::new(), "{log:?}");
}

/// Item 1: A given name when the record cannot be read is that failure, and nothing
/// is done (default is not started either).
pub(crate) fn v3b_given_name_with_no_record_fails_with_nothing_done() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let mut c = two_instances(&log);
    c.fail_instances = Some(ClientError::Unavailable);
    fake::scoped(fake::backend(c), || {
        run(cli(&["pai", "--instance", "kitchen", "control", "start"]))
            .expect_err("no record, no instance to act on");
    });
    assert_eq!(acted(&log), Vec::<String>::new(), "{log:?}");
}

/// Item 2: On macOS (the `Direct` backend) a given `--instance` is refused with a
/// text, and the command does nothing.
pub(crate) fn v3b_direct_backend_refuses_the_flag() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let err = crate::server_control::fake::scoped(crate::server_control::Backend::Direct, || {
        run(cli(&["pai", "--instance", "kitchen", "server", "show"]))
    })
    .expect_err("Direct runs one instance: the flag is refused");
    assert!(!format!("{err:#}").is_empty());
}

/// Item 3: The pool commands act on no instance: with the record unreadable (every
/// instances call fails), `instance-profile list` still answers.
pub(crate) fn v3b_pool_commands_make_no_instances_call() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let mut c = two_instances(&log);
    c.fail_instances = Some(ClientError::Unavailable);
    fake::scoped(fake::backend(c), || {
        run(cli(&["pai", "instance-profile", "list"])).expect("the pool answers without a record");
    });
}
