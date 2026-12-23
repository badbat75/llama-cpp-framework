//! S8c (`ARCHITECTURE.md`, "Import of a `strata.conf`", (9)): `pai strata import <conf>`, the logic.
//! The conf and its run config are read and never written; the map and its checks are
//! `pai_core::strata_import` and `strata_cfg`, judged before any write; the objects are made through the
//! manager's verbs in decision 7's order, and a failure undoes the ones made, last first.

use pai_core::checks::Refusal;
use pai_core::client::ClientError;
use pai_core::ini;
use pai_core::strata_cfg;
use pai_core::strata_import::{self, Imported, Reason};
use pai_core::strata_prepare::RUN_CONFIG_CAP;
use pai_core::strings;
use std::fmt::Display;
use std::io::Read;
use std::path::Path;

use crate::server_control::{self, Backend};

/// The conf's size cap (`ARCHITECTURE.md`, (9)): a bigger conf is refused unread.
const CONF_CAP: usize = 64 * 1024;
/// The engine every object of the import is made for.
const ENGINE: &str = "strata";

/// Imports the conf at `conf`: `Ok` with the lines to print, `Err` with the lines of a refusal.
pub fn import(conf: &Path) -> Result<Vec<String>, Vec<String>> {
    let imported = prepare(conf)?;
    let backend = server_control::backend();
    let folder = backend.models_dir().map_err(|e| vec![e.text()])?;
    let mut undo = Vec::new();
    match make(backend, &imported, &mut undo) {
        Ok(made) => Ok(report(&imported, &made, &folder)),
        Err(cause) => Err(roll_back(backend, cause, &undo)),
    }
}

/// The objects the import made, with the ids the manager drew.
struct Made {
    server: String,
    model: String,
    profile: String,
    instance: String,
    port: u16,
}

/// An object the import made, which a failure after it undoes.
enum Undo {
    Server(String),
    Model(String),
    Profile(String),
}

impl Undo {
    fn id(&self) -> &str {
        match self {
            Undo::Server(id) | Undo::Model(id) | Undo::Profile(id) => id,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Undo::Server(_) => "strata-import-kind-server",
            Undo::Model(_) => "strata-import-kind-model",
            Undo::Profile(_) => "strata-import-kind-profile",
        }
    }

    fn run(&self, backend: &Backend) -> Result<(), ClientError> {
        match self {
            Undo::Server(id) => backend.delete_server_profile(ENGINE, id),
            Undo::Model(id) => backend.delete_model_profile(id).map(|_| ()),
            Undo::Profile(id) => backend.delete_instance_profile(id),
        }
    }
}

/// The refusal of `key` with its values, as the one line it prints.
fn refused(key: &'static str, values: &[&dyn Display]) -> Vec<String> {
    vec![Refusal {
        key,
        values: values.iter().map(|v| v.to_string()).collect(),
    }
    .text()]
}

/// Reads the conf and its run config and maps them: every check that needs no manager runs here, so a
/// refusal writes nothing.
fn prepare(conf: &Path) -> Result<Imported, Vec<String>> {
    let conf_text = match read_capped(conf, CONF_CAP) {
        Ok(Some(text)) => text,
        _ => return Err(refused("strata-import-read", &[&conf.display()])),
    };
    let profile = strata_import::profile_of(&conf_text).map_err(|e| vec![e.text()])?;
    let run_path = Path::new(&profile);
    if !run_path.is_absolute() || !run_path.is_file() {
        return Err(refused("strata-import-profile", &[&profile]));
    }
    let run_text = match read_capped(run_path, RUN_CONFIG_CAP) {
        Ok(Some(text)) => text,
        Ok(None) => return Err(refused("strata-run-config-bad", &[])),
        Err(_) => return Err(refused("strata-import-read", &[&profile])),
    };
    let imported = strata_import::import(&conf_text, &run_text).map_err(|e| vec![e.text()])?;
    judge(&imported).map_err(|e| vec![e.text()])?;
    Ok(imported)
}

/// The text of the file at `path`, read at most `cap` bytes: `None` when it is longer.
fn read_capped(path: &Path, cap: usize) -> std::io::Result<Option<String>> {
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(cap as u64 + 1)
        .read_to_string(&mut text)?;
    Ok((text.len() <= cap).then_some(text))
}

/// S5's checks on what the import maps: the server values, the model and the Shadow keys and values.
fn judge(imported: &Imported) -> Result<(), Refusal> {
    // The backend is the manager's to judge: it checks the installed packages, which this process does not read.
    let mut server_text = String::from("[Server]\n");
    for (key, value) in &imported.server {
        server_text += &format!("{key} = {value}\n");
    }
    strata_cfg::server_values(&server_text)?;
    for (key, value) in &imported.model {
        strata_cfg::check_model_key(key)?;
        strata_cfg::check_model_value(key, value)?;
    }
    strata_cfg::check_model_profile(&imported.model)?;
    strata_cfg::entry_values(&imported.shadow)?;
    strata_cfg::check_changed_whole_numbers(&imported.shadow, &Default::default())
}

