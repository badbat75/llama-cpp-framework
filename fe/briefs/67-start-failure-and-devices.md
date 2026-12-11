# Brief 67: a start that fails says why, and the entry's GPUs follow the server profile (slices BLs5 and DV2)

Two web slices from the designs of 2026-12-11 in `ARCHITECTURE.md`:

- **BLs5** ("BLs: a start that fails at once is reported as failed", with the user's three decisions):
  Start and Restart answer at once; the instance reads Starting, then Running, or Failed with a
  reason. On 2026-12-11 the user clicked Start four times and saw nothing while the engine died
  200 ms after each start (`couldn't bind HTTP server socket, hostname: ::, port: 8580`).
- **DV2** ("DV: a server profile's `Devices` overrides each model's `device` unseen", option (a) and
  both decisions): the server profile's `Devices` is the set each model may use and the default of a
  model that checks none; a pin saved outside the set renders as the set and is flagged.

Grounded in:
- `ARCHITECTURE.md` BLs, Design 3 to 6 (`starting` from the queued job, `UnitFailure`, the rows'
  `failure`, the 600 s `wait-ready` deadline and `TimeoutStartSec=11min` as the bounds of `starting`)
  and DV, Design (a) 1 to 4.
- The page as built: `fe/src/run.ts` (`settledText`, `inactiveIn`, `failureText`),
  `fe/src/InstancePage.tsx` (the polls: `IDLE_MS` 5 s, `ACTION_MS` 1 s, `ACTION_LIMIT_MS` 60 s,
  `ACTION_LIMIT_STOP_MS` 360 s; the state line ~470, the run status and alert ~533),
  `fe/src/Instances.tsx` (`instanceOf` ~205, `Tile` ~630 with its one fresh read, `RunButtons` ~770),
  `fe/src/StateBadge.tsx`, `fe/src/InstanceProfileModelEntry.tsx` (`readServerDevices` ~245,
  `limitedProbe` ~262, the GPU handlers ~903-939), `fe/src/GpuSplit.tsx` (`GpuFieldset` ~566,
  `GpuRowItem`'s "(not detected)" ~927), `fe/src/EntryCards.tsx` (the intro naming the server
  profile), `fe/src/ServerForm.tsx` (Devices).
- `fe/DESIGN.md` 5.2 (State badge, Action feedback, Tile, Notice, GPU list, Value list's wrapping
  rules), 6 (Action running, Live state), 7, 8.
- `pai` for the same task (`ARCHITECTURE.md` BLs Design 5): `pai server start` answers at once and
  says the instance is starting; `pai server status` shows `failed` with the reason. The web shows the
  same three states and the same reason; it differs on purpose only in not naming the instance inside
  the reason (the page and the tile already show the name beside it).

Criterion ids: `67 SF.n` (BLs5), `67 DV.n` (DV2), `67 DB.n` (DV2b, Part C), `67 SC.n` and `67 SD.n` (BLs5c and BLs5d, Part D) and `67 DC.n` (DV2c, Part E).

---

## Part A: BLs5, the start that fails

### A1. What the bff answers (asked of BLs4; see "What the bff and manager design must add")

`GET /api/instances` rows gain `failure`, `null` unless the row's `state` is `failed`. This brief
assumes the reason's own key, flat, as every `{key, args}` of the contract:

| `failure.key` | `args` | What the page shows after "Reason: " |
| --- | --- | --- |
| `instance-failed-line` | `[line]` | the line as data, `span.mono` (the engine's first error line, at most 300 characters, control characters removed by the manager) |
| `instance-failed-exit-code` | `[code]` | `api-instance-failed-exit-code` |
| `instance-failed-signal` | `[signal]` | `api-instance-failed-signal` |
| `instance-failed-timeout` | `[]` | `api-instance-failed-timeout` |
| `instance-failed-other` | `[result]` | `api-instance-failed-other` |

Anything else (missing, `null`, not an object, an unknown key, `args` not an array of strings) is
`null`: the page then shows no reason line and falls back to today's `run-ended-failed` ("Its log on
the server says why"). `POST .../start|restart|stop` keep answering 204 at once.

### A2. What the user sees

**The instance page.** The state line stays as it is ("State: Starting", "State: Running",
"State: Failed", with the State badge's shape). When the state is Failed and `failure` is not null,
a reason line follows the state line at once, before the stale-state line (brief 63) and the unfit
Notice:

    (x) State: Failed
    Reason: srv start: couldn't bind HTTP server socket, hostname: ::, port: 8580
    [Start] [Stop] [Restart]
    llama-server failed.

- The reason line is `p.instance-failure`, body colour, no icon (the badge's cross already marks the
  state; one Notice per instance is the unfit one, `fe/DESIGN.md` 5.2 Notice), the whole text shown,
  never cut, no tooltip. It wraps at the line breaker's own breaks, and an unbroken run (a path) breaks
  anywhere as a last resort: `overflow-wrap: anywhere; min-width: 0` on the paragraph (the item may sit
  in a flex column, where `break-word` leaves the min-content at the longest word: playbook pitfall).
  The line is engine output, so it is `span.mono`; a keyed reason is body font.
- It is not a live region: a state change nobody asked for is shown, not announced (`fe/DESIGN.md`
  5.2 State badge). The outcome of the user's own click is announced by the run alert (below).
- It stays as long as the list says Failed with a reason: across reloads, visits and sign-ins, and for
  a crash an hour after the start alike. It goes when a read says anything else (the next Start resets
  the unit, so the read right after reads Starting). From a click on Start or Restart until that run's
  outcome, the page hides it even while a read still says Failed, so an old reason never reads as the
  new run's (it shows again with the outcome, filled from the read that settled it).

**The run, step by step (page).** Click Start: Start, Stop and Restart turn `aria-disabled`, the
status reads `run-starting` "Starting llama-server…" (as today). The 204 comes at once; the page
reads every 1 s (`ACTION_MS`). Starting (`activating`) and Stopping (`deactivating`) never settle a
Start or Restart (today's `settledText`, pinned). Then:
- Running: status `run-started` / `run-restarted` (as today).
- Failed: the status line empties and the run alert (`p.run-alert`, `role="alert"`) reads
  `run-failed` "llama-server failed." followed by a visually hidden copy of the reason sentence
  (`instance-failure` filled, as on the line above), so a screen reader hears the reason with the
  outcome and the eye reads it once, under the state. With `failure` null the alert reads
  `run-ended-failed`, as today.
- Neither within 60 s: status `run-timeout` (as today; the idle poll continues and the state keeps
  updating). A normal router start takes 2.0 s on this node (`ARCHITECTURE.md` BLs "What was seen"),
  so the 60 s is the outlier's.

**The Overview tile.** The same reason line, `p.tile-failure`, right after the tile's head row (name
and badge) and before the engine line and the unfit Notice, so the reason sits by the state it
explains. Same text, same wrapping, whole (a 300-character line at 320 px is about ten lines: rare,
and the user needs it whole more than a tidy row; question 3).

**The tile follows its own run (changed on purpose).** Today the Overview settles a run on one fresh
read (1c.41) and, finding Starting, says `run-requested` "Sent… open the instance page to follow it".
With Start answering at once that read always finds Starting, so the tile would never show Failed: the
user's very complaint. The tile now follows its own run as the page does: after the 204 it reads the
shared list every 1 s, single flight, until `settledText` gives an outcome or the deadline (60 s for
Start, 360 s for Stop and Restart) passes; the outcome is the page's (status for success, the alert of
the failed run with the hidden reason); at the deadline the status reads `run-requested` with
`run-open-page` (today's text). The reads stop when the tile unmounts. The Overview still has no idle
poll: this is an action poll, the same read the instance page polls (it leaves the session's idle
deadline, `fe/DESIGN.md` 6 Live state). Each read redraws every tile from the shared store.

**What the verbs offer.**

| State | Start | Stop | Restart |
| --- | --- | --- | --- |
| Starting | inactive | **active** (BLs5b; today inactive) | inactive |
| Running | inactive | active | active |
| Stopping | inactive | inactive | inactive |
| Failed | active | inactive | inactive |
| Stopped | active | inactive | inactive |

Stop while Starting (BLs5b): a start can now last up to the 600 s `wait-ready` deadline when the
engine never becomes ready, and nothing else ends it from the web. systemd's `StopUnit` in mode
`replace` replaces the queued start job (org.freedesktop.systemd1(5), `StartUnit` and `StopUnit`,
https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html). On Windows a
stop during `SERVICE_START_PENDING` is unverified (`ARCHITECTURE.md` BLs Design 7; CI checks it).
While the page or tile follows its own Start or Restart and the latest read says Starting, Stop is
the one verb not held by `busy`; clicking it ends the start's follow with no outcome text for the
start, the status reads `run-stopping`, and the stop is followed as today (360 s).

**Focus.** Nothing moves the focus at any step: the pressed verb keeps it from the click to the
outcome (`aria-disabled`, never `disabled`, so it stays focusable and is not dropped to `body`), and
after Failed, Tab order is unchanged. No scroll.

### A3. Strings (`fe/src/strings/en_US.json`)

| Key | English | Note |
| --- | --- | --- |
| `instance-failure` | `Reason: {0}` | `{0}` the line (`span.mono`, the string split on `{0}` as `Field.tsx` does) or a keyed reason's text |
| `api-instance-failed-exit-code` | `llama-server exited with code {0}.` | `cli.toml`'s `instance-failed-exit-code` should say the same |
| `api-instance-failed-signal` | `llama-server was ended by signal {0}.` | likewise |
| `api-instance-failed-timeout` | `llama-server did not become ready in time.` | likewise |
| `api-instance-failed-other` | `The service ended the run with result {0}.` | `{0}` systemd's `Result` as sent (`oom-kill`, `start-limit-hit`); "service", not "systemd", since Windows sends one too |
| `run-failed` | `llama-server failed.` | the visible alert text of a failed run with a reason |

Kept: `run-ended-failed` (the fallback with no reason), `instance-state-activating` "Starting",
`run-starting`, `run-timeout`, `run-requested`, `run-open-page`, `run-stopping`. No key removed.

### A4. Accessibility

- The outcome of the user's click is announced: success in the status line (`role="status"`), failure
  in the alert (`role="alert"`, rendered with its text), with the reason in it
  ([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages); `fe/DESIGN.md` 8: errors
  after an action as `role="alert"`). A failure the user did not cause (a crash later) is shown, not
  announced (State badge rule).
- The failure is said in words ("Failed", "Reason: ..."), never by colour alone
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)), and names what went wrong
  ([3.3.1 Error Identification](https://www.w3.org/TR/WCAG22/#error-identification)).
- The reason line is a paragraph in reading order after the state it qualifies
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)).
- No sideways scroll at 320 px with the longest reason, and no clipping at 200 % text or with the
  1.4.12 spacing ([1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow),
  [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text),
  [1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing)).
- Focus stays where the user put it ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order),
  [3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input)).

