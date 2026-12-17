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
