//! The content checks of the files the manager writes: `server@<id>.ini`,
//! `models.ini` and `models.ini.disabled`. They work on the file text, so
//! the manager runs them before every write and the configurator can run the
//! same ones for feedback while the user types. A refusal is a strings key
//! and its values, which the client shows in its own language.

use crate::flags;
use crate::gguf_shape;
use crate::ini::{self, INT_ANY, INT_NON_NEGATIVE, INT_POSITIVE};
use crate::strings;
use std::ops::RangeInclusive;

/// Why a file was refused: a key of the strings file (`cli.toml`) and the
/// values of its `{0}`, `{1}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub key: &'static str,
    pub values: Vec<String>,
}

/// Every key a check refuses with: `Refusal::decode` takes no other.
pub const KEYS: &[&str] = &[
    "not-whole-number-in-range",
    "bind-all-with-others",
    "comment-markers",
    "load-on-startup-over-max",
    "load-on-startup-unlimited",
    "invalid-model-profile-id",
    "model-profile-no-model",
    "model-profile-name-taken",
    "model-profile-bad-source",
    "model-profile-bad-text",
    "model-profile-bad-projector-url",
    "model-profile-projector-off",
    "model-profile-assigned",
    "model-profile-placement-key",
    "model-profile-name-key",
    "model-profile-stay-key",
    "model-profile-download-key",
    "fit-target-format",
    "override-no-pattern",
    "override-no-device",
    "override-tensor-space",
    "override-bad-device",
    "moe-cache-with-tensor-split",
    "moe-cache-below-floor",
    "not-a-number",
    "share-out-of-range",
    "not-one-of",
    "not-json-object",
    "min-above-max",
    "no-model-profile-named",
    "model-profile-bad-value",
    "model-profile-model-missing",
    "model-profile-over-memory",
    "model-profile-device-outside",
    "server-bad-tags",
    "nccl-ifname-bad",
    "unknown-engine",
    "server-profile-bad-id",
    "device-bad-name",
    "tensor-split-format",
    "instance-bad-id",
    "instance-exists",
    "instance-running",
    "instance-rekeying",
    "instance-no-model-profiles",
    "instance-bad-label",
    "instance-label-taken",
    "instance-bad-group",
    "exclusive-group-boot",
    "instance-profile-bad-id",
    "instance-profile-exists",
    "instance-profile-in-use",
    "instance-profile-empty-carry",
    "no-instance-profile-model",
    "instance-profile-model-several",
    "instance-profile-source-missing",
    "no-free-port",
    "engine-ports-invalid",
    "node-listen-invalid",
    "node-port-in-engine-range",
    "engine-ports-hold-component",
    "node-models-dir-refused",
    "node-models-dir-missing",
    "node-models-dir-no-access",
    "node-models-dir-busy",
    "node-models-dir-not-local",
    "node-models-dir-link",
    "node-models-dir-services-no-read",
    "node-file-unreadable",
    "gateway-not-installed",
    "gateway-setting-invalid",
    "gateway-in-flight-invalid",
    "gateway-queue-length-invalid",
    "gateway-queue-wait-invalid",
    "gateway-body-size-invalid",
    "gateway-affinity-ttl-invalid",
    "gateway-keepalive-invalid",
    "gateway-keepalive-idle-invalid",
    "gateway-keepalive-interval-invalid",
    "gateway-keepalive-count-invalid",
    "gateway-switch-invalid",
    "node-listen-unavailable",
    "node-setting-unknown",
    "session-idle-invalid",
    "profile-bad-name",
    "profile-name-taken",
    "hf-token-invalid",
    "api-key-record-invalid",
    "api-keys-full",
    "api-key-unknown",
    "api-key-no-random",
    "api-key-name-invalid",
    "api-key-no-account",
    "no-id-space",
    "models-dir-not-writable",
    "download-busy",
    "download-running",
    "download-placed-path-refused",
    "download-name-unwritable",
    "download-child-not-wired",
    "download-unknown",
    "not-on-this-os",
    "model-profile-file-shared",
    "remove-child-not-wired",
    "remove-job-failed",
    "bind-invalid",
    "bind-loopback-interface",
    "bind-interface-unknown",
    "bind-no-address",
    "server-unknown-key",
    "model-profile-unknown-key",
    "strata-split-engine-off-only",
    "strata-gpu-list",
    "strata-backend-unset",
    "strata-backend-not-installed",
    "strata-model-key-missing",
    "strata-shape-engine",
    "strata-build-json",
    "strata-lib-dir",
    "strata-shape-key",
    "strata-kv-value",
    "model-profile-neutral-in-form",
    "model-profile-engine-key",
    "model-profile-neutral-name",
    "strata-form-exists",
    "strata-write-path",
    "strata-one-model",
    "strata-one-address",
    "strata-sampling-out-of-range",
    "strata-bind-interface-absent",
    "strata-log-move-failed",
    "strata-pool-sections",
    "strata-spec-needs-prefill",
    "strata-spec-needs-prefill-in",
    "strata-delete-files",
    "strata-pool-line",
    "ini-line-not-read",
    "strata-scan-failed",
    "strata-scan-nothing",
    "strata-backend-ambiguous",
    "strata-profile-no-model",
    "strata-model-path-bad",
    "strata-line-over-cap",
    "strata-run-config-bad",
    "strata-placed-path-refused",
    "strata-line-bad",
    "strata-build-unknown",
    "strata-instance-profile-unknown",
    "strata-files-missing",
    "strata-discard-unsafe",
    "strata-expert-profile-save-twice",
    "strata-import-read",
    "strata-import-profile",
    "strata-import-no-profile",
    "strata-import-key",
    "strata-import-flag",
    "strata-import-env",
    "strata-import-exe",
    "strata-import-twice",
    "strata-import-backend",
    "strata-import-switch",
    "strata-import-withheld",
];

/// The separator of `Refusal::encode`'s fields: U+001F, the unit separator.
const SEP: char = '\u{1f}';

impl Refusal {
    fn new(key: &'static str, values: &[&dyn std::fmt::Display]) -> Refusal {
        Refusal {
            key,
            values: values.iter().map(|v| v.to_string()).collect(),
        }
    }

    /// The refusal as one string, for a D-Bus error message: the key, then
    /// each value, separated by U+001F (unit separator).
    pub fn encode(&self) -> String {
        let mut out = self.key.to_string();
        for v in &self.values {
            out.push(SEP);
            out.push_str(v);
        }
        out
    }

    /// `encode`'s string back to the refusal; None when it is not one (an
    /// empty string, a key not in [`KEYS`]).
    pub fn decode(wire: &str) -> Option<Refusal> {
        let mut parts = wire.split(SEP);
        let first = parts.next()?;
        let key = KEYS.iter().find(|k| **k == first)?;
        Some(Refusal {
            key,
            values: parts.map(str::to_string).collect(),
        })
    }

