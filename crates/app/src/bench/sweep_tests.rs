use super::*;

/// The sweep's up-front check runs the save's checks: a value the setter
/// takes but the save refuses (`parallel = 0`) stops `run` with the save's
/// own refusal before any leg. A unit test, not in the e2e phase, because
/// `run` is CLI-only code (`binding_lint`'s `CLI_ONLY_FNS`), which only the
/// tests of `mod tests` may call. It touches no `paths::`: everything is
/// read through the fake seam, and `reps: 0` is a plan `run` refuses right
/// after the value check, before the server, the marker or bench.db.
#[test]
fn run_refuses_a_value_the_save_refuses_before_any_leg() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file(
        "models.ini",
        "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\nparallel = 2\n",
    );
    let refused = pai_core::checks::Refusal {
        key: "not-whole-number-in-range",
        values: ["parallel", "0", "1", "2147483647"]
            .iter()
            .map(|v| v.to_string())
            .collect(),
    }
    .text();
    let opts = Opts {
        model_profile: "Qwen3.8-27B".into(),
        key: Some("parallel".into()),
        values: vec!["2".into(), "0".into()],
        plan: Plan {
            reps: 0,
            ..Plan::default()
        },
        apply: Apply::Original,
        restore_to: None,
        campaign: String::new(),
        question: String::new(),
    };
    let err = fake::scoped(fake::backend(c), || run(&opts))
        .expect_err("parallel 0 refused before any leg");
    assert!(err.contains(&refused), "sweep: {err}");
    assert_eq!(fake::writes(&log), Vec::<String>::new(), "nothing written");
}

fn leg(value: &str, decode: f64, note: &str) -> Leg {
    Leg {
        value: value.into(),
        points: vec![Point {
            model_profile: "P".into(),
            test: super::super::LIVE_DECODE.into(),
            mean: decode,
            sd: 0.5,
            n: 3,
            note: note.into(),
        }],
        error: String::new(),
        secs: 300,
    }
}

/// Does the rendered section actually EMIT the key, on a line of its own?
/// A plain `contains` cannot tell: `render_section` documents each field in
/// a comment above it, and those comments spell the key out with its `=`
/// ("; spec-draft-n-max = max drafted tokens per step"), so a setter that
/// did nothing at all would still pass a substring check.
fn emits(ini: &str, key: &str) -> bool {
    let head = format!("{key} = ");
    ini.lines().any(|l| {
        let line = l.trim_start();
        !line.starts_with(';') && line.starts_with(&head)
    })
}

fn opts(values: &[&str]) -> Opts {
    Opts {
        model_profile: "Qwen".into(),
        key: Some("spec-draft-n-max".into()),
        values: values.iter().map(|v| (*v).to_string()).collect(),
        plan: Plan::default(),
        apply: Apply::Original,
        restore_to: None,
        campaign: String::new(),
        question: String::new(),
    }
}

#[test]
fn values_split_on_commas_and_expand_ranges() {
    assert_eq!(parse_values("2,3, 4").unwrap(), ["2", "3", "4"]);
    assert_eq!(parse_values("2..5").unwrap(), ["2", "3", "4", "5"]);
    assert_eq!(parse_values("1,3..5,9").unwrap(), ["1", "3", "4", "5", "9"]);
}

/// A value that itself contains a comma (`device`, `tensor-split`) is only
/// reachable through the `;` form, which is the whole reason it exists.
#[test]
fn semicolon_wins_when_present() {
    assert_eq!(
        parse_values("Vulkan1,CUDA0;CUDA0;ROCm0,CUDA0").unwrap(),
        ["Vulkan1,CUDA0", "CUDA0", "ROCm0,CUDA0"]
    );
}

#[test]
fn empty_and_backwards_and_huge_ranges_are_errors() {
    assert!(parse_values("  ").is_err());
    assert!(parse_values(",,").is_err());
    assert!(parse_values("8..2").unwrap_err().contains("backwards"));
    assert!(parse_values("1..500").unwrap_err().contains("500 values"));
}

/// A token that is not a range stays a literal, dots included: `1.5` is a
/// value, not half of a range.
#[test]
fn non_range_tokens_stay_literal() {
    assert_eq!(
        parse_values("1.5,q8_0,a..b").unwrap(),
        ["1.5", "q8_0", "a..b"]
    );
}

#[test]
fn unknown_key_names_the_sweepable_ones() {
    let e = setter("spec-draft-nmax").unwrap_err();
    assert!(e.contains("spec-draft-n-max"), "{e}");
    assert!(e.contains("tensor-split"), "{e}");
}

/// Every entry in the table writes a key `render_section` actually emits.
/// A key that only existed here would sweep nothing: the leg would measure
/// the unchanged model profile and report it as a data point.
#[test]
fn every_sweepable_key_reaches_the_ini() {
    for (key, set) in SWEEPABLE {
        let mut p = model_profiles::ModelProfile {
            id: "T".into(),
            model: "C:\\m.gguf".into(),
            ..Default::default()
        };
        let value = match *key {
            "flash-attn" | "mmproj-offload" | "backend-sampling" | "op-offload" | "repack"
            | "no-host" | "kv-unified" => "true",
            "device" => "CUDA0",
            "tensor-split" => "3,1",
            "split-mode" => "layer",
            "lazy-mode" => "on",
            "load-mode" => "mmap",
            "override-tensor" => "token_embd\\.weight=CUDA0",
            "cache-type-k" | "cache-type-v" | "spec-draft-type-k" | "spec-draft-type-v" => "q8_0",
            "spec-type" => "draft-mtp",
            "model-draft" => "C:\\d.gguf",
            "device-draft" => "CUDA0",
            "spec-draft-p-min" => "0.5",
            _ => "7",
        };
        set(&mut p, value).unwrap_or_else(|e| panic!("{key}: {e}"));
        let ini = model_profiles::render_section(&p);
        assert!(emits(&ini, key), "{key} never reaches models.ini");
    }
}

#[test]
fn unset_clears_a_key() {
    let mut p = model_profiles::ModelProfile {
        id: "T".into(),
        model: "C:\\m.gguf".into(),
        spec_draft_n_max: Some(6),
        flash_attn: Some(true),
        ..Default::default()
    };
    setter("spec-draft-n-max").unwrap()(&mut p, UNSET).unwrap();
    setter("flash-attn").unwrap()(&mut p, "UNSET").unwrap();
    assert_eq!(p.spec_draft_n_max, None);
    assert_eq!(p.flash_attn, None);
    let ini = model_profiles::render_section(&p);
    assert!(!emits(&ini, "spec-draft-n-max"));
    assert!(!emits(&ini, "flash-attn"));
}

#[test]
fn bad_values_fail_before_the_gpu_time() {
    assert!(setter("spec-draft-n-max").unwrap()(
        &mut model_profiles::ModelProfile::default(),
        "six"
    )
    .is_err());
    assert!(
        setter("flash-attn").unwrap()(&mut model_profiles::ModelProfile::default(), "maybe")
            .is_err()
    );
    // A `;` or `#` in a text value reloads truncated, so it is refused here
    // exactly as `model_profiles::save` refuses it.
    assert!(
        setter("device").unwrap()(&mut model_profiles::ModelProfile::default(), "CUDA0;x").is_err()
    );
}

#[test]
fn best_is_the_highest_primary_mean() {
    let legs = [leg("2", 39.2, ""), leg("5", 59.3, ""), leg("6", 43.6, "")];
    assert_eq!(best(&legs, super::super::LIVE_DECODE), Some(1));
    assert_eq!(best(&legs, "prefill"), None);
    assert_eq!(best(&[], super::super::LIVE_DECODE), None);
}

