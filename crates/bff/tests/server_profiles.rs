//! The server-profile pool's routes, through `pai_bff::router_with_session`
//! with a fake manager client and a fake authenticator, never the real bus,
//! pipe, PAM or LogonUser: `GET` and `POST /api/profiles/server`, and
//! `DELETE`, `GET`, `PUT /api/profiles/server/{id}`. Each request runs under a
//! deadline, so a bff that waits on the manager fails instead of hanging.
//!
//! The contract (fe/briefs/api-contract.md "Server profile pool", and
//! ARCHITECTURE.md's slice 14):
//! - Every route sits behind a session: with none, or with the cookie of one
//!   that ended, the answer is 401 `{"key": "session-required", "args": []}`
//!   and the manager is never even connected to.
//! - `GET /api/profiles/server` is `[{"id", "engine", "port", "tags",
//!   "instance", "usedBy"}]` in the manager's order, `instance` the id using the
//!   profile or `null`, and `usedBy` (IP4g) the ids of the instance profiles
//!   that name it, in the instance profile pool's order, `[]` when none does.
//!   That list is one of the manager's `As` methods, so the read names the
//!   signed-in user as its principal; `ServerProfiles()` answers to any caller.
//!   A pool the manager cannot read is no failure of the server profile read:
//!   the rows answer `usedBy: []`. The exception (IP4g round 2): a pool read
//!   the manager refuses for the signed-in user is the read's own failure, 403
//!   `session-not-administrator` with the session ended.
//! - `POST /api/profiles/server` `{"engine", "id", "port"?}` answers 201
//!   `{"id"}`. The bff checks the body first and the manager checks again: 422
//!   `{"key","args","field"}` with `field` `engine`, `id` or `port`, 400
//!   `server-profile-malformed` for a body it cannot read (the manager not
//!   asked), 409 `client-server-profile-exists` `[id]`.
//! - `DELETE /api/profiles/server/{id}` answers 204, 404
//!   `client-no-server-profile` `[id]`, and 409
//!   `client-server-profile-in-use` `[profile, instance]`.
//! - `GET`/`PUT /api/profiles/server/{id}` are today's server document and
//!   save keyed by the profile's own file (`server@<id>.ini`), the document
//!   gaining `instance`, read from `Instances()` (whose failure is its own
//!   answer, never `null`, which would offer Delete), `usedBy` (IP4g, the
//!   instance profiles naming it, read from `InstanceProfiles()`, a pool that
//!   cannot be read answering `[]` and one refusing the user answering 403),
//!   and `defaults.StateDir`
//!   the using instance's folder, `null` when unused; the save answers
//!   `{"revision", "running"}` with the state of the instance using it,
//!   `false` when unused, and `true` when the state is unknown: a record read
//!   (the one after the write) or a status that fails answers running, so the
//!   page never hides that a restart may be needed. A missing file or a name the manager refuses is 404
//!   `client-no-server-profile` `[id]`, a stale revision 409
//!   `server-changed-elsewhere`.
//! - A refusal of the signed-in user is 403 `session-not-administrator` and
//!   ends that session on every route; a manager that takes a write and is
//!   gone when it answers is 504 `client-timeout` (slice W2: the write crossed
//!   the hand-over, so its outcome is unknown), while a read that meets one
//!   that is gone, or a connect that hands nothing over, is 503
//!   `client-unavailable`; anything else 502 `client-other`, without the
//!   manager's detail.
//! - Every one of these reads and writes moves the session's idle deadline
//!   (`Sessions::current`), unlike the polls of `/api/instances`.
//!
//! `GET`/`PUT /api/instances/{id}/server` stay as they are (the web UI still
//! calls them): the last test pins the old document beside the new one.

mod hermetic;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::client::ProfileName;
use pai_core::client::{
    Affected, ClientError, InstanceInfo, InstanceProfileInfo, InstanceState, ManagerClient,
    ManagerFile, NotConvergedRow, ServerProfileInfo,
};
use pai_core::{checks, paths, server_cfg};
use serde_json::{json, Value};
use siphasher::sip::SipHasher;
use std::collections::HashMap;
use std::hash::Hasher;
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
const CLIENT: &str = "127.0.0.1:51001";

/// The revision secret these routers are built with: the document's `revision`
/// is a keyed hash under it, so a test reads back the revision it sends.
const REVISION_KEY: [u8; 16] = [0; 16];

/// A step just under the session's idle timeout (`session.rs`'s own): a request
/// that runs that far after the sign-in is answered only by a route that moved
/// the deadline.
const SHORT: Duration = Duration::from_secs(30 * 60 - 60);

/// The key of the gate's answer (`session.rs`).
const SESSION_REQUIRED: &str = "session-required";

/// The engine every profile of these tests runs: the one engine a node has.
const ENGINE: &str = "llama.cpp";

type Log = Arc<Mutex<Vec<String>>>;

/// Where the fake leaves every `(name, text)` a write landed, shared with the
/// test (the fake is built again at each connect).
type Written = Arc<Mutex<Vec<(String, String)>>>;

/// The principal each connect was asked for.
type Principals = Arc<Mutex<Vec<Option<String>>>>;

/// The principal of every recorded call, in the call log's own order: the fake
/// leaves one entry per call, so `calls()[i]` was asked of `actors_of(actors)[i]`.
type Actors = Arc<Mutex<Vec<Option<String>>>>;

/// The text of one profile's file, as a create writes it: the defaults with
/// that port, the directories left unset.
fn profile_text(port: i32) -> String {
    server_cfg::render_for(
        &server_cfg::ServerConfig {
            port: Some(port),
            ..Default::default()
        },
        true,
    )
}

/// One row of `server_profiles`.
fn profile(
    id: &str,
    engine: &str,
    port: u16,
    tags: &[&str],
    instance: Option<&str>,
) -> ServerProfileInfo {
    ServerProfileInfo {
        id: id.to_string(),
        engine: engine.to_string(),
        port,
        tags: tags.iter().map(|t| t.to_string()).collect(),
        instance: instance.map(str::to_string),
    }
}

/// One row of `instances`: the instance `id`, on the profile `profile`.
fn row(id: &str, profile: &str, port: u16) -> InstanceInfo {
    InstanceInfo {
        urls: Vec::new(),
        bind: String::new(),
        dynamic_port: false,
        id: id.to_string(),
        engine: ENGINE.to_string(),
        server_profile: Some(profile.to_string()),
        port,
        profile_tags: Vec::new(),
        instance_tags: Vec::new(),
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        // UL1 STUB fill (UL1b): the fixture's row carries no display.
        display: String::new(),
        ..Default::default()
    }
}

/// One row of `instance_profiles`: the instance profile `id`, running the
/// server profile `server`.
fn iprof(id: &str, server: &str) -> InstanceProfileInfo {
    InstanceProfileInfo {
        id: id.to_string(),
        server_profile: server.to_string(),
        entries: Vec::new(),
        revision: String::new(),
    }
}

/// What the fake manager answers. A manager that knows the pool, has one file
/// per profile of the pool, and the record of `used`.
struct Fixture {
    /// What `server_profiles` answers.
    profiles: Result<Vec<ServerProfileInfo>, ClientError>,
    /// What `instance_profiles` answers: the instance profile pool, in the
    /// pool's own order (IP4g: the source of a row's and the document's
    /// `usedBy`).
    ipool: Result<Vec<InstanceProfileInfo>, ClientError>,
    /// What `create_server_profile` answers.
    create: Result<(), ClientError>,
    /// What `copy_server_profile` answers (CP2: `POST` with `from`).
    copy: Result<(), ClientError>,
    /// What `delete_server_profile` answers.
    delete: Result<(), ClientError>,
    /// The text of each served file, by the manager's name of it.
    files: HashMap<String, String>,
    /// What every `read_file` answers, ahead of `files`.
    read_fail: Option<ClientError>,
    /// What a write answers.
    write: Result<(), ClientError>,
    /// What `instances` answers: the record's rows.
    rows: Result<Vec<InstanceInfo>, ClientError>,
    /// The state each instance answers; `Inactive` for one it does not name.
    states: HashMap<String, InstanceState>,
    /// What every `status` answers, ahead of `states`: the state read that fails.
    status_fail: Option<ClientError>,
    /// What every verb that answers affected instances answers (IP4e: the save's
    /// 200 is `{revision, running, notConverged}` with this in it). The empty
    /// answer is the default: no instance runs, nothing failed to converge.
    affected: Affected,
    /// How long `server_profiles` takes.
    delay: Duration,
    /// Where the writes that landed are left for the test to read.
    written: Option<Written>,
    /// What `profile_names` answers, of every kind (V1a).
    names: Vec<ProfileName>,
    /// What `profile_names` answers, ahead of `names`: the read that fails.
    names_fail: Option<ClientError>,
    /// How long `profile_names` takes (V1a: a read slower than the bound).
    names_delay: Duration,
    /// The principal each `profile_names` call was made for (V1a).
    names_as: Principals,
    /// What `set_server_profile_name` answers (V1bc).
    rename: Result<(), ClientError>,
    /// What `create_server_profile_named` answers (V1bc).
    create_named: Result<String, ClientError>,
    /// The profile file's text when the fake keeps one across connects: a
    /// whole-file write keeps the `Name` line of the disk (N2, V1bc).
    disk: Option<Arc<Mutex<String>>>,
}

impl Default for Fixture {
    fn default() -> Fixture {
        Fixture {
            profiles: Ok(Vec::new()),
            ipool: Ok(Vec::new()),
            create: Ok(()),
            copy: Ok(()),
            delete: Ok(()),
            files: HashMap::new(),
            read_fail: None,
            write: Ok(()),
            rows: Ok(Vec::new()),
            states: HashMap::new(),
            status_fail: None,
            affected: Affected::default(),
            delay: Duration::ZERO,
            written: None,
            names: Vec::new(),
            names_fail: None,
            names_delay: Duration::ZERO,
            names_as: Principals::default(),
            rename: Ok(()),
            create_named: Ok(DRAWN.to_string()),
            disk: None,
        }
    }
}

impl Fixture {
    /// A pool with one profile per `(id, port)` entry, its file holding that
    /// port, and no instance using any of them.
    fn pool(files: &[(&str, i32)]) -> Fixture {
        let mut f = Fixture::default();
        for (id, port) in files {
            f.files
                .insert(format!("server@{id}.ini"), profile_text(*port));
            let mut rows = f.profiles.expect("the pool answers");
            rows.push(profile(id, ENGINE, *port as u16, &[], None));
            f.profiles = Ok(rows);
        }
        f
    }

    /// The record gains one section per `(instance, profile)` entry, naming
    /// that profile, and every pool profile an entry names is answered as used
    /// by it.
    fn used(mut self, entries: &[(&str, &str)]) -> Fixture {
        let mut out = Vec::new();
        for (id, profile) in entries {
            let port = self
                .profiles
                .as_ref()
                .expect("a pool")
                .iter()
                .find(|p| p.id == *profile)
                .map(|p| p.port)
                .unwrap_or(0);
            out.push(row(id, profile, port));
            if let Ok(rows) = &mut self.profiles {
                if let Some(p) = rows.iter_mut().find(|p| p.id == *profile) {
                    p.instance = Some(id.to_string());
                }
            }
        }
        self.rows = Ok(out);
        self
    }

    /// The instance profile pool gains one section per `(id, server profile)`
    /// entry, in that order: the pool a row's and the document's `usedBy` is
    /// read from (IP4g).
    fn ipool(mut self, entries: &[(&str, &str)]) -> Fixture {
        let mut rows = self.ipool.expect("the instance profile pool answers");
        rows.extend(entries.iter().map(|(id, server)| iprof(id, server)));
        self.ipool = Ok(rows);
        self
    }

