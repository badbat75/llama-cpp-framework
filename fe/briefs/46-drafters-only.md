# Brief 46: the Draft model picker lists only drafters (19e)

Criteria are numbered **46.n**; test names cite them so (`46.4`). Two slices of the tester's size:
**19e-A** (section A, 46.1 to 46.12: the model's repo, the models folder, the spec-type, the kept plain
draft) and **19e-B** (section B, 46.13 to 46.19: another Hugging Face repo and the Search dialog). A
first; B builds on A's rule (46.1) and texts. `PLAN.md` step 19, item 19e.

A requirement change from the user (2026-12-06), replacing 19c's "drafts both the attached sidecars and
separate small models of the repo" (brief 40 F.9, brief 42 DR): the Draft model picker offers only the
drafters the manager recognises (MTP, DFlash, DSpark, Eagle3), from a Hugging Face repo and from the
models folder. A plain model (llama.cpp's `draft-simple`) is not offered any more. A profile that
already names one keeps it and shows it, with a line that says so; nothing clears it on its own.

---

## 0. What exists (main at 89741c08)

- **Four choices** (`fe/src/OptionalPicker.tsx` 789 to 798): None, From the model's repo (only while
  the main model is a Hugging Face repo), A model file, A Hugging Face repo.
- **From the model's repo** (`draftListRows`, `OptionalPicker.tsx` 168 to 215; built by
  `fe/src/ModelProfilePage.tsx` 1420 to 1437): the listing's `drafters` (`<KIND> drafter: <file>,
  <size>`, the paired one marked `llama.cpp's default`), then every `files` row smallest first
  (`Model: <tag>, <size>`, `specType: 'draft-simple'`), the main model's own row disabled with
  `draft-repo-main`. An empty list renders nothing for the draft (`OptionalPicker.tsx` 651 to 658).
- **A model file**: the folder combobox and Browse filter by `offersName('draft', name)`
  (`fe/src/ModelSource.tsx` 82 to 89, 397; `fe/src/BrowseFiles.tsx` 150), which is the MAIN model's
  rule: it HIDES every drafter (`NOT_A_MODEL` holds `mtp-`, `eagle3-`, `dflash-`, `dspark-`) and offers
  only plain models, the exact opposite of 19e. Browse also has `browse-show-all` ("Show every .gguf
  file"). A file pick writes `model-draft` only; `spec-type` is not touched (`specEdited`,
  `OptionalPicker.tsx` 472 to 489, acts only for From the model's repo or leaving it).
- **A Hugging Face repo**: the repo field, Show quants and Search (`ModelSource.tsx` 930 to 1001,
  `fe/src/HfSearch.tsx` 590 to 603) list the repo's `files` as quants; the draft refuses a quant whose
  tag names several files (`refuses`, `hf-quant-draft-ambiguous`). The save writes `hf-repo-draft` =
  `<repo>:<tag>`, a plain model by tag. `draft-repo-file-kept` covers a saved bare repo with a file.
- **The bff** (`crates/bff/README.md` 1068 to 1079, 1279): `drafters` entries carry `kind` and
  `specType`; `GET /api/node/model-files` rows carry NO kind (`path`, `size`, `shards`, `category`).
  The manager's rule for a file's kind is `pai_core::hf::drafter_kind` (`crates/core/src/hf.rs` 778):
  the base name contains `mtp-`, `dflash-`, `dspark-` or `eagle3-` (case kept), first match in that
  order. The bff's save check accepts a repo draft that is a `drafters` entry OR a `files` row, so a
  plain draft still saves through the API and through `pai`: the page must keep showing one.
- **`pai`** writes a downloaded drafter's `spec-type` from the GGUF header (`crates/app/src/hf.rs`
  1438, `gguf::draft_spec_type`: the header tells DSpark from DFlash, which a name cannot). The web reads
  no header; it uses the name rule, as the listing does. A difference on purpose, accepted in 19c.
- **The UX stub**: the default profile's draft is `/m/qwen/Qwen3-0.6B-Q8_0.gguf` (a plain model) with
  `spec-type = ngram-mod,draft-mtp` (`fe/ux/stub.py` 579); `MODEL_FILES` holds no drafter; the states
  `model-profile-repo-draft-refused`, `model-profile-repo-rebased` and `model-profile-repo-draft-tags`
  click or show model rows (`Q2_K`, `draftlist=shared`); `model-profile-draft-search-quants` and
  `model-profile-draft-field-quants` wait for the ambiguous quant (`fe/ux/check.js` 1481 to 1545,
  1606 to 1645).

