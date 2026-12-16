# Brief 89: the instance profile list counts Shadows (PLAN.md step 31 follow-up)

Criteria are numbered **89.n**; test names cite them so (`89.2`). No em-dashes anywhere.

User report (2026-12-16): the list of instance profiles should show how many configurations a profile
has, not how many models it uses; after cloning a configuration the profile still says "1 model".

## 0. What exists

- `fe/src/InstanceProfiles.tsx`: `modelWords(p.models.length)` feeds the "Model profiles" column
  (`instance-profiles-column-models`) and the muted line under the name at 320 px
  ("<server> · <count>"). Strings: `instance-profiles-models-count` "{0} models",
  `-count-one` "1 model", `instance-profiles-models-none` "None".
- `GET /api/profiles/instance` rows: `models` is the profile's distinct ORIGINAL model ids
  (`crates/bff/src/instance_pool.rs` `originals_of`), so two Shadows of one model count 1. That is
  right for the search (the page matches originals) and the copy form's candidates, and stays.
- The profile's own page lists one row per entry (a Shadow, brief 88): what a client can select. The
  list's number should be the number of those rows.

## Decision (the designer's)

Count **Shadows**, the entries of the profile, with the word brief 88 already teaches ("Shadow of {0}",
"Add another Shadow"): the list then agrees with the page it opens. "Configurations" is the user's
own word in the report, but nowhere in the UI; adding a third name for one thing would be worse than
reusing "Shadow". The column header changes with the count, since "Model profiles" would now be
false: it becomes **Shadows**. Reconsider only if the user prefers another word (question below).

## Criteria

**89.1 The wire.** `GET /api/profiles/instance` rows gain `shadowCount`: a non-negative integer, the
number of entries in the profile's section, each counted once (two Shadows of one model count 2; an
entry with no `same-as` counts 1). `models` is unchanged. The bff counts the entries it already reads
in `originals_of`'s loop (no extra manager call). A reply with no `shadowCount` (an older bff) is read
by the page as `models.length`, so the page never shows NaN. Contract: the row of
`GET /api/profiles/instance` in `fe/briefs/api-contract.md` (line ~1040) becomes
`{"rows": [{id, server, models: [<model id>…], shadowCount: <n>, usedBy: [<instance id>…]}]}`, with
the note "`shadowCount` is the number of entries (Shadows) of the profile; `models` names each ORIGINAL
once". The `GET /api/profiles/instance` line of the route table (~111) needs no change. Mirror it in
`fe/src/test/bff.ts` and the UX stub's rows (`fe/ux/stub.py` ~690: `default` 1, `coder` 4, `office` 0;
`coder` holds `Qwen3-27B` twice, so its `models` stays 3).

**89.2 Words.** One function (today's `modelWords`, renamed `shadowWords`) feeds both places, from
`shadowCount`:
0 -> `instance-profiles-models-none` "None" (key unchanged);
1 -> `instance-profiles-shadows-count-one` "1 Shadow";
n -> `instance-profiles-shadows-count` "{0} Shadows".
The keys `instance-profiles-models-count` and `instance-profiles-models-count-one` are retired (no key
left unused, `strings.test.ts`).

**89.3 The column.** `instance-profiles-column-models` keeps its key and its place and its text
becomes "Shadows" (a value change). Its cells show the 89.2 words, "None" muted as today. The
column's width and its hiding below 480 px are unchanged. (1.3.1 Info and Relationships:
https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships)

**89.4 320 px.** The name cell's muted line keeps its form, "<server> · <89.2 words>", from the same
function, so a row read at 320 px says what the row says at 1280 px; no new wrap rule (the line wraps
as today, 1.4.10 Reflow: https://www.w3.org/WAI/WCAG22/Understanding/reflow).

**89.5 What does not change.** The search still matches the originals' names (`models`); the copy
form's candidates, the sort, the used-by column, the row's actions and the page's heading are untouched.
No new column, no tooltip, no link on the count.

**89.6 Tests.** Vitest: a row `models: ["a"], shadowCount: 2` shows "2 Shadows" in the column and in the
muted line; `shadowCount: 1` shows "1 Shadow"; `0` shows "None"; a row without `shadowCount` and
`models: ["a","b"]` shows "2 Shadows"; the header reads "Shadows"; a search for the original's name
still finds the row. Rust (`pai-bff`): a profile with two entries of one model answers `models` of
length 1 and `shadowCount` 2.

**89.7 UX check.** No new state. The existing `instance-profiles` list states (1280 and 320, themes,
three engines) stay; if one waits on the old words ("N models" or the header "Model profiles"), it
waits on the new ones, built from `S['instance-profiles-shadows-count']?.replace(...)`. Add to the
list state at 320 px one expectation: the muted line of the `coder` row contains "4 Shadows" (the
stub's counts, 89.1), so a regression to originals (3) fails.

## Strings

| Key | English |
| --- | --- |
| `instance-profiles-shadows-count-one` | 1 Shadow |
| `instance-profiles-shadows-count` | {0} Shadows |

Changed value (key stays): `instance-profiles-column-models` "Shadows". Retired:
`instance-profiles-models-count`, `instance-profiles-models-count-one`. Unchanged:
`instance-profiles-models-none`.

## Out of scope

Naming the Shadows in the list; a count on the model profile list (brief 88.25); renaming the key
`instance-profiles-column-models`; any manager change.

## Question for the user

Is "Shadows" the word you want in the list, or "configurations"? The pages already say "Shadow", so the
brief reuses it; switching is two string values.
