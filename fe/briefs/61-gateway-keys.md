# Brief 61: the API keys card on Settings > Gateway (step 13f, slice GK2)

The third follow-up of brief 58 section 7 (user, 2026-12-10). Today the Gateway page
(`fe/src/SettingsGateway.tsx`, `#/settings/gateway`) ends with a line pointing at the shell
(`settings-gateway-keys`, `settings-gateway-keys-command`: `pai key create <name>`). This slice puts
the gateway's API keys on the page: the list, a create whose key text is shown once with Copy, and a
delete with a Confirm in place. The task "connect a client" becomes, from the Overview: Gateway in
the nav, + , a name, Create, Copy (5 clicks, no shell; 6 at 320 px through the menu).

Grounded in:
- `ARCHITECTURE.md` 13f "Gateway keys from Settings > Gateway" (designed 2026-12-10): the three
  routes, their refusal keys, decisions 1 to 7 and GK2's "done when". The user decided on 2026-12-10:
  a create is allowed when the page is not on loopback, with a note that the key crosses the network
  in clear (decision 3 (a)); no last-used column (decision 4 (a)).
- The routes (GK1, the bff, built before this slice):
  `GET /api/gateway/keys` 200 `{"keys": [{"id", "name", "created" (unix seconds), "createdBy"}]}` in
  the record's order; `POST /api/gateway/keys` `{"name"}` 201 `{"id", "key"}`;
  `DELETE /api/gateway/keys/{id}` 204. Each moves the session's idle deadline (a `current` use), so
  the list is read on arrival and after the page's own writes, never polled (`fe/DESIGN.md` 6, Live
  state).
- `pai key list` (`crates/cli/src/cli.rs` `run_key`) prints `id  name  created  createdBy`, the date
  as `YYYY-MM-DD HH:MM:SS UTC` (`bench::stamp_human`), and `key-list-empty` with no key;
  `pai key create <name>` prints the text alone and `key-created-note` ("its text is shown once,
  now, and not shown again"). The web UI keeps those four facts and that promise; where it differs on
  purpose: decision 3 and 4 below.
- What the page reuses (`fe/DESIGN.md` 5.2): Card (a `section` with its heading, as the node page's
  Hugging Face account, `fe/src/HfAccount.tsx`), Table, Icon buttons of a list (the `+` after the
  list, the row's `trash-2`), Create form in place (`fe/src/ServerProfiles.tsx` `Create`: Name,
  Create, Cancel, status, alert), Confirm in place as a table row (`fe/src/RowDelete.tsx`
  `RowDelete`, `ConfirmRow`), Copy a value (brief 60), Notice, Message, and the plain-HTTP test the
  sign-in uses (`window.isSecureContext`, `fe/briefs/03-insecure-sign-in.md`).
- The page's own rules (briefs 58, 59): a 401 or 403 signs the page out (`onSignedOut('ended')`,
  `('revoked')`); the 5 s poll of `GET /api/gateway/enabled` pauses while an action of the page runs;
  `installed: false` from the poll renders the not-installed view.

One new pattern, **Shown once** (section 1, decision 2), added to `fe/DESIGN.md` 5.2.

## 1. Decisions

1. **The card is the page's last block, in place of the keys line.** It follows the facts list, the
   exposure line and the Notice, so the page reads top down: is it on, where does it listen, who may
   use it. The line `settings-gateway-keys` + `settings-gateway-keys-command` goes, both keys
   removed from `en_US.json` (and `fe/src/test/bff.ts`): a pointer to the shell beside the thing
   itself would be two ways to say one task (the ARCHITECTURE leaves it to the designer). `pai key`
   stays documented in `crates/README.md`.
2. **The key text in a panel in place of the create form, not a modal Dialog** (preference). A
   `<dialog>` closes on Escape (`fe/DESIGN.md` 5.2 Dialog, APG), and one stray Escape would lose a
   key nobody can see again. The panel takes the form's place (where the user's eyes are), the list
   stays readable, it reflows at 320 px, and it leaves only by its **Done** button. It shows the text
   in monospace with Copy, and a Notice saying it is shown once. Closing it drops the text from the
   DOM and from component state (decision 3 of the ARCHITECTURE). Pressing `+` again, which would
   replace it, is inactive while it is open.
