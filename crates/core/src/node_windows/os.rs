//! The reads themselves: D3DKMT for the cards, which any account may ask, and
//! kernel32 for the RAM and the CPU.

use super::{busiest_permille, celsius, cpu_times, ram_use};
use crate::host::{LiveMemory, MAX_GPU_ROWS, MEMORY_READ_FAILED};
use crate::node_sample::{
    cpu_permille, CpuTimes, GpuSample, Sample, CPU_NO_BASELINE, CPU_READ_FAILED, RAM_READ_FAILED,
};
use crate::node_sensors::{CardReading, BUSY_READ_FAILED, TEMP_NO_SOURCE, TEMP_READ_FAILED};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMTQueryStatistics,
    D3DKMT_ADAPTERADDRESS, D3DKMT_ADAPTERINFO, D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER,
    D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO, D3DKMT_QUERYSTATISTICS,
    D3DKMT_QUERYSTATISTICS_ADAPTER, D3DKMT_QUERYSTATISTICS_NODE, D3DKMT_QUERYSTATISTICS_RESULT,
    D3DKMT_QUERYSTATISTICS_SEGMENT, D3DKMT_QUERYSTATISTICS_TYPE, KMTQAITYPE_ADAPTERADDRESS,
    KMTQAITYPE_ADAPTERPERFDATA, KMTQUERYADAPTERINFOTYPE,
};
use windows_sys::Win32::Foundation::{FILETIME, LUID};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

/// The time between the two reads of a card's engines.
const BUSY_WINDOW: Duration = Duration::from_secs(1);

/// An adapter with a PCI address, open until dropped.
struct Card {
    handle: u32,
    luid: LUID,
    pci: String,
}

impl Drop for Card {
    fn drop(&mut self) {
        // SAFETY: the handle the enumeration opened, closed once.
        unsafe {
            D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
                hAdapter: self.handle,
            })
        };
    }
}

/// The cards in bus order. The software adapter has no bus and is none.
fn cards() -> Vec<Card> {
    let mut request = D3DKMT_ENUMADAPTERS2::default();
    // SAFETY: with no buffer the call only counts.
    if unsafe { D3DKMTEnumAdapters2(&mut request) } < 0 {
        return Vec::new();
    }
    let mut infos = vec![D3DKMT_ADAPTERINFO::default(); request.NumAdapters as usize];
    request.pAdapters = infos.as_mut_ptr();
    // SAFETY: the buffer has room for the count the request carries.
    if unsafe { D3DKMTEnumAdapters2(&mut request) } < 0 {
        return Vec::new();
    }
    infos.truncate(request.NumAdapters as usize);
    let mut cards: Vec<Card> = infos
        .iter()
        .filter_map(|info| {
            // Owned first, so an adapter that is no card is closed too.
            let mut card = Card {
                handle: info.hAdapter,
                luid: info.AdapterLuid,
                pci: String::new(),
            };
            let mut at = D3DKMT_ADAPTERADDRESS::default();
            // SAFETY: the struct this type of query fills.
            let located = unsafe { card.info(KMTQAITYPE_ADAPTERADDRESS, &mut at) };
            // An adapter off the PCI bus answers with all ones.
            if !located || at.BusNumber > 0xff {
                return None;
            }
            card.pci = format!(
                "0000:{:02x}:{:02x}.{:x}",
                at.BusNumber, at.DeviceNumber, at.FunctionNumber
            );
            Some(card)
        })
        .collect();
    cards.sort_by(|a, b| a.pci.cmp(&b.pci));
    cards.truncate(MAX_GPU_ROWS);
    cards
}

/// One of `D3DKMTQueryStatistics`' answers; `index` is the engine or segment.
fn statistics(
    luid: LUID,
    kind: D3DKMT_QUERYSTATISTICS_TYPE,
    index: u32,
) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
    let mut query = D3DKMT_QUERYSTATISTICS {
        Type: kind,
        AdapterLuid: luid,
        ..Default::default()
    };
    // An engine's id and a segment's are the one u32 of their union.
    query.Anonymous.QueryNode.NodeId = index;
    // SAFETY: a live struct of the call's own type, which it also writes,
    // hence the mutable pointer.
    (unsafe { D3DKMTQueryStatistics(&raw mut query) } >= 0).then_some(query.QueryResult)
}

/// The dedicated memory of an adapter: its limit and what the whole system
/// holds on it, in bytes.
fn memory(luid: LUID) -> Option<(u64, u64)> {
    let adapter = statistics(luid, D3DKMT_QUERYSTATISTICS_ADAPTER, 0)?;
    // SAFETY: the member this type of query fills.
    let segments = unsafe { adapter.AdapterInformation.NbSegments };
    let (mut limit, mut used) = (0u64, 0u64);
    for index in 0..segments {
        let segment = statistics(luid, D3DKMT_QUERYSTATISTICS_SEGMENT, index)?;
        // SAFETY: as above.
        let segment = unsafe { segment.SegmentInformation };
        // An aperture is a window on the system's RAM.
        if segment.Aperture == 0 {
            limit += segment.CommitLimit;
            used += segment.BytesResident;
        }
    }
    Some((limit, used))
}

