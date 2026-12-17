# Brief 48: downloads with progress, delete with files, the model's origin (CM7)

Criteria are numbered **48.n**; test names cite them so (`48.12`). Four slices of the tester's size, in
this order, each red then green on its own:

- **CM7a** (section A, 48.1 to 48.9): the New model profile form's Hugging Face pick starts a download.
- **CM7b** (section B, 48.10 to 48.21): the Download panel on the Models list, its progress, cancel and
  discard.
- **CM7c** (section C, 48.22 to 48.33): the delete's linked files, on the Models list row and on the
  profile page.
- **CM7d** (section D, 48.34 to 48.37): the origin row on the model profile page.

Design: `ARCHITECTURE.md` "An instance serves only its own model profiles", decisions 2, 3, 4, 5, 8
and 9, slices CM6 and CM7. CM4 to CM7 deploy together: once CM4 lands, a create that sends `hf-repo`
is refused (`model-profile-download-key`), so CM7a must replace it in the same deploy.

---

## 0. What exists (main at d78226ab)

- **The create** (`fe/src/NewModelProfile.tsx`): the Models list's `+` opens the form in place: Name,
  Start from (A model file / A Hugging Face repo / A copy), Create and Cancel. With the Hugging Face
  choice, the shared picker (`fe/src/ModelSource.tsx` `useModelSource`, `ModelSourceFields`) gives
  `hfPick`, the quant row's `value` (`{"hf-repo": "org/repo:TAG", "hf-file"?}`); Create sends
  `POST /api/profiles/model {name, values: hfPick}`, then reads the names and goes to the new
  profile's page. The quant rows (`HfFile`) carry `file` (the first shard), `size`, `shards` and
  `sidecars {mmproj: string|null, drafter: {kind, file}|null}` (`api-contract.md` "GET /api/hf/files").
- **The delete**: the Models list row's `−` opens a confirm row (`fe/src/RowDelete.tsx` `RowConfirm`,
  `useRowDelete`, `deleteRow`); the profile page's Save bar Delete opens `ConfirmDelete`
  (`fe/src/ModelProfilePage.tsx` 2941 to 3013) inside the sticky Save bar. Both send
  `DELETE /api/profiles/model/{id}` with no body (204). Both questions say "the model file is not
  deleted" (`model-profiles-delete-question`, `model-profile-delete-question`).
- **The profile page head** (`ModelProfilePage.tsx` ~2497): `dl.assets` with one row, Used by.
- **The manager** (CM3, CM3b, CMW, PROTOCOL 6): `StartDownloadAs(repo, file, sidecars, name)` answers
  a job id (`dl00000001`); `DownloadsAs` answers every job of the manager's life in start order, each
  `(job, state, done, total, profile, error)`, `done`/`total` the bytes of the whole job (no per-file
  figures), `error` a text (an encoded refusal or an English `cli.toml` text); one job at a time
  (`download-busy`); `CancelDownloadAs` keeps the partial; `DiscardDownloadAs` removes the whole
  staging folder `<ModelsDir>/.pai-downloads/` and refuses a running job (`download-running`); jobs are
  never removed and are lost at a manager restart. `LinkedFilesAs` answers per file: role (`model`,
  `mmproj`, `draft`), path, every shard's path, size, the other profiles that link it (by name), and
  `deletable` (false outside the four subfolders); only files that exist on disk are listed, so at most
  one row per role. `DeleteModelProfileWithFilesAs(id, roles, even_if_shared)`; a shared file of an
  asked role refuses the whole delete (`model-profile-file-shared`). On Windows all of these answer
  `not-on-this-os`.
- **`pai`** (`crates/app/src/hf.rs`, `pai model-profile download`, `pai model-profile delete
  --delete-files`): the same rules: files kept by default, a shared file refused, a split model one
  entry. The web never sends `even_if_shared` (user, 2026-12-06); `pai` keeps `--even-if-shared`. A
  difference on purpose.

## Design choices (and why)

