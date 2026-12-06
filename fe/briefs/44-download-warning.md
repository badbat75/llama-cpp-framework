# Brief 44: the instance's download warning (slice DW6)

Criteria are numbered **44.n**; test names cite them so (`44.3`). One slice, 10 criteria. Builds on
brief 30 N1 and N3 (the not-applied notice) and on DW5 (the bff's `warning`). Design:
`ARCHITECTURE.md` "A download the instance cannot write", slice 6.

## 0. What exists (main at 528444ba)

- From DW5, `GET /api/instances` items carry `"warning": {"key", "args"} | null`. Today the one key is
  `models-dir-not-writable`, args `[model profile, instance, folder, account]`: the model profile is
  already its name (`model_label`), the instance is an id, the folder a path, the account `private-ai`
  (`crates/manager/src/manager/service.rs` `download_warning`). The manager sets it at its start, after
  every write and in each Start or Restart; it never blocks a Start.
- Linux only in practice: on Windows the probe always answers writable (the design's "Windows").
- `fe/src/unfit.ts`: `reasonOf` (the `{key, args}` parser), `reasonWords` (the `NAMED` table, the
  instance arg shown by name, an unknown key `unfit-other`), `unfitText`.
- Tile (`fe/src/Instances.tsx` 701): an unfit tile has `p.notice` (`triangle-alert`, `unfit-tile`) after
  the engine line, before the facts. The tile is a flex column with `gap: var(--space-2)`.
- Instance page (`fe/src/InstancePage.tsx` 445): an unfit instance has `p.notice` (icon, one `span` with
  `unfitText` and the `unfit-profile-link`) after the state line, before the run buttons.
- `en_US.json` has no `api-models-dir-not-writable` yet: a save DW3 refuses shows today
  `api-other` ("The request was refused (models-dir-not-writable).").

## 1. The design

A **reason** (brief 30) says the latest settings are not applied: the instance runs older ones. A
**warning** says the settings are applied but a model download they ask for will fail: the instance
starts and serves its other model profiles, and that one profile fails to load. They are independent,
so an instance can show both, the reason first (it describes what runs now), the warning second.

Both are the same Notice (`fe/DESIGN.md` 5.2 Notice): bordered, `triangle-alert`, plain text, no role,
no colour of its own. Same look on purpose: both are warnings, never `--danger` (nothing was refused),
and a second icon would be one more shape to learn for a rare state (preference). The words tell them
apart, and the warning's notice has the class `download-warning` so tests and the UX check can.

- **Tile:** one short line, no folder (the tile is a glance; the page says why). The tile's name is the
  link to the page; the notice is no link.
- **Page:** the whole text: the model profile, the folder, the account, what to do. The folder and the
  account are named: the fix is outside the UI (the folder's permissions on the server machine) and an
  administrator cannot act on "a folder". No link: no page of this UI fixes it, and the model
  profile arg is a name, not an id (as brief 30's Out).
- **What the user can do:** give the account write access to the folder, then Start or Restart (the
  manager checks again then, and after any save). The run buttons stay exactly as they are.

Layout at 1280 px: the tile grows by one notice line (two when unfit too); the page header holds the
state line, then the reason notice, then the warning notice, then the run buttons. At 320 px the
tile's line wraps to two lines at most; the page's text wraps in the notice, a long folder path breaking
anywhere (`.notice` already has `overflow-wrap: anywhere`), no sideways scroll
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). Light and dark use the Notice's existing colours
(`--text` on `--surface`, already passing axe in `overview-unfit`).

## 2. Texts

| Key | English |
|---|---|
| `api-models-dir-not-writable` (new) | `Instance {1} cannot download model profile {0}: its account {3} cannot write to the folder {2}. Give {3} write access to {2} on the server machine.` |
| `download-warning-tile` (new) | `A model download will fail` |
| `download-warning-instance` (new) | `A model download of this instance will fail. {0} It is checked again at the next Start or Restart.` |

`api-models-dir-not-writable` reads for both uses (a refused save, a warning), so it says neither
"start again" nor "save again"; the page's sentence adds the when. It differs on purpose from
`cli.toml`'s text, which ends "start the instance again" (the CLI's words are the coder's). No
instance id is shown: `{1}` is the instance's name (`nameOf`), as brief 30.

## 3. Criteria

Files: `fe/src/unfit.ts` (`NAMED` gains the key; a `warningText` beside `unfitText`),
`fe/src/Instances.tsx` (the type, `instanceOf`, `Tile`), `fe/src/InstancePage.tsx`, `en_US.json`,
`strings.test.ts`, `test/bff.ts` if it copies texts; new tests in `DownloadWarning44.test.tsx`.

1. **44.1** The three texts of section 2 are in `en_US.json`, exactly.
2. **44.2** An item's `warning` is parsed by `reasonOf`: an object with a string `key` and an `args`
   array of strings is a warning; `null`, absent or any other shape is none.
3. **44.3** Overview: a tile with a warning has a `p.notice.download-warning` with the `triangle-alert`
   icon and `download-warning-tile`, after the engine line (and after the unfit notice when there is
   one) and before the facts. It is no link and has no `role`. A tile without a warning has none.
4. **44.4** Instance page: an instance with a warning has, after the state line (and after the unfit
   notice when there is one) and before the run buttons, a `p.notice.download-warning`: the icon, then
   one `span` reading `download-warning-instance` filled with `api-models-dir-not-writable`, its
   instance arg replaced by the instance's name. The folder and `private-ai` appear as given; no
   instance id anywhere in the page's text. No link inside it.
5. **44.5** A warning with another key, or with fewer than 4 args, fills `{0}` with `unfit-other`
   and the key (the `reasonWords` rule). The tile's text is the same whatever the key.
6. **44.6** Both: an instance with `converged: false` and a warning shows two notices, the unfit one
   first, each with its own words; on the page the unfit one keeps its `unfit-profile-link`. On the
   tile the two are `--space-2` apart, box to box (the tile's gap, so a `.notice` in a tile has no
   margin of its own: the global `p` margin-bottom `--space-3` adds to the gap); on the page they are
   `--space-3` apart, the header's own rhythm (state line, notices, run buttons all `--space-3`;
   amended in the DW6 review, measured).
7. **44.7** The warning follows the page's polled read and the Overview's reads: on the page it
   appears and goes with the poll; the Overview does not poll (1c.41), so a tile shows the warning
   of the read made when the Overview opens (or after a write settles), not on a timer. Either way
   with no live region, no focus move and no announcement (a poll is not a user's action,
   [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The icon is decorative; the words carry
   the meaning, not colour ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
8. **44.8** The warning changes no control: a stopped instance with a warning has Start enabled on the
   tile and on the page, and Start sends its request as without one. The Tab order is unchanged (the
   notice holds no focusable element). A screen reader reads it in DOM order after the state
   ([1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)).
9. **44.9** `stub.py` gains the key `warn` (`0` default, `1`): the `default` instance answers
   `warning: {key: "models-dir-not-writable", args: [UNFIT_MODEL, "default", <folder>, "private-ai"]}`,
   the folder `/mnt/` followed by 120 characters with no `/` or space (the reflow case); `0` answers
   `warning: null`.
10. **44.10** `check.js` gains four states, each with no sideways scroll and axe green as every state:
    `overview-warning` (`session=admin&warn=1`, `#/`: `li.tile p.notice.download-warning` count 1 with
    `S['download-warning-tile']`, `li.tile p.notice` count 1); `instance-warning` (`session=admin&warn=1`, `#/instances/default`:
    `main p.notice.download-warning` count 1, `main p.notice` count 1); `overview-unfit-warning` and
    `instance-unfit-warning` (`unfit=1&warn=1`: `p.notice` count 2, the second the
    `.download-warning`). The existing `overview-unfit` and `instance-unfit` (count 1, `warn=0`) are
    the without-warning check.

Tests that change: none expected (fixtures without `warning` read as none, 44.2).

## 4. Out of scope

- The save refusal's own surfaces: a 422 `models-dir-not-writable` on the model profile save, create
  and copy, the entry add and the instance's profile switch shows `api-other` until each page's refusal
  table knows the key. Recommended as **DW6b** (next): each table maps the key to
  `api-models-dir-not-writable` with the instance by name, shown as that page's alert, no field marked.
  44.1 already gives it the text. Amended in the DW6b review: the folder is a path with few break
  points, so each alert holding it breaks a long folder inside its box with no sideways scroll
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). The Save bar's `p.save-alert` is an item of the
  column flex `.save-messages` (`align-items: flex-start`), whose min-content stays at the longest
  word under the body's `break-word`: it needs `overflow-wrap: anywhere` (measured: a 125-character
  folder scrolled the page to 1432 px at 1280 and 1160 px at 320, none with it, in the three engines).
  The form and section alerts are block `p`s and break as they are.
- A link to the model profile, a "check again" button (Start or Restart is the check), the nav, the
  Instance profile pages, Windows.
