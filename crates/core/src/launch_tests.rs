use super::*;
use crate::server_cfg::ServerConfig;
use std::path::Path;

fn args_for(cfg: &ServerConfig) -> Vec<String> {
    server_args(cfg, Path::new("models.ini"))
}

// The render's global section `[*]` holds defaults for every model profile, not
// a model profile of its own: a render with only that section loads nothing.
#[test]
fn has_model_profiles_in_ignores_the_global_section() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("models@default.ini");
    assert!(!has_model_profiles_in(&path), "the file does not exist");
    std::fs::write(&path, "[*]\ntemp = 0.7\n").expect("write render");
    assert!(
        !has_model_profiles_in(&path),
        "a render with only the global section loads no preset"
    );
    std::fs::write(&path, "[*]\ntemp = 0.7\n\n[a]\nmodel = a.gguf\n").expect("write render");
    assert!(
        has_model_profiles_in(&path),
        "a preset section beside the global one counts"
    );
}

// "auto" (unset / non-positive) MUST omit the flag entirely so llama.cpp
// applies its own default; substituting a computed value would defeat it.
#[test]
fn auto_fields_omit_their_flags() {
    let a = args_for(&ServerConfig::default());
    // port / models-max join the unset-omits-the-flag group: the UI
    // "default" checkbox stores None, and a forced value here is what left
    // "default" still showing --port / --models-max 1.
    for flag in [
        "-t",
        "--threads-batch",
        "--port",
        "--models-max",
        "--models-memory-margin",
    ] {
        assert!(!a.contains(&flag.to_string()), "{flag} must be omitted");
    }
    // The deprecated pair must never reappear: each overwrites the whole
    // load mode in llama.cpp, so emitting them alongside -lm would silently
    // decide it (last one wins).
    for flag in ["--mlock", "--no-mmap", "--mmap", "-dio"] {
        assert!(!a.contains(&flag.to_string()), "{flag} is deprecated");
    }
    // Per-model profile keys never ride the router's line: the router would copy
    // them over every model profile's own value.
    for flag in [
        "--device",
        "--tensor-split",
        "-ts",
        "--override-tensor",
        "-ot",
        "-fit",
        "--fit",
        "--prefill-assistant",
        "--no-prefill-assistant",
        "--cache-reuse",
        "--ctx-checkpoints",
        "-ctxcp",
        "--checkpoint-min-step",
        "-cms",
        "--kv-unified",
        "-kvu",
        "--no-kv-unified",
        "--kv-unified-per-slot",
        "--moe-cache-mib",
        "--repack",
        "--no-repack",
        "-nr",
        "--no-host",
        "--spec-draft-n-ubatch",
        "--fit-ctx",
        "-fitc",
        "--fit-target",
        "-fitt",
        "-lm",
        "--load-mode",
        "--split-mode",
        "-mmdev",
        "--mmproj-device",
        "--embeddings",
        "--pooling",
    ] {
        assert!(!a.contains(&flag.to_string()), "{flag} is per preset");
    }
    // Framework policy flags and always-written fields remain present.
    assert!(a.contains(&"--host".to_string()), "host is always written");
    assert!(
        !a.contains(&"--webui-mcp-proxy".to_string()),
        "off unless asked for"
    );
}

#[test]
fn explicit_values_emit_flag_value_pairs() {
    let cfg = ServerConfig {
        threads: Some(12),
        threads_batch: Some(24),
        ..Default::default()
    };
    let a = args_for(&cfg);
    let pair = |flag: &str, val: &str| {
        a.iter()
            .position(|x| x == flag)
            .is_some_and(|i| a.get(i + 1).is_some_and(|v| v == val))
    };
    assert!(pair("-t", "12"));
    assert!(pair("--threads-batch", "24"));
}

// R2 (ARCHITECTURE.md "Resources belong to the server profile"): the
// server profile's `Devices` rides the router's argv as `--device <value>`.
// A list is ONE argument, commas kept (the router splits it itself);
// `none` is the flag with the value `none` (CPU only); absent is no flag
// at all, every GPU as today (the same absence `auto_fields_omit_their_flags`
// pins for the default config).
#[test]
fn devices_rides_the_argv_as_one_device_flag() {
    for value in ["ROCm0,ROCm1", "none"] {
        let cfg = ServerConfig {
            devices: Some(value.into()),
            ..Default::default()
        };
        let a = args_for(&cfg);
        let at = a
            .iter()
            .position(|x| x == "--device")
            .unwrap_or_else(|| panic!("Devices = {value:?} emits no --device: {a:?}"));
        assert_eq!(
            a[at + 1],
            value,
            "Devices = {value:?}: one value, one argument"
        );
        assert_eq!(
            a.iter().filter(|x| **x == "--device").count(),
            1,
            "Devices = {value:?} emits exactly one --device"
        );
    }
    // Absent: no flag anywhere on the line.
    let a = args_for(&ServerConfig::default());
    assert!(
        !a.contains(&"--device".to_string()),
        "no Devices: no --device flag: {a:?}"
    );
}

