---
name: architect-playbook
description: How the architect designs this project's components, interfaces, trust boundaries and deployment, and the pitfalls met so far. Use when designing or reviewing a change to them, or editing ARCHITECTURE.md or DATA-MODEL.md.
---

Rules are in `AGENTS.md`. Format of this file: `AGENTS.md`, under "Skills".

## How to

### Before designing, and when reviewing a slice

- Read `PLAN.md` step 10 (the bff's decisions, with their dates) before designing anything the web UI touches.
- Before inventing a framework key for `models.ini`, grep llama.cpp's `common/arg.cpp` for a native option (`--tags`, `--alias`): a key llama.cpp already reads is not a new one.
- Write the design in `ARCHITECTURE.md`, then update the drawn views ("Drawn views").
- A change to an entity, an id rule, a data file, a database table or a start-time migration also updates `DATA-MODEL.md` (you own it, user 2026-12-16); `ARCHITECTURE.md` links it rather than repeating it.
- When a slice removes a built feature, update the design record in one pass: the heading status, the design sections, the slice list and the settled-choices paragraph, quoting the user's ruling as the reason and keeping the decision history (S22, 2026-12-15).
- Read each commit with `git show <commit> -- <path>` and the tree with `git diff HEAD -- crates/<x>`; the manager's guarded methods sit around `authorize_as`, `check_principal`, `record_action`, the pipe parser is `manager/pipe.rs` `Request::parse`.
- Check every edge-case clause of the design text against the code, not only the "done when" list: a clause in no done-when item is the one that goes unbuilt.
- Every new reader of an instance's server file goes through `paths::instance_server_profile`, and its test names a server profile different from the instance id; for a render-based check look for an e2e calling `set_model_profile`, not only `write_file`.

### The manager and its protocol

- `pai_core::client::pipe::PipeClient` works over any `Read + Write` stream, so the protocol rides any byte stream without a new client; the server's unknown method answers `BadRequest` and ends the connection, so an additive protocol change needs a version a client can ask first.
- The manager's `Caller` is a transport identity only; a vouched user is `Requester.principal`, carried by `<Method>As` methods: the method name carries it, not an optional field (the pipe parser ignores unknown JSON fields, so an older server would silently run the call as the sender).
- Local version skew between bff and manager needs a broken install (the packages pin every framework package to `-core` at one version, Windows one MSI); `Version` matters only across machines.
- A new refusal is cheapest as a keyed `checks::Refusal` (`ManagerError::Invalid`): it already crosses D-Bus and the pipe. A new `ManagerError` variant needs an arm in `service.rs`, `dbus.rs`, `pipe.rs` and `client.rs`. One rule gets one key; a `*-malformed` key names the route's body.
- The manager serializes every write with its `writing` mutex: a compare-and-swap belongs there, not in the bff. `WriteFileIf` refuses a missing file (`Changed`): a design that may create a file needs the plain write.
- A stop can last minutes (the snapshot save): any caller that stops and then acts on the instance needs a race check; Windows `restart` is asynchronous (`RestartGate`), systemd's `RestartUnit` a queued job. Windows `ScmService::start` and `set_boot_enabled` create a missing service, so a remove must cancel the restart gate first.
- A value the web shell needs on every page must come from a read that asks the manager nothing (`/api/version`): `/api/node` waits on `NodeInfoAs` (10 s cold). A polled read may ask the manager: peek the session and use its identity as the `As` principal.

### The manager's checks

- A value rule judges what llama.cpp's preset reader yields (`RawSection::get`, cut at `;`/`#`): never judge the raw line, a hand-edit then blocks every save; `RawSection.keys` holds the RAW value, only `comment_markers` reads it, and any raw-line rule must exempt lines the file already holds.
- `models_file` sees only `models.ini` as `old` unless given the disabled file; the checks run only on sections whose lines changed, so the switch's two writes rely on `models_disabled_file` / `model_profile_ids_free` letting an unchanged twin through, destination first.
- A render-based check has two write paths (the pool files and `set_model_profile`): `render_of` reads the record on disk, so the second path must render from `text` or it judges nothing.
- Any manager method that BUILDS a line from caller text must judge control characters itself, or a newline injects a section.
- The section rule requires a non-blank `model` (`checks::model_profile_section`); a key list that is a permission rule must be pinned against code, not against a brief (a shared list goes in `pai-core` `checks.rs`; `pai-bff` cannot link `pai-app`).
- A model profile save rewrites the whole section from `ModelProfile`, and every server save renders the WHOLE file from `ServerConfig`: any key a client writes needs a field in the struct that renders it, or a save drops it.

### Config files as llama.cpp reads them

- The last line of a key wins, keys are exact case, a repeated `[X]` header starts the section afresh; `ini::text::replace_key` edits the FIRST line any case, and `ini::line_starts_with_key` matches any letter case llama-server only exact: any "already equal, leave it" shortcut must require the exact spelling.
- The router re-reads the model profile file at `GET /models?reload=1` and after a download, cascades the pool's `[*]` into every profile, unloads a running model whose preset options changed, and refuses an unknown key in `--models-preset`: a model profile's engine is the file that holds it, never a key.

### Instances, profiles and placement

- A new `server@<id>.ini` IS the instance (no create method, no remove; Windows `sync` deletes orphans at start); two pools per engine; an instance is its section of `instances.ini`; a per-engine directory is the engine, so cross-engine mismatch checks are structural.
- "Is this model profile served on that instance" has one rule, `pai_core::assign`: the bff derives `effective`, `restart` and `running` from it, never from the global switch alone.
- On Linux `run-instance` execs llama-server (stop needs `ExecStop=` for `$MAINPID`); on Windows `instance_main` stays the parent and kills the child. A value the running server uses is in its argv; the server file may already be ahead of it.
- The shipped `server@default.ini` files differ per OS (Linux sets `ModelsDir`, Windows neither): a change to an instance default moves `default`'s folders only where the key is unset. Snapshots are named by model stem, so a shared state folder collides.
- `server@<id>.ini` needs `control` to read: anything the session-free Overview shows from it needs an unauthenticated manager call. `ModelsDir` reaches llama-server only as `LLAMA_CACHE`.
- Placement: the router overlays its own argv on every model's preset after the `[*]` cascade, so a server-profile flag beats any model profile key; `--device` is parsed at start (unknown name exits); `--fit` is on by default; `tensor-split` is positional.
- Device keys: `parse_device_list` splits on `,` with no trim, refuses CPU, takes `none` alone, matches names case-insensitively; `tensor-split` splits on `[,/]+`, throws at 16 entries; `-ot`'s device is an exact buffer-type name among EVERY device, so it can escape a server profile's `Devices`: the user chose a hard bound, `model-profile-device-outside` (2026-11-21), any new device-naming model key must join `devices_outside`.
- Model profile tags live in the manager's record `model-tags.ini`: a record keyed by profile id needs a prune after every pool write and the renamer carrying the tags.
- The server document is served at two routes; the bff runs no value checks itself (filters body keys, relays refusals); the fe's type guards ignore extra fields, so additive reply fields let a backend slice land without the fe.

### Memory, devices and the node

- `Shape.kv` is f16 at a context capped at `REF_CTX`; `Shape` has no `block_count` and no expert KVs. The GGUF header reader and `--list-devices` parse are in `pai-core`; `hf_fit::estimate` and the probe are `pai-app`'s, which the manager cannot link.
- `--list-devices` lists one card once per backend: sum only after `gpu_pool`; identical cards differ only by ordinal. `--n-cpu-moe N` loops N times.
- zbus 5.19.0 connections have no method timeout unless built with one: a manager call that can run a cold `--list-devices` needs a bff deadline above the 5 s read.
- Monitoring (findings in ARCHITECTURE.md): no OTel receiver reads amdgpu or NVML; node_exporter's `drm` collector has amdgpu busy, VRAM and GTT but no `mem_busy_percent`; the bff's unit has `PrivateDevices=yes`, so node-side collection belongs in `-core`.
- History tiers must have each step a whole multiple of the previous one, or the fold is not exact.

### The platform: polkit, systemd, Windows

- `pai-bff` runs unprivileged; pam_unix's `unix_chkpwd` verifies only the calling user's own password, so password checks for other accounts go through the manager.
- polkit cannot authorize a user who has no process; for a vouched user the manager checks `pai` itself. Dropping root (checked in sources): systemd sends polkit the `unit` and `verb` for unit jobs (v226+) but no details for `manage-unit-files`, so enable cannot be scoped to a unit; a non-root daemon checks another user's subject only through `org.freedesktop.policykit.owner`; Windows service and pipe calls need no impersonation privilege for what the manager does.
- systemd re-applies `StateDirectoryMode=` to EVERY listed `StateDirectory=` at each start and chowns one recursively: keep shared folders (the models folder, group `pai`) out of it.
- The models folder is created by the ENGINE's packages (Linux 0755 private-ai; Windows ALL SERVICES modify): a desktop download on Linux cannot write it; `/var/lib/private-ai` is 0750, so nothing a `pai` member must reach can sit under it.
- A file the Windows manager creates under `%ProgramData%\private-ai` inherits the MSI's protected DACL, so users cannot pre-create a subfolder to redirect a LocalSystem write; a new folder under bare `%ProgramData%` would not have that protection; the MSI removes the root only when empty.
- Windows service timeouts: preshutdown default 10 s since build 15063, plain shutdown about 20 s, control handler back within 30 s. The bff's unit hardening hides `/dev` and `/usr/lib/modules`, not `/sys` or `/proc/driver`.

### Cross-machine, downloads and the director

- Cross-machine: ARCHITECTURE.md part 2 holds the sources and the CA decisions (user, 2026-11-21: plain 0600 key file, no grace for an expired node, P-256, CA 5 years rotated at 4, no offline root; rustls 0.23 takes CRLs, leaves last 90 days renewed from 30). The user overrode two security recommendations that day: state the exposure plainly and let them choose.
- The user wants one codebase for the director: keep the separation in process, account and files; roles come by subcommand, never by a writable config key.
- Hugging Face OAuth (findings in ARCHITECTURE.md): the device code flow needs no redirect URI; the authorization code flow's redirect must match exactly except `http` loopback; OAuth tokens are revoked by `POST /api/credentials/revoke`; a bad token is 401 even on public repos.
- `hf.rs`'s curl runs with `-L` and takes the endpoint from env: fine for a desktop user, an SSRF lever in a service; `--max-filesize` aborts an unknown-length answer only from curl 8.4.0; the tree answer's `lfs.oid` is the file's sha256.

### Drawn views

- The views live in `docs/architecture/{infrastructure,system}.html`: update them when a component, account, port or route group changes; they always draw the TARGET architecture (no "today" labels inside an SVG, dashed only for proposed designs), what runs now goes in the "Built today" note and the tables' status column.

## Pitfalls
- When Strata import maps `args` and `user_args` to one key, specify and test cross-list override separately from duplicate rejection within each list.
- The edit tool can reject a long `oldString` copied verbatim from a backtick-heavy line; retry with the smallest unique fragment that matches (2026-12-21).
- A run config rendered for strata's `serve` has two arg lists, and a flag whose sizing serve owns (`--ram-gib` in `memory_args`) must go into `user_args`, never `args`: grep the installed Terminal's serve sources for who owns a flag before designing where the render writes it (2026-12-21).
- Before designing work in a service's start, check its start timeout and type, and what the packages recreate when a file is missing.
- An MSI SDDL cannot safely name a group the same MSI creates: use `util:PermissionEx`, applied after `InstallServices`.
- Before removing a config key, check what rebuilds the file from a key list (the bff's `FIELDS`) and what digests its render (`launch@<id>.ini`).
- `llama.cpp@.service` ships in the ENGINE's package, so a unit change deploys only with a llama.cpp install (restarts instances); `TimeoutStopSec` bounds each `ExecStop=` and the post-SIGTERM wait alike.
- A tester's "red tests in the tree" may be only a `todo!()` stub: `git status --untracked-files=all` and grep the method name before reporting what stands.
- Before a slice, grep the tester's error keys and wire fields against the design record: the tests often land first and differ.
- A fixture where the server profile id equals the instance id hides a wrong lookup.
- Script-driven tests of a child process cannot catch a device extension looked up in the instance's Vulkan list: review the child's Vulkan calls by hand.
- `serde_json::Map` iterates in key order unless `preserve_order` is on, and that feature differs per build in this workspace: never let file bytes depend on a JSON object's key order, sort first.
- A manager verb can be built on the service and the bus while the `pai-core` client still answers `()` or lacks it: read the client trait and both transports before calling a route "only bff work".
- A package that copies a missing default into `/etc/llama.cpp` races the manager's migration: ship such files as a pair, copied only on a fresh install (IP8's pair rule).
- The generated-JS polkit matrix is a regression check, not evidence that the installed rule wins on an SSH host: the installed probes stay open until run there (2026-12-21).
- A design record that lists a call sequence needs each step's failure semantics, not just the happy path: systemd's unit-file-loading jobs (`StartUnit`, `RestartUnit`, `StopUnit`) never answer `NoSuchUnit` for an installed unit, its loaded-unit lookups (`GetUnit`, `ResetFailedUnit`) do once gc unloads the unit, so an intent that tolerates absence says so in the record or the sequence breaks only in production, after a real off-then-on (2026-12-21).
- A "hide in use" picker filter must exclude the source's own listing by definition, or every candidate is "in use" and the form empties: pin the exclusion, not just the flag (2026-12-14).
- Check a plan leftover with `git log -S` before designing it; run `ldd` with `LD_LIBRARY_PATH` unset; new Windows folders go under `%ProgramData%\private-ai\`.
- Before a `pai` member may choose a folder on Windows, list what SYSTEM deletes or reads under it: "below this folder" stops being a bound once the caller picks the folder.
- Before closing a "SYSTEM contacts a host" path on Windows, check what a profile's `model` path already lets a `pai` member do; LocalSystem and the virtual accounts are the same computer account on the network.
- When something new can start a unit by itself, list everything that stops a unit meaning to start it again (package scripts, a re-key, sweeps) and give each a hold the starter reads.
- Before letting a reference be re-pointed, list the files keyed by its holder (state folder, snapshots, learnt tables), not only the readers of the configuration.
- On Windows a MajorUpgrade or repair resets a service's start type, and a client of a named pipe checks the pipe's owner: any user can create a free pipe name.
- A served name can belong to two model profiles on two instances: anything joined to a name uses the profile the balance picks (`Table::serving`'s first), not the first row with that name.
- An answer that never ends (SSE) blocks axum's graceful shutdown: a new long-lived route needs the per-socket stop flag. The observer's 16 connections are shared by streams, tails, downloads and metrics.
- A periodic read of an amdgpu sensor restarts the card's 5 s runtime autosuspend: check `power/runtime_status` and `runtime_usage` before polling.
- A rule judged from `power/runtime_usage` also counts our own read in flight: check that a slow read cannot make the card look held.
- When a figure comes from periodic readings, write the delay before the first one shows (two periods at worst), or the page's brief guesses it.
- Before a design polls a route of llama.cpp's router, check whether it is proxied to the child: each GET is a log line, and `/slots` wakes a sleeping model.
- Test package relations with stand-in debs on a scratch root; before moving a version file grep `versions::installed`.
- Per-request counts belong in the gateway's `RequestLine`; a long-lived admin-socket read needs its own places.
- A new value rule on an existing Strata key is checked at the save only on the keys that change. A limit on an engine's stop exceeds both units' worst case. New instance fields go in `InstanceStates` (serde tuples stop at 16).
- A figure two processes share is read by one and told to the other in the call they already make, so a change needs no restart.
- When a time limit becomes a setting, check that raising it cannot revive entries already expired but not yet swept.
- Before designing a channel from the gateway to the observer, consider the gateway's journal line: the observer already reads that journal, and a cursor saved with the figures counts each line exactly once across restarts.
- Before designing a before/after comparison, run it on stretches where nothing changed: the noise decides what is worth storing. Before calling a speed difference a change of measure, compare answers of like tokens read and like context.
- To try a store upgrade on real data, copy the store into a test's `Node` in a worktree of your own; that harness restores no node history, so `buckets` comes out empty.
- Read many units' journals by `SYSLOG_IDENTIFIER` (0.06 s, 30 MB), not `-u 'x@*'` (0.30 s, 272 MB), and check `_SYSTEMD_UNIT` on each line; `_SYSTEMD_INVOCATION_ID` separates an instance's runs.
- When a slice undoes an earlier one, list what goes from `git show <that commit>` and name the tests it had turned round.
