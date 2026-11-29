//! The Linux sources of the machine readings: sysfs for the amdgpu cards and
//! the disks, `/proc` for the CPU and the memory. The table of where each
//! reading comes from is in the parent module's header.

use super::*;
use crate::devices::{Cpu, MemoryModule, PcieLink, PhysicalGpu};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

// ── Runtime library loading (NVML) ──────────────────────────────────

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}
const RTLD_NOW: c_int = 2;

pub(super) const NVML_LIBRARY: &CStr = c"libnvidia-ml.so.1";

pub(super) unsafe fn open_library(name: &CStr) -> *mut c_void {
    dlopen(name.as_ptr(), RTLD_NOW)
}

pub(super) unsafe fn library_symbol(lib: *mut c_void, name: &CStr) -> *mut c_void {
    dlsym(lib, name.as_ptr())
}

// ── CPU and memory ──────────────────────────────────────────────────

/// A sysfs file's text, trimmed.
fn read_trimmed(path: &Path) -> Option<String> {
    Some(std::fs::read_to_string(path).ok()?.trim().to_string())
}

/// A sysfs cache size: `32K`, `1024K`, `32M`.
fn cache_kib(size: &str) -> Option<u64> {
    match size.strip_suffix('K') {
        Some(kib) => kib.parse().ok(),
        None => size
            .strip_suffix('M')?
            .parse::<u64>()
            .ok()
            .map(|mib| mib * 1024),
    }
}

/// The subdirectories named `<prefix><number>`, with their numbers.
fn numbered_with(dir: &Path, prefix: &str) -> Vec<(u32, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let n = name.to_str()?.strip_prefix(prefix)?.parse().ok()?;
            Some((n, e.path()))
        })
        .collect()
}

fn numbered(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    numbered_with(dir, prefix)
        .into_iter()
        .map(|(_, path)| path)
        .collect()
}

/// The processor's facts from `cpu_dir` (`/sys/devices/system/cpu`) and
/// `node_dir` (`/sys/devices/system/node`). A cache shared between threads
/// appears under each of them, so one is told by what shares it.
fn read_cpu_sysfs(cpu_dir: &Path, node_dir: &Path, cpu: &mut Cpu) {
    let (mut threads, mut sockets, mut cores, mut caches) =
        (0u32, HashSet::new(), HashSet::new(), HashSet::new());
    let mut cache_totals = [0u64; 3];
    for thread in numbered(cpu_dir, "cpu") {
        threads += 1;
        let package = read_trimmed(&thread.join("topology/physical_package_id"));
        let core = read_trimmed(&thread.join("topology/core_id"));
        if let (Some(package), Some(core)) = (package, core) {
            sockets.insert(package.clone());
            cores.insert((package, core));
        }
        for index in numbered(&thread.join("cache"), "index") {
            let text = |file: &str| read_trimmed(&index.join(file));
            let (Some(level), Some(kind), Some(shared), Some(kib)) = (
                text("level").and_then(|l| l.parse::<usize>().ok()),
                text("type"),
                text("shared_cpu_list"),
                text("size").and_then(|s| cache_kib(&s)),
            ) else {
                continue;
            };
            if (1..=3).contains(&level) && caches.insert((level, kind, shared)) {
                cache_totals[level - 1] += kib;
            }
        }
    }
    let count = |n: usize| (n > 0).then_some(n as u32);
    cpu.threads = (threads > 0).then_some(threads);
    cpu.sockets = count(sockets.len());
    cpu.cores = count(cores.len());
    cpu.numa_nodes = count(numbered(node_dir, "node").len());
    let kib = |n: u64| (n > 0).then_some(n);
    (cpu.l1_kib, cpu.l2_kib, cpu.l3_kib) = (
        kib(cache_totals[0]),
        kib(cache_totals[1]),
        kib(cache_totals[2]),
    );
    let mhz = |file: &str| {
        read_trimmed(&cpu_dir.join("cpu0/cpufreq").join(file))?
            .parse::<u32>()
            .ok()
            .map(|khz| khz / 1000)
    };
    cpu.max_mhz = mhz("cpuinfo_max_freq");
    cpu.base_mhz = mhz("base_frequency").or_else(|| mhz("amd_pstate_nominal_freq"));
}

pub fn cpu_facts() -> Cpu {
    let mut cpu = Cpu {
        instructions: super::cpu_instructions(),
        ..Default::default()
    };
    read_cpu_sysfs(
        Path::new("/sys/devices/system/cpu"),
        Path::new("/sys/devices/system/node"),
        &mut cpu,
    );
    cpu
}