3. **The plain-HTTP note uses the sign-in's test, `window.isSecureContext === false`** (not a list of
   host names). The W3C rule makes `127.0.0.0/8`, `::1` and `localhost` (also `*.localhost`)
   trustworthy, so `127.0.0.1`, `[::1]` and `localhost` show no note, as the user's decision asks; and
   the day the web UI is served over HTTPS on a LAN name, the note stops by itself, which a host list
   would get wrong. ([W3C Secure Contexts, "Is origin potentially trustworthy"](https://www.w3.org/TR/secure-contexts/#is-origin-trustworthy);
   [MDN `isSecureContext`](https://developer.mozilla.org/en-US/docs/Web/API/Window/isSecureContext).)
   The note is a Notice inside the create form, before Create, so it is read before the click (as
   brief 58 says the exposure before the Switch); no question is asked.
4. **Created in local time to the minute, the exact UTC moment in `<time datetime>`.** Every moment
   of the web UI is written so (`fe/src/NodePage.tsx` `shown`, `fe/src/HfAccount.tsx` `moment`:
   `toLocaleString(undefined, {dateStyle: 'medium', timeStyle: 'short'})`); the ARCHITECTURE's done
   when says "local time from UTC seconds". `pai` prints UTC with seconds for scripts; the page
   differs on purpose (principle 1 is about names and order, and the page has no other date to
   match).
5. **Columns: Name (the id under it), Created, Created by, the delete.** The name first, as every
   list of the web UI (the server profiles, the model profiles); `pai` prints the id first for
   scripts. The id is a muted `mono` line under the name, `ID 3f2a9c01`: it is what tells two
   same-named keys apart and what the key text starts with (`pai_<id>_...`), but it is not what the
   administrator looks for, and one column fewer keeps the table inside 320 px at 100 % text. No last
   used (the user, decision 4 (a)).
6. **Every create answer but a key or a sign-out reads the list again at once; a key reads it when
   Done closes the panel.** A lost answer leaves a key whose text nobody has (ARCHITECTURE decision
   2): the list shows it so the administrator can delete it. Waiting for Done after a 201 keeps the
   panel safe from anything a read could do (a 401 signing out, a gone gateway) while the text is on
   screen; the panel already names the key.
7. **While the panel is open the poll waits**, as during any action of the page (59 GL.3), and
   resumes 5 s after Done: a poll answer cannot sign the page out or replace it with the
   not-installed view while the text is shown. Closing or reloading the tab asks first
   (`useWarnOnLeave`, the browser's own prompt, `fe/src/SaveBar.tsx`); a link inside the app does not
   ask (the unsaved-changes Dialog says "unsaved edits", which a key is not: section 7, question 1).
8. **Two slices for the coder** (playbook: more than ~12 criteria fails on the local model):
   **GK2a**, the card, the list and the delete (GK.1 to GK.6); **GK2b**, the create, the panel and the
   note (GK.7 to GK.13). GK2a ships the `+` already (GK.6), opening nothing until GK2b.

## 2. What the user sees

```
... the facts list, the exposure line, the Notice (unchanged)

API keys                                                        (h2)
Every client of the gateway sends one of these keys. ...        (p.intro)
[status line: empty until a delete]                             (p[role=status])
+--------------------------------------------------------------+
| Name             | Created              | Created by |       |
| laptop           | Dec 10, 2026, 3:04 PM| emiliano   | [bin] |
| ID 3f2a9c01      |                      |            |       |
| opencode         | Dec 9, 2026, 9:12 AM | anna       | [bin] |
| ID 0b71de44      |                      |            |       |
+--------------------------------------------------------------+
[+]                                                             (--space-3 under the table)

  New API key                                                   (h3, the form, after [+])
  Name  [______________]
        1 to 64 characters, without ; or #. Name it after ...
  (!) This page is open over plain HTTP from another machine...  (Notice, only off a secure context)
  [Create] [Cancel]
  [status] [alert]

  after a 201, in the form's place:
  API key laptop created                                        (h3)
  (!) Copy the key now: this is the only time it is shown. ...  (Notice)
  pai_3f2a9c01_9e1c...64 hex...  [copy]                         (span.mono, .ot-add)
  Copied.                                                       (p[role=status])
  [Done]
```

## 3. Strings (`fe/src/strings/en_US.json`)

Reused: `create-button` Create, `create-cancel` Cancel, `create-creating` Creating…,
`field-error-required` Enter a value., `confirm-delete` Delete, `confirm-cancel` Cancel,
`confirm-deleting` Deleting…, `delete-unknown`, `page-copied` Copied., `profiles-column-actions`
Actions, `read-again` Read again, `api-client-unavailable`, `request-failed`, `api-other`.

Removed: `settings-gateway-keys`, `settings-gateway-keys-command`.

New (no em-dash; `{0}`, `{1}` filled by `t`):

| Key | English |
| --- | --- |
| `gateway-keys-title` | API keys |
| `gateway-keys-intro` | Every client of the gateway sends one of these keys. A key's text is shown once, when it is created: the list keeps its name, never its text. |
| `gateway-keys-loading` | Reading the keys… |
| `gateway-keys-failed` | The keys could not be read. |
| `gateway-keys-empty` | No API keys yet. A client needs one to use the gateway: create it with the + below. |
| `gateway-keys-column-name` | Name |
| `gateway-keys-column-created` | Created |
| `gateway-keys-column-created-by` | Created by |
| `gateway-keys-id` | ID {0} |
| `gateway-keys-new` | New API key |
| `gateway-key-name` | Name |
| `gateway-key-name-hint` | 1 to 64 characters, without ; or #. Name it after the client that will use it. |
| `gateway-key-plain-http` | This page is open over plain HTTP from another machine: the new key's text crosses the network unencrypted on its way to your browser. |
| `gateway-key-create-unknown` | The manager did not answer in time, so a key may have been made whose text nobody has. If the list shows a key you did not get, delete it. |
| `gateway-key-made-title` | API key {0} created |
| `gateway-key-made-once` | Copy the key now: this is the only time it is shown. Once you press Done, nobody can see it again. |
| `gateway-key-copy` | Copy API key |
| `gateway-key-copy-selected` | Not copied: the key is selected, copy it from there. |
| `gateway-key-done` | Done |
| `gateway-key-delete-row` | Delete API key {0} |
| `gateway-key-delete-question` | Delete the API key {0} ({1})? Every client that sends it is refused within 5 seconds. This cannot be undone. |
| `gateway-key-deleted` | The API key {0} was deleted. |
| `api-api-key-name-invalid` | The name is not valid: 1 to 64 characters, without ; or # or a control character. |
| `api-api-keys-full` | This node keeps {0} keys at most: delete one, then create the new key. |
| `api-api-key-unknown` | This key was already deleted elsewhere. |
| `api-api-key-record-invalid` | The keys file on the server (gateway-keys.ini) is damaged in its {0} field: keys cannot be read or changed until it is repaired there. |
| `api-api-key-no-random` | The server's random source gave no bytes, so no key was made. Try again. |

The `api-<key>` names follow the contract's rule (`fe/briefs/api-contract.md`: the fe shows
`api-<key>`), hence the doubled `api-`. `{0}` of `gateway-key-delete-question` is the name, `{1}` the
id; of `gateway-key-delete-row`, `gateway-key-made-title` and `gateway-key-deleted`, the name. The
date, the id and the key text are not language.

## 4. Acceptance criteria (prefix `61 GK.`; no test in `fe/src` or `fe/ux` uses it today)

Ids: the card `section#gateway-keys` (`aria-labelledby="gateway-keys-title"`), its `h2#gateway-keys-title`,
the list's status `p#gateway-keys-status`, its alert `p#gateway-keys-alert`, the opener
`button#gateway-keys-new`, the Name input `#gateway-key-name`, the panel `div#gateway-key-made`, the
text `span#gateway-key-text`, its Copy `button#gateway-key-copy`, its status
`p#gateway-key-copy-status`, Done `button#gateway-key-done`, a row's delete `#gateway-key-delete-<id>`.

### GK2a: the card, the list, the delete

**GK.1 Place and presence.** On the installed page, `section#gateway-keys` is the last child of the
page body, after the facts list, the exposure line and the Notice; the keys line (`settings-gateway-keys`)
is gone. It holds, in order: `h2` `gateway-keys-title`, `p.intro` `gateway-keys-intro`, the status line
(`role="status"`, always in the DOM, empty), the alert (rendered only with text), then the list's
state (GK.2 or GK.3), then the opener (GK.6). No section, no keys read, when the page shows the
not-installed view: at arrival (`installed: false`, no `GET /api/gateway/keys` sent) and after a poll
or a 422 renders it (59 GL.9, 58 GS.8: the section unmounts with the view).
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships), [2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels))

**GK.2 The read.** One `GET /api/gateway/keys` when the section mounts. While it is pending:
`p.muted` `gateway-keys-loading` in the list's place (a plain paragraph, not a live region, as the
Hugging Face card) and no opener. 401: `onSignedOut('ended')`; 403 `session-not-administrator`:
`onSignedOut('revoked')`. Any other failure (network, a non-200, a body that is not
`{keys: [...]}` with each item's four fields of the right type): one paragraph in the list's place,
`api-api-key-record-invalid` filled with `args[0]` for a 502 of that key, `api-client-unavailable`
for `client-unavailable`, else `gateway-keys-failed`; then the shared Read again button
(`fe/src/ReadAgain.tsx`), which reads once more; no opener while failed.
([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification))

**GK.3 The list.** A 200 with no key: `p` `gateway-keys-empty` in the list's place, then the opener.
With keys: the Table pattern (`div.table-scroll > table.gateway-keys`, `aria-labelledby="gateway-keys-title"`),
four `th scope="col"`: `gateway-keys-column-name`, `gateway-keys-column-created`,
`gateway-keys-column-created-by`, then a visually hidden `profiles-column-actions`. One row per key
in the answer's order. Name cell: the name as text (no link: a key has no page), then
`span.muted.mono` `gateway-keys-id` with the id on its own line. Created: a
`<time dateTime="<ISO 8601 UTC of created>">` holding
`new Date(created * 1000).toLocaleString(undefined, {dateStyle: 'medium', timeStyle: 'short'})`.
Created by: `createdBy` as text. Last: the delete (GK.4). The key text and its hash appear nowhere.
Fixture: `{id: '3f2a9c01', name: 'laptop', created: 1765378800, createdBy: 'emiliano'}` renders
`laptop`, `ID 3f2a9c01`, `datetime="2025-12-10T15:00:00.000Z"`, `emiliano`.
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships))

