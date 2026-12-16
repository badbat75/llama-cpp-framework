//! server.ini schema and IO for the Private AI Framework.
//!
//! `save()` rewrites the whole FILE from a `ServerConfig` (server.ini is fully generated; unlike models.ini,
//! hand-added content outside the template does not survive a save). Unset
//! optional fields are emitted as commented `; Key = example  ; help` hint
//! lines (never omitted) so the file self-documents every available knob.
//!
//! ADD A SERVER FIELD, the mirror of the model profile recipe (top of model_profiles.rs): a
//! smaller schema, but a LARGER per-field fan-out; it also reaches the CLI (the
//! server has a per-field `set`) and the launch path (steps 7-8 below). Trace an
//! existing field like `threads` (PascalCase INI key ↔ snake_case Rust field):
//!   1. `ServerConfig` struct field (+ doc)   : below
//!   2. `from_keys` (backs `load`)            : INI read; `keys.get("Key")` → field
//!   3. `render` (backs `save`)               : INI write; an `int_line_or_hint` /
//!      `str_line_or_hint` line + a `{…_line}` slot in the `[Server]` body
//!   4. the route and the page                : the key rides the bff's server
//!      profile route (crates/bff/src/server_profiles.rs) to the profile page in
//!      `fe\src`, so a key the route and the page both skip is invisible to an
//!      administrator. An INTEGER key also joins `checks::SERVER_INT_KEYS` with
//!      its range, so a save refuses a mistyped value instead of writing it as
//!      unset. Nothing fails if you skip this one
//!   5. THREE spots in src/cli.rs             : the `ServerSet` flag field, a
//!      `row(...)` in `show_lines`, and `ServerSet::apply` copying the flag into `cfg`
//!   6. `launch::server_args`                 : map the field to its llama-server
//!      flag (or wave it through with a comment if it's launch-env only, like
//!      ModelsDir → LLAMA_CACHE in `start()`)
//!   7. PATH-VALUED field only: add it to `validate_for_save` below (and extend
//!      `save_validation_rejects_comment_markers_in_models_dir`), because the
//!      INI format can't escape `;`/`#`, so an unvalidated path saves fine and
//!      reloads TRUNCATED. Like the page field, nothing fails if you skip this.
//!
//! Guards: the save→load round-trip test in this file (steps 2–3: a key-name typo
//! or wrong `keep` rule fails it), cli.rs's `server_set_apply_copies_every_field` + `show_lines_prints_every_field`
//! (step 5: the first is airtight, whole-struct equality against an exhaustive
//! literal; the second's destructure only forces the BIND, so extend its manual
//! `needles` array too, or the Show row goes unguarded), and runstate's
//! `server_args_covers_every_config_field` (step 6: its exhaustive destructure
//! breaks compilation until the launch path consumes the field). Give the new
//! field a NON-DEFAULT value when extending the rich fixtures: `None` satisfies
//! the compiler but makes every round-trip vacuous for that field.

use std::io;

use crate::checks;
use crate::ini;
use crate::paths;

