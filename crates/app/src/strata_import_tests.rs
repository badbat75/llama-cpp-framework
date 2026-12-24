//! S8c (`ARCHITECTURE.md`, "Import of a `strata.conf`", (9), decisions 1, 2, 3, 5, 7 and the Done when):
//! `pai strata import <conf>` through a recording fake of the manager. Every fixture is written by hand
//! into a temp dir; the node's own conf and run config are never read (they hold an API key).

use super::import;
use crate::server_control::{fake, Backend, Client, ManagerBackend};
use pai_core::client::{
    Affected, ClientError, InstanceProfileInfo, InstanceState, ManagerClient, ManagerFile,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The API key of every fixture: a sentinel no output, refusal or call argument may hold.
const SENTINEL: &str = "SENTINEL-API-KEY-DO-NOT-CARRY";
/// The served name of the fixtures (the conf's `MODEL_NAME`).
const NAME: &str = "swift-test-model";
/// The ids the fake draws, one per object the import makes.
const SERVER_ID: &str = "5e0e0001";
const MODEL_ID: &str = "30de0001";
const PROFILE_ID: &str = "1a570001";
const SHADOW_ID: &str = "5ad00001";
const INSTANCE_ID: &str = "1ce00001";
/// The port the fake draws for the instance.
const PORT: u16 = 23631;
/// The server file the manager holds for the new server profile before the import writes it.
const SERVER_FILE: &str = "[Server]\n";
/// The node's models folder the fake answers.
const MODELS_DIR: &str = "/var/lib/private-ai/models";

/// What the fake recorded, and the failures it answers: each is given to the first call of its verb,
/// then taken out. A call is one line: the verb, then its arguments, joined by `|`.
#[derive(Default)]
struct Rec {
    calls: Vec<String>,
    fails: Vec<(&'static str, ClientError)>,
    /// Whether the manager withholds the key from the server file it reads (S8c.21).
    withheld: bool,
}

type Shared = Arc<Mutex<Rec>>;

/// The manager the import talks to: records every call, answers the drawn ids.
struct Strata {
    rec: Shared,
}

impl Strata {
    /// Records the call, then answers the failure set for its verb when one is left.
    fn call(&self, verb: &str, args: &[&str]) -> Result<(), ClientError> {
        let mut rec = self.rec.lock().unwrap();
        let line: Vec<&str> = std::iter::once(verb).chain(args.iter().copied()).collect();
        rec.calls.push(line.join("|"));
        match rec.fails.iter().position(|(v, _)| *v == verb) {
            Some(at) => Err(rec.fails.remove(at).1),
            None => Ok(()),
        }
    }
}

fn unused() -> ClientError {
    ClientError::Other("the import does not call this verb".into())
}

fn affected() -> Affected {
    Affected {
        running: Vec::new(),
        not_converged: Vec::new(),
    }
}

/// `values` as one argument: `key=value` pairs joined by `;`.
fn joined(values: &[(String, String)]) -> String {
    values
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(";")
}

impl ManagerClient for Strata {
    fn models_dir(&self) -> Result<String, ClientError> {
        self.call("models_dir", &[])?;
        Ok(MODELS_DIR.to_string())
    }
    fn list_instances(&self) -> Result<Vec<String>, ClientError> {
        Err(unused())
    }
    fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
        Err(unused())
    }
    fn start(&self, _id: &str) -> Result<(), ClientError> {
        Err(unused())
    }
    fn stop(&self, _id: &str) -> Result<(), ClientError> {
        Err(unused())
    }
    fn restart(&self, _id: &str) -> Result<(), ClientError> {
        Err(unused())
    }
    fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
        self.call("read_file", &[name])?;
        let withheld = self.rec.lock().unwrap().withheld;
        Ok(Some(ManagerFile {
            text: SERVER_FILE.to_string(),
            withheld,
        }))
    }
    fn write_file(&self, _name: &str, _contents: &str, _keep: bool) -> Result<(), ClientError> {
        Err(unused())
    }
    fn write_file_if(
        &self,
        name: &str,
        contents: &str,
        expected: &str,
    ) -> Result<Affected, ClientError> {
        self.call("write_file_if", &[name, contents, expected])?;
        Ok(affected())
    }
    fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
        Err(unused())
    }
    fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
        Err(unused())
    }
    fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
        Err(unused())
    }
    fn create_server_profile_named(
        &self,
        engine: &str,
        name: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        self.call("create_server_profile_named", &[engine, name, from])?;
        Ok(SERVER_ID.to_string())
    }
    fn delete_server_profile(&self, engine: &str, profile: &str) -> Result<(), ClientError> {
        self.call("delete_server_profile", &[engine, profile])
    }
    fn create_model_profile_in_engine(
        &self,
        engine: &str,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        self.call(
            "create_model_profile_in_engine",
            &[engine, name, from, &joined(values)],
        )?;
        // The manager refuses the name as a value (`model-profile-name-key`, service.rs).
        if let Some((key, _)) = values.iter().find(|(key, _)| key == "display-name") {
            return Err(ClientError::Invalid(pai_core::checks::Refusal {
                key: "model-profile-name-key",
                values: vec![key.clone()],
            }));
        }
        Ok(MODEL_ID.to_string())
    }
    fn delete_model_profile(&self, profile: &str) -> Result<Affected, ClientError> {
        self.call("delete_model_profile", &[profile])?;
        Ok(affected())
    }
    fn create_instance_profile_named(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        self.call(
            "create_instance_profile_named",
            &[name, server_profile, from],
        )?;
        Ok(PROFILE_ID.to_string())
    }
    fn delete_instance_profile(&self, profile: &str) -> Result<(), ClientError> {
        self.call("delete_instance_profile", &[profile])
    }
    fn add_instance_profile_shadow(
        &self,
        profile: &str,
        original: &str,
        name: &str,
        from_profile: &str,
        from_entry: &str,
    ) -> Result<(String, Affected), ClientError> {
        let args = [profile, original, name, from_profile, from_entry];
        self.call("add_instance_profile_shadow", &args)?;
        Ok((SHADOW_ID.to_string(), affected()))
    }
    fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
        self.call("instance_profile", &[profile])?;
        Ok(InstanceProfileInfo {
            id: profile.to_string(),
            server_profile: SERVER_ID.to_string(),
            entries: Vec::new(),
            revision: "rev-1".to_string(),
        })
    }
    fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        revision: &str,
    ) -> Result<Affected, ClientError> {
        self.call(
            "set_instance_profile_model",
            &[profile, model, &joined(values), revision],
        )?;
        Ok(affected())
    }
    fn create_instance(
        &self,
        engine: &str,
        instance_profile: &str,
        label: &str,
        hostname: &str,
        port: u16,
    ) -> Result<(String, u16), ClientError> {
        let port = port.to_string();
        self.call(
            "create_instance",
            &[engine, instance_profile, label, hostname, &port],
        )?;
        Ok((INSTANCE_ID.to_string(), PORT))
    }
    fn remove_instance(&self, id: &str) -> Result<(), ClientError> {
        self.call("remove_instance", &[id])
    }
}

