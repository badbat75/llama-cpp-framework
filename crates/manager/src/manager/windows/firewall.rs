//! FW1: the framework's rules of Windows Firewall, kept as the files say by the
//! manager's own process (LocalSystem), and removed by `uninstall-services`.

use crate::manager::firewall::{
    remove_all, Answer, Opening, Ports, Rules, GATEWAY_RULE, STRATA_CUDA_RULE, STRATA_HIP_RULE,
    WEB_RULE,
};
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
            let open: BTreeMap<_, _> = wanted
                .into_iter()
                .map(|(name, ports)| (name, opening(name, ports)))
                .collect();
            for (name, outcome) in rules.follow(&open, netsh) {
                log.record(&said(name, &open[name].ports, outcome));
            }
        }
        std::thread::sleep(EVERY);
    }
}

/// `ports` for the program behind the rule `name`: the web service's or the
/// gateway's, beside this one, the Python that serves a backend of Strata, or
/// llama.cpp's server. One that is not installed opens nothing.
pub(crate) fn opening(name: &str, ports: Ports) -> Opening {
    let ours = |file: &str| {
        let exe = std::env::current_exe().ok()?.with_file_name(file);
        exe.is_file().then_some(exe)
    };
    let strata = |backend: &str| {
        let backend = crate::paths::strata_install_dir()?.join(backend);
        let exe = backend.join(r"terminal\current\python\python.exe");
        // Rebuilt from its parts: the recorded folder may be written with `/`.
        exe.is_file().then(|| exe.components().collect())
    };
    let program = match name {
        WEB_RULE => ours("pai-bff.exe"),
        GATEWAY_RULE => ours("pai-gateway.exe"),
        STRATA_HIP_RULE => strata("hip"),
        STRATA_CUDA_RULE => strata("cuda"),
        _ => crate::paths::llama_server_exe(),
    };
    match program {
        Some(program) => Opening { ports, program },
        None => Opening::default(),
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

/// Removes every rule of the framework; answers what could not be, in words.
pub fn clear() -> Vec<String> {
    RULES
        .iter()
        .filter_map(|name| Some((name, remove(name, &mut netsh).err()?)))
        .map(|(name, reason)| strings::fill("manager-firewall-failed", &[name, &reason]))
        .collect()
}

/// Runs `netsh` by its absolute path: the service must never run one the search
/// path finds. What it prints comes on one line.
fn netsh(args: &[String]) -> Result<Answer, String> {
    let root = std::env::var_os("SystemRoot").ok_or("SystemRoot")?;
    let exe = PathBuf::from(root).join("System32").join("netsh.exe");
    let out = pai_core::proc::run_hidden(&exe, args).ok_or("netsh.exe")?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(Answer {
        ok: out.status.success(),
        said: text.split_whitespace().collect::<Vec<_>>().join(" "),
    })
}
