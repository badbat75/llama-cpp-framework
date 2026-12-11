//! BL4c (review defect 2): a `Bind` choice with `Port = 0` is refused at start on the
//! real path, `listen::load_setting` (the call `pai-bff`'s start makes before it
//! serves; it maps the refusal to `bff-listen-invalid`). The core refuses it only in
//! `bff_cfg::listen_set_over`, which the service never calls. The file is a tempdir.

use pai_bff::listen::{self, ListenError};

/// A `Bind` with `Port = 0` names no port the service can serve (each socket would
/// take its own): the file is refused with the value that was refused.
#[test]
fn bl4c_2_a_bind_with_port_zero_is_refused_at_start() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("bff.ini");
    std::fs::write(&path, "[Bff]\nBind = localhost\nPort = 0\n").expect("write bff.ini");
    assert_eq!(
        listen::load_setting(&path).map(|_| ()),
        Err(ListenError::Invalid("0".into()))
    );
}