fn shared() -> Shared {
    Arc::new(Mutex::new(Rec::default()))
}

/// The backend the import reaches through `server_control::backend()`: the fake, connected once.
fn backend(rec: &Shared) -> Backend {
    let rec = rec.clone();
    Backend::Manager(ManagerBackend::new(Box::new(move || {
        Ok(Box::new(Strata { rec: rec.clone() }) as Client)
    })))
}

/// `import(conf)` with the fake as the manager.
fn run(rec: &Shared, conf: &Path) -> Result<Vec<String>, Vec<String>> {
    fake::scoped(backend(rec), || import(conf))
}

/// Every line the import printed, success or refusal, as one text.
fn text(out: &Result<Vec<String>, Vec<String>>) -> String {
    match out {
        Ok(lines) | Err(lines) => lines.join("\n"),
    }
}

/// Every call the fake recorded, the models folder read left out (a read the design does not name).
fn calls(rec: &Shared) -> Vec<String> {
    rec.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|c| !c.starts_with("models_dir"))
        .cloned()
        .collect()
}

/// The verb of each call, in order.
fn verbs(rec: &Shared) -> Vec<String> {
    calls(rec)
        .iter()
        .map(|c| c.split('|').next().unwrap_or_default().to_string())
        .collect()
}

/// The calls that change the manager: nothing of them may happen on a refusal before the first write.
fn writes(rec: &Shared) -> Vec<String> {
    const CHANGES: [&str; 6] = ["create_", "add_", "set_", "write_", "delete_", "remove_"];
    calls(rec)
        .into_iter()
        .filter(|c| CHANGES.iter().any(|p| c.starts_with(p)))
        .collect()
}

