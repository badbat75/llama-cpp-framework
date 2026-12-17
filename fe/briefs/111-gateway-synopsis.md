# Brief 111: the gateway page's synopsis of paths, models and instances (user, 2026-12-18; plan step 39)

Criteria are numbered **GS111.n**; test names cite them so (`GS111.4`). No em-dashes. Two sub-slices:
**GS111a** (this file: the data, the layout and every state of one read, GS111.1 to GS111.11) and
**GS111b** (`fe/briefs/111b-gateway-synopsis-live.md`: the live follow-up, the announcements, focus and
the hidden tab, GS111.12 to GS111.21). GS111a can ship first with one read at arrival; GS111b makes it
live. The tester reads only the file of its sub-slice, plus section 2 (the data) of this one.

User, 2026-12-18: "on the gateway screen I would put a synopsis of the paths offered and of the models
available on each path, served by which instances", and "in near real time". The user is away and asked
the team to decide everything: the decisions are in section 1, to be reviewed by the user later.

## 0. What exists

- **The gateway's paths** (`crates/gateway/src/router.rs` lines 21 to 36): one base path, `/v1`, with
  `GET /v1/models` and the relay routes `POST /v1/chat/completions`, `/v1/completions`,
  `/v1/responses`, `/v1/embeddings`, `/v1/rerank`; besides `GET /health` and `GET /metrics` (not
  client paths). No per-engine or per-model path exists: every model is offered on every `/v1` route
  (the gateway does not know which endpoint a model supports).
- **What the gateway routes to** (`crates/gateway/src/lib.rs` `listed` and `Table::routable`, ~line 451):
  a model name is offered when one backend (an instance, named `<engine>-<id>`, `pai_core::client::
  GatewayBackend`) is `running` in the manager's answer, is **up** at its last probe at the same
  address (`probe.rs`: Unknown until probed, Down after 2 failed probes in a row), and its last good
  probe **lists** the name the manager names for it. The manager's answer (`GatewayConfig`, pulled
  every 5 s, `run.rs` line 35) carries every instance in any state with the models its render serves
  (`GatewayModel {name, profile}`); the probe runs every 10 s (`run.rs` line 37).
- **The live part lives only in the gateway's memory.** The manager knows what each instance should
  serve and its state; only the gateway knows up, down and what each instance lists. `GET /metrics`
  has `pai_gateway_backend_up` per backend but no model names, and sits behind the API key.
- **What the bff exposes about the gateway** (`crates/bff/README.md` lines 169 to 176): the unit
  (`GET`/`PUT /api/gateway/enabled`, `{installed, enabled, state, open}`), the settings rows and the
  keys. **Nothing about routing.** `GET /api/instances` gives each instance `id`, `label`, `engine`,
  `port` and `state` (`active`, `inactive`, `activating`, `deactivating`, `failed`).
- **The page** (`fe/src/SettingsGateway.tsx` `GatewayBody`, ~line 990): intro, Switch and state, Stale
  state line, hint, status, note, alert, the keyless region, the Value list (Source, Client base URL
  with Copy), the section Address and limits (`GatewayBindSection`, `h2`), the card API keys
  (`GatewayKeys`, `h2`). It polls `GET /api/gateway/enabled` every 5 s (brief 59), paused while hidden.
  `fe/DESIGN.md` 2.1 row "Settings > Gateway" ends with "routing later": this is that.
- **`pai` has no such view** (`pai gateway on|off` only, `crates/cli`): the web is first, nothing to
  agree with. The words follow the web UI's: "configuration" is what clients select (`fe/DESIGN.md` 7,
  brief 91); the model's name here is the configuration's name, the one `GET /v1/models` lists.
- Real names on this node (examples below): path `/v1`; `Swift-Qwen4-35B-A3B-Q8_K_XL` served by the
  Strata instance `0f902a3d` on port 23622; `Qwen3-Embedding-0.6B-Q8_0` served by the llama.cpp
  instance `39740683` on port 23621.

## 1. Decisions (and why)

1. **A grouped list, not a table.** One group per path (`h3` the path), in it one item per model, and
   under each model one line per instance that serves it. A table needs a row per (model, instance)
   pair or a cell holding a list, and at 320 px a 27-character model name plus instance, engine and
   state columns scrolls sideways; a list item reflows by itself (1.4.10). The models are few (two on
   this node), so a table's column scan buys little. (Preference, grounded in the Tile pattern.)
