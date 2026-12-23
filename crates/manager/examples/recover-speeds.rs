//! SH9 (ARCHITECTURE.md, "The history of the engines' speeds, and the live
//! charts", (9)): a one-time program that puts the past answers of the
//! journals into the observer's store. Run once, removed in a later commit.
//! A developer's tool that never ships: its texts are literals.

#[cfg(target_os = "linux")]
#[path = "recover-speeds/program.rs"]
mod program;
#[cfg(target_os = "linux")]
pub use program::{run, Lines};

#[cfg(all(test, target_os = "linux"))]
#[path = "recover-speeds/tests.rs"]
mod tests;

#[cfg(target_os = "linux")]
fn main() {
    program::main();
}

#[cfg(not(target_os = "linux"))]
fn main() {}
