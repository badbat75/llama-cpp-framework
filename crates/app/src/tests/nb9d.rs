//! NB9d (`ARCHITECTURE.md`, "Engine-neutral model profiles", point 12, "On macOS"):
//! no manager, so `pai` keeps the record beside the per-user pool and runs
//! llama-server from a view of the two. Linux over `Backend::Direct`: each test
//! redirects the data tree, so each runs isolated.

use crate::model_profiles::{self, ModelProfile};
use crate::server_control::{fake, Backend, ConfigFile};
use crate::{ini, migration, paths, runstate, strings};
use pai_core::assign::same_preset;
use pai_core::isolated::isolated;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ON: &str = "; my pool\n[*]\ntemp = 0.61\nctx-size = 4096\n\n\
[qwen-27b]\ndisplay-name = Kitchen Qwen\nmodel = /m/a.gguf\ntemp = 0.33\ntop-k = 17\n\
repeat-penalty = 1.07\nctx-size = 8192\n";
const OFF: &str = "[parked-7b]\ndisplay-name = Garage\nmodel = /m/b.gguf\ntemp = 0.44\n\
min-p = 0.02\n";

fn direct(f: impl FnOnce()) {
    fake::scoped(Backend::Direct, f)
}

fn record_path() -> PathBuf {
    paths::config_dir().join("model-profiles.ini")
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn keys(path: &Path, id: &str) -> BTreeMap<String, String> {
    ini::section_keys(&text(path), id).into_iter().collect()
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn seed(on: &str, off: &str) {
    std::fs::create_dir_all(paths::config_dir()).expect("config dir");
    std::fs::write(paths::models_ini(), on).expect("models.ini");
    std::fs::write(paths::models_disabled_ini(), off).expect("parked");
}

/// llama.cpp's spellings in any file of ours (the `.pre-neutral` backups aside).
fn assert_no_old_spelling(when: &str) {
    for path in [
        record_path(),
        paths::models_ini(),
        paths::models_disabled_ini(),
    ] {
        let Ok(body) = std::fs::read_to_string(&path) else {
            continue;
        };
        for line in body.lines() {
            let key = line.split_once('=').map(|(k, _)| k.trim());
            assert!(
                !matches!(key, Some("temp" | "repeat-penalty")),
                "{when}: {} holds {line:?}",
                path.display()
            );
        }
    }
}

fn assert_split(when: &str) {
    assert!(record_path().exists(), "{when}: no record was made");
    assert_eq!(
        keys(&record_path(), "qwen-27b"),
        map(&[
            ("display-name", "Kitchen Qwen"),
            ("temperature", "0.33"),
            ("top-k", "17"),
            ("repetition-penalty", "1.07"),
        ]),
        "{when}"
    );
    assert_eq!(
        keys(&record_path(), "parked-7b"),
        map(&[
            ("display-name", "Garage"),
            ("temperature", "0.44"),
            ("min-p", "0.02"),
        ]),
        "{when}"
    );
    assert_eq!(
        keys(&paths::models_ini(), "qwen-27b"),
        map(&[("model", "/m/a.gguf"), ("ctx-size", "8192")]),
        "{when}"
    );
    assert_eq!(
        keys(&paths::models_disabled_ini(), "parked-7b"),
        map(&[("model", "/m/b.gguf")]),
        "{when}"
    );
    assert_no_old_spelling(when);
}

fn listed(id: &str) -> ModelProfile {
    model_profiles::load_listed()
        .into_iter()
        .map(|l| l.model_profile)
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no profile {id}"))
}

fn assert_kitchen(p: &ModelProfile, when: &str) {
    assert_eq!(p.name, "Kitchen Qwen", "{when}");
    assert_eq!(
        (p.temp, p.top_k, p.repeat_penalty),
        (Some(0.33), Some(17), Some(1.07)),
        "{when}"
    );
}

/// Every file of the config directory with its bytes.
fn snapshot() -> BTreeMap<String, String> {
    std::fs::read_dir(paths::config_dir())
        .expect("config dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_file())
        .map(|p| (p.file_name().unwrap().to_string_lossy().into(), text(&p)))
        .collect()
}

/// `text` without its `display-name` lines.
fn unnamed(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("display-name"))
        .map(|l| format!("{l}\n"))
        .collect()
}

#[test]
fn nb9d_the_start_splits_both_pools_into_the_record() {
    isolated(
        "tests::nb9d::nb9d_the_start_splits_both_pools_into_the_record",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                assert_split("after the start");
                let view = Backend::Direct
                    .read_config(ConfigFile::Models)
                    .expect("read")
                    .expect("models.ini");
                assert!(same_preset(&view, ON), "the view changed the pool:\n{view}");
            });
        },
    );
}

