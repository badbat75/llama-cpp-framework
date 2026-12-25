//! pai-core: the modules the command line (`pai`), its web service (`pai-bff`)
//! and the service manager (`pai-manager`) share: the paths, the INI files and
//! the server config, the llama-server launch, the strings.

// The gateway's API keys: shape, hash, constant-time compare, gateway-keys.ini record
// (ARCHITECTURE.md, "The gateway (R11", GW1).
pub mod api_keys;
// The bind choice of a listening service: all, localhost or interface names, resolved
// to IP literals and opened as sockets (ARCHITECTURE.md, "Bind addresses as a choice", BL1).
pub mod bind;
// The gateway's gateway.ini: its [Gateway] section, Listen and Source (GW1).
pub mod gateway_cfg;
// One instance's model profiles file, rendered from the pool and its assignment.
pub mod assign;
pub mod bff_cfg;
pub mod checks;
pub mod client;
// A compute device as `llama-server --list-devices` reports it, and its parser.
pub mod devices;
// How a model profile's flag reads, as llama-server reads it (slice 11d).
pub mod engine;
pub mod flags;
// The GGUF header reader, a model's shape and the KV formula (the estimate's inputs).
pub mod gguf_shape;
// The Hugging Face repository spec, listing and curl transport (the bff lists
// through the same code).
pub mod hf;
// The web service's Hugging Face account: its record, the device flow's answers
// and their rules (ARCHITECTURE.md, "(9) M5").
pub mod hf_account;
// The download a model profile's files come from: the child, staging, the move (CM2).
pub mod hf_download;
// The node's own host: its total RAM and the CPUs the manager may use.
pub mod host;
pub mod http;
// Generated ids (8 lowercase hex digits, drawn against the ids of the kind)
// and the display name of an instance (ARCHITECTURE.md, "Amendment: generated
// ids", UL1a / UR1).
pub mod ids;
// The log file of a Windows service, rotated at a cap, and the clock's text.
pub mod file_log;
// The instance profiles: `instance-profiles.ini`, its `[<p>]` sections and its
// `[<p>/<m>]` entries (ARCHITECTURE.md, "Instance profiles").
pub mod ini;
pub mod instance_profiles;
// The isolated data-root test helper, for a test that needs the process-wide
// redirect to itself (ARCHITECTURE.md, "Isolated data-root tests").
#[cfg(any(test, feature = "test-support"))]
pub mod isolated;
pub mod launch;
// The model files a model profile links and their delete rules (CM2).
pub mod linked_files;
pub mod migrate;
// The model data model's migration: today's pool, assignment and record texts
// in, the new ones out (pure, IP1).
pub mod migrate_model;
// The model profiles' tags record: `model-tags.ini`, one section per profile id
// (pure, MT1; ARCHITECTURE.md "Tags on model profiles").
pub mod model_pool;
pub mod model_tags;
// The `--moe-cache-mib` floors of a model, shared by `pai` and the manager's save.
pub mod moe_cache;
pub mod net_ifaces;
pub mod neutral;
pub mod node_sample;
pub mod node_sensors;
pub mod node_windows;
// The node's models folder: `manager.ini`'s `[Node]` setting, its per-OS
// default and the fill UL0's migration writes (ARCHITECTURE.md, amendment (6)).
pub mod node_config;
pub mod node_settings;
pub mod paths;
pub mod proc;
// The profile name keys and rules per kind, the render's name-key strip, and
// the apply of the rekey map (ARCHITECTURE.md, "Amendment: generated ids for
// every profile", UR1).
pub mod profile_ids;
pub mod secrets;
pub mod server_cfg;
#[cfg(windows)]
pub mod service_log;
// The save leg of the slot snapshots, over the router's HTTP endpoints.
pub mod slot_save;
// The restore at the instance's start (ARCHITECTURE.md, "The restore at the instance's start").
pub mod slot_restore;
// The fake llama-server the snapshot tests share (test builds only).
#[cfg(test)]
pub(crate) mod slot_fake;
pub mod slot_state;
// The speeds' history: its steps and the spread of one answer over the time it took (SH3).
pub mod speeds;
pub mod strata_cfg;
// The import of a `strata.conf` and its `PROFILE` run config into a Strata server profile, model
// profile and Shadow (ARCHITECTURE.md, "Import of a `strata.conf`", (9), S8b).
pub mod strata_import;
pub mod strata_prepare;
pub mod strings;
// One file per installed package, holding its version, read for the web UI.
pub mod versions;
// The Vulkan driver of each GPU, as the manager's child prints it, and its join.
pub mod vulkan;
// The reason of a failed instance run: the first error line of its journal, or the
// keyed result of the unit (ARCHITECTURE.md, "BLs: a start that fails at once", BLs3).
pub mod unit_failure;
// The lines of a log as the log screen shows them: debug lines dropped, cleaned, masked, cut
// (ARCHITECTURE.md, "LV: the log screen", LV1).
pub mod log_view;
// The end-to-end test that runs every phase redirecting the data root
// (src/tests/mod.rs); per-module unit tests stay inline in their own files.
#[cfg(test)]
mod tests;
