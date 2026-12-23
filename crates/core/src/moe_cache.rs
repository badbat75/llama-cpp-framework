//! The `--moe-cache-mib` floor: the smallest budget a model profile can load with, and
//! the larger one at which every group of layers actually caches. Pure logic
//! but for the header read of [`local_experts`]; every save of the key refuses
//! a value below the first number ([`check_floor`]).
//!
//! ## What llama.cpp does with the budget (`src/llama-moe-cache.cpp`, v0.7.0)
//! Only a layer whose expert tensors (`ffn_{gate_up,gate,up,down}_exps`) ALL sit
//! in host memory, on a layer assigned to a GPU, is cached. Such layers form
//! GROUPS: same device, same expert layout (types, shapes, strides). The budget
//! is split across the devices holding one, by `tensor-split` (or by FREE VRAM
//! when that is blank or all zeros), then within a device by each group's share
//! of its host bytes. A group buys slots at `Σ_t nb[2]·(n_slots + 1)` over its
//! tensors (one spare slot: CUDA MMQ can read past the last expert, padded to
//! the buffer alignment), and one that cannot afford `n_expert_used` slots is
//! skipped with a warning. When EVERY group is skipped the context throws "MoE
//! cache is too small to hold the experts of one token" and the model fails to
//! load.
//!
//! ## Two numbers, because the budget is shared
//! A group's need, divided by the fraction of the budget it receives, is the
//! size at which THAT group caches. The smallest of those over the groups is the
//! LOAD floor (below it every group is skipped), the largest is the size at
//! which every group caches; in between, the groups with the smaller share log
//! "budget is too small" and run uncached. On one GPU with a uniform layout the
//! two coincide. Both ignore the alignment padding (a few hundred bytes per
//! tensor), which the round-up to whole MiB absorbs except at the boundary.
//!
//! ## What this cannot see
//! With 2+ GPUs and no explicit `tensor-split`, llama.cpp weighs the devices by
//! the VRAM free at load and places the layers the same way, so neither the
//! groups nor their shares are knowable here. What is left is a floor no split
//! gets under (a group's share never exceeds the whole budget, and its need is
//! at least that of its cheapest layer): [`Floor::Load`] carries that one alone.
//!
//! ## CPU repack takes no layer out
//! The cache only counts a weight in a HOST buffer
//! (`llama_moe_cache_is_host_weight`), and a repacked expert (`CPU_REPACK`,
//! whose `is_host` is null) is not one. But a CPU override (`n-cpu-moe`, an
//! `exps=CPU` rule) takes the FIRST type of the CPU list that fits, and
//! `make_cpu_buft_list` (`src/llama-model.cpp`) puts the first GPU's pinned
//! host type (`ROCm_Host`, `CUDA_Host`) ahead of the repack types, and that
//! pinned type is host memory to the cache (its `is_host` is the CPU type's,
//! `ggml-cuda.cu`). Only `--no-host` (the model profile's `no-host`) drops it. Without
//! it every host layer counts, whatever `repack` says (the cache needs a GPU
//! anyway). With it, which layers repack depends on the HOST CPU's kernels and
//! each tensor's type, which a header read here cannot settle, so the floor
//! falls back to the cheapest layer's need ([`Floor::Repack`]).
//! The host type is there only when the backend returns one
//! (`ggml_backend_dev_host_buffer_type`): all three the framework builds do
//! (CUDA, HIP, and Vulkan's `ggml_backend_vk_host_buffer_type`, whose
//! `is_host` is the CPU type's too).
//! Seen on Qwen3.8-Flash-Next IQ3_S (IQ4_NL `ffn_down_exps`, an AVX-512 host,
//! v0.7.0; `docs/qwen3.8_flash_next.md` section 3): on ROCm the default and
//! `--no-repack` print the same cache over every layer, and `--no-host` repacks
//! the IQ4_NL experts and leaves only the layers without them; on CUDA and on
//! Vulkan (`Vulkan_Host`) the default caches every layer as well. Those logs are
//! the first place a change of order shows: re-check `make_cpu_buft_list` and each backend's host type on
//! a llama.cpp bump.

