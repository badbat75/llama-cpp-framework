---
name: coordinator-playbook
description: How the coordinator plans, delegates and closes steps in this project, and the pitfalls met so far. Use when picking a step, briefing an agent or closing a step.
---

Rules are in `AGENTS.md` and `PLAN.md`. Format of this file: `AGENTS.md`, under "Skills".

## How to

### Briefing a local agent

- Start every brief with the hard limits: which files it may edit, and "do not read or write fe/" (and
  any other folder outside the slice).
- Brief long runs to write their file early, in steps.
- Every fe brief says "always run npm with `--prefix fe` from the repo root".
- The coder's fe report needs `npm --prefix fe run typecheck` (with the linter and format check):
  `npm --prefix fe run build` does not type-check the test files.
- Every designer brief says: stop the stubs you started, no background job to
  wait on.
- Ask the user for real runs one at a time, with the exact command and the expected result; say what you expect before it starts, and when the result differs say so plainly and find out why: an unexpected result is often the most useful finding.
- Read each report's "Lesson for the playbook:" line: add it to that role's playbook as one line, merged with what is
  there, or drop it; prune a playbook past about 200 lines first. Only you edit the skills (AGENTS.md "Skills").
- Check results by the output in the agents' reports, not their summary, and read the end of the log before trusting a run.
- The harness rule (user, 2026-12-15): harness K calls harness K through the `subagent` tool, and harness K calls harness J through the shell. The role agents (tester, coder, designer, reviewer, architect, docs) are K's agents here: they launch through the `subagent` tool, which runs in the background and whose completion is the notification; `opencode run` via shell is only for a harness J agent, never for a K one (harness on harness, and the superseded owner rules of 2026-11-25 and 2026-12-12 said otherwise). A long brief goes in a file (quoted heredoc, `<<'EOF'`) whose path the prompt names, telling the agent to read it first; the prompt is all the context the agent gets, so it carries the goal, the files and what is ruled out.
- Start every subagent with an empty context and a full brief (user, 2026-12-18, repeated 2026-12-22). Resume one (SendMessage) only to rework or recheck what it did itself: review fixes, the rerun of its own slice. The next slice of the same step is a new agent: a resumed one carries its whole context and costs tokens at every turn.
- The role agents run on the session's model (the haiku/sonnet/opus names are the old provider's): pass `model` explicitly when the session's provider is rate-limited and another is approved (user, 2026-12-20: the Z.AI quota blocked every subagent, the local provider's model was approved for them), or when the session's local model is stopped and another model the gateway serves is running (2026-12-21: Swift stopped for NemoChonk, the role agents took `badbat75/NemoChonk-Nano-95B-A7B`). A subagent does not inherit the repo's `.claude/settings.local.json` env: `CARGO_TARGET_DIR` arrives unset, so every cargo brief says `export CARGO_TARGET_DIR=/home/emiliano/.cache/private-ai/cargo-target` (NC1, 2026-12-20).
- After each run check `git status` for paths outside the allowed list before reading the report.
- Give the coder one test file or one criterion group per run, tell it to run the tests and read only
  failing assertions (a working run is never stopped: user, 2026-12-11).
- Bigger slices (user, 2026-11-19): one slice is one useful piece whole (a model profile's estimate,
  manager check and real probe in one tester/coder round), not a chain of sub-slices each with its full
  cycle.
- Start each subagent task with clean context: omit `sessionID` and give a full brief, even when reusing the same role.
  Pass `sessionID` only for directly related follow-ups, such as a rerun or review fixes for the same slice.
- Lighter reruns (user, 2026-11-19): the tester's rerun is incremental; `cargo clean -p` and a full rerun only once, when the slice closes. The end-of-task clean names workspace members only and cleans `CARGO_TARGET_DIR` (here `~/.cache/private-ai/cargo-target`), removing those crates' debug artifacts only: the third-party deps, the release build, the clone, the CMake tree and sccache stay (the user keeps sccache, 2026-11-30).
- Mutants only for security code (the manager's checks and permissions, the bff's guards and sessions,
  what root reads); elsewhere the red-before-green proof is enough. Never accept "mutant equivalent"
  without the input that shows it.
