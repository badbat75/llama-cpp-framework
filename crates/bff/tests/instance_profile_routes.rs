//! The instance profile routes (IP4c), through `pai_bff::router_with_session`
//! with a fake manager client and a fake authenticator, never the real bus,
//! pipe, PAM or LogonUser: `GET`/`POST /api/profiles/instance`,
//! `GET`/`DELETE /api/profiles/instance/{p}`, `PUT .../{p}/server`,
//! `POST .../{p}/models` and `GET`/`PUT`/`DELETE .../{p}/models/{m}`. Every
//! request runs under a deadline, so a bff that waits on the manager fails
//! instead of hanging.
//!
//! The contract (`ARCHITECTURE.md` IP4, copied by `fe/briefs/api-contract.md`):
//! - The session, as everywhere: 401 `session-required` with no session and no
//!   connect at all; 403 `session-not-administrator` and the session ended when
//!   the manager refuses the signed-in user; 503 `client-unavailable` before the
//!   manager's call was handed over, 504 `client-timeout` after, the session
//!   kept.
//! - The wire keys are brief 26's, the bff mapping the manager's:
//!   `instance-profile-bad-id` is 422 `invalid-instance-profile-id` with `field`
//!   `id`, `InstanceProfileExists` 409 `instance-profile-name-taken` with
//!   `field` `id`, `NoInstanceProfile` 404 `no-instance-profile-named` naming
//!   the profile, `NoServerProfile` 422 `no-server-profile-named` with `field`
//!   `server`, `InstanceProfileInUse` 409 `instance-profile-in-use [instance]`.
//!   Every other keyed refusal keeps the manager's key and args: 422 for a value
//!   rule, 409 for a conflict, and `no-instance-profile-model` is the entry's 404.
//! - Every write that re-renders answers exactly `{"running": [ids],
//!   "notConverged": [{instance, key, args}]}`, read off the manager's
//!   `Affected`. The profile create answers 201 `{"id"}`, its delete 204.
//! - Only the entry's save carries a revision: a SHA-256 hex of the profile's
//!   own sections (`[<p>]` and its `[<p>/*]`), so an edit of another profile
//!   leaves it alone. The bff reads the pool, compares the hash (a stale one is
//!   409 `stale-revision`, with no write asked), hands the manager the pool text
//!   it read (the manager's own compare answers the same 409), and the save
//!   answers the NEW hash, so a second save needs no re-read. A body with no
//!   revision is 422 `model-profiles-malformed`; bytes nothing can be made of
//!   are 400; neither reaches the manager.
//! - `GET /api/profiles/instance` answers `{"rows": [{id, server, models,
//!   usedBy}]}` in pool order, `usedBy` computed by the bff from the instance
//!   rows' `instanceProfile`. The page's `{id, server, models: [{id, keys}],
//!   usedBy, revision}` and the entry's `{profile, server, model, values,
//!   revision}` come from the pool text `GetInstanceProfile` answers, read with
//!   `pai-core`'s INI reader: no file read, no new verb.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::checks::Refusal;
use pai_core::client::ProfileName;

/// The principal each `profile_names` call was made for (V1a).
type NamesAs = Arc<Mutex<Vec<Option<String>>>>;
use pai_core::client::{
    Affected, ClientError, InstanceInfo, InstanceProfileInfo, InstanceState, ManagerClient,
    ManagerFile, NotConvergedRow,
};
use pai_core::ini;
use pai_core::instance_profiles;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

/// How long the bff waits for the manager in these tests.
const TIMEOUT: Duration = Duration::from_millis(200);

/// How long a test waits for the bff's answer before failing.
const DEADLINE: Duration = Duration::from_secs(5);

/// The client address a sign-in is sent from (the lockout counters key on it).
const CLIENT: &str = "127.0.0.1:52001";

/// The revision secret these routers are built with.
const REVISION_KEY: [u8; 16] = [0; 16];

/// The key of the gate's answer (`session.rs`).
const SESSION_REQUIRED: &str = "session-required";

/// A revision no pool hashes to: the stale one of a save.
const STALE: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The engine every instance of these tests runs.
const ENGINE: &str = "llama.cpp";

/// The log of the manager's calls.
type Log = Arc<Mutex<Vec<String>>>;

/// The pool's text, shared so a write the fake lands shows in the next read.
type Pool = Arc<Mutex<String>>;

/// The `(profile, model, values, revision)` of the last entry save handed to
/// the fake.
type LastSave = Arc<Mutex<Option<(String, String, Vec<(String, String)>, String)>>>;

/// The text of `instance-profiles.ini`: `[<p>]` sections for `profiles`, the
/// `(id, server profile)` pairs in order, then the `[<p>/<m>]` entries of
/// `entries`, the `(profile, model, keys)` sections, in the file's own shape.
#[allow(clippy::type_complexity)]
fn pool_text(profiles: &[(&str, &str)], entries: &[(&str, &str, &[(&str, &str)])]) -> String {
    let mut text = String::new();
    for (id, server) in profiles {
        text = instance_profiles::add_profile(&text, id, server);
    }
    for (profile, model, keys) in entries {
        let owned: Vec<(String, String)> = keys
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        // `set_entry_keys` drops the reserved `same-as` and name lines it is
        // given (a save never rewrites them), so a Shadow's lines are written
        // beside the hardware keys the save writes.
        let (reserved, hardware): (Vec<_>, Vec<_>) = owned.into_iter().partition(|(k, _)| {
            k.eq_ignore_ascii_case(instance_profiles::SAME_AS)
                || pai_core::profile_ids::is_name_key(k)
        });
        text = if hardware.is_empty() {
            instance_profiles::add_entry(&text, profile, model)
        } else {
            instance_profiles::set_entry_keys(&text, profile, model, &hardware)
        };
        let section = format!("{profile}/{model}");
        for (key, value) in &reserved {
            text = pai_core::ini::text::set_key(&text, &section, key, value);
        }
    }
    text
}

/// The pool these tests start from: `alpha` on `default`, with the entry
/// `alpha1` (two keys) and the entry `alpha2` (no key), and `beta` on `big`,
/// with the entry `beta1` (one key).
fn pool() -> String {
    pool_text(
        &[("alpha", "default"), ("beta", "big")],
        &[
            (
                "alpha",
                "alpha1",
                &[("device", "cuda0"), ("n-gpu-layers", "99")],
            ),
            ("alpha", "alpha2", &[]),
            ("beta", "beta1", &[("device", "cuda1")]),
        ],
    )
}

/// `text` with the sibling `alpha2` given `n-gpu-layers = 5`: a change the page
/// that saved `alpha1` never made.
fn with_sibling_moved(text: &str) -> String {
    write_entry_in_place(
        text,
        "alpha",
        "alpha2",
        &[("n-gpu-layers".to_string(), "5".to_string())],
    )
}

/// `text` without the section `section` (a text that has no such section is
/// handed back as it is).
fn drop_section(text: String, section: &str) -> String {
    let left = ini::text::delete_section(&text, section);
    left.unwrap_or(text)
}

/// The shape of the entry save the MANAGER leaves (`write_entry_section` in
/// `crates/manager/src/manager/service.rs`): the entry `[<p>/<m>]` is rewritten
/// where it sits, with its keys exactly as sent, every other byte of the file
/// its own. `instance_profiles::set_entry_keys` writes the same entry at the
/// END of the file, which moves it in the profile's entry order, so the fake
/// lands what the manager leaves and not what the bff computes.
fn write_entry_in_place(
    text: &str,
    profile: &str,
    model: &str,
    keys: &[(String, String)],
) -> String {
    let section = format!("{profile}/{model}");
    let eol = ini::detect_eol(text);
    let Some(body) = ini::text::section_text(text, &section) else {
        return text.to_string();
    };
    let at = text.find(&body).unwrap_or(0);
    let mut next = text[..at].to_string();
    next.push_str(&format!("[{section}]{eol}"));
    for (key, value) in keys {
        next.push_str(&format!("{key} = {value}{eol}"));
    }
    next.push_str(&text[at + body.len()..]);
    next
}

/// `text` without the profile `id`: its `[<id>]` section and every entry of it.
fn drop_profile(text: &str, id: &str) -> String {
    let mut out = text.to_string();
    for entry in instance_profiles::parse(text)
        .into_iter()
        .filter(|p| p.id.eq_ignore_ascii_case(id))
        .flat_map(|p| p.entries)
    {
        out = drop_section(out, &format!("{id}/{}", entry.model));
    }
    drop_section(out, id)
}

/// One row of `instances`: the instance `id`, running the instance profile
/// `profile` (`None` names none).
fn row(id: &str, profile: Option<&str>) -> InstanceInfo {
    InstanceInfo {
        urls: Vec::new(),
        bind: String::new(),
        dynamic_port: false,
        id: id.to_string(),
        engine: ENGINE.to_string(),
        server_profile: Some("default".to_string()),
        port: 8080,
        profile_tags: Vec::new(),
        instance_tags: Vec::new(),
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: profile.map(str::to_string),
        hostname: None,
        // UL1 STUB fill (UL1b): the fixture's row carries no display.
        display: String::new(),
        ..Default::default()
    }
}

/// What every re-rendering write answers: two instances up, one left without
/// the pair it launched with. The wire shape is read off this.
fn affected() -> Affected {
    Affected {
        running: vec!["default".to_string(), "two".to_string()],
        not_converged: vec![NotConvergedRow {
            instance: "two".to_string(),
            key: "over-memory".to_string(),
            args: vec!["alpha1".to_string(), "2".to_string()],
        }],
    }
}

/// The add's 201 answer: the Shadow's `id` the manager drew and its `name`,
/// beside the affected answer.
fn added_json(name: &str) -> Value {
    let mut answer = affected_json();
    answer["id"] = json!(SHADOW);
    answer["name"] = json!(name);
    // Every add answers `enabled` (98d): llama.cpp's is always true.
    answer["enabled"] = json!(true);
    answer
}

/// `affected()` as the wire answers it.
fn affected_json() -> Value {
    json!({
        "running": ["default", "two"],
        "notConverged": [{ "instance": "two", "key": "over-memory", "args": ["alpha1", "2"] }]
    })
}

/// STEP 31 slice 3: the Shadow id the fake manager draws for an add.
const SHADOW: &str = "5a1b2c3d";
/// The second Shadow id of one model in one profile.
const SHADOW_TWO: &str = "5a1b2c3e";

/// What the fake manager answers.
#[derive(Clone)]
struct Fixture {
    /// The pool's text.
    pool: Pool,
    /// Profiles the list still names but whose own read answers no profile (R5).
    vanished: Vec<String>,
    /// The record's rows, as `instances` answers them.
    rows: Vec<InstanceInfo>,
    /// What `instances` answers, ahead of `rows`.
    rows_fail: Option<ClientError>,
    /// What every instance profile verb answers.
    list: Result<Vec<InstanceProfileInfo>, ClientError>,
    profile: Result<InstanceProfileInfo, ClientError>,
    create: Result<(), ClientError>,
    copy: Result<(), ClientError>,
    remove_profile: Result<(), ClientError>,
    set_server: Result<Affected, ClientError>,
    add: Result<Affected, ClientError>,
    /// What `add_instance_profile_model_from` answers (S17c: the add as a copy).
    add_from: Result<Affected, ClientError>,
    remove_entry: Result<Affected, ClientError>,
    set_entry: Result<Affected, ClientError>,
    /// The answers `set_instance_profile_model` gives in turn, before `set_entry` (the B2 retry tests).
    set_entry_script: Arc<Mutex<VecDeque<Result<Affected, ClientError>>>>,
    /// What `instance_profile` answers once a write was asked (the B2 retry's re-read).
    read_fails_after_write: Option<ClientError>,
    /// The writes `set_instance_profile_model` was asked, across connects.
    writes_asked: Arc<AtomicUsize>,
    /// The pool text the manager holds once a scripted `Changed` is answered (the moved file).
    pool_after_changed: Option<String>,
    /// How long `instance_profile` sleeps once a write was asked (the retry's re-read).
    read_sleeps_after_write: Duration,
    /// How long every write call sleeps: the write that outlives the limit.
    write_delay: Duration,
    /// The last entry save the fake was handed.
    last_save: LastSave,
    /// The read of a profile the pool text has no section for answers that
    /// text, as every read of the file answers its text, instead of the
    /// manager's `NoInstanceProfile`: the 404 the contract asks is then the
    /// bff's own, read off the text, which is where the contract puts it.
    missing_reads_as_text: bool,
    /// What `profile_names` answers: the display names of every kind (V1a).
    names: Vec<ProfileName>,
    /// The principal each `profile_names` call was made for (V1a).
    names_as: NamesAs,
    /// What `profile_names` answers instead of `names` (V1a: the read that fails or is refused).
    names_fail: Option<ClientError>,
    /// What `set_instance_profile_name` answers (V1bc).
    rename: Result<(), ClientError>,
    /// What `create_instance_profile_named` answers (V1bc).
    create_named: Result<String, ClientError>,
    /// What `set_instance_profile_shadow_enabled` answers (35c).
    shadow_enabled: Result<Affected, ClientError>,
}

impl Default for Fixture {
    fn default() -> Fixture {
        Fixture {
            shadow_enabled: Ok(affected()),
            pool: Pool::default(),
            vanished: Vec::new(),
            rows: Vec::new(),
            rows_fail: None,
            list: Ok(Vec::new()),
            profile: Ok(InstanceProfileInfo {
                id: String::new(),
                server_profile: String::new(),
                entries: Vec::new(),
                revision: String::new(),
            }),
            create: Ok(()),
            copy: Ok(()),
            remove_profile: Ok(()),
            set_server: Ok(affected()),
            add: Ok(affected()),
            add_from: Ok(affected()),
            remove_entry: Ok(affected()),
            set_entry: Ok(affected()),
            set_entry_script: Arc::new(Mutex::new(VecDeque::new())),
            read_fails_after_write: None,
            writes_asked: Arc::new(AtomicUsize::new(0)),
            pool_after_changed: None,
            read_sleeps_after_write: Duration::ZERO,
            write_delay: Duration::ZERO,
            last_save: LastSave::default(),
            missing_reads_as_text: false,
            names: Vec::new(),
            names_as: NamesAs::default(),
            names_fail: None,
            rename: Ok(()),
            create_named: Ok(DRAWN.to_string()),
        }
    }
}

impl Fixture {
    /// The pool of `pool()`.
    fn with_pool(self) -> Fixture {
        *self.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool();
        self
    }

    /// `set_instance_profile_shadow_enabled` answers `fail` (35c).
    fn shadow_switch_fails(mut self, fail: ClientError) -> Fixture {
        self.shadow_enabled = Err(fail);
        self
    }

    /// The pool text `text` (35c).
    fn with_text(self, text: String) -> Fixture {
        *self.pool.lock().unwrap_or_else(|e| e.into_inner()) = text;
        self
    }

    /// `profile_names` answers `rows`, each as `(kind, id, name)` (V1a).
    fn names(mut self, rows: &[(&str, &str, &str)]) -> Fixture {
        self.names = rows
            .iter()
            .map(|(kind, id, name)| ProfileName {
                kind: kind.to_string(),
                id: id.to_string(),
                name: name.to_string(),
            })
            .collect();
        self
    }

    /// `profile_names` fails with `fail` (V1a).
    fn names_fails(mut self, fail: ClientError) -> Fixture {
        self.names_fail = Some(fail);
        self
    }

    /// The record gains one row per `(instance, instance profile)` entry.
    fn used(mut self, entries: &[(&str, Option<&str>)]) -> Fixture {
        self.rows = entries
            .iter()
            .map(|(id, profile)| row(id, *profile))
            .collect();
        self
    }

    /// Every instance profile verb answers `fail`: the manager refuses the
    /// signed-in user on every call.
    fn refuses_everything(mut self, fail: ClientError) -> Fixture {
        self.list = Err(fail.clone());
        self.profile = Err(fail.clone());
        self.create = Err(fail.clone());
        self.remove_profile = Err(fail.clone());
        self.set_server = Err(fail.clone());
        self.add = Err(fail.clone());
        self.add_from = Err(fail.clone());
        self.remove_entry = Err(fail.clone());
        self.set_entry = Err(fail.clone());
        self.rename = Err(fail.clone());
        self.create_named = Err(fail);
        self
    }

    /// `instance_profiles` answers `fail`.
    fn list_fails(mut self, fail: ClientError) -> Fixture {
        self.list = Err(fail);
        self
    }

    /// `instance_profile` answers `fail`.
    fn profile_fails(mut self, fail: ClientError) -> Fixture {
        self.profile = Err(fail);
        self
    }

    /// `id` is listed, yet its own read answers no profile (R5).
    fn vanishes(mut self, id: &str) -> Fixture {
        self.vanished.push(id.to_string());
        self
    }

    /// `instances` answers `fail`.
    fn rows_fails(mut self, fail: ClientError) -> Fixture {
        self.rows_fail = Some(fail);
        self
    }

    /// `create_instance_profile` answers `fail`.
    fn create_fails(mut self, fail: ClientError) -> Fixture {
        self.create = Err(fail);
        self
    }

    /// `copy_instance_profile` answers `fail` (CP2: `POST` with `from`).
    fn copy_fails(mut self, fail: ClientError) -> Fixture {
        self.copy = Err(fail);
        self
    }

    /// `delete_instance_profile` answers `fail`.
    fn remove_profile_fails(mut self, fail: ClientError) -> Fixture {
        self.remove_profile = Err(fail);
        self
    }

    /// `set_instance_profile_server` answers `fail`.
    fn set_server_fails(mut self, fail: ClientError) -> Fixture {
        self.set_server = Err(fail);
        self
    }

    /// `add_instance_profile_model` answers `fail`.
    fn add_fails(mut self, fail: ClientError) -> Fixture {
        self.add = Err(fail);
        self
    }

    /// `add_instance_profile_model_from` answers `fail` (S17c: the add as a copy).
    fn add_from_fails(mut self, fail: ClientError) -> Fixture {
        self.add_from = Err(fail);
        self
    }

    /// `remove_instance_profile_model` answers `fail`.
    fn remove_entry_fails(mut self, fail: ClientError) -> Fixture {
        self.remove_entry = Err(fail);
        self
    }

    /// `set_instance_profile_model` answers `answers` in turn, then `set_entry`.
    fn set_entry_answers(self, answers: Vec<Result<Affected, ClientError>>) -> Fixture {
        *self
            .set_entry_script
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = answers.into();
        self
    }