2. **The model's availability is the gateway's verdict**, "Available" or "Not available", with the
   State badge's shapes (filled circle, hollow circle: never colour alone). Under it, each instance's
   own State badge (the instance list's words) and, when it is Running but the gateway does not route
   to it, the reason in one sentence: not checked yet, not answering, or not offering the name yet
   (the renamed configuration before its restart, the user's case of 2026-12-17). So "a model whose
   instance is down" reads "Not available" with the instance "Failed" or "Stopped" under it.
3. **Every model the manager names is listed, in any state**, not only those the gateway routes now:
   the page answers "why is my model missing from `/v1/models`", which a list of only the available
   ones cannot.
4. **Placed right after the Client base URL**, before Address and limits: the URL says where clients
   go, the synopsis what they find there. Its own `section` with an `h2`, as the two sections after it.
5. **The endpoints are one line under the path** ("Endpoints" and the six paths in `code`), so a reader
   knows `/v1/embeddings` exists without leaving the page. `/health` and `/metrics` are left out: not
   paths a client selects a model on.
6. **Gateway off: one sentence, no list.** A stopped gateway offers nothing; showing the would-be list
   would read as offered. Starting: its own sentence. The route is not read then.
7. **Near real time: the page's 5 s poll, with the Live updates Switch** of the node's Usage (brief 70,
   `fe/DESIGN.md` 6 Live state): content polled beside other content (here, beside two forms) needs a
   way to stop it ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)). No push channel exists in
   the bff (every live page polls). A change on the node shows on the page within the gateway's own
   lag (pull 5 s, probe 10 s, two failed probes to call an instance down) plus at most 5 s. Details:
   GS111b.
8. **Only availability changes are announced**, politely, once (GS111b). Instance state changes are
   shown, not announced (the State badge rule, `fe/DESIGN.md` 5.2).
9. **The engine shows only when the instance has a label**: an unlabelled instance's name is already
   `strata :23622` (`instance-name-auto`), so "Strata" after it would repeat.
10. **No new component, token or pattern**: section with `h2`, Message, State badge, Stale state line,
    Switch, the table box's lift for the list box. `fe/DESIGN.md` 2.1 gets the page's new part.

## 2. The data the page needs (does not exist: the architect designs it)

A new bff route, proposed `GET /api/gateway/routes`. **What it must give**, whatever the gateway and
manager side the architect chooses (the gateway alone holds up, down and listed; see section 0):

```json
{
  "paths": [
    {
      "path": "/v1",
      "endpoints": ["/v1/chat/completions", "/v1/completions", "/v1/responses",
                    "/v1/embeddings", "/v1/rerank", "/v1/models"],
      "models": [
        {
          "name": "Swift-Qwen4-35B-A3B-Q8_K_XL",
          "available": true,
          "instances": [
            {"id": "0f902a3d", "engine": "strata", "label": null, "port": 23622,
             "state": "active", "health": "up", "listed": true, "routed": true}
          ]
        },
        {
          "name": "Qwen3-Embedding-0.6B-Q8_0",
          "available": true,
          "instances": [
            {"id": "39740683", "engine": "llama.cpp", "label": null, "port": 23621,
             "state": "active", "health": "up", "listed": true, "routed": true}
          ]
        }
      ]
    }
  ]
}
```

- `paths`: in the gateway's order (today one, `/v1`); `endpoints`: the client routes under it, the
  gateway's own list (never a copy in the fe or the bff that can drift from `router.rs`).
- `models`: every name the manager's gateway answer gives any backend, in any state, each once; the
  page sorts them. `available`: the gateway's verdict, true exactly when the name is in what
  `GET /v1/models` would list now.
- `instances`: every backend that names the model, in the instance list's order (llama.cpp rows first,
  then Strata). `state` in `GET /api/instances` words (`active`, `inactive`, `activating`,
  `deactivating`, `failed`; the manager's `running`, `stopped`, `starting`, `stopping`, `failed` mapped
  to them), so the fe's State badge reads it as is. `health`: `up`, `down` or `unknown` (the probe's
  class). `listed`: the backend's last good probe lists this name (false when not up). `routed`: the
  gateway would send this model's requests to this instance now. `label` and `port` as
  `GET /api/instances` gives them, so the page needs no second read per tick.
