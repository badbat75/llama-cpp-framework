//! NB7 (`fe/briefs/api-contract.md` "NB7: one model profile for every engine"): the routes that
//! serve one model profile across the engines, through
//! `pai_bff::router_with_session_and_versions_dir` with a fake manager client that holds the
//! record and both pools, applies `UpdateModelProfile` the way the manager does and logs every
//! call, and a fake authenticator: never the bus, pipe, PAM or a GGUF file.
//!
//! The contract pinned here, in a migrated tree (a `model-profiles.ini` record) and in a tree
//! not migrated (the pools only):
//! - `GET /api/profiles/model` rows gain `engines`, one entry per form, one row per profile.
//! - `GET /api/profiles/model/{id}/document` is `{id, name, values, tags, forms, revision, ...}`;
//!   a profile no file holds, and `*`, are 404 `no-model-profile-named`.
//! - `PUT` of it: a stale revision is 409, a body outside the key lists is 400
//!   `model-profiles-malformed` with no write, the save is one `UpdateModelProfile` per form in
//!   the body (llama.cpp first), each carrying the whole neutral values and the whole form, and a
//!   refusal is 422 with `part` and `saved`.
//! - `DELETE .../forms/{engine}`, `?engine=` on `.../model-info`.
//! - MP121.17: the rows have no `engine`, `engineAvailable` or `enabled`, and `GET` and `PUT`
//!   on the profile's own path are not served.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::checks::Refusal;
use pai_core::client::{
    Affected, ClientError, InstanceInfo, InstanceProfileInfo, InstanceState, ManagerClient,
    ManagerFile, ModelFacts, ModelInfoReply, ProfileName, ServerProfileInfo,
};
use pai_core::engine::Engine;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(5);
const CLIENT: &str = "127.0.0.1:53007";
const REVISION_KEY: [u8; 16] = [0; 16];

const LLAMA: &str = "models.ini";
const STRATA: &str = "strata/models.ini";
const RECORD: &str = "model-profiles.ini";
const TAGS: &str = "model-tags.ini";

/// `1111111a` is on both engines, `1111111b` on Strata only, `1111111c` on llama.cpp only,
/// `1111111d` has a record and no form.
const MIGRATED: [(&str, &str); 4] = [
    (
        LLAMA,
        "[1111111a]\nmodel = /m/a.gguf\nn-gpu-layers = 99\n\n[1111111c]\nmodel = /m/c.gguf\n",
    ),
    (
        STRATA,
        "[1111111a]\nnative = /m/a\nspec = 3\n\n[1111111b]\nnative = /m/b\n",
    ),
    (
        RECORD,
        "[1111111a]\ndisplay-name = Alpha\ntemperature = 0.6\ntop-k = 20\n\n[1111111b]\ndisplay-name = Beta\n\n[1111111c]\ndisplay-name = Gamma\n\n[1111111d]\ndisplay-name = Delta\n",
    ),
    (TAGS, "[1111111a]\nTags = coding\n"),
];

/// The same profiles before the migration: the neutral keys sit in each pool section, in the
/// engine's spelling (`temp`, `repeat-penalty` for llama.cpp); `1111111e` holds both spellings.
const PLAIN: [(&str, &str); 3] = [
    (
        LLAMA,
        "[1111111a]\ndisplay-name = Alpha\nmodel = /m/a.gguf\ntemp = 0.6\nrepeat-penalty = 1.1\ntop-k = 20\n\n[1111111e]\nmodel = /m/e.gguf\ntemp = 0.1\ntemperature = 0.9\n",
    ),
    (
        STRATA,
        "[1111111b]\ndisplay-name = Beta\nnative = /m/b\ntemperature = 0.4\nrepetition-penalty = 1.2\n",
    ),
    (TAGS, ""),
];

type Files = Arc<Mutex<BTreeMap<String, String>>>;