#[test]
fn nb9d_the_start_backs_up_both_pools() {
    isolated("tests::nb9d::nb9d_the_start_backs_up_both_pools", || {
        seed(ON, OFF);
        direct(|| {
            migration::run();
            let backup = |name: &str| paths::config_dir().join(name);
            assert_eq!(text(&backup("models.ini.pre-neutral")), ON);
            assert_eq!(text(&backup("models.ini.disabled.pre-neutral")), OFF);
        });
    });
}

#[test]
fn nb9d_a_second_start_writes_nothing() {
    isolated("tests::nb9d::nb9d_a_second_start_writes_nothing", || {
        seed(ON, OFF);
        direct(|| {
            migration::run();
            assert_split("first start");
            let before = snapshot();
            let m = migration::run();
            assert_eq!(m.errors(), Vec::<String>::new());
            assert_eq!(snapshot(), before);
        });
    });
}

/// One write fails at the first start (a directory sits where
/// `ini::atomic_write` puts its temp file); the next start finishes the split.
fn a_blocked_write_is_finished_at_the_next_start(tmp: &str, untouched: &[&str]) {
    seed(ON, OFF);
    let blocker = paths::config_dir().join(tmp);
    std::fs::create_dir(&blocker).expect("blocker");
    direct(|| {
        let m = migration::run();
        assert!(!m.errors().is_empty(), "the failed write was not reported");
        for name in untouched {
            let original = if *name == "models.ini" { ON } else { OFF };
            assert_eq!(text(&paths::config_dir().join(name)), original, "{name}");
        }
        std::fs::remove_dir(&blocker).expect("unblock");
        let m = migration::run();
        assert_eq!(m.errors(), Vec::<String>::new());
        assert_split("the start after the failure");
    });
}

#[test]
fn nb9d_a_failed_record_write_leaves_both_pools_and_is_finished_later() {
    isolated(
        "tests::nb9d::nb9d_a_failed_record_write_leaves_both_pools_and_is_finished_later",
        || {
            a_blocked_write_is_finished_at_the_next_start(
                "model-profiles.ini.tmp",
                &["models.ini", "models.ini.disabled"],
            )
        },
    );
}

#[test]
fn nb9d_a_stop_between_the_record_and_the_pool_is_finished_later() {
    isolated(
        "tests::nb9d::nb9d_a_stop_between_the_record_and_the_pool_is_finished_later",
        || a_blocked_write_is_finished_at_the_next_start("models.ini.tmp", &["models.ini"]),
    );
}

#[test]
fn nb9d_a_stop_between_the_two_pools_is_finished_later() {
    isolated(
        "tests::nb9d::nb9d_a_stop_between_the_two_pools_is_finished_later",
        || {
            a_blocked_write_is_finished_at_the_next_start(
                "models.ini.disabled.tmp",
                &["models.ini.disabled"],
            )
        },
    );
}

#[test]
fn nb9d_the_same_name_switched_off_takes_cp01() {
    isolated(
        "tests::nb9d::nb9d_the_same_name_switched_off_takes_cp01",
        || {
            seed(ON, &OFF.replace("Garage", "kitchen qwen"));
            direct(|| {
                migration::run();
                assert_eq!(listed("qwen-27b").name, "Kitchen Qwen");
                assert_eq!(listed("parked-7b").name, "kitchen qwen_cp01");
            });
        },
    );
}

