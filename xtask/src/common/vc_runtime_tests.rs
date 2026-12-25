use super::{find, redist_dir};
use crate::common::util::repo_root;
use std::path::PathBuf;

/// The part of Visual Studio 18's `VC\Redist\MSVC\<version>` that matters, deleted when dropped.
struct Redist(PathBuf);

impl Redist {
    fn new(test: &str) -> Self {
        let root = std::env::temp_dir().join(format!("xtask-redist-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for file in [
            "x64/Microsoft.VC145.CRT/msvcp140.dll",
            "x64/Microsoft.VC145.CRT/vcruntime140.dll",
            "x64/Microsoft.VC145.OpenMP/vcomp140.dll",
            "x86/Microsoft.VC145.CRT/only_x86.dll",
            "onecore/x64/Microsoft.VC145.CRT/only_onecore.dll",
            "debug_nonredist/x64/Microsoft.VC145.DebugCRT/msvcp140d.dll",
            "debug_nonredist/x64/Microsoft.VC145.OpenMP.LLVM/libomp140.x86_64.dll",
        ] {
            let file = root.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        Self(root)
    }
}

impl Drop for Redist {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cl3_the_runtime_is_found_as_an_import_table_spells_it() {
    let redist = Redist::new("found");
    for (name, at) in [
        ("MSVCP140.dll", "x64/Microsoft.VC145.CRT/msvcp140.dll"),
        (
            "VCRUNTIME140.dll",
            "x64/Microsoft.VC145.CRT/vcruntime140.dll",
        ),
        ("VCOMP140.DLL", "x64/Microsoft.VC145.OpenMP/vcomp140.dll"),
    ] {
        let found = find(&redist.0, name).unwrap_or_else(|| panic!("{name} is not found"));
        let (found, want) = (found.canonicalize(), redist.0.join(at).canonicalize());
        assert_eq!(found.unwrap(), want.unwrap());
    }
}

#[test]
fn cl3_a_library_that_may_not_be_shipped_or_is_not_x64_is_not_found() {
    let redist = Redist::new("refused");
    assert!(find(&redist.0, "msvcp140.dll").is_some(), "the control");
    for name in [
        "msvcp140d.dll",
        "libomp140.x86_64.dll",
        "only_x86.dll",
        "only_onecore.dll",
    ] {
        assert_eq!(find(&redist.0, name), None, "{name}");
    }
}

#[test]
fn cl3_no_redist_folder_stops_the_package_by_name() {
    let redist = Redist::new("dir");
    assert_eq!(redist_dir(Some(redist.0.as_os_str())).unwrap(), redist.0);
    let without = redist.0.join("onecore");
    for dir in [None, Some(without.as_os_str())] {
        let said = redist_dir(dir).expect_err("taken").to_string();
        assert!(said.contains("VCToolsRedistDir"), "{said}");
    }
}

/// The package phase builds on Windows alone: that it takes the runtime from here is read as text.
#[test]
fn cl3_the_package_phase_takes_the_runtime_from_the_redist_folder() {
    let code = std::fs::read_to_string(repo_root().join("xtask/src/windows/package.rs")).unwrap();
    for step in [
        "\"VCToolsRedistDir\"",
        "vc_runtime::redist_dir(",
        "vc_runtime::find(",
    ] {
        assert!(code.contains(step), "windows/package.rs: no `{step}`");
    }
}

#[test]
fn cl3_nobody_is_asked_for_the_redistributable() {
    let asking: Vec<&str> = [
        "installer/llama.cpp.wxs",
        "installer/private-ai-framework.wxs",
        "README.md",
    ]
    .into_iter()
    .filter(|file| {
        let text = std::fs::read_to_string(repo_root().join(file)).unwrap();
        text.contains("Visual C++ Redistributable")
    })
    .collect();
    assert!(asking.is_empty(), "still asked for in {asking:?}");
}
