use super::*;
use crate::ini::parse_sections;

/// A llama.cpp pool in the shape of today's: CRLF line ends, a `[*]` section, comments, the
/// engine's spellings `temp` and `repeat-penalty`, and a section with no neutral key.
const LLAMA_POOL: &str = "\
[*]\r\n\
temp = 0.5\r\n\
\r\n\
[7453ad0c]\r\n\
; a comment that stays with the form\r\n\
display-name = Swift-Qwen4\r\n\
model = /models/q.gguf\r\n\
temp = 0.6\r\n\
top-k = 20\r\n\
repeat-penalty = 1.0\r\n\
reasoning-effort = high\r\n\
ctx-size = 8192\r\n\
\r\n\
[0badcafe]\r\n\
model = /models/plain.gguf\r\n";

/// A Strata pool: its sampling keys already have the neutral spelling.
const STRATA_POOL: &str = "\
[5e1a6831]\n\
# a comment\n\
display-name = Swift-Qwen4\n\
native = /models/trunk.gguf\n\
spec = mtp\n\
temperature = 0.6\n\
min-p = 0.0\n\
presence-penalty = 0.0\n\
repetition-penalty = 1.0\n\
reasoning-effort = high\n\
\n\
[00000001]\n\
native = /models/other.gguf\n";

/// The sections of a text as the reader sees them: id, keys, comments.
type Shape = Vec<(String, Vec<(String, String)>, Vec<String>)>;

fn shape(text: &str) -> Shape {
    parse_sections(text)
        .into_iter()
        .map(|s| (s.id, s.keys.into_iter().collect(), s.comments))
        .collect()
}

fn keys_of(text: &str, id: &str) -> Vec<String> {
    parse_sections(text)
        .into_iter()
        .find(|s| s.id == id)
        .map(|s| s.keys.into_keys().collect())
        .unwrap_or_default()
}

/// NB1: every neutral key has the llama.cpp spelling the design's table gives, two of them renamed.
#[test]
fn nb1_the_llama_cpp_spellings_of_the_neutral_keys() {
    let want = [
        ("display-name", "display-name"),
        ("temperature", "temp"),
        ("top-k", "top-k"),
        ("top-p", "top-p"),
        ("min-p", "min-p"),
        ("presence-penalty", "presence-penalty"),
        ("repetition-penalty", "repeat-penalty"),
        ("reasoning-effort", "reasoning-effort"),
    ];
    for (neutral, engine) in want {
        assert_eq!(
            engine_key(Engine::LlamaCpp, neutral),
            Some(engine),
            "{neutral}"
        );
        assert_eq!(
            neutral_key(Engine::LlamaCpp, engine),
            Some(neutral),
            "{engine}"
        );
    }
    assert_eq!(NEUTRAL_KEYS.to_vec(), want.map(|(n, _)| n).to_vec());
}

/// NB1: Strata reads every neutral key under its own name; any other key is no neutral key
/// and no key at all, on either engine.
#[test]
fn nb1_strata_keeps_the_neutral_spellings_and_other_keys_translate_to_nothing() {
    for neutral in NEUTRAL_KEYS {
        assert_eq!(
            engine_key(Engine::Strata, neutral),
            Some(neutral),
            "{neutral}"
        );
        assert_eq!(
            neutral_key(Engine::Strata, neutral),
            Some(neutral),
            "{neutral}"
        );
    }
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        assert_eq!(engine_key(engine, "model"), None);
        assert_eq!(neutral_key(engine, "ctx-size"), None);
    }
    assert_eq!(
        neutral_key(Engine::Strata, "temp"),
        None,
        "`temp` is llama.cpp's alone"
    );
    assert_eq!(
        neutral_key(Engine::LlamaCpp, "temperature"),
        None,
        "llama.cpp's spelling is `temp`: the neutral name is no engine key there"
    );
}

/// NB1: the record holds `display-name` and the neutral keys under their neutral names; the
/// form keeps the rest, with its comments, and the `[*]` section whole.
#[test]
fn nb1_a_llama_cpp_pool_splits_into_a_record_and_a_form() {
    let (record, form) = split(Engine::LlamaCpp, LLAMA_POOL);
    assert_eq!(
        keys_of(&record, "7453ad0c"),
        [
            "display-name",
            "reasoning-effort",
            "repetition-penalty",
            "temperature",
            "top-k"
        ],
    );
    let ids: Vec<String> = parse_sections(&record).into_iter().map(|s| s.id).collect();
    assert_eq!(
        ids,
        ["7453ad0c"],
        "a section with no neutral key and `[*]` have no record"
    );
    assert_eq!(keys_of(&form, "7453ad0c"), ["ctx-size", "model"]);
    assert_eq!(
        keys_of(&form, "*"),
        ["temperature"],
        "`[*]` stays whole in the form, its old spelling renamed"
    );
    assert!(form.contains("; a comment that stays with the form"));
    assert_eq!(keys_of(&form, "0badcafe"), ["model"]);
}

