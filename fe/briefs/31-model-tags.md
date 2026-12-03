# Brief 31: tags on model profiles (MT3)

`PLAN.md` step 10 item 6; `ARCHITECTURE.md` "Tags on model profiles", (5), (7) MT3 and (9). The server
is built (MT1, MT2). Web UI only. `pai` has no tags command, on purpose ((4) there). Criteria are cited
`31 A.n` and `31 B.n`.

## 0. What exists

- Server: rows and the document carry `tags`; `PUT /api/profiles/model/{id}/tags`
  ([api-contract.md](api-contract.md)). It writes no pool file: the form's revision stays valid, no
  restart, no `notConverged`.
- One editable tag field: `TagsField` in `InstancePage.tsx` (brief 15: chips, +, the pill with its
  combobox, one write at a time saved at once). The server profile page has none, and gets none here.
- Suggestions: `readInstanceTagSuggestions` (`Instances.tsx`), instances and server profiles.
- The Models list's text filter (`matches`, `ModelProfiles.tsx`), kept by the shell for the tab's life.

## 1. Decisions (preferences)

1. **The field is moved, not copied**: `TagsField` goes to `TagsField.tsx`, with its words, its write
   and its suggestions as props. Brief 15's behaviour holds on both pages.
2. **The Tags card is first, before Assets, and open by default.** It says what the profile is for and
   is no part of the form the Save bar saves; the field's About says each change is saved at once.
3. **The filter is the existing field**, which now also matches tags: typing a tag seen on a row finds
   it. No second control. The match is a substring, as for the names: `coding` also finds `coding-fast`.
   An exact tag select is a later addition if the list grows.
4. **On the list, tags are muted text under the name**, joined by `, ` as on the Server profiles list at
   narrow widths, at every width: no fifth column, and no chip, whose pill the table's scroll box would
   clip.

## 2. Texts

| Key | English |
|---|---|
| `model-profile-tags` | `Tags` |
| `model-profile-tags-own` | `Model profile tags` |
| `model-profile-tags-hint` | `Labels you give this model profile to tell it apart and to find it in the list; they change nothing in how it runs. Add one with the + button, using a-z, 0-9 and -; each change is saved at once, without Save changes.` |
| `model-profile-tag-shown` | `{0} is already a tag of this model profile.` |
| `model-profiles-tags` | `Tags:` (visually hidden) |
| `model-profiles-filter-hint` (changed) | `Name, tag, model file or instance profile; case does not matter.` |

Reused as they are: `instance-tags-saving`, `instance-tag-add`, `-new`, `-confirm`, `-cancel`,
`-remove`, `-suggestions`, `-added`, `-removed`; `api-server-bad-tags`, `model-profile-gone`,
`write-timeout`, `session-*`, `request-failed`, `api-*`. The hint says nothing of routing: the router
is not built (its slice changes the hint).

## 3. Slice A: the field and the page

Files: new `TagsField.tsx`; `InstancePage.tsx`, `Instances.tsx` (`writeTags`), `ModelProfilePage.tsx`,
`App.tsx` (the instances answer, as a prop), `en_US.json`, `test/bff.ts` (`tags` on row and document,
the PUT), `ux/stub.py`, `ux/check.js`.

1. **31 A.1** The instance page's tags field behaves as before: its tests pass unchanged but for 31 A.8
   and 31 B.4.
2. **31 A.2** The model profile page has a collapsible card `Tags` (`Card`, id `tags`, 23 K.1), first
   card after Expand all and Collapse all, before Assets. Open with nothing stored; `tags` is the first
   id of `pai-cards:model-profile`, so a stored list without it leaves it open. Both buttons move it.
3. **31 A.3** The jump list starts with `Tags`, which opens the card and focuses its `h3`.
4. **31 A.4** The card holds the field: label `model-profile-tags-own` with its About, a group of that
   name with one removable chip per `doc.tags` in order, then +. No `From the server profile` row. With
   no tags: the + alone. A `tags` missing or not a list of strings reads as none.
   ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships))
5. **31 A.5** Adding and removing send `PUT /api/profiles/model/<id, encoded>/tags` with the whole list,
   at once; chip, busy state, status line and focus as brief 15 C1.4 to C1.8
   ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages),
   [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). 204: nothing else is sent, the form's edits,
   its revision and the Save bar do not change, and no restart is offered.
6. **31 A.6** A tag already on the profile, in any case, is the box's error `model-profile-tag-shown`
   with no request, also for a tag added since the read; one removed since the read can be added
   ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)).
7. **31 A.7** 422 `server-bad-tags`: the box's error, focus in the box, its text kept. 404
   `no-model-profile-named`: alert `model-profile-gone`. 503: `api-client-unavailable`. 502, 400 and a
   failed request: `request-failed`. 422 with an unknown key: `api-other`. Each puts the chips back.
