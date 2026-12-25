//! The gateway's bootstrap file, `gateway.ini` (ARCHITECTURE.md, "The gateway
//! (R11", "Bootstrap"): its `[Gateway]` section only, with `Listen`, `Source`
//! and the bind choice's `Bind` and `Port` (BL1, ARCHITECTURE.md "Bind
//! addresses as a choice, and a dynamic port"). Everything else (keys,
//! backends, instances) is the source's: the manager's records, not this file.
//! Pure: the caller reads the file and passes its text.

use crate::ini;
use sha2::{Digest as _, Sha256};
use std::net::SocketAddr;

#[cfg(test)]
#[path = "gateway_cfg_tests.rs"]
mod tests;

/// The address the gateway listens at when its file says nothing.
pub const DEFAULT_LISTEN: SocketAddr = SocketAddr::V4(std::net::SocketAddrV4::new(
    std::net::Ipv4Addr::LOCALHOST,
    23600,
));

/// The gateway's service name: the one an address it holds is refused under.
pub const SERVICE_NAME: &str = "private-ai-gateway";

/// The service SID of `NT SERVICE\private-ai-gateway`, its account on Windows
/// (`sc showsid private-ai-gateway`).
pub const SERVICE_SID: &str = "S-1-5-80-2204959170-1039471563-1536988270-1261409399-75162194";

/// The gateway's admin socket, the unit's `RuntimeDirectory` (the bff reads it).
/// On Windows it is the gateway's named pipe.
#[cfg(not(windows))]
pub const ADMIN_SOCKET: &str = "/run/private-ai-gateway/admin.sock";
#[cfg(windows)]
pub const ADMIN_SOCKET: &str = r"\\.\pipe\private-ai-gateway";

/// The name prefix of a Strata backend's row, `strata-<id>`: the manager names
/// the row with it and the gateway's probe reads a Strata answer by it.
pub const STRATA_ROW_PREFIX: &str = "strata-";

/// The prefix of a llama.cpp instance's row name.
const LLAMA_ROW_PREFIX: &str = "llama.cpp-";

/// The name a row answers under, `<engine>-<id>`.
pub fn row_name(engine: crate::engine::Engine, id: &str) -> String {
    let prefix = match engine {
        crate::engine::Engine::LlamaCpp => LLAMA_ROW_PREFIX,
        crate::engine::Engine::Strata => STRATA_ROW_PREFIX,
    };
    format!("{prefix}{id}")
}

/// The engine and id a row name names; `None` for another name or an empty id.
pub fn row_of(name: &str) -> Option<(crate::engine::Engine, &str)> {
    [
        (LLAMA_ROW_PREFIX, crate::engine::Engine::LlamaCpp),
        (STRATA_ROW_PREFIX, crate::engine::Engine::Strata),
    ]
    .into_iter()
    .find_map(|(prefix, engine)| {
        name.strip_prefix(prefix)
            .filter(|id| !id.is_empty())
            .map(|id| (engine, id))
    })
}

/// The use (`text`, `embedding`, `rerank`) the render `models` gives llama.cpp's model
/// `section`: what its section over `[*]` declares, in llama.cpp's spellings.
pub fn model_use(models: &str, section: &str) -> &'static str {
    let mut keys = ini::section_keys(models, "*");
    keys.extend(ini::section_keys(models, section));
    let last = |spellings: &[&str]| {
        keys.iter()
            .rev()
            .find(|(key, _)| spellings.contains(&key.as_str()))
            .map(|(_, value)| value.as_str())
    };
    let on = |spellings| last(spellings).and_then(crate::flags::valued_on) == Some(true);
    let embeddings = on(&["embeddings", "embedding", "LLAMA_ARG_EMBEDDINGS"]);
    if on(&["rerank", "reranking", "LLAMA_ARG_RERANKING"])
        || (embeddings && last(&["pooling", "LLAMA_ARG_POOLING"]) == Some("rank"))
    {
        "rerank"
    } else if embeddings {
        "embedding"
    } else {
        "text"
    }
}

