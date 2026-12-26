# Data model

The data the framework keeps today: the entities and their ids, every file and database, the
migrations that change them, and the rules that must always hold. Kept by the `architect` agent
(`.opencode/agents/architect.md`, user 2026-12-16), the single statement of the data model:
[ARCHITECTURE.md](ARCHITECTURE.md) links here rather than repeating it, and holds the components,
interfaces, trust boundaries and the decisions behind this shape. It describes the code at commit
3454f411 (2026-12-16), and for the Strata engine at 4867e6df (2026-12-18, DM1: S4 to S8, S7m, S8d, SA,
SD, SG1, SH1 to SH2d), each reviewed against it by the architect. Every fact names its source,
a path in this repo read in the code; plans are not described here (ARCHITECTURE.md, PLAN.md).

Path notation: `paths::` is `crates/core/src/paths.rs`, `service.rs` is
`crates/manager/src/manager/service.rs`. Linux paths come first, then Windows. macOS keeps every file
per user (`paths::config_dir`, `paths::data_root`); it has no manager and no machine-wide instance files.

## 1. Entities

| Entity | What it is | Where it is held | Id | Source |
| --- | --- | --- | --- | --- |
| Node | The machine and its one manager. Its settings: the models folder and the engine port range | `manager.ini` `[Node]` (`ModelsDir`, `EnginePorts`) | none | `node_config.rs`, `node_settings.rs` |
| Engine | `llama.cpp` and `strata` (`pai_core::engine::Engine`, a closed enum). An engine is its config folder (`paths::engine_config_dir_of`): each holds its own server profiles, model profile pool, instance profile pool, instance record and tags, so a profile of another engine is never found there and cross-engine references are structural. Strata is built on Linux only (S4 to S9, 2026-12-16 to 18); Windows (S10) is not: there `paths::strata_install_dir` is `None`, `known_engine("strata")` is false (no version file), every create answers `unknown-engine` and every `strata/` file write `not-on-this-os`, with nothing created | the engine's install; `known_engine` reads `versions/<package>` | none | `core/src/engine.rs`, `paths::engine_config_dir_of`, `service.rs` (`ENGINE`, `known_engine`) |
| Server profile | How the engine runs. llama.cpp: the `[Server]` keys (`Name`, `Port`, `Hostname`, `Devices`, `ModelsMax`, `StateDir`, `SaveStateOnShutdown`, `Tags`...). Strata: a closed list, `Name`, `Backend` (`hip`, `cuda`; unset is the only one installed), `Parallel`, `ShutdownTimeout`, `AllowedHosts`, `AnswerRoom`, `ReasoningCloseRetry`, `Tags`; no address (the record's) | `server@<id>.ini` | see "Ids and names" | `server_cfg.rs`, `strata_cfg.rs` (`SERVER_KEYS`, `StrataServer`), `profile_ids.rs` |
| Instance profile | The server profile an instance runs, and the model profiles it serves (its entries). Its server profile is of its own engine | `instance-profiles.ini` `[<p>]` (`ServerProfile`, `Name`) | see "Ids and names" | `instance_profiles.rs` |
| Model profile | One model's section: the file, sampling and behaviour keys, `display-name`. A template: no instance serves it directly. Strata: a closed list of 21 keys (`display-name`, `shape` (`default`, `q4_lite`, `hy4`, `inkling2`, `nemochonk`: which engine program runs it), `arch`, the file keys `FILE_KEYS` (`pack`, `native`, `ple-gguf`, `native-dense-gguf`, `mtp`, `expert-profile`, `expert-profile-save`, `tokenizer`, `mmproj`), `spec`, `spec-min-p`, six sampling keys, `reasoning-effort`); no `model` key. Since NB9e (ARCHITECTURE.md "Engine-neutral model profiles", step 32, option B, user 2026-12-18): one profile for both engines, the join by id of a neutral record (`display-name`, `temperature`, `top-k`, `top-p`, `min-p`, `presence-penalty`, `repetition-penalty`, `reasoning-effort`) in the framework's `model-profiles.ini` and one form per engine, the section `[<id>]` of that engine's `models.ini` holding that engine's keys only; names unique node-wide | `models.ini` `[<id>]` | see "Ids and names" | `checks.rs` (`MODEL_PROFILE_STAY_KEYS`), `strata_cfg.rs` (`MODEL_KEYS`, `FILE_KEYS`) |
| Shadow (entry) | Membership of a model profile in an instance profile: `same-as = <model profile id>`, its served name `display-name`, `enabled = false` when switched off (absent: on; built 2026-12-16, 2794c33e, c88f5d3f), and the placement and memory keys. Several Shadows of one model may sit in one instance profile. Strata: a closed list of 21 keys (`display-name`, `same-as`, `gpu`, `layer-split`, `max-context`, `kv`, `expert-cache`, `prefill`, `vram-reserve-mib`, `conversation-cache-mib`, `conversation-cache-slots`, `conversation-cache-min-free-mib`, `ram-gib`, `mmap-experts`, `vision`, `split-engine`, `replicas`, `adapt-every`, `adapt-swaps`, `ple-io`, `expert-profile-learn`; `ram-gib` is nemochonk only, a whole number of GiB, 0 to i32 max: unset it renders `--ram-gib 0`, experts read from the pack; above 0 it is not a cap, the engine also fills the free RAM: ARCHITECTURE.md "The shape engines"), and at most one Shadow per instance profile switched on (`strata-one-model`: an add while one is on is written off) | `instance-profiles.ini` `[<p>/<s>]` | 8 hex, drawn by the manager | `instance_profiles.rs` (`SAME_AS`), `service.rs` (`shadow_text`), `strata_cfg.rs` (`SHADOW_KEYS`) |
| Instance | One engine server: llama.cpp a systemd unit `llama.cpp@<id>` (Linux) or an SCM service `llama.cpp_<id>` (Windows); Strata a unit `strata@<id>` (Linux). With its record in its engine's folder | `instances.ini` `[<id>]` (`InstanceProfile`, `Hostname`, `Port`, `DynamicPort`, `Bind`, `Label`, `Tags`, `Engine`; a Strata section always carries `Engine = strata` and its address as `Bind`, a section with no `Engine` reads as llama.cpp's) | see "Ids and names" | `paths.rs`, `ids.rs`, `engine.rs` (`unit`), `service.rs` `create_named` |
| Model profile tags | The tags of a model profile, for labels and the gateway's routing by tag, which gets them in the manager's answer; one record per engine folder (step 32, once migrated: one node-wide `model-tags.ini` in the framework's folder) | `model-tags.ini` `[<id>]` (`Tags`) | the model profile id | `model_tags.rs` |
| Render | llama.cpp, the pair: `models@<id>.ini`, the Shadows an instance serves, read by llama-server as `--models-preset`; `launch@<id>.ini`, the server config the instance launches with; both written by the manager. Strata: `run@<id>.json`, the run config `strata serve --profile` reads, written by `run-instance strata <id>` at each start, never by the manager (it names versioned install folders) | llama.cpp's config folder; Strata's runtime folder (section 2.1) | the instance id | `assign.rs`, `launch.rs` (`LAUNCH_PREFIX`), `strata_cfg::render_run`, `paths::strata_run_config` |
| Model file | A GGUF file, or a Hugging Face download, in the models folder; for Strata also the prepared files (trunk view, pack, MTP runtime, expert profile) under `<ModelsDir>/strata/` | `ModelsDir` (subfolders) | file name | `paths::default_models_dir`, `hf_download.rs`, `manager/strata_prepare.rs` |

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
Strata, the same entities in /etc/strata/; at each start of instance <i>:
                        run@<i>.json    = server@<s>.ini + the record's address + the one Shadow switched on
                                          with <m>'s keys, mapped to Strata's run config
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
| Shadow | the second half of its entry header, `[<p>/<s>]` | `display-name` in the entry: the name served and selected, set at creation, renamed through the entry save (user, 2026-12-16; locked until then); the same save may name another model profile in `same-as`, the Shadow's id kept (step 44). A Strata prepare's Shadow is named by the job's `name` (the new model profile's), else the first free `<name>_cpNN`, else its id (SD107, ARCHITECTURE.md "Strata as the second engine" section (7) decision 7); the job's row reports that name as `shadow_name` (in memory only, not re-read after a rename) | an argument of the entry verbs and routes |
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
- **Names per engine.** Profile names are unique per kind in the engine's own folder (the pool or the
  server profiles the verb writes), not across the two engines (S7m decision 5). Instance labels: a
  rename (`SetInstanceLabel`) judges both engines' records; a create judges only its own engine's
  record (`create_named`, `record_label_owner(&record, ..)`), so two engines' creates can take one label.
