//! The fake llama-server admin endpoint the snapshot tests share: `slot_save_tests`
//! (the save) and `slot_restore_tests` (the restore) drive the same stand-in, so
//! a change to what the engine answers is made once.
//!
//! `GET /models` answers the model list of the current frame (one frame per GET,
//! the last one kept), `POST /slots/:id` the next [`Step`] of the script.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a `Hang` step keeps the server from answering. Far beyond the
/// budgets the tests give, so a run that respects its deadline cannot be a
/// run that got an answer.
pub(crate) const HANG: Duration = Duration::from_secs(5);

/// How long a `Trickle` step waits between two bytes of its reply. Short
/// enough that every single read is answered well inside any read timeout,
/// long enough that a full reply takes far beyond the budgets the tests
/// give.
pub(crate) const TRICKLE_GAP: Duration = Duration::from_millis(300);

/// What the fake server does with the next save request.
pub(crate) enum Step {
    /// Answers `status` with `body`, writing no dump.
    Reply { status: u16, body: String },
    /// Writes the dump under the file name the request asked for, then
    /// answers with the engine's save reply.
    Saves,
    /// Accepts the request and answers nothing, until its client gives up.
    Hang,
    /// Answers with the whole save reply, one byte at a time, until the
    /// client closes the connection. The engine wrote nothing: the reply
    /// only ever reaches a client that reads it under one deadline.
    Trickle,
    /// Writes an empty partial and answers a save of zero tokens: the slot
    /// held no conversation.
    SavesEmpty,
}

/// One request the client sent.
#[derive(Clone, Debug)]
pub(crate) struct Ask {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: String,
    pub(crate) body: String,
}

/// A stand-in for llama-server's admin endpoint on a loopback port.
///
/// `GET /models` answers with `models`, each one `loaded`. A
/// `POST /slots/:id` request is driven by the next `Step` of `script`; with
/// no step left it saves. `loaded_models`, this module's, is the shape this
/// mirrors, read from the engine.
pub(crate) struct FakeServer {
    pub(crate) port: u16,
    pub(crate) asks: Arc<Mutex<Vec<Ask>>>,
    pub(crate) shutdown: Arc<Mutex<bool>>,
    pub(crate) thread: Option<std::thread::JoinHandle<()>>,
}

impl FakeServer {
    /// Every model in `models` is loaded.
    pub(crate) fn start(dir: &Path, models: &[&str], script: Vec<Step>) -> FakeServer {
        let with_status: Vec<(&str, &str)> = models.iter().map(|m| (*m, "loaded")).collect();
        FakeServer::start_with_status(dir, &with_status, script)
    }

    /// `models` is `(id, status)` pairs: only a `loaded` one is resident.
    pub(crate) fn start_with_status(
        dir: &Path,
        models: &[(&str, &str)],
        script: Vec<Step>,
    ) -> FakeServer {
        let with_preset: Vec<(&str, &str, &str)> =
            models.iter().map(|(id, s)| (*id, *s, "")).collect();
        FakeServer::start_with_presets(dir, &with_preset, script)
    }

    /// `models` is `(id, status, preset)` triples: the preset is the INI text
    /// `/models` answers as `status.preset` (llama-server's `common_preset::to_ini`:
    /// a `[name]` section and `key = value` lines), which the sidecar reads.
    /// An empty text is a model with no preset keys.
    pub(crate) fn start_with_presets(
        dir: &Path,
        models: &[(&str, &str, &str)],
        script: Vec<Step>,
    ) -> FakeServer {
        FakeServer::start_with_frames(dir, &[models.to_vec()], script)
    }

