//! A bff test that builds the router the service builds reads the version files
//! of every engine's package folder (`pai_core::bff_cfg::versions_dir_of`): on
//! this machine that is the real `/usr/share/private-ai/*/versions`, so a test
//! would change with what is installed. [`wrap`] points the data root at an
//! empty folder the returned `Connect` keeps alive, where no package is
//! installed, so such a router answers as a node with no version files.
//!
//! The data root is process-wide and the tests of a file run side by side, so
//! they share ONE folder while any of them is alive (a test that reads a path
//! under the root sees the same one for its whole run), and the last to finish
//! removes it. A test that installs engines hands its own root
//! (`strata_two_folders.rs`).

use pai_bff::Connect;
use std::sync::{Arc, Mutex, Weak};

/// The folder of the tests alive now, held weakly: the connects own it.
type Dir = tempfile::TempDir;
type Root = Arc<Dir>;
static LIVE: Mutex<Weak<Dir>> = Mutex::new(Weak::new());

/// `connect`, with the data root redirected to the shared empty folder it keeps alive.
pub fn wrap(connect: Connect) -> Connect {
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    let root: Root = match live.upgrade() {
        Some(root) => root,
        None => {
            let fresh = Arc::new(tempfile::tempdir().expect("tempdir"));
            pai_core::paths::redirect_for_tests(fresh.path());
            *live = Arc::downgrade(&fresh);
            fresh
        }
    };
    Arc::new(move |principal: Option<&str>| {
        let _owner = &root;
        connect(principal)
    })
}