    /// `instance_profiles` answers `fail`: the instance profile pool cannot be
    /// read.
    fn ipool_fails(mut self, fail: ClientError) -> Fixture {
        self.ipool = Err(fail);
        self
    }

    /// What every verb that answers affected instances answers: `running` the
    /// ids, `not_converged` rows of `(instance, key, args)`.
    fn affected(mut self, running: &[&str], not_converged: &[(&str, &str, &[&str])]) -> Fixture {
        self.affected = Affected {
            running: running.iter().map(|i| i.to_string()).collect(),
            not_converged: not_converged
                .iter()
                .map(|(instance, key, args)| NotConvergedRow {
                    instance: (*instance).to_string(),
                    key: (*key).to_string(),
                    args: args.iter().map(|a| a.to_string()).collect(),
                })
                .collect(),
        };
        self
    }

    /// The state of `id` is `state`.
    fn state(mut self, id: &str, state: InstanceState) -> Fixture {
        self.states.insert(id.to_string(), state);
        self
    }

    /// `copy_server_profile` answers `fail`.
    fn copy_fails(mut self, fail: ClientError) -> Fixture {
        self.copy = Err(fail);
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

    /// `profile_names` answers only after `how_long` (V1a: slower than the bound).
    fn names_hang(mut self, how_long: Duration) -> Fixture {
        self.names_delay = how_long;
        self
    }

    /// The shared sink of the writes that landed.
    fn writing(mut self, sink: Written) -> Fixture {
        self.written = Some(sink);
        self
    }
}

/// A manager that answers from a [`Fixture`] and logs every call (`profiles`,
/// `create <engine> <id> <port>`, `copy <engine> <from> <id>`,
/// `delete <engine> <id>`, `read <name>`,
/// `write-if <name>`, `status <id>`, `instances`, `instance-profiles`), leaving
/// each call's principal beside it in `actors`.
struct FakeManager {
    fixture: Fixture,
    log: Log,
    /// The principal this connect was handed: `None` is the bff's own account.
    principal: Option<String>,
    /// Where every call leaves its principal, in the log's own order.
    actors: Actors,
}

impl FakeManager {
    fn new(log: &Log, fixture: &Fixture, principal: Option<&str>, actors: &Actors) -> FakeManager {
        FakeManager {
            fixture: Fixture {
                profiles: fixture.profiles.clone(),
                ipool: fixture.ipool.clone(),
                create: fixture.create.clone(),
                copy: fixture.copy.clone(),
                delete: fixture.delete.clone(),
                files: fixture.files.clone(),
                read_fail: fixture.read_fail.clone(),
                write: fixture.write.clone(),
                rows: fixture.rows.clone(),
                states: fixture.states.clone(),
                status_fail: fixture.status_fail.clone(),
                affected: fixture.affected.clone(),
                delay: fixture.delay,
                written: fixture.written.clone(),
                names: fixture.names.clone(),
                names_fail: fixture.names_fail.clone(),
                names_delay: fixture.names_delay,
                names_as: fixture.names_as.clone(),
                rename: fixture.rename.clone(),
                create_named: fixture.create_named.clone(),
                disk: fixture.disk.clone(),
            },
            log: log.clone(),
            principal: principal.map(str::to_string),
            actors: actors.clone(),
        }
    }

    fn record(&self, call: String) {
        let principal = self.principal.clone();
        self.actors
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal);
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }

    /// Leaves the text a write landed with, in the sink the test reads.
    fn push(&self, name: &str, contents: &str) {
        if let Some(sink) = &self.fixture.written {
            sink.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((name.to_string(), contents.to_string()));
        }
    }
}

impl ManagerClient for FakeManager {
    fn set_server_profile_name(&self, profile: &str, name: &str) -> Result<(), ClientError> {
        self.record(format!("rename-server {profile} {name}"));
        self.fixture.rename.clone()
    }
    fn create_server_profile_named(
        &self,
        engine: &str,
        name: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        self.record(format!("create-named {engine} {name} from={from}"));
        self.fixture.create_named.clone()
    }
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        self.record("list".into());
        Ok(vec!["default".to_string()])
    }
    fn status(&self, id: &str) -> Result<InstanceState, ClientError> {
        self.record(format!("status {id}"));
        if let Some(fail) = self.fixture.status_fail.clone() {
            return Err(fail);
        }
        Ok(self
            .fixture
            .states
            .get(id)
            .cloned()
            .unwrap_or(InstanceState::Inactive))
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
        if let Some(fail) = self.fixture.read_fail.clone() {
            return Err(fail);
        }
        if let Some(disk) = &self.fixture.disk {
            let text = disk.lock().unwrap_or_else(|e| e.into_inner()).clone();
            return Ok(Some(ManagerFile {
                text,
                withheld: false,
            }));
        }
        Ok(self.fixture.files.get(name).map(|text| ManagerFile {
            text: text.clone(),
            withheld: false,
        }))
    }
    fn write_file(
        &self,
        name: &str,
        contents: &str,
        keep_api_key: bool,
    ) -> Result<(), ClientError> {
        self.record(format!("write {name} keep={keep_api_key}"));
        self.push(name, contents);
        self.fixture.write.clone()
    }
    fn write_file_if(
        &self,
        name: &str,
        contents: &str,
        expected: &str,
    ) -> Result<Affected, ClientError> {
        self.record(format!("write-if {name}"));
        if let Some(disk) = &self.fixture.disk {
            let mut disk = disk.lock().unwrap_or_else(|e| e.into_inner());
            if *disk != expected {
                return Err(ClientError::Changed);
            }
            *disk = pai_core::profile_ids::keep_names(
                contents,
                &disk,
                pai_core::profile_ids::Kind::Server,
            );
            return self
                .fixture
                .write
                .clone()
                .map(|_| self.fixture.affected.clone());
        }
        if self.fixture.files.get(name).map(String::as_str) != Some(expected) {
            return Err(ClientError::Changed);
        }
        self.push(name, contents);
        self.fixture
            .write
            .clone()
            .map(|_| self.fixture.affected.clone())
    }
    fn boot_enabled(&self, id: &str) -> Result<bool, ClientError> {
        self.record(format!("boot {id}"));
        Ok(false)
    }
    fn set_boot_enabled(&self, id: &str, enabled: bool) -> Result<(), ClientError> {
        self.record(format!("set-boot {id} {enabled}"));
        Ok(())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        self.record("instances".into());
        self.fixture.rows.clone()
    }
    fn set_instance_tags(&self, id: &str, tags: &[String]) -> Result<(), ClientError> {
        self.record(format!("tags {id} {}", tags.join(",")));
        Ok(())
    }
    fn create_server_profile(
        &self,
        engine: &str,
        profile: &str,
        port: Option<u16>,
    ) -> Result<(), ClientError> {
        self.record(format!(
            "create {engine} {profile} {}",
            port.map_or("-".to_string(), |p| p.to_string())
        ));
        self.fixture.create.clone()
    }
    fn delete_server_profile(&self, engine: &str, profile: &str) -> Result<(), ClientError> {
        self.record(format!("delete {engine} {profile}"));
        // The manager looks in the named engine's folder only.
        let elsewhere = self.fixture.profiles.as_ref().is_ok_and(|rows| {
            rows.iter()
                .any(|row| row.id == profile && row.engine != engine)
        });
        if elsewhere {
            return Err(ClientError::NoServerProfile(profile.to_string()));
        }
        self.fixture.delete.clone()
    }
    fn copy_server_profile(
        &self,
        engine: &str,
        from: &str,
        profile: &str,
    ) -> Result<(), ClientError> {
        self.record(format!("copy {engine} {from} {profile}"));
        self.fixture.copy.clone()
    }
    fn server_profiles(&self) -> Result<Vec<ServerProfileInfo>, ClientError> {
        self.record("profiles".into());
        std::thread::sleep(self.fixture.delay);
        self.fixture.profiles.clone()
    }
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        self.record("instance-profiles".into());
        self.fixture.ipool.clone()
    }
    fn profile_names(&self) -> Result<Vec<ProfileName>, ClientError> {
        self.fixture
            .names_as
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(self.principal.clone());
        std::thread::sleep(self.fixture.names_delay);
        if let Some(fail) = self.fixture.names_fail.clone() {
            return Err(fail);
        }
        Ok(self.fixture.names.clone())
    }
}

