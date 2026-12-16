//! Tests of `rekey.rs`: the map of profile ids (M1), the backups (M2) and the
//! fill of the node's models folder (M3). Every test works in a temp dir; no
//! test resolves the data root.

use super::*;
use pai_core::assign::render_profile;
use pai_core::ids::is_generated_id;
use pai_core::ini;
use pai_core::migrate_model::{migrate_model, OldFiles};
use pai_core::node_config::models_dir_setting;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const ID_A: [u8; 4] = [0x1a, 0x2b, 0x3c, 0x4d];
const ID_B: [u8; 4] = [0x5e, 0x6f, 0x7a, 0x8b];
const ID_C: [u8; 4] = [0x9c, 0x0d, 0x1e, 0x2f];

fn source(values: &[[u8; 4]]) -> impl Iterator<Item = [u8; 4]> + '_ {
    values.iter().copied()
}

fn put(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).expect("write fixture");
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("read back")
}

fn entries(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .expect("read dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect()
}

fn names(list: &[(String, String)]) -> Vec<&str> {
    list.iter().map(|(old, _)| old.as_str()).collect()
}

/// Restores a directory's write bit when dropped, so a red run leaves no
/// read-only temp dir behind.
#[cfg(unix)]
struct Writable(PathBuf);

#[cfg(unix)]
impl Drop for Writable {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

/// True when the tests run as root, which ignores the permission bits the chmod
/// tests depend on: those tests say so and return.
#[cfg(unix)]
fn running_as_root() -> bool {
    std::process::Command::new("id")
        .arg("-u")
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim() == "0")
        .unwrap_or(false)
}

// ---- M1: the map ----

/// M1.1: every non-generated profile of each kind gets a new id of its kind.
#[test]
fn m1_1_every_profile_gets_an_id() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    put(dir.path(), "models.ini", "[old-model]\nmodel = a.gguf\n");
    put(
        dir.path(),
        "instance-profiles.ini",
        "[old-inst]\nName = Inst\n",
    );
    let mut random = source(&[ID_A, ID_B, ID_C]);
    let map = draw_map(dir.path(), &dir.path().join("strata"), &mut random).expect("draw");
    assert_eq!(names(&map.server), ["old-server"]);
    assert_eq!(names(&map.model), ["old-model"]);
    assert_eq!(names(&map.instance), ["old-inst"]);
    let drawn = ["1a2b3c4d", "5e6f7a8b", "9c0d1e2f"];
    for (_, id) in map.server.iter().chain(&map.model).chain(&map.instance) {
        assert!(is_generated_id(id), "{id} is not an id");
        assert!(drawn.contains(&id.as_str()), "{id} was not drawn");
    }
}

/// M1.2: a random source that runs dry before every profile has an id refuses,
/// and writes no map.
#[test]
fn m1_2_dry_source_refuses_and_writes_no_map() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    let mut random = source(&[]);
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut random).is_err());
    assert!(!dir.path().join("rekey-map.ini").exists());
}

/// M1.3: a second call answers the same ids, from the map on disk.
#[test]
fn m1_3_second_call_answers_the_same_ids() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    let first =
        draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).expect("first draw");
    let text = read(&dir.path().join("rekey-map.ini"));
    let second = draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_B]))
        .expect("second draw");
    assert_eq!(second, first);
    assert_eq!(read(&dir.path().join("rekey-map.ini")), text);
}

/// M1.4: an existing map is read back and extended: its entries keep their
/// ids, and only the profile it does not name is drawn.
#[test]
fn m1_4_existing_map_is_extended_not_redrawn() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "rekey-map.ini",
        "[server]\nold-server = 0a0b0c0d\n",
    );
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    put(
        dir.path(),
        "server@new-server.ini",
        "[Server]\nName = New\n",
    );
    let map = draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).expect("draw");
    assert_eq!(map.server.len(), 2);
    assert!(map
        .server
        .contains(&("old-server".to_string(), "0a0b0c0d".to_string())));
    assert!(map
        .server
        .contains(&("new-server".to_string(), "1a2b3c4d".to_string())));
}

/// M1.5: a draw that clashes with an id of its kind already on the node is drawn again.
#[test]
fn m1_5_draw_clashing_with_an_existing_id_is_drawn_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    put(dir.path(), "server@1a2b3c4d.ini", "[Server]\nName = Held\n");
    let map = draw_map(
        dir.path(),
        &dir.path().join("strata"),
        &mut source(&[ID_A, ID_B]),
    )
    .expect("draw");
    assert_eq!(
        map.server,
        vec![("old-server".to_string(), "5e6f7a8b".to_string())]
    );
}

/// M1.6: two profiles of one kind never draw the same id: the map's own draws
/// are checked too.
#[test]
fn m1_6_map_own_draws_are_checked() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@old-a.ini", "[Server]\nName = A\n");
    put(dir.path(), "server@old-b.ini", "[Server]\nName = B\n");
    let map = draw_map(
        dir.path(),
        &dir.path().join("strata"),
        &mut source(&[ID_A, ID_A, ID_B]),
    )
    .expect("draw");
    let ids: BTreeSet<&str> = map.server.iter().map(|(_, id)| id.as_str()).collect();
    assert_eq!(map.server.len(), 2);
    assert_eq!(ids, BTreeSet::from(["1a2b3c4d", "5e6f7a8b"]));
}

/// M1.7: a draw is checked against the ids of its own kind only: a server
/// profile's id may equal a model profile's.
#[test]
fn m1_7_draw_is_checked_against_its_own_kind_only() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@1a2b3c4d.ini", "[Server]\nName = Held\n");
    put(dir.path(), "models.ini", "[old-model]\nmodel = a.gguf\n");
    let map = draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).expect("draw");
    assert_eq!(
        map.model,
        vec![("old-model".to_string(), "1a2b3c4d".to_string())]
    );
}

/// M1.8: a node with no profile to map draws nothing and writes no map.
#[test]
fn m1_8_nothing_to_map_writes_no_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@1a2b3c4d.ini", "[Server]\nName = Held\n");
    put(dir.path(), "models.ini", "[9f8e7d6c]\nmodel = a.gguf\n");
    put(
        dir.path(),
        "instance-profiles.ini",
        "[0a0b0c0d]\nName = Held\n",
    );
    let map = draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[])).expect("draw");
    assert_eq!(map, RekeyMap::default());
    assert!(!dir.path().join("rekey-map.ini").exists());
}