// Step-8 guard of the server-field recipe (top of server_cfg.rs): every
// ServerConfig field must be consumed by the launch path: mapped to a
// llama-server flag here, or explicitly waved through with a comment
// saying where `start()` uses it. The exhaustive destructure breaks
// compilation the moment a field is added, until this test decides.
#[test]
fn server_args_covers_every_config_field() {
    let cfg = ServerConfig {
        nccl_socket_ifname: None,
        port: Some(9090),
        hostname: Some("0.0.0.0".into()),
        threads: Some(6),
        threads_batch: Some(12),
        models_max: Some(3),
        models_memory_margin: Some(1024),
        // R2: the GPUs of the server profile, in order, in ONE value.
        devices: Some("ROCm0,CUDA1".into()),
        models_dir: Some(r"D:\models".into()),
        // Two rules: the `,` that joins them must reach llama-server as ONE
        // argument (it does its own splitting), not as two.
        rocblas_use_hipblaslt: Some(false),
        // GT1: on explicitly (unset is the same for the launch): launch env
        // only, asserted in the env test further down.
        rocm_host_memory_gtt: Some(true),
        // 36a: unset here; the states are exported in the env test below.
        moe_cache_direct_io: None,
        cuda_allreduce: Some("none".into()),
        cuda_disable_graphs: true,
        attn_rot_disable: true,
        rocprof_attach: true,
        webui: Some(false),
        webui_mcp_proxy: Some(false),
        log_verbosity: Some(2),
        // On, with an EXPLICIT dir: resolving the default would reach into
        // `paths::`, which unit tests must not touch (src/tests/mod.rs).
        save_state_on_shutdown: Some(true),
        state_dir: Some(r"E:\llama-state".into()),
        opencode_base_url: Some("https://llm.example.com".into()),
        opencode_api_key: Some("sk-test-key".into()),
        // Metadata for the web UI, set here so the assertions below can
        // prove none of it reaches the launch.
        tags: vec!["edge".into(), "v2".into()],
    };
    let ServerConfig {
        port,
        hostname,
        threads,
        threads_batch,
        models_max,
        models_memory_margin,
        // R2: the server profile's GPUs, mapped to `--device` (asserted below).
        devices,
        models_dir: _, // launch env only: start() exports it as LLAMA_CACHE
        // launch env only: `env_vars` exports it as ROCBLAS_USE_HIPBLASLT.
        // Also not a llama-server flag: rocBLAS reads it itself, below
        // llama.cpp. Its own assertions live in the env test further down.
        rocblas_use_hipblaslt: _,
        // launch env only (GT1): `env_vars` exports the two HSA_* variables
        // of the ROCm runtime, which reads them below llama.cpp. Asserted
        // in the env test further down.
        rocm_host_memory_gtt: _,
        // launch env only (36a): `env_vars` exports it as
        // LLAMA_MOE_CACHE_DIRECT_IO, asserted in the env test further down.
        moe_cache_direct_io: _,
        // launch env only: `env_vars` exports it as GGML_CUDA_ALLREDUCE,
        // which ggml-cuda / ggml-hip read themselves. Asserted in the env
        // test further down.
        cuda_allreduce: _,
        // launch env only (NCCL_SOCKET_IFNAME), asserted in the env test below.
        nccl_socket_ifname: _,
        // launch env only (GGML_CUDA_DISABLE_GRAPHS / LLAMA_ATTN_ROT_DISABLE),
        // asserted in the env test further down.
        cuda_disable_graphs: _,
        attn_rot_disable: _,
        // launch env only (ROCP_TOOL_ATTACH), read below llama.cpp. Asserted
        // in the env tests further down.
        rocprof_attach: _,
        webui,
        webui_mcp_proxy,
        log_verbosity,
        save_state_on_shutdown,
        state_dir,
        // Integration-only: not a llama-server flag. Used by opencode.json
        // and Claude Code snippet. The GUI edits it on the Server tab
        // (Network section).
        opencode_base_url: _,
        // Integration-only: not a llama-server flag. Written as apiKey in
        // opencode.json. The GUI edits it on the Server tab (Network section).
        opencode_api_key: _,
        // Metadata only: the tags of the profile, shown by the web UI.
        // Never a flag, never in the environment: the assertion below
        // proves the launch carries none of them.
        tags,
    } = cfg.clone();
    let a = args_for(&cfg);
    assert!(
        a.iter()
            .all(|x| tags.iter().all(|t| !x.contains(t.as_str()))),
        "a tag of the profile reached the launch: {a:?}"
    );
    let pair = |flag: &str, val: String| {
        a.iter()
            .position(|x| x == flag)
            .is_some_and(|i| a.get(i + 1).is_some_and(|v| *v == val))
    };
    assert!(pair("--port", port.unwrap().to_string()));
    assert!(pair("--host", hostname.unwrap()));
    assert!(pair("-t", threads.unwrap().to_string()));
    assert!(pair("--threads-batch", threads_batch.unwrap().to_string()));
    assert!(pair("--models-max", models_max.unwrap().to_string()));
    assert!(pair(
        "--models-memory-margin",
        models_memory_margin.unwrap().to_string()
    ));
    assert!(pair("--device", devices.unwrap()), "Devices on the argv");
    // The UI is off here, so --no-ui is passed.
    assert_eq!(a.contains(&"--no-ui".to_string()), !webui.unwrap());
    // webui-mcp-proxy is a presence flag: Some(false) here ⇒ omitted.
    assert_eq!(
        a.contains(&"--webui-mcp-proxy".to_string()),
        webui_mcp_proxy.unwrap()
    );
    // log verbosity is always passed (framework default 4 when unset).
    assert!(pair("-lv", log_verbosity.unwrap().to_string()));
    // The two snapshot fields ride ONE flag: the toggle decides whether it
    // appears, the directory is its value.
    assert_eq!(save_state_on_shutdown, Some(true));
    assert!(pair("--slot-save-path", state_dir.unwrap()));
}

/// `--slot-save-path` must be ABSENT when snapshots are off, and that is not
/// cosmetic: llama.cpp validates the directory while parsing the flag and
/// throws "not a directory" on a missing one, so emitting it unconditionally
/// would turn a deleted folder into a server that refuses to start.
#[test]
fn slot_save_path_is_omitted_when_snapshots_are_off() {
    let off = args_for(&ServerConfig {
        state_dir: Some(r"E:\llama-state".into()),
        ..Default::default()
    });
    assert!(
        !off.contains(&"--slot-save-path".to_string()),
        "a StateDir alone must not enable the endpoints"
    );

    let on = args_for(&ServerConfig {
        save_state_on_shutdown: Some(true),
        state_dir: Some(r"E:\llama-state".into()),
        ..Default::default()
    });
    assert!(on
        .iter()
        .position(|x| x == "--slot-save-path")
        .is_some_and(|i| on.get(i + 1).is_some_and(|v| v == r"E:\llama-state")));
}

