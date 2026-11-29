//! settings.ini schema and IO: `pai`'s OWN settings.
//!
//! Not to be confused with server.ini (`server_cfg.rs`): every key there maps
//! to a llama-server flag or launch-env value and rides the full per-field
//! recipe (CLI `server set`, `pai_core::launch::server_args`, …). The keys here
//! configure `pai` itself (they never reach a llama-server command
//! line), so they live in their own file with none of that machinery.
//!
//! Note the one Settings-tab toggle that is deliberately NOT here: "Start at
//! login" is the platform's own login entry (the HKCU Run registry value, or
//! the XDG autostart file on Linux: `startup.rs`); mirroring it into this file
//! would only add a copy that the system's startup panel can silently desync.

use std::fs;
use std::io;

use crate::ini;
use crate::paths;

/// `LogRotateKb` when the key is absent: 1 MiB. Below it a run's log is short
/// enough that keeping it above the next run costs nothing worth a file.
pub const LOG_ROTATE_KB_DEFAULT: u32 = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Start llama-server automatically when the GUI launches (any launch, not
    /// just the logon one). `false` when unset: the framework default.
    pub start_server_on_launch: bool,
    /// Close `logs\llama-server.log` when llama-server stops (`runstate::stop`,
    /// and `runstate::start` for a run that ended without one), filing it as
    /// `llama-server-<stamp>.log` so the next run writes into a clean file. ON
    /// when unset. Off = the pre-1.15.1 behaviour, one file growing forever.
    pub log_rotate: bool,
    /// The size, in KB, a log must EXCEED to be closed; a shorter one stays
    /// and the next run appends below it. `LOG_ROTATE_KB_DEFAULT` when unset
    /// or unparsable; 0 = close every non-empty log. Read through
    /// `log_rotate_threshold`, which folds `log_rotate` in.
    pub log_rotate_kb: u32,
    /// The live benchmark's prompt file. Empty = the default under `config\`
    /// (`paths::bench_prompt_file`); read through `bench_prompt_path` below,
    /// never directly, so "unset" resolves in ONE place.
    ///
    /// It lives here rather than in a benchmark-specific store because it is
    /// exactly what this file is for: a preference of the configurator, not a
    /// llama-server flag. It is also the only piece of the benchmark plan that
    /// persists across launches, and deliberately so: a workload is a decision
    /// per run, while which prompt file you use is a decision per machine.
    pub bench_prompt_file: String,
    /// The benchmark database every finished run is written to. Empty = the
    /// working one under the data root (`bench::db::default_path`); read
    /// through `bench_db_path`. Point it at a clone's `benchmarks/bench.db` and
    /// the runs land straight in the repo's database, with no `bench publish`.
    pub bench_db: String,
    /// The HW Monitor devices whose checkbox is unticked, by the id that list
    /// gave each device (`cpu`, `memory`, `disk`, an NVIDIA card's UUID, `amdgpu-<PCI address>`
    /// on Linux, `gpu-<PCI address>` on Windows), sorted. Empty = every device
    /// shown, the default. An id no
    /// current device answers to is kept: the card may only be unplugged.
    pub hw_monitor_hidden: Vec<String>,
    /// The size each window had when it was last closed, in logical pixels
    /// (width, height), restored at the next launch. `None` = never recorded
    /// (or unparsable): the window opens at the size the program's default.
    pub main_window_size: Option<(u32, u32)>,
    pub log_window_size: Option<(u32, u32)>,
    pub hw_monitor_window_size: Option<(u32, u32)>,
    pub downloads_window_size: Option<(u32, u32)>,
}

impl Default for Settings {
    /// The framework defaults, i.e. what an absent settings.ini means. Hand
    /// written because two of them are not the type's zero: rotation is on and
    /// its threshold is `LOG_ROTATE_KB_DEFAULT`.
    fn default() -> Self {
        Settings {
            start_server_on_launch: false,
            log_rotate: true,
            log_rotate_kb: LOG_ROTATE_KB_DEFAULT,
            bench_prompt_file: String::new(),
            bench_db: String::new(),
            hw_monitor_hidden: Vec::new(),
            main_window_size: None,
            log_window_size: None,
            hw_monitor_window_size: None,
            downloads_window_size: None,
        }
    }
}

impl Settings {
    /// The configured prompt file, or the default when nothing is set.
    pub fn bench_prompt_path(&self) -> std::path::PathBuf {
        if self.bench_prompt_file.trim().is_empty() {
            paths::bench_prompt_file()
        } else {
            std::path::PathBuf::from(self.bench_prompt_file.trim())
        }
    }

    /// The configured benchmark database, or the working one when nothing is
    /// set.
    pub fn bench_db_path(&self) -> std::path::PathBuf {
        if self.bench_db.trim().is_empty() {
            crate::bench::db::default_path()
        } else {
            std::path::PathBuf::from(self.bench_db.trim())
        }
    }

