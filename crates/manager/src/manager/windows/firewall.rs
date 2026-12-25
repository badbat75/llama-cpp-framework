//! FW1: the framework's rules of Windows Firewall, kept as the files say by the
//! manager's own process (LocalSystem), and removed by `uninstall-services`.

use crate::manager::firewall::{removal, Ports, Rules, RULES};
use crate::manager::service::ActionLog;
use crate::strings;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

/// How often the files are read again: every way a bind changes is seen here,
/// an edit by hand and an interface that gets its address included.
const EVERY: Duration = Duration::from_secs(5);

/// Keeps the rules as `wanted` answers, for the life of the process. Files that
/// cannot be read change no rule.
pub fn follow(
    wanted: impl Fn() -> std::io::Result<BTreeMap<&'static str, Ports>>,
    log: &dyn ActionLog,
) {
    let mut rules = Rules::default();
    loop {
        if let Ok(wanted) = wanted() {
            for (name, outcome) in rules.follow(&wanted, netsh) {
                log.record(&said(name, &wanted[name], outcome));
            }
        }
        std::thread::sleep(EVERY);
    }
}

fn said(name: &str, ports: &Ports, outcome: Result<(), String>) -> String {
    let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
    match outcome {
        Err(reason) => strings::fill("manager-firewall-failed", &[&name, &reason]),
        Ok(()) if ports.is_empty() => strings::fill("manager-firewall-closed", &[&name]),
        Ok(()) => strings::fill("manager-firewall-open", &[&name, &ports.join(", ")]),
    }
}

/// Removes every rule of the framework.
pub fn clear() {
    for name in RULES {
        // One that is not there is what is asked for.
        let _ = netsh(&removal(name));
    }
}

/// Runs `netsh` by its absolute path: the service must never run one the search
/// path finds. Its refusal is what it prints, on one line.
fn netsh(args: &[String]) -> Result<(), String> {
    let root = std::env::var_os("SystemRoot").ok_or("SystemRoot")?;
    let exe = PathBuf::from(root).join("System32").join("netsh.exe");
    let out = pai_core::proc::run_hidden(&exe, args).ok_or("netsh.exe")?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Err(text.split_whitespace().collect::<Vec<_>>().join(" "))
}