/// A leg that failed keeps its row: "this value does not load" is a result,
/// and a table that omits it reads as if the value was never tried.
#[test]
fn summary_keeps_failed_legs_and_ranks_the_rest() {
    let legs = vec![
        leg("2", 39.2, "draft accepted 85%"),
        Leg {
            value: "3".into(),
            error: "llama-server answered HTTP 500".into(),
            ..Default::default()
        },
        leg("5", 59.3, "draft accepted 80%"),
    ];
    let o = opts(&["2", "3", "5"]);
    let md = render_summary(&Summary {
        opts: &o,
        legs: &legs,
        original: "6",
        applied: "6",
        stamp: "2026-09-01 18:00:00 UTC",
        server_version: "0.3.0 · b10621",
    });
    assert!(
        md.contains("| spec-draft-n-max | decode | +- | vs 2 |"),
        "{md}"
    );
    assert!(md.contains("| 2 | 39.2 | 0.5 | 1.00x |"), "{md}");
    assert!(md.contains("| 5 | 59.3 | 0.5 | 1.51x |"), "{md}");
    assert!(
        md.contains("FAILED: llama-server answered HTTP 500"),
        "{md}"
    );
    assert!(md.contains("1 of 3 legs failed"), "{md}");
    assert!(
        md.contains("**Best: spec-draft-n-max = 5** at 59.3 t/s decode, 1.51x the first value."),
        "{md}"
    );
    // The value to put back is in the table, not only in the marker.
    assert!(
        md.contains("| spec-draft-n-max before the sweep | 6 |"),
        "{md}"
    );
}

#[test]
fn header_json_carries_the_value_to_restore() {
    let o = opts(&["2", "3"]);
    let line = header_json(&o, "6", "20260901-180000");
    let v: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v["kind"], "sweep");
    assert_eq!(v["restore"], "6");
    assert_eq!(v["key"], "spec-draft-n-max");
    assert_eq!(v["values"][1], "3");
}

/// A marker that is not a sweep header is not a sweep: a truncated file,
/// an empty one, or anything else that got the name.
#[test]
fn sweep_state_reads_a_marker_and_ignores_anything_else() {
    let o = opts(&["3", "4"]);
    let state = sweep_state(&header_json(&o, "6", "20260901-192445")).unwrap();
    assert_eq!(state.restore, "6");
    assert_eq!(state.key, "spec-draft-n-max");
    assert_eq!(state.model_profile, "Qwen");
    assert!(sweep_state("").is_none());
    assert!(sweep_state("{\"kind\":\"run\",\"mode\":\"live\"}").is_none());
    assert!(sweep_state("not json at all").is_none());
}

#[test]
fn synthetic_ranks_on_the_first_tg_row() {
    let mut l = leg("2", 0.0, "");
    l.points = vec![
        Point {
            model_profile: "P".into(),
            test: "pp2048".into(),
            mean: 900.0,
            ..Default::default()
        },
        Point {
            model_profile: "P".into(),
            test: "tg128".into(),
            mean: 21.0,
            ..Default::default()
        },
    ];
    assert_eq!(primary_test(Mode::Synthetic, &[l]), "tg128");
    assert_eq!(primary_test(Mode::Live, &[]), "decode");
}

// ── IP7b: a moved key lives in the instance profile's entry ─────────────

/// The node the sweep runs against: instance `default` runs the instance
/// profile `prof`, which lists `Qwen` with two moved keys; `models.ini` holds
/// the model profile's own (stay) keys.
fn ip7b_fake(log: &crate::server_control::fake::Log) -> crate::server_control::fake::FakeClient {
    use crate::server_control::fake::FakeClient;
    use pai_core::client::InstanceState;
    let mut c = FakeClient::new(log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file(
            "models.ini",
            "[Qwen]\nmodel = /models/Qwen.gguf\nspec-draft-n-max = 6\n",
        )
        .with_profile_entry_keys(
            "prof",
            "default",
            "Qwen",
            &[("n-gpu-layers", "20"), ("ctx-size", "4096")],
        );
    c.instances[0].instance_profile = Some("prof".into());
    c
}

fn ip7b_entry(
    entries: &std::sync::Arc<std::sync::Mutex<Vec<crate::server_control::fake::KeyWrite>>>,
) -> Option<Vec<(String, String)>> {
    entries
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, m, _)| p == "prof" && m == "Qwen")
        .map(|(_, _, k)| k.clone())
}

/// A sweep of a moved key writes the entry of the profile `default` runs, keeps
/// the entry's other keys, and never writes models.ini.
#[test]
fn ip7b_a_moved_key_is_written_to_the_entry_not_to_models_ini() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = ip7b_fake(&log);
    let entries = c.entries_set.clone();
    let files = c.files.clone();
    let before = files.lock().unwrap().get("models.ini").cloned();
    fake::scoped(fake::backend(c), || {
        set_key("Qwen", "n-gpu-layers", "30").expect("the entry takes the key")
    });
    let keys = ip7b_entry(&entries).expect("the entry was saved");
    assert!(
        keys.contains(&("n-gpu-layers".into(), "30".into())),
        "{keys:?}"
    );
    assert!(
        keys.contains(&("ctx-size".into(), "4096".into())),
        "{keys:?}"
    );
    assert_eq!(
        fake::writes(&log),
        Vec::<String>::new(),
        "models.ini is not written"
    );
    assert_eq!(files.lock().unwrap().get("models.ini").cloned(), before);
}

/// A stay key still goes to models.ini, and no entry is saved.
#[test]
fn ip7b_a_stay_key_is_written_to_models_ini() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = ip7b_fake(&log);
    let entries = c.entries_set.clone();
    fake::scoped(fake::backend(c), || {
        set_key("Qwen", "spec-draft-n-max", "8").expect("stay key")
    });
    assert_eq!(fake::writes(&log), ["write_file models.ini"]);
    assert!(
        ip7b_entry(&entries).is_none(),
        "no entry saved for a stay key"
    );
}

/// The original is read from the entry, `unset` when the entry lacks the key,
/// and the restore (the normal end's `set_key`, the interrupt's `write_key`)
/// puts it back there: a value as it was, `unset` removing the key.
#[test]
fn ip7b_the_restore_puts_the_original_back_in_the_entry() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = ip7b_fake(&log);
    let entries = c.entries_set.clone();
    fake::scoped(fake::backend(c), || {
        assert_eq!(current_value("Qwen", "n-gpu-layers"), "20");
        assert_eq!(current_value("Qwen", "n-cpu-moe"), UNSET);
        set_key("Qwen", "n-gpu-layers", "30").unwrap();
        set_key("Qwen", "n-gpu-layers", "20").unwrap();
        assert_eq!(current_value("Qwen", "n-gpu-layers"), "20", "normal end");
        write_key("Qwen", "n-gpu-layers", "30").unwrap();
        write_key("Qwen", "n-gpu-layers", "20").unwrap();
        assert_eq!(current_value("Qwen", "n-gpu-layers"), "20", "interrupt");
        // The original was `unset`: the restore removes the key from the entry.
        set_key("Qwen", "n-cpu-moe", "4").unwrap();
        write_key("Qwen", "n-cpu-moe", UNSET).unwrap();
        assert_eq!(current_value("Qwen", "n-cpu-moe"), UNSET);
    });
    let keys = ip7b_entry(&entries).expect("saved");
    assert!(keys.iter().all(|(k, _)| k != "n-cpu-moe"), "{keys:?}");
    assert!(
        keys.contains(&("ctx-size".into(), "4096".into())),
        "{keys:?}"
    );
    assert_eq!(
        fake::writes(&log),
        Vec::<String>::new(),
        "models.ini untouched"
    );
}

