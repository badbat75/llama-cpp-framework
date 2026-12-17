# Brief 99: preparing a model for Strata (S8d6; user 2026-12-16 and 2026-12-17)

Criteria are numbered **99.n**; test names cite them so. No em-dashes. Edit no code here. Two sub-slices of the
tester's size, each red then green on its own:

- **S8d6a** (section A, 99.1 to 99.12): where a prepare starts, the scan card, the form, the start and its refusals.
- **S8d6b** (section B, 99.13 to 99.22): the progress row in the Download panel, cancel, discard, the done row and the
  place kept for S8d8; section C holds the strings and the UX check (99.23 to 99.25).

Reads first: `98-strata-web-ui.md` (the engine rule, 98.11 "no Strata, no change"), `48-downloads-and-file-delete.md`
and `50-download-and-picker-polish.md` (the Download panel this extends), `98d-strata-configuration.md` (the instance
profile page of a Strata profile). Design source: `ARCHITECTURE.md` "Strata as the second engine", section (7), S8d6 and
S8d8. API: `fe/briefs/api-contract.md` "GET /api/strata/scan", "POST /api/strata/prepare", "GET /api/downloads".

## 0. What exists, and what the user decided

- **The Download panel** (`DownloadPanel.tsx`) is a `section.download-panel` on the Models list: one job, polled every
  2 s, Cancel, Discard, a done row with a link. There is no Downloads page and this brief adds none (brief 48, choice 1).
- **The API** (S8d5, built): `GET /api/strata/scan?profile=<llama.cpp model profile id>` gives per build: `title`,
  `family`, `model`, `custom`, `canStart`, `files` (role, name, bytes), `missing` and `optionalMissing` (name, role,
  bytes or null), `prepared` (what, name, bytes: **the derived files an install would write**, `strata_prepare.rs`
  `ScanPrepared`); `POST /api/strata/prepare {profile, build, name, mtp, vision, instanceProfile?}` (the request task
  text left `build` out: it is in the contract and required, the index of the build in the scan) answers 202 `{job}`.
  Roles are `model`, `shard1`, `shard2`, `ple`, `mtp`, `vision`. The scan carries **no free space** and no size of what
  the job will download for the MTP layer unless `optionalMissing` gives it.
- **Decided by the user**: a prepare starts when a model is assigned to a Strata configuration; afterwards the page
  offers to delete the llama.cpp part the Strata copy replaces (S8d8, a later slice); the draft vocabulary is `cjk`,
  Strata's default, and is **not a choice** (no control, no word on the page).

## 1. Design choices (and why)

1. **One entry point where the user already is: the Add form of a Strata instance profile.** Its Model select gains
   a second group. Group 1 "Ready for Strata" is today's list (Strata model profiles not yet in the profile); group 2
   "Prepare for Strata" lists the node's llama.cpp model profiles. One control, one decision, no new radio or tab, and
   the user never has to know first that a Strata model profile must exist. It amends 98.8 (same-engine pickers) for
   this one select, on purpose: the second group is the only place a llama.cpp profile is offered to a Strata object.
   Rejected: a second button "Prepare" beside `+` (two doors to one task), a Strata model profile create that
   downloads (the create forms stay as brief 98c made them).
2. **The scan is a card the user reads before one button, not a wizard.** Choosing a llama.cpp profile scans it at once
   and shows, in one place: the build, what Strata found, what is missing, two switches, what will be written, the
   name, **Prepare**. Three steps (choose, read, press), none with its own page.
3. **Missing required files stop the prepare, in words.** The job never fetches the GGUF files (the first form,
   `strata-files-missing`): the card says which ones and links to the Models list, where the llama.cpp download
   fetches them. Prepare is disabled with its reason as visible text (brief 92), never a silent grey button.
4. **The model page offers it too**: "Prepare for Strata" on a llama.cpp model profile opens the same card in place,
   with no instance profile (the user adds the result to one later, as the design says).
5. **Progress stays one panel**, extended: a Strata row says Strata and its phase. The panel is also mounted on the
   Strata instance profile page and the llama.cpp model profile page (only a Strata row shows there), so the user
   who started a prepare watches it where they started it, without a trip to the Models list.
