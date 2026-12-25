//! The llama-server launch, shared by the configurator's `runstate::start()` and
//! `pai-manager run-instance` (`instance_command`): `server_args()` is
//! the single source of truth for the arg list, `env_vars()` the settings
//! llama.cpp exposes only as env vars, `launch_command()` the process with its
//! cwd, `LLAMA_CACHE` and the ROCm PATH prepend (`proc::prepend_rocm_path`:
//! HIP devices vanish without it). Process control and the log stay in the
//! configurator (`runstate.rs`).

/// `true` if the model profiles file at `path` has at least one model profile section. The
/// render's global `[*]` holds defaults for every model profile, not a model profile of its
/// own, so a file with only that section loads nothing.
pub fn has_model_profiles_in(path: &std::path::Path) -> bool {
    crate::ini::read_all(path).iter().any(|s| s.id != "*")
}

// ── Launch argument assembly (server_args) ───────────────────────────────

/// The full llama-server argument list derived from server.ini.
/// Single source of truth for both `start()` and `command_line()`.
pub fn server_args(
    cfg: &crate::server_cfg::ServerConfig,
    models_path: &std::path::Path,
) -> Vec<String> {
    let hostname = cfg.hostname_or_default();

    let mut args: Vec<String> = vec![
        "--models-preset".into(),
        models_path.to_string_lossy().into_owned(),
    ];

    // --port / --models-max are omitted when unset (the UI's "default" checkbox
    // stores None). Forcing a value here is exactly what made "default" still
    // emit `--port` / `--models-max 1`; omitting the flag lets llama.cpp apply
    // its own default (port `server_cfg::DEFAULT_PORT`; 4 resident models), which
    // is why that constant must track the bundled release. A 0 port is never
    // valid so it counts as unset, but models-max 0 (= unlimited) IS a real
    // value and is passed through.
    if let Some(p) = cfg.port.filter(|&n| n > 0) {
        args.push("--port".into());
        args.push(p.to_string());
    }
    if let Some(mm) = cfg.models_max {
        args.push("--models-max".into());
        args.push(mm.to_string());
    }
    // Same omit-when-unset rule; an explicit 0 (off, llama.cpp's default) is
    // passed as written.
    if let Some(mm) = cfg.models_memory_margin {
        args.push("--models-memory-margin".into());
        args.push(mm.to_string());
    }

    // `localhost` goes as the address our own clients dial, never as the name:
    // the engine binds only the first address the name resolves to, the IPv6
    // loopback on Windows, where nothing of ours would find it.
    let mut hosts: Vec<String> = Vec::new();
    for host in crate::net_ifaces::parse_hosts(&hostname) {
        let host = if host.eq_ignore_ascii_case("localhost") {
            crate::http::LOOPBACK.to_string()
        } else {
            host
        };
        // The engine takes no address twice.
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    args.push("--host".into());
    args.push(crate::net_ifaces::join_hosts(&hosts));

    // --no-ui : no built-in chat UI. Only the OFF state is spelled out: on is
    //   llama.cpp's default, so on and unset both pass nothing. It belongs on
    //   THIS line because the router serves the page itself
    //   (`server_http_context::init` on the router's params, server.cpp main);
    //   the children inherit it through `base_preset`, harmlessly. The API
    //   routes are registered regardless, so every client but the browser page
    //   is unaffected.
    let ui = cfg.webui_or_default();
    if !ui {
        args.push("--no-ui".into());
    }

    // --webui-mcp-proxy : serve the built-in web UI's MCP proxy endpoint. A
    //   presence flag, omitted when off (llama.cpp then defaults it disabled),
    //   and omitted with the UI off: upstream registers `/cors-proxy` whatever
    //   `--no-ui` says, and nothing but the UI calls it, so the stored choice
    //   would only open an experimental endpoint for nobody.
    if ui && cfg.webui_mcp_proxy_or_default() {
        args.push("--webui-mcp-proxy".into());
    }

    // -lv N : log verbosity threshold into the captured llama-server.log.
    //   Framework default 4 (per-request logging) when unset; always passed
    //   (the Server tab's Advanced card exposes the level).
    args.push("-lv".into());
    args.push(cfg.log_verbosity_or_default().to_string());

    // CPU thread counts: when unset ("auto") omit the flag entirely so llama.cpp
    // applies its own default; only pass an explicit value when the user set one.
    // (We must NOT substitute a computed default here; that would defeat "auto".)
    if let Some(t) = cfg.threads.filter(|&n| n > 0) {
        args.push("-t".into());
        args.push(t.to_string());
    }
    if let Some(tb) = cfg.threads_batch.filter(|&n| n > 0) {
        args.push("--threads-batch".into());
        args.push(tb.to_string());
    }

    // --device LIST : the GPUs of this server profile, one argument with the
    //   commas kept. Omitted when unset, which is every GPU of the node, as
    //   before the key existed; `none` is passed as the value `none` (CPU
    //   only). `Devices` is the GPUs every model of the instance may use, and
    //   the GPUs of a model that names none. This flag rides the DIRECT launch
    //   only (macOS, `pai` runs llama-server itself and writes no render, so
    //   nothing else carries the set): the manager's router launch drops it
    //   (`instance_command`), because the router overlays its own argv on every
    //   model profile (`preset.merge(base_preset)`) and would move each model
    //   onto the profile's first GPU. The render carries the set there instead:
    //   every model section's `device` line (ARCHITECTURE.md, "DV: a server
    //   profile's `Devices` overrides each model's `device` unseen").
    if let Some(d) = crate::server_cfg::opt_nonblank(cfg.devices.clone()) {
        args.push("--device".into());
        args.push(d);
    }

    // NO --tensor-split, --split-mode, --override-tensor, -lm, -fit
    //   (nor its --fit-ctx / --fit-target), --prefill-assistant, --cache-reuse,
    //   --ctx-checkpoints, --checkpoint-min-step, --kv-unified,
    //   --kv-unified-per-slot, --moe-cache-mib, --repack, --no-host, --spec-draft-n-ubatch
    //   or --mmproj-device here: those are per-model-profile keys (the GPU
    //   distribution, the tensor placement, load-mode, fit, prefill-assistant,
    //   the prompt cache, the KV layout, the expert cache and repacking, the
    //   drafter, mmproj-device). The router copies its own args over every model profile (`preset.merge(base_preset)`), so any of them on this
    //   line would override each model's own value.
    // --slot-save-path DIR : turns on the /slots save|restore endpoints, which is
    //   what `slot_state` calls around a stop and a start. Emitted only when the
    //   feature is on, because the flag is not free: llama.cpp validates the
    //   directory while PARSING it and throws "not a directory" on a missing one,
    //   so an always-on flag would turn a deleted folder into a server that
    //   refuses to start. `start()` creates the directory first for the same
    //   reason.
    //
    //   It reaches the per-model CHILDREN even though it is the ROUTER's flag,
    //   and by an unusual route: the option has no env name, so it cannot ride a
    //   model profile key, but `get_map_key_opt` (common/preset.cpp) also maps every
    //   option by its flag name with the dashes stripped. The router therefore
    //   parses its own argv into `base_preset` and merges that onto every model
    //   (`preset.merge(base_preset)`), and `unset_reserved_args` does not prune
    //   it. See the slot_state module header.
    if cfg.save_state_on_shutdown_or_default() {
        args.push("--slot-save-path".into());
        args.push(cfg.state_dir_or_default());
    }
    args
}

/// The environment llama-server is launched with, beyond the inherited one and
/// the ROCm PATH prepend (`proc::prepend_rocm_path`). LLAMA_CACHE is set
/// separately in `start()`: it comes from a path helper, not from a bare config
/// field. This is the sibling of `server_args` for the settings llama.cpp exposes
/// ONLY as env vars, so `start()` and `command_line()` render the same launch.
pub fn env_vars(cfg: &crate::server_cfg::ServerConfig) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = Vec::new();
    // ROCBLAS_USE_HIPBLASLT: rocBLAS's switch between its two GEMM backends. Read
    // by rocBLAS itself (llama.cpp has no flag for it and never sees it) and
    // parsed as an INT, so the value is "1"/"0", never "true"/"false". `0` forces
    // Tensile, which is the cure for gfx1201's hipBLASLt failing the second
    // 16-bit GEMM of a process (see server_cfg::rocblas_use_hipblaslt). Unset
    // exports nothing at all, which is a third state and the default.
    if let Some(on) = cfg.rocblas_use_hipblaslt {
        env.push((
            "ROCBLAS_USE_HIPBLASLT".into(),
            if on { "1" } else { "0" }.into(),
        ));
    }
    // HSA_USERPTR_FOR_PAGED_MEM / HSA_SVM_FOR_PAGED_MEM: with both at `0` the
    // ROCm runtime (libhsakmt) maps paged host memory through the driver's GTT,
    // so compaction and reclaim stop evicting this process's GPU queues (see
    // server_cfg::rocm_host_memory_gtt and `ARCHITECTURE.md` "ROCm host memory
    // as GTT"). Unset is the on state, so the pair goes out unless the profile
    // says `false`, and to every backend: only ROCm reads these two, the others
    // ignore an env they never ask for.
    if cfg.rocm_host_memory_gtt != Some(false) {
        env.push(("HSA_USERPTR_FOR_PAGED_MEM".into(), "0".into()));
        env.push(("HSA_SVM_FOR_PAGED_MEM".into(), "0".into()));
    }
    // LLAMA_MOE_CACHE_DIRECT_IO: llama.cpp's direct I/O for the MoE expert cache
    // (see server_cfg::moe_cache_direct_io). llama.cpp parses it with `atoi`, so
    // `false` must be the `0`: the absence would leave llama.cpp to decide.
    if let Some(on) = cfg.moe_cache_direct_io {
        env.push((
            "LLAMA_MOE_CACHE_DIRECT_IO".into(),
            if on { "1" } else { "0" }.into(),
        ));
    }
    // GGML_CUDA_ALLREDUCE: the AllReduce of `--split-mode tensor`, read by
    // ggml-cuda and ggml-hip alike (one source, one name). Normalized here as
    // well as on read: the backend runs an unknown word as `none` behind a
    // warning (see server_cfg::cuda_allreduce). Unset exports nothing.
    if let Some(mode) = cfg
        .cuda_allreduce
        .as_deref()
        .and_then(crate::server_cfg::normalize_allreduce)
    {
        env.push(("GGML_CUDA_ALLREDUCE".into(), mode.into()));
    }
    // NCCL_SOCKET_IFNAME: the bootstrap interface the collective library
    // connects the GPUs over. Exported beside the AllReduce choice that reaches
    // the library (`nccl`, or unset: on Linux the default tries it first), and
    // never under `internal` or `none`, where the library is not used. Unset
    // names the loopback, `lo`, which always works, even at boot before the
    // network card has an address (see server_cfg::nccl_socket_ifname). A
    // Linux launch export only: the collective library does not exist on
    // Windows, so the export is cfg'd out there.
    #[cfg(target_os = "linux")]
    if cfg
        .cuda_allreduce
        .as_deref()
        .and_then(crate::server_cfg::normalize_allreduce)
        .is_none_or(|mode| mode == "nccl")
    {
        env.push((
            "NCCL_SOCKET_IFNAME".into(),
            cfg.nccl_socket_ifname
                .clone()
                .unwrap_or_else(|| "lo".into()),
        ));
    }
    // GGML_CUDA_DISABLE_GRAPHS: ggml tests PRESENCE, not value, so off must
    // export nothing (an `=0` would disable graphs all the same).
    if cfg.cuda_disable_graphs {
        env.push(("GGML_CUDA_DISABLE_GRAPHS".into(), "1".into()));
    }
    // LLAMA_ATTN_ROT_DISABLE: read by llama.cpp with `atoi`.
    if cfg.attn_rot_disable {
        env.push(("LLAMA_ATTN_ROT_DISABLE".into(), "1".into()));
    }
    // ROCP_TOOL_ATTACH: what rocprofiler-sdk requires of a process before
    // `rocprofv3 --attach` may trace it. Off exports nothing.
    if cfg.rocprof_attach {
        env.push(("ROCP_TOOL_ATTACH".into(), "1".into()));
    }
    env
}