/// A model profile `default`'s instance profile does not list is refused with
/// the existing key `no-instance-profile-model`, and nothing is written.
#[test]
fn ip7b_a_model_the_instance_profile_does_not_list_is_refused() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = ip7b_fake(&log).with_file(
        "models.ini",
        "[Qwen]\nmodel = /m/q.gguf\n[Other]\nmodel = /m/o.gguf\n",
    );
    let entries = c.entries_set.clone();
    let err = fake::scoped(fake::backend(c), || {
        set_key("Other", "n-gpu-layers", "30").expect_err("Other has no entry")
    });
    assert!(
        err.contains(&strings::fill(
            "no-instance-profile-model",
            &[&"prof", &"Other"]
        )),
        "{err}"
    );
    assert!(entries.lock().unwrap().is_empty());
    assert_eq!(fake::writes(&log), Vec::<String>::new());
}

/// The pending marker records which file holds the original: the entry for a
/// moved key, models.ini for a stay key. ASSUMED field names: `file` and, for
/// the entry, `entry` = `<profile>/<model>`.
#[test]
fn ip7b_the_pending_marker_names_the_entry_or_models_ini() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = ip7b_fake(&log);
    let (moved, stay) = fake::scoped(fake::backend(c), || {
        let mut o = opts(&["30"]);
        o.model_profile = "Qwen".into();
        o.key = Some("n-gpu-layers".into());
        let moved = header_json(&o, "20", "20260901-180000");
        o.key = Some("spec-draft-n-max".into());
        (moved, header_json(&o, "6", "20260901-180001"))
    });
    let moved: serde_json::Value = serde_json::from_str(&moved).unwrap();
    assert_eq!(moved["file"], "instance-profiles.ini");
    assert_eq!(moved["entry"], "prof/Qwen");
    assert_eq!(moved["restore"], "20");
    let stay: serde_json::Value = serde_json::from_str(&stay).unwrap();
    assert_eq!(stay["file"], "models.ini");
    assert!(stay.get("entry").is_none_or(|e| e.is_null()), "{stay}");
}

// ── IP7b round 2: the marker records where the original lives ───────────

use pai_core::isolated::isolated;

fn ip7b_markers_on_disk() -> Vec<std::path::PathBuf> {
    std::fs::read_dir(super::super::bench_dir())
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("sweep-pending-"))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `hold_key` (the spec pass's override) records the file and the entry as
/// `header_json` does.
#[test]
fn ip7b_hold_key_records_the_entry() {
    isolated(
        "bench::sweep::tests::ip7b_hold_key_records_the_entry",
        || {
            use crate::server_control::fake;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let log = fake::log();
            let c = ip7b_fake(&log);
            let (original, marker) = fake::scoped(fake::backend(c), || {
                hold_key("Qwen", "n-gpu-layers").expect("held")
            });
            assert_eq!(original, "20");
            let text = std::fs::read_to_string(&marker).expect("marker");
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(v["file"], "instance-profiles.ini", "{text}");
            assert_eq!(v["entry"], "prof/Qwen", "{text}");
            assert!(sweep_state(&text).is_some(), "still a sweep header");
            super::super::interrupt::release(&marker);
        },
    );
}

/// The interrupt restore goes to the entry the marker recorded at hold, not to
/// where `default` routes now: the instance profile was switched meanwhile.
#[test]
fn ip7b_the_interrupt_restore_goes_to_the_recorded_profile() {
    isolated(
        "bench::sweep::tests::ip7b_the_interrupt_restore_goes_to_the_recorded_profile",
        || {
            use crate::server_control::fake;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let log = fake::log();
            let c = ip7b_fake(&log).with_profile_entry_keys(
                "other",
                "default",
                "Qwen",
                &[("n-gpu-layers", "50")],
            );
            let entries = c.entries_set.clone();
            let profiles = c.profiles.clone();
            let files = c.files.clone();
            fake::scoped(fake::backend(c), || {
                hold_key("Qwen", "n-gpu-layers").expect("held");
                set_key("Qwen", "n-gpu-layers", "30").expect("a leg's value");
            });
            // The instance now runs `other`.
            let log2 = fake::log();
            let mut c2 = ip7b_fake(&log2);
            c2.instances[0].instance_profile = Some("other".into());
            c2.profiles = profiles;
            c2.entries_set = entries.clone();
            c2.files = files;
            let code = fake::scoped(fake::backend(c2), || {
                super::super::interrupt::restore(&mut super::super::interrupt::gate())
            });
            assert_eq!(code, 130, "restored");
            let written = entries.lock().unwrap().clone();
            let last_prof = written
                .iter()
                .rev()
                .find(|(p, m, _)| p == "prof" && m == "Qwen")
                .expect("prof's entry written");
            assert!(
                last_prof.2.contains(&("n-gpu-layers".into(), "20".into())),
                "the original is back in the recorded profile: {last_prof:?}"
            );
            assert!(
                written.iter().all(|(p, _, _)| p != "other"),
                "the profile `default` runs now is not written: {written:?}"
            );
        },
    );
}

/// A moved-key sweep or hold whose routing is broken fails before any marker is
/// written and before any write: `default` missing, `default` with no instance
/// profile, a model the profile does not list.
#[test]
fn ip7b_a_broken_routing_fails_before_any_marker() {
    isolated(
        "bench::sweep::tests::ip7b_a_broken_routing_fails_before_any_marker",
        || {
            use crate::server_control::fake;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            type Break = fn(&mut fake::FakeClient);
            let cases: [(&str, Break); 3] = [
                ("no default instance", |c| c.instances.clear()),
                ("no instance profile", |c| {
                    c.instances[0].instance_profile = None
                }),
                ("model not listed", |c| {
                    c.files.lock().unwrap().insert(
                        "models.ini".into(),
                        "[Qwen]\nmodel = /m/q.gguf\n[Qwen2]\nmodel = /m/q2.gguf\n".into(),
                    );
                }),
            ];
            for (label, breakage) in cases {
                let log = fake::log();
                let mut c = ip7b_fake(&log);
                breakage(&mut c);
                let model = if label == "model not listed" {
                    "Qwen2"
                } else {
                    "Qwen"
                };
                let (run_err, hold_err) = fake::scoped(fake::backend(c), || {
                    let mut o = opts(&["30"]);
                    o.model_profile = model.into();
                    o.key = Some("n-gpu-layers".into());
                    (
                        run(&o).expect_err("run refused"),
                        hold_key(model, "n-gpu-layers").expect_err("hold refused"),
                    )
                });
                assert!(!run_err.is_empty() && !hold_err.is_empty(), "{label}");
                assert_eq!(
                    ip7b_markers_on_disk(),
                    Vec::<std::path::PathBuf>::new(),
                    "{label}"
                );
                assert_eq!(fake::writes(&log), Vec::<String>::new(), "{label}");
                assert!(
                    !fake::actions(&log)
                        .iter()
                        .any(|e| e.starts_with("set_instance_profile_model")),
                    "{label}"
                );
            }
        },
    );
}

/// The restore messages name the file (and entry) from a strings key, not a
/// literal "(models.ini)". PROPOSED key `sweep-key-restored`:
/// "{0} = {1} restored in {2}." with {2} the place.
#[test]
fn ip7b_the_restore_message_names_its_place_from_a_strings_key() {
    let text = strings::fill(
        "sweep-key-restored",
        &[
            &"n-gpu-layers",
            &"20",
            &"instance-profiles.ini entry prof/Qwen",
        ],
    );
    assert!(
        text.contains("n-gpu-layers") && text.contains("prof/Qwen") && text.contains("20"),
        "{text}"
    );
    for (name, src) in [
        ("interrupt.rs", include_str!("interrupt.rs")),
        ("sweep.rs", include_str!("sweep.rs")),
    ] {
        assert!(
            !src.contains("(models.ini).\""),
            "{name} prints a hard-coded `(models.ini)`"
        );
    }
}

/// V3b: the entry a moved key is written to is the one of the instance the
/// command chose (`Backend::for_instance`), not the one of `default`.
#[test]
fn v3b_entry_of_reads_the_chosen_instance_profile() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file(
            "models.ini",
            "[Qwen]\nmodel = /models/Qwen.gguf\nspec-draft-n-max = 6\n",
        )
        .with_profile_entry_keys("pdef", "default", "Other", &[])
        .with_profile_entry_keys(
            "prof",
            "default",
            "Qwen",
            &[("n-gpu-layers", "20"), ("ctx-size", "4096")],
        );
    let entries = c.entries_set.clone();
    c.instances[0].instance_profile = Some("pdef".into());
    let mut kitchen = c.instances[0].clone();
    kitchen.id = "kitchen".into();
    kitchen.instance_profile = Some("prof".into());
    c.instances.push(kitchen);
    fake::scoped(fake::backend(c).for_instance("kitchen"), || {
        set_key("Qwen", "n-gpu-layers", "30").expect("the chosen instance's entry takes the key")
    });
    let keys = ip7b_entry(&entries).expect("the entry of kitchen's profile was saved");
    assert!(
        keys.contains(&("n-gpu-layers".into(), "30".into())),
        "{keys:?}"
    );
    assert!(
        entries.lock().unwrap().iter().all(|(p, _, _)| p != "pdef"),
        "default's profile was written"
    );
}

