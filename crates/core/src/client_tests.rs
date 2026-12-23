use super::*;
use serde_json::json;

const PREFIX: &str = "org.privateai.Manager1.Error.";

fn reply(kind: &str, message: &str) -> ClientError {
    ClientError::from_reply(&format!("{PREFIX}{kind}"), message)
}

fn refusal(key: &'static str, values: &[&str]) -> Refusal {
    Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    }
}

/// The error keys of the client, with how many `{N}` each takes.
const KEYS: [(&str, usize); 14] = [
    ("client-not-authorized", 0),
    ("client-invalid-id", 0),
    ("client-no-instance", 0),
    ("client-bad-file-name", 0),
    ("client-address-in-use", 1),
    ("client-no-server-profile", 0),
    ("client-server-profile-in-use", 2),
    ("client-server-profile-exists", 1),
    ("client-unresolvable-host", 1),
    ("client-service-failed", 1),
    ("client-io-failed", 1),
    ("client-changed", 0),
    ("client-unavailable", 0),
    ("client-other", 1),
];

// ── The instance verbs (slice 16) ───────────────────────────────────

/// A client that speaks only the methods with no default body: the shape
/// of a transport of an older manager.
struct Bare;

impl ManagerClient for Bare {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(None)
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), ClientError> {
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
}

/// `create_instance(engine, instance_profile, label, hostname, port)` and
/// `remove_instance(id)` are on the trait, each answering the default body that
/// names the verb a transport does not speak: a new fake client gains both
/// without writing either, as slice 14's `create_server_profile` does. A
/// transport that speaks them overrides them.
#[test]
fn the_instance_verbs_are_on_the_trait_with_the_default_body() {
    for (verb, answer) in [
        (
            "CreateInstance",
            Bare.create_instance("llama.cpp", "big", "", "", 0)
                .map(|_| ()),
        ),
        ("RemoveInstance", Bare.remove_instance("lan-2")),
    ] {
        match answer {
            Err(ClientError::Other(detail)) => {
                assert!(detail.contains(verb), "{verb}: {detail:?}");
            }
            other => panic!("{verb}: the default body is not Other: {other:?}"),
        }
    }
}

/// The default body of `used_by` over a pool in the Shadow form, read per
/// profile with no list revision (the D-Bus shape): `lab` holds a configuration
/// of `Qwen3-27B`, `edge` holds none, `big` holds two, one of them in another
/// spelling of the model, so `big` is listed once. The answer keeps the pool's
/// order (`lab` before `big`, not sorted), and the pool's profile `edge`, which
/// holds nothing, is skipped.
#[test]
fn used_by_default_body_matches_the_pool_ignoring_case_once_in_order() {
    let revision = "[lab]\nServerProfile = default\n\
                    [lab/c1]\nsame-as = Qwen3-27B\n\
                    [lab/c2]\nsame-as = DeepSeek-V3\n\
                    [edge]\nServerProfile = default\n\
                    [big]\nServerProfile = default\n\
                    [big/c3]\nsame-as = qwen3-27b\n\
                    [big/c4]\nsame-as = QWEN3-27B\n";
    let pool = ShadowPool::new(
        &[
            ("lab", &["c1", "c2"]),
            ("edge", &[]),
            ("big", &["c3", "c4"]),
        ],
        revision,
    )
    .without_list_revision();
    assert_eq!(
        pool.used_by("Qwen3-27B").expect("the pool answers"),
        ["lab", "big"],
        "case-insensitive, one id once, pool order"
    );
}

/// A client whose pool holds Shadows: each profile lists its configuration
/// ids as entries (what the wire carries), and the file's text is the
/// revision `instance_profiles` answers (unless `without_list_revision`
/// empties it, as the D-Bus list does) and `instance_profile` answers. The
/// `same-as` of a configuration is only in that text. `failing_read` makes
/// `instance_profile` of one profile answer the error it is given.
struct ShadowPool {
    profiles: Vec<(String, Vec<String>)>,
    revision: String,
    list_revision: bool,
    failing: Option<(&'static str, ErrorMaker)>,
}

/// The maker of the error a failing read answers.
type ErrorMaker = fn() -> ClientError;

impl ShadowPool {
    fn new(profiles: &[(&str, &[&str])], revision: &str) -> Self {
        Self {
            profiles: profiles
                .iter()
                .map(|(id, entries)| {
                    (
                        id.to_string(),
                        entries.iter().map(|e| e.to_string()).collect(),
                    )
                })
                .collect(),
            revision: revision.to_string(),
            list_revision: true,
            failing: None,
        }
    }

    fn without_list_revision(mut self) -> Self {
        self.list_revision = false;
        self
    }

    fn failing_read(mut self, profile: &'static str, make: fn() -> ClientError) -> Self {
        self.failing = Some((profile, make));
        self
    }
}

impl ManagerClient for ShadowPool {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(None)
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), ClientError> {
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        Ok(self
            .profiles
            .iter()
            .map(|(id, entries)| InstanceProfileInfo {
                id: id.clone(),
                server_profile: "default".to_string(),
                entries: entries.clone(),
                revision: if self.list_revision {
                    self.revision.clone()
                } else {
                    String::new()
                },
            })
            .collect())
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        if let Some((failing, make)) = &self.failing {
            if *failing == profile {
                return Err(make());
            }
        }
        self.profiles
            .iter()
            .find(|(id, _)| id == profile)
            .map(|(id, entries)| InstanceProfileInfo {
                id: id.clone(),
                server_profile: "default".to_string(),
                entries: entries.clone(),
                revision: self.revision.clone(),
            })
            .ok_or_else(|| ClientError::NoInstanceProfile(profile.to_string()))
    }
}

/// `used_by` answers the profiles holding a configuration whose `same-as`
/// is the model, not the configuration ids: `A` holds two configurations of
/// `Qwen3-27B`, `B` one, so the answer is `A` (once) then `B`.
#[test]
fn used_by_answers_the_profiles_whose_configurations_are_shadows_of_the_model() {
    let revision = "[A]\nServerProfile = default\n\
                    [A/c1]\nsame-as = Qwen3-27B\n\
                    [A/c2]\nsame-as = Qwen3-27B\n\
                    [B]\nServerProfile = default\n\
                    [B/c3]\nsame-as = Qwen3-27B\n";
    let pool = ShadowPool::new(&[("A", &["c1", "c2"]), ("B", &["c3"])], revision);
    assert_eq!(
        pool.used_by("Qwen3-27B").expect("the pool answers"),
        ["A", "B"],
        "two configurations of the model in A, one in B: A once, then B"
    );
}

/// A configuration of another model is no owner of `Qwen3-27B`. The
/// positive control asks for the other model, whose two configurations live
/// in `A` and `B`, so the empty answer for `Qwen3-27B` is not a vacuous pass.
#[test]
fn used_by_a_configuration_of_another_model_gives_no_owner_of_this_one() {
    let revision = "[A]\nServerProfile = default\n\
                    [A/c1]\nsame-as = Gemma-3\n\
                    [B]\nServerProfile = default\n\
                    [B/c2]\nsame-as = Gemma-3\n";
    let pool = ShadowPool::new(&[("A", &["c1"]), ("B", &["c2"])], revision);
    assert_eq!(
        pool.used_by("Gemma-3").expect("the pool answers"),
        ["A", "B"],
        "positive control: the configurations of Gemma-3 are found"
    );
    assert!(
        pool.used_by("Qwen3-27B")
            .expect("the pool answers")
            .is_empty(),
        "a configuration of Gemma-3 is no owner of Qwen3-27B"
    );
}

/// The `same-as` of a configuration is compared without case: `qwen3-27b`
/// in the file answers the query `Qwen3-27B`.
#[test]
fn used_by_compares_the_same_as_of_a_configuration_ignoring_case() {
    let revision = "[A]\nServerProfile = default\n\
                    [A/c1]\nsame-as = qwen3-27b\n";
    let pool = ShadowPool::new(&[("A", &["c1"])], revision);
    assert_eq!(
        pool.used_by("Qwen3-27B").expect("the pool answers"),
        ["A"],
        "the same-as is compared without case"
    );
}

/// The pool's text is read per profile when the list carries none (the D-Bus
/// list answers an empty revision): `A`'s own read gives the text, so `A`
/// owns the model.
#[test]
fn used_by_reads_a_profile_text_when_the_list_has_none() {
    let revision = "[A]\nServerProfile = default\n\
                    [A/c1]\nsame-as = Qwen3-27B\n";
    let pool = ShadowPool::new(&[("A", &["c1"])], revision).without_list_revision();
    assert_eq!(
        pool.used_by("Qwen3-27B").expect("the pool answers"),
        ["A"],
        "the profile's own read carries the text the same-as is read from"
    );
}

