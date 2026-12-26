//! The build orchestrator: `cargo run -p xtask -- <phase>`, run from the
//! repo root (the scripts in scripts/ are optional wrappers over the same
//! commands). The phases:
//!
//! - `prereq`: the GPU SDK dists and sccache (`scripts/00-install-prerequisites.sh`
//!   installs the system packages and Rust first, natively, since this crate
//!   cannot build before they exist). On Windows
//!   scripts\00-install-prerequisites.ps1 does it all natively
//! - `configure`: detects paths and tools, writes the build config under
//!   `build/<os>/`
//! - `build`: llama.cpp (CMake + Ninja) and the framework (cargo), two
//!   separate products: `build llama`, `build framework`, or both
//! - `package`: the `.deb` and the `.rpm` (Linux, of one product or both),
//!   an MSI of each (Windows), the `.pkg` (macOS)
//! - `install`: installs the newest package on this machine
//! - `test`: the full suite, the run on main before installing: the
//!   workspace's cargo tests in the debug profile, then the web UI's npm
//!   steps in `fe/`, stopping at the first failing one
//!
//! `common/` is what the operating systems share (the dist layout, the
//! llama.cpp checkout and its patches, the CMake options of xtask/cmake/,
//! sccache, the configurator build, the package names); `linux/`, `windows/` and `macos/`
//! hold each one's configure line, packaging and prerequisites, and only the
//! one being built is compiled. docs/build-pipeline.md explains the decisions
//! behind each phase.

#[cfg(test)]
mod agent_links;
#[cfg(test)]
mod ci_macos;
#[cfg(test)]
mod ci_windows;
mod common;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(test)]
mod names_lint;
#[cfg(windows)]
mod windows;

use clap::{
    error::ErrorKind, ArgMatches, CommandFactory, Error, FromArgMatches, Parser, Subcommand,
    ValueEnum,
};
use common::ui;
use std::path::PathBuf;

/// The command line. The derive reads the phase; `Cli` moves a bare product
/// name in an install's files into the install's product, which no derive
/// can do.
struct Cli {
    phase: Phase,
}

#[derive(Parser)]
#[command(name = "xtask", about = "Private AI Framework build orchestrator")]
struct Root {
    #[command(subcommand)]
    phase: Phase,
}

impl CommandFactory for Cli {
    fn command() -> clap::Command {
        Root::command()
    }

    fn command_for_update() -> clap::Command {
        Root::command_for_update()
    }
}

