# Brief 57: Network moves the web UI to a new address (step 13f, slice NS5d)

The Settings > Network page (`fe/src/SettingsNetwork.tsx`) shows the web UI's own address read only
(NS3, brief 36); its Gateway and Instances sections save on their own (NS4c, brief 55). This slice
makes the web UI's address a third Section save. Unlike the other two, its save ends the page: the
web service restarts on the new address, so the save asks first and, once the manager has written
the line, the app shows one terminal panel with a link to the new address and the way back.

Grounded in: `ARCHITECTURE.md` 13f "NS5 as designed on what NS4 built (amended 2026-12-10)",
decisions 3 to 5 and the NS5d done-when (the bff answers 200 `{"url"}` when the line changed, 204
when nothing moved; the url rule `moved_url`; no automatic navigation, no reachability poll), and
its question 3 (user, 2026-12-10: a move to loopback asked from a remote browser is warned and
allowed); brief 55 (the Section save this one reuses: NS4c.2 to NS4c.10 apply here unless this
brief says otherwise); brief 36's NS5 sketch, which this brief replaces (its alert in the section
is now a panel in place of the page, as the architecture asks); `fe/DESIGN.md` 2.1 (the map's
Network row), 3 (sign-in), 5.2 (Default box, Section save, Confirm in place, Notice, Clash line),
6, 7. `pai node set web-listen <value>` (NS5c) writes the same line through the same verb, so the
web and the CLI refuse alike; it is also the way back the panel names.

## 1. Decisions

1. **The Web UI section is a Section save like the Gateway's** (brief 55 decision 1): the same
   Default box field, notes, refusals under the field and the Clash line on 409. Its button says
   what happens, `settings-web-save` "Move web UI…", not "Save address": the page goes away after
   it, and the ellipsis says a question comes first (preference; `fe/DESIGN.md` 5.2 Section save
   gains this as its one exception).
2. **The question is a Confirm in place, not a Dialog** (`fe/DESIGN.md` 5.2; coordinator,
   2026-11-21). Its verb is `.primary`, not `.primary.danger`: nothing is destroyed, and the
   risks are said by Notices inside the group, each shown only when it applies (preference: a red
   button for every move would cry wolf, the Notices say which move is risky and why).
3. **The fe names the url before the save** with the bff's own rule (`moved_url`, `ARCHITECTURE.md`
   decision 3), from the value it is about to send and the page's own host; after the save the
   panel uses the answer's `url`, which is authoritative. The fe does not check the address
   (principle 2): a value it cannot read as `<IPv4>:<port>` or `[<IPv6>]:<port>` gets the question
   without a url and without warnings, and the manager refuses it.
4. **The terminal state belongs to the app, not the page.** After the 200 every request is the
   dying service's: a 401 from a read in flight must not show the sign-in page, and a click in the
   nav must not send a read. So the app, not the page, replaces the nav, the session bar and `main`
   with the panel and stops listening to sign-outs. Nothing brings the app back but a reload, which
   reads the session from the old address (a 401 then shows the sign-in page there: right, since
   the service may still be running on its old address if the restart failed).
5. **The two `*-port-in-use` texts are reworded so one text fits every page** (`ARCHITECTURE.md`
   decision 5: one rule, one key). On the instance page an instance is what moves, on Settings the
   web UI or the gateway; the rule is the same: nothing else may share that port on any address.
   So `api-gateway-port-in-use` and `api-bff-port-in-use` drop "an instance" and Settings uses
   them too: **no new key** for the 422 `gateway-port-in-use`, and `settings-port-held-bff` (the
   Gateway section's copy of the bff text, which named the gateway) is retired. This differs from
   the coordinator's ask ("a new key", the designer's earlier wording): that wording dropped "on
   any address", which is the part of the rule a user gets wrong (`0.0.0.0:23600` beside the
   gateway's `127.0.0.1:23600`). `settings-port-held-instance` is reworded the same way, since the
   Web UI section can meet an instance too.
6. **Other sections' unsaved changes are warned about, not blocked**: the move unmounts the page,
   so the confirm says they are lost (preference: blocking would add a step for a rare case).

## 2. What the user sees

