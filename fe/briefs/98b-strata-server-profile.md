# Brief 98b: the Strata server profile page (S7w, slice b; user 2026-12-16)

Criteria **98b.n**. Reads `98-strata-web-ui.md` first (decisions 0.4, 0.5, the engine line 98.7, the unavailable state
98.10, the routes). No em-dashes. Edit no code here.

Source of the keys: `crates/core/src/strata_cfg.rs` `SERVER_KEYS` (8) and `server_from_ini`; S5 decisions 6 and 7
(`ARCHITECTURE.md` (2)). Texts of the hints: the Terminal 0.1.80's `serve/server.py` (lines 4625, 4638, 10313, 10333 for
the two switches, read 2026-12-16), `build/linux/strata-params.md` (a local inventory, Strata 0.1.60.1) for the rest.

## 0. What exists and what differs on purpose

- The llama.cpp server profile page is `#/profiles/server/<id>` (`ServerProfilePage.tsx`, the form `ServerForm.tsx`,
  cards Network, Resources, Advanced, Snapshots, SDK tuning; Save bar; Tags card). A Strata server profile has the same
  route and page; the page draws `StrataServerForm` when the document's `engine` is `strata`.
- **No Network card.** Address, Bind and port are the instance record's, as for llama.cpp since IP4d; Strata binds one
  address (`strata-one-address`, 98.9 of brief 98). No `port` row on the list for a Strata profile (the list's `port`
  column shows the existing "none" text for it).
- The name is the page's pencil (`Name` is never a field), tags the existing Tags card (`Tags`), as for llama.cpp.
- Not on this page, on purpose: the API key (the instance has none), `exe`, `cwd`, `env`, `before_load`, `log`.

## 1. The document and the save

`GET /api/profiles/server/{id}` for a Strata profile:
`{"id", "name", "engine": "strata", "engineAvailable", "values": {<key>: <text>}, "defaults": {"ShutdownTimeout": "30",
"AnswerRoom": "on", "ReasoningCloseRetry": "off"}, "backends": ["hip", ...], "tags", "revision", "usedBy", "instance"}`.
`values` holds the keys the file has, as the file spells them (`on`/`off`, numbers as text); `backends` the installed
backend packages in the order `hip`, `cuda`. `PUT` takes `{"values": {<key>: <text>|null}, "tags"?, "revision"}` (null
removes the key, a key absent from `values` is untouched), answers 200 `{"revision", "running", "notConverged"}`, 409
`server-changed-elsewhere`, 404 `client-no-server-profile`, and a 422 with `field` the key.

- **98b.B1** The bff serves the document above and the save, through the manager's Strata server profile verbs, each
  value checked by `strata_cfg::server_from_ini` (the manager is the writer); a key outside the 8 is 422
  `server-unknown-key` (the fe never sends one).

## 2. The fields (one card with no title of its own, open; the only card)