    /// `frames` is one model list per `GET /models`, in order: the answer to
    /// the n-th GET is frame n, and the last frame answers every GET after it.
    /// Each entry is `(id, status, preset)`, as in [`FakeServer::start_with_presets`].
    pub(crate) fn start_with_frames(
        dir: &Path,
        frames: &[Vec<(&str, &str, &str)>],
        script: Vec<Step>,
    ) -> FakeServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
        let port = listener.local_addr().expect("the port").port();
        let asks = Arc::new(Mutex::new(Vec::new()));
        let shutdown = Arc::new(Mutex::new(false));
        let script = Arc::new(Mutex::new(VecDeque::from(script)));
        let dir = dir.to_path_buf();
        let frames: Vec<Vec<(String, String, String)>> = frames
            .iter()
            .map(|models| {
                models
                    .iter()
                    .map(|(id, s, p)| (id.to_string(), s.to_string(), p.to_string()))
                    .collect()
            })
            .collect();
        let frames = Arc::new(Mutex::new(VecDeque::from(frames)));
        let asks_t = Arc::clone(&asks);
        let shutdown_t = Arc::clone(&shutdown);
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if *shutdown_t.lock().expect("the shutdown lock") {
                    break;
                }
                let Ok(mut stream) = stream else { continue };
                let Some(ask) = read_request(&mut stream) else {
                    continue;
                };
                // Record what arrived before answering: a step that waits
                // (the `Hang`) must not hide the request from a test that
                // reads the asks while it is still waiting.
                asks_t.lock().expect("the asks lock").push(ask.clone());
                let save = ask.path.starts_with("/slots/") && ask.method == "POST";
                if save {
                    let step = script
                        .lock()
                        .expect("the script lock")
                        .pop_front()
                        .unwrap_or(Step::Saves);
                    match step {
                        Step::Reply { status, body } => {
                            reply(&mut stream, status, &body);
                        }
                        Step::Hang => {
                            // The reply never comes: the deadline is the
                            // only way out for the client.
                            let _ = stream.write_all(b"waiting");
                            std::thread::sleep(HANG);
                        }
                        Step::Trickle => {
                            let body = r#"{"saved_slot":0,"n_saved":166000,"filename":"trickle","n_written":2097152}"#.to_string();
                            let text = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                                    body.len()
                                );
                            for byte in text.as_bytes() {
                                // The client giving up is the only end of
                                // this reply: a broken pipe is the signal.
                                if stream.write_all(&[*byte]).is_err() || stream.flush().is_err() {
                                    break;
                                }
                                std::thread::sleep(TRICKLE_GAP);
                            }
                        }
                        Step::SavesEmpty => {
                            let filename = json_field(&ask.body, "filename");
                            let _ = std::fs::write(dir.join(&filename), "");
                            reply(
                                &mut stream,
                                200,
                                &format!(
                                    r#"{{"saved_slot":0,"n_saved":0,"filename":"{filename}","n_written":0}}"#
                                ),
                            );
                        }
                        Step::Saves => {
                            // The engine names the file the request asked
                            // for; the fake writes it the same way, and
                            // answers with the counts of a real save.
                            let filename = json_field(&ask.body, "filename");
                            let dump = dir.join(&filename);
                            let _ = std::fs::write(&dump, "state");
                            reply(
                                &mut stream,
                                200,
                                &format!(
                                    r#"{{"saved_slot":0,"n_saved":166000,"filename":"{filename}","n_written":2097152}}"#
                                ),
                            );
                        }
                    }
                } else {
                    let current = {
                        let mut frames = frames.lock().expect("the frames lock");
                        if frames.len() > 1 {
                            frames.pop_front().unwrap_or_default()
                        } else {
                            frames.front().cloned().unwrap_or_default()
                        }
                    };
                    reply(&mut stream, 200, &model_list(&current));
                }
            }
        });
        FakeServer {
            port,
            asks,
            shutdown,
            thread: Some(thread),
        }
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// The save requests, in the order the server saw them.
    pub(crate) fn asks(&self) -> Vec<Ask> {
        self.asks.lock().expect("the asks lock").clone()
    }

    /// The save requests only, in order.
    pub(crate) fn saves(&self) -> Vec<Ask> {
        self.asks()
            .into_iter()
            .filter(|a| a.path.starts_with("/slots/"))
            .collect()
    }

    /// The `filename` of each save request, in order.
    pub(crate) fn filenames(&self) -> Vec<String> {
        self.saves()
            .iter()
            .map(|a| json_field(&a.body, "filename"))
            .collect()
    }

    pub(crate) fn stop(self) {
        *self.shutdown.lock().expect("the shutdown lock") = true;
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(thread) = self.thread {
            let _ = thread.join();
        }
    }
}

