# Brief 105: the Strata follow-ups (PLAN.md step 13c and step 26 point 2; user 2026-12-17: close every Strata item)

Criteria **105.n**. Six small, independent defects; each can be one coder pass. No em-dashes. Edit no code here.
Corrected 2026-12-17 (coordinator): 105.12 to 105.14 show the manager's names as sent; 105.16 and 105.17 are dropped.
Reads: 98c (the Strata model profile), 98d (the configuration), 99 and 99b (the prepare and its done row), 48.31
(the delete's shared-file refusal). Which criteria need the bff or the manager is said in section 7.

## 1. The Configurations table's Placement column for a Strata row (105.1 to 105.3)

Today `placementCell` (`InstanceProfilePage.tsx` ~355) reads only llama.cpp's keys (`ctx-size`, `device`,
`tensor-split`), so a Strata entry (`gpu`, `max-context`, `layer-split`, `replicas`, `kv`, ...) shows "llama.cpp's
defaults" when it has none, and "N settings" when it has some. The page knows the profile's engine
(`engine === STRATA`, ~577), so the cell takes it.

- **105.1** For a Strata profile an entry with no keys reads, muted, `instance-profile-placement-default-strata`:
  "Strata's choice". (The llama.cpp text is never shown on a Strata profile's page, in the table nor at the
  `instance-profile-models-source-defaults` line, ~167: that one reads `instance-profile-models-source-defaults-strata`,
  "Strata's defaults".) A llama.cpp profile keeps its words (existing tests unchanged).
- **105.2** A Strata entry with keys shows the same parts in the same order and with the same separators as 86.6 to
  86.9 and 87.7: the context from `max-context` (`instance-profile-placement-ctx`, "ctx {0}", the value as typed),
  then the cards from `gpu` (a comma list of card numbers, shown as `GPU 0, 1`: key `instance-profile-placement-gpu`,
  "GPU {0}", with the list joined by ", "), then "{n} more" for the other keys set (`instance-profile-placement-more`).
  The PLACED keys for Strata are `max-context` and `gpu`. When neither is set the count words apply
  (`instance-profile-placement-count`, "N settings"), as for llama.cpp.
- **105.3** Why the change is small: `gpu` absent means the engine's choice (98d table, "Absent"); the cell says that
  only when the entry has no key at all, so a row with `kv` set and no `gpu` reads "1 setting", not a claim about GPUs.
  UX check: one state, a Strata profile with two entries, one empty and one with `gpu` and `max-context` (the stub's
  Strata profile with its two entries; if it has only keys on both, add the empty one to the stub), reading the table
  cells' text at 1280 and 320 px, no sideways scroll.

## 2. The Strata model profile's summary line (105.4 to 105.6)

Today `ModelProfilePage.tsx` ~2693 reads `model-profile-summary-no-model` ("Engine Strata, no model file") because a
Strata profile has no `model` key: its model is a `pack` folder or a `native` file (98c). The line says what is set.