    /// The text of the key with the values filled in, in the strings file
    /// this process reads.
    ///
    /// One arm per key, each with its own values, so the strings lint
    /// (`binding_lint`) holds every text to the values its rule passes.
    pub fn text(&self) -> String {
        let v = |i: usize| self.values.get(i).map_or("", String::as_str);
        match self.key {
            "not-whole-number-in-range" => {
                strings::fill("not-whole-number-in-range", &[&v(0), &v(1), &v(2), &v(3)])
            }
            "bind-all-with-others" => strings::t("bind-all-with-others"),
            "comment-markers" => strings::fill("comment-markers", &[&v(0)]),
            "load-on-startup-over-max" => {
                strings::fill("load-on-startup-over-max", &[&v(0), &v(1)])
            }
            "load-on-startup-unlimited" => strings::fill("load-on-startup-unlimited", &[&v(0)]),
            "invalid-model-profile-id" => strings::fill("invalid-model-profile-id", &[&v(0)]),
            "model-profile-no-model" => strings::fill("model-profile-no-model", &[&v(0)]),
            "model-profile-name-taken" => strings::fill("model-profile-name-taken", &[&v(0)]),
            "model-profile-bad-source" => strings::fill("model-profile-bad-source", &[&v(0)]),
            "model-profile-bad-text" => strings::fill("model-profile-bad-text", &[&v(0)]),
            "model-profile-bad-projector-url" => {
                strings::fill("model-profile-bad-projector-url", &[&v(0)])
            }
            "model-profile-projector-off" => strings::fill("model-profile-projector-off", &[&v(0)]),
            "model-profile-assigned" => strings::fill("model-profile-assigned", &[&v(0), &v(1)]),
            "model-profile-placement-key" => strings::fill("model-profile-placement-key", &[&v(0)]),
            "model-profile-name-key" => strings::fill("model-profile-name-key", &[&v(0)]),
            "model-profile-stay-key" => strings::fill("model-profile-stay-key", &[&v(0)]),
            "model-profile-download-key" => strings::fill("model-profile-download-key", &[&v(0)]),
            "fit-target-format" => strings::fill("fit-target-format", &[&v(0), &v(1)]),
            "override-no-pattern" => strings::fill("override-no-pattern", &[&v(0)]),
            "override-no-device" => strings::fill("override-no-device", &[&v(0), &v(1)]),
            "override-bad-device" => strings::fill("override-bad-device", &[&v(0), &v(1)]),
            "override-tensor-space" => strings::fill("override-tensor-space", &[&v(0)]),
            "moe-cache-with-tensor-split" => strings::t("moe-cache-with-tensor-split"),
            "moe-cache-below-floor" => strings::fill("moe-cache-below-floor", &[&v(0), &v(1)]),
            "not-a-number" => strings::fill("not-a-number", &[&v(0), &v(1)]),
            "share-out-of-range" => strings::fill("share-out-of-range", &[&v(0), &v(1)]),
            "not-one-of" => strings::fill("not-one-of", &[&v(0), &v(1), &v(2)]),
            "not-json-object" => strings::fill("not-json-object", &[&v(0)]),
            "min-above-max" => strings::fill("min-above-max", &[&v(0), &v(1), &v(2), &v(3)]),
            "no-model-profile-named" => strings::fill("no-model-profile-named", &[&v(0)]),
            "model-profile-bad-value" => strings::fill("model-profile-bad-value", &[&v(0)]),
            "model-profile-model-missing" => {
                strings::fill("model-profile-model-missing", &[&v(0), &v(1), &v(2)])
            }
            "model-profile-over-memory" => {
                strings::fill("model-profile-over-memory", &[&v(0), &v(1), &v(2), &v(3)])
            }
            "model-profile-device-outside" => strings::fill(
                "model-profile-device-outside",
                &[&v(0), &v(1), &v(2), &v(3)],
            ),
            "server-bad-tags" => {
                strings::fill("server-bad-tags", &[&v(0), &v(1), &v(2), &v(3), &v(4)])
            }
            "nccl-ifname-bad" => strings::fill("nccl-ifname-bad", &[&v(0)]),
            "unknown-engine" => strings::fill("unknown-engine", &[&v(0)]),
            "server-profile-bad-id" => strings::fill("server-profile-bad-id", &[&v(0)]),
            "device-bad-name" => strings::fill("device-bad-name", &[&v(0), &v(1)]),
            "tensor-split-format" => strings::fill("tensor-split-format", &[&v(0)]),
            "instance-bad-id" => strings::fill("instance-bad-id", &[&v(0)]),
            "instance-exists" => strings::fill("instance-exists", &[&v(0)]),
            "instance-running" => strings::fill("instance-running", &[&v(0)]),
            "instance-rekeying" => strings::fill("instance-rekeying", &[&v(0)]),
            "instance-no-model-profiles" => strings::fill("instance-no-model-profiles", &[&v(0)]),
            "instance-bad-label" => strings::fill("instance-bad-label", &[&v(0)]),
            "instance-label-taken" => strings::fill("instance-label-taken", &[&v(0), &v(1)]),
            "instance-bad-group" => strings::fill("instance-bad-group", &[&v(0)]),
            "exclusive-group-boot" => strings::fill("exclusive-group-boot", &[&v(0), &v(1)]),
            "instance-profile-bad-id" => strings::fill("instance-profile-bad-id", &[&v(0)]),
            "instance-profile-exists" => strings::fill("instance-profile-exists", &[&v(0)]),
            "instance-profile-in-use" => strings::fill("instance-profile-in-use", &[&v(0), &v(1)]),
            "instance-profile-empty-carry" => strings::t("instance-profile-empty-carry"),
            "no-instance-profile-model" => {
                strings::fill("no-instance-profile-model", &[&v(0), &v(1)])
            }
            "instance-profile-model-several" => {
                strings::fill("instance-profile-model-several", &[&self.values.join(", ")])
            }
            "instance-profile-source-missing" => {
                strings::fill("instance-profile-source-missing", &[&v(0)])
            }
            "no-free-port" => strings::fill("no-free-port", &[&v(0), &v(1)]),
            "engine-ports-invalid" => strings::fill("engine-ports-invalid", &[&v(0)]),
            "node-listen-invalid" => strings::fill("node-listen-invalid", &[&v(0)]),
            "node-port-in-engine-range" => {
                strings::fill("node-port-in-engine-range", &[&v(0), &v(1)])
            }
            "engine-ports-hold-component" => {
                strings::fill("engine-ports-hold-component", &[&v(0), &v(1), &v(2)])
            }
            "node-models-dir-refused" => strings::fill("node-models-dir-refused", &[&v(0)]),
            "node-models-dir-missing" => strings::fill("node-models-dir-missing", &[&v(0)]),
            "node-models-dir-no-access" => {
                strings::fill("node-models-dir-no-access", &[&v(0), &v(1)])
            }
            "node-models-dir-busy" => strings::t("node-models-dir-busy"),
            "node-models-dir-not-local" => strings::fill("node-models-dir-not-local", &[&v(0)]),
            "node-models-dir-link" => strings::fill("node-models-dir-link", &[&v(0), &v(1)]),
            "node-models-dir-services-no-read" => strings::fill(
                "node-models-dir-services-no-read",
                &[&v(0), &quoted_folder(v(0))],
            ),
            "node-file-unreadable" => strings::fill("node-file-unreadable", &[&v(0)]),
            "gateway-not-installed" => strings::t("gateway-not-installed"),
            "gateway-setting-invalid" => strings::t("gateway-setting-invalid"),
            "gateway-in-flight-invalid" => strings::fill("gateway-in-flight-invalid", &[&v(0)]),
            "gateway-queue-length-invalid" => {
                strings::fill("gateway-queue-length-invalid", &[&v(0)])
            }
            "gateway-queue-wait-invalid" => strings::fill("gateway-queue-wait-invalid", &[&v(0)]),
            "gateway-body-size-invalid" => strings::fill("gateway-body-size-invalid", &[&v(0)]),
            "gateway-affinity-ttl-invalid" => {
                strings::fill("gateway-affinity-ttl-invalid", &[&v(0)])
            }
            "gateway-keepalive-invalid" => strings::fill("gateway-keepalive-invalid", &[&v(0)]),
            "gateway-keepalive-idle-invalid" => {
                strings::fill("gateway-keepalive-idle-invalid", &[&v(0)])
            }
            "gateway-keepalive-interval-invalid" => {
                strings::fill("gateway-keepalive-interval-invalid", &[&v(0)])
            }
            "gateway-keepalive-count-invalid" => {
                strings::fill("gateway-keepalive-count-invalid", &[&v(0)])
            }
            "gateway-switch-invalid" => {
                strings::fill("gateway-switch-invalid", &[&v(0), &v(1), &v(2), &v(3)])
            }
            "node-listen-unavailable" => strings::fill("node-listen-unavailable", &[&v(0)]),
            "node-setting-unknown" => strings::fill("node-setting-unknown", &[&v(0)]),
            "session-idle-invalid" => strings::fill("session-idle-invalid", &[&v(0), &v(1), &v(2)]),
            "profile-bad-name" => strings::fill("profile-bad-name", &[&v(0)]),
            "profile-name-taken" => strings::fill("profile-name-taken", &[&v(0)]),
            "hf-token-invalid" => strings::t("hf-token-invalid"),
            "api-key-record-invalid" => strings::fill("api-key-record-invalid", &[&v(0)]),
            "api-keys-full" => strings::fill("api-keys-full", &[&v(0)]),
            "api-key-unknown" => strings::t("api-key-unknown"),
            "api-key-no-random" => strings::t("api-key-no-random"),
            "api-key-name-invalid" => strings::t("api-key-name-invalid"),
            "api-key-no-account" => strings::t("api-key-no-account"),
            "no-id-space" => strings::fill("no-id-space", &[&v(0)]),
            "models-dir-not-writable" => {
                strings::fill("models-dir-not-writable", &[&v(0), &v(1), &v(2), &v(3)])
            }
            "download-busy" => strings::t("download-busy"),
            "download-running" => strings::t("download-running"),
            "download-placed-path-refused" => {
                strings::fill("download-placed-path-refused", &[&v(0)])
            }
            "download-name-unwritable" => strings::fill("download-name-unwritable", &[&v(0)]),
            "download-child-not-wired" => strings::t("download-child-not-wired"),
            "download-unknown" => strings::fill("download-unknown", &[&v(0)]),
            "not-on-this-os" => strings::t("not-on-this-os"),
            "model-profile-file-shared" => {
                // One value per profile; a terminal line joins them.
                let others = self.values.iter().skip(1).cloned().collect::<Vec<_>>();
                strings::fill("model-profile-file-shared", &[&v(0), &others.join(", ")])
            }
            "remove-child-not-wired" => strings::t("remove-child-not-wired"),
            "remove-job-failed" => strings::fill("remove-job-failed", &[&v(0)]),
            "bind-invalid" => strings::t("bind-invalid"),
            "bind-loopback-interface" => strings::t("bind-loopback-interface"),
            "bind-interface-unknown" => strings::fill("bind-interface-unknown", &[&v(0)]),
            "bind-no-address" => strings::t("bind-no-address"),
            "server-unknown-key" => strings::fill("server-unknown-key", &[&v(0)]),
            "model-profile-unknown-key" => strings::fill("model-profile-unknown-key", &[&v(0)]),
            "strata-split-engine-off-only" => {
                strings::fill("strata-split-engine-off-only", &[&v(0)])
            }
            "strata-gpu-list" => strings::fill("strata-gpu-list", &[&v(0)]),
            "strata-backend-unset" => strings::fill("strata-backend-unset", &[&v(0), &v(1)]),
            "strata-backend-not-installed" => {
                strings::fill("strata-backend-not-installed", &[&v(0)])
            }
            "strata-model-key-missing" => strings::fill("strata-model-key-missing", &[&v(0)]),
            "strata-shape-engine" => strings::fill("strata-shape-engine", &[&v(0), &v(1)]),
            "strata-build-json" => strings::fill("strata-build-json", &[&v(0), &v(1)]),
            "strata-lib-dir" => strings::fill("strata-lib-dir", &[&v(0), &v(1)]),
            "strata-shape-key" => strings::fill("strata-shape-key", &[&v(0), &v(1)]),
            "strata-kv-value" => strings::fill("strata-kv-value", &[&v(0), &v(1)]),
            "model-profile-neutral-in-form" => {
                strings::fill("model-profile-neutral-in-form", &[&v(0)])
            }
            "model-profile-engine-key" => strings::fill("model-profile-engine-key", &[&v(0)]),
            "model-profile-neutral-name" => {
                strings::fill("model-profile-neutral-name", &[&v(0), &v(1)])
            }
            "strata-form-exists" => strings::fill("strata-form-exists", &[&v(0)]),
            "strata-write-path" => strings::fill("strata-write-path", &[&v(0), &v(1)]),
            "strata-one-model" => strings::t("strata-one-model"),
            "strata-one-address" => strings::t("strata-one-address"),
            "strata-sampling-out-of-range" => {
                strings::fill("strata-sampling-out-of-range", &[&v(0), &v(1)])
            }
            "strata-bind-interface-absent" => {
                strings::fill("strata-bind-interface-absent", &[&v(0)])
            }
            "strata-log-move-failed" => strings::fill("strata-log-move-failed", &[&v(0), &v(1)]),
            "strata-pool-sections" => strings::t("strata-pool-sections"),
            "strata-spec-needs-prefill" => strings::t("strata-spec-needs-prefill"),
            "strata-spec-needs-prefill-in" => {
                strings::fill("strata-spec-needs-prefill-in", &[&v(0)])
            }
            "strata-delete-files" => strings::fill("strata-delete-files", &[&v(0)]),
            "strata-pool-line" => strings::fill("strata-pool-line", &[&v(0), &v(1)]),
            "ini-line-not-read" => strings::fill("ini-line-not-read", &[&v(0)]),
            "strata-scan-failed" => {
                strings::fill("strata-scan-failed", &[&scan_reason(&self.values)])
            }
            "strata-scan-nothing" => strings::fill("strata-scan-nothing", &[&v(0)]),
            "strata-backend-ambiguous" => strings::fill("strata-backend-ambiguous", &[&v(0)]),
            "strata-profile-no-model" => strings::fill("strata-profile-no-model", &[&v(0)]),
            "strata-model-path-bad" => strings::fill("strata-model-path-bad", &[&v(0)]),
            "strata-line-over-cap" => strings::t("strata-line-over-cap"),
            "strata-run-config-bad" => strings::t("strata-run-config-bad"),
            "strata-placed-path-refused" => strings::fill("strata-placed-path-refused", &[&v(0)]),
            "strata-line-bad" => strings::t("strata-line-bad"),
            "strata-build-unknown" => strings::fill("strata-build-unknown", &[&v(0)]),
            "strata-files-missing" => strings::t("strata-files-missing"),
            "strata-discard-unsafe" => strings::t("strata-discard-unsafe"),
            "strata-instance-profile-unknown" => {
                strings::fill("strata-instance-profile-unknown", &[&v(0)])
            }
            "strata-expert-profile-save-twice" => strings::t("strata-expert-profile-save-twice"),
            "strata-import-read" => strings::fill("strata-import-read", &[&v(0)]),
            "strata-import-profile" => strings::fill("strata-import-profile", &[&v(0)]),
            "strata-import-no-profile" => strings::t("strata-import-no-profile"),
            "strata-import-key" => strings::fill("strata-import-key", &[&v(0)]),
            "strata-import-flag" => strings::fill("strata-import-flag", &[&v(0)]),
            "strata-import-env" => strings::fill("strata-import-env", &[&v(0)]),
            "strata-import-exe" => strings::fill("strata-import-exe", &[&v(0)]),
            "strata-import-twice" => strings::fill("strata-import-twice", &[&v(0)]),
            "strata-import-backend" => strings::t("strata-import-backend"),
            "strata-import-switch" => strings::fill("strata-import-switch", &[&v(0)]),
            "strata-import-withheld" => strings::fill("strata-import-withheld", &[&v(0)]),
            other => other.to_string(),
        }
    }
}

