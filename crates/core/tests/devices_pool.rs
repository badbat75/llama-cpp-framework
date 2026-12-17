//! The physical pool behind a device probe (`devices::gpu_pool`, `pool_usable`):
//! one line per card, no integrated GPU, whatever the backends print. The probe
//! text is a verbatim `llama-server --list-devices` of a Linux node with two
//! R9700s and a Ryzen APU, where Vulkan names a card with its driver tag and an
//! APU's Vulkan device by its CPU.
//!
//! Pure: the text is parsed, nothing runs and no data root is touched.

use pai_core::devices::{gpu_pool, is_integrated, parse, pool_usable, Gpu};
use pai_core::gguf_shape::{GPU_RESERVE, MIB};

/// The node's probe, verbatim: a Ryzen APU (Vulkan0 and ROCm2), two R9700s seen
/// by ROCm and by Vulkan (Vulkan1 and Vulkan2 carry the `(RADV GFX1201)` tag).
const NODE_PROBE: &str = r"WARNING: radv is not a conformant Vulkan implementation, testing use only.
Available devices:
  ROCm0: AMD Radeon AI PRO R9700 (32624 MiB, 2176 MiB free)
  ROCm1: AMD Radeon AI PRO R9700 (32624 MiB, 1536 MiB free)
  ROCm2: AMD Radeon Graphics (58593 MiB, 58020 MiB free)
  Vulkan0: AMD Ryzen 9 9900X 12-Core Processor (RADV RAPHAEL_MENDOCINO) (57048 MiB, 56762 MiB free)
  Vulkan1: AMD Radeon AI Pro R9700 (RADV GFX1201) (32624 MiB, 2033 MiB free)
  Vulkan2: AMD Radeon AI Pro R9700 (RADV GFX1201) (32624 MiB, 1450 MiB free)
";

/// Two identical R9700s seen by both backends, with an iGPU (Vulkan0) whose
/// name is the plain `AMD Radeon(TM) Graphics`.
const TWIN_PROBE: &str = r"Available devices:
  Vulkan0: AMD Radeon(TM) Graphics (48754 MiB, 31913 MiB free)
  Vulkan1: AMD Radeon AI PRO R9700 (32624 MiB, 32000 MiB free)
  Vulkan2: AMD Radeon AI PRO R9700 (32624 MiB, 32000 MiB free)
  ROCm0: AMD Radeon AI PRO R9700 (32624 MiB, 32000 MiB free)
  ROCm1: AMD Radeon AI PRO R9700 (32624 MiB, 32000 MiB free)
";

/// The usable memory of one R9700 as the estimate counts it.
fn r9700_usable() -> u64 {
    32624 * MIB - GPU_RESERVE
}

#[test]
fn the_node_probe_counts_the_two_r9700_once_and_no_igpu() {
    // Five cards today: ROCm0, ROCm1, Vulkan1, Vulkan2 (the Vulkan name carries
    // the RADV tag, so it does not join the ROCm name) and the Ryzen iGPU.
    let gpus = gpu_pool(&parse(NODE_PROBE));
    let ids: Vec<&str> = gpus.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, ["ROCm0", "ROCm1"], "{gpus:?}");
    assert!(gpus.iter().all(|g| g.total_mib == 32624), "{gpus:?}");
    assert_eq!(pool_usable(&gpus), 2 * r9700_usable());
}

#[test]
fn a_ryzen_apu_named_by_its_cpu_is_integrated() {
    // The Vulkan device of an APU takes the CPU's model name, so the name
    // rule must know a Ryzen; a discrete card never carries one.
    assert!(is_integrated(
        "AMD Ryzen 9 9900X 12-Core Processor (RADV RAPHAEL_MENDOCINO)"
    ));
    assert!(!is_integrated("AMD Radeon AI PRO R9700"));
    assert!(!is_integrated("AMD Radeon AI Pro R9700 (RADV GFX1201)"));
    assert!(!is_integrated("NVIDIA GeForce RTX 4070 SUPER"));
}

#[test]
fn identical_cards_on_two_backends_count_once_without_the_igpu() {
    let gpus = gpu_pool(&parse(TWIN_PROBE));
    let ids: Vec<&str> = gpus.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, ["ROCm0", "ROCm1"], "{gpus:?}");
    assert_eq!(pool_usable(&gpus), 2 * r9700_usable());
}

#[test]
fn a_single_backend_list_is_unchanged() {
    // Guard: two cards on one backend stay two, in the probe's order.
    let gpus = gpu_pool(&parse(
        "Available devices:\n  ROCm0: AMD Radeon AI PRO R9700 (32624 MiB, 32000 MiB free)\n  \
         ROCm1: AMD Radeon AI PRO R9700 (32624 MiB, 32000 MiB free)\n",
    ));
    assert_ids(&gpus, &["ROCm0", "ROCm1"]);
    assert_eq!(pool_usable(&gpus), 2 * r9700_usable());
}

#[test]
fn a_glued_tag_is_part_of_the_name_so_two_names_stay_two_cards() {
    // "(TM)" is glued to the word, not a driver tag: the two names differ, so
    // the cards stay two. A split on the last "(" would merge them into one.
    let gpus = gpu_pool(&parse(
        "Available devices:\n  ROCm0: AMD Radeon(TM) (32624 MiB, 32000 MiB free)\n  \
         Vulkan0: AMD Radeon (32624 MiB, 32000 MiB free)\n",
    ));
    assert_ids(&gpus, &["ROCm0", "Vulkan0"]);
}

fn assert_ids(gpus: &[Gpu], ids: &[&str]) {
    let got: Vec<&str> = gpus.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(got, ids, "{gpus:?}");
}
