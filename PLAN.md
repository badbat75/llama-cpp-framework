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
7. **Docs are true.** README, the `AGENTS.md` files, `docs/` and the skills that name what the step
   changed match what now exists. Facts have a source, and guesses are marked as guesses.
8. **Plan and history.** The step is removed from this file, in the commit with the work, whose message
   says what was closed and how it was checked.

## Where things stand

**The web UI's MVP** (agreed with the user, 2026-11-15, and met: sign in as a member of `pai`, see and run the
instances, edit the server file, switch and edit the model profiles) is built on the bff and the fe and deployed on
this machine after every slice since; the web UI's work goes on with the slices of step 10. Every full run of the web
UI suite names its reds until it is caught and fixed (one unnamed red remained in 10 runs on 2026-11-25).

Release 2.4.0 bundles llama.cpp v1.0.0 with patches `0001`, `0005` and `0006`; `0002`, `0003` and `0004`
were dropped at v0.9.0 and performance dropped with them (step 4). The test machine has two R9700 (one in
an x4 slot with no AtomicOps); the RTX 4070 SUPER is out of it, so the mixed-pair measurements wait for it.
No run in bench.db is on v0.9.0 or later. What was checked among the out-of-tree candidates
(`overdoingism/llama-cpp-rdna-boosts`), and found superseded or not applicable, is in
[patches/llama.cpp/candidates.md](patches/llama.cpp/candidates.md): read it before reopening one.

## Next steps

### 35. Download defects the user met on 2026-12-17

- DL1 done: under the manager (Linux) `pai model-profile download` starts the manager's download job, so the files are
  fetched as `private-ai` and the job writes the `model-origins.ini` row. Open from DL1: under the manager
  `--instance-profile` adds the model to the entry with no fit placement (the fit needs the local download result; the
  estimate is wrong on this node anyway, below); DL2 built 2026-12-18 (an unwritable staging folder now fails naming it), its two
  optional pins added. Swift-Qwen4-35B-A3B-Q8_K_XL's origin row was added by hand (coordinator, 2026-12-17, commit taken
  from the Hub's `main`).
- The catalogs (user, 2026-12-18) are built: CA1 to CA3 and LA1 to LA5 (see the commits; brief 116), the llama.cpp
  +pai4 package installed on this node (user's go-ahead, 2026-12-18). Left: Strata's `catalog` field in `strata scan
  --output json`, asked of its agent (2026-12-18); until it ships the notice stays generic. The designer's advice
  (brief 116 review), taken: the unknown-architecture warning also where the model is started, a muted line on the
  configuration page's model row and on the Model profiles list (text, not colour alone), a later slice with its
  brief. Dropped: the Found list behind a disclosure for a build outside the catalog (a preference that reopens
  CL116.9).

### 41. NemoChonk text-only on the two R9700s: the placement in the R9700 guide (user, 2026-12-20)

Since 2026-12-20 the node's `GeneralLLM` instance serves NemoChonk-Nano-95B-A7B text-only, the user's decision after a measured trial
("tieni questa configurazione", "usa none"): no `mmproj` in the model profile, the experts of blk 36 and 37 back on ROCm1 (18, 19 and
20 stay on CPU), `ubatch-size = 512`, `load-mode = none`. What brought it there: a slow prefill, its cause found with `perf` on the
live instance (optimize-preset section 4, "First look"): the CPU expert layers, with the projector holding two layers' worth of VRAM
on ROCm1; the `sched_graph_realloc: graph reallocation` lines of the journal (they cost nothing) were what the user saw. Ad-hoc
`/completion` probes of 9503 tokens with `cache_prompt: false`, not a bench.db campaign: prefill 528 to 833 tok/s, the first request
after a restart 28.6 s to 19.6 s, decode not compared in a controlled way. The costs: no vision for this model, 0.95 GiB free on
GPU0, 7 GiB more resident RAM.
- Done when: a `pai bench run` campaign (the GPUs: the user's go-ahead) is in `benchmarks/bench.db` and confirms or corrects the
  numbers; `docs/amd_ai_pro_r9700.md` gains the model's section with the placement, its costs and the mmap alternative, read as one
  review by the `docs` agent; the fit-config and optimize-preset skills point to that section instead of their 2026-12-20 notes.
- Q4 trial (user, 2026-12-21): download a text-only Q4 GGUF separately, leaving `GeneralLLM` unchanged.
  At the agreed context and slot count, fit it across both R9700s with no experts on the CPU and at least
  500 MiB free per card after a long prefill. With the user's go-ahead for GPU runs, compare prefill and decode
  against the current preset before deciding whether to switch.
- Live state after the switch (2026-12-21, the user's decisions of that morning: Q4 in production, Q8 and the
  trial removed): the entry `[8af019de/17bb7add]` runs model profile `[9c380961]` with `spec-type =
  ngram-map-k4v,draft-mtp` (`spec-ngram-map-k4v-size-m = 32`), draft KV f16, `ubatch-size = 192`,
  `batch-size = 256`, `tensor-split = 22,19`, draft on ROCm1. `ctx-size = 458752` with
  `kv-unified-per-slot = 229376` (user, "preferisco ridurre il contesto di quel tanto che basta"): the
  smallest of the two steps tried that keeps pipeline parallelism enabled at load; at 524288 the pipeline
  reserve (1528 MiB on ROCm1, held a second time while ggml re-reserves for the speculative graphs) fails and
  llama.cpp retries serial. Ad-hoc probes, not a campaign: prefill 1376.6 t/s with the pipeline against
  1442.4 with the 524288 serial fallback (the pipeline costs 4.5% here, as it did at ubatch 128); decode 304
  t/s on a code rewrite at 94 to 98% draft acceptance with the n-gram stage, 65.8 on prose (MTP alone); decode
  of the second slot during a 7270-token prefill 8.4 t/s at batch 256 against ~4 at 2048. The campaign, the
  guide section and the skill pointers above absorb these numbers when they run.

### 26. The model profile delete, what is left (user, 2026-12-15; CM9 built on Linux 2026-12-17)

CM9 is built on Linux: under the manager `pai model-profile delete --delete-files` calls DeleteModelProfileWithFiles
and the manager alone judges a shared file; its refusal names the file and the other profiles (`[path, profiles]`).
Open: (1) Windows: the manager answers `not-on-this-os`, so the command refuses there (with the Windows file delete,
planned with the download job). (2) and (3) done by brief 112 (SA112.13-16: the refusal carries one value per profile
and the web lists them); decided to keep: two profiles of the same name show as one holder (`linked_files::users`
dedups by name) and only the first shared asked file is named. Done when (1) is built and pinned.

### 31. Shadows, what is left (user, 2026-12-15)

Built and deployed (step 31 commit): every instance profile entry is a Shadow of a model profile. Left:
- The UX check's Shadow states and the stub's default name are exercised only by the UX run. No UX state holds
  the names unread on a configuration page (only `profiles-names-failed`, on the server profiles list).
- Overnight choices for the user to review (2026-12-16): listed in the step 31 commit message.

### 33. The instance page and the configurations table (user, 2026-12-16)

Brief `fe/briefs/90-instance-page-and-configurations.md`, three slices in order:
- Done (2026-12-18): 90f (brief 114), the 90.12 fold pair, the Used by table's margin and width, and the pool read
  once per model page. The 90.29 probe compares the several-profile boxes (2026-12-18).
- Known gap (reviewer, 90c, 2026-12-16): the stand-in's "current profile" refs (`serverNow` in
  InstanceProfilePage.tsx ServerSection, `runsNow` in InstanceProfileSection.tsx) are written in `useEffect`; a
  switch's 2xx landing between a commit and its passive flush would record the old profile. Narrow and not
  reproducible in jsdom; `useLayoutEffect` would close it. Take it with a test that can drive the window, or
  leave it.
- 90d and 90e done by brief 114 (2026-12-18).
Later (designer, not planned yet): 90.22-90.25 (the server profile and count beside the select, section
order, "Show log" on the state line, the "Save address" button under its controls).
Later (designer, brief 89 review): at 320 px each instance profiles list row is three lines (name, server,
count): the server and the count could share one line above about 360 px; "No instance" in Used by wraps
with room to spare (check R5 before any `nowrap`).
Later (designer, brief 90b review): when a configuration is named like its model, the Model cell repeats the
name (muted or drop the folded line, only if users find it confusing); a fixed Model column width so long
names keep to two lines at 700-1024 px; keep the Placement line's last two parts together at 320 px.
Done when: the three slices pass the Definition of Done and the designer's review against the brief.

### 32. Engine-neutral model profiles (user, 2026-12-15)

The model's own settings in a model profile (sampling, chat template, speculation; not the hardware keys, which
live in the Shadows of step 31) are written with neutral names, not as one engine's flags, and each engine's render
translates them into its own (llama-server's flags today). It pays off when a second engine is packaged (step 11
decoupled the packages, `pai_core::versions::installed` already lists engines). The Shadow is the model's form for
one engine (user, 2026-12-15): its instance profile lives in that engine's config directory, its hardware keys are
in that engine's terms, and that engine's render joins it with the neutral profile. After step 31; the architect designs
it first: the neutral vocabulary, the mapping per engine, what happens to a key one engine lacks, and the migration of
today's `models.ini`.

