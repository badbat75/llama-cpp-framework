//! A bff test that builds the router the service builds reads the version files
//! of every engine's package folder (`pai_core::bff_cfg::versions_dir_of`): on
//! this machine that is the real `/usr/share/private-ai/*/versions`, so a test
//! would change with what is installed. [`redirect`] points the data root at an
//! empty folder, where no package is installed, so such a router answers as a
//! node with no version files; [`wrap`] is the same for a test that holds a
//! `Connect`.
//!
//! The data root is process-wide and the tests of a binary run side by side, so
//! the variable is set ONCE per binary (a `std::env::set_var` while other
//! threads read the environment is a race), to a fixed folder of this binary
//! under `CARGO_TARGET_TMPDIR`, emptied at that first call and never removed.
//! It is not a `tempfile` guard: the folder is the target dir's own scratch,
//! cleaned by the next run. A test that installs engines hands its own root
//! (`strata_two_folders.rs`).

use pai_bff::Connect;
use std::sync::OnceLock;

static ROOT: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Point the data root at this binary's empty folder (the first call only).
pub fn redirect() {
    ROOT.get_or_init(|| {
        let exe = std::env::current_exe().expect("current exe");
        let name = exe
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("exe name")
            .to_string();
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("bff-hermetic")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the data root");
        std::env::set_var("PRIVATE_AI_DATA_ROOT", &dir);
        assert_eq!(
            pai_core::paths::home_dir(),
            dir,
            "PRIVATE_AI_DATA_ROOT is not honoured: the test stops before reading a real path"
        );
        dir
    });
}

/// `connect`, after the data root is redirected: a pass-through.
#[allow(dead_code)] // a test binary that holds no `Connect` uses `redirect` alone
pub fn wrap(connect: Connect) -> Connect {
    redirect();
    connect
}