/// M1.9: a generated id is never mapped, the others are.
#[test]
fn m1_9_generated_ids_are_not_mapped() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@1a2b3c4d.ini", "[Server]\nName = Held\n");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    let map = draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_B])).expect("draw");
    assert_eq!(names(&map.server), ["old-server"]);
    assert_eq!(map.server[0].1, "5e6f7a8b");
}

/// M1.10: an instance profile's entry `[p/m]` adds no id of its own: the
/// source holds exactly one id for the profile and one for the model.
#[test]
fn m1_10_instance_entries_add_no_id() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "models.ini", "[old-model]\nmodel = a.gguf\n");
    put(
        dir.path(),
        "instance-profiles.ini",
        "[old-inst]\nName = Inst\n[old-inst/old-model]\n",
    );
    let map = draw_map(
        dir.path(),
        &dir.path().join("strata"),
        &mut source(&[ID_A, ID_B]),
    )
    .expect("draw");
    assert_eq!(names(&map.instance), ["old-inst"]);
    assert_eq!(names(&map.model), ["old-model"]);
}

/// M1.11: the `[*]` global section of `models.ini` is no profile and is not mapped.
#[test]
fn m1_11_global_section_is_not_mapped() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "models.ini",
        "[*]\nctx-size = 4096\n[old-model]\nmodel = a.gguf\n",
    );
    let map = draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).expect("draw");
    assert_eq!(names(&map.model), ["old-model"]);
}

/// M1.12: a pool that cannot be read as text refuses, and writes no map.
#[test]
fn m1_12_unreadable_pool_refuses_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    fs::write(
        dir.path().join("instance-profiles.ini"),
        [0xff, 0xfe, b'\n'],
    )
    .expect("write fixture");
    let before = entries(dir.path());
    assert!(draw_map(
        dir.path(),
        &dir.path().join("strata"),
        &mut source(&[ID_A, ID_B])
    )
    .is_err());
    assert_eq!(entries(dir.path()), before);
}

/// M1.13: a map with a value that is no id refuses, and the map is left as it is.
#[test]
fn m1_13_malformed_map_refuses_and_is_left_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    put(
        dir.path(),
        "rekey-map.ini",
        "[server]\nold-server = NOT-AN-ID\n",
    );
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).is_err());
    assert_eq!(
        read(&dir.path().join("rekey-map.ini")),
        "[server]\nold-server = NOT-AN-ID\n"
    );
}

/// M1.14: a map that gives one id to two profiles of a kind refuses, and is
/// left as it is (assumed: the design's "the map never holds a clash").
#[test]
fn m1_14_map_with_a_clash_refuses_and_is_left_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@old-a.ini", "[Server]\nName = A\n");
    put(dir.path(), "server@old-b.ini", "[Server]\nName = B\n");
    put(
        dir.path(),
        "rekey-map.ini",
        "[server]\nold-a = 0a0b0c0d\nold-b = 0a0b0c0d\n",
    );
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).is_err());
    assert_eq!(
        read(&dir.path().join("rekey-map.ini")),
        "[server]\nold-a = 0a0b0c0d\nold-b = 0a0b0c0d\n"
    );
}

/// M1.15: a failed write (the temp file cannot be made in a read-only dir)
/// writes no map and leaves no file behind.
#[cfg(unix)]
#[test]
fn m1_15_failed_write_leaves_no_map() {
    use std::os::unix::fs::PermissionsExt;
    if running_as_root() {
        eprintln!("skipped: root ignores the mode bits");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    let before = entries(dir.path());
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).expect("chmod");
    let _restore = Writable(dir.path().to_path_buf());
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).is_err());
    assert_eq!(entries(dir.path()), before);
}

/// M1.16: profiles whose names clash ignoring case are left unmapped, and no
/// error is raised (assumed: both of the clashing names are unmapped, the
/// design says "that profile" without naming which); a profile whose name
/// clashes with nothing still gets its id.
#[test]
fn m1_16_case_clashing_names_are_left_unmapped() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "models.ini",
        "[Qwen]\nmodel = a.gguf\n[qwen]\nmodel = b.gguf\n[old-ok]\nmodel = c.gguf\n",
    );
    let map = draw_map(
        dir.path(),
        &dir.path().join("strata"),
        &mut source(&[ID_A, ID_B]),
    )
    .expect("draw");
    assert_eq!(names(&map.model), ["old-ok"]);
    assert!(is_generated_id(&map.model[0].1));
}

/// M1.17: a BOM at the start of a model pool refuses, and writes no map.
#[test]
fn m1_17_bom_in_a_pool_refuses_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "models.ini",
        "\u{feff}[old-model]\nmodel = a.gguf\n",
    );
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).is_err());
    assert!(!dir.path().join("rekey-map.ini").exists());
}

/// M1.18: a BOM at the start of a server profile refuses, and writes no map.
#[test]
fn m1_18_bom_in_a_server_profile_refuses_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "\u{feff}[Server]\nName = Old\n",
    );
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).is_err());
    assert!(!dir.path().join("rekey-map.ini").exists());
}

/// M1.19: a BOM at the start of the instance profile pool refuses, and writes no map.
#[test]
fn m1_19_bom_in_the_instance_pool_refuses_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "instance-profiles.ini", "\u{feff}[old-inst]\n");
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).is_err());
    assert!(!dir.path().join("rekey-map.ini").exists());
}

/// M1.21: a server file whose id is not a valid profile id (`server@a=b.ini`)
/// is neither mapped nor drawn for.
#[test]
fn m1_21_invalid_server_ids_are_not_mapped() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@a=b.ini", "[Server]\nName = Odd\n");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    let map = draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_B])).expect("draw");
    assert_eq!(names(&map.server), ["old-server"]);
}

/// M1.22: a map that names one old profile twice refuses, and is left as it is.
#[test]
fn m1_22_duplicated_old_key_refuses_and_is_left_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    let text = "[server]\nold-server = 0a0b0c0d\nold-server = 1a2b3c4d\n";
    put(dir.path(), "rekey-map.ini", text);
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).is_err());
    assert_eq!(read(&dir.path().join("rekey-map.ini")), text);
}

/// M1.23: a stale `rekey-map.ini.tmp` from a crash does not stop the run, and none is left.
#[test]
fn m1_23_stale_temp_file_does_not_stop_the_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(
        dir.path(),
        "server@old-server.ini",
        "[Server]\nName = Old\n",
    );
    put(dir.path(), "rekey-map.ini.tmp", "junk");
    let map = draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_A])).expect("draw");
    assert_eq!(names(&map.server), ["old-server"]);
    assert!(entries(dir.path()).iter().all(|n| !n.ends_with(".tmp")));
}