/// NB1: split then view gives back the sections, keys, values and comments of a llama.cpp pool,
/// with `temp` and `repeat-penalty` restored, `[*]` and CRLF included.
#[test]
fn nb1_split_then_view_is_the_llama_cpp_pool() {
    let (record, form) = split(Engine::LlamaCpp, LLAMA_POOL);
    assert_eq!(
        shape(&view(Engine::LlamaCpp, &record, &form)),
        shape(LLAMA_POOL)
    );
}

/// NB1: the same for a Strata pool.
#[test]
fn nb1_split_then_view_is_the_strata_pool() {
    let (record, form) = split(Engine::Strata, STRATA_POOL);
    assert_eq!(keys_of(&form, "5e1a6831"), ["native", "spec"]);
    assert_eq!(
        shape(&view(Engine::Strata, &record, &form)),
        shape(STRATA_POOL)
    );
}

/// NB1: with no record the view is the form (the readers switch before the migration).
#[test]
fn nb1_the_view_of_no_record_is_the_form() {
    assert_eq!(view(Engine::LlamaCpp, "", LLAMA_POOL), LLAMA_POOL);
}

/// NB1: the neutral lines come after the form's own, in the record's order, translated to the
/// engine's names; the form's lines are untouched.
#[test]
fn nb1_the_view_appends_the_neutral_keys_after_the_form_in_the_records_order() {
    let record = "[m]\ndisplay-name = M\nrepetition-penalty = 1.1\ntemperature = 0.7\n";
    let form = "[m]\nmodel = /x.gguf\nctx-size = 4096\n";
    assert_eq!(
        view(Engine::LlamaCpp, record, form)
            .replace("\r\n", "\n")
            .trim_end(),
        "[m]\nmodel = /x.gguf\nctx-size = 4096\ndisplay-name = M\nrepeat-penalty = 1.1\ntemp = 0.7"
    );
}

/// NB1: a record section with no form is no section of the pool, and a form with no record
/// section is served as it is.
#[test]
fn nb1_the_view_has_one_section_per_form_section() {
    let record = "[only-record]\ntemperature = 0.7\n\n[both]\ntop-k = 5\n";
    let form = "[both]\nmodel = /x.gguf\n\n[only-form]\nmodel = /y.gguf\n";
    let got = shape(&view(Engine::LlamaCpp, record, form));
    let ids: Vec<&str> = got.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(ids, ["both", "only-form"]);
    assert_eq!(got[1].1, [("model".to_string(), "/y.gguf".to_string())]);
}

/// NB1: a record holding a key that is not neutral is refused, naming the key (point 6).
#[test]
fn nb1_a_record_with_an_engine_key_is_refused_naming_it() {
    assert_eq!(
        check_record("[m]\ndisplay-name = M\ntemperature = 1\n"),
        Ok(())
    );
    for key in ["model", "ctx-size"] {
        assert_eq!(
            check_record(&format!("[m]\ntemperature = 1\n{key} = x\n")),
            Err(Refusal {
                key: "model-profile-engine-key",
                values: vec![key.to_string()]
            }),
            "{key}"
        );
    }
    // The old spelling is judged first, wherever it appears: in the record it is the
    // neutral-name refusal, not an engine key.
    for (old, new) in [
        ("temp", "temperature"),
        ("repeat-penalty", "repetition-penalty"),
    ] {
        assert_eq!(
            check_record(&format!("[m]\n{old} = 1\n")),
            Err(Refusal {
                key: "model-profile-neutral-name",
                values: vec![old.to_string(), new.to_string()]
            }),
            "{old}"
        );
    }
}

/// NB1: a form holding a neutral key is refused, naming the key, on either engine.
#[test]
fn nb1_a_form_with_a_neutral_key_is_refused_naming_it() {
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        assert_eq!(check_form(engine, "[m]\nmodel = /x.gguf\n"), Ok(()));
        for key in ["display-name", "top-k", "min-p", "reasoning-effort"] {
            assert_eq!(
                check_form(engine, &format!("[m]\nmodel = /x.gguf\n{key} = 1\n")),
                Err(Refusal {
                    key: "model-profile-neutral-in-form",
                    values: vec![key.to_string()]
                }),
                "{engine:?} {key}"
            );
        }
    }
    assert_eq!(
        check_form(Engine::LlamaCpp, "[m]\ntemperature = 1\n")
            .unwrap_err()
            .key,
        "model-profile-neutral-in-form"
    );
}

