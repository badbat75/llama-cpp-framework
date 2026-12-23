---
name: reviewer-playbook
description: How the reviewer reviews the coder's changes in this project, and the pitfalls met so far. Use when reviewing a diff before it is committed.
---

Rules are in `AGENTS.md`. Format of this file: `AGENTS.md`, under "Skills".

## How to

- Check a change's FFI against the C header it mirrors: struct layouts and constants (Linux-PAM's
  `_pam_types.h`), who frees what on every error path, and that every handle is closed on every path.
- Check that the packages install what the code names (a PAM service file, a polkit rule, a group): grep
  `xtask/` for the path the code uses.
- A `private-ai` polkit denial: distinguish direct manager D-Bus callers from local `pai-manager` helpers and the root manager's own systemd calls.
- A command chain reproduced from an upstream script: diff it flag-by-flag against the upstream plan line, then check it against every verifier the chain runs afterwards (the NC2 chain dropped build.py's `--build-id`, which verify_pkg.py checks unconditionally; builder-level test pins stay green on the gap) (2026-12-21).
- A validation rule mirrored at a second site (package_version vs release_version): diff the two predicates including any parse/overflow step, and pin the boundary (the five-part refusal) on both sides, not only the newly accepted case (S3, 2026-12-21).
- Two forms merged under one Save bar: trace each form-wide behaviour once per form (409 clash lines, Expand all, the check on an unavailable part, the base after a re-read), not only the save body. A note built from a `clashes` map names only the rows whose line still stands.

## Pitfalls

- Give an unknown Strata import flag a value in refusal tests; otherwise the missing-value check refuses it before the shape-specific mapping runs (NM3).
- A new manager verb reached by the bff: list every refusal key it can return and check status and `field` in that route's mapper, per kind.
- An error variant overloaded by two checks (one `NoInstanceProfile` for a missing target and a missing source): disambiguate on the name the producer echoes, never on the request's field, and pin with a test whose source name differs from the target's, so a request-side comparison goes red (S17c, 2026-12-14).

- Windows account names: one account has several spellings (`user`, `.\user`, `HOST\user`, a UPN); an
  API that accepts one may not accept another.
- `.deb` and `.rpm` are staged in one tree: a file written for one format must not reach the other.
- Check a ruling's named constant or helper (WRITE_TIMEOUT, WriteState) at the wiring site, not only in the handler; numbers parsed from outside need bounds and saturating arithmetic; a status that says "until X ends" needs the code that clears it.
- When a concurrency cap is added, check what an abandoned or late request leaves running: an uncounted check leaks its answer by the queue timing. When a slice reverses a documented rule, grep the old sentence in doc comments, README and api-contract.
- A slice that injects a fake for a side effect (a bind probe, a restart): check that some test makes the fake answer "no", or deleting the guard leaves the suite green (NS5a, 2026-12-10).
- A setting whose empty value means a constant (web.listen meaning 23601): every client-side "did it change" comparison must normalise first, not only the manager's (NS5c, 2026-12-10).
- A CI step that changes state: its `try` opens before the first state-changing call, not after its checks, and a Windows step gated on a group runs under a fresh logon (`Start-Process -Credential`), since the runner's token predates any group add (NS5b, 2026-12-10).
- A leftover can name the wrong mechanism: PLAN.md said "add `model-profile-device-outside` to `KEY_IS_FIELD`", but that mapper takes `values.first()` and the refusal carries `[model, holder, key, device]`; read the producer's values before accepting a wiring fix (reviewer, 2026-12-13).
- `service.rs`'s action-log records are literal text by design, not strings-file text (administrators and scripts read them): `manager_action_log_e2e` pins that the production text, the part before the first `#[cfg(test)]`, carries `action=`/`target=`/`caller=`/`principal=`/`outcome=` and names neither `strings::t(` nor `strings::fill(`. Moving a record into the strings file reds this on purpose: read the producer before "fixing" it (reviewer, 2026-12-13).
- A record (PLAN.md, a doc comment) that credits another fix with a commit hash: verify the hash with `git log -S "<the changed text>" -- <file>` before accepting it; a plan line credited d59fc7bc for ARCHITECTURE.md's NS4 "Protocol 9" line, but that line landed in bbd069e8 and d59fc7bc never touched it (reviewer, 2026-12-13).
- A "this mutant stays green" claim must be traced against every existing pin of the behaviour, not only the new tests: the faithful lazy-resolve mutant also reddened an exact-list pin, so the gap test's real value was the empty-calls assert no existing test made (S20b-4). Mirror rule: an exactness pin (a second error name in the tolerated namespace) is green on the unfixed code too, so state what it kills and trace it against the mutant, not against the regression, and give its variant a name systemd really sends in that namespace (verify the macro in bus-common-errors.h, not just the handler branch) (step 42, 2026-12-21).
- Review a `+` adjacency CSS rule against every DOM state between the two elements, not just the resting one: an optional FieldError that renders between them silently drops the rule out in the error state (S20b-5, defect 3).
- A shared web UI panel wired with a no-op callback (`quietly`) on one page hides a missed per-page criterion: for each callback prop, check the brief's requirement on every page that mounts it.
- A verb whose answer gains a key: check its shape in the bff route's doc comment, crates/bff/README.md and fe/briefs/api-contract.md in the same diff.
- A rule switched by a name prefix: find every `format!` that produces names of that kind and check no other producer, and no client input, can reach the prefix.
- A "makes no manager call" pin on the fake-manager harness is only as strong as its call recorder: `Ip7aServerRefused` records delete verbs only and its file map only catches writes, so a read-silent verb needs the recorder extended, not just the map-empty assert (step 40, 2026-12-21).
- A helper inside a function that takes an injected `Env` (paths) starts reading a global path (`paths::engine_config_dir_of`): every unit fixture building its own `Env` then reads the machine's real `/etc` (DM5). A card-fold override on a form: check every focus-on-error path (Save refusal, 422) opens the card first, `focusField` on a hidden control does nothing (SH2c).
- Entry checks split by engine in `check_shadow_values` (llama.cpp `check_entry_values`, Strata `strata_cfg::entry_values`): check a claim about one arm on the other; a rule added at one check site reaches every caller of it (save, start, import): trace each for empty or untrimmed values (SE1-SE6). A control moved into another parent keeps its refs, effects and ids mounted, and the branch without that parent still renders it (113).
- A derivation added after an existing gate that refuses its input is dead code: trace the gate first. `version::llama_build`'s `is_release_tag` bail preceded and nullified package.rs's new `describe --exact-match`, so the ref suffix was unreachable on every clone (R41 D1, 2026-12-20).
- A version-suffix slice touches every consumer of the version string: trace deb `Version:`, the rpm EVR split (`evr` takes the first `+`, so a second `+` rides in the release), the Depends/Requires min (must stay ref-less and outrank-satisfiable), and the file stems; pin the min-side rule with a test (R41, 2026-12-20).
- A guard that edits INI text: compare the writers' and the readers' idea of a header, bracket and white space (`ini::header_name` is the one rule), and try a section dropped, re-added, repeated, in another letter case. In the record a section is not the profile, its form is.
- A check keyed on "engines that have a form" passes everything for a brand-new id: trace the client that writes the record before the form.
- A start-time migration step: trace its second and third start against every state the newer verbs create (a profile with two forms), not only against its own output.
- A file in a folder the instance's account owns: `O_NOFOLLOW` still blocks on a FIFO; a root reader or writer needs `O_NONBLOCK` and a regular-file check too.
- A record split from its forms: trace a hand edit of a form and a stale twin section through both the next start and the next unrelated save.
- Probe masking with compact JSON; count idle accept loops' places on a shared semaphore; in Windows code check that a system program runs by absolute path and that both sides of a final-path compare drop `\\?\`.
- A "skip if not loopback" guard is checked against every `Bind` choice (an instance may listen on one LAN address only). A held or waiting request: each rule that answers only those already waiting needs a test with a request that arrives after the answer.
- A claim about package scripts is checked for `.deb` and `.rpm` separately, last removal and failed unpack included: rpm has no abort scriptlets, and its `%preun` at removal writes no record.
- A UI sentence inferred from a per-model flag but shown per instance needs a case with two instances serving one model.
- When a reader learns a new input form (a BOM), look at every hand-rolled loop over the same text: a check left blind lets a value through. Where a field rounds its file value, the 409 rebase uses the same dirty predicate as Save.
- llama.cpp: `ggml_set_output` on a host graph input does not protect its per-GPU copy when `n_copies` = 1, and a CPU-only proof cannot show it: prove a graph patch on a backend with its own buffers, and compare the draft's accepted counts, since equal tokens hide a corrupted draft.
- A reader of `journalctl -o json` needs `--all`: without it a `MESSAGE` past 4096 bytes is `null`, and a fake journal never shows it.
- A new poll on a page with unsaved fields is checked against `fe/DESIGN.md`'s list of the reads that sign out, not only against the brief.