/// The sentinel is in no call the fake recorded and no line the import printed.
fn assert_no_sentinel(rec: &Shared, out: &Result<Vec<String>, Vec<String>>) {
    for call in calls(rec) {
        assert!(!call.contains(SENTINEL), "a call holds the API key: {call}");
    }
    assert!(
        !text(out).contains(SENTINEL),
        "the output holds the API key: {}",
        text(out)
    );
}

/// The run config of the fixtures: the live key names, the sentinel as its `api_key`, two file
/// paths (one under the node's models folder, one outside it).
fn run_config() -> Value {
    json!({
        "exe": "/opt/strata-hip/engine/strata",
        "backend": "hip",
        "cwd": "/opt/strata-hip/terminal/current",
        "api_key": SENTINEL,
        "model_name": NAME,
        "answer_room": false,
        "sampling": { "top_k": 20 },
        "gpu": [0],
        "env": { "STRATA_PLE_AUTO_RAM": "0" },
        "args": [
            "--pack", "/var/lib/private-ai/models/swift/pack",
            "--native", "/var/lib/strata/models/swift/swift.gguf"
        ]
    })
}

/// A conf whose `PROFILE` is `profile`, with the live key names and the sentinel as its `API_KEY`.
fn conf_naming(profile: &str) -> String {
    format!(
        "MODEL_NAME={NAME}\nHOST=127.0.0.1\nPORT=8580\nLOG=/var/log/strata/strata.log\n\
         ANSWER_ROOM=off\nPROFILE={profile}\nAPI_KEY={SENTINEL}\n"
    )
}

/// A conf and its run config written into a temp dir; the conf names the run config by its path.
struct Case {
    _dir: tempfile::TempDir,
    conf: PathBuf,
    run: PathBuf,
}

fn case(run: &Value) -> Case {
    let dir = tempfile::tempdir().expect("tempdir");
    let run_path = dir.path().join("swift-run-config.json");
    std::fs::write(&run_path, run.to_string()).expect("run config");
    let conf = dir.path().join("strata.conf");
    std::fs::write(&conf, conf_naming(&run_path.display().to_string())).expect("conf");
    Case {
        _dir: dir,
        conf,
        run: run_path,
    }
}

/// Whether the S8b map alone accepts the case: the S5 refusals below must come from S5, not from it.
fn s8b_accepts(c: &Case) -> bool {
    let conf = std::fs::read_to_string(&c.conf).expect("conf");
    let run = std::fs::read_to_string(&c.run).expect("run config");
    pai_core::strata_import::import(&conf, &run).is_ok()
}

// ── The happy path ──────────────────────────────────────────────────

/// S8c.1: the happy path makes the objects in decision 7's order, one call each.
#[test]
fn s8c_1_the_happy_path_makes_the_objects_in_the_designed_order() {
    let c = case(&run_config());
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_ok(), "the import refused: {}", text(&out));
    assert_eq!(
        verbs(&rec),
        [
            "create_server_profile_named",
            "read_file",
            "write_file_if",
            "create_model_profile_in_engine",
            "create_instance_profile_named",
            "add_instance_profile_shadow",
            "instance_profile",
            "set_instance_profile_model",
            "create_instance",
        ]
    );
}

