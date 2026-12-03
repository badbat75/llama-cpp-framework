# Brief 33: the Hugging Face account of the node (M5e)

Design: `ARCHITECTURE.md` "(9) M5". User's decisions (2026-12-03): device code flow, scope `gated-repos`
only, one OAuth app of the project (its client id may be unset), one account per node, shared by its
administrators. M5c (read, disconnect) is being built, M5d (the flow) follows: section 2 says what this
brief assumes of them. `pai` has no such task: its downloads keep the user's own `HF_TOKEN`. Criteria:
`33 E1.n`, `33 E2.n`, `33 E3.n`, three slices in that order; E1 needs M5c, E2 needs M5d, E3 nothing.

## 1. Decisions (preferences)

1. **A section of Node info**, `h2` "Hugging Face account", after the host list and before Engines. The
   account is the node's; Node info is one click from anywhere (nav), and the task is done once. Not a
   page: a nav entry for one control that is used once (principles 4, 5). Not on the model pages: they are
   per profile, and two of them hold the picker; they link here (E3).
2. The section reads by itself: a slow or failed account read never holds or hides the node's facts.
3. **The code is read and typed by the user**, so the waiting panel is three numbered steps. The page
   opens no tab by itself ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)).
4. **The time left is in whole minutes**, not seconds: a ticking clock distracts and is of no use here.
   The limit is Hugging Face's and losing it loses nothing: one press gives a new code.
5. While it works, the page shows no expiry: the bff refreshes it and the date would read as a deadline.
   It shows it when the refresh has failed, where it is one.
6. Disconnect asks in place: it acts for every administrator. To change account: disconnect, connect.
7. **One text for a refused repo**, no extra request: Hugging Face's answer does not tell a wrong name
   from a gated repo, and the state of the account is one link away.
8. Until E4 the texts promised the listing only (`hf-limit`). M5f and M5g are in, so E4 promises the download too,
   and says that an instance reads the account when it starts.

## 2. Assumptions for M5d's coder (and M5c's, where it says so)

| # | Assumed | If not |
|---|---|---|
| A1 | (M5c) `expiresAt` is Unix seconds (a number) or `null`; `account` a string, empty or `null` when unknown; `account`, `expiresAt` `null` with no record | the fe reads any other type as `null` |
| A2 | (M5c) `configured` is read from `bff.ini` at each GET (no restart) and is false for an unset id; a malformed one is true and its POST answers `hf-client-id-invalid` | the button shows a refusal, nothing breaks |
| A3 | (M5c) a GET or DELETE the manager does not answer is `503 client-unavailable` or `504 client-timeout`, as every other route | any other refusal is the generic text |
| A4 | (M5c) DELETE with no record is 200 `{"revoked": false}` | the page's text is true either way |
| A5 | `flow` in GET and in the 202: `expiresIn` is the **seconds left at that answer**; `userCode`, `verificationUri`, `expiresIn` are set exactly when `state` is `pending`, else `null`; `key` is `null` unless the state is ended, else one of `hf-flow-denied`, `hf-flow-expired`, `hf-flow-ended`, `hf-flow-failed`, `hf-scope-too-wide`, `hf-bad-answer`, `hf-unreachable`, `hf-client-rejected`, or the manager's refusal | E2.8's default text |
| A6 | The 202 body is the flow object itself | |
| A7 | An ended flow stays in the owner's GET until its next POST or DELETE of the flow, or the session's end; a success leaves `flow: null`; an ended flow of another session is `null`, never `other` | |
| A8 | `DELETE /api/hf/account/flow` with no flow, or an ended one, is 204 | |
| A9 | POST with a record in place is allowed (Connect again) and replaces it only on success; a cancel or a refusal leaves the old record | |
| A10 | No route of the account renews the idle deadline but the three writes; GET answers 401 once the session is gone | |

## 3. What shows, by state

Every state has the `h2`, the status line (E1.2), and after them, in order:

| State (first that matches) | Content | Buttons |
|---|---|---|
| read in flight, first time | `hf-account-loading`, muted | |
| read failed | `hf-account-failed`, or `api-client-unavailable` for that key | Read again |
| own flow `pending` | the Waiting panel (E2.2) | Copy code, Cancel |
| flow `other` | `hf-flow-other`, and the facts below | Disconnect when connected |
| `state` `ok` | `hf-connected` or `hf-connected-unnamed`; `hf-intro` | Disconnect |
| `refresh-failed` | `hf-refresh-failed` with the date (`hf-refresh-failed-undated` for none) | Connect again, Disconnect |
| `expired` | `hf-expired` | Connect again, Disconnect |
| `none`, not `configured` | `hf-intro`, `hf-not-configured` | |
| `none`, `configured` | `hf-intro`, `hf-none` | Connect |

With `configured` false, `refresh-failed` and `expired` show `hf-not-configured` in place of Connect again.
A `state` the page does not know is a failed read. `account` is data: `span.mono`, breaking anywhere.

## 4. Strings (new in `en_US.json` unless said)

| Key | English |
|---|---|
| `hf-title` | Hugging Face account |
| `hf-account-loading` | Reading the account… |
| `hf-account-failed` | The Hugging Face account could not be read. |
| `hf-intro` | With an account, this node can list public models that ask you to accept terms first (gated repos), and its instances can download them. It gets read access to the gated repos that account was granted, and to nothing private. Every administrator of this node uses the same account. An instance takes it up when it starts. |
| `hf-none` | No account is connected. Public repos work without one. |
| `hf-not-configured` | No account can be connected yet: this node has no Hugging Face app id. Set ClientId in the [Hf] section of bff.ini on the server machine, then read again. |
| `hf-connected` | Connected as {0}. |
| `hf-connected-unnamed` | Connected. Hugging Face did not give the account's name. |
| `hf-refresh-failed` | Hugging Face no longer renews this connection. It works until {0}: connect again before then. |
| `hf-refresh-failed-undated` | Hugging Face no longer renews this connection. Connect again. |
| `hf-expired` | The connection has expired: gated repos are not listed or downloaded. Connect again, or disconnect; then restart the running instances, which may not download until then. |
| `hf-connect` | Connect an account |
| `hf-connect-again` | Connect again |
| `hf-connecting` | Asking Hugging Face for a code… |
| `hf-flow-other` | An account is being connected from another session. It ends by itself within 15 minutes. |
| `hf-wait-title` | Approve on Hugging Face |
| `hf-wait-open` | Open this page and sign in with the account to connect: |
| `hf-wait-code` | Enter this code: |
| `hf-wait-approve` | Approve the request. This page then says it is connected. |
| `hf-wait-note` | You can leave this page while you approve. Signing out here stops it. |
| `hf-code-copy` | Copy code |
| `hf-code-copied` | Code copied. |
| `hf-code-copy-failed` | Not copied: select the code and copy it. |
| `hf-code-minutes` | The code expires in {0} minutes. |
| `hf-code-minute` | The code expires in less than a minute. |
| `hf-code-over` | The code's time is over. |
| `hf-cancel` | Cancel |
| `hf-cancelling` | Cancelling… |
| `hf-cancelled` | Cancelled: no account was connected. |
| `hf-waiting` | Waiting for your approval on Hugging Face. |
| `hf-now-connected` | The account is connected. Restart a running instance for it to use the account. |
| `hf-disconnect` | Disconnect |
| `hf-disconnect-ask` | Disconnect the Hugging Face account for every administrator of this node? Gated repos can no longer be listed or downloaded. A running instance may be unable to download any model until it restarts. Hugging Face tells the account by email. |
| `hf-disconnecting` | Disconnecting… |
| `hf-disconnected` | The account is disconnected. |
| `hf-disconnected-not-revoked` | The account is disconnected from this node, but Hugging Face did not confirm it. If this app is still listed in that account's settings on Hugging Face, remove it there. |
| `api-hf-client-id-invalid` | The Hugging Face app id in bff.ini is not valid. Correct ClientId in its [Hf] section, then try again. |
| `api-hf-client-rejected` | Hugging Face does not know this node's app id. Check ClientId in the [Hf] section of bff.ini. |
| `api-hf-flow-running` | An account is already being connected from another session. Try again when it has ended. |
| `api-hf-flow-denied` | The request was refused on Hugging Face. Nothing was connected. |
| `api-hf-flow-expired` | The code expired before it was approved. Connect again for a new one. |
| `api-hf-flow-ended` | The connection was stopped before it was approved. Connect again for a new code. |
| `api-hf-flow-failed` | The account was not connected. Connect again for a new code. |
| `api-hf-scope-too-wide` | Hugging Face gave more access than this node asks for, so it was given back and nothing was connected. The app's scopes on Hugging Face must be gated-repos only. |
| `hf-auth-bad-answer` | Hugging Face's answer could not be read. Try again later. (shown for `hf-bad-answer` here: `api-hf-bad-answer` speaks of GGUF files) |
| `api-hf-repo-unavailable` (changed) | Hugging Face did not show the repo {0}. Check the name. If it is gated, the account connected to this node must have accepted its terms on Hugging Face; private repos cannot be added. |
| `model-profile-hf-repo-hint` (changed) | its last sentence "Only public repos can be listed for now." becomes "Gated repos need the Hugging Face account connected on Node info; private repos cannot be listed." |
| `hf-repo-open` | Open {0} on Hugging Face |
| `hf-repo-account` | Hugging Face account on Node info |

