# Brief 49: the model profile page picks files only (CM7e)

Criteria are numbered **49.n**; test names cite them so (`49.4`). No `49.` id exists in `fe/src`
(grep, 2026-12-09). One slice of the tester's size: 49.1 to 49.11.

User's decision (2026-12-08, end of `fe/briefs/48-downloads-and-file-delete.md`): "The Hugging Face
choices go away from an existing model profile's page (main model, projector, draft): the page picks
files already in the models folder; a download that attaches files to an existing profile may come
later." Since CM4 the manager refuses every write that holds `hf-repo`, `hf-file`, `mmproj-url` or
`hf-repo-draft` (`model-profile-download-key`, `crates/core/src/checks.rs` `download_key`, run on the
whole section, not only on the keys a save sends), so those choices can only fail today. CM4 to CM7e
are one deploy.

---

## 0. What exists (main at 7673c45b, plus CM7a to CM7d in the tree)

- **The Assets card's main picker** (`fe/src/ModelProfilePage.tsx` 2670 to 2745): a `fieldset` with the
  legend `model-source-legend` ("Model") and two radios, `model-source-file` and `model-source-hf`,
  then `ModelSourceFields` (the Model file combobox with Browse and its About; the Hugging Face repo
  field with Show quants and Search Hugging Face; the quants). A profile holding `model-url` or
  `docker-repo` shows `model-source-other` above the radios.
- **The projector** (`fe/src/OptionalPicker.tsx` `OptionalPickerView`, `useOptionalPicker`): None, From
  the model's repo (only while the main model is a repo, brief 40), A projector file. From the model's
  repo shows a Repo file list (`RepoFileList`) of the listing's `projectors` and writes `mmproj-url`.
- **The draft**: None, From the model's repo (brief 40, drafters only since brief 46), A model file
  (drafter files of the folder, brief 46), A Hugging Face repo (another repo, brief 38). The repo
  choices write `hf-repo-draft` (with `model-draft` and `spec-type`).
- **The page's own Hugging Face read**: `GET /api/hf/files?repo=` once for both optional pickers
  (`ModelProfilePage.tsx` 1318 to 1560, brief 40 F.2), and the Search dialog (`fe/src/HfSearch.tsx`,
  brief 38 S) opened from each Hugging Face choice.
- **The save** (`ModelProfilePage.tsx` 1841 to 1852, `OptionalPicker.tsx` `changes`): a file pick
  already sends `hf-repo: null` and `hf-file: null` when the document held them; a projector file
  sends `mmproj-url: null`; the draft's None sends `model-draft: null`, `hf-repo-draft: null` and drops
  the `draft-*` entries of `spec-type` (40 F.12). The bff still accepts the four keys in a body
  (`WEB_MODEL_PROFILE_KEYS`), so a `null` clears them; no bff change is needed.
- **The node**: after CM5 no profile names a download key; only a hand-edited `models.ini` could.
- **`pai`** (`crates/app/src/model_profiles.rs` `validate_for_save`): the command line refuses the same
  keys on save (CM4). It has no picker, so nothing there to match.

## Design choices (and why)

1. **One choice is no choice: the main model loses its radio group**, not only its second radio. The
   box shows the Model file field alone, labelled "Model file" in the label column like every other
   field. A radio group of one option makes the user read a question with one answer
   ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships) is met either way; this is a
   **preference** for fewer words). The projector and the draft keep None, which is a real choice.
2. **A held download key is dropped by Save, and the page says so where the user looks**, one line per
   picker in the `key = value` form the clash lines use. Keeping it is not an option: the manager
   refuses the whole section while it is there, so every save of that profile would fail
   (`download_key` runs on the section). Rejected: a separate "Remove download" button (one more
   control for a case the node no longer has).
3. **The main model's held `hf-repo` makes the Model file required at Save**, checked in the page,
   because dropping `hf-repo` with no file leaves a section with no model (the manager's
   `model-profile-no-model`). The notice names the next step and where a download now starts (the
   Models list's create), principle 13 (empty states with their next action).
4. **Hints unchanged.** The Model file's About (`model-file-hint`, `model-file-hint-folder`) already
   says "a .gguf file in this machine's models folder", and is shared with the create form, where the
   Hugging Face choice still sits beside it. The projector and the draft have no About (38 F). Only
   the create form's repo hint loses its page twin (49.10).
5. **The page reads nothing from Hugging Face** any more: no listing, no search. The create form keeps
   both (briefs 38, 48 A).

---

## 49. Criteria

49.1 **The main model is a file field.** The Assets card's first picker box (`div.source-picker`) holds
     no radio group and no `legend`: the Model file combobox (name `model-profile-model-file`), its
     Browse and its About, then the box's status line and alert, as today. Nothing in the Assets card
     names or opens Hugging Face: no `model-source-hf` radio, no repo field, no Show quants, no Search
     Hugging Face button, no quants. "Changed, not saved." (`ChangedText`) shows in the box while the
     pick differs from the saved file and is in the combobox's `aria-describedby`
     ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). A clash line (brief 41) for
     `model`, `hf-repo` or `hf-file` sits under the Model file field.

