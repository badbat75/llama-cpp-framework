//! pai-bff's library: the modules of `pai-bff` (`main.rs`), over the shared
//! core (`pai-core`).

pub mod bff;
mod control;
mod downloads;
mod gateway_routes;
mod gateway_speeds;
pub mod hf;
pub mod hf_account;
mod instance_pool;
mod instances;
pub mod listen;
mod logs;
pub mod logs_file;
mod manager_errors;
pub mod metrics;
mod model_document;
mod model_profiles;
mod names;
pub mod node;
mod observer;
mod origin;
pub mod serve;
mod server;
mod server_profiles;
pub mod session;
mod strata_prepare;
mod strata_profiles;

use pai_core::client::ClientError;

/// The machine's names as the `Host` guard reads them on demand: the seam of a
/// bff whose guard keeps up with the machine (`origin::HostSource`).
pub use origin::HostSource;

/// A connection to the manager, as the bff asks it.
pub type Client = Box<dyn pai_core::client::ManagerClient + Send + Sync>;

/// How the bff connects to the manager, called for each request that asks it.
/// `principal` is the user the call acts for: a route behind a session hands
/// its session's user; the sign-in check and the reads gated by a session that
/// ask only what the manager answers of the bff's own account (the instances
/// list, an instance's boot flag) hand `None`.
pub type Connect =
    std::sync::Arc<dyn Fn(Option<&str>) -> Result<Client, ClientError> + Send + Sync>;

/// The engine every instance runs: llama.cpp, the only engine today.
const ENGINE_LLAMA_CPP: &str = "llama.cpp";

/// How long a read waits for the manager, the connect included.
pub const MANAGER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// How long the manager's calls of a WRITE are given: the server file's save
/// (a read, the write, the state that answers `running`) and the model profile
/// save (its write and the state after it, its read keeping `timeout`). Longer
/// than a read's
/// [`MANAGER_TIMEOUT`], because a write goes through the manager's checks
/// before the file, and its address check may resolve a host name. An
/// estimate, until a real run measures a save and its figure replaces this.
pub const WRITE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// How long the device list read waits for the manager: the bound of the
/// manager's own engine probe, `GPU_PROBE_TIMEOUT` of `pai-manager`'s
/// `service.rs` (30 s, the design's), plus the transport's own 5 s. Longer than
/// a read's [`MANAGER_TIMEOUT`], because the first read of a node starts a
/// `llama-server` on it to read its cards, and the page must not be cut off
/// while that runs.
pub const DEVICES_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30 + 5);

/// The bound of the node's info read (`GET /api/node`), as
/// `ARCHITECTURE.md` "About and node info" fixes it: the manager's Vulkan child
/// has 8 s of its own and the reads around it fill up to this.
pub const NODE_INFO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The bound of the Hugging Face listing read (`GET /api/hf/files`), as
/// `ARCHITECTURE.md` "Choosing the model file on the web" (2) fixes it: above
/// the runner's own 20 s (`max-time` of `pai_core::hf::bff_curl_config`), so
/// the route answers the refusal curl's bound left the answer unsaid.
pub const HF_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(25);

/// The observer's socket, the `ListenStream=` of `private-ai-observer.socket`
/// (`ARCHITECTURE.md` "LV: the log screen, read by a small observer service",
/// "Where and how long"): a constant, never a `bff.ini` key. On Windows it is
/// the observer's named pipe.
#[cfg(not(windows))]
pub const OBSERVER_SOCKET: &str = "/run/private-ai-observer.sock";
#[cfg(windows)]
pub const OBSERVER_SOCKET: &str = pai_core::client::timed_pipe::OBSERVER_PIPE;

/// The gateway's admin socket (`ARCHITECTURE.md` "The routing synopsis for
/// the web UI"): the unit's `RuntimeDirectory`, a constant, never a `bff.ini` key.
pub const GATEWAY_SOCKET: &str = pai_core::gateway_cfg::ADMIN_SOCKET;

/// How long one observer request is given, the connect to the `done` frame
/// (`ARCHITECTURE.md`, LV "Where and how long"): the observer kills a tail
/// child at 5 s and then answers its partial, `truncated`, so a shorter bound
/// would race that kill and turn a slow journal into a 503.
pub const OBSERVER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The bff's HTTP routes: `GET /api/version`, `GET /api/instances` from the
/// system's manager, `/api/session` through the system's authenticator,
/// `GET /api/instances/{id}/server` and its `PUT`, the control verbs
/// `POST /api/instances/{id}/{start,stop,restart}`, the boot flag at
/// `GET`/`PUT /api/instances/{id}/boot`, the instance's tags at
/// `PUT /api/instances/{id}/tags`, the instance's label
/// `PUT /api/instances/{id}/label`, the instance writes `POST /api/instances`
/// and `DELETE /api/instances/{id}`, its profile `PUT /api/instances/{id}/profile`
/// and its address `PUT /api/instances/{id}/address` (`instances::routes`), the
/// Hugging Face search `GET /api/hf/search` (`hf::routes`), the
/// web UI's page at
/// `/` and its
/// files under `/assets/`, and the model-profile list at `GET /api/profiles/model`.
/// The revision secret is
/// drawn from the OS, and a bff that cannot draw one has no
/// revision to hand out: the service builds itself with [`try_router_at`], which
/// answers that as an error.
pub fn router() -> axum::Router {
    try_router().expect("the OS random source")
}

/// The routes of [`router`], at the address the service is bound to: the
/// revision secret drawn from the OS here, and the names the `Host` guard
/// answers beside `localhost` and the addresses: the `[Bff] Hosts` of
/// `bff.ini` when that sets them, the whole list, and otherwise this machine's
/// names, read from its host name and the search domains of its resolver
/// configuration (`listen::host_names`), which the guard reads again when a
/// `Host` asks a name it does not carry. The error is the OS's random source:
/// the bff must not start without a secret, a secret fixed in the code would
/// let anyone who reads the binary check a guess about a file they are not
/// allowed to read.
pub fn try_router_at(listen: std::net::SocketAddr) -> Result<axum::Router, std::io::Error> {
    try_service_at(listen).map(|(router, _)| router)
}