    /// The pool the manager holds after a scripted `Changed` is answered.
    fn pool_moves_on_changed(mut self, text: String) -> Fixture {
        self.pool_after_changed = Some(text);
        self
    }

    /// `instance_profile` sleeps `delay` once a write was asked.
    fn read_sleeps_after_write(mut self, delay: Duration) -> Fixture {
        self.read_sleeps_after_write = delay;
        self
    }

    /// `instance_profile` answers `fail` once a write was asked.
    fn read_fails_after_write(mut self, fail: ClientError) -> Fixture {
        self.read_fails_after_write = Some(fail);
        self
    }

    /// `set_instance_profile_model` answers `fail`.
    fn set_entry_fails(mut self, fail: ClientError) -> Fixture {
        self.set_entry = Err(fail);
        self
    }

    /// Every write call sleeps `delay` before it answers.
    fn write_delay(mut self, delay: Duration) -> Fixture {
        self.write_delay = delay;
        self
    }

    /// The read of a profile the pool has no section for answers the pool's
    /// text, so the 404 is the bff's own check on the text it read.
    fn missing_reads_as_text(mut self) -> Fixture {
        self.missing_reads_as_text = true;
        self
    }
}

/// A manager that answers from a [`Fixture`] and logs every call
/// (`instance-profiles`, `instance-profile <p>`, `create-profile <p> <sp>`,
/// `copy-instance-profile <from> <p>`, `delete-profile <p>`,
/// `set-server <p> <sp>`, `add-model <p> <m>`, `add-model-from <p> <m> <fp>
/// <fm>`, `remove-model <p> <m>`, `set-entry <p> <m>`, `instances`,
/// `read <name>`), landing the writes it accepts in the pool's text.
struct FakeManager {
    fixture: Fixture,
    log: Log,
    /// The principal this connect was handed (V1a).
    principal: Option<String>,
}

impl FakeManager {
    fn new(log: &Log, fixture: &Fixture) -> FakeManager {
        FakeManager {
            fixture: Fixture {
                pool: fixture.pool.clone(),
                vanished: fixture.vanished.clone(),
                rows: fixture.rows.clone(),
                rows_fail: fixture.rows_fail.clone(),
                list: fixture.list.clone(),
                profile: fixture.profile.clone(),
                create: fixture.create.clone(),
                copy: fixture.copy.clone(),
                remove_profile: fixture.remove_profile.clone(),
                set_server: fixture.set_server.clone(),
                add: fixture.add.clone(),
                add_from: fixture.add_from.clone(),
                remove_entry: fixture.remove_entry.clone(),
                set_entry: fixture.set_entry.clone(),
                set_entry_script: fixture.set_entry_script.clone(),
                read_fails_after_write: fixture.read_fails_after_write.clone(),
                writes_asked: fixture.writes_asked.clone(),
                pool_after_changed: fixture.pool_after_changed.clone(),
                read_sleeps_after_write: fixture.read_sleeps_after_write,
                write_delay: fixture.write_delay,
                last_save: fixture.last_save.clone(),
                missing_reads_as_text: fixture.missing_reads_as_text,
                names: fixture.names.clone(),
                names_as: fixture.names_as.clone(),
                names_fail: fixture.names_fail.clone(),
                rename: fixture.rename.clone(),
                create_named: fixture.create_named.clone(),
                shadow_enabled: fixture.shadow_enabled.clone(),
            },
            log: log.clone(),
            principal: None,
        }
    }

    fn record(&self, call: String) {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }

    fn pool(&self) -> String {
        self.fixture
            .pool
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_pool(&self, text: &str) {
        *self.fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = text.to_string();
    }

    /// The write's own delay, then its answer.
    fn answered<T: Clone>(&self, answer: &Result<T, ClientError>) -> Result<T, ClientError> {
        std::thread::sleep(self.fixture.write_delay);
        answer.clone()
    }
}

impl FakeManager {
    /// The Shadow the manager writes for an add: `[profile/SHADOW]` with
    /// `same-as` the original and `display-name` the name, appended at the end.
    fn write_shadow(&self, profile: &str, model: &str, name: &str) {
        let mut text = self.pool();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!(
            "[{profile}/{SHADOW}]\nsame-as = {model}\ndisplay-name = {name}\n"
        ));
        self.set_pool(&text);
    }
    fn add_model(&self, profile: &str, model: &str, name: &str) -> Result<Affected, ClientError> {
        self.record(format!("add-model {profile} {model} {name}"));
        let answer = self.answered(&self.fixture.add);
        if answer.is_ok() {
            self.write_shadow(profile, model, name);
        }
        answer
    }
    fn add_model_from(
        &self,
        profile: &str,
        model: &str,
        name: &str,
        from_profile: &str,
        from_model: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!(
            "add-model-from {profile} {model} {from_profile} {from_model} {name}"
        ));
        let answer = self.answered(&self.fixture.add_from);
        if answer.is_ok() {
            self.write_shadow(profile, model, name);
        }
        answer
    }
}

impl ManagerClient for FakeManager {
    fn set_instance_profile_name(&self, profile: &str, name: &str) -> Result<(), ClientError> {
        self.record(format!("rename-profile {profile} {name}"));
        self.fixture.rename.clone()
    }
    fn create_instance_profile_named(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        self.record(format!(
            "create-named {name} server={server_profile} from={from}"
        ));
        self.fixture.create_named.clone()
    }
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        self.record("list".into());
        Ok(self.fixture.rows.iter().map(|r| r.id.clone()).collect())
    }
    fn status(&self, id: &str) -> Result<InstanceState, ClientError> {
        self.record(format!("status {id}"));
        Ok(InstanceState::Inactive)
    }
    fn start(&self, id: &str) -> Result<(), ClientError> {
        self.record(format!("start {id}"));
        Ok(())
    }
    fn stop(&self, id: &str) -> Result<(), ClientError> {
        self.record(format!("stop {id}"));
        Ok(())
    }
    fn restart(&self, id: &str) -> Result<(), ClientError> {
        self.record(format!("restart {id}"));
        Ok(())
    }
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.record(format!("read {name}"));
        Ok(None)
    }
    fn write_file(
        &self,
        name: &str,
        contents: &str,
        keep_api_key: bool,
    ) -> Result<(), ClientError> {
        self.record(format!("write {name} keep={keep_api_key}"));
        let _ = contents;
        Ok(())
    }
    fn boot_enabled(&self, id: &str) -> Result<bool, ClientError> {
        self.record(format!("boot {id}"));
        Ok(false)
    }
    fn set_boot_enabled(&self, id: &str, enabled: bool) -> Result<(), ClientError> {
        self.record(format!("boot {id} {enabled}"));
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn profile_names(&self) -> Result<Vec<ProfileName>, ClientError> {
        self.fixture
            .names_as
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(self.principal.clone());
        if let Some(fail) = self.fixture.names_fail.clone() {
            return Err(fail);
        }
        Ok(self.fixture.names.clone())
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        self.record("instances".into());
        if let Some(fail) = self.fixture.rows_fail.clone() {
            return Err(fail);
        }
        Ok(self.fixture.rows.clone())
    }
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        self.record("instance-profiles".into());
        if let Err(fail) = &self.fixture.list {
            return Err(fail.clone());
        }
        // The manager answers each profile's entries as ids (a Shadow's is its
        // own id) and the pool text as its revision, as `instance_profile` does.
        let text = self.pool();
        Ok(instance_profiles::parse(&text)
            .into_iter()
            .map(|p| InstanceProfileInfo {
                id: p.id,
                server_profile: p.server_profile.unwrap_or_default(),
                entries: p.entries.into_iter().map(|e| e.model).collect(),
                revision: text.clone(),
            })
            .collect())
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        self.record(format!("instance-profile {profile}"));
        if let Err(fail) = &self.fixture.profile {
            return Err(fail.clone());
        }
        if self.fixture.writes_asked.load(Ordering::SeqCst) > 0 {
            std::thread::sleep(self.fixture.read_sleeps_after_write);
            if let Some(fail) = &self.fixture.read_fails_after_write {
                return Err(fail.clone());
            }
        }
        if self.fixture.vanished.iter().any(|v| v == profile) {
            return Err(ClientError::NoInstanceProfile(profile.to_string()));
        }
        let text = self.pool();
        match instance_profiles::parse(&text)
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(profile))
        {
            Some(p) => Ok(InstanceProfileInfo {
                id: p.id,
                server_profile: p.server_profile.unwrap_or_default(),
                entries: p.entries.into_iter().map(|e| e.model).collect(),
                revision: text,
            }),
            None if self.fixture.missing_reads_as_text => Ok(InstanceProfileInfo {
                id: profile.to_string(),
                server_profile: String::new(),
                entries: Vec::new(),
                revision: text,
            }),
            None => Err(ClientError::NoInstanceProfile(profile.to_string())),
        }
    }
    fn create_instance_profile(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<(), ClientError> {
        self.record(format!("create-profile {profile} {server_profile}"));
        let answer = self.answered(&self.fixture.create);
        if answer.is_ok() {
            let text = instance_profiles::add_profile(&self.pool(), profile, server_profile);
            self.set_pool(&text);
        }
        answer
    }
    fn copy_instance_profile(&self, from: &str, profile: &str) -> Result<(), ClientError> {
        self.record(format!("copy-instance-profile {from} {profile}"));
        self.answered(&self.fixture.copy)
    }
    fn delete_instance_profile(&self, profile: &str) -> Result<(), ClientError> {
        self.record(format!("delete-profile {profile}"));
        let answer = self.answered(&self.fixture.remove_profile);
        if answer.is_ok() {
            let text = drop_profile(&self.pool(), profile);
            self.set_pool(&text);
        }
        answer
    }
    fn set_instance_profile_server(
        &self,
        profile: &str,
        server_profile: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!("set-server {profile} {server_profile}"));
        let answer = self.answered(&self.fixture.set_server);
        if answer.is_ok() {
            let text = ini::text::set_key(&self.pool(), profile, "ServerProfile", server_profile);
            self.set_pool(&text);
        }
        answer
    }
    fn add_instance_profile_shadow(
        &self,
        profile: &str,
        original: &str,
        name: &str,
        from_profile: &str,
        from_entry: &str,
    ) -> Result<(String, Affected), ClientError> {
        // The manager's own judgements, before any write: the name's charset
        // (an empty name too), then the name another Shadow of this profile holds.
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(ClientError::Invalid(Refusal {
                key: "invalid-model-profile-id",
                values: vec![name.to_string()],
            }));
        }
        let taken = instance_profiles::parse(&self.pool())
            .into_iter()
            .filter(|p| p.id.eq_ignore_ascii_case(profile))
            .flat_map(|p| p.entries)
            .any(|e| e.name.is_some_and(|held| held.eq_ignore_ascii_case(name)));
        if taken {
            return Err(ClientError::Invalid(Refusal {
                key: "profile-name-taken",
                values: vec![name.to_string()],
            }));
        }
        let answer = if from_profile.is_empty() {
            self.add_model(profile, original, name)
        } else {
            self.add_model_from(profile, original, name, from_profile, from_entry)
        };
        answer.map(|affected| (SHADOW.to_string(), affected))
    }
    fn remove_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!("remove-model {profile} {model}"));
        let answer = self.answered(&self.fixture.remove_entry);
        if answer.is_ok() {
            let section = format!("{profile}/{model}");
            let text = drop_section(self.pool(), &section);
            self.set_pool(&text);
        }
        answer
    }
    fn set_instance_profile_shadow_enabled(
        &self,
        profile: &str,
        shadow: &str,
        enabled: bool,
    ) -> Result<Affected, ClientError> {
        self.record(format!("shadow-enabled {profile} {shadow} {enabled}"));
        let answer = self.answered(&self.fixture.shadow_enabled);
        if answer.is_ok() {
            let text = instance_profiles::set_entry_enabled(&self.pool(), profile, shadow, enabled);
            self.set_pool(&text);
        }
        answer
    }
    fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!("set-entry {profile} {model}"));
        self.fixture.writes_asked.fetch_add(1, Ordering::SeqCst);
        *self
            .fixture
            .last_save
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some((
            profile.to_string(),
            model.to_string(),
            values.to_vec(),
            revision.to_string(),
        ));
        let scripted = self
            .fixture
            .set_entry_script
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front();
        if matches!(scripted, Some(Err(ClientError::Changed))) {
            if let Some(text) = &self.fixture.pool_after_changed {
                self.set_pool(text);
            }
        }
        let answer = match scripted {
            Some(answer) => {
                std::thread::sleep(self.fixture.write_delay);
                answer
            }
            None => self.answered(&self.fixture.set_entry),
        };
        if answer.is_ok() {
            // The manager's own shape, so the text the bff's answered hash is
            // built from is not the text the write leaves.
            let text = write_entry_in_place(&self.pool(), profile, model, values);
            self.set_pool(&text);
        }
        answer
    }
}

/// A connect that counts the calls and hands out `make(principal)` each time.
fn connect_logging(
    count: &Arc<AtomicUsize>,
    make: impl Fn(Option<&str>) -> Result<Client, ClientError> + Send + Sync + 'static,
) -> Connect {
    let count = count.clone();
    Arc::new(move |principal: Option<&str>| {
        count.fetch_add(1, Ordering::SeqCst);
        make(principal)
    })
}

struct Reply {
    status: StatusCode,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {:?}", self.body))
    }

    /// An error answer: its status, and `{"key": key, "args": args}` as JSON. A
    /// route the bff does not route answers a bare 404 with an empty body, so
    /// every one of these is red, not accidentally green.
    fn assert_error(&self, status: StatusCode, key: &str, args: &[&str]) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": args }),
            "{}",
            self.body
        );
    }

    /// The gate's answer: 401 `{"key": "session-required", "args": []}`.
    fn assert_session_required(&self) {
        self.assert_error(StatusCode::UNAUTHORIZED, SESSION_REQUIRED, &[]);
    }

    /// An error answer of `status` whose key is `key`, the `args` being the
    /// manager's own: used where the contract names the key and the status.
    fn assert_key(&self, status: StatusCode, key: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(self.json()["key"], key, "{}", self.body);
    }

    /// An error answer of `status` with the key, its args, and the `field` the
    /// form marks: the contract names the field beside the key (the create's
    /// refusals all mark `id` or `server`).
    fn assert_error_field(&self, status: StatusCode, key: &str, args: &[&str], field: &str) {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": args, "field": field }),
            "{}",
            self.body
        );
    }

    /// 422 with the check's key, its args, and the field the form marks.
    fn assert_refused(&self, key: &str, args: &[&str], field: &str) {
        self.assert_error_field(StatusCode::UNPROCESSABLE_ENTITY, key, args, field);
    }

    /// A body nothing can be made of: 400, refused as a malformed body. The
    /// contract names no key for the create, the switch and the add, so any
    /// `<what>-malformed` is accepted here, with empty args.
    fn assert_malformed(&self) {
        assert_eq!(self.status, StatusCode::BAD_REQUEST, "{}", self.body);
        let doc = self.json();
        let key = doc["key"].as_str().unwrap_or_default();
        assert!(
            key.ends_with("-malformed"),
            "not a body refusal: {}",
            self.body
        );
        assert_eq!(doc["args"], json!([]), "{}", self.body);
    }

    /// 200 `{"user": "alice"}`: the session still lives.
    fn assert_signed_in(&self) {
        assert_eq!(self.status, StatusCode::OK, "signed in: {}", self.body);
        assert_eq!(self.json(), json!({ "user": "alice" }), "{}", self.body);
    }

    /// The answer's `revision`, as text (empty when there is none).
    fn revision(&self) -> String {
        self.json()["revision"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }
}

/// The authenticator these routers sign in through: any name with the one
/// password, never PAM, LogonUser or the manager.
struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, password: &str) -> Result<Identity, AuthError> {
        if password == "correct horse" {
            Ok(Identity {
                user: user.to_string(),
            })
        } else {
            Err(AuthError::BadCredentials)
        }
    }
}

/// The time the session routes read.
struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock(Arc::new(Mutex::new(Instant::now())))
    }

    fn clock(&self) -> pai_bff::session::Clock {
        let now = self.0.clone();
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// A router over a fake manager, a fake authenticator and a clock, with the log
/// of the manager's calls, the count of connects, and the fixture the fake
/// reads (its shared seams: the pool's text, the last read and save).
struct App {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
    fixture: Fixture,
}

/// The app whose manager answers from `fixture`; the fake is built again at
/// every connect.
fn app_for(fixture: Fixture) -> App {
    app_for_write_timeout(fixture, TIMEOUT)
}

/// The app whose manager answers from `fixture`, with the manager's calls of a
/// WRITE bound by `write_timeout` and the reads left at `TIMEOUT`.
fn app_for_write_timeout(fixture: Fixture, write_timeout: Duration) -> App {
    let shared = fixture.clone();
    let built = app_connecting(
        move |principal, log| {
            log.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(format!("as {}", principal.unwrap_or("-")));
            let mut manager = FakeManager::new(log, &shared);
            manager.principal = principal.map(str::to_string);
            Ok(Box::new(manager) as Client)
        },
        write_timeout,
    );
    App {
        fixture,
        router: built.router,
        log: built.log,
        connects: built.connects,
    }
}

/// The app whose connect fails every time: no manager to reach.
fn app_no_manager() -> App {
    let built = app_connecting(
        move |_principal, _log| Err(ClientError::Unavailable),
        TIMEOUT,
    );
    App {
        fixture: Fixture::default(),
        router: built.router,
        log: built.log,
        connects: built.connects,
    }
}

/// A router, with the log and the connect count the caller inspects.
struct Built {
    router: Router,
    log: Log,
    connects: Arc<AtomicUsize>,
}

/// The app whose connect hands out what `make` answers. The log is the one the
/// `as <principal>` lines and the calls share.
fn app_connecting(
    make: impl Fn(Option<&str>, &Log) -> Result<Client, ClientError> + Send + Sync + 'static,
    write_timeout: Duration,
) -> Built {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let l = log.clone();
    let connect = connect_logging(&connects, move |p| make(p, &l));
    let clock = FakeClock::new();
    let router = pai_bff::router_with_session_and_write_timeout(
        hermetic::wrap(connect),
        TIMEOUT,
        write_timeout,
        Arc::new(FakeAuth),
        clock.clock(),
        REVISION_KEY,
    );
    Built {
        router,
        log,
        connects,
    }
}

/// The wire revision: a SHA-256 hex, so 64 lowercase hex digits.
fn assert_hash(revision: &str, what: &str) {
    assert_eq!(revision.len(), 64, "{what}: revision {revision:?}");
    assert!(
        revision
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_uppercase()),
        "{what}: revision {revision:?} is not lowercase hex"
    );
}

