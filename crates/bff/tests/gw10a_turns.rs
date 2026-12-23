#![cfg(unix)]
//! GW10a (`fe/briefs/127-engine-switching.md` section 3): the new members of
//! `GET /api/instances` and of `GET /api/gateway/routes`, and `PUT
//! /api/instances/{id}/start-on-request` and `/turns`, over a fake manager and
//! a fake gateway. Never the real bus, pipe or PAM.

mod hermetic;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use pai_bff::session::{AuthError, Authenticator, Identity};
use pai_bff::{Client, Connect};
use pai_core::checks::Refusal;
use pai_core::client::pipe::{read_frame, write_frame};
use pai_core::client::{
    ClientError, InstanceInfo, InstanceState, InstanceSwitching, ManagerClient, ManagerFile,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;

const TIMEOUT: Duration = Duration::from_millis(500);
const DEADLINE: Duration = Duration::from_secs(5);
const A: &str = "aaaaaaaa";
const B: &str = "bbbbbbbb";
const C: &str = "cccccccc";
/// Listed by the manager with no row.
const N: &str = "eeeeeeee";

#[derive(Default)]
struct State {
    rows: Vec<InstanceInfo>,
    calls: Vec<String>,
    /// The principal of each connect.
    asked_as: Vec<Option<String>>,
    /// What both writes answer.
    refuse: Option<ClientError>,
    /// The write is taken and changes nothing.
    ignore: bool,
}

type Shared = Arc<Mutex<State>>;

struct Fake(Shared);

impl ManagerClient for Fake {
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        let state = self.0.lock().unwrap();
        let mut ids: Vec<String> = state.rows.iter().map(|r| r.id.clone()).collect();
        ids.push(N.into());
        Ok(ids)
    }
    fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        Ok(self.0.lock().unwrap().rows.clone())
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Ok(InstanceState::Inactive)
    }
    fn set_instance_gateway_start(&self, id: &str, on: bool) -> Result<(), ClientError> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("start-on-request {id} {on}"));
        if let Some(failure) = s.refuse.clone() {
            return Err(failure);
        }
        let ignore = s.ignore;
        for row in s.rows.iter_mut().filter(|r| r.id == id && !ignore) {
            row.gateway_start = Some(on);
        }
        Ok(())
    }
    fn set_instance_turns(&self, id: &str, with: &[String]) -> Result<(), ClientError> {
        let mut s = self.0.lock().unwrap();
        s.calls.push(format!("turns {id} {}", with.join(",")));
        match s.refuse.clone() {
            Some(failure) => Err(failure),
            None => Ok(()),
        }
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
    fn write_file(&self, _n: &str, _c: &str, _k: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Ok(false)
    }
    fn set_boot_enabled(&self, _id: &str, _e: bool) -> Result<(), ClientError> {
        Ok(())
    }
    fn authenticate(&self, _u: &str, _p: &str) -> Result<(bool, bool), ClientError> {
        Ok((true, true))
    }
}

struct FakeAuth;

impl Authenticator for FakeAuth {
    fn authenticate(&self, user: &str, _password: &str) -> Result<Identity, AuthError> {
        Ok(Identity { user: user.into() })
    }
}

fn row(id: &str, group: Option<&str>, mark: Option<bool>) -> InstanceInfo {
    InstanceInfo {
        id: id.into(),
        engine: "llama.cpp".into(),
        port: 8080,
        converged: true,
        group: group.map(str::to_string),
        gateway_start: mark,
        ..Default::default()
    }
}

fn switching() -> InstanceSwitching {
    InstanceSwitching {
        phase: "stopping".into(),
        target: A.into(),
        stopping: vec![B.into()],
    }
}

struct App {
    router: Router,
    state: Shared,
    cookie: String,
    _dir: tempfile::TempDir,
}

