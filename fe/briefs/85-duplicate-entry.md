# Brief 85: duplicate a listed model, and say where its settings live (PLAN.md step 28)

Criteria are numbered **85.n**; test names cite them so (`85.4`). No em-dashes anywhere.

The user's goal (2026-12-15): run one model profile twice in the SAME instance profile with
different instance settings (two context sizes, say). An instance profile lists a model profile
once (the entry `[<p>/<m>]` is keyed by the model id, and the model's name is what clients
request), so the user chose "the clone, made convenient" over true variants: no architecture
change. Before this, a variant took four steps on two pages (copy the model profile on Model
profiles, open the instance profile, add the copy with Start from, set it). The review before this
brief (designer, 2026-12-15) also found the web UI hides where context, GPUs, layers, batch and
cache are set: every label around the entry says "model profile". Part A fixes the words, part B
adds the duplicate.

## 0. What exists, verified

- Model profile create by name with a copy: `POST /api/profiles/model` `{"name", "from"}`, 201
  `{"id"}` the manager drew (`crates/bff/README.md` 188, 863-868, 1061-1075;
  `fe/briefs/api-contract.md` 95, 776-787). The copy leaves out the entry keys
  (`checks::PLACEMENT_KEYS`) and lands unlisted (`usedBy: []`). Refusals: 409
  `model-profile-name-taken` and 422 `invalid-model-profile-id`, each with `field: "name"` for a
  create by name (README 865-868); 422 `no-model-profile-named` `field: "from"`; 400
  `model-profiles-malformed`; 413; 401 `session-required`; 403 `session-not-administrator`; 503
  `client-unavailable`; 504 `client-timeout` (outcome unknown); 502 `client-other`. The web create
  sends exactly this body today (`fe/src/NewModelProfile.tsx` 328-331) and maps the refusals
  (45-70, 343-420).
- Add with a source entry: `POST /api/profiles/instance/{p}/models` `{"model", "fromProfile",
  "fromModel"}`, 201 with the affected answer `{running, notConverged}` (README 205;
  api-contract 114, 1045, 1069-1079; brief 81). Refusals: 400 `instance-profile-malformed`; 404
  `no-instance-profile-named` (the target); 422 `no-instance-profile-named` / `no-instance-profile-model`
  `field: "from"` (the source); 422 `no-model-profile-named` `field: "model"`; 409
  `instance-profile-model-listed`; plus 401, 403, 503, 504, 502. The page's add already maps them
  (`fe/src/InstanceProfilePage.tsx` 1060-1150).
- Both routes exist: nothing is missing. No route does both steps in one write, so a failure
  between them leaves the copy made and unlisted (85.9).
- Name rule: letters, digits, `.`, `-`, `_` (`model-profile-name-hint`); names compared without
  letter case (`api-model-profile-name-taken`). So the prefilled name takes a `-N` suffix, never
  ` (2)`.
- Split for the small model (playbook): **85a** is part A (85.1 to 85.5, words and links, no new
  write); **85b** is part B (85.6 to 85.13). Each sub-slice runs on its own; 85b's tests read
  85a's keys.

## Decision (the designer's, for the coordinator to relay)

The instance profile page's section is titled **Models** and its first column **Model**, not
"Model profiles" / "Model profile": the rows lead to the model's settings in this instance profile,
and "model profile" made the user look for context on the model profile page. The add keeps "Add a
model profile": what it picks is a model profile.

## Part A (85a): where each setting lives

