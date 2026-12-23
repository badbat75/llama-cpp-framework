# Brief 125: the models folder saved on Windows (step 13f, slice NS6w-3)

On Windows, Settings > System (`fe/src/SettingsSystem.tsx`) shows the node's models folder read only and tells the
user to edit `manager.ini` by hand. The manager's save comes with NS6w-2, so the page becomes the same section as on
Linux: `SaveSection` of brief 65, with the texts that are true on Windows and one new piece, a command to copy.

Grounded in `ARCHITECTURE.md` "NS6w: the models folder saved on Windows" (the checks, their order, the `icacls`
command, no restart, read enough), brief 65 (the section), brief 123a (the line of profiles outside the folder),
`fe/DESIGN.md` 5.2 "Section save" and "Copy a value". `pai node set models-dir <path>` writes the same line and is
refused by the same checks; its texts are the manager's (`cli.toml`), these are the page's.

**Order.** Every criterion can be tested on Linux with a fake bff, but the slice lands with or after NS6w-2: before it, the
field would offer a save that Windows always refuses.

## 1. Decisions

1. **One flag from the API: `"windows": true`** on the `node.models-dir` row, in the place of `"readOnly": true`, absent on
   every other system and row. Three things differ on Windows at once (the form of a path, no downloads from the page, read
   access being enough), and the page never guesses the system from a path or from the OS name. `readOnly` goes from the bff
   and from the page's `Setting`: nothing else sends it.
2. **Linux does not change**: same texts, same elements. Windows texts are keys of their own, not sentences glued on.
3. **The page builds the command** from the folder the refusal names. The error text says why and what to do; the command is
   its own line under it, because a command inside a `role="alert"` would be read out character by character, and inside the
   input's description again at each focus.
4. **One command, `RX`** (read), the least that makes the folder work. That `M` also allows deleting files is said in words,
   once, with the command. The note says what a read-only folder means before the save.
5. **The outside line (123a) learns Windows paths.** Today it counts only paths that start with `/`, so on Windows it would
   stay silent after the very change it exists for.

## 2. What the bff and the manager send

- `GET /api/settings`: the row is `{value, effective, reason, default, "windows": true}` on Windows.
- `PUT /api/settings/node.models-dir`: 204, or 422 with `field` `node.models-dir` and one of the keys below. The
  arguments are what this brief needs from NS6w-2:

| Key | `args` | When |
|---|---|---|
| `node-models-dir-refused` (exists) | `[value]` | relative, or with `;` or `#` |
| `node-models-dir-not-local` | `[value]` | a share, `\\?\`, `..`, a drive that is not fixed, a file system with no permissions |
| `node-models-dir-missing` (exists) | `[value]` | no such folder |
| `node-models-dir-link` | `[value, real path]` | a link anywhere in the path |
| `node-models-dir-services-no-read` | `[folder]` | the services cannot list and read it |

The real path of `node-models-dir-link` must be one the user can type and have accepted: a plain `X:\...` path without
the `\\?\` prefix. When there is none (a volume with no drive letter, a `subst` of a share) the answer should be
`node-models-dir-not-local`, or the page would send the user in a circle.

## 3. The page on Windows, top to bottom

`h2` Models folder; the intro; the fieldset Folder (the Default box, the input, the refusal, **the command, only with
`node-models-dir-services-no-read`**, the read's Notice, the note, Save folder, the status, the alert); the outside line.

```
Folder     [ ] Default
           [ D:\models                                  ]
           (!) The Windows group ALL SERVICES, which the instances belong to, cannot list and read D:\models. ...
           icacls "D:\models" /grant "*S-1-5-80-0:(OI)(CI)RX"  [copy]
           Saving moves no file and restarts nothing. ...
           [ Save folder ]