/// `doc` without its `revision`, to pin the rest of an answer exactly.
fn without_revision(doc: &Value) -> Value {
    let mut out = doc.clone();
    out.as_object_mut().expect("an object").remove("revision");
    out
}

impl App {
    /// How many `set-entry` calls the manager received.
    fn set_entry_asked(&self) -> usize {
        self.calls()
            .iter()
            .filter(|call| call.starts_with("set-entry "))
            .count()
    }

    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Nothing was asked of the manager: no connect, no call. The gate answers
    /// on its own.
    fn assert_asked_nothing(&self, what: &str) {
        assert_eq!(self.connects.load(Ordering::SeqCst), 0, "{what}: connected");
        assert!(self.calls().is_empty(), "{what}: {:?}", self.calls());
    }

    /// No call starts with `prefix`.
    fn assert_no_call(&self, prefix: &str, what: &str) {
        assert!(
            !self.calls().iter().any(|c| c.starts_with(prefix)),
            "{what}: {:?}",
            self.calls()
        );
    }

    /// The principal of the one call starting with `prefix`: `None` for the
    /// bff's own account. The pool's verbs are the manager's `As` methods, so a
    /// write asked as the bff itself is a manager that checks no group.
    fn actor_of(&self, prefix: &str) -> Option<String> {
        let log = self.calls();
        let mut actor: Option<String> = None;
        let mut found: Vec<Option<String>> = Vec::new();
        for line in &log {
            if let Some(rest) = line.strip_prefix("as ") {
                actor = (rest != "-").then(|| rest.to_string());
            } else if line.starts_with(prefix) {
                found.push(actor.clone());
            }
        }
        assert!(!found.is_empty(), "no call {prefix:?}: {log:?}");
        assert_eq!(found.len(), 1, "more than one call {prefix:?}: {log:?}");
        found.into_iter().next().expect("one call")
    }

    /// The pool's text as the fake holds it now.
    fn pool(&self) -> String {
        self.fixture
            .pool
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The `(profile, model, values, revision)` of the last entry save.
    fn last_save(&self) -> (String, String, Vec<(String, String)>, String) {
        self.fixture
            .last_save
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .expect("the entry save reached the manager")
    }

    /// Sign `alice` in and return the cookie the browser sends back.
    async fn sign_in(&self) -> String {
        self.sign_in_as("alice").await
    }

    /// Sign `user` in and return the cookie the browser sends back.
    async fn sign_in_as(&self, user: &str) -> String {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/session")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": user, "password": "correct horse" }).to_string(),
            ))
            .expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("sign-in answered in time")
            .expect("infallible");
        assert_eq!(response.status(), StatusCode::OK, "signed in as {user}");
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("a session cookie")
            .to_str()
            .expect("ascii cookie")
            .split(';')
            .next()
            .expect("name=value")
            .trim()
            .to_string()
    }

    /// `GET /api/session`: the state of the session the cookie names.
    async fn session_of(&self, cookie: &str) -> Reply {
        self.get("/api/session", Some(cookie)).await
    }

    async fn get(&self, uri: &str, cookie: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(Method::GET).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder.body(Body::empty()).expect("request");
        self.answer(request, uri).await
    }

    /// A request with a JSON body.
    async fn ask_json(&self, method: Method, uri: &str, cookie: Option<&str>, body: &str) -> Reply {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        self.answer(request, uri).await
    }

    /// A request whose body is bytes no JSON reader makes anything of.
    async fn ask_bytes(
        &self,
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        body: &str,
    ) -> Reply {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .body(Body::from(body.to_string()))
            .expect("request");
        self.answer(request, uri).await
    }

    /// The router's answer to `request`, read into a `Reply` under the
    /// deadline: a bff that waits on the manager fails, it does not hang.
    async fn answer(&self, request: Request<Body>, uri: &str) -> Reply {
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .unwrap_or_else(|_| panic!("no answer to {uri} within {DEADLINE:?}"))
            .expect("infallible");
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        Reply {
            status,
            body: String::from_utf8(bytes.to_vec()).expect("utf-8 body"),
        }
    }

    // ── The requests, each signed in first ───────────────────────────────

    /// Sign in and `GET /api/profiles/instance`.
    async fn list(&self) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.get("/api/profiles/instance", Some(&cookie)).await,
            cookie,
        )
    }

    /// Sign in and `POST /api/profiles/instance`.
    async fn create(&self, body: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.ask_json(Method::POST, "/api/profiles/instance", Some(&cookie), body)
                .await,
            cookie,
        )
    }

    /// Sign in and `GET /api/profiles/instance/{p}`.
    async fn page(&self, profile: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.get(&format!("/api/profiles/instance/{profile}"), Some(&cookie))
                .await,
            cookie,
        )
    }

    /// Sign in and `DELETE /api/profiles/instance/{p}`.
    async fn delete_profile(&self, profile: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.ask_json(
                Method::DELETE,
                &format!("/api/profiles/instance/{profile}"),
                Some(&cookie),
                "",
            )
            .await,
            cookie,
        )
    }

    /// Sign in and `PUT /api/profiles/instance/{p}/server`.
    async fn set_server(&self, profile: &str, body: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.ask_json(
                Method::PUT,
                &format!("/api/profiles/instance/{profile}/server"),
                Some(&cookie),
                body,
            )
            .await,
            cookie,
        )
    }

    /// Sign in and `POST /api/profiles/instance/{p}/models`.
    async fn add_model(&self, profile: &str, body: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.ask_json(
                Method::POST,
                &format!("/api/profiles/instance/{profile}/models"),
                Some(&cookie),
                body,
            )
            .await,
            cookie,
        )
    }

    /// Sign in and `GET /api/profiles/instance/{p}/models/{m}`.
    async fn entry(&self, profile: &str, model: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.get(
                &format!("/api/profiles/instance/{profile}/models/{model}"),
                Some(&cookie),
            )
            .await,
            cookie,
        )
    }

    /// Sign in and `PUT /api/profiles/instance/{p}/models/{m}`.
    async fn save_entry(&self, profile: &str, model: &str, body: &Value) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.ask_json(
                Method::PUT,
                &format!("/api/profiles/instance/{profile}/models/{model}"),
                Some(&cookie),
                &body.to_string(),
            )
            .await,
            cookie,
        )
    }

    /// Sign in and `DELETE /api/profiles/instance/{p}/models/{m}`.
    async fn delete_entry(&self, profile: &str, model: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.ask_json(
                Method::DELETE,
                &format!("/api/profiles/instance/{profile}/models/{model}"),
                Some(&cookie),
                "",
            )
            .await,
            cookie,
        )
    }
}

/// The routes, as the session sweeps walk them: method, path, and the body a
/// write sends (a read sends none).
const ROUTES: &[(&str, &str, Option<&str>)] = &[
    ("GET", "/api/profiles/instance", None),
    (
        "POST",
        "/api/profiles/instance",
        Some(r#"{"id": "gamma", "server": "default"}"#),
    ),
    ("GET", "/api/profiles/instance/alpha", None),
    ("DELETE", "/api/profiles/instance/alpha", None),
    (
        "PUT",
        "/api/profiles/instance/alpha/server",
        Some(r#"{"server": "big"}"#),
    ),
    (
        "POST",
        "/api/profiles/instance/alpha/models",
        Some(r#"{"model": "alpha1", "name": "gamma_box"}"#),
    ),
    ("GET", "/api/profiles/instance/alpha/models/alpha1", None),
    (
        "PUT",
        "/api/profiles/instance/alpha/models/alpha1/enabled",
        Some(r#"{"enabled": false}"#),
    ),
    (
        "PUT",
        "/api/profiles/instance/alpha/models/alpha1",
        Some(
            r#"{"values": {"device": "cuda1"}, "revision": "0000000000000000000000000000000000000000000000000000000000000000"}"#,
        ),
    ),
    (
        "PUT",
        "/api/profiles/instance/alpha/name",
        Some(r#"{"name": "Alpha box"}"#),
    ),
    (
        "POST",
        "/api/profiles/instance",
        Some(r#"{"name": "Gamma box", "server": "default"}"#),
    ),
    ("DELETE", "/api/profiles/instance/alpha/models/alpha1", None),
];

/// The router's answer to one of `ROUTES`, signed in when asked.
async fn ask_route(
    app: &App,
    method: &str,
    uri: &str,
    body: Option<&str>,
    cookie: Option<&str>,
) -> Reply {
    let method = Method::from_bytes(method.as_bytes()).expect("method");
    match body {
        Some(b) => app.ask_json(method, uri, cookie, b).await,
        None => app.get(uri, cookie).await,
    }
}

// ── Failure paths first: the session gate of every route ─────────────────

/// With no session, every route answers 401 `session-required` and the manager
/// is never even connected to: the gate answers on its own.
#[tokio::test]
async fn every_instance_profile_route_needs_a_session() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .used(&[("default", Some("alpha"))]),
    );
    for (method, uri, body) in ROUTES {
        let reply = ask_route(&app, method, uri, *body, None).await;
        reply.assert_session_required();
        app.assert_asked_nothing(uri);
    }
}

/// The manager refuses the signed-in user: 403 `session-not-administrator` on
/// every route, and that session is over, on a read and on a write alike.
#[tokio::test]
async fn a_refused_user_is_403_and_ends_the_session_on_every_route() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .used(&[("default", Some("alpha"))])
            .refuses_everything(ClientError::NotAuthorized),
    );
    for (method, uri, body) in ROUTES {
        let cookie = app.sign_in().await;
        let reply = ask_route(&app, method, uri, *body, Some(&cookie)).await;
        reply.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
        app.session_of(&cookie).await.assert_session_required();
    }
}

/// No manager to reach: a read and a write are 503 `client-unavailable`, and
/// the session lives on.
#[tokio::test]
async fn no_manager_is_503_on_a_read_and_a_write() {
    let app = app_no_manager();
    let cookie = app.sign_in().await;
    app.get("/api/profiles/instance", Some(&cookie))
        .await
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
    app.ask_json(
        Method::PUT,
        "/api/profiles/instance/alpha/server",
        Some(&cookie),
        r#"{"server": "big"}"#,
    )
    .await
    .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
    app.session_of(&cookie).await.assert_signed_in();
}

/// A write that was sent and outlived the write's limit is 504
/// `client-timeout`, the outcome unknown, and the session keeps living.
#[tokio::test]
async fn a_write_sent_past_its_limit_is_504_and_keeps_the_session() {
    let app = app_for_write_timeout(
        Fixture::default()
            .with_pool()
            .used(&[("default", Some("alpha"))])
            .write_delay(Duration::from_millis(400)),
        Duration::from_millis(20),
    );
    let cookie = app.sign_in().await;
    let entry = app
        .get("/api/profiles/instance/alpha/models/alpha1", Some(&cookie))
        .await;
    assert_eq!(entry.status, StatusCode::OK, "read first: {}", entry.body);
    let body = json!({ "values": { "device": "cuda1" }, "revision": entry.revision() });
    let reply = app
        .ask_json(
            Method::PUT,
            "/api/profiles/instance/alpha/models/alpha1",
            Some(&cookie),
            &body.to_string(),
        )
        .await;
    reply.assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]);
    app.session_of(&cookie).await.assert_signed_in();
}

// ── The pool list ────────────────────────────────────────────────────────

/// V1a: a `ProfileNames` that fails leaves the page's `name` null and the rest
/// of the page as it is.
#[tokio::test]
async fn v1a_the_page_whose_names_read_fails_answers_a_null_name() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .used(&[("default", Some("alpha"))])
            .names_fails(ClientError::Io("the names went away".into())),
    );
    let (reply, _) = app.page("alpha").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        without_revision(&reply.json()),
        json!({
            "id": "alpha",
            "name": null,
            "server": "default",
            "models": [
                { "id": "alpha1", "enabled": true, "keys": 2, "values": { "device": "cuda0", "n-gpu-layers": "99" } },
                { "id": "alpha2", "enabled": true, "keys": 0, "values": {} }
            ],
            "usedBy": ["default"]
        }),
        "{}",
        reply.body
    );
}

/// V1a: a `ProfileNames` that refuses the signed-in user is 403
/// `session-not-administrator` on the page, and the session ends.
#[tokio::test]
async fn v1a_the_page_whose_names_read_is_refused_is_403_and_ends_the_session() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .names_fails(ClientError::NotAuthorized),
    );
    let (reply, cookie) = app.page("alpha").await;
    reply.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.session_of(&cookie).await.assert_session_required();
}

/// V1a: each row of the list carries `name`, the display name `ProfileNames`
/// answers for the instance profile (its name key, else its id). A row of
/// another kind with the same id is no answer.
#[tokio::test]
async fn v1a_the_list_rows_are_named_by_their_display_name_or_their_id() {
    let fixture = Fixture::default().with_pool().names(&[
        ("instance", "alpha", "Alpha tuned"),
        ("server", "beta", "Wrong"),
    ]);
    let seen_as = fixture.names_as.clone();
    let app = app_for(fixture);
    let (reply, _) = app.list().await;
    let seen = seen_as.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(
        seen,
        vec![Some("alice".to_string())],
        "the names read is one call as the signed-in user"
    );
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let rows = reply.json()["rows"].clone();
    assert_eq!(rows[0]["name"], json!("Alpha tuned"), "{}", reply.body);
    assert_eq!(rows[1]["name"], json!("beta"), "{}", reply.body);
}

/// V1a: the page carries the same `name`: its display name, or its id.
#[tokio::test]
async fn v1a_the_page_is_named_by_its_display_name_or_its_id() {
    let app = app_for(Fixture::default().with_pool().names(&[(
        "instance",
        "alpha",
        "Alpha tuned",
    )]));
    let (named, _) = app.page("alpha").await;
    assert_eq!(named.status, StatusCode::OK, "{}", named.body);
    assert_eq!(named.json()["name"], json!("Alpha tuned"), "{}", named.body);
    let (unnamed, _) = app.page("beta").await;
    assert_eq!(unnamed.status, StatusCode::OK, "{}", unnamed.body);
    assert_eq!(unnamed.json()["name"], json!("beta"), "{}", unnamed.body);
}

/// `GET /api/profiles/instance` answers `{"rows": [...]}` in the pool's order,
/// each row `{id, server, models, usedBy}`: `models` the entry model ids in the
/// file's order, `usedBy` computed by the bff from the instance rows'
/// `instanceProfile`. The pool's verbs are asked as the signed-in user, the
/// pool's file is never read.
#[tokio::test]
async fn the_list_answers_rows_in_pool_order_with_used_by() {
    let app = app_for(Fixture::default().with_pool().used(&[
        ("default", Some("alpha")),
        ("two", Some("alpha")),
        ("three", None),
        ("four", Some("beta")),
    ]));
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!({
            "rows": [
                {
                    "id": "alpha",
                    "name": "alpha",
                    "server": "default",
                    "engine": "llama.cpp",
                    "models": ["alpha1", "alpha2"],
                    "shadowCount": 2,
                    "usedBy": ["default", "two"]
                },
                {
                    "id": "beta",
                    "name": "beta",
                    "server": "big",
                    "engine": "llama.cpp",
                    "models": ["beta1"],
                    "shadowCount": 1,
                    "usedBy": ["four"]
                }
            ]
        }),
        "{}",
        reply.body
    );
    assert_eq!(
        app.actor_of("instance-profiles"),
        Some("alice".to_string()),
        "the pool's list is one of the manager's As methods, asked as the signed-in user"
    );
    app.assert_no_call(
        "read ",
        "the rows come from InstanceProfiles, not from a file read",
    );
}

/// An empty pool answers 200 with no rows, not an error.
#[tokio::test]
async fn an_empty_pool_answers_no_rows() {
    let app = app_for(Fixture::default());
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "rows": [] }), "{}", reply.body);
}

/// The pool's list cannot be read: 502 `client-other`, the answer of a read the
/// page cannot be given a name for.
#[tokio::test]
async fn a_pool_that_cannot_be_read_is_502() {
    let app = app_for(Fixture::default().list_fails(ClientError::Io("the file went away".into())));
    let (reply, _) = app.list().await;
    reply.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
}

/// The record cannot be read, so no row can say who runs it: 502 `client-other`.
#[tokio::test]
async fn a_record_that_cannot_be_read_is_502_for_the_list() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .used(&[("default", Some("alpha"))])
            .rows_fails(ClientError::Io("the record went away".into())),
    );
    let (reply, _) = app.list().await;
    reply.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
}

// ── The profile's page ───────────────────────────────────────────────────

/// `GET /api/profiles/instance/{p}` answers `{id, server, models, usedBy,
/// revision}`: `models` one row per entry with the count of its keys (an entry
/// with none is 0, so the page says llama.cpp's defaults), `revision` a SHA-256
/// hex of the profile's own sections. The counts and the hash come from
/// `GetInstanceProfile`'s text: the pool's file is never read.
#[tokio::test]
async fn the_page_answers_its_rows_its_users_and_its_revision() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .used(&[("default", Some("alpha")), ("two", Some("beta"))]),
    );
    let (reply, _) = app.page("alpha").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert_hash(&reply.revision(), "the page's revision");
    assert_eq!(
        without_revision(&doc),
        json!({
            "id": "alpha",
            "name": "alpha",
            "server": "default",
            "models": [
                { "id": "alpha1", "enabled": true, "keys": 2, "values": { "device": "cuda0", "n-gpu-layers": "99" } },
                { "id": "alpha2", "enabled": true, "keys": 0, "values": {} }
            ],
            "usedBy": ["default"]
        }),
        "{}",
        reply.body
    );
    assert_eq!(
        app.actor_of("instance-profile alpha"),
        Some("alice".to_string()),
        "the profile's read is one of the manager's As methods"
    );
    app.assert_no_call(
        "read ",
        "the counts and the hash come from GetInstanceProfile's text",
    );
}

/// A profile the pool has no section for: 404 `no-instance-profile-named`.
#[tokio::test]
async fn the_page_of_a_profile_the_pool_has_not_is_404() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.page("gamma").await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["gamma"],
    );
}

/// The profile has no section in the text the read answered, and the instance
/// record cannot be read: the page is 404, not 502. The profile is answered
/// from the text the read gave, before the record is asked for `usedBy`, so a
/// record failure cannot turn a missing profile into a bad gateway (IP4c
/// review N2).
#[tokio::test]
async fn the_page_of_a_profile_the_pool_has_not_is_404_when_the_record_fails() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .missing_reads_as_text()
            .rows_fails(ClientError::Io("the record went away".into())),
    );
    let (reply, _) = app.page("gamma").await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["gamma"],
    );
}

