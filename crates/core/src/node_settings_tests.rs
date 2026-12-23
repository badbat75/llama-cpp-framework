use super::{apply, Setting};

const ALL: [(&str, Setting, &str, &str); 4] = [
    ("web.listen", Setting::WebListen, "Bff", "Listen"),
    (
        "gateway.listen",
        Setting::GatewayListen,
        "Gateway",
        "Listen",
    ),
    (
        "node.engine-ports",
        Setting::EnginePorts,
        "Node",
        "EnginePorts",
    ),
    ("node.models-dir", Setting::ModelsDir, "Node", "ModelsDir"),
];

#[test]
fn each_setting_is_bound_to_one_name_file_section_and_key() {
    for (name, setting, section, key) in ALL {
        assert_eq!(Setting::from_name(name), Some(setting), "{name}");
        assert_eq!(setting.name(), name);
        assert_eq!(setting.section(), section, "{name}");
        assert_eq!(setting.key(), key, "{name}");
    }
}

#[test]
fn a_name_outside_the_closed_list_is_none() {
    for name in [
        "",
        "web.hosts",
        "hf.client-id",
        "WEB.LISTEN",
        "node.models-dir ",
    ] {
        assert_eq!(Setting::from_name(name), None, "{name:?}");
    }
}

#[test]
fn a_missing_section_is_appended_with_the_key() {
    let text = "[Hf]\nClientId = abc\n";
    assert_eq!(
        apply(text, Setting::ModelsDir, "/srv/models"),
        "[Hf]\nClientId = abc\n\n[Node]\nModelsDir = /srv/models\n"
    );
}

#[test]
fn an_empty_text_gets_the_section_and_the_key() {
    assert_eq!(
        apply("", Setting::EnginePorts, "23700-23720"),
        "[Node]\nEnginePorts = 23700-23720\n"
    );
}

#[test]
fn a_missing_key_is_appended_to_its_section_only() {
    let text = "[Node]\nEnginePorts = 23700-23720\n\n[Other]\nx = 1\n";
    assert_eq!(
        apply(text, Setting::ModelsDir, "/srv/models"),
        "[Node]\nEnginePorts = 23700-23720\nModelsDir = /srv/models\n\n[Other]\nx = 1\n"
    );
}

#[test]
fn a_comment_and_every_other_byte_are_kept_when_the_key_is_rewritten() {
    let text = "; the web service\n[Bff]\n# keep me\nHosts = a.lan\nListen = 127.0.0.1:8590\n\n[Hf]\nClientId = abc\n";
    assert_eq!(
        apply(text, Setting::WebListen, "0.0.0.0:8590"),
        "; the web service\n[Bff]\n# keep me\nHosts = a.lan\nListen = 0.0.0.0:8590\n\n[Hf]\nClientId = abc\n"
    );
}

#[test]
fn a_repeated_key_comes_back_as_one_effective_line() {
    let text = "[Bff]\nListen = 127.0.0.1:1\nHosts = a\nListen = 127.0.0.1:2\n";
    let out = apply(text, Setting::WebListen, "127.0.0.1:9000");
    assert_eq!(out.matches("Listen").count(), 1, "{out:?}");
    assert_eq!(out, "[Bff]\nListen = 127.0.0.1:9000\nHosts = a\n");
}

#[test]
fn an_empty_value_removes_the_line_and_keeps_the_rest() {
    let text = "[Gateway]\n; note\nListen = 127.0.0.1:23600\nSource = manager\n";
    assert_eq!(
        apply(text, Setting::GatewayListen, ""),
        "[Gateway]\n; note\nSource = manager\n"
    );
}

#[test]
fn an_empty_value_with_nothing_to_remove_leaves_the_text_equal() {
    for text in [
        "",
        "[Hf]\nClientId = abc\n",
        "[Node]\nEnginePorts = 1024-2000\n",
    ] {
        assert_eq!(apply(text, Setting::ModelsDir, ""), text);
    }
}

#[test]
fn the_same_key_in_another_section_is_not_touched() {
    let text = "[Other]\nListen = 1.2.3.4:5\n[Bff]\nListen = 127.0.0.1:8590\n";
    assert_eq!(
        apply(text, Setting::WebListen, "127.0.0.1:9000"),
        "[Other]\nListen = 1.2.3.4:5\n[Bff]\nListen = 127.0.0.1:9000\n"
    );
}

#[test]
fn crlf_text_keeps_its_line_endings() {
    let text = "[Node]\r\nModelsDir = /a\r\n";
    assert_eq!(
        apply(text, Setting::ModelsDir, "/b"),
        "[Node]\r\nModelsDir = /b\r\n"
    );
}

#[test]
fn a_value_with_a_line_break_writes_nothing() {
    let text = "[Node]\nModelsDir = /a\n";
    for value in ["/b\n[Node]\nEnginePorts = 1024-65535", "/b\rx", "/b\r\nx"] {
        for setting in [Setting::ModelsDir, Setting::WebListen] {
            assert_eq!(apply(text, setting, value), text, "{value:?}");
        }
    }
    assert_eq!(apply("", Setting::ModelsDir, "/b\nx"), "");
}

#[test]
fn a_crlf_file_without_the_section_gets_it_appended_in_crlf() {
    let text = "[Hf]\r\nClientId = abc\r\n";
    assert_eq!(
        apply(text, Setting::ModelsDir, "/srv/models"),
        "[Hf]\r\nClientId = abc\r\n\r\n[Node]\r\nModelsDir = /srv/models\r\n"
    );
}

#[test]
fn st2_session_idle_is_the_bff_key_written_alone() {
    let setting = Setting::from_name("web.session-idle").expect("ST2: in the closed list");
    assert_eq!(
        (setting.name(), setting.section(), setting.key()),
        ("web.session-idle", "Bff", "SessionIdle")
    );
    let text = "; web\n[Bff]\nListen = 127.0.0.1:8590\nSessionIdle = 45\n\n[Hf]\nClientId = abc\n";
    assert_eq!(
        apply(text, setting, "60"),
        text.replace("SessionIdle = 45", "SessionIdle = 60")
    );
    assert_eq!(
        apply(text, setting, ""),
        text.replace("SessionIdle = 45\n", "")
    );
}

/// A byte order mark in front of a first-line section: the line is changed or
/// removed in place, the mark kept, no second section.
#[test]
fn st2_a_bom_file_has_its_first_section_edited_in_place() {
    let setting = Setting::from_name("web.session-idle").expect("ST2: in the closed list");
    let text = "\u{feff}[Bff]\nSessionIdle = 45\nBind = localhost\n";
    assert_eq!(
        apply(text, setting, "60"),
        "\u{feff}[Bff]\nSessionIdle = 60\nBind = localhost\n"
    );
    assert_eq!(
        apply(text, setting, ""),
        "\u{feff}[Bff]\nBind = localhost\n"
    );
}
