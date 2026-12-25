//! The address a backend's row names, by the host its launch was given.

use super::host_ip;
use crate::manager::service::fakes::FakeResolver;

/// The launch gives the engine `127.0.0.1` for `localhost` (`pai_core::launch`),
/// and Windows resolves the name to `::1` first, where nothing listens.
#[test]
fn gw8g_localhost_is_the_address_the_launch_listens_on() {
    let resolver = FakeResolver::new(&[
        ("localhost", &["::1", "127.0.0.1"]),
        ("Localhost", &["::1", "127.0.0.1"]),
        ("gpu-box", &["192.168.1.5"]),
    ]);
    for (host, address) in [
        ("localhost", Some("127.0.0.1")),
        ("Localhost", Some("127.0.0.1")),
        ("::1", Some("::1")),
        ("gpu-box", Some("192.168.1.5")),
        ("nowhere.invalid", None),
    ] {
        assert_eq!(
            host_ip(host, &resolver).map(|ip| ip.to_string()).as_deref(),
            address,
            "{host}"
        );
    }
}
