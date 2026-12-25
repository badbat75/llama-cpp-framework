//! Strata's part of config-build.psd1 (`ARCHITECTURE.md` (12), "S10f: our
//! MSI", point 5): flat keys with a prefix, read into Linux's section.

use super::*;
use crate::common::strata::{default_jobs, HIP_ARCHS};
use crate::Backend;

fn cuda_13() -> &'static Path {
    Path::new(r"E:\CUDA\13.5.1\windows")
}

/// A part whose every value differs from what configure would choose.
fn edited() -> StrataSection {
    StrataSection {
        gpu_targets: "gfx1201".into(),
        cuda_variant: "cuda13".into(),
        cuda_archs: "75;86;89;120".into(),
        build_jobs: 7,
        offload_jobs: 3,
        cmake_extra: "-DX=it's".into(),
        ..Default::default()
    }
}

fn config(strata: Option<StrataSection>) -> WinConfig {
    WinConfig {
        hip_path: r"E:\TheRock\10.2.0\windows".into(),
        gpu_targets: "gfx1100;gfx1201".into(),
        build_jobs: 18,
        strata,
        ..Default::default()
    }
}

#[test]
fn s10f2_the_strata_keys_are_written_and_read_back() {
    let text = config(Some(edited())).text();
    let keys = crate::windows::psd1_scalars(&text);
    for (key, want) in [
        ("StrataGpuTargets", "gfx1201"),
        ("StrataCudaVariant", "cuda13"),
        ("StrataCudaArchs", "75;86;89;120"),
        ("StrataBuildJobs", "7"),
        ("StrataOffloadJobs", "3"),
        ("StrataCmakeExtra", "-DX=it's"),
    ] {
        assert_eq!(keys.get(key).map(String::as_str), Some(want), "{key}");
    }
    let back = WinConfig::from_text(&text);
    // The ROCm dist is HipPath, llama.cpp's too: no key of its own.
    assert_eq!(
        back.strata,
        Some(StrataSection {
            hip_path: r"E:\TheRock\10.2.0\windows".into(),
            ..edited()
        })
    );
    assert_eq!(back.gpu_targets, "gfx1100;gfx1201", "llama.cpp's own key");
    assert_eq!(back.build_jobs, 18, "llama.cpp's own key");
}

#[test]
fn s10f2_a_rerun_keeps_the_hand_edits_and_refreshes_the_cuda_variant() {
    let recorded = StrataSection {
        cuda_variant: "cuda12".into(),
        cuda_archs: "60".into(),
        ..edited()
    };
    let got = strata_section(Some(recorded), Some(cuda_13()), None, 24);
    assert_eq!(got.gpu_targets, "gfx1201");
    assert_eq!(got.build_jobs, 7);
    assert_eq!(got.offload_jobs, 3);
    assert_eq!(got.cmake_extra, "-DX=it's");
    assert_eq!(got.cuda_variant, "cuda13");
    assert_eq!(got.cuda_archs, "75;86;89;120");
}

/// A file from before the keys holds no part: read as an empty one, its zero
/// jobs would be kept as a hand edit.
#[test]
fn s10f2_the_first_configure_over_an_earlier_file_takes_the_defaults() {
    let earlier = WinConfig::from_text("@{\n    BuildJobs = [int]18\n}\n");
    let sccache = Path::new(r"C:\tools\sccache.exe");
    let got = strata_section(earlier.strata, Some(cuda_13()), Some(sccache), 24);
    assert_eq!(got.gpu_targets, HIP_ARCHS);
    assert_eq!(got.cuda_variant, "cuda13");
    assert_eq!(got.build_jobs, default_jobs(24));
    assert_eq!(got.offload_jobs, 4);
    assert!(got.cmake_extra.contains("sccache.exe"), "{got:?}");
}

/// The arguments are split on spaces, and each value ends in a CMake `set("...")`, where a
/// backslash is an escape.
#[test]
fn s10f2_the_sccache_launchers_are_written_as_cmake_reads_them_or_left_out() {
    let plain = Path::new(r"C:\tools\sccache.exe");
    let extra = |sccache| strata_section(None, None, Some(sccache), 24).cmake_extra;
    assert_eq!(
        extra(plain),
        cmake_extra(Some(Path::new("C:/tools/sccache.exe")), None)
    );
    let spaced = Path::new(r"C:\Users\Ada Lovelace\sccache.exe");
    assert_eq!(extra(spaced), "");
    assert_eq!(cmake_launcher(spaced), None, "configure cannot warn of it");
}

#[test]
fn s10f2_an_unreadable_job_count_takes_its_default_and_loses_no_other_key() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
    let text = config(Some(edited())).text();
    let written = WinConfig::from_text(&text).strata.expect("the control");
    for (unreadable, build_jobs, offload_jobs) in [
        (&["[int]7"][..], default_jobs(cores), 3),
        (&["[int]3"], 7, 4),
        (&["[int]7", "[int]3"], default_jobs(cores), 4),
    ] {
        let mut text = text.clone();
        for count in unreadable {
            assert_eq!(text.matches(count).count(), 1, "{count}");
            text = text.replace(count, "'many'");
        }
        let want = StrataSection {
            build_jobs,
            offload_jobs,
            ..written.clone()
        };
        assert_eq!(
            WinConfig::from_text(&text).strata,
            Some(want),
            "{unreadable:?}"
        );
    }
}

#[test]
fn s10f2_an_empty_key_the_build_needs_is_refused_by_its_name_in_the_file() {
    for (backend, key, section) in [
        (
            Backend::Hip,
            "StrataGpuTargets",
            StrataSection {
                gpu_targets: String::new(),
                ..edited()
            },
        ),
        (
            Backend::Cuda,
            "StrataCudaVariant",
            StrataSection {
                cuda_variant: String::new(),
                ..edited()
            },
        ),
        (
            Backend::Cuda,
            "StrataCudaArchs",
            StrataSection {
                cuda_archs: String::new(),
                ..edited()
            },
        ),
    ] {
        let err = config(Some(section))
            .strata_part(backend)
            .expect_err(key)
            .to_string();
        assert!(err.contains(key), "{err}");
    }
}
