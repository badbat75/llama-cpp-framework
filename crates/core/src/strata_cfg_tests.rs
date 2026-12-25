//! S5 (`ARCHITECTURE.md`, "Strata as the second engine", (2) and "S5 decisions"): Strata's closed
//! key lists, its value checks and the render of `run@<id>.json`. Pure: a temp dir stands for
//! `/opt/strata` and the models folder.

use super::*;
use crate::bind::Interface;
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};

const SERVER: &str = "[Server]\nName = Swift\nBackend = hip\nParallel = 2\n";

fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(a, b, c, d))
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The model profile of the Swift fixture, as `models.ini` holds it.
fn swift_profile() -> BTreeMap<String, String> {
    map(&[
        ("pack", "/models/swift/pack"),
        ("native", "/models/swift/swift.gguf"),
        ("arch", "qwen4exp_q4_lite"),
        ("shape", "default"),
    ])
}

/// The Shadow of the Swift fixture, as `instance-profiles.ini` holds it.
fn swift_shadow() -> BTreeMap<String, String> {
    map(&[
        ("display-name", "Swift 27B"),
        ("same-as", "swift"),
        ("gpu", "0,1"),
        ("layer-split", "22"),
        ("expert-cache", "auto"),
        ("prefill", "2048"),
        ("max-context", "262144"),
        ("kv", "int8"),
    ])
}

/// A `/opt/strata` of one backend: the engine, the terminal's version folder with `current` on it,
/// and one shape engine of the q4_lite shape (hip only).
fn install_tree(root: &Path, backend: &str) -> PathBuf {
    let install = root.join("strata");
    let base = install.join(backend);
    std::fs::create_dir_all(base.join("engine")).expect("engine folder");
    std::fs::write(base.join("engine/strata"), "").expect("engine");
    std::fs::create_dir_all(base.join("terminal/0.1.80")).expect("terminal");
    link_current(&base.join("terminal"));
    if backend == "hip" {
        let shape = base.join("shapes/q4_lite/engine/0.1.80-linux-x86_64-hip-framework");
        std::fs::create_dir_all(&shape).expect("shape engine folder");
        std::fs::write(shape.join("strata"), "").expect("shape engine");
    }
    install
}

/// `path` as the render writes it, with the host's separators throughout.
fn rendered(path: &Path) -> serde_json::Value {
    let path: PathBuf = path.components().collect();
    serde_json::json!(path.to_string_lossy())
}

#[cfg(unix)]
fn link_current(terminal: &Path) {
    std::os::unix::fs::symlink("0.1.80", terminal.join("current")).expect("current");
}

#[cfg(not(unix))]
fn link_current(terminal: &Path) {
    std::fs::create_dir_all(terminal.join("current")).expect("current");
}

/// The render of one instance under `root`: the state folder and the models folder are its own.
/// [`install_tree`] is a Linux install, so the layout is Linux's on every OS.
fn render_with(
    root: &Path,
    install: &Path,
    server_text: &str,
    installed: &[&str],
    profile: &BTreeMap<String, String>,
    shadow: &BTreeMap<String, String>,
    original_id: &str,
) -> Result<String, crate::checks::Refusal> {
    let server = server_from_ini(server_text, installed).expect("the fixture server");
    let inputs = RunInputs {
        id: "swift",
        server: &server,
        host: "127.0.0.1",
        port: 8581,
        original_id,
        profile,
        shadow,
        models: &root.join("models"),
        install,
        state: &root.join("state"),
    };
    render_run_for(&inputs, Layout::Linux)
}

/// The render of the Swift fixture on a hip install.
fn swift_render(root: &Path, install: &Path) -> String {
    render_with(
        root,
        install,
        SERVER,
        &["hip"],
        &swift_profile(),
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render")
}

fn json_of(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("the render is not JSON ({e}): {text:?}"))
}

fn position_order(text: &str, keys: &[&str]) {
    let mut at = 0;
    for key in keys {
        let quoted = format!("\"{key}\"");
        let found = text[at..]
            .find(&quoted)
            .unwrap_or_else(|| panic!("{quoted} is missing or out of order in {text}"));
        at += found + quoted.len();
    }
}

/// The keys no Strata profile may name: each runs a program, names a secret, or is a free list the
/// closed lists replace.
const NEVER: [&str; 9] = [
    "exe",
    "cwd",
    "before_load",
    "mcp_servers",
    "mcp",
    "api_key",
    "log",
    "env",
    "args",
];

/// S5.1: a `[Server]` key outside the list is refused, and the refusal names it.
#[test]
fn s5_1_a_server_key_outside_the_list_is_refused_by_name() {
    for key in NEVER {
        let refusal = check_server_key(key)
            .err()
            .unwrap_or_else(|| panic!("`{key}` is accepted in a Strata [Server] section"));
        assert_eq!(refusal.key, "server-unknown-key", "the key `{key}`");
        assert_eq!(
            refusal.values,
            vec![key.to_string()],
            "the key `{key}` is named"
        );
    }
}

/// S5.2: a model profile key outside the list is refused, and the refusal names it.
#[test]
fn s5_2_a_model_key_outside_the_list_is_refused_by_name() {
    for key in NEVER {
        let refusal = check_model_key(key)
            .err()
            .unwrap_or_else(|| panic!("`{key}` is accepted in a Strata model profile"));
        assert_eq!(refusal.key, "model-profile-unknown-key", "the key `{key}`");
        assert_eq!(
            refusal.values,
            vec![key.to_string()],
            "the key `{key}` is named"
        );
    }
}

/// S5.3: a Shadow key outside the list is refused, a misspelt one included.
#[test]
fn s5_3_a_shadow_key_outside_the_list_is_refused_by_name() {
    for key in NEVER.iter().copied().chain(["layer_split"]) {
        let refusal = check_shadow_key(key)
            .err()
            .unwrap_or_else(|| panic!("`{key}` is accepted in a Strata Shadow"));
        assert_eq!(refusal.key, "model-profile-unknown-key", "the key `{key}`");
        assert_eq!(
            refusal.values,
            vec![key.to_string()],
            "the key `{key}` is named"
        );
    }
}

/// S5.4: the server keys the design names are in the list (a day-one guard: the stub accepts all).
#[test]
fn s5_4_the_server_keys_the_design_names_are_accepted() {
    for key in [
        "Name",
        "Backend",
        "Parallel",
        "ShutdownTimeout",
        "AllowedHosts",
        "AnswerRoom",
        "ReasoningCloseRetry",
        "Tags",
    ] {
        assert!(check_server_key(key).is_ok(), "`{key}` is in the list");
    }
}

/// S5.5: the model profile keys the design names, `display-name` and `expert-profile-save`
/// included, are in the list (a day-one guard).
#[test]
fn s5_5_the_model_keys_the_design_names_are_accepted() {
    for key in [
        "display-name",
        "shape",
        "arch",
        "pack",
        "native",
        "ple-gguf",
        "native-dense-gguf",
        "mtp",
        "expert-profile",
        "expert-profile-save",
        "tokenizer",
        "mmproj",
        "spec",
        "spec-min-p",
        "temperature",
        "top-p",
        "top-k",
        "min-p",
        "presence-penalty",
        "repetition-penalty",
        "reasoning-effort",
    ] {
        assert!(check_model_key(key).is_ok(), "`{key}` is in the list");
    }
}

/// S5.6: the Shadow keys the design names, `display-name`, `adapt-every` and `adapt-swaps`
/// included, are in the list (a day-one guard).
#[test]
fn s5_6_the_shadow_keys_the_design_names_are_accepted() {
    for key in [
        "display-name",
        "gpu",
        "layer-split",
        "max-context",
        "kv",
        "expert-cache",
        "prefill",
        "vram-reserve-mib",
        "conversation-cache-mib",
        "conversation-cache-slots",
        "mmap-experts",
        "vision",
        "split-engine",
        "replicas",
        "adapt-every",
        "adapt-swaps",
    ] {
        assert!(check_shadow_key(key).is_ok(), "`{key}` is in the list");
    }
}

/// S5.7: a ShutdownTimeout outside 0 to 300 is refused by the whole-number range.
#[test]
fn s5_7_a_shutdown_timeout_outside_zero_to_300_is_refused() {
    for value in ["301", "-1"] {
        let text = format!("[Server]\nBackend = hip\nShutdownTimeout = {value}\n");
        let refusal = server_from_ini(&text, &["hip"])
            .err()
            .unwrap_or_else(|| panic!("ShutdownTimeout = {value} is accepted"));
        assert_eq!(
            refusal.key, "not-whole-number-in-range",
            "ShutdownTimeout = {value}"
        );
        assert_eq!(refusal.values[0], "ShutdownTimeout", "the key is named");
    }
}

/// S5.8: the ShutdownTimeout bounds 0 and 300 are accepted (a day-one guard).
#[test]
fn s5_8_a_shutdown_timeout_at_either_bound_is_accepted() {
    for value in ["0", "300"] {
        let text = format!("[Server]\nBackend = hip\nShutdownTimeout = {value}\n");
        assert!(
            server_from_ini(&text, &["hip"]).is_ok(),
            "ShutdownTimeout = {value} is accepted"
        );
    }
}

/// S5.9: a ShutdownTimeout that is not a number is refused.
#[test]
fn s5_9_a_shutdown_timeout_that_is_not_a_number_is_refused() {
    let text = "[Server]\nBackend = hip\nShutdownTimeout = soon\n";
    assert!(
        server_from_ini(text, &["hip"]).is_err(),
        "ShutdownTimeout = soon"
    );
}

/// S5.10: with two backend packages installed, a server profile with no Backend is refused,
/// and the refusal names the installed ones.
#[test]
fn s5_10_a_missing_backend_with_two_installed_is_refused() {
    let refusal = server_from_ini("[Server]\nParallel = 2\n", &["hip", "cuda"])
        .expect_err("no Backend with two packages installed");
    assert_eq!(refusal.key, "strata-backend-unset");
    assert_eq!(refusal.values, vec!["hip".to_string(), "cuda".to_string()]);
}

/// S5.11: a Backend other than hip or cuda is refused with the set named.
#[test]
fn s5_11_a_backend_other_than_hip_or_cuda_is_refused() {
    let refusal =
        server_from_ini("[Server]\nBackend = rocm\n", &["hip"]).expect_err("Backend = rocm");
    assert_eq!(refusal.key, "not-one-of");
    assert_eq!(refusal.values[0], "Backend");
    assert_eq!(refusal.values[1], "rocm");
}

/// S5.12: a Backend whose package is not installed is refused, and the refusal names it.
#[test]
fn s5_12_a_backend_not_installed_is_refused_by_name() {
    let refusal =
        server_from_ini("[Server]\nBackend = cuda\n", &["hip"]).expect_err("cuda is not installed");
    assert_eq!(refusal.key, "strata-backend-not-installed");
    assert_eq!(refusal.values, vec!["cuda".to_string()]);
}

/// S5.13: with one backend installed and no Backend key, that one is taken (a day-one guard).
#[test]
fn s5_13_a_missing_backend_with_one_installed_is_accepted() {
    assert!(server_from_ini("[Server]\nParallel = 2\n", &["cuda"]).is_ok());
}

/// S5.14: AnswerRoom and ReasoningCloseRetry take on or off only.
#[test]
fn s5_14_answer_room_and_reasoning_close_retry_take_on_or_off() {
    for key in ["AnswerRoom", "ReasoningCloseRetry"] {
        let text = format!("[Server]\nBackend = hip\n{key} = maybe\n");
        let refusal = server_from_ini(&text, &["hip"])
            .err()
            .unwrap_or_else(|| panic!("{key} = maybe is accepted"));
        assert_eq!(refusal.key, "not-one-of", "{key}");
        assert_eq!(refusal.values[1], "maybe", "{key}");
    }
}

/// S5.15: split-engine other than off is refused: the first milestone's manager cannot run it.
#[test]
fn s5_15_split_engine_auto_or_on_is_refused_as_off_only() {
    for value in ["auto", "on"] {
        let refusal = check_shadow_value("split-engine", value)
            .err()
            .unwrap_or_else(|| panic!("split-engine = {value} is accepted"));
        assert_eq!(refusal.key, "strata-split-engine-off-only");
        assert_eq!(refusal.values, vec![value.to_string()]);
    }
}

/// S5.16: split-engine off is accepted (a day-one guard).
#[test]
fn s5_16_split_engine_off_is_accepted() {
    assert!(check_shadow_value("split-engine", "off").is_ok());
}

/// S5.17: vision takes off, cpu or gpu; anything else is refused by the word set.
#[test]
fn s5_17_vision_outside_off_cpu_gpu_is_refused() {
    let refusal = check_shadow_value("vision", "yes").expect_err("vision = yes");
    assert_eq!(refusal.key, "not-one-of");
    assert_eq!(refusal.values[1], "yes");
}

/// S5.18: mmap-experts takes true or false only.
#[test]
fn s5_18_mmap_experts_outside_true_false_is_refused() {
    let refusal = check_shadow_value("mmap-experts", "yes").expect_err("mmap-experts = yes");
    assert_eq!(refusal.key, "not-one-of");
}

/// S5.19: a shape outside default, q4_lite, hy4 and inkling2 is refused by the word set.
#[test]
fn s5_19_a_shape_outside_the_four_is_refused() {
    let refusal = check_model_value("shape", "q5_lite").expect_err("shape = q5_lite");
    assert_eq!(refusal.key, "not-one-of");
    assert_eq!(refusal.values[1], "q5_lite");
}

/// S5.20: a whole-number key outside its range is refused with the range (top-k is 1 to 64).
#[test]
fn s5_20_a_whole_number_outside_its_range_is_refused() {
    let refusal = check_model_value("top-k", "65").expect_err("top-k = 65");
    assert_eq!(refusal.key, "not-whole-number-in-range");
    assert_eq!(refusal.values[0], "top-k");
}

/// S5.21: a number key that is not a number is refused (temperature).
#[test]
fn s5_21_a_number_key_that_is_not_one_is_refused() {
    let refusal = check_model_value("temperature", "hot").expect_err("temperature = hot");
    assert_eq!(refusal.key, "not-a-number");
}

/// S5.22: spec-min-p outside 0 to 1 is refused by the share range.
#[test]
fn s5_22_a_probability_outside_zero_to_one_is_refused() {
    let refusal = check_model_value("spec-min-p", "1.5")
        .err()
        .unwrap_or_else(|| panic!("spec-min-p = 1.5 is accepted"));
    assert_eq!(refusal.key, "share-out-of-range", "spec-min-p");
}

/// S5.23: gpu is a comma list of card indices; anything else is refused with the value.
#[test]
fn s5_23_a_gpu_list_that_is_not_indices_is_refused() {
    let refusal = check_shadow_value("gpu", "0,x").expect_err("gpu = 0,x");
    assert_eq!(refusal.key, "strata-gpu-list");
    assert_eq!(refusal.values, vec!["0,x".to_string()]);
}

/// S5.24: an expert-profile-save path that is relative, climbs with `..`, or leaves both folders is
/// refused at the save (strata-write-path).
#[test]
fn s5_24_a_write_path_outside_the_two_folders_is_refused() {
    let folders = [Path::new("/var/lib/models"), Path::new("/var/lib/state")];
    for value in [
        "saved.ini",
        "/var/lib/models/../etc/saved.ini",
        "/etc/saved.ini",
    ] {
        let refusal = check_write_path("expert-profile-save", value, &folders)
            .err()
            .unwrap_or_else(|| panic!("the write path `{value}` is accepted"));
        assert_eq!(refusal.key, "strata-write-path", "{value}");
        assert_eq!(
            refusal.values,
            vec!["expert-profile-save".to_string(), value.to_string()]
        );
    }
}

/// S5.25: an absolute write path under a folder of the node is accepted (a day-one guard).
/// Unix only: the path is not absolute on Windows.
#[cfg(unix)]
#[test]
fn s5_25_a_write_path_under_a_node_folder_is_accepted() {
    let folders = [Path::new("/var/lib/models"), Path::new("/var/lib/state")];
    assert!(check_write_path(
        "expert-profile-save",
        "/var/lib/models/swift/saved.ini",
        &folders
    )
    .is_ok());
}

/// S5.26: two Shadows switched on in one instance profile are refused (strata-one-model).
#[test]
fn s5_26_two_switched_on_shadows_are_refused() {
    let refusal = check_one_model(2).expect_err("two Shadows on one Strata instance are refused");
    assert_eq!(refusal.key, "strata-one-model");
}

/// S5.27: no Shadow or one Shadow switched on is accepted (a day-one guard).
#[test]
fn s5_27_no_shadow_or_one_is_accepted() {
    assert!(check_one_model(0).is_ok());
    assert!(check_one_model(1).is_ok());
}

/// S5.28: a Bind that resolves to two addresses is refused for Strata (strata-one-address).
#[test]
fn s5_28_a_bind_resolving_to_two_literals_is_refused() {
    let machine = vec![Interface {
        name: "eno1".to_string(),
        addrs: vec![v4(192, 168, 1, 10), v4(10, 0, 0, 5)],
    }];
    let refusal = check_one_address("eno1", &machine)
        .expect_err("a Bind of two addresses is refused for Strata");
    assert_eq!(refusal.key, "strata-one-address");
}

/// S5.29: the wildcard and a Bind of one address are accepted (a day-one guard).
#[test]
fn s5_29_the_wildcard_and_one_address_are_accepted() {
    let one = vec![Interface {
        name: "eno1".to_string(),
        addrs: vec![v4(192, 168, 1, 10)],
    }];
    assert!(check_one_address("all", &one).is_ok(), "the wildcard");
    assert!(check_one_address("eno1", &one).is_ok(), "one address");
}