/// The modules in udev's record of the DMI device (`/run/udev/data/+dmi:id`, its
/// `MEMORY_DEVICE_<n>_<field>` properties): the one readable copy of the firmware's
/// table, the table itself being root's alone. Empty where nothing records them.
fn parse_udev_memory(record: &str) -> Vec<MemoryModule> {
    let mut modules: std::collections::BTreeMap<u32, MemoryModule> = Default::default();
    let known = |value: &str| {
        let lower = value.to_ascii_lowercase();
        let placeholder = ["unknown", "not specified", "none", "undefined"];
        (!placeholder.contains(&lower.as_str())).then(|| value.trim().to_string())
    };
    let mut slots: HashMap<u32, (String, String)> = HashMap::new();
    for line in record.lines() {
        let Some(property) = line.strip_prefix("E:MEMORY_DEVICE_") else {
            continue;
        };
        let Some((name, value)) = property.split_once('=') else {
            continue;
        };
        let Some((n, field)) = name.split_once('_') else {
            continue;
        };
        let Ok(n) = n.parse::<u32>() else {
            continue;
        };
        let module = modules.entry(n).or_default();
        match field {
            "SIZE" => module.bytes = value.parse().unwrap_or(0),
            "TYPE" => module.kind = known(value),
            "MANUFACTURER" => module.maker = known(value).unwrap_or_default(),
            "PART_NUMBER" => module.part = known(value).unwrap_or_default(),
            "SPEED_MTS" => module.rated_mts = value.parse().ok().filter(|v| *v != 0),
            "CONFIGURED_SPEED_MTS" => {
                module.configured_mts = value.parse().ok().filter(|v| *v != 0);
            }
            "CONFIGURED_VOLTAGE" => {
                module.configured_millivolts = value.parse().ok().filter(|v| *v != 0);
            }
            "BANK_LOCATOR" => slots.entry(n).or_default().0 = known(value).unwrap_or_default(),
            "LOCATOR" => slots.entry(n).or_default().1 = known(value).unwrap_or_default(),
            _ => {}
        }
    }
    modules
        .into_iter()
        .filter(|(_, m)| m.bytes > 0)
        .map(|(n, mut m)| {
            if let Some((bank, slot)) = slots.get(&n) {
                let names = [bank.as_str(), slot.as_str()];
                m.slot = names
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" / ");
            }
            m
        })
        .collect()
}

pub fn memory_modules() -> Vec<MemoryModule> {
    parse_udev_memory(&std::fs::read_to_string("/run/udev/data/+dmi:id").unwrap_or_default())
}

/// The `/proc/meminfo` fields the window shows, in bytes.
#[derive(Debug, Default, PartialEq)]
struct Mem {
    total: u64,
    available: u64,
    cached: u64,
    swap_total: u64,
    swap_free: u64,
}

/// `hwmon::system_ram`: `MemTotal` and `MemAvailable`, in bytes.
pub fn system_ram() -> Option<(u64, u64)> {
    let m = parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?);
    (m.total > 0).then_some((m.total, m.available))
}

fn parse_meminfo(s: &str) -> Mem {
    let mut m = Mem::default();
    for line in s.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let slot = match key {
            "MemTotal" => &mut m.total,
            "MemAvailable" => &mut m.available,
            "Cached" => &mut m.cached,
            "SwapTotal" => &mut m.swap_total,
            "SwapFree" => &mut m.swap_free,
            _ => continue,
        };
        let kb: u64 = rest
            .split_whitespace()
            .next()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        *slot = kb * 1024;
    }
    m
}

// ── Disk ────────────────────────────────────────────────────────────

// ── PCIe path (sysfs) ───────────────────────────────────────────────

/// A sysfs link: `16.0 GT/s PCIe` and `4`. `None` for a device without one
/// (`Unknown`, or a width of 0 on a link that is down).
fn parse_link(speed: &str, width: &str) -> Option<PcieLink> {
    let rate = speed.split_whitespace().next()?;
    let generation = match rate {
        "2.5" => 1,
        "5.0" | "5" => 2,
        "8.0" | "8" => 3,
        "16.0" | "16" => 4,
        "32.0" | "32" => 5,
        "64.0" | "64" => 6,
        _ => return None,
    };
    let width = width.trim().parse().ok().filter(|w| *w > 0)?;
    Some(PcieLink { generation, width })
}

/// Fill in the link between the card and the CPU from the card's sysfs
/// directory: the device path runs through every bridge, each with its own
/// link, and the slowest of them is what the card gets. Unlike Windows this
/// sees past a card's own switch. A switch shows as two bridges (upstream and
/// downstream port) under the one root port.
fn read_path(gpu: &mut PhysicalGpu, device_dir: &Path) {
    let Ok(path) = std::fs::canonicalize(device_dir) else {
        return;
    };
    let hops: Vec<&Path> = path
        .ancestors()
        .take_while(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| crate::devices::pci_address(n).is_some())
        })
        .collect();
    let slowest = |speed: &str, width: &str| {
        hops.iter()
            .filter_map(|hop| {
                let read = |f: &str| std::fs::read_to_string(hop.join(f)).ok();
                parse_link(&read(speed)?, &read(width)?)
            })
            .min_by_key(|link| link.rate())
    };
    gpu.link = slowest("current_link_speed", "current_link_width");
    gpu.max_link = slowest("max_link_speed", "max_link_width");
    // Past the card itself, a root port and two bridges per switch.
    let bridges = hops.len().saturating_sub(1) as u32;
    gpu.switches = (bridges > 0).then(|| (bridges - 1) / 2);
}