// ── V4c: bench, sweep and spec take a model profile by its NAME ─────────────
// The profile below has id `0a1b2c3d` and display-name `Fast`: the name is what
// the user types, the id is what the files and the manager address.

const V4C_FAST: &str =
    "[0a1b2c3d]\nmodel = /models/Fast.gguf\nspec-draft-n-max = 6\ndisplay-name = Fast\n";

/// The instance `default` runs `prof`, whose entry `[prof/0a1b2c3d]` holds
/// the moved keys; models.ini holds the `Fast` section above.
fn v4c_fake(log: &crate::server_control::fake::Log) -> crate::server_control::fake::FakeClient {
    use crate::server_control::fake::FakeClient;
    use pai_core::client::InstanceState;
    let mut c = FakeClient::new(log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file("models.ini", V4C_FAST)
        .with_profile_entry_keys(
            "prof",
            "default",
            "0a1b2c3d",
            &[("n-gpu-layers", "20"), ("ctx-size", "4096")],
        );
    c.instances[0].instance_profile = Some("prof".into());
    c
}

/// V4c 1 (red): `check_values` finds the profile by its name as typed.
#[test]
fn v4c_1_a_profile_is_found_by_its_name() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    fake::scoped(fake::backend(c), || {
        check_values("Fast", "spec-draft-n-max", &["8".to_string()])
            .expect("the profile named Fast is found")
    });
}

/// V4c 2 (red): the name matches ignoring case, as the other verbs do.
#[test]
fn v4c_2_the_name_matches_ignoring_case() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    fake::scoped(fake::backend(c), || {
        check_values("fAST", "spec-draft-n-max", &["8".to_string()])
            .expect("fAST matches the name Fast")
    });
}

/// V4c 3 (red): an unknown name is refused with the NAMES of the profiles, not
/// their ids.
#[test]
fn v4c_3_an_unknown_name_lists_names_not_ids() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    let err = fake::scoped(fake::backend(c), || {
        check_values("Nope", "spec-draft-n-max", &["8".to_string()])
            .expect_err("Nope is no profile")
    });
    assert!(err.contains("Fast"), "{err}");
    assert!(!err.contains("0a1b2c3d"), "an id is printed: {err}");
}

/// V4c 4 (red): a switched-off profile named as typed is refused with the
/// off-profile message, which names it by its name.
#[test]
fn v4c_4_a_switched_off_profile_is_refused_by_its_name() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log)
        .with_file("models.ini", "[Other]\nmodel = /m/o.gguf\n")
        .with_file("models.ini.disabled", V4C_FAST);
    let err = fake::scoped(fake::backend(c), || {
        set_key("Fast", "spec-draft-n-max", "8").expect_err("Fast is switched off")
    });
    assert!(
        err.contains(&strings::fill("model-profile-off-cannot-run", &[&"Fast"])),
        "{err}"
    );
}

/// V4c 5 (red): a stay key set by name is saved in the section of its id.
#[test]
fn v4c_5_a_stay_key_by_name_is_saved_under_the_id_section() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    let files = c.files.clone();
    fake::scoped(fake::backend(c), || {
        set_key("Fast", "spec-draft-n-max", "8").expect("the stay key is written")
    });
    let text = files.lock().unwrap().get("models.ini").cloned().unwrap();
    assert!(text.contains("[0a1b2c3d]"), "{text}");
    assert!(emits(&text, "spec-draft-n-max"), "{text}");
    assert!(emits(&text, "model"), "{text}");
}

/// V4c 6 (red): a write keeps `display-name` out of what pai renders (the
/// manager re-adds it).
#[test]
fn v4c_6_a_write_keeps_the_display_name_out_of_the_render() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    let files = c.files.clone();
    fake::scoped(fake::backend(c), || {
        set_key("Fast", "spec-draft-n-max", "8").expect("the stay key is written")
    });
    let text = files.lock().unwrap().get("models.ini").cloned().unwrap();
    assert!(!text.contains("display-name"), "{text}");
}

/// V4c 7 (red): a moved key set by name is written to the entry `[prof/<id>]`.
#[test]
fn v4c_7_a_moved_key_by_name_is_written_to_the_entry_of_the_id() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    let entries = c.entries_set.clone();
    fake::scoped(fake::backend(c), || {
        set_key("Fast", "n-gpu-layers", "30").expect("the entry takes the key")
    });
    let saved = entries
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, m, _)| p == "prof" && m == "0a1b2c3d")
        .map(|(_, _, k)| k.clone())
        .expect("the entry of the id was saved");
    assert!(
        saved.contains(&("n-gpu-layers".into(), "30".into())),
        "{saved:?}"
    );
}

/// V4c 8 (red): the marker of a moved key by name names the entry of the id
/// and the file that holds it.
#[test]
fn v4c_8_the_marker_of_a_moved_key_by_name_names_the_entry_of_the_id() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    let text = fake::scoped(fake::backend(c), || {
        let mut o = opts(&["30"]);
        o.model_profile = "Fast".into();
        o.key = Some("n-gpu-layers".into());
        header_json(&o, "20", "20260901-180000")
    });
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["file"], "instance-profiles.ini", "{text}");
    assert_eq!(v["entry"], "prof/0a1b2c3d", "{text}");
}

/// V4c 9 (red): `hold_key` by name records the entry of the id, as its marker.
#[test]
fn v4c_9_a_held_key_by_name_records_the_entry_of_the_id() {
    isolated(
        "bench::sweep::tests::v4c_9_a_held_key_by_name_records_the_entry_of_the_id",
        || {
            use crate::server_control::fake;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let log = fake::log();
            let c = v4c_fake(&log);
            let (original, marker) = fake::scoped(fake::backend(c), || {
                hold_key("Fast", "n-gpu-layers").expect("held")
            });
            assert_eq!(original, "20");
            let v: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&marker).unwrap()).unwrap();
            assert_eq!(v["entry"], "prof/0a1b2c3d", "{v}");
            super::super::interrupt::release(&marker);
        },
    );
}

