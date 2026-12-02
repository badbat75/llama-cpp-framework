---
name: tester-playbook
description: How the tester writes reliable tests in this project, and the pitfalls met so far. Use when writing or debugging tests.
---

Rules are in `AGENTS.md`. Format of this file: `AGENTS.md`, under "Skills". The test topology (unit tests,
the isolated e2e phases, `PAI_TEST_ISOLATED_BOUND_MS`) is in `crates/README.md` "Tests": read it once.

## How to

### Before you start

- `echo $CARGO_TARGET_DIR` and keep a set value; only when unset use `build/linux/cargo-target`. A cold
  dir is ~8 min of compiles, not a hung test. Say which dir a run used.
- `pai-app`/`pai-cli` need `PRIVATE_AI_LLAMA_CPP_DIR` set to the clone of the RECORDED build root (the
  `llama_cpp_dir` line of `build/linux/config-build.*`; here `~/.cache/private-ai/build-linux/llama.cpp`):
  without it `build.rs` dies on `llama-arch.cpp`, which reads as a broken check.
- Check a reported red against the checkout (`ls`, `git log`, `grep -rn <test-name> crates`): a file,
  commit or test that is not here is not this session's red. Report the mismatch.
- Name a test by the brief's criteria number with the brief's prefix (`16 17b.9:`); a defect from a
  review of a closed slice carries the review's label at the END of the title (`(17b review D2)`).
- Ad-hoc scripts: `timeout 120 python3 -I - <<'EOF'` from the repo root, plain string edits anchored on
  exact text that abort unless `count == 1`; name scratch files with `$OPENCODE_SESSION_ID` (`/tmp/opencode`
  is shared).

### Running Rust tests

- Map a slice with `cargo test -p <crate> --lib --no-fail-fast` (`--no-fail-fast` BEFORE `--`); write the
  log to a file, grep `test result|Running|^error|panicked at`, judge from the output, never the exit code.
- One positional filter only; more filters go after `--`. `--test <file>` reaches an integration file
  (repeatable); `-- --exact` needs the FULL path (`tests::<phase>`, `<module>::tests::<name>`): take it from
  `-- --list`. Prove a test exists with `-- --list | grep -c '^<name>:'`.
- A family of e2e phases runs in one go with a bare word (`--lib -- ip3c`): each phase is its own isolated
  `#[test]` and prints its own first panic. Give the phase's `#[test]` the slice or module word so the
  filter reaches it (a module filter does not reach `tests::<name>`).
- `xtask` is a binary crate: unit tests run with `--bins` (`--lib` answers `no library targets`); `linux/` and
  `windows/` compile on their OS only, so say which OS can prove a pin.
- A run with no `Compiling <crate>` line may judge a stale binary: force a rebuild when a result looks odd.
- Load-sensitive (red in a full run, green solo): the manager's D-Bus tests and GPU-probe flooding test, any
  phase whose child spawns llama-server (`tests::instance_launch_e2e`), `isolated`'s grandchild test, the
  bff's 20 ms write-limit test. Rerun solo; report as pre-existing with the solo green. A D-Bus red whose
  panic is a zbus `TimedOut` is load; a red in ~1 s is an assertion.
- Measure a temp-dir leak with a fresh `TMPDIR` and `find $T -mindepth 1 | wc -l` (target 0).

### Where Rust tests live

- Unit tests: a `#[path = "<module>_tests.rs"] mod tests;` sibling (or an inline `mod tests`). Unit tests must
  not reach `paths::` or anything that resolves the data root: the phases' redirect is process-wide.
- E2e phases: `pub(crate) fn <phase>()` in the module (or a `src/tests/<file>.rs`), registered in the SAME
  edit in `crates/<crate>/src/tests/mod.rs` as `#[test] fn <name>() { isolated("tests::<name>", <path>) }`.
  A probe that redirects the root goes through `isolated` too, never a plain `#[test]`.
- Manager: `manager/service_tests.rs` is a child module of `service` (calls private machinery directly:
  take the cheapest seam); transports in `manager/dbus_tests.rs`, `manager/pipe_tests.rs`; client phases in
  `src/tests/dbus_client.rs`, `pipe_client.rs`; convergence in `src/tests/convergence.rs`. A D-Bus phase's
  `#[test]` carries `#[cfg(target_os = "linux")]`. Pin a manager verb over all three transports.