// ── Launch command ──────────────────────────────────────────────────────

/// The llama-server process of `cfg` and `models_path`, before its stdio:
/// args, cwd and env, shared by `start()` and `instance_command()`.
pub fn launch_command(
    exe: &std::path::Path,
    cfg: &crate::server_cfg::ServerConfig,
    models_path: &std::path::Path,
) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(server_args(cfg, models_path));

    cmd.current_dir(crate::paths::data_root());
    cmd.env("LLAMA_CACHE", cfg.models_dir_or_default());
    // Settings llama.cpp exposes only as env vars; inherited by the router's
    // per-model children, so they cover every model profile.
    for dev in env_vars(cfg) {
        cmd.env(dev.0, dev.1);
    }
    // Make ggml-hip.dll loadable: the HIP SDK's bin dir isn't on the system
    // PATH, and ggml silently skips a backend whose DLL deps don't resolve.
    crate::proc::prepend_rocm_path(&mut cmd);
    cmd
}

// ── Service launch (pai-manager run-instance) ─────────────────────

/// Why `instance_command` built no launch.
#[derive(Debug, PartialEq, Eq)]
pub enum LaunchError {
    /// The id is not a valid instance id (`paths::valid_instance_id`).
    InvalidId,
    /// The record of the instances (`instances.ini`) has no section for the
    /// instance, or its section names no server profile; the path is the
    /// record.
    NoConfig(std::path::PathBuf),
    /// The instance's `models@<id>.ini` has no model profile section
    /// (`start()`'s `has_model_profiles`).
    NoModelProfiles,
    /// SaveStateOnShutdown is on and this slot-state directory could not be
    /// created, for this reason.
    StateDir(std::path::PathBuf, std::io::ErrorKind),
    /// The launch file's `Bind` line names a choice this node resolves to no
    /// address right now: a value the grammar refuses, or an interface with no
    /// address. The launch fails closed rather than pass a host the choice
    /// does not name. The value is the `Bind` line as written.
    BindNoAddress(String),
}

