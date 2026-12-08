//! K1 (ARCHITECTURE.md "(11) The projector and the draft from the main model's
//! repo", (b)): the manager binds a model profile's `mmproj-url` to its derived
//! `mmproj` on both write paths, `write_file` of `models.ini` and
//! `create_model_profile`. A bad pair is refused before any byte is written.
//! CM4 (decision 6): `mmproj-url` is a download key, so every write holding it is
//! refused with `model-profile-download-key` before the pair is judged; the
//! `no-mmproj` cases, which hold no URL, still reach the projector rules.
//!
//! The phase redirects the data root and runs as an isolated test (`mod.rs`).

use crate::manager::service::fakes::{
    FakeAuthority, FakeGpus, FakeGroup, FakeResolver, FakeService,
};
use crate::manager::service::{write_gguf_kv, Caller, Manager, ManagerError, UnitState};
use std::path::PathBuf;

const POOL: &str = "models.ini";
const KEY: &str = "model-profile-download-key";
const URL: &str = "https://huggingface.co/org/repo/resolve/main/mmproj-F16.gguf";

fn manager() -> Manager<FakeService, FakeAuthority, FakeResolver> {
    let service = FakeService {
        state: UnitState::Inactive,
        ..FakeService::new()
    };
    Manager::new(service, FakeAuthority::new(true), FakeResolver::lan())
        .with_group(FakeGroup::new())
        .with_gpus(FakeGpus::new(&[("CUDA0", 400_000)]))
}

/// A refusal of the download-key rule (CM4), whatever its values.
fn download_key(answer: &Result<(), ManagerError>) -> bool {
    matches!(answer, Err(ManagerError::Invalid(r)) if r.key == KEY)
}

/// E2E phase: K1 (b). A save or a create holding `mmproj-url` is refused with the
/// download-key refusal (CM4, decision 6), whatever its `mmproj`: a URL alone, a
/// wrong `mmproj`, a URL off huggingface.co, and the derived pair. `no-mmproj =
/// true` beside a projector still reaches the projector rules, and `no-mmproj =
/// true` alone lands; nothing is written by a refused write.
pub(crate) fn k1_projector_binding_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let m = manager();
    let models = PathBuf::from(m.models_dir());
    let derived = models
        .join("mmprojs")
        .join("org")
        .join("repo")
        .join("mmproj-F16.gguf");
    std::fs::create_dir_all(derived.parent().expect("a folder")).expect("models folder");
    let model = models.join("alpha.gguf");
    let kv = [("llama.context_length", 4096u32)];
    let tensors = [("token_embd.weight", 1u64 << 20)];
    write_gguf_kv(&model, "llama", &kv, &tensors);
    write_gguf_kv(&derived, "llama", &kv, &tensors);
    let model = model.to_string_lossy().into_owned();
    let derived = derived.to_string_lossy().into_owned();
    let alice = Caller(":1.42".into());
    let read = || std::fs::read_to_string(sys.join(POOL)).ok();
    let write = |lines: &str| {
        m.write_file(
            &alice,
            POOL,
            &format!("[qwen]\nmodel = {model}\n{lines}"),
            false,
        )
    };

    // ── 1. A URL with no `mmproj` is refused: the pair is bound, not the URL.
    let before = read();
    let answer = write(&format!("mmproj-url = {URL}\n"));
    assert!(
        download_key(&answer),
        "K1 1: a projector URL with no derived mmproj is refused as {KEY}: {answer:?}"
    );
    assert_eq!(read(), before, "K1 1: nothing is written");

    // ── 2. A `mmproj` other than the derived path is refused beside the URL.
    let answer = write(&format!("mmproj-url = {URL}\nmmproj = {model}\n"));
    assert!(
        download_key(&answer),
        "K1 2: a mmproj that is not the derived path is refused: {answer:?}"
    );
    assert_eq!(read(), before, "K1 2: nothing is written");

    // ── 3. A URL off huggingface.co, with the derived path, is refused.
    let off = URL.replace("huggingface.co", "evil.example");
    let answer = write(&format!("mmproj-url = {off}\nmmproj = {derived}\n"));
    assert!(
        download_key(&answer),
        "K1 3: a URL that is not huggingface.co is refused: {answer:?}"
    );
    assert_eq!(read(), before, "K1 3: nothing is written");

    // ── 4. `no-mmproj = true` beside a projector is refused (the projector named).
    let lines = format!("no-mmproj = true\nmmproj = {derived}\n");
    let answer = write(&lines);
    assert!(
        matches!(
            &answer,
            Err(ManagerError::Invalid(r))
                if r.key == "model-profile-projector-off" && r.values == [derived.as_str()]
        ),
        "K1 4: no-mmproj = true beside a projector is refused as \
         model-profile-projector-off naming the projector: {lines:?} gave {answer:?}"
    );
    assert_eq!(read(), before, "K1 4: nothing is written for {lines:?}");
    // ── 4b. `no-mmproj = true` beside a URL: the download key answers.
    let answer = write(&format!("no-mmproj = true\nmmproj-url = {URL}\n"));
    assert!(
        download_key(&answer),
        "K1 4b: a URL beside no-mmproj is refused as a download key: {answer:?}"
    );
    assert_eq!(read(), before, "K1 4b: nothing is written");

    // ── 5. The derived pair is refused too: the URL is a download key (CM4), so
    // the pair no longer lands from a save.
    let answer = write(&format!("mmproj-url = {URL}\nmmproj = {derived}\n"));
    assert!(
        download_key(&answer),
        "K1 5: a URL with its derived mmproj is refused as a download key: {answer:?}"
    );
    assert_eq!(read(), before, "K1 5: nothing is written");

    // ── 6. `no-mmproj = true` alone lands: no projector is named.
    assert_eq!(
        m.write_file(
            &alice,
            POOL,
            &format!("[qwen]\nmodel = {model}\nno-mmproj = true\n"),
            false
        ),
        Ok(()),
        "K1 6: no-mmproj = true with no projector lands"
    );

    // ── 7. The create path judges the same rule: a URL alone is refused.
    let values = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    };
    let answer = m.create_model_profile(
        &alice,
        "copy",
        "",
        &values(&[("model", model.as_str()), ("mmproj-url", URL)]),
    );
    assert!(
        download_key(&answer),
        "K1 7: CreateModelProfile refuses a projector URL with no derived mmproj: {answer:?}"
    );
    let answer = m.create_model_profile(
        &alice,
        "copy",
        "",
        &values(&[
            ("model", model.as_str()),
            ("mmproj-url", URL),
            ("mmproj", derived.as_str()),
        ]),
    );
    assert!(
        download_key(&answer),
        "K1 7: CreateModelProfile refuses the good pair as a download key: {answer:?}"
    );
}