- A new `src/<name>.rs` holding tests needs `pub mod <name>;` in `lib.rs`, else nothing runs and the filter
  reports green with no test named.
- The client trait and wire structs are `crates/core/src/client.rs` (+ `client/dbus.rs`, `client/pipe.rs`).
- bff: `crates/bff/tests/*.rs`, each file with its OWN fake `ManagerClient`.

### Proving a red

- A test that does not compile is no red. Write a throwaway probe first (call it a probe in the report).
- A changed SIGNATURE: add the smallest production stub (`let _ = new_arg;`, marked `// <SLICE> STUB`),
  amend every call site, run clippy (`-D warnings`). A new manager verb stubs as
  `ManagerError::Io(ErrorKind::Unsupported)`; a new `ManagerClient` method gets the trait-default body
  (`ClientError::Other(...)`), no wire stubs. A new `pai-manager`/`pai` subcommand stubs in the existing file.
- A phase prints only its FIRST panic: put the pin naming the RULE first, on a verb that already exists;
  report the later pins of a phase as BLOCKED, not passed.
- One test per criterion. An ABSENCE rule is a day-one green guard; a stub that answers the expected value
  is green BY THE STUB: name both kinds in the report. A test the coder must edit pins more than one that
  merely passes.
- Read an existing pin for teeth before building on it: `Strings.t(key)` against the same file is a
  tautology (use a literal); a text pin must cut production at `"\n#[cfg(test)]\nmod tests"`, else its own
  literals satisfy it.
- Assert an observable where the name is free (a suffix, a pattern); compare trees by the NAMES that differ,
  never a whole `Vec<(name, bytes)>`; pin key SETS, not JSON key order.
- Vacuous fixtures: a value equal to the default proves nothing; swap it for one no default can produce and
  assert the swap applied. A refused rerun-helper or a fake that accepts what the manager refuses greens the
  defect.
- Satisfiability: a scratch copy (`rsync -a --exclude build --exclude .git --exclude dist --exclude
  node_modules`), its OWN `CARGO_TARGET_DIR` (strings dirs are baked in by path), a faithful stub applied
  by script, the slice's tests green there. Report as "seen in a scratch copy", `rm -rf` it before you report.
- To show a later pin's teeth, gate the earlier block (`//` prefix or `if false { // X-PIN-BEGIN`), run,
  restore from a copy and prove with `cmp -s` and `git diff`.
- Mutants: a script that backs up, applies ONE exact snippet, runs one filter, restores with plain `cp`
  (never `cp -p`) and proves it. Bash: `set -uo pipefail` and `|| true`, never `set -e`. Run source mutants
  in the background with a log; prove the restore against the pre-mutant `sha256sum` or `git diff`. No
  `test result:` line means a compile death, not a kill. Run no other cargo on the crate meanwhile.
- Format only your files: `rustfmt --edition 2021 <files>`, then `cargo fmt -p <crate> --check`. Never a
  whole-crate `cargo fmt` over other roles' uncommitted lines.

### Manager fixtures

- Seed instance profiles through their verbs (`create_instance_profile`, `add_instance_profile_model`,
  `set_instance_profile_model`); seed `models.ini` with `std::fs::write` (a served write refuses placement
  keys and `[*]`). `instance-profiles.ini` is `[<p>]` plus `[<p>/<m>]` entries; the entry suffix IS the
  model profile id.
- A record section names its profile with `InstanceProfile` (a `ServerProfile`-only section is legacy and
  is not seen by the delete guard); give it `Port = <n>`, else its display name is a degenerate
  `llama.cpp :`. Display names (label, else `<engine> :<port>`) appear in refusals, never ids.
- `FakeService::running` decides fit and `instance-running`: keep an instance that must fail fit or be
  removed OUT of it. `core(true, &[])` answers Active for every id.
- A revision-checked write takes the text of the file IT rewrites (`set_instance_profile`: the pool;
  `set_instance_address`: the record). A served verb's only authorization is its `authorize_as` line.
- A "drift asks `status`" pin needs an `applied` record AND a pair that moves: `render_failures()` first,
  then `write_applied`, then the write.
- `acting_for(..)` clones the stream: `drop` every bound acting handle before `hang_up`. Keep the connection
  a bus thread returns (`let _server = ...`, never `let _ =`), else every call dies `Broken pipe`.
