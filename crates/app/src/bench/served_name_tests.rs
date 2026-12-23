//! A live run asks the router for a model by the name the measured instance
//! serves it under: the Shadow's `display-name` in that instance's profile, else
//! the model profile's name (`pai_core::assign::render_profile` writes the
//! headers the router knows). Bug (2026-12-23): the model profile's own name was
//! sent and the router answered 400 `model not found`. bench.db keeps naming the
//! model profile.
//!
//! Each phase runs isolated (`tests/mod.rs`): a run writes bench.db.

use crate::bench::{Concurrency, Plan};
use crate::server_control::fake::{self, FakeClient};
use pai_core::client::InstanceState;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{atomic::AtomicBool, Arc, Mutex};

/// The model profile's name, which is also what an entry with no name serves.
const PROFILE: &str = "Big-Model-Q4";

/// (path, `model` of the body) of every request the stand-in router got.
type Seen = Arc<Mutex<Vec<(String, String)>>>;

/// A router that answers a chat request with one stream event of `predicted`
/// tokens stopped by `length`, and anything else with a slot size.
fn router(predicted: i64) -> (u16, Seen) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let seen = Seen::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let Ok(clone) = s.try_clone() else { continue };
            let mut r = BufReader::new(clone);
            let mut line = String::new();
            if r.read_line(&mut line).is_err() {
                continue;
            }
            let path = line.split(' ').nth(1).unwrap_or_default().to_string();
            let mut len = 0;
            loop {
                let mut h = String::new();
                if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; len];
            let _ = r.read_exact(&mut body);
            let model = serde_json::from_slice::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v["model"].as_str().map(str::to_string))
                .unwrap_or_default();
            let answer = if path == crate::bench::LIVE_PATH {
                format!(
                    "data: {}\n\ndata: [DONE]\n\n",
                    serde_json::json!({
                        "choices": [{ "delta": { "content": "x" }, "finish_reason": "length" }],
                        "timings": {
                            "prompt_n": 4, "prompt_ms": 1.0, "prompt_per_second": 10.0,
                            "predicted_n": predicted, "predicted_ms": 1.0,
                            "predicted_per_second": 5.0
                        }
                    })
                )
            } else {
                r#"{"default_generation_settings":{"n_ctx":4096}}"#.to_string()
            };
            log.lock().unwrap().push((path, model));
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    (port, seen)
}

/// One Shadow of the model profile: the instance profile holding it, the entry's
/// id and its keys.
type Shadow<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

/// Instances `a` and `b`, on instance profiles `pa` and `pb`, both at `port`;
/// the run measures `b`.
fn backend(port: u16, shadows: &[Shadow]) -> crate::server_control::Backend {
    backend_with(port, "", shadows)
}

/// `backend`, with `more` lines in the model profile's section.
fn backend_with(port: u16, more: &str, shadows: &[Shadow]) -> crate::server_control::Backend {
    backend_in(InstanceState::Active, port, more, shadows)
}

/// `backend_with`, the instances in `state`.
fn backend_in(
    state: InstanceState,
    port: u16,
    more: &str,
    shadows: &[Shadow],
) -> crate::server_control::Backend {
    backend_of(&model_file(), state, port, more, shadows)
}

/// A model file that can be read (one that cannot is not recorded), under the
/// redirected data root.
fn model_file() -> String {
    let root = crate::paths::data_root();
    std::fs::create_dir_all(&root).expect("data root");
    let path = root.join("Big.gguf");
    std::fs::write(&path, b"abc").expect("model file");
    path.display().to_string()
}

/// `backend_in`, the model profile's `model` being `model`.
fn backend_of(
    model: &str,
    state: InstanceState,
    port: u16,
    more: &str,
    shadows: &[Shadow],
) -> crate::server_control::Backend {
    let log = fake::log();
    let mut c = FakeClient::new(&log, state)
        .with_instance("a", "default", port)
        .with_file(
            "models.ini",
            &format!("[0a1b2c3d]\nmodel = {model}\ndisplay-name = {PROFILE}\n{more}"),
        );
    for (profile, drawn, keys) in shadows {
        c = c.with_shadow(profile, "default", drawn, "0a1b2c3d", keys);
    }
    let mut b = c.instances[0].clone();
    c.instances[0].instance_profile = Some("pa".into());
    b.id = "b".into();
    b.instance_profile = Some("pb".into());
    c.instances.push(b);
    fake::backend(c).for_instance("b")
}

