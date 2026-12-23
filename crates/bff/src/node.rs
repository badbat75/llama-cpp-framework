//! `GET /api/node`: this host's name, the API's root and the versions the
//! packages installed (slice 13, `ARCHITECTURE.md`), and the host's own facts
//! (slice AN4, "About and node info"): the operating system and kernel, what
//! the node's Vulkan read answered, and one row per GPU with both drivers, all
//! three from the manager's `NodeInfo` asked as the signed-in user. Behind a
//! session, like `GET /api/version`, and it leaves the session's idle deadline
//! where it was, so the node page and the navigation can poll it. The version
//! files are the packages' (`xtask package`), read at each request through
//! [`pai_core::versions::installed`], so an engine upgrade shows without a
//! restart of the service.
//!
//! `GET /api/node/devices`: the node's compute devices as the manager's engine
//! probe read them (G2, `ARCHITECTURE.md`). It is a page read and not a poll:
//! the idle deadline moves, and the list is asked of the manager as the
//! signed-in user, on the probe's bound ([`crate::DEVICES_TIMEOUT`]) rather
//! than a read's, because a cold probe starts the engine on the node.
//!
//! `GET /api/node/model-files`: the node's one models folder as the model-file
//! picker's list (M3 of "Choosing the model file on the web", `ARCHITECTURE.md`,
//! amended by "One models folder for every engine" (3)). A page read like the
//! device list, asked as the signed-in user, on a read's bound: the manager
//! walks the folder, so no engine starts.
//!
//! `GET /api/settings` (NS3, `fe/briefs/36-settings.md` section 2): the manager's
//! `NodeSettings` as [`pai_core::client::node_settings_json`] of the reply, each
//! row carrying the `default` the node uses (brief 55 decision 3). A page read
//! (the idle deadline moves) asked as the bff itself, on a read's bound.
//!
//! `PUT /api/settings/{setting}` (NS4b, `fe/briefs/55-network-saves.md` section
//! 2): one setting written as the signed-in user, through the manager's
//! `SetNodeSettingAs`, the value judged by the manager alone. The value is a
//! literal `ip:port` line or the bind choice with its port (BL5,
//! `ARCHITECTURE.md` "Bind addresses as a choice, and a dynamic port"), and the
//! one setting `gateway` (GQ3, `ARCHITECTURE.md` "Waiting for a place") takes
//! the object of its address and figures as the value, forwarded to the manager
//! member for member. A write of `web.listen` that moves the address answers
//! 200 `{"url"}`, the link of the new address ([`moved_url`], NS5c,
//! `ARCHITECTURE.md` "NS5 as designed on what NS4 built", decision 4;
//! [`moved_bind_url`] for the bind choice).
//!
//! `GET /api/node/interfaces` (BL5): the machine's interfaces as the manager's
//! `NodeInterfaces` lists them, each with its state and its classed addresses:
//! the names a bind choice may hold. A read asked as the bff's own account, as
//! the read `GET /api/node/devices` is asked of the signed-in user.
//!
//! `PUT /api/gateway/enabled` `{"enabled": <bool>}` (NS7b,
//! `fe/briefs/58-gateway-switch.md` section 4): the gateway's unit switched on
//! and off as the signed-in user, through the manager's `SetGatewayEnabledAs`,
//! and the gateway answered as the manager holds it after the call: 200
//! `{"installed", "enabled", "state"}`, a start that failed the unit's `failed`
//! inside the 200.
//!
//! `GET /api/gateway/enabled` (GL1): the gateway's unit as the manager holds it,
//! read through the manager's node settings, the read `GET /api/settings`
//! answers its `gateway` object from; the read has no `As` form, so the manager
//! checks no signed-in user for it. A poll: the session is read without moving
//! its idle deadline, so a page that only polls this signs itself out on time.
//!
//! `GET|POST /api/gateway/keys` and `DELETE /api/gateway/keys/{id}` (GK1,
//! `ARCHITECTURE.md` "Gateway keys from Settings > Gateway"): the gateway's API
//! keys listed, created and deleted as the signed-in user, through the
//! manager's `ListApiKeysAs`, `CreateApiKeyAs` and `DeleteApiKeyAs`. The list
//! and the create answer under `Cache-Control: no-store`; the create's 201 is
//! the one place the key's text exists after the manager's answer, and no
//! route ever retries a create.

use crate::model_profiles::not_administrator;
use crate::origin::body_refusal;
use crate::server::{timeout_answer, WriteState};
use crate::session::{self, Sessions};
use crate::Connect;
use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::Path;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use pai_core::checks::Refusal;
use pai_core::client::ClientError;
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The node's name from the system's host name: the name the navigation
/// shows for this host. An empty host name (a machine that names itself
/// nothing) is `localhost`, the address the bff is reached at.
pub fn name(host: &str) -> String {
    if host.is_empty() {
        "localhost".to_string()
    } else {
        host.to_string()
    }
}

