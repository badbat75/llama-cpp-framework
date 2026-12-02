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
