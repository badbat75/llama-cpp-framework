use super::*;
use crate::http::Endpoint;
use crate::slot_fake::*;
use crate::slot_save::{dump_file_name, sidecar_text};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

/// The interval between two reads of the router's model states. Short, so a
/// run that waits is fast; the tests never depend on its exact length.
const POLL: Duration = Duration::from_millis(5);

/// A budget no test should reach: a run that does is a run that never ended.
const BUDGET: Duration = Duration::from_secs(30);

/// The engine's answer to a restore that landed.
fn ok() -> Step {
    Step::Reply {
        status: 200,
        body: r#"{"id_slot":0,"filename":"restored","n_restored":166000,"n_read":2097152}"#
            .to_string(),
    }
}

/// The engine's answer to a restore it refused: a 400 with its error body.
fn bad_request() -> Step {
    Step::Reply {
        status: 400,
        body: r#"{"error":{"message":"the slot is busy"}}"#.to_string(),
    }
}

fn run(port: u16, dir: &Path, budget: Duration) -> (Vec<Transfer>, Vec<String>) {
    restore_startup_polling(Endpoint::loopback(port), dir, budget, POLL)
}

/// A port nothing listens on: bound, read, and dropped.
fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
    listener.local_addr().expect("the port").port()
}

/// The `status.preset` text of a model section `[id]` with `body` as its keys.
fn preset_for(id: &str, body: &str) -> String {
    format!("[{id}]\n{body}\n")
}

/// The preset of a model the router loads at startup.
fn startup(id: &str) -> String {
    preset_for(id, "load-on-startup = true")
}

/// A weights file of `bytes` bytes named `name` in `dir`.
fn gguf(dir: &Path, name: &str, bytes: usize) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, vec![b'w'; bytes]).expect("write the weights");
    path
}

/// A startup preset of `id` whose weights are `path`, with `extra` keys.
fn weighted(id: &str, path: &Path, extra: &str) -> String {
    format!(
        "[{id}]\nload-on-startup = true\nmodel = {}\n{extra}\n",
        path.display()
    )
}

/// A dump of `model` in `dir` with no sidecar.
fn dump_only(dir: &Path, model: &str) {
    std::fs::write(dir.join(dump_file_name(model)), "state").expect("write the dump");
}

/// A dump of `model` in `dir`, with the sidecar the save writes for `preset`.
fn save_dump(dir: &Path, model: &str, preset: &str) {
    dump_only(dir, model);
    std::fs::write(
        dir.join(sidecar_of(&dump_file_name(model))),
        sidecar_text(preset),
    )
    .expect("write the sidecar");
}

#[test]
fn restore_unreachable_router_is_one_line_and_no_post() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    save_dump(dir.path(), model, &startup(model));
    let (done, lines) = run(free_port(), dir.path(), BUDGET);

    assert!(done.is_empty(), "nothing restored, got: {done:?}");
    assert_eq!(lines.len(), 1, "one line for the router, got: {lines:?}");
    assert!(
        dir.path().join(dump_file_name(model)).exists(),
        "the dump stays for the next start"
    );
}

#[test]
fn restore_without_a_dump_is_silent_with_one_request() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    let preset = startup(model);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let asks = server.asks();
    server.stop();

    assert!(
        done.is_empty() && lines.is_empty(),
        "silent, got: {done:?} {lines:?}"
    );
    assert_eq!(asks.len(), 1, "one request, the model list: {asks:?}");
    assert_eq!(asks[0].method, "GET");
}

#[test]
fn restore_ambiguous_sanitized_name_is_one_line_and_no_post() {
    // Both ids sanitize to `team_model.llamastate`: the dump cannot tell them apart.
    let dir = tempdir();
    let (first, second) = ("team/model", "team_model");
    let (p1, p2) = (startup(first), startup(second));
    save_dump(dir.path(), first, &p1);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![
            (first, "loaded", p1.as_str()),
            (second, "loaded", p2.as_str()),
        ]],
        vec![ok(), ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert!(
        saves.is_empty(),
        "an ambiguous dump is never posted: {saves:?}"
    );
    assert!(done.is_empty(), "nothing restored, got: {done:?}");
    assert_eq!(lines.len(), 1, "one line for the two ids, got: {lines:?}");
    assert!(
        dir.path().join(dump_file_name(first)).exists(),
        "the dump stays"
    );
}