/// S5.30: the render's exe is the engine of the backend's install (`<install>/hip/engine/strata`).
#[test]
fn s5_30_the_render_runs_the_backend_engine() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let json = json_of(&swift_render(root.path(), &install));
    assert_eq!(json["exe"], rendered(&install.join("hip/engine/strata")));
}

/// S5.31: the render's cwd is the terminal's version folder, not the `current` link.
#[cfg(unix)]
#[test]
fn s5_31_the_render_cwd_is_the_terminal_version_folder() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let json = json_of(&swift_render(root.path(), &install));
    let expected = std::fs::canonicalize(install.join("hip/terminal/0.1.80")).expect("0.1.80");
    assert_eq!(json["cwd"], serde_json::json!(expected.to_string_lossy()));
}

/// S5.32: on hip, lib_dirs is written and empty.
#[test]
fn s5_32_lib_dirs_is_empty_on_hip() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let json = json_of(&swift_render(root.path(), &install));
    assert_eq!(json["lib_dirs"], serde_json::json!([]));
}

/// S5.33: on cuda, lib_dirs names the backend's engine folder (cuBLAS has no RUNPATH).
#[test]
fn s5_33_lib_dirs_names_the_engine_folder_on_cuda() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "cuda");
    let text = render_with(
        root.path(),
        &install,
        "[Server]\nBackend = cuda\n",
        &["cuda"],
        &swift_profile(),
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the cuda render");
    assert_eq!(
        json_of(&text)["lib_dirs"],
        serde_json::json!([rendered(&install.join("cuda/engine"))]),
    );
}

/// S5.34: the Shadow's and model's flags go into args, in strata-start's flag order.
#[test]
fn s5_34_the_flags_go_into_args_in_the_engine_order() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let json = json_of(&swift_render(root.path(), &install));
    assert_eq!(
        json["args"],
        serde_json::json!([
            "--pack",
            "/models/swift/pack",
            "--native",
            "/models/swift/swift.gguf",
            "--expert-cache",
            "auto",
            "--prefill",
            "2048",
            "--max-context",
            "262144",
            "--kv",
            "int8"
        ]),
    );
}

/// S5.35: the extra flags follow the FLAGS, in the live config's order; mmap-experts is a bare flag.
/// Amended by the spec/prefill check: `spec` needs a `prefill`, so the Shadow sets one (it sits
/// between `--expert-profile` and `--spec`).
#[test]
fn s5_35_the_extra_flags_follow_in_their_order() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let profile = map(&[
        ("pack", "/models/swift/pack"),
        ("native", "/models/swift/swift.gguf"),
        ("ple-gguf", "/models/swift/ple.gguf"),
        ("expert-profile", "/models/swift/experts.json"),
        ("native-dense-gguf", "/models/swift/dense.gguf"),
        ("spec", "4"),
        ("spec-min-p", "0.5"),
    ]);
    let shadow = map(&[
        ("gpu", "0,1"),
        ("vram-reserve-mib", "700"),
        ("conversation-cache-mib", "12288"),
        ("conversation-cache-slots", "4"),
        ("prefill", "2048"),
        ("mmap-experts", "true"),
        ("adapt-every", "8"),
        ("adapt-swaps", "2"),
    ]);
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &shadow,
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(
        json_of(&text)["args"],
        serde_json::json!([
            "--pack",
            "/models/swift/pack",
            "--native",
            "/models/swift/swift.gguf",
            "--ple-gguf",
            "/models/swift/ple.gguf",
            "--expert-profile",
            "/models/swift/experts.json",
            "--prefill",
            "2048",
            "--spec",
            "4",
            "--spec-min-p",
            "0.5",
            "--native-dense-gguf",
            "/models/swift/dense.gguf",
            "--vram-reserve-mib",
            "700",
            "--conversation-cache-mib",
            "12288",
            "--conversation-cache-slots",
            "4",
            "--mmap-experts",
            "--adapt-every",
            "8",
            "--adapt-swaps",
            "2"
        ]),
    );
}

/// S5.36: a vision of cpu or gpu becomes the `vision` object (mmproj, and the native model), and
/// `--vision` comes last in args.
#[test]
fn s5_36_vision_on_becomes_the_vision_object_and_the_last_flag() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut shadow = swift_shadow();
    shadow.insert("vision".to_string(), "cpu".to_string());
    let mut profile = swift_profile();
    profile.insert(
        "mmproj".to_string(),
        "/models/swift/mmproj.gguf".to_string(),
    );
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &shadow,
        "swift-profile",
    )
    .expect("the render");
    let json = json_of(&text);
    assert_eq!(
        json["vision"]["mmproj"],
        serde_json::json!("/models/swift/mmproj.gguf")
    );
    assert_eq!(
        json["vision"]["model"],
        serde_json::json!("/models/swift/swift.gguf")
    );
    assert_eq!(
        json["args"].as_array().and_then(|a| a.last()),
        Some(&serde_json::json!("--vision"))
    );
}

/// S5.37: vision on with no mmproj is refused at the render (strata-model-key-missing).
#[test]
fn s5_37_vision_on_without_an_mmproj_is_refused_at_the_render() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut shadow = swift_shadow();
    shadow.insert("vision".to_string(), "gpu".to_string());
    let refusal = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &swift_profile(),
        &shadow,
        "swift-profile",
    )
    .expect_err("vision needs an mmproj");
    assert_eq!(refusal.key, "strata-model-key-missing");
    assert_eq!(refusal.values, vec!["mmproj".to_string()]);
}

/// S5.38: a model with no pack is refused at the render (strata-model-key-missing).
#[test]
fn s5_38_a_model_with_no_pack_is_refused_at_the_render() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut profile = swift_profile();
    profile.remove("pack");
    let refusal = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect_err("a pack is required");
    assert_eq!(refusal.key, "strata-model-key-missing");
    assert_eq!(refusal.values, vec!["pack".to_string()]);
}

/// S5.39: a model without a tokenizer key takes `<pack>/tokenizer`.
#[test]
fn s5_39_the_tokenizer_defaults_to_the_pack_tokenizer() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let json = json_of(&swift_render(root.path(), &install));
    assert_eq!(
        json["tokenizer"],
        serde_json::json!(Path::new("/models/swift/pack")
            .join("tokenizer")
            .to_string_lossy())
    );
}

/// S5.40: a shape names its own engine under `shapes/<shape>/engine/<package>/strata`.
#[test]
fn s5_40_a_shape_renders_its_own_engine() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut profile = swift_profile();
    profile.insert("shape".to_string(), "q4_lite".to_string());
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    let expected =
        install.join("hip/shapes/q4_lite/engine/0.1.80-linux-x86_64-hip-framework/strata");
    assert_eq!(json_of(&text)["exe"], rendered(&expected));
}

/// S5.41: a shape with no engine in the install is refused at the render (strata-shape-engine).
#[test]
fn s5_41_a_shape_with_no_engine_is_refused_at_the_render() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut profile = swift_profile();
    profile.insert("shape".to_string(), "hy4".to_string());
    let refusal = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect_err("shape hy4 has no engine in this install");
    assert_eq!(refusal.key, "strata-shape-engine");
    assert_eq!(refusal.values, vec!["hy4".to_string(), "hip".to_string()]);
}

/// Adds a shape engine folder holding `files` (empty files) to the install and renders the Swift
/// fixture with that shape.
fn shape_render(
    shape: &str,
    files: &[&str],
) -> (
    PathBuf,
    Result<String, crate::checks::Refusal>,
    tempfile::TempDir,
) {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let folder = install
        .join("hip/shapes")
        .join(shape)
        .join("engine/0.1.83-linux-x86_64-hip-framework");
    std::fs::create_dir_all(&folder).expect("shape engine folder");
    for file in files {
        std::fs::write(folder.join(file), "").expect("shape file");
    }
    // hy4 and inkling2 take only their own keys (SH2a): no pack, no Swift shadow.
    let own = matches!(shape, "hy4" | "inkling2");
    let mut profile = if own {
        map(&[("native", "/models/n.strata"), ("tokenizer", "/models/tok")])
    } else {
        swift_profile()
    };
    profile.insert("shape".to_string(), shape.to_string());
    let shadow = if own { BTreeMap::new() } else { swift_shadow() };
    let out = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &shadow,
        "swift-profile",
    );
    (folder, out, root)
}

/// SH1.1: the hy4 shape's engine is named `strata-hy4`; the render runs it.
#[test]
fn sh1_1_the_hy4_shape_renders_its_strata_hy4_engine() {
    let (folder, out, _root) = shape_render("hy4", &["strata-hy4", "libamdhip64.so.7"]);
    let text = out.expect("the hy4 shape is accepted");
    assert_eq!(json_of(&text)["exe"], rendered(&folder.join("strata-hy4")));
}

/// SH1.2: the inkling2 shape's engine is named `strata-inkling`; the render runs it.
#[test]
fn sh1_2_the_inkling2_shape_renders_its_strata_inkling_engine() {
    let (folder, out, _root) = shape_render(
        "inkling2",
        &["strata-inkling", "strata-vision", "strata-vision-hip"],
    );
    let text = out.expect("the inkling2 shape is accepted");
    assert_eq!(
        json_of(&text)["exe"],
        rendered(&folder.join("strata-inkling"))
    );
}

/// SH1.3: a shape folder holding only helper files (no engine) is still refused.
#[test]
fn sh1_3_an_inkling2_folder_with_no_engine_is_refused() {
    let (_folder, out, _root) =
        shape_render("inkling2", &["strata-vision", "engine-component.json"]);
    let refusal = out.expect_err("no engine in the inkling2 folder");
    assert_eq!(refusal.key, "strata-shape-engine");
    assert_eq!(
        refusal.values,
        vec!["inkling2".to_string(), "hip".to_string()]
    );
}

/// SH1.6: a hy4 folder holding only a file named `strata` is refused: the hy4 engine is `strata-hy4`.
#[test]
fn sh1_6_a_hy4_folder_with_only_a_file_named_strata_is_refused() {
    let (_folder, out, _root) = shape_render("hy4", &["strata"]);
    let refusal = out.expect_err("hy4 has no strata-hy4 engine");
    assert_eq!(refusal.key, "strata-shape-engine");
    assert_eq!(refusal.values, vec!["hy4".to_string(), "hip".to_string()]);
}

/// SH1.4: q4_lite's folder holds `strata` beside `strata-q4-lite` and the vision files; the
/// one `strata` is still the engine (unchanged).
#[test]
fn sh1_4_q4_lite_with_strata_beside_its_variants_still_runs_strata() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let folder = install.join("hip/shapes/q4_lite/engine/0.1.80-linux-x86_64-hip-framework");
    for file in ["strata-q4-lite", "strata-vision"] {
        std::fs::write(folder.join(file), "").expect("variant");
    }
    let mut profile = swift_profile();
    profile.insert("shape".to_string(), "q4_lite".to_string());
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(json_of(&text)["exe"], rendered(&folder.join("strata")));
}

/// SH1.5: the default shape still runs the backend's own `engine/strata`.
#[test]
fn sh1_5_the_default_shape_still_runs_the_backend_engine() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let text = swift_render(root.path(), &install);
    assert_eq!(
        json_of(&text)["exe"],
        rendered(&install.join("hip/engine/strata"))
    );
}

/// S5.42: a backend whose folder is missing from the install is refused at the render.
#[test]
fn s5_42_a_render_with_no_backend_folder_is_refused() {
    let root = tempfile::tempdir().expect("tempdir");
    let empty = root.path().join("strata");
    std::fs::create_dir_all(&empty).expect("an empty install");
    let refusal = render_with(
        root.path(),
        &empty,
        SERVER,
        &["hip"],
        &swift_profile(),
        &swift_shadow(),
        "swift-profile",
    )
    .expect_err("no hip folder under the install");
    assert_eq!(refusal.key, "strata-backend-not-installed");
    assert_eq!(refusal.values, vec!["hip".to_string()]);
}

/// S5.43: the sampling keys go into one `sampling` object, in the server's names, in this order,
/// as numbers.
#[test]
fn s5_43_the_sampling_keys_form_one_object_in_order() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut profile = swift_profile();
    for (key, value) in [
        ("repetition-penalty", "1.1"),
        ("presence-penalty", "0.5"),
        ("min-p", "0.05"),
        ("top-k", "20"),
        ("top-p", "0.9"),
        ("temperature", "0.7"),
    ] {
        profile.insert(key.to_string(), value.to_string());
    }
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(
        json_of(&text)["sampling"],
        serde_json::json!({
            "temperature": 0.7,
            "top_p": 0.9,
            "top_k": 20,
            "min_p": 0.05,
            "presence_penalty": 0.5,
            "repetition_penalty": 1.1
        }),
    );
    position_order(
        &text,
        &[
            "temperature",
            "top_p",
            "top_k",
            "min_p",
            "presence_penalty",
            "repetition_penalty",
        ],
    );
}

/// S5.44: no sampling key set means no `sampling` object at all.
#[test]
fn s5_44_no_sampling_key_means_no_sampling_object() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let json = json_of(&swift_render(root.path(), &install));
    assert!(
        json.get("sampling").is_none(),
        "no sampling object without keys"
    );
}

/// S5.45: reasoning-effort is a top-level string.
#[test]
fn s5_45_reasoning_effort_is_a_top_level_string() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut profile = swift_profile();
    profile.insert("reasoning-effort".to_string(), "high".to_string());
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(
        json_of(&text)["reasoning_effort"],
        serde_json::json!("high")
    );
}

/// S5.46: model_name is the Shadow's display-name when it has one.
#[test]
fn s5_46_model_name_is_the_shadow_display_name() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut profile = swift_profile();
    profile.insert("display-name".to_string(), "Profile name".to_string());
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(json_of(&text)["model_name"], serde_json::json!("Swift 27B"));
}

/// S5.47: with no Shadow display-name, model_name is the original's display-name.
#[test]
fn s5_47_model_name_falls_back_to_the_original_display_name() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut profile = swift_profile();
    profile.insert("display-name".to_string(), "Profile name".to_string());
    let mut shadow = swift_shadow();
    shadow.remove("display-name");
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &shadow,
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(
        json_of(&text)["model_name"],
        serde_json::json!("Profile name")
    );
}

/// S5.48: with neither display-name, model_name is the original's id.
#[test]
fn s5_48_model_name_falls_back_to_the_original_id() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut shadow = swift_shadow();
    shadow.remove("display-name");
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &swift_profile(),
        &shadow,
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(
        json_of(&text)["model_name"],
        serde_json::json!("swift-profile")
    );
}

/// S5.49: the Swift render holds exactly the run config's keys the fixture fills (lib_dirs,
/// split_engine and open_browser always; the rest only when set).
#[test]
fn s5_49_the_render_holds_exactly_the_fixture_keys() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let json = json_of(&swift_render(root.path(), &install));
    let mut keys: Vec<&str> = json
        .as_object()
        .expect("a JSON object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    let mut expected = [
        "arch",
        "args",
        "backend",
        "cwd",
        "exe",
        "gpu",
        "gpus_asked",
        "host",
        "lib_dirs",
        "layer_split",
        "log",
        "model_name",
        "open_browser",
        "parallel",
        "port",
        "split_engine",
        "tokenizer",
    ];
    expected.sort();
    assert_eq!(keys, expected);
}

/// S5.50: the keys are written in the live run config's fixed order, ending port, backend, host,
/// open_browser.
#[test]
fn s5_50_the_render_writes_its_keys_in_the_fixed_order() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let text = swift_render(root.path(), &install);
    position_order(
        &text,
        &[
            "exe",
            "args",
            "cwd",
            "tokenizer",
            "lib_dirs",
            "arch",
            "gpu",
            "gpus_asked",
            "layer_split",
            "parallel",
            "split_engine",
            "model_name",
            "log",
            "port",
            "backend",
            "host",
            "open_browser",
        ],
    );
}

/// S5.51: the placement values are carried into the run config, split_engine off and
/// open_browser false always.
#[test]
fn s5_51_the_placement_values_are_carried_and_the_fixed_ones_written() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let json = json_of(&swift_render(root.path(), &install));
    assert_eq!(json["gpu"], serde_json::json!([0, 1]));
    assert_eq!(json["gpus_asked"], serde_json::json!(true));
    assert_eq!(json["layer_split"], serde_json::json!("22"));
    assert_eq!(json["parallel"], serde_json::json!(2));
    assert_eq!(json["split_engine"], serde_json::json!("off"));
    assert_eq!(json["open_browser"], serde_json::json!(false));
    assert_eq!(json["arch"], serde_json::json!("qwen4exp_q4_lite"));
}

/// S5.52: AnswerRoom = off is written as answer_room false.
#[test]
fn s5_52_answer_room_off_is_written_as_false() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let text = render_with(
        root.path(),
        &install,
        "[Server]\nBackend = hip\nAnswerRoom = off\n",
        &["hip"],
        &swift_profile(),
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(json_of(&text)["answer_room"], serde_json::json!(false));
}

/// S5.53: ReasoningCloseRetry = on is written as reasoning_close_retry true.
#[test]
fn s5_53_reasoning_close_retry_on_is_written_as_true() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let text = render_with(
        root.path(),
        &install,
        "[Server]\nBackend = hip\nReasoningCloseRetry = on\n",
        &["hip"],
        &swift_profile(),
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(
        json_of(&text)["reasoning_close_retry"],
        serde_json::json!(true)
    );
}

/// S5.54: the server's default switches (AnswerRoom on, ReasoningCloseRetry off) are not written.
#[test]
fn s5_54_the_default_switches_are_not_written() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let text = render_with(
        root.path(),
        &install,
        "[Server]\nBackend = hip\nAnswerRoom = on\nReasoningCloseRetry = off\n",
        &["hip"],
        &swift_profile(),
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    let json = json_of(&text);
    assert!(
        json.get("answer_room").is_none(),
        "answer_room left out at its default"
    );
    assert!(
        json.get("reasoning_close_retry").is_none(),
        "reasoning_close_retry left out at its default"
    );
}