/// S8c.2: the arguments of the happy path: the server file is read and written under the drawn id,
/// the instance is made on no address with port 0 (localhost, a dynamic port), and the Shadow keys
/// are sent without `same-as` or `enabled`.
#[test]
fn s8c_2_the_happy_path_sends_the_designed_arguments() {
    let c = case(&run_config());
    let rec = shared();
    assert!(run(&rec, &c.conf).is_ok());
    let all = calls(&rec);
    let file = format!("strata/server@{SERVER_ID}.ini");
    let server_write = all
        .iter()
        .find(|l| l.starts_with("write_file_if|"))
        .expect("the server file is written");
    assert!(
        server_write.starts_with(&format!("write_file_if|{file}|")),
        "{server_write}"
    );
    assert!(
        all.iter().any(|l| l == &format!("read_file|{file}")),
        "the server file is read first: {all:?}"
    );
    assert!(
        all.iter()
            .any(|l| l == &format!("create_instance|strata|{PROFILE_ID}|{NAME}||0")),
        "the instance is made on no host with port 0: {all:?}"
    );
    let set = all
        .iter()
        .find(|l| l.starts_with("set_instance_profile_model|"))
        .expect("the Shadow keys are set");
    let parts: Vec<&str> = set.split('|').collect();
    assert_eq!(parts[1], PROFILE_ID, "{set}");
    assert_eq!(parts[2], SHADOW_ID, "the Shadow the add drew: {set}");
    assert_eq!(
        parts[4], "rev-1",
        "the revision GetInstanceProfile answered: {set}"
    );
    assert!(parts[3].contains("ple-io=direct"), "{set}");
    assert!(
        !parts[3].contains("same-as=") && !parts[3].contains("enabled="),
        "{set}"
    );
    let model = all
        .iter()
        .find(|l| l.starts_with("create_model_profile_in_engine|"))
        .expect("the model profile is made");
    let parts: Vec<&str> = model.split('|').collect();
    assert_eq!(
        parts[2], NAME,
        "the served name is the create's name: {model}"
    );
    assert!(
        !parts[4].contains("display-name"),
        "the name is no value: {model}"
    );
    assert!(model.contains("top-k=20"), "{model}");
}

/// S8c.3: the API key is in no call argument and no output line of the happy path.
#[test]
fn s8c_3_the_api_key_is_in_no_call_and_no_output_line() {
    let c = case(&run_config());
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_ok(), "{}", text(&out));
    assert_no_sentinel(&rec, &out);
}

/// S8c.4: the source files are read only: their bytes and modification times are unchanged.
#[test]
fn s8c_4_the_conf_and_the_run_config_are_not_written() {
    let c = case(&run_config());
    let before = |p: &Path| {
        (
            std::fs::read(p).expect("read"),
            std::fs::metadata(p)
                .expect("meta")
                .modified()
                .expect("mtime"),
        )
    };
    let (conf_bytes, conf_time) = before(&c.conf);
    let (run_bytes, run_time) = before(&c.run);
    let rec = shared();
    assert!(run(&rec, &c.conf).is_ok());
    assert_eq!(std::fs::read(&c.conf).expect("read"), conf_bytes);
    assert_eq!(std::fs::read(&c.run).expect("read"), run_bytes);
    assert_eq!(
        std::fs::metadata(&c.conf)
            .expect("meta")
            .modified()
            .expect("mtime"),
        conf_time
    );
    assert_eq!(
        std::fs::metadata(&c.run)
            .expect("meta")
            .modified()
            .expect("mtime"),
        run_time
    );
}

/// S8c.5: the output names the instance it made, with its drawn port.
#[test]
fn s8c_5_the_output_names_the_instance_and_its_port() {
    let c = case(&run_config());
    let rec = shared();
    let out = run(&rec, &c.conf);
    let shown = text(&out);
    assert!(shown.contains(INSTANCE_ID), "{shown}");
    assert!(shown.contains(&PORT.to_string()), "{shown}");
}

/// S8c.6: the output lists each file path outside the node's models folder, and no path under it.
/// Unix only: the import reads a Linux install's paths (`pai strata import` refuses elsewhere).
#[cfg(unix)]
#[test]
fn s8c_6_the_output_lists_the_paths_outside_the_models_folder() {
    let c = case(&run_config());
    let rec = shared();
    let out = run(&rec, &c.conf);
    let shown = text(&out);
    assert!(
        shown.contains("/var/lib/strata/models/swift/swift.gguf"),
        "the file outside the folder is listed: {shown}"
    );
    assert!(
        !shown.contains("/var/lib/private-ai/models/swift/pack"),
        "a file under the models folder is not listed: {shown}"
    );
}

