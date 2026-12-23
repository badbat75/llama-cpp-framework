# Brief 133: the switching figures and the session timeout as settings (steps 51 and 52)

Criteria are **133.n**; test names cite them so. The user's words (2026-12-23): "questi parametri possono essere configurabili nei settaggi
del gateway" and "il timeout della sessione autenticata anche deve essere configurabile". Designs: `ARCHITECTURE.md` "The session's idle
limit as a setting (ST)" and "The switching figures as settings (SW)".

**Two slices.** **133a** (Settings > System, the session timeout: 133.1 to .11) needs ST2. **133b** (Settings > Gateway, the nine figures:
133.12 to .30) needs SW1 for the wire and is deployed after SW2, SW3 and SW4, or its fields would save figures nobody obeys.

## 1. Choices and why

1. **No new component**: `DefaultBoxField` (`Field.tsx`). The way back to a default is its box, one per field, as everywhere.
2. **The default is in the box's label**: `default (15 min)`, visible while the field holds something else. On today's fields it is only in
   the hint, closed until asked. New fields only.
3. **Units a person thinks in.** Minutes where the everyday value is minutes: the minimum running time (120 s is shown and typed as `2`),
   the longest wait (900 s, `15`), the pause after a failure (600 s, `10`), the session. Seconds for the rest: 0 and 5 s have no minutes,
   and 340 to 510 s in whole minutes would leave three values. The hint of a long one says both (`670 s (11 min 10 s)`). Consequence: the page
   cannot type 90 s where it reads minutes; `pai` can, and the page keeps such a line (133.18).
4. **Four figures in sight, five folded** in a native `details`: the running time, the quiet time, the wait and how many may wait answer
   "why did my request wait, or get refused"; the other five matter when something fails.
5. **"Instance", not "engine"**, for what starts and stops (brief 127); engine is llama.cpp or Strata.

## 2. Slice 133a: Settings > System, "Session timeout"

`SaveSection` (id `settings-session`, name `web.session-idle`), after the models folder's section with its outside line, before Logs. The
row is taken as the other rows are: `{value, effective, reason, default}`, each a text or `null` (`"30"`, minutes). ST2 has not written it
in `api-contract.md` yet: it settles the shape there first.

- **133.1 The section.** `h2`, intro, one field "Sign out after" with the box `default (30 min)`, a numeric input and the unit `min`, then
  "Save session timeout". `SaveSection` gains what this needs and passes none of it for its two users of today: the hint, the numeric input
  with its unit, the box's text, the check of 133.3. With no line the box is ticked and the disabled input shows the row's `default`; else
  the line's number.
- **133.2 No row, no section** (an older manager): the page is as today, with no word about it. A malformed row fails the read as the other
  rows do.
- **133.3 The page's check**, before sending: empty takes `settings-error-empty`; anything but a whole number from 15 to 1440 takes
  `field-error-number` with 15 and 1440. The error is under the field, the focus on the input, nothing is sent.
- **133.4 The write**: `PUT /api/settings/web.session-idle`, `{value: "45", expected}`, `expected` as `SaveSection` sends it; a ticked box
  sends `""`.
- **133.5 Saved**: status `settings-session-saved` with the fresh `effective`. The page stays signed in: the Save has just used its session.
- **133.6 Refused** (422 `session-idle-invalid`, `[given, 15, 1440]`): `api-session-idle-invalid` under the field, the focus on the input,
  or on the box while it is ticked. Every other failure (401, 403, 409, 503, timeout, network) is `SaveSection`'s, unchanged.
- **133.7 A refused line in the file** (a `reason` with the same key): the Notice inside the field says `settings-session-refused`, the
  input holds the line as written, and the default is in use.
- **133.8 Above 60**: while the input holds a valid number above 60, typed or loaded, a Notice (`triangle-alert`) under the field says
  `settings-session-long`. It follows typing, is no live region, and is in the input's `aria-describedby` while it shows. It blocks nothing.
