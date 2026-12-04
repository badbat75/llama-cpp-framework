# Brief 41: a save that met a change elsewhere keeps the user's edits (slice 19d-F1)

Criteria are numbered **F1.n**; test names cite them so (`41 F1.3`). One slice, 13 criteria, no bff
change (B1 and B2 are built). `PLAN.md` 19d; design: `ARCHITECTURE.md` "Revisions that do not go stale
on their own", decision (d).

## 0. What exists (read on main at 16c0230d)

- The model profile page's save (`fe/src/ModelProfilePage.tsx` 1575 to 1631) sends only the changed
  keys (`changed()`, 1442) with the revision of its read. On 409 `model-profile-changed-elsewhere` it
  shows the bar's alert `api-model-profile-changed-elsewhere` ("... your edits here will be lost")
  with Reload; every later Save resends the same stale revision, so the edits can only be dropped.
- The entry page's save (`fe/src/InstanceProfileModelEntry.tsx` 1275 to 1331) sends the entry's WHOLE
  values, `{...loaded.values, ...changes}`. On 409 `stale-revision` it shows
  `api-stale-revision-reread` ("... it has been read again", which is not true) with Reload. A 404
  `no-instance-profile-named` on its save falls to `request-failed`.
- After B1 and B2 a 409 is a real conflict: the bff already retried a save whose own section or entry
  was unchanged. The page needs no new route: it reads again with the GET it already makes
  (`readModelProfile(id)`; `readEntry(profile, model)`, 154).
- A 401 or 403 on Save already keeps the edits: the bar's alert with Sign in, signed in again in place
  (`fe/src/SaveBar.tsx` `useSaveAlert`). Only a READ answered 401 drops the page to the sign-in.
- `pai` has nothing to match: each command reads and writes in one go (`crates/app/src/server_control.rs`
  623, the pool text just read), so there is no edit session to rebase. The web is first.

## 1. The design, in one paragraph

On a conflict the page does what a careful user would do by hand: it reads the settings again, takes
what is now in the file as its new base, and puts the user's own edits back on top, then says so and
lets the user review and Save. Where the user and someone else changed the same key, the user's value
stays on screen (it is what they last chose, and they are about to review it) and the other value is
shown under the field with one button to take it. Nothing is saved without a second press of Save.
Why this and not a merge dialog or a side-by-side diff: one press to recover, the form the user
already knows, no new component but a line under a field (**preference**; the smallest design that
keeps the work, [3.3.7 Redundant Entry](https://www.w3.org/TR/WCAG22/#redundant-entry)).

Terms. **Old base**: the values and revision the page last read or saved. **Edits**: the keys whose
value on screen differs from the old base, when the read again lands (so an edit typed while it runs
counts). A key is the unit the save sends: `device` and `tensor-split` (the GPUs card), `override-tensor`
(the Tensor card), `model`, `hf-repo`, `mmproj` and the other picker keys each count as one key.
**Fresh**: the values and revision of the read again. **Clash**: an edited key whose fresh value
differs from both its old-base value and the value on screen.

## 2. Criteria

Both pages unless a criterion names one. "Conflict" is 409 `model-profile-changed-elsewhere` (model
profile page) or 409 `stale-revision` (entry page).

**F1.1 Read again on a conflict.** On a conflict the page sends its own GET once (one request in the
fake bff's log after the PUT), keeps every field as it is, and shows in the bar's status line
`save-rebasing`. Save and Discard stay `aria-disabled="true"` until the read lands, as during a save;
the fields stay editable.

**F1.2 New base.** When the read answers 200, the page's base becomes the fresh revision and values:
a key the user did not edit shows its fresh value; an edited key shows the user's value. A key whose
fresh value equals the user's value is no longer an edit (not marked changed, not sent).

**F1.3 The next save (model profile page).** The next Save sends the FRESH revision and only the keys
still edited against the fresh values. Example: base `ctx-size=8192`, `temp=0.7`; the user sets `temp`
to `0.5`; elsewhere `ctx-size` became `16384`. After the read again the PUT body is
`{revision: <fresh>, values: {temp: "0.5"}}`, and the page shows `ctx-size` 16384.

**F1.4 The next save (entry page).** The next Save sends the fresh revision and the fresh values with
only the edited keys replaced, never the old base's values for keys the user did not touch. Example:
old base `{device: CUDA0, n-cpu-moe: 10}`, the user sets `n-cpu-moe` to `12`, elsewhere `device` became
`CUDA0,CUDA1`: the PUT body's values are `{device: "CUDA0,CUDA1", n-cpu-moe: "12"}`. A key removed
elsewhere and not edited is absent from the body; one the user cleared is `null` (26.11).

**F1.5 The bar says what happened.** The bar's alert (`role="alert"`, the one the save bar already
renders, no button) shows `save-rebased` when there is no clash, and `save-rebased-clash` when there is,
with `{0}` the clashing fields' labels in page order joined by `, `. The status line shows
`save-unsaved` while edits remain. Announced once by the alert role
([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)). The alert follows the bar's
existing rule: a form that turns clean (Discard, the edits typed back, F1.7) removes it silently.

**F1.6 The clash line.** Each clashing field shows, under its control (after the hint, before an
error), a `p.field-elsewhere` in `--muted` with `field-changed-elsewhere` (`{0}` the fresh value as
the file holds it, in the monospace span Value lists use) or `field-changed-elsewhere-unset` when the
key is absent from the fresh values, then a `.secondary` button `field-use-elsewhere`. The line's id is
in the `aria-describedby` of the field's enabled controls (of its `fieldset` where several controls
write one key), after "Changed, not saved."
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). It is text, not colour, and not an
error: no `aria-invalid`, no danger colour ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
The button's accessible name is `field-use-elsewhere-for` with the field's label, which starts with
its visible words ([2.5.3 Label in Name](https://www.w3.org/TR/WCAG22/#label-in-name)); it is at
least 24 px each way ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).

**F1.7 Use this value.** Pressing it sets the field to the fresh value (the key is no longer an
edit: no changed mark, not sent), removes that field's line, and moves the focus to the field's first
enabled control ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order)). A line also goes when
the user types the fresh value themselves, on Discard, on a 200 Save, and when a later read again
recomputes the clashes.