49.2 **The projector and the draft pick from the folder.** The MMProj group's radios are exactly
     `model-source-none`, `model-source-mmproj-file`, in that order; the Draft model group's exactly
     `model-source-none`, `model-source-file`. Never `model-source-from-repo` or `model-source-hf`, and
     no Repo file list, whatever the profile holds.

49.3 **No Hugging Face read.** On the model profile page no request goes to `/api/hf/files` or
     `/api/hf/search`, in any state, the held keys of 49.4 to 49.7 included.

49.4 **A held `hf-repo`.** When the read's `values["hf-repo"]` is not blank and `model` is blank: the
     combobox starts empty with no kept line, and above it, first in the box, a `p.notice` with
     `model-source-download` filled with the `hf-repo` value; the combobox's `aria-describedby`
     includes the notice's id ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)). Not
     `role="alert"`: it is there on arrival, not a change.

49.5 **The file is required while `hf-repo` is held.** Save with no file picked sends nothing: the Model
     file field shows `field-error-pick-file` with `aria-invalid="true"`, the Save bar alert
     `save-invalid`, the Assets card opens and the focus goes to the combobox, also when only other
     fields were edited ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
     [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)). With a file picked, the body holds
     `"model": <path>` and `"hf-repo": null` (and `"hf-file": null` when held).

49.6 **A held `mmproj-url`.** The MMProj group has None checked and, after its radios, a
     `p.muted.after-radios` with `mmproj-download-dropped` filled with the URL, in the group's
     `aria-describedby`. The held key alone marks nothing changed.

49.7 **A held `hf-repo-draft`.** The Draft model group has None checked and, after its radios, a
     `p.muted.after-radios` with `draft-download-dropped` filled with the `hf-repo-draft` value, in the
     group's `aria-describedby`. The held key alone marks nothing changed.

49.8 **Every save drops what is held.** While the loaded document holds one of these keys not blank,
     every `PUT` the Save bar sends carries: `"hf-repo": null` (only with a file picked, 49.5),
     `"hf-file": null`, `"mmproj-url": null`, and for `hf-repo-draft`: `"hf-repo-draft": null`,
     `"model-draft": null` when held, and `spec-type` without its `draft-*` entries (n-gram entries
     kept, the None rule of 40 F.12), unless the visitor picked a projector file or a drafter file,
     which sends that pick instead (`mmproj`; `model-draft` with its `draft-<kind>` entry, brief 46)
     with the same `null`s. A held `hf-file` with a `model` has no line and is dropped the same way.
     After a save that lands the page re-reads, and the lines of 49.4, 49.6 and 49.7 are gone.

49.9 **`model-url` and `docker-repo`.** A profile holding one (the bff refuses `null` for them, they are
     not web keys) keeps today's notice above the Model file field, now with the changed text of
     `model-source-other` (section 2), in the combobox's `aria-describedby`. A save is refused by the
     manager with 422 `model-profile-download-key`, shown as 48.9 does.

49.10 **The create form's repo hint is its only one.** In the New model profile form the repo field's
      About is `model-profile-hf-download-hint` (as 48.3 set); `model-profile-hf-repo-hint` is
      removed from the strings and the code.

49.11 **Refusals the page can no longer cause.** The page's save refusal table drops
      `model-profile-projector-not-in-repo`, `model-profile-draft-not-in-repo`,
      `model-profile-draft-needs-file`, `model-profile-draft-is-model`,
      `model-profile-draft-spec-type` and `model-profile-bad-projector-url` (each needs a repo key
      the section no longer holds after 49.8); such an answer now shows `api-other`.
      `model-profile-projector-off` and `model-profile-download-key` (48.9) stay.

**Focus order** in the open Assets card: Model file combobox, Browse, the Model file About, MMProj's
None, A projector file (then its combobox and Browse when checked), Draft model's None, A model file
(then its combobox and Browse), as today minus the removed controls
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).

**Screen reader**: the combobox is announced "Model file", then its description (the notice of 49.4
or 49.9 when present, the changed text when changed); each optional group by its legend, then its
line of 49.6 or 49.7.

## 2. Strings (`fe/src/strings/en_US.json`)

New:

| Key | English |
|---|---|
| `model-source-download` | This profile still names a download, hf-repo = {0}, which model profiles no longer hold. Pick its model file from the models folder, then save: Save removes the download. To download a model, create a new model profile from Hugging Face on the Models page. |
| `mmproj-download-dropped` | This profile still names a download, mmproj-url = {0}, which model profiles no longer hold, so Save removes it. Pick a projector file to keep a projector. |
| `draft-download-dropped` | This profile still names a download, hf-repo-draft = {0}, which model profiles no longer hold, so Save removes it with its file. Pick a drafter file to keep a draft model. |