// ── The rules, one function each, shared with the configurator ──────────

/// llama.cpp's `--models-max` when server.ini sets none (`common_params::models_max`).
pub const LLAMA_MODELS_MAX_DEFAULT: i32 = 4;

/// The ranges llama.cpp's argument parser accepts for the `--spec-ngram-*`
/// keys (common/arg.cpp): a lookup or draft length, a draft-count bound (0 is
/// valid) and a hit count (stored as a `uint16_t`).
pub const NGRAM_SIZE: RangeInclusive<i32> = 1..=1024;
pub const NGRAM_DRAFT: RangeInclusive<i32> = 0..=1024;
pub const NGRAM_HITS: RangeInclusive<i32> = 1..=u16::MAX as i32;

/// Every integer key of a model profile with the values it takes: the web UI
/// edits each field with the same range.
pub const MODEL_PROFILE_INT_KEYS: [(&str, RangeInclusive<i32>); 30] = [
    ("image-min-tokens", INT_POSITIVE),
    ("image-max-tokens", INT_POSITIVE),
    ("spec-draft-n-max", INT_POSITIVE),
    ("spec-draft-n-min", INT_NON_NEGATIVE),
    ("spec-draft-n-ubatch", INT_NON_NEGATIVE),
    ("moe-cache-mib", INT_NON_NEGATIVE),
    // 0 is "no layer's experts on the CPU"; the top is `gguf_shape::shape_of`'s
    // block cap, so no real model is refused and a loop value is.
    ("n-cpu-moe", 0..=4096),
    // 0 is llama.cpp's "the context from the model".
    ("ctx-size", INT_NON_NEGATIVE),
    ("parallel", INT_POSITIVE),
    ("kv-unified-per-slot", INT_POSITIVE),
    ("batch-size", INT_POSITIVE),
    ("ubatch-size", INT_POSITIVE),
    ("cache-ram", INT_ANY),
    ("cache-reuse", INT_POSITIVE),
    ("ctx-checkpoints", INT_NON_NEGATIVE),
    ("checkpoint-min-step", INT_NON_NEGATIVE),
    ("fit-ctx", INT_POSITIVE),
    ("reasoning-budget", INT_ANY),
    ("n-predict", INT_ANY),
    ("top-k", INT_ANY),
    ("spec-ngram-mod-n-match", NGRAM_SIZE),
    ("spec-ngram-mod-n-min", NGRAM_DRAFT),
    ("spec-ngram-mod-n-max", NGRAM_DRAFT),
    ("spec-ngram-simple-size-n", NGRAM_SIZE),
    ("spec-ngram-simple-size-m", NGRAM_SIZE),
    ("spec-ngram-map-k-size-n", NGRAM_SIZE),
    ("spec-ngram-map-k-size-m", NGRAM_SIZE),
    ("spec-ngram-map-k4v-size-n", NGRAM_SIZE),
    ("spec-ngram-map-k4v-size-m", NGRAM_SIZE),
    ("spec-ngram-map-k4v-min-hits", NGRAM_HITS),
];

/// The float keys of a model profile: llama.cpp reads each with `std::stof`.
pub const MODEL_PROFILE_FLOAT_KEYS: [&str; 6] = [
    "temp",
    "top-p",
    "min-p",
    "repeat-penalty",
    "presence-penalty",
    "spec-draft-p-min",
];

/// Every type llama.cpp accepts for the KV cache, highest precision first
/// (`kv_cache_types` in common/arg.cpp).
pub const KV_CACHE_TYPES: &[&str] = &[
    "f32", "f16", "bf16", "f8_e4m3", "q8_0", "q5_1", "q5_0", "q4_1", "q4_0", "iq4_nl",
];

/// The values of `reasoning` llama.cpp takes (`is_truthy`, `is_falsey`,
/// `is_autoy` in common/arg.cpp).
const REASONING: &[&str] = &[
    "on", "enabled", "true", "1", "off", "disabled", "false", "0", "auto", "-1",
];

/// The enum keys of a model profile with every value llama.cpp takes for each: it
/// throws on any other and the model never loads (common/arg.cpp,
/// `common_reasoning_format_from_name` in common/chat.cpp).
pub const MODEL_PROFILE_ENUM_KEYS: [(&str, &[&str]); 10] = [
    ("split-mode", &["none", "layer", "row", "tensor"]),
    ("pooling", &["none", "mean", "cls", "last", "rank"]),
    ("cache-type-k", KV_CACHE_TYPES),
    ("cache-type-v", KV_CACHE_TYPES),
    ("spec-draft-type-k", KV_CACHE_TYPES),
    ("spec-draft-type-v", KV_CACHE_TYPES),
    ("reasoning", REASONING),
    (
        "reasoning-format",
        &["auto", "none", "deepseek", "deepseek-legacy"],
    ),
    ("lazy-mode", &["on", "auto", "off"]),
    ("load-mode", &crate::server_cfg::LOAD_MODES),
];

/// The entries of the comma-separated `spec-type` llama.cpp takes
/// (`common_speculative_type_from_name_map` in common/speculative.cpp).
pub const SPEC_TYPES: &[&str] = &[
    "none",
    "draft-simple",
    "draft-eagle3",
    "draft-mtp",
    "draft-dflash",
    "draft-dspark",
    "ngram-simple",
    "ngram-map-k",
    "ngram-map-k4v",
    "ngram-mod",
    "ngram-cache",
];

/// The model profile keys that bound a value from both sides: (minimum, maximum).
pub const MODEL_PROFILE_MIN_MAX_KEYS: [(&str, &str); 3] = [
    ("image-min-tokens", "image-max-tokens"),
    ("spec-draft-n-min", "spec-draft-n-max"),
    ("spec-ngram-mod-n-min", "spec-ngram-mod-n-max"),
];

/// The model profile keys the web may write, the table of "Saving a model profile from the
/// web" in `ARCHITECTURE.md`: every key `pai-app` `model_profiles::render_section` can
/// write that a control the model profile page enables sends. The bff's
/// `PUT /api/profiles/model/{id}/document` accepts a key of its llama.cpp form only when
/// it is one of these, in this exact spelling (llama-server knows a key only in its own
/// case, so an unlisted name is refused rather than written), or one of the keys the bff
/// takes with a `null` alone, to remove them; a neutral key is refused there, since the
/// body carries the neutral values apart.
///
/// The `pai-app` test `web_key_lists_are_exactly_what_render_section_writes`
/// pins this list and [`MODEL_PROFILE_KEYS_NOT_ON_WEB`] against the writer: the keys of
/// a fully populated model profile, read by `ini::parse_sections`, are the union of
/// the two, and the two share no key.
pub const WEB_MODEL_PROFILE_KEYS: &[&str] = &[
    // The model source: the file pick of the node's models folder, and the
    // repository and the file inside it ("Choosing the model file on the web").
    "model",
    "hf-repo",
    "hf-file",
    // The Assets card's file picks and the draft's repository.
    "mmproj",
    "mmproj-url",
    "no-mmproj",
    "model-draft",
    "hf-repo-draft",
    // The extra GGUF shards (llama.cpp `--ple`): one text field of the Assets card.
    "ple",
    // Resource and context card.
    "ctx-size",
    "parallel",
    "kv-unified",
    "kv-unified-per-slot",
    "batch-size",
    "ubatch-size",
    // Embeddings card.
    "embeddings",
    "pooling",
    // KV cache card.
    "cache-type-k",
    "cache-type-v",
    "flash-attn",
    "cache-ram",
    "cache-reuse",
    "ctx-checkpoints",
    "checkpoint-min-step",
    // Sampling overrides card.
    "temp",
    "top-k",
    "top-p",
    "min-p",
    "repeat-penalty",
    "presence-penalty",
    "backend-sampling",
    // Advanced card.
    "load-on-startup",
    "chat-template-kwargs",
    // Chat and reasoning card.
    "jinja",
    "prefill-assistant",
    "reasoning",
    "reasoning-format",
    "reasoning-effort",
    "reasoning-preserve",
    "reasoning-budget",
    "reasoning-budget-message",
    "n-predict",
    // Vision card.
    "mmproj-offload",
    "mmproj-device",
    "image-min-tokens",
    "image-max-tokens",
    // Hardware card, the MoE keys of it in `MODEL_PROFILE_KEYS_NOT_ON_WEB`.
    "n-gpu-layers",
    "n-cpu-moe",
    "n-cpu-ffn",
    "op-offload",
    "repack",
    "no-host",
    "lazy-mode",
    "load-mode",
    "fit",
    "fit-ctx",
    "fit-target",
    "device-draft",
    "n-gpu-layers-draft",
    // The GPU distribution card.
    "device",
    "split-mode",
    "tensor-split",
    // The tensor placement card.
    "override-tensor",
    // Speculative decoding card.
    "spec-type",
    "spec-draft-n-max",
    "spec-draft-p-min",
    "spec-draft-n-min",
    "spec-draft-n-ubatch",
    "spec-draft-type-k",
    "spec-draft-type-v",
    "spec-ngram-mod-n-match",
    "spec-ngram-mod-n-min",
    "spec-ngram-mod-n-max",
    "spec-ngram-simple-size-n",
    "spec-ngram-simple-size-m",
    "spec-ngram-map-k-size-n",
    "spec-ngram-map-k-size-m",
    "spec-ngram-map-k4v-size-n",
    "spec-ngram-map-k4v-size-m",
    "spec-ngram-map-k4v-min-hits",
];

/// The model profile keys `pai-app` `model_profiles::render_section` writes that no control
/// of the model profile page enables yet, each with the slice that enables it in the design's
/// table: the Assets card's file picks. A body key here is refused like an unknown one. A slice
/// that enables one moves the key to [`WEB_MODEL_PROFILE_KEYS`], in the same commit as its
/// control. The MoE keys are entry keys ([`PLACEMENT_KEYS`]): they are edited on the
/// configuration page, never on the model profile page, so they stay in this list by design.
pub const MODEL_PROFILE_KEYS_NOT_ON_WEB: &[&str] = &[
    // The MoE keys: entry keys, edited on the configuration page.
    "moe-cache-mib",
    "moe-cache-cpu-share",
];