#[test]
fn nb9d_a_save_keeps_the_name_and_records_the_sampling() {
    isolated(
        "tests::nb9d::nb9d_a_save_keeps_the_name_and_records_the_sampling",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                let mut p = listed("qwen-27b");
                p.temp = Some(0.55);
                p.repeat_penalty = Some(1.21);
                model_profiles::save(&p).expect("save");
                let record = keys(&record_path(), "qwen-27b");
                assert_eq!(
                    record,
                    map(&[
                        ("display-name", "Kitchen Qwen"),
                        ("temperature", "0.55"),
                        ("top-k", "17"),
                        ("repetition-penalty", "1.21"),
                    ])
                );
                assert_no_old_spelling("after the save");
                let p = listed("qwen-27b");
                assert_eq!((p.temp, p.repeat_penalty), (Some(0.55), Some(1.21)));
                assert_eq!(p.name, "Kitchen Qwen");
            });
        },
    );
}

#[test]
fn nb9d_a_first_save_on_a_fresh_install_records_the_sampling() {
    isolated(
        "tests::nb9d::nb9d_a_first_save_on_a_fresh_install_records_the_sampling",
        || {
            direct(|| {
                migration::run();
                assert_eq!(text(&record_path()), "", "the start's empty record");
                let mut p = ModelProfile::new_default("fresh".into(), "/m/f.gguf".into());
                p.temp = Some(0.27);
                model_profiles::save(&p).expect("save");
                assert_no_old_spelling("after the save");
                assert!(record_path().exists(), "no record was made");
                assert_eq!(
                    keys(&record_path(), "fresh").get("temperature"),
                    Some(&"0.27".to_string())
                );
                assert_eq!(listed("fresh").temp, Some(0.27));
            });
        },
    );
}

#[test]
fn nb9d_switching_off_and_on_keeps_name_and_sampling() {
    isolated(
        "tests::nb9d::nb9d_switching_off_and_on_keeps_name_and_sampling",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                model_profiles::set_enabled("qwen-27b", false).expect("off");
                assert_no_old_spelling("switched off");
                assert_kitchen(&listed("qwen-27b"), "switched off");
                model_profiles::set_enabled("qwen-27b", true).expect("on");
                assert_no_old_spelling("switched on");
                assert_kitchen(&listed("qwen-27b"), "switched on");
            });
        },
    );
}

#[test]
fn nb9d_a_rename_takes_the_record_along() {
    isolated("tests::nb9d::nb9d_a_rename_takes_the_record_along", || {
        seed(ON, OFF);
        direct(|| {
            migration::run();
            model_profiles::rename("qwen-27b", "qwen-new").expect("rename");
            assert_no_old_spelling("renamed");
            assert_kitchen(&listed("qwen-new"), "renamed");
            let record = text(&record_path());
            assert!(!record.contains("[qwen-27b]"), "left behind:\n{record}");
            // A leftover section would take the name from the renamed one.
            migration::run();
            assert_kitchen(&listed("qwen-new"), "after the next start");
        });
    });
}

/// A switch that stopped between its two writes leaves the id in both files,
/// the enabled one winning: a rename takes the stale parked twin away.
#[test]
fn nb9d_a_rename_removes_the_stale_parked_twin() {
    isolated(
        "tests::nb9d::nb9d_a_rename_removes_the_stale_parked_twin",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                let twin = ini::text::section_text(&text(&paths::models_ini()), "qwen-27b")
                    .expect("section");
                let parked = paths::models_disabled_ini();
                let with_twin = ini::text::replace_section(&text(&parked), "qwen-27b", &twin);
                std::fs::write(&parked, with_twin).expect("twin");
                model_profiles::rename("qwen-27b", "qwen-new").expect("rename");
                for path in [&parked, &record_path()] {
                    let body = text(path);
                    assert!(!body.contains("[qwen-27b]"), "left behind:\n{body}");
                    assert!(body.contains("[parked-7b]"), "lost:\n{body}");
                }
                assert_kitchen(&listed("qwen-new"), "renamed");
                let before = snapshot();
                assert_eq!(migration::run().errors(), Vec::<String>::new());
                assert_eq!(snapshot(), before);
                assert_kitchen(&listed("qwen-new"), "after the next start");
            });
        },
    );
}