/// S5.55: AllowedHosts becomes the allowed_hosts list, split at its commas.
#[test]
fn s5_55_allowed_hosts_becomes_the_list() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let text = render_with(
        root.path(),
        &install,
        "[Server]\nBackend = hip\nAllowedHosts = a.lan, b.lan\n",
        &["hip"],
        &swift_profile(),
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(
        json_of(&text)["allowed_hosts"],
        serde_json::json!(["a.lan", "b.lan"])
    );
}

/// S5.56: replicas is written as a number.
#[test]
fn s5_56_replicas_is_written_as_a_number() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut shadow = swift_shadow();
    shadow.insert("replicas".to_string(), "2".to_string());
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &swift_profile(),
        &shadow,
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(json_of(&text)["replicas"], serde_json::json!(2));
}

/// S5.57: an expert-profile-save whose parent is a symlink out of the node's folders is refused at
/// the render (strata-write-path): the save check alone does not stop a planted link.
#[cfg(unix)]
#[test]
fn s5_57_a_planted_symlink_in_the_write_path_is_refused_at_the_render() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let models = root.path().join("models");
    let outside = root.path().join("outside");
    std::fs::create_dir_all(&models).expect("models");
    std::fs::create_dir_all(&outside).expect("outside");
    std::os::unix::fs::symlink(&outside, models.join("link")).expect("the planted link");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile-save".to_string(),
        models.join("link/saved.ini").to_string_lossy().into_owned(),
    );
    let refusal = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect_err("a link out of the models folder is refused");
    assert_eq!(refusal.key, "strata-write-path");
}

/// S5.58: the render holds no api_key, no env and no shutdown key, whatever the profiles say.
#[test]
fn s5_58_the_render_holds_no_api_key_env_or_shutdown_timeout() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let text = swift_render(root.path(), &install);
    for key in ["api_key", "env", "shutdown"] {
        assert!(!text.contains(key), "no `{key}` in {text}");
    }
}

/// S5.59: a negative temperature is refused with the sampling range key, the key and value named.
#[test]
fn s5_59_a_negative_temperature_is_refused() {
    let refusal = check_model_value("temperature", "-1").expect_err("temperature = -1 is accepted");
    assert_eq!(refusal.key, "strata-sampling-out-of-range");
    assert_eq!(
        refusal.values,
        vec!["temperature".to_string(), "-1".to_string()]
    );
}

/// S5.60: a negative presence-penalty is refused with the sampling range key.
#[test]
fn s5_60_a_negative_presence_penalty_is_refused() {
    let refusal =
        check_model_value("presence-penalty", "-1").expect_err("presence-penalty = -1 is accepted");
    assert_eq!(refusal.key, "strata-sampling-out-of-range");
    assert_eq!(
        refusal.values,
        vec!["presence-penalty".to_string(), "-1".to_string()]
    );
}

/// S5.61: a repetition-penalty of zero is refused (it must be above zero).
#[test]
fn s5_61_a_zero_repetition_penalty_is_refused() {
    let refusal = check_model_value("repetition-penalty", "0")
        .expect_err("repetition-penalty = 0 is accepted");
    assert_eq!(refusal.key, "strata-sampling-out-of-range");
    assert_eq!(
        refusal.values,
        vec!["repetition-penalty".to_string(), "0".to_string()]
    );
}

/// S5.62: the boundary values the sampling ranges allow are accepted (a day-one guard).
#[test]
fn s5_62_the_sampling_boundaries_are_accepted() {
    assert!(check_model_value("temperature", "0").is_ok());
    assert!(check_model_value("presence-penalty", "0").is_ok());
    assert!(check_model_value("repetition-penalty", "0.5").is_ok());
}

/// S5.63: the sampling range keys top-p and min-p outside their range are refused with their own
/// key, and top-p of zero too (its range is 0 < top_p <= 1).
#[test]
fn s5_63_top_p_and_min_p_outside_their_range_are_refused_as_sampling() {
    for (key, value) in [("top-p", "1.5"), ("top-p", "0"), ("min-p", "1.5")] {
        let refusal = check_model_value(key, value)
            .err()
            .unwrap_or_else(|| panic!("{key} = {value} is accepted"));
        assert_eq!(
            refusal.key, "strata-sampling-out-of-range",
            "{key} = {value}"
        );
        assert_eq!(refusal.values, vec![key.to_string(), value.to_string()]);
    }
}

/// S5.64: a shape the closed word set does not hold is refused at the render, not written.
#[test]
fn s5_64_a_render_with_an_unknown_shape_is_refused() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut profile = swift_profile();
    profile.insert("shape".to_string(), "../x".to_string());
    let refusal = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect_err("shape ../x is refused at the render");
    assert_eq!(refusal.key, "not-one-of");
    assert_eq!(refusal.values[1], "../x");
}

/// S5.65: a vision the closed word set does not hold is refused at the render, not written.
#[test]
fn s5_65_a_render_with_an_unknown_vision_is_refused() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut shadow = swift_shadow();
    shadow.insert("vision".to_string(), "bogus".to_string());
    let refusal = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &swift_profile(),
        &shadow,
        "swift-profile",
    )
    .expect_err("vision bogus is refused at the render");
    assert_eq!(refusal.key, "not-one-of");
    assert_eq!(refusal.values[1], "bogus");
}

/// S5.66: an expert-profile-save whose final component is a symlink to a file elsewhere is refused
/// at the render (strata-write-path).
#[cfg(unix)]
#[test]
fn s5_66_a_planted_file_link_at_the_write_path_is_refused_at_the_render() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let models = root.path().join("models");
    let outside = root.path().join("outside.ini");
    std::fs::create_dir_all(&models).expect("models");
    std::fs::write(&outside, "").expect("the file elsewhere");
    std::os::unix::fs::symlink(&outside, models.join("saved.ini")).expect("the planted link");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile-save".to_string(),
        models.join("saved.ini").to_string_lossy().into_owned(),
    );
    let refusal = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect_err("a file link at the write path is refused");
    assert_eq!(refusal.key, "strata-write-path");
}

/// S5.67: an existing expert-profile-save that is a symlink to a file elsewhere is refused at the
/// save, before any render.
#[cfg(unix)]
#[test]
fn s5_67_a_planted_file_link_is_refused_at_the_save() {
    let root = tempfile::tempdir().expect("tempdir");
    let models = root.path().join("models");
    let outside = root.path().join("outside.ini");
    std::fs::create_dir_all(&models).expect("models");
    std::fs::write(&outside, "").expect("the file elsewhere");
    let link = models.join("saved.ini");
    std::os::unix::fs::symlink(&outside, &link).expect("the planted link");
    let value = link.to_string_lossy().into_owned();
    let refusal = check_write_path("expert-profile-save", &value, &[models.as_path()])
        .expect_err("a file link at the save is refused");
    assert_eq!(refusal.key, "strata-write-path");
}

/// S5.68: an expert-profile-save whose parent folder does not exist is refused at the render.
#[test]
fn s5_68_a_write_path_with_a_missing_parent_is_refused_at_the_render() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let models = root.path().join("models");
    std::fs::create_dir_all(&models).expect("models");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile-save".to_string(),
        models.join("nope/saved.ini").to_string_lossy().into_owned(),
    );
    let refusal = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &swift_shadow(),
        "swift-profile",
    )
    .expect_err("a missing parent is refused");
    assert_eq!(refusal.key, "strata-write-path");
}

/// S5.69: Parallel = 0 is refused (a whole number of at least 1).
#[test]
fn s5_69_parallel_zero_is_refused() {
    let refusal = server_from_ini("[Server]\nBackend = hip\nParallel = 0\n", &["hip"])
        .expect_err("Parallel = 0");
    assert_eq!(refusal.key, "not-whole-number-in-range");
    assert_eq!(refusal.values[0], "Parallel");
}

/// S5.70: replicas = 0 is refused (a whole number of at least 1).
#[test]
fn s5_70_replicas_zero_is_refused() {
    let refusal = check_shadow_value("replicas", "0").expect_err("replicas = 0");
    assert_eq!(refusal.key, "not-whole-number-in-range");
}

/// S5.71: a JSON-special character (quote, backslash, a control character) in the display name,
/// a pack path and an AllowedHosts entry comes back in the render as the same text: the render
/// parses and every value is exact.
#[test]
fn s5_71_json_special_characters_come_back_exact() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let pack = "/models/sw\"ift\\pack";
    let display = "Swift \"27B\" \\ back\u{1}";
    let mut profile = swift_profile();
    profile.insert("pack".to_string(), pack.to_string());
    let mut shadow = swift_shadow();
    shadow.insert("display-name".to_string(), display.to_string());
    let text = render_with(
        root.path(),
        &install,
        "[Server]\nBackend = hip\nAllowedHosts = a\"b.lan\n",
        &["hip"],
        &profile,
        &shadow,
        "swift-profile",
    )
    .expect("the render");
    let json = json_of(&text);
    assert_eq!(json["model_name"], serde_json::json!(display));
    assert_eq!(json["args"][1], serde_json::json!(pack));
    assert_eq!(json["allowed_hosts"], serde_json::json!(["a\"b.lan"]));
}

/// S5.72: `same-as`, the reserved name key a real Shadow entry carries, is accepted at the Shadow
/// level (a day-one guard: the stub accepted every key).
#[test]
fn s5_72_same_as_is_accepted_as_a_shadow_key() {
    assert!(
        check_shadow_key("same-as").is_ok(),
        "same-as is a Shadow key"
    );
}

/// S5.73: a Shadow holding `same-as` renders, and `same-as` is never written into the run config.
#[test]
fn s5_73_a_same_as_in_the_shadow_renders_and_is_not_written() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut shadow = swift_shadow();
    shadow.insert("same-as".to_string(), "swift".to_string());
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &swift_profile(),
        &shadow,
        "swift-profile",
    )
    .expect("a Shadow with same-as renders");
    let json = json_of(&text);
    assert!(
        json.get("same-as").is_none(),
        "no same-as key in the run config"
    );
    assert!(!text.contains("same-as"), "no same-as text in {text}");
}

// ── S6: the serve command line and the readiness of a Strata instance ──
// ARCHITECTURE.md "Strata as the second engine", (3): `run-instance strata` execs `strata serve`,
// `wait-ready` polls `GET /health` and takes the engine as loaded only when it says `loaded: true`.

/// The `[Server]` of a Strata server profile with `ShutdownTimeout` as given.
fn s6_server(shutdown: Option<i32>) -> StrataServer {
    StrataServer {
        backend: "hip".into(),
        shutdown_timeout: shutdown,
        ..Default::default()
    }
}

/// The value the argv gives `flag`, the last occurrence as the engine reads it.
fn s6_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .rev()
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].as_str())
}

/// S6.1: the argv opens with `serve --profile <file>`, the render's file as given, and runs `--offline`.
#[test]
fn s6_1_serve_names_the_profile_and_runs_offline() {
    let profile = Path::new("/etc/strata/run@aaaaaaaa.json");
    let args = serve_args(profile, "127.0.0.1", 23620, &s6_server(None));
    let head: Vec<&str> = args.iter().take(3).map(String::as_str).collect();
    assert_eq!(
        head,
        ["serve", "--profile", "/etc/strata/run@aaaaaaaa.json"],
        "{args:?}"
    );
    assert!(args.iter().any(|a| a == "--offline"), "{args:?}");
}

/// S6.2: an unset `ShutdownTimeout` launches with the default of 30 seconds.
#[test]
fn s6_2_an_unset_shutdown_timeout_is_30_on_the_command_line() {
    let args = serve_args(
        Path::new("/etc/strata/run@aaaaaaaa.json"),
        "127.0.0.1",
        23620,
        &s6_server(None),
    );
    assert_eq!(
        s6_value(&args, "--shutdown-timeout"),
        Some("30"),
        "{args:?}"
    );
}

/// S6.3: a `ShutdownTimeout` of 0 (no drain) reaches the command line as 0, not the default.
#[test]
fn s6_3_a_shutdown_timeout_of_zero_is_passed_as_zero() {
    let args = serve_args(
        Path::new("/etc/strata/run@aaaaaaaa.json"),
        "127.0.0.1",
        23620,
        &s6_server(Some(0)),
    );
    assert_eq!(s6_value(&args, "--shutdown-timeout"), Some("0"), "{args:?}");
}

/// S6.4: the record's address and port are the engine's `--host` and `--port`.
#[test]
fn s6_4_the_record_address_and_port_are_the_host_and_port_flags() {
    let args = serve_args(
        Path::new("/etc/strata/run@aaaaaaaa.json"),
        "127.0.0.1",
        23620,
        &s6_server(None),
    );
    assert_eq!(s6_value(&args, "--host"), Some("127.0.0.1"), "{args:?}");
    assert_eq!(s6_value(&args, "--port"), Some("23620"), "{args:?}");
}

/// S6.5: a `/health` body with `loaded: true` makes the instance ready.
#[test]
fn s6_5_a_loaded_engine_is_ready() {
    assert!(health_is_ready(
        r#"{"status":"ok","loaded":true,"model":"m"}"#
    ));
}

/// S6.6 (guard, green today): a `/health` body with `loaded: false` is not ready.
#[test]
fn s6_6_guard_an_unloaded_engine_is_not_ready() {
    assert!(!health_is_ready(r#"{"status":"ok","loaded":false}"#));
}

/// S6.7 (guard, green today): a body with no `loaded` key, or no JSON at all, is not ready.
#[test]
fn s6_7_guard_a_body_without_loaded_true_is_not_ready() {
    assert!(!health_is_ready(r#"{"status":"ok"}"#));
    assert!(!health_is_ready("ok"));
    assert!(!health_is_ready(""));
}

/// S6.8 (guard, green today): `loaded` as the string "true" is not the JSON `true`, so not ready.
#[test]
fn s6_8_guard_loaded_as_a_string_is_not_ready() {
    assert!(!health_is_ready(r#"{"status":"ok","loaded":"true"}"#));
}

/// S6.12: the argv is `serve --profile <file> --host <h> --port <p> --offline --shutdown-timeout <s>`,
/// in that order, with no `--quiet`.
#[test]
fn s6_12_serve_argv_is_in_the_design_order_with_no_quiet() {
    let args = serve_args(
        Path::new("/run/strata-aaaaaaaa/run@aaaaaaaa.json"),
        "127.0.0.1",
        23620,
        &s6_server(Some(45)),
    );
    let want = [
        "serve",
        "--profile",
        "/run/strata-aaaaaaaa/run@aaaaaaaa.json",
        "--host",
        "127.0.0.1",
        "--port",
        "23620",
        "--offline",
        "--shutdown-timeout",
        "45",
    ];
    assert_eq!(args, want, "the argv, in order");
}

/// S6.17: `Bind = localhost` is one socket on the IPv4 loopback even where the loopback interface
/// carries `::1` too, so it is accepted (not `strata-one-address`).
#[test]
fn s6_17_localhost_alone_is_one_address_on_a_dual_stack_loopback() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let lo = Interface {
        name: "lo".into(),
        addrs: vec![
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
        ],
    };
    assert_eq!(check_one_address("localhost", &[lo]), Ok(()));
}

/// S6.18 (guard, green today): `Bind = localhost` with no interface list is accepted.
#[test]
fn s6_18_guard_localhost_with_no_interface_list_is_accepted() {
    assert_eq!(check_one_address("localhost", &[]), Ok(()));
}

/// S6.20 (guard, green today): `localhost` and a second member are two addresses, so refused.
#[test]
fn s6_20_guard_localhost_with_a_second_member_is_refused() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let lo = Interface {
        name: "lo".into(),
        addrs: vec![
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
        ],
    };
    let eno1 = Interface {
        name: "eno1".into(),
        addrs: vec![IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10))],
    };
    assert_eq!(
        check_one_address("localhost,eno1", &[lo, eno1]).map_err(|r| r.key),
        Err("strata-one-address")
    );
}

/// S6.21: a named interface that resolves to no address is refused by its
/// name (`strata-bind-interface-absent`, the interface as its value), not read as a Bind of
/// no address that passes.
#[test]
fn s6_21_a_named_interface_that_resolves_to_nothing_is_refused_by_name() {
    let refusal =
        check_one_address("eno1", &[]).expect_err("an interface that holds no address is refused");
    assert_eq!(refusal.key, "strata-bind-interface-absent");
    assert_eq!(refusal.values, vec!["eno1".to_string()]);
}

/// S6.22 (guard, green today): a named interface holding one address is accepted.
#[test]
fn s6_22_guard_a_named_interface_holding_one_address_is_accepted() {
    let eno1 = vec![Interface {
        name: "eno1".to_string(),
        addrs: vec![v4(192, 168, 1, 10)],
    }];
    assert_eq!(check_one_address("eno1", &eno1), Ok(()));
}

/// The text of Strata's model profile pool: one `[id]` section per `(id, body)`.
fn pool(sections: &[(&str, &str)]) -> String {
    sections
        .iter()
        .map(|(id, body)| format!("[{id}]\n{body}\n"))
        .collect()
}

const SWIFT_BODY: &str =
    "pack = /models/swift/pack\nnative = /models/swift/swift.gguf\nshape = default\ntop-k = 40\n";

/// S7m1.1: a save that adds a section to Strata's pool is refused (`strata-pool-sections`).
#[test]
fn s7m1_1_a_save_that_adds_a_pool_section_is_refused() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = pool(&[("a1b2c3d4", SWIFT_BODY), ("e5f6a7b8", SWIFT_BODY)]);
    let refusal = models_file(&new, &old).expect_err("a section added by a save is refused");
    assert_eq!(refusal.key, "strata-pool-sections");
}

/// S7m1.2: a save that removes a section from Strata's pool is refused (`strata-pool-sections`).
#[test]
fn s7m1_2_a_save_that_removes_a_pool_section_is_refused() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY), ("e5f6a7b8", SWIFT_BODY)]);
    let new = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let refusal = models_file(&new, &old).expect_err("a section removed by a save is refused");
    assert_eq!(refusal.key, "strata-pool-sections");
}

