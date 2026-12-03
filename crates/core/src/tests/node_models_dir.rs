//! F1b: the node's models folder in an instance's launch (`manager.ini`'s
//! `[Node] ModelsDir`, over the server profile's `ModelsDir`). Each phase runs
//! through `isolated` (`tests/mod.rs`), under a data root of its own.

use crate::launch::{instance_command, launch_command};
use crate::paths::{self, redirect_for_tests};
use crate::server_cfg::ServerConfig;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// The llama-server path of the instance: the command never runs, so it need
/// not exist.
fn llama_server(dir: &Path) -> PathBuf {
    dir.join("bin").join(paths::binary_name("llama-server"))
}

/// The `LLAMA_CACHE` the launch exports, if any.
fn llama_cache(cmd: &std::process::Command) -> Option<OsString> {
    cmd.get_envs()
        .find(|(key, _)| *key == OsStr::new("LLAMA_CACHE"))
        .and_then(|(_, value)| value.map(|v| v.to_owned()))
}

/// Writes the instance `default`'s files: its record, its server profile with
/// `ModelsDir = <profile_dir>` when given (no line otherwise), and one model
/// profile, so the launch has a model to name.
fn seed_instance(profile_dir: Option<&Path>) {
    let engine = paths::engine_config_dir();
    std::fs::create_dir_all(&engine).expect("engine config dir");
    std::fs::write(
        engine.join("instances.ini"),
        "[default]\nServerProfile = default\n",
    )
    .expect("instances.ini");
    let server = match profile_dir {
        Some(dir) => format!("[Server]\nModelsDir = {}\n", dir.display()),
        None => "[Server]\nPort = 8080\n".to_string(),
    };
    std::fs::write(engine.join("server@default.ini"), server).expect("server@default.ini");
    std::fs::write(
        engine.join("models@default.ini"),
        "[model]\nmodel = /m/x.gguf\n",
    )
    .expect("models@default.ini");
}

/// Writes `system_config_dir()/manager.ini` with `text`, or removes it when
/// `text` is `None`. The file's place is the one `paths::manager_ini` names.
fn set_manager_ini(text: Option<&str>) {
    let path = paths::system_config_dir().join("manager.ini");
    match text {
        Some(text) => {
            std::fs::create_dir_all(path.parent().expect("system config dir"))
                .expect("system config dir");
            std::fs::write(&path, text).expect("manager.ini");
        }
        None => match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("remove manager.ini: {e}"),
        },
    }
}

/// The `LLAMA_CACHE` of the instance `default`'s launch.
fn launch_cache(dir: &Path) -> Option<OsString> {
    let cmd = instance_command("default", &llama_server(dir)).expect("the instance launches");
    llama_cache(&cmd)
}

/// F1b item 2: `paths::manager_ini()` is `manager.ini` in the system config
/// directory, not in the user's tree.
pub(crate) fn manager_ini_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    redirect_for_tests(dir.path());
    assert_eq!(
        paths::manager_ini(),
        paths::system_config_dir().join("manager.ini"),
        "manager.ini is in the system config dir"
    );
    assert_ne!(
        paths::manager_ini(),
        paths::config_dir().join("manager.ini"),
        "not in the user's tree"
    );
}

/// F1b item 3: with `[Node] ModelsDir = /x` and the profile's `ModelsDir = /y`,
/// the instance's `LLAMA_CACHE` is `/x`.
pub(crate) fn instance_setting_over_profile_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    redirect_for_tests(dir.path());
    let x = dir.path().join("x");
    let y = dir.path().join("y");
    seed_instance(Some(&y));
    set_manager_ini(Some(&format!("[Node]\nModelsDir = {}\n", x.display())));
    assert_eq!(
        launch_cache(dir.path()),
        Some(x.clone().into_os_string()),
        "the node setting wins over the profile's folder"
    );
}

/// F1b item 6: a refused `[Node] ModelsDir` gives the default folder, not the
/// profile's `ModelsDir` (`/y`, which the refusal must not fall through to).
pub(crate) fn instance_setting_refused_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    redirect_for_tests(dir.path());
    let y = dir.path().join("y");
    let default = paths::default_models_dir();
    assert_ne!(default, y, "the profile's folder is not the default");
    seed_instance(Some(&y));
    set_manager_ini(Some("[Node]\nModelsDir = models\n"));
    assert_eq!(
        launch_cache(dir.path()),
        Some(default.into_os_string()),
        "a refused value gives paths::default_models_dir()"
    );
}

/// F1b items 4, 5 and 7, the rule's fallbacks and `launch_command`:
/// - 4: no `manager.ini`, or one without the key, gives the default folder
///   (F5: the profile's `/y` is not used under the manager);
/// - 5: neither the file nor the profile's key gives the default folder;
/// - 7: `launch_command` (what macOS's Direct uses) never reads `manager.ini`:
///   the setting `/x` present and the profile's `/y` give `/y`.
pub(crate) fn instance_without_setting_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    redirect_for_tests(dir.path());
    let x = dir.path().join("x");
    let y = dir.path().join("y");

    // 4a: no manager.ini at all.
    seed_instance(Some(&y));
    set_manager_ini(None);
    assert_eq!(
        launch_cache(dir.path()),
        Some(paths::default_models_dir().into_os_string()),
        "no manager.ini: the default folder"
    );

    // 4b: a manager.ini with no ModelsDir key.
    set_manager_ini(Some("[Node]\nNodeName = edge\n"));
    assert_eq!(
        launch_cache(dir.path()),
        Some(paths::default_models_dir().into_os_string()),
        "manager.ini without the key: the default folder"
    );

    // 5: no manager.ini and a profile with no ModelsDir line.
    seed_instance(None);
    set_manager_ini(None);
    assert_eq!(
        launch_cache(dir.path()),
        Some(paths::default_models_dir().into_os_string()),
        "neither the setting nor the profile's key: the default folder"
    );

    // 7: launch_command reads no manager.ini.
    set_manager_ini(Some(&format!("[Node]\nModelsDir = {}\n", x.display())));
    let cfg = ServerConfig {
        models_dir: Some(y.display().to_string()),
        ..ServerConfig::default()
    };
    let cmd = launch_command(
        &llama_server(dir.path()),
        &cfg,
        &dir.path().join("models.ini"),
    );
    assert_eq!(
        llama_cache(&cmd),
        Some(y.into_os_string()),
        "launch_command takes the profile's folder, never manager.ini"
    );
}
