//! S3 tests (ARCHITECTURE.md "Strata as the second engine", packaging): the pure parts of the `strata`
//! and `strata-<backend>` packages, ported from strata-framework's tests/03-package.bats. Nothing here
//! builds a package or runs dpkg; the files are fixtures under the temp dir.

use super::*;
use crate::Backend;
use std::fs;

const TAG: &str = "v0.2.31";
const VERSION: &str = "0.2.31+pai1";
const FOUR_TAG: &str = "v0.2.36.1";
const FOUR_VERSION: &str = "0.2.36.1+pai1";
const RELEASE: &str = "2.5.0";
const STRATA_LICENCE: &str = "MIT License\n\nCopyright (c) 2026 Strata authors\n";

/// The build-info.sh of a hip build, in the format `build_strata.rs` writes it.
const HIP_INFO: &str =
    "# Written by xtask build strata --backend hip: what the last build of it is.\n\
BUILD_BACKEND='hip'\n\
BUILD_STRATA_TAG='v0.2.31'\n\
BUILD_STRATA_COMMIT='f41c904'\n\
BUILD_ENGINE_VERSION='0.2.31'\n\
BUILD_LLAMA_COMMIT='3cf03257f219afbe7334045ff7c6a06ac68c627d'\n\
BUILD_TARGETS='HIP gfx1100'\n\
BUILD_DIST='TheRock ROCm 10.2.0'\n\
BUILD_ENGINE_DIR='/b/strata/hip/engine/stage'\n\
BUILD_SHAPES_DIR='/b/strata/hip/engine/shapes'\n\
BUILD_KPACK_DIR='/b/strata/hip/kpack'\n\
BUILD_TERMINAL_ARCHIVE='/b/strata/hip/terminal/t.tar.gz'\n";

/// The same file of a cuda build: no shapes, no kpack.
fn cuda_info() -> String {
    HIP_INFO
        .replace("BUILD_BACKEND='hip'", "BUILD_BACKEND='cuda'")
        .replace(
            "BUILD_SHAPES_DIR='/b/strata/hip/engine/shapes'",
            "BUILD_SHAPES_DIR=''",
        )
        .replace(
            "BUILD_KPACK_DIR='/b/strata/hip/kpack'",
            "BUILD_KPACK_DIR=''",
        )
        .replace("/b/strata/hip/", "/b/strata/cuda/")
}

/// The BuildInfo the hip fixture reads back to.
fn hip_info() -> BuildInfo {
    BuildInfo {
        backend: "hip".into(),
        tag: TAG.into(),
        commit: "f41c904".into(),
        engine_version: "0.2.31".into(),
        llama_commit: "3cf03257f219afbe7334045ff7c6a06ac68c627d".into(),
        targets: "HIP gfx1100".into(),
        dist: "TheRock ROCm 10.2.0".into(),
        engine_dir: "/b/strata/hip/engine/stage".into(),
        shapes_dir: Some("/b/strata/hip/engine/shapes".into()),
        kpack_dir: Some("/b/strata/hip/kpack".into()),
        terminal_archive: "/b/strata/hip/terminal/t.tar.gz".into(),
    }
}

