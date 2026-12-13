//! The profiler's attach family, dlopened by the register: the Windows
//! tests of `with_dlopened`, mirroring the Linux ones (`ap1`, `ap3`, `ap4`,
//! `ap_sdk1`, `ap_sdk3` in `xtask/src/linux/package_tests.rs`) against a
//! fixture TheRock dist. The seam copies files and never parses them (the
//! import walk is the injected `imports_of`), so the fixture's DLLs are
//! stand-in bytes; the real names and the real attach are checked when the
//! package is built against a real dist, and on a real machine, not here.

use super::with_dlopened;
use std::path::{Path, PathBuf};

/// A fresh directory of this test's own under the temp dir.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `bytes` at `root/rel`, the directories made.
fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, bytes).unwrap();
}

/// A DLL stand-in: the seam copies bytes, it never reads them, so the bytes
/// only have to tell the files apart (a copy of the wrong file is visible).
fn dll(tag: &[u8]) -> Vec<u8> {
    let mut bytes = b"MZ\x00\x00\x00\x00".to_vec();
    bytes.extend_from_slice(tag);
    bytes
}

/// The names directly in `dir`, sorted, for the "nothing is added" pins.
fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// A TheRock dist laid out as the Windows dist keeps the profiler: the
/// register and the attach family under their plain names in `bin\`, plus
/// amd_comgr in the same `bin\`, a library the family's imports resolve to
/// inside the dist.
fn attach_dist(name: &str) -> PathBuf {
    let dist = scratch(name);
    put(&dist, "bin/rocprofiler-register.dll", &dll(b"register"));
    put(&dist, "bin/rocprofiler-sdk.dll", &dll(b"sdk"));
    put(&dist, "bin/rocprofiler-sdk-attach.dll", &dll(b"attach"));
    put(
        &dist,
        "bin/rocprofiler-sdk-rocattach.dll",
        &dll(b"rocattach"),
    );
    put(&dist, "bin/amd_comgr.dll", &dll(b"comgr"));
    dist
}

/// A staged tree with only the register in its `bin\`, as the import walk
/// leaves it when the server's DLLs pull the register in; answers the
/// staged root, the test joins `bin` and cleans the root up.
fn staged_with_register(dist: &Path, name: &str) -> PathBuf {
    let stage = scratch(name);
    let stage_bin = stage.join("bin");
    std::fs::create_dir_all(&stage_bin).unwrap();
    std::fs::copy(
        dist.join("bin/rocprofiler-register.dll"),
        stage_bin.join("rocprofiler-register.dll"),
    )
    .unwrap();
    stage
}

/// wa1 (the Linux `ap1` and `ap_sdk1`): with the register staged, the
/// attach family the dist keeps joins the staged `bin\` flat, under the
/// names the register LoadLibrarys, beside the register, with the dist's
/// bytes, and their import closure inside the dist (amd_comgr) joins too.
#[test]
fn wa1_the_attach_family_is_bundled_beside_the_register_with_its_closure() {
    let dist = attach_dist("wa1-attach");
    let stage = staged_with_register(&dist, "wa1-stage");
    let stage_bin = stage.join("bin");
    let dist_bin = dist.join("bin");

    with_dlopened(&stage_bin, &dist_bin, |_| {
        Ok(vec!["amd_comgr.dll".to_string()])
    })
    .unwrap();

    for name in [
        "rocprofiler-sdk.dll",
        "rocprofiler-sdk-attach.dll",
        "rocprofiler-sdk-rocattach.dll",
    ] {
        let staged = stage_bin.join(name);
        assert!(
            staged.is_file(),
            "{name} is not staged flat beside the register: {:?}",
            names_in(&stage_bin)
        );
        assert_eq!(
            std::fs::read(&staged).unwrap(),
            std::fs::read(dist_bin.join(name)).unwrap(),
            "{name} is staged with the dist's bytes"
        );
    }
    let comgr = stage_bin.join("amd_comgr.dll");
    assert!(
        comgr.is_file(),
        "the family's import closure (amd_comgr, from the dist) joins: {:?}",
        names_in(&stage_bin)
    );
    assert_eq!(
        std::fs::read(stage_bin.join("rocprofiler-register.dll")).unwrap(),
        std::fs::read(dist_bin.join("rocprofiler-register.dll")).unwrap(),
        "the register staged before the call is kept"
    );
    std::fs::remove_dir_all(&dist).unwrap();
    std::fs::remove_dir_all(&stage).unwrap();
}

/// wa3 (the Linux `ap3` and `ap_sdk3`): a dist that keeps none of the
/// family packages as before: the staged `bin\` comes back unchanged, and
/// nothing is added, not even the stray the import stub answers and the
/// dist holds (a code that looked for the family without finding it and
/// then read its closure would grow the bundle and fail here).
#[test]
fn wa3_a_dist_without_the_attach_family_adds_nothing() {
    let dist = scratch("wa3-no-family");
    put(&dist, "bin/rocprofiler-register.dll", &dll(b"register"));
    put(&dist, "bin/amd_comgr.dll", &dll(b"comgr"));
    let stage = staged_with_register(&dist, "wa3-stage");
    let stage_bin = stage.join("bin");
    let before = names_in(&stage_bin);

    with_dlopened(&stage_bin, &dist.join("bin"), |_| {
        Ok(vec!["amd_comgr.dll".to_string()])
    })
    .unwrap();

    assert_eq!(
        names_in(&stage_bin),
        before,
        "no attach family on disk, so nothing is added (not even its closure)"
    );
    std::fs::remove_dir_all(&dist).unwrap();
    std::fs::remove_dir_all(&stage).unwrap();
}

/// wa4 (the Linux `ap4`): the attach family is bundled only because the
/// register is staged: without it in the staged `bin\`, a dist that has the
/// family adds nothing, the register's DLL being what LoadLibrarys them.
#[test]
fn wa4_the_attach_family_is_not_bundled_without_the_register() {
    let dist = attach_dist("wa4-no-register");
    let stage = scratch("wa4-stage");
    let stage_bin = stage.join("bin");
    std::fs::create_dir_all(&stage_bin).unwrap();

    with_dlopened(&stage_bin, &dist.join("bin"), |_| {
        Ok(vec!["amd_comgr.dll".to_string()])
    })
    .unwrap();

    let names = names_in(&stage_bin);
    assert!(
        names.is_empty(),
        "no register staged, so no attach family: {names:?}"
    );
    std::fs::remove_dir_all(&dist).unwrap();
    std::fs::remove_dir_all(&stage).unwrap();
}