/// The web UI switch: only OFF reaches the line (`--no-ui`), since on is
/// llama.cpp's default; neither `--ui` nor the deprecated `--webui` spelling
/// is ever passed. With the UI off the MCP proxy flag goes too, while its
/// stored choice stays (the next enable brings it back).
#[test]
fn no_ui_only_when_the_web_ui_is_off() {
    for (webui, no_ui) in [(None, false), (Some(true), false), (Some(false), true)] {
        let a = args_for(&ServerConfig {
            webui,
            webui_mcp_proxy: Some(true),
            ..Default::default()
        });
        assert_eq!(a.contains(&"--no-ui".to_string()), no_ui, "{webui:?}");
        for never in ["--ui", "--webui", "--no-webui"] {
            assert!(!a.contains(&never.to_string()), "{webui:?}: {never}");
        }
        assert_eq!(
            a.contains(&"--webui-mcp-proxy".to_string()),
            !no_ui,
            "{webui:?}: the proxy follows the UI"
        );
    }
}

// Unlike the thread/port fields (where <= 0 means "unset"), models-max 0 is
// a real value (= unlimited) and must be passed, not mistaken for "default".
#[test]
fn models_max_zero_is_passed_as_unlimited() {
    let a = args_for(&ServerConfig {
        models_max: Some(0),
        ..Default::default()
    });
    let at = a.iter().position(|x| x == "--models-max");
    assert_eq!(
        at.and_then(|i| a.get(i + 1)).map(String::as_str),
        Some("0"),
        "models-max 0 (unlimited) is passed explicitly"
    );
}

#[test]
fn nonpositive_overrides_are_treated_as_auto() {
    let cfg = ServerConfig {
        threads: Some(0),
        threads_batch: Some(-1),
        ..Default::default()
    };
    let a = args_for(&cfg);
    for flag in ["-t", "--threads-batch"] {
        assert!(!a.contains(&flag.to_string()), "{flag} must be omitted");
    }
}

/// A default config with the FlashAttention band OFF: the one SDK knob
/// whose default exports something, switched off so the env tests of the
/// others can pin "unset exports nothing".
fn band_off() -> ServerConfig {
    ServerConfig {
        ..Default::default()
    }
}

/// BRIEF47: the bootstrap interface is a Linux launch export only. Windows
/// exports no NCCL_SOCKET_IFNAME, under the AllReduce default or under `nccl`.
/// Runs on a build that is not Linux (`cfg(not(target_os = "linux"))`: Windows and macOS).
#[cfg(not(target_os = "linux"))]
#[test]
fn brief47_nccl_socket_ifname_is_not_exported_on_windows() {
    for ar in [None, Some("nccl")] {
        let cfg = ServerConfig {
            cuda_allreduce: ar.map(str::to_string),
            nccl_socket_ifname: Some("eth0".to_string()),
            ..band_off()
        };
        assert!(
            env_vars_no_gtt(&cfg)
                .iter()
                .all(|(k, _)| k != "NCCL_SOCKET_IFNAME"),
            "{ar:?}: {:?}",
            env_vars_no_gtt(&cfg)
        );
    }
}

/// The launch env without the GTT pair (GT1): `env_vars` exports
/// `HSA_USERPTR_FOR_PAGED_MEM` and `HSA_SVM_FOR_PAGED_MEM` for every profile
/// that does not switch them off, so the env tests of the other knobs read
/// the env with that pair filtered out. The pair itself is pinned by its own
/// test below, and on the real launch by `instance_launch_e2e`.
fn env_vars_no_gtt(cfg: &ServerConfig) -> Vec<(String, String)> {
    env_vars(cfg)
        .into_iter()
        .filter(|(k, _)| !k.starts_with("HSA_"))
        .collect()
}

// The AllReduce choice rides the env verbatim, an unset one exports
// nothing, and a word the backend does not know is not exported either (it
// would be run as `none`).
#[test]
fn cuda_allreduce_rides_the_env_and_unset_exports_nothing() {
    let with = |v: Option<&str>| ServerConfig {
        cuda_allreduce: v.map(str::to_string),
        ..band_off()
    };
    // Only the AllReduce's own variable: NCCL_SOCKET_IFNAME rides the env too
    // under `nccl` and unset (brief 47), pinned by its own tests below.
    let allreduce_env = |cfg: &ServerConfig| {
        env_vars_no_gtt(cfg)
            .into_iter()
            .filter(|(k, _)| k == "GGML_CUDA_ALLREDUCE")
            .collect::<Vec<_>>()
    };
    for mode in crate::server_cfg::ALLREDUCE_MODES {
        assert_eq!(
            allreduce_env(&with(Some(mode))),
            [("GGML_CUDA_ALLREDUCE".to_string(), mode.to_string())]
        );
    }
    assert!(allreduce_env(&with(None)).is_empty());
    assert!(allreduce_env(&with(Some("butterfly"))).is_empty());
}

// Brief 47: the bootstrap interface rides the env beside the AllReduce choice
// that reaches the collective library (`nccl`, or unset: the default, which
// tries RCCL first on Linux), and it is `lo` when the name is unset.
#[cfg(target_os = "linux")]
#[test]
fn nccl_socket_ifname_is_exported_under_nccl_or_default_and_lo_when_unset() {
    let with = |ar: Option<&str>, ifname: Option<&str>| ServerConfig {
        cuda_allreduce: ar.map(str::to_string),
        nccl_socket_ifname: ifname.map(str::to_string),
        ..band_off()
    };
    let ifname_env = |cfg: &ServerConfig| {
        env_vars_no_gtt(cfg)
            .into_iter()
            .filter(|(k, _)| k == "NCCL_SOCKET_IFNAME")
            .collect::<Vec<_>>()
    };
    let pair = |v: &str| [("NCCL_SOCKET_IFNAME".to_string(), v.to_string())];
    assert_eq!(ifname_env(&with(Some("nccl"), None)), pair("lo"));
    assert_eq!(ifname_env(&with(None, None)), pair("lo"));
    assert_eq!(ifname_env(&with(Some("nccl"), Some("eth0"))), pair("eth0"));
    assert_eq!(ifname_env(&with(None, Some("eth0"))), pair("eth0"));
}