/// `temp` written by hand after the split, the record holding another value:
/// nothing to write, and each start still says so.
#[test]
fn nb9d_a_hand_edit_after_the_split_is_reported_at_each_start() {
    isolated(
        "tests::nb9d::nb9d_a_hand_edit_after_the_split_is_reported_at_each_start",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                let path = paths::models_ini();
                let edited = ini::text::set_key(&text(&path), "qwen-27b", "temp", "0.9");
                std::fs::write(&path, edited).expect("hand edit");
                let before = snapshot();
                for start in ["first", "second"] {
                    let lines = migration::run().errors();
                    assert_eq!(lines.len(), 1, "{start} start: {lines:?}");
                    assert!(
                        lines[0].contains("qwen-27b") && lines[0].contains("temp"),
                        "{start} start: {lines:?}"
                    );
                    assert_eq!(snapshot(), before, "{start} start wrote");
                }
            });
        },
    );
}

/// The start's one line is the strings file's text of `key` with `args`.
fn assert_start_says(key: &str, args: &[&dyn std::fmt::Display]) {
    let lines = migration::run().errors();
    let expected = strings::fill(key, args);
    assert!(
        lines.len() == 1 && lines[0].contains(&expected),
        "{lines:?}, expected {expected:?}"
    );
}

#[test]
fn nb9d_a_renamed_profile_is_reported_from_the_strings_file() {
    isolated(
        "tests::nb9d::nb9d_a_renamed_profile_is_reported_from_the_strings_file",
        || {
            seed(ON, &OFF.replace("Garage", "kitchen qwen"));
            direct(|| {
                assert_start_says(
                    "migration-split-renamed",
                    &[&"parked-7b", &"kitchen qwen", &"kitchen qwen_cp01"],
                );
            });
        },
    );
}

#[test]
fn nb9d_a_kept_key_is_reported_from_the_strings_file() {
    isolated(
        "tests::nb9d::nb9d_a_kept_key_is_reported_from_the_strings_file",
        || {
            seed(ON, OFF);
            std::fs::write(record_path(), "[qwen-27b]\ntemperature = 0.9\n").expect("record");
            direct(|| {
                assert_start_says(
                    "migration-split-kept",
                    &[&"qwen-27b", &"temp", &"temperature", &"0.9"],
                );
            });
        },
    );
}

/// A name and its `_cp01` to `_cp99` all taken: the 101st profile has none.
#[test]
fn nb9d_no_free_name_is_reported_from_the_strings_file() {
    isolated(
        "tests::nb9d::nb9d_no_free_name_is_reported_from_the_strings_file",
        || {
            let pool: String = (0..=100)
                .map(|n| format!("[s{n:03}]\ndisplay-name = Dup\nmodel = /m/{n}.gguf\n"))
                .collect();
            seed(&pool, "");
            direct(|| assert_start_says("migration-split-no-name", &[&"s100"]));
        },
    );
}

#[test]
fn nb9d_a_delete_removes_the_record_section() {
    isolated(
        "tests::nb9d::nb9d_a_delete_removes_the_record_section",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                assert!(record_path().exists(), "no record was made");
                model_profiles::delete("qwen-27b").expect("delete");
                let record = text(&record_path());
                assert!(!record.contains("[qwen-27b]"), "left behind:\n{record}");
                assert!(record.contains("[parked-7b]"), "lost:\n{record}");
            });
        },
    );
}

#[test]
fn nb9d_the_preset_file_is_the_view_llama_server_read_before() {
    isolated(
        "tests::nb9d::nb9d_the_preset_file_is_the_view_llama_server_read_before",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                let path = runstate::preset_file().expect("preset file");
                assert_eq!(path, paths::data_root().join("state").join("models.ini"));
                // llama-server refuses a key it does not know (`common/preset.cpp`),
                // so the name stays out, as in the manager's render.
                let body = text(&path);
                assert!(!body.contains("display-name"), "{body}");
                assert!(same_preset(&body, &unnamed(ON)), "{body}");
            });
        },
    );
}

