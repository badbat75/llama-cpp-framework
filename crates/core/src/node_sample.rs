//! M1: the node's live samples (VRAM per amdgpu card, RAM, CPU load) and the
//! history tiers that fold them (ARCHITECTURE.md "Always running, and the
//! node's metrics", "The sampling"). The readers take a root, so a test points
//! them at a fixture tree.

use crate::host::LiveMemory;
use std::collections::HashMap;
use std::path::Path;

#[cfg(all(test, unix))]
#[path = "node_sample_tests.rs"]
mod tests;

/// The RAM read failed: `/proc/meminfo` missing, a key missing, a number no
/// parse reads, or available above total.
pub(crate) const RAM_READ_FAILED: &str = "ram-read-failed";
/// The CPU read failed: `/proc/stat` missing, no aggregate line, or the line
/// short or not numeric; also the difference of two reads whose counters did
/// not move, went backwards, or disagree.
pub(crate) const CPU_READ_FAILED: &str = "cpu-read-failed";
/// No earlier read to difference against: the first sample of a run.
pub(crate) const CPU_NO_BASELINE: &str = "cpu-no-baseline";

/// One card's reading, or the reason key it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuSample {
    pub pci: String,
    pub memory: Result<LiveMemory, &'static str>,
}

/// The node's RAM in whole MiB: used is `MemTotal` minus `MemAvailable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RamUse {
    pub total_mib: u64,
    pub used_mib: u64,
}

/// The aggregate `cpu` line of `/proc/stat` as busy and total jiffies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

/// One second's sample: no source fails it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub gpus: Vec<GpuSample>,
    pub ram: Result<RamUse, &'static str>,
    pub cpu: Result<u32, &'static str>,
}

/// The node's cards under `root`: LM1's walk (`host::gpu_drivers`), one row
/// per display device in bus order, at most `host::MAX_GPU_ROWS` of them, each
/// carrying its VRAM reading or its reason key ("memory-no-source" for a
/// driver that gives no such files, "memory-read-failed" for a failed read).
pub fn read_gpus(root: &Path) -> Vec<GpuSample> {
    crate::host::gpu_drivers(root)
        .into_iter()
        .map(|card| GpuSample {
            pci: card.pci,
            memory: card.memory,
        })
        .collect()
}

/// The node's RAM under `root` (`/proc/meminfo`, proc_meminfo(5)): the lines
/// are in kilobytes, and used is `MemTotal` minus `MemAvailable` in whole
/// MiB, floored once after the subtraction. A missing file, a missing key, a
/// number no parse reads, or available above total are `ram-read-failed`.
pub fn read_ram(root: &Path) -> Result<RamUse, &'static str> {
    let text = std::fs::read_to_string(root.join("proc/meminfo")).map_err(|_| RAM_READ_FAILED)?;
    let mut total_kb = None;
    let mut available_kb = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let Some(kb) = value
            .split_whitespace()
            .next()
            .and_then(|number| number.parse::<u64>().ok())
        else {
            continue;
        };
        match key.trim() {
            "MemTotal" => total_kb = Some(kb),
            "MemAvailable" => available_kb = Some(kb),
            _ => {}
        }
    }
    let (Some(total), Some(available)) = (total_kb, available_kb) else {
        return Err(RAM_READ_FAILED);
    };
    if available > total {
        return Err(RAM_READ_FAILED);
    }
    Ok(RamUse {
        total_mib: total / 1024,
        used_mib: (total - available) / 1024,
    })
}

/// The aggregate `cpu` line of `/proc/stat` under `root` (proc_stat(5)): the
/// line is `cpu` then a space, so `cpu0` is not it; total is user + nice +
/// system + idle + iowait, and busy is total minus idle minus iowait (the
/// guest columns are already inside user, so they are not added). A missing
/// file, no aggregate line, or a short or non-numeric line is
/// `cpu-read-failed`.
pub fn read_cpu_times(root: &Path) -> Result<CpuTimes, &'static str> {
    let text = std::fs::read_to_string(root.join("proc/stat")).map_err(|_| CPU_READ_FAILED)?;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("cpu") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let mut fields = rest.split_whitespace();
        let mut values = [0u64; 5];
        for value in &mut values {
            *value = fields
                .next()
                .and_then(|field| field.parse::<u64>().ok())
                .ok_or(CPU_READ_FAILED)?;
        }
        let mut total = 0u64;
        for value in values {
            total = total.checked_add(value).ok_or(CPU_READ_FAILED)?;
        }
        let idle_and_iowait = values[3].checked_add(values[4]).ok_or(CPU_READ_FAILED)?;
        return Ok(CpuTimes {
            busy: total - idle_and_iowait,
            total,
        });
    }
    Err(CPU_READ_FAILED)
}