/// S8c.7: each dropped key is printed by its name, and no line of the output is a bare reason word
/// (the reasons print through their cli.toml texts).
#[test]
fn s8c_7_each_dropped_key_is_printed_by_name_through_its_text() {
    let c = case(&run_config());
    let rec = shared();
    let out = run(&rec, &c.conf);
    let lines = match &out {
        Ok(lines) | Err(lines) => lines.clone(),
    };
    for key in ["API_KEY", "HOST", "LOG", "cwd"] {
        assert!(
            lines.iter().any(|l| l.contains(key)),
            "no line names the dropped key {key}: {lines:?}"
        );
    }
    for word in ["api-key", "address", "log", "derived", "learnt-state"] {
        assert!(
            lines.iter().all(|l| l.trim() != word),
            "a reason is printed as its bare word `{word}`: {lines:?}"
        );
    }
}

// ── A failure after a write ─────────────────────────────────────────

/// S8c.8: a failure at each step after the first write undoes the writes made before it, in reverse:
/// the instance profile, the model profile, then the server profile, each call only once.
#[test]
fn s8c_8_a_failure_after_a_write_undoes_the_earlier_writes_in_reverse() {
    let server_gone = format!("delete_server_profile|strata|{SERVER_ID}");
    let model_gone = format!("delete_model_profile|{MODEL_ID}");
    let profile_gone = format!("delete_instance_profile|{PROFILE_ID}");
    let cases: Vec<(&str, Vec<String>)> = vec![
        ("write_file_if", vec![server_gone.clone()]),
        ("create_model_profile_in_engine", vec![server_gone.clone()]),
        (
            "create_instance_profile_named",
            vec![model_gone.clone(), server_gone.clone()],
        ),
        (
            "add_instance_profile_shadow",
            vec![
                profile_gone.clone(),
                model_gone.clone(),
                server_gone.clone(),
            ],
        ),
        (
            "set_instance_profile_model",
            vec![
                profile_gone.clone(),
                model_gone.clone(),
                server_gone.clone(),
            ],
        ),
        (
            "create_instance",
            vec![
                profile_gone.clone(),
                model_gone.clone(),
                server_gone.clone(),
            ],
        ),
    ];
    for (verb, undo) in cases {
        let c = case(&run_config());
        let rec = shared();
        rec.lock()
            .unwrap()
            .fails
            .push((verb, ClientError::Io("boom".into())));
        let out = run(&rec, &c.conf);
        assert!(out.is_err(), "{verb}: the import must fail: {out:?}");
        let all = calls(&rec);
        let at = all
            .iter()
            .position(|l| l.split('|').next() == Some(verb))
            .unwrap_or_else(|| panic!("{verb} was never asked: {all:?}"));
        assert_eq!(all[at + 1..].to_vec(), undo, "{verb}: the undo, in reverse");
        assert_no_sentinel(&rec, &out);
    }
}

/// S8c.9: a model name the manager already holds is refused, and the server profile made before it is
/// undone; the refusal's name is printed.
#[test]
fn s8c_9_a_taken_model_name_undoes_the_server_profile_and_names_it() {
    let c = case(&run_config());
    let rec = shared();
    rec.lock().unwrap().fails.push((
        "create_model_profile_in_engine",
        ClientError::Invalid(pai_core::checks::Refusal {
            key: "model-profile-name-taken",
            values: vec![NAME.to_string()],
        }),
    ));
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "the taken name must refuse: {out:?}");
    assert!(text(&out).contains(NAME), "{}", text(&out));
    assert_eq!(
        verbs(&rec).last().map(String::as_str),
        Some("delete_server_profile"),
        "{:?}",
        calls(&rec)
    );
    assert_eq!(
        calls(&rec).last(),
        Some(&format!("delete_server_profile|strata|{SERVER_ID}"))
    );
}

