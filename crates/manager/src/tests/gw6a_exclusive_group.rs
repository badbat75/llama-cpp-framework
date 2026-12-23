//! GW6a (ARCHITECTURE.md, "Switching engines", "Declared"): the keys
//! `ExclusiveGroup` and `GatewayStart` of an instance's record section, their
//! verbs, the boot rule of a group, and `group` and `startable` in the rows of
//! `GatewayConfig()`. Each phase redirects the data root, so each runs through
//! `isolated` (the `#[test]`s of `mod.rs`).

use crate::manager::service::fakes::{
    Call, FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Action, Caller, Manager, ManagerError, Requester, UnitState};
use pai_core::engine::Engine;

type Mgr = Manager<FakeService, FakeAuthority, FakeResolver>;

const GATEWAY: &str = ":1.77";
const DESKTOP: &str = ":1.42";

const A: &str = "aaaaaaaa";
const B: &str = "bbbbbbbb";
const C: &str = "cccccccc";
const D: &str = "dddddddd";
/// The Strata instance.
const S: &str = "5a7a0001";

fn who() -> Caller {
    Caller(DESKTOP.into())
}

fn fresh_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    dir
}

fn mgr(service: FakeService, allow: bool) -> Mgr {
    Manager::new(
        service,
        FakeAuthority::new(allow).gateway(&Caller(GATEWAY.into())),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new())
}

fn write(engine: Engine, name: &str, text: &str) {
    let dir = crate::paths::engine_config_dir_of(engine);
    std::fs::create_dir_all(&dir).expect("the engine config folder");
    std::fs::write(dir.join(name), text).expect("seed a file");
}

fn record(engine: Engine) -> String {
    std::fs::read_to_string(crate::paths::engine_config_dir_of(engine).join("instances.ini"))
        .expect("the record")
}

/// The verbs: who is refused, what is written, and that every other key stays.
pub(crate) fn gw6a_the_verbs_write_the_two_keys_and_refuse_phase() {
    let _root = fresh_root();
    let llama = format!(
        "[{A}]\nInstanceProfile = p\nPort = 8580\nLabel = alpha\nnote = keep me\n\n\
         [{B}]\nInstanceProfile = p\nPort = 8581\n"
    );
    let strata = format!("[{S}]\nInstanceProfile = sp\nPort = 23620\nEngine = strata\n");
    write(Engine::LlamaCpp, "instances.ini", &llama);
    write(Engine::Strata, "instances.ini", &strata);

    let refused = mgr(FakeService::new(), false);
    assert_eq!(
        refused.set_instance_group(&who(), A, "llms"),
        Err(ManagerError::NotAuthorized),
        "a non-member sets no group"
    );
    assert_eq!(
        refused.set_instance_gateway_start(&who(), A, true),
        Err(ManagerError::NotAuthorized),
        "a non-member marks nothing"
    );
    assert_eq!(record(Engine::LlamaCpp), llama, "refused: nothing written");

    let m = mgr(FakeService::new(), true);
    for (id, error) in [
        ("ffffffff", ManagerError::NoInstance),
        ("../x", ManagerError::InvalidId),
    ] {
        assert_eq!(
            m.set_instance_group(&who(), id, "llms"),
            Err(error.clone()),
            "{id}"
        );
        assert_eq!(
            m.set_instance_gateway_start(&who(), id, true),
            Err(error),
            "{id}"
        );
    }
    match m.set_instance_group(&who(), A, "Big Models") {
        Err(ManagerError::Invalid(r)) => assert_eq!(r.key, "instance-bad-group"),
        other => panic!("a text that is no tag word: {other:?}"),
    }
    assert_eq!(record(Engine::LlamaCpp), llama, "refused: nothing written");

    let with = |lines: &str| llama.replace("note = keep me\n", &format!("note = keep me\n{lines}"));
    assert_eq!(m.set_instance_group(&who(), A, " llms "), Ok(()));
    assert_eq!(record(Engine::LlamaCpp), with("ExclusiveGroup = llms\n"));
    assert_eq!(m.set_instance_group(&who(), A, "rerank"), Ok(()));
    assert_eq!(
        record(Engine::LlamaCpp),
        with("ExclusiveGroup = rerank\n"),
        "at most one group an instance"
    );
    assert_eq!(m.set_instance_gateway_start(&who(), A, true), Ok(()));
    assert_eq!(
        record(Engine::LlamaCpp),
        with("ExclusiveGroup = rerank\nGatewayStart = true\n")
    );
    assert_eq!(m.set_instance_gateway_start(&who(), A, false), Ok(()));
    assert_eq!(
        record(Engine::LlamaCpp),
        with("ExclusiveGroup = rerank\n"),
        "off is absent"
    );
    assert_eq!(m.set_instance_group(&who(), A, "  "), Ok(()));
    assert_eq!(record(Engine::LlamaCpp), llama, "blank removes the key");
    assert!(
        m.authority()
            .asked
            .lock()
            .unwrap()
            .iter()
            .all(|(_, action)| *action == Action::Configure),
        "both verbs ask configure"
    );

    assert_eq!(m.set_instance_group(&who(), S, "llms"), Ok(()));
    assert_eq!(m.set_instance_gateway_start(&who(), S, true), Ok(()));
    let written = record(Engine::Strata);
    assert!(
        written.contains("ExclusiveGroup = llms\n") && written.contains("GatewayStart = true\n"),
        "a Strata instance's keys are in Strata's record: {written}"
    );
    assert_eq!(record(Engine::LlamaCpp), llama);
}

