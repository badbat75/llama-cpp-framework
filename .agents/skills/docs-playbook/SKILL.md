---
name: docs-playbook
description: How the docs agent keeps the project docs accurate, and the pitfalls met so far. Use when editing README, AGENTS.md or docs/.
---

Rules are in `AGENTS.md`. Format of this file: `AGENTS.md`, under "Skills". Guides in `docs/`: the
`write-docs` skill and `docs/AGENTS.md`.

## How to

### Starting

- `main` moves while you work: `git log --oneline -5` and `git status --porcelain` first, and read the
  commits since the brief's base. A brief can already be done (look for "Docs:" commits).
- Read `fe/` and `crates/` with `git show HEAD:<path>`: the working copy can hold another agent's unfinished
  slice. Check a file is tracked (`git ls-files --error-unmatch`) before citing it.
- Before the final pass, read the log and status again and re-check every "not built", "no page of its own",
  "open" claim against the new HEAD.

### Sourcing a fact

- Read the code that decides a rule, not its doc comment or the prose, which lag:
  - who may control/configure: `allowed` and `TokenFacts` in `crates/manager/src/manager/windows.rs`,
    `PAI_GROUP` and the per-call authorization in `manager/service.rs`, the polkit rule in
    `xtask/src/linux/system_files.rs`;
  - content checks: `check_contents` in `manager/service.rs` (which checks, in order), `pai-core`
    `checks.rs`, `server_cfg::check`; the model-file and memory checks are the manager's
    (`check_model_files`, `check_render_memory`), not in `checks.rs`; a check judges by its call
    site's arguments, not its signature (`server_file(contents, "")` and
    `models_file(..., NO_MODELS_MAX)` pass no pool cap since IP3c, the fit judgments living in the
    render pass);
  - served routes: `router_with*` in `crates/bff/src/lib.rs`; what the pages call: `fe/src/route.ts` and
    the `call(` paths; the nav: `NavHost` in `fe/src/App.tsx`;
  - the 422 `field`: the TWO `field_of` functions (`model_profiles.rs`, `server.rs`), which differ;
  - packages: `Component::ALL` (`xtask/src/common/components.rs`), `macos_pkg::COMPONENTS` (full and
    `--minimal` counts differ), `deb_scripts`/`rpm_scriptlets` in `system_files.rs`;
  - licences, per product: `readme()`, `installer_page()`, `rpm_license()` in
    `xtask/src/common/licenses.rs`.
- Read a string's current value in `crates/core/strings/cli.toml`, `fe/src/strings/en_US.json` or the `.wxs`
  before quoting or paraphrasing it; grep the key, since a test can pin a dropped text's absence, and when a slice
  removes a filter grep the VALUES too: a kept string can come to describe the old trigger of its branch (S22's
  add-none text), report the mismatch instead of fixing it.
- A llama.cpp rule is readable offline in the clone under the RECORDED build root (the `llama_cpp_dir` line of
  `build/linux/config-build.toml`); paths move between releases, so read them there.
- PowerShell syntax is Windows PowerShell 5.1's; a Rust lint is checked in a scratch crate under
  `/tmp/opencode`; an npm lock claim with `npm ci --dry-run` on a copy of the two JSON files.
- Count from the code and say what you counted: guarded methods with `grep -c "async fn .*_as("
  crates/manager/src/manager/dbus.rs`; `[Server]` keys from `FIELDS` in `crates/bff/src/server.rs`; tests with
  `grep -cE '#\[(tokio::)?test(\(|\])'` (attributes, not a run, which can be larger); isolated phases
  with `grep -c 'isolated('`; UX states from `STATES` in `fe/ux/check.js`.
- A suite's dated count belongs to the commit it cites: recount only a suite a commit changed. Date one test
  with `git log --oneline -1 -S "<fn name>" -- <suite>`.