/// The objects of the import, made in decision 7's order. Each is pushed on `undo` as soon as it exists,
/// so a failure undoes exactly what was made.
fn make(backend: &Backend, imported: &Imported, undo: &mut Vec<Undo>) -> Result<Made, ClientError> {
    let name = imported.name.as_str();
    let server = backend.create_server_profile_named(ENGINE, name, "")?;
    undo.push(Undo::Server(server.clone()));
    let file = format!("strata/server@{server}.ini");
    let (current, withheld) = backend
        .read_file(&file)?
        .map_or((String::new(), false), |f| (f.text, f.withheld));
    if withheld {
        return Err(ClientError::Invalid(Refusal {
            key: "strata-import-withheld",
            values: vec![file.clone()],
        }));
    }
    let text = imported
        .server
        .iter()
        .fold(current.clone(), |text, (key, value)| {
            ini::text::set_key(&text, "Server", key, value)
        });
    backend.write_file_if(&file, &text, &current)?;
    let model_values: Vec<(String, String)> = imported.model.clone().into_iter().collect();
    let model = backend.create_model_profile_in_engine(ENGINE, name, "", &model_values)?;
    undo.push(Undo::Model(model.clone()));
    let profile = backend.create_instance_profile_named(name, &server, "")?;
    undo.push(Undo::Profile(profile.clone()));
    let (shadow, _) = backend.add_instance_profile_shadow(&profile, &model, name, "", "")?;
    let revision = backend.instance_profile_detail(&profile)?.revision;
    let shadow_values: Vec<(String, String)> = imported.shadow.clone().into_iter().collect();
    backend.set_instance_profile_model(&profile, &shadow, &shadow_values, &revision)?;
    let (instance, port) = backend.create_instance(ENGINE, &profile, name, "", 0)?;
    Ok(Made {
        server,
        model,
        profile,
        instance,
        port,
    })
}

/// Undoes the objects made, last first. The first undo that fails stops the rest: the output names every
/// object still in the manager.
fn roll_back(backend: &Backend, cause: ClientError, undo: &[Undo]) -> Vec<String> {
    let mut lines = vec![cause.text()];
    for (at, step) in undo.iter().enumerate().rev() {
        if let Err(error) = step.run(backend) {
            lines.push(strings::fill("strata-import-undo-failed", &[&error.text()]));
            for left in &undo[..=at] {
                lines.push(strings::fill(
                    "strata-import-left",
                    &[&strings::t(left.kind()), &left.id()],
                ));
            }
            return lines;
        }
    }
    lines.push(strings::t("strata-import-undone"));
    lines
}

/// The lines of a successful import: the objects made, the instance, each key not carried, and each file
/// the profile names outside the models folder.
fn report(imported: &Imported, made: &Made, folder: &str) -> Vec<String> {
    let mut lines = vec![
        strings::fill(
            "strata-import-made",
            &[
                &strings::t("strata-import-kind-server"),
                &imported.name,
                &made.server,
            ],
        ),
        strings::fill(
            "strata-import-made",
            &[
                &strings::t("strata-import-kind-model"),
                &imported.name,
                &made.model,
            ],
        ),
        strings::fill(
            "strata-import-made",
            &[
                &strings::t("strata-import-kind-profile"),
                &imported.name,
                &made.profile,
            ],
        ),
        strings::fill("strata-import-instance", &[&made.instance, &made.port]),
    ];
    for (key, reason) in &imported.dropped {
        lines.push(strings::fill(reason_key(*reason), &[key]));
    }
    for value in imported.model.values().chain(imported.shadow.values()) {
        let path = Path::new(value);
        let under_models = !folder.is_empty() && path.starts_with(folder);
        if path.is_absolute() && !under_models {
            lines.push(strings::fill("strata-import-outside", &[value]));
        }
    }
    lines
}

/// The text key of a reason: one per reason word.
fn reason_key(reason: Reason) -> &'static str {
    match reason {
        Reason::ApiKey => "strata-import-dropped-api-key",
        Reason::Address => "strata-import-dropped-address",
        Reason::Log => "strata-import-dropped-log",
        Reason::Derived => "strata-import-dropped-derived",
        Reason::LearntState => "strata-import-dropped-learnt-state",
    }
}

#[cfg(test)]
#[path = "strata_import_tests.rs"]
mod tests;
