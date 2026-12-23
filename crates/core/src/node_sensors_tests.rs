//! GM1: the sensor readers and the card's pace, over fixture trees.

use super::*;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

const PCI: &str = "0000:03:00.0";

fn write_at(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(&path, text).expect("write");
}

fn dev(rel: &str) -> String {
    format!("sys/bus/pci/devices/{PCI}/{rel}")
}

/// A display device bound to `driver`, held awake (so it is read).
fn card(root: &Path, driver: &str) {
    write_at(root, &dev("class"), "0x030000\n");
    write_at(root, &dev("vendor"), "0x1002\n");
    std::os::unix::fs::symlink(
        format!("../../../bus/pci/drivers/{driver}"),
        root.join(dev("driver")),
    )
    .expect("symlink");
    power(root, Some("active"), Some("1"), "5000");
}

fn power(root: &Path, status: Option<&str>, usage: Option<&str>, delay: &str) {
    if let Some(status) = status {
        write_at(root, &dev("power/runtime_status"), &format!("{status}\n"));
    }
    if let Some(usage) = usage {
        write_at(root, &dev("power/runtime_usage"), &format!("{usage}\n"));
    }
    write_at(
        root,
        &dev("power/autosuspend_delay_ms"),
        &format!("{delay}\n"),
    );
}

/// `temp<n>_label` and `temp<n>_input` of the card's hwmon folder.
fn card_temp(root: &Path, n: u32, label: &str, millidegrees: &str) {
    write_at(
        root,
        &dev(&format!("hwmon/hwmon7/temp{n}_label")),
        &format!("{label}\n"),
    );
    write_at(
        root,
        &dev(&format!("hwmon/hwmon7/temp{n}_input")),
        &format!("{millidegrees}\n"),
    );
}

/// `/sys/class/hwmon/hwmon<n>` of a chip, with `(label, millidegrees)` sensors.
fn chip(root: &Path, n: u32, name: &str, sensors: &[(Option<&str>, &str)]) {
    let dir = format!("sys/class/hwmon/hwmon{n}");
    write_at(root, &format!("{dir}/name"), &format!("{name}\n"));
    for (i, (label, value)) in sensors.iter().enumerate() {
        let k = i + 1;
        if let Some(label) = label {
            write_at(root, &format!("{dir}/temp{k}_label"), &format!("{label}\n"));
        }
        write_at(root, &format!("{dir}/temp{k}_input"), &format!("{value}\n"));
    }
}

/// GM1: busy is per mille; junction wins over edge; `mem` is the VRAM's.
#[test]
fn gm1_junction_wins_over_edge_and_mem_is_the_vram() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), "amdgpu");
    write_at(root.path(), &dev("gpu_busy_percent"), "42\n");
    card_temp(root.path(), 1, "edge", "38000");
    card_temp(root.path(), 2, "junction", "45600");
    card_temp(root.path(), 3, "mem", "50400");
    assert_eq!(
        read_card(root.path(), PCI),
        CardReading {
            busy: Ok(420),
            temp: Ok(46),
            vram_temp: Ok(50),
        }
    );
}

/// GM1: edge alone answers; no `mem` label is no source.
#[test]
fn gm1_edge_alone_answers_and_no_mem_label_is_no_source() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), "amdgpu");
    card_temp(root.path(), 1, "edge", "38000");
    let got = read_card(root.path(), PCI);
    assert_eq!(got.temp, Ok(38));
    assert_eq!(got.vram_temp, Err("temperature-no-source"));
    assert_eq!(got.busy, Err("busy-no-source"));
}

/// GM1: only amdgpu is a source.
#[test]
fn gm1_another_driver_is_no_source() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), "nvidia");
    write_at(root.path(), &dev("gpu_busy_percent"), "42\n");
    card_temp(root.path(), 1, "edge", "38000");
    assert_eq!(
        read_card(root.path(), PCI),
        CardReading {
            busy: Err("busy-no-source"),
            temp: Err("temperature-no-source"),
            vram_temp: Err("temperature-no-source"),
        }
    );
}

/// GM1: 0, a negative, text and above 150 degrees are failed reads, never a
/// figure; busy above 100 or no number too.
#[test]
fn gm1_nonsense_values_are_failed_reads() {
    for bad in ["0", "-55000", "abc", "", "151000"] {
        let root = tempfile::tempdir().unwrap();
        card(root.path(), "amdgpu");
        card_temp(root.path(), 1, "edge", bad);
        card_temp(root.path(), 2, "mem", bad);
        let got = read_card(root.path(), PCI);
        assert_eq!(got.temp, Err("temperature-read-failed"), "{bad:?}");
        assert_eq!(got.vram_temp, Err("temperature-read-failed"), "{bad:?}");
    }
    for bad in ["101", "x", "-1"] {
        let root = tempfile::tempdir().unwrap();
        card(root.path(), "amdgpu");
        write_at(root.path(), &dev("gpu_busy_percent"), bad);
        assert_eq!(
            read_card(root.path(), PCI).busy,
            Err("busy-read-failed"),
            "{bad:?}"
        );
    }
    let root = tempfile::tempdir().unwrap();
    card(root.path(), "amdgpu");
    write_at(root.path(), &dev("gpu_busy_percent"), "100\n");
    card_temp(root.path(), 1, "edge", "150000");
    let got = read_card(root.path(), PCI);
    assert_eq!((got.busy, got.temp), (Ok(1000), Ok(150)));
}