#[derive(Default)]
struct Shared {
    files: Files,
    log: Mutex<Vec<String>>,
    /// `(engine, key, values)`: the update the manager refuses on that engine.
    refuse_update: Mutex<Vec<(String, &'static str, Vec<String>)>>,
    /// `(engine, failure)`: the update that fails on that engine, 0 `Changed`, 1 unavailable.
    fail_update: Mutex<Vec<(String, u8)>>,
    /// `(file, from, to)`: another writer's edit, made once after the first update that wrote.
    after_first_write: Mutex<Option<(String, String, String)>>,
    /// What `remove_model_profile_form` answers instead of removing.
    refuse_remove: Mutex<Option<(&'static str, Vec<String>)>>,
}

/// One `UpdateModelProfile` as the manager received it.
#[derive(Debug, PartialEq)]
struct Update {
    engine: String,
    values: Vec<(String, String)>,
    form: Vec<(String, String)>,
    revision: String,
}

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

struct FakeManager {
    shared: Arc<Shared>,
}

fn engine_of(name: &str) -> Engine {
    Engine::from_name(name).expect("a known engine")
}

fn pool_file(engine: Engine) -> &'static str {
    if engine == Engine::Strata {
        STRATA
    } else {
        LLAMA
    }
}

impl FakeManager {
    fn log(&self, line: String) {
        self.shared.log.lock().unwrap().push(line);
    }
    fn file(&self, name: &str) -> String {
        self.shared
            .files
            .lock()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }
}

impl ManagerClient for FakeManager {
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
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.log(format!("read {name}"));
        Ok(self
            .shared
            .files
            .lock()
            .unwrap()
            .get(name)
            .map(|text| ManagerFile {
                text: text.clone(),
                withheld: false,
            }))
    }
    fn write_file(&self, name: &str, _contents: &str, _keep: bool) -> Result<(), ClientError> {
        self.log(format!("write_file {name}"));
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
    fn server_profiles(&self) -> Result<Vec<ServerProfileInfo>, ClientError> {
        Ok(Vec::new())
    }
    fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        Ok(Vec::new())
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(Vec::new())
    }
    fn used_by(&self, _model: &str) -> Result<Vec<String>, ClientError> {
        Ok(Vec::new())
    }
    fn model_origin(
        &self,
        _profile: &str,
    ) -> Result<Option<pai_core::client::ModelOrigin>, ClientError> {
        Ok(None)
    }
    fn profile_names(&self) -> Result<Vec<ProfileName>, ClientError> {
        let mut rows: Vec<ProfileName> = Vec::new();
        for file in [RECORD, LLAMA, STRATA] {
            for section in pai_core::ini::parse_sections(&self.file(file)) {
                if rows.iter().any(|r| r.id == section.id) {
                    continue;
                }
                let name = section
                    .keys
                    .get("display-name")
                    .cloned()
                    .unwrap_or_else(|| section.id.clone());
                rows.push(ProfileName {
                    kind: "model".into(),
                    id: section.id,
                    name,
                });
            }
        }
        Ok(rows)
    }
    fn update_model_profile(
        &self,
        profile: &str,
        engine: &str,
        values: &[(String, String)],
        form: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ClientError> {
        let line = json!({
            "update": profile, "engine": engine, "values": values, "form": form,
            "revision": revision,
        });
        self.log(line.to_string());
        let refused = self
            .shared
            .refuse_update
            .lock()
            .unwrap()
            .iter()
            .find(|(e, _, _)| e == engine)
            .map(|(_, key, args)| Refusal {
                key,
                values: args.clone(),
            });
        if let Some(refusal) = refused {
            return Err(ClientError::Invalid(refusal));
        }
        // The manager's own text rule on the neutral values, before any write.
        for (key, value) in values {
            pai_core::checks::model_value_text(key, value).map_err(ClientError::Invalid)?;
        }
        let failing = self
            .shared
            .fail_update
            .lock()
            .unwrap()
            .iter()
            .find(|(e, _)| e == engine)
            .map(|(_, code)| *code);
        match failing {
            Some(0) => return Err(ClientError::Changed),
            Some(_) => return Err(ClientError::Unavailable),
            None => {}
        }
        let which = engine_of(engine);
        let (record, pool) = (self.file(RECORD), self.file(pool_file(which)));
        let view = pai_core::model_pool::view(which, &record, &pool);
        if pai_core::ini::text::section_text(&view, profile).as_deref() != Some(revision) {
            return Err(ClientError::Changed);
        }
        let mut section = format!("[{profile}]\n");
        for (key, value) in form {
            section.push_str(&format!("{key} = {value}\n"));
        }
        let mut files = self.shared.files.lock().unwrap();
        if files.contains_key(RECORD) {
            let mut next = record;
            for key in pai_core::model_pool::NEUTRAL_KEYS {
                if key != "display-name" {
                    next = pai_core::ini::text::remove_key(&next, profile, key);
                }
            }
            for (key, value) in values {
                next = pai_core::ini::text::set_key(&next, profile, key, value);
            }
            files.insert(RECORD.into(), next);
        } else {
            for (key, value) in values {
                let own = pai_core::model_pool::engine_key(which, key).expect("a neutral key");
                section.push_str(&format!("{own} = {value}\n"));
            }
        }
        files.insert(
            pool_file(which).into(),
            pai_core::ini::text::replace_section(&pool, profile, &section),
        );
        if let Some((file, from, to)) = self.shared.after_first_write.lock().unwrap().take() {
            let text = files[&file].replace(&from, &to);
            files.insert(file, text);
        }
        Ok(Affected::default())
    }
    fn remove_model_profile_form(
        &self,
        profile: &str,
        engine: &str,
    ) -> Result<Affected, ClientError> {
        self.log(format!("remove {profile} {engine}"));
        if let Some((key, args)) = self.shared.refuse_remove.lock().unwrap().clone() {
            return Err(ClientError::Invalid(Refusal { key, values: args }));
        }
        Ok(Affected::default())
    }
    fn model_info_of(&self, profile: &str, engine: &str) -> Result<ModelInfoReply, ClientError> {
        self.log(format!("model_info_of {profile} {engine}"));
        Ok(facts())
    }
    fn model_info(&self, profile: &str) -> Result<ModelInfoReply, ClientError> {
        self.log(format!("model_info {profile}"));
        Ok(facts())
    }
}

fn facts() -> ModelInfoReply {
    ModelInfoReply {
        model: Some("/m/a.gguf".into()),
        info: Some(ModelFacts {
            mtp_heads: 0,
            architecture: None,
            architecture_known: None,
            block_count: 64,
            moe: false,
            expert_count: 0,
            expert_used: 0,
            tensors: Vec::new(),
            tensors_truncated: false,
        }),
        reason: None,
    }
}

struct App {
    router: Router,
    shared: Arc<Shared>,
    _versions: tempfile::TempDir,
}

fn app(files: &[(&str, &str)]) -> App {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, text) in [
        ("llama.cpp", "b5000"),
        ("strata", "0.7.0"),
        ("strata-hip", "0.7.0"),
    ] {
        std::fs::write(dir.path().join(name), text).expect("file");
    }
    let shared = Arc::new(Shared::default());
    for (name, text) in files {
        shared
            .files
            .lock()
            .unwrap()
            .insert(name.to_string(), text.to_string());
    }
    let held = shared.clone();
    let connect: Connect = Arc::new(move |_principal: Option<&str>| {
        Ok(Box::new(FakeManager {
            shared: held.clone(),
        }) as Client)
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let router = pai_bff::router_with_session_and_versions_dir(
        connect,
        TIMEOUT,
        Arc::new(FakeAuth),
        Arc::new(move || *now.lock().unwrap()),
        REVISION_KEY,
        Some(dir.path().to_path_buf()),
    );
    App {
        router,
        shared,
        _versions: dir,
    }
}

impl App {
    async fn sign_in(&self) -> String {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/session")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "username": "alice", "password": "correct horse" }).to_string(),
            ))
            .expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = self.router.clone().oneshot(request).await.expect("answer");
        assert_eq!(response.status(), StatusCode::OK, "signed in");
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("a session cookie")
            .to_str()
            .expect("ascii")
            .split(';')
            .next()
            .expect("name=value")
            .trim()
            .to_string()
    }

