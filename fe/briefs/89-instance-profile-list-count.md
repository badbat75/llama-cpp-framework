# Brief 89: the instance profile list counts configurations (PLAN.md step 31 follow-up)

Criteria are numbered **89.n**; test names cite them so (`89.2`). No em-dashes anywhere.

User report (2026-12-16): the list of instance profiles should show how many configurations a profile
has, not how many models it uses; after cloning a configuration the profile still says "1 model".

## 0. What exists

- `fe/src/InstanceProfiles.tsx`: `modelWords(p.models.length)` feeds the "Model profiles" column
  (`instance-profiles-column-models`) and the muted line under the name at 320 px
  ("<server> · <count>"). Strings: `instance-profiles-models-count` "{0} models",
  `-count-one` "1 model", `instance-profiles-models-none` "None".
- `GET /api/profiles/instance` rows: `models` is the profile's distinct ORIGINAL model ids
  (`crates/bff/src/instance_pool.rs` `entries_of`, formerly `originals_of`), so two Shadows of one model count 1. That is
  right for the copy form's candidates (the list page has no search), and stays.
- The profile's own page lists one row per entry (a Shadow, brief 88): what a client can select. The
  list's number should be the number of those rows.

## Decision (the user, 2026-12-16; built so)

Count the profile's entries, the rows its own page lists, and call them **configurations**, the user's
own word in the report (first drafted as "Shadow"; the user chose "configuration", and brief 90.14 carries
the word to every other page). The column header changes with the count, since "Model profiles" would
now be false: it is **Configurations**. The code and `ARCHITECTURE.md` keep the term Shadow and the field
`shadowCount`.

## Criteria

**89.1 The wire.** `GET /api/profiles/instance` rows gain `shadowCount`: a non-negative integer, the
number of entries in the profile's section, each counted once (two Shadows of one model count 2; an
entry with no `same-as` counts 1). `models` is unchanged. The bff counts the entries it already reads
in `entries_of`'s loop (no extra manager call). A reply with no `shadowCount` (an older bff) is read
by the page as `models.length`, so the page never shows NaN. Contract: the row of
`GET /api/profiles/instance` in `fe/briefs/api-contract.md` (line ~1040) becomes
`{"rows": [{id, server, models: [<model id>…], shadowCount: <n>, usedBy: [<instance id>…]}]}`, with
the note "`shadowCount` is the number of entries (Shadows) of the profile; `models` names each ORIGINAL
once". The `GET /api/profiles/instance` line of the route table (~111) needs no change. Mirror it in
`fe/src/test/bff.ts` and the UX stub's rows (`fe/ux/stub.py` ~690: `default` 2 (its model and its Shadow), `coder` 4, `office` 0;
`coder` holds `Qwen3-27B` twice, so its `models` stays 3).

**89.2 Words.** One function (today's `modelWords`, renamed `shadowWords`) feeds both places, from
`shadowCount`:
0 -> `instance-profiles-models-none` "None" (key unchanged);
1 -> `instance-profiles-configurations-count-one` "1 configuration";
n -> `instance-profiles-configurations-count` "{0} configurations".
The keys `instance-profiles-models-count` and `instance-profiles-models-count-one` are retired (no key
left unused, `strings.test.ts`).

**89.3 The column.** `instance-profiles-column-models` keeps its key and its place and its text
becomes "Configurations" (a value change). Its cells show the 89.2 words, "None" muted as today. The
column's width and its hiding below 480 px are unchanged. (1.3.1 Info and Relationships:
https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships)