// ── amdgpu (sysfs) ──────────────────────────────────────────────────

fn read_u64(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn read_hex(path: &Path) -> Option<u16> {
    let s = std::fs::read_to_string(path).ok()?;
    u16::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
}

/// A device's name out of the system's `pci.ids`. Device lines sit under
/// their vendor's line, indented by ONE tab (two tabs are subsystems).
fn pci_name(ids: &str, vendor: u16, device: u16) -> Option<String> {
    let (vendor, device) = (format!("{vendor:04x}  "), format!("\t{device:04x}  "));
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(&vendor)).skip(1);
    lines
        .by_ref()
        .take_while(|l| l.starts_with('\t') || l.starts_with('#') || l.is_empty())
        .find(|l| l.starts_with(&device))
        .map(|l| l[device.len()..].trim().to_string())
}

/// `pci.ids` names a card as `Codename [Marketing name]`; the bracketed half
/// is the one a user recognizes.
fn marketing_name(pci: &str) -> &str {
    match (pci.rfind('['), pci.rfind(']')) {
        (Some(open), Some(close)) if open < close => &pci[open + 1..close],
        _ => pci,
    }
}

/// One amdgpu card: what the system says it is.
struct AmdCard {
    gpu: Option<PhysicalGpu>,
}

/// Every amdgpu card under `drm_root` (`/sys/class/drm`), in card order.
/// `card1-DP-1` and friends are connectors, not cards.
fn amd_cards(drm_root: &Path, pci_ids: &str) -> Vec<AmdCard> {
    let Ok(entries) = std::fs::read_dir(drm_root) else {
        return Vec::new();
    };
    let mut cards: Vec<(u32, AmdCard)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let index: u32 = name.strip_prefix("card")?.parse().ok()?;
            let dir = e.path().join("device");
            let driver = std::fs::read_link(dir.join("driver")).ok()?;
            if driver.file_name()? != "amdgpu" {
                return None;
            }
            let ids = (read_hex(&dir.join("vendor")), read_hex(&dir.join("device")));
            let title = match ids {
                (Some(v), Some(d)) => pci_name(pci_ids, v, d)
                    .map(|n| marketing_name(&n).to_string())
                    .unwrap_or_else(|| format!("AMD GPU {v:04x}:{d:04x}")),
                _ => "AMD GPU".to_string(),
            };
            // The device directory is a symlink to the PCI device, whose
            // name is its address.
            let address = std::fs::canonicalize(&dir)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            Some((
                index,
                AmdCard {
                    gpu: crate::devices::pci_address(&address).map(|pci| {
                        let mib = |file: &str| read_u64(&dir.join(file)).unwrap_or(0) >> 20;
                        let mut gpu = PhysicalGpu {
                            pci,
                            name: title.clone(),
                            vendor: "AMD".to_string(),
                            pci_id: match ids {
                                (Some(v), Some(d)) => format!("{v:04x}:{d:04x}"),
                                _ => String::new(),
                            },
                            vram_mib: mib("mem_info_vram_total"),
                            shared_mib: mib("mem_info_gtt_total"),
                            ..Default::default()
                        };
                        read_path(&mut gpu, &dir);
                        gpu
                    }),
                },
            ))
        })
        .collect();
    cards.sort_by_key(|(index, _)| *index);
    cards.into_iter().map(|(_, card)| card).collect()
}

fn pci_ids() -> String {
    ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default()
}

/// What the system knows of every amdgpu and NVIDIA card.
pub(super) fn physical_gpus() -> Vec<PhysicalGpu> {
    let mut gpus: Vec<PhysicalGpu> = amd_cards(Path::new("/sys/class/drm"), &pci_ids())
        .into_iter()
        .filter_map(|card| card.gpu)
        .collect();
    for gpu in nvml().iter().flat_map(|nvml| &nvml.devices) {
        if let Some((bus, device)) = gpu.address {
            let pci = crate::devices::pci_text(bus, device, 0);
            let mut card = PhysicalGpu {
                name: gpu.name.clone(),
                vendor: "NVIDIA".to_string(),
                ..Default::default()
            };
            read_path(
                &mut card,
                Path::new(&format!("/sys/bus/pci/devices/0000:{pci}")),
            );
            card.pci = pci;
            gpus.push(card);
        }
    }
    gpus
}

// Everything file-shaped is tested against text or a temp directory, so no
// test here depends on the hardware it runs on.
#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