// ── Schema: ServerConfig ─────────────────────────────────────────────────
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServerConfig {
    pub port: Option<i32>,
    pub hostname: Option<String>,
    pub threads: Option<i32>,
    pub threads_batch: Option<i32>,
    pub models_max: Option<i32>,
    /// MiB of memory the router keeps free on every device
    /// (`--models-memory-margin`, llama.cpp v0.8.0): before loading a model it
    /// unloads the least recently used ones until the new one fits. `None` omits
    /// the flag, i.e. llama.cpp's default 0, which disables the accounting and
    /// leaves `models_max` as the only cap.
    pub models_memory_margin: Option<i32>,
    /// The GPUs of this server profile, as `[Server] Devices`: the probe's
    /// ids in order comma-separated (`ROCm0,ROCm1`), or `none` for CPU only.
    /// `None` is every GPU, the state today. R2 (ARCHITECTURE.md "Resources
    /// belong to the server profile").
    pub devices: Option<String>,
    pub models_dir: Option<String>,
    /// Which GEMM backend rocBLAS uses under the HIP build (env var
    /// `ROCBLAS_USE_HIPBLASLT`): `Some(false)` exports `0` (force Tensile),
    /// `Some(true)` exports `1` (force hipBLASLt), `None` leaves the variable
    /// unset so rocBLAS routes as it sees fit. A TRI-state, not a bool, for the
    /// same reason `--flash-attn` is one: "don't set it" is a third instruction,
    /// and it is the one the framework defaults to.
    ///
    /// It has no llama-server flag at all: it is read by
    /// rocBLAS itself, so it can only ride the environment (`runstate::env_vars`,
    /// exported by `start()` and shown in the Command Line card; the router's
    /// per-model children inherit it). Nothing else reads it, so it is inert on a
    /// CUDA or Vulkan build.
    ///
    /// The state that pays is OFF. On gfx1201 (Radeon AI PRO R9700) under
    /// ROCm/TheRock 7.14, rocBLAS's default routing sends 16-bit GEMMs through
    /// hipBLASLt, and the SECOND 16-bit GEMM in a process fails at kernel
    /// launch; f32 is immune, and the identical call sequence passes on Tensile
    /// (standalone repro: default and `=1` fail, `=0` passes for
    /// batched/strided/plain × bf16/f16). llama-server aborts on the first
    /// prefill batch of any BF16/F16 model. Forcing Tensile is the cure: its
    /// prefill is far ahead of the older
    /// `GGML_CUDA_CUBLAS_COMPUTE_TYPE=f32` workaround. Upstream: llama.cpp
    /// #25836, ROCm #6461, TheRock #7271.
    ///
    /// What fails is a MIX, not a ROCm version, and that is where the other cure
    /// comes from. Windows resolves a static import from the exe's own directory
    /// and then System32, both BEFORE PATH, and the AMD driver keeps its own
    /// `amdhip64_7.dll` in System32; so llama-server runs the dist's
    /// `rocblas.dll` + `libhipblaslt.dll` against the DRIVER's HIP runtime,
    /// never the dist's own. Copy the dist's runtime next to the exe and the
    /// same GEMMs pass on 7.14.0, 10.0.0 and nightly 10.1.0a20260901 alike, with
    /// `=1` forced as well, so hipBLASLt itself is healthy (measured 2026-09-01
    /// as a same-directory A/B with that file as the only variable, and
    /// end-to-end on `test-backend-ops test -o MUL_MAT -b ROCm0 -p type_a=bf16`).
    /// Hence `xtask package` bundles the dist's whole runtime into `bin\`,
    /// `amdhip64_*.dll` included, so an installed tree needs no knob here at
    /// all (a build from source still runs against `HIP_PATH\bin` over PATH,
    /// i.e. the driver's runtime). The bundle also carries the dist's
    /// `amd_comgr*.dll`: the runtime asks for it by bare name and System32
    /// keeps the DRIVER's own (a different build that precedes PATH), a mix
    /// that stood until an iGPU appeared and then killed `hipGetDeviceCount`
    /// outright, dropping the whole HIP backend (2026-09-03).
    ///
    /// Left unset by default all the same: the bug is per-arch, whether Tensile
    /// costs speed is unmeasured (the R9700 guide), and the runtime finding rests on one
    /// driver (32.0.22042.14002) on one box.
    pub rocblas_use_hipblaslt: Option<bool>,
    /// Paged host memory as the driver's GTT, exported as the pair
    /// `HSA_USERPTR_FOR_PAGED_MEM=0` and `HSA_SVM_FOR_PAGED_MEM=0`: with both at
    /// `0` the ROCm runtime maps that memory through the driver's GTT
    /// (libhsakmt `fmm.c` `fmm_allocate_host_gpu`), so compaction and reclaim no
    /// longer evict the process's GPU queues. Unset or `true` exports both,
    /// `false` exports neither and the runtime's own defaults return. Why a way
    /// to turn it off exists: that memory stops being swappable and the GTT is
    /// a capped window over the RAM (the cap, the design and the measures:
    /// `ARCHITECTURE.md` "ROCm host memory as GTT"), so a large pinned host
    /// allocation can fail where it used to succeed. Read by libhsakmt, below
    /// llama.cpp, so it rides `launch::env_vars` like the knobs around it, and
    /// goes out for every backend (one rule, no backend detection: CUDA, Vulkan
    /// and Metal never read it).
    pub rocm_host_memory_gtt: Option<bool>,
    /// llama.cpp's direct I/O for the MoE expert cache, exported as
    /// `LLAMA_MOE_CACHE_DIRECT_IO`: `Some(true)` exports `1` (direct reads),
    /// `Some(false)` exports `0` (mmap; llama.cpp reads any non-zero integer as
    /// on, so the off state is the `0`, not the absence), None exports nothing
    /// and llama.cpp decides from the size of the experts against the memory.
    /// Read by llama.cpp itself, so it rides `launch::env_vars`, and it is per
    /// llama-server process: a router's child cannot carry its own value
    /// (`ARCHITECTURE.md` "llama.cpp's environment switches").
    pub moe_cache_direct_io: Option<bool>,
    /// Which AllReduce `--split-mode tensor` reduces through, exported as
    /// `GGML_CUDA_ALLREDUCE`: one of [`ALLREDUCE_MODES`]. None = never export
    /// the variable, which is the backend's own default: on Linux the
    /// collective library when one is linked (RCCL in ggml-hip; NCCL in
    /// ggml-cuda only on a build that found it), then ggml's internal
    /// AllReduce; elsewhere the internal one. Not a llama-server flag: ggml-cuda
    /// reads it with `getenv` when a tensor split is set up (`ggml-cuda.cu`
    /// `ggml_backend_cuda_comm_init`), hence `env_vars`, like the knob above.
    ///
    /// ONE name for both backends: ggml-hip is the same source, so it reads
    /// `GGML_CUDA_ALLREDUCE` too, and a value cannot be given to CUDA and
    /// another to ROCm. Server-wide for the same reason the env is: it reaches
    /// every router child. Inert outside the tensor mode.
    ///
    /// `none` is not only a slower choice, it is the one value under which a
    /// split MIXING the two backends loads at all. ggml-cuda and ggml-hip
    /// declare the same backend guid, so each takes the other's device for one
    /// of its own, brings its direct AllReduce up over the pair and aborts on
    /// the first reduction (`ROCm error: invalid argument` in
    /// `ggml_cuda_ar_allreduce`, measured 2026-10-13 on v0.6.0 with an R9700 +
    /// an RTX 4070 Super, under the default and under `internal` alike). With
    /// `none` the meta backend's generic reduction runs instead: on that pair
    /// prefill falls well behind the layer split and decode does not move
    /// (`docs/amd_ai_pro_r9700.md` section 4).
    ///
    /// An unknown value is NOT refused by the backend: it warns and behaves as
    /// `none`, so a typo would silently cost the fast path. Hence the closed
    /// list here and `normalize_allreduce` on read.
    pub cuda_allreduce: Option<String>,
    /// The bootstrap interface the collective library (RCCL on ROCm, NCCL on
    /// CUDA) connects the GPUs over, exported as `NCCL_SOCKET_IFNAME`: one
    /// interface name, at most the kernel's 15 characters (`IFNAMSIZ` 16 with
    /// the NUL), by [`checks::nccl_ifname`]'s rule. Exported beside the
    /// AllReduce choice that reaches the collective library (`nccl`, or unset:
    /// on Linux the default tries it first) and never under `internal` or
    /// `none`, where the library is not used. None = `lo`, the loopback, which
    /// always works, even at boot before the network card has an address; a
    /// card with no address yet makes the library fall back to the internal
    /// AllReduce without a warning.
    pub nccl_socket_ifname: Option<String>,
    /// Export `GGML_CUDA_DISABLE_GRAPHS=1`: the CUDA and the ROCm backend stop
    /// capturing the decode step into a CUDA / HIP graph and launch every kernel
    /// one by one. A DIAGNOSTIC switch, never a tuning one: it costs decode speed
    /// (graphs exist to amortize the launch overhead), and it is what to try
    /// first when decode crashes or misbehaves while prefill is fine, since the
    /// graph path is only taken for small batches. ggml tests the variable's
    /// PRESENCE (`getenv(...) != nullptr`, ggml-cuda/common.cuh), so even `=0`
    /// would disable graphs: hence a plain bool that exports `1` or nothing,
    /// never a tri-state. Inert on a Vulkan build.
    pub cuda_disable_graphs: bool,
    /// Export `LLAMA_ATTN_ROT_DISABLE=1`: llama.cpp stops applying the Hadamard
    /// rotation it puts on a QUANTIZED K/V cache (`llama-kv-cache.cpp`, logged
    /// as a warning at load). The rotation spreads outliers before quantizing,
    /// which is what keeps a q8_0 / q4_0 cache close to f16 quality; switching it
    /// off is for an A/B on quality or speed, or for a backend where the rotation
    /// misbehaves. Inert with an f16/bf16 cache and on heads not a multiple of
    /// 64; the DeepSeek-3.2/4, GLM-DSA and dots3note indexers rotate regardless.
    /// Read by llama.cpp itself with `atoi`, hence the `1`, and an env var
    /// because no flag reaches it.
    pub attn_rot_disable: bool,
    /// Export `ROCP_TOOL_ATTACH=1`: lets `rocprofv3 --attach <pid>` (ROCm's
    /// profiler, shipped in the TheRock dist) attach a kernel trace to the
    /// running llama-server. rocprofiler-sdk's process-attachment docs require
    /// it of the TARGET process (unless its `rocprofiler-register` was built
    /// with default attachment); without it the attach is refused. Read by the
    /// ROCm runtime, so inert on CUDA and Vulkan. Off (nothing exported) by
    /// default: it is a profiling switch, not a tuning one.
    pub rocprof_attach: bool,
    /// Serve the built-in web UI (the chat page at `/`): `Some(false)` launches
    /// with `--no-ui`, `Some(true)` and None pass nothing, since upstream's
    /// default is enabled (`common/arg.cpp`, `--ui` / `--no-ui`, env
    /// `LLAMA_ARG_UI`). A plain bool with a materialized default like
    /// `webui_mcp_proxy`, not a tri-state: "default" and "on" would launch the
    /// same line, so a third entry would name no third behavior.
    ///
    /// The ROUTER serves the page: `server_http_context::init` (server-http.cpp)
    /// registers `/` and the embedded assets only when `params.ui` holds, and
    /// main() runs it on the router's own params before any model loads, so the
    /// flag belongs on the router's line. It also reaches every child through
    /// `base_preset` (`LLAMA_ARG_UI` is not in `unset_reserved_args`), which is
    /// harmless: a child listens on a loopback port nobody browses. Off, `/`
    /// answers 404 and upstream serves a `sw.js` that unregisters the browser's
    /// cached UI; the API (`/v1/*`, `/models`, `/health`, `/slots`) is untouched,
    /// so the Integrations tab, the benchmark and the snapshots keep working.
    ///
    /// Off also drops `--webui-mcp-proxy` from the launch (the proxy exists only
    /// for the UI's MCP calls) without clearing `webui_mcp_proxy`, and the GUI
    /// greys out every Open chat UI entry while the RUNNING server has no UI.
    pub webui: Option<bool>,
    /// Enable the built-in web UI's MCP CORS proxy (--webui-mcp-proxy).
    /// None = off, llama.cpp's default: the proxy fetches any URL for whoever can
    /// reach the server. The bundled chat UI uses it for an MCP server the user
    /// marks "Use llama-server proxy". Experimental upstream.
    pub webui_mcp_proxy: Option<bool>,
    /// llama-server log verbosity threshold (-lv / --log-verbosity N): messages
    /// above this level are dropped. None = the framework default (4, per-request
    /// logging into the captured llama-server.log). Always passed to the launch.
    /// llama.cpp defines exactly six levels: 0 output, 1 error, 2 warning,
    /// 3 info, 4 trace, 5 debug (`common/arg.cpp`, `common/log.h`), which is why
    /// the GUI offers them as a dropdown rather than a free number.
    pub log_verbosity: Option<i32>,
    /// Dump each loaded model's KV cache to disk when the server stops, and hand
    /// the newest one back on the next start (`--slot-save-path` plus the
    /// `/slots/{id}?action=save|restore` calls the framework makes around the
    /// launch; the mechanism and its two upstream surprises are documented in
    /// `slot_state`). None = the framework default (off).
    ///
    /// What it buys is the one cost no amount of VRAM tuning touches: prefill is
    /// QUADRATIC in the prompt length, and the KV cache is process memory, so a
    /// restart re-reads the whole conversation from zero, where reloading the
    /// same state is only sequential IO (`crates/config/README.md`,
    /// "Conversation snapshots", has the measured cost).
    ///
    /// Off by default because it is not free: each snapshot is roughly one byte
    /// on disk per byte of KV cache, the stop path waits for the write, and the
    /// start path loads the model eagerly to push the state back in. A machine
    /// running short prompts pays all of that for nothing.
    pub save_state_on_shutdown: Option<bool>,
    /// Where those snapshots live (`--slot-save-path`). None/blank =
    /// `slot_state::default_state_dir()`, a `state\` sibling of `config\` and
    /// `logs\` under the user's runtime root.
    ///
    /// It is overridable rather than fixed for one reason: the default sits on
    /// the SYSTEM drive and these files are large. The size follows the tokens
    /// the slot actually HOLDS, not `ctx-size`: the KV cache is dumped for the
    /// conversation, not for the allocated context (size per token:
    /// `docs/qwen3.8_27b.md` section 1). Since v0.7.0 the file also carries the
    /// context checkpoints and the draft state (`slot_state` module header).
    /// A full context is the ceiling to plan disk against, never a fixed cost of enabling
    /// the feature.
    /// A user whose models already live on another disk will want the dumps
    /// there too, and a default that fills C:\ with no way out would be a poor
    /// one.
    ///
    /// The directory must EXIST before the launch, which is why
    /// `runstate::start` creates it: llama.cpp validates the path while parsing
    /// the flag (`fs_is_directory` or it throws "not a directory"), so a missing
    /// directory does not degrade to "no snapshots", it stops the server from
    /// starting at all.
    pub state_dir: Option<String>,
    /// Explicit override for the integration base URL (opencode.json + Claude Code
    /// snippet). When set, this value is used instead of auto-deriving from
    /// hostname + port. Useful for reverse-proxy setups where the client-facing
    /// URL differs from the server bind address. None = auto-derive from server.ini.
    pub opencode_base_url: Option<String>,
    /// API key for the integration provider. Written as `apiKey` in opencode.json
    /// and used by Claude Code env snippet. Useful when the server is exposed
    /// through a proxy or LLM gateway that requires authentication. None = unset.
    pub opencode_api_key: Option<String>,

    /// The tags of this server profile, for the web UI: what the profile is
    /// for (`edge`, `vision`, `v2`), shown next to the instance that uses it.
    /// Not a llama-server flag, never in the environment and never in a
    /// request: metadata, in the file beside the server keys. Written as one
    /// `Tags` line, the list joined with `,`, and only when there is a tag.
    /// The rule is [`checks::tags_rule`], applied to the file by
    /// [`checks::server_file`] and to this form by [`check`], so every write
    /// that runs the checks refuses a list the rule refuses.
    pub tags: Vec<String>,
}