/// The document: `{"name", "api", "version", "engines", "os", "vulkan",
/// "gpus"}`, `engines` each `{"engine", "version",
/// "backends"}` and each backend `{"name", "version"}` (the package's suffix,
/// the display name the web UI's strings). A version of nothing is `null`; an
/// engine with no runtime has `backends: []`, and a host with no engine
/// `engines: []`.
///
/// The last three members are the host's facts as the manager answered them
/// (`host`: [`NodeInfoReply`], the row and text bounds are the manager's, in
/// `pai-core`'s `host` and `vulkan` readers: at most 32 rows, texts of 256 and
/// 128 bytes): `os` `{"name", "version", "kernel"}`, `vulkan` the one word the
/// read answered (`ok`, `none`, `failed`), `gpus` one
/// `{"pci", "vendor", "name", "driver", "version", "vulkan"}` per GPU in the
/// manager's order, each text a string or `null`, the row's `vulkan`
/// `{"driver", "info"}` or `null`.
/// The document carries no live memory (M7, `ARCHITECTURE.md` "Always
/// running, and the node's metrics"): the observer samples it, and the bff's
/// own routes answer it (`/api/node/metrics`). The bff sends every field as
/// it arrived: nothing is renamed, dropped, sorted, capped or judged, so the
/// manager's bounds are the only ones and a page reads one shape. With `host`
/// `None` (the manager answered nothing) the three are `null`, which is the
/// page's "unknown" and not `gpus: []`, a node with no GPU.
pub fn document(
    name: &str,
    engines: &[pai_core::versions::Engine],
    host: Option<&pai_core::client::NodeInfoReply>,
) -> serde_json::Value {
    let engines: Vec<serde_json::Value> = engines
        .iter()
        .map(|engine| {
            serde_json::json!({
                "engine": engine.engine,
                "version": engine.version,
                "backends": engine
                    .backends
                    .iter()
                    .map(|b| serde_json::json!({ "name": b.name, "version": b.version }))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::json!({
        "name": name,
        "api": "/api",
        "version": env!("CARGO_PKG_VERSION"),
        "engines": engines,
        "os": host
            .map(|host| {
                serde_json::json!({
                    "name": host.os.name,
                    "version": host.os.version,
                    "kernel": host.os.kernel,
                })
            })
            .unwrap_or(serde_json::Value::Null),
        "vulkan": host
            .map(|host| serde_json::Value::String(pai_core::vulkan::word(host.vulkan).to_string()))
            .unwrap_or(serde_json::Value::Null),
        "gpus": host
            .map(|host| {
                host.gpus
                    .iter()
                    .map(gpu_row)
                    .collect::<Vec<serde_json::Value>>()
                    .into()
            })
            .unwrap_or(serde_json::Value::Null),
    })
}

/// One GPU row of [`document`], every field as the manager answered it. No
/// memory fields (M7): the observer samples the node's live memory.
fn gpu_row(gpu: &pai_core::vulkan::NodeGpu) -> serde_json::Value {
    serde_json::json!({
        "pci": gpu.pci,
        "vendor": gpu.vendor,
        "name": gpu.name,
        "driver": gpu.driver,
        "version": gpu.version,
        "vulkan": gpu
            .vulkan
            .as_ref()
            .map(|driver| serde_json::json!({ "driver": driver.driver, "info": driver.info }))
            .unwrap_or(serde_json::Value::Null),
    })
}

/// The routes of this module: `GET /api/node`, gated by `sessions` and reading
/// the version files of `versions_dir` (`None`: the install ships none) beside
/// the host's facts the manager answers as the signed-in user, and
/// `GET /api/node/devices`, gated by `sessions` and asking the device list of
/// the manager as the signed-in user. The settings read `GET /api/settings`
/// and the write `PUT /api/settings/{setting}` (NS4b), the write under the
/// manager's write limit among them, and the gateway switch
/// `PUT /api/gateway/enabled` (NS7b), under the same limit, beside its read
/// `GET /api/gateway/enabled` (GL1), a poll on a read's bound. The gateway keys
/// (GK1) join: `GET|POST /api/gateway/keys` and `DELETE /api/gateway/keys/{id}`,
/// the writes under the same limit and the list on a read's bound.
pub(crate) fn routes(
    connect: Connect,
    timeout: std::time::Duration,
    write_timeout: std::time::Duration,
    sessions: Arc<Sessions>,
    versions_dir: Vec<PathBuf>,
) -> axum::Router {
    let devices = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap| {
            let (connect, sessions) = (connect.clone(), sessions.clone());
            devices(connect, sessions, headers)
        }
    };
    let model_files = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap| {
            let (connect, sessions) = (connect.clone(), sessions.clone());
            model_files(connect, sessions, timeout, headers)
        }
    };
    let settings = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap| {
            let (connect, sessions) = (connect.clone(), sessions.clone());
            settings(connect, sessions, timeout, headers)
        }
    };
    let interfaces = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap| {
            let (connect, sessions) = (connect.clone(), sessions.clone());
            interfaces(connect, sessions, timeout, headers)
        }
    };
    let settings_write = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(setting): Path<String>,
              headers: HeaderMap,
              body: Result<Bytes, BytesRejection>| {
            settings_write(
                connect.clone(),
                timeout,
                write_timeout,
                sessions.clone(),
                setting,
                headers,
                body,
            )
        }
    };
    let gateway_enabled = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            gateway_enabled_write(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                headers,
                body,
            )
        }
    };
    let gateway_enabled_read = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap| {
            let (connect, sessions) = (connect.clone(), sessions.clone());
            gateway_enabled_read(connect, sessions, timeout, headers)
        }
    };
    let gateway_keys_list = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap| {
            let (connect, sessions) = (connect.clone(), sessions.clone());
            gateway_keys_list(connect, sessions, timeout, headers)
        }
    };
    let gateway_key_create = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: HeaderMap, body: Result<Bytes, BytesRejection>| {
            gateway_key_create(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                headers,
                body,
            )
        }
    };
    let gateway_key_delete = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, headers: HeaderMap| {
            gateway_key_delete(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                headers,
            )
        }
    };
    axum::Router::new()
        .route(
            "/api/engines",
            axum::routing::get({
                let (sessions, versions_dir) = (sessions.clone(), versions_dir.clone());
                move |headers: HeaderMap| engines(sessions.clone(), versions_dir.clone(), headers)
            }),
        )
        .route(
            "/api/node",
            axum::routing::get(move |headers: HeaderMap| {
                let (connect, sessions, versions_dir) =
                    (connect.clone(), sessions.clone(), versions_dir.clone());
                read(connect, sessions, versions_dir, headers)
            }),
        )
        .route("/api/node/devices", axum::routing::get(devices))
        .route("/api/node/model-files", axum::routing::get(model_files))
        .route("/api/node/interfaces", axum::routing::get(interfaces))
        .route("/api/settings", axum::routing::get(settings))
        .route(
            "/api/settings/{setting}",
            axum::routing::put(settings_write),
        )
        .route(
            "/api/gateway/enabled",
            axum::routing::get(gateway_enabled_read).put(gateway_enabled),
        )
        .route(
            "/api/gateway/keys",
            axum::routing::get(gateway_keys_list).post(gateway_key_create),
        )
        .route(
            "/api/gateway/keys/{id}",
            axum::routing::delete(gateway_key_delete),
        )
}

/// The answer to `GET /api/settings`: 401 `session-required` with no live
/// session, the manager not asked at all; the node's settings as the manager
/// reads them ([`settings_json`] of the reply), asked as the bff itself
/// (`connect(None)`), in one blocking task under a read's bound. 503
/// `client-unavailable` when there is no manager or it answers past the bound,
/// 502 `client-other` for anything else, with no detail.
async fn settings(
    connect: Connect,
    sessions: Arc<Sessions>,
    timeout: std::time::Duration,
    headers: HeaderMap,
) -> Response<Body> {
    if sessions.current(&headers).is_none() {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
    let ask = tokio::task::spawn_blocking(move || connect(None)?.node_settings());
    match tokio::time::timeout(timeout, ask).await {
        Ok(Ok(Ok(reply))) => axum::Json(settings_json(&reply, cfg!(windows))).into_response(),
        Ok(Ok(Err(failure))) => crate::manager_errors::manager_failure(failure, false),
        Ok(Err(_)) => crate::session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
        Err(_) => crate::session::error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]),
    }
}

/// The answer to `GET /api/node/interfaces` (BL5): the machine's interfaces as
/// the manager's `NodeInterfaces` lists them, each with its state, the loopback
/// flag and its classed addresses, in the manager's order, to a signed-in
/// reader. Asked as the bff's own account (`connect(None)`), the read moving no
/// right, in one blocking task under a read's bound. Its failures are the
/// settings read's: 503 `client-unavailable` when there is no manager or it
/// answers past the bound, 502 `client-other` for anything else.
async fn interfaces(
    connect: Connect,
    sessions: Arc<Sessions>,
    timeout: std::time::Duration,
    headers: HeaderMap,
) -> Response<Body> {
    if sessions.current(&headers).is_none() {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
    let ask = tokio::task::spawn_blocking(move || connect(None)?.node_interfaces());
    match tokio::time::timeout(timeout, ask).await {
        Ok(Ok(Ok(list))) => {
            axum::Json(pai_core::client::node_interfaces_json(&list)).into_response()
        }
        Ok(Ok(Err(failure))) => crate::manager_errors::manager_failure(failure, false),
        Ok(Err(_)) => crate::session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
        Err(_) => crate::session::error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]),
    }
}

