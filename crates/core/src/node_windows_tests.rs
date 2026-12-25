use super::*;

#[test]
fn the_kernel_time_holds_the_idle_time() {
    let times = cpu_times(700, 800, 200);
    assert_eq!(
        times,
        Some(CpuTimes {
            busy: 300,
            total: 1000
        })
    );
    assert_eq!(cpu_times(900, 800, 50), None, "idle above the kernel's");
}

#[test]
fn the_ram_in_use_is_what_is_not_available() {
    let used = ram_use(64 << 30, (10 << 30) + 1);
    assert_eq!(
        used,
        Some(RamUse {
            total_mib: 65536,
            used_mib: 55295
        })
    );
    assert_eq!(ram_use(1, 2), None);
}

#[test]
fn a_card_is_as_busy_as_its_busiest_engine() {
    let second = 10_000_000;
    let busy = |after: &[i64]| busiest_permille(&[100, 50, 0], after, second);
    assert_eq!(busy(&[100, 9_000_050, 300_000]), Some(900));
    assert_eq!(busy(&[100, 50, 0]), Some(0));
    // The two clocks are read a moment apart: a full second can read over it.
    assert_eq!(busy(&[100, 10_020_050, 0]), Some(1000));
    // A reset, another card's engines, no engine, no time: no figure.
    assert_eq!(busy(&[0, 50, 0]), None);
    assert_eq!(busy(&[100, 50]), None);
    assert_eq!(busiest_permille(&[], &[], second), None);
    assert_eq!(busiest_permille(&[1], &[1], 0), None);
}

#[test]
fn a_temperature_of_zero_is_no_sensor() {
    assert_eq!(celsius(385), Some(39));
    assert_eq!(celsius(384), Some(38));
    assert_eq!(celsius(0), None);
}

/// The real machine, whatever cards it has.
#[cfg(windows)]
#[test]
fn the_live_readings_are_within_their_bounds() {
    let mut prev = None;
    let sample = sample(&mut prev);
    let ram = sample.ram.expect("the RAM is read");
    assert!(ram.used_mib > 0 && ram.used_mib < ram.total_mib, "{ram:?}");
    assert!(prev.is_some_and(|times: CpuTimes| times.busy < times.total));
    for card in &sample.gpus {
        assert_eq!(card.pci.len(), "0000:03:00.0".len(), "{card:?}");
        if let Ok(memory) = card.memory {
            assert!(memory.used_mib <= memory.total_mib, "{card:?}");
        }
        let reading = read_card(&card.pci);
        assert!(reading.busy.is_ok_and(|busy| busy <= 1000), "{reading:?}");
        assert!(reading.vram_temp.is_err(), "{reading:?}");
    }
    let gone = read_card("ffff:ff:1f.7");
    assert!(gone.busy.is_err() && gone.temp.is_err());
}