/// A profile id that differs from the file's only in letter case is the same
/// profile, answered as the file spells it. `fe/briefs/api-contract.md` names
/// no letter-case rule for these routes; the rule they keep is the pool's own
/// (`instance_profiles::parse`, and the bff's `own_profile`): one id is one
/// profile in any letter case, spelled as the first section spells it, the same
/// rule the model profile page's contract states ("matched case-insensitively",
/// "id as the file spells it"). So the bff's own layer answers the file's
/// spelling and one hash for one profile (IP4c review N5).
#[tokio::test]
async fn a_profile_id_in_another_letter_case_is_the_profile_as_the_file_spells_it() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .used(&[("default", Some("alpha"))]),
    );
    let (reply, _) = app.page("ALPHA").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert_eq!(
        without_revision(&doc),
        json!({
            "id": "alpha",
            "name": "alpha",
            "server": "default",
            "models": [
                { "id": "alpha1", "enabled": true, "keys": 2, "values": { "device": "cuda0", "n-gpu-layers": "99" } },
                { "id": "alpha2", "enabled": true, "keys": 0, "values": {} }
            ],
            "usedBy": ["default"]
        }),
        "the id and the entries as the file spells them: {}",
        reply.body
    );
    let (same, _) = app.page("alpha").await;
    assert_eq!(
        reply.revision(),
        same.revision(),
        "one profile is one hash, asked in any letter case"
    );
}

// ── 86a: the page's model rows carry their values (brief 86) ──────────────

/// The row of `model` in a page answer's `models`.
fn model_row(doc: &Value, model: &str) -> Value {
    doc["models"]
        .as_array()
        .expect("models is an array")
        .iter()
        .find(|row| row["id"] == model)
        .cloned()
        .unwrap_or_else(|| panic!("no row for {model} in {doc}"))
}

/// 86.1: each `models` row of the page carries `values`, the same map the
/// entry route answers for that entry.
#[tokio::test]
async fn s86a_1_the_page_row_values_are_the_entry_route_values() {
    let app = app_for(Fixture::default().with_pool());
    let (page, _) = app.page("alpha").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    for model in ["alpha1", "alpha2"] {
        let (entry, _) = app.entry("alpha", model).await;
        assert_eq!(entry.status, StatusCode::OK, "{}", entry.body);
        assert_eq!(
            model_row(&page.json(), model)["values"],
            entry.json()["values"],
            "the row of {model} carries the entry route's values: {}",
            page.body
        );
    }
}

/// 86.1: an entry with no keys has `"values": {}` on its row, not no field.
#[tokio::test]
async fn s86a_1_an_entry_without_keys_has_empty_row_values() {
    let app = app_for(Fixture::default().with_pool());
    let (page, _) = app.page("alpha").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert_eq!(
        model_row(&page.json(), "alpha2")["values"],
        json!({}),
        "{}",
        page.body
    );
}

/// 86.1: a row's `values` hides the name keys the entry route hides
/// (`display-name` here), and keeps the placement key beside them.
#[tokio::test]
async fn s86a_1_the_page_row_values_hide_the_name_keys() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool_text(
        &[("alpha", "default")],
        &[(
            "alpha",
            "alpha1",
            &[("display-name", "Alpha tuned"), ("device", "cuda0")],
        )],
    );
    let app = app_for(fixture);
    let (page, _) = app.page("alpha").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert_eq!(
        model_row(&page.json(), "alpha1")["values"],
        json!({ "device": "cuda0" }),
        "{}",
        page.body
    );
}

/// 86.2 (STEP 31 slice 3): `keys` counts the placement keys only. `same-as` and
/// `display-name` are not keys the user sets, so an entry holding only them
/// counts 0 and the page says llama.cpp's defaults.
#[tokio::test]
async fn s86a_2_the_row_keys_do_not_count_the_shadow_name_keys() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool_text(
        &[("alpha", "default")],
        &[(
            "alpha",
            "alpha1",
            &[("display-name", "Alpha tuned"), ("device", "cuda0")],
        )],
    );
    let app = app_for(fixture);
    let (page, _) = app.page("alpha").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert_eq!(
        model_row(&page.json(), "alpha1")["keys"],
        json!(1),
        "{}",
        page.body
    );
}

/// 86.3: the list route's rows carry no `values`: `models` stays the ids.
#[tokio::test]
async fn s86a_3_the_list_rows_carry_no_values() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    let row = doc["rows"]
        .as_array()
        .expect("rows is an array")
        .iter()
        .find(|row| row["id"] == "alpha")
        .expect("the alpha row");
    assert!(row.get("values").is_none(), "{}", reply.body);
    assert_eq!(row["models"], json!(["alpha1", "alpha2"]), "{}", reply.body);
}

// ── The profile create ───────────────────────────────────────────────────

/// `POST /api/profiles/instance` `{"id", "server"}` answers 201 `{"id"}`: no
/// instance runs the new profile, so the create answers no affected answer.
#[tokio::test]
async fn the_create_answers_201_with_the_new_id() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.create(r#"{"id": "gamma", "server": "big"}"#).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": "gamma" }), "{}", reply.body);
    assert_eq!(
        app.actor_of("create-profile gamma big"),
        Some("alice".to_string()),
        "the create is asked as the signed-in user, so the manager checks the group"
    );
    assert!(
        app.pool().contains("[gamma]"),
        "the pool holds the new profile: {}",
        app.pool()
    );
}

/// The name is not one the file can hold: the manager's
/// `instance-profile-bad-id` is 422 `invalid-instance-profile-id`, marking the
/// `id` field.
#[tokio::test]
async fn a_bad_name_is_422_invalid_instance_profile_id_on_the_id_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .create_fails(ClientError::Invalid(Refusal {
                key: "instance-profile-bad-id",
                values: vec!["two words".to_string()],
            })),
    );
    let (reply, _) = app
        .create(r#"{"id": "two words", "server": "default"}"#)
        .await;
    reply.assert_refused("invalid-instance-profile-id", &["two words"], "id");
}

/// A profile of that name is already there: 409 `instance-profile-name-taken`
/// with the taken id as its arg (the string fills `{0}`), marking the `id`
/// field, and nothing is written.
#[tokio::test]
async fn a_taken_name_is_409_instance_profile_name_taken_on_the_id_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .create_fails(ClientError::InstanceProfileExists("alpha".into())),
    );
    let (reply, _) = app.create(r#"{"id": "alpha", "server": "default"}"#).await;
    reply.assert_error_field(
        StatusCode::CONFLICT,
        "instance-profile-name-taken",
        &["alpha"],
        "id",
    );
    assert_eq!(app.pool(), pool(), "a refused create writes no profile");
}

/// The server profile the create names is not on the node: 422
/// `no-server-profile-named`, marking the `server` field.
#[tokio::test]
async fn a_server_profile_the_node_has_not_is_422_on_the_server_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .create_fails(ClientError::NoServerProfile("missing".into())),
    );
    let (reply, _) = app.create(r#"{"id": "gamma", "server": "missing"}"#).await;
    reply.assert_refused("no-server-profile-named", &["missing"], "server");
}

// ── The create as a copy (brief 26 §12 CP.0, ARCHITECTURE.md CP2) ────────

/// CP.0: `POST /api/profiles/instance` `{"id", "from"}` copies the source:
/// the manager's `CopyInstanceProfile` is asked with the source and the new
/// name, as the signed-in user, and the answer is the create's 201 `{"id"}`
/// and nothing else: no instance runs the copy, so it answers no affected
/// answer and asks no create.
#[tokio::test]
async fn the_copy_create_answers_201_with_the_new_id() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.create(r#"{"id": "gamma", "from": "alpha"}"#).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": "gamma" }), "{}", reply.body);
    assert_eq!(
        app.actor_of("copy-instance-profile alpha gamma"),
        Some("alice".to_string()),
        "the copy is asked as the signed-in user, so the manager checks the group"
    );
    app.assert_no_call("create-profile", "a body naming a source asks no create");
}

/// CP.0: `server` and `from` together name two sources: 422
/// `instance-profile-bad-source` with no args, and the manager is asked
/// nothing at all (the form never sends both, and neither verb runs).
#[tokio::test]
async fn a_create_naming_both_sources_is_422_instance_profile_bad_source() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .create(r#"{"id": "gamma", "server": "big", "from": "alpha"}"#)
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    let doc = reply.json();
    assert_eq!(doc["key"], "instance-profile-bad-source", "{}", reply.body);
    assert_eq!(doc["args"], json!([]), "{}", reply.body);
    // The contract leaves the field open: brief 26 CP.0 marks `values`,
    // ARCHITECTURE.md CP.0 names none, and the form shows this refusal in the
    // alert (CP.3), so the field names no control of the form.
    let field = doc["field"].as_str().unwrap_or_default();
    assert!(
        field.is_empty() || field == "values",
        "bad-source marks an unexpected field: {}",
        reply.body
    );
    app.assert_no_call("create-profile", "the pair of sources reaches no create");
    app.assert_no_call(
        "copy-instance-profile",
        "the pair of sources reaches no copy",
    );
}

/// CP.0: the source has no section in the pool: the manager's
/// `NoInstanceProfile` is 422 `no-instance-profile-named` naming it, marking
/// the `from` field (the copy's control, not the 404 the page answers for a
/// profile of that name).
#[tokio::test]
async fn a_copy_of_a_source_the_pool_has_not_is_422_on_the_from_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .copy_fails(ClientError::NoInstanceProfile("gone".into())),
    );
    let (reply, _) = app.create(r#"{"id": "gamma", "from": "gone"}"#).await;
    reply.assert_refused("no-instance-profile-named", &["gone"], "from");
}

/// CP.0: the new name is one the pool has: the copy answers the create's 409
/// `instance-profile-name-taken` naming it, marking the `id` field, and the
/// pool is left as it was.
#[tokio::test]
async fn a_copy_of_a_taken_name_is_409_instance_profile_name_taken_on_the_id_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .copy_fails(ClientError::InstanceProfileExists("beta".into())),
    );
    let (reply, _) = app.create(r#"{"id": "beta", "from": "alpha"}"#).await;
    reply.assert_error_field(
        StatusCode::CONFLICT,
        "instance-profile-name-taken",
        &["beta"],
        "id",
    );
    assert_eq!(app.pool(), pool(), "a refused copy writes no profile");
}

/// CP.0: a `from` that is not text is a body nothing can be made of: refused
/// as malformed, with neither verb asked.
#[tokio::test]
async fn a_copy_source_that_is_not_text_reaches_no_manager() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.create(r#"{"id": "gamma", "from": 7}"#).await;
    reply.assert_malformed();
    app.assert_no_call(
        "create-profile",
        "no create for a body that is not the shape",
    );
    app.assert_no_call(
        "copy-instance-profile",
        "no copy for a body that is not the shape",
    );
}

/// A create body nothing can be made of is refused as a malformed body, with
/// the manager not asked at all.
#[tokio::test]
async fn a_create_body_nothing_can_be_made_of_reaches_no_manager() {
    let app = app_for(Fixture::default().with_pool());
    let cookie = app.sign_in().await;
    let reply = app
        .ask_bytes(
            Method::POST,
            "/api/profiles/instance",
            Some(&cookie),
            "not json at all",
        )
        .await;
    reply.assert_malformed();
    app.assert_no_call("create-profile", "no create for a body that is not JSON");
}

// ── The profile delete ───────────────────────────────────────────────────

/// `DELETE /api/profiles/instance/{p}` answers 204 with no body, asked as the
/// signed-in user, and the profile is gone from the pool.
#[tokio::test]
async fn the_delete_answers_204_and_removes_the_profile() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.delete_profile("beta").await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(reply.body, "", "204 carries no body");
    assert_eq!(
        app.actor_of("delete-profile beta"),
        Some("alice".to_string()),
        "the removal is asked as the signed-in user"
    );
    assert_eq!(
        instance_profiles::parse(&app.pool())
            .into_iter()
            .map(|p| p.id)
            .collect::<Vec<_>>(),
        vec!["alpha"],
        "the profile is gone from the pool"
    );
}

/// An instance runs the profile: 409 `instance-profile-in-use` naming the
/// instance, and the profile stays.
#[tokio::test]
async fn a_profile_an_instance_runs_is_409_in_use_naming_the_instance() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .used(&[("default", Some("alpha"))])
            .remove_profile_fails(ClientError::InstanceProfileInUse(
                "alpha".into(),
                "default".into(),
            )),
    );
    let (reply, _) = app.delete_profile("alpha").await;
    reply.assert_error(
        StatusCode::CONFLICT,
        "instance-profile-in-use",
        &["default"],
    );
    assert!(
        app.pool().contains("[alpha]"),
        "a removal that is refused leaves the profile: {}",
        app.pool()
    );
}

/// A profile that is not there: 404 `no-instance-profile-named`.
#[tokio::test]
async fn the_delete_of_a_profile_that_is_not_there_is_404() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.delete_profile("gamma").await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["gamma"],
    );
}

// ── The server profile switch ────────────────────────────────────────────

/// `PUT /api/profiles/instance/{p}/server` `{"server"}` answers the affected
/// answer exactly, with no revision on the wire: the switch is one set-like
/// change, and it is asked as the signed-in user.
#[tokio::test]
async fn the_server_switch_answers_the_affected_answer() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.set_server("alpha", r#"{"server": "big"}"#).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json(), affected_json(), "{}", reply.body);
    assert_eq!(
        app.actor_of("set-server alpha big"),
        Some("alice".to_string()),
        "the switch is asked as the signed-in user"
    );
    assert!(
        app.pool().contains("ServerProfile = big"),
        "the pool's section names the new server profile: {}",
        app.pool()
    );
}

/// The profile is not in the pool: 404 `no-instance-profile-named`.
#[tokio::test]
async fn the_switch_of_a_profile_that_is_not_there_is_404() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_server_fails(ClientError::NoInstanceProfile("gamma".into())),
    );
    let (reply, _) = app.set_server("gamma", r#"{"server": "big"}"#).await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["gamma"],
    );
}

/// The server profile is not on the node: 422 `no-server-profile-named`,
/// marking the `server` field. An instance the new profile does not fit is no
/// refusal: it is a row of `notConverged`.
#[tokio::test]
async fn the_switch_to_a_server_profile_the_node_has_not_is_422() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_server_fails(ClientError::NoServerProfile("missing".into())),
    );
    let (reply, _) = app.set_server("alpha", r#"{"server": "missing"}"#).await;
    reply.assert_refused("no-server-profile-named", &["missing"], "server");
}

/// A switch body with no `server` in it is refused as a malformed body, with
/// the manager not asked.
#[tokio::test]
async fn a_switch_body_with_no_server_reaches_no_manager() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.set_server("alpha", r#"{"nope": "big"}"#).await;
    reply.assert_malformed();
    app.assert_no_call("set-server", "no switch for a body with no server");
}

/// The switch moves the profile's revision. The page's hash covers the profile's
/// own `[<p>]` section, and the switch writes that section, so a page read
/// before the switch cannot be fed back to a write after it: the page's revision
/// is the guard of every write of the profile, the switch included (IP4c review
/// N4).
#[tokio::test]
async fn the_server_switch_changes_the_pages_revision() {
    let app = app_for(Fixture::default().with_pool());
    let (before, _) = app.page("alpha").await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.body);
    let (reply, _) = app.set_server("alpha", r#"{"server": "big"}"#).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let (after, _) = app.page("alpha").await;
    assert_eq!(after.status, StatusCode::OK, "{}", after.body);
    assert_ne!(
        before.revision(),
        after.revision(),
        "the switch moves the profile's hash: {}\n{}",
        before.body,
        after.body
    );
}

// ── The entry add ────────────────────────────────────────────────────────

/// `POST /api/profiles/instance/{p}/models` `{"model"}` answers 201 with the
/// affected answer, and the pool gains the empty entry.
#[tokio::test]
async fn the_add_answers_201_with_the_affected_answer() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .add_model("alpha", r#"{"model": "gamma", "name": "gamma_box"}"#)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), added_json("gamma_box"), "{}", reply.body);
    assert_eq!(
        app.actor_of("add-model alpha gamma"),
        Some("alice".to_string()),
        "the add is asked as the signed-in user"
    );
    assert!(
        app.pool().contains(&format!("[alpha/{SHADOW}]")),
        "the entry is there for the next read: {}",
        app.pool()
    );
}

/// The model profile is not in the pool: 422 `no-model-profile-named`, marking
/// the `model` field.
#[tokio::test]
async fn an_add_of_a_model_the_pool_has_not_is_422_on_the_model_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .add_fails(ClientError::Invalid(Refusal {
                key: "no-model-profile-named",
                values: vec!["gamma".to_string()],
            })),
    );
    let (reply, _) = app
        .add_model("alpha", r#"{"model": "gamma", "name": "gamma_box"}"#)
        .await;
    reply.assert_refused("no-model-profile-named", &["gamma"], "model");
}

/// STEP 31: the retired `instance-profile-model-listed` is no route's answer.
/// An add never refuses a model the profile already lists (a second Shadow is
/// allowed), so a manager that still says that key is not answered 409.
#[tokio::test]
async fn s31_the_retired_model_listed_key_is_not_a_409() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .add_fails(ClientError::Invalid(Refusal {
                key: "instance-profile-model-listed",
                values: vec!["alpha".to_string(), "alpha1".to_string()],
            })),
    );
    let (reply, _) = app
        .add_model("alpha", r#"{"model": "alpha1", "name": "alpha1"}"#)
        .await;
    assert_ne!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
}

/// The profile is not in the pool: 404 `no-instance-profile-named`.
#[tokio::test]
async fn the_add_to_a_profile_that_is_not_there_is_404() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .add_fails(ClientError::NoInstanceProfile("gamma".into())),
    );
    let (reply, _) = app
        .add_model("gamma", r#"{"model": "alpha1", "name": "gamma_box"}"#)
        .await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["gamma"],
    );
}

// ── The entry add as a copy (PLAN.md step 17, S17c) ──────────────────────

/// S17c 1: `POST /api/profiles/instance/{p}/models` with `fromProfile` and
/// `fromModel` is a copy: the manager's `AddInstanceProfileModelFrom` is asked
/// with the four names, as the signed-in user, and the answer is the add's 201
/// with the affected answer. No plain add.
#[tokio::test]
async fn a_copy_add_answers_201_with_the_affected_answer() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .add_model(
            "alpha",
            r#"{"model": "gamma", "name": "gamma_box", "fromProfile": "alpha", "fromModel": "alpha1"}"#,
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), added_json("gamma_box"), "{}", reply.body);
    assert_eq!(
        app.actor_of("add-model-from alpha gamma alpha alpha1"),
        Some("alice".to_string()),
        "the copy is asked as the signed-in user, with the four names"
    );
    app.assert_no_call("add-model ", "the copy asks no plain add");
}