- **133.9 Two sections, one guard.** The page's unsaved-changes guard is on while **either** section is dirty: today one flag serves one
  section, and two sections writing it would clear each other. A sign-in as another user resets both (as `SettingsNetwork.tsx` does).
- **133.10 Each Save** leaves the other section's typed text, status and error alone.
- **133.11 Layout**: at 320 px the box, the input and `min` wrap inside the field with no sideways scroll; at 1280 px the Notice starts at
  the control column (inside the field: a full-width line, not beside the input).

**What a Save changes for other people**: everybody signed in, at once. A shorter time signs out the browsers already idle for longer, at
their next request; nobody else signs in again. The intro says it, so there is no confirmation.

| Key | English |
| --- | --- |
| `settings-session-title` | `Session timeout` |
| `settings-session-intro` | `How long a browser stays signed in without being used. A page left open that only updates itself does not count as use; a log window that follows does. A change counts at once, for everyone signed in: a shorter time signs out only the browsers already unused for longer.` |
| `settings-session-label` | `Sign out after` |
| `settings-session-hint` | `The time starts again at each action in the web UI. When it is over, the next action asks for the password; changes typed in a form are kept while you sign in.\nDefault: 30 min. From 15 to 1440 min (24 hours).\nIn pai: "pai node set session-idle".` |
| `settings-default-is` | `default ({0})` |
| `settings-session-save` | `Save session timeout` |
| `settings-session-saved` | `Saved: a browser is now signed out after {0} minutes without use.` |
| `settings-session-long` | `More than 60 minutes is for a network you trust: anyone who finds this browser open, or has copied its session, can manage the node for that long.` |
| `settings-session-refused` | `The session timeout in bff.ini ({0}) is not a whole number of minutes from {1} to {2}, so the default is used.` |
| `api-session-idle-invalid` | `Enter a whole number of minutes from {1} to {2} ({0} was refused).` |

**UX-check states** (the stub gets the row, a `reason` for it, a 422 and a conflict value): `settings-system-session` (default),
`settings-system-session-long` (480 typed), `settings-system-session-check` (5 typed, Save, error, focus), `settings-system-session-clash`,
`settings-system-session-refused` (133.7). The existing `settings-system*` states keep their pins (`count` is "at least").

**Existing tests.** None moves while the shared fixture (`fe/src/test/bff.ts`) has no such row: leave it out and give it in the new file.
`SettingsModelsDirSave65.test.tsx` ("Models folder ... then the Logs h2") thereby also pins 133.2.

## 3. Slice 133b: Settings > Gateway, "Switching between instances"

A group in `GatewayBindSection`, after the keepalive line and before `.section-end`: an `h3`, an intro, four fields, a `details` with five.

| Order | Member | Label | Field unit | Range typed | Default shown | Id `gateway-settings-` |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `switchStay` | Minimum running time | min | 0 to 1440 | 2 min | `switch-stay` |
| 2 | `switchIdle` | Quiet time after the last answer | s | 0 to 3600 | 0 s | `switch-idle` |
| 3 | `switchWait` | Longest wait for an instance | min | 1 to 60 | 15 min | `switch-wait` |
| 4 | `switchHeld` | Requests waiting for an instance | requests | 1 to 256 | 16 requests | `switch-held` |
| 5 | `switchCooling` | Pause after a failed start | min | 1 to 1440 | 10 min | `switch-cooling` |
| 6 | `switchClose` | Last check before a stop | s | 5 to 60 | 5 s | `switch-close` |
| 7 | `switchStop` | Time limit to stop | s | 340 to 510 | 340 s | `switch-stop` |
| 8 | `switchStart` | Time limit to start | s | 60 to 670 | 670 s | `switch-start` |
| 9 | `switchRetryAfter` | Retry advice to clients | s | 1 to 3600 | 30 s | `switch-retry-after` |