/// V4c 10 (red): the marker `hold_key` writes holds the RESOLVED id as its
/// preset, whatever name was typed.
#[test]
fn v4c_10_a_held_key_marker_holds_the_resolved_id() {
    isolated(
        "bench::sweep::tests::v4c_10_a_held_key_marker_holds_the_resolved_id",
        || {
            use crate::server_control::fake;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let log = fake::log();
            let c = v4c_fake(&log);
            let (_, marker) = fake::scoped(fake::backend(c), || {
                hold_key("Fast", "spec-draft-n-max").expect("held")
            });
            let v: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&marker).unwrap()).unwrap();
            assert_eq!(v["preset"], "0a1b2c3d", "{v}");
            super::super::interrupt::release(&marker);
        },
    );
}

/// V4c 11 (red): `markers` matches a marker by the name OR the id it was
/// given, and an older marker whose preset is the name still matches.
#[test]
fn v4c_11_markers_match_by_id_or_name_and_an_older_name_marker() {
    isolated(
        "bench::sweep::tests::v4c_11_markers_match_by_id_or_name_and_an_older_name_marker",
        || {
            use crate::server_control::fake;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let bench = super::super::bench_dir();
            std::fs::create_dir_all(&bench).unwrap();
            let marker = |stamp: &str, preset: &str| {
                serde_json::json!({
                    "kind": "sweep", "stamp": stamp, "preset": preset,
                    "key": "spec-draft-n-max", "restore": "6", "file": "models.ini",
                    "mode": "live", "apply": "original", "reps": 1, "values": ["8"],
                })
                .to_string()
            };
            std::fs::write(
                bench.join("sweep-pending-20260901-180000.json"),
                marker("20260901-180000", "0a1b2c3d"),
            )
            .unwrap();
            std::fs::write(
                bench.join("sweep-pending-20260901-180001.json"),
                marker("20260901-180001", "Fast"),
            )
            .unwrap();
            let log = fake::log();
            let c = v4c_fake(&log);
            fake::scoped(fake::backend(c), || {
                assert_eq!(markers("Fast", "spec-draft-n-max").len(), 2, "by name");
                assert_eq!(markers("0a1b2c3d", "spec-draft-n-max").len(), 2, "by id");
            });
        },
    );
}

/// V4c 12 (red): restoring a stay key by name puts the original back in the
/// section of the id.
#[test]
fn v4c_12_a_stay_restore_by_name_goes_to_the_section_of_the_id() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    let files = c.files.clone();
    fake::scoped(fake::backend(c), || {
        write_key_at("Fast", "spec-draft-n-max", "5", None).expect("restored")
    });
    let text = files.lock().unwrap().get("models.ini").cloned().unwrap();
    assert!(text.contains("[0a1b2c3d]"), "{text}");
    assert!(emits(&text, "spec-draft-n-max"), "{text}");
    assert!(!text.contains("[Fast]"), "{text}");
}

/// V4c 13 (guard, green on today's code): a moved-key restore whose marker
/// names `prof/<id>` writes the entry of that id.
#[test]
fn v4c_13_a_moved_restore_from_a_marker_writes_the_entry_of_the_id() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = v4c_fake(&log);
    let entries = c.entries_set.clone();
    fake::scoped(fake::backend(c), || {
        write_key_at("Fast", "n-gpu-layers", "20", Some("prof/0a1b2c3d")).expect("restored")
    });
    let last = entries
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, m, _)| p == "prof" && m == "0a1b2c3d")
        .map(|(_, _, k)| k.clone())
        .expect("the entry of the id was written");
    assert!(
        last.contains(&("n-gpu-layers".into(), "20".into())),
        "{last:?}"
    );
}

// ── V4c review must-fix: a held key survives a rename; crossed ids ──────────

const V4C_RENAMED: &str =
    "[0a1b2c3d]\nmodel = /models/Fast.gguf\nspec-draft-n-max = 6\ndisplay-name = Renamed\n";

/// The marker `hold_key` wrote for `key`, read back: its preset and its entry.
fn v4c_marker_of(marker: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(marker).expect("marker")).expect("json")
}

/// V4c review (a, red): a hold by name records the id, so the restore still
/// lands in [0a1b2c3d] after the profile is renamed.
#[test]
fn v4c_a_held_key_restores_into_the_id_after_a_rename() {
    isolated(
        "bench::sweep::tests::v4c_a_held_key_restores_into_the_id_after_a_rename",
        || {
            use crate::server_control::fake::{self, FakeClient};
            use pai_core::client::InstanceState;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let log = fake::log();
            let (_, marker) = fake::scoped(fake::backend(v4c_fake(&log)), || {
                hold_key("Fast", "spec-draft-n-max").expect("held")
            });
            let preset = v4c_marker_of(&marker)["preset"]
                .as_str()
                .unwrap()
                .to_string();
            super::super::interrupt::release(&marker);
            // The profile is renamed meanwhile: the same id, a new display-name.
            let log2 = fake::log();
            let renamed = FakeClient::new(&log2, InstanceState::Inactive)
                .with_file("models.ini", V4C_RENAMED);
            let files = renamed.files.clone();
            fake::scoped(fake::backend(renamed), || {
                write_key_at(&preset, "spec-draft-n-max", "8", None).expect("the value is set");
                write_key_at(&preset, "spec-draft-n-max", "6", None).expect("restored");
            });
            let text = files.lock().unwrap().get("models.ini").cloned().unwrap();
            assert!(text.contains("[0a1b2c3d]"), "{text}");
            assert!(emits(&text, "spec-draft-n-max"), "{text}");
            assert!(text.contains("spec-draft-n-max = 6"), "{text}");
        },
    );
}

/// V4c review (b, guard): a sweep started on A by its ID never touches B, even
/// when B's id is the display-name of A. Hold, write and restore.
#[test]
fn v4c_b_a_sweep_by_id_never_touches_the_crossed_profile() {
    isolated(
        "bench::sweep::tests::v4c_b_a_sweep_by_id_never_touches_the_crossed_profile",
        || {
            use crate::server_control::fake::{self, FakeClient};
            use pai_core::client::InstanceState;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let crossed = "[1111aaaa]\nmodel = /m/a.gguf\nspec-draft-n-max = 6\ndisplay-name = 0000000b\n\
                           [0000000b]\nmodel = /m/b.gguf\nspec-draft-n-max = 9\ndisplay-name = Beta\n";
            let log = fake::log();
            let c = FakeClient::new(&log, InstanceState::Inactive).with_file("models.ini", crossed);
            let files = c.files.clone();
            let (original, marker) = fake::scoped(fake::backend(c), || {
                let held = hold_key("1111aaaa", "spec-draft-n-max").expect("held");
                set_key("1111aaaa", "spec-draft-n-max", "8").expect("A takes the value");
                set_key("1111aaaa", "spec-draft-n-max", &held.0).expect("A is restored");
                held
            });
            assert_eq!(original, "6");
            super::super::interrupt::release(&marker);
            let text = files.lock().unwrap().get("models.ini").cloned().unwrap();
            let b = text.split("[0000000b]").nth(1).expect("B's section");
            assert!(
                emits(b, "spec-draft-n-max") && b.contains("spec-draft-n-max = 9"),
                "{text}"
            );
            assert!(b.contains("display-name = Beta"), "{text}");
        },
    );
}

