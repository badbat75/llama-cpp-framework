# Brief 51: Remove a held model-url or docker-repo (CM7h)

Criteria are numbered **51.n**; test names cite them so (`51.4`). No `51.` id exists in `fe/src`
(grep, 2026-12-09). One slice of the tester's size: 51.1 to 51.10, after the bff part (section 1).

User's decision (2026-12-09): a model profile made earlier can still hold a `model-url` or
`docker-repo` key. Since brief 49 (CM7e) the page shows it as a held key with a notice but offers no
way to remove it, unlike the held download keys (`hf-repo`, `mmproj-url`, `hf-repo-draft`), which the
next save drops. The notice now gets a Remove action that drops that key on the next save, in the
same way.

---

## 0. What exists (main at 1da950c2)

- **The notice** (`fe/src/ModelProfilePage.tsx` 1452 to 1474, 2555 to 2559): `otherSource` is the
  first of `model-url`, `docker-repo` the read holds not blank, and only when the section has neither
  `model` nor `hf-repo` (`savedKind === null`). It renders a `p.notice` (no icon) first in the main
  picker's `div.source-picker`, text `model-source-other`, id `${pickId}-other`, in the combobox's
  `aria-describedby` (49.9). Every save is then refused by the manager with 422
  `model-profile-download-key` (`crates/core/src/checks.rs` `download_key`, run on the whole section).
- **The held `hf-repo`** (49.4, 49.5, 49.8): Save drops it only with a file picked; with none picked
  Save sends nothing and the Model file shows `field-error-pick-file`.
- **The bff refuses both keys in a body** (`crates/bff/src/model_profiles.rs` `parse_body`, 1984 to
  1989): a key outside `checks::WEB_MODEL_PROFILE_KEYS` is 400, `null` included. So the page cannot
  drop them today: this is why 49.9 said "this page cannot remove".
- **`pai`** has no picker and no Remove: `pai`'s save refuses the same keys (CM4), and the user edits
  `models.ini` by hand. The web is first here.

## 1. Before the web slice: the bff (a coordinator's slice, not the tester's of this brief)

`parse_body` accepts `model-url` and `docker-repo` with the value `null` only; a string for either
stays 400 (they are no web keys: the page never writes one). `fe/briefs/api-contract.md` "Accepted
keys" says so. Unverified by me: that the manager's write applies a `null` of a key outside the web
list as it does for the others (the bff writes the edited section through the manager); the coder or
the architect confirms it with that slice's test.

## 2. Design choices (and why)

1. **Remove is a `.secondary` button right after the notice, outside it**, on its own line at its
   own width, `--space-3` below the notice (51.2), start-aligned with it. Not inside the notice: a Notice is
   a flex row holding one run of text (`fe/DESIGN.md` "Notice"), and a button beside the text would
   squeeze it at 320 px. It reuses the clash line's pattern (a line, then a `.secondary` button that
   acts on it: "Use this value").
2. **A pending removal is an edit like any other, with no Undo**: the picker box gets the changed bar
   and "Changed, not saved.", the Save bar counts it, and the Save bar's **Discard** puts the key back,
   as Discard puts back a removed Tensor placement rule (`fe/DESIGN.md`, rows of a list: "There is no
   Confirm: Discard puts a removed row back"). Nothing is written until Save, so nothing needs a
   Confirm. Rejected: an Undo button (a second way to revert that only this field would have).
3. **Remove moves the focus to the Model file combobox**, the next step: the section needs a model
   file once the key is gone (the manager's `model-profile-no-model`), and the combobox's description
   now reads the pending text. No live region is added: the focus move announces it.
4. **A file pick also removes the key** (the removed text shows, the button goes), as a pick drops a
   held `hf-repo` (49.5): a section with both a `model` and a `model-url` is refused by the manager
   anyway, so keeping the key beside a pick could never save. Remove stays the explicit action the
   user asked for.
5. **The notice also shows when `model` is set** (today it shows only with no model): such a section
   is refused on every save as well, and today the page gives no reason. With a model saved, Save
   after Remove needs no new pick. The `hf-repo` notice still wins when both are held (out of scope,
   section 6).

## 3. Criteria

51.1 **When it shows.** When the read's `values["model-url"]` or `values["docker-repo"]` is not blank
     and `hf-repo` is blank (whatever `model` holds): first in the main picker's box, the `p.notice` of
     `model-source-other` filled with the key and value (the first of `model-url`, `docker-repo` held),
     in the combobox's `aria-describedby`, not `role="alert"` (on arrival, not a change). Right after
     it, a `button.secondary` (`type="button"`) whose visible text and accessible name are
     `model-source-other-remove` filled with that key ("Remove model-url")
     ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name),
     [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)). With neither key held, neither shows.

51.2 **Its place.** The button is the box's second child, after the notice and before the changed
     text and the Model file field; it starts at the notice's left edge (within 1 px), its top
     `--space-3` below the notice's bottom (amended 2026-12-09 at review from `--space-2`: the built
     12 px gap reads well, coordinator's acceptance), at its own width (not stretched), at least 40 px high
     (the global button, [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).

51.3 **Remove.** Activating it (click, Enter or Space) sends nothing. The button is removed; the
     notice keeps its id and place and its text becomes `model-source-other-removed` filled with the
     key and value; the box gets `.changed` and the `ChangedText` ("Changed, not saved."), whose id
     joins the combobox's `aria-describedby` after the notice's; the Save bar status says
     `save-unsaved` and Save and Discard are enabled; the focus moves to the Model file combobox
     ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order); [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)
     by the Save bar's existing status line).