```

### Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `settings-models-dir-intro-windows` (new) | The folder the file picker lists (ModelsDir in the [Node] section of manager.ini). This web UI cannot download models on Windows yet: copy the model files into the folder on the server, then create their profiles. Instances do not read this setting: each model profile names its files by full path. |
| `settings-models-dir-note-windows` (new) | Saving moves no file and restarts nothing. Profiles keep the full paths they have and keep loading from the old folder, but the file picker stops listing those files, and deleting such a profile leaves them in place. In a folder the instances can only read, models load, but deleting a profile leaves its files on disk. |
| `settings-models-dir-saved-windows` (new) | Saved: the file picker now lists {0}. Nothing restarted. To move the old folder's files, move them on the server, then pick each file's new path in its profile. |
| `settings-models-dir-invalid-windows` (new) | {0} is not a full path, or it holds a semicolon or a number sign (#). Write the folder's full path from the drive letter, such as D:\models, without either. |
| `api-node-models-dir-missing-windows` (new) | The folder {0} does not exist on the server, or is not a folder. Create it there, then save again. |
| `api-node-models-dir-not-local` (new) | {0} cannot be the models folder. Write the full path of a folder on a fixed drive of the server, such as D:\models, with no .. in it. Network shares, mapped, removable and optical drives, and drives that keep no file permissions, such as FAT ones, are not accepted. |
| `api-node-models-dir-link` (new) | {0} is a link, or passes through one (a junction, a mounted folder or a subst drive). The real folder is {1}: write that path, then save again. |
| `api-node-models-dir-services-no-read` (new) | The Windows group ALL SERVICES, which the instances belong to, cannot list and read {0}. On the server, open Command Prompt as administrator, run the command below, then save again. To also let this web UI delete model files there, write M in place of RX in the command. |
| `settings-models-dir-grant-command` (new) | icacls {0} /grant "*S-1-5-80-0:(OI)(CI)RX" |
| `settings-models-dir-grant-copy` (new) | Copy the command |
| `settings-models-dir-grant-selected` (new) | Not copied: the command is selected, copy it from there. |
| `settings-models-dir-by-hand` (**removed**) | |

In the JSON file `D:\models` is written `D:\\models`. The copy's success is `page-copied` ("Copied."), as elsewhere.
Reused as they are: the title, the label, Save folder, the outside line's two texts, `api-node-models-dir-refused` (the
Notice of a hand-edited line).

## 4. Acceptance criteria

"The Windows row" is a row with `windows: true`, `default` `C:\ProgramData\private-ai\models`.

- **MW125.1 The flag (bff).** The settings document built for Windows has `"windows": true` on `node.models-dir` and on no
  other row; built for another system, on none. No row has `readOnly` on any system.
- **MW125.2 The flag (page).** A row with `windows` true, false or absent loads the page; any other type fails the read as
  `settings-failed`, as `readOnly` did. A `readOnly` member is ignored: the section still shows.
- **MW125.3 The section.** With the Windows row and `value: null`: one fieldset, no `dl`; the box ticked, the input
  disabled holding the default, Save folder `aria-disabled`; the intro and the note are the `-windows` texts, the note
  named last in the `aria-describedby` of the box and of the input. With no `windows`, the intro and the note are today's.
- **MW125.4 A save.** Unticking the box, typing `D:\models` and pressing Save folder sends one PUT with
  `{"value": "D:\\models", "expected": ""}` (JSON escapes, one backslash in the value). After the 204 the status reads
  `settings-models-dir-saved-windows` with the fresh `effective` in a `span.mono`. The ticked box sends `""`, as today.
- **MW125.5 The refusals.** On the Windows row each key shows its text under the field, the input marked
  `aria-invalid`, described by the error, and focused; the typed value stays and nothing is read again:
  `refused` with `settings-models-dir-invalid-windows`, `missing` with `api-node-models-dir-missing-windows`, `not-local`, `link`
  and `services-no-read` with their `api-` texts. In the last three every path is in a `span.mono` (`link` has two).
  `not-on-this-os` has no text of its own any more: it shows `api-other` with the key. Without `windows`,
  `refused` and `missing` keep today's texts.
- **MW125.6 The command.** Only while the `services-no-read` error shows, right after it and outside the `role="alert"`:
  a `code#settings-models-dir-grant` and a Copy button. The text for `D:\models` is exactly
  `icacls "D:\models" /grant "*S-1-5-80-0:(OI)(CI)RX"`. It uses the folder of the refusal's `args`, not what the input holds.
  It goes with the error: at the first edit of the box or the input, and at the next Save.
