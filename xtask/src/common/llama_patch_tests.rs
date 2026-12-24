//! NP: patches/llama.cpp/ is the set of a release tag; any other ref also takes
//! patches/llama.cpp/next/, a file there replacing the base one of its name. The git tests run
//! `apply_patches` on a throwaway repository under the temp dir: nothing reaches the network.

use super::*;
use std::fs;

const BASE: &str = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";
const COMMON: &str = "src/common.cpp";
const GRAPH: &str = "src/graph.cpp";
const ADDED: &str = "src/added.h";
const P1: &str = "0001-common.patch";
const P6: &str = "0006-graph.patch";
const P9: &str = "0009-added.patch";

/// A temp folder holding a clone and a patches folder, removed on drop.
struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8")
}

fn put(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// `BASE` with one line replaced.
fn edit(text: &str, line: &str, with: &str) -> String {
    text.replace(&format!("{line}\n"), &format!("{with}\n"))
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("np-t-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Fixture { root }
    }

    fn clone_dir(&self) -> PathBuf {
        self.root.join("clone")
    }

    fn patches(&self) -> PathBuf {
        self.root.join("patches")
    }

    fn write_patch(&self, rel: &str, text: &str) {
        put(self.patches().join(rel), text);
    }

    fn commit(&self, tag: &str) {
        let dir = self.clone_dir();
        run_git(&dir, &["add", "-A"]);
        run_git(&dir, &["commit", "--quiet", "-m", tag]);
        run_git(&dir, &["tag", tag]);
    }

    /// The patch that writes `text` to `rel` on top of `tag`; the clone is left at `tag`.
    fn patch(&self, tag: &str, rel: &str, text: &str) -> String {
        let dir = self.clone_dir();
        run_git(&dir, &["checkout", "--quiet", "--detach", tag]);
        put(dir.join(rel), text);
        run_git(&dir, &["add", "--intent-to-add", "-A"]);
        let diff = run_git(&dir, &["diff"]);
        run_git(&dir, &["reset", "--quiet", "--hard"]);
        assert!(!diff.is_empty(), "the fixture's patch is empty");
        diff
    }

    /// Tag b100, then tag v1.0.0, which moves the context of the graph hunk, so that a graph
    /// patch of one does not apply to the other. 0001 applies to both; next/ holds the b100
    /// graph patch and one that adds a file.
    fn llama(name: &str) -> Self {
        let f = Fixture::new(name);
        let dir = f.clone_dir();
        fs::create_dir_all(&dir).unwrap();
        run_git(&dir, &["init", "--quiet"]);
        for (key, value) in [
            ("user.name", "np"),
            ("user.email", "np@invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            run_git(&dir, &["config", key, value]);
        }
        put(dir.join(COMMON), BASE);
        put(dir.join(GRAPH), BASE);
        f.commit("b100");
        put(dir.join(GRAPH), &edit(BASE, "c", "released"));
        f.commit("v1.0.0");
        f.write_patch(P1, &f.patch("b100", COMMON, &edit(BASE, "b", "common")));
        let release = edit(&edit(BASE, "c", "released"), "e", "base");
        f.write_patch(P6, &f.patch("v1.0.0", GRAPH, &release));
        let nightly = f.patch("b100", GRAPH, &edit(BASE, "e", "next"));
        f.write_patch(&format!("next/{P6}"), &nightly);
        f.write_patch(&format!("next/{P9}"), &f.patch("b100", ADDED, "added\n"));
        f
    }

    fn apply(&self, reference: &str) -> Result<()> {
        apply_patches(&self.clone_dir(), &self.patches(), reference)
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.clone_dir().join(rel)).unwrap()
    }

    fn assert_release_tree(&self, step: &str) {
        assert_eq!(self.read(COMMON), edit(BASE, "b", "common"), "{step}");
        let graph = edit(&edit(BASE, "c", "released"), "e", "base");
        assert_eq!(self.read(GRAPH), graph, "{step}");
        assert!(
            !self.clone_dir().join(ADDED).exists(),
            "{step}: next/ left a file"
        );
        self.assert_no_stash(step);
    }

    fn assert_nightly_tree(&self, step: &str) {
        assert_eq!(self.read(COMMON), edit(BASE, "b", "common"), "{step}");
        assert_eq!(self.read(GRAPH), edit(BASE, "e", "next"), "{step}");
        assert_eq!(self.read(ADDED), "added\n", "{step}");
        self.assert_no_stash(step);
    }

    fn assert_no_stash(&self, step: &str) {
        let stashed = run_git(&self.clone_dir(), &["stash", "list"]);
        assert_eq!(stashed, "", "{step}: the other set's patches were stashed");
    }
}

/// The set of `reference`, as paths relative to the patches folder.
fn set_of(dir: &Path, reference: &str) -> Vec<String> {
    patch_set(dir, reference)
        .iter()
        .map(|p| {
            let rel = p.strip_prefix(dir).expect("a patch of the folder");
            rel.to_string_lossy().replace('\\', "/")
        })
        .collect()
}

fn set_folder(name: &str) -> Fixture {
    let f = Fixture::new(name);
    for rel in [
        "0001-a.patch",
        "0006-b.patch",
        "0008-c.patch",
        "next/0003-d.patch",
        "next/0006-b.patch",
        "next/0009-e.patch",
        "next/README.md",
    ] {
        f.write_patch(rel, "x\n");
    }
    f
}

#[test]
fn np_a_release_tag_takes_the_base_folder_only() {
    let f = set_folder("set-release");

    assert_eq!(
        set_of(&f.patches(), "v1.2.0"),
        ["0001-a.patch", "0006-b.patch", "0008-c.patch"]
    );
}

#[test]
fn np_any_other_ref_takes_next_too_replacing_by_name_in_name_order() {
    let f = set_folder("set-other");

    for reference in ["b13550", "master", "0123abc", "v1.2.0-rc1"] {
        assert_eq!(
            set_of(&f.patches(), reference),
            [
                "0001-a.patch",
                "next/0003-d.patch",
                "next/0006-b.patch",
                "0008-c.patch",
                "next/0009-e.patch",
            ],
            "{reference}"
        );
    }
}

#[test]
fn np_each_change_of_set_leaves_no_trace_of_the_other_and_stashes_nothing() {
    let f = Fixture::llama("round-trip");

    f.apply("b100").expect("the nightly");
    f.assert_nightly_tree("b100");
    f.apply("v1.0.0").expect("then the release");
    f.assert_release_tree("v1.0.0 after b100");
    f.apply("b100").expect("then the nightly again");
    f.assert_nightly_tree("b100 after v1.0.0");
}

/// A release commit carries a bNNNN tag too: HEAD does not move between the two names.
#[test]
fn np_a_release_tag_drops_the_next_patches_even_when_head_stays() {
    let f = Fixture::llama("same-commit");
    // Only the added file: nothing else differs between the two sets.
    fs::remove_file(f.patches().join("next").join(P6)).unwrap();
    run_git(&f.clone_dir(), &["tag", "b101", "v1.0.0"]);
    f.apply("b101").expect("under the nightly name");
    assert_eq!(f.read(ADDED), "added\n");

    f.apply("v1.0.0").expect("under the release name");

    f.assert_release_tree("v1.0.0 after b101");
}

#[test]
fn np_a_next_patch_that_does_not_apply_stops_the_build_and_is_named() {
    let f = Fixture::llama("stale");
    let stale = fs::read_to_string(f.patches().join(P6)).unwrap();
    f.write_patch(&format!("next/{P6}"), &stale);

    let err = format!("{:#}", f.apply("b100").expect_err("the build must stop"));

    assert!(err.contains(P6), "not named: {err}");
    assert!(err.contains("neither direction"), "another failure: {err}");
}

#[test]
fn np_the_repo_keeps_the_graph_patches_where_their_refs_take_them() {
    let dir = util::repo_root().join("patches/llama.cpp");
    let six = "0006-qwen4exp-mtp-graph-realloc.patch";
    let nine = "0009-nemochonk-graph-realloc.patch";

    assert!(dir.join(six).is_file(), "the base folder lacks {six}");
    assert!(!dir.join(nine).exists(), "{nine} is not for a release tag");
    assert!(dir.join("next").join(nine).is_file(), "next/ lacks {nine}");
    assert!(dir.join("next").join(six).is_file(), "next/ lacks {six}");
}