/// A scratch folder under the temp dir, removed when the guard drops (also on a panic).
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A fresh build-info.sh under the temp dir, holding `text`; the guard removes its folder.
fn write_info(name: &str, text: &str) -> (Scratch, PathBuf) {
    let dir = std::env::temp_dir().join(format!("xtask-s3-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch dir");
    let path = dir.join("build-info.sh");
    fs::write(&path, text).expect("write build-info.sh");
    (Scratch(dir), path)
}

/// A later build of the other backend, or a checkout by hand, moves the clone both backends share.
#[test]
fn s10f8_a_clone_at_another_commit_than_the_build_s_is_refused_naming_both() {
    let (scratch, _) = write_info("clone", "");
    let git = |args: &[&str]| -> String {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&scratch.0)
            .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let commit = || {
        git(&["commit", "--quiet", "--allow-empty", "-m", "a release"]);
        git(&["rev-parse", "HEAD"])
    };
    git(&["init", "--quiet"]);
    let info = BuildInfo {
        commit: commit(),
        ..hip_info()
    };
    check_clone(&scratch.0, &info).expect("the build's commit");

    git(&["commit", "--quiet", "--allow-empty", "-m", "the next one"]);
    let head = git(&["rev-parse", "HEAD"]);
    let said = check_clone(&scratch.0, &info).expect_err("moved on");
    let said = format!("{said:#}");
    for named in [&info.commit[..], &head, "build strata"] {
        assert!(said.contains(named), "no {named}: {said}");
    }
}

/// Read as text: each package phase runs on its own OS alone.
#[test]
fn s10f8_both_package_phases_check_the_clone() {
    for (os, code) in [
        ("linux", include_str!("../linux/package_strata.rs")),
        ("windows", include_str!("../windows/package_strata.rs")),
    ] {
        assert!(code.contains("check_clone("), "{os} never calls it");
    }
}

/// The text of one file of a package's texts; empty when the package has no such file.
fn text_of(texts: &[(String, String)], dest: &str) -> String {
    texts
        .iter()
        .find(|(d, _)| d == dest)
        .map(|(_, t)| t.clone())
        .unwrap_or_default()
}

/// The command lines of a maintainer script (its comment lines dropped).
fn commands(script: &str) -> Vec<&str> {
    script
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

#[test]
fn s3_the_packages_are_named_core_and_one_per_backend() {
    assert_eq!(CORE, "strata");
    assert_eq!(package_name(Backend::Hip), "strata-hip");
    assert_eq!(package_name(Backend::Cuda), "strata-cuda");
}

#[test]
fn s3_a_release_tag_becomes_the_package_version_with_the_revision() {
    assert_eq!(package_version(TAG).expect("v0.2.31 is a release"), VERSION);
    assert_eq!(
        package_version(FOUR_TAG).expect("v0.2.36.1 is a release"),
        FOUR_VERSION
    );
}

#[test]
fn s3_a_tag_that_is_not_a_release_is_refused() {
    for tag in [
        "",
        "nightly",
        "v0.2.31-rc1",
        "0.2.31",
        "vx.y",
        "v0.2.31.1.2",
    ] {
        assert!(
            package_version(tag).is_err(),
            "{tag:?} is packaged as {:?}",
            package_version(tag)
        );
    }
}

#[test]
fn s3_build_info_reads_every_field_of_the_hip_build() {
    let (_scratch, path) = write_info("read-hip", HIP_INFO);
    let info = read_build_info(&path, Backend::Hip).expect("the hip build-info reads");
    assert_eq!(info, hip_info());
}

#[test]
fn s3_build_info_of_a_cuda_build_has_no_shapes_and_no_kpack() {
    let (_scratch, path) = write_info("read-cuda", &cuda_info());
    let info = read_build_info(&path, Backend::Cuda).expect("the cuda build-info reads");
    assert_eq!(info.shapes_dir, None);
    assert_eq!(info.kpack_dir, None);
    assert_eq!(
        info.engine_dir,
        PathBuf::from("/b/strata/cuda/engine/stage")
    );
}

#[test]
fn s3_build_info_without_a_file_names_the_path() {
    let path = std::env::temp_dir().join(format!(
        "xtask-s3-{}-absent/build-info.sh",
        std::process::id()
    ));
    let err = read_build_info(&path, Backend::Hip).expect_err("a missing file is read");
    assert!(
        format!("{err:#}").contains("build-info.sh"),
        "the error does not name the file: {err:#}"
    );
}

#[test]
fn s3_build_info_of_the_other_backend_is_refused() {
    let (_scratch, path) = write_info("wrong-backend", HIP_INFO);
    // Positive control: the same file does read as hip, so the refusal below is the backend check.
    assert!(
        read_build_info(&path, Backend::Hip).is_ok(),
        "the hip build-info does not read as hip"
    );
    assert!(
        read_build_info(&path, Backend::Cuda).is_err(),
        "a hip build-info is read as cuda"
    );
}

#[test]
fn s3_build_info_missing_a_key_names_the_key() {
    let text = HIP_INFO.replace("BUILD_STRATA_TAG='v0.2.31'\n", "");
    let (_scratch, path) = write_info("no-tag", &text);
    let err =
        read_build_info(&path, Backend::Hip).expect_err("a build-info without its tag is read");
    assert!(
        format!("{err:#}").contains("BUILD_STRATA_TAG"),
        "the error does not name the key: {err:#}"
    );
}

#[test]
fn s3_a_hip_build_without_its_kpack_is_refused_naming_it() {
    let text = HIP_INFO.replace(
        "BUILD_KPACK_DIR='/b/strata/hip/kpack'",
        "BUILD_KPACK_DIR=''",
    );
    let (_scratch, path) = write_info("no-kpack", &text);
    let err = read_build_info(&path, Backend::Hip).expect_err("a hip build without kpack is read");
    assert!(
        format!("{err:#}").contains("BUILD_KPACK_DIR"),
        "the error does not name the key: {err:#}"
    );
}

#[test]
fn s3_hip_payload_puts_engine_shapes_kpack_and_terminal_under_opt_strata_hip() {
    let p = payload(Backend::Hip, &hip_info());
    let source = |dest: &str| -> Option<PathBuf> {
        p.iter()
            .find(|(d, _)| d == dest)
            .and_then(|(_, s)| s.clone())
    };
    assert_eq!(
        source("opt/strata/hip/engine"),
        Some(PathBuf::from("/b/strata/hip/engine/stage"))
    );
    assert_eq!(
        source("opt/strata/hip/shapes"),
        Some(PathBuf::from("/b/strata/hip/engine/shapes"))
    );
    // librccl looks for its kpack archives in ../.kpack beside engine/, so the name carries the dot.
    assert_eq!(
        source("opt/strata/hip/.kpack"),
        Some(PathBuf::from("/b/strata/hip/kpack"))
    );
    assert!(
        p.iter().any(|(d, _)| d == "opt/strata/hip/terminal"),
        "no terminal: {p:?}"
    );
    assert!(
        p.iter().any(|(d, _)| d == "opt/strata/hip/bin/strata"),
        "no bin/strata: {p:?}"
    );
}

#[test]
fn s3_cuda_payload_has_engine_and_terminal_but_no_shapes_or_kpack() {
    let (_scratch, path) = write_info("payload-cuda", &cuda_info());
    let info = read_build_info(&path, Backend::Cuda).expect("the cuda build-info reads");
    let dests: Vec<String> = payload(Backend::Cuda, &info)
        .into_iter()
        .map(|(d, _)| d)
        .collect();
    assert!(
        dests.contains(&"opt/strata/cuda/engine".to_string()),
        "{dests:?}"
    );
    assert!(
        dests.contains(&"opt/strata/cuda/terminal".to_string()),
        "{dests:?}"
    );
    assert!(
        dests.contains(&"opt/strata/cuda/bin/strata".to_string()),
        "{dests:?}"
    );
    assert!(
        !dests
            .iter()
            .any(|d| d.contains("shapes") || d.contains(".kpack")),
        "a cuda package carries hip-only folders: {dests:?}"
    );
}

#[test]
fn s3_payload_stays_under_its_own_folder_and_names_no_config_or_start_script() {
    for backend in [Backend::Hip, Backend::Cuda] {
        let info = hip_info();
        // Positive control: an empty payload would pass the absence checks below.
        assert!(
            !payload(backend, &info).is_empty(),
            "{backend:?}: no payload"
        );
        for (dest, _) in payload(backend, &info) {
            assert!(
                dest.starts_with("opt/strata/hip/") || dest.starts_with("opt/strata/cuda/"),
                "{dest} is outside /opt/strata/<backend>/ (the live /opt/strata-hip is not touched)"
            );
            assert!(
                !dest.starts_with("usr/bin/"),
                "{dest}: the design has no /usr/bin link"
            );
            assert!(
                !dest.ends_with("strata.conf") && !dest.ends_with("strata-start"),
                "{dest}: the design has no strata.conf and no start script"
            );
        }
    }
}

#[test]
fn s3_core_package_ships_the_unit_target_wants_link_tmpfiles_and_version_file() {
    let dests: Vec<String> = core_texts(VERSION).into_iter().map(|(d, _)| d).collect();
    for want in [
        "usr/lib/systemd/system/strata@.service",
        "usr/lib/systemd/system/strata.target",
        "usr/lib/systemd/system/multi-user.target.wants/strata.target",
        "usr/lib/tmpfiles.d/strata.conf",
        "usr/share/private-ai/strata/versions/strata",
    ] {
        assert!(
            dests.iter().any(|d| d == want),
            "{want} is missing: {dests:?}"
        );
    }
}

#[test]
fn s3_the_instance_unit_keeps_the_oom_killer_off_the_engine() {
    let unit = text_of(
        &core_texts(VERSION),
        "usr/lib/systemd/system/strata@.service",
    );
    assert!(
        unit.lines()
            .any(|l| l.trim() == "ManagedOOMPreference=avoid"),
        "the unit does not set ManagedOOMPreference=avoid:\n{unit}"
    );
}

#[test]
fn s3_tmpfiles_line_creates_etc_strata_root_owned_0755() {
    let conf = text_of(&core_texts(VERSION), "usr/lib/tmpfiles.d/strata.conf");
    assert!(
        conf.lines()
            .any(|l| l.starts_with("d /etc/strata 0755 root root")),
        "no line creates /etc/strata 0755 root:\n{conf}"
    );
}

#[test]
fn s3_core_version_file_holds_the_package_version() {
    let texts = core_texts(VERSION);
    assert_eq!(
        text_of(&texts, "usr/share/private-ai/strata/versions/strata").trim(),
        VERSION
    );
}

#[test]
fn s3_backend_package_ships_its_version_file_and_copyright() {
    for (backend, name, vendor) in [
        (Backend::Hip, "strata-hip", "AMD ROCm"),
        (Backend::Cuda, "strata-cuda", "NVIDIA CUDA Toolkit"),
    ] {
        let texts = backend_texts(backend, VERSION, STRATA_LICENCE);
        assert_eq!(
            text_of(
                &texts,
                &format!("usr/share/private-ai/strata/versions/{name}")
            )
            .trim(),
            VERSION,
            "{name}: the version file"
        );
        let copyright = text_of(&texts, &format!("usr/share/doc/{name}/copyright"));
        assert!(
            copyright.contains(STRATA_LICENCE),
            "{name}: the Strata licence is not carried:\n{copyright}"
        );
        assert!(
            copyright.contains(vendor),
            "{name}: the copyright does not name {vendor}:\n{copyright}"
        );
    }
}

#[test]
fn s3_backend_package_depends_on_the_core_at_its_own_version() {
    assert_eq!(deb_depends(Backend::Hip, VERSION), "strata (= 0.2.31+pai1)");
    assert_eq!(
        deb_depends(Backend::Cuda, VERSION),
        "strata (= 0.2.31+pai1)"
    );
}

#[test]
fn s3_core_breaks_the_framework_core_older_than_the_release_that_knows_strata() {
    assert_eq!(core_breaks(RELEASE), "private-ai-framework-core (<< 2.5.0)");
}

#[test]
fn s3_install_reloads_systemd_and_starts_no_service() {
    let script = postinst(CORE);
    assert!(
        commands(&script)
            .iter()
            .any(|l| l.contains("systemctl daemon-reload")),
        "the core postinst does not reload systemd:\n{script}"
    );
    for line in commands(&script) {
        for word in ["start", "--now", "restart"] {
            assert!(
                !line.contains(word),
                "the core postinst starts a service: {line}"
            );
        }
    }
}

/// The core's `.deb` postinst and the `.rpm` %post (both `postinst(CORE)`) apply
/// /usr/lib/tmpfiles.d/strata.conf on install, guarded as the engine's is
/// (`command -v systemd-tmpfiles`, `|| true`), before the daemon-reload, so
/// /etc/strata exists before the manager starts, not at the next boot.
#[test]
fn strata_core_postinst_applies_its_tmpfiles_entry_before_the_reload() {
    let script = postinst(CORE);
    let create =
        r#"systemd-tmpfiles ${DPKG_ROOT:+--root="$DPKG_ROOT"} --create strata.conf || true"#;
    let guard = r#"if [ -x "$(command -v systemd-tmpfiles)" ]; then"#;
    assert!(
        script.contains(guard),
        "the core postinst does not guard systemd-tmpfiles:\n{script}"
    );
    assert!(
        commands(&script).contains(&create),
        "the core postinst does not apply strata.conf:\n{script}"
    );
    let at = |needle: &str| {
        script
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} not in:\n{script}"))
    };
    let tmp = at(create);
    let reload = at("systemctl daemon-reload");
    assert!(
        tmp < reload,
        "strata.conf is applied after the daemon-reload:\n{script}"
    );
}

#[test]
fn s3_backend_install_starts_no_service() {
    for name in ["strata-hip", "strata-cuda"] {
        let script = postinst(name);
        assert!(
            script.starts_with("#!/bin/sh"),
            "{name}: no shell script:\n{script}"
        );
        for line in commands(&script) {
            for word in ["start", "--now", "restart"] {
                assert!(
                    !line.contains(word),
                    "{name} postinst starts a service: {line}"
                );
            }
        }
    }
}

#[test]
fn s3_a_bundled_library_no_licence_names_is_named() {
    let libs: Vec<String> = [
        "librccl.so.1",
        "libcublas.so.13",
        "libhiprtc.so.7",
        "libhiprtc-builtins.so.7",
        "libgomp.so.1",
        "libstrata-mystery.so.1",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(
        unlicensed(&libs),
        vec!["libstrata-mystery.so.1".to_string()]
    );
}

#[test]
fn s3_the_licence_check_scans_the_engine_and_shapes_but_not_the_terminal() {
    let mut p = payload(Backend::Hip, &hip_info());
    // The Terminal's tree has its own licence texts; a source is given so the exclusion is visible.
    p.retain(|(d, _)| d != "opt/strata/hip/terminal");
    p.push((
        "opt/strata/hip/terminal".to_string(),
        Some(PathBuf::from("/b/strata/hip/terminal/tree")),
    ));
    let scanned = licence_scan_dirs(&p);
    assert!(
        scanned.contains(&PathBuf::from("/b/strata/hip/engine/stage")),
        "the engine is not scanned: {scanned:?}"
    );
    assert!(
        scanned.contains(&PathBuf::from("/b/strata/hip/engine/shapes")),
        "the shapes are not scanned: {scanned:?}"
    );
    assert!(
        !scanned
            .iter()
            .any(|d| d.to_string_lossy().contains("terminal")),
        "the Terminal is scanned: {scanned:?}"
    );
}

#[test]
fn s3_the_copyright_names_the_terminals_own_licences() {
    let text = text_of(
        &backend_texts(Backend::Hip, VERSION, STRATA_LICENCE),
        "usr/share/doc/strata-hip/copyright",
    );
    // Positive control: the Strata licence is still carried.
    assert!(
        text.contains(STRATA_LICENCE),
        "the Strata licence is not carried:\n{text}"
    );
    assert!(
        text.contains("/opt/strata/hip/terminal") && text.contains("LICENSE.txt"),
        "the licence text does not name the Terminal's own licence files:\n{text}"
    );
}

/// Relation or link lines with their whitespace collapsed, so the column padding of a spec is not pinned.
fn norm(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

#[test]
fn s3_the_backend_rpm_requires_the_core_at_its_rpm_version() {
    for backend in [Backend::Hip, Backend::Cuda] {
        let lines = norm(&rpm_relations(Some(backend), VERSION, RELEASE));
        assert!(
            lines.contains(&"Requires: strata = 0.2.31-pai1".to_string()),
            "{backend:?}: no exact Requires on the core:\n{lines:?}"
        );
    }
}

#[test]
fn s3_the_core_rpm_conflicts_with_an_older_framework_core() {
    let lines = norm(&rpm_relations(None, VERSION, RELEASE));
    assert!(
        lines.contains(&"Conflicts: private-ai-framework-core < 2.5.0".to_string()),
        "the core rpm has no Conflicts against the older core:\n{lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("Breaks:")),
        "rpm has no Breaks, the core rpm names one:\n{lines:?}"
    );
}

#[test]
fn s3_a_terminal_version_is_one_plain_path_component() {
    assert_eq!(
        terminal_version("0.2.31").expect("a plain version"),
        "0.2.31"
    );
    for text in ["", ".", "..", "../x", "a/b", "/abs", "1.0/../../etc"] {
        assert!(
            terminal_version(text).is_err(),
            "{text:?} is accepted as a path component: {:?}",
            terminal_version(text)
        );
    }
}

#[test]
fn s3_the_backend_symlinks_point_at_their_targets() {
    let links = links(Backend::Hip, "0.2.31");
    for (link, target) in [
        (
            "opt/strata/hip/bin/strata",
            "../terminal/current/bin/strata",
        ),
        ("opt/strata/hip/terminal/current", "0.2.31"),
    ] {
        assert!(
            links.iter().any(|(l, t)| l == link && t == target),
            "{link} does not point at {target}: {links:?}"
        );
    }
}

#[test]
fn s3_the_core_wants_link_points_at_the_target_unit() {
    let links = core_links();
    assert!(
        links.iter().any(|(l, t)| {
            l == "usr/lib/systemd/system/multi-user.target.wants/strata.target"
                && t == "../strata.target"
        }),
        "the wants link does not point at ../strata.target: {links:?}"
    );
}

#[test]
fn a_new_release_starts_at_pai1_and_sorts_above_the_previous_one() {
    let version = package_version("v0.2.41").expect("a release");
    assert_eq!(version, "0.2.41+pai1");
    let ran =
        |program: &str, args: &[&str]| std::process::Command::new(program).args(args).output().ok();
    if let Some(out) = ran(
        "dpkg",
        &["--compare-versions", &version, "gt", "0.2.40+pai4"],
    ) {
        assert!(
            out.status.success(),
            "dpkg does not sort {version} above 0.2.40+pai4"
        );
    }
    let lua = format!(
        "%{{lua:print(rpm.vercmp(\"{}\", \"0.2.40-pai4\"))}}",
        version.replace('+', "-")
    );
    if let Some(out) = ran("rpm", &["--eval", &lua]) {
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "1");
    }
}

#[test]
fn gs4_strata_hip_depends_on_the_runtime_of_its_dist_and_cuda_does_not() {
    for dist in ["10.2.0", "10.3.0"] {
        let deb = deb_runtime_depends(Backend::Hip, VERSION, dist);
        assert_eq!(
            deb,
            format!("strata (= {VERSION}), private-ai-rocm-{dist} (>= 1)")
        );
        let rpm = norm(&rpm_runtime_relations(Backend::Hip, VERSION, RELEASE, dist));
        for line in [
            "Requires: strata = 0.2.31-pai1".to_string(),
            format!("Requires: private-ai-rocm-{dist} >= 1"),
        ] {
            assert!(rpm.contains(&line), "no {line:?}: {rpm:?}");
        }
    }
    assert_eq!(
        deb_runtime_depends(Backend::Cuda, VERSION, "13.5.0"),
        format!("strata (= {VERSION})")
    );
    let code = include_str!("../linux/package_strata.rs");
    for call in ["deb_runtime_depends(", "rpm_runtime_relations("] {
        assert!(code.contains(call), "the package phase never calls {call}");
    }
}