/// S17c 2: the plain add (no source fields) is unchanged: the manager's
/// `AddInstanceProfileModel` is asked and no copy call.
#[tokio::test]
async fn the_plain_add_asks_no_copy() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .add_model("alpha", r#"{"model": "gamma", "name": "gamma_box"}"#)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    app.assert_no_call("add-model-from", "the plain add asks no copy");
}

/// S17c 3: exactly one of `fromProfile` and `fromModel` present is 400
/// `instance-profile-malformed`, the manager not asked at all.
#[tokio::test]
async fn a_copy_body_naming_one_source_field_is_400_and_reaches_no_manager() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .add_model(
            "alpha",
            r#"{"model": "gamma", "name": "gamma_box", "fromProfile": "alpha"}"#,
        )
        .await;
    reply.assert_error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    let (reply, _) = app
        .add_model(
            "alpha",
            r#"{"model": "gamma", "name": "gamma_box", "fromModel": "alpha1"}"#,
        )
        .await;
    reply.assert_error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    app.assert_asked_nothing("a one-sided source body");
}

/// S17c 3: a source field that is not text is the same 400, the manager not
/// asked.
#[tokio::test]
async fn a_copy_source_field_that_is_not_text_is_400_and_reaches_no_manager() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .add_model(
            "alpha",
            r#"{"model": "gamma", "name": "gamma_box", "fromProfile": 7, "fromModel": "alpha1"}"#,
        )
        .await;
    reply.assert_error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    app.assert_asked_nothing("a source field that is not text");
}

/// S17c 4: the source profile the pool has no section for is 422
/// `no-instance-profile-named` naming it, marking the `from` field, as the
/// create's copy refusal does.
#[tokio::test]
async fn a_copy_of_a_source_profile_the_pool_has_not_is_422_on_the_from_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .add_from_fails(ClientError::NoInstanceProfile("gone".into())),
    );
    let (reply, _) = app
        .add_model(
            "alpha",
            r#"{"model": "gamma", "name": "gamma_box", "fromProfile": "gone", "fromModel": "alpha1"}"#,
        )
        .await;
    reply.assert_refused("no-instance-profile-named", &["gone"], "from");
}

/// S17c 5: the source entry the pool has no section for is 422
/// `no-instance-profile-model` with the manager's args, marking the `from`
/// field (the entry's 404 is not what the copy's source answers).
#[tokio::test]
async fn a_copy_of_a_source_entry_the_pool_has_not_is_422_on_the_from_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .add_from_fails(ClientError::Invalid(Refusal {
                key: "no-instance-profile-model",
                values: vec!["alpha".to_string(), "ghost".to_string()],
            })),
    );
    let (reply, _) = app
        .add_model(
            "alpha",
            r#"{"model": "gamma", "name": "gamma_box", "fromProfile": "alpha", "fromModel": "ghost"}"#,
        )
        .await;
    reply.assert_refused("no-instance-profile-model", &["alpha", "ghost"], "from");
}

/// S17c 6: a check key's refusal keeps its own status and `field` from
/// `refused_of`, not the `from` marking: `model-profile-device-outside` is 422
/// with the manager's args, marking its entry key (the refusal's third value).
#[tokio::test]
async fn a_copy_refused_by_a_check_key_keeps_its_own_status_and_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .add_from_fails(ClientError::Invalid(Refusal {
                key: "model-profile-device-outside",
                values: vec![
                    "some-model".to_string(),
                    "some-instance".to_string(),
                    "device".to_string(),
                    "CXZ".to_string(),
                ],
            })),
    );
    let (reply, _) = app
        .add_model(
            "alpha",
            r#"{"model": "gamma", "name": "gamma_box", "fromProfile": "alpha", "fromModel": "alpha1"}"#,
        )
        .await;
    reply.assert_error_field(
        StatusCode::UNPROCESSABLE_ENTITY,
        "model-profile-device-outside",
        &["some-model", "some-instance", "device", "CXZ"],
        "device",
    );
}

/// S17c round 2 (review defect): the manager's check 1, the missing TARGET,
/// answers `NoInstanceProfile` with the path's id, the same error as the
/// missing source's check 4. The 422 with the `from` marking is the source's:
/// a copy to a profile the pool has not answers the plain add's 404
/// `no-instance-profile-named` for the same missing target, no `field`.
#[tokio::test]
async fn a_copy_to_a_profile_the_pool_has_not_is_404_like_the_plain_add() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .add_from_fails(ClientError::NoInstanceProfile("gamma".into())),
    );
    let (reply, _) = app
        .add_model(
            "gamma",
            r#"{"model": "alpha1", "name": "gamma_box", "fromProfile": "alpha", "fromModel": "alpha1"}"#,
        )
        .await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["gamma"],
    );
}

/// S17c round 2 (day-one guard): both source fields present as `null` read as
/// absent, so the body is the plain add's: 201 with the affected answer and the
/// plain `add-model` asked, as the both-or-neither rule has it.
#[tokio::test]
async fn null_source_fields_read_as_absent_and_ask_the_plain_add() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .add_model(
            "alpha",
            r#"{"model": "gamma", "name": "gamma_box", "fromProfile": null, "fromModel": null}"#,
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), added_json("gamma_box"), "{}", reply.body);
    assert_eq!(
        app.actor_of("add-model alpha gamma"),
        Some("alice".to_string()),
        "the null source fields ask the plain add, as the signed-in user"
    );
    app.assert_no_call("add-model-from", "the null source fields ask no copy");
}

// ── The entry read ───────────────────────────────────────────────────────

/// `GET /api/profiles/instance/{p}/models/{m}` answers `{profile, server,
/// model, values, revision}`: the entry's keys as the file holds them, the
/// profile's server profile, and the same revision the page answers for the
/// profile, both read from the same text. The entry's revision is its own
/// bytes (ARCHITECTURE.md (c)), not the page's whole-profile revision.
#[tokio::test]
async fn the_entry_read_answers_the_entry_and_its_own_revision() {
    let app = app_for(Fixture::default().with_pool());
    let (page, _) = app.page("alpha").await;
    let (reply, _) = app.entry("alpha", "alpha1").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert_hash(&reply.revision(), "the entry's revision");
    assert_eq!(
        without_revision(&doc),
        json!({
            "profile": "alpha",
            "server": "default",
            "model": "alpha1",
            "enabled": true,
            "values": { "device": "cuda0", "n-gpu-layers": "99" }
        }),
        "{}",
        reply.body
    );
    assert_ne!(
        reply.revision(),
        page.revision(),
        "the entry's hash is its own bytes, the page's the whole profile's"
    );
    app.assert_no_call("read ", "the entry comes from GetInstanceProfile's text");
}

/// The profile lists no such entry: 404 `no-instance-profile-model`, the
/// manager's key.
#[tokio::test]
async fn the_read_of_an_entry_the_profile_lists_not_is_404() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .profile_fails(ClientError::Invalid(Refusal {
                key: "no-instance-profile-model",
                values: vec!["alpha".to_string(), "gamma".to_string()],
            })),
    );
    let (reply, _) = app.entry("alpha", "gamma").await;
    reply.assert_key(StatusCode::NOT_FOUND, "no-instance-profile-model");
}

/// The entry of a profile the pool text has no section for, and the instance
/// record cannot be read: the entry is 404 too, on the page's rule. The profile
/// is answered from the text the read gave, before the record is asked (IP4c
/// review N2).
#[tokio::test]
async fn the_entry_of_a_profile_the_pool_has_not_is_404_when_the_record_fails() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .missing_reads_as_text()
            .rows_fails(ClientError::Io("the record went away".into())),
    );
    let (reply, _) = app.entry("gamma", "alpha1").await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["gamma"],
    );
}

// ── The entry save ───────────────────────────────────────────────────────

/// `PUT /api/profiles/instance/{p}/models/{m}` `{"values", "revision"}` answers
/// exactly `{revision, running, notConverged}`: the manager is handed the entry
/// whole, with the pool text the bff just read (the manager's compare guards
/// only its own window), and the answer carries the NEW hash, so a second save
/// needs no re-read.
#[tokio::test]
async fn the_entry_save_answers_the_new_revision_and_the_affected_answer() {
    let app = app_for(Fixture::default().with_pool());
    let cookie = app.sign_in().await;
    let entry = app
        .get("/api/profiles/instance/alpha/models/alpha1", Some(&cookie))
        .await;
    assert_eq!(entry.status, StatusCode::OK, "read first: {}", entry.body);
    let sent = entry.revision();
    let before = app.pool();
    let reply = app
        .ask_json(
            Method::PUT,
            "/api/profiles/instance/alpha/models/alpha1",
            Some(&cookie),
            &json!({
                "values": { "device": "cuda1", "n-gpu-layers": "9" },
                "revision": sent
            })
            .to_string(),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert_eq!(
        doc.get("running").map(|v| v.is_array()),
        Some(true),
        "`running` is a list: {}",
        reply.body
    );
    let written = reply.revision();
    assert_hash(&written, "the revision the save answers");
    assert_ne!(written, sent, "the save answers the NEW hash");
    assert_eq!(
        doc,
        json!({
            "revision": written,
            "running": ["default", "two"],
            "notConverged": [
                { "instance": "two", "key": "over-memory", "args": ["alpha1", "2"] }
            ]
        }),
        "{}",
        reply.body
    );
    let (profile, model, mut values, revision) = app.last_save();
    assert_eq!(profile, "alpha", "the save's profile");
    assert_eq!(model, "alpha1", "the save's model");
    values.sort();
    assert_eq!(
        values,
        vec![
            ("device".to_string(), "cuda1".to_string()),
            ("n-gpu-layers".to_string(), "9".to_string())
        ],
        "the entry whole, as the page sent it"
    );
    assert_eq!(
        revision, before,
        "the manager is handed the pool text the bff read, not the hash"
    );
    let (again, _) = app.entry("alpha", "alpha1").await;
    assert_eq!(
        again.revision(),
        written,
        "a second save needs no re-read: the hash the save answers is the new one"
    );
}

/// A save whose revision is not the pool's own hash is 409 `stale-revision`,
/// read again, and no write is asked.
#[tokio::test]
async fn a_stale_revision_is_409_and_asks_no_write() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({
                "values": { "device": "cuda1" },
                "revision": "0000000000000000000000000000000000000000000000000000000000000000"
            }),
        )
        .await;
    reply.assert_error(StatusCode::CONFLICT, "stale-revision", &[]);
    app.assert_no_call("set-entry", "a stale edit writes nothing");
    assert_eq!(
        app.pool(),
        pool(),
        "a stale edit writes nothing to the pool"
    );
}

/// The save goes to a profile the pool has no section for, and the revision is
/// one no text hashes to: the answer is 404, the profile named, as the page of
/// that profile answers. The profile is looked up before the revision is
/// compared, so a missing profile stays missing whatever revision is sent: the
/// revision guards a write to a profile there IS one (IP4c review N1).
#[tokio::test]
async fn saving_an_entry_of_a_profile_the_pool_has_not_is_404_with_a_stale_revision() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .save_entry(
            "gamma",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": STALE }),
        )
        .await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["gamma"],
    );
    app.assert_no_call(
        "set-entry",
        "a save to a profile that is not there writes nothing",
    );
}

/// The save goes to an entry the profile lists no section for, and the revision
/// is a stale one: 404 `no-instance-profile-model`, naming the profile and the
/// model, as the read of the same missing entry answers. The entry is looked up
/// in the text the bff read, before the revision is compared (IP4c review N1).
#[tokio::test]
async fn saving_an_entry_the_profile_lists_not_is_404_with_a_stale_revision() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .save_entry(
            "alpha",
            "gamma1",
            &json!({ "values": { "device": "cuda1" }, "revision": STALE }),
        )
        .await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-model",
        &["alpha", "gamma1"],
    );
    app.assert_no_call(
        "set-entry",
        "a save to an entry that is not there writes nothing",
    );
}

/// The hash the save answers is the hash of the text the manager holds AFTER the
/// write: the page read of the profile answers exactly the revision the save
/// answered, and that revision feeds the next save. The bff's hash is taken over
/// the profile's own sections of the text the write left, not of the text the
/// bff computed (IP4c review N3).
#[tokio::test]
async fn the_entry_after_a_save_answers_the_revision_the_save_answered() {
    let app = app_for(Fixture::default().with_pool());
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (saved, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({
                "values": { "device": "cuda7", "n-gpu-layers": "7" },
                "revision": entry.revision()
            }),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let written = saved.revision();
    assert_hash(&written, "the revision the save answers");
    let (next, _) = app.entry("alpha", "alpha1").await;
    assert_eq!(next.status, StatusCode::OK, "{}", next.body);
    assert_eq!(
        next.revision(),
        written,
        "the entry hashes the text the write left: {}",
        app.pool()
    );
    let (again, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda8" }, "revision": next.revision() }),
        )
        .await;
    assert_eq!(
        again.status,
        StatusCode::OK,
        "the page's revision feeds the next save: {}",
        again.body
    );
}

/// The pool's text moved between the bff's read and its write: the manager's
/// own compare is 409 `stale-revision` too.
#[tokio::test]
async fn a_pool_that_moved_under_the_save_is_409_stale_revision() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Changed),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_error(StatusCode::CONFLICT, "stale-revision", &[]);
}

/// An edit of another profile leaves a profile's hash alone: the hash is of
/// that profile's own sections, so the entry of `beta` and the page of `beta`
/// answer the same hashes before and after `alpha`'s entry is saved.
#[tokio::test]
async fn an_edit_of_another_profile_leaves_the_hash_alone() {
    let app = app_for(Fixture::default().with_pool());
    let cookie = app.sign_in().await;
    let beta_entry = app
        .get("/api/profiles/instance/beta/models/beta1", Some(&cookie))
        .await;
    assert_eq!(
        beta_entry.status,
        StatusCode::OK,
        "beta's entry reads: {}",
        beta_entry.body
    );
    let beta_page = app.get("/api/profiles/instance/beta", Some(&cookie)).await;
    let before = beta_entry.revision();
    let beta_page_before = beta_page.revision();
    assert_hash(&before, "beta's revision");
    assert_ne!(
        beta_page.revision(),
        before,
        "the page's revision is the whole profile's, the entry's its own bytes"
    );
    let alpha_entry = app
        .get("/api/profiles/instance/alpha/models/alpha1", Some(&cookie))
        .await;
    let alpha_before = alpha_entry.revision();
    let saved = app
        .ask_json(
            Method::PUT,
            "/api/profiles/instance/alpha/models/alpha1",
            Some(&cookie),
            &json!({
                "values": { "device": "cuda1", "n-gpu-layers": "9" },
                "revision": alpha_before
            })
            .to_string(),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "alpha saved: {}", saved.body);
    let (page, _) = app.page("beta").await;
    assert_eq!(
        page.revision(),
        beta_page_before,
        "beta's page hash is untouched by an edit of alpha: {} -> {}",
        beta_page_before,
        page.revision()
    );
    let (entry, _) = app.entry("beta", "beta1").await;
    assert_eq!(entry.revision(), before, "and beta's entry's with it");
    assert_ne!(
        saved.revision(),
        alpha_before,
        "alpha's own hash moved: {}",
        saved.body
    );
    let (alpha_entry_after, _) = app.entry("alpha", "alpha1").await;
    assert_eq!(
        alpha_entry_after.revision(),
        saved.revision(),
        "and the entry read sees the new one"
    );
}

/// The profile lists no such entry: 404 `no-instance-profile-model`.
#[tokio::test]
async fn the_save_of_an_entry_the_profile_lists_not_is_404() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Invalid(Refusal {
                key: "no-instance-profile-model",
                values: vec!["alpha".to_string(), "gamma".to_string()],
            })),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "gamma",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_key(StatusCode::NOT_FOUND, "no-instance-profile-model");
}

/// A key of the model itself is no entry key: 422 `model-profile-stay-key`,
/// naming the key and marking its field.
#[tokio::test]
async fn a_key_of_the_model_itself_is_422_model_profile_stay_key() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Invalid(Refusal {
                key: "model-profile-stay-key",
                values: vec!["model".to_string()],
            })),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "model": "/models/x.gguf" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_refused("model-profile-stay-key", &["model"], "model");
}

/// DV2's leftover: the entry save's `model-profile-device-outside` refusal marks
/// the `device` field. The manager's values are `[model, instance profile,
/// entry key, device value]` and the entry key is always `device`, so the field
/// is the third value, not the first (the model's label).
#[tokio::test]
async fn dv2_the_device_outside_refusal_marks_the_device_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Invalid(Refusal {
                key: "model-profile-device-outside",
                values: vec![
                    "some-model".to_string(),
                    "some-instance".to_string(),
                    "device".to_string(),
                    "CXZ".to_string(),
                ],
            })),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "CXZ" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_refused(
        "model-profile-device-outside",
        &["some-model", "some-instance", "device", "CXZ"],
        "device",
    );
}

/// A value the entry checks refuse reaches the page as the manager's own 422:
/// the key and the args are the manager's, the status says a check refused it.
#[tokio::test]
async fn a_value_the_manager_refuses_is_422_with_its_own_key() {
    for (key, values) in [
        (
            "not-whole-number-in-range",
            vec!["n-gpu-layers", "9000", "0", "1024"],
        ),
        ("tensor-split-format", vec!["1,2,3,4,5,6,7,8,9,0,11"]),
        ("override-no-device", vec!["0=1", "*"]),
        (
            "not-one-of",
            vec!["moe-layer_freq", "sometimes", "always, never"],
        ),
    ] {
        let app = app_for(
            Fixture::default()
                .with_pool()
                .set_entry_fails(ClientError::Invalid(Refusal {
                    key,
                    values: values.iter().map(|v| v.to_string()).collect(),
                })),
        );
        let (entry, _) = app.entry("alpha", "alpha1").await;
        let (reply, _) = app
            .save_entry(
                "alpha",
                "alpha1",
                &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
            )
            .await;
        reply.assert_key(StatusCode::UNPROCESSABLE_ENTITY, key);
    }
}

/// A body that carries no revision is 422 `model-profiles-malformed`, and the
/// manager is asked to write nothing.
#[tokio::test]
async fn a_save_with_no_revision_is_422_malformed_and_writes_nothing() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" } }),
        )
        .await;
    reply.assert_error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "model-profiles-malformed",
        &[],
    );
    app.assert_no_call("set-entry", "no write for a body with no revision");
    assert_eq!(app.pool(), pool(), "a body with no revision writes nothing");
}

