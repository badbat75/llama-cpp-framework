use super::*;

/// The header line both `/proc/net/tcp` files start with: no row, no inode.
const HEADER: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode";

/// 0.0.0.0:8080 (0x1F90) in LISTEN (0A), inode 555.
const TCP4_LISTEN_8080: &str = "   0: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 555 1 0000000000000000 100 0 0 10 0";

/// [::]:8080 in LISTEN, inode 777, in `/proc/net/tcp6`.
const TCP6_LISTEN_8080: &str = "   0: 00000000000000000000000000000000:1F90 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 777 1 0000000000000000 100 0 0 10 0";

/// 0.0.0.0:8080 in ESTABLISHED (01), inode 555: a connection, not a listener.
const TCP4_ESTABLISHED_8080: &str = "   1: 0100007F:1F90 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 555 1 0000000000000000 100 0 0 10 0";

/// 0.0.0.0:9090 in LISTEN, inode 555: a listener on another port.
const TCP4_LISTEN_9090: &str = "   2: 00000000:2382 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 555 1 0000000000000000 100 0 0 10 0";

fn inodes(list: &[u64]) -> BTreeSet<u64> {
    list.iter().copied().collect()
}

fn table(rows: &[&str]) -> String {
    std::iter::once(HEADER)
        .chain(rows.iter().copied())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn bls1_an_ipv4_listen_row_of_the_pid_owns_the_port() {
    let text = table(&[TCP4_LISTEN_8080]);
    assert!(owns_listener(&text, 8080, &inodes(&[555])));
}

#[test]
fn bls1_an_ipv6_listen_row_of_the_pid_owns_the_port() {
    let text = table(&[TCP6_LISTEN_8080]);
    assert!(owns_listener(&text, 8080, &inodes(&[777])));
}

#[test]
fn bls1_an_established_row_is_no_listener() {
    let text = table(&[TCP4_ESTABLISHED_8080]);
    assert!(!owns_listener(&text, 8080, &inodes(&[555])));
}

#[test]
fn bls1_a_listener_of_another_pid_is_not_owned() {
    let text = table(&[TCP4_LISTEN_8080]);
    assert!(!owns_listener(&text, 8080, &inodes(&[999])));
}

#[test]
fn bls1_no_row_for_the_port_owns_nothing() {
    let text = table(&[TCP4_LISTEN_9090]);
    assert!(!owns_listener(&text, 8080, &inodes(&[555])));
    assert!(!owns_listener(&table(&[]), 8080, &inodes(&[555])));
}

#[test]
fn bls1_a_socket_link_names_its_inode() {
    assert_eq!(socket_inode("socket:[555]"), Some(555));
}

#[test]
fn bls1_a_non_socket_link_names_no_inode() {
    assert_eq!(socket_inode("pipe:[555]"), None);
    assert_eq!(socket_inode("anon_inode:[eventfd]"), None);
}

/// [::ffff:127.0.0.1]:8080 in LISTEN, inode 555, in `/proc/net/tcp6`: an
/// IPv4 listener seen through the IPv6 table.
#[cfg(unix)]
const TCP6_MAPPED_LISTEN_8080: &str = "   0: 0000000000000000FFFF00000100007F:1F90 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 555 1 0000000000000000 100 0 0 10 0";

/// Writes the two tables (`None`: the file is absent) and the fd dir (`None`:
/// absent, a dead pid) under a fresh temp dir, then asks `owns_port_in` about
/// port 8080. Each fd link is a symlink named by its index.
#[cfg(unix)]
fn owns_from_files(tcp: Option<&str>, tcp6: Option<&str>, fds: Option<&[&str]>) -> bool {
    let dir = tempfile::TempDir::new().unwrap();
    let tcp_path = dir.path().join("tcp");
    let tcp6_path = dir.path().join("tcp6");
    let fd_dir = dir.path().join("fd");
    if let Some(text) = tcp {
        std::fs::write(&tcp_path, text).unwrap();
    }
    if let Some(text) = tcp6 {
        std::fs::write(&tcp6_path, text).unwrap();
    }
    if let Some(links) = fds {
        std::fs::create_dir(&fd_dir).unwrap();
        for (index, link) in links.iter().enumerate() {
            std::os::unix::fs::symlink(link, fd_dir.join(index.to_string())).unwrap();
        }
    }
    owns_port_in(&tcp_path, &tcp6_path, &fd_dir, 8080)
}

#[cfg(unix)]
#[test]
fn bls1_a_missing_tcp6_file_reads_as_empty_and_an_ipv4_owner_answers_true() {
    let owned = owns_from_files(
        Some(&table(&[TCP4_LISTEN_8080])),
        None,
        Some(&["socket:[555]"]),
    );
    assert!(
        owned,
        "IPv6 disabled at boot: no tcp6 file, the IPv4 listener still owns the port"
    );
}

#[cfg(unix)]
#[test]
fn bls1_a_missing_tcp_answers_false() {
    let owned = owns_from_files(
        None,
        Some(&table(&[TCP6_LISTEN_8080])),
        Some(&["socket:[777]"]),
    );
    assert!(!owned, "no tcp file is a read that failed: no owner");
}

#[cfg(unix)]
#[test]
fn bls1_a_tcp6_that_fails_to_read_for_another_reason_answers_false() {
    let dir = tempfile::TempDir::new().unwrap();
    let tcp_path = dir.path().join("tcp");
    let tcp6_path = dir.path().join("tcp6");
    let fd_dir = dir.path().join("fd");
    std::fs::write(&tcp_path, table(&[TCP4_LISTEN_8080])).unwrap();
    std::fs::create_dir(&tcp6_path).unwrap();
    std::fs::create_dir(&fd_dir).unwrap();
    std::os::unix::fs::symlink("socket:[555]", fd_dir.join("0")).unwrap();
    assert!(
        !owns_port_in(&tcp_path, &tcp6_path, &fd_dir, 8080),
        "a tcp6 that exists but cannot be read as a file is no missing table"
    );
}

#[cfg(unix)]
#[test]
fn bls1_a_dead_or_missing_pid_fd_dir_answers_false() {
    let owned = owns_from_files(Some(&table(&[TCP4_LISTEN_8080])), Some(&table(&[])), None);
    assert!(!owned, "no fd dir: the pid is dead or never was");
}

#[cfg(unix)]
#[test]
fn bls1_an_ipv4_mapped_ipv6_row_of_the_pid_owns_the_port() {
    let owned = owns_from_files(
        Some(&table(&[])),
        Some(&table(&[TCP6_MAPPED_LISTEN_8080])),
        Some(&["socket:[555]"]),
    );
    assert!(owned, "a tcp6 row of the pid's inode owns the port");
}

#[cfg(unix)]
#[test]
fn bls1_several_rows_where_only_the_last_matches_owns_the_port() {
    let owned = owns_from_files(
        Some(&table(&[
            TCP4_LISTEN_9090,
            TCP4_ESTABLISHED_8080,
            TCP4_LISTEN_8080,
        ])),
        Some(&table(&[])),
        Some(&["socket:[555]"]),
    );
    assert!(owned, "the matching LISTEN row is the last of the table");
}

#[cfg(unix)]
#[test]
fn bls1_a_row_with_the_port_and_another_inode_answers_false() {
    let owned = owns_from_files(
        Some(&table(&[TCP4_LISTEN_8080])),
        Some(&table(&[])),
        Some(&["socket:[999]"]),
    );
    assert!(!owned, "the port is ours but the socket is another pid's");
}

#[cfg(unix)]
#[test]
fn bls1_a_row_with_the_inode_and_another_port_answers_false() {
    let owned = owns_from_files(
        Some(&table(&[TCP4_LISTEN_9090])),
        Some(&table(&[])),
        Some(&["socket:[555]"]),
    );
    assert!(!owned, "the socket is ours but it listens on another port");
}

#[cfg(target_os = "linux")]
mod readiness {
    use crate::manager::{wait_ready, Health, ReadyFailure};
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    /// Drives `wait_ready` for a launch of `llama-server --port 8123` under
    /// main process 4242: the clock and the sleep are a counter, no real wait.
    /// `owns` answers the socket question; every call is recorded.
    fn poll(health: Health, owns: bool) -> (Result<(), ReadyFailure>, Vec<(u32, u16)>, u32) {
        let elapsed = Cell::new(Duration::ZERO);
        let asked = Cell::new(0u32);
        let owned_calls = RefCell::new(Vec::new());
        let outcome = wait_ready(
            Some("4242"),
            |_pid| Ok(b"llama-server\0--port\08123\0".to_vec()),
            || elapsed.get(),
            |d| elapsed.set(elapsed.get() + d),
            |_host, _port| {
                asked.set(asked.get() + 1);
                health
            },
            |pid, port| {
                owned_calls.borrow_mut().push((pid, port));
                owns
            },
            Duration::from_secs(2),
            Duration::from_secs(600),
            || Ok(()),
        );
        (outcome, owned_calls.into_inner(), asked.get())
    }

    #[test]
    fn bls1_a_200_from_the_owned_socket_is_ready() {
        let (outcome, owned, _) = poll(Health::Ready, true);
        assert_eq!(outcome, Ok(()));
        assert_eq!(
            owned,
            vec![(4242, 8123)],
            "the socket asked of $MAINPID on the launch's port"
        );
    }

    #[test]
    fn bls1_a_200_from_a_foreign_listener_is_not_ready() {
        let (outcome, _, asked) = poll(Health::Ready, false);
        assert!(
            matches!(outcome, Err(ReadyFailure::Deadline { .. })),
            "a 200 the main process does not own is not ready, got {outcome:?}"
        );
        assert!(
            asked > 1,
            "a round that is not ready is retried, asked {asked} time(s)"
        );
    }
}