impl FromArgMatches for Cli {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let mut phase = Root::from_arg_matches(matches)?.phase;
        if let Phase::Build {
            module: Some(module),
            revision: Some(_),
            ..
        } = &phase
        {
            if *module != Module::LlamaCpp {
                return Err(Error::raw(
                    ErrorKind::InvalidValue,
                    "--revision is for llama.cpp only",
                ));
            }
        }
        if let Phase::Install { product, files, .. } = &mut phase {
            if let [file] = files.as_slice() {
                if let Ok(named) = Module::from_str(&file.to_string_lossy(), false) {
                    *product = Some(named);
                    files.clear();
                }
            }
        }
        Ok(Cli { phase })
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl Parser for Cli {}

#[derive(Subcommand)]
enum Phase {
    /// Install or update the newest stable GPU SDK dists (Linux: ROCm, CUDA
    /// Toolkit, NCCL, Vulkan SDK; macOS: Vulkan SDK) and sccache.
    /// Idempotent; a source that cannot be reached keeps what is installed.
    Prereq {
        /// Where the dists live (<root>/<Name>/<Version>/<os>). Default:
        /// PRIVATE_AI_DIST_ROOT, else the recorded one, else dist-sources.toml.
        #[arg(long)]
        dist_root: Option<PathBuf>,
        /// Comma-separated legs to skip: sccache,rocm,cuda,nccl,vulkan (macOS:
        /// sccache,vulkan; apt, brew and rust are the shell script's and are
        /// ignored here).
        #[arg(long, value_delimiter = ',')]
        skip: Vec<String>,
    },
    /// Detect paths and tools and write the build config
    /// (build/<os>/config-build.toml, build\windows\config-build.psd1).
    Configure {
        /// The llama.cpp clone (default: build/<os>/llama.cpp).
        #[arg(long)]
        llama_cpp_dir: Option<PathBuf>,
        /// Where the dists live; recorded in the config.
        #[arg(long)]
        dist_root: Option<PathBuf>,
        /// The dir the whole build lives in; recorded in the config
        /// (default: build/<os>, and the config file stays there).
        #[arg(long)]
        build_dir: Option<PathBuf>,
        /// llama.cpp without the GPU backends that need an SDK (Windows,
        /// macOS): for CI only, never a release.
        #[arg(long)]
        minimal: bool,
    },
    /// Build llama.cpp and/or pai (default: both, in that order); strata (on
    /// Linux and Windows, with its --backend) is built on its own.
    Build {
        #[arg(value_enum)]
        module: Option<Module>,
        /// The GPU backend strata is built for (required with strata, refused
        /// with anything else).
        #[arg(long, value_enum)]
        backend: Option<Backend>,
        /// The ref of llama.cpp to build: a tag, branch or commit (default:
        /// the newest release tag).
        #[arg(long)]
        revision: Option<String>,
    },
    /// Package the build in ./dist/: the .deb and .rpm packages on Linux, an
    /// MSI per product on Windows, the .pkg packages on macOS.
    Package {
        /// The product to package (every OS; default: both). The
        /// packages of the other one in ./dist/ are left as they are.
        #[arg(value_enum)]
        product: Option<Module>,
        /// The GPU backend strata is built for (required with strata on Linux;
        /// on Windows its MSI holds both unless one is named; refused with
        /// anything else).
        #[arg(long, value_enum)]
        backend: Option<Backend>,
        /// Build the .deb (Linux; default: both formats).
        #[arg(long)]
        deb: bool,
        /// Build the .rpm (Linux; default: both formats).
        #[arg(long)]
        rpm: bool,
        /// Leave build/<os>/staging/ in place for inspection.
        #[arg(long)]
        keep_staging: bool,
        /// The wix.exe to build the MSI with (Windows; default: the
        /// configured one, else PATH, else the dotnet tools directory).
        #[arg(long)]
        wix: Option<PathBuf>,
    },
    /// Install the newest package in ./dist/, on Linux and macOS the newest of
    /// each of the split packages (install, upgrade, same-version reinstall or
    /// downgrade alike).
    Install {
        /// Install the .deb (default: by the host's distribution).
        #[arg(long, conflicts_with = "rpm")]
        deb: bool,
        /// Install the .rpm (default: by the host's distribution).
        #[arg(long)]
        rpm: bool,
        /// Install even while a program of the packages runs (Linux: one that
        /// holds a library of /usr/lib/private-ai; macOS: one from
        /// /opt/llama.cpp/bin or /opt/private-ai/bin; on Windows the MSI
        /// stops them itself).
        #[arg(long)]
        force: bool,
        /// Print the command instead of running it.
        #[arg(long)]
        dry_run: bool,
        /// Set by `Cli` from a bare product name in `files`.
        #[arg(skip)]
        product: Option<Module>,
        /// The GPU backend strata is installed for (required with strata on
        /// Linux; on Windows it picks the one-backend MSI; refused with
        /// anything else).
        #[arg(long, value_enum)]
        backend: Option<Backend>,
        /// Install these files instead of the newest in ./dist/, or the
        /// newest of one product (`llama.cpp`, `strata` or `pai`, as a bare
        /// name); on Linux and macOS, leave out the runtime of a GPU this
        /// machine does not have.
        files: Vec<PathBuf>,
    },
    /// Run the full suite on this machine: the workspace's cargo tests in the
    /// debug profile, then the web UI's `npm ci` and `npm test` in fe/. It
    /// stops at the first failing step.
    Test,
}

/// The two products the packaging code builds and packages apart: the engine
/// with its runtimes, and the framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    /// llama.cpp: CMake configure + Ninja build; the engine's package and
    /// its runtimes
    Llama,
    /// pai, pai-manager, pai-bff, pai-gateway and the web UI: cargo build --release;
    /// the framework's packages
    Framework,
}

/// The products `build`, `package` and `install` name: `llama.cpp` (alias
/// `llama`), `strata` (its `--backend`) and `pai` (alias `framework`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Module {
    /// llama.cpp: the engine, with its package and its runtimes
    #[value(name = "llama.cpp", alias = "llama")]
    LlamaCpp,
    /// Strata, the second engine: built and packaged on Linux and Windows
    Strata,
    /// pai, pai-manager, pai-bff, pai-gateway and the web UI: the framework
    #[value(alias = "framework")]
    Pai,
}

/// The GPU backend strata is built for; `build`, `package` and `install`
/// take it with `strata`, and no default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Backend {
    Hip,
    Cuda,
}

