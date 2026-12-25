//! Paths, processes and version comparison shared by every phase.

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::ffi::OsStr;
#[cfg(not(windows))]
use std::path::Component;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The repository root: the parent of this crate.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the repo root")
        .to_path_buf()
}

/// "linux", "windows" or "macos": the per-OS level of build/ and of the dist
/// layout.
pub const OS_DIR: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "macos"
} else {
    "linux"
};

/// The build dir nothing records: `build/<os>`, everything this OS generates,
/// never shared with the other. Also the home of the build config file, which
/// cannot sit inside the dir it names.
#[cfg(not(target_os = "macos"))]
pub fn default_build_dir() -> PathBuf {
    repo_root().join("build").join(OS_DIR)
}

/// Everything this OS generates: the dir `xtask configure --build-dir`
/// recorded in the build config, else `build/<os>`. The llama.cpp clone, its
/// CMake tree, the sccache dir, the cargo target dir and the package staging
/// sit under it, so the one record moves the whole build; `dist/` does not.
pub fn build_root() -> PathBuf {
    resolve_build_root(&repo_root(), &recorded_build_dir())
}

/// The `build_dir` this OS's build config records: blank with no config, and
/// on macOS, where the flag is not recorded.
fn recorded_build_dir() -> String {
    // A config that cannot be read is no answer at all: the default root
    // keeps every phase running, and the phase that needs the config
    // reports its own gap.
    #[cfg(target_os = "linux")]
    if let Some(c) = crate::linux::config::load_optional().ok().flatten() {
        return c.build_dir;
    }
    #[cfg(windows)]
    if let Some(c) = crate::windows::WinConfig::load_optional().ok().flatten() {
        return c.build_dir;
    }
    String::new()
}

/// The build root a config's `build_dir` value names: blank is unset, so
/// `build/<os>`; a relative path counts from `repo`.
pub fn resolve_build_root(repo: &Path, build_dir: &str) -> PathBuf {
    if build_dir.is_empty() {
        return repo.join("build").join(OS_DIR);
    }
    let p = Path::new(build_dir);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo.join(p)
    }
}

/// The cargo target dir of a build root: always `<build root>/cargo-target`.
/// The exported `CARGO_TARGET_DIR` is ignored: letting it win sends
/// `xtask build`'s binaries where `xtask package` does not look. The seam
/// takes only the build root; the ignore is pinned at the caller, which
/// never reads the exported variable (bd1_the_build_sets_cargo_target_dir_
/// from_the_build_root in common/configurator.rs's tests).
pub fn resolve_cargo_target_dir(build_root: &Path) -> PathBuf {
    build_root.join("cargo-target")
}

/// The user's home directory (USERPROFILE on Windows).
pub fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    PathBuf::from(std::env::var_os(var).unwrap_or_default())
}

/// An absolute, normalized path (`[IO.Path]::GetFullPath`): relative to the
/// current directory, `.` and `..` folded, no symlink resolved. Not
/// canonicalize(), which returns a `\\?\` verbatim path on Windows that
/// cmake, clang and the config file would all carry along.
#[cfg(windows)]
pub fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// An absolute, normalized path (`readlink -m`): relative to the current
/// directory, symlinks of the existing part resolved, `..` folded.
#[cfg(not(windows))]
pub fn absolute(p: &Path) -> PathBuf {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    if let Ok(c) = joined.canonicalize() {
        return c;
    }
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    match (out.parent(), out.file_name()) {
        (Some(parent), Some(name)) if parent != out => match parent.canonicalize() {
            Ok(p) => p.join(name),
            Err(_) => out,
        },
        _ => out,
    }
}