use std::collections::BTreeMap;
use std::path::Path;

use regex::Regex;

use crate::checks::{split_weights, Refusal};
use crate::gguf_shape::{read_local_header, shard_set, tensor_bytes, Kv};
use crate::{flags, ini, strings};

/// One tensor of a model: its GGUF name (`blk.12.ffn_up_exps.weight`) and its
/// size in the file, which is what it takes on the device it lands on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TensorInfo {
    pub name: String,
    pub bytes: u64,
}

/// One `<pattern>=<buffer type>` rule. `device` is a buffer-type name, i.e. a
/// device id (`ROCm0`) or `CPU`; empty means a hand-edited INI left the `=<dev>`
/// off, which `validate` refuses at save.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rule {
    pub pattern: String,
    pub device: String,
}

/// Patterns this table once wrote, unanchored, read as the anchored kind they
/// meant (and written back anchored on the next save). Only where the two match
/// the same tensors on every model the old one was offered for:
/// `token_embd\.weight` differs from `^token_embd\.weight` only on a model with
/// per-layer embeddings, where the anchored one is what "Embedding table" means.
const ALIASES: &[(&str, &str)] = &[(r"token_embd\.weight", r"^token_embd\.weight")];

/// `"token_embd\.weight=ROCm0, x=CPU"` → two rules. Tolerant on purpose: a piece
/// with no `=` (only reachable from a hand-edited INI: the table can't produce
/// one) keeps its text as the pattern and an EMPTY device, so the row survives,
/// shows its problem, and can be fixed instead of vanishing on the next save.
pub fn parse_rules(s: &str) -> Vec<Rule> {
    s.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|piece| match piece.split_once('=') {
            Some((pattern, device)) => Rule {
                pattern: unalias(pattern.trim()),
                device: device.trim().to_string(),
            },
            None => Rule {
                pattern: unalias(piece),
                device: String::new(),
            },
        })
        .collect()
}

/// A pattern as the table reads it: an `ALIASES` entry becomes its kind's.
fn unalias(pattern: &str) -> String {
    ALIASES
        .iter()
        .find(|(old, _)| *old == pattern)
        .map_or(pattern, |(_, new)| new)
        .to_string()
}

/// `"ROCm1, CUDA0"` → `["ROCm1", "CUDA0"]`. Blank entries are dropped, so a
/// trailing comma or a hand-typed `"ROCm1,"` doesn't produce a phantom device.
pub fn parse_device_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

/// `"3,1"` → `[3, 1]`. A part that isn't a non-negative integer reads as 0 (the
/// same thing llama.cpp's own `std::stof` fallback would end up with), so a
/// malformed hand-edit degrades to "auto" rather than being rejected.
pub fn parse_weights(s: &str) -> Vec<i32> {
    s.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| p.parse::<i32>().unwrap_or(0).max(0))
        .collect()
}

/// The positions one model's `--tensor-split` is resolved over.
///
/// llama.cpp does not split "layers" and it does not split by size: it splits
/// `n_layer_all + 1` POSITIONS, i.e. every block in the GGUF (the nextn/MTP ones
/// included, they are ordinary trailing blocks) plus one more for the output
/// layer, `dev_output = get_layer_buft_list(n_layer_all)`; and it NORMALIZES the
/// weight vector over them. So the weights are pure ratios at any scale, and the
/// thing the user actually chose is a cut point between two blocks.
///
/// That is why a percentage lies by ~3 points here: with 34 positions there are
/// only 34 places to cut, so 83 / 84 / 85% are the same launch and two of those
/// three edits change nothing. A block count cannot misreport that.
///
/// Partial offload takes positions off the FRONT: the first
/// `n_layer_all + 1 - n_gpu_layers` go to the CPU and the split runs over what is
/// left (`i_gpu_start` / `act_gpu_layers`, llama-model.cpp), so `start` moves and
/// `count` shrinks as the GPU-layers slider comes down, and the counts shown to
/// the user move with it. That is the truth, not a glitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// First position handed to a GPU. Non-zero only under partial offload.
    pub start: i32,
    /// How many positions the split runs over. `start + count` is always
    /// `n_layer_all + 1`.
    pub count: i32,
}