**GK.4 The delete and its confirm.** Each row's last cell holds `RowDelete` (the `trash-2` `.ot-add`
icon button, name `gateway-key-delete-row` with the row's name, `aria-expanded`), never disabled but
while a delete runs (then every row's is `aria-disabled`). Pressing it opens a `ConfirmRow` of 4
columns right under the row: question `gateway-key-delete-question` (name, id), Delete
(`.primary.danger`), Cancel; the focus moves to Cancel; Cancel, Escape or the button again closes it,
the focus back on the button. Only one confirm at a time. Delete sends
`DELETE /api/gateway/keys/<id>` once and shows `confirm-deleting` in the group's status.
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order), [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value);
the confirm itself is the project's rule for a destructive action, `fe/DESIGN.md` 5.2)

**GK.5 The delete's answers.**
- 204: the confirm closes, the row leaves at once, the card's status reads `gateway-key-deleted`
  (name), the list is read again (silently: its answer replaces the rows, a failed re-read keeps
  them), the focus on the next row's delete, else the previous row's, else the opener.
- 404 `api-key-unknown`: as a 204 for the row, the focus and the re-read, but the card's alert reads
  `api-api-key-unknown` and the status stays empty.
- 504 `client-timeout`: `delete-unknown` in the group first, then the list read again; if the row is
  still there the group keeps the words and the focus stays on Delete, else the words move to the
  card's alert and the focus moves as for a 204 (the rule of `RowDelete.tsx` for a 504, 22 D4.7).