/// The first executable named `name` on PATH. On Windows a bare name also
/// matches `<name>.exe`, `.cmd` and `.bat` (npm is `npm.cmd`), as the shell
/// would resolve it.
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: &[&str] = if cfg!(windows) && Path::new(name).extension().is_none() {
        &["exe", "cmd", "bat"]
    } else {
        &[""]
    };
    std::env::split_paths(&path)
        .flat_map(|d| {
            exts.iter().map(move |e| {
                if e.is_empty() {
                    d.join(name)
                } else {
                    d.join(name).with_extension(e)
                }
            })
        })
        .find(|p| is_executable(p))
}

#[cfg(unix)]
pub fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}
#[cfg(not(unix))]
pub fn is_executable(p: &Path) -> bool {
    p.is_file()
}

/// Puts `dir` in front of PATH, for this process and its children, unless it
/// is already on it (`only_if_absent`).
pub fn path_prepend(dir: &Path, only_if_absent: bool) {
    let cur = std::env::var_os("PATH").unwrap_or_default();
    let mut parts: Vec<PathBuf> = std::env::split_paths(&cur).collect();
    if only_if_absent && parts.iter().any(|p| p == dir) {
        return;
    }
    parts.insert(0, dir.to_path_buf());
    if let Ok(joined) = std::env::join_paths(parts) {
        std::env::set_var("PATH", joined);
    }
}

pub fn cmd<S: AsRef<OsStr>>(program: S) -> Command {
    Command::new(program)
}

/// A Command for a child that asks the dynamic loader where a library is
/// (`ldd`): LD_LIBRARY_PATH is removed from its environment, so the answer
/// comes from the file's RUNPATH. `ldd` honours the caller's LD_LIBRARY_PATH,
/// so a shell exporting another dist moves the answer out of the dist this
/// build is configured with. Unix only: LD_LIBRARY_PATH is the loader variable
/// of the Linux package phase, its only caller.
#[cfg(any(target_os = "linux", all(unix, test)))]
pub fn cmd_without_ld_library_path<S: AsRef<OsStr>>(program: S) -> Command {
    let mut c = Command::new(program);
    c.env_remove("LD_LIBRARY_PATH");
    c
}

fn describe(c: &Command) -> String {
    let mut s = c.get_program().to_string_lossy().into_owned();
    for a in c.get_args() {
        s.push(' ');
        s.push_str(&a.to_string_lossy());
    }
    s
}

/// Runs with inherited stdio; an error when it cannot start or fails.
pub fn run(c: &mut Command) -> Result<()> {
    let status = c
        .status()
        .with_context(|| format!("cannot run {}", describe(c)))?;
    if !status.success() {
        bail!("{} failed ({status})", describe(c));
    }
    Ok(())
}

