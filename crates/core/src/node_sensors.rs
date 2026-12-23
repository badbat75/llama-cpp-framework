//! GM1: the node's sensors: a card's busy and temperatures, the CPU's and the
//! RAM modules' temperature, and the pace a card is read at (ARCHITECTURE.md
//! "GPU use, temperatures and the 5-minute charts", (1) and (2)). The readers
//! take a root, so a test points them at a fixture tree.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(all(test, unix))]
#[path = "node_sensors_tests.rs"]
mod tests;

/// The reason keys a sensor has no figure.
pub const BUSY_NO_SOURCE: &str = "busy-no-source";
pub const BUSY_READ_FAILED: &str = "busy-read-failed";
pub const TEMP_NO_SOURCE: &str = "temperature-no-source";
pub const TEMP_READ_FAILED: &str = "temperature-read-failed";
/// The card sleeps, or is being left to sleep.
pub const CARD_IDLE: &str = "card-idle";
/// No read has finished yet.
pub const SENSOR_PENDING: &str = "sensor-pending";

/// One card's readings: busy per mille, temperatures in whole degrees Celsius,
/// each or the reason key it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardReading {
    pub busy: Result<u32, &'static str>,
    pub temp: Result<u32, &'static str>,
    pub vram_temp: Result<u32, &'static str>,
}

impl CardReading {
    /// No figure: `busy` and both temperatures carry their reason.
    pub fn none(busy: &'static str, temp: &'static str) -> Self {
        CardReading {
            busy: Err(busy),
            temp: Err(temp),
            vram_temp: Err(temp),
        }
    }
}

fn device(root: &Path, pci: &str) -> PathBuf {
    root.join("sys/bus/pci/devices").join(pci)
}

/// Whether the card's driver is amdgpu, the one that gives these sensors.
pub fn is_amdgpu(root: &Path, pci: &str) -> bool {
    std::fs::read_link(device(root, pci).join("driver"))
        .is_ok_and(|driver| driver.file_name().is_some_and(|name| name == "amdgpu"))
}

/// One card's sensors. A card with no pace is not touched: none of its sensor
/// files is opened.
pub fn read_card(root: &Path, pci: &str) -> CardReading {
    if !is_amdgpu(root, pci) {
        return CardReading::none(BUSY_NO_SOURCE, TEMP_NO_SOURCE);
    }
    if card_pace(root, pci).is_none() {
        return CardReading::none(CARD_IDLE, CARD_IDLE);
    }
    let dir = device(root, pci);
    let chips = chips(&dir.join("hwmon"));
    let temp_of = |label: &str| {
        chips
            .iter()
            .find_map(|chip| labelled(chip, |found| found == label).into_iter().next())
    };
    CardReading {
        busy: read_busy(&dir.join("gpu_busy_percent")),
        temp: temp_of("junction")
            .or_else(|| temp_of("edge"))
            .map_or(Err(TEMP_NO_SOURCE), |input| read_temp(&input)),
        vram_temp: temp_of("mem").map_or(Err(TEMP_NO_SOURCE), |input| read_temp(&input)),
    }
}

/// The hottest CPU package: `k10temp`'s `Tdie`, else `Tctl`; `coretemp`'s
/// `Package id <n>`.
pub fn read_cpu_temp(root: &Path) -> Result<u32, &'static str> {
    let mut inputs = Vec::new();
    for chip in chips(&root.join("sys/class/hwmon")) {
        match chip_name(&chip).as_str() {
            "k10temp" => {
                let mut found = labelled(&chip, |label| label == "Tdie");
                if found.is_empty() {
                    found = labelled(&chip, |label| label == "Tctl");
                }
                inputs.extend(found);
            }
            "coretemp" => inputs.extend(labelled(&chip, |label| label.starts_with("Package id "))),
            _ => {}
        }
    }
    hottest(&inputs)
}