1. **The download lives on the Models list, as one panel above the list, not on the form.** A 49 GB
   download takes many minutes; a form that waits holds the user on a page with nothing to do, and loses
   the job when it closes. The job is the node's (one at a time), it outlives the page, and the profile
   it makes lands in this list. So Create starts the job and closes the form; the panel shows the job
   and the new row appears in the table when it is done. Clicks from the Overview are the same as
   today's create (Models, `+`, the picker, Create). Rejected: a job row inside the table (the table is
   sorted and filtered, a job is not a profile yet); a Downloads page (one more nav entry for one job at
   a time, principle 4).
2. **Progress is one bar and one line of figures** (`12.3 GiB of 49.0 GiB (25 %)`), from the job's
   `done` and `total`. The manager has no per-file bytes (decision 9 asked for them); one figure is what
   the user needs to judge the wait **(preference)**. No speed or time left: the page would have to
   guess from poll intervals.
3. **Cancel is one press, no confirm**: it loses nothing (the partial is kept and a new start of the
   same download resumes it). **Discard is one press too** **(preference)**: it drops only bytes the
   node can download again, and its label names exactly that; a Confirm in place would add a step to
   clean-up of a job that already failed.
4. **Leaving the page loses nothing**: the job runs in the manager. Back on the Models list, the panel
   reads the jobs and shows a running or stopped one. A done job is shown only to the visit that saw it
   running (the new row in the table says the rest). Nothing asks before leaving.
5. **Busy is answered, not prevented**: Create while a job runs gets the 409 `download-busy` text in
   the form, everything typed kept, and the panel above already shows what runs. Hiding the Hugging
   Face choice while a job runs would need the form to follow the poll **(preference: the simpler)**.
6. **The projector and the drafter the listing pairs come with the model**, as the engine's `-hf` load
   fetched them, and the form says so under the quants before Create (question 1 below).
7. **The delete lists the linked files inside the existing Confirm in place**, unticked, one checkbox
   per file (at most three: one per role). A file another profile uses, or one outside the models
   folder, is a disabled checkbox whose label says why it is kept. Not a dialog: `fe/DESIGN.md` 5.2
   keeps a two-button question in place, and a checkbox list reflows in it. Pressing Delete before the
   list has arrived deletes the profile alone (files are kept by default, the manager's rule).
8. **The origin is a read-only row in the head's `dl.assets`**, after Used by, shown only when the
   profile has one: the repository as a link to its Hugging Face page, then tag and a 12-character
   commit. Not in the Assets card: it says where the files came from, like Used by says who uses them.
9. **The Hugging Face choices of the profile PAGE** (main model, projector, draft) write download keys
   that CM4 refuses. This brief only gives that refusal its text (48.9); taking those choices off the
   page is the next slice (question 2).

---

## A. CM7a: the create starts a download

48.1 **The request.** With Start from = A Hugging Face repo and a quant picked, Create (after the
     form's existing checks, unchanged) sends `POST /api/downloads` with the JSON body
     `{"repo": R, "file": F, "sidecars": S, "name": N}`: `R` the picked row's `value["hf-repo"]` up to
     its last `:`, `F` the row's `file`, `N` the trimmed Name, `S` an array holding `"mmproj"` when the
     row's `sidecars.mmproj` is a string, then the row's `sidecars.drafter.kind` when it is `MTP`,
     `DFlash` or `DSpark` (any other kind, Eagle3 included, is left out: the job cannot fetch it). Nothing
     is sent to `POST /api/profiles/model` for this choice. The file and copy choices are unchanged.

48.2 **The button names what it does.** While the Hugging Face choice is selected, the submit button
     reads `create-download` ("Download and create"), same id `create-button`; otherwise `create-button`
     ("Create"). While the request runs, the status line reads `create-download-starting` and both
     buttons are `aria-disabled` (the existing sending rule)
     ([2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels)).

48.3 **The hint and the sidecars.** In the create form the repo field's About text is
     `model-profile-hf-download-hint` (the page keeps `model-profile-hf-repo-hint`). Under the quants
     fieldset, while a quant is picked: `download-with-mmproj` filled with the projector's file name when
     `S` holds `mmproj`, and `download-with-drafter` filled with the kind and the drafter's file name when
     `S` holds a drafter, each a plain `p.muted`, in that order
     ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).

48.4 **Started.** A 202 `{"job": "<id>"}`: the form closes as Cancel closes it (fields gone, `+`
     `aria-expanded="false"`), the Download panel (section B) shows that job running, and the focus goes
     to the panel's `h2` (`tabindex="-1"`)
     ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). The page does not navigate.