**89.4 320 px.** The name cell's muted part (`.muted`, shown below 480 px only) holds two lines from the
same words as the column: the server profile link, then the count on its own line, from `shadowWords`
(89.2), with no " · ". Markup: inside the `span.muted`, after the server link, a
`span.instance-profile-count` that is `display: block` and `overflow-wrap: normal` (rule placed in the
narrow block and written to win over the base rule, which hides `td:first-child .muted`: the `tbody`
prefix, as the rule above it does). The server link keeps the base break (a long id still wraps inside
the column). Why: the name cell's content box is 93 px at 320 px and "configurations" is 104 px, so under
the base `overflow-wrap: anywhere` it broke "configuratio / ns" (R3 failed on this slice, 2026-12-16);
stacking alone does not help, `normal` is what keeps the word whole. Measured by injection
(`build/ux-review/89/inject.js`, Chromium, 320 px, 100 %): the cell grows to 104 px of content, the count
line is 104 px wide (106 in Firefox and WebKit) and reads "2" then "configurations" (2 lines, each word
whole), no sideways page scroll; but the table is then WIDER than its scroll box (288 px in 286 px in
Chromium, 290 in 286 in Firefox and WebKit), which the UX check's R5 fails, where at HEAD it was 286 in 286
in all three engines. **The fix (89.4a)**: in the narrow block, with the `tbody` prefix like the rules above,
`.instance-profiles tbody td:first-child { padding-inline-end: 8px }` (the name cell's end padding, 12 px
by default, becomes 8 px). Measured by injection at 320 px and 100 % text (`build/ux-review/89/`, the
scratchpad `eng89.js`): 8 px gives table 286 in box 286 in Chromium, Firefox and WebKit, the count word
whole (104 / 106 / 106 px); 10 px is NOT enough (Chromium 286, Firefox and WebKit 288 in 286). At 200 %
text the table scrolls inside its own box with or without the change (old layout 411 / 410 / 410 px, new
505 to 508 px, in a 286 px box), the page never (scrollWidth 320), and R5 is read at 100 % only. Do NOT add `white-space: nowrap`:
measured, the table grows to 303 px and scrolls sideways. At 200 % text the table (545 px) scrolls
inside its own `.table-scroll` box, the page does not (scrollWidth 320), as the other lists do. The
muted part stays out of the column's 480 px rule (hidden above 480 px as today). A profile with no
server (the line is absent today) shows no count at 320 px, unchanged. Screen readers: the cell reads
the name link, the server link, then "2 configurations" as plain text, one run, no separator to
announce; "None" for 0. (1.4.10 Reflow: https://www.w3.org/WAI/WCAG22/Understanding/reflow; 1.3.1:
https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships)

**89.5 What does not change.** The copy form's candidates (from `models`), the sort, the used-by column, the row's actions and the page's heading are untouched.
No new column, no tooltip, no link on the count.

**89.6 Tests.** Vitest: a row `models: ["a"], shadowCount: 2` shows "2 configurations" in the column and
in the muted line; `shadowCount: 1` shows "1 configuration"; `0` shows "None"; a row without `shadowCount`
and `models: ["a","b"]` shows "2 configurations"; the header reads "Configurations". (The first draft also
asked that a search for the original's name still find the row: dropped, the instance profile list page
has no search, so there is nothing to test; the search the draft meant belongs to another page.) Rust (`pai-bff`): a profile with two entries of one model answers `models` of
length 1 and `shadowCount` 2.

**89.7 UX check.** No new state. The existing `instance-profiles` list states (1280 and 320, themes,
three engines) stay; if one waits on the old words ("N models" or the header "Model profiles"), it
waits on the new ones, built from `S['instance-profiles-configurations-count']?.replace(...)`. The
320 px count is checked in the width probe `instanceListNarrow` (`fe/ux/check.js` ~5378, registered as
`instance-profiles-narrow`), not in the state: the muted line of the `coder` row contains
"4 configurations" (the stub's counts, 89.1), so a regression to originals (3) fails. The probe's R3 rule (no cell breaks inside a word) and its R5 rule (table scrollWidth no wider than
its scroll box's clientWidth) must both pass at 320 px, light and dark, in Chromium, Firefox and WebKit
(R5 fails without 89.4a, 6 states of 12 in the 2026-12-16 recheck); R3 stays the
pin of 89.4: the state `instance-profiles` at 320 px, light and dark, must pass with no break inside
"configurations", and the probe reads the count from `.instance-profile-count`, not from the whole line.
It fails today (2 lines, R3). The line is hidden above 480 px, which is why the probe reads it at its
own width and the state does not. Vitest adds: the muted part holds the server link and a
`.instance-profile-count` with the 89.2 words, and no " · ".

## Strings

| Key | English |
| --- | --- |
| `instance-profiles-configurations-count-one` | 1 configuration |
| `instance-profiles-configurations-count` | {0} configurations |

Changed value (key stays): `instance-profiles-column-models` "Configurations". Retired:
`instance-profiles-models-count`, `instance-profiles-models-count-one`. Unchanged:
`instance-profiles-models-none`.

## Out of scope

Naming the configurations in the list; a count on the model profile list (brief 88.25); renaming the key
`instance-profiles-column-models`; any manager change.
