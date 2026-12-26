#[cfg(test)]
use super::*;

fn parse(args: &[&str]) -> Result<ManagerCommand, ArgsError> {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    parse_args(&args)
}

/// The two refusals the manager answers for a model profile, byte for byte
/// in both strings files, next step included: the manager sends the key and
/// the values, and the client's text is the file's whole sentence (the CLI's
/// file names the keys of `models.ini`, the window's the fields of its
/// page). A test has no entry point to pick `cli.toml`, so the decoded
/// refusal renders the window's file.
#[test]
fn the_two_resource_refusals_carry_their_next_step() {
    use crate::manager::service::ManagerError;
    const CLI_OVER_MEMORY: &str = "`{0}` does not fit the GPU memory of instance `{1}`: it needs {2} MiB, the node has {3} MiB. To make it fit, lower its ctx-size, or pick a smaller cache-type-k or cache-type-v.";
    const CLI_MODEL_MISSING: &str = "`{0}` names a model file that is not there: `{2}` is missing for instance `{1}`. Put the file at that path on the server machine, or set the profile's model to another file.";
    {
        let (name, file, over_memory, model_missing) = (
            "cli.toml",
            include_str!("../../core/strings/cli.toml"),
            CLI_OVER_MEMORY,
            CLI_MODEL_MISSING,
        );
        let table = crate::strings::parse(file);
        assert_eq!(
            table
                .get("model-profile-over-memory")
                .expect("model-profile-over-memory in the strings file"),
            over_memory,
            "{name}: model-profile-over-memory"
        );
        assert_eq!(
            table
                .get("model-profile-model-missing")
                .expect("model-profile-model-missing in the strings file"),
            model_missing,
            "{name}: model-profile-model-missing"
        );
    }
    let over = ManagerError::Invalid(pai_core::checks::Refusal {
        key: "model-profile-over-memory",
        values: ["qwen", "default", "1446", "512"]
            .map(String::from)
            .to_vec(),
    });
    let back = pai_core::checks::Refusal::decode(&service::error_reply(&over).1)
        .expect("the refusal crosses the wire");
    assert_eq!(
        back.text(),
        "`qwen` does not fit the GPU memory of instance `default`: it needs 1446 MiB, the node has 512 MiB. To make it fit, lower its ctx-size, or pick a smaller cache-type-k or cache-type-v."
    );
}

#[test]
fn parse_args_refuses_no_command() {
    assert_eq!(parse(&[]), Err(ArgsError::NoCommand));
}

#[test]
fn parse_args_refuses_run_instance_without_id() {
    assert_eq!(parse(&["run-instance"]), Err(ArgsError::MissingId));
}

/// Slice AN2 of `ARCHITECTURE.md` ("About and node info"): the manager
/// spawns its own executable as `pai-manager vulkan-probe` to read the
/// node's Vulkan drivers, so the subcommand is a command of the parser.
#[test]
fn parse_args_reads_the_vulkan_probe_child() {
    assert_eq!(parse(&["vulkan-probe"]), Ok(ManagerCommand::VulkanProbe));
}

/// The child takes no id and no flag: it reads the whole node.
#[test]
fn parse_args_refuses_the_vulkan_probe_with_an_argument() {
    for arg in ["default", "--help", "8"] {
        assert_eq!(
            parse(&["vulkan-probe", arg]),
            Err(ArgsError::ExtraArgument(arg.into())),
            "`vulkan-probe {arg}` is no command"
        );
    }
}

/// The subcommand is hidden: the manager spawns it, nobody types it, so the
/// usage the manager prints for a bad command line (and the refusal of an
/// unknown command, which repeats it) must not offer it. The manager is a
/// command line, so its usage lives in the CLI's file, `cli.toml`.
#[test]
fn the_usage_never_offers_the_hidden_subcommand() {
    let table = crate::strings::parse(include_str!("../../core/strings/cli.toml"));
    for key in ["manager-usage", "manager-unknown-command"] {
        let text = table
            .get(key)
            .unwrap_or_else(|| panic!("{key} in cli.toml"));
        assert!(
            !text.contains("vulkan-probe"),
            "cli.toml: {key} offers the subcommand only the manager spawns:\n{text}"
        );
    }
}

#[test]
fn parse_args_refuses_extra_arguments() {
    assert_eq!(
        parse(&["run-instance", "default", "lan-2"]),
        Err(ArgsError::ExtraArgument("lan-2".into()))
    );
    assert_eq!(
        parse(&["run-instance", "default", "--port", "8080"]),
        Err(ArgsError::ExtraArgument("--port".into()))
    );
}

#[test]
fn parse_args_refuses_unknown_command() {
    for cmd in [
        "start",
        "Run-Instance",
        "run_instance",
        "--run-instance",
        "",
    ] {
        assert_eq!(
            parse(&[cmd, "default"]),
            Err(ArgsError::UnknownCommand(cmd.into())),
            "subcommand {cmd:?}"
        );
    }
}

#[test]
fn parse_args_reads_serve() {
    assert_eq!(parse(&["serve"]), Ok(ManagerCommand::Serve));
}

#[test]
fn parse_args_refuses_serve_with_arguments() {
    assert_eq!(
        parse(&["serve", "default"]),
        Err(ArgsError::ExtraArgument("default".into()))
    );
    assert_eq!(
        parse(&["serve", "--system"]),
        Err(ArgsError::ExtraArgument("--system".into()))
    );
    for cmd in ["Serve", "--serve", "serve-all"] {
        assert_eq!(
            parse(&[cmd]),
            Err(ArgsError::UnknownCommand(cmd.into())),
            "subcommand {cmd:?}"
        );
    }
}

#[test]
fn usage_text_names_both_commands() {
    let cli = crate::strings::parse(include_str!("../../core/strings/cli.toml"));
    for key in ["manager-usage", "manager-unknown-command"] {
        let text = &cli[key];
        assert!(
            text.contains("pai-manager serve") && text.contains("pai-manager run-instance <id>"),
            "{key}: {text:?}"
        );
        assert!(
            !text.contains(concat!("private-ai", "-manager")),
            "{key}: {text:?}"
        );
    }
}

/// The executable is `pai-manager`, the name the unit `llama.cpp@<id>`
/// runs (`pai-manager run-instance <id>`) and the usage text gives.
#[test]
fn the_executable_is_named_pai_manager() {
    let manifest = include_str!("../Cargo.toml");
    let bin = manifest.split("[[bin]]").nth(1).expect("a [[bin]] table");
    let name = bin
        .lines()
        .find_map(|l| l.trim().strip_prefix("name = "))
        .expect("a bin name");
    assert_eq!(name, "\"pai-manager\"");
    assert!(
        !manifest.contains(concat!("private-ai", "-manager.rs")),
        "{manifest}"
    );
}

#[test]
fn parse_args_reads_uninstall_services() {
    assert_eq!(
        parse(&["uninstall-services"]),
        Ok(ManagerCommand::UninstallServices)
    );
}

/// The MSI runs it with no argument: it removes every instance's
/// service, never one picked on the command line.
#[test]
fn parse_args_refuses_uninstall_services_with_arguments() {
    assert_eq!(
        parse(&["uninstall-services", "default"]),
        Err(ArgsError::ExtraArgument("default".into()))
    );
    for cmd in [
        "Uninstall-Services",
        "uninstall_services",
        "--uninstall-services",
    ] {
        assert_eq!(
            parse(&[cmd]),
            Err(ArgsError::UnknownCommand(cmd.into())),
            "subcommand {cmd:?}"
        );
    }
}

/// At its start the Windows manager sets up each instance's SCM service
/// (`windows::entry::serve` syncs them) and starts none: a failure there
/// says the instance's service could not be set up, not that a start at
/// boot failed, under a key of its own; the old key is gone. The
/// Windows arm only type-checks on Linux, so its key is read in the
/// source, before the tests.
#[test]
fn a_failed_service_sync_says_the_service_could_not_be_set_up() {
    let cli = crate::strings::parse(include_str!("../../core/strings/cli.toml"));
    assert!(
        !cli.contains_key("manager-boot-start-failed"),
        "the old key is left in cli.toml"
    );
    let key = "manager-service-sync-failed";
    let text = cli
        .get(key)
        .unwrap_or_else(|| panic!("{key} missing from cli.toml"));
    assert!(text.contains("{0}") && text.contains("{1}"), "{text:?}");
    let lower = text.to_lowercase();
    assert!(
        lower.contains("service") && lower.contains("set up"),
        "{text:?}"
    );
    for word in ["boot", "start"] {
        assert!(!lower.contains(word), "{word} in {text:?}");
    }
    let source = include_str!("manager.rs");
    let code = source
        .split("#[cfg(test)]\nmod tests")
        .next()
        .expect("the code");
    let serve = code
        .split("#[cfg(windows)]\n        ManagerCommand::Serve =>")
        .nth(1)
        .expect("the Windows Serve arm");
    let serve = serve.split("ManagerCommand::").next().unwrap();
    assert!(
        serve.contains("sync_failure_message("),
        "the Windows Serve arm does not report with sync_failure_message:\n{serve}"
    );
    assert!(!code.contains("manager-boot-start-failed"), "{code}");
}

/// An instance's service that could not be set up is reported under
/// `manager-service-sync-failed`, naming the instance.
#[test]
fn a_failed_instance_service_names_the_instance() {
    let e = windows::scm_error("lan-2", 5);
    let detail = service::error_reply(&service::ManagerError::Service(e.clone())).1;
    let text = sync_failure_message(&windows::SyncFailure::Instance("lan-2".into(), e));
    assert_eq!(
        text,
        crate::strings::fill(
            "manager-service-sync-failed",
            &[&"lan-2".to_string(), &detail]
        )
    );
    assert!(text.contains("`lan-2`"), "{text}");
    assert!(text.contains("ERROR_ACCESS_DENIED (5)"), "{text}");
}