#[test]
fn restore_dump_without_a_sidecar_is_one_line_and_no_post() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    dump_only(dir.path(), model);
    let preset = startup(model);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert!(saves.is_empty(), "no sidecar, no POST: {saves:?}");
    assert!(done.is_empty(), "nothing restored, got: {done:?}");
    assert_eq!(lines.len(), 1, "one line, got: {lines:?}");
    assert!(
        lines[0].contains(model),
        "the line names the model: {lines:?}"
    );
}

#[test]
fn restore_changed_weights_size_is_one_line_and_no_post() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    let path = gguf(dir.path(), "model.gguf", 100);
    let preset = weighted(model, &path, "");
    save_dump(dir.path(), model, &preset);
    gguf(dir.path(), "model.gguf", 200);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert!(
        saves.is_empty(),
        "a resized weights file is never restored: {saves:?}"
    );
    assert!(done.is_empty(), "nothing restored, got: {done:?}");
    assert_eq!(lines.len(), 1, "one line, got: {lines:?}");
}

#[test]
fn restore_changed_weights_mtime_is_one_line_and_no_post() {
    // Same size, older mtime: only the time tells the weights changed.
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    let path = gguf(dir.path(), "model.gguf", 100);
    let preset = weighted(model, &path, "");
    save_dump(dir.path(), model, &preset);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("open the weights");
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000))
        .expect("set the mtime");
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert!(
        saves.is_empty(),
        "retouched weights are never restored: {saves:?}"
    );
    assert!(done.is_empty(), "nothing restored, got: {done:?}");
    assert_eq!(lines.len(), 1, "one line, got: {lines:?}");
}

#[test]
fn restore_changed_lora_is_one_line_and_no_post() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    let base = gguf(dir.path(), "model.gguf", 100);
    let saved_lora = gguf(dir.path(), "first.lora", 10);
    let other_lora = gguf(dir.path(), "second.lora", 10);
    save_dump(
        dir.path(),
        model,
        &weighted(model, &base, &format!("lora = {}", saved_lora.display())),
    );
    let now = weighted(model, &base, &format!("lora = {}", other_lora.display()));
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", now.as_str())]],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert!(
        saves.is_empty(),
        "another adapter is never restored: {saves:?}"
    );
    assert!(done.is_empty(), "nothing restored, got: {done:?}");
    assert_eq!(lines.len(), 1, "one line, got: {lines:?}");
}

#[test]
fn restore_line_holds_no_local_path() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    let path = gguf(dir.path(), "model.gguf", 100);
    save_dump(dir.path(), model, &weighted(model, &path, ""));
    gguf(dir.path(), "model.gguf", 200);
    let preset = weighted(model, &path, "");
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![],
    );
    let (_, lines) = run(server.port(), dir.path(), BUDGET);
    server.stop();

    let folder = dir.path().display().to_string();
    assert_eq!(lines.len(), 1, "a line to check, got: {lines:?}");
    assert!(
        lines.iter().all(|l| !l.contains(&folder)),
        "no line names a local path: {lines:?}"
    );
}

#[test]
fn restore_rejected_post_does_not_stop_the_next_model_and_keeps_its_dump() {
    let dir = tempdir();
    let (first, second) = ("First", "Second");
    let (p1, p2) = (startup(first), startup(second));
    save_dump(dir.path(), first, &p1);
    save_dump(dir.path(), second, &p2);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![
            (first, "loaded", p1.as_str()),
            (second, "loaded", p2.as_str()),
        ]],
        vec![bad_request(), ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(
        saves.len(),
        2,
        "the second model is still posted: {saves:?}"
    );
    assert_eq!(json_field(&saves[1].body, "model"), second);
    assert_eq!(done.len(), 1, "only the second restored, got: {done:?}");
    assert_eq!(done[0].model, second);
    assert_eq!(
        lines.len(),
        1,
        "one line for the refused one, got: {lines:?}"
    );
    assert!(
        dir.path().join(dump_file_name(first)).exists(),
        "the refused dump stays for the next start"
    );
}