fn principals_of(p: &Principals) -> Vec<Option<String>> {
    p.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn actors_of(a: &Actors) -> Vec<Option<String>> {
    a.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn written_of(w: &Written) -> Vec<(String, String)> {
    w.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A connect that counts the calls and records the principal each was asked
/// for, handing out `make(principal)` every time.
fn connect_logging(
    count: &Arc<AtomicUsize>,
    principals: &Principals,
    make: impl Fn(Option<&str>) -> Result<Client, ClientError> + Send + Sync + 'static,
) -> Connect {
    let (count, principals) = (count.clone(), principals.clone());
    Arc::new(move |principal: Option<&str>| {
        count.fetch_add(1, Ordering::SeqCst);
        principals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(principal.map(str::to_string));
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

    /// An error answer: its status, and `{"key": key, "args": args}` as JSON.
    /// A route the bff does not route answers a bare 404 with an empty body,
    /// so every one of these is red, not accidentally green.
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

    /// 422 with the check's key, its args, and the field the form marks.
    fn assert_refused(&self, key: &str, args: &[&str], field: &str) {
        assert_eq!(
            self.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            self.body
        );
        assert_eq!(
            self.json(),
            json!({ "key": key, "args": args, "field": field }),
            "{}",
            self.body
        );
    }

    /// `GET /api/session` for a session that is still signed in.
    fn assert_signed_in_as(&self, user: &str) {
        assert_eq!(self.status, StatusCode::OK, "signed in: {}", self.body);
        assert_eq!(self.json(), json!({ "user": user }), "{}", self.body);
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

/// The time the session routes read, moved by the test.
struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock(Arc::new(Mutex::new(Instant::now())))
    }

    fn clock(&self) -> pai_bff::session::Clock {
        let now = self.0.clone();
        Arc::new(move || *now.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) += by;
    }
}

/// A router over a fake manager, a fake authenticator and a clock the test
/// moves, with the log of the manager's calls, the count of connects and the
/// principals each was handed.
struct App {
    router: Router,
    clock: FakeClock,
    log: Log,
    connects: Arc<AtomicUsize>,
    principals: Principals,
    actors: Actors,
}

/// The app whose manager answers from `fixture`; the fake is built again at
/// every connect.
fn app_for(fixture: Fixture) -> App {
    app_connecting(move |principal, log, actors| {
        Ok(Box::new(FakeManager::new(log, &fixture, principal, actors)) as Client)
    })
}

/// The app whose connect hands out what `make` answers, so a connect that
/// fails, hangs, or answers differently each time is testable. `make` is handed
/// the principal the connect was asked for, the call log and the cell where each
/// call leaves its principal.
fn app_connecting(
    make: impl Fn(Option<&str>, &Log, &Actors) -> Result<Client, ClientError> + Send + Sync + 'static,
) -> App {
    let log = Log::default();
    let connects = Arc::new(AtomicUsize::new(0));
    let principals = Principals::default();
    let actors = Actors::default();
    let l = log.clone();
    let a = actors.clone();
    let connect = connect_logging(&connects, &principals, move |p| make(p, &l, &a));
    let clock = FakeClock::new();
    let router = pai_bff::router_with_session(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        clock.clock(),
        REVISION_KEY,
    );
    App {
        router,
        clock,
        log,
        connects,
        principals,
        actors,
    }
}

impl App {
    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Nothing was asked of the manager: no connect, no call, no principal
    /// named. The gate answers on its own.
    fn assert_asked_nothing(&self, what: &str) {
        assert_eq!(self.connects.load(Ordering::SeqCst), 0, "{what}: connected");
        assert!(self.calls().is_empty(), "{what}: {:?}", self.calls());
        assert!(
            principals_of(&self.principals).is_empty(),
            "{what}: a principal was named"
        );
    }

    /// The create verb was never asked of the manager, as it is not for a 400
    /// or a 422 the bff answered from its own check.
    fn assert_no_create(&self, what: &str) {
        let calls = self.calls();
        assert!(
            !calls.iter().any(|c| c.starts_with("create")),
            "{what}: {calls:?}"
        );
    }

    /// The principal of the one call named `call`: `None` for the bff's own
    /// account. Panics when `call` was asked no times, or more than once: a
    /// read of the instance profile pool asked twice per request is two reads.
    fn actor_of(&self, call: &str) -> Option<String> {
        let log = self.calls();
        let found: Vec<Option<String>> = log
            .iter()
            .zip(actors_of(&self.actors))
            .filter(|(line, _)| line.as_str() == call)
            .map(|(_, actor)| actor)
            .collect();
        assert_eq!(
            found.len(),
            1,
            "expected exactly one call {call:?}: {log:?}"
        );
        found.into_iter().next().expect("one call")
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
        self.ask(Method::GET, uri, cookie).await
    }

    async fn ask(&self, method: Method, uri: &str, cookie: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(c) = cookie {
            builder = builder.header(header::COOKIE, c);
        }
        let request = builder.body(Body::empty()).expect("request");
        self.answer(request, uri).await
    }

    /// A request with a body sent as `application/json`.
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

    // ── The five requests, each signed in first ──────────────────────────

    /// Sign in and `GET /api/profiles/server`.
    async fn list(&self) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.get("/api/profiles/server", Some(&cookie)).await,
            cookie,
        )
    }

    /// Sign in and `POST /api/profiles/server` with `body`.
    async fn create(&self, body: Value) -> (Reply, String) {
        let cookie = self.sign_in().await;
        let reply = self
            .ask_json(
                Method::POST,
                "/api/profiles/server",
                Some(&cookie),
                &body.to_string(),
            )
            .await;
        (reply, cookie)
    }

    /// Sign in and `DELETE /api/profiles/server/{id}`.
    async fn delete(&self, id: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.ask(
                Method::DELETE,
                &format!("/api/profiles/server/{id}"),
                Some(&cookie),
            )
            .await,
            cookie,
        )
    }

    /// Sign in and `GET /api/profiles/server/{id}`.
    async fn document(&self, id: &str) -> (Reply, String) {
        let cookie = self.sign_in().await;
        (
            self.get(&format!("/api/profiles/server/{id}"), Some(&cookie))
                .await,
            cookie,
        )
    }

    /// Sign in and `PUT /api/profiles/server/{id}` with `body`.
    async fn save(&self, id: &str, body: Value) -> (Reply, String) {
        let cookie = self.sign_in().await;
        let reply = self
            .ask_json(
                Method::PUT,
                &format!("/api/profiles/server/{id}"),
                Some(&cookie),
                &body.to_string(),
            )
            .await;
        (reply, cookie)
    }

    /// Reads the document of `id` and saves it back with `Port` set to `port`,
    /// as the form does: 200 answers `{"revision", "running", "notConverged"}`.
    /// The third element is how many manager calls the log held when the save
    /// was sent: the document read is the form's load and reads the record, so
    /// a pin of the save's own calls slices the call log from it.
    async fn save_with_port(&self, id: &str, port: i64) -> (Reply, String, usize) {
        let (doc, _) = self.document(id).await;
        assert_eq!(doc.status, StatusCode::OK, "{}", doc.body);
        let mut values = doc.json()["values"].clone();
        values
            .as_object_mut()
            .expect("the document's values")
            .insert("Port".to_string(), json!(port));
        let base = self.calls().len();
        let (reply, cookie) = self
            .save(
                id,
                json!({ "revision": doc.json()["revision"], "values": values }),
            )
            .await;
        (reply, cookie, base)
    }
}

// ── Failure paths first: the session gate of every route ─────────────────

/// With no session, every route of the pool answers 401 `session-required` and
/// the manager is never even connected to: the gate answers on its own.
#[tokio::test]
async fn every_server_profile_route_needs_a_session() {
    let app =
        app_for(Fixture::pool(&[("big", 8123), ("default", 8080)]).used(&[("default", "big")]));
    let cookieless: Vec<(Method, String, Option<String>)> = vec![
        (Method::GET, "/api/profiles/server".into(), None),
        (Method::GET, "/api/profiles/names".into(), None),
        (
            Method::POST,
            "/api/profiles/server".into(),
            Some(json!({"engine": ENGINE, "id": "new", "port": 9000}).to_string()),
        ),
        (Method::DELETE, "/api/profiles/server/big".into(), None),
        (Method::GET, "/api/profiles/server/big".into(), None),
        (
            Method::PUT,
            "/api/profiles/server/big".into(),
            Some(json!({"revision": "0000000000000000", "values": {}}).to_string()),
        ),
        (
            Method::PUT,
            "/api/profiles/server/big/name".into(),
            Some(json!({"name": "Big box"}).to_string()),
        ),
        (
            Method::POST,
            "/api/profiles/server".into(),
            Some(json!({"engine": ENGINE, "name": "New box"}).to_string()),
        ),
    ];
    for (method, uri, body) in cookieless {
        let reply = match body {
            Some(body) => app.ask_json(method.clone(), &uri, None, &body).await,
            None => app.ask(method.clone(), &uri, None).await,
        };
        reply.assert_session_required();
        app.assert_asked_nothing(&format!("{method} {uri} with no session"));
    }
}

/// The cookie of a session that ended is refused on every route, and nothing
/// is asked of the manager: the pool is no hole in the sign-in page.
#[tokio::test]
async fn a_terminated_session_is_refused_on_every_route() {
    let app = app_for(Fixture::pool(&[("big", 8123)]).used(&[("default", "big")]));
    let cookie = app.sign_in().await;
    let signed_out = app.ask(Method::DELETE, "/api/session", Some(&cookie)).await;
    assert_eq!(signed_out.status, StatusCode::NO_CONTENT, "signed out");
    for (method, uri) in [
        (Method::GET, "/api/profiles/server".to_string()),
        (Method::DELETE, "/api/profiles/server/big".to_string()),
        (Method::GET, "/api/profiles/server/big".to_string()),
        (Method::GET, "/api/profiles/names".to_string()),
        (Method::PUT, "/api/profiles/server/big/name".to_string()),
    ] {
        let before = app.calls().len();
        let reply = app.ask(method.clone(), &uri, Some(&cookie)).await;
        reply.assert_session_required();
        assert_eq!(
            app.calls().len(),
            before,
            "{method} {uri} asked the manager for a dead session"
        );
    }
}

/// The manager refused the signed-in user: 403 `session-not-administrator` on
/// every route, and the session ends with the right that authorized it, so the
/// same cookie is 401 after it.
#[tokio::test]
async fn a_refusal_of_the_user_is_403_and_ends_the_session_on_every_route() {
    for route in ["list", "create", "delete", "document", "save"] {
        let mut fixture = Fixture::pool(&[("big", 8123)]).used(&[("default", "big")]);
        fixture.profiles = Err(ClientError::NotAuthorized);
        fixture.create = Err(ClientError::NotAuthorized);
        fixture.delete = Err(ClientError::NotAuthorized);
        fixture.read_fail = Some(ClientError::NotAuthorized);
        let app = app_for(fixture);
        let (reply, cookie) = match route {
            "list" => app.list().await,
            "create" => {
                app.create(json!({"engine": ENGINE, "id": "new", "port": 9000}))
                    .await
            }
            "delete" => app.delete("big").await,
            "document" => app.document("big").await,
            _ => {
                let (doc, cookie) = app.document("big").await;
                assert_eq!(doc.status, StatusCode::FORBIDDEN, "{}", doc.body);
                (doc, cookie)
            }
        };
        reply.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
        let who = app.session_of(&cookie).await;
        assert_eq!(
            who.status,
            StatusCode::UNAUTHORIZED,
            "a session lived on after a refusal of {route}: {}",
            who.body
        );
    }
}

/// A manager that is gone, and one that does not answer in the bff's time, are
/// 503 `client-unavailable` on the reads. A manager that takes a write and is
/// gone when it answers is 504 `client-timeout` on the writes: the write
/// crossed the hand-over, so its outcome is unknown (slice W2,
/// `tests/write_timeouts.rs`).
#[tokio::test]
async fn a_manager_gone_on_a_read_is_503_and_lost_on_a_write_is_504() {
    let app = app_for(Fixture {
        delay: Duration::from_secs(2),
        ..Fixture::pool(&[("big", 8123)])
    });
    app.list()
        .await
        .0
        .assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);

    let mut gone = Fixture::pool(&[("big", 8123)]);
    gone.profiles = Err(ClientError::Unavailable);
    gone.read_fail = Some(ClientError::Unavailable);
    gone.create = Err(ClientError::Unavailable);
    let app = app_for(gone);
    let reads = [
        ("list", app.list().await.0),
        ("document", app.document("big").await.0),
    ];
    for (what, reply) in reads {
        reply.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
        let _ = what;
    }
    app.create(json!({"engine": ENGINE, "id": "new", "port": 9000}))
        .await
        .0
        .assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]);

    // A delete lists the profiles first, for the engine. A listing that fails
    // sends no delete, so none lands in llama.cpp's folder by default.
    app.delete("big").await.0.assert_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "client-unavailable",
        &[],
    );
    assert_eq!(deletes(&app), Vec::<String>::new(), "a delete was sent");

    let mut lost = Fixture::pool(&[("big", 8123)]);
    lost.delete = Err(ClientError::Unavailable);
    let app = app_for(lost);
    app.delete("big")
        .await
        .0
        .assert_error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]);
    assert_eq!(deletes(&app), vec!["delete llama.cpp big"]);
}

/// Any other failure is 502 `client-other`, with the manager's detail left out
/// of the body, and the session lives on.
#[tokio::test]
async fn any_other_failure_is_failed_without_the_detail() {
    let mut fixture = Fixture::pool(&[("big", 8123)]);
    fixture.profiles = Err(ClientError::Other("the pipe went away".into()));
    let app = app_for(fixture);
    let (reply, cookie) = app.list().await;
    reply.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    assert!(
        !reply.body.contains("pipe"),
        "the manager's detail is in the body: {}",
        reply.body
    );
    app.session_of(&cookie).await.assert_signed_in_as("alice");
}

// ── The list ─────────────────────────────────────────────────────────────