8. **31 A.8** 504 `client-timeout`: alert `write-timeout`, and the tags are read again (here the
   document, of which only `tags` is taken; on the instance page the list). When that read answers, the
   chips show its tags; failed, the list from before the write. A removed chip still there gets the
   focus on its x, else the + does. Both pages (the instance page re-reads today and keeps its old chips).
9. **31 A.9** 401 and 403 `session-not-administrator`: the alert and Sign in, the page's dialog, focus
   back on Sign in or what replaced it as brief 15 C1.10; same user keeps form and box, another user's
   sign-in reads the page again.
10. **31 A.10** A tag typed and not added makes the page dirty (leaving asks, `beforeunload`), with or
    without form edits: cleaning one keeps it dirty for the other, both orders. The Save bar counts the
    form alone: Discard and Save changes stay inactive and neither touches the box.
11. **31 A.11** Enter in the box adds the tag and never saves the form. Tab order: card toggle, About,
    each x, +, then Assets ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard)). Targets: the chips'
    24 px x and the 32 px + ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
12. **31 A.12** UX: the stub's existing key `tags` also sets `tags` of the model profile document and of
    the rows: `few` (the default) `["coding", "fast"]` on the document and its row `Qwen3-27B`, `[]` on
    the others; `long` the 8 tags of 32 characters (`LONG_OWN`). No new stub key. `check.js` gains
    `model-profile-tags` (`tags=long`: 8 `li.chip`, the first hovered as in `instance-tags-long`) and
    `model-profile-tags-pill` (`tags=long`, `.tag-add` opens `.tag-new input`).
    ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.13](https://www.w3.org/TR/WCAG22/#content-on-hover-or-focus))

## 4. Slice B: the list, the filter, the suggestions

Files: `ModelProfiles.tsx`, `TagsField.tsx`, `Instances.tsx` (the suggestions), `index.css`,
`en_US.json`, `Reflow.test.ts` (R1.8's class list), `ux/check.js`.

1. **31 B.1** A row with tags has, in its name cell after the name and the engine line, a
   `span.profile-tags`: the hidden `Tags: ` then the tags joined by `, `. A row without has none. The
   link's and the delete's names do not change. A missing or malformed `tags` reads as none; a list
   holding such a row still loads.
2. **31 B.2** CSS: `.profile-tags` is `display: block`, `color: var(--muted)`,
   `font-size: var(--fs-sm)`, `overflow-wrap: anywhere`, at every width (not inside the 480 px rule that
   hides `.muted`). The four columns stay.
3. **31 B.3** The filter also lets a row through when one tag contains the text, in any case: `CODING`
   shows a row tagged `coding` whose name, model and instance profiles do not hold it. A text spanning
   two tags (`coding, fast`) matches none. Count, clear, sort and the kept text are unchanged; the hint
   is the new text.
4. **31 B.4** On both pages the pill suggests the union of the tags of the instances (`tags` and
   `instanceTags`), the server profiles and the model profiles, each once, without those shown, sorted
   and capped at 8 as today. Opening the pill reads `GET /api/profiles/server` and
   `GET /api/profiles/model`, once each; the instances come from the instance page's latest list, and
   on the model page from one `GET /api/instances` read at the opening.
5. **31 B.5** A suggestion read that fails, or answers no list, brings nothing and says nothing; the
   others still suggest (the two reads do not wait for each other).
6. **31 B.6** `check.js` gains `model-profiles-tags` (`tags=long`, expects `.profile-tags`) at every
   width and text size; `model-profiles-narrow` keeps its probe
   ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text), 1.4.10).

## 5. Overlaps and order

- **Brief 30 (uncommitted)** edits `InstancePage.tsx`, `ModelProfilePage.tsx`, `Instances.tsx`, `App.tsx`,
  `en_US.json`, `test/bff.ts`, `stub.py`, `check.js`: A starts after its commit. A.10 uses the parts
  pattern of 30 N1.8. A tags write answers no rows, so `NotConvergedRows` is untouched.
- **17 U17e E2** edits `ModelProfilePage.tsx`, `ModelProfileCards.tsx` and `check.js`: one after the
  other. Tags are saved at once: the chips and the box take no `changed` mark, and the closed Tags card
  never shows a count. `Assets 1 changed` is unaffected.
- **17 U17d** (`ScrollKeep.ts`, `App.tsx`): no shared behaviour.
- Tests that change: those listing the model page's jump list, cards or stored ids in order
  (`CollapsibleCards1`, `ModelProfilePageIP5`, `HearthAssets`, `HearthJump*` if it lists them), those
  counting the reads at the pill's opening (`InstanceTagSuggest`), and `ModelProfiles*` that quote the hint.

## 6. Out of scope

Tags on a create or copy (a copy starts with none), a tag editor on the server profile page, tags on
the instance profile pages and their pickers, routing by tag and the client list (item 14), macOS, sorting by
tag, an exact tag select, chips as links.