/// A profile deleted between the list and its read is no error for the
/// answer: that profile owns nothing, and the others still answer.
#[test]
fn used_by_a_profile_deleted_between_the_list_and_the_read_is_no_owner_and_no_error() {
    let revision = "[A]\nServerProfile = default\n\
                    [A/c1]\nsame-as = Qwen3-27B\n\
                    [B]\nServerProfile = default\n\
                    [B/c2]\nsame-as = Qwen3-27B\n";
    let pool = ShadowPool::new(&[("A", &["c1"]), ("B", &["c2"])], revision)
        .without_list_revision()
        .failing_read("A", || ClientError::NoInstanceProfile("A".into()));
    assert_eq!(
        pool.used_by("Qwen3-27B")
            .expect("a profile gone between the list and the read is no error"),
        ["B"],
        "A is gone, so it owns nothing; B still answers"
    );
}

/// Any other failure of the profile's read is the answer's error: an
/// unknown failure and a refused read are not "no owner".
#[test]
fn used_by_a_failed_profile_read_is_an_error_not_no_owner() {
    let makers: [(&str, ErrorMaker); 2] = [
        ("other", || ClientError::Other("boom".into())),
        ("not authorized", || ClientError::NotAuthorized),
    ];
    for (case, make) in makers {
        let revision = "[A]\nServerProfile = default\n\
                        [A/c1]\nsame-as = Qwen3-27B\n";
        let pool = ShadowPool::new(&[("A", &["c1"])], revision)
            .without_list_revision()
            .failing_read("A", make);
        assert!(
            pool.used_by("Qwen3-27B").is_err(),
            "{case}: the failed read of A is the answer's error, not no owner"
        );
    }
}

/// An entry whose id is the model's id is no owner unless its `same-as` is
/// the model: `A`'s entry `Qwen3-27B` is a configuration of `Gemma-3`, so only
/// `B`, whose configuration is `Qwen3-27B`'s, answers.
#[test]
fn used_by_an_entry_named_like_the_model_is_no_owner_when_its_same_as_is_another_model() {
    let revision = "[A]\nServerProfile = default\n\
                    [A/Qwen3-27B]\nsame-as = Gemma-3\n\
                    [B]\nServerProfile = default\n\
                    [B/c2]\nsame-as = Qwen3-27B\n";
    let pool = ShadowPool::new(&[("A", &["Qwen3-27B"]), ("B", &["c2"])], revision);
    assert_eq!(
        pool.used_by("Qwen3-27B").expect("the pool answers"),
        ["B"],
        "the entry id is not the model's owner: only the same-as is"
    );
}

// ── States ──────────────────────────────────────────────────────────

#[test]
fn every_state_the_manager_sends_has_its_variant() {
    for (name, state) in [
        ("active", InstanceState::Active),
        ("inactive", InstanceState::Inactive),
        ("activating", InstanceState::Activating),
        ("deactivating", InstanceState::Deactivating),
        ("failed", InstanceState::Failed),
    ] {
        assert_eq!(InstanceState::from_name(name), state, "{name}");
    }
}

#[test]
fn an_unknown_state_keeps_its_name() {
    for name in ["maintenance", "Active", "", "no such state"] {
        assert_eq!(
            InstanceState::from_name(name),
            InstanceState::Other(name.to_string()),
            "{name:?}"
        );
    }
}

/// The name a state was read from is the name it gives back, an unknown
/// one included: what the bff passes on to the web UI.
#[test]
fn every_state_gives_back_the_manager_s_name() {
    for name in [
        "active",
        "inactive",
        "activating",
        "deactivating",
        "failed",
        "maintenance",
        "",
    ] {
        assert_eq!(InstanceState::from_name(name).name(), name, "{name:?}");
    }
}

// ── Error replies ───────────────────────────────────────────────────

#[test]
fn every_manager_error_name_has_its_variant() {
    assert_eq!(
        reply("NotAuthorized", "NotAuthorized"),
        ClientError::NotAuthorized
    );
    assert_eq!(reply("InvalidId", "InvalidId"), ClientError::InvalidId);
    assert_eq!(reply("NoInstance", "NoInstance"), ClientError::NoInstance);
    assert_eq!(
        reply("BadFileName", "BadFileName"),
        ClientError::BadFileName
    );
    assert_eq!(
        reply("AddressInUse", "default"),
        ClientError::AddressInUse("default".into())
    );
    // The server profile refusals of `SetInstanceProfileServer`: the name
    // alone, and the pair the message carries, profile first.
    assert_eq!(
        reply("NoServerProfile", "big"),
        ClientError::NoServerProfile("big".into())
    );
    assert_eq!(
        reply("ServerProfileInUse", "big\u{1f}lan-2"),
        ClientError::ServerProfileInUse("big".into(), "lan-2".into())
    );
    assert_eq!(
        reply("ServerProfileInUse", "\u{1f}lan-2"),
        ClientError::ServerProfileInUse(String::new(), "lan-2".into()),
        "an empty profile name is still the pair the manager sent"
    );
    // A message that is not a pair is no answer the client can spell out.
    match reply("ServerProfileInUse", "big") {
        ClientError::Other(detail) => {
            assert!(detail.contains("big"), "{detail:?}");
        }
        other => panic!("a name with no separator: {other:?}"),
    }
    assert_eq!(
        reply("UnresolvableHost", "nowhere.invalid"),
        ClientError::UnresolvableHost("nowhere.invalid".into())
    );
    let systemd = "Unit llama.cpp@default.service not found.";
    assert_eq!(
        reply("Service", systemd),
        ClientError::Service(systemd.into())
    );
    assert_eq!(
        reply("Io", "permission denied"),
        ClientError::Io("permission denied".into())
    );
    // The compare and swap refused: the wire name of the face's
    // `ManagerError::Changed` (both transports reply it).
    assert_eq!(reply("Changed", "Changed"), ClientError::Changed);
}

#[test]
fn an_invalid_reply_decodes_the_refusal() {
    let r = refusal(
        "not-whole-number-in-range",
        &["Port", "70000", "1", "65535"],
    );
    assert_eq!(reply("Invalid", &r.encode()), ClientError::Invalid(r));
    let r = refusal("moe-cache-with-tensor-split", &[]);
    assert_eq!(reply("Invalid", &r.encode()), ClientError::Invalid(r));
}

/// An Invalid whose message is no refusal (a newer manager's key, say)
/// is not dropped: it comes back as Other, with what it said.
#[test]
fn an_invalid_reply_that_is_no_refusal_is_other() {
    for message in ["", "no-such-key\u{1f}x"] {
        match reply("Invalid", message) {
            ClientError::Other(detail) => {
                assert!(detail.contains(message), "{detail:?} for {message:?}")
            }
            other => panic!("{message:?}: {other:?}"),
        }
    }
}

/// The bus's answers when nobody owns the name, and a peer that does
/// not serve the manager's object: no manager to ask.
#[test]
fn no_manager_on_the_other_end_is_unavailable() {
    for name in [
        "org.freedesktop.DBus.Error.ServiceUnknown",
        "org.freedesktop.DBus.Error.NameHasNoOwner",
        "org.freedesktop.DBus.Error.UnknownObject",
    ] {
        assert_eq!(
            ClientError::from_reply(name, "The name is not activatable"),
            ClientError::Unavailable,
            "{name}"
        );
    }
}

#[test]
fn any_other_error_name_is_other_and_keeps_name_and_message() {
    for (name, message) in [
        (
            "org.freedesktop.DBus.Error.AccessDenied",
            "Rejected send message",
        ),
        (
            "org.freedesktop.DBus.Error.UnknownMethod",
            "Unknown method 'Reload'",
        ),
        ("org.privateai.Manager1.Error.NewKind", "detail"),
        ("org.privateai.Manager1.Error.", ""),
    ] {
        match ClientError::from_reply(name, message) {
            ClientError::Other(detail) => {
                assert!(detail.contains(name), "{detail:?} names {name}");
                assert!(detail.contains(message), "{detail:?} keeps {message:?}");
            }
            other => panic!("{name}: {other:?}"),
        }
    }
}

// ── Texts ───────────────────────────────────────────────────────────

fn placeholders(text: &str) -> usize {
    (0..10)
        .filter(|n| text.contains(&format!("{{{n}}}")))
        .count()
}

#[test]
fn every_error_key_is_in_both_strings_files_with_its_placeholders() {
    for file in [include_str!("../strings/cli.toml")] {
        let table = crate::strings::parse(file);
        for (key, n) in KEYS {
            let text = table.get(key).unwrap_or_else(|| panic!("{key} missing"));
            assert_eq!(placeholders(text), n, "{key}: {text:?}");
        }
    }
}

