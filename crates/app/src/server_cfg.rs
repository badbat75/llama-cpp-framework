//! server.ini's read and write through the seam (`server_control`): `load()`
//! and `save()`, beside the schema and the rest of the IO in the core
//! (`pai_core::server_cfg`), which it re-exports. `save` stays here because it
//! checks the model profiles (`model_profiles::check_startup_count`).

use std::fs;
use std::io;

use crate::server_control::{self, ConfigFile, Os};
pub use pai_core::server_cfg::*;

/// The instance's server config, read through the seam: the defaults when the
/// file is missing, `Err` with the text to show when the read fails. A read
/// that cannot be answered is never the defaults: under the manager the
/// instance's server profile is the file its record names
/// (`server@<profile>.ini`) and reading it needs `control`, which polkit
/// grants without a password only in the active session, so a shell outside
/// one is refused and the defaults would answer a folder of the machine's own
/// (ARCHITECTURE.md IP7a). Shadows the core's re-exported `load`, which reads
/// the per-user file.
pub fn load() -> Result<ServerConfig, String> {
    let text = server_control::backend().read_config(ConfigFile::Server)?;
    Ok(from_text(text.as_deref().unwrap_or("")))
}

pub fn save(cfg: &ServerConfig) -> io::Result<()> {
    let mut cfg = cfg.clone();
    cfg.opencode_base_url = cfg
        .opencode_base_url
        .as_deref()
        .and_then(normalize_base_url);
    let cfg = &cfg;
    let cpus = std::thread::available_parallelism().map_or(usize::MAX, |n| n.get());
    check(cfg, cpus).map_err(|r| io::Error::other(r.text()))?;
    validate_for_save(cfg)?;
    // A lower ModelsMax can strand the model profiles already set to load on startup:
    // the router would refuse to start (`model_profiles::check_startup_count`).
    let startup = crate::model_profiles::load_all()
        .iter()
        .filter(|p| p.load_on_startup)
        .count();
    crate::model_profiles::check_startup_count(startup, cfg.models_max)?;
    let models_dir = cfg.models_dir_or_default();
    let backend = server_control::backend();
    let leave_dirs_unset = server_control::dirs_left_unset(backend.kind(), Os::current());
    backend
        .write_config(ConfigFile::Server, &render_for(cfg, leave_dirs_unset))
        .map_err(io::Error::other)?;
    // models_dir_or_default() never returns blank (it falls back to the
    // home-derived default), so this is unconditionally safe to create;
    // not where the dirs are left unset: the instances use the engine's
    // folders, and the user's default would be created for nothing.
    if !leave_dirs_unset {
        let _ = fs::create_dir_all(&models_dir);
    }
    Ok(())
}

/// The ModelsDir the configurator scans, downloads into and browses from
/// (pure): where a save leaves the folders unset (`server_control::dirs_left_unset`,
/// the manager), the folder the manager names (`reported`, the node's models
/// folder, F3a) when it is not blank, else the default folder `default`
/// (F5: the profile's own ModelsDir is not used there); elsewhere the
/// user's `models_dir_or_default()`.
pub fn effective_models_dir(
    cfg: &ServerConfig,
    kind: server_control::Kind,
    os: Os,
    default: &std::path::Path,
    reported: &str,
) -> String {
    if server_control::dirs_left_unset(kind, os) && !reported.trim().is_empty() {
        return reported.to_string();
    }
    if server_control::dirs_left_unset(kind, os) {
        return default.to_string_lossy().into_owned();
    }
    cfg.models_dir_or_default()
}

/// The StateDir of the running instance (pure): the configured one; when
/// unset or blank, the instance's default folder `instance_state` where a
/// save leaves the folders unset (`server_control::dirs_left_unset`, the
/// manager on Linux and Windows), else the user's
/// `slot_state::state_dir(cfg)`.
pub fn effective_state_dir(
    cfg: &ServerConfig,
    kind: server_control::Kind,
    os: Os,
    instance_state: &std::path::Path,
) -> std::path::PathBuf {
    if server_control::dirs_left_unset(kind, os)
        && cfg.state_dir.as_deref().is_none_or(|s| s.trim().is_empty())
    {
        return instance_state.to_path_buf();
    }
    crate::slot_state::state_dir(cfg)
}