// Brief 47: under `internal` and `none` the launch exports no bootstrap
// interface, even when the name is set (the field is hidden there).
#[cfg(target_os = "linux")]
#[test]
fn nccl_socket_ifname_is_not_exported_under_internal_or_none() {
    for ar in ["internal", "none"] {
        let cfg = ServerConfig {
            cuda_allreduce: Some(ar.to_string()),
            nccl_socket_ifname: Some("eth0".to_string()),
            ..band_off()
        };
        assert!(
            env_vars_no_gtt(&cfg)
                .iter()
                .all(|(k, _)| k != "NCCL_SOCKET_IFNAME"),
            "{ar}: {:?}",
            env_vars_no_gtt(&cfg)
        );
    }
}

/// GT1: the GTT pair is the default. A profile that never names the key,
/// and one that names it `true`, export BOTH variables as `0` (paged host
/// memory as driver GTT, so compaction and reclaim stop evicting the GPU
/// queues); `false` exports neither, which puts the runtime's own defaults
/// back. Every backend: the pair goes out for a CUDA and a Vulkan profile
/// too, only ROCm reading them (the decision is one rule, no detection).
#[test]
fn rocm_host_memory_gtt_exports_both_variables_unless_it_is_false() {
    let gtt = |cfg: &ServerConfig| -> std::collections::BTreeMap<String, String> {
        env_vars(cfg)
            .into_iter()
            .filter(|(k, _)| k.starts_with("HSA_"))
            .collect()
    };
    let both = || {
        std::collections::BTreeMap::from([
            ("HSA_USERPTR_FOR_PAGED_MEM".to_string(), "0".to_string()),
            ("HSA_SVM_FOR_PAGED_MEM".to_string(), "0".to_string()),
        ])
    };
    for state in [None, Some(true)] {
        assert_eq!(
            gtt(&ServerConfig {
                rocm_host_memory_gtt: state,
                ..band_off()
            }),
            both(),
            "{state:?} exports the pair, both as 0"
        );
    }
    assert_eq!(
        gtt(&ServerConfig {
            rocm_host_memory_gtt: Some(false),
            ..band_off()
        }),
        std::collections::BTreeMap::new(),
        "false exports neither variable"
    );
    for devices in [None, Some("CUDA0,CUDA1"), Some("Vulkan0")] {
        assert_eq!(
            gtt(&ServerConfig {
                rocm_host_memory_gtt: None,
                devices: devices.map(str::to_string),
                ..band_off()
            }),
            both(),
            "the pair rides every backend, devices {devices:?}"
        );
    }
}

/// 36a.2: `MoeCacheDirectIo = true` exports `LLAMA_MOE_CACHE_DIRECT_IO=1` and
/// `false` exports `=0` (llama.cpp reads any non-zero integer as on, so the
/// off state must be the `0`, not the absence).
#[test]
fn moe_cache_direct_io_exports_one_for_true_and_zero_for_false() {
    let direct_io = |state: Option<bool>| -> Vec<(String, String)> {
        env_vars(&ServerConfig {
            moe_cache_direct_io: state,
            ..band_off()
        })
        .into_iter()
        .filter(|(k, _)| k == "LLAMA_MOE_CACHE_DIRECT_IO")
        .collect()
    };
    let one = vec![("LLAMA_MOE_CACHE_DIRECT_IO".to_string(), "1".to_string())];
    let zero = vec![("LLAMA_MOE_CACHE_DIRECT_IO".to_string(), "0".to_string())];
    assert_eq!(direct_io(Some(true)), one, "true exports =1");
    assert_eq!(direct_io(Some(false)), zero, "false exports =0");
}

/// 36a.2: unset exports nothing, so llama.cpp decides (the absence guard:
/// green before the export exists, and it must stay green).
#[test]
fn moe_cache_direct_io_unset_exports_nothing() {
    let env = env_vars(&ServerConfig {
        moe_cache_direct_io: None,
        ..band_off()
    });
    assert!(
        !env.iter().any(|(k, _)| k == "LLAMA_MOE_CACHE_DIRECT_IO"),
        "unset exports no LLAMA_MOE_CACHE_DIRECT_IO: {env:?}"
    );
}

// Off must export NOTHING: ggml checks GGML_CUDA_DISABLE_GRAPHS for
// presence, so a `=0` would still switch the graphs off.
#[test]
fn diagnostic_toggles_export_one_or_nothing() {
    // Only the diagnostic toggles: NCCL_SOCKET_IFNAME rides the env under the
    // AllReduce default too (brief 47), pinned by its own tests below.
    let toggles = |cfg: &ServerConfig| {
        env_vars_no_gtt(cfg)
            .into_iter()
            .filter(|(k, _)| k != "NCCL_SOCKET_IFNAME")
            .collect::<Vec<_>>()
    };
    assert!(toggles(&band_off()).is_empty());
    let cfg = ServerConfig {
        cuda_disable_graphs: true,
        attn_rot_disable: true,
        rocprof_attach: true,
        ..band_off()
    };
    assert_eq!(
        toggles(&cfg),
        [
            ("GGML_CUDA_DISABLE_GRAPHS".to_string(), "1".to_string()),
            ("LLAMA_ATTN_ROT_DISABLE".to_string(), "1".to_string()),
            ("ROCP_TOOL_ATTACH".to_string(), "1".to_string()),
        ]
    );
    assert!(!args_for(&cfg).iter().any(|a| a.contains("GRAPHS")));
}

// ── The defaults of an instance the manager launches ─────────────────
// On Windows the manager runs as LocalSystem: a ModelsDir or StateDir
// left unset in server@<id>.ini must not resolve against its profile
// (`server_cfg::default_models_dir`, `slot_state::default_state_dir`),
// but to the engine's folders under %ProgramData%\llama.cpp, which
// llama.cpp's MSI creates with the instances' ACL. Pure over the OS and
// the two directories, so the Windows choice is pinned on every OS.