/// The app over `rows`, its gateway answering `synopsis`, `alice` signed in.
async fn app(rows: Vec<InstanceInfo>, synopsis: Value) -> App {
    let dir = tempfile::tempdir().expect("tempdir");
    let socket = dir.path().join("admin.sock");
    let listener = UnixListener::bind(&socket).expect("bind");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            if read_frame(&mut stream).is_ok() {
                let _ = write_frame(&mut stream, synopsis.to_string().as_bytes());
            }
        }
    });
    let state = Shared::default();
    state.lock().unwrap().rows = rows;
    let seen = state.clone();
    let connect: Connect = Arc::new(move |principal: Option<&str>| {
        let principal = principal.map(str::to_string);
        seen.lock().unwrap().asked_as.push(principal);
        Ok(Box::new(Fake(seen.clone())) as Client)
    });
    let router = pai_bff::router_with_gateway(
        hermetic::wrap(connect),
        TIMEOUT,
        Arc::new(FakeAuth),
        Arc::new(std::time::Instant::now),
        [0; 16],
        socket,
    );
    let body = json!({"username": "alice", "password": "x"}).to_string();
    let mut sign_in = Request::builder()
        .method(Method::POST)
        .uri("/api/session")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .expect("request");
    let client: SocketAddr = "127.0.0.1:51000".parse().unwrap();
    sign_in.extensions_mut().insert(ConnectInfo(client));
    let response = router.clone().oneshot(sign_in).await.expect("infallible");
    assert_eq!(response.status(), StatusCode::OK, "signed in");
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_string();
    App {
        router,
        state,
        cookie,
        _dir: dir,
    }
}

impl App {
    async fn ask(
        &self,
        method: Method,
        uri: &str,
        body: &str,
        cookie: bool,
        host: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json");
        if cookie {
            builder = builder.header(header::COOKIE, &self.cookie);
        }
        if let Some(host) = host {
            builder = builder.header(header::HOST, host);
        }
        let request = builder.body(Body::from(body.to_string())).expect("request");
        let response = tokio::time::timeout(DEADLINE, self.router.clone().oneshot(request))
            .await
            .expect("answered in time")
            .expect("infallible");
        let status = response.status();
        let bytes = response.into_body().collect().await.expect("a body");
        let body = serde_json::from_slice(&bytes.to_bytes()).unwrap_or(Value::Null);
        (status, body)
    }

    async fn put(&self, uri: &str, body: &str) -> (StatusCode, Value) {
        self.ask(Method::PUT, uri, body, true, None).await
    }

    async fn get(&self, uri: &str) -> Value {
        let (status, body) = self.ask(Method::GET, uri, "", true, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        body
    }

    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.state.lock().unwrap().calls)
    }

    fn refuse(&self, failure: ClientError) {
        self.state.lock().unwrap().refuse = Some(failure);
    }
}

fn found<'a>(rows: &'a Value, id: &str) -> &'a Value {
    rows.as_array()
        .and_then(|rows| rows.iter().find(|r| r["id"] == id))
        .unwrap_or_else(|| panic!("no row {id} in {rows}"))
}

fn error(key: &str) -> Value {
    json!({"key": key, "args": []})
}

fn invalid(key: &'static str, values: &[&str]) -> ClientError {
    ClientError::Invalid(Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    })
}

#[tokio::test]
async fn gw10a_3_the_instance_list_gains_group_start_on_request_and_switching() {
    let mut a = row(A, Some("llms"), Some(true));
    a.switching = Some(switching());
    // `C`'s keys could not be read.
    let rows = vec![a, row(B, None, Some(false)), row(C, None, None)];
    let app = app(rows, json!({})).await;
    let list = app.get("/api/instances").await;
    let members = |id: &str| {
        let r = found(&list, id);
        for name in ["group", "startOnRequest", "switching"] {
            assert!(r.get(name).is_some(), "{id} has no {name}: {r}");
        }
        (
            r["group"].clone(),
            r["startOnRequest"].clone(),
            r["switching"].clone(),
        )
    };
    let shown = json!({"phase": "stopping", "target": A, "stopping": [B]});
    assert_eq!(members(A), (json!("llms"), json!(true), shown));
    assert_eq!(members(B), (Value::Null, json!(false), Value::Null));
    assert_eq!(members(C), (Value::Null, Value::Null, Value::Null));
    assert_eq!(
        members(N),
        (Value::Null, Value::Null, Value::Null),
        "no row"
    );
}