/// A failure of the SCM itself (opening it, listing its services) is
/// tied to no instance: its own key, with no instance id, never
/// "instance ``".
#[test]
fn an_scm_wide_failure_names_no_instance() {
    let cli = crate::strings::parse(include_str!("../../core/strings/cli.toml"));
    let key = "manager-scm-sync-failed";
    let template = cli
        .get(key)
        .unwrap_or_else(|| panic!("{key} missing from cli.toml"));
    assert!(
        template.contains("{0}") && !template.contains("{1}"),
        "{template:?}"
    );
    let lower = template.to_lowercase();
    assert!(lower.contains("service"), "{template:?}");
    assert!(!lower.contains("instance `"), "{template:?}");

    let e = service::ServiceError("service control manager: ERROR_ACCESS_DENIED (5)".into());
    let detail = service::error_reply(&service::ManagerError::Service(e.clone())).1;
    let text = sync_failure_message(&windows::SyncFailure::Scm(e));
    assert!(!text.starts_with(key), "the key, not its text: {text}");
    assert_eq!(text, crate::strings::fill(key, &[&detail]));
    assert!(text.contains("ERROR_ACCESS_DENIED (5)"), "{text}");
    assert!(!text.contains("``"), "an empty id: {text}");
    assert!(!text.contains("instance `"), "{text}");
}

#[test]
fn usage_text_names_uninstall_services() {
    let cli = crate::strings::parse(include_str!("../../core/strings/cli.toml"));
    for key in ["manager-usage", "manager-unknown-command"] {
        let text = &cli[key];
        assert!(
            text.contains("pai-manager uninstall-services"),
            "{key}: {text:?}"
        );
    }
}

#[test]
fn parse_args_reads_run_instance() {
    assert_eq!(
        parse(&["run-instance", "default"]),
        Ok(ManagerCommand::RunInstance("default".into()))
    );
    assert_eq!(
        parse(&["run-instance", "lan-2"]),
        Ok(ManagerCommand::RunInstance("lan-2".into()))
    );
}

/// `save-slots <id>` is the instance unit's `ExecStop=`: the same instance
/// the unit started, so the snapshots land for the instance being stopped.
#[test]
fn parse_args_reads_save_slots() {
    assert_eq!(
        parse(&["save-slots", "default"]),
        Ok(ManagerCommand::SaveSlots("default".into()))
    );
    assert_eq!(
        parse(&["save-slots", "lan-2"]),
        Ok(ManagerCommand::SaveSlots("lan-2".into()))
    );
}

/// The id is the unit's `%i`, so a `save-slots` on its own names no
/// instance and saves nothing.
#[test]
fn parse_args_refuses_save_slots_without_id() {
    assert_eq!(parse(&["save-slots"]), Err(ArgsError::MissingId));
}

/// One instance per call, and only the subcommand and its id: a
/// port or a folder from the command line would be a target the unit
/// did not launch.
#[test]
fn parse_args_refuses_save_slots_with_extra_arguments() {
    assert_eq!(
        parse(&["save-slots", "default", "lan-2"]),
        Err(ArgsError::ExtraArgument("lan-2".into()))
    );
    assert_eq!(
        parse(&["save-slots", "default", "--port", "8080"]),
        Err(ArgsError::ExtraArgument("--port".into()))
    );
    for cmd in ["Save-Slots", "save_slots", "--save-slots"] {
        assert_eq!(
            parse(&[cmd, "default"]),
            Err(ArgsError::UnknownCommand(cmd.into())),
            "subcommand {cmd:?}"
        );
    }
}

/// The usage text names the command a failing `ExecStop=` prints into the
/// journal, so an administrator reading it sees the stop's own job.
#[test]
fn usage_text_names_save_slots() {
    let cli = crate::strings::parse(include_str!("../../core/strings/cli.toml"));
    for key in ["manager-usage", "manager-unknown-command"] {
        let text = &cli[key];
        assert!(
            text.contains("pai-manager save-slots <id>"),
            "{key}: {text:?}"
        );
    }
}

/// The budget of the save is the core's one constant, the same one the
/// clients' wrapper hands over, so the stop's save and a client's save
/// share one deadline. The unit's `TimeoutStopSec=` is read in the unit's
/// own test (`xtask` `system_files.rs`).
#[test]
fn the_save_slots_save_uses_the_cores_budget() {
    let source = include_str!("manager.rs");
    let code = source
        .split("#[cfg(test)]\nmod tests")
        .next()
        .expect("the code");
    assert!(
        code.contains("SAVE_BUDGET"),
        "save-slots must save within slot_save::SAVE_BUDGET, the design's one budget"
    );
    assert!(
        !code.contains(concat!("from_secs(", "240)")),
        "the budget is the core's constant, not a copy of its seconds here"
    );
}

/// The `/proc/<pid>/cmdline` bytes of a launch, NUL after every argument
/// including the last, as Linux writes them.
#[cfg(target_os = "linux")]
fn cmdline(args: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for arg in args {
        out.extend_from_slice(arg.as_bytes());
        out.push(0);
    }
    out
}

/// A `/proc/<pid>/cmdline` reader with a canned answer, logging the pids it
/// was asked for. The log is shared so the test can check a read that must
/// never happen.
#[cfg(target_os = "linux")]
struct Reader {
    asked: std::sync::Arc<std::sync::Mutex<Vec<u32>>>,
    bytes: Vec<u8>,
    fails: bool,
}

#[cfg(target_os = "linux")]
impl Reader {
    fn answers(&self, pid: u32) -> std::io::Result<Vec<u8>> {
        self.asked.lock().expect("the read log").push(pid);
        if self.fails {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "the process is gone",
            ))
        } else {
            Ok(self.bytes.clone())
        }
    }
    fn asked(&self) -> Vec<u32> {
        self.asked.lock().expect("the read log").clone()
    }
}

#[cfg(target_os = "linux")]
fn reader(bytes: Vec<u8>, fails: bool) -> Reader {
    Reader {
        asked: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        bytes,
        fails,
    }
}

/// `$MAINPID` is systemd's own: unset when it knows the main process is
/// already gone (systemd.service(5) `ExecStop=`), so a crash leaves nothing
/// to save. No pid means no read of `/proc`, and so no target: the state
/// folder of `server.ini` is never a fallback, it is not where a running
/// engine writes.
#[cfg(target_os = "linux")]
#[test]
fn no_main_process_id_gives_no_target_and_reads_nothing() {
    let r = reader(Vec::new(), false);
    for mainpid in [None, Some(""), Some("abc"), Some("-3"), Some("42x")] {
        assert_eq!(
            save_slots_target(mainpid, |pid| r.answers(pid)),
            None,
            "MAINPID {mainpid:?} is no process to read"
        );
    }
    assert_eq!(
        r.asked(),
        Vec::<u32>::new(),
        "a MAINPID that is not a number must not be read"
    );
}

/// A pid systemd names that is no process (it exited in between, its
/// `/proc` entry gone): no target, nothing to save, the stop goes on.
#[cfg(target_os = "linux")]
#[test]
fn a_main_process_that_cannot_be_read_gives_no_target() {
    let r = reader(Vec::new(), true);
    assert_eq!(save_slots_target(Some("4242"), |pid| r.answers(pid)), None);
    assert_eq!(r.asked(), vec![4242], "the read is the pid systemd named");
}

/// The launched argv is the target: a `--slot-save-path` is the folder the
/// running engine writes to, `--port` the port it answers on. A launch
/// without `--slot-save-path` had snapshots off, whatever `server.ini`
/// says now.
#[cfg(target_os = "linux")]
#[test]
fn the_cmdline_of_the_main_process_gives_the_launch_target() {
    let r = reader(
        cmdline(&[
            "--model",
            "/models/qwen.gguf",
            "--slot-save-path",
            "/state/dir",
            "--port",
            "8081",
        ]),
        false,
    );
    assert_eq!(
        save_slots_target(Some("4242"), |pid| r.answers(pid)),
        Some((
            pai_core::http::Endpoint::loopback(8081),
            std::path::PathBuf::from("/state/dir")
        )),
        "the port and folder the instance was launched with"
    );
    assert_eq!(r.asked(), vec![4242], "the read is the MAINPID's");
}

/// The engine's own default port when the launch named none: the same
/// reading `slot_target` gives an argument list, never a port read out of
/// the file.
#[cfg(target_os = "linux")]
#[test]
fn a_cmdline_without_a_port_gives_the_default_port() {
    let r = reader(cmdline(&["--slot-save-path", "/state/dir"]), false);
    assert_eq!(
        save_slots_target(Some("4242"), |pid| r.answers(pid)),
        Some((
            pai_core::http::Endpoint::loopback(crate::server_cfg::DEFAULT_PORT as u16),
            std::path::PathBuf::from("/state/dir")
        ))
    );
}

/// Snapshots off at launch, or an empty argv (a read that answered
/// nothing): no target.
#[cfg(target_os = "linux")]
#[test]
fn a_cmdline_with_no_slot_save_path_gives_no_target() {
    let r = reader(
        cmdline(&["--model", "/models/qwen.gguf", "--port", "8081"]),
        false,
    );
    assert_eq!(
        save_slots_target(Some("4242"), |pid| r.answers(pid)),
        None,
        "the launch had snapshots off"
    );
    assert_eq!(r.asked(), vec![4242]);

    let empty = reader(Vec::new(), false);
    assert_eq!(
        save_slots_target(Some("4242"), |pid| empty.answers(pid)),
        None,
        "an empty cmdline names no folder"
    );
}

/// The stop's own save, with no `$MAINPID` in the environment: the run
/// answers 0, asking for nothing. systemd runs `ExecStop=` after a start
/// that succeeded, also when the process ended on its own, and a stop that
/// fails is a stop that does not happen: a save with no target is success.
///
/// A plain unit test: the manager crate's e2e (`src/tests/mod.rs`) owns the
/// process-wide data root, so this path must touch no `paths::`, and
/// `MAINPID` is set only by systemd for a unit's stop commands, never in a
/// test process.
#[cfg(target_os = "linux")]
#[test]
fn save_slots_with_no_mainpid_exits_zero_asking_nothing() {
    assert!(
        std::env::var_os("MAINPID").is_none(),
        "MAINPID is set in this environment: the unset case cannot be pinned here"
    );
    assert_eq!(
        run(&["save-slots".into(), "default".into()]),
        Ok(0),
        "no target is not a failure, the stop goes on"
    );
}

