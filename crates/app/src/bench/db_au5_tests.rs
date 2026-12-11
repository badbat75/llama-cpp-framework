use super::*;
use crate::settings::Settings;

fn cfg_with(bench_db: &str) -> Settings {
    Settings {
        bench_db: bench_db.into(),
        ..Settings::default()
    }
}

#[test]
fn au5_the_flag_path_wins_over_bench_db() {
    let got = run_path(
        Some(Path::new("/nonexistent-au5/flag.db")),
        &cfg_with("/nonexistent-au5/configured.db"),
    );
    assert_eq!(got, Ok(PathBuf::from("/nonexistent-au5/flag.db")));
}

#[test]
fn au5_the_flag_path_is_used_when_bench_db_is_unset() {
    let got = run_path(Some(Path::new("/nonexistent-au5/flag.db")), &cfg_with(""));
    assert_eq!(got, Ok(PathBuf::from("/nonexistent-au5/flag.db")));
}

#[test]
fn au5_without_the_flag_the_target_is_bench_db() {
    let got = run_path(None, &cfg_with("/nonexistent-au5/configured.db"));
    assert_eq!(got, Ok(PathBuf::from("/nonexistent-au5/configured.db")));
}

// Assumption (the design is silent): a blank flag is refused, never read as
// "no flag", because a fall-back would land an unattended run in BenchDb.
#[test]
fn au5_a_blank_flag_is_refused_and_never_falls_back_to_bench_db() {
    for blank in ["", "   "] {
        let got = run_path(
            Some(Path::new(blank)),
            &cfg_with("/nonexistent-au5/configured.db"),
        );
        assert!(
            got.is_err(),
            "a blank --db {blank:?} must be refused, got {got:?}"
        );
    }
}

/// The body of `tests::au5_work_path_follows_set_run_db`, run in an isolated
/// child: the process-wide run database cannot be reset between tests.
pub(crate) fn au5_work_path_follows_set_run_db() {
    let want = PathBuf::from("/nonexistent-au5/flag.db");
    super::set_run_db(want.clone());
    assert_eq!(super::work_path(), want);
}

/// The body of `tests::au5g_set_run_db_twice_panics`, run in an isolated
/// child: a second `set_run_db` is a programming error and panics in debug
/// builds, and the first database stays the one `work_path` answers.
pub(crate) fn au5g_set_run_db_twice_panics() {
    let first = PathBuf::from("/nonexistent-au5g/first.db");
    super::set_run_db(first.clone());
    let second = std::panic::catch_unwind(|| {
        super::set_run_db(PathBuf::from("/nonexistent-au5g/second.db"))
    });
    assert!(
        second.is_err(),
        "a second set_run_db must panic in debug builds"
    );
    assert_eq!(super::work_path(), first);
}