/// M1.24: a map whose chain sends `old-srv` to `1a2b3c4d`, a profile the map
/// names too, refuses, and the map on disk is left as it is.
#[test]
fn m1_24_chained_map_refuses_and_is_left_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@old-srv.ini", SERVER);
    put(dir.path(), "server@1a2b3c4d.ini", SERVER);
    let text = "[server]\nold-srv = 1a2b3c4d\n1a2b3c4d = 5e6f7a8b\n";
    put(dir.path(), "rekey-map.ini", text);
    assert!(draw_map(dir.path(), &dir.path().join("strata"), &mut source(&[ID_B])).is_err());
    assert_eq!(read(&dir.path().join("rekey-map.ini")), text);
}

// ---- M2: the backups ----

/// The engine's pool and record files that the migration backs up.
const BACKED: [&str; 4] = [
    "models.ini",
    "instance-profiles.ini",
    "instances.ini",
    "server@default.ini",
];

/// M2.1: each pool and record file that exists gets a `.pre-uuid` copy with its
/// bytes, and the node file is absent here, so it gets none.
#[test]
fn m2_1_backs_up_each_existing_file_byte_for_byte() {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in BACKED {
        put(dir.path(), name, &format!("[x]\nof = {name}\n"));
    }
    let node = dir.path().join("manager.ini");
    back_up(dir.path(), &node).expect("back up");
    for name in BACKED {
        let backup = dir.path().join(format!("{name}.pre-uuid"));
        assert_eq!(read(&backup), format!("[x]\nof = {name}\n"), "{name}");
    }
    let mut expected: BTreeSet<String> = BACKED.iter().map(|n| n.to_string()).collect();
    expected.extend(BACKED.iter().map(|n| format!("{n}.pre-uuid")));
    assert_eq!(entries(dir.path()), expected);
}

/// M2.2: the tag record, `models.ini.disabled`, `assignments.ini` and the old
/// `server@` backups are not backed up.
#[test]
fn m2_2_other_files_are_not_backed_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in [
        "model-tags.ini",
        "models.ini.disabled",
        "assignments.ini",
        "server@default.ini.bak",
        "server@default.ini.2.99.0",
    ] {
        put(dir.path(), name, "[x]\n");
    }
    back_up(dir.path(), &dir.path().join("manager.ini")).expect("back up");
    assert!(entries(dir.path())
        .iter()
        .all(|name| !name.ends_with(".pre-uuid")));
}

/// M2.3: a file that does not exist gets no backup, and no temp file is left.
#[test]
fn m2_3_missing_file_gets_no_backup() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "models.ini", "[x]\n");
    back_up(dir.path(), &dir.path().join("manager.ini")).expect("back up");
    assert_eq!(
        entries(dir.path()),
        BTreeSet::from(["models.ini".to_string(), "models.ini.pre-uuid".to_string()])
    );
}

/// M2.4: an existing backup is kept byte for byte, even when the live file has changed.
#[test]
fn m2_4_existing_backup_is_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    let node = dir.path().join("manager.ini");
    put(dir.path(), "models.ini", "OLD\n");
    back_up(dir.path(), &node).expect("first back up");
    put(dir.path(), "models.ini", "NEW\n");
    back_up(dir.path(), &node).expect("second back up");
    assert_eq!(read(&dir.path().join("models.ini.pre-uuid")), "OLD\n");
}

/// M2.5: a failed copy stops with an error and leaves no backup of that file.
#[test]
fn m2_5_failed_copy_stops_with_an_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    // A directory where the file should be: the copy cannot read it.
    fs::create_dir(dir.path().join("models.ini")).expect("mkdir");
    assert!(back_up(dir.path(), &dir.path().join("manager.ini")).is_err());
    assert!(!dir.path().join("models.ini.pre-uuid").exists());
}

/// M2.6: the backup keeps the file's permission bits.
#[cfg(unix)]
#[test]
fn m2_6_backup_keeps_the_file_mode() {
    use std::os::unix::fs::PermissionsExt;
    if running_as_root() {
        eprintln!("skipped: root ignores the mode bits");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "models.ini", "[x]\n");
    fs::set_permissions(
        dir.path().join("models.ini"),
        fs::Permissions::from_mode(0o640),
    )
    .expect("chmod");
    back_up(dir.path(), &dir.path().join("manager.ini")).expect("back up");
    let mode = fs::metadata(dir.path().join("models.ini.pre-uuid"))
        .expect("backup")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o640);
}

/// M2.7: with none of the files present, nothing is written.
#[test]
fn m2_7_no_files_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    back_up(dir.path(), &dir.path().join("manager.ini")).expect("back up");
    assert!(entries(dir.path()).is_empty());
}

/// M2.8: the node file is backed up beside itself, in its own directory, not
/// in the pools' directory.
#[test]
fn m2_8_node_file_is_backed_up_in_its_own_directory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sys = dir.path().join("sys");
    fs::create_dir(&sys).expect("mkdir");
    let node = sys.join("manager.ini");
    put(&sys, "manager.ini", "[Node]\n");
    back_up(dir.path(), &node).expect("back up");
    assert_eq!(read(&sys.join("manager.ini.pre-uuid")), "[Node]\n");
    assert!(!dir.path().join("manager.ini.pre-uuid").exists());
}

/// M2.9: a backup is never wider than its source: a 0600 file gives a 0600 backup.
#[cfg(unix)]
#[test]
fn m2_9_backup_is_never_wider_than_its_source() {
    use std::os::unix::fs::PermissionsExt;
    if running_as_root() {
        eprintln!("skipped: root ignores the mode bits");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "models.ini", "[x]\n");
    fs::set_permissions(
        dir.path().join("models.ini"),
        fs::Permissions::from_mode(0o600),
    )
    .expect("chmod");
    back_up(dir.path(), &dir.path().join("manager.ini")).expect("back up");
    let mode = fs::metadata(dir.path().join("models.ini.pre-uuid"))
        .expect("backup")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// M2.10: a server file whose id is not valid (`server@a=b.ini`) is not backed up.
#[test]
fn m2_10_invalid_server_ids_are_not_backed_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@a=b.ini", "[Server]\n");
    back_up(dir.path(), &dir.path().join("manager.ini")).expect("back up");
    assert!(!dir.path().join("server@a=b.ini.pre-uuid").exists());
}