/// S7m1.3 (guard, green today): a save that changes a section's values within the lists is accepted.
#[test]
fn s7m1_3_guard_a_changed_section_within_the_lists_is_accepted() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = pool(&[("a1b2c3d4", &SWIFT_BODY.replace("top-k = 40", "top-k = 20"))]);
    assert_eq!(models_file(&new, &old), Ok(()));
}

/// S7m1.4: a changed section that names a llama.cpp key (`ctx-size`) is refused by name.
#[test]
fn s7m1_4_a_changed_section_with_a_llama_cpp_key_is_refused() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = pool(&[("a1b2c3d4", &format!("{SWIFT_BODY}ctx-size = 4096\n"))]);
    let refusal = models_file(&new, &old).expect_err("a key outside the list is refused");
    assert_eq!(refusal.key, "model-profile-unknown-key");
    assert_eq!(refusal.values, vec!["ctx-size".to_string()]);
}

/// S7m1.5: a changed section with `top-k` outside 1 to 64 is refused by its value.
#[test]
fn s7m1_5_a_changed_section_with_a_top_k_out_of_range_is_refused() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = pool(&[("a1b2c3d4", &SWIFT_BODY.replace("top-k = 40", "top-k = 99"))]);
    let refusal = models_file(&new, &old).expect_err("a top-k of 99 is refused");
    assert_eq!(refusal.key, "not-whole-number-in-range");
}

/// S7m1.6: a shadow-only key (`gpu`) sent in a pool save is refused as a model profile key.
#[test]
fn s7m1_6_a_shadow_key_in_a_pool_save_is_refused() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = pool(&[("a1b2c3d4", &format!("{SWIFT_BODY}gpu = 0,1\n"))]);
    let refusal = models_file(&new, &old).expect_err("gpu is not a model profile key");
    assert_eq!(refusal.key, "model-profile-unknown-key");
    assert_eq!(refusal.values, vec!["gpu".to_string()]);
}

/// S7m1.7 (guard, green today): an unchanged section is not judged, so a key outside the list in
/// it passes; only the sections a save changes are checked.
#[test]
fn s7m1_7_guard_an_unchanged_hand_edited_section_passes() {
    let hand = format!("{SWIFT_BODY}ctx-size = 4096\n");
    let old = pool(&[("a1b2c3d4", &hand), ("e5f6a7b8", SWIFT_BODY)]);
    let new = pool(&[
        ("a1b2c3d4", &hand),
        ("e5f6a7b8", &SWIFT_BODY.replace("top-k = 40", "top-k = 20")),
    ]);
    assert_eq!(models_file(&new, &old), Ok(()));
}

/// The configuration values of a Shadow entry, key to value.
fn entry(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// S7m1.8: an entry key no Shadow may name is refused by name (`model-profile-unknown-key`).
#[test]
fn s7m1_8_an_entry_with_an_unknown_key_is_refused_by_name() {
    let refusal =
        entry_values(&entry(&[("frobnicate", "1")])).expect_err("a key no Shadow names is refused");
    assert_eq!(refusal.key, "model-profile-unknown-key");
    assert_eq!(refusal.values, vec!["frobnicate".to_string()]);
}

/// S7m1.9: a model profile key sent to an entry is refused as an entry key (`temperature` is not
/// a Shadow key).
#[test]
fn s7m1_9_an_entry_with_a_model_profile_key_is_refused() {
    let refusal = entry_values(&entry(&[("temperature", "0.7")]))
        .expect_err("a model profile key is not an entry key");
    assert_eq!(refusal.key, "model-profile-unknown-key");
}

/// S7m1.10: `same-as` in an entry's values is refused (`model-profile-stay-key`): the save never
/// moves the reserved name key.
#[test]
fn s7m1_10_same_as_in_entry_values_is_refused() {
    let refusal =
        entry_values(&entry(&[("same-as", "swift")])).expect_err("same-as is reserved to the save");
    assert_eq!(refusal.key, "model-profile-stay-key");
}

/// S7m1.11: `enabled` in an entry's values is refused (`model-profile-stay-key`), though it is no
/// Shadow key: the stay-key rule answers first.
#[test]
fn s7m1_11_enabled_in_entry_values_is_refused_as_a_stay_key() {
    let refusal = entry_values(&entry(&[("enabled", "false")]))
        .expect_err("enabled is reserved to the switch");
    assert_eq!(refusal.key, "model-profile-stay-key");
}

/// S7m1.12: an entry's value is judged by its key (`gpu = banana` is not a card list).
#[test]
fn s7m1_12_an_entry_value_is_judged_by_its_key() {
    let refusal =
        entry_values(&entry(&[("gpu", "banana")])).expect_err("a gpu list of names is refused");
    assert_eq!(refusal.key, "strata-gpu-list");
}

/// S7m1.13 (guard, green today): a Shadow with keys and values the lists take is accepted.
#[test]
fn s7m1_13_guard_a_shadow_within_the_lists_is_accepted() {
    let shadow = entry(&[("gpu", "0,1"), ("layer-split", "22"), ("kv", "int8")]);
    assert_eq!(entry_values(&shadow), Ok(()));
}

/// S7m1.14: the two keys the pool and delete refusals name are known to the wire, so a client
/// decodes them (`checks::KEYS`, which `cli.toml` must also carry).
#[test]
fn s7m1_14_the_strata_pool_and_delete_keys_are_known_to_the_wire() {
    for key in [
        "strata-pool-sections",
        "strata-delete-files",
        "strata-pool-line",
    ] {
        assert!(
            Refusal::decode(key).is_some(),
            "{key} is a refusal key of checks::KEYS"
        );
    }
}

/// S7m1.15: a changed section that names one key twice is refused (the parser keeps the last
/// line, so the value checked would be the one the file does not mean first).
#[test]
fn s7m1_15_a_changed_section_with_a_duplicate_key_is_refused() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    // 99 first, the valid 40 last: last-wins reads 40, so only the duplicate can refuse it.
    let new = pool(&[(
        "a1b2c3d4",
        &SWIFT_BODY.replace("top-k = 40", "top-k = 99\ntop-k = 40"),
    )]);
    let refusal =
        models_file(&new, &old).expect_err("a key given twice in a changed section is refused");
    assert_eq!(refusal.key, "strata-pool-line");
    assert_eq!(
        refusal.values,
        vec!["a1b2c3d4".to_string(), "top-k".to_string()]
    );
}

/// S7m1.16: a changed section with a line that is no `key = value` line is refused.
#[test]
fn s7m1_16_a_changed_section_with_a_line_that_is_no_key_line_is_refused() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = pool(&[(
        "a1b2c3d4",
        &SWIFT_BODY.replace("top-k = 40", "top-k = 20\nnot a key line"),
    )]);
    let refusal =
        models_file(&new, &old).expect_err("a line with no `=` in a changed section is refused");
    assert_eq!(refusal.key, "strata-pool-line");
    assert_eq!(refusal.values, vec!["a1b2c3d4".to_string(), String::new()]);
}

/// S7m1.17: a save that changes only the letter case of a section header is not a pool-sections
/// refusal: the header matches in any letter case, and the section's keys are unchanged.
#[test]
fn s7m1_17_a_header_letter_case_change_alone_is_not_a_section_change() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = pool(&[("A1B2C3D4", SWIFT_BODY)]);
    assert_eq!(models_file(&new, &old), Ok(()));
}

/// S7m1.18 (guard, green today): a header with spaces inside its brackets names the same section.
#[test]
fn s7m1_18_guard_a_header_with_inner_spaces_matches_its_section() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = format!("[ a1b2c3d4 ]\n{SWIFT_BODY}\n");
    assert_eq!(models_file(&new, &old), Ok(()));
}

/// S7m1.19 (guard, green today): a reordered key line and a comment-only change leave a section
/// unchanged, so its hand-edited key (`ctx-size`, outside the list) is not judged.
#[test]
fn s7m1_19_guard_reordered_keys_and_a_comment_leave_a_section_unchanged() {
    let hand = format!("{SWIFT_BODY}ctx-size = 4096\n");
    let reordered = format!("ctx-size = 4096\n{SWIFT_BODY}");
    let old = pool(&[("a1b2c3d4", &hand)]);
    let new = pool(&[("a1b2c3d4", &format!("; a note\n{reordered}"))]);
    assert_eq!(models_file(&new, &old), Ok(()));
}

/// S7m1.20: the whole-file check is fail closed: an UNCHANGED section that repeats a key stops the
/// save (`strata-pool-line`, naming the section), though the last value equals the file's.
#[test]
fn s7m1_20_an_unchanged_section_with_a_repeated_key_still_stops_the_save() {
    let old = pool(&[("a1b2c3d4", SWIFT_BODY)]);
    let new = pool(&[(
        "a1b2c3d4",
        &SWIFT_BODY.replace("top-k = 40", "top-k = 99\ntop-k = 40"),
    )]);
    let refusal =
        models_file(&new, &old).expect_err("a repeated key in an unchanged section is refused");
    assert_eq!(refusal.key, "strata-pool-line");
    assert_eq!(
        refusal.values,
        vec!["a1b2c3d4".to_string(), "top-k".to_string()]
    );
}

// ---------------------------------------------------------------------------------------------
// S8a (`ARCHITECTURE.md`, "Import of a `strata.conf`", (9) decision 6 and the S8a slice): the two
// Shadow keys `ple-io` and `expert-profile-learn`, their values, their render and the refusal
// `strata-expert-profile-save-twice`.
// ---------------------------------------------------------------------------------------------

/// The arguments of a render, in order.
fn args_of(text: &str) -> Vec<String> {
    json_of(text)["args"]
        .as_array()
        .expect("args is an array")
        .iter()
        .map(|arg| arg.as_str().expect("an argument is text").to_string())
        .collect()
}

/// The value written after `flag` in a render's args, `None` when the flag is absent.
fn value_after(text: &str, flag: &str) -> Option<String> {
    let args = args_of(text);
    let at = args.iter().position(|arg| arg == flag)?;
    Some(args[at + 1].clone())
}

/// The render of the Swift fixture with `expert-profile-learn = learn`. The state folder exists,
/// as it does on a running instance, so the save path can be checked.
fn render_learn(
    root: &Path,
    profile: &BTreeMap<String, String>,
    shadow_extra: &[(&str, &str)],
) -> Result<String, crate::checks::Refusal> {
    std::fs::create_dir_all(root.join("state")).expect("state folder");
    let install = install_tree(root, "hip");
    let mut shadow = swift_shadow();
    for (key, value) in shadow_extra {
        shadow.insert(key.to_string(), value.to_string());
    }
    render_with(
        root,
        &install,
        SERVER,
        &["hip"],
        profile,
        &shadow,
        "swift-profile",
    )
}

/// The state file the learn writes and reads for the model profile `model`:
/// `state/<id>/expert-profile-<model>.bin`, here `state/`.
fn learn_file_of(root: &Path, model: &str) -> String {
    root.join("state")
        .join(format!("expert-profile-{model}.bin"))
        .to_string_lossy()
        .into_owned()
}

/// [`learn_file_of`] the model profile [`render_learn`] renders.
fn learn_file(root: &Path) -> String {
    learn_file_of(root, "swift-profile")
}

/// S8a.1: a `ple-io` value the engine does not take is refused, and the refusal names the key.
#[test]
fn s8a_1_an_unknown_ple_io_value_is_refused_by_name() {
    let refusal = check_shadow_value("ple-io", "fast").expect_err("ple-io = fast is refused");
    assert_eq!(refusal.key, "not-one-of");
    assert_eq!(refusal.values[0], "ple-io", "the key is named");
}

/// S8a.2: `ple-io` is a Shadow key, and `direct`, `mmap` and `ram` are its values (section (9)'s
/// list of S8a: `ple-io` takes these three).
#[test]
fn s8a_2_ple_io_is_a_shadow_key_taking_direct_mmap_or_ram() {
    assert!(check_shadow_key("ple-io").is_ok(), "ple-io is a Shadow key");
    for value in ["direct", "mmap", "ram"] {
        assert!(
            check_shadow_value("ple-io", value).is_ok(),
            "ple-io = {value} is accepted"
        );
    }
}

/// S8a.3: an `expert-profile-learn` value other than `on` or `off` is refused, naming the key.
#[test]
fn s8a_3_an_expert_profile_learn_value_other_than_on_or_off_is_refused_by_name() {
    for value in ["yes", "true", ""] {
        let refusal = check_shadow_value("expert-profile-learn", value)
            .expect_err("a learn value outside on and off is refused");
        assert_eq!(refusal.key, "not-one-of", "the value `{value}`");
        assert_eq!(
            refusal.values[0], "expert-profile-learn",
            "the key is named"
        );
    }
}

/// S8a.4: `expert-profile-learn` is a Shadow key, and `on` and `off` are its values.
#[test]
fn s8a_4_expert_profile_learn_is_a_shadow_key_taking_on_or_off() {
    assert!(
        check_shadow_key("expert-profile-learn").is_ok(),
        "expert-profile-learn is a Shadow key"
    );
    for value in ["on", "off"] {
        assert!(
            check_shadow_value("expert-profile-learn", value).is_ok(),
            "expert-profile-learn = {value} is accepted"
        );
    }
}

/// S8a.5: learning on with a model profile that also sets `expert-profile-save` is refused at the
/// render, as `strata-expert-profile-save-twice`: two writers of one learnt file.
#[test]
fn s8a_5_learning_on_with_a_model_expert_profile_save_is_refused() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile-save".to_string(),
        root.path()
            .join("state/saved.bin")
            .to_string_lossy()
            .into_owned(),
    );
    let refusal = render_learn(root.path(), &profile, &[("expert-profile-learn", "on")])
        .expect_err("learning on beside a model save is refused");
    assert_eq!(refusal.key, "strata-expert-profile-save-twice");
}

/// S8a.6 (guard): with `expert-profile-learn` unset (off), a model profile's `expert-profile-save`
/// renders as before, so the refusal of S8a.5 applies only when learning is on.
#[test]
fn s8a_6_guard_learning_off_keeps_a_model_expert_profile_save() {
    let root = tempfile::tempdir().expect("tempdir");
    let saved = root
        .path()
        .join("state/saved.bin")
        .to_string_lossy()
        .into_owned();
    let mut profile = swift_profile();
    profile.insert("expert-profile-save".to_string(), saved.clone());
    // No `expert-profile-learn` key: learning is off by default.
    let text = render_learn(root.path(), &profile, &[]).expect("learning off renders");
    assert_eq!(value_after(&text, "--expert-profile-save"), Some(saved));
}

/// S8a.7: `ple-io = direct` renders `--ple-io direct` after `--conversation-cache-slots`.
#[test]
fn s8a_7_ple_io_direct_renders_after_the_conversation_cache_slots() {
    let root = tempfile::tempdir().expect("tempdir");
    let text = render_learn(
        root.path(),
        &swift_profile(),
        &[("conversation-cache-slots", "4"), ("ple-io", "direct")],
    )
    .expect("the render");
    let args = args_of(&text);
    assert!(
        args.ends_with(&[
            "--conversation-cache-slots".to_string(),
            "4".to_string(),
            "--ple-io".to_string(),
            "direct".to_string(),
        ]),
        "the args end with the slots then ple-io: {args:?}"
    );
}

/// S8a.8: learning on with no state file renders the save into the model's state file and
/// keeps the model's `expert-profile` as the seed.
#[test]
fn s8a_8_learning_on_without_a_state_file_saves_there_and_keeps_the_seed() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile".to_string(),
        "/models/swift/seed.bin".to_string(),
    );
    let text =
        render_learn(root.path(), &profile, &[("expert-profile-learn", "on")]).expect("the render");
    assert_eq!(
        value_after(&text, "--expert-profile-save"),
        Some(learn_file(root.path()))
    );
    assert_eq!(
        value_after(&text, "--expert-profile"),
        Some("/models/swift/seed.bin".to_string()),
        "the seed stays while the state file is missing"
    );
}

/// S8a.9: learning on with a regular file at the model's state file passes that file back as
/// `--expert-profile`, in place of the seed.
#[test]
fn s8a_9_learning_on_with_a_state_file_seeds_from_it() {
    let root = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(root.path().join("state")).expect("state folder");
    std::fs::write(learn_file(root.path()), "learnt").expect("the learnt file");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile".to_string(),
        "/models/swift/seed.bin".to_string(),
    );
    let text =
        render_learn(root.path(), &profile, &[("expert-profile-learn", "on")]).expect("the render");
    assert_eq!(
        value_after(&text, "--expert-profile"),
        Some(learn_file(root.path())),
        "the learnt file is the seed"
    );
    assert_eq!(
        value_after(&text, "--expert-profile-save"),
        Some(learn_file(root.path()))
    );
}

/// S8a.10: a symlink at the model's state file is refused at the render (`strata-write-path`),
/// fail closed: the engine writes the learnt file through it as `private-ai`, so a link there would
/// redirect that write. (No `pai` member can plant it: `state/<id>` is under `/var/lib/private-ai`,
/// 0751 `private-ai`; the check is for the path itself.)
#[cfg(unix)]
#[test]
fn s8a_10_learning_on_with_a_symlink_state_file_is_refused() {
    let root = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(root.path().join("state")).expect("state folder");
    let outside = root.path().join("outside.bin");
    std::fs::write(&outside, "elsewhere").expect("the target");
    std::os::unix::fs::symlink(&outside, learn_file(root.path())).expect("the planted link");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile".to_string(),
        "/models/swift/seed.bin".to_string(),
    );
    let refusal = render_learn(root.path(), &profile, &[("expert-profile-learn", "on")])
        .expect_err("a symlink at the learn file is refused");
    assert_eq!(refusal.key, "strata-write-path");
}

