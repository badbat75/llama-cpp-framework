//! MT1: the record of the model profiles' tags, `model-tags.ini`, through the
//! manager's core (`ARCHITECTURE.md` "Tags on model profiles", (3) and (9)):
//! the verb `SetModelProfileTags` and its `As` form, the read of the record,
//! and the prune of its orphans after a delete of a profile.
//!
//! Every phase runs through `isolated` (the `#[test]`s of `mod.rs`), each in a
//! child of its own over a data root of its own, and writes only the engine's
//! config folder of that root.

use crate::manager::service::fakes::{
    FakeAuthority, FakeGroup, FakePasswords, FakeResolver, FakeService,
};
use crate::manager::service::{Caller, Manager, ManagerError, Principal, Requester};
use pai_core::checks::Refusal;

const RECORD: &str = "model-tags.ini";
const POOL: &str = "models.ini";

fn manager() -> Manager<FakeService, FakeAuthority, FakeResolver> {
    Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).quietly(true),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
}

fn list(tags: &[&str]) -> Vec<String> {
    tags.iter().map(|t| t.to_string()).collect()
}

fn refused_with(answer: &Result<(), ManagerError>, key: &str) -> bool {
    matches!(answer, Err(ManagerError::Invalid(Refusal { key: k, .. })) if *k == key)
}

/// A read of the record through the manager's read, as any client makes it:
/// the text it answers, or `None` when the file is not there.
fn read_record(m: &Manager<FakeService, FakeAuthority, FakeResolver>) -> Option<String> {
    let alice = Caller(":1.42".into());
    m.read_file(Some(&alice), RECORD)
        .expect("a client reads the tag record")
        .map(|file| file.text)
}

/// MT1 (read): a client reads `model-tags.ini` through `ReadFile`, as it reads
/// `assignments.ini`; no record yet is a file that is not there, and a record
/// the manager wrote reads back whole.
pub(crate) fn mt1_tags_read_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let m = manager();
    assert_eq!(read_record(&m), None, "MT1 read: no record is no tags");

    std::fs::write(sys.join(RECORD), "[qwen]\nTags = coding,fast\n").expect(RECORD);
    assert_eq!(
        read_record(&m).as_deref(),
        Some("[qwen]\nTags = coding,fast\n"),
        "MT1 read: a record reads back whole"
    );
}

/// MT1 (write): a tags call writes the record's section and nothing else: the
/// pool and the instance renders stay byte for byte as they were.
pub(crate) fn mt1_tags_write_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let pool = "[qwen]\ntemp = 0.7\n";
    std::fs::write(sys.join(POOL), pool).expect(POOL);
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.set_model_profile_tags(&alice, "qwen", &list(&["coding", "fast"])),
        Ok(()),
        "MT1 write: a list of the rule's shape for a profile in the pool"
    );
    assert_eq!(
        read_record(&m).as_deref(),
        Some("[qwen]\nTags = coding,fast\n"),
        "MT1 write: one section under the id as the pool spells it, one key joined with `,`"
    );
    assert_eq!(
        std::fs::read_to_string(sys.join(POOL)).expect(POOL),
        pool,
        "MT1 write: the pool is not touched"
    );
    assert!(
        !sys.join("models@qwen.ini").exists(),
        "MT1 write: no instance render is written"
    );
}

/// MT1 (refusals): a list the rule refuses (`server-bad-tags`), and an id that
/// is in no pool file or is `*` (`no-model-profile-named`), write nothing.
pub(crate) fn mt1_tags_refusals_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\ntemp = 0.7\n").expect(POOL);
    let record = "[qwen]\nTags = coding\n";
    std::fs::write(sys.join(RECORD), record).expect(RECORD);
    let m = manager();
    let alice = Caller(":1.42".into());

    let nine: Vec<String> = (0..9).map(|i| format!("t{i}")).collect();
    assert!(
        refused_with(
            &m.set_model_profile_tags(&alice, "qwen", &nine),
            "server-bad-tags"
        ),
        "MT1 refusals: nine tags are refused as server-bad-tags"
    );
    assert!(
        refused_with(
            &m.set_model_profile_tags(&alice, "qwen", &list(&["Bad Tag"])),
            "server-bad-tags"
        ),
        "MT1 refusals: a tag with a capital and a space is refused"
    );
    assert!(
        refused_with(
            &m.set_model_profile_tags(&alice, "gone", &list(&["x"])),
            "no-model-profile-named"
        ),
        "MT1 refusals: an id in neither pool file is no-model-profile-named"
    );
    assert!(
        refused_with(
            &m.set_model_profile_tags(&alice, "*", &list(&["x"])),
            "no-model-profile-named"
        ),
        "MT1 refusals: `*` is never a profile id"
    );
    assert_eq!(
        read_record(&m).as_deref(),
        Some(record),
        "MT1 refusals: the record is unchanged by every refusal"
    );
}