/// The model profile keys that MOVE into the instance profile's entry
/// `[<p>/<m>]` (`ARCHITECTURE.md`, "Instance profiles", the placement and
/// memory amendment): a key that says where the weights go, or is sized by the
/// memory of the hardware. The model profile keeps the file, the sampling and
/// the behaviour, so it becomes hardware-independent. Every key of the model
/// profile key set is in this list or in [`MODEL_PROFILE_STAY_KEYS`], never in
/// both.
pub const PLACEMENT_KEYS: &[&str] = &[
    // Tensor split card: the GPUs and how the tensors spread over them.
    "device",
    "split-mode",
    "tensor-split",
    "override-tensor",
    // That card's MoE keys: how many layers sit on a GPU, and the expert cache.
    "n-gpu-layers",
    "n-cpu-moe",
    "n-cpu-ffn",
    "moe-cache-mib",
    "moe-cache-cpu-share",
    "op-offload",
    "repack",
    "no-host",
    "lazy-mode",
    "load-mode",
    // Memory fit card: the target the load is fitted to.
    "fit",
    "fit-ctx",
    "fit-target",
    // The draft model and the vision projector: which GPU carries them.
    "device-draft",
    "n-gpu-layers-draft",
    "mmproj-device",
    "mmproj-offload",
    // Resource and context card: the size of the context is the memory the pair
    // must find, and the batches are scaled by it.
    "ctx-size",
    "parallel",
    "kv-unified",
    "kv-unified-per-slot",
    "batch-size",
    "ubatch-size",
    // KV cache card: both cache types, sized by the memory of the pair like the
    // context is, the size of the cache, and the context checkpoints.
    "cache-type-k",
    "cache-type-v",
    "flash-attn",
    "cache-ram",
    "ctx-checkpoints",
    "checkpoint-min-step",
    // Speculation card: the draft runs on a GPU of the pair, and its ubatch and
    // cache types are sized by that GPU.
    "spec-draft-n-ubatch",
    "spec-draft-type-k",
    "spec-draft-type-v",
    // Advanced card: the models that sit in memory from the start, counted over
    // the pair (the load-on-startup memory check, section E).
    "load-on-startup",
];

/// The model profile keys that STAY in the model profile
/// ([`PLACEMENT_KEYS`] is the list that moves).
pub const MODEL_PROFILE_STAY_KEYS: &[&str] = &[
    // The model source: the file, and the repository and the file in it.
    "model",
    "hf-repo",
    "hf-file",
    // The vision projector file: what is loaded, not where.
    "mmproj",
    // The projector's URL and the switch off of the automatic one: what is loaded.
    "mmproj-url",
    "no-mmproj",
    // The draft model file: what is loaded, not where.
    "model-draft",
    // The draft model's repository: what is loaded, not where.
    "hf-repo-draft",
    // The extra GGUF shards (`--ple`): what is loaded, not where.
    "ple",
    // Sampling overrides card: the model's voice, the same in every instance.
    "temp",
    "top-k",
    "top-p",
    "min-p",
    "repeat-penalty",
    "presence-penalty",
    "backend-sampling",
    // Chat and reasoning card.
    "n-predict",
    "jinja",
    "chat-template-kwargs",
    "prefill-assistant",
    "reasoning",
    "reasoning-format",
    "reasoning-effort",
    "reasoning-preserve",
    "reasoning-budget",
    "reasoning-budget-message",
    // Embeddings card: a mode of the model.
    "embeddings",
    "pooling",
    // KV cache card: how much of the cache is kept for the next request, a
    // reuse chunk and not a size.
    "cache-reuse",
    // Vision card: the tokens an image takes, read from the model.
    "image-min-tokens",
    "image-max-tokens",
    // Speculation card: the method and its bounds, not the draft's memory.
    "spec-type",
    "spec-draft-n-max",
    "spec-draft-n-min",
    "spec-draft-p-min",
    // The n-gram speculators' tuning: every key of that family.
    "spec-ngram-mod-n-match",
    "spec-ngram-mod-n-min",
    "spec-ngram-mod-n-max",
    "spec-ngram-simple-size-n",
    "spec-ngram-simple-size-m",
    "spec-ngram-map-k-size-n",
    "spec-ngram-map-k-size-m",
    "spec-ngram-map-k4v-size-n",
    "spec-ngram-map-k4v-size-m",
    "spec-ngram-map-k4v-min-hits",
];

/// The ports a listener can bind.
pub const PORT: RangeInclusive<i32> = 1..=65535;

/// The integer keys of server.ini a save refuses a mistyped value for, with the
/// values each takes: a port a
/// listener can bind, a `ModelsMax` of 0 or more (0 = unlimited), a margin of
/// 0 or more, one of llama.cpp's log levels.
pub const SERVER_INT_KEYS: [(&str, RangeInclusive<i32>); 4] = [
    ("Port", PORT),
    ("ModelsMax", INT_NON_NEGATIVE),
    ("ModelsMemoryMargin", INT_NON_NEGATIVE),
    ("LogVerbosity", LOG_VERBOSITY),
];

/// llama.cpp's log levels (`-lv`), as the server page's dropdown offers them.
pub const LOG_VERBOSITY: RangeInclusive<i32> = 0..=5;

/// The range of the server.ini integer key `key` in [`SERVER_INT_KEYS`].
pub fn server_int_range(key: &str) -> Option<RangeInclusive<i32>> {
    SERVER_INT_KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, r)| r.clone())
}

/// The range of the model profile integer key `key` in [`MODEL_PROFILE_INT_KEYS`].
pub fn model_profile_int_range(key: &str) -> Option<RangeInclusive<i32>> {
    MODEL_PROFILE_INT_KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, r)| r.clone())
}

/// The model profile keys whose value is free text: a `;` or `#` in one would be cut
/// off as an inline comment on reload, here and by llama-server alike. `hf-repo`
/// and `hf-file` carry a repository and a file name, so they are here too.
const MODEL_PROFILE_TEXT_KEYS: [&str; 12] = [
    "model",
    "mmproj",
    "mmproj-url",
    "model-draft",
    "ple",
    "chat-template-kwargs",
    "override-tensor",
    "reasoning-budget-message",
    "fit-target",
    "hf-repo",
    "hf-file",
    "hf-repo-draft",
];

/// The server.ini keys whose value is free text (paths, a URL, a key, the GPU
/// list: its own rule judges a shape no marker can ride in, so the marker rule
/// has to run on the line as written).
const SERVER_TEXT_KEYS: [&str; 5] = [
    "ModelsDir",
    "StateDir",
    "OpencodeBaseUrl",
    "OpencodeApiKey",
    "Devices",
];

/// `text`, the value of `key`, as a whole number in `range`.
pub fn whole_number(key: &str, text: &str, range: &RangeInclusive<i32>) -> Result<(), Refusal> {
    if ini::parse_int_in(text, range).is_some() {
        return Ok(());
    }
    Err(Refusal::new(
        "not-whole-number-in-range",
        &[&key, &text.trim(), range.start(), range.end()],
    ))
}

/// The text rule of a value a save writes into a model profile (S7m1): a value that is blank, has a
/// space at an end or carries a control character is `model-profile-bad-text`, then the comment
/// markers rule ([`comment_markers`]).
pub fn model_value_text(key: &str, value: &str) -> Result<(), Refusal> {
    if value.is_empty() || value.trim() != value || value.chars().any(char::is_control) {
        return Err(Refusal::new("model-profile-bad-text", &[&key]));
    }
    comment_markers(key, value)
}

/// No `;` or `#` in the value of `field`: the INI format has no escaping.
pub fn comment_markers(field: &str, value: &str) -> Result<(), Refusal> {
    if value.contains([';', '#']) {
        Err(Refusal::new("comment-markers", &[&field]))
    } else {
        Ok(())
    }
}

