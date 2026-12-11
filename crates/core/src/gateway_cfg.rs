//! The gateway's bootstrap file, `gateway.ini` (ARCHITECTURE.md, "The gateway
//! (R11", "Bootstrap"): its `[Gateway]` section only, with `Listen`, `Source`
//! and the bind choice's `Bind` and `Port` (BL1, ARCHITECTURE.md "Bind
//! addresses as a choice, and a dynamic port"). Everything else (keys,
//! backends, instances) is the source's: the manager's records, not this file.
//! Pure: the caller reads the file and passes its text.

use crate::ini;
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

/// The one section the file may hold.
const GATEWAY: &str = "Gateway";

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
        // The design's figures (GQ2a), the ones `Limits::DESIGN` holds.
        in_flight: 32,
        queue_length: 256,
        queue_wait: 30,
        body_size: 32,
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
                // The four figures of the limits (GQ2a), each judged; a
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
                other => return Err(refused(GATEWAY, other)),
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