/// MT1 (As): the `As` form, the same verb with a `Requester` that carries a
/// principal, is answered only to the bff's account for a current member of
/// `pai`: a member is accepted; an outsider, and a caller that is not the bff
/// vouching for a principal, are `NotAuthorized` and write nothing.
pub(crate) fn mt1_tags_as_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\ntemp = 0.7\n").expect(POOL);
    let bff = Caller(":1.9".into());
    let desktop = Caller(":1.42".into());
    let m = Manager::new(
        FakeService::new(),
        FakeAuthority::new(true).quietly(true).bff(&bff),
        FakeResolver::lan(),
    )
    .with_group(FakeGroup::new())
    .with_passwords(FakePasswords::new());
    let as_user = |caller: &Caller, user: &str| Requester {
        caller: caller.clone(),
        principal: Some(Principal(user.into())),
    };

    assert_eq!(
        m.set_model_profile_tags(&as_user(&bff, "alice"), "qwen", &list(&["gpu"])),
        Ok(()),
        "MT1 As: the bff's account for a member of `pai`"
    );
    assert_eq!(
        read_record(&m).as_deref(),
        Some("[qwen]\nTags = gpu\n"),
        "MT1 As: the member's list is written"
    );
    assert_eq!(
        m.set_model_profile_tags(&as_user(&bff, "bob"), "qwen", &list(&["cpu"])),
        Err(ManagerError::NotAuthorized),
        "MT1 As: the bff's account for a caller outside `pai`"
    );
    assert_eq!(
        m.set_model_profile_tags(&as_user(&desktop, "alice"), "qwen", &list(&["cpu"])),
        Err(ManagerError::NotAuthorized),
        "MT1 As: a caller that is not the bff vouches for nobody"
    );
    assert_eq!(
        read_record(&m).as_deref(),
        Some("[qwen]\nTags = gpu\n"),
        "MT1 As: the refusals wrote nothing"
    );
}

/// MT1 (prune): a delete of a model profile through `DeleteModelProfile` drops
/// the record's section of that id, in the same call.
pub(crate) fn mt1_tags_prune_on_delete_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\ntemp = 0.7\n[gone]\ntemp = 0.2\n").expect(POOL);
    std::fs::write(
        sys.join(RECORD),
        "[qwen]\nTags = coding\n[gone]\nTags = old\n",
    )
    .expect(RECORD);
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.delete_model_profile(&alice, "gone").map(|_| ()),
        Ok(()),
        "MT1 prune: a profile no instance profile lists is deleted"
    );
    assert_eq!(
        std::fs::read_to_string(sys.join(RECORD)).ok().as_deref(),
        Some("[qwen]\nTags = coding\n"),
        "MT1 prune: the deleted profile's section is gone, the other stays"
    );
}

/// MT1 (keep): a pool write that keeps a profile leaves the record byte for
/// byte, comments and all: the prune drops only the orphans.
pub(crate) fn mt1_tags_prune_keeps_record_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\ntemp = 0.7\n[other]\ntemp = 0.2\n").expect(POOL);
    let record = "# hand note\n[qwen]\nTags = coding\n\n";
    std::fs::write(sys.join(RECORD), record).expect(RECORD);
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.delete_model_profile(&alice, "other").map(|_| ()),
        Ok(()),
        "MT1 keep: a profile is deleted"
    );
    assert_eq!(
        std::fs::read_to_string(sys.join(RECORD)).ok().as_deref(),
        Some(record),
        "MT1 keep: the record of a kept profile is byte for byte as it was"
    );
}

/// MT1 (pool write): a `WriteFile` of `models.ini` that drops a profile drops
/// its section of the record in the same call; the kept profile's stays.
pub(crate) fn mt1_pool_write_prunes_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\ntemp = 0.7\n[gone]\ntemp = 0.2\n").expect(POOL);
    std::fs::write(
        sys.join(RECORD),
        "[qwen]\nTags = coding\n[gone]\nTags = old\n",
    )
    .expect(RECORD);
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.write_file(&alice, POOL, "[qwen]\ntemp = 0.7\n", false),
        Ok(()),
        "MT1 pool write: the pool without `gone` is written"
    );
    assert_eq!(
        read_record(&m).as_deref(),
        Some("[qwen]\nTags = coding\n"),
        "MT1 pool write: the dropped profile's section is pruned, the other stays"
    );
}

/// MT1 (rename): a pool write that renames a profile leaves the old id's
/// section out of the record; the new id gets no tags (`ARCHITECTURE.md`, (9):
/// a rename writes the name only, the record is keyed by id).
pub(crate) fn mt1_pool_rename_drops_old_tags_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\nmodel = /m/qwen.gguf\ntemp = 0.7\n").expect(POOL);
    std::fs::write(sys.join(RECORD), "[qwen]\nTags = coding\n").expect(RECORD);
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.write_file(
            &alice,
            POOL,
            "[qwen-27b]\nmodel = /m/qwen.gguf\ntemp = 0.7\n",
            false
        ),
        Ok(()),
        "MT1 rename: the pool with its profile renamed is written"
    );
    let record = read_record(&m).unwrap_or_default();
    assert!(
        !record.contains("[qwen]") && !record.contains("[qwen-27b]") && !record.contains("Tags"),
        "MT1 rename: the old id's section is pruned and the new id has no tags, got {record:?}"
    );
}