/// Run `plan` on instance `b` against a router replying `predicted` tokens: the
/// run's outcome and what the router got.
fn measure(
    shadows: &[Shadow],
    predicted: i64,
    plan: Plan,
) -> (Result<String, String>, Vec<(String, String)>) {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let (port, seen) = router(predicted);
    let plan = Plan {
        model_profiles: vec![PROFILE.into()],
        reps: 1,
        max_tokens: 8,
        prompt_file: None,
        ..plan
    };
    let ran = fake::scoped(backend(port, shadows), || {
        super::run(&plan, &Arc::new(AtomicBool::new(false)), &|_| {})
    });
    // The run labels recorded, read before the temp root goes.
    let ran = ran.inspect(|campaign| {
        let conn = crate::bench::db::open(&crate::bench::db::work_path()).expect("bench.db");
        let labels: Vec<String> = conn
            .prepare(
                "SELECT r.label FROM run r JOIN campaign c ON c.id = r.campaign_id \
                 WHERE c.name = ?1",
            )
            .expect("query")
            .query_map([campaign], |row| row.get(0))
            .expect("rows")
            .map(|l| l.expect("label"))
            .collect();
        assert_eq!(labels, [PROFILE], "bench.db names the model profile");
    });
    let seen = seen.lock().unwrap().clone();
    (ran, seen)
}

/// A model file that cannot be read is told BEFORE anything is measured (a
/// progress line naming the profile and the file, before the engine gets any
/// request), the run still measures, and bench.db gets no run and no model.
pub(crate) fn an_unreadable_model_is_told_before_measuring_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let missing = dir.path().join("gone.gguf").display().to_string();
    let (port, seen) = router(8);
    let plan = Plan {
        model_profiles: vec![PROFILE.into()],
        reps: 1,
        max_tokens: 8,
        prompt_file: None,
        ..one_turn()
    };
    // Each progress line, with the number of requests the engine had by then.
    let told: Mutex<Vec<(usize, String)>> = Mutex::default();
    let b = backend_of(
        &missing,
        InstanceState::Active,
        port,
        "",
        &[("pb", "22222222", &[])],
    );
    fake::scoped(b, || {
        super::run(&plan, &Arc::new(AtomicBool::new(false)), &|e| {
            if let super::Event::Progress(line) = e {
                let asked = seen.lock().unwrap().len();
                told.lock().unwrap().push((asked, line));
            }
        })
    })
    .expect("the run still measures");
    let told = told.into_inner().unwrap();
    assert!(
        told.iter()
            .any(|(asked, line)| *asked == 0 && line.contains(PROFILE) && line.contains(&missing)),
        "no line before the first request names the profile and its file: {told:?}"
    );
    let conn = crate::bench::db::open(&crate::bench::db::work_path()).expect("bench.db");
    let rows: (i64, i64) = conn
        .query_row(
            "SELECT (SELECT count(*) FROM run), (SELECT count(*) FROM model)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .expect("counts");
    assert_eq!(rows, (0, 0), "(runs, models)");
}

/// The chat requests' `model`, in order.
fn asked(seen: &[(String, String)]) -> Vec<&str> {
    seen.iter()
        .filter(|(path, _)| path == crate::bench::LIVE_PATH)
        .map(|(_, model)| model.as_str())
        .collect()
}

fn one_turn() -> Plan {
    Plan {
        prompt: "hello".into(),
        ..Plan::default()
    }
}