**85.1 Instance profile page, the section's words.** Values change, keys stay:
- `instance-profile-models-title`: "Models"
- `instance-profile-models-column-name`: "Model"
- `instance-profile-models-intro`: "The models every instance running this profile serves, in this order. Open one to set its context, GPUs, layers, batch and cache here; duplicate one to serve it again with other settings."
(2.4.6 Headings and Labels: https://www.w3.org/WAI/WCAG22/Understanding/headings-and-labels)

**85.2 The add form's copy choice.** Values change:
- `instance-profile-models-source-copy`: "Another entry's settings"
- `instance-profile-models-copy-hint`: "Its context, GPUs, layers, batch and cache are copied. The model profile's own settings stay shared, not copied."

**85.3 The entry page's head** (`InstanceProfileModelEntry.tsx`, the `Summary` and the link
paragraph after it, 1621-1638):
- `instance-profile-entry-summary` value: "A model in the instance profile {0}, on the server profile {1}." (links as today).
- The paragraph holding only the "Model profile <name>" link is replaced by one paragraph, `id="instance-profile-entry-split"`, of two sentences:
  - new `instance-profile-entry-split`: "This page sets its context, GPUs, layers, batch and cache in this instance profile only. Its file, sampling, chat template and speculation are in the model profile {0}, shared by every instance profile that lists it." `{0}` is a link to the model profile page whose text is the model's name (`name-unread` while unread, as the page's other names).
  - new `instance-profile-entry-duplicate-hint`: "To serve it a second time here with other settings, duplicate it in the list of {0}." `{0}` is a link to the instance profile page, text its name (the same fallback). Split each text on its placeholder, as `Summary` does.
- `instance-profile-entry-model-link` is retired (removed from `en_US.json` and the code).
Each link's text is a name and its sentence says what it is (2.4.4 Link Purpose (In Context):
https://www.w3.org/WAI/WCAG22/Understanding/link-purpose-in-context).

**85.4 The model profile page's note** (`ModelProfilePage.tsx` 2499-2512, `p.intro`):
- With `usedBy` not empty: `model-profile-placement-elsewhere` value "Context, GPUs, layers, batch and cache are set for this model in each instance profile that lists it:" then one link per `usedBy` id in order, separated by ", ", ended by ".". Each link goes to that profile's entry of this model (`instanceProfileModelHref(p, doc.id)`), text the instance profile's name (`name-unread` fallback). Today only the first is linked: every one is now.
- With `usedBy` empty: new `model-profile-placement-none`: "No instance profile lists this model yet, so it runs nowhere: add it to one in {0}, where its context, GPUs, layers, batch and cache are set." `{0}` links `#/profiles/instance`, text `nav-instance-profiles`.
- `model-profile-placement-link` ("Placement in {0}") is retired.
(1.3.1 Info and Relationships: https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships)

**85.5 The model profile's "KV cache" card is "Cache reuse".** On the model profile page only
(`pageCards`, `ModelProfileCards.tsx` 2811-2821), the `kv-cache` card's title is new
`model-profile-cache-reuse-card`: "Cache reuse"; its heading id and anchor stay; the jump list
follows the title (`cardJumps`). The entry page's card keeps "KV cache". Intro value
`model-profile-kv-cache-reuse-intro`: "How much of the last prompt's cache a new request may reuse. The cache's size and types are set with the context in each instance profile that lists this model."

## Part B (85b): Duplicate