### A5. Acceptance criteria, BLs5a (prefix `67 SF.`)

1. **67 SF.1** `instanceOf` reads `failure` into `Instance.failure`: the five keys of A1 with `args`
   an array of strings become `{key, args}`; anything else, and any row whose `state` is not
   `failed`, is `null`.
2. **67 SF.2** The instance page, a row `failed` with `instance-failed-line`
   `["srv start: couldn't bind HTTP server socket, hostname: ::, port: 8580"]`: a `p.instance-failure`
   right after the state paragraph and before the stale-state region reads
   `Reason: srv start: couldn't bind ...` with the line inside a `span.mono`; it has no `role` and no
   `aria-live`. With each keyed reason it reads `Reason: ` plus the `api-instance-failed-*` text
   filled, no `span.mono`. A row `failed` with `failure` null, or any other state, has no
   `p.instance-failure`.
3. **67 SF.3** The Overview tile of the same row has `p.tile-failure` with the same text, the next
   sibling of `.tile-head`, before the engine line and the unfit Notice.
4. **67 SF.4** Settling (pins today's rule, now on a 204 that comes at once): after Start's 204 the
   reads answer `activating`, `activating`, `active`: the status stays `run-starting` and all three
   verbs `aria-disabled` until the third read, then `run-started`. The same with `deactivating`
   before `active` for Restart.
5. **67 SF.5** A Start whose reads answer `activating` then `failed` with a line: the status line is
   empty; one `role="alert"` reads `run-failed` and contains a `.visually-hidden` element whose text
   is `instance-failure` filled with the line; the accessible text of the alert is both, in that
   order. With `failure` null the alert reads `run-ended-failed`, no hidden element. (Amends
   `RunControls.test.tsx` 1c.42a, which expects `run-ended-failed` in the status line.)
6. **67 SF.6** Focus: from the click to the Failed outcome `document.activeElement` is the pressed
   verb; no element gets `disabled`; after Failed, Start is active and Stop and Restart are
   `aria-disabled`.
7. **67 SF.7** The old reason: on a page showing Failed with reason A, a click on Start hides
   `p.instance-failure` at once, while the next read still answers `failed` with A; when a read
   settles the run as `failed` with reason B, the line shows B.
8. **67 SF.8** The tile follows its run: after Start's 204 the tile sends one `GET /api/instances` per
   1 s, never two at once, while the answers say `activating`; at `failed` with a line it shows the
   SF.5 alert in the tile and the SF.3 line, and sends no more reads in the next 10 s; at `active` its
   status reads `run-started`. (Amends `OverviewRun.test.tsx`'s "24 A1.2 D2" test, where one
   `activating` read now leads to more reads, and keeps "no poll of its own" after the outcome.)
9. **67 SF.9** The tile's deadline: answers that stay `activating` for 60 s after the 204 end the
   follow with the status `run-requested` and its `run-open-page` link, and no read after it; the
   tile's reads stop when the Overview is left (no read after unmount).
10. **67 SF.10** Strings: the six keys of A3 exist with that English; `strings.test.ts` stays green
    (every key used, every used key present).
11. **67 SF.11** Wrapping: a reason line of 300 characters holding a 120-character run with no break
    point leaves no sideways scroll at 320 px on the page and on the tile (the UX check's own test,
    SF.12); `p.instance-failure` and `p.tile-failure` compute `overflow-wrap: anywhere` and
    `min-width: 0px`.
12. **67 SF.12** The UX check (`fe/ux/check.js`) gains three states, the stub (`fe/ux/stub.py`) a knob
    `failure=line|long|code` that adds `failure` to the `default` row (with `inst=failed`):
    `instance-failed` (`inst=failed&failure=line`, `#/instances/default`: `p.instance-failure`
    containing `span.mono` with the bind line), `instance-failed-long` (`failure=long`: the 300
    characters of SF.11; the check's sideways-scroll test is the assertion) and `overview-failed`
    (`inst=failed&failure=code`, `#/`: `li.tile p.tile-failure` with the exit-code text filled with
    `1`). All pass axe-core in both themes and three engines.

### A6. Acceptance criteria, BLs5b (prefix `67 SF.`, after BLs5a)

13. **67 SF.13** `inactiveIn('activating', 'stop')` is false; Start and Restart stay inactive while
    Starting; every other cell of the A2 table is unchanged (page and tile alike).
14. **67 SF.14** While the page follows its own Start and the latest read says `activating`, Stop is
    not `aria-disabled` (Start and Restart are); a click sends `POST .../stop`, the status reads
    `run-stopping`, no `run-started` or `run-failed` appears for the start, and the stop settles as
    today (`run-stopped` at `inactive`). The tile does the same.
15. **67 SF.15** Before the first read after the start's 204, Stop follows the state shown (for a
    page that showed Stopped: `aria-disabled`), so a click cannot race the start's own POST.

### A7. Out of scope (BLs5)

- Any port check before a start (decision 3: the engine's line says "port in use").
- The end of each start in the manager's log of who acted (open question 1 of the design).
- A log viewer or a link to the journal; the reason is the one line.
- The node page and the Settings > Gateway state words (no instance failure there).
- Windows' own start path (BLs6); the page reads the same rows there.

---

## Part B: DV2, the entry's GPUs and the server profile's set

### B1. What the page already reads

The entry page reads the server profile's document beside the entry (`readServerDevices`): an array
of ids, the profile naming none (`[]`), or `null` when the read fails. `limitedProbe` already lists
only the server profile's GPUs. Four cases follow; `none` is the server profile's "No GPU (CPU
only)" (`server-devices-none`), the value `none` in any case:

| Server profile `Devices` | Case |
| --- | --- |
| one or more GPU ids | **set** |
| unset (`[]`) | **all** |
| `none` | **cpu** |
| read failed (`null`) | **unknown** |

### B2. What the user sees

Inside the GPUs fieldset of the GPU distribution card, after the probe's own lines (Detecting, failed,
as of) and before the rows:

