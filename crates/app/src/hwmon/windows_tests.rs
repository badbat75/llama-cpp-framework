use super::*;

const R9700: u64 = 0x0001_AA91;

fn facts(vendor: u32, address: Option<(u32, u32, u32)>, name: &str) -> AdapterFacts {
    AdapterFacts {
        luid: R9700,
        name: name.to_string(),
        vendor,
        device: 0x7551,
        address,
        dedicated: 32 << 30,
        shared: 48 << 30,
    }
}

#[test]
fn free_memory_is_the_total_less_the_system_wide_usage() {
    let card = facts(0x1002, Some((0x14, 0, 0)), "AMD Radeon AI PRO R9700");
    let unlocated = facts(0x1002, None, "AMD Radeon AI PRO R9700");
    let no_memory = AdapterFacts {
        dedicated: 0,
        ..facts(0x1002, Some((0x7d, 0, 0)), "AMD Radeon(TM) Graphics")
    };
    let used = |luid| (luid == R9700).then_some(31u64 << 30);
    let free = free_per_adapter(&[card.clone(), unlocated, no_memory], used);
    assert_eq!(
        free,
        vec![crate::devices::AdapterFree {
            pci: "14:00.0".into(),
            name: "AMD Radeon AI PRO R9700".into(),
            free_mib: 1024,
        }]
    );
    // A use that is not read is not a card with all its memory free.
    assert_eq!(free_per_adapter(&[card], |_| None), vec![]);
}

/// The live device tree, on whatever cards this machine has: every card on
/// a PCI bus is found, and a link that is read is a real one.
#[test]
fn the_device_tree_describes_every_located_card() {
    for gpu in physical_gpus() {
        assert!(gpu.switches.is_some(), "{gpu:?}");
        if let Some(link) = gpu.link {
            assert!(
                (1..=7).contains(&link.generation) && link.width >= 1,
                "{gpu:?}"
            );
        }
    }
}

/// The live reading, on whatever cards this machine has.
#[test]
fn the_live_reading_stays_within_the_card() {
    for a in adapters_free() {
        assert!(a.free_mib >= 0, "{a:?}");
        assert_eq!(a.pci.len(), 7, "{a:?}");
    }
}

#[test]
fn a_card_is_named_by_its_driver_and_nvml_names_an_nvidia_one() {
    assert_eq!(
        adapter_title(
            &facts(0x1002, Some((0x12, 0, 0)), "AMD Radeon AI PRO R9700"),
            None
        ),
        "AMD Radeon AI PRO R9700"
    );
    // No driver name: the vendor and the device ids still say which card.
    assert_eq!(
        adapter_title(&facts(0x1234, None, ""), None),
        "vendor 1234 GPU 1234:7551"
    );
    // An NVIDIA card NVML answers for takes its name from there.
    let gpu = NvmlGpu {
        name: "NVIDIA GeForce RTX 4070 SUPER".to_string(),
        address: Some((1, 0)),
    };
    assert_eq!(
        adapter_title(&facts(NVIDIA, Some((1, 0, 0)), "ignored"), Some(&gpu)),
        "NVIDIA GeForce RTX 4070 SUPER"
    );
}

#[test]
fn topology_records_add_up_to_the_processor() {
    let record = |relationship: u32, fields: &[(usize, &[u8])]| {
        let mut r = vec![0u8; 48];
        r[0..4].copy_from_slice(&relationship.to_le_bytes());
        r[4..8].copy_from_slice(&48u32.to_le_bytes());
        for (at, bytes) in fields {
            r[*at..*at + bytes.len()].copy_from_slice(bytes);
        }
        r
    };
    let core = |mask: u64| record(0, &[(32, &mask.to_le_bytes())]);
    let cache = |level: u8, bytes: u32| record(2, &[(8, &[level]), (12, &bytes.to_le_bytes())]);
    let buffer = [
        core(0b0011),
        core(0b1100),
        record(1, &[]),
        cache(1, 48 << 10),
        cache(1, 32 << 10),
        cache(2, 1 << 20),
        cache(2, 1 << 20),
        cache(3, 32 << 20),
        record(3, &[]),
        // A relationship nobody reads counts for nothing.
        record(4, &[]),
    ]
    .concat();
    let mut cpu = Cpu::default();
    read_topology(&buffer, &mut cpu);
    assert_eq!(
        (cpu.sockets, cpu.cores, cpu.threads, cpu.numa_nodes),
        (Some(1), Some(2), Some(4), Some(1))
    );
    assert_eq!(
        (cpu.l1_kib, cpu.l2_kib, cpu.l3_kib),
        (Some(80), Some(2048), Some(32 << 10))
    );

    // A record with a nonsense size ends the walk.
    let mut cpu = Cpu::default();
    read_topology(&[0, 0, 0, 0, 2, 0, 0, 0], &mut cpu);
    assert_eq!(cpu, Cpu::default());
}

// The real counter: an instance per disk, read after its baseline.
// The real machine: whatever it is, it has a processor with threads.
#[test]
fn the_processor_is_read_on_this_machine() {
    let cpu = cpu_facts();
    assert!(cpu.cores.is_some_and(|n| n > 0), "{cpu:?}");
    assert!(cpu.threads >= cpu.cores, "{cpu:?}");
    assert!(cpu.sockets.is_some_and(|n| n > 0), "{cpu:?}");
}