## Design choices (and why)

1. **One rule for "a drafter", the manager's.** A repo file is a drafter when it is a `drafters` entry
   (its `kind` and `specType` as the listing gives them). A folder file is a drafter when its base name
   holds one of the four markers, the rule of `drafter_kind`; the page mirrors it in
   `ModelSource.tsx` beside `NOT_A_MODEL` (the same markers), with a comment naming
   `crates/core/src/hf.rs` `drafter_kind`. No bff change: the listing already splits the repo, and the
   folder rule is four fixed markers. (Alternative: a `kind` per `model-files` row from the manager;
   rejected for this slice as a manager and bff change for the same answer.)
2. **Every drafter pick writes its `spec-type` entry**, wherever it comes from. Today a folder pick of
   an MTP file would leave `draft-simple` (or nothing) in `spec-type`, and llama.cpp would load the
   head as a plain draft. With only drafters on offer, the page always knows the kind.
3. **A kept plain draft is shown where it was picked**, checked, with one line saying it is a plain
   model that the page no longer offers and that it still loads. The user decides when to replace it.
   Clearing it on load would change a running setup behind the user's back.
4. **No Show every .gguf file for the draft.** The requirement hides plain models; the escape hatch
   would bring them back, and a file the rule does not know has no `spec-type` the page could write
   (question 1 below).
5. **Preference, labelled as one:** the HF choice's button reads Show drafters on the draft, not Show
   quants: the list is no longer quants, and the button names what it shows ([2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels)).

---

## A. 19e-A: the model's repo, the models folder, the spec-type, the kept plain draft

46.1 **What a drafter is.** A function in `ModelSource.tsx` (exported for tests) gives a file's
     drafter kind from its base name: `mtp`, `dflash`, `dspark`, `eagle3` when the name contains
     `mtp-`, `dflash-`, `dspark-`, `eagle3-` (case kept, first match in that order), else none.
     `offersName('draft', name)` becomes "has a drafter kind". The main model's and the projector's
     rules are unchanged.

