//! What a package is named after, the same on every OS: the framework
//! version and the bundled llama.cpp release.

use crate::common::util::{self, cmd, output};
use anyhow::{bail, Context, Result};
use std::path::Path;

/// The framework version = the workspace version of the root Cargo.toml,
/// which every framework crate (pai-core, pai-manager, pai-cli, pai-bff) takes.
pub fn framework() -> Result<String> {
    let path = util::repo_root().join("Cargo.toml");
    let manifest: toml::Table = toml::from_str(&std::fs::read_to_string(&path)?)
        .with_context(|| format!("parsing {}", path.display()))?;
    Ok(manifest
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .with_context(|| {
            format!(
                "could not read [workspace.package] version from {}",
                path.display()
            )
        })?
        .to_string())
}

/// The bundled llama.cpp: its release tag (the build detaches onto it, and
/// `git describe` prefers the annotated vX.Y.Z over the lightweight bNNNN on
/// the same commit). Anything else (a hand-moved HEAD) is refused: packages
/// are built from release tags only. The macOS package phase reads it; Linux
/// and Windows read `llama_build_and_ref`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn llama_build(llama: &Path) -> Result<String> {
    if !llama.join(".git").exists() {
        bail!(
            "no llama.cpp clone at {}. Run cargo run -p xtask -- build first.",
            llama.display()
        );
    }
    let tag = output(cmd("git").arg("-C").arg(llama).args(["describe", "--tags"]))
        .and_then(|s| s.lines().next().map(str::to_string))
        .unwrap_or_default();
    if !util::is_release_tag(&tag) {
        bail!(
            "the llama.cpp clone at {} is not on a release tag (vX.Y.Z): packages are built from release tags only. Run cargo run -p xtask -- build to check out the latest release.",
            llama.display()
        );
    }
    Ok(tag)
}