48.5 **The name refusals** mark the Name field, as the create does today (error under the field,
     `aria-invalid`, focus on it): 409 `model-profile-name-taken` `[name]` with
     `api-model-profile-name-taken`; 422 `invalid-model-profile-id` `[name]` with
     `api-invalid-model-profile-id` ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)).

48.6 **Busy.** A 409 `download-busy`: the form's alert shows `api-download-busy`, the form stays open
     with the name, the repo and the picked quant kept, the focus stays on the submit button
     ([3.3.7](https://www.w3.org/TR/WCAG22/#redundant-entry)).

48.7 **Other answers**, each in the form's alert, the form kept: 422 `not-on-this-os` with
     `api-not-on-this-os`; 503 `client-unavailable` with `api-client-unavailable`; 401 with
     `session-ended-retry` and the Sign in button (focus back on the submit button after it); 403
     `session-not-administrator` with `session-revoked`; 400, a 2xx without a string `job`, any other
     reply or a network failure with `request-failed`; a 422 with another key with `api-other`.

48.8 **Not known.** A 504 `client-timeout`: the alert shows `download-start-unknown`, the form stays
     open, and the Download panel reads the jobs at once (it shows a running job if one started).

48.9 **The page's refusal.** On the model profile page, a save answered 422
     `model-profile-download-key` shows `api-model-profile-download-key` in the Save bar alert (the
     existing refusal path; the key is new to the page's table).

## B. CM7b: the Download panel

The panel is a `section.download-panel` (`aria-labelledby` its `h2`) on the Models list, after the
page's intro paragraph and before the filter, shown only while it has a job to show (principle 4). It
reads `GET /api/downloads` once when the list has loaded, again every 2 s while the job it shows is
running (paused while `document.hidden`, read at once when the tab returns), and after each of its own
actions. **The job it shows** is the last of `jobs` when that one is `running`, `failed` or
`cancelled`, or `done` after this visit saw it `running`; otherwise none.

48.10 **Running.** `h2` `downloads-title`; a `p role="status"` with `download-running` filled with the
      job's `name` and `repo`; a native `<progress>` named by that paragraph (`aria-labelledby`), `max`
      the job's `total` and `value` its `done`; under it a plain `p` with `download-progress` filled with
      `done` and `total` as `fileSize` writes them (`ModelSource.tsx` 114) and the whole percent
      (`Math.floor(done * 100 / total)`); then the button `download-cancel` (`.secondary`)
      ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
      [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).

48.11 **Starting.** A running job with `total` 0: the `<progress>` has no `value` (indeterminate) and
      the figures line reads `download-progress-starting`.

48.12 **Quiet progress.** The figures line and the bar are not live regions: a poll that only changes
      `done` announces nothing. The status paragraph's text changes only with the state (running,
      cancelled, failed, done, gone), so a screen reader hears each change of state once
      ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages); DESIGN.md 5.2 State badge: changes nobody
      asked for are shown, not announced, but the end of the user's own download is announced).

48.13 **Cancel.** Pressing `download-cancel` sends `DELETE /api/downloads/{job}` (no query); while it
      runs the button reads `download-cancelling` and is `aria-disabled`; a 204 triggers a read at once.
      The focus stays on the button until the state changes, then goes to the Discard button (48.14)
      ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).

48.14 **Cancelled.** The status paragraph reads `download-cancelled` filled with the name; no bar, no
      figures; the button `download-discard` (`.secondary`).

48.15 **Failed.** The status paragraph reads `download-failed` filled with the name and the reason,
      the reason by the job's `error.key`: `download-failed` gives its `args[0]` as is;
      `models-dir-not-writable` gives `download-error-not-writable`; `download-placed-path-refused`
      gives `download-error-placed` with `args[0]`; `download-account-unusable` gives
      `download-error-account`; `model-profile-name-taken` or `profile-name-taken` gives
      `download-error-name-taken` with `args[0]`. Any other key, or no `error`, reads
      `download-failed-unknown` with the name. Then `download-failed-next` as a plain `p` and the button
      `download-discard`. A long reason wraps inside the panel (`overflow-wrap: anywhere`, 1.4.10).

