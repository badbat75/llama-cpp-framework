# Brief 127: instances started on request, and instances that take turns (GW10)

Criteria **GW10.1** to **GW10.24**; test names cite them so. No em-dashes. Design: `ARCHITECTURE.md`
"Switching engines". Three sub-slices, each read on its own with sections 1 to 3: **GW10a** the API
(section 3), **GW10b** the instance page (section 4), **GW10c** the tiles, the switch in progress and the
gateway page (section 5). GW10b and GW10c ship only once the gateway obeys (GW7a): until then the texts
would promise what no request does.

## 1. Decisions

| Question | Decision and reason |
| --- | --- |
| Where it is set | **On the instance page only**, in a new section `On request` after Instance profile and before Address. The Overview tile shows it and its name leads there: Overview, tile, tick is 2 clicks, the limit of `fe/DESIGN.md` principle 7. Not on the tile: a tick there could stop other instances and has no room to say so. |
| How instances become alternatives | **Tick the other instances, never type a word.** The page asks "Takes turns with" and lists the node's other instances; one Save sets the whole set, from any member's page. Two instances: open one, tick the other, Save (3 clicks). NemoChonk on llama.cpp, NemoChonk and Swift on Strata: open one, two ticks, Save (4 clicks), nothing on the other two pages. With one word per instance it would be three pages and three identical words to type. |
| The words | "Start on request" beside "Start at boot" (the same kind of permission), and "Takes turns with". "Exclusive group" and the group's word are never shown. On purpose `pai` differs: `pai instance group <id> <word>` keeps the word, for scripts; the section's About names it. |
| Two permissions, not one | Start on request says who may be **started**; Takes turns with says who may be **stopped**. An instance that is not ticked for Start on request is still stopped by its alternatives, so the page says so before Save. |
| How it is written | Start on request writes at once, as Start at boot. Takes turns with has its own Save: it is a set, and its effect must be read before it is written. |
| A switch in progress | A sentence under the state, on the three places that show the state. The State badge keeps the five real states: an instance ending its answers **is** running. |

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
| `GET /api/instances`, three new fields a row | `group`: the word or `null`. `startOnRequest`: a boolean; **`null` when the two keys could not be read** (then `group` is `null` too). `switching`: `null`, or `{"phase": "draining"\|"stopping"\|"starting", "target": "<id>", "stopping": ["<id>", ...]}`, the same object on the target's row and on each row of `stopping`, `null` on every other row |
| `PUT /api/instances/{id}/start-on-request` | `{"enabled": <bool>}`; 200 `{"enabled": <bool>}`, read back, as `/boot` |
| `PUT /api/instances/{id}/turns` | `{"with": ["<id>", ...]}`, the whole set of alternatives, `[]` for none; 204 |
| `GET /api/gateway/routes`, two new fields an instance | `startable` (the manager's: marked, stopped or failed, with models, not being re-keyed) and `switching` as above |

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

**GW10.3** The route's writes are one per changed instance (`SetInstanceGroup`), leavers first. If one
fails after another succeeded, the error is answered and the page shows what is true (GW10.13). Whether one
manager verb should do it whole is the architect's call; the route does not change.

**GW10.4** What does not exist yet, for the coordinator: the manager's `Instances` rows carry neither key,
and nothing but `EngineSync`, which only the gateway may call, tells a switch in progress. Both must be
readable by the bff.

`instance-bad-group` cannot come from the page, which sends no word; it needs no text (the default,
`request-failed`).

## 4. The instance page (GW10b)

```
On request   [About]                                                      (h2)
Start on request           [x] start it when a client asks the gateway for one of its models
                           (status line)
Takes turns with           [x] NemoChonk Strata
                           [ ] llama.cpp :23621
                               Takes turns with Reranker
What requests do           - A request for one of its models starts this instance when ...
                           - A request for a model of these can stop this instance ...
                           - Before a stop, ...
                           [Save turns]
                           (status line)
```

**GW10.5 When it shows.** `section#on-request`, its `h2` `on-request-title`, shown when the shell's
`gatewayInstalled` is `true`; while that is `null`, or `false`, nothing (no gateway, no requests:
principle 4). About, on the `h2`, holds `on-request-hint`.

**GW10.6 Unreadable.** `startOnRequest` `null`, absent or no boolean: the heading and
one paragraph `on-request-load-failed`, no control. The list's 5 s poll brings the controls when it can.

**GW10.7 Start on request.** A Checkbox field as Start at boot, label `on-request-start-label`, toggle
`on-request-start-toggle`, ticked from the row's `startOnRequest`. A change writes at once; busy, sign-in,
alert and re-read as `Boot` (`InstancePage.tsx`). The status line after a 200: `on-request-start-on` or
`on-request-start-off`. After a failure the box shows the value read again, else the previous one.

**GW10.8 Takes turns with.** A `fieldset`, legend `on-request-turns-label`, with one checkbox per other
instance of the node, both engines, in the list's order, labelled by its Name (1.3.1). It starts ticked for the alternatives. Under
a Name that has alternatives **outside** this instance's own group, `--muted` and named by the box's
`aria-describedby`: `on-request-turns-already`, `{0}` their names joined.

**GW10.9 No other instance.** With no other instance, in place of the checkboxes and Save turns:
`on-request-turns-alone`.

**GW10.10 What requests do.** A `ul` (`role="list"`) labelled by the visible `on-request-effects-label`, computed from the **ticks as
they are now**, saved or not, and from the marks. Items in this order, each only when its condition holds
(T the ticked instances, TM those of T that are marked):

| Condition | Key |
| --- | --- |
| this one not marked | `on-request-effect-never` |
| marked, T empty | `on-request-effect-starts` |
| marked, T not empty | `on-request-effect-stops-others`, `{0}` T |
| TM not empty | `on-request-effect-stops-this`, `{0}` TM |
| T has unmarked ones | `on-request-effect-unmarked`, `{0}` those, each an instance link |
| either `...-stops-...` shows | `on-request-effect-wait` |
| T empty and two or more saved alternatives | `on-request-effect-rest`, `{0}` the saved alternatives |
| a ticked one leaves alternatives that are not ticked and not in this group | `on-request-effect-moves`, `{0}` it, `{1}` those; one item each |

It is not a live region: Save turns has `aria-describedby` on the `ul`, so it is heard before the write.
The list comes **before** Save turns, drawn and in the DOM (1.3.2).

**GW10.11 Save turns.** `button.secondary` `on-request-turns-save`, `aria-disabled` while the ticks equal
the saved set or a write is open. It sends the ticked ids to `PUT .../turns`. No confirmation: nothing is
stopped by the save itself. After the 204: status `on-request-turns-saved` with `{0}` T, or
`on-request-turns-none` with T empty; the instances are read again. Focus stays on the button.

**GW10.12 Unsaved ticks.** They join the page's unsaved-changes question, as the address does. A poll does
not move an edited tick; with no edit, the ticks follow the poll. An instance that disappears loses its box.

**GW10.13 Failures of Save turns.** `role="alert"` under the button, the ticks kept, the instances read
again: `exclusive-group-boot` gives `on-request-turns-boot` with `{0}` the first arg; `client-no-instance`
gives `on-request-turns-gone`; every other key as `failureText`; 401 with Sign in, which returns focus to Save turns
(3.3.1, 4.1.3).

**GW10.14 Start at boot's refusal** speaks the same words: `api-exclusive-group-boot` changes to the text
of section 6 (its copies: `fe/src/test/bff.ts`; the test: `Boot.test.tsx`).

**GW10.15 Keyboard and size.** Tab: About, Start on request, the turns boxes in order, the links of
`on-request-effect-unmarked`, Save turns (2.4.3). Each box and link at least 24 by 24 px (2.5.8). At 320 px
and at 200 % text a 64-character label wraps beside its box, no sideways scroll (1.4.10, 1.4.4).

## 5. The tile, the switch, the gateway page (GW10c)

**GW10.16 The tile.** After Start at boot in `dl.tile-facts`: `on-request-start-label` with
`instances-boot-on`, **only when marked**; then `on-request-turns-label` with the alternatives' names joined, **only when
there are some**. A stopped instance that a request would start is therefore `Stopped` and
`Start on request On`. A node that uses neither looks as today.

**GW10.17 The switch line.** With `switching` not null, one paragraph `.switching`, body colour, no icon,
right under the state row on the instance page (after the failure's reason) and right under the head row on
the tile:

| Row | `phase` | Key |
| --- | --- | --- |
| the target | `draining`, `stopping` | `switching-waits`, `{0}` the names of `stopping` |
| the target | `starting` | `switching-starting` |
| in `stopping` | `draining` | `switching-ends-answers`, `{0}` the target |
| in `stopping` | `stopping` | `switching-stops`, `{0}` the target |
| in `stopping` | `starting`, or any unknown phase | no line |

An id with no row in the list is `name-unread`. The badge, its word and the run buttons are unchanged: Start, Stop and Restart act as the
state says (a person's action wins, in the manager).

**GW10.18 Not announced.** Nobody on the page asked for the switch: the line is shown, not a live region,
as an unasked state change (`fe/DESIGN.md` 5.2 State badge).

**GW10.19 The gateway page, a model's word.** Three words, from the answer: `available` false,
`gateway-routes-unavailable`; `available` true and an instance `routed`, `gateway-routes-available`;
`available` true and none `routed` but one `startable` or a target in `switching`,
`gateway-routes-on-request` with the hollow circle in `--success`; `available` true otherwise, as
today. The word carries the difference, not the shape (1.4.1).

**GW10.20 An instance line.** After the badge, one reason at most, in `span.gateway-routes-reason`: the
line of GW10.17 when there is one; else for `startable`, `gateway-routes-startable`; else
today's reasons.

**GW10.21 What is said.** The status region of GS111.19 is unchanged: it follows `available`, so a model
that goes from Available to On request and back says nothing. A switch every few minutes would otherwise talk
over the page.

**GW10.22 Old answers.** `startable` absent is false, `switching` absent or of another shape is `null`: the
page renders as today.

**GW10.23 UX check states**, 1280 and 320 px, light and dark, axe, no sideways scroll. Stub `turns=`:
`none` (no group, no mark, `switching` null; the default), `set` (two Strata and one llama.cpp instance in one group, two marked,
the embedder outside), `drain`, `start`, `unread`, `boot` (the PUT answers 409). States:
`instance-on-request` (none), `-set`, `-boot` (the alert), `-unread`, `-long` (64-character label);
`instances-turns` and `instances-turns-drain` (tiles); `settings-gateway-routes-on-request`,
`-drain`, `-start`. Existing instance page states that click by position gain controls before Address:
check their chains.

**GW10.24 Composition** (for the review, from screenshots): boxes, status lines and effects share the
control column's left edge; the tile's turns names wrap in the box without widening it; the tiles of a
row keep their run buttons whole.

## 6. Strings (`fe/src/strings/en_US.json`)

| Key | English |
| --- | --- |
| `on-request-title` | `On request` |
| `on-request-hint` | `A client asks the gateway for a model by its name. When no running instance serves it, the server can start one that does, and first stop the ones it takes turns with. Use turns for instances that do not fit in the GPUs together; leave out those that must never stop. Start, Stop and Start at boot stay yours. In pai: "pai instance gateway-start" and "pai instance group".` |
| `on-request-load-failed` | `Whether requests start this instance could not be read.` |
| `on-request-start-label` | `Start on request` |
| `on-request-start-toggle` | `start it when a client asks the gateway for one of its models` |
| `on-request-start-on` | `Requests for its models now start this instance when it is stopped.` |
| `on-request-start-off` | `Requests no longer start this instance.` |
| `on-request-turns-label` | `Takes turns with` |
| `on-request-turns-already` | `Takes turns with {0}` |
| `on-request-turns-alone` | `This node has no other instance.` |
| `on-request-turns-save` | `Save turns` |
| `on-request-turns-saved` | `Saved: this instance takes turns with {0}. Nothing was stopped.` |
| `on-request-turns-none` | `Saved: this instance takes turns with no other.` |
| `on-request-turns-boot` | `Not saved: only one of the instances that take turns can start with the system, and {0} already does. Turn off Start at boot on all but one.` |
| `on-request-turns-gone` | `Not saved: one of these instances is no longer there. The list was read again.` |
| `on-request-effects-label` | `What requests do` |
| `on-request-effect-never` | `No request starts this instance: its models answer only while it runs.` |
| `on-request-effect-starts` | `A request for one of its models starts this instance when it is stopped. No other instance stops.` |
| `on-request-effect-stops-others` | `A request for one of its models starts this instance when it is stopped. Whichever of these is running stops first: {0}.` |
| `on-request-effect-stops-this` | `A request for a model of these can stop this instance: {0}.` |
| `on-request-effect-unmarked` | `No request starts these until Start on request is on, on their own page: {0}.` |
| `on-request-effect-wait` | `Before a stop, answers in progress end first and new requests wait. An instance stays up for at least 2 minutes. If its answers take more than 5 minutes to end, it is not stopped and the waiting request is refused.` |
| `on-request-effect-rest` | `These still take turns with each other: {0}.` |
| `on-request-effect-moves` | `{0} no longer takes turns with {1}.` |
| `switching-waits` | `A client asked for it: it starts once {0} has stopped.` |
| `switching-starting` | `Starting because a client asked for it.` |
| `switching-ends-answers` | `Ending its answers, then it stops so that {0} can start.` |
| `switching-stops` | `Stopping so that {0} can start.` |
| `gateway-routes-on-request` | `On request` |
| `gateway-routes-startable` | `A request starts it.` |
| `api-exclusive-group-boot` (changed) | `Not changed: {0} takes turns with this instance and already starts with the system. Turn that off first.` |

"2 minutes" and "5 minutes" are the manager's `STAY` and `DRAIN_LIMIT` (`switcher.rs`): the slice that
changes one changes the text.

## 7. Left out

- The group's word, as a field or shown; naming a set of turns; settings for the 2 and 5 minutes.
- Setting either from the Overview or the gateway page (section 1); a "switch now" button: Start and Stop do it.
- A countdown, the waiting requests, who asked, past switches, and why a request was refused (busy, or
  the ten minutes after a failed start): the instance's Failed state gives its reason and the manager's log
  the rest. Showing the ten minutes is the first thing to add if it puzzles anyone.
- A note that the gateway is off: its page says it.
- Windows, until its gateway ships (GW8): GW10.5 hides the section.

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/ (1.3.1, 1.3.2, 1.4.1, 1.4.4, 1.4.10, 2.4.3, 2.5.8, 3.3.1,
4.1.3).