/// [`try_router_at`] with the account the routes serve, for the service to
/// start its refresh task on ([`hf_account::spawn_refresh`]).
pub fn try_service_at(
    listen: std::net::SocketAddr,
) -> Result<(axum::Router, std::sync::Arc<hf_account::Account>), std::io::Error> {
    try_service_at_set(vec![listen])
}

/// [`try_service_at`] over a listener set (BL4): `listens`, one address per
/// socket the service opens, which the `Host` guard reads as the listen.
pub fn try_service_at_set(
    listens: Vec<std::net::SocketAddr>,
) -> Result<(axum::Router, std::sync::Arc<hf_account::Account>), std::io::Error> {
    let hosts = listen::load_hosts(&listen::config_path());
    let fixed = hosts
        .as_deref()
        .map(|hosts| listen::host_names(&listen::hostname(), &listen::resolv_conf(), Some(hosts)));
    let source: origin::HostSource = std::sync::Arc::new(|| {
        listen::host_names(&listen::hostname(), &listen::resolv_conf(), None)
    });
    system_service(origin::HostPolicy::with_set(listens, fixed, source))
}

/// The routes of [`router`], as [`try_router_at`] builds them with no name of
/// the machine and a loopback listen: `localhost` and the addresses are
/// answered, which is what a test of the routes asks for, the machine's own
/// names read by no test.
pub fn try_router() -> Result<axum::Router, std::io::Error> {
    system_service(origin::HostPolicy::loopback()).map(|(router, _)| router)
}

/// The routes over the system's manager and authenticator, the secret drawn
/// from the OS here, the guard handed `policy`, and the Hugging Face account:
/// its client id is `bff.ini`'s `[Hf] ClientId` when set, else the app's
/// default, and its calls to Hugging Face go through the bff's own runner.
fn system_service(
    policy: origin::HostPolicy,
) -> Result<(axum::Router, std::sync::Arc<hf_account::Account>), std::io::Error> {
    let mut key = [0u8; 16];
    getrandom::fill(&mut key)?;
    let connect: Connect = std::sync::Arc::new(system_connect);
    let clock: session::Clock = std::sync::Arc::new(std::time::Instant::now);
    let bff_cfg = pai_core::bff_cfg::config_path();
    let session_ini = bff_cfg.clone();
    // A malformed `[Hf] ClientId` is set, and refused as malformed at the press.
    let client_id: hf_account::ClientIdOf = std::sync::Arc::new(move || {
        let bff_ini = std::fs::read_to_string(&bff_cfg).unwrap_or_default();
        match pai_core::hf_account::client_id_or_default(
            pai_core::hf_account::DEFAULT_CLIENT_ID,
            &bff_ini,
        ) {
            Ok(id) => id,
            Err(malformed) => Some(malformed),
        }
    });
    let sleep: hf_account::Sleep = std::sync::Arc::new(std::thread::sleep);
    let (hf, account) = hf_account::wire(
        connect.clone(),
        MANAGER_TIMEOUT,
        WRITE_TIMEOUT,
        hf_account::system_wall(),
        std::sync::Arc::new(hf_account::CurlPost),
        client_id,
        hf::runner(),
        clock.clone(),
        sleep,
    );
    let router = router_with_policy(
        connect.clone(),
        MANAGER_TIMEOUT,
        WRITE_TIMEOUT,
        std::sync::Arc::new(session::SystemAuthenticator::new(connect)),
        clock,
        key,
        policy,
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        Some(account.clone()),
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::bff_ini_idle(session_ini),
    );
    Ok((router, account))
}

/// The routes every builder starts from: the web UI's page at `/` and its
/// files under `/assets/`, open to anyone, and the two reads a session gates,
/// `GET /api/version` and `GET /api/instances`, which answer 401
/// `session-required` to a request with no live session, before the manager is
/// asked. `sessions` is the store of the builder that registers them
/// ([`router_with_policy`]): these two reads use it as the gate and never move
/// a session's idle deadline. The manager is reached through `connect`, each
/// answer that asks it given up after `timeout`. `os_root` is the root the
/// operating system of the version read is read from (the machine's own root is
/// `/`).
pub(crate) fn router_with(
    connect: Connect,
    timeout: std::time::Duration,
    sessions: std::sync::Arc<session::Sessions>,
    os_root: std::path::PathBuf,
) -> axum::Router {
    use axum::extract::Path;
    use axum::routing::get;
    let version = {
        let (sessions, os_root) = (sessions.clone(), os_root.clone());
        move |headers: axum::http::HeaderMap| version(sessions.clone(), os_root.clone(), headers)
    };
    let instances = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: axum::http::HeaderMap| {
            instances(connect.clone(), timeout, sessions.clone(), headers)
        }
    };
    axum::Router::new()
        .route("/", get(|| async { serve("index.html", NO_CACHE) }))
        .route("/index.html", get(|| async { serve("index.html", NO_CACHE) }))
        .route(
            "/assets/{*path}",
            get(|Path(path): Path<String>| async move {
                serve(&format!("assets/{path}"), IMMUTABLE)
            }),
        )
        .route("/api/version", get(version))
        .route("/api/instances", get(instances))
}

