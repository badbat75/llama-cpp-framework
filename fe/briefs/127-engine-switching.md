# Brief 127: instances started on request, and instances that take turns (GW10)

Criteria **GW10.1** to **GW10.34**; test names cite them so. No em-dashes. Design: `ARCHITECTURE.md`
"Switching engines". Three sub-slices, each read on its own with sections 1 to 3: **GW10a** the API
(section 3), **GW10b** the instance page (section 4), **GW10c** the tiles, the switch in progress and the
gateway page (section 5). GW10b and GW10c ship only once the gateway obeys (GW7a): until then the texts
would promise what no request does.

## 1. Decisions

| Question | Decision and reason |
| --- | --- |
| Where it is set | **On the instance page only**, in a new section `On request` after Instance profile and before Address. The Overview tile shows it and its name leads there: Overview, tile, tick is 2 clicks, the limit of `fe/DESIGN.md` principle 7. Not on the tile: a tick there could stop other instances and has no room to say so. |
| How instances become alternatives | **Tick the other instances, never type a word.** The page asks "Takes turns with" and lists the node's other instances; one Save sets the whole set, from any member's page. Two instances: open one, Start on request, tick the other, tick the offer below, Save (5 clicks). NemoChonk on llama.cpp, NemoChonk and Swift on Strata: open one, Start on request, two ticks, the offer, Save (6 clicks), nothing on the other two pages. With one word per instance it would be three pages and three identical words to type. |
| The words | "Start on request" beside "Start at boot" (the same kind of permission), and "Takes turns with". "Exclusive group" and the group's word are never shown. On purpose `pai` differs: `pai instance group <id> <word>` keeps the word, for scripts; the field's About names it (GW10.29). |
| Two permissions, not one | Start on request says that requests may start **and stop** an instance; Takes turns with says which ones cannot run together. A request stops only what a request can bring back (user, 2026-12-23): an instance without Start on request is never stopped by one and, while it runs, keeps its alternatives from starting. The page says both sides of that block before Save. |
| Both are needed for a pair to alternate | **Save turns offers, in one checkbox, to turn Start on request on for every instance of the set that lacks it**, named in its label (GW10.25). Without it each instance's own page must be opened, and turns saved without marks only block. **Not ticked beforehand**: the user's rule is that the mark is off until set, and it is a permission on other instances. It costs one click. |
| Turns need Start on request | With Start on request off on this instance, no box can be newly ticked (user, 2026-12-23: turns make no sense then; GW10.32). Saved ticks stay, because they still protect: while this instance runs, no request starts one it cannot share the GPUs with. They can be unticked, so there is no dead end. A rule of this page alone: the API and `pai` keep accepting such a set. |
| How it is written | Start on request writes at once, as Start at boot. Takes turns with has its own Save: it is a set, and its effect must be read before it is written. |
| A switch in progress | A sentence under the state, on the three places that show the state. The State badge keeps the five real states: an instance that will stop once idle **is** running, and still takes requests. |

Reasons are preferences, except where a criterion is cited.

## 2. Words used below

- **Name**: `instanceName` (label, else `<engine> :<port>`). **Names joined**: in the instance list's
  order, joined by `, ` (as `RestartOffer.tsx`).
- **Alternatives** of an instance: the other rows whose `group` equals its own non-null `group`. An
  instance alone in its group has none and reads exactly as one with no group.
- **Marked**: `startOnRequest` true.

## 3. The API (GW10a; for `api-contract.md`)

| Route | Shape |
| --- | --- |
| `GET /api/instances`, three new fields a row | `group`: the word or `null`. `startOnRequest`: a boolean; **`null` when the two keys could not be read** (then `group` is `null` too). `switching`: `null`, or `{"phase": "waiting"\|"stopping"\|"starting", "target": "<id>", "stopping": ["<id>", ...]}`, `stopping` empty in the phase `starting`, the same object on the target's row and on each row of `stopping`, `null` on every other row |
| `PUT /api/instances/{id}/start-on-request` | `{"enabled": <bool>}`; 200 `{"enabled": <bool>}`, read back, as `/boot` |
| `PUT /api/instances/{id}/turns` | `{"with": ["<id>", ...]}`, the whole set of alternatives, `[]` for none; 204 |
| `GET /api/gateway/routes`, two new fields an instance | `startable` (marked, stopped or failed, with models, not being re-keyed, and **no unmarked member of its group up**: such a member blocks it) and `switching` as above |

