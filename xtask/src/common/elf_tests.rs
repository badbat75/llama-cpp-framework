//! S13d: the ELF checks on written `readelf` texts, the lines cut from a
//! reference build's.

use super::*;
use anyhow::bail;

/// A `readelf -dW` text with these `NEEDED` entries and, when given, this RUNPATH.
fn dynamic(needed: &[&str], runpath: Option<&str>) -> String {
    let mut text = String::from(
        "\nDynamic section at offset 0x2070d7b0 contains 35 entries:\n  \
         Tag        Type                         Name/Value\n",
    );
    if let Some(path) = runpath {
        text += &format!(" 0x000000000000001d (RUNPATH)            Library runpath: [{path}]\n");
    }
    for name in needed {
        text += &format!(" 0x0000000000000001 (NEEDED)             Shared library: [{name}]\n");
    }
    text += " 0x000000006ffffffb (FLAGS_1)            Flags: PIE\n";
    text += " 0x0000000000000000 (NULL)               0x0\n";
    text
}

/// A folder of libraries, each with its own `NEEDED`.
fn dist<'a>(
    libs: &'a [(&'a str, &'a [&'a str])],
) -> impl FnMut(&str) -> Result<Option<Library>> + 'a {
    move |name| {
        Ok(libs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(n, needed)| Library {
                path: PathBuf::from("dist").join(n),
                dynamic: dynamic(needed, None),
            }))
    }
}

fn names(found: &BTreeMap<String, PathBuf>) -> Vec<&str> {
    found.keys().map(String::as_str).collect()
}

/// The error's text, causes included.
fn refusal<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => panic!("accepted"),
        Err(e) => format!("{e:#}"),
    }
}

#[test]
fn s13d_a_library_in_no_list_and_no_folder_stops_and_is_named_with_who_needs_it() {
    let strata = dynamic(&["libhipblas.so.3"], None);
    let text = refusal(closure(
        &[("strata", &strata)],
        &[],
        &mut dist(&[("libhipblas.so.3", &["libfoo.so.1"])]),
    ));
    assert!(text.contains("libfoo.so.1"), "{text}");
    assert!(text.contains("libhipblas.so.3"), "{text}");
}

#[test]
fn s13d_a_library_opened_by_name_and_not_found_stops() {
    let strata = dynamic(&["libc.so.6"], None);
    let text = refusal(closure(
        &[("strata", &strata)],
        &["libamd_comgr.so.3"],
        &mut dist(&[]),
    ));
    assert!(text.contains("libamd_comgr.so.3"), "{text}");
}

/// `libgomp` and `libatomic` are not on every system: they are not of the base list.
#[test]
fn s13d_openmp_and_atomic_are_not_the_base_system() {
    for name in ["libgomp.so.1", "libatomic.so.1"] {
        let strata = dynamic(&[name], None);
        let text = refusal(closure(&[("strata", &strata)], &[], &mut dist(&[])));
        assert!(text.contains(name), "{text}");
    }
}

#[test]
fn s13d_a_text_with_no_dynamic_section_stops_the_closure() {
    for text in [
        "",
        "readelf: Error: 'strata': No such file\n",
        "\nThere is no dynamic section in this file.\n",
    ] {
        let said = refusal(closure(&[("strata", text)], &[], &mut dist(&[])));
        assert!(said.contains("strata"), "{said}");
    }
    let strata = dynamic(&["libhipblas.so.3"], None);
    let said = refusal(closure(&[("strata", &strata)], &[], &mut |_| {
        Ok(Some(Library {
            path: PathBuf::from("dist/libhipblas.so.3"),
            dynamic: String::new(),
        }))
    }));
    assert!(said.contains("libhipblas.so.3"), "{said}");
}

#[test]
fn s13d_a_folder_that_cannot_be_read_stops_the_closure() {
    let strata = dynamic(&["libhipblas.so.3"], None);
    let said = refusal(closure(&[("strata", &strata)], &[], &mut |_| {
        bail!("disk says no")
    }));
    assert!(said.contains("disk says no"), "{said}");
}