### 2.1 The section (Web UI, first of the three, as today)

    Web UI                                         (h2, unchanged)
    The address this web UI listens on ...         (p.intro, unchanged)
    Address    [ ] default   [ 0.0.0.0:23601     ] (fieldset.field: legend, Default box, input .mono)
               Changed elsewhere to ... [Use this value]   (only after a 409)
               (!) <refusal>                       (only after a refusal: FieldError, role=alert)
               Reachable only from the server ...  (the loopback note of the value in use)
               /!\ <the file's refusal>            (Notice, only when the read's reason is set)
               [Move web UI…]                      (button.secondary)
               +- confirm group (only after Move web UI… on a dirty section) ----------+
               | Move the web UI to 0.0.0.0:23611? The web service restarts in a few   |
               | seconds, this page stops answering, and you sign in again at          |
               | http://aorus.lan:23611/.                                              |
               | /!\ This browser is not on the server machine ...   (only when it applies)
               | /!\ At 0.0.0.0:23611 the web UI is open to the network ... (idem)     |
               | /!\ The unsaved changes in the other sections ...   (idem)            |
               | [Move] [Cancel]                                                        |
               +------------------------------------------------------------------------+
               Moving the web UI…                  (p role=status, always in the DOM)
               <alert>  [Sign in]                  (as brief 55)

### 2.2 The panel (after a 200)

    [mark] Private AI Framework                    (banner: no Menu, no user, no Sign out)
       +-------------------------------------------------+
       | The web UI is moving                    (h1)    |
       | The web service restarts at this address in a   |
       | few seconds. Open it there and sign in again:   |
       | http://aorus.lan:23611/                 (link)  |
       | If it does not answer, run this on the server   |
       | to move it back:                                |
       | pai node set web-listen 0.0.0.0:23601   (code)  |
       +-------------------------------------------------+

No nav at any width; the panel is `main`'s only content, centred as the sign-in page is.

## 3. Strings (`fe/src/strings/en_US.json`)

Reused: `settings-web-title`, `settings-web-intro`, `settings-address`, `field-default`,
`confirm-cancel` "Cancel", `save-saved`, `save-rebasing`, the Clash and alert keys brief 55 lists,
`instance-address-local`, `api-node-listen-invalid`, `api-node-port-in-engine-range`,
`api-node-listen-unavailable`, `api-engine-ports-invalid`, `settings-error-empty`,
`settings-rebased`, `settings-rebased-clean`, `settings-rebase-failed`, `session-ended-retry`,
`session-sign-in`, `api-client-unavailable`, `write-timeout`, `request-failed`, `api-other`.

New (no em-dash; the url and addresses are values, passed as args):

| Key | English |
| --- | --- |
| `settings-web-save` | Move web UI… |
| `settings-web-move-question` | Move the web UI to {0}? The web service restarts in a few seconds, this page stops answering, and you sign in again at {1}. |
| `settings-web-move-question-plain` | Move the web UI? The web service restarts in a few seconds, this page stops answering, and you sign in again at the new address. |
| `settings-web-move-local` | This browser is not on the server machine, and at {0} the web UI answers only there. Only a shell on the server can move it back: pai node set web-listen {1} |
| `settings-web-move-network` | At {0} the web UI is open to the network over plain HTTP: the password you sign in with crosses it unencrypted. |
| `settings-web-move-unsaved` | The unsaved changes in the other sections of this page are lost. |
| `settings-web-move-confirm` | Move |
| `settings-web-moving` | Moving the web UI… |
| `settings-web-unchanged` | Saved: the web UI already listens on {0}, so nothing restarts. |
| `settings-web-moved-title` | The web UI is moving |
| `settings-web-moved-text` | The web service restarts at this address in a few seconds. Open it there and sign in again: |
| `settings-web-moved-back` | If it does not answer, run this on the server to move it back: |
| `settings-web-moved-command` | pai node set web-listen {0} |

Reworded (decision 5):

| Key | Today | New |
| --- | --- | --- |
| `api-gateway-port-in-use` | The gateway listens on this port (Listen in the [Gateway] section of gateway.ini), and an instance may not share it on any address. Pick another port. | The gateway listens on this port (Listen in the [Gateway] section of gateway.ini), and nothing else may share it on any address. Pick another port. |
| `api-bff-port-in-use` | The web UI listens on this port (Listen in the [Bff] section of bff.ini), and an instance may not share it on any address. Pick another port. | The web UI listens on this port (Listen in the [Bff] section of bff.ini), and nothing else may share it on any address. Pick another port. |
| `settings-port-held-instance` | The instance {0} listens on this port, and the gateway may not share it on any address. Pick another port. | The instance {0} listens on this port, and nothing else may share it on any address. Pick another port. |

Retired: `settings-port-held-bff` (the Gateway section shows `api-bff-port-in-use`), and the read
only `Section` of `SettingsNetwork.tsx` if nothing else uses it.

## 4. The url and the warnings (the fe's rule, decision 3)

