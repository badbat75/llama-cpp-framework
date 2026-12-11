//! Whether a launch's port is the listener of its own main process (BLs1).
//!
//! `wait-ready` counts a `200` only when the listening TCP socket on the
//! launch's port is one of `$MAINPID`'s descriptors: the inodes of the
//! `LISTEN` rows of `/proc/net/tcp` and `/proc/net/tcp6` for that port,
//! matched against the `socket:[<inode>]` links of `/proc/<pid>/fd`.

use std::collections::BTreeSet;

/// Whether any `LISTEN` row (state `0A`) of `tables` (`/proc/net/tcp` and
/// `tcp6`, read as one text) names the local port `port` with an inode in
/// `inodes`. A row is read by its columns: the local address (1), the state
/// (3), the inode (9); the header row names none of them.
pub fn owns_listener(tables: &str, port: u16, inodes: &BTreeSet<u64>) -> bool {
    tables.lines().any(|line| {
        let columns: Vec<&str> = line.split_whitespace().collect();
        columns.len() > 9
            && columns[3] == "0A"
            && columns[1]
                .rsplit_once(':')
                .and_then(|(_, port_text)| u16::from_str_radix(port_text, 16).ok())
                == Some(port)
            && columns[9]
                .parse::<u64>()
                .is_ok_and(|inode| inodes.contains(&inode))
    })
}

/// The inode a `/proc/<pid>/fd` link names (`socket:[<inode>]`), `None` for
/// any other kind of descriptor.
pub fn socket_inode(link: &str) -> Option<u64> {
    link.strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

/// Whether process `pid` holds the listening socket on `port` (BLs1): the
/// `LISTEN` rows of `/proc/net/tcp` and `/proc/net/tcp6` for that port,
/// matched against the socket links of `/proc/<pid>/fd`. A read that fails
/// answers `false`: a question no read can answer is no owner.
#[cfg(target_os = "linux")]
pub fn mainpid_owns_port(pid: u32, port: u16) -> bool {
    let fd_dir = std::path::Path::new("/proc")
        .join(pid.to_string())
        .join("fd");
    owns_port_in(
        std::path::Path::new("/proc/net/tcp"),
        std::path::Path::new("/proc/net/tcp6"),
        &fd_dir,
        port,
    )
}

/// `mainpid_owns_port` with the two tables and the fd dir given as paths, so
/// the reads can be driven from files. A missing `tcp6` reads as empty: IPv6
/// disabled at boot removes the file; any other read failure answers `false`.
pub fn owns_port_in(
    tcp: &std::path::Path,
    tcp6: &std::path::Path,
    fd_dir: &std::path::Path,
    port: u16,
) -> bool {
    let Ok(v4) = std::fs::read_to_string(tcp) else {
        return false;
    };
    let v6 = match std::fs::read_to_string(tcp6) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return false,
    };
    let Ok(fd_dir) = std::fs::read_dir(fd_dir) else {
        return false;
    };
    let mut inodes = BTreeSet::new();
    for fd in fd_dir.flatten() {
        if let Ok(link) = std::fs::read_link(fd.path()) {
            if let Some(inode) = socket_inode(&link.to_string_lossy()) {
                inodes.insert(inode);
            }
        }
    }
    owns_listener(&format!("{v4}\n{v6}"), port, &inodes)
}

#[cfg(test)]
#[path = "listener_tests.rs"]
mod tests;
