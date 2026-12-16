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

/// The engine instance `id` runs (S7b, `ARCHITECTURE.md`, "Strata as the second engine"):
/// Strata when Strata's record (`engine_config_dir_of(Strata)/instances.ini`) holds a section of
/// that id, llama.cpp otherwise. A record that cannot be read is an error, never llama.cpp's.
pub fn instance_engine(id: &str) -> std::io::Result<Engine> {
    let record = crate::paths::engine_config_dir_of(Engine::Strata).join("instances.ini");
    let text = match std::fs::read_to_string(&record) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let held = crate::ini::parse_sections(&text)
        .iter()
        .any(|section| section.id == id);
    Ok(if held {
        Engine::Strata
    } else {
        Engine::LlamaCpp
    })
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