// ── Slice RS1: `pai-manager wait-ready <id>` ───────────────────────────
// ARCHITECTURE.md "An instance is started once its router answers".

// The two numbers the poll is driven with: only the Linux tests run it, the
// command itself is the Linux unit's `ExecStartPost=`.
#[cfg(target_os = "linux")]
const RS1_SEC2: std::time::Duration = std::time::Duration::from_secs(2);
#[cfg(target_os = "linux")]
const RS1_MIN10: std::time::Duration = std::time::Duration::from_secs(600);

/// `wait-ready <id>` is the instance unit's `ExecStartPost=`: the same
/// instance the unit started, so the readiness it waits for is the one the
/// unit owns.
#[test]
fn rs1_parse_args_reads_wait_ready() {
    assert_eq!(
        parse(&["wait-ready", "default"]),
        Ok(ManagerCommand::WaitReady("default".into()))
    );
    assert_eq!(
        parse(&["wait-ready", "lan-2"]),
        Ok(ManagerCommand::WaitReady("lan-2".into()))
    );
}

/// The id is the unit's `%i`: on its own the command names no instance, and
/// a port or a second id on the command line would be a target the unit did
/// not start.
#[test]
fn rs1_parse_args_refuses_wait_ready_without_its_id_and_with_more() {
    assert_eq!(parse(&["wait-ready"]), Err(ArgsError::MissingId));
    assert_eq!(
        parse(&["wait-ready", "default", "lan-2"]),
        Err(ArgsError::ExtraArgument("lan-2".into()))
    );
    assert_eq!(
        parse(&["wait-ready", "default", "--port", "8080"]),
        Err(ArgsError::ExtraArgument("--port".into()))
    );
    for cmd in ["Wait-Ready", "wait_ready", "--wait-ready"] {
        assert_eq!(
            parse(&[cmd, "default"]),
            Err(ArgsError::UnknownCommand(cmd.into())),
            "subcommand {cmd:?}"
        );
    }
}

/// The usage names the command: the design's package rule is that an old
/// manager answers `wait-ready` with its usage text, and an administrator
/// reads that text in the journal of a failed start.
#[test]
fn rs1_usage_text_names_wait_ready() {
    let cli = crate::strings::parse(include_str!("../../core/strings/cli.toml"));
    for key in ["manager-usage", "manager-unknown-command"] {
        let text = &cli[key];
        assert!(
            text.contains("pai-manager wait-ready <id>"),
            "{key}: {text:?}"
        );
    }
}

/// The design's two numbers, as the constants the command polls with: 2 s
/// between two reads, 10 min of patience, the unit's `TimeoutStartSec=`
/// (slice RS2) behind it.
#[test]
fn rs1_the_poll_reads_every_2_seconds_for_10_minutes() {
    assert_eq!(WAIT_READY_INTERVAL, std::time::Duration::from_secs(2));
    assert_eq!(WAIT_READY_DEADLINE, std::time::Duration::from_secs(600));
}

// The command polled with the two constants, not with copies of their
// seconds: the poll's own pace is pinned by the seam-driven runs below
// (`rs1_a_503_is_retried_until_the_200`, `rs1_the_deadline_is_a_failed_start`),
// and the journal line of a failed start by
// `rs1_run_with_no_mainpid_exits_non_zero_naming_the_instance`. The source
// text of the arm is not pinned: the RS1 review retired that grep.

/// A loopback listener that answers one request with `status` and closes:
/// the router's `/health` in its ready (200) and loading (503) answer.
fn rs1_health_listener(status: u16, body: &str) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
    let port = listener.local_addr().expect("the port").port();
    let body = body.to_string();
    std::thread::spawn(move || {
        let Ok((mut stream, _addr)) = listener.accept() else {
            return;
        };
        // Drain the request head, so the client is not left writing into a
        // socket nobody reads.
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            if std::io::Read::read(&mut stream, &mut byte).unwrap_or(0) == 0 {
                return;
            }
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let reason = if status == 200 {
            "OK"
        } else {
            "Service Unavailable"
        };
        let text = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let _ = std::io::Write::write_all(&mut stream, text.as_bytes());
        let _ = std::io::Write::flush(&mut stream);
    });
    port
}

/// The router's two answers, read off a real loopback listener: 200 is
/// ready, 503 is up and loading (the design's "Ready = the router answers
/// `GET /health` with 200").
#[test]
fn rs1_health_reads_the_routers_200_and_503() {
    for (status, body, want) in [
        (200, r#"{"status":"ok"}"#, Health::Ready),
        (503, r#"{"error":"loading"}"#, Health::Loading),
    ] {
        let port = rs1_health_listener(status, body);
        assert_eq!(
            health_of("127.0.0.1", port, std::time::Duration::from_secs(5)),
            want,
            "a {status} answer on the health port"
        );
    }
}

/// A port nobody listens on, the router not bound yet: no answer at all, so
/// the read is `Unreachable` and the poll retries it.
#[test]
fn rs1_health_calls_a_refused_port_unreachable() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
    let port = listener.local_addr().expect("the port").port();
    drop(listener);
    assert_eq!(
        health_of("127.0.0.1", port, std::time::Duration::from_secs(5)),
        Health::Unreachable,
        "a refused connection is no answer"
    );
}

/// The scripted `/health` and the virtual clock of one `wait-ready` run:
/// every sleep advances the clock, so the 2-second interval and the
/// 10-minute deadline are driven with no real wait.
#[cfg(target_os = "linux")]
#[derive(Clone)]
struct Rs1Poll {
    /// The pids whose `/proc` entry was read.
    pids: Vec<u32>,
    /// The `/proc` answers still to hand out; the last one is repeated once
    /// they run out (the launch's cmdline does not change after the exec).
    cmdlines: std::collections::VecDeque<Vec<u8>>,
    last_cmdline: Vec<u8>,
    /// The addresses `/health` was asked on, in the same order as `asked`.
    hosts: Vec<String>,
    /// The ports `/health` was asked on.
    asked: Vec<u16>,
    slept: Vec<std::time::Duration>,
    elapsed: std::time::Duration,
    answers: std::collections::VecDeque<Health>,
    last: Health,
    /// A poll that never gives up must fail the test, not hang it.
    runaway: std::time::Duration,
    /// How many times the restore helper was launched (9d-3).
    restores: u32,
    /// The number of `/health` asks made when each launch happened (9d-3).
    restore_asks: Vec<usize>,
}

/// One `wait-ready` run over a scripted `/health`, a clock that advances on
/// every sleep, and a `$MAINPID` whose cmdline is `bytes` (or unreadable,
/// when `fails`). The snapshot is the state the run left behind.
#[cfg(target_os = "linux")]
fn rs1_poll(
    mainpid: Option<&str>,
    bytes: Vec<u8>,
    fails: bool,
    answers: &[Health],
    last: Health,
    interval: std::time::Duration,
    deadline: std::time::Duration,
) -> (Result<(), ReadyFailure>, Rs1Poll) {
    rs1_poll_seq(
        mainpid,
        std::slice::from_ref(&bytes),
        fails,
        answers,
        last,
        interval,
        deadline,
    )
}

/// The same run, with a SEQUENCE of `/proc` answers: the unit is `Type=exec`,
/// so `ExecStartPost=` runs while the main process is still
/// `pai-manager run-instance <id>`, and the cmdline of a later read is the
/// engine's. The last entry is repeated once the sequence runs out.
#[cfg(target_os = "linux")]
fn rs1_poll_seq(
    mainpid: Option<&str>,
    cmdlines: &[Vec<u8>],
    fails: bool,
    answers: &[Health],
    last: Health,
    interval: std::time::Duration,
    deadline: std::time::Duration,
) -> (Result<(), ReadyFailure>, Rs1Poll) {
    rs1_poll_launch(
        mainpid,
        cmdlines,
        fails,
        answers,
        last,
        interval,
        deadline,
        Ok(()),
    )
}

/// [`rs1_poll_seq`] with the restore helper's launch answering `launch`: the
/// seam of `wait_ready` (9d-3), which records each call in the snapshot.
#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn rs1_poll_launch(
    mainpid: Option<&str>,
    cmdlines: &[Vec<u8>],
    fails: bool,
    answers: &[Health],
    last: Health,
    interval: std::time::Duration,
    deadline: std::time::Duration,
    launch: Result<(), String>,
) -> (Result<(), ReadyFailure>, Rs1Poll) {
    let (last_cmdline, queue) = match cmdlines.split_last() {
        Some((last, rest)) => (last.clone(), rest.to_vec()),
        None => (Vec::new(), Vec::new()),
    };
    let st = std::rc::Rc::new(std::cell::RefCell::new(Rs1Poll {
        pids: Vec::new(),
        cmdlines: queue.into(),
        last_cmdline,
        hosts: Vec::new(),
        asked: Vec::new(),
        slept: Vec::new(),
        elapsed: std::time::Duration::ZERO,
        answers: answers.iter().copied().collect(),
        last,
        runaway: deadline * 4,
        restores: 0,
        restore_asks: Vec::new(),
    }));
    let read = std::rc::Rc::clone(&st);
    let health = std::rc::Rc::clone(&st);
    let clock = std::rc::Rc::clone(&st);
    let sleep = std::rc::Rc::clone(&st);
    let restore = std::rc::Rc::clone(&st);
    let outcome = wait_ready(
        mainpid,
        move |pid| {
            let mut g = read.borrow_mut();
            g.pids.push(pid);
            if fails {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "the process is gone",
                ));
            }
            Ok(match g.cmdlines.pop_front() {
                Some(bytes) => bytes,
                None => g.last_cmdline.clone(),
            })
        },
        move || clock.borrow().elapsed,
        move |d| {
            let mut g = sleep.borrow_mut();
            g.slept.push(d);
            g.elapsed += d;
            assert!(
                g.elapsed <= g.runaway,
                "the poll ran to {:?} with a deadline of {deadline:?}: it never gives up",
                g.elapsed
            );
        },
        move |host, port| {
            let last = health.borrow().last;
            let mut g = health.borrow_mut();
            g.hosts.push(host.to_string());
            g.asked.push(port);
            g.answers.pop_front().unwrap_or(last)
        },
        |_pid, _port| true, // the rs1 pins model a launch whose main process owns its socket, so the poll's only question is the answer
        interval,
        deadline,
        move || {
            let mut g = restore.borrow_mut();
            g.restores += 1;
            let asks = g.asked.len();
            g.restore_asks.push(asks);
            launch.clone()
        },
    );
    let snapshot = st.borrow().clone();
    (outcome, snapshot)
}