    /// One request, signed in or not: the status and the JSON of the answer.
    async fn send(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
        signed_in: bool,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if signed_in {
            builder = builder.header(header::COOKIE, self.sign_in().await);
        }
        let body = match body {
            Some(value) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let mut request = builder.body(body).expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(CLIENT.parse::<SocketAddr>().expect("address")));
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("answered in time")
            .expect("infallible");
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        // The router's own 405 carries no body.
        if text.is_empty() {
            return (status, Value::Null);
        }
        (
            status,
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("not JSON ({e}): {text:?}")),
        )
    }

    async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.send(method, uri, body, true).await
    }

    async fn document(&self, id: &str) -> Value {
        let uri = format!("/api/profiles/model/{id}/document");
        let (status, doc) = self.call(Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{doc}");
        doc
    }

    /// The PUT of a save with the document's current revision.
    async fn save(&self, id: &str, changes: Value) -> (StatusCode, Value) {
        let mut body = changes;
        body["revision"] = self.document(id).await["revision"].clone();
        self.call(
            Method::PUT,
            &format!("/api/profiles/model/{id}/document"),
            Some(body),
        )
        .await
    }

    /// The `UpdateModelProfile` calls the manager received, in order.
    fn updates(&self) -> Vec<Update> {
        self.shared
            .log
            .lock()
            .unwrap()
            .iter()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|v| v.get("update").is_some())
            .map(|v| {
                let pairs = |key: &str| -> Vec<(String, String)> {
                    v[key]
                        .as_array()
                        .expect("pairs")
                        .iter()
                        .map(|p| (p[0].as_str().unwrap().into(), p[1].as_str().unwrap().into()))
                        .collect()
                };
                Update {
                    engine: v["engine"].as_str().unwrap().into(),
                    values: pairs("values"),
                    form: pairs("form"),
                    revision: v["revision"].as_str().unwrap().into(),
                }
            })
            .collect()
    }

    fn calls_starting(&self, prefix: &str) -> usize {
        self.shared
            .log
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.starts_with(prefix))
            .count()
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn engines_of(row: &Value) -> Vec<(String, bool)> {
    row["engines"]
        .as_array()
        .unwrap_or_else(|| panic!("a row with `engines`: {row}"))
        .iter()
        .map(|e| {
            (
                e["id"].as_str().unwrap().into(),
                e["available"].as_bool().unwrap(),
            )
        })
        .collect()
}

fn row<'a>(rows: &'a Value, id: &str) -> &'a Value {
    rows.as_array()
        .expect("rows")
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("a row {id}: {rows}"))
}

fn assert_refused(reply: &(StatusCode, Value), status: StatusCode, key: &str) {
    assert_eq!(
        (reply.0, reply.1["key"].as_str()),
        (status, Some(key)),
        "{}",
        reply.1
    );
}

// ── The list ────────────────────────────────────────────────────────────

/// One row per profile with `engines`, llama.cpp first, `[]` for a record with no form; `model`
/// is the llama.cpp `model`, else the Strata `native`, else empty.
#[tokio::test]
async fn the_list_rows_carry_their_engines_on_a_migrated_node() {
    let app = app(&MIGRATED);
    let (status, rows) = app.call(Method::GET, "/api/profiles/model", None).await;
    assert_eq!(status, StatusCode::OK, "{rows}");
    let ids: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["id"].as_str())
        .filter(|id| id.starts_with("1111111"))
        .collect();
    assert_eq!(ids.len(), 4, "one row per profile, none twice: {ids:?}");
    let both = vec![
        ("llama.cpp".to_string(), true),
        ("strata".to_string(), true),
    ];
    assert_eq!(engines_of(row(&rows, "1111111a")), both);
    assert_eq!(
        engines_of(row(&rows, "1111111b")),
        [("strata".to_string(), true)]
    );
    assert_eq!(
        engines_of(row(&rows, "1111111c")),
        [("llama.cpp".to_string(), true)]
    );
    assert!(engines_of(row(&rows, "1111111d")).is_empty());
    assert_eq!(row(&rows, "1111111a")["model"], "/m/a.gguf");
    assert_eq!(row(&rows, "1111111b")["model"], "/m/b");
    assert_eq!(row(&rows, "1111111d")["model"], "");
    assert_eq!(row(&rows, "1111111a")["tags"], json!(["coding"]));
    assert_eq!(row(&rows, "1111111a")["name"], "Alpha");
}