/// The refusal of strata where a phase does not take it.
#[cfg(any(not(windows), test))]
const STRATA_NOT_BUILT: &str = "strata is not built on macOS; llama.cpp and pai build on every OS";

/// The phase a product and backend are checked for: `build`, `package` or
/// `install`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Build,
    Package,
    Install,
}

/// Refuses the product and backend combinations the command line cannot
/// take: strata needs a backend, and a backend is strata's only. On Windows
/// the package and the install need none: the one MSI holds both.
fn check_product(
    verb: Verb,
    product: Option<Module>,
    backend: Option<Backend>,
) -> anyhow::Result<()> {
    match (product, backend) {
        (Some(Module::Strata), None) if cfg!(windows) && verb != Verb::Build => Ok(()),
        (Some(Module::Strata), None) => anyhow::bail!(
            "strata needs --backend hip or --backend cuda (the GPU backend it is built for)"
        ),
        (named, Some(_)) if named != Some(Module::Strata) => {
            anyhow::bail!("--backend is for strata only")
        }
        _ => Ok(()),
    }
}

/// The packaging product a named product builds. `None` (no product) keeps
/// both. Strata is refused by `check_product` before any run.
fn products_of(module: Option<Module>) -> anyhow::Result<Option<Product>> {
    Ok(match module {
        None => None,
        Some(Module::LlamaCpp) => Some(Product::Llama),
        Some(Module::Pai) => Some(Product::Framework),
        #[cfg(not(windows))]
        Some(Module::Strata) => anyhow::bail!(STRATA_NOT_BUILT),
        // Every Windows phase has an arm of its own for it.
        #[cfg(windows)]
        Some(Module::Strata) => anyhow::bail!("strata is no packaging product"),
    })
}

fn main() {
    let cli = Cli::parse();
    let checked = match &cli.phase {
        Phase::Build {
            module, backend, ..
        } => check_product(Verb::Build, *module, *backend),
        Phase::Package {
            product, backend, ..
        } => check_product(Verb::Package, *product, *backend),
        Phase::Install {
            product, backend, ..
        } => check_product(Verb::Install, *product, *backend),
        _ => Ok(()),
    };
    if let Err(e) = checked.and_then(|()| run(cli)) {
        ui::err(format!("ERROR: {e:#}"));
        std::process::exit(1);
    }
}

#[cfg(target_os = "linux")]
fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.phase {
        Phase::Prereq { dist_root, skip } => linux::prereq::run(dist_root, &skip),
        Phase::Configure {
            llama_cpp_dir,
            dist_root,
            minimal,
            build_dir,
        } => {
            if minimal {
                anyhow::bail!("--minimal is for the Windows and macOS CI builds; Linux packages its GPU runtimes apart");
            }
            linux::configure::run(llama_cpp_dir, dist_root, build_dir)
        }
        Phase::Build {
            module: Some(Module::Strata),
            backend: Some(backend),
            ..
        } => linux::build_strata::run(backend),
        Phase::Build {
            module, revision, ..
        } => {
            let product = products_of(module)?;
            if product != Some(Product::Framework) {
                linux::build_llama::run(revision.as_deref())?;
            }
            if product != Some(Product::Llama) {
                linux::build_config()?;
            }
            Ok(())
        }
        Phase::Package {
            product: Some(Module::Strata),
            backend: Some(backend),
            deb,
            rpm,
            keep_staging,
            ..
        } => {
            let both = !deb && !rpm;
            linux::package_strata::run(backend, deb || both, rpm || both, keep_staging)
        }
        Phase::Package {
            product,
            deb,
            rpm,
            keep_staging,
            ..
        } => {
            let product = products_of(product)?;
            let both = !deb && !rpm;
            linux::package::run(product, deb || both, rpm || both, keep_staging)
        }
        Phase::Install {
            deb,
            rpm,
            dry_run,
            product: Some(Module::Strata),
            backend: Some(backend),
            files,
            ..
        } => {
            if !files.is_empty() {
                anyhow::bail!(
                    "install strata takes no files: it installs the newest strata packages of ./dist/"
                );
            }
            let format = if deb {
                Some("deb")
            } else if rpm {
                Some("rpm")
            } else {
                None
            };
            linux::install::run_strata(format, dry_run, backend)
        }
        Phase::Install {
            deb,
            rpm,
            force,
            dry_run,
            product,
            files,
            ..
        } => {
            let format = if deb {
                Some("deb")
            } else if rpm {
                Some("rpm")
            } else {
                None
            };
            let product = products_of(product)?;
            linux::install::run(format, force, dry_run, product, files)
        }
        Phase::Test => common::test_phase::run(),
    }
}