- 401: `onSignedOut('ended')`; 403 `session-not-administrator`: `onSignedOut('revoked')` (this page
  signs out, as its Switch does, rather than the profile lists' Sign in dialog).
- Any other refusal stays in the group's alert, the verb active again, the focus on it, no re-read:
  502 `api-key-record-invalid` -> `api-api-key-record-invalid` (args[0]); 503 `client-unavailable`
  -> `api-client-unavailable`; a 422 of another key -> `api-other`; anything else (network, 502
  `client-other`) -> `request-failed`.
A delete leaves the Switch, its state and the poll alone.
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages), [3.3.1](https://www.w3.org/TR/WCAG22/#error-identification))

**GK.6 The opener.** After the table or the empty paragraph, `--space-3` below it:
`button#gateway-keys-new.ot-add`, the `plus` icon (`aria-hidden`) and a visually hidden
`gateway-keys-new`, `aria-expanded` false. In GK2a it is in place and opens nothing; GK2b gives it
its form (GK.7). It is `aria-disabled` while the panel of GK.11 is open.
([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum): 40 by 40 px)

### GK2b: the create, the panel, the note

**GK.7 The form.** The opener toggles a `form` right after it (`aria-expanded` follows), named by its
`h3` `gateway-keys-new`: a `CreateField` (`fe/src/ModelSource.tsx`) Name `#gateway-key-name` with the
hint `gateway-key-name-hint`, `autocomplete="off"`; the note of GK.8; `.save-actions` with Create
(`type="submit"`, `.primary`) and Cancel (`.secondary`); a status line (`role="status"`, always in the
DOM) and the alert place. Opening moves the focus to Name. Cancel, Escape (not while a create runs)
or the opener closes it, empties it and puts the focus on the opener.
([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions), [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order))

**GK.8 The plain-HTTP note.** When `window.isSecureContext` is `false`, the form shows, between Name
and the buttons, a Notice (`triangle-alert`) `gateway-key-plain-http`, also listed in Create's
`aria-describedby`; when it is `true` (the page on `127.0.0.1`, `[::1]` or `localhost`, or HTTPS) no
note. It changes nothing else: Create works the same. Tests set `window.isSecureContext` as
`fe/src/InsecureSignIn.test.tsx` does (jsdom does not define it; undefined counts as `true`, no note).
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships))

**GK.9 Create sends.** Enter in Name or Create: a name that is empty after trimming shows
`field-error-required` under Name (`aria-invalid`, `aria-describedby`), the focus on Name, nothing
sent. Else one `POST /api/gateway/keys` with `{"name": <the trimmed name>}`; the status reads
`create-creating`, Create and Cancel are `aria-disabled`, a second press sends nothing. An edit of
Name clears its error.
([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification))

**GK.10 Create's answers other than a key.**
- 422 `api-key-name-invalid` (`field: "name"`): `api-api-key-name-invalid` under Name, `aria-invalid`,
  the focus on Name (the text in the DOM before the focus lands).
- 409 `api-keys-full` -> `api-api-keys-full` (args[0], `64`); 503 `api-key-no-random` ->
  `api-api-key-no-random`; 502 `api-key-record-invalid` -> `api-api-key-record-invalid` (args[0]);
  another 422 key -> `api-other`; 400 or any other status -> `request-failed`: in the form's alert,
  the form kept as typed, the focus on Create.
- 504 `client-timeout`, 503 `client-unavailable`, a network failure, or a 201 whose body has no
  string `id` and `key`: `gateway-key-create-unknown` in the form's alert, the form kept, the focus
  on Create (a key may exist whose text nobody has).
- Every answer in this criterion reads the list again at once (decision 6), whatever it is.
- 401: `onSignedOut('ended')`; 403 `session-not-administrator`: `onSignedOut('revoked')`.
([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification), [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion))