48.16 **Discard.** Pressing `download-discard` sends `DELETE /api/downloads/{job}?discard=1`; while it
      runs the button reads `download-discarding` and is `aria-disabled`. A 204: the panel goes, the
      list's status line (the `p role="status"` above the table) reads `download-discarded` with the
      name, and the focus goes to `#page-heading`.

48.17 **Done.** A job this visit saw running turns `done`: the status paragraph reads `download-done`
      with the name, followed by the link `download-open` with the name to `#/profiles/model/<profile>`;
      the list reads its rows and the names again (the new row appears); the focus does not move. The
      panel stays until the page is left.

48.18 **Gone.** A job this visit saw running is no longer in `jobs` (the manager restarted): the status
      paragraph reads `download-gone` with the name, no button; it stays until the page is left.

48.19 **Action answers**, in the panel's own `p role="alert"` after its button (Action feedback,
      DESIGN.md 5.2), the button active again: 404 `download-unknown` with `download-gone` and a read
      at once; 409 `download-running` with `api-download-running` and a read at once; 401 with
      `session-ended-retry` and a Sign in button (the Dialog; after it the focus returns to the button
      that was refused); 403 `session-not-administrator` with `session-revoked`; 503 with
      `api-client-unavailable`; anything else, 504 included, with `request-failed` and a read at once.

48.20 **Poll answers.** A failed poll keeps the panel as it was, silently, and polling goes on. A poll
      answered 401 stops polling and adds `download-poll-stopped` with a Sign in button; after a sign-in
      polling resumes. A poll never signs the page out (the instance page's rule, DESIGN.md 3).

48.21 **Layout.** The panel is a bordered box (`--line`, `--radius`, padding `--space-4`, margin-bottom
      `--space-4`), its children spaced `--space-2`; the `<progress>` is the box's full width, 0.75rem
      high, `accent-color: var(--accent)`; the buttons sit at the start of the last line. At 320 px and
      at 200 % text nothing scrolls sideways ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)); the bar's
      fill against its track is measured in the review (the figures line carries the same facts as
      text, so 1.4.11 is met by the text: [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)).

## C. CM7c: the delete with its files

Both confirms (the list's confirm row and the page's `ConfirmDelete`) gain the same block between the
question and the buttons, fed by one read when the confirm opens:
`GET /api/profiles/model/{id}/files`.

48.22 **The questions** read the amended `model-profiles-delete-question` and
      `model-profile-delete-question` (section 2): "the model file is not deleted" is gone.

48.23 **Reading.** While the read runs, the group's status line reads `delete-files-reading`; the
      buttons work: Delete then deletes the profile alone (no query), as 48.30.

48.24 **The list.** A 200 with one or more `files`: a `fieldset.check-list.delete-files` with the legend
      `delete-files-legend`, one native checkbox per row in the reply's order, all unticked. Each label
      holds its text in one span: the role's key filled with the file's base name (`delete-file-model`,
      `delete-file-mmproj`, `delete-file-draft`; base name in `span.mono`), then `, ` and
      `model-file-parts` when `shards` > 1, then `, ` and the size by `fileSize`
      ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
      [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).

48.25 **In use.** A row whose `usedBy` is not empty: its checkbox is `disabled`, and its label adds, on
      its own line (`display: block`, `--muted`), `delete-file-in-use` with the names joined by `, `.
      The reason is part of the checkbox's accessible name.

48.26 **Outside.** A row with `deletable: false` and an empty `usedBy`: `disabled`, and the label adds
      `delete-file-outside` the same way. When both apply, only the in-use line shows.