/// The routes of [`router_with`] plus the session routes, signing in
/// through `auth` and reading the time from `clock`, and those that need a
/// session: `GET /api/instances/{id}/server` and its save
/// `PUT /api/instances/{id}/server`, the server profile pool
/// (`GET`/`POST /api/profiles/server`, the document, the save and the delete at
/// `/api/profiles/server/{id}`, its name at `/api/profiles/server/{id}/name`,
/// `server_profiles::routes`), the control verbs
/// `POST /api/instances/{id}/{start,stop,restart}` and the boot write
/// `PUT /api/instances/{id}/boot`, the instance's tags
/// `PUT /api/instances/{id}/tags`, the instance's label
/// `PUT /api/instances/{id}/label`, the instance create
/// `POST /api/instances` and the removal `DELETE /api/instances/{id}`, its
/// profile `PUT /api/instances/{id}/profile` and its address
/// `PUT /api/instances/{id}/address`
/// (`instances::routes`), the names of the three pools
/// `GET /api/profiles/names` (V1e, `names::all`), the model-profile list
/// `GET /api/profiles/model`, the model profile create `POST /api/profiles/model`,
/// the model profile removal `DELETE /api/profiles/model/{id}`, its document and
/// save `GET`/`PUT /api/profiles/model/{id}/document` and the removal of one form
/// (`model_document::routes`), its display name
/// `PUT /api/profiles/model/{id}/name` (V1bc), and its layer facts
/// `GET /api/profiles/model/{id}/model-info`, its tags
/// `PUT /api/profiles/model/{id}/tags` (MT2), and the node's settings
/// `GET /api/settings` and `PUT /api/settings/{setting}` (NS3, NS4b,
/// `node::routes`). The boot read
/// `GET /api/instances/{id}/boot` is gated by a session too, and reads the
/// flag as the bff's own account (`control::routes`). One sign-in's check is given
/// [`session::SIGN_IN_TIMEOUT`] to answer (the session routes' seam
/// `session::routes_with_sign_in_timeout` is what a test hands its own
/// bound to). Every route answers through the same-origin guard
/// (`origin::guard`), and every body a route reads is capped at
/// `origin::MAX_BODY` by the one layer that stands in front of the whole
/// router, so a route added later is capped before it reads anything. Every
/// reply, the guard's refusal, the cap's 413 and the router's own 405
/// included, carries the framing and the sniffing header ([`framing`]), the
/// layer outside the guard. `key`
/// is this router's revision secret: the server read's `revision` is
/// SipHash-2-4 of the file text keyed by it, so one router answers the same
/// revision for the same text and another router answers another one; the
/// service draws it at each start ([`try_router`]), which leaves every open
/// form stale after a restart. The manager's calls of a WRITE are given the
/// same `timeout` as the reads: the service hands its longer write limit
/// through [`router_with_session_and_write_timeout`].
pub fn router_with_session(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
) -> axum::Router {
    router_with_session_and_write_timeout(connect, timeout, timeout, auth, clock, key)
}

/// [`router_with_session`] whose session's idle limit is the `[Bff]
/// SessionIdle` of the file `bff_ini`, read at each judgement of a session.
pub fn router_with_session_and_bff_ini(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    bff_ini: std::path::PathBuf,
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::bff_ini_idle(bff_ini),
    )
}

/// The router with the Hugging Face account routes (`GET`/`DELETE
/// /api/hf/account`, ARCHITECTURE.md "(9) M5", slice M5c), listing through
/// `fetch` with the record's token, and revoking and refreshing through `post`.
/// `wall` is the clock the record's times are read against; `default_client_id`
/// is the app's client id (`pai_core::hf_account::DEFAULT_CLIENT_ID`'s stand-in).
#[allow(clippy::too_many_arguments)]
pub fn router_with_hf_account(
    connect: Connect,
    timeout: std::time::Duration,
    write_timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    wall: hf_account::UnixClock,
    key: [u8; 16],
    fetch: std::sync::Arc<dyn pai_core::hf::Fetch + Send + Sync>,
    post: std::sync::Arc<dyn hf_account::Post>,
    sleep: hf_account::Sleep,
    default_client_id: Option<&str>,
) -> (axum::Router, std::sync::Arc<hf_account::Account>) {
    let default_client_id: Option<String> = default_client_id.map(str::to_string);
    let client_id: hf_account::ClientIdOf = std::sync::Arc::new(move || default_client_id.clone());
    let (hf, account) = hf_account::wire(
        connect.clone(),
        timeout,
        write_timeout,
        wall,
        post,
        client_id,
        fetch,
        clock.clone(),
        sleep,
    );
    let router = router_with_policy(
        connect,
        timeout,
        write_timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        Some(account.clone()),
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::fixed_idle(),
    );
    (router, account)
}

/// `router_with_session` with the Hugging Face fetch the
/// `GET /api/hf/files` route lists through (ARCHITECTURE.md, "Choosing the
/// model file on the web", slice M2): the service hands its curl runner
/// ([`hf::runner`]), a test hands a fake. Every other builder hands the runner
/// too, so the route is served by the service and by every test router alike.
pub fn router_with_session_and_hf(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    fetch: std::sync::Arc<dyn pai_core::hf::Fetch + Send + Sync>,
) -> axum::Router {
    let hf = hf::state(fetch, clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::fixed_idle(),
    )
}

/// `router_with_session` with the folder of the package version files that
/// `GET /api/node` reads handed in: [`router_with_session`] and every builder
/// of the service reads the folder of this install
/// ([`pai_core::bff_cfg::versions_dir`], `None` where the install ships none);
/// a test hands a folder of its own.
pub fn router_with_session_and_versions_dir(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    versions_dir: Option<std::path::PathBuf>,
) -> axum::Router {
    router_with_session_and_roots(
        connect,
        timeout,
        auth,
        clock,
        key,
        versions_dir,
        std::path::PathBuf::from("/"),
    )
}

/// `router_with_session_and_versions_dir` with the root the operating system is
/// read from handed in too: the service and every builder read the machine's own
/// root (`/`), a test hands a fixture of its own so the version read answers
/// known texts.
pub fn router_with_session_and_roots(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    versions_dir: Option<std::path::PathBuf>,
    os_root: std::path::PathBuf,
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        versions_dir.into_iter().collect(),
        os_root,
        hf,
        None,
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::fixed_idle(),
    )
}

