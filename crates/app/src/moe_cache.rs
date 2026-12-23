//! A `ModelProfile`'s door to the `--moe-cache-mib` floors: the computation is
//! `pai_core::moe_cache`, which the manager's entry save uses too (its module
//! header says what llama.cpp does with the budget).

#[cfg(test)]
use crate::gguf::TensorInfo;
use crate::model_profiles::ModelProfile;
pub use pai_core::moe_cache::{mib, Floor, Keys, Model};

/// The keys of `p` the floor reads.
pub fn keys(p: &ModelProfile) -> Keys {
    Keys {
        device: p.device.clone(),
        split_mode: p.split_mode.clone(),
        tensor_split: p.tensor_split.clone(),
        override_tensor: p.override_tensor.clone(),
        n_gpu_layers: p.n_gpu_layers,
        n_cpu_moe: p.n_cpu_moe,
        no_host: p.no_host,
        repack: p.repack,
    }
}

/// The floor of `p` on `m`; `None` when the model has no experts to cache.
pub fn floor(m: &Model, p: &ModelProfile) -> Option<Floor> {
    pai_core::moe_cache::floor(m, &keys(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    fn t(name: String, bytes: u64) -> TensorInfo {
        TensorInfo { name, bytes }
    }

    /// `n` uniform MoE layers of 128 experts, 1 MiB per expert per tensor over
    /// three tensors (3 MiB per expert), behind one dense leading block.
    fn tensors(n: u32) -> Vec<TensorInfo> {
        let mut out = vec![t("blk.0.ffn_up.weight".into(), 512 * MIB)];
        for il in 1..=n {
            for k in ["ffn_gate_exps", "ffn_up_exps", "ffn_down_exps"] {
                out.push(t(format!("blk.{il}.{k}.weight"), 128 * MIB));
            }
            out.push(t(format!("blk.{il}.ffn_up_shexp.weight"), 64 * MIB));
        }
        out
    }

    fn model(ts: &[TensorInfo], n_layer: u32) -> Model<'_> {
        Model {
            tensors: ts,
            expert_count: 128,
            expert_used: 8,
            n_layer,
        }
    }

    // One GPU, every expert layer in RAM: 8 used + 1 spare = 9 slots of 3 MiB.
    #[test]
    fn one_gpu_floor_is_one_tokens_experts_plus_the_spare_slot() {
        let ts = tensors(8);
        let p = ModelProfile {
            device: "ROCm0".into(),
            n_cpu_moe: Some(99),
            ..Default::default()
        };
        let f = floor(&model(&ts, 9), &p).unwrap();
        assert_eq!(
            f,
            Floor::Split {
                load: 27 * MIB,
                every: 27 * MIB
            }
        );
        assert_eq!(mib(f.load_bytes()), 27);
    }

    // Two GPUs at 3:1, experts of every layer in RAM: GPU1's group gets a
    // quarter of the budget, so the load floor is GPU0's need over 3/4 and every
    // group caches only at GPU1's need over 1/4.
    #[test]
    fn a_pinned_split_gives_a_load_floor_and_an_every_group_floor() {
        let ts = tensors(8);
        let p = ModelProfile {
            device: "ROCm0,ROCm1".into(),
            tensor_split: "3,1".into(),
            n_cpu_moe: Some(99),
            ..Default::default()
        };
        let Some(Floor::Split { load, every }) = floor(&model(&ts, 9), &p) else {
            panic!("expected a split floor");
        };
        assert_eq!(load, (27.0 * MIB as f64 / 0.75).ceil() as u64);
        assert_eq!(every, 27 * MIB * 4);
    }

    // Blank tensor-split over 2+ GPUs: llama.cpp weighs by free VRAM at load,
    // so only the existence floor is known.
    #[test]
    fn a_free_vram_split_only_knows_the_load_floor() {
        let ts = tensors(8);
        let p = ModelProfile {
            device: "ROCm0,ROCm1".into(),
            n_cpu_moe: Some(99),
            ..Default::default()
        };
        assert_eq!(floor(&model(&ts, 9), &p), Some(Floor::Load(27 * MIB)));
    }

    // no-host lets the CPU repack host experts out of the cache, by kernels this
    // cannot see: only the cheapest layer's need is left, and `repack = false`
    // restores the full answer.
    #[test]
    fn no_host_with_repack_falls_back_to_the_cheapest_layer() {
        let ts = tensors(8);
        let p = ModelProfile {
            device: "ROCm0".into(),
            n_cpu_moe: Some(99),
            no_host: true,
            ..Default::default()
        };
        let full = floor(
            &model(&ts, 9),
            &ModelProfile {
                no_host: false,
                ..p.clone()
            },
        )
        .unwrap();
        let repack = floor(&model(&ts, 9), &p).unwrap();
        assert!(matches!(repack, Floor::Repack(_)), "{repack:?}");
        assert_eq!(repack.load_bytes(), full.load_bytes());
        let kept = ModelProfile {
            repack: Some(false),
            ..p
        };
        assert_eq!(floor(&model(&ts, 9), &kept), Some(full));
    }

    // Experts all on the GPU (no n-cpu-moe, no CPU rule), or a GPU rule ahead of
    // the CPU one: nothing is cached and any size loads.
    #[test]
    fn no_host_experts_means_no_floor() {
        let ts = tensors(8);
        let gpu = ModelProfile {
            device: "ROCm0".into(),
            ..Default::default()
        };
        assert_eq!(floor(&model(&ts, 9), &gpu), Some(Floor::NoHostExperts));
        let shadowed = ModelProfile {
            override_tensor: r"exps=ROCm0,\.ffn_(up|down|gate)_exps=CPU".into(),
            ..gpu.clone()
        };
        assert_eq!(floor(&model(&ts, 9), &shadowed), Some(Floor::NoHostExperts));
        let cpu_rule = ModelProfile {
            override_tensor: r"\.ffn_(up|down|gate)_exps=CPU".into(),
            ..gpu
        };
        assert_eq!(
            floor(&model(&ts, 9), &cpu_rule).map(Floor::load_bytes),
            Some(27 * MIB)
        );
    }

    // Only the four `_exps` weights count (not the shared experts, the router or
    // a dense block), and without a known split the floor is the CHEAPEST layer:
    // a fused gate_up layer at 4 MiB per expert loses to a 3 MiB one.
    #[test]
    fn the_unknown_split_floor_is_the_cheapest_layer() {
        let mut ts = tensors(1);
        ts.push(t("blk.2.ffn_gate_up_exps.weight".into(), 256 * MIB));
        ts.push(t("blk.2.ffn_down_exps.weight".into(), 256 * MIB));
        ts.push(t("blk.2.ffn_gate_inp.weight".into(), MIB));
        let p = ModelProfile {
            n_cpu_moe: Some(99),
            ..Default::default()
        };
        assert_eq!(floor(&model(&ts, 3), &p), Some(Floor::Load(27 * MIB)));
    }

    // Two expert layouts on one GPU (an imatrix mix keeping some layers'
    // `ffn_down_exps` at a wider type) share the budget by host bytes. `repack`
    // changes nothing here: with a GPU, host experts never repack.
    #[test]
    fn mixed_layouts_share_the_budget_and_repack_is_inert() {
        let mut ts = tensors(8);
        // Layers 1-4 cost 3.5 MiB per expert: 1792 and 1536 of 3328 MiB of
        // host bytes, 31.5 MiB over 0.538 and 27 over 0.462, both 58.5 MiB,
        // since with four layers each a group's need and share scale alike.
        for il in 1..=4 {
            let name = format!("blk.{il}.ffn_down_exps.weight");
            ts.iter_mut().find(|t| t.name == name).unwrap().bytes = 192 * MIB;
        }
        let p = ModelProfile {
            device: "ROCm0".into(),
            n_cpu_moe: Some(99),
            ..Default::default()
        };
        let f = floor(&model(&ts, 9), &p);
        let Some(Floor::Split { load, every }) = f else {
            panic!("expected a split floor");
        };
        assert_eq!((mib(load), mib(every)), (59, 59));
        for repack in [Some(true), Some(false)] {
            let r = ModelProfile {
                repack,
                ..p.clone()
            };
            assert_eq!(floor(&model(&ts, 9), &r), f);
        }
    }

    // A dense model, or a list without expert tensors, has no floor at all.
    #[test]
    fn a_dense_model_has_no_floor() {
        let ts = tensors(8);
        let m = Model {
            expert_count: 0,
            ..model(&ts, 9)
        };
        assert_eq!(floor(&m, &ModelProfile::default()), None);
        assert_eq!(floor(&model(&ts[..1], 9), &ModelProfile::default()), None);
    }

    // ── The save's check over a header on disk (`check_floor`) ──────────

    /// Eight MoE layers of 3 MiB per expert behind one dense block, the
    /// header saying `block_count` blocks.
    fn floor_file(dir: &std::path::Path, block_count: u32) -> std::path::PathBuf {
        use crate::hf_fit::tests::{gguf, write_sparse, W};
        let ts = tensors(8);
        let named: Vec<(&str, u64)> = ts.iter().map(|t| (t.name.as_str(), t.bytes)).collect();
        let (header, size) = gguf(
            &[
                ("general.architecture", W::Str("qwen3moe")),
                ("qwen3moe.block_count", W::U32(block_count)),
                ("qwen3moe.expert_count", W::U32(128)),
                ("qwen3moe.expert_used_count", W::U32(8)),
            ],
            &named,
        );
        let path = dir.join("moe.gguf");
        write_sparse(&path, &header, size);
        path
    }

    fn checked(value: i32, tensor_split: &str, block_count: u32) -> Result<(), Vec<String>> {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = floor_file(dir.path(), block_count);
        let keys = pai_core::moe_cache::Keys {
            device: "ROCm0,ROCm1".into(),
            tensor_split: tensor_split.into(),
            n_cpu_moe: Some(99),
            ..Default::default()
        };
        pai_core::moe_cache::check_floor(Some(value), &keys, &path).map_err(|r| {
            assert_eq!(r.key, "moe-cache-below-floor");
            r.values
        })
    }

    /// A 3:1 split puts seven layers on GPU0, whose share is 3/4: 36 MiB.
    fn three_to_one(tensor_split: &str) {
        assert_eq!(
            checked(27, tensor_split, 9),
            Err(vec!["27".to_string(), "36".to_string()]),
            "{tensor_split}"
        );
        assert_eq!(checked(36, tensor_split, 9), Ok(()), "{tensor_split}");
    }

    #[test]
    fn the_floor_reads_fractional_split_weights() {
        three_to_one("1.5,0.5");
    }

    #[test]
    fn the_floor_reads_a_slash_separated_split() {
        three_to_one("3/1");
    }

    /// A block count the header's own tensors cannot hold is a header that
    /// cannot be read: it passes, and nothing loops over it. No split is
    /// given, so this test ends whatever the code does with the count.
    #[test]
    fn a_hostile_block_count_counts_as_unreadable() {
        assert_eq!(checked(1, "", 2_000_000_000), Ok(()));
    }
}