Reused: `read-again`, `confirm-cancel`, `request-failed`, `write-timeout`, `api-client-unavailable`,
`api-hf-unreachable`, `api-hf-tool-missing`.

## 5. Slice E1: the section, the read, disconnect

1. **33 E1.1** New `fe/src/HfAccount.tsx`, a `section` labelled by its `h2` (`id`, `tabindex="-1"`),
   rendered by `NodePage.tsx` once the node read has ended: between the host list and Engines, or after
   Read again when that read failed. While the node read runs: nothing. It reads `GET /api/hf/account`
   at its mount; 401 and `session-not-administrator` raise the page's `onSignedOut`, on writes too (no
   edits to keep). No `dl.assets`, no `h3` outside E2's panel.
2. **33 E1.2** One `p[role="status"].boot-status` after the `h2`, in the DOM from the mount and empty
   until something the user did ends or a flow changes; it is the section's only live region beside the
   alert of E1.7 ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The state sentences are plain
   paragraphs. A first read says nothing in it.
3. **33 E1.3** The states of section 3 but the two of a flow, each with its sentence and buttons exactly;
   Connect and Connect again come with E2 (E1 may be installed alone: no client id exists yet).
   `hf-refresh-failed`'s date is a `time` element, local to the minute, as `node-read-at`.
4. **33 E1.4** Any GET that is not a 200 of the known shape is "read failed". Its Read again reads once
   per press in flight and leaves the focus on the `h2` when it succeeds, on itself when it fails again
   ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
5. **33 E1.5** The page's own Read again re-reads the account too (a counter prop, not a remount); a
   re-read that fails keeps what is shown. Its done line keeps meaning the node's read.
6. **33 E1.6** Disconnect (secondary) opens the Confirm in place `RowConfirm` after the buttons:
   `hf-disconnect-ask`, verb `hf-disconnect`, Cancel focused; Escape or Cancel closes it and the focus
   returns to Disconnect. While it runs: status `hf-disconnecting` in the group, both buttons inert.
7. **33 E1.7** A 200 closes it, re-reads, moves the focus to the `h2` and says `hf-disconnected`
   (`revoked` true) or `hf-disconnected-not-revoked`. Until the re-read lands the page shows `state`
   `none` with what it last knew of `configured`. A refusal stays in the group's alert, the verb active
   again: `client-unavailable` its text, `client-timeout` `write-timeout` (and a re-read), any other
   `request-failed`.
8. **33 E1.8** Copy this page leaves the section out: `PageCopy`'s walk skips `[data-copy="skip"]`, which
   the section carries (a pasted report must not hold a code or an account name). Reading a page's text
   by selection is the browser's and stays.
9. **33 E1.9** 320 px and 200 % text: no sideways scroll; buttons in a wrapping row, gap `--space-2`;
   `--space-3` between the sentences and the buttons
   ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
   [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).

10. **33 E1.10** (E1's review) Any read whose account cannot be disconnected (`none`) closes the confirm
    and drops its refusal, the read after a 504 and the page's Read again included. A later read that
    shows an account renders no confirm and moves no focus.
11. **33 E1.11** When E1.10 closes a confirm that holds the focus, the focus goes to the section's `h2`;
    anywhere else it stays ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). After a 504 whose
    re-read shows no account, the section's status says `write-timeout`.