**85.6 Where.** Each row of the instance profile's Models table gets a Duplicate button in its
actions cell, before the minus: an icon button (`copy` from `Icon.tsx`) with the class and 40 px box
of the row's minus, id `<row id>-duplicate` (`rowId`, beside `-minus`), accessible name from new
`instance-profile-duplicate-title`: "Duplicate {0}" (`{0}` the model's name, `nameOfModel`), in a
visually hidden span, `aria-expanded` true while its form is open. Not on the entry page: there the
Save bar's unsaved edits would make "what is copied" unclear; 85.3's hint links here instead.
(1.1.1, 4.1.2 Name, Role, Value: https://www.w3.org/WAI/WCAG22/Understanding/name-role-value;
2.5.8 Target Size (Minimum): https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum)

**85.7 The form in place.** Pressing it opens a form row right after its row (the remove confirm's
place: `ConfirmRow`'s position, `colSpan` 3), closing that row's remove confirm if open; only one
duplicate form is open at a time. The form, labelled by its heading:
- heading `h3`: `instance-profile-duplicate-title` with the name;
- text field, label new `instance-profile-duplicate-name`: "Name of the copy", hint new `instance-profile-duplicate-name-hint`: "Clients ask for the copy by this name. Letters, digits, '.', '-' and '_'.", the hint linked by `aria-describedby`;
- prefilled: the source name with any trailing `-<digits>` taken off, then `-2`, or the lowest `-N` (N from 2) no model profile name in the names store holds, compared without letter case (`Qwen3-27B` gives `Qwen3-27B-2`; `Qwen3-27B-2` gives `Qwen3-27B-3` when `-2` is taken). With the names store unread, `-2`;
- note, new `instance-profile-duplicate-note`: "The copy is a new model profile with {0}'s settings, listed here with this entry's context, GPUs, layers, batch and cache. From then on the two are separate: a change to {0} does not reach the copy." (`{0}` the name);
- buttons: primary new `instance-profile-duplicate-button`: "Duplicate", then `create-cancel`;
- a `role="status"` line and the form's alert place, as the add form has.
On open the focus goes to the name field, its text selected. Cancel closes the form and returns the
focus to the row's Duplicate button. (2.4.3 Focus Order: https://www.w3.org/WAI/WCAG22/Understanding/focus-order;
3.3.2 Labels or Instructions: https://www.w3.org/WAI/WCAG22/Understanding/labels-or-instructions)

**85.8 The two writes.** Duplicate with a name empty after trimming sends nothing: `field-error-required`
under the field, `aria-invalid`, focus on it. Otherwise, the status says new
`instance-profile-duplicating`: "Duplicating…", every row's Duplicate and minus and the add are
`aria-disabled` (the page's `busy`), and in order:
1. `POST /api/profiles/model` `{"name": <trimmed>, "from": <source model id>}`;
2. on 201 with an id, `POST /api/profiles/instance/{p}/models` `{"model": <new id>, "fromProfile": <p>, "fromModel": <source model id>}`;
3. on 201, the names store is read (a failed read still goes on), then the page goes to
   `instanceProfileModelHref(p, <new id>)`.
A second press while sending sends nothing.

**85.9 Step 1 refused: nothing was made.** The form stays open with the name kept:
- 409 `model-profile-name-taken` / 422 `invalid-model-profile-id` (`field` `name`): the create's words (`api-model-profile-name-taken`, `api-invalid-model-profile-id`, args from the reply) under the name field, `aria-invalid`, focus on it (3.3.1 Error Identification: https://www.w3.org/WAI/WCAG22/Understanding/error-identification).
- 422 `no-model-profile-named` (`field` `from`): the source was deleted elsewhere: `api-no-model-profile-named` in the form's alert; the page reads again.
- 401 `session-required`: `session-ended-retry` with the sign-in link; after signing in the focus returns to Duplicate. 403 `session-not-administrator`: `session-revoked`.
- 503, 504, or a 201 with no id: new `instance-profile-duplicate-unknown`: "The manager did not answer in time, so the copy may or may not have been made, and nothing was added here. {0} shows it if it was." `{0}` links `#/profiles/model`, text `nav-model-profiles`.
- anything else: `api-other` with the key, or `request-failed` with no reply, as the add does.

**85.10 Step 2 refused: the copy exists, unlisted.** Nothing is rolled back. The form closes; the
section's alert (`p role="alert"`, the add's place) says new `instance-profile-duplicate-unlisted`:
"The copy {0} was made, but adding it here failed. {1} If it is not in the list below, add it here with + or delete it on its page."
`{0}` a link to the copy's model profile page, text the name sent; `{1}` the reason:
- 404 `no-instance-profile-named`: `api-no-instance-profile-named`;
- 422 `no-instance-profile-model`: `api-no-instance-profile-model` with the source's name;
- 422 `no-model-profile-named`: `api-no-model-profile-named`;
- 409 `instance-profile-model-listed`: `api-instance-profile-model-listed` with the copy's name;
- 401: `session-ended-retry`, and the alert carries the sign-in link; 403: `session-revoked`;
- 503, 504: new `instance-profile-duplicate-add-unknown`: "The manager did not answer in time.";
- anything else: `api-other` / `request-failed`.
The focus goes to the alert's link to the copy; the page and the names store read again.

**85.11 Arrival.** The entry page reached from a duplicate shows, once, a `role="status"` line
after 85.3's paragraph, new `instance-profile-duplicated`: "{0} is a copy of {1} with the same settings. Change them here; {1} stays as it is. Instances running this instance profile serve {0} from their next restart."
(names). The line is mounted empty and filled once the page has rendered, so it is announced
(4.1.3 Status Messages: https://www.w3.org/WAI/WCAG22/Understanding/status-messages). A reload, Back
or any other arrival shows no line. The hand-over between the two pages is in memory only (no
storage, no hash parameter). The focus follows the page's usual arrival.

**85.12 320 px.** Markup, tab order and the wide layout do not change: the Duplicate and the minus stay
in the actions cell, one line, `--space-2` apart (the cell is nowrap). The fix is CSS only, in a
`@media (max-width: 479px)` block: `.instance-profile-models td:first-child, .instance-profile-models
th:first-child { overflow-wrap: anywhere; }` (the table's base rule is `normal`, so a long model name
is an unbreakable min-content word that the 40 px button pushes past the box; `anywhere` counts break
points in min-content, so the column shrinks by the whole overflow, more than the 41 px Firefox
lacks; CSS Text 3 `overflow-wrap: anywhere`). A name then breaks at any letter at 320 px only; no
button shrinks (2.5.8 Target Size keeps 40x40). The form row's field takes the row's width; its buttons
wrap under it. Check: UX R5 at 320 in Chromium and Firefox (table not wider than its box). The R7
probe `instanceProfileModelsNarrow` skips the Models table's first column below 480 px, since this
rule lets those names break anywhere; every other column keeps R7's no-mid-word rule.
(1.4.10 Reflow: https://www.w3.org/WAI/WCAG22/Understanding/reflow;
2.4.11 Focus Not Obscured (Minimum): https://www.w3.org/WAI/WCAG22/Understanding/focus-not-obscured-minimum)

**85.13 UX check states** (`fe/ux/check.js`; the stub on `coder`, which lists three entries):
- `instance-profile-duplicate-form`: `session=admin`, `#/profiles/instance/coder`; click `#model-Qwen3-27B-duplicate`, then the form; wait the note's text (`S['instance-profile-duplicate-note']?.replace(...)`).
- `instance-profile-duplicate-unlisted`: the same, then press the form's primary. The stub's model create draws a hash id it does not list, so its add answers 422 `no-model-profile-named`: wait the alert's lead (the text before `{0}`).
- `instance-profile-duplicate-done`: new stub value `dup=ok`, under which the model create with `from` lists the drawn id (in `MODEL_PROFILES` and the names) and the entry read answers it as the source entry; every `/__set` carrying `dup` forgets them. Wait the arrival status on the new entry page.
- `model-profile-placement-links`: new stub value `used=2` (`usedBy` `["default", "coder"]`); on the model profile page expect both entry links in `p.intro`.
- `model-profile-placement-none`: the default `used=0`; expect `p.intro a[href="#/profiles/instance"]`.
- The state at `check.js` 2189 keeps matching (the note's first sentence); `instance-profile-entry` gains an expect on `#instance-profile-entry-split a`.

## Out of scope

The Placement column's summary (ctx, GPUs) and a "Common" card first on the entry page (the
review's design B); copying settings into an existing entry; a duplicate on the entry page; a
Restart offer at arrival (the entry's Save offers it after a change); any bff or manager change.