`target`: ticked, the row's `default` (null or absent: no target); unticked, the trimmed text.
Read `target` as `host:port`: `host` an IPv4 dotted quad or a bracketed IPv6 literal, `port`
digits after the last `:`. Unreadable, or no target: no url. `page` is `window.location.hostname`
(an IPv6 host comes bracketed, https://url.spec.whatwg.org/#dom-url-hostname). Loopback: `127.0.0.0/8`
and `::1` for an address (the existing `loopback` of `Settings.tsx`); for `page` also `localhost`.

| `host` of target | url |
| --- | --- |
| loopback (`127.x.x.x`, `[::1]`) | `http://127.0.0.1:<port>/`, or `http://[::1]:<port>/` for `[::1]` |
| wildcard (`0.0.0.0`, `[::]`) | `http://<page>:<port>/` |
| any other | `http://<host>:<port>/` (IPv6 kept in brackets) |

Warnings, each a Notice (`triangle-alert`) in the group, in this order:
- `settings-web-move-local` (`{0}` target, `{1}` the row's `effective`, the address this page is
  reached on): `page` is not loopback and `host` is loopback.
- `settings-web-move-network` (`{0}` target): `host` is not loopback and the row's `effective` is
  loopback (the move leaves the machine).
- `settings-web-move-unsaved`: the Gateway or Instances section is dirty when the group renders
  (live: it appears or goes as those sections change).

## 5. Acceptance criteria (prefix `57 WA.`; no test in `fe/src` uses it today)

Ids: the field `settings-web` (as `DefaultBoxField` derives: `-label`, `-box`, `-control`,
`-error`, `-elsewhere`), the button `settings-web-save`, the group `settings-web-confirm` with its
question `settings-web-confirm-question`, the Notices `settings-web-confirm-local`,
`settings-web-confirm-network`, `settings-web-confirm-unsaved`, the buttons `settings-web-move`
and `settings-web-cancel`; the panel `section#moved` with `h1#moved-heading`, `a#moved-link`,
`code#moved-command`. Suggested split if the slice is too big for one run: 57a = WA.1 to WA.6 and
WA.10, WA.11; 57b = WA.7 to WA.9 and WA.12.

**WA.1 The section as loaded.** Signed in, the Web UI section renders, after its `p.intro`, one
`fieldset` named `settings-address` holding a checkbox `field-default` and a `.mono` text input
named by the legend, as brief 55 NS4c.2 (value `null`: ticked, input disabled showing `default`;
a value: unticked, the value as sent), then the notes, then the button `settings-web-save` "Move
web UI…", then an empty `p[role=status]`. No `dl` remains on the page: `main fieldset` counts 3
with the gateway installed, 2 without. NS4c.3 (clean and dirty, `aria-disabled` Save, the leave
guard counting this section with the other two) and NS4c.4 (the empty check, which runs before the
confirm opens) apply unchanged. ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
[2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name))