/// Warm-up and repetition ask by the name the measured instance's entry serves,
/// not the other instance's and not the model profile's; bench.db keeps the
/// model profile's.
pub(crate) fn the_entrys_name_is_sent_phase() {
    let (ran, seen) = measure(
        &[
            ("pa", "11111111", &[("display-name", "Nano-A")]),
            ("pb", "22222222", &[("display-name", "Nano-B")]),
        ],
        8,
        one_turn(),
    );
    assert_eq!(asked(&seen), ["Nano-B", "Nano-B"], "{ran:?}");
    ran.expect("the run succeeds");
}

/// An entry with no name of its own is served, and asked for, under the model
/// profile's name.
pub(crate) fn no_entry_name_sends_the_profiles_name_phase() {
    let (ran, seen) = measure(&[("pb", "22222222", &[])], 8, one_turn());
    assert_eq!(asked(&seen), [PROFILE, PROFILE], "{ran:?}");
    ran.expect("the run succeeds");
}

/// Several Shadows of the one model profile: the first one switched on, in the
/// file's order, names it. The agent step's priming and turn use it too.
pub(crate) fn the_first_shadow_switched_on_names_the_model_phase() {
    let (ran, seen) = measure(
        &[
            (
                "pb",
                "11111111",
                &[("display-name", "Off"), ("enabled", "false")],
            ),
            ("pb", "22222222", &[("display-name", "First")]),
            ("pb", "33333333", &[("display-name", "Second")]),
        ],
        8,
        Plan {
            prompt: r#"{"messages":[{"role":"user","content":"a"},
                {"role":"assistant","content":"b"},{"role":"user","content":"c"}]}"#
                .into(),
            warm_prefix: true,
            ..Plan::default()
        },
    );
    assert_eq!(asked(&seen), ["First", "First", "First"], "{ran:?}");
    ran.expect("the run succeeds");
}

/// A concurrent scenario's priming and slot requests, and the slot-size question
/// after a reply the context cut, use the served name.
pub(crate) fn concurrent_requests_and_props_use_the_served_name_phase() {
    let (ran, seen) = measure(
        &[(
            "pb",
            "22222222",
            &[("display-name", "Nano-B"), ("parallel", "2")],
        )],
        2,
        Plan {
            concurrency: Concurrency::PrefillDecode,
            ..one_turn()
        },
    );
    let chats = asked(&seen);
    assert!(
        chats.len() == 4 && chats.iter().all(|m| *m == "Nano-B"),
        "warm-up, priming and two slots by the served name: {chats:?} {ran:?}"
    );
    assert!(
        seen.iter().any(|(path, _)| path == "/props?model=Nano-B"),
        "the slot size is asked by the served name: {seen:?}"
    );
}

