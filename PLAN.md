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
| R12 | The framework is built and versioned apart from its engines: each engine (llama.cpp today, Strata later) is named explicitly and has its own package at the engine's version, the framework's packages carry only the framework's version and a minimum-version dependency on the engine (decided with the user on 2026-11-14); a release comes out for every OS at once, on one llama.cpp release (user, 2026-12-23) | Met: installed on Linux; built, installed and removed in CI on Windows and macOS |
| R13 | The director: an optional component, installed on its own server, that governs several `private-ai-manager`s on other machines (nodes) and hosts the models they download (user, 2026-11-21); a bff connected to it also offers the management of the nodes (user, 2026-11-15) | Open: step 14 |
| R14 | A minimal install image (like the appliance images hypervisors ship) with only the node's `private-ai-manager` installed; that manager then installs the packages the node needs (the engines: llama.cpp, Strata). Asked by the user on 2026-11-22, last in the order. | Not started: step 15. |
| R15 | Feature parity between Linux and the other OSes (user, 2026-12-25) | Open: steps 54, 38 and 55 |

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

### 42. The order of work (user, 2026-12-23)

Close 13f, 10 and 49, in this order, then 53 (added by the user the same day); 2.99.8, 35, 50, 51 and 52 are closed (2026-12-24). On the
Windows machine, once step 1's fixes are installed: 54, the metrics and the gateway there, then 38, Strata, then 55, the same features on every OS (user, 2026-12-25). Every
other step waits for the user. Remove this section when the list is done.

### 13f. A Settings menu for PAI's own components (user, 2026-12-04)

The web UI's own leftovers were triaged on 2026-12-23 (`fe/briefs/123-small-leftovers.md`: done, dropped with the reason, or built); what follows is the rest.

The Settings menu (Network, System, Gateway) and every slice listed here before 2026-12-15 are built; the record is `git log` and ARCHITECTURE.md (13f, "Bind addresses as a choice, and a dynamic port", "DV", "BLs", "LV", "No key, no header", "Waiting for a place", "NS5 as designed on what NS4 built", "NS6 as designed on what NS4, NS5 and CM built", "Live GPU memory on the node page", "An instance serves only its own model profiles"). What binds the open work:

- User rulings (2026-12-04 to 2026-12-11): a change to the web UI's own address asks for confirmation naming the new address, restarts the web service and shows a link; saving a different address or port of a running instance asks first and, at OK, saves and restarts it (a stopped one just saves); a gateway key may be created off loopback with a note that the key crosses the network in clear, no last-used column; the Settings menu's Gateway entry is hidden while the node has no gateway and shown on a failed read; the node's models folder is saved only where the manager can check it (Linux as `private-ai`, Windows the services' rights, NS6w); the user zooms with Ctrl +, so text-only-zoom advice is not planned; the memory reads used of total; Start and Restart answer at once and the state follows from the unit.
- Moving the real web UI on this node, any live check that restarts instances and any model load need the user's go-ahead.
- Accepted limit: a page opened through an SSH tunnel on 127.0.0.1 with the gateway on the wildcard shows a 127.0.0.1 URL the tunnel does not forward.

Open work, by area (each small; take them as one slice per area, a designer brief first where the user sees it):

- **BL leftovers**: BL3d and BLs6 are Windows only, type-checked, a Stop during the up-to-30 s wait is refused (worth a line in the docs), checked only on a real machine (`installer/TEST-PLAN.md`).
- **Devices (DV)**: DV1 seen live 2026-12-23 for a model's own pin (no server profile sets `Devices` here, so its bound was not); the write-time startup count in `pai server set` counts the pool on every backend, macOS-specific only in consequence.
- **Failed starts (BLs)**: BLs1 seen live 2026-12-23 (a held port reads `failed` after 2.1 s, with the reason). `pai` now says starting, and `pai instance list` shows each instance's state.

Done when each category's keys are read and saved from its page, each save checked as `pai` checks it, and the web UI's own move ends on the new address.

**Bugs first (user, 2026-12-01):** the open defects come before any other step but 13f. What is left of them:

- Every instance listing every cached model (ARCHITECTURE.md "An instance serves only its own model profiles", CM1 to CM9): built and deployed. Accepted: the swap-after-check window of a placed path; a child killed or a reply lost during the adoption's renames leaves the files placed and the pool on `hf-repo`, fixed by hand; a Restart of the instance that serves the repository never adopts, a Stop then Start does; Windows refuses the job and the adoption.
- The ROCm profiler attach: closed on Linux and bundled on Windows (2026-12-13, checked when the package is built against a real dist); left, a non-root ptrace over the instance account stays unverified.
- A download the instance cannot write (DW1 to DW7, user's choices 2026-12-06: the warning only, Windows not now, the package does not add `private-ai` to `pai`): built. Dropped 2026-12-23: the extra pins, the no-break space and the phone wording. Accepted: a new instance whose profile already carries a source is probed at the next refresh, not at its creation; the row of an instance deleted at run time goes at the next refresh.

### 1. Run llama-server as a service under `private-ai-manager`

Covers: R8. Built, installed and running on the Linux node; on Windows an instance has served a model on both R9700 as its service (2026-12-25) (the design: `ARCHITECTURE.md`; what was decided and done: `git log` of this file). Left:

- Windows, on a real machine (started 2026-12-24 with the build of 2.99.9, b13550 and every backend; what passed and
  failed: `installer/TEST-PLAN.md`, "Run on a real machine"). Left, each with the user at the machine (UAC):
  the dialogs, the uninstalls, a downgrade and a standard user.
- `pai model-profile fit` numbers the GPUs as the user's session does, the service as its own: with the user's
  `HIP_VISIBLE_DEVICES=1,2` the advice named `ROCm0,ROCm1`, which for the service are the integrated GPU and one R9700
  (2026-12-25). Under the manager the advice must use the manager's device list (`Devices`).
- The 240 s save budget and the stop timeouts judged from measured saves: one of 13,823 tokens (590 MiB) took about half a
  second on Windows (2026-12-25); a long conversation is not measured.
- Watched: a start that took 9 minutes before the backends had loaded, on a busy disk with the memory in swap
  (2026-11-25, twice).

- Done when: each line above was seen in the real thing.

### 2. Rename the project to private-ai-framework

Covers: R9. Done in the code, the packages, the paths and the docs. Left, the user's:

- The GitHub repository is renamed to `private-ai-framework` (2026-12-23, the user's yes), its addresses here follow. Never create a
  repository under the old name: it breaks GitHub's redirects. The local folder keeps its name: renaming it moves Claude Code's
  per-project memory, keyed by the path.
- The in-place upgrade of an installed 2.4.0 on each OS, the user's config and data found after it. On Windows the
  data half was seen on 2026-12-24: `pai` moved a real 2.4 user tree, every file equal by hash.

The specs `standard-1.0.ini` and `standard-1.1.ini` keep the old binary name in a comment: frozen by sha256.

- Done when: nothing outside the engine's own names, the frozen specs and bench.db history says `llama.cpp-framework`
  or `llama-cpp-config`, and the upgrade was checked.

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

**Latest release: 2.99.9 on 2026-12-24** (tag `2.99.9`, Linux pre-release, twenty packages, Strata's four and the shared `private-ai-*` GPU
libraries' six among them; the engine is llama.cpp `b13550`, the user's decision; built from a800fcfe with CUDA 13.5.1, NCCL 2.32.7 and Vulkan SDK
1.4.370.0; Windows CI 51577519575 on a800fcfe; the macOS CI got no hosted runner, last green 51192866430 on 6d61e602). The earlier 2.99 releases are Linux-only pre-releases too
(no Windows or macOS installer was released with them).

**Left from the 2.99.6 list:** the rest of the run on a real Windows machine (step 1) and the one on a Mac (below).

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
- Model profile tags: `"model": "tag:<t>"` and the tags in the client's model list are built (GW9, 2026-12-23); no tags on macOS yet.
- The bff and its web UI are Linux and Windows only; macOS has none (see "Later").

**What items 6 to 13a left open** (checked against the code on 2026-12-03)

- Not planned: `PAM_RHOST`, zeroing the password.
- With step 9 (Windows): the bff's start error has no log file (reported only as an SCM start failure),
  instance services have no dependency on the manager, and `installer/msi-stop-processes.ps1` runs
  `pai control stop` with no `--instance`, which a node of several instances refuses, so it falls to its
  kill of pai (TEST-PLAN step 22 makes a server file by hand).
- **The web UI's sign-in without the system password** (asked by the user, 2026-12-25; planned, not started): a Windows
  account used with a PIN alone may have no password the sign-in can check. Proposed, to settle with the user and the
  architect before any code: a setting with three modes. *Token*, the default: `pai web` opens the browser already signed
  in through a one-use link, the manager knowing the caller from the OS; for another computer, tokens created with `pai`,
  one per device, revocable, pasted in the sign-in page, each valid only while its user is in `pai`. *Password*: as today.
  *None*: only while the web UI listens on the loopback alone. No Microsoft account is involved in any of them. Over
  plain HTTP a token crosses the network in clear, as the password does.
- 9d (the restore at an instance's start): ran on Windows on 2026-12-25 for a model loaded at startup; the 240 s and
  300 s are still to be judged from a save of a long real conversation (the user's GPU window).
- Later: `Secure` and `__Host-` cookies with step 14's TLS.
- The user or Windows: SI3's call site and SI4 (Windows only); `WRITE_TIMEOUT` from a first real save; the
  bff's account reading `config\`; the network logon right.
- M5, the Hugging Face token: the real check needs the user's OAuth client id and one accepted gated
  repository; it also checks whether the old access token survives its refresh (the 2.99.3 leftover).
- IP7b: the real-machine check, one short sweep on the GPUs, needs the user's go-ahead.
- The nits left by built slices were rechecked one by one on 2026-12-23: gone, dropped as harmless, or fixed.

**13c. Strata as the second engine** (user, 2026-11-17): the manager runs and configures Strata instances beside the llama.cpp
ones; built, packaged and in use on this node (the design and its slices: ARCHITECTURE.md "Strata as the second engine"; the
record: `git log`). Its open items were rechecked against the code on 2026-12-23; what was done or overtaken is out. Left, ours:

- Accepted: a configuration with no prefill can be added to a Strata model profile with `spec` (decided 2026-12-23: else none could be
  added and then completed); it fails at the start until prefill is set or it is switched off and on.
- Not now, for NemoChonk: DMTP5, `nemochonk_vision_ram_gib`, `--vision-mode auto`, the scan and the fit estimate.
- `Conflicts` and `Breaks` of the Strata packages name the version being packaged, not the first framework release that runs Strata.
- `pai bench`: the `[*]` keys of models.ini reach the engine and are not recorded.
- Optional: "Serve this one", swapping the served Strata configuration in one click (brief 98d, section 5).
- The instance list's unit reads: each bff poll reads every unit's state three times; a short cache if the polling ever shows.

Waiting for a start, a measurement or upstream:

- **NemoChonk's graph reallocations** (user, 2026-12-23; 42725 log lines in two days): the patch is written, proven on CPU with a tiny
  random model and reviewed, in `patches/llama.cpp/next/` because v1.2.0 has no `nemochonk`. Run on the real model on 2026-12-23
  and taken off again (the user: only if nothing gets worse): the same answers token by token (51 requests), 0 `sched_graph_realloc` lines
  against 2014 a pass, prefill of a 98.8k prompt 1603 t/s against 1070-1096, but decode slower, by 1.4 % in a growing conversation, 3 % past
  95k tokens and about 6 % in long, short and image answers; VRAM 29 to 117 MiB less on the second card (figures:
  `patches/llama.cpp/README.md`). Raw results: `~/.cache/private-ai/nemo-realloc/live-2026-12-23` on this machine. Found by
  reading and on CPU the same evening: the prefill comes from the always built mask, whose indexer, computed also up to `top_k` cells, costs the
  6 %; the 3 % past it is unexplained. Candidate: `variant-C/0009-candidate.patch` beside the raw results, the indexer built but not computed up
  to `top_k`, the same answers and no re-plan on CPU; but its review found that
  on a GPU the mask's copy could be freed before its last reader (wrong answers, reproduced on two rpc-server devices). `variant-C2` corrects it
  and ran live on 2026-12-23 (23:06 to 23:34): same tokens and draft counts in 57 of 57 requests, 0 re-plans, prefill at 98.8k 47% faster,
  but decode 1.5 to 4.5% slower, cause unknown, so by the user's rule (nothing worse) it is not installed. Decided (user, 2026-12-24): C2 goes
  into use, the prefill being worth the decode loss: it is `patches/llama.cpp/next/0009`, built into this node's `+pai7+b13550` (the worktree
  `~/.cache/private-ai/wt-deploy` holds it beside the others). The search for the cause stops. Do not put a layer's `output_attn` on another GPU
  than its attention with `override-tensor` (review, by reading: possible wrong answers). Not known: from which prompt length the prefill gains.
  **It stays in our releases until upstream solves it** (user, 2026-12-24): v1.2.0 has no `nemochonk`, so 2.99.9's public Linux
  engine is built from `b13550` (`--revision b13550`, `1:1.2.0+pai7+b13550`), whose build takes the patches of `next/` too. At the first llama.cpp
  release that has the model, move it from `next/` to `patches/llama.cpp/`, and drop it only when upstream keeps one topology.
- **At the next llama.cpp release, patch 0006 needs one context line refreshed** (`hparams.n_embd_out()` is `n_embd_nextn()` upstream, seen at
  b13550 on 2026-12-23): the refreshed copy is
  `patches/llama.cpp/next/0006`, taken by a build of a ref that is not a release: move it over the base one then.
- Settled (user, 2026-12-23): Strata's engine package stays one per backend, never split by model shape or number of cards.
- **At every new llama.cpp or Strata release, first the newest SDKs** (user, 2026-12-23): `xtask prereq`, `xtask configure`, rebuild, and a run on the
  GPUs before the packages go out. In use since 2.99.9: ROCm 10.2.0, CUDA 13.5.1, NCCL 2.32.7, Vulkan SDK 1.4.370.0.
- To check (seen 2026-12-23): Strata's process has neither `HSA_USERPTR_FOR_PAGED_MEM` nor `HSA_SVM_FOR_PAGED_MEM`, which GT1 sets to 0
  for llama.cpp on HIP; whether Strata needs them is not measured. The delay at a conversation switch is Strata's own
  `conversation cache: parked/restored` (strata.log, 2026-12-23, 0.2.38+pai3): with two conversations of ~10,000 tokens each switch
  waits 1.0 to 1.5 s for one conversation's snapshot and 27 to 92 ms for the other's at a similar size; a first park of 1.04 GB took
  3.3 s. Why one buffer is slow is not known; next measurement: the same six switches with both variables at 0.
- NemoChonk on Strata started on this node on 2026-12-23 (NM6d closed: 7 slots and 16384 MiB of conversation cache, no pinned expert RAM,
  right answers; `docs/strata.md`): the instance `NemoChonk-Strata` (3ea4d340, port 23623) is kept, stopped and not at boot. To measure
  on a quiet box: its speed beside llama.cpp's, and the switch between two long conversations.
- Strata 0.2.37 and 0.2.38 hang on every prompt of about 33k tokens on the two R9700 (2026-12-22): their R9700 path became
  "fast" by default. `STRATA_R9700_Q4_EXACT=1` or `STRATA_R9700_Q4=0` cures it (0.2.38: 4 of 4 fresh long prompts each, no
  page fault; exact is the faster reader); more free VRAM, `GPU_MAX_HW_QUEUES=2`, `STRATA_PF_FUSED=0` and
  `STRATA_KQP_R9700=0` do not. Strata 0.2.40, installed 2026-12-23, passes in both
  modes (exact 4 of 4 long prompts, fast 8 of 8, two mixed rounds each, no page fault;
  `~/.cache/private-ai/strata-0.2.40-r9700-20261223`, reported on https://github.com/Niko1221/Strata/issues/7242), so the manager
  no longer sets the exact mode (user, 2026-12-23: "rimuovi la modalità exact per ora"). #10695 reports another, intermittent
  fault of the fast mode on two cards: if a hang comes back, set `STRATA_R9700_Q4_EXACT=1` in a unit drop-in. Seen, not explained,
  in both modes: about 3.5 s before the first token on some requests that switch between a long conversation and another.
- Conversation-snapshot illegal memory access recurs (2026-12-20): twice on `strata@0f902a3d` (13:51:51 and 14:05:16), Strata v0.2.33 engine 0.1.83-hip, kernel 7.0.0-48, `restoring parked conversation: conversation snapshot copy: an illegal memory access was encountered`, with the amdgpu SDMA0 page fault signature of 2026-11-23 and no hugetlb tunable set, with no stop around it (docs/strata.md updated). While the engine was gone the unit stayed active: after 14:05:16 the engine exited (exit code 1) and the gateway logged no backend down event, listed only the embedding model and answered 503 `model_unavailable` until a direct request at 14:30:05 made the Strata server restart the engine (gateway up 14:30:56); a restart at 14:30:43 cleared it. Find why the gateway's probe kept the backend up with no model listed, and why the engine was restarted only on a request. Open: chase the upstream issues or test a workaround; neither done.
- NemoChonk on Strata uses one card on AMD: the engine's helper card for experts (`--peer-device`) is CUDA only, a stub in the HIP build
  (`engine/src/nemochonk/ncx/ncx_peer_hip_stub.cpp`, read in v0.2.41 on 2026-12-24, the same file in v0.2.43), so the user's trial of it was not run. Look again at each
  Strata release, with upstream issue 10334 (the launcher does not use a second card on CUDA either).
- hy4 and inkling2 have never been started: which tokenizer serve reads, whether hy4 needs `--engram`, whether the HIP launcher takes
  `auto` for inkling2's `kv` (its page offers it; the launcher's text names fp16 and fp8), and `kv`'s default, read from a usage text.
- Carried from the strata-framework repo (archived 2026-12-23), what `docs/strata.md` section 5 does not hold already:
  - Upstream issue 8991 (Niko1221/Strata), still open on 2026-12-23: with two sessions on two replicas each turn reads its whole
    prompt again. Look at it at each Strata release; Loop with two replicas waits for it.
  - Hy4-Flash (SQ-64, 130.5 GB with its Engram shard): the download and a measured window, on hold (user, 2026-11-27). v0.2.43 (2026-12-25) replaces that engine
    with one for the Hy4.1-Flash GGUF files (its release notes): choose the files again before any download.
  - Inkling-2-Mini on Strata: a measured window and the placement to adopt (1 x 262k, 2 x 250k or 4 x 126k), with ten invented
    accounting tasks whose answers are known to the cent; not written. The switch between two models is GW6 and GW7.
  - A smaller prompt chunk for UD-Q4_K_XL (the engine estimates about 40 GB read from the SSD for a 32k-token prompt with 8192).
  - Upstream issue 5949 proposes `HSA_USERPTR_FOR_PAGED_MEM=0` and `HSA_SVM_FOR_PAGED_MEM=0` as defaults on discrete cards: drop
    ours when it ships.
  - The scan's `catalog` titles, asked of Strata's agent on 2026-12-18, not in v0.2.40: once a release has them, the notice about a build
    outside the catalog names the supported ones by itself (built, CA1); until then it stays generic (step 35, closed).
  - Dropped: the choice of the model Strata keeps and its API key (instances, their profiles and the gateway's keys replace them),
    the licence texts of `engine/` (the packages here carry them), the old start script's Windows keys.

**13d. Hardware monitoring, metrics and log consultation** (user, 2026-11-21): built (ARCHITECTURE.md 13d, LV and M1 to M8). Decisions that
still bind: every `pai` member reads instance logs; the disk card follows the default models folder only; logs stay on each host, read on
demand; a log opens in a window of its own (brief 129), and while one is followed the session does not end for idleness (user, 2026-12-23,
against the designer's advice). Not now: an OTLP export and a central log collector.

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
  embedding never stops). Only an instance marked `GatewayStart` (off until set) is started by a request.
  **When requests for models of two engines contend, the switch happens only when the current engine is idle**
  (user, 2026-12-23, in place of closing it to new requests for up to 300 s): it keeps serving every new request
  while another engine is wanted; idle is the moment no answer is running, with no further wait; a request for the
  other engine waits at most 15 min, then 503. The least stay (120 s) stays. An engine that loses its turn is never lost:
  the next request for it waits and brings it back the same way (user, 2026-12-23), so a switch stops only instances marked
  `GatewayStart`; an unmarked one running in the group is never stopped by a request. The manager always decides and
  restarts the engine or blocks the request; the gateway only asks.
- It exposes an endpoint with metrics (t/s of prefill and generation, others to be found later; `GET
  /metrics` built as GW4m).
- It logs every request (user, 2026-11-18): the client's address (from the connection, or `X-Forwarded-For` /
  `Forwarded` only when configured, which proxies are trusted), the User-Agent, the authenticated caller,
  the model asked for, the instance that served it, status, latency, prompt and completion tokens; never the
  prompt or reply text, nor a key. No time field where the record goes to the journal (it stamps it); a log
  file (Windows) carries the time. The design decides the format, the place and the rotation.

Open work (rechecked 2026-12-23; GW1 to GW5, the metrics, the keepalive and the page are built and in use on this node):

- A Strata server that also serves an image model would still list it with its text engine dead, and read as up; no key of ours
  renders one today. The dead-engine fallback was tested against a stub, not a real crash.
- GW10b (the instance page's section) and GW10c (the switch shown, the gateway's page), brief `fe/briefs/127-engine-switching.md`, GW6a to GW6d (the switch at idle), GW6e (none during a llama.cpp upgrade), GW7a1, GW7a2, GW7b1, GW7b2 (the gateway's sync, hold, keep-alive, log and metrics) and
  GW10a (the page's data) built and installed on this node 2026-12-23. The
  real run on this node passed all its steps, (a) to (j), on 2026-12-23 (NemoChonk on llama.cpp and Swift on Strata, never both up in 3389 samples; evidence in `~/.cache/private-ai/switching-run-20261223/`). Accepted from it: after a llama.cpp upgrade the restarted engine gets no new 120 s stay, so a waiting request is served sooner. Not tried there: a person's Stop or Start during a switch, a failed stop, a streamed held request, the cap of 16, a reboot. GW8 (Windows), designed 2026-12-23 in slices GW8a to GW8h: the client's owner check of GW8d, GW8a and GW8b are built and green in the Windows CI (run 51305071193, with Strata's stand-in, no real engine). Small, with GW8d's rest: `windows/job.rs` `resume()` skips a thread it cannot open once one is resumed; the pipe server creates its next instance before it hands off the connected one. The rest waits for a Windows machine to run it on (coordinator's choice, the user can change it). GW9 (tags in the model list, `tag:<tag>` served by a running engine only, never a switch) is built 2026-12-23; the trusted proxies of that slice wait until the user says whether they are still wanted (the architect advises to wait for a proxy in front: the address is only logged). The slices' Done-whens are in ARCHITECTURE.md.
- Accepted: at the affinity's 4096 cap the oldest inserted key goes, and an evicted held entry can cost one stickiness miss.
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


### 49. Who answers each path of the gateway, live (user, 2026-12-23)

Covers: R11, Settings > Gateway. The user's words: under /v1, see in real time for each path (/chat/completions, /completions,
/responses, /embeddings, /rerank, /models) who answers beneath: engine, system service, model. After the release 2.99.8 and the user's
restart of the node, in step 42's order.

- Today (brief 111, 111b): the page polls `GET /api/gateway/routes` every 5 s, but lists the endpoints of `/v1` together over one list of
  models, so it does not say which model answers which endpoint; the service's name is not shown.
- Decided (user, 2026-12-23): for each path who would answer now, and how many requests each is serving at this moment. No list of
  recent requests.
- Also (user, 2026-12-23): the traffic seen live as animated lines, a wave moving along the line while something is served, with its
  direction, in or out, over a tree: the clients as one, the gateway, then the paths with their engines and models.
- For that design: "in" is a request on its way to the engine and its prompt being read, "out" the answer streaming back, so the gateway
  must tell the two apart; a poll every 5 s is too coarse for it (a stream of events, as the logs have, or a faster poll, against the cost
  on the gateway); the clients one single node, with no names, keys or
  addresses (user, 2026-12-23: not that much detail on the client); the same facts in words
  beside the drawing, and still lines under `prefers-reduced-motion`; the animation costs nothing with the window hidden.
- Designed (ARCHITECTURE.md "The live traffic of each path (LT)"), briefs 132, 134 and 135. Built, reviewed and documented 2026-12-23: every
  slice, LT1 to LT8. **Left: only the real thing**, a chat on this node watched in the window (the waves in and out, the token counts of
  both engines, a branch folded while it works), after the install of 74977c57.
- The look chosen by the user on the animated sketch (2026-12-23): the tree by path with wave lines, in place of the "Models offered"
  list (brief 132).
- Added by the user (2026-12-23): in the box also the tokens per second of each engine (the concurrent sessions are the sketch's "N serving").
- Asked by the user (2026-12-23), after the waves are deployed, as the last change of the live traffic: the tree opens in a window of its
  own, as the logs do ("va aperto in una finestra separata, tieni solo un link come hai fatto per i log"); Settings > Gateway keeps only
  the link (LT5, brief 134). While that window is open with Live updates on, the session does not end for idleness, as with a followed log
  (user, 2026-12-23: "si aggiorna la sessione"). There is no absolute limit,
  by his ruling on the followed log.
- Added by the user (2026-12-23): "nel live traffic aggiungi la possibilità di collassare ed espandere l'albero totale o i singoli
  rami": in the window, each branch of the tree folds and unfolds, and one control does it for the whole tree (LT8, brief 135, after LT5
  and LT6b); what is folded is remembered (user, same day: "e ricorda lo stato dei rami collassati").
- From LT5's design review, with LT6b: with the gateway off the window says so and nothing else; add a link "Open the gateway's settings"
  (new tab) after `gateway-routes-off`, since the Switch is only there.
- In that window, the figures an engine exposes itself and nothing more (user, 2026-12-23: "tieni solo le metriche esposte direttamente dal
  motore, se non le espone e ricavarle e' troppo lavoro, lascia perdere"): the tokens written so far (both engines) and the prompt read out
  of its total where the engine gives the total (Strata's `/metrics`; llama.cpp's `/slots` does not, so there the tokens read alone).
  Dropped: asking llama.cpp for `prompt_progress` inside a client's stream, and any guess of an answer's length (LT6).
- Done when: each path of `/v1` shows its engines, services and models with their state, and a request is seen going in and
  its answer coming out as it happens, in the drawing and in words.

### 53. The history of the engines' speeds (user, 2026-12-23)

- Asked: "raccogli le metriche storiche per prefill e generation per configurazione/motore/istanza": a lasting record of the tokens per
  second read and written, for each engine, instance and configuration, with live charts of the last 5 minutes, a point every 5 s, one per
  configuration, whose click opens the history.
- What binds (user): the speeds belong to the instance and are collected on its own node by the observer, whether or not a request came
  through a gateway and wherever the gateway runs (2026-12-23); so requests sent to a port, our tests and benchmarks count too. The live
  charts are on the node page and on each instance page; the traffic window holds the tree alone and is opened from the Overview only
  (2026-12-24). The node page does not keep the session alive. Strata's engine package carries our patch; offering it upstream needs his yes.
- Design: ARCHITECTURE.md "The history of the engines' speeds, and the live charts" and its section (11), DATA-MODEL.md, briefs 136 to 138.
  Built, reviewed and documented 2026-12-24: SH1 to SH5, SH7 to SH11g, PL1 to PL3 (SH6 dropped). Installed that night from 212dca12.
  Proven live on llama.cpp: one answer through the gateway and one straight to the port, both counted once with the right tokens.
- Left:
  - Strata's part is done: 0.2.41+pai1 (hip) installed 2026-12-24 at the user's word and run with Swift on the two R9700: 8 of 8 new
    33k-token prompts, two mixed rounds, no page fault, prefill 2770 t/s (mean of the 8; 0.2.40's 2160 was read on a busy machine, so they do not compare). The history holds the engine's own
    sums: 24 answers, 301055 prompt and 4992 generated tokens (the first token of each answer counts with the reading). Seen once, not explained: in one mixed round a one-word
    question on a cached 33k prompt thought up to its 400-token limit without an answer (never in 0.2.40's rounds): look again in real use.
    Results: `~/.cache/private-ai/strata-0.2.41-20261224`.
  - The user looks at the live charts and the history with real work, and at a real change of settings in the Changes table (SH10).
  - Qwen4's 4701 past answers are in (2026-12-24, the user's yes; the sums equal the dry run's, the other series unchanged). The copy
    `/var/lib/private-ai-observer/metrics.db.before-sh9` goes when the user has seen the history.
- Done when: after a restart of the gateway or of an engine, the web UI still shows the speeds of the last days for a chosen configuration,
  instance and engine, equal to what the answers' timings say, and no prompt or answer text is stored; and the live charts move every
  5 s while an engine reads or answers, and open that history at a click.

### 54. The metrics and the gateway on Windows (user, 2026-12-25)

Covers: R11. Asked by the user after signing in to the web UI on the Windows machine, where neither the charts nor the
live traffic window is available. In this order, unless the user says otherwise:

1. **The observer, with the role it has on Linux** (user, 2026-12-25): the charts (the node's CPU, memory and GPUs, their
   history), the logs and the engines' speeds (`ARCHITECTURE.md`, "The observer on Windows"). OW1 (the trial), OW2 (the
   readings) and OW3 (the role, its pipe and the bff's client) are built. OW4, the MSI installs the service: installed and
   repaired on the real machine, removed and installed again too, the history kept (2026-12-25); left are the node page seen with live figures, a restart of the
   machine and the idle cards' power. OW6, the instances', the manager's and the web service's
   logs through the observer, is built and installed on the real machine, and seen in the log window (user, 2026-12-25); the web
   service's was empty there, so it now has a line at each start and clean stop, to be installed. OW5, the engines' speeds from the log files, is installed there too and records a real
   model's answers; its charts are to be seen in the web UI. Windows gives no temperature of the CPU, the RAM or the VRAM.
2. **The firewall's rules follow the bind** (user, 2026-12-25; before, no package opened a port). On Windows the web service, each
   instance of either engine and, once it is there, the gateway have an inbound rule of Windows Firewall while their bind is
   not `localhost` alone, and none otherwise. The manager (LocalSystem, so no prompt) sets them at its start, which covers an
   install and an upgrade, and at each change of bind or port, a drawn port included; it removes an instance's with the instance, and the uninstall
   removes them all. Private and domain networks and the local subnet only (user, 2026-12-25). Linux is out: its firewall is the
   distribution's. FW1 (`ARCHITECTURE.md`, "Windows Firewall follows the bind") is built for the web service and llama.cpp's instances and
   installed on the real machine (2026-12-25): the web's rule set at the start, moved with the port, gone with `localhost` and after a
   real uninstall. The web UI opened from another computer by the machine's full name (user, 2026-12-25). Left: an instance's rule and the gateway's (built with GW8g) seen from there, and the text
   beside the bind choice in the web UI that says the port is opened (a refusal is only in the manager's log today).
   - Done when: on the Windows machine another computer opens the web UI by address and by the machine's full name, a change of port
     moves the rule, `localhost` removes it, and an uninstall leaves none.
3. **The gateway** (`ARCHITECTURE.md`, "The gateway on Windows (GW8)"; GW8a to GW8f are built). GW8g, the MSI, is an optional
   component with its own checkbox (user, 2026-12-24); `installer\ci\gateway.ps1` passed on the real machine and in CI
   (run 51828001925, 2026-12-25). On the real machine a plain and a streamed request were answered through it by a model on the
   two cards (2026-12-25, 2b32c2ce). GW8h, the switch of engines, is green in CI with a fake Strata (run 51836232685, 2026-12-25). The
   live traffic window and the logs were seen on the real machine in the web UI (user, 2026-12-25).
4. **The defects of the review after the fact** (2026-12-25; the Windows code of steps 1 and 54 had gone in with no independent review).
   Each one test first, reviewed and rerun before its commit:
   - **llama.cpp's MSI carries every library it needs** (`ARCHITECTURE.md`, "The Windows packages carry every library they need (CL)";
     the installed one still lacks LLVM's `libomp.dll` and the C++ runtime). Left: a full `xtask build llama.cpp` and `xtask package`
     with them; CL4, in CI, the engine started on a machine without Visual Studio's files, and whether anything opens the three
     libraries named there; CL5, on the GPUs with the user's yes, the speed with the old OpenMP runtime against the new;
   - on Windows a panic of the gateway is written nowhere: its log file is its own and standard error is not redirected to it, as the
     web service's and the observer's are (`service_log::redirect_stderr`); on Linux the journal has it (read, 2026-12-26);
   - Rust 1.101's clippy reports 69 errors in `pai-core` (seen on Linux, 2026-12-25; 1.100.1 none): to fix before the toolchain goes up;
   - the starter that gives what the installers run as SYSTEM an environment of ours (`ARCHITECTURE.md`, "Machine folders made before
     ours", points 5 and 6; DG7 to DG9): left, its proof in CI (run 51941035055's probe read the log wrongly; mended in d648655a, not run
     again) and the installers installed with the starter on the real machine;
   - before the next release: an upgrade whose package holds a library of an older version than the installed one may leave neither
     (`ARCHITECTURE.md`, CL point 5; read, not reproduced). Recommended there: `REINSTALLMODE=amus` in every MSI, after CI has shown
     the defect, the fix, and that an edited configuration survives it;
   - to be seen on the real machine: the manager, the observer or the web service started again after a failure it reports, which by
     Microsoft's page needs a restart of the machine after the install. The gateway does not do it yet (`ARCHITECTURE.md`, GW8 (1),
     "to change"): first a test that `off` wins over a restart already due;
   - small, in the observer: after a clock set back the live charts go on showing the old run's name and configuration until a start
     passes the old time; one log that cannot be read stops the cleaning of old runs for every instance; in the live charts a previous
     run's log that cannot be read leaves out the current one too, and with no log readable the engines look idle, not failed; a panic in a thread
     apart (`every_minute`) stops the speeds in silence;
   - Strata's speeds and log times (`ARCHITECTURE.md`, "The observer on Windows", (5b), ST4): on the real machine on 2026-12-26 NemoChonk
     started twice in a row, every log line but the launch line had its time, and the user saw both runs in the charts and the
     times in the log window. Left: an observer's restart that counts nothing twice;
   - small, in the manager: a switch held by an installer's record says so nowhere, and requests wait (`switch_round` drops the
     reason): one log line for each hold;
   - on the real machine: a repair cancelled half-way starts again the instances it stopped (`RestartInstancesOnRollback`);
   - without a test: the web's and the gateway's programs in their rules, `unmap_fragment` of llama.cpp's patch 0010, the
     gateway's failed start, the observer's read limits.

- Done when: on the Windows machine the node page shows live figures and their history, the log screen shows the
  instances', the manager's, the web's and the gateway's logs through the observer, the engines' speeds are recorded, a client's request goes through the gateway to an instance, and the live traffic window shows it.

### 38. Strata on Windows: our MSI (S10f) (user, 2026-12-17)

S10 designed 2026-12-23 (ARCHITECTURE.md "Strata as the second engine", section (12)): upstream runs natively on Windows; the
manager finds a machine-wide tree through `HKLM\Software\strata`, runs `strata_<id>` under its own virtual account and stops it by
closing a pipe. S10a to S10e are done, green in one Windows CI run
(51236592484), an instance with a fake server from creation to removal among them: no real engine, model or GPU was seen there. Until
S10f Windows has no supported way to install Strata.

S10f decided (user, 2026-12-25), after step 54: `xtask build strata` and `xtask package strata` on Windows too, our own build from
source as on Linux and not upstream's archives, with the libraries it needs inside the package, and from Strata's newest
release at that moment, not the one pinned today (user, the same day). First the architect's
design, then a trial build with ROCm for the real machine's R9700 cards; the backends and card families follow Linux's. With it
the rule of Windows Firewall for Strata's instances (FW2, built 2026-12-25, one rule per backend; none with a real instance bound to `localhost`, as wanted; to be seen on all interfaces).
The trial build is done (2026-12-25, the real machine): Strata v0.2.44, `gfx1201` alone, with ROCm 10.2.0 of the dist layout and Visual
Studio 18, by the flags of upstream's `terminal/tools/hip/build_windows.bat`: `strata`, `strata-device`, `strata-split-2` in 6.7 min,
NemoChonk's `strata-nemochonk` (target `ncx`) in 1.7. NemoChonk's `Ultra` file then answered sensibly on one R9700 from the command
line, with the HIP libraries of llama.cpp's install beside the engine: 4098 tokens read at 1418 tokens/s, 128 written at 61.6, one
greedy run each, not a benchmark and not in bench.db; up to 22 GiB of the process in RAM. Its server, two cards and `strata` itself
were not run. `strata-device` refuses the processor's
integrated card (`gfx1036`), which Windows lists first, so an instance must be told its cards. The picture readers, `hy4`,
`inkling2`, `q4_lite` and the Terminal compile too, for `gfx1201` alone; with CUDA 13.5.1 the engine (17 min) and its picture reader,
given `CUDAFLAGS=-Xcompiler=/Zc:preprocessor`. Of these only `--version`, `--geometry` and `--families` were run, no model.

Designed 2026-12-25 (`ARCHITECTURE.md` (12), "S10f: our MSI"): one MSI, a checkbox per backend, every compilation Linux makes. The
slices S10f1 to S10f12 and what each needs are in its table: 1, 2, 3, 6 and 7 at the same time, then 4, 5, 8, 9, then CI (11) and
the real machine (12). S10f1 to S10f11 are built (2026-12-26). The full MSI was made from both real builds (1470 MB, under GitHub's 2 GiB a file) and read back: every file, library and licence in place, both engines answer `--version` from it alone. Installed on the real machine the same day (34 s, after the framework's, both through the
starter of step 54), and the first managed instance served NemoChonk's `Ultra` there on one R9700, with the package's own ROCm: 44 s to
the first answer, 300 tokens streamed at 36.7 tokens/s and at 44.8 through the gateway (one run each, not a benchmark, not in bench.db),
stopped by itself in 4 s with the card's memory given back.
**The folder the engine keeps to itself** (`state\<id>\home\Strata`; Strata's `private_files.py` gives it one allow entry, its own account's, so
SYSTEM is denied): seen on the real machine on 2026-12-26, it failed every start after the first. The start now leaves it alone (s10c_46).
Left, read in the code and not run: the manager's removal of an instance (`remove_dir_all` on its state folder) and the uninstall's deletion of
Strata's data must fail on it too. Designed 2026-12-26 (`ARCHITECTURE.md` (12), "The folder the engine keeps to itself"): SYSTEM opens the folder
with its restore and backup privileges just before either deletion. Slices KF1 (the opening), then KF2 (the removal) and KF3 (the uninstall), then KF4
(CI: a fake engine that makes such a folder, started twice, removed, uninstalled). KF1 to KF4 are written (2026-12-26), not installed nor run on a
real folder; KF4's steps and KF1's two `kf1_elevated_` tests wait for their first GitHub run (the user's yes). From the reviews: a state folder nested deeper than the walk's limit
(32) refuses the removal for good; the value of `STRATA_OPENING_SDDL` is pinned by no test; a state folder that is a junction may be refused by
`remove_file` (older than KF2, not tried); an elevated test of the junction through `open_closed_folder`, one that a
panic and another thread are left without the privileges, and `TOKEN_QUERY` dropped if nothing needs it.
Left: of S10f12 the main engine and two cards with a model, the instance's firewall rule, repair, upgrade and uninstall, its log in the web UI. NemoChonk's engine
writes `tokenizer-serve` and `tokenizer-export` beside the model: to be tried where the instance's account may only read (the node's own models folder). CUDA is built and installed but cannot be run here (no NVIDIA card).
Before the MSI is given to anybody: raise the framework's version. The MSI's `FrameworkMin` is the tree's version, 2.99.9, and the tag
of that name lacks S10f3 (4c9d5424), so an installed 2.99.9 would be accepted and NemoChonk would not find `hipblas.dll`.

**S13, one build of Strata for both OSes** (user, 2026-12-25: what Windows builds without upstream's scripts, Linux builds without them
too; designed in `ARCHITECTURE.md` (12), "S13", slices S13a to S13h). Windows gives cmake its own command lines; Linux still runs upstream's `build_hip_linux.sh`, `build_split_hip.sh` and
`build_cuda_linux.sh` and packages through `package_engine.py`, `collect_libs.py` and `verify_pkg.py`. Wanted: the same steps from the same
code in `xtask/src/common/`, the OS differences (compiler, linker, LTO, library closure, RUNPATH, RCCL) as data. It closes two gaps of
Linux: `"ptx": true` missing from the cuda engine's `BUILD.json`, so that the Terminal warns wrongly on a card newer than its families,
and no sccache around nvcc in the cuda build. After S10f4 and S10f5; done when a real build of both backends gives the same programs,
families and package contents as today's method (both built in an Ubuntu container under WSL, which the user allows: user, 2026-12-25; no
GPU is reachable there), and an instance on the Linux node serves a model.
S13a, the reference, was built on 2026-12-26 from 11e81a05 (S10f1 included) in the container: hip builds and packages (`.deb` and `.rpm`).
**cuda compiles and is then refused by xtask, so today no cuda package comes out there**: `strata` keeps the RUNPATH of the build
machine's CUDA folder, since upstream's `build_cuda_linux.sh` asks for `$ORIGIN` only for a shape. S13f mends it with its own command
lines; until then its reference is the programs, the commands and the logs, with no package.
S13b to S13e are in main. S13f: written, its tests green on both systems and reviewed with no defect (2026-12-26), uncommitted in the shared
tree on the Windows machine until a real build is compared with the reference. From its review: a sccache that does not start only warns there
(use `start_sccache`), and no test pins Linux's call of `check_cuda_dist`; the static components' notice is S13g's. In the container the reference is `/work/record-today` and `/work/build-reference`; the
next build goes in `/work/build`, which holds the reference's sccache, so that what did not change is not compiled again (user, 2026-12-26).
The hip package has a smaller defect of the same kind, shipped today: `strata-split-{2,3,4}-amd` have the RUNPATH `$ORIGIN` followed by
the build machine's TheRock folder, which upstream's check never looks at. The package's own libraries come first; S13g sets `$ORIGIN` alone.

S11: done 2026-12-23, with the user's yes: the strata-framework repo is archived on GitHub, its open items carried to 13c, and this
node's leftovers (`/etc/systemd/system/strata.service`, `/opt/strata-hip/`) removed.

- Done when: S10f's MSI, built here, is installed on the Windows machine and an instance of Strata serves a model on its cards.

### 55. The same features on every OS (user, 2026-12-25)

Covers: R15. What Linux has and another OS does not, as known today; the first task is to check this list against the code and
the packages, and to write down for each line how it is closed or why the OS cannot have it.

- **Windows**: the gateway and the live traffic (step 54), Strata (step 38) and its speeds in the observer. No source exists in
  Windows for the temperatures of the CPU, the RAM and the VRAM.
- **macOS**: the manager, the web UI and its service, the observer, the gateway, Strata; `pai` runs llama-server itself there.
  No Mac is at hand: only CI's runner, which runs no model on a real card, so what can be checked is to be agreed with the user first.
- **Linux**, the other way round: the firewall's rules that follow the bind (step 54) are Windows's alone.

- Done when: every line above is closed or its reason is agreed with the user.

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
