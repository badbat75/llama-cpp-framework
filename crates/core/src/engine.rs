//! The engines the manager serves (`ARCHITECTURE.md`, "Strata as the second engine", (1)).

/// One engine of the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    LlamaCpp,
    Strata,
}

impl Engine {
    /// The name as files and the wire write it.
    pub const fn name(self) -> &'static str {
        match self {
            Engine::LlamaCpp => "llama.cpp",
            Engine::Strata => "strata",
        }
    }

    /// The service unit of instance `id` of this engine.
    pub fn unit(self, id: &str) -> String {
        format!("{}@{id}.service", self.name())
    }

    /// The system service of instance `id` as this OS names it.
    pub fn service(self, id: &str) -> String {
        if cfg!(windows) {
            format!("{}{id}", self.windows_service_prefix())
        } else {
            format!("{}@{id}", self.name())
        }
    }

    /// The SCM name of every instance's service on Windows, before the id.
    pub const fn windows_service_prefix(self) -> &'static str {
        match self {
            Engine::LlamaCpp => "llama.cpp_",
            Engine::Strata => "strata_",
        }
    }

    /// The engine's package name, which names its version file (`versions/<package>`).
    pub const fn package(self) -> &'static str {
        self.name()
    }

    /// The engine a name names; `None` for any other name.
    pub fn from_name(name: &str) -> Option<Engine> {
        match name {
            "llama.cpp" => Some(Engine::LlamaCpp),
            "strata" => Some(Engine::Strata),
            _ => None,
        }
    }
}

/// The engine instance `id` runs (S7b, `ARCHITECTURE.md`, "Strata as the second engine"): the
/// engine whose record (`instances.ini` in its folder) holds a section of that id, llama.cpp's
/// first on a clash as [`pool_engine`] decides it, llama.cpp otherwise. A record that cannot be
/// read is an error, never llama.cpp's.
pub fn instance_engine(id: &str) -> std::io::Result<Engine> {
    instance_engine_in(&crate::paths::engine_config_dir_of, id)
}

/// As [`instance_engine`], reading both records from the folders `dir_of` names.
pub fn instance_engine_in(
    dir_of: &dyn Fn(Engine) -> std::path::PathBuf,
    id: &str,
) -> std::io::Result<Engine> {
    pool_engine("instances.ini", id, dir_of)
}

/// The text of `file` in `engine`'s config folder: empty when the file is missing, an error for
/// any other read failure.
fn pool_text(dir: &std::path::Path, file: &str) -> std::io::Result<String> {
    match std::fs::read_to_string(dir.join(file)) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// Whether `engine`'s pool `file` holds a section of `id`, in any letter case.
fn pool_holds(dir: &std::path::Path, file: &str, id: &str) -> std::io::Result<bool> {
    let text = pool_text(dir, file)?;
    Ok(crate::ini::parse_sections(&text)
        .iter()
        .any(|section| section.id.eq_ignore_ascii_case(id)))
}

/// The engine whose pool `file` holds `id`: llama.cpp's when its own pool holds it (a clash
/// goes to llama.cpp), else Strata's when that holds it, else llama.cpp's.
fn pool_engine(
    file: &str,
    id: &str,
    dir_of: &dyn Fn(Engine) -> std::path::PathBuf,
) -> std::io::Result<Engine> {
    if pool_holds(&dir_of(Engine::LlamaCpp), file, id)? {
        return Ok(Engine::LlamaCpp);
    }
    Ok(if pool_holds(&dir_of(Engine::Strata), file, id)? {
        Engine::Strata
    } else {
        Engine::LlamaCpp
    })
}

/// The engine model profile `id` belongs to (S7m1): read from the two `models.ini` pools.
pub fn model_profile_engine(id: &str) -> std::io::Result<Engine> {
    model_profile_engine_in(&crate::paths::engine_config_dir_of, id)
}

/// As [`model_profile_engine`], reading both pools from the folders `dir_of` names.
pub fn model_profile_engine_in(
    dir_of: &dyn Fn(Engine) -> std::path::PathBuf,
    id: &str,
) -> std::io::Result<Engine> {
    pool_engine("models.ini", id, dir_of)
}

/// The engine instance profile `id` belongs to (S7m1): read from the two `instance-profiles.ini`
/// pools.
pub fn instance_profile_engine(id: &str) -> std::io::Result<Engine> {
    pool_engine(
        "instance-profiles.ini",
        id,
        &crate::paths::engine_config_dir_of,
    )
}

/// Whether `arch` is in the installed llama.cpp's architecture list (LA2): one name
/// per line. `None` when the list holds no name.
pub fn architecture_known(list_text: &str, arch: &str) -> Option<bool> {
    let names: Vec<&str> = list_text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    // A list with no name, a NUL or a name of several words is no list.
    if names.is_empty()
        || names
            .iter()
            .any(|n| n.contains('\0') || n.contains(char::is_whitespace))
    {
        return None;
    }
    Some(names.contains(&arch.trim()))
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
