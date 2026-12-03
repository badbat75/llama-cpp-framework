# Brief 30: settings not applied (slices N1 and N2)

Coordinator, 2026-12-03, built before U17e: a save says "Saved" while an instance keeps its old
settings. Second part: the instance page's address form loses edits on leaving. Fe only.

## 0. What exists

- Since IP3c a write that does not fit an instance is not refused. The manager judges each instance's
  pair when it renders (`service.rs` `pair_fit`, its one caller the render pass): one that does not fit
  keeps its last good files. The write answers 200.
- **Every re-rendering write answers `running` and `notConverged`** (checked in the bff, 2026-12-03:
  `save_answer` and `affected_of` in `crates/bff/src/instance_pool.rs`): the model, server and entry
  saves with a `revision`; the server switch, model add and model remove of an instance profile; the
  instance's profile and address writes; a model profile's rename. A row is `{instance, key, args}`.
  After a time limit that ran out once the write landed, both lists are empty.
- The rows are the **whole pass's**: an instance that did not fit before this write is in it too. So no
  text may say this save caused it.
- `GET /api/instances` rows carry `converged` and `reason` (`{key, args}` or `null`). The fe reads
  neither, and reads `notConverged` only at a rename.
- The keys a row can carry are the four of `pair_fit`, their model profile already a name (except in
  the two `load-on-startup` ones, which name none) and the instance an id:

| Key | Args |
|---|---|
| `model-profile-over-memory` | model profile, instance, needed MiB, available MiB |
| `model-profile-device-outside` | model profile, instance, key, device |
| `load-on-startup-over-max` | count, max, instance |
| `load-on-startup-unlimited` | count, instance |

## 1. Texts

| Key | English |
|---|---|
| `unfit-tile` | `Latest settings not applied` |
| `unfit-instance` | `The latest settings of this instance are not applied. {0}` |
| `unfit-row` | `{0}: its latest settings are not applied. {1}` |
| `unfit-other` | `The reason is {0}.` |
| `save-saved-unfit` | `Saved, but not applied to every instance.` |
| `api-model-profile-over-memory` (changed) | ``"`{0}` does not fit the GPU memory of instance `{1}`: it needs {2} MiB, the GPUs of its server profile have {3} MiB. Lower its Context size or pick a smaller K-cache type or V-cache type (on its page in the instance profile), or let the server profile use more GPUs."`` |

The reason (`{0}` and `{1}` above) is the row key's `api-<key>` text, the instance arg replaced by the
instance's name (`nameOf`); any other key is `unfit-other` with the key. No instance id is ever shown.
With `reason` `null`, `unfit-instance` gets the empty string, trimmed.

## 2. Slice N1: the tile, the instance page, the address form

Files: `Instances.tsx` (the type, `instanceOf`, `Tile`), `InstancePage.tsx`, `InstanceAddress.tsx`, one
new file for the reason's text (the four keys move there; `ModelProfilePage.tsx` and `ServerForm.tsx` may call it, their behaviour unchanged), `en_US.json`,
`strings.test.ts` (M1.1) and `test/bff.ts` (its copy of the text).