#[tokio::test]
async fn gw10a_3_start_on_request_writes_as_the_user_and_answers_what_it_reads_back() {
    let app = app(vec![row(A, None, Some(false))], json!({})).await;
    let uri = format!("/api/instances/{A}/start-on-request");
    app.state.lock().unwrap().asked_as.clear();
    let answer = app.put(&uri, r#"{"enabled": true}"#).await;
    assert_eq!(answer, (StatusCode::OK, json!({"enabled": true})));
    assert_eq!(app.calls(), [format!("start-on-request {A} true")]);
    let first = app.state.lock().unwrap().asked_as.first().cloned();
    assert_eq!(first, Some(Some("alice".to_string())));
    app.state.lock().unwrap().ignore = true;
    let answer = app.put(&uri, r#"{"enabled": false}"#).await;
    let want = (StatusCode::OK, json!({"enabled": true}));
    assert_eq!(answer, want, "read back");
}

#[tokio::test]
async fn gw10a_3_turns_writes_the_set_and_answers_204() {
    let app = app(vec![row(A, None, Some(false))], json!({})).await;
    let uri = format!("/api/instances/{A}/turns");
    let body = json!({"with": [B, C]}).to_string();
    let answer = app.put(&uri, &body).await;
    assert_eq!(answer, (StatusCode::NO_CONTENT, Value::Null));
    let answer = app.put(&uri, r#"{"with": []}"#).await;
    assert_eq!(answer.0, StatusCode::NO_CONTENT);
    let calls = [format!("turns {A} {B},{C}"), format!("turns {A} ")];
    assert_eq!(app.calls(), calls);
}

#[tokio::test]
async fn gw10a_3_a_body_that_is_not_the_shape_asks_the_manager_nothing() {
    let app = app(vec![row(A, None, Some(false))], json!({})).await;
    let turns = format!("/api/instances/{A}/turns");
    let want = (StatusCode::BAD_REQUEST, error("instance-malformed"));
    for body in [
        "{}".to_string(),
        "not json".to_string(),
        r#"{"with": "x"}"#.to_string(),
        r#"{"with": [1]}"#.to_string(),
        json!({"with": [A]}).to_string(),
        json!({"with": [B, B]}).to_string(),
    ] {
        assert_eq!(app.put(&turns, &body).await, want, "{body}");
    }
    let start = format!("/api/instances/{A}/start-on-request");
    for body in ["{}", r#"{"enabled": "true"}"#, "not json"] {
        let answer = app.put(&start, body).await;
        assert_eq!(answer.0, StatusCode::BAD_REQUEST, "{body}");
    }
    assert_eq!(app.calls(), Vec::<String>::new());
}

const WRITES: [(&str, &str); 2] = [
    ("start-on-request", r#"{"enabled": true}"#),
    ("turns", r#"{"with": []}"#),
];

#[tokio::test]
async fn gw10a_3_the_two_writes_need_a_session_and_the_right_host() {
    let app = app(vec![row(A, None, Some(false))], json!({})).await;
    for (route, body) in WRITES {
        let uri = format!("/api/instances/{A}/{route}");
        let answer = app.ask(Method::PUT, &uri, body, false, None).await;
        let want = (StatusCode::UNAUTHORIZED, error("session-required"));
        assert_eq!(answer, want, "{route}");
        let host = Some("evil.example");
        let answer = app.ask(Method::PUT, &uri, body, true, host).await;
        let want = (StatusCode::FORBIDDEN, error("request-bad-host"));
        assert_eq!(answer, want, "{route}");
        assert_eq!(app.calls(), Vec::<String>::new(), "{route}");
        let answer = app.put(&uri, body).await;
        assert!(answer.0.is_success(), "{route}: the control {answer:?}");
        app.calls();
    }
}

#[tokio::test]
async fn gw10a_3_a_refused_write_answers_the_neighbours_keys() {
    for (route, body) in WRITES {
        let app = app(vec![row(A, None, Some(false))], json!({})).await;
        let uri = format!("/api/instances/{A}/{route}");
        app.refuse(ClientError::NoInstance);
        let want = (StatusCode::NOT_FOUND, error("client-no-instance"));
        assert_eq!(app.put(&uri, body).await, want, "{route}");
        for (key, args) in [
            ("instance-rekeying", vec!["alpha"]),
            ("exclusive-group-boot", vec!["swift", "llms"]),
        ] {
            app.refuse(invalid(key, &args));
            let want = (StatusCode::CONFLICT, json!({"key": key, "args": args}));
            assert_eq!(app.put(&uri, body).await, want, "{route}");
        }
        app.refuse(ClientError::NotAuthorized);
        let want = (StatusCode::FORBIDDEN, error("session-not-administrator"));
        assert_eq!(app.put(&uri, body).await, want, "{route}");
    }
}

/// One model `m` that each of `backends`, `(id, state, startable)`, holds.
fn synopsis(backends: &[(&str, &str, bool)]) -> Value {
    let backends: Vec<Value> = backends
        .iter()
        .map(|(id, state, startable)| {
            json!({"name": format!("llama.cpp-{id}"), "state": state, "health": "unknown",
                "startable": startable, "models": [{"name": "m", "listed": true, "routed": false}]})
        })
        .collect();
    json!({"done": true, "paths": [{"path": "/v1", "endpoints": []}], "available": ["m"],
        "backends": backends})
}

/// The entry of instance `id` under model `m`.
async fn entry(app: &App, id: &str) -> Value {
    let body = app.get("/api/gateway/routes").await;
    let entry = found(&body["paths"][0]["models"][0]["instances"], id).clone();
    for name in ["startable", "switching"] {
        assert!(entry.get(name).is_some(), "no {name}: {entry}");
    }
    entry
}

#[tokio::test]
async fn gw10a_3_startable_is_false_while_an_unmarked_member_of_the_group_is_up() {
    let target = row(A, Some("llms"), Some(true));
    for (group, mark, state, want) in [
        ("llms", Some(false), "running", false),
        ("llms", Some(false), "starting", false),
        ("llms", Some(false), "stopping", true),
        ("llms", Some(false), "stopped", true),
        ("llms", Some(true), "running", true),
        ("other", Some(false), "running", true),
    ] {
        let rows = vec![target.clone(), row(B, Some(group), mark)];
        let app = app(rows, synopsis(&[(A, "stopped", true), (B, state, false)])).await;
        let got = entry(&app, A).await["startable"].clone();
        assert_eq!(got, json!(want), "{group} {mark:?} {state}");
    }
    // Instances in no group block nobody, and the gateway's `false` stays.
    let rows = vec![
        row(A, None, Some(true)),
        row(B, None, Some(false)),
        row(C, None, Some(false)),
    ];
    let held = [
        (A, "stopped", true),
        (B, "running", false),
        (C, "stopped", false),
    ];
    let app = app(rows, synopsis(&held)).await;
    assert_eq!(entry(&app, A).await["startable"], json!(true));
    assert_eq!(entry(&app, C).await["startable"], json!(false));
}

#[tokio::test]
async fn gw10a_3_the_routes_carry_the_rows_switching() {
    let mut a = row(A, Some("llms"), Some(true));
    a.switching = Some(switching());
    let rows = vec![a, row(C, None, Some(true))];
    let held = [(A, "stopped", true), (C, "stopped", true)];
    let app = app(rows, synopsis(&held)).await;
    let want = json!({"phase": "stopping", "target": A, "stopping": [B]});
    assert_eq!(entry(&app, A).await["switching"], want);
    assert_eq!(entry(&app, C).await["switching"], Value::Null);
}