/// NB1: a llama.cpp form naming `temp` or `repeat-penalty` is refused with the neutral key
/// beside it (the user's answer 3); Strata's form is not judged by that rule.
#[test]
fn nb1_a_llama_cpp_form_with_the_old_spelling_is_refused_naming_the_new_key() {
    for (old, new) in [
        ("temp", "temperature"),
        ("repeat-penalty", "repetition-penalty"),
    ] {
        assert_eq!(
            check_form(Engine::LlamaCpp, &format!("[m]\nmodel = /x\n{old} = 1\n")),
            Err(Refusal {
                key: "model-profile-neutral-name",
                values: vec![old.to_string(), new.to_string()]
            }),
            "{old}"
        );
    }
    assert_eq!(
        check_form(Engine::Strata, "[m]\nnative = /x\ntemp = 1\n"),
        Ok(())
    );
}

/// NB1: llama.cpp's `[*]` is the one form section that may hold neutral keys, in the neutral
/// spelling; its old spelling is refused like anywhere else. Any other section still refuses
/// the neutral key.
#[test]
fn nb1_the_llama_cpp_defaults_section_takes_the_neutral_spelling_only() {
    assert_eq!(
        check_form(
            Engine::LlamaCpp,
            "[*]\ntemperature = 0.5\nrepetition-penalty = 1.1\ntop-k = 20\n"
        ),
        Ok(())
    );
    for (old, new) in [
        ("temp", "temperature"),
        ("repeat-penalty", "repetition-penalty"),
    ] {
        assert_eq!(
            check_form(Engine::LlamaCpp, &format!("[*]\n{old} = 1\n")),
            Err(Refusal {
                key: "model-profile-neutral-name",
                values: vec![old.to_string(), new.to_string()]
            }),
            "[*] {old}"
        );
    }
    assert_eq!(
        check_form(
            Engine::LlamaCpp,
            "[*]\ntemperature = 1\n\n[m]\ntemperature = 2\n"
        )
        .unwrap_err()
        .key,
        "model-profile-neutral-in-form",
        "only `[*]` may hold it"
    );
}

/// NB1: the view translates `[*]`'s neutral keys to llama.cpp's names in place, with no record
/// section for it.
#[test]
fn nb1_the_view_translates_the_defaults_section_to_llama_cpps_names() {
    let form = "[*]\ntemperature = 0.5\nrepetition-penalty = 1.1\n\n[m]\nmodel = /x\n";
    let got = shape(&view(Engine::LlamaCpp, "[m]\ntop-k = 5\n", form));
    assert_eq!(
        got[0].1,
        [
            ("repeat-penalty".to_string(), "1.1".to_string()),
            ("temp".to_string(), "0.5".to_string())
        ]
    );
}

/// Split then view, as text.
fn round(engine: Engine, pool: &str) -> String {
    let (record, form) = split(engine, pool);
    view(engine, &record, &form)
}

/// NB1 D1: a llama.cpp pool whose only neutral keys are in `[*]` has an empty record, and the
/// view still hands llama-server its own names (`temp`, `repeat-penalty`), never the neutral ones.
#[test]
fn nb1_d1_an_empty_record_still_translates_the_defaults_section() {
    let pool = "[*]\ntemp = 0.5\nrepeat-penalty = 1.1\n\n[m]\nmodel = /x\n";
    let (record, _) = split(Engine::LlamaCpp, pool);
    assert!(parse_sections(&record).is_empty(), "no record: {record:?}");
    let got = round(Engine::LlamaCpp, pool);
    assert_eq!(shape(&got), shape(pool), "{got}");
    assert!(
        !got.contains("temperature") && !got.contains("repetition-penalty"),
        "{got}"
    );
}

/// NB1 D2: `[*]` is llama.cpp's alone: in a Strata pool it is an ordinary section, its neutral
/// keys go to the record and come back unchanged.
#[test]
fn nb1_d2_a_strata_defaults_section_is_an_ordinary_section() {
    let pool = "[*]\ntemperature = 0.5\nnative = /x\n\n[m]\nnative = /y\n";
    let (record, form) = split(Engine::Strata, pool);
    assert_eq!(keys_of(&record, "*"), ["temperature"], "{record}");
    assert_eq!(keys_of(&form, "*"), ["native"], "{form}");
    assert_eq!(shape(&view(Engine::Strata, &record, &form)), shape(pool));
}