/// On a node not migrated every row has the one entry of its pool.
#[tokio::test]
async fn the_list_rows_carry_their_engine_on_a_node_not_migrated() {
    let app = app(&PLAIN);
    let (_, rows) = app.call(Method::GET, "/api/profiles/model", None).await;
    assert_eq!(
        engines_of(row(&rows, "1111111a")),
        [("llama.cpp".to_string(), true)]
    );
    assert_eq!(
        engines_of(row(&rows, "1111111b")),
        [("strata".to_string(), true)]
    );
    assert_eq!(row(&rows, "1111111b")["model"], "/m/b");
}

/// MP121.17: no row carries the retired `engine`, `engineAvailable` or `enabled`, on a
/// migrated node or not; a row with no form included.
#[tokio::test]
async fn the_list_rows_carry_no_retired_field() {
    for files in [&MIGRATED[..], &PLAIN[..]] {
        let app = app(files);
        let (status, rows) = app.call(Method::GET, "/api/profiles/model", None).await;
        assert_eq!(status, StatusCode::OK, "{rows}");
        let rows = rows.as_array().expect("rows");
        assert!(!rows.is_empty());
        for row in rows {
            for field in ["engine", "engineAvailable", "enabled"] {
                assert!(row.get(field).is_none(), "`{field}` is retired: {row}");
            }
        }
    }
}

// ── The retired per-engine document and save (MP121.17) ─────────────────

/// The profile's own path serves `DELETE` alone: a `GET` or a `PUT` is the router's 405,
/// signed in or not, and nothing is asked of the manager.
async fn assert_method_not_served(method: Method) {
    let app = app(&MIGRATED);
    for signed_in in [true, false] {
        let body = (method == Method::PUT)
            .then(|| json!({"revision": "0".repeat(64), "values": {"top-k": "10"}}));
        let (status, answer) = app
            .send(
                method.clone(),
                "/api/profiles/model/1111111a",
                body,
                signed_in,
            )
            .await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{answer}");
    }
    assert!(
        app.shared.log.lock().unwrap().is_empty(),
        "the manager is not asked: {:?}",
        app.shared.log.lock().unwrap()
    );
}

#[tokio::test]
async fn the_per_engine_document_is_retired() {
    assert_method_not_served(Method::GET).await;
}

#[tokio::test]
async fn the_per_engine_save_is_retired() {
    assert_method_not_served(Method::PUT).await;
}

// ── The document ────────────────────────────────────────────────────────

#[tokio::test]
async fn a_migrated_document_joins_the_record_and_both_forms() {
    let app = app(&MIGRATED);
    let doc = app.document("1111111a").await;
    assert_eq!(doc["id"], "1111111a");
    assert_eq!(doc["name"], "Alpha");
    assert_eq!(doc["values"], json!({"temperature": "0.6", "top-k": "20"}));
    assert_eq!(doc["tags"], json!(["coding"]));
    assert_eq!(doc["usedBy"], json!([]));
    assert_eq!(doc["shadows"], json!([]));
    let llama = &doc["forms"]["llama.cpp"];
    assert_eq!(llama["available"], true);
    assert_eq!(
        llama["values"],
        json!({"model": "/m/a.gguf", "n-gpu-layers": "99"})
    );
    assert_eq!(llama["projectUrl"], "");
    assert_eq!(llama["origin"], Value::Null);
    assert_eq!(
        doc["forms"]["strata"],
        json!({"available": true, "values": {"native": "/m/a", "spec": "3"}})
    );
    let revision = doc["revision"].as_str().expect("a revision");
    assert_eq!(revision.len(), 64, "SHA-256 in hex: {revision}");
    assert!(revision.bytes().all(|b| b.is_ascii_hexdigit()));
    let only = app.document("1111111b").await;
    assert_eq!(only["forms"]["llama.cpp"], Value::Null);
    assert_eq!(only["values"], json!({}));
    let bare = app.document("1111111d").await;
    assert_eq!(bare["forms"], json!({"llama.cpp": null, "strata": null}));
}

/// The revision covers the record's section and both forms' sections and no other profile's.
#[tokio::test]
async fn the_document_revision_follows_the_profile_and_only_the_profile() {
    let app = app(&MIGRATED);
    let before = app.document("1111111a").await["revision"].clone();
    let edit = |file: &str, from: &str, to: &str| {
        let mut files = app.shared.files.lock().unwrap();
        let text = files[file].replace(from, to);
        files.insert(file.into(), text);
    };
    edit(LLAMA, "/m/c.gguf", "/m/c2.gguf");
    edit(RECORD, "Gamma", "Gamma 2");
    assert_eq!(
        app.document("1111111a").await["revision"],
        before,
        "another profile's edit"
    );
    for (file, from, to) in [
        (RECORD, "0.6", "0.7"),
        (LLAMA, "99", "98"),
        (STRATA, "spec = 3", "spec = 4"),
    ] {
        edit(file, from, to);
        let now = app.document("1111111a").await["revision"].clone();
        assert_ne!(now, before, "an edit of {file}");
        edit(file, to, from);
        assert_eq!(
            app.document("1111111a").await["revision"],
            before,
            "put back"
        );
    }
}