// ── Defaults & accessors ─────────────────────────────────────────────────

/// Every value `-lm` accepts, in the dropdown's order (`common/arg.cpp`'s
/// `--load-mode` help; `enum llama_load_mode` in include/llama.h), read by the
/// per-model-profile `load-mode` key. A save accepts one of these: they are
/// `checks::MODEL_PROFILE_ENUM_KEYS`' `load-mode` row, and
/// [`normalize_load_mode`] hands back the canonical spelling.
pub const LOAD_MODES: [&str; 6] = ["auto", "none", "mmap", "mlock", "mmap+mlock", "dio"];

/// `v` as one of [`LOAD_MODES`], ignoring case and surrounding space; `None` when
/// it names no mode llama.cpp has. Handing back the CANONICAL `&'static str` is the
/// point: a hand-edited `load-mode = MMAP+MLOCK` then shows and re-saves as the
/// dropdown's own entry instead of falling back to "auto" and silently rewriting a
/// setting the user did choose.
pub fn normalize_load_mode(v: &str) -> Option<&'static str> {
    let v = v.trim();
    LOAD_MODES.into_iter().find(|m| m.eq_ignore_ascii_case(v))
}

/// The values `GGML_CUDA_ALLREDUCE` takes (`ggml_backend_cuda_comm_init`,
/// ggml-cuda.cu), passed verbatim; [`normalize_allreduce`] accepts one of
/// these.
pub const ALLREDUCE_MODES: [&str; 3] = ["nccl", "internal", "none"];