fn boot_record(keys_of_d: &str) {
    write(
        Engine::LlamaCpp,
        "instances.ini",
        &format!(
            "[{A}]\nInstanceProfile = p\nPort = 8580\nLabel = alpha\nExclusiveGroup = llms\n\n\
             [{B}]\nInstanceProfile = p\nPort = 8581\nExclusiveGroup = llms\n\n\
             [{C}]\nInstanceProfile = p\nPort = 8582\nExclusiveGroup = embed\n\n\
             [{D}]\nInstanceProfile = p\nPort = 8583\n{keys_of_d}"
        ),
    );
    write(
        Engine::Strata,
        "instances.ini",
        &format!(
            "[{S}]\nInstanceProfile = sp\nPort = 23620\nEngine = strata\nLabel = swift\n\
             ExclusiveGroup = llms\n"
        ),
    );
}

fn booted(ids: &[&str]) -> Mgr {
    let service = FakeService::new();
    service
        .enabled
        .lock()
        .unwrap()
        .extend(ids.iter().map(|id| id.to_string()));
    mgr(service, true)
}

fn enabled(m: &Mgr) -> Vec<String> {
    m.service()
        .enabled
        .lock()
        .unwrap()
        .iter()
        .cloned()
        .collect()
}

fn assert_boot_refusal(answer: Result<(), ManagerError>, holder: &str) {
    match answer {
        Err(ManagerError::Invalid(r)) => {
            assert_eq!(r.key, "exclusive-group-boot");
            assert_eq!(
                r.values.first().map(String::as_str),
                Some(holder),
                "the refusal names the other instance"
            );
        }
        other => panic!("a second boot member of {holder}'s group: {other:?}"),
    }
}

/// A group has at most one member enabled at boot, across both engines.
pub(crate) fn gw6a_a_second_boot_member_of_a_group_is_refused_phase() {
    let _root = fresh_root();
    boot_record("");

    let m = booted(&[A]);
    assert_boot_refusal(m.set_boot_enabled(&who(), B, true), "alpha");
    assert_boot_refusal(m.set_boot_enabled(&who(), S, true), "alpha");
    assert_eq!(enabled(&m), vec![A.to_string()], "nothing was enabled");
    assert!(
        !m.service()
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| matches!(c, Call::SetBootEnabled(..))),
        "the service manager is asked to enable nothing"
    );
    for (id, on) in [(B, false), (A, true), (C, true), (D, true)] {
        assert_eq!(m.set_boot_enabled(&who(), id, on), Ok(()), "{id} {on}");
    }

    let before = record(Engine::LlamaCpp);
    assert_boot_refusal(m.set_instance_group(&who(), D, "llms"), "alpha");
    assert_eq!(record(Engine::LlamaCpp), before, "refused: nothing written");
    assert_eq!(m.set_instance_group(&who(), D, "rerank"), Ok(()));
    assert_eq!(
        m.set_instance_group(&who(), A, "llms"),
        Ok(()),
        "the boot member stays in its own group"
    );

    // A Strata boot member holds the group against a llama.cpp one.
    boot_record("");
    let m = booted(&[S]);
    assert_boot_refusal(m.set_boot_enabled(&who(), B, true), "swift");

    // Joining without being enabled at boot is allowed.
    boot_record("");
    let m = booted(&[A]);
    assert_eq!(m.set_instance_group(&who(), D, "llms"), Ok(()));

    // Leaving is never refused, from a state that already breaks the rule.
    boot_record("");
    let m = booted(&[A, B]);
    assert_eq!(m.set_instance_group(&who(), B, ""), Ok(()), "leaving");
    assert_eq!(m.set_boot_enabled(&who(), A, false), Ok(()));

    // The other member's boot state cannot be read: nothing is enabled.
    boot_record("");
    let mut service = FakeService::new();
    service.failing = vec![A.into()];
    let m = mgr(service, true);
    assert!(
        matches!(
            m.set_boot_enabled(&who(), B, true),
            Err(ManagerError::Service(_))
        ),
        "an unreadable boot state of a member refuses the enable"
    );
    assert_eq!(enabled(&m), Vec::<String>::new());
}

