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
    WebSessionIdle,
}

impl Setting {
    pub fn from_name(name: &str) -> Option<Setting> {
        [
            Setting::WebListen,
            Setting::GatewayListen,
            Setting::EnginePorts,
            Setting::ModelsDir,
            Setting::WebSessionIdle,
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
            Setting::WebSessionIdle => "web.session-idle",
        }
    }

    pub fn section(self) -> &'static str {
        match self {
            Setting::WebListen | Setting::WebSessionIdle => "Bff",
            Setting::GatewayListen => "Gateway",
            Setting::EnginePorts | Setting::ModelsDir => "Node",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Setting::WebListen | Setting::GatewayListen => "Listen",
            Setting::EnginePorts => "EnginePorts",
            Setting::ModelsDir => "ModelsDir",
            Setting::WebSessionIdle => "SessionIdle",
        }
    }
}

/// `text` with the setting's key set to `value` in its section, every other
/// byte kept; an empty value removes the line, a value with a line break writes nothing.
/// A byte order mark stays, and hides no section on the first line.
pub fn apply(text: &str, setting: Setting, value: &str) -> String {
    let (section, key) = (setting.section(), setting.key());
    if value.contains(['\n', '\r']) {
        return text.to_string();
    }
    if let Some(rest) = text.strip_prefix('\u{feff}') {
        return format!("\u{feff}{}", apply(rest, setting, value));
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

/// The one setting that writes the gateway's address and its four figures in
/// one save (GQ2b, GW5c, ARCHITECTURE.md "Waiting for a place"): `gateway.ini`'s
/// `[Gateway]` section, the eight lines [`gateway_cfg::setting_revision`]
/// covers. Its name is not in [`Setting`]'s closed list until the `gateway`
/// row joins `NodeSettings` (GQ2c and GQ3); until then the manager routes the
/// name to its own write and the read is [`gateway_cfg::figures`].
pub const GATEWAY: &str = "gateway";

/// One figure of the gateway's limits as the read answers it (GQ2b): the
/// file's line, absent when the section holds none, and the figure in use
/// (the design's default when there is no line, and when a line the bounds
/// refuse).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figure {
    pub value: Option<String>,
    pub effective: u32,
}

/// The boolean member `Keepalive` (GQ7a) as the read answers it: the file's
/// line as a boolean, absent when the section holds no line or the line is
/// no boolean, and the switch in use (the design's `true` when there is no
/// line, and when a line no boolean the read refuses).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagFigure {
    pub value: Option<bool>,
    pub effective: bool,
}

/// The gateway's figures as the read answers them (GQ2b): the four figures,
/// the section revision the one save judges ([`gateway_cfg::setting_revision`])
/// and the first refused line's reason. [`gateway_cfg::figures`] builds it
/// from the file's text; the `gateway` row of `NodeSettings` (GQ2c) will carry
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayFigures {
    pub in_flight: Figure,
    pub queue_length: Figure,
    pub queue_wait: Figure,
    pub body_size: Figure,
    /// The stickiness idle time, `AffinityTtl` (GW5c): the fifth figure, the
    /// gateway's own default when the line is absent or refused.
    pub affinity_ttl: Figure,
    /// The keepalive switch and its three figures, `Keepalive`,
    /// `KeepaliveIdle`, `KeepaliveInterval` and `KeepaliveCount` (GQ7a): the
    /// gateway's own defaults when the lines are absent or refused.
    pub keepalive: FlagFigure,
    pub keepalive_idle: Figure,
    pub keepalive_interval: Figure,
    pub keepalive_count: Figure,
    /// The switching figures, in the order of [`gateway_cfg::SWITCH_KEYS`].
    pub switch: [Figure; 9],
    pub revision: String,
    pub reason: Option<crate::client::Reason>,
}

#[cfg(test)]
#[path = "node_settings_tests.rs"]
mod tests;