#[test]
fn restore_failed_model_is_dropped_with_its_line_and_keeps_its_dump() {
    let dir = tempdir();
    let (failed, healthy) = ("Failed", "Healthy");
    let (p1, p2) = (startup(failed), startup(healthy));
    save_dump(dir.path(), failed, &p1);
    save_dump(dir.path(), healthy, &p2);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![
            (failed, FAILED_LOAD, p1.as_str()),
            (healthy, "loaded", p2.as_str()),
        ]],
        vec![ok()],
    );
    // A generous budget: only recognising the failed load ends the run this fast.
    let budget = Duration::from_secs(10);
    let started = Instant::now();
    let (done, lines) =
        restore_startup_polling(Endpoint::loopback(server.port()), dir.path(), budget, POLL);
    let elapsed = started.elapsed();
    let saves = server.saves();
    server.stop();
    assert!(
        elapsed < Duration::from_secs(5),
        "a failed load ends the wait at once, took {elapsed:?}"
    );

    assert_eq!(
        saves.len(),
        1,
        "only the healthy model is posted: {saves:?}"
    );
    assert_eq!(json_field(&saves[0].body, "model"), healthy);
    assert_eq!(done.len(), 1, "the healthy one restored, got: {done:?}");
    assert_eq!(
        lines.len(),
        1,
        "one line for the failed one, got: {lines:?}"
    );
    assert!(lines[0].contains(failed), "the line names it: {lines:?}");
    assert!(
        dir.path().join(dump_file_name(failed)).exists(),
        "the dump stays"
    );
}

#[test]
fn restore_sleeping_model_is_dropped_with_its_line_and_keeps_its_dump() {
    let dir = tempdir();
    let (sleeping, healthy) = ("Sleeping", "Healthy");
    let (p1, p2) = (startup(sleeping), startup(healthy));
    save_dump(dir.path(), sleeping, &p1);
    save_dump(dir.path(), healthy, &p2);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![
            (sleeping, "sleeping", p1.as_str()),
            (healthy, "loaded", p2.as_str()),
        ]],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(saves.len(), 1, "only the awake model is posted: {saves:?}");
    assert_eq!(json_field(&saves[0].body, "model"), healthy);
    assert_eq!(done.len(), 1, "the awake one restored, got: {done:?}");
    assert_eq!(
        lines.len(),
        1,
        "one line for the sleeping one, got: {lines:?}"
    );
    assert!(
        dir.path().join(dump_file_name(sleeping)).exists(),
        "the dump stays"
    );
}

#[test]
fn restore_model_that_never_loads_ends_at_the_budget_with_one_line() {
    let dir = tempdir();
    let model = "Never";
    let preset = startup(model);
    save_dump(dir.path(), model, &preset);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "unloaded", preset.as_str())]],
        vec![],
    );
    let budget = Duration::from_millis(300);
    let started = Instant::now();
    let (done, lines) =
        restore_startup_polling(Endpoint::loopback(server.port()), dir.path(), budget, POLL);
    let elapsed = started.elapsed();
    let saves = server.saves();
    server.stop();

    assert!(
        saves.is_empty(),
        "a model that never loads is never posted: {saves:?}"
    );
    assert!(done.is_empty(), "nothing restored, got: {done:?}");
    assert_eq!(
        lines.len(),
        1,
        "one line for the model left, got: {lines:?}"
    );
    assert!(lines[0].contains(model), "the line names it: {lines:?}");
    assert!(
        elapsed >= budget,
        "the run waits out the budget, took {elapsed:?}"
    );
    assert!(elapsed < BUDGET, "and ends there, took {elapsed:?}");
}

#[test]
fn restore_two_startup_models_are_both_restored() {
    let dir = tempdir();
    let (a, b) = ("Alpha", "Beta");
    let (pa, pb) = (startup(a), startup(b));
    save_dump(dir.path(), a, &pa);
    save_dump(dir.path(), b, &pb);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(a, "loaded", pa.as_str()), (b, "loaded", pb.as_str())]],
        vec![ok(), ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(saves.len(), 2, "both posted once: {saves:?}");
    let mut restored: Vec<String> = done.iter().map(|t| t.model.clone()).collect();
    restored.sort();
    assert_eq!(restored, vec![a.to_string(), b.to_string()]);
    assert!(
        lines.is_empty(),
        "no line for a clean restore, got: {lines:?}"
    );
}