/// The paths a model of this use answers on this engine; `None` for a use not known.
pub fn endpoints(engine: crate::engine::Engine, usage: &str) -> Option<&'static [&'static str]> {
    use crate::engine::Engine::{LlamaCpp, Strata};
    match (engine, usage) {
        (LlamaCpp, "text") => Some(&["/v1/chat/completions", "/v1/completions", "/v1/responses"]),
        (LlamaCpp, "embedding") => Some(&["/v1/embeddings"]),
        (LlamaCpp, "rerank") => Some(&["/v1/rerank"]),
        (Strata, "text") => Some(&["/v1/chat/completions", "/v1/responses"]),
        _ => None,
    }
}

/// The one section the file may hold.
const GATEWAY: &str = "Gateway";

/// The figures' defaults (GQ2a): the design's figures, the ones
/// `Limits::DESIGN` holds (GQ1a). A file without a key takes its default, and
/// so does the read of a line the bounds refuse ([`figures`]).
const DEFAULT_IN_FLIGHT: u32 = 32;
const DEFAULT_QUEUE_LENGTH: u32 = 256;
const DEFAULT_QUEUE_WAIT: u32 = 30;
const DEFAULT_BODY_SIZE: u32 = 32;

/// The stickiness idle time's default (GW5c): one hour, the TTL the
/// `AffinityTtl` key takes when the file has none.
pub const DEFAULT_AFFINITY_TTL: u32 = 3600;

/// The keepalive defaults (GQ7a): the switch on, 30 s before the first probe,
/// 10 s between probes, 3 probes. The design's figures, the ones
/// `Limits::DESIGN` holds. `pub` (GQ7b): the lenient decode of an older
/// manager's row in `client.rs` reads them from here.
pub const DEFAULT_KEEPALIVE: bool = true;
pub const DEFAULT_KEEPALIVE_IDLE: u32 = 30;
pub const DEFAULT_KEEPALIVE_INTERVAL: u32 = 10;
pub const DEFAULT_KEEPALIVE_COUNT: u32 = 3;

/// One switching figure (ARCHITECTURE.md, "The switching figures as
/// settings"): its line in the file, its member in the `gateway` setting, the
/// default and the bounds, in the key's unit.
#[derive(Debug, Clone, Copy)]
pub struct SwitchKey {
    pub key: &'static str,
    pub member: &'static str,
    pub default: u32,
    pub lowest: u32,
    pub highest: u32,
}

impl SwitchKey {
    /// The judge of the figure: a whole number within the bounds, else the
    /// one refusal key of the switching figures.
    pub fn judge(&self, value: i64) -> Result<u32, &'static str> {
        figure(
            value,
            self.lowest.into(),
            self.highest.into(),
            "gateway-switch-invalid",
        )
    }

    /// The values of the refusal of `given`: the member, the bounds and what
    /// was given.
    pub fn refusal_values(&self, given: &str) -> Vec<String> {
        vec![
            self.member.to_string(),
            self.lowest.to_string(),
            self.highest.to_string(),
            given.to_string(),
        ]
    }
}

const fn switch_key(
    key: &'static str,
    member: &'static str,
    default: u32,
    lowest: u32,
    highest: u32,
) -> SwitchKey {
    SwitchKey {
        key,
        member,
        default,
        lowest,
        highest,
    }
}

/// The nine switching figures, the one table everything about them goes
/// through.
pub const SWITCH_KEYS: [SwitchKey; 9] = [
    switch_key("SwitchStay", "switchStay", 120, 0, 86400),
    switch_key("SwitchIdle", "switchIdle", 0, 0, 3600),
    switch_key("SwitchCooling", "switchCooling", 600, 30, 86400),
    switch_key("SwitchClose", "switchClose", 5, 5, 60),
    switch_key("SwitchStop", "switchStop", 340, 340, 510),
    switch_key("SwitchStart", "switchStart", 670, 60, 670),
    switch_key("SwitchWait", "switchWait", 900, 10, 3600),
    switch_key("SwitchHeld", "switchHeld", 16, 1, 256),
    switch_key("SwitchRetryAfter", "switchRetryAfter", 30, 1, 3600),
];

/// The switching figure whose member is `member`. In a const context a name the
/// table does not have stops the build.
pub const fn switch_key_of(member: &str) -> SwitchKey {
    let wanted = member.as_bytes();
    let mut at = 0;
    while at < SWITCH_KEYS.len() {
        let name = SWITCH_KEYS[at].member.as_bytes();
        let mut same = 0;
        while same < name.len() && same < wanted.len() && name[same] == wanted[same] {
            same += 1;
        }
        if same == name.len() && same == wanted.len() {
            return SWITCH_KEYS[at];
        }
        at += 1;
    }
    panic!("no switching figure has this member")
}