/// E2E phase: K1 (b), the changed-sections rule. A pair already on disk that is
/// stale (its `mmproj` is not the derived path) blocks no save of ANOTHER
/// section; a save that changes that section itself is still refused, nothing
/// written.
pub(crate) fn k1_projector_stale_pair_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let m = manager();
    let models = PathBuf::from(m.models_dir());
    std::fs::create_dir_all(&models).expect("models folder");
    let model = models.join("alpha.gguf");
    write_gguf_kv(
        &model,
        "llama",
        &[("llama.context_length", 4096u32)],
        &[("token_embd.weight", 1u64 << 20)],
    );
    let model = model.to_string_lossy().into_owned();
    let old = models.join("clip-old.gguf").to_string_lossy().into_owned();
    let stale = format!("[qwen]\nmodel = {model}\nmmproj-url = {URL}\nmmproj = {old}\n");
    std::fs::write(sys.join(POOL), &stale).expect("the stale pool");
    let alice = Caller(":1.42".into());

    // ── A1. A new section lands while `[qwen]`'s stale pair stays on disk.
    let answer = m.write_file(
        &alice,
        POOL,
        &format!("{stale}\n[other]\nmodel = {model}\n"),
        false,
    );
    assert_eq!(
        answer,
        Ok(()),
        "K1 A1: a save of another section is not blocked by a stale pair it does not change"
    );
    assert!(
        std::fs::read_to_string(sys.join(POOL)).is_ok_and(|t| t.contains("[other]")),
        "K1 A1: the new section is written"
    );

    // ── A2. Changing `[qwen]` itself, the stale pair still in it, is refused.
    let before = std::fs::read_to_string(sys.join(POOL)).ok();
    let answer = m.write_file(
        &alice,
        POOL,
        &format!("[qwen]\nmodel = {model}\nmmproj-url = {URL}\nmmproj = {old}\nctx-size = 4096\n"),
        false,
    );
    assert!(
        download_key(&answer),
        "K1 A2: a change of the stale section is refused as {KEY}: {answer:?}"
    );
    assert_eq!(
        std::fs::read_to_string(sys.join(POOL)).ok(),
        before,
        "K1 A2: nothing is written"
    );
}