1. **30 N1.1** The strings of section 1 exist, `api-model-profile-over-memory` with exactly the new
   text (it replaces 11 M1.1's).
2. **30 N1.2** An item with `converged: false` is unfit, with its `reason` when it is an object with a
   string `key` and an `args` array of strings, else `null`. Any other `converged`, or none, is not unfit.
3. **30 N1.3** Overview: an unfit tile has, after the engine line and before the facts, a `p.notice`
   with the `triangle-alert` icon and `unfit-tile`. It is no link and no live region: the tile's name
   links to the page that says why. A fit tile has none.
4. **30 N1.4** Instance page: an unfit instance has, after its state line and before the run buttons, a
   `p.notice` with the icon and `unfit-instance`. Each of the four keys shows its words with the
   instance's name; an unknown key shows `unfit-other`; no id anywhere in the page's text.
5. **30 N1.5** It follows the page's polled read: it appears and goes with it, with no live region, no
   focus move and no announcement (a poll is not a user's action,
   [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The icon and the words carry it, not colour
   alone ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
6. **30 N1.6** The address form is dirty while the trimmed Hostname or Port differs from the saved one.
   The page then asks before leaving (the app's dialog, and `beforeunload`), through
   `useDirtyReport` and `useWarnOnLeave`. Typed back, it is clean.
7. **30 N1.7** A 200 makes the values it wrote the saved ones at once, without waiting for the list's
   read; a refusal or failure keeps it dirty. An edit typed while the save runs stays, and is dirty.
8. **30 N1.8** The page is dirty while the tags **or** the address are: cleaning one keeps it dirty for
   the other, in both orders.
9. **30 N1.9** Keep editing leaves the typed values and gives the focus back to what asked; Discard
   leaves ([3.3.7](https://www.w3.org/TR/WCAG22/#redundant-entry) asks no less of a kept form).

UX: `stub.py` gains the key `unfit` (`0` default, `1`): the `default` instance answers
`converged: false` and a `model-profile-over-memory` reason with a 64-character model profile name.
`check.js` gains `overview-unfit` (expects the tile's notice) and `instance-unfit` (the page's notice),
both with `unfit=1`.

## 3. Slice N2: the writes

Files: `save.ts` (the `saved` answer gains the rows), `SaveBar.tsx` (the status), `ServerForm.tsx`,
`ModelProfilePage.tsx`, `InstanceProfileModelEntry.tsx`, `InstanceProfilePage.tsx`,
`InstanceProfileSection.tsx`, `InstanceAddress.tsx`, `ServerProfilePage.tsx` if it passes props, one new
component beside the reason's file. The row parser of `names.ts` is the one parser, shared.

1. **30 N2.1** One component shows the rows: a `div` with `role="alert"` (it appears after the user's
   action, 4.1.3), one `p.save-alert` per row, in the answer's order, reading `unfit-row` with the
   instance's name and reason. No rows, no `div`. A malformed row or list is no row.
2. **30 N2.2** Server profile page, 200 with rows and no `running`: the bar's status reads
   `save-saved-unfit`, not `save-saved`, and the rows are in the bar (its children, above the
   Restart offer). With `running` too: the status is `save-saved-restart-ids` as today, with the
   rows and the Restart offer.
3. **30 N2.3** 200 with an empty or missing `notConverged`: as today.
4. **30 N2.4** The rows stay while the save's status does: an edit, the next Save and a Reload take them
   away. The save itself counts as done: the form is clean, the revision is the new one, the focus stays
   on Save changes.
5. **30 N2.5** Model profile page: N2.2 to N2.4.
6. **30 N2.6** Model entry page: N2.2 to N2.4.
7. **30 N2.7** Instance profile page: the server switch, the model add and the model remove each show
   the rows under their own status line, whose words stay as they are; the next write of that section
   clears them.
8. **30 N2.8** Instance page: the profile switch and the address save show the rows under their own
   status line. A row for this instance, when it is among them, makes the status read
   `save-saved-unfit` in place of `instance-profile-switched*` and `instance-address-saved*` (those say
   "now uses" and "listens on", which would be false).
9. **30 N2.9** A rename of a model profile keeps `model-profile-name-saved-unfit` and its own list: out
   of this slice.
10. **30 N2.10** No id is shown: an instance the list does not name reads `name-unread`.

UX: with `unfit=1` the stub's save of a server profile answers one row for `default`, `running` empty.
`check.js` gains `server-profile-saved-unfit`: an edit, Save changes, the status
`save-saved-unfit` and the alert; it is the one state that measures the long bar at 320 px and 200 % text.

## 3b. Slice N3: after the review (before NC's commit)

Coordinator, 2026-12-03, on the design review. N3 wins over N1 and N2 where they differ (listed at the
end). A partly applied save is a warning, not a refusal: the file is written.

Texts (the keys not here keep section 1's):

| Key | English |
|---|---|
| `unfit-bar` (new) | `Not applied to: {0}.` |
| `unfit-profile-link` (new) | `Open its instance profile` |
| `save-saved-unfit` (changed) | `Saved, but not applied to this instance.` |
| `api-model-profile-over-memory` (changed) | `{0} does not fit the GPU memory of instance {1}: it needs {2} MiB, the GPUs of its server profile have {3} MiB. Lower its Context size or pick a smaller K-cache type or V-cache type (on its page in the instance profile), or let the server profile use more GPUs.` |
| `api-load-on-startup-over-max` (changed) | `{0} enabled model profiles would load on startup, but the server loads at most {1} models at once (Max models) and would not start. Turn Load on startup off on another one, or raise Max models.` |
| `api-load-on-startup-unlimited` (changed) | `{0} enabled model profile(s) would load on startup with Max models = 0, which llama-server rejects at startup (it reads 0 as a limit there, not as unlimited). Set Max models to at least {0}, or turn Load on startup off.` |
| `api-model-profile-device-outside` (changed) | `{2} = {3} names a GPU outside the GPUs of instance {1}'s server profile, so model profile {0} may not use it. Pick one of those GPUs, or let the server profile use more first.` |

"Max models" is `server-max-models`, "GPUs" is `server-devices`. `cli.toml` keeps its texts: it names
the keys of the file.

1. **30 N3.1** The texts above are in `en_US.json`, exactly.
2. **30 N3.2** In the Save bar (server profile, model profile, model entry) the rows are one `div` with
   `role="alert"` and class `not-converged-rows`, holding one `p.notice`: the `triangle-alert` icon, then
   one `span` with `unfit-bar`, its `{0}` the instances' names joined by `", "`, in the answer's order,
   each instance once. A name the list has is a link to that instance's page (N1.4 says why there); one
   it has not is `name-unread`, plain text. No reason in the bar.
3. **30 N3.3** The bar's status, 200 with rows and no `running`: the text `save-saved` ("Saved.") with
   the class `saved-unfit`; with `running` it stays `save-saved-restart-ids` with its class. Both classes
   and `saved-restart` are `--warning`; the words and the icon carry it without colour
   ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
4. **30 N3.4** On the instance profile page and the instance page each row stays whole (N2.1's
   `unfit-row`), as `p.notice` with the icon and the text in one `span`, not `p.save-alert`; the `div`
   keeps `role="alert"`.
5. **30 N3.5** On the instance page a row for the instance itself is not shown: the status says
   `save-saved-unfit` and the header's notice says why. Rows of other instances stay. Only its own row:
   no `div`.
6. **30 N3.6** The notice of N1.4 ends with a link `unfit-profile-link` to the instance's instance
   profile, in the same `span` after the words, when the item's `instanceProfile` is not empty; else no
   link.
7. **30 N3.7** Address form: when a later read brings another record, a clean form takes its values; a
   dirty one keeps the typed ones and is compared with the new record. A read that brings the same
   record changes nothing (N1.7 stays).
8. **30 N3.8** The sheet: `.not-converged-rows { flex-basis: 100%; min-width: 0; overflow-wrap: anywhere }`
   ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). Between two `p` of it, `--space-2`; no margin after
   the last in the bar.
9. **30 N3.9** `check.js`: in `openedChain` and `opened`, a control not visible within `RENDER_MS` is a
   finding, in every state (wait for it, do not only ask `isVisible`). Measured 2026-12-03 for
   `openedChain`: of the 14 states with `opens` only `server-profile-saved-unfit` turns red (18 of 18
   loads). `opened` was not measured: if a state hides its control at a width on purpose, give that state
   `optional: true` and name it in the report.
10. **30 N3.10** `server-profile-saved-unfit`: `key=set`; expects `#page-heading` and `.save-bar`; opens:
    `fill` `[id$="-ThreadsBatch-control"]` with `2`
    (the stub's document holds 8, so the control is enabled), click Save changes, await `.save-bar .not-converged-rows .notice`. A new state
    `server-profile-saved-unfit-many` does the same with `unfit=2` and `list=many`: the stub answers two rows,
    `default` and the instance labelled `LONG_LABEL`, and `running: ["default"]`; it awaits the Restart
    button too.
11. **30 N3.11** The `many` state carries `barMax: 0.5`: at 320x900, 100 % text, the bar's height is
    at most half the viewport's, a finding otherwise. No sideways scroll in any mode, as for every state.
    The tester shows N3.9 to N3.11 red before the sheet changes.

Focus and keyboard: no focus move. The bar's links are after Save, Discard and Delete and before
the Restart offer in the Tab order, as in the DOM. Following one leaves a clean form, so nothing is asked.

**What changes in N1 and N2:**

| Criterion | Change | Test file |
|---|---|---|
| N1.1 | texts | `strings.test.ts`, `test/bff.ts` |
| N1.4 | the link ends the notice; the words are the `span`'s text | `InstanceUnfit30.test.tsx` |
| N1.6 | adds: a clean form follows the record | `InstanceAddressDirty30.test.tsx` ("a changed record is the saved value": the fields now change by themselves; add the dirty case) |
| N2.1 | one `p.notice` with links in the bar; `p.notice` rows elsewhere | `NotConverged30Server.test.tsx`, `NotConverged30Pages.test.tsx`, `NotConverged30Instance.test.tsx` |
| N2.2, N2.5, N2.6 | status `save-saved` with the class, for `save-saved-unfit` | `NotConverged30Server.test.tsx`, `NotConverged30Pages.test.tsx` |
| N2.7 | the rows' markup only | `NotConverged30Instance.test.tsx` |
| N2.8 | the own row is not shown, the status is | `NotConverged30Instance.test.tsx` |
| N2.10 | in the bar, plain text in the list of names | `NotConverged30Server.test.tsx`, `NotConverged30Instance.test.tsx` |

N2.3, N2.4 and N2.9 stand as written. Also: `Reflow.test.ts` (10 R1.8) gains the class
`not-converged-rows`, and `saved-unfit` and `saved-restart-ids` if its list names the classes.
`ServerSave.test.tsx` reads the changed texts through `en()`, so it stays.

Out: a link to the entry page of the named model (the reason carries a name, not an id), the tile's
weight, the instance profile page's status words.

## 4. Order and out of scope

N1, then N2 (N2 uses N1's reason text), then N3, then U17e E1 (same three form files).
Out: pending restart on the tile, a nav mark, showing the rows of the create forms and deletes (they
answer none), a retry button (fixing the setting and saving is the retry), the rename's own text.
Tests that change: those that pin `save-saved` after a reply with rows (none found today; every fixture
sends `[]`), 11 M1.1 and 28 V2b.5's use of the memory text through `t`.