46.2 **From the model's repo lists drafters only.** `draftListRows` keeps the drafter rows as today
     (text, order, the paired one's `llama.cpp's default`, `specType`); no `files` row is listed, so
     the main model's disabled row goes too. The default check on choosing it (40 F.7, the paired
     drafter) is unchanged.

46.3 **A repo with no drafter.** With the listing read and no `drafters`, the Repo file box (the
     `.field.hf-quants` the projector's empty line uses) shows, in the control column, the muted line
     `draft-repo-empty` with `{0}` the repo id. The choice stays offered. Saving with it checked
     refuses on the client: the error `field-error-no-drafter` under that line (`FieldError`), the
     From the model's repo radio focused, its fieldset's `aria-describedby` naming the error
     ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)).

46.4 **A model file lists drafters only.** The combobox offers the folder rows of 46.1. Its count line
     counts them. With the folder read, no drafter in it and nothing typed, the line reads
     `model-files-no-drafter` (not `model-files-no-match`; `model-files-empty`, `-unreadable`,
     `-failed` stay as they are for their states). A typed text that matches no drafter keeps
     `model-files-no-match` while the folder holds a drafter; in a folder with none the line stays
     `model-files-no-drafter` whatever is typed (the coder's reading, kept at review: it names the
     real cause).

46.5 **Browse lists drafters only.** On the draft, the dialog offers the files of 46.1 and has no
     `browse-show-all` checkbox (the main model's and the projector's keep it). No drafter in the
     folder: `browse-none-drafter` in place of `browse-none-of-kind`.

46.6 **A pick writes its spec-type entry.** A folder pick sends, beside `model-draft`, `spec-type` with
     its `draft-*` entries replaced by `draft-<kind>` of 46.1, by 40 F.11's rule (the draft entry
     first, the n-gram entries after it in their order, `none` dropped), sent only if it differs from
     the held value. From the model's repo is unchanged (the row's `specType`). The Assets card's
     Drafter row shows it as edited (40 F.12).

46.7 **None drops the draft entry, from every source.** Changing a held draft (a file, a repo, or From
     the model's repo) to None sends `spec-type` without its `draft-*` entries, `null` when nothing is
     left (40 F.6 did it for a same-repo draft only). A profile with no held draft (None as saved)
     sends nothing.

46.8 **No pick writes `draft-simple`.** The page never composes it. A held `draft-simple` stays in the
     value as saved until a drafter pick (46.6) or None (46.7) replaces it, and the Drafter row shows
     it as it is.

46.9 **A kept plain file.** A saved `model-draft` alone whose base name has no drafter kind: A model
     file checked, the field holding the saved path, and in the control column under it the muted line
     `draft-plain-kept` with `{0}` the base name, in place of `model-file-kept` (whether or not the file
     is in the folder). The field's `aria-describedby` names it. Not a change: no changed mark, the
     save sends nothing for the draft until a pick or None.

46.10 **A kept plain row of the model's repo.** Saved `hf-repo-draft` (the main model's repo) and
      `model-draft` naming no `drafters` entry: From the model's repo checked, and the list ends with
      one more row for the saved file, checked: `draft-repo-model-row` with the row's tag (the file
      name when the listing has no such row or its tag is empty), `, <size>` when listed, then the
      muted note `, ` + `draft-repo-kept-row`. The row is there only while the saved values name it:
      picking a drafter leaves it in the list (Discard or a click checks it again, sending nothing),
      and a save that replaced it removes it.

46.11 **Texts** (`fe/src/strings/en_US.json`, no em-dash):

      | key | English | state |
      | --- | --- | --- |
      | `draft-repo-empty` (new) | `{0} has no drafter (MTP, DFlash, DSpark or Eagle3).` | 46.3, 46.15 |
      | `field-error-no-drafter` (new) | `There is no drafter to pick here: choose None or another source.` | 46.3 |
      | `model-files-no-drafter` (new) | `No drafter in the models folder: llama.cpp knows one by mtp-, dflash-, dspark- or eagle3- in its file name.` | 46.4 |
      | `browse-none-drafter` (new) | `No drafter in the models folder: llama.cpp knows one by mtp-, dflash-, dspark- or eagle3- in its file name.` | 46.5 |
      | `draft-plain-kept` (new) | `Kept as saved: {0} is a plain model, not a drafter, and this page no longer offers one. It still loads; pick a drafter or None to change it.` | 46.9 |
      | `draft-repo-kept-row` (new) | `kept as saved, a plain model, not a drafter` | 46.10 |
      | `api-model-profile-draft-is-model` (changed) | `{0} is the main model itself, so it cannot be its own draft. Pick a drafter.` | was "Pick a drafter or a smaller model." |
      | `model-profile-speculative-intro` (changed) | its first sentence becomes `Draft model applies to the drafter picked in Assets (draft-mtp, draft-dflash, draft-dspark, draft-eagle3).`, the rest unchanged | was "the draft model or drafter ... draft-simple" |
      | `draft-repo-main`, `draft-repo-model-row-file` (removed) | | no user left |

      `draft-repo-model-row` stays (46.10). The markers `mtp-` and the rest are file-name text, not
      language, but they sit inside a sentence, so the sentence is the string.

46.12 **Accessibility and the UX check.** Every line of 46.3, 46.4, 46.9 and 46.10 is text in the
      control column, named by its control's `aria-describedby`
      ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)); the folder line is the existing
      polite status, so the count change is announced once
      ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)); the kept row is a real radio, its note
      part of its name ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); choosing a source
      moves no focus ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)). The tester updates the stub
      and `fe/ux/check.js`: `MODEL_FILES` gains one drafter row
      (`{MODELS_DIR}/qwen/Qwen3-27B-mtp-Q8_0.gguf`); the default profile's plain draft is the
      `model-profile-draft-plain-kept` state (46.9, at rest, Assets open); `draft=plainrow` saves
      `model-draft = gemma-3-1b-it-Q3_K_S.gguf` with the repo, the state
      `model-profile-repo-draft-kept` (46.10); `draftlist=none-drafters` empties `drafters`, the state
      `model-profile-repo-draft-empty` (46.3, after Save); `model-profile-repo-draft-refused` and
      `model-profile-repo-rebased` click the MTP row instead of `Q2_K`; `model-profile-repo-draft-tags`
      and `draftlist=shared` are removed (42 DR.2 has no row left to show). Out of A: the HF choice's
      states (B).

## B. 19e-B: another Hugging Face repo and the Search dialog

46.13 **Show drafters.** On the draft, the HF field's button reads `hf-show-drafters`, and its list is
      the repo's `drafters` as a radio group whose legend is `hf-drafter-legend`, each row the words
      of 46.2 (`draft-repo-drafter-row`, size, parts) with no default mark (no main model of this repo
      to pair). No `files` row, so `refuses` and its disabled rows go.

46.14 **The save of another repo's drafter**: `hf-repo-draft` = the repo id, bare (no tag);
      `model-draft` = the row's `file`; `spec-type` by 46.6's rule with the row's `specType`. The bff
      already checks that pair (`check_repo_draft`).

46.15 **A repo with no drafter**: after Show drafters, `draft-repo-empty` in place of the list; Save
      with the choice and no row refuses with `field-error-no-drafter`, the repo field focused.

46.16 **A saved drafter of another repo**: a bare `hf-repo-draft` with a `model-draft` of a drafter
      kind (46.1): A Hugging Face repo checked, the field holding the repo, the line
      `draft-repo-file-kept` (changed text below) until Show drafters, whose list checks the saved file
      when listed (then nothing is a change).

46.17 **A kept plain draft of another repo**: `hf-repo-draft` with a tag and no `model-draft`, or bare
      with a `model-draft` of no drafter kind: A Hugging Face repo checked, the field holding the
      saved value, the line `draft-plain-kept-hf` (`{0}` the value, or `<repo>: <file>`), in place of
      `hf-repo-kept` and `draft-repo-file-kept`; no changed mark, nothing sent until a pick or None.

46.18 **Search on the draft**: the dialog's step 2 lists the chosen repo's `drafters` as in 46.13
      (legend `hf-drafter-legend`); Choose fills the field with the repo and checks that row; a repo
      with none shows `draft-repo-empty` and Choose stays disabled. The main model's Search is
      unchanged.

46.19 **Texts and the UX check.**

      | key | English |
      | --- | --- |
      | `hf-show-drafters` (new) | `Show drafters` |
      | `hf-drafter-legend` (new) | `Drafter` |
      | `draft-plain-kept-hf` (new) | `Kept as saved: {0} is a plain model, not a drafter, and this page no longer offers one. It still loads; Show drafters to pick one, or pick None.` |
      | `draft-repo-file-kept` (changed) | `Kept as saved: {1} of {0}. Show drafters to pick another.` |
      | `hf-quant-draft-ambiguous` (removed) | no user left |

      The stub's `unsloth/Qwen3-8B-GGUF` listing gains one drafter; `model-profile-draft-search-quants`
      and `model-profile-draft-field-quants` become `model-profile-draft-search-drafters` and
      `model-profile-draft-field-drafters`, waiting for the drafter row (not the disabled BF16); one
      new state `model-profile-draft-hf-plain-kept` (46.17, `draft=hftag`, a saved
      `hf-repo-draft = unsloth/Qwen3-8B-GGUF:Q4_K_M`). Same accessibility rules as 46.12.

## Out of scope

- The bff and the manager: no new field, no new refusal (a plain draft still saves through the API and
  `pai`; 46.9, 46.10 and 46.17 show it). A bff check that a folder `model-draft`'s `spec-type` matches
  its name is a possible follow-up, not asked.
- The instance profile entry page's draft rows (Draft device, Draft GPU layers): they follow whatever
  `model-draft` holds, plain or drafter.
- The Speculative card's group rule and the n-gram boxes (brief 42 NG, 43).
- Reading a GGUF header for the kind (DSpark against DFlash by header, as `pai` does).

## Questions only the user can answer

1. **A drafter whose file name lacks the marker** (for example a DFlash drafter named
   `Qwen3-8B-DFlash.gguf`, capital letters, no `dflash-`): the manager's rule does not see it, so with
   46.5 the page cannot offer it. Recommended: accept that (llama.cpp's own pairing uses the same
   markers); the alternative keeps Browse's Show every .gguf file on the draft and writes no
   `spec-type` for such a pick.
2. **Keep A Hugging Face repo on the draft** (section B)? Recommended yes: Eagle3 and DFlash drafters
   are often published in a repo of their own. The simpler alternative drops the choice (and Search)
   from the draft, leaving None, From the model's repo and A model file, and section B shrinks to the
   kept line of 46.17.