/// MT1 (prune failure): when the record cannot be read for the prune, the pool
/// write has landed and the call answers `Io`; the record is not touched.
pub(crate) fn mt1_pool_write_prune_failure_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\ntemp = 0.7\n[gone]\ntemp = 0.2\n").expect(POOL);
    // A directory where the record is: it cannot be read as text.
    std::fs::create_dir(sys.join(RECORD)).expect("a directory in the record's place");
    let m = manager();
    let alice = Caller(":1.42".into());
    let pool = "[qwen]\ntemp = 0.7\n";

    assert!(
        matches!(
            m.write_file(&alice, POOL, pool, false),
            Err(ManagerError::Io(_))
        ),
        "MT1 prune failure: a prune that cannot read the record is Io"
    );
    assert_eq!(
        std::fs::read_to_string(sys.join(POOL)).expect(POOL),
        pool,
        "MT1 prune failure: the pool write landed before the prune failed"
    );
}

/// MT1 (case): a tags call whose id differs from the pool's spelling only in
/// letter case writes the section under the pool's spelling.
pub(crate) fn mt1_tags_case_takes_pool_spelling_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\ntemp = 0.7\n").expect(POOL);
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.set_model_profile_tags(&alice, "QWEN", &list(&["gpu"])),
        Ok(()),
        "MT1 case: an id in another letter case is accepted"
    );
    assert_eq!(
        read_record(&m).as_deref(),
        Some("[qwen]\nTags = gpu\n"),
        "MT1 case: the section takes the pool's spelling"
    );
}

/// MT1 (CRLF): a prune of a CRLF record keeps its line endings on the lines it
/// keeps, byte for byte.
pub(crate) fn mt1_tags_prune_keeps_crlf_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(
        sys.join(POOL),
        "[qwen]\r\ntemp = 0.7\r\n[gone]\r\ntemp = 0.2\r\n",
    )
    .expect(POOL);
    std::fs::write(
        sys.join(RECORD),
        "[qwen]\r\nTags = coding\r\n[gone]\r\nTags = old\r\n",
    )
    .expect(RECORD);
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.write_file(&alice, POOL, "[qwen]\r\ntemp = 0.7\r\n", false),
        Ok(()),
        "MT1 CRLF: a CRLF pool is written"
    );
    assert_eq!(
        read_record(&m).as_deref(),
        Some("[qwen]\r\nTags = coding\r\n"),
        "MT1 CRLF: the kept lines keep their CRLF endings"
    );
}

/// MT1 (clone): a create that clones a profile gives the clone its source's
/// tags; a plain create (no source) leaves no section in the record.
pub(crate) fn mt1_create_tags_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    std::fs::write(sys.join(POOL), "[qwen]\nmodel = /m/qwen.gguf\ntemp = 0.7\n").expect(POOL);
    std::fs::write(sys.join(RECORD), "[qwen]\nTags = coding,fast\n").expect(RECORD);
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.create_model_profile(&alice, "copy", "qwen", &[]),
        Ok(()),
        "MT1 clone: a clone of a pool profile lands"
    );
    let record = read_record(&m).unwrap_or_default();
    assert!(
        record.contains("[copy]\nTags = coding,fast\n"),
        "MT1 clone: the clone takes its source's tags, got {record:?}"
    );

    assert_eq!(
        m.create_model_profile(
            &alice,
            "fresh",
            "",
            &[
                ("model".into(), "/m/fresh.gguf".into()),
                ("temp".into(), "0.5".into()),
            ],
        ),
        Ok(()),
        "MT1 create: a plain create lands"
    );
    let record = read_record(&m).unwrap_or_default();
    assert!(
        !record.contains("[fresh]"),
        "MT1 create: a plain create leaves no section, got {record:?}"
    );
}

/// MT1 (served names): `model-tags.ini` is not a file a client writes through
/// `WriteFile`: a bad name, and the record stays as it was.
pub(crate) fn mt1_write_file_refuses_tag_record_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let sys = crate::paths::engine_config_dir();
    std::fs::create_dir_all(&sys).expect("engine config dir");
    let m = manager();
    let alice = Caller(":1.42".into());

    assert_eq!(
        m.write_file(&alice, RECORD, "[qwen]\nTags = x\n", false),
        Err(ManagerError::BadFileName),
        "MT1 name: a client's WriteFile of the tag record is a bad name"
    );
    assert!(
        !sys.join(RECORD).exists(),
        "MT1 name: no record is written by the refusal"
    );
}