/// M2.11: a stale `<name>.pre-uuid.tmp` from a crash does not stop the backup, and none is left.
#[test]
fn m2_11_stale_backup_temp_does_not_stop_the_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "models.ini", "x");
    put(dir.path(), "models.ini.pre-uuid.tmp", "junk");
    back_up(dir.path(), &dir.path().join("manager.ini")).expect("back up");
    assert_eq!(read(&dir.path().join("models.ini.pre-uuid")), "x");
    assert!(entries(dir.path()).iter().all(|n| !n.ends_with(".tmp")));
}

/// M2.12: once `rekey-map.ini` is in the directory the backups were taken before
/// the map was drawn, so a rerun backs nothing up: no `.pre-uuid` is written.
#[test]
fn m2_12_map_present_means_no_backup_on_a_rerun() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "models.ini", "[x]\n");
    put(dir.path(), "server@default.ini", "[Server]\n");
    put(dir.path(), "rekey-map.ini", "[server]\n");
    put(dir.path(), "manager.ini", "[Node]\n");
    let before = entries(dir.path());
    back_up(dir.path(), &dir.path().join("manager.ini")).expect("back up");
    assert_eq!(entries(dir.path()), before);
}

// ---- M3: the fill of the node's models folder ----

/// Writes the chain that makes `server` the default instance's server profile:
/// `instances.ini` names the instance profile `pd`, which names `server`, and the
/// server profile file holds `folder`.
fn default_runs(dir: &Path, server: &str, folder: &Path) {
    put(dir, "instances.ini", "[default]\nInstanceProfile = pd\n");
    put(
        dir,
        "instance-profiles.ini",
        &format!("[pd]\nName = PD\nServerProfile = {server}\n"),
    );
    put(
        dir,
        &format!("server@{server}.ini"),
        &format!("[Server]\nModelsDir = {}\n", folder.display()),
    );
}

/// An old folder that exists and holds a file, so it is not empty.
fn filled_folder(dir: &Path) -> PathBuf {
    let folder = dir.join("engine-models");
    fs::create_dir(&folder).expect("mkdir");
    fs::write(folder.join("model.gguf"), "x").expect("fixture");
    folder
}

/// M3.1: the folder of the server profile the default instance runs fills `[Node] ModelsDir`.
#[test]
fn m3_1_default_instance_folder_is_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("models-a");
    default_runs(dir.path(), "srv1", &folder);
    let node = dir.path().join("manager.ini");
    let fill = fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    assert_eq!(fill.dir, folder);
    assert!(fill.conflicts.is_empty());
    let got = models_dir_setting(&read(&node)).expect("[Node] ModelsDir");
    assert_eq!(got.dir, folder);
    assert_eq!(got.reason, None);
}

/// M3.2: the default instance's folder wins, and each other server profile whose
/// folder differs is listed as a conflict.
#[test]
fn m3_2_other_folders_are_listed_as_conflicts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (a, b) = (dir.path().join("models-a"), dir.path().join("models-b"));
    default_runs(dir.path(), "srv1", &a);
    put(
        dir.path(),
        "server@srv2.ini",
        &format!("[Server]\nModelsDir = {}\n", b.display()),
    );
    let fill = fill_models_dir(
        dir.path(),
        &dir.path().join("manager.ini"),
        &a,
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    assert_eq!(fill.dir, a);
    assert_eq!(fill.conflicts, vec![("srv2".to_string(), b)]);
}

/// M3.3: a blank `ModelsDir` is no line: with no line anywhere, the old folder
/// (when it exists and is not empty) is written.
#[test]
fn m3_3_blank_folder_is_no_line() {
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("unused"));
    put(dir.path(), "server@srv1.ini", "[Server]\nModelsDir =\n");
    let old = filled_folder(dir.path());
    let node = dir.path().join("manager.ini");
    let fill = fill_models_dir(dir.path(), &node, &old, &dir.path().join("default"))
        .expect("fill")
        .expect("the old folder");
    assert_eq!(fill.dir, old);
    assert_eq!(models_dir_setting(&read(&node)).expect("[Node]").dir, old);
}

/// M3.4: with no line anywhere, the old folder is written when it exists and is not empty.
#[test]
fn m3_4_no_line_writes_the_old_folder_when_not_empty() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@srv1.ini", "[Server]\nName = Old\n");
    let old = filled_folder(dir.path());
    let node = dir.path().join("manager.ini");
    let fill = fill_models_dir(dir.path(), &node, &old, &dir.path().join("default"))
        .expect("fill")
        .expect("the old folder");
    assert_eq!(fill.dir, old);
    assert_eq!(models_dir_setting(&read(&node)).expect("[Node]").dir, old);
}

/// M3.5: with no line anywhere and no old folder on disk, nothing is written.
#[test]
fn m3_5_no_line_and_no_old_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@srv1.ini", "[Server]\nName = Old\n");
    let node = dir.path().join("manager.ini");
    let missing = dir.path().join("engine-models");
    assert!(
        fill_models_dir(dir.path(), &node, &missing, &dir.path().join("default"))
            .expect("fill")
            .is_none()
    );
    assert!(!node.exists());
}

/// M3.6: with no line anywhere and an empty old folder, nothing is written.
#[test]
fn m3_6_no_line_and_empty_old_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@srv1.ini", "[Server]\nName = Old\n");
    let old = dir.path().join("engine-models");
    fs::create_dir(&old).expect("mkdir");
    let node = dir.path().join("manager.ini");
    assert!(
        fill_models_dir(dir.path(), &node, &old, &dir.path().join("default"))
            .expect("fill")
            .is_none()
    );
    assert!(!node.exists());
}

/// M3.7: a default instance that runs `embedding` beside another `server@default.ini`
/// fills from `embedding`'s folder, and lists `default`'s folder as the conflict.
#[test]
fn m3_7_default_file_is_not_the_default_profile() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (d, e) = (dir.path().join("models-d"), dir.path().join("models-e"));
    put(
        dir.path(),
        "server@default.ini",
        &format!("[Server]\nModelsDir = {}\n", d.display()),
    );
    default_runs(dir.path(), "embedding", &e);
    let fill = fill_models_dir(
        dir.path(),
        &dir.path().join("manager.ini"),
        &d,
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    assert_eq!(fill.dir, e);
    assert_eq!(fill.conflicts, vec![("default".to_string(), d)]);
}