The row carries no default: the page holds them beside its bounds, as it does the bounds of the older figures.

- **133.12 The read.** The nine join `figuresOf` (`{value, effective}`, a digits string read as its number); one missing or malformed fails
  the page's read, as the older members do (the page ships with its bff, which always sends them).
- **133.13 The group**: the `h3`, the intro, fields 1 to 4, then `details#gateway-settings-switch-more` with 5 to 9. Each field is a
  `DefaultBoxField` with its About hint, the box labelled `default (<figure and unit>)`.
- **133.14 Ticking the box shows the default**, not the figure in use: over a line of 5 min the disabled input reads `2`. (The older fields
  show the figure in use: section 5.)
- **133.15 The fold** is closed at arrival when none of the five has a line in the file, open when one has: a changed figure is never
  hidden. After that only the person closes it. Its content stays in the document while closed: typed values stay and are sent.
- **133.16 An error or a clash in a folded field opens the fold** before the focus moves to the field.
- **133.17 Minutes to seconds**: `2` in a minutes field sends `120`; `0` sends `0` (field 1 only). In every comparison (dirty, clash, the
  base after a write) minutes and seconds never meet unconverted, as the stickiness does today.
- **133.18 A line of no whole minutes** (90 s, from `pai` or by hand) in fields 1, 3 and 5: the input shows the nearest minute, never 0 for
  a line above 0, and the line `settings-gateway-affinity-ttl-exact` (reused) under the field names the seconds while it is untouched. A
  Save of other fields does not send it; typing in the field makes it dirty, even with the number it showed.
- **133.19 The page's checks** (`field-error-required`, `field-error-number`, in the field's own unit) run after the keepalive ones, in the
  table's order, with the section's alert `save-invalid` and the focus on the first failing field.
- **133.20 The one Save** sends only what changed, by the members above in seconds, `null` for a ticked box over a line.
- **133.21 A Save of these alone restarts nothing**, and says so. While the gateway runs and only these are dirty, the button reads "Save
  gateway settings" and the note before it (same id, still in its `aria-describedby`) reads `settings-gateway-switch-save-note`. With any
  other field dirty too, or nothing dirty, both are as today ("Save and restart gateway").
- **133.22 Saved**: with a running gateway and only these sent, the status is `settings-gateway-switch-saved`. Else today's two texts.
- **133.23 Refused** (422 `gateway-switch-invalid`, `[member, lowest, highest, given]`, seconds): `api-gateway-switch-invalid` under the
  member's field, `{0}` lowest, `{1}` highest, `{2}` given, each with its unit (`s`, or the word requests): said in the server's seconds in
  a minutes field too. An unknown member falls to the alert (`api-other`).
- **133.24 A 409** treats the nine as the other figures: read again, a clash line under an edited field whose line changed elsewhere, its
  value in the field's unit (`5 min`; `90 s` when not whole), the alert naming the labels.
- **133.25 The wait is too short**: after field 3, while fields 1 to 3 are readable and the running time or the quiet time is **longer**
  than the wait (compared in seconds; equal is not), a Notice says `settings-gateway-switch-short-wait` with the labels concerned joined by
  a comma. It follows typing, is no live region, is in the `aria-describedby` of fields 1, 2 and 3 while it shows, and blocks nothing.
- **133.26 The rest of the section is unchanged**, but for the public address confirm (66 BC.8): on every Save of the page it asks only when
  the address (Bind or Port) itself changed. A Save of figures alone never asks.
