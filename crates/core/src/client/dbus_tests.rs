use super::{DeviceRow, InstanceRow, NodeGpuRow, NodeInfoRow};
use zbus::zvariant::Type;

/// The row `Instances` answers, as the client reads it: one D-Bus struct
/// `(s id, s engine, s server_profile, q port, as profile_tags,
/// as instance_tags, s label, s instance_profile, s hostname, s display,
/// s bind, b dynamicPort)`, the list `a(sssqasassssssb)`. Slice 13 puts the
/// server profile after the engine: a client that reads five fields never
/// learns the name, and the only name left to it is the id, which is not
/// the file the instance reads. Slice IL1 puts the label last, as `s`: the
/// bus has no null, so the empty string carries "this instance has no
/// label", the reading every other text of the row already has. IP4b
/// appends the instance profile and the host the same way, each the empty
/// string when the section names none. UL1b appends the display name the
/// same way, at the end: the label, else `<engine> :<port>`, so a client of
/// an older row reads the fields it knows and never moves.
#[test]
fn the_instances_row_is_the_struct_with_the_server_profile() {
    assert_eq!(
        <InstanceRow as Type>::SIGNATURE.to_string(),
        "(sssqasassssssbas)",
        "the row is a struct of two strings, the profile, a uint16, two arrays of \
         strings, the label, the instance profile, the host, the display name, the bind \
         choice and the dynamic port flag (BL3b)"
    );
}

/// The row of the device list (G2, ARCHITECTURE.md 1, "Wire"): one row of
/// the `a(ssstt)` `Devices()` answers, the id `device` takes, the product
/// name, the backend and the two sizes as uint64. The sizes are `t`, not
/// `q` or `i`: a card's total in MiB grows past a uint16, and a signed type
/// has no reading for a device with no memory.
#[test]
fn the_devices_row_is_the_struct_of_the_wire() {
    assert_eq!(
        <DeviceRow as Type>::SIGNATURE.to_string(),
        "(ssstt)",
        "the row is a struct of three strings and two uint64"
    );
}

/// The whole reply, widened by R1 (ARCHITECTURE.md (1) "The node
/// inventory", slice R1 "Wire"): `(t probed_at, a(ssstt) devices,
/// t ram_mib, u cpu_threads)`. The RAM is `t` like the card sizes; the
/// thread count is `u`, a uint32, the width the bff's `cpuThreads` reads.
/// Additive at the end, so a reader of the list alone reads the fields it
/// knows and never moves.
#[test]
fn the_devices_reply_is_the_list_with_the_inventory() {
    assert_eq!(
        <(u64, Vec<DeviceRow>, u64, u32) as Type>::SIGNATURE.to_string(),
        "(ta(ssstt)tu)",
        "the probe's moment, the rows, the MiB of RAM, the thread count"
    );
}

/// The row of the node's GPU list (AN3, `ARCHITECTURE.md` "About and node
/// info"): `(s pci, s vendor, s name, s driver, s version, b has_vulkan,
/// s v_driver, s v_info)`, the list `a(sssssbss)`. Every text is `s` and
/// never a variant: the bus has no null, so the empty string carries "the
/// host did not answer this", and the Vulkan pair needs its own `b`
/// because an empty driver name is not the same as no Vulkan device.
#[test]
fn the_node_gpu_row_is_the_struct_of_the_wire() {
    assert_eq!(
        <NodeGpuRow as Type>::SIGNATURE.to_string(),
        "(sssssbss)",
        "the five texts, the Vulkan flag, then the Vulkan driver and its info: no memory fields (M7)"
    );
}

/// The whole `NodeInfo()` reply: `(s name, s version, s kernel,
/// s vulkan, a(sssssbss) gpus)`. The three OS texts, the one Vulkan word
/// (`ok`, `none` or `failed`), then the rows in the manager's order.
#[test]
fn the_node_info_reply_is_the_document_of_the_wire() {
    assert_eq!(
        <NodeInfoRow as Type>::SIGNATURE.to_string(),
        "(ssssa(sssssbss))",
        "the OS, the Vulkan word, then the GPU rows: no read moment (M7)"
    );
}

/// BL3b: the row of `Instances` appends `bind` (the canonical choice, the empty
/// string when unset) and `dynamicPort` (a boolean) after the display name, as
/// the bus appends every field (ARCHITECTURE.md "Bind addresses as a choice,
/// and a dynamic port", `Instances` rows): the signature is the row of today
/// with `s` and `b` at its end.
#[test]
fn bl3b_the_instances_row_appends_the_bind_and_the_dynamic_port() {
    let today = "sssqasasssss";
    assert_eq!(
        <InstanceRow as Type>::SIGNATURE.to_string(),
        format!("({today}sbas)"),
        "BL3b: the row is today's fields, then the bind (s) and the dynamic port (b)"
    );
}

/// S20b-2 (DEFECT 2): the id-drawing create's carrying verb, as the bus
/// carries its arguments: `CreateInstanceProfileNamedCarrying` `(s name,
/// s server_profile, s from, as carry)`, and its `As` form the same with the
/// principal first, `(s principal, s name, s server_profile, s from, as
/// carry)`. The round trip that proves the client rides these shapes lives
/// with the manager (`src/tests/dbus_client.rs`); this pin names the shapes
/// the wire document of `crates/core/src/client/dbus.rs` lists.
#[test]
fn s20b2_the_named_carrying_create_is_the_signature_of_the_wire() {
    assert_eq!(
        <(&str, &str, &str, &[&str]) as Type>::SIGNATURE.to_string(),
        "(sssas)",
        "the name, the server profile, the source and the carry list"
    );
    assert_eq!(
        <(&str, &str, &str, &str, &[&str]) as Type>::SIGNATURE.to_string(),
        "(ssssas)",
        "the principal first, then the four"
    );
}