/// M3.8: when the default instance's server profile does not exist, the first
/// instance in record order that resolves gives the folder.
#[test]
fn m3_8_first_resolving_instance_is_the_fallback() {
    let dir = tempfile::tempdir().expect("tempdir");
    let b = dir.path().join("models-b");
    put(
        dir.path(),
        "instances.ini",
        "[default]\nInstanceProfile = pd\n[b]\nInstanceProfile = pb\n",
    );
    put(
        dir.path(),
        "instance-profiles.ini",
        "[pd]\nServerProfile = gone\n[pb]\nServerProfile = srv2\n",
    );
    put(
        dir.path(),
        "server@srv2.ini",
        &format!("[Server]\nModelsDir = {}\n", b.display()),
    );
    let fill = fill_models_dir(
        dir.path(),
        &dir.path().join("manager.ini"),
        &dir.path().join("x"),
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    assert_eq!(fill.dir, b);
}

/// M3.9: with no instance file, the first server profile by id gives the folder.
#[test]
fn m3_9_first_server_profile_by_id_is_the_last_fallback() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (a, b) = (dir.path().join("models-a"), dir.path().join("models-b"));
    put(
        dir.path(),
        "server@srv-b.ini",
        &format!("[Server]\nModelsDir = {}\n", b.display()),
    );
    put(
        dir.path(),
        "server@srv-a.ini",
        &format!("[Server]\nModelsDir = {}\n", a.display()),
    );
    let fill = fill_models_dir(
        dir.path(),
        &dir.path().join("manager.ini"),
        &dir.path().join("x"),
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    assert_eq!(fill.dir, a);
    assert_eq!(fill.conflicts, vec![("srv-b".to_string(), b)]);
}

/// M3.10: a node file that already has the key is not rewritten.
#[test]
fn m3_10_node_file_with_the_key_is_not_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("models-a"));
    let node = dir.path().join("manager.ini");
    let text = format!(
        "[Node]\nModelsDir = {}\n",
        dir.path().join("kept").display()
    );
    put(dir.path(), "manager.ini", &text);
    assert!(fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default")
    )
    .expect("fill")
    .is_none());
    assert_eq!(read(&node), text);
}

/// M3.11: the other sections of the node file are kept as they are.
#[test]
fn m3_11_other_sections_of_the_node_file_are_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("models-a");
    default_runs(dir.path(), "srv1", &folder);
    let node = dir.path().join("manager.ini");
    put(dir.path(), "manager.ini", "[Other]\nKey = 1\n");
    fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    let text = read(&node);
    assert_eq!(
        ini::section_keys(&text, "Other"),
        vec![("Key".to_string(), "1".to_string())]
    );
    assert_eq!(models_dir_setting(&text).expect("[Node]").dir, folder);
}

/// M3.12: a failed write stops with an error and leaves no file behind.
#[test]
fn m3_12_failed_write_stops_with_an_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("models-a"));
    // A directory where the node file should be: the rename cannot replace it.
    let node = dir.path().join("manager.ini");
    fs::create_dir(&node).expect("mkdir");
    assert!(fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default")
    )
    .is_err());
    assert_eq!(
        entries(dir.path()),
        BTreeSet::from([
            "instances.ini".to_string(),
            "instance-profiles.ini".to_string(),
            "server@srv1.ini".to_string(),
            "manager.ini".to_string(),
            "engine-models".to_string(),
        ])
    );
}

/// M3.13: a resume after the write writes nothing.
#[test]
fn m3_13_resume_after_the_write_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("models-a"));
    let node = dir.path().join("manager.ini");
    let old = filled_folder(dir.path());
    fill_models_dir(dir.path(), &node, &old, &dir.path().join("default"))
        .expect("first fill")
        .expect("a folder to fill");
    let text = read(&node);
    assert!(
        fill_models_dir(dir.path(), &node, &old, &dir.path().join("default"))
            .expect("resume")
            .is_none()
    );
    assert_eq!(read(&node), text);
}

/// M3.14: the fill keeps the mode of an existing `manager.ini`.
#[cfg(unix)]
#[test]
fn m3_14_fill_keeps_the_node_file_mode() {
    use std::os::unix::fs::PermissionsExt;
    if running_as_root() {
        eprintln!("skipped: root ignores the mode bits");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("models-a"));
    let node = dir.path().join("manager.ini");
    put(dir.path(), "manager.ini", "[Other]\nKey = 1\n");
    fs::set_permissions(&node, fs::Permissions::from_mode(0o640)).expect("chmod");
    fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    let mode = fs::metadata(&node).expect("node").permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
}

/// M3.15: a BOM at the start of `manager.ini` refuses, and the file is left as it is.
#[test]
fn m3_15_bom_in_the_node_file_refuses_and_is_left_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("models-a"));
    let node = dir.path().join("manager.ini");
    let text = "\u{feff}[Other]\nKey = 1\n";
    put(dir.path(), "manager.ini", text);
    assert!(fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default")
    )
    .is_err());
    assert_eq!(read(&node), text);
}

/// M3.16: a BOM at the start of `instances.ini` refuses, and writes no node file.
#[test]
fn m3_16_bom_in_instances_ini_refuses_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("models-a"));
    put(
        dir.path(),
        "instances.ini",
        "\u{feff}[default]\nInstanceProfile = pd\n",
    );
    let node = dir.path().join("manager.ini");
    assert!(fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default")
    )
    .is_err());
    assert!(!node.exists());
}

/// M3.17: a CRLF `manager.ini` keeps every other byte; only the key's lines are added.
#[test]
fn m3_17_crlf_node_file_keeps_every_other_byte() {
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("models-a"));
    let node = dir.path().join("manager.ini");
    put(dir.path(), "manager.ini", "[Other]\r\nKey = 1\r\n");
    fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    let text = read(&node);
    assert!(text.starts_with("[Other]\r\nKey = 1\r\n"), "{text:?}");
    assert!(
        !text.replace("\r\n", "").contains('\n'),
        "a bare LF in {text:?}"
    );
}

/// M3.18: a stale `manager.ini.tmp` from a crash does not stop the fill, and none is left.
#[test]
fn m3_18_stale_temp_file_does_not_stop_the_fill() {
    let dir = tempfile::tempdir().expect("tempdir");
    default_runs(dir.path(), "srv1", &dir.path().join("models-a"));
    put(dir.path(), "manager.ini.tmp", "junk");
    let node = dir.path().join("manager.ini");
    fill_models_dir(
        dir.path(),
        &node,
        &filled_folder(dir.path()),
        &dir.path().join("default"),
    )
    .expect("fill")
    .expect("a folder to fill");
    assert!(models_dir_setting(&read(&node)).is_some());
    assert!(entries(dir.path()).iter().all(|n| !n.ends_with(".tmp")));
}

// ---- M4: the apply of the map ----