| Key | Label key | Control | Absent value | Hint key | Refusals shown under the field |
| --- | --- | --- | --- | --- | --- |
| `Backend` | `strata-server-backend` | `SelectField`: the options are the document's `backends`, each named by `strata-backend-hip` / `strata-backend-cuda`; with exactly one installed a first option `option-default` ("default") is added and selected when the key is absent; with two, a first option `option-choose` is selected when absent, and Save with it selected shows `field-error-choose` on the field and sends nothing | unset | `strata-server-backend-hint` | `strata-backend-unset`, `strata-backend-not-installed`, `not-one-of` |
| `Parallel` | `strata-server-parallel` | `DefaultBoxField` numeric, box `option-default`, whole number from 1 | unset | `strata-server-parallel-hint` | `not-whole-number-in-range` |
| `ShutdownTimeout` | `strata-server-shutdown` | `DefaultBoxField` numeric, unit `s`, 0 to 300, the default text from `defaults` | unset (30) | `strata-server-shutdown-hint` | `not-whole-number-in-range` |
| `AllowedHosts` | `strata-server-hosts` | `TextField` (a comma list of host names), placeholder `strata-server-hosts-placeholder` | unset | `strata-server-hosts-hint` | none (no check) |
| `AnswerRoom` | `strata-server-answer-room` | `SelectField`, options `option-default`, `option-on`, `option-off` in that order (the neighbours' pattern, brief 97) | unset (on) | `strata-server-answer-room-hint` | `not-one-of` |
| `ReasoningCloseRetry` | `strata-server-close-retry` | the same select | unset (off) | `strata-server-close-retry-hint` | `not-one-of` |

- **98b.1** The page for a Strata document draws the heading, the engine line (98.7), the name pencil, the card
  **Server** with the six rows in the table's order, the Tags card, "used by", Delete and the Save bar; it draws none of
  the llama.cpp cards or rows (a test finds none of `server-network`, `server-resources`, `server-advanced`,
  `server-snapshots`, `server-sdk`).
- **98b.9** (review of S7wb, 2026-12-17) The Strata page keeps the section heading "Server" (`server-title`) and draws
  its one card WITHOUT a card title (the heading already names it; no second "Server"). Its intro paragraph is the new
  key `server-profile-intro-strata`, not `server-profile-intro` (which names llama-server and per-model settings): a test
  finds the first and not the second on a Strata page. The rows are `GroupField` (a fieldset with a legend and the About
  toggle), not `LabelField`; 98b.7 reads so. The text box of a ticked default box is disabled, so typing into it is not a
  path; `text` unticking the box stays as a safeguard.
- **98b.2** Read: each row shows the file's value; an absent key shows the control's default state (box ticked, or
  "default"); a `Backend` absent with one backend installed reads "default". Save sends only the rows changed from the
  read, `null` for a row put back to its default; an unedited form sends no `values`. Changing a row marks it
  `changed` and enables Save (the page's marks, 17e); changing back unmarks it.
- **98b.3** `Backend` with two installed and unchosen: Save is refused on the client with `field-error-choose` under
  the field, focus on it, `aria-invalid="true"`, nothing sent (3.3.1, 4.1.3). The manager's `strata-backend-unset`
  (`api-strata-backend-unset`) shows the same way on the field if it still comes.
- **98b.4** A 422 whose `field` is a row's key shows its text under that row, `aria-invalid`, focus on the control, the
  error linked by `aria-describedby`; the draft is kept; other rows are untouched (the page's existing rule, 97.8).
  A 422 with a key the fe has no text for shows `api-other` under the Save bar, as the page does now.
- **98b.5** Success: the page's saved status and the restart offer, exactly as llama.cpp's: a save that touches a
  running instance's profile shows the existing restart offer and `notConverged` rows; nothing new.
- **98b.6** A Strata profile used by a running instance applies the change at the next restart, said once by the
  existing line under the Save bar (it already says so for every server profile).
- **98b.7** Keyboard and screen reader: each row is one control with a visible label and an About toggle after it
  (`LabelField`: `aria-expanded`, `aria-controls`, the hint closed at first, 1.3.1, 3.3.2); the tab order is the
  table's; no write until Save (3.2.2); the status and errors are announced as the page's existing ones (4.1.3).
- **98b.8** 320 px, 200 % text, dark and forced colours: the existing tokens only, no new class; the card stacks label,
  control and hint as the neighbouring cards do (1.4.10, 1.4.4, 1.4.11). The UX check gains the page (one Strata server
  profile in the stub) in its states.

## 3. Strings

```json
"strata-backend-hip": "AMD (HIP)",
"strata-backend-cuda": "NVIDIA (CUDA)",
"strata-server-backend": "Backend",
"strata-server-backend-hint": "The Strata build that runs the instance: HIP for AMD cards, CUDA for NVIDIA cards. Only the builds installed on this node are listed.\ndefault = the only build installed. With two installed you must choose.\nKey: Backend",
"strata-server-parallel": "Parallel requests",
"strata-server-parallel-hint": "How many requests the engine works on at once (its slots).\ndefault = the engine fits the number to the card.\nKey: Parallel",
"strata-server-shutdown": "Stop wait",
"strata-server-shutdown-hint": "How long a stop waits for requests in progress to finish before the engine is stopped, from 0 to 300 seconds. 0 stops at once.\ndefault = 30 seconds.\nKey: ShutdownTimeout",
"strata-server-hosts": "Allowed host names",
"strata-server-hosts-placeholder": "none besides localhost and IP addresses",
"strata-server-hosts-hint": "The host names the server accepts in a request's Host header, separated by commas. Without a key the server accepts only localhost and IP addresses, which is what the gateway uses, so this stays empty unless a client calls the instance by a name.\nKey: AllowedHosts",
"strata-server-answer-room": "Keep room for the answer",
"strata-server-answer-room-hint": "When a model thinks before it answers and the client caps the reply, the engine closes the thinking early enough to leave the answer a share of the cap.\ndefault and on = keep the room. off = the thinking may use the whole cap, and the answer may be cut off.\nKey: AnswerRoom",
"strata-server-close-retry": "Close an unfinished thinking",
"strata-server-close-retry-hint": "When a reply stops while the model is still thinking, so the client would get no answer, the engine closes the thinking once and lets the model answer.\ndefault and off = do not. on = do.\nKey: ReasoningCloseRetry",
"server-profile-intro-strata": "Settings of the Strata instance that runs this server profile, applied to every instance that uses it. The model's own settings belong to the model profile and the configuration.",
"option-choose": "choose",
"api-not-one-of": "{0} = `{1}` is not one of: {2}",
"api-strata-backend-unset": "Two Strata builds are installed ({0} and {1}): choose the Backend.",
"api-strata-backend-not-installed": "The Strata build {0} is not installed on this node.",
"api-server-unknown-key": "{0} is not a Strata server profile setting."
```

`api-not-one-of` already exists (same text). `option-choose` is new only if the file has no equal key (grep first;
`field-error-choose` exists). Defaults named in the hints (30 seconds, answer room on, retry off) are read from
the Terminal 0.1.80 and S5 decision 7; the hint for `Parallel` states the engine's own fit, from the inventory (read, not
run).

## 4. Out of scope

A Backend change on a running profile warns nothing beyond the restart offer; no check that the backend fits the
model's shape (the manager refuses at start, `strata-shape-engine`).

## 5. Follow-up (UX check, not this slice's tests)

1. The stub answers `PUT /api/profiles/server/strata-edge` with 200 (`revision`, `running`, `notConverged`) and, on a
   `__set` switch, a 422 with `field`, so the check can drive 98b.4 and 98b.5.
2. A state with `engines=two` and two installed backends (the stub's document `backends` `["hip","cuda"]`, `Backend`
   absent) that edits another row, presses Save and shows `field-error-choose` on the Backend row (98b.3).
