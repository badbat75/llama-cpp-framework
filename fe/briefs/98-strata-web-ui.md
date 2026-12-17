# Brief 98: Strata in the web UI, the shared rules and the creates (S7w, slice a; user 2026-12-16)

Criteria are numbered **98.n**, and the bff's **98.Bn**; test names cite them so. No em-dashes. Edit no code here.
This is the first of four briefs; the other three are field tables and cite this one:

| Brief | Slice | Holds |
| --- | --- | --- |
| `98-strata-web-ui.md` (this) | S7wa | the engines list, the engine rule, the engine choice on the creates, the engine line, same-engine pickers, the instance page's note, the engine-not-installed state, the routes |
| `98b-strata-server-profile.md` | S7wb | the Strata server profile page |
| `98c-strata-model-profile.md` | S7wc | the Strata model profile page |
| `98d-strata-configuration.md` | S7wd | the Strata configuration page and the one-model rule on the instance profile page |

Design source: `ARCHITECTURE.md` "Strata as the second engine", (1), (2), (5), and `crates/core/src/strata_cfg.rs`
(S5's closed key lists, the refusals). Decided by the user (2026-12-16): Strata's model profiles in their own pool
(`/etc/strata/models.ini`); Strata's prepared files are made when a model is first added to a Strata instance profile
(S8d, section (7), designed apart: its scan card and progress are S8d6, not here); one model per Strata instance; a
dynamic port behind the gateway.

## 0. The decisions, in one place (designer; the simplest that reads well)

1. **The engine is chosen once, where an object is born, and never again.** Only the two pools that are per engine ask:
   **New server profile** and **New model profile** get an Engine choice. The other two creates inherit it, so they ask
   nothing: a New instance profile takes the engine of the server profile it is made on (its select names each option
   with its engine), a New instance takes the engine of the instance profile it is made on. A page never offers a way to
   change an object's engine (the model profile page already shows it as text, `fe/DESIGN.md` 2.2).
2. **The control exists only when there is something to choose**: two or more engines in `GET /api/engines`. A node with
   llama.cpp alone (Strata not installed) sees today's pages, byte for byte in text: no radio, no engine line, no
   suffix (98.11). This is the whole answer to "the empty state when Strata is not installed".
3. **The engine rule** (one function, one reading everywhere): an object's engine is shown when the node has two engines
   or the object's engine is not llama.cpp. It is shown as a muted line under the page title, or as the second line of
   the name cell on a list (the model profile list's pattern), never as a column, never as a chip (no new component).
4. **A Strata page is a Strata form**, not the llama.cpp form with controls hidden: the same page, route, heading, name
   pencil, Tags card, Delete, "used by", restart offer and Save bar, and in the body only Strata's keys, in cards
   (98b, 98c, 98d). No llama.cpp-only control is drawn disabled on a Strata page: it is absent. The reverse holds too.
   The page picks its form from the document's `engine`.
5. **Pickers are same-engine.** A select that offers an object to attach (the server profile of an instance profile, a
   configuration's model profile, the instance profile of an instance, a copy source) lists only the objects of the
   object's own engine, so the manager's cross-engine refusals are unreachable from the page.
6. **The one-model rule is shown, not only refused** (98d): on a Strata instance profile the other configurations'
   switches are disabled with a tip while one is on, and an added configuration arrives switched off.
7. Engine display names are strings, keyed by engine id (the bff carries no display text: its `name` equals the id):
   `engine-name-llama.cpp` "llama.cpp" and `engine-name-strata` "Strata" in `fe/src/strings/en_US.json`; an engine
   the strings file does not know shows its id.

## 1. Routes the bff needs (name them for the tester and the coder; each mirrors an existing route)

Dependency to confirm first (coordinator): the manager verbs that WRITE Strata's model pool and configurations through
S5's checks are not in S6 (`ARCHITECTURE.md` slice list, S6c's last line, "comes before the S9 switch"). 98b needs the
server-profile verbs S6c has; 98c and 98d need those pool and configuration verbs. S7wa and S7wb can start on S6c alone.

| Route | Change | Answer |
| --- | --- | --- |
| `GET /api/engines` | new, signed in (401 `session-required`, the manager not asked), does not move the idle deadline (the fe reads it often) | `[{"id", "name", "version", "backends": [{"name", "version"}]}]`: the node's `engines` of `GET /api/node` with a display `name` (`llama.cpp`, `Strata`). llama.cpp first, then Strata. **Strata is listed only with at least one backend package installed** (an engine that can run nothing is not offered); `[]` when none. |
| `POST /api/profiles/server` | body `engine` accepts `strata` once it is listed | 201 `{"id"}`; 422 `unknown-engine` `[name]` (`field` `engine`) otherwise. `from` must be a profile of the same engine (422 `no-server-profile-named`, `field` `from`). |
| `POST /api/profiles/model` | body gains an optional `engine` (absent = `llama.cpp`, so today's bodies are unchanged). For `strata`: `{"engine": "strata", "name"}` or `{"engine": "strata", "name", "from"}`; no `values` (an empty Strata profile is allowed: its files are named on its page) | 201 `{"id"}`; `from` of another engine 422 `no-model-profile-named` (`field` `from`) |
| `GET /api/profiles/instance` | each row gains `engine` (the engine of its server profile) | `{"rows": [{id, server, engine, models, shadowCount, usedBy}]}` |
| `POST /api/profiles/instance` | no change of body: `server` or `from` decide the engine | 422 `no-server-profile-named` as today |
| `POST /api/instances` | no change: `engine` is the chosen row's engine (today the fe sends the literal `llama.cpp`) | 201 `{"id", "port"}`; the dynamic port is drawn from the node's range as today |
| `GET /api/profiles/server/{id}` and every route of 98b, 98c, 98d | the document carries `engine` and `engineAvailable`; Strata's keys and refusals are in those briefs | |

Strata's refusal keys and `args` (S5, `crates/core/src/strata_cfg.rs`; the fe maps each to an `api-` text below):
`not-one-of` [key, value, set], `not-whole-number-in-range` [key, value, low, high], `not-a-number` [key, value],
`share-out-of-range` [key, value], `strata-sampling-out-of-range` [key, value], `strata-gpu-list` [value],
`strata-split-engine-off-only` [value], `strata-backend-unset` [the installed backends], `strata-backend-not-installed`
[backend], `strata-model-key-missing` [key], `strata-shape-engine` [shape, backend], `strata-write-path` [key, value],
`strata-one-model` [], `strata-one-address` [], `strata-bind-interface-absent` [interface]. The bff sets `field` to the
key where the key names one (the rule of every other 422).

- **98.B1** `GET /api/engines` answers the table's shape; a node with only the llama.cpp package answers one row;
  Strata with its `strata` version file but no `strata-<backend>` file is not listed; 401 without a session.
- **98.B2** `POST /api/profiles/model` with `engine` absent behaves as today (every existing test passes untouched);
  with `strata` it writes to Strata's pool; with an engine not listed, 422 `unknown-engine`.
- **98.B3** `GET /api/profiles/instance` rows carry `engine`; a llama.cpp row says `llama.cpp`.

## 2. Criteria for the fe (S7wa)

- **98.1 The engines store.** `fe/src/engines.ts` (as `names.ts` is for names) reads `GET /api/engines` once when a
  signed-in page first needs it, keeps the answer for the session, reads again on a create that names an engine and on
  Read again, and exposes `engines` (id, name), `engineName(id)` (the strings text `engine-name-<id>`, else the id; the API's `name` is not read) and `showEngine(id)` (the
  rule: `engines.length >= 2 || id !== 'llama.cpp'`). Tests drive it with two replies: `[llama.cpp]` and
  `[llama.cpp, Strata]`.
- **98.2 Read failed.** When the read fails (any non-2xx, a malformed body), the creates behave as with one engine
  (llama.cpp, no radio) and each create form shows, under its title, one muted line `engines-unread` with a **Read
  again** button (the page's `ReadAgain`, its existing text); nothing else on any page changes and no alert is raised. Read again that
  succeeds removes the line and, with two engines, draws the radio, without moving the typed Name or the focus (3.2.1,
  4.1.3: the line is plain text, not a live region, as the page's other read-again lines).
- **98.3 Engine choice on New server profile and New model profile**, only when the store holds two or more engines. A
  fieldset with the legend `create-engine`, native radios, one per engine in the list's order, the engine's `engineName` as
  each label, the first (llama.cpp) checked at start; placed right after Name, before Start from. Keyboard and screen
  reader as the form's other radio fieldset (Start from): one Tab stop, arrows move the choice, the legend is read
  with the group (1.3.1, 3.3.2, 4.1.2). With one engine the fieldset is not in the DOM.
- **98.4 The choice drives the form.** Changing the engine: clears the copy choice and error of Start from; the copy
  select lists only the chosen engine's profiles (server: `GET /api/profiles/server` rows' `engine`; model: the list's
  `engine`); a Name already typed is kept; the focus stays on the radio. The create body carries `engine` (server:
  always, as today with the chosen id; model: only when not llama.cpp, 98.B2).
- **98.5 New model profile for Strata.** With Strata checked the form shows Name and Start from with two choices:
  `server-source-defaults`'s sibling `model-source-defaults` (an empty profile; Create sends `{engine, name}`) and
  `model-source-copy` (a Strata profile; Create sends `from`). The llama.cpp model-source fields (a model file on this
  node, a Hugging Face repo, the quant picker, the download) are not drawn, and the note `model-profile-strata-note`
  says where the files are named. Create opens the new profile's page (as today). The create's refusals are the form's
  existing ones (`model-profile-name-taken` and the rest on Name).
- **98.6 New instance profile and New instance.** Their selects (the server profile of a new instance profile, the
  instance profile of a new instance, the copy source of an instance profile) name each option as the name alone, and,
  by the engine rule, `engine-suffix` ("{0} ({1})": the name and the engine's name). The Create of an instance sends
  the picked row's engine (read from the list rows of 98.B3, not a literal); an instance profile is created with
  `server` as today.
- **98.7 The engine line.** By the engine rule: under the `h1` of a server profile page `server-profile-engine`, of an
  instance profile page `instance-profile-engine`, of a configuration page `entry-engine` (its engine is the `engine` of the entry document, `GET /api/profiles/instance/{id}/models/{model}`, absent meaning llama.cpp; not looked up in the instance profile list): a muted `<p>` in the place
  of the instance page's existing `engine` line (`instance-engine`, unchanged). On the server profiles list and the
  instance profiles list the engine is the name cell's second muted line (as `ModelProfiles` does at 782), by the same
  rule, on every width; no column is added. The model profile list and page are unchanged.
- **98.8 Same-engine pickers.** The instance page's "Profile in use" select lists only instance profiles of the
  instance's engine; the instance profile page's server select lists only server profiles of the profile's engine and
  its Add configuration picker only model profiles of that engine. A list with nothing of the engine says the existing
  empty text of that picker. (The engine of each option comes from the same rows as 98.6.)
- **98.9 The instance page, Strata.** Under the address card a muted paragraph `instance-strata-port-note` with a link
  to `#/settings/gateway` (the link text `instance-strata-gateway-link`), shown only for a Strata instance, said once,
  not a Notice (it warns of nothing): clients use the gateway, which holds the node's keys, not the instance's own port
  (`ARCHITECTURE.md` (5), decided). The address form is the existing one with its dynamic port; its refusals
  `strata-one-address` and `strata-bind-interface-absent` show under the Bind field as the other address refusals do
  (`field` `bind`), with their `api-` texts below. Nothing on the page is hidden for Strata: Start, Stop, Restart,
  start at boot, label, tags, the log and Remove act on the instance whatever its engine.
- **98.10 Engine not installed.** A Strata server profile, model profile or configuration page whose document has
  `engineAvailable: false` (Strata uninstalled after the objects were made) shows the page's Notice above its first
  card with `server-profile-engine-unavailable`, `model-profile-engine-unavailable` (existing, now with the engine's
  name) or `entry-engine-unavailable`; every field of the form is drawn with the native `disabled` attribute (the Tags card is not a field of the engine's file: it stays enabled, its own save) (the
  rule of `fe/DESIGN.md` 5.2, one Notice saying why, the real controls disabled), the Save bar is not drawn, and Delete
  and the name pencil stay (the objects may still be removed). The lists mark such a row `model-profiles-engine-not-available` as the model list does now, on the server profile and instance profile lists too. A Strata instance whose
  engine is gone is the instance page's existing "failed" state; nothing is added.
- **98.11 No Strata, no change.** With `GET /api/engines` answering `[llama.cpp]`, or failing (98.2), every page and
  form renders exactly as before this slice: the existing tests pass untouched, and a new test per touched page asserts
  the absence of the radio, of the engine line, of the suffix, of the note.
- **98.12 Accessibility and the UX check.** Texts and states above need no new token, class or component (1.4.11, 1.4.3
  unchanged); the radio fieldset reuses Start from's classes; 320 px and 200 % text: the legend, the radios and the
  muted lines wrap, no sideways scroll (1.4.10, 1.4.4). `fe/ux/check.js` gets a stub reply for `/api/engines` with two
  engines and these states, in the three browsers at 1280 and 320 px, light and dark, axe clean: New server profile and
  New model profile open with the radio (Strata checked on the second), the server profiles list and the instance
  profiles list with a Strata row. The stub also needs one Strata server profile, model profile, instance profile and
  configuration with the documents of 98b to 98d.
  Review finding (2026-12-17), 98.7 not met at 1280 px: `fe/src/index.css` 885 and 1058 hide `td:first-child .muted`
  of the server and instance profile lists where a Tags or count column shows, so the engine line (and the "(not
  available)" mark of 98.10) is invisible at wide widths. Give the engine span its own class that the hiding rules do
  not match, and pin a wide-width state in `check.js` (the span's computed `display` is not `none` at 1280).
  Review of S7wa (2026-12-17): `fe/ux/stub.py` has no `/api/engines` route, so every create form of the run drew
  the `engines-unread` line and no radio; the stub still needs the route (llama.cpp and strata, strata with a
  backend), and `check.js` these states: New server profile and New model profile with the radio, each with Strata
  checked; the instance profile and instance creates with two engines (suffix in the selects); the server profiles and
  instance profiles lists with a Strata row and a "not installed" row; a Strata server profile page and a
  configuration page, one with `engineAvailable: false` (Notice, frozen form, no Save bar); a Strata instance page
  (gateway note); each at 1280 and 320 px, light and dark, and one at 200 % text.

## 3. Strings (`fe/src/strings/en_US.json`)

```json
"engines-unread": "The installed engines could not be read, so new items are made for llama.cpp.",
"create-engine": "Engine",
"engine-suffix": "{0} ({1})",
"server-profile-engine": "{0} server profile",
"instance-profile-engine": "{0} instance profile",
"entry-engine": "{0} configuration",
"model-source-defaults": "An empty profile",
"model-profile-strata-note": "A Strata model profile starts empty. Name its pack and its model files on its page; Strata prepares them for the engine when the model is first added to an instance profile.",
"instance-strata-port-note": "This instance's own port takes no API key. Clients should use the gateway, which holds the node's keys.",
"instance-strata-gateway-link": "Gateway",
"server-profile-engine-unavailable": "{0} is not installed on this node, so no instance can run this server profile until it is installed again.",
"entry-engine-unavailable": "{0} is not installed on this node, so this configuration cannot be served until it is installed again.",
"api-strata-one-address": "A Strata instance listens on one address: choose one interface address, or all addresses.",
"api-strata-bind-interface-absent": "The interface {0} has no address on this machine. Choose an interface that is up, or all addresses.",
"api-unknown-engine": "The engine {0} is not installed on this node."
```

`api-unknown-engine` replaces the existing text ("this manager serves the engine llama.cpp"), which stops being true.
`model-profile-engine-unavailable` (existing) keeps its text. The Strata value refusals' texts are in 98b to 98d.

## 4. What is out of scope

- S8d's scan card, its progress and the model-file download for Strata (S8d6): the Strata model profile page keeps the
  first card, **Model files** (98c), as the place directly under which that slice puts its card, and this slice draws
  no placeholder (no dead space). The `shape` and `arch` keys are text here; S8d6 may make them a pick.
- Moving a profile from one engine to another; a mixed instance profile; the director's node prefix (the pages work
  under it as every page does); the Overview's tiles (they already show the engine line when two engines run).
- Strata's API key, `exe`, `cwd`, `env`, `before_load`, free `args`: never keys (`ARCHITECTURE.md` (2)), so no field.

## 5. Questions for the user (decided meanwhile, change on his word)

1. A Strata server profile offers no "Start from defaults with a port": the port is the instance's, always dynamic
   (decided by the user); a fixed port stays the instance page's own Address card.
2. `engines` shows Strata only with a backend installed (98.B1): a node with the `strata` package but no backend sees no
   Strata choice. The alternative (list it, refuse at create with `strata-backend-not-installed`) shows a choice that
   cannot work.