/// True if `id` uses only the section-header charset (letters, digits, `.`,
/// `-`, `_`): `[`/`]`/newline break the section structure; `;`/`#` read as a
/// comment.
pub fn valid_model_profile_id(id: &str) -> bool {
    id.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// A model profile id that can be a section name, not empty.
pub fn model_profile_id(id: &str) -> Result<(), Refusal> {
    if id.is_empty() || !valid_model_profile_id(id) {
        Err(Refusal::new("invalid-model-profile-id", &[&id]))
    } else {
        Ok(())
    }
}

/// A model profile names its model with ONE source: `model`, a file of the
/// node, not blank. A not-blank `hf_repo`, the Hugging Face pick the web
/// writes, is refused with `model-profile-download-key` (rule 6, CM4: the
/// model is downloaded to the node before a profile names it). The save's
/// rule, the one the file picker answers to. The whole-file rule is
/// [`model_profile_has_model`], which takes every [`FETCH_KEYS`] key:
/// `model-url` and `docker-repo` name a model to the engine and are not fields
/// of the configurator's schema, so a save never sees one.
pub fn model_profile_source(id: &str, model: &str, hf_repo: &str) -> Result<(), Refusal> {
    if !hf_repo.trim().is_empty() {
        return Err(Refusal::new("model-profile-download-key", &[&"hf-repo"]));
    }
    if model.trim().is_empty() && hf_repo.trim().is_empty() {
        Err(Refusal::new("model-profile-no-model", &[&id]))
    } else {
        Ok(())
    }
}

/// The keys whose value replaces the file with one the engine downloads:
/// `hf-repo` fetches it from a repository (`hf-file` names the file inside it,
/// and is no model of its own), `model-url` and `docker-repo` replace the value
/// with a URL and an image (llama.cpp `common/arg.cpp`). A profile holding one
/// of these names its model without a `model` line, and its file is not on the
/// node: the manager's model-file check skips it (`service.rs`).
pub const FETCH_KEYS: [&str; 3] = ["hf-repo", "model-url", "docker-repo"];

/// The keys that make llama.cpp write a download into the models folder
/// (`LLAMA_CACHE`): the long spellings the configurator writes, `FETCH_KEYS`
/// plus `hf-repo-draft` and `mmproj-url` (`ARCHITECTURE.md`, "A download the
/// instance cannot write", DW1). `FETCH_KEYS` stays as it is.
pub const DOWNLOAD_KEYS: [&str; 5] = [
    "hf-repo",
    "hf-repo-draft",
    "model-url",
    "mmproj-url",
    "docker-repo",
];

/// The other names llama.cpp's `common/arg.cpp` gives the same fetching flags:
/// short args and environment names. A preset INI resolves a key through every
/// arg name without its dashes and every environment name, so a section holding
/// one of these holds the same download.
pub const DOWNLOAD_KEY_ALIASES: [&str; 15] = [
    "hf",
    "hfr",
    "hff",
    "spec-draft-hf",
    "hfd",
    "hfrd",
    "mu",
    "mmu",
    "dr",
    "LLAMA_ARG_HF_REPO",
    "LLAMA_ARG_HF_FILE",
    "LLAMA_ARG_SPEC_DRAFT_HF_REPO",
    "LLAMA_ARG_MODEL_URL",
    "LLAMA_ARG_MMPROJ_URL",
    "LLAMA_ARG_DOCKER_REPO",
];

/// Rule 6 of "An instance serves only its own model profiles"
/// (ARCHITECTURE.md, decision 6): a write holds no download key. The first key
/// of [`DOWNLOAD_KEYS`], `hf-file` or [`DOWNLOAD_KEY_ALIASES`] whose value is
/// not blank is refused with `model-profile-download-key`, naming the key as
/// written: the model must be on the node first, named by `model`. `get` is the
/// section's value of a key, as [`model_profile_values`] takes it.
pub fn download_key(get: impl Fn(&str) -> Option<String>) -> Result<(), Refusal> {
    for key in DOWNLOAD_KEYS
        .into_iter()
        .chain(["hf-file"])
        .chain(DOWNLOAD_KEY_ALIASES)
    {
        if get(key).is_some_and(|v| !v.trim().is_empty()) {
            return Err(Refusal::new("model-profile-download-key", &[&key]));
        }
    }
    Ok(())
}

/// A model profile names its model: a not-blank `model`, or a not-blank key of
/// [`FETCH_KEYS`] (the Hugging Face pick the web writes has no file of the
/// node). Blank is no name: `model =` alone, and `hf-file` on its own, are
/// refused.
fn model_profile_has_model(s: &RawSection) -> bool {
    let named = |key: &str| s.get(key).is_some_and(|v| !v.trim().is_empty());
    named("model") || FETCH_KEYS.iter().any(|key| named(key))
}

/// The model files a model profile's `model` value names, in the order a check
/// looks for them: the one file as written, or every shard of a split model
/// when the value names one (a file stem ending `-NNNNN-of-NNNNN`, the names
/// llama.cpp writes, `{base}-{NNNNN}-of-{NNNNN}.{ext}`: `model_scan`,
/// `gguf::read_tensors`). A value that is not blank always names at least
/// itself, whatever its spelling. Empty for a blank value: the profile has no
/// file of its own; a save no longer accepts `hf-repo` (rule 6,
/// [`model_profile_source`]). The list is the whole of what the model-file
/// check looks at, so a repository in `hf-repo` adds nothing to look for.
pub fn model_files_of(model: &str) -> Vec<String> {
    let value = model.trim();
    if value.is_empty() {
        return Vec::new();
    }
    // The file name, after the last separator of either spelling.
    let cut = value
        .rfind('/')
        .map(|i| i + 1)
        .max(value.rfind('\\').map(|i| i + 1))
        .unwrap_or(0);
    let (dir, name) = value.split_at(cut);
    // The extension keeps its `.` so every shard name rebuilds byte for byte.
    let (stem, ext) = match name.rfind('.').filter(|dot| *dot > 0) {
        Some(dot) => (&name[..dot], &name[dot..]),
        None => (name, ""),
    };
    let Some((base, _)) = gguf_shape::split_shard_suffix(stem) else {
        return vec![value.to_string()];
    };
    // split_shard_suffix checked the 5 trailing digits of the total.
    let total = stem[stem.len() - 5..].parse::<usize>().unwrap_or(0);
    if total == 0 {
        return vec![value.to_string()];
    }
    (1..=total)
        .map(|i| format!("{dir}{base}-{i:05}-of-{total:05}{ext}"))
        .collect()
}

/// `fit-target` as llama.cpp takes it: MiB as whole numbers, one for every
/// device or one per device separated by `,`. Empty = the key is omitted.
/// llama.cpp's `std::stoull` throws on a stray word and the model never loads.
pub fn fit_target(v: &str) -> Result<(), Refusal> {
    let v = v.trim();
    if v.is_empty()
        || v.split(',')
            .all(|n| !n.trim().is_empty() && n.trim().bytes().all(|b| b.is_ascii_digit()))
    {
        Ok(())
    } else {
        Err(Refusal::new("fit-target-format", &[&v, &"MiB"]))
    }
}

/// `override-tensor` as llama.cpp splits it: rules on `,`, each at its first
/// `=` into a pattern and a device; a rule without either is a `throw` while
/// the arguments are parsed. The position is 1-based.
///
/// J1 of "Layers, MoE and tensor placement on the web model profile page"
/// (ARCHITECTURE.md 5) adds what the web editor is judged on, and only on a key
/// line the write changed (`changed`, the exemption [`model_profile_rules]`
/// carries for `comment_markers`): a space at the ends of a pattern or of a
/// device (`override-tensor-space`, the position of the rule: llama.cpp keeps
/// the space, so the pattern matches no tensor and
/// `ggml_backend_dev_by_name` looks a name with a space in it up and finds no
/// device), and the device's shape (`override-bad-device`: a device id,
/// `[A-Za-z0-9_]+`, `CPU` only in the spelling llama.cpp uses, the device a card
/// name and not a description as `--device` takes). The pattern is the caller's:
/// llama.cpp compiles it as a regex, and a pattern it cannot read is its answer
/// at load time, not this rule's.
pub fn override_tensor(s: &str, changed: bool) -> Result<(), Refusal> {
    for (i, raw) in s.split(',').filter(|r| !r.trim().is_empty()).enumerate() {
        let n = i + 1;
        let rule = raw.trim();
        let (raw_pattern, raw_device) = rule.split_once('=').unwrap_or((rule, ""));
        let pattern = raw_pattern.trim();
        if pattern.is_empty() {
            return Err(Refusal::new("override-no-pattern", &[&n]));
        }
        let device = raw_device.trim();
        if device.is_empty() {
            return Err(Refusal::new("override-no-device", &[&n, &pattern]));
        }
        if changed {
            // The two parts as the rule's own text has them, against what the
            // reader keeps: a space at the ends of one is in the pattern, or in
            // the name `ggml_backend_dev_by_name` looks up.
            let (raw_pattern, raw_device) = raw.split_once('=').unwrap_or((raw, ""));
            if raw_pattern != pattern || raw_device != device {
                return Err(Refusal::new("override-tensor-space", &[&n]));
            }
            let id = device
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !id || (device.eq_ignore_ascii_case("cpu") && device != "CPU") {
                return Err(Refusal::new("override-bad-device", &[&n, &device]));
            }
        }
    }
    Ok(())
}

/// A positive `moe-cache-mib` under `split-mode = tensor` is a model that never
/// loads: `llama_moe_cache` throws "MoE cache does not support tensor
/// parallelism" at context creation. 0 is "no cache" and passes.
pub fn moe_cache_split(moe_cache_mib: Option<i32>, split_mode: &str) -> Result<(), Refusal> {
    if moe_cache_mib.is_some_and(|v| v > 0) && split_mode.trim() == "tensor" {
        Err(Refusal::new("moe-cache-with-tensor-split", &[]))
    } else {
        Ok(())
    }
}

/// The keys whose value is a list of device ids: one rule for all three.
pub const DEVICE_LIST_KEYS: [&str; 3] = ["device", "device-draft", "mmproj-device"];

/// One device list (a model profile's `device`, `device-draft`,
/// `mmproj-device`, and the server profile's `Devices`, the key `--device`
/// takes) as llama.cpp reads it: `parse_device_list` in `common/arg.cpp`
/// splits the value at `,`, keeps each entry byte for byte (it trims nothing),
/// and throws on an empty entry, on an entry naming the CPU device and on
/// `none` beside another name, so the model never loads. `value` is the value
/// the reader of the file sees (the preset reader `common/preset.cpp` drops
/// the spaces after `=`, ends the value at the spaces before a
/// `;`/`#`/newline and cuts it at the first `;` or `#`, which is
/// [`RawSection::get`]): an entry keeps the spaces inside the value, and
/// neither marker can ride in one, the value ending at the first. A line
/// carrying one is refused by [`comment_markers`], never here (this rule reads
/// `ROCm0;x` as one entry of the right shape): `Devices` is in the free-text
/// server keys for it, and a body value with a marker is the bff's 422
/// `comment-markers` for every key. An `=` does ride in an entry, and is
/// refused here: llama.cpp looks that name up and finds no device. The names
/// are judged by their shape only, never against the node's probe: an id the
/// probe does not answer is a value llama.cpp takes. Refused with
/// `device-bad-name`, naming the key and the entry.
pub fn device_list(key: &str, value: &str) -> Result<(), Refusal> {
    if value.is_empty() {
        return Ok(());
    }
    let entries = value.split(',').collect::<Vec<_>>();
    for entry in entries.iter() {
        let bad = entry.is_empty()
            || entry.chars().any(char::is_whitespace)
            || entry.contains('=')
            || entry.eq_ignore_ascii_case("CPU")
            // `none` beside another name: llama.cpp looks a device named
            // "none" up and finds none.
            || (entries.len() > 1 && entry.eq_ignore_ascii_case("none"));
        if bad {
            return Err(Refusal::new("device-bad-name", &[&key, &entry]));
        }
    }
    Ok(())
}

/// The first GPU a model profile section names (the entries of `device`,
/// `device-draft` and `mmproj-device`, and the device of each `override-tensor`
/// rule, `CPU` and `none` naming none) that lies outside the server profile's
/// `Devices` (L4, ARCHITECTURE.md "Layers, MoE and tensor placement on the web
/// model profile page" (3), slice 3b: the device bound; DV1: `device` joined,
/// since the render now carries each model's GPU instead of the router's
/// `--device`):
/// the key and the device, compared case-insensitively; `devices` empty (the
/// key unset) is every GPU, `none` is none of them. Not judged against the
/// node's probe: an id the probe does not answer is a value llama.cpp takes
/// ([`device_list`]'s rule), and the key's own value rules run on it there.
/// `section` is one model profile's key lines, in the order the reader sees
/// them: a caller judging llama.cpp's `[*]` cascade puts the global section's
/// lines before the section's own, and the later line of a key is the one the
/// model profile uses.
pub fn devices_outside(section: &str, devices: &str) -> Option<(String, String)> {
    if devices.trim().is_empty() {
        return None;
    }
    let allowed: Vec<String> = devices
        .split(',')
        .map(|entry| entry.trim().to_lowercase())
        .collect();
    for key in &DEVICE_LIST_KEYS[..] {
        for entry in last_value(section, key)
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
        {
            if outside_bound(entry, &allowed) {
                return Some((key.to_string(), entry.to_string()));
            }
        }
    }
    for rule in last_value(section, "override-tensor")
        .unwrap_or_default()
        .split(',')
    {
        // llama.cpp splits the value at `,` and each rule at its first `=`: the
        // device is what follows, and a rule without an `=` names none (it
        // throws while the arguments are parsed).
        let device = rule.split_once('=').map_or("", |(_, d)| d.trim());
        if outside_bound(device, &allowed) {
            return Some(("override-tensor".to_string(), device.to_string()));
        }
    }
    None
}

/// True for a device id the bound `allowed` (the `Devices` entries, lowercased)
/// does not name: `CPU` and `none` name no GPU and llama.cpp refuses an empty
/// entry (`device_list`), so neither is judged; a GPU id is compared
/// case-insensitively, as `ggml_backend_dev_by_name` matches.
fn outside_bound(entry: &str, allowed: &[String]) -> bool {
    !entry.is_empty()
        && !entry.eq_ignore_ascii_case("CPU")
        && !entry.eq_ignore_ascii_case("none")
        && !allowed.contains(&entry.to_lowercase())
}

/// The value of the LAST line of `text` that sets `key`, as the reader sees it
/// ([`cut_comment`]), None when no line does. The last line is the one a reader
/// keeps, so a text carrying a cascaded value before the section's own reads
/// the section's.
fn last_value(text: &str, key: &str) -> Option<String> {
    let mut out = None;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') || t.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            if k.trim() == key {
                out = Some(cut_comment(v.trim()).to_string());
            }
        }
    }
    out
}

/// The `tensor-split` weights as llama.cpp parses them (`--tensor-split` in
/// `common/arg.cpp`): the value it reads (see [`device_list`]) split at every
/// run of `,` and `/` (`split_weights`), at most 15 entries (it throws at
/// `llama_max_devices()`, 16), each read with `std::stof` so a finite number of
/// 0 or more; the number rule here is stricter than `std::stof`, which reads
/// `3x` as 3 (a preference: a negative, `inf`, `nan` or a trailing letter is
/// never a weight the configurator writes). Refused with `tensor-split-format`,
/// naming the value.
pub fn tensor_split(value: &str) -> Result<(), Refusal> {
    if value.is_empty() {
        return Ok(());
    }
    let entries = split_weights(value);
    let taken = entries.len() <= TENSOR_SPLIT_MAX
        && entries
            .iter()
            .all(|e| e.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.0));
    if taken {
        return Ok(());
    }
    Err(Refusal::new("tensor-split-format", &[&value]))
}