#[test]
fn every_error_renders_its_own_text() {
    let gui = crate::strings::parse(include_str!("../strings/cli.toml"));
    let fill = |key: &str, arg: &str| {
        gui.get(key)
            .unwrap_or_else(|| panic!("{key} missing from cli.toml"))
            .replace("{0}", arg)
    };
    for (error, expected) in [
        (
            ClientError::NotAuthorized,
            fill("client-not-authorized", ""),
        ),
        (ClientError::InvalidId, fill("client-invalid-id", "")),
        (ClientError::NoInstance, fill("client-no-instance", "")),
        (ClientError::BadFileName, fill("client-bad-file-name", "")),
        (
            ClientError::AddressInUse("default".into()),
            fill("client-address-in-use", "default"),
        ),
        (
            ClientError::NoServerProfile("big".into()),
            gui.get("client-no-server-profile")
                .expect("client-no-server-profile in cli.toml")
                .clone(),
        ),
        (
            ClientError::ServerProfileInUse("big".into(), "lan-2".into()),
            gui.get("client-server-profile-in-use")
                .expect("client-server-profile-in-use in cli.toml")
                .replace("{0}", "big")
                .replace("{1}", "lan-2"),
        ),
        (
            ClientError::UnresolvableHost("gpu-box.lan".into()),
            fill("client-unresolvable-host", "gpu-box.lan"),
        ),
        (
            ClientError::Service("Unit llama.cpp@default.service not found.".into()),
            fill(
                "client-service-failed",
                "Unit llama.cpp@default.service not found.",
            ),
        ),
        (
            ClientError::Io("permission denied".into()),
            fill("client-io-failed", "permission denied"),
        ),
        (ClientError::Unavailable, fill("client-unavailable", "")),
        (ClientError::Changed, fill("client-changed", "")),
        (
            ClientError::Other("connection reset".into()),
            fill("client-other", "connection reset"),
        ),
    ] {
        assert_eq!(error.text(), expected, "{error:?}");
    }
}

/// The reply of a create that found the file already there: its own error,
/// named, with the profile in its text. A client that does not know the
/// reply lands it in `Other`, and the web service answers a clash as a
/// broken manager (502) instead of a conflict (409).
#[test]
fn a_server_profile_that_exists_decodes_to_its_own_error() {
    let e = ClientError::from_reply(&format!("{ERROR_PREFIX}ServerProfileExists"), "big");
    assert!(
        !matches!(e, ClientError::Other(_)),
        "a known reply must not land in Other: {e:?}"
    );
    let gui = crate::strings::parse(include_str!("../strings/cli.toml"));
    let text = gui
        .get("client-server-profile-exists")
        .expect("client-server-profile-exists in cli.toml")
        .replace("{0}", "big");
    assert_eq!(e.text(), text, "{e:?}");
    assert!(e.text().contains("big"), "the text names the profile");
}

/// The address-in-use sentence names the holder of the address and
/// nothing beside it: no lead-in, so it reads the same for a competing
/// instance and for the web service, whose name is longer than any
/// instance's. The strings file, byte for byte.
#[test]
fn the_address_in_use_text_names_only_the_holder() {
    assert_eq!(
        crate::strings::parse(include_str!("../strings/cli.toml"))
            .get("client-address-in-use")
            .expect("client-address-in-use in cli.toml"),
        "{0} already uses that address and port."
    );
}

/// Filled with the web service's name, the text is the sentence about it:
/// the name is the whole subject, the sentence carries no word that the
/// service's name does not fit.
#[test]
fn the_address_in_use_text_filled_with_the_service_name() {
    assert_eq!(
        ClientError::AddressInUse("private-ai-bff".into()).text(),
        "private-ai-bff already uses that address and port."
    );
}

/// The in-use sentence of a server profile names the profile and the
/// instance that holds it, in the order the manager sends them: the CLI's
/// file and the GUI's say the same, `text()` reads the GUI's.
#[test]
fn the_server_profile_in_use_text_names_the_profile_then_the_instance() {
    assert_eq!(
        ClientError::ServerProfileInUse("big".into(), "lan-2".into()).text(),
        "The server profile big is already used by instance lan-2."
    );
    assert_eq!(
        crate::strings::parse(include_str!("../strings/cli.toml"))
            .get("client-server-profile-in-use")
            .expect("client-server-profile-in-use in cli.toml"),
        "The server profile {0} is already used by instance {1}."
    );
}

/// A server profile the engine has none of: the sentence says there is
/// none, as the one about an instance does, and names nothing.
#[test]
fn the_no_server_profile_text_says_there_is_none() {
    assert_eq!(
        ClientError::NoServerProfile("big".into()).text(),
        "There is no server profile of that name."
    );
    assert_eq!(
        crate::strings::parse(include_str!("../strings/cli.toml"))
            .get("client-no-server-profile")
            .expect("client-no-server-profile in cli.toml"),
        "There is no server profile of that name."
    );
}

/// A refused write shows the refusal's own text, values filled in.
#[test]
fn an_invalid_error_renders_the_refusal() {
    let r = refusal("comment-markers", &["StateDir"]);
    let text = ClientError::Invalid(r.clone()).text();
    assert_eq!(text, r.text());
    assert!(
        text.contains("StateDir") && text != "comment-markers",
        "{text:?}"
    );
}

/// A client that speaks none of the compare and swap: the trait's default
/// body, for a transport that has no such method.
struct NoCompareSwap;

impl ManagerClient for NoCompareSwap {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(vec![])
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(None)
    }
    fn write_file(
        &self,
        _name: &str,
        _contents: &str,
        _keep_api_key: bool,
    ) -> Result<(), ClientError> {
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((false, false))
    }
}

/// The default body: a call the client cannot make, said as `Other` with
/// a detail. Never Ok, never one of the manager's refusals: a caller
/// must not read a transport with no compare and swap as a write the
/// manager refused, and never Ok: a client that cannot switch an instance
/// profile's server profile must not report one as switched. A transport
/// that speaks the method overrides the body (the round trips are in
/// `pai-manager`'s e2e).
#[test]
fn a_client_of_the_default_body_reports_other() {
    match NoCompareSwap.write_file_if("models.ini", "[x]\nmodel = /m/x.gguf\n", "") {
        Err(ClientError::Other(detail)) => {
            assert!(!detail.is_empty(), "the detail says why: {detail:?}")
        }
        other => panic!("the trait's default body: {other:?}"),
    }
    match NoCompareSwap.set_instance_profile_server("default", "big") {
        Err(ClientError::Other(detail)) => {
            assert!(!detail.is_empty(), "the detail says why: {detail:?}")
        }
        other => panic!("the trait's default body: {other:?}"),
    }
}

// ── D-Bus ───────────────────────────────────────────────────────────

#[cfg(target_os = "linux")]
#[test]
fn the_dbus_names_are_the_managers() {
    assert_eq!(dbus::BUS_NAME, "org.privateai.Manager1");
    assert_eq!(dbus::OBJECT_PATH, "/org/privateai/Manager1");
    assert_eq!(dbus::INTERFACE, "org.privateai.Manager1");
}

// ── The node's devices (G2, ARCHITECTURE.md 1) ───────────────────────

/// The shape every transport of the manager must read: the probe's moment
/// (Unix seconds UTC, `None` when no probe answered) and one entry per
/// device, in the probe's order, with the id `device` takes, the product
/// name, the backend and both sizes in MiB. The sizes are u64: a card's
/// total fits no u32 once a node grows.
///
/// R1 adds the host's inventory beside the list (ARCHITECTURE.md (1) "The
/// node inventory"): `ram_mib`, the host's total physical memory in MiB,
/// and `cpu_threads`, the logical CPUs the manager may use (the count
/// `std::thread::available_parallelism` answers, the width of the D-Bus
/// `u`). The names are the contract for every transport, the bff's JSON
/// `ramMib` and `cpuThreads`, and the manager's `ram_mib` and
/// `cpu_threads`.
#[test]
fn the_device_list_carries_the_probe_moment_and_each_device_in_mib() {
    let got = NodeDevices {
        probed_at: Some(1_766_271_243u64),
        ram_mib: 65_536,
        cpu_threads: 16,
        devices: vec![
            DeviceInfo {
                id: "ROCm0".to_string(),
                name: "AMD Radeon AI PRO R9700".to_string(),
                backend: "ROCm".to_string(),
                total_mib: 32624u64,
                free_mib: 32420u64,
            },
            DeviceInfo {
                id: "CUDA0".to_string(),
                name: "NVIDIA GeForce RTX 4070 SUPER".to_string(),
                backend: "CUDA".to_string(),
                total_mib: 12281u64,
                free_mib: 10844u64,
            },
        ],
    };
    assert_eq!(got.probed_at, Some(1_766_271_243));
    assert_eq!(got.devices[0].id, "ROCm0");
    assert_eq!(got.devices[0].backend, "ROCm");
    assert_eq!(got.devices[1].total_mib, 12281);
    assert_eq!(got.devices[1].free_mib, 10844);
    assert_eq!(got.ram_mib, 65_536, "the host's RAM in MiB");
    assert_eq!(got.cpu_threads, 16, "the host's logical CPUs");
}