- Answers: 200 as above; 401 `session-required` (checked first); 403 `session-not-administrator`
  (ending the session, as every gateway route); 422 `gateway-not-installed`; 503 `gateway-unreachable`
  (new key: the gateway's unit is installed but its read failed or it has no answer from the manager
  yet); 503 `client-unavailable`, 502 `client-other`.
- **A peeked read**: it leaves the session's idle deadline where it was (the page polls it, `fe/DESIGN.md`
  6 Live state), and answers on a read's bound.
- Constraints for the architect (preference, from the trust boundaries in `ARCHITECTURE.md`): the
  read needs no API key (the bff holds none) and is not on the gateway's client listener without one;
  it carries no key, hash or request content; one read per poll, cheap (no probe of its own: the
  gateway's last results).

**Proposed new API error string** (`fe/src/strings/en_US.json`; and in `cli.toml` if the bff's side
keeps it): `api-gateway-unreachable`: `The gateway did not answer: it may be starting or stopped.`

## 3. Layout (GS111a)

The section, in order (1280 px, 880 px main column):

```
Models offered                                           (h2)
What clients reach at each path of the client base URL, and which instance serves each model.
Updated at 09:14:05   [o] Live updates  On              (GS111b)
[stale state line, empty while fresh]                    (GS111b)
[polite status region, empty]                            (GS111b)
/v1                                                      (h3, mono)
Endpoints  /v1/chat/completions, /v1/completions, /v1/responses, /v1/embeddings, /v1/rerank, /v1/models
+------------------------------------------------------------------------+
| Qwen3-Embedding-0.6B-Q8_0                                  * Available |
| Served by                                                              |
|   llama.cpp :23621   * Running                                         |
|------------------------------------------------------------------------|
| Swift-Qwen4-35B-A3B-Q8_K_XL                            o Not available |
| Served by                                                              |
|   strata :23622      x Failed                                          |
+------------------------------------------------------------------------+
```

**GS111.1 Place and heading.** A `section#gateway-routes` with `aria-labelledby="gateway-routes-title"`,
its `h2#gateway-routes-title` `gateway-routes-title`, rendered right after the page's `dl.assets` (Source,
Client base URL) and before the Address and limits section, only while the gateway is installed (the
not-installed view is unchanged). Under the `h2` the paragraph `p.intro` `gateway-routes-intro`. Heading
order h1, h2, h3 ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
[2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels)).

**GS111.2 When the route is read.** The route is read only while the unit shown says `state` `active`
(the page's unit, the arrival read or its poll). For any other state the section shows, in place of
everything after the intro, one Message paragraph `p#gateway-routes-message`: `gateway-routes-starting`
for `activating`, `gateway-routes-off` for `inactive`, `deactivating`, `failed` or any other word. No
read is sent then. When the unit becomes `active`, one read at once.

**GS111.3 Loading.** While the first read is pending: a visually hidden `role="status"` paragraph
`gateway-routes-loading` at once, and after 300 ms a Skeleton of two list items (`fe/DESIGN.md` 6
Loading). The rest of the page never waits for this read: the Switch, the URL and the sections below
render as today.

**GS111.4 A path.** For each `paths` item, in the answer's order: an `h3` whose text is the `path` in
`span.mono` (e.g. `/v1`); then a paragraph `p.gateway-routes-endpoints`: the word
`gateway-routes-endpoints` in `--muted`, a space, then each `endpoints` entry in a `code` element,
joined by `, ` (wrapping between entries; inside a `code`, `overflow-wrap: anywhere` so a long one never
scrolls sideways at 320 px). Then the path's model list (GS111.5) or, when `models` is empty, the
empty Message (GS111.9).

**GS111.5 The model list.** A `ul.gateway-routes` with `role="list"` (WebKit drops the role of a styled
`ul`, as Tile), one `li` per model, **sorted by name** with `localeCompare(…, undefined, {sensitivity:
'base', numeric: true})`, keyed by name. The box takes the table box's lift (`--bg`, `--radius-card`,
`--shadow`, the 1px transparent border, `fe/DESIGN.md` 5.2 Table); items separated by a 1px `--line`
hairline; each item padded `--space-3` block and `--space-4` inline; `--space-3` between the endpoints
line and the box.