    /// The size in BYTES a log must exceed to be closed, or `None` when
    /// rotation is off. The one place the two keys combine, so `runstate`
    /// never reads them apart.
    pub fn log_rotate_threshold(&self) -> Option<u64> {
        self.log_rotate
            .then_some(u64::from(self.log_rotate_kb) * 1024)
    }
}

pub fn load() -> Settings {
    from_keys(&ini::read_section(&paths::settings_ini(), "Settings"))
}

/// Parse the `[Settings]` key/value map. Split out of `load()` so the
/// round-trip test can run against `render()`'s output without touching the
/// real config path (mirroring `server_cfg::from_keys`).
fn from_keys(keys: &std::collections::BTreeMap<String, String>) -> Settings {
    let defaults = Settings::default();
    Settings {
        start_server_on_launch: keys
            .get("StartServerOnLaunch")
            .and_then(|v| ini::parse_bool(v))
            .unwrap_or(defaults.start_server_on_launch),
        log_rotate: keys
            .get("LogRotate")
            .and_then(|v| ini::parse_bool(v))
            .unwrap_or(defaults.log_rotate),
        // A negative or unparsable value is the default, not "off": off has
        // its own key, and a typo in a size should not silently stop rotation.
        log_rotate_kb: keys
            .get("LogRotateKb")
            .and_then(|v| ini::parse_int(v))
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(defaults.log_rotate_kb),
        bench_prompt_file: keys.get("BenchPromptFile").cloned().unwrap_or_default(),
        bench_db: keys.get("BenchDb").cloned().unwrap_or_default(),
        hw_monitor_hidden: hidden_list(keys.get("HwMonitorHidden").map_or("", |v| v.as_str())),
        main_window_size: keys.get("MainWindowSize").and_then(|v| window_size(v)),
        log_window_size: keys.get("LogWindowSize").and_then(|v| window_size(v)),
        hw_monitor_window_size: keys.get("HwMonitorWindowSize").and_then(|v| window_size(v)),
        downloads_window_size: keys.get("DownloadsWindowSize").and_then(|v| window_size(v)),
    }
}

/// A `<width>x<height>` window size. Anything else, or a size no window could
/// sensibly have (a hand edit, a file from a broken run), is `None`: the
/// window then opens at its default size instead of as a sliver or a wall.
fn window_size(value: &str) -> Option<(u32, u32)> {
    let (w, h) = value.trim().split_once(['x', 'X'])?;
    let (w, h) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    let sane = WINDOW_SIDE_MIN..=WINDOW_SIDE_MAX;
    (sane.contains(&w) && sane.contains(&h)).then_some((w, h))
}

const WINDOW_SIDE_MIN: u32 = 100;
const WINDOW_SIDE_MAX: u32 = 16_384;

fn window_size_lit(size: Option<(u32, u32)>) -> String {
    size.map_or(String::new(), |(w, h)| format!("{w}x{h}"))
}

/// `HwMonitorHidden`'s value as a list: comma-separated, sorted, no blanks and
/// no duplicates, so the same choice always writes the same line.
fn hidden_list(value: &str) -> Vec<String> {
    let ids: std::collections::BTreeSet<&str> = value
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .collect();
    ids.into_iter().map(str::to_string).collect()
}

pub fn save(cfg: &Settings) -> io::Result<()> {
    // A path field, so it rides the same save-boundary guard every other one
    // does: this reader strips everything from the first `;`/`#`, with no
    // escape, so such a path would write fine and reload pointing somewhere
    // else (`ini::reject_comment_markers`).
    ini::reject_comment_markers("BenchPromptFile", &cfg.bench_prompt_file)?;
    ini::reject_comment_markers("BenchDb", &cfg.bench_db)?;
    let path = paths::settings_ini();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // A key the configurator does not own survives the save: the import's
    // marker (`migration.rs`), whose loss would offer the import again.
    let mut out = render(cfg);
    if let Some(marker) = ini::read_section(&path, "Settings").get("ImportedDisabled") {
        out = ini::text::set_key(&out, "Settings", "ImportedDisabled", marker);
    }
    ini::atomic_write(&path, &out)
}