impl Layout {
    /// `n_layer_all` is the GGUF's `block_count`; `n_gpu_layers` negative means
    /// "all", which is llama.cpp's own default (llama.h: *a negative value means
    /// all layers*). `None` whenever there is nothing to draw (no model read
    /// yet, or an offload of zero layers), and every caller then falls back to
    /// plain weights.
    pub fn new(n_layer_all: i32, n_gpu_layers: i32) -> Option<Self> {
        if n_layer_all <= 0 {
            return None;
        }
        let positions = n_layer_all + 1;
        let ngl = if n_gpu_layers < 0 {
            positions
        } else {
            n_gpu_layers.min(positions)
        };
        if ngl <= 0 {
            return None;
        }
        Some(Self {
            start: positions - ngl,
            count: ngl,
        })
    }

    /// The last position, which is the OUTPUT layer rather than a block, worth
    /// naming because it carries `output.weight`, routinely the single biggest
    /// tensor on its device.
    pub fn output_position(self) -> i32 {
        self.start + self.count - 1
    }
}

/// How many positions each device ends up with, mirroring llama.cpp's assignment
/// exactly: position `il` goes to `upper_bound(splits, (il - i_gpu_start) /
/// act_gpu_layers)`, i.e. the first device whose cumulative share exceeds it.
///
/// Done in integers (`cum * count > pos * total` is that same comparison with
/// the two divisions cleared), which is not just faster but avoids inventing a
/// disagreement: llama.cpp's floats are exact here anyway (each side is one
/// correctly-rounded division of small integers, so equal ratios round equal and
/// the boundary case cannot drift between the two).
///
/// `None` for an all-zero vector: that is llama.cpp's auto mode, split by FREE
/// VRAM as measured at load, which nothing here can know ahead of time.
pub fn block_counts(weights: &[i32], layout: Layout) -> Option<Vec<i32>> {
    let weights: Vec<f64> = weights.iter().map(|&w| f64::from(w)).collect();
    fraction_counts(&weights, layout)
}

/// [`block_counts`] of weights as llama.cpp reads them, fractions included.
fn fraction_counts(weights: &[f64], layout: Layout) -> Option<Vec<i32>> {
    if weights.is_empty() || layout.count <= 0 {
        return None;
    }
    let mut cum: Vec<f64> = Vec::with_capacity(weights.len());
    let mut acc = 0f64;
    for &w in weights {
        acc += w.max(0.0);
        cum.push(acc);
    }
    let total = acc;
    if total <= 0.0 {
        return None;
    }
    let count = f64::from(layout.count);
    let mut counts = vec![0i32; weights.len()];
    for pos in 0..layout.count {
        let k = cum
            .iter()
            .position(|&c| c * count > f64::from(pos) * total)
            .unwrap_or(weights.len() - 1);
        counts[k] += 1;
    }
    Some(counts)
}