/// `router_with_session` with the manager's calls of a WRITE given their own,
/// longer limit: the server file's save and the model profile save
/// run under `write_timeout`, as do the model profile create and removal, the
/// server profile pool's create and removal, the instance create and removal,
/// the instance profile pool's create, removal, server switch, entry add, save
/// and removal (`instance_pool::routes`), the control verbs,
/// the boot write and the tags write (`control::routes` takes both limits);
/// every read keeps `timeout`, the boot read among them. A
/// manager busy writing is not cut off at the limit that is right for a read.
pub fn router_with_session_and_write_timeout(
    connect: Connect,
    timeout: std::time::Duration,
    write_timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        write_timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::fixed_idle(),
    )
}

/// The routes, the guard handed `policy`: this machine's names and the address
/// the bff is bound to. Every public builder is a call of this one with a
/// policy: the service computes its own ([`try_router_at`]),
/// [`router_with_session_and_hosts`] takes the two as arguments, the rest answer
/// `localhost` and the addresses only, at a loopback listen.
#[allow(clippy::too_many_arguments)]
fn router_with_policy(
    connect: Connect,
    timeout: std::time::Duration,
    write_timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    policy: origin::HostPolicy,
    versions_dir: Vec<std::path::PathBuf>,
    os_root: std::path::PathBuf,
    hf: std::sync::Arc<hf::Hf>,
    account: Option<std::sync::Arc<hf_account::Account>>,
    observer: std::path::PathBuf,
    observer_timeout: std::time::Duration,
    tuning: StreamTuning,
    gateway: std::path::PathBuf,
    idle: session::IdleLimit,
) -> axum::Router {
    use axum::extract::{Path, RawQuery};
    let sessions = session::sessions_with_idle(auth, clock.clone(), idle);
    // The account routes, when the router has an account (M5c). The listing
    // state comes from the caller, shared by the picker's route and the model
    // profile save's check of a `hf-file`, so the two read one cache.
    let account_routes = match account {
        Some(account) => hf_account::routes(account, sessions.clone()),
        None => axum::Router::new(),
    };
    let read = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, headers: axum::http::HeaderMap| {
            server::read(connect.clone(), timeout, sessions.clone(), id, headers, key)
        }
    };
    let save = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>,
              headers: axum::http::HeaderMap,
              body: Result<axum::body::Bytes, axum::extract::rejection::BytesRejection>| {
            server::save(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                headers,
                key,
                body,
            )
        }
    };
    let profile_names = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |headers: axum::http::HeaderMap| {
            names::all(connect.clone(), timeout, sessions.clone(), headers)
        }
    };
    let model_profiles = {
        let (connect, sessions, versions_dir) =
            (connect.clone(), sessions.clone(), versions_dir.clone());
        move |headers: axum::http::HeaderMap| {
            model_profiles::list(
                connect.clone(),
                timeout,
                versions_dir.clone(),
                sessions.clone(),
                headers,
            )
        }
    };
    let read_model_info = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, RawQuery(query): RawQuery, headers: axum::http::HeaderMap| {
            model_profiles::model_info(
                connect.clone(),
                timeout,
                sessions.clone(),
                id,
                query,
                headers,
            )
        }
    };
    let create_model_profile = {
        let (connect, sessions, versions_dir) =
            (connect.clone(), sessions.clone(), versions_dir.clone());
        move |headers: axum::http::HeaderMap,
              body: Result<axum::body::Bytes, axum::extract::rejection::BytesRejection>| {
            model_profiles::create(
                connect.clone(),
                write_timeout,
                versions_dir.clone(),
                sessions.clone(),
                headers,
                body,
            )
        }
    };
    let delete_model_profile = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, RawQuery(query): RawQuery, headers: axum::http::HeaderMap| {
            let (connect, sessions) = (connect.clone(), sessions.clone());
            async move {
                match query {
                    None => {
                        model_profiles::remove(connect, write_timeout, sessions, id, headers).await
                    }
                    Some(query) => {
                        model_profiles::remove_files(
                            connect,
                            write_timeout,
                            sessions,
                            id,
                            &query,
                            headers,
                        )
                        .await
                    }
                }
            }
        }
    };
    let linked_files = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>, headers: axum::http::HeaderMap| {
            model_profiles::linked_files(connect.clone(), timeout, sessions.clone(), id, headers)
        }
    };
    let rename_model_profile = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>,
              headers: axum::http::HeaderMap,
              body: Result<axum::body::Bytes, axum::extract::rejection::BytesRejection>| {
            model_profiles::rename(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                headers,
                body,
            )
        }
    };
    let set_model_profile_tags = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        move |Path(id): Path<String>,
              headers: axum::http::HeaderMap,
              body: Result<axum::body::Bytes, axum::extract::rejection::BytesRejection>| {
            model_profiles::set_tags(
                connect.clone(),
                write_timeout,
                sessions.clone(),
                id,
                headers,
                body,
            )
        }
    };
    // One count of streams for the logs and the gateway's traffic.
    let stream_slots = logs::StreamSlots::new();
    router_with(connect.clone(), timeout, sessions.clone(), os_root)
        .merge(session::routes(sessions.clone()))
        .route(
            "/api/instances/{id}/server",
            axum::routing::get(read).put(save),
        )
        .merge(server_profiles::routes(
            connect.clone(),
            timeout,
            write_timeout,
            sessions.clone(),
            key,
            versions_dir.clone(),
        ))
        .route(
            "/api/profiles/model",
            axum::routing::get(model_profiles).post(create_model_profile),
        )
        .route(
            "/api/profiles/model/{id}",
            axum::routing::delete(delete_model_profile),
        )
        .route(
            "/api/profiles/model/{id}/model-info",
            axum::routing::get(read_model_info),
        )
        .route(
            "/api/profiles/model/{id}/files",
            axum::routing::get(linked_files),
        )
        .route(
            "/api/profiles/model/{id}/name",
            axum::routing::put(rename_model_profile),
        )
        .route(
            "/api/profiles/model/{id}/tags",
            axum::routing::put(set_model_profile_tags),
        )
        .route("/api/profiles/names", axum::routing::get(profile_names))
        .merge(model_document::routes(
            connect.clone(),
            timeout,
            write_timeout,
            sessions.clone(),
            versions_dir.clone(),
        ))
        .merge(control::routes(
            connect.clone(),
            timeout,
            write_timeout,
            sessions.clone(),
        ))
        .merge(instances::routes(
            connect.clone(),
            write_timeout,
            sessions.clone(),
        ))
        .merge(instance_pool::routes(
            connect.clone(),
            timeout,
            write_timeout,
            sessions.clone(),
            versions_dir.clone(),
        ))
        .merge(downloads::routes(
            connect.clone(),
            timeout,
            write_timeout,
            sessions.clone(),
        ))
        .merge(strata_prepare::routes(
            connect.clone(),
            timeout,
            write_timeout,
            sessions.clone(),
        ))
        .merge(metrics_routes(
            sessions.clone(),
            observer.clone(),
            observer_timeout,
        ))
        .merge(gateway_routes::routes(
            connect.clone(),
            timeout,
            sessions.clone(),
            gateway,
            observer.clone(),
            stream_slots.clone(),
        ))
        .merge(log_routes(
            connect.clone(),
            timeout,
            sessions.clone(),
            observer,
            observer_timeout,
            tuning,
            stream_slots,
        ))
        .merge(node::routes(
            connect,
            timeout,
            write_timeout,
            sessions.clone(),
            versions_dir,
        ))
        .merge(hf::routes(hf, sessions))
        .merge(account_routes)
        .fallback(unknown_route)
        .layer(axum::extract::DefaultBodyLimit::max(origin::MAX_BODY))
        .layer(axum::middleware::from_fn_with_state(policy, origin::guard))
        .layer(axum::middleware::from_fn(framing))
}