const MODELS: &str = "[old-model]\nmodel = a.gguf\n[old-model2]\nmodel = b.gguf\n";
const PROFILES: &str = "[old-inst]\nServerProfile = old-srv\n[old-inst/old-model]\nload-on-startup = true\n[old-inst/old-model2]\nctx-size = 8192\n[old-inst2]\nServerProfile = old-srv2\n[old-inst2/old-model]\nctx-size = 2048\n";
const INSTANCES: &str = "[default]\nInstanceProfile = old-inst\nPort = 8581\n[inst-b]\nInstanceProfile = old-inst2\nPort = 8582\n";
const SERVER: &str = "[Server]\nThreads = 4\n";

fn map_text(map: &RekeyMap) -> String {
    let section = |name: &str, rows: &[(String, String)]| {
        let mut out = format!("[{name}]\n");
        for (old, new) in rows {
            out.push_str(&format!("{old} = {new}\n"));
        }
        out
    };
    section("server", &map.server)
        + &section("model", &map.model)
        + &section("instance", &map.instance)
}

/// The fixture's map: two server profiles, two model profiles, two instance profiles.
fn fixture_map() -> RekeyMap {
    let pairs = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        v.iter()
            .map(|(o, n)| (o.to_string(), n.to_string()))
            .collect()
    };
    RekeyMap {
        server: pairs(&[("old-srv", "1a2b3c4d"), ("old-srv2", "2b3c4d5e")]),
        model: pairs(&[("old-model", "5e6f7a8b"), ("old-model2", "6f7a8b9c")]),
        instance: pairs(&[("old-inst", "9c0d1e2f"), ("old-inst2", "a1b2c3d4")]),
    }
}

fn write_fixture(dir: &Path, models: &str) {
    put(dir, "models.ini", models);
    put(dir, "instance-profiles.ini", PROFILES);
    put(dir, "instances.ini", INSTANCES);
    put(dir, "server@old-srv.ini", SERVER);
    put(dir, "server@old-srv2.ini", SERVER);
    put(dir, "rekey-map.ini", &map_text(&fixture_map()));
}

/// Every regular file of `dir` with its bytes.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .expect("read dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_file())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read(&p).expect("read"))
        })
        .collect()
}

/// The render of instance profile `profile` from the pools in `dir`
/// (`pai_core::assign::render_profile`).
fn render_of(dir: &Path, profile: &str) -> String {
    render_profile(
        &read(&dir.join("models.ini")),
        &read(&dir.join("instance-profiles.ini")),
        profile,
    )
}

/// The file name a write or a group call is about, without a `.tmp` suffix.
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .trim_end_matches(".tmp")
        .to_string()
}

/// The group seam: records the names `set_group` is asked for, and errs on a
/// name that starts with `fail_on`.
struct GroupLog {
    names: RefCell<Vec<String>>,
    fail_on: Option<&'static str>,
}

impl GroupLog {
    fn new() -> Self {
        GroupLog {
            names: RefCell::new(Vec::new()),
            fail_on: None,
        }
    }
    fn failing(prefix: &'static str) -> Self {
        GroupLog {
            names: RefCell::new(Vec::new()),
            fail_on: Some(prefix),
        }
    }
}

impl FileGroup for GroupLog {
    fn set_group(&self, path: &Path, _group: &str) -> io::Result<()> {
        let name = file_name(path);
        self.names.borrow_mut().push(name.clone());
        if self.fail_on.is_some_and(|prefix| name.starts_with(prefix)) {
            return Err(io::Error::other("group refused"));
        }
        Ok(())
    }
}

/// Runs `apply_map` with the writer `write_rekeyed` over `group`, failing the
/// `fail_at`-th write (a crash before that write). Answers the result and the
/// names of the files the writer was asked to write, in order.
fn apply_with(
    dir: &Path,
    map: &RekeyMap,
    group: &GroupLog,
    fail_at: Option<usize>,
) -> (io::Result<()>, Vec<String>) {
    let written = RefCell::new(Vec::new());
    let mut calls = 0usize;
    let mut write = |path: &Path, text: &str| -> io::Result<()> {
        calls += 1;
        written.borrow_mut().push(file_name(path));
        if fail_at == Some(calls) {
            return Err(io::Error::other("crash injected"));
        }
        write_rekeyed(path, text, group)
    };
    let result = apply_map(dir, map, &mut write);
    (result, written.into_inner())
}

/// M4.1: the renders of every instance profile are byte-identical before and
/// after the apply (the served names and the key sets are unchanged).
#[test]
fn m4_1_renders_are_byte_identical_before_and_after() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    let before = [
        render_of(dir.path(), "old-inst"),
        render_of(dir.path(), "old-inst2"),
    ];
    assert!(before.iter().all(|text| !text.is_empty()));
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("apply");
    let after = [
        render_of(dir.path(), "9c0d1e2f"),
        render_of(dir.path(), "a1b2c3d4"),
    ];
    assert_eq!(after, before);
}

/// M4.2: the five files are written in the design's order (the two server
/// profiles, then the pools and the record), and then the old server files and
/// the map are removed.
#[test]
fn m4_2_writes_in_order_then_removes_the_old_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    let (result, written) = apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None);
    result.expect("apply");
    assert_eq!(written.len(), 5, "{written:?}");
    assert!(
        written[..2].iter().all(|n| n.starts_with("server@")),
        "{written:?}"
    );
    assert_eq!(
        written[2..],
        ["instance-profiles.ini", "models.ini", "instances.ini"],
        "{written:?}"
    );
    assert!(!dir.path().join("server@old-srv.ini").exists());
    assert!(!dir.path().join("server@old-srv2.ini").exists());
    assert!(!dir.path().join("rekey-map.ini").exists());
}

/// M4.3: a crash before each of the writes, then a rerun, ends in the same bytes
/// as an uninterrupted apply.
#[test]
fn m4_3_crash_at_each_write_then_rerun_ends_in_the_same_bytes() {
    let reference = tempfile::tempdir().expect("tempdir");
    write_fixture(reference.path(), MODELS);
    let (result, written) = apply_with(reference.path(), &fixture_map(), &GroupLog::new(), None);
    result.expect("reference apply");
    assert_eq!(written.len(), 5, "one write per file (assumed)");
    let done = tree(reference.path());
    for n in 1..=written.len() {
        let dir = tempfile::tempdir().expect("tempdir");
        write_fixture(dir.path(), MODELS);
        assert!(
            apply_with(dir.path(), &fixture_map(), &GroupLog::new(), Some(n))
                .0
                .is_err(),
            "crash at write {n}"
        );
        // The old server files go only after every write, so a crash keeps them.
        assert_eq!(
            read(&dir.path().join("server@old-srv.ini")),
            SERVER,
            "crash at write {n}"
        );
        assert_eq!(
            read(&dir.path().join("server@old-srv2.ini")),
            SERVER,
            "crash at write {n}"
        );
        apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
            .0
            .expect("rerun");
        assert_eq!(tree(dir.path()), done, "rerun after a crash at write {n}");
    }
}