/// S8c.10: when an undo fails, the output names the objects left behind, by id.
#[test]
fn s8c_10_an_undo_that_fails_prints_the_ids_left_behind() {
    let c = case(&run_config());
    let rec = shared();
    {
        let mut r = rec.lock().unwrap();
        r.fails.push((
            "add_instance_profile_shadow",
            ClientError::Io("boom".into()),
        ));
        r.fails
            .push(("delete_model_profile", ClientError::Io("undo-boom".into())));
    }
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    let shown = text(&out);
    assert!(shown.contains(MODEL_ID), "the model profile left: {shown}");
    assert!(
        shown.contains(SERVER_ID),
        "the server profile left: {shown}"
    );
}

// ── Refusals before any write ───────────────────────────────────

/// S8c.11: a conf that cannot be read is refused by its path, and nothing is written.
#[test]
fn s8c_11_a_missing_conf_is_refused_by_its_path_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("no-such-strata.conf");
    let rec = shared();
    let out = run(&rec, &missing);
    assert!(out.is_err(), "{}", text(&out));
    assert!(
        text(&out).contains(&missing.display().to_string()),
        "the path is named: {}",
        text(&out)
    );
    assert!(writes(&rec).is_empty(), "{:?}", calls(&rec));
}

/// S8c.12: a conf over 64 KiB is refused before anything is written (its size is the only fault: the
/// padding is comment lines).
#[test]
fn s8c_12_a_conf_over_64_kib_is_refused_before_any_write() {
    let c = case(&run_config());
    let conf = format!(
        "{}{}",
        std::fs::read_to_string(&c.conf).expect("conf"),
        "# pad\n".repeat(64 * 1024 / 6 + 16)
    );
    std::fs::write(&c.conf, conf).expect("padded conf");
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    assert!(writes(&rec).is_empty(), "{:?}", calls(&rec));
    assert_no_sentinel(&rec, &out);
}

/// S8c.13: a run config over 1 MiB is refused before anything is written (its size is the only fault:
/// the padding is JSON whitespace inside the object).
#[test]
fn s8c_13_a_run_config_over_1_mib_is_refused_before_any_write() {
    let c = case(&run_config());
    let body = run_config().to_string();
    let padded = format!("{{{}{}", " ".repeat(1 << 20), &body[1..]);
    std::fs::write(&c.run, padded).expect("padded run config");
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    assert!(writes(&rec).is_empty(), "{:?}", calls(&rec));
    assert_no_sentinel(&rec, &out);
}

/// S8c.14: a relative `PROFILE` is refused, its path printed, and nothing is written.
#[test]
fn s8c_14_a_relative_profile_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let conf = dir.path().join("strata.conf");
    std::fs::write(&conf, conf_naming("relative/swift-run.json")).expect("conf");
    let rec = shared();
    let out = run(&rec, &conf);
    assert!(out.is_err(), "{}", text(&out));
    assert!(
        text(&out).contains("relative/swift-run.json"),
        "{}",
        text(&out)
    );
    assert!(writes(&rec).is_empty(), "{:?}", calls(&rec));
}

/// S8c.15: a `PROFILE` that is a directory, not a regular file, is refused and nothing is written.
#[test]
fn s8c_15_a_profile_that_is_a_directory_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("profile-folder");
    std::fs::create_dir(&folder).expect("folder");
    let conf = dir.path().join("strata.conf");
    std::fs::write(&conf, conf_naming(&folder.display().to_string())).expect("conf");
    let rec = shared();
    let out = run(&rec, &conf);
    assert!(out.is_err(), "{}", text(&out));
    assert!(
        text(&out).contains(&folder.display().to_string()),
        "{}",
        text(&out)
    );
    assert!(writes(&rec).is_empty(), "{:?}", calls(&rec));
}

/// S8c.16: S5's model check judges the import's output before any write: a top-k of 999 is refused
/// (the S8b map takes it, so S5 is what refuses), with the value printed.
#[test]
fn s8c_16_a_model_value_that_s5_refuses_is_refused_before_any_write() {
    let mut run_json = run_config();
    run_json["sampling"] = json!({ "top_k": 999 });
    let c = case(&run_json);
    assert!(
        s8b_accepts(&c),
        "precondition: the S8b map must accept this run config"
    );
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    assert!(text(&out).contains("999"), "{}", text(&out));
    assert!(writes(&rec).is_empty(), "{:?}", calls(&rec));
}