/// The bundled llama.cpp as the base and the build ref of one clone: a HEAD
/// at an exact `bNNNN` tag takes the newest release tag reachable from it
/// as its base and the tag itself as the ref; a HEAD at a release tag takes
/// the tag with no ref. Anything else (an untagged HEAD) is refused:
/// packages are built from release tags only. The Linux and Windows package
/// phases read it.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn llama_build_and_ref(llama: &Path) -> Result<(String, Option<String>)> {
    if !llama.join(".git").exists() {
        bail!(
            "no llama.cpp clone at {}. Run cargo run -p xtask -- build first.",
            llama.display()
        );
    }
    let exact = output(cmd("git").arg("-C").arg(llama).args([
        "describe",
        "--tags",
        "--exact-match",
        "HEAD",
    ]))
    .unwrap_or_default();
    if util::is_release_tag(&exact) {
        return Ok((exact, None));
    }
    if util::llama_cpp_build_ref(&exact).is_some() {
        let base = output(cmd("git").arg("-C").arg(llama).args([
            "describe",
            "--tags",
            "--abbrev=0",
            "--match",
            "v[0-9]*",
        ]))
        .unwrap_or_default();
        if util::is_release_tag(&base) {
            return Ok((base, Some(exact)));
        }
    }
    bail!(
        "the llama.cpp clone at {} is not on a release tag (vX.Y.Z): packages are built from release tags only. Run cargo run -p xtask -- build to check out the latest release.",
        llama.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    /// A throwaway llama.cpp clone: a git repo with one commit, removed on
    /// drop. Git runs with a fixed identity and no user or system config.
    struct Clone(PathBuf);

    impl Clone {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("xtask-llama-build-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let clone = Clone(dir);
            clone.git(&["init", "-q"]);
            clone.git(&["commit", "-q", "--allow-empty", "-m", "one"]);
            clone
        }

        fn git(&self, args: &[&str]) {
            let ok = Command::new("git")
                .arg("-C")
                .arg(&self.0)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        }
    }

    impl Drop for Clone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// On a release tag (annotated, as llama.cpp tags its releases, beside
    /// the lightweight build tag on the same commit), the clone is named by it.
    #[test]
    fn a_clone_on_a_release_tag_is_named_by_it() {
        let clone = Clone::new("release");
        clone.git(&["tag", "b8000"]);
        clone.git(&["tag", "-a", "v1.2.3", "-m", "v1.2.3"]);
        assert_eq!(llama_build(&clone.0).unwrap(), "v1.2.3");
    }

    /// Every OS's `xtask package` refuses a llama.cpp clone not on a release
    /// tag, and nothing else asks for its name: the clone is refused here,
    /// once, with what to do, instead of being named `b<N>` (or `b0-<sha>`)
    /// for each caller to refuse again. A build tag alone, an -rc, a commit
    /// past the release and no tag at all are each refused.
    #[test]
    fn a_clone_not_on_a_release_tag_is_refused() {
        let build_tag = Clone::new("build-tag");
        build_tag.git(&["tag", "b8000"]);
        let rc = Clone::new("rc");
        rc.git(&["tag", "-a", "v1.2.3-rc1", "-m", "rc"]);
        let past = Clone::new("past");
        past.git(&["tag", "-a", "v1.2.3", "-m", "v1.2.3"]);
        past.git(&["commit", "-q", "--allow-empty", "-m", "two"]);
        let untagged = Clone::new("untagged");
        for clone in [&build_tag, &rc, &past, &untagged] {
            let err = match llama_build(&clone.0) {
                Ok(name) => panic!("{}: named {name:?}, not refused", clone.0.display()),
                Err(e) => format!("{e:#}"),
            };
            assert!(
                err.contains("release") && err.contains("xtask -- build"),
                "{}: the refusal does not say what to do: {err}",
                clone.0.display()
            );
        }
    }

    /// A clone at a build-number tag (an exact `bNNNN` at HEAD): the base
    /// the engine version is stamped from is the newest release tag
    /// reachable from HEAD, the ref the tag itself (`1:{base}+pai{N}+{ref}`,
    /// e.g. clone at b13550 over v1.2.0: `1:1.2.0+pai<N>+b13550`).
    #[test]
    fn a_clone_at_a_build_tag_builds_from_the_newest_release_behind_it() {
        let clone = Clone::new("build-ref");
        clone.git(&["tag", "-a", "v1.1.0", "-m", "v1.1.0"]);
        clone.git(&["commit", "-q", "--allow-empty", "-m", "two"]);
        clone.git(&["tag", "-a", "v1.2.0", "-m", "v1.2.0"]);
        clone.git(&["commit", "-q", "--allow-empty", "-m", "three"]);
        clone.git(&["tag", "b13550"]);
        let (base, build_ref) = llama_build_and_ref(&clone.0).unwrap();
        assert_eq!(base, "v1.2.0");
        assert_eq!(build_ref.as_deref(), Some("b13550"));
    }

    /// A clone on a release tag keeps today's behaviour: the tag is the
    /// base and there is no ref. A day-one guard: the ref path must not
    /// touch it once it lands.
    #[test]
    fn a_clone_on_a_release_tag_builds_without_a_ref() {
        let clone = Clone::new("release-ref");
        clone.git(&["tag", "-a", "v1.2.3", "-m", "v1.2.3"]);
        let (base, build_ref) = llama_build_and_ref(&clone.0).unwrap();
        assert_eq!(base, "v1.2.3");
        assert_eq!(build_ref, None);
    }

    /// Only an exact `bNNNN` tag is a build ref.
    #[test]
    fn only_an_exact_bnnnn_tag_at_the_head_is_a_build_ref() {
        assert_eq!(util::llama_cpp_build_ref("b13550"), Some("b13550"));
        for other in ["v1.2.0", "", "ba1", "b"] {
            assert_eq!(util::llama_cpp_build_ref(other), None, "{other:?}");
        }
    }

    /// A clone past a release without an exact tag keeps today's refusal:
    /// the package run() refuses it, it does not stamp a version.
    #[test]
    fn a_clone_past_a_release_without_an_exact_tag_is_still_refused() {
        let clone = Clone::new("untagged-ref");
        clone.git(&["tag", "-a", "v1.2.3", "-m", "v1.2.3"]);
        clone.git(&["commit", "-q", "--allow-empty", "-m", "two"]);
        let err = match llama_build_and_ref(&clone.0) {
            Ok(pair) => panic!("named {pair:?}, not refused"),
            Err(e) => format!("{e:#}"),
        };
        assert!(err.contains("release"), "{err}");
    }

    /// No clone at all is refused as before.
    #[test]
    fn no_clone_is_refused() {
        let dir =
            std::env::temp_dir().join(format!("xtask-llama-build-none-{}", std::process::id()));
        let err = llama_build(&dir).unwrap_err().to_string();
        assert!(err.contains("no llama.cpp clone"), "{err}");
    }
}