/// The document of `GET /api/settings`: [`pai_core::client::node_settings_json`]
/// of the reply with each of its rows carrying `default`, the text of the
/// value the node uses when its file says nothing (brief 55 decision 3, NS4c.1):
/// the pai-core constants the manager itself reads the rows from. A row the
/// reply holds no keeps its shape, without the member.
/// On Windows the models-dir row carries `windows: true`, the page's texts there (brief 125).
fn settings_json(reply: &pai_core::client::NodeSettingsReply, windows: bool) -> serde_json::Value {
    let mut doc = pai_core::client::node_settings_json(reply);
    let range = pai_core::node_config::DEFAULT_ENGINE_PORTS;
    let defaults = [
        ("web.listen", pai_core::bff_cfg::INSTALL_LISTEN.to_string()),
        (
            "gateway.listen",
            pai_core::gateway_cfg::DEFAULT_LISTEN.to_string(),
        ),
        (
            "node.engine-ports",
            format!("{}-{}", range.start(), range.end()),
        ),
        (
            "node.models-dir",
            pai_core::paths::default_models_dir().display().to_string(),
        ),
        (
            "web.session-idle",
            pai_core::bff_cfg::SESSION_IDLE.to_string(),
        ),
    ];
    for (name, default) in defaults {
        if let Some(row) = doc["settings"].get_mut(name) {
            row["default"] = json!(default);
        }
    }
    if windows {
        if let Some(row) = doc["settings"].get_mut("node.models-dir") {
            row["windows"] = json!(true);
        }
    }
    doc
}

/// `PUT /api/settings/{setting}` `{"value", "expected"}`, both strings
/// (NS4b, brief 55 section 2): one setting written as the signed-in user, the
/// manager judging the value alone and comparing `expected` with the file's
/// line. 204 with no body once the manager wrote it, except a `web.listen`
/// that moved to another address, which answers 200 `{"url"}`
/// ([`moved_answer`], NS5c). The session gates the write and is its principal
/// (`connect(Some(user))`); a setting outside the four names
/// `GET /api/settings` answers, the one setting `gateway` beside them (GQ3,
/// outside the closed list until its row joins `NodeSettings`), is the route's
/// own 404 `node-setting-unknown`, the manager not asked; a body the bff
/// cannot read is 400 `settings-malformed` and the manager is not asked; the
/// session check runs first, so with no session such a body is 401. A body
/// over `origin::MAX_BODY` is the extractor's 413, answered before the manager is
/// connected to. The write runs under the write's limit: a time limit answers
/// 503 while the write was never handed over the manager and 504
/// `client-timeout` once it was, the file's outcome unknown
/// ([`settings_failure`]). The value is a literal `ip:port` line (NS4b) or the
/// bind choice with its port (BL5), the two one choice ([`SettingValue`]), or
/// for the `gateway` setting (GQ3) the object of its address and figures as it
/// came, forwarded to the manager member for member, `null` kept; a
/// `web.listen` write that moved answers the new address's url either way
/// ([`moved_answer`], [`moved_bind_answer`]).
#[allow(clippy::too_many_arguments)]
async fn settings_write(
    connect: Connect,
    timeout: std::time::Duration,
    write_timeout: std::time::Duration,
    sessions: Arc<Sessions>,
    setting: String,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response<Body> {
    let Some((session, identity)) = sessions.current(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "settings-malformed"),
    };
    let Some((value, expected)) = setting_pair(&setting, &headers, &body) else {
        return session::error(StatusCode::BAD_REQUEST, "settings-malformed", &[]);
    };
    // The one setting `gateway` is outside the closed list
    // ([`pai_core::node_settings::GATEWAY`]): the manager routes the name to
    // its own write.
    if setting != pai_core::node_settings::GATEWAY
        && pai_core::node_settings::Setting::from_name(&setting).is_none()
    {
        return keyed(
            StatusCode::NOT_FOUND,
            "node-setting-unknown",
            &[setting.as_str()],
        );
    }
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    // The write's name travels to the task; the failure mapping below names
    // the same setting for the 422's `field`.
    let written = setting.clone();
    let write_value = value.text();
    let write_expected = expected.clone();
    // The connect the moved url's interface list is read with, once the write
    // landed (BL5).
    let read_connect = connect.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<(), ClientError> {
        let client = connect(Some(user.as_str()))?;
        if !mine.may_write() {
            return Ok(());
        }
        client.set_node_setting(&written, &write_value, &write_expected)?;
        mine.landed();
        Ok(())
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(()))) => match value {
            SettingValue::Literal(value) => moved_answer(&setting, &value, &expected, &headers),
            SettingValue::Bind { bind, port } => {
                moved_bind_answer(read_connect, timeout, &setting, &bind, port, &headers).await
            }
            // The gateway's one save never moves the bff's own address: 204,
            // as every other write that moved nothing (GQ3).
            SettingValue::Gateway(_) => StatusCode::NO_CONTENT.into_response(),
        },
        Ok(Ok(Err(failure))) => {
            settings_failure(&sessions, &session, failure, state.sent(), &setting)
        }
        Err(_) => timeout_answer(state.timed_out(), StatusCode::NO_CONTENT.into_response()),
        Ok(Err(_)) => session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// The answer to a settings write the manager took (NS5c, `ARCHITECTURE.md` "NS5
/// as designed on what NS4 built", decision 4): 200 `{"url": <url>}` when the
/// write moved `web.listen` to another address, the url of the new one
/// ([`moved_url`], its `Host` the request's, which the guard has accepted; a
/// request with no `Host` names no host, and `localhost` is the one the bff is
/// reached at on every machine); 204 with no body for every other write, and
/// for a `web.listen` whose value equals `expected` once an empty one is read
/// as the install's address, which moved nothing. An empty value is the
/// install's address, [`pai_core::bff_cfg::INSTALL_LISTEN`], as the manager
/// writes it; a written value is the address the manager judged
/// (`checks::component_listen` parses it), so it parses here.
fn moved_answer(setting: &str, value: &str, expected: &str, headers: &HeaderMap) -> Response<Body> {
    // The value as the manager writes it: an empty one is the install's
    // address, so the comparison with `expected` reads that address, not the
    // empty text.
    let written = if value.is_empty() {
        pai_core::bff_cfg::INSTALL_LISTEN.to_string()
    } else {
        value.to_string()
    };
    if setting != "web.listen" || written == expected {
        return StatusCode::NO_CONTENT.into_response();
    }
    // A written value is the address the manager judged
    // (`checks::component_listen` parses it), so it parses here.
    let new = written.parse().unwrap_or(pai_core::bff_cfg::INSTALL_LISTEN);
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    (
        StatusCode::OK,
        axum::Json(json!({ "url": moved_url(new, host) })),
    )
        .into_response()
}

/// The url the web UI moves to after its own address changed (NS5c): the new
/// address as a link. A specific IP gives that literal (an IPv6 one in
/// brackets); the wildcard (`0.0.0.0`, `[::]`) gives the request's `Host` name
/// or literal without its port, the new port taking its place; a loopback
/// address gives its own literal whatever the `Host` names. An empty
/// `host`, a request with no `Host` header, gives `localhost`, the address the
/// bff is reached at on every machine.
pub(crate) fn moved_url(new: SocketAddr, host: &str) -> String {
    let host = if host.is_empty() { "localhost" } else { host };
    let authority = match new.ip() {
        IpAddr::V4(v4) if v4.is_unspecified() => host_without_port(host),
        IpAddr::V6(v6) if v6.is_unspecified() => host_without_port(host),
        IpAddr::V6(v6) if v6.is_loopback() => "[::1]".to_string(),
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    };
    format!("http://{authority}:{}/", new.port())
}

/// The `Host` line's host without its port: a bracketed IPv6 literal keeps its
/// brackets, a name or an IPv4 literal drops what follows the last colon.
fn host_without_port(host: &str) -> String {
    if let Some(rest) = host.strip_prefix('[') {
        match rest.find(']') {
            Some(end) => host[..end + 2].to_string(),
            None => host.to_string(),
        }
    } else {
        match host.rfind(':') {
            Some(colon) => host[..colon].to_string(),
            None => host.to_string(),
        }
    }
}