/// S8c.17: S5's shadow check judges the import's output before any write: a GPU list naming `zero`
/// is refused, with the value printed.
#[test]
fn s8c_17_a_shadow_value_that_s5_refuses_is_refused_before_any_write() {
    let mut run_json = run_config();
    run_json["gpu"] = json!(["zero"]);
    let c = case(&run_json);
    assert!(
        s8b_accepts(&c),
        "precondition: the S8b map must accept this run config"
    );
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    assert!(text(&out).contains("zero"), "{}", text(&out));
    assert!(writes(&rec).is_empty(), "{:?}", calls(&rec));
}

/// SH2d: a hy4 conf carrying `spec` is refused by the judge, naming the key and the shape, before the
/// manager is asked to create anything (the S8b map takes it, so the shape check is what refuses).
#[test]
fn sh2d_5_a_hy4_import_with_spec_is_refused_before_any_create() {
    let mut run_json = run_config();
    run_json["exe"] =
        json!("/opt/strata-hip/shapes/hy4/engine/0.1.83-linux-x86_64-hip-framework/strata-hy4");
    run_json["args"] = json!([
        "--native",
        "/var/lib/strata/models/swift/swift.gguf",
        "--spec",
        "4"
    ]);
    let c = case(&run_json);
    assert!(
        s8b_accepts(&c),
        "precondition: the S8b map must accept this run config"
    );
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    let shown = text(&out);
    assert!(shown.contains("spec") && shown.contains("hy4"), "{shown}");
    assert!(calls(&rec).is_empty(), "{:?}", calls(&rec));
}

// ── The S8c review round ────────────────────────────────────────

/// S8c.18: a server value S5 refuses is refused before the manager makes anything: the server profile
/// is not created (decision 7: S5 judges the output before any write).
#[test]
fn s8c_18_a_bad_server_value_is_refused_before_any_create() {
    let mut run_json = run_config();
    run_json["parallel"] = json!("zero");
    let c = case(&run_json);
    assert!(
        s8b_accepts(&c),
        "precondition: the S8b map must accept this run config"
    );
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    assert!(writes(&rec).is_empty(), "{:?}", calls(&rec));
}

/// S8c.19: an undo that fails at the first undo (the instance profile) names all three objects left,
/// and calls no further delete.
#[test]
fn s8c_19_an_undo_failing_at_the_first_step_names_all_three_and_stops() {
    let c = case(&run_config());
    let rec = shared();
    {
        let mut r = rec.lock().unwrap();
        r.fails
            .push(("create_instance", ClientError::Io("boom".into())));
        r.fails.push((
            "delete_instance_profile",
            ClientError::Io("undo-boom".into()),
        ));
    }
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    let shown = text(&out);
    for id in [PROFILE_ID, MODEL_ID, SERVER_ID] {
        assert!(
            shown.contains(id),
            "{id} is left and must be named: {shown}"
        );
    }
    let all = calls(&rec);
    let at = all
        .iter()
        .position(|l| l.starts_with("delete_instance_profile|"))
        .expect("the first undo is asked");
    assert!(
        all[at + 1..].is_empty(),
        "no delete follows the failed one: {all:?}"
    );
}

/// S8c.20: after a failed model delete, no server delete is asked (the undo stops at the failure).
#[test]
fn s8c_20_no_server_delete_follows_a_failed_model_delete() {
    let c = case(&run_config());
    let rec = shared();
    {
        let mut r = rec.lock().unwrap();
        r.fails.push((
            "add_instance_profile_shadow",
            ClientError::Io("boom".into()),
        ));
        r.fails
            .push(("delete_model_profile", ClientError::Io("undo-boom".into())));
    }
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    let all = calls(&rec);
    let at = all
        .iter()
        .position(|l| l.starts_with("delete_model_profile|"))
        .expect("the model delete is asked");
    assert!(
        all[at + 1..]
            .iter()
            .all(|l| !l.starts_with("delete_server_profile|")),
        "a server delete follows the failed model delete: {all:?}"
    );
}

