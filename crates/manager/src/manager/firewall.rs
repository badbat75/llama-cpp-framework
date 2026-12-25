//! FW1 (`ARCHITECTURE.md`, "Windows Firewall follows the bind"): which ports
//! the framework's rules of Windows Firewall open, and the `netsh` command
//! lines that make them so. The run of them is `windows/firewall.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[cfg(test)]
#[path = "firewall_tests.rs"]
mod tests;

/// The rules, by the name Windows shows. Fixed: a rule is replaced or removed
/// by its name, so none is ever left behind.
pub const WEB_RULE: &str = "Private AI web UI";
pub const INSTANCES_RULE: &str = "Private AI instances";
pub const GATEWAY_RULE: &str = "Private AI gateway";
/// One per backend: a rule admits one program, and each has its own.
pub const STRATA_HIP_RULE: &str = "Private AI Strata instances (HIP)";
pub const STRATA_CUDA_RULE: &str = "Private AI Strata instances (CUDA)";
pub const RULES: [&str; 5] = [
    WEB_RULE,
    INSTANCES_RULE,
    GATEWAY_RULE,
    STRATA_HIP_RULE,
    STRATA_CUDA_RULE,
];

/// The ports a rule opens; none is no rule.
pub type Ports = BTreeSet<u16>;

/// What a rule lets in: its ports, to the one program that listens on them, so
/// a port nothing of ours holds is not open to another program.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Opening {
    pub ports: Ports,
    pub program: PathBuf,
}

/// What a `netsh` command line answered: its exit, and what it printed.
pub struct Answer {
    pub ok: bool,
    pub said: String,
}

impl Answer {
    fn done(self) -> Result<(), String> {
        self.ok.then_some(()).ok_or(self.said)
    }
}

/// Removes the rule `name`, if `there` answers there is one: a rule that stays
/// is a failure.
fn remove(
    name: &str,
    there: &mut impl FnMut(&str) -> Result<bool, String>,
    run: &mut impl FnMut(&[String]) -> Result<Answer, String>,
) -> Result<(), String> {
    // The delete's own refusal does not tell a rule that is not there.
    if !there(name)? {
        return Ok(());
    }
    run(&line("delete", name, &[]))?.done()
}

/// Removes every rule of the framework; answers those that could not be, each
/// with why.
pub fn remove_all(
    mut there: impl FnMut(&str) -> Result<bool, String>,
    mut run: impl FnMut(&[String]) -> Result<Answer, String>,
) -> Vec<(&'static str, String)> {
    RULES
        .into_iter()
        .filter_map(|name| Some((name, remove(name, &mut there, &mut run).err()?)))
        .collect()
}

/// The command line that adds the rule `name`: private and domain networks,
/// and the machines of the local subnet alone (user, 2026-12-25).
fn addition(name: &str, open: &Opening) -> Vec<String> {
    let ports: Vec<String> = open.ports.iter().map(u16::to_string).collect();
    let ports = format!("localport={}", ports.join(","));
    let program = format!("program={}", open.program.display());
    line(
        "add",
        name,
        &[
            "action=allow",
            "protocol=TCP",
            &ports,
            &program,
            "profile=private,domain",
            "remoteip=localsubnet",
        ],
    )
}

fn line(verb: &str, name: &str, rest: &[&str]) -> Vec<String> {
    let name = format!("name={name}");
    let start = ["advfirewall", "firewall", verb, "rule", &name, "dir=in"];
    start.iter().chain(rest).map(|s| s.to_string()).collect()
}

/// The log's line for a file whose ports are not known.
pub fn unreadable(file: &std::path::Path, error: &std::io::Error) -> String {
    crate::strings::fill("cannot-read-file", &[&file.display(), error])
}

/// The rules whose outcome is news, each with why it was refused, if it was.
pub type News = Vec<(&'static str, Result<(), String>)>;

/// What the firewall was last told, rule by rule.
#[derive(Default)]
pub struct Rules(BTreeMap<&'static str, (Opening, Result<(), String>)>);

impl Rules {
    /// Makes the rules open `wanted`, running each `netsh` command line with
    /// `run`; answers the rules whose outcome is news. The first call sets every
    /// rule, whatever the firewall holds. `there`: whether it has a rule.
    pub fn follow(
        &mut self,
        wanted: &BTreeMap<&'static str, Opening>,
        mut there: impl FnMut(&str) -> Result<bool, String>,
        mut run: impl FnMut(&[String]) -> Result<Answer, String>,
    ) -> News {
        let mut news = Vec::new();
        for (name, open) in wanted {
            let last = self.0.get(name).filter(|(told, _)| told == open);
            if last.is_some_and(|(_, outcome)| outcome.is_ok()) {
                continue;
            }
            let mut outcome = remove(name, &mut there, &mut run);
            if outcome.is_ok() && !open.ports.is_empty() {
                outcome = run(&addition(name, open)).and_then(Answer::done);
            }
            if last.is_none_or(|(_, before)| *before != outcome) {
                news.push((*name, outcome.clone()));
            }
            self.0.insert(name, (open.clone(), outcome));
        }
        news
    }
}
