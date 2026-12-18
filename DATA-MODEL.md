# Data model

The data the framework keeps today: the entities and their ids, every file and database, the
migrations that change them, and the rules that must always hold. Kept by the `architect` agent
(`.opencode/agents/architect.md`, user 2026-12-16), the single statement of the data model:
[ARCHITECTURE.md](ARCHITECTURE.md) links here rather than repeating it, and holds the components,
interfaces, trust boundaries and the decisions behind this shape. It describes the code at commit
3454f411 (2026-12-16), reviewed against it by the architect the same day. Every fact names its source,
a path in this repo read in the code; plans are not described here (ARCHITECTURE.md, PLAN.md).

Path notation: `paths::` is `crates/core/src/paths.rs`, `service.rs` is
`crates/manager/src/manager/service.rs`. Linux paths come first, then Windows. macOS keeps every file
per user (`paths::config_dir`, `paths::data_root`); it has no manager and no machine-wide instance files.

## 1. Entities

| Entity | What it is | Where it is held | Id | Source |
| --- | --- | --- | --- | --- |
| Node | The machine and its one manager. Its settings: the models folder and the engine port range | `manager.ini` `[Node]` (`ModelsDir`, `EnginePorts`) | none | `node_config.rs`, `node_settings.rs` |
| Engine | llama.cpp, and on Linux Strata; an engine is its config directory, so a profile of another engine is never found there. The second engine, Strata, is built on Linux (S4 to S9, 2026-12-16 and 17; Windows S10 not built): its folder `/etc/strata/` (the same four files, no render in it), its render `run@<id>.json` written by `run-instance` at each start in `/run/strata-<id>/` (0600 `private-ai`, removed at stop; S6 decision 2), its engine log `state/<id>/strata.log` with `strata.previous.log` (the folder removed with the instance, below), and the rules that become node-wide (ids, ports) are in ARCHITECTURE.md "Strata as the second engine", and are still to move here (built, not yet folded in). Built (S7m1 to S7m6, section (8) there): Strata's folder also holds its own `model-tags.ini`; the model profile, instance profile, Shadow and server profile draws skip both engines' files, so every profile id is node-wide and a verb finds an object's engine from the folder holding its id (llama.cpp's winning a hand-made clash); clients name Strata's files `strata/models.ini`, `strata/server@<id>.ini`, `strata/instances.ini`, `strata/model-tags.ini`; profile names stay unique per kind per engine | the engine's install; `ENGINE = "llama.cpp"` | none | `service.rs` (`ENGINE`) |
| Server profile | How llama-server runs: the `[Server]` keys (`Name`, `Port`, `Hostname`, `Devices`, `ModelsMax`, `StateDir`, `SaveStateOnShutdown`, `Tags`...) | `server@<id>.ini` | see "Ids and names" | `server_cfg.rs`, `profile_ids.rs` |
| Instance profile | The server profile an instance runs, and the model profiles it serves (its entries) | `instance-profiles.ini` `[<p>]` (`ServerProfile`, `Name`) | see "Ids and names" | `instance_profiles.rs` |
| Model profile | One model's section: the file, sampling and behaviour keys, `display-name`. A template: no instance serves it directly | `models.ini` `[<id>]` | see "Ids and names" | `checks.rs` (`MODEL_PROFILE_STAY_KEYS`) |
| Shadow (entry) | Membership of a model profile in an instance profile: `same-as = <model profile id>`, its served name `display-name`, `enabled = false` when switched off (absent: on; built 2026-12-16, 2794c33e, c88f5d3f), and the placement and memory keys. Several Shadows of one model may sit in one instance profile | `instance-profiles.ini` `[<p>/<s>]` | 8 hex, drawn by the manager | `instance_profiles.rs` (`SAME_AS`), `service.rs` |
| Instance | One llama-server: a systemd unit `llama.cpp@<id>` (Linux) or an SCM service `llama.cpp_<id>` (Windows), with its record | `instances.ini` `[<id>]` (`InstanceProfile`, `Hostname`, `Port`, `DynamicPort`, `Bind`, `Label`, `Tags`, `Engine`) | see "Ids and names" | `paths.rs`, `ids.rs` |
| Model profile tags | The tags of a model profile, for labels and routing by tag | `model-tags.ini` `[<id>]` (`Tags`) | the model profile id | `model_tags.rs` |
| Rendered pair | `models@<id>.ini`: the Shadows an instance serves, read by llama-server as `--models-preset`. `launch@<id>.ini`: the server config the instance launches with | the engine config folder | the instance id | `assign.rs`, `launch.rs` (`LAUNCH_PREFIX`) |
| Model file | A GGUF file, or a Hugging Face download, in the models folder | `ModelsDir` (subfolders) | file name | `paths::default_models_dir`, `hf_download.rs` |

How they relate (the arrows read "names"):

```text
node (manager.ini [Node])
 └─ instance <i>                       instances.ini [<i>]
      InstanceProfile ──► instance profile <p>   instance-profiles.ini [<p>]
                              ServerProfile ──► server profile <s>   server@<s>.ini [Server]
                              Shadows [<p>/<x>]  same-as = <m>, display-name, [enabled = false], placement keys

model profile <m>                      models.ini [<m>]
    tags ──► model-tags.ini [<m>]
    Shadows of <m>: entries with same-as = <m>, in any instance profile

render of instance <i>: models@<i>.ini = [*] + for each Shadow of <p> not switched off: <m>'s section under the
                                         Shadow's display-name, with the Shadow's placement keys
                        launch@<i>.ini  = server@<s>.ini + the record's address and bind choice
```

A model profile says what a model is (file, sampling, behaviour). A Shadow says where it runs and with
what memory (`PLACEMENT_KEYS`, `checks.rs`), and under which name clients select it. An entry with no
`same-as` is the shape before step 31: the start migrates it (section 4), and the render serves
nothing for it.

### Ids and names

Where each id and name lives (`profile_ids.rs`, `instance_profiles.rs`):

