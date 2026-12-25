//! FW1 (`ARCHITECTURE.md`, "Windows Firewall follows the bind"): which ports
//! the framework's rules of Windows Firewall open, and the `netsh` command
//! lines that make them so. The run of them is `windows/firewall.rs`.

use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
#[path = "firewall_tests.rs"]
mod tests;

/// The rules, by the name Windows shows. Fixed: a rule is replaced or removed
/// by its name, so none is ever left behind.
pub const WEB_RULE: &str = "Private AI web UI";
pub const INSTANCES_RULE: &str = "Private AI instances";
pub const RULES: [&str; 2] = [WEB_RULE, INSTANCES_RULE];

/// The ports a rule opens; none is no rule.
pub type Ports = BTreeSet<u16>;

/// The command line that removes the rule `name`. It fails when there is none.
pub fn removal(name: &str) -> Vec<String> {
    line("delete", name, &[])
}

/// The command line that adds the rule `name` for `ports`: private and domain
/// networks, and the machines of the local subnet alone (user, 2026-12-25).
fn addition(name: &str, ports: &Ports) -> Vec<String> {
    let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
    let ports = format!("localport={}", ports.join(","));
    line(
        "add",
        name,
        &[
            "action=allow",
            "protocol=TCP",
            &ports,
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

/// The rules whose outcome is news, each with why it was refused, if it was.
pub type News = Vec<(&'static str, Result<(), String>)>;

/// What the firewall was last told, rule by rule.
#[derive(Default)]
pub struct Rules(BTreeMap<&'static str, (Ports, Result<(), String>)>);

impl Rules {
    /// Makes the rules open `wanted`, running each `netsh` command line with
    /// `run`; answers the rules whose outcome is news. The first call sets every
    /// rule, whatever the firewall holds.
    pub fn follow(
        &mut self,
        wanted: &BTreeMap<&'static str, Ports>,
        mut run: impl FnMut(&[String]) -> Result<(), String>,
    ) -> News {
        let mut news = Vec::new();
        for (name, ports) in wanted {
            let last = self.0.get(name).filter(|(told, _)| told == ports);
            if last.is_some_and(|(_, outcome)| outcome.is_ok()) {
                continue;
            }
            // Its failure is not told: it is what no rule to remove answers.
            let _ = run(&removal(name));
            let outcome = if ports.is_empty() {
                Ok(())
            } else {
                run(&addition(name, ports))
            };
            if last.is_none_or(|(_, before)| *before != outcome) {
                news.push((*name, outcome.clone()));
            }
            self.0.insert(name, (ports.clone(), outcome));
        }
        news
    }
}
