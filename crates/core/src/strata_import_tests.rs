//! S8b (`ARCHITECTURE.md`, "Import of a `strata.conf`", (9), the mapping table and the refusals): the
//! pure map of a conf and its `PROFILE` run config. Every fixture is written by hand from the design's
//! key lists; the node's own conf and run config are never read (they hold an API key).

use super::{import, Imported};
use crate::checks::Refusal;
use crate::strata_cfg::{self, RunInputs};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The API key of the fixture: a sentinel no output may hold.
const SENTINEL: &str = "SENTINEL-API-KEY-DO-NOT-CARRY";
const MODEL: &str = "swift-qwen4-35b-a3b-q8_k_xl";
const FOLDER: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl";
const PACK: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/pack";
const NATIVE: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/swift.gguf";
const PLE: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/ple.gguf";
const EXPERTS: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/experts.json";
const DENSE: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/dense.gguf";
const SAVE: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/experts-learnt.json";
const TOKENIZER: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/tokenizer";

/// The conf of the fixture, the ten keys of the live conf by name, with values written by hand.
fn conf_text() -> String {
    format!(
        "HOST=127.0.0.1\nPORT=8580\nALLOWED_HOSTS=localhost,127.0.0.1\nMODEL_NAME={MODEL}\n\
         LOG=/var/log/strata/strata.log\nANSWER_ROOM=off\nREASONING_CLOSE_RETRY=on\n\
         PROFILE={FOLDER}/swift-run-config.json\nAPI_KEY={SENTINEL}\nENV_STRATA_PLE_AUTO_RAM=0\n"
    )
}