- **No GPU checked** (the draft's `device` empty): a `p.muted` default line says what the model gets
  instead of the old "let llama.cpp choose":
  - set: `instance-profile-entry-gpu-default-set` "No GPU checked: this model uses the server
    profile's GPUs, {0}." with `{0}` the ids in the server profile's order, joined by `, `;
  - all: `instance-profile-entry-gpu-default-all` "No GPU checked: llama.cpp uses every GPU it finds
    on this node.";
  - cpu: `instance-profile-entry-gpu-default-cpu` "The server profile runs on the CPU only, so this
    model does too.";
  - unknown: no line (the page cannot say).
- **A checked GPU outside the set** (set or cpu; a pin saved before DV1, or one re-checked): its row's
  label ends `instance-profile-entry-gpu-outside` "(not among the server profile's GPUs)" in place
  of "(not detected)", and a Notice (`triangle-alert`, inside the fieldset, `fieldset.field > .notice`
  as `fe/DESIGN.md` 5.2 places one) says what runs and what to do:
  - set: `instance-profile-entry-gpu-outside-note` "{0}: not among the server profile's GPUs, so this
    model runs on {1} instead. Uncheck {0} before saving." (`{0}` the outside ids, `{1}` the set, each
    joined by `, `);
  - cpu: `instance-profile-entry-gpu-outside-note-cpu` "{0}: the server profile runs on the CPU only,
    so this model does too. Uncheck {0} before saving."
  The row stays checkable so it can be unchecked (GD1.8 keeps it in place until the next read). The
  Notice goes, silently, once no checked id is outside. A save that keeps it is refused by the manager
  with `model-profile-device-outside`, shown on the fieldset as today (`api-model-profile-device-outside`,
  the checked rows `aria-invalid`).
- Unknown: no outside mark (the page cannot judge), as today.

The card's About text drops "Check nothing to let llama.cpp choose", now wrong whenever the server
profile sets `Devices`; the server profile page's GPUs hint says the new meaning.

### B3. Strings

| Key | English |
| --- | --- |
| `instance-profile-entry-gpu-default-set` | `No GPU checked: this model uses the server profile's GPUs, {0}.` |
| `instance-profile-entry-gpu-default-all` | `No GPU checked: llama.cpp uses every GPU it finds on this node.` |
| `instance-profile-entry-gpu-default-cpu` | `The server profile runs on the CPU only, so this model does too.` |
| `instance-profile-entry-gpu-outside` | `(not among the server profile's GPUs)` |
| `instance-profile-entry-gpu-outside-note` | `{0}: not among the server profile's GPUs, so this model runs on {1} instead. Uncheck {0} before saving.` |
| `instance-profile-entry-gpu-outside-note-cpu` | `{0}: the server profile runs on the CPU only, so this model does too. Uncheck {0} before saving.` |
| `model-profile-gpu-distribution-about` (changed) | its first sentence "Check nothing to let llama.cpp choose." becomes "Check nothing to use every GPU the server profile allows." The rest unchanged. |
| `server-devices-hint` (changed) | `The GPUs that instances running this server profile may use. A model's entry can check some of them; a model that checks none uses all of these, in this order.` |

### B4. Accessibility

