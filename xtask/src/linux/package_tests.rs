use super::*;
use crate::common::rocm_runtime;

/// A build root under the temp dir holding `files` as executables (or
/// plain files when `exec` is false), each a path under the root.
fn build_root_with(name: &str, files: &[&str], exec: bool) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    for f in files {
        let p = root.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "#!/bin/sh\n").unwrap();
        let mode = if exec { 0o755 } else { 0o644 };
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    root
}

const CARGO_OUTPUTS: [&str; 4] = [
    "cargo-target/release/pai",
    "cargo-target/release/pai-manager",
    "cargo-target/release/pai-bff",
    "cargo-target/release/pai-gateway",
];
const ENGINE_OUTPUT: &str = "llama.cpp-cmake/bin/llama-server";

/// The framework is packaged from cargo's release build alone: no
/// llama.cpp build tree at all.
#[test]
fn the_framework_packages_without_the_llama_cpp_build_tree() {
    let root = build_root_with("fw-alone", &CARGO_OUTPUTS, true);
    assert!(!root.join("llama.cpp-cmake").exists());
    assert_eq!(missing_input(&root, Some(Product::Framework)), None);
    std::fs::remove_dir_all(&root).unwrap();
}

/// The engine is packaged from llama.cpp's build tree alone: no cargo
/// artifacts at all.
#[test]
fn the_engine_packages_without_the_cargo_build() {
    let root = build_root_with("engine-alone", &[ENGINE_OUTPUT], true);
    assert!(!root.join("cargo-target").exists());
    assert_eq!(missing_input(&root, Some(Product::Llama)), None);
    std::fs::remove_dir_all(&root).unwrap();
}