**WA.2 The confirm opens.** "Move web UI…" on a dirty section that passes the empty check sends
nothing and renders, right after the button, `div#settings-web-confirm` `role="group"`
`aria-labelledby="settings-web-confirm-question"`, holding the question `p`, the Notices that apply
(WA.4), then `settings-web-move` "Move" (`.primary`, not `.danger`) and `settings-web-cancel`
"Cancel" (`.secondary`). The focus moves to Cancel. Cancel, or Escape anywhere in the group, closes
it, sends nothing, and puts the focus on `settings-web-save`. An edit of the box or the input while
it is open (and no request runs) closes it silently, the focus staying where the user is. A second
click on Move web UI… while it is open leaves it as it is. The group's `aria-describedby` lists
the ids of the Notices shown. (Asking first is the project's rule for an action hard to undo,
not a WCAG requirement: 3.3.4 covers legal, financial and data submissions only.
[2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
[2.1.1](https://www.w3.org/TR/WCAG22/#keyboard))

**WA.3 The question names the url.** With a url (section 4) the question is
`settings-web-move-question` with `{0}` the target and `{1}` the url; without one,
`settings-web-move-question-plain` and no Notice of WA.4 but `-unsaved`. Examples the tests pin
(page host `aorus.lan` unless said): `0.0.0.0:23611` names `http://aorus.lan:23611/`;
`192.168.1.5:23611` names `http://192.168.1.5:23611/`; `127.0.0.1:23611` names
`http://127.0.0.1:23611/`; `[::]:23611` under page host `[fe80::1]` names `http://[fe80::1]:23611/`;
ticked with `default` `127.0.0.1:23601` names `127.0.0.1:23601` and `http://127.0.0.1:23601/`;
`not-an-address` gets the plain question.

**WA.4 The warnings.** Each Notice of section 4 shows exactly under its condition: the
`-local` one for page host `aorus.lan` and target `127.0.0.1:23611` (with `{1}` the row's
`effective`), never for page host `127.0.0.1`, `localhost` or `[::1]`, nor for a non-loopback
target; the `-network` one for `effective` `127.0.0.1:23601` and target `0.0.0.0:23611` or
`192.168.1.5:23611`, never when `effective` is already not loopback; the `-unsaved` one while
the Gateway or Instances section is dirty, appearing and going live. None for
`effective` `0.0.0.0:23601`, page host `127.0.0.1`, target `0.0.0.0:23611` and clean sections.

**WA.5 The request.** Move sends exactly one `PUT /api/settings/web.listen` with
`Content-Type: application/json` and `{"value": <"" ticked, else the trimmed text>, "expected":
<the base, "" for null>}` (120 s limit). While it runs: the section's status says
`settings-web-moving`, Move, Cancel and `settings-web-save` are `aria-disabled` (a click sends
nothing), Escape does nothing, the group stays; the box and input stay editable (an edit does
not close the group now). On any answer the group closes before the outcome renders.

**WA.6 A 204 changed nothing.** The group closes, no panel, the sent value becomes the base, the
page reads once as NS4c.6 and the status says `settings-web-unchanged` with the fresh row's
`effective` (`save-saved` if that read fails or has none). The focus goes to
`settings-web-save`. ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**WA.7 A 200 is the panel.** On 200, the app (not the page) enters the moved state: the nav, the
Menu button and the session bar (user, Sign out) are not rendered; `main` holds only
`section#moved` (`aria-labelledby="moved-heading"`): `h1#moved-heading` `settings-web-moved-title`
(`tabindex="-1"`, focused once on arrival), `p` `settings-web-moved-text`, `a#moved-link` whose
`href` and text are the answer's `url` (`.mono`, same tab: no `target`, no `rel`), `p`
`settings-web-moved-back`, then `code#moved-command` with `settings-web-moved-command` filled with
the row's `effective` as the page last read it (the address the user came from). A 200 whose body
has no string `url` uses the url the question named; with neither, the link is left out and the
rest shows. The banner's mark stays. ([2.4.2](https://www.w3.org/TR/WCAG22/#page-titled) is kept
by the `h1`; [2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context): the sentence before
the link says where it goes)

**WA.8 Silence after the move.** From the 200 on: no request is sent by the app or a page (the
tests count `fetch` calls after the 200: zero, including after a hash change and after the time a
poll would fire); a reply landing afterwards from a request already in flight (401
`session-required`, 403 `session-not-administrator`, 503, a network failure) changes nothing: no
sign-in page, no alert, no Message, the panel and its focus stay; a hash change (the banner's home
link, the address bar) keeps the panel; the page's unsaved-changes guard is off (no
`beforeunload` prompt on following the link, no leave Dialog), whatever the other sections held.

**WA.9 Refusals and other failures.** As brief 55 NS4c.7 to NS4c.9 for this section, the group
closed first, the focus where those criteria put it (the field after a refusal; the box after a
409 with a Clash line; Save after a sign-in in the dialog). Texts by key: `gateway-port-in-use`
`api-gateway-port-in-use`; `bff-port-in-use` `api-bff-port-in-use`; `address-in-use`
`settings-port-held-instance` (the name as sent); `node-listen-invalid`,
`node-port-in-engine-range`, `node-listen-unavailable`, `engine-ports-invalid`
(`api-engine-ports-invalid`, the file's range) as NS4c.7; any other key `api-other`. 409:
NS4c.9. 401, 403, 503, 504 (then one read), anything else: NS4c.8; a 502 here is
`request-failed` (the write failed; the restart is scheduled only after it). The Gateway section
now shows `api-bff-port-in-use` for `bff-port-in-use` (55 NS4c.7 amended). After a failure Move
web UI… opens the confirm again on the next click.

**WA.10 The reworded texts.** `en_US.json` holds the three texts of section 3's second table;
`settings-port-held-bff` is gone (the strings test then finds no use of it). The instance page's
tests (35 P.3, P.4, P.6a, P.6b) still pass, since they read the key's text.

**WA.11 Keyboard and screen reader.** Tab order in the section: box, input (enabled), Use this
value (shown), Move web UI…, then in the group Move, Cancel, then Sign in (shown). Opening the
group, a screen reader hears "Cancel, button" inside the group named by the question, then the
Notices as its description. Enter in the input does not save or open the group
([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)). The status line is polite; the refusal and
alert are `role="alert"`. In the panel, Tab from the heading reaches the link, then nothing else
in `main`; the code is text, not a control. ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value),
[4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**WA.12 Layout and the UX check** (the designer's review measures; jsdom does not).
- The group sits in the control column (it is inside the fieldset's after-slot): at 1280 px its
  left edge is the box's (552 px, within 1 px), 16 px at 320; it starts `--space-3` (12 px) under
  Move web UI…; it is the app's `.confirm-group` with Move and Cancel in its `div.save-actions`, as
  every other Confirm in place (amended in review: the question, Notices and the button row keep
  that component's `--space-3` rhythm, not a new `--space-2` one); Move and Cancel are one row
  from the group's left edge, `--space-2` apart. The panel: the sign-in panel's surface (`--bg`, `--radius-card`, `--shadow`, a transparent
  1 px border forced colours draw, `--space-5` padding), at most 36rem wide, centred in `main`
  with `margin-inline: auto` (the signed-out shell, `.layout > main:only-child`); the link and the
  command wrap anywhere (`overflow-wrap: anywhere`) so an IPv6 url scrolls nothing sideways at
  320 px; the command in `--mono` (the `.mono` class). Text at 200 % and 1.4.12 spacing: nothing clipped.
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing),
  [2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum))
- `fe/ux/stub.py`: the `web.listen` default becomes `127.0.0.1:23601` (NS5c); `settings=weblocal`
  (the web row `value` null, `effective` `127.0.0.1:23601`); `settingsput=moved` (a `PUT
  /api/settings/web.listen` answers 200 `{"url": "http://[fd12:3456:789a:1::abcd]:23611/"}` and sets
  `session=out`, so every later request is 401); `settingsput=same` (204 with no body).
- `fe/ux/check.js`, amended: `settings-network` (`main dl.assets` count 0, `main fieldset` count
  3), `settings-network-no-gateway` (`dl.assets` 0, `fieldset` 2). New states:
  1. `settings-network-web-confirm`: `settings=weblocal`; fill `#settings-gateway-control` with
     `0.0.0.0:23610` (dirty), untick `#settings-web-box`, fill `#settings-web-control` with
     `[fd12:3456:789a:1::abcd]:23611`, click `#settings-web-save`; wait for `#settings-web-confirm`
     with the `-network` and `-unsaved` Notices; probe the focus on `#settings-web-cancel`.
  2. `settings-network-web-moved`: `settingsput=moved`; fill `#settings-web-control` with
     `[fd12:3456:789a:1::abcd]:23611`, save, Move; wait for `#moved-heading` focused; assert no
     `#nav`, no `#menu-button`, `#moved-link` with the url; then wait 1 s and assert the sign-in
     form is absent (the 401s do not land on it). Both at 320 px are the point (the IPv6 wrap).
  3. `settings-network-web-unchanged`: `settingsput=same`; tick `#settings-web-box`, save, Move;
     wait for the status with `settings-web-unchanged`'s start; no `#moved`.

Tests that change: `SettingsNetwork36.test.tsx` (NS3.6 reads the web UI's `dd`),
`SettingsNetworkSave55.test.tsx` line ~603 (`settings-port-held-bff` becomes
`api-bff-port-in-use`), any test counting the page's fieldsets or buttons; `App.tsx` gives the
page an `onMoved(url, back)` and owns the moved state. Code: `SettingsNetwork.tsx`, `App.tsx`,
`index.css` (the group's place, the panel), `en_US.json`, `fe/ux/stub.py`, `fe/ux/check.js`.

Clicks from the Overview: Network (1; 2 at 320), type, Move web UI… (2), Move (3), the link (4).
The move is rare and asked twice on purpose.

## 6. Out of scope

A reachability poll of the new address or an automatic redirect (the architecture's decision 4);
a Copy button for the url or the command (proposed next: principle 13, the command is what a user
types on another machine); refusing a loopback move from a remote browser (the user chose warn
and allow); the CLI's texts (NS5c); the models folder (NS6); the gateway switch (NS7); showing
the new address's state anywhere in the old tab.

## 7. Open for the coordinator

1. Decision 5 reuses the reworded `api-gateway-port-in-use` instead of the new key you named, and
   retires `settings-port-held-bff`: confirm before the tester starts (recommended: one rule, one
   text, and the "on any address" clause stays).
2. The button word "Move web UI…" instead of a "Save `<thing>`": confirm (recommended).
3. NS5c must ship `web.listen`'s `default` as `127.0.0.1:23601` before WA.3's ticked example can
   hold against the real bff; the fe reads whatever `default` the row carries.
