# Brief 110: a rename asks once and restarts (user, 2026-12-17; plan step 34f)

Criteria are numbered **RR110.n**; test names cite them so (`RR110.3`). No em-dashes. It amends brief 91
(`fe/briefs/91-rename-configuration.md`, 91.3 and 91.6) and the Restart offer of `fe/DESIGN.md` 5.2.

User, 2026-12-17: "the restart offer is the definitive OK to restart, because the model is unreachable
behind the gateway anyway; it restarts together with the OK; the same for llama.cpp".

## 0. What exists

- The entry page (`fe/src/InstanceProfileModelEntry.tsx`) sends a rename as `display-name` in the entry
  save (`PUT /api/profiles/instance/{p}/models/{m}`, ~line 1885). The 200 answers `running`, the
  instances the manager found active on the profile (llama.cpp: `drift_running_using_profile`, active and
  launch pair moved; Strata: `strata_running_using_profile`, active; `crates/manager/src/manager/service.rs`
  ~6019 to 6060). The page then shows `save-saved-restart-ids` ("Saved: restart {0} to apply.") and the
  Restart offer (`fe/src/RestartOffer.tsx`, `useRestartOffer`) under the Save bar's buttons (~2586).
- After the save the gateway already offers the new name, while the instance still serves the old one,
  so the configuration answers under neither name through the gateway until the restart. A "restart
  later" offer therefore leaves clients broken; the user ruled the restart is part of the rename's OK.
- The confirm-then-restart pattern already exists: the instance page's Address asks "Save the new address
  and restart it?" with "Save and restart" (brief 66 decision 5, `InstanceAddress.tsx` `AddressConfirm`),
  and the Save bar already hosts a Confirm in place under its buttons (the profile pages' Delete, 22
  D4.11). This brief reuses both: no new component.
- `pai-config` has no rename of a configuration (brief 91 section 0): nothing to agree with.
- The page knows which instances run the profile before saving: the app's instance list
  (`GET /api/instances`, already read for `nameOf`) gives each row `instanceProfile` and `state`.

## 1. The design (and why)

Ask **before** the save, not after: the user decides once, knowing the cost (cut requests, reload), and
the page never leaves a broken name behind a "restart later". One OK saves and restarts; Cancel saves
nothing and keeps the edits. The question lives in the Save bar, where the Save was pressed, so the eye
and the focus do not travel.

Decision on a save that changes other keys too: **the same confirm**. The restart applies those keys as
well, the question names the rename because the rename is what forces it, and two different flows for
"name alone" and "name plus context" would surprise. A save that does not change the name keeps today's
flow (saved, then the Restart offer).