/// M4.4: a second apply with the same map changes nothing.
#[test]
fn m4_4_second_apply_changes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("first apply");
    let once = tree(dir.path());
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("second apply");
    assert_eq!(tree(dir.path()), once);
}

/// M4.5: the migration over the result changes nothing. The fixture's models
/// carry no placement key: `migrate_model` ran before this apply.
#[test]
fn m4_5_migrate_model_on_the_result_changes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("apply");
    let old = OldFiles {
        models: read(&dir.path().join("models.ini")),
        instance_profiles: read(&dir.path().join("instance-profiles.ini")),
        instances: read(&dir.path().join("instances.ini")),
        server_profiles: BTreeMap::from([
            (
                "1a2b3c4d".to_string(),
                read(&dir.path().join("server@1a2b3c4d.ini")),
            ),
            (
                "2b3c4d5e".to_string(),
                read(&dir.path().join("server@2b3c4d5e.ini")),
            ),
        ]),
        ..Default::default()
    };
    let new = migrate_model(&old);
    assert_eq!(new.models, old.models);
    assert_eq!(new.instance_profiles, old.instance_profiles);
    assert_eq!(new.instances, old.instances);
    assert_eq!(new.server_profiles, old.server_profiles);
}

/// M4.6: a leftover `server@<old>.ini` whose new file exists is removed, and the
/// new file is kept as it is.
#[test]
fn m4_6_leftover_old_server_file_is_removed_when_the_new_one_exists() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    put(
        dir.path(),
        "server@1a2b3c4d.ini",
        "[Server]\nName = Ours\nThreads = 8\n",
    );
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("apply");
    assert!(!dir.path().join("server@old-srv.ini").exists());
    assert_eq!(
        read(&dir.path().join("server@1a2b3c4d.ini")),
        "[Server]\nName = Ours\nThreads = 8\n"
    );
}

/// M4.7: a name already set in a server profile is kept.
#[test]
fn m4_7_a_name_already_set_is_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    put(
        dir.path(),
        "server@old-srv.ini",
        "[Server]\nName = Kept\nThreads = 4\n",
    );
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("apply");
    let keys = ini::section_keys(&read(&dir.path().join("server@1a2b3c4d.ini")), "Server");
    assert!(
        keys.contains(&("Name".to_string(), "Kept".to_string())),
        "{keys:?}"
    );
}

/// M4.8: models whose names clash ignoring case and that the map does not name
/// are left as they are.
#[test]
fn m4_8_unmapped_clashing_profiles_are_left_as_they_are() {
    let dir = tempfile::tempdir().expect("tempdir");
    let models = format!("{MODELS}[Qwen]\nmodel = a.gguf\n[qwen]\nmodel = b.gguf\n");
    write_fixture(dir.path(), &models);
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("apply");
    let text = read(&dir.path().join("models.ini"));
    assert!(
        text.contains("[Qwen]\nmodel = a.gguf\n[qwen]\nmodel = b.gguf\n"),
        "{text:?}"
    );
}

/// M4.9: the rewritten pools keep their modes (0644 for `models.ini`, 0600 for
/// `instance-profiles.ini`).
#[cfg(unix)]
#[test]
fn m4_9_rewritten_pools_keep_their_modes() {
    use std::os::unix::fs::PermissionsExt;
    if running_as_root() {
        eprintln!("skipped: root ignores the mode bits");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    fs::set_permissions(
        dir.path().join("models.ini"),
        fs::Permissions::from_mode(0o644),
    )
    .expect("chmod");
    fs::set_permissions(
        dir.path().join("instance-profiles.ini"),
        fs::Permissions::from_mode(0o600),
    )
    .expect("chmod");
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("apply");
    let mode = |name: &str| {
        fs::metadata(dir.path().join(name))
            .expect("pool")
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode("models.ini"), 0o644);
    assert_eq!(mode("instance-profiles.ini"), 0o600);
}

/// M4.10: a write that really fails inside (the group refuses a server file)
/// leaves no temporary file behind.
#[test]
fn m4_10_a_failed_write_leaves_no_tmp() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    let (result, _) = apply_with(
        dir.path(),
        &fixture_map(),
        &GroupLog::failing("server@"),
        None,
    );
    assert!(result.is_err());
    assert!(entries(dir.path())
        .iter()
        .all(|name| !name.ends_with(".tmp")));
}

/// M4.11: the group is asked for the server files only, never for a pool or the record.
#[test]
fn m4_11_the_group_is_asked_for_the_server_files_only() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    let group = GroupLog::new();
    apply_with(dir.path(), &fixture_map(), &group, None)
        .0
        .expect("apply");
    let mut asked = group.names.borrow().clone();
    asked.sort();
    assert_eq!(asked, ["server@1a2b3c4d.ini", "server@2b3c4d5e.ini"]);
}

/// A directory after a clean apply, and the tree it ends in.
fn applied() -> (tempfile::TempDir, BTreeMap<String, Vec<u8>>) {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("clean apply");
    let done = tree(dir.path());
    (dir, done)
}

/// M4.12: a crash between the removals (one of the two old server files gone,
/// the other and the map still there): a rerun ends in the same bytes, map gone.
#[test]
fn m4_12_crash_between_the_removals_ends_in_the_same_bytes() {
    let (dir, done) = applied();
    put(dir.path(), "server@old-srv2.ini", SERVER);
    put(dir.path(), "rekey-map.ini", &map_text(&fixture_map()));
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("rerun");
    assert_eq!(tree(dir.path()), done);
    assert!(!dir.path().join("rekey-map.ini").exists());
}

/// M4.13: every old server file gone, the map still there: a rerun ends in the
/// same bytes, and the map is gone.
#[test]
fn m4_13_all_old_files_removed_map_present_ends_in_the_same_bytes() {
    let (dir, done) = applied();
    put(dir.path(), "rekey-map.ini", &map_text(&fixture_map()));
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("rerun");
    assert_eq!(tree(dir.path()), done);
    assert!(!dir.path().join("rekey-map.ini").exists());
}

