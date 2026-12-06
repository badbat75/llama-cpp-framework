# Brief 45: the instance page's own download-warning text (slice DW6c)

Criteria are numbered **45.n**; test names cite them so (`45.3`). One slice, 8 criteria. Builds on
brief 44 (DW6) and amends its 44.4 only. Advice 2 of the DW6 review, adopted by the user on
2026-12-06.

## 0. What exists (main at d49d16ca)

- `fe/src/InstancePage.tsx` 467: the page's warning is `p.notice.download-warning`, the
  `triangle-alert` icon, then one `span` with `warningText(instance.warning, nameIn)`
  (`fe/src/unfit.ts` 103): `download-warning-instance` filled with `api-models-dir-not-writable`.
- The sentence it gives today names the folder twice and the instance once, on the instance's own
  page: "A model download of this instance will fail. Instance Office cannot download model profile
  Qwen: its account private-ai cannot write to the folder /mnt/models. Give private-ai write access
  to /mnt/models on the server machine. It is checked again at the next Start or Restart." Three
  sentences of preamble and a repeated path for one fact and one fix.
- `api-models-dir-not-writable` is also DW6b's text for the save refusals (a coder is wiring those
  now): it stays exactly as it is. The tile's `download-warning-tile` stays (user's choice).

## 1. The design

The page says the warning in one shorter text of its own: what fails, why, the fix, when it is
checked. It names the folder once and leaves out the instance (the page is the instance). The
folder is a path, so it is shown in monospace (`fe/DESIGN.md` 5.2 "Paths and URLs in monospace"),
inline in the sentence: the sentence is not split into blocks, the reading order stays the
sentence's ([1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)). The model profile name and
the account stay in the body font: names, not paths (as the rest of the page).

Rendering: the notice keeps the icon and ONE direct `span` (the Notice rule, `fe/DESIGN.md` 5.2
Notice, amended by this brief to allow a nested `span.mono` for a path). Inside it, the words are
text and the folder alone is a nested `span.mono`. How (advice to the coder, not a criterion): take
the raw template `t('download-warning-instance-page')` (no args, so `t` leaves every `{N}`), split it
on `/(\{\d+\})/`, and render `{0}` as the model profile, `{2}` as the `span.mono` folder, `{3}` as the
account, as `InstanceProfileModelEntry.tsx` 510 does. Splitting the template before filling it keeps
a name that holds `{2}` from being taken for a placeholder.

The fallback keeps brief 44.5 unchanged: a key the page does not know, or fewer than 4 args, shows
`download-warning-instance` filled with `unfit-other` (today's `warningText`), with no `.mono`.
`download-warning-instance` therefore stays, used by the fallback only.

Wording change from the proposal (necessary, not taste): the proposal said "model profile {0} cannot
be written to {2}", but a profile is not written to the folder, its model file is. The text below
says what is saved where.

## 2. Texts

| Key | English |
|---|---|
| `download-warning-instance-page` (new) | `A model download will fail: model profile {0} cannot save its model file in {2}, because the account {3} has no write access to it. Give {3} write access to that folder on the server machine. It is checked again at the next Start or Restart.` |

Args are the warning's own, by position: `{0}` model profile, `{1}` instance (unused here on
purpose), `{2}` folder, `{3}` account. Unchanged: `api-models-dir-not-writable`,
`download-warning-tile`, `download-warning-instance`.

## 3. Criteria

Files: `fe/src/strings/en_US.json`, `fe/src/InstancePage.tsx` (and `fe/src/unfit.ts` if the coder
puts a helper there), `fe/ux/check.js`; tests in a new `DownloadWarningPage45.test.tsx`, and the
44.4 test updated (below).

1. **45.1** `en_US.json` holds `download-warning-instance-page` with the text of section 2, exactly;
   the three texts of 44.1 are unchanged.
2. **45.2** Instance page, a warning of key `models-dir-not-writable` with 4 args: the
   `p.notice.download-warning` holds the icon and exactly one direct child `span`
   (`:scope > span`), whose `textContent` is `download-warning-instance-page` filled with the model
   profile, the folder and the account as given, with no doubled or missing space. The folder
   occurs once in the notice's text; neither the instance's name nor its id occurs in the notice.
3. **45.3** Inside that span, the folder is one nested `span.mono` whose `textContent` is the
   folder exactly; it is the span's only element child; the model profile and the account are text
   nodes, not in `.mono`. The words before and after the folder are in that span, in the
   sentence's order.
4. **45.4** Fallback (44.5 unchanged): a warning with another key, or with fewer than 4 args, shows
   on the page `download-warning-instance` filled with `unfit-other` and the key, exactly as 44.5's
   test expects, and the notice holds no `.mono`.
5. **45.5** The tile is unchanged: its warning notice still reads `download-warning-tile` and holds
   no `.mono`. The page's notice still sits after the state line (after the reason notice when
   there is one, 44.6) and before the run buttons, with no link, no `role`, no live region, no
   `aria-*` on the `span.mono` (it adds no meaning a screen reader must hear: the words "in" and
   "that folder" carry it, not the font, [1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
6. **45.6** Reflow: at 320 px the stub's 120-character folder (44.9) wraps inside the notice with no
   sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)); the `span.mono` inherits the
   Notice's `overflow-wrap: anywhere` and sets no `white-space` or `overflow-wrap` of its own.
7. **45.7** `check.js`: the existing states `instance-warning` and `instance-unfit-warning` each gain
   `{ selector: 'main p.notice.download-warning .mono', count: 1 }`; no new state. They already run
   both themes, 1280 and 320 px, three engines and axe (contrast of the mono text included, 1.4.3).
8. **45.8** Tests that change: the 44.4 test in `DownloadWarning44.test.tsx` (228) now expects the
   45.2 text and one direct child span (its `querySelectorAll('span')` count of 1 becomes
   `:scope > span`); a 44.6 assertion on the page warning's words, if any, takes the 45.2 text. The
   44.5 tests stay as they are.

## 4. Out of scope

- The save refusals (DW6b) and `api-models-dir-not-writable`.
- The tile text, a link to the model profile, a copy button for the folder (preference: a selectable
  path is enough for one rare state), the account in monospace, Windows.