#[test]
fn s13d_the_closure_follows_needed_and_the_opened_libraries_to_the_end() {
    let strata = dynamic(&["libhipblas.so.3", "libc.so.6"], None);
    let vision = dynamic(&["libomp.so"], None);
    let found = closure(
        &[("strata", &strata), ("strata-vision", &vision)],
        &["libamd_comgr.so.3"],
        &mut dist(&[
            ("libhipblas.so.3", &["librocblas.so.5"]),
            // A cycle ends.
            ("librocblas.so.5", &["libhipblas.so.3"]),
            ("libomp.so", &[]),
            ("libamd_comgr.so.3", &["librocm_sysdeps_z.so.1"]),
            ("librocm_sysdeps_z.so.1", &[]),
            // In the folder, needed by nothing.
            ("librccl.so.1", &[]),
        ]),
    )
    .unwrap();
    assert_eq!(
        names(&found),
        [
            "libamd_comgr.so.3",
            "libhipblas.so.3",
            "libomp.so",
            "librocblas.so.5",
            "librocm_sysdeps_z.so.1",
        ]
    );
    assert_eq!(found["libomp.so"], PathBuf::from("dist/libomp.so"));
}

/// The dist has its own copies of some of these: they are still not taken.
#[test]
fn s13d_the_base_system_and_the_driver_are_left_out_even_when_a_folder_has_them() {
    let outside = [
        "ld-linux-x86-64.so.2",
        "libc.so.6",
        "libm.so.6",
        "libdl.so.2",
        "libpthread.so.0",
        "librt.so.1",
        "libgcc_s.so.1",
        "libstdc++.so.6",
        "libcuda.so.1",
        "libnvidia-ml.so.1",
    ];
    let strata = dynamic(&outside, None);
    let has: Vec<(&str, &[&str])> = outside.iter().map(|n| (*n, &[][..])).collect();
    let found = closure(&[("strata", &strata)], &[], &mut dist(&has)).unwrap();
    assert_eq!(names(&found), [""; 0]);
    let found = closure(&[("strata", &strata)], &[], &mut dist(&[])).unwrap();
    assert_eq!(names(&found), [""; 0]);
}

/// The HSA runtime travels in the package, whatever upstream's own checker says.
#[test]
fn s13d_the_hsa_runtime_is_taken() {
    let strata = dynamic(&["libhsa-runtime64.so.1"], None);
    let found = closure(
        &[("strata", &strata)],
        &[],
        &mut dist(&[("libhsa-runtime64.so.1", &[])]),
    )
    .unwrap();
    assert_eq!(names(&found), ["libhsa-runtime64.so.1"]);
}

#[test]
fn s13d_the_runpath_of_the_build_machine_is_refused() {
    for path in [
        "/dists/CUDA/13.5.1/linux/lib",
        "$ORIGIN:/dists/TheRock/10.2.0/linux/lib",
        "$ORIGIN/../lib",
        "",
    ] {
        let said = refusal(check_runpath(
            "strata",
            &dynamic(&["libc.so.6"], Some(path)),
        ));
        assert!(said.contains("strata"), "{path}: {said}");
        assert!(said.contains(path), "{path}: {said}");
    }
}

#[test]
fn s13d_no_runpath_an_old_rpath_or_no_text_is_refused() {
    let rpath = dynamic(&["libc.so.6"], None)
        + " 0x000000000000000f (RPATH)              Library rpath: [/dists/CUDA/13.5.1/linux/lib]\n";
    for text in [dynamic(&["libc.so.6"], None), rpath, String::new()] {
        let said = refusal(check_runpath("strata-vision", &text));
        assert!(said.contains("strata-vision"), "{said}");
    }
}

/// Upstream's `elf_check.py` reads both tags.
#[test]
fn s13d_an_rpath_to_a_build_folder_beside_a_good_runpath_is_refused() {
    let text = dynamic(&["libc.so.6"], Some("$ORIGIN"))
        + " 0x000000000000000f (RPATH)              Library rpath: [/dists/CUDA/13.5.1/linux/lib]\n";
    let said = refusal(check_runpath("strata-vision", &text));
    assert!(said.contains("strata-vision"), "{said}");
    assert!(said.contains("/dists/CUDA/13.5.1/linux/lib"), "{said}");
}

#[test]
fn s13d_origin_alone_is_accepted() {
    check_runpath("strata", &dynamic(&["libc.so.6"], Some("$ORIGIN"))).unwrap();
}

const SYMBOLS: &str = "
Symbol table '.dynsym' contains 3 entries:
   Num:    Value          Size Type    Bind   Vis      Ndx Name
     0: 0000000000000000     0 NOTYPE  LOCAL  DEFAULT  UND
     1: 0000000000000000     0 FUNC    GLOBAL DEFAULT  UND hipMemcpyAsync@hip_4.2 (2)