/// V4c review (b, guard): `markers` for A's id does not return B's marker,
/// whose preset is B's id and which is A's name as well.
#[test]
fn v4c_b_markers_by_id_do_not_return_the_crossed_profiles_marker() {
    isolated(
        "bench::sweep::tests::v4c_b_markers_by_id_do_not_return_the_crossed_profiles_marker",
        || {
            use crate::server_control::fake;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let bench = super::super::bench_dir();
            std::fs::create_dir_all(&bench).unwrap();
            let marker = serde_json::json!({
                "kind": "sweep", "stamp": "20260901-180000", "preset": "0000000b",
                "key": "spec-draft-n-max", "restore": "9", "file": "models.ini",
            });
            std::fs::write(
                bench.join("sweep-pending-20260901-180000.json"),
                marker.to_string(),
            )
            .unwrap();
            let log = fake::log();
            let c = v4c_fake(&log).with_file(
                "models.ini",
                "[1111aaaa]\nmodel = /m/a.gguf\ndisplay-name = 0000000b\n[0000000b]\nmodel = /m/b.gguf\ndisplay-name = Beta\n",
            );
            fake::scoped(fake::backend(c), || {
                assert_eq!(markers("1111aaaa", "spec-draft-n-max").len(), 0, "A's id");
            });
        },
    );
}

/// V4c review (c, red): a refusal names the profile by its NAME, even when the
/// user typed the id.
#[test]
fn v4c_c_no_instance_profile_model_names_the_profile_not_its_id() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file("models.ini", V4C_FAST)
        .with_profile_entry_keys("prof", "default", "Other", &[]);
    c.instances[0].instance_profile = Some("prof".into());
    let err = fake::scoped(fake::backend(c), || {
        set_key("0a1b2c3d", "n-gpu-layers", "30").expect_err("no entry for it")
    });
    assert!(err.contains("Fast"), "{err}");
    assert!(!err.contains("0a1b2c3d"), "the id is printed: {err}");
}

/// V3c: the sweep's readiness wait polls the endpoint's host: a llama-server
/// bound to 127.0.0.2 only answers the probe.
#[test]
fn v3c_wait_ready_polls_the_endpoint_host() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.2", 0)).expect("bind 127.0.0.2");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    let ep = pai_core::http::Endpoint {
        host: "127.0.0.2".into(),
        port,
    };
    wait_ready(&ep).expect("the server on 127.0.0.2 answers the probe");
}

// ── Bug (2026-12-06): a model-key sweep refused by the entry's placement keys ──

/// The node of the report: instance `default` runs the instance profile
/// `prof`, whose entry `[prof/Qwen]` carries the placement keys (`fit = off`
/// among them). models.ini holds the model profile's own keys only: no `fit`.
fn placement_fake(
    log: &crate::server_control::fake::Log,
) -> crate::server_control::fake::FakeClient {
    use crate::server_control::fake::FakeClient;
    use pai_core::client::InstanceState;
    let mut c = FakeClient::new(log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file(
            "models.ini",
            "[Qwen]\nmodel = /models/Qwen.gguf\nspec-draft-n-max = 6\n",
        )
        .with_profile_entry_keys(
            "prof",
            "default",
            "Qwen",
            &[
                ("fit", "off"),
                ("split-mode", "layer"),
                ("ctx-size", "4096"),
                ("ubatch-size", "512"),
                ("parallel", "2"),
            ],
        );
    c.instances[0].instance_profile = Some("prof".into());
    c
}

/// A sweep of a MODEL key writes models.ini a section the manager accepts: the
/// manager refuses a model profile section that carries a placement key once
/// the tree is migrated (`checks::model_profile_placement`, judged in
/// `manager/service.rs`), and the section the save renders carries `fit` (rendered `fit = on`)
/// although models.ini never had one. The entry is not touched.
#[test]
fn placement_a_model_key_sweep_writes_a_section_the_manager_accepts() {
    use crate::server_control::fake;
    use pai_core::checks;
    let log = fake::log();
    let c = placement_fake(&log);
    let files = c.files.clone();
    let entries = c.entries_set.clone();
    fake::scoped(fake::backend(c), || {
        set_key("Qwen", "spec-draft-n-max", "8").expect("the model key is written")
    });
    let written = files
        .lock()
        .unwrap()
        .get("models.ini")
        .cloned()
        .expect("models.ini is written");
    assert_eq!(
        checks::model_profile_placement(&written)
            .err()
            .map(|r| r.key),
        None,
        "the manager refuses a placement key in the model section:\n{written}"
    );
    assert!(
        emits(&written, "spec-draft-n-max") && written.contains("spec-draft-n-max = 8"),
        "the swept key is written: {written}"
    );
    assert!(
        ip7b_entry(&entries).is_none(),
        "the entry is not written for a model key"
    );
}

/// A sweep whose legs all fail and whose restore succeeds leaves no pending
/// marker behind: the key is back on its original value, so nothing is
/// interrupted. Legs fail on the start (`fail_actions`), so no llama-server or
/// llama-bench runs. Isolated: the marker and bench.db live under the data root.
#[test]
fn all_failed_sweep_removes_its_marker_after_restoring() {
    isolated(
        "bench::sweep::tests::all_failed_sweep_removes_its_marker_after_restoring",
        || {
            use crate::server_control::fake::{self, FakeClient};
            use pai_core::client::{ClientError, InstanceState};
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let log = fake::log();
            let mut c = FakeClient::new(&log, InstanceState::Inactive)
                .with_instance("default", "default", 8080)
                .with_file(
                    "models.ini",
                    "[Qwen]\nmodel = /models/Qwen.gguf\nspec-draft-n-max = 6\n",
                );
            c.fail_actions = Some(ClientError::Unavailable);
            let files = c.files.clone();
            let opts = Opts {
                model_profile: "Qwen".into(),
                key: Some("spec-draft-n-max".into()),
                values: vec!["2".into(), "3".into()],
                plan: Plan {
                    prompt: "hello".into(),
                    prompt_file: None,
                    ..Plan::default()
                },
                apply: Apply::Original,
                restore_to: None,
                campaign: String::new(),
                question: String::new(),
            };
            let result = fake::scoped(fake::backend(c), || run(&opts));
            assert!(result.is_err(), "every leg failed: {result:?}");
            let text = files
                .lock()
                .unwrap()
                .get("models.ini")
                .cloned()
                .expect("models.ini");
            assert!(
                emits(&text, "spec-draft-n-max") && text.contains("spec-draft-n-max = 6"),
                "the key is back on its original value: {text}"
            );
            assert_eq!(
                ip7b_markers_on_disk(),
                Vec::<std::path::PathBuf>::new(),
                "the restored sweep leaves no pending marker"
            );
        },
    );
}

// ── Bug (2026-12-06): the concurrency scenarios ignore the entry's parallel ──

/// The `--instance` of the report runs the instance profile `prof`, whose entry
/// `[prof/Qwen]` carries `parallel = 1` (a placement key, moved out of models.ini
/// by IP7). models.ini has no `parallel`, so the model profile reads none and the
/// concurrency scenarios would size themselves at llama-server's auto 4.
#[test]
fn concurrency_scenarios_read_the_entry_parallel_under_the_manager() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file("models.ini", "[Qwen]\nmodel = /models/Qwen.gguf\n")
        .with_shadow("prof", "default", "22222222", "Qwen", &[("parallel", "1")]);
    c.instances[0].instance_profile = Some("prof".into());
    let scenarios =
        fake::scoped(fake::backend(c), || all_scenarios("Qwen")).expect("the scenarios of Qwen");
    assert_eq!(
        scenarios,
        vec![crate::bench::Concurrency::Single],
        "the entry says one slot: no concurrent scenario"
    );
}