/// The memory record reads the load the router logged under the served name,
/// not a later one of another entry served under the model profile's name, and
/// keeps it under the model profile's. `Direct`, whose log is a file of the
/// redirected data root.
pub(crate) fn memory_is_read_off_the_served_names_load_phase() {
    use crate::bench::record::Recorder;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = crate::paths::server_log();
    std::fs::create_dir_all(log.parent().expect("a folder")).expect("log folder");
    std::fs::write(
        &log,
        format!(
            "srv load: spawning server instance with name=Nano-B on port 40001\n\
             [40001] load_tensors:        CUDA9 model buffer size =  111.00 MiB\n\
             srv load: spawning server instance with name={PROFILE} on port 40002\n\
             [40002] load_tensors:        CUDA9 model buffer size =  999.00 MiB\n"
        ),
    )
    .expect("the log");
    let db = dir.path().join("memory.db");
    let mut rec =
        Recorder::begin(&db, &Plan::default(), "20260101-000000").expect("a temp database");
    let profile = crate::model_profiles::ModelProfile {
        id: "0a1b2c3d".into(),
        name: PROFILE.into(),
        model: model_file(),
        ..Default::default()
    };
    fake::scoped(crate::server_control::Backend::Direct, || {
        rec.start(&profile, &Default::default(), &[], "2026-01-01 00:00:00");
        rec.read_memory("Nano-B");
        // A run without a result is not recorded.
        rec.sample(crate::bench::db::Sample {
            rep: 1,
            decode_tps: Some(1.0),
            ..Default::default()
        });
    });
    let point = crate::bench::Point {
        model_profile: PROFILE.into(),
        test: crate::bench::LIVE_DECODE.into(),
        mean: 1.0,
        sd: 0.0,
        n: 1,
        note: String::new(),
    };
    rec.commit("", &[point]).expect("recorded");
    let conn = crate::bench::db::open(&db).expect("bench.db");
    let got: (String, f64) = conn
        .query_row(
            "SELECT r.label, d.model_mib FROM run r JOIN run_device d ON d.run_id = r.id \
             WHERE d.device = 'CUDA9'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("the buffer's row");
    assert_eq!(got, (PROFILE.to_string(), 111.0));
}

// ── The run's parameters hold the measured instance's entry ──────────────
// Bug (2026-12-23): the placement keys live in the instance profile's entry,
// and the recorder read the model profile's section alone.

/// Measure one turn into the campaign `name`, and read back that run's
/// `column, value` pairs with `sql`. The data root must be redirected and the
/// backend scoped already.
fn recorded(name: &str, sql: &str) -> std::collections::BTreeMap<String, String> {
    let plan = Plan {
        model_profiles: vec![PROFILE.into()],
        reps: 1,
        max_tokens: 8,
        prompt_file: None,
        campaign: Some(crate::bench::record::Campaign {
            name: name.into(),
            question: name.into(),
            label: None,
        }),
        ..one_turn()
    };
    super::run(&plan, &Arc::new(AtomicBool::new(false)), &|_| {}).expect("the run succeeds");
    let conn = crate::bench::db::open(&crate::bench::db::work_path()).expect("bench.db");
    let mut query = conn.prepare(sql).expect("query");
    let rows = query
        .query_map([name], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("rows")
        .map(|r| r.expect("row"))
        .collect();
    rows
}

const PRESET: &str = "SELECT p.key, p.value FROM run_param p JOIN run r ON r.id = p.run_id \
     JOIN campaign c ON c.id = r.campaign_id WHERE c.name = ?1 AND p.scope = 'preset'";

/// Scope `preset` is the model profile's section plus the measured instance's
/// entry, the entry winning; no name or bookkeeping key, no path; a sweep's
/// next leg records the value it wrote into the entry.
pub(crate) fn the_entrys_keys_are_recorded_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let (port, _seen) = router(8);
    // Of the model profile's own keys the entry overrides `ctx-size`, not `temp`.
    let b_end = backend_with(
        port,
        "temp = 0.5\nctx-size = 4096\n",
        &[
            ("pa", "11111111", &[("ctx-size", "1111"), ("no-host", "1")]),
            (
                "pb",
                "22222222",
                &[
                    ("display-name", "Nano-B"),
                    ("enabled", "true"),
                    ("ctx-size", "8192"),
                    ("ubatch-size", "512"),
                    ("tensor-split", "3,1"),
                    ("load-mode", "mmap"),
                    ("chat-template-file", "/srv/someone/t.jinja"),
                ],
            ),
        ],
    );
    let mut expected: std::collections::BTreeMap<String, String> = [
        ("model", "Big.gguf"),
        ("temp", "0.5"),
        ("ctx-size", "8192"),
        ("ubatch-size", "512"),
        ("tensor-split", "3,1"),
        ("load-mode", "mmap"),
        ("chat-template-file", "t.jinja"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    fake::scoped(b_end, || {
        assert_eq!(recorded("first", PRESET), expected);
        crate::bench::sweep::write_key("0a1b2c3d", "ubatch-size", "256")
            .expect("the sweep writes its value");
        expected.insert("ubatch-size".into(), "256".into());
        assert_eq!(recorded("leg", PRESET), expected);
    });
}

/// The cards recorded are those of the entry's `device`: the first Shadow
/// switched on, as for the served name.
pub(crate) fn the_entrys_device_is_the_runs_gpu_phase() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let (port, _seen) = router(8);
    let b_end = backend(
        port,
        &[
            (
                "pb",
                "11111111",
                &[("enabled", "false"), ("device", "CUDA7")],
            ),
            ("pb", "22222222", &[("device", "ROCm1")]),
        ],
    );
    let gpus = fake::scoped(b_end, || {
        recorded(
            "cards",
            "SELECT g.device, g.gpu FROM run_gpu g JOIN run r ON r.id = g.run_id \
             JOIN campaign c ON c.id = r.campaign_id WHERE c.name = ?1",
        )
    });
    assert_eq!(gpus.keys().collect::<Vec<_>>(), ["ROCm1"]);
}

// ── Several Shadows: a concurrent run is sized by the measured entry ─────

/// The slots of a concurrent run are the `parallel` of the entry it measures,
/// the first Shadow switched on; other Shadows of the model do not refuse it.
pub(crate) fn several_shadows_size_the_run_by_the_measured_entry_phase() {
    let (ran, seen) = measure(
        &[
            ("pb", "11111111", &[("enabled", "false"), ("parallel", "1")]),
            (
                "pb",
                "22222222",
                &[("display-name", "First"), ("parallel", "2")],
            ),
            (
                "pb",
                "33333333",
                &[("display-name", "Second"), ("parallel", "4")],
            ),
        ],
        8,
        Plan {
            concurrency: Concurrency::PrefillDecode,
            ..one_turn()
        },
    );
    ran.expect("the run succeeds");
    // Warm-up, the priming of one slot, two slots.
    assert_eq!(asked(&seen), ["First"; 4]);
}

// ── The synthetic mode measures the entry's placement ────────────────────
// Bug (2026-12-23): llama-bench's arguments and its device names came from the
// model profile's section alone.

/// The model profile's own section: keys the entry overrides, and two
/// (`n-gpu-layers`, `temp`) it does not hold.
#[cfg(unix)]
const SECTION: &str = "device = CUDA0\nubatch-size = 128\nn-gpu-layers = 99\ntemp = 0.5\n";

/// Run `body` in a hard link of this test binary, beside a stand-in
/// `llama-bench` that writes its first command line to the file `body` is given,
/// one argument a line. The inner run's output is kept from the outer one, whose
/// `isolated` counts exactly one passing test.
#[cfg(unix)]
pub(crate) fn beside_llama_bench(name: &str, body: fn(&std::path::Path)) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let exe = std::env::current_exe().expect("exe");
    if std::env::var_os("PAI_TEST_BESIDE_BENCH").is_some() {
        let dir = tempfile::tempdir().expect("tempdir");
        crate::paths::redirect_for_tests(dir.path());
        body(&exe.with_file_name("argv"));
        return None;
    }
    let dir = tempfile::tempdir_in(exe.parent().unwrap()).expect("bin dir");
    let copy = dir.path().join("pai-app-test");
    std::fs::hard_link(&exe, &copy).expect("link");
    let bench = dir.path().join("llama-bench");
    std::fs::write(
        &bench,
        "#!/bin/sh\n\
         f=\"$(dirname \"$0\")/argv\"\n\
         [ -e \"$f\" ] || printf '%s\\n' \"$@\" > \"$f\"\n\
         echo '{\"avg_ts\":1.0,\"n_prompt\":512,\"n_gen\":0}'\n",
    )
    .expect("stand-in");
    std::fs::set_permissions(&bench, std::fs::Permissions::from_mode(0o755)).expect("mode");
    let out = std::process::Command::new(copy)
        .args(["--exact", name, "--nocapture"])
        .env("PAI_TEST_BESIDE_BENCH", "1")
        .output()
        .expect("spawn");
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "the phase beside llama-bench failed:\n{stdout}\n{stderr}"
    );
    Some(stdout.into_owned())
}