/// The hottest RAM module.
pub fn read_ram_temp(root: &Path) -> Result<u32, &'static str> {
    let inputs: Vec<PathBuf> = chips(&root.join("sys/class/hwmon"))
        .into_iter()
        .filter(|chip| matches!(chip_name(chip).as_str(), "spd5118" | "jc42"))
        .map(|chip| chip.join("temp1_input"))
        .collect();
    hottest(&inputs)
}

/// The period a card's sensors are read at; `None` is no read. Judged from the
/// card's `power/` files, which do not touch it.
pub fn card_pace(root: &Path, pci: &str) -> Option<Duration> {
    const HELD: Duration = Duration::from_secs(5);
    // Longer than the driver's autosuspend delay, so an unused card sleeps.
    const UNHELD: Duration = Duration::from_secs(15);
    const MAX_DELAY_MS: i64 = 10_000;
    let power = device(root, pci).join("power");
    let number = |name: &str| {
        std::fs::read_to_string(power.join(name))
            .ok()
            .and_then(|text| text.trim().parse::<i64>().ok())
    };
    let status = match std::fs::read_to_string(power.join("runtime_status")) {
        Ok(status) => status,
        // No file: the card cannot sleep.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(HELD),
        Err(_) => return None,
    };
    match status.trim() {
        "unsupported" => Some(HELD),
        "active" if number("runtime_usage").is_some_and(|usage| usage > 0) => Some(HELD),
        "active" if number("autosuspend_delay_ms").is_some_and(|ms| ms > MAX_DELAY_MS) => None,
        "active" => Some(UNHELD),
        _ => None,
    }
}

/// The folders of `dir`: the hwmon chips.
fn chips(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

fn chip_name(chip: &Path) -> String {
    std::fs::read_to_string(chip.join("name"))
        .map(|name| name.trim().to_string())
        .unwrap_or_default()
}

/// The `temp*_input` files of the chip whose `temp*_label` is `wanted`.
fn labelled(chip: &Path, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    chips(chip)
        .into_iter()
        .filter_map(|file| {
            let name = file.file_name()?.to_str()?;
            let sensor = name.strip_suffix("_label")?;
            if !sensor.starts_with("temp") {
                return None;
            }
            let label = std::fs::read_to_string(&file).ok()?;
            wanted(label.trim()).then(|| chip.join(format!("{sensor}_input")))
        })
        .collect()
}

/// The hottest good reading; with none good, the failed reason.
fn hottest(inputs: &[PathBuf]) -> Result<u32, &'static str> {
    let readings: Vec<_> = inputs.iter().map(|input| read_temp(input)).collect();
    match readings.iter().filter_map(|r| r.ok()).max() {
        Some(celsius) => Ok(celsius),
        None => Err(readings
            .first()
            .and_then(|r| r.err())
            .unwrap_or(TEMP_NO_SOURCE)),
    }
}

/// A sensor file's number, or the reason it has none. `EPERM` is the kernel
/// refusing to wake a sleeping card.
fn read_number(
    file: &Path,
    no_source: &'static str,
    failed: &'static str,
) -> Result<i64, &'static str> {
    const EPERM: i32 = 1;
    let text = std::fs::read_to_string(file).map_err(|e| {
        if e.raw_os_error() == Some(EPERM) {
            CARD_IDLE
        } else if e.kind() == io::ErrorKind::NotFound {
            no_source
        } else {
            failed
        }
    })?;
    text.trim().parse().map_err(|_| failed)
}

fn read_busy(file: &Path) -> Result<u32, &'static str> {
    match read_number(file, BUSY_NO_SOURCE, BUSY_READ_FAILED)? {
        percent @ 0..=100 => Ok(percent as u32 * 10),
        _ => Err(BUSY_READ_FAILED),
    }
}

/// hwmon answers millidegrees: whole degrees, rounded.
fn read_temp(file: &Path) -> Result<u32, &'static str> {
    let millidegrees = read_number(file, TEMP_NO_SOURCE, TEMP_READ_FAILED)?;
    match millidegrees.saturating_add(500) / 1000 {
        celsius @ 1..=150 => Ok(celsius as u32),
        _ => Err(TEMP_READ_FAILED),
    }
}
