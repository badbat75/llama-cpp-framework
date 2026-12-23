# Brief 124: the gateway page, finished (plan step 39, and GQ2c's leftover of step 13f)

Criteria **GS124.1** to **GS124.8**; test names cite them so. No em-dashes. One slice, web UI only (the
bff and the manager answer everything already; GS124.8 is one Rust guard). Briefs 111 and 111b are
built; this one amends GS111.4, GS111.6, GS111.9, GS111.14 and brief 63 decision 10.

Judged on the page as built (`fe/src/GatewayRoutes.tsx`, `fe/src/SettingsGateway.tsx`), rendered in
Chromium at 1280 and 320 px against the stub.

## 1. The advice of step 39, judged again

| Advice | Decision |
| --- | --- |
| Restart button on an instance line that does not offer its model yet | **Dropped.** A rename already restarts its instances (brief 110) and a save leaves the Restart offer, so the case is rare; the link on the same line opens the page that has Restart. Here it would repeat under each model of one instance and need its own progress, failure and sign-in. |
| Endpoints relative to the path heading, small and muted | **Kept**, GS124.1: the line fits on one row at 1280 px (two today) and no longer outweighs the models. |
| "Served by" dropped for an accessible list name | **Kept**, GS124.2: it repeats per model and the section's intro already says it. With GS124.1 and GS124.3 the section of three models goes from 584 to 477 px high at 1280 px, from 1112 to 943 px at 320 px (measured by injected CSS). |
| Empty state's link with a verb | **Kept**, GS124.4: "Instance profiles" names a place, not the next step. |
| 24 px above each path heading | **Kept**, GS124.3: `/v1` sticks to the live line today. |
| Stale line's time with seconds when it is today | **Kept**, GS124.5: "Updated at 1:03:51" and "since 1:03" are the same moment written two ways, one under the other. |
| Stale state cleared when the Live switch turns on | **Kept**, GS124.6: the old line comes back, and is announced again, before the first new answer. |
| Updated line shared with NodePage's | **Dropped.** The user sees no difference, and the two rows are laid out differently (the node's Switch is at the row's end). |
| Focus unique across two paths sharing a model and an instance | **Dropped.** The gateway has one path, `/v1` (`crates/gateway/src/router.rs`), so nobody can meet it: it belongs to the slice that adds a second one. |

## 2. An unreadable gateway.ini (GQ2c)

What the API answers today, with no change (`crates/manager/src/manager/service.rs` `node_settings`,
`listen_row`): `gateway.installed` true with its real `enabled` and `state`; the `gateway.listen` row with
`value`, `effective`, `bind`, `port`, `revision` null and
`reason` `{"key": "node-file-unreadable", "args": ["gateway.ini"]}`; no `settings.gateway` row. So the
reason is there and **no field is missing from the bff**.

What the page does today: `gatewayIn` (`SettingsGateway.tsx`) refuses any body without the `gateway` row,
so the whole page is "The settings could not be read." with a Read again that can never succeed. The
Switch, the state, the models and the keys, which all still work, are gone.

**The same check breaks the not-installed view.** The manager sends no `gateway` row when the gateway is
not installed either (`gq2c_no_row_while_not_installed_phase`), so on a real node without a gateway
`#/settings/gateway` shows "The settings could not be read." and never `settings-gateway-not-installed`
(seen by rendering that exact body). The tests and the stub hide it: their not-installed bodies still
carry the row.

Decision: the page stands; only the section that needs the file says why it has no fields, where they
would be. A running gateway is not touched by the file (it reads it at its start only) but cannot start
again: `pai-gateway` exits on a file it cannot read (`crates/gateway/src/run.rs` `serve_set`). The user
needs that before touching the Switch.

## 3. Criteria

**GS124.1 Endpoints.** In `p.gateway-routes-endpoints` each `code` shows the endpoint without the
path of its heading: an entry that starts with `path` + `/` loses `path` (`/v1/chat/completions` under
`/v1` reads `/chat/completions`); any other entry is shown whole. The paragraph's text for the fixture:
`Endpoints /chat/completions, /completions, /responses, /embeddings, /rerank, /models`. The whole
paragraph is `font-size: var(--fs-sm)` and `color: var(--muted)`, its `code` included. Keys and order
unchanged.

**GS124.2 The instances list.** `p.gateway-routes-by` is gone. The list under the head is
`ul.gateway-routes-instances`, `role="list"`, `aria-label` = `gateway-routes-served-by` ("Served by",
the key kept), `margin-top: var(--space-1)`; its other rules are those of today's
`.gateway-routes-by + ul`, moved to the class (the link keeps `min-height: 24px`,
[2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)). "Served by" is not visible text in the item
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships): the relation stays in the list's name).

**GS124.3 Path heading.** the path `h3` has the class `gateway-routes-path`, with `margin-top: var(--space-5)` (24 px).

**GS124.4 Empty.** After `gateway-routes-empty` the link to `#/profiles/instance` reads
`gateway-routes-empty-link`, in both empty Messages (a path with no model, an answer with no path)
([2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context)).

**GS124.5 The stale line's time.** `shown` in `StaleState.tsx`: a moment of today's local date is written
with `timeStyle: 'medium'` (seconds, as `node-usage-updated`); another day keeps
`dateStyle: 'medium', timeStyle: 'short'`. `dateTime`, the text and when it is said are unchanged. It
applies to every page that shows the line.