/// The prefix of the launch render: `launch@<id>.ini`, the server config
/// instance `id` launches with, the second file of the pair the apply writes
/// beside `models@<id>.ini` (`ARCHITECTURE.md`, "Convergence: idempotent apply,
/// drift and the last good render").
pub const LAUNCH_PREFIX: &str = "launch@";

/// `launch@<id>.ini` in `paths::engine_config_dir()`, the server config the
/// instance `id` launches with: the manager writes it with the rest of the
/// instance's pair, the launch reads it in place of resolving
/// `server@<profile>.ini`. None for an invalid id.
pub fn instance_launch_ini(instance: &str) -> Option<std::path::PathBuf> {
    instance_launch_ini_in(&crate::paths::engine_config_dir(), instance)
}

/// [`instance_launch_ini`] in the config folder `dir`.
pub fn instance_launch_ini_in(dir: &std::path::Path, instance: &str) -> Option<std::path::PathBuf> {
    crate::paths::valid_instance_id(instance)
        .then(|| dir.join(format!("{LAUNCH_PREFIX}{instance}.ini")))
}

/// The llama-server launch of instance `instance`: the section `instance` of
/// `paths::instances_ini()` names the server profile in its `ServerProfile`
/// key, and `exe` is launched with `server_args()` of that profile's file
/// `server@<profile>.ini`; the model profiles stay the render of the instance
/// id, `models@<id>.ini`, with the cwd and env `start()` sets, except
/// `LLAMA_CACHE`, which is `paths::instance_cache_dir()`, a folder that does
/// not exist under a root-owned folder (`ARCHITECTURE.md`, "An instance
/// serves only its own model profiles"). Its slot-state
/// folder, when its server profile leaves `StateDir` unset, is the folder of
/// the instance below the engine's state folder, so one instance's snapshots
/// never sit in another's. No log, no rotation: the service manager captures
/// the output.
pub fn instance_command(
    instance: &str,
    exe: &std::path::Path,
) -> Result<std::process::Command, LaunchError> {
    if !crate::paths::valid_instance_id(instance) {
        return Err(LaunchError::InvalidId);
    }
    // The launch render the manager wrote, when it wrote one: the server
    // profile's text with this instance's address over it, so the launch reads
    // the one file the apply left (`ARCHITECTURE.md`, "Convergence"). Before the
    // first render there is none, and the profile is resolved as it always was:
    // the record of the instances, and the server profile its section names. A
    // record with no section, a section with no key, a key with an empty value,
    // a name that builds no file: no profile to read, and the refusal names the
    // record.
    let record = crate::paths::instances_ini();
    let ini = match instance_launch_ini(instance).filter(|path| path.is_file()) {
        Some(path) => path,
        None => {
            let profile = crate::paths::instance_server_profile(instance)
                .ok_or_else(|| LaunchError::NoConfig(record.clone()))?;
            // The profile's file.
            let ini = crate::paths::instance_ini(&profile)
                .ok_or_else(|| LaunchError::NoConfig(record.clone()))?;
            if !ini.is_file() {
                return Err(LaunchError::NoConfig(ini));
            }
            ini
        }
    };
    let models_path = crate::paths::instance_models(instance).ok_or(LaunchError::InvalidId)?;
    if !has_model_profiles_in(&models_path) {
        return Err(LaunchError::NoModelProfiles);
    }
    // The instance's own snapshot folder, below the engine's state root: it is
    // the default `with_instance_defaults` fills in when the profile leaves
    // `StateDir` unset, and `ensure_dir` below creates it before the spawn.
    let mut cfg = with_record_address(
        with_instance_defaults(
            crate::server_cfg::load_from(&ini),
            cfg!(any(windows, target_os = "linux")),
            &crate::paths::default_models_dir(),
            &crate::paths::instance_state_dir().join(instance),
        ),
        instance,
    );
    // BL3: the instance's bind choice, the `Bind` line the manager wrote into
    // the launch file, resolved to the literals llama-server binds at this
    // moment: they ride `--host` in place of any `Hostname` (ARCHITECTURE.md
    // "Bind addresses as a choice, and a dynamic port", the instances part).
    // The choice IS the address, so a `Bind` line never falls back to the
    // file's `Hostname`: a choice the grammar refuses, and one that resolves to
    // no address, fail the launch closed rather than bind an address the choice
    // does not name.
    // The resolution is of this moment only, with no wait: the launcher
    // (`run-instance` before its exec, `instance_main` before its spawn) waits
    // up to 30 s for an interface the choice names to hold an address before it
    // calls this (ARCHITECTURE.md, "Bind addresses as a choice, and a dynamic
    // port", the launcher's wait), so this resolves once and fails closed when
    // there is still nothing.
    if let Some(text) = crate::ini::read_section(&ini, "Server").get("Bind") {
        let bind =
            crate::bind::parse(text).map_err(|_| LaunchError::BindNoAddress(text.clone()))?;
        let host = crate::bind::llama_host(&bind, &crate::bind::machine_interfaces());
        if host.is_empty() {
            return Err(LaunchError::BindNoAddress(text.clone()));
        }
        cfg.hostname = Some(host);
    }
    // Before the spawn, as in `start()`: llama.cpp refuses a missing
    // `--slot-save-path` directory during argument parsing.
    if cfg.save_state_on_shutdown_or_default() {
        crate::slot_state::ensure_dir(&cfg)
            .map_err(|e| LaunchError::StateDir(crate::slot_state::state_dir(&cfg), e.kind()))?;
    }
    // DV1: the render carries the GPU set, not the router's argv. The router
    // overlays its own argv on every model profile, so `--device` here would
    // move each model onto the profile's first GPU; the manager's render writes
    // each model section's `device` instead (ARCHITECTURE.md, "DV: a server
    // profile's `Devices` overrides each model's `device` unseen"). The direct
    // launch (macOS, no render) keeps the flag: `server_args` still passes it.
    cfg.devices = None;
    let mut cmd = launch_command(exe, &cfg, &models_path);
    cmd.current_dir(instance_current_dir(
        cfg!(windows),
        &crate::paths::data_root(),
        &crate::paths::instance_state_dir(),
    ));
    // The instance sees no cache: LLAMA_CACHE names the fixed folder that
    // does not exist under a root-owned folder, over the ModelsDir
    // `launch_command` set from the config (`ARCHITECTURE.md`, "An instance
    // serves only its own model profiles", decision 1). Nothing creates it.
    cmd.env("LLAMA_CACHE", crate::paths::instance_cache_dir());
    // The environment only: the argv, the render and the shown command line
    // carry no token.
    // A clock before the epoch has no time to judge the expiry by: no token.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64);
    if let Some(token) = now.and_then(|now| {
        instance_hf_token(&crate::paths::system_config_dir(), now, &|name| {
            std::env::var_os(name).is_some()
        })
    }) {
        cmd.env("HF_TOKEN", token);
    }
    Ok(cmd)
}