/// Instance `b`, stopped, with a Shadow switched off before the one the engine
/// serves and another after it; instance `a` holds its own.
#[cfg(unix)]
fn stopped_with_an_entry() -> crate::server_control::Backend {
    backend_in(
        InstanceState::Inactive,
        1,
        SECTION,
        &[
            ("pa", "11111111", &[("device", "CUDA5")]),
            (
                "pb",
                "22222222",
                &[("enabled", "false"), ("device", "CUDA7")],
            ),
            (
                "pb",
                "33333333",
                &[
                    ("display-name", "Nano-B"),
                    ("enabled", "true"),
                    ("device", "ROCm0,ROCm1"),
                    ("tensor-split", "3,1"),
                    ("split-mode", "layer"),
                    ("override-tensor", "a=CPU,b=ROCm0"),
                    ("n-cpu-moe", "4"),
                    ("cache-type-k", "f16"),
                    ("cache-type-v", "q8_0"),
                    ("batch-size", "1024"),
                    ("ubatch-size", "512"),
                    ("load-mode", "mmap"),
                    // No llama-bench flag.
                    ("ctx-size", "8192"),
                    ("parallel", "2"),
                ],
            ),
            ("pb", "44444444", &[("device", "CUDA6")]),
        ],
    )
}

/// A synthetic run of the model profile under `campaign`.
#[cfg(unix)]
fn synthetic(campaign: &str) -> Plan {
    let plan = Plan {
        mode: crate::bench::Mode::Synthetic,
        model_profiles: vec![PROFILE.into()],
        reps: 1,
        prompt_file: None,
        campaign: Some(crate::bench::record::Campaign {
            name: campaign.into(),
            question: campaign.into(),
            label: None,
        }),
        ..Plan::default()
    };
    super::run(&plan, &Arc::new(AtomicBool::new(false)), &|_| {}).expect("the run succeeds");
    plan
}

