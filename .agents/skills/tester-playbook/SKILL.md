---
name: tester-playbook
description: How the tester writes reliable tests in this project, and the pitfalls met so far. Use when writing or debugging tests.
---

Rules are in `AGENTS.md`. Format of this file: `AGENTS.md`, under "Skills". The test topology (unit tests,
the isolated e2e phases, `PAI_TEST_ISOLATED_BOUND_MS`) is in `crates/README.md` "Tests": read it once.

## How to

### Before you start

- Keep `CARGO_TARGET_DIR` set; when empty export the shared `~/.cache/private-ai/cargo-target` (the
  `build/linux/cargo-target` fallback exists and is warm since 2026-12-14). A cold dir is ~8 min of
  compiles, not a hung test. Say which dir a run used.
- `pai-app`/`pai-cli` need `PRIVATE_AI_LLAMA_CPP_DIR` = the recorded build root's clone (`llama_cpp_dir`
  in `build/linux/config-build.*`), else `build.rs` dies on `llama-arch.cpp`, reading as a broken check.
- Check a reported red against the checkout (`ls`, `git log`, `grep -rn <test-name> crates`): a file, commit or test that is not here is not this session's red. Report the mismatch.
- A branch-absence pin needs a fixture that still reaches the branch after the change (S22: add-none an empty pool, names-failed an only-unnamed pool), and a filter dropped from a shared list flips every suite whose fixture assumed it: sweep all of `fe/src` for fixtures reading it before reporting, the brief's file list is not the fan-out (2026-12-15).
- An amend list is a hypothesis, not a census: run the slice's command once before amending and count the reds; an exact select-options pin in a neighbour test of a named file is the red the list misses (S22's fourth, 2026-12-15).
- Name a test by the brief's criteria number with the brief's prefix (`16 17b.9:`); a defect from a review of a closed slice carries the review's label at the END of the title (`(17b review D2)`).
- Ad-hoc scripts: `timeout 120 python3 -I - <<'EOF'` from the repo root, plain string edits anchored on exact text that abort unless `count == 1`; name scratch files with `$OPENCODE_SESSION_ID` (`/tmp/opencode` is shared).
- Write logs of a long run to the session scratchpad the environment block names (Claude Code) or `/tmp/opencode/$OPENCODE_SESSION_ID` (OpenCode), never elsewhere under `/tmp/claude-1000/` (the scratchpad sits there; its siblings are shared) or the cargo cache: 529 stray logs had piled up there by 2026-12-11.

### Running Rust tests

- Map a slice with `cargo test -p <crate> --lib --no-fail-fast` (`--no-fail-fast` BEFORE `--`); write the log to a file, grep `test result|Running|^error|panicked at`, judge from the output, never the exit code; take the counts from the `^test result:` lines and the reds from `^test .* FAILED` only, never the bare word `failed`, which also matches test names (`m4e_a_failed_set_aside...`). A spawned subagent session has `/tmp/opencode` but not its `$OPENCODE_SESSION_ID` subdir: `mkdir -p /tmp/opencode/$OPENCODE_SESSION_ID` before the first log write, else the whole command fails on the redirect. The bff route families live in `crates/bff/tests/*.rs`: there the signal is `--test <file>` and `--lib` is only the compile check. Pin a fe select option by its textContent, never by its value: the option/value encoding is the coder's. jsdom lowercases attribute names: a label pin reads `getAttribute('for')`, never the React prop name `htmlFor`, which reads null. A bff refusal pin on a verb that answers the same error variant for two causes (e.g. `NoInstanceProfile` for a missing target and a missing source) must pair the variant with the name it carries, or the two collapse into one test.
- One positional filter only; more go after `--`. `--test <file>` reaches an integration file (repeatable); `-- --exact` needs the FULL path (`tests::<phase>`, `<module>::tests::<name>`), take it from `-- --list`; prove a test exists with `-- --list | grep -c '^<name>:'`.
- A family of e2e phases runs in one go with a bare word (`--lib -- ip3c`): each phase is its own isolated `#[test]` and prints its own first panic. Give the phase's `#[test]` the slice or module word so the filter reaches it (a module filter does not reach `tests::<name>`).
- `xtask` is a bin-only crate: `cargo test -p xtask [filter]` runs its unit tests bare (`--bins` is needed only when a crate has both a lib and a bin target); `linux/` and `windows/` compile on their OS only, so say which OS can prove a pin.
- A run with no `Compiling <crate>` line may judge a stale binary: force a rebuild when a result looks odd.
- Load-sensitive (red in a full run, green solo): manager D-Bus phases, the GPU-probe flooding test, `a_device_block_on_stderr_is_read_too`, any phase whose child spawns llama-server (`tests::instance_launch_e2e`), `isolated`'s grandchild test, the bff's 20 ms write-limit test. Rerun solo; report as pre-existing with the solo green. A D-Bus red whose panic is a zbus `TimedOut` is load; a red in ~1 s is an assertion.

### Where Rust tests live