/// The port of a launched instance, as `$MAINPID`'s cmdline names it: the
/// engine's own argv, argv[0] included (the poll tells the pre-exec cmdline
/// of the unit from the engine by it).
#[cfg(target_os = "linux")]
fn rs1_launched() -> Vec<u8> {
    cmdline(&[
        "llama-server",
        "--model",
        "/models/qwen.gguf",
        "--port",
        "8123",
    ])
}

/// The router answers 200 the first time it is asked: the start is ready,
/// the command exits 0, and it waits nothing at all.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_200_at_the_first_read_is_ready_at_once() {
    let (outcome, st) = rs1_poll(
        Some("4242"),
        rs1_launched(),
        false,
        &[Health::Ready],
        Health::Unreachable,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(outcome, Ok(()), "the router answered 200");
    assert_eq!(st.asked, vec![8123], "one read, on the port of the launch");
    assert_eq!(st.slept, Vec::new(), "ready at once: no sleep at all");
}

/// A 503 is the router up and still loading: the read is retried, and the
/// 200 that follows is the ready. One interval between two reads.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_503_is_retried_until_the_200() {
    let (outcome, st) = rs1_poll(
        Some("4242"),
        rs1_launched(),
        false,
        &[Health::Loading, Health::Loading, Health::Ready],
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(outcome, Ok(()), "a 503 is loading, not a failure");
    assert_eq!(
        st.asked,
        vec![8123, 8123, 8123],
        "the router is asked again after a 503"
    );
    assert_eq!(st.slept, vec![RS1_SEC2, RS1_SEC2], "2 s between two reads");
}

/// A refused port is the router not bound yet: retried like a 503, and the
/// 200 that follows is the ready.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_refused_port_is_retried_until_the_200() {
    let (outcome, st) = rs1_poll(
        Some("4242"),
        rs1_launched(),
        false,
        &[Health::Unreachable, Health::Ready],
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(
        outcome,
        Ok(()),
        "a refused port is the router not up yet, not a failure"
    );
    assert_eq!(
        st.asked,
        vec![8123, 8123],
        "the router is asked again after a refused port"
    );
    assert_eq!(st.slept, vec![RS1_SEC2], "2 s between two reads");
}

/// The router never answers 200: the command gives up at the deadline, so
/// systemd fails the start. Every wait is the interval, the last one does
/// not run past the deadline, and the failure counts the reads it made.
#[cfg(target_os = "linux")]
#[test]
fn rs1_the_deadline_is_a_failed_start() {
    let (outcome, st) = rs1_poll(
        Some("4242"),
        rs1_launched(),
        false,
        &[],
        Health::Loading,
        RS1_SEC2,
        RS1_MIN10,
    );
    let Err(failure) = outcome else {
        panic!("a router that never answers 200 is not ready: {outcome:?}");
    };
    let ReadyFailure::Deadline { attempts } = failure else {
        panic!("the router was read, so this is the deadline: {failure:?}");
    };
    assert!(
        st.slept.iter().all(|d| *d == RS1_SEC2),
        "every wait is the interval: {:?}",
        st.slept
    );
    let total: std::time::Duration = st.slept.iter().sum();
    assert!(
        total + RS1_SEC2 >= RS1_MIN10,
        "the poll gave up after {total:?} of a 10-minute deadline"
    );
    assert!(
        total <= RS1_MIN10 + RS1_SEC2,
        "the poll ran past its deadline: {total:?}"
    );
    assert!(
        st.asked.len() >= 2,
        "the router was read {} times",
        st.asked.len()
    );
    assert!(
        st.asked.iter().all(|p| *p == 8123),
        "every read is the port of the launch: {:?}",
        st.asked
    );
    assert_eq!(
        attempts as usize,
        st.asked.len(),
        "the failure counts the reads the poll made"
    );
}

/// (c) No `$MAINPID`, a `$MAINPID` that is not a number, a process that
/// cannot be read, a `--port` that names no listener: there is no port to
/// poll, so the command fails at once, naming the instance, and asks the
/// router nothing. A launch that leaves `--port` out is NOT here: it polls
/// the default port (`rs1_a_launch_with_no_port_polls_the_default_port`).
#[cfg(target_os = "linux")]
#[test]
fn rs1_no_mainpid_or_a_gone_pid_fails_early() {
    for (mainpid, bytes, fails, reads, why) in [
        (None, Vec::new(), false, 0, "systemd knows no main process"),
        (Some("abc"), Vec::new(), false, 0, "MAINPID is not a number"),
        (Some("4242"), Vec::new(), true, 1, "the process is gone"),
        (
            Some("4242"),
            cmdline(&["llama-server", "--port", "0"]),
            false,
            1,
            "--port 0 is no listener",
        ),
    ] {
        let (outcome, st) = rs1_poll(
            mainpid,
            bytes,
            fails,
            &[],
            Health::Ready,
            RS1_SEC2,
            RS1_MIN10,
        );
        let Err(failure) = outcome else {
            panic!("{why}: no port is not readiness: {outcome:?}");
        };
        assert_eq!(
            failure,
            ReadyFailure::NoPort,
            "{why}: a start that cannot be checked fails at once"
        );
        assert_eq!(st.pids.len(), reads, "{why}: the /proc reads");
        assert!(st.asked.is_empty(), "{why}: the router is asked nothing");
        assert!(st.slept.is_empty(), "{why}: the command fails at once");
    }
}

/// A `--port` the launch did not write in its space form: the two readings
/// of the design ("as `slot_save::slot_target` does", the space form only)
/// and of the engine (the last `--port` flag) disagree, so the pin is the
/// disjunction: no port at all and the router asked nothing, or every read
/// on the one port the launch could have meant. Never a made-up port.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_port_the_launch_did_not_name_polls_nothing_else() {
    for (args, only, why) in [
        (
            cmdline(&["llama-server", "--port=8123"]),
            crate::server_cfg::DEFAULT_PORT as u16,
            "the equals form is not the form the launch writes",
        ),
        (
            cmdline(&["llama-server", "--port", "8123", "--port"]),
            8123,
            "the last --port has no value",
        ),
    ] {
        let (outcome, st) = rs1_poll(
            Some("4242"),
            args,
            false,
            &[],
            Health::Loading,
            RS1_SEC2,
            RS1_MIN10,
        );
        match outcome {
            Err(ReadyFailure::NoPort) => {
                assert!(st.asked.is_empty(), "{why}: no port asks nothing");
                assert!(st.slept.is_empty(), "{why}: no port fails at once");
            }
            other => {
                assert!(!st.asked.is_empty(), "{why}: {other:?} with no read at all");
                assert!(
                    st.asked.iter().all(|p| *p == only),
                    "{why}: every read is {only}, got {:?}",
                    st.asked
                );
            }
        }
    }
}

/// (a) The unit is `Type=exec`: `ExecStartPost=` runs while the main process
/// is still `pai-manager run-instance <id>`, whose cmdline names no port.
/// The cmdline is read again on every round, so the poll moves to the
/// engine's port when the exec lands and the 200 there is the ready: exit 0.
/// The RS1 review (finding 1) moved the pre-exec half of this pin: that
/// cmdline asks NO port at all, so every read here is the engine's, and how
/// many rounds the exec takes is the coder's. The pre-exec read itself is
/// pinned by `rs1_a_200_on_the_default_port_before_the_exec_is_not_the_ready`.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_cmdline_sequence_that_becomes_the_launch_is_ready() {
    let (outcome, st) = rs1_poll_seq(
        Some("4242"),
        &[
            cmdline(&["pai-manager", "run-instance", "default"]),
            cmdline(&[
                "llama-server",
                "--models-preset",
                "/etc/llama.cpp/models.ini",
                "--host",
                "0.0.0.0",
                "--port",
                "8123",
            ]),
        ],
        false,
        &[Health::Unreachable, Health::Ready],
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(
        outcome,
        Ok(()),
        "the engine answers 200 on its port: a healthy instance is ready"
    );
    assert!(
        st.pids.len() >= 2 && st.pids.iter().all(|p| *p == 4242),
        "the cmdline is read again on every round: {:?}",
        st.pids
    );
    assert!(
        !st.asked.is_empty() && st.asked.iter().all(|p| *p == 8123),
        "the pre-exec cmdline names no port and is no engine, so it asks \
             nothing: every read is the engine's, got {:?}",
        st.asked
    );
    assert_eq!(
        st.asked.last(),
        Some(&8123),
        "the read that made the start ready is the engine's"
    );
    assert!(
        !st.hosts.is_empty() && st.hosts.iter().all(|h| h == "127.0.0.1"),
        "0.0.0.0 is bound everywhere, so the read goes to loopback: {:?}",
        st.hosts
    );
    assert!(
        !st.slept.is_empty() && st.slept.iter().all(|d| *d == RS1_SEC2),
        "2 s between two reads: {:?}",
        st.slept
    );
}