#[test]
fn nb9d_a_preset_file_that_cannot_be_written_is_an_error() {
    isolated(
        "tests::nb9d::nb9d_a_preset_file_that_cannot_be_written_is_an_error",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                let blocker = paths::data_root().join("state").join("models.ini");
                std::fs::create_dir_all(&blocker).expect("blocker");
                assert!(runstate::preset_file().is_err());
            });
        },
    );
}

/// `command_line` needs a llama-server beside the running program, so `body`
/// runs again in a hard link of this test binary, in a directory holding a
/// stand-in that is never run. The inner run's output is kept from the outer
/// one, whose `isolated` counts exactly one passing test.
fn beside_a_stand_in(name: &str, body: fn()) {
    isolated(name, || {
        if std::env::var_os("PAI_TEST_NB9D_BESIDE").is_some() {
            return body();
        }
        let exe = std::env::current_exe().expect("exe");
        let dir = tempfile::tempdir_in(exe.parent().unwrap()).expect("bin dir");
        let copy = dir.path().join("pai-app-test");
        std::fs::hard_link(&exe, &copy).expect("link");
        std::fs::write(dir.path().join("llama-server"), "").expect("stand-in");
        let out = std::process::Command::new(copy)
            .args(["--exact", name, "--nocapture"])
            .env("PAI_TEST_NB9D_BESIDE", "1")
            .output()
            .expect("spawn");
        let (stdout, stderr) = (
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert!(
            out.status.success() && stdout.contains("1 passed"),
            "the phase beside the stand-in failed:\n{stdout}\n{stderr}"
        );
    });
}

#[test]
fn nb9d_the_command_line_names_the_view_file_and_writes_it() {
    beside_a_stand_in(
        "tests::nb9d::nb9d_the_command_line_names_the_view_file_and_writes_it",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                let view = paths::data_root().join("state").join("models.ini");
                assert!(!view.exists());
                let line = runstate::command_line().expect("the stand-in is found");
                assert!(line.contains(&view.display().to_string()), "{line}");
                assert!(same_preset(&text(&view), &unnamed(ON)));
            });
        },
    );
}

#[test]
fn nb9d_no_command_line_when_the_preset_file_cannot_be_written() {
    beside_a_stand_in(
        "tests::nb9d::nb9d_no_command_line_when_the_preset_file_cannot_be_written",
        || {
            seed(ON, OFF);
            direct(|| {
                migration::run();
                assert!(runstate::command_line().is_some(), "control");
                let view = paths::data_root().join("state").join("models.ini");
                std::fs::remove_file(&view).expect("remove");
                std::fs::create_dir(&view).expect("blocker");
                assert_eq!(runstate::command_line(), None);
            });
        },
    );
}

/// `start()` cannot run here (it answers "already running" beside any
/// llama-server of the machine), so its use of the preset file is read in the
/// source: written, a failure returned, before the launch is built.
#[test]
fn nb9d_start_writes_the_preset_file_before_the_launch() {
    let source = include_str!("../runstate.rs");
    let start = source.find("pub fn start()").expect("start");
    let body = &source[start..start + source[start..].find("pub fn stop()").expect("stop")];
    let written = body.find("preset_file()?");
    assert!(
        written.is_some_and(|at| at < body.find("launch_command(").expect("launch")),
        "start() does not write the preset file before the launch"
    );
}

/// Day-one guard: under the manager the start never splits per-user files.
#[test]
fn nb9d_a_tree_under_the_manager_is_not_split() {
    isolated(
        "tests::nb9d::nb9d_a_tree_under_the_manager_is_not_split",
        || {
            seed(ON, OFF);
            let before = snapshot();
            let log = fake::log();
            let client = fake::FakeClient::new(&log, pai_core::client::InstanceState::Inactive);
            fake::scoped(fake::backend(client), || {
                migration::run();
            });
            assert_eq!(snapshot(), before);
            assert_eq!(fake::writes(&log), Vec::<String>::new());
        },
    );
}