/// Several Shadows of one model are not a refusal here: the scenarios are sized
/// by the entry a run measures, the first one switched on (file order).
#[test]
fn concurrency_scenarios_of_several_shadows_read_the_measured_entry() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file("models.ini", "[Qwen]\nmodel = /models/Qwen.gguf\n");
    for (drawn, keys) in [
        ("11111111", [("enabled", "false"), ("parallel", "4")]),
        ("22222222", [("enabled", "true"), ("parallel", "1")]),
        ("33333333", [("enabled", "true"), ("parallel", "4")]),
    ] {
        c = c.with_shadow("prof", "default", drawn, "Qwen", &keys);
    }
    c.instances[0].instance_profile = Some("prof".into());
    assert_eq!(
        fake::scoped(fake::backend(c), || all_scenarios("Qwen")),
        Ok(vec![crate::bench::Concurrency::Single])
    );
}

// ── parallel_of: the entry's `parallel` under the manager (guards) ──────

/// The fake of the manager with `prof` listing `Qwen` (the entry holds
/// `keys`) and models.ini with no `parallel`: the only `parallel` a test
/// can see is the entry's.
fn parallel_fake(
    log: &crate::server_control::fake::Log,
    keys: &[(&str, &str)],
) -> crate::server_control::fake::FakeClient {
    use crate::server_control::fake::FakeClient;
    use pai_core::client::InstanceState;
    let mut c = FakeClient::new(log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file(
            "models.ini",
            "[Qwen]\nmodel = /models/Qwen.gguf\n[Other]\nmodel = /models/Other.gguf\n",
        )
        .with_shadow("prof", "default", "22222222", "Qwen", keys);
    c.instances[0].instance_profile = Some("prof".into());
    c
}

/// An entry `[prof/Qwen]` with `parallel = 3` gives 3 although models.ini has
/// none: the value the concurrency scenarios are sized by.
#[test]
fn parallel_of_reads_the_entry_parallel_when_models_ini_has_none() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = parallel_fake(&log, &[("parallel", "3")]);
    let got = fake::scoped(fake::backend(c), || {
        let profile = load_one("Qwen")?;
        parallel_of(&profile)
    });
    assert_eq!(got, Ok(Some(3)));
}

/// An entry without `parallel` gives None (llama-server's auto), not the
/// models.ini value: here models.ini has none either.
#[test]
fn parallel_of_is_none_when_the_entry_has_no_parallel() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = parallel_fake(&log, &[("n-gpu-layers", "20")]);
    let got = fake::scoped(fake::backend(c), || {
        let profile = load_one("Qwen")?;
        parallel_of(&profile)
    });
    assert_eq!(got, Ok(None));
}

/// A model the instance profile does not list is the keyed
/// `no-instance-profile-model`, not a silent None from models.ini.
#[test]
fn parallel_of_refuses_a_model_the_instance_profile_does_not_list() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = parallel_fake(&log, &[("parallel", "3")]);
    let got = fake::scoped(fake::backend(c), || {
        let profile = load_one("Other")?;
        parallel_of(&profile)
    });
    let err = got.expect_err("Other has no entry in prof");
    assert!(
        err.contains(&strings::fill(
            "no-instance-profile-model",
            &[&"prof", &"Other"]
        )),
        "{err}"
    );
}

/// On `Direct` (macOS) `parallel` is the model profile's own field, read from
/// models.ini; no instance profile is asked.
#[test]
fn parallel_of_reads_models_ini_on_direct() {
    use crate::server_control::Backend;
    let profile = model_profiles::ModelProfile {
        id: "Qwen".into(),
        name: "Qwen".into(),
        parallel: Some(3),
        ..Default::default()
    };
    let got = crate::server_control::fake::scoped(Backend::Direct, || parallel_of(&profile));
    assert_eq!(got, Ok(Some(3)));
}

// ── Bug (2026-12-06): the fit comment stays when its unset `fit` line is dropped ──

/// A model-key save under the manager drops the `fit` line the file's section did
/// not carry (`without_unset_fit`). The comment that introduces `fit` ("Always
/// written: ...") describes that line, so it goes with it: the saved section has
/// no "Always written" claim for a key that is not there.
#[test]
fn placement_an_unset_fit_drops_its_comment_too() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = placement_fake(&log);
    let files = c.files.clone();
    fake::scoped(fake::backend(c), || {
        set_key("Qwen", "spec-draft-n-max", "8").expect("the model key is written")
    });
    let written = files
        .lock()
        .unwrap()
        .get("models.ini")
        .cloned()
        .expect("models.ini is written");
    assert!(
        !emits(&written, "fit"),
        "the unset fit line is dropped: {written}"
    );
    assert!(
        !written.contains("Always written"),
        "the comment of a dropped fit line goes with it: {written}"
    );
    assert!(
        !written.contains("; fit = on lets llama.cpp"),
        "the fit comment's first line goes with it: {written}"
    );
}

/// The other half: a `fit` the file already carries stays, and a comment already
/// in its section stays with it. A section with no fit comment gets none added.
#[test]
fn placement_a_set_fit_keeps_its_line_and_comment() {
    use crate::server_control::fake;
    let run = |text: &str| -> String {
        let log = fake::log();
        let c = placement_fake(&log).with_file("models.ini", text);
        let files = c.files.clone();
        fake::scoped(fake::backend(c), || {
            set_key("Qwen", "spec-draft-n-max", "8").expect("the model key is written")
        });
        let written = files
            .lock()
            .unwrap()
            .get("models.ini")
            .cloned()
            .expect("models.ini is written");
        written
    };
    let with_comment = run(
        "[Qwen]\nmodel = /models/Qwen.gguf\n; fit = on lets llama.cpp fit the context. Always written by pai.\nfit = on\nspec-draft-n-max = 6\n",
    );
    assert!(
        emits(&with_comment, "fit") && with_comment.contains("fit = on\n"),
        "the fit the file carried stays: {with_comment}"
    );
    assert!(
        with_comment.contains("; fit = on lets llama.cpp fit the context. Always written by pai."),
        "the comment already in the section stays: {with_comment}"
    );
    let without = run("[Qwen]\nmodel = /models/Qwen.gguf\nfit = on\nspec-draft-n-max = 6\n");
    assert!(
        !without.contains("; fit = on lets llama.cpp"),
        "no fit comment is added to a section that had none: {without}"
    );
}

// The sweep's put-back of a key rewrites the section it sweeps: the same
// hand-written section as the save pins, with its key order, comment and blank
// line. Only the put-back line may change.
#[test]
fn sweep_put_back_edits_only_the_changed_line_of_a_hand_written_section() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    let text = "; my own notes, not pai's\n\
[qwen]\n\
backend-sampling = false\n\
; the one I tuned last week\n\
model = /models/qwen.gguf\n\
\n\
parallel = 2\n\
[other]\n\
model = /models/other.gguf\n\
parallel = 1\n";
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file("models.ini", text);
    let files = c.files.clone();
    fake::scoped(fake::backend(c), || {
        super::set_key("qwen", "backend-sampling", "true")
    })
    .expect("the put-back writes");
    let written = files
        .lock()
        .unwrap()
        .get("models.ini")
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        written,
        text.replace("backend-sampling = false\n", "backend-sampling = true\n"),
        "only the put-back line may differ"
    );
}

// ── STEP 31 slice 3: a sweep writes the Shadow's entry ───────────────────