/// The bytes of dedicated memory held on the adapter `luid`, its high half in
/// the high 32 bits.
pub fn memory_used(luid: u64) -> Option<u64> {
    let luid = LUID {
        LowPart: luid as u32,
        HighPart: (luid >> 32) as i32,
    };
    memory(luid).map(|(_, used)| used)
}

impl Card {
    /// # Safety
    /// `T` is the struct a query of type `kind` fills.
    unsafe fn info<T>(&self, kind: KMTQUERYADAPTERINFOTYPE, out: &mut T) -> bool {
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.handle,
            Type: kind,
            pPrivateDriverData: out as *mut T as *mut c_void,
            PrivateDriverDataSize: std::mem::size_of::<T>() as u32,
        };
        D3DKMTQueryAdapterInfo(&mut query) >= 0
    }

    fn memory(&self) -> Result<LiveMemory, &'static str> {
        let (limit, used) = memory(self.luid).ok_or(MEMORY_READ_FAILED)?;
        if used > limit {
            return Err(MEMORY_READ_FAILED);
        }
        Ok(LiveMemory {
            total_mib: limit >> 20,
            used_mib: used >> 20,
        })
    }

    /// Each engine's running time since the system's start, in 100 ns.
    fn engines(&self) -> Option<Vec<i64>> {
        let adapter = statistics(self.luid, D3DKMT_QUERYSTATISTICS_ADAPTER, 0)?;
        // SAFETY: the member this type of query fills.
        let count = unsafe { adapter.AdapterInformation.NodeCount };
        (0..count)
            .map(|index| {
                let node = statistics(self.luid, D3DKMT_QUERYSTATISTICS_NODE, index)?;
                // SAFETY: as above.
                Some(unsafe { node.NodeInformation.GlobalInformation.RunningTime })
            })
            .collect()
    }

    fn busy(&self) -> Option<u32> {
        let start = Instant::now();
        let before = self.engines()?;
        std::thread::sleep(BUSY_WINDOW);
        let elapsed = start.elapsed().as_nanos() / 100;
        busiest_permille(&before, &self.engines()?, i64::try_from(elapsed).ok()?)
    }

    fn temperature(&self) -> Result<u32, &'static str> {
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        // SAFETY: the struct this type of query fills.
        if !unsafe { self.info(KMTQAITYPE_ADAPTERPERFDATA, &mut data) } {
            return Err(TEMP_READ_FAILED);
        }
        celsius(data.Temperature).ok_or(TEMP_NO_SOURCE)
    }
}

/// One card's sensors, by the address a sample gives it. It takes
/// `BUSY_WINDOW`: for a thread of its own.
pub fn read_card(pci: &str) -> CardReading {
    let Some(card) = cards().into_iter().find(|card| card.pci == pci) else {
        return CardReading::none(BUSY_READ_FAILED, TEMP_READ_FAILED);
    };
    CardReading {
        busy: card.busy().ok_or(BUSY_READ_FAILED),
        temp: card.temperature(),
        vram_temp: Err(TEMP_NO_SOURCE),
    }
}

fn read_ram() -> Option<crate::node_sample::RamUse> {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: a live struct of the size it declares.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return None;
    }
    ram_use(status.ullTotalPhys, status.ullAvailPhys)
}

fn read_cpu_times() -> Option<CpuTimes> {
    let mut times = [FILETIME::default(); 3];
    let [idle, kernel, user] = &mut times;
    // SAFETY: three live locals.
    if unsafe { GetSystemTimes(idle, kernel, user) } == 0 {
        return None;
    }
    let [idle, kernel, user] =
        times.map(|t| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime));
    cpu_times(idle, kernel, user)
}

/// `node_sample::sample` on Windows, with the same reasons and the same use of
/// `prev`.
pub fn sample(prev: &mut Option<CpuTimes>) -> Sample {
    let gpus = cards()
        .iter()
        .map(|card| GpuSample {
            pci: card.pci.clone(),
            memory: card.memory(),
        })
        .collect();
    let cpu = match read_cpu_times() {
        None => Err(CPU_READ_FAILED),
        Some(times) => match prev.replace(times) {
            None => Err(CPU_NO_BASELINE),
            Some(before) => cpu_permille(before, times),
        },
    };
    Sample {
        gpus,
        ram: read_ram().ok_or(RAM_READ_FAILED),
        cpu,
    }
}
