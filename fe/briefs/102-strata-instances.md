# Brief 102: Strata instances on the Instances page and the instance page (S6d2; user 2026-12-17)

Criteria **102.n**. Reads `98-strata-web-ui.md` (0.2, 0.3, 0.4, 98.7, 98.9) and ARCHITECTURE.md "S6d decisions" 1 to 5.
No em-dashes. Edit no code here. Goal: a Strata instance (e.g. `0f902a3d`, :8580 behind the gateway) is listed and
managed beside llama.cpp's: seen, started, stopped, restarted, with its state and failure reason.

## 0. What exists and what is decided

The pages already do most of it: the tile and the instance page draw the engine line when the node has two engines
(`Instances.tsx` `manyEngines`, `InstancePage.tsx` `instance-engine`), the run buttons, the state with its failure
reason, Start at boot, the address editor, the profile switch (same-engine, 98.8), the Remove with its confirm, and for
Strata the port note linking the Gateway (98.9). So S6d2 is mostly the bff's list, plus a few fe rules.

1. **Same page, same tile, no Strata variant** (98 decision 4: Strata absent controls, not disabled ones). A Strata row
   shows exactly what llama.cpp's shows from the same fields; what Strata lacks is absent, never drawn disabled.
2. **Devices.** Neither the tile nor the instance page shows devices today, so nothing is hidden. Strata's cards are each
   configuration's `gpu` (brief 98d); the instance page gives no GPU list for either engine. Out of scope.
3. **Apply state.** The row's `converged` true, `reason` null, `pendingRestart` false (decision 1): so no "not applied"
   notice (`unfit`), no restart line and no Restart offer ever comes from the list for a Strata instance. The
   restart offer after a Strata save stays the one the save's own answer carries (existing).
4. **Configuration link.** The instance page's "Profile in use" section already links the instance profile page, whose
   rows link the Strata configuration pages (98d). No new link: one click more would only repeat that section.
5. **Logs.** The "Show log" link stays on every row; `GET /api/logs/instance/<id>` answers for a Strata id (decision 5,
   journal of the Strata unit). Nothing new in the fe.
6. **Actions offered on a Strata instance**, the same as llama.cpp's and in the same places: Start, Stop, Restart (run row),
   Start at boot (on/off), the address editor (a Strata instance listens on one address, `api-strata-one-address`
   already), the name pencil, tags, the profile switch and Remove (stopped only; `RemoveInstance` follows
   `instance_engine`, `service.rs` 6571). Nothing is withheld. `removable` is `true`.
7. **The interim "Used by" defect.** From S6d1 the "Used by" links (server profile list, instance profile list, model
   profile page) name the Strata instance and open `#/instances/<id>`. With the bff list of 102.B1 that page finds the
   row, so `instance-gone` no longer shows for a Strata id. No fe change; 102.4 pins it.

## 1. The bff

- **102.B1** `GET /api/instances` lists, in `Instances` order (llama.cpp's rows in id order, then Strata's in id order),
  every row with its own `engine` (`"llama.cpp"` or `"strata"`), replacing the literal at `crates/bff/src/lib.rs`
  `ENGINE_LLAMA_CPP`. Each item has the same fields as today. The state, `boot` and the failed row's `failure` are read
  per row with the existing verbs, which follow the row's engine in the manager (decisions 3 and 4). A Strata row has
  `converged: true`, `reason: null`, `pendingRestart: false` from the manager's row (decision 1), `serverProfile` the
  Strata server profile name, `tags` its `[Server] Tags`, `port` the section's `Port`.
- **102.B2** The run verbs, boot, address, profile, tags, label and delete routes accept a Strata id (404
  `client-no-instance` only for an id in neither record). Their other answers and errors are unchanged. (A route that the
  list already shows must not answer `client-no-instance`: the tester pins one per route.)

## 2. Criteria for the fe

- **102.1** With a list holding a llama.cpp row and a Strata row, the Instances page draws two tiles, the Strata one
  in the list's order (after llama.cpp's), each with its engine line (`instance-engine`: "llama.cpp instance",
  "Strata instance") by the existing rule. With a Strata row alone the line shows too (98 rule 3: the engine is not
  llama.cpp). No new tile field, no chip.
- **102.2** A Strata tile has the same state shape and word, the failure reason of a `failed` one, the tags, the address,
  and the same Start, Stop and Restart buttons as a llama.cpp tile in that state; a `converged: true` row shows no
  not-applied notice. (Existing code; a test pins it with a Strata row.)