- Cite a CI run by its id and the commit it ran on (from the coordinator's commit; no web fetch), and settle
  only what its steps ran: CI's MSI install, repair and uninstall are silent.
- Say "type-checked only, not run on Windows" beside a Windows fact until a run settles it; what only that run
  can settle goes in `installer/AGENTS.md`'s open checks and `installer/TEST-PLAN.md`. "Text-checked" there
  means xtask's tests read the `.wxs`, never a WiX compile.
- Before "X no longer writes Y", grep every caller of the default behind it and scope the claim to the commit.
- A refusal no test carries is written as the code's mapping, never as measured. A design's parenthetical or a
  planned item is not a fact: mark it planned.
- A manager default is live on this machine only when the deployed render shows it (`/etc/llama.cpp/`, its
  mtime against the commit): the pool's own values can predate a slice.
- A hand-read figure names its engine, process, model and date, and is labelled an observation.

### Where a fact belongs

One page states a fact in full; the others carry one line and link there.

| Fact | Full statement |
| --- | --- |
| who may configure on Windows (pipe, group, ACLs), the MSIs, their test plan | `installer/AGENTS.md`, steps in `installer/TEST-PLAN.md` |
| a manager method: arguments, reply, D-Bus and pipe shapes, protocol number; service-manager state (start at boot) | "Through the manager" of `crates/README.md` |
| every content check (server, model profile, address, memory, GPU probe) | its "manager runs every content check" bullet |
| per-file source map, conventions, config files, `pai` commands, test topology | `crates/README.md` (no `crates/manager/README.md` exists) |
| a route, its JSON, statuses, keys, time limits; sign-in and sessions; the web UI's routes | `crates/bff/README.md` (links to `crates/README.md` for what the manager does) |
| a planned route | `ARCHITECTURE.md`; `fe/briefs/api-contract.md` copies it, marked proposed |
| what the user sees | `fe/DESIGN.md` and `fe/briefs/` (the designer's) |
| build root, cargo target dir, the minimal build, sccache and its nvcc gate, llama.cpp patches and options | `docs/build-compiling.md` (patches: `patches/llama.cpp/README.md`) |
| phases, options, what to re-run, footguns | `docs/build-pipeline.md` |
| package contents, units, maintainer scripts, instance readiness, shipped defaults | `docs/build-packaging.md` |
| macOS, its CI | `docs/build-macos.md` |
| designs, outside-product findings with citations | `ARCHITECTURE.md` (the architect's) |
| steps, requirements | `PLAN.md` (the coordinator's) |

- Not yours, report instead: `ARCHITECTURE.md`, `PLAN.md`, `fe/DESIGN.md`, `fe/briefs/`, skills,
  `.opencode/agents/`, strings, code comments with logic beside them (unless the brief assigns them).
- `AGENTS.md` is loaded by every session: its Map bullets are pointers, never a copy of the guide. Before
  cutting a fact from it, grep the guide and move it there if missing.
- A design record built since: its heading becomes "built (<sha>)", "What exists." becomes "What existed when
  this was designed.", a later change goes in an "As built" paragraph, "Done when" stays (when the brief
  assigns `ARCHITECTURE.md`).
- A closed "Known gaps" item of `installer/AGENTS.md` is removed AND becomes a test plan check.
- In the web docs "administrator" means a member of `pai`.
- Do not merge the two CPU counts: `limits.Threads` is the bff's own count, the node's `cpuThreads` the
  manager's. Memory is judged against the server profile's `Devices`, not the node.
- `docs/` publishes only top-level `.md` and `docs/assets`; `docs/architecture/*.html` (hand-drawn SVG) and
  `docs/flyer/` are read by no check, `docs-site --check` included. Verify an SVG edit by XML-parsing every
  `<svg>` block and rendering the figure with the fe/ux Playwright chromium, which catches a text or edge
  collision. Fit a label to its `rect` (`.t-small` about 5.5 px a character, `.t-title` about 7.5), and move
  its "Source: ... <date>" only when the built parts were checked.

### Grep the repeats

Grep the old word, path, count and signature in every `.md` (counts in words too: `five`, `all five`), in the
`scripts/` headers and in `.github/workflows/*.yml` comments. Where changes spread:

- Who may configure / authorization: `Administrators`, `administrator`, `auth_admin`, `auth_self`, the action
  id: `AGENTS.md` (both machine-tree bullets), `installer/AGENTS.md` and `TEST-PLAN.md`, both crate READMEs,
  the root `README.md`, `docs/build-packaging.md`, `ARCHITECTURE.md`, `fe/`.
- Who does what (roles): `AGENTS.md` (Commands, Roles, "Cycle:"), `.opencode/agents/*.md` with their
  `description:`, the playbooks, `PLAN.md`'s Definition of Done.
- A new web UI view: `crates/bff/README.md` (intro, route table, "The web UI"), the `AGENTS.md` overview, the
  root `README.md` intro. A new web UI check: `AGENTS.md` Commands, `coder.md`, the bff README.
- A model profile route: the bff README's intro, route table, each section of "The model profile routes",
  "What has run", the fe route table and its bullets, "Tests".
- Sign-in, session or the API key's withholding: `canConfigure`, `role`, `withheld`, `session-free`, `without
  sign-in` in the bff README (intro, tables, session section, fe section), `AGENTS.md`, `README.md`.
- The listen address or `Host` guard: the bff README, `AGENTS.md`, `ARCHITECTURE.md`, `README.md`,
  `installer/AGENTS.md`. The names are re-read on an unknown `Host` unless `[Bff] Hosts` is set.
- A `[Server]` key or a memory or address rule: the checks bullet and source map of `crates/README.md`; the
  bff README's values, save and 422 rows; `fe/briefs/api-contract.md`.
- A manager protocol change moves four numbers in `crates/README.md`: the guarded-method count, its signature
  list, the `Version` number with what it added, the source map's row. A verb or reply pair added with no
  `PROTOCOL` bump needs the sentence saying the number does not name it. A widened row: grep the old signature
  in `.md` and `.rs`.
- A document field: the route row, the "exactly N fields" lead and the 200 row. A route with its own bound:
  `keep the 5 s`, `limits the service runs with`, `504`, `routes that write a file`.
- A package added, split or renamed: `docs/build-packaging.md`, `build-pipeline.md`, `build-macos.md`,
  `README.md`, the `release` skill (package files and upload globs); macOS shares `components::of` and
  `file_stem`.
- A crate: `AGENTS.md` (Commands, GNU list, Map), the `release` skill's version list, `coordinator.md` and
  `coder.md`, the workspace row of `crates/README.md`, the `README.md` tree and command table.
- An xtask argument: `build-pipeline.md` (Options, re-run), the `README.md` command table,
  `build-compiling.md`, `build-packaging.md`, `build-macos.md`, the `scripts/0N-*` headers.
- A folder or custom action of llama.cpp's MSI: `installer/AGENTS.md`'s product and ACL tables, defines and
  scripts lines, the test plan, and the removal dialog's text in `llama.cpp.wxs`. A program shipped or
  retired: grep its exe name in `TEST-PLAN.md`, which nothing checks.
- A tree or layout change: `engine_config_dir`, `system_config_dir`, `/etc/llama.cpp`, `/etc/private-ai`,
  `/var/lib/llama.cpp`, the per-user paths, the config table and uninstall line of `README.md`, and the import
  flows keyed on a file being absent.
- A CI run gone green or an OS gap closed: `untested`, `never run on a`, `type-checked only`, `not run on
  Windows`, `latest green run`, `no green run`, `have never run`, `does not yet`, `Unlike Linux`.
- A closed `PLAN.md` step: grep `step <N>` and point to the file that now holds it.
- A test-topology change: the comments of `crates/*/src/tests/*.rs` and `service_tests.rs`, and the playbooks.
- A retired name or verb (grep to find live mentions): `assignments.ini`, `models.ini.disabled` and per-user
  `presets.ini` outside macOS and the import, `pai-config` outside the MSI stopper and `login.rs`; a manager
  verb against `RETIRED_VERBS` in `assignments_lint.rs`. Dated records keep theirs with an inline "(retired,
  <sha>)". Judgement points listed by write verb go stale with each retirement: name the stable scope (the
  render pass, its start and the writes that re-render) instead.

### Renames and moves

- A moved directory: grep the old path in both slash styles and `-p <old-package>`, and fix the relative links
  inside the moved files. A crate split: take the packages from `cargo metadata --no-deps`, grep `module::item`
  names, check each path against `ls crates/<crate>/src`.
- A renamed heading renames its anchor: grep `#<old-slug>` in every `.md`.
- A repo-wide word rename: mark first what stays (llama.cpp's own words, bench.db data such as
  `run_param.scope` `preset`, WiX `Component Id`, quoted design titles, logs of an older layout), `sed` on a
  word boundary, then read every changed line.

### Editing a file

- Re-read a file before editing it and after every write: the tree moves, and a write can land silently undone.
- Many lines are paragraphs thousands of characters long: view them with a small Python `re` script printing a
  short window, and replace an exact substring with `assert s.count(old) == 1`. Afterwards count `(` and `)`
  on the line: a bullet can sit inside one outer parenthetical.
- Start an Edit `oldString` mid-line: Read's line prefix makes an indent look one space wider.
- Raw strings for Windows paths in Python (`\b` becomes a backspace): `grep -c $'\x08'` after.
- A table row is ONE line: every `^|` line ends with `|`. bff README prose wraps near 100 columns, `fe/ux/README.md` near 78 (Prettier excludes `fe/ux/`, it wraps by hand); `fe/briefs/` are wrapped by hand.
- Check the em-dash in `git diff -- <your paths>`, not in the whole file (`AGENTS.md` quotes the glyph).

### Running a check

- `cargo run -p docs-site -- --check` only when `docs/`, bench.db or the generator changed; a root or crate
  README, `AGENTS.md` and `ARCHITECTURE.md` need none. Guides: also build with `--out <dir>` (write-docs 8).
- Nothing checks links elsewhere: after moving text, resolve each `](path)` from the file's own dir and each
  `#slug` against the target's headings with a Python pass, fences and inline code skipped. GitHub's slug
  keeps hyphens and drops dots (`### Migration from 2.4` is `#migration-from-24`). The one expected miss is
  `#6-linux-against-windows` in `docs/AGENTS.md` and `write-docs`.
- `cargo test -p pai-bff` prints one block
  per suite: scope with `--test <name>` (or `--lib` for `src/tests/`) and grep `test result`; a red on a dirty
  crate (`git status --porcelain -- <crate>`) is the coder's, its total no fact.
- A bff route by hand with no manager: the debug `pai-bff` with `PRIVATE_AI_DATA_ROOT` set and a port in
  `<root>/system-config/bff.ini`; a manager route answers 503.
- A printable page: Playwright from `fe/ux/node_modules/playwright`, in a script under `/tmp`,
  `page.pdf({preferCSSPageSize: true, printBackground: true})`, then `pdftoppm -r 60 -png`.
- Never `cargo doc` a crate that depends on `pai-app`: its build script needs the clone, and a failed run
  poisons the cache. Restore with `PRIVATE_AI_LLAMA_CPP_DIR=<clone> cargo test -p pai-cli --lib`.

## Pitfalls

- A source about something similar looks like a source, but is only a hint.
- The last docs commit is no baseline for a served/not-served claim: check it against HEAD's routes.
- A slice id, a file or a step you did not read is made up: grep `ARCHITECTURE.md` and `PLAN.md`, `git ls-files`.
- `PLAN.md` step numbers are reused, and the installer test plan numbers its own steps.
- A code comment's pointer into `PLAN.md`, a `xtask` message or a commit's reason can be stale: cite the code, report it.
- A later ruling in a brief reverses an earlier item: look for "Superseded:", and check layout claims in the component and `fe/src/index.css`.
- A brief's JSON may be shortened and its "not built" line outdated; the fe can call a route the bff lacks (bare 404, no JSON body).
- A fe mirror of a Rust list has a shorter name (`MODEL_PROFILE_STAY_KEYS` is `STAY_KEYS`): grep before naming it.
- Absolute sentences ("No config file is shipped", "the only write that") break with the next package or route.
- A 504 means only an unknown write outcome; a write that landed is 200 even when the read back times out.
- `session-not-administrator` (403) ends a signed-in user's session; `client-not-authorized` (502) is the bff's own account refused.
- The server file is named after the server profile, equal to the instance id only by the shipped default.
- Windows: the manager reads the client's TOKEN (a new group counts at the next logon), sign-in reads the group database (at once).
- "As an administrator" in a test plan: a manager call needs `pai`, a hand edit of `%ProgramData%\llama.cpp\config\` an elevated Administrators member.
- Per-user model files are `presets.ini`(`.disabled`), the manager's `models.ini`: the import is the rename point, and a machine can hold both.
- `crates/app/build.rs` and `scripts\common.ps1` ignore the recorded build root, so a doc command naming the clone takes `llama_cpp_dir` from `build/linux/config-build.toml`, never a literal `build/linux/...` (one left: the `llama.cpp-cmake/bin/` copy path in `docs/build-compiling.md`).
- A `](#slug)` to a bolded bullet resolves nowhere; a repeated heading's bare slug is the first (`### The list` in the bff README).
- `grep` here is ugrep (a `.{0,120}` context regex fails, "exceeds complexity limits"): use Python; `pgrep -f cargo` matches your own argv, use `pgrep -xc cargo`.
- `npx prettier --check fe/briefs/<file>` warns by design; `npm --prefix fe run format:check` decides.
- A fixed-height print page with `overflow: hidden` hides overflow: compare `scrollHeight` and `clientHeight` in print media. SVG paints in document order.
- Never search from `/`: it hangs on the busy data disk; cite the upstream repository at its commit.