/// Busy per mille between two reads: the busy share of the total difference.
/// A counter that did not move (a zero difference, no division), went
/// backwards (a reset or a wrap, in the total or in the busy count alone), or
/// disagrees (busy above total between the reads) is `cpu-read-failed`.
pub fn cpu_permille(prev: CpuTimes, cur: CpuTimes) -> Result<u32, &'static str> {
    if cur.total < prev.total || cur.busy < prev.busy {
        return Err(CPU_READ_FAILED);
    }
    let total = cur.total - prev.total;
    let busy = cur.busy - prev.busy;
    if total == 0 || busy > total {
        return Err(CPU_READ_FAILED);
    }
    Ok((busy as u128 * 1000 / total as u128) as u32)
}

/// A sample under `root`; `prev` is the last CPU read and is replaced by this
/// one. The first sample has no CPU reading (`cpu-no-baseline`); a failed CPU
/// read leaves the last read as the baseline for the next.
pub fn sample(root: &Path, prev: &mut Option<CpuTimes>) -> Sample {
    let gpus = read_gpus(root);
    let ram = read_ram(root);
    let cpu = match read_cpu_times(root) {
        Err(key) => Err(key),
        Ok(times) => match prev.replace(times) {
            None => Err(CPU_NO_BASELINE),
            Some(before) => cpu_permille(before, times),
        },
    };
    Sample { gpus, ram, cpu }
}

/// The series of a sample: `cpu`, `ram`, and one `vram:<pci>` per card with a
/// reading, each its busy per mille, used MiB, or used VRAM MiB. A source
/// with no reading carries no series.
pub fn series_values(sample: &Sample) -> Vec<(String, u64)> {
    let mut values = Vec::new();
    if let Ok(permille) = sample.cpu {
        values.push(("cpu".to_string(), u64::from(permille)));
    }
    if let Ok(ram) = sample.ram {
        values.push(("ram".to_string(), ram.used_mib));
    }
    for card in &sample.gpus {
        if let Ok(memory) = &card.memory {
            values.push((format!("vram:{}", card.pci), memory.used_mib));
        }
    }
    values
}

/// Whether `name` is in the grammar of the series' names, held or not: `cpu`,
/// `ram`, `cpu-temp`, `ram-temp`, or `vram:`, `gpu:`, `gpu-temp:`,
/// `vram-temp:` and a PCI address as sysfs prints it.
pub fn valid_series(name: &str) -> bool {
    match name.split_once(':') {
        None => matches!(name, "cpu" | "ram" | "cpu-temp" | "ram-temp"),
        Some((kind, pci)) => {
            matches!(kind, "vram" | "gpu" | "gpu-temp" | "vram-temp") && valid_pci(pci)
        }
    }
}

/// A PCI address as sysfs prints it, `0000:03:00.0`.
fn valid_pci(pci: &str) -> bool {
    pci.len() == "0000:00:00.0".len()
        && pci.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b':',
            10 => b == b'.',
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

/// A history tier: a step and the buckets of its ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tier {
    pub step_s: u64,
    pub buckets: usize,
}

/// The tiers, 13d's defaults (ARCHITECTURE.md "History: RRD-style tiers"),
/// fixed in code: 5 s for 1 h, 20 s for 4 h, 2 min for 24 h, 15 min for
/// 7 days, 1 h for 30 days.
pub const TIERS: [Tier; 5] = [
    Tier {
        step_s: 5,
        buckets: 720,
    },
    Tier {
        step_s: 20,
        buckets: 720,
    },
    Tier {
        step_s: 120,
        buckets: 720,
    },
    Tier {
        step_s: 900,
        buckets: 672,
    },
    Tier {
        step_s: 3600,
        buckets: 720,
    },
];

/// At most this many series: cpu, ram and their temperatures, and per card its
/// VRAM, busy and two temperatures.
pub const MAX_SERIES: usize = 4 + 4 * crate::host::MAX_GPU_ROWS;

/// One bucket: count 0 is a gap (the other fields are 0 then).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bucket {
    pub start: u64,
    pub min: u64,
    pub avg: f64,
    pub max: u64,
    pub count: u64,
}

/// One slot of a tier's ring: the bucket's start and the fold of every sample
/// that landed in it. `avg` answers as the sum over the count, the average
/// weighted by count 13d's fold is.
#[derive(Debug, Clone, Copy, Default)]
struct Slot {
    start: u64,
    min: u64,
    max: u64,
    sum: u64,
    count: u64,
}

/// One tier's ring: `buckets` slots, slot `(time / step) % buckets`; a slot
/// whose start is not the one asked for is a gap.
#[derive(Debug)]
struct Ring {
    slots: Vec<Slot>,
}

/// One series: one ring per tier, in `TIERS` order.
#[derive(Debug)]
struct Series {
    rings: Vec<Ring>,
}

impl Series {
    fn new() -> Self {
        Self {
            rings: TIERS
                .iter()
                .map(|tier| Ring {
                    slots: vec![Slot::default(); tier.buckets],
                })
                .collect(),
        }
    }
}