/// The argv of the fixture's `args`, in S5's flag order (`FLAGS`, `FLAGS_AFTER`, `FLAGS_LAST`).
fn fixture_args() -> Vec<String> {
    [
        "--pack",
        PACK,
        "--native",
        NATIVE,
        "--ple-gguf",
        PLE,
        "--expert-profile",
        EXPERTS,
        "--expert-cache",
        "auto",
        "--prefill",
        "2048",
        "--spec",
        "4",
        "--spec-min-p",
        "0.5",
        "--max-context",
        "262144",
        "--kv",
        "int8",
        "--native-dense-gguf",
        DENSE,
        "--vram-reserve-mib",
        "700",
        "--conversation-cache-mib",
        "12288",
        "--conversation-cache-slots",
        "4",
        "--mmap-experts",
        "--expert-profile-save",
        SAVE,
        "--adapt-every",
        "8",
        "--adapt-swaps",
        "2",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// The `PROFILE` run config of the fixture: the live key names, the sentinel as its `api_key`.
fn run_config() -> Value {
    json!({
        "exe": "/opt/strata-hip/engine/strata",
        "backend": "hip",
        "cwd": "/opt/strata-hip/terminal/current",
        "lib_dirs": [],
        "open_browser": false,
        "gpus_asked": true,
        "host": "127.0.0.1",
        "port": 8580,
        "log": "/var/log/strata/strata.log",
        "api_key": SENTINEL,
        "model_name": MODEL,
        "allowed_hosts": ["localhost"],
        "parallel": 2,
        "answer_room": false,
        "reasoning_close_retry": true,
        "env": { "STRATA_PLE_AUTO_RAM": "0" },
        "gpu": [0, 1],
        "layer_split": 22,
        "arch": "qwen4exp_q4_lite",
        "tokenizer": TOKENIZER,
        "sampling": { "temperature": 0.7, "top_p": 0.8, "top_k": 20, "min_p": 0.05 },
        "reasoning_effort": "high",
        "args": fixture_args(),
    })
}

/// `pairs` as the map the import returns.
fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The `args` of a run config variant, as strings.
fn args_of(run: &Value) -> Vec<String> {
    run["args"]
        .as_array()
        .expect("args is an array")
        .iter()
        .map(|a| a.as_str().expect("an arg is a string").to_string())
        .collect()
}

/// `run` with `items` appended to its `args`.
fn with_args(mut run: Value, items: &[&str]) -> Value {
    let args = run["args"].as_array_mut().expect("args is an array");
    args.extend(items.iter().map(|s| json!(s)));
    run
}

/// The refusal of an import that must refuse; an accepted import is a failed expectation.
fn refused(conf: &str, run: &Value) -> Refusal {
    match import(conf, &run.to_string()) {
        Ok(imported) => panic!("the import accepted it, expected a refusal: {imported:?}"),
        Err(refusal) => refusal,
    }
}

/// The refusal has `key`, names `named` in its values, and holds none of the `unseen` values.
fn assert_refusal(refusal: &Refusal, key: &str, named: &str, unseen: &[&str]) {
    assert_eq!(refusal.key, key, "the refusal: {refusal:?}");
    assert!(
        refusal.values.iter().any(|v| v.contains(named)),
        "the refusal names `{named}`: {refusal:?}"
    );
    for value in unseen {
        assert!(
            refusal.values.iter().all(|v| !v.contains(value)),
            "the refusal holds the value `{value}`: {refusal:?}"
        );
    }
}

/// The install of one backend under `root`: its engine and its terminal's `current` link.
fn install_tree(root: &Path) -> PathBuf {
    let install = root.join("strata");
    let base = install.join("hip");
    std::fs::create_dir_all(base.join("engine")).expect("engine folder");
    std::fs::write(base.join("engine/strata"), "").expect("engine");
    let terminal = base.join("terminal");
    std::fs::create_dir_all(terminal.join("0.1.80")).expect("terminal version");
    #[cfg(unix)]
    std::os::unix::fs::symlink("0.1.80", terminal.join("current")).expect("current");
    #[cfg(not(unix))]
    std::fs::create_dir_all(terminal.join("current")).expect("current");
    install
}

/// S8b.1: the live-shaped fixture maps to the three key lists and the name; the address and the
/// API key are not carried; the conf's AllowedHosts wins over the run config's.
#[test]
fn strata_import_1_the_live_shaped_fixture_maps_to_the_key_lists() {
    let imported = import(&conf_text(), &run_config().to_string()).expect("the fixture imports");
    assert_eq!(imported.name, MODEL, "the served name is MODEL_NAME");
    assert_eq!(
        imported.server,
        map(&[
            ("Name", MODEL),
            ("Backend", "hip"),
            ("Parallel", "2"),
            ("AllowedHosts", "localhost,127.0.0.1"),
            ("AnswerRoom", "off"),
            ("ReasoningCloseRetry", "on"),
        ]),
        "the server profile's keys"
    );
    assert_eq!(
        imported.model,
        map(&[
            ("shape", "default"),
            ("arch", "qwen4exp_q4_lite"),
            ("pack", PACK),
            ("native", NATIVE),
            ("ple-gguf", PLE),
            ("expert-profile", EXPERTS),
            ("native-dense-gguf", DENSE),
            ("spec", "4"),
            ("spec-min-p", "0.5"),
            ("tokenizer", TOKENIZER),
            ("temperature", "0.7"),
            ("top-p", "0.8"),
            ("top-k", "20"),
            ("min-p", "0.05"),
            ("reasoning-effort", "high"),
        ]),
        "the model profile's keys: no expert-profile-save, the learning is the Shadow's"
    );
    assert_eq!(
        imported.shadow,
        map(&[
            ("ple-io", "direct"),
            ("expert-profile-learn", "on"),
            ("mmap-experts", "true"),
            ("gpu", "0,1"),
            ("layer-split", "22"),
            ("expert-cache", "auto"),
            ("prefill", "2048"),
            ("max-context", "262144"),
            ("kv", "int8"),
            ("vram-reserve-mib", "700"),
            ("conversation-cache-mib", "12288"),
            ("conversation-cache-slots", "4"),
            ("adapt-every", "8"),
            ("adapt-swaps", "2"),
        ]),
        "the one Shadow's keys: no same-as, no enabled, no address"
    );
}

/// S8b.2: the API key is in no output field. Positive control first: the API key and the address are
/// named as dropped, so the absence below is not green by an empty output.
#[test]
fn strata_import_2_the_api_key_is_in_no_output_field() {
    let imported = import(&conf_text(), &run_config().to_string()).expect("the fixture imports");
    let dropped: Vec<&str> = imported.dropped.iter().map(|(k, _)| k.as_str()).collect();
    assert!(
        dropped.contains(&"API_KEY"),
        "the conf's API_KEY is dropped: {dropped:?}"
    );
    assert!(
        dropped.contains(&"api_key"),
        "the run config's api_key is dropped: {dropped:?}"
    );
    assert!(
        dropped.contains(&"HOST") && dropped.contains(&"PORT"),
        "{dropped:?}"
    );
    let output = format!("{imported:?}");
    assert!(
        !output.contains(SENTINEL),
        "the sentinel is in the import: {output}"
    );
}

/// S8b.3: S5's render of the import equals the fixture's args, except the value of the save (it
/// becomes the instance's own state file) and `--ple-io direct`, which the env mapping adds after
/// `--conversation-cache-slots`.
#[test]
fn strata_import_3_the_render_equals_the_fixture_args_with_ple_io_direct() {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path());
    let imported = import(&conf_text(), &run_config().to_string()).expect("the fixture imports");
    let server_text: String = std::iter::once("[Server]\n".to_string())
        .chain(imported.server.iter().map(|(k, v)| format!("{k} = {v}\n")))
        .collect();
    let server = strata_cfg::server_from_ini(&server_text, &["hip"]).expect("the server profile");
    let models = root.path().join("models");
    let state = root.path().join("state");
    let text = strata_cfg::render_run(&RunInputs {
        id: "swift",
        server: &server,
        host: "127.0.0.1",
        port: 23620,
        original_id: "imported",
        profile: &imported.model,
        shadow: &imported.shadow,
        models: &models,
        install: &install,
        state: &state,
    })
    .expect("the render of the import");
    assert!(
        !text.contains(SENTINEL),
        "the sentinel is in the run config: {text}"
    );

    let rendered: Value = serde_json::from_str(&text).expect("the run config is JSON");
    let got: Vec<String> = args_of(&rendered);
    let state_file = state
        .join("expert-profile-imported.bin")
        .to_string_lossy()
        .into_owned();
    let save_at = got
        .iter()
        .position(|a| a == "--expert-profile-save")
        .expect("learning writes --expert-profile-save");
    assert_eq!(
        got[save_at + 1],
        state_file,
        "the save is the model's own file in the instance's state folder"
    );

    let mut want = fixture_args();
    let want_save = want
        .iter()
        .position(|a| a == "--expert-profile-save")
        .expect("the fixture saves");
    want.drain(want_save..want_save + 2);
    let slots = want
        .iter()
        .position(|a| a == "--conversation-cache-slots")
        .expect("the fixture has slots");
    want.insert(slots + 2, "--ple-io".to_string());
    want.insert(slots + 3, "direct".to_string());

    let mut got_rest = got.clone();
    got_rest.drain(save_at..save_at + 2);
    assert_eq!(
        got_rest, want,
        "the args of the render, the save's value set aside"
    );
}

/// S8b.4: a conf key outside the lists is refused by name, and its value is not in the refusal.
#[test]
fn strata_import_4_a_conf_key_outside_the_lists_is_refused_by_name() {
    let conf = format!("{}CORS_ORIGINS=https://cors-value.invalid\n", conf_text());
    let refusal = refused(&conf, &run_config());
    assert_refusal(
        &refusal,
        "strata-import-key",
        "CORS_ORIGINS",
        &["cors-value"],
    );
}

/// S8b.5: a run config key outside the lists (a program the profile would start) is refused by name.
#[test]
fn strata_import_5_a_run_config_key_outside_the_lists_is_refused_by_name() {
    let mut run = run_config();
    run["mcp_servers"] = json!([{ "url": "http://mcp-value.invalid" }]);
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-key", "mcp_servers", &["mcp-value"]);
}

/// S8b.6: a flag outside S5's lists is refused by name.
#[test]
fn strata_import_6_a_flag_outside_the_lists_is_refused_by_name() {
    let run = with_args(run_config(), &["--resident-budget-gib", "8192"]);
    let refusal = refused(&conf_text(), &run);
    assert_refusal(
        &refusal,
        "strata-import-flag",
        "--resident-budget-gib",
        &["8192"],
    );
}

/// S8b.7: a flag given twice is refused by name.
#[test]
fn strata_import_7_a_repeated_flag_is_refused_by_name() {
    let run = with_args(run_config(), &["--spec", "7"]);
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-twice", "spec", &[]);
}

/// S8b.8: an `ENV_` name the import does not map is refused by the name, not its value.
#[test]
fn strata_import_8_an_env_name_outside_the_list_is_refused_by_name() {
    let conf = format!("{}ENV_STRATA_FOO=bar-value\n", conf_text());
    let refusal = refused(&conf, &run_config());
    assert_refusal(&refusal, "strata-import-env", "STRATA_FOO", &["bar-value"]);
}

/// S8b.9: a model key beside `PROFILE` (`PACK`) is refused by name, as strata-start refuses it.
#[test]
fn strata_import_9_a_model_key_beside_profile_is_refused_by_name() {
    let conf = format!("{}PACK=/models/x-pack-value\n", conf_text());
    let refusal = refused(&conf, &run_config());
    assert_refusal(&refusal, "strata-import-key", "PACK", &["x-pack-value"]);
}

/// S8b.10: a conf without `PROFILE` is refused: the older confs need flags outside the lists.
#[test]
fn strata_import_10_a_conf_without_profile_is_refused() {
    let conf: String = conf_text()
        .lines()
        .filter(|line| !line.starts_with("PROFILE="))
        .map(|line| format!("{line}\n"))
        .collect();
    let refusal = refused(&conf, &run_config());
    assert_eq!(refusal.key, "strata-import-no-profile", "{refusal:?}");
    assert!(
        refusal.values.iter().all(|v| !v.contains(SENTINEL)),
        "{refusal:?}"
    );
}

/// S8b.11: a conf BACKEND that differs from the run config's backend is refused by name.
#[test]
fn strata_import_11_a_backend_that_differs_from_the_run_config_is_refused() {
    let conf = format!("{}BACKEND=cuda\n", conf_text());
    let refusal = refused(&conf, &run_config());
    assert_refusal(&refusal, "strata-import-backend", "BACKEND", &["cuda"]);
}

/// S8b.12: an `exe` that is neither `shapes/<shape>/engine/...` nor `engine/strata` is refused by name.
#[test]
fn strata_import_12_an_exe_without_shapes_or_engine_is_refused() {
    let mut run = run_config();
    run["exe"] = json!("/opt/strata-hip/bin/strata");
    let refusal = refused(&conf_text(), &run);
    assert_refusal(
        &refusal,
        "strata-import-exe",
        "exe",
        &["/opt/strata-hip/bin"],
    );
}

/// S8b.13: `ple-io` given both by the env mapping and by its flag is refused by name.
#[test]
fn strata_import_13_ple_io_from_env_and_from_its_flag_is_refused() {
    let run = with_args(run_config(), &["--ple-io", "ram"]);
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-twice", "ple-io", &["ram"]);
}

const MMPROJ: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/mmproj.gguf";
const MTP: &str = "/var/lib/strata/models/swift-qwen4-35b-a3b-q8_k_xl/mtp.gguf";

/// The import of a fixture that must be accepted.
fn import_ok(conf: &str, run: &Value) -> Imported {
    import(conf, &run.to_string()).expect("the fixture imports")
}

/// The refusal of a run config given as text (for the texts that are not JSON objects).
fn refused_text(conf: &str, run_text: &str) -> Refusal {
    match import(conf, run_text) {
        Ok(imported) => panic!("the import accepted it, expected a refusal: {imported:?}"),
        Err(refusal) => refusal,
    }
}

/// `conf_text()` with the line of `key` set to `value` (appended when absent).
fn conf_set(key: &str, value: &str) -> String {
    let prefix = format!("{key}=");
    let mut lines: Vec<String> = Vec::new();
    let mut found = false;
    for line in conf_text().lines() {
        if line.starts_with(&prefix) {
            lines.push(format!("{key}={value}"));
            found = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !found {
        lines.push(format!("{key}={value}"));
    }
    lines.join("\n") + "\n"
}

/// `conf_text()` without the lines that start with `prefix`.
fn conf_without(prefix: &str) -> String {
    conf_text()
        .lines()
        .filter(|line| !line.starts_with(prefix))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// S8b.14: an empty ALLOWED_HOSTS is unset: the run config's list stays.
#[test]
fn strata_import_14_an_empty_allowed_hosts_keeps_the_run_list() {
    let imported = import_ok(&conf_set("ALLOWED_HOSTS", ""), &run_config());
    assert_eq!(
        imported.server.get("AllowedHosts").map(String::as_str),
        Some("localhost"),
        "{:?}",
        imported.server
    );
}

/// SE6c (red): a run config with `allowed_hosts: []` and no conf ALLOWED_HOSTS imports, and the
/// server profile it writes holds no `AllowedHosts` line (an empty value is refused as text).
#[test]
fn se6c_an_empty_allowed_hosts_list_inserts_no_line() {
    let mut run = run_config();
    run["allowed_hosts"] = json!([]);
    let imported = import_ok(&conf_without("ALLOWED_HOSTS"), &run);
    assert!(
        !imported.server.contains_key("AllowedHosts"),
        "SE6c: no AllowedHosts for an empty list, got {:?}",
        imported.server
    );
}

/// S8b.15: an empty ANSWER_ROOM is unset: the run config's switch stays.
#[test]
fn strata_import_15_an_empty_answer_room_keeps_the_run_switch() {
    let imported = import_ok(&conf_set("ANSWER_ROOM", ""), &run_config());
    assert_eq!(
        imported.server.get("AnswerRoom").map(String::as_str),
        Some("off"),
        "{:?}",
        imported.server
    );
}

/// S8b.16: an empty REASONING_CLOSE_RETRY is unset: the run config's switch stays.
#[test]
fn strata_import_16_an_empty_reasoning_close_retry_keeps_the_run_switch() {
    let imported = import_ok(&conf_set("REASONING_CLOSE_RETRY", ""), &run_config());
    assert_eq!(
        imported
            .server
            .get("ReasoningCloseRetry")
            .map(String::as_str),
        Some("on"),
        "{:?}",
        imported.server
    );
}

/// S8b.17: an empty MODEL_NAME is unset: the run config's model_name is the served name.
#[test]
fn strata_import_17_an_empty_model_name_keeps_the_run_model_name() {
    let mut run = run_config();
    run["model_name"] = json!("run-model-name");
    let imported = import_ok(&conf_set("MODEL_NAME", ""), &run);
    assert_eq!(imported.name, "run-model-name");
    assert_eq!(
        imported.server.get("Name").map(String::as_str),
        Some("run-model-name")
    );
    assert!(
        !imported.model.contains_key("display-name"),
        "the served name is the create's `name`, never a value: {:?}",
        imported.model
    );
}

/// S8b.18: MODEL_NAME in the conf wins over the run config's model_name.
#[test]
fn strata_import_18_the_conf_model_name_wins_over_the_run_model_name() {
    let mut run = run_config();
    run["model_name"] = json!("run-model-name");
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(
        imported.name, MODEL,
        "the conf's MODEL_NAME is the served name"
    );
}

/// S8b.19: with neither MODEL_NAME nor model_name the served name is `strata`.
#[test]
fn strata_import_19_no_model_name_anywhere_is_strata() {
    let mut run = run_config();
    run.as_object_mut().expect("an object").remove("model_name");
    let imported = import_ok(&conf_without("MODEL_NAME="), &run);
    assert_eq!(imported.name, "strata");
    assert_eq!(
        imported.server.get("Name").map(String::as_str),
        Some("strata")
    );
    assert!(
        !imported.model.contains_key("display-name"),
        "the served name is the create's `name`, never a value: {:?}",
        imported.model
    );
}

/// S8b.20: ANSWER_ROOM in the conf wins over the run config's answer_room.
#[test]
fn strata_import_20_the_conf_answer_room_wins_over_the_run_config() {
    let imported = import_ok(&conf_set("ANSWER_ROOM", "on"), &run_config());
    assert_eq!(
        imported.server.get("AnswerRoom").map(String::as_str),
        Some("on"),
        "run config says false"
    );
}

/// S8b.21: REASONING_CLOSE_RETRY in the conf wins over the run config's reasoning_close_retry.
#[test]
fn strata_import_21_the_conf_reasoning_close_retry_wins_over_the_run_config() {
    let imported = import_ok(&conf_set("REASONING_CLOSE_RETRY", "off"), &run_config());
    assert_eq!(
        imported
            .server
            .get("ReasoningCloseRetry")
            .map(String::as_str),
        Some("off"),
        "run config says true"
    );
}

/// S8b.22: a conf switch other than on or off (`true`) is refused, naming the key.
#[test]
fn strata_import_22_a_conf_switch_that_is_not_on_or_off_is_refused() {
    let refusal = refused(&conf_set("ANSWER_ROOM", "true"), &run_config());
    assert!(
        refusal.values.iter().any(|v| v.contains("ANSWER_ROOM")),
        "the refusal names ANSWER_ROOM: {refusal:?}"
    );
}

/// S8b.23: a conf switch is on or off in any letter case.
#[test]
fn strata_import_23_a_conf_switch_is_read_in_any_letter_case() {
    let imported = import_ok(&conf_set("REASONING_CLOSE_RETRY", "ON"), &run_config());
    assert_eq!(
        imported
            .server
            .get("ReasoningCloseRetry")
            .map(String::as_str),
        Some("on")
    );
}

/// S8b.24: a conf key given twice keeps the last value (the engine's dict).
#[test]
fn strata_import_24_a_repeated_conf_key_keeps_the_last_value() {
    let conf = format!("{}ANSWER_ROOM=on\n", conf_text());
    let imported = import_ok(&conf, &run_config());
    assert_eq!(
        imported.server.get("AnswerRoom").map(String::as_str),
        Some("on"),
        "the later ANSWER_ROOM=on wins over ANSWER_ROOM=off"
    );
}

/// A run config with a vision object and the bare `--vision` flag of the live shape.
fn with_vision(vision: Value) -> Value {
    let mut run = run_config();
    run["vision"] = vision;
    with_args(run, &["--vision"])
}

/// S8b.25: a vision of gpu true is the Shadow's `gpu`, its mmproj is the model's.
#[test]
fn strata_import_25_a_gpu_vision_is_the_shadow_gpu_and_the_model_mmproj() {
    let run = with_vision(json!({ "model": NATIVE, "mmproj": MMPROJ, "gpu": true }));
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(
        imported.shadow.get("vision").map(String::as_str),
        Some("gpu")
    );
    assert_eq!(
        imported.model.get("mmproj").map(String::as_str),
        Some(MMPROJ)
    );
}

/// S8b.26: a vision that is not gpu true (false, or unset) is the Shadow's cpu.
#[test]
fn strata_import_26_a_vision_that_is_not_gpu_true_is_cpu() {
    let off = import_ok(
        &conf_text(),
        &with_vision(json!({ "model": NATIVE, "mmproj": MMPROJ, "gpu": false })),
    );
    let unset = import_ok(
        &conf_text(),
        &with_vision(json!({ "model": NATIVE, "mmproj": MMPROJ })),
    );
    assert_eq!(
        off.shadow.get("vision").map(String::as_str),
        Some("cpu"),
        "gpu false"
    );
    assert_eq!(
        unset.shadow.get("vision").map(String::as_str),
        Some("cpu"),
        "gpu unset"
    );
}

/// S8b.27: a vision model other than the --native model is refused by name, not by its value.
#[test]
fn strata_import_27_a_vision_model_that_differs_from_native_is_refused_by_name() {
    let run = with_vision(json!({
        "model": "/models/SENTINEL-VISION-MODEL.gguf",
        "mmproj": MMPROJ,
        "gpu": true
    }));
    let refusal = refused(&conf_text(), &run);
    assert_refusal(
        &refusal,
        "strata-import-key",
        "vision.model",
        &["SENTINEL-VISION-MODEL"],
    );
}

/// S8b.28: a vision object without its model is refused by name, like a mismatch.
#[test]
fn strata_import_28_a_vision_without_its_model_is_refused_by_name() {
    let run = with_vision(json!({ "mmproj": MMPROJ, "gpu": true }));
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-key", "vision.model", &[]);
}

/// S8b.29: a vision gpu that is not a boolean is refused by name.
#[test]
fn strata_import_29_a_vision_gpu_that_is_not_a_boolean_is_refused_by_name() {
    let run = with_vision(json!({ "model": NATIVE, "mmproj": MMPROJ, "gpu": "yes" }));
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-key", "vision.gpu", &["yes"]);
}

/// S8b.30: the bare --vision flag with no vision object is refused by name.
#[test]
fn strata_import_30_a_bare_vision_flag_without_a_vision_object_is_refused() {
    let run = with_args(run_config(), &["--vision"]);
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-key", "--vision", &[]);
}

/// S8b.31: qwen4_mtp is the model profile's mtp.
#[test]
fn strata_import_31_qwen4_mtp_is_the_model_mtp() {
    let mut run = run_config();
    run["qwen4_mtp"] = json!(MTP);
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(imported.model.get("mtp").map(String::as_str), Some(MTP));
}

/// S8b.32: qwen4_mtp beside an --mtp flag is refused, naming mtp.
#[test]
fn strata_import_32_qwen4_mtp_beside_the_mtp_flag_is_refused() {
    let mut run = with_args(run_config(), &["--mtp", MTP]);
    run["qwen4_mtp"] = json!(MTP);
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-twice", "mtp", &[]);
}

/// S8b.33: a conf line without `=` is refused, naming its line number.
#[test]
fn strata_import_33_a_conf_line_without_equals_is_refused_by_line() {
    let line = conf_text().lines().count() + 1;
    let conf = format!("{}NO EQUALS ON THIS LINE\n", conf_text());
    let refusal = refused(&conf, &run_config());
    assert_refusal(&refusal, "strata-import-key", &format!("line {line}"), &[]);
}

/// S8b.34: a run config that is not JSON is refused as bad, with no value in the refusal.
#[test]
fn strata_import_34_a_run_config_that_is_not_json_is_refused_as_bad() {
    let refusal = refused_text(
        &conf_text(),
        "{ this is not json SENTINEL-API-KEY-DO-NOT-CARRY",
    );
    assert_eq!(refusal.key, "strata-run-config-bad", "{refusal:?}");
    assert!(
        refusal.values.iter().all(|v| !v.contains(SENTINEL)),
        "{refusal:?}"
    );
}

/// S8b.35: a run config that is JSON but not an object is refused as bad.
#[test]
fn strata_import_35_a_run_config_that_is_not_an_object_is_refused_as_bad() {
    let refusal = refused_text(&conf_text(), "[1, 2, 3]");
    assert_eq!(refusal.key, "strata-run-config-bad", "{refusal:?}");
}

/// S8b.36: a sampling member outside the list is refused, naming sampling.<name>.
#[test]
fn strata_import_36_a_sampling_member_outside_the_list_is_refused_by_name() {
    let mut run = run_config();
    run["sampling"] = json!({ "top_x": 3 });
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-key", "sampling.top_x", &[]);
}

/// S8b.37: an exe under shapes/<shape>/engine gives that shape.
#[test]
fn strata_import_37_an_exe_under_shapes_gives_that_shape() {
    let mut run = run_config();
    run["exe"] =
        json!("/opt/strata-hip/shapes/q4_lite/engine/0.1.80-linux-x86_64-hip-framework/strata");
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(
        imported.model.get("shape").map(String::as_str),
        Some("q4_lite")
    );
}

const PKG: &str = "0.1.83-linux-x86_64-hip-framework";

fn shape_exe(shape: &str, file: &str) -> String {
    format!("/opt/strata-hip/shapes/{shape}/engine/{PKG}/{file}")
}

fn import_with_exe(exe: &str) -> Result<Imported, Refusal> {
    let mut run = run_config();
    run["exe"] = json!(exe);
    import(&conf_text(), &run.to_string())
}

/// SH2d.1: an exe named `strata-hy4` under `shapes/hy4/engine` gives the shape hy4.
#[test]
fn sh2d_1_a_strata_hy4_exe_gives_the_hy4_shape() {
    let imported = import_with_exe(&shape_exe("hy4", "strata-hy4")).expect("hy4 imports");
    assert_eq!(imported.model.get("shape").map(String::as_str), Some("hy4"));
}

/// SH2d.2: an exe named `strata-inkling` under `shapes/inkling2/engine` gives inkling2.
#[test]
fn sh2d_2_a_strata_inkling_exe_gives_the_inkling2_shape() {
    let imported =
        import_with_exe(&shape_exe("inkling2", "strata-inkling")).expect("inkling2 imports");
    assert_eq!(
        imported.model.get("shape").map(String::as_str),
        Some("inkling2")
    );
}

/// SH2d.3: hy4's folder with the engine file named `strata` is refused (hy4's file is `strata-hy4`).
#[test]
fn sh2d_3_a_hy4_folder_with_a_file_named_strata_is_refused() {
    let refusal = import_with_exe(&shape_exe("hy4", "strata")).expect_err("wrong file name");
    assert_eq!(refusal.key, "strata-import-exe");
}

/// SH2d.3b: inkling2's folder with `strata-hy4` is refused.
#[test]
fn sh2d_3b_an_inkling2_folder_with_the_hy4_file_is_refused() {
    let refusal =
        import_with_exe(&shape_exe("inkling2", "strata-hy4")).expect_err("wrong file name");
    assert_eq!(refusal.key, "strata-import-exe");
}

/// SH2d.4 (guard): q4_lite's `strata` and the general engine `engine/strata` are unchanged.
#[test]
fn sh2d_4_q4_lite_and_the_general_engine_are_unchanged() {
    let q4 = import_with_exe(&shape_exe("q4_lite", "strata")).expect("q4_lite imports");
    assert_eq!(q4.model.get("shape").map(String::as_str), Some("q4_lite"));
    let general = import_with_exe("/opt/strata-hip/engine/strata").expect("default imports");
    assert_eq!(
        general.model.get("shape").map(String::as_str),
        Some("default")
    );
}

/// SH2d.5: an exe named `strata-nemochonk` under `shapes/nemochonk/engine` gives the nemochonk
/// shape (its engine file is its own, as hy4's and inkling2's are).
#[test]
fn sh2d_5_a_strata_nemochonk_exe_gives_the_nemochonk_shape() {
    let run = nemochonk_run(&["--model", "/m/n.strata"]);
    let imported = import(&conf_text(), &run.to_string()).expect("nemochonk imports");
    assert_eq!(
        imported.model.get("shape").map(String::as_str),
        Some("nemochonk")
    );
}

// NM3 (ARCHITECTURE.md, "The shape engines", nemochonk's import; "Import" nemochonk additions):
// the shape-gated arg branch and the nemochonk run-config keys.

/// A nemochonk run config: the nemochonk exe and `args` in the engine's own vocabulary.
fn nemochonk_run(args: &[&str]) -> Value {
    let mut run = run_config();
    run["exe"] = json!(shape_exe("nemochonk", "strata-nemochonk"));
    run["args"] = Value::Array(args.iter().map(|a| json!(a)).collect());
    // The shared fixture's split is one nemochonk refuses (NM126.2).
    run.as_object_mut().expect("object").remove("layer_split");
    run
}

/// NM3: on nemochonk, --model maps to pack and --ctx to max-context.
#[test]
fn nm3_model_and_ctx_map_on_nemochonk() {
    let imported = import_ok(
        &conf_text(),
        &nemochonk_run(&["--model", "/m/n.strata", "--ctx", "262144"]),
    );
    assert_eq!(
        imported.model.get("shape").map(String::as_str),
        Some("nemochonk")
    );
    assert_eq!(
        imported.model.get("pack").map(String::as_str),
        Some("/m/n.strata")
    );
    assert_eq!(
        imported.shadow.get("max-context").map(String::as_str),
        Some("262144")
    );
}

/// NM3: an engine flag nemochonk does not take (--ids) stays strata-import-flag. The flag carries
/// a value, so the refusal can only come from the flag branch, not the missing-value check.
#[test]
fn nm3_an_unknown_flag_is_refused() {
    let refusal = refused(&conf_text(), &nemochonk_run(&["--ids", "3"]));
    assert_eq!(refusal.key, "strata-import-flag");
}

/// NM3 guard (green today): the branch is shape-gated, --model stays refused on another shape.
#[test]
fn nm3_model_is_refused_on_other_shapes() {
    let mut run = run_config();
    run["args"] = Value::Array(vec![json!("--model"), json!("/m/n.strata")]);
    let refusal = refused(&conf_text(), &run);
    assert_eq!(refusal.key, "strata-import-flag");
}

/// NM3 guard (green today): the run config key nemochonk_dmtp5 is refused (DMTP5 is skipped).
#[test]
fn nm3_nemochonk_dmtp5_is_refused() {
    let mut run = nemochonk_run(&["--model", "/m/n.strata"]);
    run["nemochonk_dmtp5"] = json!(true);
    let refusal = refused(&conf_text(), &run);
    assert_eq!(refusal.key, "strata-import-key");
}

/// NM3: the run config keys nemochonk_vision and nemochonk_vision_device map to M mmproj and E
/// vision.
#[test]
fn nm3_vision_keys_map() {
    let mut run = nemochonk_run(&["--model", "/m/n.strata"]);
    run["nemochonk_vision"] = json!("/m/Vision.strata");
    run["nemochonk_vision_device"] = json!("cpu");
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(
        imported.model.get("mmproj").map(String::as_str),
        Some("/m/Vision.strata")
    );
    assert_eq!(
        imported.shadow.get("vision").map(String::as_str),
        Some("cpu")
    );
}

/// NM3: a nemochonk_vision_device that is not cpu or gpu is strata-import-key naming the key.
#[test]
fn nm3_a_bad_vision_device_is_refused() {
    let mut run = nemochonk_run(&["--model", "/m/n.strata"]);
    run["nemochonk_vision"] = json!("/m/Vision.strata");
    run["nemochonk_vision_device"] = json!("auto");
    let refusal = refused(&conf_text(), &run);
    assert_eq!(refusal.key, "strata-import-key");
    assert!(
        refusal
            .values
            .iter()
            .any(|v| v.contains("nemochonk_vision_device")),
        "{refusal:?}"
    );
}

/// S8b.38: STRATA_PLE_AUTO_RAM=1 gives no ple-io (the engine's default policy).
#[test]
fn strata_import_38_ple_auto_ram_one_gives_no_ple_io() {
    let mut run = run_config();
    run["env"] = json!({ "STRATA_PLE_AUTO_RAM": "1" });
    let imported = import_ok(&conf_without("ENV_"), &run);
    assert!(
        !imported.shadow.contains_key("ple-io"),
        "{:?}",
        imported.shadow
    );
}

/// S8b.39: a run config key outside the list is refused by name, and its value (a sentinel) is not
/// in the refusal.
#[test]
fn strata_import_39_an_unknown_run_config_value_is_not_in_the_refusal() {
    let mut run = run_config();
    run["mystery_option"] = json!(SENTINEL);
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-key", "mystery_option", &[SENTINEL]);
}

/// S8c carried from the S8b review: a conf switch that is neither on nor off is refused without
/// its value (a sentinel): the refusal names the key, and no field of it holds the value.
#[test]
fn strata_import_40_a_conf_switch_value_is_not_echoed_in_the_refusal() {
    const SWITCH_SENTINEL: &str = "SWITCH-SENTINEL-7731";
    let refusal = refused(&conf_set("ANSWER_ROOM", SWITCH_SENTINEL), &run_config());
    assert!(
        refusal.values.iter().any(|v| v.contains("ANSWER_ROOM")),
        "the refusal names ANSWER_ROOM: {refusal:?}"
    );
    assert_eq!(refusal.key, "strata-import-switch", "{refusal:?}");
    let shown = format!("{refusal:?}").to_ascii_lowercase();
    assert!(
        !shown.contains(&SWITCH_SENTINEL.to_ascii_lowercase()),
        "the refusal echoes the switch's value: {refusal:?}"
    );
}

/// S8c carried from the S8b review: `ANSWER_ROOM=on` followed later by an empty `ANSWER_ROOM=`
/// leaves the key unset, so the run config's switch (`off`) applies, as strata-start's dict does.
#[test]
fn strata_import_41_an_empty_line_after_a_value_unsets_it() {
    let conf = format!("{}ANSWER_ROOM=\n", conf_set("ANSWER_ROOM", "on"));
    let imported = import_ok(&conf, &run_config());
    assert_eq!(
        imported.server.get("AnswerRoom").map(String::as_str),
        Some("off"),
        "the earlier `on` must not survive the empty line: {:?}",
        imported.server
    );
}

// NM6 (ARCHITECTURE.md, "The shape engines", nemochonk's RAM for parked conversations).

/// NM6c: the run config's user_args maps --ram-gib to the Shadow cap.
#[test]
fn nm6c_user_args_ram_gib_maps_to_the_shadow() {
    let mut run = nemochonk_run(&["--model", "/m/n.strata"]);
    run["user_args"] = json!(["--ram-gib", "12"]);
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(
        imported.shadow.get("ram-gib").map(String::as_str),
        Some("12")
    );
}

/// NM6c: any other flag in user_args is refused as an import flag.
#[test]
fn nm6c_user_args_refuse_any_other_flag() {
    let mut run = nemochonk_run(&["--model", "/m/n.strata"]);
    run["user_args"] = json!(["--ids", "3"]);
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-flag", "--ids", &["3"]);
}

/// NM6c: a user_args that is not a list of `--flag value` pairs is refused, never skipped.
#[test]
fn nm6c_malformed_user_args_are_refused() {
    for (user_args, key, named) in [
        (json!("--ram-gib 8"), "strata-import-key", "user_args"),
        (json!(["--ram-gib", 8]), "strata-import-key", "user_args"),
        (json!(["--ram-gib"]), "strata-import-flag", "--ram-gib"),
        (
            json!(["--ram-gib", "--x"]),
            "strata-import-flag",
            "--ram-gib",
        ),
        (json!(["8"]), "strata-import-flag", "argument 0"),
    ] {
        let mut run = nemochonk_run(&["--model", "/m/n.strata"]);
        run["user_args"] = user_args;
        assert_refusal(&refused(&conf_text(), &run), key, named, &["8"]);
    }
}

/// NM6c: args --ram-gib maps only on nemochonk; serve's vram flags stay refused.
#[test]
fn nm6c_args_ram_gib_is_shape_gated_and_vram_flags_stay_refused() {
    let imported = import_ok(
        &conf_text(),
        &nemochonk_run(&["--model", "/m/n.strata", "--ram-gib", "8"]),
    );
    assert_eq!(
        imported.shadow.get("ram-gib").map(String::as_str),
        Some("8")
    );

    let mut runs = vec![run_config()];
    for (shape, engine_file) in [
        ("q4_lite", "strata"),
        ("hy4", "strata-hy4"),
        ("inkling2", "strata-inkling"),
    ] {
        let mut run = run_config();
        run["exe"] = json!(shape_exe(shape, engine_file));
        runs.push(run);
    }
    for mut run in runs {
        run["args"] = json!(["--ram-gib", "0"]);
        let refusal = refused(&conf_text(), &run);
        assert_refusal(&refusal, "strata-import-flag", "--ram-gib", &["0"]);
    }

    for flag in ["--vram-gib", "--vram-gib1"] {
        let refusal = refused(&conf_text(), &nemochonk_run(&[flag, "7"]));
        assert_refusal(&refusal, "strata-import-flag", flag, &["7"]);
    }
}

/// NM6c: user_args --ram-gib is refused on every non-nemochonk shape.
#[test]
fn nm6c_user_args_ram_gib_is_refused_on_other_shapes() {
    let mut runs = vec![run_config()];
    for (shape, engine_file) in [
        ("q4_lite", "strata"),
        ("hy4", "strata-hy4"),
        ("inkling2", "strata-inkling"),
    ] {
        let mut run = run_config();
        run["exe"] = json!(shape_exe(shape, engine_file));
        runs.push(run);
    }
    for mut run in runs {
        run["user_args"] = json!(["--ram-gib", "0"]);
        let refusal = refused(&conf_text(), &run);
        assert_refusal(&refusal, "strata-import-flag", "--ram-gib", &["0"]);
    }
}

/// NM6c: Terminal's user override wins when args and user_args both carry --ram-gib.
#[test]
fn nm6c_user_args_ram_gib_overrides_the_args_value() {
    let mut run = nemochonk_run(&["--model", "/m/n.strata", "--ram-gib", "8"]);
    run["user_args"] = json!(["--ram-gib", "0"]);
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(
        imported.shadow.get("ram-gib").map(String::as_str),
        Some("0"),
        "NM6c: the user_args value overrides the args value"
    );
}

/// NM6c: a repeated --ram-gib is refused within args and within user_args, but not across them.
#[test]
fn nm6c_ram_gib_duplicates_are_refused_within_each_list() {
    let args_refusal = refused(
        &conf_text(),
        &nemochonk_run(&["--ram-gib", "8", "--ram-gib", "9"]),
    );
    assert_refusal(
        &args_refusal,
        "strata-import-twice",
        "--ram-gib",
        &["8", "9"],
    );

    let mut run = nemochonk_run(&[]);
    run["user_args"] = json!(["--ram-gib", "0", "--ram-gib", "8"]);
    let user_refusal = refused(&conf_text(), &run);
    assert_refusal(
        &user_refusal,
        "strata-import-twice",
        "--ram-gib",
        &["0", "8"],
    );
}

/// Render a nemochonk run config through the framework, then return its JSON for the import.
fn rendered_nemochonk(extra_shadow: &[(&str, &str)]) -> Value {
    let root = tempfile::tempdir().expect("tempdir");
    let install = install_tree(root.path());
    let folder = install.join("hip/shapes/nemochonk/engine").join(PKG);
    std::fs::create_dir_all(&folder).expect("nemochonk engine folder");
    std::fs::write(folder.join("strata-nemochonk"), "").expect("nemochonk engine");
    let server = strata_cfg::server_from_ini(
        "[Server]\nName = Nemo\nBackend = hip\nParallel = 2\n",
        &["hip"],
    )
    .expect("the server profile");
    let profile = map(&[
        ("shape", "nemochonk"),
        ("pack", "/m/n.strata"),
        ("tokenizer", "/m/t"),
    ]);
    let mut shadow = map(&[("max-context", "65536")]);
    shadow.extend(map(extra_shadow));
    let inputs = RunInputs {
        id: "nemo",
        server: &server,
        host: "127.0.0.1",
        port: 23620,
        original_id: "nemo-profile",
        profile: &profile,
        shadow: &shadow,
        models: &root.path().join("models"),
        install: &install,
        state: &root.path().join("state"),
    };
    // The import is Linux's alone, and so is the fixture's install.
    let text = strata_cfg::render_run_for(&inputs, strata_cfg::Layout::Linux)
        .expect("the framework nemochonk render");
    let mut run: Value = serde_json::from_str(&text).expect("the framework run config is JSON");
    // A Linux run config separates its paths with `/`, whatever the test's host.
    let exe = run["exe"].as_str().expect("exe");
    run["exe"] = json!(exe.replace(std::path::MAIN_SEPARATOR, "/"));
    run
}

/// NM6c: a framework-rendered default config imports back to an explicit zero cap.
#[test]
fn nm6c_framework_render_round_trips_the_default_ram_cap() {
    let run = rendered_nemochonk(&[]);
    assert_eq!(run["user_args"], json!(["--ram-gib", "0"]));
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(
        imported.shadow.get("ram-gib").map(String::as_str),
        Some("0")
    );
}

/// NM6c: a framework-rendered config imports back to the same cap and conversation cache.
#[test]
fn nm6c_framework_render_round_trips_the_memory_keys() {
    let keys = [
        ("conversation-cache-mib", "16384"),
        ("conversation-cache-slots", "7"),
        ("ram-gib", "12"),
    ];
    let run = rendered_nemochonk(&keys);
    assert_eq!(run["user_args"], json!(["--ram-gib", "12"]));
    let imported = import_ok(&conf_text(), &run);
    for (key, value) in keys {
        assert_eq!(
            imported.shadow.get(key).map(String::as_str),
            Some(value),
            "{key}"
        );
    }
}

// NM4a (brief 126, NM126.2).

/// NM126.2: on nemochonk `--kv` is strata-import-flag.
#[test]
fn nm126_2_kv_is_refused_on_nemochonk() {
    let refusal = refused(
        &conf_text(),
        &nemochonk_run(&["--model", "/m/n.strata", "--kv", "bf16"]),
    );
    assert_refusal(&refusal, "strata-import-flag", "--kv", &[]);
}

/// NM126.2: on nemochonk a `layer_split` other than `auto` is strata-import-key; `auto` imports.
#[test]
fn nm126_2_a_layer_split_is_refused_on_nemochonk_unless_auto() {
    let mut run = nemochonk_run(&["--model", "/m/n.strata"]);
    run["layer_split"] = json!("22");
    let refusal = refused(&conf_text(), &run);
    assert_refusal(&refusal, "strata-import-key", "layer_split", &[]);
    run["layer_split"] = json!("auto");
    let imported = import_ok(&conf_text(), &run);
    assert_eq!(
        imported.shadow.get("layer-split").map(String::as_str),
        Some("auto")
    );
}