6. **Nothing is computed that the API does not give**: no free-space check (the scan has none), no estimate of time.
   The card says how much will be written (the sum of `prepared` and, with the draft layer on, what it fetches when
   `bytes` is known). Review item for the user: a node-folder free-space figure would let the card warn before a
   40 GB write; it needs a field in the scan (below).

## A. S8d6a: the card and the start

**Where.**

- **99.1 The Add form of a Strata instance profile.** The select of `instance-profile-models-add-label` gains
  `<optgroup>`s, only when the profile is Strata's and the node lists a llama.cpp model profile: group labels
  `prepare-group-ready` ("Ready for Strata") for today's options, `prepare-group-prepare` ("Prepare for Strata, from
  llama.cpp") for the llama.cpp model profiles by name (names of 28/V2b: unnamed ones by id, as today). A profile with
  no llama.cpp model profile shows no group label, as today. The empty text `instance-profile-models-add-none` is
  drawn only when both groups are empty. A llama.cpp instance profile's form is **unchanged** (98.11: no `optgroup`).
  Choosing an option of group 2 replaces the rest of the form (the Start from choice, the "Name clients select" field
  and the form's own Add button) by the card of 99.3 to 99.9; choosing group 1 again brings them back with what was
  typed. (3.3.2, 1.3.1: `optgroup` is read by the three screen readers as the group of the option.)
- **99.2 The model profile page.** A llama.cpp model profile page of a node that lists two engines draws, right after
  the summary line, a `.secondary` button `prepare-open` ("Prepare for Strata") with `aria-expanded` and
  `aria-controls`; it opens the card in place below it, with no instance
  profile. Pressing it again, or Cancel, closes it and returns the focus to the button. The button is absent on a node
  with one engine (98.11) and on a Strata model profile page. With unsaved edits it stays, and the card says
  `prepare-saved-note` ("Strata scans the saved file of this profile."). **This supersedes brief 2d's 2d.70/2d.80 rule** (02-models.md, "reads nothing else: not `GET /api/engines`"): the llama.cpp model page now reads `GET /api/engines` to know whether to draw the button. A model profile that names no model file: the scan answers 422 `strata-profile-no-model`
  (99.12), not hidden in advance.

**The card** (one component, `StrataPrepare`, used by both; props: the llama.cpp profile id and name, the optional
Strata instance profile id and name, `onStarted`).

- **99.3 The scan.** On mount (or when the choice changes) the card sends `GET /api/strata/scan?profile=<id>`, once, and
  shows, in a `p role="status"`, `prepare-scanning` ("Scanning {0} with Strata…") with a skeleton line; the focus does
  not move. The answer replaces it with `prepare-scanned` ("Strata found {0} to prepare.", {0} the build title, or
  `prepare-scanned-many` "Strata found {0} models in this file. Choose one." for two or more) in the same status
  (4.1.3). A read in flight is dropped when the choice changes (no old answer drawn for a new choice). The card's own
  `h3` is `prepare-title` ("Prepare {0} for Strata"), it holds the focus when the card opens from the model page
  (`tabindex="-1"`, 2.4.3); from the Add form the focus stays on the select.
- **99.4 Several builds.** With two or more builds a native radio fieldset (legend `prepare-build-legend`, "Model to
  prepare") lists them in answer order, each label the build's `title` with `family` as a muted second line; the first
  is checked; one Tab stop and arrows, as 98.3. With one build there is no radio: its title is the card's first line.
  A `custom` build adds the muted line `prepare-custom` ("Strata has no known recipe for this fine-tune: it is
  prepared as a custom model and named by the name below.") (3.3.2).
- **99.5 What Strata found.** For the chosen build a `ul` headed `prepare-found` ("Found"): one item per `files` entry,
  the role's word by `prepare-role-<role>` (`model` "Model", `shard1` "Model, part 1", `shard2` "Model, part 2", `ple`
  "Embedding table", `mtp` "Draft layer (MTP)", `vision` "Picture reader") then the file name (mono, wraps with
  `overflow-wrap: anywhere`) and its size by `fileSize` as muted text. An empty `files` says nothing (the missing list
  below says why). No table: one column of items reads at 320 px without a fold (1.4.10).
- **99.6 What is missing.** `missing` (required) gives a Notice (icon, no role: it is read in order, not announced) above
  the Prepare button: `prepare-missing` ("Strata needs {0} file(s) this model does not have yet:" as `{0}`
  filled by the count) and a `ul` of `prepare-missing-item` ("{0}, {1}": name and size, `prepare-size-unknown` when
  `bytes` is null), then the line `prepare-missing-next` ("Download the missing files with the llama.cpp download on
  the Model profiles page, then scan again.") with a link `prepare-models-link` to `#/profiles/model` and the button
  `prepare-scan-again` (`.secondary`, "Scan again", re-sends the read; the status says `prepare-scanning`). **Prepare
  is disabled** (the page's disabled-control way: `aria-disabled`, `aria-describedby` the Notice) while `missing` is
  not empty or `canStart` is false (1.4.1: the reason is text, not colour; 3.3.2). When `canStart` is false the visible reason is `prepare-cannot-start` ("Strata cannot prepare this model: its scan found no usable build."), in the same Notice place.
- **99.7 The two switches** (the page's Switch pattern, each with a label and a hint, `SelectField` not used):
  - `prepare-mtp` ("Build the draft layer (faster answers)") hint `prepare-mtp-hint` ("Strata fetches the draft
    layer's weights from Hugging Face, {0}, and builds a draft layer on this node. Off prepares the model without it.",
    {0} the size from the `optionalMissing` item of role `mtp`, else `prepare-size-unknown`); **on by default**
    (preference: it is Strata's own speed feature and the user chose `cjk` as its default vocabulary; the vocabulary
    is not mentioned).
  - `prepare-vision` ("Include the picture reader") hint `prepare-vision-hint` ("Lets the model read pictures. Uses the
    picture reader file found next to the model."). On when `files` holds role `vision`, **disabled and off** with
    `prepare-vision-none` ("No picture reader file was found next to this model.") when it does not; a disabled switch
    keeps its hint reachable (brief 92, 1.4.13). The Strata prepare never fetches this file.
  Both send as booleans. (4.1.2: native `role="switch"` or the project's Switch with its name from the label.)
- **99.8 What will be written.** A muted `p` `prepare-writes` ("About {0} will be written to this node's models folder
  for Strata."): the sum of `prepared[].bytes` of the chosen build, plus the `mtp` size when the switch is on and its
  `bytes` is known; with every figure unknown the line is not drawn. Under it a `ul` (collapsed behind nothing: at most
  a handful) of `prepared` items: `what`, then the name, muted. It sets expectations; it does not claim to check the
  disk (see 99.12).
- **99.9 The name and the instance profile.**
  - A `TextField` `prepare-name` ("Name of the Strata model profile"), hint `prepare-name-hint` ("The new model profile
    this makes in Strata's own list. The llama.cpp profile is not changed."), prefilled with the llama.cpp profile's
    name, an unnamed profile's id, trimmed, never empty on send (a blank is refused client-side with
    `api-invalid-model-profile-id`, the page's existing text, before any send).
  - With an instance profile (the Add form), a plain `p` `prepare-adds-to` ("When it is ready it is added to {0} as a
    configuration: switched on if nothing in {0} is on, otherwise off.", {0} its name). Without (the model page): the
    line `prepare-adds-to-none` ("When it is ready, add it to a Strata instance profile from that profile's page.").
  - The Prepare button is `prepare-start` ("Prepare"), primary, with Cancel beside it (the form-in-place order of
    DESIGN.md 5.2: status line, alert and buttons keep their place).

**The start.**

- **99.10 The request.** Prepare sends `POST /api/strata/prepare` with exactly `{"profile", "build", "name", "mtp",
  "vision"}` plus `"instanceProfile"` only from the Add form. While it runs the button reads `prepare-starting`
  ("Starting…") and every control of the card is `aria-disabled`. A 202 `{job}`: the card closes (the Add form closes
  as the existing add does, the model page's button returns to rest), the Download panel shows the new job, and the
  focus goes to the panel's `h2` (`tabindex="-1"`, 2.4.3, as 48.4). A 504 `client-timeout` shows `prepare-start-unknown`
  ("Not confirmed: the manager did not answer in time, so the preparing may or may not have started. The panel above
  shows it if it did.") in the card's alert, and the panel reads the jobs at once (as 48.8). An answer that is not
  that shape, or a network failure: `request-failed`.
- **99.11 Refusals**, each in the card, the card kept with every choice (3.3.7), by key (keys and statuses:
  `api-contract.md`); the field refusals mark the name field (error under it, `aria-invalid`, focus on it, 3.3.1); the
  others are a `p role="alert"` under the buttons with the focus on Prepare:
  | Status and key | Where | Text key |
  | --- | --- | --- |
  | 409 `model-profile-name-taken` `[name]` (field `name`) | Name | `api-model-profile-name-taken` (existing) |
  | 422 `invalid-model-profile-id` `[name]` (field `name`) | Name | `api-invalid-model-profile-id` (existing) |
  | 409 `download-busy` | alert | `api-download-busy` (existing, its words amended in section C) |
  | 422 `strata-build-unknown` | alert, plus the button `prepare-scan-again` | `api-strata-build-unknown` |
  | 422 `strata-instance-profile-unknown` `[id]` | alert | `api-strata-instance-profile-unknown` |
  | 422 `strata-files-missing` | alert, plus `prepare-scan-again` | `api-strata-files-missing` |
  | 422 `no-model-profile-named` | alert | `api-no-model-profile-named` (existing) |
  | 422 `strata-profile-no-model` `[name]`, `strata-backend-ambiguous` `[list]`, `strata-model-path-bad` `[path]`, `unknown-engine` `[name]` | alert | `api-` + key |
  | 422 `strata-scan-nothing` `[reason]`, `strata-scan-failed` `[reason key, code?]` | alert | `api-strata-scan-nothing`, `api-strata-scan-failed` (the reason text from `strata-scan-why-<x>`, an unknown reason key shown as is) |
  | 401 `session-required` | alert + Sign in dialog | `session-ended-retry`, focus back on Prepare after sign-in |
  | 403 `session-not-administrator` | alert | `session-revoked` |
  | 503 `client-unavailable` | alert | `api-client-unavailable` (existing) |
  | 502, 400 `downloads-malformed`, anything else | alert | `request-failed`; another 422 key `api-other` |
  `strata-scan-failed`'s first value is a key such as `strata-scan-why-exit`; its text is client-side.
- **99.12 The scan's own refusals** (the same table, the read's statuses: 400 `model-profiles-malformed` `request-failed`;
  422 `no-model-profile-named`, `strata-profile-no-model`, `strata-backend-ambiguous`, `strata-model-path-bad`,
  `unknown-engine`, `strata-scan-nothing`, `strata-scan-failed`; 401; 403; 503; 502): the card shows the text in a
  `p role="alert"` where the builds would be, with the button `prepare-scan-again` for `strata-scan-failed`,
  `strata-scan-nothing` and 503; a 422 about the profile (no model, no profile) has no retry (it is not transient). A
  200 with `builds` empty shows `prepare-nothing` ("Strata found no model in this file.") and, when `problems` is not
  empty, the first at most three as a plain `ul` (control characters already dropped by the bff). **Where Strata is not
  installed** the entry points are absent (98.11: no `optgroup`, no button); a scan that still answers `unknown-engine`
  (Strata removed meanwhile) shows its text and nothing else. The card's Prepare is never drawn on a refusal.

## B. S8d6b: progress, cancel, discard, done

The panel is `DownloadPanel`, extended. A Strata row is told by `engine: "strata"`. The Models list, the Strata instance
profile page and the llama.cpp model profile page mount it; the last two with `only="strata"`, so a llama.cpp download
shows only on the Models list as today (their pages have no use for it).

- **99.13 Running.** For a Strata row the `h2` reads `prepare-panel-title` ("Preparing for Strata") and the status
  paragraph (`role="status"`) `prepare-running` ("Preparing {0} for Strata.", {0} the row's `name`). The row's `phase`
  is the manager's own words (Strata's step title, English): a plain `p.muted` (not live) under the status, reading
  `prepare-phase` ("Now: {0}"), drawn only when `phase` is non-null. Then the `<progress>` named by the status
  paragraph (`done` of `total`, indeterminate while `total` is 0) and the figures line `download-progress` (the phase's
  own bytes: a new phase restarts the bar, so no percent of the whole job is claimed), then Cancel `prepare-cancel`
  ("Cancel preparing", `.secondary`). A `phase` that changes announces nothing (4.1.3; 48.12's rule: state changes only
  are announced) and the figures do not either.
- **99.14 Starting.** A row with no `phase` and `total` 0 shows the bar indeterminate and the line `prepare-starting-line`
  ("Strata is starting…"); not `download-progress-starting`.
- **99.15 Cancel.** As 48.13 with `prepare-cancelling` ("Cancelling…") on the button; a 204 reads at once, and the row
  ends `cancelled` after the manager has stopped the child (up to 30 s: the button stays `aria-disabled` and the status
  keeps `prepare-running` until then, not a false "cancelled"). The focus goes to Discard when the state changes (2.4.3).
- **99.16 Cancelled.** `prepare-cancelled` ("Preparing {0} was cancelled. The files already fetched are kept: prepare it
  again to resume, or discard them.") and the button `prepare-discard` ("Discard partial files", `.secondary`);
  discarding sends `DELETE /api/downloads/{job}?discard=1`, the button reads `prepare-discarding` while it runs.
  A 204 removes the panel and the page's status line says `prepare-discarded` ("The partial files of {0} were
  discarded.") with the focus on `#page-heading`, as 48.16. A 422 `strata-discard-unsafe` shows `api-strata-discard-unsafe`
  in the panel's own alert, the row stays and Discard stays active; 409 `download-running` and the other answers are
  48.19's.
- **99.17 Failed.** `prepare-failed` ("Preparing {0} failed: {1}") with the reason by `error.key` as 48.15 (the
  `download-failed` text as is, and the rest of the mapping unchanged); a key the page does not map shows the manager's
  text through `download-failed`'s `args[0]` path; none, `prepare-failed-unknown`. Then `prepare-failed-next` ("The
  files already fetched are kept: prepare it again to resume them, or discard them.") and Discard (99.16). A long
  reason wraps (1.4.10).
- **99.18 Done.** The status reads `prepare-done` ("{0} is prepared for Strata.") and then, in the order, plain links:
  `prepare-open-profile` ("Open {0}", {0} the new Strata model profile's name, to its page by the row's `profile`) and,
  when `shadow` is non-null, a `p` `prepare-done-shadow` ("Added to {0} as {1}.") whose second name links the new
  configuration (`shadow` is `<instance profile>/<model id>`: the link goes to `#/profiles/instance/<p>/models/<m>`;
  both parts taken from it, not looked up). A done row whose `shadow` is null (the model page's prepare) shows only the
  first link. The lists and names are read again (the new profile appears), and on the instance profile page the
  Configurations table too; the focus does not move (as 48.17). The row stays until the page is left; announced once
  (4.1.3).
- **99.19 The place for S8d8** (not built here, not drawn here): the done row has one reserved place **after the links
  and before the page's end of the panel**, a `div` that S8d8 fills with the question "Delete the llama.cpp copy?"
  (the Confirm in place of DESIGN.md 5.2, the size it frees, the instance profiles named when
  `model-profile-assigned` blocks it). This slice draws no placeholder, no disabled button and no text for it. It
  needs two things that are **not in the API yet**, which S8d8 adds (bff and contract), so the coder keeps the done row
  a component of its own (`PrepareDone`, one file) taking the row: the source llama.cpp profile id on the row (the
  design says the done row knows it; today's job row has no such field) and the `kept` list of the delete's answer.
  S8d8's criteria are in `99b-strata-delete-copy.md`.
- **99.20 Gone.** A Strata row this visit saw running that the list no longer carries reads `prepare-gone` ("The node
  no longer reports preparing {0}: its manager may have restarted. Prepare it again to resume.") and no button, as
  48.18.
- **99.21 One job at a time.** While any job runs, the entry points stay drawn (a refusal 409 `download-busy` says why,
  99.11), and the form above the panel is not hidden (5, 48 choice 5). The panel is above the page's content on every
  page that mounts it, as the Models list's.
- **99.22 Polling and the session** are the panel's own (2 s, paused while hidden, read at return, no sign-out from a
  poll, `download-poll-stopped`); the Strata pages add no second poll.

## C. Strings, accessibility, the UX check

- **99.23 Strings.** Every text above is a key of `fe/src/strings/en_US.json`; the proposed English texts are in the
  table below; none inline. Existing strings **amended**: `api-download-busy` becomes "A download or a preparation is
  already running on this node. Wait for it to end, or cancel it, then try again." (it is also shown by the llama.cpp
  create form: its tests assert the key, not the text).
- **99.24 Accessibility.** Each requirement cites its criterion above. Beyond those: the card's `p role="status"` is
  mounted from the start (Notice with no role for the missing list); every control has its label or `aria-labelledby`
  (1.3.1, 4.1.2); focus after a refusal is on the field or the button as 99.11 says (3.3.1, 2.4.3); no focus is lost
  when the card swaps the form's rest (the focus stays on the select); the disabled Prepare and the disabled picture
  switch keep the reason as text and are reachable (brief 92, 1.4.13); the optgroup names the group (1.3.1); colours,
  focus ring, target size (24 px minimum, 2.5.8) and the Switch are the existing tokens and classes, no new token or
  component; 320 px and 200 % text: the file items, the missing items and the long names wrap, no sideways scroll
  (1.4.10, 1.4.4); keyboard: Tab order is select, (build radios), the two switches, Name, Prepare, Cancel; Escape closes
  the Add form as today, not while the start runs; no keyboard trap (2.1.2).
- **99.25 The UX check.** `fe/ux/stub.py` gains `GET /api/strata/scan` (one reply with a build with files found, one
  required missing and one optional missing, and a reply with two builds), `POST /api/strata/prepare` 202 and a refused
  one, and `GET /api/downloads` rows with `engine: "strata"` (running with a phase, cancelled, failed, done with a
  shadow). `check.js` gains these states, each at 1280 and 320 px, light and dark, three browsers, axe clean: the Add
  form of a Strata profile with the grouped select, with the scan card (ready), with a missing file (Prepare
  disabled), with two builds; the model page with the button and the card open; the panel running, cancelled, failed,
  done. One state at 200 % text.

### Strings (proposed keys, English; the coder files them, the tester cites keys)

The section B strings (`prepare-panel-title` onward, `api-strata-discard-unsafe`) land with S8d6b; the rest with S8d6a.

```json
"prepare-group-ready": "Ready for Strata",
"prepare-group-prepare": "Prepare for Strata, from llama.cpp",
"prepare-open": "Prepare for Strata",
"prepare-saved-note": "Strata scans the saved file of this profile.",
"prepare-title": "Prepare {0} for Strata",
"prepare-scanning": "Scanning {0} with Strata…",
"prepare-scanned": "Strata found {0} to prepare.",
"prepare-scanned-many": "Strata found {0} models in this file. Choose one.",
"prepare-nothing": "Strata found no model in this file.",
"prepare-scan-again": "Scan again",
"prepare-build-legend": "Model to prepare",
"prepare-custom": "Strata has no known recipe for this fine-tune: it is prepared as a custom model and named by the name below.",
"prepare-found": "Found",
"prepare-role-model": "Model",
"prepare-role-shard1": "Model, part 1",
"prepare-role-shard2": "Model, part 2",
"prepare-role-ple": "Embedding table",
"prepare-role-mtp": "Draft layer (MTP)",
"prepare-role-vision": "Picture reader",
"prepare-missing": "Strata needs {0} file(s) this model does not have yet:",
"prepare-missing-item": "{0}, {1}",
"prepare-size-unknown": "size unknown",
"prepare-cannot-start": "Strata cannot prepare this model: its scan found no usable build.",
"prepare-missing-next": "Download the missing files with the llama.cpp download on the Model profiles page, then scan again.",
"prepare-models-link": "Model profiles",
"prepare-mtp": "Build the draft layer (faster answers)",
"prepare-mtp-hint": "Strata fetches the draft layer's weights from Hugging Face, {0}, and builds a draft layer on this node. Off prepares the model without it.",
"prepare-vision": "Include the picture reader",
"prepare-vision-hint": "Lets the model read pictures. Uses the picture reader file found next to the model.",
"prepare-vision-none": "No picture reader file was found next to this model.",
"prepare-writes": "About {0} will be written to this node's models folder for Strata.",
"prepare-name": "Name of the Strata model profile",
"prepare-name-hint": "The new model profile this makes in Strata's own list. The llama.cpp profile is not changed.",
"prepare-adds-to": "When it is ready it is added to {0} as a configuration: switched on if nothing in {0} is on, otherwise off.",
"prepare-adds-to-none": "When it is ready, add it to a Strata instance profile from that profile's page.",
"prepare-start": "Prepare",
"prepare-starting": "Starting…",
"prepare-start-unknown": "Not confirmed: the manager did not answer in time, so the preparing may or may not have started. The panel above shows it if it did.",
"api-strata-build-unknown": "The model was scanned again and no longer matches the one you chose. Scan again, then prepare.",
"api-strata-instance-profile-unknown": "Strata has no instance profile {0}: nothing was prepared.",
"api-strata-files-missing": "A file Strata needs is missing, so nothing was prepared. Scan again to see which.",
"api-strata-profile-no-model": "The model profile {0} names no model file, so Strata cannot scan it. Pick its model file on its page first.",
"api-strata-backend-ambiguous": "More than one Strata backend is installed ({0}), so the scan cannot choose one.",
"api-strata-model-path-bad": "The model file `{0}` is not an absolute path, so Strata cannot scan it.",
"api-strata-scan-nothing": "Strata found no model to prepare in this file: {0}",
"api-strata-scan-failed": "Strata's scan gave no usable answer, because {0}. Scan again, or update Strata.",
"strata-scan-why-exit": "it exited with code {0}",
"strata-scan-why-signal": "it was ended by a signal",
"strata-scan-why-answer": "its answer is not in the form this node reads",
"strata-scan-why-cap": "its answer is too long",
"strata-scan-why-bound": "it did not finish in time",
"strata-scan-why-start": "it could not be started",
"strata-scan-why-unsafe": "its working folder would be made where a link or a folder of another owner sits",
"strata-scan-why-rollback": "a write failed and the model list could not be restored: check Strata's model profiles",
"api-strata-discard-unsafe": "The partial files are not removed: their folder is a link or nested too deep to remove safely. The row stays listed.",
"prepare-panel-title": "Preparing for Strata",
"prepare-running": "Preparing {0} for Strata.",
"prepare-phase": "Now: {0}",
"prepare-starting-line": "Strata is starting…",
"prepare-cancel": "Cancel preparing",
"prepare-cancelling": "Cancelling…",
"prepare-cancelled": "Preparing {0} was cancelled. The files already fetched are kept: prepare it again to resume, or discard them.",
"prepare-discard": "Discard partial files",
"prepare-discarding": "Discarding…",
"prepare-discarded": "The partial files of {0} were discarded.",
"prepare-failed": "Preparing {0} failed: {1}",
"prepare-failed-unknown": "Preparing {0} failed.",
"prepare-failed-next": "The files already fetched are kept: prepare it again to resume them, or discard them.",
"prepare-done": "{0} is prepared for Strata.",
"prepare-open-profile": "Open {0}",
"prepare-done-shadow": "Added to {0} as {1}.",
"prepare-gone": "The node no longer reports preparing {0}: its manager may have restarted. Prepare it again to resume."
```

`api-unknown-engine`, `api-no-model-profile-named`, `api-model-profile-name-taken`, `api-invalid-model-profile-id`,
`api-client-unavailable`, `session-ended-retry`, `session-revoked`, `request-failed`, `api-other` and the download
panel's own texts exist and are reused. `strata-scan-why-*` are the client's texts for the reason key the manager
sends, as `checks.rs` `scan_reason` says; the scan's `problems` (Strata's own English) are shown as they came.

## D. For the user to review (my choices)

1. The prepare starts from the Add form's select, as a second group (no new button on the instance profile page).
2. The draft layer switch is **on by default**; the picture reader is on only when its file was found; neither
   is a choice about vocabulary.
3. Name defaults to the llama.cpp profile's name; a clash with a name in Strata's own pool is a field refusal.
4. A model page prepare adds nothing to an instance profile (as ARCHITECTURE's S8d6 bullet says).
5. The card never fetches GGUF files: the missing ones are sent to the Models list's download.
6. **API gaps I found, not worked around**: no free space in the scan (the card cannot warn before a 40 GB write);
   no `source` llama.cpp profile id on the job row (S8d8 needs it); the row's `phase` is Strata's English, not a key.