- Unit tests: a `#[path = "<module>_tests.rs"] mod tests;` sibling (or an inline `mod tests`). Unit tests must not reach `paths::` or anything that resolves the data root: the phases' redirect is process-wide.
- E2e phases: `pub(crate) fn <phase>()` in the module (or a `src/tests/<file>.rs`), registered in the SAME edit in `crates/<crate>/src/tests/mod.rs` as `#[test] fn <name>() { isolated("tests::<name>", <path>) }`. A probe that redirects the root goes through `isolated` too, never a plain `#[test]`.
- Manager: `manager/service_tests.rs` is a child module of `service` (calls private machinery directly: take the cheapest seam); transports in `manager/dbus_tests.rs`, `manager/pipe_tests.rs`; client phases in `src/tests/dbus_client.rs`, `pipe_client.rs`; convergence in `src/tests/convergence.rs`. A D-Bus phase's `#[test]` carries `#[cfg(target_os = "linux")]`. Pin a manager verb over all three transports.
- A new `src/<name>.rs` holding tests needs `pub mod <name>;` in `lib.rs`, else nothing runs and the filter reports green with no test named.
- bff: `crates/bff/tests/*.rs`, each file with its OWN fake `ManagerClient`.

### Proving a red

- A test that does not compile is no red. Write a throwaway probe first (call it a probe in the report).
- A changed SIGNATURE: add the smallest production stub (`let _ = new_arg;`, marked `// <SLICE> STUB`), amend every call site, run clippy (`-D warnings`). A manager verb stubs `ManagerError::Io(ErrorKind::Unsupported)`, a `ManagerClient` method the trait-default body (`ClientError::Other(...)`), no wire stubs; a new subcommand stubs in the existing file. A new manager-verb stub called only from tests needs no `#[allow(dead_code)]`: `pub mod manager` makes the pub method reachable. A wire stub's parse arm makes a missing-arg parse test green BY THE STUB: name it a day-one guard; keep PROTOCOL un-bumped so the protocol pins carry the red.
- A phase prints only its FIRST panic: put the pin naming the RULE first, on a verb that already exists; report the later pins of a phase as BLOCKED, not passed. Judge a red by the CHILD's panic line, never by the `isolated.rs` wrapper's exit.
- One test per criterion. An ABSENCE rule is a day-one green guard; a stub that answers the expected value is green BY THE STUB: name both kinds in the report. A test the coder must edit pins more than one that merely passes. For a verb whose refusals are all write-free checks, dropping a check is caught per-key but swapping two is not, unless one fixture fails two checks at once. A new `Action::Tune` verb must also be listed in the AU1 gate test (`au1_instance_profile_entries_ask_tune`): feature tests run under an allowing fake authority and pin no gate. A parse test asserting only BadRequest cannot tell a new method's arms from the unknown-method fallthrough (deleting the arms stays green): pin a new method's parse through the end-to-end round trip or assert the core is reached.
- Read an existing pin for teeth before building on it: `Strings.t(key)` against the same file is a tautology (use a literal); a text pin must cut production at `"\n#[cfg(test)]\nmod tests"`, else its own literals satisfy it.
- A defect fix that adds a flag to a command builder an exact-list test pins: extend the pin in the same change with the expected value computed independently from the fixture, or the stale pin re-locks the defective argument list and stays green (NC2, 2026-12-21).
- xtask's `strata/*.py` wrappers carry no test pins: a green `cargo test -p xtask` rerun proves no regression, never a wrapper's behaviour, which only the real build proves (NC2, 2026-12-21).
- Assert an observable where the name is free (a suffix, a pattern); compare trees by the NAMES that differ, never a whole `Vec<(name, bytes)>`; pin key SETS, not JSON key order.
- Vacuous fixtures: a value equal to the default proves nothing; swap it for one no default can produce and assert the swap applied. A refused rerun-helper or a fake that accepts what the manager refuses greens the defect.
- An absence criterion ("no X when Y") is vacuously green day one unless the same test carries a positive control that is red today; name the control's block in the report.
- A shared mapper reached through a per-form flag needs one refusal test per form: a one-element ride list pins no order, and a success-only form leaves its failure closure's wiring free to rot.
- A clap `requires` pin pair leads with the positive parse pin: the refusal pin passes vacuously today, an unknown flag also answers `is_err`.
- Satisfiability: a scratch copy (`rsync -a --exclude build --exclude .git --exclude dist --exclude node_modules`) with its OWN `CARGO_TARGET_DIR` (strings dirs are baked in by path), a faithful stub applied by script, the slice's tests green there. Report as "seen in a scratch copy", `rm -rf` it before you report.
- To show a later pin's teeth, gate the earlier block (`//` prefix or `if false { // X-PIN-BEGIN`), run, restore from a copy and prove with `cmp -s` and `git diff`.
- A mutant built from a COPY of the repo leaves pai-core artifacts in the target dir pointing at the deleted copy, seen by everyone as false "not in cli.toml" reds: after removing the copy, `touch crates/core/src/strings.rs` in the shared tree.
- Mutants: a script that backs up, applies ONE exact snippet, runs one filter, restores with plain `cp` (never `cp -p`) and proves it. Bash: `set -uo pipefail` and `|| true`, never `set -e`. Run source mutants in the background with a log; prove the restore against the pre-mutant `sha256sum` or `git diff`. No `test result:` line means a compile death, not a kill. Run no other cargo on the crate meanwhile. To prove a test-only slot (a fake's `fail_connect_with`) pins the real path, break the production arm with a mutant and watch the pin red.
- Format only your files: `rustfmt --edition 2021 <files>`, then `cargo fmt -p <crate> --check`. Never a whole-crate `cargo fmt` over other roles' uncommitted lines.

### Manager fixtures

- Seed instance profiles through their verbs (`create_instance_profile`, `add_instance_profile_model`, `set_instance_profile_model`); seed `models.ini` with `std::fs::write` (a served write refuses placement keys and `[*]`). `instance-profiles.ini` is `[<p>]` plus `[<p>/<m>]` entries; the entry suffix IS the model profile id.
- A record section names its profile with `InstanceProfile` (a `ServerProfile`-only section is legacy and is not seen by the delete guard); give it `Port = <n>`, else its display name is a degenerate `llama.cpp :`. Display names (label, else `<engine> :<port>`) appear in refusals, never ids.
- `FakeService::running` decides fit and `instance-running`: keep an instance that must fail fit or be removed OUT of it. `core(true, &[])` answers Active for every id.
- A revision-checked write takes the text of the file IT rewrites (`set_instance_profile`: the pool; `set_instance_address`: the record). A served verb's only authorization is its `authorize_as` line.
- A "drift asks `status`" pin needs an `applied` record AND a pair that moves: `render_failures()` first, then `write_applied`, then the write.
- The gw2d fixture seeds both instances from ONE shared render (`seed_renders`), so `pair_digest` is equal across ids: a test needing two different digests builds the second (`moved_pair_digest`), never a render move.
- `acting_for(..)` clones the stream: `drop` every bound acting handle before `hang_up`. Keep the connection a bus thread returns (`let _server = ...`, never `let _ =`), else every call dies `Broken pipe`.
- Bus answers: raw `call_method` + `OwnedValue`; `a{sv}` decodes as `BTreeMap<String, OwnedValue>`, values via `try_clone().downcast::<T>()` (a `String::try_from(&Value)` silently answers `""`). zbus signatures have no separators (`a(ssas)`). A `DBusError` derive variant maps onto `#[zbus(prefix)]` as `prefix + ident.to_string()` (zbus_macros source), so a new fake error variant needs no `#[zbus(name)]` unless the wanted name differs from the ident.
- A wire shape change (a verb's args, a row's fields) leaves stale copies in EVERY phase file: grep the verb and the signature across `crates/` before the run. The `Instances` row is pinned in `client/dbus_tests.rs`, `manager/dbus_tests.rs` (two blocks) and `src/tests/dbus_client.rs`; the pipe row is JSON (pin the VALUE).
- A new field on a shared struct reds every literal in other crates: `grep -rn '<Struct> {'` and run `cargo check --workspace --all-targets`; list the sites.

### bff, CLI and fakes

- A trait method with a default body gives a fake no compile red: the pins red at the ROUTE. Override it in the fake so it RECORDS the call (exact call-list pins compare the whole log) plus a `<verb>_fails` setter.
- An unrouted path answers 404 with an EMPTY body (`not JSON (EOF ...)`): a 404 pin must assert the keyed body.
- Set `Live` cells (`call_pause_ms`, `call_lost`, ...) after the router is built; pin elapsed both ways.
- A fake's writes land in the MANAGER's shape (an entry rewritten in place), else hash pins green by the fake.
- Keyed refusals: `assert_error_field` for non-422 statuses; the strings key `api-<key>` with `{0}` tells you `args` is not empty. A sign-in opens a connect: pin "nothing asked" as a delta after it.
- A CLI test cannot capture stdout: spawn `current_exe --exact <path> --nocapture` with a marker env var and assert the child ran `1 passed`. Pin a printed line by its strings KEY (`!line.starts_with(key)`).
- A new CLI verb or flag reds at clap's parse: that is the expected red; keep parse pins separate from call pins. A top-level `Command` also joins the list `crates/cli/tests/pai_binary.rs` pins.
- Shared fakes (`server_control::fake`) mirror the manager's refusals and order; `fake::actions` lists a refused verb too, so pair an order pin with the state the verb writes.

### xtask

- `linux/system_files_tests.rs` seeds its sandbox from the file's `SHIPPED_*` constants: a new shipped default is seeded in the same edit.

### The web UI (fe/)

- Run `npm --prefix fe test -- src/<File>.test.tsx [-t '<title>']` (the path relative to `fe/`); type check `npm --prefix fe run typecheck`; `format:check` on your files (`cd fe && npx prettier --write <file>`; `npm --prefix fe exec prettier -- <file>` matches paths against the REPO root, not `fe/`, so scope them `fe/src/...` or the run dies "No files matching the pattern", S25 2026-12-15). Never `npx vitest` from the root. The headline counts move between runs: census reds from the `❯ src/... N failed` lines, rerun a red file solo x3 before calling it the slice's.
- `vitest run` in a non-TTY shell prints only the summary block: report the run's totals and count the declarations statically, noting the `test.each` expansion; do not rerun for per-file lines.
- On a slice rerun, the filtered run's `passed + filtered out` should equal the full lib run's total: a mismatch means a stale or mis-filtered binary, check it before reporting green.
- `fe/src/test/bff.ts` is the harness: `EN` (the strings mirror: a new key goes into it and `en_US.json` together, or `en()` throws before the red), `en(key, ...args)` (fills `{0}`), `fakeBff(options)` (routes; GET options take `init` only, so a second answer needs a counter closure in the test), `reply`, `deferred`, `held`, `startAt(hash)`, `quiet(bff)` (count pins), `arrived(h1, title)` (focus and title), `rowName(cell)` (a row's id without `.muted`), `accName(el)`. Shared model-page tables and tab paths are in `fe/src/test/modelProfileCards.ts` (`pageTopTabStops`, `saveBarTabStops`, `pageBottomTabStops`, `fieldTabStops`): amend them once, not per suite.
- The harness's `withName` (bff.ts) injects `name: <id>` into a single-profile GET whose body omits `name`, pinning the profile's displayed name to its id: to test a name distinct from the id, put `name` on the model-profile row (the names store reads `r.name ?? r.id`), never on the profile doc (S25, 2026-12-15).
- Strings: never edit `src/strings/en_US.json`. A new key goes into `EN` (the `App.test.tsx` `1a strings` red is the coder's signal); a retired key leaves `EN` and joins that test's `removed` list. Keys the brief names without words are read from `en_US.json` itself, with a `KEYS` list test naming the missing.
- Run the whole suite once after changing the shared fake. Keep a shared route's DEFAULT the shape pages read TODAY; let the slice's suites carry the new shape.
- Settle before asserting: `findBy*` after any navigation, `arrived` for focus/title, `quiet` before a call; before `fireEvent.change` on a select, `waitFor` its `<option value=...>` (jsdom drops an unmatched value silently); count every async element with real timers only before a `tabbable(main)` snapshot. A file whose reds are missing elements uses `vi.useFakeTimers({ shouldAdvanceTime: true })`.
- Fan-outs to sweep and name in the report: a new focusable control moves every tab-order list (grep the neighbour keys); a new nav entry moves the nav lists (`HearthIcons`, `NodesMenu1/2`, `ProfilesNav`, windowed `slice(-n)` lists); a changed English moves every lookup by that text; a new list column moves every `cells[n]` and `td:last-child` pin; a key added to `serverDoc()` moves the strict body pins; a moved section moves every h2/section-order pin in EVERY file: grep the frozen lists across `fe/src`, not only the files the brief names (LM6: the brief omitted NodeHistory70b.test.tsx, whose MT.14 adjacency pin stayed stale).
- CSS is read as text: `Reflow.test.ts` (`CLASSES`, `overflow-wrap`, `box-shadow`), `HearthTokens.test.ts` H1a.12 (`min-height`/`min-width`, ordered) and `HearthH2b.test.ts` are frozen lists: amend them in the same edit and name them. Reflow R1.8 counts every class token in every selector, so a markup-only class (one no rule defines, e.g. `stale-state`) fails it: select such an element by attribute or structure instead. A class the brief leaves unnamed goes into an allowance regex beside `ofRename`. A JSX class no sheet rule defines passes every suite and silently fails the geometry expectation (LM6's NM.10): grep the sheet for every class a slice adds.
- Pin the cascade WINNER by specificity, then sheet order (a `@media` adds none), never last-in-file; read only top-level rules plus the at-rule's own range; split selector parts into compounds (`scopedBy`), and use the sibling-aware `rulesReaching` for `+`/`~`. Do not force one fix shape: pin the effect or a disjunction. NodeHistory70b MT.19 makes every forced-colours rule beat a base rule sharing its last compound and property, so a scoped colour change on a forced-colours-styled element overrides the custom property the base rule reads, never re-declares its `background`/`border-color`.
- jsdom draws no boxes and applies no sheet: geometry, wrapping, real focus moves go to the UX check, or are stated unproven. Stub geometry (`getBoundingClientRect`, `innerWidth`) only for a script's own placement.
- A page that moves to a new route: translate the route in `fakeBff` to the old fixtures and handlers (logged under the old path with a `via` marker), so the old suites keep pinning the same facts; a fake that fills in a missing field hides the page's own refusal, so pin malformed bodies on the new shape.
- A brief that removes an element: grep the tests, `index.css` and `fe/ux/check.js` for its class and strings. An absence query on it passes forever, a sibling selector on it stops matching: assert `element.matches(selector)`, not that the rule exists.

### The UX check (fe/ux/)

- From the repo root: `npm --prefix fe run build`, then `npm --prefix fe/ux run check` (~5 min); report unique lines, not the summary count (one unmet expect is one line per browser x width x theme).
- A state's `set:` keys merge into the stub's state: a new key goes into `stub.py`'s `DEFAULTS` AND the reset query of `check.js`'s `load()`. Answer every route the page calls in `stub.py`. `open.click` must match exactly one element. Mark an unbuilt section by role and text, never an unnamed class.
- Where-it-lands rules go in a state's `probe` (`PROBES`), scoped by width; text breaks are browser-specific.
- Probe one state in seconds with a temp `.cjs` INSIDE `fe/ux/` that spawns `python3 -I fe/ux/stub.py <abs fe/dist> 0` and reads the port from stdout; `rm` it. `/__set` is a GET.
- Cheap proofs: `node --check fe/ux/check.js` (CommonJS: a TypeScript `!` is a load error); `python3 -m py_compile fe/ux/stub.py`, then `rm -rf fe/ux/__pycache__`. `stub.py` serves at import: never `import stub`. `fe/ux/` is Prettier-ignored: hand-edit `check.js`. Separate pre-existing failures with a HEAD worktree run.
- A new route's stub handler still honours the old route's switches (`conflict=`, `specput=`, `draftput=`): the page's whole state family uses them.

### Behaviour that cannot run here

- Windows, packaging and CI behaviour: text and type checks only (`cargo check -p <crate> --all-targets --target x86_64-pc-windows-gnu`); report it as compile-checked, never as a red, and say what Linux proves.
- Build absolute paths per OS (`#[cfg(windows)]` `C:\...`); `/mnt/...` is relative on Windows.
- The Linux run never executes `cfg(windows)` tests: the Windows CI does, by name filter (`installers-windows.yml`), and a filter silently skips what it misses. List every filter after `--` there and pin it in `xtask/src/ci_windows.rs`.
- pai-cli tests have no GPU: inject a budget with `p35_budget_override`. A child's printed marker leads with `\n`, or libtest's `test ... ` prefix glues to it.
- A Windows layout is testable on Linux by passing it as an argument (`is_absolute` does not see `C:\`). A test the Windows CI runs must not call a host-layout wrapper nor match LF in `include_str!` text; `isolated("manager::windows::tests::<name>", ..)` gives a real-SCM test its data root.
- A test of a refused Windows delete asserts the refusal's own reason: a failed open keeps the file too.
- CI calls to manager verbs `pai` lacks go through `installer/ci/pipe_call.py` (CreateFileW with the client's access; a plain open is denied).

## Pitfalls

- Fake timers before `render(<App />)` hang at the first `findByRole`: render, sign in and `quiet(bff)` first, then install the clock (SettingsGatewayLive59 `exactClock`); with `setInterval` faked, fake `requestAnimationFrame` too or it never fires.
- `api.ts` `GET_LIMIT_MS` aborts a held GET at 15 s: hold a read under 15 s, or the test sees a failed read and the next poll.
- A UX-check state's `expect` is read before its `opens` chain runs: check what the chain opens, and every outcome a poll brings (a `clock: true` state's clock keeps running), in the chain's own waits; match a Restart offer button by the instance's display name (`DEFAULT_NAME`), never its id.
- A fixture puts files where the packages install them, one folder per package: one versions folder holding both engines' files hid that the bff read only llama.cpp's (2026-12-17); pin a node reader through the shipped router under the redirect (`<root>/versions/<package>`), serialised by a static Mutex with a TempDir per test.
- `TempDir::keep()` anywhere in any crate's tests turns pai-core's `redirect_lint` red: hand paths that exist nowhere (`fakes::handed`) or hold the TempDir; after any Rust test edit run `cargo test -p pai-core` whole.
- A bare `setTimeout(0)` flush before an absence or "answer landed" assertion flakes under load: wait with `quiet(bff)` (real time only: never under `vi.useFakeTimers()`, and it times out on a page that polls; there use a bounded `advanceTimersByTimeAsync` loop).
- A shell-script fake that must leave no process behind `exec`s its long command (`exec sleep 120`): killing the `sh` leaves its child running.
- A long rerun: one background script that runs every command in turn and writes one done marker, waited on with ONE bounded wait; a monitor or a wait per command left about 50 task entries in the coordinator's list (2026-12-08). Kill by PID, never `pkill -f` (it matches the calling shell).
- A variable used only inside `#[cfg(unix)]` is bound inside it, or the Windows clippy fails.
- Core pipe tests wrap every reply in `{"ok": ...}` or `{"error": ...}`, or it is `Other` for the wrong reason; the acting form of a bus or pipe phase needs `.with_passwords(FakePasswords::new())`.
- In xtask's generated-polkit harness, set `subject.user` independently of the group list, so the reserved-account denial and the both-groups grant are tested with identical memberships (2026-12-21).
- `ini::text::set_key` appends a missing key at the section's end, and a render names a model by its display name: write expected texts accordingly. A refused caller's action record reads `outcome=refused`.
- A shipped file that changes: grep its `include_str!` in every crate's tests (`crates/bff/tests/server.rs` pins a hash of the Linux `server@default.ini`) and run those crates too.
- The manager's `ActionLog` records actions only: a read's notice goes to its own sink (`Manager::with_notes`), so assert it there.
- The save bar shows `save-invalid` and refusals as a `role="alert"`, not in the section's status line: pin them with an alert query, the dirty state with the status.
- `redirect_for_tests` is process-wide and never restored; the redirect needs a `TempDir` guard in the four lines above it, and a guard dropped early leaks a tree.
- `isolated` re-runs the calling test in the child: a `catch_unwind` around it swallows the child's panic, and setup in the test fn runs again in the child.
- `pai_core::strings`' reader is process-wide: the first `manager::run()` flips it to `cli.toml` for the run.
- A page whose sections arrive with the read has no `h2` at open: await a heading the read renders.
- The page's effects run after the commit a fetch resolved: a shortcut or title pinned right after an open needs one `await act(async () => {})` or `waitFor`.
- To pin an attribute a review says is missing beside one the code already sets from the same state, `waitFor` the present attribute first, then assert the missing one synchronously: the red is the missing attribute, never a timing flake (S17e D2, 2026-12-14).
- Take a card, a toggle or a tab stop by its title, never by its index in a shared list; anchor a class regex (`\.ot-`), a substring matches new classes.
- A busy or focus pin follows the criterion the brief cites: read it before writing a second behaviour for the same control.
- `arrived()`'s focus pin is vacuous when PageHeading reuses the h1 and focus already sits on it (a page's failure state): focus the trigger before the action. A stay-pin a brief asks for ("the focus staying on the h1") is exempt, there is no move to prove (tester, 2026-12-13).
- A DefaultBox's input is disabled while its box is ticked: untick first. `fireEvent.keyDown` is `false` when prevented.
- A fake's background loop fails loud: record "no canned answer" and a bounded-sleep panic, assert none at settle; a panic in a spawned thread is silent under libtest capture.
- Wait for a detached blocking task by `Arc::strong_count` back at rest, then assert the negative; never a fixed window. Over an existing record, `connected` is no proof a connect landed: wait for the new token.
- Match text on an element's `textContent` (bff.ts queryText/getText/findText) when the markup splits it; under fake timers flush with `act` + `setImmediate`, RTL waits never resolve. Never a sync getByRole after a click whose answer is async.
- A run from a scratch worktree on the shared `CARGO_TARGET_DIR` leaves artifacts with the worktree path baked in (`env!(CARGO_MANIFEST_DIR)`): the next main-tree run prints raw string keys. Give the worktree its own target dir.
- Two agents briefed at once on tests and code lose the red: the tester then shows it with a mutant in a scratch worktree. A test that writes an executable and runs it holds one static Mutex from write to run (ETXTBSY).
- A grep-bulk call-site amend for a signature change must skip the client-trait phases (`src/tests/dbus_client.rs`, `pipe_client.rs`): `crates/core/src/client.rs` carries same-named trait methods whose wire shape a later slice owns, and amending them reds clippy.
- An fe fixture whose server profile holds no name in the explicit NAMES store trips the page's names-unread state and suppresses the sub-reads the test waits on: name every referenced profile in NAMES.
- A refusal test that sorts `r.values` before comparing does not pin the values order the design names (`[from, model]`): compare in order, the bff mapper marks fields by position.
- A sibling assertion on a `Check` input is always null (`Check` renders the input first inside `label.check`): pin the LABEL's `previousElementSibling` for a lead-in, and when a layout wrapper (a bare `div`) sits around the `Check` the lead-in is the wrapper's (`closest('label')?.parentElement?.previousElementSibling`), not the label's; grep the test files for `previousElementSibling`/`nextElementSibling` before wrapping anything for layout.
- A multi-transport phase sharing one data root: a create that lands in one transport's block collides with a same-named create in the next block on the name-uniqueness check, so each block's create needs its own name.
- `cargo check --workspace --all-targets` needs `PRIVATE_AI_LLAMA_CPP_DIR` as much as the test runs do (build.rs runs under check too): its exit 101 from pai-app's build script reads as a code red when it is only the missing clone dir.
- A cross-transport red row (round trips on both transports) fits one phase per row when the pipe helpers are `pub(crate)`; the D-Bus and pipe blocks share one data root, so a refused write must not leak between the two blocks.
- A pin for "resolve every element before any verb" needs the bad element at a position other than the first: with one bad occurrence a send-after-first-resolve mutant stays green.
- A vitest `toEqual` failure summary truncates nested objects (`…(1)`): to prove a mutant's exact diff, grep the Expected/Received block under the AssertionError line, not the summary.
- A `src/Hearth*.test.tsx` glob silently misses `HearthH2b.test.ts` (`.ts`): a slice touching `fe/src/index.css` runs `src/HearthH2b.test.ts` by name too (the frozen-CSS list names it).
- A mutant that resets a state setter to its initial value stays green unless the fixture first moves that state off its default: pin "state kept" only after a fixture action changed it.
- The fe fixture `settingsWith` (`fe/src/test/bff.ts`) shallow-merges each row over the default and revives a deleted member: a test that needs a member ABSENT must build the body by hand.
- A vitest positional filter matches file paths only, never test titles: a lint test living in a differently named file (`1a strings` in `App.test.tsx`) needs its file path, or `-t '<title>'`.
- A UX source test (`fe/ux/check.js`) slices a state from `name: '<x>',` to the first `\n  },` and bounds the whole-file scan (a state count over 200), or its "no state selects" guards go green vacuously; a state that reads nav markers needs `menu: true` (the nav is hidden below 960 px).
- A web UI slice that adds a CSS class, rule, min-height, min-width, shadow box or strings key meets frozen censuses: run the whole suite once while writing the reds and pre-amend them in the same edit (Reflow R1.1, R1.6, R1.8, HearthTokens H1a.12, HearthH2b H2b.6, NodePage AN.14, DevicesDV2c67 DC.7), and grep fe/ux/check.js and the tests for a moved card's old title; a census regex that claims a prefix (Reflow `ofCard`) must not hide a new class (86d, 86c, 87).
- Find a live-region slot by the text it holds or by its neighbour (`#...-summary`'s previous sibling), never by the first role=status in main; match a sentence with links by textContent, not findByText (86c).
- The Download panel draws a done or gone row only after it has seen that job running (48.17): a fixture that starts at done shows no panel; a Models list fixture with an unnamed profile puts names-failed on every list status line (match the status by its textContent prefix).
- A PROTOCOL bump breaks literal pins beyond the new ones (`"protocol": N` in pipe_tests.rs, the version tuple in dbus_tests.rs, the superseded sh2h/s35b pins): grep them all in the same round.
- A red reported while the coder edits the shared tree may be the coder's partial work: show the red in your own `git worktree add` of HEAD with only your tests applied, then remove the worktree. The same reconstruction saves a green rerun when the tree moves mid-run: snapshot `git diff --stat` at dispatch, rebuild the briefed state in the worktree, and report the shared tree's compile death as the parallel work's, not the slice's (R41, 2026-12-20). When a manager refuses a value, make the fake refuse it with the same key, and name separately the pins red for another reason (their scripted failure is never reached).
- A save test of a server or model profile through `write_file_if` must not put its refusal on the name key: `keep_held_names` writes the stored name back before any check (SE6). A key only in `en_US.json` makes `en()` throw: use its literal or add it to `EN` (112).
- Before a web UI fallback goes, run the suite on a scratch copy of `fe/` without it (`node_modules` symlinked): it shows the fixtures and readers that depend on it. The same proves the reds of a retired route.
- A new file read through `pai`'s seam needs an arm in `DiskClient::path` (`mod fake`, crates/app/src/server_control.rs), else the pai-cli e2e tests fail with `BadFileName`; `.migrated()` builds a node with the record.
- A `models.ini` write that adds or changes `[*]` is refused whole: a comment after it counts as a change; seed `[*]` on disk.
- A name-rule pin on a file whose held names are kept must use an id the file does not hold.
- A dry run of the manager's start on copied node files needs the engines' version files too, or the renders lose ROCm's `load-mode`; and keep `TMPDIR` out of the session scratch folder for `pai-manager` (the ownership checks fail there).
- pai-app's `runstate::start` and `stop` cannot run on a node with live llama-servers (`stop` would kill them); `command_line` can, from a hard link of the test binary beside a stand-in `llama-server`. Such a re-exec inside `isolated` captures the inner output (`.output()`), or its "1 passed" is counted.
- To fail the Shadow migration alone: an entry with no `same-as` and `with_id_random(|| None)`.
- A pai-manager test over `with_engine_dirs` still reads `system_config_dir()` (the model profile record, manager.ini): run one that renders or writes through `pai_core::isolated`, or it passes or fails by what this machine has installed.
- After a `findBy` put focus, title and status checks in `waitFor`; `fe/src/test/stream.ts` fakes a streamed fetch; `en()` throws for keys missing from `EN`.
- A bff observer test with a multi-MiB reply needs `app_with_bound`; a "not installed" or "unreadable" fixture drops the `gateway` row; a port free on 127.0.0.1 is not free on other loopback addresses.
- A .deb built in a test needs a non-empty `description`; use `dpkg --root` with `--force-not-root`.
- Never wait in a loop for another agent: report what is missing and end.
- A fake refuses what the manager refuses: one that served `read_file("instance-profiles.ini")` hid a `pai bench run` broken on every real node (0478be5f).
- Bench: the live run is testable through `exec::run` inside `fake::scoped` (a predicted count below 8 reads as a context cut); the synthetic one hard-links the test binary beside a stand-in `llama-bench`; the engine serves only an entry with `same-as` (`with_shadow`), never a plain one.
- pai-core panics when a test asks for the machine's config folders unredirected: `handed(..)`, `paths::no_machine_config()` (this thread only) or `isolated`.
- Check that a finding or an old brief's criterion is reachable and still wanted before writing its red: later briefs' "Dropped" and "Choices" sections, and the live file, settled two of them (2026-12-23).
- Gateway: `Upstream::set_listing` scripts `/v1/models` mid-test; a new `rm` in a core package script also goes in `hf_removal_lines`; a recorded bench run needs a real model file (`model_file()` in `served_name_tests.rs`).
- Never `fs::copy` a sparse GGUF fixture: the copy writes it in full and trips the M4 write bound. Write a second one with `write_gguf_kv`.
- fakeBff's `modelInfo` option cannot answer per model: wrap `globalThis.fetch` with `vi.stubGlobal` after `fakeBff()`.
- Hash `crates/<crate>/{src,tests}` before and after an independent rerun: a mid-run edit by another agent then shows.
- When a stream or poll becomes on by default, first make every old fetch wrapper answer its route apart, or the request-count pins go red for the wrong reason.
- In a jsdom scroll test, set `scrollTop` without firing the event to pin what the page does when lines arrive before the reader's scroll event.
- `fakeBff`'s history answer never sees the query: wrap it with `historyBff` (`fe/src/test/metrics.ts`) to answer by `series` and `range`, and give a window fixture the range's own `step`.
- A `-p <crate>` run lacks serde_json's `preserve_order` (from `pai-app`), which workspace and packaged builds have: compare JSON key sets sorted, and add `-p pai-app` to reproduce an order red.
- pai-gateway: a test needing injected `Limits` and the live traffic is in-crate (`src/admin_tests.rs`): `serve_set` takes no `Limits` and `admin` is private. One that needs a timer knob adds a `serve_set_*` entry point; admin-socket behaviour is reached through `run::serve_set` with `Net.admin_path` and `bff_uid`; a `oneshot` to a startable row hangs.
- To prove a bff stream keeps only the newest frame, pad the fake's frames to 64 KiB, else the socket's buffer keeps them all.
- A test that picks a free port watches the server task and tries another port when the bind fails.
- A "nothing secret" test uses ids that are no part of any name in the output. After a scripted edit of a large test file compare its `#[test]` names with HEAD's.
- A killed grandchild answers `kill -0` until it is reaped; a switcher test syncs once more after the close begins; a client round-trip fixture needs `instance-profiles.ini` and `server@<id>.ini`.
- A UX-check `wait` waits for a visible element: never on an empty live region. A broad test filter picks up a parallel slice's reds.
- A new `NodeSettings` row moves the pins in ns2_node_settings.rs, pipe_tests.rs, dbus_client.rs, the bff's node_settings.rs and node_tests.rs, and the cli's `ns4b_reply`: grep `node.models-dir` in every test file.
- Split a CSS selector list only at top-level commas (`:has()` and `:not()` hold lists); a test reading `fe/dist` from pai-bff is red until the binary is recompiled after a rebuild of it.
- A gateway test's readiness wait must reject the `not-ready` answer; its `post` gives up at 10 s (`send_within` for a longer hold). A field that rounds its file value: test retype, then a 409.
- To find the pins a changed condition breaks, run the suite on a scratch copy of `fe/` with that one-line mutant.
- A worktree or scratch copy built with the shared `CARGO_TARGET_DIR` overwrites the tree's artifacts, which cargo then takes as fresh: after a mutant run there, touch the built crates' sources in the tree. Gateway frame tests script any engine body with `Counters::Body` (`tests/lt1b_speeds.rs`).
- fe's `fakeBff` answers the first `gateway/enabled` read as the nav's, so a page without the nav is told apart by its hash, not by order.
- A UX state that needs a good answer and then a failure flips the stub from the page (`script` + `/__set`) after the first paint, never by a load-time counter: an earlier state's still open page can consume it.
- A new field on the gateway's `Answer`, `Backend` or `Model` breaks the literals in its unit-test files (`admin_tests.rs`, `gw5_review_tests.rs`, `probe_tests.rs`, `synopsis_tests.rs`): the stubs cover them too.
- Fake `journalctl` as `/bin/sh <script> <dir>` through the reader's program and prefix, so no file just written is executed (no ETXTBSY). The real one, given a cursor it no longer holds, exits 0 from the nearest entry.
- fe's `startAt` clears `pai-cards:*`: a test of remembered state arrives again with `navigate`, never `cleanup()` plus `startAt`.
- A fresh observer `Committer`'s first commit replaces `buckets` with the sampler's history: a test of kept buckets restores the sampler first, as `observer_role` does.
- A slice that changes when the gateway reads the engines reruns `tests/lt1b_speeds.rs` whole: its read counts pin the rule.
- A new route the traffic window reads needs a default answer in `fakeBff`, and moves the Tab pins in GatewayTree132 and GatewaySynopsisLive111b too.
- A new `observer::Deps` field breaks literals in five test files: `tests`, `m2_tests`, `m3_tests`, `lv2f_tests`, `runtime_tests`.
- In ux/check.js `count: 0` never passes (`nth(-1)`): absence is `absent: true`.
- A test of a running instance's configuration needs a real launch record (`applied`, and `serves@` through the render pass), not only the files.
- For per-query answers a `fakeBff` answer function can read `bff.calls.at(-1)!.path`, with no `fetch` wrapper.
- A date-only axis end over UTC day steps is tested with the last step still filling.
- Tests in `examples/x.rs` need `[[example]] test = true`, else `xtask test` skips them; the test file goes in `examples/x/`, or cargo builds it as another example.
- An observer `Node` commits nothing while `node.now` is under `NOW`: set it to at least `NOW` before `minute()`.
- Mutants run in a scratch copy, never in the shared tree: another agent reads or commits it meanwhile (a `500_000` was seen there, 2026-12-24).
- Observer journal fixtures need times that never go back: a gateway line at the saved time is skipped by design.
- Under Vitest's fake timers `findBy*` never resolves: flush, then `getBy*`.
- A new focusable control in the instance page's header moves the Tab pins of Boot 1c.46a, InstancePage and InstanceTagChips.