/// (RS1 review, finding 1) The pre-exec cmdline is not the engine, and the
/// engine's default port is the ENGINE's default: a listener answering 200
/// there (another instance, a foreign server) must not end the start. The
/// read of `pai-manager run-instance <id>` is counted not ready and retried,
/// and the engine's argv, named by its argv[0], is the first thing the poll
/// asks anything on.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_200_on_the_default_port_before_the_exec_is_not_the_ready() {
    let (outcome, st) = rs1_poll_seq(
        Some("4242"),
        &[
            cmdline(&["/usr/bin/pai-manager", "run-instance", "default"]),
            cmdline(&[
                "/usr/bin/llama-server",
                "--models-preset",
                "/etc/llama.cpp/models.ini",
                "--host",
                "0.0.0.0",
                "--port",
                "8123",
            ]),
        ],
        false,
        &[],
        // Every ask is answered 200: a listener sits on whatever port the
        // poll asks, and a 200 is what ends a start.
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(
        outcome,
        Ok(()),
        "the engine's 200 on its own port is the ready"
    );
    assert_eq!(
        st.asked,
        vec![8123],
        "the pre-exec cmdline asks nothing, the engine its own port: {:?} \
             (a 200 on the engine's default port, before the exec, is not this \
             instance being ready)",
        st.asked
    );
    assert_eq!(
        st.pids,
        vec![4242, 4242],
        "the pre-exec read is counted not ready and retried, not the ready"
    );
}

/// (b) The engine launched with no `--port` (`launch.rs` leaves it out when
/// the profile's `Port` is unset): the poll is retried until the injected
/// deadline and fails then, NOT at once. The port it asks is the default,
/// the launch named none. The pre-exec cmdline is not here: the RS1 review
/// (finding 1) took it out of the default-port rule, it is pinned by
/// `rs1_a_main_process_that_never_becomes_the_engine_is_retried_asking_nothing`.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_cmdline_that_never_names_a_port_is_retried_to_the_deadline() {
    let (outcome, st) = rs1_poll_seq(
        Some("4242"),
        &[cmdline(&[
            "llama-server",
            "--models-preset",
            "/etc/llama.cpp/models.ini",
            "--host",
            "0.0.0.0",
        ])],
        false,
        &[],
        Health::Unreachable,
        RS1_SEC2,
        RS1_MIN10,
    );
    let Err(failure) = outcome else {
        panic!("a router that never answers 200 is not ready: {outcome:?}");
    };
    let ReadyFailure::Deadline { attempts } = failure else {
        panic!(
            "a launch that names no port is polled on the default port, \
                 so the failure is the deadline, not the port: {failure:?}"
        );
    };
    assert!(
        st.pids.len() >= 2,
        "the cmdline is read again after every round: {} reads",
        st.pids.len()
    );
    assert!(
        st.asked.len() >= 2,
        "the router is read {} times, not given up at once",
        st.asked.len()
    );
    assert!(
        st.asked
            .iter()
            .all(|p| *p == crate::server_cfg::DEFAULT_PORT as u16),
        "no --port means the engine's default: {:?}",
        st.asked
    );
    assert!(
        st.hosts.iter().all(|h| h == "127.0.0.1"),
        "no --host is loopback: {:?}",
        st.hosts
    );
    let total: std::time::Duration = st.slept.iter().sum();
    assert!(
        st.slept.iter().all(|d| *d == RS1_SEC2),
        "every wait is the interval: {:?}",
        st.slept
    );
    assert!(
        total + RS1_SEC2 >= RS1_MIN10,
        "the poll gave up after {total:?} of a 10-minute deadline"
    );
    assert!(
        total <= RS1_MIN10 + RS1_SEC2,
        "the poll ran past its deadline: {total:?}"
    );
    assert_eq!(
        attempts as usize,
        st.asked.len(),
        "the failure counts the reads the poll made"
    );
}

/// (RS1 review, finding 1) The other half of the same rule: a main process
/// that never becomes the engine is a start still loading, not a start with
/// nothing to check. The poll is retried to the injected deadline, asking
/// nothing on the way: the engine's default port is no port to knock on
/// before the exec, where any listener answers 200.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_main_process_that_never_becomes_the_engine_is_retried_asking_nothing() {
    let (outcome, st) = rs1_poll_seq(
        Some("4242"),
        &[cmdline(&[
            "/usr/bin/pai-manager",
            "run-instance",
            "default",
        ])],
        false,
        &[],
        // A 200 answers whatever the poll asks: only the engine's own argv
        // may read it as the ready.
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
    );
    let Err(failure) = outcome else {
        panic!("a main process that is not the engine is not a ready instance: {outcome:?}");
    };
    let ReadyFailure::Deadline { .. } = failure else {
        panic!(
            "a pre-exec cmdline is counted not ready and retried, it names no \
                 port that cannot answer: {failure:?}"
        );
    };
    assert!(
        st.pids.len() >= 2,
        "the cmdline is read again after every round: {} reads",
        st.pids.len()
    );
    assert!(
        st.asked.is_empty(),
        "the pre-exec cmdline asks no port at all: {:?}",
        st.asked
    );
    let total: std::time::Duration = st.slept.iter().sum();
    assert!(
        st.slept.iter().all(|d| *d == RS1_SEC2),
        "every wait is the interval: {:?}",
        st.slept
    );
    assert!(
        total + RS1_SEC2 >= RS1_MIN10,
        "the poll gave up after {total:?} of a 10-minute deadline"
    );
    assert!(
        total <= RS1_MIN10 + RS1_SEC2,
        "the poll ran past its deadline: {total:?}"
    );
}

/// (d) A launch with no `--port` (`launch.rs` leaves it out when the
/// profile's `Port` is unset, and the engine applies its own default): the
/// poll asks `server_cfg::DEFAULT_PORT`, as `slot_save::slot_target` reads
/// it, not "no port".
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_launch_with_no_port_polls_the_default_port() {
    // The fixture carries `--slot-save-path`: `slot_save::slot_target` answers
    // None for an argv without it (snapshots off), and the cross-check below
    // compares the two readers of the SAME launch.
    let args = cmdline(&[
        "llama-server",
        "--models-preset",
        "/etc/llama.cpp/models.ini",
        "--host",
        "0.0.0.0",
        "--slot-save-path",
        "/var/lib/private-ai/state/default",
    ]);
    let (outcome, st) = rs1_poll(
        Some("4242"),
        args.clone(),
        false,
        &[Health::Ready],
        Health::Unreachable,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(
        outcome,
        Ok(()),
        "a launch with no --port is polled on the engine's default"
    );
    assert_eq!(
        st.asked,
        vec![crate::server_cfg::DEFAULT_PORT as u16],
        "the default port, not no port"
    );
    assert_eq!(st.slept, Vec::new(), "ready at once: no sleep at all");
    // The same reading as the snapshot machinery, which asks the same port
    // of the same launch.
    let argv: Vec<String> = String::from_utf8_lossy(&args)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    assert_eq!(
        pai_core::slot_save::slot_target(&argv).map(|(ep, _)| ep.port),
        Some(st.asked[0]),
        "the readiness and the save ask the same port of the same launch"
    );
}

/// (e) A launch bound to one LAN address does not answer on `127.0.0.1`: the
/// poll asks the address of `--host`.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_launch_on_a_lan_address_polls_that_address() {
    let (outcome, st) = rs1_poll(
        Some("4242"),
        cmdline(&[
            "llama-server",
            "--models-preset",
            "/etc/llama.cpp/models.ini",
            "--host",
            "192.168.50.210",
            "--port",
            "8123",
        ]),
        false,
        &[Health::Ready],
        Health::Unreachable,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(outcome, Ok(()), "the router answers on its own address");
    assert_eq!(
        st.hosts,
        vec!["192.168.50.210".to_string()],
        "the read goes to the address the engine bound"
    );
    assert_eq!(st.asked, vec![8123], "on the port of the launch");
}

/// (e) An address bound everywhere is not a destination: `0.0.0.0` and `::`
/// are polled on loopback, the address that reaches every binding.
#[cfg(target_os = "linux")]
#[test]
fn rs1_a_launch_bound_to_every_address_polls_loopback() {
    for host in ["0.0.0.0", "::"] {
        let (outcome, st) = rs1_poll(
            Some("4242"),
            cmdline(&[
                "llama-server",
                "--models-preset",
                "/etc/llama.cpp/models.ini",
                "--host",
                host,
            ]),
            false,
            &[Health::Ready],
            Health::Unreachable,
            RS1_SEC2,
            RS1_MIN10,
        );
        assert_eq!(outcome, Ok(()), "--host {host} answers on loopback");
        assert_eq!(
            st.hosts,
            vec!["127.0.0.1".to_string()],
            "--host {host} is no destination"
        );
    }
}

/// The host's own routed address: the primary source of the default route,
/// picked with no packet sent (a UDP "connect" only chooses the route).
/// `None` on a machine that cannot show the LAN pin: no route, no address,
/// loopback only.
#[cfg(target_os = "linux")]
fn rs1_lan_address() -> Option<std::net::IpAddr> {
    let probe = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    probe.connect("192.0.2.1:80").ok()?;
    let ip = probe.local_addr().ok()?.ip();
    (!ip.is_loopback()).then_some(ip)
}

/// (e) The address reaches a real listener: a router bound to the host's own
/// LAN address answers 200 to a read on that address, and nothing on
/// loopback. A machine with no routed address, CI among them, cannot show
/// this: the test skips and says why, it does not fail.
#[cfg(target_os = "linux")]
#[test]
fn rs1_health_answers_on_the_lan_address_it_is_asked() {
    let Some(ip) = rs1_lan_address() else {
        eprintln!("skipped: this host has no routed address to pin (no route, or loopback only)");
        return;
    };
    // The listener sits on that address alone. A bind that fails (the
    // address went away, the kernel refuses it) is the same skip.
    let Ok(listener) = std::net::TcpListener::bind((ip, 0)) else {
        eprintln!("skipped: cannot bind a listener on {ip}");
        return;
    };
    let port = listener.local_addr().expect("the port").port();
    std::thread::spawn(move || {
        let Ok((mut stream, _addr)) = listener.accept() else {
            return;
        };
        // Drain the request head, as `rs1_health_listener` does: a socket
        // closed while the client is still writing is RST, and the answer in
        // the kernel's buffer is lost with it.
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            if std::io::Read::read(&mut stream, &mut byte).unwrap_or(0) == 0 {
                return;
            }
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let _ = std::io::Write::write_all(
            &mut stream,
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
        );
        let _ = std::io::Write::flush(&mut stream);
    });
    let addr = ip.to_string();
    assert_eq!(
        health_of(&addr, port, std::time::Duration::from_secs(5)),
        Health::Ready,
        "a router bound to {addr} answers a read on {addr}"
    );
}

/// A bad id is refused at once: the readiness of an instance that cannot
/// exist is not worth 10 minutes of the start job. The sentence is the
/// crate's own for an id that is no file name.
#[test]
fn rs1_run_refuses_a_bad_id() {
    let long = "a".repeat(33);
    for id in ["", "Bad Id!", "-x", long.as_str()] {
        let failure = run(&["wait-ready".into(), id.into()]).expect_err("a bad id is no instance");
        assert_ne!(failure.0, 0, "id {id:?} is a failed start");
        assert_eq!(
            failure.1,
            crate::strings::fill("manager-invalid-id", &[&id.to_string()]),
            "id {id:?}"
        );
    }
}

/// The unit's `ExecStartPost=` with no `$MAINPID` in the environment: the
/// command fails at once, naming the instance, asking for nothing. A plain
/// unit test: the crate's e2e owns the process-wide data root, so this path
/// touches no `paths::`, and `MAINPID` is set by systemd for a unit's
/// commands, never in a test process.
#[cfg(target_os = "linux")]
#[test]
fn rs1_run_with_no_mainpid_exits_non_zero_naming_the_instance() {
    assert!(
        std::env::var_os("MAINPID").is_none(),
        "MAINPID is set in this environment: the unset case cannot be pinned here"
    );
    let failure = run(&["wait-ready".into(), "default".into()])
        .expect_err("no main process means no port to poll");
    assert_ne!(
        failure.0, 0,
        "a start whose readiness cannot be checked fails"
    );
    assert!(
        failure.1.contains("default"),
        "the journal line names the instance: {}",
        failure.1
    );
    assert!(
        !failure.1.starts_with("manager-"),
        "a strings key, not its text: {}",
        failure.1
    );
}

/// V3c: the readiness poll dials the launch's `--host` through `dial_host`: a
/// bind-everywhere or comma list dials loopback, a named address is kept.
#[cfg(target_os = "linux")]
#[test]
fn v3c_launch_target_maps_the_host_through_dial_host() {
    let engine = crate::paths::binary_name("llama-server");
    let engine_at = |host: &str| {
        let argv = vec![
            engine.clone(),
            "--host".to_string(),
            host.to_string(),
            "--port".to_string(),
            "8123".to_string(),
        ];
        match launch_target(&argv) {
            LaunchTarget::Engine(h, p) => (h, p),
            _ => panic!("the engine's launch names its endpoint"),
        }
    };
    assert_eq!(
        engine_at("192.168.1.20"),
        ("192.168.1.20".to_string(), 8123)
    );
    assert_eq!(
        engine_at("0.0.0.0,127.0.0.1"),
        ("127.0.0.1".to_string(), 8123)
    );
    assert_eq!(engine_at("*"), ("127.0.0.1".to_string(), 8123));
    assert_eq!(engine_at("::"), ("127.0.0.1".to_string(), 8123));
    assert_eq!(engine_at("localhost"), ("127.0.0.1".to_string(), 8123));
}

/// V3c: the stop's save dials the launch's `--host`, not loopback: an engine
/// bound to 127.0.0.2 gets its snapshots from that address, where the stub
/// listens only.
#[cfg(target_os = "linux")]
#[test]
fn v3c_the_stop_save_dials_the_launch_host() {
    let listener = std::net::TcpListener::bind(("127.0.0.2", 0)).expect("bind 127.0.0.2");
    let port = listener.local_addr().expect("addr").port();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 2048];
            let n = std::io::Read::read(&mut s, &mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            log.lock()
                .unwrap()
                .push(head.lines().next().unwrap_or("").to_string());
            let _ = std::io::Write::write_all(
                &mut s,
                b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"data\":[]}",
            );
        }
    });
    let dir = tempfile::tempdir().expect("tempdir");
    let port_text = port.to_string();
    let dir_text = dir.path().display().to_string();
    let r = reader(
        cmdline(&[
            "--host",
            "127.0.0.2",
            "--port",
            &port_text,
            "--slot-save-path",
            &dir_text,
        ]),
        false,
    );
    let (ep, folder) = save_slots_target(Some("4242"), |pid| r.answers(pid))
        .expect("a launch with a save path has a target");
    let (_done, errors) =
        pai_core::slot_save::save_all(ep, &folder, pai_core::slot_save::SAVE_BUDGET);
    assert!(errors.is_empty(), "{errors:?}");
    let calls = seen.lock().unwrap().clone();
    assert!(
        calls.iter().any(|l| l == "GET /models HTTP/1.1"),
        "the stop's save did not dial the launch host 127.0.0.2: {calls:?}"
    );
}