/// The pieces of `value` between the runs of `,` and `/`, as the engine's
/// `sregex_token_iterator` with `-1` yields them (the regex `[,/]+` of
/// `--tensor-split`): one run is one separator, a run at the start leaves an
/// empty first piece (`std::stof` throws on it) and a run at the end ends the
/// list, so `3,,1`, `3//1` and `3,1,` are the two weights 3 and 1.
pub(crate) fn split_weights(value: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    let mut start = 0;
    let mut in_run = false;
    for (at, c) in value.char_indices() {
        if c == ',' || c == '/' {
            if !in_run {
                out.push(&value[start..at]);
                in_run = true;
            }
        } else if in_run {
            start = at;
            in_run = false;
        }
    }
    if !in_run {
        out.push(&value[start..]);
    }
    out
}

/// The most entries of `tensor-split`: llama.cpp throws at one more.
pub const TENSOR_SPLIT_MAX: usize = 15;

/// A bind list (`Hostname`, comma-separated) holds `0.0.0.0` alone: it covers
/// every IPv4 address, and llama.cpp's `--host` help calls overlapping
/// addresses undefined behaviour. Empty entries are ignored.
pub fn bind_list(hostname: &str) -> Result<(), Refusal> {
    let entries: Vec<&str> = hostname
        .split(',')
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .collect();
    if entries.len() > 1 && entries.contains(&"0.0.0.0") {
        Err(Refusal::new("bind-all-with-others", &[]))
    } else {
        Ok(())
    }
}

/// The router does not start with more `load-on-startup` model profiles (`count`)
/// than `models_max` (`None` = llama.cpp's default), nor with any at all under
/// `ModelsMax = 0`, which its startup check compares literally instead of
/// reading it as unlimited (`server_models::load_models`).
pub fn startup_count(count: usize, models_max: Option<i32>) -> Result<(), Refusal> {
    let max = models_max.unwrap_or(LLAMA_MODELS_MAX_DEFAULT);
    if count == 0 || (max > 0 && count <= max as usize) {
        Ok(())
    } else if max <= 0 {
        Err(Refusal::new("load-on-startup-unlimited", &[&count]))
    } else {
        Err(Refusal::new("load-on-startup-over-max", &[&count, &max]))
    }
}

/// `text`, the value of `key`, as a finite number: `inf` and `NaN` parse as
/// floats but give a sampler that never works.
pub fn finite_number(key: &str, text: &str) -> Result<(), Refusal> {
    if ini::parse_float(text).is_some_and(f64::is_finite) {
        return Ok(());
    }
    Err(Refusal::new("not-a-number", &[&key, &text.trim()]))
}

/// `text`, the value of `moe-cache-cpu-share`: a finite number from 0 to 1, written with a
/// point, not a comma. llama.cpp reads it with `std::stof`, which stops at a decimal comma, so
/// a comma is not a number for this key (unlike [`ini::parse_float`]).
pub fn cpu_share(text: &str) -> Result<(), Refusal> {
    const KEY: &str = "moe-cache-cpu-share";
    let Some(v) = text.trim().parse::<f64>().ok().filter(|v| v.is_finite()) else {
        return Err(Refusal::new("not-a-number", &[&KEY, &text]));
    };
    if (0.0..=1.0).contains(&v) {
        Ok(())
    } else {
        Err(Refusal::new("share-out-of-range", &[&KEY, &text]))
    }
}

/// `value` of `key` as one of `allowed`, exactly as llama.cpp compares it.
pub fn one_of(key: &str, value: &str, allowed: &[&str]) -> Result<(), Refusal> {
    if allowed.contains(&value) {
        return Ok(());
    }
    Err(Refusal::new(
        "not-one-of",
        &[&key, &value, &allowed.join(", ")],
    ))
}

/// `value` of `key` as a bool the readers accept (`ini::parse_bool`: `true` or
/// `false`, spaces around allowed). The refusal is [`one_of`]'s, naming the key
/// in its first value, which is the control the page marks
/// (`bff::server::field_of`).
pub fn bool_value(key: &str, value: &str) -> Result<(), Refusal> {
    if ini::parse_bool(value).is_some() {
        return Ok(());
    }
    Err(Refusal::new(
        "not-one-of",
        &[&key, &value.trim(), &"true, false"],
    ))
}

/// Every entry of the comma-separated `spec-type` as one of [`SPEC_TYPES`].
pub fn spec_type(value: &str) -> Result<(), Refusal> {
    value
        .split(',')
        .try_for_each(|entry| one_of("spec-type", entry, SPEC_TYPES))
}

/// The most tags one server profile or instance carries.
pub const TAGS_MAX: usize = 8;

/// The least characters of a tag.
pub const TAG_MIN: usize = 1;

/// The most characters of a tag.
pub const TAG_MAX: usize = 32;

/// The `Tags` key as the list every reader reads: split on `,`, each entry
/// trimmed, an empty entry (an empty key, a doubled comma, a trailing one)
/// dropped, so the rule judges the list the file carries.
pub fn tags_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// The tags of a server profile or of an instance, as the `Tags` list is
/// written: `count` entries, each of [`TAG_MIN`] to [`TAG_MAX`] characters of
/// `a-z`, `0-9` and `-`, not the same tag twice. The web UI shows them, and
/// the manager never passes them to llama-server, so the list is checked here
/// and nowhere else. A list of none is what an off switch looks like, and is
/// accepted: it is the empty key, written by a save that cleared them.
pub fn tags_rule(tags: &[String]) -> Result<(), Refusal> {
    let limits = [
        TAGS_MAX.to_string(),
        TAG_MIN.to_string(),
        TAG_MAX.to_string(),
    ];
    let list = tags.join(",");
    let refuse = |reason: &str| {
        Refusal::new(
            "server-bad-tags",
            &[&reason, &list, &limits[0], &limits[1], &limits[2]],
        )
    };
    if tags.len() > TAGS_MAX {
        return Err(refuse("too many tags"));
    }
    let mut seen: Vec<&str> = Vec::with_capacity(tags.len());
    for tag in tags {
        let bad = if tag.is_empty() {
            "empty tag"
        } else if tag.len() > TAG_MAX {
            "too long"
        } else if !tag
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            "bad characters"
        } else if seen.contains(&tag.as_str()) {
            "the same tag twice"
        } else {
            seen.push(tag.as_str());
            ""
        };
        if !bad.is_empty() {
            return Err(refuse(bad));
        }
    }
    Ok(())
}

/// The most characters of one interface name: the kernel's own limit
/// (`IFNAMSIZ` 16 with the NUL, `dev_valid_name` in net/core/dev.c).
pub const IFNAME_MAX: usize = 15;

/// The bootstrap interface (`NcclSocketIfname`, env `NCCL_SOCKET_IFNAME`) as
/// ONE interface name, on the trimmed value: 1 to [`IFNAME_MAX`] characters of
/// `A-Z`, `a-z`, `0-9`, `.`, `_` and `-`, and not `.` or `..`. The character
/// set covers systemd's predictable names and the usual `eth0`, `br-x`, `wg0`,
/// and leaves out the INI comment markers `;` and `#` (a line is cut there),
/// white space and `/` and `:` (the kernel refuses them alike). NCCL's `^`
/// (exclude), `=` (exact) and `,` (list) spellings are refused too: one node
/// needs one interface, and an exclusion list picks by elimination and brings
/// back the boot race the variable fixes. The refusal carries the value as it
/// was set.
pub fn nccl_ifname(value: &str) -> Result<(), Refusal> {
    let name = value.trim();
    let ok = !name.is_empty()
        && name.len() <= IFNAME_MAX
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(Refusal::new("nccl-ifname-bad", &[&value]))
    }
}