/// The inventory is the host's, not the probe's (R1): a node whose probe
/// answered nothing, was killed, or printed only the CPU line, still
/// answers its RAM and its threads. The two travel on the same reply
/// because they are one read of what the node holds, never because the
/// engine reported them.
#[test]
fn the_inventory_is_answered_with_no_probe_and_no_device() {
    let node = NodeDevices {
        probed_at: None,
        devices: vec![],
        ram_mib: 65_536,
        cpu_threads: 16,
    };
    assert_eq!(node.probed_at, None, "no probe: no time");
    assert_eq!(node.devices, Vec::<DeviceInfo>::new(), "no device");
    assert_eq!(
        (node.ram_mib, node.cpu_threads),
        (65_536, 16),
        "the host's inventory is answered whatever the probe did"
    );
}

/// `devices()` is a verb of the manager as its siblings are: the same
/// `Result<_, ClientError>` shape, and a verb of the trait object, so every
/// transport has it, with the default body that says the manager speaks it
/// and a `None` principal picks the plain method.
#[test]
fn devices_is_a_verb_of_the_manager() {
    // The verb, called on the trait object, with the shape the design
    // pins. A method of `dyn ManagerClient` cannot be named as a function
    // (its `&self` outlives no lifetime a `fn` item can carry), so the
    // call is the pin.
    let ask: fn(&dyn ManagerClient) -> Result<NodeDevices, ClientError> = |c| c.devices();
    let _ = ask;
}

/// `model_info(profile)` is a verb of the manager as its siblings are: the
/// same `Result<_, ClientError>` shape, and a verb of the trait object, so
/// every transport has it. Its reply is the three fields of the design
/// (L1, ARCHITECTURE.md (1)): the resolved `model`, `info` the four counts,
/// `reason` the keyed why. The names are the contract for every transport
/// and for the bff's JSON `model`, `info` (`blockCount`, `moe`,
/// `expertCount`, `expertUsed`) and `reason` (`key`, `args`).
#[test]
fn model_info_is_a_verb_of_the_manager() {
    let ask: fn(&dyn ManagerClient, &str) -> Result<ModelInfoReply, ClientError> =
        |c, profile| c.model_info(profile);
    let _ = ask;
    let facts = ModelInfoReply {
        model: Some("/var/lib/llama.cpp/models/m.gguf".into()),
        info: Some(ModelFacts {
            mtp_heads: 0,
            architecture: None,
            architecture_known: None,
            block_count: 64,
            moe: true,
            expert_count: 128,
            expert_used: 8,
            tensors: Vec::new(),
            tensors_truncated: false,
        }),
        reason: None,
    };
    assert_eq!(
        (
            facts.info.as_ref().map(|f| f.block_count),
            facts.info.as_ref().map(|f| f.expert_count),
            facts.info.as_ref().map(|f| f.expert_used)
        ),
        (Some(64), Some(128), Some(8)),
        "the counts are u64: a header declaring more than a u32 counts is answered"
    );
    // No facts: `model` and `reason`, never an empty `info` (the page
    // shows the reason's text, so it needs the key and its values).
    let none = ModelInfoReply {
        model: Some("/var/lib/llama.cpp/models/m.gguf".into()),
        info: None,
        reason: Some(Reason {
            key: "model-info-unreadable".into(),
            args: vec!["/var/lib/llama.cpp/models/m.gguf".into()],
        }),
    };
    assert_eq!(none.info, None);
    assert_eq!(
        none.reason.as_ref().map(|r| r.key.as_str()),
        Some("model-info-unreadable")
    );
    assert_eq!(
        ModelInfoReply {
            model: None,
            info: None,
            reason: Some(Reason {
                key: "model-profile-no-model".into(),
                args: vec!["p".into()],
            }),
        }
        .model,
        None,
        "a profile naming no `model` answers no path"
    );
}

/// A transport that speaks no `ModelInfo` (a manager of an older protocol)
/// says so, and answers no facts: a page that read a default body must not
/// show a model with 0 blocks.
#[test]
fn a_client_of_the_default_body_answers_no_model_info() {
    match Bare.model_info("Qwen3.8-27B") {
        Err(ClientError::Other(detail)) => {
            assert!(!detail.is_empty(), "the detail says why: {detail:?}")
        }
        other => panic!("the trait's default body: {other:?}"),
    }
}

/// `node_info()` is a verb of the manager as its siblings are: the same
/// `Result<_, ClientError>` shape, and a verb of the trait object, so every
/// transport has it (AN3, `ARCHITECTURE.md` "About and node info"). Its
/// reply is the document of the design: `os` with `name`, `version` and
/// `kernel`, `vulkan` one of the three words, `gpus` rows of `pci`, `vendor`,
/// `name`, `driver`, `version` and the `vulkan` pair (`driver`, `info`).
/// Every text is optional: a fact the host did not answer is `None`, and
/// these are the names the bff's `/api/node` JSON answers.
#[test]
fn node_info_is_a_verb_of_the_manager() {
    let ask: fn(&dyn ManagerClient) -> Result<NodeInfoReply, ClientError> = |c| c.node_info();
    let _ = ask;
    let info = NodeInfoReply {
        os: OsInfo {
            name: Some("Ubuntu".into()),
            version: Some("26.04".into()),
            kernel: Some("6.14.0-24-generic".into()),
        },
        vulkan: Status::Ok,
        gpus: vec![NodeGpu {
            pci: Some("0000:03:00.0".into()),
            vendor: Some("1002".into()),
            name: Some("AMD Radeon AI PRO R9700".into()),
            driver: Some("amdgpu".into()),
            version: Some("2.5.0".into()),
            vulkan: Some(crate::vulkan::Driver {
                driver: Some("RADV".into()),
                info: Some("Mesa 25.2.0".into()),
            }),
        }],
    };
    assert_eq!(info.os.name.as_deref(), Some("Ubuntu"));
    assert_eq!(info.os.version.as_deref(), Some("26.04"));
    assert_eq!(info.os.kernel.as_deref(), Some("6.14.0-24-generic"));
    assert_eq!(info.gpus.len(), 1, "one GPU, one row");
    let row = &info.gpus[0];
    assert_eq!(row.pci.as_deref(), Some("0000:03:00.0"));
    assert_eq!(
        row.vendor.as_deref(),
        Some("1002"),
        "4 lower-case hex digits"
    );
    assert_eq!(row.driver.as_deref(), Some("amdgpu"));
    assert_eq!(row.version.as_deref(), Some("2.5.0"));
    assert_eq!(
        row.vulkan.as_ref().and_then(|v| v.driver.as_deref()),
        Some("RADV")
    );
    assert_eq!(
        row.vulkan.as_ref().and_then(|v| v.info.as_deref()),
        Some("Mesa 25.2.0")
    );
    // A node that answered nothing is a reply of `None`s, never an error:
    // the page shows a hole, and the three Vulkan words are all answers.
    for status in [Status::Ok, Status::None, Status::Failed] {
        let empty = NodeInfoReply {
            os: OsInfo {
                name: None,
                version: None,
                kernel: None,
            },
            vulkan: status,
            gpus: Vec::new(),
        };
        assert_eq!(empty.os.name, None);
        assert!(empty.gpus.is_empty(), "{status:?}: no row");
    }
}

/// A transport that speaks no `NodeInfo` (a manager of an older protocol)
/// says so and answers no node: a page that read a default body must not
/// show a node with no OS and no GPU, which is the shape of a node with
/// neither.
#[test]
fn a_client_of_the_default_body_answers_no_node_info() {
    match Bare.node_info() {
        Err(ClientError::Other(detail)) => {
            assert!(!detail.is_empty(), "the detail says why: {detail:?}")
        }
        other => panic!("the trait's default body: {other:?}"),
    }
}