- Bus answers: raw `call_method` + `OwnedValue`; `a{sv}` decodes as `BTreeMap<String, OwnedValue>`, values
  via `try_clone().downcast::<T>()` (a `String::try_from(&Value)` silently answers `""`). zbus signatures
  have no separators (`a(ssas)`).
- A wire shape change (a verb's args, a row's fields) leaves stale copies in EVERY phase file: grep the verb
  and the signature across `crates/` before the run. The `Instances` row is pinned in `client/dbus_tests.rs`,
  `manager/dbus_tests.rs` (two blocks) and `src/tests/dbus_client.rs`; the pipe row is JSON (pin the VALUE).
- A new field on a shared struct reds every literal in other crates: `grep -rn '<Struct> {'` and run
  `cargo check --workspace --all-targets`; list the sites.
- A seeded random seam is a `with_<x>` builder over a SEQUENTIAL fake (`fakes::Draws`, `None` past the end):
  a cycling fake spins forever under the lock and dies at `isolated`'s bound.
- A two-thread phase clones the manager `Arc`, the caller (`AsRequester` is not on `Arc<Requester>`) and `tx`.

### bff, CLI and fakes

- A trait method with a default body gives a fake no compile red: the pins red at the ROUTE. Override it in
  the fake so it RECORDS the call (exact call-list pins compare the whole log) plus a `<verb>_fails` setter.
- An unrouted path answers 404 with an EMPTY body (`not JSON (EOF ...)`): a 404 pin must assert the keyed body.
- Set `Live` cells (`call_pause_ms`, `call_lost`, ...) after the router is built; pin elapsed both ways.
- A fake's writes land in the MANAGER's shape (an entry rewritten in place), else hash pins green by the fake.
- Keyed refusals: `assert_error_field` for non-422 statuses; the strings key `api-<key>` with `{0}` tells you
  `args` is not empty. A sign-in opens a connect: pin "nothing asked" as a delta after it.
- A CLI test cannot capture stdout: spawn `current_exe --exact <path> --nocapture` with a marker env var and
  assert the child ran `1 passed`. Pin a printed line by its strings KEY (`!line.starts_with(key)`).
- A new CLI verb or flag reds at clap's parse: that is the expected red; keep parse pins separate from
  call pins. A top-level `Command` also joins the list `crates/cli/tests/pai_binary.rs` pins.
- Shared fakes (`server_control::fake`) mirror the manager's refusals and order; `fake::actions` lists a
  refused verb too, so pair an order pin with the state the verb writes.

### xtask

- A stub in a binary crate needs `#[allow(dead_code)]` (fn and field) and `let _ = arg;`.
- Text pins over `windows/`/`macos/` files live in `common/` tests that `include_str!` them; the house kit is
  `common/cmake_options/tests/minimal_wiring.rs` (`code_of`, `function`).
- `linux/system_files_tests.rs` seeds its sandbox from the file's `SHIPPED_*` constants: a new shipped
  default is seeded in the same edit.
- Temp dirs: `temp_dir().join(format!("xtask-<name>-{pid}"))`, unique per test; join printed paths by component.

### The web UI (fe/)

- Run `npm --prefix fe test -- src/<File>.test.tsx [-t '<title>']` (the path relative to `fe/`); type check
  `npm --prefix fe run typecheck`; `format:check` on your files (`cd fe && npx prettier --write <file>`).
  Never `npx vitest` from the root. The headline counts move between runs: census reds from the
  `❯ src/... N failed` lines, rerun a red file solo x3 before calling it the slice's.