/// 98.10: the server profile list carries a Strata row beside llama.cpp's, in the manager's order.
#[tokio::test]
async fn s7m2_the_list_carries_a_strata_row_beside_llama_cpp_s() {
    let fixture = Fixture {
        profiles: Ok(vec![
            profile("big", ENGINE, 8123, &[], None),
            profile("srv", "strata", 23620, &[], Some("5a7a0001")),
        ]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let ids: Vec<String> = reply
        .json()
        .as_array()
        .expect("the list is an array")
        .iter()
        .map(|row| row["id"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        ids,
        vec!["big".to_string(), "srv".to_string()],
        "{}",
        reply.body
    );
}

/// `GET /api/profiles/server` is the manager's rows, in its order, each as
/// `{id, engine, port, tags, instance, usedBy}`, `instance` the id using it or
/// `null`. `ServerProfiles()` answers to any caller. IP4g added `usedBy`, read
/// from the instance profile pool as the signed-in user, which retires this
/// test's old "the connect is handed no principal" pin: the principal of the
/// pool read is pinned below, where the read now sits.
#[tokio::test]
async fn the_list_is_the_manager_s_rows_in_its_order() {
    let fixture = Fixture {
        profiles: Ok(vec![
            profile("big", ENGINE, 8123, &["gpu", "edge"], Some("default")),
            profile("small", ENGINE, 0, &[], None),
        ]),
        ..Fixture::default()
    };
    let app = app_for(fixture);
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!([
            {"id": "big", "name": "big", "engine": ENGINE, "port": 8123, "tags": ["gpu", "edge"], "instance": "default", "usedBy": []},
            {"id": "small", "name": "small", "engine": ENGINE, "port": 0, "tags": [], "instance": null, "usedBy": []},
        ]),
        "{}",
        reply.body
    );
    let mut calls = app.calls();
    calls.sort();
    assert_eq!(
        calls,
        vec!["instance-profiles", "profiles"],
        "the list asks the server pool and the instance profile pool, once each, \
         nothing else: which of the two it asks first is the bff's"
    );
    assert_eq!(
        app.actor_of("instance-profiles"),
        Some("alice".to_string()),
        "the instance profile pool is one of the manager's As methods, so its \
         read is asked as the signed-in user (IP4g 3)"
    );
}

/// Every route of the pool moves the session's idle deadline: a request
/// `SHORT` after the sign-in is answered, which a read that only peeks would
/// refuse.
#[tokio::test]
async fn every_server_profile_route_moves_the_idle_deadline() {
    for route in ["list", "create", "delete", "document", "save"] {
        let app =
            app_for(Fixture::pool(&[("big", 8123), ("unused", 8124)]).used(&[("default", "big")]));
        let cookie = app.sign_in().await;
        app.clock.advance(SHORT);
        let reply = match route {
            "list" => app.get("/api/profiles/server", Some(&cookie)).await,
            "create" => {
                app.ask_json(
                    Method::POST,
                    "/api/profiles/server",
                    Some(&cookie),
                    &json!({"engine": ENGINE, "id": "fresh", "port": 9000}).to_string(),
                )
                .await
            }
            "delete" => {
                app.ask(Method::DELETE, "/api/profiles/server/unused", Some(&cookie))
                    .await
            }
            "document" => app.get("/api/profiles/server/big", Some(&cookie)).await,
            _ => {
                app.ask_json(
                    Method::PUT,
                    "/api/profiles/server/big",
                    Some(&cookie),
                    &json!({"revision": "x", "values": {}}).to_string(),
                )
                .await
            }
        };
        assert_ne!(
            reply.status,
            StatusCode::UNAUTHORIZED,
            "a {route} {SHORT:?} after the sign-in is refused: {}",
            reply.body
        );
    }
}

// ── IP4g: usedBy, the instance profiles that name the profile ────────────
//
// The rows and the document read the instance profile pool (the manager's
// `InstanceProfiles()`, the same read `instance_pool.rs` answers a profile's
// `usedBy` from) and list, in that pool's order, the instance profiles whose
// `server` names the profile.

/// IP4g 1: a row's `usedBy` is the instance profiles naming the profile, in the
/// pool's order: the pool is `alpha` on `big`, `beta` on `default`, `gamma` on
/// `big`, so `big` answers `["alpha", "gamma"]` and not the other way round.
/// IP4g 2: a profile no instance profile names answers `[]`.
#[tokio::test]
async fn a_row_lists_the_instance_profiles_that_name_it_in_pool_order() {
    let app = app_for(Fixture::pool(&[("big", 8123), ("spare", 8124)]).ipool(&[
        ("alpha", "big"),
        ("beta", "default"),
        ("gamma", "big"),
    ]));
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let rows = reply.json();
    assert_eq!(rows[0]["id"], json!("big"), "{}", reply.body);
    assert_eq!(
        rows[0]["usedBy"],
        json!(["alpha", "gamma"]),
        "the profiles naming it, in the pool's order: {}",
        reply.body
    );
    assert_eq!(
        rows[1]["usedBy"],
        json!([]),
        "no instance profile names the spare: {}",
        reply.body
    );
}

/// IP4g 1: the document's `usedBy` is the row's list: the instance profiles
/// whose `server` names the profile, in the pool's order.
#[tokio::test]
async fn the_document_lists_the_instance_profiles_that_name_it_in_pool_order() {
    let app = app_for(Fixture::pool(&[("big", 8123), ("spare", 8124)]).ipool(&[
        ("alpha", "big"),
        ("beta", "default"),
        ("gamma", "big"),
    ]));
    let (reply, _) = app.document("big").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json()["usedBy"],
        json!(["alpha", "gamma"]),
        "the profiles naming it, in the pool's order: {}",
        reply.body
    );
}

/// IP4g 2: the document of a profile no instance profile names answers
/// `usedBy: []`: the page reads that list to decide whether its Delete may act.
#[tokio::test]
async fn the_document_of_an_unnamed_profile_answers_no_used_by() {
    let app = app_for(
        Fixture::pool(&[("big", 8123), ("spare", 8124)])
            .ipool(&[("alpha", "big"), ("beta", "default")]),
    );
    let (reply, _) = app.document("spare").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json()["usedBy"],
        json!([]),
        "no instance profile names the spare: {}",
        reply.body
    );
}

/// IP4g 3: the list reads the instance profile pool exactly ONCE per request
/// (`actor_of` answers for one call and no other), as the signed-in user: the
/// pool's verbs are the manager's `As` methods, asked as the session's user like
/// the other reads of these routes.
#[tokio::test]
async fn the_list_reads_the_instance_profile_pool_once_as_the_signed_in_user() {
    let app =
        app_for(Fixture::pool(&[("big", 8123)]).ipool(&[("alpha", "big"), ("beta", "default")]));
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        app.actor_of("instance-profiles"),
        Some("alice".to_string()),
        "the pool read is asked as the signed-in user, once"
    );
}

/// IP4g 3: the document reads the instance profile pool exactly once per
/// request, as the signed-in user, beside the record read `instance` comes from.
#[tokio::test]
async fn the_document_reads_the_instance_profile_pool_once_as_the_signed_in_user() {
    let app = app_for(
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .ipool(&[("alpha", "big")]),
    );
    let (reply, _) = app.document("big").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        app.actor_of("instance-profiles"),
        Some("alice".to_string()),
        "the pool read is asked as the signed-in user, once"
    );
}

/// IP4g 4, as the tester decided: a pool the manager cannot read does not fail
/// the server profile read, it answers `usedBy: []`. Chosen over the route's
/// existing error because the brief rules the read stands, because the client's
/// own `used_by` rule says a machine with no pool answers no owner
/// (`crates/core/src/client.rs`), and because a transport of a manager of an
/// older protocol answers `InstanceProfiles` with `ClientError::Other`: an error
/// answer would take the list and every profile's page down for a line the page
/// can live without. The list answers 200, every row named with its `instance`,
/// each with `usedBy: []`.
#[tokio::test]
async fn a_pool_that_cannot_be_read_leaves_the_list_answered_with_no_used_by() {
    let app = app_for(
        Fixture::pool(&[("big", 8123), ("spare", 8124)])
            .used(&[("default", "big")])
            .ipool_fails(ClientError::Io("the pool file went away".into())),
    );
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let rows = reply.json();
    assert_eq!(rows[0]["id"], json!("big"), "{}", reply.body);
    assert_eq!(
        rows[0]["instance"],
        json!("default"),
        "the row keeps what the server pool answered: {}",
        reply.body
    );
    assert_eq!(
        rows[0]["usedBy"],
        json!([]),
        "a pool that cannot be read names no owner: {}",
        reply.body
    );
    assert_eq!(
        rows[1]["usedBy"],
        json!([]),
        "the same for every row: {}",
        reply.body
    );
}

/// IP4g 4: the document of a pool that cannot be read is answered as it is
/// today, with `usedBy: []`. The record's own failure stays the record's
/// failure (`the_document_of_an_unreadable_record_is_the_record_s_failure`):
/// only the pool read degrades.
#[tokio::test]
async fn a_pool_that_cannot_be_read_leaves_the_document_answered_with_no_used_by() {
    let app = app_for(
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .ipool_fails(ClientError::Io("the pool file went away".into())),
    );
    let (reply, _) = app.document("big").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert_eq!(
        doc["usedBy"],
        json!([]),
        "a pool that cannot be read names no owner: {}",
        reply.body
    );
    assert_eq!(
        doc["instance"],
        json!("default"),
        "the record read still names the instance: {}",
        reply.body
    );
    assert_eq!(
        doc["values"]["Port"],
        json!(8123),
        "the form is read as it is today: {}",
        reply.body
    );
}

/// IP4g round 2: the pool read that REFUSES the signed-in user (a member
/// removed from `pai`, the manager re-checking membership at every call) is not
/// a line the page can live without: it is the read's own failure, so the list
/// answers 403 `session-not-administrator` and ends the session that acted, as
/// every other route does through `read_failure`: the next request with the
/// same cookie is 401 `session-required`. Only a pool that cannot be read
/// degrades to `usedBy: []` (the Io pins above).
#[tokio::test]
async fn a_pool_refusing_the_user_is_403_and_ends_the_session_on_the_list() {
    let app = app_for(
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .ipool_fails(ClientError::NotAuthorized),
    );
    let (reply, cookie) = app.list().await;
    reply.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.get("/api/profiles/server", Some(&cookie))
        .await
        .assert_session_required();
}

/// IP4g round 2: the same refusal on the document route: 403
/// `session-not-administrator` with the session ended, not the 200 with
/// `usedBy: []` the degraded read answers.
#[tokio::test]
async fn a_pool_refusing_the_user_is_403_and_ends_the_session_on_the_document() {
    let app = app_for(
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .ipool_fails(ClientError::NotAuthorized),
    );
    let (reply, cookie) = app.document("big").await;
    reply.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.get("/api/profiles/server/big", Some(&cookie))
        .await
        .assert_session_required();
}

// ── V1a: the display names on the reads ──────────────────────────────────

/// V1a: a row carries `name`, the display name `ProfileNames` answers for the
/// profile (its name key, else its id). An id the answer does not hold is its
/// own name, and a row of another kind with the same id is no answer.
#[tokio::test]
async fn v1a_the_list_names_each_row_and_an_id_it_does_not_hold_is_its_id() {
    let fixture = Fixture {
        profiles: Ok(vec![
            profile("big", ENGINE, 8123, &[], None),
            profile("small", ENGINE, 0, &[], None),
        ]),
        ..Fixture::default()
    }
    .names(&[("server", "big", "Office"), ("instance", "small", "Wrong")]);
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
    assert_eq!(
        reply.json(),
        json!([
            {"id": "big", "name": "Office", "engine": ENGINE, "port": 8123, "tags": [], "instance": null, "usedBy": []},
            {"id": "small", "name": "small", "engine": ENGINE, "port": 0, "tags": [], "instance": null, "usedBy": []},
        ]),
        "{}",
        reply.body
    );
}

/// V1a: the document carries the same `name`, its display name or its id.
#[tokio::test]
async fn v1a_the_document_names_the_profile_by_its_display_name_or_its_id() {
    let app = app_for(
        Fixture::pool(&[("big", 8123), ("spare", 8124)]).names(&[("server", "big", "Office")]),
    );
    let (named, _) = app.document("big").await;
    assert_eq!(named.status, StatusCode::OK, "{}", named.body);
    assert_eq!(named.json()["name"], json!("Office"), "{}", named.body);
    let (unnamed, _) = app.document("spare").await;
    assert_eq!(unnamed.status, StatusCode::OK, "{}", unnamed.body);
    assert_eq!(unnamed.json()["name"], json!("spare"), "{}", unnamed.body);
}