/// S8a.12: a directory at the model's state file is not a regular file, so it is no state file:
/// the model's seed stays and the save goes to the learn path. (`check_write_path` refuses only a
/// symlink, a relative path, `..` or a path outside the folders; a directory passes it.)
#[test]
fn s8a_12_learning_on_with_a_directory_at_the_state_file_seeds_from_the_model() {
    let root = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(learn_file(root.path())).expect("a directory at the learn path");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile".to_string(),
        "/models/swift/seed.bin".to_string(),
    );
    let text =
        render_learn(root.path(), &profile, &[("expert-profile-learn", "on")]).expect("the render");
    assert_eq!(
        value_after(&text, "--expert-profile"),
        Some("/models/swift/seed.bin".to_string()),
        "a directory is no state file, the seed stays"
    );
    assert_eq!(
        value_after(&text, "--expert-profile-save"),
        Some(learn_file(root.path()))
    );
}

/// S8a.11: with learning off the state file is ignored: `--expert-profile` is the seed and no
/// save flag is written.
#[test]
fn s8a_11_learning_off_ignores_the_state_file() {
    let root = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(root.path().join("state")).expect("state folder");
    std::fs::write(learn_file(root.path()), "learnt").expect("the learnt file");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile".to_string(),
        "/models/swift/seed.bin".to_string(),
    );
    let text = render_learn(root.path(), &profile, &[("expert-profile-learn", "off")])
        .expect("the render");
    assert_eq!(
        value_after(&text, "--expert-profile"),
        Some("/models/swift/seed.bin".to_string())
    );
    assert_eq!(value_after(&text, "--expert-profile-save"), None);
}

// CM1 (`ARCHITECTURE.md`, "Changing the model of a Shadow"): the learnt expert table is one file
// per model profile in the instance's state folder, not one per instance.

const CM1_A: &str = "0a1b2c3d";
const CM1_B: &str = "4e5f6a7b";

/// A render on one instance (one `root`, so one state folder) of a Shadow of the model profile
/// `model`, learning on, seeded from `/models/swift/seed.bin`.
fn cm1_render(root: &Path, install: &Path, model: &str, served: &str) -> String {
    std::fs::create_dir_all(root.join("state")).expect("state folder");
    let mut profile = swift_profile();
    profile.insert(
        "expert-profile".to_string(),
        "/models/swift/seed.bin".to_string(),
    );
    let mut shadow = swift_shadow();
    shadow.insert("display-name".to_string(), served.to_string());
    shadow.insert("expert-profile-learn".to_string(), "on".to_string());
    render_with(root, install, SERVER, &["hip"], &profile, &shadow, model).expect("the render")
}

/// A render with learning on of a Shadow of the model profile `original_id`, any text.
fn render_learn_as(root: &Path, original_id: &str) -> Result<String, crate::checks::Refusal> {
    std::fs::create_dir_all(root.join("state")).expect("state folder");
    let install = install_tree(root, "hip");
    let mut shadow = swift_shadow();
    shadow.insert("expert-profile-learn".to_string(), "on".to_string());
    render_with(
        root,
        &install,
        SERVER,
        &["hip"],
        &swift_profile(),
        &shadow,
        original_id,
    )
}

#[test]
fn cm1_1_two_models_on_one_instance_learn_into_two_files() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    for model in [CM1_A, CM1_B] {
        let text = cm1_render(root.path(), &install, model, "served");
        assert_eq!(
            value_after(&text, "--expert-profile-save"),
            Some(learn_file_of(root.path(), model)),
            "CM1.1: the save of model {model}"
        );
    }
}

/// The file is named by the model profile, not by the entry: two Shadows of one model, under two
/// served names, learn into one file.
#[test]
fn cm1_2_two_shadows_of_one_model_name_the_same_file() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    for served in ["one", "two"] {
        let text = cm1_render(root.path(), &install, CM1_A, served);
        assert_eq!(
            value_after(&text, "--expert-profile-save"),
            Some(learn_file_of(root.path(), CM1_A)),
            "CM1.2: the save of the Shadow `{served}`"
        );
    }
}

#[test]
fn cm1_3_a_file_learnt_under_one_model_is_not_passed_for_another() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    std::fs::create_dir_all(root.path().join("state")).expect("state folder");
    std::fs::write(learn_file_of(root.path(), CM1_A), "learnt").expect("the learnt file");

    let own = cm1_render(root.path(), &install, CM1_A, "served");
    assert_eq!(
        value_after(&own, "--expert-profile"),
        Some(learn_file_of(root.path(), CM1_A)),
        "CM1.3: the model it was learnt on is seeded from it"
    );
    let other = cm1_render(root.path(), &install, CM1_B, "served");
    assert_eq!(
        value_after(&other, "--expert-profile"),
        Some("/models/swift/seed.bin".to_string()),
        "CM1.3: another model keeps its own seed"
    );
}

/// The one file per instance of an earlier install: whose it is cannot be known.
#[test]
fn cm1_4_the_old_file_per_instance_is_neither_passed_nor_touched() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let old = root.path().join("state").join("expert-profile.bin");
    std::fs::create_dir_all(root.path().join("state")).expect("state folder");
    std::fs::write(&old, "learnt on an unknown model").expect("the old file");

    let text = cm1_render(root.path(), &install, CM1_A, "served");
    let old_text = old.to_string_lossy().into_owned();
    assert!(
        !args_of(&text).contains(&old_text),
        "CM1.4: the old file is named in the args"
    );
    assert_eq!(
        value_after(&text, "--expert-profile"),
        Some("/models/swift/seed.bin".to_string())
    );
    assert_eq!(
        std::fs::read(&old).expect("the old file is still there"),
        b"learnt on an unknown model"
    );
}

/// The id is part of the learnt file's name, which the engine writes: one that climbs out of the
/// state folder is refused.
#[test]
fn cm1_5_a_model_id_that_climbs_out_of_the_state_folder_is_refused() {
    let root = tempfile::tempdir().expect("tempdir");
    let refusal = render_learn_as(root.path(), "x/../../y").expect_err("CM1.5: refused");
    assert_eq!(refusal.key, "strata-write-path");
}

// SD1 (`ARCHITECTURE.md` (10), "The drift read of a Strata row"): `inputs_digest` of the gathered
// inputs. Pure: it reads no file.

#[allow(clippy::too_many_arguments)]
fn digest_with(
    server_text: &str,
    host: &str,
    port: u16,
    original_id: &str,
    profile: &BTreeMap<String, String>,
    shadow: &BTreeMap<String, String>,
    models: &Path,
    state: &Path,
) -> String {
    let server = server_from_ini(server_text, &["hip", "cuda"]).expect("the fixture server");
    inputs_digest(&RunInputs {
        id: "swift",
        server: &server,
        host,
        port,
        original_id,
        profile,
        shadow,
        models,
        install: Path::new("/nonexistent/install"),
        state,
    })
}

fn base_digest() -> String {
    digest_with(
        SERVER,
        "127.0.0.1",
        8581,
        "swift-profile",
        &swift_profile(),
        &swift_shadow(),
        Path::new("/nonexistent/models"),
        Path::new("/nonexistent/state"),
    )
}

#[test]
fn sd1_the_digest_is_a_sha256_hex_and_repeats() {
    let d = base_digest();
    assert_eq!(d.len(), 64, "SD1: a SHA-256 in hex: {d:?}");
    assert!(d
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    assert_eq!(d, base_digest(), "SD1: the same inputs, the same digest");
}

#[test]
fn sd1_a_moved_server_profile_model_profile_or_shadow_key_changes_the_digest() {
    let base = base_digest();
    let m = Path::new("/nonexistent/models");
    let st = Path::new("/nonexistent/state");
    let server = digest_with(
        &SERVER.replace("Parallel = 2", "Parallel = 3"),
        "127.0.0.1",
        8581,
        "swift-profile",
        &swift_profile(),
        &swift_shadow(),
        m,
        st,
    );
    assert_ne!(server, base, "SD1: a server profile key moved");
    let mut profile = swift_profile();
    profile.insert("shape".into(), "other".into());
    let p = digest_with(
        SERVER,
        "127.0.0.1",
        8581,
        "swift-profile",
        &profile,
        &swift_shadow(),
        m,
        st,
    );
    assert_ne!(p, base, "SD1: a model profile key moved");
    let mut shadow = swift_shadow();
    shadow.insert("prefill".into(), "4097".into());
    let s = digest_with(
        SERVER,
        "127.0.0.1",
        8581,
        "swift-profile",
        &swift_profile(),
        &shadow,
        m,
        st,
    );
    assert_ne!(s, base, "SD1: a Shadow key moved");
    let o = digest_with(
        SERVER,
        "127.0.0.1",
        8581,
        "other-profile",
        &swift_profile(),
        &swift_shadow(),
        m,
        st,
    );
    assert_ne!(o, base, "SD1: the original model profile id moved");
}

#[test]
fn sd1_a_moved_port_host_models_folder_or_backend_changes_the_digest() {
    let base = base_digest();
    let m = Path::new("/nonexistent/models");
    let st = Path::new("/nonexistent/state");
    let (pf, sh) = (swift_profile(), swift_shadow());
    let port = digest_with(SERVER, "127.0.0.1", 8582, "swift-profile", &pf, &sh, m, st);
    assert_ne!(port, base, "SD1: the port moved");
    let host = digest_with(SERVER, "0.0.0.0", 8581, "swift-profile", &pf, &sh, m, st);
    assert_ne!(host, base, "SD1: the host moved");
    let models = digest_with(
        SERVER,
        "127.0.0.1",
        8581,
        "swift-profile",
        &pf,
        &sh,
        Path::new("/nonexistent/other"),
        st,
    );
    assert_ne!(models, base, "SD1: the models folder moved");
    let backend = digest_with(
        &SERVER.replace("Backend = hip", "Backend = cuda"),
        "127.0.0.1",
        8581,
        "swift-profile",
        &pf,
        &sh,
        m,
        st,
    );
    assert_ne!(backend, base, "SD1: the backend moved");
}

#[test]
fn sd1_the_insertion_order_of_the_maps_does_not_matter() {
    let forward: Vec<(String, String)> = swift_profile().into_iter().collect();
    let mut profile = BTreeMap::new();
    for (k, v) in forward.iter().rev() {
        profile.insert(k.clone(), v.clone());
    }
    let d = digest_with(
        SERVER,
        "127.0.0.1",
        8581,
        "swift-profile",
        &profile,
        &swift_shadow(),
        Path::new("/nonexistent/models"),
        Path::new("/nonexistent/state"),
    );
    assert_eq!(d, base_digest(), "SD1: same maps, another insertion order");
}

#[test]
fn sd1_a_value_holding_a_newline_cannot_collide_with_two_keys() {
    let m = Path::new("/nonexistent/models");
    let st = Path::new("/nonexistent/state");
    let one = map(&[("a", "x\nb=y")]);
    let two = map(&[("a", "x"), ("b", "y")]);
    let sh = swift_shadow();
    let d1 = digest_with(SERVER, "127.0.0.1", 8581, "p", &one, &sh, m, st);
    let d2 = digest_with(SERVER, "127.0.0.1", 8581, "p", &two, &sh, m, st);
    assert_ne!(d1, d2, "SD1: a newline in a value is not a key separator");
    // A key moved from the model profile to the Shadow is a different input.
    let a = digest_with(SERVER, "127.0.0.1", 8581, "p", &two, &map(&[]), m, st);
    let b = digest_with(
        SERVER,
        "127.0.0.1",
        8581,
        "p",
        &map(&[("a", "x")]),
        &map(&[("b", "y")]),
        m,
        st,
    );
    assert_ne!(a, b, "SD1: the profile and the Shadow maps are kept apart");
}

#[test]
fn sd1_the_digest_reads_no_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("state");
    let models = dir.path().join("models");
    std::fs::create_dir_all(&state).expect("state");
    let (pf, sh) = (swift_profile(), swift_shadow());
    let before = digest_with(SERVER, "127.0.0.1", 8581, "p", &pf, &sh, &models, &state);
    assert_eq!(before.len(), 64, "SD1 control: the digest answered a value");
    std::fs::write(state.join("expert-profile.bin"), b"learnt").expect("learnt file");
    let after = digest_with(SERVER, "127.0.0.1", 8581, "p", &pf, &sh, &models, &state);
    assert_eq!(
        before, after,
        "SD1: the learnt file never enters the digest"
    );
    let elsewhere = dir.path().join("another-state");
    let moved = digest_with(
        SERVER,
        "127.0.0.1",
        8581,
        "p",
        &pf,
        &sh,
        &models,
        &elsewhere,
    );
    assert_eq!(before, moved, "SD1: the state path is excluded");
}

fn server_digest(server: &StrataServer) -> String {
    inputs_digest(&RunInputs {
        id: "swift",
        server,
        host: "127.0.0.1",
        port: 8581,
        original_id: "p",
        profile: &swift_profile(),
        shadow: &swift_shadow(),
        models: Path::new("/nonexistent/models"),
        install: Path::new("/nonexistent/install"),
        state: Path::new("/nonexistent/state"),
    })
}

fn server_base() -> StrataServer {
    StrataServer {
        backend: "hip".into(),
        ..Default::default()
    }
}

#[test]
fn sd1_every_server_field_enters_the_digest() {
    let base = server_digest(&server_base());
    let moved = [
        (
            "allowed_hosts",
            StrataServer {
                allowed_hosts: vec!["a.example".into()],
                ..server_base()
            },
        ),
        (
            "allowed_hosts order or count",
            StrataServer {
                allowed_hosts: vec!["a.example".into(), "b.example".into()],
                ..server_base()
            },
        ),
        (
            "answer_room",
            StrataServer {
                answer_room: Some(true),
                ..server_base()
            },
        ),
        (
            "reasoning_close_retry",
            StrataServer {
                reasoning_close_retry: Some(true),
                ..server_base()
            },
        ),
        (
            "shutdown_timeout",
            StrataServer {
                shutdown_timeout: Some(30),
                ..server_base()
            },
        ),
        (
            "parallel",
            StrataServer {
                parallel: Some(2),
                ..server_base()
            },
        ),
    ];
    for (name, server) in &moved {
        assert_ne!(server_digest(server), base, "SD1: {name} enters the digest");
    }
    let swapped = StrataServer {
        allowed_hosts: vec!["b.example".into(), "a.example".into()],
        ..server_base()
    };
    let ordered = StrataServer {
        allowed_hosts: vec!["a.example".into(), "b.example".into()],
        ..server_base()
    };
    assert_ne!(
        server_digest(&swapped),
        server_digest(&ordered),
        "SD1: the allowed hosts keep their order"
    );
}

#[test]
fn sd1_an_absent_server_value_differs_from_a_present_zero_or_off() {
    let base = server_digest(&server_base());
    for (name, server) in [
        (
            "shutdown_timeout 0",
            StrataServer {
                shutdown_timeout: Some(0),
                ..server_base()
            },
        ),
        (
            "answer_room off",
            StrataServer {
                answer_room: Some(false),
                ..server_base()
            },
        ),
        (
            "reasoning_close_retry off",
            StrataServer {
                reasoning_close_retry: Some(false),
                ..server_base()
            },
        ),
        (
            "parallel 0",
            StrataServer {
                parallel: Some(0),
                ..server_base()
            },
        ),
    ] {
        assert_ne!(
            server_digest(&server),
            base,
            "SD1: {name} is not the same as unset"
        );
    }
}

// ── SP: a configuration `strata serve` cannot start is refused at save ─────────────────────────
// The rule, read from the engine (`/opt/strata/hip/engine/strata`, its strings, since the engine is
// a binary): "strata serve: needs --spec T and --prefill CHUNK (and a fillable --expert-cache; the
// graphed hit path additionally needs --expert-profile P)". Only the first half is a rule this
// layer can state from the keys: `spec` set needs a `prefill`. The cache and the profile parts are
// not confirmed from a source, so they are not pinned.

fn with(base: BTreeMap<String, String>, pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut out = base;
    out.extend(map(pairs));
    out
}

/// SP1 (red): `spec` in the model profile, no `prefill` in the configuration.
#[test]
fn sp1_spec_without_prefill_is_refused() {
    let profile = with(swift_profile(), &[("spec", "3")]);
    let mut shadow = swift_shadow();
    shadow.remove("prefill");
    let err = check_serveable(&profile, &shadow).expect_err("SP1: spec needs a prefill");
    assert_eq!(err.key, "strata-spec-needs-prefill");
    assert!(err.values.is_empty(), "SP1: no args, got {:?}", err.values);
}

/// SP2 (guard): `spec` with a `prefill` in the configuration passes.
#[test]
fn sp2_spec_with_prefill_passes() {
    let profile = with(swift_profile(), &[("spec", "3")]);
    assert!(
        swift_shadow().contains_key("prefill"),
        "SP2: control: the fixture sets prefill"
    );
    assert_eq!(check_serveable(&profile, &swift_shadow()), Ok(()));
}

/// SP3 (guard): no `spec` and no `prefill` passes: the rule is about `spec` alone.
#[test]
fn sp3_no_spec_needs_no_prefill() {
    let mut shadow = swift_shadow();
    shadow.remove("prefill");
    assert_eq!(check_serveable(&swift_profile(), &shadow), Ok(()));
}

/// SP4 (red): the render refuses the same pair before writing anything.
#[test]
fn sp4_the_render_refuses_spec_without_prefill() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut shadow = swift_shadow();
    shadow.remove("prefill");
    let err = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &with(swift_profile(), &[("spec", "3")]),
        &shadow,
        "swift-profile",
    )
    .expect_err("SP4: the render refuses");
    assert_eq!(err.key, "strata-spec-needs-prefill");
}