/// A save body nothing can be made of is refused as a malformed body, with the
/// manager asked to write nothing.
#[tokio::test]
async fn a_save_body_nothing_can_be_made_of_writes_nothing() {
    let app = app_for(Fixture::default().with_pool());
    let cookie = app.sign_in().await;
    let reply = app
        .ask_bytes(
            Method::PUT,
            "/api/profiles/instance/alpha/models/alpha1",
            Some(&cookie),
            "not json at all",
        )
        .await;
    reply.assert_malformed();
    app.assert_no_call("set-entry", "no write for bytes that are not JSON");
}

// ── The entry delete ─────────────────────────────────────────────────────

/// `DELETE /api/profiles/instance/{p}/models/{m}` answers the affected answer,
/// asked as the signed-in user, and the pool loses the entry.
#[tokio::test]
async fn the_entry_delete_answers_the_affected_answer() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.delete_entry("alpha", "alpha1").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json(), affected_json(), "{}", reply.body);
    assert_eq!(
        app.actor_of("remove-model alpha alpha1"),
        Some("alice".to_string()),
        "the entry removal is asked as the signed-in user"
    );
    let (page, _) = app.page("alpha").await;
    assert_eq!(
        page.json()["models"],
        json!([{ "id": "alpha2", "enabled": true, "keys": 0, "values": {} }]),
        "the entry is gone from the page: {}",
        page.body
    );
}

/// The profile lists no such entry: 404 `no-instance-profile-model`.
#[tokio::test]
async fn the_delete_of_an_entry_the_profile_lists_not_is_404() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .remove_entry_fails(ClientError::Invalid(Refusal {
                key: "no-instance-profile-model",
                values: vec!["alpha".to_string(), "gamma".to_string()],
            })),
    );
    let (reply, _) = app.delete_entry("alpha", "gamma").await;
    reply.assert_key(StatusCode::NOT_FOUND, "no-instance-profile-model");
    assert!(
        app.pool().contains("[alpha/alpha1]"),
        "a refused removal leaves the entries: {}",
        app.pool()
    );
}

// ── V1bc: the rename and the create by name ──────────────────────────────

/// The id the fake manager draws for a create by name.
const DRAWN: &str = "0a1b2c3d";

/// V1bc: `PUT /api/profiles/instance/{p}/name` `{"name": <text>}` answers 204
/// with no body, and the rename is asked as the signed-in user.
#[tokio::test]
async fn v1bc_a_rename_answers_204_as_the_signed_in_user() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let reply = app
        .ask_json(
            Method::PUT,
            "/api/profiles/instance/alpha/name",
            Some(&cookie),
            r#"{"name": "Alpha box"}"#,
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(reply.body, "", "204 carries no body");
    assert_eq!(
        app.actor_of("rename-profile alpha Alpha box"),
        Some("alice".to_string())
    );
}

/// V1bc: a rename body that is not exactly `{"name": <text>}` is 400
/// `instance-profile-malformed`, and the manager is not asked.
#[tokio::test]
async fn v1bc_a_rename_body_that_is_not_a_name_is_400_and_asks_nothing() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let before = app.calls().len();
    for body in [
        r#"{}"#,
        r#"{"name": 5}"#,
        r#"{"name": null}"#,
        r#"{"name": "Alpha box", "id": "alpha"}"#,
        r#"{"Name": "Alpha box"}"#,
    ] {
        app.ask_json(
            Method::PUT,
            "/api/profiles/instance/alpha/name",
            Some(&cookie),
            body,
        )
        .await
        .assert_error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    }
    assert_eq!(
        app.calls().len(),
        before,
        "a malformed rename asked the manager"
    );
}

/// V1bc: a rename of a profile the pool does not hold is 404
/// `no-instance-profile-named` naming it.
#[tokio::test]
async fn v1bc_a_rename_of_a_profile_the_pool_lacks_is_404_naming_it() {
    let app = app_for(Fixture {
        rename: Err(ClientError::NoInstanceProfile("ghost".to_string())),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    app.ask_json(
        Method::PUT,
        "/api/profiles/instance/ghost/name",
        Some(&cookie),
        r#"{"name": "Ghost box"}"#,
    )
    .await
    .assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["ghost"],
    );
}

/// V1bc: `POST /api/profiles/instance` `{"name", "server"}` with no `id` is the
/// named create: 201 with the id the manager drew.
#[tokio::test]
async fn v1bc_a_create_by_name_answers_201_with_the_drawn_id() {
    let app = app_for(Fixture::default());
    let (reply, _) = app
        .create(r#"{"name": "Gamma box", "server": "default"}"#)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": DRAWN }), "{}", reply.body);
    assert_eq!(
        app.actor_of("create-named Gamma box server=default from="),
        Some("alice".to_string())
    );
}

/// V1bc: a named create with `from` copies the instance profile it names.
#[tokio::test]
async fn v1bc_a_create_by_name_with_from_copies_the_source() {
    let app = app_for(Fixture::default());
    let (reply, _) = app
        .create(r#"{"name": "Gamma box", "from": "alpha"}"#)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": DRAWN }), "{}", reply.body);
    assert_eq!(
        app.actor_of("create-named Gamma box server= from=alpha"),
        Some("alice".to_string())
    );
}

/// V1bc: a create with both `id` and `name`, or with neither, is 400
/// `instance-profile-malformed` and reaches no create.
#[tokio::test]
async fn v1bc_a_create_with_both_or_neither_of_id_and_name_is_400_and_asks_nothing() {
    let app = app_for(Fixture::default());
    for body in [
        r#"{"id": "gamma", "name": "Gamma box", "server": "default"}"#,
        r#"{"server": "default"}"#,
    ] {
        let (reply, _) = app.create(body).await;
        reply.assert_error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    }
    app.assert_no_call("create-profile", "a malformed create reached the manager");
    app.assert_no_call("create-named", "a malformed create reached the manager");
}

// ── V1bc: the name refusals of the rename and the named create ───────────

/// V1bc: a name another profile holds is 409 `profile-name-taken` with its
/// args and the `name` field, on the rename and on the named create.
#[tokio::test]
async fn v1bc_a_taken_name_is_409_with_the_name_field_on_rename_and_create() {
    let refusal = || Refusal {
        key: "profile-name-taken",
        values: vec!["Gamma box".to_string()],
    };
    for (fixture, method, uri, body) in [
        (
            Fixture {
                rename: Err(ClientError::Invalid(refusal())),
                ..Fixture::default()
            },
            Method::PUT,
            "/api/profiles/instance/alpha/name",
            r#"{"name": "Gamma box"}"#,
        ),
        (
            Fixture {
                create_named: Err(ClientError::Invalid(refusal())),
                ..Fixture::default()
            },
            Method::POST,
            "/api/profiles/instance",
            r#"{"name": "Gamma box", "server": "default"}"#,
        ),
    ] {
        let app = app_for(fixture);
        let cookie = app.sign_in().await;
        let reply = app.ask_json(method, uri, Some(&cookie), body).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{uri}: {}", reply.body);
        assert_eq!(
            reply.json(),
            json!({"key": "profile-name-taken", "args": ["Gamma box"], "field": "name"}),
            "{uri}: {}",
            reply.body
        );
    }
}

/// V1bc: a name the rules refuse is 422 `profile-bad-name` with the `name`
/// field, on the rename and on the named create.
#[tokio::test]
async fn v1bc_a_bad_name_is_422_with_the_name_field_on_rename_and_create() {
    let refusal = || Refusal {
        key: "profile-bad-name",
        values: vec!["a\tb".to_string()],
    };
    for (fixture, method, uri, body) in [
        (
            Fixture {
                rename: Err(ClientError::Invalid(refusal())),
                ..Fixture::default()
            },
            Method::PUT,
            "/api/profiles/instance/alpha/name",
            r#"{"name": "a b"}"#,
        ),
        (
            Fixture {
                create_named: Err(ClientError::Invalid(refusal())),
                ..Fixture::default()
            },
            Method::POST,
            "/api/profiles/instance",
            r#"{"name": "a b", "server": "default"}"#,
        ),
    ] {
        let app = app_for(fixture);
        let cookie = app.sign_in().await;
        let reply = app.ask_json(method, uri, Some(&cookie), body).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{uri}: {}",
            reply.body
        );
        assert_eq!(
            reply.json(),
            json!({"key": "profile-bad-name", "args": ["a\tb"], "field": "name"}),
            "{uri}: {}",
            reply.body
        );
    }
}

/// V1bc: a rename body that is not JSON, and a named create whose name is
/// `null`, are 400 `instance-profile-malformed`, and the manager is not asked.
#[tokio::test]
async fn v1bc_a_name_body_that_is_not_json_or_has_a_null_name_is_400() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let before = app.calls().len();
    app.ask_json(
        Method::PUT,
        "/api/profiles/instance/alpha/name",
        Some(&cookie),
        "not json",
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    let (reply, _) = app.create(r#"{"name": null, "server": "default"}"#).await;
    reply.assert_error(StatusCode::BAD_REQUEST, "instance-profile-malformed", &[]);
    assert_eq!(
        app.calls().len(),
        before,
        "a malformed body asked the manager"
    );
}

// ── V2d: a name key never answers as an entry value ──────────────────────

/// V2d: the entry's `values` holds no name key (`is_name_key`, any letter case);
/// the placement key beside them stays.
#[tokio::test]
async fn v2d_an_entry_values_hold_no_name_key() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool_text(
        &[("alpha", "default")],
        &[(
            "alpha",
            "alpha1",
            &[
                ("DISPLAY-NAME", "Alpha tuned"),
                ("name", "Old"),
                ("ServerProfile", "default"),
                ("InstanceProfile", "alpha"),
                ("device", "cuda0"),
            ],
        )],
    );
    let app = app_for(fixture);
    let (reply, _) = app.entry("alpha", "alpha1").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json()["values"],
        json!({ "device": "cuda0" }),
        "{}",
        reply.body
    );
}

/// Defect 19d (the instance side): two entries of one instance profile open at
/// once. Entry `alpha1` is saved; entry `alpha2`, which nobody changed, is then
/// saved with the revision its page read before that save. Its own entry did not
/// change, so the save should be 200 with both entries' edits in the pool. The
/// entry's revision covers its own bytes only (ARCHITECTURE.md (c)), so today's
/// whole-profile revision answers 409 `stale-revision` before any write is asked.
#[tokio::test]
async fn defect19d_sibling_entry_saved_after_another_entry_of_its_profile_is_applied() {
    let app = app_for(Fixture::default().with_pool());
    let (alpha1_read, _) = app.entry("alpha", "alpha1").await;
    let (alpha2_read, _) = app.entry("alpha", "alpha2").await;
    let before = alpha2_read.revision();

    let (first, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": alpha1_read.revision() }),
        )
        .await;
    assert_eq!(first.status, StatusCode::OK, "alpha1 saved: {}", first.body);

    let (second, _) = app
        .save_entry(
            "alpha",
            "alpha2",
            &json!({ "values": { "n-gpu-layers": "9" }, "revision": before }),
        )
        .await;
    assert_eq!(
        second.status,
        StatusCode::OK,
        "alpha2 is unchanged, so its save is applied on top of alpha1's: {} (calls {:?})",
        second.body,
        app.calls()
    );
    let pool = app.pool();
    assert!(
        pool.contains("device = cuda1"),
        "alpha1's edit kept: {pool}"
    );
    assert!(
        pool.contains("n-gpu-layers = 9"),
        "alpha2's edit applied: {pool}"
    );
}

/// Defect 19d (B2, ARCHITECTURE.md "(c) A revision per instance profile
/// entry"): an entry's revision covers its own bytes only, so a sibling entry's
/// save leaves it alone. Today the revision hashes the whole profile, so the
/// sibling's revision moves.
#[tokio::test]
async fn defect19d_b2_1_an_entry_revision_is_unchanged_by_a_sibling_save() {
    let app = app_for(Fixture::default().with_pool());
    let (alpha1, _) = app.entry("alpha", "alpha1").await;
    let (alpha2, _) = app.entry("alpha", "alpha2").await;
    let before = alpha2.revision();
    let (saved, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": alpha1.revision() }),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "alpha1 saved: {}", saved.body);
    let (after, _) = app.entry("alpha", "alpha2").await;
    assert_eq!(
        after.revision(),
        before,
        "alpha2's revision is its own bytes: alpha1's save leaves it: {}",
        app.pool()
    );
}

/// Defect 19d (B2 (c)): a server profile switch of the entry's profile leaves
/// the entry's revision alone: the server is not one of the entry's bytes.
#[tokio::test]
async fn defect19d_b2_2_an_entry_revision_is_unchanged_by_a_server_switch() {
    let app = app_for(Fixture::default().with_pool());
    let (before, _) = app.entry("alpha", "alpha1").await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.body);
    let (switched, _) = app.set_server("alpha", r#"{"server": "big"}"#).await;
    assert_eq!(switched.status, StatusCode::OK, "{}", switched.body);
    let (after, _) = app.entry("alpha", "alpha1").await;
    assert_eq!(
        after.revision(),
        before.revision(),
        "the entry's revision does not move with its profile's server: {}",
        after.body
    );
}

/// Defect 19d (B2 (c)): an edit of the entry's own keys moves its revision, so
/// a page saved over the old one is refused. This pins the other half of (c).
#[tokio::test]
async fn defect19d_b2_3_an_entry_revision_changes_with_its_own_keys() {
    let app = app_for(Fixture::default().with_pool());
    let (before, _) = app.entry("alpha", "alpha1").await;
    let (saved, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": before.revision() }),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "saved: {}", saved.body);
    assert_ne!(
        saved.revision(),
        before.revision(),
        "the entry's own edit moves its revision: {}",
        saved.body
    );
}

/// Defect 19d (B2, the retry of ARCHITECTURE.md (b) on the entry save): one
/// `Changed` from the manager, the entry itself unchanged, is retried once and
/// the save is 200, the manager asked twice.
#[tokio::test]
async fn defect19d_b2_4_one_changed_with_the_own_entry_unchanged_is_retried_to_200() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed), Ok(affected())])
            .pool_moves_on_changed(with_sibling_moved(&pool())),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "the own entry did not change: the save is retried on the fresh text: {} (calls {:?})",
        reply.body,
        app.calls()
    );
    let asked = app
        .calls()
        .iter()
        .filter(|call| call.starts_with("set-entry "))
        .count();
    assert_eq!(asked, 2, "one retry: two writes asked: {:?}", app.calls());
    assert!(
        app.pool().contains("device = cuda1"),
        "the retried edit landed: {}",
        app.pool()
    );
    assert!(
        app.pool().contains("n-gpu-layers = 5"),
        "the retry sends the fresh text: the sibling's change is kept: {}",
        app.pool()
    );
}

/// Defect 19d (B2 (b)): a second `Changed` after the one retry is 409
/// `stale-revision`, and the manager was asked twice.
#[tokio::test]
async fn defect19d_b2_5_a_second_changed_is_409_after_one_retry() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed), Err(ClientError::Changed)]),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_error(StatusCode::CONFLICT, "stale-revision", &[]);
    let asked = app
        .calls()
        .iter()
        .filter(|call| call.starts_with("set-entry "))
        .count();
    assert_eq!(asked, 2, "one retry, then 409: {:?}", app.calls());
}

/// Defect 19d (B2): the 200 of a retried entry save answers the revision the
/// next GET of that entry answers, so the page's next save is current.
#[tokio::test]
async fn defect19d_b2_6_the_retried_save_answers_the_revision_the_next_get_answers() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed), Ok(affected())])
            .pool_moves_on_changed(with_sibling_moved(&pool())),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (saved, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "retried: {}", saved.body);
    let (next, _) = app.entry("alpha", "alpha1").await;
    assert_eq!(
        saved.revision(),
        next.revision(),
        "the save's answer is the revision of the text it left: {}",
        app.pool()
    );
}

/// Defect 19d (B2 review): `Changed`, then the retry's re-read of the pool
/// answers `Unavailable`. Nothing was written, so the answer is 503
/// `client-unavailable` (as a read that never reached the manager), not the 504
/// a write asked answers: today the failure maps through `write_failure` with
/// the write asked.
#[tokio::test]
async fn defect19d_b2_9_a_retry_read_that_answers_unavailable_is_503_with_nothing_written() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed)])
            .read_fails_after_write(ClientError::Unavailable),
    );
    let before = app.pool();
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
    assert_eq!(app.pool(), before, "nothing was written: {:?}", app.calls());
}

/// Defect 19d (B2e, ARCHITECTURE.md (b)): the own entry changed between the bff's
/// read and the retry's read: the retry's compare is 409 `stale-revision`, one
/// set asked, and the moved text is left as it is.
#[tokio::test]
async fn defect19d_b2e_1_the_own_entry_changed_before_the_retry_is_409_with_one_set() {
    let moved = pool().replacen("device = cuda0", "device = cuda9", 1);
    assert_ne!(moved, pool(), "the fixture holds alpha1's device");
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed)])
            .pool_moves_on_changed(moved.clone()),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_error(StatusCode::CONFLICT, "stale-revision", &[]);
    assert_eq!(app.set_entry_asked(), 1, "one set asked: {:?}", app.calls());
    assert_eq!(app.pool(), moved, "nothing written");
}

/// Defect 19d (B2e): the entry removed before the retry's read: 404
/// `no-instance-profile-model` naming the profile and the model, one set asked.
#[tokio::test]
async fn defect19d_b2e_2_the_entry_removed_before_the_retry_is_404_with_one_set() {
    let moved = drop_section(pool(), "alpha/alpha1");
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed)])
            .pool_moves_on_changed(moved.clone()),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-model",
        &["alpha", "alpha1"],
    );
    assert_eq!(app.set_entry_asked(), 1, "one set asked: {:?}", app.calls());
    assert_eq!(app.pool(), moved, "nothing written");
}

/// Defect 19d (B2e): the profile deleted before the retry's read: 404
/// `no-instance-profile-named` naming the profile, one set asked.
#[tokio::test]
async fn defect19d_b2e_3_the_profile_deleted_before_the_retry_is_404_with_one_set() {
    let moved = drop_section(
        drop_section(drop_section(pool(), "alpha/alpha1"), "alpha/alpha2"),
        "alpha",
    );
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed)])
            .pool_moves_on_changed(moved.clone()),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["alpha"],
    );
    assert_eq!(app.set_entry_asked(), 1, "one set asked: {:?}", app.calls());
    assert_eq!(app.pool(), moved, "nothing written");
}