- **133.27 Layout, 1280 px**: the group's fields sit in the section's columns, inside the `details` too; the Notice and the exact line start
  at the control column, also when both follow field 3 (today's rule reaches only the first line after a fieldset). The `h3` has `--space-5`
  above it (its margin is 0 today), the `summary` `--space-4`.
- **133.28 Layout, 320 px and 200 % text**: no sideways scroll; `default (16)` (a count, no unit) stays beside its box or wraps under its own first
  word, never under the box; the `summary` is a target of at least 24 px.
- **133.29 The intro of the section** names switching (changed text below).
- **133.30 Three texts elsewhere stop saying "2 minutes" and "15 minutes"**, which this slice can make false: the keys marked *changed*.
  Their pages do not read the figures: the text names where they are set.

**What a Save changes for other people.** Nothing restarts and no answer is cut, but the figures count within 5 s, also for a switch under
way and for requests already waiting: a shorter wait turns away at once those that waited longer, a shorter start limit ends a load past it.
A lower number of waiting requests turns away only new ones. The group's intro says so; no confirmation.

| Key | English |
| --- | --- |
| `settings-gateway-switch-title` | `Switching between instances` |
| `settings-gateway-switch-intro` | `When the gateway may stop one instance to start another that a client asked for, and how long clients wait. It concerns only the instances that take turns or start on request (On request, on an instance's page). Changing these restarts nothing: they count within 5 seconds, also for requests already waiting.` |
| `settings-gateway-switch-stay` | `Minimum running time` |
| `settings-gateway-switch-stay-hint` | `How long an instance runs, once started, before a request for another may stop it. A longer time means fewer switches and longer waits; with 0 it can be stopped as soon as it has nothing to answer.\nDefault: 2 min. From 0 to 1440 min (24 hours).` |
| `settings-gateway-switch-idle` | `Quiet time after the last answer` |
| `settings-gateway-switch-idle-hint` | `How long an instance must have had nothing to answer before it is stopped for another. Raise it if conversations with short pauses lose their instance; the other clients then wait that much longer.\nDefault: 0 s, stopped as soon as it has finished. From 0 to 3600 s (1 hour).` |
| `settings-gateway-switch-wait` | `Longest wait for an instance` |
| `settings-gateway-switch-wait-hint` | `How long a request waits for its instance, from its arrival: until the running one has finished, has stopped, and the other has loaded its model. Then its client is told to try again later (503).\nDefault: 15 min. From 1 to 60 min.` |
| `settings-gateway-switch-held` | `Requests waiting for an instance` |
| `settings-gateway-switch-held-hint` | `How many requests may wait for an instance to start. One more is refused at once (429). Each keeps its whole body in memory, up to the Body size limit, on top of the memory shown above.\nDefault: 16. From 1 to 256.` |
| `settings-gateway-switch-more` | `Rarely changed: failures and time limits` |
| `settings-gateway-switch-cooling` | `Pause after a failed start` |
| `settings-gateway-switch-cooling-hint` | `After an instance failed to start for a request, how long before a request may try it again. Until then its clients are refused at once. You can still start it yourself.\nDefault: 10 min. From 1 to 1440 min (24 hours).` |
| `settings-gateway-switch-close` | `Last check before a stop` |
| `settings-gateway-switch-close-hint` | `Before an instance is stopped, new requests for it are held while the server checks that it has really finished. If that is not sure within this time, it is not stopped and the server tries again later.\nDefault: 5 s, enough for most. From 5 to 60 s.` |
| `settings-gateway-switch-stop` | `Time limit to stop` |
| `settings-gateway-switch-stop-hint` | `How long to wait for the running instance to stop before the switch counts as failed. A stop can take minutes when the instance saves its conversations.\nDefault: 340 s (5 min 40 s). From 340 to 510 s (8 min 30 s).` |
| `settings-gateway-switch-start` | `Time limit to start` |
| `settings-gateway-switch-start-hint` | `How long the new instance may take to load its model. Past it the load is stopped and the previous instance starts again, so a model that loads more slowly can never be started by a request.\nDefault: 670 s (11 min 10 s), the longest. From 60 s.` |
| `settings-gateway-switch-retry-after` | `Retry advice to clients` |
| `settings-gateway-switch-retry-after-hint` | `When a request is turned away and the server cannot tell when to come back, the client is advised to try again after this time (the Retry-After header). Not every client follows it.\nDefault: 30 s. From 1 to 3600 s (1 hour).` |
| `settings-gateway-switch-short-wait` | `Longer than the longest wait: {0}. A request can then be turned away before its instance starts, and its client has to ask again.` |
| `settings-gateway-switch-save-note` | `Only switching settings changed: saving does not restart the gateway.` |
| `settings-gateway-switch-saved` | `Saved: in use within 5 seconds. Nothing was restarted.` |
| `api-gateway-switch-invalid` | `The server accepts from {0} to {1} ({2} was refused).` |
| `settings-gateway-settings-intro` (*changed*) | `Where the gateway listens, how many requests it takes on, how long it keeps a conversation on one instance, how it keeps idle connections alive and how it switches between instances. One Save writes them together.` |
| `switching-when-idle` (*changed*) | `A client asked for {0}: this instance stops once it has finished answering, after the times set in Settings > Gateway.` |
| `on-request-effect-wait` (*changed*) | `The running instance first finishes what it is answering, and runs for a minimum time. A request for another waits for a limited time, then the client is told to try again later; steady use can cause that. Both times are set in Settings > Gateway.` |
| `on-request-turns-hint` (*changed*, two sentences) | `... it runs for at least the time set in Settings > Gateway (2 minutes by default), and goes on ...` and `The new request waits for a limited time, set there too (15 minutes by default), then its client is told to try again later.` |

**UX-check states** (the stub's row gets the nine members in every read, a `gwrow=switch`, a `gqput=switch`, and the nine in both lists of
stored members): `settings-gateway-switching` (defaults, fold closed), `settings-gateway-switching-set` (`gwrow=switch`: stay 90 s, wait 60
s, retry 60 s: exact line, Notice and fold open), `settings-gateway-switching-live` (running, stay edited: verb, note, then the saved
status), `settings-gateway-switching-check` (a bad figure typed in the fold, the fold closed, Save: open, error, focus),
`settings-gateway-switching-refused`.

**Existing tests that move.**
- `fe/src/test/bff.ts` `gatewayRow()`: the nine members at their defaults, or every Gateway test fails at the read (133.12).
- `SettingsGatewayLimits68.test.tsx` (~848) and `SettingsGatewayTtl75.test.tsx` (~605): the section intro's literal text.
- Any test that walks the section's fields to its end. The "2 minutes" tests go by the keys and stay.

## 4. Accessibility (both slices)

- Labels, units and defaults are text tied to the control (SC 1.3.1, 3.3.2, 4.1.2); errors name the range (3.3.1, 3.3.3).
- Focus follows the page: box, input, About, field by field. `summary` is one Tab stop, Enter or Space toggles it, closed content is not
  reached (2.1.1, 2.4.3). The Save button's text changes while typing without moving the focus (3.2.2).
- A screen reader hears the status after a Save and the error or alert after a refusal (4.1.3); the Notices of 133.8 and 133.25 are read as
  descriptions. They carry an icon and words, never colour alone (1.4.1). Targets 24 px (2.5.8), reflow at 320 px (1.4.10), text at 200 %
  (1.4.4).
- The session timeout itself helps SC 2.2.1: a limit adjustable to at least ten times its default; 1440 is 48 times.

## 5. Left out

- A countdown before the session ends, a "never" (`ARCHITECTURE.md` ST); a button that resets all nine.
- The default in the box's label, and shown on ticking, for the **older** Gateway fields: they show the figure in use when ticked over a
  line, which reads as the default and is not. Worth a slice of its own: it moves pins of briefs 68, 75 and 77.
- The memory line counting the waiting requests: today it says "at most" and leaves them out; at 256 x 32 MiB they are 8 GiB more. The hint
  says it; the line itself is the next improvement here.

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/; SC 2.2.1, https://www.w3.org/WAI/WCAG22/Understanding/timing-adjustable.html.