/// Did it run and succeed? Output discarded: a failure is an answer here.
pub fn succeeds(c: &mut Command) -> bool {
    c.stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// stdout of a successful run, trimmed; None when it fails or cannot start.
/// stderr is discarded.
pub fn output(c: &mut Command) -> Option<String> {
    let out = c.stderr(Stdio::null()).stdin(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Version order as `sort -V` sees it: digit runs compared as numbers, the
/// rest as text, so 1.4.10 outranks 1.4.9 and v0.10.0 outranks v0.2.0.
pub fn vercmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        match (a.is_empty(), b.is_empty()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        let da = a[0].is_ascii_digit();
        let db = b[0].is_ascii_digit();
        if da && db {
            let na = a.iter().take_while(|c| c.is_ascii_digit()).count();
            let nb = b.iter().take_while(|c| c.is_ascii_digit()).count();
            let (ra, rb) = (&a[..na], &b[..nb]);
            let ta = trim_zeros(ra);
            let tb = trim_zeros(rb);
            let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
            if o != Ordering::Equal {
                return o;
            }
            a = &a[na..];
            b = &b[nb..];
        } else if da != db {
            return if da {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        } else {
            let na = a.iter().take_while(|c| !c.is_ascii_digit()).count();
            let nb = b.iter().take_while(|c| !c.is_ascii_digit()).count();
            let o = a[..na].cmp(&b[..nb]);
            if o != Ordering::Equal {
                return o;
            }
            a = &a[na..];
            b = &b[nb..];
        }
    }
}

fn trim_zeros(d: &[u8]) -> &[u8] {
    let n = d.iter().take_while(|c| **c == b'0').count();
    &d[n..]
}

/// Is `a` strictly newer than `b`? A leading `N:` is an epoch (Debian
/// Policy 5.6.12, rpm-version(7)), compared first; none counts as 0.
pub fn version_gt(a: &str, b: &str) -> bool {
    let (ea, ra) = epoch(a);
    let (eb, rb) = epoch(b);
    a != b && ea.cmp(&eb).then_with(|| vercmp(ra, rb)) == Ordering::Greater
}

/// The epoch of a version and the rest: `1:1.0.0+pai1` is (1, `1.0.0+pai1`).
fn epoch(v: &str) -> (u64, &str) {
    v.split_once(':')
        .and_then(|(e, rest)| e.parse().ok().map(|e| (e, rest)))
        .unwrap_or((0, v))
}

/// `^[0-9]+(\.[0-9]+)+$`
pub fn is_dotted_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
}

/// `^v[0-9]+\.[0-9]+\.[0-9]+$`: a llama.cpp release tag, not a bNNNN
/// nightly, not a -rc.
pub fn is_release_tag(s: &str) -> bool {
    s.strip_prefix('v')
        .map(|v| v.split('.').count() == 3 && is_dotted_version(v))
        .unwrap_or(false)
}

/// The build ref of a tag, the one a package of a build number carries:
/// `Some(tag)` only for an exact `bNNNN` tag, `None` for a release tag
/// (`vX.Y.Z`) or anything else.
pub fn llama_cpp_build_ref(tag: &str) -> Option<&str> {
    tag.strip_prefix('b')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then_some(tag)
}

/// Every `<prefix>X.Y.Z<suffix>` in `text`, strictly three numeric fields,
/// returned as (version, whole match).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn scan_versions(text: &str, prefix: &str, suffix: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(prefix) {
        let after = &rest[i + prefix.len()..];
        let ver_len = after
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(after.len());
        // The version ends where the suffix starts; trailing dots belong to it.
        if let Some(n) = (1..=ver_len).find(|&n| after[n..].starts_with(suffix)) {
            let v = &after[..n];
            if v.split('.').count() == 3 && is_dotted_version(v) {
                found.push((v.to_string(), format!("{prefix}{v}{suffix}")));
            }
        }
        rest = &rest[i + prefix.len()..];
    }
    found
}

/// The newest llama.cpp RELEASE tag of a clone: the highest vX.Y.Z among the
/// tags reachable from origin/master (--merged for reachability, version
/// order so v0.10.0 outranks v0.2.0, the strict pattern so a -rc pre-release
/// is not mistaken for a release and the bNNNN nightlies never count).
pub fn newest_release_tag(clone: &Path) -> Option<String> {
    let tags = output(cmd("git").arg("-C").arg(clone).args([
        "tag",
        "--list",
        "v[0-9]*",
        "--merged",
        "origin/master",
    ]))?;
    tags.lines()
        .map(str::trim)
        .filter(|t| is_release_tag(t))
        .max_by(|a, b| vercmp(a, b))
        .map(str::to_string)
}

/// `du -sm`/`du -sk`: what the scripts have always reported.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn du(flag: &str, p: &Path) -> String {
    output(cmd("du").arg(flag).arg(p))
        .and_then(|s| s.split_whitespace().next().map(str::to_string))
        .unwrap_or_else(|| "?".into())
}

/// Removes a file or a directory tree, if there is one.
pub fn remove_all(p: &Path) -> Result<()> {
    match std::fs::symlink_metadata(p) {
        Err(_) => Ok(()),
        Ok(m) if m.is_dir() => {
            std::fs::remove_dir_all(p).with_context(|| format!("removing {}", p.display()))
        }
        Ok(_) => std::fs::remove_file(p).with_context(|| format!("removing {}", p.display())),
    }
}