/// S8c.21: a server file read with the API key withheld is refused: nothing is written to it.
#[test]
fn s8c_21_a_withheld_server_file_is_refused_and_not_written() {
    let c = case(&run_config());
    let rec = shared();
    rec.lock().unwrap().withheld = true;
    let out = run(&rec, &c.conf);
    assert!(out.is_err(), "{}", text(&out));
    assert!(
        calls(&rec).iter().all(|l| !l.starts_with("write_file_if|")),
        "the withheld file is written: {:?}",
        calls(&rec)
    );
}

/// S8c.22: a PROFILE that is a symbolic link to a regular file is read and accepted (the link is
/// followed, as strata-start follows it; the import writes nothing to it).
#[cfg(unix)]
#[test]
fn s8c_22_a_symlinked_profile_to_a_regular_file_is_accepted() {
    let c = case(&run_config());
    let link = c.run.with_file_name("linked-run-config.json");
    std::os::unix::fs::symlink(&c.run, &link).expect("symlink");
    std::fs::write(&c.conf, conf_naming(&link.display().to_string())).expect("conf");
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(
        out.is_ok(),
        "a link to a regular file must import: {}",
        text(&out)
    );
    assert!(
        verbs(&rec).contains(&"create_instance".to_string()),
        "{:?}",
        calls(&rec)
    );
}

/// S8c.23: a conf and run config with no `Backend` pass the pre-write judge: the manager judges an
/// unset Backend against the installed list, and with one installed it is valid. The happy-path
/// verb sequence follows.
#[test]
fn s8c_23_an_unset_backend_passes_the_judge_and_makes_the_objects() {
    let mut run_json = run_config();
    run_json.as_object_mut().expect("object").remove("backend");
    let c = case(&run_json);
    let rec = shared();
    let out = run(&rec, &c.conf);
    assert!(out.is_ok(), "an unset backend must import: {}", text(&out));
    assert_eq!(
        verbs(&rec),
        [
            "create_server_profile_named",
            "read_file",
            "write_file_if",
            "create_model_profile_in_engine",
            "create_instance_profile_named",
            "add_instance_profile_shadow",
            "instance_profile",
            "set_instance_profile_model",
            "create_instance",
        ]
    );
}

/// The run config with `flag value` after its args.
fn with_flag(flag: &str, value: &str) -> Value {
    let mut run = run_config();
    let args = run["args"].as_array_mut().expect("args");
    args.push(json!(flag));
    args.push(json!(value));
    run
}

/// NM4a: a whole-number key that is none is refused by the import before anything is made.
#[test]
fn nm4a_a_value_that_is_no_whole_number_is_refused_before_any_write() {
    for (key, value, low) in [
        ("max-context", "16 GiB", "1"),
        ("max-context", "auto", "1"),
        ("max-context", "0", "1"),
        ("conversation-cache-mib", "-1", "0"),
        ("conversation-cache-slots", "auto", "0"),
    ] {
        let c = case(&with_flag(&format!("--{key}"), value));
        assert!(s8b_accepts(&c), "{key} = {value}: the map alone accepts it");
        let rec = shared();
        let out = run(&rec, &c.conf);
        let expected = pai_core::checks::Refusal {
            key: "not-whole-number-in-range",
            values: [key, value, low, "2147483647"].map(String::from).to_vec(),
        };
        assert_eq!(out, Err(vec![expected.text()]), "{key} = {value}");
        assert_eq!(writes(&rec), Vec::<String>::new(), "{key} = {value}");
    }
}

/// Guard: 0 is accepted for the two cache keys.
#[test]
fn nm4a_a_zero_cache_is_imported() {
    for flag in ["--conversation-cache-mib", "--conversation-cache-slots"] {
        let c = case(&with_flag(flag, "0"));
        let out = run(&shared(), &c.conf);
        assert!(out.is_ok(), "{flag} 0: {}", text(&out));
    }
}