/// Renders `profile` and `shadow` under `shape`, whose engine folder holds `engine_file`.
fn sh2_render(
    shape: &str,
    engine_file: &str,
    profile: &[(&str, &str)],
    shadow: &[(&str, &str)],
) -> Result<String, crate::checks::Refusal> {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    if shape != "default" && shape != "q4_lite" {
        let folder = install
            .join("hip/shapes")
            .join(shape)
            .join("engine/0.1.83-linux-x86_64-hip-framework");
        std::fs::create_dir_all(&folder).expect("shape engine folder");
        std::fs::write(folder.join(engine_file), "").expect("engine");
    }
    let mut profile = map(profile);
    profile.insert("shape".to_string(), shape.to_string());
    render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &profile,
        &map(shadow),
        "swift-profile",
    )
}

fn sh2_args(out: Result<String, crate::checks::Refusal>) -> Vec<String> {
    let json = json_of(&out.expect("the render"));
    json["args"]
        .as_array()
        .expect("args")
        .iter()
        .map(|a| a.as_str().expect("string arg").to_string())
        .collect()
}

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// SH2a.1: a hy4 profile with every key sends exactly hy4's flags and no `--pack`.
#[test]
fn sh2a_1_hy4_renders_exactly_its_flags() {
    let args = sh2_args(sh2_render(
        "hy4",
        "strata-hy4",
        &[("native", "/m/hy4.strata"), ("tokenizer", "/m/tok")],
        &[("max-context", "65536"), ("kv", "q8")],
    ));
    assert_eq!(
        args,
        strs(&[
            "--native",
            "/m/hy4.strata",
            "--max-context",
            "65536",
            "--kv",
            "q8"
        ])
    );
}

/// SH2a.2: an inkling2 profile with every key sends exactly its flags and no `--pack`.
#[test]
fn sh2a_2_inkling2_renders_exactly_its_flags() {
    let args = sh2_args(sh2_render(
        "inkling2",
        "strata-inkling",
        &[("native", "/m/ink.strata"), ("tokenizer", "/m/tok")],
        &[
            ("max-context", "65536"),
            ("kv", "fp8"),
            ("vram-reserve-mib", "512"),
        ],
    ));
    assert_eq!(
        args,
        strs(&[
            "--native",
            "/m/ink.strata",
            "--max-context",
            "65536",
            "--kv",
            "fp8",
            "--vram-reserve-mib",
            "512"
        ])
    );
}

/// SH2a.3 guard: the default shape's args are today's.
#[test]
fn sh2a_3_default_args_are_unchanged() {
    let args = sh2_args(sh2_render(
        "default",
        "strata",
        &[("pack", "/m/pack"), ("native", "/m/n.gguf")],
        &[("prefill", "2048"), ("max-context", "4096"), ("kv", "int8")],
    ));
    assert_eq!(
        args,
        strs(&[
            "--pack",
            "/m/pack",
            "--native",
            "/m/n.gguf",
            "--prefill",
            "2048",
            "--max-context",
            "4096",
            "--kv",
            "int8"
        ])
    );
}

/// SH2a.3 guard: q4_lite's args are today's, `fp8` included.
#[test]
fn sh2a_3b_q4_lite_args_are_unchanged() {
    let args = sh2_args(sh2_render(
        "q4_lite",
        "strata",
        &[("pack", "/m/pack"), ("native", "/m/n.gguf"), ("spec", "3")],
        &[("prefill", "2048"), ("kv", "fp8")],
    ));
    assert_eq!(
        args,
        strs(&[
            "--pack",
            "/m/pack",
            "--native",
            "/m/n.gguf",
            "--prefill",
            "2048",
            "--spec",
            "3",
            "--kv",
            "fp8"
        ])
    );
}

/// SH2a.4: a hy4 profile with a tokenizer and no pack renders, and the tokenizer is the key's.
#[test]
fn sh2a_4_hy4_needs_a_tokenizer_not_a_pack() {
    let out = sh2_render(
        "hy4",
        "strata-hy4",
        &[("native", "/m/hy4.strata"), ("tokenizer", "/m/tok")],
        &[],
    );
    assert_eq!(json_of(&out.expect("renders"))["tokenizer"], "/m/tok");
}

/// SH2a.4: a hy4 profile with no tokenizer is refused.
#[test]
fn sh2a_4b_hy4_without_a_tokenizer_is_refused() {
    let refusal = sh2_render("hy4", "strata-hy4", &[("native", "/m/hy4.strata")], &[])
        .expect_err("tokenizer required");
    assert_eq!(refusal.key, "strata-model-key-missing");
    assert_eq!(refusal.values, strs(&["tokenizer"]));
}

/// SH2a.5: at the render, a key outside the shape's list is refused, not dropped.
#[test]
fn sh2a_5_a_key_outside_the_shape_is_refused_at_the_render() {
    let refusal = sh2_render(
        "hy4",
        "strata-hy4",
        &[("native", "/m/hy4.strata"), ("tokenizer", "/m/tok")],
        &[("prefill", "2048")],
    )
    .expect_err("prefill is not hy4's");
    assert_eq!(refusal.key, "strata-shape-key");
    assert_eq!(refusal.values, strs(&["prefill", "hy4"]));
}

/// SH2a.5: the save's check refuses `spec` on hy4.
#[test]
fn sh2a_5b_a_key_outside_the_shape_is_refused_at_the_save() {
    let profile = map(&[
        ("shape", "hy4"),
        ("native", "/m/n"),
        ("tokenizer", "/m/t"),
        ("spec", "3"),
    ]);
    let refusal = check_model_profile(&profile).expect_err("spec is not hy4's");
    assert_eq!(refusal.key, "strata-shape-key");
    assert_eq!(refusal.values, strs(&["spec", "hy4"]));
}

/// SH2a.5 guard: the save's check takes hy4's own keys.
#[test]
fn sh2a_5c_the_save_takes_the_shapes_own_keys() {
    let profile = map(&[
        ("shape", "hy4"),
        ("native", "/m/n"),
        ("tokenizer", "/m/t"),
        ("max-context", "4096"),
        ("kv", "auto"),
    ]);
    check_model_profile(&profile).expect("hy4's keys");
}

fn kv_check(shape: &str, kv: &str) -> Result<(), crate::checks::Refusal> {
    check_model_profile(&map(&[("shape", shape), ("kv", kv)]))
}

fn assert_kv_refused(shape: &str, kv: &str) {
    let refusal = kv_check(shape, kv).expect_err("kv refused");
    assert_eq!(refusal.key, "strata-kv-value");
    assert_eq!(refusal.values, strs(&[kv, shape]));
}

/// SH2a.6: default takes fp16, int8, q4_0, k8v4 and refuses fp8.
#[test]
fn sh2a_6_default_kv_values() {
    for kv in ["fp16", "int8", "q4_0", "k8v4"] {
        kv_check("default", kv).unwrap_or_else(|r| panic!("{kv}: {r:?}"));
    }
    assert_kv_refused("default", "fp8");
}

/// SH2a.6: q4_lite takes fp8.
#[test]
fn sh2a_6b_q4_lite_takes_fp8() {
    kv_check("q4_lite", "fp8").expect("fp8");
}

/// SH2a.6: hy4 takes q8 and auto and refuses int8.
#[test]
fn sh2a_6c_hy4_kv_values() {
    for kv in ["fp16", "q8", "auto"] {
        kv_check("hy4", kv).unwrap_or_else(|r| panic!("{kv}: {r:?}"));
    }
    assert_kv_refused("hy4", "int8");
}

/// SH2a.6: inkling2 takes auto and fp8 and refuses int8.
#[test]
fn sh2a_6d_inkling2_kv_values() {
    for kv in ["auto", "fp16", "fp8"] {
        kv_check("inkling2", kv).unwrap_or_else(|r| panic!("{kv}: {r:?}"));
    }
    assert_kv_refused("inkling2", "int8");
}

/// SH2a.6: the render refuses a kv its shape does not take.
#[test]
fn sh2a_6e_the_render_refuses_a_kv_the_shape_does_not_take() {
    let refusal = sh2_render(
        "hy4",
        "strata-hy4",
        &[("native", "/m/hy4.strata"), ("tokenizer", "/m/tok")],
        &[("kv", "int8")],
    )
    .expect_err("int8 is not hy4's");
    assert_eq!(refusal.key, "strata-kv-value");
    assert_eq!(refusal.values, strs(&["int8", "hy4"]));
}

/// SH2a.7: q4_lite with no `arch` renders `qwen4exp_q4_lite`.
#[test]
fn sh2a_7_q4_lite_without_an_arch_renders_its_arch() {
    let out = sh2_render(
        "q4_lite",
        "strata",
        &[("pack", "/m/pack"), ("native", "/m/n.gguf")],
        &[],
    );
    assert_eq!(json_of(&out.expect("renders"))["arch"], "qwen4exp_q4_lite");
}

/// SH2a.7: an `arch` the profile sets is kept.
#[test]
fn sh2a_7b_q4_lite_keeps_a_set_arch() {
    let out = sh2_render(
        "q4_lite",
        "strata",
        &[
            ("pack", "/m/pack"),
            ("native", "/m/n.gguf"),
            ("arch", "other_arch"),
        ],
        &[],
    );
    assert_eq!(json_of(&out.expect("renders"))["arch"], "other_arch");
}

const OWN: [(&str, &str); 3] = [
    ("native", "/m/n.strata"),
    ("tokenizer", "/m/tok"),
    ("mmproj", "/m/mm.gguf"),
];

fn own_render(shape: &str, shadow: &[(&str, &str)]) -> Result<String, crate::checks::Refusal> {
    let file = if shape == "hy4" {
        "strata-hy4"
    } else {
        "strata-inkling"
    };
    sh2_render(shape, file, &OWN, shadow)
}

fn assert_shape_key(out: Result<String, crate::checks::Refusal>, key: &str, shape: &str) {
    let refusal = out.expect_err("refused");
    assert_eq!(refusal.key, "strata-shape-key");
    assert_eq!(refusal.values, strs(&[key, shape]));
}

/// SH2a review 1 guard: `vision = off` renders on hy4 with no vision flag.
#[test]
fn sh2a_r1b_vision_off_renders_on_hy4() {
    let args = sh2_args(own_render("hy4", &[("vision", "off")]));
    assert_eq!(args, strs(&["--native", "/m/n.strata"]));
}

/// SH2a review 2: switched-off `mmap-experts` and `expert-profile-learn` emit nothing, so hy4
/// accepts them.
#[test]
fn sh2a_r2_the_switched_off_forms_render_on_hy4() {
    let args = sh2_args(own_render(
        "hy4",
        &[("mmap-experts", "false"), ("expert-profile-learn", "off")],
    ));
    assert_eq!(args, strs(&["--native", "/m/n.strata"]));
}

/// SH2a review 2: the switched-on forms are refused on hy4.
#[test]
fn sh2a_r2b_the_switched_on_forms_are_refused_on_hy4() {
    assert_shape_key(
        own_render("hy4", &[("mmap-experts", "true")]),
        "mmap-experts",
        "hy4",
    );
    assert_shape_key(
        own_render("hy4", &[("expert-profile-learn", "on")]),
        "expert-profile-learn",
        "hy4",
    );
}

/// SH2a review 4 (guard): `vram-reserve-mib` is not hy4's; `prefill` is not inkling2's.
#[test]
fn sh2a_r4_a_neighbour_shapes_key_is_refused() {
    assert_shape_key(
        own_render("hy4", &[("vram-reserve-mib", "512")]),
        "vram-reserve-mib",
        "hy4",
    );
    assert_shape_key(
        own_render("inkling2", &[("prefill", "2048")]),
        "prefill",
        "inkling2",
    );
}

/// SH2a review 3: a save of Strata's pool that gives a hy4 section `spec` is refused.
#[test]
fn sh2a_r3_models_file_refuses_a_hy4_section_with_spec() {
    let old = pool(&[("a1b2c3d4", "native = /m/n\ntokenizer = /m/t\nshape = hy4\n")]);
    let new = pool(&[(
        "a1b2c3d4",
        "native = /m/n\ntokenizer = /m/t\nshape = hy4\nspec = 3\n",
    )]);
    let refusal = models_file(&new, &old).expect_err("spec is not hy4's");
    assert_eq!(refusal.key, "strata-shape-key");
    assert_eq!(refusal.values, strs(&["spec", "hy4"]));
}

/// SH2b source of the flag form (`strings -n 6` of the installed engines, 0.1.83): hy4 prints
/// `--vision FILE is required with --image` and `(--vision Hy4-Flash-Vision.strata)`; inkling2
/// prints `--serve --native PATH [--vision VISION] [--vision-reader auto|gpu|cpu] ...`. So the flag
/// takes the shard's path, and no engine takes a bare `--vision`.
const SHARD: &str = "/m/Vision.strata";

fn vision_args(shape: &str, vision: &str, extra: &[(&str, &str)]) -> Vec<String> {
    let mut shadow = vec![("vision", vision)];
    shadow.extend_from_slice(extra);
    sh2_args(own_render(shape, &shadow))
}

fn vision_pair(args: &[String]) -> Option<&str> {
    let at = args.iter().position(|a| a == "--vision")?;
    args.get(at + 1).map(String::as_str)
}

/// SH2b.1: hy4 with `vision` on renders `--vision <mmproj path>`, no bare flag, no reserve flag.
#[test]
fn sh2b_1_hy4_vision_renders_the_shard_path() {
    for vision in ["cpu", "gpu"] {
        let profile = [
            ("native", "/m/n.strata"),
            ("tokenizer", "/m/tok"),
            ("mmproj", SHARD),
        ];
        let args = sh2_args(sh2_render(
            "hy4",
            "strata-hy4",
            &profile,
            &[("vision", vision)],
        ));
        assert_eq!(vision_pair(&args), Some(SHARD), "{vision}: {args:?}");
        assert_eq!(args.iter().filter(|a| *a == "--vision").count(), 1);
        assert!(
            !args.contains(&"--vram-reserve-mib".to_string()),
            "{args:?}"
        );
    }
}

/// SH2b.2: inkling2 likewise, and it sends no run-config `vision` object.
#[test]
fn sh2b_2_inkling2_vision_renders_the_shard_path() {
    let out = own_render("inkling2", &[("vision", "gpu")]);
    let json = json_of(&out.expect("renders"));
    let args: Vec<String> = json["args"]
        .as_array()
        .expect("args")
        .iter()
        .map(|a| a.as_str().expect("arg").to_string())
        .collect();
    assert_eq!(vision_pair(&args), Some("/m/mm.gguf"), "{args:?}");
    assert!(
        !args.contains(&"--vram-reserve-mib".to_string()),
        "{args:?}"
    );
    assert!(json.get("vision").is_none(), "{json}");
}

/// SH2b.3: an inkling2 `vram-reserve-mib` the user set stays, once, beside `--vision <path>`.
#[test]
fn sh2b_3_a_set_reserve_stays_beside_the_vision_path() {
    let args = vision_args("inkling2", "gpu", &[("vram-reserve-mib", "512")]);
    assert_eq!(vision_pair(&args), Some("/m/mm.gguf"), "{args:?}");
    assert_eq!(
        args.iter().filter(|a| *a == "--vram-reserve-mib").count(),
        1
    );
}

/// SH2b.4 (guard, green today): vision on with no `mmproj` is refused `strata-model-key-missing`
/// [mmproj] on hy4. The shadow's `vision` is judged at the render, which sees the profile.
#[test]
fn sh2b_4_hy4_vision_without_an_mmproj_is_refused() {
    let refusal = sh2_render(
        "hy4",
        "strata-hy4",
        &[("native", "/m/n.strata"), ("tokenizer", "/m/tok")],
        &[("vision", "cpu")],
    )
    .expect_err("an mmproj is needed");
    assert_eq!(refusal.key, "strata-model-key-missing");
    assert_eq!(refusal.values, strs(&["mmproj"]));
}

/// SH2b.5 (regression): the default shape keeps a bare `--vision` and the automatic reserve.
#[test]
fn sh2b_5_default_vision_is_unchanged() {
    let args = sh2_args(sh2_render(
        "default",
        "strata",
        &[
            ("pack", "/m/pack"),
            ("native", "/m/n.gguf"),
            ("mmproj", SHARD),
        ],
        &[("vision", "gpu")],
    ));
    let at = args.iter().position(|a| a == "--vision").expect("--vision");
    assert_eq!(args[at + 1], "--vram-reserve-mib");
    assert_eq!(args[at + 2], "700");
}

/// SE5: an entry value the text rule refuses is `model-profile-bad-text` naming the key, one
/// case each: a comment marker is `comment-markers`.
#[test]
fn se5_entry_values_refuse_text_the_ini_cannot_hold() {
    let cases: [(&str, &str); 5] = [
        ("prefill", "2048;x"),
        ("prefill", "2048#x"),
        ("prefill", " 2048"),
        ("prefill", ""),
        ("prefill", "20\t48"),
    ];
    let wanted = [
        "comment-markers",
        "comment-markers",
        "model-profile-bad-text",
        "model-profile-bad-text",
        "model-profile-bad-text",
    ];
    for ((key, value), key_wanted) in cases.iter().zip(wanted) {
        let got = entry_values(&map(&[(key, value)]));
        assert!(
            matches!(&got, Err(r) if r.key == key_wanted && r.values == vec![key.to_string()]),
            "SE5: {value:?} is {key_wanted} naming the key, got {got:?}"
        );
    }
}

