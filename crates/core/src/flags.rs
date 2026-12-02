//! How a model profile's flag reads, as llama-server reads it (`common/arg.cpp`
//! `common_arg_utils::is_truthy` / `is_falsey`, `common/preset.cpp`): the values
//! are trimmed of spaces and tabs, and compared in their exact spelling.

/// The value as llama-server's INI grammar keeps it: spaces and tabs trimmed.
fn bare(value: &str) -> &str {
    value.trim_matches(|c| c == ' ' || c == '\t')
}

fn is_falsey(value: &str) -> bool {
    matches!(value, "off" | "disabled" | "false" | "0")
}

fn is_truthy(value: &str) -> bool {
    matches!(value, "on" | "enabled" | "true" | "1")
}

/// A plain flag (`jinja`, `kv-unified`, ...): `false` for exactly the four
/// falsey values, `true` for any other value, blank included.
pub fn flag_on(value: &str) -> bool {
    !is_falsey(bare(value))
}

/// `load-on-startup`: `true` for exactly the four truthy values, `false` for any other.
pub fn load_on_startup_on(value: &str) -> bool {
    is_truthy(bare(value))
}

/// A valued option (`fit`, `flash-attn`): `Some(true)` for the truthy values,
/// `Some(false)` for the falsey ones, `None` for any other value (llama-server
/// refuses `fit`, and takes `flash-attn` as auto).
pub fn valued_on(value: &str) -> Option<bool> {
    let v = bare(value);
    if is_truthy(v) {
        Some(true)
    } else if is_falsey(v) {
        Some(false)
    } else {
        None
    }
}

/// `fit` (`--fit`): `valued_on` of the key, and an absent key (`None`) is
/// llama.cpp's default, on.
pub fn fit_on(value: Option<&str>) -> Option<bool> {
    match value {
        None => Some(true),
        Some(v) => valued_on(v),
    }
}

#[cfg(test)]
#[path = "flags_tests.rs"]
mod tests;
