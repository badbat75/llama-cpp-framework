//! CL1: an import table the guard cannot read is an error, never "imports
//! nothing", or the package would go out with what that file needs missing.

use super::pe_imports;

const PE32_PLUS: u16 = 0x20B;
const PE32: u16 = 0x10B;
/// Where the image's one section is loaded, and the import table with it.
const TABLE: u32 = 0x1000;
const NAME: u32 = TABLE + 0x40;

/// An image of one section, whose import table, at `table`, has one entry,
/// its name at `name`.
fn image(magic: u16, table: u32, name: u32) -> Vec<u8> {
    const HEADER: usize = 0x40;
    const OPTIONAL: usize = HEADER + 24;
    const OPTIONAL_SIZE: usize = 240;
    const SECTION: usize = OPTIONAL + OPTIONAL_SIZE;
    const DATA: usize = 0x200;
    let mut image = vec![0u8; 2 * DATA];
    let mut put = |at: usize, bytes: &[u8]| image[at..at + bytes.len()].copy_from_slice(bytes);
    put(0x3C, &(HEADER as u32).to_le_bytes());
    put(HEADER + 6, &1u16.to_le_bytes()); // sections
    put(HEADER + 20, &(OPTIONAL_SIZE as u16).to_le_bytes());
    put(OPTIONAL, &magic.to_le_bytes());
    put(OPTIONAL + 112 + 8, &table.to_le_bytes()); // data directory 1
    for (field, value) in [DATA as u32, TABLE, DATA as u32, DATA as u32]
        .iter()
        .enumerate()
    {
        put(SECTION + 8 + 4 * field, &value.to_le_bytes());
    }
    put(DATA + 12, &name.to_le_bytes());
    put(DATA + 0x40, b"KERNEL32.dll\0");
    image
}

/// What `pe_imports` answers for a file `<test>.dll` of these bytes.
fn read(test: &str, bytes: &[u8]) -> Result<Vec<String>, String> {
    let dir = std::env::temp_dir().join(format!("xtask-pe-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{test}.dll"));
    std::fs::write(&file, bytes).unwrap();
    let answer = pe_imports(&file).map_err(|e| format!("{e:#}"));
    std::fs::remove_dir_all(&dir).unwrap();
    answer
}

#[test]
fn cl1_an_image_with_no_import_table_imports_nothing() {
    let one = read("one", &image(PE32_PLUS, TABLE, NAME)).unwrap();
    assert_eq!(one, ["KERNEL32.dll"], "the control");
    let none = read("none", &image(PE32_PLUS, 0, NAME)).unwrap();
    assert!(none.is_empty(), "{none:?}");
}

#[test]
fn cl1_a_32_bit_image_is_refused_by_name() {
    let said = read("old", &image(PE32, TABLE, NAME)).unwrap_err();
    assert!(said.contains("old.dll"), "{said}");
}

#[test]
fn cl1_an_import_table_that_cannot_be_read_is_refused_by_name() {
    const NOWHERE: u32 = 0x9000;
    let mut cut = image(PE32_PLUS, TABLE, NAME);
    cut.truncate(0x204);
    let passed: Vec<_> = [
        ("table", image(PE32_PLUS, NOWHERE, NAME)),
        ("name", image(PE32_PLUS, TABLE, NOWHERE)),
        ("cut", cut),
    ]
    .into_iter()
    .map(|(test, bytes)| (test, read(test, &bytes)))
    .filter(|(test, answer)| !matches!(answer, Err(said) if said.contains(&format!("{test}.dll"))))
    .collect();
    assert!(passed.is_empty(), "not refused by name: {passed:?}");
}