Changed:

| Key | English |
|---|---|
| `model-source-other` | This profile loads its model from {0} = {1}, a download, which model profiles no longer hold and this page cannot remove, so every save is refused. Remove {0} from the profile in models.ini on the node, or create a new model profile. |

Retired (the strings test's "every value is used" fails while any stays): `model-source-legend`,
`model-source-from-repo`, `mmproj-url-kept`, `mmproj-url-dropped`, `hf-repo-kept`,
`model-profile-draft-hf-repo`, `model-profile-hf-repo-hint`, `model-profile-repo-file`,
`repo-files-failed`, `mmproj-repo-empty`, `mmproj-repo-show-quants`, `mmproj-repo-unpaired`,
`draft-repo-kept-row`, `draft-repo-model-row`, `draft-repo-unfiled`, `draft-repo-file-kept`,
`draft-repo-empty`, `field-error-no-drafter`, and the six `api-` texts of 49.11. Kept because other
code still uses them (grep, 2026-12-09): `model-source-file`, `model-source-hf`,
`field-error-pick-quant` (`NewModelProfile.tsx`), `model-profile-hf-repo`, `api-hf-repo-invalid`,
`hf-quants-loading` (`ModelSource.tsx`, `HfSearch.tsx`), `draft-plain-kept`, `model-file-kept`. If the
coder finds another of the retired keys still used, it stays and the report says where.

## 3. UX check (`fe/ux/check.js`, stub `fe/ux/stub.py`)

- **Removed** states: `model-profile-search-opener`, `model-profile-source`,
  `model-profile-draft-search-quants`, `model-profile-draft-field-quants`,
  `model-profile-repo-url-dropped`, and every state named `model-profile-repo-*` (assets, empty, kept,
  failed, typed, typed-shown, draft, draft-unfiled, draft-refused, rebased, draft-empty, draft-kept),
  with the probes only they use (`repo-assets`, `repo-draft`). `search-opener` stays (the create form's
  `model-search-opener`).
- **Rewritten**: `model-profile-picker-geometry` finds the main picker by the box holding the
  `model-profile-model-file` label instead of the `Model` legend, and marks the draft changed by its
  `model-source-file` radio instead of the Hugging Face one.
- **New**: `model-profile-download-held`, `set: 'session=admin&main=repo&projector=url&draft=repo'`
  (the stub's existing switches), the Assets card opened, expect `main p.notice` with the start of
  `S['model-source-download']` and the two lines of 49.6 and 49.7 (measures their wrap at 320 px:
  the URL is long, so `overflow-wrap: anywhere` on the line if it scrolls, as the pitfall on
  `.field-control` children says).

## 4. Stale elsewhere

- `fe/DESIGN.md`: the Model source picker and Collapsed card and clash-line paragraphs (updated with
  this brief).
- Briefs 22 (E: the page's Hugging Face half), 38 (S on the page, F's Hugging Face choice of the
  draft), 40 (all of it), 42 (the repo draft rows) and 46 (the repo list, 46.3, 46.10) describe the
  page as it was; they stay as the record. The tests citing them for the page are removed or rewritten
  by the tester: `SameRepo40a`, `SameRepo40b`, and the page parts of `FilePickers38F`, `HfSearch38`,
  `ModelSource22E`, `DraftersOnly46`, `DraftRows42`, `NgramDrafters42`, `ChangedMarks17eE2` (grep for
  `model-source-hf`, `model-source-from-repo`, `hf-repo-draft`, `mmproj-url` under
  `profiles/model/<id>`). The create form's tests stay.
- `fe/briefs/api-contract.md` is unchanged: the save still takes the four keys (as `null`).

## 5. Out of scope

- The bff's repo checks on the save (`crates/bff/src/model_profiles.rs` ~1300 to 1740, the projector
  URL binding and the same-repo draft rules): now unreachable from the web, still reachable by any
  client; their removal is a bff slice for the coordinator to plan.
- The instance profile entry page counting a model's `hf-repo` as its projector
  (`InstanceProfileModelEntry.tsx` 205 to 234, 40 F.7): harmless after CM5; it goes with CM8.
- The texts that still say an instance downloads (`hf-intro`, `hf-expired`, `hf-disconnect-ask`): CM8.
- A download that attaches files to an existing profile (user, 2026-12-08: "may come later").

## Assumptions (the user is asleep: the recommended option taken)

1. Save drops a held download key rather than keeping it, since the manager refuses every save while
   it is held (choice 2).
2. A held `hf-file` with a `model` is dropped with no line of its own: it means nothing without
   `hf-repo`, and no node has one.
3. `model-source-legend` ("Model") goes with the radio group (choice 1); the stacked pickers still
   read Model file, MMProj, Draft model down the label column.