/// No system bus at all (its socket missing) is Unavailable, never a
/// panic or a hang. The only test that touches `DBUS_SYSTEM_BUS_ADDRESS`,
/// pointed at a socket that does not exist, so nothing real is reached.
#[cfg(target_os = "linux")]
#[test]
fn no_system_bus_is_unavailable() {
    let dir = tempfile::tempdir().expect("tempdir");
    let socket = dir.path().join("no-bus-here");
    std::env::set_var(
        "DBUS_SYSTEM_BUS_ADDRESS",
        format!("unix:path={}", socket.display()),
    );
    let result = std::thread::spawn(dbus::DbusClient::connect_system);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !result.is_finished() {
        assert!(
            std::time::Instant::now() < deadline,
            "connect_system did not return within 10 s"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    match result.join().expect("connect_system panicked") {
        Err(ClientError::Unavailable) => {}
        Err(other) => panic!("not Unavailable: {other:?}"),
        Ok(_) => panic!("connected to a bus that does not exist"),
    }
}

// ── BL5s: the listen rows carry the choice (ARCHITECTURE.md "(3) How the setting
// is stored and written": `NodeSettings()` rows gain `bind`, `port`, `legacy`,
// `revision` and `urls`). The JSON is the bff's `GET /api/settings` document.

fn bl5s_listen_row() -> NodeSettingRow {
    NodeSettingRow {
        name: "web.listen".into(),
        value: None,
        effective: Some("127.0.0.1:23611".into()),
        reason: None,
        bind: Some("localhost".into()),
        port: Some(23611),
        legacy: None,
        revision: Some("rev-1".into()),
        urls: vec!["http://127.0.0.1:23611/".into()],
    }
}

fn bl5s_reply(row: NodeSettingRow) -> NodeSettingsReply {
    NodeSettingsReply {
        settings: vec![row],
        gateway: GatewayUnit {
            open: "no".into(),
            installed: false,
            enabled: false,
            state: "inactive".into(),
        },
        gateway_source: "manager".into(),
        gateway_row: None,
    }
}

/// bl5s: the JSON of a listen row carries the choice under the names the design
/// gives: `bind`, `port`, `legacy`, `revision` and `urls`, with their values.
#[test]
fn bl5s_the_settings_json_carries_the_listen_choice_fields() {
    let doc = node_settings_json(&bl5s_reply(bl5s_listen_row()));
    let row = &doc["settings"]["web.listen"];
    assert_eq!(row["bind"], "localhost", "bl5s: bind, got {row}");
    assert_eq!(row["port"], 23611, "bl5s: port, got {row}");
    assert!(row["legacy"].is_null(), "bl5s: legacy is null, got {row}");
    assert_eq!(row["revision"], "rev-1", "bl5s: revision, got {row}");
    assert_eq!(
        row["urls"],
        serde_json::json!(["http://127.0.0.1:23611/"]),
        "bl5s: urls, got {row}"
    );
}

/// bl5s: an earlier `Listen` row answers `bind` null and the literal as `legacy`.
#[test]
fn bl5s_an_earlier_listen_row_answers_bind_null_and_its_literal_as_legacy() {
    let row = NodeSettingRow {
        value: Some("127.0.0.1:23601".into()),
        bind: None,
        port: None,
        legacy: Some("127.0.0.1:23601".into()),
        revision: Some("rev-2".into()),
        urls: Vec::new(),
        ..bl5s_listen_row()
    };
    let doc = node_settings_json(&bl5s_reply(row));
    let web = &doc["settings"]["web.listen"];
    assert!(web["bind"].is_null(), "bl5s: bind is null, got {web}");
    assert_eq!(web["legacy"], "127.0.0.1:23601", "bl5s: legacy, got {web}");
}

/// bl5s: the reader takes the same fields back from the JSON (the pipe and the
/// bus carry the reply as JSON), so a reply read from its document is the reply.
#[test]
fn bl5s_the_settings_document_reads_back_to_the_same_reply() {
    let other = |name: &str| NodeSettingRow {
        name: name.into(),
        value: None,
        effective: None,
        reason: None,
        bind: None,
        port: None,
        legacy: None,
        revision: None,
        urls: Vec::new(),
    };
    let mut reply = bl5s_reply(bl5s_listen_row());
    reply.settings.extend([
        other("gateway.listen"),
        other("node.engine-ports"),
        other("node.models-dir"),
    ]);
    let back = node_settings_of(&node_settings_json(&reply));
    assert_eq!(back, Some(reply), "bl5s: the document reads back whole");
}

// ── NK1: `keyless` in the `GatewayConfig` answer ────────────────────

/// A complete answer's JSON with `keyless` set as given (`None`: the field absent).
fn nk1_answer(keyless: Option<serde_json::Value>) -> serde_json::Value {
    let mut v = json!({"revision": "r1", "keys": [], "options": {}, "backends": []});
    if let Some(keyless) = keyless {
        v["keyless"] = keyless;
    }
    v
}

/// NK1: a reply with no `keyless` field reads as `false`: the node is not keyless.
#[test]
fn nk1_an_absent_keyless_field_reads_as_false() {
    let cfg = gateway_config_of(&nk1_answer(None)).expect("a complete answer is answered");
    assert!(
        !cfg.keyless,
        "NK1: an absent keyless reads as false: {cfg:?}"
    );
}

/// NK1: a `keyless` that is not a bool makes the whole reply no answer.
#[test]
fn nk1_a_non_bool_keyless_field_is_no_answer() {
    assert_eq!(
        gateway_config_of(&nk1_answer(Some(json!("yes")))),
        None,
        "NK1: a keyless that is a string is no answer"
    );
}

/// NK1: `keyless` crosses the JSON the transports carry, both values.
#[test]
fn nk1_keyless_survives_the_json_round_trip() {
    for keyless in [true, false] {
        let cfg = GatewayConfig {
            revision: "r1".into(),
            keys: vec![],
            options: json!({}),
            backends: vec![],
            keyless,
        };
        let back = gateway_config_of(&gateway_config_json(&cfg)).expect("the answer decodes");
        assert_eq!(back.keyless, keyless, "NK1: keyless={keyless} round-trips");
    }
}

/// NK1: a `keyless` that is null (present, not a bool) makes the reply no answer,
/// never an absent field read as `false`.
#[test]
fn nk1_a_null_keyless_field_is_no_answer() {
    assert_eq!(
        gateway_config_of(&nk1_answer(Some(json!(null)))),
        None,
        "NK1: a keyless that is null is no answer"
    );
}

// ── NK2: `open` in the `NodeSettings` answer ────────────────────────

/// A `NodeSettings` reply with the four rows, each empty, and the gateway's
/// `open` as given (the reader needs every row the design names).
fn nk2_reply(open: &str) -> NodeSettingsReply {
    NodeSettingsReply {
        settings: NODE_SETTING_NAMES
            .iter()
            .map(|name| NodeSettingRow {
                name: (*name).into(),
                value: None,
                effective: None,
                reason: None,
                bind: None,
                port: None,
                legacy: None,
                revision: None,
                urls: Vec::new(),
            })
            .collect(),
        gateway: GatewayUnit {
            installed: true,
            enabled: true,
            state: "running".into(),
            open: open.into(),
        },
        gateway_source: "manager".into(),
        gateway_row: None,
    }
}

/// NK2: each of the three words crosses the settings JSON and reads back as it
/// was (over the pipe and D-Bus both: the JSON is the one the transports carry).
#[test]
fn nk2_the_open_word_reads_back_for_each_value() {
    for open in ["no", "loopback", "network"] {
        let reply = nk2_reply(open);
        assert_eq!(
            node_settings_of(&node_settings_json(&reply)),
            Some(reply),
            "NK2: open={open} reads back"
        );
    }
}

/// NK2: an `open` that is absent, or a word that is none of the three, makes the
/// whole reply no answer (assumed: the bff fails closed on a word it does not know).
#[test]
fn nk2_an_absent_or_unknown_open_is_no_answer() {
    let mut absent = node_settings_json(&nk2_reply("no"));
    absent["gateway"]
        .as_object_mut()
        .expect("the gateway object")
        .remove("open");
    assert_eq!(node_settings_of(&absent), None, "NK2: no open field");
    let mut unknown = node_settings_json(&nk2_reply("no"));
    unknown["gateway"]["open"] = json!("maybe");
    assert_eq!(
        node_settings_of(&unknown),
        None,
        "NK2: an open that is no word"
    );
}

// ── GQ2c: the `gateway` row of NodeSettings ──────────────────────────────

/// The figures a reply carries: a line on two, a refused line on the third.
fn gq2c_figures() -> crate::node_settings::GatewayFigures {
    use crate::node_settings::{Figure, GatewayFigures};
    GatewayFigures {
        in_flight: Figure {
            value: Some("16".into()),
            effective: 16,
        },
        queue_length: Figure {
            value: None,
            effective: 256,
        },
        queue_wait: Figure {
            value: Some("0".into()),
            effective: 30,
        },
        body_size: Figure {
            value: Some("64".into()),
            effective: 64,
        },
        affinity_ttl: Figure {
            value: None,
            effective: 3600,
        },
        // GQ7b: the four keepalive members with lines no default produces.
        // The switch's `value` the line's boolean (the row's member is
        // {value: bool | null, effective: bool}), the figures their text.
        keepalive: crate::node_settings::FlagFigure {
            value: Some(false),
            effective: false,
        },
        keepalive_idle: Figure {
            value: Some("37".into()),
            effective: 37,
        },
        keepalive_interval: Figure {
            value: Some("7".into()),
            effective: 7,
        },
        keepalive_count: Figure {
            value: Some("5".into()),
            effective: 5,
        },
        switch: crate::gateway_cfg::SWITCH_KEYS.map(|key| Figure {
            value: None,
            effective: key.default,
        }),
        revision: "abc123".into(),
        reason: Some(Reason {
            key: "gateway-queue-wait-invalid".into(),
            args: vec!["0".into()],
        }),
    }
}

/// GQ2c: the row is written under `settings.gateway` in the design's shape:
/// each figure `{value, effective}` (a null value when the line is absent),
/// the `revision` and the keyed `reason`; the address is not repeated in it.
#[test]
fn gq2c_the_row_is_written_as_the_design_shape() {
    let mut reply = nk2_reply("no");
    reply.gateway_row = Some(gq2c_figures());
    let doc = node_settings_json(&reply);
    assert_eq!(
        doc["settings"]["gateway"],
        json!({
            "inFlight": {"value": "16", "effective": 16},
            "queueLength": {"value": null, "effective": 256},
            "queueWait": {"value": "0", "effective": 30},
            "bodySize": {"value": "64", "effective": 64},
            "affinityTtl": {"value": null, "effective": 3600},
            "keepalive": {"value": false, "effective": false},
            "keepaliveIdle": {"value": "37", "effective": 37},
            "keepaliveInterval": {"value": "7", "effective": 7},
            "keepaliveCount": {"value": "5", "effective": 5},
            "switchStay": {"value": null, "effective": 120},
            "switchIdle": {"value": null, "effective": 0},
            "switchCooling": {"value": null, "effective": 600},
            "switchStop": {"value": null, "effective": 340},
            "switchStart": {"value": null, "effective": 670},
            "switchWait": {"value": null, "effective": 900},
            "switchHeld": {"value": null, "effective": 16},
            "switchClose": {"value": null, "effective": 5},
            "switchRetryAfter": {"value": null, "effective": 30},
            "revision": "abc123",
            "reason": {"key": "gateway-queue-wait-invalid", "args": ["0"]},
        }),
        "GQ2c: the gateway row"
    );
}

/// GQ2c: while not installed there is no row (the key is absent), and the
/// four older rows stay as they were.
#[test]
fn gq2c_no_row_while_not_installed() {
    let doc = node_settings_json(&nk2_reply("no"));
    assert!(
        doc["settings"].get("gateway").is_none(),
        "GQ2c: no gateway row: {doc}"
    );
    assert!(doc["settings"].get("gateway.listen").is_some());
}

/// GQ2c: the row reads back as written, with and without a reason.
#[test]
fn gq2c_the_row_reads_back() {
    let mut reply = nk2_reply("loopback");
    reply.gateway_row = Some(gq2c_figures());
    assert_eq!(node_settings_of(&node_settings_json(&reply)), Some(reply));
    let mut clean = nk2_reply("loopback");
    let mut figures = gq2c_figures();
    figures.reason = None;
    figures.queue_wait = crate::node_settings::Figure {
        value: Some("45".into()),
        effective: 45,
    };
    clean.gateway_row = Some(figures);
    assert_eq!(node_settings_of(&node_settings_json(&clean)), Some(clean));
}

/// GQ2c: a document from an older manager, with no `gateway` row, decodes as
/// no row, never as no answer.
#[test]
fn gq2c_an_older_reply_without_the_row_decodes_as_none() {
    let doc = node_settings_json(&nk2_reply("no"));
    let back = node_settings_of(&doc).expect("GQ2c: the older shape still decodes");
    assert_eq!(back.gateway_row, None);
}

/// GQ2c: a row of another shape (a figure with no effective number) makes the
/// reply no answer, as a field of another shape does for the other rows.
#[test]
fn gq2c_a_malformed_row_is_no_answer() {
    let mut reply = nk2_reply("no");
    reply.gateway_row = Some(gq2c_figures());
    let mut doc = node_settings_json(&reply);
    doc["settings"]["gateway"]["inFlight"]["effective"] = json!("sixteen");
    assert_eq!(node_settings_of(&doc), None, "GQ2c: a bad figure");
    let mut doc = node_settings_json(&reply);
    doc["settings"]["gateway"]
        .as_object_mut()
        .expect("object")
        .remove("revision");
    assert_eq!(node_settings_of(&doc), None, "GQ2c: no revision");
}

/// GQ2c review: each other rejection branch of the row's decoder makes the
/// reply no answer (day-one guards: the decoder already refuses them).
#[test]
fn gq2c_the_decoder_refuses_the_other_malformed_rows() {
    let mut reply = nk2_reply("no");
    reply.gateway_row = Some(gq2c_figures());
    let base = node_settings_json(&reply);
    assert!(node_settings_of(&base).is_some(), "the base decodes");
    type Edit = Box<dyn Fn(&mut serde_json::Value)>;
    let cases: [(&str, Edit); 8] = [
        (
            "a figure with no value member",
            Box::new(|d| {
                d["settings"]["gateway"]["inFlight"]
                    .as_object_mut()
                    .expect("object")
                    .remove("value");
            }),
        ),
        (
            "a reason with no key",
            Box::new(|d| d["settings"]["gateway"]["reason"] = json!({"args": []})),
        ),
        (
            "a reason with an arg that is no text",
            Box::new(|d| {
                d["settings"]["gateway"]["reason"] =
                    json!({"key": "gateway-queue-wait-invalid", "args": [0]})
            }),
        ),
        (
            "a numeric figure value",
            Box::new(|d| d["settings"]["gateway"]["inFlight"]["value"] = json!(16)),
        ),
        (
            "an effective past u32::MAX",
            Box::new(|d| {
                d["settings"]["gateway"]["bodySize"]["effective"] = json!(4_294_967_296_u64)
            }),
        ),
        (
            "a reason that is a string",
            Box::new(|d| d["settings"]["gateway"]["reason"] = json!("gateway-queue-wait-invalid")),
        ),
        (
            "a reason with args that are no list",
            Box::new(|d| {
                d["settings"]["gateway"]["reason"] =
                    json!({"key": "gateway-queue-wait-invalid", "args": "0"})
            }),
        ),
        (
            "no reason member",
            Box::new(|d| {
                d["settings"]["gateway"]
                    .as_object_mut()
                    .expect("object")
                    .remove("reason");
            }),
        ),
    ];
    for (what, edit) in cases {
        let mut doc = base.clone();
        edit(&mut doc);
        assert_eq!(node_settings_of(&doc), None, "GQ2c: {what}");
    }
}

// ── GQ7b: the four keepalive members of the `gateway` row ────────────────

/// GQ7b: the row is written with the four keepalive members after
/// `affinityTtl`, each `{value, effective}`: the switch's `value` and
/// `effective` JSON booleans (its member is `{value: bool | null,
/// effective: bool}`, the line's boolean, null when the section holds no
/// line), the three figures the line's text as written (a string, null when
/// the section holds no line) beside the figure in use.
#[test]
fn gq7b_the_row_is_written_with_the_four_keepalive_members() {
    let mut reply = nk2_reply("no");
    reply.gateway_row = Some(gq2c_figures());
    let doc = node_settings_json(&reply);
    let row = &doc["settings"]["gateway"];
    assert_eq!(
        row["keepalive"],
        json!({"value": false, "effective": false}),
        "GQ7b: the switch's row: {row}"
    );
    assert_eq!(
        row["keepaliveIdle"],
        json!({"value": "37", "effective": 37}),
        "GQ7b: the idle time's row: {row}"
    );
    assert_eq!(
        row["keepaliveInterval"],
        json!({"value": "7", "effective": 7}),
        "GQ7b: the interval's row: {row}"
    );
    assert_eq!(
        row["keepaliveCount"],
        json!({"value": "5", "effective": 5}),
        "GQ7b: the count's row: {row}"
    );
}

/// GQ7b: the row reads back as written, the four keepalive members with the
/// switch's boolean and the lines' text and the figures in use: a boolean
/// `value` is well formed and decodes as written (`Some(false)` here).
#[test]
fn gq7b_the_four_members_read_back() {
    let mut reply = nk2_reply("loopback");
    reply.gateway_row = Some(gq2c_figures());
    assert_eq!(node_settings_of(&node_settings_json(&reply)), Some(reply));
}

/// GQ7b: a reply from an older manager, a `gateway` row without the four
/// members, decodes with the gateway's defaults, never as no row, as
/// `affinityTtl` does. The defaults are pai_core's constants, which the
/// test reads from them rather than from copies. (A day-one green guard:
/// the decoder answers the defaults today, by the GQ7a stub.)
#[test]
fn gq7b_an_older_row_without_the_four_members_reads_the_defaults() {
    let mut reply = nk2_reply("loopback");
    reply.gateway_row = Some(gq2c_figures());
    let mut doc = node_settings_json(&reply);
    let row = doc["settings"]["gateway"]
        .as_object_mut()
        .expect("the gateway row");
    for member in [
        "keepalive",
        "keepaliveIdle",
        "keepaliveInterval",
        "keepaliveCount",
    ] {
        row.remove(member);
    }
    let back = node_settings_of(&doc).expect("GQ7b: the older row still decodes");
    let figures = back.gateway_row.expect("GQ7b: the row, never none");
    assert_eq!(
        figures.keepalive,
        crate::node_settings::FlagFigure {
            value: None,
            effective: crate::gateway_cfg::DEFAULT_KEEPALIVE,
        },
        "GQ7b: the switch's default"
    );
    assert_eq!(
        figures.keepalive_idle,
        crate::node_settings::Figure {
            value: None,
            effective: crate::gateway_cfg::DEFAULT_KEEPALIVE_IDLE,
        },
        "GQ7b: the idle time's default"
    );
    assert_eq!(
        figures.keepalive_interval,
        crate::node_settings::Figure {
            value: None,
            effective: crate::gateway_cfg::DEFAULT_KEEPALIVE_INTERVAL,
        },
        "GQ7b: the interval's default"
    );
    assert_eq!(
        figures.keepalive_count,
        crate::node_settings::Figure {
            value: None,
            effective: crate::gateway_cfg::DEFAULT_KEEPALIVE_COUNT,
        },
        "GQ7b: the count's default"
    );
    assert_eq!(
        figures.in_flight.value.as_deref(),
        Some("16"),
        "GQ7b: the other members decode as the row holds them"
    );
}

/// GQ7b: a member present but of another shape fails the whole row, as the
/// other members' shapes do: the switch's `effective` no boolean, the
/// switch's `value` a string (its member takes a boolean or null, never the
/// line's text) or a number, a figure's `value` a number, a figure with no
/// `effective`, a figure's `effective` a float.
#[test]
fn gq7b_a_present_but_malformed_member_fails_the_row() {
    let mut reply = nk2_reply("loopback");
    reply.gateway_row = Some(gq2c_figures());
    type Edit = Box<dyn Fn(&mut serde_json::Value)>;
    let cases: [(&str, Edit); 6] = [
        (
            "the switch's effective no boolean",
            Box::new(|d| d["settings"]["gateway"]["keepalive"]["effective"] = json!("yes")),
        ),
        (
            "the switch's value a string",
            Box::new(|d| d["settings"]["gateway"]["keepalive"]["value"] = json!("false")),
        ),
        (
            "the switch's value a number",
            Box::new(|d| d["settings"]["gateway"]["keepalive"]["value"] = json!(5)),
        ),
        (
            "the idle time's value a number",
            Box::new(|d| d["settings"]["gateway"]["keepaliveIdle"]["value"] = json!(37)),
        ),
        (
            "the interval with no effective",
            Box::new(|d| d["settings"]["gateway"]["keepaliveInterval"] = json!({"value": "7"})),
        ),
        (
            "the count's effective a float",
            Box::new(|d| d["settings"]["gateway"]["keepaliveCount"]["effective"] = json!(2.5)),
        ),
    ];
    for (what, edit) in cases {
        let mut doc = node_settings_json(&reply);
        // The row holds the four members, well formed, as the writer writes
        // them (today it does not yet: the test seeds them, the edits then
        // break one). The switch's `value` the line's boolean.
        let row = doc["settings"]["gateway"]
            .as_object_mut()
            .expect("the gateway row");
        row.insert(
            "keepalive".into(),
            json!({"value": false, "effective": false}),
        );
        row.insert(
            "keepaliveIdle".into(),
            json!({"value": "37", "effective": 37}),
        );
        row.insert(
            "keepaliveInterval".into(),
            json!({"value": "7", "effective": 7}),
        );
        row.insert(
            "keepaliveCount".into(),
            json!({"value": "5", "effective": 5}),
        );
        edit(&mut doc);
        assert_eq!(node_settings_of(&doc), None, "GQ7b: {what}");
    }
}

// ── STEP 31 R4: the default name's first free candidate ─────────────────

/// A transport that holds the Shadow names `taken` (letter case ignored) and
/// refuses any other name with `other` when it is set; it records every name
/// asked, in order.
struct ShadowNames {
    taken: Vec<String>,
    other: Option<&'static str>,
    asked: std::cell::RefCell<Vec<String>>,
}

impl ShadowNames {
    fn new(taken: &[&str], other: Option<&'static str>) -> Self {
        Self {
            taken: taken.iter().map(|t| t.to_string()).collect(),
            other,
            asked: std::cell::RefCell::new(Vec::new()),
        }
    }
}

impl ManagerClient for ShadowNames {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Ok(())
    }
    fn read_file(&self, _name: &str) -> Result<Option<ManagerFile>, ClientError> {
        Ok(None)
    }
    fn write_file(&self, _name: &str, _contents: &str, _keep: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn add_instance_profile_shadow(
        &self,
        _profile: &str,
        _original: &str,
        name: &str,
        _from_profile: &str,
        _from_entry: &str,
    ) -> Result<(String, Affected), ClientError> {
        self.asked.borrow_mut().push(name.to_string());
        if self.taken.iter().any(|t| t.eq_ignore_ascii_case(name)) {
            return Err(ClientError::Invalid(refusal("profile-name-taken", &[name])));
        }
        if let Some(key) = self.other {
            return Err(ClientError::Invalid(refusal(key, &[name])));
        }
        Ok(("5a1b2c3d".into(), Affected::default()))
    }
}

/// R4: a taken base name moves to `<base>_cp01`, and that free name is the Shadow.
#[test]
fn s31_r4_a_taken_base_takes_the_first_free_candidate() {
    let fake = ShadowNames::new(&["Qwen"], None);
    let (name, id, _) = add_shadow_first_free(&fake, "gpu", "b2c3d4e5", "Qwen", "", "")
        .expect("the second candidate is free");
    assert_eq!(name, "Qwen_cp01");
    assert_eq!(id, "5a1b2c3d");
    assert_eq!(*fake.asked.borrow(), ["Qwen", "Qwen_cp01"]);
}

/// R4: a refusal other than `profile-name-taken` stops at once, with that refusal.
#[test]
fn s31_r4_a_refusal_other_than_taken_stops_the_candidates() {
    let fake = ShadowNames::new(&[], Some("invalid-model-profile-id"));
    let err = add_shadow_first_free(&fake, "gpu", "b2c3d4e5", "Qwen", "", "")
        .expect_err("the refusal is the answer");
    assert!(
        matches!(&err, ClientError::Invalid(r) if r.key == "invalid-model-profile-id"),
        "{err:?}"
    );
    assert_eq!(
        *fake.asked.borrow(),
        ["Qwen"],
        "no further candidate is asked"
    );
}

/// R4: when every candidate is taken (`Qwen` and `Qwen_cp01` to `Qwen_cp99`),
/// the answer is `profile-name-taken` after exactly 100 asks.
#[test]
fn s31_r4_every_candidate_taken_answers_profile_name_taken() {
    let mut held: Vec<String> = vec!["Qwen".into()];
    held.extend((1..=99).map(|n| format!("Qwen_cp{n:02}")));
    let refs: Vec<&str> = held.iter().map(String::as_str).collect();
    let fake = ShadowNames::new(&refs, None);
    let err = add_shadow_first_free(&fake, "gpu", "b2c3d4e5", "Qwen", "", "")
        .expect_err("no candidate is free");
    assert!(
        matches!(&err, ClientError::Invalid(r) if r.key == "profile-name-taken"),
        "{err:?}"
    );
    assert_eq!(
        fake.asked.borrow().len(),
        100,
        "the base and _cp01 to _cp99"
    );
}

/// PLE1 (b): the wire word `ple` is the role `Ple`, both ways.
#[test]
fn ple1_role_word_ple_round_trips_through_the_wire_word() {
    assert_eq!(
        role_of_word("ple"),
        Some(crate::linked_files::Role::Ple),
        "the word ple names the ple role"
    );
    assert_eq!(
        role_word(crate::linked_files::Role::Ple),
        "ple",
        "the ple role's word is ple"
    );
}

/// SG1 review: `Reason::text` fills the `{0}` of `model-info-no-native` with the profile id
/// (a key with no arm renders its raw text, placeholder and all).
#[test]
fn sg1_the_no_native_reason_text_names_the_profile() {
    let text = Reason {
        key: "model-info-no-native".into(),
        args: vec!["5e1a6831".into()],
    }
    .text();
    assert!(text.contains("5e1a6831"), "the id is in the text: {text}");
    assert!(!text.contains("{0}"), "no unfilled placeholder: {text}");
}

/// The pool's id and the section's spelling may differ in case: the owner is
/// the pool's spelling, the row's `profile` the section's.
#[test]
fn pool_shadows_an_id_differing_in_case_keeps_the_pool_owner_and_the_section_profile() {
    let revision = "[Gpu]\nServerProfile = default\n\
                    [Gpu/c1]\nsame-as = Qwen3-27B\n";
    let pool = vec![InstanceProfileInfo {
        id: "gpu".to_string(),
        server_profile: "default".to_string(),
        entries: vec!["c1".to_string()],
        revision: revision.to_string(),
    }];
    let found = pool_shadows(&pool, "qwen3-27b");
    assert_eq!(found.len(), 1, "the Shadow is found: {found:?}");
    assert_eq!(found[0].owner, "gpu", "the owner is the pool's spelling");
    assert_eq!(
        found[0].profile, "Gpu",
        "the profile is the section's spelling"
    );
    assert_eq!(found[0].id, "c1");
}

// -- GW9a: `tags` per model in the `GatewayConfig` answer --

/// A complete answer whose one model has `tags` set as given (`None`: absent).
fn gw9a_answer(tags: Option<serde_json::Value>) -> serde_json::Value {
    let mut model = json!({"name": "qwen", "profile": "20000001"});
    if let Some(tags) = tags {
        model["tags"] = tags;
    }
    json!({"revision": "r1", "keys": [], "options": {}, "backends": [{
        "name": "llama.cpp-0a1b2c3d", "address": "127.0.0.1:8580", "state": "running",
        "group": null, "startable": false, "models": [model],
    }]})
}

/// GW9a: an older manager's reply has no `tags`: no tags, never no answer.
#[test]
fn gw9a_an_absent_tags_field_reads_as_no_tags() {
    let cfg = gateway_config_of(&gw9a_answer(None)).expect("a complete answer is answered");
    assert_eq!(cfg.backends[0].models[0].tags, Vec::<String>::new());
}

/// GW9a: a `tags` that is not a list of texts makes the reply no answer.
#[test]
fn gw9a_a_tags_field_of_another_type_is_no_answer() {
    for bad in [json!("chat"), json!(["chat", 3]), json!(null)] {
        assert_eq!(
            gateway_config_of(&gw9a_answer(Some(bad.clone()))),
            None,
            "GW9a: tags = {bad} is no configuration"
        );
    }
}

/// GW9a: `tags` is written always, `[]` for none, and reads back in its order.
#[test]
fn gw9a_tags_are_written_always_and_read_back() {
    for tags in [json!(["coding", "chat"]), json!([])] {
        let cfg = gateway_config_of(&gw9a_answer(Some(tags.clone()))).expect("the answer decodes");
        let written = gateway_config_json(&cfg);
        assert_eq!(
            written["backends"][0]["models"][0]["tags"], tags,
            "GW9a: the reply carries the model's tags: {written}"
        );
    }
}

/// A `GatewayConfig` reply of one model, `use` as given (`None` leaves it out).
fn lt2_answer(usage: Option<serde_json::Value>) -> serde_json::Value {
    let mut model = serde_json::json!({"name": "m", "profile": "p", "tags": []});
    if let Some(usage) = usage {
        model["use"] = usage;
    }
    serde_json::json!({
        "revision": "r", "keys": [], "options": {}, "keyless": true,
        "backends": [{"name": "llama.cpp-0f902a3d", "address": "127.0.0.1:1", "state": "stopped",
                      "group": null, "startable": false, "models": [model]}],
    })
}

/// LT2: the model's use crosses the wire both ways.
#[test]
fn lt2_the_use_of_a_model_crosses_the_wire() {
    for usage in ["text", "embedding", "rerank"] {
        let cfg = gateway_config_of(&lt2_answer(Some(usage.into()))).expect("answered");
        let written = gateway_config_json(&cfg);
        assert_eq!(written["backends"][0]["models"][0]["use"], usage);
    }
}

/// LT2: an older manager's model (no `use`) and a word not known still install, and no use
/// is made up for the one that had none.
#[test]
fn lt2_a_model_with_no_use_or_an_unknown_one_is_still_an_answer() {
    let cfg = gateway_config_of(&lt2_answer(None)).expect("an older manager");
    let written = gateway_config_json(&cfg);
    assert!(written["backends"][0]["models"][0]["use"].is_null());
    assert!(gateway_config_of(&lt2_answer(Some("vision".into()))).is_some());
}

// ── SW1: the switching figures in the `gateway` row ──────────────────────

/// Member, default, a figure that is not the default.
const SW1_ROW: [(&str, u32, u32); 9] = [
    ("switchStay", 120, 121),
    ("switchIdle", 0, 7),
    ("switchCooling", 600, 601),
    ("switchStop", 340, 341),
    ("switchStart", 670, 61),
    ("switchWait", 900, 901),
    ("switchHeld", 16, 17),
    ("switchClose", 5, 6),
    ("switchRetryAfter", 30, 31),
];

/// A reply document with a `gateway` row, its `switch*` members replaced by
/// `member(name, default, other)` (none leaves the member out).
fn sw1_doc(member: impl Fn(&str, u32, u32) -> Option<serde_json::Value>) -> serde_json::Value {
    let mut reply = nk2_reply("loopback");
    reply.gateway_row = Some(gq2c_figures());
    let mut doc = node_settings_json(&reply);
    let row = doc["settings"]["gateway"]
        .as_object_mut()
        .expect("the gateway row");
    for (name, default, other) in SW1_ROW {
        row.remove(name);
        if let Some(value) = member(name, default, other) {
            row.insert(name.to_string(), value);
        }
    }
    doc
}

fn sw1_rewritten(doc: &serde_json::Value) -> serde_json::Value {
    node_settings_json(&node_settings_of(doc).expect("the reply decodes"))
}

#[test]
fn sw1_the_row_reads_back_the_switch_members() {
    let doc = sw1_doc(|_, _, other| Some(json!({"value": other.to_string(), "effective": other})));
    let back = sw1_rewritten(&doc);
    for (name, _, other) in SW1_ROW {
        assert_eq!(
            back["settings"]["gateway"][name],
            json!({"value": other.to_string(), "effective": other}),
            "{name}"
        );
    }
}

#[test]
fn sw1_a_row_without_the_switch_members_reads_the_defaults() {
    let back = sw1_rewritten(&sw1_doc(|_, _, _| None));
    for (name, default, _) in SW1_ROW {
        assert_eq!(
            back["settings"]["gateway"][name],
            json!({"value": null, "effective": default}),
            "{name}"
        );
    }
}

#[test]
fn sw1_a_malformed_switch_member_fails_the_row() {
    for (bad_name, ..) in SW1_ROW {
        let doc = sw1_doc(|name, default, _| {
            (name == bad_name).then(|| json!({"value": default, "effective": default}))
        });
        assert_eq!(
            node_settings_of(&doc),
            None,
            "{bad_name}: a number as value"
        );
    }
}

// ── ST2: the `web.session-idle` row, optional when read ──

fn st2_reply(names: &[&str]) -> NodeSettingsReply {
    let mut reply = nk2_reply("no");
    reply.settings = names
        .iter()
        .map(|name| NodeSettingRow {
            name: (*name).into(),
            value: Some("45".into()),
            effective: Some("45".into()),
            reason: None,
            bind: None,
            port: None,
            legacy: None,
            revision: None,
            urls: Vec::new(),
        })
        .collect();
    reply
}

const ST2_OLD_NAMES: [&str; 4] = [
    "web.listen",
    "gateway.listen",
    "node.engine-ports",
    "node.models-dir",
];

#[test]
fn st2_the_session_idle_row_reads_back_from_the_document() {
    let mut names = ST2_OLD_NAMES.to_vec();
    names.push("web.session-idle");
    let reply = st2_reply(&names);
    assert_eq!(node_settings_of(&node_settings_json(&reply)), Some(reply));
}

#[test]
fn st2_a_reply_without_the_session_idle_row_still_reads() {
    let reply = st2_reply(&ST2_OLD_NAMES);
    assert_eq!(node_settings_of(&node_settings_json(&reply)), Some(reply));
}

/// SH7: a row's `engineVersion` and a model's `settings` cross the wire, are
/// left out when unknown, and any other value than a text is no answer.
#[test]
fn sh7_the_gateway_config_carries_the_engine_version_and_the_settings() {
    let model = GatewayModel {
        name: "alpha".into(),
        profile: "p1".into(),
        settings: Some("1111aaaa".into()),
        ..Default::default()
    };
    let config = GatewayConfig {
        revision: "r".into(),
        keys: vec![],
        options: serde_json::json!({}),
        keyless: true,
        backends: vec![GatewayBackend {
            name: "llama.cpp-00000001".into(),
            address: "127.0.0.1:8580".into(),
            state: "running".into(),
            group: None,
            startable: false,
            models: vec![model],
            engine_version: Some("0.5.1".into()),
        }],
    };
    let wire = gateway_config_json(&config);
    assert_eq!(wire["backends"][0]["engineVersion"], "0.5.1", "{wire}");
    assert_eq!(wire["backends"][0]["models"][0]["settings"], "1111aaaa");
    assert_eq!(gateway_config_of(&wire), Some(config.clone()));

    let mut bare = config;
    bare.backends[0].engine_version = None;
    bare.backends[0].models[0].settings = None;
    let wire = gateway_config_json(&bare);
    assert!(wire["backends"][0].get("engineVersion").is_none(), "{wire}");
    assert!(wire["backends"][0]["models"][0].get("settings").is_none());
    assert_eq!(gateway_config_of(&wire), Some(bare));

    for (path, value) in [
        ("/backends/0", "engineVersion"),
        ("/backends/0/models/0", "settings"),
    ] {
        let mut nonsense = wire.clone();
        nonsense.pointer_mut(path).unwrap()[value] = serde_json::json!(7);
        assert_eq!(gateway_config_of(&nonsense), None, "{value}");
    }
}