/// `v` as one of [`ALLREDUCE_MODES`], ignoring case and surrounding space; `None`
/// for anything else, "default" and a blank included: unset is the only other
/// state, and the backend would read an unknown word as `none`.
pub fn normalize_allreduce(v: &str) -> Option<&'static str> {
    let v = v.trim();
    ALLREDUCE_MODES
        .into_iter()
        .find(|m| m.eq_ignore_ascii_case(v))
}

/// llama-server's own `--port` default (`common_params::port`, common/common.h),
/// which is what it binds when `Port` is unset and the launch omits the flag.
/// It MUST track the bundled llama.cpp: every client URL the configurator
/// builds (health check, Open chat, the live benchmark, opencode.json, the
/// Claude Code snippet) reads it, so a stale value points them all at a port
/// nothing listens on. v0.7.0 moved it from 8080 to 9931 (#30159).
pub const DEFAULT_PORT: i32 = 9931;

/// llama-server's own `--models-max` default (4), what an unset `ModelsMax`
/// yields: the default the configurator's form and the web UI show.
pub const DEFAULT_MODELS_MAX: i32 = 4;

/// llama-server's own `--models-memory-margin` default (0, off), what an unset
/// `ModelsMemoryMargin` yields: the default the form and the web UI show.
pub const DEFAULT_MODELS_MEMORY_MARGIN: i32 = 0;

/// Default ModelsDir when server.ini leaves it unset. ModelsDir is the *root*
/// the four fixed subfolders hang off (models\, mmprojs\, mtps\, dflashs\;
/// see `model_scan`), so this is a bare `~\.llama.cpp`, not `…\models`.
pub fn default_models_dir() -> String {
    paths::home_dir()
        .join(".llama.cpp")
        .to_string_lossy()
        .into_owned()
}

impl ServerConfig {
    /// The configured ModelsDir, or `default_models_dir()` when unset/blank:
    /// the single home for the "blank ModelsDir ⇒ default dir" rule shared by
    /// `save()` and `runstate::start()`.
    pub fn models_dir_or_default(&self) -> String {
        self.models_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(default_models_dir, str::to_string)
    }

    // The always-written fields' defaults (Port / Hostname render as
    // real lines even when unset). ONE home each: `render()`,
    // `launch::server_args`, the CLI and the bff all pull from here, so a change is
    // default is a one-line edit instead of a four-file hunt.

    /// The configured port, or [`DEFAULT_PORT`] when unset.
    pub fn port_or_default(&self) -> i32 {
        self.port.unwrap_or(DEFAULT_PORT)
    }

    /// The configured bind host, or "localhost" when unset/blank. This is what
    /// llama-server LISTENS on (`--host`); for the address clients connect to,
    /// use [`Self::client_host`].
    pub fn hostname_or_default(&self) -> String {
        self.hostname
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| "localhost".into(), str::to_string)
    }

    /// The web UI switch, or `true` (llama.cpp's default: enabled) when unset.
    pub fn webui_or_default(&self) -> bool {
        self.webui.unwrap_or(true)
    }

    /// The web-UI MCP proxy flag, or `false` (llama.cpp's default) when unset.
    /// The STORED choice: whether the launch passes the flag also depends on
    /// [`Self::webui_or_default`] (`launch::server_args`).
    pub fn webui_mcp_proxy_or_default(&self) -> bool {
        self.webui_mcp_proxy.unwrap_or(false)
    }

    /// The log verbosity (-lv), or `4` (the framework default) when unset.
    pub fn log_verbosity_or_default(&self) -> i32 {
        self.log_verbosity.unwrap_or(4)
    }

    /// Snapshot the slot on shutdown, or `false` (the framework default: off)
    /// when unset.
    pub fn save_state_on_shutdown_or_default(&self) -> bool {
        self.save_state_on_shutdown.unwrap_or(false)
    }

    /// The configured snapshot directory, or `slot_state::default_state_dir()`
    /// when unset/blank. Delegates so the fallback has ONE home, shared by
    /// `render()`, the launch path, the form and the save/restore legs.
    pub fn state_dir_or_default(&self) -> String {
        crate::slot_state::state_dir(self)
            .to_string_lossy()
            .into_owned()
    }

    /// The integration base URL: explicit override if set, otherwise auto-derived
    /// from hostname + port + `/v1` suffix. Used by opencode.json and Claude Code.
    pub fn opencode_base_url_or_default(&self) -> String {
        if let Some(url) = self.opencode_base_url.as_deref().map(str::trim) {
            if !url.is_empty() {
                return url.to_string();
            }
        }
        format!("http://{}:{}", self.client_host(), self.port_or_default())
    }

    /// The host a CLIENT on this machine should connect to. `Hostname` may be a
    /// comma-separated list (llama.cpp v0.5.0 binds each address), so pick one:
    /// a loopback entry when the list has one, since every client this builds a
    /// URL for runs on this machine, otherwise the first. The all-interfaces
    /// bind `0.0.0.0` maps to `localhost`: it is a listen address, not a
    /// connectable one (Windows refuses it as a destination). Used by the
    /// Open-chat URL and the Integrations base URL.
    pub fn client_host(&self) -> String {
        let hosts = crate::net_ifaces::parse_hosts(&self.hostname_or_default());
        let is_local = |h: &&String| {
            h.eq_ignore_ascii_case("localhost")
                || h.starts_with("127.")
                || h.as_str() == crate::net_ifaces::ALL_INTERFACES
        };
        let host = hosts
            .iter()
            .find(is_local)
            .or(hosts.first())
            .cloned()
            .unwrap_or_else(|| "localhost".into());
        if host == crate::net_ifaces::ALL_INTERFACES {
            "localhost".into()
        } else {
            host
        }
    }
}

// ── Construct & parse (from_keys = INI read) ─────────────────────────────

pub fn load() -> ServerConfig {
    load_from(&paths::server_ini())
}

/// The `[Server]` section of the INI at `path`, read as `load()` reads
/// server.ini: the service launcher reads an instance's `server@<id>.ini`.
pub fn load_from(path: &std::path::Path) -> ServerConfig {
    from_keys(&ini::read_section(path, "Server"))
}

