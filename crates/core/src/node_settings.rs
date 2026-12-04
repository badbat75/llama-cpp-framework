//! The closed list of the framework's own settings the manager writes (NS1,
//! ARCHITECTURE.md "Settings for PAI's own components"): which file, section
//! and key each one is, and the pure edit of a file's text.

use crate::ini;

/// One of the framework's own settings the manager writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    WebListen,
    GatewayListen,
    EnginePorts,
    ModelsDir,
}

impl Setting {
    pub fn from_name(name: &str) -> Option<Setting> {
        [
            Setting::WebListen,
            Setting::GatewayListen,
            Setting::EnginePorts,
            Setting::ModelsDir,
        ]
        .into_iter()
        .find(|s| s.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Setting::WebListen => "web.listen",
            Setting::GatewayListen => "gateway.listen",
            Setting::EnginePorts => "node.engine-ports",
            Setting::ModelsDir => "node.models-dir",
        }
    }

    pub fn section(self) -> &'static str {
        match self {
            Setting::WebListen => "Bff",
            Setting::GatewayListen => "Gateway",
            Setting::EnginePorts | Setting::ModelsDir => "Node",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Setting::WebListen | Setting::GatewayListen => "Listen",
            Setting::EnginePorts => "EnginePorts",
            Setting::ModelsDir => "ModelsDir",
        }
    }
}

/// `text` with the setting's key set to `value` in its section, every other
/// byte kept; an empty value removes the line, a value with a line break writes nothing.
pub fn apply(text: &str, setting: Setting, value: &str) -> String {
    let (section, key) = (setting.section(), setting.key());
    if value.contains(['\n', '\r']) {
        return text.to_string();
    }
    if value.is_empty() {
        return ini::text::remove_key(text, section, key);
    }
    if ini::text::section_text(text, section).is_some() {
        return ini::text::set_key(text, section, key, value);
    }
    let eol = if text.is_empty() {
        "\n"
    } else {
        ini::detect_eol(text)
    };
    let mut out = text.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(eol);
    }
    out.push_str(&format!("[{section}]{eol}{key} = {value}{eol}"));
    out
}

#[cfg(test)]
#[path = "node_settings_tests.rs"]
mod tests;