fn engine_dirs() -> (std::path::PathBuf, std::path::PathBuf) {
    // Spelled through a const: the names lint refuses the bare join.
    const ENGINE: &str = "llama.cpp";
    let engine = Path::new(r"C:\ProgramData").join(ENGINE);
    (engine.join("models"), engine.join("state"))
}

#[test]
fn windows_instances_default_to_the_engine_s_models_and_state() {
    let (models, state) = engine_dirs();
    let cfg = with_instance_defaults(ServerConfig::default(), true, &models, &state);
    assert_eq!(cfg.models_dir_or_default(), models.to_string_lossy());
    assert_eq!(cfg.state_dir_or_default(), state.to_string_lossy());
}

/// Blank is unset, as everywhere else in server.ini.
#[test]
fn windows_instances_treat_a_blank_dir_as_unset() {
    let (models, state) = engine_dirs();
    let blank = ServerConfig {
        models_dir: Some("   ".into()),
        state_dir: Some(String::new()),
        ..ServerConfig::default()
    };
    let cfg = with_instance_defaults(blank, true, &models, &state);
    assert_eq!(cfg.models_dir_or_default(), models.to_string_lossy());
    assert_eq!(cfg.state_dir_or_default(), state.to_string_lossy());
}

/// The state the file names wins: the defaults fill only what is missing.
/// The models folder is the caller's under the manager (F5, see below).
#[test]
fn windows_instances_keep_a_configured_state_dir() {
    let (models, state) = engine_dirs();
    let mine = ServerConfig {
        models_dir: Some(r"E:\models".into()),
        state_dir: Some(r"E:\llama-state".into()),
        port: Some(8082),
        ..ServerConfig::default()
    };
    let want = ServerConfig {
        models_dir: Some(models.to_string_lossy().into_owned()),
        ..mine.clone()
    };
    assert_eq!(with_instance_defaults(mine, true, &models, &state), want);
}

/// F5: under the manager the profile's ModelsDir is not used. The folder the
/// caller hands in (the node setting, else the default) is the instance's,
/// whatever the profile names.
#[test]
fn f5_under_the_manager_the_node_folder_replaces_the_profiles() {
    let (models, state) = engine_dirs();
    let profile = ServerConfig {
        models_dir: Some(r"E:\profile".into()),
        ..ServerConfig::default()
    };
    let cfg = with_instance_defaults(profile, true, &models, &state);
    assert_eq!(cfg.models_dir_or_default(), models.to_string_lossy());
}

/// The state directory the caller hands in is the instance's own: the
/// engine's state root with the id under it. Two instances over the same
/// root never resolve to one snapshot folder.
#[test]
fn an_instance_with_no_state_dir_gets_the_folder_named_by_its_id() {
    let (models, root) = engine_dirs();
    let cfg = with_instance_defaults(ServerConfig::default(), true, &models, &root.join("gpu-1"));
    assert_eq!(
        cfg.state_dir_or_default(),
        root.join("gpu-1").to_string_lossy()
    );
    let other = with_instance_defaults(ServerConfig::default(), true, &models, &root.join("gpu-2"));
    assert_ne!(
        cfg.state_dir_or_default(),
        other.state_dir_or_default(),
        "two instances share a snapshot folder"
    );
}

/// What the profile names stays as it is: the id is never appended to a
/// folder the user chose.
#[test]
fn a_state_dir_the_profile_names_never_gains_the_id() {
    let (models, root) = engine_dirs();
    let named = ServerConfig {
        models_dir: Some(r"E:\models".into()),
        state_dir: Some(r"E:\llama-state".into()),
        ..ServerConfig::default()
    };
    let resolved = with_instance_defaults(named.clone(), true, &models, &root.join("gpu-1"));
    assert_eq!(resolved.models_dir_or_default(), models.to_string_lossy());
    assert_eq!(resolved.state_dir_or_default(), r"E:\llama-state");
}

/// Linux and macOS are unchanged: the service user's home on Linux (the
/// shipped server@default.ini names it), the user's own tree on macOS.
#[test]
fn other_oses_keep_their_own_defaults() {
    let (models, state) = engine_dirs();
    for cfg in [
        ServerConfig::default(),
        ServerConfig {
            models_dir: Some(" ".into()),
            ..ServerConfig::default()
        },
    ] {
        assert_eq!(
            with_instance_defaults(cfg.clone(), false, &models, &state),
            cfg
        );
    }
}

/// On Windows an instance runs as its virtual account, whose
/// `paths::data_root()` is a system profile it has no business in: its
/// working directory is the engine's `state` folder, which llama.cpp's
/// MSI creates writable by the instances' services.
#[test]
fn windows_instances_work_in_the_engine_s_state_folder() {
    let (_, state) = engine_dirs();
    // Any system profile: where it is does not matter, only that it is
    // not used.
    let data_root = Path::new(r"C:\Windows\system-profile\AppData\Local\private-ai");
    assert_eq!(instance_current_dir(true, data_root, &state), state);
}

/// Linux and macOS are unchanged: the data root of whoever runs it.
#[test]
fn other_oses_work_in_the_data_root() {
    let (_, state) = engine_dirs();
    let data_root = Path::new("/var/lib/private-ai/.local/share/private-ai");
    assert_eq!(instance_current_dir(false, data_root, &state), data_root);
}

/// The manager's launch takes its working directory from the pure
/// function with the real OS and the engine's state folder. The Windows
/// branch only type-checks on Linux, hence a check on the text.
#[test]
fn the_service_launch_sets_the_instance_working_directory() {
    let body = instance_command_body();
    for want in [
        "instance_current_dir(",
        "cfg!(windows)",
        "paths::data_root()",
        "paths::instance_state_dir()",
    ] {
        assert!(
            body.contains(want),
            "instance_command has no {want}:\n{body}"
        );
    }
}

/// The code of `instance_command` in this file, before the tests.
fn instance_command_body() -> String {
    let code = include_str!("launch.rs")
        .split("#[cfg(test)]\nmod tests")
        .next()
        .unwrap();
    let start = code
        .find("pub fn instance_command(")
        .expect("fn instance_command");
    let rest = &code[start..];
    rest[..rest.find("\n}\n").expect("end of fn")].to_string()
}