/// Render the whole settings.ini body. Like server.ini, the file is fully
/// generated and self-documents its keys.
fn render(cfg: &Settings) -> String {
    let autostart_lit = if cfg.start_server_on_launch {
        "true"
    } else {
        "false"
    };
    let log_rotate_lit = if cfg.log_rotate { "true" } else { "false" };
    let log_rotate_kb = cfg.log_rotate_kb;
    let kept = crate::runstate::ROTATED_LOGS_KEPT;
    let prompt_file = cfg.bench_prompt_file.trim();
    let bench_db = cfg.bench_db.trim();
    let hw_hidden = hidden_list(&cfg.hw_monitor_hidden.join(",")).join(", ");
    let main_size = window_size_lit(cfg.main_window_size);
    let log_size = window_size_lit(cfg.log_window_size);
    let hw_size = window_size_lit(cfg.hw_monitor_window_size);
    let downloads_size = window_size_lit(cfg.downloads_window_size);
    format!(
        "; Generated by pai.
;
; Settings of pai itself (the web UI's Settings page). llama-server's runtime
; configuration lives in server.ini; per-model knobs in models.ini.

[Settings]
; StartServerOnLaunch: start llama-server automatically whenever
; pai launches. A no-op when the server is already running.
StartServerOnLaunch = {autostart_lit}

; LogRotate: when llama-server stops, file logs\\llama-server.log away as
; llama-server-<yyyymmdd-hhmmss>.log (the closing instant, UTC) and start the
; next run in a clean file; the newest {kept} closed logs are kept. A run that
; ended without a stop (crash, external kill) is filed at the next start under
; its last-write time instead.
LogRotate = {log_rotate_lit}
; LogRotateKb: only a log LARGER than this many KB is filed; a shorter one
; stays and the next run appends below it. 0 = file every non-empty log.
LogRotateKb = {log_rotate_kb}

; BenchPromptFile: the text file the live benchmark sends (Benchmark tab, and
; `bench run` with no --prompt / --prompt-file). Empty = the
; default, the framework's own bench-prompt-43k-1.0.txt, installed read-only
; under share\\benchmarks\\prompts beside the other prompts the standard spec
; pins (a longer one, a coding-agent turn as .json).
BenchPromptFile = {prompt_file}

; BenchDb: the SQLite database every finished benchmark run is written to
; (Benchmark tab, bench run, and what bench query/answer read by default).
; Empty = bench\\bench.db under the data folder. Point it at a clone's
; benchmarks\\bench.db to record straight into the repo's database; paths are
; cut to file names and secret-like values dropped either way.
BenchDb = {bench_db}

; HwMonitorHidden: the HW Monitor devices whose checkbox is unticked, comma
; separated: their card is hidden and nothing is read for them. Written by the
; window itself; empty = every device shown. The names are cpu, memory, disk,
; amdgpu-<PCI address> and, for an NVIDIA card, its GPU-<UUID>.
HwMonitorHidden = {hw_hidden}

; MainWindowSize, LogWindowSize, HwMonitorWindowSize, DownloadsWindowSize: the
; size of the configurator, of the View-logs window, of the HW Monitor window
; and of the Downloads window, as <width>x<height> in logical pixels. Written by
; each window when it closes (and at Quit) and restored at the next launch;
; empty = the default size. A maximized window is not recorded.
MainWindowSize = {main_size}
LogWindowSize = {log_size}
HwMonitorWindowSize = {hw_size}
DownloadsWindowSize = {downloads_size}
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `render` → parse-back through the real INI reader: a key-name typo
    /// between `from_keys` and the writer fails here (same guard shape as
    /// server_cfg's round-trip).
    fn round_trip(cfg: &Settings) -> Settings {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.ini");
        std::fs::write(&path, render(cfg)).unwrap();
        from_keys(&ini::read_section(&path, "Settings"))
    }

    /// The file says which program wrote it: `pai`, the one program left.
    #[test]
    fn the_header_names_pai() {
        let text = render(&Settings::default());
        assert_eq!(text.lines().next(), Some("; Generated by pai."));
        assert!(
            !text.contains(concat!("pai", "-config")),
            "the GUI that wrote it is gone: {text}"
        );
        assert!(!text.contains(concat!("llama-cpp", "-config")), "{text}");
    }

    #[test]
    fn both_states_round_trip_through_ini() {
        for on in [false, true] {
            let cfg = Settings {
                start_server_on_launch: on,
                log_rotate: !on,
                ..Settings::default()
            };
            assert_eq!(round_trip(&cfg), cfg);
        }
    }

    /// The threshold rides as a bare integer; 0 (file every non-empty log) and
    /// a large value both survive, and the OFF state is its own key, not a
    /// magic size.
    #[test]
    fn log_rotation_keys_round_trip() {
        for kb in [0, 1, 1024, 250_000] {
            let cfg = Settings {
                log_rotate_kb: kb,
                ..Settings::default()
            };
            assert_eq!(round_trip(&cfg), cfg);
        }
        let off = Settings {
            log_rotate: false,
            ..Settings::default()
        };
        assert_eq!(round_trip(&off), off);
        assert_eq!(off.log_rotate_threshold(), None);
        assert_eq!(
            Settings::default().log_rotate_threshold(),
            Some(u64::from(LOG_ROTATE_KB_DEFAULT) * 1024)
        );
    }

    /// A typo in the size is the default, never "off": off has its own key.
    #[test]
    fn unparsable_or_negative_threshold_falls_back_to_the_default() {
        for bad in ["-5", "abc", "12.5", ""] {
            let mut keys = std::collections::BTreeMap::new();
            keys.insert("LogRotateKb".to_string(), bad.to_string());
            let cfg = from_keys(&keys);
            assert_eq!(cfg.log_rotate_kb, LOG_ROTATE_KB_DEFAULT, "{bad:?}");
            assert!(cfg.log_rotate, "{bad:?} must not switch rotation off");
        }
    }

    /// A path with spaces survives the trip: the value is written bare (no
    /// quoting in this format) and read back trimmed, so a quoting bug would
    /// show up as a path that gained or lost characters.
    #[test]
    fn prompt_file_round_trips() {
        let cfg = Settings {
            bench_prompt_file: r"D:\bench prompts\long-context.txt".into(),
            ..Settings::default()
        };
        assert_eq!(round_trip(&cfg), cfg);
    }

    #[test]
    fn bench_db_round_trips_and_defaults_to_the_working_file() {
        let cfg = Settings {
            bench_db: "/home/me/private-ai-framework/benchmarks/bench.db".into(),
            ..Settings::default()
        };
        assert_eq!(round_trip(&cfg), cfg);
        assert_eq!(
            cfg.bench_db_path(),
            std::path::PathBuf::from("/home/me/private-ai-framework/benchmarks/bench.db")
        );
        let unset = Settings::default();
        assert_eq!(unset.bench_db_path().file_name().unwrap(), "bench.db");
    }

    /// The list is stored sorted and deduplicated whatever order the boxes
    /// were unticked in, and an empty one is an empty value, not a missing key.
    #[test]
    fn window_sizes_round_trip_and_reject_nonsense() {
        let cfg = Settings {
            main_window_size: Some((1280, 800)),
            hw_monitor_window_size: Some((760, 720)),
            downloads_window_size: Some((680, 520)),
            ..Settings::default()
        };
        assert_eq!(round_trip(&cfg), cfg);
        let text = render(&cfg);
        assert!(text.contains("MainWindowSize = 1280x800\n"));
        assert!(text.contains("LogWindowSize = \n"), "unset stays empty");
        assert_eq!(window_size(" 920 X 600 "), Some((920, 600)));
        for bad in [
            "",
            "920",
            "920x",
            "x600",
            "0x600",
            "920x-1",
            "99999x600",
            "axb",
        ] {
            assert_eq!(window_size(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hw_monitor_hidden_round_trips_as_a_sorted_list() {
        let cfg = Settings {
            hw_monitor_hidden: vec!["amdgpu-0000:7b:00.0".into(), "cpu".into()],
            ..Settings::default()
        };
        assert_eq!(round_trip(&cfg), cfg);
        assert!(render(&cfg).contains("HwMonitorHidden = amdgpu-0000:7b:00.0, cpu\n"));
        assert_eq!(round_trip(&Settings::default()).hw_monitor_hidden, [""; 0]);
        assert_eq!(hidden_list(" memory ,cpu,, cpu "), ["cpu", "memory"]);
    }

    #[test]
    fn missing_file_or_key_reads_as_default_off() {
        let cfg = from_keys(&Default::default());
        assert!(!cfg.start_server_on_launch);
        // Rotation is the one preference whose default is ON.
        assert!(cfg.log_rotate);
        assert_eq!(cfg.log_rotate_kb, LOG_ROTATE_KB_DEFAULT);
        // Unset means "the default file", resolved in ONE place: an empty
        // string must never reach a `PathBuf` as an empty path. Checked by file
        // NAME, not against `paths::bench_prompt_file()`: the data root is a
        // process-wide env var the e2e test redirects, so comparing two
        // separate resolutions would be a flake waiting for a scheduler.
        assert!(cfg.bench_prompt_file.is_empty());
        assert_eq!(
            cfg.bench_prompt_path().file_name().unwrap(),
            "bench-prompt-43k-1.0.txt"
        );
    }

    /// The save-boundary guard on the one path field here: this format has no
    /// escaping, so a `;`/`#` in the path would reload truncated and the
    /// benchmark would read a different file (or none).
    #[test]
    fn prompt_file_with_a_comment_marker_is_refused() {
        let cfg = Settings {
            bench_prompt_file: r"D:\prompts\run #2.txt".into(),
            ..Settings::default()
        };
        let err = save(&cfg).expect_err("a '#' in the path must not be persisted");
        assert!(
            err.to_string().contains("BenchPromptFile"),
            "the error names the field: {err}"
        );
    }
}