/// SE6 (red): a server profile value the text rule refuses (an inner tab, a lone carriage
/// return, a value left empty) is `model-profile-bad-text` naming the key. Outer spaces and an
/// inline `;` or `#` after a space never reach the check: the INI read trims and cuts them
/// (pinned below). A `;` or `#` glued to the value is cut by the reader too, probed here.
#[test]
fn se6_server_values_refuse_control_characters() {
    for value in ["a\tb", "a\rb", ""] {
        let text = format!("[Server]\nBackend = hip\nName = {value}\n");
        let got = server_from_ini(&text, &["hip"]);
        assert!(
            matches!(&got, Err(r) if r.key == "model-profile-bad-text" && r.values == vec!["Name".to_string()]),
            "SE6: Name = {value:?} is model-profile-bad-text naming the key, got {got:?}"
        );
    }
}

/// SE6 pin: what the INI read already does with `;`, `#` and outer spaces in a server value:
/// the value that reaches the check is the cut, trimmed one, so the text rule never sees them.
#[test]
fn se6_the_ini_read_cuts_comment_markers_and_trims_server_values() {
    let text = "[Server]\nBackend = hip\nName =   Swift ; note\nTags = a#b\n";
    let server = server_from_ini(text, &["hip"]);
    assert!(
        server.is_ok(),
        "SE6: the cut value is accepted, got {server:?}"
    );
}

/// NB2: the run config rendered from the model profile read out of the view of its split record
/// and form is byte-identical to the one rendered from the profile as it was.
#[test]
fn nb2_the_run_config_from_the_split_pool_is_byte_identical() {
    use crate::engine::Engine;
    use crate::model_pool::{split, view};
    let mut profile = swift_profile();
    for (k, v) in [
        ("display-name", "Swift 27B"),
        ("temperature", "0.6"),
        ("top-k", "20"),
        ("top-p", "0.95"),
        ("min-p", "0.0"),
        ("presence-penalty", "0.0"),
        ("repetition-penalty", "1.0"),
        ("reasoning-effort", "high"),
    ] {
        profile.insert(k.to_string(), v.to_string());
    }
    let pool: String = std::iter::once("[swift]\n".to_string())
        .chain(profile.iter().map(|(k, v)| format!("{k} = {v}\n")))
        .collect();
    let (record, form) = split(Engine::Strata, &pool);
    assert!(
        !form.contains("temperature"),
        "control: the split moved the sampling keys: {form}"
    );
    let viewed = view(Engine::Strata, &record, &form);
    let from_view: BTreeMap<String, String> = crate::ini::section_keys(&viewed, "swift")
        .into_iter()
        .collect();
    assert_eq!(from_view, profile, "the profile read back from the view");
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let render = |p: &BTreeMap<String, String>| {
        render_with(
            root.path(),
            &install,
            SERVER,
            &["hip"],
            p,
            &swift_shadow(),
            "swift",
        )
        .expect("the render")
    };
    assert_eq!(render(&from_view), render(&profile));
}

// NM (ARCHITECTURE.md, "The shape engines", nemochonk): the nemochonk shape, designed 2026-12-21,
// not built. NM1 the core lists, NM2 the render branch.

/// NM1: the shape word set accepts nemochonk.
#[test]
fn nm1_shape_nemochonk_is_accepted() {
    check_model_value("shape", "nemochonk").expect("nemochonk is a shape");
}

/// NM1: a nemochonk profile saves with exactly its own keys (pack, max-context).
#[test]
fn nm1_save_takes_the_shapes_own_keys() {
    let profile = map(&[
        ("shape", "nemochonk"),
        ("pack", "/m/n.strata"),
        ("tokenizer", "/m/t"),
        ("max-context", "4096"),
    ]);
    check_model_profile(&profile).expect("nemochonk's keys");
}

/// NM1: native, mtp and vram-reserve-mib are refused on nemochonk, never dropped.
#[test]
fn nm1_a_key_outside_the_shape_is_refused() {
    for key in ["native", "mtp", "vram-reserve-mib"] {
        let profile = map(&[("shape", "nemochonk"), (key, "x")]);
        let refusal =
            check_model_profile(&profile).expect_err("a key outside the shape is refused");
        assert_eq!(refusal.key, "strata-shape-key");
        assert_eq!(refusal.values, strs(&[key, "nemochonk"]));
    }
}

/// NM1: at the render, a key outside the shape's list is refused on nemochonk, not dropped.
#[test]
fn nm1_a_key_outside_the_shape_is_refused_at_the_render() {
    let refusal = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[
            ("pack", "/m/n.strata"),
            ("tokenizer", "/m/tok"),
            ("native", "/m/n"),
        ],
        &[],
    )
    .expect_err("native is not nemochonk's");
    assert_eq!(refusal.key, "strata-shape-key");
    assert_eq!(refusal.values, strs(&["native", "nemochonk"]));
}

/// NM1: the render finds the nemochonk engine in a fake install's package folder.
#[test]
fn nm1_engine_folder_finds_the_shapes_package() {
    let out = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata"), ("tokenizer", "/m/t")],
        &[],
    );
    let exe = json_of(&out.expect("the render"))["exe"]
        .as_str()
        .expect("exe")
        .replace(std::path::MAIN_SEPARATOR, "/");
    assert!(
        exe.ends_with("shapes/nemochonk/engine/0.1.83-linux-x86_64-hip-framework/strata-nemochonk"),
        "{exe}"
    );
}

/// NM2: the nemochonk golden (vision off): args are --model <pack>, --ctx <max-context>
/// in that order, the tokenizer is the profile's, arch defaults to nemochonk, no native is needed,
/// and no vision key is written.
#[test]
fn nm2_vision_off_renders_the_golden() {
    let out = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
        &[("max-context", "65536"), ("vision", "off")],
    );
    let json = json_of(&out.expect("the render"));
    let args: Vec<String> = json["args"]
        .as_array()
        .expect("args")
        .iter()
        .map(|a| a.as_str().expect("string arg").to_string())
        .collect();
    assert_eq!(args, strs(&["--model", "/m/n.strata", "--ctx", "65536"]));
    assert_eq!(json["tokenizer"], "/m/tok");
    assert_eq!(json["arch"], "nemochonk");
    assert!(json.get("vision").is_none(), "{json}");
    assert!(json.get("nemochonk_vision").is_none(), "{json}");
    assert!(json.get("nemochonk_vision_device").is_none(), "{json}");
}

/// NM2: --ctx is written only when set; a bare nemochonk render is --model alone.
#[test]
fn nm2_ctx_is_written_only_when_set() {
    let args = sh2_args(sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
        &[],
    ));
    assert_eq!(args, strs(&["--model", "/m/n.strata"]));
}

/// NM2: an arch the profile sets is kept, not overwritten by the nemochonk default.
#[test]
fn nm2_keeps_a_set_arch() {
    let out = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[
            ("pack", "/m/n.strata"),
            ("tokenizer", "/m/tok"),
            ("arch", "other"),
        ],
        &[],
    );
    assert_eq!(json_of(&out.expect("renders"))["arch"], "other");
}

/// NM2: vision cpu writes nemochonk_vision = <mmproj> and nemochonk_vision_device = cpu in the
/// vision slot, in decision 4's key order (reasoning_effort before, model_name after), no vision
/// object, and no --vision or --vision-mode in the args.
#[test]
fn nm2_vision_cpu_writes_the_keys() {
    let out = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[
            ("pack", "/m/n.strata"),
            ("tokenizer", "/m/tok"),
            ("mmproj", "/m/Vision.strata"),
            ("reasoning-effort", "high"),
        ],
        &[("vision", "cpu")],
    );
    let text = out.expect("the render");
    let json = json_of(&text);
    assert_eq!(json["nemochonk_vision"], "/m/Vision.strata", "{json}");
    assert_eq!(json["nemochonk_vision_device"], "cpu", "{json}");
    assert!(json.get("vision").is_none(), "{json}");
    // The order of S5 decision 4 (ARCHITECTURE.md, "The render"): the two keys sit in the vision
    // object's slot, reasoning_effort before and model_name after.
    position_order(
        &text,
        &[
            "reasoning_effort",
            "nemochonk_vision",
            "nemochonk_vision_device",
            "model_name",
        ],
    );
    let args: Vec<String> = json["args"]
        .as_array()
        .expect("args")
        .iter()
        .map(|a| a.as_str().expect("string arg").to_string())
        .collect();
    assert!(
        !args.iter().any(|a| a == "--vision" || a == "--vision-mode"),
        "{args:?}"
    );
}

/// NM2: vision gpu writes nemochonk_vision_device = gpu (and nemochonk_vision = <mmproj>).
#[test]
fn nm2_vision_gpu_writes_the_device_key() {
    let out = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[
            ("pack", "/m/n.strata"),
            ("tokenizer", "/m/tok"),
            ("mmproj", "/m/Vision.strata"),
        ],
        &[("vision", "gpu")],
    );
    let json = json_of(&out.expect("the render"));
    assert_eq!(json["nemochonk_vision"], "/m/Vision.strata", "{json}");
    assert_eq!(json["nemochonk_vision_device"], "gpu", "{json}");
}

/// NM2: a nemochonk profile with no pack is refused (pack is required).
#[test]
fn nm2_pack_is_required() {
    let refusal = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("tokenizer", "/m/tok")],
        &[],
    )
    .expect_err("pack required");
    assert_eq!(refusal.key, "strata-model-key-missing");
    assert_eq!(refusal.values, strs(&["pack"]));
}

/// NM2: a nemochonk profile with no tokenizer is refused (tokenizer is required).
#[test]
fn nm2_tokenizer_is_required() {
    let refusal = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata")],
        &[],
    )
    .expect_err("tokenizer required");
    assert_eq!(refusal.key, "strata-model-key-missing");
    assert_eq!(refusal.values, strs(&["tokenizer"]));
}

/// NM2: vision on with no mmproj is refused, as for every shape.
#[test]
fn nm2_vision_without_mmproj_is_refused() {
    let refusal = sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
        &[("vision", "cpu")],
    )
    .expect_err("an mmproj is needed");
    assert_eq!(refusal.key, "strata-model-key-missing");
    assert_eq!(refusal.values, strs(&["mmproj"]));
}

// NM6 (ARCHITECTURE.md, "The shape engines", nemochonk's RAM for parked conversations).

/// NM6a: the Shadow save takes the conversation cache keys and the new RAM cap, including zero.
#[test]
fn nm6a_shadow_save_takes_the_memory_keys() {
    let shadow = entry(&[
        ("conversation-cache-slots", "7"),
        ("conversation-cache-mib", "16384"),
        ("ram-gib", "0"),
    ]);
    entry_values(&shadow).expect("NM6a: the Shadow save takes the memory keys");
}

/// NM6a: ram-gib is a whole, non-negative number of GiB, with the same range as INT_NON_NEGATIVE.
#[test]
fn nm6a_ram_gib_uses_the_nonnegative_whole_gib_rule() {
    for value in ["-1", "x", "1.5"] {
        let refusal = match check_shadow_value("ram-gib", value) {
            Ok(()) => panic!("NM6a: ram-gib = {value} is accepted"),
            Err(refusal) => refusal,
        };
        assert_eq!(refusal.key, "not-whole-number-in-range");
        assert_eq!(
            refusal.values,
            strs(&["ram-gib", value, "0", "2147483647"]),
            "NM6a: the value rule names the key and the non-negative range"
        );
    }
}

/// NM6a: ram-gib sizes the instance, so it is no key of a model profile.
#[test]
fn nm6a_ram_gib_is_never_a_model_profile_key() {
    let refusal = check_model_key("ram-gib").expect_err("ram-gib is a Shadow key only");
    assert_eq!(refusal.key, "model-profile-unknown-key");
    assert_eq!(refusal.values, strs(&["ram-gib"]));
}

/// NM6b: both conversation cache flags follow --ctx, mib before slots.
#[test]
fn nm6b_cache_flags_render_after_ctx_in_order() {
    let args = sh2_args(sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
        &[
            ("max-context", "65536"),
            ("conversation-cache-mib", "16384"),
            ("conversation-cache-slots", "7"),
        ],
    ));
    assert_eq!(
        args,
        strs(&[
            "--model",
            "/m/n.strata",
            "--ctx",
            "65536",
            "--conversation-cache-mib",
            "16384",
            "--conversation-cache-slots",
            "7",
        ])
    );
}

/// NM6b: each conversation cache flag is written only when its own key is set.
#[test]
fn nm6b_each_cache_flag_is_written_only_when_set() {
    let mib = sh2_args(sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
        &[("conversation-cache-mib", "16384")],
    ));
    assert_eq!(
        mib,
        strs(&[
            "--model",
            "/m/n.strata",
            "--conversation-cache-mib",
            "16384",
        ])
    );
    let slots = sh2_args(sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
        &[("conversation-cache-slots", "7")],
    ));
    assert_eq!(
        slots,
        strs(&["--model", "/m/n.strata", "--conversation-cache-slots", "7",])
    );
}