/// V1a: a `ProfileNames` that fails leaves every name null and the rest of the
/// list as it is: the list answers 200.
#[tokio::test]
async fn v1a_a_names_read_that_fails_leaves_the_names_null_and_the_rest_as_it_is() {
    let fixture = Fixture {
        profiles: Ok(vec![profile(
            "big",
            ENGINE,
            8123,
            &["gpu"],
            Some("default"),
        )]),
        ..Fixture::default()
    }
    .names_fails(ClientError::Io("the names went away".into()));
    let app = app_for(fixture);
    let (reply, _) = app.list().await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!([
            {"id": "big", "name": null, "engine": ENGINE, "port": 8123, "tags": ["gpu"], "instance": "default", "usedBy": []},
        ]),
        "{}",
        reply.body
    );
}

/// V1a: a `ProfileNames` slower than the bff's bound is answered at the bound,
/// with null names: the list does not wait for it.
#[tokio::test]
async fn v1a_a_names_read_slower_than_the_bound_is_answered_at_the_bound() {
    let fixture = Fixture {
        profiles: Ok(vec![profile("big", ENGINE, 8123, &[], None)]),
        ..Fixture::default()
    }
    .names_hang(Duration::from_millis(600));
    let app = app_for(fixture);
    let started = Instant::now();
    let (reply, _) = app.list().await;
    let took = started.elapsed();
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!([
            {"id": "big", "name": null, "engine": ENGINE, "port": 8123, "tags": [], "instance": null, "usedBy": []},
        ]),
        "{}",
        reply.body
    );
    assert!(
        took < Duration::from_millis(400),
        "answered after {took:?}, not at the {TIMEOUT:?} bound"
    );
}

/// V1a: a `ProfileNames` that refuses the signed-in user is 403
/// `session-not-administrator`, and the session ends, as every other As refusal.
#[tokio::test]
async fn v1a_a_names_read_refusing_the_user_is_403_and_ends_the_session() {
    let fixture = Fixture {
        profiles: Ok(vec![profile("big", ENGINE, 8123, &[], None)]),
        ..Fixture::default()
    }
    .names_fails(ClientError::NotAuthorized);
    let app = app_for(fixture);
    let (reply, cookie) = app.list().await;
    reply.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.get("/api/profiles/server", Some(&cookie))
        .await
        .assert_session_required();
}

// ── Creating a profile ───────────────────────────────────────────────────

/// A create of a free name is 201 `{"id"}`, acts for the signed-in user, and
/// hands the manager the engine, the name and the port of the body.
#[tokio::test]
async fn a_create_answers_201_with_the_id_and_acts_for_the_user() {
    let app = app_for(Fixture::pool(&[("default", 8080)]));
    let (reply, _) = app
        .create(json!({"engine": ENGINE, "id": "big", "port": 8123}))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({"id": "big"}), "{}", reply.body);
    assert_eq!(
        app.calls(),
        vec!["create llama.cpp big 8123"],
        "the verb, with the body's engine, name and port"
    );
    assert_eq!(
        principals_of(&app.principals),
        vec![Some("alice".to_string())],
        "the write acts for the signed-in user"
    );
}

/// A body with no `port`, and one with `port: null`, are a profile at the
/// defaults: the manager is handed port None, the file with no `Port` line.
#[tokio::test]
async fn a_create_with_no_port_is_the_default_file() {
    for body in [
        json!({"engine": ENGINE, "id": "big"}),
        json!({"engine": ENGINE, "id": "big", "port": null}),
    ] {
        let app = app_for(Fixture::pool(&[("default", 8080)]));
        let (reply, _) = app.create(body.clone()).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{body}: {}", reply.body);
        assert_eq!(
            app.calls(),
            vec!["create llama.cpp big -"],
            "{body}: the manager is handed no port"
        );
    }
}

/// A name the engine's rule refuses, and an engine the manager does not serve,
/// are 422 from the bff's own check, with the field the form marks: the
/// manager is not asked, so nothing can be created.
#[tokio::test]
async fn a_create_the_bff_check_refuses_is_422_naming_its_field() {
    let long = "x".repeat(33);
    for (body, key, args, field) in [
        (
            json!({"engine": "vllm", "id": "big", "port": 8123}),
            "unknown-engine",
            vec!["vllm".to_string()],
            "engine",
        ),
        (
            json!({"engine": ENGINE, "id": "X", "port": 8123}),
            "server-profile-bad-id",
            vec!["X".to_string()],
            "id",
        ),
        (
            json!({"engine": ENGINE, "id": "a_b", "port": 8123}),
            "server-profile-bad-id",
            vec!["a_b".to_string()],
            "id",
        ),
        (
            json!({"engine": ENGINE, "id": "../x", "port": 8123}),
            "server-profile-bad-id",
            vec!["../x".to_string()],
            "id",
        ),
        (
            json!({"engine": ENGINE, "id": "", "port": 8123}),
            "server-profile-bad-id",
            vec![String::new()],
            "id",
        ),
        (
            json!({"engine": ENGINE, "id": &long, "port": 8123}),
            "server-profile-bad-id",
            vec![long.clone()],
            "id",
        ),
    ] {
        let app = app_for(Fixture::pool(&[("default", 8080)]));
        let (reply, _) = app.create(body.clone()).await;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        reply.assert_refused(key, &args, field);
        app.assert_no_create(&format!("the bff refused {body}"));
    }
}

/// A port the manager's own `Port` range refuses is 422 with `field` `port`
/// (the form's control) and the check's args, and the manager is not asked.
#[tokio::test]
async fn a_create_with_a_port_out_of_range_is_422_on_port() {
    let range = checks::server_int_range("Port").expect("Port has a range");
    let (lo, hi) = (range.start().to_string(), range.end().to_string());
    for value in [json!(70000), json!(-1), json!(4294967296i64)] {
        let app = app_for(Fixture::pool(&[("default", 8080)]));
        let (reply, _) = app
            .create(json!({"engine": ENGINE, "id": "big", "port": value}))
            .await;
        let text = value.to_string();
        reply.assert_refused(
            "not-whole-number-in-range",
            &["Port", &text, &lo, &hi],
            "port",
        );
        app.assert_no_create(&format!("the bff refused port {value}"));
    }
}

/// `Port` at each edge of its range is created.
#[tokio::test]
async fn a_create_at_the_ports_edges_is_created() {
    for port in [json!(1), json!(65535)] {
        let app = app_for(Fixture::pool(&[("default", 8080)]));
        let (reply, _) = app
            .create(json!({"engine": ENGINE, "id": "big", "port": port}))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{port}: {}", reply.body);
    }
}

/// A body the bff cannot read is 400 `server-profile-malformed`, with the
/// manager not asked: no JSON, an object that is not the shape, an engine or an
/// id that is not a string, a port of a type the read never gives.
#[tokio::test]
async fn a_create_the_bff_cannot_read_is_400_and_asks_nothing() {
    let bodies: Vec<Value> = vec![
        json!([]),
        json!("big"),
        json!(null),
        json!({"id": "big", "port": 8123}),
        json!({"engine": ENGINE, "port": 8123}),
        json!({"engine": 7, "id": "big"}),
        json!({"engine": ENGINE, "id": 7}),
        json!({"engine": null, "id": "big"}),
        json!({"engine": ENGINE, "id": "big", "port": "8123"}),
        json!({"engine": ENGINE, "id": "big", "port": 8123.5}),
        json!({"engine": ENGINE, "id": "big", "port": true}),
        json!({"engine": ENGINE, "id": "big", "port": []}),
        json!({"engine": ENGINE, "id": "big", "from": 7}),
    ];
    for body in bodies {
        let app = app_for(Fixture::pool(&[("default", 8080)]));
        let (reply, _) = app.create(body.clone()).await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{body}: {}",
            reply.body
        );
        assert_eq!(
            reply.json(),
            json!({"key": "server-profile-malformed", "args": []}),
            "{body}: {}",
            reply.body
        );
        app.assert_no_create(&format!("a body the bff cannot read: {body}"));
        assert!(
            !app.calls().iter().any(|c| c.starts_with("copy")),
            "a body the bff cannot read asks no copy: {body}"
        );
    }
}

/// The manager says the name is taken: 409 `client-server-profile-exists`
/// naming it, and the session lives on.
#[tokio::test]
async fn a_create_of_an_existing_profile_is_409_naming_it() {
    let mut fixture = Fixture::pool(&[("big", 8123)]);
    fixture.create = Err(ClientError::ServerProfileExists("big".into()));
    let app = app_for(fixture);
    let (reply, cookie) = app
        .create(json!({"engine": ENGINE, "id": "big", "port": 9000}))
        .await;
    reply.assert_error(
        StatusCode::CONFLICT,
        "client-server-profile-exists",
        &["big"],
    );
    app.session_of(&cookie).await.assert_signed_in_as("alice");
}

// ── Creating a profile as a copy (brief 26 §12 CP.0, ARCHITECTURE.md CP2) ──

/// CP.0: `POST /api/profiles/server` `{"engine", "id", "from"}` copies the
/// source: the manager's `CopyServerProfile` is asked with the body's engine,
/// its source and the new name, for the signed-in user, and the answer is the
/// create's 201 `{"id"}` of the new name. No file is read: the copy is one
/// verb, the secret of the source never crossing the bff.
#[tokio::test]
async fn a_create_with_from_copies_the_source_and_answers_201() {
    let app = app_for(Fixture::pool(&[("big", 8123), ("default", 8080)]));
    let (reply, _) = app
        .create(json!({"engine": ENGINE, "id": "team", "from": "big"}))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({"id": "team"}), "{}", reply.body);
    assert_eq!(
        app.calls(),
        vec!["copy llama.cpp big team"],
        "the copy verb, with the body's engine, source and new name"
    );
    assert_eq!(
        principals_of(&app.principals),
        vec![Some("alice".to_string())],
        "the copy acts for the signed-in user"
    );
}

/// CP.0: a body with no `from` is the create of the defaults as today, and a
/// `from: null` is no source: the create verb is asked, the copy never.
#[tokio::test]
async fn a_create_with_no_from_creates_the_defaults() {
    for body in [
        json!({"engine": ENGINE, "id": "big", "port": 8123}),
        json!({"engine": ENGINE, "id": "big", "port": 8123, "from": null}),
    ] {
        let app = app_for(Fixture::pool(&[("default", 8080)]));
        let (reply, _) = app.create(body.clone()).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{body}: {}", reply.body);
        assert_eq!(
            app.calls(),
            vec!["create llama.cpp big 8123"],
            "{body}: the create verb, naming no source"
        );
    }
}

/// CP.0: the source has no file: the manager's `NoServerProfile` is 422
/// `no-server-profile-named` naming it, marking the `from` field (the copy's
/// control, not the create's `server` one), and the session lives on.
#[tokio::test]
async fn a_copy_of_a_source_the_manager_has_not_is_422_on_the_from_field() {
    let app = app_for(
        Fixture::pool(&[("big", 8123)]).copy_fails(ClientError::NoServerProfile("gone".into())),
    );
    let (reply, cookie) = app
        .create(json!({"engine": ENGINE, "id": "team", "from": "gone"}))
        .await;
    reply.assert_refused("no-server-profile-named", &["gone"], "from");
    app.session_of(&cookie).await.assert_signed_in_as("alice");
}

