//! FW1: the command lines of a node whose ports change.

use super::*;
use std::cell::RefCell;

fn wanted(web: &[u16], instances: &[u16]) -> BTreeMap<&'static str, Opening> {
    let open = |ports: &[u16], program: &str| Opening {
        ports: ports.iter().copied().collect(),
        program: program.into(),
    };
    BTreeMap::from([
        (WEB_RULE, open(web, "web.exe")),
        (INSTANCES_RULE, open(instances, "server.exe")),
    ])
}

/// A firewall: the names of its rules, and the verbs it refuses.
#[derive(Default)]
struct Fake {
    rules: Vec<String>,
    refused: Vec<&'static str>,
    ran: Vec<String>,
    /// It does not say which rules it has.
    silent: bool,
}

impl Fake {
    fn there(&self, name: &str) -> Result<bool, String> {
        let there = self.rules.iter().any(|rule| rule == name);
        (!self.silent).then_some(there).ok_or("no answer".into())
    }

    fn clear(&mut self) -> Vec<(&'static str, String)> {
        let fake = RefCell::new(self);
        remove_all(
            |name| fake.borrow().there(name),
            |args| fake.borrow_mut().run(args),
        )
    }

    fn run(&mut self, args: &[String]) -> Result<Answer, String> {
        let (verb, name) = (args[2].as_str(), args[4].replace("name=", ""));
        let there = self.rules.contains(&name);
        let ok = match verb {
            _ if self.refused.contains(&verb) => false,
            "delete" => {
                self.rules.retain(|rule| *rule != name);
                there
            }
            _ => {
                self.rules.push(name);
                true
            }
        };
        self.ran.push(args.join(" "));
        let said = format!("{verb} refused");
        Ok(Answer { ok, said })
    }

    /// One step: what it changed, and what it tells.
    fn step(
        &mut self,
        rules: &mut Rules,
        wanted: &BTreeMap<&'static str, Opening>,
    ) -> (Vec<String>, News) {
        let fake = RefCell::new(&mut *self);
        let told = rules.follow(
            wanted,
            |name| fake.borrow().there(name),
            |args| fake.borrow_mut().run(args),
        );
        (std::mem::take(&mut self.ran), told)
    }
}

const DELETE_WEB: &str = "advfirewall firewall delete rule name=Private AI web UI dir=in";

fn add(name: &str, ports: &str, program: &str) -> String {
    format!(
        "advfirewall firewall add rule name={name} dir=in action=allow protocol=TCP \
         localport={ports} program={program} profile=private,domain remoteip=localsubnet"
    )
}

/// The uninstall removes the rules of `RULES`: one missing there stays behind.
#[test]
fn fw2_the_uninstall_knows_strata_s_rules() {
    for rule in [STRATA_HIP_RULE, STRATA_CUDA_RULE] {
        assert!(RULES.contains(&rule), "{rule} is left at the uninstall");
    }
}

/// The first step replaces what an earlier manager left; the next runs nothing.
#[test]
fn fw1_the_rules_are_set_once() {
    let mut fake = Fake {
        rules: vec![WEB_RULE.into()],
        ..Fake::default()
    };
    let mut rules = Rules::default();
    let node = wanted(&[23601], &[23620, 23625]);
    let expected = [
        add(INSTANCES_RULE, "23620,23625", "server.exe"),
        DELETE_WEB.to_string(),
        add(WEB_RULE, "23601", "web.exe"),
    ];
    assert_eq!(fake.step(&mut rules, &node).0, expected);
    assert_eq!(fake.step(&mut rules, &node), (vec![], vec![]));
}

/// A moved port replaces its rule alone; no port leaves no rule.
#[test]
fn fw1_only_what_changed_is_set() {
    let (mut fake, mut rules) = (Fake::default(), Rules::default());
    fake.step(&mut rules, &wanted(&[23601], &[23620]));
    let (ran, told) = fake.step(&mut rules, &wanted(&[23602], &[23620]));
    assert_eq!(
        ran,
        [DELETE_WEB.to_string(), add(WEB_RULE, "23602", "web.exe")]
    );
    assert_eq!(told, [(WEB_RULE, Ok(()))]);
    let (ran, _) = fake.step(&mut rules, &wanted(&[], &[23620]));
    assert_eq!(ran, [DELETE_WEB]);
    assert_eq!(fake.rules, [INSTANCES_RULE]);
}

/// An add that is refused is tried again at each step and told once.
#[test]
fn fw1_a_refused_rule_is_told_once_and_tried_again() {
    let (mut fake, mut rules) = (Fake::default(), Rules::default());
    fake.refused = vec!["add"];
    let node = wanted(&[23601], &[]);
    let (_, told) = fake.step(&mut rules, &node);
    let refused = Err("add refused".to_string());
    assert_eq!(told, [(INSTANCES_RULE, Ok(())), (WEB_RULE, refused)]);
    let (ran, told) = fake.step(&mut rules, &node);
    assert_eq!(ran, [add(WEB_RULE, "23601", "web.exe")]);
    assert_eq!(told, []);
    fake.refused.clear();
    assert_eq!(fake.step(&mut rules, &node).1, [(WEB_RULE, Ok(()))]);
}

/// A firewall that does not say whether it has the rule may still have it.
#[test]
fn fw3_a_rule_not_known_to_be_gone_is_a_failure_tried_again() {
    let (mut fake, mut rules) = (Fake::default(), Rules::default());
    fake.step(&mut rules, &wanted(&[23601], &[]));
    fake.silent = true;
    let (ran, told) = fake.step(&mut rules, &wanted(&[], &[]));
    assert_eq!(told, [(WEB_RULE, Err("no answer".to_string()))]);
    assert!(ran.is_empty(), "{ran:?}");
    fake.silent = false;
    let (ran, told) = fake.step(&mut rules, &wanted(&[], &[]));
    assert_eq!(ran, [DELETE_WEB]);
    assert_eq!(told, [(WEB_RULE, Ok(()))]);
}

#[test]
fn fw3_the_uninstall_names_the_rules_it_may_have_left() {
    let mut fake = Fake {
        rules: vec![WEB_RULE.into()],
        silent: true,
        ..Fake::default()
    };
    assert_eq!(fake.clear(), RULES.map(|name| (name, "no answer".into())));
    fake.silent = false;
    assert_eq!(fake.clear(), []);
    assert!(fake.rules.is_empty(), "{:?}", fake.rules);
}

/// A rule that could not be removed is not told as closed, and is tried again.
#[test]
fn fw1_a_rule_that_stays_is_a_failure() {
    let (mut fake, mut rules) = (Fake::default(), Rules::default());
    fake.step(&mut rules, &wanted(&[23601], &[]));
    fake.refused = vec!["delete"];
    let refused = Err("delete refused".to_string());
    let (_, told) = fake.step(&mut rules, &wanted(&[], &[]));
    assert_eq!(told, [(WEB_RULE, refused)]);
    fake.refused.clear();
    let (ran, told) = fake.step(&mut rules, &wanted(&[], &[]));
    assert_eq!(ran, [DELETE_WEB]);
    assert_eq!(told, [(WEB_RULE, Ok(()))]);
}