/// What the MoE placement floor needs of a model on disk, every shard's
/// header read locally (no llama.cpp library): each tensor with its bytes
/// and the header's `<arch>.expert_count`, `<arch>.expert_used_count` and
/// `<arch>.block_count` (0 when missing).
pub fn local_experts(first: &Path) -> Result<(Vec<TensorInfo>, [u32; 3]), String> {
    let mut tensors = Vec::new();
    let mut counts = None;
    for p in shard_set(first) {
        let size = std::fs::metadata(&p)
            .map_err(|e| format!("{}: {e}", p.display()))?
            .len();
        let h = read_local_header(&p, size)?;
        if let Some(Kv::Str(arch)) = h.kvs.get("general.architecture") {
            let int = |k: &str| {
                h.kvs
                    .get(&format!("{arch}.{k}"))
                    .and_then(Kv::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(0)
            };
            counts = Some([
                int("expert_count"),
                int("expert_used_count"),
                int("block_count"),
            ]);
        }
        tensors.extend(
            tensor_bytes(&h, size)?
                .into_iter()
                .map(|(name, bytes)| TensorInfo {
                    name: name.to_string(),
                    bytes,
                }),
        );
    }
    let counts = counts.ok_or_else(|| strings::t("gguf-no-arch"))?;
    // Every block has tensors in the header: a greater `block_count` is a
    // header that lies, and nothing may loop over it.
    if counts[2] as usize > tensors.len() {
        return Err(strings::fill(
            "gguf-unreadable",
            &[&format!("block_count = {}", counts[2])],
        ));
    }
    Ok((tensors, counts))
}

/// The keys the floor depends on: a save that changes none of them is not
/// judged.
pub const DEPENDS_ON: [&str; 9] = [
    "moe-cache-mib",
    "device",
    "split-mode",
    "tensor-split",
    "override-tensor",
    "n-gpu-layers",
    "n-cpu-moe",
    "no-host",
    "repack",
];

/// What the floor reads of a model profile's keys.
#[derive(Debug, Clone, Default)]
pub struct Keys {
    pub device: String,
    pub split_mode: String,
    pub tensor_split: String,
    pub override_tensor: String,
    pub n_gpu_layers: Option<i32>,
    pub n_cpu_moe: Option<i32>,
    pub no_host: bool,
    pub repack: Option<bool>,
}

impl Keys {
    /// From the INI values `get` answers, read as a model profile's section is.
    pub fn from_get(get: impl Fn(&str) -> Option<String>) -> Self {
        let text = |key: &str| get(key).unwrap_or_default();
        let int = |key: &str| get(key).and_then(|v| ini::parse_int(&v));
        Self {
            device: text("device"),
            split_mode: text("split-mode"),
            tensor_split: text("tensor-split"),
            override_tensor: text("override-tensor"),
            n_gpu_layers: int("n-gpu-layers"),
            n_cpu_moe: int("n-cpu-moe"),
            no_host: get("no-host").is_some_and(|v| flags::flag_on(&v)),
            repack: get("repack").map(|v| flags::flag_on(&v)),
        }
    }
}

/// A positive `moe-cache-mib` below the load floor of the model at `model`
/// (its header's experts) is a model that never loads: the context throws.
/// The floor is a true lower bound, so no value that could have worked is
/// refused. 0 is "no cache", and a model whose header cannot be read (nothing
/// known) passes.
pub fn check_floor(moe_cache_mib: Option<i32>, keys: &Keys, model: &Path) -> Result<(), Refusal> {
    let Some(v) = moe_cache_mib.filter(|&v| v > 0) else {
        return Ok(());
    };
    let Ok((tensors, [expert_count, expert_used, n_layer])) = local_experts(model) else {
        return Ok(());
    };
    let m = Model {
        tensors: &tensors,
        expert_count,
        expert_used,
        n_layer,
    };
    let floor = floor(&m, keys).map_or(0, |f| mib(f.load_bytes()));
    if (v as u64) < floor {
        return Err(Refusal {
            key: "moe-cache-below-floor",
            values: vec![v.to_string(), floor.to_string()],
        });
    }
    Ok(())
}

/// A group's key: its device index and its expert layout (each tensor's kind
/// and bytes), llama.cpp's `same_layout` test as far as a header can tell.
type GroupKey = (usize, Vec<(String, u64)>);

/// Block index → index into the model profile's device list.
type DeviceOf = Box<dyn Fn(u32) -> usize>;

/// The expert weights the cache copies, as llama.cpp lists them
/// (`llama_moe_cache_layer_experts`).
const EXPERT_KINDS: [&str; 4] = [
    "ffn_gate_up_exps.weight",
    "ffn_gate_exps.weight",
    "ffn_up_exps.weight",
    "ffn_down_exps.weight",
];

/// What the model's header says about its experts: the tensors (every shard's,
/// `gguf::read_tensors`), `<arch>.expert_count`, `<arch>.expert_used_count` and
/// `<arch>.block_count`.
pub struct Model<'a> {
    pub tensors: &'a [TensorInfo],
    pub expert_count: u32,
    pub expert_used: u32,
    pub n_layer: u32,
}

