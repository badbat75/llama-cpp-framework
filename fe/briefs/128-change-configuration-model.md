# Brief 128: change the model of a configuration (step 44, CM3)

User, 2026-12-23: "be able to change the model inside a configuration of the instance". Today the configuration must be removed
and added again, and its settings are lost.

The design in one line: **Model profile** becomes a select on the configuration's page, saved by Save changes with everything else.
The common case (another quantization or version, same settings) is pick, save, restart.

Page: `fe/src/InstanceProfileModelEntry.tsx`, both engines. Criteria **CM128.n**. Contract: `api-contract.md`,
`PUT /api/profiles/instance/{p}/models/{m}` (`same-as`). Design: `ARCHITECTURE.md` "Changing the model of a Shadow".

Words used here: the **saved model** is the one the entry's last read or save gave (`shadowOf`); the **picked model** is the one the
select holds once its read landed (CM128.3). With nothing picked they are the same and the page is today's page.

## 1. The field

**CM128.1 Where.** First field of the form, between the summary line and "Name clients select": the model, then the name it is
served under. A `.field` as the name's, label `instance-profile-models-add-label` ("Model profile", the add form's word), a native
`select`, then the open hint `instance-profile-entry-model-hint`; on a node where `showEngine(engine)` is true the hint has a second
line, `instance-profile-entry-model-listed` ({0} the engine's name). No field when the read has no `shadowOf`. Disabled with the
other fields when the engine is not installed (`frozen`); inert while a save runs, as the name field.

Rulings: the architecture line stands directly under the model field, before the name field, since it describes the chosen model and follows the choice at once (the summary line stays above the model field, CM128.1).

**CM128.2 What it offers.** The rows of `GET /api/profiles/model` whose `engines` hold the entry's engine, and the saved model
always. Never `*` (the route does not list it; an id `*` is dropped all the same), never a profile with no name (28 V2b.3). Text: the
name; value: the id. Sorted by name, ignoring case, numbers compared as numbers: the add form keeps the file's order, but here
the usual pick is a sibling of the current model, and sorting puts them side by side. Models this instance profile already
serves are offered too. The list is read with the page's other reads. When it fails, the select holds the saved model alone and the line
`instance-profile-models-load-failed` stands under it with the button Read again (`read-again`), which reads only this list and
leaves the focus on the select once it answers; the rest of the page works.

**CM128.3 Picking reads first.** A pick shows at once in the select and starts the two reads the page makes on arrival for a model,
now for the picked one: its profile's form and its file's facts (`readFromModel`, `readModelInfo`). Until they land the status line
under the select says `instance-profile-entry-copy-reading` ("Reading {0}…") and Save is off (`saveDisabled`); the cards stay as
they were. The last pick wins: an older read that lands is dropped, and so is one Discard or a pick of the saved model overtook. A
file whose facts cannot be read (`reason`, or no answer) does not stop the pick: the cards say so as today.
If the **profile** cannot be read, the select goes back to what it held and the field shows the error
`instance-profile-entry-model-unread`; a 401 or a revoked session shows the Save bar's own alert instead (Sign in for the 401).

**CM128.4 The page follows the picked model, before the save.** Everything drawn from the model reads the picked one: the
unknown-architecture line, the layer blocks and limits of the GPUs, tensor and expert rows, the draft and projector rows, on Strata the
shape's rows, its "takes fewer settings" line and the projector link. No setting of the form changes. The h1 (the name), the summary
line and the sentence linking the model profile keep the saved model until the save. Picking the saved model again
brings everything back, typed settings included.

## 2. What the pick says

Under the select, in this order, each a plain `.field-hint` line, only while the picked model is not the saved one, only when it has
something to say. For a sibling with the same layers that is one line.

**CM128.5 Kept settings.** `instance-profile-entry-model-kept`: {0} the saved model, {1} the picked one, {2} the settings chosen
for the old model that the file holds and the user has not edited since the page's read, joined `, `, each as "label value":

| Engine | Keys, in this order, with their own field's label |
| --- | --- |
| llama.cpp | `ctx-size`, `tensor-split` (label `model-profile-gpu-distribution`), `n-gpu-layers`, `n-cpu-moe`, `override-tensor` (label `model-profile-tensor-placement`, no value) |
| Strata | `layer-split`, `max-context`, `expert-cache` |

A value `auto`, `all` or `0` is not listed: it suits any model. A setting of CM128.6 is not listed here. Editing a listed setting
takes it off the line. No setting left: no line.

Rulings: the settings to be removed are listed in the page's own row order; a `vision` or learn value reads with the words its own row shows.

**CM128.6 Settings the picked model does not take (Strata).** Save removes them, and the page says which before the save:
`instance-profile-entry-model-dropped` ({0} the picked model, {1} the settings, "label value", joined `, `). They are:
- a key the form or the file holds that the shape's program does not take (`shapeTakes`, `shapeEmits`), including
  `expert-profile-learn`, which has no field on this page (label `strata-entry-learn`);
- a `kv` whose format the shape does not take;
- `vision` other than off, when the picked profile has no `mmproj`.

Save sends `null` for each one the file holds and leaves out the others (as `strataDropped` does; its own case stays). The form's
values are not touched, so picking the old model again loses nothing. The page's own shape refusal (SH2c.8) does not apply to them;
it still applies with nothing picked. On such a row the notice reads `strata-shape-removed` or `strata-shape-kv-reset` in place of the
two that ask to tick default; choosing a format the shape takes ends the row's case and that format is sent. The Picture reader row is as today
(disabled, with its line and link). Why not make the user clear each one: every one of them would be refused, so there is
nothing to decide, only something to know.

**CM128.7 Layers.** When both files' layer counts are known and differ, and CM128.5 shows a line, a second line after it:
`instance-profile-entry-model-layers` ({0} picked, {1} its layers, {2} saved, {3} its layers). It is why a split may no longer suit.

**CM128.8 The kept name.** Under the name field, while the picked model is not the saved one and the name is not edited:
`instance-profile-entry-name-other-model` ({0} the name, {1} the picked model, {2} the saved one), in the name's
`aria-describedby`. The name's field is the next Tab stop after the model's, so changing it is one Tab away: no button. Once the name is
edited, today's warning (91.3) takes its place.

**CM128.9 Heard once.** When the pick's reads land, a visually hidden `role="status"` in the field gets the lines of CM128.5 to 7
in one text; the next edit, save or Discard empties it. The visible lines are not live, so typing a context size
repeats nothing; they are in the select's `aria-describedby`, after the hint and before the error.

## 3. The save

**CM128.10 What is sent.** `values['same-as']` = the picked id, only when it differs from the saved model; everything else as today,
in the one PUT. A pick alone makes the form dirty; Discard puts the saved model back. A name changed in the same save asks
its question as today (brief 110) and one OK covers both; a model change alone asks nothing. After a 200 the
picked model is the saved one, everywhere on the page, with no read and no focus move.

**CM128.11 Restart.** As any save: `save-saved-restart-ids` and the Restart offer for the ids in `running`. Nothing restarts by
itself.

**CM128.12 It does not fit (`notConverged`, llama.cpp only).** After a save that changed the model of a configuration that is on:
- the bar's notice reads `unfit-bar-model` in place of `unfit-bar`, its names links as today;
- an instance in `notConverged` gets no restart button and is not in the restart sentence, even if `running` names it: a restart
  would not serve the new model. The other instances keep both;
- the reason stands under the select, one line per instance: `unfit-row`, warning icon, not live (the bar's alert spoke). It stays
  while the user lowers the settings, until the next save, pick or Discard. The bar never holds the reason (`fe/DESIGN.md` 5.2).

**CM128.13 Refusals.** Nothing was written; the edits stay; bar text `save-invalid` when a field is marked.

| Key | Where | Text |
| --- | --- | --- |
| `no-model-profile-named`, with `same-as` sent | the select | `api-no-model-profile-for-engine` ({0} the engine's name) |
| `strata-model-key-missing` `[mmproj]` | the Picture reader row | `strata-entry-vision-no-file` ({0} the picked model) |
| `strata-model-key-missing`, another key | the select | `api-strata-model-key-missing`, as it is |
| `strata-expert-profile-save-twice` | the select | `api-strata-expert-profile-save-twice` ({0} the picked model) |
| `strata-shape-key`, `strata-kv-value` | their row, as today | as today |
| `moe-cache-below-floor`, device and value rules | as today | as today |

When a save sent `same-as` and the refusal's row is not on the page or cannot take the focus (the key may be one of the model
profile's own), the select is marked instead, with the same text: picking another model is then the way out. The focus
goes to the marked control, its card opened first. A pick or an edit of the field clears its error.

**CM128.14 Changed elsewhere.** A 409 `stale-revision` reads the entry again (brief 41).
- Fresh model the same: today's rebase; the pick stays.
- Fresh model another, nothing picked here: the page takes it, reading its form and facts first; if they cannot be read,
  `save-rebase-failed`. The label "Model profile" is added to the names of `save-rebased-clash`, so the user knows it moved.
- Another there and picked here: the pick stays on top, as a typed name does, with the same label in the note. If the pick is the
  fresh model, it is no longer an edit.

The read the Enabled switch makes after its write follows the same rule: it compares the model too, not only the values.

## 4. Strings (`fe/src/strings/en_US.json`)

| Key | English |
| --- | --- |
| `instance-profile-entry-model-hint` | `The model this configuration runs. Changing it keeps the name, the settings and the place in the list.` |
| `instance-profile-entry-model-listed` | `Only model profiles with settings for {0} are listed.` |
| `instance-profile-entry-model-unread` | `{0} could not be read, so the model is unchanged. Choose it again to retry.` |
| `instance-profile-entry-model-kept` | `Kept from {0}, so check that they suit {1}: {2}.` |
| `instance-profile-entry-model-dropped` | `{0} does not take these settings, so Save removes them: {1}.` |
| `instance-profile-entry-model-layers` | `{0} has {1} layers; {2} has {3}.` |
| `instance-profile-entry-name-other-model` | `Clients that ask for {0} will get {1} instead of {2}. To avoid that, change the name here.` |
| `strata-entry-learn` | `Learning the expert profile` |
| `strata-shape-removed` | `The {0} program does not take this setting: Save removes it.` |
| `strata-shape-kv-reset` | `The {0} program does not take the format {1}: Save goes back to the default. Or choose one of its formats.` |
| `strata-entry-vision-no-file` | `{0} has no picture projector file. Turn the picture reader off, or choose another model profile.` |
| `unfit-bar-model` | `Not applied to: {0}. The model served until now stays, even after a restart; the reason is under Model profile.` |
| `api-no-model-profile-for-engine` | `This model profile was deleted, or has no settings for {0}. Choose another one.` |
| `api-strata-expert-profile-save-twice` | `This configuration learns the expert profile, and {0} writes it too (expert-profile-save): only one may. Remove that setting from the model profile, or choose another one.` |

Reused: `instance-profile-models-add-label`, `instance-profile-models-load-failed`, `read-again`,
`instance-profile-entry-copy-reading`, `unfit-row`, `api-strata-model-key-missing`, `save-*`, the fields' own labels.

## 5. Keyboard, screen reader, narrow and large text

- Tab order: the profile links of the summary, Model profile, (Read again), Name clients select, then as today (2.4.3).
- A closed native select fires `change` at each arrow key: here that only reads, never writes, and the last pick wins. Nothing moves
  the focus or opens anything (3.2.2).
- Label, hint, lines and error are tied to the select by `for` and `aria-describedby`, the error with `aria-invalid` (1.3.1, 3.3.1,
  3.3.2); reading and landing are said by the status lines (4.1.3); what is kept, removed or not applied is in words, not in colour (1.4.1).
- 320 px and 200 % text: the select takes the field's width and its shown name may be cut, so the lines under it write both names
  whole, wrapping anywhere (`overflow-wrap: anywhere`, each line `flex-basis: 100%`, `min-width: 0` in `.field-control`). No
  sideways scroll (1.4.4, 1.4.10). With `unfit-bar-model` and one instance the bar stays within half of a 320 x 900 view at 100 % text.
- Read again and the select are at least 24 px high (2.5.8): the sheet's `--control-h` already gives 40.

## 6. States for the UX check

New stub answers: three more model profiles with long names that differ at the end (two llama.cpp siblings with the same and
another layer count, a Strata `nemochonk` one without `mmproj`), `same-as` accepted in the entry's PUT, and a switch for the
refusals. Every state at 1280 and 320 px, light and dark, and at 200 % text.

| State | Must show |
| --- | --- |
| `entry-model-128` | the select with the saved model, both hint lines, no other line |
| `entry-model-picked-128` | llama.cpp, a sibling with another layer count: kept line, layers line, the name's line |
| `entry-model-reading-128` | the reads held: "Reading …", Save off |
| `entry-model-list-failed-128` | the list 503: the line and Read again |
| `entry-model-unread-128` | the picked profile's read fails: the select back, the error |
| `entry-model-saved-128` | saved with a running instance: sentence and Restart button |
| `entry-model-unfit-128` | `notConverged`: the bar's notice, no Restart button, the reason under the select |
| `entry-model-refused-128` | `no-model-profile-named`: the select marked and focused, not under the bar |
| `strata-entry-model-dropped-128` | to `nemochonk`, with `layer-split`, `kv` and `vision` held: the removed line, the row notices |
| `strata-entry-model-twice-128` | `strata-expert-profile-save-twice` under the select |

## 7. Not built

- A dialog or wizard, a "Change model" button, a search box in the select, a link to each kept setting.
- Changing the model from the instance profile's table, the instance page or the Overview.
- Clearing or recomputing the split, layers or context for the new model; a "use the defaults" button.
- A button that renames the configuration after the model; a restart question for a model change alone.
- Preparing a llama.cpp model for Strata from here (the add form does it), or changing the configuration's engine.
- A fit check before the save: the page has no such estimate, the manager judges at the save (llama.cpp) and Strata sizes at its start.
- A field for `expert-profile-learn`: `pai` sets it.

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/ (1.3.1, 1.4.1, 1.4.4, 1.4.10, 2.4.3, 2.5.8, 3.2.2, 3.3.1, 3.3.2, 4.1.3). Read in
the code on 2026-12-23, CM2 uncommitted: `strata_cfg.rs` `check_new_original`, `service.rs` `drift_running_using_profile`.