**GW10.1** `PUT .../turns` makes the group exactly `{id}` plus `with`:
- the word is `{id}`'s own when it has one, else the first of `with` whose group holds no instance outside
  the new set, else a new `turns-<8 hex digits>` no row uses; the user is never asked for it;
- with `with` not empty, a member of `{id}`'s old group that is not in `with` leaves it; with `with` empty,
  only `{id}` leaves and the others stay together;
- an instance of `with` that is in another group moves.

**GW10.2** Refused before anything is written: 409 `exclusive-group-boot` `[name, group]` when two of the
new set start at boot (`name`: one of them that is not `{id}`); 404 `client-no-instance` for an unknown id in
the path or in `with`; 400 `instance-malformed` for another body, for `{id}` itself in `with` or a repeat.
409 `instance-rekeying` as its other writes. The rest as `/boot`'s errors.

**GW10.3** The route is one manager verb, `SetInstanceTurns(id, with)`: the set is written whole or not at
all, and the manager picks the word and judges GW10.2 (`ARCHITECTURE.md` "Instances that take turns, and the
switch shown").

**GW10.4** `group`, the mark and `switching` come from the manager's instance rows; `startable` from the
gateway's synopsis, made false by the bff for a blocked instance.

`instance-bad-group` cannot come from the page, which sends no word; it needs no text (the default,
`request-failed`).

## 4. The instance page (GW10b)

```
On request                                                                (h2)
Start on request [About]   [x] start it when a client asks the gateway for one of its models
                           (status line)
Takes turns with [About]   [x] NemoChonk Strata
                           [ ] llama.cpp :23621
                               Takes turns with Reranker
What requests do           - A request for one of its models starts this instance when ...
                           - A request for a model of these can stop this instance ...
                           - ...
                           [ ] also turn on Start on request for: NemoChonk Strata
                           [Save turns]
                           (status line)
```

**GW10.5 When it shows.** `section#on-request`, its `h2` `on-request-title`, shown when the shell's
`gatewayInstalled` is `true`; while that is `null`, or `false`, nothing (no gateway, no requests:
principle 4). The `h2` has no About: each field has its own (GW10.27).

**GW10.6 Unreadable.** `startOnRequest` `null`, absent or no boolean: the heading and
one paragraph `on-request-load-failed`, no control. The list's 5 s poll brings the controls when it can.

**GW10.7 Start on request.** A Checkbox field as Start at boot, label `on-request-start-label`, toggle
`on-request-start-toggle`, ticked from the row's `startOnRequest`. A change writes at once; busy, sign-in,
alert and re-read as `Boot` (`InstancePage.tsx`). The status line after a 200: `on-request-start-on` or
`on-request-start-off`. After a failure the box shows the value read again, else the previous one.

**GW10.8 Takes turns with.** A `fieldset`, legend `on-request-turns-label`, with one checkbox per other
instance of the node, both engines, in the list's order, labelled by its Name (1.3.1). It starts ticked for the alternatives. Under
a Name that has alternatives **outside** this instance's own group, `--muted` and named by the box's
`aria-describedby`: `on-request-turns-already`, `{0}` their names joined. With Start on request off, GW10.32.

**GW10.9 No other instance.** With no other instance, in place of the checkboxes and Save turns:
`on-request-turns-alone`.

**GW10.10 What requests do.** A `ul` (`role="list"`) labelled by the visible `on-request-effects-label`, computed from the **ticks as
they are now**, saved or not, and from the marks, the offer of GW10.25 counting as given, for the ticked instances, while it is ticked. "This one marked" is its own saved mark, never the offer. The table holds with the mark off too: `never`, and `blocks` while saved ticks remain.
Items in this order, each only when its condition holds (T the ticked instances, TM those of T that are
marked, TU those that are not; one whose mark is null is in neither, and then nothing is said of all of them: no "No other instance stops", no "requests can start each of them"):

| Condition | Key |
| --- | --- |
| this one not marked | `on-request-effect-never` |
| not marked, TM not empty | `on-request-effect-blocks`, `{0}` TM |
| marked, TM empty | `on-request-effect-starts` |
| marked, TM not empty | `on-request-effect-stops-others`, `{0}` TM |
| marked, TM not empty | `on-request-effect-stops-this`, `{0}` TM |
| TU not empty | `on-request-effect-unmarked`, `{0}` TU, each an instance link |
| marked, TU not empty | `on-request-effect-blocked`, right after the line above, whose names it speaks of |
| marked, TM not empty | `on-request-effect-wait` |
| T empty and two or more saved alternatives | `on-request-effect-rest`, `{0}` the saved alternatives |
| a ticked one leaves alternatives that are not ticked and not in this group | `on-request-effect-moves`, `{0}` it, `{1}` those; one item each |

It is not a live region: Save turns has `aria-describedby` on the `ul`, so it is heard before the write.
The list comes **before** Save turns, drawn and in the DOM (1.3.2).

**GW10.25 The offer.** Between the effects and Save turns, one checkbox labelled `on-request-turns-also`,
`{0}` the names joined of the instances of T without the mark, never this one, shown only while this one is
marked and those are not empty; not ticked at first, and unticked again when it goes away. Ticked, Save turns first sends
`PUT .../turns` (left out when the set is unchanged), then, after its 204, `PUT .../start-on-request`
`{"enabled": true}` for each named instance, one after the other in the list's order. Not atomic on purpose:
a mark missing only blocks, and the offer then names what is left. If one fails, the rest are not sent:
alert `on-request-turns-also-failed`, `{0}` those left (after a 401, `session-ended-retry` with Sign in), the
instances read again and the box still ticked, so Save turns retries.

**GW10.11 Save turns.** `button.secondary` `on-request-turns-save`, `aria-disabled` while the ticks equal
the saved set with the offer not ticked, or a write is open. With Start on request off it is drawn as ever and works once a saved tick is taken off. It sends the ticked ids to `PUT .../turns`. No confirmation: nothing is
stopped by the save itself. After the 204: status `on-request-turns-saved` with `{0}` T, `on-request-turns-saved-marked` when the offer was ticked, or
`on-request-turns-none` with T empty; the instances are read again. Focus stays on the button.

**GW10.12 Unsaved ticks.** (Turning Start on request off: GW10.33.) They, and a ticked offer, join the page's unsaved-changes question, as the address does. A poll does
not move an edited tick; with no edit, the ticks follow the poll. An instance that disappears loses its box.

**GW10.13 Failures of Save turns.** `role="alert"` under the button, the ticks kept, the instances read
again: `exclusive-group-boot` gives `on-request-turns-boot` with `{0}` the first arg; `client-no-instance`
gives `on-request-turns-gone`; every other key as `failureText`; 401 with Sign in, which returns focus to Save turns
(3.3.1, 4.1.3).

**GW10.14 Start at boot's refusal** speaks the same words: `api-exclusive-group-boot` changes to the text
of section 6 (its copies: `fe/src/test/bff.ts`; the test: `Boot.test.tsx`).

**GW10.15 Keyboard and size.** Tab: About Start on request, Start on request, About Takes turns
with, the turns boxes in order, the links of
`on-request-effect-unmarked`, the offer, Save turns (2.4.3). Each box and link at least 24 by 24 px (2.5.8). At 320 px
and at 200 % text a 64-character label wraps beside its box, no sideways scroll (1.4.10, 1.4.4).
A label never drops under its box, at any width: its lines start at one left edge, 8 px after the box, whose centre
is the first line's. The offer names three instances in the user's own case, so this shows at 1280 px too.

## 5. The tile, the switch, the gateway page (GW10c)

**GW10.16 The tile.** After Start at boot in `dl.tile-facts`: `on-request-start-label` with
`instances-boot-on`, **only when marked**; then `on-request-turns-label` with the alternatives' names joined, **only when
there are some**. A stopped instance that a request would start is therefore `Stopped` and
`Start on request On`. A node that uses neither looks as today. While any listed instance has `switching` not null, the Overview reads the
list again at the action interval until the first good read with none (not while the page is hidden or
left); otherwise it does not poll.

**GW10.17 The switch line.** With `switching` not null, one paragraph `.switching`, body colour, no icon,
right under the state row on the instance page (after the failure's reason) and right under the head row on
the tile:

| Row | `phase` | Key |
| --- | --- | --- |
| the target | `waiting`, `stopping` | `switching-waits`, `{0}` the names of `stopping` |
| the target | `starting` | `switching-starting` |
| in `stopping` | `waiting` | `switching-when-idle`, `{0}` the target |
| in `stopping` | `stopping` | `switching-stops`, `{0}` the target |
| in `stopping` | `starting`, or any unknown phase | no line |

On a failed tile the line comes after the failure's reason, as on the instance page.

The line never repeats the badge beside it (`Starting`, `Stopping`), and the 2 minutes are said because an idle
instance that does not stop looks stuck. An id with no row in the list is `name-unread`. The badge, its word and the run buttons are unchanged: Start, Stop and Restart act as the
state says (a person's action wins, in the manager).

**GW10.18 Not announced.** Nobody on the page asked for the switch: the line is shown, not a live region,
as an unasked state change (`fe/DESIGN.md` 5.2 State badge).

**GW10.19 The gateway page, a model's word.** The first that holds:

| Condition | Word |
| --- | --- |
| `available` false | `gateway-routes-unavailable`, as today |
| an instance `routed` | `gateway-routes-available`, as today |
| an instance `startable` or with `switching` not null | `gateway-routes-on-request`, hollow circle in `--success` |
| otherwise (blocked, or started by hand and not ready) | `gateway-routes-unavailable` |

The word carries the difference, not the shape (1.4.1).

**GW10.20 An instance line.** After the badge, one reason at most, in `span.gateway-routes-reason`: the
line of GW10.17 when there is one; else for `startable`, `gateway-routes-startable`; else, for a model with
`available` true and none `routed`, an instance `inactive` or `failed`, `gateway-routes-blocked` (with the
condition below); else today's reasons. Blocked is shown only when the instance rows of
`GET /api/instances` say that the instance has `startOnRequest` and a `group`, and that another member of that
group is running or starting with `startOnRequest` false, or serves no model (no model of the routes answer names
it; 2026-12-23, as the manager refuses it); rows not read or unreadable: no such line
(coordinator, 2026-12-23: two instances can serve one name). Its `{0}` names that running unmarked member,
the first in the list's order when there are several. The rows are the last good ones: a failed read keeps
them. Before the first good read an instance with `switching` shows no line, never `name-unread`.

**GW10.21 What is said.** The status region of GS111.19 follows the word: Available and On request both
count as available, so a switch says nothing (one every few minutes would talk over the page); a model that
becomes blocked is "no longer available".

**GW10.22 Old answers.** `startable` absent is false, `switching` absent or of another shape is `null`, and an
answer whose instances all lack `startable` is read by `available` and `routed` alone, as today.

**GW10.26 The way to it.** On the gateway page, one paragraph `p.muted#gateway-routes-on-request-hint`,
`gateway-routes-on-request-hint`, right after `gateway-routes-intro` in the Models offered section, shown when the
last good answer lists at least one instance, whatever its state or marks: the answer does not say which running
instances are marked, and a line that came and went at each switch would move the list. Not shown while loading,
with no model offered, or with the gateway off or starting. No link of its own (the instance names below are
links), not a live region.

**GW10.23 UX check states**, 1280 and 320 px, light and dark, axe, no sideways scroll. Stub `turns=`:
(during `stop` the stopped row is `deactivating`, during `start` the target is `activating`, in the list and in the
gateway's answer) `none` (no group, no mark, `switching` null; the default), `set` (two Strata and one llama.cpp instance in one group, two marked,
the embedder outside), `blocked` (the same, the unmarked one running), `wait`, `start`, `unread`, `boot` (the PUT answers 409). States:
`instance-on-request` (none), `-set`, `-offer` (ticked), `-boot` (the alert), `-unread`, `-long` (64-character label);
`instances-turns` and `instances-turns-wait` (tiles); `settings-gateway-routes-on-request`,
`-wait`, `-start`, `-blocked`. Existing instance page states that click by position gain controls before Address:
check their chains.

**GW10.24 Composition** (for the review, from screenshots): boxes, status lines and effects share the
control column's left edge, the effects' bullets inside it (at 320 px and 200 % text too); `--space-3` between the
effects, the offer and Save turns; a `on-request-turns-already` line is nearer to its own Name than to the next box; the tile's turns names wrap in the box without widening it; the tiles of a
row keep their run buttons whole.

## 5a. An About on each field (GW10d; user, 2026-12-23)

The user could not tell from the page how Takes turns with works: its explanation sat in one long text on the
section's title, away from the field. **Each field gets its own About; the title's goes**, since nothing would be
left in it that a field does not say. The list What requests do stays: it is always shown and says what the ticks do
to the instances by name, where an About explains the idea.

**GW10.27 The title.** `section#on-request`'s `h2` holds `on-request-title` alone: no button, no hint under it. The
key `on-request-hint` is removed (`en_US.json`, `fe/src/test/bff.ts`). With the section unreadable (GW10.6)
there is no About at all.

**GW10.28 Start on request.** The Checkbox field gets `hint` = `on-request-start-hint` (the prop it has already, as
Start at boot). Button named "About Start on request" in the legend, `aria-expanded` false at first,
`aria-controls` the id `<fieldId>-start-hint`; pressed, the text shows under the box and its status line, one
paragraph a line; pressed again, it hides (4.1.2).

**GW10.29 Takes turns with.** The same on the Group field: `hint` = `on-request-turns-hint`, button "About Takes
turns with", id `<fieldId>-turns-hint`, the text under the boxes. Also with no other instance (GW10.9). The two open
and close apart from each other; opening one changes no tick, writes nothing and leaves focus on its button (3.2.2).

**GW10.30 Order and names.** Tab as GW10.15 now says: each About before its own field's controls (2.4.3). The groups
stay named "Start on request" and "Takes turns with", without "About" (1.3.1). The boxes are not described by the
hint: it is long, and the button is the Tab stop just before them.

**GW10.31 UX check.** New state `instance-on-request-about` (`session=admin&turns=set`, `#/instances/default`), both
opened: click `main section#on-request fieldset[aria-labelledby$="-start-label"] button.about`, then
`main [id$="-request-start-hint"] p`; click the same with `-turns-label`, then `main [id$="-request-turns-hint"] p`.
At 1280 px both texts sit in the control column; no sideways scroll at 320 px. The states of GW10.23 stay as they
are: none opens the title's About.

**GW10.32 Ticking needs Start on request.** While this instance's mark is off, a turns box that is not in the
**saved** set is `aria-disabled`: drawn inactive, still a Tab stop, pressing it changes nothing. A box in the saved set
stays active, both to untick and to tick again before Save. While at least one box is inactive for this, one line
`p.field-hint#on-request-turns-need-start`, `on-request-turns-need-start`, stands above the boxes, and each of those
boxes names it in `aria-describedby`, after its `on-request-turns-already` line (1.3.1, 3.3.2). It is no live region.
Not shown with no other instance (GW10.9), nor when every other instance is in the saved set.

**GW10.33 Turning it on and off.** The rule follows the mark as the server answered it, not the click: after the 200
that turns it on, the line goes and the boxes are active at once, before the list is read again; a failed write changes nothing. Turned off, here or
elsewhere (the poll), saved ticks stay, saved ticks taken off and not saved stay off, and new ticks not saved go,
with the offer; nothing is written to the turns. Focus stays on the Start on request box.

**GW10.34 Clearing with it off.** Untick the saved ones, Save turns: one `PUT .../turns` with what is left, no
`start-on-request`, then `on-request-turns-saved` or `on-request-turns-none` as GW10.11. The boxes saved off are
then inactive and the line shows; focus stays on Save turns.

UX check for these: new state `instance-on-request-off` (`turns=off`: the page's instance unmarked, in one group with
NemoChonk Strata marked and Swift Strata unmarked, the Embedder outside), expecting the line, a ticked box without
`aria-disabled`, and `on-request-effect-blocks`. `turns=unmarked` (`instance-on-request-offer-three`) changes: the page's
instance is marked and **three** others, the Embedder included, are in its group without the mark, or the offer
would not show or name three.

Tests to amend: `OnRequest10b.test.tsx` GW10.5 (no About in the `h2`) and GW10.15 (two About stops). No new
component, style or token; `HintToggle`, `Hint` and the `about` state leave `OnRequest.tsx`.

## 6. Strings (`fe/src/strings/en_US.json`)

| Key | English |
| --- | --- |
| `on-request-title` | `On request` |
| `on-request-start-hint` | `Clients ask the gateway for a model by its name. With this ticked, a request for a model that no running instance serves can start this instance, if it has that model. The client waits while it starts.\nThe tick also lets requests stop this instance, but only to make room for one it takes turns with. Its next request starts it again.\nUnticked, no request starts or stops it, and no new turns can be set below. Start, Stop and Start at boot stay yours.\nIn pai: "pai instance gateway-start".` |
| `on-request-turns-hint` | `Tick the instances that do not fit in the GPUs together with this one: requests then run only one of them at a time. Leave out those that can run beside it.\nWhen a client asks for a model of a stopped one, the server stops the running one and starts the other in its place. The running one is not cut off: it runs for at least 2 minutes, and goes on serving its own clients until it has nothing left to answer. The new request waits at most 15 minutes, then its client is told to try again later.\nThe one that stopped is not lost: the next request for one of its models brings it back, in the same way.\nA tick counts in both directions, so it shows on the other instance's page too, and all the ticked ones take turns with each other.\nTurns alone start and stop nothing, so a box can be ticked only with Start on request on, and the other instances need it on too. An instance without it is never stopped by a request, and while it runs no request can start the others. Turning it off here keeps the saved turns for that reason; untick them and save to end it.\nIn pai: "pai instance group".` |
| `on-request-load-failed` | `Whether requests start this instance could not be read.` |
| `on-request-start-label` | `Start on request` |
| `on-request-start-toggle` | `start it when a client asks the gateway for one of its models` |
| `on-request-start-on` | `Requests for its models now start this instance when it is stopped.` |
| `on-request-start-off` | `Requests no longer start or stop this instance.` |
| `on-request-turns-label` | `Takes turns with` |
| `on-request-turns-already` | `Takes turns with {0}` |
| `on-request-turns-need-start` | `To tick an instance here, first turn on Start on request.` |
| `on-request-turns-alone` | `This node has no other instance.` |
| `on-request-turns-save` | `Save turns` |
| `on-request-turns-saved` | `Saved: this instance takes turns with {0}. Nothing was stopped.` |
| `on-request-turns-also` | `also turn on Start on request for: {0}` |
| `on-request-turns-saved-marked` | `Saved: this instance takes turns with {0}, and requests can start each of them.` |
| `on-request-turns-also-failed` | `The turns are saved, but Start on request could not be turned on for: {0}. Save turns tries again.` |
| `on-request-turns-none` | `Saved: this instance takes turns with no other.` |
| `on-request-turns-boot` | `Not saved: only one of the instances that take turns can start with the system, and {0} already does. Turn off Start at boot on all but one.` |
| `on-request-turns-gone` | `Not saved: one of these instances is no longer there. The list was read again.` |
| `on-request-effects-label` | `What requests do` |
| `on-request-effect-never` | `No request starts or stops this instance: its models answer only while it runs.` |
| `on-request-effect-blocks` | `While this instance runs, no request can start these: {0}.` |
| `on-request-effect-starts` | `A request for one of its models starts this instance when it is stopped. No other instance stops.` |
| `on-request-effect-stops-others` | `A request for one of its models starts this instance when it is stopped. Whichever of these is running stops first: {0}.` |
| `on-request-effect-stops-this` | `A request for a model of these can stop this instance: {0}.` |
| `on-request-effect-unmarked` | `No request starts or stops these, because Start on request is off on them: {0}.` |
| `on-request-effect-blocked` | `While one of them runs, no request can start this instance.` |
| `on-request-effect-wait` | `The running instance first finishes what it is answering, and runs for at least 2 minutes. A request for another waits up to 15 minutes, then the client is told to try again later; steady use can cause that.` |
| `on-request-effect-rest` | `These still take turns with each other: {0}.` |
| `on-request-effect-moves` | `{0} no longer takes turns with {1}.` |
| `switching-waits` | `A client asked for it: it starts when {0} has stopped.` |
| `switching-starting` | `A client asked for it.` |
| `switching-when-idle` | `A client asked for {0}: this instance stops when it has finished answering, after running for at least 2 minutes.` |
| `switching-stops` | `Making room for {0}, which a client asked for.` |
| `gateway-routes-on-request` | `On request` |
| `gateway-routes-startable` | `A request starts it.` |
| `gateway-routes-on-request-hint` | `To let requests start a stopped instance, open its page and see On request.` |
| `gateway-routes-blocked` | `Cannot start on request: {0} is running, and requests cannot stop it.` |
| `api-exclusive-group-boot` (changed) | `Not changed: {0} takes turns with this instance and already starts with the system. Turn that off first.` |

In the two hints `\n` parts paragraphs, as `Hint` draws them. "2 minutes" is the manager's `STAY` (`switcher.rs`), "15 minutes" the gateway's bound on a held request
(GW7a): the slice that changes one changes the text.

## 7. Left out

- The group's word, as a field or shown; naming a set of turns; settings for the 2 and 15 minutes.
- Setting either from the Overview or the gateway page (section 1); a "switch now" button: Start and Stop do it.
- A countdown, the waiting requests, who asked, past switches, and why a request was refused (busy, or
  the ten minutes after a failed start): the instance's Failed state gives its reason and the manager's log
  the rest. Showing the ten minutes is the first thing to add if it puzzles anyone.
- A note that the gateway is off: its page says it.
- Windows, until its gateway ships (GW8): GW10.5 hides the section.

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/ (1.3.1, 1.3.2, 1.4.1, 1.4.4, 1.4.10, 2.4.3, 2.5.8, 3.2.2, 3.3.1, 3.3.2,
4.1.2, 4.1.3).