48.27 **No files, unread, not here.** A 200 with `files: []`: a plain `p.muted` `delete-files-none`, no
      fieldset. A 422 `not-on-this-os`: `delete-files-not-here`. Any other answer (401 and 404 included)
      or a network failure: `delete-files-unread`. In each case the status line is cleared and Delete
      deletes the profile alone. (A 401 here asks for no sign-in: the Delete's own answer will.)

48.28 **Keyboard and focus.** The focus still opens on Cancel (22 D.2, D4.4); Tab order from the
      question: each enabled checkbox in order, Delete, Cancel. Space ticks a box; Escape closes the
      confirm from anywhere in it, the box included
      ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard), [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).

48.29 **The request.** Delete with one or more boxes ticked sends
      `DELETE /api/profiles/model/{id}?files=<roles>`, the ticked rows' roles joined by `,` in the order
      `model,mmproj,draft`. With none ticked, the request is today's, with no query.

48.30 **Done.** A 200 (with files) or a 204 (without): the existing done path of each surface (the row
      goes and the list line, or the page becomes its paragraph). When the 200's `removed` is not empty,
      the line or paragraph reads `model-profile-deleted-with-files` with the name, the count of
      `removed` and the sum of their `size` by `fileSize`, in place of `model-profiles-deleted` /
      `model-profile-deleted`. When `failed` is not empty, a `p role="alert"` after it reads
      `delete-files-failed` with the failed paths' base names joined by `, `.

48.31 **Shared meanwhile.** A 409 `model-profile-file-shared` `[path]`: the group's alert reads
      `api-model-profile-file-shared` with the base name of `path`, the group stays open, and the files
      are read again (the box of that file now disabled, 48.25); the focus stays on Delete.

48.32 **The other answers** of the delete are unchanged (`model-profile-assigned`, 404, 504 and the
      rest, `RowDelete.tsx` `deleteRow`), with or without `files`.

48.33 **Layout.** The fieldset sits `--space-3` under the question and `--space-3` above the buttons;
      a long base name wraps (`overflow-wrap: anywhere` on the label's span, the `.check-list` pitfall:
      the text in its own span). In the page's Save bar at 320 by 568 px with three rows, the bar's height
      is measured in the review and reported against the viewport (the bar is not sticky below 512 px
      high); the list row's confirm stays inside the table's scroll box at 320 px
      ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).

## D. CM7d: the origin row