/// STEP 31 3 (coordinator, item 2): a sweep's placement write lands on the
/// Shadow of the model profile the profile holds for it, never on a plain
/// entry named after the model.
#[test]
fn s31_3_app_4_a_sweep_placement_write_lands_on_the_shadow() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::InstanceState;
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file("models.ini", "[Qwen]\nmodel = /models/Qwen.gguf\n")
        .with_shadow(
            "prof",
            "default",
            "5a1b2c3d",
            "Qwen",
            &[("n-gpu-layers", "20"), ("display-name", "Qwen tuned")],
        );
    c.instances[0].instance_profile = Some("prof".into());
    let entries = c.entries_set.clone();
    fake::scoped(fake::backend(c), || {
        set_key("Qwen", "n-gpu-layers", "30").expect("the entry takes the key")
    });
    let (model, keys) = entries
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(p, _, _)| p == "prof")
        .map(|(_, m, k)| (m.clone(), k.clone()))
        .expect("the entry was saved");
    assert_eq!(model, "5a1b2c3d", "the Shadow's entry is written");
    assert!(
        keys.contains(&("n-gpu-layers".into(), "30".into())),
        "{keys:?}"
    );
}

// ── A sweep of an entry key and a switched-off configuration ────────────

/// The manager with `prof` listing `Qwen` in one Shadow per `(id, enabled)`.
fn switched_fake(
    log: &crate::server_control::fake::Log,
    shadows: &[(&str, &str)],
) -> crate::server_control::fake::FakeClient {
    use crate::server_control::fake::FakeClient;
    use pai_core::client::InstanceState;
    let mut c = FakeClient::new(log, InstanceState::Inactive)
        .with_instance("default", "default", 8080)
        .with_file("models.ini", "[Qwen]\nmodel = /models/Qwen.gguf\n");
    for (drawn, enabled) in shadows {
        let keys = [("enabled", *enabled), ("ubatch-size", "512")];
        c = c.with_shadow("prof", "default", drawn, "Qwen", &keys);
    }
    c.instances[0].instance_profile = Some("prof".into());
    c
}

/// The measure would skip the switched-off entry, so the sweep is refused with
/// a text of its own before anything is written, marked or started.
#[test]
fn a_sweep_over_a_switched_off_configuration_is_refused_before_any_write() {
    isolated(
        "bench::sweep::tests::a_sweep_over_a_switched_off_configuration_is_refused_before_any_write",
        || {
            use crate::server_control::fake;
            use pai_core::client::ClientError;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let log = fake::log();
            let mut c = switched_fake(&log, &[("11111111", "false")]);
            // Should the sweep go on, its legs fail at the start: nothing runs.
            c.fail_actions = Some(ClientError::Unavailable);
            let entries = c.entries_set.clone();
            let mut o = opts(&["256"]);
            o.model_profile = "Qwen".into();
            o.key = Some("ubatch-size".into());
            o.plan.prompt = "hello".into();
            o.plan.prompt_file = None;
            o.plan.reps = 1;
            let result = fake::scoped(fake::backend(c), || run(&o));
            let err = result.expect_err("refused");
            assert_eq!(
                err,
                strings::fill("instance-profile-model-off", &[&"prof", &"Qwen"])
            );
            assert!(err.contains("Qwen") && err.contains("switched off"), "{err}");
            assert!(entries.lock().unwrap().is_empty(), "an entry was written");
            assert_eq!(fake::actions(&log), Vec::<String>::new(), "server touched");
            assert_eq!(ip7b_markers_on_disk(), Vec::<std::path::PathBuf>::new());
        },
    );
}

/// Guard: with one configuration on and one off, the sweep's write goes to the
/// measured one or is refused (today: several), never to the other.
#[test]
fn a_swept_key_is_never_written_to_a_configuration_that_is_not_measured() {
    use crate::server_control::fake;
    let log = fake::log();
    let c = switched_fake(&log, &[("11111111", "false"), ("22222222", "true")]);
    let entries = c.entries_set.clone();
    let result = fake::scoped(fake::backend(c), || set_key("Qwen", "ubatch-size", "256"));
    let written = entries.lock().unwrap();
    assert!(
        written.iter().all(|(_, entry, _)| entry == "22222222"),
        "{written:?}"
    );
    assert_eq!(result.is_err(), written.is_empty(), "{result:?}");
}

// ── The restores of a configuration switched off during a run ──────────

type Profiles = std::sync::Arc<std::sync::Mutex<Vec<pai_core::client::InstanceProfileInfo>>>;

fn switch_off(profiles: &Profiles) {
    let mut profiles = profiles.lock().unwrap();
    let p = &mut profiles[0];
    p.revision =
        pai_core::instance_profiles::set_entry_enabled(&p.revision, "prof", "22222222", false);
}

/// `ubatch-size` of the entry, which must still be switched off.
fn off_entry_ubatch(profiles: &Profiles) -> Option<String> {
    let revision = profiles.lock().unwrap()[0].revision.clone();
    let entry = pai_core::instance_profiles::parse(&revision)
        .remove(0)
        .entries
        .remove(0);
    assert!(!entry.enabled, "{revision}");
    entry
        .keys
        .into_iter()
        .find(|(k, _)| k == "ubatch-size")
        .map(|(_, v)| v)
}

/// A sweep whose configuration is switched off at its first leg's server stop:
/// the value the entry is left with, and the markers left pending.
fn sweep_switched_off_midway(restore_to: Option<&str>) -> (Option<String>, Vec<PathBuf>) {
    use crate::server_control::fake;
    use pai_core::client::ClientError;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let mut c = switched_fake(&log, &[("22222222", "true")]);
    let profiles = c.profiles.clone();
    let hooked = profiles.clone();
    c.on_action = Some(Box::new(move || switch_off(&hooked)));
    c.fail_actions = Some(ClientError::Unavailable);
    let mut o = opts(&["256"]);
    o.model_profile = "Qwen".into();
    o.key = Some("ubatch-size".into());
    o.plan.prompt = "hello".into();
    o.plan.prompt_file = None;
    o.plan.reps = 1;
    o.restore_to = restore_to.map(str::to_string);
    let _ = fake::scoped(fake::backend(c), || run(&o));
    (off_entry_ubatch(&profiles), ip7b_markers_on_disk())
}

#[test]
fn the_end_restore_writes_a_configuration_switched_off_during_the_sweep() {
    isolated(
        "bench::sweep::tests::the_end_restore_writes_a_configuration_switched_off_during_the_sweep",
        || {
            assert_eq!(
                sweep_switched_off_midway(None),
                (Some("512".to_string()), vec![])
            );
        },
    );
}

#[test]
fn restore_to_writes_a_configuration_switched_off_during_the_sweep() {
    isolated(
        "bench::sweep::tests::restore_to_writes_a_configuration_switched_off_during_the_sweep",
        || {
            assert_eq!(
                sweep_switched_off_midway(Some("128")),
                (Some("128".to_string()), vec![])
            );
        },
    );
}

#[test]
fn a_spec_restore_writes_a_configuration_switched_off_during_the_pass() {
    isolated(
        "bench::sweep::tests::a_spec_restore_writes_a_configuration_switched_off_during_the_pass",
        || {
            use crate::bench::spec::{apply_overrides, restore_overrides};
            use crate::server_control::fake;
            let dir = tempfile::tempdir().expect("tempdir");
            crate::paths::redirect_for_tests(dir.path());
            let log = fake::log();
            let c = switched_fake(&log, &[("22222222", "true")]);
            let profiles = c.profiles.clone();
            let result = fake::scoped(fake::backend(c), || {
                let restore = apply_overrides("Qwen", &[("ubatch-size".into(), "256".into())])
                    .expect("applied");
                switch_off(&profiles);
                restore_overrides("Qwen", restore)
            });
            assert_eq!(result, Ok(()));
            assert_eq!(off_entry_ubatch(&profiles), Some("512".to_string()));
        },
    );
}