/// The node's metrics routes (`metrics.rs`, M5): the observer's two reads.
fn metrics_routes(
    sessions: std::sync::Arc<session::Sessions>,
    observer: std::path::PathBuf,
    observer_timeout: std::time::Duration,
) -> axum::Router {
    metrics::routes(sessions, observer, observer_timeout)
}

/// The log routes of [`router_with_policy`]: the observer's socket, bound and
/// the stream's tunables on Linux, where the observer serves them; the bff's
/// own file reader on Windows, where the observer serves no log yet and an
/// instance's two log files are read directly (LV6, `ARCHITECTURE.md` "LV: the log screen",
/// Windows). Neither serves the other operating systems.
fn log_routes(
    connect: Connect,
    timeout: std::time::Duration,
    sessions: std::sync::Arc<session::Sessions>,
    observer: std::path::PathBuf,
    observer_timeout: std::time::Duration,
    tuning: StreamTuning,
    slots: std::sync::Arc<logs::StreamSlots>,
) -> axum::Router {
    #[cfg(unix)]
    {
        logs::routes(
            connect,
            timeout,
            sessions,
            observer,
            observer_timeout,
            tuning,
            slots,
        )
    }
    #[cfg(windows)]
    {
        // The file reader reads the log files itself: the observer there has
        // no logs yet.
        let _ = observer;
        logs::file_routes(connect, timeout, sessions, observer_timeout, tuning, slots)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (
            connect,
            timeout,
            sessions,
            observer,
            observer_timeout,
            tuning,
            slots,
        );
        axum::Router::new()
    }
}

/// `router_with_session` with the names the `Host` guard answers beside
/// `localhost` and the IP literals: the whole list, as the `[Bff] Hosts` of the
/// config file gives it, so the guard has no source to re-read; and with
/// `listen`, the address the bff is bound to, which decides whether `localhost`
/// and the loopback addresses are answered.
pub fn router_with_session_and_hosts(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    hosts: Vec<String>,
    listen: std::net::SocketAddr,
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::new(hosts, listen),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::fixed_idle(),
    )
}

/// `router_with_session_and_hosts` with a source for the machine's names, so a
/// test can change what the machine answers. `hosts` is the `[Bff] Hosts` of
/// `bff.ini` when it sets them, the whole list, and then `source` is never
/// asked; `None` is the machine's own names, which `source` answers and the
/// guard re-reads for a `Host` it does not carry.
#[allow(clippy::too_many_arguments)]
pub fn router_with_session_and_host_source(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    hosts: Option<Vec<String>>,
    listen: std::net::SocketAddr,
    source: origin::HostSource,
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::with_source(listen, hosts, source),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::fixed_idle(),
    )
}

/// The router with the log routes (`GET /api/logs/{log}` and its download),
/// reaching the observer at `observer` and giving one request up after
/// `observer_timeout`: the service builds itself through [`router`] at
/// [`OBSERVER_SOCKET`] and [`OBSERVER_TIMEOUT`], and a test hands the route a
/// fake observer of its own (`crates/bff/tests/lv4_logs.rs`).
pub fn router_with_observer(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    observer: std::path::PathBuf,
    observer_timeout: std::time::Duration,
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        observer,
        observer_timeout,
        StreamTuning::production(),
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::fixed_idle(),
    )
}

/// The router with the gateway's routing synopsis read from the admin socket
/// at `gateway` (`GET /api/gateway/routes`, GS111b1; `ARCHITECTURE.md` "The
/// routing synopsis for the web UI"): `timeout` bounds the whole read.
pub fn router_with_gateway(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    gateway: std::path::PathBuf,
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        std::path::PathBuf::from(OBSERVER_SOCKET),
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        gateway,
        session::fixed_idle(),
    )
}