12. **33 E1.12** A read that shows an account (any state but `none`) after one that showed `none` empties
    the section's status, so "Not confirmed" or "disconnected" never stands over "Connected".
13. **33 E1.13** In the `ok` state only, the `hf-intro` paragraph (and `hf-limit` until E4) carries the existing class
    `muted`: the state and its control read first (principle 10). No new class, no order change.

## 6. Slice E2: connect

1. **33 E2.1** Connect (primary) and Connect again (primary, before Disconnect) POST an empty body. While
   it runs the button is `aria-disabled`, a second press sends nothing and the status is
   `hf-connecting`. A refusal is a `role="alert"` paragraph after the buttons, the focus stays: the key's
   text of section 4 (`hf-bad-answer` is `hf-auth-bad-answer`, `hf-client-id-missing` is `hf-not-configured`), else `request-failed`. `hf-flow-running`
   re-reads too. The alert goes at the next press, and when the state changes.
2. **33 E2.2** A 202 shows the Waiting panel, a `div[role="group"]` labelled by its `h3` `hf-wait-title`:
   an `ol` of three items: `hf-wait-open` with the address as a link (text = the address, new tab,
   `noopener noreferrer`, as `About.tsx`); `hf-wait-code` with the code and an icon button (`ot-add`, the
   `copy` icon, hidden words `hf-code-copy`); `hf-wait-approve`. Then the time left, `hf-wait-note`
   (muted) and Cancel (secondary). The code is `strong.mono` at `--fs-h2`, `user-select: all`,
   `overflow-wrap: anywhere`, shown as sent. The other states' buttons are not rendered meanwhile; a
   `refresh-failed` or `expired` sentence stays above the panel.
3. **33 E2.3** The link is rendered only when `verificationUri` begins `https://huggingface.co/` and the
   code is a non-empty string; else the answer is `hf-auth-bad-answer` (POST) or a failed read (GET).
4. **33 E2.4** After the **press's** 202 the focus goes to the `h3` (`tabindex="-1"`) and the status is
   `hf-waiting`. Tab order in the panel: link, Copy code, Cancel. Arriving on the page with a flow pending shows the
   panel, moves no focus, says nothing.
5. **33 E2.5** Copy code: as the address copy (`InstancePage.tsx` `AddressLine`), its result in the
   section's status: `hf-code-copied`, or `hf-code-copy-failed` with the code selected (plain HTTP has no
   clipboard). The focus stays.
6. **33 E2.6** The time left: counted from `expiresIn` of the last answer on a local clock;
   `hf-code-minutes` with the minutes rounded up for more than 60 s, `hf-code-minute` to 1 s, `hf-code-over` at 0. A plain
   `p`, no live region, no `role="timer"`, updated when its text changes. At the change to
   `hf-code-minute` the status says it once. The code and Cancel stay at 0 until the read says so.
7. **33 E2.7** Polling: `GET /api/hf/account` 5 s after the last one ended, only while the last answer
   holds an own `pending` flow or `other`; never two in flight; a failed poll keeps what is shown and
   goes on. On `visibilitychange` to visible it reads at once (the user comes back from the approval
   tab). It stops at unmount, at sign-out and at any other answer. An answer to a read sent before a POST
   or a DELETE of this page is dropped. **Polls never move the focus**, with one exception: when the
   panel goes while the focus is inside it, the focus goes to the section's `h2`; anywhere else it stays.
   An answer equal to the last one re-renders no focused control (same DOM nodes).
8. **33 E2.8** What a poll that ends the flow says, in the status: `state` `ok` with `flow` `null`:
   `hf-now-connected`, the section shows Connected; an ended own flow: its `key`'s text (denied, expired,
   ended, failed, too wide, rejected, `hf-auth-bad-answer`, `api-hf-unreachable`, `api-client-unavailable`),
   an unknown or `null` key `api-hf-flow-failed`; `null` and not `ok`: `api-hf-flow-ended`. `other` that
   ends says nothing. An ended own flow found at **arrival** shows its text as a plain `p` in place of
   the status. Connect (or Connect again) is back in each case.