**GS111.6 A model item.** First a head `div.gateway-routes-head` (flex, `flex-wrap: wrap`,
`justify-content: space-between`, `align-items: center`, `gap: var(--space-1) var(--space-3)`): the name
in `span.mono` with `overflow-wrap: anywhere; min-width: 0` (the name clients select, never cut), then
the availability `span.gateway-routes-available`: the State badge shape of `active` (filled circle,
`--success`) with `gateway-routes-available` when `available` is true, else the shape of `inactive`
(hollow circle, `--muted`) with `gateway-routes-unavailable`; the shape `aria-hidden`, the word its text
([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)). Then, `--space-2` below, the label
`p.gateway-routes-by` `gateway-routes-served-by` in `--muted`, then a `ul` (`role="list"`, no bullets,
no indent beyond the item's padding, `--space-1` between lines) of the model's `instances` in the
answer's order, keyed by `id`.

**GS111.7 An instance line.** An `li` (flex, wrap, `align-items: center`, `gap: var(--space-1)
var(--space-3)`) holding, in order:
- a link to `#/instances/<id>` whose text is the instance's name by `instanceName`
  (`fe/src/Instances.tsx`: the label, else `instance-name-auto` `{engine} :{port}`), at least 24 by
  24 px ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum));
- only when `label` is a non-empty string: the engine's name (`engine-name-llama.cpp`,
  `engine-name-strata`) in `--muted`;
- the instance's State badge (`StateShape` and `stateLabel` of `state`);
- only when `routed` is false and `state` is `active`, the reason `span.gateway-routes-reason` in body
  colour, `overflow-wrap: anywhere; min-width: 0`: `gateway-routes-checking` for `health` `unknown`,
  `gateway-routes-not-answering` for `down`, `gateway-routes-not-listed` for `up` with `listed` false.
  Any other combination (routed false with nothing to blame) shows no reason.
Example lines: `strata :23622` Running; `Coding assistant` Strata Running "Not answering the gateway.";
`llama.cpp :23621` Stopped.

**GS111.8 A model served by several instances.** Each serving instance has its line; the model is
Available when at least one is routed (the answer's `available`, the page derives nothing). E.g.
`Qwen3-Embedding-0.6B-Q8_0` Available, served by `llama.cpp :23621` Running and `llama.cpp :23623`
Stopped.

**GS111.9 Empty.** A path whose `models` is empty, or an answer whose `paths` is empty: one Message
`p#gateway-routes-message` `gateway-routes-empty`, followed by a link `#/profiles/instance` with the
text `nav-instance-profiles` (the next action, `fe/DESIGN.md` principle 12).

**GS111.10 Errors of the first read.** No list yet and the read fails: one Message
`p#gateway-routes-message` (not an alert: no action of the user's failed): `api-gateway-unreachable`
for 503 `gateway-unreachable`, `gateway-routes-read-failed` for any other failure (503
`client-unavailable`, 502, a body of another shape, a network error). The poll retries (GS111b); no
Read again button (the Stale state line's rule, `fe/DESIGN.md` 5.2). 401 and 403 sign out as the
page's unit poll does (brief 59; while Address and limits holds an unsaved edit, the read stops and
changes nothing, 68 GQ.10). 422 `gateway-not-installed`: the page's not-installed view, as the unit's.

**GS111.11 320 px and 200 % text.** At 320 px the availability word drops under the name (the head
wraps), the reason under the state on an instance line, every name and endpoint wraps inside the box;
the page has no sideways scroll at 320 px and at 200 % text
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text));
the head's name and word stay vertically centred on their line within 1 px when on one line.

## 4. Strings (proposed, `fe/src/strings/en_US.json`)

| Key | English |
| --- | --- |
| `gateway-routes-title` | `Models offered` |
| `gateway-routes-intro` | `What clients reach at each path of the client base URL, and which instance serves each model.` |
| `gateway-routes-loading` | `Loading the models the gateway offers…` |
| `gateway-routes-endpoints` | `Endpoints` |
| `gateway-routes-available` | `Available` |
| `gateway-routes-unavailable` | `Not available` |
| `gateway-routes-served-by` | `Served by` |
| `gateway-routes-checking` | `Not checked by the gateway yet.` |
| `gateway-routes-not-answering` | `Not answering the gateway.` |
| `gateway-routes-not-listed` | `Does not offer this name yet: restart the instance to apply it.` |
| `gateway-routes-empty` | `No model is offered yet: no instance serves a configuration.` |
| `gateway-routes-off` | `The gateway is not running, so it offers no model.` |
| `gateway-routes-starting` | `The gateway is starting: its models show once it answers.` |
| `gateway-routes-read-failed` | `Could not read the models the gateway offers. The page keeps trying.` |
| `api-gateway-unreachable` | `The gateway did not answer: it may be starting or stopped.` |