/// The router with both sockets given: the observer's (the log streams) and the
/// gateway's admin socket (`GET /api/gateway/traffic`), for the tests of what
/// the two share.
pub fn router_with_gateway_and_observer(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    gateway: std::path::PathBuf,
    observer: std::path::PathBuf,
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        observer,
        OBSERVER_TIMEOUT,
        StreamTuning::production(),
        gateway,
        session::fixed_idle(),
    )
}

/// The log stream's two tunables, the batching window and the lines a stream
/// buffers before it says `gap`. Production values are
/// [`StreamTuning::production`].
#[derive(Clone, Debug)]
pub struct StreamTuning {
    /// The window lines are gathered into one `lines` event.
    pub batch: std::time::Duration,
    /// The lines one stream buffers; a batch past it keeps the newest and
    /// says `gap`.
    pub buffer_lines: usize,
}

impl StreamTuning {
    /// The design's values: a 250 ms window, 1 000 lines.
    pub fn production() -> Self {
        StreamTuning {
            batch: std::time::Duration::from_millis(250),
            buffer_lines: 1000,
        }
    }
}

/// [`router_with_observer`] with the log stream's tunables given
/// (`crates/bff/tests/lv5_stream.rs`): the service builds itself through
/// [`router`] at [`StreamTuning::production`].
#[allow(clippy::too_many_arguments)]
pub fn router_with_stream(
    connect: Connect,
    timeout: std::time::Duration,
    auth: std::sync::Arc<dyn session::Authenticator>,
    clock: session::Clock,
    key: [u8; 16],
    observer: std::path::PathBuf,
    observer_timeout: std::time::Duration,
    tuning: StreamTuning,
) -> axum::Router {
    let hf = hf::state(hf::runner(), clock.clone(), hf::none());
    router_with_policy(
        connect,
        timeout,
        timeout,
        auth,
        clock,
        key,
        origin::HostPolicy::loopback(),
        crate::node::shipped_versions_dirs(),
        std::path::PathBuf::from("/"),
        hf,
        None,
        observer,
        observer_timeout,
        tuning,
        std::path::PathBuf::from(GATEWAY_SOCKET),
        session::fixed_idle(),
    )
}

/// The answer to a path no route serves (LO1): under `/api/`, the keyed 404
/// `unknown-route`; any other path the bare 404. The same-origin guard in front
/// of it covers every method.
async fn unknown_route(uri: axum::http::Uri) -> axum::response::Response {
    use axum::response::IntoResponse;
    if uri.path().starts_with("/api/") {
        return session::error(axum::http::StatusCode::NOT_FOUND, "unknown-route", &[]);
    }
    axum::http::StatusCode::NOT_FOUND.into_response()
}

/// The headers every reply carries: `X-Frame-Options: DENY` keeps a page
/// of any other site from showing this UI in a frame (clickjacking),
/// `X-Content-Type-Options: nosniff` keeps a browser from reading a body as a
/// type it is not (MIME sniffing), and the page's `Content-Security-Policy`
/// (the policy the web UI is built to; `crates/bff/README.md`). The bff
/// answers plain HTTP on the address the administrator chose, so a reply says
/// these even when no route built it.
const SECURITY_HEADERS: [(axum::http::HeaderName, axum::http::HeaderValue); 3] = [
    (
        axum::http::HeaderName::from_static("x-frame-options"),
        axum::http::HeaderValue::from_static("DENY"),
    ),
    (
        axum::http::HeaderName::from_static("x-content-type-options"),
        axum::http::HeaderValue::from_static("nosniff"),
    ),
    (
        axum::http::HeaderName::from_static("content-security-policy"),
        axum::http::HeaderValue::from_static(
            "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src data:; connect-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types 'none'",
        ),
    ),
];

/// [`SECURITY_HEADERS`] written on the way out of the whole router: the
/// outermost layer, so the guard's 403, the body cap's 413 and the 404 and 405
/// the router answers itself carry them too. `insert` replaces, so each header
/// stands exactly once whatever a route wrote.
async fn framing(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let mut response = next.run(request).await;
    for (name, value) in SECURITY_HEADERS {
        response.headers_mut().insert(name, value);
    }
    response
}

/// The manager of this system: the D-Bus service on Linux, the named pipe on
/// Windows, none on macOS; under the test redirect (`PRIVATE_AI_DATA_ROOT`)
/// none, so a test never dials the real one. The principal is the signed-in
/// user the call acts for: the client is bound to them (`acting_for`), so
/// their guarded calls name them; with `None` the client is the bff's own,
/// as the bff's account has no right of its own.
fn system_connect(principal: Option<&str>) -> Result<Client, ClientError> {
    if std::env::var_os("PRIVATE_AI_DATA_ROOT").is_some() {
        return Err(ClientError::Unavailable);
    }
    #[cfg(target_os = "linux")]
    {
        let client = pai_core::client::dbus::DbusClient::connect_system()?;
        Ok(match principal {
            Some(user) => Box::new(client.acting_for(user)) as Client,
            None => Box::new(client) as Client,
        })
    }
    #[cfg(windows)]
    {
        let client = pai_core::client::pipe::connect()?;
        Ok(match principal {
            Some(user) => Box::new(client.acting_for(user)) as Client,
            None => Box::new(client) as Client,
        })
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = principal;
        Err(ClientError::Unavailable)
    }
}

/// `GET /api/version`: `{"version", "name", "os": {"name", "version",
/// "kernel"}}`, to a signed-in reader. `version` is the framework's own (the
/// packages pin it); `name` is this machine's host name, the same value
/// `GET /api/node` answers, so the navigation labels the node without waiting
/// on that read's manager call; `os` is the operating system of the machine the
/// bff runs on, read here by the `pai-core` host reader from `os_root` (the
/// service's own root is `/`), every field a string or `null` (a host that
/// answers no os-release is a name and a version of `null`, the kernel beside
/// them). The read asks the manager nothing, and it leaves the session's idle
/// deadline where it was, so a page that only polls it signs itself out at the
/// idle timeout. With no live session the answer is 401 `session-required` and
/// no `Set-Cookie`; the session gates the read, nothing else.
async fn version(
    sessions: std::sync::Arc<session::Sessions>,
    os_root: std::path::PathBuf,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::{http::StatusCode, response::IntoResponse};
    if sessions.peek(&headers).is_none() {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
    let os = pai_core::host::os(&os_root);
    axum::Json(serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "name": node::name(&listen::hostname()),
        "os": {
            "name": os.name,
            "version": os.version,
            "kernel": os.kernel,
        },
    }))
    .into_response()
}

