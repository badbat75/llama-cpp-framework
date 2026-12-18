# Brief 119: Read again in the New instance form (PLAN.md step 37)

The New instance form on the Overview (`fe/src/Instances.tsx`) reads the instance profile pool when it opens. When
that read fails, the field says so and offers no way out except closing and reopening the form, or reloading the
page. This brief adds a Read again there. Criteria are `NR119.N` (no test in `fe/src` or `fe/ux` uses that prefix).
**No new strings**: `read-again` ("Read again") exists.

## 0. What exists (read in the code; the reviewer confirmed the real page reaches it)

`readInstanceProfileIds` (~1113 to 1155) answers `{ failed, signIn }` on:

| Answer of `GET /api/profiles/instance` | Words shown (`pool.failed`) | Today |
|---|---|---|
| 401 | `session-ended-retry` | the words and **Sign in** (17c.5) |
| 403 revoked (`sessionRevoked`) | `session-revoked` | the words only |
| 503 `client-unavailable` (manager down or slow) | `api-client-unavailable` | the words only |
| any other non-2xx (502, 504...), a malformed body, a send failure | `instance-profiles-failed` | the words only |

There is also the **unreadable** case (~1341, 28 V2c.3): the pool has ids, but no row has a name to show. The field
says `instance-profiles-failed`.

The field (~1529 to 1556) shows `p` (no live role) with those words. Create stays `aria-disabled`, since nothing can
be picked. `readPoolAgain()` (~1348) already exists, but only two create refusals call it.

Neighbours, for consistency:
- the pages' Read again (`fe/src/ReadAgain.tsx`, 23 A9.2): a `.secondary` button after the failure, which moves the
  focus to the page's `h1` once the read answers;
- the names' Read again (`NamesFailed.tsx`, 28 V2b.1): the focus stays on the button until the read settles.

A Read again inside a form must not throw the focus to the page's `h1`: that would leave the form the user is
filling. So this one keeps the focus in the field, as the names' Read again keeps it on its button.

## 1. Criteria

**NR119.1 When it shows.** Inside the Instance profile field, right after the failure words, a `.secondary` button
`read-again` ("Read again"), `--space-2` under the words (the field's stack). It shows:
- for a 503, any other non-2xx, a malformed body, or a send failure;
- for the unreadable case.

It does **not** show for:
- **a 401:** Sign in is the way out, unchanged (17c.5);
- **a revoked session:** the words `session-revoked` stand alone. Reading again cannot help: the account must be added
  to the group `pai` again, and the words say so.

The read's answer therefore says whether a Read again is offered (for example `retry: boolean` beside `signIn`);
the shape is the coder's choice.

**NR119.2 The press.**
- The press sends `GET /api/profiles/instance` once, through the existing `readPoolAgain`.
- While the read runs:
  - the button stays where it is, with the focus, and is `aria-disabled="true"`;
  - a second press sends nothing;
  - the failure words stay on screen;
  - nothing else in the form changes. The Name the user typed and their other edits are kept.
- Rule: a Read again is an action outside a write, with its result in place
  ([3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input)).

**NR119.3 The answer.**
- **Success with a pickable pool:** the field shows the select as at a first successful open (hint, options, the
  first profile chosen as today). The focus moves to the select, the control that took the button's place
  ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order): a focused control that goes passes the focus to
  what replaces it). Create can act.
- **Failure again, or still unreadable:** the words of the new answer show (they may differ, for example
  `api-client-unavailable` then `instance-profiles-failed`), and the button is active again with the focus still on
  it.
- **A 401 or revoked answer to the Read again:** the NR119.1 rules for those answers apply. The button goes; for a
  401 the focus moves to Sign in, and for a revoked answer to the words' paragraph (`tabIndex=-1`), so it is not
  lost on `body`.

**NR119.4 What a screen reader hears.** The failure words' paragraph becomes `role="status"`, always mounted in the
failed branch. On the press it reads the loading words `instance-new-loading` (existing), then the answer's words.
Because its content changes, the outcome is announced even when the words are the same as before
([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)). On success the branch goes and the focus
lands on the select, whose label and value are read.

Visible text follows the same steps. While the read runs, the paragraph shows the loading words in place of the
failure. That is the visible proof that the press did something.

Note: `instance-new-loading` reads "Loading the server profiles…", but this field loads the *instance* profiles (an
older wording; its text is shown today at the form's first open too). Proposed, as one more criterion if the
coordinator agrees: **NR119.6** changes its value to "Loading the instance profiles…" (same key; check the tests that
pin the old text with `grep -rn "Loading the server profiles" fe/src fe/ux`).

**NR119.5 Layout.** At 320 and 1280 px, light, dark, and 200 % text:
- the button is a 40 px `.secondary` like every Read again, at the field's control column start;
- there is no sideways scroll;
- the form stays in view at its opening (brief 117: `revealForm` runs once the first read settles, failed or not).

The Read again's answer does not call `revealForm` again.

## 2. Tests

**Vitest, one behaviour each.**
- NR119.1: Read again shows for a 503, a 502, a malformed body, a send failure, and the unreadable case. It is
  absent for a 401 (Sign in shown) and for a revoked answer (words only).
- NR119.2: the press sends one GET, the button is `aria-disabled` while it runs, a second press sends nothing, and the
  Name typed is kept.
- NR119.3:
  - a success moves the focus to the select and makes Create active;
  - a second failure keeps the button with the focus and shows the new words;
  - a 401 on the Read again shows Sign in with the focus on it.
- NR119.4: the paragraph is `role="status"`, reads the loading words during the read, then the answer's words.

**UX check.** A new stub value `listread=down`: `GET /api/profiles/instance` answers 503
`{ "key": "client-unavailable", "args": [] }`. A new state `instances-new-pool-down`:
- `set: 'session=admin&listread=down'`, `hash: '#/'`;
- `open: { click: <the plus>, then: 'main form' }`;
- expects the words `api-client-unavailable` and the button `read-again` inside the form;
- probes `form-in-view` (brief 117) and a new `read-again-in-field`: the button is after the words in the same field,
  is 40 px high, sits at the control column's start (left within 1 px of the words' left), and nothing scrolls
  sideways.

The success path is not a UX state: it needs a read that fails then answers, which Vitest pins.

## Out of scope

- The Sign in path of a 401 (17c.5, unchanged).
- Any other form's failed read: the instance profile page's add form already has `NamesFailed`, and the create forms
  of the profile lists read nothing at open.
- New words: if the user wants the revoked case to say more than `session-revoked`, that is another slice.

## Files

- `fe/src/Instances.tsx`: `readInstanceProfileIds` (the retry flag), the field's failed branch, and the press.
- `fe/ux/stub.py`: `listread=down`.
- Tests:
  - a new `fe/src/NewInstanceReadAgain119.test.tsx`;
  - `fe/ux/check.js`: the probe and the state.

## fe/DESIGN.md at review

5.2 "Create form in place": a read the form needs that fails shows its words with Read again in the field (not for
a 401, which has Sign in, nor a revoked session). The focus stays on the button until the read answers, then goes to
the control that replaces it (brief 119).
