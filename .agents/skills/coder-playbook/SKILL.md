---
name: coder-playbook
description: How the coder implements and runs code safely in this project, and the pitfalls met so far. Use when changing production code.
---

Rules are in `AGENTS.md`. Format of this file: `AGENTS.md`, under "Skills". The test topology is in
`crates/README.md` "Tests"; the tester's harness notes are in the `tester-playbook`.

## How to

### Working in the shared tree

- Before starting: `ls` the named test files, `git log --oneline -3`, `git status`. A slice with no test file has nothing to turn green: report it. Re-derive every red carried from a report with a fresh run (`grep -rn <test-name> crates` first: a carried name can name no test).
- Never `git stash`, `checkout`, `restore` or `reset`. For a HEAD baseline: `git worktree add --detach /tmp/<x> HEAD` (copy in the tester's untracked files, symlink `fe/node_modules`), remove it after.
- To prove a hypothesis, copy the tree (`rsync -a --exclude build --exclude .git --exclude dist --exclude node_modules`) with its OWN `CARGO_TARGET_DIR` (`paths::strings_dir()` is baked in at compile time), patch there, never in the repo's tests, and `rm -rf` the copy before you report.
- Scripted edits: `timeout 120 python3 -I - <<'EOF'`, anchored on exact text with `assert count == 1`, never on a line number; delete ranges before rewriting headers above them; a fixture anchor with `\r\n` is a raw literal. Mirror new files to `/tmp/opencode/` as you write them: the tree moves under you.
- A check red in a crate or file you are not working on, untracked or mid-edit, is another agent's state: rerun once before reporting and fix nothing there.
- Tests are the tester's. In them you apply only mechanical, assertion-neutral fixes (a lint, `rustfmt`, a `type` alias, a dead helper deleted, a `#[cfg(unix)]` gate, `single_element_loop` unwrapped) and name the file. Anything that changes what a test asserts stays the tester's.
- Reds unsatisfiable together: prove it in a copy and report the WITNESS PAIR (the two tests, file:line, that no production shape satisfies), never pad production. An older pin a newer design overrides is reported as superseded, with its lines. A fixture comment is not the fixture: read the seed's bytes.
- A comment states what the code does; a rejected design goes in `ARCHITECTURE.md`, not in the code.
- When a slice removes a component, grep its import and the comments describing it too: the last use takes the import with it, and a comment on kept code goes false with the removal; fix both in the same edit (S22, 2026-12-15).
- A refusal's words need not come from the reply's args: when the wire's args name a record other than the one the words are about, resolve the placeholder on the page from the id it sent, `?? id` as the fallback, never `...args` (S25, 2026-12-15).

### Running the checks

- `echo $CARGO_TARGET_DIR` first and keep a set value; only when unset export `build/linux/cargo-target` (Linux has no generated `.cargo/config.toml`, so unset means `target/` at the repo root).
- `pai-app`/`pai-cli` need `PRIVATE_AI_LLAMA_CPP_DIR` = the clone of the RECORDED build root (the `llama_cpp_dir` line of `build/linux/config-build.*`, here `~/.cache/private-ai/build-linux/llama.cpp`).
- Measure a slice with `cargo test -p <crate> --no-fail-fast` (a bare `-p` stops at the first red target); `--lib` for unit reds; one phase alone: `cargo test -p <crate> --lib -- --exact tests::<phase>`; one integration-test file: `--test <file>` (a bare file-name filter matches test names, silently runs 0 tests and looks green). A plain run captures a passing phase's child report; `-- --nocapture` shows each child's `finished in`.
- Capture output before judging: `out=$(eval "$c" 2>&1); code=$?`; judge from `FAILED`/`panicked`/`error`.
- Production green without the tests: `cargo clippy -p <crate> -- -D warnings` (no `--all-targets`); a missing `include_str!` file shows only in `cargo clippy --all-targets` (cached `--no-run` hides it).
- After a field on a shared struct or a trait signature change: `cargo check --workspace --all-targets` (the literals and fakes sit in OTHER crates' test targets, eight bff fakes for the trait).
- pai-app's `FakeClient` sits inside the production file `server_control.rs` (its test module): a new `ManagerClient` method compiles against it via the trait default, so a recorded-action pin stays red until the fake overrides with the exact record string the pin expects.
- `PROTOCOL` in `crates/manager/src/manager/pipe.rs` carries a running ledger doc comment, one "N carries" sentence per bump, additive verbs included: a version bump must append its entry or the wire history goes stale; grep the ledger's last line against the constant on every protocol change.
- Windows code: `cargo check` then `cargo clippy -p <crate> --all-targets --target x86_64-pc-windows-gnu -- -D warnings`; nothing runs, say so. `client/dbus.rs` is Linux-only; a lib-root `use` only Linux code needs is gated. Gate a Windows-only module at its `pub mod` `#[cfg(any(windows, test))]` so its tests run on Linux (`licenses.rs`, xtask's `common/dlopened.rs`). A `#[path]` sibling's presence in a target's graph: `cargo rustc -p <crate> --profile test --emit dep-info` and grep the `.d`.
- fmt: `rustfmt --edition 2021 <your files>` then `cargo fmt -p <crate> --check`; read `--check`'s diff before any whole-crate `cargo fmt`, and prove with `git status --porcelain` before/after that no other file moved. rustfmt wraps a `match` scrutinee past about 60 characters (`fn_call_width`) even when the line fits `max_width`: write a long receiver chain on its own indented lines from the start.
- `cargo test -p pai-bff` embeds `fe/dist` at build-script time and watches `fe/src`, not the built assets: after `npm run build`, rerun with `PRIVATE_AI_FE_DIST=$PWD/fe/dist` (it recompiles the crate).
- Known load flakes (green solo; rerun before reporting): manager D-Bus phases (2 s/10 s bus bounds, `WouldBlock`), the GPU-probe flooding test, `isolated`'s grandchild test, xtask script-sandbox tests, the bff's `session.rs` timing tests, scattered fe page tests under a full run. Never run two suites back to back when judging the manager.

### Rust conventions here

- Strings: a new refusal key joins `checks::KEYS`, a `Refusal::text` arm and a commented section at the TAIL of `crates/core/strings/cli.toml`; `checks_tests::every_check_key_has_its_own_text` fills v0..v7. `Refusal::new` is private to `checks.rs` (build the struct literally elsewhere). Reuse a key when the text must carry no path (`not-one-of`).
- A new top-level `pai` command joins the exact list of `crates/cli/tests/pai_binary.rs`; a new `pai-manager` verb changes `manager-usage`, pinned by `strings::tests::the_manager_usage_names_pai_manager` (the tester's to amend).
- A verb whose Ok type grows: map it away at the transport wrappers (`.map(|_| ())`, `|_| Value::Null`) and keep the `?`; the wire shape is its own slice. A protocol bump is pinned in `pipe_tests.rs`, `dbus_tests.rs` and `service_tests.rs` (`PROTOCOL`): grep, the compiler finds none.
- A wire verb that names its target profile writes through the named-copy path; `create_instance_profile_named` draws a fresh id and cannot serve a caller's target.
- A subset copy keeps the source's order and collapses repeats: filter the SOURCE's entries by the carry list, never the carry list by the source.
- A D-Bus row whose signature a test pins grows only with the tester. A zbus handler over 7 args (the `#[zbus(header)]` counts) takes `#[allow(clippy::too_many_arguments)]`.
- A verb added to the transports rides BOTH clients' acting frame, reads included (`pipe.rs` `self.guarded(..)`, `dbus.rs` `match self.acting()`).
- INI writers use `pai_core::ini`: `ini::text::set_key`/`remove_key` keep the trailing blank line and edit in place (a re-render from `parse_sections` drops comments and key order), `rename_section`, `delete_section`, `section_text`, `key_of_line` (the one key-line reader), `detect_eol` for appended text. `set_key` with an equal line returns the text unchanged; on a missing section it changes nothing.
- Idempotence: a second start or migration changes no byte and no mtime, so every writer at start skips an unchanged text; a migration gate keys on the PRESENCE of the new marker (`InstanceProfile` on every section); a crash-point rerun reads what it already wrote and never invents a value from an input that lost it. Backups go to `<name>.2.99.0.tmp` then rename.
- `assign::render_profile` owns the render: the entry's key wins over the pool's line, the header is written from `display-name`, `profile_ids::NAME_KEYS` lines are stripped. A per-instance render rule goes in `manager/service.rs` `render_of` (a Linux-only rule has a `#[cfg(not(target_os = "linux"))]` twin).
- A pool write that renders nothing is `write_pool_quiet`. A verb that answers the running instances reads `service.status(id)` through `running_using_profile` in the VERB, not in the shared write body.
- `paths::instance_ids()` keeps only valid ids (lowercase, digits, `-`): fixtures use valid ids.
- Display names come from core's `ids::instance_display` (label, else `<engine> :<port>`, else the id); never guess them in a caller.
- An HTTP call to the engine is `pai_core::http::request`/`request_host` (map `0.0.0.0`/`::` to `http::LOOPBACK`); a polling verb takes its `/proc` read, clock, sleep and HTTP read as arguments.
- `isolated` (core `isolated.rs`): the child leads its own process group and is killed by group; the parent owns the base dir. A phase body hands data to the parent through a file named outside the test function.
- A `pub` fn of a lib warns nothing when its last caller goes: grep the name across `crates/` and check the brief's "keep" list before deleting; its own tests and helpers go with it.
- Gate a test-only item `#[cfg(test)]` (never `allow(dead_code)`); `cargo clippy --all-targets` builds the lib without tests, so a `#[cfg(test)]`-only caller leaves it dead.
- Text pins read code with whole-line comments dropped and production cut at the first `#[cfg(test)]`; a pin counting a literal also counts a comment, and `!body.contains("name()")` matches a longer name ending that way (`default_build_root()`). Before folding a helper out of a file those pins read, grep the pins: a moved literal reddens one.

### bff (Rust)

- Every body route gates and parses with `session::json_body` (its `*-malformed` 400 first); the session is read before the body; a write with nothing to show gates the body before connecting. A both-or-neither pair of optional body fields reads presence with `names()` and values with `one_string`; `one_string` alone cannot tell absent from non-text and silently takes the plain path on a non-text source. A clap both-or-neither flag pair declares `requires` on both fields; a parse test asserting each flag alone is a usage error pins both directions.
- Status mapping: a failed connect or a read is 503, a write that crossed and lost the manager 504 (the shared `timeout_answer`), a manager `NotAuthorized` on an `As` route 403, a keyed refusal relayed with its `key` and `values`. A degraded read still propagates `NotAuthorized` (never `unwrap_or_default` the whole `Result`).
- The 422 field map: fixed names for form keys, then an EXPLICIT list of value-rule keys whose first value is the field; never `values.first()` unguarded. A 409 state refusal with no field falls through to the keyed arm.
- Every router builder funnels into `router_with_policy`: a new injected dependency is one parameter there plus the production runner at each builder. The `Hf` state is built once per router and shared.
- A concurrency slot stays with the async handler, never moved into `spawn_blocking`. A cache keeps what no caller owns (the tree), never a built answer.
- A `write` closure is `'static` (spawn_blocking): build a borrowed view (`&[&str]` of a captured `Vec<String>`) INSIDE the closure; built outside, E0597 fires only at the `'static` bound.
- An axum handler takes `Path` first and `Bytes` last; pass a boxed client as `&*boxed`.

### xtask and packaging

- `util::build_root()` answers the recorded dir; the config file itself and `dist/` resolve from `util::default_build_dir()`.
- `components::of` is a PREFIX ladder (a rule for a file inside an owned folder goes first); the engine revision is `components::LLAMA_CPP_REVISION`.
- Linux bundles: every dist directory mirrored under `RT_DIR` needs its `RUNPATH` entry; a runtime reached through a symlink stages in the link's directory (`rocm_stage_path`).
- `system_files::files()` lists plain text files (0644); a symlink is linked outside that loop and has its own `%files` line.
- xtask's `names_lint.rs` reads every line under `xtask/src`, comments and tests included: spell a retired name from its constant.
- The Windows CI workflow is pinned as text by `xtask/src/ci_windows.rs`; `wix msi validate` runs only in CI.
- `link_repeats` runs last in `stage_backend`; a `LLAMA_CPP_REVISION` bump needs a grep of `pai<N>` in all of xtask. Symlinked files drop out of xtask's `walk`: check the rpm excludes and the shlibdeps list.
- After packaging read the built .deb's `Depends` (`dpkg-deb -f`): a scan with a fallback list fails unnoticed. Compare a `+suffix` rpm release with `rpm.vercmp`.

### Refreshing the llama.cpp patches

- Never touch `build/<os>/llama.cpp`: `git -C <clone> worktree add /tmp/<x> <tag>`, remove it at the end.
- `git apply --check` every patch on the pristine tag, in name order; a failing hunk usually means moved trailing context. Regenerate a patch with `git diff` in its own format (`0001` bare diff, others `format-patch`); `patches/llama.cpp/README.md` records the sha256.

### The web UI (fe/)

- Run `npm --prefix fe test -- src/<File>.test.tsx [-t '<title>']` (path relative to `fe/`), then `typecheck`, `lint`, `format:check`; fix formatting with `cd fe && npx prettier --write <files>` (from outside `fe/` Prettier's defaults apply). The fe checks are exactly those four scripts: an unknown `npm run <name>` runs a PATH binary.
- Run the full suite plain, `npm --prefix fe test` (about 55 s here); `--maxWorkers=4` doubles it, so use it only after a plain run timed out page tests under load, and rerun a red file solo before believing it. Judge a run by file names you can open (another role's run can interleave).
- Shared logic is ONE exported module both pages import (`boxed.ts`, `modelProfileDelete.ts`, `save.ts`'s one answer mapper). Refusal tables are PER PAGE: a new 422 key needs its `case` in each page's tables.
- A 422 field whose key is not in the page's table lands by reading `reply.body.field` in the send path (the arg-to-name substitution at the landing); a per-form optional read fires from a ref guard in the triggering control's handler, an effect would re-fire on every toggle.
- Strings: a key is pinned by `App.test.tsx` `1a strings` (against `EN` in `fe/src/test/bff.ts`, same order) and `strings.test.ts` "every value is used", which scans for `t('literal'`: write `on ? t('a') : t('b')`, and refusal tables as `(args) => t('api-...', ...args)` closures. Deleting a key's last caller means pruning `en_US.json` (and the tester's `EN`).
- A card list a slice cuts down is filtered ONCE (`pageCards()`), and every page-scoped reader takes the filter (`checkRows`, `numberStates`, `fieldId`, `fieldNames`, `writtenAs`), not `CARDS`.
- CSS: `Reflow.test.ts` freezes class names (`CLASSES`, namespaces open) and `overflow-wrap`/`box-shadow` rules; `HearthTokens.test.ts` H1a.12 lists every `min-height`/`min-width` in order and H1a.7 allows only `var(--fs-*)` font sizes; `HearthH2b.test.ts` lists shadows. Reuse existing classes, put layout in the sheet (never inline style), and leave the list entries to the tester.
- A `@media` adds no specificity: raise a narrow rule with an element or class, never `!important`. A folded table column keeps its slot (`visibility: hidden; width: 0; max-width: 0; padding: 0; overflow: hidden`). A field child the 720 px grid must place goes in ONE wrapper with a rule inside that block.
- React: derive from props during render or key the component (`set-state-in-effect`); a read `useCallback` answers a value and the effect's `.then` sets state; `flushSync` makes a committed state readable in the next statement; an `aria-disabled` button's `onClick` still runs, so the handler refuses too.
- Put state that must outlive a form (a delete's 204, a 404 re-read's focus) in the OUTER component; key the form by the sign-in count, not by re-reads. A child that stays mounted while its data changes is keyed by the data's identity.
- An optimistic control refused by the write goes back to the value it SHOWED in the same handler; a failed re-read does not replace the write's alert (functional updater).
- Text that must outlive the node that had the focus: render it as `p[role="alert"][tabindex="-1"]` and focus it from an effect keyed on the read.
- A `role="status"` line carries only its text; a retry or Sign in sits beside it.
- A form with its own `focusField` goes through `focusControl` (`fe/src/formFocus.ts`), after its card is open: a plain `focus()` leaves the row behind the Save bar in Chromium, and jsdom does not show it.
- Before deleting a CSS rule nothing uses, or adding a first child to a page section, grep `Reflow.test.ts` and `Hearth*.test.tsx`: they pin class lists, selectors and child order.
- index.css: Reflow R1.8 refuses id selectors and a new class joins its census; a new `ux/stub.py` STATE key needs its default in check.js `load()`. In a check.js state `expect` is read before `opens`: what a click brings goes in a `wait` step.

### The UX check

- Build IMMEDIATELY before `npm --prefix fe/ux run check` and never during it (the stub serves `fe/dist` per request). The stub's documents must carry every value a control needs to render.
- Read the stub before changing it: `python3 -I fe/ux/stub.py <abs fe/dist> 0` prints its port; `/__set` is a GET. Start it under `timeout` with a `trap` that kills it.
- `check.js` clicks verbs by `#id` and by icon stroke (the plus's `M12 5v14`): keep the id on the clicked element. Playwright treats `aria-disabled="true"` as disabled, so a verb whose page check is the rule stays enabled.

## Pitfalls

- A shared write body assumes the `writing` lock: its caller takes it.
- A new file under `usr/lib` in xtask falls to the engine in `components::of`: give it its owner there.
- `service.rs` in pai-manager may hold no `strings::fill(` (`manager_action_log_e2e` pins it): a notice's text needs a helper in `manager.rs`.
- An effect that moves focus after an async read moves it only when `document.activeElement` is the control it belongs to or `body`, never from where the user went.
- A live region (`role="status"`) is always rendered and changes its text; a Read again that runs is `aria-disabled`, not `disabled` (which drops the focus).
- A copy sharing `CARGO_TARGET_DIR` hands its binaries to the real tree (tests that exist nowhere, string pins red with the bare key).
- zbus: an `a{sv}` reply is a `HashMap<String, Value>` (not `BTreeMap`); every variant value arrives wrapped as `Value::Value`, so unwrap before matching or rows come back blank; `OwnedValue::inner()` is private. systemd's `StopUnit` loads the unit from its file (v259 `method_stop_unit` -> `manager_load_unit`), so `NoSuchUnit` on a stop is the not-installed case, never the "unloaded, nothing to do" case: tolerance on `NoSuchUnit` belongs only to steps that touch in-memory state (`ResetFailedUnit`).
- A zbus p2p server connection dropped (`let _ = served.join()`) makes every call `Broken pipe`.
- `acting_for` shares the one stream: a bound acting handle keeps the pipe open past `hang_up`.
- In `polkit_rules()`'s escaped Rust string, put the generated indentation between `\n` and the continuation backslash: source indentation on the next line is stripped (2026-12-21).
- A manager phase on `FakeGpus` still runs the production GPU probe when the engine exe is missing: slow, not hung.
- `start_up()` over a migrated record deletes `assignments.ini` and `models.ini.disabled` (backed up as `.2.99.0`).
- jsdom fires no `focusin` for `focus()` on the already focused element; `fireEvent.click` and `change` move no focus.
- jsdom bubbles a `<dialog>`'s form submit into an enclosing `<form>`: render the dialog as a sibling.
- dom-accessibility-api joins child text with no separator: put a `{' '}` before a hidden span.
- The react-hooks lints: `immutability` on a prop ref's `.current`, `refs` on `ref.current =` in render.
- A stub reply `{ error, message }` is not the contract's `{ key, args, field }`: read `fe/briefs/api-contract.md`.
- `npx vitest` from the repo root reds every test with `window is not defined`.
- The UX stub on `python3.14` is the check's; the long-running `python3.12` on `0.0.0.0:8580` is the user's.
- The UX stub's `BrokenPipeError` tracebacks are shutdown noise; judge by the `summary:` line, rerun once.
- axe: a classless `<button>` fails webkit `color-contrast` (give it `.secondary`/`.primary`).
- Firefox floors an auto-layout table at every cell's min-content; `table-layout: fixed` is not the fix.
- A component moved out for reuse keeps its markup and geometry equal to HEAD's: a child moved inside `.field-control` (a flex row) shifts the layout and no test sees it.
- A page reads the shared instance store on demand (`store.read()`); copying its answer into App state re-renders every page on each poll.
- State derived from a draft (dirty, error) is cleared wherever its box closes.
- A bff write route: compare with `label_write` (server::WriteState, WRITE_TIMEOUT wired at lib.rs, the follow-up in the blocking task); a slot reserved in memory across an `.await` needs a task outliving the request; the bff's own refusal never goes to `action_failure`.
- A shared confirm only marks its buttons aria-disabled: the caller guards its in-flight ref, and a read that removes its subject closes it (state, refusal, focus to the h2). Number overlapping reads; a section in two branches needs one `key`.
- A new `.ot-add` in a flex row needs `margin-top: 0`; overflow-wrap and min-width lists are frozen (Reflow R1.1, HearthTokens H1a.12).
- A `+` sibling spacing rule drops out silently when a conditional element (a FieldError `<p>`) renders between the two, so it only holds in the no-error state; scope list-to-bar rules with the direct-child combinator so no nested list of another form takes them (S20b-5).
- A macOS-only break shows only in macOS CI: gate privilege-drop (`nix`) and `rusqlite` code on `target_os = "linux"`, not `unix`, with a `not(linux)` stand-in, and run `cargo check --target aarch64-apple-darwin` (the target is installed) for a crate that touches them.
- A list that names its members (a `FIGURE_NAMES`-style const) feeds several places that each derive from it (dirty, sent body, base, 409 rebase, Save check, the types and `Record<..>` tables, the test fixture): grep the const and add the member to every place in one edit.
- `.notice` is a flex row: a sentence with links inside it goes in one span; a single-cell `td colSpan` row in a table whose `td:last-child` is nowrap/1% needs its own class, never a bare `td[colspan]` rule (it also hits ConfirmRow and DuplicateRow) (86c).
- A new stub key set by a UX state also goes into check.js load()'s default `/__set` reset string, or it leaks into every later state (86e copygone).
- A separator between inline-block parts: a no-break space on both sides of the dot, inside the part before it (a plain trailing space collapses to 0 px at the end of an inline-block); a UX probe runs in the browser, so pass any Node value (width) as an argument (87a).
- When a helper's signature is pinned by a `*_tests.rs` sibling (remove_files.rs `select`), add the new rule as a step in the caller instead of changing the helper.
- When a decision reverses a rule, grep the integration tests (`crates/*/tests/`) for the old rule too, not only the `*_tests.rs` sibling, and report a superseded pin instead of editing it. A name prefix two crates must agree on (e.g. the gateway's `strata-` rows) is one const in `pai-core`, never a copy per crate.
- `check_shadow_values` runs the per-key checks before the shared text rule (`b94_12` expects `not-a-number` for a blank); a control moved into `.save-actions` drops its standalone margin with a `.save-actions > x` rule, no new class (SE4, 113).
- Upstream Strata's packaging scripts refuse a package folder that already exists (`package_engine.py`, immutable packages): a new shape step writing under `shapes/` runs after the shapes wipe and wipes its own CMake build folder first (NC1, 2026-12-20).
- A Strata engine package's build-id is the first 12 commit hex plus `+rocm-x86_64` (verify_pkg.py's BUILD_ID_RE requires the `-x86_64` platform suffix), not the framework shapes' full-commit `{}+rocm` form (`shape_package_command`): copying the shape form fails packaging verification (NC2, 2026-12-21).
- verify_pkg.py's licence check imports lib_notices in its own process: a package that passed package_engine_wrap.py is still refused by verify unless verify runs through verify_pkg_wrap.py, which adds the same libomp rule (NC2, 2026-12-21). A rule a Strata validation lives at two sites (release_version, package_version): change both in the same slice.
- pai-app's build.rs needs `PRIVATE_AI_LLAMA_CPP_DIR` on every cargo command that builds it, the Linux `cargo test -p pai-app`/`-p pai-cli` runs included, not only the Windows checks: without it the build panics on the missing clone before any test runs (step 40, 2026-12-21).
- A confirm opened from sibling buttons: every opener returns while any DELETE of the page is in flight, and its state is cleared when a re-read takes its host away.
- A button with an icon beside words takes `icon-button-gap`; `RowConfirm`'s verb is always `#confirm-delete`.
- On a migrated tree an engine's `models.ini` holds the form alone: in the manager, code that reads names or sampling uses `read_models_pool_of` (the view), never `read_models_pool` (raw).
- macOS types can be checked from Linux: `cargo check -p <crate> --target aarch64-apple-darwin` with `CC_aarch64_apple_darwin` and `AR_aarch64_apple_darwin` pointing at stub scripts that only create their output file (the bundled SQLite). Run it when unix code changes: `mode_t` is u16 there, so take `nix::libc::mode_t`, never `u32`.
- A slice that generalises a call or lifts a refusal: grep the old name in every `*_tests.rs`, text pins and `cfg(windows)` tests included.
- A render copies its pool section's trailing blank line, so a change to section separators changes `models@<id>.ini` and can read as a pending restart.
- windows-sys has `SE_GROUP_ENABLED` only under `Win32_System_SystemServices`; `pipe_server::Descriptor` is the module's LocalFree guard.
- `exec::Run` is built literally in exec_tests.rs: per-run bench data goes through `Recorder`, not a new field.
- Un-gating a `cfg(not(windows))` manager body meets Linux-only items: run the Windows check before the last test round.
- A manager refusal the web page does not map shows as `api-other` with its key: a new one needs an fe string only for words of its own.
- A "Copy" status that empties and refills answers in a later microtask even with no clipboard, or the live region never announces it.
- Under the manager, `pai` takes a profile's files from `Backend::linked_files`, never from its own `is_file`: the user of `pai` may not read the models folder, and "not there" then hides "not allowed".
- A new refusal inside a shared lookup or save also meets the writes that put a value back (a sweep's restore, `--restore-to`): list every caller first.
- Moving code out of pai-app can leave a module with no reader: run `cargo test -p pai-app --lib mod_readers`.
- fe strings keys may not hold a `mark`, `hearth`, `logo` or `emblem` segment (HearthMark H3.9). A read added before a write in the bff turns the "manager gone" fixtures that fail every call from 504 into 503.
- A rewrite of an INI line picks the same occurrence as the reader: `instance_profiles::parse` takes the last of a repeated key, `ini::section_keys(..).find` the first.
- fe's Reflow, HearthTokens and NodeHistory70b tests pin every class, overflow-wrap, min-width and forced-colours cascade of index.css: run the whole Vitest suite after any CSS edit.
- A new cli.toml value may not say `private-ai-manager` alone (`private-ai-manager.service` passes): `strings::tests` reads it as the old executable's name.
- A text pin in `*_tests.rs` finds the FIRST `name(` of a function: a new ordering can contradict an old pin there, so grep the function's pins before writing.
- On Windows `Command::creation_flags` replaces the earlier flags: a caller adding one ORs in those the command's builder set.
- The gateway's `GET /v1/models` stays one pass over the names: a table scan per name fails `gw4_a_client_that_never_reads_...`, which lists 2000.
- hyper does not poll a body while its write buffer is full: a stop that relies on a body ending needs a grace bound too.
- Keep `<main>` the same React node with or without the shell: a remounted main breaks the session-end tests that hold it.
- A layout rule on `main > *` or stronger also styles the in-page `<dialog>`: check its specificity against `.dialog`.
- The designer's browser scripts live in the repo root's `build/ux-review/`, not in `fe/build/`.
- While another slice's tester edits tests in the tree, prove no regression by running HEAD's tests against your production files in a worktree of your own.
- A slice that removes a control greps the other pages' Tab-path pins for its name (`InstancePage.test.tsx` `TAB_PATH`), not only its own test file.
- In `fe/ux/check.js` a state's `expect` is read before its `opens`; the name pins need the literal `name: '<state>',`, so a state helper takes an object.
- A new manager refusal needs `checks.rs` and a `case` in the page's `RefusalTable`; `probe_tests.rs` pins `probe::listing`.
- Whether an engine may be started on request is judged in three places that change together: `blocks()` in `switcher.rs`, `blocked` in the bff's `gateway_routes.rs`, `blockerOf` in `GatewayRoutes.tsx`.
- xtask: a runtime package's name, version and licence folder come from `rocm_runtime::{package_of,version_of,licences}`. Trace a new `Obsoletes` or `Conflicts` through each command `install_commands` emits; a check in `xtask install`'s picking of `dist/` does not cover files named on the command line.
- A derive that builds on Linux may come from feature unification: the Windows check catches it.
- A bff SSE upstream reads through `logs::read_frames` and counts in `logs::StreamSlots`; a row rebuilt from a peer's JSON first checks the item is an object.
- A new switching figure goes in `gateway_cfg::SWITCH_KEYS` and in the page's `SWITCH` table (`GatewayBindSection.tsx`), which holds its own bounds and defaults; the names are also listed in `cli.toml`'s `gateway-setting-invalid` and api-contract.md.
- A hand-written section loop over INI text goes through `ini::split_bom`: a reader that sees a first section its check does not is a bypass.
- A new focusable element that a poll can remove goes in GatewayRoutes' `holdFocus` selector, on the failed-read path too.
- A new `button` rule in index.css stays below `.jump ul button` (0,1,2), or NodeHistory70b's forced-colours test goes red.
- A one-frame bff read of the gateway that must tell `unknown-read` apart uses `logs::read_frames`; `observer::converse` folds it into `BadFrame`.
- After a fit refusal the source files, the pair on disk and the running engine can all differ: never derive what runs from the sources or from `pair_moved` (ARCHITECTURE.md "What names the running engine").
- Gateway `state::{Model,Backend,Answer}` are built literally in the src `*_tests.rs`: a new field there breaks them.
- A new fe string key has no `mark`, `logo` or `hearth` segment, even if a brief names it (HearthMark H3.9). A scratch Playwright script on the UX stub needs `bypassCSP: true` to inject CSS.
- A new `table` that must scroll rather than break words needs its own `overflow-wrap: normal` on `th` and `td`, which Reflow R1.1's list must name.
- llama.cpp: with `ggml_build_forward_select` a tensor read by one branch and returned by the other is freed too early (the plan comes from one branch): `ggml_set_output` on it. A single-CPU gallocr re-plans silently: count inside `ggml_gallocr_alloc_graph`.
- llama.cpp: prove scheduler and allocator changes on two CPU `rpc-server` devices with pipeline parallelism off: a single CPU or a pipelined run hides the lifetimes of per-device copies.
- Judge an sccache hit by `sccache --show-stats`, not by a step's duration: an nvcc hit still takes 2 to 20 s alone, more under `-j`.