- Never resume a coder on a file while the tester holds in-place mutants of it: the restore copies the old file
  over the fix and both report green (M5g's clock, 2026-12-03). Read the file before the commit.
- Do not call the architect for a small change the user has already decided, even when it touches a trust
  boundary: read the code yourself, decide the minimal rule, and brief the tester. Keep the architect for
  a new component, protocol or permission model.
- A tester brief's every red must be a behaviour the design record decides: a guard not in the record is the coordinator injecting design (S20b-2's `version()` protocol-13 refusal, dropped by the architect), so settle the wire shape with the architect first, and prefer the transport's own unknown-method answer over a client-side gate on a method with no production caller.
- Timing and geometry of a fe slice come from the designer's real-browser measurement, not from a
  reader's inference or jsdom.

### Concurrency

- The local model server, behind the gateway on :8580: up to 4 agents at once (user, 2026-12-09); count the live ones before launching. A tester or docs brief names what it may write (tests and marked stubs only; docs only). If a brief's stub instruction would green the slice's own red list by the stub, brief the error-return stub shape instead and let the tester name the deviation (S17d, 2026-12-14).
- For a harness J run (`opencode run`), if one is ever wanted: never `--standalone` (its private server writes the same `~/.local/share/opencode/opencode.db` as the background service `opencode serve --service` and the two collide, `database is locked`), and a killed client leaves its session RUNNING in the service and editing files: interrupt FIRST (`opencode api session.active` for the ids, `session.get --param sessionID=<id>` for the title, `session.interrupt --param sessionID=<id> --param resume=false`), kill the client, and only then restore files (bb-auth, 2026-11-24; again 2026-12-15: a tester's test files rewritten after their restore). The service log stamps time in UTC; Service log: `~/.local/share/opencode/log/opencode.log`.
- RAM is the other limit: up to three local agents at once, one cargo build, one `fe/` user (pair a
  crate run with an `fe/` or a docs run, not two cargo builds) and a third that builds nothing (a
  review, docs, a brief); never the designer's browsers (the UX check) and a Vitest run together.
- Every commit that touches `fe/` waits for the FULL UX check, green apart from the failures PLAN records as pre-existing (user, 2026-12-17: not a filtered run; 309 states in 3 browsers x `UX_SHARDS` workers): start it in the background as soon as the coder is green and keep the next slice's tester, coder and reviewer going meanwhile (no Vitest run beside it). While a slice iterates, the designer checks only the states it touches with `UX_STATES` (user, 2026-12-17). Brief it as `UX_SHARDS=16 node check.js` from `fe/ux/` under `timeout --foreground --kill-after=30 3300`, not the npm script (a timeout orphans npm's node).

### The tree and the services

- When agents are running, commit only named paths: `git commit -m ... -- PLAN.md`, and `fe/` by path.
- Check `git status` before committing: another session can be editing the same tree. Stage only this
  task's hunks: `git diff -U0 <file>`, keep the hunks that are yours,
  `git apply --cached --unidiff-zero`, then a plain `git commit` of the index.
- The real service on 23601 is read-only for agents (user): never submit the real sign-in form; a save,
  switch or run verb on it needs the user's go-ahead.
- To check that the installed engine can load an architecture, read its libraries, never a run:
  `strings /usr/lib/private-ai/libllama.so.1 | grep -o 'inkling[a-z0-9_]*' | sort -u` (the arch key, e.g.
  `inkling2_loop`) and the same in `libmtmd.so.1` for a vision projector (`inkling2v`); `llama-server`
  itself carries no arch names.
- A model's tensors and sizes: the manager's `ModelInfo` over D-Bus (the profile id; the answer's
  second element holds `(name, bytes)` pairs), no header to parse. By hand instead: string lengths
  are **u64** (the engine's reader and `crates/core/src/gguf_shape.rs` read u64 at v3, whatever the
  spec says), counts `n_tensors` then `n_kv`, and a string array (`tokenizer.ggml.merges`) seeks per string.