/// Is `want` the SHA-256 of the file? No, for a file that cannot be read.
pub fn sha256_matches(p: &Path, want: &str) -> bool {
    let Ok(mut f) = std::fs::File::open(p) else {
        return false;
    };
    let mut h = Sha256::new();
    if std::io::copy(&mut f, &mut h).is_err() {
        return false;
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    got.eq_ignore_ascii_case(want)
}

/// The first `gfx<alnum>+` in a file name.
#[cfg(any(not(target_os = "macos"), test))]
pub fn gfx_arch(name: &str) -> Option<&str> {
    let mut from = 0;
    while let Some(i) = name[from..].find("gfx") {
        let start = from + i;
        let tail = &name[start + 3..];
        let n = tail
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric())
            .count();
        if n > 0 {
            return Some(&name[start..start + 3 + n]);
        }
        from = start + 3;
    }
    None
}

/// The file name of a path or URL, as text.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn basename(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

/// All the logical cores but two, which stay free during the long CUDA/HIP
/// compiles; at least one job.
pub fn default_build_jobs() -> u32 {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1);
    jobs_for(cores)
}

fn jobs_for(cores: u32) -> u32 {
    cores.saturating_sub(2).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_jobs_leave_two_cores_free() {
        assert_eq!(jobs_for(24), 22);
        assert_eq!(jobs_for(3), 1);
        assert_eq!(jobs_for(2), 1);
        assert_eq!(jobs_for(1), 1);
    }

    #[test]
    fn version_order() {
        assert!(version_gt("1.4.10", "1.4.9"));
        assert!(version_gt("v0.10.0", "v0.2.0"));
        assert!(!version_gt("1.0", "1.0"));
        assert!(version_gt(
            "2.2.0+llama.cpp.v0.10.0-1",
            "2.2.0+llama.cpp.v0.7.0-1"
        ));
        assert!(version_gt(
            "2.2.1+llama.cpp.v0.1.0-1",
            "2.2.0+llama.cpp.v0.9.0-1"
        ));
    }

    #[test]
    fn release_tags() {
        assert!(is_release_tag("v0.8.0"));
        assert!(!is_release_tag("v0.8.0-rc1"));
        assert!(!is_release_tag("b10566"));
        assert!(!is_release_tag("v0.8"));
    }

    #[test]
    fn scans_strict_versions() {
        let page = r#"x therock-dist-linux-multiarch-10.1.0.tar.gz y therock-dist-linux-multiarch-10.1.0a20260831.tar.gz
                      therock-dist-linux-multiarch-tests-10.2.0.tar.gz therock-dist-linux-multiarch-7.14.0.tar.gz"#;
        let v: Vec<String> = scan_versions(page, "therock-dist-linux-multiarch-", ".tar.gz")
            .into_iter()
            .map(|(v, _)| v)
            .collect();
        assert_eq!(v, ["10.1.0", "7.14.0"]);
        let idx = "redistrib_13.4.3.json redistrib_13.0.json";
        assert_eq!(
            scan_versions(idx, "redistrib_", ".json")[0].1,
            "redistrib_13.4.3.json"
        );
    }

    /// The runtime lookup of the Linux package phase resolves by the file's
    /// RUNPATH: the command built to ask the dynamic loader carries
    /// LD_LIBRARY_PATH as a removal (`(key, None)` in `get_envs`), and the
    /// plain `cmd` keeps the caller's environment untouched for every other
    /// command.
    #[cfg(unix)]
    #[test]
    fn the_loader_lookup_removes_ld_library_path() {
        let envs = |c: &mut Command| -> Vec<(String, Option<String>)> {
            c.get_envs()
                .map(|(k, v)| {
                    (
                        k.to_string_lossy().into_owned(),
                        v.map(|v| v.to_string_lossy().into_owned()),
                    )
                })
                .collect()
        };
        assert_eq!(
            envs(&mut cmd_without_ld_library_path("ldd")),
            vec![("LD_LIBRARY_PATH".to_string(), None)],
            "the loader lookup must remove LD_LIBRARY_PATH from its environment"
        );
        assert!(
            envs(&mut cmd("ldd")).is_empty(),
            "cmd() must not change the environment: the removal belongs to the loader lookup alone"
        );
    }

    /// What the child of that command really sees: no LD_LIBRARY_PATH, while
    /// a plain command of the same parent still inherits it (the control, so
    /// the test cannot pass on a harness where the variable is simply unset).
    #[cfg(unix)]
    #[test]
    fn the_loader_lookup_child_sees_no_ld_library_path() {
        let saved = std::env::var_os("LD_LIBRARY_PATH");
        std::env::set_var("LD_LIBRARY_PATH", std::env::temp_dir());
        let inherited = output(&mut cmd("env"));
        let clean = output(&mut cmd_without_ld_library_path("env"));
        match saved {
            Some(v) => std::env::set_var("LD_LIBRARY_PATH", v),
            None => std::env::remove_var("LD_LIBRARY_PATH"),
        }
        assert!(
            inherited
                .as_deref()
                .is_some_and(|s| s.contains("LD_LIBRARY_PATH=")),
            "the control failed: a plain command does not inherit LD_LIBRARY_PATH: {inherited:?}"
        );
        let seen = clean
            .as_deref()
            .map(|s| {
                s.lines()
                    .filter(|l| l.starts_with("LD_LIBRARY_PATH="))
                    .count()
            })
            .unwrap_or(usize::MAX);
        assert_eq!(
            seen, 0,
            "the child of the loader lookup still sees LD_LIBRARY_PATH (env not runnable: usize::MAX)"
        );
    }

    // ── BD1: a configurable build dir (PLAN.md step 16) ─────────────────
    //
    // `xtask configure --build-dir <path>` records the dir; every phase
    // follows it, the config file itself stays in the repo's build/<os>, and
    // the cargo target is always `<root>/cargo-target`, an exported
    // CARGO_TARGET_DIR ignored (BD1 as updated 2026-11-28: letting it win
    // sent `xtask build`'s binaries where `xtask package` does not look). The
    // resolution is a pure function of the recorded value; the parts that
    // live in code compiled on one OS only (windows/, linux/configure.rs)
    // are pinned on their text, as common/cmake_options/tests/minimal_wiring
    // pins the --minimal wiring.

    /// The code of a file under `src/`, before its inline tests, so a pin
    /// never matches its own literal.
    fn code_of(rel: &str) -> String {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(rel);
        let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let end = ["#[cfg(test)]\nmod tests", "#[cfg(test)]\nmod cli_tests"]
            .iter()
            .filter_map(|m| text.find(m))
            .min()
            .unwrap_or(text.len());
        text[..end].to_string()
    }

    /// The text of `pub fn <name>`, up to the line closing it.
    fn function(code: &str, name: &str) -> String {
        code.split(format!("pub fn {name}(").as_str())
            .nth(1)
            .unwrap_or_else(|| panic!("no pub fn {name}"))
            .split("\n}")
            .next()
            .unwrap()
            .to_string()
    }

    /// One OS's `run()` in main.rs, up to the next `#[cfg(`.
    fn main_run(cfg: &str) -> String {
        let head = format!("#[cfg({cfg})]\nfn run(");
        code_of("main.rs")
            .split(head.as_str())
            .nth(1)
            .unwrap_or_else(|| panic!("no run() under #[cfg({cfg})] in main.rs"))
            .split("\n#[cfg(")
            .next()
            .unwrap()
            .to_string()
    }

    /// The `Phase::Configure` arm of a `run()`, up to the next arm.
    fn configure_arm(run: &str) -> String {
        run.split("Phase::Configure")
            .nth(1)
            .expect("a Phase::Configure arm")
            .split("Phase::Build")
            .next()
            .unwrap()
            .to_string()
    }

    /// The recorded dir is the build root: the clone, the CMake tree, the
    /// sccache dir, the cargo target dir and the staging all move with it.
    #[test]
    fn bd1_the_build_root_is_the_recorded_dir() {
        assert_eq!(
            resolve_build_root(Path::new("/repo"), "/fast/build"),
            Path::new("/fast/build")
        );
    }

    /// Nothing recorded (blank, the state of a config written before the
    /// key, and of `configure` with no `--build-dir`): the repo's build/<os>,
    /// as always.
    #[test]
    fn bd1_with_nothing_recorded_the_root_is_build_os() {
        assert_eq!(
            resolve_build_root(Path::new("/repo"), ""),
            Path::new("/repo").join("build").join(OS_DIR)
        );
    }

    /// A relative path is taken from the repo root, not from the current
    /// directory.
    #[test]
    fn bd1_a_relative_build_dir_counts_from_the_repo_root() {
        assert_eq!(
            resolve_build_root(Path::new("/repo"), "work/build"),
            Path::new("/repo").join("work/build")
        );
    }

    /// The cargo target dir sits under the build root, and the seam takes
    /// only the build root: an exported CARGO_TARGET_DIR is ignored, which
    /// is pinned at the caller that must never read it
    /// (bd1_the_build_sets_cargo_target_dir_from_the_build_root): letting
    /// it win sends `xtask build`'s binaries where `xtask package` does
    /// not look.
    #[test]
    fn bd1_the_cargo_target_dir_is_under_the_build_root() {
        assert_eq!(
            resolve_cargo_target_dir(Path::new("/fast/build")),
            Path::new("/fast/build").join("cargo-target")
        );
    }

    /// `build_root()` answers the resolution, so no phase re-derives
    /// build/<os> by hand.
    #[test]
    fn bd1_build_root_resolves_the_recorded_dir() {
        let body = function(&code_of("common/util.rs"), "build_root");
        assert!(
            body.contains("resolve_build_root"),
            "util::build_root() does not resolve the recorded dir: {body}"
        );
    }

    /// `xtask build` always points cargo at the build root's own target dir:
    /// it sets CARGO_TARGET_DIR from the build root and never reads an
    /// exported one, so its binaries land in the `<root>/cargo-target/release`
    /// the package phases look in. Today it reads the exported variable and
    /// hands it to the resolution (common/configurator.rs).
    #[test]
    fn bd1_the_build_sets_cargo_target_dir_from_the_build_root() {
        let build = function(&code_of("common/configurator.rs"), "build");
        assert!(
            !build.contains("var_os(\"CARGO_TARGET_DIR\")"),
            "configurator::build reads an exported CARGO_TARGET_DIR:\n{build}"
        );
        assert!(
            build.contains("set_var(\"CARGO_TARGET_DIR\""),
            "configurator::build never sets CARGO_TARGET_DIR:\n{build}"
        );
        assert!(
            build.contains("build_root()"),
            "configurator::build's CARGO_TARGET_DIR does not come from the build root:\n{build}"
        );
    }

    /// The Linux configure records the dir as `build_dir` in
    /// build/linux/config-build.toml, and the config reads it back.
    #[test]
    fn bd1_the_linux_config_records_the_build_dir() {
        let config = code_of("linux/config.rs");
        let render = function(&config, "render");
        assert!(
            render
                .lines()
                .any(|l| l.trim_start().starts_with("build_dir") && l.contains('=')),
            "linux/config.rs: render() writes no build_dir entry:\n{render}"
        );
        assert!(
            function(&config, "load").contains("build_dir")
                || function(&config, "load_optional").contains("build_dir"),
            "linux/config.rs: the config never reads build_dir back"
        );
    }

    /// The config file is what says where the build dir is, so it cannot
    /// live inside it: both formats read and write it under the repo's
    /// build/<os>, whatever the recorded dir.
    #[test]
    fn bd1_the_config_file_stays_in_the_repo_build_dir() {
        for (rel, name) in [
            ("linux/config.rs", "path"),
            ("windows/mod.rs", "config_path"),
        ] {
            let body = function(&code_of(rel), name);
            assert!(
                !body.contains("build_root()"),
                "{rel}: {name}() resolves the configured root, so the config file \
                 would move inside the dir it names:\n{body}"
            );
        }
    }

    /// A config written before the key parses, with the dir unset; a config
    /// carrying it reads the value back.
    #[cfg(target_os = "linux")]
    #[test]
    fn bd1_the_linux_config_reads_the_build_dir() {
        use crate::linux::config::BuildConfig;
        let base = "dist_root = \"/d\"\nllama_cpp_dir = \"/l\"\nhip_path = \"\"\n\
                    gpu_targets = \"gfx1151\"\nbuild_type = \"Release\"\n\
                    c_compiler = \"clang\"\ncxx_compiler = \"clang++\"\n\
                    linker_type = \"LLD\"\ncuda_host_compiler = \"g++\"\nbuild_jobs = 22\n";
        let old: BuildConfig = toml::from_str(base).expect("a config with no build_dir parses");
        assert_eq!(
            old.build_dir, "",
            "a config with no build_dir must read as unset"
        );
        let with: BuildConfig =
            toml::from_str(&format!("{base}build_dir = \"/fast/build\"\n")).expect("build_dir");
        assert_eq!(with.build_dir, "/fast/build");
    }

    /// The Windows configure records the dir as `BuildDir` in
    /// build\windows\config-build.psd1, and the Windows config reads it back.
    #[test]
    fn bd1_the_windows_config_records_the_build_dir() {
        let config = code_of("windows/mod.rs");
        assert!(
            config.contains("pub build_dir: String"),
            "windows/mod.rs: WinConfig has no build_dir field"
        );
        let save = function(&config, "save");
        assert!(
            save.lines()
                .any(|l| l.trim_start().starts_with("BuildDir") && l.contains('=')),
            "windows/mod.rs: save() writes no BuildDir entry:\n{save}"
        );
        assert!(
            function(&config, "load_optional").contains("get(\"BuildDir\")"),
            "windows/mod.rs: load_optional() does not read BuildDir back"
        );
    }

    /// `xtask configure --build-dir <path>` reaches each OS's configure
    /// phase, and each one records it in the config it writes.
    #[test]
    fn bd1_configure_hands_the_build_dir_to_every_os() {
        for (cfg, call, configure) in [
            (
                "target_os = \"linux\"",
                "linux::configure::run(",
                "linux/configure.rs",
            ),
            (
                "windows",
                "windows::configure::run(",
                "windows/configure.rs",
            ),
        ] {
            let arm = configure_arm(&main_run(cfg));
            let args = arm
                .split(call)
                .nth(1)
                .unwrap_or_else(|| panic!("{cfg}: no {call} in the Configure arm"))
                .split(')')
                .next()
                .unwrap();
            assert!(args.contains("build_dir"), "{cfg}: {call}{args})");
            let run = function(&code_of(configure), "run");
            let signature = run.split('{').next().unwrap();
            assert!(
                signature.contains("build_dir"),
                "{configure}: run() takes no build_dir: {signature}"
            );
            let literal = run.split("Config {").last().expect("the config it writes");
            assert!(
                literal.contains("build_dir"),
                "{configure}: the config it writes does not record build_dir"
            );
        }
    }

    /// Only the build moves: the packages keep landing in the repo's dist/.
    #[test]
    fn bd1_the_packages_stay_in_the_repo() {
        for rel in ["linux/package.rs", "windows/package.rs"] {
            assert!(
                code_of(rel).contains("repo.join(\"dist\")"),
                "{rel} no longer writes the packages to the repo's dist/"
            );
        }
    }

    /// The package step reads the release binaries from the configured
    /// build root: run() asks util::build_root() and takes
    /// `cargo-target/release` from that root, the same dir the build
    /// writes (bd1_the_build_sets_cargo_target_dir_from_the_build_root).
    /// Before this test only the dist/ destination was pinned
    /// (bd1_the_packages_stay_in_the_repo).
    #[test]
    fn bd1_the_package_reads_the_release_from_the_configured_root() {
        let run = function(&code_of("linux/package.rs"), "run");
        assert!(
            run.contains("util::build_root()"),
            "linux/package.rs: run() does not ask util::build_root() for the build root:\n{run}"
        );
        assert!(
            run.contains("build_root.join(\"cargo-target/release\")"),
            "linux/package.rs: run() reads the release binaries from somewhere other \
             than the build root:\n{run}"
        );
    }

    /// `configure` with no `--build-dir` keeps the dir the config already
    /// recorded, reusing it the way `dist_root` is reused (a recorded
    /// `c.dist_root` read back above): re-running configure without the
    /// flag must not send the build back to build/<os>.
    #[test]
    fn bd1_configure_without_the_flag_keeps_the_recorded_build_dir() {
        for rel in ["linux/configure.rs", "windows/configure.rs"] {
            let body = function(&code_of(rel), "run");
            assert!(
                body.contains(".build_dir"),
                "{rel}: run() never reads the recorded build_dir back \
                 (no `.build_dir` field access in it)"
            );
        }
    }

    /// With no flag and no earlier record the config records blank, not
    /// the absolute default: a recorded absolute default is a stale path
    /// the moment the checkout moves, while blank keeps resolving to
    /// build/<os> wherever the repo sits.
    #[test]
    fn bd1_configure_records_blank_when_nothing_is_configured() {
        for rel in ["linux/configure.rs", "windows/configure.rs"] {
            let body = function(&code_of(rel), "run");
            let records: Vec<&str> = body
                .lines()
                .filter(|l| {
                    l.trim_start().starts_with("build_dir:") && !l.contains("Option<PathBuf>")
                })
                .collect();
            assert!(
                records.iter().all(|l| !l.contains("root.display()")),
                "{rel}: configure records the resolved root, not the configured \
                 dir (blank must stay blank): {records:?}"
            );
        }
    }

    /// BD2 (PLAN.md step 16): the generated `.cargo/config.toml` carries
    /// no `target-dir` at all, and the configure line reports no
    /// target-dir either: one shared file cannot vary it per OS, so a
    /// Windows-pinned value spilled Linux's bare cargo builds into the
    /// Windows tree. The rest of the generated text is pinned, so the
    /// drop is the only change.
    #[test]
    fn bd2_the_generated_cargo_config_carries_no_target_dir() {
        let code = code_of("windows/configure.rs");
        let body = code
            .split("fn write_cargo_config(")
            .nth(1)
            .expect("fn write_cargo_config in windows/configure.rs")
            .split("\n}")
            .next()
            .unwrap()
            .to_string();
        assert!(
            !body.contains("target-dir") && !body.contains("target_dir"),
            "write_cargo_config writes a target-dir:\n{body}"
        );
        for keep in [
            "[build]",
            "jobs = {jobs}",
            "[env]",
            "RUST_TEST_THREADS",
            "rust-lld.exe",
        ] {
            assert!(
                body.contains(keep),
                "the generated text loses {keep}:\n{body}"
            );
        }
        let run = function(&code, "run");
        assert!(
            !run.contains("target-dir"),
            "configure's own line reports a target-dir it no longer writes:\n{run}"
        );
    }
}