#[derive(Debug, Default)]
pub struct History {
    series: HashMap<String, Series>,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Folds one value of `series` at `time_s` into every tier; false when the
    /// series is new and `MAX_SERIES` are held.
    pub fn add(&mut self, series: &str, time_s: u64, value: u64) -> bool {
        let rings = match self.series.get_mut(series) {
            Some(rings) => rings,
            None => {
                if self.series.len() >= MAX_SERIES {
                    return false;
                }
                self.series.insert(series.to_string(), Series::new());
                self.series
                    .get_mut(series)
                    .expect("the series was just inserted")
            }
        };
        for (ring, tier) in rings.rings.iter_mut().zip(TIERS) {
            let number = time_s / tier.step_s;
            let start = number * tier.step_s;
            let slot = &mut ring.slots[number as usize % tier.buckets];
            if slot.count == 0 || slot.start != start {
                // A new bucket in this slot: the one it replaces is a
                // retention old and its figures go with it.
                *slot = Slot {
                    start,
                    min: value,
                    max: value,
                    sum: value,
                    count: 1,
                };
            } else {
                slot.min = slot.min.min(value);
                slot.max = slot.max.max(value);
                slot.sum = slot.sum.saturating_add(value);
                slot.count += 1;
            }
        }
        true
    }

    /// Every bucket the history holds that has samples: the series' name, the
    /// tier's index in `TIERS` and the bucket, for the store to write (M4). A
    /// gap is a slot with no samples and is not stored: the store reads a
    /// missing slot as a gap, as `buckets` does. The order is the series'
    /// hash order, then the tiers, then the slots.
    pub fn stored(&self) -> impl Iterator<Item = (&str, usize, Bucket)> + '_ {
        self.series.iter().flat_map(|(name, series)| {
            series
                .rings
                .iter()
                .enumerate()
                .flat_map(move |(tier, ring)| {
                    ring.slots
                        .iter()
                        .filter(|slot| slot.count > 0)
                        .map(move |slot| {
                            (
                                name.as_str(),
                                tier,
                                Bucket {
                                    start: slot.start,
                                    min: slot.min,
                                    avg: slot.sum as f64 / slot.count as f64,
                                    max: slot.max,
                                    count: slot.count,
                                },
                            )
                        })
                })
        })
    }

    /// Puts one stored bucket back: `series` at the tier with the index
    /// `tier`, into the slot its `start` names, replacing whatever the slot
    /// holds; a `count` of 0 leaves the slot a gap. False when the series is
    /// new and `MAX_SERIES` are held, as `add` answers. The average comes
    /// back as the sum the bucket was folded from: the round is exact for the
    /// figures a tier holds, so a stored bucket reads back as it was stored.
    pub fn insert(&mut self, series: &str, tier: usize, bucket: Bucket) -> bool {
        let Some(t) = TIERS.get(tier) else {
            return false;
        };
        let rings = match self.series.get_mut(series) {
            Some(rings) => rings,
            None => {
                if self.series.len() >= MAX_SERIES {
                    return false;
                }
                self.series.insert(series.to_string(), Series::new());
                self.series
                    .get_mut(series)
                    .expect("the series was just inserted")
            }
        };
        let number = bucket.start / t.step_s;
        let slot = &mut rings.rings[tier].slots[number as usize % t.buckets];
        *slot = if bucket.count == 0 {
            Slot::default()
        } else {
            Slot {
                start: bucket.start,
                min: bucket.min,
                max: bucket.max,
                sum: (bucket.avg * bucket.count as f64).round() as u64,
                count: bucket.count,
            }
        };
        true
    }

    pub fn series_count(&self) -> usize {
        self.series.len()
    }

    /// The names of the series the history holds, in name order (the History
    /// answer serves them so, ARCHITECTURE.md, "The wire").
    pub fn series_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.series.keys().cloned().collect();
        names.sort();
        names
    }

    /// The tier's whole ring, oldest first, ending with the bucket holding
    /// `now_s`; an unknown series is an empty list. A slot that holds another
    /// generation, and a position before the first sample, are gaps.
    pub fn buckets(&self, series: &str, tier: usize, now_s: u64) -> Vec<Bucket> {
        let Some(t) = TIERS.get(tier) else {
            return Vec::new();
        };
        let Some(series) = self.series.get(series) else {
            return Vec::new();
        };
        let ring = &series.rings[tier];
        let current = now_s / t.step_s;
        let mut out = Vec::with_capacity(t.buckets);
        for back in (0..t.buckets as u64).rev() {
            let Some(number) = current.checked_sub(back) else {
                // Before the first sample: a gap with no start of its own.
                out.push(Bucket {
                    start: 0,
                    min: 0,
                    avg: 0.0,
                    max: 0,
                    count: 0,
                });
                continue;
            };
            let start = number * t.step_s;
            let slot = ring.slots[number as usize % t.buckets];
            out.push(if slot.count > 0 && slot.start == start {
                Bucket {
                    start,
                    min: slot.min,
                    avg: slot.sum as f64 / slot.count as f64,
                    max: slot.max,
                    count: slot.count,
                }
            } else {
                Bucket {
                    start,
                    min: 0,
                    avg: 0.0,
                    max: 0,
                    count: 0,
                }
            });
        }
        out
    }
}