/// CP.0: the new name is one the engine has: the copy answers the create's
/// 409 `client-server-profile-exists` naming it, and nothing was read.
#[tokio::test]
async fn a_copy_of_a_taken_name_is_409_naming_it() {
    let app = app_for(
        Fixture::pool(&[("big", 8123), ("team", 8124)])
            .copy_fails(ClientError::ServerProfileExists("team".into())),
    );
    let (reply, _) = app
        .create(json!({"engine": ENGINE, "id": "team", "from": "big"}))
        .await;
    reply.assert_error(
        StatusCode::CONFLICT,
        "client-server-profile-exists",
        &["team"],
    );
    assert!(
        !app.calls().iter().any(|c| c.starts_with("read")),
        "a copy reads no file: {:?}",
        app.calls()
    );
}

// ── Deleting a profile ───────────────────────────────────────────────────

/// An unused profile goes: 204 with no body, for the signed-in user, on the
/// engine that holds it.
#[tokio::test]
async fn a_delete_of_an_unused_profile_is_204() {
    let app = app_for(Fixture::pool(&[("default", 8080), ("spare", 8124)]));
    let (reply, _) = app.delete("spare").await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert!(reply.body.is_empty(), "204 with a body: {}", reply.body);
    assert_eq!(
        deletes(&app),
        vec!["delete llama.cpp spare"],
        "the verb, on the profile's engine, naming the profile"
    );
    assert_eq!(
        principals_of(&app.principals),
        vec![Some("alice".to_string())],
        "the write acts for the signed-in user"
    );
}

/// The `delete` verbs the manager was asked, in order.
fn deletes(app: &App) -> Vec<String> {
    let mut calls = app.calls();
    calls.retain(|call| call.starts_with("delete "));
    calls
}

/// An unused Strata profile is deleted in Strata, a llama.cpp one of the same
/// pool in llama.cpp: the manager looks only in the engine the delete names.
#[tokio::test]
async fn a_delete_asks_the_engine_that_holds_the_profile() {
    for (id, engine) in [("srv", "strata"), ("spare", "llama.cpp")] {
        let mut fixture = Fixture::pool(&[("spare", 8124)]);
        if let Ok(rows) = &mut fixture.profiles {
            rows.push(profile("srv", "strata", 23620, &[], None));
        }
        let app = app_for(fixture);
        let (reply, _) = app.delete(id).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{id}: {}", reply.body);
        assert_eq!(
            deletes(&app),
            vec![format!("delete {engine} {id}")],
            "{id}: the engine that holds it"
        );
    }
}

/// A profile an instance's section names is refused: 409
/// `client-server-profile-in-use`, naming the profile and the instance in that
/// order.
#[tokio::test]
async fn a_delete_of_a_profile_in_use_is_409_naming_the_instance() {
    let mut fixture = Fixture::pool(&[("big", 8123)]).used(&[("default", "big")]);
    fixture.delete = Err(ClientError::ServerProfileInUse(
        "big".into(),
        "default".into(),
    ));
    let app = app_for(fixture);
    app.delete("big").await.0.assert_error(
        StatusCode::CONFLICT,
        "client-server-profile-in-use",
        &["big", "default"],
    );
}

/// No such profile: 404 `client-no-server-profile` naming the id, on the
/// delete, the document and the save alike.
#[tokio::test]
async fn a_missing_profile_is_404_naming_it_everywhere() {
    let mut fixture = Fixture::pool(&[("default", 8080)]);
    fixture.delete = Err(ClientError::NoServerProfile("gone".into()));
    let app = app_for(fixture);
    app.delete("gone").await.0.assert_error(
        StatusCode::NOT_FOUND,
        "client-no-server-profile",
        &["gone"],
    );
    let doc = app.document("gone").await.0;
    doc.assert_error(StatusCode::NOT_FOUND, "client-no-server-profile", &["gone"]);
    let saved = app
        .save("gone", json!({"revision": "0", "values": {}}))
        .await
        .0;
    saved.assert_error(StatusCode::NOT_FOUND, "client-no-server-profile", &["gone"]);
}

/// A name the manager refuses is 404 naming it: the rule that keeps a name
/// from building a path outside the engine's directory answers before any file.
#[tokio::test]
async fn a_document_of_a_name_the_manager_refuses_is_404_naming_it() {
    let mut fixture = Fixture::pool(&[("default", 8080)]);
    fixture.read_fail = Some(ClientError::InvalidId);
    let app = app_for(fixture);
    let doc = app.document("X").await.0;
    doc.assert_error(StatusCode::NOT_FOUND, "client-no-server-profile", &["X"]);
}

/// The `instance` of the document comes from the record, so a record the
/// manager cannot read is the record's own failure: never `null`, which would
/// offer a Delete of a profile that is in use.
#[tokio::test]
async fn the_document_of_an_unreadable_record_is_the_record_s_failure() {
    for (failure, status, key) in [
        (
            ClientError::Unavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "client-unavailable",
        ),
        (
            ClientError::Other("no record".into()),
            StatusCode::BAD_GATEWAY,
            "client-other",
        ),
    ] {
        let fixture = Fixture {
            rows: Err(failure),
            ..Fixture::pool(&[("big", 8123)])
        };
        let app = app_for(fixture);
        let doc = app.document("big").await.0;
        doc.assert_error(status, key, &[]);
    }
}

// ── The document and the save ────────────────────────────────────────────

/// The document of a profile an instance uses: today's server document, keyed
/// by the profile's own file, with `instance` naming that instance and
/// `defaults.StateDir` that instance's folder.
#[tokio::test]
async fn the_document_of_a_used_profile_names_its_instance() {
    let app = app_for(Fixture::pool(&[("big", 8123)]).used(&[("default", "big")]));
    let (reply, _) = app.document("big").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    let mut keys: Vec<&str> = doc
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "defaults",
            "instance",
            "interfaces",
            "limits",
            "name",
            "revision",
            "usedBy",
            "values"
        ],
        "the document's members: {}",
        reply.body
    );
    assert_eq!(doc["instance"], json!("default"), "{}", reply.body);
    assert_eq!(
        doc["defaults"]["StateDir"],
        json!(paths::instance_state_dir()
            .join("default")
            .to_string_lossy()),
        "the state folder of the instance that runs it"
    );
    assert_eq!(doc["values"]["Port"], json!(8123), "{}", reply.body);
    let calls = app.calls();
    assert!(
        calls.contains(&"read server@big.ini".to_string()) && calls.contains(&"instances".into()),
        "the profile's own file, and the record for who uses it: {calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c == "read server@default.ini"),
        "the profile is keyed by its own name: {calls:?}"
    );
}

/// An unused profile's document has `instance: null` and no state folder (the
/// folder belongs to whichever instance runs it, so the document shows none).
#[tokio::test]
async fn the_document_of_an_unused_profile_has_no_instance() {
    let app = app_for(Fixture::pool(&[("spare", 8124)]).used(&[("default", "big")]));
    let (reply, _) = app.document("spare").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert_eq!(doc["instance"], json!(null), "{}", reply.body);
    assert_eq!(doc["defaults"]["StateDir"], json!(null), "{}", reply.body);
    assert!(
        !app.calls().iter().any(|c| c.starts_with("status")),
        "an unused profile has no state to read: {:?}",
        app.calls()
    );
}

/// The save of a profile writes that profile's file, at `server@<id>.ini`, with
/// the text the body renders, and 200 answers the new revision and the
/// manager's own answer of its write (IP4e): `running` the ids it says are up,
/// `notConverged` the rows of `{instance, key, args}` it could not bring round.
/// The bff lists no instance and asks no state of its own: the state is the
/// manager's read, the same answer the instance writes give (`ip4_instance_routes.rs`).
#[tokio::test]
async fn the_save_writes_the_profile_s_own_file() {
    let written: Written = Arc::default();
    let app = app_for(
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .state("default", InstanceState::Active)
            .affected(&["default"], &[])
            .writing(written.clone()),
    );
    let (reply, _, _) = app.save_with_port("big", 9000).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let answer = reply.json();
    let got = written_of(&written);
    assert_eq!(
        got.iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        vec!["server@big.ini"],
        "the profile's own file, written once"
    );
    let text = &got[0].1;
    assert!(
        text.contains("Port = 9000"),
        "the body's port is in the text: {text}"
    );
    let mut keys: Vec<&String> = answer.as_object().expect("an object").keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["notConverged", "revision", "running"],
        "the save answers the revision and the affected lists, and nothing \
         else: a JSON object's key order is no behaviour, so the keys are \
         compared sorted"
    );
    assert_eq!(answer["running"], json!(["default"]), "{}", reply.body);
    assert_eq!(answer["notConverged"], json!([]), "{}", reply.body);
    assert_eq!(
        answer["revision"],
        json!(revision_of(text, &REVISION_KEY)),
        "the revision of the text that was written"
    );
    let calls = app.calls();
    assert!(
        calls.contains(&"write-if server@big.ini".to_string()),
        "the write is a compare and swap: {calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c == "read server@default.ini"),
        "the instance's own file is not touched: {calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c.starts_with("status")),
        "the state is the manager's read, not the bff's: {calls:?}"
    );
}

/// The save of a profile no instance runs answers an empty `running` and an
/// empty `notConverged`: the manager's write answered nothing, and the bff asks
/// no instance list and no state on the way to saying so.
#[tokio::test]
async fn the_save_of_an_unused_profile_answers_no_running() {
    let written: Written = Arc::default();
    let app = app_for(
        Fixture::pool(&[("spare", 8124)])
            .used(&[("default", "big")])
            .writing(written.clone()),
    );
    let (reply, _, base) = app.save_with_port("spare", 9000).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!({
            "revision": revision_of(&written_of(&written)[0].1, &REVISION_KEY),
            "running": [],
            "notConverged": []
        }),
        "{}",
        reply.body
    );
    assert_eq!(
        written_of(&written)
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        vec!["server@spare.ini"],
        "the unused profile's own file"
    );
    // Scoped to the save's own calls: the helper's document read is the
    // form's load, and the document reads the record to answer `instance`.
    let calls = app.calls();
    let save_calls = &calls[base..];
    assert!(
        !save_calls.iter().any(|c| c.starts_with("status")),
        "no instance runs it, so no state is asked: {save_calls:?}"
    );
    assert!(
        !save_calls.iter().any(|c| c == "instances"),
        "the save lists no instance in order to answer: {save_calls:?}"
    );
}

/// An instance the manager could not bring round is answered in
/// `notConverged`, named with the manager's key and its args, and is not
/// `running`. The save is still a 200: the write landed.
#[tokio::test]
async fn the_save_answers_the_not_converged_rows_of_the_write() {
    let written: Written = Arc::default();
    let app = app_for(
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .affected(
                &[],
                &[("default", "server-not-responding", &["ctx-size", "8192"])],
            )
            .writing(written.clone()),
    );
    let (reply, _, _) = app.save_with_port("big", 9000).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json()["running"],
        json!([]),
        "an instance the manager cannot read is not running: {}",
        reply.body
    );
    assert_eq!(
        reply.json()["notConverged"],
        json!([{
            "instance": "default",
            "key": "server-not-responding",
            "args": ["ctx-size", "8192"]
        }]),
        "{}",
        reply.body
    );
}