/// Each of the framework's three executables is required from cargo's
/// release dir: removing any one names it.
#[test]
fn a_missing_framework_executable_is_named() {
    for gone in CARGO_OUTPUTS {
        let left: Vec<&str> = CARGO_OUTPUTS.into_iter().filter(|f| *f != gone).collect();
        let root = build_root_with("fw-missing", &left, true);
        assert_eq!(
            missing_input(&root, Some(Product::Framework)),
            Some(root.join(gone)),
            "{gone}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}

/// The engine without llama-server is refused, and an empty build root
/// refuses either product.
#[test]
fn a_missing_llama_server_is_named() {
    let root = build_root_with("engine-missing", &CARGO_OUTPUTS, true);
    assert_eq!(
        missing_input(&root, Some(Product::Llama)),
        Some(root.join(ENGINE_OUTPUT))
    );
    std::fs::remove_dir_all(&root).unwrap();

    let root = build_root_with("empty", &[], true);
    assert_eq!(
        missing_input(&root, Some(Product::Llama)),
        Some(root.join(ENGINE_OUTPUT))
    );
    let fw = missing_input(&root, Some(Product::Framework)).expect("nothing built");
    assert!(
        fw.starts_with(root.join("cargo-target/release")),
        "{}",
        fw.display()
    );
    std::fs::remove_dir_all(&root).unwrap();
}

/// No product named packages both, so both builds are required.
#[test]
fn packaging_both_needs_both_builds() {
    let root = build_root_with("both-cargo-only", &CARGO_OUTPUTS, true);
    assert_eq!(missing_input(&root, None), Some(root.join(ENGINE_OUTPUT)));
    std::fs::remove_dir_all(&root).unwrap();

    let root = build_root_with("both-engine-only", &[ENGINE_OUTPUT], true);
    let fw = missing_input(&root, None).expect("no cargo build");
    assert!(
        fw.starts_with(root.join("cargo-target/release")),
        "{}",
        fw.display()
    );
    std::fs::remove_dir_all(&root).unwrap();

    let mut all = CARGO_OUTPUTS.to_vec();
    all.push(ENGINE_OUTPUT);
    let root = build_root_with("both-all", &all, true);
    assert_eq!(missing_input(&root, None), None);
    std::fs::remove_dir_all(&root).unwrap();
}

/// A file that is there but not executable (a failed copy, a checkout
/// of a placeholder) counts as missing.
#[test]
fn a_non_executable_output_counts_as_missing() {
    let root = build_root_with("not-exec", &[ENGINE_OUTPUT], false);
    assert_eq!(
        missing_input(&root, Some(Product::Llama)),
        Some(root.join(ENGINE_OUTPUT))
    );
    std::fs::remove_dir_all(&root).unwrap();
}

/// `depends_on_llama`: the lowest llama.cpp package version this one
/// requires (`1:1.0.0`), None when it does not run the engine.
fn fields<'a>(
    component: Component,
    runtimes: &'a [(Component, String)],
    depends_on_llama: Option<&'a str>,
) -> Fields<'a> {
    Fields {
        component,
        version: "1",
        summary: "",
        description: "",
        homepage: "",
        depends_on_llama,
        runtimes,
    }
}

/// The GUI's launcher goes with it: `package.rs` names no `pai-config` launcher
/// or icon, the app id `org.privateai.Config`, and no `StartupWMClass`. The web
/// UI's launcher (`org.privateai.Web`, DS2) is the one entry it stages. Read
/// from the code, as the phase needs a build.
#[test]
fn no_linux_package_stages_the_configurators_launcher_or_icon() {
    let code = include_str!("package.rs")
        .split("\n#[cfg(test)]\nmod tests")
        .next()
        .expect("the file's code");
    for gone in ["org.privateai.Config", "Exec=pai-config", "StartupWMClass"] {
        assert!(
            !code.contains(gone),
            "package.rs still names {gone}: the GUI's files are staged by nothing"
        );
    }
}

/// The fixed `.deb` Depends of a framework package names no graphics
/// library: the GUI, the only program that needed the font and X libraries,
/// is packaged by nothing, so no package asks for them.
#[test]
fn no_fixed_deb_depends_names_the_gui_libraries() {
    for c in [Component::Cli, Component::Bff, Component::Core] {
        let f = fields_v(c, FW, &[], None);
        let depends = depends_line(&f, "");
        for gone in ["libfontconfig1", "libfreetype6", "libxkbcommon"] {
            assert!(
                !depends.contains(gone),
                "{c:?} depends on {gone}: {depends}"
            );
        }
    }
}

/// The Linux package phase as a whole names no configurator: no branch of
/// `package.rs` mentions the component, its executable, or a licence read
/// out of the GUI's directory (the files, the texts, the versions, the
/// relations and the `copyright` files all read from here). The retired
/// package's name is allowed, as the relation that takes it out names it.
#[test]
fn the_linux_package_phase_names_no_configurator() {
    let code = include_str!("package.rs")
        .split("\n#[cfg(test)]\nmod tests")
        .next()
        .expect("the file's code");
    for gone in ["Component::Config", "pai-config", "crates/config"] {
        assert!(
            !code.contains(gone),
            "package.rs still names {gone}:\n{}",
            code.lines()
                .filter(|l| l.contains(gone))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

/// The packages of the 2.4 releases and earlier, spelled split so the
/// names lint stays clean: the monolith of 2.2 and earlier, and the
/// split packages `<OLD>-<component>` of 2.3 and 2.4.
const OLD: &str = concat!("llama-cpp", "-framework");

/// The GPU library packages the engine takes out: its own of 2.99 and the
/// ones of 2.4 that those took over.
fn old_runtimes() -> Vec<String> {
    ["rocm", "cuda", "vulkan"]
        .iter()
        .flat_map(|sdk| [format!("llama.cpp-{sdk}"), format!("{OLD}-{sdk}")])
        .collect()
}

/// The items of a comma list, sorted.
fn sorted(list: &str) -> Vec<String> {
    let mut items: Vec<String> = list.split(", ").map(str::to_string).collect();
    items.sort();
    items
}

/// What the engine's `.deb` conflicts with.
fn engine_conflicts() -> Vec<String> {
    let mut all = old_runtimes();
    all.extend([OLD.into(), format!("{OLD}-llama"), "llama.cpp-tools".into()]);
    all.sort();
    all
}

/// The engine's version and the lowest one the framework accepts, as
/// `components::llama_cpp_version` and `llama_cpp_min` give them for
/// llama.cpp v1.0.0 (pinned equal by
/// `the_engine_version_fixtures_are_the_derived_ones`).
const ENGINE: &str = "1:1.0.0+pai7";
const ENGINE_MIN: &str = "1:1.0.0+pai7";

/// The engine's version as rpm spells its epoch-version-release: epoch 1,
/// version 1.0.0, the build revision as the release (`1:1.0.0-pai1`). The
/// engine's own spec carries exactly this in `Epoch:`/`Version:`/`Release:`
/// and in its `Provides`, and every framework `Requires: llama.cpp >=`
/// line names it: rpm reads that value as an EVR, and the engine package
/// is `1:1.0.0-pai1`, not the deb spelling. The one literal stands for
/// the EVR of the engine's spec, pinned equal to it by
/// `the_rpm_spec_carries_the_engine_epoch_and_build_revision`. rpm orders
/// the deb spelling above the EVR, so a Requires that copies it names a
/// release no engine provides and the framework never installs: measured
/// once with `rpm --eval '%{lua:print(rpm.vercmp("1:1.0.0-pai2",
/// "1:1.0.0+pai2"))}'`, which is -1, and
/// `rpm --eval '%{lua:print(rpm.vercmp("1:1.0.0-pai2", "1:1.0.0-pai1"))}'`,
/// which is 1, so the EVR form does order the build revisions.
const ENGINE_EVR: &str = "1:1.0.0-pai7";

/// A spec's epoch-version-release as rpm joins the header's tags:
/// `Version:` and `Release:`, with `Epoch:` in front when it is there.
fn spec_evr(spec: &str) -> String {
    let field = |tag: &str| {
        spec.lines()
            .find(|l| l.starts_with(tag))
            .map(|l| l[tag.len()..].trim().to_string())
            .unwrap_or_else(|| panic!("no {tag} line in:\n{spec}"))
    };
    let evr = format!("{}-{}", field("Version:"), field("Release:"));
    match spec.lines().any(|l| l.starts_with("Epoch:")) {
        true => format!("{}:{}", field("Epoch:"), evr),
        false => evr,
    }
}

/// The version a `Requires:` line asks of `package` with `>=` (the tag is
/// padded to a column, so the value is read after the operator).
fn requires_at_least(relations: &str, package: &str) -> String {
    relations
        .lines()
        .find(|l| l.starts_with("Requires:") && l.contains(&format!("{package} >= ")))
        .unwrap_or_else(|| panic!("no Requires of {package} in:\n{relations}"))
        .rsplit(">= ")
        .next()
        .expect("a version after >=")
        .trim()
        .to_string()
}

/// The version the `Provides:` line of `name` names.
fn provides_evr(relations: &str, name: &str) -> String {
    relations
        .lines()
        .find(|l| l.starts_with("Provides:") && l.contains(&format!("{name} = ")))
        .unwrap_or_else(|| panic!("no Provides of {name} in:\n{relations}"))
        .rsplit("= ")
        .next()
        .expect("a version after =")
        .trim()
        .to_string()
}

fn fields_v<'a>(
    component: Component,
    version: &'a str,
    runtimes: &'a [(Component, String)],
    depends_on_llama: Option<&'a str>,
) -> Fields<'a> {
    Fields {
        version,
        ..fields(component, runtimes, depends_on_llama)
    }
}

/// RS2: the instance unit's `ExecStartPost= pai-manager wait-ready %i`
/// has no `-` prefix, so a unit of this package paired with a manager
/// that has no `wait-ready` would fail every start. The engine's `.deb`
/// therefore `Breaks:` the framework core below the framework version
/// (Debian Policy 7.4: Breaks is the reverse of Depends), the version
/// read from the workspace (`version::framework`, no constant of its own
/// to fall behind). It still requires nothing of the framework: the
/// unit's `ConditionFileIsExecutable=` skips the command when the
/// manager is not there, so the engine installs and runs alone.
#[test]
fn rs2_the_engine_deb_breaks_an_older_framework_core_and_requires_nothing_of_it() {
    let core = Component::Core.package();
    let v = version::framework().unwrap();
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let (recommends, breaks, conflicts) = deb_relations(&f);
    let items: Vec<&str> = breaks.split(", ").map(str::trim).collect();
    let want = format!("{core} (<< {v})");
    assert!(
        items.contains(&want.as_str()),
        "no {want} in the Breaks:\n{breaks}"
    );
    assert_eq!(items, [want.as_str()], "no runtime is broken by version");
    assert_eq!(sorted(&conflicts), engine_conflicts());
    assert!(!recommends.contains(&core), "{recommends}");
    let depends = depends_line(&f, "libc6");
    assert!(
        !depends.contains("private-ai-framework"),
        "the engine depends on the framework: {depends}"
    );
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", &depends);
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Breaks:") && l.contains(&want)),
        "the control's Breaks:\n{text}"
    );
    for tag in ["Depends:", "Recommends:", "Provides:", "Replaces:"] {
        assert!(
            !lines
                .iter()
                .any(|l| l.starts_with(tag) && l.contains("private-ai-framework")),
            "{tag} names the framework:\n{text}"
        );
    }
}

/// RS2: the same relation as rpm spells it, `Conflicts: <core> < V`
/// (rpm has no Breaks; rpm-dependencies(7): Conflicts is the pair
/// relation), V the workspace version, and no `Requires:` of the
/// framework: the engine's scriptlets run systemctl alone.
#[test]
fn rs2_the_engine_rpm_conflicts_with_an_older_framework_core_and_requires_nothing_of_it() {
    let core = Component::Core.package();
    let v = version::framework().unwrap();
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let rpm = rpm_relations(&f);
    let want = format!("Conflicts:      {core} < {v}");
    assert!(rpm.lines().any(|l| l == want), "{want} missing:\n{rpm}");
    let keep = "Conflicts:      llama-cpp";
    assert!(rpm.lines().any(|l| l == keep), "{keep} missing:\n{rpm}");
    for l in rpm.lines().filter(|l| l.starts_with("Requires:")) {
        assert!(
            !l.contains("private-ai-framework"),
            "the engine requires the framework: {l}\n{rpm}"
        );
    }
    // The two formats agree on the version, and it is the workspace's.
    let (deb_recommends, deb_breaks, _) = deb_relations(&f);
    assert!(
        deb_breaks.contains(&format!("{core} (<< {v})")),
        "{deb_recommends} / {deb_breaks}"
    );
}

/// RS2: the target unit and its `multi-user.target.wants/` link go in
/// the engine's `.rpm`, each listed by name in `%files` (systemd owns
/// the directory, so no directory line takes them), the link as the
/// symlink it is. The `.deb` data archive is the same staged tree
/// (`system_files::stage` then `components::split`, pinned in
/// `system_files.rs`), which `dpkg-deb --build` packs as it stands.
#[test]
fn rs2_the_engine_packages_ship_the_target_unit_and_its_wants_link() {
    let unit_rel = "usr/lib/systemd/system/llama.cpp.target";
    let link_rel = "usr/lib/systemd/system/multi-user.target.wants/llama.cpp.target";
    let dir = scratch("rpm-spec-target");
    let llama = dir.join("llama");
    put(&llama, "usr/bin/llama-server", ELF, 0o755);
    put(&llama, "usr/share/doc/llama.cpp/copyright", ELF, 0o644);
    let text = system_files::files()
        .into_iter()
        .find(|(r, _)| *r == unit_rel)
        .unwrap_or_else(|| panic!("{unit_rel} is not among the system files"))
        .1;
    put(&llama, unit_rel, text.as_bytes(), 0o644);
    let link = llama.join(link_rel);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("../llama.cpp.target", &link).unwrap();
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let spec = rpm_spec(&f, "MIT", "libggml", &llama);
    check_files(&spec, &llama);
    let listed = files_section(&spec);
    for rel in [unit_rel, link_rel] {
        let path = format!("/{rel}");
        assert_eq!(
            listed.iter().filter(|l| **l == path).count(),
            1,
            "{path} by name, once:\n{spec}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The command line requires the core at its own version (the framework's
/// packages move together), and llama.cpp at least at the release it was
/// built against (`1:1.0.0`, any build revision of it or a later release):
/// a newer llama.cpp installs without a framework rebuild. The value of a
/// `Requires:` is an epoch-version-release, so the line spells the engine as
/// the engine's own spec spells itself: epoch, version and build revision
/// joined with `-` (rpm-version(7)). It requires nothing of the configurator
/// and pulls no graphics library: the `.deb` of a headless server scans no X
/// dependency.
#[test]
fn the_command_line_requires_core_exactly_and_llama_cpp_at_least() {
    let f = fields_v(Component::Cli, FW, &[], Some(ENGINE_MIN));
    let rpm = rpm_relations(&f);
    for want in [
        format!("Requires:       private-ai-framework-core = {FW}"),
        format!("Requires:       llama.cpp >= {ENGINE_EVR}"),
    ] {
        assert!(rpm.lines().any(|l| l == want), "{want} missing:\n{rpm}");
    }
    assert!(!rpm.contains("private-ai-framework-config"), "{rpm}");
    assert!(!rpm.contains("llama.cpp ="), "{rpm}");
    assert_eq!(
        deb_relations(&f),
        (String::new(), String::new(), String::new())
    );
}

/// The upgrade from 2.4 on a .deb system: each package replaces the old
/// package of its component as a rename (Debian Policy 7.6.2: Replaces
/// with Conflicts forces the old one out; 7.5: a versioned Provides keeps
/// a versioned dependency on the old name satisfied; 7.4: conflicting
/// with a name it provides does not stop its own installation).
#[test]
fn a_deb_takes_over_the_old_package_of_its_component() {
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    for (component, package, version, runtimes, depends) in [(
        Component::Llama,
        "llama.cpp",
        ENGINE,
        &runtimes[..],
        "libc6",
    )] {
        let f = fields_v(component, version, runtimes, None);
        let old = format!("{OLD}-{}", component.suffix());
        let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", depends);
        let lines: Vec<&str> = text.lines().collect();
        let (recommends, breaks, conflicts) = deb_relations(&f);
        let mut want = vec![
            format!("Package: {package}"),
            format!("Version: {version}"),
            "Architecture: amd64".to_string(),
            "Maintainer: Someone <a@b.c>".to_string(),
            "Installed-Size: 1234".to_string(),
            format!("Conflicts: {conflicts}"),
            format!("Provides: {old} (= {version})"),
        ];
        for (tag, value) in [
            ("Depends", depends),
            ("Recommends", recommends.as_str()),
            ("Breaks", breaks.as_str()),
        ] {
            if value.is_empty() {
                assert!(
                    !lines.iter().any(|l| l.starts_with(&format!("{tag}:"))),
                    "an empty {tag} is left out:\n{text}"
                );
            } else {
                want.push(format!("{tag}: {value}"));
            }
        }
        for line in &want {
            assert!(lines.contains(&line.as_str()), "{line} missing:\n{text}");
        }
        let replaces = lines
            .iter()
            .find_map(|l| l.strip_prefix("Replaces: "))
            .expect("a Replaces");
        let mut want = old_runtimes();
        want.extend([OLD.to_string(), old.clone()]);
        want.sort();
        assert_eq!(sorted(replaces), want, "{text}");
        assert_eq!(
            lines.iter().filter(|l| l.starts_with("Provides:")).count(),
            1,
            "{text}"
        );
    }
}

/// The upgrade from 2.99.0 on, where the configurator's package is not built
/// any more: the core takes `private-ai-framework-config` out. The `.deb`
/// conflicts with the name and replaces it (Debian Policy 7.4 and 7.6:
/// `Conflicts` beside `Replaces` removes the old package and lets the files
/// be overwritten); the `.rpm` obsoletes it (RPM dependencies manual:
/// `Obsoletes` is the directive that removes a package). Only the core: the
/// command line and the web service do not name it, and nothing Provides the
/// retired name, which shipped a program no package ships now
/// (ARCHITECTURE.md, "Removing pai-config", slice GR3).
#[test]
fn the_core_takes_the_configurator_package_out() {
    let core = "private-ai-framework-config";
    let names_it = |text: &str, tag: &str| {
        text.lines()
            .filter(|l| l.starts_with(tag))
            .any(|l| l.contains(core))
    };
    let f = fields_v(Component::Core, FW, &[], Some(ENGINE_MIN));
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", "libc6");
    assert!(
        names_it(&text, "Conflicts:"),
        "the core's Conflicts does not name {core}:\n{text}"
    );
    assert!(
        names_it(&text, "Replaces:"),
        "the core's Replaces does not name {core}:\n{text}"
    );
    let rpm = rpm_relations(&f);
    assert!(
        names_it(&rpm, "Obsoletes:"),
        "the core's Obsoletes does not name {core}:\n{rpm}"
    );
    for c in [Component::Cli, Component::Bff] {
        let f = fields_v(c, FW, &[], None);
        assert!(
            !names_it(
                &deb_control(&f, "amd64", "Someone <a@b.c>", "1234", ""),
                "Conflicts:"
            ),
            "{:?} names {core} in Conflicts",
            c
        );
        assert!(
            !names_it(&rpm_relations(&f), "Obsoletes:"),
            "{:?} names {core} in Obsoletes",
            c
        );
    }
}

/// The upgrade from 2.4 on an .rpm system, as Fedora's packaging
/// guidelines rename a package ("Renaming/Replacing or Removing Existing
/// Packages"): `Provides: old = %{version}-%{release}` and `Obsoletes:
/// old < $obsEVR`, a fixed bound just beyond the last release under the
/// old name. That is 2.4.0 for llama.cpp, whose version reads
/// 2.4.0+llama.cpp.<tag> (rpm orders that above 2.4.0 and
/// below 2.4.1, so `<= 2.4.0` would miss it). A runtime is versioned by
/// its SDK and built locally, so no last version is known: its bound is
/// its own version, inclusive, which takes the old package of the same
/// SDK and any older one (rpm matches Obsoletes against package names
/// only, rpm-dependencies(7), so the package does not obsolete its own
/// Provides).
#[test]
fn an_rpm_obsoletes_and_provides_the_old_package_of_its_component() {
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    // The engine: 2.4's `{OLD}-llama`, its own EVR spelled as rpm spells a
    // version.
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let rpm = rpm_relations(&f);
    for want in [
        format!("Obsoletes:      {OLD}-llama < 2.4.1"),
        format!("Provides:       {OLD}-llama = {ENGINE_EVR}"),
        "Conflicts:      llama-cpp".to_string(),
    ] {
        assert!(rpm.lines().any(|l| l == want), "{want} missing:\n{rpm}");
    }
}

// ── The standard layout under /usr ──────────────────────────────────

/// A fresh directory of this test's own under the temp dir.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `bytes` at `root/rel`, the directories made, with `mode`.
fn put(root: &Path, rel: &str, bytes: &[u8], mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, bytes).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
}

const ELF: &[u8] = b"\x7fELF\x02\x01\x01\0";

/// Every executable the build leaves in its `bin/` is a
/// command in /usr/bin as the real file (the per-executable links into
/// /opt are gone); the libraries and the ggml backends go to the private
/// /usr/lib/private-ai, never a system library directory; `pai-manager`
/// is internal and goes to /usr/libexec/private-ai, which the units call
/// by full path. Each lands in the package that owns it.
#[test]
fn executables_go_to_usr_bin_and_libraries_to_the_private_dir() {
    for exe in ["llama-server", "llama-bench", "llama", "llama-cli"] {
        assert_eq!(place(exe), format!("usr/bin/{exe}"));
        assert_eq!(components::of(&place(exe)), Component::Llama, "{exe}");
    }
    assert_eq!(place("pai"), "usr/bin/pai");
    assert_eq!(components::of(&place("pai")), Component::Cli);
    for lib in [
        "libggml-base.so.0",
        "libggml-base.so.0.9.0",
        "libggml.so.0",
        "libggml-cpu-zen4.so",
        "libggml-hip.so",
        "libggml-cuda.so",
        "libggml-vulkan.so",
        "libllama.so.0",
        "libmtmd.so.0",
        "libllama-server-impl.so",
    ] {
        assert_eq!(place(lib), format!("usr/lib/private-ai/{lib}"));
        assert_eq!(components::of(&place(lib)), Component::Llama, "{lib}");
    }
    assert_eq!(place("pai-manager"), "usr/libexec/private-ai/pai-manager");
    assert_eq!(components::of(&place("pai-manager")), Component::Core);
}

/// The executables in /usr/bin find libllama, the ggml backends and the
/// bundled runtimes through their RUNPATH, by absolute path: /usr/bin is
/// not beside them, so `$ORIGIN` no longer reaches them. The runtimes'
/// directory (`lib/`, where the ROCm tree keeps its layout and `.kpack`
/// sits beside it, as `<lib>/../.kpack` asks) and libomp's are named too.
/// No build path, dist path or /opt is left in it.
#[test]
fn the_runpath_names_the_private_library_dirs() {
    assert_eq!(
        runpath(),
        "/usr/lib/private-ai:/usr/lib/private-ai/lib/llvm/lib:\
         /usr/lib/private-ai/lib/rocm/lib:/usr/lib/private-ai/lib/cuda/lib:\
         /usr/lib/private-ai/lib/vulkan/lib"
    );
    let first = runpath().split(':').next().unwrap();
    let lib = place("libggml-base.so.0");
    assert_eq!(
        Some(first.trim_start_matches('/')),
        Path::new(&lib).parent().and_then(|p| p.to_str()),
        "the first entry is where the libraries are placed"
    );
}

/// The read-only data (the benchmark method, the language files, the
/// licences) under /usr/share/private-ai: the benchmark method in the
/// command line's package, `cli.toml` (what every program prints) in
/// the core's, the GUI's language files in the configurator's, each
/// package's own licences in that package.
#[test]
fn the_data_goes_under_usr_share_private_ai() {
    assert_eq!(share("benchmarks"), "usr/share/private-ai/benchmarks");
    assert_eq!(share("strings"), "usr/share/private-ai/strings");
    assert_eq!(
        share("licenses/llama"),
        "usr/share/private-ai/licenses/llama"
    );
    for (rel, want) in [
        (
            format!("{}/specs/standard-1.1.ini", share("benchmarks")),
            Component::Cli,
        ),
        (format!("{}/cli.toml", share("strings")), Component::Core),
    ] {
        assert_eq!(components::of(&rel), want, "{rel}");
    }
}

/// No package of the framework describes the configurator: the GUI is
/// packaged by nothing, so no summary and no long description of any
/// package names `pai-config` or a graphical configurator (the core's says
/// for whom it runs llama-server, and since 2.99.1 that is `pai` and
/// `pai-bff`).
#[test]
fn no_package_text_describes_the_configurator() {
    // A runtime words itself: `rt2_a_runtime_describes_itself_...`.
    for c in Component::ALL.into_iter().filter(|c| !c.is_runtime()) {
        let (summary, description) = texts(c, "1.0.0");
        for gone in ["pai-config", "configurator", "graphical"] {
            assert!(
                !summary.contains(gone) && !description.contains(gone),
                "{c:?} describes the configurator:\n{summary}\n{description}"
            );
        }
    }
}

// ── pai, the command line, in a package of its own ──────────────────

/// The version of every framework package in these tests: the
/// framework's alone, no `+llama.cpp...` any more.
const FW: &str = "2.99.1";

/// `pai` is a command in /usr/bin, in its own package.
#[test]
fn pai_goes_to_usr_bin_in_the_cli_package() {
    assert_eq!(place("pai"), "usr/bin/pai");
    assert_eq!(components::of(&place("pai")), Component::Cli);
}

/// The command line talks to the manager of the core package, so it
/// requires the core at its own version, and runs llama-bench and
/// llama-server from /usr/bin, so it requires llama.cpp at least at the
/// release it was built against; it requires nothing of the GUI and
/// recommends no graphics library. It has no predecessor in 2.4 (pai did
/// not exist), so it names no package of 2.4 or earlier: no Obsoletes,
/// no Provides.
#[test]
fn the_command_line_requires_core_exactly_llama_cpp_at_least_and_nothing_of_the_gui() {
    let f = fields_v(Component::Cli, FW, &[], Some(ENGINE_MIN));
    let mut lines: Vec<String> = rpm_relations(&f).lines().map(str::to_string).collect();
    lines.sort();
    assert_eq!(
        lines,
        [
            format!("Requires:       llama.cpp >= {ENGINE_EVR}"),
            format!("Requires:       private-ai-framework-core = {FW}"),
        ]
    );
    assert_eq!(
        deb_relations(&f),
        (String::new(), String::new(), String::new())
    );
}

/// The point of the split: the command line's `.deb` installs on a
/// headless server. Whatever dpkg-shlibdeps answers for `pai` (or the
/// fixed list when it gives none), the core's package and llama.cpp's,
/// and nothing of the GUI: no configurator package, no font or windowing
/// library.
#[test]
fn the_cli_deb_depends_on_core_and_llama_cpp_and_no_graphics_library() {
    let f = fields_v(Component::Cli, FW, &[], Some(ENGINE_MIN));
    for scanned in ["", "libc6 (>= 2.34), libgcc-s1 (>= 4.2)"] {
        let depends = depends_line(&f, scanned);
        let parts: Vec<&str> = depends.split(", ").collect();
        for want in [
            format!("private-ai-framework-core (= {FW})"),
            format!("llama.cpp (>= {ENGINE_MIN})"),
        ] {
            assert!(
                parts.contains(&want.as_str()),
                "{scanned:?}: {want} missing in {depends}"
            );
        }
        assert!(
            parts.iter().any(|p| p.starts_with("libc6")),
            "{scanned:?}: {depends}"
        );
        for gui in [
            "private-ai-framework-config",
            "libfontconfig",
            "libfreetype",
            "libxkbcommon",
            "libwayland",
            "libx11",
            "libxcursor",
            "libxi6",
            "libegl",
            "libgl",
        ] {
            assert!(!depends.contains(gui), "{scanned:?}: {gui} in {depends}");
        }
    }
}

/// The engine's Depends is its scanned list and nothing else: no
/// maintainer script any more (they went to the core), nothing of the
/// framework. The core's: its scanned list, llama.cpp at least at the
/// release it was built against, and what its maintainer scripts need.
#[test]
fn the_deb_depends_of_the_engine_the_core_and_the_others() {
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    assert_eq!(depends_line(&f, "libc6 (>= 2.34)"), "libc6 (>= 2.34)");
    let f = fields_v(Component::Core, FW, &[], Some(ENGINE_MIN));
    let depends = depends_line(&f, "libc6 (>= 2.34)");
    let mut parts: Vec<&str> = depends.split(", ").collect();
    parts.sort();
    let llama = format!("llama.cpp (>= {ENGINE_MIN})");
    let mut want = vec![
        "libc6 (>= 2.34)",
        llama.as_str(),
        "systemd | systemd-standalone-sysusers | systemd-sysusers",
    ];
    want.sort();
    assert_eq!(parts, want, "{depends}");
    assert_eq!(
        system_files::deb_depends(Component::Core),
        "systemd | systemd-standalone-sysusers | systemd-sysusers"
    );
}

/// The control file of the command line's `.deb`: its identity and its
/// Depends, and no Conflicts, Replaces or Provides, since no package of
/// 2.4 or earlier held pai.
#[test]
fn the_cli_deb_names_no_package_of_2_4() {
    let f = fields_v(Component::Cli, FW, &[], Some(ENGINE_MIN));
    let depends = format!("libc6, private-ai-framework-core (= {FW}), llama.cpp (>= {ENGINE_MIN})");
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", &depends);
    let lines: Vec<&str> = text.lines().collect();
    for want in [
        "Package: private-ai-framework-cli".to_string(),
        format!("Version: {FW}"),
        format!("Depends: {depends}"),
    ] {
        assert!(lines.contains(&want.as_str()), "{want} missing:\n{text}");
    }
    for tag in [
        "Conflicts:",
        "Replaces:",
        "Provides:",
        "Breaks:",
        "Recommends:",
    ] {
        assert!(
            !lines.iter().any(|l| l.starts_with(tag)),
            "{tag} in:\n{text}"
        );
    }
    assert!(!text.contains(OLD), "{text}");
}

/// The command line's `.rpm` lists its files (`pai`, the benchmark
/// method, its licences and copyright) and nothing of the
/// GUI's, and names no package of 2.4 or earlier.
#[test]
fn the_cli_rpm_spec_lists_its_files() {
    let dir = scratch("rpm-spec-cli");
    let cli = dir.join("cli");
    for (rel, mode) in [
        ("usr/bin/pai", 0o755),
        (
            "usr/share/private-ai/benchmarks/specs/standard-1.1.ini",
            0o644,
        ),
        (
            "usr/share/private-ai/benchmarks/prompts/bench-prompt-43k-1.0.txt",
            0o644,
        ),
        ("usr/share/private-ai/licenses/cli/README.txt", 0o644),
        ("usr/share/doc/private-ai-framework-cli/copyright", 0o644),
    ] {
        put(&cli, rel, ELF, mode);
    }
    let f = fields_v(Component::Cli, FW, &[], Some(ENGINE_MIN));
    let spec = rpm_spec(&f, "MIT", "libggml", &cli);
    check_files(&spec, &cli);
    std::fs::remove_dir_all(&dir).unwrap();
    let lines: Vec<&str> = spec.lines().collect();
    for want in [
        "Name:           private-ai-framework-cli".to_string(),
        format!("Version:        {FW}"),
        "Release:        1".to_string(),
        format!("Requires:       private-ai-framework-core = {FW}"),
        format!("Requires:       llama.cpp >= {ENGINE_EVR}"),
    ] {
        assert!(lines.contains(&want.as_str()), "{want} missing:\n{spec}");
    }
    assert!(!spec.contains("Epoch:"), "{spec}");
    assert!(!spec.contains(OLD), "{spec}");
    assert!(!spec.contains("Obsoletes:"), "{spec}");
    assert!(!spec.contains("org.privateai.Config"), "{spec}");
    let files = files_section(&spec);
    assert_eq!(
        files,
        [
            "/usr/share/doc/private-ai-framework-cli",
            "/usr/bin/*",
            "/usr/share/private-ai",
        ],
        "{spec}"
    );
}

/// The descriptions say which program each package holds: the command
/// line's is `pai` and says it needs no graphics library, the core's is the
/// service. Since 2.99.1 no package describes a graphical configurator
/// (above).
#[test]
fn the_descriptions_tell_the_command_line_from_the_service() {
    let (summary, description) = texts(Component::Cli, "v0.9.0");
    assert!(summary.starts_with("pai:"), "{summary}");
    assert!(!summary.contains("GUI"), "{summary}");
    assert!(description.contains("pai"), "{description}");
    let (summary, _) = texts(Component::Core, "v0.9.0");
    assert!(summary.starts_with("pai-manager:"), "{summary}");
}

/// The command line's package text is in the product's current words: a
/// model's settings are its model profiles, so the summary names
/// profiles. Every other byte of the long description stands.
#[test]
fn the_cli_package_text_says_model_profiles() {
    let (summary, description) = texts(Component::Cli, "v0.9.0");
    assert_eq!(
        summary, "pai: command line for llama-server, its profiles and benchmarks",
        "{summary}"
    );
    assert_eq!(
        description,
        "pai, the command line of the framework: server.ini and the per-model models.ini\n\
             through the manager, the server's control and the benchmarks, with the\n\
             benchmark method. It needs no graphics library.\n"
    );
}

/// The same summary ships in both Linux formats: the `.deb` control's
/// `Description:` line and the `.rpm` spec's `Summary:` line.
#[test]
fn both_linux_formats_ship_the_cli_summary() {
    const WANT: &str = "pai: command line for llama-server, its profiles and benchmarks";
    let (summary, description) = texts(Component::Cli, "v0.9.0");
    let mut f = fields_v(Component::Cli, FW, &[], Some(ENGINE_MIN));
    f.summary = summary;
    f.description = &description;
    let control = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", "");
    assert!(
        control.contains(&format!("Description: {WANT}\n")),
        "{control}"
    );
    let dir = scratch("rpm-cli-summary");
    let spec = rpm_spec(&f, "MIT", "libggml", &dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let line = spec
        .lines()
        .find(|l| l.starts_with("Summary:"))
        .expect("the spec has a Summary");
    assert_eq!(line, format!("Summary:        {WANT}"), "{spec}");
}

/// The `%files` lines of a spec, by path: a `%config(...)` line gives
/// its path, other directives (`%defattr`) none.
fn files_section(spec: &str) -> Vec<String> {
    spec.split_once("\n%files\n")
        .map(|(_, rest)| rest)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter_map(|l| match l.strip_prefix("%config") {
            Some(rest) => rest.split_once(' ').map(|(_, p)| p.trim()),
            None => Some(l),
        })
        .filter(|l| !l.is_empty() && !l.starts_with('%'))
        .map(str::to_string)
        .collect()
}

/// Whether a `%files` line takes `path`: the path itself, a directory
/// above it, or a `<dir>/*` glob of its directory.
fn covers(line: &str, path: &str) -> bool {
    if let Some(dir) = line.strip_suffix("/*") {
        return Path::new(path).parent() == Some(Path::new(dir));
    }
    if line.contains('*') {
        let (head, tail) = line.split_once('*').unwrap();
        return path.starts_with(head) && path.ends_with(tail);
    }
    path == line || path.starts_with(&format!("{line}/"))
}

/// Checks `%files` against `root` as rpmbuild does: each line must take
/// a file of the tree (a line without a match stops rpmbuild), every file
/// must be taken, and no line may claim a directory of the system.
fn check_files(spec: &str, root: &Path) {
    let files = files_section(spec);
    let tree: Vec<String> = walk(root)
        .into_iter()
        .filter(|p| !p.is_dir())
        .map(|p| format!("/{}", p.strip_prefix(root).unwrap().display()))
        .collect();
    for line in &files {
        assert!(
            !line.contains("opt/private-ai"),
            "nothing under /opt: {line}\n{spec}"
        );
        assert!(
            ![
                "/usr",
                "/usr/bin",
                "/usr/lib",
                "/usr/libexec",
                "/usr/share",
                "/usr/share/doc",
                "/usr/share/applications",
                "/usr/share/icons",
                "/usr/lib/systemd",
                "/usr/lib/systemd/system",
                "/usr/lib/sysusers.d",
                "/usr/lib/tmpfiles.d",
                "/usr/share/dbus-1",
                "/usr/share/dbus-1/system.d",
                "/usr/share/polkit-1",
                "/usr/share/polkit-1/actions",
                "/etc",
            ]
            .contains(&line.as_str()),
            "{line} would own a directory of the system:\n{spec}"
        );
        assert!(
            tree.iter().any(|f| covers(line, f)),
            "{line} takes no file of the package (rpmbuild stops):\n{spec}"
        );
    }
    for f in &tree {
        assert!(
            files.iter().any(|l| covers(l, f)),
            "{f} is in no %files line:\n{spec}"
        );
    }
}

/// The engine's `.rpm` takes its shipped defaults in
/// /usr/share/private-ai/llama.cpp, each file in exactly one `%files`
/// line (rpmbuild warns "File listed twice" otherwise), and never
/// /etc/llama.cpp, which its scriptlets fill and the manager writes: no
/// `%config` file, so an upgrade never replaces or saves one aside.
#[test]
fn the_engine_rpm_takes_its_defaults_once_and_no_etc_file() {
    let dir = scratch("rpm-spec-defaults");
    let llama = dir.join("llama");
    for (rel, mode) in [
        ("usr/bin/llama-server", 0o755),
        ("usr/lib/private-ai/libggml-base.so.0", 0o755),
        ("usr/share/doc/llama.cpp/copyright", 0o644),
        ("usr/share/private-ai/licenses/llama/README.txt", 0o644),
    ] {
        put(&llama, rel, ELF, mode);
    }
    let defaults: Vec<(&str, String)> = system_files::files()
        .into_iter()
        .filter(|(rel, _)| rel.starts_with("usr/share/private-ai/llama.cpp/"))
        .collect();
    let mut names: Vec<&str> = defaults.iter().map(|(r, _)| *r).collect();
    names.sort();
    let mut want: Vec<&str> = vec![
        "usr/share/private-ai/llama.cpp/instance-profiles.ini",
        "usr/share/private-ai/llama.cpp/instances.ini",
        "usr/share/private-ai/llama.cpp/models.ini",
        "usr/share/private-ai/llama.cpp/server@default.ini",
    ];
    want.sort();
    assert_eq!(names, want);
    for (rel, text) in &defaults {
        put(&llama, rel, text.as_bytes(), 0o644);
    }
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let spec = rpm_spec(&f, "MIT", "libggml", &llama);
    check_files(&spec, &llama);
    let listed = files_section(&spec);
    for (rel, _) in &defaults {
        let path = format!("/{rel}");
        let n = listed.iter().filter(|l| covers(l, &path)).count();
        assert_eq!(n, 1, "{path} in {n} %files lines:\n{spec}");
    }
    assert!(!listed.iter().any(|l| l.starts_with("/etc")), "{spec}");
    assert!(
        !spec.lines().any(|l| l.trim_start().starts_with("%config")),
        "{spec}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The core's `.rpm` takes the PAM service of the web sign-in as
/// `%config(noreplace)` (rpm-spec(5): a locally modified file is kept
/// on update, the new one saved as `.rpmnew`), in exactly one `%files`
/// line and never as a plain one; `build_rpm` writes the `.rpm` text
/// ([`system_files::write_rpm_files`]) before it writes the spec, which
/// lists what the tree holds. The engine's `.rpm` has no /etc file.
#[test]
fn the_core_rpm_takes_the_pam_service_as_a_noreplace_config_file() {
    let dir = scratch("rpm-pam");
    let core = dir.join("core");
    for (rel, mode) in [
        ("usr/libexec/private-ai/pai-manager", 0o755),
        ("usr/share/private-ai/strings/cli.toml", 0o644),
        ("usr/share/doc/private-ai-framework-core/copyright", 0o644),
        ("usr/share/private-ai/licenses/core/README.txt", 0o644),
    ] {
        put(&core, rel, ELF, mode);
    }
    for (rel, text) in system_files::files()
        .into_iter()
        .filter(|(rel, _)| components::of(rel) == Component::Core)
    {
        put(&core, rel, text.as_bytes(), 0o644);
    }
    put(&core, "etc/pam.d/private-ai", b"#%PAM-1.0\n", 0o644);
    let f = fields_v(Component::Core, FW, &[], Some(ENGINE_MIN));
    let spec = rpm_spec(&f, "MIT", "libggml\\\\-base", &core);
    check_files(&spec, &core);
    let after = spec.split_once("\n%files\n").unwrap().1;
    let pam: Vec<&str> = after
        .lines()
        .map(str::trim)
        .filter(|l| l.ends_with("/etc/pam.d/private-ai"))
        .collect();
    assert_eq!(pam, ["%config(noreplace) /etc/pam.d/private-ai"], "{spec}");
    let src = include_str!("package.rs");
    let code = src.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    let build = code
        .split("fn build_rpm(")
        .nth(1)
        .and_then(|r| r.split("\nfn ").next())
        .expect("build_rpm()");
    let writes = build
        .find("system_files::write_rpm_files(root, f.component)")
        .expect("build_rpm() does not write the .rpm files");
    assert!(
        writes < build.find("rpm_spec(").expect("rpm_spec in build_rpm"),
        "the spec is written before the .rpm files"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The engine's `.rpm` takes its tmpfiles.d entry (the shared models
/// folder) by name, in one `%files` line, never /usr/lib/tmpfiles.d,
/// which systemd owns; no other package takes it.
#[test]
fn the_engine_rpm_takes_its_tmpfiles_entry_by_name() {
    let rel = "usr/lib/tmpfiles.d/llama.cpp.conf";
    let text = system_files::files()
        .into_iter()
        .find(|(r, _)| *r == rel)
        .unwrap_or_else(|| panic!("{rel} is not among the system files"))
        .1;
    let dir = scratch("rpm-spec-tmpfiles");
    let llama = dir.join("llama");
    put(&llama, "usr/bin/llama-server", ELF, 0o755);
    put(&llama, rel, text.as_bytes(), 0o644);
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let spec = rpm_spec(&f, "MIT", "libggml", &llama);
    check_files(&spec, &llama);
    let listed = files_section(&spec);
    let path = format!("/{rel}");
    assert_eq!(
        listed.iter().filter(|l| **l == path).count(),
        1,
        "{path} by name, once:\n{spec}"
    );
    assert_eq!(components::of(rel), Component::Llama);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The `.rpm` of each package lists the /usr layout in `%files`, nothing
/// more (a line without a match stops rpmbuild) and no directory of the
/// system; the libraries under /usr/lib/private-ai are provided to no one
/// (a system package asking for `libvulkan.so.1` must not get ours); the
/// relations stay.
#[test]
fn the_rpm_spec_lists_the_usr_layout() {
    let dir = scratch("rpm-spec");
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];

    let llama = dir.join("llama");
    for (rel, mode) in [
        ("usr/bin/llama-server", 0o755),
        ("usr/bin/llama-bench", 0o755),
        ("usr/lib/private-ai/libggml-base.so.0", 0o755),
        ("usr/lib/private-ai/libggml-hip.so", 0o755),
        ("usr/lib/private-ai/lib/llvm/lib/libomp.so", 0o755),
        ("usr/share/doc/llama.cpp/copyright", 0o644),
        ("usr/share/private-ai/licenses/llama/README.txt", 0o644),
    ] {
        put(&llama, rel, ELF, mode);
    }
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let spec = rpm_spec(&f, "MIT", "libggml\\\\-base|libomp", &llama);
    check_files(&spec, &llama);
    let lines: Vec<&str> = spec.lines().collect();
    assert!(
        lines.contains(&"%global __provides_exclude_from ^/usr/lib/private-ai/.*$"),
        "{spec}"
    );
    assert!(
        lines.contains(&"%global __requires_exclude ^(libggml\\\\-base|libomp|libcuda)\\\\.so"),
        "{spec}"
    );
    for want in [
        "Name:           llama.cpp",
        "Epoch:          1",
        "Version:        1.0.0",
        "Release:        pai7",
        "License:        MIT",
        "Conflicts:      llama-cpp",
    ] {
        assert!(lines.contains(&want), "{want} missing:\n{spec}");
    }
    for line in rpm_relations(&f).lines() {
        assert!(lines.contains(&line), "{line} missing:\n{spec}");
    }
    assert!(!spec.contains("opt/private-ai"), "{spec}");

    let cli = dir.join("cli");
    for rel in [
        "usr/bin/pai",
        "usr/share/private-ai/benchmarks/specs/standard-1.1.ini",
        "usr/share/private-ai/licenses/cli/README.txt",
        "usr/share/doc/private-ai-framework-cli/copyright",
    ] {
        put(&cli, rel, ELF, 0o644);
    }
    let f = fields_v(Component::Cli, FW, &[], Some(ENGINE_MIN));
    // A framework package: the field is the value `rpm_license` answers for
    // `Product::Framework`, AGPL first, MIT kept for llama.cpp.
    let spec = rpm_spec(&f, "AGPL-3.0-or-later AND MIT", "libggml", &cli);
    assert!(
        spec.lines()
            .any(|l| l == "License:        AGPL-3.0-or-later AND MIT"),
        "the framework's spec does not carry the field:\n{spec}"
    );
    check_files(&spec, &cli);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// dpkg-shlibdeps scans every ELF program and library the package
/// installs, in /usr/bin, /usr/libexec/private-ai and /usr/lib/private-ai,
/// but libggml-cuda.so and the CUDA libraries (they link the NVIDIA
/// driver's libcuda.so.1, which no Debian package provides) and no data
/// file.
#[test]
fn dpkg_shlibdeps_scans_the_programs_and_libraries_of_the_usr_layout() {
    let root = scratch("shlibdeps");
    for (rel, bytes, mode) in [
        ("usr/bin/llama-server", ELF, 0o755),
        ("usr/libexec/private-ai/pai-manager", ELF, 0o755),
        ("usr/lib/private-ai/libggml-base.so.0", ELF, 0o755),
        ("usr/lib/private-ai/libggml-cuda.so", ELF, 0o755),
        ("usr/lib/private-ai/lib/libcublas.so.13", ELF, 0o755),
        (
            "usr/lib/private-ai/lib/rocblas/library/Kernels.so-000-gfx1201.dat",
            b"data".as_slice(),
            0o644,
        ),
        (
            "usr/share/private-ai/benchmarks/specs/standard-1.1.ini",
            b"[x]".as_slice(),
            0o644,
        ),
        (
            "usr/share/doc/private-ai-framework-llama/copyright",
            b"MIT".as_slice(),
            0o644,
        ),
    ] {
        put(&root, rel, bytes, mode);
    }
    let mut got: Vec<String> = shlibdeps_inputs(&root)
        .iter()
        .map(|p| p.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    got.sort();
    assert_eq!(
        got,
        [
            "usr/bin/llama-server",
            "usr/lib/private-ai/libggml-base.so.0",
            "usr/libexec/private-ai/pai-manager",
        ]
    );
    std::fs::remove_dir_all(&root).unwrap();
}

/// The libraries of the five packages, which no package provides to the
/// system or requires from it, are found under /usr/lib/private-ai: the
/// rpm's requires filter and dpkg-shlibdeps' private library dirs. Missed,
/// the llama.cpp package would require a `libggml-base.so.0` from the
/// system and could not install.
#[test]
fn the_private_libraries_are_found_in_the_usr_layout() {
    let roots = scratch("private-libs");
    for rel in [
        "llama/usr/bin/llama-server",
        "llama/usr/lib/private-ai/libggml-base.so.0",
        "cuda/usr/lib/private-ai/lib/libcublas.so.13",
        "rocm/usr/lib/private-ai/lib/llvm/lib/libLLVM.so.24.0git",
    ] {
        put(&roots, rel, ELF, 0o755);
    }
    let present = [Component::Llama, Component::Rocm, Component::Cuda];
    assert_eq!(
        library_stems(&roots, &present),
        "libLLVM|libcublas|libggml-base"
    );
    let want: BTreeSet<String> = [
        "llama/usr/lib/private-ai",
        "cuda/usr/lib/private-ai/lib",
        "rocm/usr/lib/private-ai/lib/llvm/lib",
    ]
    .iter()
    .map(|d| format!("-l{}", roots.join(d).display()))
    .collect();
    assert_eq!(private_library_dirs(&roots, &present), want);
    std::fs::remove_dir_all(&roots).unwrap();
}

// ── The system files of the services ────────────────────────────────

/// The units call pai-manager by full path, where `place` puts it.
#[test]
fn the_units_run_pai_manager_where_the_package_places_it() {
    use super::super::system_files::{instance_unit, manager_unit};
    let exe = format!("/{}", place("pai-manager"));
    let manager = manager_unit();
    assert!(
        manager.contains(&format!("\nExecStart={exe} serve\n")),
        "{manager}"
    );
    let instance = instance_unit();
    assert!(
        instance.contains(&format!("\nExecStart={exe} run-instance %i\n")),
        "{instance}"
    );
}

/// The core's `.rpm` lists each of its system files by name in `%files`
/// (never their directories, which systemd, dbus and polkit own), runs
/// its scriptlets (before `%files`, whose lines run to the end of the
/// spec), and needs systemd for them (Fedora's `%systemd_requires`:
/// Requires(post), (preun), (postun); %pre and %posttrans too, since
/// the stop before an upgrade and the start are there). rpm (4.19 and later) turns each `m` line of the sysusers.d
/// file into a `Requires: group(<group>)`; render and video may be
/// provided by no package of an older distribution, and the `m` line
/// creates a missing group anyway, so they are weak
/// (`_use_weak_usergroup_deps`, /usr/lib/rpm/fileattrs/sysusers.attr).
/// The configurator's `.rpm` has none of it; the engine's runs its own
/// scriptlets (its instance unit).
#[test]
fn the_core_rpm_ships_the_system_files_and_their_scriptlets() {
    use super::super::system_files::{files, rpm_scriptlets};
    let dir = scratch("rpm-system-files");
    let core = dir.join("core");
    for (rel, mode) in [
        ("usr/libexec/private-ai/pai-manager", 0o755),
        ("usr/share/private-ai/strings/cli.toml", 0o644),
        ("usr/share/doc/private-ai-framework-core/copyright", 0o644),
        ("usr/share/private-ai/licenses/core/README.txt", 0o644),
    ] {
        put(&core, rel, ELF, mode);
    }
    let ours: Vec<(&str, String)> = files()
        .into_iter()
        .filter(|(rel, _)| components::of(rel) == Component::Core)
        .collect();
    assert_eq!(ours.len(), 9, "{ours:?}");
    for (rel, text) in &ours {
        put(&core, rel, text.as_bytes(), 0o644);
    }
    let f = fields_v(Component::Core, FW, &[], Some(ENGINE_MIN));
    let spec = rpm_spec(&f, "MIT", "libggml\\\\-base", &core);
    check_files(&spec, &core);
    let listed = files_section(&spec);
    for (rel, _) in &ours {
        let line = format!("/{rel}");
        assert!(listed.contains(&line), "{line} missing:\n{spec}");
    }
    let scriptlets = rpm_scriptlets(Component::Core);
    assert!(!scriptlets.is_empty());
    let at = spec
        .find(&scriptlets)
        .unwrap_or_else(|| panic!("the scriptlets are missing:\n{spec}"));
    assert!(at < spec.find("\n%files\n").unwrap(), "{spec}");
    let lines: Vec<&str> = spec.lines().collect();
    assert!(
        lines.contains(&"%global _use_weak_usergroup_deps 1"),
        "{spec}"
    );
    for tag in ["pre", "post", "preun", "postun", "posttrans"] {
        let want = format!("Requires({tag}): systemd");
        assert!(
            rpm_relations(&f)
                .lines()
                .any(|l| l.split_whitespace().collect::<Vec<_>>()
                    == want.split_whitespace().collect::<Vec<_>>()),
            "{want} missing:\n{}",
            rpm_relations(&f)
        );
    }

    let cli = dir.join("cli");
    for rel in [
        "usr/bin/pai",
        "usr/share/doc/private-ai-framework-cli/copyright",
    ] {
        put(&cli, rel, ELF, 0o644);
    }
    let llama = dir.join("llama");
    for rel in [
        "usr/bin/llama-server",
        "usr/lib/private-ai/libggml-base.so.0",
        "usr/share/doc/llama.cpp/copyright",
    ] {
        put(&llama, rel, ELF, 0o755);
    }
    // The engine runs its own scriptlets (its instance unit), before %files.
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let engine = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let spec = rpm_spec(&engine, "MIT", "libggml", &llama);
    let scriptlets = rpm_scriptlets(Component::Llama);
    assert!(!scriptlets.is_empty());
    let at = spec
        .find(&scriptlets)
        .unwrap_or_else(|| panic!("the engine's scriptlets are missing:\n{spec}"));
    assert!(at < spec.find("\n%files\n").unwrap(), "{spec}");
    // A framework package that is not the core carries no scriptlet.
    for (f, root) in [(fields_v(Component::Cli, FW, &[], Some(ENGINE_MIN)), &cli)] {
        let spec = rpm_spec(&f, "MIT", "libggml", root);
        check_files(&spec, root);
        for scriptlet in ["%pre", "%post", "%preun", "%postun", "%posttrans"] {
            assert!(
                !spec.lines().any(|l| l.trim() == scriptlet),
                "{scriptlet} in {:?}:\n{spec}",
                f.component
            );
        }
        assert!(!rpm_relations(&f).contains("Requires(post)"));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

// ── pai-bff, the web service, in a package of its own ───────────────

/// pai-bff is a service, not a user command: beside pai-manager in
/// /usr/libexec/private-ai, in the bff's package.
#[test]
fn pai_bff_goes_to_libexec_in_the_bff_package() {
    assert_eq!(place("pai-bff"), "usr/libexec/private-ai/pai-bff");
    assert_eq!(components::of(&place("pai-bff")), Component::Bff);
    assert_eq!(place("pai-manager"), "usr/libexec/private-ai/pai-manager");
}

/// The bff's unit calls pai-bff by full path, where `place` puts it.
#[test]
fn the_bff_unit_runs_pai_bff_where_the_package_places_it() {
    let exe = format!("/{}", place("pai-bff"));
    let unit = super::super::system_files::bff_unit();
    assert!(unit.contains(&format!("\nExecStart={exe}\n")), "{unit}");
}

/// The bff talks to the manager of the core package, so it requires
/// that package at its own version, like the command line; it never runs
/// the engine, so it does not require llama.cpp; nothing of the GUI or
/// the command line. It has no predecessor in 2.4, so it names no
/// package of 2.4 or earlier. Its scriptlets run systemctl, so the
/// `.rpm` needs systemd for them, as the core package does.
#[test]
fn the_bff_requires_core_exactly_and_systemd_for_its_scriptlets() {
    let f = fields_v(Component::Bff, FW, &[], None);
    let rpm = rpm_relations(&f);
    let mut lines: Vec<String> = rpm
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    // DS2: the launcher runs `pai web` and `pai` is the cli package's, so the
    // bff RECOMMENDS the cli (a weak dependency, the Requires stay as they were).
    let recommends: Vec<String> = lines
        .iter()
        .filter(|l| l.starts_with("Recommends:"))
        .cloned()
        .collect();
    assert_eq!(recommends.len(), 1, "{rpm}");
    assert!(recommends[0].contains("private-ai-framework-cli"), "{rpm}");
    lines.retain(|l| !l.starts_with("Recommends:"));
    lines.sort();
    let mut want = vec![
        format!("Requires: private-ai-framework-core = {FW}"),
        "Requires(pre): systemd".to_string(),
        "Requires(post): systemd".to_string(),
        "Requires(preun): systemd".to_string(),
        "Requires(postun): systemd".to_string(),
        "Requires(posttrans): systemd".to_string(),
    ];
    want.sort();
    assert_eq!(lines, want, "{rpm}");
    let (recommends, breaks, conflicts) = deb_relations(&f);
    assert!(
        recommends.contains("private-ai-framework-cli"),
        "{recommends:?}"
    );
    assert_eq!((breaks, conflicts), (String::new(), String::new()));
    let depends = depends_line(&f, "libc6");
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", &depends);
    assert!(
        text.lines()
            .any(|l| l.starts_with("Recommends:") && l.contains("private-ai-framework-cli")),
        "the bff's control has no Recommends of the cli:\n{text}"
    );
}

/// The engine's scriptlets run systemctl (its instances), so its `.rpm`
/// needs systemd for each scriptlet it has, as the core and the bff do
/// (Fedora's `%systemd_requires`, plus %pre and %posttrans), and for no
/// scriptlet it lacks; its runtimes run no scriptlet and need nothing.
#[test]
fn the_engine_rpm_requires_systemd_for_each_of_its_scriptlets() {
    use super::super::system_files::rpm_scriptlets;
    let scriptlets = rpm_scriptlets(Component::Llama);
    let has: Vec<&str> = scriptlets
        .lines()
        .filter_map(|l| l.trim().strip_prefix('%'))
        .collect();
    assert!(
        has.contains(&"pre") && has.contains(&"posttrans"),
        "{scriptlets}"
    );
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let rpm = rpm_relations(&f);
    let lines: Vec<String> = rpm
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    for tag in ["pre", "post", "preun", "postun", "posttrans"] {
        let want = format!("Requires({tag}): systemd");
        assert_eq!(
            lines.contains(&want),
            has.contains(&tag),
            "{want}: the engine's scriptlets are {has:?}\n{rpm}"
        );
    }
    for (c, v) in [
        (Component::Rocm, "10.1.0"),
        (Component::Vulkan, "1.4.328.1"),
    ] {
        let rpm = rpm_relations(&fields_v(c, v, &[], None));
        assert!(!rpm.contains("Requires("), "{c:?}:\n{rpm}");
    }
}

/// The bff's `.deb` Depends: what dpkg-shlibdeps found for pai-bff (or
/// the fixed C libraries when it gives none) and the core's package at
/// its version; not the engine, no GUI, no command line, no graphics
/// library; and, since its postinst creates its static user, what
/// systemd-sysusers comes in, as the core's does
/// (system_files::deb_depends).
#[test]
fn the_bff_deb_depends_on_core_sysusers_and_nothing_of_the_front_ends() {
    let f = fields_v(Component::Bff, FW, &[], None);
    for scanned in ["", "libc6 (>= 2.34), libgcc-s1 (>= 4.2)"] {
        let depends = depends_line(&f, scanned);
        let parts: Vec<&str> = depends.split(", ").collect();
        assert!(
            parts.contains(&format!("private-ai-framework-core (= {FW})").as_str()),
            "{scanned:?}: {depends}"
        );
        assert!(
            parts.iter().any(|p| p.starts_with("libc6")),
            "{scanned:?}: {depends}"
        );
        assert!(
            parts.contains(&"systemd | systemd-standalone-sysusers | systemd-sysusers"),
            "{scanned:?}: {depends}"
        );
        for other in [
            "private-ai-framework-config",
            "private-ai-framework-cli",
            "libfontconfig",
            "libfreetype",
            "libxkbcommon",
            "libwayland",
            "libx11",
            "libegl",
            "llama.cpp",
        ] {
            assert!(
                !depends.contains(other),
                "{scanned:?}: {other} in {depends}"
            );
        }
    }
}

/// The bff's control file: its identity and Depends, and no
/// Conflicts, Replaces or Provides (no package of 2.4 held it).
#[test]
fn the_bff_deb_names_no_package_of_2_4() {
    let f = fields_v(Component::Bff, FW, &[], None);
    let depends = format!("libc6, private-ai-framework-core (= {FW})");
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", &depends);
    let lines: Vec<&str> = text.lines().collect();
    for want in [
        "Package: private-ai-framework-bff".to_string(),
        format!("Version: {FW}"),
        format!("Depends: {depends}"),
    ] {
        assert!(lines.contains(&want.as_str()), "{want} missing:\n{text}");
    }
    for tag in ["Conflicts:", "Replaces:", "Provides:", "Breaks:"] {
        assert!(
            !lines.iter().any(|l| l.starts_with(tag)),
            "{tag} in:\n{text}"
        );
    }
    assert!(!text.contains(OLD), "{text}");
}

/// The bff's `.rpm` lists its files as rpmbuild checks them (pai-bff,
/// every system file of its package by name, its unit and the
/// sysusers.d entry of its user, never their directories, its licences
/// and copyright), runs its scriptlets before `%files`, and names no
/// package of 2.4 or earlier.
#[test]
fn the_bff_rpm_spec_lists_its_files_and_scriptlets() {
    use super::super::system_files::{files, rpm_scriptlets};
    let dir = scratch("rpm-spec-bff");
    let bff = dir.join("bff");
    for (rel, mode) in [
        ("usr/libexec/private-ai/pai-bff", 0o755),
        ("usr/share/private-ai/licenses/bff/README.txt", 0o644),
        ("usr/share/doc/private-ai-framework-bff/copyright", 0o644),
    ] {
        put(&bff, rel, ELF, mode);
    }
    let ours: Vec<(&str, String)> = files()
        .into_iter()
        .filter(|(rel, _)| components::of(rel) == Component::Bff)
        .collect();
    let paths: Vec<&str> = ours.iter().map(|(rel, _)| *rel).collect();
    assert_eq!(
        paths,
        [
            "usr/lib/systemd/system/private-ai-bff.service",
            "usr/lib/sysusers.d/private-ai-bff.conf"
        ]
    );
    for (rel, text) in &ours {
        put(&bff, rel, text.as_bytes(), 0o644);
    }
    let f = fields_v(Component::Bff, FW, &[], None);
    let spec = rpm_spec(&f, "MIT", "libggml", &bff);
    check_files(&spec, &bff);
    std::fs::remove_dir_all(&dir).unwrap();
    let lines: Vec<&str> = spec.lines().collect();
    for want in [
        "Name:           private-ai-framework-bff".to_string(),
        format!("Version:        {FW}"),
    ] {
        assert!(lines.contains(&want.as_str()), "{want} missing:\n{spec}");
    }
    for line in rpm_relations(&f).lines() {
        assert!(lines.contains(&line), "{line} missing:\n{spec}");
    }
    let listed = files_section(&spec);
    for rel in paths {
        let line = format!("/{rel}");
        assert!(listed.contains(&line), "{line} missing:\n{spec}");
    }
    let scriptlets = rpm_scriptlets(Component::Bff);
    assert!(!scriptlets.is_empty());
    let at = spec
        .find(&scriptlets)
        .unwrap_or_else(|| panic!("the scriptlets are missing:\n{spec}"));
    assert!(at < spec.find("\n%files\n").unwrap(), "{spec}");
    assert!(!spec.contains(OLD), "{spec}");
    assert!(!spec.contains("Obsoletes:"), "{spec}");
    assert!(!spec.contains("org.privateai.Config"), "{spec}");
}

/// The description says what the package holds: pai-bff, the web
/// service.
#[test]
fn the_bff_description_names_the_web_service() {
    let (summary, description) = texts(Component::Bff, "v0.9.0");
    assert!(summary.starts_with("pai-bff:"), "{summary}");
    assert!(description.contains("pai-bff"), "{description}");
    assert!(description.to_lowercase().contains("web"), "{description}");
    assert!(!description.contains('\u{2014}'), "{description}");
}

/// The package phase itself (`run`, which needs a build and is not run
/// here): pai-bff is copied from cargo's release dir, as pai-manager is,
/// to where `place` says. The packages that run the engine (the
/// configurator, the command line, the core) require llama.cpp at least
/// at `llama_cpp_min`; the bff does not. The engine's version comes from
/// `llama_cpp_version`, and no package carries `+llama.cpp.<tag>` any
/// more. Read from the code before the tests.
#[test]
fn the_package_phase_stages_pai_bff_and_versions_the_engine_apart() {
    let src = include_str!("package.rs");
    let code = src.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    assert!(
        code.contains(r#""cargo-target/release/pai-bff""#),
        "run() does not take pai-bff from cargo's release dir"
    );
    assert!(
        code.contains(r#"place("pai-bff")"#),
        "run() does not stage pai-bff where place() says"
    );
    let field = code
        .split("depends_on_llama: ")
        .nth(1)
        .and_then(|rest| rest.split(".then_some").next())
        .expect("the depends_on_llama field in run()");
    for c in ["Component::Cli", "Component::Core"] {
        assert!(field.contains(c), "{c} does not require llama.cpp: {field}");
    }
    assert!(
        !field.contains("Component::Bff"),
        "the bff requires llama.cpp: {field}"
    );
    for call in [
        "components::llama_cpp_version(",
        "components::llama_cpp_min(",
    ] {
        assert!(code.contains(call), "run() does not call {call}");
    }
    assert!(
        !code.contains("+llama.cpp.{"),
        "a package version still carries the llama.cpp tag"
    );
}

/// The engine's version fixtures are the versions `components` derives
/// for llama.cpp v1.0.0 at the checked-in build revision: the minimum
/// carries `+pai<N>` like the version, so a Depends or Requires line
/// never names a bare release an engine of any build revision would
/// satisfy.
#[test]
fn the_engine_version_fixtures_are_the_derived_ones() {
    assert_eq!(ENGINE, components::llama_cpp_version("v1.0.0", None));
    assert_eq!(ENGINE_MIN, components::llama_cpp_min("v1.0.0"));
}

/// The engine's stamped version takes the ref when the clone's HEAD is a
/// build-number tag: `1:<release>+pai<N>+b<NNNN>`, the ref after the pai
/// counter. Without a ref the stamped version stays the plain
/// `1:<release>+pai<N>` the fixtures pin.
#[test]
fn the_engine_version_takes_the_ref_of_a_build_tag_clone() {
    assert_eq!(
        components::llama_cpp_version("v1.0.0", Some("b13550")),
        "1:1.0.0+pai7+b13550"
    );
}

/// The package run() derives the engine's base and its ref from the clone
/// in one step (`version::llama_build_and_ref`), so a `bNNNN` HEAD reaches
/// the ref path instead of being refused as "not a release", and stamps
/// the engine version with the ref it derived. Read from the code, as the
/// phase itself needs a build.
#[test]
fn the_package_phase_derives_the_engine_version_and_ref_from_the_clone() {
    let src = include_str!("package.rs");
    let code = src.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    assert!(
        code.contains("llama_build_and_ref("),
        "run() does not derive the build and its ref from the clone"
    );
    assert!(
        !code.contains("version::llama_build(&"),
        "run() still asks llama_build alone, which refuses a bNNNN HEAD"
    );
    assert!(
        code.contains("llama_cpp_version(&llama_build, build_ref.as_deref())"),
        "run() does not stamp the engine version with the ref it derived"
    );
}

// ── The framework's core and the engine ─────────────────────────────

/// The core requires llama.cpp at least at the release it was built
/// against (`llama.cpp@.service` runs `pai-manager run-instance`, which
/// runs llama-server) and systemd for its scriptlets. It holds nothing
/// 2.4 shipped (2.4's `-llama` held llama.cpp alone, read with `dpkg -c`
/// on the 2.4.0 package), so it names no package of 2.4 or earlier. The one
/// other package it names is the 2.99 split package it takes over
/// (`private-ai-framework-config`, GR3), as exactly one Obsoletes (rpm) and one
/// Conflicts and Replaces (deb); `the_core_takes_the_configurator_package_out`
/// pins that the takeover is there and that only the core carries it.
#[test]
fn the_core_requires_llama_cpp_at_least_and_names_no_older_package() {
    let f = fields_v(Component::Core, FW, &[], Some(ENGINE_MIN));
    let rpm = rpm_relations(&f);
    let mut lines: Vec<String> = rpm
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    lines.sort();
    let mut want = vec![
        "Obsoletes: private-ai-framework-config".to_string(),
        format!("Requires: llama.cpp >= {ENGINE_EVR}"),
        "Requires(pre): systemd".to_string(),
        "Requires(post): systemd".to_string(),
        "Requires(preun): systemd".to_string(),
        "Requires(postun): systemd".to_string(),
        "Requires(posttrans): systemd".to_string(),
    ];
    want.sort();
    assert_eq!(lines, want, "{rpm}");
    assert_eq!(
        deb_relations(&f),
        (
            String::new(),
            String::new(),
            "private-ai-framework-config".to_string()
        )
    );
    let depends = depends_line(&f, "libc6");
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", &depends);
    let lines: Vec<&str> = text.lines().collect();
    for want in [
        "Package: private-ai-framework-core".to_string(),
        format!("Version: {FW}"),
        format!("Depends: {depends}"),
    ] {
        assert!(lines.contains(&want.as_str()), "{want} missing:\n{text}");
    }
    for tag in ["Conflicts:", "Replaces:"] {
        let got: Vec<&&str> = lines.iter().filter(|l| l.starts_with(tag)).collect();
        assert_eq!(
            got,
            [&format!("{tag} private-ai-framework-config").as_str()],
            "{tag} in:\n{text}"
        );
    }
    for tag in ["Provides:", "Breaks:"] {
        assert!(
            !lines.iter().any(|l| l.starts_with(tag)),
            "{tag} in:\n{text}"
        );
    }
    assert!(!text.contains(OLD), "{text}");
    assert!(!rpm.contains(OLD), "{rpm}");
    assert!(!text.contains("private-ai-framework-llama"), "{text}");
}

/// The engine's `.deb` carries its version whole, epoch and build
/// revision (Debian Policy 5.6.12: `[epoch:]upstream_version`), and
/// requires nothing of the framework: it installs and runs alone. RS2
/// added the one framework name it carries, the core in its versioned
/// Breaks.
#[test]
fn the_engine_deb_carries_its_epoch_and_requires_nothing_of_the_framework() {
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let depends = depends_line(&f, "libc6 (>= 2.34)");
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", &depends);
    let lines: Vec<&str> = text.lines().collect();
    for want in [
        "Package: llama.cpp".to_string(),
        format!("Version: {ENGINE}"),
        format!("Provides: {OLD}-llama (= {ENGINE})"),
    ] {
        assert!(lines.contains(&want.as_str()), "{want} missing:\n{text}");
    }
    let listed = |tag: &str| {
        sorted(
            lines
                .iter()
                .find_map(|l| l.strip_prefix(tag))
                .unwrap_or_default(),
        )
    };
    assert_eq!(listed("Conflicts: "), engine_conflicts(), "{text}");
    let mut replaced = engine_conflicts();
    replaced.retain(|p| p != "llama.cpp-tools");
    assert_eq!(listed("Replaces: "), replaced, "{text}");
    // RS2: the one framework name the engine's control carries is the
    // core in its versioned Breaks (and the rpm Conflicts), which keeps
    // a new unit off an old manager; it requires nothing of it.
    let core = Component::Core.package();
    for l in text.lines().filter(|l| l.contains("private-ai-framework")) {
        assert!(
            l.starts_with("Breaks:") && l.contains(&core),
            "the engine's deb requires the framework:\n{l}\n{text}"
        );
    }
    let rpm = rpm_relations(&f);
    for l in rpm.lines().filter(|l| l.contains("private-ai-framework")) {
        assert!(
            l.starts_with("Conflicts:") && l.contains(&core),
            "the engine's rpm requires the framework:\n{l}\n{rpm}"
        );
    }
}

/// The engine's `.rpm` spells its version as rpm wants it: `Epoch: 1`,
/// the release as `Version`, and our build revision as `Release`
/// (rpm-spec(5): Release is "the downstream packaging revision of a
/// software version", which `+pai<N>` is; rpm-version(7): a release may
/// hold letters, and `-` is the separator, so `pai1` and not `+pai1`).
/// A framework package keeps no epoch and Release 1, and its
/// `Requires: llama.cpp >=` names that same epoch-version-release of the
/// engine's spec; the `.deb` Depends of the same fields keeps Debian's
/// version, with `+pai<N>`.
#[test]
fn the_rpm_spec_carries_the_engine_epoch_and_build_revision() {
    let dir = scratch("rpm-spec-evr");
    let llama = dir.join("llama");
    put(&llama, "usr/bin/llama-server", ELF, 0o755);
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let spec = rpm_spec(&f, "MIT", "libggml", &llama);
    let core = dir.join("core");
    put(&core, "usr/libexec/private-ai/pai-manager", ELF, 0o755);
    let g = fields_v(Component::Core, FW, &[], Some(ENGINE_MIN));
    let core_spec = rpm_spec(&g, "MIT", "libggml", &core);
    std::fs::remove_dir_all(&dir).unwrap();
    let header = |spec: &str| -> Vec<String> {
        spec.lines()
            .take_while(|l| !l.is_empty())
            .filter(|l| {
                ["Name:", "Epoch:", "Version:", "Release:"]
                    .iter()
                    .any(|t| l.starts_with(t))
            })
            .map(str::to_string)
            .collect()
    };
    assert_eq!(
        header(&spec),
        [
            "Name:           llama.cpp",
            "Epoch:          1",
            "Version:        1.0.0",
            "Release:        pai7",
        ],
        "{spec}"
    );
    assert_eq!(
        header(&core_spec),
        [
            "Name:           private-ai-framework-core",
            format!("Version:        {FW}").as_str(),
            "Release:        1",
        ],
        "{core_spec}"
    );
    // The EVR of the engine's own spec is what a framework Requires
    // names: rpm reads the value of `Requires: llama.cpp >=` as an
    // epoch-version-release, and the engine package is the EVR of this
    // header, spelled the same in its `Provides`.
    let evr = spec_evr(&spec);
    assert_eq!(evr, ENGINE_EVR, "the engine spec spells its EVR: {spec}");
    assert_eq!(
        provides_evr(&spec, &format!("{OLD}-llama")),
        evr,
        "the engine's Provides names the EVR of its own header:\n{spec}"
    );
    assert_eq!(
        requires_at_least(&core_spec, "llama.cpp"),
        evr,
        "the framework's Requires names the engine spec's EVR:\n{core_spec}"
    );
    let core_lines: Vec<&str> = core_spec.lines().collect();
    assert!(
        core_lines.contains(&format!("Requires:       llama.cpp >= {ENGINE_EVR}").as_str()),
        "{core_spec}"
    );
    for l in core_spec.lines().filter(|l| l.starts_with("Requires:")) {
        assert!(
            !l.contains('+'),
            "no Debian revision in an rpm Requires: {l}"
        );
    }
}

/// The core's description names pai-manager and the services; the
/// engine's names llama.cpp and no program of ours.
#[test]
fn the_descriptions_tell_the_core_from_the_engine() {
    let (summary, description) = texts(Component::Core, "v1.0.0");
    assert!(summary.starts_with("pai-manager:"), "{summary}");
    assert!(description.contains("pai-manager"), "{description}");
    assert!(!description.contains('\u{2014}'), "{description}");
    let (summary, description) = texts(Component::Llama, "v1.0.0");
    assert!(summary.contains("llama.cpp"), "{summary}");
    assert!(!summary.contains("pai"), "{summary}");
    assert!(!description.contains("pai"), "{description}");
}

// ── The engine's own identity ───────────────────────────────────────

/// The engine points at llama.cpp's upstream (the
/// `ggml-org` organisation, as llama.cpp's README links it; the clone's
/// `ggerganov` remote redirects there), not at the framework's
/// repository; the framework's packages keep the framework's.
#[test]
fn the_engine_carries_llama_cpps_homepage() {
    let ours = "https://github.com/example/private-ai-framework";
    assert_eq!(
        homepage(Component::Llama, ours),
        "https://github.com/ggml-org/llama.cpp"
    );
    for c in [Component::Cli, Component::Bff, Component::Core] {
        assert_eq!(homepage(c, ours), ours, "{c:?}");
    }
    // As the control file and the spec write it.
    let runtimes = [(Component::Rocm, "10.1.0".to_string())];
    let f = Fields {
        homepage: homepage(Component::Llama, ours),
        ..fields_v(Component::Llama, ENGINE, &runtimes, None)
    };
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", "libc6");
    assert!(
        text.lines()
            .any(|l| l == "Homepage: https://github.com/ggml-org/llama.cpp"),
        "{text}"
    );
    let dir = scratch("rpm-spec-url");
    put(&dir, "usr/bin/llama-server", ELF, 0o755);
    let spec = rpm_spec(&f, "MIT", "libggml", &dir);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        spec.lines()
            .any(|l| l == "URL:            https://github.com/ggml-org/llama.cpp"),
        "{spec}"
    );
}

/// The `README.txt` a llama.cpp product package stages (its engine, its
/// runtimes): the text the engine's copyright embeds verbatim, and the
/// text every runtime's copyright ends with.
fn staged_llama_readme(name: &str) -> String {
    let dir = scratch(name);
    let llama = dir.join("llama");
    std::fs::create_dir_all(&llama).unwrap();
    std::fs::write(llama.join("LICENSE"), "MIT").unwrap();
    let licenses = dir.join("licenses");
    licenses::stage_in(
        &licenses,
        &[],
        &licenses::Sources {
            llama_cpp: llama,
            ..Default::default()
        },
        Product::Llama,
        false,
    )
    .unwrap();
    let text = std::fs::read_to_string(licenses.join("README.txt")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    text
}

/// `text` names the framework's licence, in any casing, as a word
/// ("AGPL") or in full ("Affero").
fn names_agpl(text: &str) -> bool {
    text.to_ascii_uppercase().contains("AGPL") || text.to_ascii_lowercase().contains("affero")
}

/// The engine's copyright is its own MIT words, llama.cpp's LICENSE and
/// the staged `README.txt` (the branch below embeds that file verbatim):
/// none of it names the framework's AGPL, which is not the engine's
/// licence.
#[test]
fn the_engine_copyright_names_no_affero() {
    let readme = staged_llama_readme("lic-engine-copyright");
    assert!(
        !names_agpl(&readme),
        "the engine copyright embeds an AGPL readme"
    );
    let code = include_str!("package.rs")
        .split("\n#[cfg(test)]\nmod tests")
        .next()
        .unwrap();
    let engine = code
        .split("if *c == Component::Llama {")
        .nth(1)
        .expect("the engine's copyright branch")
        .split("} else if")
        .next()
        .unwrap();
    assert!(
        engine.contains("README.txt"),
        "the engine copyright does not embed README.txt:\n{engine}"
    );
    assert!(
        engine.contains("MIT") && !names_agpl(engine),
        "the engine copyright words: no MIT, or name the AGPL:\n{engine}"
    );
}

/// The package phase writes each package's Homepage with [`homepage`].
/// Read from the code before the tests.
#[test]
fn the_package_phase_uses_the_homepage() {
    let src = include_str!("package.rs");
    let code = src.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    let run = code
        .split("pub fn run(")
        .nth(1)
        .and_then(|r| r.split("\nfn ").next())
        .expect("run()");
    assert!(run.contains("homepage("), "run() does not call homepage(");
}

/// The engine's version is built from a llama.cpp release
/// (`1:<release>+pai<N>`, the ref after it for a `bNNNN` HEAD), so
/// `run()` refuses a base that is not on a release tag (an `-rc`; an
/// untagged HEAD is refused by the read itself,
/// `version::llama_build_and_ref`) before it stages or builds any
/// package: the check, a `bail!` on `util::is_release_tag(&llama_build)`,
/// comes right after the release is read and before the staging,
/// `build_deb` and `build_rpm`. Read from the code before the tests.
#[test]
fn a_build_that_is_not_a_release_is_refused_before_any_package() {
    for tag in ["b0-1a2b3c4", "b10566", "v1.0.0-rc1", "v1.0", ""] {
        assert!(!util::is_release_tag(tag), "{tag:?}");
    }
    assert!(util::is_release_tag("v1.0.0"));
    let src = include_str!("package.rs");
    let code = src.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    let run = code
        .split("pub fn run(")
        .nth(1)
        .and_then(|r| r.split("\nfn ").next())
        .expect("run()");
    let check = run
        .find("if !util::is_release_tag(&llama_build) {\n        bail!(")
        .expect("run() does not bail on a llama.cpp build that is not a release");
    assert!(
        run.find("version::llama_build_and_ref(") < Some(check),
        "the release is checked before it is read"
    );
    for later in ["util::remove_all(&stage)", "build_deb(", "build_rpm("] {
        let at = run
            .find(later)
            .unwrap_or_else(|| panic!("{later} not in run()"));
        assert!(check < at, "{later} comes before the release check");
    }
}

/// The runtime libraries to bundle come from `ldd`, which honours the
/// caller's LD_LIBRARY_PATH: a shell exporting another ROCm dist resolves
/// hipBLAS outside the configured dist, and the check that follows refuses
/// `libggml-hip.so`. So the ldd of the closure loop is built with
/// `util::cmd_without_ld_library_path`, whose environment removes
/// LD_LIBRARY_PATH and leaves the build's RUNPATH to decide (the removal
/// itself is pinned in common/util.rs's tests). Read from the code before
/// the tests.
#[test]
fn the_runtime_closure_runs_ldd_with_no_ld_library_path() {
    let src = include_str!("package.rs");
    let code = src.split("\n#[cfg(test)]\nmod tests").next().unwrap();
    let run = code
        .split("pub fn run(")
        .nth(1)
        .and_then(|r| r.split("\nfn ").next())
        .expect("run()");
    let clean = run
        .find("cmd_without_ld_library_path(\"ldd\")")
        .expect("run() builds the ldd command without the loader-clean helper");
    assert!(
        !run.contains("cmd(\"ldd\")"),
        "run() still builds the ldd command with the plain cmd(), which inherits LD_LIBRARY_PATH"
    );
    assert!(
        run.find("for line in ldd.lines()")
            .is_some_and(|at| clean < at),
        "the loader-clean ldd is not the command the closure loop reads"
    );
}

// ── RP: the runtime libraries bundled out of the ROCm dist ─────────────

/// A ROCm dist under the temp dir: `real` the library's own file, and
/// each of `links` a symlink under the dist, pointing at `target`.
fn rocm_dist(name: &str, real: &str, links: &[(&str, &str)]) -> PathBuf {
    let dist = scratch(name);
    let p = dist.join(real);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, b"the library").unwrap();
    for (link, target) in links {
        let l = dist.join(link);
        std::fs::create_dir_all(l.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target, &l).unwrap();
    }
    dist
}

/// The name `ldd` answers is the file a dist's symlink points at, and the
/// loader asks for the symlink's name in the directory the RUNPATH names:
/// a library reached through a symlink is staged where the symlink sits,
/// as the file's bytes under the name it is asked for, or the package
/// loads on no machine. The dist here is the one that broke:
/// `lib/llvm/lib/libomp.so` naming
/// `x86_64-unknown-linux-gnu/libomp.so`.
#[test]
fn rp_a_library_behind_a_dist_symlink_is_staged_where_the_symlink_sits() {
    const LINK: &str = "lib/llvm/lib/libomp.so";
    const REAL: &str = "lib/llvm/lib/x86_64-unknown-linux-gnu/libomp.so";
    let dist = rocm_dist(
        "rp-symlink",
        REAL,
        &[(LINK, "x86_64-unknown-linux-gnu/libomp.so")],
    );
    assert!(std::fs::symlink_metadata(dist.join(LINK))
        .unwrap()
        .is_symlink());
    assert_eq!(std::fs::read(dist.join(LINK)).unwrap(), b"the library");

    let staged = rocm_stage_path(&dist, &dist.join(REAL), "libomp.so");
    assert_eq!(
        staged.to_string_lossy(),
        format!("{LIB_DIR}/lib/llvm/lib/libomp.so"),
        "staged where the loader looks (the RUNPATH names lib/llvm/lib), not where the file sits"
    );
    assert_eq!(
        staged.file_name().and_then(|n| n.to_str()),
        Some("libomp.so"),
        "staged under the name it is asked for"
    );
    assert_eq!(
        components::of(&staged.to_string_lossy()),
        Component::Llama,
        "libomp is the engine's: the bundle loop refuses a staged path of another package"
    );
    std::fs::remove_dir_all(&dist).unwrap();
}

/// A library the dist keeps as a plain file keeps the dist's directory
/// under the runtime dir: the mirrored tree is what lets the libraries
/// find their kernel files. Nothing is looked up beside it.
#[test]
fn rp_a_library_with_no_symlink_keeps_the_dist_directory() {
    for rel in ["lib/rocblas/library/librocblas.so", "lib/libhipblas.so.1"] {
        let dist = rocm_dist("rp-plain", rel, &[]);
        assert_eq!(
            rocm_stage_path(&dist, &dist.join(rel), &name_of(&dist.join(rel))).to_string_lossy(),
            format!("{LIB_DIR}/{rel}"),
            "{rel}"
        );
        std::fs::remove_dir_all(&dist).unwrap();
    }
}

/// The symlink counts only when it reaches that very file: a shallow link
/// of the asked name that points elsewhere (here it dangles) is not the
/// loader's path to the file, and the file keeps its own place.
#[test]
fn rp_a_symlink_that_does_not_reach_the_file_is_not_the_loader_path() {
    const REAL: &str = "lib/llvm/lib/x86_64-unknown-linux-gnu/libomp.so";
    let dist = rocm_dist(
        "rp-other",
        REAL,
        &[(
            "lib/llvm/lib/libomp.so",
            "x86_64-unknown-linux-gnu/other.so",
        )],
    );
    assert!(!dist.join("lib/llvm/lib/libomp.so").exists());
    assert_eq!(
        rocm_stage_path(&dist, &dist.join(REAL), "libomp.so").to_string_lossy(),
        format!("{LIB_DIR}/lib/llvm/lib/x86_64-unknown-linux-gnu/libomp.so"),
        "the link reaches nothing, so the file's own place stands"
    );
    std::fs::remove_dir_all(&dist).unwrap();
}

/// BD1: a package run takes the binaries from the recorded build dir, not
/// from the repo's `build/<os>`: the root the config names is the one its
/// inputs are looked up under.
#[test]
fn bd1_the_package_takes_the_binaries_from_the_recorded_root() {
    let root = build_root_with("bd1-configured", &CARGO_OUTPUTS, true);
    let resolved = util::resolve_build_root(&util::repo_root(), &root.display().to_string());
    assert_eq!(resolved, root, "the recorded dir is not the build root");
    assert_eq!(
        missing_input(&resolved, Some(Product::Framework)),
        None,
        "the framework's executables are all under the recorded root"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

// ── DS2: the web UI's app-menu launcher ─────────────────────────────

/// The launcher is the Start Menu shortcut of Windows for the app menu: the
/// product's display name, `pai web` (which reads [Bff] Listen at each click),
/// no terminal, and the icon named for the web UI. It names no configurator.
#[test]
fn ds2_the_desktop_entry_opens_the_web_ui() {
    let text = desktop_entry();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.first().copied(), Some("[Desktop Entry]"), "{text}");
    for line in [
        "Type=Application",
        "Name=Private AI Framework",
        "Exec=pai web",
        "Icon=org.privateai.Web",
        "Terminal=false",
    ] {
        assert!(lines.contains(&line), "{line} missing:\n{text}");
    }
    assert!(text.is_ascii(), "a literal system file, ASCII: {text}");
    for gone in [
        "pai-config",
        "org.privateai.Config",
        "StartupWMClass",
        "llama-cpp",
    ] {
        assert!(!text.contains(gone), "{gone} in:\n{text}");
    }
}

/// A two-frame .ico: a 48-pixel PNG first, a 256-pixel one second, so the
/// largest is not the first. Frames are PNG headers only: the cut copies bytes.
fn two_frame_ico() -> Vec<u8> {
    let png = |px: u32| {
        let mut p = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        p.extend(px.to_be_bytes());
        p.extend(px.to_be_bytes());
        p.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        p
    };
    let (small, large) = (png(48), png(256));
    let mut ico = vec![0, 0, 1, 0, 2, 0];
    let first = 6 + 2 * 16;
    ico.extend([48, 48, 0, 0, 1, 0, 32, 0]);
    ico.extend((small.len() as u32).to_le_bytes());
    ico.extend((first as u32).to_le_bytes());
    ico.extend([0, 0, 0, 0, 1, 0, 32, 0]);
    ico.extend((large.len() as u32).to_le_bytes());
    ico.extend(((first + small.len()) as u32).to_le_bytes());
    ico.extend(&small);
    ico.extend(&large);
    ico
}

/// The icon is the largest PNG frame of resources/llama.ico, staged under the
/// hicolor theme at its pixel size and named as the desktop entry's `Icon=`.
#[test]
fn ds2_the_icon_is_the_largest_png_frame_under_the_web_ui_name() {
    let dir = std::env::temp_dir().join(format!("xtask-icon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ico = two_frame_ico();
    let ico_path = dir.join("llama.ico");
    std::fs::write(&ico_path, &ico).unwrap();
    let stage = dir.join("stage");

    let staged = stage_icon(&ico_path, &stage).unwrap();
    let want = stage.join("usr/share/icons/hicolor/256x256/apps/org.privateai.Web.png");
    assert_eq!(staged.as_deref(), Some(want.as_path()));
    let bytes = std::fs::read(&want).expect("the staged PNG");
    assert_eq!(
        &bytes[16..20],
        256u32.to_be_bytes(),
        "the largest frame, not the first"
    );
    assert!(bytes.starts_with(b"\x89PNG"));
    // No PNG frame at all: nothing staged, not an error.
    std::fs::write(&ico_path, [0, 0, 1, 0, 0, 0]).unwrap();
    assert_eq!(stage_icon(&ico_path, &stage).unwrap(), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

// ── GW4b: pai-gateway in the Linux packages ──────────────────────────

/// GW4b: pai-gateway is a service, not a user command: beside pai-manager and
/// pai-bff in /usr/libexec/private-ai, in the gateway's package.
#[test]
fn gw4b_pai_gateway_goes_to_libexec_in_the_gateway_package() {
    assert_eq!(place("pai-gateway"), "usr/libexec/private-ai/pai-gateway");
    assert_eq!(components::of(&place("pai-gateway")), Component::Gateway);
}

/// GW4b: the framework package phase names a missing pai-gateway in cargo's
/// release dir, as it does the other framework executables.
#[test]
fn gw4b_the_framework_package_names_a_missing_pai_gateway() {
    let left: Vec<&str> = CARGO_OUTPUTS
        .into_iter()
        .filter(|f| !f.ends_with("pai-gateway"))
        .collect();
    let root = build_root_with("gw4b-missing-gateway", &left, true);
    assert_eq!(
        missing_input(&root, Some(Product::Framework)),
        Some(root.join("cargo-target/release/pai-gateway"))
    );
    std::fs::remove_dir_all(&root).unwrap();
}

/// GW4b: the gateway's package requires no other framework package, in
/// either format: no Depends on a private-ai-framework package in the .deb,
/// no Requires of one in the .rpm.
#[test]
fn gw4b_the_gateway_package_requires_no_other_framework_package() {
    let f = fields_v(Component::Gateway, FW, &[], None);
    let depends = depends_line(&f, "libc6 (>= 2.34)");
    assert!(!depends.contains("private-ai-framework"), "{depends}");
    let rpm = rpm_relations(&f);
    for line in rpm.lines().filter(|l| l.starts_with("Requires")) {
        assert!(!line.contains("private-ai-framework"), "{line}\n{rpm}");
    }
}

/// GW4b: the gateway's .deb control names its own package.
#[test]
fn gw4b_the_gateway_deb_names_its_own_package() {
    let f = fields_v(Component::Gateway, FW, &[], None);
    let depends = depends_line(&f, "libc6 (>= 2.34)");
    let text = deb_control(&f, "amd64", "Someone <a@b.c>", "1234", &depends);
    assert!(
        text.lines()
            .any(|l| l == "Package: private-ai-framework-gateway"),
        "{text}"
    );
}

/// GW4b: gateway.ini is a `%config(noreplace)` file of the .rpm, as the PAM
/// service of the core is, so an upgrade keeps an edited one.
#[test]
fn gw4b_the_gateway_ini_is_a_noreplace_config_in_the_rpm() {
    let dir = std::env::temp_dir().join(format!("xtask-gw4b-rpm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("etc/private-ai")).unwrap();
    std::fs::write(dir.join("etc/private-ai/gateway.ini"), "[Gateway]\n").unwrap();
    let f = fields_v(Component::Gateway, FW, &[], None);
    let spec = rpm_spec(&f, "AGPL-3.0-or-later", "", &dir);
    assert!(
        spec.contains("%config(noreplace) /etc/private-ai/gateway.ini"),
        "{spec}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// GW4b: the gateway is new in this release, so its package names no
/// predecessor (no Obsoletes, Conflicts or Replaces of an older name).
#[test]
fn gw4b_the_gateway_names_no_predecessor_package() {
    assert_eq!(old_package(Component::Gateway), None);
}

// ── AP: the profiler's attach library, dlopened by the register ───────

/// A ROCm dist laid out as TheRock keeps the profiler: the register, and
/// `librocprofiler-sdk-attach.so` as the symlink chain the dist ships
/// (unversioned -> .so.1 -> .so.1.4.2), plus libdw from rocm_sysdeps, the
/// attach library's ldd closure.
fn attach_dist(name: &str) -> PathBuf {
    let dist = scratch(name);
    put(&dist, "lib/librocprofiler-register.so.0", ELF, 0o755);
    put(&dist, "lib/librocprofiler-sdk-attach.so.1.4.2", ELF, 0o755);
    std::os::unix::fs::symlink(
        "librocprofiler-sdk-attach.so.1.4.2",
        dist.join("lib/librocprofiler-sdk-attach.so.1"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        "librocprofiler-sdk-attach.so.1",
        dist.join("lib/librocprofiler-sdk-attach.so"),
    )
    .unwrap();
    put(
        &dist,
        "lib/rocm_sysdeps/lib/librocm_sysdeps_dw.so.1",
        ELF,
        0o755,
    );
    dist
}

/// The register's entry in the closure, as the ldd loop records it.
fn register_entry(dist: &Path) -> (String, String) {
    (
        "librocprofiler-register.so.0".to_string(),
        dist.join("lib/librocprofiler-register.so.0")
            .display()
            .to_string(),
    )
}

/// ap1: with the register staged, the attach library joins the bundle under
/// the unversioned name the register dlopens, in the directory the register's
/// RUNPATH reaches (beside the register), and its ldd closure (libdw) joins too.
#[test]
fn ap1_the_attach_library_is_bundled_beside_the_register_with_its_closure() {
    let dist = attach_dist("ap1-attach");
    let closure: BTreeSet<(String, String)> = [register_entry(&dist)].into();
    let dw = (
        "librocm_sysdeps_dw.so.1".to_string(),
        dist.join("lib/rocm_sysdeps/lib/librocm_sysdeps_dw.so.1")
            .display()
            .to_string(),
    );
    let got = with_dlopened(closure.clone(), |_| vec![dw.clone()]);

    assert!(
        closure.iter().all(|e| got.contains(e)),
        "the register's own entry is kept: {got:?}"
    );
    let attach = got
        .iter()
        .find(|(soname, _)| soname == "librocprofiler-sdk-attach.so")
        .map(|(_, path)| PathBuf::from(path))
        .expect("the attach library is bundled under the name the register dlopens");
    assert!(
        got.contains(&dw),
        "the attach library's ldd closure (libdw) joins the bundle: {got:?}"
    );
    let staged_attach = rocm_stage_path(&dist, &attach, "librocprofiler-sdk-attach.so");
    let staged_register = rocm_stage_path(
        &dist,
        &dist.join("lib/librocprofiler-register.so.0"),
        "librocprofiler-register.so.0",
    );
    assert_eq!(
        staged_attach.to_string_lossy(),
        format!("{RT_DIR}/librocprofiler-sdk-attach.so"),
        "staged under the name the register asks for, in the runtime dir the register's RUNPATH reaches"
    );
    assert_eq!(
        staged_attach.parent(),
        staged_register.parent(),
        "beside the register"
    );
    std::fs::remove_dir_all(&dist).unwrap();
}

/// ap3: a dist without the attach library packages as before: the closure
/// comes back unchanged and nothing is added, with no error.
#[test]
fn ap3_a_dist_without_the_attach_library_adds_nothing() {
    let dist = scratch("ap3-no-attach");
    put(&dist, "lib/librocprofiler-register.so.0", ELF, 0o755);
    let closure: BTreeSet<(String, String)> = [register_entry(&dist)].into();
    let got = with_dlopened(closure.clone(), |_| Vec::new());
    assert_eq!(
        got, closure,
        "no attach library on disk, so nothing is added"
    );
    std::fs::remove_dir_all(&dist).unwrap();
}

/// ap4: the attach library is bundled only because the register is staged:
/// without the register in the closure, a dist that has the attach library
/// adds nothing.
#[test]
fn ap4_the_attach_library_is_not_bundled_without_the_register() {
    let dist = attach_dist("ap4-no-register");
    let dw = (
        "librocm_sysdeps_dw.so.1".to_string(),
        dist.join("lib/rocm_sysdeps/lib/librocm_sysdeps_dw.so.1")
            .display()
            .to_string(),
    );
    let closure: BTreeSet<(String, String)> = [dw].into();
    let got = with_dlopened(closure.clone(), |_| Vec::new());
    assert_eq!(got, closure, "no register staged, so no attach library");
    std::fs::remove_dir_all(&dist).unwrap();
}

// ── AP_SDK: the profiler SDK, dlopened by the register by name ────────

/// A ROCm dist with the profiler SDK as TheRock keeps it: the register, and
/// `librocprofiler-sdk.so` as the symlink chain the dist ships (unversioned
/// -> .so.1 -> .so.1.4.2), plus the SDK's ldd closure inside the dist:
/// amd_comgr at the lib root, libdw in rocm_sysdeps.
fn sdk_dist(name: &str) -> PathBuf {
    let dist = scratch(name);
    put(&dist, "lib/librocprofiler-register.so.0", ELF, 0o755);
    put(&dist, "lib/librocprofiler-sdk.so.1.4.2", ELF, 0o755);
    put(&dist, "lib/libamd_comgr.so.3", ELF, 0o755);
    put(
        &dist,
        "lib/rocm_sysdeps/lib/librocm_sysdeps_dw.so.1",
        ELF,
        0o755,
    );
    std::os::unix::fs::symlink(
        "librocprofiler-sdk.so.1.4.2",
        dist.join("lib/librocprofiler-sdk.so.1"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        "librocprofiler-sdk.so.1",
        dist.join("lib/librocprofiler-sdk.so"),
    )
    .unwrap();
    dist
}

/// ap_sdk1: with the register staged, the SDK joins the bundle under the
/// unversioned name the register dlopens first, in the directory the
/// register's RUNPATH ($ORIGIN) reaches, beside the register, and the SDK's
/// ldd closure joins too.
#[test]
fn ap_sdk1_the_sdk_is_bundled_beside_the_register_with_its_closure() {
    let dist = sdk_dist("ap_sdk1-sdk");
    let closure: BTreeSet<(String, String)> = [register_entry(&dist)].into();
    let comgr = (
        "libamd_comgr.so.3".to_string(),
        dist.join("lib/libamd_comgr.so.3").display().to_string(),
    );
    let dw = (
        "librocm_sysdeps_dw.so.1".to_string(),
        dist.join("lib/rocm_sysdeps/lib/librocm_sysdeps_dw.so.1")
            .display()
            .to_string(),
    );
    let got = with_dlopened(closure.clone(), |_| vec![comgr.clone(), dw.clone()]);

    assert!(
        closure.iter().all(|e| got.contains(e)),
        "the register's own entry is kept: {got:?}"
    );
    let sdk = got
        .iter()
        .find(|(soname, _)| soname == "librocprofiler-sdk.so")
        .map(|(_, path)| PathBuf::from(path))
        .expect("the SDK is bundled under the unversioned name the register dlopens");
    assert!(
        got.contains(&comgr) && got.contains(&dw),
        "the SDK's ldd closure (amd_comgr, libdw) joins the bundle: {got:?}"
    );
    let staged_sdk = rocm_stage_path(&dist, &sdk, "librocprofiler-sdk.so");
    let staged_register = rocm_stage_path(
        &dist,
        &dist.join("lib/librocprofiler-register.so.0"),
        "librocprofiler-register.so.0",
    );
    assert_eq!(
        staged_sdk.to_string_lossy(),
        format!("{RT_DIR}/librocprofiler-sdk.so"),
        "staged under the name the register asks for, in the runtime dir the register's RUNPATH reaches"
    );
    assert_eq!(
        staged_sdk.parent(),
        staged_register.parent(),
        "beside the register"
    );
    std::fs::remove_dir_all(&dist).unwrap();
}

/// ap_sdk3: a dist without the profiler SDK packages as before: the closure
/// comes back unchanged. The ldd stub answers a library, so a code that
/// looked for the SDK without finding it and then read its closure would
/// grow the bundle and fail here.
#[test]
fn ap_sdk3_a_dist_without_the_sdk_adds_nothing() {
    let dist = scratch("ap_sdk3-no-sdk");
    put(&dist, "lib/librocprofiler-register.so.0", ELF, 0o755);
    let closure: BTreeSet<(String, String)> = [register_entry(&dist)].into();
    let stray = (
        "libamd_comgr.so.3".to_string(),
        dist.join("lib/libamd_comgr.so.3").display().to_string(),
    );
    let got = with_dlopened(closure.clone(), |_| vec![stray.clone()]);
    assert_eq!(
        got, closure,
        "no SDK on disk, so nothing is added (not even its closure)"
    );
    std::fs::remove_dir_all(&dist).unwrap();
}

// ── GS3: the ROCm runtime package ──────────────────────────────────

#[test]
fn gs3_the_runtime_package_is_named_by_its_dist_and_relates_to_nothing() {
    // What the old llama.cpp-rocm declared: a node with Strata alone installs
    // the runtime without llama.cpp.
    let system = "libc6 (>= 2.34), libgcc-s1 (>= 3.4), libstdc++6 (>= 10.2)";
    let control = rocm_runtime::deb_control(
        Component::Rocm,
        "10.2.0",
        "amd64",
        "t <t@example.invalid>",
        "1",
        system,
    );
    for want in [
        "Package: private-ai-rocm-10.2.0",
        "Version: 1",
        "Architecture: amd64",
        "Depends: libc6 (>= 2.34), libgcc-s1 (>= 3.4), libstdc++6 (>= 10.2)",
    ] {
        assert!(
            control.lines().any(|l| l == want),
            "{want} missing:\n{control}"
        );
    }
    for tag in [
        "Recommends:",
        "Breaks:",
        "Conflicts:",
        "Replaces:",
        "Provides:",
    ] {
        assert!(!control.contains(tag), "{tag}\n{control}");
    }

    let root = scratch("gs3-spec");
    put(
        &root,
        "usr/lib/private-ai/rocm/10.2.0/lib/libamdhip64.so.7",
        b"x",
        0o755,
    );
    put(
        &root,
        "usr/share/doc/private-ai-rocm-10.2.0/copyright",
        b"x",
        0o644,
    );
    let spec = rocm_runtime::rpm_spec(Component::Rocm, "10.2.0", "MIT", &root);
    let tagged = |tag: &str, value: &str| {
        spec.lines()
            .any(|l| l.starts_with(tag) && l[tag.len()..].trim() == value)
    };
    assert!(tagged("Name:", "private-ai-rocm-10.2.0"), "{spec}");
    assert!(tagged("Version:", "1") && tagged("Release:", "1"), "{spec}");
    assert!(tagged("License:", "MIT"), "{spec}");
    for tag in [
        "\nRequires",
        "\nRecommends",
        "\nConflicts",
        "\nObsoletes",
        "\n%pre",
        "\n%post",
    ] {
        assert!(!spec.contains(tag), "{tag}\n{spec}");
    }
    // Its libraries are private: rpm must not offer them to the system.
    assert!(spec.contains("__provides_exclude_from"), "{spec}");
    assert!(spec.contains("__requires_exclude"), "{spec}");
    // Only its own folder: two dists sit side by side.
    check_files(&spec, &root);
    assert!(
        files_section(&spec)
            .iter()
            .any(|l| l == "/usr/lib/private-ai/rocm/10.2.0"),
        "{spec}"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn gs3_a_versioned_library_no_link_points_at_is_not_staged() {
    let bin = scratch("gs3-stale");
    for name in [
        "libllama.so.1.1.0",
        "libllama.so.1.2.0",
        "libggml-hip.so",
        "llama-server",
    ] {
        put(&bin, name, b"x", 0o755);
    }
    std::os::unix::fs::symlink("libllama.so.1.2.0", bin.join("libllama.so.1")).unwrap();
    std::os::unix::fs::symlink("libllama.so.1", bin.join("libllama.so")).unwrap();
    let kept: Vec<String> = without_stale(entries(&bin))
        .iter()
        .map(|p| name_of(p))
        .collect();
    assert_eq!(
        kept,
        [
            "libggml-hip.so",
            "libllama.so",
            "libllama.so.1",
            "libllama.so.1.2.0",
            "llama-server",
        ]
    );
    std::fs::remove_dir_all(&bin).unwrap();
}

#[test]
fn gs3_the_runtime_depends_are_scanned_from_its_files() {
    let base = scratch("gs3-scan");
    let (root, work) = (base.join("root"), base.join("work"));
    let lib = root.join("usr/lib/private-ai/rocm/10.2.0/lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::copy("/bin/true", lib.join("libamdhip64.so.7")).expect("an ELF file");
    let depends = shlibdeps_depends(&root, &work, "private-ai-rocm-10.2.0", &BTreeSet::new());
    assert!(
        depends.contains("libc6 (>= "),
        "no system library: {depends:?}"
    );
    std::fs::remove_dir_all(&base).unwrap();
}

/// The phase needs a build, so its use of the pieces above is read from the code.
#[test]
fn gs3_the_package_phase_builds_the_runtime_and_drops_the_stale_libraries() {
    let code = include_str!("package.rs")
        .split("\n#[cfg(test)]\n#[path")
        .next()
        .unwrap();
    for call in [
        "rocm_runtime::stage_runtimes(",
        "rocm_runtime::copyright(",
        "rocm_runtime::deb_control(",
        "rocm_runtime::rpm_spec(",
    ] {
        assert!(code.contains(call), "the package phase never calls {call}");
    }
    for gone in [
        "rocm_runtime::link(",
        "linked_version(",
        "runtime_copyright(",
    ] {
        assert!(!code.contains(gone), "the package phase still calls {gone}");
    }
    assert!(
        code.matches("without_stale(").count() >= 2,
        "the package phase never calls without_stale"
    );
    // Its definition, the engine's packages and the runtime's.
    assert!(
        code.matches("shlibdeps_depends(").count() >= 3,
        "the runtime's Depends are not scanned"
    );
}

// ── RT2: no llama.cpp-<sdk> packages, the engine takes private-ai-<sdk> ──

fn built(sdks: &[Component]) -> Vec<(Component, String)> {
    [
        (Component::Rocm, "10.2.0"),
        (Component::Cuda, "13.5.0+nccl.2.32.6"),
        (Component::Vulkan, "1.4.363.1"),
    ]
    .into_iter()
    .filter(|(c, _)| sdks.contains(c))
    .map(|(c, v)| (c, v.to_string()))
    .collect()
}

/// The trees `components::split` leaves for the engine and `sdks`, and a fake
/// ROCm dist with the two hiprtc libraries.
fn split_trees(base: &Path, sdks: &[Component]) -> (PathBuf, PathBuf) {
    let (roots, hip) = (base.join("roots"), base.join("dist"));
    put(&roots, "llama/usr/bin/llama-server", ELF, 0o755);
    put(
        &roots,
        "llama/usr/lib/private-ai/lib/llvm/lib/libomp.so",
        b"omp",
        0o755,
    );
    for (c, rel) in [
        (Component::Rocm, "lib/libamdhip64.so.7"),
        (Component::Rocm, ".kpack/blas_lib_gfx1200.kpack"),
        (Component::Cuda, "lib/libcublas.so.13"),
        (Component::Cuda, "lib/libnccl.so.2"),
        (Component::Vulkan, "lib/libvulkan.so.1"),
    ] {
        if sdks.contains(&c) {
            let rel = format!("{}/usr/lib/private-ai/{rel}", c.suffix());
            put(
                &roots,
                &rel,
                rel.rsplit('/').next().unwrap().as_bytes(),
                0o755,
            );
        }
    }
    for name in ["libhiprtc.so.7", "libhiprtc-builtins.so.7"] {
        put(&hip, &format!("lib/{name}"), name.as_bytes(), 0o755);
    }
    (roots, hip)
}

/// Every file and link under `root`, relative to it, sorted.
fn listed_under(root: &Path) -> Vec<String> {
    let mut all: Vec<String> = walk(root)
        .into_iter()
        .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir()))
        .map(|p| p.strip_prefix(root).unwrap().display().to_string())
        .collect();
    all.sort();
    all
}

const VERSIONS: &str = "usr/share/private-ai/llama.cpp/versions";

#[test]
fn rt2_each_runtime_takes_its_libraries_and_the_engine_gets_links_and_versions() {
    use Component::{Cuda, Llama, Rocm, Vulkan};
    let base = scratch("rt2-stage");
    let sdks = [Rocm, Cuda, Vulkan];
    let (roots, hip) = split_trees(&base, &sdks);
    rocm_runtime::stage_runtimes(&roots, &hip, &built(&sdks)).expect("the runtimes");
    for (c, dir, files) in [
        (
            Rocm,
            "usr/lib/private-ai/rocm/10.2.0",
            &[
                ".kpack/blas_lib_gfx1200.kpack",
                "lib/libamdhip64.so.7",
                "lib/libhiprtc-builtins.so.7",
                "lib/libhiprtc.so.7",
            ][..],
        ),
        (
            Cuda,
            "usr/lib/private-ai/cuda/13.5.0",
            &["lib/libcublas.so.13", "lib/libnccl.so.2"][..],
        ),
        (
            Vulkan,
            "usr/lib/private-ai/vulkan/1.4.363.1",
            &["lib/libvulkan.so.1"][..],
        ),
    ] {
        let want: Vec<String> = files.iter().map(|f| format!("{dir}/{f}")).collect();
        assert_eq!(listed_under(&components::root(&roots, c)), want, "{c:?}");
    }
    let llama = components::root(&roots, Llama);
    for (sdk, to, version) in [
        ("rocm", "../rocm/10.2.0", "10.2.0"),
        ("cuda", "../cuda/13.5.0", "13.5.0+nccl.2.32.6"),
        ("vulkan", "../vulkan/1.4.363.1", "1.4.363.1"),
    ] {
        assert_eq!(
            std::fs::read_link(llama.join(format!("usr/lib/private-ai/lib/{sdk}"))).ok(),
            Some(PathBuf::from(to)),
            "{sdk}"
        );
        assert_eq!(
            std::fs::read_to_string(llama.join(format!("{VERSIONS}/llama.cpp-{sdk}"))).ok(),
            Some(format!("{version}\n")),
            "{sdk}"
        );
    }
    assert!(llama
        .join("usr/lib/private-ai/lib/llvm/lib/libomp.so")
        .is_file());
    // The files left the engine's tree: its scan must still find them, or it
    // asks the system for them.
    let present = [Llama, Rocm, Cuda, Vulkan];
    let stems = library_stems(&roots, &present);
    for stem in ["libamdhip64", "libcublas", "libvulkan"] {
        assert!(stems.contains(stem), "{stems}");
    }
    let dirs = private_library_dirs(&roots, &present);
    let cuda = components::root(&roots, Cuda).join("usr/lib/private-ai/cuda/13.5.0/lib");
    assert!(dirs.contains(&format!("-l{}", cuda.display())), "{dirs:?}");
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn rt2_an_sdk_not_built_gets_no_link_and_no_version_file() {
    let base = scratch("rt2-one");
    let (roots, hip) = split_trees(&base, &[Component::Vulkan]);
    rocm_runtime::stage_runtimes(&roots, &hip, &built(&[Component::Vulkan])).expect("vulkan");
    let llama = components::root(&roots, Component::Llama);
    assert_eq!(
        listed_under(&llama),
        [
            "usr/bin/llama-server",
            "usr/lib/private-ai/lib/llvm/lib/libomp.so",
            "usr/lib/private-ai/lib/vulkan",
            &format!("{VERSIONS}/llama.cpp-vulkan"),
        ]
    );
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn rt2_the_engine_deb_depends_on_vulkan_and_recommends_rocm_and_cuda() {
    let runtimes = built(&Component::RUNTIMES);
    let f = fields_v(Component::Llama, ENGINE, &runtimes, None);
    let (recommends, _, _) = deb_relations(&f);
    assert_eq!(
        sorted(&recommends),
        [
            "private-ai-cuda-13.5.0 (>= 1+nccl.2.32.6)",
            "private-ai-rocm-10.2.0 (>= 1)",
        ]
    );
    assert_eq!(
        sorted(&depends_line(&f, "libc6")),
        ["libc6", "private-ai-vulkan-1.4.363.1 (>= 1)"]
    );
    let text = deb_control(&f, "amd64", "t <t@example.invalid>", "1", "libc6");
    for name in old_runtimes() {
        assert!(!text.contains(&format!("{name} (")), "no version:\n{text}");
    }
}

#[test]
fn rt2_the_engine_rpm_says_the_same_and_obsoletes_the_old_three() {
    let runtimes = built(&Component::RUNTIMES);
    let rpm = rpm_relations(&fields_v(Component::Llama, ENGINE, &runtimes, None));
    let lines: Vec<&str> = rpm.lines().collect();
    let mut want = vec![
        "Requires:       private-ai-vulkan-1.4.363.1 >= 1".to_string(),
        "Recommends:     private-ai-rocm-10.2.0 >= 1".to_string(),
        "Recommends:     private-ai-cuda-13.5.0 >= 1+nccl.2.32.6".to_string(),
    ];
    want.extend(
        old_runtimes()
            .iter()
            .map(|p| format!("Obsoletes:      {p}")),
    );
    for line in &want {
        assert!(lines.contains(&line.as_str()), "{line} missing:\n{rpm}");
    }
    for l in &lines {
        assert!(
            !(l.starts_with("Conflicts:") && l.contains("llama.cpp-"))
                && !(l.starts_with("Provides:") && !l.contains("-llama ")),
            "{l}:\n{rpm}"
        );
    }
}

#[test]
fn rt2_the_cuda_and_vulkan_packages_are_named_by_their_dist_and_relate_to_nothing() {
    for (c, sdk_version, package, dir, version) in [
        (
            Component::Cuda,
            "13.5.0+nccl.2.32.6",
            "private-ai-cuda-13.5.0",
            "cuda/13.5.0",
            "1+nccl.2.32.6",
        ),
        (
            Component::Vulkan,
            "1.4.363.1",
            "private-ai-vulkan-1.4.363.1",
            "vulkan/1.4.363.1",
            "1",
        ),
    ] {
        let control = rocm_runtime::deb_control(
            c,
            sdk_version,
            "amd64",
            "t <t@example.invalid>",
            "1",
            "libc6",
        );
        for want in [format!("Package: {package}"), format!("Version: {version}")] {
            assert!(control.lines().any(|l| l == want), "{want}:\n{control}");
        }
        for tag in [
            "Recommends:",
            "Breaks:",
            "Conflicts:",
            "Replaces:",
            "Provides:",
        ] {
            assert!(!control.contains(tag), "{tag}\n{control}");
        }
        let root = scratch(&format!("rt2-spec-{}", c.suffix()));
        put(
            &root,
            &format!("usr/lib/private-ai/{dir}/lib/x.so"),
            b"x",
            0o755,
        );
        put(
            &root,
            &format!("usr/share/doc/{package}/copyright"),
            b"x",
            0o644,
        );
        let spec = rocm_runtime::rpm_spec(c, sdk_version, "MIT", &root);
        for (tag, value) in [("Name:", package), ("Version:", version), ("Release:", "1")] {
            assert!(
                spec.lines()
                    .any(|l| l.strip_prefix(tag).is_some_and(|v| v.trim() == value)),
                "{tag} {value}:\n{spec}"
            );
        }
        for tag in ["\nRequires", "\nRecommends", "\nConflicts", "\nObsoletes"] {
            assert!(!spec.contains(tag), "{tag}\n{spec}");
        }
        check_files(&spec, &root);
        assert!(
            files_section(&spec)
                .iter()
                .any(|l| *l == format!("/usr/lib/private-ai/{dir}")),
            "{spec}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[test]
fn rt2_each_runtime_copyright_names_its_package_and_its_own_licence_folder() {
    let readme = staged_llama_readme("rt2-copyright");
    for (c, version) in built(&Component::RUNTIMES) {
        let dist = version.split('+').next().unwrap();
        let text = rocm_runtime::copyright(c, &version, &readme);
        let package = format!("private-ai-{}-{dist}", c.suffix());
        assert!(text.starts_with(&package), "{package}:\n{text}");
        let licences = format!("/usr/share/private-ai/licenses/{}-{dist}", c.suffix());
        assert!(text.contains(&licences), "{licences}:\n{text}");
        assert!(text.contains(&readme), "{text}");
        assert!(!names_agpl(&text), "{text}");
    }
}

/// A runtime package words itself in both formats, asks for nothing it does
/// not bring along, and names no homepage.
#[test]
fn rt2_a_runtime_describes_itself_asks_for_nothing_and_names_no_homepage() {
    for ((c, version), summary) in built(&Component::RUNTIMES).into_iter().zip([
        "ROCm 10.2.0 runtime and kernels for the Private AI engines",
        "CUDA and NCCL 13.5.0 runtime for the Private AI engines",
        "Vulkan loader 1.4.363.1 runtime for the Private AI engines",
    ]) {
        let description = match c {
            Component::Rocm => {
                "The ROCm runtime libraries and kernel files the engines' packages link to."
            }
            Component::Cuda => "The CUDA and NCCL libraries the engines load.",
            _ => "The Vulkan loader libraries the engines load.",
        };
        let control =
            rocm_runtime::deb_control(c, &version, "amd64", "t <t@example.invalid>", "1", "");
        let root = scratch(&format!("rt2-words-{}", c.suffix()));
        let spec = rocm_runtime::rpm_spec(c, &version, "MIT", &root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(
            control.ends_with(&format!("Description: {summary}\n {description}\n")),
            "{control}"
        );
        assert!(
            spec.lines().any(|l| l
                .strip_prefix("Summary:")
                .is_some_and(|v| v.trim() == summary)),
            "{spec}"
        );
        assert!(
            spec.contains(&format!("\n%description\n{description}\n")),
            "{spec}"
        );
        assert!(!control.contains("Depends:"), "{control}");
        for text in [&control, &spec] {
            for gone in [
                "Homepage:",
                "\nURL:",
                "pai-config",
                "configurator",
                "graphical",
            ] {
                assert!(!text.contains(gone), "{gone}:\n{text}");
            }
        }
    }
}

/// From 2.99.7 (`llama.cpp-rocm` holding its files) and from 2.99.8 (links),
/// in one `dpkg -i`, and back.
#[test]
fn rt2_the_new_packages_replace_the_old_small_ones_in_a_scratch_root_and_back() {
    const MAINTAINER: &str = "t <t@example.invalid>";
    const OLD_LIB: &str = "usr/lib/private-ai/lib/libamdhip64.so.7";
    let version_file = format!("{VERSIONS}/llama.cpp-rocm");
    for linked in [false, true] {
        let base = scratch(&format!("rt2-dpkg-{linked}"));
        let (roots, hip) = split_trees(&base, &Component::RUNTIMES);
        let runtimes = built(&Component::RUNTIMES);
        rocm_runtime::stage_runtimes(&roots, &hip, &runtimes).expect("the runtimes");
        let pack = |root: &Path, name: &str, control: &str| {
            std::fs::create_dir_all(root.join("DEBIAN")).unwrap();
            std::fs::write(root.join("DEBIAN/control"), control).unwrap();
            let file = base.join(format!("{name}.deb"));
            run_cmd(
                cmd("dpkg-deb")
                    .args(["--root-owner-group", "--build"])
                    .arg(root)
                    .arg(&file),
            )
            .expect("a small package");
            file
        };
        let plain = |name: &str, version: &str| {
            format!(
                "Package: {name}\nVersion: {version}\nArchitecture: all\n\
                 Maintainer: {MAINTAINER}\nDescription: t\n"
            )
        };
        let new: Vec<PathBuf> = runtimes
            .iter()
            .map(|(c, v)| {
                let control = rocm_runtime::deb_control(*c, v, "all", MAINTAINER, "1", "");
                pack(&components::root(&roots, *c), c.suffix(), &control)
            })
            .collect();
        let f = Fields {
            summary: "engine",
            description: "engine\n",
            ..fields_v(Component::Llama, ENGINE, &runtimes, None)
        };
        let depends: Vec<String> = depends_line(&f, "absent")
            .split(", ")
            .filter(|d| d.starts_with("private-ai-"))
            .map(str::to_string)
            .collect();
        let engine = pack(
            &components::root(&roots, Component::Llama),
            "engine",
            &deb_control(&f, "all", MAINTAINER, "1", &depends.join(", ")),
        );

        let old_engine = base.join("old-engine");
        put(&old_engine, "usr/bin/llama-server", ELF, 0o755);
        let old_engine = pack(
            &old_engine,
            "old-engine",
            &plain("llama.cpp", "1:1.0.0+pai5"),
        );
        let old_rocm = base.join("old-rocm");
        if linked {
            std::fs::create_dir_all(old_rocm.join("usr/lib/private-ai/lib")).unwrap();
            std::os::unix::fs::symlink(
                "../rocm/10.2.0/lib/libamdhip64.so.7",
                old_rocm.join(OLD_LIB),
            )
            .unwrap();
        } else {
            put(&old_rocm, OLD_LIB, b"old", 0o755);
        }
        put(&old_rocm, &version_file, b"10.2.0\n", 0o644);
        let old_rocm = pack(&old_rocm, "old-rocm", &plain("llama.cpp-rocm", "10.2.0"));

        // A dpkg database of its own: the system's is never touched.
        let target = base.join("target");
        for dir in ["var/lib/dpkg/info", "var/lib/dpkg/updates"] {
            std::fs::create_dir_all(target.join(dir)).unwrap();
        }
        std::fs::write(target.join("var/lib/dpkg/status"), "").unwrap();
        let path = format!(
            "{}:/usr/sbin:/sbin",
            std::env::var("PATH").unwrap_or_default()
        );
        let install = |files: &[&PathBuf]| {
            run_cmd(
                cmd("dpkg")
                    .env("PATH", &path)
                    .arg(format!("--root={}", target.display()))
                    .arg(format!("--log={}", base.join("dpkg.log").display()))
                    .args(["--force-not-root", "-i"])
                    .args(files),
            )
            .expect("dpkg -i into the scratch root")
        };
        let there = |rel: &str| std::fs::symlink_metadata(target.join(rel)).is_ok();
        let status = |package: &str| {
            let text = std::fs::read_to_string(target.join("var/lib/dpkg/status")).unwrap();
            text.split("\n\n").any(|p| {
                p.lines().any(|l| l == format!("Package: {package}"))
                    && p.lines().any(|l| l == "Status: install ok installed")
            })
        };

        install(&[&old_engine, &old_rocm]);
        let mut all: Vec<&PathBuf> = new.iter().collect();
        all.push(&engine);
        install(&all);
        assert!(!status("llama.cpp-rocm"), "the old package stays");
        assert!(!there(OLD_LIB));
        for sdk in ["rocm", "cuda", "vulkan"] {
            let link = target.join(format!("usr/lib/private-ai/lib/{sdk}"));
            assert!(link.join("lib").is_dir(), "{sdk} does not resolve");
        }
        assert_eq!(
            std::fs::read_to_string(target.join(&version_file)).unwrap(),
            "10.2.0\n"
        );
        install(&[&old_engine, &old_rocm]);
        assert!(status("llama.cpp-rocm"));
        assert!(there(OLD_LIB) && !there("usr/lib/private-ai/lib/rocm"));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
