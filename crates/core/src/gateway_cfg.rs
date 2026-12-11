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

/// The body of [`parse`] and [`parse_over`]: no list given, the bind form's
/// interface members resolve over the machine's own interfaces.
fn parse_given(
    text: &str,
    given: Option<&[crate::bind::Interface]>,
) -> Result<Config, ConfigError> {
    let sections = ini::strict_sections(text).map_err(|e| refused(&e.section, &e.key))?;
    let mut listen = DEFAULT_LISTEN;
    let mut source = Source::Manager;
    let mut bind: Option<crate::bind::Bind> = None;
    let mut port: Option<u16> = None;
    for (index, (name, keys)) in sections.iter().enumerate() {
        if name != GATEWAY || index > 0 {
            return Err(refused(name, ""));
        }
        for (key, value) in keys {
            match key.as_str() {
                "Listen" => {
                    listen = value.parse().map_err(|_| refused(GATEWAY, "Listen"))?;
                }
                "Source" => {
                    source = match value.as_str() {
                        "manager" => Source::Manager,
                        _ => return Err(refused(GATEWAY, "Source")),
                    };
                }
                // The bind choice (BL1): the grammar is judged here, the
                // addresses it resolves to are opened by the service itself.
                "Bind" => {
                    bind = Some(crate::bind::parse(value).map_err(|_| refused(GATEWAY, "Bind"))?);
                }
                "Port" => {
                    port = Some(value.parse().map_err(|_| refused(GATEWAY, "Port"))?);
                }
                other => return Err(refused(GATEWAY, other)),
            }
        }
    }
    // A `Bind` reads as the choice's one address on its `Port`, the port
    // `Listen` gave, or the default (BL2b D1).
    if let Some(ref bind) = bind {
        let interfaces: std::borrow::Cow<'_, [crate::bind::Interface]> = match given {
            Some(list) => std::borrow::Cow::Borrowed(list),
            None if crate::bind::names_interface(bind) => {
                std::borrow::Cow::Owned(crate::bind::machine_interfaces())
            }
            None => std::borrow::Cow::Borrowed(&[]),
        };
        listen = SocketAddr::new(
            crate::bind::single_socket_ip(bind, &interfaces),
            port.unwrap_or_else(|| listen.port()),
        );
    } else if let Some(port) = port {
        // Without a `Bind`, a `Port` keeps the IP `Listen` gave.
        listen = SocketAddr::new(listen.ip(), port);
    }
    Ok(Config {
        listen,
        source,
        bind,
    })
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