/// The defaults of an instance the manager launches, filled into `cfg`
/// where `server@<id>.ini` leaves ModelsDir or StateDir unset or blank:
/// under the manager (`under_manager`: Windows and Linux) the folder `models`
/// (`paths::default_models_dir`, whatever the profile names: F5) and the
/// state folder `state` (`paths::instance_state_dir`: under
/// `%ProgramData%\llama.cpp` on Windows, the service user's on Linux), the
/// ones the configurator names as the instance's defaults, not the launching
/// account's own; otherwise `cfg` unchanged.
pub fn with_instance_defaults(
    cfg: crate::server_cfg::ServerConfig,
    under_manager: bool,
    models: &std::path::Path,
    state: &std::path::Path,
) -> crate::server_cfg::ServerConfig {
    if !under_manager {
        return cfg;
    }
    let unset = |v: &Option<String>| v.as_deref().is_none_or(|s| s.trim().is_empty());
    let mut cfg = cfg;
    cfg.models_dir = Some(models.to_string_lossy().into_owned());
    if unset(&cfg.state_dir) {
        cfg.state_dir = Some(state.to_string_lossy().into_owned());
    }
    cfg
}

/// The server config `cfg` with the address of the instance `instance` over it:
/// the `Hostname` and `Port` of its section of `paths::instances_ini()`
/// (`paths::instance_address`), where the model data model of `ARCHITECTURE.md`
/// "Instance profiles" keeps them as the effective values the migration moved
/// out of the server profile. Each key answers on its own, and a record that
/// carries neither, as the record of an install the migration has not written,
/// leaves the profile's own answer standing. The launch reads it, and so does
/// the manager's read of an instance's config (`manager`'s `instance_cfg`), so
/// the two never drift apart.
pub fn with_record_address(
    cfg: crate::server_cfg::ServerConfig,
    instance: &str,
) -> crate::server_cfg::ServerConfig {
    with_record_address_in(cfg, &crate::paths::engine_config_dir(), instance)
}

/// [`with_record_address`] over the record of the config folder `dir`.
pub fn with_record_address_in(
    cfg: crate::server_cfg::ServerConfig,
    dir: &std::path::Path,
    instance: &str,
) -> crate::server_cfg::ServerConfig {
    let (host, port) = crate::paths::instance_address_in(dir, instance);
    let mut cfg = cfg;
    if host.is_some() {
        cfg.hostname = host;
    }
    if port.is_some() {
        cfg.port = port;
    }
    cfg
}

/// The variables an administrator sets to keep the node's token out of
/// llama-server: their own `HF_TOKEN`, a mirror's `MODEL_ENDPOINT` or
/// `HF_ENDPOINT`.
pub const HF_GUARD_VARS: [&str; 3] = ["HF_TOKEN", "MODEL_ENDPOINT", "HF_ENDPOINT"];

/// The token `run-instance` sets as `HF_TOKEN` for llama-server, read from the
/// `hf-token` file in `dir`; `None` when none is set. None when one of
/// [`HF_GUARD_VARS`] is inherited: the node's token never goes to a mirror, and
/// an administrator's own token wins.
pub fn instance_hf_token(
    dir: &std::path::Path,
    now: i64,
    inherited: &dyn Fn(&str) -> bool,
) -> Option<String> {
    if HF_GUARD_VARS.iter().any(|name| inherited(name)) {
        return None;
    }
    let text = std::fs::read_to_string(dir.join("hf-token")).ok()?;
    let (token, expires_at) = crate::hf_account::parse_access_file(&text)?;
    (expires_at > now).then_some(token.0)
}

/// The working directory of an instance the manager launches: on Windows
/// (`windows`) the engine's `state` directory (`paths::instance_state_dir`,
/// which llama.cpp's MSI creates writable by the instances' accounts), not
/// `paths::data_root()` of the instance's virtual account, a system profile;
/// elsewhere `data_root`, unchanged.
pub fn instance_current_dir(
    windows: bool,
    data_root: &std::path::Path,
    state: &std::path::Path,
) -> std::path::PathBuf {
    if windows { state } else { data_root }.to_path_buf()
}

