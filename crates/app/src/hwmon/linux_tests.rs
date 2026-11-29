use super::*;

#[test]
fn the_processor_is_read_from_sysfs() {
    let root = tempfile::tempdir().unwrap();
    let put = |path: &str, text: &str| {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    // One socket, one core, two threads sharing every cache.
    for thread in ["cpu0", "cpu1"] {
        put(&format!("cpu/{thread}/topology/physical_package_id"), "0\n");
        put(&format!("cpu/{thread}/topology/core_id"), "0\n");
        for (index, level, kind, size) in [
            ("index0", "1", "Data", "48K"),
            ("index1", "1", "Instruction", "32K"),
            ("index2", "2", "Unified", "1024K"),
            ("index3", "3", "Unified", "32M"),
        ] {
            put(&format!("cpu/{thread}/cache/{index}/level"), level);
            put(&format!("cpu/{thread}/cache/{index}/type"), kind);
            put(&format!("cpu/{thread}/cache/{index}/size"), size);
            put(
                &format!("cpu/{thread}/cache/{index}/shared_cpu_list"),
                "0-1",
            );
        }
    }
    put("cpu/cpufreq/policy0", "not a thread");
    put("cpu/cpu0/cpufreq/cpuinfo_max_freq", "5600000\n");
    put("cpu/cpu0/cpufreq/amd_pstate_nominal_freq", "4400000\n");
    put("node/node0/x", "");
    let mut cpu = Cpu::default();
    read_cpu_sysfs(
        &root.path().join("cpu"),
        &root.path().join("node"),
        &mut cpu,
    );
    assert_eq!(
        cpu,
        Cpu {
            sockets: Some(1),
            cores: Some(1),
            threads: Some(2),
            base_mhz: Some(4400),
            max_mhz: Some(5600),
            l1_kib: Some(80),
            l2_kib: Some(1024),
            l3_kib: Some(32 << 10),
            numa_nodes: Some(1),
            ..Default::default()
        }
    );
}

#[test]
fn modules_are_read_from_udev_s_record() {
    let record = "I:123\nE:MEMORY_ARRAY_LOCATION=System Board\n\
            E:MEMORY_DEVICE_0_PRESENT=1\nE:MEMORY_DEVICE_0_SIZE=34359738368\n\
            E:MEMORY_DEVICE_0_TYPE=DDR5\nE:MEMORY_DEVICE_0_SPEED_MTS=6400\n\
            E:MEMORY_DEVICE_0_CONFIGURED_SPEED_MTS=6000\n\
            E:MEMORY_DEVICE_0_CONFIGURED_VOLTAGE=1100\n\
            E:MEMORY_DEVICE_0_MANUFACTURER=CORSAIR\n\
            E:MEMORY_DEVICE_0_PART_NUMBER=CMK64\n\
            E:MEMORY_DEVICE_0_BANK_LOCATOR=P0 CHANNEL A\n\
            E:MEMORY_DEVICE_0_LOCATOR=DIMM 1\n\
            E:MEMORY_DEVICE_1_PRESENT=0\nE:MEMORY_DEVICE_1_LOCATOR=DIMM 2\n";
    assert_eq!(
        parse_udev_memory(record),
        [MemoryModule {
            maker: "CORSAIR".to_string(),
            part: "CMK64".to_string(),
            slot: "P0 CHANNEL A / DIMM 1".to_string(),
            bytes: 32 << 30,
            kind: Some("DDR5".to_string()),
            configured_mts: Some(6000),
            rated_mts: Some(6400),
            configured_millivolts: Some(1100),
        }]
    );
    assert!(parse_udev_memory("").is_empty());
}

#[test]
fn meminfo_reads_kilobytes_as_bytes_and_ignores_lookalikes() {
    let m = parse_meminfo(
        "MemTotal:       62318280 kB\nMemAvailable:   48633928 kB\n\
             Cached:         41600396 kB\nSwapCached:            8 kB\n\
             SwapTotal:       8388604 kB\nSwapFree:        8388596 kB\n",
    );
    assert_eq!(m.total, 62318280 * 1024);
    assert_eq!(m.available, 48633928 * 1024);
    // SwapCached must not land in `cached`.
    assert_eq!(m.cached, 41600396 * 1024);
    assert_eq!(m.swap_total - m.swap_free, 8 * 1024);
}

// An R9700 behind the chipset: its own link reads 5.0 x16, and the slot's
// four lanes show only further up the path.
#[test]
fn the_link_is_the_slowest_hop_up_to_the_cpu() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("pci0000:00");
    let chain = [
        "0000:00:02.1",
        "0000:0c:00.0",
        "0000:0d:00.0",
        "0000:14:00.0",
    ];
    let hops = [
        ("16.0 GT/s PCIe", "4"),
        ("16.0 GT/s PCIe", "4"),
        ("32.0 GT/s PCIe", "16"),
        ("32.0 GT/s PCIe", "16"),
    ];
    let mut at = root;
    for (name, (speed, width)) in chain.iter().zip(hops) {
        at = at.join(name);
        std::fs::create_dir_all(&at).unwrap();
        for kind in ["current", "max"] {
            std::fs::write(at.join(format!("{kind}_link_speed")), speed).unwrap();
            std::fs::write(at.join(format!("{kind}_link_width")), width).unwrap();
        }
    }
    let mut gpu = PhysicalGpu::default();
    read_path(&mut gpu, &at);
    let four_lanes = PcieLink {
        generation: 4,
        width: 4,
    };
    assert_eq!(
        (gpu.link, gpu.max_link),
        (Some(four_lanes), Some(four_lanes))
    );
    assert_eq!(gpu.switches, Some(1));

    assert_eq!(parse_link("Unknown", "4"), None);
    assert_eq!(parse_link("16.0 GT/s PCIe", "0"), None);
}