/// Whether a model profile save or a download may seed an unset ModelsDir into the
/// server file (pure): only when it is unset or blank, and never where a
/// save leaves the folders unset (the instance default is in force there).
pub fn seeds_models_dir(cfg: &ServerConfig, kind: server_control::Kind, os: Os) -> bool {
    configured_models_dir(cfg).is_none() && !server_control::dirs_left_unset(kind, os)
}

/// The configured ModelsDir, `None` when unset or blank.
fn configured_models_dir(cfg: &ServerConfig) -> Option<&str> {
    cfg.models_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// `models_dir_from` for the saved config, the real backend and OS. A refused
/// read answers the defaults, as the core's `load` reads a missing file, and
/// a failed `ModelsDir()` call the rule without the manager's folder: the
/// folder a panel shows and scans. A command that writes into the folder asks
/// `models_dir_from` itself and ends on its error, so nothing is written into
/// a folder it did not resolve.
pub fn models_dir() -> String {
    let cfg = load().unwrap_or_default();
    let backend = server_control::backend();
    let default = crate::paths::default_models_dir();
    models_dir_from(&cfg, backend, Os::current(), &default)
        .unwrap_or_else(|_| effective_models_dir(&cfg, backend.kind(), Os::current(), &default, ""))
}

/// The folder a command that writes into it uses (pure of the rule, one
/// question of the manager): on a `Manager` backend the folder `ModelsDir()`
/// names when it is not blank, else `effective_models_dir`; `Direct` never
/// asks. A failed call is an error, not the profile's folder: a command that
/// writes must not guess one.
pub fn models_dir_from(
    cfg: &ServerConfig,
    backend: &server_control::Backend,
    os: Os,
    default: &std::path::Path,
) -> Result<String, pai_core::client::ClientError> {
    let reported = match backend {
        server_control::Backend::Direct => String::new(),
        server_control::Backend::Manager(m) => m.models_dir()?,
    };
    Ok(effective_models_dir(
        cfg,
        backend.kind(),
        os,
        default,
        &reported,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server_control::Kind;
    use std::path::Path;

    /// The instance default as `paths::instance_models_dir` gives it on
    /// Windows; passed in, so no unit test reads `paths::`. Split, so the
    /// names lint does not read the engine's folder as the old user tree.
    fn instance_models() -> &'static Path {
        Path::new(concat!(r"C:\ProgramData\llama", r".cpp\models"))
    }

    /// The same on Linux: the shared folder the engine's shipped
    /// `server@default.ini` names.
    fn linux_instance_models() -> &'static Path {
        Path::new("/var/lib/llama.cpp/models")
    }

    fn unset_configs() -> [ServerConfig; 3] {
        [
            ServerConfig::default(),
            ServerConfig {
                models_dir: Some(String::new()),
                ..ServerConfig::default()
            },
            ServerConfig {
                models_dir: Some("   ".into()),
                ..ServerConfig::default()
            },
        ]
    }

    fn set_config() -> ServerConfig {
        ServerConfig {
            models_dir: Some(r"E:\models".into()),
            ..ServerConfig::default()
        }
    }

    /// Under the manager (Windows and Linux) an unset (or blank) ModelsDir
    /// is the instance's folder, never the user's `~/.llama.cpp`, which the
    /// instance's account cannot read: the scans, the downloads and the
    /// Browse start all follow it.
    #[test]
    fn under_the_manager_an_unset_models_dir_is_the_instance_folder() {
        for (os, models) in [
            (Os::Windows, instance_models()),
            (Os::Linux, linux_instance_models()),
        ] {
            for cfg in unset_configs() {
                assert_eq!(
                    effective_models_dir(&cfg, Kind::Manager, os, models, ""),
                    models.to_string_lossy(),
                    "{os:?} {cfg:?}"
                );
                assert_ne!(
                    effective_models_dir(&cfg, Kind::Manager, os, models, ""),
                    cfg.models_dir_or_default(),
                    "{os:?} {cfg:?}"
                );
            }
        }
    }

    /// A configured ModelsDir wins everywhere but under the manager on Windows
    /// and Linux, where the profile's key is not used (F5): the instance folder.
    #[test]
    fn a_configured_models_dir_wins_except_under_the_manager() {
        for kind in [Kind::Manager, Kind::Direct] {
            for os in [Os::Windows, Os::Linux, Os::MacOs] {
                let got = effective_models_dir(&set_config(), kind, os, instance_models(), "");
                if matches!(kind, Kind::Manager) && !matches!(os, Os::MacOs) {
                    assert_eq!(got, instance_models().to_string_lossy(), "{kind:?} {os:?}");
                } else {
                    assert_eq!(got, r"E:\models", "{kind:?} {os:?}");
                }
            }
        }
    }

    /// Elsewhere (macOS, any direct launch) an unset one is the user's
    /// default, as before.
    #[test]
    fn elsewhere_an_unset_models_dir_is_the_user_default() {
        let cases = [
            (Kind::Manager, Os::MacOs),
            (Kind::Direct, Os::Linux),
            (Kind::Direct, Os::MacOs),
            (Kind::Direct, Os::Windows),
        ];
        for (kind, os) in cases {
            for cfg in unset_configs() {
                assert_eq!(
                    effective_models_dir(&cfg, kind, os, instance_models(), ""),
                    cfg.models_dir_or_default(),
                    "{kind:?} {os:?} {cfg:?}"
                );
            }
        }
    }

    /// Nothing seeds ModelsDir into the manager's file (Windows and Linux):
    /// the instance default is already in force, and a folder inferred from
    /// a model path or a download would pin one the instance may not read.
    /// Elsewhere an unset one is seeded as before; a set one never is.
    #[test]
    fn models_dir_is_seeded_only_when_unset_and_not_under_the_manager() {
        for cfg in unset_configs() {
            for os in [Os::Windows, Os::Linux] {
                assert!(!seeds_models_dir(&cfg, Kind::Manager, os), "{os:?} {cfg:?}");
            }
            for (kind, os) in [
                (Kind::Manager, Os::MacOs),
                (Kind::Direct, Os::MacOs),
                (Kind::Direct, Os::Linux),
            ] {
                assert!(seeds_models_dir(&cfg, kind, os), "{kind:?} {os:?} {cfg:?}");
            }
        }
        for kind in [Kind::Manager, Kind::Direct] {
            for os in [Os::Windows, Os::Linux, Os::MacOs] {
                assert!(
                    !seeds_models_dir(&set_config(), kind, os),
                    "{kind:?} {os:?}"
                );
            }
        }
    }

    /// The instances' default StateDir as `paths::instance_state_dir` gives
    /// it on Windows and Linux; passed in, so no unit test reads `paths::`.
    fn instance_state(os: Os) -> &'static Path {
        match os {
            Os::Windows => Path::new(concat!(r"C:\ProgramData\llama", r".cpp\state")),
            _ => Path::new("/var/lib/private-ai/.local/share/private-ai/state"),
        }
    }

    fn unset_state_configs() -> [ServerConfig; 3] {
        [
            ServerConfig::default(),
            ServerConfig {
                state_dir: Some(String::new()),
                ..ServerConfig::default()
            },
            ServerConfig {
                state_dir: Some("   ".into()),
                ..ServerConfig::default()
            },
        ]
    }

    /// Under the manager (Windows and Linux) an unset (or blank) StateDir
    /// is the instance's folder, where the instance writes its snapshots,
    /// never the user's data root: `pai server show` names it and the
    /// restore after a start reads it.
    #[test]
    fn under_the_manager_an_unset_state_dir_is_the_instance_folder() {
        for os in [Os::Windows, Os::Linux] {
            for cfg in unset_state_configs() {
                assert_eq!(
                    effective_state_dir(&cfg, Kind::Manager, os, instance_state(os)),
                    instance_state(os),
                    "{os:?} {cfg:?}"
                );
            }
        }
    }

    /// A configured StateDir wins on every OS and backend; elsewhere
    /// (macOS, any direct launch) an unset one is the user's default
    /// (`slot_state::state_dir`, `<data root>/state`).
    #[test]
    fn a_configured_state_dir_wins_and_elsewhere_the_user_default_stays() {
        let set = ServerConfig {
            state_dir: Some(r"E:\llama-state".into()),
            ..ServerConfig::default()
        };
        for kind in [Kind::Manager, Kind::Direct] {
            for os in [Os::Windows, Os::Linux, Os::MacOs] {
                assert_eq!(
                    effective_state_dir(&set, kind, os, instance_state(os)),
                    Path::new(r"E:\llama-state"),
                    "{kind:?} {os:?}"
                );
            }
        }
        for (kind, os) in [
            (Kind::Manager, Os::MacOs),
            (Kind::Direct, Os::Linux),
            (Kind::Direct, Os::MacOs),
            (Kind::Direct, Os::Windows),
        ] {
            // The user's default is `<data root>/state`; the data root is
            // not compared, since an isolated phase redirects it in a child of
            // its own while this unit test runs on its own thread.
            for cfg in unset_state_configs() {
                let got = effective_state_dir(&cfg, kind, os, instance_state(os));
                assert_ne!(got, instance_state(os), "{kind:?} {os:?} {cfg:?}");
                assert!(
                    got.ends_with("state") && got.is_absolute(),
                    "{kind:?} {os:?} {cfg:?}: {}",
                    got.display()
                );
            }
        }
    }

    /// The body of the top-level `pub fn <name>(` in `code` (test functions
    /// are indented, so a line-start match is the production one).
    fn fn_body(code: &str, name: &str) -> String {
        let start = code
            .find(&format!("\npub fn {name}("))
            .unwrap_or_else(|| panic!("fn {name}"));
        let rest = &code[start..];
        rest[..rest.find("\n}\n").expect("end of fn")].to_string()
    }

    /// A `Manager` backend whose `ModelsDir()` answers `answer`, and the log
    /// of the calls it was asked (the `models_dir` entries).
    fn manager_asked(
        answer: Result<String, pai_core::client::ClientError>,
    ) -> (
        crate::server_control::Backend,
        crate::server_control::fake::Log,
    ) {
        let log = crate::server_control::fake::log();
        let mut client = crate::server_control::fake::FakeClient::new(
            &log,
            pai_core::client::InstanceState::Inactive,
        );
        client.models_dir = answer;
        (crate::server_control::fake::backend(client), log)
    }

    /// How many times the fake's `ModelsDir()` was asked.
    fn models_dir_asked(log: &crate::server_control::fake::Log) -> usize {
        log.lock()
            .unwrap()
            .iter()
            .filter(|e| e.starts_with("models_dir "))
            .count()
    }

    /// F3a 1 (red): a folder the manager names is the folder, ahead of a
    /// configured ModelsDir of the profile.
    #[test]
    fn f3a1_the_managers_answer_wins_over_a_configured_profile() {
        assert_eq!(
            effective_models_dir(
                &set_config(),
                Kind::Manager,
                Os::Linux,
                instance_models(),
                "/x"
            ),
            "/x"
        );
    }

    /// F5: an empty answer falls through to the instance folder, never to the
    /// profile's own key.
    #[test]
    fn f5_an_empty_answer_falls_through_to_the_instance_folder() {
        assert_eq!(
            effective_models_dir(
                &set_config(),
                Kind::Manager,
                Os::Linux,
                instance_models(),
                ""
            ),
            instance_models().to_string_lossy()
        );
    }

    /// F3a 1 (day-one guard): `Direct` (macOS) never asks the manager: it has
    /// no client to ask, so the folder is the profile's, as before. The
    /// "never asks" half is a fact of the variant, not a count.
    #[test]
    fn f3a1_direct_never_asks_the_manager() {
        assert_eq!(
            models_dir_from(
                &set_config(),
                &crate::server_control::Backend::Direct,
                Os::Linux,
                instance_models(),
            )
            .expect("Direct answers"),
            r"E:\models"
        );
    }

    /// F3a 1 (red): on a `Manager` backend the folder is the one `ModelsDir()`
    /// answers, ahead of the profile's.
    #[test]
    fn f3a1_a_manager_answer_is_the_folder() {
        let (b, _log) = manager_asked(Ok("/x".into()));
        assert_eq!(
            models_dir_from(&set_config(), &b, Os::Linux, instance_models()).expect("answered"),
            "/x"
        );
    }

    /// F3a 1 (red): the manager is asked exactly once for the folder.
    #[test]
    fn f3a1_the_manager_is_asked_once_for_the_folder() {
        let (b, log) = manager_asked(Ok("/x".into()));
        let _ = models_dir_from(&set_config(), &b, Os::Linux, instance_models());
        assert_eq!(models_dir_asked(&log), 1);
    }

    /// F3a 1 (red): a failed `ModelsDir()` call is an error, not the
    /// profile's folder: a command that writes must not guess one.
    #[test]
    fn f3a1_a_failed_answer_is_an_error() {
        let (b, _log) = manager_asked(Err(pai_core::client::ClientError::NotAuthorized));
        assert!(
            models_dir_from(&set_config(), &b, Os::Linux, instance_models()).is_err(),
            "a failed ModelsDir() call must end the caller, not answer a folder"
        );
    }

    /// F5: the display read answers, no error, when the manager's call fails:
    /// the default folder. It only shows and scans; the prune, delete and
    /// download paths use `models_dir_from`, which ends on the call's error.
    #[test]
    fn f3a1_the_display_read_keeps_the_rule_when_the_call_fails() {
        let log = crate::server_control::fake::log();
        let mut client = crate::server_control::fake::FakeClient::new(
            &log,
            pai_core::client::InstanceState::Inactive,
        )
        .with_file(
            "server@default.ini",
            "[Server]\nModelsDir = /profile/models\n",
        );
        client.models_dir = Err(pai_core::client::ClientError::NotAuthorized);
        let got = crate::server_control::fake::scoped(
            crate::server_control::fake::backend(client),
            models_dir,
        );
        assert_eq!(got, crate::paths::default_models_dir().to_string_lossy());
    }

    /// F3a 1 (red): the display read shows the folder the manager names.
    #[test]
    fn f3a1_the_display_read_shows_the_managers_answer() {
        let log = crate::server_control::fake::log();
        let mut client = crate::server_control::fake::FakeClient::new(
            &log,
            pai_core::client::InstanceState::Inactive,
        )
        .with_file(
            "server@default.ini",
            "[Server]\nModelsDir = /profile/models\n",
        );
        client.models_dir = Ok("/x".into());
        let got = crate::server_control::fake::scoped(
            crate::server_control::fake::backend(client),
            models_dir,
        );
        assert_eq!(got, "/x");
    }

    /// `models_dir()` resolves for the real backend and OS through the pure
    /// rule above. The Windows branch only type-checks on Linux, hence a
    /// check on the text.
    #[test]
    fn models_dir_resolves_for_the_backend_and_os() {
        let body = fn_body(include_str!("server_cfg.rs"), "models_dir");
        for want in ["models_dir_from(", "Os::current()", "default_models_dir()"] {
            assert!(body.contains(want), "models_dir has no {want}:\n{body}");
        }
    }

    /// The two places that seed ModelsDir (a Hugging Face download's model profile
    /// and the first model profile save) ask `seeds_models_dir` for the real
    /// backend and OS, instead of seeding whenever it is unset.
    #[test]
    fn model_profile_saves_seed_models_dir_through_the_rule() {
        for (file, code) in [
            (
                "hf.rs save_model_profile",
                fn_body(include_str!("hf.rs"), "save_model_profile"),
            ),
            (
                "model_profiles.rs save",
                fn_body(include_str!("model_profiles.rs"), "save"),
            ),
        ] {
            for want in ["seeds_models_dir(", "Os::current()"] {
                assert!(code.contains(want), "{file} has no {want}:\n{code}");
            }
            assert!(
                !code.contains(concat!("models_dir", ".is_none()")),
                "{file} still seeds whenever ModelsDir is unset:\n{code}"
            );
        }
    }
}
