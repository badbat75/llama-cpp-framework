//! S13e (ARCHITECTURE.md (12), "S13", point 4): a release that changes one of upstream's scripts our
//! build mirrors stops the build. The repository is made here under the temp dir; nothing is built.

use super::patch_tests::{identity, put, run_git};
use super::*;

const HIP: &str = "tools/packaging/build_hip_linux.sh";
const KQP: &str = "tools/packaging/kqp_fix.py";
const PINNED: &str = "v0.2.44";
const NEXT: &str = "v0.2.45";

/// Upstream's scripts at [`PINNED`] and the list that pins them, removed on drop.
struct Scripts {
    root: PathBuf,
}

impl Drop for Scripts {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Scripts {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("s13e-t-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let scripts = Scripts { root };
        let repo = scripts.repo();
        fs::create_dir_all(&repo).unwrap();
        run_git(&repo, &["init", "--quiet"]);
        identity(&repo);
        put(&repo, HIP, "cmake -DONE=1\necho built\n");
        put(&repo, KQP, "print(65)\n");
        scripts.release(PINNED);
        scripts.write_list(&format!(
            "release = \"{PINNED}\"\n\n[scripts]\n\"{HIP}\" = \"{}\"\n\"{KQP}\" = \"{}\"\n",
            scripts.id(PINNED, HIP),
            scripts.id(PINNED, KQP),
        ));
        scripts
    }

    fn repo(&self) -> PathBuf {
        self.root.join("strata")
    }

    fn list(&self) -> PathBuf {
        self.root.join("upstream-scripts.toml")
    }

    fn write_list(&self, text: &str) {
        fs::write(self.list(), text).unwrap();
    }

    fn release(&self, tag: &str) {
        let repo = self.repo();
        run_git(&repo, &["add", "-A"]);
        run_git(&repo, &["commit", "--quiet", "--allow-empty", "-m", tag]);
        run_git(&repo, &["tag", tag]);
    }

    fn id(&self, tag: &str, path: &str) -> String {
        run_git(&self.repo(), &["rev-parse", &format!("{tag}:{path}")])
            .trim()
            .to_string()
    }

    fn check(&self, tag: &str) -> Result<()> {
        check_upstream_scripts(&self.repo(), tag, &self.list())
    }