/// The answer to a `web.listen` write whose value was a bind choice (BL5):
/// 200 `{"url": <url>}` with the url of the new address ([`moved_bind_url`]),
/// the choice resolved over the manager's interface list read here as the
/// bff's own account on a read's bound: the write landed, so the read only
/// answers where to point the browser, and a manager that does not answer the
/// list gives the loopback literal, the address the bff is reached at on every
/// machine. 204 with no body for every other setting.
async fn moved_bind_answer(
    connect: Connect,
    timeout: std::time::Duration,
    setting: &str,
    bind: &str,
    port: u64,
    headers: &HeaderMap,
) -> Response<Body> {
    if setting != "web.listen" {
        return StatusCode::NO_CONTENT.into_response();
    }
    let ask = tokio::task::spawn_blocking(move || -> Vec<pai_core::bind::Interface> {
        connect(None)
            .ok()
            .and_then(|client| client.node_interfaces().ok())
            .map(|list| {
                list.iter()
                    .map(|iface| pai_core::bind::Interface {
                        name: iface.name.clone(),
                        addrs: iface.addresses.iter().map(|addr| addr.ip).collect(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    });
    let interfaces = tokio::time::timeout(timeout, ask)
        .await
        .ok()
        .and_then(|joined| joined.ok())
        .unwrap_or_default();
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    // The manager judged the port before the write, so it is one.
    let port = u16::try_from(port).unwrap_or_default();
    (
        StatusCode::OK,
        axum::Json(json!({ "url": moved_bind_url(bind, port, &interfaces, host) })),
    )
        .into_response()
}

/// The url the web UI moves to after its bind choice changed it (BL5,
/// ARCHITECTURE.md "Bind addresses as a choice, and a dynamic port", (4)):
/// `all` as the wildcard rule gives it ([`moved_url`]); `localhost` the
/// loopback literal, whatever the `Host` names; an interface choice the
/// request's `Host` when it is a literal among the choice's addresses, else
/// the choice's first address; the loopback literal when the choice resolves
/// to no address now. An IPv6 one is in brackets.
fn moved_bind_url(
    bind: &str,
    port: u16,
    interfaces: &[pai_core::bind::Interface],
    host: &str,
) -> String {
    let host = if host.is_empty() { "localhost" } else { host };
    let parsed = match pai_core::bind::parse(bind) {
        Ok(parsed) => parsed,
        // The manager judged the value before the write, so it parses; a value
        // it does not hold gives the loopback literal, the address the bff is
        // reached at on every machine.
        Err(_) => return format!("http://127.0.0.1:{port}/"),
    };
    let authority = match &parsed {
        pai_core::bind::Bind::All => host_without_port(host),
        pai_core::bind::Bind::Members(members)
            if members.as_slice() == [pai_core::bind::Member::Localhost] =>
        {
            "127.0.0.1".to_string()
        }
        pai_core::bind::Bind::Members(_) => {
            let resolved = pai_core::bind::resolve(&parsed, interfaces);
            let ip = host_ip(host)
                .filter(|ip| resolved.contains(ip))
                .or_else(|| resolved.first().copied())
                .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
            authority_of(ip)
        }
    };
    format!("http://{authority}:{port}/")
}

/// The `Host` line's host as an IP literal: a name, or a host the line carries
/// without a port, is None.
fn host_ip(host: &str) -> Option<IpAddr> {
    let host = host_without_port(host);
    let host = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(&host);
    host.parse().ok()
}

/// An IP as a url's authority: an IPv6 one in brackets.
fn authority_of(ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) => format!("[{v6}]"),
        IpAddr::V4(v4) => v4.to_string(),
    }
}

/// The value of a settings write: a literal `ip:port` line (NS4b), or the bind
/// choice with its port (BL5, ARCHITECTURE.md "Bind addresses as a choice, and
/// a dynamic port"), which the manager reads as the JSON object of the two, or
/// the `gateway` save's object as it came (GQ3), forwarded to the manager
/// member for member, `null` kept.
enum SettingValue {
    Literal(String),
    Bind { bind: String, port: u64 },
    Gateway(Value),
}

impl SettingValue {
    /// The value as the manager takes it on the wire: the literal as written,
    /// the JSON object text of the bind and the port, or the gateway object as
    /// it came.
    fn text(&self) -> String {
        match self {
            SettingValue::Literal(value) => value.clone(),
            SettingValue::Bind { bind, port } => json!({ "bind": bind, "port": port }).to_string(),
            SettingValue::Gateway(value) => value.to_string(),
        }
    }
}

/// The `{"value", "expected"}` pair of a JSON body, or None: both keys,
/// `expected` a string, and `value` either a string or an object of `bind` (a
/// string) and `port` (a number), or, for the `gateway` setting (GQ3), any
/// JSON at all, the manager judging it alone and refusing a shape it does not
/// hold. A body of any other shape (a key missing, a value of another type, a
/// document that is not an object, no JSON) is None.
fn setting_pair(setting: &str, headers: &HeaderMap, body: &[u8]) -> Option<(SettingValue, String)> {
    let doc = session::json_body(headers, body)?;
    let expected = doc.get("expected")?.as_str()?.to_string();
    let value = if setting == pai_core::node_settings::GATEWAY {
        // GQ3: the gateway's one save takes the object of its address and
        // figures as they came, member for member, `null` kept; any other
        // value travels too, and the manager refuses it.
        SettingValue::Gateway(doc.get("value")?.clone())
    } else {
        match doc.get("value")? {
            Value::String(value) => SettingValue::Literal(value.clone()),
            Value::Object(_) => SettingValue::Bind {
                bind: doc.get("value")?.get("bind")?.as_str()?.to_string(),
                port: doc.get("value")?.get("port")?.as_u64()?,
            },
            _ => return None,
        }
    };
    Some((value, expected))
}

/// `{"key", "args"}` at `status`.
fn keyed(status: StatusCode, key: &str, args: &[&str]) -> Response<Body> {
    (status, axum::Json(json!({ "key": key, "args": args }))).into_response()
}

/// The answer to a settings write that failed (brief 55 section 2): the
/// manager's refusal of the value is 422 with the check's key, its values and
/// `field` the setting's name, and the session of the writer lives on (a
/// refusal of a value is no refusal of the user), except `node-models-dir-busy`
/// (a download is running, NS6), which is 409 with no `field` as
/// `node-setting-changed` is, and the `gateway` save's refusals, which name
/// the JSON member they belong to ([`gateway_setting_refusal`], GQ3); an
/// address in use as `instances.rs` maps it, at 422; a stale `expected` (the
/// manager's `Changed`) is 409 `node-setting-changed`; the service manager's
/// refusal is 502 `client-service-failed`, its message out of the body; the
/// manager refusing the signed-in user is 403 `session-not-administrator` and
/// the session ends; the rest the manager's failures
/// ([`crate::manager_errors::manager_failure`], `write_asked` the shared
/// state's word that the write was sent).
fn settings_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
    setting: &str,
) -> Response<Body> {
    match failure {
        ClientError::Invalid(refusal) if refusal.key == "node-models-dir-busy" => {
            keyed(StatusCode::CONFLICT, "node-models-dir-busy", &[])
        }
        ClientError::Invalid(refusal) if setting == pai_core::node_settings::GATEWAY => {
            gateway_setting_refusal(refusal)
        }
        ClientError::Invalid(refusal) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({
                "key": refusal.key,
                "args": refusal.values,
                "field": setting,
            })),
        )
            .into_response(),
        ClientError::AddressInUse(holder) if holder == pai_core::bff_cfg::SERVICE_NAME => {
            keyed(StatusCode::UNPROCESSABLE_ENTITY, "bff-port-in-use", &[])
        }
        ClientError::AddressInUse(holder) if holder == pai_core::gateway_cfg::SERVICE_NAME => {
            keyed(StatusCode::UNPROCESSABLE_ENTITY, "gateway-port-in-use", &[])
        }
        ClientError::AddressInUse(instance) => keyed(
            StatusCode::UNPROCESSABLE_ENTITY,
            "address-in-use",
            &[instance.as_str()],
        ),
        ClientError::Changed => keyed(StatusCode::CONFLICT, "node-setting-changed", &[]),
        ClientError::NotAuthorized => not_administrator(sessions, session),
        ClientError::Service(message) => {
            crate::manager_errors::service_failed("node setting write", &message)
        }
        other => crate::manager_errors::manager_failure(other, write_asked),
    }
}

