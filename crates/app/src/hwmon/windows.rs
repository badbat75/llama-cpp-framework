//! The Windows sources of the machine readings: D3DKMT for the adapters and,
//! through `pai_core::node_windows`, for what each card holds,
//! `GetLogicalProcessorInformationEx` and `GetPerformanceInfo` for the CPU and
//! the memory, `/SMBIOS` for the memory modules. The table of where each
//! reading comes from is in the parent module's header.
//!
//! Win32 and D3DKMT through `windows-sys`. What decided the sources:
//!
//! - **D3DKMT answers for every vendor**: no AMD or Intel library is needed,
//!   and the memory a card holds is counted by the system, not by one
//!   vendor's driver.
//! - **D3DKMT names an adapter by LUID**, which changes at every boot, so a
//!   card is told by its PCI address instead.
//! - **An NVIDIA card is paired with its NVML device by PCI address**, which
//!   is how it gets the name the NVIDIA driver gives it.

use super::*;
use crate::devices::{Cpu, MemoryModule, PcieLink, PhysicalGpu};
use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMT_ADAPTERADDRESS,
    D3DKMT_ADAPTERINFO, D3DKMT_ADAPTERREGISTRYINFO, D3DKMT_ADAPTERTYPE, D3DKMT_CLOSEADAPTER,
    D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO, D3DKMT_QUERY_DEVICE_IDS, D3DKMT_SEGMENTSIZEINFO,
    KMTQAITYPE_ADAPTERADDRESS, KMTQAITYPE_ADAPTERREGISTRYINFO, KMTQAITYPE_ADAPTERTYPE,
    KMTQAITYPE_GETSEGMENTSIZE, KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, KMTQUERYADAPTERINFOTYPE,
};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_Get_Parent,
    CM_Locate_DevNodeW, CM_GETIDLIST_FILTER_CLASS, CM_GETIDLIST_FILTER_PRESENT,
    CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_Address, DEVPKEY_Device_BusNumber, DEVPKEY_Device_DriverVersion,
    DEVPROP_TYPE_STRING, DEVPROP_TYPE_UINT32,
};
use windows_sys::Win32::Foundation::DEVPROPKEY;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExA, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GetSystemFirmwareTable, RelationAll,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(s: &[u16]) -> String {
    let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}

// ── Runtime library loading (NVML) ──────────────────────────────────

pub(super) const NVML_LIBRARY: &CStr = c"nvml.dll";

/// From System32 only, where the driver installs it: a bare name would look
/// beside the exe and through the PATH first.
pub(super) unsafe fn open_library(name: &CStr) -> *mut c_void {
    LoadLibraryExA(
        name.as_ptr().cast(),
        std::ptr::null_mut(),
        LOAD_LIBRARY_SEARCH_SYSTEM32,
    )
}

pub(super) unsafe fn library_symbol(lib: *mut c_void, name: &CStr) -> *mut c_void {
    GetProcAddress(lib, name.as_ptr().cast()).map_or(std::ptr::null_mut(), |f| f as *mut c_void)
}

// ── Adapters (D3DKMT) ───────────────────────────────────────────────

/// `D3DKMT_ADAPTERTYPE.SoftwareDevice`, the Microsoft Basic Render Driver: a
/// bit of a C bitfield, which `windows-sys` exposes only as the whole `Value`.
const ADAPTERTYPE_SOFTWARE: u32 = 1 << 2;

/// Ask D3DKMT for one fact about an adapter.
///
/// SAFETY: the caller guarantees `T` is the struct `kind` fills.
unsafe fn adapter_info<T>(handle: u32, kind: KMTQUERYADAPTERINFOTYPE, out: &mut T) -> bool {
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: handle,
        Type: kind,
        pPrivateDriverData: out as *mut T as *mut c_void,
        PrivateDriverDataSize: std::mem::size_of::<T>() as u32,
    };
    D3DKMTQueryAdapterInfo(&mut query) >= 0
}

/// What D3DKMT says of one adapter.
#[derive(Debug, Clone, Default, PartialEq)]
struct AdapterFacts {
    luid: u64,
    /// The driver's name for the card; empty when it gave none.
    name: String,
    vendor: u32,
    device: u32,
    /// PCI (bus, device, function).
    address: Option<(u32, u32, u32)>,
    dedicated: u64,
    shared: u64,
}

