//! SH11c (ARCHITECTURE.md (11)(f)1): `xtask build llama.cpp` stops when the
//! clone lacks a text the speeds are read from. A throwaway tree stands for the
//! clone.

use super::llama::check_speed_texts;
use pai_core::speeds::{LLAMA_EVAL, LLAMA_PROMPT, LLAMA_SPEED_TEXTS};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A temporary folder, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "xtask-sh11c-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Dir(p)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const FILES: [&str; 3] = ["server-context.cpp", "server-models.cpp", "server-common.h"];

/// A clone whose three files hold the texts, spread over them, `without` out
/// of every one.
fn clone(without: Option<&str>) -> Dir {
    let dir = Dir::new();
    let server = dir.path().join("tools/server");
    std::fs::create_dir_all(&server).unwrap();
    let kept: Vec<&str> = LLAMA_SPEED_TEXTS
        .iter()
        .copied()
        .filter(|t| Some(*t) != without)
        .collect();
    for (i, file) in FILES.iter().enumerate() {
        let text: String = kept
            .iter()
            .skip(i)
            .step_by(FILES.len())
            .map(|t| format!("    \"{t}\"\n"))
            .collect();
        std::fs::write(server.join(file), text).unwrap();
    }
    dir
}

#[test]
fn sh11c_a_clone_without_one_of_the_texts_stops_the_build_and_names_it() {
    for text in LLAMA_SPEED_TEXTS {
        let dir = clone(Some(text));
        let err = check_speed_texts(dir.path())
            .expect_err(&format!("no stop without {text:?}"))
            .to_string();
        assert!(err.contains(text), "{text:?} is not named: {err}");
    }
}

/// The reading's line holds `eval time = ` too: it is no line of the writing's.
#[test]
fn sh11c_eval_time_is_missed_with_the_prompt_line_still_there() {
    let dir = clone(Some(LLAMA_EVAL));
    let sources: String = FILES
        .iter()
        .map(|f| std::fs::read_to_string(dir.path().join("tools/server").join(f)).unwrap())
        .collect();
    assert!(sources.contains(LLAMA_PROMPT), "the control");
    let err = check_speed_texts(dir.path())
        .expect_err("no stop")
        .to_string();
    assert!(err.contains(&format!("{LLAMA_EVAL:?}")), "{err}");
    assert!(!err.contains(LLAMA_PROMPT), "{err}");
}

#[test]
fn sh11c_a_clone_with_every_text_goes_on() {
    check_speed_texts(clone(None).path()).unwrap();
}

#[test]
fn sh11c_a_clone_without_the_server_sources_stops() {
    let dir = Dir::new();
    assert!(check_speed_texts(dir.path()).is_err());
}

/// The check is part of the build's path on every OS.
#[test]
fn sh11c_the_checkout_of_llama_cpp_runs_the_check() {
    let shared = include_str!("llama.rs");
    let checkout = shared
        .split_once("pub fn checkout(")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .map(|(body, _)| body)
        .expect("checkout()");
    let each_os = [
        include_str!("../linux/build_llama.rs"),
        include_str!("../windows/build_llama.rs"),
        include_str!("../macos/build_llama.rs"),
    ];
    let call = "check_speed_texts(";
    assert!(
        checkout.contains(call) || each_os.iter().all(|s| s.contains(call)),
        "nothing calls check_speed_texts"
    );
}