- `fe/src/test/bff.ts` is the harness: `EN` (the strings mirror: a new key goes into it and `en_US.json` together, or `en()` throws before the red), `en(key, ...args)` (fills `{0}`),
  `fakeBff(options)` (routes; GET options take `init` only, so a second answer needs a counter closure in
  the test), `reply`, `deferred`, `held`, `startAt(hash)`, `quiet(bff)` (count pins), `arrived(h1, title)`
  (focus and title), `rowName(cell)` (a row's id without `.muted`), `accName(el)`. Shared model-page tables
  and tab paths are in `fe/src/test/modelProfileCards.ts` (`pageTopTabStops`, `saveBarTabStops`,
  `pageBottomTabStops`, `fieldTabStops`): amend them once, not per suite.
- Strings: never edit `src/strings/en_US.json`. A new key goes into `EN` (the `App.test.tsx` `1a strings`
  red is the coder's signal); a retired key leaves `EN` and joins that test's `removed` list. Keys the
  brief names without words are read from `en_US.json` itself, with a `KEYS` list test naming the missing.
- Run the whole suite once after changing the shared fake. Keep a shared route's DEFAULT the shape pages read
  TODAY; let the slice's suites carry the new shape.
- Settle before asserting: `findBy*` after any navigation, `arrived` for focus/title, `quiet` before a call
  count (real timers only), every async element before a `tabbable(main)` snapshot. A file whose reds are
  missing elements uses `vi.useFakeTimers({ shouldAdvanceTime: true })`.
- Fan-outs to sweep and name in the report: a new focusable control moves every tab-order list (grep the
  neighbour keys); a new nav entry moves the nav lists (`HearthIcons`, `NodesMenu1/2`, `ProfilesNav`, windowed
  `slice(-n)` lists); a changed English moves every lookup by that text; a new list column moves every
  `cells[n]` and `td:last-child` pin; a key added to `serverDoc()` moves the strict body pins.
- CSS is read as text: `Reflow.test.ts` (`CLASSES`, `overflow-wrap`, `box-shadow`), `HearthTokens.test.ts`
  H1a.12 (`min-height`/`min-width`, ordered) and `HearthH2b.test.ts` are frozen lists: amend them in the same
  edit and name them. A class the brief leaves unnamed goes into an allowance regex beside `ofRename`.
- Pin the cascade WINNER by specificity, then sheet order (a `@media` adds none), never last-in-file; read
  only top-level rules plus the at-rule's own range; split selector parts into compounds (`scopedBy`), and use
  the sibling-aware `rulesReaching` for `+`/`~`. Do not force one fix shape: pin the effect or a disjunction.
- jsdom draws no boxes and applies no sheet: geometry, wrapping, real focus moves go to the UX check, or are
  stated unproven. Stub geometry (`getBoundingClientRect`, `innerWidth`) only for a script's own placement.
- Prove a CSS pin's teeth with a mutant of `index.css` (anchored INSIDE the rule, with its `;`), restored by
  `cp` and `cmp -s`. Delete every probe file and prove it with `ls | grep -c`.

### The UX check (fe/ux/)

- From the repo root: `npm --prefix fe run build`, then `npm --prefix fe/ux run check` (~5 min); report
  unique lines, not the summary count (one unmet expect is one line per browser x width x theme).
- A state's `set:` keys merge into the stub's state: a new key goes into `stub.py`'s `DEFAULTS` AND the reset
  query of `check.js`'s `load()`. Answer every route the page calls in `stub.py`. `open.click` must match
  exactly one element. Mark an unbuilt section by role and text, never an unnamed class.
- Where-it-lands rules go in a state's `probe` (`PROBES`), scoped by width; text breaks are browser-specific.
- Probe one state in seconds with a temp `.cjs` INSIDE `fe/ux/` that spawns `python3 -I fe/ux/stub.py <abs
  fe/dist> 0` and reads the port from stdout; `rm` it. `/__set` is a GET.
- Cheap proofs: `node --check fe/ux/check.js` (CommonJS: a TypeScript `!` is a load error);
  `python3 -m py_compile fe/ux/stub.py`, then `rm -rf fe/ux/__pycache__`. `stub.py` serves at import: never
  `import stub`. `fe/ux/` is Prettier-ignored: hand-edit `check.js`. Separate pre-existing failures with a
  HEAD worktree run.

### Behaviour that cannot run here

- Windows, packaging and CI behaviour: text and type checks only (`cargo check -p <crate> --all-targets
  --target x86_64-pc-windows-gnu`); report it as compile-checked, never as a red, and say what Linux proves.
- Build absolute paths per OS (`#[cfg(windows)]` `C:\...`); `/mnt/...` is relative on Windows.
- A real non-loopback socket pin: find the LAN address with a UDP `connect("192.0.2.1:80")` +
  `local_addr()`, and skip with `eprintln!` when it fails.

## Pitfalls
- A variable used only inside `#[cfg(unix)]` is bound inside it, or the Windows clippy fails.
- Core pipe tests wrap every reply in `{"ok": ...}` or `{"error": ...}`, or it is `Other` for the wrong reason; the acting form of a bus or pipe phase needs `.with_passwords(FakePasswords::new())`.
- `ini::text::set_key` appends a missing key at the section's end, and a render names a model by its display name: write expected texts accordingly. A refused caller's action record reads `outcome=refused`.
- A shipped file that changes: grep its `include_str!` in every crate's tests (`crates/bff/tests/server.rs` pins a hash of the Linux `server@default.ini`) and run those crates too.
- A prune fixture puts its file under `<ModelsDir>/models/` (or `mmprojs`, `mtps`, `dflashs`): `linked_files` prunes only below those.
- The manager's `ActionLog` records actions only: a read's notice goes to its own sink (`Manager::with_notes`), so assert it there.
- The save bar shows `save-invalid` and refusals as a `role="alert"`, not in the section's status line: pin them with an alert query, the dirty state with the status.

- `cmd | tail` reports tail's exit code, and piping a long cargo log into `grep` can die on SIGPIPE.
- A background run killed by a timeout leaves a partial log of `ok` lines: judge only a run with its exit line.
- A `CARGO_TARGET_DIR` shared with a scratch copy leaves binaries reading the copy's strings: every string pin
  reds with the bare key. `cargo clean -p pai-core` and rerun.
- A restore written `cp <file> <backup>` (reversed) makes the next `cmp` compare the file with itself.
- `cargo fmt -p <crate>` rewrites every file of the crate, the other roles' uncommitted work included.
- An attribute glued after a doc comment leaves the test unregistered; `///` + blank line + `///` is a clippy red.
- clippy reds in test code: `&format!(..)` passed to `fs::write` (needless borrow), `map.get(k).is_none()`,
  `spawn()` never waited (`zombie_processes`), nested-tuple args (`type_complexity`), >7 args.
- `redirect_for_tests` is process-wide and never restored; the redirect needs a `TempDir` guard in the four
  lines above it, and a guard dropped early leaks a tree.
- `isolated` re-runs the calling test in the child: a `catch_unwind` around it swallows the child's panic, and
  setup in the test fn runs again in the child.
- `pai_core::strings`' reader is process-wide: the first `manager::run()` flips it to `cli.toml` for the run.
- The `ini` parser strips from the first `;` or `#`; `section_text` starts at the header and runs through the
  blank lines before the next one; `trim_end` eats a trailing non-breaking space.
- `instance-profiles.ini` is no served `ConfigFile`: a client `read_file` of it is `BadFileName`.
- `create_instance` proposes the first free port from 8581 from the record's own `Port` keys, not the profile's.
- `checks::PLACEMENT_KEYS` includes `load-on-startup` and `ctx-size`.
- A big phase can overflow the child's 2 MiB stack: move its body into a module file of its own.
- A test file whose line count changes between reads is being written by another agent: stop and report it.
- vitest 5 has no `basic` reporter and no `--list`; `npm test` exits 1 with `EISDIR` while every file passed.
- vitest's `toBe` takes one argument (the message goes in `expect(x, 'msg')`); no jest-dom matchers exist.
- A straight `'` inside a single-quoted test message breaks the file's load; write the typographic `’`.
- `en(key, a, b)` fills placeholders: a strings pin against the raw template uses `en(key)`.
- A label-text absence pin (`queryByText('Port')?.closest('label')`) is green when the label is gone too: use roles.
- A page whose sections arrive with the read has no `h2` at open: await a heading the read renders.
- A `[hidden]` ancestor removes a control from every role query; `.visually-hidden` does not.
- A `<fieldset>` is a `group`: an unnamed `queryByRole('group')` is never unique on a form.
- A page-open helper without `cleanup()` leaves two trees ("multiple elements with the role main"); one
  without `startAt` keeps the previous test's hash.
- Pressing Save on an unchanged box sends nothing: type a change before pinning a refusal.
- An enabled save button has no `aria-disabled` attribute (`getAttribute` is `null`).
- A `TypeError: unexpected <route>` from the fake is a fixture gap, not the slice's red.
- A red mid-test hides every later assertion: put day-one guards in their own test.
- A CSS regex without `\s*` after the colon (`/^position:(fixed)$/`) matches nothing and passes vacuously.
- `ListColumns.test.tsx`'s `declsOf('th, td')` matches nothing; `cascade()` ties `:last-child` rules.
- A reader on the whitespace-stripped selector never sees a tag ancestor (`.run-actions button`).
- Never start CPU burners unless the brief asks for a load test; name every red of a full run.