**GK.11 The panel.** A 201 `{id, key}` (both strings) replaces the form, in its place, with
`div#gateway-key-made` (`role="group"`, `aria-labelledby` its `h3`): `h3` `gateway-key-made-title`
(the sent name); a Notice (`triangle-alert`) `gateway-key-made-once` with an id; a
`div.field-control` holding `span.mono#gateway-key-text` (exactly the `key` string) and
`button#gateway-key-copy` (Copy a value: `.ot-add`, `copy` icon, visually hidden `gateway-key-copy`,
`aria-describedby` the Notice's id); `p#gateway-key-copy-status` (`role="status"`, empty); then
`button#gateway-key-done` (`.primary`) `gateway-key-done`. The focus moves to Copy, so a screen
reader hears "Copy API key, button" and the shown-once line. Escape does nothing in the panel. The
opener is `aria-disabled` (GK.6). While the panel is open the poll does not read (decision 7) and a
`beforeunload` listener asks before the tab closes or reloads (`useWarnOnLeave(true)`).
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order), [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value))

**GK.12 Copy.** As brief 60 CU.5 to CU.7, on the key: `navigator.clipboard.writeText` once with
exactly the key; resolved, the status reads `page-copied`; no clipboard or a rejection: the selection
becomes exactly the key span's text and the status reads `gateway-key-copy-selected`; each press
empties the status first; the focus stays on Copy; no request sent; no `execCommand`.
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**GK.13 Done.** Done unmounts the panel: afterwards no element's text, attribute or value in the
document contains the key (the test reads `document.body.innerHTML` and the selection), the
`beforeunload` listener is gone, the opener is active with `aria-expanded` false and takes the focus,
the list is read again once (the new row appears), and the poll resumes 5 s later. Leaving the page
while the panel is open drops the text with the page.

### Both slices: layout

**GK.14 Layout and reflow.**
- The section's `h2` keeps the global `h2` margins (`--space-6` above): no new rule. The table, the
  `+` (`--space-3` under the table, as every list) and the form's spacing are the server profile
  pool's (`.ot-add` margin-top, `CreateField`, `.save-actions`): no new rule.
- Name and Created by cells: `overflow-wrap: anywhere`, so a 64-character name or a long account
  name with no break point wraps in its column; the id line is `display: block`.
- At 320 px and 100 % text: the table fits its box (no scroll inside it), the page does not scroll
  sideways. At 320 px and 200 % text the table may scroll inside its box (the Table pattern), the
  page never ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).
- The key text (`pai_` + 8 + `_` + 64 hex = 77 characters with no break point): the span has
  `min-width: 0` and `overflow-wrap: anywhere`, never `nowrap`; at 320 px, 100 % and 200 % text, it
  wraps, Copy stays beside or under it inside the viewport, nothing scrolls sideways.
- Each row's delete is centred on the row's first text line within 1 px, as the server profile
  pool's (the review measures it); the focus ring of 5.1 on every control is not hidden by anything
  ([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).
- Forced colours: no new rule; the icon buttons keep their border and icon as the other `.ot-add`
  ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)).

### What a screen reader announces (summary)

