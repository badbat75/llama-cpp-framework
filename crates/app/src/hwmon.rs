//! What `pai` reads of the machine it runs on: the GPUs' facts and which
//! `--device` ids each card is, the CPU and the memory modules, the system RAM,
//! and what each Windows adapter has free. This file holds what both systems
//! share (the formatting, NVML); the sources themselves are one module per
//! system: `hwmon/linux.rs` and `hwmon/windows.rs`. The module is gated to
//! those two.
//!
//! Where each reading comes from, none of it needing root or elevation. On
//! Linux:
//!
//! | Reading | Source |
//! |---------|--------|
//! | GPU, VRAM (amdgpu) | `/sys/class/drm/cardN/device/`, the card's PCI ids, and `pci.ids` for the marketing name |
//! | GPU, VRAM (NVIDIA) | NVML (`libnvidia-ml.so.1`, loaded at runtime) |
//! | CPU, its caches and sockets | `/sys/devices/system/cpu`, `/proc/cpuinfo` |
//! | RAM, available | `/proc/meminfo` |
//! | The memory modules | `udevadm info -b -q MEMORY` |
//!
//! On Windows:
//!
//! | Reading | Source |
//! |---------|--------|
//! | GPU, VRAM (every adapter) | D3DKMT (`gdi32`): the adapters, their names and both totals |
//! | GPU, VRAM (NVIDIA) | NVML (`nvml.dll`, loaded at runtime from System32) |
//! | CPU, its caches and sockets | `GetLogicalProcessorInformationEx`, `/SMBIOS`:PROCESSORINFO |
//! | RAM, available | `GetPerformanceInfo` |
//! | The memory modules | `/SMBIOS`:MEMORYDEVICE |
//! | Each adapter's free memory and name | D3DKMT, its statistics (`pai_core::node_windows`) |
//!
//! Things that are not obvious from the tables:
//!
//! - **GTT is what Windows calls Shared GPU memory**: system RAM the GPU has
//!   mapped. NVIDIA has none on Linux, since its driver never spills into
//!   system RAM there; on Windows every adapter has one, and a card that is
//!   oversubscribed fills it instead of failing the allocation.
//! - **Every GPU source is optional.** Which amdgpu files exist depends on the
//!   card (an integrated GPU has no `mem_busy_percent`, for one). A missing
//!   source drops that fact; it never drops the card.
//!
//! What does not change while the machine runs (a GPU's facts, the SDKs, the
//! processor, the memory modules) is read once: `publish_gpus` reads it and
//! hands it to `devices`, which is where the rest of the framework looks a card
//! up by its address. `sdk.rs` says which `--device` ids a card is.
//!
//! NVML is loaded at runtime, not linked: a machine without the NVIDIA driver
//! simply has no NVIDIA readings.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::sync::OnceLock;

pub mod sdk;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod smbios;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

#[cfg(windows)]
pub use os::adapters_free;

/// Total and available physical memory in bytes, from the same source the
/// system's memory reading uses (`GetPerformanceInfo` / `/proc/meminfo`): one
/// cheap call. `None` when the source fails. The Hugging Face placement
/// estimate (`hf_fit`) is its reader.
pub fn system_ram() -> Option<(u64, u64)> {
    os::system_ram()
}

/// The probe's devices of one model, matched by name alone: one source may say
/// `Radeon AI PRO R9700` for another's `AMD Radeon AI PRO R9700`.
fn of_model<'a>(
    name: &str,
    devs: &'a [crate::devices::DeviceOption],
) -> impl Iterator<Item = &'a crate::devices::DeviceOption> {
    let wanted = name.to_ascii_lowercase();
    devs.iter().filter(move |d| {
        let name = d.name.to_ascii_lowercase();
        !d.is_cpu() && !name.is_empty() && (name.contains(&wanted) || wanted.contains(&name))
    })
}

/// Read what is known of the machine's GPUs and publish it for the session: the
/// system's facts, and from the SDKs which `--device` ids each card is. `devs`
/// is the engine's device probe.
pub fn publish_gpus(devs: &[crate::devices::DeviceOption]) {
    let (addresses, sdks) = sdk::ask(devs);
    crate::devices::set_sdks(sdks);
    let mut gpus = os::physical_gpus();
    for gpu in &mut gpus {
        gpu.sdk_ids = devs
            .iter()
            .filter(|d| addresses.get(&d.id) == Some(&gpu.pci))
            .map(|d| d.id.clone())
            .collect();
        if gpu.vram_mib == 0 {
            gpu.vram_mib = of_model(&gpu.name, devs)
                .map(|d| d.total_mib)
                .max()
                .unwrap_or(0);
        }
    }
    crate::devices::set_physical(gpus);
    crate::devices::set_machine(os::cpu_facts(), os::memory_modules());
}