";

#[test]
fn s13d_a_split_program_that_links_rccl_is_refused() {
    let text = dynamic(&["librccl.so.1", "libc.so.6"], Some("$ORIGIN"));
    let said = refusal(check_split("strata-split-2-amd", &text, SYMBOLS));
    assert!(said.contains("strata-split-2-amd"), "{said}");
    assert!(said.contains("librccl"), "{said}");
}

#[test]
fn s13d_a_split_program_that_imports_a_peer_copy_is_refused() {
    for name in ["hipMemcpyPeer", "hipMemcpyPeerAsync"] {
        let symbols = format!(
            "{SYMBOLS}     2: 0000000000000000     0 FUNC    GLOBAL DEFAULT  UND {name}@hip_4.2 (2)\n"
        );
        let text = dynamic(&["libamdhip64.so.7"], Some("$ORIGIN"));
        let said = refusal(check_split("strata-split-3-amd", &text, &symbols));
        assert!(said.contains("strata-split-3-amd"), "{said}");
        assert!(said.contains(name), "{said}");
    }
}

/// Upstream's `build_split_hip.sh` refuses `hipMemcpy(3D)?Peer`.
#[test]
fn s13d_a_split_program_that_imports_a_3d_peer_copy_is_refused() {
    for name in ["hipMemcpy3DPeer", "hipMemcpy3DPeerAsync"] {
        let symbols = format!(
            "{SYMBOLS}     2: 0000000000000000     0 FUNC    GLOBAL DEFAULT  UND {name}@hip_4.2 (2)\n"
        );
        let text = dynamic(&["libamdhip64.so.7"], Some("$ORIGIN"));
        let said = refusal(check_split("strata-split-3-amd", &text, &symbols));
        assert!(said.contains("strata-split-3-amd"), "{said}");
        assert!(said.contains(name), "{said}");
    }
}

/// Upstream looks at the undefined symbols only (`nm --undefined-only`).
#[test]
fn s13d_a_peer_copy_the_split_program_defines_itself_is_accepted() {
    let symbols = format!(
        "{SYMBOLS}     2: 0000000000001130    42 FUNC    GLOBAL DEFAULT   14 hipMemcpyPeer\n"
    );
    let text = dynamic(&["libamdhip64.so.7"], Some("$ORIGIN"));
    check_split("strata-split-2-amd", &text, &symbols).unwrap();
}

/// A check on a text `readelf` never wrote would pass every program.
#[test]
fn s13d_a_split_check_without_its_two_texts_is_refused() {
    let text = dynamic(&["libc.so.6"], Some("$ORIGIN"));
    refusal(check_split("strata-split-2-amd", "", SYMBOLS));
    refusal(check_split("strata-split-2-amd", &text, ""));
}

#[test]
fn s13d_a_split_program_without_either_is_accepted() {
    let text = dynamic(&["libamdhip64.so.7", "libc.so.6"], Some("$ORIGIN"));
    check_split("strata-split-2-amd", &text, SYMBOLS).unwrap();
}

fn segments(stack: &str) -> String {
    format!(
        "
Elf file type is DYN (Position-Independent Executable file)

Program Headers:
  Type           Offset   VirtAddr           PhysAddr           FileSiz  MemSiz   Flg Align
  LOAD           0x1fdadc80 0x000000001fdaec80 0x000000001fdaec80 0x950820 0x950820 R E 0x1000
{stack}  NOTE           0x0002fc 0x00000000000002fc 0x00000000000002fc 0x000044 0x000044 R   0x4
"
    )
}

fn stack(flags: &str, align: &str) -> String {
    format!(
        "  GNU_STACK      0x000000 0x0000000000000000 0x0000000000000000 0x000000 0x000000 {flags} {align}\n"
    )
}

/// No `GNU_STACK` header at all means an executable stack to the loader.
#[test]
fn s13d_an_executable_or_unstated_stack_is_refused() {
    for text in [segments(&stack("RWE", "0x10")), segments(""), String::new()] {
        let said = refusal(check_stack("libomp.so", &text));
        assert!(said.contains("libomp.so"), "{said}");
    }
}

#[test]
fn s13d_a_stack_that_is_read_and_write_is_accepted() {
    for align in ["0", "0x10"] {
        check_stack("strata", &segments(&stack("RW ", align))).unwrap();
    }
}