/// NB1 D3: llama.cpp reads `temperature` as `--temp`, so a hand-written `temperature` in a
/// llama.cpp profile section moves to the record and comes back as `temp`; it is never left
/// in the form to be refused.
#[test]
fn nb1_d3_a_hand_written_temperature_in_a_llama_cpp_section_moves_to_the_record() {
    let pool = "[m]\nmodel = /x\ntemperature = 0.7\n";
    let (record, form) = split(Engine::LlamaCpp, pool);
    assert_eq!(keys_of(&record, "m"), ["temperature"], "{record}");
    assert_eq!(keys_of(&form, "m"), ["model"], "{form}");
    assert_eq!(
        keys_of(&round(Engine::LlamaCpp, pool), "m"),
        ["model", "temp"]
    );
}

/// NB1: a moved line keeps its whole right-hand side verbatim: an inline comment, and a `#`
/// or `;` inside a value.
#[test]
fn nb1_a_moved_line_keeps_its_right_hand_side_verbatim() {
    let pool = "[m]\nmodel = /x\ntemp = 0.6 ; hot\ndisplay-name = C# model; v2\n";
    let (record, _) = split(Engine::LlamaCpp, pool);
    assert!(record.contains("temperature = 0.6 ; hot"), "{record}");
    assert!(record.contains("display-name = C# model; v2"), "{record}");
    let got = round(Engine::LlamaCpp, pool);
    assert!(got.contains("temp = 0.6 ; hot"), "{got}");
    assert!(got.contains("display-name = C# model; v2"), "{got}");
}

/// NB1: keys are judged case-sensitively everywhere: `TEMP` is no old spelling and no neutral
/// key, so split leaves it in the form (and in `[*]`) and the check does not refuse it.
#[test]
fn nb1_keys_are_judged_case_sensitively() {
    let pool = "[*]\nTEMP = 1\n\n[m]\nmodel = /x\nTEMP = 2\nTop-K = 3\n";
    let (record, form) = split(Engine::LlamaCpp, pool);
    assert!(
        parse_sections(&record).is_empty(),
        "nothing moved: {record:?}"
    );
    assert_eq!(keys_of(&form, "*"), ["TEMP"], "{form}");
    assert_eq!(keys_of(&form, "m"), ["TEMP", "Top-K", "model"], "{form}");
    assert_eq!(check_form(Engine::LlamaCpp, pool), Ok(()));
    assert_eq!(
        check_record("[m]\nTEMP = 1\n").unwrap_err().key,
        "model-profile-engine-key"
    );
}

/// NB1: two sections of one id: the view adds the record's lines once, to the first of them.
#[test]
fn nb1_duplicate_sections_get_the_records_lines_once_in_the_first() {
    let record = "[m]\ntop-k = 5\n";
    let form = "[m]\nmodel = /a\n\n[m]\nmodel = /b\n";
    let got = view(Engine::LlamaCpp, record, form);
    assert_eq!(got.matches("top-k = 5").count(), 1, "{got}");
    assert!(
        got.find("top-k = 5") < got.find("/b"),
        "in the first section: {got}"
    );
}

/// NB1: a pool with no neutral key comes back byte for byte: an empty value, a duplicate key, a
/// spaced header, a form with no trailing newline, CRLF.
#[test]
fn nb1_a_pool_without_neutral_keys_comes_back_byte_for_byte() {
    for pool in [
        "[m]\nchat-template =\nmodel = /x\n",
        "[m]\nctx-size = 1\nctx-size = 2\n",
        "[ m ]\nmodel = /x\n",
        "[m]\nmodel = /x",
        "[m]\r\nmodel = /x\r\n\r\n[n]\r\nmodel = /y",
    ] {
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            assert_eq!(round(engine, pool), pool, "{engine:?} {pool:?}");
        }
    }
}

/// NB1: neutral keys with an empty value, a duplicate key, a spaced header and no trailing
/// newline survive split then view with the same sections, keys and values.
#[test]
fn nb1_odd_neutral_lines_round_trip() {
    for pool in [
        "[m]\nmodel = /x\ntop-k =\n",
        "[m]\nmodel = /x\ntemp = 1\ntemp = 2\n",
        "[ m ]\nmodel = /x\ntemp = 1\n",
        "[m]\nmodel = /x\ntemp = 1",
        "[m]\nmodel = /x\ntemp = 1\n\n[n]\nmodel = /y\ntop-p = 0.9",
    ] {
        assert_eq!(
            shape(&round(Engine::LlamaCpp, pool)),
            shape(pool),
            "{pool:?}"
        );
    }
}