#[tokio::test]
async fn a_document_of_no_profile_is_404_and_the_star_section_is_none() {
    let app = app(&MIGRATED);
    for id in ["1111111f", "*"] {
        let reply = app
            .call(
                Method::GET,
                &format!("/api/profiles/model/{id}/document"),
                None,
            )
            .await;
        assert_refused(&reply, StatusCode::NOT_FOUND, "no-model-profile-named");
    }
}

/// A node not migrated: the neutral keys of the section in the neutral spelling, the name from
/// `display-name`, the form's own keys apart; of two spellings of one key the later line.
#[tokio::test]
async fn a_document_on_a_node_not_migrated_is_built_from_the_pool() {
    let app = app(&PLAIN);
    let doc = app.document("1111111a").await;
    assert_eq!(doc["name"], "Alpha");
    assert_eq!(
        doc["values"],
        json!({"temperature": "0.6", "repetition-penalty": "1.1", "top-k": "20"})
    );
    assert_eq!(
        doc["forms"]["llama.cpp"]["values"],
        json!({"model": "/m/a.gguf"})
    );
    assert_eq!(doc["forms"]["strata"], Value::Null);
    let strata = app.document("1111111b").await;
    assert_eq!(
        strata["values"],
        json!({"temperature": "0.4", "repetition-penalty": "1.2"})
    );
    assert_eq!(
        strata["forms"]["strata"]["values"],
        json!({"native": "/m/b"})
    );
    assert_eq!(strata["forms"]["llama.cpp"], Value::Null);
    let both = app.document("1111111e").await;
    assert_eq!(
        both["values"],
        json!({"temperature": "0.9"}),
        "the later line"
    );
}

#[tokio::test]
async fn the_new_routes_need_a_session() {
    let app = app(&MIGRATED);
    for (method, uri) in [
        (Method::GET, "/api/profiles/model/1111111a/document"),
        (Method::PUT, "/api/profiles/model/1111111a/document"),
        (Method::DELETE, "/api/profiles/model/1111111a/forms/strata"),
    ] {
        let reply = app.send(method, uri, Some(json!({})), false).await;
        assert_refused(&reply, StatusCode::UNAUTHORIZED, "session-required");
    }
    assert!(
        app.shared.log.lock().unwrap().is_empty(),
        "the manager is not asked"
    );
}

// ── The save ────────────────────────────────────────────────────────────

