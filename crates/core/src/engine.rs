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

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