/// NB9a.3: a record section belongs to the form section of the same id in any letter case, and
/// its lines are added once even when two form sections differ in case only.
#[test]
fn nb9a_the_view_matches_an_id_in_any_letter_case() {
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        let got = view(
            engine,
            "[ABCD1234]\ntop-k = 5\n",
            "[abcd1234]\nmodel = /a\n\n[Abcd1234]\nmodel = /b\n",
        );
        assert_eq!(got.matches("top-k = 5").count(), 1, "{engine:?}: {got}");
        assert!(
            got.find("top-k = 5") < got.find("/b"),
            "{engine:?}, in the first section: {got}"
        );
    }
}

/// NB9a: a view split again gives the form back byte for byte (blank lines included), or the
/// form grows at every write of the view.
#[test]
fn nb9a_a_view_split_again_is_the_form() {
    let record = "[a]\ntemperature = 0.3\n\n[b]\ntop-k = 5\n";
    let lf = "[a]\nmodel = /a\n\n[b]\nmodel = /b\n\n";
    for form in [lf.to_string(), lf.replace('\n', "\r\n")] {
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            let (_, back) = split(engine, &view(engine, record, &form));
            assert_eq!(back, form, "{engine:?}");
        }
    }
}

// A byte order mark on the first section's line: the section is viewed,
// form-checked, split and migrated like the others, and the mark never enters
// a record.
const BOM_FORM: &str = "[first]\nmodel = /models/a.gguf\n";
const BOM_POOL: &str = "[first]\ndisplay-name = A\nmodel = /models/a.gguf\n";

#[test]
fn bom_the_view_adds_the_record_to_the_first_section() {
    let record = "[first]\ntemperature = 0.5\n";
    let plain = view(Engine::LlamaCpp, record, BOM_FORM);
    assert_ne!(plain, BOM_FORM, "the fixture adds a line");
    assert_eq!(
        view(Engine::LlamaCpp, record, &format!("\u{feff}{BOM_FORM}")),
        format!("\u{feff}{plain}")
    );
}

#[test]
fn bom_the_form_check_judges_the_first_section() {
    // `[*]` may hold a neutral key, so it must be seen as `[*]` behind the mark.
    let form = "[*]\ntemperature = 0.5\n";
    let plain = check_form(Engine::LlamaCpp, form);
    assert_eq!(plain, Ok(()), "the fixture is accepted without the mark");
    assert_eq!(
        check_form(Engine::LlamaCpp, &format!("\u{feff}{form}")),
        plain
    );
}

#[test]
fn bom_the_split_takes_the_first_section_into_a_record_without_the_mark() {
    let (record, form) = split(Engine::LlamaCpp, BOM_POOL);
    assert!(!record.is_empty(), "the fixture moves a name");
    assert_eq!(
        split(Engine::LlamaCpp, &format!("\u{feff}{BOM_POOL}")),
        (record, format!("\u{feff}{form}"))
    );
}

/// The record, the llama.cpp form and the count of notes of a neutral plan.
fn bom_plan(record: &str, pool: &str) -> (Option<String>, Option<String>, usize) {
    let plan = crate::neutral::plan(
        record,
        [(Engine::LlamaCpp, pool), (Engine::Strata, "")],
        ["", ""],
    )
    .expect("a plan");
    (plan.record, plan.forms[0].clone(), plan.log.len())
}

#[test]
fn bom_the_neutral_plan_migrates_the_first_section() {
    let (record, form, notes) = bom_plan("", BOM_POOL);
    assert!(record.is_some() && form.is_some(), "the fixture migrates");
    assert_eq!(
        bom_plan("", &format!("\u{feff}{BOM_POOL}")),
        (record, form.map(|form| format!("\u{feff}{form}")), notes)
    );
}

#[test]
fn bom_the_neutral_plan_keeps_a_conflicting_value_of_the_first_section() {
    let held = "[first]\ntemperature = 0.5\n";
    let pool = "[first]\ntemperature = 0.7\nmodel = /models/a.gguf\n";
    let (record, form, notes) = bom_plan(held, pool);
    assert_eq!(notes, 1, "the fixture is a kept conflict");
    assert_eq!(
        bom_plan(held, &format!("\u{feff}{pool}")),
        (record, form.map(|form| format!("\u{feff}{form}")), notes)
    );
}