/// Whether going from the file's text `old` to `new` needs the gateway's
/// restart: whether any line but the switching figures' differs.
pub fn needs_restart(old: &str, new: &str) -> bool {
    let lines = |text: &str| {
        let mut keys = ini::section_keys(text, GATEWAY);
        keys.retain(|(name, _)| SWITCH_KEYS.iter().all(|switch| switch.key != name));
        keys
    };
    lines(old) != lines(new)
}

/// Where the gateway takes its backends from. `Manager` alone until step 14
/// adds `director`, which is refused until then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Manager,
}

/// The gateway's bootstrap settings as its file gives them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub listen: SocketAddr,
    pub source: Source,
    /// The bind choice of the file's `Bind` key (BL1); `None` when it has none.
    /// With a choice `listen` is the one address the single-socket reading takes
    /// (BL2b D1: the address the manager's port and address judgments read),
    /// not the choice's whole list, which [`listen_set_over`] answers.
    pub bind: Option<crate::bind::Bind>,
    /// The places of the gateway's cap (`InFlight`, 1 to 1024, GQ2a).
    pub in_flight: u32,
    /// The queue's length (`QueueLength`, 0 to 4096, GQ2a); 0 is no queue.
    pub queue_length: u32,
    /// The longest wait for a place, in seconds (`QueueWait`, 1 to 3600, GQ2a).
    pub queue_wait: u32,
    /// The body's limit, in MiB (`BodySize`, 1 to 1024, GQ2a).
    pub body_size: u32,
    /// The idle time of a conversation's sticky entry, in seconds
    /// (`AffinityTtl`, 60 to 86400, GW5c).
    pub affinity_ttl: u32,
    /// The keepalive switch (`Keepalive`, `true` or `false`, GQ7a).
    pub keepalive: bool,
    /// The keepalive idle time, in seconds (`KeepaliveIdle`, 10 to 7200,
    /// GQ7a).
    pub keepalive_idle: u32,
    /// The time between the keepalive probes, in seconds
    /// (`KeepaliveInterval`, 1 to 300, GQ7a).
    pub keepalive_interval: u32,
    /// The probes before a silent peer is dropped (`KeepaliveCount`, 1 to
    /// 127, GQ7a).
    pub keepalive_count: u32,
}

/// The judge of `Keepalive` (GQ7a): the word `true` or `false` exactly, as
/// the framework's other INI booleans ([`ini::parse_bool`]), else its refusal
/// key.
pub fn judge_keepalive(value: &str) -> Result<bool, &'static str> {
    ini::parse_bool(value).ok_or("gateway-keepalive-invalid")
}

/// The judge of `KeepaliveIdle` (GQ7a): whole seconds, 10 to 7200, else its
/// refusal key.
pub fn judge_keepalive_idle(value: i64) -> Result<u32, &'static str> {
    figure(value, 10, 7200, "gateway-keepalive-idle-invalid")
}

/// The judge of `KeepaliveInterval` (GQ7a): whole seconds, 1 to 300, else its
/// refusal key.
pub fn judge_keepalive_interval(value: i64) -> Result<u32, &'static str> {
    figure(value, 1, 300, "gateway-keepalive-interval-invalid")
}

/// The judge of `KeepaliveCount` (GQ7a): probes, 1 to 127, else its refusal
/// key.
pub fn judge_keepalive_count(value: i64) -> Result<u32, &'static str> {
    figure(value, 1, 127, "gateway-keepalive-count-invalid")
}

/// The judge of `AffinityTtl` (GW5c): whole seconds, 60 to 86400, else its
/// refusal key.
pub fn judge_affinity_ttl(value: i64) -> Result<u32, &'static str> {
    figure(value, 60, 86400, "gateway-affinity-ttl-invalid")
}

/// The judge of `InFlight` (GQ2a), called by the gateway's start and the
/// manager's save: 1 to 1024 places, else its refusal key.
pub fn judge_in_flight(value: i64) -> Result<u32, &'static str> {
    figure(value, 1, 1024, "gateway-in-flight-invalid")
}