/// The check of a bind value (`Bind` of `bff.ini`, `gateway.ini` or an instance
/// record) against the machine's interfaces (BL1): the grammar, a name the
/// machine does not hold (unless `stored` already holds it), a loopback name, and
/// a choice that resolves to no address now. The refusal carries its key.
pub fn bind_value(
    value: &str,
    stored: &str,
    interfaces: &[crate::bind::Interface],
) -> Result<(), Refusal> {
    let bind = crate::bind::parse(value)?;
    if let crate::bind::Bind::Members(members) = &bind {
        // The names the stored value already holds: an unplugged USB NIC must
        // not block a port change, so those names pass without the machine.
        let stored_names: Vec<String> = match crate::bind::parse(stored) {
            Ok(crate::bind::Bind::Members(saved)) => saved
                .iter()
                .filter_map(|m| match m {
                    crate::bind::Member::Interface(name) => Some(name.clone()),
                    crate::bind::Member::Localhost => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        for member in members {
            let crate::bind::Member::Interface(name) = member else {
                continue;
            };
            let on_machine = interfaces.iter().any(|i| &i.name == name);
            if !on_machine && !stored_names.iter().any(|n| n == name) {
                return Err(Refusal {
                    key: "bind-interface-unknown",
                    values: vec![name.clone()],
                });
            }
        }
        // A choice that resolves to no address now listens on nothing and an
        // instance would not start, so it is refused; a name the stored value
        // already holds is exempt (the unplugged-NIC case), so a choice made
        // only of those passes without the machine.
        let resolvable = members.iter().any(|m| match m {
            crate::bind::Member::Localhost => true,
            crate::bind::Member::Interface(name) => {
                !stored_names.iter().any(|n| n == name)
                    && interfaces.iter().any(|i| &i.name == name)
            }
        });
        if resolvable && crate::bind::resolve(&bind, interfaces).is_empty() {
            return Err(Refusal {
                key: "bind-no-address",
                values: Vec::new(),
            });
        }
    }
    Ok(())
}

/// The most characters of one instance's label (the `Label` key of its
/// `instances.ini` section).
pub const LABEL_MAX: usize = 64;

/// One instance's label: spaces and tabs trimmed at both ends, then empty
/// (the caller removes the key) or 1 to [`LABEL_MAX`] characters with no
/// control character and no `;` or `#` ([`comment_markers`]: the INI reader
/// cuts a value at one of those). The key lives on one line of
/// `instances.ini`, so a control character is a second line. The trimmed
/// text must also not have the display fallback form `<engine> :<digits>`,
/// so a label never reads as another instance's `llama.cpp :23620` display
/// (ARCHITECTURE.md, "Amendment: generated ids, instances named by label or
/// engine:port", the uniqueness of the fallback name). Each refusal carries
/// the trimmed text, the one the file would have held.
pub fn instance_label(text: &str) -> Result<(), Refusal> {
    let label = text.trim_matches([' ', '\t']);
    if label.is_empty() {
        return Ok(());
    }
    if label.contains([';', '#']) {
        return Err(Refusal::new("comment-markers", &[&label]));
    }
    if label.chars().count() > LABEL_MAX || label.chars().any(char::is_control) {
        return Err(Refusal::new("instance-bad-label", &[&label]));
    }
    let fallback_form = |label: &str| {
        label.rsplit_once(" :").is_some_and(|(engine, port)| {
            !engine.is_empty() && !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())
        })
    };
    if fallback_form(label) {
        return Err(Refusal::new("instance-bad-label", &[&label]));
    }
    Ok(())
}

/// An instance's exclusive group (`ExclusiveGroup` of its `instances.ini` section): one
/// word under the tag rule, or blank.
pub fn exclusive_group(text: &str) -> Result<(), Refusal> {
    let word = text.trim_matches([' ', '\t']);
    if !word.is_empty() && tags_rule(&[word.to_string()]).is_err() {
        return Err(Refusal::new("instance-bad-group", &[&word]));
    }
    Ok(())
}

/// `value` of `key` as one JSON object, which llama.cpp merges key by key.
pub fn json_object(key: &str, value: &str) -> Result<(), Refusal> {
    match serde_json::from_str::<serde_json::Value>(value) {
        Ok(v) if v.is_object() => Ok(()),
        _ => Err(Refusal::new("not-json-object", &[&key])),
    }
}

/// The value rules of one model profile with no GUI field of their own: rule 6
/// first (no download key, [`download_key`]), then the float, enum and JSON
/// keys and the min <= max pairs. `get` is the section's value of a key; an
/// empty enum or JSON value is the omitted key.
pub fn model_profile_values(get: impl Fn(&str) -> Option<String>) -> Result<(), Refusal> {
    download_key(&get)?;
    let set = |key: &str| get(key).filter(|v| !v.is_empty());
    for key in MODEL_PROFILE_FLOAT_KEYS {
        if let Some(v) = get(key) {
            finite_number(key, &v)?;
        }
    }
    if let Some(v) = get("moe-cache-cpu-share") {
        cpu_share(&v)?;
    }
    for (key, allowed) in &MODEL_PROFILE_ENUM_KEYS {
        if let Some(v) = set(key) {
            one_of(key, &v, allowed)?;
        }
    }
    if let Some(v) = set("spec-type") {
        spec_type(&v)?;
    }
    if let Some(v) = set("chat-template-kwargs") {
        json_object("chat-template-kwargs", &v)?;
    }
    for (min_key, max_key) in MODEL_PROFILE_MIN_MAX_KEYS {
        let (Some(min), Some(max)) = (get(min_key), get(max_key)) else {
            continue;
        };
        if let (Some(lo), Some(hi)) = (ini::parse_int(&min), ini::parse_int(&max)) {
            if lo > hi {
                return Err(Refusal::new(
                    "min-above-max",
                    &[&min_key, &min.trim(), &max_key, &max.trim()],
                ));
            }
        }
    }
    Ok(())
}

/// The value rules of a model profile on one key alone, `key` in llama.cpp's spelling.
pub fn model_key_value(key: &str, value: &str) -> Result<(), Refusal> {
    if let Some((_, range)) = MODEL_PROFILE_INT_KEYS.iter().find(|(k, _)| *k == key) {
        whole_number(key, value, range)?;
    }
    model_profile_values(|asked| (asked == key).then(|| value.to_string()))
}

/// A whole-file text holds no line that starts with `[` and is no section header.
pub fn section_headers(text: &str) -> Result<(), Refusal> {
    match ini::unread_bracket_line(text) {
        Some(section) => Err(Refusal::new("ini-line-not-read", &[&section])),
        None => Ok(()),
    }
}

// ── Sections read raw ───────────────────────────────────────────────────

/// One section of an INI text: its id, its key lines (key, raw value: the
/// text after the first `=`, trimmed, comment markers included) and its
/// non-blank lines trimmed, which say whether it changed.
#[derive(Clone)]
struct RawSection {
    id: String,
    keys: Vec<(String, String)>,
    lines: Vec<String>,
}

impl RawSection {
    /// The value of `key` as the readers see it: the last one, its inline
    /// comment cut (`ini::parse_sections`). The value a rule that refuses what
    /// llama.cpp reads judges (`device`, `tensor-split`): the preset reader
    /// (`common/preset.cpp`) drops the spaces after `=`, ends the value at the
    /// spaces before a `;`/`#`/newline and cuts it at the first `;` or `#`.
    fn get(&self, key: &str) -> Option<String> {
        self.keys
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| cut_comment(v).to_string())
    }

    fn loads_on_startup(&self) -> bool {
        self.get("load-on-startup")
            .is_some_and(|v| flags::load_on_startup_on(&v))
    }
}

/// Everything from the first `;` or `#` is comment (`ini::parse_sections`).
fn cut_comment(v: &str) -> &str {
    v[..v.find([';', '#']).unwrap_or(v.len())].trim_end()
}

/// The sections of `text`, by the rules of `ini::parse_sections`; what comes
/// before the first section is no section.
fn raw_sections(text: &str) -> Vec<RawSection> {
    let mut out: Vec<RawSection> = Vec::new();
    for line in crate::ini::split_bom(text).1.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(name) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            out.push(RawSection {
                id: name.trim().to_string(),
                keys: Vec::new(),
                lines: vec![t.to_string()],
            });
            continue;
        }
        let Some(s) = out.last_mut() else { continue };
        s.lines.push(t.to_string());
        if t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = t.split_once('=') {
            s.keys
                .push((key.trim().to_string(), value.trim().to_string()));
        }
    }
    out
}

/// True when `sections` holds `s` unchanged: same id, same lines.
fn unchanged_in(s: &RawSection, sections: &[RawSection]) -> bool {
    sections.iter().any(|o| o.id == s.id && o.lines == s.lines)
}

/// `a` and `b` end to end: the sections of the two model profile files as they are
/// now, the text a key line can already be known from.
fn known_sections<'a>(a: &'a [RawSection], b: &'a [RawSection]) -> Vec<&'a RawSection> {
    a.iter().chain(b).collect()
}

/// True when a section of `sections` with the id `id` holds the key line `key`
/// with the raw value `raw` exactly (id, key and value byte for byte, as
/// `raw_sections` stores them): a line no write of this text introduced, the
/// inline comment a byte-for-byte save moves whole ("Saving a model profile from the
/// web", decision c1).
fn known_key_line(sections: &[&RawSection], id: &str, key: &str, raw: &str) -> bool {
    sections
        .iter()
        .any(|o| o.id == id && o.keys.iter().any(|(k, v)| k == key && v == raw))
}

/// The rules of one model profile section. `known` are the sections of the model profile
/// files as they are now: a key line one of them holds identically in the
/// section of the same id takes no `comment_markers`, and the same exemption
/// keeps `override_tensor`'s two web rules off a rule line the write did not
/// touch; every other rule runs on the whole section.
fn model_profile_section(s: &RawSection, known: &[&RawSection]) -> Result<(), Refusal> {
    model_profile_id(&s.id)?;
    if !model_profile_has_model(s) {
        return Err(Refusal::new("model-profile-no-model", &[&s.id]));
    }
    download_key(|key| s.get(key))?;
    for (key, raw) in &s.keys {
        if MODEL_PROFILE_TEXT_KEYS.contains(&key.as_str())
            && !known_key_line(known, &s.id, key, raw)
        {
            comment_markers(key, raw)?;
        }
    }
    fit_target(&s.get("fit-target").unwrap_or_default())?;
    let override_rules = s.get("override-tensor").unwrap_or_default();
    override_tensor(
        &override_rules,
        !known_key_line(known, &s.id, "override-tensor", &override_rules),
    )?;
    for key in DEVICE_LIST_KEYS {
        if let Some(v) = s.get(key) {
            device_list(key, &v)?;
        }
    }
    if let Some(v) = s.get("tensor-split") {
        tensor_split(&v)?;
    }
    for (key, range) in &MODEL_PROFILE_INT_KEYS {
        if let Some(v) = s.get(key) {
            whole_number(key, &v, range)?;
        }
    }
    model_profile_values(|key| s.get(key))?;
    let moe = s.get("moe-cache-mib").and_then(|v| ini::parse_int(&v));
    moe_cache_split(moe, &s.get("split-mode").unwrap_or_default())
}

/// The projector keys llama.cpp's preset reader takes: each arg without its dashes,
/// and its env name (`common/preset.cpp` 251-261). Spelled once, here.
const PROJECTOR_KEYS: [&str; 3] = ["mmproj", "mm", "LLAMA_ARG_MMPROJ"];
const PROJECTOR_URL_KEYS: [&str; 3] = ["mmproj-url", "mmu", "LLAMA_ARG_MMPROJ_URL"];
/// The automatic projector's switches, each read as a bool (`common/arg.cpp` 2580-2586).
const PROJECTOR_OFF_KEYS: [&str; 4] = [
    "no-mmproj",
    "mmproj-auto",
    "no-mmproj-auto",
    "LLAMA_ARG_MMPROJ_AUTO",
];

/// The non-empty values of `keys` in `s` (the reader keeps the last of each key;
/// every one is judged here).
fn values_of(s: &RawSection, keys: &[&str]) -> Vec<String> {
    keys.iter()
        .filter_map(|k| s.get(k))
        .filter(|v| !v.is_empty())
        .collect()
}

/// Whether `s` switches llama.cpp's automatic projector off: `no-mmproj = true`,
/// `mmproj-auto = false` and its spellings (`arg.cpp` 2580-2586). The env name of
/// the negated flag is taken as off whatever its value (the reader does not invert it).
fn projector_off(s: &RawSection) -> bool {
    s.get("no-mmproj").as_deref() == Some("true")
        || s.get("mmproj-auto").as_deref() == Some("false")
        || s.get("no-mmproj-auto").as_deref() == Some("true")
        || s.get("LLAMA_ARG_MMPROJ_AUTO").as_deref() == Some("false")
        || s.get("LLAMA_ARG_NO_MMPROJ_AUTO").is_some()
}

/// One section's projector rule (ARCHITECTURE.md "(11)", (b)): `no-mmproj` is a
/// bool, no projector comes with the off switch, and each projector URL comes
/// with exactly the `mmproj` the node derives for it (`projector_dest` under
/// `models_dir`).
fn projector_section(s: &RawSection, models_dir: &std::path::Path) -> Result<(), Refusal> {
    for key in PROJECTOR_OFF_KEYS {
        if let Some(v) = s.get(key) {
            bool_value(key, &v)?;
        }
    }
    let projectors = values_of(s, &PROJECTOR_KEYS);
    let urls = values_of(s, &PROJECTOR_URL_KEYS);
    if projector_off(s) {
        if let Some(v) = projectors.first().or(urls.first()) {
            return Err(Refusal::new("model-profile-projector-off", &[v]));
        }
    }
    for url in &urls {
        let derived = crate::hf::parse_resolve_url(url)
            .ok()
            .and_then(|(repo, file)| crate::hf::projector_dest(models_dir, &repo, &file).ok());
        let bound = derived.is_some_and(|d| {
            !projectors.is_empty()
                && projectors
                    .iter()
                    .all(|p| std::path::Path::new(p) == d.as_path())
        });
        if !bound {
            return Err(Refusal::new("model-profile-bad-projector-url", &[url]));
        }
    }
    Ok(())
}

/// The projector rule on the sections of `new` that `old` (the pool on disk) does
/// not hold unchanged: a stale pair left by an earlier save blocks no other section.
pub fn projector_binding_changes(
    new: &str,
    old: &str,
    models_dir: &std::path::Path,
) -> Result<(), Refusal> {
    let old = raw_sections(old);
    raw_sections(new)
        .iter()
        .filter(|s| !unchanged_in(s, &old))
        .try_for_each(|s| projector_section(s, models_dir))
}