/// E2E phase for `instance_command`, for this crate's e2e test to call: it sets
/// the process-wide `PRIVATE_AI_DATA_ROOT` redirect (`src/tests/mod.rs`).
/// The expected launch is always computed by the existing path
/// (`server_cfg::load()` of `paths::server_ini()` fed to `server_args`), never
/// hard-coded.
#[cfg(test)]
pub(crate) fn instance_launch_e2e() {
    use std::collections::BTreeMap;
    use std::ffi::OsString;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    // The instance files are the engine's (`engine_config_dir`), not the
    // framework's `system_config_dir`, which holds only its own (bff.ini).
    let sys = crate::paths::engine_config_dir();
    let framework = crate::paths::system_config_dir();
    let exe = dir
        .path()
        .join("bin")
        .join(crate::paths::binary_name("llama-server"));
    let envs_of = |cmd: &std::process::Command| -> BTreeMap<OsString, Option<OsString>> {
        cmd.get_envs()
            .map(|(k, v)| (k.to_owned(), v.map(|v| v.to_owned())))
            .collect()
    };
    let port_of = |cmd: &std::process::Command| -> Option<String> {
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let i = args.iter().position(|a| a == "--port")?;
        args.get(i + 1).cloned()
    };

    // ── Refusals ─────────────────────────────────────────────────────────
    // A crafted or malformed id is refused before any path is built.
    for bad in ["", "../x", "..", "a/b", "Default", "a_b", "-a", "x.ini"] {
        assert_eq!(
            instance_command(bad, &exe).err(),
            Some(LaunchError::InvalidId),
            "id {bad:?}"
        );
    }
    // A valid id with no file anywhere: no system directory at all, so no
    // `instances.ini` to name the instance's server profile. A launch that
    // cannot name its profile is refused, and the refusal names the record.
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoConfig(sys.join("instances.ini"))),
        "no instances.ini at all: the refusal names the record"
    );
    assert!(
        !sys.exists(),
        "a refused launch must not create the directory"
    );
    // The directory exists and holds another instance, not this one.
    std::fs::create_dir_all(&sys).expect("system config dir");
    // The record exists and has a section for `lan-2`, none for `default`: no
    // section names no profile, so the refusal is the record, not a
    // `server@default.ini` built from the id.
    std::fs::write(
        sys.join("instances.ini"),
        "[lan-2]\nServerProfile = lan-2\n",
    )
    .expect("instances.ini");
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoConfig(sys.join("instances.ini"))),
        "the record has no section for the instance"
    );
    // A section of this instance that names no profile: no `ServerProfile` key,
    // a key beside other keys, a key with an empty value, a key with a value of
    // spaces only. The launch reads `server@<ServerProfile>.ini` and has no
    // profile to read, so every one of them is the record.
    for record in [
        "[default]\n",
        "[default]\nPort = 8080\n",
        "[default]\nServerProfile = \n",
        "[default]\nServerProfile =   \n",
    ] {
        std::fs::write(sys.join("instances.ini"), record).expect("instances.ini");
        assert_eq!(
            instance_command("default", &exe).err(),
            Some(LaunchError::NoConfig(sys.join("instances.ini"))),
            "section {record:?} names no profile"
        );
    }
    // An instance is the section of `instances.ini`; its `ServerProfile` is the
    // file the launch reads.
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n\n[lan-2]\nServerProfile = lan-2\n",
    )
    .expect("instances.ini");
    std::fs::write(sys.join("server@lan-2.ini"), "[Server]\nPort = 8090\n").expect("lan-2");
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoConfig(sys.join("server@default.ini"))),
        "another instance's file is not this one's"
    );
    // The per-user server.ini does not stand in for a missing instance file.
    let user_ini = crate::paths::server_ini();
    std::fs::create_dir_all(user_ini.parent().expect("config dir")).expect("user config dir");
    std::fs::write(&user_ini, "[Server]\nPort = 9999\n").expect("server.ini");
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoConfig(sys.join("server@default.ini"))),
        "server.ini is not server@default.ini"
    );
    // Nor does one left in the framework's directory: nothing reads it there,
    // and the framework's `instances.ini` is not the file the launch reads.
    std::fs::create_dir_all(&framework).expect("framework config dir");
    std::fs::write(
        framework.join("server@default.ini"),
        "[Server]\nPort = 8082\n",
    )
    .expect("stray server@default.ini");
    std::fs::write(
        framework.join("models.ini"),
        "[stray]\nmodel = /m/stray.gguf\n",
    )
    .expect("stray models.ini");
    std::fs::write(
        framework.join("instances.ini"),
        "[default]\nServerProfile = stray\n",
    )
    .expect("stray instances.ini");
    std::fs::write(
        framework.join("server@stray.ini"),
        "[Server]\nPort = 8084\n",
    )
    .expect("stray server@stray.ini");
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoConfig(sys.join("server@default.ini"))),
        "the framework's directory holds no instance file and no record"
    );

    // ── Refused for want of model profiles, as start() refuses (`has_model_profiles`) ──
    // The instance file exists from here on; the instance reads the render
    // of its id (models@default.ini), never the pool.
    std::fs::write(sys.join("server@default.ini"), "[Server]\nPort = 8081\n")
        .expect("server@default.ini");
    // The per-user models.ini has a section: it must not count.
    let user_model_profiles = crate::paths::models_ini();
    std::fs::write(&user_model_profiles, "[user-model]\nmodel = /m/user.gguf\n")
        .expect("user presets");
    let sys_model_profiles = sys.join("models.ini");
    let render = sys.join("models@default.ini");
    std::fs::write(
        &sys_model_profiles,
        "[Qwen3.8-27B]\nmodel = /m/Qwen3.8-27B-Q8_0.gguf\n",
    )
    .expect("pool");
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoModelProfiles),
        "the pool has presets, the render of the instance does not exist (the framework's directory does not count)"
    );
    std::fs::write(&render, "[*]\ntemp = 0.7\n").expect("render");
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoModelProfiles),
        "a render with only the global section"
    );
    // Every model profile switched off: the sections are in the file llama-server
    // does not read.
    std::fs::write(
        sys.join("models.ini.disabled"),
        "[Qwen3.8-27B]\nmodel = /m/Qwen3.8-27B-Q8_0.gguf\n",
    )
    .expect("models.ini.disabled");
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoModelProfiles),
        "only switched-off presets"
    );
    std::fs::write(
        &render,
        "[*]\ntemp = 0.7\n\n[Qwen3.8-27B]\nmodel = /m/Qwen3.8-27B-Q8_0.gguf\nctx-size = 172032\n",
    )
    .expect("render with a preset");

    // ── Same launch as start() for the same config ───────────────────────
    // Real keys; `Threads = lots` is nonsense, which load() reads as unset:
    // the launcher must read it the same way.
    let models = dir.path().join("models");
    let content = format!(
        "[Server]\nPort = 8081\nHostname = 127.0.0.1\nModelsDir = {}\nModelsMax = 2\n\
         LogVerbosity = 3\nThreads = lots\nWebui = false\nAttnRotDisable = true\n\
         RocblasUseHipblaslt = false\n",
        models.display()
    );
    std::fs::write(sys.join("server@default.ini"), &content).expect("server@default.ini");
    std::fs::write(&user_ini, &content).expect("server.ini");
    let cfg = crate::server_cfg::load();
    // The instance reads the render of its id, not the pool.
    let expected_args = server_args(&cfg, &sys.join("models@default.ini"));
    let expected_env = env_vars(&cfg);
    assert!(
        expected_args.windows(2).any(|w| w == ["--port", "8081"]),
        "fixture sanity: {expected_args:?}"
    );
    assert!(
        !expected_env.is_empty(),
        "fixture sanity: env-only settings set"
    );

    let cmd = instance_command("default", &exe).expect("launch of server@default.ini");
    assert_eq!(cmd.get_program(), exe.as_os_str(), "program");
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args, expected_args,
        "args are server_args() of the instance file"
    );
    assert_eq!(
        cmd.get_current_dir(),
        Some(
            instance_current_dir(
                cfg!(windows),
                &crate::paths::data_root(),
                &crate::paths::instance_state_dir(),
            )
            .as_path()
        ),
        "cwd as start() sets it"
    );
    let envs = envs_of(&cmd);
    assert_eq!(
        envs.get(&OsString::from("LLAMA_CACHE")),
        Some(&Some(crate::paths::instance_cache_dir().into_os_string())),
        "an instance's LLAMA_CACHE is the instance cache folder, not the file's ModelsDir"
    );
    for (k, v) in &expected_env {
        assert_eq!(
            envs.get(&OsString::from(k)),
            Some(&Some(OsString::from(v))),
            "env-only setting {k}"
        );
    }
    // The ROCm PATH prepend of start() (`proc::prepend_rocm_path`).
    match crate::paths::rocm_bin_dir() {
        None => assert!(
            !envs.contains_key(&OsString::from("PATH")),
            "no ROCm runtime found: PATH left inherited"
        ),
        Some(bin) => {
            let path = envs
                .get(&OsString::from("PATH"))
                .cloned()
                .flatten()
                .expect("PATH set with a ROCm runtime");
            assert_eq!(
                std::env::split_paths(&path).next(),
                Some(bin),
                "ROCm bin dir first on PATH"
            );
        }
    }
    // systemd captures the output: the launcher writes no log of its own.
    assert!(
        !crate::paths::server_log().exists(),
        "the launcher must not create llama-server.log"
    );

    // ── GT1: the GTT pair reaches the launch, `false` takes it away ───────
    // Paged host memory as driver GTT: every instance exports both variables
    // as `0`, so compaction and reclaim stop evicting its GPU queues, and the
    // profile that sets `RocmHostMemoryGtt = false` exports neither (the
    // runtime's defaults return). Pinned on the two paths that build a launch:
    // `instance_command` (the manager's `run-instance`) and `launch_command`
    // (what `start()` spawns), the one `instance_command` itself calls.
    let gtt_of = |cmd: &std::process::Command| -> BTreeMap<String, String> {
        envs_of(cmd)
            .into_iter()
            .filter(|(k, _)| k.to_string_lossy().starts_with("HSA_"))
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map_or(String::new(), |v| v.to_string_lossy().into_owned()),
                )
            })
            .collect()
    };
    let both = || {
        BTreeMap::from([
            ("HSA_USERPTR_FOR_PAGED_MEM".to_string(), "0".to_string()),
            ("HSA_SVM_FOR_PAGED_MEM".to_string(), "0".to_string()),
        ])
    };
    // The fixture of the block above names no `RocmHostMemoryGtt`: the unset
    // state is the first case, and it is the state of every instance today.
    for (key, want) in [("", both()), ("true", both()), ("false", BTreeMap::new())] {
        let gtt = if key.is_empty() {
            String::new()
        } else {
            format!("RocmHostMemoryGtt = {key}\n")
        };
        let text = format!(
            "[Server]\nPort = 8081\nModelsDir = {}\nAttnRotDisable = true\n{gtt}",
            models.display()
        );
        std::fs::write(sys.join("server@default.ini"), &text).expect("server@default.ini with GTT");
        std::fs::write(&user_ini, &text).expect("server.ini with GTT");
        let cmd = instance_command("default", &exe).expect("launch of server@default.ini");
        assert_eq!(
            gtt_of(&cmd),
            want,
            "instance_command with RocmHostMemoryGtt {key:?}"
        );
        // The same env on `launch_command`, the path `start()` takes.
        let cmd = launch_command(&exe, &crate::server_cfg::load(), &render);
        assert_eq!(
            gtt_of(&cmd),
            want,
            "launch_command with RocmHostMemoryGtt {key:?}"
        );
    }

    // ── 36a: MoeCacheDirectIo reaches the instance launch ────────────────
    // The instance's own server profile sets the switch; `instance_command`
    // exports it as LLAMA_MOE_CACHE_DIRECT_IO (`1` true, `0` false, nothing
    // unset), the same path the GTT pair above takes.
    for (key, want) in [("true", Some("1")), ("false", Some("0")), ("", None)] {
        let line = if key.is_empty() {
            String::new()
        } else {
            format!("MoeCacheDirectIo = {key}\n")
        };
        let text = format!(
            "[Server]\nPort = 8081\nModelsDir = {}\nAttnRotDisable = true\n{line}",
            models.display()
        );
        std::fs::write(sys.join("server@default.ini"), &text).expect("server@default.ini with MoE");
        std::fs::write(&user_ini, &text).expect("server.ini with MoE");
        let cmd = instance_command("default", &exe).expect("launch of server@default.ini");
        let got = envs_of(&cmd)
            .get(&OsString::from("LLAMA_MOE_CACHE_DIRECT_IO"))
            .cloned()
            .flatten();
        assert_eq!(
            got,
            want.map(OsString::from),
            "instance_command with MoeCacheDirectIo {key:?}"
        );
    }

    // ── The instance file is what is read, not server.ini ────────────────
    let other_models = dir.path().join("other-models");
    std::fs::write(
        &user_ini,
        format!(
            "[Server]\nPort = 9999\nModelsDir = {}\n",
            other_models.display()
        ),
    )
    .expect("server.ini");
    std::fs::write(
        sys.join("server@default.ini"),
        format!("[Server]\nPort = 8082\nModelsDir = {}\n", models.display()),
    )
    .expect("server@default.ini");
    let cmd = instance_command("default", &exe).expect("launch of server@default.ini");
    assert_eq!(
        port_of(&cmd).as_deref(),
        Some("8082"),
        "port of server@default.ini"
    );
    assert_eq!(
        envs_of(&cmd).get(&OsString::from("LLAMA_CACHE")),
        Some(&Some(crate::paths::instance_cache_dir().into_os_string())),
        "the instance cache folder, whatever ModelsDir server@default.ini names"
    );
    // And each id reads its own file, and its own render.
    std::fs::write(
        sys.join("models@lan-2.ini"),
        "[*]\ntemp = 0.7\n\n[lan-model]\nmodel = /m/lan.gguf\n",
    )
    .expect("models@lan-2.ini");
    let cmd = instance_command("lan-2", &exe).expect("launch of server@lan-2.ini");
    assert_eq!(
        port_of(&cmd).as_deref(),
        Some("8090"),
        "port of server@lan-2.ini"
    );
    let lan_model_profile = sys.join("models@lan-2.ini").to_string_lossy().into_owned();
    let lan_args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        lan_args
            .windows(2)
            .any(|w| w == ["--models-preset", lan_model_profile.as_str()]),
        "lan-2 reads its own render: {lan_args:?}"
    );

    // ── The section names the server profile the launch reads ─────────────
    // default's section names `big`: the settings come from `server@big.ini`,
    // while the model profiles stay the render of the instance id.
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = big\n\n[lan-2]\nServerProfile = lan-2\n",
    )
    .expect("instances.ini");
    std::fs::write(
        sys.join("server@big.ini"),
        format!(
            "[Server]\nPort = 8100\nHostname = 127.0.0.1\nModelsDir = {}\n",
            dir.path().join("big-models").display()
        ),
    )
    .expect("server@big.ini");
    std::fs::write(
        sys.join("models@big.ini"),
        "[*]\ntemp = 0.7\n\n[big-model]\nmodel = /m/big.gguf\n",
    )
    .expect("models@big.ini");
    let cmd =
        instance_command("default", &exe).expect("launch through the profile the section names");
    assert_eq!(
        port_of(&cmd).as_deref(),
        Some("8100"),
        "the port of the profile the section names, not the one named after the id"
    );
    let big_args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let own_render = sys
        .join("models@default.ini")
        .to_string_lossy()
        .into_owned();
    let profile_render = sys.join("models@big.ini").to_string_lossy().into_owned();
    assert!(
        big_args
            .windows(2)
            .any(|w| w == ["--models-preset", own_render.as_str()]),
        "the render of the instance id, whatever the profile: {big_args:?}"
    );
    assert!(
        !big_args
            .windows(2)
            .any(|w| w == ["--models-preset", profile_render.as_str()]),
        "never a render named after the profile: {big_args:?}"
    );
    // A section naming a profile whose file is missing: the refusal names that
    // profile's file, and `server@default.ini` (which is there) stands in for
    // nothing.
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = huge\n",
    )
    .expect("instances.ini");
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoConfig(sys.join("server@huge.ini"))),
        "NoConfig names the profile the section names"
    );
    // The same record with a blank profile, while the file named after the id
    // IS there: the id never stands in for a profile the section does not name,
    // so the refusal is the record, not that file.
    std::fs::write(sys.join("instances.ini"), "[default]\nServerProfile = \n")
        .expect("instances.ini");
    assert!(
        sys.join("server@default.ini").is_file(),
        "fixture sanity: the file named after the id is there"
    );
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoConfig(sys.join("instances.ini"))),
        "a blank ServerProfile names no profile"
    );
    // A profile name that builds no path (not a valid instance id: a parent
    // directory, an uppercase letter, a slash) names no file either, so the
    // refusal is the record as well, never a path built out of the name and
    // never the file named after the id (which is there).
    for profile in ["../x", "Big", "a/b"] {
        std::fs::write(
            sys.join("instances.ini"),
            format!("[default]\nServerProfile = {profile}\n"),
        )
        .expect("instances.ini");
        assert_eq!(
            instance_command("default", &exe).err(),
            Some(LaunchError::NoConfig(sys.join("instances.ini"))),
            "ServerProfile = {profile:?} names no profile file"
        );
    }
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n\n[lan-2]\nServerProfile = lan-2\n",
    )
    .expect("instances.ini");

    // The section header names the instance id exactly: a record whose only
    // section is `[Default]` has no section for `default`, so the launch has
    // no profile, and the refusal is the record even with a valid
    // ServerProfile and that profile's file on disk. An instance is the
    // section the caller named, not a header that differs in case.
    std::fs::write(
        sys.join("instances.ini"),
        "[Default]\nServerProfile = default\n",
    )
    .expect("instances.ini");
    assert!(
        sys.join("server@default.ini").is_file()
            && has_model_profiles_in(&sys.join("models@default.ini")),
        "fixture sanity: the named profile's file and the instance's render are both there"
    );
    assert_eq!(
        instance_command("default", &exe).err(),
        Some(LaunchError::NoConfig(sys.join("instances.ini"))),
        "a section header of `[Default]` is not a section for `default`"
    );
    // The exact-name record back, for the blocks below.
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n\n[lan-2]\nServerProfile = lan-2\n",
    )
    .expect("instances.ini");
    // The ModelsDir an unset or blank key leaves is not what the instance
    // exports as LLAMA_CACHE under the manager (CM1): the loop below pins that
    // for both spellings of the unset key.
    for content in [
        "[Server]\nPort = 8083\n",
        "[Server]\nPort = 8083\nModelsDir =   \n",
    ] {
        std::fs::write(sys.join("server@default.ini"), content).expect("server@default.ini");
        let cmd = instance_command("default", &exe).expect("launch with ModelsDir unset");
        assert_eq!(
            envs_of(&cmd).get(&OsString::from("LLAMA_CACHE")),
            Some(&Some(crate::paths::instance_cache_dir().into_os_string())),
            "LLAMA_CACHE for {content:?}"
        );
    }

    // ── The slot-state directory, as start() creates it ──────────────────
    // Off (the fixtures above): no directory, default or configured.
    let default_state = crate::slot_state::default_state_dir();
    assert!(
        default_state.starts_with(dir.path()),
        "fixture sanity: the default state dir is under the redirect"
    );
    assert!(
        !default_state.exists(),
        "SaveStateOnShutdown unset: no state directory"
    );
    let state = dir.path().join("states").join("default");
    std::fs::write(
        sys.join("server@default.ini"),
        format!(
            "[Server]\nSaveStateOnShutdown = false\nStateDir = {}\n",
            state.display()
        ),
    )
    .expect("server@default.ini");
    instance_command("default", &exe).expect("launch with snapshots off");
    assert!(
        !state.exists(),
        "SaveStateOnShutdown off: StateDir not created"
    );
    // On with StateDir: created before the launch is returned, with its parents.
    std::fs::write(
        sys.join("server@default.ini"),
        format!(
            "[Server]\nSaveStateOnShutdown = true\nStateDir = {}\n",
            state.display()
        ),
    )
    .expect("server@default.ini");
    let cmd = instance_command("default", &exe).expect("launch with snapshots on");
    assert!(state.is_dir(), "SaveStateOnShutdown on: StateDir created");
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--slot-save-path" && w[1] == state.to_string_lossy()),
        "the created directory is the one passed: {args:?}"
    );
    // On with no StateDir: the instance gets a snapshot folder of its own,
    // named by its id. Under the manager (Linux and Windows) it sits under
    // the engine's `paths::instance_state_dir()`, the folder the
    // configurator's Server tab names in its hint, not the launching
    // account's data root.
    let state_root = if cfg!(any(windows, target_os = "linux")) {
        crate::paths::instance_state_dir()
    } else {
        default_state.clone()
    };
    let instance_state = state_root.join("default");
    assert!(
        instance_state.starts_with(dir.path()) && !instance_state.exists(),
        "fixture sanity: {}",
        instance_state.display()
    );
    std::fs::write(
        sys.join("server@default.ini"),
        "[Server]\nSaveStateOnShutdown = true\n",
    )
    .expect("server@default.ini");
    let cmd = instance_command("default", &exe).expect("launch with default state dir");
    assert!(
        instance_state.is_dir(),
        "default state directory created: {}",
        instance_state.display()
    );
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--slot-save-path" && w[1] == instance_state.to_string_lossy()),
        "the instance's default state directory is the one passed: {args:?}"
    );
    // A second instance with no StateDir: its own folder, the same root, and
    // the first instance's folder untouched: two instances never share the
    // snapshots.
    // An instance IS the section of `instances.ini` (pinned above), so the
    // record gains the `[gpu-1]` section, naming the profile whose file the
    // block writes. Its render is keyed by the id too (`models@<id>.ini`), so
    // the fixture writes that as well, with a model profile section.
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n\n[lan-2]\nServerProfile = lan-2\n\n[gpu-1]\nServerProfile = gpu-1\n",
    )
    .expect("instances.ini");
    std::fs::write(
        sys.join("models@gpu-1.ini"),
        "[*]\ntemp = 0.7\n\n[gpu-model]\nmodel = /m/gpu.gguf\n",
    )
    .expect("models@gpu-1.ini");
    std::fs::write(
        sys.join("server@gpu-1.ini"),
        "[Server]\nSaveStateOnShutdown = true\n",
    )
    .expect("server@gpu-1.ini");
    let other = state_root.join("gpu-1");
    let cmd = instance_command("gpu-1", &exe).expect("launch of a second instance");
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--slot-save-path" && w[1] == other.to_string_lossy()),
        "the second instance has its own folder: {args:?}"
    );
    assert!(
        other.is_dir(),
        "the second folder is created: {}",
        other.display()
    );
    assert_eq!(
        std::fs::read_dir(&instance_state)
            .expect("first folder readable")
            .count(),
        0,
        "the first instance's folder carries nothing of the second"
    );
    // A directory that cannot be created (a file is in the way) refuses the
    // launch, as start() returns the error, rather than a server that dies
    // parsing --slot-save-path.
    let blocker = dir.path().join("not-a-dir");
    std::fs::write(&blocker, "x").expect("blocker file");
    let blocked = blocker.join("state");
    std::fs::write(
        sys.join("server@default.ini"),
        format!(
            "[Server]\nSaveStateOnShutdown = true\nStateDir = {}\n",
            blocked.display()
        ),
    )
    .expect("server@default.ini");
    // The error keeps the reason, as the io::ErrorKind std gives for this very
    // operation (NotADirectory on Linux, checked with a real run).
    let kind = std::fs::create_dir_all(&blocked)
        .expect_err("fixture: a directory under a regular file")
        .kind();
    #[cfg(unix)]
    assert_eq!(kind, std::io::ErrorKind::NotADirectory, "fixture sanity");
    let err = instance_command("default", &exe).err();
    assert!(
        matches!(&err, Some(LaunchError::StateDir(p, ..)) if *p == blocked),
        "state directory that cannot be created: {err:?}"
    );
    assert_eq!(
        err,
        Some(LaunchError::StateDir(blocked, kind)),
        "the refusal carries the io error kind"
    );
}