- **Which engine an id is.** A verb that names an existing object finds its engine from the folder
  that holds the id (`pai_core::engine`: `model_profile_engine`, `instance_profile_engine`,
  `instance_engine`; the manager's `server_profile_engine`): llama.cpp's when its folder holds it,
  else Strata's when that holds it, else llama.cpp's, so a hand-made clash goes to llama.cpp. One
  exception: the server profile rename (`set_server_profile_name`, `server_profile_home`) refuses an id
  both folders hold (`ServerProfileExists`, pinned by `s6c_25c`) rather than pick one: a write that
  names no engine, so refusing is safer than renaming llama.cpp's file when the user meant Strata's
  (coordinator, 2026-12-18; ARCHITECTURE.md "Strata as the second engine" (8) decision 1).

**What each draw checks.** There is no single id set for the whole node; the profile ids of the pools
share one, the server profile and instance ids have their own. Every draw of a profile, Shadow, server
profile or created instance id reads both engines' folders (S7m decision 2, S6c):

| Id of | Drawn by | Skips |
| --- | --- | --- |
| Model profile | `service.rs` `draw_model_profile_id`, `draw_model_profile_id_also` | every section of both engines' `models.ini`, and every instance profile id and Shadow id of both pools, any letter case (`profiles_hold`); the Strata prepare also skips the ids its instance profile's entries hold |
| Shadow (add, copy) | `service.rs` `add_instance_profile_shadow` (`instance_profile_id_taken`), `write_new_instance_profile` | every instance profile id, Shadow id and `models.ini` section of both engines, any letter case |
| Shadow (Strata prepare) | none: `strata_prepare.rs` `write_profile` writes the Shadow `[<p>/<m>]` under the drawn model profile id `<m>` itself | the model profile draw's skips |
| Shadow (start migration) | `instance_profiles::migrate_to_shadows` | llama.cpp's pool and `models.ini` only, compared lowercased, and the ids drawn earlier in the pass |
| Instance profile | `service.rs` `draw_instance_profile_id` (`instance_profile_id_taken`) | every instance profile id, Shadow id and `models.ini` section of both engines, any letter case |
| Server profile | `service.rs` `draw_server_profile_id` | any entry at the path `server@<id>.ini` in either engine's folder (a dangling link counts) |
| Instance (create) | `service.rs` `generated_id_among` | both engines' `instances.ini` sections and their `RekeyTo` and `RekeyFrom` values (`rekey_instance::taken`) |
| Instance (M8 re-key) | `rekey_instance::intent` | llama.cpp's record only, re-read under `writing` before each try |
| Profile re-key map | `rekey.rs` `draw_map` | the names of the same kind, every id the map already holds, and Strata's server, model and instance profile ids |
| Gateway API key | `manager/api_keys.rs` | the existing key records (at most 64, `api-keys-full`) |

So a Shadow id the add or copy draws never equals a model profile id, an instance profile id or another
Shadow's id, which is the user's ruling of 2026-12-15 ("unique on the node"); a model profile id never
equals an instance profile or Shadow id, nor an instance profile id a model profile id (checked by both
draws). The Strata prepare's Shadow draws its own id the same way, skipping the new model profile's
(DM2, `strata_prepare.rs` `write_profile`, `tests/s8d3_strata_prepare.rs` `s8d3_18`). Not checked: a server profile or instance id equal to
any profile id, and an M8 re-key's id equal to a Strata instance id. No file or reader confuses them (each
sits in its own file or header shape), so a clash only makes a log line name two things; at 2^32 values
it is rare.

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
| `instances.ini` | INI, `[<id>]`: `InstanceProfile`, `Hostname`, `Port`, `DynamicPort`, `Bind`, `Label`, `Tags`, `Engine`, `ExclusiveGroup`, `GatewayStart`; transient `RekeyTo`, `RekeyFrom`, `RekeyBoot`, `RekeyRun` during the instance re-key | manager only; the package and the MSI copy the shipped `[default]` when missing | manager; `paths::instance_address`, `paths::instance_ids` (valid ids only); Windows `sync`; the observer, the ids alone, for `unread` (SH11c) | 0644 | `paths::instances_ini`, `rekey_instance.rs` |
| `model-tags.ini` | INI, `[<model profile id>]` with `Tags` (comma list, no spaces). No `[*]`; a section with no tags is removed; a section is matched in any letter case, the first wins. Not shipped: missing means no tags. Never read by llama-server | manager only; pruned of ids `models.ini` lacks after every pool write (`model_tags::prune`) | manager; clients through `ReadFile` | 0644 | `model_tags.rs`, `service.rs` `write_model_tags` |
| `models@<id>.ini` | INI rendered for one instance: a generated header line, `[*]`, then one section per Shadow of its instance profile (section 2.2) | manager (render; `rekey_copy` copies the pair on an instance re-key) | llama-server (`--models-preset`) | 0644 | `paths::instance_models`, `assign.rs` `render_profile`, `service.rs` `render_all_locked` |
| `launch@<id>.ini` | INI: the server config the instance launches with (the server profile plus the record's address and bind choice) | manager (render) | the instance's launch (`launch.rs`), never `server@<profile>.ini` directly | 0640, group `private-ai` | `launch.rs` `instance_launch_ini`, `service.rs` `rekey_copy` |
| `serves@<id>.txt` (SH7, built 2026-12-23, llama.cpp only) | who the pair is: line 1 the pair's digest, then `model <Shadow id> <settings hash> <served name>` for each model served; not part of the pair's digest | manager (render), only for a pair that stands, never for one the fit check refused; removed with the instance | the manager's gateway rows, and the instance's launch, which copies the `model` lines into `applied`; never the engine | 0644 | `service.rs` `serves_file`, `write_serves`, `gateway.rs` `serves_text`; ARCHITECTURE.md "The history of the engines' speeds" (5) |

Transients and backups in the same folder (section 4 says when):

| File | Meaning | Source |
| --- | --- | --- |
| `rekey-map.ini` | The profile re-key map: `[server]`, `[model]`, `[instance]` sections, `old = <new id>` lines. Written whole before the apply, removed when the apply ends; it stays on disk only after a crash or a failure, and the next start resumes from it | `rekey.rs` (`MAP_FILE`, `apply_map_at`) |
| `<name>.pre-uuid` | Backup of `models.ini`, `instance-profiles.ini`, `instances.ini`, each `server@<valid id>.ini`, and `manager.ini` when it exists, before the first re-key. Kept if already present | `rekey.rs` `back_up`, `ensure_backup` |
| `<name>.2.99.0` | Backup of each file the model data model migration changes, taken before the change. Kept if already present | `service.rs` `BACKUP_SUFFIX`, `migrate_model_files` |
| `<name>.tmp`, `<name>.<ext>.tmp` | Temporary file of an atomic write, renamed over the file. Removed when a write fails; a crash leaves one that the next write overwrites | `ini::atomic_write`, `service.rs` `write_served_file` |
| `assignments.ini`, `models.ini.disabled` | Retired shape. The migration removes them once the record is migrated | `service.rs` `ASSIGNMENTS_FILE`, `MODELS_DISABLED_FILE` |

`model-origins.ini` also sits in llama.cpp's folder: one section per model file, named by its path
relative to the models folder (`/`-separated), with `repo`, `tag`, `commit` and `sidecars` (comma list);
written by the manager's download job and CM5's adoption, its section removed with the file by the
delete with files, read for a model profile's origin (`manager/download.rs` `MODEL_ORIGINS_FILE`,
`origin_section`; `remove_files.rs`). Strata has none.