/// The state of the instances is the manager's knowledge, carried by its answer
/// of the write: the bff reads no record of where the profile is served and asks
/// no state, so a record it cannot read is no news for the save. The write
/// landed, the save is a 200, and the lists are the manager's.
#[tokio::test]
async fn the_save_asks_no_record_and_no_state_of_its_own() {
    let written: Written = Arc::default();
    let pool = || {
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .state("default", InstanceState::Active)
            .affected(&["default"], &[])
            .writing(written.clone())
    };
    // The document the form loads, on an app whose record read works: the
    // save sends back that document's revision and values, port changed.
    let loader = app_for(pool());
    let (doc, _) = loader.document("big").await;
    assert_eq!(doc.status, StatusCode::OK, "{}", doc.body);
    let mut values = doc.json()["values"].clone();
    values
        .as_object_mut()
        .expect("the document's values")
        .insert("Port".to_string(), json!(9000));
    // The save, on an app whose record and state reads fail: the save asks
    // neither, so the write lands and the lists are the manager's.
    let app = app_for(Fixture {
        rows: Err(ClientError::Unavailable),
        status_fail: Some(ClientError::Unavailable),
        ..pool()
    });
    let (reply, _) = app
        .save(
            "big",
            json!({ "revision": doc.json()["revision"], "values": values }),
        )
        .await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "the write landed: {}",
        reply.body
    );
    assert_eq!(
        reply.json()["running"],
        json!(["default"]),
        "{}",
        reply.body
    );
    assert_eq!(
        written_of(&written)
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        vec!["server@big.ini"],
        "the record read's failure did not stop the write"
    );
    assert_eq!(
        app.calls(),
        vec![
            "read server@big.ini".to_string(),
            "write-if server@big.ini".to_string()
        ],
        "one read and one compare and swap: the save asks nothing else to \
         answer; the document read is the loader app's form load, not this \
         app's"
    );
}

/// A save whose revision is no longer the file's is the document's 409
/// `server-changed-elsewhere`, and the write never reached the manager.
#[tokio::test]
async fn a_save_of_a_stale_revision_is_409() {
    let written: Written = Arc::default();
    let app = app_for(
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .writing(written.clone()),
    );
    let (doc, _) = app.document("big").await;
    assert_eq!(doc.status, StatusCode::OK, "{}", doc.body);
    let (reply, _) = app
        .save(
            "big",
            json!({"revision": "0000000000000000", "values": doc.json()["values"]}),
        )
        .await;
    reply.assert_error(StatusCode::CONFLICT, "server-changed-elsewhere", &[]);
    assert!(
        written_of(&written).is_empty(),
        "a stale revision wrote: {:?}",
        written_of(&written)
    );
}