/// The verdict for one model profile on one model, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floor {
    /// No GPU-assigned layer keeps all of its experts in host memory, so
    /// llama.cpp warns and runs without a cache: any size loads, none helps.
    NoHostExperts,
    /// The devices are weighed at load (free VRAM): only the floor no split
    /// gets under is known.
    Load(u64),
    /// Placement fully known: the load floor and the size at which every group
    /// caches.
    Split { load: u64, every: u64 },
    /// `no-host` with repacking on: the layers the CPU repacks leave the cache,
    /// and which they are depends on the host CPU, so only the floor no subset
    /// gets under is known (the cheapest host layer's need).
    Repack(u64),
}

impl Floor {
    /// The size below which the model does not load; 0 when any size does.
    pub fn load_bytes(self) -> u64 {
        match self {
            Floor::NoHostExperts => 0,
            Floor::Load(b) | Floor::Split { load: b, .. } | Floor::Repack(b) => b,
        }
    }

    /// The tail of the MoE cache hint's "below the experts of one token"
    /// sentence. Facts only; the hint around it says what the cache does.
    pub fn hint(self) -> String {
        match self {
            Floor::NoHostExperts => strings::t("moe-floor-no-host"),
            Floor::Load(b) => strings::fill("moe-floor-load", &[&mib(b)]),
            Floor::Repack(b) => strings::fill("moe-floor-repack", &[&mib(b)]),
            Floor::Split { load, every } if mib(load) == mib(every) => {
                strings::fill("moe-floor-split-same", &[&mib(load)])
            }
            Floor::Split { load, every } => {
                strings::fill("moe-floor-split", &[&mib(load), &mib(every)])
            }
        }
    }
}

/// Bytes → whole MiB, rounded UP: a floor rounded down would let through a
/// value that fails.
pub fn mib(bytes: u64) -> u64 {
    bytes.div_ceil(1 << 20)
}

/// The floor of `p`'s keys on `m`; `None` when the model has no experts to cache
/// (not MoE, or no `_exps` tensor in the list, e.g. an unread GGUF).
pub fn floor(m: &Model, p: &Keys) -> Option<Floor> {
    if m.expert_count == 0 || m.expert_used == 0 {
        return None;
    }
    let layers = expert_layers(m.tensors);
    if layers.is_empty() {
        return None;
    }
    let slots = u64::from(m.expert_used) + 1;
    let n_expert = u64::from(m.expert_count);

    let Some(layout) = Layout::new(m.n_layer as i32, p.n_gpu_layers.unwrap_or(-1)) else {
        return Some(Floor::NoHostExperts);
    };
    let rules = host_rules(&p.override_tensor);
    let host = |il: u32, names: &[&TensorInfo]| {
        p.n_cpu_moe.is_some_and(|n| (il as i32) < n)
            || names.iter().all(|t| first_rule_is_cpu(&rules, &t.name))
    };
    // Layers the cache takes: on a GPU position, every expert in RAM.
    let cached: Vec<(u32, &Vec<&TensorInfo>)> = layers
        .iter()
        .filter(|(il, ts)| (**il as i32) >= layout.start && host(**il, ts))
        .map(|(il, ts)| (*il, ts))
        .collect();
    if cached.is_empty() {
        return Some(Floor::NoHostExperts);
    }
    // One expert's bytes per layer: nb[2] summed over its tensors.
    let one_expert = |ts: &[&TensorInfo]| ts.iter().map(|t| t.bytes / n_expert).sum::<u64>();
    let cheapest = || {
        cached
            .iter()
            .map(|(_, ts)| one_expert(ts))
            .min()
            .unwrap_or(0)
    };
    if p.no_host && p.repack != Some(false) {
        return Some(Floor::Repack(cheapest() * slots));
    }

    let Some((weights, device_of)) = device_map(p, layout) else {
        return Some(Floor::Load(cheapest() * slots));
    };

    // Groups: (device, layout signature) → (one expert's bytes, host bytes).
    let mut groups: BTreeMap<GroupKey, (u64, u64)> = BTreeMap::new();
    let mut device_host: BTreeMap<usize, u64> = BTreeMap::new();
    for (il, ts) in &cached {
        let dev = device_of(*il);
        let sig = ts
            .iter()
            .map(|t| (kind(&t.name).to_string(), t.bytes))
            .collect();
        let host_bytes = ts.iter().map(|t| t.bytes).sum::<u64>();
        let g = groups.entry((dev, sig)).or_insert((one_expert(ts), 0));
        g.1 += host_bytes;
        *device_host.entry(dev).or_default() += host_bytes;
    }
    let split_sum: f64 = device_host
        .keys()
        .map(|&d| weights.get(d).copied().unwrap_or(0.0))
        .sum();
    let needs: Vec<u64> = groups
        .iter()
        .map(|((dev, _), (expert, host_bytes))| {
            let share = if split_sum > 0.0 {
                weights.get(*dev).copied().unwrap_or(0.0) / split_sum
            } else {
                1.0 / device_host.len() as f64
            };
            let fraction = share * (*host_bytes as f64) / (device_host[dev] as f64);
            let cost = expert * slots;
            if fraction > 0.0 {
                (cost as f64 / fraction).ceil() as u64
            } else {
                u64::MAX
            }
        })
        .collect();
    let load = needs.iter().copied().min().unwrap_or(0);
    let every = needs.iter().copied().max().unwrap_or(0);
    Some(Floor::Split { load, every })
}