#[test]
fn restore_model_loaded_first_is_posted_first() {
    let dir = tempdir();
    let (slow, quick) = ("Slow", "Quick");
    let (ps, pq) = (startup(slow), startup(quick));
    save_dump(dir.path(), slow, &ps);
    save_dump(dir.path(), quick, &pq);
    // The first read has `Quick` loaded and `Slow` still loading; the second has both.
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[
            vec![
                (slow, "loading", ps.as_str()),
                (quick, "loaded", pq.as_str()),
            ],
            vec![
                (slow, "loaded", ps.as_str()),
                (quick, "loaded", pq.as_str()),
            ],
        ],
        vec![ok(), ok()],
    );
    let (done, _) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(saves.len(), 2, "both posted: {saves:?}");
    assert_eq!(
        json_field(&saves[0].body, "model"),
        quick,
        "the one loaded first goes first"
    );
    assert_eq!(json_field(&saves[1].body, "model"), slow);
    assert_eq!(done.len(), 2, "both restored, got: {done:?}");
}

#[test]
fn restore_model_without_load_on_startup_is_never_posted_and_keeps_its_dump() {
    let dir = tempdir();
    let (startup_model, lazy) = ("Startup", "Lazy");
    let (ps, pl) = (startup(startup_model), preset_for(lazy, "ctx-size = 4096"));
    save_dump(dir.path(), startup_model, &ps);
    save_dump(dir.path(), lazy, &pl);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![
            (startup_model, "loaded", ps.as_str()),
            (lazy, "loaded", pl.as_str()),
        ]],
        vec![ok()],
    );
    let (_, _) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(
        saves.len(),
        1,
        "only the startup model is posted: {saves:?}"
    );
    assert_eq!(json_field(&saves[0].body, "model"), startup_model);
    assert!(
        dir.path().join(dump_file_name(lazy)).exists(),
        "the dump of a model without the flag is left"
    );
}

#[test]
fn restore_truthy_load_on_startup_values_are_read_as_flags() {
    let dir = tempdir();
    let values = ["true", "on", "enabled", "1"];
    let ids: Vec<String> = (1..=values.len()).map(|i| format!("Truthy{i}")).collect();
    let presets: Vec<String> = ids
        .iter()
        .zip(values)
        .map(|(id, v)| preset_for(id, &format!("load-on-startup = {v}")))
        .collect();
    for (id, preset) in ids.iter().zip(&presets) {
        save_dump(dir.path(), id, preset);
    }
    let frame: Vec<(&str, &str, &str)> = ids
        .iter()
        .zip(&presets)
        .map(|(id, p)| (id.as_str(), "loaded", p.as_str()))
        .collect();
    let script = (0..values.len()).map(|_| ok()).collect();
    let server = FakeServer::start_with_frames(dir.path(), &[frame], script);
    let (done, _) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(
        saves.len(),
        values.len(),
        "every truthy value is posted: {saves:?}"
    );
    assert_eq!(done.len(), values.len(), "and restored, got: {done:?}");
}

#[test]
fn restore_falsy_load_on_startup_is_not_restored() {
    let dir = tempdir();
    let model = "Off";
    let preset = preset_for(model, "load-on-startup = off");
    save_dump(dir.path(), model, &preset);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![ok()],
    );
    let (done, _) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert!(
        saves.is_empty(),
        "a falsy flag is not a startup model: {saves:?}"
    );
    assert!(done.is_empty(), "nothing restored, got: {done:?}");
    assert!(
        dir.path().join(dump_file_name(model)).exists(),
        "the dump stays"
    );
}

#[test]
fn restore_status_preset_is_read_as_ini_text() {
    // The router answers `status.preset` as the INI text of the section: the
    // flag sits after another key of that text.
    let dir = tempdir();
    let model = "Text";
    let preset = format!("[{model}]\nctx-size = 4096\nload-on-startup = true\n");
    save_dump(dir.path(), model, &preset);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![ok()],
    );
    let (done, _) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(saves.len(), 1, "the flag in the text is read: {saves:?}");
    assert_eq!(done.len(), 1, "and restored, got: {done:?}");
}

#[test]
fn restore_changed_temp_still_posts() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    let path = gguf(dir.path(), "model.gguf", 100);
    save_dump(dir.path(), model, &weighted(model, &path, "temp = 0.7"));
    let now = weighted(model, &path, "temp = 0.9");
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", now.as_str())]],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(saves.len(), 1, "sampling is not compared: {saves:?}");
    assert_eq!(done.len(), 1, "restored, got: {done:?}");
    assert!(lines.is_empty(), "no line, got: {lines:?}");
}