/// The manager's launch goes through the pure function with the
/// engine's directories, before the state directory is created (so a
/// snapshot-on instance with no StateDir creates the engine's `state`,
/// not one in the LocalSystem profile). The Windows branch only
/// type-checks on Linux, hence a check on the text; which OSes fill the
/// defaults is pinned by `instance_launch_e2e` (Linux and Windows).
#[test]
fn the_service_launch_applies_the_instance_defaults() {
    let body = instance_command_body();
    for want in [
        "with_instance_defaults(",
        "paths::default_models_dir()",
        "paths::instance_state_dir()",
    ] {
        assert!(
            body.contains(want),
            "instance_command has no {want}:\n{body}"
        );
    }
    let fill = body.find("with_instance_defaults(").unwrap();
    let ensure = body.find("ensure_dir(").expect("ensure_dir");
    let launch = body.find("launch_command(").expect("launch_command");
    assert!(
        fill < ensure && fill < launch,
        "the defaults are filled after they are used:\n{body}"
    );
}

// ── The shipped defaults of a fresh install (IP8) ──────────────────
// The files the engine's package ships, read as they stand checked in
// (`crates/core/defaults/`). The address of the fresh install answers
// from the record, not from the server profile, and the render the
// launch produces over the shipped pair stands at localhost:23620,
// where the fresh install renders.

/// The keys of the section `id` of `text`.
fn shipped_section(text: &str, id: &str) -> std::collections::BTreeMap<String, String> {
    crate::ini::parse_sections(text)
        .into_iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("[{id}]"))
        .keys
}

/// The shipped default server file answers no address, and the shipped
/// record carries it: the instance `default` names the instance profile
/// `default` and listens on `Hostname = localhost`, `Port = 23620`.
#[test]
fn the_shipped_defaults_put_the_address_in_the_record() {
    let server = include_str!("../defaults/server@default.ini");
    let keys = shipped_section(server, "Server");
    for key in ["Hostname", "Port"] {
        assert!(
            !keys.contains_key(key),
            "the server profile answers no {key}: {server}"
        );
    }
    let record = include_str!("../defaults/instances.ini");
    let keys = shipped_section(record, "default");
    assert_eq!(
        keys.get("InstanceProfile").map(String::as_str),
        Some("default"),
        "{record}"
    );
    assert_eq!(
        keys.get("Hostname").map(String::as_str),
        Some("localhost"),
        "{record}"
    );
    assert_eq!(
        keys.get("Port").map(String::as_str),
        Some("23620"),
        "{record}"
    );
}

/// The render a fresh install starts with, through the real seams: the
/// shipped record is put at `paths::instances_ini()` of the redirected
/// data root, the shipped server file (no address, pinned by the test
/// above) is fed to `server_cfg::from_text`, and `with_record_address`,
/// the very function the launch reads the record through, puts the
/// record's address over it, so this cannot pass while that code is
/// wrong. The launch's instance defaults are filled in (the manager's
/// `launch_render` chain). Isolated data-root phase (TS2):
/// `with_record_address` reads `paths::instances_ini()`, process-wide,
/// which a plain unit test of this file must not touch.
#[test]
fn a_fresh_install_renders_the_default_instance_at_localhost_23620() {
    crate::isolated::isolated(
        "launch::tests::a_fresh_install_renders_the_default_instance_at_localhost_23620",
        || {
            let record = crate::paths::instances_ini();
            std::fs::create_dir_all(record.parent().expect("engine config dir"))
                .expect("engine config dir");
            std::fs::write(&record, include_str!("../defaults/instances.ini"))
                .expect("instances.ini");
            let server = include_str!("../defaults/server@default.ini");
            let cfg = with_record_address(crate::server_cfg::from_text(server), "default");
            // The launch fills an unset ModelsDir with the engine's shared
            // folder (the tmpfiles.d entry the package creates).
            const ENGINE: &str = "llama.cpp";
            let models = Path::new("/var/lib").join(ENGINE).join("models");
            let state = Path::new("/var/lib/private-ai/state").join("default");
            let cfg = with_instance_defaults(cfg, true, &models, &state);
            let text = crate::server_cfg::render_for(&cfg, true);
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            assert!(
                lines.contains(&"Hostname = localhost"),
                "the fresh install listens on localhost:\n{text}"
            );
            assert!(
                lines.contains(&"Port = 23620"),
                "the fresh install listens on the 23620:\n{text}"
            );
            // The record's host needs its own leg: the render's hostname
            // default is localhost, the record's shipped value, so the pair
            // above cannot show the record's host LANDS (a helper ignoring
            // the record renders localhost all the same). Swap the record's
            // host for one no default produces, and the render must follow.
            let shipped = include_str!("../defaults/instances.ini");
            let swapped = shipped.replace("Hostname = localhost", "Hostname = 10.0.0.5");
            assert_ne!(
                swapped, shipped,
                "the shipped record carries the host this leg swaps"
            );
            std::fs::write(&record, &swapped).expect("swapped instances.ini");
            let cfg = with_record_address(crate::server_cfg::from_text(server), "default");
            let text = crate::server_cfg::render_for(&cfg, true);
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            assert!(
                lines.contains(&"Hostname = 10.0.0.5"),
                "the record's host lands in the render:\n{text}"
            );
        },
    );
}

// ── HF_TOKEN of a service launch (ARCHITECTURE.md "(9) M5", M5g) ────────
// Pure: the `hf-token` file is read from a temp dir the test makes, never from
// `paths::`. Each refusal sits beside a control on the same fixture (a valid
// file gives the token), so a fixture that never reads cannot green it.

const HF_TOKEN_FIXTURE: &str = "hf_oauth_TESTTOKEN.unit-1";
const NOW: i64 = 1_800_000_000;

fn hf_file(access: &str, expires_at: &str) -> String {
    format!("[Hf]\nAccessToken = {access}\nExpiresAt = {expires_at}\n")
}