#[test]
fn pci_name_stays_inside_its_vendor() {
    let ids = "\
1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\
\t13c0  Granite Ridge [Radeon Graphics]\n\
\t\t1458 d000  A subsystem line\n\
\t7551  Navi 48 [Radeon AI PRO R9700]\n\
10de  NVIDIA Corporation\n\
\t13c0  GM204 [GeForce GTX 980]\n";
    assert_eq!(
        pci_name(ids, 0x1002, 0x7551).as_deref(),
        Some("Navi 48 [Radeon AI PRO R9700]")
    );
    // 13c0 exists under both vendors.
    assert_eq!(
        pci_name(ids, 0x10de, 0x13c0).as_deref(),
        Some("GM204 [GeForce GTX 980]")
    );
    // 7551 is AMD's: it must not be found by reading on past NVIDIA's block.
    assert_eq!(pci_name(ids, 0x10de, 0x7551), None);
    assert_eq!(
        marketing_name("Navi 48 [Radeon AI PRO R9700]"),
        "Radeon AI PRO R9700"
    );
    assert_eq!(marketing_name("Some Card"), "Some Card");
}

/// A fake `/sys/class/drm` with one card of each kind.
fn fake_drm(root: &Path) {
    for (card, driver, address) in [
        ("card1", "nvidia", "0000:01:00.0"),
        ("card2", "amdgpu", "0000:12:00.0"),
        ("card3", "amdgpu", "0000:7b:00.0"),
    ] {
        // As in sysfs: `device` is a symlink to the PCI device, whose
        // directory name is its address.
        let pci = root.join("pci").join(address);
        std::fs::create_dir_all(&pci).unwrap();
        std::fs::create_dir_all(root.join(card)).unwrap();
        let dev = root.join(card).join("device");
        std::os::unix::fs::symlink(&pci, &dev).unwrap();
        let target = root.join("drivers").join(driver);
        std::fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, dev.join("driver")).unwrap();
        std::fs::write(dev.join("vendor"), "0x1002\n").unwrap();
    }
    // A connector directory: named like a card, but not one.
    std::fs::create_dir_all(root.join("card2-DP-1")).unwrap();
    let write = |card: &str, file: &str, value: &str| {
        std::fs::write(root.join(card).join("device").join(file), value).unwrap();
    };
    write("card2", "device", "0x7551\n");
    write("card2", "gpu_busy_percent", "82\n");
    write("card2", "mem_busy_percent", "86\n");
    write("card2", "mem_info_vram_used", "17179869184\n");
    write("card2", "mem_info_vram_total", "34359738368\n");
    write("card2", "mem_info_gtt_used", "0\n");
    write("card2", "mem_info_gtt_total", "34359738368\n");
    // The integrated one: no mem_busy_percent, no GTT total.
    write("card3", "device", "0x13c0\n");
    write("card3", "gpu_busy_percent", "0\n");
    write("card3", "mem_info_gtt_used", "5\n");
}

#[test]
fn amd_cards_are_found_by_driver_and_missing_files_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    fake_drm(dir.path());
    let ids = "1002  AMD\n\t7551  Navi 48 [Radeon AI PRO R9700]\n";
    let cards = amd_cards(dir.path(), ids);

    // The nvidia card and the connector are skipped; card order is kept.
    let gpus: Vec<&PhysicalGpu> = cards.iter().map(|c| c.gpu.as_ref().unwrap()).collect();
    let titles: Vec<&str> = gpus.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(titles, ["Radeon AI PRO R9700", "AMD GPU 1002:13c0"]);
    let pci: Vec<&str> = gpus.iter().map(|g| g.pci.as_str()).collect();
    assert_eq!(pci, ["12:00.0", "7b:00.0"]);
    assert_eq!(gpus[0].vram_mib, 32768);
}