- **102.3** The Strata instance page (`#/instances/0f902a3d`) shows: the heading (label, else `instance-name-auto` "strata
  :8580"), the engine line, the address line, the state, the failure reason when failed, the run row with Remove last,
  Show log, Start at boot, tags, "Profile in use" (Strata profiles only, 98.8), the address editor, then the Strata port
  note with the Gateway link (98.9). No restart line and no "not applied" notice with a row that is converged.
- **102.4** The "Used by" link of a server profile, an instance profile or a model profile naming a Strata instance
  opens its page: the page shows the heading and the run row, never `instance-gone` (it is shown only on a 404
  `client-no-instance`, as today).
- **102.5** Starting a Strata instance: the click sends `POST /api/instances/<id>/start`, the status says the existing
  run-status text, the page polls and the state moves; a 409 `instance-no-model-profiles` or a 502 `client-service-failed`
  shows its existing alert and, for a failed run, the reason under the state. Stop and Restart likewise.
  (No new text; the tester pins the three verbs on a Strata id.)
- **102.6** Remove of a stopped Strata instance: the existing confirm, `DELETE /api/instances/<id>`, then the existing
  removed page. While it runs the button is switched off with `instance-remove-stop-first`, as llama.cpp's.
- **102.7** Accessibility: nothing new to build; the Strata page meets what the llama.cpp one does (2.4.3 focus order is
  the existing one, 4.1.3 the existing status and alert regions, 1.4.1 state by shape and word, 2.5.8 targets).
  w3.org/TR/WCAG22. The UX check gains one state: `#/instances/<strata id>` at 1280 and 320 px in both themes (stub: a
  Strata row beside the default one), axe clean, no sideways scroll.

## 3. Strings

No new key. Reused: `instance-engine`, `instance-state`, `instance-show-log`, `instance-remove*`,
`instance-strata-port-note`, `instance-strata-gateway-link`, `api-strata-one-address`, `instance-gone`.

## 4. Out of scope

Devices on the instance page; a drift read for Strata ("not applied" waits for the digest of its inputs, decision 1);
`pai slot` and `pai bench` against a Strata instance; Windows (S10); creating a Strata instance (98.6, exists).

## 5. Advice (not asked)

- **Tile and page show the model served.** For a Strata instance the one question after "is it up?" is "which model?". A
  muted line "Serving: <configuration name>" on the tile and under the state would answer it without a click. It needs
  the manager's row to carry the one enabled configuration's name; propose as S6d3, for both engines.
- **The port is a trap for clients**: the tile's address link opens :8580, which takes no key. The existing note on the
  page covers it; on the tile a Strata address could carry the gateway's address instead. Ask first (below).

## 6. Questions for the user (decided meanwhile, change on his word)

- Remove is offered on a Strata instance like llama.cpp's (decided: yes, the manager's verb follows the engine).
- Should a Strata tile's address link show the gateway's address in place of the instance's own port? Decided: no, the
  instance's own address as today, with the page's note.

## 7. 102 review (designer, 2026-12-17): what the pages do for a Strata row today

Read: `Instances.tsx`, `InstancePage.tsx`, `engines.ts`, `ux/stub.py`, `ux/check.js`. Rendered in Chromium at 1280 and 320 px
(`build/ux-review/102/shots.js`; PNGs beside it) with the stub's two Strata rows: `list=many` (the 40-character id row) and
`instengine=strata` (`default` as Strata, with `inst=failed&failure=line`). The four existing states `instance-strata-note`,
`overview-tiles`, `instance-page`, `instance-failed` pass in the three browsers (0 failing, axe clean, no sideways scroll;
`build/ux-review/102/check.txt`). The bff list is not needed to see the page: it reads the same fields for either engine.

### 7.1 Already met (code in place)

- 102.2 (state shape, word, reason, tags, address, Start/Stop/Restart on the tile): `Instances.tsx` 702 to 942 draw every
  field from the row, no engine branch. Seen: the Strata tile in `list=many` is the llama.cpp tile.
- 102.3 (page order): `InstancePage.tsx` 580 (engine line), then state, failure reason, run row, Show log, boot, tags,
  profile, address editor, 810 to 818 the port note with the Gateway link. Seen at 1280 and 320: that order.
- 102.1 and 102.3 "no not-applied notice": `Instances.tsx` 260 `unfit: item.converged === false`, so `converged: true`
  draws none. 102.4 and 102.6: `instance-gone` only on a 404 `client-no-instance` (`InstancePage.tsx` 95, 913, 1142,
  1329). 102.5 and 102.7: nothing new in the code.

### 7.2 Missed (numbered, to pin)