/// Runs `apply_map` with `map` over the fixture in `dir`, `map` written to the
/// map file too, and asserts it refuses before any write: the writer is never
/// called and every byte, the map's included, is kept.
fn assert_refused_before_any_write(dir: &Path, map: &RekeyMap) {
    put(dir, "rekey-map.ini", &map_text(map));
    let before = tree(dir);
    let (result, written) = apply_with(dir, map, &GroupLog::new(), None);
    assert!(result.is_err(), "the map was applied");
    assert!(
        written.is_empty(),
        "written before the refusal: {written:?}"
    );
    assert_eq!(tree(dir), before);
}

/// M4.14: a map that sends `old-srv` to `1a2b3c4d`, which the map names as an old
/// profile too, refuses before any write.
#[test]
fn m4_14_chained_map_refuses_before_any_write() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    put(dir.path(), "server@1a2b3c4d.ini", SERVER);
    let map = RekeyMap {
        server: vec![
            ("old-srv".to_string(), "1a2b3c4d".to_string()),
            ("1a2b3c4d".to_string(), "5e6f7a8b".to_string()),
        ],
        ..Default::default()
    };
    assert_refused_before_any_write(dir.path(), &map);
}

/// M4.15: a map value that is no generated id refuses before any write.
#[test]
fn m4_15_non_id_value_refuses_before_any_write() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    let map = RekeyMap {
        server: vec![("old-srv".to_string(), "NOT-AN-ID".to_string())],
        ..Default::default()
    };
    assert_refused_before_any_write(dir.path(), &map);
}

/// M4.16: two old profiles of one kind mapped to one id refuse before any write.
#[test]
fn m4_16_two_old_keys_on_one_id_refuse_before_any_write() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    let map = RekeyMap {
        server: vec![
            ("old-srv".to_string(), "1a2b3c4d".to_string()),
            ("old-srv2".to_string(), "1a2b3c4d".to_string()),
        ],
        ..Default::default()
    };
    assert_refused_before_any_write(dir.path(), &map);
}

/// M4.17: a new server file is 0640 whatever the mode of the old file it replaces
/// (`SERVER_MODE`), and the group is set on it.
#[cfg(unix)]
#[test]
fn m4_17_new_server_file_is_0640_whatever_the_old_mode() {
    use std::os::unix::fs::PermissionsExt;
    if running_as_root() {
        eprintln!("skipped: root ignores the mode bits");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    fs::set_permissions(
        dir.path().join("server@old-srv.ini"),
        fs::Permissions::from_mode(0o600),
    )
    .expect("chmod");
    let group = GroupLog::new();
    apply_with(dir.path(), &fixture_map(), &group, None)
        .0
        .expect("apply");
    let mode = fs::metadata(dir.path().join("server@1a2b3c4d.ini"))
        .expect("new file")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o640);
    assert!(group
        .names
        .borrow()
        .contains(&"server@1a2b3c4d.ini".to_string()));
}

/// M4.18: a `server@<new>.ini` with no `Name` key is not ours: the old file is
/// kept, and the new file is left as it is.
#[test]
fn m4_18_new_file_without_a_name_keeps_the_old_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    put(dir.path(), "server@1a2b3c4d.ini", "[Server]\nThreads = 8\n");
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("apply");
    assert_eq!(read(&dir.path().join("server@old-srv.ini")), SERVER);
    assert_eq!(
        read(&dir.path().join("server@1a2b3c4d.ini")),
        "[Server]\nThreads = 8\n"
    );
}

/// M4.19: a stale `*.tmp` beside each file the apply writes does not stop it, and
/// none is left.
#[test]
fn m4_19_stale_temp_files_do_not_stop_the_apply() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    for name in [
        "server@1a2b3c4d.ini",
        "server@2b3c4d5e.ini",
        "models.ini",
        "instance-profiles.ini",
        "instances.ini",
    ] {
        put(dir.path(), &format!("{name}.tmp"), "junk");
    }
    apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None)
        .0
        .expect("apply");
    assert!(dir.path().join("server@1a2b3c4d.ini").exists());
    assert!(entries(dir.path()).iter().all(|n| !n.ends_with(".tmp")));
}

/// M4.20: a pool or the record that is missing is not created by the apply.
#[test]
fn m4_20_missing_pools_and_record_are_not_created() {
    let dir = tempfile::tempdir().expect("tempdir");
    put(dir.path(), "server@old-srv.ini", SERVER);
    put(dir.path(), "server@old-srv2.ini", SERVER);
    put(dir.path(), "rekey-map.ini", &map_text(&fixture_map()));
    let (result, written) = apply_with(dir.path(), &fixture_map(), &GroupLog::new(), None);
    result.expect("apply");
    for name in ["models.ini", "instance-profiles.ini", "instances.ini"] {
        assert!(!written.iter().any(|w| w == name), "{name} was written");
        assert!(!dir.path().join(name).exists(), "{name} was created");
    }
}

// ---- M7: pending ----

/// The ids-only tree of the M7 unit tests: generated ids in every pool, one
/// server profile, the node file with no folder.
fn ids_tree(dir: &Path, server: &str) {
    put(dir, "models.ini", "[5e6f7a8b]\nmodel = a.gguf\n");
    put(
        dir,
        "instance-profiles.ini",
        "[9c0d1e2f]\nServerProfile = 1a2b3c4d\n",
    );
    put(
        dir,
        "instances.ini",
        "[default]\nInstanceProfile = 9c0d1e2f\nPort = 8581\n",
    );
    put(dir, "server@1a2b3c4d.ini", server);
    put(dir, "manager.ini", "[Node]\n");
}

/// M7.1: a leftover map makes the re-key pending.
#[test]
fn m7_1_leftover_map_is_pending() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_fixture(dir.path(), MODELS);
    assert!(pending(dir.path()).expect("pending"));
}

/// M7.2: ids only and no map: nothing is pending, and `pending` writes nothing.
#[test]
fn m7_2_ids_with_no_map_is_not_pending_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    ids_tree(dir.path(), "[Server]\nThreads = 4\n");
    let before = tree(dir.path());
    assert!(!pending(dir.path()).expect("pending"));
    assert_eq!(tree(dir.path()), before, "pending writes nothing");
}

/// M7.3: an unreadable pool (a byte order mark) is an error, not a quiet answer.
#[test]
fn m7_3_unreadable_pool_is_an_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    ids_tree(dir.path(), "[Server]\nThreads = 4\n");
    put(
        dir.path(),
        "models.ini",
        "\u{feff}[5e6f7a8b]\nmodel = a.gguf\n",
    );
    assert!(pending(dir.path()).is_err());
}