- `~/.config/opencode/opencode.json` has no writer today (`pai` only keeps `OpencodeBaseUrl` and
  `OpencodeApiKey` in `server@<id>.ini`, and llama-server runs with no `--api-key`): a new model needs a
  hand-added entry under the existing provider (it inherits that provider's `baseURL`, no endpoint of
  its own) whose key is the model's SERVED name, what the gateway lists on `/v1/models` (the
  placement's display-name), not the section id; `limit.context` is the per-slot context
  (`ctx-size` / `parallel`); a reasoning model's entry also declares the levels its chat template
  accepts (`capabilities.reasoning.effort`) and a default among them (`settings.reasoningEffort`, the
  Swift entry's pattern): unasked, OpenCode sent `medium` and llama.cpp answered 400 `reasoning_effort
  "medium" is not supported by the chat template` (NemoChonk accepts low, high, max; 2026-12-20).
  Edit it only on a temp copy (parse, the diff holds the intended keys alone, the shape against the
  docs), then replace the real file and check `opencode models` still lists the model (user,
  2026-12-20: a json.dump rewrite adding a model variant, xhigh, had broken model resolution for every
  session).
- Switching the model an instance serves (llama.cpp): `pai instance-profile placement` refuses
  `enabled` (it is the model's own); the toggle is the D-Bus verb the web UI's checkbox uses,
  `busctl call --system org.privateai.Manager1 /org/privateai/Manager1 org.privateai.Manager1
  SetInstanceProfileShadowEnabled ssb <profile> <entry> <true|false>` (permission `configure`), one
  call per entry (the old model off, the new one on), then `pai --instance <id> control start`, which
  regenerates `models@<id>.ini` from the enabled entries and loads on the first request (router mode).
- :8580 is the gateway (`pai-gateway`, `Bind = all`, `/etc/private-ai/gateway.ini`), not an engine: it
  fronts whichever engine serves each model (Strata or llama.cpp), OpenCode's provider URL
  `https://ai.badbat75.com/llm/v1` is that :8580, so what it serves is what this session and every agent
  run are built on. When a trial misbehaves, read its journal before the instance's, `sudo journalctl -u
  private-ai-gateway`: one JSON line per request (status, outcome `done`, `refused` or `client-closed`,
  the backend, user agent, `first_byte_ms`) tells a 400 from a client that gave up in a long prefill.
- A served model that feels slow, or `sched_graph_realloc: graph reallocation` lines in its journal
  (INFO, they cost nothing): measure first (optimize-preset section 4, "First look"); on 2026-12-20
  the CPU expert layers were why and the mmproj held two layers' VRAM. `mmproj`, `model-draft` and
  `spec-type` are the model profile's own keys: the web form saves them through `UpdateModelProfile`
  over D-Bus with python-dbus (`ssa(ss)a(ss)s`: profile, engine, the record's neutral values, every
  key of the section, one left out being dropped, and the revision, the section's raw text in the pool file).
- Profiling the running engine's host side works with `sudo perf record -F 199 -p <pid> -o /tmp/opencode/<name>.data -- sleep 20` (kernel perf_event_paranoid = 4 blocks non-root; sudo is passwordless on this node; sampling is passive, under 2% for 20 s, no heavy callgraphs): OpenMP spin-wait (`kmp_flag_64::wait` + `__kmp_hardware_timestamp`) can be 85%+ of the thread samples without being on the critical path (2026-12-21, NemoChonk: 12 threads at 60% CPU during decode were all spin; the real critical path is the `rocr` signal-wait samples, i.e. the GPU). The manager's journalled llama-server timings shift by one awk field between `eval time =` (ms $20, tok $23, t/s $30) and `prompt eval time =` ($21, $24, $31): dump the raw rows and eyeball them before aggregating.
- After a review, `ps -eo pid,etime,cmd | grep stub.py` and stop the orphan stubs by pid; `TaskStop` an
  agent whose task is still "waiting on its own background work".
- After a crash, a resume or a compaction, run `ListAgents` for a second copy of your own session before
  resuming agents, and settle with the user which one coordinates (one active session per chat). A copy
  stopped mid-slice leaves its coder's half-written code: brief the next coder to tell the tests from the
  production code in `git diff` first.

### Closing a slice

- Deploy (the standing go-ahead, `AGENTS.md` "Actions with real effects"): once no agent builds, run
  `xtask build framework`, `xtask package framework` and `xtask install` with the framework's four
  `.deb` files as arguments (a bare `xtask install` reinstalls llama.cpp too, whose prerm stops every
  running instance: user, 2026-11-24, "the running instances should not be touched"; name the
  explicitly versioned newest four, not a `dist/private-ai-framework-*-*.deb` glob, which feeds older
  versions in `dist/` too and lets the cli postinst fail with "reports '2.99.6', the package is
  2.99.1", 2026-12-21), then check
  `systemctl is-active private-ai-manager private-ai-bff`, `/` 200 and `/api/instances` 401 on :23601, a
  CSS rule or route the slice added, and that the gateway on :8580 still answers. Report it in the slice's
  message. With another chain's uncommitted work in the main tree, deploy from a detached worktree of the
  commit, copy `build/linux/config-build.toml` into it, and build there: it shares the build root (only
  the workspace crates recompile) and never packages the dirty tree (2026-12-21).
- At every commit and every deploy, before reporting, fill the free slots (user, 2026-12-11: "è lì che ti
  perdi"): count the live OpenCode runs and Claude agents, then launch the next independent slices of
  `PLAN.md` (tests, coders up to 4, a designer's brief, an architect's design), avoiding crates or fe/
  files another chain is editing. A deploy is never a pause.
- The roadmap page (user, 2026-11-21): https://claude.ai/artifact/9UmGaM7x8X9R34PKZKiK1P (private; a new session reads it with the Artifact tool's `read`, its source in the old session's scratchpad, and republishes to the same `url`). A slice start marks it "In progress" on its PLAN.md item and moves its card to "Now" in the same turn, then commits and publishes; a slice commit removes the mark, moves the card to "Just closed" with the hash, puts the next in "Now", redoes the dates from the pace and the "Status as of" line.
- Sections mean status (user, 2026-11-21): "Just closed" only done cards, newest first; "Now" only what an agent is working on; "Next" only work not started. A card move updates EVERY place that names its state: the card's chip, the "Now" heading line and the slice's other cards. At each step close, or when the user asks, audit the whole page against `PLAN.md` and `git log` (a read-only agent) and fix every gap.
- Documents kept current at every closed slice, beside the roadmap: `docs/flyer/product-sheet.html` (the product vision for prospects: change it only when a capability is added or dropped, it keeps the generic "in development" footnote) and `docs/architecture/infrastructure.html` and `system.html` (the TARGET architecture: every accepted design drawn as the system, a short "Built today" note under each figure, only proposed designs dashed; user, 2026-11-22). A new service, account, port, route, method, package or file goes into the architecture pages (the `architect`, with `ARCHITECTURE.md`); a new capability goes into the flyer (the `docs` agent). Say in the commit which of them changed, or none. Their published previews (private), republished from the repo file after each change and in the same turn as the commit that changes the file (the docs site publishes only `docs/*.md`, `architecture/*.html` is 404 there, so the previews are the only rendered copy the user reads): flyer https://claude.ai/artifact/YWeQJxnxL67EqBDb1jdnYp, infrastructure https://claude.ai/artifact/3CoviYjx7ToXCnaAxACzm9, system https://claude.ai/artifact/E964mpfjYWoU5jToTUprJ3 (from a new session: publish with `url`).
- Every decision the architect writes or the user takes (a ruling inside a slice included) goes into
  `PLAN.md` (the step it changes, its order, its open questions) and is committed with `ARCHITECTURE.md`
  in the same turn; then the `docs` agent updates every page that describes the changed design
  (`docs/architecture/*.html`, `AGENTS.md`, the READMEs), marking proposed designs as proposed and built
  facts only as built (user, 2026-11-22).
- When the user states a requirement or changes one, put it in `PLAN.md` in its place in the order (with
  the user's date and words) and commit it in the same turn, without asking; recompute the roadmap dates.
  When it touches a component, protocol, identity, trust boundary, deployment or packaging shape, brief
  the `architect` in the same turn to record it in `ARCHITECTURE.md` (and in `docs/architecture/*.html`
  once built). Tell the user in one line what changed in each.
- Never block the work on a question: a questionnaire waits for the user and stops the turn. Launch the
  next slices first, then ask; a go-ahead that only gates an optional check goes in the slice's message
  as a note, not as a blocking question, and the work carries on without it.
- A forwarded incident summary can flatten two occurrences into one: read each occurrence's own journal
  and kernel line before briefing or writing (2026-12-20: 13:51:51 had no `restoring parked conversation:`
  prefix and a SDMA1 / `0x00941C51` fault on another PCI slot; 14:05:16 was SDMA0 / `0x00A01A31`).

## Pitfalls
- Services active and web 200 after a deploy do not show the bff sees the installed engines: Strata was invisible on the node for days (2026-12-17); after a deploy that touches engines, also open a Strata page in the web UI or read the bff's engines through a test, not only the unit states.
- A test-only slice still needs `cargo clippy -p <crate> --all-targets -- -D warnings` in its report (an unused test binding broke pai-core's clippy on main, 0a8d4d81, fixed in c228bd42): ask the tester for it when no coder runs.
- pai-core's `redirect_lint` scans every crate's tests (a `TempDir::keep` in pai-manager turned pai-core red twice: 66be66c5, and 2b82ad9d's seam helper): EVERY Rust test slice, in any crate, ends with `cargo test -p pai-core` whole in the tester's rerun, named in the brief; a filtered pai-core run does not count.
- A deploy is installed only when `xtask install` says `installed (reinstall)` and `/usr/libexec/private-ai/pai-manager` has the new time: a llama-server outside the services makes it stop with `ERROR: stop them first`, while the chained command still ends with the services active (2026-12-17).

- A key added to a `checks.rs` key list (PLACEMENT_KEYS, the web lists) is also read by `pai-app`'s `ModelProfile` and `render_section`: brief the tester and coder for `pai-app` too, or the full suite reds after the commit (brief 94, 49f6f740).
- Every Bash tool command line starts with the harness preamble, which holds `while :; do`, so a `ps | grep 'until \|while '` hunt for wait loops matches every background shell, the coders' launchers included: find a wait loop by its own text (`until ! pgrep`), and check a PID's children (`ps --ppid`) before killing it (2026-12-12: two coders' launchers killed, the coders survived but sent no exit line).
- Slipped three times on 2026-12-11: a coder started with `&` (even `( ... ) & disown`) inside another command; it must be its own `run_in_background` call, and a deploy command holds build, package, install and checks only, never a `cargo test` (the tester's job).
- Never wrap `opencode run` in `timeout` (user, 2026-12-11: a working coder is not stopped); a stuck one shows as a log that stops growing. Killing the wrapper kills opencode too.
- Never run `xtask build framework` while a web slice has uncommitted fe/ work: it runs `npm ci` (reinstalling fe/node_modules under the running coders and testers) and embeds the working tree's half-done fe/ into the bff; deploy only when fe/ is clean (2026-12-09).
- A wait loop on `pgrep -f "<pattern>"` (a title, `node check.js`) never ends: its own shell's command line holds the pattern, so pgrep matches itself (lost hours on 2026-11-29 and 2026-12-08); wait on the PID (`while kill -0 <pid>`), on the task notification, or use `"[n]ode check.js"`; never `kill` a `pgrep -f` match blindly.
- A slice that changes a wire shape across three or more crates (UL1b: manager, both transports, both clients, bff, cli, app)
  took six rounds: split it per crate group (manager and its transports; the core clients; bff, cli and app), each with its own
  Done when, and list in the brief every call site of a changed verb or refusal (grep them first), or the coder fixes only the ones it finds.
- Before dictating an order of manager calls in a brief, read the manager's refusals for each call: IP7f's "entries before models.ini" was refused by add_instance_profile_model (no-model-profile-named), and a fake that accepts what the manager refuses hides it (2026-11-29).
- `git add <paths> && git commit` commits the WHOLE index, including a file another agent staged (a `git rm`): IP6d's commit carried IP4f's deletion of crates/bff/src/instance_profiles.rs and broke main. Commit with `git commit -- <paths>` (only those paths) and check `git show --stat HEAD` before pushing (2026-11-29).
- A growing log is not progress; the vitality check (user, 2026-12-13) is on files: from 30 minutes on, check that a live agent's Write and Edit calls land in the repository (`grep -oE "(Write|Edit) [^ ]+" <log>`, `git status`, `git diff --stat` of the files its brief names). One that produced anything is left alone (IP6c's coder made 91 reads in 85 minutes and wrote only a package.json in a private /tmp copy; 22D4's read for 1 h 40 min and only added strings, looping on the same brief section after a context compaction). One that reaches its SECOND compaction with NOTHING produced has lost the task: stop it and split the slice (one file or one criterion group per brief), relaunching fresh with exact paths and lines and a first step "run these red tests, then edit this file". Brief a front-end coder on a large module to work in the repository, to start writing within 10 tool calls and to read only the line ranges it needs (2026-11-28).
- An agent's `python3 - <<EOF` rewrite script can outlive its opencode run, spinning at 100% CPU with no reader (regex backtracking): the liveness check lists `ps -eo pid,etime,pcpu,cmd | grep 'python3 -$'` too, and kills such orphans by PID once their run has ended.
- An interrupted `xtask install` of llama.cpp leaves dpkg half-configured and `apt-get` then refuses on the `Breaks:` between the engine and its runtimes; `sudo dpkg -i` of the engine, rocm and cuda debs together repairs it (2026-11-26). Before installing a new engine, check `ldd /usr/bin/llama-server` and the ggml libraries for "not found" in the staged tree.
- An OpenCode run that ends its report and then prints `waiting for 1 background job` never exits (2026-11-25, twice): read its report from the log, kill the run by PID and start the next agent of the chain by hand (the `&&` chain stops on the kill). Briefs say: every command in the foreground. And `opencode run` with no `--agent` is the coordinator's own role: it delegates to a subagent and waits on it (2026-12-14, two tester runs lost that way, killed at exit 143): always pass `--agent <role>`.
- A designer review that names a CSS fix as a guess ("try X", "about 7rem"): ask the designer to measure it first by injecting it with `page.addStyleTag` in its three browsers, then brief the tester with the measured CSS (2026-11-24: 22D4 D5 to D8 took four tester-coder rounds, D7's untried `contain: inline-size` broke the text).
- A slice that adds a server or model profile key: before briefing, list every surface a user sets it from (the web UI form, `pai`) and queue each one missing in PLAN (2026-11-24: GT1 built `RocmHostMemoryGtt` without the Server page field; the user had to ask).
- `server@<id>.ini` and `launch@<id>.ini` are `0640 root:private-ai`, and the first can hold `OpencodeApiKey` (so can `~/.config/opencode/opencode.json`, a provider's `apiKey`): read them with `sudo` and `grep -vE "Key|Token|Secret"` (or key-scoped), never whole (2026-11-24: a full read showed the key in the session output).
- Trouble with the local model (the engine behind :8580 stalls, out-of-memory, cut OpenCode runs) is handled here since strata-framework was archived (2026-12-23): journal and engine log first, `docs/strata.md`, then the upstream issue; never a restart of Strata without the user (user, 2026-11-24).
- A layout request ("a minus beside the status") can be read two ways; before briefing the tester, show the user the designer's layout as an ASCII preview in AskUserQuestion and build only on a yes (2026-11-24: 22D2 put the minus on the profile page, the user meant the list rows, a whole slice redone as 22D4).
- The liveness check sees only OpenCode runs and stubs in the shell; a Claude subagent (designer, architect, reviewer) is invisible to `ps` and to TaskList. Its notification "is waiting on its own background work" means a command of its own still runs: note the time and, at the next check, stop it with TaskStop if it has not reported within 30 minutes (2026-11-24: a designer sat 11 h 50 min on a hung command, unnoticed).
- Swapping an engine patch (e.g. testing an upstream PR for one of ours): the build clone carries every patch as uncommitted changes, so its `git status` is never empty; the check is per-file (the swapped patch's file clean), the old patch must leave `patches/llama.cpp/` entirely (a patch applying in neither direction is FATAL in `common/llama.rs`), and it must be reverted in the clone by hand before `xtask build` (HEAD on the same tag means xtask reverts nothing). A ref build (`--revision bNNNN`) whose patch no longer applies there: 3-way-merge it in the clone by hand (`git apply --3way`), park the patch file out of `patches/` for the build and restore it right after, and save the refreshed diff (`git diff HEAD`) for a future refresh; pipe the build through `tee <log>`, not `tail`, or the "Applied patch" lines are lost.
- Brief an OpenCode run from a file (`"$(cat $B/<name>.txt)"`), never backticks or `<...>` in a double-quoted argument (run as command substitution, the run dies before it starts). Give the local tester on the manager's huge test files an exact checklist of file, line and expected value.
- Exit code 0 does not mean the agent finished, and an agent whose context fills wanders: the local
  model may write a tool call as plain text (`<tool_call><function=bash>...`), taken for the final
  answer with the work half done in the tree (rerun the same brief, telling it to read the uncommitted
  diff first), rewrite files outside the brief (two `fe/` tests, once) or, at a compaction, lose the
  task and write an unrelated file at the repo root.
- A rewrite of a skill by the local model invents facts (names of files and functions that never existed,
  a false lesson about the tree): have an independent agent grep every named path and identifier before
  committing it, and give the correction to a Claude agent.
- A tester proving a flake fix may start CPU burners (16 `while :; do :; done` loops, its playbook's load harness) and leave them spinning beside Strata: say "no synthetic load" in follow-up briefs, and on a liveness check stop leftover burners by PID.
- An `opencode run` whose log has not grown in 15 minutes and that has no child process (only its `opencode-pty` daemon) is waiting on a model request that never comes back, while Strata serves the other agents (seen twice on 2026-11-28; the request never reached Strata). Stop it by PID with its children, and restart it with a brief to finish from its partial edits.
- A subagent that fails at once with `Model unavailable: <provider>/<model>` or an HTTP 502 from the provider: the model id it defaults to is stale (2026-12-14: the provider was renamed `llama.cpp` to `badbat75`, and the config's model list had drifted from what the endpoint serves). The models tool's `active` is not a reliable indicator; query the endpoint's `/v1/models` for the model it actually serves and relaunch passing that as the subagent's explicit `model`. `no instance of this node serves this model` is a different failure: the local instance serving that model is down (`systemctl is-active strata@0f902a3d`): start it, wait until the engine serves the model, then launch (2026-12-21, two launches lost).
- With several chains in one tree, one agent's `git checkout`/`restore`/`stash` of a shared file wipes another's uncommitted slice (IP6c lost its page on 2026-11-28, cause not traced). Every brief for a parallel chain says: never run `git checkout`, `git restore`, `git stash` or `git reset`.
- A Claude subagent that put a run in the background can wait forever on a process already gone: on a liveness check, compare its output mtime with ps and tell it to run in the foreground, or stop it and give its files to a fresh one.
- A slice that bumps LLAMA_CPP_REVISION stays on a branch until the engine's install go-ahead: the framework then requires that engine.
- A review fix is briefed tester first, coder after: briefed together, the code lands before the red.
- A web slice that touches `fe/src/index.css` breaks frozen-sheet pins in files its brief does not name (GK2a broke HearthH2b H2b.3 on main, 2026-12-10): the tester's rerun before the commit takes every sheet test (`src/Reflow.test.ts src/HearthTokens.test.ts src/Hearth*.test.ts src/ListColumns.test.tsx`), not only the slice's own files.
- Source pins in xtask tests: `run.find(needle) < Some(boundary)` goes vacuous when the call is renamed (find returns None, None < Some is true), and an include_str needle that is a prefix of the renamed call stays green either way; pair ordering pins with an existence assert on the same needle. `util::output` returns an already-trimmed Option<String> (no extra .trim), and `common::components` is cfg(unix): a version.rs helper reusing it is cfg(unix)-gated with its tests or the Windows type-check reddens (E0432).
- A worktree check of a commit (`git worktree add` in the scratchpad) must use its own `CARGO_TARGET_DIR`: on the shared one it leaves a pai-core built with the worktree's `CARGO_MANIFEST_DIR` baked in, and once the worktree is removed every binary of the real tree prints raw string keys (2026-12-11, cured with `cargo clean -p pai-core`).
- A long check's elapsed time and a truncated tail are no death proof: `fe/ux/check.js` prints nothing until its last `summary:` line, so read the summary and the file's mtime before declaring a run dead and restarting it; a restart whose `timeout` orphaned `node` then doubled the next run (2026-12-14).
- A slice's last change after the tester's rerun (a check.js state fixed after a UX run, a test amended) needs another whole-suite rerun before the commit: 239246b8 went in with U17e.16 red because the rerun predated the check.js fix (2026-12-15).
- A layout criterion needs a measuring probe (rects, Range over one character), and the probe must fail when it measures nothing; jsdom tests and text waits pass on a 0 px gap. Gate count rules on the measured layout, not on the width (87a).
- Before a brief names a key for a wire answer, grep the answer's existing keys (the bff's delete answer already had `kept`, the in-use list; S8d8 used `strataKept`).
- When an agent waits for another's file, tell it when the other is done: two testers sat in loops on a finished change (2026-12-23).
- pai-manager's lint tests scan every crate: a change to pai-app's fakes or pai-core reruns `pai-manager --lib` too.