#[test]
fn restore_changed_ctx_size_still_posts() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    let path = gguf(dir.path(), "model.gguf", 100);
    save_dump(
        dir.path(),
        model,
        &weighted(model, &path, "ctx-size = 4096"),
    );
    let now = weighted(model, &path, "ctx-size = 8192");
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", now.as_str())]],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(
        saves.len(),
        1,
        "the context size is not compared: {saves:?}"
    );
    assert_eq!(done.len(), 1, "restored, got: {done:?}");
    assert!(lines.is_empty(), "no line, got: {lines:?}");
}

#[test]
fn restore_unloaded_then_loading_then_loaded_posts_once() {
    let dir = tempdir();
    let model = "Lazy";
    let preset = startup(model);
    save_dump(dir.path(), model, &preset);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[
            vec![(model, "unloaded", preset.as_str())],
            vec![(model, "loading", preset.as_str())],
            vec![(model, "loaded", preset.as_str())],
        ],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(saves.len(), 1, "posted once, when it is loaded: {saves:?}");
    assert_eq!(done.len(), 1, "restored, got: {done:?}");
    assert!(lines.is_empty(), "no line, got: {lines:?}");
}

#[test]
fn restore_every_post_is_the_restore_action_with_autoload_false() {
    let dir = tempdir();
    let model = "Qwen3.8-27B";
    let preset = startup(model);
    save_dump(dir.path(), model, &preset);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![ok()],
    );
    let _ = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(saves.len(), 1, "one restore: {saves:?}");
    let post = &saves[0];
    assert_eq!(post.method, "POST");
    assert_eq!(post.path, "/slots/0", "the restore goes to slot 0");
    assert_eq!(
        post.query, "action=restore&autoload=false",
        "autoload is off, so a model not loaded is refused, not loaded"
    );
    assert_eq!(json_field(&post.body, "model"), model);
    assert_eq!(json_field(&post.body, "filename"), dump_file_name(model));
}

#[test]
fn restore_reply_counts_are_read_into_the_transfer() {
    // `n_restored` counts tokens and `n_read` bytes (llama.cpp's slot save/load reply).
    let dir = tempdir();
    let model = "Counted";
    let preset = startup(model);
    save_dump(dir.path(), model, &preset);
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[vec![(model, "loaded", preset.as_str())]],
        vec![Step::Reply {
            status: 200,
            body: r#"{"id_slot":0,"filename":"x","n_restored":4242,"n_read":1048576}"#.to_string(),
        }],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    server.stop();

    assert_eq!(done.len(), 1, "restored, got: {done:?}");
    assert_eq!(done[0].tokens, 4242, "tokens are n_restored");
    assert_eq!(done[0].bytes, 1_048_576, "bytes are n_read");
    assert!(lines.is_empty(), "no line, got: {lines:?}");
}

#[test]
fn restore_model_that_disappears_from_the_list_is_one_line_and_no_post() {
    let dir = tempdir();
    let (gone, loaded) = ("Gone", "Loaded");
    let (pg, pl) = (startup(gone), startup(loaded));
    save_dump(dir.path(), gone, &pg);
    save_dump(dir.path(), loaded, &pl);
    // The first read lists both, unloaded and loaded; the next one no longer lists `Gone`.
    let server = FakeServer::start_with_frames(
        dir.path(),
        &[
            vec![
                (gone, "unloaded", pg.as_str()),
                (loaded, "loaded", pl.as_str()),
            ],
            vec![(loaded, "loaded", pl.as_str())],
        ],
        vec![ok()],
    );
    let (done, lines) = run(server.port(), dir.path(), BUDGET);
    let saves = server.saves();
    server.stop();

    assert_eq!(saves.len(), 1, "only the listed model is posted: {saves:?}");
    assert_eq!(json_field(&saves[0].body, "model"), loaded);
    assert_eq!(done.len(), 1, "got: {done:?}");
    assert_eq!(
        lines.len(),
        1,
        "one line for the vanished one, got: {lines:?}"
    );
    assert!(lines[0].contains(gone), "the line names it: {lines:?}");
}
