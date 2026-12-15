# Plan

What the user asked for, when work counts as done, and what is left to do, in order. Rules in
`AGENTS.md`, under "Working from this plan".

This plan is not set in stone: the coordinator or the user can change any part of it when needed.

## User requirements

These stay here when met: unlike steps, they are not removed for being done. "Met" means checked as far
as the column says. A requirement still open must be covered by a step.

### Product

| ID | Requirement | State |
|---|---|---|
| R1 | Build llama.cpp (newest release tag, plus `patches/llama.cpp/`) with CUDA, Vulkan and ROCm/HIP on Windows and Linux; every phase a cargo command | Met: release 2.4.0 |
| R2 | Package it: an MSI on Windows, split `.deb` and `.rpm` on Linux, self-contained but for the GPU drivers | Met: release 2.4.0 |
| R3 | The same on macOS, Apple Silicon only (Metal + Vulkan through MoltenVK, split `.pkg`) | Minimal build (Metal only) built, installed and reinstalled on GitHub's macos-15 runner (docs/build-macos.md); Vulkan, the GUI and a model run never run on a Mac |
| R4 | A GUI + CLI configurator (`llama-cpp-config`, becoming `private-ai-config`: step 2) for `server.ini` and the per-model `presets.ini` | Met: release 2.4.0 |
| R5 | Every measurement in `benchmarks/bench.db`, under a versioned spec, public: no credentials, no local paths | Met |
| R6 | Per-GPU and per-model guides where every value traces to a campaign, published as a site | Met, but their figures predate v0.9.0: step 5 |
| R7 | The fastest presets for the test machine's GPUs: port an out-of-tree optimization when its gain pays for its upkeep | Open: steps 4 to 9 |
| R8 | llama-server runs as an OS service per instance (`llama.cpp@<id>` on Linux, config `server@<id>.ini`, a Windows service) managed by the runtime service `private-ai-manager`; the OS starts at boot the instances enabled for it (systemd, the SCM start type), set through the manager, which is what the GUI and CLI talk to (D-Bus plus polkit on Linux, a named pipe with an ACL on Windows); units started by hand stay under its management; the manager owns every check on the config it writes and the GUI is a thin client; later engines (Strata) are to fit the same manager | Open: step 1 |
| R9 | The project is `private-ai-framework`, its executables `pai-config` and `pai-manager` (decided 2026-11-13), with upgrades from the old packages and the user's data carried over | Open: step 2 |
| R10 | The logic is in libraries without a GUI toolkit, used by the CLI `pai` (decided with the user on 2026-11-13 as a GUI and a CLI; the GUI `pai-config` removed by GR, the web UI in its place) | Met |
| R11 | A backend-for-frontend (`bff`) running as a local service beside `private-ai-manager`: the web UI of the configurator (a `fe` it serves) and the benchmark portal over `bench.db` (decided with the user on 2026-11-14); and a gateway, a service and package of its own installable on any machine, with one OpenAI-compatible endpoint and API keys, configured by the manager (one node) or the director (several nodes): it lists the models of every instance, balances requests across the instances that run the same model profile, asks the manager for a model no running instance serves (the manager governs its server's instances: it alone decides whether to stop and start the engines of a declared exclusive group or to block the request), and exposes metrics (user, 2026-12-03) | Open: step 10 |
| R12 | The framework is built and versioned apart from its engines: each engine (llama.cpp today, Strata later) is named explicitly and has its own package at the engine's version, the framework's packages carry only the framework's version and a minimum-version dependency on the engine (decided with the user on 2026-11-14) | Open: step 11 |
| R13 | The director: an optional component, installed on its own server, that governs several `private-ai-manager`s on other machines (nodes) and hosts the models they download (user, 2026-11-21); a bff connected to it also offers the management of the nodes (user, 2026-11-15) | Open: step 14 |
| R14 | A minimal install image (like the appliance images hypervisors ship) with only the node's `private-ai-manager` installed; that manager then installs the packages the node needs (the engines: llama.cpp, Strata). Asked by the user on 2026-11-22, last in the order. | Not started: step 15. |

### How we work

| ID | Requirement | State |
|---|---|---|
| W1 | Test driven, always: tests first, then the code | Applies to every step |
| W2 | Keep it simple | Applies to every step |
| W3 | One agent each for coordination, code, tests and documentation | Met: `.opencode/agents/`, plus the read-only `spec-reviewer` |
| W4 | AI scaffolding as standard as possible, readable by other harnesses | Met: `AGENTS.md`, shared role files, `.agents/skills/` |
| W5 | A maintained plan: closed points removed, evidence in the commit log, so an agent starting from zero knows what to do | Met: this file and `git log` |
| W6 | The coordinator or the user can change the plan when needed | Met: rule in `AGENTS.md` |
| W7 | Each agent has its own skill, saying how it works in this project and the pitfalls met so far, which it can update itself or the coordinator can | Met: `.agents/skills/` |
| W8 | Everything in English; only the conversation with the user may be in their language | Applies to every step |
| W9 | Displayed text in a dedicated file, ready for more languages | Met: `crates/config/strings/` |
| W10 | Agents run only the tests of the part they work on, plus linter and format check; the user runs the full suite once, on main after the merge, before installing | Applies to every step |
| W11 | No em-dashes anywhere in the repo ("Key conventions" in `AGENTS.md`) | Applies to every step |
| W12 | Every change to a benchmark spec is reviewed by `spec-reviewer` before it is committed | Applies to every step |
| W13 | The coordinator only coordinates: the tester writes and reruns the tests, the coder runs the linter and the format check, the coordinator reads their reports and commits | Met: `AGENTS.md` "Roles", `.opencode/agents/` |
| W14 | Every release until 3.0.0 is a 2.99.x pre-release (2.99.0, 2.99.1, ...), decided on 2026-11-13; 3.0.0 is the user's call | Applies to every release |
| W15 | Windows-only code is type-checked on Linux by the coder, `cargo check` and `cargo clippy` with `--target x86_64-pc-windows-gnu`, for pai-core, pai-app, pai-cli, pai-bff, pai-manager and xtask (MinGW installed by the user; no crate code uses `cfg(target_env)`); pai-config is left out because slint's Skia renderer builds only with MSVC, so its Windows code is checked by the user's build on Windows (user, 2026-11-13) | Applies to every slice ("Commands" in `AGENTS.md`) |

## Definition of Done

Every step must meet all of this, as well as its own "Done when". What cannot be checked is reported
as not checked, and the step stays open.

1. **Test first.** Each behaviour has a test that was seen failing for the right reason, then passing.
   A step that only measures has no code to test: its evidence is the campaign in bench.db.
2. **All green.** The agent commands under "Commands" in `AGENTS.md` pass: the tests of the part that
   changed, the linter and the format check. The full suite is the user's, after the merge.
3. **Tried for real.** Behaviour is checked in the real thing, not only in tests: the configurator run
   (CLI or GUI) with `LLAMA_CPP_CONFIG_DATA_ROOT` on a scratch directory; an xtask phase with
   `--dry-run` where it has one, otherwise run by the user; a guide through
   `cargo run -p docs-site -- --check`; a measurement as a `bench run`, with the user's go-ahead.
4. **Safe.** The user's config and data (`server.ini`, `presets.ini`, `settings.ini`, `bench.db`) are
   never lost or silently rewritten; an upgrade keeps them. The HIP variables are never set
   machine-wide. Nothing private reaches the committed bench.db. Failure paths are tested first.
5. **Requirements hold.** The step meets those it covers and breaks none of the others. Their "State"
   above is updated.
6. **Language rules hold.** Everything is in English, with no em-dashes, and displayed text is in its
   strings file.
7. **Docs are true.** README, the `AGENTS.md` files and `docs/` match what now exists. Facts have a
   source, and guesses are marked as guesses.
8. **Plan and history.** The step is removed from this file, in the commit with the work, whose message
   says what was closed and how it was checked.

## Where things stand

**The web UI's MVP** (agreed with the user, 2026-11-15): on a real install, a member of `pai` signs
in, sees the instances, starts, stops and restarts them, edits and saves the server file, sees the
presets and switches them on or off, and (user, 2026-11-17, relayed by the web UI session and
confirmed here) opens a preset and saves it. Built on the bff and the fe (the preset save on the fe,
2h, at 9ea579d) and deployed on this machine after every slice since; the web UI's work goes on with the
UX audit (fe brief 24) and the slices of step 10. The web UI suite: ten load-sensitive tests made
deterministic 2026-11-25 (focus, title and request counts awaited, not read at once); one unnamed red
remained in 10 full runs: every full run names its reds until it is caught and fixed.

Release 2.4.0 bundles llama.cpp v1.0.0 with patches `0001`, `0005` and `0006`; `0002`, `0003` and `0004`
were dropped at v0.9.0 and performance dropped with them (step 4). The test machine has two R9700 (one in
an x4 slot with no AtomicOps); the RTX 4070 SUPER is out of it, so the mixed-pair measurements wait for it.
No run in bench.db is on v0.9.0 or later. What was checked among the out-of-tree candidates
(`overdoingism/llama-cpp-rdna-boosts`), and found superseded or not applicable, is in
[patches/llama.cpp/candidates.md](patches/llama.cpp/candidates.md): read it before reopening one.

## Next steps

### 20. A visible close for the add form's no-model branches (open question, designer, 2026-12-14)

The rest of this step is built and closed: S20a (the add form's flag and the listed-models block,
brief fe/briefs/82, 2026-12-14) and S20b (create from a source carries the selected model
profiles, S20b-1 to S20b-6, 2026-12-15; the design is in ARCHITECTURE.md "The instance profile
copy carries the chosen model profiles"); the record is `git log`. What is left is the designer's
advice from the S20a review: the add form's add-none and unnamedLeft branches close on Escape
only, no visible close (pre-existing since 26.8). If the user wants a visible close for mouse
users, a Cancel-only `.save-actions` row is the smallest fix; it is a new state shape, so its
own slice.

### 22. The forms' hide flag is gone; the add form goes back to before S20a and its select offers every named model (user, 2026-12-15)

The user, on the create form after the S20b deploy: "la creazione del nuovo profilo ora è
veramente confusionaria. tornerei allo stato precedente questa change", then "dovevi solo
togliere il filtro dei modelli già usati, ora non si capisce nulla", then the full scope:
"ripartire dallo stato precedente alle modifiche fatte e devi permettere di selezionare
nella lista model profile anche i model profile già in uso. rimuovi Hide listed model
profiles", with the ruling "Entrambe le liste" on where the in-use model must be selectable
(Qwen4-35B-A3B-Q8_0, used by another instance profile, is their example). So: the hide flag
"Hide listed model profiles" (`instance-profile-models-add-hide`) is gone from both forms;
the add form goes back to before S20a (the flag and the "Open a listed model to change its
settings:" block with its links are gone, the lead's string goes with it) and its select
lists every named model profile of the node in the pool's order, the ones the profile lists
already included (adding one is the manager's existing refusal, 409
`instance-profile-model-listed` with no `field`, the page's existing mapping keeping its words
on the section's refusal line, the form open with its choice: no new wire work, coordinator's
ruling 2026-12-15); the create form's carry picker keeps its list, selection and in-use
marks, always rendered while the picker shows, the flag's bring-downs gone with the flag.
The wire, the CLI and the carry behaviour are untouched. Done when: no flag and no block in
the add form, its select offers the listed models, the picker shows every candidate with its
marks, the tests and the UX check's states follow, the briefs say so, and no guide carries
the flag's or the block's text.

### 21. The UX check's matrix run hangs on a loaded machine (user, 2026-12-15)

`node check.js` froze twice on 2026-12-15 on this machine (logs in `build/ux-review/s20b5/`):
one run died mid-run with one `check threw: ... Target page, context or browser has been closed`
per browser and no state failure recorded, a second made no progress for 14 minutes and was
killed at the 3300 s timeout with no summary. Done when: the check bounds every wait it makes
(a stuck page, request or browser fails that state on a bound and the run moves on), prints
progress as it goes, and always ends with its `summary:` line whatever happened; a full-matrix
run on this machine completes and reports 0 failing, which also closes the S20b-5 gate's pending
matrix rerun. The designer owns `fe/ux/`; the harness change lands there.

### 13e. Default TCP ports, what is left (user, 2026-12-03)

Built 2026-12-03 (ARCHITECTURE.md "Default TCP ports"; the record is `git log`): the gateway 23600, the web UI 23601 on a first install,
the engines' one range `[Node] EnginePorts` 23620 to 23699. This node's instances' ports are re-keyed into that range (done 2026-12-12, verified 2026-12-13 in `instances.ini`: the embedder 39740683 on 23621, running; the stopped `e3c2f44b`'s record on 23620; the web UI on 23601; the gateway on 8581, `Bind = all`, the node's keyless LAN config, not the 23600 default). Left, brief 54's design advice for a later polish (preferences): the clash value broken after `/`, `-`, `_` and `=` (a `<wbr>` in `ElsewhereValue`, `overflow-wrap: anywhere` kept as the fallback) instead of mid-word, and the model page's Browse beside its combobox from 1024 px

### 13f. A Settings menu for PAI's own components (user, 2026-12-04)

The web UI gets a Settings entry in the left navigation with one submenu per category, where an
administrator configures PAI's own components, not the engines. First categories (user's choice): Network (the
web UI's address, `bff.ini` `[Bff] Listen`; the gateway's, `gateway.ini` `[Gateway] Listen`; the engines'
range, `manager.ini` `[Node] EnginePorts`), System (the node-wide keys the manager reads, the models folder
`[Node] ModelsDir` first) and Gateway (on or off, and its keys beyond the address: listed, created with the key's text shown once,
and deleted through the manager, never the keys file itself). A change to the web UI's own address asks for confirmation naming the new address, restarts the web
service and shows a link to the new address (user's choice). Design first (the architect: who writes these
root-owned files and restarts the services, through the manager as the signed-in administrator; the designer:
the menu and its pages), then slices per category. Built: NS1 (checks, key writer), NS2 (the manager's `NodeSettings` read), NS2b (the read half of the real unit control,
systemd and the SCM, wired into the manager), NS3 (`GET /api/settings`, the Settings menu and its read-only Network page), NS3b (the System and Gateway pages, read only), DL1 (the design leftovers of 38F and NS3b, brief 39). Built: brief 53 (19d-F1's design advice 3 to 5 and DL1's two leftovers: the clash line at body size, 8 px under Use this value, the GPUs clash line above the rows, `pai`'s models-folder refusal reworded, the create form's Start from stacked). NS4a is built: the manager's `SetNodeSetting` for `gateway.listen` and `node.engine-ports` (PROTOCOL 9, judged with NS1's `component_listen`, an instance holder named by its display name, `node-setting-unknown` for another key). NS4b is built: `SetNodeSettingAs` (folded into PROTOCOL 9, unshipped), the bff `PUT /api/settings/{setting}` (204, 422 `{key, args, field}`, 409 `node-setting-changed`, 403 ending the session, 400 before 404 `node-setting-unknown`), `GET /api/settings` rows carrying `default`, `pai node show|set`, and an empty `gateway.listen` judged on the default 127.0.0.1:23600 (coordinator's call, 2026-12-09). Its review is closed, verified 2026-12-13: `gateway-port-in-use` has its web text (`api-gateway-port-in-use` in en_US.json), `pai node show` prints each setting's reason (`run_node_show` pushes `row.reason`, the reason text pinned 2026-12-14), the PUT's error mappings and the body-limit guard are pinned (a772fe69), and NS6 wrote `node.models-dir`; the last line, the PROTOCOL doc comment not naming protocol 9's `As` form, is fixed by this slice's comment pass (2026-12-13), and ARCHITECTURE.md's NS4 line already says Protocol 9 as built (bbd069e8, verified 2026-12-13). NS4c built (the Network page's two section saves, brief 55: one Save per section, its refusal under the field, the other failures in the section's alert, the 409 clash with Use this value); its leftovers: the focused Default box carries no aria-invalid while a refusal shows (the ServerSave 1b.34b convention kept), the loopback note under the field still describes the saved value after a refusal (designer's preference: show it only while clean), the instance page's Address section Save has the same full-width layout (the section-save fix applies there). Built too: brief 56 (user, 2026-12-09: a restart offer goes once its restarts are sent; the instance page's restart lines end on a head Start, Stop or Restart); its leftovers: a Save bar taller than the viewport (320 px, 200 % text, long names) hides its top under the sticky position (designer: drop sticky when taller than the viewport), the Delete tip under a still pointer after the bar shrinks, the blank status area after the last restart, the names in the closing paragraph as links, the stale comment at ServerForm.tsx ~726, and the edge where a late 2xx of an earlier run plus a failed later click ends an instance page line. NS7a and NS7b are built (2026-12-10): the manager's `set_gateway_enabled` (on: reset-failed, enable, reload, start; off: stop, disable, reload; under the writing lock; `gateway-not-installed` for a missing unit, always on Windows until GW8), `SetGatewayEnabled(As)` on both transports (PROTOCOL 10), `PUT /api/gateway/enabled` `{enabled}` answering the state read back, `pai gateway on|off`; NS7c is built (2026-12-10): the Settings > Gateway page's Switch (brief 58, GS.1-GS.12), its read-back bounded at 60 s from the 200 and single-flight, the exposure lines before the click; then, in the user's order (2026-12-10), the state following on its own through a read that does not renew the session, the client URL with Copy, keys on the page, then a stale-state line on every polled page ("could not read the state since <time>", user, 2026-12-10, after the URL and the keys): brief 63 (`fe/briefs/63-stale-state.md`, SL.1-SL.12) covers four polled places, Settings > Gateway, the instance page, the Download panel and the Hugging Face Waiting panel; the line shows at a failed read 15 s or more after the last good answer, names that moment, is announced once and clears silently at the next good answer (the 15 s and the silent clear are the designer's defaults, open to the user); slices SL1, SL2 and SL3 built 2026-12-10 (with GK2c and GK2d); left: SL1's read-back test should move the clock between the draw and the click so it tells which answer reset the timer, and its "15 failed read-backs" message counts one too many (review, not blocking); the designer's advice, both preferences: while the line shows, draw the state word and dot `.inactive` so the doubtful value looks doubtful (Gateway and instance page), and cap the instance page's Notice at the hints' reading width. The live state is brief 59 (`fe/briefs/59-gateway-live-state.md`, GL.1-GL.11), its read `GET /api/gateway/enabled` through `Sessions::peeked` (GL1, the bff, built 2026-12-10; its review is closed 2026-12-13: the coordinator ruled to reword, not to add `NodeSettingsAs` (that would change the trust boundary), and the handler's doc comment, the module header and the test file's docs now say the read has no `As` form and the manager checks no signed-in user for it, exactly as for `GET /api/settings`). GL2 is built (2026-12-10): the page polls that read every 5 s after each answer, single flight, paused while hidden and during its own action, a settled change announced once in its status line, the notes following the unit shown. Left from its design review: when the poll sees a change and the note applies, the status sentence and the note say nearly the same thing (5 lines at 320 px); make the poll's status sentence visually hidden but still announced (designer, a later polish). Brief 60 (CU, the client base URL with Copy) is built (2026-12-10). Left from it: the three copies of the copy logic (instance page address, Hugging Face code, gateway URL) joined in one component, a later tidy-up. Gateway keys from the page are designed (ARCHITECTURE.md 13f "Gateway keys from Settings > Gateway", 2026-12-10): the manager's `CreateApiKeyAs`, `ListApiKeysAs`, `DeleteApiKeyAs` exist since GW2b, so the slices are GK1 (the bff's three routes `GET|POST /api/gateway/keys`, `DELETE /api/gateway/keys/{id}`: built 2026-12-10), GK2 (the keys card, brief 61: GK2a the card, the list and the delete, and GK2b the create form, the one-time panel and Copy, built 2026-12-10; then GK2c, the designer's polish of the card: below 45em `white-space: nowrap` on the created line's `time` (measured at 200 % text first); in the shown-once panel Copy becomes a `.primary` text button with its icon and Done `.secondary`, both in one `.save-actions` row under the key, Copy first, so the weight goes to the step that keeps the key; the key boxed as a read-only value (`--surface`, the field border, `--space-2` padding); a brief amendment first) and GK3 (docs, built 2026-12-10); the user chose (2026-12-10) to allow a create off loopback with a note that the key crosses the network in clear, and no last-used column for now. The Settings menu's Gateway entry is hidden while the node has no gateway (installed false; user, 2026-12-10): today it shows always and lands on the not-installed view; brief 62 (GE) is written (2026-12-10): one read of GET /api/gateway/enabled per session, the entry absent while pending or not installed and shown on a failed read, Settings > Network's gateway section hidden too, the deep link keeping its not-installed view, a change shown at the next reload (the user chose to hide the Network section too and to show the entry on a failed read, 2026-12-10); built 2026-12-10 (GE); then, the designer's advice, the node page's facts gain a "Gateway" row reading "not installed" (text, no link) where the package is absent, so a node without a gateway still says it somewhere in the web UI. Accepted limit: a page opened through an SSH tunnel on 127.0.0.1 with the gateway on the wildcard shows a 127.0.0.1 URL the tunnel does not forward (brief 57 has the same). The `NoComponents` doc comment in service.rs said "no framework unit at all", fixed 2026-12-13 to the default control's behaviour (the restarts and the enable refuse with "no components", the gateway's unit reads present and inactive, NS7b, an unwired manager switches the gateway with no unit call). NS5 is built (2026-12-10): NS5a, NS5b (bff.ini's DACL kept on Windows through ReplaceFileW, its CI step green in run 48496153181), NS5c, and NS5d (brief 57: the Web UI section saves with a confirmation in place and ends on an app-owned moved panel); the real web UI on this node has not been moved (that needs the user's go-ahead). Left from brief 57's reviews: the loopback note still shows while the confirm warns the typed address is open to the network (hide it while dirty, or reword it), the way-back command breaks at its hyphen at 320 px, copy buttons for the url and the command, the stub's 204 example. Earlier text: the manager writes `[Bff] Listen` and restarts the bff, with real systemd and SCM restarts; the bff answers 200 `{url}` or 204; `pai node set web-listen`. Left of NS5, as ARCHITECTURE.md "NS5 as designed on what NS4 built" (2026-12-10) slices it: NS5a, done (the manager writes `[Bff] Listen` and restarts the bff after a grace, the real systemd and SCM component restarts, which NS4 shipped as `not implemented` stubs so a `gateway.listen` save on an active gateway answers 502 today, the probe judged on the address a component holds, an empty value writing the install's 127.0.0.1:23601 while `DEFAULT_LISTEN` stays 8590), NS5b (Windows file rights), NS5c (the bff's 200 `{url}` and `pai node set web-listen`), NS5d (the web UI's moved panel, designer's brief first; a remote browser moving it to loopback is warned and allowed, user 2026-12-10); moving the real web UI on this node needs the user's go-ahead. Then NS6 (NS6a built: the manager's save with the access probe as `private-ai` and the per-job folder; `node.models-dir` from Settings > System, ARCHITECTURE.md "NS6 as designed on what NS4, NS5 and CM built"; the user, 2026-12-10: the folder must be listable and writable by `private-ai`, checked by a probe that refuses with the reason, and the save is refused on Windows for now; a save restarts nothing since no instance reads the folder since CM1; slices NS6a manager, NS6b bff and `pai node set models-dir`, NS6c the System page from brief 65 (`fe/briefs/65-models-dir-save.md`, user 2026-12-11: Windows shows the value read-only with the by-hand sentence, the bff's `readOnly: true` on that row built by NS6b2 (its line in `crates/bff/README.md` and `fe/briefs/api-contract.md` landed, verified 2026-12-13), the note always visible, the busy alert text only; the shared SaveSection moves out of SettingsNetwork.tsx; a 409 is the Changed line only for `node-setting-changed`), NS6c built (the System page saves the folder, the shared SaveSection moved out of SettingsNetwork.tsx; the shared Default box marks the control that takes the focus, the box when ticked and enabled, else the input, fe/DESIGN.md 5.2 ruled 2026-12-11 with briefs 01 34b and 02h 144 amended; a flaky test to fix: NodeGateway64 "64 LO.1" the tab-return re-read, red once under the 4-worker full suite and green alone (hardened 2026-12-11: the no-read window closes with `quiet(bff)`, 5 of 5 green; not reproduced, so if it recurs suspect a leaked SettingsGateway poll timer from another file, `--no-isolate --maxWorkers=1` on the pair)), then NS6d built (the designer's polish, its wording taken from the designer; a path breaks at the edge only in a value list, at the browser's own breaks inside a sentence; Save keeps 12 px after a Notice) from the designer's NS6c review (default taken, user away 2026-12-11): the busy alert in the refusal style (`error: true`, the text-only decision kept), `settings-models-dir-note` shortened to about two lines with the move instructions taken to the saved sentence or to brief 65 section 7.1 (measured at 320 px first; the user decided the note is always shown, the shorter text is open to them), paths breaking only at the edge rather than at hyphens, the saved sentence's folder in `.mono`, 8 px between a field's Notice and the next item; then brief 65 section 7 (7.1 the profiles a change strands, 7.2 a link from the busy alert to the Download panel)), then a gateway bug found 2026-12-10: `GatewayConfig` takes each instance's address from the saved record (`instance_cfg`, `instances.ini`), so after an address or port save and before the restart the gateway sends to the new port where nothing listens yet (the probe marks it down, requests get 503 `model_unavailable`) while the old llama-server still serves the old one; while an instance is pending restart, the gateway uses the address it was launched with, from the instance's `applied` file (the `launch@<id>.ini` render is rewritten at the save, so it answers the new address, not the launched one), the record's address as the fallback; built 2026-12-13, test first; then the bind address as a choice (user, 2026-12-10; ARCHITECTURE.md "Bind addresses as a choice, and a dynamic port", which supersedes the address default): the gateway, the web UI and every instance pick from a list (all interfaces, localhost on both loopbacks, one or more interfaces by name, localhost combinable with interfaces) plus a separate port, instances with a "Dynamic" checkbox drawing the port from the engine pool and keeping it; a new instance starts on localhost with Dynamic ticked, no "default" checkbox; earlier single addresses converted by the manager at its first start; a public address warned and confirmed; an instance does not follow an address change until restarted; Windows names interfaces by their friendly name; llama-server already binds a comma list, so no patch; fixes the packaged bff's empty interface list (its unit lacks `AF_NETLINK`); slices BL1 built (pai-core: `pai_core::bind` grammar, resolution, `open_listeners` with SO_REUSEADDR on unix and non-blocking sockets, `bff_cfg`/`gateway_cfg` reading `Bind`/`Port` with `gateway_cfg::Config.bind`, `checks::bind_value`; BL2 built (the manager: `NodeInterfaces()`, `SetNodeSetting` for web.listen and gateway.listen taking JSON `{bind, port}` or the literal, the revision an opaque SHA-256 of the Bind/Port/Listen lines, conversion at the manager's start with an unheld literal kept; until BL4 the bff and gateway read one address from Bind/Port, localhost 127.0.0.1, all 0.0.0.0, interfaces their first IPv4 else 127.0.0.1; left from its review, landed 2026-12-14: a test that a bare `Listen` line is refused as expected when `Bind` is present, gateway reader tests for localhost and an IPv6-only interface, and the `[::]`-cannot-bind fallback, pinned at the shared `bind::open_choice_with` since the callers hold no fallback logic of their own (the fourth leftover, the docs note that the start-time conversion rewrites the dpkg conffile `gateway.ini`, landed 2026-12-13 in crates/README.md)), BL3 built (instances: `set_instance_bind` with `Bind`/`Port`/`DynamicPort`, Dynamic keeping a free pool port else the lowest free one, a create with no address on localhost plus Dynamic, an explicit address clearing both, the launch passing the resolved list as `--host` and failing closed on an unresolved bind, the start converting each instance's `Hostname`, the clash check and the gateway reading `Bind`); BL4b built (the bff's and the gateway's Linux units gain `AF_NETLINK` in `RestrictAddressFamilies=` (xtask/src/linux/system_files.rs, ARCHITECTURE.md BL section "Linux units"; without it `getifaddrs` fails inside the units and an interface bind resolves to nothing), pinned in xtask, deployed with BL4); BL4d from the BL4 review (suggestions): one connection cap shared by every socket of a set rather than one per socket, the bff's interface read and binds off its single-thread runtime (`spawn_blocking`), one log line per address that keeps failing to open rather than one every 10 s, one derivation of the gateway's address list, the bff's and the gateway's twin serve-set code moved into pai-core, a test seam to pin that a gateway socket ending on its own fails the service (BL4c builds it unpinned), the gateway awaiting the sockets a follow closed at an external stop, so serve_set returns only when nothing it spawned runs, and tests for the gateway's empty set, the empty and back lines, and closing a gone address; BL3d built (Windows only, type-checked; the Windows CI starts no instance, so only installer/TEST-PLAN.md's open check on a real machine runs it; not built: a Stop during the up-to-30 s wait is refused, as the manager's other pending states, worth a line in the docs); BL3b ships the wait on Linux only (`run-instance`), decided with the user away 2026-12-11. BL3b and BL3c built (`SetInstanceBind` on the pipe and D-Bus with its `As` form and the client method, the row's `bind` and `dynamicPort` read from the record, the switch, clash and owner checks reading `Bind`, an unreadable record refusing a server profile save, the launcher's 30 s wait for an interface address on Linux), BL2 manager interfaces and the two listen settings, BL3 manager instance bind and Dynamic (replaces DA1, whose red tests and stubs are retired), BL4 the bff and gateway on several sockets with `AF_NETLINK` (built: one socket per resolved address, followed every 10 s; BL4c restored the gateway's exit 1 when its driver or a socket ends before a stop, refused Port 0 with a Bind on the bff's real start, and made a follow close neither fail the service nor cut its requests), BL5 bff routes and `pai` (built: `GET /api/node/interfaces`, the `{bind, port}` and `{bind, port, dynamicPort}` bodies, `moved_url` among the new addresses, the `bind-*` 422s, the rows' `bind` and `dynamicPort`, `pai node set --bind --port`, `pai instance address --bind --port|--dynamic-port`, `pai node interfaces`; BL5c escaped the `--bind` text into its JSON and refused a non-boolean `dynamicPort`; then BL5b built (the instance address answer reads back the recorded `bind` and `port`, the drawn one for Dynamic, best-effort after the write lands; guards for the interfaces 503, the `all` and localhost-plus-interface moved links, `pai node interfaces`, the pai-app passthroughs), what BL5's tests left unpinned: the rows' `urls`, the instance answer's read-back `bind` and `port`, a mixed settings body, `GET /api/node/interfaces` when the manager fails, the `all` and localhost-plus-interfaces rules of the urls and of `moved_url`, `pai node interfaces`'s output, the pai-app passthroughs; from the BL5 review: `pai node set --bind` printing the restart notice only when the choice or port changed, and the UI brief expecting a `bind-*` 422's `field` as the setting name on Settings and `bind` on the instance route), (first, since the BL2 conversion left the Network page unable to show or save the converted addresses and every converted instance reading "reachable only from the server machine", brief 66 section 0) DV (ARCHITECTURE.md "DV: a server profile's `Devices` overrides each model's `device` unseen", the user's decisions 2026-12-11: Devices is the allowed set and the default, an old pin outside the set renders as the set and is flagged): DV1 built (the router's `--device` dropped, one `device` line per model: the pin inside Devices, else Devices; core `devices_outside` judges `device`; left for the leftovers: the test helper `render_bound` copied into three test modules could be one shared helper or `render_instance` made `pub(crate)`), DV1b built (its leftovers too: a pin `checks::device_list` refuses, a malformed legacy one or `CPU`, which llama-server refuses, renders as Devices), DV2b done (brief 67 Part C); DV2c from its design review: an outside row under a set takes its name and memory from the node's probe and keeps the suffix in one inline span with the name; the cpu note drops its leading "{0}: "; a wider note at 1280 px (measure first), DV2 done (the web maps the entry save's 422 `model-profile-device-outside` to the GPUs fieldset by its key, and the entry save's 422 now carries `field` the entry key, `refused_of`'s dedicated arm taking the third value, the first being the model's label, 2026-12-13), DV3 docs done (the memory-check, device-bound, ModelsMax and server profile check sentences fixed 2026-12-13 to the render pass: the server save counts nothing per instance any more (`server_file(contents, "")` at both its callers, the count judgment living in `check_pair_startup_count`), so the per-instance clause went and the ModelsMax sentence above carries it; and the code-side finding closed the same day: `instance_models`'s doc (paths.rs ~317) and `assign.rs`'s module header now say the `models.ini` pool cut to the instance profile the record names lists (`render_profile`), the `assignments.ini` section being the pre-IP4f fallback (`render`), the render trigger in the render-pass voice (the architect's finding, the coder's fix, gates green); and the detail missing, not stale, closed the same day: the bullet now names the macOS (`Direct`) save counting the pool's `load-on-startup` profiles against the new `ModelsMax` at the write itself (`pai-app` `server_cfg::save`, `model_profiles::check_startup_count`), the manager's count check covering the other two OSes (the docs agent's observation and fix, 2026-12-13); one nuance left for a future slice, verified and kept out of the sentence: that write-time count is not OS-gated in code, so `pai server set` counts the pool on every backend, macOS-specific being the consequence (the save's write is the file itself, no render pass behind it)); DV1's live check restarts the embedder (needs the user's go-ahead); BLs (ARCHITECTURE.md "BLs: a start that fails at once is reported as failed", revised for the user's 2026-12-11 decision that no call blocks: Start and Restart answer at once, the state reads Starting from the unit's queued job, then running or failed with the engine's first error line, seen by whoever can start it; the manager's audit log does not record how a start ended, the unit's journal does): BLs1 built (its live check, a start of e3c2f44b while Strata holds :8580 reading failed with no `Started` line, waits for the user's go-ahead to start that instance), BLs2 built (with its test leftovers, bls2b), BLs3 built (the reason: the engine's first error line from the unit's journal for its last invocation, escapes stripped, secrets in URLs and `token=`/`key=`/`api_key=` masked, 300 chars, else a keyed reason from Result and ExecMainStatus; `ServiceControl::failure`, Linux only, the default an Err for Windows until BLs6; BLs4 must run it on a blocking thread and read an Err as no reason; not covered: a password holding `/`, `?` or `#`, a JSON `"token":` or an `Authorization:` header), BLs4 done (`InstanceFailure(As)`, PROTOCOL 11; the reason travels only through the gated verb, never the instance list; the bff reads it as the signed-in user; `pai instance list` prints it under a failed row; no `pai server status`), BLs5 web from brief 67 (`fe/briefs/67-start-failure-and-devices.md`, LV (requirement, user 2026-12-11; design ARCHITECTURE.md "LV: the log screen, read by a small observer service", the user's decisions there: `pai-manager observer`, its own account in `systemd-journal` only, socket-activated, reached by the bff only; LV1 pai-core masking done (`pai_core::log_view::display_lines`, the shared mask in `unit_failure`; three security reviews, the last with no open defect; LV1d and LV1e done: escaped quotes, unquoted and empty JSON values, JSON escaped inside a JSON string; known limits: an object or list value masked only to its first separator (in `mask_secrets`'s doc), a doubly escaped quote inside an escaped value and `name = value` with spaces (not masked; LV8's docs name all three)), LV2 to LV2e' the observer role and LV3 to LV3d its units, done (the observer always runs, its own enabled service restarting every 2 s with no start limit, the bff `Wants=` + `After=` the manager and the observer: user, 2026-12-11; deploy check: the service enabled and active, `/api/logs/manager` answering, and with the observer stopped the UI still served and the route 503), LV2f to LV2h done 2026-12-12 (the tail of 1 to 10 000 lines in frames ending `done`, each line `{text, time}`, read from the child line by line within the lines and 5 MiB of text with the Ring gone, a multi-line entry cut as the read-whole path cuts it; left, low priority: a test pinning the eviction's `>=` boundary through memory) M1 to M8 the node's metrics in the observer (M3 done 2026-12-12: `History` by range 1h to 30d in frames of at most 1 MiB; M3b done (the buckets collected under the lock and serialized after it, each series serialized once, the frame skeleton fixed as step, series, done in every build; left, low priority: a byte-exact frame test at MAX_FRAME and a series name with a quote or backslash); M2 done 2026-12-12: the 1 s sampler, `Live`, the lock held only around the state, poison-recovering locks, a guarded step that logs and goes on, `next_deadline` clamping after a stall; M1 the `pai-core` readers, done; M2's design settled: the wall clock stamps, `Instant` paces, the latest wall time wins with no guard, the history about 4.6 MiB at 34 series, the 60 s card re-walk dropped; M2 the 1 s sampler and `Live`, M3 the history in memory, M4 done 2026-12-12 (SQLite `metrics.db` in the unit's `StateDirectory`, `WITHOUT ROWID` keyed by series, tier and slot, a commit a minute writing only the buckets touched since the last one and everything after a failure, a panic or a clock step back; a corrupt or foreign store set aside as `metrics.db.bad`; one line a failure streak; about 100 MB written a simulated hour at full size, the first full write included), M5 done 2026-12-12 (`GET /api/node/metrics`, peeked, bound 2 s, and `GET /api/node/metrics/history?range=`, bound 10 s, its frames joined, at most 16 frames and 8 MiB; the keys `metrics-unavailable` and `metrics-bad-range` raw wire keys as LV4's, so ARCHITECTURE.md ~10127 is stale for them; LV8 also gives logs.rs's observer client the same caps and factors the shared client), M6 the page from brief 70 (`fe/briefs/70-node-metrics.md`: Part A MT.1 to MT.13 done 2026-12-12 (the live Usage section polled every 5 s with a Live updates switch; M6Ab to M6Ae from the reviews: the probe read once and its own loading line, no poll during Read again or while unavailable, the timer re-armed; decided by the user 2026-12-12: the memory reads USED of total, like the bars and the CPU (a one-line string change and its test, to build after M6Af2 and LVH free NodePage.tsx; the Usage section's memory text, not the gateway page's RAM line)), Part B MT.14 to MT.27 the history, 24 h by default, its tests written (fe/src/NodeHistory70b.test.tsx, red); M6Af (low): `ProbeLoading`'s `role="status"` mounts with its text, which some screen readers do not announce: render the status paragraph empty for the probe part's whole life and fill it while the read runs (as `Skeleton.tsx` `LoadingText` could too); its questions answered with the recommended options overnight, to confirm; designer advice: the probe rows under their own heading, each GPU named once after M7), M7 the manager losing its VRAM reading with PROTOCOL +1 (done 2026-12-12; M7a the Rust side: `NodeGpu.memory`, `memory_reason`, `memory_read_at`, the D-Bus row back to `(sssssbss)`, PROTOCOL 11 to 12, the bff's three `/api/node` fields; M7b the web side, brief 73 `fe/briefs/73-gpu-memory-from-observer.md`, nothing a user sees: `node.ts` stops reading the fields and the stub and fixtures lose them, the placement views keep the probe's figure from `/api/node/devices`; committed and deployed together; left, low: `fe/ux/stub.py` keeps a `null = None` shim the test no longer needs), M8 docs done (the three fields left the docs, verified 2026-12-13: `fe/briefs/api-contract.md` ~76 and ~217 and `crates/README.md` ~116 say M7 (1528e692, protocol 12) dropped them, `crates/bff/README.md` no longer names them; M7a review: the manager's `node_info` still walks `host::gpu_drivers`, which reads VRAM and drops it, kept since the observer's sampler shares that reader (decided 2026-12-12, the recommended option: harmless sysfs reads, no second walk)); the designer's advice after M7: the GPU distribution card's "GiB free" is the probe's stale moment, a card in use reading nearly empty, which needs a PCI address on `/api/node/devices` rows (the architect's question first, then the user's: show the live used figure beside it?); the drawn views in docs/architecture/ need the bff-to-observer arrows), LV4 bff tail and download (its tests written, red; the bff's bound 10 s), LV5 bff stream done 2026-12-12 (`GET /api/logs/{log}/stream`, SSE batched 250 ms, a `gap` event carrying `data: {}`, 2 streams a session and 8 a bff; left as suggestions: a per-user cap, validating the raw `id:`, the first frame's exact deadline in the reader's phase B), LV5c done 2026-12-12 (the observer's follow writes one heartbeat frame before its first poll, so the bff's 10 s first-frame bound always meets one; a source that fails at once now ends a 200 stream instead of a 503, as a mid-stream failure does; ARCHITECTURE.md ~9686 to say the follow opens with a heartbeat, for the docs pass) before LV7's part C, LV7 the web screen from brief 71 (`fe/briefs/71-log-screen.md`, LG.1 to LG.33 in three parts: A the route, nav, picker and tail, B the filter and Download, C Follow; its four questions taken with the recommended option overnight 2026-12-12: Logs before About in the last nav list, Follow Off at arrival, no level marks until the bff passes the journal's PRIORITY, no more than 500 lines on screen; also the four `log-*` error keys missing from the strings files, for LV8; part A's design review 2026-12-12: D1 to D6 (picker pills like the nav's, no sideways scroll at 320 px 200 %, the current pill's forced colours, row spacing, a skeleton the box's size, the instance page's Show log link styled and placed after the run lines) fixed as LV7A3 after part B; the user's decisions 2026-12-12: the picker stays pills at 320 px with a tighter padding, the time goes above its line only when the box is under 28 characters (200 % text); LV7U the UX check's logs states (the stub's `/api/logs/*`, the states of brief 71 sections 6 and 8: lines, truncated, empty, unknown route, 404, unavailable, failed, loading, instance-show-log); left as advice: a border on the pills that are not current, space between log lines, the error message spaced like the toolbar), LV8 docs done 2026-12-12 (the bff routes, the observer role, its units and both LV3b notes; LV8a done 2026-12-12 (the log client takes the metrics client's 16 frames and 8 MiB, the gather loop shared in `crates/bff/src/observer.rs`); left: a test of a total just under 8 MiB passing; (the bff README's line that a reply past 16 frames or 8 MiB is 502 `client-other` landed 2026-12-13: the logs section's failure paragraph names the gather caps on the tail and the download, the stream reading frames as they come and under no cap); `tests/session.rs` `a_check_that_outlives_the_sign_in_timeout_is_unavailable` red once under load in a full run (asserts the fake auth was called once after the bound fired), to wait for the call; ARCHITECTURE.md ~9765 still says the `log-*` keys are in `checks.rs` and the strings files, and M5 names `bff/src/node.rs` for routes in `metrics.rs`, for the architect; the 5 s comments in `manager.rs` and `observer/runtime.rs` now name `OBSERVER_TIMEOUT` (GQ5a7's commit)), then the 13d sampler moved into it as M1 to M4; the drawn views in docs/architecture need the observer): a log screen in the web UI for each instance's engine log (on its page), the gateway's request log, the manager's audit log and the web service's own log: the last 500 lines, then new lines live behind a Follow switch, with a text filter and a Download button, read through the manager for members of `pai` only (the journal on Linux, the log files on Windows); the architect's design first (the verb, the bound, secrets masked as BLs3 does, the live stream without renewing the session), then a designer's brief, then manager, bff and web slices; BLs5d done (the manager's failure read returns the run's InvocationID: the pipe's `InstanceFailure` reply gains an optional `run`, the bus gains `InstanceFailureRead(As)`, the old verbs unchanged, no PROTOCOL bump; `/api/instances`' failed row carries `run`, falling back to the old read on an older manager; docs: crates/README.md's verb lists name neither the BLs4 verbs nor these); BLs5c done (the web keeps the failure's `run`: a retry failing with the same line settles at once on the page and the tile; `run-failed` reads "llama-server did not start.", a Stop ending failed "llama-server stopped with an error."; the reason 4 px under the state; the tile's reason cut after 3 lines; designer's advice, measured: the tile's 3 lines usually cut the port off the bind line, the body font instead of mono fits it whole in every engine at 1280 and 320 px, BLs5e done (the tile's reason in the body font, the user's choice; the whole bind line in 3 lines with no slack; the designer's optional question: drop the engine's "srv start:" prefix on the tile for slack, not asked); brief 67 D1/D2.1's 4 px under the tile's head row measures 12 px, no change), was BLs5c (brief 67 Parts D and E, committed with this entry: BLs5d the manager's InstanceFailure and its As form return the run's id, the InvocationID it keys its reason cache by, and /api/instances' failed row carries `run` when there is one (67 SD.1 to SD.3, an optional member, no PROTOCOL bump unless the encoding needs it); BLs5c the web: the gate compares `run`, the tile's reason capped at 3 lines, the page's reason 4 px under the state and 12 px above the buttons, `run-failed` "llama-server did not start." (user, 2026-12-11) and a new `run-stop-failed` "llama-server stopped with an error." for a Stop ending Failed (coordinator: "did not start" would be wrong there), 67 SC.1 to SC.9), DV2c done (outside GPU rows named from the node's probe, one label span wrapping after a first-line checkbox, the cpu note reworded); then DV2d (the designer's advice after DV2c, measured: under the CPU server profile the rows show free memory with no as-of line, show the node probe's AsOfLine whenever a row shows memory; under cpu the per-row suffix repeats the note, drop or shorten it, a wording for the user; indent the memory line to the label text; the stale GpuSplit.tsx comment saying the cpu list reads no probe), then DV2d and FG1 done (brief 69; the designer's review advice for text-only zoom, a narrower rail, Move buttons on one line and stacked fields, is not planned since the user zooms with Ctrl +; formerly FG1 (brief 69, `fe/briefs/69-gpu-rows-polish.md`, with DV2d; the user zooms with Ctrl + (2026-12-11), so the designer's further advice for text-only zoom, a narrower jump rail and fields stacking in narrow cards, is not planned; from the designer, measured: at 200 % text-only zoom on a 1280 px window the GPU list is 0 px wide, the field grid's 720 px breakpoint in px; an em breakpoint or minmax() on the label column); NK2 done (the gateway's `open` word on the settings read and the gateway route); GQ3 done (`PUT /api/settings/gateway` forwards the address and the four figures to the manager member for member, null kept, a non-object left for the manager to refuse; the settings read carries the `gateway` row; each 422 names its `field`; an unknown setting name still 404 with the manager not asked); GQ2c done (NodeSettings carries the `gateway` row on both transports, absent while not installed, an older reply decoding as none; leftovers for GQ3's tests: an unreadable gateway.ini shows installed with no row and no reason, decide a reason; the decoder's other rejection branches (a numeric `value`, an `effective` past u32, a `reason` of another shape, a missing `reason` member) and a gateway.ini with no unit unpinned); GQ2b done (the manager's one `gateway` setting written whole, address and four figures, with its seven-line revision, and `gateway_figures` read refusing the gateway's own account; the gateway's `limits_from`; GQ2a's review leftovers pinned); GQ2a done (gateway.ini's four figures); GQ1a done (the queue; leftovers: GQ1b done (a waiter that queued longer than `first_byte` still gets its 200: the timeout starts at connect, after the place; test only), and GQ2a must derive `connections` from the configured figures in `serve_set`; `first_byte_ms` counts from the request's start, the wait included, to note in GQ6); GQ1 (requirement, user 2026-12-11, after Open WebUI's ingestion got 19 429s in 25 ms): over the gateway's 32 requests in flight a request waits in a FIFO queue (at most 256, up to 30 s each) and goes on when a place frees; 429 with `Retry-After: 1` only when the queue is full or the wait ends; the cap and the queue size are settings (user, 2026-12-11: gateway.ini through the manager, Settings > Gateway and `pai`; defaults 32 and 256; the queue wait, 30 s by default, is a setting too; then the request body size, today 32 MiB, too: four settings, one box each; one Save on Settings > Gateway for all the gateway's settings (user, 2026-12-11: the address moves there from Settings > Network), one write and one restart; bounds in flight 1-1024, queue 0-4096, wait 1-3600 s, body 1-1024 MiB (the hint saying llama-server refuses over 100 MiB), `queue_timeout` its own 429 code; design ARCHITECTURE.md "Waiting for a place"); the architect amends ARCHITECTURE.md's gateway limits first, then pai-gateway test first, then the docs (crates/README.md "Limits"); GK0 (requirement, user 2026-12-11: "remove the mandatory header when no key is set"; design ARCHITECTURE.md "No key, no header", the user's three decisions recorded there): NK1 done (`keyless` in `GatewayConfig`), NK2 `open` in `NodeSettings`, NK3 done (`pai gateway on`, `pai key delete` and `pai node set gateway-listen` print `gateway-open-network` once after their own line whenever the read-back is network and enabled, a failed read-back silent; `pai node show` prints `open`), NK4 done 2026-12-12 (the keyless warning `#settings-gateway-open` with Create a key, the loopback note, the last key's delete confirm with its Notice and the Delete verb; NK4 and NK5 deploy together; left: its UX check states in GQ5a8), GQ5a done 2026-12-12 (GQ5a1 to GQ5a6: the address moved to Settings > Gateway with the four figures under one Save bar, Network keeping Web UI and Instances; the review fixes: the last key's Notice and `open` follow every save path, typed values kept across a 204 or 409, a poll in flight at the last key's 204 dropped), left of brief 68: GQ5a8 done 2026-12-12 (the designer's re-check: NK.9 met, GQ.12 met but `settings-gateway-settings-max`, red until GQ5b; the saved and clash states keep their shorter names, accepted), GQ5b done 2026-12-12 (GQ.13: the memory line a Notice past the node's RAM read once from `/api/node/devices`, figures and units joined by U+00A0, the line at the control column from 720 px); GQ5c done 2026-12-12 (the keyless UX states with `gwkeys=empty`, the intro without the file section, the Copy button kept on the URL's line at 320 px; the designer measures the last at the next UX check run), NK5 the gateway honouring `keyless` (committed, not deployed until NK4 is: the deploy builds a worktree at a commit, so the deploy before NK4 goes from a commit before NK5, or holds) (last, so the node never opens before the warning exists; before its deploy check `pai key list` from the user's session), NK6 docs done 2026-12-12 (crates/README.md's keys, routes, log and command lines, the bff README's gateway routes, the new `GET /api/gateway/enabled` row); its ARCHITECTURE.md items are fixed (d59fc7bc, 2026-12-12: the heading, `open` answering `network` on an unreadable key record, the `gateway-listen` command name); for the designer (low): briefs 58 (lines 12, 65) and 60 (line 68) still say every client needs a key; the keyless gateway answering a LAN request without a key, NK5's last check, ran 2026-12-13 and passed (the node is keyless: an empty keys file, the journal `mode: open`); BLs5a SF.1 to SF.12, BLs5b SF.13 to SF.15 Stop while Starting; the tile follows its run until settled, the reason shown whole; the bff's `failure` is the flat reason key the brief lists, `instance-failed-line|exit-code|signal|timeout|other`, which BLs3 and BLs4 build to), BLs6 Windows with BL3d; BL8a done (the design reconciled with BL1 to BL5u); BL8b built (the next Windows CI run is the first since BL1, with BL1 to BL8b in it), BL5n built, BL5u leftovers from its review (a row with port 0, its server profile missing, answered `http://127.0.0.1:0/`, fixed 2026-12-13: `instance_urls` answers no url when the port is 0, the shared `bind::urls` untouched; the wildcard, IPv4, name and Bind-wins `Hostname` pins landed 2026-12-14; the `host_url` beside `pai_core::bind::urls` folded into one `bind::url`, landed 2026-12-14), BL5s leftovers from its review (a not-installed gateway row's empty fields; landed 2026-12-14: a legacy or missing row printing the restart notice, the malformed-JSON `node-listen-invalid` naming the raw text, IPv4 link-local 169.254 kept in `urls` with IPv6 link-local dropped; `pai node set` removing a value keeping the line as `expected` was already pinned by NS5c), BL5u the instance rows' `urls` (`pai_core::bind::urls` with its content rules for all, localhost and interfaces pinned in pai-core, link-local addresses left out, then the manager's rows and the bff), BL5s the settings rows gaining `bind`, `port`, `legacy`, `revision` and `urls` as the design lists (the page's `expected` is the revision), with the manager judging a `{bind, port}` save's port on the chosen addresses rather than `0.0.0.0:<port>` and its `node-listen-unavailable` argument being the port, not the raw JSON (P3), and so `pai node set --bind` prints the restart notice only on a change, and the server document's `interfaces` read from the manager's list rather than `net_ifaces`; LO5 done (the Web UI and Instances range saves send the row's `revision` as `expected` when it has one), 66b also takes from the 66a review: a `bind-interface-unknown` refusal marks the ticked box its `args[0]` names (else the first ticked box, else the All radio), replacing 66a's "first ticked box not saved" guess, with a test of two ticked boxes where the refusal names the saved one; Settings > Gateway's Address row reads "port N on <choice words>" (`bind-clash-value`) and its network line follows `bind`, not the old `effective` address (designer A2); the gateway's `settings-bind-legacy` Notice (brief 2.4, with BW.7); BL6n done 2026-12-12 (brief 72: the server profile's Bootstrap interface a one-pick list of the node's interfaces, lo first and the default, a saved name missing from the list kept with a note; its seven overnight decisions to confirm, the lo row keeping the file's form and a public interface asking no confirmation first); the designer's review of BL6n at the next UX check run; BL6r done 2026-12-12 (user: once Restart is clicked in the save's question no Saved line stays, the page head carries the run; `instance-bind-saved-restarting` retired; left: fe/briefs/66-bind-choice.md ~331 and ~406 still describe that line, the designer's to update); Design review of LV7, NP and the history (2026-12-12): NP met; LV7 and the history fixes in progress (the CPU chart's scale, the axis labels beside the plot, the Figures table in a 20rem scrolling box: user 2026-12-12, the time column's breakpoint at 16rem, Download aligned with the field, the alert icon, the box height, the filter row wrapping, the UX check's reset and skeleton selector, logs-empty's Follow clause dropped until part C, a no-break space in 10 000); advice for a later slice: the charts of a row sharing a baseline, the log skeleton reserving the toolbar's height, the download alert under the toolbar; PC1 done 2026-12-12 (PageCopy sets its mounted ref in a layout effect, so a Copy pressed in the commit that shows the button says Copied.); UX bugs, now brief 76 (`fe/briefs/76-ux-bugs.md`, 2026-12-12; the user accepted that a control partly under the sticky Save bar is not a 2.5.8 failure, so bug 3 is a UX-check exemption, no page change; bug 1 is the Bootstrap interface line printed without BindLine's break points, bug 2 the Copy button centred on a two-line URL): UX bugs found by the NP design review's check run (2026-12-12): the server profile pages scroll sideways at 320 px with 200 % text (scrollWidth 443 to 533, 14 states, all three browsers); Settings > Gateway's client URL sits 13 px and its label 6 px off the Copy button's centre (60 CU.9, 1280 px); axe target-size on the Assets card's second source picker button at 320 px under the sticky Save bar (Chromium, model-profile-open and three more); DP1 done 2026-12-12 (the Downloads panel clears its busy flag with the re-read that shows the cancelled job, so a Discard pressed at once is never dropped); BL6p and BL6p2 done 2026-12-12 (the Dynamic save's status names the port the manager drew, the answer's `port`; the restart question names no instance; left, low: a Start or Restart refused right after a Dynamic move, before the list re-read, names the old port in its alert, InstancePage.tsx `run()`'s `shownName`); NP (brief 74, `fe/briefs/74-ngram-card-polish.md`, NP.1 to NP.11: the n-gram card's In use box in each group's heading, a 3-line intro, a visible line under an unticked group's heading after a refused save; brief 43's follow-ups; its two questions taken with the recommended option overnight 2026-12-12: the intro drops the drafter-type list, the box's name is the type alone); web test flakes under full-suite load (FL): Testing Library's asyncUtilTimeout raised to 5 s in fe/src/test/setup.ts and Vitest's testTimeout to 15 s (FL1, 2026-12-12); two clean-worktree runs green at 49 and 52 s under load 26 to 36, as fast as before; about 40 `document.activeElement` checks right after a `findBy` of an error message (BindChoice*, Downloads48a, SaveAlertClean, ServerSave, SettingsGatewayLimits68, SettingsGatewayKeys61b and others) need a per-case look; BL6 the web UI from brief 66 (`fe/briefs/66-bind-choice.md`: 66a, the shared control and the Gateway section, done; designer advice left for 66b: each address line at most `--space-1` under its name with rows `--space-2` apart, the save verb named by its section; 66b the Web UI section, 66c the instance page's Address section done 2026-12-12 (the bind choice with pending rows while the interfaces are read, the designer's D3 closed); its questions answered (a) while the user was away) (user, 2026-12-10: saving a different address or port of a running instance asks for confirmation first and, at OK, saves and restarts it, so the instance and the gateway never sit on two addresses; a stopped instance just saves), BL7 `bindMoved` (optional, later), BL8 docs; moving the real web UI on this node needs the user's go-ahead; then NS6w, the models folder saved on Windows (user, 2026-12-11; today refused there, `manager.ini` edited by hand): after CM's Windows path, the architect designs the access check per instance account (each instance its own `NT SERVICE\llama.cpp_<id>`, the manager LocalSystem, so no single account to probe as) and writes into a folder those accounts may modify without a planted junction redirecting a SYSTEM write or delete; then the manager, the bff's `readOnly` dropped and the page's field shown on Windows, checked in Windows CI; then brief 64 (`fe/briefs/64-small-leftovers.md`: LO1 built (the node page's Gateway row; the designer's advice left: at 320 px fit Read again and Copy this page on one row; the Gateway row showing the gateway's client address when running comes after the bind work, user 2026-12-11, one small slice reading the same address Settings > Gateway copies), LO2 built (Network's loopback note only while clean, the way-back command breaking only at spaces through `CommandText`), LO4 built (a page on `*.localhost` or an IPv4-mapped loopback counts as the server machine), LO2b built (b8daa2cd: the confirm's command on its own block line, the sentence beside the icon, a `<wbr>` after each `:` and `]` of an address; the UX check reaches the local Notice through a per-state `host` route to pai.test); the Save button's jump when the note goes stays as built (the designer's preference, user to confirm); a light code surface for the Moved panel's command is a low-priority preference, LO3 a shared CopyValue with Copy for the moved link and command; the state word alone on the row and the note hidden while dirty are the designer's defaults, open to the user), then NS8, NS7 (the gateway switch) right after NS4 since a stopped gateway has no action on its page. Done when each category's keys are read and saved from its
page, each save checked as `pai` checks it, and the web UI's own move ends on the new address.

**Bugs first (user, 2026-12-01):** the open defects come before any other step but 13f (user, 2026-12-04: Settings right after 13e), in this order:
(17, the entry save refusing a cleared key, closed 2026-12-03; 18, the download refusing the engine's first state, closed 2026-12-06) then
RCCL off at boot: built 2026-12-08 as brief 47 (NcclSocketIfname, default lo, exported on Linux with CudaAllreduce nccl or unset; `pai server set --nccl-socket-ifname`; the server profile page field), deployed 2026-12-08 (Qwen4's process carries NCCL_SOCKET_IFNAME=lo and loaded with RCCL); open only until a boot confirms it; brief 47's leftover: the Save bar's "Not saved: correct the marked fields." stays after no field is marked any more (designer, a preference). Seen 2026-12-07, new board with both R9700 on CPU ports Gen5 x8): an instance loaded before the NIC had an address (network-online.target was reached at 23:50:42, enp19s0 got its address at 23:50:57, the load ran 23:50:53) fell back to the internal AllReduce, because RCCL's bootstrap needs a socket interface: reproduced with a standalone RCCL program (NCCL_SOCKET_IFNAME=nonexistent0: ncclCommInitAll invalid usage; =lo: init OK, P2P direct); the journal holds no NCCL line for that load (the clone's ggml has a `NCCL init failed` warning; checked 2026-12-08, none logged). Fix (user, 2026-12-08, brief 47 `fe/briefs/47-nccl-socket-ifname.md`, NS.1 to NS.15): the server profile key `NcclSocketIfname` (default `lo`: one node, every rank in one process; one plain interface name, NCCL's `^`, `=` and `,` refused), which the launch exports as NCCL_SOCKET_IFNAME when the AllReduce is `nccl` or `default` (ggml tries NCCL first under `default` on Linux), shown on the server profile page under its AllReduce choice for those two values, and set by `pai server set --nccl-socket-ifname` in the same slice (with a `pai server show` row); cost measured by hand on Qwen4, same 9k request: RCCL 3017 pp / 89.6 tg t/s against internal 2907 / 86.4. Then
every instance lists every cached model (seen 2026-12-06), fixed by download then move (user's choice 2026-12-06 over patch 0008, a requirement change: no model profile names `hf-repo` any more; the manager downloads as the instance account, moves the files into the folder's layout, creates the profile with paths and keeps repo, tag and commit in `model-origins.ini`; instances get a missing `LLAMA_CACHE`; the existing Qwen4 cache is adopted by rename and profile `1ffa699d` rewritten), with the user's added requirement that removing a model profile asks whether to remove its linked files (a file another profile uses is shown in use, never ticked). Design: ARCHITECTURE.md "An instance serves only its own model profiles", slices CM1 to CM9 there, CM3b the file delete; CM1 built 2026-12-06 (its review: the instance path's `[Node] ModelsDir` read in `launch::instance_command` now feeds only the overridden LLAMA_CACHE, dead code with tests pinning nothing, removed once the render's model paths are confirmed pinned; until CM5 adopts the Qwen4 cache here, :8580 must not restart under the new manager); CM2 built 2026-12-06 (its review: `Category` is defined in both `pai_core::hf_download` and `pai_app::model_scan`, keep one by re-export; three linked_files tests exist in both crates); CM3 built 2026-12-06 as Manager methods (start_download, downloads, cancel_download, discard_download), not yet on the pipe or D-Bus: that wiring is its own slice before CM6, and it keeps the five download refusal keys decodable; its review leftovers: refuse a comma in a sidecar name, a request-field refusal text that does not say "placed path", drop the test-only `DownloadJob::staging_dir()`, and the swap-after-check window (a placed file the instance account replaces by a link after check_placed) stays until every root reader of a profile's model path opens without following links); CM4 and CM6m built 2026-12-08 (rule 6 on every model profile write, pai's save, the instance entry; download rows with name and repo, a taken name refused at start, discard drops failed and cancelled jobs, ModelOriginAs, PROTOCOL 7); CM6 built 2026-12-09 (POST/GET/DELETE /api/downloads, GET /api/profiles/model/{id}/files, DELETE ...?files= with even_if_shared always false, the read's origin, which a failed origin read leaves null; download-unknown for an unknown job; documented in crates/bff/README.md and fe/briefs/api-contract.md); CM4c built the same day (every arg and env name of the fetching flags, from llama.cpp's common/arg.cpp); Brief 48 (fe/briefs/48-downloads-and-file-delete.md, CM7a-d) needed, before CM6: CM6m (built), four manager changes (each Downloads row carries name and repo; a start refuses a taken name before downloading; a discard drops the stopped jobs that are not done from the list; a read of model-origins.ini returns a profile's origin); CM6 and CM7a-d are built (CM7a-d 2026-12-09: the create starts a download, the Models list's Download panel, the delete that lists the linked files, the origin row); then CM7f (built 2026-12-09, brief 50 met; the designer's review advice on CM7a-d, brief 48: the panel's starting state at once after a 202, the sidecar lines in the quant's control column with the drafter's base name only, Create and Cancel that do not move while sending, the panel on the table card's surface with a visible bar track; and the reviewer's notes: a 504 start with a panel already shown focuses before the read finds a job, a late Cancel refusal clears a Discard's busy state, DeleteFiles readOf checks every field it reads, a second job that fails before any read leaves the first one shown done; the UX stub's finish counter resets on __set, and a check state for a cancelled job; from CM7e's review: after a refused save, scroll the picker's box into view before focusing the combobox so the notice shows, shorter mmproj-download-dropped and draft-download-dropped texts (at most 4 lines at 1280 px), --space-3 above the held-key notice, a geometry state that picks a drafter file and the changed bar ending at the status line's bottom when it holds text, pickMark gated on a blank model, and the page's refusal branches for hf-repo, hf-file and hf-repo-draft that 49.8 made unreachable), then CM7g (built 2026-12-09; brief 50's open notes: every save-refusal focus goes through focusControl's Save-bar measure, not only the picker boxes: a 422 on the n-gram setting still ends its error line under the bar at 320x568, and the rebase path's plain focus; the flaky tests seen under load were moved to waits on 2026-12-09), and CM7e (built 2026-12-09) (user, 2026-12-08): the model profile page loses its Hugging Face choices (brief 49, written 2026-12-09 with the designer's assumptions: a held download key is dropped on the next save; the bff slice that would remove the save's repo checks the web no longer reaches is dropped (audit 2026-12-09: the checks still fire on a section that holds hf-repo, hf-file, hf-repo-draft or mmproj-url, and any API client can still send those keys, since checks::WEB_MODEL_PROFILE_KEYS lists them; only the string api-model-profile-bad-draft-source is dead, removed with CM7h's web slice); then CM7h (built 2026-12-09: CM7h-a the bff's null, CM7h-b the web's Remove after brief 51; user, 2026-12-09): the held-key notice of a model-url or docker-repo gets a Remove that drops that key on the next save, like the download keys, after a designer's brief); sidecars always download with the model (user, 2026-12-08). CM4 to CM7e are one deploy. The CM verbs' wiring built 2026-12-08 (CMWa, CMWb: LinkedFilesAs, DeleteModelProfileWithFilesAs, StartDownloadAs, DownloadsAs, CancelDownloadAs, DiscardDownloadAs on D-Bus and the pipe with client calls, PROTOCOL 6; the list is gated as configure, like the rest of the download verbs; for CM6: the bff sends even_if_shared false, a bff test pins it); CM1 and CM5 deployed 2026-12-08: the Qwen4 cache adopted on this node (3 shards to models/, the projector to mmprojs/, the drafter to mtps/, the cache folder and its unlinked 2 GB blob gone, profile 1ffa699d on paths with spec-type unchanged), instances on LLAMA_CACHE=/var/lib/llama.cpp/no-cache, :8580 lists only Qwen4 and :8581 only the embedder; CM5 built 2026-12-08 (the adoption at the manager's start and before a Start or Restart, as the instance account; a Restart of the instance that serves the repository never adopts, since it is still busy at the check: a Stop then Start does; residual: a child killed or a lost reply during the renames leaves the files placed and the pool on hf-repo, fixed by hand, a later hardening treats a dangling blob whose target exists as placed; no test pins the Restart ordering); CM3b built 2026-12-07 as Manager methods (linked_files, delete_model_profile_with_files), same wiring slice; its review leftover: a pre-flight check of the instance account before the section is deleted, so a broken account refuses the delete instead of leaving orphan files (CM1 not deployed before CM5 ran here; CM4 to CM7 one deploy; Windows refuses the job, the adoption and the file delete for now). Go-ahead given (user, 2026-12-06) for CM5's adoption on this node and the instance restarts after CM1 and CM8. CM8 is two slices: CM8b, the web half (the download warning gone from the Overview tile and the instance page, its strings and UX states, fe/DESIGN.md), and CM8a, the Rust half (the warning rows, `InstanceWarnings`, the client and bff field, `pai instance list`'s line, `download_targets`, `probe-write` with the service's write probe, and `dedup-cache-models`; `write_probe.rs` keeps only `probe_group_list`, which the jobs' privilege drop uses, a rename left for later), are built (2026-12-09); CM8 closed 2026-12-13, verified: deployed (the node runs the 2.99.5 packages), the embedder's render carries no dedup key (the 2026-12-12 port re-key's save rewrote it, and the instance restarted 2026-12-13 and runs from it; the stopped `e3c2f44b`'s render is written fresh at its next start), and the READMEs dropped `InstanceWarnings` (296456f9, `crates/README.md` names it). Then 66e done (the legacy Notice level with the legend, named in the fieldset's description, Save brought into view after a failure; its leftovers go to GQ5a: a test of the gateway's network failure, the index.css comment saying higher specificity, `scroll-margin-block` on `.section-save` so Firefox at 320 px keeps the focus ring in view). 66g, from the designer's 66c review (2026-12-12), each with its criterion: Save `aria-disabled` while the Address section is clean or saving (a click sends nothing, opens no group); from 720 px Save, its status and the confirm group start at the control column's left edge (+-1 px), the verbs at that edge; once the head's restart has answered, the section's "it restarts" line ends (as 56 RO.14); and the UX check's 66c states (the stub's instance rows with `bind`, `dynamicPort`, `urls` and a `bind=` knob, an `addrput=` knob; states instance-bind, -pending, -restart-ask at 320 px and 200 % text, -legacy, -read-failed, -no-free-port, overview-bind), plus the flaky 66a BC.3 test awaiting its description; 66d, from the designer's 66b review (2026-12-11), each with its criterion: the checkbox's centre within 1 px of its name's centre on a one-line row of `.check-list.devices-rows` (today 3.2 px high, `align-items: flex-start`, a rule shared with the GPU list: measure both), the moved panel's command keeping each `--flag value` pair unbroken (still breaking an IPv6 value at its colons), the Gateway page's Address sentence in the body font with only the values in monospace; optional, a shorter move question when a Notice follows. Four web tests flaked under full-suite load (Downloads48b 48.16, NamesPagesV2b2 28 V2b.1, SettingsWebMove57 57 WA.8, CopyFacts17f 17 U17f.5): fixed 2026-12-12 (1d05df57: a press right after a findBy can land before the component's effect, so the tests flush the effects before pressing). Then the node page's live GPU memory (user, 2026-12-06: the memory meter of ROCm1 always reads 0, because `ProbedGpus` caches the engine's `--list-devices` free MiB from the manager's start). Design: ARCHITECTURE.md "Live GPU memory on the node page" (2026-12-09). The memory is the host's, not an engine's (user, 2026-12-09: "it cannot be llama.cpp that owns this; how will we do it when we have several engines?"). The manager reads each amdgpu card's `mem_info_vram_total` and `mem_info_vram_used` from sysfs, keyed by PCI address, on the existing node read (`NodeInfo`, `/api/node`; user's choice). There is no new verb and no llama.cpp patch. The iGPU shows as its own row with its carve-out (user's choice). On Windows there is no live value for now, and a node with no live reading keeps the probe's meter labelled with its time (user's choices). The engine probe stays for placement. Slices: LM1 (pai-core `host.rs`, the sysfs read and its reasons; built 2026-12-09), LM2 (the join and `node_info`'s read time; the bug's pin; built 2026-12-09, its client wire fills placeholders until LM3, so LM4 must not ship before LM3), LM3 (the D-Bus and pipe wire, PROTOCOL 8; built 2026-12-09), LM4 (the bff's `/api/node` fields, then its README and api-contract.md; built 2026-12-09), LM5 (`NodePage.tsx`, after the designer's brief 52; built 2026-12-09), LM6 (the node page's GPU memory rows, the designer's brief 79 `fe/briefs/79-node-gpu-memory.md`, NM.1 to NM.12; built 2026-12-13). Every slice deploys on the standing framework go-ahead; there are no instance restarts. Then the vacuous focus pins (tester, 2026-12-06, found while fixing the Read again focus race): closed 2026-12-13. The audit checked all 22 `arrived()` callers in `fe/src/test/bff.ts` and the two named `settled()` tests (the HfConnect33 cancel and the NodeLink34 NL.6). Four "Read again" tests in `fe/src/NamesPagesV2dRest.test.tsx` were genuinely vacuous: the server profile page focuses the h1 on mount and `PageHeading` reuses that one element across states, so focus already sat on the target before the press; they now focus the trigger (`again.focus()`) before the click, so the focus check can only pass because the press moved it. The other 18 callers are left with their reasons (arrival-only pins, traversals between distinct pages where the target h1 is a new element, focus on BODY before the navigate) and the two named tests are left (the HfConnect33 E2.9 already focuses its trigger, the NodeLink34 NL.6 is a legitimate stay-pin per brief 34 NL.6, no move to prove). No production bug; the tests stay green (129 passed over the three files, typecheck, lint and format clean) and the reviewer found no open defect. Then the ROCm profiler that cannot attach (user, 2026-12-06: server profile 180f7be5 has `RocprofAttach = true`, so the instance on :8580 exports `ROCP_TOOL_ATTACH=1`, and every start logs `failed to load a library containing 'rocprofiler_attach_set_api_table'. Tried: librocprofiler-sdk-attach.so` and `Proxy queues for attachment are enabled, but the attach library was not found`): the `llama.cpp-rocm` package bundles `librocprofiler-register.so.0` in `/usr/lib/private-ai/lib` but not the rocprofiler-sdk attach libraries (`librocprofiler-sdk-attach.so*`, `librocprofiler-sdk-rocattach.so*`, in the TheRock dist's `lib\`), so `rocprofv3 --attach` can never trace the server. Closed 2026-12-08 for Linux (189071dc: the package stages the attach library and the SDK beside the register, with their licences; d78226ab: installed here and verified, rocprofv3 as root traced the serving :8580, 30346 kernel rows in 6 s, target alive with RCCL and MTP on; the optimize-preset skill says how to attach, the trace folder must be writable by the instance account). The Windows package bundles them too now: the `dlopened` seam (`xtask/src/common/dlopened.rs`) copies the attach family flat beside the register with its PE import closure, only with the register staged, mirroring the Linux fix (2026-12-13); its fixture-dist tests run on Linux and the Windows code is cross-checked, the real attach is checked when the package is built against a real dist. Left: a non-root ptrace over the instance account stays unverified. Then the Hugging Face model the instance cannot download (user, 2026-12-06: the instance on :8580 with Qwen4-35B-A3B from a repo answered 500, `failed to write file: /mnt/data/llama.cpp/models--ggml-org--Qwen4-35B-A3B-GGUF/refs/main`: the instance account `private-ai` could not write the node's models folder; the user remounted it group `pai` writable): designed 2026-12-06 in ARCHITECTURE.md "A download the instance cannot write": the manager probes, as `private-ai` with its groups, the folders a download key writes; a write that adds a download source to an instance's render is refused with `models-dir-not-writable`, and the instance carries a derived `warning` (start not refused); slices DW1 (pai-core: DOWNLOAD_KEYS, download_targets, the key; built 2026-12-06), DW2 (manager: `probe-write`, no Command::uid; built 2026-12-06), DW3 (the refusal on every adding write; built 2026-12-06; its review left, none blocking: pin the probe called exactly once with two added sources, the refusal naming a folder other than the first, an entry add and a profile delete that add no source never probing; and a new instance whose profile already carries a source is not probed, outside the design's three writes: the architect decides with DW4), DW4 (the warning on both transports; built 2026-12-06), DW4b (built 2026-12-06; left from its review, none blocking: the boot refresh holds `writing` for every instance with a source (N x the probe bound), so its doc comment should say so, or probe outside the lock and store under it; a runtime instance delete keeps its warning row until the next refresh, and no test pins the row drop), DW5 (bff; built 2026-12-06), DW6 (web, `fe/briefs/44-download-warning.md`; built 2026-12-06), DW6b (built 2026-12-06: the five save refusals show `api-models-dir-not-writable`, the save alert wraps; left from the designer's review: `api-models-dir-not-writable` names the folder once, since at 320 px the Save bar holds 61 to 94 % of the screen, and an instance's `<engine> :<port>` name keeps a no-break space so the port does not wrap alone), DW6c (built 2026-12-06: the instance page's own shorter text, the folder once in monospace; the designer's optional further cut for phones, the account first, waits for a slice that measures it at 320 px), DW7 (`pai instance list`; built 2026-12-06; left from its review: pin the warning's line after the row's, on its own line, with a reason present), each with its Done when in the record. User's choices the same day: the warning only (no /models exit code before 13d), Windows not now (answers writable), the package does not add `private-ai` to `pai`. Also seen there: `llama_params_fit is not implemented for SPLIT_MODE_TENSOR`, a warning, not the cause, then
the stop that hangs until SIGKILL (step 1, "A stop that hangs"; also the 2.99.2 order's item 3, before
UL0's deploy); designed 2026-12-02 in ARCHITECTURE.md "Amendment: a stop that ends after
the save": the instance unit's `TimeoutStopSec` goes from 300 to 250 s with `SuccessExitStatus=SIGKILL` (S2), `save-slots` keeps only
the save inside its 240 s budget, and systemd's two windows (the `ExecStop=`, then the wait after SIGTERM)
do the rest (S2 built 2026-12-02, it ships in llama.cpp's package); the check is read in the journal of
UL0's restart, which also installs that unit. User's choices the same day: systemd's
windows rather than a grace in `save-slots` (a 30 s, then 120 s, grace proposed and dropped), no
`MemorySwapMax=0`, the check folded into UL0).

### 19. A web UI defect the user met on 2026-12-04

Reported by the user after 38F's deploy, to fix right after DL1 (two more that day: Save not enabled after a Hugging Face pick on the create form, the expected state of a just-created profile, user; 19b, the tag suggestions left open after a confirm, closed 2026-12-04):
- **19c.** (A requirement change, user 2026-12-04, replacing 13g's "mmproj local only".) When the main model
  comes from a Hugging Face repo, the MMProj and Draft model pickers offer that repo's own files. User's
  choices (questionnaire, same day): projector None means really none (`no-mmproj = true`); a free pick
  among every projector of the repo; drafts both the attached sidecars (MTP, DFlash, DSpark, Eagle3) and
  separate small models of the repo; the instance profile entry's vision rows count a repo projector, in
  19c. Design: ARCHITECTURE.md (11), option B (`mmproj-url` bound to a derived `mmproj` path by the
  manager, no patch; the default the user may still change to C, a patched key), brief 40 (to revise to
  (11) before 19c-F). Slices: 19c-K1 built 2026-12-04 (core and manager: URL, path and drafter-kind functions, key lists,
  the binding rule, `pai`'s fields), K2 (the listing's `projectors`, `drafters`, `sidecars.drafter`, built 2026-12-04), K3 built 2026-12-04
  (the bff save checks; also from K1's review: the aliased projector-off switches through `bool_value`, the
  test-only `projector_binding` wrapper removed, a pin that `mtp` inside a model name means a drafter), K4 built 2026-12-04 (`pai`'s readers: `--delete-files`, `gguf.rs`, the bench draft-off; and K3's review test gaps: the derived mmproj under a stub models dir other than the default, a Changed retry with a projector or draft in the body, touching only hf-repo while the old repo's URL is held, draft-is-model with hf-file unset, two draft-* entries in spec-type), F (the web, brief 40 F.1 to F.16, built in two slices, Fa F.1 to F.8 with F.4a and F.7a on 2026-12-05 and Fb F.9 to F.16 on 2026-12-06 (the draft from the model's repo: drafters first then every model row smallest first, the main row disabled; the save writing hf-repo-draft, model-draft and spec-type's draft entry; the refusals; the clash lines in the checked choice's control, named in the bar after a read again);
  with the texts of K3's five bff refusal keys in en_US.json, `api-model-profile-projector-not-in-repo` and the four draft ones; with the designer's two DL1 notes: the projector note in the control column, 16 px after a radio group; and 19d-F1's clash line and Use this value on the mmproj, draft and Hugging Face pickers, which F1 covers only for the model file: the reviewer's D1b),
  DR and NG built 2026-12-06 (brief 42), its follow-ups 2026-12-06 (brief 43); left from the designer's review of brief 43, one small web slice, a designer brief first (`fe/briefs/43-ngram-card-follow-ups.md` "Follow-ups"): fold each n-gram group's In use box into its heading line, the card intro at most 3 lines at 1280 px (4 today, measured before adopting), and a visible link between a refused save's focus on an unticked box and the error below it (a hint under the box, or a forced focus ring).
  - **19e.** (A requirement change, user 2026-12-06, replacing 19c's "drafts both the attached sidecars and separate small models".) The Draft model picker lists only the drafters the manager recognises (MTP, DFlash, DSpark, Eagle3), from the repo and from the models folder (by the `mtp-`/`dflash-`/`dspark-`/`eagle3-` name rule, Browse's show-all escape removed, user 2026-12-06); plain models are hidden, so draft-simple with a separate small model is no longer offered there. A profile that already names a plain draft model keeps it and shows it. Brief 46 (slices 19e-A, 19e-B). 19e-A built 2026-12-06; 19e-B (a draft from another Hugging Face repo) dropped 2026-12-09 as obsolete: brief 49 took every Hugging Face choice off the page and the manager refuses `hf-repo-draft` on every write since CM4 (designer, brief 53's audit); its review leftovers, the list error and the `model-profile-repo-rebased` state, went with it, and these may still apply to the folder-only draft picker, unchecked: the list error named twice by the group's aria-describedby (gate it on `listEmpty`), the UX state `model-profile-repo-rebased` whose draft click is a no-op (click None), and the designer's advice: A model file reached from another saved source starts empty, a kept plain draft whose spec-type names a drafter kind says so, shorter kept lines, drafter rows by base name, the Assets Drafter row in words, and a "Drafter file" label on the draft's folder field. Done when the picker lists no plain model and a saved plain draft still shows.
  R (one real load on this node: the user's GPU go-ahead). Done when each pick saves, renders and loads.

### 1. Run llama-server as a service under `private-ai-manager`

Covers: R8. Built, installed and running on this Linux node; on Windows it has run only in CI with the minimal
engine (the design: `ARCHITECTURE.md`; what was decided and done: `git log` of this file). Left:

- Linux: a user outside `pai` refused by polkit, in a real session.
- Windows, on a real machine: the services, the pipe and an instance started under the SCM on the GPU (LocalService
  the fallback if GPU compute fails from session 0): with step 9.
- The 240 s save budget and the stop timeouts set from a first measured save.
- Watched: a start that took 9 minutes before the backends had loaded, on a busy disk with the memory in swap
  (2026-11-25, twice).

- Done when: each line above was seen in the real thing.

### 2. Rename the project to private-ai-framework

Covers: R9. Done in the code, the packages, the paths and the docs. Left, the user's:

- Rename the GitHub repository (Settings > Repository name). GitHub redirects the web pages and git operations but not
  the Pages site, whose URL changes. Then, ours: `git remote set-url`, and the URLs in `README.md`, `docs/README.md`,
  `tools/site/src/main.rs`, `fe/src/About.tsx` and `.github/workflows/docs-site.yml`. Never create a new repository under
  the old name (it breaks the redirects). Renaming the local folder too moves Claude Code's per-project memory, keyed
  by the path: copy it over.
- The in-place upgrade of an installed 2.4.0 on each OS, the user's config and data found after it.

The specs `standard-1.0.ini` and `standard-1.1.ini` keep the old binary name in a comment: frozen by sha256.

- Done when: nothing outside the engine's own names, the frozen specs and bench.db history says `llama.cpp-framework`
  or `llama-cpp-config`, and the upgrade was checked.

### 11. Decouple the framework from its engines

Covers: R12. Built; installed here on Linux, and built, installed and removed in CI on Windows and macOS with the minimal
engine. Left:

- Nothing pins the llama.cpp release across the three build machines (`xtask/src/common/llama.rs` takes the newest tag):
  each package says its own release; decide whether a release run names one.
- A 2.4 macOS install in `/opt/llama.cpp` is not removed (`docs/build-macos.md`): accept or fix.

- Done when: both are decided and, if a fix, built.

### 14. The director governing several managers

Covers: R13. Asked by the user on 2026-11-15: a component above the managers, on a different server,
that governs several of them; a bff connected to it is offered node management as well.
Scope (user, 2026-12-04): the director manages all of PAI's modules on every enrolled host, the web UI, the gateway and the
manager's node settings, while each manager manages only its own machine's (user, 2026-12-10: at some point an "add a gateway" action configures a remote gateway, one on another host, from the web UI, through the director only; without a director a gateway is installed only locally, beside its manager, and the manager offers no "add a gateway") (`ARCHITECTURE.md` part 2, decision 9: the director forwards the node-settings verbs and the node's file wins, a gateway with no manager is managed in its data plane only, a remote web UI move is forwarded; user, 2026-12-04).

Revised by the user on 2026-11-22: the director is a role of the one `pai-manager` binary
(`pai-manager director`, its own unit and unprivileged account: `ARCHITECTURE.md` part 2, f3c7cde), and
the web UI is one interface for manager and director (N1's Nodes and Profiles menu). Promoting and
adding nodes from the web: a **Nodes page** (an overview of the nodes: name, state, version, instances)
with a **+ Add node** button; on a single node the + explains that this machine becomes the director,
asks to confirm, promotes it (`pai node promote`, which also stays on the command line for headless
nodes and scripts), then asks for the one-time code made on the other node. Designer's brief first. A dedicated
director (a small machine that runs no models) is the recommended setup (user, 2026-11-22): the + flow
says so, with the reason, before promoting a node that runs instances (a fully compromised machine
gives away the CA with it), and the install docs present it first; promoting such a node stays allowed.

The node's manager without root or LocalSystem (user, 2026-11-22: "sia per Linux che per Windows";
`ARCHITECTURE.md` part 2, "The node's manager without root or LocalSystem", accepted by the user on 2026-11-22): the manager runs
as `private-ai-manager` (Linux) and `NT SERVICE\private-ai-manager` (Windows); a small privileged
helper keeps the few verbs that cannot be scoped (Linux: password check, boot on/off, director on/off;
Windows: create/repair, delete, boot on/off of instance services). Slices P1 to P6 at the head of this
step, before slice 1, which would otherwise create the node key as root. Models are then read only
where the instances can read them (`/var/lib/private-ai/models`, or a folder readable by `private-ai`).

Design accepted by the user on 2026-11-15: `ARCHITECTURE.md` part 2 (a separate unprivileged
process, the `director` role of `pai-manager`; the manager protocol over mutual TLS 1.3 with pinned fingerprints, off on a node
until its administrator enables it; join by a one-time code; every `pai` member of the director's
machine administers every joined node; Linux director first, Linux and Windows nodes). The
slices, each test first, with the outcome each shows, are in `ARCHITECTURE.md` "Slices":

1. Node identity (`pai node show|enable`). 2. The TLS listener with pinned fingerprints. 3. The join
   (code, `Join`, `leave`). 4. Delegated rights and per-change logging of who acted. 5. The
   director: its key, the node list, adding a node. 6. Its local socket, open only to the bff's
   account. 7. The bff's hub mode against a fake director, local mode unchanged. 8. The web UI
   (designer's brief first). 9. Linux packaging, then the user's run on two machines.

- Done when: a bff in hub mode lists two joined nodes and starts and stops an instance on each, on
  the user's two machines, and every local-mode test still passes.

Added (user, 2026-11-21): **the director hosts the models for every node** and offers the joined
nodes an endpoint to download them into their local models folder. To design with the architect (who
may download, over which channel and identity, integrity checks, storage and quotas on the
director, resumable transfers, how it relates to a node's own Hugging Face downloads), then a
slice after 9; the done-when gains: a node downloads a model from the director into its models
folder and an instance serves it.
Decided (user, 2026-11-21): **the director is the name** (since 2026-11-22 a role of `pai-manager`, `pai-manager director`, not a binary of its own: above; started by its own unit under its own account, not as a child of the manager, which without root could only give it the manager's account and so the CA key: confirmed by the user on 2026-11-22); **its links
with the nodes are secured by a private CA in the director**: at the join (one-time code) a node sends a
CSR and gets a short-lived certificate (about 30 days) renewed by itself over the mutual TLS channel;
the director's own certificate comes from the same CA; revocation is a refused renewal plus a deny list.
This replaces the pinned fingerprints of the 2026-11-15 design. mTLS 1.3 encrypts and authenticates
every link; signatures only where proof is needed afterwards: the director's commands recorded in a
node's log and the model store's manifest. The architect revises Part 2 and its slices 2 and 3.
Also (user, 2026-11-21): no offline root (a compromised director is already total compromise); a node
joined to a director accepts no communication that is not authenticated with the director's
certificates it holds in its cache (no fallback, no plain or unknown peer); renewal is automatic, well
before expiry.
Answers (user, 2026-11-21): the CA key in a 0600 file on the director; an expired node joins again (no
grace); ECDSA P-256; the CA lasts 5 years, rotated at 4. Designed: ARCHITECTURE.md Part 2 "Identity and
joining" (slices 1 to 5, 3b, 10, 11). Renewal (user, 2026-11-21): node and director certificates last 90
days and renewal starts 30 days before expiry; while the node is connected it retries every 5 minutes
(fixed, no backoff); a node that was disconnected tries at once when it reconnects.
Decided (user, 2026-11-21, ARCHITECTURE.md "The model store", slice 10): nodes pull from the
director over the step's mTLS channel; the store is filled from Hugging Face (checksum checked)
and by upload; one size cap on the store.
Also (user, 2026-12-14): the entry copy (step 17, built 2026-12-14) reaches the other nodes here. Once hub mode exists,
the web's source picker and `pai` list and copy model entries of every joined node.

### 4. Decide whether to bring back patches 0002 to 0004

Covers: R7.

Patches `0002`, `0003` and `0004` were removed to reduce the maintenance cost, in the same change that moved
to v0.9.0, and performance dropped. Swift-1.5-Qwen3.8-27B on 2x R9700, Linux, preset temperature, one
repetition per prompt on 2026-11-04 (a quick check, not recorded in bench.db), against the 5 repetitions of
campaign `swift27b-standard-1.0-2xr9700-linux-20261031` on v0.8.0 with the patches:

| Prompt | Prefill t/s, before | Prefill t/s, now | Decode t/s, before | Decode t/s, now |
| --- | --- | --- | --- | --- |
| 43k | 1125.4 (1124.5-1128.2) | 1077.2 (-4.3%) | 59.3 (57.0-60.8) | 56.1 (-5.4%) |
| 110k | 960.1 (958.7-962.1) | 893.4 (-6.9%) | 59.2 (48.7-67.0) | 59.6 (+0.7%) |

The prefill drop is outside the spread of the old runs. Decode at 43k is just below it on one repetition and
decode at 110k says nothing, so decode is still open. Another job was running on the machine during the check.

**Not established yet: how much comes from the missing patches and how much from v0.9.0.** The two changed
together. To separate them:

1. Repeat both prompts on an idle machine with temperature 0 and no drafter (the `engine` pass of the standard
   spec; v0.8.0 recorded prefill 1210.3 and 1025.5, decode 27.1 and 24.5 t/s).
2. If the drop holds, build v0.9.0 with the patches back and measure again, one patch at a time.
3. Weigh each patch's gain against its upkeep, and bring back the ones that pay.

**Bringing a patch back.** Take it from the last commit that has it (`git show 54396fb:patches/llama.cpp/<name>`),
with its section of `patches/llama.cpp/README.md`, and refresh it for v0.9.0. `0002` applies as it is. `0003`
needs a context change in `fattn-mma-f16.cuh` (`nullptr` became `indices`, #29510). `0004` loses the hunk adding
`<algorithm>`, which upstream now includes. Bringing `0003` back also means restoring the `HipFaBand` option of
the configurator, removed with it.

- Done when: each of the three patches is either back (refreshed, measured, recorded in bench.db) or
  left out with the measurement that says it does not pay, and `patches/llama.cpp/README.md` says which.

### 5. Re-measure the presets on the current release

Covers: R6, R7.

Do it after step 4, on the patch set it settles on: the figures below were written for v0.9.0
without patches 0002 to 0004.

Every recorded figure the guides hold from v0.7.0 and v0.8.0 ran with the FlashAttention band (0003),
the sampler probe (0002) and, from 2026-10-21, host buffers pinned for every runtime (0004), except
campaigns `27b-kv-f16-20261016`, `coder390-device-order-20261019`, `coder390-windows-vs-linux-20261020`,
`flash-next-moe-cache-20261016` and `flash-next-no-host-20261016`. No run in bench.db is on v0.9.0. The
guides say so under their "In short" and in a placeholder row; both go, and the figures change, once
this is done.

- Run the two-R9700 presets under the same spec version as their baselines: the Swift 27B on Linux and
  Windows against campaign `swift27b-standard-1.1-2xr9700-linux-20261101` and
  campaign `swift27b-standard-1.1-2xr9700-windows-20261101`, Swift Flash-Next on Linux against
  campaign `swift-flash-next-standard-1.1-2xr9700-linux-20261101`. The mixed pair needs the RTX 4070 SUPER
  in the test machine.
- The biggest unknown is decode with accepted drafts: the band's gain at 2 to 4 queries per step rests
  on `test-backend-ops`, and no run that accepts drafts has a leg without the band. For Flash-Next, repeat
  the preset of campaign `flash-next-mtp-graphs-2xr9700-linux-20261030` (`spec-draft-n-max` 3: 54.9 t/s,
  488 of 821 drafts accepted) at 43.7k, same text, temperature 0, 3 repetitions.
- Check that both legs write the same reply before comparing decode: a different reply changes the
  acceptance, and with it the rate. The tile kernel's split changes with the query count, so MTP and
  unassisted text may part (`docs/qwen3.8_27b.md` section 1).
- That Flash-Next preset's KV is q8_0 (MTP does not load at f16 with split 1,1) and the GQA 12 `perf`
  figures are f16, while at GQA 6 quantized K/V gained nothing on the band's path: a null result may be
  the KV type.
- A change of release sits in the same comparison, v0.8.0 to v0.9.0, so a difference is not the patches
  alone.

- Done when: each preset above has a campaign on the current release, and the guides' figures, their
  "In short" note and the placeholder row are updated from it.

### 6. Find out why the drafter benchmarks look too favorable

Covers: R6, R7.

From `docs/qwen3.8_flash_next.md` section 5 (2026-10-30).

The live sweeps rank Flash-Next's drafters far above what the coding agent showed live
(n-gram alone 274.5 t/s and the MTP chain 280.1 on the code prompt, MTP +77% on prose, against
+8% for the n-gram drafter measured on real agent turns at 130-160k). Not yet explained; check
before trusting the size of the gains (the ranking itself may hold):

- Temperature 0 (greedy) against the preset's temp 1 / top-k 20: greedy output is what the
  drafters predict best, so acceptance (98% on the code prompt) may be far above real sampling.
  Checked on Swift-1.5-Qwen3.8-27B at its temperature 1 (2026-10-30, campaigns
  `swift27b-drafter-2xr9700-linux-20261030` and `-code1536-`): the drafters still double prose
  decode (15.4 to 28.8-32.2 t/s) and the n-gram chain gives 120-127 against 18.6 on the code
  rewrite, so sampling alone does not explain the gap; not yet repeated on Flash-Next.
- The code prompt is a pure copy task (rename one function, output the file): the best case
  for an n-gram drafter, not an agent turn. Replay recorded agent turns instead.
- What the "decode" rate counts: the answer phase reads 348-375 t/s, above what a verify
  batch per token can run on this model; check the engine's timing against wall time and the
  server's own `timings` (`predicted_per_second`, drafted / accepted counts).
- Cold start per leg and a 128 to 6000-token output cap: the rate may be taken over a short
  window that favors the drafter. Partly checked on Swift (same campaigns): with 256 tokens out the code
  reply ends inside the reasoning and the n-gram stage shows no gain; with 1536 it does.
- Depth: the prose prompt is 43.7k; the agent runs at 100-180k, where the MTP head's own
  attention and the verify batches cost more.

- Done when: the gap between the sweeps and the live agent turns is explained by a measurement, and the
  guide states the drafter gains under the conditions that hold for real use.

### 7. Check the KV-split width patch on the current release

Covers: R7.

`upstream/UPSTREAM-PR-fa-kv-split-width.patch` pins the KV split for `Q->ne[1] <= 8` so a verify batch
reduces the KV like plain decode. Found not applicable while patch 0003's band was in; without the band
the R9700's decode takes the branch it changes. What was measured is in
[candidates.md](patches/llama.cpp/candidates.md), "KV-split width determinism".

- Done when: it is known whether the patch applies to the current tag and what it changes on the R9700
  (byte-identical replies across `spec-draft-n-max`, and the speed cost), and it is ported or dropped.

### 8. Compare block 12's all-reduce with upstream's internal AllReduce

Covers: R7.

Dropped on 2026-10-21 as not applicable, when the machine was one R9700 plus one 4070 SUPER. It
now has two R9700s and the Linux presets that split by tensor use the internal AllReduce, so the
block's mechanism applies. The fork's current README calls it block 01 (V2.0 numbering), not the
block 01 of "Adaptive MTP depth" under "Later, not planned yet".

The block is not RCCL alone: `auto`, its default on Linux/HIP, takes an internal pipeline for the
small tensors reduced at every decode step, and picks the large-tensor path once per model: the
copy engine for a dense model, RCCL's ring when experts sit in host memory. Its figures, copy engine
against RCCL (the link of these runs is not stated; read through a summary of the first 100k of 223k
characters of `patches/README.md`, so check them against the original before citing them in a guide):

| shape | copy engine | RCCL |
| --- | --- | --- |
| 27B `pp2048` | 2178 | 2018 |
| Flash-Next all in VRAM, decode | 67.2 | 59.9 |
| Flash-Next IQ4_NL, 2 GPUs, `-ncmoe 20` | 604 | 809 |
| Flash-Next IQ4_NL, 2 GPUs, `-ncmoe 32` | 414 | 555 |

Enabling peer access alone cost 42.25 to 38.77 t/s of dense decode on 3x R9700, and it cannot be
undone once RCCL has made its mappings.

- Compare the block's small-tensor path and its copy engine with upstream's internal AllReduce
  (`ggml/src/ggml-cuda/allreduce.cu`): what is left to gain over v0.9.0 is not known. This part
  needs no RCCL, so it could run on the current board. RCCL itself is under "Later, not planned yet".

- Done when: block 12's small-tensor path and copy engine are measured against
  `ggml/src/ggml-cuda/allreduce.cu` on the two R9700 (no RCCL needed), and ported or dropped.

### 9. Settle the open Windows checks

Covers: R6, R7.

From the Windows work of 2026-10-21, `docs/qwen3.8_27b.md` section 9.

- `tensor-split 53,13` for the Windows Coder390 preset at ctx 180224.
- The HIP API log on Linux: is the Linux prefill lead the copy rate alone?
- A pinned staging buffer in `ggml_backend_tensor_copy`'s slow path (the cross-card hops staged
  through `malloc`: 2.5 s of the 5.24 s of blocking copies per 43.7k prefill with the R9700 second,
  measured on v0.7.0; the other 2.7 s were what patch 0004, since removed, took away).
- The Swift preset's device order on Windows: prefill is settled, the `real` decode lead of the
  x4 card first needs repetitions ([Qwen3.8-27B, section 9](docs/qwen3.8_27b.md#9-not-yet-measured-placeholders)).
- The Swift preset's prefill gap to Linux on Windows: Memory Integrity, `ThreadsBatch` and the
  power plan do not explain it; the hypervisor and the driver and HIP costs are unmeasured
  ([Qwen3.8-27B, section 6](docs/qwen3.8_27b.md#6-linux-against-windows)).

- Done when: each check above has a measurement in bench.db, or a recorded reason it cannot run here,
  and the guide's placeholders are filled or retired.

### 10. A backend-for-frontend: web UI, gateway and benchmark portal

Covers: R11. Started once the steps the coordinator can do alone are done (user, 2026-11-14).

**2.99.1 released on 2026-11-29** (tag `2.99.1`, release commit 3084bc54, GitHub pre-release "v2.99.1 (llama.cpp v1.1.0)"): Linux only, the user's choice that day (seven .deb and seven .rpm; no Windows or macOS assets, their installers having run only in CI with a minimal engine). 2.99.2 followed (below).

**The release's goal (user, 2026-11-25):** every profile, model and server, assignable and editable from
the web UI. Order: GT5b and 17e (an instance's model profiles) built 2026-11-25, 17c (create and remove an
instance), TP3 and 17d (its server profile switch and the restart offer; left the designer's advice that
"Server profile" repeats as heading and row label, not blocking) built 2026-11-26, 22C1 and 22C2 (the New model profile form: from a model file, a Hugging Face repository or a copy) built 2026-11-26,
L2 with CD folded in (the Save bar sticky at the bottom, no reason line, destructive confirms filled --danger) built 2026-11-27, IP1 and IP2 built 2026-11-27, IP5 (the plain Models list, the model page with the model's own keys), TS2a and IP3c (convergence: the intrinsic and fit checks split, `launch@<id>.ini`, per-instance not-converged states kept in memory and read through the bus method `InstanceStates()`, the saves answering `{running, notConverged}`) built 2026-11-28 (IP5's Used by and placement links go live with IP6's routes) (deployed with the migrating deploy 2026-11-29: the manager migrated /etc/llama.cpp at its start, backups `<name>.2.99.0`, then llama.cpp's packages restarted `default`, healthy on its old address and `--models-preset`; left: each `models@<id>.ini` render holds the same keys and values as before but the entry's keys now come last in their section, so the step 3 hash check of ARCHITECTURE.md's procedure failed on key order alone), then TS (user, 2026-11-27, test-only, outside the frozen scope since it changes no behaviour). TS1, separate tests from code: 110 source files carry about 89 700 lines of `#[cfg(test)]` code, 78 000 of them in files with more than 500 (service.rs alone 21 000 of its 27 200 lines; dbus.rs, app model_profiles.rs, xtask system_files.rs and package.rs, checks.rs, windows.rs, pipe.rs, server_control.rs, hf_fit.rs, client pipe.rs, cli.rs, hf.rs, assign.rs, manager.rs above 1 500 each); move each such block into a sibling test file (`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` or the crate's `src/tests/` modules), mechanical, no assertion changed, one crate per slice, largest first (pai-manager, pai-core, pai-app, xtask, pai-cli; pai-config only if it is still in the tree after GR); the tester proves each crate's test count unchanged before and after. Why: agents' searches land mostly in test code (3.5 test lines per production line in the manager), an estimated 20 to 40% of their read tokens on manager slices. TS2, split each crate's `data_root_e2e` into independent tests (ARCHITECTURE.md "Isolated data-root tests (TS2)", architect 2026-11-28): every phase its own `#[test]` that re-runs itself in a child process of the same test binary with its own process-wide data root, no production change, plain `cargo test`; TS2a the pai-core helper `isolated(test_path, body)` (the parent fails unless the child exits 0 and ran exactly one test), TS2a2 and TS2b done 2026-11-28 (pai-manager's 93 phases as 93 tests: 371 to 463 tests, its lib suite 7 min 39 s to 4.1 s), TS2c the same for pai-core, pai-app and pai-cli, done 2026-11-28 (tests +7, +11, +6; their suites were already fast, 6 s, 14 s and 1 s); a phase that still flakes alone is that phase's timing defect, fixed apart. TS1 done 2026-11-28 in every crate (e35ee6bf; pai-config's path-keyed lints follow it, e0003f29) then TS2 (TS2a can start before IP3c closes), right after IP3c; then the rest of the instance profiles (IP6a, IP6b, IP4a, IP4b and IP4c built 2026-11-28; IP6c (the entry page) and IP6d (its GPU weights check, tensor rule checks at Save and Move announcement) built 2026-11-29, and IP6e (fe/src/formFocus.ts, the helpers both pages shared) built 2026-11-29; then IP6f, the instance page and the server profiles of brief 26 sections 6 and 7 (26.13 to 26.16: the instance profile picker, the address section, the new instance form, the server profile pages without the address; built 2026-11-29, IP4g, the bff's `usedBy` on the server profile rows and document, built 2026-11-29 (a pool read refused for the group ends the session, any other failure answers `[]`; `fe/briefs/api-contract.md` still lists the server profile rows and document without `usedBy`, for IP9); nits left: the 201 port kept by store.remember is never dropped, ServerForm.tsx's address refusal cases look dead, the address save maps no 409 `stale-revision` or 400 `address-malformed`, the new sections reuse the class `instance-server-switch`, fe/src/test/bff.ts comments name routes IP4f removed)), IP4 split into IP4a to IP4f with their Done-whens (ARCHITECTURE.md IP4, architect 2026-11-28: IP4a the client and manager transports' write answers, SetInstanceProfileServer and SetInstanceProfileModel without instance; IP4b the instance row's instanceProfile and hostname with a protocol bump, CreateInstance by instance profile; IP4c the bff's instance profile routes; IP4d its instance routes, Done also when POST /api/instances takes `{engine, id, instanceProfile}` and answers 201 `{id, port}`, before any framework deploy (architect at the IP4b review: until then a web UI create fails, since the bff still sends serverProfile); IP4e usedBy, the dropped 409 and the list-shaped save answers in the bff and web UI (built 2026-11-28; the web UI readers needed no change: save.ts already reads `running` as a boolean or a list, and the Models list and page already read `usedBy`; the web UI restart offer test with `running: []` added in IP6c; left open: the bff pin of the moved-key 422, which the next bff slice adds); IP4f the retirements, the manager's model profile delete guard moved to the instance profile pool, built 2026-11-29 (nits left: `model-profile-bad-value` in checks.rs and en_US.toml may be dead now, and assignments_lint.rs cuts a line at the first `//`, a string literal included); IP4d refuses a body still carrying serverProfile and reads hostname null as clearing the host, IP4e matches usedBy case-insensitively, IP4f keeps the migration's reading of assignments.ini: architect 2026-11-28). Designed for what follows (ARCHITECTURE.md Instance profiles items 7 to 11, architect 2026-11-28): IP7a, IP7c, IP7d and IP7e (built 2026-11-28; IP7e nits left: `--host ""` accepted as a clear, `server show` printing "-" on a refused read), IP7f (built 2026-11-29: the import's completion marker `settings.ini` `ImportedDisabled`, ARCHITECTURE.md), IP7b (built 2026-11-29: a moved key's sweep writes and restores the entry of default's instance profile, the marker recording file and entry; left: the real-machine check, one short sweep on the GPUs, needs the user's go-ahead; nits: a leftover marker's warning names no file or entry, `client-no-instance-profile` reads oddly when default has none), `pai` on the manager's plain methods, IP7a also failing with the manager's refusal instead of falling back to defaults (the download's ModelsDir bug: server_cfg::load hides a read error), IP7c dropping the placement keys the download still writes; IP8 (built 2026-11-29, its llama.cpp package install and restart at the migrating deploy; the MSI half of the pair rule is text-pinned and waits for the Windows CI run, whose repair case with the record present must leave the pool missing) ships instances.ini and instance-profiles.ini only as a pair and only when instances.ini is missing (else the migration loses default's placement keys); the deploy order framework first, render hashes checked, then llama.cpp's packages as the one restart; CP as CP1 (manager CopyServerProfile and CopyInstanceProfile with As forms, and the client; built 2026-11-28), CP2 (bff and `pai --from`; built 2026-11-29; nits left: the both-sources 422 test accepts any `field`, the bad-source check runs before the shape check, a `port` beside `from` is validated then ignored, no 403 pin on either copy, and the 422 key `instance-profile-bad-source` has no fe string for CP3), CP3 (web UI; built 2026-11-29; nits left: no status line on a `from` refusal or check, the copy choice stays checked if the pool empties while the form is open, StartFrom.tsx duplicates the model profile form's radios and copy select, the radios use the browser's blue and not `accent-color: var(--accent)`, the `from` refusal reads "There is no server profile gone: it was deleted elsewhere."), IP4a after TS1 pai-manager (both touch the manager's files); after IP4b, the rest of TS1 (pai-cli, app server_control.rs, the five IP3c-touched pai-core files) then TS2b at once, IP4c (bff only) running beside TS2b (user, 2026-11-28: TS2 attacks the slow single e2e test that cost the most time) (bug, 2026-11-27: `pai model-profile download` on the deployed 2.99.1 wrote to /var/lib/llama.cpp/models although the default server profile sets ModelsDir = /mnt/data/llama.cpp, and stopped with "Cannot write"; fix with IP7's pai rework: the CLI reads the instance's server profile through the manager; IP4 also reads the apply states through the bus method InstanceStates() (built in IP3c), adds the clients' SetInstanceProfileModel methods and decodes the saves' {running, notConverged} answer in the bff; drops the model profile delete's 409 `model-profile-enabled` refusal, which since IP5 has no switch to clear it and no string (it shows the generic error; docs found it, 2026-11-28), the guard being usedBy alone; and also retires the old SetModelProfile and SetServerProfile verbs with the routes they serve: set_model_profile still writes assignments.ini, and create_instance and remove_instance still delete its sections, IP3b review 2026-11-27), with IP3c (user, 2026-11-27: applying a profile is idempotent; a model or server profile save re-renders every instance using it on every node, a running instance shows pending restart and Restart is offered, a node where the profile no longer fits keeps its last good render and reports not converged with the reason; ARCHITECTURE.md "Convergence"; IP3c: the split intrinsic and fit checks, launch@<id>.ini, per-instance convergence, the applied hash, and the model and server profile saves answering their running instances from the manager, a regression since IP2), then CP (user, 2026-11-27: every profile kind can be created as a copy; model profiles already can, 22C1; CP adds "Start from: defaults / a copy of another" to the server profile and instance profile create forms, an instance profile copy taking its server profile and every model entry with its keys; manager, bff and web UI, after IP6), IP1 to IP9 with IP7b (IP9, the docs, built 2026-11-29; ARCHITECTURE.md "Instance profiles", accepted with the user 2026-11-26, a data model change; amended the same day: every placement and memory-sized key of a model, and load-on-startup, lives in the instance profile's per-model entry `[<p>/<m>]`, the model profile keeping only the file, sampling and behaviour, an unassigned model's keys migrating into an `unassigned` instance profile; an instance references exactly one instance profile, one server profile plus N model profiles in the pool file `instance-profiles.ini`; the address moves into the instance's record with a free port proposed from 8581; the Models list loses its on/off switch and `models.ini.disabled` goes; a save offers the affected running instances a restart; the migration at the manager's start keeps backups `<name>.2.99.0` for a documented downgrade; it replaces 17d's server profile switch and 17e's per-instance assignments, and withdraws 17d2; IP2 and IP8 need the user's restart, IP8 a llama.cpp package install),
brief 24 as the designer re-triaged it on 2026-11-29 (fe/briefs/24-ux-audit.md sections 4 and 5: A3 done but A3.2, A10 folded into A5, A6 after 2.99.1): A7 + A9 + A3.2 in one run (built 2026-11-29; nits left: ReadAgain's `void onRead().finally` leaves a rejection unhandled if a read ever throws, a read that ends after a navigation focuses the new page's h1, the double-press guard and the signed-out branch have no test; the two new UX states `list-empty` and `list-read-failed` first run at the next slice's check), A4 revised (the address link and Copy on the instance header and the Overview tile; built 2026-11-29), A4b (built 2026-11-29: the Port line gone, the Copy status always in the page and empty, the loopback sentence muted, the tile's trailing / out of the link text, the host validated and trimmed, a zone id written %25, the URL wrapping at 320 px; A4c the link centred on the Copy button; reviewer nits left: the host check accepts a..b and 999.1.1.1, unbalanced IPv6 brackets), K1 then K2, A5 with A10 (built 2026-11-29: Node info's Read at and Read again, and a GPU memory section of its own, one meter per non-CPU probe row, since no key matches a host GPU to a probe row; the meters move into their GPU's section only once the probe carries a PCI address, a bff and manager change; watch: load flakes in the full fe suite, SignInOnly S1a.10, InstanceProfiles1 26.2, Instances17c 17c.7a, InstanceProfiles5 26.13, each green alone, and the UX check's 5 s render wait once tight for About in Firefox), A8 (built 2026-11-29: Ctrl+S or Cmd+S presses Save on the three Save-bar pages; nit for later: the hidden description says Ctrl+S on a Mac too), then 22E (built 2026-11-29: the Assets card picks the model file or a Hugging Face repo and quant from the lists, the picker shared with the New form in ModelSource.tsx; nits left: `onFolder` captures the first host, ArrowDown while loading sets the list open without preventDefault, ServerProfilePage2 17b.9 joins the load flakes), then LIC2 (the About page names the framework's licence, GNU AGPL v3 or later, and links its source repository, for AGPL section 13; user, 2026-11-26: the framework is relicensed from MIT to AGPL-3.0-or-later, slice LIC, llama.cpp staying MIT; built 2026-11-29, brief 24 section 6: License and Source code rows link gnu.org's AGPL page and the GitHub repository, not a version's tag (user, 2026-11-29), so every release is tagged), then the removal of the native GUI `pai-config` from every OS, GR6 done 2026-11-29 (the docs, ARCHITECTURE.md, the two architecture diagrams and the playbooks no longer describe pai-config); then GR7 (architect 2026-11-29): GR7a done 2026-11-29 (the pai-config traces gone from the code, the 2.4 start-at-login entry only removed, never carried over since no GUI is left to start, and `pai` removing a `pai gui` entry too), GR7b built 2026-11-29 (the MSI's graceful stop runs `pai.exe control stop`, its GUI wait gone; the generated .cargo/config.toml drops `/force:multiple`; the Windows CI run is its real check, below), IP8b built 2026-11-29 (nits: the recompute replaces a deliberately empty profile's extra keys and comments, a narrow case worth a comment; the `{id}/` prefix check is case-sensitive while `held` lowercases ids; the xtask pin's `defaults` escape hatch is loose) (architect 2026-11-29: an MSI repair restores a deleted instance-profiles.ini beside a standing instances.ini, since a component condition counts only at first install and Transitive would delete the live pool on every repair; harmless on a migrated tree, so the CI repair step expects the pool restored with its default bytes and instances.ini unchanged, and migrate_model recomputes a written profile with no entries while the record section of the same id still lacks InstanceProfile, keeping a profile with entries byte for byte; ARCHITECTURE.md IP8 pair rule), DS1 built 2026-11-29 (a desktop icon beside the Start Menu shortcut, same target, no RemoveFolder on the Public Desktop; checked by Windows CI run 46254321445) (user, 2026-11-29: on Windows the framework's MSI also puts one desktop icon "Private AI Framework" that runs `pai.exe web` like the Start Menu shortcut, and the two are the only icons the MSIs create; removed on uninstall), DS2 built 2026-11-29 (the -bff package ships org.privateai.Web.desktop and the hicolor icon, and Recommends -cli, whose /usr/bin/pai the launcher runs; nit: a missing llama.ico warns as "no PNG frame", as the old code did) (user, 2026-11-29: "the icon also for Linux and macOS: what was the GUI is now the web GUI"; Linux: the packages ship an app-menu launcher /usr/share/applications/org.privateai.Web.desktop "Private AI Framework" running `pai web`, with the PNG cut from resources/llama.ico as pai-config's launcher did before GR3 (its stage_icon and desktop_entry in 1c07d514^ xtask/src/linux), in the -bff package beside the service it opens; no copy on users' desktops (user's choice); macOS: no icon in 2.99.1, it comes with the bff on macOS, a later step), GR7c done 2026-11-29 (the docs, installer/TEST-PLAN.md, fe/DESIGN.md, ARCHITECTURE.md and the playbooks describe today's state; the five GUI screenshots deleted);  GR5 done 2026-11-29 (macOS installers CI run 46244584794 green); GR4, GR7b, CI1, CI2 and IP8b checked 2026-11-29 by Windows installers CI run 46252362064 green (Clang 23.1.3 via the LLVM upgrade, no /force:multiple, the web checks behind sign-in, both repairs and the pair repair, the uninstall); DS1's desktop icon checked by run 46254321445 green on HEAD (the MSI ships no pai-config.exe and its Start Menu shortcut runs `pai.exe web` minimized; three framework .pkg on macOS, the reinstall check on /usr/local/bin/pai; only CI checks the WiX build and ICE, the silent install, repair, uninstall and upgrade from 2.99.0, and the .pkg receipts; nit: windows/mod.rs's build_config name is stale); GR2 built 2026-11-29 (en_US.toml, Reader::Gui and pai-app's kv_cache, tensor_picker and integrations gone, every live key in cli.toml; nits left: the retargeted tests' single-element blocks and `gui` names, the one-variant Reader enum, macos_pkg/tests.rs:159's fixture still staging share/strings/en_US.toml; the AGENTS.md em-dash exception and the docs naming en_US.toml are GR6's); GR2b built 2026-11-29 (`pai` removes the stale autostart file and HKCU Run value naming pai-config at each start; `pai web` opens `http://<[Bff] Listen>/`, failing with `web-bad-listen` or `web-unreadable-bff` on a bad or unreadable bff.ini; nits left: run_web_with's doc comment, a link-local v6 Listen written %2 not %25, ShellExecuteW without CoInitializeEx, unchecked on Windows); GR3 built 2026-11-29 (crates/config and Slint out of the workspace, three binaries, no -config Linux package, -core Conflicts/Replaces/Obsoletes on it, xtask compiling for Linux, Windows and macOS; Windows `xtask package` and the macOS .pkg still expect the GUI until GR4 and GR5; nit: clippy -D warnings on aarch64-apple-darwin reports 6 dead-code items in common/components.rs and util.rs, not checked whether older) and runs before GR2 (architect 2026-11-29: GR2 then deletes pai-app's GUI-only modules instead of moving them); GR1 (built 2026-11-29: crates/README.md holds the crates' source map and shared conventions; the icon was already generated by xtask) to GR6 with GR2b (user, 2026-11-26: deprecated, removed in 2.99.1; ARCHITECTURE.md "Removing pai-config", accepted 2026-11-27: `pai` removes the stale start-at-login entries, the Windows Start Menu opens the web UI through a new `pai web`, GR4 and GR5 need the Windows and macOS CI runs the user starts), all in the release. The release follows Linux, Windows second; macOS is an advanced placeholder (user, 2026-11-27, replacing the same day's "port first, then release"): the manager and pai-bff on macOS are designed but block no release, and until they land macOS is driven by `pai` alone. The release is cut once these are done, not at the end of step 10
(user, same day): the rest of step 10 (model profile tags, R4 and R5, U17d to U17h, milestone 13a, F1
to F3, M4, M5, 13c, 13d, the router, LAN access, the portal) comes after 2.99.1.

**2.99.2 scope (user, 2026-12-01: R4+R5, model tags, U17d, 13a, F1 to F3, M4, M5 and the item 13 leftovers join the hidden ids; re-evaluated the same day by the architect and the designer).** In build order:
1. UL1 (UL1a and UL1b built 2026-12-02: generated ids, the display name in refusals and rows, `CreateInstance` naming no id and answering the drawn id); its leftover, the protected `default` id, went with M8.
2. UR1 (built 2026-12-01: pai-core `profile_ids`, the name keys and rules per kind, the render under the display name with every name key stripped, the idempotent map apply), then UR2, resliced 2026-12-02 with F2c, F3b, F3c, F5 and UL0 (ARCHITECTURE.md "UR2, F2c, F3b, F3c, F5 and UL0 resliced"), in order (N1 to N6 and V1a, the names on the web reads, built 2026-12-02; V1b and V1c, the PUT name routes, creates by name, the instance create with no id and a label, and the server saves' revision, and V1e, `GET /api/profiles/names`, built (V1d was already built: the list answers an unread boot flag as null per item); V2 as briefed in fe/briefs/28-names.md, V2 built whole (V2a to V2f; the full UX check in three browsers green, 2026-12-03); V3a and V3b, the instance `pai` acts on (`--instance`, refused on macOS; bench and the state save take the instance's port from the record, not the profile), built; V3c (pai and the stop saves dial the instance's own host, `http::dial_host`) built; V4 (a to d: pai's profiles, bench, sweep, snapshots and import by name; a sweep holds the id, the server and bench.db get the name) built; D1 built (installed with llama.cpp's next package, before or with M7; the MSI's condition turning false on an upgrade is not run); after M8 `pai` with no target asks for `--instance` (user, 2026-12-03); M5 and M6 (`rekey_instance.rs`: one instance re-keyed, crash and resume; the render closure gets the committed record text and runs under `writing`, so M8 passes a render that takes no lock) built, not wired; M1 to M4 (`rekey.rs`: the backups, the `ModelsDir` fill, the id map, its apply) built, wired by M7 (built 2026-12-03, NOT installed: the user's go-ahead; nits left: saves render over a mixed tree while the map is on disk after a failed apply, instances then read converged; pending/fill_due errors name the folder; a fill with no renames takes no manager.ini backup; the yml steps unrun); F3c (fe/briefs/29-models-dir.md) and M8 built 2026-12-03, NOT installed; F5 built 2026-12-03 (the pin: an old non-empty folder is filled only while the default one is empty), NOT installed: the whole migration is built and waits for the user's go-ahead; Windows CI green with it, run 47027759709 at 27be8608, macOS CI at 860cca19 (M8: the copied pair, the `instance-rekeying` refusal, StateDir per instance; notes: an enabled instance whose old unit is inactive at the moment step 3 reads it, at a boot, is not started by the re-key; user drop-ins of old units are not moved; nothing run on Windows); M7 must call them in the order M2, M3, M1, M4, pinned by a test (the backup does nothing once the map exists); M6w (the two logs' rename, stop always asked so a pending delayed start is cancelled; the Windows service is made by `set_boot_enabled`) built, not run on Windows; V1 adds the web text of the refusal `model-profile-name-key` with its contract rows; M4 must not write through `check_and_write`, which since N2 keeps the name on disk): N1 to N6 and N5t, V1 to V4, M1 to M6, D1, F3b (each installable alone), then M7, F3c, F5, M8 (main not installable from M7's commit to M8's). Two install stops instead of one deploy (user to confirm: M7 and M8 in one deploy or two, two restarts of `default`, `pai` with no target asking for `--instance` after M8).
3. (Closed 2026-12-03: the stop fix is in llama.cpp 1.1.0+pai3, installed: 250 s, SuccessExitStatus=SIGKILL; both stops of `default` that day ended clean in 2 s and under 1 s, no SIGKILL.)
4. UL0, the one migration and deploy, with F1 to F4 reshaped (F1a built 2026-12-01: pai-core `node_config`, the `[Node] ModelsDir` parse, `paths::default_models_dir` and the pure fill; the rest resliced 2026-12-02, ARCHITECTURE.md F1 amendment (7): F1b to F3a built 2026-12-02 (F3b also drops `server_cfg::models_dir()`, no production caller since F3a); F4a and F4a2 built (user, 2026-12-03, a requirement change: the home's existing mode is never narrowed; ARCHITECTURE.md "The home's mode"), deployable, though any instance start with llama.cpp's package installed now still sets the home to 0750 (F4b ends it; on Windows its icacls checks wait for CI)); F4b built, inert until llama.cpp's package goes in; each safe to deploy alone; then the UR2 reslice of item 2; macOS keeps `models_dir`, F3b built 2026-12-03 on that rule, F5 built on it too: the user may still change it): one models folder per node through the node setting `[Node] ModelsDir` in /etc/private-ai/manager.ini, read by the manager only and by `pai` through a plain `ModelsDir()` read (default /var/lib/private-ai/models), which UL0's migration fills from the server profiles' agreeing `ModelsDir` (user, 2026-12-01; a requirement change: the fixed path with no migration is dropped, since 2.99.1 is out and this node keeps its models on /mnt/data); downloads and the picker read it (ARCHITECTURE.md "One models folder for every engine", amended).
5. (UL2, UR3, UL4, UR5, UL3 and UR4 closed 2026-12-03 as V1 to V4 and M8; the migration M7, F3c, F5, M8 installed here 2026-12-03, the user's go-ahead: llama.cpp 1.1.0+pai3 first, then the framework at 83679d3f. Seen: both renders byte-identical, `default` now 39740683, stopped in under a second and running again on 8581 as before, `inkling` now e3c2f44b, stopped and not enabled, a second manager start wrote nothing, `[Node] ModelsDir = /mnt/data/llama.cpp`, the state folders left (both profiles set StateDir; each holds only `applied`). The old unit's last stop set the home to 0750 once more: put back to 0755, and the new unit leaves it (seen at the re-key's restart). Backups in /var/backups/private-ai-20261203.)
6. R5's leftovers (R5's Devices editor built 2026-12-02, brief 27; closed 2026-12-03: briefs 11 and 14 corrected, the Hostname checkboxes left with 26.14), then NC (fe/briefs/30-not-converged.md: the pages say when a save did not converge, 2026-12-03 finding; closed 2026-12-03, ac9a1c09), then the model profile tags MT1 to MT3 (closed 2026-12-03, brief 31; left: Sign in under its alert on the Tags field, both pages; after UR2: `model-tags.ini` keyed by profile id, the served models read from the instance profile entries; a Models list filter and a collapsible Tags card), then U17e, U17f and U17g (closed 2026-12-03, 83679d3f; the leftovers closed as brief 32 L1 and L2, 2026-12-03: WebKit's legends, the label column in rem with em queries, the GPU list's Auto and Even and Sign in in the control column, a bookmark's scroll position; and L3, radios that follow the text, even GPU rows, units beside their inputs).
7. (11d closed 2026-12-03.)
8. M5, the Hugging Face token (ARCHITECTURE.md (9)), after UL0 and outside its deploy; answered by the user on 2026-12-03: device code flow, `gated-repos` only, one public OAuth app of the project (its client id the default in `bff.ini`, overridable; the user registers it on huggingface.co), one account per node; `pai`'s own downloads use the user's `HF_TOKEN`. Slices M5a to M5i in ARCHITECTURE.md (9): core, manager and run-instance (M5a, M5b, M5g, closed 2026-12-03), bff account and listing (M5c, closed and installed 2026-12-03), device flow (M5d) and packaging (M5h), closed and installed 2026-12-03, page (brief 33, E1 to E3, closed and installed 2026-12-03), engine patch 0007 (M5f, closed 2026-12-03: llama.cpp 1.1.0+pai4 installed with the user's go-ahead, `embedding` back on 8581, no warning; the package's binary against a local stub endpoint sends `Bearer hf_oauth_...`, refuses a malformed one, still sends a classic one, the pai3 libraries sent none, no token in the output), E4 and E5 (the page's texts and the status line's room, closed and installed 2026-12-03; left: the `33 E2.9 ... no Connect button` pin seen red once, focus on the h1 at HfConnect33 1120: read, not reproduced, cause not shown, watched), M5j (the architect's review leftovers, closed and installed 2026-12-03), the real check (needs the user's client id and one gated repo accepted); it also checks whether the old access token survives its refresh).
9. (UL5 and UR7, the docs, closed 2026-12-03; left: `installer/msi-stop-processes.ps1` runs `pai control stop` with no `--instance`, which a node of several instances refuses, so it falls to its kill of pai: with step 9, Windows; TEST-PLAN step 22 makes a server file by hand); the full UX check ran 2026-12-03 on U17g in both motion modes, 438 per browser, 0 failing (before the last `~` selector, pinned by Reflow U17f.8).
**2.99.2 released on 2026-12-03** (tag `2.99.2`, GitHub pre-release "v2.99.2 (llama.cpp v1.1.0)"; the user's go-ahead once CI was green): Linux only, seven .deb and seven .rpm, as 2.99.1. Windows CI green (run 47098350644 on af830ae6), macOS CI green (run 47093071856 on 0c0bd798), the full suite green. Left for 2.99.3: the real Hugging Face check, runs on real Windows and macOS machines.

**2.99.4 released on 2026-12-09** (tag `2.99.4`, GitHub pre-release "v2.99.4 (llama.cpp v1.1.1)"; the user's go-ahead once the bugs with a code fix were closed, keeping the stop until SIGKILL and RCCL at boot as checks to read at the next instance restart and the next boot that loads Qwen4): Linux only, the framework's eight packages rebuilt, the engine and runtime packages the same files as 2.99.3 (no engine change since). Full suite green (5010 Rust, 9 ignored, 4104 web UI), Windows CI green (run 48371300087) and macOS CI green (run 48371306293, rerun after GitHub cancelled the first attempt with no runner) on e3625392. **2.99.5 released (user's go-ahead 2026-12-13: tag 2.99.5 on 79b3bb00, the Linux pre-release with its sixteen packages, the full suite 6317 Rust and 5601 web tests, Windows CI 49039381128 and macOS CI 49036809132 green; the manager's macOS build had broken and was fixed by MAC1).** GQ7c's web page (brief 77, KA2a built: no deploy until KA2b wires the keepalive switch) and the later slices go to 2.99.6. The Gateway menu line under the node where it is installed (user, 2026-12-13: brief 78, GN.1 to GN.10: the first item of the node's nested list, `nav-node-gateway` replacing `nav-settings-gateway`, the route `#/settings/gateway` kept until the hub of several nodes moves it to `#/nodes/<node>/gateway`; tester, coder, reviewer, designer's review). Left for 2.99.6: CM7g's short Save-bar alert at 320 px when the refusal names a marked field; runs on real Windows and macOS machines.
Already done or dropped: R4 (IP5 moved `device` to the entry page), U17h (A1), M4 (22P, 22C, 22E with M3b), 11f (convergence's pendingRestart says restart to apply), the address-in-use doc (its route retired by IP4f).

**Scope freeze for 2.99.1 (user, 2026-11-27):** 2.99.1 is the instance profiles (IP3c to IP9), removing pai-config (GR) and CP; no new requirement enters it. Moved to 2.99.2, as ONE migration so the data model changes once there: then UL0 to UL5 (user, 2026-11-27: instance ids are hidden generated ids (8 random hex, collision-checked under the writing lock and in the rekey map), every reference shown as the label else `<engine> :<port>`, the port unique per engine on the node; the migration re-keys every existing instance, units and services renamed, state moved, running ones restarted once; ARCHITECTURE.md "Amendment: generated ids"; UL0 the re-key at manager start after IP2, UL1 core and manager (UL1a, the pure pai-core part, built 2026-11-29: ids::generate_id, ids::instance_display, the label form rule), UL2 bff with IP4, UL3 brief 16 17f and the Overview with IP6, UL4 pai with IP7, UL5 docs; before that deploy the user switches Strata's unit to After=llama.cpp.target), then UR1 to UR7 (user, 2026-11-27: every profile kind also gets a hidden generated id of the same form, the name an editable field, so a rename writes one value; an engine never sees a profile id: every file it reads is rendered with the display names, which are what clients send; ARCHITECTURE.md "Amendment: generated ids for every profile"; UR1 pai-core, UR2 manager with the migration as UL0's step 0 and Set<Kind>ProfileName, UR3 bff with IP4, UR4 the briefs 05, 16, 22 and 26, UR5 pai, UR7 docs, in the same deploy and single restart as UL0; UR6 bench ids after 2.99.1; replaces RN).

Decided with the user on 2026-11-14: one local service on the machine, installed beside the manager by
the same packages, listening on localhost and, when configured, on the LAN with authentication. It
serves two things: the configurator's web UI (what `pai-config` did: server, presets, start and
stop, logs, benchmarks), talking to `private-ai-manager`; the benchmark portal over `bench.db` (the gateway, at first part of
it, is a service of its own since 2026-12-03, item 14). The `fe` is developed with React and Vite in TypeScript and
built to static files (user, 2026-11-14). The rest is the coordinator's proposal, to review with the
user: the bff in Rust (axum, over `pai-core` and the `pai-app` crate), the `fe` built at
package time and embedded in the bff, so one binary, the same tests and the
same packaging.

Slices, each test first (written by the coordinator on 2026-11-14; names, port and account are
proposals to review with the user):

1. (done) **The service skeleton.** A crate `crates/bff` (package `pai-bff`, binary `pai-bff`) over
   `pai-core` and `pai-app`: axum on `127.0.0.1:8590` by default (the address from its own config,
   nothing on the LAN yet), `GET /api/version` (the framework version) and a placeholder page at `/`
   embedded in the binary; tests bind an ephemeral port. It links no Slint (the lock-walk lint).
2. (done) **The `fe` scaffold.** `fe/` at the repo root: React + Vite in TypeScript, one page that reads
   `/api/version`; `xtask build` builds it with npm (already a build requirement for the icon) and
   the bff embeds `fe/dist`; the bff's tests use a fixture when `fe/dist` is absent.
3. (done) **Packaging.** Left for the user's runs: on Windows a bad `bff.ini` or a bind failure of
   the service is reported only as an SCM start failure (no log yet: write it to a file as the
   instances do, a later slice), and whether the bff's virtual account reads `config\` (the
   ALL SERVICES check in `installer/AGENTS.md`).
4. (done) **The first read-only page.** The instances and the state of each (`ListInstances`, `Status`: the
   calls the manager answers without authorization), shown read-only through `private-ai-manager`.
   The bff's account must reach the manager: the D-Bus policy on Linux, the pipe's SDDL on Windows
   (today SYSTEM, Administrators and interactive users only). The server settings are not shown yet:
   reading them needs `control`, which waits for the design of who is acting.
5. (done) **The web UI's own checks.** `npm --prefix fe run typecheck` (the tests included), `lint`
   (ESLint, typescript-eslint, React hooks rules) and `format:check` (Prettier), in "Commands" of
   `AGENTS.md`; the coder runs and reports them for every `fe/` change. `fe/` is on TypeScript 6
   (below, "Later, not planned yet").

Every slice that changes what users see starts with a brief from the `designer` agent and ends with its
review (user, 2026-11-14).

Decided with the user on 2026-11-14 (relayed by the web UI session, confirmed here):

- **Who is acting.** The user logs in to the web UI with their OS account (PAM on Linux, `LogonUser` on
  Windows); the bff forwards that identity to `private-ai-manager`, which applies today's rules
  (`control` for any user, `configure` for administrators). Before this exists, nothing changes
  anything through the bff.
- **Engines.** Each preset declares its engine (llama.cpp today, Strata later); the web UI shows one
  mixed preset list, and each engine keeps its own file (llama.cpp's `presets.ini` as today). Only
  llama.cpp for now. A preset with no engine declared is a llama.cpp preset, so nothing migrates and
  today's `presets.ini` stays valid as it is (user, 2026-11-14, relayed by the web UI session). The
  engine is chosen from the list of available engines, not typed (user, 2026-11-14, relayed): the bff
  exposes that list (e.g. `GET /api/engines`, today one entry) and a check refuses a write naming an
  engine outside it. The coordinator's choice: a preset without the key is read as llama.cpp and the
  key is not written back for it, so no file changes until the user picks another engine.
  Corrected on 2026-11-15: a preset names its engine by the file that holds it, never by a key;
  llama-server refuses an unknown key in `--models-preset` (llama.cpp v1.0.0
  `tools/server/server-models.cpp:415` leaves `ignore_unknown_keys` false; `common/preset.cpp:325`
  throws), so an `engine` key would stop it loading its presets.
- **First editing slice.** The whole UI's structure in `fe/DESIGN.md`, then the Server page of instance
  `default` with the same controls and checks as `pai-config`. The web UI session (`fe/` only) sends
  the coordinator the bff API contract it needs (login and session, reading and writing the server and
  preset files, start, stop, restart, with error keys) and the checks that live only in the Slint layer
  and must be exposed from `pai-app`, the manager or the bff rather than copied into `fe/`; the bff
  side is scheduled from that contract.

The web UI's side (the web UI session, `fe/` only): slice 1a done (e19f3d2: the shell with hash routes,
sign-in against `/api/session`, the read-only Server page, built against mocks; not yet tried against a
real bff until d9bbe90's hand check, which found no mismatch); 1b done (4255577: editing and save for
administrators, save bar, client checks, refusals beside their field, 409, 401 mid-edit; against
mocks, no PUT route yet); 1c part 1 done (396d25c: Start, Stop, Restart and live state, against
mocks); 1c part 2 done (47e2c67: Start at boot, against mocks), so fe slice 1 is complete on the
web UI's side; the bff routes it needs are slices 6b to 9. Models page (`fe/briefs/02-models.md`):
2a done (4731d88: the read-only preset list at `#/models`, against mocks of slice 11); 2b done
(c06c90f: a filter by preset id or model path); next 2c (an administrator's on/off switch per row,
which needs a write route for a preset's on/off state, contract to come). Open with the user:
Back, Forward or a typed address leave a dirty form without asking.

The bff side of the web UI's slice 1, from the contract `fe/briefs/api-contract.md` (the web UI
session's, following the coordinator's shape; the fe is built against mocks), each test first:

6. **What items 6 to 13a left open** (each claim checked against the code on 2026-12-03; the done and
   moot ones removed, their text in git). The sign-in page rule, the `Host` guard, LAN listening and the
   milestone 13a are built and installed.
   - LO, closed 2026-12-03 but for: `client-not-authorized` could say how to join `pai`; not planned: `PAM_RHOST`, zeroing the
     password. With step 9 (Windows): the bff's start error has no log file, instance services have no dependency on the manager.
   - 9d (the restore at an instance's start) closed 2026-12-03, checked on the CPU (ARCHITECTURE.md). Left: its first run on
     Windows (step 9), and the 240 s and 300 s from a first measured save of a real conversation (the user's GPU window).
   - Later: `Secure` and `__Host-` cookies with step 14's TLS; `GET /api/engines` with 13c.
   - The user or Windows: SI3's call site and SI4 (Windows only); `WRITE_TIMEOUT` from a first real save; the bff's account reading `config\`; the network logon right.
13. **Nodes and instances** (user, 2026-11-17, after the preset cards and LAN access). The web UI's top
    level is the node: this machine under its host name, its instances inside (`default`: llama.cpp);
    the same page takes more nodes when the director comes (R13, step 14). Each instance is
    collapsible; collapsed it shows, for now, only its engine, its port and its tags (user, 2026-11-20: the
    Overview tile is the collapsed view and the instance page the open one, no fold control; the engine
    shows on a tile only when the instances run two or more engines), one or more
    labels the administrator assigns to it (user, 2026-11-17). Built on the bff and the manager (slices 11
    and 12): `GET /api/instances` items `{id, engine, state, port, tags, instanceTags}`, tags in the server
    profile's `[Server] Tags` (read-only in the web UI until the server profile page, user 2026-11-20) and in
    the instance's own `Tags`, set by `PUT /api/instances/{id}/tags`; tags are labels only. The web UI part is
    fe brief 12 (slice T1).
    The About page, the host name in the navigation and each instance's start at boot in
    `GET /api/instances` are done (slices 13 and N, 2026-11-20).
    Creating and removing instances is done in the manager and the bff (slice 16, 2026-11-21; the web UI
    is slice 17). Left from its review: on a CRLF `instances.ini` the appended section is LF, so the file
    has mixed line endings (the manager reads both); `"default"` as the protected id is written in both
    `service.rs` and `crates/bff/src/instances.rs`; `crates/bff/README.md` says the association route's
    `client-address-in-use` carries the port, the code passes the other instance's id.
    **React's own features for the UX** (user, 2026-11-21: "abbiamo React come framework, utilizziamo le
    feature che offre per migliorare la UX"): the web UI (React 19.3.1) uses useOptimistic for instant
    feedback on writes with rollback on refusal, useTransition/useActionState for pending saves,
    useDeferredValue for filtering as you type, createPortal for overlays; the designer records the
    patterns in `fe/DESIGN.md` and every brief from C1 on applies them. Then the whole GUI (user,
    2026-11-21: "in generale usa tutte le feature per tutta la gui, al momento è molto basica"): a UX
    pass over every page (sign-in, Overview, instance, model profiles, About, the shell), from the
    designer's audit of what is basic today and a phased brief, built in slices after C1; after U17b it
    waits for C2, About and node info, 2g/2j, slice 17, model profile tags, then R4 and R5 (user, 2026-11-21,
    2026-11-22)
    (fe brief 17: U17a skeletons, U17c sorting and U17b tile chips built, U17h with A1 (ffa71ac); U17d 2026-12-03 (e79a9074; advice left: keep open cards with the position, the stale entry key of a same-address arrival); U17e, U17f, U17g 2026-12-03).
    **One models folder for every engine** (user, 2026-11-21: "usa una folder unica per i modelli tra i
    differenti motori"; asked whether a server profile may still name another: "unica e basta"): one
    models folder per node, shared by llama.cpp and later Strata, owned by the framework rather than an
    engine's tree; `[Server] ModelsDir` leaves the server profiles. No migration of existing folders
    (pre-release). The architect designs the path per OS, the owner and permissions, what the engines'
    packages and the model file picker (M3 lists that one folder) change; slices before M3. Decided
    (user, 2026-11-21, ARCHITECTURE.md "One models folder for every engine"): Linux
    `/var/lib/private-ai/models` (the service user's home opened just enough to reach it), Windows
    `%ProgramData%\private-ai\models`, macOS keeps `~/.llama.cpp`; the instances and `pai` members write
    it. Slices F1 `pai-core` (the path, `ModelsDir` dropped, `LLAMA_CACHE`), F2 the clients, F3 packaging.
    **Choosing the model file on the web model profile page** (user, 2026-11-21: "a quando la selezione
    degli asset nel repo dei modelli? (ora testo libero)"): `hf-repo` offers the GGUF files (quants) of
    the Hugging Face repo, read by the node as the GUI's `crates/app/src/hf.rs` does; `model` offers the
    GGUF files already in the models folder. After slice 17 and the rest of the UX pass; the architect's
    design first (the node calls huggingface.co: outbound network, the HF token in the machine-wide
    state still to place), then the designer's brief, then tester and coder rounds. Decided (user,
    2026-11-21, ARCHITECTURE.md "Choosing the model file on the web"): public repos only (the token comes
    with item 13's machine-wide state), the endpoint fixed to huggingface.co, every models folder of the
    node's server profiles grouped by folder (superseded the same day: one models folder per node). Slices M1 listing into `pai-core`, M2 `GET /api/hf/files`,
    M3 the manager's `ModelFilesAs` and `GET /api/node/model-files`, M4 the pickers (designer first).
    Moved ahead (user, 2026-11-23, asked again): M1 then M2, M3 in parallel listing today's
    `paths::instance_models_dir()`, then M4 with MP3's create form sharing the picker; F1 to F3 later as
    one unit in one deploy. M1, M2, M3 and M3b built 2026-11-23 and 24.
    Then M3b (`ARCHITECTURE.md` ~3038): the bff's model profile save takes `model`, `hf-repo` and
    `hf-file`, only from the lists (user, 2026-11-23: no free text; `hf-file` checked against the repo's
    listing at save). The web side is brief 22 (`fe/briefs/22-model-sources.md`, MP3 and M4 together):
    22D delete built (2026-11-23), 22P the shared picker (after M2, M3), 22C the New form with Copy as a third
    "Start from" (after 22P), 22E the picker on the Assets card (after M3b). Decided (user, 2026-11-23):
    Copy inside New; Delete shown on any switched-off profile, the 409 naming the instances; only
    listed items.
    **Collapsible cards** (user, 2026-11-23: "the assets section opens collapsed ... it could be applied
    to every section, with collapse-all and expand-all controls"): brief 23
    (`fe/briefs/23-collapsible-cards.md`): the cards of the two long forms collapse, each card's state
    remembered per page kind, Expand all and Collapse all before the first card. Decided (user,
    2026-11-23): cards start open (Assets closed), only the model profile and server profile pages.
    K1 built 2026-11-29 (the pattern, the controls, the model profile page and the instance profile
    entry page, brief 23 revised the same day; nits left: `keep()` writes storage inside a setState
    updater, the card id recovered from the heading id by slicing, both control buttons use
    chevron-down); K2 built 2026-11-29 (the server profile page's five cards, `pai-cards:server-profile`; nit: CARD_OF's card ids are plain strings that could drift from CARD_IDS).
    Then (user, 2026-11-21): the Hugging Face token is handled through authentication, for gated and
    private repos and downloads: the architect designs it with item 13's machine-wide state (options:
    "Sign in with Hugging Face" OAuth from the web UI, or a token an administrator enters; stored once by
    the manager, used by the bff's listing and the instances' downloads, never shown back), a slice M5.
    **Tags as chips** (user, 2026-11-21): the instance tags field becomes a row of chips: a round "+"
    that, clicked, opens an oval input for one label; confirmed, it becomes a chip and a new "+"
    follows. While typing, the labels already used (on any instance or server profile) are suggested.
    No edit of a chip: remove it and add it again. How a chip is removed is the designer's (the user
    had no preference). Web UI only (`PUT /api/instances/{id}/tags` unchanged); designer's brief first.
    Long tags (user, 2026-11-21): shortened with an ellipsis on one line; a smaller font if needed;
    wrapping only when nothing else fits. Hovering a shortened tag (and focusing it from the keyboard)
    opens a temporary larger pill with the whole text. C1 (chips, "+", x, the long-tag rule, the hover
    pill) and C2 (the suggestions) are built, brief 15 done
    (user, 2026-11-21). Test flakes seen at C1, to fix test-side when
    a slice touches them: `ModelProfilePage.test.tsx` 2d.63 (title asserted before the effect writes
    it), `NodeNav.test.tsx` ~211 (a read count), `SignInOnly.test.tsx` S1a.10, `NamesPagesV2b.test.tsx` and `NamesPagesV2b2.test.tsx` 28 V2b.1 (red under load, green alone, 2026-12-04).
    **Create and delete model profiles from the web** (user, 2026-11-22): a model profile can be deleted
    only when it is switched off (in `models.ini.disabled`) and assigned to no instance; otherwise the
    manager refuses with a keyed refusal naming the reason (the instances it is assigned to). The web
    also creates a model profile (an id and its model file), born switched off; creating can clone an
    existing profile, copying its settings into the new one (user, 2026-11-22). Deleting drops its tags
    (`model-tags.ini`). Built with slice 17; the architect's design first (new manager methods, since the
    manager has none for create or delete today; the GUI keeps writing the pool files whole), then the
    designer's brief. Decided (user, 2026-11-22, ARCHITECTURE.md "Create, clone and delete model profiles
    from the web"): `CreateModelProfile(As)` (from a model file, an `hf-repo`, or a clone of another
    profile's section and tags, never its assignments) and `DeleteModelProfile(As)`; the manager's
    "needs `model`" rule loosened to `model` or a download key. Slices MP1 to MP3; MP1 (the manager) and MP2 (the bff routes) built 2026-11-23; MP3 with slice 17.
    **Instance labels** (user, 2026-11-23: "let me rename the instance, if it still makes sense, since for
    me the instance is engine + port"; chosen: a label beside a fixed id, built inside slice 17): an
    instance shows its label when set, otherwise its engine and port ("llama.cpp :9931"); the id never
    changes and is shown small. Design `ARCHITECTURE.md` "Instance labels" (a `Label` key in
    `instances.ini`, 1 to 64 characters, unique on the node ignoring case, empty clears it); slices IL1
    (manager and `pai-core`) and IL2 (bff), then the web UI as brief 16's 17f. IL1, IL2 and 17f built 2026-11-23 (left: WebKit at 1280 px puts Start at boot's checkbox on its own row, not caused by 17f).
    W1 built 2026-11-23: the bff's nine single-call writes answer 504 `client-timeout` once the call
    reached the manager (`timeout_answer`, shared with the saves). W2 built 2026-11-23: the run verbs, `boot_write` and `tags_write` move to
    `write_timeout` (`boot_read` keeps the read limit), and a manager `Unavailable` after the call was
    handed over is 504 as in the saves. Left: the web UI shows the generic `request-failed` for a 504 on the verbs, boot,
    tags and the creates and deletes (only the server save reads `client-timeout`), worded by the
    designer with slice 17.
    **About and node info** (user, 2026-11-22): the About page keeps only the framework's version and
    the operating system, with its version, of the machine the service runs on (the node's bff, or the
    director's); everything else it shows today (host name, engine and GPU runtime versions) moves to the
    node's info, which also gains the version of every engine (llama.cpp, Strata, ...), the operating
    system and its version, and the GPU driver versions. Right after C2, before 2g/2j: the architect's
    design for the new `GET /api/node` fields (where each version is read, and from which account),
    then the designer's brief for both pages. Decided (user, 2026-11-22, ARCHITECTURE.md "About and
    node info"): the manager reads the node facts (new `NodeInfo`/`NodeInfoAs`, which the director
    will call too), the Vulkan driver per GPU included (a `pai-manager vulkan-probe` child; its first
    run on this machine needs the user's go-ahead), About reads `/api/version` with `os`. Slices AN1 to
    AN5 (brief 18 for AN5, split AN5a and AN5b). Built: AN1, AN2 (the Vulkan child and join; its first real run on
    this machine still waits for the user's go-ahead). Built: AN5, the About and Node info pages (2026-11-22; they show real node facts once AN3 and AN4 land). First real Vulkan run (user's go-ahead, 2026-11-22): 3 rows, PCI ids as lspci, radv, Mesa 26.0.8, 2.2 s. Built: AN3, the manager's `NodeInfo`/`NodeInfoAs` (2026-11-22). Built: AN4, the bff's `/api/version` (name, os) and `/api/node` relay (2026-11-22).
    **Tags on model profiles** (user, 2026-11-22): a model profile carries tags too, as chips with the
    same suggestions (C1, C2), for three uses: labels and a filter on the Models page, routing (the router
    and the director pick a model by tag, step 14 and item 14), and shown to clients in the model list
    the API offers. After slice 17 (it redoes the profile pages), before R4 and R5; the architect's
    design first (where the key lives in `models.ini` and whether llama-server tolerates it, the
    manager's checks, how the router and the client list read it), then the designer's brief.
    Decided (user, 2026-11-22, ARCHITECTURE.md "Tags on model profiles"): a manager-owned side record
    `model-tags.ini`, no restart for a tags-only save, one shared tag vocabulary, routing by
    `"model": "tag:<t>"`; no tags on macOS yet. MT1 to MT3 closed 2026-12-03; routing and the client list come with the router.
    **Resources belong to the server profile, placement follows** (user, 2026-11-21): a bare model profile
    cannot know its GPU/CPU distribution until it runs on an instance. The server profile should bind the
    resources an instance may use (which GPUs, RAM, CPU threads, the backend SDK), so a model profile
    served under that server profile gets those resources; and the node's hardware may need a profile of
    its own (GPUs with VRAM, RAM, CPU, the installed SDKs and runtimes). First the architect's design: how
    the server profile's resource set relates to the model profile's `device`, `tensor-split`,
    `n-gpu-layers`, `n-cpu-moe` (defaults, overrides, or derived at render), what the manager renders into
    `models@<id>.ini`, where the memory estimate runs, the node inventory (G2's probe, the versions files,
    pai-hwmon), and what changes in the GD card and brief 16. Before slice 17's sub-slices that touch the
    server profile form (17a).
    Decided (user, 2026-11-21, ARCHITECTURE.md "Resources belong to the server profile"): a server profile
    key `[Server] Devices` (the probe's GPU names in order, or `none`; absent = every GPU) passed to the
    router as `--device`; model profiles keep `split-mode`, the `tensor-split` weights (in the server
    profile's GPU order) and optional fixed `n-gpu-layers`/`n-cpu-moe`, llama.cpp's `--fit` places the
    rest; GPUs are named as the probe prints them; the memory check counts only the instance's server
    profile's GPUs (this replaces the 2026-11-17 decision that it counts every GPU of the node); host RAM
    and CPU threads are shown in the node inventory with no budget. R1 (inventory, a1a3458), R2
    (the `Devices` key, 3aaa4dc) and R3 (the per-pair memory check) are built; left: R4 `device` off the web model profile
    page, R5 the web UI (a GPUs card on the server profile page, designer's brief first, after the whole of slice 17 (user, 2026-11-21); it also
    gives `pai server show` a Devices row). R4 is built together with R5, not before: taking `device` off
    the web keys first would make the model profile page's GPU card send a key the bff refuses.
    With R4/R5 also: fe briefs 11 and 14 and the doc comments at `service.rs` ~8660 and ~8878 and
    `devices.rs`:5 still describe the retired every-GPU memory rule.
    **Also (found by the designer at C1, 2026-11-21):** the Server form's Hostname checkboxes are 20x20,
    an axe target-size (WCAG 2.5.8) finding at 1280 px; fix in U17e or 17a, whichever touches the form first.
    **GPU distribution on the model profile page** (user, 2026-11-20: "Non vedo gli slider per la
    spartizione dei layer"): the web UI edits `device`, `split-mode` and `tensor-split` as the GUI's GPU
    table does (fe slice 2f of brief 02, never scheduled until now). Built beside slice 14: first the
    architect's read of the server's GPU list through the bff (the manager probes it for the memory
    check), then the designer's brief, then one tester and coder round on both sides; the three keys move
    to `checks::WEB_MODEL_PROFILE_KEYS`. Tensor placement (`override-tensor`, 2j) stays later.
    Designed: `ARCHITECTURE.md` "GPU distribution on the model profile page" (G1, G2) and fe brief 14
    (GD1, GD2). User decisions (2026-11-20): a number field per GPU with its share shown, Move up / Move
    down for the order; per-GPU layer sliders like the GUI's come with 2g (the model's layer count);
    Draft device and Vision GPU list the probed GPUs in a small later follow-up.
    Order (user, 2026-11-21): 2g (per-GPU layer sliders, the model's layer count read from the GGUF
    header), the Draft device and Vision GPU lists, and 2j (tensor placement, `override-tensor`) come
    right after C2 and before slice 17; the architect's read of the layer count first, then the
    designer's brief.
    Decided (user, 2026-11-21, ARCHITECTURE.md "Layers, MoE and tensor placement on the web model profile
    page"): the sliders read the saved `model` (manager `ModelInfoAs`, `GET
    /api/profiles/model/{id}/model-info`); an `hf-repo` not yet downloaded gives no layer facts for now;
    the manager refuses `override-tensor`, `device-draft` or `mmproj-device` naming a GPU outside the
    instance's server profile `Devices`; `moe-cache-mib` stays off the web until its floor rule.
    Built (2026-11-22, `git log` holds each): L1 to L4, J1 (the tensor list in `ModelInfo`), 2g (brief
    19, LS1, LS2a, LS2b) and N1 (brief 20, the side menu as Nodes and Profiles). Left from them: the
    warning before Save for a Draft device or Vision GPU outside `Devices` (with R4/R5; the save refusal
    already names the GPU), and Server profiles entering the menu with its page (slice 17a).
    In progress: 2j, brief 21 (`fe/briefs/21-tensor-placement.md`, 2026-11-22: a Tensor placement card
    of rule rows, tensor kind, layers, device, the raw rules editable as text; TP1 T.1 to T.9 built
    2026-11-23; TP2 T.10 to T.13 built 2026-11-23; TP1b T.18 to T.23 (the rule row aligned, an x to remove and a + to add: the user's feedback on the deployed page, 2026-11-23) built 2026-11-23; TP3 T.14 to T.17 built 2026-11-26; left the designer's D4 (WebKit draws every select 42 px: `height: var(--control-h)` in the global `select` rule); the brief's two questions, a
    tensor picker and Move up/down for rules, taken as recommended: not now). Slice 17 started 2026-11-22 at the user's request, beside 2j: the designer refreshes brief 16 against main first, brief 16 refreshed (60eb2bd); 17a (the Server profiles list and page, the form moved off the instance
    page) built 2026-11-23; 17b (create and delete a server profile) built 2026-11-23; next 17f (instance labels and the
    504 texts, after IL2) and TP2, one `fe/` user at a time; 17e built 2026-11-25, 17c and 17d 2026-11-26.
    TP1c and 17b2 built 2026-11-24. After 17f (user, 2026-11-23: "the + touches the row above; New server profile should be a + at the end
    of the list"): TP1c (brief 21, 21 T.24, room above the +) and 17b2 (brief 16, 17b2.1 to 17b2.5, a list's
    add is a + after the list, its accessible name unchanged; the same rule amended into 17c.1 and 22 C.1).
    Then 22D4 (brief 22, 22 D4.1 to D4.12; user, 2026-11-24, on the deployed 22D2: "the minus goes in the
    model profiles list beside each model, not in the model page; there Delete beside Save and Discard"):
    a 40 px minus on each row of the Models and server profile lists, disabled with a hint while the
    profile is on or used; on both profile pages Delete as a text button at the start of the top Save
    bar, disabled with the same hint when it cannot act; 22D2's status row and minus and all of 22D3
    superseded. The user confirmed the layout from a preview before the build. 22D4 built 2026-11-25
    (D4.1 to D4.15, review fixes D1 to D8). L1 built 2026-11-25 (D4.23 to D4.28 and D4.34: the trash
    alone in a last Actions column, Used by in its own column, every control centred within 1 px, the
    confirm row readable at 320 px; review fixes: the confirm cell freed from the Actions rules, the
    switch's flex line, the confirm group sticky in its scroll box). The UX check's Firefox segfault of
    22D4 did not recur: 0 failing in Chromium, Firefox and WebKit on L1. Next L2: D4.29 to D4.33 and
    D4.35 to D4.37 (brief 22).
    Then GT2 (user, 2026-11-24): `RocmHostMemoryGtt` (GT1's server profile key, on when unset) as a
    field in the Server page's SDK tuning card beside `RocblasUseHipblaslt` (designer brief, then
    tester and coder), after 22D4 (brief `fe/briefs/25-rocm-host-memory.md`, GT2.1 to GT2.5: a checkbox
    "Host memory as GTT", checked when unset; GT2 built 2026-11-25). Then GT3: the same key in the GUI configurator's Server
    tab (`crates/config/ui/server_page.slint`, beside `rocblas_use_hipblaslt`), and `pai`'s server
    commands if GT1 left it out there. GT3 built 2026-11-25.
    Then 17f2 (brief 16, 17f2.1 to 17f2.10: the display name set from a pencil after the page heading, the
    hint saying the ID, service, files and address stay, Rename removed; user, 2026-11-24: "Rename is not
    clear, we need another UX", the pencil chosen over a facts row), after 22D2. 17f2 built 2026-11-25.
    22D2 built 2026-11-24. Then 22D2 (brief 22, 22 D2.1 to D2.10: Delete as a − beside a status row on both profile pages, the Save
    bar sticky at the top; user, 2026-11-23: "put a minus right of the status and the edit commands at the
    top", the bar at the top confirmed) and the UX audit, brief 24 (A1 built 2026-11-25; A1 to A10, 26 criteria, ranked: A1 run
    an instance from its tile, A2 the switch on the model profile page, A3 "Served by" on the Models list),
    after the user's "the designer should know these things" and "few clicks to reach an action"; the
    principles are DESIGN.md section 1, 6 to 14.
    Built: G1 and G2 (66b2bb3) and the web UI's GPU card, GD1 and GD2 (2026-11-21). Left, the
    designer's preferences for a later pass: at 1280 px Move down drops under Move up, and the "Free
    memory as of" line and Auto/Even sit in the form's label column, away from the weights.
    **Presets are a shared pool per node, assigned to instances** (user, 2026-11-17, a requirement
    change that replaces "a model belongs to one instance" of the same day): a preset is assigned to
    one or more instances; removing an instance removes only its assignments; editing a preset applies
    to every instance it is assigned to; the on/off is global with an explicit per-assignment override;
    before a preset is applied to an instance the manager checks the instance's `ModelsMax`, the
    full-GPU memory estimate against all the node's GPUs (strict: refused even with `fit` or a CPU
    placement), the model file on the node and the engine's keys; other nodes later (step 14). The
    navigation: node > instances, each with Server and Presets tabs, then Models (the shared pool)
    under the node; `#/models` opens the pool as today (user, 2026-11-17, through the web UI session). Designed: `ARCHITECTURE.md` "Nodes and instances" (the pool is today's
    `presets.ini`, assignments in `assignments.ini`, the manager renders `presets@<id>.ini` per
    instance), thirteen slices in its order, after the preset cards. Slices 1 (the render,
    `pai-core` `assign.rs`), 2 (the manager renders and launches) and 3 (`assignments.ini` shipped,
    `After=private-ai-manager.service` on the instance unit) done 2026-11-17. Left: the manager never
    re-renders when `assignments.ini` appears on disk (an engine-only upgrade, or an rpm transaction whose
    framework %posttrans runs first, leaves `default` with `[*]` only: the deb order is safe); on Windows
    the instance services the manager creates have no dependency on `private-ai-manager` (set it at
    creation); the docs (`installer/AGENTS.md` ~64 and ~92, `docs/build-packaging.md`) name two defaults; the e2e test of a failed render pins its log line only by parts;
    seen at the install of ad525d3 (2026-11-17): apt configured the engine first, its postinst started
    `llama.cpp@default` while the framework's upgrade had the manager stopped, so no manager job was queued,
    `After=` did nothing, and the instance found no `presets@default.ini` yet (`NoPresets`); a restart once
    the manager had rendered fixed it. It bites only while a render is missing (the first upgrade), so it
    is noted, not planned (no migrations before the release); a server write re-renders every
    instance (only the written one would do); missing tests: a render failing after the pool write, the
    second instance over its max, the D-Bus and pipe `BadFileName` for `presets@<id>.ini`. Clients still
    cannot write a `[*]` section (decided 2026-11-17); a hand-edited `[*]` is rendered.
13c. **Strata as the second engine** (user, 2026-11-17): the manager runs and configures a Strata
    instance beside the llama.cpp ones, after item 13's manager slices (4 to 12), since it needs
    `CreateInstance`. Decided: the manager writes and launches Strata's own run config and profile
    (`strata serve` / `strata runtime start --profile`), not `strata.conf` + `strata-start`; the first
    milestone runs and configures (start, stop, restart; server and model keys read and saved through
    the manager and the web UI); the Strata serving :8580 today stays untouched until the user decides
    the switch (a separate go-ahead). One Strata server holds one model, set at start (no router, no
    models preset). First the architect's design (engine abstraction in the manager, the run config and
    profile as the instance's files, identities and the API key, packaging or a found install). Input: a
    read-only inventory of Strata 0.1.60.1's server and model parameters, kept locally (not committed:
    third-party facts, mappings partly guessed) at `build/linux/strata-params.md`; open there: the
    engine's own flag list (its `--help` was not run), the JSON-only run-config keys, health and props
    endpoints. Also (user, 2026-11-17): integrate Strata's build scripts from
    `/mnt/data/git/strata-framework` (`00`..`04` `.sh`/`.ps1`: the newest Strata release tag, llama.cpp
    at the commit Strata pins, the engine per backend `hip|cuda`, one at a time, and the Terminal; the
    `strata-framework-<backend>` `.deb`/`.rpm`; `/opt/strata-<backend>`) into xtask, and split every
    phase by three product arguments: `llama.cpp`, `strata` and `pai` (today's `framework`), so each
    builds, packages and installs on its own. The design decides the backend argument, the package
    names, Strata's licence in the packages and what happens to the strata-framework repo.
    Also (user, 2026-11-24): keep systemd-oomd from killing an engine instance. This machine runs
    systemd-oomd (systemd 259, Ubuntu): `user@.service` ships `ManagedOOMMemoryPressure=kill` at 50 %
    (`/usr/lib/systemd/system/user@.service.d/10-oomd-user-service-defaults.conf`), which the user
    turned off here with `ManagedOOMMemoryPressure=auto` in `/etc/systemd/system/user@.service.d/
    90-oomd-pressure-off.conf`, so the Strata started from the user's session is not killed under
    pressure. The instance units (`llama.cpp@.service`, later `strata@.service`) run in `system.slice`,
    where nothing sets `kill` today, so they already read `auto` (`systemctl show`). Read in
    `systemd.resource-control(5)`: `auto` on a unit does not shield it when an ancestor slice has
    `kill`; the shield is `ManagedOOMPreference=avoid` or `omit` (root-owned cgroup, xattr support).
    The architect decides which keys the instance units ship (`ManagedOOMMemoryPressure=auto`
    explicitly and `ManagedOOMPreference=avoid` or `omit`), and whether `pai-manager` and `pai-bff`
    take them too.
13d. **Hardware monitoring, metrics and log consultation** (user, 2026-11-21; built after 13c, user's order). In the web UI: a live
    view of the node's hardware streamed as the native GUI's HW Monitor does (`crates/app/src/hwmon.rs`:
    GPU busy, VRAM, GTT, memory activity, PCIe, CPU, I/O wait, RAM, swap, disk, one sample a second),
    and a history chart of the same metrics. Behind it a monitoring and logging module that collects
    the metrics and acts as a log router when an administrator consults logs: the logs stay on each
    host for now (no central log collector yet; the journal on Linux, the instance log files on
    Windows), read on demand. External tools are welcome where they fit (the user named OpenTelemetry,
    which also carries logs). First the architect's design: options (OpenTelemetry collector and SDK,
    Prometheus-style exporters and a time-series store, or the manager's own sampler with a small
    history store), what runs on each node, retention, the trust boundary (who reads logs, the group
    `pai`), how it reaches the director (step 14) later, packaging on Linux and Windows; then a
    designer brief for the live view and the chart.
    Decided (user, 2026-11-21): the manager's own sampler in a new crate `pai-hwmon` (shared with
    pai-config's HW window), an in-memory 1 s ring and RRD-style history tiers in SQLite (5s:1h, 20s:4h,
    2m:24h, 15m:7d, 1h:30d, configurable in `manager.ini`), an SSE stream through the bff; every `pai`
    member reads instance logs; the disk card follows the default models folder only; an OTLP export
    later. Slices: 1 pai-hwmon with measured sample cost, 2 live stream, 3 history, 4 log consultation.
    A future central log collector (not now): OTLP, Fluent Bit on the nodes, VictoriaLogs behind the
    director (ARCHITECTURE.md 13d).
14. **The router**: R11's gateway, one OpenAI-compatible endpoint, a service of its own, with authentication that
    sends each request to the instance serving the model asked for, across instances and later engines
    (user, 2026-11-17: after nodes and instances). It logs every request (user, 2026-11-18): the
    client's address, from the connection or from `X-Forwarded-For` / `Forwarded` only when configured
    (which proxies are trusted), the User-Agent, and what else helps: the authenticated caller, the
    model asked for and the instance that served it, status, latency, prompt and completion tokens; never
    the prompt or the reply text, nor a key. No time field where the record goes to the journal, which stamps it
    (user, 2026-11-18); a log file (Windows has no journal) carries the time. The design decides the
    format, where the log goes and its rotation.
    Designed 2026-12-03 (ARCHITECTURE.md "The gateway (R11 ...)"), slices GW1 to GW10 (revised to the answers below; GW4 the first usable, GW4m the metrics, GW6 and GW7 the engine switch: one node, several instances; several nodes with step 14). **Requirement change (user, 2026-12-03): the
    gateway is a separate service that can balance several services on several servers**, not a part of the bff. Also the
    user's: the instances' own ports stay without a key, said on the page; a request may autoload a model, as today; plain HTTP
    on the LAN as the admin UI. It receives its configuration
    from the manager or the director, whatever machine it is on; one model name on two servers is balanced only when both use the
    same model profile; local instances come from the manager (user, 2026-12-03). One address
    serves instances of different kinds on different ports, e.g. an LLM and an embedding one, each request going to the
    instance that serves the model asked for (user, 2026-12-03; GW4's done-when: chat and embeddings through one address). It lists every model of the node's
    instances through their instance profiles, whatever their engine, stopped ones included; a request for a stopped
    instance's model makes the server stop an engine and start the one assigned to it: an instance keeps one engine, only
    instances of one declared exclusive group exclude each other (the embedding never stops), the running answers end first
    within a limit, beyond it 503 (user, 2026-12-03; supersedes the design's "starts nothing"). It exposes an endpoint with
    metrics, such as the t/s of prefill and generation, and others to be found later (user, 2026-12-03). Only an
    instance marked `GatewayStart` (off until set) is started by a request; the drain limit (300 s) and the least stay (120 s)
    are fixed for now (user, 2026-12-03). The manager always decides, and restarts the engine or blocks the
    request; the gateway only asks (user, 2026-12-03). GW1 (the keys, their record, gateway.ini: pai-core) closed 2026-12-03; GW2a (the manager's key record and verbs) closed 2026-12-03; GW2b1 (the keys' wire, protocol 5) closed 2026-12-03; GW2c (`pai key`) and GW2b2 (`GatewayConfig`) closed 2026-12-03; GW3a (the gateway library: keys, probes, `GET /v1/models`) , GW3b (main, the driver, the manager as source) and GW4a (the relay, the balancing, the failover, the listener) and GW4b (the Linux package, shipped disabled) closed 2026-12-03; GW4's done-when (chat and embeddings through one address) waits for a real run on the node. GW4m done 2026-12-12 (`GET /metrics`, Prometheus text 0.0.4: requests, token and timing counters, two histograms on the design's 12 buckets, `queued`, `in_flight`, `backend_up`, `failovers_total{model}`, `config_age_seconds`, `build_info`; labels bounded at feed time, scrapes not counted, token counts JSON integers only; left, low: `failovers_total`'s HELP says answered though it counts a second backend tried, `in_flight` has no 0 series for a backend never chosen, the scrape renders under the table lock, and no test of a retried stream cancelled or of a model gone from the answer mid-request; its real check on the node is a scrape after the next deploy). GQ7 (requirement, user 2026-12-12; designed in ARCHITECTURE.md "TCP keepalive on the gateway's sockets"): a configurable TCP keepalive on the gateway's sockets, toward the clients it accepts and toward the backends it connects to (firewalls or NAT between the components dropping an idle connection, e.g. a long prefill with no byte on the wire); ONE shared set of four members of the one `gateway` node setting after `affinityTtl`, used for both directions (the user's answers "one figure for both" and "four boxes", read as one shared set: to confirm, a set per direction stays as option B): `keepalive` (on/off, default on), `keepaliveIdle` (10 to 7200 s, 30), `keepaliveInterval` (1 to 300 s, 10), `keepaliveCount` (1 to 127, 3), the first boolean member of the value; slices GQ7a the sockets (pai-core gateway_cfg, pai-gateway: `socket2` set on each accepted and each backend socket, read back by a Linux test through /proc/self/fd), GQ7b the setting (manager, client.rs lenient decode, bff field names, `pai node set gateway --keepalive/--keepalive-idle/--keepalive-interval/--keepalive-count`, `pai node show`), GQ7c the page (a switch and three boxes under the one Save, after the designer's brief), GQ7d docs (GQ7a and GQ7b are built, installed and documented in crates/README.md, 2026-12-12); Windows (SIO_KEEPALIVE_VALS, TCP_KEEPCNT from 1703) type-checked only until GW8. Left from the designer's final web review (2026-12-12), small slices after the web work is committed: the node history's times row moves into `.node-history-plot` (grid row 3, column 2) with one fixed label-column width so each plot and its start time line up; the log screen's filter hint moves back inside `.logs-filter` below 45em; GW5d's exact-seconds line stops acting as a lock (GW5f built, 2026-12-12; GW5g makes a tick then untick of Default leave the field clean, `ttlEdited` set only in `onFigText`). The designer's second pass (2026-12-12) added two criteria for the node history, after the web work is committed: charts in the same grid row start their plots at the same y (`grid-template-rows: subgrid` over h3, summary, plot and Figures, or a two-line min-height on the summary), and at least `--space-2` between the axis-label column and the plot (the label column must fit the widest label, such as 131072 MiB). GW5e (user, 2026-12-12): the stickiness clock must also restart when a response ENDS, not only when the request arrives (`Affinity::get` and `set` stamp `last_used` at the choice, `balance.rs` 130 and 172): a response longer than the TTL (an hour-long answer with a 30 minute TTL) leaves the entry expired before the turn is over, so the next turn lands on another backend with a cold cache. Touch the entry again when the relay finishes the stream (success or failure, keyed by the same key and backend), and never expire an entry that has a request in flight; tester first, with a response longer than the TTL and the next turn on the same backend; after GW5c is committed (same files). GW5e's leftovers (reviewer): after a failover the entry keeps the FAILED backend's name (a retry does no `set`), so a failing backend stays sticky for one more TTL (decide: the successful retry should `set` the new backend); a guard test that `set` on a held key keeps `held`; at the 4096 cap an evicted held entry can leave a later request's hold decremented by the older slot (one stickiness miss, accepted, no generation counter). Next: GW5c (user, 2026-12-12: a TTL for the stickiness cache with a default value): the idle time after which a conversation's entry is forgotten (a fixed hour in the code today, `affinity::IDLE`) becomes the gateway's fifth limit, the member `affinityTtl` of the one `gateway` node setting (ini key `AffinityTtl`, judge `judge_affinity_ttl`, refusal `gateway-affinity-ttl-invalid`, as the four limits InFlight, QueueLength, QueueWait, BodySize), default 1 h so nothing changes unasked, 1 min to 24 h (recommended bounds, to confirm), restarting on each use as now; set from Settings > Gateway beside the four limits with the same one Save and the gateway's restart, and by `pai node set`; slices: the manager's setting and bounds (as GQ1's four), the bff row, the page from brief 75 (`fe/briefs/75-affinity-ttl.md`, written 2026-12-12: typed and shown in minutes, 1 to 1440, default 60, sent as seconds, the file and API and `pai node set` in seconds like the other limits; a file value not in whole minutes shows rounded with its exact seconds under the field; placed last, after Body size; `fe/DESIGN.md` gets the one exception to "shown as sent"; a Save restarts the gateway and empties the table, a clause the restart note could add; the page slice waits for the bff row), the gateway reading it at start (GW5 itself done 2026-12-12; its leftovers: reword `Affinity::get`'s doc comment, and the cap drops the oldest inserted key, as ARCHITECTURE.md says, not the least recently used: the architect may revisit). Leftover: the core's purge removes `gateway-keys.ini`.

Later slices (not yet written): the benchmark portal.

### 15. A minimal install image with the manager (last)

Covers: R14. Asked by the user on 2026-11-22, to come at the very end of the order: a minimal
installation image, like a hypervisor appliance, with the manager already installed; the manager then
installs the other packages the node needs (llama.cpp, Strata). Architect's design first. Open, for
then: the base OS and the image formats (an installer ISO, a VM disk such as qcow2/VHDX, a cloud
image); where the manager takes the engine packages from and how it verifies them; installing
packages is a new privileged verb, so it sits with the helper of step 14's "manager without root"
(P1 to P6); the GPU drivers and runtimes the engines need; how the first administrator is created
(the group `pai`) and how the node is reached before the web UI is installed.


### 16. Inkling-2-Mini on the two R9700s, and the looped-model estimate

Opened 2026-11-29 by the first real load of the `inkling` instance (llama.cpp v1.1.0 b12774,
`inkling2_loop`, 128 experts, 24 blocks with `loop.start 6`, `loop.end 18`, `loop.count 3`). It failed
in the compute buffers, not in the weights:

- `split-mode layer` with `tensor-split 1,1` and `n-gpu-layers 999` put all 48 blocks (25 581 MiB) on
  ROCm0: ROCm1 received only the output layer (469 MiB) and 469 MiB stayed on `ROCm_Host`. A looped
  model cannot be balanced by a layer split, because 36 of the 48 logical layers run the same 12
  physical blocks and a layer split hands each card a contiguous logical range, so the loop's weights
  live on one card.
- KV as configured (`ctx-size 524288`, `parallel 2`, q8_0): 8 704 MiB (262 144 cells, 8 global layers)
  plus 255 MiB of sliding-window cache, split 4 352 MiB per card. Usable VRAM per card: 32 624 MiB.
- Pipeline parallelism was on (`n-gpu-layers` > `n_layer_all`, split layer, `offload_kqv`, no tensor
  overrides: `src/llama-context.cpp:590`): it asked 52 050 MiB of compute buffer on device 0, retried
  without it and asked 26 641 MiB, and the load died with `failed to allocate compute pp buffers`.

Slices:

- IK1, the placement campaign for the `inkling` entry, with the `optimize-preset` procedure, all on
  the GPUs (the user, 2026-11-29: keep the two cards working together, no expert weights in RAM).
  Two shapes died today, both measured in the journal of `llama.cpp@inkling`: `split-mode = tensor`
  is refused for this architecture (`LLAMA_SPLIT_MODE_TENSOR not implemented for architecture
  'inkling2_loop'`, a whitelist in `src/llama-model.cpp:419`), and `split-mode = layer` with
  `tensor-split 1,1` puts every looped block on one card, so the load died in the compute pp buffers
  (26 641 MiB asked with pipeline parallelism off, 32 624 MiB usable). The shape now applied is
  `split-mode = layer` + `override-tensor=^blk\.(1[01]|[0-9])\.ffn_.*_exps\.weight$=ROCm1` (the
  routed experts of blocks 0 to 11, a uniform 1 032.8 MiB per block = 12 394 MiB, on ROCm1; the
  experts are 24 786 MiB of the model's 25.9 GiB) + `ubatch-size = 128` (the reserve graph is
  `min(n_ctx, n_ubatch)` tokens, so the reserve divides by 4: ~6.6 GiB) + `ctx-size 524288`
  `parallel 2` kept. Budget per card: ROCm0 ~13.7 GiB weights + 4.35 GiB KV + 6.6 GiB reserve, ROCm1
  ~12.9 + 0.47 output + 4.35 + 0.33 mmproj + 6.6, of 32.6 GiB each. Next: read the real numbers from
  the load log, sweep `ubatch-size` and `ctx-size` for speed, record the campaign in
  `benchmarks/bench.db`. `n-cpu-moe` stays the fallback; the entry's placement is still the
  2026-11-27 estimate until the campaign runs.
- IK1b, what the two loads of 2026-11-29 measured, all of it from the journal of `llama.cpp@inkling`.
  The shape **works**: `offloaded 49/49 layers to GPU`, `load_tensors: ROCm0 13 188, ROCm1 12 862,
  ROCm_Host 469 MiB`, KV 4 352 MiB per card, load 30 s, `n_ctx_seq 262144`. The card balance, one
  number per line:
  - `ctx 524288 ubatch 512 parallel 2`: ROCm0 32 624 = 6 530 free + (25 130 = 13 188 model + 4 469
    context + **7 472 compute**) + 963 fragments; ROCm1 = 12 088 free + (17 344 = 12 862 + 4 458 + 23).
    All the compute is on ROCm0. Prefill of a 28 310-token prompt **182.57 t/s**, decode 24.05.
  - `ctx 262144 ubatch 128`: **compute 2 314 MiB**, host 195 MiB, prefill **247.90 t/s** on a 4 877-token
    prompt, decode **19.67**. The rate follows the prompt length more than the batch: a 28 310-token
    prompt at `ubatch 512` gave **182.57 t/s** in the same hour, and a 10 106-token one at `ubatch 128`
    with 18 blocks on the second card gave **178.95**.
  - The reserve graph is `min(n_ctx, n_ubatch)` tokens (`llama_context` ctor,
    `src/llama-context.cpp:812`), so KV follows `n_ctx` (the sum of the slots) and the reserve
    follows the batch: `parallel` is not a memory lever, and neither is the context once the batch is
    the smaller term.
  - Per token the model reads ~3.05 GiB of expert weights (8 of 128 experts, 24 blocks). 28 310 tokens
    = 86 TB. 182.57 t/s over two cards is **555 GB/s per card** of a 1 330 GB/s peak, and the
    247.9 t/s is 755 GB/s: the single stream sits at 44-64% of one card's peak, so the bytes per token
    are the wall and the placement has little left.
  - Applied after that: `ctx-size 262144` (KV 156 + 141 MiB, measured, per card) and `no-host = true`,
    then `ubatch-size 768` **failed at 22:59:30**: the reserve asked **19 832 MiB** on ROCm0 (not the
    ~11.2 GiB predicted from the 512 ratio), `cudaMalloc failed: out of memory`,
    `failed to allocate compute pp buffers`. The reserve is not linear in the batch
    (128 = 2 314, 512 = 7 472, 768 = 19 832).
  - Then `ubatch-size 256` with the override **removed** failed too (23:14:06), and this is the useful
    lesson: with `split-mode layer` and no override **all 25 581 MiB of weights land on ROCm0**
    (`load_tensors: ROCm0 25 581.33, ROCm1 469.33`), KV 2 287 MiB, so only 4 756 MiB of 32 624 stay
    free and the reserve cannot be allocated (6 984 MiB without pipeline parallelism, 19 290 with it,
    which is enabled when no tensor override is set). The override is a **capacity requirement** for
    this model, not an optimization: it must leave the first card room for the reserve.
  - Shape applied for the next start: **override blocks 0..17 on ROCm1** (`ROCm0 6 991.82, ROCm1
    19 058.84` measured at 23:04) plus **`ubatch-size 256`** (the only point under the reserve cliff),
    on top of `ctx-size 262144`, `parallel 2`, `no-host = true`, `load-on-startup = true` (the user's).
    Predicted ROCm0 6 992 model + 2 287 KV + 6 984 compute + 963 fragments = ~17.2 GiB of 32.6.
  - With `parallel 2` a second request starves the first: 457 tokens of prefill at 36 t/s and 483 at
    20.5 t/s while a 28k prompt held the batch. A single client stream wants `parallel 1`.
  - To try after: `flash-attn` (the engine advises it with `-sm layer` for large `n_pp`), the
    quantization (only Q8_0 is on disk, 4.25 bpw, already below Q4_K_M's ~5 bpw at `n_embd` 2304, so
    Q3_K_M ~20.5 GiB is ~2.6 GiB/token and ~+23%, a ~13 GiB class ~1.6 GiB/token and ~+100%), and
    prefix caching as the answer for 20k prompts: the server already reuses them
    (`cached n_tokens = 10106, memory_seq_rm [10106, end)`), so the 2-minute prefill is paid once per
    prefix, not per request. Pipeline parallelism is not a lever here: with the loop on one card there
    is no second stage.
- Resolution 2026-11-30: the bottleneck was the SPLIT, not the kernels. The IQ4_NL on ONE card
  (`device = ROCm0`, no override, `ubatch 384`) ran a 12 743-token prompt at 792-1013 t/s (3.4-4.4x
  the two-card 186-234), `splits` 595 -> 2, reserve 9 664 MiB. The earlier "one node per expert, no
  fused MUL_MAT_ID" reading was wrong: `build_moe_ffn` calls `ggml_mul_mat_id`
  (`src/llama-graph.cpp:1935`) and `flash_attn` was already enabled ("required for quantized V
  cache"). `ubatch 512` OOMs on one card (12 885 MiB asked, 00:16); 384 fits with ~2 GiB headroom.
  Q8_0 cannot take the single-card shape (25 581 weights + 9 664 + 4 607 KV > 32 624), so its
  two-card entry stays ~200 t/s. The starvation line above repeated at 00:17:40 (concurrent slot at
  8.24 t/s decode while the 12.7k prompt held the batch). The merged skill notes supersede the
  dispatch-bound paragraph there.
- IK2, the estimator: the full-GPU memory estimate the manager checks before applying a profile models
  a layer split over `n_layer_all + 1` positions (`crates/app/src/gpu_split.rs`), which is not what
  llama.cpp does for a looped architecture, so the manager accepted this entry as fitting. Read the
  `*.loop.*` keys with the model info (`ModelInfoAs`), account for the loop in the split, and name it
  in the check's reason.

Done when: inkling starts and answers a completion on the two cards with its campaign in `bench.db`,
and the estimate refuses a looped entry whose real split does not fit, pinned by a test.


## Waiting for the user

- **ROCm host memory as GTT, confirmed under load on Strata 2026-11-24** (found by the strata-framework agent, 2026-11-24; the user
  asked it to be shared and carried into the product, marked under test until confirmed under load).
  On a discrete AMD GPU, ROCm's "paged" host memory (hipHostMalloc, the system memory pool) is an
  anonymous shared mapping registered as a KFD userptr (`HSA_USERPTR_FOR_PAGED_MEM`, on by default) or
  as SVM (`HSA_SVM_FOR_PAGED_MEM`, on by default): both sit on the kernel LRU, so compaction and
  reclaim move or swap it, and each move evicts all the process's GPU queues (bpftrace stack: kcompactd
  or kswapd -> mmu_notifier -> amdgpu_hmm_invalidate_hsa -> amdgpu_amdkfd_evict_userptr ->
  kfd_process_evict_queues). Read in libhsakmt `fmm.c` `fmm_allocate_host_gpu` (ROCm/rocm-systems,
  `projects/rocr-runtime/libhsakmt/src/fmm.c`, commit b0c0561). With both set to `0` it takes the
  `KFD_IOC_ALLOC_MEM_FLAGS_GTT` path, driver-owned memory that reclaim and compaction leave alone.
  Measured on Strata (2x R9700 gfx1201, Linux 7.0.0-44, TheRock 10.2.0): queue suspensions of 1 s to
  48 s and engine restarts before; after setting both to 0 (19:50), the engine's `/dev/zero` rw-s
  mappings went from ~2.6 GB to 0 and GTT rose by ~2.7 GB, 0 evictions since the restart. Not yet
  confirmed under a Playwright run or a build, nor its decode speed. Cost: that memory is no longer
  swappable and GTT is capped near half the RAM, so a large pinned host allocation can fail where it
  used to succeed. For the product: llama-server's ROCm instances could carry both variables in their
  environment (HIP backend only); first check a running instance's `/proc/<pid>/smaps` for large
  `/dev/zero (deleted)` rw-s mappings and `/sys/class/kfd/kfd/proc/<pid>/stats_*/evicted_ms`. Waiting
  for the Strata result under load. Confirmed under load (strata-framework agent, 2026-11-24 20:41-21:33,
  through two of our Playwright runs and a cargo build, with STRATA_RESIDENT_PIN=1 beside both
  variables): 0 KFD queue evictions (evicted_ms 0 on every GPU, no kfd_process_evict_queues in
  bpftrace), against up to 13 episodes of up to 48 s in 50 min under the same load earlier; host
  memory as GTT (17.3 GB on GPU 1, RssShmem 0); speed not yet compared on a quiet machine. Both must be
  0: USERPTR=0 alone falls back to SVM, which evicts the same way. Seen live on our llama-server too
  (strata-framework agent, 2026-11-24 22:00, `default` started without the variables): its paged host
  memory is SVM (bpftrace: svm_range_cpu_invalidate_pagetables -> kfd_process_evict_queues), and its
  queues were suspended ~6 s per KFD node within 3 minutes of start, mostly while Strata allocated its
  GTT. The user confirmed the finding (2026-11-24), for every instance
  whatever its backend: the architect places
  it (the instance unit's environment or `launch.rs`), then a test-first slice (GT1, built 2026-11-24, deployed 2026-11-25 01:27; checked live on llama.cpp@default after its restart: both variables in the router and the embedder, no `/dev/zero` SVM mapping, evicted_ms 18 ms per GPU from one eviction at load and none in the next 45 min under traffic, against about 45 s per GPU in 3.5 h before; strata-framework agent's trace; by 03:34 two compaction episodes had added about 1.2 s per GPU through an SVM range the process still registers (which allocation is unknown): a large cut, not zero; tracing it is open). GT4, the residual cause (2026-11-25, the strata-framework agent's read-only traces with the user's go):
  memory a process registers or pins goes through the SVM API whatever the two variables say (libhsakmt
  fmm.c, hsaKmtRegisterMemoryWithFlags). A 15-minute trace saw no SVM registration during requests; a
  trace across a restart saw the serving embedder register 722 MiB in 406 sets within one second of its
  load, no USERPTR: ROCclr pinning the mmapped weights during upload (inferred from timing and sizes; the
  stacks stop in libhsa-runtime64, built without frame pointers). Lever tried at 09:30: `load-mode = none`
  written by hand into the embedder's section (models.ini and models@default.ini, backup in
  /var/tmp/gt4-backup-0856): 5 sets, 147 MiB at load (the runtime's own, every llama-server registers
  them), and 0/0/0 ms of evictions after 3 h, through an hour of builds, Vitest and browsers (IO pressure
  up to 88%), against ~1.5 s per GPU in the first hour with mmap. ggml's own hipHostRegister calls (off by
  default, or per call) are not involved; `GPU_PINNED_MIN_XFER_SIZE` was not needed. Decided (user,
  2026-11-25): a default on ROCm plus a guide, GT5 (ARCHITECTURE.md "ROCm instances load models with
  `load-mode = none`"): GT5a (built 2026-11-25) the manager's render gives a ROCm instance's `models@<id>.ini` `[*] load-mode
  = none` when the pool's `[*]` sets none (an explicit value wins; Linux only); GT5b (built 2026-11-25) a hint on the unset
  field (designer first); GT5c the R9700 guide (written 2026-11-25).
  **RS, instance readiness** (the owner, relayed by the strata-framework agent, 2026-11-25: Strata's
  system unit orders After=llama.cpp@default): ARCHITECTURE.md "An instance is started once its router
  answers", as decided by the user the same day: `Type=exec` kept,
  `ExecStartPost=pai-manager wait-ready %i` polls the router's `GET /health` every 2 s; started on 200,
  the start fails after 10 min (`TimeoutStartSec=11min`); the llama.cpp packages gain `Breaks:`/
  `Conflicts:` on a framework core older than `wait-ready`. Slices RS1 `wait-ready` (pai-manager; built 2026-11-25: it asks nothing until the main
  process is `llama-server`, then polls that launch's `--host` and `--port`, the default port when unset), RS2 (built and installed 2026-11-25: the restart sat in start-post 4 s until the router answered; `llama.cpp.target` lists the instance)
  the unit and the package relations (a llama.cpp package build, install and restart: user's go given),
  RS3 the docs; RS2 also ships `llama.cpp.target` (ordering only, the instances `Before=` it, pulled in by
  a `multi-user.target.wants` link the package ships; requested the same day for Strata's `After=`); then
  tell the strata-framework agent the target's name.

- Step 1, taken by the coordinator on 2026-11-14, approved by the user on 2026-11-14:
  - Windows instance services are removed on every uninstall, repair and upgrade by
    `pai-manager uninstall-services` (a deferred custom action) and recreated by the new manager from
    the instances on disk; an instance that was running without boot start comes back stopped.
  - `%ProgramData%\private-ai\logs` and `models` are writable by `NT SERVICE\ALL SERVICES` (every
    service on the machine), simpler than per-instance entries set by the manager.
  - The MSI creates `%ProgramData%\private-ai\models`; making it pai-config's default ModelsDir on
    Windows is a follow-up (the virtual accounts cannot read the user's home).
  - The manager service restarts after a failure, as the Linux unit does.
- Step 3, taken by the coordinator on 2026-11-14, approved by the user on 2026-11-14: `pai` gets its own package,
  `private-ai-framework-cli`, on Linux and macOS, with no dependency on the configurator or the
  graphics libraries (a headless server installs only the command line); on Windows `pai.exe` is in
  the one MSI beside `pai-config.exe`, on the PATH. `pai-config` given a command prints one line
  naming `pai <args>` and exits 2.
  `-cli` requires `-llama` at its own version (pai runs llama-bench and llama-server and talks to
  the manager) and ships the benchmark method and `cli.toml`, which both programs read, so `-config`
  requires `-cli`: a desktop install gets `pai` too. The MSI's process stopper also stops a `pai`
  running from `bin\` (an interrupted sweep puts its key back at the next start).
- Step 10, taken by the coordinator on 2026-11-14, approved by the user on 2026-11-14: the bff listens on `127.0.0.1:8590` by
  default (on the LAN only as the administrator's choice, `[Bff] Listen`, since 2026-11-17); it has its own package `private-ai-framework-bff`
  (requires `-core` since step 11), runs as the static system user `private-ai-bff` on Linux (first `DynamicUser=yes`, replaced on 2026-11-14 after the real install: dbus-daemon drops a dynamic user at Hello) and as the virtual account
  `NT SERVICE\private-ai-bff` on Windows, enabled and started at install; macOS has none. Who is acting:
  decided (step 10). `cli.toml` moved to `-llama`, and with step 11 to `-core`, which every package requires (the
  manager and the bff print from it).
- Step 1: the real run of the Linux packages, after the Windows slices (user, 2026-11-14), together
  with the Windows build: `xtask build`, `package`, `install`, then the step's checks.
- Step 2: a Windows build of the renamed MSI and the installer test plan of `installer/AGENTS.md`,
  which also settles two points no test here can: `ProgramFiles64Folder` is set before `AppSearch`,
  and the `Type="directory"` search returns the trailing backslash the old-default comparison needs.
- Step 2: pai-config's Windows code (start at login with the old-entry migration and Task Manager's
  off state, single instance, the migration's Windows branch) is compiled by nobody here (W15): build
  it on Windows and run `cargo test -p pai-config startup -- --ignored` (registry round trips that
  put the starting state back).
- Steps 4 to 9: every benchmark run and every llama-server start on the GPUs needs the user's
  go-ahead (they hold the GPUs and may collide with other jobs).
- Steps 5 and 9 partly need the RTX 4070 SUPER back in the test machine.

## Later, not planned yet

- **Drop the password for the `pai` group on `configure` and `tune`** (user, 2026-12-13): the Linux
  polkit rule answers `auth_self_keep` to a member of `pai` for both actions, so a member must type their
  own password to change the config; over SSH, with no polkit agent to show the prompt, the call hangs or is
  refused (met live 2026-12-13: `pai key list`, the check polkitd attributed to the Wayland session and
  FAILED to authenticate). The user decided to drop the password from both actions, leaving group
  membership alone (`polkit.Result.YES`), so the `pai` CLI works headless without `sudo`. The web UI
  sign-in is unchanged: it checks the password through the manager's `Authenticate` and polkit is never
  asked for a principal (ARCHITECTURE.md "Acting for a signed-in user"). A trust-boundary change, so the
  architect records it first (it amends ARCHITECTURE.md "Who is an administrator"), then a test-first slice
  on `polkit_rules()` in `xtask/src/linux/system_files.rs`. For the architect: the trade-off is the lost
  password second factor for these two writes (`pai` is admin-gated and `pai-automation` already works this
  way), and the group `pai` also holds the `private-ai` service user, which must keep reaching no changing
  call.

- **The web UI on macOS** (user, 2026-11-29: the icon is for every OS, and what was the GUI is now the web UI): `pai-bff` ships on macOS as a launchd service beside a manager-less backend (pai runs llama-server itself there), with an app bundle "Private AI Framework" that runs `pai web`. Not in 2.99.1; the architect designs it after the release (the identity and the files the bff reads where no manager owns them).
- **A Docker image with every package and only the manager running** (user, 2026-11-22, kept pending):
  a container has no systemd or SCM, while the manager runs each instance as a systemd unit, so it needs
  an instance runner of its own (the manager spawning llama-server, as on macOS) or an init in the
  container; open as well: GPU passthrough (`/dev/kfd`, `/dev/dri`; the NVIDIA Container Toolkit), the
  `pai` administrators and polkit inside the container, models and config as volumes. Decide after
  step 15's install image.

- **TypeScript 7 for the web UI:** `fe/` stays on TypeScript 6.0.x (user, 2026-11-14) because
  typescript-eslint supports `>=4.8.4 <6.1.0` and TS 7.0 has no API for external tools (expected
  with 7.1: typescript-eslint issue #12518, Microsoft's TS 7.0 announcement). Move to 7 only when
  every tool of the `fe/` stack supports it (typescript-eslint first), checked in each tool's own
  docs.
- **CI leftovers from step 12** (both installer workflows green: Windows run 43654217880, macOS
  43645311957): `find_openssl` knows only `OpenSSL-Win64`, not the runner's `Program Files\OpenSSL`
  (the workflow puts it first on PATH); on macOS xtask builds with four dead-code warnings
  (`components.rs`: `OLD_BASE_NAME`, `LLAMA_CPP_REVISION`, `llama_cpp_version`, `llama_cpp_min`, used
  only by the Linux and Windows packaging); both workflows' header comments still cite "PLAN.md step 12".
- **macOS build stack, unverified:** `crates/app/build.rs` `emit_build_stack` reads the CMake
  cache under `build/windows` or `build/linux` only, so on a Mac the recorded SDK versions would come
  out empty (found by reading; nothing has run on a Mac, R3).
- **Adaptive MTP depth** (block 01, `draft-mtp-adaptive`, 84 KB, host side, built on
  upstream PR #27210): a decode lever for Coder390, where the guide records acceptance
  moving between 0.49 and 0.65 across tasks and decode with it by 20-30 %. Their figure:
  +13.6 % overall on the 27B Q8_0 with `ngram-mod` combined. Not in v0.7.0; portable in
  principle (no kernel code). Parked on 2026-10-21 as too invasive for its expected gain
  (84 KB of speculative-decoding plumbing to re-cut at every tag bump); revisit if upstream
  merges #27210 or something like it, when the measurement becomes a sweep at 43.7k and
  115k, both temperatures, rather than a port.

- **RCCL against the internal AllReduce** (block 12): RCCL cannot run while the x4 card's slot has
  no AtomicOps. With both cards on CPU slots, `GGML_CUDA_ALLREDUCE` compares `internal` and `nccl`
  with no rebuild; upstream's init tries NCCL first, so keep `internal` set until that is measured.
  Our presets keep every expert in VRAM, the shape where RCCL loses; it matters only if a preset
  moves experts to host memory.
- **Watch items**: the upstream PRs listed in [candidates.md](patches/llama.cpp/candidates.md),
  "Watch items", need action only if their symptom appears.