/// E2E phase for `instance_command`'s `HF_TOKEN` (M5g): the token of the
/// `hf-token` file in the framework's directory goes into the environment of
/// the launch, never into its argv, and an inherited `HF_ENDPOINT` keeps it out.
#[cfg(test)]
pub(crate) fn instance_hf_token_e2e() {
    use std::ffi::OsString;

    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    let framework = crate::paths::system_config_dir();
    let exe = dir
        .path()
        .join("bin")
        .join(crate::paths::binary_name("llama-server"));
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::create_dir_all(&framework).expect("framework config dir");
    std::fs::write(
        sys.join("instances.ini"),
        "[default]\nServerProfile = default\n",
    )
    .expect("instances.ini");
    std::fs::write(sys.join("server@default.ini"), "[Server]\nPort = 8081\n")
        .expect("server@default.ini");
    std::fs::write(
        sys.join("models@default.ini"),
        "[Qwen3.8-27B]\nmodel = /m/Qwen3.8-27B-Q8_0.gguf\n",
    )
    .expect("render");

    // The variables of the test process itself are set aside first.
    for name in ["HF_TOKEN", "MODEL_ENDPOINT", "HF_ENDPOINT"] {
        std::env::remove_var(name);
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs() as i64;
    let token = "hf_oauth_TESTTOKEN.e2e-1";
    std::fs::write(
        framework.join("hf-token"),
        format!("[Hf]\nAccessToken = {token}\nExpiresAt = {}\n", now + 3600),
    )
    .expect("hf-token");

    let cmd = instance_command("default", &exe).expect("launch of server@default.ini");
    let hf = cmd
        .get_envs()
        .find(|(k, _)| k.to_str() == Some("HF_TOKEN"))
        .and_then(|(_, v)| v.map(|v| v.to_owned()));
    assert!(
        hf == Some(OsString::from(token)),
        "run-instance sets HF_TOKEN from the valid hf-token file"
    );
    assert!(
        !cmd.get_args()
            .any(|a| a.to_string_lossy().contains("hf_oauth_")),
        "the token never rides the argv"
    );

    // An administrator's own HF_ENDPOINT (a mirror) keeps the token out.
    std::env::set_var("HF_ENDPOINT", "https://mirror.invalid");
    let cmd = instance_command("default", &exe).expect("launch with HF_ENDPOINT");
    assert!(
        !cmd.get_envs().any(|(k, _)| k.to_str() == Some("HF_TOKEN")),
        "an inherited HF_ENDPOINT: no HF_TOKEN is set"
    );
    std::env::remove_var("HF_ENDPOINT");
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