/// Every block holding expert tensors, with them, in layer order.
fn expert_layers(tensors: &[TensorInfo]) -> BTreeMap<u32, Vec<&TensorInfo>> {
    let mut out: BTreeMap<u32, Vec<&TensorInfo>> = BTreeMap::new();
    for t in tensors {
        let Some((layer, k)) = t.name.strip_prefix("blk.").and_then(|r| r.split_once('.')) else {
            continue;
        };
        if let (true, Ok(il)) = (EXPERT_KINDS.contains(&k), layer.parse::<u32>()) {
            out.entry(il).or_default().push(t);
        }
    }
    out
}

fn kind(name: &str) -> &str {
    name.split_once('.')
        .and_then(|(_, r)| r.split_once('.'))
        .map_or(name, |(_, k)| k)
}

/// The model profile's `override-tensor` rules, compiled in order, each with whether
/// it sends to the CPU. A rule the `regex` crate cannot read is kept as one
/// that matches nothing: guessing would be worse than a missed host layer.
fn host_rules(override_tensor: &str) -> Vec<(Option<Regex>, bool)> {
    parse_rules(override_tensor)
        .into_iter()
        .map(|r| {
            (
                Regex::new(&r.pattern).ok(),
                r.device.eq_ignore_ascii_case("CPU"),
            )
        })
        .collect()
}

/// llama.cpp takes the FIRST rule matching a tensor (searched anywhere in the
/// name), so a GPU rule ahead of a CPU one keeps the tensor on the card.
fn first_rule_is_cpu(rules: &[(Option<Regex>, bool)], name: &str) -> bool {
    rules
        .iter()
        .find(|(re, _)| re.as_ref().is_some_and(|re| re.is_match(name)))
        .is_some_and(|(_, cpu)| *cpu)
}

/// The per-device weights and the block → device index map, when the model profile
/// pins them; `None` when llama.cpp weighs the devices by free VRAM at load.
fn device_map(p: &Keys, layout: Layout) -> Option<(Vec<f64>, DeviceOf)> {
    let devices = parse_device_list(&p.device);
    if p.split_mode.trim() == "none" || devices.len() == 1 {
        return Some((vec![1.0], Box::new(|_| 0)));
    }
    // As `checks::tensor_split` and llama.cpp read the line: fractions, and
    // `,` or `/` between them.
    let weights: Vec<f64> = split_weights(&p.tensor_split)
        .iter()
        .map(|w| {
            w.parse::<f64>()
                .ok()
                .filter(|w| w.is_finite())
                .map_or(0.0, |w| w.max(0.0))
        })
        .collect();
    let counts = fraction_counts(&weights, layout)?;
    let start = layout.start;
    Some((
        weights,
        Box::new(move |il| {
            let mut end = start;
            for (d, c) in counts.iter().enumerate() {
                end += c;
                if (il as i32) < end {
                    return d;
                }
            }
            counts.len() - 1
        }),
    ))
}