// ── Slice 9d-3: `pai-manager restore-slots <id>` and its launch by `wait-ready` ──
// ARCHITECTURE.md "The restore at the instance's start", "Who runs it, Linux".

/// `restore-slots <id>` is the helper `wait-ready` starts: the same instance
/// the unit started, its argv read through `$MAINPID`, never from the command.
#[test]
fn s9d3_parse_args_reads_restore_slots() {
    assert_eq!(
        parse(&["restore-slots", "default"]),
        Ok(ManagerCommand::RestoreSlots("default".into()))
    );
    assert_eq!(
        parse(&["restore-slots", "lan-2"]),
        Ok(ManagerCommand::RestoreSlots("lan-2".into()))
    );
}

/// The id is the unit's `%i`, so a `restore-slots` on its own names no
/// instance and restores nothing.
#[test]
fn s9d3_parse_args_refuses_restore_slots_without_id() {
    assert_eq!(parse(&["restore-slots"]), Err(ArgsError::MissingId));
}

/// The id is taken as `save-slots` takes it: parsed as given, never read at
/// parse (the target is the launch's argv). ASSUMED: the brief said "refuses
/// bad ids like save-slots", but `save-slots` does not refuse a bad id at
/// parse, so this pins that behaviour; the coordinator decides.
#[test]
fn s9d3_parse_args_takes_a_bad_restore_id_as_save_slots_does() {
    assert_eq!(
        parse(&["restore-slots", "Bad Id!"]),
        Ok(ManagerCommand::RestoreSlots("Bad Id!".into()))
    );
    assert_eq!(
        parse(&["save-slots", "Bad Id!"]),
        Ok(ManagerCommand::SaveSlots("Bad Id!".into()))
    );
}

/// One instance per call: a port or a folder on the command line would be a
/// target the unit did not launch.
#[test]
fn s9d3_parse_args_refuses_restore_slots_with_extra_arguments() {
    assert_eq!(
        parse(&["restore-slots", "default", "lan-2"]),
        Err(ArgsError::ExtraArgument("lan-2".into()))
    );
    assert_eq!(
        parse(&["restore-slots", "default", "--slot-save-path", "/x"]),
        Err(ArgsError::ExtraArgument("--slot-save-path".into()))
    );
}

/// Off Linux the command refuses, as `save-slots` does: it is the Linux
/// unit's helper and there is no `wait-ready` to start it on Windows.
#[cfg(not(target_os = "linux"))]
#[test]
fn s9d3_restore_slots_is_refused_off_linux() {
    let failure = run(&["restore-slots".into(), "default".into()])
        .expect_err("restore-slots is a Linux command");
    assert_ne!(failure.0, 0, "a refused command fails");
    assert!(
        !failure.1.starts_with("manager-"),
        "a strings key, not its text: {}",
        failure.1
    );
}

/// The budget is the design's 900 s, one deadline for the whole run, loads
/// included.
#[test]
fn s9d3_the_restore_budget_is_900_seconds() {
    assert_eq!(RESTORE_BUDGET, std::time::Duration::from_secs(900));
}

/// `restore-slots` with no `$MAINPID`: the run answers 0 asking for nothing,
/// as `save-slots` does, so a start is never failed by its helper.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_restore_slots_with_no_mainpid_exits_zero_asking_nothing() {
    assert!(
        std::env::var_os("MAINPID").is_none(),
        "MAINPID is set in this environment: the unset case cannot be pinned here"
    );
    assert_eq!(
        run(&["restore-slots".into(), "default".into()]),
        Ok(0),
        "no main process is not a failure, the helper ends"
    );
}

/// A launch with no `--slot-save-path` has no snapshots to restore: the helper
/// exits 0 and asks its router nothing, not even a read of `GET /models`.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_restore_slots_with_no_slot_save_path_asks_nothing() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
    listener
        .set_nonblocking(true)
        .expect("a nonblocking listener");
    let port = listener.local_addr().expect("the port").port();
    let launch = cmdline(&["llama-server", "--port", &port.to_string()]);
    let code = restore_slots(Some("4242"), |_| Ok(launch.clone()));
    assert_eq!(code, 0, "no snapshots to restore is not a failure");
    assert_eq!(
        listener.accept().err().map(|e| e.kind()),
        Some(std::io::ErrorKind::WouldBlock),
        "the helper connected to the router of a launch with no snapshots"
    );
}

/// A router that refuses the connection is one line, not a failed start: the
/// helper exits 0 and the dump stays for the next start.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_restore_slots_with_an_unreachable_router_exits_zero() {
    // A port nobody listens on: bind it, then let the listener go.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind a loopback port")
        .local_addr()
        .expect("the port")
        .port();
    let launch = cmdline(&[
        "llama-server",
        "--port",
        &port.to_string(),
        "--slot-save-path",
        "/nonexistent/pai-9d3",
    ]);
    assert_eq!(
        restore_slots(Some("4242"), |_| Ok(launch.clone())),
        0,
        "an unreachable router is one line, not a failure"
    );
}

/// The helper is `pai-manager restore-slots <id>`, run as this binary.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_restore_helper_runs_restore_slots_with_the_id() {
    let cmd = restore_helper_command("default");
    assert_eq!(
        cmd.get_program(),
        std::env::current_exe().expect("this binary").as_os_str(),
        "the helper is this binary"
    );
    assert_eq!(
        cmd.get_args().collect::<Vec<_>>(),
        vec![
            std::ffi::OsStr::new("restore-slots"),
            std::ffi::OsStr::new("default")
        ],
    );
}