/// Defect 19d (B2e, the outer write limit): `Changed`, then the retry's re-read
/// runs past the write limit. Nothing was written after the `Changed`, so the
/// answer is 503 `client-unavailable`, not the 504 a write asked answers, one
/// set asked, and the answer comes well before the re-read's delay runs out.
#[tokio::test]
async fn defect19d_b2e_4_the_write_limit_running_out_in_the_retry_read_is_503() {
    let app = app_for_write_timeout(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed)])
            .read_sleeps_after_write(Duration::from_millis(1500)),
        Duration::from_millis(400),
    );
    let before = app.pool();
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let started = Instant::now();
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    let elapsed = started.elapsed();
    reply.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
    assert!(
        elapsed < Duration::from_millis(1500),
        "answered at {elapsed:?}, not after the re-read's delay"
    );
    assert_eq!(app.set_entry_asked(), 1, "one set asked: {:?}", app.calls());
    assert_eq!(app.pool(), before, "nothing written");
}

/// Defect 19d (B2, ARCHITECTURE.md (b): "a save whose answer is already given
/// sends no retry"): the first set is held past the write limit and answers
/// `Changed` afterwards. The client has its 504, so the abandoned save must not
/// send a second set: exactly one set is ever asked. Today the task re-reads and
/// sends a second set after the 504.
#[tokio::test]
async fn defect19d_b2e_5_a_changed_after_the_limit_ran_out_sends_no_second_set() {
    let app = app_for_write_timeout(
        Fixture::default()
            .with_pool()
            .set_entry_answers(vec![Err(ClientError::Changed)])
            .write_delay(Duration::from_millis(600)),
        Duration::from_millis(200),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]);
    // Bounded wait for the abandoned task: it stops early if a second set shows up.
    let deadline = Instant::now() + Duration::from_millis(1500);
    while app.set_entry_asked() < 2 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        app.set_entry_asked(),
        1,
        "the 504 was already answered: no retry is sent after it: {:?}",
        app.calls()
    );
}

// ── STEP 31 slice 3: Shadows on the routes ──────────────────────────────

/// The pool with `alpha` holding `alpha1` and one Shadow of `alpha` named
/// `Alpha tuned` (id [`SHADOW`]), and `beta` holding `beta1`.
fn with_shadow_pool() -> String {
    with_shadow_pool_named("Alpha tuned")
}

/// [`with_shadow_pool`] with the Shadow of `alpha` named `name`.
fn with_shadow_pool_named(name: &str) -> String {
    pool_text(
        &[("alpha", "default"), ("beta", "big")],
        &[
            ("alpha", "alpha1", &[("device", "cuda0")]),
            (
                "alpha",
                SHADOW,
                &[
                    ("same-as", "alpha"),
                    ("display-name", name),
                    ("n-gpu-layers", "5"),
                ],
            ),
            ("beta", "beta1", &[("device", "cuda1")]),
        ],
    )
}

/// STEP 31 3.1 (coordinator, decided): a body with no `name` key adds the
/// Shadow under the model profile's served name (its display name), each
/// character outside the Shadow name charset replaced by `-`, never its id: the
/// served `Gamma served` is `Gamma-served`, in the answer, the manager's ask and
/// the record.
#[tokio::test]
async fn s31_3_1_a_body_with_no_name_takes_the_served_name() {
    let fixture = Fixture::default().names(&[("model", "gamma", "Gamma served")]);
    let app = app_for(fixture.with_pool());
    let (reply, _) = app.add_model("alpha", r#"{"model": "gamma"}"#).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json()["name"], "Gamma-served", "{}", reply.body);
    assert_eq!(
        app.actor_of("add-model alpha gamma Gamma-served"),
        Some("alice".to_string()),
        "the default name is what the manager is asked to give"
    );
    assert!(
        app.pool().contains("display-name = Gamma-served"),
        "the record holds the default name: {}",
        app.pool()
    );
}

/// STEP 31 3.1 (coordinator, decided): a blank `name` (spaces only) is the
/// manager's 422 `invalid-model-profile-id` on the `name` field, and no Shadow
/// is written.
#[tokio::test]
async fn s31_3_1_a_blank_name_is_422_on_the_name_field() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .add_model("alpha", r#"{"model": "gamma", "name": "   "}"#)
        .await;
    reply.assert_refused("invalid-model-profile-id", &["   "], "name");
    assert!(
        !app.pool().contains(&format!("[alpha/{SHADOW}]")),
        "{}",
        app.pool()
    );
}

/// STEP 31 3.1: an empty `name` is the same 422, the manager judging it.
#[tokio::test]
async fn s31_3_1_an_empty_name_is_422_on_the_name_field() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app
        .add_model("alpha", r#"{"model": "gamma", "name": ""}"#)
        .await;
    reply.assert_refused("invalid-model-profile-id", &[""], "name");
}

/// STEP 31 3.1: a name another Shadow of the profile holds, letter case
/// ignored, is 409 `profile-name-taken` on the `name` field, and nothing is
/// written. The name is a valid one (the charset is judged first), differing
/// from the held one only in case.
#[tokio::test]
async fn s31_3_1_a_taken_shadow_name_is_409_on_the_name_field() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool_named("alpha-tuned");
    let app = app_for(fixture);
    let (reply, _) = app
        .add_model("alpha", r#"{"model": "gamma", "name": "ALPHA-TUNED"}"#)
        .await;
    reply.assert_error_field(
        StatusCode::CONFLICT,
        "profile-name-taken",
        &["ALPHA-TUNED"],
        "name",
    );
    assert_eq!(
        app.pool(),
        with_shadow_pool_named("alpha-tuned"),
        "a refused add writes nothing"
    );
}

/// STEP 31 3.1: a name with a space is outside the Shadow name charset, so it
/// is 422 `invalid-model-profile-id` on the `name` field even when another
/// Shadow holds the same spelling: the charset is judged before the taken check,
/// and nothing is written.
#[tokio::test]
async fn s31_3_1_a_name_with_a_space_is_422_before_the_taken_check() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (reply, _) = app
        .add_model("alpha", r#"{"model": "gamma", "name": "Alpha tuned"}"#)
        .await;
    reply.assert_refused("invalid-model-profile-id", &["Alpha tuned"], "name");
    assert_eq!(
        app.pool(),
        with_shadow_pool(),
        "a refused add writes nothing"
    );
}

/// STEP 31 3.3: a Shadow's row carries its `name`, and `shadowOf` names the
/// original by id and by its served name.
#[tokio::test]
async fn s31_3_3_a_shadow_row_carries_its_name_and_shadow_of() {
    let fixture = Fixture::default().names(&[("model", "alpha", "Alpha model")]);
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (page, _) = app.page("alpha").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    let row = model_row(&page.json(), SHADOW);
    assert_eq!(row["name"], "Alpha tuned", "{}", page.body);
    assert_eq!(
        row["shadowOf"],
        json!({ "id": "alpha", "name": "Alpha model" }),
        "{}",
        page.body
    );
}

/// STEP 31 3.3: the entry route answers a Shadow by its own id, with its
/// `name` and `shadowOf`.
#[tokio::test]
async fn s31_3_3_the_entry_route_answers_a_shadow_by_its_id() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (reply, _) = app.entry("alpha", SHADOW).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json()["name"], "Alpha tuned", "{}", reply.body);
    assert_eq!(reply.json()["shadowOf"]["id"], "alpha", "{}", reply.body);
}

/// STEP 31 (coordinator, decided): a model given where an entry is expected
/// resolves to its one Shadow in that profile.
#[tokio::test]
async fn s31_a_model_id_given_for_an_entry_resolves_to_its_one_shadow() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (reply, _) = app.entry("alpha", "alpha").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json()["name"], "Alpha tuned", "{}", reply.body);
}

/// STEP 31 (coordinator, decided): a Shadow's served name, letter case ignored,
/// resolves the same way.
#[tokio::test]
async fn s31_a_shadow_name_given_for_an_entry_resolves_to_it() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (reply, _) = app.entry("alpha", "ALPHA%20TUNED").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json()["name"], "Alpha tuned", "{}", reply.body);
}

/// STEP 31 (coordinator, decided): a model with several Shadows in one profile
/// is not resolved: 409, a key the coder adds (`instance-profile-model-several`,
/// not an existing key), naming the Shadow ids.
#[tokio::test]
async fn s31_a_model_with_two_shadows_in_one_profile_is_409_naming_them() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool_text(
        &[("alpha", "default")],
        &[
            (
                "alpha",
                SHADOW,
                &[("same-as", "alpha"), ("display-name", "Alpha one")],
            ),
            (
                "alpha",
                SHADOW_TWO,
                &[("same-as", "alpha"), ("display-name", "Alpha two")],
            ),
        ],
    );
    let app = app_for(fixture);
    let (reply, _) = app.entry("alpha", "alpha").await;
    reply.assert_error(
        StatusCode::CONFLICT,
        "instance-profile-model-several",
        &[SHADOW, SHADOW_TWO],
    );
}

/// STEP 31 3.3: `GET /api/profiles/instance` keeps `models` as original ids,
/// each once, when a profile holds two Shadows of one model.
#[tokio::test]
async fn s31_3_3_the_list_names_each_original_once() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool_text(
        &[("alpha", "default"), ("gamma", "big")],
        &[
            (
                "gamma",
                SHADOW,
                &[("same-as", "alpha"), ("display-name", "Alpha one")],
            ),
            (
                "gamma",
                SHADOW_TWO,
                &[("same-as", "alpha"), ("display-name", "Alpha two")],
            ),
        ],
    );
    let app = app_for(fixture);
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    let row = doc["rows"]
        .as_array()
        .expect("rows is an array")
        .iter()
        .find(|row| row["id"] == "gamma")
        .expect("the gamma row");
    assert_eq!(row["models"], json!(["alpha"]), "{}", reply.body);
}

/// STEP 31 R2: `PUT .../models/{m}` resolves `m` as the GET does: a Shadow's
/// name, letter case ignored, is that Shadow's entry. The revision is the
/// resolved entry's, and the manager is asked to write the Shadow's id.
#[tokio::test]
async fn s31_r2_a_save_by_a_shadow_name_writes_that_shadow() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (by_id, _) = app.entry("alpha", SHADOW).await;
    assert_eq!(by_id.status, StatusCode::OK, "{}", by_id.body);
    let (reply, _) = app
        .save_entry(
            "alpha",
            "ALPHA%20TUNED",
            &json!({ "values": { "n-gpu-layers": "7" }, "revision": by_id.json()["revision"] }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert!(
        app.calls()
            .iter()
            .any(|c| c == &format!("set-entry alpha {SHADOW}")),
        "the Shadow's id is written: {:?}",
        app.calls()
    );
}

/// STEP 31 R2: `PUT .../models/{m}` with the model of the one Shadow the profile
/// holds writes that Shadow.
#[tokio::test]
async fn s31_r2_a_save_by_the_model_of_one_shadow_writes_that_shadow() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (by_id, _) = app.entry("alpha", SHADOW).await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha",
            &json!({ "values": { "n-gpu-layers": "7" }, "revision": by_id.json()["revision"] }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert!(
        app.calls()
            .iter()
            .any(|c| c == &format!("set-entry alpha {SHADOW}")),
        "the Shadow of the model is written: {:?}",
        app.calls()
    );
}

/// STEP 31 R2: `PUT .../models/{m}` with the model of two Shadows in one profile
/// is 409 `instance-profile-model-several` naming both, before the revision is
/// compared, and asks no write.
#[tokio::test]
async fn s31_r2_a_save_by_a_model_with_two_shadows_is_409_naming_them() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool_text(
        &[("alpha", "default")],
        &[
            (
                "alpha",
                SHADOW,
                &[("same-as", "alpha"), ("display-name", "Alpha one")],
            ),
            (
                "alpha",
                SHADOW_TWO,
                &[("same-as", "alpha"), ("display-name", "Alpha two")],
            ),
        ],
    );
    let app = app_for(fixture);
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha",
            &json!({ "values": { "n-gpu-layers": "7" }, "revision": "0".repeat(64) }),
        )
        .await;
    reply.assert_error(
        StatusCode::CONFLICT,
        "instance-profile-model-several",
        &[SHADOW, SHADOW_TWO],
    );
    app.assert_no_call("set-entry", "a several refusal writes nothing");
}

/// STEP 31 R5: a profile that goes between the list read and its own read is
/// skipped: `GET /api/profiles/instance` answers the rest, 200, and no 5xx.
#[tokio::test]
async fn s31_r5_a_profile_gone_between_the_list_and_its_read_is_skipped() {
    let app = app_for(Fixture::default().with_pool().vanishes("beta"));
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let rows = reply.json()["rows"].clone();
    assert!(
        rows.as_array()
            .is_some_and(|r| r.iter().any(|row| row["id"] == "alpha")),
        "{}",
        reply.body
    );
    assert!(
        !rows.to_string().contains("\"beta\""),
        "the gone profile is not in the rows: {}",
        reply.body
    );
}

// ── 89: the list row counts its Shadows (brief 89) ────────────────────────

/// The row of `id` in a list reply (`rows`), by its id.
fn list_row<'a>(doc: &'a Value, id: &str) -> &'a Value {
    doc["rows"]
        .as_array()
        .expect("rows is an array")
        .iter()
        .find(|row| row["id"] == id)
        .unwrap_or_else(|| panic!("the {id} row in {doc}"))
}

/// 89.1: two Shadows of one model give `models` one original and `shadowCount`
/// two: the count is the entries, the `models` list stays the originals.
#[tokio::test]
async fn s89_1_two_shadows_of_one_model_count_two() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool_text(
        &[("alpha", "default"), ("gamma", "big")],
        &[
            (
                "gamma",
                SHADOW,
                &[("same-as", "alpha"), ("display-name", "Alpha one")],
            ),
            (
                "gamma",
                SHADOW_TWO,
                &[("same-as", "alpha"), ("display-name", "Alpha two")],
            ),
        ],
    );
    let app = app_for(fixture);
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    let row = list_row(&doc, "gamma");
    assert_eq!(row["models"], json!(["alpha"]), "{}", reply.body);
    assert_eq!(row["shadowCount"], json!(2), "{}", reply.body);
}

/// 89.1: a profile whose entries are not Shadows counts one per entry, so the
/// `alpha` pool (two plain entries) counts 2 and `beta` (one) counts 1.
#[tokio::test]
async fn s89_1_plain_entries_count_one_each() {
    let app = app_for(Fixture::default().with_pool());
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert_eq!(
        list_row(&doc, "alpha")["shadowCount"],
        json!(2),
        "{}",
        reply.body
    );
    assert_eq!(
        list_row(&doc, "beta")["shadowCount"],
        json!(1),
        "{}",
        reply.body
    );
}

/// 89.1: a profile with no entries answers `shadowCount` 0, a number and not
/// an absent field, so the page reads "None" from it.
#[tokio::test]
async fn s89_1_a_profile_without_entries_counts_zero() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = pool_text(
        &[("alpha", "default"), ("gamma", "big")],
        &[("alpha", "alpha1", &[("device", "cuda0")])],
    );
    let app = app_for(fixture);
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert_eq!(
        list_row(&doc, "gamma")["shadowCount"],
        json!(0),
        "{}",
        reply.body
    );
}

// ── STEP 34 slice b: renaming a Shadow on the entry save ────────────────

/// s34b_1: `"display-name"` in the save's values is handed to the manager
/// unchanged, beside the other keys, and the save is asked for the Shadow's id.
#[tokio::test]
async fn s34b_1_a_display_name_in_the_save_is_forwarded_to_the_manager() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (entry, _) = app.entry("alpha", SHADOW).await;
    assert_eq!(entry.status, StatusCode::OK, "{}", entry.body);
    let (reply, _) = app
        .save_entry(
            "alpha",
            SHADOW,
            &json!({
                "values": { "display-name": "Alpha renamed", "n-gpu-layers": "7" },
                "revision": entry.revision()
            }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let (profile, model, values, _) = app.last_save();
    assert_eq!((profile.as_str(), model.as_str()), ("alpha", SHADOW));
    assert!(
        values.contains(&("display-name".to_string(), "Alpha renamed".to_string())),
        "the new name is forwarded: {values:?}"
    );
    assert!(
        values.contains(&("n-gpu-layers".to_string(), "7".to_string())),
        "the other keys are forwarded too: {values:?}"
    );
}

/// s34b_2: the 2xx answer of a rename carries the revision of the entry read
/// back after the write, the same one a read of the renamed entry gives.
#[tokio::test]
async fn s34b_2_a_rename_answers_the_revision_read_back_after_the_write() {
    let fixture = Fixture::default();
    *fixture.pool.lock().unwrap_or_else(|e| e.into_inner()) = with_shadow_pool();
    let app = app_for(fixture);
    let (entry, _) = app.entry("alpha", SHADOW).await;
    let sent = entry.revision();
    let (reply, _) = app
        .save_entry(
            "alpha",
            SHADOW,
            &json!({
                "values": { "display-name": "Alpha renamed" },
                "revision": sent
            }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let (after, _) = app.entry("alpha", SHADOW).await;
    assert_ne!(reply.revision(), sent, "the rename moves the revision");
    assert_eq!(
        reply.revision(),
        after.revision(),
        "the answer is the revision the entry read gives after the rename"
    );
}

/// s34b_3: a name another entry of the profile holds is the manager's 409
/// `profile-name-taken`, on the `name` field the form marks.
#[tokio::test]
async fn s34b_3_a_rename_to_a_taken_name_is_409_on_the_name_field() {
    let fixture = Fixture::default()
        .with_pool()
        .set_entry_fails(ClientError::Invalid(Refusal {
            key: "profile-name-taken",
            values: vec!["Alpha two".to_string()],
        }));
    let app = app_for(fixture);
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({
                "values": { "display-name": "Alpha two" },
                "revision": entry.revision()
            }),
        )
        .await;
    reply.assert_error_field(
        StatusCode::CONFLICT,
        "profile-name-taken",
        &["Alpha two"],
        "name",
    );
}

/// s34b_4: a name the rules refuse (a space here, outside the Shadow charset)
/// is the manager's 422 `invalid-model-profile-id`, on the `name` field.
#[tokio::test]
async fn s34b_4_a_rename_to_an_invalid_name_is_422_on_the_name_field() {
    let fixture = Fixture::default()
        .with_pool()
        .set_entry_fails(ClientError::Invalid(Refusal {
            key: "invalid-model-profile-id",
            values: vec!["Alpha tuned".to_string()],
        }));
    let app = app_for(fixture);
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({
                "values": { "display-name": "Alpha tuned" },
                "revision": entry.revision()
            }),
        )
        .await;
    reply.assert_refused("invalid-model-profile-id", &["Alpha tuned"], "name");
}

/// s34b_5: a refusal of another key on a save that also carries `display-name`
/// keeps its own `field`, never `name` (the name mapper must not take it).
#[tokio::test]
async fn s34b_5_a_non_name_refusal_keeps_its_own_field_not_the_name() {
    let fixture = Fixture::default()
        .with_pool()
        .set_entry_fails(ClientError::Invalid(Refusal {
            key: "not-a-number",
            values: vec!["n-gpu-layers".to_string(), "x".to_string()],
        }));
    let app = app_for(fixture);
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({
                "values": { "display-name": "Alpha two", "n-gpu-layers": "x" },
                "revision": entry.revision()
            }),
        )
        .await;
    reply.assert_refused("not-a-number", &["n-gpu-layers", "x"], "n-gpu-layers");
}