fn valid_file(expires_at: i64) -> String {
    hf_file(HF_TOKEN_FIXTURE, &expires_at.to_string())
}

fn nothing_inherited(_: &str) -> bool {
    false
}

fn write_hf_token(dir: &Path, text: &str) {
    std::fs::write(dir.join("hf-token"), text).expect("hf-token");
}

#[test]
fn hf_token_is_set_from_a_valid_unexpired_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hf_token(dir.path(), &valid_file(NOW + 3600));
    let got = instance_hf_token(dir.path(), NOW, &nothing_inherited);
    assert!(
        got.as_deref() == Some(HF_TOKEN_FIXTURE),
        "a valid, unexpired hf-token sets HF_TOKEN"
    );
}

#[test]
fn hf_token_is_absent_once_expired() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hf_token(dir.path(), &valid_file(NOW + 3600));
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_some(),
        "control: the valid file gives the token"
    );
    write_hf_token(dir.path(), &valid_file(NOW - 1));
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_none(),
        "an expired token is not set"
    );
}

#[test]
fn hf_token_is_absent_at_the_instant_it_expires() {
    // ExpiresAt is in the future: equal to now is already expired.
    let dir = tempfile::tempdir().expect("tempdir");
    write_hf_token(dir.path(), &valid_file(NOW + 1));
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_some(),
        "control: one second left gives the token"
    );
    write_hf_token(dir.path(), &valid_file(NOW));
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_none(),
        "ExpiresAt equal to now is not in the future"
    );
}

#[test]
fn hf_token_is_absent_when_the_file_is_missing() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hf_token(dir.path(), &valid_file(NOW + 3600));
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_some(),
        "control: the valid file gives the token"
    );
    std::fs::remove_file(dir.path().join("hf-token")).expect("remove");
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_none(),
        "no hf-token file: the instance starts with no token"
    );
}

#[test]
fn hf_token_is_absent_when_the_file_is_unreadable() {
    // A directory under the file's name: reading it fails, whatever the rights.
    let dir = tempfile::tempdir().expect("tempdir");
    write_hf_token(dir.path(), &valid_file(NOW + 3600));
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_some(),
        "control: the valid file gives the token"
    );
    std::fs::remove_file(dir.path().join("hf-token")).expect("remove");
    std::fs::create_dir(dir.path().join("hf-token")).expect("directory");
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_none(),
        "an unreadable hf-token changes nothing"
    );
}

#[test]
fn hf_token_is_absent_when_the_file_is_malformed() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hf_token(dir.path(), &valid_file(NOW + 3600));
    assert!(
        instance_hf_token(dir.path(), NOW, &nothing_inherited).is_some(),
        "control: the valid file gives the token"
    );
    let long = format!("hf_oauth_{}", "a".repeat(8200));
    let cases = [
        (
            "no AccessToken",
            "[Hf]\nExpiresAt = 1800003600\n".to_string(),
        ),
        (
            "no ExpiresAt",
            format!("[Hf]\nAccessToken = {HF_TOKEN_FIXTURE}\n"),
        ),
        (
            "an ExpiresAt that is no number",
            hf_file(HF_TOKEN_FIXTURE, "soon"),
        ),
        ("an empty AccessToken", hf_file("", "1800003600")),
        (
            "a token with a quote",
            hf_file("hf_oauth_A\"B", "1800003600"),
        ),
        (
            "a token with a space",
            hf_file("hf_oauth_A B", "1800003600"),
        ),
        ("a token over 8192 bytes", hf_file(&long, "1800003600")),
    ];
    for (label, text) in cases {
        write_hf_token(dir.path(), &text);
        assert!(
            instance_hf_token(dir.path(), NOW, &nothing_inherited).is_none(),
            "malformed hf-token ({label}): no token"
        );
    }
}

#[test]
fn hf_token_is_absent_when_an_own_token_or_a_mirror_is_inherited() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hf_token(dir.path(), &valid_file(NOW + 3600));
    for name in ["HF_TOKEN", "MODEL_ENDPOINT", "HF_ENDPOINT"] {
        assert!(
            instance_hf_token(dir.path(), NOW, &nothing_inherited).is_some(),
            "control: nothing inherited gives the token ({name} case)"
        );
        let inherited = |n: &str| n == name;
        assert!(
            instance_hf_token(dir.path(), NOW, &inherited).is_none(),
            "an inherited {name} keeps the node's token out"
        );
    }
}

/// `localhost` reaches the engine as the address every client of ours dials
/// (`http::dial_host`), never as the name: the engine binds only the first
/// address the name resolves to, which on Windows is the IPv6 loopback.
#[test]
fn a_localhost_hostname_is_launched_as_the_address_clients_dial() {
    for (hostname, want) in [
        (None, "127.0.0.1"),
        (Some("LocalHost"), "127.0.0.1"),
        (Some("localhost,127.0.0.1"), "127.0.0.1"),
        (Some("192.168.1.5, localhost"), "192.168.1.5,127.0.0.1"),
        (Some("0.0.0.0"), "0.0.0.0"),
    ] {
        let args = args_for(&ServerConfig {
            hostname: hostname.map(Into::into),
            ..Default::default()
        });
        let at = args.iter().position(|a| a == "--host").expect("--host");
        assert_eq!(args[at + 1], want, "{hostname:?}");
    }
}

// ── BL3b: the launch's `--host` is the bind choice, never a host it does not hold ──

/// The instance the BL3b launch tests start: a valid id, its launch file the
/// manager wrote (`host` is its `[Server]` section), and one model profile so the
/// launch has a models folder to read. Isolated data-root phase.
fn bl3b_launch_seed(record: &str, launch: &str) {
    const ID: &str = "1a2b3c4d";
    let engine = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&engine).expect("engine config dir");
    std::fs::write(crate::paths::instances_ini(), record).expect("instances.ini");
    std::fs::write(
        crate::launch::instance_launch_ini(ID).expect("a valid id"),
        launch,
    )
    .expect("launch file");
    std::fs::write(
        crate::paths::instance_models(ID).expect("a valid id"),
        "[qwen]\nmodel = /models/qwen.gguf\n",
    )
    .expect("models render");
}

