//! CM9w-2: the delete by handle on real NTFS (Windows CI). The remover is called without the
//! path filter in front (`contained`), which would hide the check on the handle.

use super::*;
use crate::manager::remove_files::{HandleRemover, RemoveChild};
use crate::manager::windows::{SE_GROUP_ENABLED, SE_GROUP_USE_FOR_DENY_ONLY};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::process::Command;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenGroups, PSID, SID_AND_ATTRIBUTES, TOKEN_GROUPS, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// `FILE_SHARE_READ | FILE_SHARE_WRITE`: a holder that does not share delete.
const SHARE_NO_DELETE: u32 = 0x1 | 0x2;

/// `NT SERVICE\ALL SERVICES`.
const ALL_SERVICES: &str = "S-1-5-80-0";

/// The groups an instance's token carries besides [`ALL_SERVICES`] (NS6w): Everyone,
/// Authenticated Users, `SERVICE`, `BUILTIN\Users`.
const SERVICE_GROUPS: [&str; 4] = ["S-1-1-0", "S-1-5-11", "S-1-5-6", "S-1-5-32-545"];

fn icacls(path: &Path, args: &[&str]) {
    let done = Command::new("icacls")
        .arg(path)
        .args(args)
        .output()
        .expect("icacls");
    assert!(done.status.success(), "icacls {args:?}: {done:?}");
}

/// Replaces the object's rights: full control for the Administrators and the user running
/// the test, then `grants` (`SID:rights`), nothing inherited.
fn only(path: &Path, grants: &[String]) {
    let user = format!(
        "{}\\{}:F",
        std::env::var("USERDOMAIN").expect("USERDOMAIN"),
        std::env::var("USERNAME").expect("USERNAME")
    );
    let mut args = vec!["/inheritance:r", "/grant:r", "*S-1-5-32-544:F", &user];
    args.extend(grants.iter().map(String::as_str));
    icacls(path, &args);
}

/// The delete of `file` is refused for the services' rights, and the file is whole.
fn refused(root: &Path, file: &Path) {
    let out = HandleRemover(NtfsHandles)
        .run(root, &[file.to_path_buf()])
        .expect("the report");
    assert!(out.removed.is_empty(), "{out:?}");
    let reason = crate::strings::fill("remove-not-services-delete", &[&file.display().to_string()]);
    assert_eq!(out.failed, vec![(file.to_path_buf(), reason)]);
    assert_eq!(std::fs::read_to_string(file).expect("whole"), "gguf");
}

/// A temporary root spelled as its final path: `%TEMP%` may be an 8.3 name. The services may
/// modify what is in it, as in the default models folder, and so may the user running the
/// test: where `%TEMP%` gives nothing to inherit, the services' entry would be all there is.
fn root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let full = std::fs::canonicalize(dir.path()).expect("canonicalize");
    let full = full.to_str().expect("utf-8");
    let full = PathBuf::from(full.strip_prefix(r"\\?\").unwrap_or(full));
    let services = format!("*{ALL_SERVICES}:(OI)(CI)M");
    let user = format!(
        "{}\\{}:(OI)(CI)F",
        std::env::var("USERDOMAIN").expect("USERDOMAIN"),
        std::env::var("USERNAME").expect("USERNAME")
    );
    icacls(&full, &["/grant", &services, &user]);
    (dir, full)
}

fn place(file: &Path) {
    std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
    std::fs::write(file, "gguf").expect("place");
}

fn junction(link: &Path, target: &Path) {
    std::fs::create_dir_all(link.parent().expect("parent")).expect("mkdir");
    let done = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("mklink");
    assert!(done.status.success(), "mklink /J: {done:?}");
}

#[test]
fn a_file_and_the_folders_it_leaves_empty_go() {
    let (_dir, root) = root();
    let org = root.join("models").join("org");
    let file = org.join("repo").join("a.gguf");
    place(&file);
    let out = HandleRemover(NtfsHandles)
        .run(&root, std::slice::from_ref(&file))
        .expect("the report");
    assert_eq!(out.removed, vec![(file, 4)]);
    assert_eq!(out.dirs_removed, vec![org.join("repo"), org.clone()]);
    assert!(!org.exists() && root.join("models").is_dir());
}

#[test]
fn a_file_under_a_junction_stays() {
    let (_dir, root) = root();
    let outside = root.join("outside");
    place(&outside.join("x.gguf"));
    let models = root.join("real");
    junction(&models.join("models").join("link"), &outside);
    let file = models.join("models").join("link").join("x.gguf");
    let out = HandleRemover(NtfsHandles)
        .run(&models, std::slice::from_ref(&file))
        .expect("the report");
    assert!(out.removed.is_empty(), "{out:?}");
    assert_eq!(out.failed.len(), 1);
    assert!(outside.join("x.gguf").is_file());
}

#[test]
fn a_models_folder_that_is_a_junction_deletes_nothing() {
    let (_dir, root) = root();
    let real = root.join("real");
    place(&real.join("models").join("r").join("a.gguf"));
    let models = root.join("linked");
    junction(&models, &real);
    let file = models.join("models").join("r").join("a.gguf");
    let out = HandleRemover(NtfsHandles)
        .run(&models, std::slice::from_ref(&file))
        .expect("the report");
    assert!(out.removed.is_empty(), "{out:?}");
    assert_eq!(out.failed.len(), 1);
    assert!(real.join("models").join("r").join("a.gguf").is_file());
}

#[test]
fn a_file_held_without_delete_sharing_fails_and_stays() {
    let (_dir, root) = root();
    let file = root.join("models").join("r").join("a.gguf");
    place(&file);
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_NO_DELETE)
        .open(&file)
        .expect("hold");
    let out = HandleRemover(NtfsHandles)
        .run(&root, std::slice::from_ref(&file))
        .expect("the report");
    assert!(out.removed.is_empty(), "{out:?}");
    assert_eq!(out.failed.len(), 1);
    assert!(file.is_file());
}