/// Every hardware adapter, in PCI order: the system's own enumeration order
/// is not the same at every boot.
fn enumerate_adapters() -> Vec<AdapterFacts> {
    let mut list = Vec::new();
    // SAFETY: the first call only counts; the second fills a buffer of the
    // size it was told, and every out-struct is the one its query fills.
    unsafe {
        let mut request = D3DKMT_ENUMADAPTERS2 {
            NumAdapters: 0,
            pAdapters: std::ptr::null_mut(),
        };
        if D3DKMTEnumAdapters2(&mut request) < 0 || request.NumAdapters == 0 {
            return list;
        }
        let mut infos = vec![D3DKMT_ADAPTERINFO::default(); request.NumAdapters as usize];
        request.pAdapters = infos.as_mut_ptr();
        if D3DKMTEnumAdapters2(&mut request) < 0 {
            return list;
        }
        for info in &infos[..(request.NumAdapters as usize).min(infos.len())] {
            let handle = info.hAdapter;
            let mut kind = D3DKMT_ADAPTERTYPE::default();
            let mut segments = D3DKMT_SEGMENTSIZEINFO::default();
            let mut address = D3DKMT_ADAPTERADDRESS::default();
            let mut ids = D3DKMT_QUERY_DEVICE_IDS::default();
            let mut registry = D3DKMT_ADAPTERREGISTRYINFO::default();
            let hardware = adapter_info(handle, KMTQAITYPE_ADAPTERTYPE, &mut kind)
                && kind.Anonymous.Value & ADAPTERTYPE_SOFTWARE == 0;
            if hardware {
                adapter_info(handle, KMTQAITYPE_GETSEGMENTSIZE, &mut segments);
                adapter_info(handle, KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, &mut ids);
                adapter_info(handle, KMTQAITYPE_ADAPTERREGISTRYINFO, &mut registry);
                // An adapter that is not on a PCI bus answers with all ones.
                let located = adapter_info(handle, KMTQAITYPE_ADAPTERADDRESS, &mut address)
                    && address.BusNumber <= 0xff;
                let luid = info.AdapterLuid;
                list.push(AdapterFacts {
                    luid: ((luid.HighPart as u32 as u64) << 32) | luid.LowPart as u64,
                    name: from_wide(&registry.AdapterString).trim().to_string(),
                    vendor: ids.DeviceIds.VendorID,
                    device: ids.DeviceIds.DeviceID,
                    address: located.then_some((
                        address.BusNumber,
                        address.DeviceNumber,
                        address.FunctionNumber,
                    )),
                    dedicated: segments.DedicatedVideoMemorySize,
                    shared: segments.SharedSystemMemorySize,
                });
            }
            D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: handle });
        }
    }
    list.sort_by_key(|a| (a.address.is_none(), a.address, a.vendor, a.device));
    list
}

/// Each located adapter's free memory: its dedicated total less what the whole
/// system holds on it. An adapter whose use cannot be read is left out.
pub fn adapters_free() -> Vec<crate::devices::AdapterFree> {
    free_per_adapter(&enumerate_adapters(), pai_core::node_windows::memory_used)
}

fn free_per_adapter(
    adapters: &[AdapterFacts],
    used: impl Fn(u64) -> Option<u64>,
) -> Vec<crate::devices::AdapterFree> {
    adapters
        .iter()
        .filter(|a| a.dedicated > 0)
        .filter_map(|a| {
            let (bus, device, function) = a.address?;
            let free = a.dedicated.saturating_sub(used(a.luid)?);
            Some(crate::devices::AdapterFree {
                pci: crate::devices::pci_text(bus, device, function),
                name: a.name.clone(),
                free_mib: (free >> 20) as i64,
            })
        })
        .collect()
}

fn vendor_name(vendor: u32) -> String {
    match vendor {
        0x1002 => "AMD".to_string(),
        0x10de => "NVIDIA".to_string(),
        0x8086 => "Intel".to_string(),
        0x5143 => "Qualcomm".to_string(),
        other => format!("vendor {other:04x}"),
    }
}

const NVIDIA: u32 = 0x10de;

