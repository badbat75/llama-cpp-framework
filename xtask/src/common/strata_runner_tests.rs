//! S13b: the runner both OSes build one tree with (ARCHITECTURE.md section (12), "S13", points 1
//! and 4). cmake is a stand-in: nothing is configured or compiled.

use super::build_tree;
use crate::common::strata_steps::{Product, Step};
use anyhow::{bail, Result};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A folder of the test's own, removed when it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xtask-s13b-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn step(&self) -> Step {
        let tree = self.0.join("b");
        let at = tree.display().to_string();
        Step {
            configure: vec!["-B".into(), at.clone(), "-DSTRATA_X=1".into()],
            build: vec!["--build".into(), at],
            env: vec![("CUDAFLAGS".into(), "one".into())],
            products: vec![Product {
                built: tree.join("strata"),
                staged: Vec::new(),
            }],
            tree,
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One run of the stand-in: its arguments, `CUDAFLAGS`, and whether it appends to the log.
#[derive(Debug, PartialEq)]
struct Call {
    args: Vec<String>,
    flags: Option<String>,
    append: bool,
}

/// What the stand-in does. By default it configures and leaves the step's programs.
#[derive(Default)]
struct Cmake {
    /// What a configure prints.
    says: String,
    configure_fails: bool,
    leaves_nothing: bool,
}

impl Cmake {
    fn build(&self, step: &Step, tools: &str) -> (Result<()>, Vec<Call>) {
        let mut calls = Vec::new();
        let result = build_tree(step, tools, |c: &mut Command, log: &Path, append| {
            let args: Vec<String> = c
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let flags = c
                .get_envs()
                .find(|(k, _)| *k == "CUDAFLAGS")
                .and_then(|(_, v)| Some(v?.to_string_lossy().into_owned()));
            let configure = args.first().is_some_and(|a| a != "--build");
            calls.push(Call {
                args,
                flags,
                append,
            });
            let mut log = OpenOptions::new()
                .create(true)
                .write(true)
                .append(append)
                .truncate(!append)
                .open(log)?;
            if configure {
                fs::create_dir_all(&step.tree)?;
                log.write_all(self.says.as_bytes())?;
                if self.configure_fails {
                    bail!("cmake failed");
                }
            } else if !self.leaves_nothing {
                for product in &step.products {
                    fs::write(&product.built, "")?;
                }
            }
            Ok(())
        });
        (result, calls)
    }
}

/// cmake's own words (4.x), with the names in its order.
fn unused(names: &[&str]) -> String {
    let names: String = names.iter().map(|n| format!("    {n}\n")).collect();
    format!(
        "-- Configuring done (0.7s)\n-- Generating done (0.0s)\nCMake Warning:\n  \
         Manually-specified variables were not used by the project:\n\n{names}\n\n\
         -- Build files have been written to: b\n"
    )
}

#[test]
fn s13b_a_tree_is_configured_then_built_with_its_environment() {
    let dir = Scratch::new("order");
    let step = dir.step();
    let (result, calls) = Cmake::default().build(&step, "14.0");
    result.expect("a whole build");
    let call = |args: &[String], append| Call {
        args: args.to_vec(),
        flags: Some("one".into()),
        append,
    };
    assert_eq!(
        calls,
        [call(&step.configure, false), call(&step.build, true)]
    );
    assert!(
        step.tree.with_extension("log").is_file(),
        "no log beside it"
    );
}

/// Whether a file of the first run is still in the tree after a second one of `step` with `tools`.
fn kept(test: &str, change: impl FnOnce(&mut Step), tools: &str) -> bool {
    let dir = Scratch::new(test);
    let mut step = dir.step();
    Cmake::default().build(&step, "14.0").0.expect("the first");
    let marker = step.tree.join("object");
    fs::write(&marker, "").expect("the first run made the tree");
    change(&mut step);
    let (result, calls) = Cmake::default().build(&step, tools);
    result.expect("the second");
    assert_eq!(calls.len(), 2, "configured and built again");
    marker.exists()
}

#[test]
fn s13b_a_tree_configured_the_same_way_is_kept() {
    assert!(kept("same", |_| {}, "14.0"));
}

/// A cache keeps a removed define, and `CUDAFLAGS` counts at a tree's first configure alone.
#[test]
fn s13b_a_tree_configured_another_way_is_wiped() {
    assert!(
        !kept(
            "define",
            |s| {
                s.configure.pop();
            },
            "14.0"
        ),
        "a removed define"
    );
    assert!(
        !kept("env", |s| s.env[0].1 = "two".into(), "14.0"),
        "another environment"
    );
    assert!(!kept("tools", |_| {}, "14.1"), "another toolchain");
}

#[test]
fn s13b_a_failed_configure_builds_nothing_and_the_tree_starts_again() {
    let dir = Scratch::new("failed");
    let step = dir.step();
    let failing = Cmake {
        configure_fails: true,
        ..Default::default()
    };
    let (result, calls) = failing.build(&step, "14.0");
    result.expect_err("cmake failed");
    assert_eq!(calls.len(), 1, "nothing is built: {calls:?}");
    let marker = step.tree.join("half");
    fs::write(&marker, "").unwrap();
    Cmake::default().build(&step, "14.0").0.expect("the second");
    assert!(!marker.exists(), "the half-configured tree was kept");
}

/// Upstream has renamed or dropped it: the engine built would not be the one asked for.
#[test]
fn s13b_an_unused_variable_of_strata_s_stops_before_the_build() {
    for name in ["STRATA_GONE", "NC_GONE"] {
        let dir = Scratch::new(name);
        let renamed = Cmake {
            says: unused(&["CMAKE_OTHER", name]),
            ..Default::default()
        };
        let (result, calls) = renamed.build(&dir.step(), "14.0");
        let said = format!("{:#}", result.expect_err(name));
        assert!(said.contains(name), "{said}");
        assert_eq!(calls.len(), 1, "nothing is built: {calls:?}");
    }
}

/// The record would make the next run take the refused tree as good.
#[test]
fn s13b_a_tree_stopped_on_an_unused_variable_starts_again() {
    let dir = Scratch::new("refused");
    let step = dir.step();
    let renamed = Cmake {
        says: unused(&["STRATA_GONE"]),
        ..Default::default()
    };
    renamed
        .build(&step, "14.0")
        .0
        .expect_err("an unused variable");
    let marker = step.tree.join("refused");
    fs::write(&marker, "").expect("the configure made the tree");
    let (result, calls) = Cmake::default().build(&step, "14.0");
    result.expect("the second");
    assert_eq!(calls.len(), 2, "configured again, then built");
    assert!(!marker.exists(), "the refused tree was taken as good");
}

/// The engine's trees lie side by side, with their logs.
#[test]
fn s13b_wiping_a_tree_leaves_what_is_beside_it() {
    let dir = Scratch::new("siblings");
    let mut step = dir.step();
    Cmake::default().build(&step, "14.0").0.expect("the first");
    let object = step.tree.join("object");
    fs::write(&object, "").unwrap();
    let beside = [dir.0.join("split").join("object"), dir.0.join("split.log")];
    fs::create_dir_all(dir.0.join("split")).unwrap();
    for file in &beside {
        fs::write(file, "").unwrap();
    }
    step.configure.pop();
    Cmake::default().build(&step, "14.0").0.expect("the second");
    assert!(!object.exists(), "the tree was not wiped");
    for file in &beside {
        assert!(file.is_file(), "{} is gone", file.display());
    }
}

/// cmake lists our launchers too where a project has no use for them.
#[test]
fn s13b_another_unused_variable_stops_nothing() {
    let dir = Scratch::new("other");
    let says = "-- STRATA_PORTABLE: ON\n".to_string() + &unused(&["CMAKE_CUDA_COMPILER_LAUNCHER"]);
    let (result, calls) = Cmake {
        says,
        ..Default::default()
    }
    .build(&dir.step(), "14.0");
    result.expect("nothing of Strata's is unused");
    assert_eq!(calls.len(), 2, "{calls:?}");
}

#[test]
fn s13b_a_build_that_leaves_no_program_names_its_log() {
    let dir = Scratch::new("missing");
    let step = dir.step();
    let silent = Cmake {
        leaves_nothing: true,
        ..Default::default()
    };
    let said = format!(
        "{:#}",
        silent.build(&step, "14.0").0.expect_err("no strata")
    );
    let log = step.tree.with_extension("log").display().to_string();
    assert!(said.contains(&log), "{said}");
}