The `h2` "API keys" region; the table read with its headers ("laptop ID 3f2a9c01", "Created", the
time's text); "Delete API key laptop, button, collapsed"; the confirm group by its question; the
outcome once, in the card's status or alert; "New API key, button, collapsed"; the form by its
heading, Name with its hint (and the plain-HTTP note on Create); after a 201 the focus on "Copy API
key, button" described by the shown-once line; "Copied." once per press.

## 5. The UX check (`fe/ux/stub.py`, `fe/ux/check.js`)

Stub: a new `STATE["gwkeys"]` for `GET`, `POST /api/gateway/keys` and `DELETE /api/gateway/keys/<id>`:
- `two` (default): the list answers two keys (`3f2a9c01` laptop by `emiliano`; `0b71de44` with a
  64-character name of no space, by `anna`); a POST answers 201
  `{"id": "5c0ffee1", "key": "pai_5c0ffee1_" + 64 hex}` and the list then holds three; a DELETE 204
  removes the row.
- `empty`: the list answers no key.
- `full`: the POST answers 409 `api-keys-full` `["64"]`.
- `broken`: every route answers 502 `api-key-record-invalid` `["Sha256"]`.

States, each in the three browsers at 1280 and 320 px, light and dark (axe, no sideways scroll):
1. `settings-gateway` (changed): `section#gateway-keys` count 1, `table.gateway-keys tbody tr` count 2,
   `main h2` text `gateway-keys-title` (was `absent`), the keys line `code` absent.
2. `settings-gateway-keys-empty` (new): `gwkeys=empty`; `#gateway-keys` holds `gateway-keys-empty` and
   `#gateway-keys-new`.
3. `settings-gateway-keys-broken` (new): `gwkeys=broken`; the failed paragraph and Read again.
4. `settings-gateway-key-new` (new): click `#gateway-keys-new`; the form, the focus on
   `#gateway-key-name`; no plain-HTTP Notice (the check serves on 127.0.0.1).
5. `settings-gateway-key-made` (new): fill a name, Create; wait for `#gateway-key-text`; the focus on
   `#gateway-key-copy`; no sideways scroll at 320 px with the 77-character key is the point.
6. `settings-gateway-key-delete` (new): click the first row's delete; the confirm row, the focus on
   `#confirm-cancel`.
7. `settings-gateway-keys-full` (new): `gwkeys=full`; Create; the form's alert holds the start of
   `api-api-keys-full`.
8. `settings-gateway-no-gateway` (unchanged but one line): `#gateway-keys` absent.

The note of GK.8 needs a page off a secure context, which the check (on 127.0.0.1) cannot open; the
designer shoots it in the review with `isSecureContext` forced false by an init script.

Tests that change: `SettingsGatewaySwitch58.test.tsx` lines ~777 to 801 (the keys line, now gone,
and the not-installed view's absence check keeps passing on the new key); check.js `settings-gateway`
(`main h2` absent, the keys line `code`). Code: `SettingsGateway.tsx` (or a new
`GatewayKeys.tsx` the page mounts: suggested, the page is 667 lines), `index.css` (the name cell, the
key span, only if `.mono` and the table rules do not already give them), `en_US.json`,
`fe/src/test/bff.ts`, `fe/ux/stub.py`, `fe/ux/check.js`. The poll's pause (GK.11, GK.13) needs one
way for the card to tell the page an action runs: the page's `actioning` ref, or a callback.

## 6. Out of scope

Last used (decision 4 (a), the user); rename, expiry, per-key models; a key shown again or kept by the
page anywhere (no `localStorage`, no URL, no state after Done); an in-app leave question (section 7,
question 1); HTTPS; the keys on Windows (no gateway until GW8: the card shows only with
`installed: true`); the instance page and Overview (no link to keys from there); `pai key` changes;
refactoring the three copy buttons into one.

## 7. Questions only the user can answer

1. **Leaving the page with the key on screen by a nav link: ask first?** Recommended: **no** (as
   built here: Done is explicit, the Notice says it is shown once, and closing or reloading the tab
   asks). Asking would need a Dialog of its own words ("Leave without copying the key?"), one more
   pattern; the unsaved-changes Dialog's words do not fit.

## Amendment (2026-12-10, GK2a review)

The GK2a review (screenshots at 1280 and 320 px in three engines, candidate CSS measured by injection,
prepended so the real sheet wins ties) found that four columns do not fit at 320 px even with the
column rules: the name column was 62 px wide and the table overflowed its box. GK.3 and GK.14 change as
follows; everything else in GK.1 to GK.14 stands.

New string:

| Key | English |
| --- | --- |
| `gateway-keys-created-line` | Created {0} by {1} |

`{0}` is the `<time>` element of GK.3 (its text the local moment, its `dateTime` the UTC ISO moment), `{1}`
the `createdBy` text. The line is built by splitting the string on its placeholders, as
`fe/src/NodePage.tsx` `WithTime` does, so the `time` element sits inside the sentence.

**GK.3 (amended).**
- The Actions header is a plain `th scope="col"` holding a `span.visually-hidden` with
  `profiles-column-actions` (as `fe/src/ServerProfiles.tsx` and 22 D4.23), never a
  `th.visually-hidden`: an absolutely positioned cell drops out of the header row, whose rule then
  stops short of the last column.
- The name cell holds, in order: the name as text, the `span.muted.mono` ID line, then a
  `span.muted.gateway-keys-created` with `gateway-keys-created-line` (the second `time` of the row:
  the Created cell keeps its own). Both muted spans are `display: block` (the sheet's
  `.gateway-keys td:first-child .muted`, already in place since GK2a).
- The created line is hidden from 45em up and shown below 45em; the Created and Created by columns
  (their `th` and `td`) are shown from 45em up and hidden below. So at every width the row says each
  fact once to the eye. A screen reader reads the cells the layout shows (`display: none` removes the
  others from the accessibility tree), so it also hears each fact once.
- The confirm row spans the visible columns: `colSpan` stays 4 (a `colSpan` larger than the shown
  columns is harmless in HTML tables), so no width-dependent code.

**GK.14 (amended), the sheet's `.gateway-keys` block.**
- Actions column: `.gateway-keys` joins the selector lists of the profile lists' Actions rules
  (`th:last-child`, `td:last-child`: `width: 1%`, `white-space: nowrap`; `td:last-child`:
  `text-align: end`) and of the cells' `vertical-align: middle`. The confirm row's one `td` is also a
  last child: it must keep wrapping, not aligned to the end and with no 1% width, as 22 D4.4 (L1
  review D1) already guards for the other lists.
- `overflow-wrap: normal` on `.gateway-keys th` and on `.gateway-keys td:nth-child(2)`,
  `td:nth-child(3)`: headers, the date and the account name break only between words. The name cell
  keeps the base `anywhere` (a 64-character name with no space).
- Inside `@media (min-width: 45em)`: `white-space: nowrap` on `td:nth-child(2)` and
  `td:nth-child(3)`, so at 1280 px the date and the account name stay on one line and the name column
  takes the spare width. Measured by injection: at 1280 px every row is one line (70 px high), the
  columns 523, 197, 94 and 64 px in Chromium.
- The created line's hide (from 45em up) is `.gateway-keys td:first-child .gateway-keys-created
  { display: none }` (0,3,1), so it beats `.gateway-keys td:first-child .muted { display: block }`
  (0,2,1+); the base rule hides it and the 45em-down block shows it, or the other way round, as long as
  the shown state wins by specificity or order at each width (check the computed `display` in a
  browser: jsdom applies no CSS).
- Below 45em: `display: none` on `th:nth-child(2)`, `th:nth-child(3)`, `td:nth-child(2)`,
  `td:nth-child(3)`, and `display: block` on the created line. The `@media` block must come after the
  base rules of the same selectors (playbook pitfall: a media block above its base rule loses to it).
  With two visible columns the name column is about 224 px at 320 px, 100 % text, and the table fits
  its box (`scrollWidth === clientWidth`); at 200 % text it may scroll inside its box, the page never.
- The trash can is centred on its row (`vertical-align: middle`, as every list's cells, 22 D4.25), not
  on the name's first line: the name cell is two lines or more (name, ID, and below 45em the created
  line), so the row's middle is the shared rule. This replaces GK.14's earlier "centred on the row's
  first text line within 1 px", written when the name cell was one line (recheck, 2026-12-10).

**Tests that change (frozen-sheet guards).**
- `fe/src/Reflow.test.ts` "10 R1.1" (line ~155): its list of the rules that set `overflow-wrap`, each
  with its value, gains `.gateway-keys th` and `.gateway-keys td:nth-child(2)`, `td:nth-child(3)` with
  `normal` (and its message the clause "brief 61 GK.14 adds the heads and the date and creator cells of
  the API keys table").
- `fe/src/Reflow.test.ts` "16 17a.11 as its 17a review D1 amends it" (line ~1014, its `nowrapOf` list):
  check whether it counts every `nowrap` in the sheet; if so it gains the `.gateway-keys` Actions
  cells and the two 45em cells.
- `fe/src/ListColumns.test.tsx` "22 D4.24" (line ~538) and "22 D4.26" (line ~652), if they enumerate
  the selector lists of the Actions rules: `.gateway-keys` joins them; "22 D4.28" (line ~720, no flex
  cell) needs no change.
- `fe/src/HearthTokens.test.ts` H1a.12 (sizes): no change, the amendment sets no min-height or
  min-width.
- `fe/ux/check.js` `settings-gateway` keeps passing (its `ID 3f2a9c01` marker reads the name cell);
  the designer adds a 320 px check of the box's scroll in the recheck.

## Amendment (2026-12-10, slice GK2c: the GK2b review's polish)

Three changes to the card, from the GK2b review (`PLAN.md` 13f, GK2c). Everything else in GK.1 to GK.14
and the GK2a amendment stands. No string is added or removed.

**GK.15 The created line's moment stays whole where it fits.** Below 45em the name cell's created line
("Created Dec 10, 2025, 4:00 PM by emiliano") wraps at its spaces, so at 320 px and 100 % text the
moment breaks as "4:00 / PM" (Chromium: the `time` on 2 lines). Measured on 2026-12-10 by injection,
prepended so the sheet wins ties (`build/ux-review/gk2c/nowrap.js`, `gated.js`; Chromium, Firefox, and
Firefox with its real 32 px default text):

| Width, text | Without `nowrap` | `nowrap` on the `time`, always | `nowrap` from 18em only |
| --- | --- | --- | --- |
| 320 px, 100 % | time on 2 lines (Chromium), fits | 1 line, table fits | 1 line, table fits |
| 320 px, 200 % | time on 3 lines, fits | table 173 px (Chromium) and 120 px (Firefox) wider than its box | time wraps, fits |
| 480 to 600 px, 200 % (real) | fits | fits | 1 line from 544 px, fits |
| 272 px, 100 % | fits | table 7 px wider (Chromium) | wraps, fits |

So `nowrap` everywhere below 45em would turn the 200 % table into a sideways scroll to save a line
break: the rule applies only where the moment fits its column, which is a width in `em` (the cell is
the viewport less about 90 px at 100 % text, the time about 11em wide). The sheet gains, after the two
45em blocks of the GK2a amendment:

    @media (min-width: 18em) and (max-width: 44.99875em) {
      .gateway-keys td:first-child .gateway-keys-created time { white-space: nowrap; }
    }

An `em` media query follows the browser's text size (a real 200 % makes 320 px 10em, so the moment
wraps there), not an injected `html { font-size: 200% }`: the review checks it in Firefox with
`font.size.variable.x-western` 32, as measured above. Page zoom narrows the CSS viewport and meets the
same query. ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text))

**GK.16 The panel's actions: Copy is the main step.** In `div#gateway-key-made`, after the Notice, in
this order:
1. the key's box (GK.17);
2. one `div.save-actions` holding `button#gateway-key-copy` then `button#gateway-key-done`;
3. `p#gateway-key-copy-status` (`role="status"`, empty), unchanged but after the row.

Copy becomes a text button: class `primary` (not `ot-add`), the `copy` icon then the visible text
`gateway-key-copy` ("Copy API key"), which is its accessible name (no visually hidden span any more;
[2.5.3 Label in Name](https://www.w3.org/TR/WCAG22/#label-in-name)); `aria-describedby` the Notice's
id as before; the focus moves to it when the panel shows (GK.11). Done becomes `secondary`, text
`gateway-key-done` as before. The row is the form's (`.save-actions`: right-aligned, wrapping,
`--space-2` apart), so the panel's buttons sit where Create and Cancel sat a moment before, the filled
one first. Why: the step that keeps the key is Copy; Done throws the key away for good, so it must not
be the one that draws the eye (GK2b review). The `.ot-add` `.field-control` row of the key goes.

The icon beside the words: `.save-actions > button:has(> .icon)` joins the selector list of the rule
`.dialog-wide button:has(> .icon), .field-control > button:has(> .icon)` (`inline-flex`, centred,
`--space-2` gap), so no new rule and no new class.

**GK.17 The key boxed as a read-only value.** `span#gateway-key-text` (`mono`, `gateway-key-text`,
exactly the key, as GK.11) is a box of its own line: in the `.gateway-key-text` rule, beside its
`min-width: 0` and `overflow-wrap: anywhere`, `display: block`, `background: var(--surface)`,
`border: var(--border-w) solid var(--control)` (the field border), `border-radius: var(--radius)`,
`padding: var(--space-2)`. The `--surface` fill tells it from an input (`--field`) while the border says
"a value" ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast): the border is the field border,
already 3:1 in both themes). At 320 px, 100 % and 200 % text, the 77 characters wrap inside the box,
the box inside the panel, nothing scrolls sideways (GK.14 stands). Copy's fallback selection is still
exactly the span's text (GK.12).

**Tests that change.**
- `fe/src/SettingsGatewayKeys61b.test.tsx` "61 GK.11: a 201 replaces the form with the one-time panel"
  (line ~535): Copy carries `primary`, not `ot-add`, and its name is its visible text; Done carries
  `secondary`, not `primary`; Copy and Done are the two buttons of one `.save-actions` in that order,
  after the key span; the status follows that row. `copyOf` and `doneOf` (by role and name) keep
  working.
- New: GK.15 (the sheet holds the 18em to 44.99875em block with the `nowrap` on the created line's
  `time`, after the two 45em blocks), GK.16 (the selector list joins `.save-actions > button:has(>
  .icon)`), GK.17 (the `.gateway-key-text` declarations).
- Frozen-sheet guards: no change if the coder keeps the selectors named here.
  `fe/src/Reflow.test.ts` "10 R1.1" (line ~155): `.gateway-key-text = anywhere` stays and no rule sets
  `overflow-wrap`; "10 R1.8" (line ~585): no class is added (`save-actions`, `primary`, `secondary`,
  `gateway-key-text`, `gateway-keys-created` are all in its list). `fe/src/HearthTokens.test.ts` H1a.12
  (line ~681 and its `'.gateway-key-text: min-width: 0'` at ~840): unchanged, no `min-height` or
  `min-width` added. A coder who writes the key box under a new selector, or the icon gap as a new
  rule, breaks R1.8 or H1a.12: keep to the existing rules.
- `fe/ux/check.js` `settings-gateway-key-*` states: their selectors are ids (`#gateway-key-copy`,
  `#gateway-key-done`) and keep matching; none reads `.ot-add` or `.field-control` in the panel.

## Amendment (2026-12-10, slice GK2d: the GK2c review's advice 1)

**GK.18 The key box clears the Copy and Done row.** In the one `.gateway-key-text` rule
(`fe/src/index.css`, GK.17), add `margin-block-end: var(--space-3)`; nothing else changes. Why: since
GK.17 boxed the key, its border touches the `.save-actions` row under it (0 px gap; `.save-actions` sets
no top margin and the box is a block sibling, so nothing collapses it away). `--space-3` is the gap
`fe/DESIGN.md` principle 9 sets between a list or value and its control. Measured by injection in the
GK2c review (advice 1); the GK2d review measures the gap (12 px, within 1 px) at 1280 and 320 px and
that nothing scrolls sideways (GK.14 stands).

**Tests that change.**
- New: `fe/src/SettingsGatewayKeys61c.test.tsx`, beside the GK.17 declaration tests (line ~255 to ~283),
  "61 GK.18: .gateway-key-text has margin-block-end: var(--space-3)", reading `keyTextRule()`.
- Unchanged: the GK.17 tests (each reads one property); `fe/src/Reflow.test.ts` "10 R1.1" and "10 R1.8"
  (no `overflow-wrap`, no class added); `fe/src/HearthTokens.test.ts` H1a.12 (a margin is neither a
  `min-height` nor a `min-width`); `fe/ux/check.js` `gatewayKeyPanel` (line ~5013: viewport, wrap and
  sideways-scroll checks only). The coder writes the margin in the existing rule, not a new one: a second
  top-level `.gateway-key-text` rule breaks GK.17's `keyTextRule` (one rule only).