/// GM1: Tdie wins over Tctl; Tctl alone answers.
#[test]
fn gm1_tdie_wins_over_tctl() {
    let root = tempfile::tempdir().unwrap();
    chip(
        root.path(),
        0,
        "k10temp",
        &[(Some("Tctl"), "80000"), (Some("Tdie"), "60000")],
    );
    assert_eq!(read_cpu_temp(root.path()), Ok(60));
    let root = tempfile::tempdir().unwrap();
    chip(root.path(), 0, "k10temp", &[(Some("Tctl"), "80000")]);
    assert_eq!(read_cpu_temp(root.path()), Ok(80));
}

/// GM1: two packages give the hottest; a `Core 0` label and another chip's
/// sensor are not read.
#[test]
fn gm1_the_hottest_coretemp_package_and_no_core_label() {
    let root = tempfile::tempdir().unwrap();
    chip(
        root.path(),
        2,
        "coretemp",
        &[(Some("Core 0"), "99000"), (Some("Package id 0"), "51000")],
    );
    chip(
        root.path(),
        5,
        "coretemp",
        &[(Some("Package id 1"), "63000")],
    );
    chip(root.path(), 6, "amdgpu", &[(Some("junction"), "90000")]);
    assert_eq!(read_cpu_temp(root.path()), Ok(63));
}

/// GM1: no CPU sensor is no source; an unreadable figure is a failed read.
#[test]
fn gm1_a_missing_or_bad_cpu_sensor_has_its_reason() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(read_cpu_temp(root.path()), Err("temperature-no-source"));
    chip(root.path(), 0, "nvme", &[(Some("Composite"), "40000")]);
    assert_eq!(read_cpu_temp(root.path()), Err("temperature-no-source"));
    chip(root.path(), 1, "k10temp", &[(Some("Tctl"), "-55000")]);
    assert_eq!(read_cpu_temp(root.path()), Err("temperature-read-failed"));
}

/// GM1: the hottest RAM module, `spd5118` or `jc42`; none is no source.
#[test]
fn gm1_the_hottest_ram_module() {
    for name in ["spd5118", "jc42"] {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(read_ram_temp(root.path()), Err("temperature-no-source"));
        chip(root.path(), 3, name, &[(None, "41000")]);
        chip(root.path(), 4, name, &[(None, "44500")]);
        chip(root.path(), 5, "k10temp", &[(Some("Tctl"), "90000")]);
        assert_eq!(read_ram_temp(root.path()), Ok(45), "{name}");
    }
    let root = tempfile::tempdir().unwrap();
    chip(root.path(), 3, "spd5118", &[(None, "0")]);
    assert_eq!(read_ram_temp(root.path()), Err("temperature-read-failed"));
}

/// GM1: each row of the pace rule.
#[test]
fn gm1_the_pace_of_a_card() {
    let five = Some(Duration::from_secs(5));
    let fifteen = Some(Duration::from_secs(15));
    // (row, runtime_status, runtime_usage, delay, pace)
    type Row = (
        &'static str,
        &'static str,
        Option<&'static str>,
        &'static str,
        Option<Duration>,
    );
    let rows: [Row; 11] = [
        ("suspended", "suspended", Some("0"), "5000", None),
        ("suspending", "suspending", Some("1"), "5000", None),
        ("resuming", "resuming", Some("1"), "5000", None),
        ("error", "error", Some("1"), "5000", None),
        ("unsupported", "unsupported", Some("0"), "5000", five),
        ("held", "active", Some("1"), "5000", five),
        ("held, long delay", "active", Some("2"), "60000", five),
        ("unheld", "active", Some("0"), "5000", fifteen),
        ("unheld, 10 s delay", "active", Some("0"), "10000", fifteen),
        ("no usage file", "active", None, "5000", fifteen),
        ("unheld, delay above 10 s", "active", None, "10001", None),
    ];
    for (row, status, usage, delay, want) in rows {
        let root = tempfile::tempdir().unwrap();
        power(root.path(), Some(status), usage, delay);
        assert_eq!(card_pace(root.path(), PCI), want, "{row}");
    }
}

/// GM1: a suspended card's sensor files are never opened: a FIFO in their place
/// would block the open for ever.
#[test]
fn gm1_a_suspended_cards_sensor_files_are_not_opened() {
    let root = tempfile::tempdir().unwrap();
    card(root.path(), "amdgpu");
    power(root.path(), Some("suspended"), Some("0"), "5000");
    card_temp(root.path(), 1, "junction", "45000");
    card_temp(root.path(), 2, "mem", "45000");
    let fifos = [
        "gpu_busy_percent",
        "hwmon/hwmon7/temp1_input",
        "hwmon/hwmon7/temp2_input",
    ];
    for name in fifos {
        let path = root.path().join(dev(name));
        let _ = std::fs::remove_file(&path);
        let made = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .expect("mkfifo");
        assert!(made.success());
    }
    let (tx, rx) = mpsc::channel();
    let path = root.path().to_path_buf();
    std::thread::spawn(move || tx.send(read_card(&path, PCI)));
    let got = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("a sensor file of the sleeping card was opened");
    assert_eq!(
        got,
        CardReading {
            busy: Err("card-idle"),
            temp: Err("card-idle"),
            vram_temp: Err("card-idle"),
        }
    );
}
