//! The models folder's layout and the path rules the other modules share: the
//! subfolder each file kind lives in (`Category::subdir`) and the multi-shard
//! suffix the GGUF reader splits (`split_shard_suffix`).

pub use pai_core::hf_download::Category;

/// Split a `-NNNNN-of-NNNNN` multi-shard suffix off a file stem.
/// Returns `(base, shard_counter)`, e.g. `("model", "00002")`.
pub(crate) use pai_core::gguf_shape::split_shard_suffix;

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