48.34 **Shown.** When the profile document's `origin` is an object, the head's `dl.assets` gains, after
      Used by, `dt` `model-profile-origin` and a `dd` holding a link to `https://huggingface.co/<repo>`
      (the picker's `hfRepoHref`, `target="_blank" rel="noopener noreferrer"`) whose text is the repo,
      then a space and a `span.muted` with `model-profile-origin-at` filled with the tag and the first 12
      characters of `commit`, or `model-profile-origin-at-commit` with the 12 characters when the tag is
      empty.

48.35 **Absent.** `origin` `null` or missing: no row (a profile made from a local file has no origin).
      A malformed `origin` (not an object, or `repo` or `commit` not a string) is treated as absent; the
      page's read does not fail on it.

48.36 **Read only.** The row has no control; the save never sends `origin`; Copy this page, if the page
      offers it, includes the row as text.

48.37 **Wrap.** A 96-character repo wraps inside the `dd` at 320 px with no sideways scroll
      (`overflow-wrap: anywhere` on the link, [1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

---

## 2. Strings (`fe/src/strings/en_US.json`)

New keys:

| Key | English |
|---|---|
| `create-download` | Download and create |
| `create-download-starting` | Starting the download… |
| `model-profile-hf-download-hint` | The repo as owner/name, such as ggml-org/gemma-3-1b-it-GGUF, or its huggingface.co address. Show quants lists its GGUF files: pick one. This node downloads it into its models folder and creates the model profile when the download ends. Gated repos need the Hugging Face account connected on this node's page; private repos cannot be listed. |
| `download-with-mmproj` | Its vision projector {0} is downloaded with it. |
| `download-with-drafter` | Its {0} drafter {1} is downloaded with it and becomes the profile's draft model. |
| `api-download-busy` | A download is already running on this node. Wait for it to end, or cancel it, then create again. |
| `api-not-on-this-os` | Downloads are not available on this operating system yet. Put the model file in the models folder yourself, then create the profile from it. |
| `download-start-unknown` | Not confirmed: the manager did not answer in time, so the download may or may not have started. The Download panel above the list shows it if it did. |
| `api-model-profile-download-key` | A model profile names files, not downloads. Create a new model profile from Hugging Face to download the model, then pick its file here. |
| `downloads-title` | Download |
| `download-running` | Downloading {0} from {1}. |
| `download-progress` | {0} of {1} ({2} %) |
| `download-progress-starting` | Waiting for the first bytes… |
| `download-cancel` | Cancel download |
| `download-cancelling` | Cancelling… |
| `download-cancelled` | The download of {0} was cancelled. The part already downloaded is kept: start the same download again to resume it, or discard it. |
| `download-failed` | The download of {0} failed: {1} |
| `download-failed-unknown` | The download of {0} failed. |
| `download-failed-next` | The part already downloaded is kept: start the same download again to resume it, or discard it. |
| `download-error-not-writable` | the instance account cannot write to the models folder. Give it write access on the server machine, then start the download again. |
| `download-error-placed` | a downloaded file was not placed where it belongs ({0}), so no model profile was created. |
| `download-error-account` | the instance account cannot run downloads: it is missing or is root. |
| `download-error-name-taken` | the files are downloaded, but a model profile named {0} was created meanwhile, so none was made. Create one from its model file in the models folder. |
| `download-discard` | Discard partial download |
| `download-discarding` | Discarding… |
| `download-discarded` | The partial download of {0} was discarded. |
| `download-done` | {0} is downloaded and its model profile is created. |
| `download-open` | Open {0} |
| `download-gone` | The node no longer reports the download of {0}: its manager may have restarted. Start the same download again to resume it. |
| `api-download-running` | The download is still running: cancel it before discarding it. |
| `download-poll-stopped` | Progress is no longer updated: your session has ended. Sign in to follow it again. |
| `delete-files-legend` | Also delete its files |
| `delete-files-reading` | Reading the files it links… |
| `delete-files-none` | It links no file on this node. |
| `delete-files-unread` | Its files could not be read, so they are kept. Delete the profile alone, or cancel and try again. |
| `delete-files-not-here` | On this operating system its files stay on disk. |
| `delete-file-model` | Model file {0} |
| `delete-file-mmproj` | Vision projector {0} |
| `delete-file-draft` | Draft model {0} |
| `delete-file-in-use` | In use by {0}: kept. |
| `delete-file-outside` | Outside the models folder: kept. |
| `model-profile-deleted-with-files` | The model profile {0} was deleted. Files removed: {1} ({2}). |
| `delete-files-failed` | These files could not be removed and are still on disk: {0}. |
| `api-model-profile-file-shared` | {0} is now used by another model profile, so nothing was removed. Its box is now unavailable: delete again without it. |
| `model-profile-origin` | Downloaded from |
| `model-profile-origin-at` | tag {0}, commit {1} |
| `model-profile-origin-at-commit` | commit {0} |

Amended keys (the tests that pin the old texts follow):

| Key | New English |
|---|---|
| `model-profiles-delete-question` | Delete the model profile {0}? Its settings are removed. This cannot be undone. |
| `model-profile-delete-question` | Delete the model profile {0}? Its settings are removed, with any unsaved changes on this page. This cannot be undone. |

Differences from `cli.toml` on purpose: `api-download-busy` adds "or cancel it" (the web has Cancel);
`api-download-running` says "discarding" for the CLI's "dropping its partials"; the `download-error-*`
texts are the web's own (the job's error keys have no `cli.toml` text the web can copy whole), each
ending with the fix ([3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).

## 3. UX check (`fe/ux/check.js`, stub `fe/ux/stub.py`)

Stub:

- `GET /api/downloads` answers `{"jobs": []}` by default (every Models state reads it). `downloads=`
  `running` (one job `dl00000001`, name `qwen4-35b`, repo `ggml-org/Qwen4-35B-A3B-GGUF`, done
  13207024435, total 52613349376), `starting` (the same, done 0, total 0), `failed` (error
  `{"key": "download-failed", "args": ["<a 180-character text with a 60-character path>"]}`),
  `cancelled`, `finish` (`running` at the first read, `done` with profile `<the stub's model id>` from
  the second). `DELETE /api/downloads/<job>` answers 204.
- `GET /api/profiles/model/<id>/files`: `files=` `none` (default, `{"files": []}`), `mixed` (three
  rows: a model of 3 shards 52613349376 bytes deletable; an mmproj 899678208 bytes used by
  `qwen4-35b-vision` and `embed-test`; a draft 1932735283 bytes with `deletable: false`), `unread`
  (503 `client-unavailable`).
- The model profile document gains `origin` when `origin=set`
  (`{"repo": "ggml-org/Qwen4-35B-A3B-GGUF", "tag": "Q8_0", "commit": "<40 hex>"}`), `null` otherwise.

States (each at 1280 and 320 px, light and dark, as every state):

- `model-profiles-download-running`: `set: 'session=admin&downloads=running'`, `#/profiles/model`,
  expect `main section.download-panel h2` with `S['downloads-title']` and `main progress`.
- `model-profiles-download-starting`: `downloads=starting`, expect `main progress:not([value])`.
- `model-profiles-download-failed`: `downloads=failed`, expect the panel's Discard button by
  `S['download-discard']` (measures the long reason's wrap).
- `model-profiles-download-done`: `downloads=finish`, expect the link whose text starts with
  `S['download-open'].split('{0}')[0]` (waits for the second read).
- `model-profiles-delete-files`: `files=mixed`, the `model-profiles-delete` opener, then
  `main tr.confirm-row fieldset.delete-files` (measures the confirm row in the scroll box at 320 px).
- `model-profile-delete-files`: `files=mixed`, the profile page, click the Save bar's
  `S['model-profile-delete']`, then `.save-bar fieldset.delete-files` (measures the bar's height at 320).
- `model-profile-origin`: `origin=set`, the profile page, expect `dt` with `S['model-profile-origin']`.

## 4. API contract additions (for `fe/briefs/api-contract.md`, CM6)

Every route below needs a session (401 `session-required`, the manager not asked), acts as the
signed-in user through the manager's `As` methods, ends the session on a refusal of the user (403
`session-not-administrator`), answers 503 `client-unavailable` when no manager answers before a write
is handed over and 502 `client-other` for anything else, as the pool's routes do.

### `POST /api/downloads` (CM6)

Body: `{"repo": string, "file": string, "sidecars": [string], "name": string}`; `sidecars` holds
`mmproj` and at most one of `MTP`, `DFlash`, `DSpark` (case-insensitive), may be empty. **202**
`{"job": "<id>"}`. Errors, each `{"key", "args"}`: 400 `downloads-malformed` (not JSON, an unknown or
missing field, a non-string, an empty `repo`, `file` or `name`, a control character, a comma in a
sidecar, an unknown sidecar word), the manager not asked; 413 `payload-too-large`; 422
`invalid-model-profile-id` `[name]` (with `"field": "name"`); **409 `model-profile-name-taken`
`[name]`** (with `"field": "name"`; the name is checked against the pool **before** the job starts, so
a taken name costs no transfer: needs the manager, see below); 409 `download-busy` `[]`; 422
`download-placed-path-refused` `[text]` (a request text the job's files cannot hold); 422
`not-on-this-os` `[]` (Windows); 504 `client-timeout` (handed over, outcome unknown). The write's 15 s
limit.

### `GET /api/downloads` (CM6)

**200** `{"jobs": [Job…]}` in start order, where each Job is

    {"job": "dl00000001", "state": "running" | "done" | "failed" | "cancelled",
     "name": "qwen4-35b", "repo": "ggml-org/Qwen4-35B-A3B-GGUF",
     "done": 13207024435, "total": 52613349376,
     "profile": "1ffa699d" | null, "error": {"key": string, "args": [string]} | null}

- `done` and `total` are the whole job's bytes; `total` is 0 until the size is known.
- `name` and `repo` are the request's (the panel names the job after a reload): **not on the manager's
  `Downloads` wire yet** (`a(ssstts)`), so the manager adds them.
- `profile` the id of the profile a `done` job created, else `null`.
- `error` for a `failed` job, else `null`: a refusal the manager encoded is decoded to its key and
  args; any other text becomes `{"key": "download-failed", "args": [<the text>]}`.
- On Windows (`not-on-this-os` from the manager) the bff answers 200 `{"jobs": []}`, so the Models
  list reads the same on every OS.
- **Does not move the idle deadline** (it is polled every 2 s; added to the list in "Rules for every
  route" beside `GET /api/instances`). The read's 5 s limit.

### `DELETE /api/downloads/{job}` (CM6)

No body. Without a query: cancels a running job (the partial kept); a stopped job answers 204 too.
With `?discard=1`: drops the stopped jobs' partials, **and every stopped job that is not `done` leaves
the list** (the staging folder is one for all jobs, so none of them has a partial left: needs the
manager, see below). **204**. Errors: 404 `download-unknown` `[job]` (no such job); 409
`download-running` `[]` (a discard of a running job); 422 `not-on-this-os`; 504 `client-timeout`. Any
other query value is 400 `downloads-malformed`. The write's 15 s limit.

### `GET /api/profiles/model/{id}/files` (CM6)

**200** `{"files": [File…]}`, in role order `model`, `mmproj`, `draft`, only files that exist:

    {"role": "model" | "mmproj" | "draft", "path": "/abs/path/first-shard.gguf", "shards": 3,
     "size": 52613349376, "usedBy": ["other-profile"], "deletable": true}

`path` the path as the profile writes it, `shards` the count of files the entry removes (1 for a
single file), `size` their bytes together, `usedBy` the OTHER profiles linking any of them by name (id
when none), `deletable` false for a file outside ModelsDir's four subfolders. Errors: 404
`no-model-profile-named` `[id]`; 422 `not-on-this-os`. The read's 5 s limit.

### `DELETE /api/profiles/model/{id}?files=<roles>` (CM6; the plain delete unchanged)

`files` a comma-separated list of `model`, `mmproj`, `draft`, each at most once; empty, repeated or
unknown words are 400 `model-profiles-malformed`. The bff calls `DeleteModelProfileWithFilesAs` with
`even_if_shared` **always false** (no query or body sets it). **200**

    {"running": [], "notConverged": [],
     "removed": [{"path": string, "size": number}],
     "kept": [{"path": string, "usedBy": [string]}],
     "failed": [{"path": string}],
     "outside": [string]}

Without `files`, the route is today's (204). Errors: today's delete errors, plus 409
`model-profile-file-shared` `[path, profiles]` (nothing removed; `profiles` the other profiles' names joined with `, `) and 422 `not-on-this-os`.

### `GET /api/profiles/model/{id}`: `origin` (CM6, additive)

`"origin": {"repo": string, "tag": string, "commit": string} | null`: the `model-origins.ini` row of
the profile's `model` (its path relative to ModelsDir), `null` when there is none; `tag` may be `""`.
Not part of `values` nor of `revision`; the save never takes it. **The manager has no read of that file
yet**: its model profile read (or a new read) must answer it.

### What CM6 needs from the manager (for the coordinator, not the user)

1. `name` and `repo` on each `Downloads` row.
2. The start refuses a taken name (`model-profile-name-taken`) before it registers the job; the end
   keeps its own check (a profile created meanwhile).
3. A discard removes the stopped, not-done jobs from the list.
4. The origin of a profile on a read the bff can call as the signed-in user.

## 5. Out of scope (later slices)

- Removing the Hugging Face choices from the model profile page and its projector and draft pickers
  (CM4 refuses what they write; question 2).
- The texts that still say an instance downloads (`hf-intro`, `hf-expired`, `hf-disconnect-ask`,
  `model-profile-hf-repo-hint`): CM8, with the download warning's retirement.
- A download on the Overview or in the nav; an update offer from the origin's commit; speed and time
  left; a Retry button (a new create of the same pick resumes); `even_if_shared` on the web; Windows.

## User decisions, 2026-12-08

- The projector and the drafter Hugging Face pairs with the quant are always downloaded with the model; the form says so before Create.
- The Hugging Face choices go away from an existing model profile's page (main model, projector, draft): the page picks files already in the models folder; a download that attaches files to an existing profile may come later.