| Kind | Id | Name | References to it |
| --- | --- | --- | --- |
| Server profile | the file name, `server@<id>.ini` | `Name` in `[Server]` | `ServerProfile = <id>` in `instance-profiles.ini` |
| Model profile | the section header in `models.ini`, `[<id>]` | `display-name` in that section (the template's label) | `same-as` of the Shadows; the sections of `model-tags.ini` |
| Instance profile | the section header `[<id>]` in `instance-profiles.ini`, and the prefix of its entries `[<id>/<s>]` | `Name` in `[<id>]` | `InstanceProfile = <id>` in `instances.ini` |
| Shadow | the second half of its entry header, `[<p>/<s>]` | `display-name` in the entry: the name served and selected, set at creation, renamed through the entry save (user, 2026-12-16; locked until then); its `same-as` never changes. A Strata prepare's Shadow is named by the job's `name` (the new model profile's), else the first free `<name>_cpNN`, else its id (SD107, ARCHITECTURE.md "Strata as the second engine" section (7) decision 7); the job's row reports that name as `shadow_name` (in memory only, not re-read after a rename) | an argument of the entry verbs and routes |
| Instance | the section header in `instances.ini` | `Label` | none |

- **The id rule.** A generated id is 8 lowercase hex digits drawn from 4 random bytes
  (`ids::generate_id`, `ids::is_generated_id`); the manager draws every new profile, Shadow and
  instance id this way, under its `writing` lock, and draws again on a clash (at most `ID_DRAW_MAX`
  draws, then `no-id-space`). An instance, server profile or instance profile id is
  `paths::valid_instance_id` (1 to 32 of lowercase letters, digits and `-`, the first a letter or a
  digit), so it builds a safe file and unit name; a model profile id is `checks::valid_model_profile_id`
  (ASCII letters, digits, `.`, `-`, `_`; not empty). A profile or instance whose id is not a generated
  one is re-keyed at the manager's start (section 4); a model profile id that clashes with another
  ignoring case stays unmapped and is logged.
- **The name rule.** A user sees the name, else the id (`profile_ids::display_name`); an instance its
  `Label`, else `<engine> :<port>`, else its id (`ids::instance_display`). A server or instance profile
  name follows the label text rule (1 to 64 characters, no control character, no `;` or `#`); a model
  profile or Shadow name follows the model profile id rule, since it is the model name clients send
  (`profile_ids::check_name`). Names are unique ignoring case: per kind on the node for server, instance
  and model profiles (`check_names_unique`), on the node for instance labels (`instance-label-taken`),
  and per instance profile for Shadows (no name, entry id or `same-as` of the profile,
  `profile_shadow_names`; a rename is judged against the profile's other entries only).
- **Name and reference keys** (`profile_ids::NAME_KEYS`): the names `display-name` and `Name`, the
  references `ServerProfile` and `InstanceProfile`. With `same-as` they never reach an engine file
  (section 2.2).

**What each draw checks.** There is no single id set for the whole node; the profile ids of the pools
share one, the server profile and instance ids have their own:

| Id of | Drawn by | Skips |
| --- | --- | --- |
| Model profile | `service.rs` `draw_model_profile_id` | every `models.ini` section, every instance profile id and Shadow id (`profiles_hold`) |
| Shadow (add, copy) | `service.rs` `add_instance_profile_shadow`, `write_new_instance_profile` | every instance profile id, Shadow id and `models.ini` section, the section in any letter case (`pool_holds`) |
| Shadow (start migration) | `instance_profiles::migrate_to_shadows` | the same, compared lowercased, and the ids drawn earlier in the pass |
| Instance profile | `service.rs` `draw_instance_profile_id` | every instance profile id and Shadow id, and every `models.ini` section in any letter case (`ini::text::section_text`) |
| Server profile | `service.rs` `draw_server_profile_id` | any entry at the path `server@<id>.ini` (a dangling link counts) |
| Instance (create) | `service.rs` `generated_id` | the `instances.ini` sections and their `RekeyTo` and `RekeyFrom` values (`rekey_instance::taken`) |
| Instance (M8 re-key) | `rekey_instance::intent` | the same, re-read under `writing` before each try |
| Profile re-key map | `rekey.rs` `draw_map` | the names of the same kind and every id the map already holds |
| Gateway API key | `manager/api_keys.rs` | the existing key records (at most 64, `api-keys-full`) |

So a Shadow id never equals a model profile id, an instance profile id or another Shadow's id, which is
the user's ruling of 2026-12-15 ("unique on the node"); a model profile id never equals an instance
profile or Shadow id, nor an instance profile id a model profile id (checked by both draws). Not
checked: a server profile or instance id equal to any profile id. No file or reader confuses them (each sits in its own
file or header shape), so a clash only makes a log line name two things; at 2^32 values it is rare.

## 2. Files

### 2.1 Where each file is, who writes it, who reads it

"Manager" means `pai-manager` (`crates/manager`), the only writer of the instance files. A client
(`pai`, `pai-bff`) reads and writes those files only through the manager (`crates/README.md`,
"Through the manager"); `instances.ini` and `model-tags.ini` it reads only (`BadFileName` on a write).
Modes are from the code; ACLs on Windows are in `installer/AGENTS.md`.

**Engine config folder**: `paths::engine_config_dir()`. Linux `/etc/llama.cpp/` (0755, created by the
engine's package); Windows `%ProgramData%\llama.cpp\config\` (all services read, users no access).

| File | Format and content | Writer | Readers | Mode and owner (Linux) | Source |
| --- | --- | --- | --- | --- | --- |
| `server@<id>.ini` | INI, `[Server]`: the server profile's keys. One per server profile | manager (`ConfigFile::ServerProfile`); the package copies `server@default.ini` only while `instances.ini` and it are missing | manager (render, checks), the launch through `launch@` | 0640, group `private-ai` (0644 root when the package copied it before the group existed, until the manager's first write) | `paths::instance_ini`, `service.rs` `file_mode`, `xtask/src/linux/system_files.rs` `copy_missing_defaults` |
| `models.ini` | INI, one section per model profile; `[*]` is the global section, rendered first; `display-name` labels the template | manager; the package copies the empty file when missing | manager (render, checks, tags), `pai` through the manager | 0644 | `paths.rs`, `service.rs` `file_mode` |
| `instance-profiles.ini` | INI, `[<p>]` (`ServerProfile`, `Name`) and `[<p>/<s>]` Shadows (`same-as`, `display-name` and, when switched off, `enabled = false` first, then the placement and memory keys) | manager; the package copies it only while `instances.ini` and it are missing | manager (render), `paths::instance_server_profile` | 0644 | `paths::instance_profiles_ini`, `instance_profiles.rs` |
| `instances.ini` | INI, `[<id>]`: `InstanceProfile`, `Hostname`, `Port`, `DynamicPort`, `Bind`, `Label`, `Tags`, `Engine`; transient `RekeyTo`, `RekeyFrom`, `RekeyBoot`, `RekeyRun` during the instance re-key | manager only; the package and the MSI copy the shipped `[default]` when missing | manager; `paths::instance_address`, `paths::instance_ids` (valid ids only); Windows `sync` | 0644 | `paths::instances_ini`, `rekey_instance.rs` |
| `model-tags.ini` | INI, `[<model profile id>]` with `Tags` (comma list, no spaces). No `[*]`; a section with no tags is removed; a section is matched in any letter case, the first wins. Not shipped: missing means no tags. Never read by llama-server | manager only; pruned of ids `models.ini` lacks after every pool write (`model_tags::prune`) | manager; clients through `ReadFile` | 0644 | `model_tags.rs`, `service.rs` `write_model_tags` |
| `models@<id>.ini` | INI rendered for one instance: a generated header line, `[*]`, then one section per Shadow of its instance profile (section 2.2) | manager (render; `rekey_copy` copies the pair on an instance re-key) | llama-server (`--models-preset`) | 0644 | `paths::instance_models`, `assign.rs` `render_profile`, `service.rs` `render_all_locked` |
| `launch@<id>.ini` | INI: the server config the instance launches with (the server profile plus the record's address and bind choice) | manager (render) | the instance's launch (`launch.rs`), never `server@<profile>.ini` directly | 0640, group `private-ai` | `launch.rs` `instance_launch_ini`, `service.rs` `rekey_copy` |

Transients and backups in the same folder (section 4 says when):

| File | Meaning | Source |
| --- | --- | --- |
| `rekey-map.ini` | The profile re-key map: `[server]`, `[model]`, `[instance]` sections, `old = <new id>` lines. Written whole before the apply, removed when the apply ends; it stays on disk only after a crash or a failure, and the next start resumes from it | `rekey.rs` (`MAP_FILE`, `apply_map_at`) |
| `<name>.pre-uuid` | Backup of `models.ini`, `instance-profiles.ini`, `instances.ini`, each `server@<valid id>.ini`, and `manager.ini` when it exists, before the first re-key. Kept if already present | `rekey.rs` `back_up`, `ensure_backup` |
| `<name>.2.99.0` | Backup of each file the model data model migration changes, taken before the change. Kept if already present | `service.rs` `BACKUP_SUFFIX`, `migrate_model_files` |
| `<name>.tmp`, `<name>.<ext>.tmp` | Temporary file of an atomic write, renamed over the file. Removed when a write fails; a crash leaves one that the next write overwrites | `ini::atomic_write`, `service.rs` `write_served_file` |
| `assignments.ini`, `models.ini.disabled` | Retired shape. The migration removes them once the record is migrated | `service.rs` `ASSIGNMENTS_FILE`, `MODELS_DISABLED_FILE` |

**Framework config folder**: `paths::system_config_dir()`. Linux `/etc/private-ai/`; Windows
`%ProgramData%\private-ai\config\`.

| File | Format and content | Writer | Readers | Mode (Linux) | Source |
| --- | --- | --- | --- | --- | --- |
| `bff.ini` | INI, `[Bff]`: `Bind` and `Port` (the addresses the web service listens on), `Hosts` (the names it accepts); the old `Listen` is converted at the manager's start; `[Hf] ClientId` | the bff package's postinst on a first install only (`Bind = localhost`, its port); the manager (Settings > Web, `write_web_ini`, keeping the file's mode, on Windows its DACL `BFF_INI_SDDL`) | `pai-bff` (`bff/src/listen.rs`), manager and `pai web` (`core/src/bff_cfg.rs`) | kept | `bff_cfg.rs`, `xtask/src/linux/system_files.rs` |
| `manager.ini` | INI, `[Node]`: `ModelsDir`, `EnginePorts`. Not shipped by any package; missing means the defaults | manager, when it first writes a node setting (the fill of section 4, or Settings) | manager, `run-instance` (`launch.rs`); `pai` through `ModelsDir()` | 0644 | `node_config.rs`, `node_settings.rs`, `service.rs` `write_manager_ini` |
| `gateway.ini` | INI, `[Gateway]`: `Listen`, `Bind`, `Port`, `Source` (`manager`) and the keep-alive and limit keys. Shipped as a conffile | the gateway package (default), the manager through Settings > Gateway | `pai-gateway` (`gateway/src/main.rs`), `core/src/gateway_cfg.rs` | package's | `gateway_cfg.rs`, `xtask/src/linux/system_files.rs` `gateway_config` |
| `gateway-keys.ini` | INI, one section per key id: `Name`, `Sha256` (the hash only), `Created`, `CreatedBy`. At most 64 sections | manager only (`CreateApiKey`, `DeleteApiKey`) | manager; the gateway receives the records through the manager (`gateway/src/manager.rs`) | 0600 (Windows `SECRET_FILE_SDDL`) | `manager/api_keys.rs`, `core/src/api_keys.rs` |
| `hf.ini` | INI, the node's Hugging Face account record: the access and refresh tokens and their expiry | manager (`SetHfToken`, refresh, `ClearHfToken`) | manager | 0600 (Windows `SECRET_FILE_SDDL`) | `service.rs` `HF_INI_FILE`, `write_hf_files` |
| `hf-token` | INI, `[Hf]` `AccessToken` and `ExpiresAt`, for the download child and the instances | manager, with `hf.ini` | the download child (`download.rs` `node_hf_token`) | 0640, group `private-ai` | `service.rs` `HF_TOKEN_FILE` |

The core package's removal deletes `hf.ini` and `hf-token` (`system_files.rs`).

**Machine data**. Linux, then Windows:

| Data | Owner and writer | Readers | Source |
| --- | --- | --- | --- |
| The service user's home `/var/lib/private-ai`: 0751 `private-ai` (tmpfiles `:` mode, applied only when created; the core's postinst adds `o+x` to an existing one) | the packages | traverse only | `xtask/src/linux/system_files.rs` `core_tmpfiles` |
| The instances' data root `/var/lib/private-ai/.local/share/private-ai`: 0750 `private-ai`, the instance unit's `StateDirectory=` with `StateDirectoryMode=0750`, which systemd re-applies at every instance start ([systemd.exec(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html), "StateDirectoryMode=") | systemd, the instances | the instances, root | `system_files.rs` (the `llama.cpp@.service` text) |
| Models folder: `/var/lib/private-ai/models` (default), or `manager.ini` `[Node] ModelsDir`. Windows `%ProgramData%\private-ai\models`. Its subfolders hold the model files; `.hf-staging` (pai's downloads) and `.pai-downloads` (the manager's partials) sit in it. Designed, not built (S8d, ARCHITECTURE.md "Strata as the second engine" section (7)): `strata/`, Strata's subtree, laid out by Strata's own installer (`models/<family>/prepared/<quant>/` with the trunk view, the expert profile and the MTP runtime; `packs/<tag>/`; files Strata downloads; their `<file>.part` and `<file>.part.chunks` while partial), written only by the manager's Strata prepare job as `private-ai`, read by Strata instances through the Strata model profile the job writes; never written by the llama.cpp job nor read by `adopt_cache` A server profile's `ModelsDir` is not read under the manager | the manager's download job, run as the instance account; Linux 2775 `private-ai:pai` with a default ACL `d:group:pai:rwx` (tmpfiles); outside the 0750 data root so a `pai` member reaches it | every instance (`LLAMA_CACHE`, `launch.rs`) | `paths::default_models_dir`, `hf_download.rs` (`STAGING_DIR`, `PARTIALS_DIR`), `system_files.rs` `core_tmpfiles` |
| Strata job folders' parent `/run/private-ai-strata-scan` (Linux, tmpfs, emptied at boot): root, 0755, made by the manager on first use one component at a time; the walk to it refuses a link, a non-directory, a component not owned by root, and one writable by group or others unless sticky (`strata-scan-why-unsafe`). Not under the data root, which `private-ai` owns and could rename a link into. Tests: `<PRIVATE_AI_DATA_ROOT>/strata-scan-parent` | the manager (root) | the manager | `paths::strata_scan_parent`, `manager/strata_scan.rs` `ensure_parent`; ARCHITECTURE.md "Strata as the second engine" section (7), decision 3 |
| Strata scan job folder (S8d2, built): `<parent>/scan-<32 hex>/` with `home/` (the child's `HOME`) and `state/` (its `XDG_STATE_HOME`: Strata's scan cache), one per scan, a random name created exclusively, each 0700 and handed to `private-ai` by `fchown` on an `O_NOFOLLOW` descriptor; the child's cwd; `STRATA_INSTALL_DIR` is the backend's package folder, not this one | made by the manager, written by the scan's child as `private-ai`; removed (`remove_dir_all`, no link followed) after the child's process group is killed and reaped, on every path | nobody: the answer is the child's stdout | `manager/strata_scan.rs` `JobFolder` |
| Strata prepare job folder (S8d3, built f4b8b3da): `<parent>/prepare-<32 hex>/`, made as the scan's (same parent, same rule), and also the child's `STRATA_INSTALL_DIR`, so Strata's per-user state (settings, scan cache, provenance ledger, logs) and the run config it writes live there; the large files go to `<ModelsDir>/strata/` (`/run` is a tmpfs; S8d7 confirms nothing large lands here) | the job's child as `private-ai`; removed once the group is reaped and the run config read; a folder left by a manager that died mid-job is removed by a discard or at boot | the manager reads the run config named by the child's `done` line, once, canonically inside the folder, at most 1 MiB | ARCHITECTURE.md "Strata as the second engine" section (7), decisions 3, 5 and 7 |
| Slot snapshots of an instance: `<model>.llamastate`, `<model>.llamastate-partial` while written, `<model>.llamastate-from` (the sidecar), in the profile's `StateDir` or, unset, `paths::instance_state_dir()/<id>`: Linux `/var/lib/private-ai/.local/share/private-ai/state/<id>/`, Windows `%ProgramData%\llama.cpp\state\<id>\` | the instance's account, at its stop (`ExecStop=`) and the manager's save | the restore at the instance's start; the default folder `state/<id>` is removed with the instance (`remove_instance`, below), a profile's own `StateDir` never | `paths::instance_state_dir`, `launch::with_instance_defaults`, `slot_save.rs` (`STATE_EXT`, `PARTIAL_SUFFIX`, `sidecar_name`) |
| An instance's launch record `applied`: `paths::instance_state_dir()/<id>/applied` (Linux `/var/lib/private-ai/.local/share/private-ai/state/<id>/applied`, Windows `%ProgramData%\llama.cpp\state\<id>\applied`), plain text, up to three lines: the lowercase-hex SHA-256 of what the launch applied (llama.cpp: `models@<id>.ini` then `launch@<id>.ini`; Strata: the digest of the launch's inputs, `strata_cfg::inputs_digest` (SD1; SA1 wrote the render's), so the learnt `expert-profile.bin` never moves it), the host passed as `--host`, the port passed as `--port`; one line (the digest alone) from an install before 13f or when the render holds no address. Strata's record built in SA1 and SA2 (ARCHITECTURE.md "Strata as the second engine" section (10)) | the instance's account at each launch, before the engine starts, fail-soft (`service::write_applied`; Strata: `strata_instance_launch`) | the manager: the drift (`applied_digest`; llama.cpp's `pending_restart` and `pair_moved`, Strata's `strata_pending_restart` on its rows) and the gateway rows' launched address while running (`gateway.rs` `launched_address`: llama.cpp's while pending restart, Strata's while Active); removed with the instance (`remove_instance`, both engines, with its folder); every read with `O_NOFOLLOW` (`read_applied`, the digest and the address alike): a link reads as no record | `service.rs` `APPLIED_FILE`, `applied_file`, `write_applied`; ARCHITECTURE.md "The address of an instance pending restart" |
| Strata instance's learnt expert profile (built, S8a: ARCHITECTURE.md "Strata as the second engine" section (9), decision 6): `state/<id>/expert-profile.bin` under `paths::instance_state_dir()`, only while the Shadow on sets `expert-profile-learn = on` | the Strata engine as `private-ai` (`--expert-profile-save`, which the render passes): by default every 10 minutes between requests and at quit, and nothing when the GPU caches hold every expert (source: the engine's help text, `--expert-profile-save` "on QUIT and every --expert-profile-save-every MIN minutes (default 10; 0 = on QUIT only) between requests", Strata engine 0.1.83 hip; and this node's `strata.log`, 2026-12-17, "every expert in the GPU caches (10240 of 10240)") | the same instance's next render, as `--expert-profile` when it is a regular file (no link followed), else the model profile's `expert-profile` (the seed); removed with the instance's folder | `strata_cfg::render_run` |
| The removal of an instance's default state folder `paths::instance_state_dir()/<id>` (both engines: snapshots, `applied`, Strata's `strata.log`, `strata.previous.log` and `expert-profile.bin`) | the manager's `remove_instance`, for a stopped instance, after its launch files and before its record section: a link there is unlinked, never followed; a missing folder is no error; any other failure is `Io` and keeps the record section, so the removal can be retried | none after | `service.rs` `remove_instance` |
| Instance log: Linux the journal of `llama.cpp@<id>`; Windows `%ProgramData%\llama.cpp\logs\llama-server@<id>.log`, the previous run's non-empty log moved to `llama-server@<id>.previous.log` | the instance | `journalctl`, the observer, the bff's log routes | `paths::instance_log`, `manager/windows.rs` `previous_log` |
| Instance run and boot state | systemd, the SCM: no file of ours (a new instance starts disabled) | the manager (`Status`, `BootEnabled`) | `service.rs` |
| Manager action log: Linux the journal of `private-ai-manager` (its stderr); Windows `%ProgramData%\private-ai\logs\private-ai-manager.log` (one line per action) | the manager | operators, the observer | `manager/action_log.rs` (`MANAGER_LOG_FILE`) |
| Observer history: `/var/lib/private-ai-observer/metrics.db` (Linux, the observer's `StateDirectory=`, 0700 `private-ai-observer`) | the observer | the observer | section 3.2; `observer/store.rs`, `system_files.rs` |
| Installed versions: `/usr/share/private-ai/<engine>/versions/<package>` (Linux, `<engine>` `llama.cpp` or `strata`, one file per engine and runtime package, each owned by its package); Windows `<InstallDir>\share\versions\` in llama.cpp's MSI. First line: the package's version | the packages | the bff (`pai_core::versions::installed`, at each request); the manager (`known_engine`: the `strata` file; `engine_has_rocm`). Strata's runnable backends are not read here but from `/opt/strata/<backend>/bin/strata` (`strata_installed_backends`): ARCHITECTURE.md "Strata as the second engine" (1), "Two readers" | `core/src/versions.rs`, `bff_cfg::versions_dir_of` |
| Old engine folders, read only as migration sources: `/var/lib/llama.cpp/models` (`paths::instance_models_dir`), `/var/lib/llama.cpp/no-cache` (`paths::instance_cache_dir`, an empty folder nothing creates) | the engine's package | the fill (section 4) | `paths.rs`, `system_files.rs` `engine_tmpfiles` |

**Per-user files**: `pai` and the desktop user. Linux: `~/.config/private-ai/` (`$XDG_CONFIG_HOME`
when that is absolute) and `~/.local/share/private-ai/`. Windows: `%LOCALAPPDATA%\private-ai\`
(`config\` inside it). macOS: the same tree, and it also holds the server and model profile files.

| File | Content | Writer | Readers | Source |
| --- | --- | --- | --- | --- |
| `config/settings.ini`, section `[Settings]` | `BenchDb` (the working benchmark database, empty for the default), `BenchPromptFile`, `LogRotate` and `LogRotateKb` (default 1024), `ImportedDisabled` (the hash of the imported pool files), `StartServerOnLaunch`, `HwMonitorHidden` (the HW Monitor's hidden devices, still read and written). The retired window keys of the removed `pai-config` (`MainWindowSize`, `LogWindowSize`, `DownloadsWindowSize`, `HwMonitorWindowSize`) are no longer read or written: an old file that holds them loads, and the next save drops them | `pai` | `pai` | `crates/app/src/settings.rs` |
| `bench/bench.db` | The working benchmark database (section 3.1) | `pai` (`pai bench run`) | `pai bench` | `crates/app/src/bench.rs` `bench_dir`, `bench/db.rs` `default_path` |
| `bench/sweep-pending-<stamp>.json` | Exists only while a sweep has not put its key back: the value to restore | `pai bench run` sweep | `pai` (puts the key back, removes it) | `bench/sweep.rs` |
| `config/server.ini`, `config/models.ini`, `config/models.ini.disabled` | macOS only: the server and model profiles `pai` runs llama-server with. On Linux and Windows the per-user files are an earlier install's, under the names it wrote (`server.ini`, `presets.ini`, `presets.ini.disabled`), read on request by `pai config import` | `pai` (macOS) | `pai` (macOS); the import (`crates/app/src/migration.rs` `USER_FILES`) | `paths::server_ini`, `models_ini`, `models_disabled_ini` |
| `logs/llama-server.log` and `logs/llama-server-<yyyymmdd-hhmmss>.log` | Output of llama-server when `pai` runs it itself (macOS). Rotated on stop above `LogRotateKb`, newest 10 kept | `pai` | `pai` | `paths::server_log`, `runstate.rs` |
| `state/<model>.llamastate` | Slot snapshots of a llama-server that `pai` runs itself (macOS), written only with `SaveStateOnShutdown` on | `pai` | `pai` | `paths::data_root`, `slot_state.rs` `default_state_dir` |

The per-user tree is also where the 2.4 names were, moved once by `pai` (section 4, step 8).

### 2.2 File format rules

- INI, UTF-8. Writers write no byte order mark (`AGENTS.md`, "Key conventions"); the readers
  remove one (`bff_cfg::hf_client_id`).
- A section name is matched in any letter case and with surrounding spaces; a key is read exactly as
  written, and a key the writers replace is matched case-insensitively (`core/src/ini.rs`, module
  header). llama-server matches keys in exact case and lets the last line of a key win.
- A value is trimmed, and runs to the first `;` or `#` (an inline comment). llama-server's own parser
  reads `models.ini` the same way, so a value cannot hold either (`ini.rs` header).
- Writers keep the file's line endings. A new file takes CRLF (`ini.rs` header).
- Every manager write is atomic: a temporary file beside the target, flushed, renamed over it, then
  the folder flushed (`ini::atomic_write`, `rekey::write_whole`, `write_served_file`).
- **The render** (`assign::render_profile`): the pool's `[*]`, then, in the pool's order of the
  originals and within one original in the file's order, one section per Shadow of the instance
  profile: the header `[<Shadow display-name>]` (else the original's `display-name`, else the
  original's header), the original's body, then the Shadow's keys, a key both name written once with
  the Shadow's value. A Shadow whose original is missing, an entry with no `same-as`, and a Shadow
  switched off (`enabled` read as `false`, any letter case; any other value or no line is on; designed
  2026-12-16) render nothing.
- **An engine never sees a profile id**: the render leaves out every `NAME_KEYS` key, `same-as` and `enabled`
  (`profile_ids::is_name_key`, `assign.rs`), and writes each section under its served name. The one
  gap is a hand-edited Shadow with no `display-name` whose original has none either: it is rendered
  under the original's id. The instance id still names places (the render files, the unit, the state
  and log paths), by the user's ruling of 2026-11-27.
- A key belongs to one list: `PLACEMENT_KEYS` (in the Shadow) and `MODEL_PROFILE_STAY_KEYS` (in
  `models.ini`). The two lists share no key (37 and 44 keys, `checks.rs`; the 37th is `moe-cache-cpu-share`, brief 94).

## 3. Databases

### 3.1 bench.db (SQLite)

Two files with one schema:

- The working database: `settings.ini` `BenchDb`, or `<data root>/bench/bench.db` when unset
  (`bench/db.rs` `work_path`, `default_path`). Every run of `pai bench run` is written here.
- The repo's database: `benchmarks/bench.db`, committed. It receives campaigns only through
  `pai bench publish`, and the docs cite its campaign names.

The schema is `benchmarks/schema.sql`, compiled into the program (`bench/db.rs` `SCHEMA`), so the
two cannot drift apart. Read that file for the columns; the summary:

| Table | Holds | Relations |
| --- | --- | --- |
| `machine` | One row per hardware and OS fingerprint (`fingerprint` unique) | referenced by `gpu` and `run` |
| `gpu` | The GPUs of a machine: name, VRAM, backend, driver | `machine_id` to `machine` |
| `software` | The stack: llama.cpp tag, build and commit, framework version, ROCm, CUDA, Vulkan SDK, patches (unique on the set) | referenced by `run` |
| `model` | One GGUF file: name, quant, architecture, parameters, layers, experts, MTP flag (unique on file and size) | referenced by `run` |
| `prompt` | A benchmark prompt, by SHA-256 (unique), with its token count and text | referenced by `result` |
| `campaign` | A question a set of runs answers: name (unique), question, start date, answer, notes, the markdown report | parent of `run` |
| `run` | One model load with one configuration: label, times, tool, status, error, log, points (JSON) | `campaign_id`, `machine_id`, `software_id`, `model_id`; unique on (campaign, label) |
| `run_param` | Every parameter of a run, by scope (`preset`, `server`, `env`, `cli`, `bench`) | `run_id`, cascade delete |
| `run_gpu` | The GPUs a run computed on, by device name | `run_id`, cascade delete |
| `run_device` | Memory per device after the load and the first prefill | `run_id`, cascade delete |
| `result` | One request (or one llama-bench repetition): rates, token counts, detail JSON | `run_id` (cascade delete), `prompt_id` |

Views: `v_result` (results joined to their run, campaign, model, software and prompt) and
`v_run_params` (the parameters of a run as one string per scope).

Rules:

- Only finished runs are written, each in one transaction (`bench/db.rs` header, `record.rs`). A run
  that failed or was cancelled leaves nothing. The stored `status` is therefore `ok` for the runs the
  tool writes; the other values are for hand-recorded runs.
- A run stores the model profile's name and keys at record time, not its id: a later rename does not
  rewrite history.
- Keys that name a credential or a service address are dropped on the way in: any key containing
  `apikey`, `secret`, `password` or `auth`, or ending in `token` or `url` (`bench/db.rs` `is_secret`).
- No migrations. `CREATE TABLE IF NOT EXISTS` only; a schema change before a release rebuilds the
  repo's database by hand, and after one it needs a written migration (`bench/db.rs` header).
- A busy connection waits up to 10 s (`bench/db.rs` `init`).

### 3.2 The observer's metrics.db (SQLite)

`/var/lib/private-ai-observer/metrics.db` (`observer/store.rs`, `FILE`; the directory is the
observer unit's `StateDirectory=`, mode 0700, `xtask/src/linux/system_files.rs`). Linux only. One
table:

- `buckets(series TEXT, tier INTEGER, slot INTEGER, start INTEGER, min INTEGER, avg REAL, max INTEGER,
  count INTEGER)`, primary key `(series, tier, slot)`, `WITHOUT ROWID`. Each row is one stored bucket
  of the node's history, `count` 0 a gap; a commit replaces the rows of the slots it writes.
- Series: `cpu`, `ram` and one `vram:<pci>` per card with a reading (`node_sample.rs`).
- Tiers, fixed in code (`node_sample::TIERS`, 720 buckets each): 5 s (1 h), 20 s (4 h), 2 min (24 h),
  15 min (7 days), 1 h (30 days). At a restart the tiers come back from the store, a bucket past its
  tier's retention or after the restore's wall time dropped.
- One commit every 60 s (`COMMIT_EVERY_S`), none at stop: up to a minute is lost at each stop. The
  observer's own process is the only writer and reader.
- A file that is not a database, has another table schema, or fails `quick_check` is set aside as
  `metrics.db.bad` and replaced. A missing or failed store reads as an empty history; it never stops
  the observer (`store.rs` header).
- Busy timeout 250 ms; page size 1024 for a new store; journal size limit 1 MiB.

### 3.3 No other store

- `pai-bff` writes no file: `crates/bff/src` (outside tests) has no `fs::write`, `File::create`,
  `OpenOptions` or `create_dir_all`. Its web sessions are in memory, lost at a restart; its node data
  comes from the manager.
- `pai-gateway` keeps no store. Its configuration and key records come from the manager.
- `pai-manager` uses SQLite only in the observer (`observer/store.rs`). `crates/app` uses it for the
  benchmark database (`bench/db.rs`).

## 4. Migrations

The manager's start runs `start_up` (`service.rs`), called by `dbus::serve` on Linux and by
`windows::entry` on Windows; steps 1 to 6 run there in this order, at every start, and each one finds
nothing to do or changes only what is still in the old shape. Step 7 runs after the service answers.
Steps 8 and 9 are `pai`'s, not the manager's.

| # | Step | Changes | Skipped or stopped when |
| --- | --- | --- | --- |
| 1 | Model data model migration (`core/src/migrate_model.rs`; `migrate_model_files`) | Moves each instance's placement and memory keys from `models.ini` into the entries of an instance profile; merges `models.ini.disabled` into `models.ini`; moves `Hostname` and `Port` from the server profile into `instances.ini`; drops `ServerProfile` from the record; a model no render held goes to the profile `unassigned`. Backups `<name>.2.99.0` first. Then removes `assignments.ini` and `models.ini.disabled` | Idempotent: a migrated tree answers the same bytes. A read failure stops it and the tree is left as it is |
| 2 | Listen conversion (`convert_listen_at_start`, BL2 and BL3) | `Listen` in `bff.ini` and `gateway.ini` becomes `Bind` and the same port; each instance record's `Hostname` is converted the same way (`convert_instance_hosts_at_start`) | A file with `Bind` already, no `Listen`, an address no interface holds, a missing file (never created) |
| 3 | Re-key of the profile ids, M7 (`rekey_profiles`, `rekey.rs`) | The backups `<name>.pre-uuid`; the fill of `[Node] ModelsDir` (below); the map `rekey-map.ini`; its apply (below); the map removed | Runs when a map is on disk, a pool holds a non-generated id, or the fill is due. Not run after a failed step 1. A failure sets `rekey_failed`: steps 4 and 7 skip, and step 6 waits only while the map is on disk |
| 4 | Shadow migration (`migrate_shadows`, `migrate_to_shadows`, step 31) | Every entry with no `same-as` whose model is a `models.ini` section becomes a Shadow: a drawn id, `same-as = <model>`, `display-name` = the model's served name (else its id), the hardware keys kept. An entry naming no section is dropped; a Shadow whose original is gone is pruned. One write of the pool when the text changes | Not run after a failed step 1 or step 3 (`rekey_failed`). Nothing written when `models.ini` has no section, or on a second start |
| 5 | HF cache adoption, CM5 (`adopt_cache`) | Adopts each `models--<org>--<repo>` folder of the models folder: planned, executed by the instance account's child, the placement checked, the pool rewritten, the origin rows written | Not on Windows. A refused or unresolved repository is logged and the start goes on |
| 6 | Render (`render_locked`, `render_all_locked`) | Writes `models@<id>.ini` and `launch@<id>.ini` for every instance in `instances.ini`. A pair that already holds its text is not rewritten | Not run when step 4 failed, or step 3 failed with its map on disk. A failed step 1 still renders. An instance with no server profile file gets no `launch@` file |
| 7 | Instance re-key, M8 (`rekey_instances`, `rekey_instance.rs`), after the bus name is owned, in a thread nothing joins | Every instance whose id is not generated moves to a drawn one (below). The only step that stops an instance | Not run when `rekey_failed` is set. A start after an interrupted run resumes from the `Rekey*` keys |
| 8 | Per-user tree move (`pai`; `core/src/migrate.rs`, `app/src/migration.rs`) | Moves `~/.config/llama.cpp`, `~/.local/share/llama.cpp` (and `%LOCALAPPDATA%\llama.cpp`) to the `private-ai` names, once; llama.cpp's own `config.ini` stays. Removes the old login entry; nothing is written in its place | Skipped when the new tree exists or the old one holds nothing this program writes. The old tree is removed only once the new one is complete |
| 9 | Import of the per-user profiles (`pai config import`, on request, never at start) | Appends the user's `server.ini`, and `presets.ini` with `presets.ini.disabled` as one pool, to the manager's files, the user's profiles after the manager's; the moved keys go to `unassigned`. `[Settings] ImportedDisabled` holds the hash of the imported pair | Offered again when either pool file changes |

**The fill** (step 3, `node_config::fill_folder`, `rekey::fill_models_dir`). Due only when
`manager.ini` has no `[Node] ModelsDir` and either a server profile names a folder or the old engine
folder holds files while the default folder is empty. Each server profile's effective folder is read
(unset: the engine's old folder); agreeing folders write that value; a conflict writes the folder of
the server profile the instance `default` ran, each other one logged; with no line anywhere, the old
engine folder when it exists and is not empty, else nothing. A failed write stops the migration before
any instance is stopped.

**The profile map's apply** (step 3, `rekey.rs` `apply_map_at`). Ids of one kind that differ only in
case are all left unmapped and logged. Each rewrite is idempotent and keeps an existing name:
`models.ini` headers take their id and `display-name = <old>`; `server@<old>.ini` becomes
`server@<id>.ini` with `Name = <old>` (only where the new file is missing); `instance-profiles.ini`
headers, entry halves, `same-as` and `ServerProfile` values are rewritten, plus `Name`;
`instances.ini`'s `InstanceProfile` values; then an old server file is removed only once its new file
has a `Name`, and the map is removed. The served names and the render's key sets do not change. A crash
before the map's removal resumes by applying the map again; the restore puts back the `.pre-uuid`
files and removes the `server@<id>.ini` files the map names.

**The instance re-key** (step 7, `rekey_instance.rs`), per instance from the old id `o` to the new id
`n`, the record re-read under `writing` before each write:

1. Backup once: `instances.ini.pre-uuid`.
2. Intent: `RekeyTo = <n>` in `o`'s section, drawn as section 1 says, so a resumed run never makes a
   second id.
3. `RekeyBoot` and `RekeyRun`: the old unit's boot state and whether it ran.
4. Stop `o` and poll until inactive or failed, bounded (two stop windows plus a margin); past the bound
   the instance is left with `RekeyTo` and logged.
5. Move the default state folder `state/<o>` to `state/<n>` (skipped when `n` exists; a `StateDir` the
   user set does not move); on Windows rename the two logs, each failure logged. On Linux the journal
   history stays under `llama.cpp@<o>`.
6. Render `models@<n>.ini` and `launch@<n>.ini` (`rekey_copy`).
7. Commit: the section renamed to `n`, every key kept, `RekeyTo` replaced by `RekeyFrom = <o>`, one
   atomic write, only while `o`'s section still holds `RekeyTo = <n>`.
8. Units: stop `o` again; Linux enables `llama.cpp@<n>` if `RekeyBoot` and disables `llama.cpp@<o>`;
   Windows `set_boot_enabled(n, RekeyBoot)`, then `remove(o)`; the old pair deleted.
9. Start `n` if `RekeyRun`, then drop `RekeyFrom`, `RekeyBoot` and `RekeyRun` in one write.

A section still named `o` with `RekeyTo` resumes from step 3; a section `n` holding `RekeyFrom` from
step 8. A `RekeyTo` that is no generated id, a `RekeyFrom` that is no valid instance id, or a
`RekeyFrom` without both other keys is logged and nothing is touched.

## 5. Invariants

Each invariant names what enforces it. A violation found by a reader is reported, never repaired
silently by the reader.

1. **Only the manager writes the instance files and its secrets.** `server@`, `models.ini`,
   `instance-profiles.ini`, `instances.ini`, `model-tags.ini`, `models@`, `launch@`, `manager.ini`,
   `gateway-keys.ini`, `hf.ini` and `hf-token` are written by `crates/manager` only; `bff.ini` and
   `gateway.ini` by the manager and their package's first install. `pai` and `pai-bff` reach them
   through the manager (`crates/README.md`, "Through the manager"). A package copies a shipped default
   only when the file is missing (the server file and the pool only while `instances.ini` is too).
2. **Ids follow section 1.** Each draw skips the ids listed there; a Shadow id is none of a model
   profile's, an instance profile's or another Shadow's. A generated id is 8 lowercase hex digits.
3. **Names are unique** ignoring case: per kind on the node for profiles, on the node for instance
   labels, per instance profile for Shadow names (section 1). A Shadow's original cannot be
   changed by any verb (`model-profile-stay-key`); its name only through the entry save, judged by the
   same rules (step 34).
4. **The port of an engine belongs to one instance of the node**, whatever the host (`AddressInUse`,
   `service.rs`); a label never has the form `<engine> :<digits>` (`instance-bad-label`).
5. **Every Shadow's `same-as` names a model profile section.** Enforced at creation
   (`no-model-profile-named`): the add's original must match a `models.ini` header exactly, letter case
   included (`pool_names_exactly`), though its id draw skips a section in any letter case (`pool_holds`,
   section 1); by step 4 (which prunes a dangling Shadow at the next start), and by the
   render, which skips a Shadow whose original is absent (`assign.rs`). A Shadow switched off still
   names its original: it keeps every key and its name (still taken in its profile), still counts in
   `usedBy` and still blocks the original's delete (designed 2026-12-16).
6. **Nothing in use is deleted.** A model profile with a Shadow (`model-profile-assigned`, listing the
   holders), a server profile an instance runs through its instance profile (`ServerProfileInUse`,
   `record_holder`), and an instance profile an instance runs (`InstanceProfileInUse`) are refused; an instance is removed
   only when stopped (`service.rs`).
7. **An engine never sees a profile id** (section 2.2, with its one hand-edit gap).
8. **A key is either a placement key or a model profile key**, never both (section 2.2).
9. **The server file of a re-keyed profile is removed only after its new file has a `Name`**
   (`rekey.rs`, `apply_map_at`).
10. **A bench run is recorded whole or not at all**, and its credentials are dropped (section 3.1).
11. **A gateway key is stored as its hash only**; the create answers the key text once and nothing
    keeps it; at most 64 keys (`api_keys.rs` `MAX_KEYS`, `api-keys-full`).
12. **Secrets are not world-readable**: `hf.ini` and `gateway-keys.ini` 0600, `hf-token`,
    `server@<id>.ini` and `launch@<id>.ini` 0640 group `private-ai` (`write_hf_files`, `api_keys.rs`,
    `file_mode`).
13. **The observer's store never stops the observer**; a bad store is set aside (section 3.2).
14. **No file names an environment variable.** What the framework adds to an engine's environment is
    the closed list `launch::env_vars` derives from typed `[Server]` keys of the server profile (one key
    per variable, `MoeCacheDirectIo` built 2026-12-16, cf299bd3), plus `LLAMA_CACHE` and `HF_TOKEN` set by
    `launch::instance_command`; a key's value is judged by `checks::server_file` before the manager
    writes it.