**Strata's config folder**: `paths::engine_config_dir_of(Engine::Strata)`. Linux `/etc/strata/`, made
0755 root by the `strata` package's tmpfiles line at install and boot (`xtask/src/common/strata_package.rs`
`core_texts`; the manager also creates it when missing before a write). Windows would be
`%ProgramData%\strata\config\`, but no file is written there (Engine row); S10 (ARCHITECTURE.md, "Strata as the second
engine" (12), designed 2026-12-23) replaces it with `%ProgramData%\private-ai\strata\config\`, beside `logs\` and `state\<id>\`. Tests:
`<PRIVATE_AI_DATA_ROOT>/strata-config`. The package ships no file in it: a Strata instance needs a model
no package can name. Clients read and write these files only through the manager, by the served names
`strata/models.ini`, `strata/server@<id>.ini` (read and write), `strata/instances.ini` and
`strata/model-tags.ini` (read only; `service.rs` `strata_file`, `strata_config_file`: the file is built
from the literal or the validated id, never from the name). `instance-profiles.ini` has no served name:
the instance profile and Shadow verbs read and write it.

| File | Format and content | Writer | Readers | Mode and owner (Linux) | Source |
| --- | --- | --- | --- | --- | --- |
| `server@<id>.ini` | INI, `[Server]` with Strata's server keys (Entities); judged at every write by `strata_cfg::server_from_ini` against the installed backends (`strata-backend-unset`, `strata-backend-not-installed`) | manager (`CreateServerProfile` with `engine` `strata`, `WriteFile[If]` of `strata/server@<id>.ini`, the rename) | manager (checks, the drift digest `strata_pending_restart`), `run-instance strata` (as `private-ai`) | 0640, group `private-ai` | `service.rs` `check_and_write_strata`, `check_strata_server_text`, `file_mode` |
| `models.ini` | INI, one section per Strata model profile (Entities). A save through `WriteFile[If]` keeps the set of sections (`strata-pool-sections`) and judges each changed section's keys and values (`strata_cfg::models_file`); the create, delete and the prepare add or remove sections. A section a create writes holds its keys in name order | manager (`CreateModelProfileInEngine` `strata`, the S8d3 prepare, rename, delete, saves) | manager (checks, `ModelInfo`, S8d8's keep rule), `run-instance strata` | 0644 | `service.rs` `write_strata_model_profile`, `write_strata_pool`; `remove_files.rs` `strata_named` |
| `instance-profiles.ini` | INI, as llama.cpp's: `[<p>]` (`ServerProfile`, `Name`) and the Shadows `[<p>/<s>]` | manager (the instance profile and Shadow verbs, the prepare's Shadow) | manager, `run-instance strata`, `paths::instance_server_profile_of` | 0644 | `service.rs` `write_pool_in` |
| `instances.ini` | INI, `[<id>]`: `Engine = strata`, `InstanceProfile`, `Port`, `Bind` (`localhost` when the create names no host), `DynamicPort` when the port was drawn, `Label` when given, `ExclusiveGroup` and `GatewayStart` when set; the address and label verbs write it as llama.cpp's. No `Rekey*` keys (no re-key touches it) | manager only | manager (instance verbs, the port rule, the gateway's rows), `run-instance strata`, `pai_core::engine::instance_engine` | 0644 | `service.rs` `write_record_in`, `create_named` |
| `model-tags.ini` | INI, as llama.cpp's; pruned after every write of Strata's `models.ini` | manager only | manager; clients through `ReadFile` | 0644 | `service.rs` `prune_strata_tags`, `write_model_tags` |

No render, no `rekey-map.ini`, no `.pre-uuid` or `.2.99.0` backup: the render is the launch's (below),
and no start step migrates this folder (section 4; step 32's split will, once NB9e switches it on). The atomic write's `.tmp` files are as llama.cpp's.

**Framework config folder**: `paths::system_config_dir()`. Linux `/etc/private-ai/`; Windows
`%ProgramData%\private-ai\config\`.

| File | Format and content | Writer | Readers | Mode (Linux) | Source |
| --- | --- | --- | --- | --- | --- |
| `bff.ini` | INI, `[Bff]`: `Bind` and `Port` (the addresses the web service listens on), `Hosts` (the names it accepts), `SessionIdle` (minutes a web UI session may stay unused, 15 to 1440, 30 with no line or a refused one; read by `pai-bff` at each use, no restart); the old `Listen` is converted at the manager's start; `[Hf] ClientId` | the bff package's postinst on a first install only (`Bind = localhost`, its port); the manager (Settings > Network and System, `write_web_ini`, keeping the file's mode, on Windows its DACL `BFF_INI_SDDL`) | `pai-bff` (`bff/src/listen.rs`), manager and `pai web` (`core/src/bff_cfg.rs`) | kept | `bff_cfg.rs`, `xtask/src/linux/system_files.rs` |
| `manager.ini` | INI, `[Node]`: `ModelsDir`, `EnginePorts`. Not shipped by any package; missing means the defaults | manager, when it first writes a node setting (the fill of section 4, or Settings) | manager, `run-instance` (`launch.rs`); `pai` through `ModelsDir()` | 0644 | `node_config.rs`, `node_settings.rs`, `service.rs` `write_manager_ini` |
| `model-profiles.ini`, `model-tags.ini` | Made by the manager's first start since NB9e (ARCHITECTURE.md "Engine-neutral model profiles"). The model profiles' neutral records, `[<id>]` with `display-name` and the neutral keys only; the node's model profile tags, as the engine files' were. Not shipped by any package; the first record is the migration's (section 4): its presence is what says the tree is migrated (`record_mode`) | manager only (`UpdateModelProfile`, create, copy, delete, rename, tags, the prepare, the migration, `WriteFile` of the record once it exists). On macOS `pai` (designed, NB9d: `model-profiles.ini` in the per-user config folder) | manager (the view of every pool reader, the renders), `run-instance strata`, clients through `ReadFile` | 0644 | `core/src/model_pool.rs`, `manager/neutral.rs`, `service.rs` `record_mode`, `tags_file_in` |
| `gateway.ini` | INI, `[Gateway]`: `Listen`, `Bind`, `Port`, `Source` (`manager`) and the keep-alive and limit keys; the nine keys of the engine switching (SW, 2026-12-23): `SwitchStay`, `SwitchIdle`, `SwitchCooling`, `SwitchClose`, `SwitchStop`, `SwitchStart`, `SwitchWait`, `SwitchHeld`, `SwitchRetryAfter`, which the manager reads live and the gateway only checks (defaults and ranges: `gateway_cfg::SWITCH_KEYS`). Shipped as a conffile; on Windows by the framework's MSI, never overwritten and kept by an uninstall (GW8g) | the gateway package (default), the manager through Settings > Gateway | `pai-gateway` (`gateway/src/main.rs`), the manager (its address, the settings' read, the `Switch*` keys at each report and round), `core/src/gateway_cfg.rs` | package's | `gateway_cfg.rs`, `xtask/src/linux/system_files.rs` `gateway_config` |
| `gateway-keys.ini` | INI, one section per key id: `Name`, `Sha256` (the hash only), `Created`, `CreatedBy`. At most 64 sections | manager only (`CreateApiKey`, `DeleteApiKey`) | manager; the gateway receives the records through the manager (`gateway/src/manager.rs`) | 0600 (Windows `SECRET_FILE_SDDL`) | `manager/api_keys.rs`, `core/src/api_keys.rs` |
| `hf.ini` | INI, the node's Hugging Face account record: the access and refresh tokens and their expiry | manager (`SetHfToken`, refresh, `ClearHfToken`) | manager | 0600 (Windows `SECRET_FILE_SDDL`) | `service.rs` `HF_INI_FILE`, `write_hf_files` |
| `hf-token` | INI, `[Hf]` `AccessToken` and `ExpiresAt`, for the download child and the instances | manager, with `hf.ini` | the download child (`download.rs` `node_hf_token`) | 0640, group `private-ai` | `service.rs` `HF_TOKEN_FILE` |

The core package's removal deletes `hf.ini` and `hf-token` (`system_files.rs`).

**Machine data**. Linux, then Windows:

| Data | Owner and writer | Readers | Source |
| --- | --- | --- | --- |
| The service user's home `/var/lib/private-ai`: 0751 `private-ai` (tmpfiles `:` mode, applied only when created; the core's postinst adds `o+x` to an existing one) | the packages | traverse only | `xtask/src/linux/system_files.rs` `core_tmpfiles` |
| The instances' data root `/var/lib/private-ai/.local/share/private-ai`: 0750 `private-ai`, the instance unit's `StateDirectory=` with `StateDirectoryMode=0750`, which systemd re-applies at every instance start ([systemd.exec(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html), "StateDirectoryMode=") | systemd, the instances | the instances, root | `system_files.rs` (the `llama.cpp@.service` text) |
| Models folder: `/var/lib/private-ai/models` (default), or `manager.ini` `[Node] ModelsDir`. Windows `%ProgramData%\private-ai\models`. Its subfolders hold the model files; `.hf-staging` (pai's downloads) and `.pai-downloads` (the manager's partials) sit in it. `strata/` is Strata's subtree (built, S8d1 to S8d6 and S8d8; S8d7, a real prepare on the node, not run): the prepare passes `--data-dir <ModelsDir>/strata --models-dir <ModelsDir>/strata/models`, and Strata's installer lays it out (`models/<family>/prepared/<quant>/` with the trunk view, the expert profile and the MTP runtime; `packs/<tag>/`; files it downloads, `<file>.part` and `<file>.part.chunks` while partial), written by the prepare's child as `private-ai`, read by Strata instances through the paths the Strata model profile names; never written by the llama.cpp job nor read by `adopt_cache`. A discard (no job running) removes only the `*.part` and `*.part.chunks` regular files under it, no link followed, at most 32 levels deep (`strata_prepare.rs` `discard_strata_leftovers`). A plain delete of a Strata model profile leaves its prepared files (`strata-delete-files` refuses a delete with files). A server profile's `ModelsDir` is not read under the manager | the manager's download job, run as the instance account; Linux 2775 `private-ai:pai` with a default ACL `d:group:pai:rwx` (tmpfiles); outside the 0750 data root so a `pai` member reaches it | every llama.cpp instance (`LLAMA_CACHE`, `launch.rs`); Strata instances through their model profiles' file keys; the manager's GGUF header reader (`ModelInfo`, for Strata the `native` file, SG1); the llama.cpp delete with files keeps any file a Strata model profile names under a `FILE_KEYS` key, shard by shard, and names it in `kept` (S8d8) | `paths::default_models_dir`, `hf_download.rs` (`STAGING_DIR`, `PARTIALS_DIR`), `system_files.rs` `core_tmpfiles`, `remove_files.rs` `strata_named` |
| Strata job folders' parent `/run/private-ai-strata-scan` (Linux, tmpfs, emptied at boot): root, 0755, made by the manager on first use one component at a time; the walk to it refuses a link, a non-directory, a component not owned by root, and one writable by group or others unless sticky (`strata-scan-why-unsafe`). Not under the data root, which `private-ai` owns and could rename a link into. Tests: `<PRIVATE_AI_DATA_ROOT>/strata-scan-parent` | the manager (root) | the manager | `paths::strata_scan_parent`, `manager/strata_scan.rs` `ensure_parent`; ARCHITECTURE.md "Strata as the second engine" section (7), decision 3 |
| Strata scan job folder (S8d2, built): `<parent>/scan-<32 hex>/` with `home/` (the child's `HOME`) and `state/` (its `XDG_STATE_HOME`: Strata's scan cache), one per scan, a random name created exclusively, each 0700 and handed to `private-ai` by `fchown` on an `O_NOFOLLOW` descriptor; the child's cwd; `STRATA_INSTALL_DIR` is the backend's package folder, not this one | made by the manager, written by the scan's child as `private-ai`; removed (`remove_dir_all`, no link followed) after the child's process group is killed and reaped, on every path | nobody: the answer is the child's stdout | `manager/strata_scan.rs` `JobFolder` |
| Strata prepare job folder (S8d3, built f4b8b3da): `<parent>/prepare-<32 hex>/`, made as the scan's (same parent, same rule), and also the child's `STRATA_INSTALL_DIR`, so Strata's per-user state (settings, scan cache, provenance ledger, logs) and the run config it writes live there; the large files go to `<ModelsDir>/strata/` (`/run` is a tmpfs; S8d7 confirms nothing large lands here) | the job's child as `private-ai`; removed once the group is reaped and the run config read; a `prepare-*` folder left by a manager that died mid-job is removed by a discard or at boot | the manager reads the run config named by the child's `done` line, once, canonically inside the folder, at most 1 MiB; from it only the file keys, `tokenizer`, `arch` and `shape`, each path canonical under `<ModelsDir>/strata/` or one of the given GGUF files, else `strata-placed-path-refused` and nothing written (`pai_core::strata_prepare`) | `manager/strata_prepare.rs` (`read_run_config`, `write_profile`, `discard_strata_leftovers`); ARCHITECTURE.md "Strata as the second engine" section (7), decisions 3, 5 and 7 |
| Strata runtime folder `/run/strata-<id>/` (the unit's `RuntimeDirectory=strata-%i`, 0700 `private-ai`, removed by systemd at stop; also the engine's `XDG_RUNTIME_DIR`) holding the render `run@<id>.json`, 0600, rewritten at each start. Tests: `<PRIVATE_AI_DATA_ROOT>/strata-run/<id>/` | `run-instance strata <id>` as `private-ai` (`strata_instance_launch`), before the exec; a refused render fails the start with nothing written | the Strata server (`serve --profile`) | `paths::strata_run_config`, `manager.rs` `strata_instance_launch`, `strata_package.rs` `instance_unit` |
| The gateway's request log. Linux: the journal. Windows (GW8c, GW8g): `%ProgramData%\private-ai\gateway\private-ai-gateway.log`, one JSON object a line with `time`, 10 MiB, then `private-ai-gateway.previous.log`. It holds client addresses: users have no access | `pai-gateway` as `NT SERVICE\private-ai-gateway`; the folder and its rights are the MSI's | administrators; the observer, for the signed-in members of `pai` the bff asks for | ARCHITECTURE.md "The gateway on Windows (GW8)" |
| Upgrade record on Windows, `%ProgramData%\llama.cpp\instances.running`: the names of the running `llama.cpp_*` services, written by llama.cpp's MSI before it stops them, deleted after it starts them. Always left fresh: empty when none runs, the names of an interrupted run kept with the present time (the first upgrade from an older package still runs that package's script, which writes it only when one runs). The manager reads it as the Linux record below, with the same 30 min, which also bound a record a rolled-back install left. Strata's MSI keeps its own, `%ProgramData%\private-ai\strata\instances.running`, by its `msi-strata-*` scripts (S10f7; the MSI is not packaged yet), and the manager reads both (`paths::strata_upgrade_record`) | `installer/msi-stop-instances.ps1`, `msi-start-instances.ps1` | `msi-start-instances.ps1`, the manager (presence and modification time only) | the same scripts, `paths::llama_upgrade_record` |
| Upgrade record `/run/llama.cpp.instances` (Linux, tmpfs): the instance units the llama.cpp package stopped and will start again, empty when none ran. While it is there and less than 30 min old, no engine is switched. Tests: `<PRIVATE_AI_DATA_ROOT>/run/llama.cpp.instances` | the llama.cpp package's scripts (root), removed after they start the units | those scripts, the manager (presence and modification time only) | `paths::llama_upgrade_record`, `xtask/src/linux/system_files.rs` `RECORD`, `manager/engine_sync.rs` `upgrading` |
| Strata engine log `state/<id>/strata.log` under `paths::instance_state_dir()` (the render's `log`), the previous non-empty one moved to `strata.previous.log` at each start (a failed move is `strata-log-move-failed` and the start fails); the server's own lines go to the journal of `strata@<id>`. The unit also points the engine's `XDG_STATE_HOME` at `state/<id>` | the Strata engine as `private-ai`; `run-instance strata` moves the old one | no code of ours reads either file yet; the journal through `journalctl`, the observer and the bff's log routes (the unit by engine, S7b) | `strata_cfg::render_run`, `manager.rs` `strata_instance_launch`, `engine.rs` `unit` |
| Slot snapshots of an instance: `<model>.llamastate`, `<model>.llamastate-partial` while written, `<model>.llamastate-from` (the sidecar), in the profile's `StateDir` or, unset, `paths::instance_state_dir()/<id>`: Linux `/var/lib/private-ai/.local/share/private-ai/state/<id>/`, Windows `%ProgramData%\llama.cpp\state\<id>\` | the instance's account, at its stop (`ExecStop=`) and the manager's save | the restore at the instance's start; the default folder `state/<id>` is removed with the instance (`remove_instance`, below), a profile's own `StateDir` never | `paths::instance_state_dir`, `launch::with_instance_defaults`, `slot_save.rs` (`STATE_EXT`, `PARTIAL_SUFFIX`, `sidecar_name`) |
| An instance's launch record `applied`: `paths::instance_state_dir()/<id>/applied` (Linux `/var/lib/private-ai/.local/share/private-ai/state/<id>/applied`, Windows `%ProgramData%\llama.cpp\state\<id>\applied`), plain text, up to three lines: the lowercase-hex SHA-256 of what the launch applied (llama.cpp: `models@<id>.ini` then `launch@<id>.ini`; Strata: the digest of the launch's inputs, `strata_cfg::inputs_digest` (SD1; SA1 wrote the render's), so the learnt `expert-profile.bin` never moves it), the host passed as `--host`, the port passed as `--port`; one line (the digest alone) from an install before 13f or when the render holds no address. From SH7, after line 3 (2 and 3 empty with no address): `version <engine version>` and `model <Shadow id> <settings hash> <served name>` for each model launched, what names a running engine in the speeds' history. Strata's record built in SA1 and SA2 (ARCHITECTURE.md "Strata as the second engine" section (10)) | the instance's account at each launch, before the engine starts, fail-soft (`service::write_applied`; Strata: `strata_instance_launch`) | the manager: the drift (`applied_digest`; llama.cpp's `pending_restart` and `pair_moved`, Strata's `strata_pending_restart` on its rows) and the gateway rows' launched address while running (`gateway.rs` `launched_address`: llama.cpp's while pending restart, Strata's while Active); removed with the instance (`remove_instance`, both engines, with its folder); every read with `O_NOFOLLOW` (`read_applied`, the digest and the address alike): a link reads as no record | `service.rs` `APPLIED_FILE`, `applied_file`, `write_applied`; ARCHITECTURE.md "The address of an instance pending restart" |
| Strata instance's learnt expert profile (built, S8a: ARCHITECTURE.md "Strata as the second engine" section (9), decision 6): `state/<id>/expert-profile-<model profile id>.bin` under `paths::instance_state_dir()`, one per model profile, only while the Shadow on sets `expert-profile-learn = on` | the Strata engine as `private-ai` (`--expert-profile-save`, which the render passes): by default every 10 minutes between requests and at quit, and nothing when the GPU caches hold every expert (source: the engine's help text, `--expert-profile-save` "on QUIT and every --expert-profile-save-every MIN minutes (default 10; 0 = on QUIT only) between requests", Strata engine 0.1.83 hip; and this node's `strata.log`, 2026-12-17, "every expert in the GPU caches (10240 of 10240)") | the same instance's next render, as `--expert-profile` when it is a regular file (no link followed), else the model profile's `expert-profile` (the seed); removed with the instance's folder. An earlier install's `expert-profile.bin`, one per instance, is neither read nor deleted | `strata_cfg::render_run` |
| The removal of an instance's default state folder `paths::instance_state_dir()/<id>` (both engines: snapshots, `applied`, Strata's `strata.log`, `strata.previous.log` and `expert-profile-<model profile id>.bin`) | the manager's `remove_instance`, for a stopped instance, after its launch files and before its record section: a link there is unlinked, never followed; a missing folder is no error; any other failure is `Io` and keeps the record section, so the removal can be retried | none after | `service.rs` `remove_instance` |
| Instance log: Linux the journal of `llama.cpp@<id>` (Strata: `strata@<id>`, above); Windows `%ProgramData%\llama.cpp\logs\llama-server@<id>.log`, the previous run's non-empty log moved to `llama-server@<id>.previous.log`, each beginning with its launch line (`service::say_launch_at`, OW5). Strata on Windows: `%ProgramData%\private-ai\strata\logs\strata@<id>.log` and `strata@<id>.previous.log`, moved the same way; from ST1 (designed 2026-12-26, not built: ARCHITECTURE.md "The observer on Windows" (5b)) it too begins with the launch line, with `at` and no stamp, and every other line is `<UTC time with microseconds, 27 characters> <text>`; before ST1, the server's bare lines | the instance | `journalctl`, the observer, the bff's log routes | `paths::instance_log`, `manager/windows.rs` `previous_log` |
| Instance run and boot state | systemd (`llama.cpp@<id>`, `strata@<id>`), the SCM: no file of ours (a new instance starts disabled); on Windows, only while an update of the framework has its services deleted, `config\instances.boot`: the names of those that start with the system, one per line, decided service by service (one whose start type cannot be read keeps what the file said of it) | the manager (`Status`, `BootEnabled`) | `service.rs` |
| Manager action log: Linux the journal of `private-ai-manager` (its stderr); Windows `%ProgramData%\private-ai\logs\private-ai-manager.log` (one line per action) | the manager | operators, the observer | `manager/action_log.rs` (`MANAGER_LOG_FILE`) |
| Web service log: Linux the journal of `private-ai-bff`; Windows `%ProgramData%\private-ai\web\private-ai-bff.log`, its standard error, moved to `.previous.log` when it holds 10 MiB at a start | the bff | the observer | `paths::web_log`, `core/src/service_log.rs` |
| Observer's own messages: Linux the journal of `private-ai-observer`; Windows `%ProgramData%\private-ai\observer\private-ai-observer.log`, moved as the web's | the observer | administrators | `manager/windows/entry.rs`, `core/src/service_log.rs` |
| Observer history: `/var/lib/private-ai-observer/metrics.db` (Linux, the observer's `StateDirectory=`, 0700 `private-ai-observer`); Windows `%ProgramData%\private-ai\observer\metrics.db` | the observer | the observer | section 3.2; `observer/store.rs`, `system_files.rs` |
| Installed versions: `/usr/share/private-ai/<engine>/versions/<package>` (Linux, `<engine>` `llama.cpp` or `strata`, one file per engine and runtime package, each owned by its package; `PLAN.md` step 50, designed, not built: llama.cpp's runtime files ship in `llama.cpp` and count only while `/usr/lib/private-ai/lib/<sdk>` resolves); Windows `<InstallDir>\share\versions\` in llama.cpp's MSI. First line: the package's version | the packages | the bff (`pai_core::versions::installed`, at each request); the manager (`known_engine`: the `strata` file; `engine_has_rocm`). Strata's runnable backends are not read here but from `/opt/strata/<backend>/bin/strata` (`strata_installed_backends`): ARCHITECTURE.md "Strata as the second engine" (1), "Two readers" | `core/src/versions.rs`, `bff_cfg::versions_dir_of` |
| llama.cpp's supported architectures: `architectures.txt`, one `general.architecture` name per line in the order of `LLM_ARCH_NAMES` in the clone's `src/llama-arch.cpp`, `(unknown)` dropped, `clip` kept (a dummy architecture an mmproj GGUF reports). Linux `/usr/share/private-ai/llama.cpp/architectures.txt`; Windows `<llama.cpp InstallDir>\share\architectures.txt` (llama.cpp.wxs harvests `share\**`); macOS `/opt/llama.cpp/share/architectures.txt`. Owned by the engine's package, which revisions to `+pai4` for it | `xtask package llama.cpp` (`common/architectures.rs`, from the build's clone) | the manager, to tell a model whose architecture the installed llama.cpp does not know (LA3, planned, not built); `pai_core::paths::llama_architectures_file` and `engine::architecture_known` read it | `xtask/src/common/architectures.rs`, `paths::llama_architectures_file_in`, `engine::architecture_known` |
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
  Strata's two lists (`strata_cfg.rs` `MODEL_KEYS`, `SHADOW_KEYS`) share only the name key
  `display-name`; a key outside its list is refused (`model-profile-unknown-key`, `server-unknown-key`),
  and since SH2a a key that would emit an engine flag the model's `shape` does not take is refused
  (`strata-shape-key`, `strata-kv-value`) at the create, at a pool write and at the render, but not
  at a configuration's save (`strata_cfg::entry_values` cannot see the shape).
- **Strata's render** `run@<id>.json` (`strata_cfg::render_run`): JSON, its keys in one fixed order
  written by the code (never a JSON map's order); `model_name` is the Shadow's `display-name`, else the
  original's, else the original's id; no `api_key`, no `env`. With `expert-profile-learn = on` it saves
  to and, when that is a regular file, reads `state/<id>/expert-profile-<model profile id>.bin`. Its inputs' digest
  (`strata_cfg::inputs_digest`) is what Strata's `applied` records.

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
observer unit's `StateDirectory=`, mode 0700, `xtask/src/linux/system_files.rs`); on Windows in
`paths::observer_dir`. One table:

- `buckets(series TEXT, tier INTEGER, slot INTEGER, start INTEGER, min INTEGER, avg REAL, max INTEGER,
  count INTEGER)`, primary key `(series, tier, slot)`, `WITHOUT ROWID`. Each row is one stored bucket
  of the node's history, `count` 0 a gap; a commit replaces the rows of the slots it writes.
- Series (`node_sample::valid_series`, at most 132): `cpu`, `ram` and one `vram:<pci>` per card with a reading and, since `PLAN.md`
  step 46 (ARCHITECTURE.md "GPU use, temperatures and the 5-minute charts"), `gpu:<pci>` (per mille), `gpu-temp:<pci>`,
  `vram-temp:<pci>`, `cpu-temp` and `ram-temp` (whole degrees Celsius), a missing reading storing no sample. New rows in the
  same table: no migration, every stored bucket kept; about 142 KB a series.
- Tiers, fixed in code (`node_sample::TIERS`, 720 buckets each): 5 s (1 h), 20 s (4 h), 2 min (24 h),
  15 min (7 days), 1 h (30 days). At a restart the tiers come back from the store, a bucket past its
  tier's retention or after the restore's wall time dropped.
- One commit every 60 s (`COMMIT_EVERY_S`), none at stop: up to a minute is lost at each stop. The
  observer's own process is the only writer and reader.
- A file that is not a database, has another table schema, or fails `quick_check` is set aside as
  `metrics.db.bad` and replaced. A missing or failed store reads as an empty history; it never stops
  the observer (`store.rs` header).
- Busy timeout 250 ms; page size 1024 for a new store; journal size limit 1 MiB.

**The engines' speeds** (SH3 built 2026-12-23, 6feac0af, `observer/speeds.rs`, `pai_core::speeds`; SH4, the reads, `observer/history.rs`, and SH7, the marks, built 2026-12-23; ARCHITECTURE.md "The history of the engines' speeds, and the live charts"; the reasons are there). Three tables more in the same file and the same
one-minute transaction, a fourth with SH7. An older observer ignores them; each one's schema is checked as `buckets`' is.

- `speed_series(id INTEGER PRIMARY KEY, config TEXT, instance TEXT, engine TEXT, name TEXT, first INTEGER, last INTEGER)`, unique on (`config`, `instance`): the Shadow's id, the instance's id, the last served name, the first and
  last answer. At most 128; one more removes the one with the oldest `last`, its rows with it. A rename of the Shadow or the instance keeps the row; a removal of either leaves it until its last row expires.
- `speeds(series INTEGER, tier INTEGER, start INTEGER, prompt_tokens REAL, prompt_s REAL, cached_tokens REAL, gen_tokens REAL, gen_s REAL, prompt_ctx REAL, gen_ctx REAL, answers INTEGER, untimed INTEGER)`, primary key
  (`series`, `tier`, `start`), `WITHOUT ROWID`. Sums, added to at each commit; a speed is made at the read, tokens over seconds. A step with no work has no row. An index on (`tier`, `start`) serves the expiry. Real numbers, because an answer is shared among the steps it lasted;
  `cached_tokens`, `answers` and `untimed` go whole to the step of its end.
- Tiers: the five above and 1 day for 366 days (UTC). An expired row is deleted at a commit.
- `speed_cursor(id INTEGER PRIMARY KEY CHECK (id = 1), cursor TEXT, at INTEGER)`: the journal position (and its line's time in microseconds, used when the journal has dropped that entry) up to which the gateway's lines are in the sums, written in their transaction: no line lost, none counted twice. Without the row the observer reads the last 30 days again,
  into empty tables: cursor and sums are only ever dropped together.
- `speed_marks(series INTEGER, at INTEGER, engine_version TEXT, settings TEXT)`, primary key (`series`, `at`) (SH7): the values at the series' first answer, which is no mark, then at the first answer after each change of either; a mark's kind comes from comparing a row with the one before. Rows older than a year go, but the newest of them stays, as the value to compare with.
- `speed_spans(series INTEGER, at INTEGER, prompt_tokens REAL, prompt_s REAL, prompt_ctx REAL, gen_tokens REAL, gen_s REAL, gen_ctx REAL, answers INTEGER)`, primary key (`series`, `at`), `WITHOUT ROWID` (SH10a, built 2026-12-23, installed the same day at 22:33): the sums, of the same meaning as `speeds`', of the answers given under the values of the `speed_marks` row of the same key. Only answers with usable timings whose line carries `settings`; `answers` counts them.
  Written in the cursor's transaction, removed with its mark. A store without it is given it empty, and nothing is counted back into it: the newest mark gets its row with the first new answer of its stretch, an older mark without one has no known sums. It is no part of a time step and does not age with the tiers.
- The past (SH9, built 2026-12-23, run on this node the same day for three of its four ties and on 2026-12-24 for Qwen4's; the program was then removed): a run added to `speed_series` and `speeds` the answers before the first line with `config`; no table changes. A series whose `first` is before that line is a recovered one, which is what stops a second run. Its copy of the store, `metrics.db.before-sh9`, lies beside it until the operator removes it.
- **Designed, not built (SH11, ARCHITECTURE.md (11) of that section)**: the source becomes the engines' journals. No table above changes, and no row of them; `speed_cursor` goes on, over the engines' and the gateway's lines read together, and one table is added, given empty to a store without it:
  `speed_runs(run TEXT PRIMARY KEY, instance TEXT, engine TEXT, last INTEGER, state TEXT)`. `run` is systemd's invocation id, one for each start of an instance; `last` the second of its last line; `state` JSON: the time of its first line (the newest run of an instance is the one that began last), what its launch line said (version; for each model configuration, settings, served name, use), the served name on each child port (at most 64), the open requests' counters (at most 64), whether Strata's `speeds` start line was seen (`started`), and, from SH11c, how many timed answers the gateway told since the last one read from the journal (`unread`). On Windows (OW5) `run` is the instance's id and the launch's time in hex, and `state` also has `file`: the bytes of the run's log file read so far and when the process on each child port started; the cursor of `speed_cursor` is then the word `files`.
  Written in the cursor's transaction. A run goes when a newer one of its instance is there and it has been silent for 10 minutes (on Windows, not while its log file is there, nor in a minute in which a file was not read to its end); the newest of each instance stays however old, and is there from its launch line, before any answer; at most 128, the most silent first. Invariant: an answer counts from one source, the engine's journal when its instance's newest run speaks for itself, else the gateway's line. A lost store finds the runs again in the last 30 days of the journal; for one launched before that the gateway's lines count until its next start.
- Never in it: text, a key or its id, a client, a single ended request's row.

The last 5 minutes of the live charts are not here: they are in the gateway's memory and end with its process (with SH11e, not built: made from the journal when asked, kept nowhere).

### 3.3 No other store

- `pai-bff` writes no file: `crates/bff/src` (outside tests) has no `fs::write`, `File::create`,
  `OpenOptions` or `create_dir_all`. Its web sessions are in memory, lost at a restart; its node data
  comes from the manager.
- `pai-gateway` keeps no store. Its configuration and key records come from the manager.
- The manager's download jobs (llama.cpp downloads and Strata prepares) are in memory: a row's
  `engine`, `phase`, `shadow`, `source` and `shadow_name` (`pai_core::client::DownloadJob`) are not
  re-read after a rename and are lost at a restart.
- `pai strata import <conf>` (S8) writes no file of its own: it reads the conf and its `PROFILE` run
  config read-only, as the invoking user, drops the API key at the parse, and makes the server, model
  and instance profiles, the Shadow and the instance through the manager's verbs, undoing them in
  reverse on a failure (`pai_core::strata_import`, ARCHITECTURE.md "Strata as the second engine" (9)).
- `pai-manager` uses SQLite only in the observer (`observer/store.rs`). `crates/app` uses it for the
  benchmark database (`bench/db.rs`).

## 4. Migrations

The manager's start runs `start_up` (`service.rs`), called by `dbus::serve` on Linux and by
`windows::entry` on Windows; steps 1 to 6 run there in this order, at every start, and each one finds
nothing to do or changes only what is still in the old shape. Step 7 runs after the service answers.
Steps 8 and 9 are `pai`'s, not the manager's. Every step reads and writes llama.cpp's folder only;
Strata's folder is never migrated (nothing older than the manager ever wrote it; step 32's split below will, once switched on), and step 3's map
draw only skips the ids Strata's folder holds (`rekey.rs`).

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

**Built, switched off until NB9e** (`migrate_neutral`; ARCHITECTURE.md "Engine-neutral model profiles", design point 10,
slice NB4, and "The first migrating start"): a step after
step 4, before step 5, splits both engines' `models.ini` into the record `model-profiles.ini` of the framework's folder
(`display-name` and the neutral keys, `temp` and `repeat-penalty` renamed `temperature` and `repetition-penalty`) and the
forms left in each pool; merges the two `model-tags.ini` into the framework's folder and removes them. Backups
`models.ini.pre-neutral` and `model-tags.ini.pre-neutral` first, once. A name two records take: the later (Strata's) gets
`<name>_cp01`, served names unchanged; the step never merges (two profiles of one model become one by hand, once:
ARCHITECTURE.md, the section's point 11). An id in both pools stops the step with nothing written. Re-stamps an
instance's `applied` digest only where the new render parses to the same sections, keys and values as the old one.
Resumes after a crash, idempotent. Not to run after a failed step 1 or step 3 (NB9b), and step 3's map then renames the
record's sections too. Runs on Linux and Windows; on macOS `pai` runs the same split on the per-user files (designed, NB9d).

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
   `gateway-keys.ini`, `hf.ini` and `hf-token` are written by `crates/manager` only, and so are
   Strata's five files in `/etc/strata/` (section 2.1); `bff.ini` and
   `gateway.ini` by the manager and their package's first install. `pai` and `pai-bff` reach them
   through the manager (`crates/README.md`, "Through the manager"). A package copies a shipped default
   only when the file is missing (the server file and the pool only while `instances.ini` is too);
   the `strata` package ships none. The one instance file not the manager's is Strata's render
   `run@<id>.json`, written by `run-instance strata` as `private-ai` in the instance's runtime folder.
2. **Ids follow section 1.** Each draw skips the ids listed there, in both engines' folders; a Shadow
   id is none of a model profile's, an instance profile's or another Shadow's, the Shadow a Strata
   prepare adds included. A generated id is 8
   lowercase hex digits.
3. **Names are unique** ignoring case: per kind per engine for profiles, on the node for instance
   labels (judged in both records by a rename, in the create's own record by a create), per instance
   profile for Shadow names (section 1). A Shadow's original changes only through
   the entry save (step 44, ARCHITECTURE.md "Changing the model of a Shadow", judged as
   invariant 5); its name likewise, judged by the same rules (step 34).
4. **The port of an engine belongs to one instance of the node**, whatever the host (`AddressInUse`,
   `service.rs`); a label never has the form `<engine> :<digits>` (`instance-bad-label`).
5. **Every Shadow's `same-as` names a model profile section.** Enforced at creation and when the entry save changes it
   (`no-model-profile-named`): the add's original must match a `models.ini` header exactly, letter case
   included (`pool_names_exactly`, in the instance profile's own engine's `models.ini`), though its id
   draw skips a section in any letter case (`instance_profile_id_taken`, section 1); by step 4 (which prunes a dangling Shadow at the next start), and by the
   render, which skips a Shadow whose original is absent (`assign.rs`). A Shadow switched off still
   names its original: it keeps every key and its name (still taken in its profile), still counts in
   `usedBy` and still blocks the original's delete (designed 2026-12-16).
6. **Nothing in use is deleted.** A model profile with a Shadow (`model-profile-assigned`, listing the
   holders), a server profile an instance runs through its instance profile (`ServerProfileInUse`,
   `record_holder`), and an instance profile an instance runs (`InstanceProfileInUse`) are refused,
   each in its own engine's files; an instance is removed only when stopped (`service.rs`). A Strata
   model profile is never deleted with its files (`strata-delete-files`), and the llama.cpp delete with
   files never removes a file a Strata model profile names (S8d8, `remove_files.rs` `strata_named`; an
   unreadable Strata pool refuses the delete).
7. **An engine never sees a profile id** (section 2.2, with its one hand-edit gap).
8. **A key is either a placement key or a model profile key**, never both (section 2.2).
9. **The server file of a re-keyed profile is removed only after its new file has a `Name`**
   (`rekey.rs`, `apply_map_at`).
10. **A bench run is recorded whole or not at all**, and its credentials are dropped (section 3.1).
11. **A gateway key is stored as its hash only**; the create answers the key text once and nothing
    keeps it; at most 64 keys (`api_keys.rs` `MAX_KEYS`, `api-keys-full`).
12. **Secrets are not world-readable**: `hf.ini` and `gateway-keys.ini` 0600, `hf-token`,
    `server@<id>.ini` (both engines) and `launch@<id>.ini` 0640 group `private-ai`, Strata's
    `run@<id>.json` 0600 `private-ai` (`write_hf_files`, `api_keys.rs`, `file_mode`,
    `strata_instance_launch`). No Strata file holds an API key: none is a key of any list, the render
    writes no `api_key`, and the import drops it at the parse (`strata-import-*` refusals name keys,
    never values).
13. **The observer's store never stops the observer**; a bad store is set aside (section 3.2).
14. **No file names an environment variable.** What the framework adds to an engine's environment is
    the closed list `launch::env_vars` derives from typed `[Server]` keys of the server profile (one key
    per variable, `MoeCacheDirectIo` built 2026-12-16, cf299bd3), plus `LLAMA_CACHE` and `HF_TOKEN` set by
    `launch::instance_command`; a key's value is judged by `checks::server_file` before the manager
    writes it. Strata: no key of its lists names a variable and the render writes no `env`; the unit's
    `XDG_RUNTIME_DIR` and `XDG_STATE_HOME` are fixed in `strata@.service`; an import refuses any `env`
    member but `STRATA_PLE_AUTO_RAM`, mapped to the Shadow key `ple-io` (`strata-import-env`).