/// The old route stays: `GET`/`PUT /api/instances/{id}/server` answer as
/// before, its document with no `instance`, reading the profile the record
/// names for the instance.
#[tokio::test]
async fn the_instance_server_route_still_answers_as_before() {
    let written: Written = Arc::default();
    let app = app_for(
        Fixture::pool(&[("big", 8123)])
            .used(&[("default", "big")])
            .state("default", InstanceState::Active)
            .writing(written.clone()),
    );
    let cookie = app.sign_in().await;
    let reply = app
        .get("/api/instances/default/server", Some(&cookie))
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let doc = reply.json();
    assert!(
        doc.get("instance").is_none(),
        "the old document gained a member: {}",
        reply.body
    );
    assert_eq!(doc["values"]["Port"], json!(8123), "{}", reply.body);
    assert_eq!(
        doc["defaults"]["StateDir"],
        json!(paths::instance_state_dir()
            .join("default")
            .to_string_lossy()),
        "{}",
        reply.body
    );
    let mut values = doc["values"].clone();
    values
        .as_object_mut()
        .expect("the document's values")
        .insert("Port".to_string(), json!(9010));
    let saved = app
        .ask_json(
            Method::PUT,
            "/api/instances/default/server",
            Some(&cookie),
            &json!({"revision": doc["revision"], "values": values}).to_string(),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    assert_eq!(
        saved.json()["running"],
        json!(true),
        "the instance that uses it runs"
    );
    assert_eq!(
        written_of(&written)
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        vec!["server@big.ini"],
        "the instance's profile, as the record names it"
    );
}

// ── The GPUs of the profile: `[Server] Devices` (R2) ────────────────────

/// The profile route carries the GPUs like the instance route: the document
/// gives the file's list, a save of `Devices` lands in the file, and a save of
/// another key keeps it.
#[tokio::test]
async fn the_profile_document_carries_and_keeps_the_devices() {
    let written: Written = Arc::default();
    let text = "[Server]\nPort = 8123\nDevices = CUDA0,ROCm1\n";
    let app = app_for(Fixture {
        files: HashMap::from([("server@big.ini".to_string(), text.to_string())]),
        written: Some(written.clone()),
        ..Fixture::pool(&[("big", 8123)])
    });
    let (reply, _) = app.document("big").await;
    assert_eq!(
        reply.json()["values"]["Devices"],
        json!("CUDA0,ROCm1"),
        "{}",
        reply.body
    );

    let body = |values: Value| {
        json!({
            "revision": revision_of(text, &REVISION_KEY),
            "values": values
        })
    };
    let (reply, _) = app
        .save(
            "big",
            body(json!({ "Port": 9000, "Tags": [], "Devices": "CUDA0,ROCm1" })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let contents = written_of(&written);
    assert_eq!(contents.len(), 1, "{contents:?}");
    assert!(
        contents[0].1.contains("Devices = CUDA0,ROCm1"),
        "the save of Port lost the GPUs: {}",
        contents[0].1
    );

    let (reply, _) = app
        .save(
            "big",
            body(json!({ "Port": 9000, "Tags": [], "Devices": "none" })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let contents = written_of(&written);
    assert_eq!(contents.len(), 2, "{contents:?}");
    assert!(
        contents[1].1.contains("Devices = none"),
        "`none` (CPU only) is a value the save writes: {}",
        contents[1].1
    );
}

/// The same refusal on this route: 422 `device-bad-name` naming the field
/// `Devices`, nothing written.
#[tokio::test]
async fn a_profile_save_of_devices_the_rule_refuses_names_the_field() {
    let written: Written = Arc::default();
    let text = "[Server]\nPort = 8123\n";
    let app = app_for(Fixture {
        files: HashMap::from([("server@big.ini".to_string(), text.to_string())]),
        written: Some(written.clone()),
        ..Fixture::pool(&[("big", 8123)])
    });
    app.save(
        "big",
        json!({
            "revision": revision_of(text, &REVISION_KEY),
            "values": { "Port": 8123, "Tags": [], "Devices": "ROCm0, ROCm1" }
        }),
    )
    .await
    .0
    .assert_refused("device-bad-name", &["Devices", " ROCm1"], "Devices");
    assert!(written_of(&written).is_empty(), "nothing written");
}

/// The marker rule on this route too: a `Devices` value with a `;` or a `#` is
/// 422 `comment-markers`, the field `Devices`, nothing written.
#[tokio::test]
async fn a_profile_save_of_devices_with_a_comment_marker_is_422_comment_markers() {
    for value in ["ROCm0;x", "ROCm0#y"] {
        let written: Written = Arc::default();
        let text = "[Server]\nPort = 8123\n";
        let app = app_for(Fixture {
            files: HashMap::from([("server@big.ini".to_string(), text.to_string())]),
            written: Some(written.clone()),
            ..Fixture::pool(&[("big", 8123)])
        });
        app.save(
            "big",
            json!({
                "revision": revision_of(text, &REVISION_KEY),
                "values": { "Port": 8123, "Tags": [], "Devices": value }
            }),
        )
        .await
        .0
        .assert_refused("comment-markers", &["Devices"], "Devices");
        assert!(
            written_of(&written).is_empty(),
            "{value:?}: nothing written"
        );
    }
}

/// The revision the bff answers for `text` under `key`: SipHash-2-4 of the
/// text under the router's 16 bytes, as `server.rs`'s `revision` computes it.
fn revision_of(text: &str, key: &[u8; 16]) -> String {
    let mut hasher = SipHasher::new_with_key(key);
    hasher.write(text.as_bytes());
    format!("{:016x}", hasher.finish())
}

// ── V1bc: the renames, the creates by name, and the save's revision ──────

/// The id the fake manager draws for a create by name.
const DRAWN: &str = "0a1b2c3d";

/// V1bc: `PUT /api/profiles/server/{id}/name` `{"name": <text>}` answers 204
/// with no body, and the rename is asked as the signed-in user.
#[tokio::test]
async fn v1bc_a_rename_answers_204_as_the_signed_in_user() {
    let app = app_for(Fixture::pool(&[("edge", 9931)]));
    let cookie = app.sign_in().await;
    let reply = app
        .ask_json(
            Method::PUT,
            "/api/profiles/server/edge/name",
            Some(&cookie),
            r#"{"name": "Edge box"}"#,
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(reply.body, "", "204 carries no body");
    assert_eq!(
        app.actor_of("rename-server edge Edge box"),
        Some("alice".to_string())
    );
}

/// V1bc: a rename body that is not exactly `{"name": <text>}` is 400
/// `server-profile-malformed`, and the manager is not asked.
#[tokio::test]
async fn v1bc_a_rename_body_that_is_not_a_name_is_400_and_asks_nothing() {
    let app = app_for(Fixture::pool(&[("edge", 9931)]));
    let cookie = app.sign_in().await;
    let before = app.calls().len();
    for body in [
        r#"{}"#,
        r#"{"name": 5}"#,
        r#"{"name": null}"#,
        r#"{"name": "Edge box", "id": "edge"}"#,
        r#"{"Name": "Edge box"}"#,
        r#"["Edge box"]"#,
    ] {
        app.ask_json(
            Method::PUT,
            "/api/profiles/server/edge/name",
            Some(&cookie),
            body,
        )
        .await
        .assert_error(StatusCode::BAD_REQUEST, "server-profile-malformed", &[]);
    }
    assert_eq!(
        app.calls().len(),
        before,
        "a malformed rename asked the manager"
    );
}

/// V1bc: a rename of a profile the engine has no file for is 404
/// `client-no-server-profile` naming it, as the save answers.
#[tokio::test]
async fn v1bc_a_rename_of_a_profile_the_engine_lacks_is_404_naming_it() {
    let app = app_for(Fixture {
        rename: Err(ClientError::NoServerProfile("ghost".to_string())),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    app.ask_json(
        Method::PUT,
        "/api/profiles/server/ghost/name",
        Some(&cookie),
        r#"{"name": "Ghost box"}"#,
    )
    .await
    .assert_error(
        StatusCode::NOT_FOUND,
        "client-no-server-profile",
        &["ghost"],
    );
}

/// V1bc: a refusal of the name by the manager is 422 with its key and args.
#[tokio::test]
async fn v1bc_a_rename_refused_by_the_manager_is_422_with_its_key_and_args() {
    let app = app_for(Fixture {
        rename: Err(ClientError::Invalid(checks::Refusal {
            key: "profile-bad-name",
            values: vec!["Edge box".to_string()],
        })),
        ..Fixture::default()
    });
    let cookie = app.sign_in().await;
    let reply = app
        .ask_json(
            Method::PUT,
            "/api/profiles/server/edge/name",
            Some(&cookie),
            r#"{"name": "Edge box"}"#,
        )
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.json()["key"], "profile-bad-name", "{}", reply.body);
    assert_eq!(reply.json()["args"], json!(["Edge box"]), "{}", reply.body);
}

/// V1bc: `POST /api/profiles/server` `{"engine", "name"}` with no `id` is the
/// named create with an empty source: 201 with the id the manager drew.
#[tokio::test]
async fn v1bc_a_create_by_name_answers_201_with_the_drawn_id() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let reply = app
        .ask_json(
            Method::POST,
            "/api/profiles/server",
            Some(&cookie),
            r#"{"engine": "llama.cpp", "name": "Edge box"}"#,
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": DRAWN }), "{}", reply.body);
    assert_eq!(
        app.actor_of("create-named llama.cpp Edge box from="),
        Some("alice".to_string())
    );
}

/// V1bc: a named create with `from` names the source the manager copies.
#[tokio::test]
async fn v1bc_a_create_by_name_with_from_names_the_source() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let reply = app
        .ask_json(
            Method::POST,
            "/api/profiles/server",
            Some(&cookie),
            r#"{"engine": "llama.cpp", "name": "Edge box", "from": "default"}"#,
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.json(), json!({ "id": DRAWN }), "{}", reply.body);
    assert_eq!(
        app.actor_of("create-named llama.cpp Edge box from=default"),
        Some("alice".to_string())
    );
}

/// V1bc: a create with both `id` and `name`, or with neither, is 400
/// `server-profile-malformed` and reaches no create.
#[tokio::test]
async fn v1bc_a_create_with_both_or_neither_of_id_and_name_is_400_and_asks_nothing() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let before = app.calls().len();
    for body in [
        r#"{"engine": "llama.cpp", "id": "edge", "name": "Edge box"}"#,
        r#"{"engine": "llama.cpp"}"#,
    ] {
        app.ask_json(Method::POST, "/api/profiles/server", Some(&cookie), body)
            .await
            .assert_error(StatusCode::BAD_REQUEST, "server-profile-malformed", &[]);
    }
    assert_eq!(
        app.calls().len(),
        before,
        "a malformed create asked the manager"
    );
}

/// V1bc, a bug pinned: a save of a named profile answers the revision of the
/// text it sent, but the manager keeps the file's `Name` key (N2), so the file
/// holds another text. The answered revision must be the file's, so the next
/// save with it is 200, not 409 `server-changed-elsewhere`.
#[tokio::test]
async fn v1bc_a_save_of_a_named_profile_answers_the_revision_the_file_holds() {
    let disk = Arc::new(Mutex::new(
        "[Server]\nName = Edge box\nPort = 9931\n".to_string(),
    ));
    let app = app_for(Fixture {
        disk: Some(disk.clone()),
        ..Fixture::default()
    });
    let (doc, cookie) = app.document("edge").await;
    assert_eq!(doc.status, StatusCode::OK, "{}", doc.body);
    let mut values = doc.json()["values"].clone();
    values
        .as_object_mut()
        .expect("the document's values")
        .insert("Port".to_string(), json!(9932));
    let first = app
        .ask_json(
            Method::PUT,
            "/api/profiles/server/edge",
            Some(&cookie),
            &json!({ "revision": doc.json()["revision"], "values": values }).to_string(),
        )
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert!(
        disk.lock().expect("disk").contains("Name = Edge box"),
        "the manager kept the Name key: the premise of this pin"
    );
    let answered = first.json()["revision"].clone();
    let (after, _) = app.document("edge").await;
    assert_eq!(
        after.json()["revision"],
        answered,
        "the save answers the revision of the file it wrote"
    );
    let mut values = after.json()["values"].clone();
    values
        .as_object_mut()
        .expect("the document's values")
        .insert("Port".to_string(), json!(9933));
    let second = app
        .ask_json(
            Method::PUT,
            "/api/profiles/server/edge",
            Some(&cookie),
            &json!({ "revision": answered, "values": values }).to_string(),
        )
        .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
}

// ── V1bc: the name refusals of the rename and the named create ───────────

/// V1bc: a name another profile holds is 409 `profile-name-taken` with its
/// args and the `name` field, on the rename and on the named create.
#[tokio::test]
async fn v1bc_a_taken_name_is_409_with_the_name_field_on_rename_and_create() {
    let refusal = || {
        ClientError::Invalid(checks::Refusal {
            key: "profile-name-taken",
            values: vec!["Edge box".to_string()],
        })
    };
    for (fixture, method, uri, body) in [
        (
            Fixture {
                rename: Err(refusal()),
                ..Fixture::default()
            },
            Method::PUT,
            "/api/profiles/server/edge/name",
            r#"{"name": "Edge box"}"#,
        ),
        (
            Fixture {
                create_named: Err(refusal()),
                ..Fixture::default()
            },
            Method::POST,
            "/api/profiles/server",
            r#"{"engine": "llama.cpp", "name": "Edge box"}"#,
        ),
    ] {
        let app = app_for(fixture);
        let cookie = app.sign_in().await;
        let reply = app.ask_json(method, uri, Some(&cookie), body).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{uri}: {}", reply.body);
        assert_eq!(
            reply.json(),
            json!({"key": "profile-name-taken", "args": ["Edge box"], "field": "name"}),
            "{uri}: {}",
            reply.body
        );
    }
}

/// V1bc: a name the rules refuse is 422 `profile-bad-name` with the `name`
/// field, on the rename and on the named create.
#[tokio::test]
async fn v1bc_a_bad_name_is_422_with_the_name_field_on_rename_and_create() {
    let refusal = || {
        ClientError::Invalid(checks::Refusal {
            key: "profile-bad-name",
            values: vec!["a\tb".to_string()],
        })
    };
    for (fixture, method, uri, body) in [
        (
            Fixture {
                rename: Err(refusal()),
                ..Fixture::default()
            },
            Method::PUT,
            "/api/profiles/server/edge/name",
            r#"{"name": "a b"}"#,
        ),
        (
            Fixture {
                create_named: Err(refusal()),
                ..Fixture::default()
            },
            Method::POST,
            "/api/profiles/server",
            r#"{"engine": "llama.cpp", "name": "a b"}"#,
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
/// `null`, are 400 `server-profile-malformed`, and the manager is not asked.
#[tokio::test]
async fn v1bc_a_name_body_that_is_not_json_or_has_a_null_name_is_400() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let before = app.calls().len();
    for (method, uri, body) in [
        (Method::PUT, "/api/profiles/server/edge/name", "not json"),
        (
            Method::POST,
            "/api/profiles/server",
            r#"{"engine": "llama.cpp", "name": null}"#,
        ),
    ] {
        app.ask_json(method, uri, Some(&cookie), body)
            .await
            .assert_error(StatusCode::BAD_REQUEST, "server-profile-malformed", &[]);
    }
    assert_eq!(
        app.calls().len(),
        before,
        "a malformed body asked the manager"
    );
}

// ── V1e: one names read for the app ──────────────────────────────────────
//
// `GET /api/profiles/names` answers the manager's `ProfileNames` as the
// signed-in user: `{"server", "instance", "model"}`, each the display names of
// that kind's profiles, keyed by id.

/// V1e: the names answer exactly three objects, `server`, `instance` and
/// `model`, each keyed by id, and the one read is made as the signed-in user.
#[tokio::test]
async fn v1e_the_names_answer_three_objects_read_as_the_signed_in_user() {
    let fixture = Fixture::default().names(&[
        ("server", "big", "Office"),
        ("instance", "alpha", "Alpha tuned"),
        ("model", "alpha1", "Model one"),
    ]);
    let seen_as = fixture.names_as.clone();
    let app = app_for(fixture);
    let cookie = app.sign_in().await;
    let reply = app.get("/api/profiles/names", Some(&cookie)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!({
            "server": {"big": "Office"},
            "instance": {"alpha": "Alpha tuned"},
            "model": {"alpha1": "Model one"},
        }),
        "{}",
        reply.body
    );
    let seen = seen_as.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(
        seen,
        vec![Some("alice".to_string())],
        "the names read is one call as the signed-in user"
    );
}

/// V1e: a node with no profiles answers the three keys, each an empty object.
#[tokio::test]
async fn v1e_a_node_with_no_profiles_answers_three_empty_objects() {
    let app = app_for(Fixture::default());
    let cookie = app.sign_in().await;
    let reply = app.get("/api/profiles/names", Some(&cookie)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.json(),
        json!({"server": {}, "instance": {}, "model": {}}),
        "{}",
        reply.body
    );
}

/// V1e: with no session the names answer 401 `session-required`, and the
/// manager is never asked.
#[tokio::test]
async fn v1e_no_session_is_401_and_asks_nothing() {
    let app = app_for(Fixture::default().names(&[("server", "big", "Office")]));
    app.get("/api/profiles/names", None)
        .await
        .assert_session_required();
    app.assert_asked_nothing("GET /api/profiles/names with no session");
}

/// V1e: a refusal of the signed-in user is 403 `session-not-administrator`, and
/// the session ends.
#[tokio::test]
async fn v1e_a_refusal_of_the_user_is_403_and_ends_the_session() {
    let app = app_for(Fixture::default().names_fails(ClientError::NotAuthorized));
    let cookie = app.sign_in().await;
    let reply = app.get("/api/profiles/names", Some(&cookie)).await;
    reply.assert_error(StatusCode::FORBIDDEN, "session-not-administrator", &[]);
    app.session_of(&cookie).await.assert_session_required();
}

/// V1e: no manager at all is 503 `client-unavailable`.
#[tokio::test]
async fn v1e_no_manager_is_503_client_unavailable() {
    let app = app_connecting(|_, _, _| Err(ClientError::Unavailable));
    let cookie = app.sign_in().await;
    let reply = app.get("/api/profiles/names", Some(&cookie)).await;
    reply.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
}

/// V1e: a names read that does not answer inside the bff's bound is 503
/// `client-unavailable`, answered at the bound and not after the manager.
#[tokio::test]
async fn v1e_a_names_read_past_the_bound_is_503_client_unavailable() {
    let app = app_for(Fixture::default().names_hang(Duration::from_millis(600)));
    let cookie = app.sign_in().await;
    let started = Instant::now();
    let reply = app.get("/api/profiles/names", Some(&cookie)).await;
    let took = started.elapsed();
    reply.assert_error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
    assert!(
        took < Duration::from_millis(400),
        "answered after {took:?}, not at the {TIMEOUT:?} bound"
    );
}

/// V1e: any other failure of the read is 502 `client-other`, the manager's
/// detail left out of the body, and the session lives on.
#[tokio::test]
async fn v1e_any_other_failure_is_502_client_other_without_the_detail() {
    let app =
        app_for(Fixture::default().names_fails(ClientError::Other("the pipe went away".into())));
    let cookie = app.sign_in().await;
    let reply = app.get("/api/profiles/names", Some(&cookie)).await;
    reply.assert_error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    app.session_of(&cookie).await.assert_signed_in_as("alice");
}

/// V1e: the names read moves the idle deadline as the other reads do: a read
/// 30 minutes after the sign-in is answered, not refused.
#[tokio::test]
async fn v1e_the_names_read_moves_the_idle_deadline() {
    let app = app_for(Fixture::default().names(&[("server", "big", "Office")]));
    let cookie = app.sign_in().await;
    app.clock.advance(SHORT);
    let reply = app.get("/api/profiles/names", Some(&cookie)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

// ── V2d: a name key never answers as a value ─────────────────────────────

/// V2d, a guard: the server read's `values` are the Server form's keys, which
/// hold no `Name`, so a file that carries one answers it as `name` only.
#[tokio::test]
async fn v2d_a_server_profiles_values_hold_no_name_key() {
    let mut fixture = Fixture::pool(&[("big", 8123)]).names(&[("server", "big", "Office")]);
    fixture.files.insert(
        "server@big.ini".to_string(),
        "[Server]\r\nName = Office\r\nPort = 8123\r\n".to_string(),
    );
    let app = app_for(fixture);
    let (doc, _) = app.document("big").await;
    assert_eq!(doc.status, StatusCode::OK, "{}", doc.body);
    let values = doc.json()["values"].clone();
    let named: Vec<&String> = values
        .as_object()
        .expect("the values object")
        .keys()
        .filter(|key| pai_core::profile_ids::is_name_key(key))
        .collect();
    assert!(named.is_empty(), "name keys in values: {named:?}");
    assert_eq!(doc.json()["name"], json!("Office"), "{}", doc.body);
}