#[cfg(windows)]
fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.phase {
        Phase::Prereq { .. } => {
            anyhow::bail!("on Windows the prerequisites are scripts\\00-install-prerequisites.ps1's, run it directly")
        }
        Phase::Configure {
            llama_cpp_dir,
            dist_root,
            minimal,
            build_dir,
        } => windows::configure::run(llama_cpp_dir, dist_root, minimal, build_dir),
        Phase::Build {
            module: Some(Module::Strata),
            backend: Some(backend),
            ..
        } => windows::build_strata::run(backend),
        Phase::Build {
            module, revision, ..
        } => {
            let product = products_of(module)?;
            if product != Some(Product::Framework) {
                windows::build_llama::run(revision.as_deref())?;
            }
            if product != Some(Product::Llama) {
                windows::build_config()?;
            }
            Ok(())
        }
        Phase::Package {
            product,
            backend,
            deb,
            rpm,
            keep_staging,
            wix,
        } => {
            if deb || rpm {
                anyhow::bail!(
                    "--deb and --rpm are Linux packages; on Windows the package is the MSI"
                );
            }
            if product == Some(Module::Strata) {
                return windows::package_strata::run(backend, keep_staging, wix);
            }
            let product = products_of(product)?;
            windows::package::run(product, keep_staging, wix)
        }
        Phase::Install {
            deb,
            rpm,
            force: _,
            dry_run,
            product,
            backend,
            files,
        } => {
            if deb || rpm {
                anyhow::bail!(
                    "--deb and --rpm are Linux packages; on Windows the package is the MSI"
                );
            }
            if product == Some(Module::Strata) {
                return windows::install::run_strata(dry_run, backend);
            }
            let product = products_of(product)?;
            windows::install::run(dry_run, product, files)
        }
        Phase::Test => common::test_phase::run(),
    }
}

#[cfg(target_os = "macos")]
fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.phase {
        Phase::Prereq { dist_root, skip } => macos::prereq::run(dist_root, &skip),
        Phase::Configure {
            llama_cpp_dir,
            dist_root,
            minimal,
            build_dir,
        } => {
            // Only Linux and Windows record a build dir, and a flag that is
            // accepted and does nothing would be a lie.
            if build_dir.is_some() {
                anyhow::bail!("--build-dir is recorded on Linux and Windows; macOS keeps the repo's build/macos");
            }
            macos::configure::run(llama_cpp_dir, dist_root, minimal)
        }
        Phase::Build {
            module, revision, ..
        } => {
            let product = products_of(module)?;
            if product != Some(Product::Framework) {
                macos::build_llama::run(revision.as_deref())?;
            }
            if product != Some(Product::Llama) {
                macos::build_config()?;
            }
            Ok(())
        }
        Phase::Package {
            product,
            deb,
            rpm,
            keep_staging,
            wix,
            ..
        } => {
            if deb || rpm || wix.is_some() {
                anyhow::bail!("--deb, --rpm and --wix are other systems' packages; on macOS the packages are .pkg files");
            }
            let product = products_of(product)?;
            macos::package::run(product, keep_staging)
        }
        Phase::Install {
            deb,
            rpm,
            force,
            dry_run,
            product,
            files,
            ..
        } => {
            if deb || rpm {
                anyhow::bail!(
                    "--deb and --rpm are Linux packages; on macOS the packages are .pkg files"
                );
            }
            let product = products_of(product)?;
            macos::install::run(force, dry_run, product, files)
        }
        Phase::Test => common::test_phase::run(),
    }
}

