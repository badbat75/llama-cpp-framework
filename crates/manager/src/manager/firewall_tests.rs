//! FW1: the command lines of a node whose ports change.

use super::*;

fn wanted(web: &[u16], instances: &[u16]) -> BTreeMap<&'static str, Ports> {
    let ports = |list: &[u16]| list.iter().copied().collect();
    BTreeMap::from([(WEB_RULE, ports(web)), (INSTANCES_RULE, ports(instances))])
}

/// The commands a step runs, each as one line, and what it tells.
fn step(
    rules: &mut Rules,
    wanted: &BTreeMap<&'static str, Ports>,
    answer: Result<(), String>,
) -> (Vec<String>, News) {
    let mut ran = Vec::new();
    let told = rules.follow(wanted, |args| {
        ran.push(args.join(" "));
        answer.clone()
    });
    (ran, told)
}

const DELETE_WEB: &str = "advfirewall firewall delete rule name=Private AI web UI dir=in";
const DELETE_INSTANCES: &str = "advfirewall firewall delete rule name=Private AI instances dir=in";

fn add(name: &str, ports: &str) -> String {
    format!(
        "advfirewall firewall add rule name={name} dir=in action=allow protocol=TCP \
         localport={ports} profile=private,domain remoteip=localsubnet"
    )
}

/// The first step sets both rules, whatever is there; the next runs nothing.
#[test]
fn fw1_the_rules_are_set_once() {
    let mut rules = Rules::default();
    let node = wanted(&[23601], &[23620, 23625]);
    let (ran, _) = step(&mut rules, &node, Ok(()));
    let expected = [
        DELETE_INSTANCES.to_string(),
        add(INSTANCES_RULE, "23620,23625"),
        DELETE_WEB.to_string(),
        add(WEB_RULE, "23601"),
    ];
    assert_eq!(ran, expected);
    assert_eq!(step(&mut rules, &node, Ok(())), (vec![], vec![]));
}

/// A moved port replaces its rule alone; no port leaves no rule.
#[test]
fn fw1_only_what_changed_is_set() {
    let mut rules = Rules::default();
    step(&mut rules, &wanted(&[23601], &[23620]), Ok(()));
    let (ran, told) = step(&mut rules, &wanted(&[23602], &[23620]), Ok(()));
    assert_eq!(ran, [DELETE_WEB.to_string(), add(WEB_RULE, "23602")]);
    assert_eq!(told, [(WEB_RULE, Ok(()))]);
    let (ran, _) = step(&mut rules, &wanted(&[], &[23620]), Ok(()));
    assert_eq!(ran, [DELETE_WEB]);
}

/// A rule there is none of cannot be deleted, which is no failure; an add that
/// fails is tried again at each step and told once.
#[test]
fn fw1_a_refused_rule_is_told_once_and_tried_again() {
    let mut rules = Rules::default();
    let node = wanted(&[23601], &[]);
    let refused = Err("no".to_string());
    let (_, told) = step(&mut rules, &node, refused.clone());
    assert!(told.contains(&(WEB_RULE, refused.clone())), "{told:?}");
    assert!(!told.contains(&(INSTANCES_RULE, refused.clone())));
    let (ran, told) = step(&mut rules, &node, refused);
    assert_eq!(ran, [DELETE_WEB.to_string(), add(WEB_RULE, "23601")]);
    assert_eq!(told, []);
    assert_eq!(step(&mut rules, &node, Ok(())).1, [(WEB_RULE, Ok(()))]);
}