/// The card's name: NVML's where it answers for the adapter (it names an
/// NVIDIA card as the driver sees it), else the registry's, else the vendor
/// and the device id.
fn adapter_title(facts: &AdapterFacts, nvml: Option<&NvmlGpu>) -> String {
    match nvml {
        Some(gpu) => gpu.name.clone(),
        None if facts.name.is_empty() => format!(
            "{} GPU {:04x}:{:04x}",
            vendor_name(facts.vendor),
            facts.vendor,
            facts.device
        ),
        None => facts.name.clone(),
    }
}

/// The NVML device of an NVIDIA adapter, found by its PCI address.
fn nvml_of(facts: &AdapterFacts) -> Option<&'static NvmlGpu> {
    if facts.vendor != NVIDIA {
        return None;
    }
    let (bus, device, _) = facts.address?;
    let devices = &nvml()?.devices;
    devices.iter().find(|g| g.address == Some((bus, device)))
}

/// What the system knows of every adapter on a PCI bus.
pub(super) fn physical_gpus() -> Vec<PhysicalGpu> {
    enumerate_adapters()
        .iter()
        .filter_map(|facts| {
            let address = facts.address?;
            let (bus, device, function) = address;
            let mut gpu = PhysicalGpu {
                pci: crate::devices::pci_text(bus, device, function),
                name: adapter_title(facts, nvml_of(facts)),
                vendor: vendor_name(facts.vendor),
                pci_id: format!("{:04x}:{:04x}", facts.vendor, facts.device),
                vram_mib: facts.dedicated >> 20,
                shared_mib: facts.shared >> 20,
                ..Default::default()
            };
            read_device_tree(&mut gpu, address);
            Some(gpu)
        })
        .collect()
}

// ── The device tree (Configuration Manager) ─────────────────────────

/// A `DEVPKEY_PciDevice_*` property, by its id in `pciprop.h`.
const fn pci_property(pid: u32) -> DEVPROPKEY {
    DEVPROPKEY {
        fmtid: windows_sys::core::GUID::from_u128(0x3ab22e31_8264_4b4e_9af5_a8d2d8e33e62),
        pid,
    }
}
const PCI_DEVICE_TYPE: DEVPROPKEY = pci_property(1);
const PCI_CURRENT_LINK_SPEED: DEVPROPKEY = pci_property(9);
const PCI_CURRENT_LINK_WIDTH: DEVPROPKEY = pci_property(10);
const PCI_MAX_LINK_SPEED: DEVPROPKEY = pci_property(11);
const PCI_MAX_LINK_WIDTH: DEVPROPKEY = pci_property(12);
/// `DEVPKEY_PciDevice_DeviceType` of the port that heads a PCIe switch.
const PCIE_UPSTREAM_PORT: u32 = 9;

fn node_u32(node: u32, key: &DEVPROPKEY) -> Option<u32> {
    let (mut kind, mut value, mut size) = (0u32, 0u32, 4u32);
    // SAFETY: the buffer is the local u32, passed with its size in bytes.
    let status = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            key,
            &mut kind,
            &mut value as *mut u32 as *mut u8,
            &mut size,
            0,
        )
    };
    (status == CR_SUCCESS && kind == DEVPROP_TYPE_UINT32).then_some(value)
}

fn node_text(node: u32, key: &DEVPROPKEY) -> Option<String> {
    let mut buf = [0u16; 128];
    let (mut kind, mut size) = (0u32, std::mem::size_of_val(&buf) as u32);
    // SAFETY: the buffer is the local array, passed with its size in bytes.
    let status = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            key,
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut size,
            0,
        )
    };
    (status == CR_SUCCESS && kind == DEVPROP_TYPE_STRING)
        .then(|| from_wide(&buf))
        .filter(|text| !text.is_empty())
}

/// The present display adapters' device nodes.
fn display_nodes() -> Vec<u32> {
    let filter = wide("{4d36e968-e325-11ce-bfc1-08002be10318}");
    let flags = CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT;
    let mut len = 0u32;
    // SAFETY: the sizing call fills a local; the list call gets a buffer of
    // that many characters, and both take a NUL-terminated filter.
    let listed = unsafe {
        CM_Get_Device_ID_List_SizeW(&mut len, filter.as_ptr(), flags) == CR_SUCCESS && len > 0
    };
    if !listed {
        return Vec::new();
    }
    let mut ids = vec![0u16; len as usize];
    if unsafe { CM_Get_Device_ID_ListW(filter.as_ptr(), ids.as_mut_ptr(), len, flags) }
        != CR_SUCCESS
    {
        return Vec::new();
    }
    ids.split(|c| *c == 0)
        .filter(|id| !id.is_empty())
        .filter_map(|id| {
            let id: Vec<u16> = id.iter().copied().chain(Some(0)).collect();
            let mut node = 0u32;
            // SAFETY: `id` is NUL-terminated, and the out-pointer a live local.
            (unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) }
                == CR_SUCCESS)
                .then_some(node)
        })
        .collect()
}