- The user's rulings (2026-12-18, on the architect's first design): ONE model profile serves both engines (a
  neutral record plus a section per engine, the architect's option B, not two pools with shared names); the neutral
  spelling `temperature`, `repetition-penalty`; a save naming `temp` or `repeat-penalty` is refused naming the new
  key; neutral names on macOS too (a translation step before llama-server starts there). The architect redesigns
  on B (ARCHITECTURE.md "Engine-neutral model profiles").
- Further rulings (2026-12-18): the record lives in `/etc/private-ai/model-profiles.ini`
  (`%ProgramData%\private-ai\config\` on Windows); the migration re-stamps `applied` where the render parses to
  the same keys and values; a prepare onto a profile that already has a Strata form is refused; the migration never
  merges two profiles ("merge the profile outside the code, do not create procedure"): a name clash renames the later
  record `<name>_cp01`, and the Swift pair (llama.cpp `7453ad0c`, Strata `5e1a6831`) is merged ONCE BY HAND on this
  node by the coordinator after the migration is deployed, with Strata's sampling, following the design's point 11
  (backups first, manager stopped, rollback by putting the copies back).
- Clarified (user, 2026-12-22): one profile serves both engines where both can run the model, a GGUF; some models only
  one engine can serve, a `.strata` file for one, and their profile has the Strata form alone. The design holds this
  already (a form per engine, either may be missing): such a profile is listed by the Strata pickers only, its page has
  no llama.cpp part and offers no way to add one, and a `.strata` beside a GGUF of the same model stays its own
  profile. NB8b and NB8c pin the Strata-only page.
- Slices, in order (the design's): NB1 pai-core vocabulary, split and view (done, see the commit; untested: a `[*]` line's inline comment through the view); NB2 the render through the view
  (`same_preset`, done, see the commit: stricter than llama-server's reader, which keeps a repeated key's last value
  and resets a repeated section; untested through the golden pool: a comment line, a repeated key like `lora`); NB3 the readers through the view (done, see the commit; the bff and `pai` still read the raw models.ini, switched in NB7
  and NB9); NB4 the start-time migration with the re-stamp (done, switched off; coordinator, 2026-12-18: built
  behind one constant, off until NB9, since the bff and `pai` read the raw models.ini until then and a migrated node
  would hide names and sampling in the web UI); NB5 the writers
  and PROTOCOL 27 (done; crates/README.md does not list UpdateModelProfile(As) and RemoveModelProfileForm(As)
  yet, nor the pipe's `[[key, value], ...]` pairs: the docs pass at the step's close; coordinator, 2026-12-18: the save verb is `UpdateModelProfile(As)`, since `SetModelProfile`
  is a retired verb an old client may still send; the delete-form refusal is `model-profile-assigned`; the
  architect renames it in ARCHITECTURE.md ~8223 and ~8313); NB6 the prepare adds a form, `ModelInfo` takes an engine (done: an additive `ModelInfoOf(As)`, `ModelInfo` kept; on a
  tree with no record the prepare names its new Strata profile after the source's served name; the web UI text of
  `api-strata-form-exists` comes with NB8); NB7 the bff document and routes (done: the document, its save split per form with a re-check between the calls and `saved` on every partial failure, the form removal, model info per engine; the in-place section edit in the manager); NB8 the
  web UI (brief 121): NB8a the list and the Add picker (done 2026-12-22; the designer's advice, not built: the engine
  line under the name at 320 px in the tags line's small size, a narrower Engines column at 1280 px), NB8b the page and
  its save (MP121.6 to .11 and .18 to .23, done 2026-12-22; the designer's advice, not built: with a llama.cpp form
  alone show that engine's default instead of "each engine's default", the no-engine notice links to the Model profiles
  list, `--space-3` between the Origin row and "On this page" at 320 px, Reasoning effort's default text inline as on the
  rows above it), NB8c the engine actions and the retired routes (MP121.12 to .17, done 2026-12-22); NB9 in five slices (ARCHITECTURE.md, the slices of "Engine-neutral model profiles", 2026-12-22):
  NB9a the manager on a migrated tree (done 2026-12-22), NB9b the start around the migration (done 2026-12-22), NB9c `pai` under the manager (done 2026-12-22), NB9e the gate on, with the skills (built 2026-12-22; left: the Windows CI run and the deploy check), NB9d macOS (built 2026-12-22; left: the macOS CI run);
  before NB9e's deploy the installed debs are copied out of `dist/` and no sweep, bench or hand edit of the pools runs; then the deploy check (every `models@<id>.ini` `same_preset`
  before and after, `run@<id>.json` byte for byte, no "restart pending") and the hand merge.
  Then the docs pass: api-contract.md (rows ~94-95, sections ~591-772 and 924, the "proposed" header of NB7, ~1157,
  ~1374) and ARCHITECTURE.md (~613, ~6188) and `docs/architecture/system.html:258` still name the retired
  `GET`/`PUT /api/profiles/model/{id}`; the contract says a form the profile lacks is refused before any manager call,
  while the code answers a stale revision first (the code stays); the two `#/profiles/model` rows of the bff README's web
  UI table describe the page before NB8; crates/README.md lacks the new manager verbs; the doc comment on `create` in
  `model_profiles.rs` names `enabled: true`. Designer's advice on the removal, not built: the verb "Remove from Strata"
  instead of "Remove", the prepare card's two last lines joined into one.
- Done when: the design is accepted and built, today's profiles migrate with the same llama-server flags.
- Then a release (user, 2026-12-22: "at the end of step 32, let us make a release"), with the `release` skill, `xtask test` first.
  Only what works goes in it (user, 2026-12-22): Strata 0.2.38, the user's choice, once the manager starts it in the R9700
  path's exact mode (`STRATA_R9700_Q4_EXACT=1`); without it 0.2.37 and 0.2.38 hang on long prompts. Its packages are made
  with xz (d648ad0d), since GitHub's limit is 2,147,483,648 bytes per asset; a file still over it stays out and the notes say so.
- After the release (user, 2026-12-22, for the night, in place of the stop after step 32): go on with steps 35, 26, 31, 33,
  41, 13e, 13f, 19 and 1, in this order, the coordinator taking the decisions and listing them for the user in the morning.
  Steps 38 and 39 stay on hold; every other step waits for the user.

### 39. The gateway page's synopsis (user, 2026-12-18; after step 32, the user's order; on hold: the user, 2026-12-18, "stop at steps 39 and 38, try to close everything else")

Settings > Gateway shows a synopsis, near real-time (user, 2026-12-18): each path the gateway offers (its routes, e.g. `/v1`), the models available
on that path, and which instance serves each model (engine, instance name or `<engine> :<port>`, state). Designer
brief first; the architect only if the gateway exposes no read of its routing table the bff can use.

- Done when: the page shows the live table, the UX check passes, and a model whose instance is down shows as such.
- Built: GS111g1, g2, b1, GS111a and GS111b (the section, read every 5 s while live). Left: GS111.21 checked on
  the node (stop an instance, time the model's change); then the designers' advice, decided by the coordinator
  (2026-12-18): a Restart button on an instance line whose model it does not offer yet; the endpoints relative to the
  path heading in small muted text; the "Served by" line dropped for an accessible list name; the empty state's link
  with a verb; 24 px above each path heading; the stale line's time with seconds when it is today, as the Updated
  line (StaleLine is shared: its own brief); the stale state cleared when the Live switch turns on; the Updated line
  shared with NodePage's (one component); focus kept unique across two paths sharing a model and instance.

### 13e. Default TCP ports, what is left (user, 2026-12-03)

Built 2026-12-03 (ARCHITECTURE.md "Default TCP ports"; the record is `git log`): the gateway 23600, the web UI 23601 on a first install,
the engines' one range `[Node] EnginePorts` 23620 to 23699. This node's instances' ports are re-keyed into that range (done 2026-12-12, verified 2026-12-13 in `instances.ini`: the embedder 39740683 on 23621, running; the stopped `e3c2f44b`'s record on 23620; the web UI on 23601; the gateway on 8581, `Bind = all`, the node's keyless LAN config, not the 23600 default). Left, brief 54's design advice for a later polish (preferences): the clash value broken after `/`, `-`, `_` and `=` (a `<wbr>` in `ElsewhereValue`, `overflow-wrap: anywhere` kept as the fallback) instead of mid-word, and the model page's Browse beside its combobox from 1024 px

### 13f. A Settings menu for PAI's own components (user, 2026-12-04)

The Settings menu (Network, System, Gateway) and every slice listed here before 2026-12-15 are built; the record is `git log` and ARCHITECTURE.md (13f, "Bind addresses as a choice, and a dynamic port", "DV", "BLs", "LV", "No key, no header", "Waiting for a place", "NS5 as designed on what NS4 built", "NS6 as designed on what NS4, NS5 and CM built", "Live GPU memory on the node page", "An instance serves only its own model profiles"). What binds the open work:

- User rulings (2026-12-04 to 2026-12-11): a change to the web UI's own address asks for confirmation naming the new address, restarts the web service and shows a link; saving a different address or port of a running instance asks first and, at OK, saves and restarts it (a stopped one just saves); a gateway key may be created off loopback with a note that the key crosses the network in clear, no last-used column; the Settings menu's Gateway entry is hidden while the node has no gateway and shown on a failed read; the node's models folder is saved only where the manager can probe it as `private-ai`, refused on Windows for now (`manager.ini` by hand); the user zooms with Ctrl +, so text-only-zoom advice is not planned; the memory reads used of total; Start and Restart answer at once and the state follows from the unit.
- Moving the real web UI on this node, the live checks that restart instances (DV1's embedder restart, BLs1's start of `e3c2f44b` while Strata holds :8580) and any model load need the user's go-ahead.
- Accepted limit: a page opened through an SSH tunnel on 127.0.0.1 with the gateway on the wildcard shows a 127.0.0.1 URL the tunnel does not forward.

Open work, by area (each small; take them as one slice per area, a designer brief first where the user sees it):

- **NS6w** (user, 2026-12-11): save the models folder on Windows. The architect designs the access check per instance account (each instance its own `NT SERVICE\llama.cpp_<id>`, the manager LocalSystem, so no single account to probe as) and a write into a folder those accounts may modify without a planted junction redirecting a SYSTEM write or delete; then the manager, the bff's `readOnly` dropped, the field shown on Windows, checked in Windows CI. Then **NS8** (not designed in this file).
- **Brief 65 section 7**: 7.1 the profiles a models-folder change strands, 7.2 a link from the busy alert to the Download panel.
- **BL leftovers**: BL4d (one connection cap shared by every socket of a set, the bff's interface read and binds off its single-thread runtime with `spawn_blocking`, one log line per address that keeps failing to open, one derivation of the gateway's address list, the bff's and the gateway's twin serve-set code moved into pai-core, a test seam pinning that a gateway socket ending on its own fails the service, the gateway awaiting the sockets a follow closed, tests for the gateway's empty set and the empty-and-back lines and closing a gone address); BL3d is Windows only, type-checked, a Stop during the up-to-30 s wait is refused (worth a line in the docs), checked only on a real machine (`installer/TEST-PLAN.md`); BLs6 Windows with BL3d; BL7 `bindMoved` (optional, later); BL5's unpinned rows (the instance answer's read-back `bind` and `port`, a mixed settings body, `GET /api/node/interfaces` when the manager fails, `pai node interfaces`'s output, the pai-app passthroughs) and `pai node set --bind` printing the restart notice only on a change; 66b's advice (each address line at most `--space-1` under its name, rows `--space-2` apart, the save verb named by its section); fe/briefs/66-bind-choice.md ~331 and ~406 still describe the retired `instance-bind-saved-restarting` line (the designer's to update); BL6p: a Start or Restart refused right after a Dynamic move, before the list re-read, names the old port in its alert (`InstancePage.tsx` `run()`'s `shownName`); BL6n's designer review at the next UX check run.
- **66d and 66g** (designer's reviews of 66b and 66c): the checkbox's centre within 1 px of its name's centre on a one-line row of `.check-list.devices-rows` (3.2 px high today, `align-items: flex-start`, a rule shared with the GPU list: measure both); the moved panel's command keeping each `--flag value` pair unbroken; the Gateway page's Address sentence in the body font with only the values monospace; optional, a shorter move question when a Notice follows. 66g: Save `aria-disabled` while the Address section is clean or saving; from 720 px Save, its status and the confirm group start at the control column's left edge (+-1 px); once the head's restart has answered, the section's "it restarts" line ends (56 RO.14); the UX check's 66c states (the stub's instance rows with `bind`, `dynamicPort`, `urls`, a `bind=` knob and an `addrput=` knob; states instance-bind, -pending, -restart-ask at 320 px and 200 % text, -legacy, -read-failed, -no-free-port, overview-bind); the flaky 66a BC.3 test awaiting its description; 66e's leftovers: a test of the gateway's network failure, the `index.css` comment saying higher specificity, `scroll-margin-block` on `.section-save` so Firefox at 320 px keeps the focus ring in view; 66a's: a `bind-interface-unknown` refusal marks the ticked box its `args[0]` names, with a test of two ticked boxes; Settings > Gateway's Address row reads "port N on <choice words>" (`bind-clash-value`), its network line following `bind`; the gateway's `settings-bind-legacy` Notice (brief 2.4, BW.7).
- **Devices (DV)**: DV1's live check; DV2c's leftover (the note at 1280 px, measure first); one nuance: the write-time startup count in `pai server set` counts the pool on every backend, macOS-specific only in consequence; the test helper `render_bound` copied into three test modules could be one shared helper or `render_instance` made `pub(crate)`.
- **Failed starts (BLs)**: BLs1's live check; BLs3's masking does not cover a password holding `/`, `?` or `#`, a JSON `"token":` or an `Authorization:` header; the tile's reason: the designer's optional question, drop the engine's "srv start:" prefix on the tile for slack (not asked).
- **Logs and metrics (LV, M)**: LV2g's test pinning the eviction's `>=` boundary through memory; M3b's byte-exact frame test at MAX_FRAME and a series name with a quote or backslash; LV5's suggestions (a per-user stream cap, validating the raw `id:`, the first frame's exact deadline); LV8a's test of a total just under 8 MiB passing; `tests/session.rs` `a_check_that_outlives_the_sign_in_timeout_is_unavailable` red once under load (wait for the call); M6Af (low): `ProbeLoading`'s `role="status"` should mount empty and be filled while the read runs (as `Skeleton.tsx` `LoadingText` could); the probe rows under their own heading, each GPU named once; M7b's `fe/ux/stub.py` keeps a `null = None` shim the test no longer needs; the node page's GPU "GiB free" is the probe's stale moment, which needs a PCI address on `/api/node/devices` rows (the architect's question, then the user's: show the live used figure beside it?); the drawn views in docs/architecture need the observer and the bff-to-observer arrows; ARCHITECTURE.md ~9765 still says the `log-*` keys are in `checks.rs` and the strings files, M5 names `bff/src/node.rs` for routes in `metrics.rs`, and ~10127 is stale for `metrics-unavailable` and `metrics-bad-range` (the architect's); LV7's advice: a border on the pills that are not current, space between log lines, the error message spaced like the toolbar, the charts of a row sharing a baseline, the log skeleton reserving the toolbar's height, the download alert under the toolbar; the 66 and 71 questions answered overnight 2026-12-12 with the recommended option are to be confirmed by the user.
- **Gateway (GQ, NK, GK, GL, SL)**: GQ2c's leftovers (an unreadable gateway.ini shows installed with no row and no reason, decide a reason; the decoder's other rejection branches and a gateway.ini with no unit unpinned); GQ1a's `first_byte_ms` counts from the request's start, the wait included, to note in the docs (GQ6); GK2c, the designer's polish of the keys card (below 45em `white-space: nowrap` on the created line's `time`, measured at 200 % text first; in the shown-once panel Copy a `.primary` text button with its icon and Done `.secondary`, both in one `.save-actions` row under the key, Copy first; the key boxed as a read-only value; a brief amendment first), possibly built, check; briefs 58 (lines 12, 65) and 60 (line 68) still say every client needs a key (the designer's, low); the gateway's client address on the node page's Gateway row when running (one small slice reading the address Settings > Gateway copies, after the bind work); GL2: make the poll's status sentence visually hidden but announced when the note says nearly the same (designer, a later polish); SL1's read-back test should move the clock between the draw and the click so it tells which answer reset the timer, and its "15 failed read-backs" message counts one too many; the designer's preferences for the stale line: draw the state word and dot `.inactive` while it shows, cap the instance page's Notice at the hints' reading width; the 15 s and the silent clear are the designer's defaults, open to the user.
- **Settings pages**: NS4c's leftovers (the focused Default box carries no `aria-invalid` while a refusal shows, the loopback note under the field describes the saved value after a refusal, the instance page's Address section Save has the same full-width layout); brief 56's (a Save bar taller than the viewport hides its top under the sticky position: drop sticky when taller; the Delete tip under a still pointer after the bar shrinks; the blank status area after the last restart; the names in the closing paragraph as links; the stale comment at `ServerForm.tsx` ~726; the edge where a late 2xx of an earlier run plus a failed later click ends an instance page line); brief 57's (the loopback note still shows while the confirm warns the typed address is open to the network: hide it while dirty or reword; copy buttons for the url and the command; the stub's 204 example); LO3 (a shared CopyValue with Copy for the moved link and command, joining the three copies of the copy logic: instance page address, Hugging Face code, gateway URL); LO1's advice (at 320 px fit Read again and Copy this page on one row); a light code surface for the Moved panel's command (low, preference); the Save button's jump when the note goes stays as built (the user to confirm); the state word alone on the row and the note hidden while dirty are the designer's defaults, open to the user.
- **Tests**: flaky NodeGateway64 "64 LO.1" (suspect a leaked SettingsGateway poll timer from another file; try `--no-isolate --maxWorkers=1` on the pair); about 40 `document.activeElement` checks right after a `findBy` of an error message (BindChoice*, Downloads48a, SaveAlertClean, ServerSave, SettingsGatewayLimits68, SettingsGatewayKeys61b and others) need a per-case look.
- **UX bugs, brief 76** (`fe/briefs/76-ux-bugs.md`): bug 1 the server profile pages scroll sideways at 320 px with 200 % text (the Bootstrap interface line printed without BindLine's break points); bug 2 Settings > Gateway's client URL and label sit off the Copy button's centre (two-line URL); bug 3 axe target-size on the Assets card's second source picker button at 320 px under the sticky Save bar is a UX-check exemption, no page change (user accepted).

Done when each category's keys are read and saved from its page, each save checked as `pai` checks it, and the web UI's own move ends on the new address.

**Bugs first (user, 2026-12-01):** the open defects come before any other step but 13f. What is left of them:

- RCCL off at boot (brief 47, built and deployed 2026-12-08: `NcclSocketIfname`, default `lo`, exported on Linux with `CudaAllreduce` nccl or unset; Qwen4's process carries `NCCL_SOCKET_IFNAME=lo` and loaded with RCCL): open only until a boot confirms it. Leftover, a preference: the Save bar's "Not saved: correct the marked fields." stays after no field is marked any more.
- Every instance listing every cached model (design: ARCHITECTURE.md "An instance serves only its own model profiles", CM1 to CM9): built and deployed (the Qwen4 cache adopted here 2026-12-08). Leftovers from the reviews, none blocking: `launch::instance_command`'s `[Node] ModelsDir` read now feeds only the overridden `LLAMA_CACHE` (dead code with tests pinning nothing, remove once the render's model paths are pinned); `Category` defined in both `pai_core::hf_download` and `pai_app::model_scan` (keep one by re-export) and three `linked_files` tests in both crates; CM3's (refuse a comma in a sidecar name, a request-field refusal text that does not say "placed path", drop the test-only `DownloadJob::staging_dir()`, the swap-after-check window stays until every root reader of a profile's model path opens without following links); CM3b's pre-flight check of the instance account before the section is deleted; CM5's residual (a child killed or a lost reply during the renames leaves the files placed and the pool on `hf-repo`, fixed by hand; later harden: a dangling blob whose target exists counts as placed; no test pins the Restart ordering; a Restart of the instance that serves the repository never adopts, a Stop then Start does); CM7's notes (a 504 start with a panel already shown focuses before the read finds a job, a late Cancel refusal clears a Discard's busy state, `DeleteFiles` readOf checks every field it reads, a second job that fails before any read leaves the first one shown done, the UX stub's finish counter resets on `__set`, a check state for a cancelled job); CM7e's (after a refused save scroll the picker's box into view before focusing the combobox, shorter `mmproj-download-dropped` and `draft-download-dropped` texts at most 4 lines at 1280 px, `--space-3` above the held-key notice, a geometry state that picks a drafter file, the changed bar ending at the status line's bottom when it holds text, `pickMark` gated on a blank model, the page's refusal branches for `hf-repo`, `hf-file` and `hf-repo-draft` that brief 49.8 made unreachable, `checks::WEB_MODEL_PROFILE_KEYS` still listing them); CM7g's (every save-refusal focus through `focusControl`'s Save-bar measure: a 422 on the n-gram setting still ends its error line under the bar at 320x568, and the rebase path's plain focus); CM8's `write_probe.rs` keeps only `probe_group_list`, a rename left for later; Windows refuses the job, the adoption and the file delete for now.
- The ROCm profiler attach: closed on Linux and bundled on Windows (2026-12-13, checked when the package is built against a real dist); left, a non-root ptrace over the instance account stays unverified.
- A download the instance cannot write (DW1 to DW7, user's choices 2026-12-06: the warning only, Windows not now, the package does not add `private-ai` to `pai`): built. Leftovers: DW3's (pin the probe called exactly once with two added sources, the refusal naming a folder other than the first, an entry add and a profile delete adding no source never probing; a new instance whose profile already carries a source is not probed, the architect decides); DW4b's (the boot refresh holds `writing` for every instance with a source, say so in its doc comment or probe outside the lock; a runtime instance delete keeps its warning row until the next refresh, no test pins the row drop); DW6b/c (an instance's `<engine> :<port>` name keeps a no-break space; the designer's optional further cut of the warning text for phones, the account first, waits for a slice that measures it at 320 px); DW7's (pin the warning's line after the row's, on its own line, with a reason present).
- `llama_params_fit is not implemented for SPLIT_MODE_TENSOR` is a warning, not a cause. The stop that hangs until SIGKILL (step 1, "A stop that hangs", designed in ARCHITECTURE.md "Amendment: a stop that ends after the save": `TimeoutStopSec` 250 s with `SuccessExitStatus=SIGKILL`, `save-slots` keeps only the save inside its 240 s budget; S2 built 2026-12-02 and ships in llama.cpp's package): the check is read in the journal of UL0's restart, which also installs that unit; user's choices: systemd's windows rather than a grace in `save-slots`, no `MemorySwapMax=0`.

### 19. A web UI defect the user met on 2026-12-04

19c (the Hugging Face repo's own projector and drafter pickers, K1 to K4 and F, DR and NG, brief 40, 42, 43, 74) and 19e-A (the Draft model picker lists only the drafters the manager recognises, user 2026-12-06: MTP, DFlash, DSpark, Eagle3, from the models folder by the `mtp-`/`dflash-`/`dspark-`/`eagle3-` name rule; a profile that already names a plain draft model keeps and shows it) are built; the record is `git log`. 19e-B was dropped 2026-12-09 (brief 49 took every Hugging Face choice off the page and the manager refuses `hf-repo-draft` on every write since CM4). Left:

- Review leftovers of the folder-only draft picker, unchecked whether they still apply: the list error named twice by the group's `aria-describedby` (gate it on `listEmpty`); the UX state `model-profile-repo-rebased` whose draft click is a no-op (click None); the designer's advice (a model file reached from another saved source starts empty, a kept plain draft whose spec-type names a drafter kind says so, shorter kept lines, drafter rows by base name, the Assets Drafter row in words, a "Drafter file" label on the draft's folder field).
- R: one real load on this node (the user's GPU go-ahead) of a profile whose projector and draft model are picked from the models folder (the Hugging Face repo picks went with brief 49, 2026-12-09). Done when the picks save, render into the launch and the instance loads.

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

Covers: R11. Started once the steps the coordinator can do alone were done (user, 2026-11-14). Built and
released work is in `git log` and the guides (`crates/bff/README.md`, `fe/DESIGN.md`, `fe/briefs/`); this
step keeps only what is open and the rulings that still bind it.

**Latest release: 2.99.5 on 2026-12-13** (tag `2.99.5` on 79b3bb00, Linux pre-release, sixteen packages;
Windows CI 49039381128 and macOS CI 49036809132 green). 2.99.1 to 2.99.4 are earlier Linux-only
pre-releases (Windows and macOS installers have run only in CI with a minimal engine).

**Left for 2.99.6:**

- CM7g's short Save-bar alert at 320 px when the refusal names a marked field.
- LM6, the node page's live GPU memory rows: open as brief 79 (`fe/briefs/79-node-gpu-memory.md`, NM.1 to
  NM.12).
- Also on the list and kept above this step (step 13f and step 19): LV7 part C (the log screen's Follow),
  the node page items, `mask_secrets`'s doc comment (an object or list value is masked only to its first
  separator), the 'Usage memory used' wording.
- GW5e's leftovers, the real Hugging Face check and the runs on real Windows and macOS machines (below).

**Rulings that bind the rest of the step**

- Every slice that changes what users see starts with a brief from the `designer` agent and ends with its
  review (user, 2026-11-14).
- A preset names its engine by the file that holds it, never by a key: llama-server refuses an unknown key
  in `--models-preset` (llama.cpp v1.0.0 `tools/server/server-models.cpp:415` leaves `ignore_unknown_keys`
  false; `common/preset.cpp:325` throws). The engine is chosen from a list of available engines the bff
  exposes (`GET /api/engines`, with 13c), and a check refuses a write naming one outside it (user,
  2026-11-14).
- The web UI uses React's own features for the UX (user, 2026-11-21: `useOptimistic`, `useTransition` and
  `useActionState`, `useDeferredValue`, `createPortal`), on every page; the designer records the patterns in
  `fe/DESIGN.md`.
- The Gateway menu line sits under the node where the gateway is installed (user, 2026-12-13, brief 78);
  the route `#/settings/gateway` stays until the hub of several nodes moves it to
  `#/nodes/<node>/gateway`.
- Model profile tags: routing by `"model": "tag:<t>"` and the tags in the client's model list come with the
  router (GW9; ARCHITECTURE.md "Tags on model profiles"); no tags on macOS yet.
- The bff and its web UI are Linux and Windows only; macOS has none (see "Later").

**What items 6 to 13a left open** (checked against the code on 2026-12-03)

- `client-not-authorized` could say how to join `pai`. Not planned: `PAM_RHOST`, zeroing the password.
- With step 9 (Windows): the bff's start error has no log file (reported only as an SCM start failure),
  instance services have no dependency on the manager, and `installer/msi-stop-processes.ps1` runs
  `pai control stop` with no `--instance`, which a node of several instances refuses, so it falls to its
  kill of pai (TEST-PLAN step 22 makes a server file by hand).
- 9d (the restore at an instance's start): its first run on Windows, and the 240 s and 300 s from a first
  measured save of a real conversation (the user's GPU window).
- Later: `Secure` and `__Host-` cookies with step 14's TLS; `GET /api/engines` with 13c.
- The user or Windows: SI3's call site and SI4 (Windows only); `WRITE_TIMEOUT` from a first real save; the
  bff's account reading `config\`; the network logon right.
- M5, the Hugging Face token: the real check needs the user's OAuth client id and one accepted gated
  repository; it also checks whether the old access token survives its refresh (the 2.99.3 leftover).
  Watch: the `33 E2.9 ... no Connect button` pin was seen red once, focus on the h1 at HfConnect33 1120,
  not reproduced.
- IP7b: the real-machine check, one short sweep on the GPUs, needs the user's go-ahead.
- Test flakes (red under load, green alone): pai-bff's `lv4_download_is_cut_at_5_mib_...`,
  `lv8a_download_with_frames_past_8_mib_...` and `m5b_history_of_over_8_mib_...` (load 39, 2026-12-22), `HfConnect33.test.tsx` 33 E2.4, pai-bff's session
  `ten_checks_in_flight_hold_the_address`, `ModelProfilePage.test.tsx` 2d.63 (title asserted before the
  effect writes it), `NodeNav.test.tsx` ~211 (a read count), `SignInOnly.test.tsx` S1a.10,
  `NamesPagesV2b.test.tsx` and `NamesPagesV2b2.test.tsx` 28 V2b.1, InstanceProfiles1 26.2, Instances17c
  17c.7a, InstanceProfiles5 26.13, ServerProfilePage2 17b.9, LogScreen71a LG.6, NamesStoreV2a 28 V2a.4 round 3
  (5 s timeout, focus on body; both 2026-12-17); fix test-side when a slice touches them.
- Nits left by built slices, none rechecked: on a CRLF `instances.ini` the appended section is LF;
  ReadAgain's `void onRead().finally` leaves a rejection unhandled if a read throws, and a read that ends
  after a navigation focuses the new page's h1; U17d's stale entry key of a same-address arrival and the
  cards' position kept; `onFolder` in ModelSource.tsx captures the first host and ArrowDown while loading
  lacks `preventDefault`; the address host check accepts `a..b`, `999.1.1.1` and unbalanced IPv6 brackets;
  the Ctrl+S hint says Ctrl on a Mac; `keep()` (collapsible cards) writes storage inside a setState updater
  and `CARD_OF` ids are plain strings that could drift from `CARD_IDS`; the designer's D4, WebKit draws
  every select 42 px (`height: var(--control-h)` in the global `select` rule); the GPU card at 1280 px
  (Move down drops under Move up, the "Free memory as of" line and Auto/Even sit in the label column);
  ServerForm.tsx's address refusal cases look dead and the address save maps no 409 `stale-revision` or
  400 `address-malformed`; `fe/src/test/bff.ts` comments name routes IP4f removed; `model-profile-bad-value`
  in `checks.rs` and `en_US.toml` may be dead, and `assignments_lint.rs` cuts a line at the first `//`; the
  CP2 and CP3 nits (the both-sources 422 test accepts any `field`; a `port` beside `from` is validated then
  ignored; the 422 key `instance-profile-bad-source` has no fe string; the copy choice stays checked if the
  pool empties; StartFrom.tsx duplicates the model profile form's radios; the `from` refusal reads "There is
  no server profile gone"); IP7e accepts `--host ""` and `server show` prints "-" on a refused read; IP7b's
  leftover-marker warning names no file or entry; the M7 notes (saves render over a mixed tree while a
  failed re-key's map is on disk; an enabled instance whose old unit is inactive at a boot is not started by
  the re-key; user drop-ins of old units are not moved); the stale doc comments at `service.rs` ~8660 and
  ~8878 and `devices.rs`:5 on the retired every-GPU memory rule; `windows/mod.rs`'s `build_config` name;
  clippy on aarch64-apple-darwin reporting dead code in `common/components.rs` and `util.rs`.

**13c. Strata as the second engine** (user, 2026-11-17; open, after the manager's instance slices): the
manager runs and configures a Strata instance beside the llama.cpp ones.

- **NM, the NemoChonk web UI** (user, 2026-12-20; the build, the core, the import side and the first start closed
  2026-12-21: v0.2.36.1, NM1-NM3 8aa649bc, the instance 609b1812 created by `pai strata import` from the official
  Ultra and Vision packs with the card's parameters; the user asked Swift stopped, the instance loaded Ultra +
  vision gpu in 15.2 s, answers and the gateway lists it; the kpack loader question is closed: the engine started
  and served with the manager's `ROCM_KPACK_PATH`; the two instances do not fit the two R9700's VRAM together:
  Swift held 33.4 of 34.2 GiB per card, leaving 1.32 GiB against the engine's 5.87 GiB plan, and with the GPUs
  free the engine printed its own `PLAN ... = 28.56 GiB of budget 28.93 GiB` (the listed components sum to
  26.29: the engine's total, not ours) and `READY: GPU used 29.58 GiB of 31.86 GiB (plan 28.56 GiB, delta
  1043 MiB); load 15.2s`, vision encoder 1.68 GiB on GPU, KV `plain allocation` (the Q8_0 then Q4_0
  auto-selections at 128K are the failed `vision cpu` attempt's log)): the web UI support of the nemochonk shape
  under SH2's rule (design in ARCHITECTURE.md "The shape engines", NM4: the key lists, the kv hint, the form rows,
  the UX check). Deferred: DMTP5 (`nemochonk_dmtp5` to `mtp`), `nemochonk_vision_ram_gib`, `--vision-mode auto`;
  scan and the fit estimate stay out. Done when: a nemochonk model profile and its Shadow edit in the web UI,
  refusing keys outside its shape.
- **NM6, NemoChonk's RAM for parked conversations** (user, 2026-12-21: "non possiamo usare la ram per gli esperti,
  ci serve per parcheggiare le conversazioni"; measured on the first start: the engine pinned 42.17 GiB of expert
  slabs in host RAM, because `strata serve` sizes `--ram-gib` from all free RAM at every start, and the conversation
  cache was off; Swift instead keeps `mmap-experts = true`, 7 slots and 16384 MiB): designed 2026-12-21
  (ARCHITECTURE.md "The shape engines", NM6 record): a new Shadow key `ram-gib` (whole GiB, `INT_NON_NEGATIVE`,
  default 0 always rendered) written into the run config's `user_args` as `["--ram-gib", "<n>"]`, the only place
  `strata serve` does not recompute, refused `strata-shape-key` on every other shape; the nemochonk render also
  writes `--conversation-cache-mib` then `--conversation-cache-slots` (the two Shadow keys, shape-judged) after
  `--kv`; import maps `--ram-gib` back, with `user_args` overriding `args` and duplicates within either list
  refused. Slices: NM6a the core lists, NM6b the render goldens,
  NM6c the import (all three done 2026-12-22), NM4 the web UI after them, NM6d the start on the node (the user's go-ahead, Swift stopped
  first; it must show the cache ON 7/16384, pinned RAM 0 or the cap, the pack tier, an answer, prefill and
  decode against the 6-7 GiB/s PCIe slab baseline; if the engine reads `--ram-gib 0` as unset and pins free RAM
  less 20 GiB anyway, the fallback cap is the user's to choose). The expert speed read from the pack (`PACK`
  tier) is that start's measurement. Done when: a nemochonk start logs the conversation cache with 7 slots and
  16384 MiB, pins no expert RAM or the cap the user chooses, and answers.
- Brief 120 (`fe/briefs/120-folded-follow-ups.md`) folds the open web UI follow-ups; 120a and 120b closed
  (2026-12-18), 120c (the server profile and count under Profile in use) is left; the items the brief dropped, with
  their reasons, are in it.
- Pre-existing (reviewer, brief 120, 2026-12-18): with one Strata build installed and the file naming another
  (`Backend=cuda`, only `hip` installed), the Backend select shows the one build and picking it fires no change, so
  the save keeps sending `cuda` and is refused `api-strata-backend-not-installed`: show "Choose" or the unknown
  value as an option when Backend is not installed (and keep the focus when the select turns to text).
- Order (user, 2026-12-17): close every open 13c item, follow-ups included. S10 (Windows) and S11 (archive
  strata-framework) moved out of 13c to step 38, at the end of the plan (user, 2026-12-17).
- The Strata configuration's partial save (see the commit): left from its review, pins of a save retried after Changed (the merge reads the fresh text) and of a switched-off Shadow; a hand-edited key in another case (`KV`) survives a `kv: null` and the manager then refuses it; a key held twice by a hand edit is kept twice.
- The Strata configuration on the node lost its imported keys to the partial-save defect (bf116463); restored by hand from the last good start and strata-framework docs/findings.md 1495 (gpu 0,1, max-context 262144, vision gpu, prefill 2048, expert-cache auto, vram-reserve-mib 256; kv left at default by the user); then, at the user's request, every key read back from the old run config's args (secrets filtered): conversation cache slots 7 and mib 16384, mmap-experts, expert-profile-learn, adapt-every 8, adapt-swaps 64, ple-io direct; kv int8 there, default by the user's choice. `conversation-cache-min-free-mib` (an older setup, findings.md 688) is not a key strata_cfg takes: add it to SHADOW_KEYS only if Strata 0.1.83 still has the flag. Spec without prefill is now refused at the configuration's save and at the render (see the commit); left from its review: a model profile save that adds `spec` over a prefill-less configuration is not checked (it fails at the start, with the new text); the page's mapping of the refusal to the Prefill field is not pinned by a component test; whether Strata takes `--spec 0` without prefill is unknown (the check counts any spec as set). Strata's other start conditions (a fillable expert cache, the expert profile for the graphed path) are in its binary's text only, unconfirmed: not checked.
- The Strata instance profile rename (see the commit): left from its review, a pin of an id held by both pools (llama.cpp's renamed, Strata's untouched, as profile_engine resolves a clash).
- Gateway after a configuration rename (seen 2026-12-17): between the save and the instance's restart the gateway lists NO model for the Strata instance (the backend up, serving the old name; the gateway's list follows the render's new name, ARCHITECTURE.md "Renaming a Shadow"), so clients lose the model until the restart instead of keeping the old name. Find whether llama.cpp instances behave the same; the list should follow what the backend serves (or keep the running name) until the restart.
- `pai gateway on` fails while the unit is off and unloaded (seen 2026-12-21, reproduced by hand): `set_gateway_enabled(true)` (manager service.rs 2644) runs `reset_failed` first and systemd's `ResetFailedUnit` on a unit systemd no longer has loaded answers `NoSuchUnit: Unit private-ai-gateway.service not loaded.` (`systemctl reset-failed` on the unloaded unit exits 1); after `pai gateway off` the unit is stopped, disabled and garbage-collected, so every later `pai gateway on` fails until something else loads the unit (here: `systemctl enable --now` by hand). Fix: load the unit (as `unit_state`'s `LoadUnit` does) before the reset, or ignore `NoSuchUnit` from it; a seam test pins on, off, on. Done 2026-12-21 (see the commit): the reset's `NoSuchUnit` is answered ok (a unit systemd has unloaded has nothing failed to reset), the stop kept strict (`StopUnit` loads the unit from its file, so its `NoSuchUnit` is only the not-installed case the state refusal catches first); the seam tests ns7a_10 and ns7a_11 pin both directions. Instances' units are enabled and so never unloaded; scope stays the gateway switch.
- Strata 0.2.37 and 0.2.38 hang on every prompt of about 33k tokens on the two R9700 (2026-12-22): their R9700 path became
  "fast" by default. `STRATA_R9700_Q4_EXACT=1` or `STRATA_R9700_Q4=0` cures it (0.2.38: 4 of 4 fresh long prompts each, no
  page fault; exact is the faster reader); more free VRAM, `GPU_MAX_HW_QUEUES=2`, `STRATA_PF_FUSED=0` and
  `STRATA_KQP_R9700=0` do not. The manager sets the exact mode at the launch. Drop it when upstream fixes the fast mode: look at
  https://github.com/Niko1221/Strata/issues/7242#issuecomment-7970888993 (reported with the user's go-ahead) and rerun the test script
  in `~/.cache/private-ai/strata-0.2.38-hang-20261222` without the variable. Seen, not explained: three short requests at once
  wait about 4 s for their first token in exact mode, under 1 s with the path off.
- About 40 pai-manager tests still resolve the real `/etc/llama.cpp` and `/etc/strata` with no redirect (found 2026-12-22
  while fixing the 13 that read `/etc/private-ai/`: the pipe `*_as_*` and `version_*`, dv1*, cm8*, bls4, sd1, sd3, au3 and
  the observer's lv2* tests). They pass here today; one slice, with a seam rather than 40 isolated phases, and a guard
  that catches the class (`redirect_lint` is a text scan and cannot).
- macOS: pai-manager's test build does not compile (2026-12-22: `ask_raw` missing at `crates/manager/src/tests/pipe_client.rs`,
  maybe more behind it) and a few items are unused there (`f32_decimal` in pai-app, six in `xtask/src/common/`); the CI builds
  no tests, so nothing goes red.
- Conversation-snapshot illegal memory access recurs (2026-12-20): twice on `strata@0f902a3d` (13:51:51 and 14:05:16), Strata v0.2.33 engine 0.1.83-hip, kernel 7.0.0-48, `restoring parked conversation: conversation snapshot copy: an illegal memory access was encountered`, with the amdgpu SDMA0 page fault signature of 2026-11-23 and no hugetlb tunable set, with no stop around it (docs/strata.md updated). While the engine was gone the unit stayed active: after 14:05:16 the engine exited (exit code 1) and the gateway logged no backend down event, listed only the embedding model and answered 503 `model_unavailable` until a direct request at 14:30:05 made the Strata server restart the engine (gateway up 14:30:56); a restart at 14:30:43 cleared it. Find why the gateway's probe kept the backend up with no model listed, and why the engine was restarted only on a request. Open: chase the upstream issues or test a workaround; neither done.
- Brief 108 (fe/briefs/108-default-box.md, user 2026-12-17: every unsettable field has the Default box, no select offers `default`, every hint states the unset value; coordinator: the model profile pages too, for one look per field): 108a the two server profile pages (done, see the commit; the designer's advice: the Strata Backend with one build reads as a select with one option, show it as plain text), 108b the shared llama.cpp cards (model profile and configuration), 108c the Strata configuration (done, see the commit; fp16 as `kv`'s default is the brief's reading of Strata's usage text, not found in the strata-framework tree by the reviewer: to confirm from a start log), 108d the hints and the shown defaults (done, see the commit), 108e (done, see the commit) with their sourced defaults, and (the designer's 108a advice, folded in by the coordinator as the same request) a ticked control shows the default it stands for instead of an empty hatched box: the known value (Strata Parallel 1, Allowed hosts' default hosts), else who chooses ("llama.cpp chooses") in the ticked-only empty option. `SelectRow` (StrataServerForm.tsx) stays: the Strata `vision` row keeps it (DB108c.4).
- Brief 109 (fe/briefs/109-strata-gpu-split.md, user 2026-12-17): the Strata configuration's GPUs as checkboxes, layer split and expert cache as sliders with min, max and the value, at Strata's default when unset. Decided (ARCHITECTURE.md "(11) Brief 109 decisions"): SG1 the manager's ModelInfo widened to Strata profiles through `native` (PROTOCOL 25), SG2 the page (layers = blockCount - MTP heads, expert cache max = layers x expertCount, cards from /api/node/devices by prefix, a cuda name guard). Designer's notes from it: ROCm2 (the integrated Radeon, not in Strata's build targets) is still listed; an unset gpu runs on HIP device 0 here, so the `strata-entry-gpu-default` wording must allow for it. SG2 built 2026-12-18 (with the failed-probe rows, the range track and the shared-card-number fallback); left, the designer's advice (coordinator's go-ahead): the split value given weight or its own punctuation key so "card 0 26" cannot read as one phrase, and the track always on its own line inside a range block so ticking the box does not move it.
- The Strata rows in the server, model and instance profile lists, and their pages on a node where Strata is uninstalled (98.10, see the commit): left from its review, a model id held by both pools shows two rows while the page opens Strata's when Strata is installed and llama.cpp's when not (deliberate: document it, and pin it); without Strata, an unknown model id now also reads `strata/models.ini`, and `strata_pool` maps only BadFileName to none, so an older manager answering Other there would turn the 404 into a 502 (treat non-NotAuthorized as none, as the list does); a save of an unavailable Strata profile fails as "no such profile", not a dedicated refusal.
- The hermetic bff test root (see the commit): redirect_lint matches only `redirect_for_tests(`, so a direct `set_var("PRIVATE_AI_DATA_ROOT"` elsewhere goes unseen: flag it, crates/bff/tests/hermetic/mod.rs the one allowed file; that folder is shared by concurrent runs of one binary, fine while no bff test writes under the data root; stale doc comments calling versions_dir an Option (lib.rs ~390, node.rs 183, 1306).
- The instance list's unit reads (PR1, decision PR): each bff poll now reads every unit's state three times
  (`Instances` and `InstanceStates` each run `instances()`, then the bff's own `status` per row); fine today, a short
  cache or a lighter `InstanceStates` if the polling ever shows on the node.
- Brief 107 (fe/briefs/107-strata-web-polish.md, designer 2026-12-17) folds the 105 to 106c advice: 107a the prepare
  card (done, see the commit), 107b the done row's Dismiss and the copy question (done, see the commit; the designer's advice: Dismiss sits under the confirm's Delete and Cancel at the row's left, a mis-click risk: draw it as an x in the panel's heading row, or hide it while the confirm is open), 107c the Strata note under
  the Engine radio (done, see the commit; the designer's advice: the `.field-control > .field-hint` rule is site-wide, scope it if a hint ever wraps oddly; the two Engine radios could sit side by side); 107.16 the bff's `shadowName` done (SD107, see the commit). Dropped: Scan again beside Cancel, the 105 Discard placement (reasons in the brief).

- Carried from strata-framework's PLAN.md and docs/findings.md at the findings move (S0, 2026-12-16; to be read there until S11 archives it): the owner's open choices (keep Qwen4 or Flash-Next on Strata; a real API key; PLAN.md 67-124), upstream issue 8991 (not fixed in 0.2.31); the Windows strata-start.py has no ENGINE or ARCH key (PLAN.md 122); its steps 1b licences, 2 fixtures, 3 Hy4 (on hold), 5 Inkling window, 6 switch, 7 placement (PLAN.md 125-186), its R2 to R4 states, which the Inkling verdict in docs/strata.md bears on; the open levers of findings.md 1546-1568 (K=21, hipBLASLt table for 100401, UD-Q4 split, the snapshot crash (recurred 2026-12-20, see the 13c item), a quiet-box A/B, dropping the two ENV_HSA lines once upstream sets them); findings.md 1381 (Inkling --gpu 0,1 --split-engine), 1440 (batched DFlash2, a question for Strata), 1260-1266 (Inkling gaps), 914 and 928 (the upstream sccache hang report). The systemd-oomd pause of model loads (about 90 s, 2026-11-19) was left out of docs/strata.md as a host setting: add it to its engine facts if it matters for the oomd decision.
- Design written (architect, 2026-12-16; user's request of the day: build, services, packages and configuration management): ARCHITECTURE.md "Strata as the second engine". Slices S1 to S10: S1 xtask products (done, see the commit), S2 configure and build of Strata on Linux (done, see the commit), S3 the packages (done, see the commit; open: the Breaks and Conflicts name the workspace version at packaging time, 2.99.6 today, and must name the first framework release whose manager runs a Strata instance, set when S6 lands), S4 the engine enum and node-wide ids and ports (done, see the commit; for S6: a Strata record section must always carry `Engine = strata`, a section without it reads as llama.cpp; for S7: the observer's unit map (crates/manager/src/observer/mod.rs) and pai-app's instance_unit_of still name llama.cpp's unit), S5 Strata's keys, checks and render (done, see the commit; the launch slice pins ShutdownTimeout's default of 30, never in the render), S6 the Strata instance in three parts (ARCHITECTURE.md "S6 decisions"): S6a the pure parts (done, see the commit), S6b the launch (done, see the commit; still open for S6c or later: not-on-this-os where strata_install_dir is None, whether readiness also checks `service: strata`, and the create path judging the Bind's shape only, never refusing an interface that is down at create time), S6c the manager's verbs (done, see the commit; still Strata-blind after it: the failure and drift reads, copying instance profiles, the observer, the gateway list, for S7); `strata serve --engine mock` on the node after an install go-ahead, S7 gateway, observer, `pai`, web UI (then S7m1 to S7m6 and the bff side 98.B1 to 98.B3, 98b.B1, 98c.B1, 98d.B1 and the web UI's S7wa (brief 98), S7wb (brief 98b), S7wc (brief 98c) and S7wd (brief 98d) (done, see the commits), with these follow-ups: a "Serve this one" action (brief 98d section 5) would swap the served Strata configuration in one click; the UX stub has no path to a 201 or a 409 for a Strata configuration (98d.5, 98d.6 rest on unit tests); S8d1 (pai-core strata_prepare.rs: the scan and jsonl parse, the install argv, the run config to profile keys, the placed-path rule) done, see the commit; S8d2 `StrataScanAs` done, see the commit; S8d2's choices folded into ARCHITECTURE.md section (7) and DATA-MODEL.md (see the commit); S8d2b (the scan reads llama.cpp's model profile pool, not Strata's, which cannot hold `model`) done, see the commit; with S8d3: cli.toml's comment above strata-profile-no-model still says "A Strata model profile",; S8d3 (StartStrataPrepareAs and the prepare job, decision 5 option (a), the job calling Strata's setup.py itself: coordinator's choice overnight, to review with the user) done, see the commit; S8d4 (cancel and discard of a Strata job: the cancel watched beside the idle bound, a TERM then KILL of the group, a cancel after done honoured in finish_done; the discard in two passes by directory descriptors, refusing strata-discard-unsafe for a linked strata folder or a tree deeper than 32 before removing anything) done, see the commit; S8d5 (the bff routes GET /api/strata/scan and POST /api/strata/prepare, engine, phase and shadow on the downloads rows, a llama.cpp row carrying engine "llama.cpp" with phase and shadow null; the scan JSON camelCase, rendered in the bff since core has no serde derive) done, see the commit; S8d6a (the web UI to start a prepare: the Add form's "Prepare for Strata, from llama.cpp" group and the llama.cpp model page's button, the scan card, the form and its refusals, brief 99.1 to 99.12) done, see the commit; S8d6b (the Strata prepare row in the Download panel: phase, cancel, discard, the discard-unsafe alert, failed with the manager's text, done via PrepareDone with the Open link and the configuration line, gone; brief 99.13 to 99.22) done, see the commit; S8d8, the manager and bff part (a delete with files of a llama.cpp model profile keeps every file a Strata model profile names, shard by shard, named back in `kept` / the bff's `strataKept`; an unreadable Strata pool refuses and removes nothing; PROTOCOL 21) done, see the commit; S8d8a (the download job row's `source`: the canonical id of the llama.cpp model profile a Strata prepare started from, null on a llama.cpp row; PROTOCOL 22) done, see the commit; S8d8b (the web UI's offer to delete the llama.cpp copy, brief 99b) done; the designer's open questions for S8d8: the scan carrying the models folder's free space, and the job row carrying its source llama.cpp profile id; open from S8d4: the refusal's "removes nothing" holds for what pass one saw, not against another account writing in strata between the passes; one folder's names are read into memory whole; the drawn views in docs/architecture/ need the /run folder (docs); and S8d3's job uses the same parent and helpers; a test pin for the sticky exemption (a root-owned 1777 component accepted, a foreign-owned one refused, in production mode) needs a root-owned sticky directory the test user can reach (/tmp itself); brief 98c names a `strata-b` fixture, the UX check uses the stub's `strpack=empty` instead; fe/ux/stub.py's 98b.8 comment sits above strata_model_doc, not strata_doc; the UX stub has no PUT for strata-edge (brief 98b section 5: a 200 and a 422 state, and a two-backends state showing field-error-choose); the stub has no Strata model profile yet (S7wc's states); S10 pins the not-on-this-os refusal of a strata/ write (unreachable on Linux, ARCHITECTURE.md (8) decision 9); and the test hygiene's rest: the Manager's own reads and writes of the engine folders go through the handed folders (see the commits); the render pass too (its resolvers and writers, see the commit); the save check, create, remove, the drift read's pair and the re-key copy too (see the commit); still on the production folders: service.rs 8603, 8626, 9485, 12358, 12375, windows/entry.rs 429, manager.rs 650 and 1419 (the run-instance launcher, covered by the launch e2e), instance_cfg's other callers, the `applied` file and the state folder (the state root by design: a seam pin of a verb that clears them is an isolated phase with redirect_for_tests), the sites in manager.rs, strata_scan.rs, remove_files.rs, gateway.rs, download.rs, and observer/mod.rs:167, the manager's writes of Strata's pools, ARCHITECTURE.md "Strata as the second engine" (8), before the web UI slices S7wa to S7wd of briefs 98 to 98d, the bff routes first; S7a the gateway's Strata rows and S7b the journal unit by engine done, see the commits), S8d Strata's model files (user, 2026-12-16: before the switch of :8580; designed in ARCHITECTURE.md "Strata as the second engine" (7): prepared once per model build when the model is first added to a Strata instance profile, through `strata install` in control mode as private-ai into <ModelsDir>/strata/, a second kind of the download job; slices S8d1 to S8d8, S8d3 after the manager can write Strata's pool and Shadows; S8d8 offers to delete the llama.cpp shard the trunk view replaces; S8d7, the real prepare on the node, about 40 GB written, needs the user's go-ahead), S10 Windows. S1 to S8 run nothing on the GPUs. The user's open decisions are listed in the design.

- Decided: the manager writes and launches Strata's own run config and profile (`strata serve` /
  `strata runtime start --profile`), not `strata.conf` + `strata-start`; the first milestone runs and
  configures (start, stop, restart; server and model keys read and saved through the manager and the web
  UI); the Strata serving :8580 stays untouched until the user decides the switch (a separate go-ahead). One
  Strata server holds one model, set at start (no router, no models preset).
- First the architect's design: the engine abstraction in the manager, the run config and profile as the
  instance's files, identities and the API key, packaging or a found install. Input: a read-only inventory of
  Strata 0.1.60.1's parameters at `build/linux/strata-params.md` (local, not committed, mappings partly
  guessed); open there: the engine's own flag list (its `--help` was not run), the JSON-only run-config keys,
  health and props endpoints.
- Also (user, 2026-11-17): bring Strata's build scripts from `/mnt/data/git/strata-framework` (`00` to `04`,
  `.sh` and `.ps1`: the newest Strata release tag, llama.cpp at the commit Strata pins, the engine per
  backend `hip|cuda`, the Terminal; `strata-framework-<backend>` `.deb`/`.rpm`; `/opt/strata-<backend>`) into
  xtask, and split every phase by three product arguments: `llama.cpp`, `strata` and `pai` (today's
  `framework`). The design decides the backend argument, the package names, Strata's licence in the packages
  and the fate of the strata-framework repo.

- SH2 (architect 2026-12-18, from each shape program's usage text, `strings -n 6`; no start yet): no hy4 or
  inkling2 instance can start: `render_run` always sends `--pack`, which `strata-hy4` and `strata-inkling` refuse
  as unknown, as they refuse most other flags. Coordinator's calls (overnight, user to review): each shape takes
  only its program's keys and any other key is refused when saved, never dropped silently; no `--engram` key until
  a start shows it is needed. Slices:
  - SH2a (done, see the commit): the render and the model profile saves take only each shape's keys and `kv`
    values; q4_lite renders `arch = qwen4exp_q4_lite`.
  - SH2b done (see the commit); the `--vision FILE` form is read from the shape programs' usage text, unverified
    until a start.
  - SH2c done (see the commit); unverified: the Terminal's HIP launcher allows only fp16 and fp8 for inkling2
    while `shape_kv` (the page's one source) also takes `auto`.
  - Unverified until a start: which tokenizer serve reads for hy4 and inkling2; whether hy4 needs `--engram`.
  - SH2d done (see the commit); its reviewer's optional pins left: a hy4 import with only its own keys reaches the
    create; an unknown shape folder holding `strata` is refused; a default-shape import with kv fp8 is refused at
    the import now.
  - Known limit of SH2a: a configuration's save (`strata_cfg.rs` `entry_values`) cannot see the model's shape, so a
    configuration key or `kv` the shape does not take is refused at the start (render), not at the save; SH2c's page
    offers only the shape's keys, which closes it for the web UI.

- SE (security, 2026-12-18): SE1 to SE5 done (see the commit): a configuration entry's values are judged by
  `checks::model_value_text` on both engines and a second `display-name` is refused; SE6 done (see the commit):
  Strata server profile values take the same rule, and an import's empty `allowed_hosts` writes no line. Optional pin: a llama.cpp entry
  with `;` (the arm's second half; SE5 pins the rule on Strata's).
- DM notes left (DM1 to DM6 done, see the commits): fe/src/PrepareDone.tsx's fallback label reads a Shadow's
  entry id as a model id (dead while a done row carries `shadow_name`); `crates/app/src/bench/sweep.rs`
  `place_of` not checked against Shadows with their own ids (DM2's reviewer).

**13d. Hardware monitoring, metrics and log consultation** (user, 2026-11-21): the live view and history
chart of the node's hardware and the log screen are built in part (the node page, the node history, the
observer, LV1 to LV7); LV7 part C is open (above). Decisions that still bind: the manager's own sampler in
`pai-hwmon`, an in-memory 1 s ring and RRD-style history tiers in SQLite (5s:1h, 20s:4h, 2m:24h, 15m:7d,
1h:30d, configurable in `manager.ini`), an SSE stream through the bff; every `pai` member reads instance
logs; the disk card follows the default models folder only; logs stay on each host (journal on Linux,
instance log files on Windows), read on demand. Not now: an OTLP export and a central log collector (OTLP,
Fluent Bit on the nodes, VictoriaLogs behind the director; ARCHITECTURE.md 13d). Not rechecked whether the
slices 1 to 4 are all closed.

**14. The router (R11's gateway)**: one OpenAI-compatible endpoint, a service of its own, with
authentication, sending each request to the instance serving the model asked for, across instances and later
engines and nodes. Design: ARCHITECTURE.md "The gateway (R11 ...)", slices GW1 to GW10; GW1 to GW5 (with
GW5c's TTL and GW5d to GW5g's page) and GQ7a to GQ7c (TCP keepalive: a shared set `keepalive`,
`keepaliveIdle`, `keepaliveInterval`, `keepaliveCount` in the one `gateway` node setting; the user's "one
figure for both" and "four boxes" answers were read as one shared set, not confirmed: a set per direction is
option B) are built. Rulings (user, 2026-12-03 unless noted):

- A separate service that can balance several services on several servers, not part of the bff; it gets its
  configuration from the manager or the director; one model name on two servers is balanced only when both
  use the same model profile; local instances come from the manager. Plain HTTP on the LAN as the admin UI;
  the instances' own ports stay without a key, said on the page; a request may autoload a model.
- One address serves instances of different kinds on different ports (an LLM and an embedding one), each
  request to the instance that serves the model asked for (GW4's done-when: chat and embeddings through one
  address). It lists every model of the node's instances through their instance profiles, stopped ones
  included.
- A request for a stopped instance's model makes the server stop an engine and start the one assigned: an
  instance keeps one engine, only instances of one declared exclusive group exclude each other (the
  embedding never stops), the running answers end first within a limit, beyond it 503. Only an instance
  marked `GatewayStart` (off until set) is started by a request; the drain limit (300 s) and the least stay
  (120 s) are fixed for now. The manager always decides and restarts the engine or blocks the request; the
  gateway only asks.
- It exposes an endpoint with metrics (t/s of prefill and generation, others to be found later; `GET
  /metrics` built as GW4m).
- It logs every request (user, 2026-11-18): the client's address (from the connection, or `X-Forwarded-For` /
  `Forwarded` only when configured, which proxies are trusted), the User-Agent, the authenticated caller,
  the model asked for, the instance that served it, status, latency, prompt and completion tokens; never the
  prompt or reply text, nor a key. No time field where the record goes to the journal (it stamps it); a log
  file (Windows) carries the time. The design decides the format, the place and the rotation.

Open work:

- GW4's real run on the node (chat and embeddings through one address) and GW4m's first scrape after the next
  deploy. GW4m's low leftovers: `failovers_total`'s HELP says answered though it counts a second backend
  tried; `in_flight` has no 0 series for a backend never chosen; the scrape renders under the table lock; no
  test of a retried stream cancelled or of a model gone from the answer mid-request.
- GW5's leftovers: reword `Affinity::get`'s doc comment; the cap drops the oldest inserted key, as
  ARCHITECTURE.md says, not the least recently used (the architect may revisit). The core's purge removes
  `gateway-keys.ini`.
- GW5e (built, 9500be81) leftovers from the reviewer: after a failover the entry keeps the FAILED backend's
  name (a retry does no `set`), so a failing backend stays sticky for one more TTL (decide: the successful
  retry should `set` the new backend); a guard test that `set` on a held key keeps `held`; at the 4096 cap an
  evicted held entry can leave a later request's hold decremented by the older slot (one stickiness miss,
  accepted, no generation counter).
- GQ7d, the docs of the keepalive (GQ7a and GQ7b are documented in `crates/README.md`); the Windows keepalive
  (`SIO_KEEPALIVE_VALS`, `TCP_KEEPCNT` from 1703) is type-checked only until GW8.
- GW6 (the two keys, `pai instance group` and `gateway-start`, the `Switcher`, `EngineSync`), GW7 (the
  gateway obeys; the stream's keep-alive, the log fields; then the real run on this node with `llm` and a
  second LLM in one group, the user's go-ahead), GW8 (Windows: service, file log, MSI, the pipe's SDDL for
  its SID; type-checked, then CI), GW9 (options and tags: trusted proxies in the manager's record,
  `tag:<tag>` and `tags` in the list), GW10 (the web UI: keys, groups, the start mark, the gateway's state,
  designer's brief first); the slices' Done-whens are in ARCHITECTURE.md. Not rechecked whether any of
  GW6 to GW7 is started.
- The designer's final web review of 2026-12-12 listed small slices (the node history's times row inside
  `.node-history-plot` with one fixed label-column width; the log screen's filter hint back inside
  `.logs-filter` below 45em; charts in one grid row starting their plots at the same y; at least `--space-2`
  between the axis-label column and the plot, whose column must fit the widest label, such as 131072 MiB).
  The commit 286dd3c9 built much of that web work; not rechecked which of these remain.
- The benchmark portal: slices not yet written.

### 15. A minimal install image with the manager (last)

Covers: R14. Asked by the user on 2026-11-22, to come at the very end of the order: a minimal installation
image, like a hypervisor appliance, with the manager already installed; the manager then installs the other
packages the node needs (llama.cpp, Strata). Architect's design first. Open, for then: the base OS and the
image formats (an installer ISO, a VM disk such as qcow2/VHDX, a cloud image); where the manager takes the
engine packages from and how it verifies them; installing packages is a new privileged verb, so it sits with
the helper of step 14's "manager without root" (P1 to P6); the GPU drivers and runtimes the engines need;
how the first administrator is created (the group `pai`) and how the node is reached before the web UI is
installed.


### 16. Inkling-2-Mini on the two R9700s, and the looped-model estimate

Opened 2026-11-29 by the first real load of the `inkling` instance (llama.cpp v1.1.0 b12774,
`inkling2_loop`, 128 experts, 24 blocks with `loop.start 6`, `loop.end 18`, `loop.count 3`); it failed in the
compute buffers, not in the weights. The measurements are from the journal of `llama.cpp@inkling`; the
placement campaign is not yet in `benchmarks/bench.db`.

What is known:

- `split-mode tensor` is refused for this architecture (`LLAMA_SPLIT_MODE_TENSOR not implemented for
  architecture 'inkling2_loop'`, a whitelist in `src/llama-model.cpp:419`).
- `split-mode layer` cannot balance a looped model: 36 of the 48 logical layers run the same 12 physical
  blocks and a layer split hands each card a contiguous logical range, so the loop's weights live on one card.
  With no override all 25 581 MiB of Q8_0 weights land on ROCm0 and the compute buffers cannot be allocated
  (pipeline parallelism, on when no tensor override is set, asks ~19 GiB; ~7 GiB without). The `override-tensor`
  is a capacity requirement for this model, not an optimization.
- The reserve graph is `min(n_ctx, n_ubatch)` tokens (`src/llama-context.cpp:812`): KV follows `n_ctx`, the
  reserve follows the batch, `parallel` is not a memory lever, and the reserve is not linear in the batch
  (`ubatch` 128 = 2 314 MiB, 512 = 7 472, 768 = 19 832, which failed to allocate).
- Q8_0 on two cards: `split-mode layer` + `override-tensor` (blocks 0 to 11 loaded, 1 032.8 MiB of experts
  each, on ROCm1) ran at 183 to 248 t/s of prefill and 19 to 24 t/s of decode; the last shape applied (not
  confirmed by a load here) is blocks 0 to 17 on ROCm1, `ubatch-size 256`, `ctx-size 262144`, `parallel 2`,
  `no-host = true`, `load-on-startup = true` (the user's); the bytes per token (~3.05 GiB of expert weights, 8 of 128
  experts) are the wall, 44 to 64 % of one card's peak bandwidth.
- Resolution 2026-11-30: the bottleneck was the SPLIT, not the kernels. The IQ4_NL on ONE card
  (`device = ROCm0`, no override, `ubatch 384`) ran a 12 743-token prompt at 792 to 1013 t/s (3.4 to 4.4x the
  two-card 186 to 234), `splits` 595 to 2, reserve 9 664 MiB; `ubatch 512` OOMs on one card, 384 fits with
  ~2 GiB headroom. Q8_0 cannot take the single-card shape, so its two-card entry stays ~200 t/s. A second
  slot starves the first while a large prompt holds the batch: a single client stream wants `parallel 1`.
- Still to try: `flash-attn` (already enabled for the quantized V cache), a smaller quantization (only Q8_0
  and the IQ4_NL are on disk), prefix caching (the server reuses a cached prompt prefix, so a 20k prompt's
  prefill is paid once per prefix).

Slices:

- IK1, the placement campaign for the `inkling` entry with the `optimize-preset` procedure, all on the GPUs
  (the user, 2026-11-29: keep the two cards working together, no expert weights in RAM; the user's GPU
  window, memory "Inkling tuning pending"): read the real numbers from the load log, sweep `ubatch-size` and
  `ctx-size` for speed, record the campaign in `benchmarks/bench.db`. `n-cpu-moe` stays the fallback.
- IK2, the estimator: the full-GPU memory estimate the manager checks before applying a profile models a
  layer split over `n_layer_all + 1` positions (`crates/app/src/gpu_split.rs`), which is not what llama.cpp
  does for a looped architecture, so the manager accepted this entry as fitting. Read the `*.loop.*` keys
  with the model info (`ModelInfoAs`), account for the loop in the split, and name it in the check's reason.

Done when: inkling starts and answers a completion on the two cards with its campaign in `bench.db`, and the
estimate refuses a looped entry whose real split does not fit, pinned by a test.

### 43. One copy of the GPU runtimes for every engine (user, 2026-12-22: smaller packages)

The ROCm, CUDA and Vulkan libraries are packaged once and shared by the engines (llama.cpp and Strata), instead of each package
carrying its own.

- What repeats today (`dpkg-deb -c`, unpacked sizes, `strata-hip` 0.2.36.1 and `llama.cpp-rocm` 10.2.0): `strata-hip` alone holds
  846 MB of `libamd_comgr.so.3` (169 MB a copy) and 701 MB of `librocroller.so.1` (234 MB a copy), one per shape engine that
  ships it, plus rocBLAS, rocSOLVER, hipBLASLt and RCCL; `llama.cpp-rocm` carries comgr, rocroller, rocSOLVER, rocBLAS and RCCL
  again. A first slice may be only the copies inside `strata-hip`.
- To settle in the design (architect first): whether the engines can run on one ROCm version (Strata's shape engines may be built
  against their own; compare the copies' hashes and versions), the runtime packages' names and versions and who depends on whom,
  upgrading one engine without moving the other's runtime, the kernel stores (`ROCM_KPACK_PATH`, hipBLASLt and rocBLAS
  `library/`), the licences each package lists, `.deb`, `.rpm`, the MSIs and `.pkg`.
- Done when: no GPU library file is installed twice on this node, both engines load a model from the shared copy, and the
  packages' sizes before and after are in `docs/build-packaging.md`.

### 38. Strata on Windows (S10) and archiving strata-framework (S11) (user, 2026-12-17: at the end of the plan; on hold, user 2026-12-18)

S10: the Strata instance on Windows (ARCHITECTURE.md "Strata as the second engine"; today `not-on-this-os` there,
`strata_install_dir` None, no Windows Strata record). S11: archive the strata-framework repo once nothing is read
there any more, with the owner's open choices and findings 13c lists under "Carried from strata-framework".

- Done when: S10 as its design says, type-checked and run in CI on Windows; S11 the repo archived and nothing in
  this repo points into it.

## Waiting for the user

- **ROCm host memory as GTT** (strata-framework agent, 2026-11-24; confirmed by the user for every instance,
  whatever its backend). ROCm's "paged" host memory on a discrete AMD GPU is a KFD userptr
  (`HSA_USERPTR_FOR_PAGED_MEM`) or SVM (`HSA_SVM_FOR_PAGED_MEM`) mapping on the kernel LRU: compaction and
  reclaim move it and each move evicts the process's GPU queues (libhsakmt `fmm.c` `fmm_allocate_host_gpu`,
  ROCm/rocm-systems commit b0c0561). Both variables set to `0` take the GTT path, which reclaim leaves alone;
  both must be 0 (USERPTR=0 alone falls back to SVM). Measured on Strata (2x R9700, Linux 7.0.0-44, TheRock
  10.2.0): queue suspensions of 1 to 48 s before, 0 evictions under two Playwright runs and a cargo build
  after. Cost: that memory is no longer swappable and GTT is capped near half the RAM, so a large pinned
  host allocation can fail where it used to succeed. Checks: `/proc/<pid>/smaps` for large `/dev/zero
  (deleted)` rw-s mappings and `/sys/class/kfd/kfd/proc/<pid>/stats_*/evicted_ms`.
  - Built: GT1 (both variables in the instance environment, HIP backend, deployed 2026-11-25; live check on
    `llama.cpp@default`: 18 ms per GPU from one eviction at load, none in 45 min, against ~45 s per GPU in
    3.5 h before), GT2 and GT3 (`RocmHostMemoryGtt` on the Server page and `pai`), GT5a to GT5c (a ROCm
    instance's `models@<id>.ini` gets `[*] load-mode = none` when the pool's `[*]` sets none, an explicit
    value wins, Linux only; a hint on the unset field; the R9700 guide; ARCHITECTURE.md "ROCm instances load
    models with `load-mode = none`", user 2026-11-25).
  - Open, GT4, the residual cause: memory a process registers or pins goes through the SVM API whatever the
    two variables say (libhsakmt `hsaKmtRegisterMemoryWithFlags`). A restart trace saw the embedder register
    722 MiB in 406 sets within one second of its load, no USERPTR: ROCclr pinning the mmapped weights during
    upload (inferred; the stacks stop in libhsa-runtime64, built without frame pointers). `load-mode = none`
    written by hand into the embedder's section cut it to 5 sets, 147 MiB (the runtime's own) and 0 ms of
    evictions after 3 h under IO pressure. By 03:34 on 2026-11-25 two compaction episodes had still added
    ~1.2 s per GPU through an SVM range the process registers (which allocation is unknown): tracing it is
    open.
  - **RS, instance readiness** (ARCHITECTURE.md "An instance is started once its router answers", user
    2026-11-25): `Type=exec`, `ExecStartPost=pai-manager wait-ready %i` polls the router's `GET /health` every
    2 s, the start fails after 10 min (`TimeoutStartSec=11min`); the llama.cpp packages gain `Breaks:` /
    `Conflicts:` on a framework core older than `wait-ready`. RS1 and RS2 built and installed (RS2 also ships
    `llama.cpp.target`, ordering only, requested for Strata's `After=`). Open: RS3 the docs; tell the
    strata-framework agent the target's name (not rechecked whether done).

- Step 1, approved by the user on 2026-11-14: Windows instance services are removed on every uninstall,
  repair and upgrade by `pai-manager uninstall-services` (a deferred custom action) and recreated by the
  new manager from the instances on disk (an instance that was running without boot start comes back
  stopped); `%ProgramData%\private-ai\logs` and `models` are writable by `NT SERVICE\ALL SERVICES`; the MSI
  creates `%ProgramData%\private-ai\models`; the manager service restarts after a failure, as the Linux
  unit does. The real run of the Linux packages follows the Windows slices (user, 2026-11-14): `xtask
  build`, `package`, `install`, then the step's checks.
- Step 2: a Windows build of the renamed MSI and the installer test plan of `installer/AGENTS.md`, which also
  settles two points no test here can: `ProgramFiles64Folder` is set before `AppSearch`, and the
  `Type="directory"` search returns the trailing backslash the old-default comparison needs. (pai-config's
  Windows code is gone with the GUI.)
- Step 3, approved 2026-11-14: `pai` has its own package `private-ai-framework-cli` on Linux and macOS, with
  no dependency on graphics libraries; `-cli` requires `-llama` at its own version and ships the benchmark
  method and `cli.toml`; the MSI's process stopper also stops a `pai` running from `bin\` (an interrupted
  sweep puts its key back at the next start).
- Steps 4 to 9: every benchmark run and every llama-server start on the GPUs needs the user's go-ahead (they
  hold the GPUs and may collide with other jobs).
- Steps 5 and 9 partly need the RTX 4070 SUPER back in the test machine.

## Later, not planned yet

- **Configuration switch, small follow-ups** (2026-12-16, step 35): long names wrap every few characters in the 122 px first cell at 320 px (designer); the entry page's switch re-read leaves the name stale when only the name changed elsewhere (reviewer: nothing is overwritten); at 320 px the table's switch shows no On/Off word (designer, optional); the five new UX states have not run through the full UX check; forced colours not seen on a real Windows machine.
- **MoE cache direct I/O select, small follow-ups** (designer, 2026-12-16, step 36): fold the hint's on/off lines into one, say "whose experts are read from the model file", and a llama.cpp subgroup in the Resources card if more of llama.cpp's environment switches arrive. `LLAMA_MOE_CACHE_DIRECT_IO`'s effect on a model that uses the MoE cache is not seen on this node (Qwen4 does not use it; on ntfs3 llama.cpp falls back to mmap).
- **Found 2026-12-16, to fix next** (seen on this node): moving the models folder (`node.models-dir` /mnt/data/llama.cpp to /mnt/data/private-ai, 16:44) left every model profile's `model`, `mmproj` and `model-draft` on the old path: check whether the move is the manager's and whether it should carry the paths. (The multi-shard download that ended failed was a draft-path parse defect, fixed in the commit before this one.)
- **Patch 0001's load condition** (reviewer, 2026-12-16, f3416ec7): the patch loads d2t on
  `(nf.trunk & TENSOR_NOT_REQUIRED) && d2t_meta`, without upstream's `ml.load_mtp`, inherited from the
  v1.1.1 patch. A sidecar-only file loaded without MTP then loads with a draft-sized output instead of
  being refused (not run). Either add `ml.load_mtp &&` or describe it in patches/llama.cpp/README.md; its
  redundant `graph_mtp` assert can go at the same time.
- **After brief 95** (`moe-cache-mib` editable on the configuration page, 2026-12-16): the designer's advice, ranked: suggest a cache size from the model's facts (needs `moe_cache::floor` moved from `pai-app` to `pai-core`; a value below the floor fails the load, not the save); align the MoE cache CPU share's input with its neighbours (the same "default" box pattern, or the same column); say on the page that "default" ticked means no cache. Unchecked by the review: the Tab order after the cache input (95.12) and 200% text (95.13).
- **After brief 94** (`moe-cache-cpu-share`, 2026-12-16): the designer's advice: show the "no effect" note
  only once a value above 0 is typed (the MoE cache is read-only on the web, so it is 0 for nearly
  everyone), a narrower control (about 110 px, like "MoE CPU layers"), and a stub entry save that can
  answer a 422 so the field-refusal path runs in the browser; the reviewer's low pins for `.5`, `5.`,
  `+0.5` as valid values.
- **pai-bff log and metrics tests under load** (2026-12-16): `lv4_logs` `lv8a_*` answer 503
  `log-unavailable` instead of 502 under load, also on HEAD; the `lv4`/`lv4b` cut and `m5b` history tests
  flap; all pass alone. `logs.rs` maps every observer failure within `link.timeout` to 503 (`_ =>` arms
  near lines 312 and 436). Make them load-proof.

- **One full UX check matrix to list leaking states** (brief 87.3, 2026-12-15): `load()` now resets every
  stub key, but no full run of all states has listed a state that still leaks a value (about 35 min per
  engine). The instance profile states ran in Chromium, Firefox and WebKit with 0 failing.
- **A profile id column in `bench.db`** (UR6, after 2.99.1; the user, 2026-12-15, kept it tracked and
  unordered): a `schema.sql` change in the public database so a run names the model profile it measured by
  id as well as by name. Not designed beyond ARCHITECTURE.md's record; the architect settles the migration
  of the committed rows first.
- **Drop the password for the `pai` group on `configure` and `tune`** (user, 2026-12-13): the Linux polkit
  rule answers `auth_self_keep` to a member of `pai` for both actions, so a member must type their own
  password; over SSH, with no polkit agent, the call hangs or is refused (met live 2026-12-13: `pai key
  list`). The user decided to drop the password from both actions, leaving group membership alone
  (`polkit.Result.YES`), so `pai` works headless without `sudo`. The web UI sign-in is unchanged (it checks
  the password through the manager's `Authenticate`; polkit is never asked for a principal, ARCHITECTURE.md
  "Acting for a signed-in user"). A trust-boundary change: the architect records it first (it amends
  ARCHITECTURE.md "Who is an administrator"), then a test-first slice on `polkit_rules()` in
  `xtask/src/linux/system_files.rs`. For the architect: the trade-off is the lost password second factor for
  these two writes (`pai` is admin-gated and `pai-automation` already works this way), and the group `pai`
  also holds the `private-ai` service user, which must keep reaching no changing call.
  Prioritized by the user on 2026-12-21: the model download was refused from an active SSH TTY with `pai`
  membership and `pkcheck` returned `auth_self_keep` (exit 2). Verify `configure` and `tune` without a desktop
  or authentication agent, including `StartDownload`, and preserve the denials for unauthorized identities.
  The rule and regression matrix are implemented (74c24808) and installed on this node from 74c24808,
  not from main's tip. On 2026-12-21 an active SSH TTY (`Remote=yes`, `Type=tty`) of a `pai` member without an
  agent got `pkcheck` exit 0 on `configure` and `tune`, and `StartDownload` reached validation
  (`invalid-model-profile-id`) instead of `NotAuthorized`. The `pai`-only and non-member probes wait for accounts
  or sessions to run them in.
- **The web UI on macOS** (user, 2026-11-29: the icon is for every OS, and what was the GUI is now the web
  UI): `pai-bff` ships on macOS as a launchd service beside a manager-less backend (pai runs llama-server
  itself there), with an app bundle "Private AI Framework" that runs `pai web`. The architect designs it (the
  identity and the files the bff reads where no manager owns them).
- **A Docker image with every package and only the manager running** (user, 2026-11-22, kept pending): a
  container has no systemd or SCM, while the manager runs each instance as a systemd unit, so it needs an
  instance runner of its own (the manager spawning llama-server, as on macOS) or an init in the container;
  open as well: GPU passthrough (`/dev/kfd`, `/dev/dri`; the NVIDIA Container Toolkit), the `pai`
  administrators and polkit inside the container, models and config as volumes. Decide after step 15's
  install image.
- **TypeScript 7 for the web UI:** `fe/` stays on TypeScript 6.0.x (user, 2026-11-14) because
  typescript-eslint supports `>=4.8.4 <6.1.0` and TS 7.0 has no API for external tools (expected with 7.1:
  typescript-eslint issue #12518, Microsoft's TS 7.0 announcement). Move to 7 only when every tool of the
  `fe/` stack supports it, checked in each tool's own docs.
- **CI leftovers from step 12:** `find_openssl` knows only `OpenSSL-Win64`, not the runner's `Program
  Files\OpenSSL` (the workflow puts it first on PATH); on macOS xtask builds with four dead-code warnings
  (`components.rs`: `OLD_BASE_NAME`, `LLAMA_CPP_REVISION`, `llama_cpp_version`, `llama_cpp_min`, used only by
  the Linux and Windows packaging); both workflows' header comments still cite "PLAN.md step 12".
- **macOS build stack, unverified:** `crates/app/build.rs` `emit_build_stack` reads the CMake cache under
  `build/windows` or `build/linux` only, so on a Mac the recorded SDK versions would come out empty (found by
  reading; nothing has run on a Mac, R3).
- **Adaptive MTP depth** (block 01, `draft-mtp-adaptive`, 84 KB, host side, upstream PR #27210): a decode
  lever for Coder390, where the guide records acceptance moving between 0.49 and 0.65 across tasks and decode
  with it by 20 to 30 %; their figure +13.6 % overall on the 27B Q8_0 with `ngram-mod`. Not in v0.7.0.
  Parked on 2026-10-21 as too invasive for its expected gain (84 KB of speculative-decoding plumbing to
  re-cut at every tag bump); revisit if upstream merges #27210 or something like it, when the measurement
  becomes a sweep at 43.7k and 115k, both temperatures, rather than a port.
- **RCCL against the internal AllReduce** (block 12): RCCL cannot run while the x4 card's slot has no
  AtomicOps. With both cards on CPU slots, `GGML_CUDA_ALLREDUCE` compares `internal` and `nccl` with no
  rebuild; upstream's init tries NCCL first, so keep `internal` set until that is measured. Our presets keep
  every expert in VRAM, the shape where RCCL loses; it matters only if a preset moves experts to host memory.
- **Watch items**: the upstream PRs listed in [candidates.md](patches/llama.cpp/candidates.md), "Watch
  items", need action only if their symptom appears.