/// The status text that makes [`model_list`] answer a failed load, as
/// llama-server does (`server-models.cpp`, `is_failed`): `value` is `unloaded`,
/// with `failed: true` and the child's `exit_code`. There is no status named
/// `failed`.
pub(crate) const FAILED_LOAD: &str = "unloaded+failed";

/// The `GET /models` answer for `models`: each entry's status is `FAILED_LOAD`
/// (a failed load) or the plain value written as it is.
pub(crate) fn model_list(models: &[(String, String, String)]) -> String {
    let entries: Vec<String> = models
        .iter()
        .map(|(id, status, preset)| {
            // The preset is a JSON string holding the INI text.
            let preset = serde_json::Value::String(preset.clone());
            let status_json = if status == FAILED_LOAD {
                r#""value":"unloaded","failed":true,"exit_code":1"#.to_string()
            } else {
                format!(r#""value":"{status}""#)
            };
            format!(r#"{{"id":"{id}","status":{{{status_json},"preset":{preset}}}}}"#)
        })
        .collect();
    format!(r#"{{"data":[{}]}}"#, entries.join(","))
}

pub(crate) fn reply(stream: &mut TcpStream, status: u16, body: &str) {
    // One write, head and body together: a client that reads the stream in
    // one pass must never see the head of a JSON reply apart from its body.
    let text = format!(
            "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
    let _ = stream.write_all(text.as_bytes());
}

pub(crate) fn json_field(body: &str, key: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get(key).and_then(|f| f.as_str()).map(|f| f.to_string()))
        .unwrap_or_default()
}

pub(crate) fn query_value(query: &str, key: &str) -> String {
    for pair in query.split('&') {
        let mut parts = pair.splitn(2, '=');
        if parts.next() == Some(key) {
            return parts.next().unwrap_or("").to_string();
        }
    }
    String::new()
}

pub(crate) fn read_request(stream: &mut TcpStream) -> Option<Ask> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    let head = loop {
        if stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") {
            break String::from_utf8_lossy(&buf).into_owned();
        }
        if buf.len() > 8192 {
            return None;
        }
    };
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("").trim_end().to_string();
    let mut words = first.split_whitespace();
    let method = words.next().unwrap_or("").to_string();
    let target = words.next().unwrap_or("").to_string();
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.clone(), String::new()),
    };
    let length: usize = head
        .lines()
        .find_map(|l| {
            let (name, value) = l.split_once(':')?;
            if name.trim().eq_ignore_ascii_case("content-length") {
                value.trim().parse().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    if length > 0 {
        stream.read_exact(&mut body).ok()?;
    }
    Some(Ask {
        method,
        path,
        query,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// Every file in `dir`, sorted by name, sidecars included.
pub(crate) fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("read the state dir")
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
        .collect();
    names.sort();
    names
}

/// The files in `dir` except the sidecars, sorted by name. A dump left at its
/// `-partial` name is the point of the tests that read this.
pub(crate) fn dumps(dir: &Path) -> Vec<String> {
    files(dir)
        .into_iter()
        .filter(|n| !n.ends_with("-from"))
        .collect()
}

/// The sidecar beside a dump: the dump's full name and `-from`.
pub(crate) fn sidecar_of(dump: &str) -> String {
    format!("{dump}-from")
}

/// A weights file of `bytes` bytes, the `model` key of a preset.
pub(crate) fn weights(dir: &Path, bytes: usize) -> PathBuf {
    let path = dir.join("Qwen3.8-27B-Q4_K_M.gguf");
    std::fs::write(&path, vec![b'w'; bytes]).expect("write the weights");
    path
}

/// The `status.preset` of a model whose weights are `gguf`, in the INI form
/// llama-server answers: the file the sidecar sizes, a rope and a yarn value
/// it keeps, and a context size and a temperature it leaves out. The values
/// are distinctive, so a substring check cannot match them by chance.
pub(crate) fn preset(gguf: &Path) -> String {
    format!(
        "[Qwen3.8-27B]\nmodel = {}\nrope-freq-base = 31415\nyarn-ext-factor = 0.5\nctx-size = 98765\ntemp = 0.77731\n",
        gguf.display()
    )
}

/// The `status.preset` of a model the router loads at startup.
pub(crate) fn startup_preset(id: &str) -> String {
    format!("[{id}]\nload-on-startup = true\n")
}

pub(crate) fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().expect("tempdir")
}