/// `GET /api/instances`: `[{"id", "label", "engine", "serverProfile", "state",
/// "port", "tags", "instanceTags", "boot", "removable", "instanceProfile",
/// "hostname", "bind", "dynamicPort", "urls", "converged", "reason",
/// "pendingRestart", "failure"}]` in the manager's order (llama.cpp's ids
/// first, the rows of the other engines after), to a signed-in reader, or
/// `{"key": <strings key>, "args": []}`, never the manager's detail. `engine`
/// is the row's own engine, `"llama.cpp"` or `"strata"`, and llama.cpp's when
/// the manager answers no row for the id. The
/// manager's row of the instance carries the server profile it runs, named as
/// the manager names it (`serverProfile`, `null` when the row names none: the
/// page shows which `server@<profile>.ini` the instance reads), its `label`
/// (the `Label` of the instance's section, trimmed as the manager wrote it,
/// `null` when the section carries none and when the rows do not mention the
/// instance: the page falls back to the engine and the port), the port and
/// the two tag lists:
/// `port` is the configured one, `tags` the union the bff builds of the two
/// lists (the server profile's first, none twice), `instanceTags` the
/// instance's own list, the one the editor saves back. `boot` is the
/// instance's own start-at-boot flag (`BootEnabled`); one the service manager
/// cannot answer is `null`. `removable` says the page may offer a remove of the
/// row: true of every id, since no id is protected (the removal refuses a
/// running one, whatever its state). `instanceProfile` is
/// the instance profile the record binds and `hostname` the host of its
/// section, each `null` when the record carries neither: the instance then takes
/// its bind from its server profile. `bind` is the instance's bind choice
/// (canonical, empty when the section carries none) and `dynamicPort` the
/// section's dynamic-port flag (BL5); `urls` is the list the manager's row
/// gives for the choice on the row's port, always present and empty when the
/// section carries no address (BL5u). `converged`, `reason` and `pendingRestart`
/// are the manager's states of the row: `converged` false goes with a `reason`
/// of `{"key", "args"}` naming the check the row fails, and `pendingRestart` is
/// true when the running instance is not what the render says. `failure` is
/// the reason of the row's failed run (BLs4): the flat `{key, args}` pair the
/// manager's failure read answers for a `failed` row whose reason it reads,
/// plus the `run` member the read names (BLs5d, brief 67 SD.2: the
/// invocation the reason was read for, left out when there is none), `null`
/// for every other row and for a reason that cannot be read.
/// The failed rows' reasons are read as the signed-in user (the `As` form,
/// never as the bff's own account), all at once, under the same bound as the
/// list. With no live
/// session the answer is 401 `session-required`, the manager is not connected
/// to, and no `Set-Cookie` goes out. The session gates the read and is the
/// principal of the reason reads only: the list, the rows, the states and the
/// boot flags are what the manager answers of the bff's own account, so
/// `connect` is handed `None` for them, and the idle
/// deadline stays where it was (the page polls this read). A manager with no
/// rows to answer (an install of an older protocol) leaves every row with
/// port 0, no label and no tags: the rows are extra, not a part of the read that can
/// fail it. So is a boot flag: one that cannot be read is `null` on that item
/// and the list is answered.
async fn instances(
    connect: Connect,
    timeout: std::time::Duration,
    sessions: std::sync::Arc<session::Sessions>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    let Some(identity) = sessions.peek(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    // One bound for the whole read, the list and the failed rows' reasons
    // alike: whatever is left of it after the list is all the reasons get.
    let deadline = tokio::time::Instant::now() + timeout;
    let list_connect = connect.clone();
    let ask = tokio::task::spawn_blocking(
        move || -> Result<(Vec<serde_json::Value>, Vec<String>), ClientError> {
            let client = list_connect(None)?;
            let mut ids = client.list_instances()?;
            let rows = client.instances().unwrap_or_default();
            // The bus names llama.cpp's ids only (ARCHITECTURE.md "S6d decisions" 2): the
            // rows of every other engine follow them, in the rows' order.
            for row in &rows {
                if !ids.contains(&row.id) {
                    ids.push(row.id.clone());
                }
            }
            let mut list = Vec::new();
            // BLs4: the ids whose state is `failed`, collected for the reason
            // reads; their rows carry `failure: null` until the reads answer.
            let mut failed = Vec::new();
            for id in ids {
                let row = rows.iter().find(|row| row.id == id);
                match client.status(&id) {
                    Ok(state) => {
                        if state == pai_core::client::InstanceState::Failed {
                            failed.push(id.clone());
                        }
                        list.push(serde_json::json!({
                        "id": id,
                        "label": row.and_then(|row| row.label.clone()),
                        "engine": row.map_or_else(|| ENGINE_LLAMA_CPP.to_string(), |row| row.engine.clone()),
                        "serverProfile": row.and_then(|row| row.server_profile.clone()),
                        "state": state.name(),
                        "port": row.map_or(0, |row| row.port),
                        "tags": tags_of_row(row),
                        "instanceTags": row.map_or_else(Vec::new, |row| row.instance_tags.clone()),
                        "boot": client.boot_enabled(&id).ok(),
                        "removable": true,
                        "instanceProfile": row.and_then(|row| row.instance_profile.clone()),
                        "hostname": row.and_then(|row| row.hostname.clone()),
                        "bind": row.map_or_else(String::new, |row| row.bind.clone()),
                        "dynamicPort": row.is_some_and(|row| row.dynamic_port),
                        "urls": row.map_or_else(Vec::new, |row| row.urls.clone()),
                        "converged": row.is_none_or(|row| row.converged),
                        "reason": row
                            .and_then(|row| row.reason.clone())
                            .map(|reason| serde_json::json!({ "key": reason.key, "args": reason.args })),
                        "pendingRestart": row.is_some_and(|row| row.pending_restart),
                        "failure": serde_json::Value::Null,
                        "group": row.and_then(|row| row.group.clone()),
                        "startOnRequest": row.and_then(|row| row.gateway_start),
                        "switching": switching_value(row.and_then(|row| row.switching.as_ref())),
                    }));
                    }
                    Err(ClientError::NoInstance) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok((list, failed))
        },
    );
    let (mut list, failed) = match tokio::time::timeout_at(deadline, ask).await {
        Ok(Ok(Ok(pair))) => pair,
        Ok(Ok(Err(ClientError::Unavailable))) | Err(_) => {
            return session::error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
        }
        Ok(Ok(Err(ClientError::NotAuthorized))) => {
            return session::error(StatusCode::BAD_GATEWAY, "client-not-authorized", &[]);
        }
        Ok(Ok(Err(_))) | Ok(Err(_)) => {
            return session::error(StatusCode::BAD_GATEWAY, "client-other", &[]);
        }
    };
    // BLs4 (ARCHITECTURE.md, the BLs design, step 5): the reason of a failed
    // run, asked only for the rows whose state is `failed`, as the flat
    // `{key, args}` or `null`. BLs5d (brief 67 SD.2): the read is
    // `instance_failure_read`, the reason with the run it belongs to, and the
    // row's `failure` gains the run beside the pair when there is one. The
    // read goes as the signed-in user, the `As` form, never as the bff's own
    // account, and the failed rows are read at once, under the same bound as
    // the list; a reason that cannot be read is `null` on its row without
    // failing the list.
    if !failed.is_empty() {
        let mut set = tokio::task::JoinSet::new();
        for id in failed {
            let connect = connect.clone();
            let user = identity.user.clone();
            set.spawn_blocking(move || {
                let read = connect(Some(user.as_str())).and_then(|client| {
                    client
                        .instance_failure_read(&id)
                        .or_else(|failure| match failure {
                            // A transport that cannot make the call (an older
                            // manager) still answers the BLs4 reason, with no run:
                            // the page then falls back to the reason alone (67
                            // SC.4).
                            ClientError::Other(_) => client.instance_failure(&id).map(|reason| {
                                reason.map(|reason| pai_core::unit_failure::FailureRead {
                                    reason,
                                    run: None,
                                })
                            }),
                            other => Err(other),
                        })
                });
                (id, failure_value(read))
            });
        }
        let mut reasons = Vec::new();
        while let Ok(Some(answer)) = tokio::time::timeout_at(deadline, set.join_next()).await {
            if let Ok(pair) = answer {
                reasons.push(pair);
            }
        }
        for (id, failure) in reasons {
            if let Some(row) = list.iter_mut().find(|row| row["id"] == id.as_str()) {
                row["failure"] = failure;
            }
        }
    }
    axum::Json(list).into_response()
}

/// A row's `switching` as the routes carry it: `null` for none.
fn switching_value(switching: Option<&pai_core::client::InstanceSwitching>) -> serde_json::Value {
    switching.map_or(serde_json::Value::Null, |switching| {
        serde_json::json!({
            "phase": switching.phase,
            "target": switching.target,
            "stopping": switching.stopping,
        })
    })
}

/// BLs4: one failed row's `failure`, as the reason read answered it: the flat
/// `{key, args}` pair of the reason, `null` for no reason and for a read that
/// cannot be read. BLs5d (brief 67 SD.2): the pair carries the run the reason
/// was read for as a `run` member when the read names one, and the member is
/// left out when it names none (never `null`, never `""`).
fn failure_value(
    read: Result<Option<pai_core::unit_failure::FailureRead>, ClientError>,
) -> serde_json::Value {
    read.ok()
        .flatten()
        .map(|read| {
            let (key, args) = pai_core::unit_failure::wire_parts(&read.reason);
            match read.run {
                Some(run) => serde_json::json!({ "key": key, "args": args, "run": run }),
                None => serde_json::json!({ "key": key, "args": args }),
            }
        })
        .unwrap_or(serde_json::Value::Null)
}

/// The tags of one row of `Instances`, as the list carries them: the server
/// profile's list first, then the instance's own, none twice. No row is no
/// tags.
fn tags_of_row(row: Option<&pai_core::client::InstanceInfo>) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    if let Some(row) = row {
        for tag in row.profile_tags.iter().chain(row.instance_tags.iter()) {
            if !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
    }
    tags
}

/// The embedded web UI: (path under its directory, bytes, content type) for
/// each file, generated by `build.rs`.
mod fe {
    include!(concat!(env!("OUT_DIR"), "/fe_files.rs"));
}

/// `Cache-Control` of the page: the one unhashed file, revalidated on each load.
const NO_CACHE: &str = "no-cache";

/// `Cache-Control` of an asset: its name carries a content hash, cached a year.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// The embedded file at `path`, or a 404. Only a path in the table matches,
/// so `..` reaches nothing else. The file carries `cache`; the 404 carries none.
fn serve(path: &str, cache: &'static str) -> axum::response::Response {
    use axum::http::{header, StatusCode};
    use axum::response::IntoResponse;
    match fe::FILES.iter().find(|(p, _, _)| *p == path) {
        Some((_, bytes, content_type)) => (
            [
                (header::CONTENT_TYPE, *content_type),
                (header::CACHE_CONTROL, cache),
            ],
            *bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

// Cross-cutting tests (the lock lint); the HTTP and config tests are in
// tests/, through the public API.
#[cfg(test)]
mod tests;