/// The arguments before the sweep's own, of the command line in `argv`, which is
/// removed for the next run.
#[cfg(unix)]
fn model_args(argv: &std::path::Path, plan: &Plan) -> Vec<String> {
    let line = std::fs::read_to_string(argv).expect("llama-bench ran");
    std::fs::remove_file(argv).expect("remove");
    let first = crate::bench::synthetic_sweeps(plan)[0].args[0].clone();
    line.lines()
        .take_while(|a| *a != first)
        .map(str::to_string)
        .collect()
}

/// llama-bench's command line holds the measured entry's placement, the entry
/// winning over the model profile.
#[cfg(unix)]
pub(crate) fn synthetic_argv_takes_the_entrys_placement(name: &str) {
    beside_llama_bench(name, |argv| {
        let plan = fake::scoped(stopped_with_an_entry(), || synthetic("argv"));
        assert_eq!(
            model_args(argv, &plan).join(" "),
            format!(
                "-m {} -dev ROCm0/ROCm1 -ts 3/1 -sm layer -ot a=CPU;b=ROCm0 \
                 -ngl 99 -ncmoe 4 -ctk f16 -ctv q8_0 -b 1024 -ub 512 -lm mmap",
                model_file()
            )
        );
    });
}

/// A synthetic run records what a live one does: the entry's keys in scope
/// `preset`, and the cards of the entry's `device`.
#[cfg(unix)]
pub(crate) fn synthetic_run_records_the_entry(name: &str) {
    beside_llama_bench(name, |_| {
        let (preset, gpus) = fake::scoped(stopped_with_an_entry(), || {
            synthetic("record");
            let conn = crate::bench::db::open(&crate::bench::db::work_path()).expect("bench.db");
            let read = |sql: &str| -> std::collections::BTreeMap<String, String> {
                conn.prepare(sql)
                    .expect("query")
                    .query_map(["record"], |row| Ok((row.get(0)?, row.get(1)?)))
                    .expect("rows")
                    .map(|r| r.expect("row"))
                    .collect()
            };
            (
                read(PRESET),
                read(
                    "SELECT g.device, g.gpu FROM run_gpu g JOIN run r ON r.id = g.run_id \
                     JOIN campaign c ON c.id = r.campaign_id WHERE c.name = ?1",
                ),
            )
        });
        let expected: std::collections::BTreeMap<String, String> = [
            ("model", "Big.gguf"),
            ("temp", "0.5"),
            ("n-gpu-layers", "99"),
            ("device", "ROCm0,ROCm1"),
            ("tensor-split", "3,1"),
            ("split-mode", "layer"),
            ("override-tensor", "a=CPU,b=ROCm0"),
            ("n-cpu-moe", "4"),
            ("cache-type-k", "f16"),
            ("cache-type-v", "q8_0"),
            ("batch-size", "1024"),
            ("ubatch-size", "512"),
            ("load-mode", "mmap"),
            ("ctx-size", "8192"),
            ("parallel", "2"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        assert_eq!(preset, expected);
        assert_eq!(gpus.keys().collect::<Vec<_>>(), ["ROCm0", "ROCm1"]);
    });
}

/// With no entry switched on, llama-bench gets the model profile's section, as
/// before.
#[cfg(unix)]
pub(crate) fn synthetic_argv_without_an_entry_is_the_sections(name: &str) {
    beside_llama_bench(name, |argv| {
        let today = format!("-m {} -dev CUDA0 -ngl 99 -ub 128", model_file());
        let off = backend_in(
            InstanceState::Inactive,
            1,
            SECTION,
            &[(
                "pb",
                "22222222",
                &[("enabled", "false"), ("device", "CUDA7")],
            )],
        );
        let plan = fake::scoped(off, || synthetic("off"));
        assert_eq!(model_args(argv, &plan).join(" "), today, "no entry on");
    });
}

// ── A sweep that records nothing ─────────────────────────────────────────

/// `name`'s notes and report in the working database.
#[cfg(unix)]
fn digest_of(name: &str) -> (Option<String>, Option<String>) {
    let conn = crate::bench::db::open(&crate::bench::db::work_path()).expect("bench.db");
    conn.query_row(
        "SELECT notes, report FROM campaign WHERE name = ?1",
        [name],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .expect("the campaign")
}

/// Legs that finish on a model file that cannot be read record nothing: a
/// sweep into an existing campaign leaves its notes and report, and the line
/// says the runs were not recorded, never that no leg finished.
#[cfg(unix)]
pub(crate) fn a_sweep_that_records_nothing_touches_no_campaign(name: &str) {
    use std::os::unix::fs::PermissionsExt;
    let out = beside_llama_bench(name, |argv| {
        // The sweep lists the devices: a stand-in, never an installed engine.
        let server = argv.with_file_name("llama-server");
        std::fs::write(&server, "#!/bin/sh\n").expect("stand-in");
        std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).expect("mode");
        let models = crate::paths::models_ini();
        std::fs::create_dir_all(models.parent().expect("a folder")).expect("config");
        let gone = crate::paths::data_root().join("gone.gguf");
        std::fs::write(
            &models,
            format!("[{PROFILE}]\nmodel = {}\n", gone.display()),
        )
        .expect("models.ini");
        let work = crate::bench::db::work_path();
        std::fs::create_dir_all(work.parent().expect("a folder")).expect("bench dir");
        let conn = crate::bench::db::open(&work).expect("bench.db");
        crate::bench::db::campaign_id(&conn, "earlier", "why", "2026-01-01").expect("campaign");
        crate::bench::db::set_notes(&conn, "earlier", "its notes").expect("notes");
        crate::bench::db::set_report(&conn, "earlier", "its report").expect("report");
        drop(conn);
        for campaign in ["earlier", ""] {
            let opts = crate::bench::sweep::Opts {
                model_profile: PROFILE.into(),
                key: None,
                values: Vec::new(),
                plan: Plan {
                    mode: crate::bench::Mode::Synthetic,
                    reps: 1,
                    prompt_file: None,
                    ..Plan::default()
                },
                apply: crate::bench::sweep::Apply::Original,
                restore_to: None,
                campaign: campaign.into(),
                question: String::new(),
            };
            crate::bench::sweep::run(&opts).expect("the sweep runs");
        }
        assert_eq!(
            digest_of("earlier"),
            (Some("its notes".into()), Some("its report".into()))
        );
    });
    let Some(out) = out else { return };
    let said = crate::strings::t("sweep-nothing-recorded");
    assert_eq!(out.matches(&said).count(), 2, "{said:?} per sweep:\n{out}");
    assert!(
        !out.contains(&crate::strings::t("no-campaign-recorded")),
        "a leg did finish:\n{out}"
    );
}