/// The `[Server]` section of INI `text`, read as `load_from` reads a file:
/// the manager checks an instance file before writing it.
pub fn from_text(text: &str) -> ServerConfig {
    let keys = ini::parse_sections(text)
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case("Server"))
        .map(|s| s.keys)
        .unwrap_or_default();
    from_keys(&keys)
}

/// The `Tags` key as a list: `a,b`, each entry trimmed, an empty entry (a
/// doubled comma, a trailing one) dropped. No key, no tags.
fn tags_of(keys: &std::collections::BTreeMap<String, String>) -> Vec<String> {
    keys.get("Tags")
        .map(|v| {
            v.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Parse the `[Server]` key/value map into a config. Split out of `load()` so
/// the save→load round-trip test can run against `render()`'s output without
/// touching the real config path.
fn from_keys(keys: &std::collections::BTreeMap<String, String>) -> ServerConfig {
    ServerConfig {
        nccl_socket_ifname: opt_nonblank(keys.get("NcclSocketIfname").cloned()),
        port: keys.get("Port").and_then(|v| ini::parse_int(v)),
        hostname: opt_nonblank(keys.get("Hostname").cloned()),
        threads: keys.get("Threads").and_then(|v| ini::parse_int(v)),
        threads_batch: keys.get("ThreadsBatch").and_then(|v| ini::parse_int(v)),
        models_max: keys.get("ModelsMax").and_then(|v| ini::parse_int(v)),
        models_memory_margin: keys
            .get("ModelsMemoryMargin")
            .and_then(|v| ini::parse_int(v)),
        devices: opt_nonblank(keys.get("Devices").cloned()),
        models_dir: opt_nonblank(keys.get("ModelsDir").cloned()),
        // Absent (or unparseable) stays None: "leave the env var alone" is a
        // real third state here, not a stand-in for a framework default.
        rocblas_use_hipblaslt: keys
            .get("RocblasUseHipblaslt")
            .and_then(|v| ini::parse_bool(v)),
        // Same three states: unset is not a stand-in for a default, it is the
        // state the launch exports the pair from (see the field's doc).
        rocm_host_memory_gtt: keys
            .get("RocmHostMemoryGtt")
            .and_then(|v| ini::parse_bool(v)),
        // Same three states as the GTT pair: unset lets llama.cpp decide.
        moe_cache_direct_io: keys
            .get("MoeCacheDirectIo")
            .and_then(|v| ini::parse_bool(v)),
        cuda_allreduce: keys
            .get("CudaAllreduce")
            .and_then(|v| normalize_allreduce(v))
            .map(str::to_string),
        cuda_disable_graphs: keys
            .get("CudaDisableGraphs")
            .and_then(|v| ini::parse_bool(v))
            .unwrap_or(false),
        attn_rot_disable: keys
            .get("AttnRotDisable")
            .and_then(|v| ini::parse_bool(v))
            .unwrap_or(false),
        rocprof_attach: keys
            .get("RocprofAttach")
            .and_then(|v| ini::parse_bool(v))
            .unwrap_or(false),
        webui: keys.get("Webui").and_then(|v| ini::parse_bool(v)),
        webui_mcp_proxy: keys.get("WebuiMcpProxy").and_then(|v| ini::parse_bool(v)),
        log_verbosity: keys.get("LogVerbosity").and_then(|v| ini::parse_int(v)),
        save_state_on_shutdown: keys
            .get("SaveStateOnShutdown")
            .and_then(|v| ini::parse_bool(v)),
        state_dir: opt_nonblank(keys.get("StateDir").cloned()),
        opencode_base_url: opt_nonblank(keys.get("OpencodeBaseUrl").cloned()),
        opencode_api_key: opt_nonblank(keys.get("OpencodeApiKey").cloned()),
        tags: tags_of(keys),
    }
}

/// `Some(s)` unless `s` is blank (whitespace only), in which case `None`. The
/// single home for the "blank means unset" rule EVERY optional string field
/// shares on both `load()` and the CLI `server set`: a hand-edited
/// `Hostname =` line must load as unset (falling back to the default), not as
/// `Some("")`.
pub fn opt_nonblank(s: Option<String>) -> Option<String> {
    s.filter(|v| !v.trim().is_empty())
}

/// The OpenCode base URL as stored: without its trailing `/`s, then `/v1`,
/// then `/`s again (the convention "store without suffix", so a typed `/v1`
/// is never appended twice); blank is unset.
pub fn normalize_base_url(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let cleaned = url.strip_suffix("/v1").unwrap_or(url).trim_end_matches('/');
    opt_nonblank(Some(cleaned.to_string()))
}

// ── Save & render (INI write) ────────────────────────────────────────────

/// Save-boundary validation, pure so the unit test never touches `paths::`,
/// the mirror of `model_profiles::validate_for_save`. The INI format can't escape
/// `;`/`#`, so a ModelsDir containing one would silently reload truncated
/// (see `ini::reject_comment_markers`).
pub fn validate_for_save(cfg: &ServerConfig) -> io::Result<()> {
    ini::reject_comment_markers("ModelsDir", &cfg.models_dir_or_default())?;
    // Same rule as ModelsDir, and with a second bite here: a truncated StateDir
    // would reload as a path that does not exist, and llama.cpp rejects
    // `--slot-save-path` on a missing directory by refusing to START.
    //
    // Only the EXPLICIT value is checked, not the resolved default: a marker can
    // only arrive by being typed, and rejecting every save on a machine whose
    // %LOCALAPPDATA% happens to contain a `;` would wedge the app over a path
    // the user cannot edit from here. It also keeps this function free of
    // `paths::`, which unit tests must not touch (see src/tests/mod.rs).
    ini::reject_comment_markers("StateDir", cfg.state_dir.as_deref().unwrap_or(""))?;
    ini::reject_comment_markers(
        "OpencodeBaseUrl",
        cfg.opencode_base_url.as_deref().unwrap_or(""),
    )?;
    ini::reject_comment_markers(
        "OpencodeApiKey",
        cfg.opencode_api_key.as_deref().unwrap_or(""),
    )?;
    Ok(())
}

/// The checks a server config must pass before it is written, the same for
/// every writer (the GUI, `pai`, the bff) and every backend (macOS has no
/// manager): the manager's own content checks (`checks::server_file`) on the
/// values as set, and what needs this machine: `Threads` and `ThreadsBatch`
/// from 1 to `cpus`, the logical CPU count. Pure, no `paths::`.
pub fn check(cfg: &ServerConfig, cpus: usize) -> Result<(), checks::Refusal> {
    let ints = [
        ("Port", cfg.port),
        ("ModelsMax", cfg.models_max),
        ("ModelsMemoryMargin", cfg.models_memory_margin),
        ("LogVerbosity", cfg.log_verbosity),
    ];
    for (key, value) in ints {
        if let (Some(v), Some(range)) = (value, checks::server_int_range(key)) {
            checks::whole_number(key, &v.to_string(), &range)?;
        }
    }
    let cpus = 1..=i32::try_from(cpus).unwrap_or(i32::MAX);
    for (key, value) in [
        ("Threads", cfg.threads),
        ("ThreadsBatch", cfg.threads_batch),
    ] {
        if let Some(v) = value {
            checks::whole_number(key, &v.to_string(), &cpus)?;
        }
    }
    let texts = [
        ("Devices", &cfg.devices),
        ("ModelsDir", &cfg.models_dir),
        ("StateDir", &cfg.state_dir),
        ("OpencodeBaseUrl", &cfg.opencode_base_url),
        ("OpencodeApiKey", &cfg.opencode_api_key),
    ];
    for (key, value) in texts {
        if let Some(v) = value {
            checks::comment_markers(key, v)?;
        }
    }
    if let Some(v) = &cfg.nccl_socket_ifname {
        checks::nccl_ifname(v)?;
    }
    checks::bind_list(cfg.hostname.as_deref().unwrap_or_default())?;
    if let Some(v) = &cfg.devices {
        checks::device_list("Devices", v)?;
    }
    checks::tags_rule(&cfg.tags)
}

/// Render the whole server.ini body. Pure (no IO): the file-writing wrapper is
/// `save()`; the round-trip test drives this directly, mirroring
/// `model_profiles::render_section`.
pub fn render(cfg: &ServerConfig) -> String {
    render_for(cfg, false)
}

/// `render`, except that with `leave_dirs_unset` ModelsDir is not written at
/// all, and an unset or blank StateDir is written as its commented hint line,
/// so it reloads unset, instead of resolved through `paths::`. For the
/// manager's `server@<id>.ini` (Windows and Linux): an instance's folders come
/// from the node and the instance (`launch::with_instance_defaults`), which the
/// saving user's `~/.llama.cpp` would override. Without it, exactly
/// `render(cfg)`. Rendered for the OS this runs on: `render_for_os` with
/// `cfg!(windows)`.
pub fn render_for(cfg: &ServerConfig, leave_dirs_unset: bool) -> String {
    render_for_os(cfg, leave_dirs_unset, cfg!(windows))
}

/// `render_for` for the OS the file is rendered for (`windows`): the
/// commented hint of an unset StateDir gives a path example of that OS
/// (`D:\llama-state` on Windows, `/srv/llama-state` elsewhere).
pub fn render_for_os(cfg: &ServerConfig, leave_dirs_unset: bool, windows: bool) -> String {
    // Canonical `a,b` (a hand-edited `a , b` is tidied, not rejected: llama.cpp
    // trims each entry the same way).
    let hostname =
        crate::net_ifaces::join_hosts(&crate::net_ifaces::parse_hosts(&cfg.hostname_or_default()));

    // Written resolved, unless the caller leaves the folders unset. Left unset
    // (the manager), ModelsDir is not written at all, not even as a hint: the
    // node's folder is the instance's (F5, `launch::with_instance_defaults`).
    let unset = |v: &Option<String>| v.as_deref().is_none_or(|s| s.trim().is_empty());
    let models_dir_line = if leave_dirs_unset {
        String::new()
    } else {
        format!("ModelsDir = {}\n", cfg.models_dir_or_default())
    };

    // Tags: metadata for the web UI, never a flag. A list with nothing in it
    // writes no key at all (the line carries its own end of line, so an empty
    // list leaves the template exactly as it is), and an empty one round-trips
    // as an empty one.
    let tags_line = if cfg.tags.is_empty() {
        String::new()
    } else {
        format!("Tags = {}\n", cfg.tags.join(","))
    };

    // Each optional field renders as either `Key = value` or, when unset/default,
    // a commented `; Key = example  ; help` hint line (see int_line_or_hint /
    // str_line_or_hint). The `keep` predicate is where the per-field "is this
    // worth writing?" rule lives (n > 0, n != 1, …).
    // Port collapses to a commented hint when unset (the UI "default" checkbox),
    // so None round-trips as None instead of a forced DEFAULT_PORT; otherwise
    // "default" would silently re-materialize as an explicit port on the next
    // reload, and the launch line would keep passing --port.
    let port_line = int_line_or_hint(
        cfg.port,
        "Port",
        &format!(
            "; Port = {DEFAULT_PORT}  ; TCP port llama-server binds (--port); commented = llama.cpp default {DEFAULT_PORT}"
        ),
        |n| n > 0,
    );
    let threads_line = int_line_or_hint(
        cfg.threads,
        "Threads",
        "; Threads = 12  ; optional override; auto-detected if commented",
        |n| n > 0,
    );
    let threads_batch_line = int_line_or_hint(
        cfg.threads_batch,
        "ThreadsBatch",
        "; ThreadsBatch = 12  ; optional override; auto-detected if commented",
        |n| n > 0,
    );
    // Any non-negative value is an explicit choice now that the UI carries the
    // unset state in a "default" checkbox (0 = unlimited is a real value); only
    // None collapses to the hint. The old `n != 1` treated 1 as "the default",
    // a stale remnant of when the launch path forced --models-max 1.
    let models_max_line = int_line_or_hint(
        cfg.models_max,
        "ModelsMax",
        "; ModelsMax = 2  ; cap resident models (0 = unlimited); commented = llama.cpp default 4",
        |n| n >= 0,
    );
    // Same rule as ModelsMax: the "default" checkbox carries the unset state, so
    // any non-negative value (0 = off, as llama.cpp's own default) is explicit.
    let models_memory_margin_line = int_line_or_hint(
        cfg.models_memory_margin,
        "ModelsMemoryMargin",
        "; ModelsMemoryMargin = 1024  ; MiB kept free per device, unloading LRU models until a new one fits (--models-memory-margin); commented = llama.cpp default 0 (off)",
        |n| n >= 0,
    );
    // The GPUs of this profile, written only when set: unset is the state
    // today (every GPU of the node) and needs no line, and a commented example
    // would name device ids of one particular node.
    let devices_line = opt_nonblank(cfg.devices.clone())
        .map(|v| format!("Devices = {v}\n"))
        .unwrap_or_default();
    // The one bool with a real unset state (see the field's doc): unset means the
    // env var is never exported, which is neither `true` nor `false`.
    let rocblas_hipblaslt_line = bool_line_or_hint(
        cfg.rocblas_use_hipblaslt,
        "RocblasUseHipblaslt",
        "; RocblasUseHipblaslt = false  ; rocBLAS GEMM backend (env ROCBLAS_USE_HIPBLASLT): false = Tensile, true = hipBLASLt; commented = rocBLAS decides",
    );
    // The GTT pair (see the field's doc): unset is the ON state for the launch,
    // so the hint says the pair is exported; the commented line reloads as None.
    let rocm_host_memory_gtt_line = bool_line_or_hint(
        cfg.rocm_host_memory_gtt,
        "RocmHostMemoryGtt",
        "; RocmHostMemoryGtt = true  ; paged host memory as the driver's GTT (exports HSA_USERPTR_FOR_PAGED_MEM=0 and HSA_SVM_FOR_PAGED_MEM=0): true exports both, false exports neither and the ROCm runtime's own defaults return; commented = both exported, the on state",
    );
    let moe_cache_direct_io_line = bool_line_or_hint(
        cfg.moe_cache_direct_io,
        "MoeCacheDirectIo",
        "; MoeCacheDirectIo = false  ; direct I/O for the MoE expert cache (env LLAMA_MOE_CACHE_DIRECT_IO, read by llama.cpp): true forces direct reads, false forces mmap; commented = llama.cpp decides",
    );
    let cuda_allreduce_line = str_line_or_hint(
        cfg.cuda_allreduce.as_deref(),
        "CudaAllreduce",
        "; CudaAllreduce = none  ; AllReduce of split-mode tensor (env GGML_CUDA_ALLREDUCE): nccl|internal|none; commented = the backend decides",
    );
    let nccl_socket_ifname_line = str_line_or_hint(
        cfg.nccl_socket_ifname.as_deref(),
        "NcclSocketIfname",
        "; NcclSocketIfname = lo  ; bootstrap interface of RCCL/NCCL (env NCCL_SOCKET_IFNAME), exported with CudaAllreduce = nccl or unset; commented = lo",
    );
    // Off is the state that exports nothing, so it collapses to the hint.
    let cuda_disable_graphs_line = if cfg.cuda_disable_graphs {
        "CudaDisableGraphs = true".to_string()
    } else {
        "; CudaDisableGraphs = true  ; env GGML_CUDA_DISABLE_GRAPHS=1: no CUDA/HIP graphs (diagnostic, slower decode); commented = graphs on".to_string()
    };
    let attn_rot_disable_line = if cfg.attn_rot_disable {
        "AttnRotDisable = true".to_string()
    } else {
        "; AttnRotDisable = true  ; env LLAMA_ATTN_ROT_DISABLE=1: no Hadamard rotation of a quantized KV cache; commented = rotation on".to_string()
    };
    let rocprof_attach_line = if cfg.rocprof_attach {
        "RocprofAttach = true".to_string()
    } else {
        "; RocprofAttach = true  ; env ROCP_TOOL_ATTACH=1: rocprofv3 --attach may trace the running server; commented = attach refused".to_string()
    };
    let opencode_base_url_line = str_line_or_hint(
        cfg.opencode_base_url.as_deref(),
        "OpencodeBaseUrl",
        "; OpencodeBaseUrl = https://llm.example.com  ; base URL for integrations (opencode.json + Claude Code); /v1 appended automatically; blank = auto from host+port",
    );
    let opencode_api_key_line = str_line_or_hint(
        cfg.opencode_api_key.as_deref(),
        "OpencodeApiKey",
        "; OpencodeApiKey = sk-xxx  ; API key for proxy/gateway authentication (opencode.json apiKey + Claude Code); blank = none",
    );

    // Always written like Hostname (a value with a framework default), so an
    // unset one reloads as the explicit default rather than None.
    let ui_lit = if cfg.webui_or_default() {
        "true"
    } else {
        "false"
    };
    let webui_lit = if cfg.webui_mcp_proxy_or_default() {
        "true"
    } else {
        "false"
    };
    let log_verbosity = cfg.log_verbosity_or_default();

    // Like ModelsDir, StateDir is written with its RESOLVED value rather than
    // collapsing to a hint (unless `leave_dirs_unset`): the directory holds multi-GiB dumps, so where
    // they land has to be visible in the file, not implied by a blank line.
    let save_state_lit = if cfg.save_state_on_shutdown_or_default() {
        "true"
    } else {
        "false"
    };
    let state_dir_line = if leave_dirs_unset && unset(&cfg.state_dir) {
        let example = if windows {
            "D:\\llama-state"
        } else {
            "/srv/llama-state"
        };
        format!("; StateDir = {example}  ; commented = the engine's state folder")
    } else {
        format!("StateDir = {}", cfg.state_dir_or_default())
    };

    format!(
        "; Generated by pai.
;
; llama-server runtime configuration (machine-wide).
; Per-model knobs live in models.ini, the GPU distribution (device,
; tensor-split, split-mode), the tensor placement (override-tensor), the load
; mode (load-mode), the VRAM auto-fit (fit), prefill-assistant and the image
; encoder's GPU (mmproj-device) among them.

[Server]
{port_line}
; Hostname: the address(es) llama-server listens on (--host). Comma-separated to
; bind several (llama.cpp v0.5.0+); 0.0.0.0 = all interfaces, never combined with
; another address (they would overlap).
Hostname = {hostname}
; Webui: serve the built-in chat UI at / (false launches with --no-ui). The
; OpenAI-compatible API keeps working either way.
Webui = {ui_lit}
; WebuiMcpProxy: enable the built-in web UI's MCP CORS proxy (--webui-mcp-proxy).
; The chat UI uses it for an MCP server marked to use the proxy. Anyone who
; can reach this server can then make it fetch any URL: keep it off on an untrusted
; network.
; Ignored while Webui = false (the flag is not passed).
WebuiMcpProxy = {webui_lit}
; LogVerbosity: llama-server log threshold (-lv). llama.cpp defines six levels:
; 0 output, 1 error, 2 warning, 3 info, 4 trace, 5 debug; a message is printed
; when its level is <= this. Framework default 4 captures per-request logging
; into logs/llama-server.log; 5 also logs the per-tensor override lines.
LogVerbosity = {log_verbosity}
{threads_line}
{threads_batch_line}
{models_max_line}
{models_memory_margin_line}
; The GPUs of this profile, under the key Devices, in the order llama.cpp
; numbers them: comma-separated with no space (ROCm0,ROCm1), in the names the
; node's device list gives, the same names a model profile's device takes, or
; none for CPU only. It is the GPU set every model of the instance may use,
; and the GPUs of a model that names none; the render writes it as each
; model's device bound, keeping a model's own device only while it lies
; inside the set. The auto-fit places a model over exactly these cards. No
; line: every GPU of the node.
{devices_line}
; SDK tuning: vendor-library environment variables, not llama-server flags;
; llama.cpp never sees them, so nothing validates them and each only bites the
; backend it belongs to. RocblasUseHipblaslt picks rocBLAS's GEMM backend:
; false forces Tensile, true forces hipBLASLt, commented leaves rocBLAS to its
; own routing. An installed framework should not need it: the installer puts
; ROCm's own runtime beside llama-server. A Windows build from source runs the
; graphics driver's runtime, and there on gfx1201 (Radeon AI PRO R9700) hipBLASLt
; fails the second 16-bit GEMM of a process, so every BF16/F16 model aborts on
; its first prefill batch (ROCm issue #6461): set it false in that case. Inert
; on CUDA / Vulkan builds.
{rocblas_hipblaslt_line}
; MoeCacheDirectIo exports LLAMA_MOE_CACHE_DIRECT_IO, read by llama.cpp itself:
; true forces direct reads of the MoE experts held in the expert cache, false
; forces mmap, commented leaves llama.cpp to decide. Per llama-server process,
; so every model of this instance takes the same choice.
{moe_cache_direct_io_line}
; RocmHostMemoryGtt exports HSA_USERPTR_FOR_PAGED_MEM=0 and
; HSA_SVM_FOR_PAGED_MEM=0, which the ROCm runtime (libhsakmt) reads below
; llama.cpp: with both at 0 the paged host memory is the driver's GTT, so
; compaction and reclaim stop evicting this process's GPU queues. The pair goes
; out for every backend, only ROCm reading it. true and commented export it;
; false exports neither, putting the runtime's own defaults back: that memory is
; no longer swappable and the GTT is a capped window over the RAM (the cap, the
; design and the measures: the ROCm host memory as GTT record in
; ARCHITECTURE.md), so a large pinned host allocation can fail where it used to
; succeed.
{rocm_host_memory_gtt_line}
; CudaAllreduce picks the AllReduce split-mode tensor reduces through (env
; GGML_CUDA_ALLREDUCE, read by the CUDA and the ROCm backend alike; inert in
; the other split modes): nccl = the collective library (RCCL on ROCm, NCCL on
; CUDA where the build links it), internal = ggml's own, staged through pinned
; host memory, none = the generic reduction. Commented leaves the choice to
; the backend. Set it to none for a tensor split that MIXES a CUDA and a ROCm
; device: under any other value that model aborts while loading.
{cuda_allreduce_line}
; NcclSocketIfname: the bootstrap interface the collective library (RCCL, or
; NCCL on CUDA) connects the GPUs over (env NCCL_SOCKET_IFNAME), beside the
; AllReduce choice above. One interface name; lo, the loopback, always works,
; even at boot before the network card has an address.
{nccl_socket_ifname_line}
; CudaDisableGraphs exports GGML_CUDA_DISABLE_GRAPHS=1: the CUDA and the ROCm
; backend launch the decode kernels one by one instead of replaying a graph.
; Diagnostic only (decode gets slower): try it when decode crashes or
; misbehaves while prefill is fine. AttnRotDisable exports
; LLAMA_ATTN_ROT_DISABLE=1, read by llama.cpp itself: no Hadamard rotation of a
; quantized K/V cache, for a quality or speed A/B. Both: commented = unset.
{cuda_disable_graphs_line}
{attn_rot_disable_line}
; RocprofAttach exports ROCP_TOOL_ATTACH=1, which rocprofiler-sdk requires of a
; process before `rocprofv3 --attach <pid>` (in the TheRock dist) may attach a
; kernel trace to it; without it the attach is refused. Commented = unset.
{rocprof_attach_line}
; SaveStateOnShutdown: dump each loaded model's KV cache to StateDir when the
; server stops (--slot-save-path + a /slots save call), and push the newest one
; back on the next start. It buys back the one cost VRAM tuning cannot touch:
; prefill is QUADRATIC in the prompt length and the cache dies with the process,
; so a restart re-reads the whole conversation, where restoring a snapshot is
; only sequential IO. Off by default: each snapshot costs disk, as much as the KV
; cache it holds, the stop waits for the write, and the next start
; loads the model eagerly to push the state back in.
SaveStateOnShutdown = {save_state_lit}
; StateDir: where those snapshots go. One file per model, overwritten each time,
; and dumps of models that are no longer loaded are pruned on save. Point it at a
; data disk if the system drive is tight: a snapshot is the KV cache of the
; conversation, plus the context checkpoints and the draft state it also holds.
{state_dir_line}
; OpencodeBaseUrl overrides the auto-derived integration URL (host:port/v1).
; OpencodeApiKey is the provider's API key for authentication.
; Both are useful when exposing llama-server through a reverse proxy or LLM gateway.
{opencode_base_url_line}
{opencode_api_key_line}
{tags_line}
; ModelsDir: root directory. Models are scanned from ModelsDir/models/, mmproj
; projection files from ModelsDir/mmprojs/, MTP/draft heads from ModelsDir/mtps/,
; DFlash drafters from ModelsDir/dflashs/.
{models_dir_line}"
    )
}

/// `Key = n` when `keep(n)` holds for a set value, else the commented `hint`.
fn int_line_or_hint(v: Option<i32>, key: &str, hint: &str, keep: impl Fn(i32) -> bool) -> String {
    match v {
        Some(n) if keep(n) => format!("{key} = {n}"),
        _ => hint.to_string(),
    }
}

/// `Key = true|false` for a set bool, else the commented `hint`. The bool twin of
/// `str_line_or_hint`, for the one bool whose unset state is a real third
/// instruction (never export the variable) rather than a framework default; the
/// always-written bools above (Webui, WebuiMcpProxy, LogVerbosity) render
/// their default instead of a hint, which is why they don't use this.
fn bool_line_or_hint(v: Option<bool>, key: &str, hint: &str) -> String {
    match v {
        Some(b) => format!("{key} = {b}"),
        None => hint.to_string(),
    }
}

/// `Key = value` for a non-blank string, else the commented `hint`.
fn str_line_or_hint(v: Option<&str>, key: &str, hint: &str) -> String {
    match v.map(str::trim) {
        Some(s) if !s.is_empty() => format!("{key} = {s}"),
        _ => hint.to_string(),
    }
}

/// E2E phase for the defaults a saved config resolves, for this crate's e2e
/// test to call (it sets the process-wide `PRIVATE_AI_DATA_ROOT` redirect,
/// `src/tests/mod.rs`): an unset ModelsDir is written as
/// `default_models_dir()`, an unset StateDir as the default state directory.
/// Not a unit test: both go through `paths::`, which the other phases
/// redirect on this thread.
#[cfg(test)]
pub(crate) fn server_cfg_defaults_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let path = dir.path().join("server.ini");
    std::fs::write(&path, render(&ServerConfig::default())).expect("write server.ini");
    let reloaded = from_keys(&ini::read_section(&path, "Server"));
    assert_eq!(reloaded.models_dir, Some(default_models_dir()));
    assert_eq!(
        reloaded.state_dir,
        Some(ServerConfig::default().state_dir_or_default())
    );
    assert!(
        default_models_dir().starts_with(&*dir.path().to_string_lossy()),
        "under the redirect: {}",
        default_models_dir()
    );
}

#[cfg(test)]
#[path = "server_cfg_tests.rs"]
mod tests;