51.4 **A pick removes it too.** With the key held and Remove not pressed, picking a file from the
     combobox's list gives the same state as 51.3 (removed text, no button, changed mark, dirty),
     except that the focus stays where the pick leaves it.

51.5 **Discard puts it back.** After 51.3 or 51.4, the Save bar's Discard, as it acts today, brings
     back the `model-source-other` text and the
     button, removes `.changed` and the changed text, and leaves the page clean.

51.6 **Save with no model.** With the removal pending, no file picked and no `model` saved, Save
     sends nothing: the 49.5 rule (the Model file shows `field-error-pick-file` with
     `aria-invalid="true"`, the bar's alert `save-invalid`, the Assets card opens, the box scrolled into
     view as brief 50 set, the focus on the combobox)
     ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
     [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).

51.7 **What Save sends.** With the removal pending and a file picked (or a `model` saved), the one
     `PUT /api/profiles/model/{id}` carries `"model-url": null` for a held `model-url` and
     `"docker-repo": null` for a held `docker-repo` (both when both are held), with `"model": <path>`
     when a file was picked, beside the other edits. Without a removal pending (the key held, nothing
     picked, Remove not pressed) the body carries neither key, as today, and the manager's 422
     `model-profile-download-key` shows as 48.9 does. After a save that lands, the page re-reads and
     the notice and the button are gone.

51.8 **Closed card.** With the Assets card closed and the removal pending, its toggle counts the
     Model file as one changed field, as any picker edit does (17 U17e).

51.9 **Keyboard and focus order** in the open Assets card: Remove, the Model file About, the Model
     file combobox, Browse, then the optional pickers as 49 set; after Remove, the combobox first.
     The About toggle stays in the label row, as on every field (`fe/DESIGN.md` 5.2, Hint), so the
     order follows the reading order ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
     (Amended 2026-12-09 at review: the first text put About after Browse, which moved the toggle
     out of the label row into the control column, stretched to its width, between Browse and the
     folder line, with its hint opening above the control, on every model profile page.)
     Remove is a native `button`, so Enter and Space both act; nothing acts on focus or on hover
     ([3.2.1](https://www.w3.org/TR/WCAG22/#on-focus)).

51.10 **Reflow.** At 320 px the notice wraps the URL inside its border (the `.notice`'s
     `overflow-wrap: anywhere`) and nothing scrolls sideways; the button keeps its whole text on one
     line ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). Light and dark use the existing
     `.secondary` and `.notice` tokens, already at AA ([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum),
     [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)).

**Screen reader**: Tab to Remove announces "Remove model-url, button", the next Tab "About Model
file, button, collapsed"; the combobox reads "Model
file", then the notice, then (after Remove) "Changed, not saved.".

## 4. Strings (`fe/src/strings/en_US.json`)

Changed:

| Key | English |
|---|---|
| `model-source-other` | This profile still names a download, {0} = {1}, which model profiles no longer hold, so every save is refused while it is there. Remove it, then save. |

New:

| Key | English |
|---|---|
| `model-source-other-remove` | Remove {0} |
| `model-source-other-removed` | Save removes {0} = {1}; Discard keeps it. The profile then loads the Model file below: pick one if it is empty. |

`{0}` is the key as the file spells it (`model-url`, `docker-repo`), `{1}` its value.

## 5. UX check (`fe/ux/check.js`, stub `fe/ux/stub.py`)

- **Stub**: `main=url` holds `model-url = https://huggingface.co/ggml-org/gemma-3-1b-it-GGUF/resolve/main/gemma-3-1b-it-Q4_K_M.gguf`
  with no `model`, no `hf-repo` (a long unbroken value, for 51.10).
- **New** `model-profile-other-held`: `set: 'session=admin&main=url'`, the Assets card opened, expect
  `main p.notice` with the start of `S['model-source-other']` and
  `main .source-picker > button.secondary` with `Remove model-url`.
- **New** `model-profile-other-removed`: the same, then click that button; expect the notice with the
  start of `S['model-source-other-removed']`, `main .source-picker.changed`, and no such button.
- Both at 1280 and 320 px, light and dark, in the three browsers as every state (axe, no sideways
  scroll); `narrowHeight: 568` like `model-profile-download-held`.

## 6. Out of scope

- A section holding `hf-repo` and `model-url` together (the `hf-repo` notice shows, as today; no
  node has one), and the short and env spellings of the keys (`DOWNLOAD_KEY_ALIASES`): a save stays
  refused with 422 `model-profile-download-key`, shown as 48.9.
- The create form and the instance profile entry page: they never show these keys.
- A Remove for the held `hf-repo`, `mmproj-url`, `hf-repo-draft`: Save already drops them (49.8).

## Assumptions (taken without the user)

1. No Undo: Discard reverts, as for a removed rule (choice 2).
2. A file pick removes the key too (choice 4).
3. The notice shows with a `model` saved as well (choice 5); if the coordinator wants the slice
   smaller, drop it and keep 51.1's "whatever `model` holds" as "with `model` blank".