/// The judge of `QueueLength` (GQ2a): 0 to 4096 (0 is no queue), else its
/// refusal key.
pub fn judge_queue_length(value: i64) -> Result<u32, &'static str> {
    figure(value, 0, 4096, "gateway-queue-length-invalid")
}

/// The judge of `QueueWait` (GQ2a): whole seconds, 1 to 3600, else its
/// refusal key.
pub fn judge_queue_wait(value: i64) -> Result<u32, &'static str> {
    figure(value, 1, 3600, "gateway-queue-wait-invalid")
}

/// The judge of `BodySize` (GQ2a): whole MiB, 1 to 1024, else its refusal
/// key.
pub fn judge_body_size(value: i64) -> Result<u32, &'static str> {
    figure(value, 1, 1024, "gateway-body-size-invalid")
}

/// A figure within its bounds, or its refusal key (GQ2a).
fn figure(value: i64, low: i64, high: i64, key: &'static str) -> Result<u32, &'static str> {
    if (low..=high).contains(&value) {
        Ok(value as u32)
    } else {
        Err(key)
    }
}

/// A figure key of the file (GQ2a): a whole number, judged; a non-integer or
/// a value out of the bounds is a refusal at the key's name.
fn figure_key(
    value: &str,
    key: &str,
    judge: fn(i64) -> Result<u32, &'static str>,
) -> Result<u32, ConfigError> {
    let number: i64 = value.parse().map_err(|_| refused(GATEWAY, key))?;
    judge(number).map_err(|_| refused(GATEWAY, key))
}

/// The twelve key lines the one setting `gateway` covers (GQ2b, GW5c, GQ7a,
/// ARCHITECTURE.md "Waiting for a place"): the address, the four figures, the
/// stickiness TTL and the keepalive's four members, in this order. The section
/// revision runs over them and nothing else.
const SETTING_KEYS: [&str; 12] = [
    "Bind",
    "Port",
    "Listen",
    "InFlight",
    "QueueLength",
    "QueueWait",
    "BodySize",
    "AffinityTtl",
    "Keepalive",
    "KeepaliveIdle",
    "KeepaliveInterval",
    "KeepaliveCount",
];

/// The revision of the one setting `gateway` (GQ2b): the SHA-256, lowercase
/// hex, of the lines of [`SETTING_KEYS`] and [`SWITCH_KEYS`] as the section
/// holds them, in this order, as `key=value` lines; a line the section does
/// not hold is left out, and a line outside them (a comment, another key) moves no
/// revision. The `gateway` save judges its `expected` against this and the
/// figures' read ([`figures`]) answers it.
pub fn setting_revision(text: &str) -> String {
    let mut lines = String::new();
    let switch = SWITCH_KEYS.iter().map(|switch| switch.key);
    for key in SETTING_KEYS.into_iter().chain(switch) {
        if let Some(value) = section_key(text, key) {
            lines.push_str(key);
            lines.push('=');
            lines.push_str(&value);
            lines.push('\n');
        }
    }
    Sha256::digest(lines.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The gateway's figures as the read answers them (GQ2b): each figure's line
/// in the file and the figure in use (the design's default when the line is
/// absent, and when a line the bounds refuse, which the gateway would not
/// start on), the first refused line's reason keyed as its field, and the
/// section revision the `gateway` save judges ([`setting_revision`]).
pub fn figures(text: &str) -> crate::node_settings::GatewayFigures {
    let read = |key: &str, default: u32, judge: fn(i64) -> Result<u32, &'static str>| {
        let (figure, reason) = match section_key(text, key) {
            None => (
                crate::node_settings::Figure {
                    value: None,
                    effective: default,
                },
                None,
            ),
            Some(value) => {
                // A line that is no whole number refuses as its figure's key,
                // as the parse refuses it at the key's name: the least integer
                // is past every figure's bounds, so the judge answers the key.
                let number = value.parse::<i64>().unwrap_or(i64::MIN);
                match judge(number) {
                    Ok(effective) => (
                        crate::node_settings::Figure {
                            value: Some(value),
                            effective,
                        },
                        None,
                    ),
                    Err(refused) => (
                        crate::node_settings::Figure {
                            value: Some(value.clone()),
                            effective: default,
                        },
                        Some(crate::client::Reason {
                            key: refused.to_string(),
                            args: vec![value],
                        }),
                    ),
                }
            }
        };
        (figure, reason)
    };
    let read_flag = |key: &str, default: bool, judge: fn(&str) -> Result<bool, &'static str>| {
        let (flag, reason) = match section_key(text, key) {
            None => (
                crate::node_settings::FlagFigure {
                    value: None,
                    effective: default,
                },
                None,
            ),
            Some(value) => match judge(&value) {
                // The row's member is {value: bool | null, effective: bool}
                // (ARCHITECTURE.md, the `client.rs` bullet): the line's
                // boolean, the judge accepting `true` and `false` exactly, so
                // the judged value IS the line's. A refused line holds no
                // boolean: `value` null, the reason naming the key.
                Ok(effective) => (
                    crate::node_settings::FlagFigure {
                        value: Some(effective),
                        effective,
                    },
                    None,
                ),
                Err(refused) => (
                    crate::node_settings::FlagFigure {
                        value: None,
                        effective: default,
                    },
                    Some(crate::client::Reason {
                        key: refused.to_string(),
                        args: vec![value],
                    }),
                ),
            },
        };
        (flag, reason)
    };
    let (in_flight, mut reason) = read("InFlight", DEFAULT_IN_FLIGHT, judge_in_flight);
    let (queue_length, next) = read("QueueLength", DEFAULT_QUEUE_LENGTH, judge_queue_length);
    reason = reason.or(next);
    let (queue_wait, next) = read("QueueWait", DEFAULT_QUEUE_WAIT, judge_queue_wait);
    reason = reason.or(next);
    let (body_size, next) = read("BodySize", DEFAULT_BODY_SIZE, judge_body_size);
    reason = reason.or(next);
    let (affinity_ttl, next) = read("AffinityTtl", DEFAULT_AFFINITY_TTL, judge_affinity_ttl);
    reason = reason.or(next);
    let (keepalive, next) = read_flag("Keepalive", DEFAULT_KEEPALIVE, judge_keepalive);
    reason = reason.or(next);
    let (keepalive_idle, next) = read(
        "KeepaliveIdle",
        DEFAULT_KEEPALIVE_IDLE,
        judge_keepalive_idle,
    );
    reason = reason.or(next);
    let (keepalive_interval, next) = read(
        "KeepaliveInterval",
        DEFAULT_KEEPALIVE_INTERVAL,
        judge_keepalive_interval,
    );
    reason = reason.or(next);
    let (keepalive_count, next) = read(
        "KeepaliveCount",
        DEFAULT_KEEPALIVE_COUNT,
        judge_keepalive_count,
    );
    reason = reason.or(next);
    let switch = SWITCH_KEYS.map(|switch| {
        let value = section_key(text, switch.key);
        let mut effective = switch.default;
        if let Some(given) = &value {
            match switch.judge(given.parse().unwrap_or(i64::MIN)) {
                Ok(held) => effective = held,
                Err(refused) => {
                    reason.get_or_insert_with(|| crate::client::Reason {
                        key: refused.to_string(),
                        args: switch.refusal_values(given),
                    });
                }
            }
        }
        crate::node_settings::Figure { value, effective }
    });
    crate::node_settings::GatewayFigures {
        in_flight,
        queue_length,
        queue_wait,
        body_size,
        affinity_ttl,
        keepalive,
        keepalive_idle,
        keepalive_interval,
        keepalive_count,
        switch,
        revision: setting_revision(text),
        reason,
    }
}

/// The key `key` of the `[Gateway]` section as the file writes it, trimmed,
/// `None` when the section or the key is absent or the value is blank.
fn section_key(text: &str, key: &str) -> Option<String> {
    ini::section_keys(text, GATEWAY)
        .into_iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// A section or key that fails a rule. It names the section and the key,
/// never a value a secret could sit in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub section: String,
    pub key: String,
}

/// A refusal naming `[section]` and `key`.
fn refused(section: &str, key: &str) -> ConfigError {
    ConfigError {
        section: section.to_string(),
        key: key.to_string(),
    }
}

/// Parses the text of `gateway.ini`. A bad section or key is an error, never
/// skipped: a leftover must not look applied. A file with a `Bind` reads as
/// the one address the choice resolves to on the file's `Port` (BL2b D1: the
/// single-address reading the manager's port and address judgments take; the
/// gateway itself opens the choice's whole list through [`listen_set_over`]).
pub fn parse(text: &str) -> Result<Config, ConfigError> {
    parse_given(text, None)
}

/// [`parse`] with the bind form resolved over `interfaces` (the machine's
/// list, as the judgement reads it) (BL2b D1).
pub fn parse_over(
    text: &str,
    interfaces: &[crate::bind::Interface],
) -> Result<Config, ConfigError> {
    parse_given(text, Some(interfaces))
}

/// What the file's keys give, before the bind form is resolved to addresses.
struct Scanned {
    source: Source,
    listen: SocketAddr,
    bind: Option<crate::bind::Bind>,
    port: Option<u16>,
    in_flight: u32,
    queue_length: u32,
    queue_wait: u32,
    body_size: u32,
    affinity_ttl: u32,
    keepalive: bool,
    keepalive_idle: u32,
    keepalive_interval: u32,
    keepalive_count: u32,
}

/// The `[Gateway]` keys of an INI text, judged: a bad section or key is an
/// error, never skipped. A file with more than one section is refused at the
/// second one's name.
fn scan(text: &str) -> Result<Scanned, ConfigError> {
    let sections = ini::strict_sections(text).map_err(|e| refused(&e.section, &e.key))?;
    let mut out = Scanned {
        source: Source::Manager,
        listen: DEFAULT_LISTEN,
        bind: None,
        port: None,
        // The figures of the limits (GQ2a, GW5c, GQ7a), each judged; a
        // value out of its bounds is refused at the key's name.
        in_flight: DEFAULT_IN_FLIGHT,
        queue_length: DEFAULT_QUEUE_LENGTH,
        queue_wait: DEFAULT_QUEUE_WAIT,
        body_size: DEFAULT_BODY_SIZE,
        affinity_ttl: DEFAULT_AFFINITY_TTL,
        keepalive: DEFAULT_KEEPALIVE,
        keepalive_idle: DEFAULT_KEEPALIVE_IDLE,
        keepalive_interval: DEFAULT_KEEPALIVE_INTERVAL,
        keepalive_count: DEFAULT_KEEPALIVE_COUNT,
    };
    for (index, (name, keys)) in sections.iter().enumerate() {
        if name != GATEWAY || index > 0 {
            return Err(refused(name, ""));
        }
        for (key, value) in keys {
            match key.as_str() {
                "Listen" => {
                    out.listen = value.parse().map_err(|_| refused(GATEWAY, "Listen"))?;
                }
                "Source" => {
                    out.source = match value.as_str() {
                        "manager" => Source::Manager,
                        _ => return Err(refused(GATEWAY, "Source")),
                    };
                }
                // The bind choice (BL1): the grammar is judged here, the
                // addresses it resolves to are opened by the service itself.
                "Bind" => {
                    out.bind =
                        Some(crate::bind::parse(value).map_err(|_| refused(GATEWAY, "Bind"))?);
                }
                "Port" => {
                    out.port = Some(value.parse().map_err(|_| refused(GATEWAY, "Port"))?);
                }
                // The figures of the limits (GQ2a, GW5c), each judged; a
                // value out of its bounds is refused at the key's name.
                "InFlight" => {
                    out.in_flight = figure_key(value, "InFlight", judge_in_flight)?;
                }
                "QueueLength" => {
                    out.queue_length = figure_key(value, "QueueLength", judge_queue_length)?;
                }
                "QueueWait" => {
                    out.queue_wait = figure_key(value, "QueueWait", judge_queue_wait)?;
                }
                "BodySize" => {
                    out.body_size = figure_key(value, "BodySize", judge_body_size)?;
                }
                "AffinityTtl" => {
                    out.affinity_ttl = figure_key(value, "AffinityTtl", judge_affinity_ttl)?;
                }
                // The keepalive switch and its three figures (GQ7a), each
                // judged; a value out of its bounds is refused at the key's
                // name.
                "Keepalive" => {
                    out.keepalive =
                        judge_keepalive(value).map_err(|_| refused(GATEWAY, "Keepalive"))?;
                }
                "KeepaliveIdle" => {
                    out.keepalive_idle = figure_key(value, "KeepaliveIdle", judge_keepalive_idle)?;
                }
                "KeepaliveInterval" => {
                    out.keepalive_interval =
                        figure_key(value, "KeepaliveInterval", judge_keepalive_interval)?;
                }
                "KeepaliveCount" => {
                    out.keepalive_count =
                        figure_key(value, "KeepaliveCount", judge_keepalive_count)?;
                }
                // The switching figures are the manager's to obey: judged
                // here as every other figure, and not kept.
                other => {
                    let switch = SWITCH_KEYS.iter().find(|switch| switch.key == other);
                    let switch = switch.ok_or_else(|| refused(GATEWAY, other))?;
                    let number = value.parse().map_err(|_| refused(GATEWAY, other))?;
                    switch.judge(number).map_err(|_| refused(GATEWAY, other))?;
                }
            }
        }
    }
    Ok(out)
}

/// The body of [`parse`] and [`parse_over`]: no list given, the bind form's
/// interface members resolve over the machine's own interfaces.
fn parse_given(
    text: &str,
    given: Option<&[crate::bind::Interface]>,
) -> Result<Config, ConfigError> {
    let scanned = scan(text)?;
    // A `Bind` reads as the choice's one address on its `Port`, the port
    // `Listen` gave, or the default (BL2b D1).
    let listen = match scanned.bind {
        Some(ref bind) => {
            let interfaces: std::borrow::Cow<'_, [crate::bind::Interface]> = match given {
                Some(list) => std::borrow::Cow::Borrowed(list),
                None if crate::bind::names_interface(bind) => {
                    std::borrow::Cow::Owned(crate::bind::machine_interfaces())
                }
                None => std::borrow::Cow::Borrowed(&[]),
            };
            SocketAddr::new(
                crate::bind::single_socket_ip(bind, &interfaces),
                scanned.port.unwrap_or_else(|| scanned.listen.port()),
            )
        }
        None => match scanned.port {
            // Without a `Bind`, a `Port` keeps the IP `Listen` gave.
            Some(port) => SocketAddr::new(scanned.listen.ip(), port),
            None => scanned.listen,
        },
    };
    Ok(Config {
        listen,
        source: scanned.source,
        bind: scanned.bind,
        in_flight: scanned.in_flight,
        queue_length: scanned.queue_length,
        queue_wait: scanned.queue_wait,
        body_size: scanned.body_size,
        affinity_ttl: scanned.affinity_ttl,
        keepalive: scanned.keepalive,
        keepalive_idle: scanned.keepalive_idle,
        keepalive_interval: scanned.keepalive_interval,
        keepalive_count: scanned.keepalive_count,
    })
}