/// The answer to a `gateway` save's refusal (GQ3, ARCHITECTURE.md "Waiting for
/// a place"): 422 with the key and its values, `field` the JSON member the key
/// belongs to, the figures' and the keepalive's keys their members, the bind
/// choice's keys `bind` and the address's two `port`; no `field` for the keys
/// that name no member (the value's shape, the gateway not installed, and any
/// other the map names none), as the instance routes answer a check with no
/// control of the form to mark.
fn gateway_setting_refusal(refusal: Refusal) -> Response<Body> {
    let field = match refusal.key {
        "gateway-in-flight-invalid" => Some("inFlight"),
        "gateway-queue-length-invalid" => Some("queueLength"),
        "gateway-queue-wait-invalid" => Some("queueWait"),
        "gateway-body-size-invalid" => Some("bodySize"),
        "gateway-affinity-ttl-invalid" => Some("affinityTtl"),
        "gateway-keepalive-invalid" => Some("keepalive"),
        "gateway-keepalive-idle-invalid" => Some("keepaliveIdle"),
        "gateway-keepalive-interval-invalid" => Some("keepaliveInterval"),
        "gateway-keepalive-count-invalid" => Some("keepaliveCount"),
        // The one switching refusal: its first value is the member.
        "gateway-switch-invalid" => refusal.values.first().map(String::as_str),
        "node-listen-invalid" | "node-port-in-engine-range" => Some("port"),
        _ if refusal.key.starts_with("bind-") => Some("bind"),
        _ => None,
    };
    let body = match field {
        Some(field) => json!({
            "key": refusal.key,
            "args": refusal.values,
            "field": field,
        }),
        None => json!({
            "key": refusal.key,
            "args": refusal.values,
        }),
    };
    (StatusCode::UNPROCESSABLE_ENTITY, axum::Json(body)).into_response()
}

/// `GET /api/gateway/enabled` (GL1): the gateway's unit as the manager holds it,
/// read through the manager's node settings, the same read `GET /api/settings`
/// answers its `gateway` object from. The read has no `As` form: the manager
/// checks no signed-in user for it, exactly as for `GET /api/settings`; the
/// bff's session check is the only gate. A poll: the session is read without
/// moving its idle deadline ([`Sessions::peeked`]), so a page that only polls
/// this signs itself out on time. 200 `{"installed", "enabled", "state",
/// "open"}`, every field the manager's, passed through unchanged: a gateway the
/// manager says is not installed answers `installed: false`, not an error. Its
/// failures are the reads' ([`crate::model_profiles::read_answer`]): 403
/// `session-not-administrator` and the session ended on a refusal, kept
/// defensive (the manager checks no signed-in user for this read), 503
/// `client-unavailable` when there is no manager or it answers past the bound,
/// 502 `client-other` for anything else.
async fn gateway_enabled_read(
    connect: Connect,
    sessions: Arc<Sessions>,
    timeout: std::time::Duration,
    headers: HeaderMap,
) -> Response<Body> {
    let Some((session, identity)) = sessions.peeked(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let ask = tokio::task::spawn_blocking(move || -> Result<_, ClientError> {
        let client = connect(Some(user.as_str()))?;
        Ok(client.node_settings()?.gateway)
    });
    crate::model_profiles::read_answer(
        &sessions,
        &session,
        tokio::time::timeout(timeout, ask).await,
        |gateway| {
            axum::Json(json!({
                "installed": gateway.installed,
                "enabled": gateway.enabled,
                "state": gateway.state,
                "open": gateway.open,
            }))
            .into_response()
        },
    )
}

/// `PUT /api/gateway/enabled` `{"enabled": <bool>}` (NS7b,
/// `fe/briefs/58-gateway-switch.md` section 4): the gateway's unit switched on
/// and off as the signed-in user, through the manager's `SetGatewayEnabledAs`,
/// and the gateway answered as the manager holds it after the call: 200
/// `{"installed", "enabled", "state", "open"}`, the read-back of the write
/// through the same connect, so a start that failed answers 200 with the
/// unit's `failed`, not an error. The session gates the write and is its
/// principal (`connect(Some(user))`); a body that is not `{"enabled": <bool>}`
/// is 400 `settings-malformed` and the manager is not asked; the session check
/// runs first, so with no session such a body is 401. The write runs under the
/// write's limit, as [`settings_write`]'s does ([`gateway_failure`]).
async fn gateway_enabled_write(
    connect: Connect,
    write_timeout: std::time::Duration,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response<Body> {
    let Some((session, identity)) = sessions.current(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "settings-malformed"),
    };
    let Some(enabled) = gateway_enabled_flag(&headers, &body) else {
        return session::error(StatusCode::BAD_REQUEST, "settings-malformed", &[]);
    };
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(
        move || -> Result<pai_core::client::GatewayUnit, ClientError> {
            let client = connect(Some(user.as_str()))?;
            // Lost, the handler ran out of time and answered, so this switch is
            // over and the manager is asked nothing more; the value returned is
            // never read, as [`crate::server::save`]'s is not.
            if !mine.may_write() {
                return Ok(pai_core::client::GatewayUnit {
                    // The value is never read (the answer is already out), and
                    // a gateway the bff cannot read answers no word of its own.
                    open: "no".into(),
                    installed: false,
                    enabled: false,
                    state: String::new(),
                });
            }
            client.set_gateway_enabled(enabled)?;
            // The write landed: what follows is the read-back the 200 answers, and
            // a limit that runs out there finds the switch done.
            mine.landed();
            let reply = client.node_settings()?;
            Ok(reply.gateway)
        },
    );
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(gateway))) => axum::Json(json!({
            "installed": gateway.installed,
            "enabled": gateway.enabled,
            "state": gateway.state,
            "open": gateway.open,
        }))
        .into_response(),
        Ok(Ok(Err(failure))) => gateway_failure(&sessions, &session, failure, state.sent()),
        // The route's 200 is the read-back's answer, so a limit that runs out
        // cannot build it: every answer of the limit is the 503/504 pair the
        // write's limit answers, and the page re-reads the state as every 504
        // does ([`timeout_answer`], `fe/briefs/58-gateway-switch.md` GS.8).
        Err(_) => timeout_answer(
            state.timed_out(),
            session::error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[]),
        ),
        Ok(Err(_)) => session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// The `{"enabled": <bool>}` flag of a JSON body, or None: a body of any other