/// The `--host` value of the launch of `ID`, `Err` when the launch is refused.
fn bl3b_host_of_launch() -> Result<String, LaunchError> {
    let cmd = instance_command("1a2b3c4d", Path::new("/bin/true"))?;
    let args: Vec<String> = cmd
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let at = args
        .iter()
        .position(|arg| arg == "--host")
        .expect("the launch names --host");
    Ok(args[at + 1].clone())
}

/// D3: an interface with no address on this machine (`eno1` is not one) gives
/// the launch no literal, so the profile's `Hostname = 0.0.0.0` must not stand in
/// for it: the wildcard would bind every address the choice does not name. The
/// launch fails closed (a refusal) or names no wildcard.
#[test]
fn bl3_d3_unresolved_interface_never_passes_the_wildcard() {
    crate::isolated::isolated(
        "launch::tests::bl3_d3_unresolved_interface_never_passes_the_wildcard",
        || {
            bl3b_launch_seed(
                "[1a2b3c4d]\nInstanceProfile = 3c4d5e6f\nPort = 23630\n",
                "[Server]\nHostname = 0.0.0.0\nPort = 23630\nBind = eno1\n",
            );
            if let Ok(host) = bl3b_host_of_launch() {
                assert_ne!(
                    host, "0.0.0.0",
                    "D3: Bind = eno1 with no such interface must not pass the profile's 0.0.0.0"
                );
            }
        },
    );
}

/// D3: `localhost` is both loopbacks, whatever `Hostname` the launch file carries.
#[test]
fn bl3_d3_localhost_passes_both_loopbacks() {
    crate::isolated::isolated(
        "launch::tests::bl3_d3_localhost_passes_both_loopbacks",
        || {
            bl3b_launch_seed(
                "[1a2b3c4d]\nInstanceProfile = 3c4d5e6f\nPort = 23630\n",
                "[Server]\nHostname = 0.0.0.0\nPort = 23630\nBind = localhost\n",
            );
            assert_eq!(
                bl3b_host_of_launch().as_deref(),
                Ok("127.0.0.1,::1"),
                "D3: Bind = localhost is --host 127.0.0.1,::1"
            );
        },
    );
}

/// D3: `all` is the one dual-stack wildcard.
#[test]
fn bl3_d3_all_passes_the_dual_stack_wildcard() {
    crate::isolated::isolated(
        "launch::tests::bl3_d3_all_passes_the_dual_stack_wildcard",
        || {
            bl3b_launch_seed(
                "[1a2b3c4d]\nInstanceProfile = 3c4d5e6f\nPort = 23630\n",
                "[Server]\nHostname = 10.9.8.7\nPort = 23630\nBind = all\n",
            );
            assert_eq!(
                bl3b_host_of_launch().as_deref(),
                Ok("::"),
                "D3: Bind = all is --host ::"
            );
        },
    );
}

/// D3: `Bind` is read only from the launch file: the record's own `Bind` (the
/// choice written beside the section) does not reach the launch, which runs the
/// host its launch file names.
#[test]
fn bl3_d3_bind_is_read_only_from_the_launch_file() {
    crate::isolated::isolated(
        "launch::tests::bl3_d3_bind_is_read_only_from_the_launch_file",
        || {
            bl3b_launch_seed(
                "[1a2b3c4d]\nInstanceProfile = 3c4d5e6f\nPort = 23630\nBind = all\n",
                "[Server]\nHostname = 10.9.8.7\nPort = 23630\n",
            );
            assert_eq!(
                bl3b_host_of_launch().as_deref(),
                Ok("10.9.8.7"),
                "D3: the record's Bind is not read by the launch; the launch file's host stands"
            );
        },
    );
}

// ── DV1: a server profile's `Devices` is not on the router's argv ──────
// llama.cpp's router overwrites every model's `device` with its own argv
// (`preset.merge(base_preset)`), so the router's `--device` would move each
// model onto the profile's first GPU. The render carries the GPUs instead.

/// The argv of the instance `1a2b3c4d`'s router launch, seeded by the BL3b
/// helper with a `Devices` line; `expect`s the launch, so a refused launch is
/// a failure of the control, not an empty argv.
fn dv1_router_args() -> Vec<String> {
    let cmd = instance_command("1a2b3c4d", Path::new("/bin/true")).expect("the instance launches");
    cmd.get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// DV1 launch 1: the router's launch names no `--device` when `Devices` is set.
/// The control: the same launch carries its `--models-preset`.
#[test]
fn dv1_router_launch_has_no_device_flag_when_devices_is_set() {
    crate::isolated::isolated(
        "launch::tests::dv1_router_launch_has_no_device_flag_when_devices_is_set",
        || {
            bl3b_launch_seed(
                "[1a2b3c4d]\nInstanceProfile = 3c4d5e6f\nPort = 23630\n",
                "[Server]\nPort = 23630\nDevices = ROCm0,ROCm1\n",
            );
            let args = dv1_router_args();
            assert!(
                args.iter().any(|a| a == "--models-preset"),
                "control: the router launch is the real one: {args:?}"
            );
            assert!(
                !args.iter().any(|a| a == "--device"),
                "the router overwrites each model's device: no --device with Devices set: {args:?}"
            );
        },
    );
}

/// DV1 launch 2 (guard, green before DV1): the direct launch of macOS, which
/// writes no render, keeps `--device` with the profile's GPUs.
#[test]
fn dv1_direct_launch_keeps_the_device_flag() {
    let cfg = ServerConfig {
        devices: Some("ROCm0,ROCm1".into()),
        ..Default::default()
    };
    let a = args_for(&cfg);
    assert!(
        a.windows(2)
            .any(|w| w[0] == "--device" && w[1] == "ROCm0,ROCm1"),
        "the direct launch names its GPUs with --device: {a:?}"
    );
}