**RR110.1 When the page asks.** On Save changes (button or Ctrl+S), after the page's own checks pass
(91.4: a name or field error asks nothing), the page asks when **the name is dirty** (91.2) **and** the
app's instance list holds at least one row with `instanceProfile` equal to the page's instance profile id
and `state` `active` (the manager's own rule for `running`). The asked set is those rows' ids, in the
list's order. Otherwise (no such row, or the list not read yet) the save is sent at once, as today:
`save-saved`, or the Restart offer if the answer still names instances (RR110.8). Both engines alike.

**RR110.2 The question.** A Confirm in place (`fe/DESIGN.md` 5.2) under the Save bar's buttons, where
the profile pages' delete confirm sits: `div role="group" class="confirm-group"`, `aria-labelledby` the
question paragraph `instance-profile-entry-rename-question` ({0} the trimmed new name, {1} the asked
instances by display name, `nameOf`, joined `, `), `aria-describedby` the paragraph
`instance-profile-entry-rename-effects`, then the verb button `instance-profile-entry-rename-confirm`
(`.primary`, not `.danger`: nothing is destroyed, as brief 66's restart) and `confirm-cancel`
(`.secondary`). No request is sent while it shows. Focus moves to Cancel on open (as every Confirm in
place); Tab order: question text is not focusable, verb, Cancel. (1.3.1 Info and Relationships:
https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships; 2.4.3 Focus Order:
https://www.w3.org/WAI/WCAG22/Understanding/focus-order)

**RR110.3 Cancel.** Cancel or Escape closes the group, sends nothing, keeps every edit and the warning,
and puts the focus on Save changes. While the group is open, Save changes and Discard are
`aria-disabled`; an edit in a field closes the group silently (the question would describe another
value), the focus staying in the field. (2.1.1 Keyboard: https://www.w3.org/WAI/WCAG22/Understanding/keyboard)

**RR110.4 The OK.** The verb closes the group, the focus goes to Save changes, and the save is sent
exactly as 91.2 sends it (`display-name` and the other changed values). The bar shows `save-saving`.

**RR110.5 Saved, then restarted.** On a 2xx, the ids to restart are the answer's `running` that were
asked in RR110.2 (the user approved those, no others). The page sends `POST /api/instances/{id}/restart`
for each, one after the other in that order, each awaited (two models reloading at once on shared GPUs
is the risk avoided; **preference**). Meanwhile:
- the bar's status says `instance-profile-entry-renamed` ({0} the new name), once (`role="status"`);
- the Restart offer shows its own status `restart-offer-running` for the one in flight, and **no button**
  for an id the page is sending or will send;
- each 204 takes that id away as a pressed offer button does (brief 56 RO.2);
- after the last 204, the offer's paragraph `restart-offer-sent` / `restart-offer-sent-many` shows, and
  its words are also said once in the offer's status line, since the focus is not on a button that went
  and the paragraph has no live role. The focus stays on Save changes.
(4.1.3 Status Messages: https://www.w3.org/WAI/WCAG22/Understanding/status-messages)

**RR110.6 A restart that fails or is refused.** Any non-204 of a restart (409, 502
`client-service-failed`, 503, 504, a send failure) leaves the name saved and that instance not restarted:
- its button `restart-offer-button` appears (the offer's existing failed state: button kept, failure text
  in the offer's alert, brief 56);
- the bar's status becomes `instance-profile-entry-rename-not-restarted` ({0} the new name, {1} the
  instances not restarted), which says what follows and what to do;
- the page goes on with the next asked id (one instance's failure is no reason to leave the others broken);
- a 401 or 403 stops the chain: the offer's alert with Sign in (17d), every id not yet sent keeps its
  button. After sign-in, nothing is sent by itself: the buttons are the next step.
The focus stays on Save changes (no jump to an alert, the alert is announced). (3.3.1 Error
Identification: https://www.w3.org/WAI/WCAG22/Understanding/error-identification)

**RR110.7 A refused save.** Any non-2xx of the save restarts nothing: every answer of the 91.6 table
stands (409 `profile-name-taken` and 422 under the field, focus in the input; 409 `stale-revision`
re-reads and keeps the typed name; 401, 403, timeout as today). The next Save asks again (RR110.1),
because the running set may have changed.

**RR110.8 The answer and the prediction disagree.** An id in the answer's `running` that was not asked
(an instance started meanwhile) is not restarted: it gets the Restart offer's button as today, and the
bar's status is `save-saved-restart-ids` naming it (alone, or after the restarts are sent). An asked id
missing from `running` (stopped meanwhile) is not restarted. An answer with empty `running` after an OK:
`save-saved`.

**RR110.9 The warning of 91.3 changes.** Its second sentence ("A running instance keeps serving {0} until
it is restarted") is no longer the flow: the warning keeps the clients sentence only (table below).

**RR110.10 Layout.** The group sits in the bar under its buttons, at 1280 and 320 px, light and dark,
200 % text: the question, the effects and both buttons lie inside the viewport with the bar (no part
under the fold of a sticky bar), no sideways scroll, the names with `overflow-wrap: anywhere` (a 40-
character name and a long instance label). (1.4.10 Reflow:
https://www.w3.org/WAI/WCAG22/Understanding/reflow; 2.4.11 Focus Not Obscured:
https://www.w3.org/WAI/WCAG22/Understanding/focus-not-obscured-minimum; 2.5.8 Target Size, the 40 px
buttons: https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum)

**RR110.11 Screen reader.** On open: "Save the name Qwen3-27B_cp02 and restart default now?, group",
then Cancel button, with the effects as the group's description. On OK: "Saving…", "Saved as
Qwen3-27B_cp02.", "Restarting default…", "default is restarting: its page shows when it is running
again." Nothing is announced twice per state.

**Out of scope:** a save that does not change the name (today's Restart offer stays); the model profile
page's rename (its name is a template label since brief 91 section 3); waiting for the instance to be
running again (its page shows it); the instance profile page's lists; why a Strata save showed no offer
on the node (the tester's fix, assumed done: this brief reads `running` the same for both engines).

## 2. Words (`fe/src/strings/en_US.json`)

| Key | English | Change |
| --- | --- | --- |
| `instance-profile-entry-rename-question` | Save the name {0} and restart {1} now? | new |
| `instance-profile-entry-rename-effects` | Until the restart, the gateway cannot reach this configuration by either name. The restart cuts the requests in progress and loads the models again. | new |
| `instance-profile-entry-rename-confirm` | Save and restart | new (same words as `instance-bind-restart-confirm`) |
| `instance-profile-entry-renamed` | Saved as {0}. | new |
| `instance-profile-entry-rename-not-restarted` | Saved as {0}, but {1} did not restart: the gateway cannot reach this configuration until it does. Restart it below or from its page. | new |
| `instance-profile-entry-name-warning` | Clients that ask for {0} must be changed to {1}. | value (second sentence dropped) |
| `confirm-cancel`, `save-saving`, `save-saved`, `save-saved-restart-ids`, `restart-offer-*`, `api-client-service-failed` | unchanged | reused |

## 3. UX check (`fe/ux/check.js`, `fe/ux/stub.py`)

Stub: `ename=running` answers the entry save with `running: ["default"]`; `rfail=1` answers
`POST /api/instances/<id>/restart` with 502 `{"key": "client-service-failed", "args": []}`. `iprofile=coder`
(exists) makes the `default` instance (`inst=active`) run the profile of `ENTRY_NAME_HASH`.

- amend `instance-profile-entry-name-saved`: also expects no `.confirm-group` (nothing runs `coder`: a
  plain save, RR110.1);
- new `instance-profile-entry-rename-ask` (`session=admin&iprofile=coder`): fill a 40-character name,
  press Save changes, then the group with the question; a probe reads the group's and its buttons' rects
  inside the viewport and no sideways scroll (RR110.10);
- new `instance-profile-entry-rename-restarted` (`...&iprofile=coder&ename=running`): OK, then the
  offer's `restart-offer-sent` paragraph, no `restart-offer-button` (RR110.5);
- new `instance-profile-entry-rename-restart-failed` (`...&ename=running&rfail=1`): OK, then the
  offer's alert, the `Restart default` button and `instance-profile-entry-rename-not-restarted` (RR110.6).

## 4. Tests the tester writes (Vitest, one behaviour each)

RR110.1 (asks only with a dirty name and an active row of the profile; not for a stopped row, another
profile's row, an unread list, or a clean name with other edits), RR110.2 (group, names, focus on
Cancel), RR110.3 (Cancel and Escape send nothing; an edit closes it), RR110.4 (OK sends one PUT with
`display-name`), RR110.5 (restarts in order after the 2xx, the asked ids only, the statuses), RR110.6
(a 502 keeps its button and the next id still sent; a 401 stops the chain), RR110.7 (409 taken: no
restart, the next Save asks again), RR110.8 (an unasked id gets a button, not a restart), RR110.9 (the
warning text), for one llama.cpp and one Strata entry where the engine changes nothing but the fixture.