// ── Brief 94 (MoE cache CPU share), backend: section 4, item 4 ──

/// Brief 94 item 4: an entry save carrying `moe-cache-cpu-share` is forwarded to
/// the manager with its value as sent. Day-one guard: the bff forwards every
/// entry key and the manager judges it.
#[tokio::test]
async fn b94_8_an_entry_save_forwards_the_moe_cache_cpu_share() {
    let app = app_for(Fixture::default().with_pool());
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({
                "values": { "moe-cache-cpu-share": "0.25" },
                "revision": entry.revision(),
            }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let (_, _, values, _) = app.last_save();
    assert!(
        values
            .iter()
            .any(|(k, v)| k == "moe-cache-cpu-share" && v == "0.25"),
        "the manager was not sent the share: {values:?}"
    );
}

/// Brief 94 items 2 and 4 (94.7): the manager's `share-out-of-range` refusal is
/// relayed as 422 with its args, and the field it marks is the share's own
/// (`moe-cache-cpu-share`, the first value), as the other value refusals mark it.
#[tokio::test]
async fn b94_9_a_share_out_of_range_marks_the_share_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Invalid(Refusal {
                key: "share-out-of-range",
                values: vec!["moe-cache-cpu-share".to_string(), "1.5".to_string()],
            })),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({
                "values": { "moe-cache-cpu-share": "1.5" },
                "revision": entry.revision(),
            }),
        )
        .await;
    reply.assert_refused(
        "share-out-of-range",
        &["moe-cache-cpu-share", "1.5"],
        "moe-cache-cpu-share",
    );
}

/// 95.5, 95.6 (brief section 6.1): the entry PUT takes `moe-cache-mib` as a
/// whole number and writes it into the entry (200).
#[tokio::test]
async fn moe95_the_entry_put_accepts_a_moe_cache_of_2048() {
    let app = app_for(Fixture::default().with_pool());
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "moe-cache-mib": "2048" }, "revision": entry.revision() }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "95.5: {}", reply.body);
    assert!(
        app.pool().contains("moe-cache-mib = 2048"),
        "95.5: the MoE cache is written into the entry"
    );
}

/// 95.5 (brief section 6.1): a save that does not send `moe-cache-mib` removes
/// it from the entry; the page sends a blank as an absent key.
#[tokio::test]
async fn moe95_the_entry_put_without_the_key_removes_the_moe_cache() {
    let app = app_for(Fixture::default().with_pool());
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (first, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "moe-cache-mib": "2048" }, "revision": entry.revision() }),
        )
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let (second, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "device": "cuda0" }, "revision": first.revision() }),
        )
        .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
    assert!(
        !app.pool().contains("moe-cache-mib"),
        "95.5: a save without the key removes the MoE cache from the entry"
    );
}

/// 95.9 (brief section 6.2): the manager's `moe-cache-with-tensor-split` refusal
/// on an entry save marks the `moe-cache-mib` field, the cache control. The
/// refusal has no args, so only the key-to-field table can mark it. Red today:
/// the entry PUT answers no field.
#[tokio::test]
async fn moe95_the_entry_put_refusal_of_a_moe_cache_under_tensor_marks_the_cache_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Invalid(Refusal {
                key: "moe-cache-with-tensor-split",
                values: vec![],
            })),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({
                "values": { "moe-cache-mib": "512", "split-mode": "tensor" },
                "revision": entry.revision()
            }),
        )
        .await;
    reply.assert_refused("moe-cache-with-tensor-split", &[], "moe-cache-mib");
}

/// The manager's `moe-cache-below-floor` refusal (the sent value, the floor)
/// marks the cache field.
#[tokio::test]
async fn the_entry_put_refusal_of_a_moe_cache_below_the_floor_marks_the_cache_field() {
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Invalid(Refusal {
                key: "moe-cache-below-floor",
                values: vec!["26".to_string(), "27".to_string()],
            })),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "moe-cache-mib": "26" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_refused("moe-cache-below-floor", &["26", "27"], "moe-cache-mib");
}

/// 95.4 (brief section 6.1): a non-whole MoE cache (`abc`) answered by the
/// manager's range check is a 422 that marks `moe-cache-mib`. Guard: the bff
/// already marks this key's field (`KEY_IS_FIELD`); the fake carries the
/// manager's args for `0..=i32::MAX`.
#[tokio::test]
async fn moe95_the_entry_put_refusal_of_a_text_cache_marks_the_cache_field() {
    let max = i32::MAX.to_string();
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Invalid(Refusal {
                key: "not-whole-number-in-range",
                values: vec![
                    "moe-cache-mib".to_string(),
                    "abc".to_string(),
                    "0".to_string(),
                    max.clone(),
                ],
            })),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "moe-cache-mib": "abc" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_refused(
        "not-whole-number-in-range",
        &["moe-cache-mib", "abc", "0", &max],
        "moe-cache-mib",
    );
}

/// 95.4 (brief section 6.1): a negative MoE cache (`-1`) is the same 422 on
/// `moe-cache-mib`. Guard, as the `abc` pin.
#[tokio::test]
async fn moe95_the_entry_put_refusal_of_a_negative_cache_marks_the_cache_field() {
    let max = i32::MAX.to_string();
    let app = app_for(
        Fixture::default()
            .with_pool()
            .set_entry_fails(ClientError::Invalid(Refusal {
                key: "not-whole-number-in-range",
                values: vec![
                    "moe-cache-mib".to_string(),
                    "-1".to_string(),
                    "0".to_string(),
                    max.clone(),
                ],
            })),
    );
    let (entry, _) = app.entry("alpha", "alpha1").await;
    let (reply, _) = app
        .save_entry(
            "alpha",
            "alpha1",
            &json!({ "values": { "moe-cache-mib": "-1" }, "revision": entry.revision() }),
        )
        .await;
    reply.assert_refused(
        "not-whole-number-in-range",
        &["moe-cache-mib", "-1", "0", &max],
        "moe-cache-mib",
    );
}

// ── 35c: switching a Shadow off and on (PLAN.md step 35) ─────────────────

/// `pool()` with the Shadow `SHADOW` of `alpha1` in `alpha`, named `tuned`,
/// switched off when `off` is set.
fn pool_with_shadow(off: bool) -> String {
    let section = format!("alpha/{SHADOW}");
    let mut text = instance_profiles::add_entry(&pool(), "alpha", SHADOW);
    text = ini::text::set_key(&text, &section, "same-as", "alpha1");
    text = ini::text::set_key(&text, &section, "display-name", "tuned");
    if off {
        text = instance_profiles::set_entry_enabled(&text, "alpha", SHADOW, false);
    }
    text
}

impl App {
    /// The `shadow-enabled` calls the manager received, in order.
    fn shadow_switches(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|call| call.starts_with("shadow-enabled "))
            .collect()
    }

    /// A `PUT` of the switch of `model` in `profile`, with `body` as sent.
    async fn switch(&self, profile: &str, model: &str, cookie: &str, body: &str) -> Reply {
        self.ask_json(
            Method::PUT,
            &format!("/api/profiles/instance/{profile}/models/{model}/enabled"),
            Some(cookie),
            body,
        )
        .await
    }
}

/// 35c failure path: a body that is not JSON is 400 `instance-profile-malformed`
/// and the manager is asked nothing.
#[tokio::test]
async fn s35c_a_body_that_is_not_json_is_400_and_asks_no_write() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    let reply = app.switch("alpha", SHADOW, &cookie, "off please").await;
    reply.assert_key(StatusCode::BAD_REQUEST, "instance-profile-malformed");
    assert!(
        app.shadow_switches().is_empty(),
        "a body nothing can be made of reached the manager: {:?}",
        app.calls()
    );
}

/// 35c failure path: `enabled` that is not a boolean, or missing, is 400
/// `instance-profile-malformed` and the manager is asked nothing.
#[tokio::test]
async fn s35c_a_non_boolean_enabled_is_400_and_asks_no_write() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    for body in [
        r#"{"enabled": "false"}"#,
        r#"{"enabled": 0}"#,
        r#"{"enabled": null}"#,
        r#"{}"#,
    ] {
        let reply = app.switch("alpha", SHADOW, &cookie, body).await;
        reply.assert_key(StatusCode::BAD_REQUEST, "instance-profile-malformed");
    }
    assert!(
        app.shadow_switches().is_empty(),
        "a nonsense value reached the manager: {:?}",
        app.calls()
    );
}

/// 35c failure path: a profile the pool has no section for is 404
/// `no-instance-profile-named`, with no write asked.
#[tokio::test]
async fn s35c_an_unknown_profile_is_404_and_asks_no_write() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    let reply = app
        .switch("nope", SHADOW, &cookie, r#"{"enabled": false}"#)
        .await;
    reply.assert_error(
        StatusCode::NOT_FOUND,
        "no-instance-profile-named",
        &["nope"],
    );
    assert!(app.shadow_switches().is_empty(), "{:?}", app.calls());
}

/// 35c failure path: an entry the profile lists nowhere is 404
/// `no-instance-profile-model`, with no write asked.
#[tokio::test]
async fn s35c_an_unknown_model_is_404_and_asks_no_write() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    let reply = app
        .switch("alpha", "nope", &cookie, r#"{"enabled": false}"#)
        .await;
    reply.assert_key(StatusCode::NOT_FOUND, "no-instance-profile-model");
    assert!(app.shadow_switches().is_empty(), "{:?}", app.calls());
}

/// 35c failure path: two Shadows that share a display name name no one of them:
/// 409 `instance-profile-model-several`, with no write asked.
#[tokio::test]
async fn s35c_two_shadows_sharing_a_name_are_409_several_and_ask_no_write() {
    let section = format!("alpha/{SHADOW_TWO}");
    let text = ini::text::set_key(
        &instance_profiles::add_entry(&pool_with_shadow(false), "alpha", SHADOW_TWO),
        &section,
        "same-as",
        "alpha1",
    );
    let text = ini::text::set_key(&text, &section, "display-name", "tuned");
    let app = app_for(Fixture::default().with_text(text));
    let cookie = app.sign_in().await;
    let reply = app
        .switch("alpha", "tuned", &cookie, r#"{"enabled": false}"#)
        .await;
    reply.assert_key(StatusCode::CONFLICT, "instance-profile-model-several");
    assert!(app.shadow_switches().is_empty(), "{:?}", app.calls());
}

/// 35c failure path: an original addressed by its own id is not a Shadow: 404
/// `no-instance-profile-model`, with no write asked (the switch resolves like
/// the entry routes, with `resolve_entry`).
#[tokio::test]
async fn s35c_an_original_addressed_by_its_id_is_404_and_asks_no_write() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    for model in ["alpha1", "alpha2"] {
        let reply = app
            .switch("alpha", model, &cookie, r#"{"enabled": false}"#)
            .await;
        reply.assert_key(StatusCode::NOT_FOUND, "no-instance-profile-model");
    }
    assert!(app.shadow_switches().is_empty(), "{:?}", app.calls());
}

/// 35c failure path: a body sent without a JSON content type is 400
/// `instance-profile-malformed`, with no write asked.
#[tokio::test]
async fn s35c_a_body_without_a_json_content_type_is_400_and_asks_no_write() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    let request = Request::builder()
        .method(Method::PUT)
        .uri(format!(
            "/api/profiles/instance/alpha/models/{SHADOW}/enabled"
        ))
        .header(header::COOKIE, cookie.as_str())
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(r#"{"enabled": false}"#))
        .expect("request");
    let reply = app.answer(request, "switch").await;
    reply.assert_key(StatusCode::BAD_REQUEST, "instance-profile-malformed");
    assert!(app.shadow_switches().is_empty(), "{:?}", app.calls());
}

/// 35c failure path: the manager refuses the switch: its key and its status
/// reach the caller as the entry save's do.
#[tokio::test]
async fn s35c_a_refused_switch_keeps_the_managers_key() {
    let app = app_for(
        Fixture::default()
            .with_text(pool_with_shadow(false))
            .shadow_switch_fails(ClientError::Invalid(Refusal {
                key: "no-instance-profile-model",
                values: vec!["alpha".to_string(), SHADOW.to_string()],
            })),
    );
    let cookie = app.sign_in().await;
    let reply = app
        .switch("alpha", SHADOW, &cookie, r#"{"enabled": false}"#)
        .await;
    reply.assert_key(StatusCode::NOT_FOUND, "no-instance-profile-model");
}

/// 35c: switching a Shadow off asks the manager for that Shadow with `false`,
/// once, and answers the affected answer as the entry save does.
#[tokio::test]
async fn s35c_switching_a_shadow_off_asks_the_manager_and_answers_affected() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    let reply = app
        .switch("alpha", SHADOW, &cookie, r#"{"enabled": false}"#)
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json(), affected_json(), "{}", reply.body);
    assert_eq!(
        app.shadow_switches(),
        vec![format!("shadow-enabled alpha {SHADOW} false")],
        "the switch is one call, for that Shadow"
    );
}

/// 35c: switching a Shadow on asks the manager with `true`.
#[tokio::test]
async fn s35c_switching_a_shadow_on_asks_the_manager_with_true() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(true)));
    let cookie = app.sign_in().await;
    let reply = app
        .switch("alpha", SHADOW, &cookie, r#"{"enabled": true}"#)
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        app.shadow_switches(),
        vec![format!("shadow-enabled alpha {SHADOW} true")],
    );
}

/// 35c: a Shadow named by its display name is switched by its id.
#[tokio::test]
async fn s35c_a_shadow_named_by_its_display_name_is_switched_by_its_id() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    let reply = app
        .switch("alpha", "tuned", &cookie, r#"{"enabled": false}"#)
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        app.shadow_switches(),
        vec![format!("shadow-enabled alpha {SHADOW} false")],
    );
}

/// 35c read: every entry row of the profile's page carries `enabled`, true
/// by default (an original and a Shadow alike).
#[tokio::test]
async fn s35c_the_page_rows_carry_enabled_true_by_default() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let (page, _) = app.page("alpha").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    for model in ["alpha1", "alpha2", SHADOW] {
        assert_eq!(
            model_row(&page.json(), model)["enabled"],
            json!(true),
            "the row of {model} reads enabled true: {}",
            page.body
        );
    }
}

/// 35c read: an off Shadow reads `enabled: false` on its page row and on its
/// entry page, and keeps its values.
#[tokio::test]
async fn s35c_an_off_shadow_reads_enabled_false_on_the_page_and_the_entry() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(true)));
    let (page, _) = app.page("alpha").await;
    assert_eq!(
        model_row(&page.json(), SHADOW)["enabled"],
        json!(false),
        "the page row of an off Shadow: {}",
        page.body
    );
    let (entry, _) = app.entry("alpha", SHADOW).await;
    assert_eq!(entry.status, StatusCode::OK, "{}", entry.body);
    assert_eq!(entry.json()["enabled"], json!(false), "{}", entry.body);
    assert_eq!(entry.json()["values"], json!({}), "its keys are kept");
}

/// 35c read: switching back on reads `enabled: true` again, the Shadow's
/// values unchanged.
#[tokio::test]
async fn s35c_switching_back_on_reads_enabled_true_again() {
    let app = app_for(Fixture::default().with_text(pool_with_shadow(false)));
    let cookie = app.sign_in().await;
    let before = app.entry("alpha", SHADOW).await.0.json();
    let off = app
        .switch("alpha", SHADOW, &cookie, r#"{"enabled": false}"#)
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    let on = app
        .switch("alpha", SHADOW, &cookie, r#"{"enabled": true}"#)
        .await;
    assert_eq!(on.status, StatusCode::OK, "{}", on.body);
    let (entry, _) = app.entry("alpha", SHADOW).await;
    assert_eq!(entry.json()["enabled"], json!(true), "{}", entry.body);
    assert_eq!(
        without_revision(&entry.json()),
        without_revision(&before),
        "off then on leaves the Shadow as it was"
    );
}

/// CM2 (guard): each refusal of a model change is a 422 with the manager's key and args, the key
/// a Strata shape does not take first in them; the model and the cache fields are marked.
#[tokio::test]
async fn cm2_a_refused_model_change_is_422_and_names_what_the_page_needs() {
    for (key, args, field) in [
        ("no-model-profile-named", vec!["nope"], Some("model")),
        ("model-profile-stay-key", vec!["same-as"], Some("same-as")),
        (
            "moe-cache-below-floor",
            vec!["26", "27"],
            Some("moe-cache-mib"),
        ),
        ("strata-shape-key", vec!["kv", "nemochonk"], None),
        ("strata-kv-value", vec!["int8", "hy4"], None),
        ("strata-model-key-missing", vec!["mmproj"], None),
        ("strata-expert-profile-save-twice", vec![], None),
    ] {
        let app = app_for(
            Fixture::default()
                .with_pool()
                .set_entry_fails(ClientError::Invalid(Refusal {
                    key,
                    values: args.iter().map(|v| v.to_string()).collect(),
                })),
        );
        let (entry, _) = app.entry("alpha", "alpha1").await;
        let (reply, _) = app
            .save_entry(
                "alpha",
                "alpha1",
                &json!({ "values": { "same-as": "nope" }, "revision": entry.revision() }),
            )
            .await;
        match field {
            Some(field) => reply.assert_refused(key, &args, field),
            None => {
                assert_eq!(
                    reply.status,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "{}",
                    reply.body
                );
                assert_eq!(
                    reply.json(),
                    json!({ "key": key, "args": args }),
                    "{}",
                    reply.body
                );
            }
        }
    }
}
