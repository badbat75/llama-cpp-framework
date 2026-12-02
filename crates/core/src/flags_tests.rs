use super::*;

#[test]
fn a_plain_flag_is_off_for_each_of_the_four_falsey_values() {
    for v in ["off", "disabled", "false", "0"] {
        assert!(!flag_on(v), "{v} is falsey, the flag is off");
    }
}

#[test]
fn a_plain_flag_is_on_for_any_other_value_blank_included() {
    for v in ["on", "enabled", "true", "1", "yes", "TRUE", "False", "auto"] {
        assert!(flag_on(v), "{v:?} is not falsey, the flag is on");
    }
}

#[test]
fn a_plain_flag_compares_its_value_in_the_exact_spelling() {
    assert!(flag_on("OFF"), "llama-server compares case-sensitively");
    assert!(flag_on("Disabled"));
}

#[test]
fn a_plain_flag_trims_spaces_and_tabs_around_the_value() {
    assert!(!flag_on(" off "));
    assert!(!flag_on("\t0\t"));
    assert!(flag_on(" on \t"));
}

#[test]
fn load_on_startup_is_on_for_each_of_the_four_truthy_values() {
    for v in ["on", "enabled", "true", "1"] {
        assert!(load_on_startup_on(v), "{v} is truthy, the model loads");
    }
}

#[test]
fn load_on_startup_is_off_for_any_other_value() {
    for v in ["off", "disabled", "false", "0", "yes", "TRUE"] {
        assert!(!load_on_startup_on(v), "{v:?} is not truthy, no load");
    }
}

#[test]
fn load_on_startup_trims_spaces_and_tabs_around_the_value() {
    assert!(load_on_startup_on(" on\t"));
    assert!(!load_on_startup_on(" false "));
}

#[test]
fn fit_is_on_when_the_key_is_absent() {
    assert_eq!(fit_on(None), Some(true), "llama.cpp's default is on");
}

#[test]
fn fit_is_on_for_each_truthy_value_and_off_for_each_falsey_one() {
    for v in ["on", "enabled", "true", "1"] {
        assert_eq!(fit_on(Some(v)), Some(true), "{v}");
    }
    for v in ["off", "disabled", "false", "0"] {
        assert_eq!(fit_on(Some(v)), Some(false), "{v}");
    }
}

#[test]
fn fit_refuses_any_other_value() {
    for v in ["maybe", "ON", "yes", "auto"] {
        assert_eq!(fit_on(Some(v)), None, "{v:?} is refused by llama-server");
    }
}

#[test]
fn fit_trims_spaces_and_tabs_around_the_value() {
    assert_eq!(fit_on(Some(" off\t")), Some(false));
    assert_eq!(fit_on(Some(" maybe ")), None);
}