- **102.8 The engine line shows the raw engine id.** The tile (`Instances.tsx` 893) and the page (`InstancePage.tsx` 580)
  call `t('instance-engine', engine)` with the id, so a Strata row reads "strata instance" (seen on both) where 102.1
  names "Strata instance". `engines.ts` 42 `engineName(id)` already gives "Strata" and "llama.cpp"
  (`engine-name-strata`, `engine-name-llama.cpp`). Criterion: both lines are `t('instance-engine', engineName(engine))`;
  a Strata row reads "Strata instance", a llama.cpp row "llama.cpp instance". The heading stays `instance-name-auto` with
  the raw id ("strata :8580", as 102.3 says; llama.cpp's is "llama.cpp :8580" the same way). Test: `Instances.test.tsx`
  239 already expects `en('instance-engine', 'Strata')` but its fixture uses the id `Strata`, which hid this; the new
  test feeds `engine: 'strata'` as the bff sends it. A wording defect, not an accessibility one.
- **102.9 "Start at boot" says llama-server on a Strata instance.** `InstancePage.tsx` 971, 1035, 1052, 1071, 1072 use
  `boot-load-failed`, `boot-hint`, `boot-on`, `boot-off`, `boot-toggle` ("start llama-server when the system starts",
  hint "systemctl enable llama.cpp@default"). Seen on the Strata page. Wrong for Strata. Proposed keys, used when
  `instance.engine === STRATA` (llama.cpp's five unchanged):
  - `boot-toggle-strata`: "start Strata when the system starts"
  - `boot-hint-strata`: "Starts Strata when the system starts, before anyone logs in: the instance's service is enabled."
    (No unit name: the Strata unit name is not in the contract; the architect may add it.)
  - `boot-on-strata`: "Strata will start when the system starts."
  - `boot-off-strata`: "Strata will no longer start when the system starts."
  - `boot-load-failed-strata`: "Whether Strata starts at boot could not be read."
  Alternative (a preference, fewer keys): `{0}` in those five with `engineName(engine)`, but then the llama.cpp hint
  loses its `systemctl` and Windows sentence; so the five new keys are the safer change.
- **102.10 The Strata port note is at the page's end.** `InstancePage.tsx` 810: after the address editor, about 1600 px
  down at 320, while the link that goes wrong (:8580) is at the top. Criterion (advice): for a Strata instance the note
  shows directly under the address line, `muted`, and nothing is left at the page's end. Same keys, same Gateway link; tab
  order address, copy button, note link, then the run row (2.4.3). Not a blocker; the user may keep the end position.

### 7.3 The stub and the UX states (the tester adds them; I edited neither file)

No new stub key is needed for the first three. A realistic row (`0f902a3d`, :8580 beside `default`) needs `list=strata` in
`ux/stub.py`: `default` llama.cpp active, the Strata row `inactive`, `removable` true (the boot read answers off for any id
but `default`, which suits).

1. `instance-strata-page`: `session=admin&engines=two&list=many`, hash `#/instances/ABCDEFGHIJKLMNOPQRSTUVWXYZ01234567890123`
   (`MANY_ID`). Expect `main` text "Strata instance" (102.8), the `instance-strata-port-note` paragraph, the Gateway link
   `a[href="#/settings/gateway"]`, a Start button, and no `instance-gone`.
2. `instance-strata-failed`: `session=admin&engines=two&list=one&instengine=strata&inst=failed&failure=line`, hash
   `#/instances/default` (`list=one` is needed: the stub keeps the last `list`). Expect the failure reason line, Restart,
   "Strata instance" and, after 102.9, "start Strata when the system starts".
3. `instances-strata-tiles`: `session=admin&engines=two&list=many`, hash `#/`. Expect `li.tile` count 4, "Strata
   instance" in the fourth tile, "llama.cpp instance" in the first (`overview-tiles` pins no engine word).
4. After `list=strata`: `instances-strata-pair` (`#/`, two tiles, Strata second) and `instance-strata-remove` (`removable=1`,
   stopped: Remove last in the run row, the existing `instance-remove` shape on the Strata row).
All run at 1280 and 320 px in both themes by the check's own matrix; axe clean, no sideways scroll.

### 7.4 Advice beyond the brief, ranked by what it helps the user

1. 102.8 and 102.9: the two places where a Strata instance speaks as llama.cpp; the first thing a user notices.
2. 102.10: the note by the address line.
3. The "Serving: <configuration>" line of section 5, for both engines.
4. The tile with 8 tags of 32 characters (`list=many`) is 800 px tall beside 420 px tiles: the 17b.4 trade-off the user kept,
   not Strata's. No change.