#[test]
fn a_full_folder_stays() {
    let (_dir, root) = root();
    let repo = root.join("models").join("org").join("repo");
    place(&repo.join("a.gguf"));
    place(&repo.join("b.gguf"));
    let out = HandleRemover(NtfsHandles)
        .run(&root, &[repo.join("a.gguf")])
        .expect("the report");
    assert_eq!(out.removed.len(), 1, "{out:?}");
    assert!(out.dirs_removed.is_empty() && repo.join("b.gguf").is_file());
}

#[test]
fn a_junction_opened_as_a_folder_is_refused() {
    let (_dir, root) = root();
    let target = root.join("target");
    std::fs::create_dir_all(&target).expect("mkdir");
    let link = root.join("link");
    junction(&link, &target);
    let plain = NtfsHandles.open(&target, true).expect("the plain folder");
    assert!(NtfsHandles.is_at(&plain, &target));
    let opened = NtfsHandles.open(&link, true).expect("the junction itself");
    assert!(!NtfsHandles.is_at(&opened, &link));
}

#[test]
fn ns6w1_a_file_the_services_or_a_group_of_theirs_may_delete_goes() {
    let (_dir, root) = root();
    for sid in std::iter::once(ALL_SERVICES).chain(SERVICE_GROUPS) {
        let file = root.join("models").join("r").join("a.gguf");
        place(&file);
        only(&file, &[format!("*{sid}:M")]);
        let out = HandleRemover(NtfsHandles)
            .run(&root, std::slice::from_ref(&file))
            .expect("the report");
        assert_eq!(out.removed, vec![(file, 4)], "{sid}: {:?}", out.failed);
    }
}

#[test]
fn ns6w1_a_file_the_services_may_only_read_stays() {
    let (_dir, root) = root();
    let repo = root.join("models").join("r");
    let file = repo.join("a.gguf");
    place(&file);
    only(&file, &[format!("*{ALL_SERVICES}:RX")]);
    // The parent's right to delete a child is not counted.
    icacls(&repo, &["/grant", &format!("*{ALL_SERVICES}:(DC)")]);
    refused(&root, &file);
}

#[test]
fn ns6w1_a_deny_entry_for_the_services_keeps_the_file() {
    let (_dir, root) = root();
    let file = root.join("models").join("r").join("a.gguf");
    place(&file);
    only(&file, &[format!("*{ALL_SERVICES}:M")]);
    icacls(&file, &["/deny", &format!("*{ALL_SERVICES}:(D)")]);
    refused(&root, &file);
}

#[test]
fn ns6w1_a_grant_to_nobody_among_the_services_keeps_the_file() {
    let (_dir, root) = root();
    let file = root.join("models").join("r").join("a.gguf");
    place(&file);
    only(&file, &[]);
    refused(&root, &file);
    // `LOCAL SERVICE`, and one service's own account (TrustedInstaller's).
    for sid in [
        "S-1-5-19",
        "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464",
    ] {
        only(&file, &[format!("*{sid}:M")]);
        refused(&root, &file);
    }
}

#[test]
fn ns6w1_an_emptied_folder_the_services_may_only_read_stays() {
    let (_dir, root) = root();
    let org = root.join("models").join("org");
    let repo = org.join("repo");
    let file = repo.join("a.gguf");
    place(&file);
    only(&repo, &[format!("*{ALL_SERVICES}:RX")]);
    only(&file, &[format!("*{ALL_SERVICES}:M")]);
    let out = HandleRemover(NtfsHandles)
        .run(&root, std::slice::from_ref(&file))
        .expect("the report");
    assert_eq!(out.removed, vec![(file, 4)], "{:?}", out.failed);
    assert!(out.dirs_removed.is_empty() && repo.is_dir(), "{out:?}");
}

/// Removes the throwaway service, however the test ends.
struct Throwaway(String);

impl Drop for Throwaway {
    fn drop(&mut self) {
        for verb in ["stop", "delete"] {
            let _ = Command::new("sc.exe").args([verb, &self.0]).output();
        }
    }
}

/// The file [`ns6w1_token_helper`] writes beside its program.
const TOKEN_FILE: &str = "groups.txt";

/// The name of the helper test below.
const TOKEN_HELPER: &str = "ns6w1_token_helper";