/// `group` and `startable` of the rows come from the record; startable is a
/// marked, stopped instance with model profiles that is not being re-keyed.
pub(crate) fn gw6a_the_rows_carry_group_and_startable_phase() {
    let _root = fresh_root();
    const MODEL: &str = "20000001";
    let pool = format!("[{MODEL}]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n");
    let profiles = format!(
        "[full]\nServerProfile = srv\n[full/{MODEL}]\nsame-as = {MODEL}\n\n[empty]\nServerProfile = srv\n"
    );
    write(Engine::LlamaCpp, "models.ini", &pool);
    write(Engine::LlamaCpp, "instance-profiles.ini", &profiles);
    write(
        Engine::LlamaCpp,
        "server@srv.ini",
        "[Server]\nHostname = 127.0.0.1\n",
    );
    let marked = "GatewayStart = true\n";
    let grouped = "ExclusiveGroup = llms\nGatewayStart = true\n";
    // (id, instance profile, extra keys, expected group, expected startable)
    let cases: [(&str, &str, &str, Option<&str>, bool); 7] = [
        ("10000001", "full", grouped, Some("llms"), true),
        ("10000002", "full", marked, None, true),
        (
            "10000003",
            "full",
            "ExclusiveGroup = llms\n",
            Some("llms"),
            false,
        ),
        ("10000004", "full", grouped, Some("llms"), false), // running
        ("10000005", "empty", marked, None, false),
        (
            "10000006",
            "full",
            "GatewayStart = true\nRekeyTo = 1a2b3c4d\n",
            None,
            false,
        ),
        ("10000007", "full", "GatewayStart = maybe\n", None, false),
    ];
    let mut text = String::new();
    for (port, (id, profile, keys, _, _)) in (8580..).zip(cases) {
        text.push_str(&format!(
            "[{id}]\nInstanceProfile = {profile}\nPort = {port}\n{keys}\n"
        ));
        write(
            Engine::LlamaCpp,
            &format!("models@{id}.ini"),
            &pai_core::assign::render_profile(&pool, &profiles, profile),
        );
    }
    write(Engine::LlamaCpp, "instances.ini", &text);

    // One Strata instance, marked and grouped, with its one model.
    write(
        Engine::Strata,
        "instance-profiles.ini",
        "[sp]\nServerProfile = srv\n\n[sp/swift]\nsame-as = swift\n",
    );
    write(
        Engine::Strata,
        "models.ini",
        "[swift]\nmodel = /models/qwen.gguf\ndisplay-name = qwen\n",
    );
    write(
        Engine::Strata,
        "server@srv.ini",
        "[Server]\nName = Swift\nBackend = hip\n",
    );
    let bin = crate::paths::strata_install_dir()
        .expect("a Strata install folder under the redirect")
        .join("hip")
        .join("bin");
    std::fs::create_dir_all(&bin).expect("the backend folder");
    std::fs::write(bin.join("strata"), "").expect("bin/strata");
    write(
        Engine::Strata,
        "instances.ini",
        &format!(
            "[{S}]\nInstanceProfile = sp\nPort = 23620\nBind = localhost\nEngine = strata\n{grouped}"
        ),
    );

    let mut service = FakeService::new();
    service.state = UnitState::Inactive;
    service.running = vec!["10000004".into()];
    let m = mgr(service, true);
    let gateway = Requester {
        caller: Caller(GATEWAY.into()),
        principal: None,
    };
    let cfg = m.gateway_config(&gateway).expect("the gateway is answered");
    let row = |name: String| {
        let b = cfg
            .backends
            .iter()
            .find(|b| b.name == name)
            .unwrap_or_else(|| panic!("no row {name}"));
        (b.group.clone(), b.startable, b.models.len())
    };
    for (id, profile, _, group, startable) in cases {
        let (got_group, got_startable, models) = row(format!("llama.cpp-{id}"));
        assert_eq!(models, usize::from(profile == "full"), "fixture: {id}");
        assert_eq!(
            (got_group.as_deref(), got_startable),
            (group, startable),
            "{id}"
        );
    }
    assert_eq!(
        row(format!("strata-{S}")),
        (Some("llms".to_string()), true, 1),
        "a Strata row reads Strata's record"
    );
    assert!(
        m.service()
            .calls
            .lock()
            .unwrap()
            .iter()
            .all(|c| matches!(c, Call::Status(_))),
        "reading the rows starts and stops nothing"
    );

    // A failed unit is stopped too: the marked instance stays startable.
    let mut service = FakeService::new();
    service.state = UnitState::Failed;
    let cfg = mgr(service, true)
        .gateway_config(&gateway)
        .expect("the gateway is answered");
    let failed = cfg
        .backends
        .iter()
        .find(|b| b.name == "llama.cpp-10000001")
        .expect("the row of the failed unit");
    assert_eq!(
        (failed.state.as_str(), failed.startable),
        ("failed", true),
        "a marked instance whose unit failed is startable"
    );
}