/// Fill in what the device tree knows of the card at `address`.
///
/// Windows gives link properties to the endpoint and to no bridge, so `link`
/// is the card's own: on a card with a switch of its own (the R9700) that is
/// the link to the switch, and a slot with four lanes still reads x16 here.
/// What the tree does tell is how many switches stand between card and CPU.
fn read_device_tree(gpu: &mut PhysicalGpu, address: (u32, u32, u32)) {
    let (bus, device, function) = address;
    let located = (device << 16) | function;
    let found = display_nodes().into_iter().find(|node| {
        node_u32(*node, &DEVPKEY_Device_BusNumber) == Some(bus)
            && node_u32(*node, &DEVPKEY_Device_Address) == Some(located)
    });
    let Some(node) = found else {
        return;
    };
    let link = |speed: &DEVPROPKEY, width: &DEVPROPKEY| {
        Some(PcieLink {
            generation: node_u32(node, speed)?,
            width: node_u32(node, width)?,
        })
    };
    gpu.link = link(&PCI_CURRENT_LINK_SPEED, &PCI_CURRENT_LINK_WIDTH);
    gpu.max_link = link(&PCI_MAX_LINK_SPEED, &PCI_MAX_LINK_WIDTH);
    gpu.driver = node_text(node, &DEVPKEY_Device_DriverVersion);

    let mut switches = 0;
    let mut at = node;
    loop {
        let mut parent = 0u32;
        // SAFETY: the out-pointer is a live local.
        if unsafe { CM_Get_Parent(&mut parent, at, 0) } != CR_SUCCESS {
            break;
        }
        // Above the root port the tree leaves PCIe: no such property.
        let Some(kind) = node_u32(parent, &PCI_DEVICE_TYPE) else {
            break;
        };
        if kind == PCIE_UPSTREAM_PORT {
            switches += 1;
        }
        at = parent;
    }
    gpu.switches = Some(switches);
}

// ── CPU and memory ──────────────────────────────────────────────────

const RELATION_CORE: u32 = 0;
const RELATION_NUMA_NODE: u32 = 1;
const RELATION_CACHE: u32 = 2;
const RELATION_PACKAGE: u32 = 3;
/// Where a core's or a package's list of group affinities starts, and its count.
const GROUP_MASKS: usize = 32;