**GS124.6 Live updates turned On.** Turning the Switch On forgets a stale line shown before Off: the
`.stale-state` region stays empty while the read sent at once is open, and after it if it succeeds. The
last good answer's moment is **not** forgotten: if that read fails and the last good answer is 15 s old
or more, the line shows with that same moment. Fixture A: good at 0 s, failures until the line shows, Off, On
with the read held: region empty; the read succeeds: still empty. Fixture B: the same, the read fails:
the line, its `time` `dateTime` that of the answer at 0 s. The node's Usage is not changed: its line never
hides while Off, so nothing comes back.

**GS124.7 The page without a `gateway` row.** Three cases of `GET /api/settings` with no
`settings.gateway`:

- a. `gateway.installed` false: the not-installed view (intro and `settings-gateway-not-installed`), no
  Read again.
- b. `installed` true and `settings["gateway.listen"].reason.key` is `node-file-unreadable`: the page as
  today (Switch, state, polls, Models offered, API keys), without the Client base URL row, and in the
  place of the Address and limits section its `h2` `settings-gateway-settings-title` followed by one
  Notice (`p.notice#settings-gateway-file-unreadable`, `triangle-alert`) with
  `settings-gateway-file-unreadable`, `{0}` the reason's first argument. No section intro, no field, no
  Save. Not an alert and no live role: it is there at arrival and nobody acted. The section adds no Tab
  stop: the last instance link is followed by the API keys card's first control.
- c. Anything else (row missing with no such reason, row present but malformed): `settings-failed` and
  Read again, as today.

A readable file whose address line is refused still carries the row: that view is unchanged, its
Notice above the radios. With no key on the node, `open` is `network` for a file nobody can read
(ARCHITECTURE.md, NK2: unknown errs toward the warning), so the keyless warning shows too: unchanged.

**GS124.8 Guard, Rust, green today.** In `crates/manager/src/tests/gq2c_gateway_row.rs`: a `gateway.ini`
of bytes that are not UTF-8 (`[0xff, 0xfe, 0x00]`) with the unit present answers `installed` true,
`gateway_row` `None`, and the `gateway.listen` row's reason `node-file-unreadable` with `gateway.ini`. The
page rests on this shape and nothing pins it.

## 4. Strings (new, `fe/src/strings/en_US.json`)

| Key | English |
| --- | --- |
| `gateway-routes-empty-link` | `Add a configuration to an instance profile` |
| `settings-gateway-file-unreadable` | `The manager could not read {0} on the server, so the address and limits cannot be shown or changed here. A running gateway keeps the ones it started with, but it cannot start again until the file can be read. Correct the file, then reload this page.` |

`gateway-routes-served-by` stays, now the list's name. No key goes.

## 5. Keyboard and screen reader

Tab order as GS111.20. A model item reads: its name, "Available", list "Served by" 1 item, link
"strata :23622", "Running". The heading "/v1" comes right before "Endpoints /chat/completions, ...", so
the whole path is still heard.

## 6. Tests that change

- `GatewaySynopsis111.test.tsx`: GS111.4 (both: the relative text and `code`s; `/zeta/a` under `/zeta`
  reads `/a`), GS111.6 (no `p.gateway-routes-by`, the list's name), GS111.9 (both: the link's text), and
  GS111.11's sheet rules where they name `.gateway-routes-by`.
- `HearthTokens.test.ts` (`.gateway-routes-by + ul a: min-height: 24px`) and `Reflow.test.ts` (the same
  selector's `anywhere`, and the class list: `gateway-routes-by` out, `gateway-routes-instances` in).
- The stale line's time, `short` to `medium` for today only: the helpers in `InstanceStale63`,
  `HfWaitStale63`, `SettingsGatewayStale63`, `DownloadsStale63`.
- `SettingsGatewayLimits68.test.tsx` "a missing gateway row" stays as it is: it is case c.
- Not-installed fixtures that keep the row stay green; the new test of GS124.7a deletes it.

New file for the new behaviour: `GatewayFinish124.test.tsx`.

## 7. What only the UX check shows (`fe/ux/check.js`, `fe/ux/stub.py`)

- `SETTINGS_NO_GATEWAY` loses its `gateway` row, as the manager answers: `settings-gateway-no-gateway` is
  red on today's code and green after.
- New `settings=gwunreadable`: `SETTINGS_GATEWAY_ACTIVE` with the `gateway.listen` row and no `gateway` row, as in section 2.
  State `settings-gateway-unreadable` (`gwkeys=empty`, `gwroutes=two`): the Notice's text with
  `gateway.ini`, `#settings-gateway-switch` and `#gateway-routes ul.gateway-routes` there, the Save and
  `#settings-gateway-client-url` absent.
- `settings-gateway-routes-empty` expects the new link text; `settings-gateway-routes` expects
  `ul.gateway-routes-instances[aria-label]` twice and no `.gateway-routes-by`.
- The `gateway-routes` probe also measures 24 px (within 1) from the live line's bottom to the first
  `h3`'s top, while the stale and status regions are empty.
- Contrast of the small muted `code` in both themes ([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum))
  and the wrap at 320 px and 200 %: axe and the text pass, by the existing states.

## 8. Out of scope

Everything dropped in section 1; writing or repairing `gateway.ini` from the web; a Read again in the
Notice (the page's own reload does it, on a case met by hand edits only). GS111.21 (the time a stopped
instance takes to show on the real node) is not in this slice: it stops a real instance, so it needs the
user's go-ahead, and it can be read at the next stop done for any other reason.