9. **33 E2.9** Cancel: `DELETE /api/hf/account/flow`, status `hf-cancelling`, inert while it runs; a 204
   closes the panel, says `hf-cancelled`, re-reads, focus on Connect (the `h2` if none). If the re-read
   says `ok` (the approval won), `hf-now-connected` replaces the words. A 409 `hf-flow-running` re-reads
   and says that text; any other refusal is the alert `request-failed`, the panel stays. No confirm:
   nothing is lost.
10. **33 E2.10** Flow `other`: section 3's row, no Connect, polled as E2.7; no code is ever shown to it.
11. **33 E2.11** 320 px, 200 % text, 1.4.12: no sideways scroll; the panel is a bordered box as
    `.confirm-group` (its own class `hf-wait`), link and code wrap; targets 24 px at least
    ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)); the code is text, not an image, and may
    be pasted ([3.3.8](https://www.w3.org/TR/WCAG22/#accessible-authentication-minimum) is Hugging
    Face's page; ours must not hinder the copy).

12. **33 E2.12** (E2's review) After a 409 `hf-flow-running` whose re-read shows another session's flow,
    `api-hf-flow-running` goes to the section's status and stays until that flow ends (a read with another
    `flow`) or the next press; there is no alert. When the re-read fails or shows no such flow, E2.1's
    alert stays and the status says nothing.
13. **33 E2.13** A read that removes the section control holding the focus (Connect, Connect again,
    Disconnect, the confirm, the panel) moves the focus to the `h2`
    ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); a focus elsewhere stays. A control the same
    read keeps stays the same DOM node and keeps it (Connect again and Disconnect beside each other).
14. **33 E2.14** The words of an ended flow are said once. A read that shows the flow ended while the status
    still says them adds no paragraph; and with `state` `ok` they are never shown. E2.8's paragraph is for the
    arrival only, and a press of Connect drops it.
15. **33 E2.15** `hf-tool-missing` says `api-hf-tool-missing`, as a press's refusal and as an ended flow's key.
16. **33 E2.16** The panel's box (E2.11 named `.confirm-group`, which has no border: this replaces it). The
    class is `hf-wait` alone: `border: var(--border-w) solid var(--control)`, `border-radius: var(--radius-card)`,
    `padding: var(--space-4)`, `margin-top: var(--space-3)`; its `h3` has no margin above. Its `li` are
    `--space-2` apart. The code and Copy are one `span.hf-code` on a line of its own under "Enter this code:":
    `display: flex`, `align-items: center`, gap `--space-2`, the code `min-width: 0`,
    `overflow-wrap: anywhere`. Copy stays beside the code at 320 px; centres within 1 px.
    `HfConnect33.test.tsx` 33 E2.11 (the class) and the sheet tests change with it.
17. **33 E2.17** Connect again asks for no disconnect first: the old pair is dead or expired in the two
    states that offer it, Disconnect stands beside it, and an extra step would give nothing.

18. **33 E2.18** (second review) `.hf-code > .ot-add { margin-top: 0 }`, as `.field-control > .ot-add`: the
    button's own 12 px puts its centre 6 px under the code's. `.hf-wait ol { padding-inline-start: 1.5rem }`:
    at 320 px the address then stays on one line (the default 40 px breaks it after "devic").
19. **33 E2.19** The status's `api-hf-flow-running` (E2.12) is emptied by the read that shows no `other`
    flow any more, so it never stands over an active Connect.

Timing ([2.2.1](https://www.w3.org/TR/WCAG22/#timing-adjustable)): the limit is the provider's; the user is told it, told again
at the last minute, and gets a new code with one press, no data lost.

## 7. Slice E3: a refused repo in the download fields

1. **33 E3.1** `api-hf-repo-unavailable` and the hint take section 4's words, on New model profile and on
   the model profile page alike (one picker, `ModelSource.tsx`). The alert keeps its place and the focus
   stays on Show quants, as 22 P.10.
2. **33 E3.2** With that refusal, and only it, a `p.hf-gated` after Show quants holds two links, in this
   order, both in a new tab (the form's edits stay): `hf-repo-open` to `https://huggingface.co/<owner>/<name>`
   (the checked repo, each part percent-encoded) and `hf-repo-account` to `#/node`. Not inside the alert:
   a live region reads words, not a way. They are the next Tab stops after the button.
3. **33 E3.3** They go with the alert: at an edit of the field, at the next press, at a reset and on a
   switch of source. No request is made to choose the words, and the account is never named here.
4. **33 E3.4** After coming back, pressing Show quants lists again; nothing retries by itself.

5. **33 E3.5** (review) The two links are one under the other, apart from the button: `.hf-gated` is
   `display: flex`, column, `align-items: flex-start`, gap `--space-2`, `margin: var(--space-2) 0 0`. Inline
   they read as one sentence ("... on Hugging Face Hugging Face account ...") 2 px under the button.

## 7b. Slice E4: the instances download too

1. **33 E4.1** `hf-limit` goes, from the strings and from every state.
2. **33 E4.2** `hf-intro`, `hf-expired`, `hf-now-connected` and `hf-disconnect-ask` take section 4's words. A
   running router keeps its token: an account connected later is not used, and once the token is revoked or has
   expired new downloads, public ones included, are refused until a restart (`ARCHITECTURE.md` (9), "The
   instances"). So not "keeps the account until it restarts", which reads as harmless.
3. **33 E4.3** Nothing restarts by itself and nothing is marked as waiting for a restart (M5g: environment only).

## 7c. Slice E5: room after the status

1. **33 E5.1** In the section (class `hf-account`) the sentence after a status that says something stands
   `--space-2` below it; an empty status adds no room.

## 8. Tests

| File | Change |
|---|---|
| `fe/src/test/bff.ts` | fake `GET`, `POST`, `DELETE /api/hf/account` and `DELETE .../flow`; the default answer is `configured: false`, `none`, so old Node info tests read no failure. The two changed texts (its lines near 795 and 805) |
| `NodePage.test.tsx` | 18 AN.8 near 433: `H2 hf-title` after the host `DL`; a check that the whole page's status, `h2` or request list is exact takes the section's |
| `NodeMemory24.test.tsx` | any exact count of `h2`, status lines or reads |
| `CopyFacts17f.test.tsx` | 33 E1.8: the section's words are not in the copy; the old expected text is unchanged |
| `U17aSkeletons.test.tsx` | none expected (nothing while the node reads): run it |
| `ModelProfilesNew4.test.tsx` 337, `ModelProfilesNew5.test.tsx` 252, `ModelSource22E.test.tsx` | the words come through `en()`; run. Add 33 E3.2 and E3.3 in each host |
| `HfAccount33.test.tsx`, `HfAccountFlow33.test.tsx` (new) | E1 and E2; fake timers for E2.6 and E2.7; failure paths first |
| `Reflow.test.ts` | `hf-wait`, `hf-gated` join the class lists R1.8 reads; the code breaks anywhere |
| `strings.test.ts`, `HearthTokens.test.ts` | each slice adds only the keys it uses; no new token, no new min-height |
| `fe/ux/stub.py`, `fe/ux/check.js` (tester) | `hf=` `none`, `unconfigured`, `pending` (long address and code), `other`, `ok` (96-character name), `refresh`, `expired`, `down`; states `hf-none`, `hf-pending`, `hf-other`, `hf-ok`, `hf-refresh`, `hf-expired`, `hf-unconfigured`, `hf-down`, `hf-disconnect-ask`, and `hf-repo-refused` on the new model profile form |

No test asserts a token or a device code can appear: the API never sends one (M5c, M5d pin it).

## 9. Out of scope

A nav entry, a badge of the account on other pages, reading the account on the model pages, a list of
granted repos, a QR code, `verification_uri_complete`, `pai`, private repos, a Restart button
here. `fe/DESIGN.md` 2.1 (Node info row,
the open Hugging Face token line) is updated by the designer at E1's review.

Sources: [Hugging Face OAuth](https://huggingface.co/docs/hub/oauth) (device flow, `gated-repos`; read
2026-12-03), [RFC 8628](https://www.rfc-editor.org/rfc/rfc8628), WCAG 2.2 as linked. Unverified: the form of
the user code and of the verification address; the name with `gated-repos` alone (M5i).