- **105.4** For a Strata profile the first line under the h1 is, by the first that applies: `pack` set:
  `model-profile-summary-strata-pack` "Engine {0}, pack {1}" ({1} the last segment of the path, split on `/` and `\`
  as `modelFileName` does); else `native` set: `model-profile-summary-strata-native` "Engine {0}, model file {1}"
  ({1} the file's base name); else `model-profile-summary-strata-none` "Engine {0}: set a pack folder or a native
  model file to serve it" (muted is not used: it is plain text like the others). `{0}` is `engineName(doc.engine)`.
- **105.5** It stays a plain paragraph, none of the page's live regions, as H11a.1 says; it follows the saved values
  (it does not change while the user types, as the llama.cpp line).
- **105.6** The llama.cpp line and its keys are unchanged. An existing test pins the Strata wording
  (`HearthAssets.test.tsx` 256, 264 name `model-profile-summary-no-model` with ENGINE): the tester keeps those for
  llama.cpp and adds three for Strata.

"Whether it can start" is deliberately not said: the page cannot know the engine's checks, and a sentence that
promises it would be wrong after a rename of the pack on disk. The line says what is set; the Save refusals
(`strata-model-key-missing`) say what is wrong.

## 3. The prepare's done row names, not ids (105.7, 105.8)

`PrepareDone.tsx` shows `shadow.profile` (an instance profile's hex id) and `shadow.model` (a model profile's hex id)
in "Added to {0} as {1}." The user sees names everywhere else (AGENTS.md "Ids and names").

- **105.7** The sentence uses `useNames().nameOf('instance', shadow.profile)` and `nameOf('model', shadow.model)`, the
  id when there is no name (the rule everywhere): the link text is the configuration's name, the text before it the
  instance profile's name. The link target is unchanged (`instanceProfileModelHref(profile, model)`, ids).
- **105.8** While the names are not read yet (`nameOf` null because the store is loading) the row shows the id, and
  shows the name when it arrives, with no announcement and no focus change. The "Open {0}" link already uses `row.name`.

## 4. A discard on the Strata model page says it (105.9 to 105.11)

On the model page the panel gets `onStatus={() => {}}` (`ModelProfilePage.tsx` ~2706), so the 204 of a Discard
(`DownloadPanel.tsx` `discardJob`, ~570) calls `focusHeading()` and says nothing. A screen reader user hears the
heading and no cause. A status line is wanted (4.1.3 Status Messages, w3.org/TR/WCAG22/#status-messages): the focus
move alone does not announce that something was removed.

- **105.9** The model page has its status paragraph (`role="status"`, the page's one, the `save-status` pattern of
  ~434 and ~3286) under the summary line; `onStatus` writes the discard words into it: `prepare-discarded`
  "The partial files of {0} were discarded." (existing key). Focus still goes to the heading (existing 48.16).
- **105.10** The line is empty at load and after a later start of a prepare (the panel's start count), is not
  shown while empty (no blank gap), and is the same paragraph the Save's own words use when the page already has one:
  never two `role="status"` regions on the page.
- **105.11** The same wiring for the Strata Add form's panel is out of scope if it already passes a real `onStatus`.
  UX check: the existing prepare-row Discard state on the model page ends with the sentence visible and in
  the live region, at 1280 and 320 px.

## 5. The delete's shared-file refusal names the other profiles (105.12 to 105.14; step 26 point 2)

The manager's `model-profile-file-shared` args are now `[path, profiles]` (`remove_files.rs` ~254): `profiles` is one
string, the ids of the other profiles that link the file, sorted and joined by ", ". The alert (`RowDelete.tsx`
~133) uses `args[0]` only, through `api-model-profile-file-shared`.

- **105.12** New key `api-model-profile-file-shared-with`: "{0} is also used by {1}, so nothing was removed. Its box
  is now unavailable: delete again without it." `{0}` the file's base name (`baseName(args[0])`), `{1}` `args[1]`
  shown as is: the manager already sends the other profiles as a user sees them (display name, else id), sorted and
  joined by ", " (`linked_files::users` stores `shown_name`; `shared_others`, commit 11ac3b31), so the fe does no id
  lookup. It is used when `args[1]` is a non-empty string; a reply with one arg (an older manager) keeps
  `api-model-profile-file-shared`, whose text stays.
- **105.13** The rest is unchanged: the alert is the group's, `shared: true` re-reads the confirm's file list and
  disables that file's box (48.31). No new link.
- **105.14** No five-name cut (dropped: the string is one joined text, a cut would split names that contain ", ").
  The text wraps in the alert with no sideways scroll at 320 px (`overflow-wrap: anywhere` on the alert's text if it
  does not already).

## 6. A new Bind or Port before the restart, on a Strata row (105.15)

Fact (PLAN.md 13c): a llama.cpp row shows the address the running server listens on, from the applied record (13f),
and the saved one after a restart offer. Strata's launch writes no applied record, so the Overview row and the
instance page show the NEW address at once while the engine still listens on the old one: a link that does not work.

Decided (coordinator, 2026-12-17): the real fix, through the architect; no interim line.

- **105.15** (manager-only, fixed in commit 7397a1e2: a Strata instance records its launched address for the gateway; no web change in this brief; the original text follows) (needs the manager, then the bff) Strata's start writes the applied record as llama.cpp's does, and
  `GET /api/instances` and `/api/instances/{id}` give a Strata row the same address fields. The web side, once it
  holds: the instance page and the Overview show, for a running Strata instance whose saved address differs from the
  applied one, the applied address as the link and the existing 13f words for a pending address (no new keys), exactly
  as for llama.cpp; the stub gets one Strata row with a saved address different from the applied one, and the UX
  check one state for it.

## 7. What needs which part

| Criterion | Web only | Needs the bff | Needs the manager |
| --- | --- | --- | --- |
| 105.1 to 105.3 | yes | no (the entry's `values` keys are in the reply, 98d) | no |
| 105.4 to 105.6 | yes | no | no |
| 105.7, 105.8 | yes | no | no |
| 105.9 to 105.11 | yes | no | no |
| 105.12 to 105.14 | yes | no (the 409's args pass through) | no (args `[path, profiles as shown]` built) |
| 105.15 | the stub and tests only | the address fields for Strata rows | the applied record at the Strata launch |

## 8. Accessibility and checks

- 4.1.3 (status messages): 105.9. 1.3.1 (info and relationships): 105.4 is a plain paragraph. 1.4.10
  (reflow): 105.2, 105.14 at 320 px, `overflow-wrap: anywhere` on the cell parts. 2.4.3 (focus order): the discard
  keeps the heading. 3.3.1 (error identification): 105.12 names what blocked the delete. No new control, so no new
  target size.
- Out of scope: "Serve this one" (98d section 5), the llama.cpp copy offers (99b), the full-suite flakes of PLAN.md.

## 9. Questions only the user can answer

1. 105.4: is "Engine Strata, pack X" enough, or should the summary also name the shape (`hy4`, `inkling2`)?
   (Default here: no, the shape is a field on the page.)