/// The full resolved list the gateway opens, one socket per address (BL4): a
/// `Bind` choice on its `Port`, over `interfaces`; a file with no `Bind` lists
/// its `Listen` address (on `Port` when it sets one), as before. Fails closed:
/// a choice that resolves to no address lists nothing, never the wildcard. A
/// `Bind` with `Port` 0 is refused, as in the bff.
pub fn listen_set_over(
    text: &str,
    interfaces: &[crate::bind::Interface],
) -> Result<Vec<SocketAddr>, ConfigError> {
    let scanned = scan(text)?;
    let bind = match scanned.bind {
        Some(bind) => bind,
        None => {
            return Ok(vec![match scanned.port {
                Some(port) => SocketAddr::new(scanned.listen.ip(), port),
                None => scanned.listen,
            }])
        }
    };
    let port = scanned.port.unwrap_or_else(|| scanned.listen.port());
    if port == 0 {
        return Err(refused(GATEWAY, "Port"));
    }
    Ok(crate::bind::resolve(&bind, interfaces)
        .into_iter()
        .map(|ip| SocketAddr::new(ip, port))
        .collect())
}

/// The address `gateway.ini` names, read from `path`: the file's `Listen`, or
/// the default when it has none. `None` when there is no file, it cannot be read
/// or it does not parse: nothing can be judged from a file the gateway itself
/// refuses to start on (the manager's address check, GW2b2).
pub fn listen_at(path: &std::path::Path) -> Option<SocketAddr> {
    let text = std::fs::read_to_string(path).ok()?;
    parse(&text).ok().map(|config| config.listen)
}

/// The address the gateway listens at, at its own file.
pub fn listen() -> Option<SocketAddr> {
    listen_at(&crate::paths::system_config_dir().join("gateway.ini"))
}