Reused, unchanged: `nav-instance-profiles`, `instance-name-auto`, `instance-unnamed`,
`engine-name-llama.cpp`, `engine-name-strata`, `instance-state-*`, and for GS111b `node-usage-updated`,
`node-usage-live`, `node-usage-live-on`, `node-usage-live-off`, `stale-state` (same thing, same words:
`fe/DESIGN.md` 7). GS111b adds three keys, listed there. Paths, endpoints, model names, ports and
engine ids are data, not strings.

## 5. Keyboard, focus, screen reader (GS111a)

- New Tab stops: each instance link, in reading order (path by path, model by model, line by line),
  after the Client base URL's Copy and before Address and limits; GS111b adds the Live updates Switch
  before them. Nothing else in the section takes focus
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- A screen reader hears: heading level 2 "Models offered", the intro, heading level 3 "/v1",
  "Endpoints /v1/chat/completions, ...", list 2 items; item: the model name, "Available", "Served by",
  list 1 item; link "strata :23622", "Running" (and the reason when there is one)
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- Forced colours: the shapes keep the State badge's rule (`forced-color-adjust: none`, `CanvasText`).

## 6. UX check states (GS111a; `fe/ux/check.js`, `fe/ux/stub.py`)

Stub: `GET /api/gateway/routes` shaped by a new `gwroutes=` (default `two`), answered only as below:
- `two`: the JSON of section 2 (both Available).
- `down`: Swift's instance `failed`, `health` `down`, `routed` false, the model not available.
- `multi`: as `two`, the embedder also served by `{"id": "5b1e09aa", "engine": "llama.cpp", "label":
  "Embedder spare", "port": 23623, "state": "inactive", ...}` and Swift's instance `active`, `health`
  `up`, `listed` false (the rename case), a second model `Swift-Qwen4-35B-A3B-Q8_K_XL-long-context-64k`
  not available.
- `empty`: `{"paths": [{"path": "/v1", "endpoints": [...], "models": []}]}`.
- `unreachable`: 503 `gateway-unreachable`.
- `long`: one model named with 64 characters and no break (`Swift-Qwen4-35B-A3B-Q8_K_XL-...` padded),
  served by an instance labelled with 48 characters.
`settings=gwactive` gives the active unit.

States, each at 1280 and 320 px, light and dark, in the three browsers, axe and no sideways scroll:
`settings-gateway-routes` (two), `settings-gateway-routes-down`, `settings-gateway-routes-multi`,
`settings-gateway-routes-empty`, `settings-gateway-routes-unreachable`, `settings-gateway-routes-long`,
and the existing `settings-gateway` (unit inactive) now also expects `#gateway-routes-message` with
`gateway-routes-off`. Each new state probes the list box's `scrollWidth` against `clientWidth` (UX check
pitfall 86c). Existing gateway states with `settings=gwactive` now render the list: check their `then:`
chains, which take the first visible match (`main a`, `[role=switch]` and the like would now find a
section's link or the Live updates Switch first).

**Tests that change** (the page sends one more read when the unit is active): the Vitest suites that
count or sequence the page's fetches, at least `SettingsGatewayLive59`, `SettingsGatewaySwitch58`,
`SettingsGatewayStale63`, `SettingsGatewayKa77*`: their fetch mocks must answer
`GET /api/gateway/routes`.

## 7. Out of scope

- Any action in the section (start, restart, rename): the instance link leads to the page that has them.
- Which endpoint a model supports (the gateway does not know), request counts, queue and load per
  instance (the gateway's `/metrics`), the affinity table, the API keys a model is reached with.
- A per-engine or per-model path: none exists; the data's `paths` array leaves room for one.
- The node page's gateway row and the Overview: unchanged.
- Windows: no gateway package there (the page's not-installed view).