/// The vector extensions the processor reports, of those inference uses.
fn cpu_instructions() -> Vec<&'static str> {
    let mut found = Vec::new();
    #[cfg(target_arch = "x86_64")]
    {
        macro_rules! check {
            ($($feature:tt => $name:literal),* $(,)?) => {
                $(if std::is_x86_feature_detected!($feature) { found.push($name); })*
            };
        }
        check!(
            "avx2" => "AVX2",
            "fma" => "FMA",
            "avx512f" => "AVX-512",
            "avx512vnni" => "AVX-512 VNNI",
            "avx512bf16" => "AVX-512 BF16",
        );
    }
    found
}

/// Whether a device id is a socket's: the plain `cpu` is the first, a later
/// socket `cpu-2` and up. A settings file lists a device by one of these.
pub fn is_cpu_id(id: &str) -> bool {
    id == CPU_ID
        || id
            .strip_prefix("cpu-")
            .is_some_and(|n| n.parse::<usize>().is_ok())
}

const CPU_ID: &str = "cpu";

// ── NVIDIA (NVML) ───────────────────────────────────────────────────

type NvmlDevice = *mut c_void;

/// `nvmlPciInfo_t`: the card's PCI address is what pairs an NVML device with
/// the ids of the device probe, and on Windows with the adapter the system's
/// counters describe.
#[repr(C)]
struct NvmlPciInfo {
    bus_id_legacy: [c_char; 16],
    domain: c_uint,
    bus: c_uint,
    device: c_uint,
    pci_device_id: c_uint,
    pci_subsystem_id: c_uint,
    bus_id: [c_char; 32],
}

/// One card NVML answers for.
struct NvmlGpu {
    name: String,
    /// PCI (bus, device), where NVML says.
    address: Option<(u32, u32)>,
}

/// The NVML devices, with the entry points they were read with, resolved once
/// per process. NVML is never shut down: the handles it handed out stay valid
/// for as long as the process runs, and initializing it holds no VRAM.
struct Nvml {
    devices: Vec<NvmlGpu>,
}

// SAFETY: NVML is documented thread-safe, and the device handles are opaque
// tokens it hands out for the lifetime of the library.
unsafe impl Send for Nvml {}
unsafe impl Sync for Nvml {}

/// Resolve `name` in `lib` as a function pointer of type `T`.
///
/// SAFETY: the caller guarantees `T` is the `extern "C" fn` type NVML's header
/// declares for `name`.
unsafe fn symbol<T: Copy>(lib: *mut c_void, name: &CStr) -> Option<T> {
    let p = os::library_symbol(lib, name);
    (!p.is_null()).then(|| std::mem::transmute_copy(&p))
}

fn nvml() -> Option<&'static Nvml> {
    static NVML: OnceLock<Option<Nvml>> = OnceLock::new();
    NVML.get_or_init(|| unsafe { load_nvml() }).as_ref()
}

unsafe fn load_nvml() -> Option<Nvml> {
    let lib = os::open_library(os::NVML_LIBRARY);
    if lib.is_null() {
        return None;
    }
    let init: unsafe extern "C" fn() -> c_int = symbol(lib, c"nvmlInit_v2")?;
    let count: unsafe extern "C" fn(*mut c_uint) -> c_int = symbol(lib, c"nvmlDeviceGetCount_v2")?;
    let handle: unsafe extern "C" fn(c_uint, *mut NvmlDevice) -> c_int =
        symbol(lib, c"nvmlDeviceGetHandleByIndex_v2")?;
    let name: unsafe extern "C" fn(NvmlDevice, *mut c_char, c_uint) -> c_int =
        symbol(lib, c"nvmlDeviceGetName")?;
    let pci: Option<unsafe extern "C" fn(NvmlDevice, *mut NvmlPciInfo) -> c_int> =
        symbol(lib, c"nvmlDeviceGetPciInfo_v3");

    let mut n: c_uint = 0;
    if init() != 0 || count(&mut n) != 0 {
        return None;
    }
    let mut devices = Vec::new();
    for i in 0..n {
        let mut dev: NvmlDevice = std::ptr::null_mut();
        if handle(i, &mut dev) != 0 {
            continue;
        }
        let mut buf = [0 as c_char; 96];
        let title = if name(dev, buf.as_mut_ptr(), buf.len() as c_uint) == 0 {
            CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
        } else {
            format!("NVIDIA GPU {i}")
        };
        let address = pci.and_then(|pci| {
            let mut info: NvmlPciInfo = std::mem::zeroed();
            (pci(dev, &mut info) == 0).then_some((info.bus, info.device))
        });
        devices.push(NvmlGpu {
            name: title,
            address,
        });
    }
    Some(Nvml { devices })
}

// What both systems share. The tests of each system's own sources sit in its
// module.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_socket_id_is_the_plain_one_and_the_rest_are_numbered() {
        assert!(is_cpu_id("cpu") && is_cpu_id("cpu-2"));
        assert!(!is_cpu_id("cpu-x") && !is_cpu_id("memory"));
    }
}