/// shape (the key missing, a value that is no boolean, a document that is not
/// an object, no JSON) is None.
fn gateway_enabled_flag(headers: &HeaderMap, body: &[u8]) -> Option<bool> {
    let doc = session::json_body(headers, body)?;
    doc.get("enabled")?.as_bool()
}

/// The answer to a gateway switch that failed (NS7b, brief 58 section 4): the
/// manager's `gateway-not-installed` refusal is 422 with its key and args, and
/// the session of the writer lives on (a refusal of the unit is no refusal of
/// the user); the service manager's refusal is 502 `client-service-failed`,
/// its message out of the body; the manager refusing the signed-in user is 403
/// `session-not-administrator` and the session ends; the rest the manager's
/// failures ([`crate::manager_errors::manager_failure`], `write_asked` the
/// shared state's word that the write was sent).
fn gateway_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response<Body> {
    match failure {
        ClientError::Invalid(refusal) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({
                "key": refusal.key,
                "args": refusal.values,
            })),
        )
            .into_response(),
        ClientError::NotAuthorized => not_administrator(sessions, session),
        ClientError::Service(message) => {
            crate::manager_errors::service_failed("gateway switch", &message)
        }
        other => crate::manager_errors::manager_failure(other, write_asked),
    }
}

/// `GET /api/gateway/keys` (GK1, ARCHITECTURE.md "Gateway keys from Settings >
/// Gateway"): the gateway's API keys as the manager's record holds them, read
/// through `ListApiKeysAs` as the signed-in user, on a read's bound. 200
/// `{"keys": [{"id", "name", "created", "createdBy"}]}` in the record's order,
/// under `Cache-Control: no-store`; a row never carries the key's text nor its
/// hash, which the manager answers to no route. The session gates the read and
/// is its principal, and the read moves the idle deadline.
async fn gateway_keys_list(
    connect: Connect,
    sessions: Arc<Sessions>,
    timeout: std::time::Duration,
    headers: HeaderMap,
) -> Response<Body> {
    let Some((session, identity)) = sessions.current(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let ask = tokio::task::spawn_blocking(
        move || -> Result<Vec<pai_core::client::ApiKeyInfo>, ClientError> {
            let client = connect(Some(user.as_str()))?;
            client.list_api_keys()
        },
    );
    match tokio::time::timeout(timeout, ask).await {
        Ok(Ok(Ok(rows))) => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "no-store")],
            axum::Json(json!({
                "keys": rows
                    .iter()
                    .map(|row| {
                        json!({
                            "id": row.id,
                            "name": row.name,
                            "created": row.created,
                            "createdBy": row.created_by,
                        })
                    })
                    .collect::<Vec<_>>(),
            })),
        )
            .into_response(),
        Ok(Ok(Err(failure))) => gateway_key_failure(&sessions, &session, failure, false),
        // A read: a limit that runs out finds no manager, never a half-read,
        // and a task that stopped answers nothing of the record.
        Err(_) => gateway_key_failure(&sessions, &session, ClientError::Unavailable, false),
        Ok(Err(_)) => gateway_key_failure(
            &sessions,
            &session,
            ClientError::Other("the read stopped".into()),
            false,
        ),
    }
}

/// `POST /api/gateway/keys` `{"name": <text>}` (GK1): a gateway key created as
/// the signed-in user, through `CreateApiKeyAs`, under the write's bound. 201
/// `{"id", "key"}` under `Cache-Control: no-store`: the 201 is the one place
/// the key's text exists after the manager's answer, and a create is never
/// retried (a retry would make a second key). A body that is not that object
/// with the one string is 400 `gateway-key-malformed` and the manager is not
/// asked; the name's rules are the manager's, and its refusals answer as the
/// design's table ([`gateway_key_failure`]).
async fn gateway_key_create(
    connect: Connect,
    write_timeout: std::time::Duration,
    sessions: Arc<Sessions>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response<Body> {
    let Some((session, identity)) = sessions.current(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return body_refusal(&rejection, "gateway-key-malformed"),
    };
    let Some(name) = gateway_key_name(&headers, &body) else {
        return session::error(StatusCode::BAD_REQUEST, "gateway-key-malformed", &[]);
    };
    let user = identity.user;
    // The key the manager made, carried out of the task so a limit that runs
    // out once the create landed answers the key it made, as the instance
    // create's carries its id out (`crate::instances::create`). Nothing stands
    // until the task lands: no text of the body is an answer.
    let answered = Arc::new(Mutex::new(None));
    let picked = answered.clone();
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask =
        tokio::task::spawn_blocking(move || -> Result<pai_core::api_keys::Key, ClientError> {
            let client = connect(Some(user.as_str()))?;
            // Lost to a handler that already answered, no key is created: the
            // answer it gave stands. The value returned is never read, as
            // [`gateway_enabled_write`]'s is not.
            if !mine.may_write() {
                return Err(ClientError::Unavailable);
            }
            let key = client.create_api_key(&name)?;
            // Stored before the landed word, so a handler that reads the state
            // DONE answers the key the manager made.
            *picked.lock().unwrap_or_else(|e| e.into_inner()) = Some(key.clone());
            mine.landed();
            Ok(key)
        });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(key))) => gateway_key_created(&key),
        Ok(Ok(Err(failure))) => gateway_key_failure(&sessions, &session, failure, state.sent()),
        Err(_) => {
            let answered = answered.lock().unwrap_or_else(|e| e.into_inner());
            timeout_answer(
                state.timed_out(),
                answered
                    .as_ref()
                    .map(gateway_key_created)
                    .unwrap_or_else(|| {
                        // Asked: the create is in flight, its outcome unknown.
                        // Done without the key stored is no state the task
                        // builds (`landed` follows the store), so the 504 is
                        // the lost answer the page re-lists after.
                        session::error(StatusCode::GATEWAY_TIMEOUT, "client-timeout", &[])
                    }),
            )
        }
        Ok(Err(_)) => session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// `DELETE /api/gateway/keys/{id}` (GK1): the key removed as the signed-in