/// Not a test of its own: what the service of the test below runs. Writes `started`, the
/// SID of each enabled group of its own process token, then `done`.
#[test]
#[ignore = "run by the throwaway service of ns6w1_a_real_service_token_holds_the_five_sids"]
fn ns6w1_token_helper() {
    let beside = std::env::current_exe()
        .expect("this binary")
        .with_file_name(TOKEN_FILE);
    let mut out = File::create(beside).expect("the file");
    writeln!(out, "started").expect("write");
    match enabled_groups() {
        Ok(sids) => sids
            .iter()
            .for_each(|sid| writeln!(out, "{sid}").expect("write")),
        Err(e) => writeln!(out, "error: {e}").expect("write"),
    }
    writeln!(out, "done").expect("write");
}

/// The enabled groups of this process's token, the ones an allow entry counts for.
fn enabled_groups() -> io::Result<Vec<String>> {
    let mut token: HANDLE = null_mut();
    // SAFETY: the pseudo handle of this process, and a place for the token's.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle just opened, owned here alone.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut length = 0;
    // SAFETY: a size query: no buffer.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenGroups,
            null_mut(),
            0,
            &mut length,
        )
    };
    // Of `u64` for the alignment of the structure.
    let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
    // SAFETY: the buffer is at least `length` bytes.
    let done = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenGroups,
            buffer.as_mut_ptr().cast(),
            length,
            &mut length,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    let groups = buffer.as_ptr().cast::<TOKEN_GROUPS>();
    // SAFETY: the call filled the buffer with `GroupCount` entries from `Groups` on.
    let groups = unsafe {
        std::slice::from_raw_parts(
            (&raw const (*groups).Groups).cast::<SID_AND_ATTRIBUTES>(),
            (*groups).GroupCount as usize,
        )
    };
    groups
        .iter()
        .filter(|g| {
            g.Attributes & (SE_GROUP_ENABLED | SE_GROUP_USE_FOR_DENY_ONLY) == SE_GROUP_ENABLED
        })
        .map(|g| sid_string(g.Sid))
        .collect()
}

/// A SID of the token as its string (`S-1-5-...`).
fn sid_string(sid: PSID) -> io::Result<String> {
    let mut text: *mut u16 = null_mut();
    // SAFETY: a SID in the token's buffer, alive for the call.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a NUL-terminated string the call allocated.
    let string = unsafe {
        let mut length = 0;
        while *text.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
    };
    // SAFETY: freed once, as ConvertSidToStringSidW asks.
    unsafe { LocalFree(text.cast()) };
    Ok(string)
}

/// The five SIDs the services' identity is made of are in the token of a real service
/// running under its virtual account. Needs an elevated run.
#[test]
fn ns6w1_a_real_service_token_holds_the_five_sids() {
    // Not `root()`: the virtual account may not reach a folder in the runner's profile.
    // Declared before the service, so it goes after it.
    let dir = tempfile::Builder::new()
        .prefix("pai-ns6w1-")
        .tempdir_in(std::env::var("ProgramData").expect("ProgramData"))
        .expect("a folder under ProgramData");
    // The service's program is this test binary, run as [`TOKEN_HELPER`] alone: it needs
    // no interpreter and no name lookup, and ends before the SCM gives up.
    let program = dir.path().join("token.exe");
    std::fs::copy(std::env::current_exe().expect("this binary"), &program).expect("copy");
    let groups = dir.path().join(TOKEN_FILE);
    let name = format!("pai-ns6w1-{}", std::process::id());
    let (_, module) = module_path!()
        .split_once("::")
        .expect("the crate's name first");
    // Not a service program: the SCM reports an error once it exits, after it wrote.
    // The folder has no space, so the program needs no quotes.
    let command = format!(
        "{} --exact {module}::{TOKEN_HELPER} --ignored --nocapture",
        program.display()
    );
    let account = format!("NT SERVICE\\{name}");
    let _service = Throwaway(name.clone());
    let made = Command::new("sc.exe")
        .args(["create", &name, "binPath=", &command, "obj=", &account])
        .output()
        .expect("sc create");
    assert!(made.status.success(), "sc create: {made:?}");
    // The account resolves only once its service exists.
    icacls(dir.path(), &["/grant", &format!("{account}:(OI)(CI)M")]);
    let started = Command::new("sc.exe")
        .args(["start", &name])
        .output()
        .expect("sc start");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let token = loop {
        let text = std::fs::read_to_string(&groups);
        if text.as_ref().is_ok_and(|text| text.ends_with("done\n"))
            || std::time::Instant::now() >= deadline
        {
            break text;
        }
        std::thread::yield_now();
    };
    let config = Command::new("sc.exe")
        .args(["qc", &name])
        .output()
        .expect("sc qc");
    let why = format!(
        "groups file: {token:?}\nsc start: {}\nsc qc: {}",
        String::from_utf8_lossy(&started.stdout),
        String::from_utf8_lossy(&config.stdout)
    );
    let token = token.unwrap_or_default();
    for sid in std::iter::once(ALL_SERVICES).chain(SERVICE_GROUPS) {
        assert!(
            token.lines().any(|line| line == sid),
            "{sid} is not there\n{why}"
        );
    }
}
