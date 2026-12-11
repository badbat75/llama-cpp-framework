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
    /// With a choice `listen` is the one address a single-socket reading takes
    /// (BL2b D1, interim until BL4 opens every resolved address), not the
    /// choice's whole list.
    pub bind: Option<crate::bind::Bind>,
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
/// the one address the choice resolves to on the file's `Port` (BL2b D1,
/// interim: ARCHITECTURE.md "Bind addresses as a choice, and a dynamic port";
/// BL4 opens every resolved address, until then the single-address readers
/// take [`crate::bind::single_socket_ip`]'s one socket's reading, over the
/// machine's interfaces).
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