/// The helper inherits `$MAINPID` from the start, the only way it finds the
/// launch: the command sets it to nothing and removes nothing. Its stdin is
/// null (`Stdio::null`), which a `Command` cannot show, so that is not pinned.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_restore_helper_inherits_mainpid() {
    let cmd = restore_helper_command("default");
    assert!(
        !cmd.get_envs().any(|(key, _)| key == "MAINPID"),
        "MAINPID is inherited, not set or removed by the helper's command"
    );
}

/// A 200 of a launch that carried `--slot-save-path` launches the helper once.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_ready_with_a_slot_save_path_launches_the_helper_once() {
    let launch = cmdline(&[
        "llama-server",
        "--model",
        "/models/qwen.gguf",
        "--port",
        "8123",
        "--slot-save-path",
        "/state/default",
    ]);
    let (outcome, st) = rs1_poll_seq(
        Some("4242"),
        std::slice::from_ref(&launch),
        false,
        &[Health::Ready],
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(outcome, Ok(()), "the router answered 200");
    assert_eq!(st.restores, 1, "one helper for one ready start");
}

/// The helper starts after the 200, not during the 503s: the launch is
/// counted at the third ask, the one that answered ready.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_the_helper_starts_at_the_200_not_during_the_503s() {
    let launch = cmdline(&[
        "llama-server",
        "--port",
        "8123",
        "--slot-save-path",
        "/state/default",
    ]);
    let (outcome, st) = rs1_poll_launch(
        Some("4242"),
        std::slice::from_ref(&launch),
        false,
        &[Health::Loading, Health::Loading, Health::Ready],
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
        Ok(()),
    );
    assert_eq!(outcome, Ok(()));
    assert_eq!(st.restores, 1);
    assert_eq!(st.restore_asks, vec![3], "launched after the third ask");
}

/// `wait-ready` does not wait for the helper: the 200 ends the command with no
/// sleep after it, whatever the helper does.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_the_helper_is_not_waited_for() {
    let launch = cmdline(&[
        "llama-server",
        "--port",
        "8123",
        "--slot-save-path",
        "/state/default",
    ]);
    let (outcome, st) = rs1_poll_seq(
        Some("4242"),
        std::slice::from_ref(&launch),
        false,
        &[Health::Ready],
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(outcome, Ok(()));
    assert_eq!(st.slept, Vec::new(), "no sleep waits for the helper");
}

/// A launch with no `--slot-save-path` launches nothing on its 200: the start
/// is ready and the helper is not run.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_ready_with_no_slot_save_path_launches_nothing() {
    let (outcome, st) = rs1_poll(
        Some("4242"),
        rs1_launched(),
        false,
        &[Health::Ready],
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
    );
    assert_eq!(outcome, Ok(()), "the router answered 200");
    assert_eq!(st.restores, 0, "no snapshots, no helper");
}

/// The deadline of a start that never answers 200 is still the failure it was,
/// and no helper runs for it.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_a_deadline_launches_nothing_and_keeps_its_failure() {
    let launch = cmdline(&[
        "llama-server",
        "--port",
        "8123",
        "--slot-save-path",
        "/state/default",
    ]);
    let (outcome, st) = rs1_poll_launch(
        Some("4242"),
        std::slice::from_ref(&launch),
        false,
        &[],
        Health::Loading,
        RS1_SEC2,
        RS1_MIN10,
        Ok(()),
    );
    assert!(
        matches!(outcome, Err(ReadyFailure::Deadline { .. })),
        "the deadline is still the failure: {outcome:?}"
    );
    assert_eq!(
        st.restores, 0,
        "a start that never answered 200 has no helper"
    );
}

/// A helper that fails to start is no failure of the start: `wait-ready` still
/// exits as its readiness said.
#[cfg(target_os = "linux")]
#[test]
fn s9d3_a_failed_helper_launch_does_not_change_the_exit() {
    let launch = cmdline(&[
        "llama-server",
        "--port",
        "8123",
        "--slot-save-path",
        "/state/default",
    ]);
    let (outcome, st) = rs1_poll_launch(
        Some("4242"),
        std::slice::from_ref(&launch),
        false,
        &[Health::Ready],
        Health::Ready,
        RS1_SEC2,
        RS1_MIN10,
        Err("the helper did not start".into()),
    );
    assert_eq!(
        outcome,
        Ok(()),
        "the start is ready whatever the helper did"
    );
    assert_eq!(st.restores, 1, "the launch was tried once");
}

// ── Slice 9d-4: the Windows restore wait and the journal line writer ──

/// What one run of the Windows restore wait did.
struct WaitTrace {
    outcome: RestoreWait,
    probes: usize,
    sleeps: Vec<std::time::Duration>,
    restores: Vec<std::time::Duration>,
    elapsed: std::time::Duration,
}

/// Runs `restore_when_ready` on a fake clock: `sleep` moves the clock on, so
/// the ten minutes take no real time. The health answers 200 from probe
/// `ready_at` on (never, when `None`); the child counts as ended once
/// `child_ends_at` probes have run (never, when `None`).
fn wait_for_restore(ready_at: Option<usize>, child_ends_at: Option<usize>) -> WaitTrace {
    use std::cell::{Cell, RefCell};
    let now = Cell::new(std::time::Duration::ZERO);
    let probes = Cell::new(0usize);
    let sleeps = RefCell::new(Vec::new());
    let restores = RefCell::new(Vec::new());
    let outcome = restore_when_ready(
        &mut || {
            let n = probes.get();
            probes.set(n + 1);
            ready_at.is_some_and(|r| n >= r)
        },
        &mut || child_ends_at.is_some_and(|c| probes.get() >= c),
        &mut |d| {
            sleeps.borrow_mut().push(d);
            now.set(now.get() + d);
        },
        &mut || now.get(),
        &mut |budget| restores.borrow_mut().push(budget),
    );
    WaitTrace {
        outcome,
        probes: probes.get(),
        sleeps: sleeps.into_inner(),
        restores: restores.into_inner(),
        elapsed: now.get(),
    }
}

/// A 200 restores the snapshots, once, with the restore budget the Linux
/// helper also runs under (`RESTORE_BUDGET`).
#[test]
fn s9d4_restore_wait_restores_once_with_the_restore_budget() {
    let trace = wait_for_restore(Some(2), None);
    assert_eq!(trace.outcome, RestoreWait::Restored);
    assert_eq!(trace.restores, vec![RESTORE_BUDGET]);
}

/// Once the 200 came the health is not asked again: the restore is the last
/// thing the thread does with the router.
#[test]
fn s9d4_restore_wait_stops_probing_after_the_200() {
    let trace = wait_for_restore(Some(2), None);
    assert_eq!(trace.probes, 3, "probes 0, 1 (not ready) and 2 (the 200)");
}

/// The poll is every two seconds, the design's `WAIT_READY_INTERVAL`.
#[test]
fn s9d4_restore_wait_probes_every_two_seconds() {
    let trace = wait_for_restore(None, None);
    assert!(!trace.sleeps.is_empty(), "a router never ready is polled");
    assert!(
        trace.sleeps.iter().all(|d| *d == WAIT_READY_INTERVAL),
        "every pause is the poll interval: {:?}",
        trace.sleeps
    );
}

/// No 200 within ten minutes: the wait ends at the deadline, restores nothing
/// and never sleeps past it.
#[test]
fn s9d4_restore_wait_gives_up_at_the_deadline_without_restoring() {
    let trace = wait_for_restore(None, None);
    assert_eq!(trace.outcome, RestoreWait::Deadline);
    assert!(
        trace.restores.is_empty(),
        "nothing restored at the deadline"
    );
    assert_eq!(trace.elapsed, WAIT_READY_DEADLINE);
}

/// A child that ends before the 200 ends the wait at once, silently: no
/// restore. The child is checked at the top of each round, so after the third
/// probe the fourth round sees it end before it probes again: three probes,
/// one sleep after each of them.
#[test]
fn s9d4_restore_wait_ends_when_the_child_ends() {
    let trace = wait_for_restore(None, Some(3));
    assert_eq!(trace.outcome, RestoreWait::ChildEnded);
    assert!(
        trace.restores.is_empty(),
        "no restore for a child that ended"
    );
    assert_eq!(trace.probes, 3, "no probe once the child is seen ended");
    assert_eq!(trace.sleeps.len(), 3, "one sleep after each probe");
}

/// The child is checked BEFORE the health probe of each round: a dead child's
/// port may be answered by another program, which must not be probed, let
/// alone restored into. Both true: ChildEnded, no probe, no restore.
#[test]
fn s9d4_restore_wait_checks_the_child_before_the_health() {
    let trace = wait_for_restore(Some(0), Some(0));
    assert_eq!(trace.outcome, RestoreWait::ChildEnded);
    assert_eq!(trace.probes, 0, "the health is not asked of a dead child");
    assert!(trace.restores.is_empty(), "nothing restored");
}

/// A sink that fails every write, as the journal of a closed stream does.
struct ClosedWriter;

