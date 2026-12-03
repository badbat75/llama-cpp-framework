//! The models folder's layout and the path rules the other modules share: the
//! subfolder each file kind lives in (`Category::subdir`), the multi-shard suffix
//! the GGUF reader splits (`split_shard_suffix`) and the path comparison
//! (`paths_eq`).

#[derive(Copy, Clone, Debug)]
pub enum Category {
    Model,
    Mmproj,
    /// Draft / Multi-Token Prediction head GGUFs (scanned from `mtps\`).
    Mtp,
    /// DFlash block-diffusion drafter GGUFs (scanned from `dflashs\`).
    Dflash,
}

impl Category {
    pub fn subdir(self) -> &'static str {
        match self {
            Category::Model => "models",
            Category::Mmproj => "mmprojs",
            Category::Mtp => "mtps",
            Category::Dflash => "dflashs",
        }
    }
}

/// Split a `-NNNNN-of-NNNNN` multi-shard suffix off a file stem.
/// Returns `(base, shard_counter)`, e.g. `("model", "00002")`.
pub(crate) use pai_core::gguf_shape::split_shard_suffix;

/// Two model profile paths name the same file: separators and ASCII case folded.
/// Shared with `linked_files`'s in-use check, where folding errs toward "in use".
pub(crate) fn paths_eq(a: &str, b: &str) -> bool {
    fn norm(s: &str) -> String {
        s.trim().replace('\\', "/").to_ascii_lowercase()
    }
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The shard suffix the GGUF reader and the model profiles split on: only
    // exactly-5-digit `-NNNNN-of-NNNNN` suffixes count.

    #[test]
    fn split_shard_suffix_accepts_5digit_counters_only() {
        assert_eq!(
            split_shard_suffix("model-00002-of-00003"),
            Some(("model", "00002"))
        );
        assert_eq!(split_shard_suffix("model-2-of-3"), None);
        assert_eq!(split_shard_suffix("model-000002-of-000003"), None);
        assert_eq!(split_shard_suffix("model"), None);
    }
}