/// user, through `DeleteApiKeyAs`, under the write's bound: 204. An `{id}`
/// that is not 8 lowercase hex is 404 `api-key-unknown` and the manager is not
/// asked; a key the manager does not know is the same 404 out of it. The
/// gateway refuses a deleted key's requests within 5 s, at its next config
/// pull.
async fn gateway_key_delete(
    connect: Connect,
    write_timeout: std::time::Duration,
    sessions: Arc<Sessions>,
    id: String,
    headers: HeaderMap,
) -> Response<Body> {
    let Some((session, identity)) = sessions.current(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    if !pai_core::ids::is_generated_id(&id) {
        return session::error(StatusCode::NOT_FOUND, "api-key-unknown", &[]);
    }
    let user = identity.user;
    let state = Arc::new(WriteState::new());
    let mine = state.clone();
    let ask = tokio::task::spawn_blocking(move || -> Result<(), ClientError> {
        let client = connect(Some(user.as_str()))?;
        // Lost to a handler that already answered, nothing is removed: the
        // 503 it answered stands.
        if !mine.may_write() {
            return Ok(());
        }
        client.delete_api_key(&id)?;
        mine.landed();
        Ok(())
    });
    match tokio::time::timeout(write_timeout, ask).await {
        Ok(Ok(Ok(()))) => StatusCode::NO_CONTENT.into_response(),
        Ok(Ok(Err(failure))) => gateway_key_failure(&sessions, &session, failure, state.sent()),
        Err(_) => timeout_answer(state.timed_out(), StatusCode::NO_CONTENT.into_response()),
        Ok(Err(_)) => session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    }
}

/// The `{"name": <text>}` of a create body, or None: a body of any other shape
/// (the key missing, more than the one field, a field that is not `name`, a
/// value that is no string, a document that is not an object, no JSON) is None,
/// and the manager is asked nothing. An empty name reaches the manager, which
/// refuses it as its 422.
fn gateway_key_name(headers: &HeaderMap, body: &[u8]) -> Option<String> {
    let doc = session::json_body(headers, body)?;
    let mut top = doc.as_object()?.iter();
    let (field, value) = top.next()?;
    if top.next().is_some() || field != "name" {
        return None;
    }
    value.as_str().map(str::to_string)
}

/// 201 with the key's id and its text, once, under `no-store`.
fn gateway_key_created(key: &pai_core::api_keys::Key) -> Response {
    (
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        axum::Json(json!({
            // The manager draws the id and answers the text `pai_<id>_<secret>`,
            // so the id is the text's own ([`pai_core::api_keys::key_id`]).
            "id": pai_core::api_keys::key_id(key.as_str()).unwrap_or_default(),
            "key": key.as_str(),
        })),
    )
        .into_response()
}

/// The answer to a gateway key route's failed manager call (GK1): the record's
/// refusals as the design's table ([`gateway_key_refusal`]), the manager
/// refusing the signed-in user 403 `session-not-administrator` with the session
/// ended, and the rest [`crate::manager_errors::manager_failure`], the
/// manager's words out of the body. `api-key-no-account` cannot reach here (an
/// `As` call always names its creator) and a reply that is no key is the
/// client's [`ClientError::Other`]: both are 502 `client-other`.
fn gateway_key_failure(
    sessions: &Arc<Sessions>,
    session: &str,
    failure: ClientError,
    write_asked: bool,
) -> Response {
    match failure {
        ClientError::Invalid(refusal) => gateway_key_refusal(refusal),
        ClientError::NotAuthorized => not_administrator(sessions, session),
        other => crate::manager_errors::manager_failure(other, write_asked),
    }
}

/// One refusal of the keys record: 422 `api-key-name-invalid` with the field
/// `name`, 409 `api-keys-full` with the limit, 404 `api-key-unknown`, 502
/// `api-key-record-invalid` and 503 `api-key-no-random`, each under the
/// manager's values. A key the table does not name is 502 `client-other`, its
/// text never echoed.
fn gateway_key_refusal(refusal: Refusal) -> Response {
    let status = match refusal.key {
        "api-key-name-invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        "api-keys-full" => StatusCode::CONFLICT,
        "api-key-unknown" => StatusCode::NOT_FOUND,
        "api-key-record-invalid" => StatusCode::BAD_GATEWAY,
        "api-key-no-random" => StatusCode::SERVICE_UNAVAILABLE,
        _ => return session::error(StatusCode::BAD_GATEWAY, "client-other", &[]),
    };
    let body = if refusal.key == "api-key-name-invalid" {
        json!({ "key": refusal.key, "args": refusal.values, "field": "name" })
    } else {
        json!({ "key": refusal.key, "args": refusal.values })
    };
    (status, axum::Json(body)).into_response()
}

/// The answer to `GET /api/node`: 401 `session-required` with no live session,
/// the manager not asked at all; the bff's own fields and the host's facts the
/// manager answered as the session's user, on the node's bound
/// ([`crate::NODE_INFO_TIMEOUT`]: the manager's Vulkan child has a bound of its
/// own). The session gates the read and is its principal, and the poll leaves
/// the idle deadline where it was, so a page that only polls this signs itself
/// out on time.
///
/// A manager that is not there, answers past the bound, or fails, is a partial
/// 200 and not a 503 (the design's preference: the navigation's host name and
/// the versions must not vanish with the manager): the bff's own fields stand,
/// the host's facts are `null` and `nodeInfo` carries the key the page has a
/// text for, `client-unavailable` when the manager is away and `client-other`
/// for anything else; the manager's words stay out of the body. With no failure
/// the member is absent. The manager refusing the signed-in user is the refusal
/// of every read that acts as the user: 403 `session-not-administrator`, and
/// the session ends.
async fn read(
    connect: Connect,
    sessions: Arc<Sessions>,
    versions_dir: Vec<PathBuf>,
    headers: HeaderMap,
) -> Response<Body> {
    use axum::response::IntoResponse;
    let Some((session, identity)) = sessions.peeked(&headers) else {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let engines = tokio::task::spawn_blocking(move || merged_installed(&versions_dir))
        .await
        .unwrap_or_default();
    let name = name(&crate::listen::hostname());
    let user = identity.user;
    let ask = tokio::task::spawn_blocking(move || -> Result<_, pai_core::client::ClientError> {
        let client = connect(Some(user.as_str()))?;
        client.node_info()
    });
    match tokio::time::timeout(crate::NODE_INFO_TIMEOUT, ask).await {
        Ok(Ok(Ok(host))) => axum::Json(document(&name, &engines, Some(&host))).into_response(),
        Ok(Ok(Err(pai_core::client::ClientError::NotAuthorized))) => {
            crate::model_profiles::not_administrator(&sessions, &session)
        }
        Ok(Ok(Err(pai_core::client::ClientError::Unavailable))) | Err(_) => {
            partial(&name, &engines, "client-unavailable")
        }
        Ok(Ok(Err(_))) | Ok(Err(_)) => partial(&name, &engines, "client-other"),
    }
}

/// `GET /api/engines` (98.B1, `fe/briefs/98-strata-web-ui.md`): the engines the
/// node installed, llama.cpp first, as [`engines_document`] shapes them. 401
/// `session-required` with no live session, the manager not asked. The version
/// files are read at each request, and the read is a poll: the idle deadline
/// does not move.
async fn engines(
    sessions: Arc<Sessions>,
    versions_dir: Vec<PathBuf>,
    headers: HeaderMap,
) -> Response<Body> {
    if sessions.peeked(&headers).is_none() {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
    axum::Json(engines_document(&installed_engines(versions_dir).await)).into_response()
}

/// The engines the node installed, read from the version files of `versions_dir`
/// in a blocking task (`None`: the install ships none). The one reader of
/// `GET /api/engines` and of the create's engine check (98.B2).
pub(crate) async fn installed_engines(
    versions_dir: Vec<PathBuf>,
) -> Vec<pai_core::versions::Engine> {
    tokio::task::spawn_blocking(move || merged_installed(&versions_dir))
        .await
        .unwrap_or_default()
}

/// The version folders of this install, llama.cpp's then Strata's, those the
/// install ships ([`pai_core::bff_cfg::versions_dir_of`]).
pub(crate) fn shipped_versions_dirs() -> Vec<PathBuf> {
    [
        pai_core::engine::Engine::LlamaCpp,
        pai_core::engine::Engine::Strata,
    ]
    .into_iter()
    .filter_map(pai_core::bff_cfg::versions_dir_of)
    .collect()
}

/// The engines of every folder, one row per engine, the first folder naming
/// an engine winning.
fn merged_installed(dirs: &[PathBuf]) -> Vec<pai_core::versions::Engine> {
    let runtimes = pai_core::bff_cfg::runtimes_dir();
    let mut all: Vec<pai_core::versions::Engine> = Vec::new();
    for engine in dirs
        .iter()
        .flat_map(|dir| pai_core::versions::installed(dir, runtimes.as_deref()))
    {
        if !all.iter().any(|seen| seen.engine == engine.engine) {
            all.push(engine);
        }
    }
    all.sort_by_key(|engine| engine.engine != "llama.cpp");
    all
}

/// The answer of [`engines`]: `[{"id", "name", "version", "backends"}]`, one row
/// per engine, `id` the package's name, `name` the engine's own display name,
/// `backends` each `{"name", "version"}` (a runtime's package suffix). A version
/// of nothing is `null`.
pub fn engines_document(installed: &[pai_core::versions::Engine]) -> Value {
    Value::Array(
        installed
            .iter()
            .map(|engine| {
                let name = engine.engine.as_str();
                json!({
                    "id": engine.engine,
                    "name": name,
                    "version": engine.version,
                    "backends": engine
                        .backends
                        .iter()
                        .map(|b| json!({ "name": b.name, "version": b.version }))
                        .collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

/// The partial 200 of [`read`]: the bff's own fields, no host facts, and
/// `nodeInfo` naming the failure the page has a text for.
fn partial(name: &str, engines: &[pai_core::versions::Engine], key: &str) -> Response<Body> {
    use axum::response::IntoResponse;
    let mut doc = document(name, engines, None);
    doc["nodeInfo"] = serde_json::json!({ "key": key, "args": [] });
    axum::Json(doc).into_response()
}

/// The answer to `GET /api/node/devices`: 401 `session-required` with no live
/// session, the manager not asked at all; the device list, asked as the
/// signed-in user, on the probe's bound. The list is read through one connect
/// and one call, in a blocking task, so the async server waits on the probe
/// without stopping. Its failures are the model profile reads': 403
/// `session-not-administrator` and the session ended when the manager refused
/// the signed-in user, 503 `client-unavailable` when there is no manager or it
/// answers past the bound, 502 `client-other` for anything else.
async fn devices(connect: Connect, sessions: Arc<Sessions>, headers: HeaderMap) -> Response<Body> {
    use axum::response::IntoResponse;
    let Some((session, identity)) = sessions.current(&headers) else {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let ask = tokio::task::spawn_blocking(move || -> Result<_, pai_core::client::ClientError> {
        let client = connect(Some(user.as_str()))?;
        client.devices()
    });
    crate::model_profiles::read_answer(
        &sessions,
        &session,
        tokio::time::timeout(crate::DEVICES_TIMEOUT, ask).await,
        |list| axum::Json(devices_document(&list)).into_response(),
    )
}

/// The answer to `GET /api/node/model-files`: 401 `session-required` with no
/// live session, the manager not asked at all; the node's one models folder,
/// asked as the signed-in user, on a read's bound: the manager walks a folder,
/// so no engine starts and the probe's bound is not needed. The list is read
/// through one connect and one call, in a blocking task, so the async server
/// waits on the walk without stopping. Its failures are the device list's: 403
/// `session-not-administrator` and the session ended when the manager refused
/// the signed-in user, 503 `client-unavailable` when there is no manager or it
/// answers past the bound, 502 `client-other` for anything else. It is a page
/// read and not a poll: the idle deadline moves, the picker asking when it
/// opens.
async fn model_files(
    connect: Connect,
    sessions: Arc<Sessions>,
    timeout: std::time::Duration,
    headers: HeaderMap,
) -> Response<Body> {
    use axum::response::IntoResponse;
    let Some((session, identity)) = sessions.current(&headers) else {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let user = identity.user;
    let ask = tokio::task::spawn_blocking(move || -> Result<_, pai_core::client::ClientError> {
        let client = connect(Some(user.as_str()))?;
        client.model_files()
    });
    crate::model_profiles::read_answer(
        &sessions,
        &session,
        tokio::time::timeout(timeout, ask).await,
        |reply| axum::Json(model_files_document(&reply)).into_response(),
    )
}

/// The document: `{"source": "local", "dir", "files", "truncated", "error"}`,
/// `files` one `{"path", "size", "shards", "category"}` per model file, in the
/// walk's order, `category` the first subfolder of the file (`models`,
/// `mmprojs`, `mtps`, `dflashs`) or `null` for a file of the folder itself.
/// `source` says which of the picker's two lists this is (the Hugging Face one
/// answers `"hf"`). Every row travels as the manager answered it: the bff adds,
/// drops, sorts, caps and judges nothing, so the manager's bounds are the only
/// ones. `error` is the folder's own keyed why, inside a 200: a folder that is
/// missing, is not a folder, or cannot be read is the picker's empty list with
/// a text, never this route's failure.
fn model_files_document(reply: &pai_core::client::ModelFilesReply) -> serde_json::Value {
    serde_json::json!({
        "source": "local",
        "dir": reply.dir,
        "files": reply
            .files
            .iter()
            .map(|file| {
                serde_json::json!({
                    "path": file.path,
                    "size": file.size,
                    "shards": file.shards,
                    "category": file.category,
                })
            })
            .collect::<Vec<_>>(),
        "truncated": reply.truncated,
        "error": reply
            .error
            .as_ref()
            .map(|reason| serde_json::json!({ "key": reason.key, "args": reason.args })),
    })
}

/// The document: `{"probedAt", "ramMib", "cpuThreads", "devices"}`, `probedAt`
/// the moment of the probe as UTC whole seconds (`null` when no probe answered)
/// and `devices` one `{"id", "name", "backend", "totalMib", "freeMib"}` per
/// device, in the probe's order. Every row travels as the manager answered it:
/// the bff adds, drops, sorts and judges nothing, because the ids a model
/// profile names that the list lacks are the page's to show, not an answer to
/// hide. Beside them the host's own inventory (R1), `ramMib` whole MiB of RAM
/// and `cpuThreads` logical CPUs, answered whatever the probe did: the bff
/// scales, rounds and interprets nothing, and 0 travels as the node's "no
/// figure".
fn devices_document(list: &pai_core::client::NodeDevices) -> serde_json::Value {
    serde_json::json!({
        "probedAt": list
            .probed_at
            .map(utc_text)
            .unwrap_or(serde_json::Value::Null),
        "ramMib": list.ram_mib,
        "cpuThreads": list.cpu_threads,
        "devices": list
            .devices
            .iter()
            .map(|device| {
                serde_json::json!({
                    "id": device.id,
                    "name": device.name,
                    "backend": device.backend,
                    "totalMib": device.total_mib,
                    "freeMib": device.free_mib,
                })
            })
            .collect::<Vec<_>>(),
    })
}

/// The moment of the probe as the clock writes it, `2026-11-20T09:14:03Z`: UTC
/// and whole seconds, the second the node was read, so the page can say how old
/// the memory of a card is. A count of seconds no civil calendar reaches is no
/// moment to show, and answers `null` like no probe. The log screen's lines
/// carry their moments in the same text (`logs.rs`, LV4).
pub(crate) fn utc_text(secs: u64) -> serde_json::Value {
    let Ok(secs) = i64::try_from(secs) else {
        return serde_json::Value::Null;
    };
    let (days, seconds) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    serde_json::Value::String(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    ))
}

/// The year, month and day of a count of days from 1970-01-01, counting
/// backwards into the negative, on the proleptic Gregorian calendar (the
/// civil-calendar half of Howard Hinnant's `DaysToCivil` algorithm, the one
/// every UTC clock of this size writes).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_of_year = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_of_year + 2) / 5 + 1;
    let month = if month_of_year < 10 {
        month_of_year + 3
    } else {
        month_of_year - 9
    };
    (year + i64::from(month <= 2), month as u32, day as u32)
}

#[cfg(test)]
#[path = "node_tests.rs"]
mod tests;