    fn refusal(&self, tag: &str) -> String {
        format!("{:#}", self.check(tag).expect_err("the build must stop"))
    }
}

fn says(message: &str, wanted: &[&str]) {
    for part in wanted {
        assert!(message.contains(part), "no {part:?} in: {message}");
    }
}

#[test]
fn s13e_a_release_with_the_same_scripts_passes() {
    let scripts = Scripts::new("equal");
    put(&scripts.repo(), "engine/new.cpp", "int main() {}\n");
    scripts.release(NEXT);

    scripts.check(PINNED).expect("the pinned release");
    scripts.check(NEXT).expect("a release that left them alone");
}

/// The tag's content counts, not the files of the checkout.
#[test]
fn s13e_line_endings_and_edits_of_the_working_files_are_not_a_change() {
    let scripts = Scripts::new("working");
    put(&scripts.repo(), HIP, "cmake -DONE=1\r\necho built\r\n");
    put(&scripts.repo(), KQP, "print('patched')\n");

    scripts.check(PINNED).expect("only the working files moved");
}

#[test]
fn s13e_a_changed_script_stops_and_says_what_to_do() {
    let scripts = Scripts::new("changed");
    put(&scripts.repo(), HIP, "cmake -DTWO=1\necho built\n");
    scripts.release(NEXT);
    let (old, new) = (scripts.id(PINNED, HIP), scripts.id(NEXT, HIP));
    // The checkout still holds the old files: the tag asked about is what is compared.
    run_git(
        &scripts.repo(),
        &["checkout", "--quiet", "--detach", PINNED],
    );

    let message = scripts.refusal(NEXT);

    let diff = format!("git diff {old} {new}");
    says(
        &message,
        &[HIP, PINNED, NEXT, &diff, "upstream-scripts.toml"],
    );
    assert!(
        !message.contains(KQP),
        "an unchanged one is named: {message}"
    );
}

#[test]
fn s13e_a_script_that_is_gone_stops_and_is_named() {
    let scripts = Scripts::new("gone");
    fs::remove_file(scripts.repo().join(KQP)).unwrap();
    scripts.release(NEXT);

    let message = scripts.refusal(NEXT);

    says(&message, &[KQP, PINNED, NEXT, "upstream-scripts.toml"]);
}

#[test]
fn s13e_a_list_that_is_missing_or_nonsense_stops() {
    let scripts = Scripts::new("unreadable");
    for text in [
        "not toml [",
        "[scripts]\n",
        "release = \"v0.2.44\"\n",
        // Nothing listed would check nothing.
        "release = \"v0.2.44\"\n\n[scripts]\n",
    ] {
        scripts.write_list(text);
        let message = scripts.refusal(PINNED);
        says(&message, &["upstream-scripts.toml"]);
    }

    fs::remove_file(scripts.list()).unwrap();
    says(&scripts.refusal(PINNED), &["upstream-scripts.toml"]);
}

#[test]
fn s13e_a_script_listed_twice_stops_and_is_named() {
    let scripts = Scripts::new("twice");
    let id = scripts.id(PINNED, HIP);
    scripts.write_list(&format!(
        "release = \"{PINNED}\"\n\n[scripts]\n\"{HIP}\" = \"{id}\"\n\"{HIP}\" = \"{id}\"\n"
    ));

    says(&scripts.refusal(PINNED), &[HIP, "upstream-scripts.toml"]);
}

/// `source` is what both OSes' builds run before any cmake. Its patches do not count as a change.
#[test]
fn s13e_a_changed_script_stops_the_checkout_the_build_starts_from() {
    let scripts = Scripts::new("source");
    let repo = scripts.repo();
    put(
        &repo,
        "engine/CMakeLists.txt",
        "project(strata VERSION 0.2.44 LANGUAGES CXX)\n",
    );
    put(
        &repo,
        "terminal/setup.py",
        "LLAMA_CPP_COMMIT = \"3cf03257f219afbe7334045ff7c6a06ac68c627d\"\n",
    );
    scripts.release("v0.2.44.1");
    let layout = crate::common::strata::layout(&scripts.root.join("build"), crate::Backend::Hip);
    fs::create_dir_all(layout.clone.parent().unwrap()).unwrap();
    let (from, to) = (repo.to_str().unwrap(), layout.clone.to_str().unwrap());
    run_git(&scripts.root, &["clone", "--quiet", from, to]);
    identity(&layout.clone);
    // A patch of ours on a pinned script.
    let patches = scripts.root.join("patches");
    put(&repo, KQP, "print(9)\n");
    put(&patches, "0001-kqp.patch", &run_git(&repo, &["diff"]));
    run_git(&repo, &["checkout", "--quiet", "--", KQP]);
    let build = || source_pinned(&layout, &patches, &scripts.list()).map(|s| s.tag);

    assert_eq!(build().expect("the first build"), "v0.2.44.1");
    assert_eq!(build().expect("over the patched tree"), "v0.2.44.1");

    put(&repo, HIP, "cmake -DTWO=1\n");
    scripts.release(NEXT);
    let message = format!("{:#}", build().expect_err("the build must stop"));
    says(&message, &[HIP, PINNED, NEXT]);
}

/// The list in the repo: every script of point 2 that no longer runs, and those the Windows build
/// was read from. `package_terminal.py` is run, so it is not pinned.
#[test]
fn s13e_the_shipped_list_pins_every_mirrored_script() {
    const MIRRORED: [&str; 22] = [
        "keep_symbols.py",
        "dll_closure.py",
        "build_hip_linux.sh",
        "build_split_hip.sh",
        "build_cuda_linux.sh",
        "shape_build.sh",
        "engine_targets.sh",
        "symbols_build.sh",
        "nemochonk/build.py",
        "collect_libs.py",
        "package_engine.py",
        "nemochonk/verify_pkg.py",
        "elf_check.py",
        "binary_deps.py",
        "lib_notices.py",
        "kqp_fix.py",
        "stage_tuning.py",
        "strata_control/hipblaslt_tuning.py",
        "terminal/tools/hip/build_windows.bat",
        "package_windows.py",
        "build_cuda_windows.py",
        "build_vision_windows.bat",
    ];
    let path = util::repo_root().join(UPSTREAM_SCRIPTS);
    let list: toml::Table = toml::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let release = list["release"].as_str().unwrap_or_default();
    assert!(release.starts_with('v'), "release: {release:?}");
    let scripts = list["scripts"].as_table().expect("[scripts]");

    for name in MIRRORED {
        let pinned = scripts
            .keys()
            .any(|k| k == name || k.ends_with(&format!("/{name}")));
        assert!(pinned, "{name} is not pinned");
    }
    for (path, id) in scripts {
        let id = id.as_str().unwrap_or_default();
        assert!(
            id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "{path}: {id:?}"
        );
        assert!(!path.ends_with("package_terminal.py"), "{path} is run");
    }
}