- **MW125.7 The folder in the command.** It stands in double quotes, its trailing backslashes removed (`D:\my models\` gives
  `"D:\my models"`): a backslash before the closing quote would escape it. The root of a drive is
  `"D:\."`, the form the manager's own text uses (`crates/core/src/checks.rs`).
- **MW125.8 Copy.** "Copy a value" as `fe/DESIGN.md` 5.2 has it: an `.ot-add` icon button named "Copy the command", then its
  own `p[role="status"]#settings-models-dir-grant-status`, there and empty as long as the command shows. A press writes the
  exact text of the `code` to the clipboard and says "Copied."; with no `navigator.clipboard` (plain HTTP on the network, the
  usual case here) or on a refusal it selects the `code`'s text and says `settings-models-dir-grant-selected`. The focus
  stays on the button. A second press empties the status first.
- **MW125.9 Keyboard.** Tab order: the box, the input, Copy the command (when shown), Save folder, the outside line's
  links. After the refusal the focus is on the input, so Tab reaches the copy next.
- **MW125.10 Layout.** The command wraps inside the control column and never makes the page scroll sideways, at 320 px and
  at 200 % text; it is not cut, has no ellipsis and no scroll box of its own. The Copy button stands to its right, whole
  inside the column, centred on the command's first line. Spaces are kept as typed (`white-space: pre-wrap`), so a folder
  with two spaces in its name is shown, selected and copied right.
- **MW125.11 The outside line.** On the Windows row a profile's model counts when it starts with a drive letter, `:` and a
  slash of either kind. It is inside when, with `/` read as `\` and upper and lower case alike, it starts with the folder in
  use followed by `\` (the folder's trailing backslashes ignored). With `D:\models`: `d:\Models\a.gguf` and
  `D:/models/a.gguf` are inside, `D:\models-old\a.gguf` and `C:\ProgramData\private-ai\models\a.gguf` outside; `/m/a.gguf` and
  an empty `model` are not counted. Without `windows`, 123a's rule stands.
- **MW125.12 Nothing left.** `settings-models-dir-by-hand` is in no source or strings file, and the read-only branch, its
  `Row` and `Notice` use in `SettingsSystem.tsx` and `Setting.readOnly` are gone.

## 5. Accessibility

[3.3.1 Error Identification](https://www.w3.org/TR/WCAG22/#error-identification) and
[3.3.3 Error Suggestion](https://www.w3.org/TR/WCAG22/#error-suggestion): each refusal names the folder and the way out (MW125.5, .6).
[4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages): the refusal is an alert, the save and the copy are
statuses (.4, .5, .8). [2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order) (.9).
[1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow) and [1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text) (.10).
[4.1.2 Name, Role, Value](https://www.w3.org/TR/WCAG22/#name-role-value): the icon button's hidden name (.8).
[2.5.8 Target Size](https://www.w3.org/TR/WCAG22/#target-size-minimum): the 40 px button.
A screen reader hears, after a refused save: the alert's text, then "Folder, edit, invalid" with that text and the note; Tab:
"Copy the command, button".

## 6. For the coder

- `SaveSection` needs one more optional thing: what stands right after the error for a given refusal, dropped with it. The
  Network page renders as today.
- The copy is written in the page, after `SettingsGateway.tsx`'s `copyUrl`; there is no shared copy module to import. Do not
  move the other copies here.
- One new class for the command's row (a flex row; the `code` with `min-width: 0` and `overflow-wrap: anywhere`,
  `break-word` alone leaves the row as wide as the path). `.hf-code` is the nearest model.
- bff: `settings_json(reply, windows)` in `crates/bff/src/node.rs`. The CI step the design asks for is one
  `PUT /api/settings/node.models-dir` through the installed bff.
- Documents that name `readOnly` or say Windows refuses this save: `fe/briefs/api-contract.md` (the settings row, and the
  three new 422 keys), `crates/bff/README.md`, `ARCHITECTURE.md` (NS6), the guides. After the code, by their owners.

## 7. Tests that change

- `SettingsModelsDirSave65.test.tsx`: NS6c.1's `readOnly` rows become `windows` rows; the three NS6c.9 tests go; the
  `not-on-this-os` row of NS6c.5 expects `api-other`.
- `SettingsSystemGateway36b.test.tsx`: `windowsRow` rests on `readOnly`. The NS3b.4 and NS3b.5 tests of the read-only view
  go: the editable section's Notice is already pinned by 65 NS6c.2.
- `SettingsModelsDirOutside123a.test.tsx`: the `readOnly` case goes (the line now shows there).
- bff: `node_tests.rs` `ns6b2_*` and `tests/node_settings.rs` `ns6c_settings_read_*`, to `windows`.
- `Reflow.test.ts` (R1.8's class list) gains the new class.

New file: `SettingsModelsDirWindows125.test.tsx`.

## 8. UX check (`fe/ux/check.js`, `fe/ux/stub.py`)

Stub: `SETTINGS_WINDOWS`'s row takes `windows: True` for `readOnly`; `settingsput=notos` goes; new `settingsput=dirlink`
(`args` the sent value and `E:\shared-storage\llama-models\quantized-gguf-collection-2026-12`) and `settingsput=dirnoread`
(`args` the sent value). All with `settings=windows`:

| State | What it does and expects |
|---|---|
| `settings-system-windows` (changed) | as loaded: one fieldset, no `dl.assets`, the box ticked, the input disabled, the Windows intro and note, no `#settings-models-dir-grant` |
| `settings-system-windows-saved` | saves `D:\models` with `settingsput=ok`: the status with the folder |
| `settings-system-windows-link` | `settingsput=dirlink`: the error with both paths, the focus on the input; the long real path wraps |
| `settings-system-windows-no-read` | `settingsput=dirnoread` with `D:\shared-storage\llama-models\quantized-gguf-collection-2026-12`: the error, the command, a press on Copy, then `#settings-models-dir-grant-status` not empty (either outcome: the clipboard differs per browser) |

A probe on the last one, at 1280 and 320 px: the `code`'s `scrollWidth` is no more than its `clientWidth`, its text is the whole
command, the Copy button's right edge is inside the fieldset, and its centre is within 1 px of the first line's centre
(MW125.10). The probe `path-breaks` reads only the `dl` that goes: remove it with its last user. The not-local and missing
refusals look like `link`: unit tests are enough.

## 9. Out of scope, and accepted

- Downloads from the page on Windows, and setting rights from the page: ruled out by the design.
- A deny entry on the folder: the command grants and the save is refused again with the same text.
- A folder with a `%` in its name: Command Prompt may expand it.
- The command run on a real Windows machine: CI checks the save, nobody has read these texts on Windows yet.

## 10. Advice beyond the slice (preferences, most useful first)

1. The link refusal could offer "Use this path", as the Clash line's "Use this value" does: one press for a long path.
2. The moved web UI's command (`App.tsx`, `#moved-command`) has no Copy button, though `fe/DESIGN.md` gave it one: the same
   piece as here. With it, one shared copy module would pay for itself (this would be the sixth copy).
3. The Linux note could also say "and restarts nothing" before the save, as the Windows one does.