impl std::io::Write for ClosedWriter {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

/// A closed stderr or stdout must not panic the helper: `eprintln!` would,
/// the line writer answers nothing and the run goes on.
#[test]
fn s9d4_a_failing_line_writer_is_ignored() {
    write_line(&mut ClosedWriter, "restored x");
}

/// A line goes out whole, with its newline.
#[test]
fn s9d4_the_line_writer_writes_the_line_with_a_newline() {
    let mut out: Vec<u8> = Vec::new();
    write_line(&mut out, "restored x");
    assert_eq!(out, b"restored x\n");
}

/// The lines `restore-slots` and `wait-ready` print go through the writer:
/// no `println!` or `eprintln!` left in either body (text pin, the code half
/// only).
#[test]
fn s9d4_restore_slots_prints_through_the_line_writer() {
    let code = include_str!("manager.rs")
        .split("\n#[cfg(test)]")
        .next()
        .unwrap_or_default();
    let body = code
        .split("pub fn restore_slots<")
        .nth(1)
        .and_then(|rest| rest.split("\n}\n").next())
        .expect("restore_slots in manager.rs");
    assert!(
        !body.contains("println!("),
        "restore-slots prints with a macro that panics on a closed stream: {body}"
    );
    assert!(body.contains("write_line("), "restore-slots: {body}");
}

/// Same for `wait-ready`'s launch failure line.
#[test]
fn s9d4_wait_ready_prints_through_the_line_writer() {
    let code = include_str!("manager.rs")
        .split("\n#[cfg(test)]")
        .next()
        .unwrap_or_default();
    let body = code
        .split("pub fn wait_ready<")
        .nth(1)
        .and_then(|rest| rest.split("\n}\n").next())
        .expect("wait_ready in manager.rs");
    assert!(
        !body.contains("println!("),
        "wait-ready prints with a macro that panics on a closed stream: {body}"
    );
    assert!(body.contains("write_line("), "wait-ready: {body}");
}

// ── S6: `run-instance strata <id>` and the Strata readiness ──────────────
// ARCHITECTURE.md "Strata as the second engine", (3): the unit's `ExecStart=` names the engine,
// and `wait-ready` asks `GET /health` of a Strata instance, ready only for `loaded: true`.

/// S6.9: `run-instance strata <id>` takes the engine before the id; the engine is not the id.
#[test]
fn s6_9_run_instance_takes_the_engine_before_the_id() {
    assert_eq!(
        parse(&["run-instance", "strata", "default"]),
        Ok(ManagerCommand::RunStrata("default".into()))
    );
}

/// A loopback listener answering its one connection with `response`; returns its port.
#[cfg(test)]
fn s6_serve_once(response: String) -> u16 {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback listener");
    let port = listener.local_addr().expect("its address").port();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    port
}

/// The HTTP answer of a `/health` with `body`, status 200.
#[cfg(test)]
fn s6_health_answer(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// S6.10: a Strata `/health` answering 200 with `loaded: true` is `Ready`.
#[test]
fn s6_10_a_loaded_strata_health_is_ready() {
    let port = s6_serve_once(s6_health_answer(r#"{"status":"ok","loaded":true}"#));
    let got = strata_health_of("127.0.0.1", port, std::time::Duration::from_secs(5));
    assert_eq!(got, Health::Ready);
}

/// S6.11: a Strata `/health` answering 200 with `loaded: false` is still `Loading`, not `Ready`.
#[test]
fn s6_11_an_unloaded_strata_health_is_loading() {
    let port = s6_serve_once(s6_health_answer(r#"{"status":"ok","loaded":false}"#));
    let got = strata_health_of("127.0.0.1", port, std::time::Duration::from_secs(5));
    assert_eq!(got, Health::Loading);
}

/// S6.14 (guard, green today): `run-instance` with a word that names no engine and an id is refused.
#[test]
fn s6_14_guard_an_unknown_engine_word_is_refused() {
    assert!(parse(&["run-instance", "vllm", "default"]).is_err());
}

/// S6.15: a Strata `/health` answering 503 (not up) is `Loading`.
#[test]
fn s6_15_a_strata_503_is_loading() {
    let body = r#"{"status":"starting","loaded":false}"#;
    let answer = format!(
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let port = s6_serve_once(answer);
    let got = strata_health_of("127.0.0.1", port, std::time::Duration::from_secs(5));
    assert_eq!(got, Health::Loading);
}

/// S6.16: no answer at all (the port refuses) is `Unreachable`.
#[test]
fn s6_16_no_strata_answer_is_unreachable() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("a loopback listener")
        .local_addr()
        .expect("its address")
        .port();
    let got = strata_health_of("127.0.0.1", port, std::time::Duration::from_secs(5));
    assert_eq!(got, Health::Unreachable);
}

/// S6.19: a launch whose argv is Strata's python process (`strata.py serve ...`, the exec chain of
/// `bin/strata`) is asked at its own `--host` and `--port`.
#[cfg(target_os = "linux")]
#[test]
fn s6_19_strata_argv_gives_its_host_and_port() {
    let args: Vec<String> = [
        "/usr/bin/python3",
        "/opt/strata-hip/terminal/current/strata.py",
        "serve",
        "--profile",
        "/run/strata-default/run@default.json",
        "--host",
        "127.0.0.1",
        "--port",
        "23620",
        "--offline",
        "--shutdown-timeout",
        "30",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert!(
        matches!(launch_target(&args), LaunchTarget::Engine(host, port) if host == "127.0.0.1" && port == 23620),
        "S6: a strata.py serve argv gives its host and port"
    );
}

/// The argv of a Strata process: `python3 <file> <args>`, as `bin/strata` execs it.
#[cfg(target_os = "linux")]
fn s6_strata_argv(file: &str, args: &[&str]) -> Vec<String> {
    let mut argv = vec!["/usr/bin/python3".to_string(), file.to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    argv
}

/// S6.21 (guard, green today): a Strata process that is not `serve` is not the engine.
#[cfg(target_os = "linux")]
#[test]
fn s6_21_guard_a_strata_argv_that_is_not_serve_is_not_the_engine() {
    let argv = s6_strata_argv("/opt/strata-hip/terminal/current/strata.py", &["status"]);
    assert!(matches!(launch_target(&argv), LaunchTarget::NotEngine));
}

/// S6.22 (guard, green today): a file that only ends in `strata.py` is not Strata's process.
#[cfg(target_os = "linux")]
#[test]
fn s6_22_guard_a_file_named_xstrata_is_not_strata() {
    let argv = s6_strata_argv(
        "/opt/x/xstrata.py",
        &["serve", "--host", "127.0.0.1", "--port", "23620"],
    );
    assert!(matches!(launch_target(&argv), LaunchTarget::NotEngine));
}

/// S6.23: a Strata `serve` argv with no `--port` names no port: `NoPort`, not llama's default.
#[cfg(target_os = "linux")]
#[test]
fn s6_23_strata_serve_without_a_port_is_no_port() {
    let argv = s6_strata_argv(
        "/opt/strata-hip/terminal/current/strata.py",
        &["serve", "--host", "127.0.0.1"],
    );
    assert!(matches!(launch_target(&argv), LaunchTarget::NoPort));
}

/// S6.24: a Strata `serve` argv with `--port 0` is a port that is no listener: `NoPort`.
#[cfg(target_os = "linux")]
#[test]
fn s6_24_strata_serve_on_port_zero_is_no_port() {
    let argv = s6_strata_argv(
        "/opt/strata-hip/terminal/current/strata.py",
        &["serve", "--host", "127.0.0.1", "--port", "0"],
    );
    assert!(matches!(launch_target(&argv), LaunchTarget::NoPort));
}

/// S6.25: `run-instance strata` with no id is `MissingId`.
#[test]
fn s6_25_run_instance_strata_with_no_id_is_missing_id() {
    assert_eq!(
        parse(&["run-instance", "strata"]),
        Err(ArgsError::MissingId)
    );
}

/// S6.26: `run-instance strata <id> <extra>` is `ExtraArgument` naming the extra word.
#[test]
fn s6_26_run_instance_strata_with_an_extra_argument_is_refused() {
    assert_eq!(
        parse(&["run-instance", "strata", "default", "extra"]),
        Err(ArgsError::ExtraArgument("extra".into()))
    );
}

// ── Strata on Windows (S10b): the backend's marker ───────────────────

fn s10b_file(root: &std::path::Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    std::fs::write(path, "").expect("file");
}

fn s10b_backends(install: &std::path::Path) -> Vec<String> {
    strata_installed_backends_for(pai_core::strata_cfg::Layout::Windows, install)
}

/// A Linux marker, an engine alone, a folder in the python's place and a per-user upstream tree
/// (`terminal\current` and `components` at the root) are no backend.
#[test]
fn s10b_30_nothing_but_the_private_python_marks_a_windows_backend() {
    let root = tempfile::tempdir().expect("temp dir");
    let install = root.path();
    s10b_file(install, "linux/bin/strata");
    s10b_file(install, "engineonly/engine/strata.exe");
    std::fs::create_dir_all(install.join("folder/terminal/current/python/python.exe"))
        .expect("folder");
    s10b_file(install, "terminal/current/python/python.exe");
    s10b_file(install, "components/strata.exe");
    assert_eq!(s10b_backends(install), Vec::<String>::new());
    assert_eq!(s10b_backends(&install.join("absent")), Vec::<String>::new());
}

#[test]
fn s10b_31_a_backend_with_its_private_python_is_installed() {
    let root = tempfile::tempdir().expect("temp dir");
    s10b_file(root.path(), "hip/terminal/current/python/python.exe");
    s10b_file(root.path(), "cuda/terminal/current/python/python.exe");
    assert_eq!(s10b_backends(root.path()), ["cuda", "hip"]);
}

/// KF3: the uninstall's verb opens one folder of its own choosing, so it takes
/// no argument.
#[test]
fn kf3_parse_args_reads_open_strata_state_and_refuses_an_argument() {
    assert_eq!(
        parse(&["open-strata-state"]),
        Ok(ManagerCommand::OpenStrataState)
    );
    for arg in [r"C:\Windows", "--help", "default"] {
        assert_eq!(
            parse(&["open-strata-state", arg]),
            Err(ArgsError::ExtraArgument(arg.into())),
        );
    }
}

#[test]
fn kf3_no_state_folder_is_a_success_that_opens_and_makes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let mut opened = Vec::new();
    open_strata_state(data.path(), &mut |p| {
        opened.push(p.to_path_buf());
        Ok(())
    })
    .unwrap();
    assert!(opened.is_empty(), "{opened:?}");
    assert_eq!(std::fs::read_dir(data.path()).unwrap().count(), 0);
}

#[test]
fn kf3_only_strata_s_state_folder_is_opened_and_a_failure_is_an_error() {
    let data = tempfile::tempdir().unwrap();
    let state = pai_core::paths::windows_strata_dirs(data.path()).state;
    std::fs::create_dir_all(&state).unwrap();
    let mut opened = Vec::new();
    let failed = open_strata_state(data.path(), &mut |p| {
        opened.push(p.to_path_buf());
        Err(std::io::ErrorKind::PermissionDenied.into())
    });
    assert_eq!(opened, [state]);
    assert_eq!(
        failed.unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
}