#[cfg(test)]
mod cli_tests {
    use super::{Backend, Cli, Module, Phase};
    use clap::{Parser, ValueEnum};

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("xtask").chain(args.iter().copied()))
    }

    /// `xtask build` names the products `llama.cpp`, `strata` and `pai`;
    /// `llama` and `framework` stay as aliases of `llama.cpp` and `pai`.
    #[test]
    fn build_takes_the_engine_or_the_framework() {
        for (name, canonical) in [("llama", "llama.cpp"), ("framework", "pai")] {
            let cli = parse(&["build", name]).unwrap_or_else(|e| panic!("build {name}: {e}"));
            match cli.phase {
                Phase::Build {
                    module: Some(m), ..
                } => assert_eq!(
                    m.to_possible_value().unwrap().get_name(),
                    canonical,
                    "build {name}"
                ),
                _ => panic!("build {name} is not a build of one product"),
            }
        }
    }

    /// The error text a refused command gives: the parse's, or, when the
    /// parse accepts it, the run-time check's on the parsed product and
    /// backend. Panics when both accept.
    fn refusal_of(args: &[&str]) -> String {
        let cli = match parse(args) {
            Err(e) => return e.to_string(),
            Ok(cli) => cli,
        };
        let (verb, product, backend) = match cli.phase {
            Phase::Build {
                module, backend, ..
            } => (super::Verb::Build, module, backend),
            Phase::Package {
                product, backend, ..
            } => (super::Verb::Package, product, backend),
            Phase::Install {
                product, backend, ..
            } => (super::Verb::Install, product, backend),
            _ => panic!("{args:?} names no product"),
        };
        match super::check_product(verb, product, backend) {
            Err(e) => format!("{e:#}"),
            Ok(()) => panic!("{args:?} is accepted"),
        }
    }

    /// The product and the files an `install` run names.
    fn install_product_and_files(args: &[&str]) -> (Option<Module>, Vec<std::path::PathBuf>) {
        match parse(args)
            .unwrap_or_else(|e| panic!("{args:?}: {e}"))
            .phase
        {
            Phase::Install { product, files, .. } => (product, files),
            _ => panic!("{args:?} is not an install run"),
        }
    }

    /// S1: `xtask build` takes the canonical product names `llama.cpp` and
    /// `pai`.
    #[test]
    fn s1_build_takes_the_canonical_product_names() {
        for name in ["llama.cpp", "pai"] {
            parse(&["build", name]).unwrap_or_else(|e| panic!("build {name}: {e}"));
        }
    }

    /// S1: `xtask build strata` is refused without `--backend`, and the
    /// refusal names both backends, `hip` and `cuda`.
    #[test]
    fn s1_build_strata_without_a_backend_names_hip_and_cuda() {
        let text = refusal_of(&["build", "strata"]);
        for backend in ["hip", "cuda"] {
            assert!(
                text.contains(backend),
                "the refusal does not name `{backend}`: {text}"
            );
        }
    }

    /// S1: `xtask build strata --backend hip|cuda` parses; the backend is
    /// the one Strata's build takes (ARCHITECTURE.md, "xtask products").
    #[test]
    fn s1_build_strata_takes_a_backend() {
        for backend in ["hip", "cuda"] {
            parse(&["build", "strata", "--backend", backend])
                .unwrap_or_else(|e| panic!("build strata --backend {backend}: {e}"));
        }
    }

    /// S1 day-one guard: a backend outside `hip` and `cuda` is refused.
    #[test]
    fn s1_build_strata_refuses_an_unknown_backend() {
        assert!(parse(&["build", "strata", "--backend", "vulkan"]).is_err());
    }

    /// S1: a `--backend` with no `strata` is refused, with or without a
    /// product, and the refusal names `strata`.
    #[test]
    fn s1_backend_without_strata_is_refused() {
        for args in [
            &["build", "--backend", "hip"][..],
            &["build", "llama.cpp", "--backend", "cuda"][..],
            &["install", "llama.cpp", "--backend", "hip"][..],
        ] {
            let text = refusal_of(args);
            assert!(
                text.contains("strata"),
                "{args:?} is refused without naming strata: {text}"
            );
        }
    }

    /// S3: `xtask package|install strata --backend hip|cuda` passes the run-time
    /// check (the packages exist now; before S3 the check refused both, naming
    /// PLAN.md step 13c).
    #[test]
    fn s3_package_and_install_strata_with_a_backend_pass_the_check() {
        for verb in [super::Verb::Package, super::Verb::Install] {
            for backend in [Backend::Hip, Backend::Cuda] {
                let r = super::check_product(verb, Some(Module::Strata), Some(backend));
                assert!(r.is_ok(), "{verb:?} strata {backend:?} is refused: {r:?}");
            }
        }
    }

    /// S10f9: on Windows the one MSI holds both backends, so its install needs
    /// no `--backend`.
    #[cfg(windows)]
    #[test]
    fn s10f9_windows_installs_strata_without_a_backend() {
        let r = super::check_product(super::Verb::Install, Some(Module::Strata), None);
        assert!(r.is_ok(), "install strata is refused: {r:?}");
    }

    /// S2: `xtask build strata --backend hip|cuda` passes the run-time check
    /// (the build runs after it; before S2 the check refuses it).
    #[test]
    fn s2_build_strata_with_a_backend_passes_the_check() {
        for backend in [Backend::Hip, Backend::Cuda] {
            let r = super::check_product(super::Verb::Build, Some(Module::Strata), Some(backend));
            assert!(r.is_ok(), "build strata {backend:?} is refused: {r:?}");
        }
    }

    /// S10f4: only macOS builds no Strata, and the refusal says so.
    #[test]
    fn s10f4_the_refusal_of_strata_names_macos_alone() {
        let text = super::STRATA_NOT_BUILT;
        assert!(text.contains("not built on macOS"), "{text}");
    }

    /// S10f4: Windows runs the build. Its `run` compiles there alone and would start one, so the
    /// arm is read as text.
    #[test]
    fn s10f4_windows_runs_strata_s_build() {
        let code = include_str!("main.rs");
        let call = concat!("windows::build_", "strata::run(backend)");
        assert!(code.contains(call), "no arm calls {call}");
    }

    /// With no product, `xtask build` builds both (the run builds llama.cpp
    /// first).
    #[test]
    fn build_with_no_product_builds_both() {
        assert!(matches!(
            parse(&["build"]).unwrap().phase,
            Phase::Build { module: None, .. }
        ));
    }

    /// The module was `config` before the products had names; a pre-release
    /// keeps no alias.
    #[test]
    fn build_no_longer_takes_config() {
        assert!(parse(&["build", "config"]).is_err());
        assert!(parse(&["build", "nonsense"]).is_err());
    }

    /// `xtask package` takes the same two products, alone or with the format
    /// and staging flags.
    #[test]
    fn package_takes_the_engine_or_the_framework() {
        for args in [
            &["package", "llama"][..],
            &["package", "framework"],
            &["package", "framework", "--deb"],
            &["package", "llama", "--rpm", "--keep-staging"],
        ] {
            let cli = parse(args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
            assert!(
                matches!(cli.phase, Phase::Package { .. }),
                "{args:?} is not a package run"
            );
        }
    }

    /// With no product, `xtask package` packages both, as before.
    #[test]
    fn package_with_no_product_packages_both() {
        assert!(matches!(
            parse(&["package"]).unwrap().phase,
            Phase::Package { .. }
        ));
    }

    /// Anything but the two products is refused, `config` included.
    #[test]
    fn package_refuses_an_unknown_product() {
        assert!(parse(&["package", "config"]).is_err());
        assert!(parse(&["package", "nonsense"]).is_err());
        assert!(parse(&["package", "llama", "framework"]).is_err());
    }

    /// `xtask configure --minimal`: the reduced build GitHub's runners make
    /// (llama.cpp without the GPU backends that need an SDK), alone or with
    /// the other options; its help says it is not a release.
    #[test]
    fn configure_takes_the_minimal_flag() {
        use clap::CommandFactory;
        for args in [
            &["configure", "--minimal"][..],
            &["configure", "--minimal", "--dist-root", "/x"],
        ] {
            let cli = parse(args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
            assert!(
                matches!(cli.phase, Phase::Configure { .. }),
                "{args:?} is not a configure run"
            );
        }
        let cmd = Cli::command();
        let configure = cmd.find_subcommand("configure").expect("configure");
        let minimal = configure
            .get_arguments()
            .find(|a| a.get_id() == "minimal")
            .expect("--minimal");
        let help = minimal.get_help().expect("--minimal has help").to_string();
        assert!(help.contains("release"), "--minimal help: {help}");
    }

    /// S1: the products' canonical names as the command line spells them:
    /// `llama.cpp`, `strata` and `pai` (`llama` and `framework` are aliases).
    #[test]
    fn s1_the_products_are_named_llama_cpp_strata_and_pai() {
        let names: Vec<String> = super::Module::value_variants()
            .iter()
            .map(|m| m.to_possible_value().unwrap().get_name().to_string())
            .collect();
        assert_eq!(names, ["llama.cpp", "strata", "pai"]);
    }

    /// S1: `xtask package` takes the canonical names `llama.cpp` and `pai`.
    #[test]
    fn s1_package_takes_the_canonical_names() {
        for args in [
            &["package", "llama.cpp"][..],
            &["package", "pai"],
            &["package", "pai", "--deb"],
        ] {
            let cli = parse(args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
            assert!(
                matches!(cli.phase, Phase::Package { .. }),
                "{args:?} is not a package run"
            );
        }
    }

    /// S1: `xtask package strata --backend hip` parses; its run-time refusal
    /// is pinned by the S3 check tests in this module.
    #[test]
    fn s1_package_strata_with_a_backend_parses() {
        let cli = parse(&["package", "strata", "--backend", "hip"])
            .unwrap_or_else(|e| panic!("package strata --backend hip: {e}"));
        assert!(matches!(cli.phase, Phase::Package { .. }));
    }

    /// S10f8: one MSI holds both backends, so on Windows `xtask package strata`
    /// needs no `--backend`.
    #[cfg(windows)]
    #[test]
    fn s10f8_windows_packages_strata_without_a_backend() {
        super::check_product(super::Verb::Package, Some(Module::Strata), None)
            .expect("both backends are packaged");
    }

    /// S10f8: the arm is read as text: its `run` compiles on Windows alone and
    /// would build an MSI.
    #[test]
    fn s10f8_windows_runs_strata_s_package() {
        let code = include_str!("main.rs");
        let call = concat!("windows::package_", "strata::run(");
        assert!(code.contains(call), "no arm calls {call}");
    }

    /// S1: `xtask package strata` without `--backend` is refused, naming
    /// both backends.
    #[cfg(not(windows))]
    #[test]
    fn s1_package_strata_without_a_backend_names_hip_and_cuda() {
        let text = refusal_of(&["package", "strata"]);
        for backend in ["hip", "cuda"] {
            assert!(
                text.contains(backend),
                "the refusal does not name `{backend}`: {text}"
            );
        }
    }

    /// S1: a bare product name given to `install` is the product, with no
    /// files: `llama.cpp` and `llama` are llama.cpp, `pai` and `framework`
    /// are pai.
    #[test]
    fn s1_install_bare_product_names_mean_the_product() {
        for (name, expected) in [
            ("llama.cpp", Module::LlamaCpp),
            ("llama", Module::LlamaCpp),
            ("pai", Module::Pai),
            ("framework", Module::Pai),
        ] {
            let (product, files) = install_product_and_files(&["install", name]);
            assert_eq!(product, Some(expected), "install {name}");
            assert!(
                files.is_empty(),
                "install {name} is also read as the file(s) {files:?}"
            );
        }
    }

    /// S1: `xtask install strata --backend cuda` names the strata product,
    /// with no files.
    #[test]
    fn s1_install_strata_with_a_backend_is_the_product() {
        let (product, files) =
            install_product_and_files(&["install", "strata", "--backend", "cuda"]);
        assert_eq!(product, Some(Module::Strata));
        assert!(
            files.is_empty(),
            "install strata is read as the file(s) {files:?}"
        );
    }

    /// S1: `xtask install strata` is refused without `--backend`, naming
    /// both backends.
    #[cfg(not(windows))]
    #[test]
    fn s1_install_strata_without_a_backend_names_hip_and_cuda() {
        let text = refusal_of(&["install", "strata"]);
        for backend in ["hip", "cuda"] {
            assert!(
                text.contains(backend),
                "the refusal does not name `{backend}`: {text}"
            );
        }
    }

    /// S1: the four framework packages a deploy installs are four files and
    /// no product.
    #[test]
    fn s1_install_deploy_paths_are_files_not_a_product() {
        let paths: Vec<String> = ["core", "bff", "cli", "gateway"]
            .map(|c| format!("dist/private-ai-framework-{c}-v2.99.6-amd64.deb"))
            .into();
        let mut args = vec!["install"];
        args.extend(paths.iter().map(String::as_str));
        let (product, files) = install_product_and_files(&args);
        assert_eq!(files.len(), 4, "the four packages are read as {files:?}");
        assert_eq!(product, None);
    }

    /// S1 day-one guard: a single package file is still a file, not a product.
    #[test]
    fn s1_install_still_takes_a_package_file() {
        let (product, files) = install_product_and_files(&[
            "install",
            "dist/private-ai-framework-core-v1.0.0-amd64.deb",
        ]);
        assert_eq!(files.len(), 1);
        assert_eq!(product, None);
    }

    /// S1: a path form of a product name, `./pai`, is a file, not the
    /// product: only a bare name means the product.
    #[test]
    fn s1_install_a_path_form_of_a_product_is_a_file() {
        let (product, files) = install_product_and_files(&["install", "./pai"]);
        assert_eq!(product, None, "./pai is read as the product");
        assert_eq!(files.len(), 1);
    }

    /// S1: `products_of` gives `pai` the framework's packages and
    /// `llama.cpp` the engine's.
    #[test]
    fn s1_products_of_pai_is_the_framework_and_llama_cpp_the_engine() {
        assert_eq!(
            super::products_of(Some(Module::Pai)).expect("pai is refused"),
            Some(super::Product::Framework)
        );
        assert_eq!(
            super::products_of(Some(Module::LlamaCpp)).expect("llama.cpp is refused"),
            Some(super::Product::Llama)
        );
    }

    /// `install --force` names what it overrides on each OS: on macOS a
    /// program of either tree, the engine's `bin/` (its llama-server) and
    /// the framework's.
    #[cfg(unix)]
    #[test]
    fn install_force_names_both_macos_trees() {
        use crate::common::macos_pkg::{ENGINE_DIR, FRAMEWORK_DIR};
        use clap::CommandFactory;
        let cmd = Cli::command();
        let install = cmd.find_subcommand("install").expect("install");
        let force = install
            .get_arguments()
            .find(|a| a.get_id() == "force")
            .expect("--force");
        let help = force.get_help().expect("--force has help").to_string();
        for tree in [ENGINE_DIR, FRAMEWORK_DIR] {
            assert!(
                help.contains(&format!("{tree}/bin")),
                "--force does not name {tree}/bin: {help}"
            );
        }
    }

    /// BD1: `xtask configure --build-dir <path>` names the dir to record,
    /// alone or with the other configure options.
    #[test]
    fn bd1_configure_takes_a_build_dir() {
        for args in [
            &["configure", "--build-dir", "/fast/build"][..],
            &[
                "configure",
                "--build-dir",
                "work/build",
                "--dist-root",
                "/d",
            ],
        ] {
            let cli = parse(args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
            assert!(
                matches!(cli.phase, Phase::Configure { .. }),
                "{args:?} is not a configure run"
            );
        }
    }

    /// main.rs without this module's tests, which spell the names they
    /// look for (the pattern in common/util.rs's tests).
    fn main_production() -> String {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"),
        )
        .unwrap();
        text.split("#[cfg(test)]\nmod cli_tests")
            .next()
            .unwrap()
            .to_string()
    }

    /// One OS's `run()`, from its `#[cfg(...)] fn run(` to the next
    /// `#[cfg(`.
    fn run_of(cfg: &str) -> String {
        main_production()
            .split(format!("#[cfg({cfg})]\nfn run(").as_str())
            .nth(1)
            .unwrap_or_else(|| panic!("no run() under #[cfg({cfg})] in main.rs"))
            .split("\n#[cfg(")
            .next()
            .unwrap()
            .to_string()
    }

    /// BD4: `xtask test` is a phase: the full suite the user runs on main
    /// before installing.
    #[test]
    fn bd4_test_is_a_phase() {
        parse(&["test"]).unwrap_or_else(|e| panic!("`xtask test` is not a phase: {e}"));
    }

    /// BD4: every OS's run() dispatches the phase, so the build host's
    /// suite runs on every system (the phase itself is common code).
    #[test]
    fn bd4_every_os_dispatches_the_test_phase() {
        for cfg in ["target_os = \"linux\"", "windows", "target_os = \"macos\""] {
            let arm = run_of(cfg);
            assert!(
                arm.contains("Phase::Test"),
                "no Phase::Test arm for #[cfg({cfg})]'s run()"
            );
        }
    }

    /// R41: `xtask build llama.cpp --revision b7092` parses; the Build
    /// phase carries the requested ref.
    #[test]
    fn r41_build_takes_a_revision() {
        let cli = parse(&["build", "llama.cpp", "--revision", "b7092"])
            .unwrap_or_else(|e| panic!("build llama.cpp --revision b7092: {e}"));
        match cli.phase {
            Phase::Build {
                revision: Some(r), ..
            } => assert_eq!(r, "b7092"),
            _ => panic!("build llama.cpp --revision b7092 carries no revision"),
        }
    }

    /// R41: `--revision` with an explicit product other than llama.cpp is
    /// refused (the flag is llama.cpp's, as --backend is strata's).
    #[test]
    fn r41_revision_is_refused_for_another_product() {
        let text = refusal_of(&["build", "strata", "--revision", "b1"]);
        assert!(
            text.contains("revision"),
            "the refusal does not name the revision flag: {text}"
        );
    }

    /// R41: with no product `xtask build` takes `--revision` (the
    /// llama.cpp half of the build gets the ref).
    #[test]
    fn r41_revision_is_taken_without_a_product() {
        let cli = parse(&["build", "--revision", "b7092"])
            .unwrap_or_else(|e| panic!("build --revision b7092: {e}"));
        assert!(matches!(cli.phase, Phase::Build { module: None, .. }));
    }
}
