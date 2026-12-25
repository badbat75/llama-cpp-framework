//! OW2: the node's readings on Windows (ARCHITECTURE.md "The observer on
//! Windows", (3)). The arithmetic is compiled and tested on every OS; the
//! reads are the `os` half. Nothing here is a performance counter: Windows
//! refuses those to a service's virtual account.

use crate::node_sample::{CpuTimes, RamUse};

#[cfg(windows)]
mod os;
#[cfg(windows)]
pub use os::{memory_used, read_card, sample};

#[cfg(test)]
#[path = "node_windows_tests.rs"]
mod tests;

/// `GetSystemTimes` as busy and total: the kernel's time includes the idle one.
pub fn cpu_times(idle: u64, kernel: u64, user: u64) -> Option<CpuTimes> {
    let total = kernel.checked_add(user)?;
    let busy = kernel.checked_sub(idle)? + user;
    Some(CpuTimes { busy, total })
}

/// The RAM in use from the bytes in all and available.
pub fn ram_use(total: u64, available: u64) -> Option<RamUse> {
    Some(RamUse {
        total_mib: total >> 20,
        used_mib: total.checked_sub(available)? >> 20,
    })
}

/// The busy per mille of a card: its busiest engine's, as Task Manager's
/// figure, from each engine's running time at two reads `elapsed` apart, all in
/// 100 ns.
pub fn busiest_permille(before: &[i64], after: &[i64], elapsed: i64) -> Option<u32> {
    if before.len() != after.len() || elapsed <= 0 {
        return None;
    }
    let ran = before.iter().zip(after).map(|(b, a)| a.checked_sub(*b));
    let ran: Vec<i64> = ran.collect::<Option<_>>()?;
    if ran.iter().any(|time| *time < 0) {
        return None;
    }
    let busiest = i128::from(ran.into_iter().max()?);
    // The clocks of the engines and of the elapsed time are read apart.
    Some((busiest * 1000 / i128::from(elapsed)).min(1000) as u32)
}

/// A temperature in tenths of a degree as whole degrees; 0 is no sensor.
pub fn celsius(tenths: u32) -> Option<u32> {
    (tenths > 0).then_some(tenths.saturating_add(5) / 10)
}