/// NM6b: user_args always carries the default zero on nemochonk and is absent on every other shape.
#[test]
fn nm6b_user_args_are_nemochonk_only_and_default_to_zero() {
    let visions = vec![
        (
            "off",
            vec![("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
        ),
        (
            "cpu",
            vec![
                ("pack", "/m/n.strata"),
                ("tokenizer", "/m/tok"),
                ("mmproj", "/m/Vision.strata"),
            ],
        ),
        (
            "gpu",
            vec![
                ("pack", "/m/n.strata"),
                ("tokenizer", "/m/tok"),
                ("mmproj", "/m/Vision.strata"),
            ],
        ),
    ];
    for (vision, profile) in visions {
        let nemochonk = json_of(
            &sh2_render(
                "nemochonk",
                "strata-nemochonk",
                &profile,
                &[("vision", vision)],
            )
            .expect("the nemochonk render"),
        );
        assert_eq!(
            nemochonk["user_args"],
            serde_json::json!(["--ram-gib", "0"]),
            "NM6b: vision {vision} with an unset cap renders --ram-gib 0"
        );
    }

    let cases = vec![
        (
            "default",
            "strata",
            vec![("pack", "/m/pack"), ("native", "/m/n.gguf")],
        ),
        (
            "q4_lite",
            "strata",
            vec![("pack", "/m/pack"), ("native", "/m/n.gguf")],
        ),
        (
            "hy4",
            "strata-hy4",
            vec![("native", "/m/hy4.strata"), ("tokenizer", "/m/tok")],
        ),
        (
            "inkling2",
            "strata-inkling",
            vec![("native", "/m/ink.strata"), ("tokenizer", "/m/tok")],
        ),
    ];
    for (shape, engine_file, profile) in cases {
        let json = json_of(
            &sh2_render(shape, engine_file, &profile, &[]).expect("the other shape render"),
        );
        assert!(
            json.get("user_args").is_none(),
            "NM6b: {shape} must not gain user_args: {json}"
        );
    }
}

/// NM6b: a set cap goes only into user_args, never into the args serve recomputes.
#[test]
fn nm6b_set_ram_gib_renders_the_cap_in_user_args() {
    let json = json_of(
        &sh2_render(
            "nemochonk",
            "strata-nemochonk",
            &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
            &[("ram-gib", "12")],
        )
        .expect("the nemochonk render"),
    );
    assert_eq!(
        json["args"],
        serde_json::json!(["--model", "/m/n.strata"]),
        "NM6b: --ram-gib does not go into args"
    );
    assert_eq!(
        json["user_args"],
        serde_json::json!(["--ram-gib", "12"]),
        "NM6b: the cap reaches user_args"
    );
}

/// NM6b: at the render helper, ram-gib zero is refused on every shape except nemochonk.
#[test]
fn nm6b_ram_gib_is_refused_on_other_shapes_at_the_render() {
    let cases = vec![
        (
            "default",
            "strata",
            vec![("pack", "/m/pack"), ("native", "/m/n.gguf")],
        ),
        (
            "q4_lite",
            "strata",
            vec![("pack", "/m/pack"), ("native", "/m/n.gguf")],
        ),
        (
            "hy4",
            "strata-hy4",
            vec![("native", "/m/hy4.strata"), ("tokenizer", "/m/tok")],
        ),
        (
            "inkling2",
            "strata-inkling",
            vec![("native", "/m/ink.strata"), ("tokenizer", "/m/tok")],
        ),
    ];
    for (shape, engine_file, profile) in cases {
        assert_shape_key(
            sh2_render(shape, engine_file, &profile, &[("ram-gib", "0")]),
            "ram-gib",
            shape,
        );
    }
}

// ── Strata on Windows (S10b) ─────────────────────────────────────────

/// A hand-laid Windows tree of one backend: programs end in `.exe` and `terminal/current` is a
/// plain folder. `build_json` is the engine folder's `BUILD.json`, when there is one.
fn windows_tree(root: &Path, backend: &str, build_json: Option<&str>) -> PathBuf {
    let install = root.join("strata");
    let base = install.join(backend);
    std::fs::create_dir_all(base.join("engine")).expect("engine folder");
    std::fs::write(base.join("engine/strata.exe"), "").expect("engine");
    std::fs::create_dir_all(base.join("terminal/current")).expect("terminal");
    let shape = base.join("shapes/q4_lite/engine/0.1.84-windows");
    std::fs::create_dir_all(&shape).expect("shape engine folder");
    std::fs::write(shape.join("strata.exe"), "").expect("shape engine");
    if let Some(text) = build_json {
        std::fs::write(base.join("engine/BUILD.json"), text).expect("BUILD.json");
    }
    install
}

const BUILD_JSON: &str = r#"{"version":"0.1.84","lib_dirs":["rocm/bin"]}"#;

fn render_on(
    layout: Layout,
    root: &Path,
    install: &Path,
    backend: &str,
    profile: &BTreeMap<String, String>,
    shadow: &BTreeMap<String, String>,
) -> Result<String, crate::checks::Refusal> {
    let text = format!("[Server]\nBackend = {backend}\n");
    let server = server_from_ini(&text, &[backend]).expect("the fixture server");
    render_run_for(
        &RunInputs {
            id: "swift",
            server: &server,
            host: "127.0.0.1",
            port: 8581,
            original_id: "swift-profile",
            profile,
            shadow,
            models: &root.join("models"),
            install,
            state: &root.join("state"),
        },
        layout,
    )
}

/// The Windows render of the Swift fixture with `profile` and `shadow` keys added.
fn windows_render(
    backend: &str,
    build_json: Option<&str>,
    profile: &[(&str, &str)],
    shadow: &[(&str, &str)],
) -> (tempfile::TempDir, PathBuf, serde_json::Value) {
    let root = tempfile::tempdir().expect("temp dir");
    let install = windows_tree(root.path(), backend, build_json);
    let mut p = swift_profile();
    p.extend(map(profile));
    let mut s = swift_shadow();
    s.extend(map(shadow));
    let out = render_on(Layout::Windows, root.path(), &install, backend, &p, &s)
        .unwrap_or_else(|r| panic!("the render is refused: {} {:?}", r.key, r.values));
    let engine = install.join(backend).join("engine");
    (root, engine, json_of(&out))
}

fn path_of(value: &serde_json::Value) -> &Path {
    Path::new(value.as_str().unwrap_or_else(|| panic!("no path: {value}")))
}

#[test]
fn s10b_10_a_lib_dirs_entry_out_of_the_engine_folder_is_refused() {
    for bad in [
        "/abs",
        r"C:\abs",
        "C:rel",
        r"\abs",
        r"\\server\share",
        "../x",
        r"rocm\..\..\x",
        "rocm/../../x",
    ] {
        let root = tempfile::tempdir().expect("temp dir");
        let build = serde_json::json!({ "lib_dirs": ["rocm/bin", bad] }).to_string();
        let install = windows_tree(root.path(), "hip", Some(&build));
        let got = render_on(
            Layout::Windows,
            root.path(),
            &install,
            "hip",
            &swift_profile(),
            &swift_shadow(),
        );
        let refusal = match got {
            Err(refusal) => refusal,
            Ok(render) => panic!("{bad:?} is accepted: {render}"),
        };
        assert!(
            refusal.values.iter().any(|v| v.contains(bad)),
            "{bad:?} is not named: {} {:?}",
            refusal.key,
            refusal.values
        );
    }
}

#[test]
fn s10b_11_a_build_json_that_cannot_be_read_as_one_is_refused() {
    for bad in [
        "not json",
        r#"{"lib_dirs":"rocm/bin"}"#,
        r#"{"lib_dirs":[1]}"#,
    ] {
        let root = tempfile::tempdir().expect("temp dir");
        let install = windows_tree(root.path(), "hip", Some(bad));
        let got = render_on(
            Layout::Windows,
            root.path(),
            &install,
            "hip",
            &swift_profile(),
            &swift_shadow(),
        );
        // The same tree with a good file renders, so the refusal is the file's.
        std::fs::write(install.join("hip/engine/BUILD.json"), BUILD_JSON).expect("BUILD.json");
        let good = render_on(
            Layout::Windows,
            root.path(),
            &install,
            "hip",
            &swift_profile(),
            &swift_shadow(),
        );
        assert!(good.is_ok(), "the control: {good:?}");
        assert!(got.is_err(), "{bad:?} is accepted: {got:?}");
    }
}

#[test]
fn s10b_12_a_missing_build_json_gives_no_lib_dirs() {
    let (_root, engine, json) = windows_render("hip", None, &[], &[]);
    assert_eq!(path_of(&json["exe"]), engine.join("strata.exe"));
    assert_eq!(json["lib_dirs"], serde_json::json!([]));
}

#[test]
fn s10b_13_hip_takes_its_lib_dirs_from_build_json() {
    let (root, engine, json) = windows_render("hip", Some(BUILD_JSON), &[], &[]);
    assert_eq!(path_of(&json["exe"]), engine.join("strata.exe"));
    let dirs = json["lib_dirs"].as_array().expect("lib_dirs");
    assert_eq!(dirs.len(), 1, "{dirs:?}");
    assert_eq!(path_of(&dirs[0]), engine.join("rocm").join("bin"));
    // A plain folder, and no extended-length prefix (only Windows' canonicalize adds one).
    let cwd = json["cwd"].as_str().expect("cwd");
    assert!(!cwd.starts_with(r"\\?\"), "{cwd}");
    assert_eq!(
        std::fs::canonicalize(cwd).expect("cwd exists"),
        std::fs::canonicalize(root.path().join("strata/hip/terminal/current")).expect("current")
    );
}

#[test]
fn s10b_14_cuda_keeps_the_engine_folder_and_names_exe_programs() {
    let (_root, engine, json) = windows_render(
        "cuda",
        None,
        &[("mmproj", "/models/swift/mmproj.gguf")],
        &[("vision", "gpu")],
    );
    assert_eq!(path_of(&json["exe"]), engine.join("strata.exe"));
    assert_eq!(path_of(&json["lib_dirs"][0]), engine);
    assert_eq!(
        path_of(&json["vision"]["exe"]),
        engine.join("strata-vision.exe")
    );
}

#[test]
fn s10b_15_the_hip_vision_programs_end_in_exe() {
    let (_root, engine, json) = windows_render(
        "hip",
        Some(BUILD_JSON),
        &[("mmproj", "/models/swift/mmproj.gguf")],
        &[("vision", "gpu")],
    );
    assert_eq!(
        path_of(&json["vision"]["exe"]),
        engine.join("strata-vision-hip.exe")
    );
    assert_eq!(
        path_of(&json["vision"]["cpu_exe"]),
        engine.join("strata-vision.exe")
    );
}

#[test]
fn s10b_16_a_shape_engine_is_found_by_its_exe() {
    let (_root, engine, json) =
        windows_render("hip", Some(BUILD_JSON), &[("shape", "q4_lite")], &[]);
    let shape = engine
        .parent()
        .expect("backend")
        .join("shapes/q4_lite/engine/0.1.84-windows");
    assert_eq!(path_of(&json["exe"]), shape.join("strata.exe"));
}

/// The Windows hip render of the `q4_lite` shape: `main` is the `BUILD.json` of the backend's
/// engine folder, `own` the shape's, when there is one. Gives both folders and the render.
fn windows_shape_render(
    root: &Path,
    main: &str,
    own: Option<&str>,
) -> (PathBuf, PathBuf, Result<String, crate::checks::Refusal>) {
    let install = windows_tree(root, "hip", Some(main));
    let shape = install.join("hip/shapes/q4_lite/engine/0.1.84-windows");
    if let Some(text) = own {
        std::fs::write(shape.join("BUILD.json"), text).expect("the shape's BUILD.json");
    }
    let mut profile = swift_profile();
    profile.extend(map(&[("shape", "q4_lite")]));
    let out = render_on(
        Layout::Windows,
        root,
        &install,
        "hip",
        &profile,
        &swift_shadow(),
    );
    (install.join("hip/engine"), shape, out)
}

#[test]
fn s10f3_1_a_shape_without_lib_dirs_gets_the_main_engines() {
    for own in [None, Some(r#"{"version":"0.1.84"}"#)] {
        let root = tempfile::tempdir().expect("temp dir");
        let (engine, _, out) = windows_shape_render(root.path(), BUILD_JSON, own);
        let json = json_of(&out.expect("the render"));
        let dirs: Vec<&Path> = json["lib_dirs"]
            .as_array()
            .expect("lib_dirs")
            .iter()
            .map(path_of)
            .collect();
        assert_eq!(dirs, [engine.join("rocm").join("bin")], "own: {own:?}");
    }
}

#[test]
fn s10f3_2_a_shapes_own_lib_dirs_are_used_as_they_are() {
    for (own, names) in [
        (r#"{"lib_dirs":["own/bin"]}"#, vec!["own/bin"]),
        (r#"{"lib_dirs":[]}"#, vec![]),
    ] {
        let root = tempfile::tempdir().expect("temp dir");
        let (_, shape, out) = windows_shape_render(root.path(), BUILD_JSON, Some(own));
        let json = json_of(&out.expect("the render"));
        let dirs: Vec<&Path> = json["lib_dirs"]
            .as_array()
            .expect("lib_dirs")
            .iter()
            .map(path_of)
            .collect();
        let expected: Vec<PathBuf> = names.iter().map(|name| shape.join(name)).collect();
        assert_eq!(dirs, expected, "own: {own}");
    }
}

/// The way out of the folder stays refused, in the shape's file and in the main engine's.
#[test]
fn s10f3_3_a_shapes_lib_dirs_out_of_the_folder_are_refused() {
    for bad in ["/abs", "../x"] {
        let build = serde_json::json!({ "lib_dirs": [bad] }).to_string();
        for (main, own) in [(BUILD_JSON, Some(build.as_str())), (build.as_str(), None)] {
            let root = tempfile::tempdir().expect("temp dir");
            let (_, _, out) = windows_shape_render(root.path(), main, own);
            let refusal = match out {
                Err(refusal) => refusal,
                Ok(render) => panic!("{bad:?} is accepted, own {own:?}: {render}"),
            };
            assert_eq!(refusal.key, "strata-lib-dir", "{:?}", refusal.values);
        }
    }
}

/// The Linux layout reads no `BUILD.json` and keeps its bytes: it is what `render_run` gives
/// where it is the host's (on Windows `render_run` is the other layout).
#[cfg(not(windows))]
#[test]
fn s10b_17_the_linux_layout_is_the_render_as_before() {
    let root = tempfile::tempdir().expect("temp dir");
    let install = install_tree(root.path(), "hip");
    std::fs::write(install.join("hip/engine/BUILD.json"), BUILD_JSON).expect("BUILD.json");
    let server = "[Server]\nBackend = hip\n";
    let linux = render_on(
        Layout::Linux,
        root.path(),
        &install,
        "hip",
        &swift_profile(),
        &swift_shadow(),
    )
    .expect("the render");
    let before = render_with(
        root.path(),
        &install,
        server,
        &["hip"],
        &swift_profile(),
        &swift_shadow(),
        "swift-profile",
    )
    .expect("the render");
    assert_eq!(linux, before);
    assert_eq!(json_of(&linux)["lib_dirs"], serde_json::json!([]));
}

fn launch(backend: &str, shutdown: Option<i32>) -> WindowsLaunch {
    let server = StrataServer {
        backend: backend.to_string(),
        shutdown_timeout: shutdown,
        ..StrataServer::default()
    };
    windows_launch(
        Path::new("install"),
        Path::new("state/swift/run@swift.json"),
        "127.0.0.1",
        8581,
        &server,
        Path::new("state/swift"),
    )
}

fn env_of(launch: &WindowsLaunch) -> BTreeMap<&str, &str> {
    let map: BTreeMap<&str, &str> = launch.env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    assert_eq!(map.len(), launch.env.len(), "a variable is set twice");
    map
}

#[test]
fn s10b_20_the_launch_runs_the_private_python_in_the_terminal_folder() {
    let got = launch("hip", Some(120));
    let current = Path::new("install").join("hip/terminal/current");
    assert_eq!(got.program, current.join("python/python.exe"));
    assert_eq!(got.cwd, current);
    let run = Path::new("state/swift/run@swift.json")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        got.args,
        [
            "-m",
            "serve.server",
            "--engine",
            "strata",
            "--config",
            run.as_str(),
            "--host",
            "127.0.0.1",
            "--port",
            "8581",
            "--offline",
            "--shutdown-timeout",
            "120",
            "--owner-fd",
            "0",
        ]
    );
    let unset = launch("hip", None);
    let at = unset.args.iter().position(|a| a == "--shutdown-timeout");
    assert_eq!(at.map(|i| unset.args[i + 1].as_str()), Some("30"));
}

#[test]
fn s10b_21_the_launch_environment_is_private_and_never_downloads() {
    let got = launch("hip", None);
    let home = Path::new("state/swift")
        .join("home")
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        env_of(&got),
        BTreeMap::from([
            ("PYTHONUTF8", "1"),
            ("PYTHONNOUSERSITE", "1"),
            ("STRATA_NO_ACQUIRE", "1"),
            ("LOCALAPPDATA", home.as_str()),
            ("APPDATA", home.as_str()),
        ])
    );
    let mut removed = got.env_remove.clone();
    removed.sort_unstable();
    assert_eq!(removed, ["PYTHONHOME", "PYTHONPATH"]);
}

// PLAN.md 13c: the RAM floor of the conversation cache, `--conversation-cache-min-free-mib`
// (the engine's own usage text: a nonnegative integer).

/// CF1: a configuration takes the key, zero included.
#[test]
fn cf1_shadow_save_takes_the_conversation_cache_floor() {
    for value in ["0", "4096"] {
        entry_values(&entry(&[("conversation-cache-min-free-mib", value)]))
            .expect("CF1: the Shadow save takes the floor");
    }
}

/// CF2: the floor is a whole, non-negative number of MiB.
#[test]
fn cf2_the_conversation_cache_floor_is_a_nonnegative_whole_number() {
    for value in ["-1", "x", "1.5"] {
        let refusal = entry_values(&entry(&[("conversation-cache-min-free-mib", value)]))
            .expect_err("CF2: a nonsense floor is refused");
        assert_eq!(refusal.key, "not-whole-number-in-range", "CF2: {value}");
    }
}

/// CF3: the floor renders as the engine's flag with its value.
#[test]
fn cf3_the_conversation_cache_floor_renders_as_its_flag() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path(), "hip");
    let mut shadow = swift_shadow();
    shadow.insert(
        "conversation-cache-min-free-mib".to_string(),
        "4096".to_string(),
    );
    let text = render_with(
        root.path(),
        &install,
        SERVER,
        &["hip"],
        &swift_profile(),
        &shadow,
        "swift-profile",
    )
    .expect("CF3: the render");
    let args = sh2_args(Ok(text));
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--conversation-cache-min-free-mib", "4096"]),
        "CF3: {args:?}"
    );
}

// NM4a (brief 126, section 3; ARCHITECTURE.md, "The shape engines").

/// NM126.1: at the render, `kv` whatever its value and a `layer-split` other than exactly `auto`
/// are refused on nemochonk; `auto` renders, and another shape keeps both.
#[test]
fn nm126_1_kv_and_a_layer_split_are_refused_on_nemochonk() {
    let render = |shadow: &[(&str, &str)]| {
        sh2_render(
            "nemochonk",
            "strata-nemochonk",
            &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
            shadow,
        )
    };
    for (key, value) in [
        ("kv", "bf16"),
        ("kv", "q8_0"),
        ("kv", "q4_0"),
        ("layer-split", "22"),
        ("layer-split", "AUTO"),
        ("layer-split", ""),
    ] {
        let refusal = match render(&[(key, value)]) {
            Err(refusal) => refusal,
            Ok(run) => panic!("NM126.1: {key} = {value:?} renders: {run}"),
        };
        assert_eq!(refusal.key, "strata-shape-key", "{key} = {value:?}");
        assert_eq!(refusal.values, strs(&[key, "nemochonk"]), "{value:?}");
    }
    render(&[("layer-split", "auto")]).expect("NM126.1: auto is accepted");
    sh2_render(
        "default",
        "strata",
        &[("pack", "/m/pack"), ("native", "/m/n.gguf")],
        &[("layer-split", "22"), ("kv", "int8")],
    )
    .expect("NM126.1: the default shape keeps both");
}

const WHOLE_KEYS: [(&str, &str); 3] = [
    ("max-context", "1"),
    ("conversation-cache-mib", "0"),
    ("conversation-cache-slots", "0"),
];

/// Whole-number rule: a new or changed value that is no whole number in the key's range is refused
/// with the key, the value and the range.
#[test]
fn nm4a_a_changed_value_that_is_no_whole_number_in_range_is_refused() {
    for (key, low) in WHOLE_KEYS {
        let mut bad = vec!["16 GiB", "auto", "-1", "1.5", "2147483648", "131072 tokens"];
        if low == "1" {
            bad.push("0");
        }
        for value in bad {
            for held in [map(&[]), map(&[(key, "4096")]), map(&[(key, "x")])] {
                let refusal = match check_changed_whole_numbers(&map(&[(key, value)]), &held) {
                    Err(refusal) => refusal,
                    Ok(()) => panic!("{key} = {value:?} over {held:?} is accepted"),
                };
                assert_eq!(refusal.key, "not-whole-number-in-range", "{key} {value:?}");
                assert_eq!(refusal.values, strs(&[key, value, low, "2147483647"]));
            }
        }
    }
}

/// Whole-number rule: the bounds are accepted, an unchanged held value is not judged, and a
/// cleared key is not judged.
#[test]
fn nm4a_bounds_unchanged_and_cleared_values_are_accepted() {
    for (key, low) in WHOLE_KEYS {
        for value in [low, "2147483647"] {
            check_changed_whole_numbers(&map(&[(key, value)]), &map(&[]))
                .unwrap_or_else(|r| panic!("{key} = {value}: {r:?}"));
        }
        let held = map(&[(key, "131072 tokens")]);
        check_changed_whole_numbers(&held, &held).unwrap_or_else(|r| panic!("{key}: {r:?}"));
        check_changed_whole_numbers(&map(&[]), &held).unwrap_or_else(|r| panic!("{key}: {r:?}"));
    }
}

/// Guard: a held `131072 tokens` still passes the entry's value checks and renders as it is.
#[test]
fn nm4a_a_held_worded_context_still_renders() {
    entry_values(&entry(&[("max-context", "131072 tokens")])).expect("not judged here");
    let args = sh2_args(sh2_render(
        "nemochonk",
        "strata-nemochonk",
        &[("pack", "/m/n.strata"), ("tokenizer", "/m/tok")],
        &[("max-context", "131072 tokens")],
    ));
    assert_eq!(
        args,
        strs(&["--model", "/m/n.strata", "--ctx", "131072 tokens"])
    );
}