- The default line and the outside Notice are part of the GPUs group's description: their ids join the
  fieldset's `aria-describedby` (with the changed and elsewhere ids it carries), so entering the group
  says them ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [3.3.2 Labels or Instructions](https://www.w3.org/TR/WCAG22/#labels-or-instructions)). Neither is a
  live region: they follow the user's own checkbox, whose new state is what the reader announces.
- The outside state is said in words on the row and in the Notice, not by colour or icon alone
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)); the Notice names the fix
  ([3.3.3 Error Suggestion](https://www.w3.org/TR/WCAG22/#error-suggestion)).
- Ids in the sentences wrap as the Notice's `overflow-wrap: anywhere` allows
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

### B5. Acceptance criteria, DV2 (prefix `67 DV.`)

1. **67 DV.1** set (`Devices` `ROCm0,ROCm1`), entry with no `device`: the GPUs fieldset holds one
   `p.muted` reading `instance-profile-entry-gpu-default-set` filled with `ROCm0, ROCm1`, before the
   rows' list; checking a row removes it; unchecking every row brings it back.
2. **67 DV.2** all (`Devices` unset): the line reads `instance-profile-entry-gpu-default-all`; cpu
   (`Devices` `none`, or `NONE`): `instance-profile-entry-gpu-default-cpu`; unknown (the server
   profile read answers 503): no default line.
3. **67 DV.3** The default line's id is in the fieldset's `aria-describedby`, beside the changed and
   elsewhere ids when those show; the line has no `role` and no `aria-live`.
4. **67 DV.4** set `ROCm0,ROCm1`, entry `device = CUDA0,ROCm0` (the probe listing CUDA0): the CUDA0
   row's label ends `instance-profile-entry-gpu-outside`, not `model-profile-gpu-not-detected`; the
   ROCm0 row has neither. The CUDA0 box is checked and can be unchecked.
5. **67 DV.5** Same entry: one `p.notice` inside the fieldset, before the rows' list, reads
   `instance-profile-entry-gpu-outside-note` filled with `CUDA0` and `ROCm0, ROCm1`; its id is in the
   fieldset's `aria-describedby`. Unchecking CUDA0 removes it (no alert, focus stays on the box);
   checking it again brings it back. cpu with `device = ROCm0`: the `-cpu` note with `ROCm0`.
6. **67 DV.6** Same entry, Save with CUDA0 checked and the manager answering 422
   `model-profile-device-outside`: the fieldset shows `api-model-profile-device-outside` filled as
   today and the Notice stays; no request is blocked by the page.
7. **67 DV.7** unknown: no row carries the outside suffix and no Notice shows, whatever `device` holds.
8. **67 DV.8** Strings: the six new keys and the two changed texts of B3; the server profile page's
   GPUs field shows the new `server-devices-hint`.
9. **67 DV.9** The UX check gains `instance-profile-entry-devices-outside` (`devices=pick`: the
   server profile `ROCm0,Gone0`, the entry `CUDA0,ROCm0`; expect `fieldset p.notice` with the
   outside note's text up to its first `{0}` replaced by `CUDA0`) and `instance-profile-entry-gpu-default`
   (`devices=pick&edevice=none`, a new stub knob dropping the entry's `device`, `split-mode` and
   `tensor-split`; expect the default line filled with `ROCm0, Gone0`). Both pass axe-core and the
   320 px no-sideways-scroll test.

### B6. Out of scope (DV2)

- The other device selects of the entry (`device-draft`, `mmproj-device`) and the Tensor placement
  rules: the design bounds `device` only.
- A client check that blocks Save while an outside GPU is checked (the manager judges; the Notice
  says what to do first).
- The model profile page (it has no placement card since IP5) and `pai`, which has no entry editor.
- The docs (DV3).

## Part C: DV2b, what the GPUs fieldset says once the pin is outside

From the designer's DV2 review (2026-12-11), its six points decided while the user was away. Criterion
ids `67 DB.n`; the prefix is not used in `fe/src` today.

### C1. What runs, as committed (the facts the texts must match)

- **The render drops the whole pin.** `with_devices` (`crates/manager/src/manager/service.rs` ~8877)
  keeps a model's `device` only when no entry of it is outside `Devices`; otherwise the model gets
  `Devices` itself, the inside ids of the pin included. So with `Devices = ROCm0,ROCm1` and
  `device = CUDA0,ROCm0` the model runs on ROCm0 and ROCm1; with `Devices = none` it runs on the CPU.
- **An unchanged pin saves.** `check_entry_device_bound` (same file ~8330) judges only a `device` value
  that differs from the one the entry holds: a save that leaves an outside pin as it is lands, and any
  change of `device` (uncheck an inside row, check another, a Move) while an outside id stays is
  refused 422 `model-profile-device-outside`. DV2's "Uncheck {0} before saving" therefore claims a
  refusal that does not happen; this part rewords it.
- **Today's page** (`fe/src/GpuSplit.tsx` `GpuFieldset` ~580, `GpuRowItem` ~893;
  `fe/src/InstanceProfileModelEntry.tsx` `limitedProbe` ~273): under **cpu** the probe is left whole,
  so every GPU of the node is a checkable row; an outside row keeps its weight, share and Move; the
  outside suffix shows only while the row is checked, so an unchecked outside row (kept until the next
  read, GD1.8) reads "(not detected)", which is false (the GPU is detected, only filtered out); the
  default line is `p.muted` after the as-of line; on a 422 the Notice stays beside the field error, two
  texts for one problem; a set id the probe does not list (`Gone0`) is named in the default line and
  the note as if it were there; and since the list's probe is the limited one, a set none of whose ids
  the probe lists makes "No GPU found on this host." show on a host that has GPUs.

### C2. What the user sees (the six points)

The fieldset's parts, top to bottom after the legend (point 5 sets the order):

1. the outside Notice (`p.notice`, `triangle-alert`), when a checked id is outside and no device
   refusal shows (point 4);
2. the default line (`p#model-profile-gpu-default`, **body colour**, no `muted` class), when no GPU is
   checked and the case is not unknown;
3. the probe's own lines as today (failed, none found, as of, no probe), except under cpu (point 1);
4. the split-without-device line, the blocks lines, the elsewhere line, as today;
5. the list, the status region, Auto and Even, the field errors, the changed text, as today.

**Point 1, cpu lists only what is checked.** Under cpu (`Devices` `none`, any case) the list holds only
the entry's own ids (`device` as loaded), in their order, each with the probe's name and memory line
when the probe lists it, each with the outside suffix; no other GPU of the probe takes a row, so no
GPU can be newly checked. A row unchecked stays, unchecked, until the next read (GD1.8), still with the
suffix. With no GPU in the entry: the default line `instance-profile-entry-gpu-default-cpu` and an
empty list (no `li`; the `ul` stays, as with an empty probe today). Under cpu none of the probe's lines
shows (failed, none found, as of, no probe): the list reads no probe, so they would describe nothing
on the screen.

**Point 2, the note claims no refusal.** It says what runs now and what unchecking does:

- set: "{0}: not among the server profile's GPUs, so this model runs on {1}, whatever is checked here.
  Uncheck {0} so this list matches what runs."
- cpu: "{0}: the server profile runs on the CPU only, so this model does too, whatever is checked
  here. Uncheck {0} so this list matches what runs."

Why "whatever is checked here" rather than "instead": the inside ids of the pin are dropped too
(C1), so with ROCm0 checked beside CUDA0 the model still runs on ROCm0 *and* ROCm1; "instead" read as
"on the other checked GPUs". After the uncheck the list does match: the rest of the pin runs, or, with
nothing left checked, the default line names the set.

**Point 3, an outside pin shows no split.** The coordinator's wording was: an outside row hides Weight,
Share, Move up and Move down, and the shares are computed over the rows inside the set. The designer
proposes one step further, and this brief specifies it: **while any checked row is outside, no row
shows a split editor**: no Weight field, no Blocks field or slider, no range or share line, no Move up
or Move down, no Auto and Even, and none of the three blocks lines (budget, Auto, malformed). Each row
keeps its checkbox, name, memory line and suffix. Why: the model then runs on `Devices` with the
file's `tensor-split` (C1), so a share over the inside rows describes a split that does not run, and
any Move changes `device` and is refused while the outside id stays. The weights are kept as loaded
(nothing edits them meanwhile, so a save sends no `tensor-split` unless something else changed it), and
unchecking the last outside id brings the editors back under GD2.1's rule with those weights. If the
coordinator prefers its own wording, the question at the end of this part asks it.

**Point 4, one message for the 422.** While the GPUs fieldset shows a device refusal
(`api-model-profile-device-outside`, under the list, the checked boxes `aria-invalid`, focus as today),
the outside Notice is not rendered and its id leaves the fieldset's `aria-describedby`: the refusal
already names the GPU and the fix. A checkbox change clears the refusal (`edit` clears the field, as
today); the Notice then shows again only if a checked id is still outside.

**Point 5, the default line first and in body colour.** It is the sentence that says what runs, so it
sits before the probe's lines (which date the list) and reads at body colour, not `--muted`. The Notice
and the default line never show together (one needs a checked GPU, the other none).

**Point 6, an undetected set id is marked.** In the default line's `{0}` and the set note's `{1}`, each
id of the server profile's set that the node's probe does not list, once the probe answered
(`probeAnswered`), is followed by a space and `model-profile-gpu-not-detected` "(not detected)":
"ROCm0, Gone0 (not detected)". A probe that failed or gave no moment marks nothing (the page cannot
tell). The outside ids of `{0}` are not marked (they are already called outside).

**And the outside suffix follows the id, not the check.** Under set and cpu, a row whose id is outside
reads `instance-profile-entry-gpu-outside` whether checked or not; "(not detected)" stays for an inside
id the probe does not list. The Notice still counts checked rows only.

**"No GPU found on this host."** shows only when the node's probe answered and lists no GPU at all,
whatever the server profile names (today it reads the limited probe).

### C3. Strings

| Key | English |
| --- | --- |
| `instance-profile-entry-gpu-outside-note` (changed) | `{0}: not among the server profile's GPUs, so this model runs on {1}, whatever is checked here. Uncheck {0} so this list matches what runs.` |
| `instance-profile-entry-gpu-outside-note-cpu` (changed) | `{0}: the server profile runs on the CPU only, so this model does too, whatever is checked here. Uncheck {0} so this list matches what runs.` |

No new key: the undetected mark reuses `model-profile-gpu-not-detected`. Both changed texts hold `{0}`
twice; `t()` replaces every occurrence (`fe/src/strings.ts`, a global regex), and a test builds its
expected text with `replaceAll('{0}', ...)`, never `replace`.

### C4. Accessibility (WCAG 2.2 AA)

- Reading order matches the visual order of C2: what runs (Notice or default line) before the probe's
  dating lines and the rows
  ([1.3.2 Meaningful Sequence](https://www.w3.org/TR/WCAG22/#meaningful-sequence)); the default line and
  the Notice stay in the fieldset's `aria-describedby` as DV2 set
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- One message per problem: during a refusal the field error alone is the error, identified in text and
  tied to the checked boxes as today
  ([3.3.1 Error Identification](https://www.w3.org/TR/WCAG22/#error-identification)); the Notice and
  the error do not both describe the group.
- Hiding the split editors when an outside row is checked is a change of content, not of context: the
  focus stays on the checkbox the user used, and the Notice says why the editors went
  ([3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input),
  [2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order)). Nothing is a live region; the
  checkbox's own state is announced.
- "(not detected)" and the outside suffix are words, not colour
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)); the default line at body colour meets
  [1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum) on every surface `--text` already does.
- Ids in the sentences wrap as the Notice and the body allow; no sideways scroll at 320 px
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

### C5. Acceptance criteria, DV2b (prefix `67 DB.`)

The probe in the examples is the stub's (CUDA0, ROCm0, Vulkan0, all answered with a moment).

1. **67 DB.1** cpu (`Devices` `none`), entry `device = CUDA0,ROCm0`: the list holds exactly two rows,
   CUDA0 then ROCm0, each label holding the probe's name and ending
   `instance-profile-entry-gpu-outside`; no Vulkan0 row. Unchecking ROCm0 keeps its row, unchecked,
   its label still ending the outside suffix. `Devices` `NONE` behaves the same.
2. **67 DB.2** cpu, entry with no `device`: the fieldset holds `#model-profile-gpu-default` reading
   `instance-profile-entry-gpu-default-cpu`, no `li` in `ul.gpu-rows`, and none of
   `model-profile-gpu-none-found`, `model-profile-gpu-probed-at` (as text), `model-profile-gpu-no-probe`,
   `model-profile-gpu-failed`.
3. **67 DB.3** set `ROCm0,ROCm1`, entry `device = CUDA0,ROCm0`: unchecking CUDA0 leaves its row with
   the label ending `instance-profile-entry-gpu-outside`, not `model-profile-gpu-not-detected`.
4. **67 DB.4** Same entry: the Notice reads `instance-profile-entry-gpu-outside-note` with every `{0}`
   replaced by `CUDA0` and `{1}` by `ROCm0, ROCm1`; cpu with `device = CUDA0,ROCm0`: the `-cpu` note
   with every `{0}` replaced by `CUDA0, ROCm0`.
5. **67 DB.5** set `ROCm0,ROCm1`, entry `device = CUDA0,ROCm0,ROCm1`, `split-mode = tensor`,
   `tensor-split = 1,2,3`: the fieldset holds no `[data-gpu-weight]` input, no `.blocks-slider`, no
   `[id^="model-profile-gpu-share-"]`, no Move button, no Auto or Even button, no `.gpu-blocks-line`.
   Unchecking CUDA0: the ROCm0 and ROCm1 rows show their Weight fields holding `2` and `3`, their
   shares, Move buttons, Auto and Even (GD2.1); focus stays on the CUDA0 box.
6. **67 DB.6** Same as DB.5 under `split-mode = layer` with the model file read: no Blocks field and no
   blocks line while CUDA0 is checked; after the uncheck the Blocks fields show (19 G.5).
7. **67 DB.7** set `ROCm0,ROCm1`, entry `device = CUDA0`; check ROCm0 (the `device` changes), Save, the
   manager answers 422 `model-profile-device-outside`: the field error shows as today and the fieldset
   holds no `p.notice`; `model-profile-gpu-outside-note` is not in its `aria-describedby`; the checked
   boxes are `aria-invalid`. Unchecking ROCm0 removes the error and brings the Notice back (CUDA0 still
   checked); unchecking CUDA0 too leaves neither, and the default line shows.
8. **67 DB.8** Entry with no `device`, set `ROCm0,ROCm1`: the first `p` after the legend is
   `#model-profile-gpu-default`, before the as-of line's `p`; it has no `muted` class. With
   `device = CUDA0` the first `p` after the legend is the Notice.
9. **67 DB.9** set `ROCm0,Gone0` (the probe lacks Gone0), entry with no `device`: the default line reads
   `instance-profile-entry-gpu-default-set` with `{0}` `ROCm0, Gone0 (not detected)` (the mark being
   `model-profile-gpu-not-detected`); entry `device = CUDA0`: the Notice's `{1}` is the same string and
   its `{0}` is `CUDA0` unmarked. The probe read failing (503): the default line reads `ROCm0, Gone0`,
   no mark.
10. **67 DB.10** set `Gone0` (no id of it in the probe), entry with no `device`: no
    `model-profile-gpu-none-found` line; the default line reads `Gone0 (not detected)` in `{0}`. The
    probe answering an empty list with a moment, set `ROCm0`: the none-found line shows.
11. **67 DB.11** Strings: the two changed texts of C3, exactly; no new key.
12. **67 DB.12** UX check (`fe/ux/check.js`, `fe/ux/stub.py`): `instance-profile-entry-devices-outside`
    expects the new note with every `{0}` `CUDA0` and `{1}` `ROCm0, Gone0 (not detected)`;
    `instance-profile-entry-gpu-default` expects `#model-profile-gpu-default` (no longer `p.muted`)
    with `ROCm0, Gone0 (not detected)`; a new stub value `devices=cpu` serves the `default` server
    profile with `Devices` `none`, and two new states use it: `instance-profile-entry-devices-cpu`
    (`devices=cpu`: the `-cpu` note with `CUDA0, ROCm0`) and `instance-profile-entry-devices-cpu-empty`
    (`devices=cpu&edevice=none`: `#model-profile-gpu-default` with the cpu text). All four pass axe-core
    and the 320 px no-sideways-scroll test in the three engines, light and dark.

**Tests this supersedes** (`fe/src/InstanceProfileEntryDevices67.test.tsx`): 67 DV.1's `p.muted`
selector (now `#model-profile-gpu-default`, body colour), 67 DV.5's two texts (the new C3 texts), 67
DV.6's "the notice stays" (DB.7: it goes during the refusal), 67 DV.8's check of the two note texts,
and 67 DV.9's two expectations (DB.12). The tester updates them in place, citing the DB id beside the
DV one.

### C6. Out of scope (DV2b)

- A row for a set id the probe does not list (Gone0 is named in the sentences only, as today).
- Marking an outside id "(not detected)" (the probe the list reads is filtered, and "outside" already
  says the GPU will not run).
- Blocking Save, or any client-side check of `device` (the manager judges, C1).
- `device-draft`, `mmproj-device` and the Tensor placement rules, as in B6.
- The server profile page and `pai`.

### C7. Question (recommended option first)

1. **Point 3, how much of the split hides.** (a) While any checked row is outside, no row shows a
   split editor, share or Move (C2): the model runs on the server profile's set with the file's
   vector, so any share shown would be false and any Move is refused. (b) The coordinator's version:
   only the outside row hides them, the inside rows keep Weight, Share and Move, the shares computed
   over the inside rows. Recommended (a): it shows nothing untrue and is the smaller build (one
   condition in `GpuFieldset`, no recount of the shares). The coordinator can decide this; the user
   need not.

---

## Questions for the user (recommended option first)

Answered 2026-12-11: (a) to 1, 2 and 3 (the user); (a) to 4 (the coordinator, the user's overnight rule of taking the recommended option).

1. **The Overview tile after Start or Restart.** (a) It follows its own run with a read every second
   until Running or Failed (60 s at most for Start), then says the outcome, the reason included, on
   the tile; the Overview still has no idle poll. (b) It keeps one read and says "Sent... open the
   instance page to follow it", which now always happens and never shows Failed on the Overview.
   Recommended (a): the user's complaint was clicking Start and seeing nothing.
2. **Stop while Starting.** (a) Stop is offered while Starting, so a start that hangs up to the 600 s
   readiness deadline can be ended from the web (BLs5b; on Windows unverified until CI). (b) All three
   verbs stay inactive while Starting, as today. Recommended (a).
3. **The reason on the tile.** (a) Whole, wrapping (a 300-character line is about ten lines at
   320 px; a typical one about three). (b) Cut at three lines with the rest on the instance page.
   Recommended (a): cutting hides the part that often says which port or file, and a cut box meets
   1.4.12 only with extra work.
4. **The reason seen twice.** (a) Shown once, under the state; the alert under the buttons says
   "llama-server failed." and carries the reason for screen readers only. (b) The reason in both places.
   Recommended (a).

## What the bff and manager design must add

1. **The row's `failure` shape (BLs4).** The design gives `{key: "instance-start-failed", args:
   [display name, reason]}`, with the reason either the line or an already-keyed result: a key nested
   in `args` the page cannot style (data in monospace, a keyed text in the body font) or word from
   `en_US.json`. This brief needs the flat reason key of A1 (`instance-failed-line` `[line]` and the
   four `instance-failed-*`), the name left out; `pai` can keep its whole sentence. The bff can map
   one to the other if the manager's verb stays as designed.
2. **The texts of the four keyed reasons** in `cli.toml` (BLs3) should match A3's English, so `pai`
   and the web say the same thing.
3. **The line's prefix.** Whether the manager keeps llama.cpp's component prefix (`srv start: `) in
   the line; the page shows whatever comes, as data. Keeping it helps a search in llama.cpp's sources
   (designer's preference).
4. **DV1's entry save judges `device` on every save of the entry** (the section changes), which makes
   "Uncheck {0} before saving" true. If the check runs on changed keys only, the note's last sentence
   must change: tell the designer.
   (Answered by DV1b: only a changed `device` is judged; Part C rewords the note.)
5. **Stop of a starting instance (BLs5b)** needs no new verb on Linux (`StopUnit` with `replace`); the
   Windows CI step the design already plans should cover a Stop during `SERVICE_START_PENDING` before
   BLs5b ships there.

---

## Part D: BLs5c, the reason's place, its cap and the run it belongs to

From the designer's BLs5a review, with the user's decisions of 2026-12-11. Criterion ids `67 SC.n`
(web, BLs5c) and `67 SD.n` (bff and manager, BLs5d, which comes first); neither prefix is used in
`fe/src`, `fe/ux` or `crates/` today. BLs5d is a backend slice; this part states only what the web
needs from it.

### D1. As built (measured 2026-12-11, `build/ux-review/bls5c-dv2c/measure.js`, Chromium)

- **Instance page**: the reason sits 12 px under the state line and 4 px above the run buttons, at 1280
  and 320 px alike: the state `p` keeps the body's `margin-bottom: var(--space-3)` and
  `.instance-failure` has `margin: 0 0 var(--space-1)`. The reason reads as the buttons' caption, not
  the state's.
- **Tile**: the reason is whole. The bind line is 5 lines (132 px) in the 233 px tile at 1280 px;
  SF.11's 300-character line is 16 lines (422 px), taller than the rest of the tile.
- **The SF.7 gate** compares the reason (`sameFailure`): a retry that fails with the same line (the
  port still taken, the user's case) is read as the old state until the 60 s deadline, then says
  `run-timeout`. One minute of "Starting llama-server…" for a run that died in 200 ms.
- **`run-failed`** is also the alert of a Stop whose read settles Failed (`InstancePage.tsx` ~280,
  `Instances.tsx` ~780 take any action), so the user's new text "did not start" would be false there.

### D2. What the user sees

**1. The reason belongs to the state (page).** On the instance page the reason line sits **4 px or
less** under the state line and **12 px or more** above whatever follows it (the stale-state Notice,
the unfit Notice or the run buttons), at 1280 and 320 px. Build (measured by injection, three engines,
1280 and 320 px, 100 % and 200 % text: 4 px and 12 px): the state paragraph gets the class
`instance-state`; `.instance-state:has(+ .instance-failure) { margin-bottom: var(--space-1) }`;
`.instance-failure`'s margin becomes `0 0 var(--space-3)`. With no reason line the state paragraph
keeps its 12 px. (`:has()` is used in the sheet already: `.nav a:has(> .icon)`, `.check:has(...)`.)
The tile is not changed: its reason already sits 4 px under the head row (`.tile-failure` margin-top
`--space-1`) and the engine line or the facts' hairline follows.

**2. The tile shows 3 lines at most.** `p.tile-failure` is cut after its third line with an ellipsis:
`display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden`, beside
the `overflow-wrap: anywhere; min-width: 0` it has. The prefixed trio is the form MDN documents as
working together and staying supported; the unprefixed `line-clamp` is "not Baseline"
(https://developer.mozilla.org/en-US/docs/Web/CSS/-webkit-line-clamp,
https://developer.mozilla.org/en-US/docs/Web/CSS/line-clamp). Measured by injection: exactly 3 lines in
Chromium, Firefox and WebKit at 1280 and 320 px, at 100 % and 200 % text and with the 1.4.12 spacing,
no sideways scroll (`build/ux-review/bls5c-dv2c/inject.js`). The text in the DOM stays whole (only
painting is cut), so a screen reader reads the whole reason on the tile. No tooltip, no "more" link: the
tile's name is already the link to the instance page, where the line is whole. The instance page's
line is not capped; the alert's visually hidden copy (SF.5) stays whole on both.

**3. The new run is told apart by its run id.** The bff's row `failure` gains `run`, an opaque string
naming the failed run (BLs5d, D4). At the click on Start, Stop or Restart the gate keeps the shown
row's `failure` with its `run` (as today, and only when the row shows a reason). Then each read:
- `failed` whose `failure.run` equals the gate's `run`: the old state; it settles nothing and the
  reason line stays hidden (as today);
- `failed` whose `failure.run` differs from the gate's: the new run failed; it settles at once, the
  alert and the reason line show that read's reason, **even when the reason's key and args are the
  same as the old one's** (the user's retry on a taken port);
- **fallback, when the gate's `run` or the read's is absent** (an older bff, a manager that cannot
  read an invocation: Windows answers no reason today, BLs6): today's rule, the same key and args are
  the old state and anything else settles; a same-line retry then waits for the deadline, which
  clears the gate and shows the line again under `run-timeout` (as built);
- any other state ends the gate (as today).
`run` is compared, never shown, never announced, and is not part of the reason's text.

**4. The texts of the outcome.** The alert of a Start or Restart whose read settles Failed with a
reason reads `run-failed` "llama-server did not start." (the user's choice), then the hidden reason.
A Stop whose read settles Failed with a reason reads the new `run-stop-failed` "llama-server stopped
with an error.", then the hidden reason (it would otherwise say "did not start" for a stop). With
`failure` null every action keeps `run-ended-failed`. Page and tile alike.

### D3. Strings

| Key | English |
| --- | --- |
| `run-failed` (changed) | `llama-server did not start.` |
| `run-stop-failed` (new) | `llama-server stopped with an error.` |

### D4. What the bff and the manager must add (BLs5d, before BLs5c)

The manager keys its reason cache by the unit's `InvocationID` already
(`crates/manager/src/manager/service.rs` `failure_read` ~5599, `Service::invocation` ~307; on Linux the
hex of the unit's `InvocationID` property, `crates/manager/src/manager/dbus.rs` ~2826). The web needs
it on the row; the shape on the bus and the pipe is the architect's (`ARCHITECTURE.md` BLs), and the
protocol version moves with it (`pipe.rs` ~68).

- **67 SD.1** `InstanceFailure` (and its `As` form, bus and pipe) answers the run beside the reason:
  the invocation the reason was read for, the same string the cache keys it by; none when the service
  manager gives no invocation (the default `Service::invocation`, Windows today).
- **67 SD.2** `GET /api/instances`: a failed row's `failure` is `{key, args, run}`, `run` that string;
  with no invocation the object has no `run` member (not `null`, not `""`). Every other rule of
  `failure` is unchanged (null for any other state and for a reason that cannot be read).
- **67 SD.3** Two reads of one failed run answer the same `run`; a new run of the same unit that fails
  with the same line answers another `run` (a fake `Service` whose invocation changes between the two).
- Exposure: the value is no secret. Any local account reads a unit's `InvocationID` without a right
  (`systemctl show -p InvocationID private-ai-manager.service` answered uid 1000 on this node,
  2026-12-11), and the reason it rides with is already gated as `control`.

### D5. Accessibility (WCAG 2.2 AA)

- The cut tile keeps the whole reason reachable: the instance page, one link away, shows it whole,
  which is the condition Understanding 1.4.12 sets for truncation ("so long as the content is still
  available", the truncated text "revealed on the linked page",
  https://www.w3.org/WAI/WCAG22/Understanding/text-spacing.html;
  [1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing)). The clamp counts lines, so 200 % text and
  the 1.4.12 spacing give 3 taller lines, never a half-cut line
  ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)), and nothing scrolls sideways at 320 px
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)): measured in D2.2.
- The ellipsis says visually that the text goes on; the DOM text is whole, so a screen reader is
  not cut ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- The reason's spacing ties it to the state it qualifies, by proximity
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships); the grouping is visual, the reading
  order is unchanged, [1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)).
- A same-line retry is now announced at once in the alert
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)), instead of a minute of "Starting".

### D6. Acceptance criteria, BLs5c (prefix `67 SC.`)

1. **67 SC.1** `failureIn` keeps `run` when it is a non-empty string, and the Failure has no `run`
   otherwise (absent, not a string, empty); a `run` of any other type does not void the reason.
2. **67 SC.2** Page, a row `failed` with line A and `run` `r1`; click Start; reads answer `failed`
   line A `r1` (reason line hidden, status `run-starting`, verbs `aria-disabled`), then `failed` line
   A `r2`: the status empties, the alert reads `run-failed` "llama-server did not start." with the
   hidden `Reason: A`, and `p.instance-failure` shows A again; no more than 2 reads after the 204.
3. **67 SC.3** Same as SC.2 on the Overview tile (its own follow, SF.8): the tile's alert and
   `p.tile-failure` show at the `r2` read.
4. **67 SC.4** Fallback: the same sequence with no `run` on either read keeps today's SF.7 rule (the
   `failed` line A reads keep the line hidden and settle nothing until the deadline, which shows
   `run-timeout` and the line); a row with `run` at the click and a read without it (or the reverse)
   follows the same fallback.
5. **67 SC.5** A Stop whose read settles `failed` with a reason: the alert reads `run-stop-failed`
   with the hidden reason, never `run-failed`; with `failure` null it reads `run-ended-failed`.
   (Amends the test of SF.5 that names "llama-server failed.": it takes the new text.)
6. **67 SC.6** The state paragraph of the instance page has the class `instance-state`; the sheet holds
   `.instance-state:has(+ .instance-failure)` with `margin-bottom: var(--space-1)` and
   `.instance-failure` with `margin: 0 0 var(--space-3)` (a sheet test, as `HearthTokens.test.ts`
   reads rules).
7. **67 SC.7** The sheet's `.tile-failure` holds `display: -webkit-box`, `-webkit-box-orient: vertical`,
   `-webkit-line-clamp: 3` and `overflow: hidden`; `.instance-failure` holds none of them.
8. **67 SC.8** Strings: `run-failed` reads exactly "llama-server did not start."; `run-stop-failed`
   exists with "llama-server stopped with an error."; `strings.test.ts` green.
9. **67 SC.9** UX check (`fe/ux/check.js`, `fe/ux/stub.py`): the stub's `failure=` rows carry
   `run` (`r1`); a new state `overview-failed-long` (`inst=failed&failure=long`, `#/`) with a probe
   that reads `p.tile-failure`'s height at most 3 line heights plus 1 px and its `scrollHeight`
   greater than its `clientHeight`; the `instance-failed` state gains a probe that reads the gap
   from the state paragraph's bottom to the reason's top at most 4 px and from the reason's bottom
   to the next element's top at least 12 px. Both pass axe-core, light and dark, three engines,
   1280 and 320 px.

### D7. Out of scope (BLs5c)

- A gate when the row showed Failed with no reason at the click (`failure` null): as built, the first
  `failed` read settles; on Windows that can be the old state until BLs6 gives reasons there.
- Showing the run id, the start time of the run, or a "show more" on the tile.
- The node page and Settings > Gateway.

---

## Part E: DV2c, the outside rows' names, one label span, the cpu note

From the designer's DV2b review (2026-12-11). Criterion ids `67 DC.n`; the prefix is not used in
`fe/src` or `fe/ux` today.

### E1. As built (screenshots `build/ux-review/dv2b/`)

- Under **set**, the rows' devices come from the limited probe (`limitedProbe`, the server profile's
  GPUs only), so an outside row has no device: `CUDA0 (not among the server profile's GPUs)` with no
  product name and no memory line, while the same GPU under **cpu** reads `CUDA0 NVIDIA GeForce RTX
  5080 (not among ...)` and `15.9 GiB, 14.8 GiB free`. The user cannot tell which card CUDA0 is.
- The label's name and suffix are bare text after `span.gpu-id`, an anonymous item of the wrapping
  flex label: when it does not fit beside the id it drops whole under the box, so the sentence starts
  under the checkbox at the row's left edge and the id sits alone on the first line.
- The cpu note repeats the list: "CUDA0, ROCm0: the server profile runs on the CPU only, ...
  Uncheck CUDA0, ROCm0 ...", while under cpu every row is outside and says so on its own line.
- The set note is 358 px wide at 1280 px (the field grid's control column: the fieldset 622 px, the
  label column 248 px).

### E2. What the user sees

**1. Every row's name and memory come from the node's probe.** A row's product name and memory line
are the node's probe's (`nodeProbe`, the GPU card's own read), whichever case applies; the limited
probe still decides which unchecked GPUs take a row (only the set's, Part C) and nothing else. So an
outside row under set reads `CUDA0 NVIDIA GeForce RTX 5080 (not among the server profile's GPUs)` with
its memory line, as under cpu. "(not detected)" keeps its rule: an inside id the node's probe, once
answered, does not list. An outside id the node's probe does not list reads the id and the outside
suffix only (no "(not detected)", C6).

**2. The id, name and suffix are one inline span.** The label holds the checkbox and one
`span.gpu-label`, which holds `span.gpu-id`, a space, the product name, a space and the suffix (each
part only when present, single spaces between, none at the ends). The span is the label's flex item
beside the box, `flex: 1 1 0; min-width: 0`, so the words wrap as one sentence after the box (a
hanging indent: the second line starts under the id, not under the checkbox). The box sits on the
first line: `.check-list.gpu-rows > li > .check { align-items: flex-start; flex-wrap: nowrap }` and
the box `font: inherit; margin-top: calc((1lh - 1.25rem) / 2)` (`font: inherit` gives the input the
body's line height; without it `1lh` is the control font's and the box sat 2 to 6 px high). Measured
by DOM injection in Chromium, Firefox and WebKit at 1280 and 320 px, 100 % and 200 % text: the
box's centre on the first line's centre within 0.1 px, the span 8 px after the box, no sideways
scroll (`build/ux-review/bls5c-dv2c/label.js`, `label-1280.png`, `label-320.png`). The rule is
written on `ul.gpu-rows`, the one GPU list (the entry's, through `EntryCards`); the accessible name is
unchanged (the same words, in the same order).

**3. The cpu note drops its leading list.** `instance-profile-entry-gpu-outside-note-cpu` becomes
"The server profile runs on the CPU only, so this model does too, whatever is checked here. Uncheck
{0} so this list matches what runs." The set note keeps its "{0}: " (there only some rows are
outside, so the note says which).

**4. The set note's width: dropped, measured.** A wider note would have to span the field grid's two
columns (622 px instead of 358 px), leaving the control column the rest of the field keeps and
sitting under the legend's column: it breaks the field's one left edge (`fe/DESIGN.md` 5.1, the
label column) for a note that is shown only while a pin is outside. At 358 px it reads about 40
characters a line, 5 lines for the longest set note at 1280 px; with E2.3 the cpu note loses its
repeated list too. Not worth it (designer's judgement, a preference).

### E3. Strings

| Key | English |
| --- | --- |
| `instance-profile-entry-gpu-outside-note-cpu` (changed) | `The server profile runs on the CPU only, so this model does too, whatever is checked here. Uncheck {0} so this list matches what runs.` |

### E4. Accessibility (WCAG 2.2 AA)

- The product name on an outside row identifies the GPU the user is asked to uncheck
  ([3.3.3 Error Suggestion](https://www.w3.org/TR/WCAG22/#error-suggestion),
  [1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)); the memory line describes its box as
  every row's does.
- The label's words are the checkbox's accessible name, unchanged in order, so the visible label is
  in the name ([2.5.3 Label in Name](https://www.w3.org/TR/WCAG22/#label-in-name)). The whole label
  stays the box's click target ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- The span wraps at 320 px and at 200 % text without sideways scroll
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).

### E5. Acceptance criteria, DV2c (prefix `67 DC.`)

The probe is the stub's (CUDA0 "NVIDIA GeForce RTX 5080", ROCm0, Vulkan0, answered with a moment).

1. **67 DC.1** set `ROCm0,ROCm1`, entry `device = CUDA0,ROCm0`: the CUDA0 row's label reads `CUDA0
   NVIDIA GeForce RTX 5080 (not among the server profile's GPUs)` (the suffix
   `instance-profile-entry-gpu-outside`) and the row has its memory line, the box described by it;
   no Vulkan0 row (unchecked and outside the set: Part C keeps it out).
2. **67 DC.2** set `ROCm0`, entry `device = Gone9` (in no probe): the Gone9 row's label reads `Gone9
   (not among the server profile's GPUs)`, no memory line, no "(not detected)".
3. **67 DC.3** set `ROCm0,ROCm1` with ROCm1 not in the probe, entry `device = ROCm1`: the row reads
   `ROCm1 (not detected)`, as today.
4. **67 DC.4** In every GPU list row the label's element children are exactly the `input` and one
   `span.gpu-label`, which holds `span.gpu-id`; the label's text is the id, the name and the suffix
   joined by single spaces with none at the ends (cpu, set and all cases; the GPU list renders only
   on the entry page today, through `EntryCards`).
5. **67 DC.5** The sheet holds `.check-list.gpu-rows > li > .check` with `align-items: flex-start`
   and `flex-wrap: nowrap`, its `input` with `font: inherit` and `margin-top: calc((1lh - 1.25rem) / 2)`,
   and `.gpu-label` with `flex: 1 1 0` and `min-width: 0`.
6. **67 DC.6** cpu, entry `device = CUDA0,ROCm0`: the Notice reads exactly
   `instance-profile-entry-gpu-outside-note-cpu` with `{0}` `CUDA0, ROCm0`, and starts "The server
   profile runs on the CPU only"; the set note is unchanged (DB.4). (Amends DB.4's cpu half and
   DB.12's `instance-profile-entry-devices-cpu` expectation, which take the new text.)
7. **67 DC.7** Strings: the changed text of E3, exactly; no new key.
8. **67 DC.8** UX check: `instance-profile-entry-devices-outside` (`devices=pick`) expects the CUDA0
   row's `span.gpu-label` to contain the stub's CUDA0 product name, and a probe that reads every
   `ul.gpu-rows` box centre within 1 px of its label's first line centre (the span's top plus half
   its line height) at 1280 and 320 px. Passes axe-core, light and dark, three engines.

### E6. Out of scope (DV2c)

- Widening the set note (E2.4).
- The memory line's left edge (it stays at the row's edge, under the box, as every GPU row's).
- Rows for set ids the probe lacks (C6), `device-draft`, `mmproj-device`, the server profile page.