/// The model profile rules on the sections of `new` that `changed` picks, the id
/// taken once in any letter case included, `known` the sections the key lines
/// can be known from. Returns whether a changed section loads on startup.
fn model_profile_sections(
    new: &[RawSection],
    known: &[&RawSection],
    changed: impl Fn(&RawSection) -> bool,
) -> Result<bool, Refusal> {
    let mut flagged = false;
    for (j, s) in new.iter().enumerate() {
        let mine = changed(s);
        if mine {
            model_profile_section(s, known)?;
            flagged |= s.loads_on_startup();
        }
        let earlier = new[..j].iter().find(|o| o.id.eq_ignore_ascii_case(&s.id));
        if earlier.is_some_and(|o| mine || changed(o)) {
            return Err(Refusal::new("model-profile-name-taken", &[&s.id]));
        }
    }
    Ok(flagged)
}

fn startup_flagged(sections: &[RawSection]) -> usize {
    sections.iter().filter(|s| s.loads_on_startup()).count()
}

/// How many sections of `text` ask `load-on-startup`, counted as
/// `startup_count` judges them. `text` is one instance's
/// `models@<id>.ini`: `ModelsMax` belongs to the instance, so the count is
/// read here and the caller compares it with that instance's own.
pub fn startup_loads(text: &str) -> usize {
    startup_flagged(&raw_sections(text))
}

/// Check the text of a `server@<id>.ini`. `model_profiles` is `models.ini` as it
/// is now (empty when there is none): its `load-on-startup` model profiles must fit
/// the new `ModelsMax`.
pub fn server_file(text: &str, model_profiles: &str) -> Result<(), Refusal> {
    let sections = raw_sections(text);
    let Some(s) = sections
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case("Server"))
    else {
        return startup_count(startup_flagged(&raw_sections(model_profiles)), None);
    };
    for (key, range) in &SERVER_INT_KEYS {
        if let Some(v) = s.get(key) {
            whole_number(key, &v, range)?;
        }
    }
    for (key, raw) in &s.keys {
        if SERVER_TEXT_KEYS.contains(&key.as_str()) {
            comment_markers(key, raw)?;
        }
    }
    // The server profile's GPUs, by the list rule's shape only (never against
    // the probe: a card can vanish for a while and must not block a save).
    if let Some(v) = s.get("Devices") {
        device_list("Devices", &v)?;
    }
    // The GTT switch is a bool in the file, and the launch reads it for every
    // instance: a word the reader drops silently leaves a file that says one
    // thing and a launch that does another (the runtime's own defaults return),
    // so refuse it here, where every surface that writes the file is checked.
    if let Some(v) = s.get("RocmHostMemoryGtt") {
        bool_value("RocmHostMemoryGtt", &v)?;
    }
    // The MoE switch is a bool too: `launch::env_vars` reads it, and a word the
    // reader drops would silently export nothing (llama.cpp decides instead).
    if let Some(v) = s.get("MoeCacheDirectIo") {
        bool_value("MoeCacheDirectIo", &v)?;
    }
    // The bootstrap interface: one interface name on the trimmed value; a
    // blank reads as unset (the reader drops it) and passes.
    if let Some(v) = s.get("NcclSocketIfname") {
        if !v.trim().is_empty() {
            nccl_ifname(&v)?;
        }
    }
    bind_list(&s.get("Hostname").unwrap_or_default())?;
    tags_rule(&tags_list(s.get("Tags").as_deref().unwrap_or_default()))?;
    let models_max = s.get("ModelsMax").and_then(|v| ini::parse_int(&v));
    startup_count(startup_flagged(&raw_sections(model_profiles)), models_max)
}

/// Check the new text of `models.ini` against `old`, the file as it is now
/// (empty when there is none): the model profile rules on every section that is not
/// in `old` unchanged, and the `load-on-startup` count against `models_max`
/// (an instance's `ModelsMax`, None = llama.cpp's default). `other` is
/// `models.ini.disabled` as it is now: a key line that a section of the same
/// id (header exact) holds identically in `old` or in `other` is exempt from
/// `comment_markers`, the inline comment a byte-for-byte save moves whole
/// ("Saving a model profile from the web", decision c1).
pub fn models_file(
    new: &str,
    old: &str,
    other: &str,
    models_max: Option<i32>,
) -> Result<(), Refusal> {
    let new = raw_sections(new);
    let old = raw_sections(old);
    let other = raw_sections(other);
    let known = known_sections(&old, &other);
    if model_profile_sections(&new, &known, |s| !unchanged_in(s, &old))? {
        startup_count(startup_flagged(&new), models_max)?;
    }
    Ok(())
}

/// Check the new text of `models.ini.disabled`: the model profile rules on every
/// section found unchanged neither in `old` (this file now) nor in `enabled`
/// (`models.ini` now), so switching off a model profile is never refused; no
/// `load-on-startup` count, llama-server never reads this file. A key line a
/// section of the same id (header exact) holds identically in `old` or in
/// `enabled` is exempt from `comment_markers`, as in [`models_file`].
pub fn models_disabled_file(new: &str, old: &str, enabled: &str) -> Result<(), Refusal> {
    let new = raw_sections(new);
    let old = raw_sections(old);
    let enabled = raw_sections(enabled);
    let known = known_sections(&old, &enabled);
    model_profile_sections(&new, &known, |s| {
        !unchanged_in(s, &old) && !unchanged_in(s, &enabled)
    })
    .map(|_| ())
}

/// Check the new text of one model profile file (`new`, the file now `old`) against
/// `other`, the other model profile file now: a section whose id `old` does not
/// hold (in any letter case) takes no id `other` holds, unless `other` holds
/// that very section unchanged (a switch writes the destination first).
/// Ids stay unique across `models.ini` and `models.ini.disabled`.
pub fn model_profile_ids_free(new: &str, old: &str, other: &str) -> Result<(), Refusal> {
    let old = raw_sections(old);
    let other = raw_sections(other);
    for s in raw_sections(new) {
        let id_in =
            |sections: &[RawSection]| sections.iter().any(|o| o.id.eq_ignore_ascii_case(&s.id));
        if !id_in(&old) && id_in(&other) && !unchanged_in(&s, &other) {
            return Err(Refusal::new("model-profile-name-taken", &[&s.id]));
        }
    }
    Ok(())
}

/// Check the text of a model profile file (`models.ini`) for a placement or
/// memory key of [`PLACEMENT_KEYS`] left in a model profile section: after the
/// migration those keys live in the instance profile's entry `[<p>/<m>]`, so a
/// model profile carrying one is two sources of truth for where the weights go.
/// The refusal names the key (`model-profile-placement-key`).
pub fn model_profile_placement(text: &str) -> Result<(), Refusal> {
    for section in ini::parse_sections(text) {
        if section.id == "*" {
            continue;
        }
        if let Some((key, _)) = section.keys.iter().find(|(k, _)| placement_key(k)) {
            return Err(Refusal::new("model-profile-placement-key", &[key]));
        }
    }
    Ok(())
}

/// True when `key` decides where a model's memory sits, so that it belongs to
/// an instance profile's entry and not to the model profile.
pub fn placement_key(key: &str) -> bool {
    PLACEMENT_KEYS.contains(&key)
}

/// What a component's address may not collide with (NS1): the engines' port
/// range, the other component's port and the instances' ports, each with the
/// name a refusal shows.
pub struct ListenTaken<'a> {
    pub engine_ports: RangeInclusive<u16>,
    pub other: (&'a str, u16),
    pub instances: &'a [(&'a str, u16)],
}

/// Why a component's address is not taken: a keyed refusal, or the name of
/// the holder of its port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenError {
    Refused(Refusal),
    InUse(String),
}

/// A component's `ip:port` (an address, never a host name, a port from 1024),
/// checked against `taken`: the syntax, then the engines' range, then the other
/// component, then the instances.
pub fn component_listen(
    value: &str,
    taken: &ListenTaken,
) -> Result<std::net::SocketAddr, ListenError> {
    let invalid = || {
        ListenError::Refused(Refusal {
            key: "node-listen-invalid",
            values: vec![value.to_string()],
        })
    };
    let addr: std::net::SocketAddr = value.parse().map_err(|_| invalid())?;
    let port = addr.port();
    if port < 1024 {
        return Err(invalid());
    }
    if taken.engine_ports.contains(&port) {
        return Err(ListenError::Refused(Refusal {
            key: "node-port-in-engine-range",
            values: vec![
                port.to_string(),
                format!(
                    "{}-{}",
                    taken.engine_ports.start(),
                    taken.engine_ports.end()
                ),
            ],
        }));
    }
    if taken.other.1 == port {
        return Err(ListenError::InUse(taken.other.0.to_string()));
    }
    match taken.instances.iter().find(|(_, p)| *p == port) {
        Some((name, _)) => Err(ListenError::InUse((*name).to_string())),
        None => Ok(addr),
    }
}

/// The engines' range checked against the components' ports: refused, naming
/// the range, the service and the port, when it holds one of them.
pub fn engine_ports_hold_component(
    range: &RangeInclusive<u16>,
    components: &[(&str, u16)],
) -> Result<(), Refusal> {
    match components.iter().find(|(_, port)| range.contains(port)) {
        Some((name, port)) => Err(Refusal {
            key: "engine-ports-hold-component",
            values: vec![
                format!("{}-{}", range.start(), range.end()),
                (*name).to_string(),
                port.to_string(),
            ],
        }),
        None => Ok(()),
    }
}

/// The node's models folder: an absolute path that is an existing folder.
/// Nothing is created. A value with surrounding space, empty, holding `;`, `#`
/// or a control character, or relative, is `node-models-dir-refused`; a value
/// that is no existing folder is `node-models-dir-missing`.
pub fn node_models_dir(value: &str) -> Result<std::path::PathBuf, Refusal> {
    let refusal = |key| Refusal {
        key,
        values: vec![value.to_string()],
    };
    let path = std::path::PathBuf::from(value);
    if value.trim() != value
        || value.is_empty()
        || value.contains([';', '#'])
        || value.chars().any(char::is_control)
        || !path.is_absolute()
    {
        return Err(refusal("node-models-dir-refused"));
    }
    if !path.is_dir() {
        return Err(refusal("node-models-dir-missing"));
    }
    Ok(path)
}

/// A Windows folder as a command quotes it: a trailing backslash would escape
/// the closing quote, so those go, and a drive root is written `D:\.`.
fn quoted_folder(folder: &str) -> String {
    let trimmed = folder.trim_end_matches(['\\', '/']);
    if trimmed.ends_with(':') {
        format!("{trimmed}\\.")
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;

/// The reason a `strata-scan-failed` names. Its first value is a `strata-scan-why-*` key; the exit
/// code's key takes the code as its second value. The text is rendered here, never carried.
fn scan_reason(values: &[String]) -> String {
    let code = values.get(1).map_or("", String::as_str);
    match values.first().map_or("", String::as_str) {
        "strata-scan-why-exit" => strings::fill("strata-scan-why-exit", &[&code]),
        "strata-scan-why-cap" => strings::t("strata-scan-why-cap"),
        "strata-scan-why-bound" => strings::t("strata-scan-why-bound"),
        "strata-scan-why-rollback" => strings::t("strata-scan-why-rollback"),
        "strata-scan-why-signal" => strings::t("strata-scan-why-signal"),
        "strata-scan-why-start" => strings::t("strata-scan-why-start"),
        "strata-scan-why-unsafe" => strings::t("strata-scan-why-unsafe"),
        _ => strings::t("strata-scan-why-answer"),
    }
}