**F1.8 Focus.** No clash: the focus stays where it was (Save). A clash: the first clashing field in
page order is revealed (its card opened, as a refusal does) and its first enabled control takes the
focus, after the line and the alert are rendered (the bar's existing order for an invalid field).

**F1.9 Nothing to save left.** When every edit equals its fresh value, the form is clean: no alert
(F1.5's rule), the status line shows `save-rebased-clean`, Save is `aria-disabled`.

**F1.10 The read again: session ended.** A 401 or 403 on the read again does NOT leave the page: it
shows the bar's session alert with Sign in, the one each page's save shows on 401 and 403 today
(`session-ended` on the model profile page, `session-ended-retry` on the entry page, `session-revoked`), the form and the old base kept. After signing in, the next Save meets the conflict
again and F1.1 runs.

**F1.11 The read again: gone.** A 404 on the read again keeps the form and the old base and shows the
bar's alert with the save's 404 text: `api-no-model-profile-named` (model profile page);
`api-no-instance-profile-model` with the model's name (entry page). No button, no rebase. The same
texts answer a 404 on the save itself; on the entry page a 404 `no-instance-profile-named` on Save now
shows `api-no-instance-profile-named` instead of `request-failed`.

**F1.12 The read again: failed.** Any other answer to the read again (503, network failure, a body the
page cannot read) keeps the form and the old base and shows `save-rebase-failed` with the bar's Reload
(the existing button and its discard dialog). Save stays enabled: it resends the old revision, meets
the conflict and tries the read again.

**F1.13 Strings.** The two old texts, `api-model-profile-changed-elsewhere` and
`api-stale-revision-reread`, are removed with their entries in `fe/src/test/bff.ts` (575, 579); the
tests that cite them change with this slice: `Defect19d.test.tsx` (19d.2 expects the old text with a
Reload), `ModelProfileSave4.test.tsx`, `SaveAlertClean.test.tsx`, `InstanceProfiles2.test.tsx`,
`InstanceProfiles3.test.tsx`. Each repeated save (a Save, a conflict, a read again, a Save) is one
user action each time: the page never saves on its own.

## 3. Texts (`fe/src/strings/en_US.json`)

| Key | English |
| --- | --- |
| `save-rebasing` | `Changed elsewhere: reading it again…` |
| `save-rebased` | `Not saved: these settings changed elsewhere after you opened them. They have been read again with your edits kept; review them and save again.` |
| `save-rebased-clash` | `Not saved: these settings changed elsewhere after you opened them. They have been read again with your edits kept; review them and save again. Also changed elsewhere, your value kept: {0}.` |
| `save-rebased-clean` | `These settings changed elsewhere to the values you had set: nothing left to save.` |
| `save-rebase-failed` | `Not saved: these settings changed elsewhere after you opened them, and reading them again failed. Save again to retry, or Reload to drop your edits.` |
| `field-changed-elsewhere` | `Changed elsewhere to {0}.` |
| `field-changed-elsewhere-unset` | `Changed elsewhere: removed, so the default applies.` |
| `field-use-elsewhere` | `Use this value` |
| `field-use-elsewhere-for` | `Use this value for {0}` |

## 4. Keyboard and screen reader

Tab order is unchanged but for the clash line's button, which follows its field's controls and
precedes the next field. A screen reader hears, on a conflict: the status `save-rebasing`, then the
alert (`save-rebased` or `save-rebased-clash`); with a clash, the focused control's name, value,
"Changed, not saved." and the clash line. Pressing Use this value is heard as the field taking focus
with its new value. Nothing is announced while typing.

## 5. Out of scope

- Keeping a draft across a sign-in that a READ forced (a 401 on navigation or on Reload drops the
  page and its edits). Recommended for later, not F1: the save path, where the edits are, already keeps
  them through Sign in in place, and after B1 the revision survives a bff restart, so the user's next
  Save after signing in goes through. A draft that outlives the page needs storage in the browser and
  a rule for stale drafts, and with it ARCHITECTURE.md (a)'s per-start keyed revisions of the server file would
  need option B. Worth its own brief only if the user meets it.
- The Server page and the server profile pages (whole-file revision, no retry: a 409 there keeps
  today's Reload).
- A side-by-side diff of the whole profile, or a three-way merge dialog.
- Telling which keys changed elsewhere that the user did NOT edit: they simply show their fresh value
  (a changed mark for them would read as the user's own edit).

## 6. For the UX check

Add two states to `STATES` in `fe/ux/check.js` with the stub answering the first PUT 409 and the GET
again with a moved value: the model profile page after a rebase with one clash, and the entry page
after a rebase with no clash; at 1280 and 320 px, light and dark (axe, no sideways scroll: the clash
line's value wraps anywhere, as Value lists do).