/// A save of both forms and the values: one call per form, llama.cpp first, each with the WHOLE
/// neutral values (the verb replaces them, so the second call must not wipe them) and the whole
/// form, each carrying the manager's revision of its view as the bff read it (the second one
/// after the first write); the answer's revision is the document's new one.
#[tokio::test]
async fn a_save_is_one_call_per_changed_form_with_whole_lists() {
    let app = app(&MIGRATED);
    let (status, answer) = app
        .save(
            "1111111a",
            json!({
                "values": {"temperature": "0.7"},
                "forms": {"llama.cpp": {"n-gpu-layers": "50"}, "strata": {"spec": "4"}},
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let neutral = pairs(&[("temperature", "0.7"), ("top-k", "20")]);
    let updates = app.updates();
    assert_eq!(updates.len(), 2, "{updates:?}");
    assert_eq!(updates[0].engine, "llama.cpp");
    assert_eq!(
        updates[0].values, neutral,
        "the record's values, changed and in order"
    );
    assert_eq!(
        updates[0].form,
        pairs(&[("model", "/m/a.gguf"), ("n-gpu-layers", "50")])
    );
    assert_eq!(updates[1].engine, "strata");
    assert_eq!(
        updates[1].values, neutral,
        "the second call keeps the values too"
    );
    assert_eq!(updates[1].form, pairs(&[("native", "/m/a"), ("spec", "4")]));
    assert!(!updates[0].revision.is_empty() && updates[0].revision != updates[1].revision);
    assert_eq!(
        answer["revision"],
        app.document("1111111a").await["revision"]
    );
    assert_eq!(answer["running"], json!([]));
    assert_eq!(answer["notConverged"], json!([]));
    let after = app.document("1111111a").await;
    assert_eq!(
        after["values"],
        json!({"temperature": "0.7", "top-k": "20"})
    );
    assert_eq!(after["forms"]["strata"]["values"]["spec"], "4");
    assert_eq!(after["forms"]["llama.cpp"]["values"]["n-gpu-layers"], "50");
}

/// `null` removes a key; a body of values alone calls once, on llama.cpp when there is one with
/// its form unchanged, else on Strata.
#[tokio::test]
async fn a_values_only_save_calls_once_on_the_first_form() {
    let app = app(&MIGRATED);
    let (status, answer) = app
        .save("1111111a", json!({"values": {"top-k": null}}))
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let updates = app.updates();
    assert_eq!(updates.len(), 1, "{updates:?}");
    assert_eq!(updates[0].engine, "llama.cpp");
    assert_eq!(updates[0].values, pairs(&[("temperature", "0.6")]));
    assert_eq!(
        updates[0].form,
        pairs(&[("model", "/m/a.gguf"), ("n-gpu-layers", "99")])
    );
    let (status, _) = app
        .save("1111111b", json!({"values": {"top-p": "0.9"}}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let strata = app.updates().pop().expect("a call");
    assert_eq!(strata.engine, "strata");
    assert_eq!(strata.values, pairs(&[("top-p", "0.9")]));
}

#[tokio::test]
async fn a_stale_revision_is_409_and_nothing_is_written() {
    let app = app(&MIGRATED);
    let reply = app
        .call(
            Method::PUT,
            "/api/profiles/model/1111111a/document",
            Some(json!({"revision": "0".repeat(64), "values": {"top-k": "10"}})),
        )
        .await;
    assert_refused(
        &reply,
        StatusCode::CONFLICT,
        "model-profile-changed-elsewhere",
    );
    assert!(app.updates().is_empty());
}

/// Bodies that break the lists are 400 with no write: a key outside its list (a neutral key in a
/// form, `display-name`, an engine key under the other engine), a form the profile lacks, and a
/// body that is not that shape.
#[tokio::test]
async fn a_body_outside_the_key_lists_is_400_with_no_write() {
    let app = app(&MIGRATED);
    let bodies = [
        json!({"values": {"display-name": "X"}}),
        json!({"values": {"temp": "0.5"}}),
        json!({"values": {"model": "/m/x.gguf"}}),
        json!({"forms": {"llama.cpp": {"temp": "0.5"}}}),
        json!({"forms": {"llama.cpp": {"top-k": "10"}}}),
        json!({"forms": {"llama.cpp": {"repeat-penalty": "1.1"}}}),
        json!({"forms": {"strata": {"display-name": "X"}}}),
        json!({"forms": {"strata": {"temperature": "0.5"}}}),
        json!({"forms": {"strata": {"model": "/m/x.gguf"}}}),
        json!({"forms": {"vllm": {"a": "b"}}}),
        json!({"values": "x"}),
        json!({"values": {"top-k": 20}}),
    ];
    for body in bodies {
        let reply = app.save("1111111a", body.clone()).await;
        assert_refused(&reply, StatusCode::BAD_REQUEST, "model-profiles-malformed");
        assert!(app.updates().is_empty(), "{body}");
    }
    let lacks = app
        .save("1111111b", json!({"forms": {"llama.cpp": {"alias": "x"}}}))
        .await;
    assert_refused(&lacks, StatusCode::BAD_REQUEST, "model-profiles-malformed");
    let no_form = app
        .save("1111111d", json!({"values": {"top-k": "10"}}))
        .await;
    assert_refused(&no_form, StatusCode::NOT_FOUND, "no-model-profile-named");
    assert!(app.updates().is_empty());
}

/// Every key Strata's list allows besides the neutral ones is a Strata form key (the list is
/// `strata_cfg::MODEL_KEYS`); the body check never calls it malformed.
#[tokio::test]
async fn every_strata_form_key_is_accepted_by_the_body_check() {
    let app = app(&MIGRATED);
    let neutral = pai_core::model_pool::NEUTRAL_KEYS;
    for key in pai_core::strata_cfg::MODEL_KEYS
        .iter()
        .filter(|k| !neutral.contains(k))
    {
        let (status, body) = app
            .save("1111111a", json!({"forms": {"strata": {*key: "1"}}}))
            .await;
        assert_ne!(
            (status, body["key"].as_str()),
            (StatusCode::BAD_REQUEST, Some("model-profiles-malformed")),
            "{key}: {body}"
        );
    }
}

/// `;` and `#` end a value for every reader of the file: 422 `comment-markers` on the llama.cpp
/// form, as today's save, with no write.
#[tokio::test]
async fn a_llama_form_value_with_a_comment_marker_is_422() {
    let app = app(&MIGRATED);
    let reply = app
        .save(
            "1111111a",
            json!({"forms": {"llama.cpp": {"batch-size": "4 ; x"}}}),
        )
        .await;
    assert_refused(&reply, StatusCode::UNPROCESSABLE_ENTITY, "comment-markers");
    assert!(app.updates().is_empty());
}

fn refusing(engine: &str, key: &'static str, args: &[&str]) -> App {
    let app = app(&MIGRATED);
    app.shared.refuse_update.lock().unwrap().push((
        engine.into(),
        key,
        args.iter().map(|a| a.to_string()).collect(),
    ));
    app
}

/// The manager's refusal of the second form: 422 with `part` the engine of that call and `saved`
/// the engines whose call had written.
#[tokio::test]
async fn a_refusal_of_the_second_form_names_the_part_and_what_was_saved() {
    let app = refusing("strata", "strata-sampling-out-of-range", &["top-k", "0"]);
    let (status, answer) = app
        .save(
            "1111111a",
            json!({"forms": {"llama.cpp": {"n-gpu-layers": "50"}, "strata": {"spec": "4"}}}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["key"], "strata-sampling-out-of-range");
    assert_eq!(answer["part"], "strata");
    assert_eq!(answer["saved"], json!(["llama.cpp"]));
    assert!(answer.get("field").is_some(), "{answer}");
}

/// A refusal that names a neutral key is `part` `model`, with nothing saved before it.
#[tokio::test]
async fn a_refusal_of_a_neutral_value_is_part_model() {
    let app = refusing("llama.cpp", "strata-sampling-out-of-range", &["top-k", "0"]);
    let (status, answer) = app
        .save("1111111a", json!({"values": {"top-k": "0"}}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["part"], "model");
    assert_eq!(answer["field"], "top-k");
    assert_eq!(answer["saved"], json!([]));
}

/// A comment marker in a neutral value is the manager's to refuse: 422 `comment-markers` with
/// `part` `model` and the neutral key as `field`, the first call the only one, no file changed.
#[tokio::test]
async fn a_comment_marker_in_a_neutral_value_is_part_model_and_writes_nothing() {
    for value in ["0.7 ; x", "0.7 # x"] {
        let app = app(&MIGRATED);
        let before = app.shared.files.lock().unwrap().clone();
        let (status, answer) = app
            .save(
                "1111111a",
                json!({
                    "values": {"temperature": value},
                    "forms": {"llama.cpp": {"n-gpu-layers": "50"}, "strata": {"spec": "4"}},
                }),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["key"], "comment-markers", "{answer}");
        assert_eq!(answer["part"], "model", "{answer}");
        assert_eq!(answer["field"], "temperature", "{answer}");
        assert_eq!(answer["saved"], json!([]), "{answer}");
        assert_eq!(app.updates().len(), 1, "{value}");
        assert_eq!(*app.shared.files.lock().unwrap(), before, "{value}");
    }
}

/// The record and the forms spell one id in different letter cases: a read by any spelling
/// answers the record's, and a save names that spelling to the manager while each file's own
/// section supplies and receives its keys, none gaining a second section.
#[tokio::test]
async fn ids_spelled_differently_by_case_are_one_profile_under_the_records_spelling() {
    let app = app(&[
        (LLAMA, "[ABCDEF1A]\nmodel = /m/a.gguf\nn-gpu-layers = 99\n"),
        (STRATA, "[AbCdEf1a]\nnative = /m/a\nspec = 3\n"),
        (
            RECORD,
            "[abcdef1a]\ndisplay-name = Alpha\ntemperature = 0.6\n",
        ),
        (TAGS, ""),
    ]);
    let doc = app.document("ABCDEF1A").await;
    assert_eq!(doc["id"], "abcdef1a", "{doc}");
    assert_eq!(doc["values"], json!({"temperature": "0.6"}), "{doc}");
    assert_eq!(
        doc["forms"]["llama.cpp"]["values"],
        json!({"model": "/m/a.gguf", "n-gpu-layers": "99"}),
        "{doc}"
    );
    assert_eq!(
        doc["forms"]["strata"]["values"],
        json!({"native": "/m/a", "spec": "3"}),
        "{doc}"
    );

    let (status, answer) = app
        .save(
            "AbCdEf1a",
            json!({
                "values": {"temperature": "0.7"},
                "forms": {"llama.cpp": {"n-gpu-layers": "50"}, "strata": {"spec": "4"}},
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let asked: Vec<String> = app
        .shared
        .log
        .lock()
        .unwrap()
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|v| v["update"].as_str().map(str::to_string))
        .collect();
    assert_eq!(asked, ["abcdef1a", "abcdef1a"]);
    let updates = app.updates();
    assert_eq!(
        updates[0].form,
        pairs(&[("model", "/m/a.gguf"), ("n-gpu-layers", "50")])
    );
    assert_eq!(updates[1].form, pairs(&[("native", "/m/a"), ("spec", "4")]));

    let files = app.shared.files.lock().unwrap().clone();
    for (file, key, value) in [
        (RECORD, "temperature", "0.7"),
        (LLAMA, "n-gpu-layers", "50"),
        (STRATA, "spec", "4"),
    ] {
        let sections = pai_core::ini::parse_sections(&files[file]);
        assert_eq!(sections.len(), 1, "{file}: {}", files[file]);
        assert_eq!(
            sections[0].keys.get(key).map(String::as_str),
            Some(value),
            "{file}: {}",
            files[file]
        );
    }
}

/// A node not migrated saves through the same verb: one call on the profile's one form, the
/// neutral values whole in the neutral spelling (the manager writes them in the engine's), the
/// form without the name and the neutral keys, the revision the section as the pool holds it.
#[tokio::test]
async fn a_save_on_a_node_not_migrated_is_one_call_with_neutral_values() {
    let app = app(&PLAIN);
    let (status, answer) = app
        .save("1111111a", json!({"values": {"temperature": "0.7"}}))
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let updates = app.updates();
    assert_eq!(updates.len(), 1, "{updates:?}");
    assert_eq!(updates[0].engine, "llama.cpp");
    assert_eq!(
        updates[0].values,
        pairs(&[
            ("temperature", "0.7"),
            ("repetition-penalty", "1.1"),
            ("top-k", "20")
        ])
    );
    assert_eq!(updates[0].form, pairs(&[("model", "/m/a.gguf")]));
    assert_eq!(
        updates[0].revision,
        "[1111111a]\ndisplay-name = Alpha\nmodel = /m/a.gguf\ntemp = 0.6\nrepeat-penalty = 1.1\ntop-k = 20\n\n"
    );
}

// ── Removing a form ─────────────────────────────────────────────────────

#[tokio::test]
async fn deleting_a_form_asks_the_manager_and_answers_the_affected_lists() {
    let app = app(&MIGRATED);
    let (status, answer) = app
        .call(
            Method::DELETE,
            "/api/profiles/model/1111111a/forms/strata",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer, json!({"running": [], "notConverged": []}));
    assert_eq!(app.calls_starting("remove 1111111a strata"), 1);
}

#[tokio::test]
async fn a_form_an_instance_profile_holds_is_409_assigned() {
    let app = app(&MIGRATED);
    *app.shared.refuse_remove.lock().unwrap() = Some((
        "model-profile-assigned",
        vec!["Alpha".into(), "ip-one, ip-two".into()],
    ));
    let (status, answer) = app
        .call(
            Method::DELETE,
            "/api/profiles/model/1111111a/forms/llama.cpp",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert_eq!(answer["key"], "model-profile-assigned");
    assert_eq!(answer["args"], json!(["Alpha", "ip-one, ip-two"]));
}

#[tokio::test]
async fn deleting_a_form_the_profile_lacks_is_404_and_an_engine_unknown_is_no_route() {
    let app = app(&MIGRATED);
    *app.shared.refuse_remove.lock().unwrap() =
        Some(("no-model-profile-named", vec!["1111111b".into()]));
    let reply = app
        .call(
            Method::DELETE,
            "/api/profiles/model/1111111b/forms/llama.cpp",
            None,
        )
        .await;
    assert_refused(&reply, StatusCode::NOT_FOUND, "no-model-profile-named");
    let before = app.calls_starting("remove ");
    let reply = app
        .call(
            Method::DELETE,
            "/api/profiles/model/1111111a/forms/vllm",
            None,
        )
        .await;
    assert_refused(&reply, StatusCode::NOT_FOUND, "unknown-route");
    assert_eq!(
        app.calls_starting("remove "),
        before,
        "the manager is not asked"
    );
}

// ── The model info of one form ──────────────────────────────────────────

#[tokio::test]
async fn model_info_with_an_engine_asks_that_form() {
    let app = app(&MIGRATED);
    let (status, with) = app
        .call(
            Method::GET,
            "/api/profiles/model/1111111a/model-info?engine=strata",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{with}");
    assert_eq!(with["info"]["blockCount"], 64);
    assert_eq!(app.calls_starting("model_info_of 1111111a strata"), 1);
    let (_, without) = app
        .call(Method::GET, "/api/profiles/model/1111111a/model-info", None)
        .await;
    assert_eq!(without, with, "today's body");
    assert_eq!(
        app.calls_starting("model_info 1111111a"),
        1,
        "today's verb without `engine`"
    );
    let before = app.calls_starting("model_info");
    let bad = app
        .call(
            Method::GET,
            "/api/profiles/model/1111111a/model-info?engine=vllm",
            None,
        )
        .await;
    assert_refused(&bad, StatusCode::BAD_REQUEST, "model-profiles-malformed");
    assert_eq!(
        app.calls_starting("model_info"),
        before,
        "the manager is not asked"
    );
}

// ── A save that stops between its two calls ─────────────────────────────

const BOTH_FORMS: fn() -> Value =
    || json!({"forms": {"llama.cpp": {"n-gpu-layers": "50"}, "strata": {"spec": "4"}}});

/// Another writer changes the Strata form, or the record's neutral values, between the two calls:
/// the save stops with 409 `model-profile-changed-elsewhere`, `saved` names what was written and
/// the second call is never made.
#[tokio::test]
async fn a_change_by_another_writer_between_the_calls_stops_the_save() {
    for (file, from, to) in [
        (STRATA, "spec = 3", "spec = 9"),
        (RECORD, "top-k = 20", "top-k = 30"),
    ] {
        let app = app(&MIGRATED);
        *app.shared.after_first_write.lock().unwrap() = Some((file.into(), from.into(), to.into()));
        let (status, answer) = app.save("1111111a", BOTH_FORMS()).await;
        assert_eq!(status, StatusCode::CONFLICT, "{file}: {answer}");
        assert_eq!(answer["key"], "model-profile-changed-elsewhere", "{file}");
        assert_eq!(answer["saved"], json!(["llama.cpp"]), "{file}: {answer}");
        let updates = app.updates();
        assert_eq!(updates.len(), 1, "{file}: no second call: {updates:?}");
        assert_eq!(updates[0].engine, "llama.cpp");
    }
}

/// `saved` rides on every failure after a partial write, not only on 422: the second call
/// answered `Changed` is 409 and answered unavailable is 503, both with `saved: ["llama.cpp"]`.
#[tokio::test]
async fn saved_rides_on_every_failure_after_a_partial_write() {
    for (code, status, key) in [
        (0, StatusCode::CONFLICT, "model-profile-changed-elsewhere"),
        (1, StatusCode::GATEWAY_TIMEOUT, "client-timeout"),
    ] {
        let app = app(&MIGRATED);
        app.shared
            .fail_update
            .lock()
            .unwrap()
            .push(("strata".into(), code));
        let (got, answer) = app.save("1111111a", BOTH_FORMS()).await;
        assert_eq!(
            (got, answer["key"].as_str()),
            (status, Some(key)),
            "{answer}"
        );
        assert_eq!(answer["saved"], json!(["llama.cpp"]), "{answer}");
        assert_eq!(app.updates().len(), 2, "the second call was made");
    }
}