fn u32_at(record: &[u8], at: usize) -> Option<u32> {
    let b = record.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The records of `GetLogicalProcessorInformationEx`, each headed by its
/// relationship and its size; a nonsense size ends the walk.
fn topology_records(buffer: &[u8]) -> Vec<(u32, &[u8])> {
    let mut records = Vec::new();
    let mut at = 0;
    while let Some(rest) = buffer.get(at..) {
        let (Some(relationship), Some(size)) = (u32_at(rest, 0), u32_at(rest, 4)) else {
            break;
        };
        let Some(record) = rest.get(..size as usize).filter(|_| size >= 8) else {
            break;
        };
        records.push((relationship, record));
        at += size as usize;
    }
    records
}

/// What `GetLogicalProcessorInformationEx` says of the processor.
fn read_topology(buffer: &[u8], cpu: &mut Cpu) {
    const CORE: u32 = RELATION_CORE;
    const NUMA_NODE: u32 = RELATION_NUMA_NODE;
    const CACHE: u32 = RELATION_CACHE;
    const PACKAGE: u32 = RELATION_PACKAGE;
    const CORE_MASK: usize = GROUP_MASKS;
    // Offsets in a cache record.
    const CACHE_LEVEL: usize = 8;
    const CACHE_SIZE: usize = 12;
    let (mut cores, mut threads, mut nodes, mut packages) = (0u32, 0u32, 0u32, 0u32);
    let mut cache_kib = [0u64; 3];
    for (relationship, record) in topology_records(buffer) {
        match relationship {
            CORE => {
                cores += 1;
                // The first group's mask: a core does not span groups.
                let low = u32_at(record, CORE_MASK).unwrap_or(0);
                let high = u32_at(record, CORE_MASK + 4).unwrap_or(0);
                threads += low.count_ones() + high.count_ones();
            }
            NUMA_NODE => nodes += 1,
            PACKAGE => packages += 1,
            CACHE => {
                let level = record.get(CACHE_LEVEL).copied().unwrap_or(0) as usize;
                if let (1..=3, Some(bytes)) = (level, u32_at(record, CACHE_SIZE)) {
                    cache_kib[level - 1] += bytes as u64 / 1024;
                }
            }
            _ => {}
        }
    }
    let some = |n: u32| (n > 0).then_some(n);
    let some_kib = |n: u64| (n > 0).then_some(n);
    (cpu.sockets, cpu.cores, cpu.threads, cpu.numa_nodes) =
        (some(packages), some(cores), some(threads), some(nodes));
    (cpu.l1_kib, cpu.l2_kib, cpu.l3_kib) = (
        some_kib(cache_kib[0]),
        some_kib(cache_kib[1]),
        some_kib(cache_kib[2]),
    );
}

/// The firmware's SMBIOS table, without the header Windows puts before it.
fn smbios_table() -> Option<Vec<u8>> {
    const HEADER: usize = 8;
    let provider = u32::from_be_bytes(*b"RSMB");
    // SAFETY: a null buffer of size 0 asks for the size; the second call gets a
    // live buffer of that size.
    let mut raw = unsafe {
        let size = GetSystemFirmwareTable(provider, 0, std::ptr::null_mut(), 0);
        if size == 0 {
            return None;
        }
        let mut raw = vec![0u8; size as usize];
        let written = GetSystemFirmwareTable(provider, 0, raw.as_mut_ptr().cast(), size);
        if written == 0 || written > size {
            return None;
        }
        raw.truncate(written as usize);
        raw
    };
    if raw.len() < HEADER {
        return None;
    }
    Some(raw.split_off(HEADER))
}

/// The whole of `GetLogicalProcessorInformationEx`; empty when it fails.
fn topology_buffer() -> Vec<u8> {
    let mut size = 0u32;
    // SAFETY: a null buffer asks for the size, then a live buffer of it is
    // filled; u64 storage keeps the records aligned.
    unsafe {
        GetLogicalProcessorInformationEx(RelationAll, std::ptr::null_mut(), &mut size);
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let filled = size > 0
            && GetLogicalProcessorInformationEx(RelationAll, buffer.as_mut_ptr().cast(), &mut size)
                != 0;
        if !filled {
            return Vec::new();
        }
        std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), size as usize).to_vec()
    }
}

pub fn cpu_facts() -> Cpu {
    let mut cpu = Cpu {
        instructions: super::cpu_instructions(),
        base_mhz: crate::startup::machine_reg_dword(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "~MHz",
        ),
        ..Default::default()
    };
    read_topology(&topology_buffer(), &mut cpu);
    if let Some(table) = smbios_table() {
        (cpu.socket, cpu.max_mhz) = super::smbios::processor(&table);
    }
    cpu
}

pub fn memory_modules() -> Vec<MemoryModule> {
    smbios_table().map_or(Vec::new(), |table| super::smbios::memory_modules(&table))
}

/// The memory figures of Task Manager's Performance page, in bytes.
struct Mem {
    total: u64,
    available: u64,
}

fn memory() -> Option<Mem> {
    // Every size in it is in pages.
    let mut info = PERFORMANCE_INFORMATION {
        cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is the struct the call fills, and `cb` its size.
    if unsafe { K32GetPerformanceInfo(&mut info, info.cb) } == 0 {
        return None;
    }
    let bytes = |pages: usize| pages as u64 * info.PageSize as u64;
    Some(Mem {
        total: bytes(info.PhysicalTotal),
        available: bytes(info.PhysicalAvailable),
    })
}

/// `hwmon::system_ram`: total and available physical memory, in bytes.
pub fn system_ram() -> Option<(u64, u64)> {
    memory().map(|m| (m.total, m.available))
}

// Everything that parses or formats is tested against made-up readings, so
// only the one test that says so depends on the machine it runs on.
#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
