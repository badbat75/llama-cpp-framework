# Web UI design guide

The design guide of the web UI served by `pai-bff` (`fe/`). Kept by the `designer` agent; the coder
and the tester apply it, and every slice brief (`fe/briefs/`) builds on it. Rules marked
**(preference)** are design choices, not facts; everything else names its source.

The web UI is the framework's only graphical configurator: the native `pai-config` was removed in
2.99.1, and on Windows a desktop icon and a Start Menu shortcut, on Linux an app-menu launcher, open
it through `pai web`. The headless reference for each task is the command line `pai` (its texts in
`crates/core/strings/cli.toml`); the web UI keeps the names, order, defaults and checks the
configurator had, recorded in the briefs, and says where it differs on purpose.

## 1. Principles

1. **Same task, same words.** A field keeps the name, card, order and default it had in the removed
   configurator (recorded in the briefs) and uses the words `pai` prints: "Max models" stays "Max models".
2. **The server decides.** The fe checks a value only to answer fast (a whole number in the range the
   API gave, no `;` or `#` in a path). Every rule is enforced again by the bff and the manager; a
   refusal comes back as a strings key plus args, and the fe shows it in its own text.
3. **Nothing about the browser's machine.** CPU counts, network interfaces, default folders and
   devices are the server machine's, read from the API. The fe never resolves a path or a default
   itself.
4. **No empty chrome.** A tab list with one tab, a filter with one choice, a nav entry for a page
   that does not exist yet: none of these are shown. The structure has a place for them (section 2);
   they appear when their second item or their page does.
5. **Smallest design that does the job.** Reuse a component of section 5 before adding one; add a
   token or a pattern here only when a slice needs it.

Rules every brief applies without being asked (user, 2026-11-23: "the designer should know these
things"; "pochi click per raggiungere un'azione"). Each is a preference grounded in common
admin-console practice unless a criterion is cited:

6. **Primary actions on screen without scrolling.** A page's commands (Save, Discard, Start, Stop,
   Delete) sit at its top, beside the status they change, and stay reachable while the page scrolls
   (the Save bar sticky at the top).
7. **Few clicks to an action.** The common tasks of a list (start or stop an instance, switch a
   profile on or off) are on its row or tile, not only on the detail page. A brief counts the clicks
   from the Overview for the task it touches, and puts a shortcut where the count passes 2.
8. **Lists add and remove with icons.** An `x` on the item, one `+` after the list, a `−` on each row of
   a list whose things can be deleted (disabled with its reason when it cannot act), and a Delete text
   button in the Save bar of the thing's own page; each with its words visually hidden, and a
   Confirm in place for anything that cannot be undone.
9. **A control has room from what it does not belong to.** At least `--space-3` between a list and
   the control after it, and `--space-3` between a button and the group it opens. Group by distance:
   less room inside a group than between groups.
10. **Status beside its control.** A thing's state (on or off, running, used by) is a sentence or a
    badge next to the control that changes it, on its page and on its list row, so no one has to go
    to another page to act on what they read.
11. **Show the relations an administrator acts on.** A list shows what each row is used by or serves
    (instances of a profile, profiles of an instance), so the question "what breaks if I change this"
    is answered on the list.
12. **Every empty or failed state says what to do next,** with the control to do it when there is one
    (the `+` of an empty list, Read again for a failed read).
13. **A page names how to reach the thing it manages:** an instance shows its address, with a way to
    copy it.
14. **Measure before handing over:** the brief states sizes, gaps and alignment as numbers, and the
    review measures them in the three engines at 1280 and 320 px. Passing axe-core is not a layout
    review.

## 2. Information architecture

### 2.1 The map

Every page of the finished web UI, in nav order. "Slice" says when it is built; a page with no slice
is not in the nav yet. "Who": "anyone" includes the signed out; "administrator" means signed in, which
only an administrator can be (section 3). Since slice S1a (`fe/briefs/09-signin-only.md`, user
2026-11-19) no page is "anyone": a visitor who has not signed in sees only the sign-in page.

| Nav entry | Route | What it holds | Who | Slice |
|---|---|---|---|---|
| Overview | `#/` | Framework version; the instances as tiles under the host name (name as a link, state badge, engine when two or more; Port, Tags, Start at boot; a tile whose latest settings are not applied says so, a Failed one its reason, brief 67), followed every 5 s while the page is visible (brief 131); beside the host name, on a node with a gateway, **Show live traffic** (PL1, brief 138); New instance (create form in place, 17c) | administrator (since S1a) | 1a (moves today's page); H6a, H6b (`fe/briefs/08-hearth-h6-overview.md`); S1 (`fe/briefs/09-signin-only.md`); T1 (`fe/briefs/12-instance-tags.md`); 13 (`fe/briefs/13-node-about.md`) |
| Nodes > *host* > *instance* (shown by its name, label or `engine :port`, never the id: briefs 16 17f and 28) | `#/instances/<id>` | Header: the display name (label, else engine and port) with a pencil button after it that edits it in place (17f2; brief 28 took the id line away), engine, port, state badge, Start / Stop / Restart, start at boot; **Speeds**, this instance's Speed rows (5.2) with their own Live updates Switch (PL3, brief 138); Instance tags. Then **Instance profile** (one select of the pool's profiles with the one it runs selected, the button Switch profile, off until the choice differs, and a link Open this instance profile, drawn with one profile too, the button then off; briefs 90a, 90f) and **Address** (host and port: brief 26, IP6, replacing 17d's Server profile and 17e's Model profiles), **On request** (Start on request, written at the click; Takes turns with, one box per other instance with its own Save turns; What requests do, the effects of the ticks by instance name; brief 127), **Remove instance** (not for `default`, only when stopped). The Server form is no longer here (slice 17a). **Show log**, a link to its log under the run actions (brief 71 LG.12) | administrator | 1a, 1b, 1c; T1 (port, tags); 17a to 17e (`fe/briefs/16-server-profiles-and-instances.md`); LV7 (`fe/briefs/71-log-screen.md`); GW10 (`fe/briefs/127-engine-switching.md`) |
| Profiles > Instance profiles | `#/profiles/instance`, `#/profiles/instance/<p>`, `#/profiles/instance/<p>/models/<m>` | The instance profiles: name, server profile, configuration count (brief 89), used by; New instance profile (create form in place). A profile's page: the name with its pencil (brief 28), its server profile select (the one in use selected, "Switch server profile", an Open link, drawn with one server profile too, the button then off: briefs 90c, 90f) and its section Configurations (table Configuration | Model | Placement | actions, the Model a link to the model profile; below 640 px the Model and Placement columns fold into the first cell, brief 90b; + to add, a copy icon per row to duplicate the model as a new model profile listed with the same entry settings, a minus to remove), each written at once, no Save bar. An entry's page (brief 86): the copy's arrival notice first when it comes from a Duplicate, the field "Model profile" (brief 128: the model the configuration runs, a select saved with the rest; the page follows the pick before the save and names the settings kept from the old model and the ones Save removes), the field "Name clients select" (brief 91: the configuration's name, saved by the page's own Save with the other changes, a warning shown only while a valid new name is typed, a refusal under the field), a sentence saying it sets context, GPUs, layers, batch and cache here and that the rest is in the linked model profile, a button that copies another entry's settings of the profile into the form, then the cards, **Common** first (context, parallel, batch sizes, cache types, GPUs and GPU layers, moved out of their cards, not repeated), then GPU distribution, Tensor placement, Hardware, Resource / context, KV cache, ... with the Save bar. The Models table's Placement column shows `ctx 32768 · CUDA0, ROCm0 · 2 more` (each part whole while it fits; below 640 px the column is hidden and the same text sits under the name, brief 87 and 90b), and a Duplicate that was made but not listed says so in a Notice row under its source with a link to the model profiles list | administrator | IP6 (`fe/briefs/26-instance-profiles.md`), 85 (`fe/briefs/85-duplicate-entry.md`), 87 (`fe/briefs/87-instance-profile-polish.md`), 88 (`fe/briefs/88-shadows.md`: a model profile is a template; each row is a Shadow with the name clients select, asked in place at the add and, from brief 91, renamed on its entry page, "Shadow of <original>", Add another Shadow replaces Duplicate; briefs 82, 84 and 85 part B are superseded there, and the model profile page lists its Shadows and disables Delete while any exists) |
| Profiles > Server profiles | `#/profiles/server`, `#/profiles/server/<id>` | The pool: name, tags (under the name below 480 px, brief 28 V2f), used by (instance profiles; the port moved to the instance, IP6); New server profile (create form in place). A profile's page: the name with its pencil (brief 28), Used by, Delete while unused, the whole Server form and save | administrator | 17a, 17b (`fe/briefs/16-server-profiles-and-instances.md`) |
| Profiles > Model profiles | `#/profiles/model`, `#/profiles/model/<id>` (an old `#/models` or `#/models/<rest>` is rewritten in place to `#/profiles/model` or `#/profiles/model/<rest>`, no history entry: `fe/briefs/05b-profiles-nav.md` 5b.8, 5b.9) | The one mixed model profile list (every engine), each row with its name, its tags (filtered, brief 31), engine and the instance profiles that use it (IP5: no on/off any more); above it the Download panel of a Hugging Face create (brief 48: the manager downloads, then creates the profile); the model profile editor, its head showing where its model was downloaded from (brief 48 D) (the name with its pencil, brief 28), hardware-free (only `MODEL_PROFILE_STAY_KEYS`), its engine the first row of the Assets card (section 2.2) A model profile's page says what uses it in one "Used by" section under its head (brief 93): a table Configuration | Instance profile, one row per configuration of the model, each a link (the configuration's entry page, the instance profile's page), below 640 px the Instance profile column under the configuration; a model with none says so and links the instance profiles list; the old head row "Used by" is gone. | administrator | 2a (list), 2b (filter), 2c (on/off), 2d (model profile page, read), 2e (plain cards, read: `fe/briefs/02e-model-profile-cards.md`), 2h (save of those cards: `fe/briefs/02h-model-profile-save.md`); GD1, GD2 (GPU distribution: `fe/briefs/14-gpu-distribution.md`); the rest `fe/briefs/02-models.md` section 0; 05b (the Profiles group and the routes) |
| Nodes > *host* (the node's name is the link, its instances under it, brief 34) | `#/node` (hub mode: `#/nodes/<node>`, `#/node` rewritten to the local node) | The node (`h1` its name, else "This node"): host name, OS, kernel, framework version, and the gateway (its state word with its shape, "Not installed" or "Could not be read", muted and with no link for the last two; its own `GET /api/gateway/enabled` at each arrival and Read again, brief 64); each installed engine and its GPU backend packages. Right after the host list, "Updated at" with seconds and the **Live updates** Switch (On at each arrival, 2.2.2), one for all the live sections under it; **Speeds**, a Speed row (5.2) per configuration and the Speed history link, which need no gateway (PL2, brief 138); then **System** (briefs 70, 130): a Metric tile (5.2) for the CPU load and one for the system memory, each with its temperature when the node has the sensor. Then **GPUs**, per GPU (numbered `h3`) its two Metric tiles, Use and Memory, joined by PCI address, then a value list: vendor, PCI address, driver and Vulkan driver (`GET /api/node`, brief 79). Every figure and chart comes from one tick each 5 s while visible and the Switch On (`GET /api/node/metrics`, its history and `GET /api/gateway/speeds`, both at `range=5m&poll=1`, all *peeked*: the page does not keep the session, and after a sign-in the charts are full again). When no card has a memory reading (NVIDIA, Intel, the observer down, Windows) the engine probe's rows, each with its meter, follow the System tiles, labelled "Measured by the engine's probe at ...: not a live reading." (`GET /api/node/devices` read only then; one sentence when the live read failed); without the observer there is no tile. The history is not here: a tile opens its metric's window. After them, the section **Hugging Face account** (`GET /api/hf/account`, its own read; left out of Copy this page): the node's one account, shared by its administrators, with Connect (a device code: the **Waiting panel**, three numbered steps, the code as text with Copy, the time left in whole minutes; its read polled every 5 s and at the tab's return, never moving the focus but when it removes the focused control) and Disconnect | administrator | AN5 (`fe/briefs/18-about-node-info.md`); E1, E2 (`fe/briefs/33-hf-account.md`); NL (`fe/briefs/34-node-link.md`); LM5 (`fe/briefs/52-live-gpu-memory.md`); M6 (`fe/briefs/70-node-metrics.md`); LM6 (`fe/briefs/79-node-gpu-memory.md`); step 46 (`fe/briefs/130-node-live-charts.md`); LO1 (the Gateway row, `fe/briefs/64-small-leftovers.md`) |
| Log window (no nav entry: opened by the Show log link of an instance, of Settings > Gateway, and of Settings > System for the manager and the web service) | `#/logs/instance/<id>`, `#/logs/gateway`, `#/logs/manager`, `#/logs/web` (the bare `#/logs` rewritten in place to `#/`) | One log of the node in a browser window of its own, with no banner and no nav: one thin bar (the `h1` naming the log, Filter lines, the Follow Switch, On at arrival, Download) and the Log view filling the rest, from the last 500 lines (`GET /api/logs/{log}`), followed over `GET /api/logs/{log}/stream`, hidden or not | administrator | step 45 (`fe/briefs/129-log-window.md`), over LV7 (`fe/briefs/71-log-screen.md`) |
| Metric window (no nav entry: opened by a Metric tile of the node page) | `#/metrics/cpu`, `#/metrics/ram`, `#/metrics/gpu/<pci>`, `#/metrics/vram/<pci>` (the bare `#/metrics` rewritten in place to `#/node`) | One metric's history in a browser window of its own, with no banner and no nav: the log window's bar (the `h1`, the ranges 1 h, 4 h, 24 h, 7 d, 30 d, 1 h at arrival, Updated at, Live updates), then one Chart of its use and, when it has a sensor, one of its temperature over the same times. Below 45em the axis labels stand above and below the plot; at 1 h and 4 h within one day the axis has times only (brief 131). Read again by itself once per bucket of the range (`GET /api/node/metrics/history` with `series`, `poll=1` but for the user's own acts); the end of the session keeps the charts and offers Sign in | administrator | step 46 (`fe/briefs/130-node-live-charts.md`, 131) |
| Traffic window (no nav entry: opened by the Show live traffic link of the Overview only: user, 2026-12-24) | `#/traffic` | The gateway's live traffic in a window of its own, 960 by 860 asked for, no shell: a bar with the `h1`, Collapse all or Expand all, Updated at and the Live updates and Animation Switches; a strip that says one thing at a time (the session ended, with Sign in; the stale line; the stream's fault); the Traffic tree (5.2), in a box that scrolls under them, at most 80rem wide and centred. `GET /api/gateway/routes` every 5 s and the stream `GET /api/gateway/traffic`; off, starting, not installed and not answering are said here, not in Settings | administrator | LT5 and LT7 (`fe/briefs/134-traffic-window.md`), the tree from briefs 111 and 132, its folding from 135; the speeds left it for the node page (PL2, `fe/briefs/138-speeds-placement.md`) |
| Speed history (no nav entry: the Speed history link of the node page and of an instance's) | `#/speeds` | Every configuration with a recorded speed, stopped and removed ones too, in a window of its own, the latest answer first: name (the link, same window), engine, instances, last answer, "not running now". `GET /api/gateway/speeds/configurations` once, with the live speeds and the instances for the names; it does not need the gateway | administrator | step 53 (`fe/briefs/136-speed-charts.md`) |
| Speed window (no nav entry: opened by a Speed row of the node page or of an instance's, or from the list) | `#/speeds/<config>` | One configuration's prefill, generation and conversation length in a browser window of its own: the metric window's bar and strip (its ranges and 1 year; at arrival the shortest from 24 hours up that holds the last answer), who it is and since when it is recorded, All or one instance when it has two or more, three Charts over the same times, the changes of settings and engine version. Read again once per step, 1 minute at least and 1 hour at most (`GET /api/gateway/speeds`) | administrator | step 53 (`fe/briefs/136-speed-charts.md`) |
| About (last entry of the last list) | `#/about` | The web service's machine: the framework's version and the operating system with its version (`GET /api/version`) | administrator | 13; AN5 (`fe/briefs/18-about-node-info.md`) |
| Downloads | none | No page of its own (brief 48, choice 1: one job at a time does not earn a nav entry): the Hugging Face search is the create form's dialog (brief 38), the running download the Models list's Download panel (CM7b) | administrator | brief 48 |
| Benchmarks | `#/benchmarks` | Run a benchmark, saved runs, reports | administrator | later, **open** (below) |
| Results | `#/results` | The benchmark portal: published campaigns from `bench.db`, read-only | anyone (to decide) | later |
| Hardware | `#/hardware` | Devices, live GPU / CPU / memory / disk monitor of the server machine | administrator | later |
| Integrations | `#/integrations` | OpenCode and Claude Code snippets built from the server settings | administrator | later, **open** (below) |
| Settings > Network (a group like Profiles, between Profiles and About; each entry appears with its page) | `#/settings/network` | The framework's own components, not the engines (step 13f): the web UI's address (`bff.ini` `[Bff] Listen`), the gateway's (`gateway.ini` `[Gateway] Listen`), the instances' port range (`manager.ini` `[Node] EnginePorts`), one `h2` section each (the gateway's only when the gateway is installed, brief 62 GE.7), read from `GET /api/settings`, each saved on its own; moving the web UI confirms in place and ends on a link to the new address | administrator | NS3 (read), NS4c (the gateway's address and the range, `fe/briefs/55-network-saves.md`), NS5d (the web UI's address, `fe/briefs/57-web-address-save.md`) |
| Settings > System | `#/settings/system` | The **Session timeout** (`web.session-idle`, minutes, its own Save, a Notice above 60; absent when the manager has no such row, brief 133) and, before it, the node's models folder (`manager.ini` `[Node] ModelsDir`), saved on its own with a note that a change moves no file; on Windows the same section with its own texts (no downloads from the page there) and, when the services cannot read the folder, the command that lets them | administrator | NS3b (read, brief 36), NS6c (save, `fe/briefs/65-models-dir-save.md`), NS6w-3 (Windows, `fe/briefs/125-models-dir-windows.md`) |
| Settings > Gateway (in the menu as the Gateway line under the node, only on a node with a gateway, briefs 62 and 78; the address still opens the page, which says when it is not installed) | `#/settings/gateway` | The gateway on or off (a Switch named by the page heading, `checked` = started at boot, On also starting it now) with its state beside it, both following the gateway every 5 s (`GET /api/gateway/enabled`, a read that leaves the idle deadline), then Source and Address read only, Address linking to Network, and the Client base URL (`http://<host>:<port>/v1`, the wildcard shown as the page's host) with Copy a value; what On exposes (a non-loopback address, the key every client needs) said before the click, no question asked; last, the card **API keys** (`GET|POST /api/gateway/keys`, `DELETE /api/gateway/keys/{id}`, through the manager's key verbs; the page never reads the keys file): name with the id under it, created (local time), created by, a trash can per row with a Confirm in place, the `+` opening a Create form in place whose 201 shows the key once (Shown once), a plain-HTTP Notice in the form off a secure context; between them the section **Address and limits**, one Save for the gateway's address, its five limits, its TCP keepalive (on/off and three figures disabled while off) and the group **Switching between instances** (nine figures, five in a Fold of rare fields, brief 133), restarting a running gateway unless only switching figures changed; in the Switch's row, after the state, the link Show log, there whatever the gateway's state; a `gateway.ini` the manager cannot read leaves the page standing, a Notice in the place of Address and limits (brief 124) | administrator | NS3b (read, brief 36), NS7 (the switch, `fe/briefs/58-gateway-switch.md`; its state followed, `fe/briefs/59-gateway-live-state.md`), CU (the client base URL, `fe/briefs/60-gateway-client-url.md`), GK2 (the keys, `fe/briefs/61-gateway-keys.md`), GQ5 (`fe/briefs/68-gateway-settings.md`), GW5d (`fe/briefs/75-affinity-ttl.md`), GQ7c (`fe/briefs/77-gateway-keepalive.md`), GN (`fe/briefs/78-gateway-under-node.md`), GS111 (`fe/briefs/111-gateway-synopsis.md`, `fe/briefs/111b-gateway-synopsis-live.md`), GS124 (`fe/briefs/124-gateway-synopsis-finish.md`), SW (`fe/briefs/133-switching-figures-and-session-timeout.md`), LT5 (`fe/briefs/134-traffic-window.md`) |

Deliberate moves from the GUI:

- **Start at boot is on the instance header, not in Settings.** It is the instance service's state
  (manager `BootEnabled` / `SetBootEnabled`), not a preference of the user, and each instance has its
  own.
- **No per-user settings.** The Settings group holds the node's framework components (brief 36),
  never a user's preferences. The removed configurator's per-user settings (start at login, start
  minimized, window sizes, "start llama-server when pai-config launches") have no meaning on the
  web. Log rotation applies only where `pai` spawns llama-server itself (macOS), and the bff does not
  run on macOS: dropped.
- **Restart exists** (the GUI has none; `pai control restart` does).

**Open: per-user state with no home yet.** `settings.ini`, `bench.db` (and the benchmark's prompt
and database choice) and `opencode.json` are per OS user and live in the
user's home, which the bff's account cannot reach (`ProtectHome`; inventory section 4.1). The Hugging
Face account is not among them: it is the node's, on the node's page (brief 33). Until the
user decides where a web user's state lives, Downloads, Benchmarks and Integrations stay out of the
nav, and the Settings group holds no per-user setting. Integrations can ship earlier as read-only snippets (copy, no write).

### 2.2 Engines and instances

Decided with the user on 2026-11-14.

- **Instances** belong to an engine (the service `llama.cpp@<id>`). The route uses the bff's instance
  id (`#/instances/default`, as `/api/instances/{id}/...`). The page shows the name as the heading
  and "`<engine>` instance" under it: the engine is a fact about the instance, not a control.
- The Overview's tiles show an engine line ("`<engine>` instance") only when the instances span two or
  more engines.
- **Names, never ids** (user's UR4 and UL3, `fe/briefs/28-names.md`): an id is in a URL, a request path or a
  DOM id, and never text, accessible name or message. A reference shows the name the app's one names
  store holds (`GET /api/profiles/names`, `fe/src/names.ts`); a row's own name wins. A profile name that
  cannot be read shows "Name not read" (`name-unread`): its link stays, its rename and delete are not
  offered, and the page says so once with Read again. Uniqueness is the manager's word: no form
  pre-checks it. A profile that is gone has its kind as the heading and a `-gone` sentence.
- **Rename in place** (`fe/src/NameEdit.tsx`; 16 17f2, 28 V2d): the pencil after the `h1` of an instance or
  profile page opens the name form; Escape or Cancel returns the focus to it, and unsaved edits of the
  page are untouched. A model profile's form warns that clients must be changed, as the box's
  description, not a live region.
- **Tags** (T1, `fe/briefs/12-instance-tags.md`) are labels only (the router routes by model name).
  A server profile has tags and an instance has its own; the instance shows the union, the
  profile's first. The tile shows the union unlabelled; the instance page edits only the instance's
  own, as Chips (brief 15, user 2026-11-21: group **Instance tags**, each add and removal saved at
  once, outside the Server form; a typed, unconfirmed tag makes leaving ask, as the Server form
  does; the profile's tags are fixed chips under "From the server profile", read-only until the
  server profile page). A model profile has its own tags too (brief 31): the same field in the **Tags**
  card, first on its page, saved at once outside the Save bar; muted text under the name on the list,
  where the filter matches them. The suggestions are one vocabulary over the three. Tags are data, never translated; the tile joins them by ", " as in the file
  (`Tags = coding, fast`).
- **Model profiles** are one mixed list for every engine. Each model profile has an engine, chosen
  from the **available engines** the bff lists (today only llama.cpp). A model profile's engine is the
  engine whose model profile file holds it (each engine keeps its own files: llama.cpp's `presets.ini` and
  `presets.ini.disabled`), never a key in the file: llama-server refuses a `--models-preset` file with
  a key it does not know (llama.cpp v1.0.0 `common/preset.cpp`, "option not recognized in preset").
  - **One profile for every engine** (step 32, brief 121, planned for NB8; supersedes the per-engine rows and the
    summary line below once it ships): a profile is its shared settings (name, sampling and reasoning, tags) plus one
    **form** per engine it is on. The list has one row per profile, its **Engines** cell a list of fixed chips (one per
    form). The page, under the engine rule, shows an **Engines** row under the `h1` (label, chips, **Add to Strata**)
    and one `section` per part with its `h2`: **Every engine** (Tags, Sampling and reasoning), then each engine's form,
    whose heading row holds **Remove from <engine>** when the profile has two forms (Confirm in place). One Save bar
    saves every part. No merge action.
  - The model profile editor shows the **Engine** as text, the first row of the Assets card (H11b,
    user, 2026-11-18: `fe/briefs/08-hearth-h10-h11.md` section 3), in the body font, not mono, and
    in the summary line under the title. There is no engine control: moving a model profile to
    another engine's file, which writes no key, is a later slice with its own brief.
  - Every model profile today is in llama.cpp's files, so it is a llama.cpp model profile: the editor shows llama.cpp,
    no migration prompt.
  - **Engine not available**: a model profile in the file of an engine the list lacks (e.g. Strata
    uninstalled); possible only once a second engine's model profile file exists. The
    list row shows the engine name with the text "not available"; the editor's Engine row reads
    "`<engine>` (not available)" and a Notice (icon, no role) above the Assets card says no instance
    can serve the model profile until the engine is installed again, so it is seen with the card closed. Its other fields stay readable;
    fields of an engine the fe does not know are shown read-only as raw `key = value` lines, kept on
    save.
  - The model profile list's Engine column is always shown (each row has an engine), sorted with the list.
- Engine display names are strings keyed by engine id (`engine-name-llama.cpp`, `engine-name-strata`; an unknown id shows itself): the bff's `name` equals the id and is not read.
- **The second engine, Strata** (briefs 98 to 98d, user 2026-12-16). The engine is chosen once, where an object is born:
  the Engine radio on New server profile and New model profile, drawn only when `GET /api/engines` lists two engines
  (Strata is listed only with a backend installed). A new instance profile takes its server profile's engine, a new
  instance its instance profile's, so those forms ask nothing and their selects name an option "Name (Engine)".
  **The engine rule**: an object's engine shows, as a muted line under its title or the second line of a list's name
  cell, when the node has two engines or the object's engine is not llama.cpp; a llama.cpp-only node sees no engine
  text. A page of an engine draws that engine's own form (the same route, shell and Save bar), never the other engine's
  controls disabled. Pickers list objects of the object's own engine. A Strata model profile pool, server profile and
  configuration have their own field tables (briefs 98b, 98c, 98d); a Strata instance profile holds one configuration
  on at a time (the others' switches are disabled with a tip, an added one arrives off). A profile of an engine that is
  no longer installed shows one Notice and its fields disabled, without a Save bar.
- **Preparing a model for Strata** (brief 99, S8d6): started where a model is assigned: the Add form of a Strata
  instance profile lists the llama.cpp model profiles as a second `optgroup`, and a llama.cpp model profile page has
  "Prepare for Strata". Both open one in-place card that scans the file and shows what Strata found, what is missing
  (Prepare disabled, with the reason as text), two switches (draft layer on, picture reader), what will be written and
  the new profile's name. The job is a row of the Download panel (phase, cancel, discard), mounted also on those two
  pages. A done Strata row also shows once per page load for a job that ended while the user was away (brief 106.11).
  The card is the Download panel's box with no shadow; each found file is its name, then role and size muted under it
  (brief 106a). The draft vocabulary is never shown. The delete of the llama.cpp copy (S8d8) has its place after the done
  row's links.

### 2.3 Navigation

- Hash routes (`#/...`): the bff serves only `/` and `/assets/*`, so the fe routes on the fragment
  and the bff needs no fallback route.
- The nav lists only pages that exist (brief 20, user 2026-11-22: the manager's and the director's
  web UI are one interface, the director showing more). Signed in, in order: **Overview** (`house`
  icon) in a `ul` of its own with no label, outside every group (the landing page; in hub mode the
  view of every node). Then **Nodes**: a `p.nav-label` "Nodes" and a `ul` labelled by it with one
  `li` per host; each `li` holds the host's link (`computer` icon, `#/node`, brief 34) and, when there
  is an instance, a `ul` labelled by it with one link per instance (`box` icon, the same for each), from
  `GET /api/instances`, in the manager's order; the group labels "Nodes" and "Profiles" carry no icon. The
  host's link reads the `name` of `GET /api/version`, read once per session by the shell, and "This
  node" while that read is pending or after it failed (the shell's read never signs out); the
  Overview's `h2` over the tiles reads the host name or "Instances". With one host the group
  does not collapse; hub mode (step 14) adds a disclosure button after each link, a target of its own
  (`aria-expanded`, controlling its host's list), never the link itself (principle 4).
  The host's link is always shown, so the node's page is always reachable; its instance links appear once a list
  read gave instances and keep the last success through a failed read. An instance link is the
  instance's **name** (user, 2026-11-23; briefs 16 17f and 28): its free label, else its engine and
  port (`llama.cpp :9931`), else "Unnamed instance" (`instance-unnamed`); the menu entry is the name
  only. The same name heads the Overview tile and the instance page. It sits in `span.nav-instance`, on one line
  beside the icon (brief 37): the instance link's padding is `--space-2` a side so the widest
  unlabelled name, `llama.cpp :65535` in the current entry's bold, fits the 248 px column; a longer
  name (a user label) ends with an ellipsis, the span's `title` and the link's name holding it whole,
  and the instance page's `h1` showing it. Never a second line: the current entry's bold must not
  make the pill jump. The narrower padding is the instance links' alone (`.nav ul[aria-labelledby='nav-host'] a`);
  the host link keeps 16 px, and its name, in the same `span.nav-instance`, is one line with an
  ellipsis and a `title` too, whole in the node page's `h1` (brief 37 NW.3b). Then the **Profiles** group: a `p.nav-label` and a `ul` labelled by it, with "Server
  profiles" (`server` icon, from slice 17a, which builds its page) then "Model profiles" (`layers`).
  Then the **Settings** group (brief 36): a `p.nav-label` and a `ul` labelled by it, with "Network"
  (`network`), then "System" (`hard-drive`): two entries. The node's **Gateway** line (`waypoints`) is
  not here: it is the first item of the node's nested list, above the instances (brief 78), shown only
  on a node with a gateway: read once per session from `GET /api/gateway/enabled`, absent while that
  read is pending and when it says `installed: false`, present when it fails; a change shows at the
  next reload or sign-in (brief 62). It opens `#/settings/gateway` and is the current page there (the
  node link is not). An entry that depends on what the node has is left out of the DOM, never hidden
  in place. An entry about one node's service goes under that node, not in Settings (brief 78).
  Last, in a `ul` of its own with no label, **About** (`info` icon), one for the framework. The logs have
  no entry: each opens in a window of its own (brief 129). Each
  group label is text, not a link; nested labelled lists take the same indent and rule, one level
  deeper. Routes stay `#/instances/<id>` and `#/node` with one host. Signed out, or while the
  session is read, there is no nav and no Menu button, and `main` spans the whole `.layout` row
  from 960 px up (`.layout > main:only-child`; `fe/briefs/09-signin-only.md` S1a.4, S1a.12).
- The current page's nav link has `aria-current="page"`. On a page below a nav entry that has no
  link of its own (a model profile's page under Model profiles), that entry keeps the current-page style with
  `aria-current="true"`: it leads elsewhere, but the page belongs to it
  ([WAI-ARIA 1.2, `aria-current`](https://www.w3.org/TR/wai-aria-1.2/#aria-current)). Such a page
  also starts with a link back to its list, before the `h1` (`fe/briefs/02-models.md` 61).
- The current-page style (`fe/briefs/07-hearth-h5-shell.md` H5b.3): `--accent-soft` fill, `--accent`
  text, weight 600 (drawn with the 700 face, the only bold one shipped), no inset bar. The fill is
  decoration (1.09:1 light, 1.35:1 dark on `--page`); the non-colour cue is the weight
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color); bold is a cue in
  [G182](https://www.w3.org/WAI/WCAG22/Techniques/general/G182)). Under forced colours the
  current entry takes `Highlight` / `HighlightText` with
  `forced-color-adjust: none`, as the pressed theme switch does (H5c.6; the focus ring stays seen on
  it: H5c review, Chromium and Firefox). Text on the fill 6.04:1 light, 6.93:1 dark.
- On every route change: `document.title` becomes `<page> | Private AI Framework`
  ([2.4.2 Page Titled](https://www.w3.org/TR/WCAG22/#page-titled)), and focus moves to the page's
  `h1` (`tabindex="-1"`), so a screen reader announces the new page
  ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order)).
- Leaving a page with unsaved changes asks first (section 6, "Unsaved changes"), whether by a link,
  the browser's Back or Forward, or a hash typed in the address bar (the app puts the address back
  and asks: `fe/briefs/01-server.md` 38b); closing the tab triggers the browser's own
  `beforeunload` prompt.

## 3. Who is acting: sign-in

The user signs in with their OS account; the bff forwards the identity to `private-ai-manager`,
which applies its rules (user decision, 2026-11-14; `AGENTS.md` and `PLAN.md` step 10).

**Administrators only** (user, 2026-11-15): the web UI is run by administrators. An administrator is
a member of the OS group `pai` on the server machine (created empty by the packages, on Linux and
Windows; not `sudo`, `wheel` or Administrators). Sign-in succeeds only for a member; anyone else is
refused at sign-in with a message (`fe/briefs/01-server.md` 14b).
So there is one signed-in role, and no page has a read-only view for a lesser one.

| State | How the fe knows | Sees | Can do |
|---|---|---|---|
| Signed out | `GET /api/session` answers 401 | the sign-in page only, at every address; no nav, no Menu button, no Sign in in the header (the banner holds the home link and the theme switch) | sign in; the fe reads only the session (`fe/briefs/09-signin-only.md` S1a.1 to S1a.4) |
| Signed in (an administrator) | `GET /api/session` answers 200 `{"user"}` | every page, editable, with the save bar | start, stop, restart, save files, set start at boot |

- The fe does not read a role from the session. The manager still decides each request; a refusal
  that keeps the session is shown as `not-authorized` wherever it lands.
- **Removed from the group after signing in** (user, 2026-11-16): the bff ends the session and says
  so with 403 `session-not-administrator` (`fe/briefs/01-server.md` S1). Where an action or edits
  are at stake the page takes the session-ended state below with the message `session-revoked`; on
  a read the app signs out, the sign-in form showing that message.
- A signed-out user who opens any address sees the sign-in page in its place, the address kept, and
  lands on that page after signing in, with no history entry added; the notice "Sign in to see this
  page." shows only at an address other than `#/`, an empty hash and `#/sign-in`. Signed in,
  `#/sign-in` is an alias of `#/`, rewritten by `history.replaceState`
  (`fe/briefs/09-signin-only.md` S1a.7 to S1a.10).
- The session can end while a page is open. When a page's own **read** answers 401 (the
  Overview's version and instances reads, About's node read, the instance page's first list read and its
  server read, the model profile list and one profile), the app signs out: the sign-in page at the
  same address, the alert "Your session has ended. Sign in again to continue."
  (`signin-session-ended`, in the place of "Sign in to see this page."; the revoked alert wins over
  it), the focus on its `h1`; after a sign-in the page reads again (`fe/briefs/09-signin-only.md`
  S1b). On the instance page neither the polled list nor the boot read signs out (a sign-out there
  would drop unsaved Server edits with no question): the polls change nothing, the boot field shows
  `boot-load-failed`, and the next save or action shows its own 401 handling (below).
- When an **action or a save** answers 401, the page keeps what it shows and any unsaved edits,
  the header and nav stay as they were, and the page offers **Sign in** in a dialog; after it, the user retries. The same user keeps the page as it was, focus
  on the control whose request was refused. Another user makes the page read its data again for the
  new session; unsaved edits are dropped (they belong to the session that made them) and an alert
  says so.
- Sign out is beside the user name in the header; with unsaved changes it asks first.
- The sign-in form lets password managers and paste work: `autocomplete="username"` and
  `"current-password"`, no paste blocking, no puzzle
  ([3.3.8 Accessible Authentication (Minimum)](https://www.w3.org/TR/WCAG22/#accessible-authentication-minimum)).
- **Plain HTTP on the LAN** (user, 2026-11-17): signing in is never blocked, but when
  `window.isSecureContext` is `false` (neither HTTPS nor a loopback address) the sign-in form, on
  its page and in the dialog, shows a static Notice before the fields saying the password is sent
  unencrypted, described on the password field (`fe/briefs/03-insecure-sign-in.md`). The same test, and
  only it (never a list of host names), adds a Notice to the one other form that sends a secret back
  over the link: the gateway key's create (brief 61 GK.8).
- **The sign-in page** (H7, `fe/briefs/08-hearth-h7-signin.md`; the dialog has none of it): a
  decorative drawing (`div.signin-art`, `aria-hidden`, colours by class from `--art-*`, `--text`,
  `--accent`, `--success`) beside a `div.signin-panel` (`--bg`, the card's radius and shadow, a
  transparent 1px border that forced colours draw) holding the heading and the form. Two equal
  columns when `main` has room for two 18rem columns (960 px and up as built), stacked with the
  drawing first otherwise; the drawing is hidden below 480 px and in forced colours, where the
  panel takes the whole width. The pair (880 px at most, as every child of `main`) is centred in
  `main` (`margin-inline: auto`, brief 10 R1.7; a preference). Focus, reading order and Tab order are the form's: the drawing is
  absent from the accessibility tree ([1.1.1](https://www.w3.org/TR/WCAG22/#non-text-content)).

## 4. Layout and responsive rules

- **App shell**: a header (the mark and the product name as the home link, the Menu button when
  narrow, the theme button, then the user name and Sign out, or Sign in), a nav, and the main region.
  The theme button (`fe/src/ThemeSwitch.tsx`, `fe/briefs/07-hearth-h4-theme.md`): a secondary
  `button` with `aria-pressed` (true while the dark theme is in effect), named "Dark theme" in both
  states ([APG, Button](https://www.w3.org/WAI/ARIA/apg/patterns/button/)), Lucide's moon before the
  label. It shows in every session state. The choice is `localStorage` `pai-theme` (`light` or
  `dark`), mirrored by `data-theme` on `<html>` only while it is stored; a press back to the system's
  theme drops it, and the page follows the OS again (live, `matchMedia` change). Pressed look:
  `--accent-soft` fill, `--accent` text and border; under forced colours `Highlight` /
  `HighlightText`. The stored choice is applied in `main.tsx` before the first render: measured
  2026-11-18 on the stub, one frame of the empty page's background in the OS's theme may paint
  first (Chromium, about 6 ms; none seen in WebKit), and as long as the script takes to arrive on a
  slow link (300 ms delay: 300 ms in Chromium and Firefox): accepted (brief 07 H4, section 0).
  The mark (`fe/src/Mark.tsx`, `fe/briefs/07-hearth-h3-mark.md`): one `svg.mark`, 2rem, in
  `--accent`, `aria-hidden`, so the link's name stays "Private AI Framework"; the same path is the
  favicon, an inline SVG data URI whose fill follows the browser's scheme. Under forced colours an
  SVG keeps its author `color` (the UA's `svg { forced-color-adjust: preserve-parent-color }`,
  [CSS Color Adjustment 1, 3.2](https://www.w3.org/TR/css-color-adjust-1/#forced-color-adjust-prop)),
  so `.mark` needs `color: inherit` there to take the link's system colour (H3.10).
  Icons (`fe/src/Icon.tsx`, `fe/briefs/08-hearth-h8-icons.md`): one component, `Icon name=...`, the
  path data of `lucide-static` 1.74.0 (ISC) in an `svg.icon` with `stroke="currentColor"`,
  `aria-hidden`, `focusable="false"`, no size attribute; `.icon` is 1.25em square, `flex: none`, and
  sets no colour, so it takes its host's text colour in every state and the system colour under
  forced colours. Every icon is decorative, the first child of a host that holds the same words as
  text, at `--space-2` from them. In the shell: Menu (`menu`), the theme button (`moon`, kept at
  1.25rem by `.theme-switch svg`), Sign in (`log-in`), Sign out (`log-out`), the nav's Overview
  (`house`), Model profiles (`layers`), About (`info`, brief 13), the host's link
  (`computer`, brief 34) and every instance link (`box`, brief 20); on the Overview a Strata instance's tile starts its
  engine line with `mountain`, before the words "Strata instance" (brief 115). The icon
  hosts are `.menu-button` (a class: an id would outweigh the wide screen's hide rule) and
  `.session button` as `inline-flex`; a nav entry with an icon wraps its label whole under the icon
  rather than mid-word (`:has(> .icon)`, brief 08 H8a.5). Measured 2026-11-19: 21.3 px beside the
  17 px body text (the moon 20), centre 1.3 to 1.5 px above the text's x-height centre, the banner's
  height unchanged.
  In the pages (brief 08 H8b): Start, Stop, Restart (`play`, `square`, `rotate-cw`; `.run-actions
  button` as `inline-flex`, the icon greyed with the text of a switched-off verb), the model profile's
  back link (`chevron-left`, `inline-flex`), the Notices (`info` for "sign in to see this page",
  `triangle-alert` for the revoked session and the engine Notice, `lock-open` for the plain-HTTP
  one), every field error (`circle-alert`, inline, `vertical-align: -0.25em`, 17.5 px beside the
  small text) and the Model profiles filter: `search` in `--muted` (system colour under forced
  colours), absolutely placed `--space-3` inside the field's left edge with `pointer-events: none`,
  the field's left padding widened so the typed text starts 9 px past the icon at any text size. The
  filter icon is decorative (the field has its visible label), so 1.4.11 does not ask a contrast of
  it; it has 6.2:1 (light) and 7.5:1 (dark) on the field anyway. At 320 px the three verbs, now 99
  to 117 px wide, wrap to two rows (Start and Stop, then Restart): 88 px high, 40 before. Measured
  2026-11-19 in Chromium, Firefox and WebKit.
  The banner (`fe/briefs/07-hearth-h5-shell.md` H5a) sits on `--page` with no fill and no rule; Menu,
  the theme button and the session part are one plain `div.banner-tools` (no role) pushed to the end.
  Below 480 px the theme button is icon-only (40 by 40, name still "Dark theme") and "Signed in as
  ..." is visually hidden (still read); the Sign in link is a pill at least 32 px high (gone from slice
  S1: signed out the tools hold the theme button only). Measured
  2026-11-18, signed in: 72 px (one row) at 1280, 112 px (two rows) at 479 and 320 px.
  The nav (H5b) has no fill either and no rule on its right: at 960 px and up the column ends at
  x 248 and the main region's content starts 40 px further, the gap is the only divider. The
  column is 248 px since brief 26's IP6a review R1: the width that keeps "Instance profiles",
  the longest label, on one line beside its icon (the ux check's `nav-column` probe). There the
  nav has no right padding (08 H8a.10), so the pills end at x 248 and the current, bold "Model
  profiles" keeps its label beside its icon at 100 % text (34 px high, measured 2026-11-18 in
  the 224 px column R1 widened by 24 px); the 3 px focus ring with its 2 px offset reaches
  x 253, into `main`'s padding, and nothing clips it. Entries are
  pills (`--radius-pill`, at least 32 px high, measured 34; an instance's name is one line with an
  ellipsis, brief 37); group labels in `--fs-xs` `--muted` (5.65 / 7.52) and
  each labelled list indented beside a decorative 2 px `--line` rule; below 960 px the open menu ends
  with a 1 px `--line` rule.
  Landmarks: `header` (banner), `nav` with an accessible name, `main`. A "Skip to content" link is the
  first focusable element ([2.4.1 Bypass Blocks](https://www.w3.org/TR/WCAG22/#bypass-blocks)).
- **Wide (min-width 960px)**: nav as a fixed column of 248px on the left; main content max 880px wide.
- **Narrow (below 960px)**: the nav collapses behind a **Menu** button in the header
  (`aria-expanded`, `aria-controls`); the menu closes on a link, on Escape (focus back to the button).
- **Forms**: from 45em up (720 px at the default text size), the label in a column of 15.5rem (248 px;
  brief 17 U17e.9, brief 32 L1.4) and the control beside it; below, the label above the control. Hints
  and errors sit under the control. Both the query and the column follow the browser's text size, so a
  form at 200 % is the form at 100 % scaled, or stacked when it does not fit: `em` in a query is the
  initial font size ([Media Queries 4](https://www.w3.org/TR/mediaqueries-4/#units),
  [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)). A px column or query here breaks it. The query
  does not see the page's own text size (a user style sheet, a text-only zoom), so the label column
  is also at most 45 % of the field, `minmax(0, min(15.5rem, 45%))`, and the control keeps the rest:
  at 200 % page text on a 1280 px window the GPU list was 0 px wide without it (brief 69 FG.1, the
  `.field` and `.assets` grids alike; at 100 % every two-column field is at least 582 px, so the cap
  never acts there).
- Works at 320 CSS px wide and at 400% zoom with no horizontal scrolling, except the content of a
  code block and a data table, which scrolls inside its own box (Table, 5.2)
  ([1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow)); text resizable to 200%
  ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)), and the page still reflows at 320 px with
  200% text, as the Understanding page of Reflow asks
  ([Understanding 1.4.10](https://www.w3.org/WAI/WCAG22/Understanding/reflow.html)); nothing depends
  on orientation ([1.3.4](https://www.w3.org/TR/WCAG22/#orientation)). A word longer than its line
  breaks (`body { overflow-wrap: break-word }`, inherited); a flex item that holds text needs
  `anywhere`, since `break-word` leaves its minimum width at the longest word
  ([CSS Text 3](https://www.w3.org/TR/css-text-3/#overflow-wrap-property); brief 10 R1.1, R1.2).
- **Sticky save bar** (at the top since brief 22 22D2: read `top` for `bottom` below): the scroll container sets `scroll-padding-bottom` to the bar's rendered height
  plus `--space-3`, kept current as the bar grows (an alert and its button can triple it at phone
  width: 242 px measured at 375 px in the 1b review), so a focused field is never hidden behind it; a
  fixed guess does not do. The bar's own buttons cancel that padding with an equal negative
  `scroll-margin-bottom`, so focusing Discard or Save does not scroll the page (without it, measured
  in the H5c review: Chromium 430 px, WebKit 112 px on each focus; with it 0 in all three engines).
  Below a viewport height of 32rem (a phone in landscape, 400% zoom, or 200% text on a 1023 px high
  window: `rem` in a media query is the browser's text size) the bar is not sticky, both rules are 0,
  and the bar sits at the end of the form
  ([2.4.11 Focus Not Obscured (Minimum)](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum),
  [1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
- **Field grid**: from 45em up, everything of a field but its label sits in the control column: the
  control, the hint, the error, a list, its buttons, a status. One rule does it,
  `.field > :not(.field-label) { grid-column: 2 }` (brief 32 L1.5): no id and no class of its own per field.
- `<html lang="en">` ([3.1.1](https://www.w3.org/TR/WCAG22/#language-of-page)).

## 5. Visual system

### 5.1 Tokens

CSS custom properties on `:root`, the 16 dark values twice, identical (pinned by a test): under
`@media (prefers-color-scheme: dark) { :root:not([data-theme='light']) }` (the system's dark, no
script needed) and under `:root[data-theme='dark']` (a stored dark choice) with `color-scheme: dark`;
`:root[data-theme='light']` sets only `color-scheme: light`, so native controls and scrollbars follow
the theme in effect (brief 07 H4 section 1; measured 2026-11-18: every `:root` custom property
computes identical between a forced theme and the system's same theme, in the three engines). The palette is direction B "Hearth" (brief 04,
round 2; built by brief 06 H1a, 2026-11-18): warm paper behind everything, cards lifted off it. Every
foreground and background pair, both themes, with its measured ratio and floor, is the table of brief
`fe/briefs/06-hearth-h1-tokens.md` section 2, pinned by `HearthTokens.test.ts`; the floors are 4.5:1 for
text ([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum)) and 3:1 for control borders, focus
rings and state shapes ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)). No colour literal
outside the two token blocks, except `.dialog::backdrop` (custom properties do not reach `::backdrop`).
A text colour on a surface outside that table needs a new row first.

| Token | Light | Dark | Use | Lowest ratio light / dark (on the surfaces it is used on) |
|---|---|---|---|---|
| `--page` | `#f7f1e8` | `#1b1714` | behind everything (`body`) | |
| `--bg` | `#fffdf9` | `#231d19` | cards, save bar, dialog, secondary and inactive buttons | |
| `--surface` | `#f5efe6` | `#2b241f` | nav (until H5b), notices, fill of a disabled control | |
| `--field` | `#fffdf9` | `#1b1714` | fill of an enabled input, select and unchecked checkbox | |
| `--line` | `#e6dccf` | `#3a3029` | decorative dividers only (table rows): carries no meaning | none (no floor) |
| `--accent-soft` | `#f1e4f6` | `#3a2a44` | About open; later the current nav entry and the Running badge | |
| `--text` | `#2a211c` | `#f1e9df` | body text, headings | 13.78 / 12.70 |
| `--muted` | `#6b5d52` | `#b5a698` | hints, secondary text, values of disabled controls, placeholder | 5.55 / 6.45 |
| `--control` | `#8c7d70` | `#8a7c6f` | control borders (dashed on a disabled control), dividers that carry meaning | 3.48 / 3.78 |
| `--accent` | `#7b3a8f` | `#dcaaf0` | links, primary button, focus ring, selected nav, checked box | 6.04 / 6.93 |
| `--on-accent` | `#ffffff` | `#1b1714` | text and tick on `--accent` | 7.38 / 9.37 |
| `--danger` | `#b3261e` | `#ff9a8a` | errors, Failed | 5.72 / 7.45 |
| `--success` | `#2f6f3e` | `#7ccf8e` | Running, Saved | 5.30 / 8.13 (4.96 light on `--accent-soft`, unused until H6) |
| `--warning` | `#8a5300` | `#e8b45a` | Starting, Stopping, "restart to apply" | 5.54 / 8.08 |

Shape tokens: `--control-h` 40px (buttons and fields, a `min-height`), `--border-w` 1.5px (control
borders; at a device pixel ratio of 1 the browsers draw it 1 px, since border widths snap down to
whole device pixels: [CSS Values 4](https://www.w3.org/TR/css-values-4/#lengths)), `--ring-w` 3px,
`--hatch` (the disabled stripes), `--radius-check` (checkbox), `--radius-pill` (primary, secondary,
About buttons, switch track), all in use since H2a; `--radius-card` 16px and `--shadow` (redeclared
in dark as a 1 px `--line` outline) on the card, the table box (`.table-scroll` from brief 10), the save bar (top corners only) and
the dialog since H2b, and on the sign-in page's panel since H7; the drawing's own colours
`--art-1` (`#ead9f0` / `#3a2a44`), `--art-2` (`#f3e3cf` / `#3b2f24`, its box) and `--art-3`
(`#ffffff` / `#2b241f`, the door), decoration only, in no contrast pair (H7); declared for later slices: `--space-7` 64px (brief 06 section 1). The lift is
decorative (cards carry no meaning): in light the card is told from the page by the shadow and the
fill (`--bg` on `--page` 1.11:1), in dark by the outline (1.39:1 on `--page`) and the fill (1.07:1),
measured in the H2b review; no floor applies. The card and the table box carry a transparent 1 px
border, the edge that shows in forced colours, where a shadow computes to none. In light `--bg` and `--field` are the same
colour; in dark an enabled field is darker than its card.

- **Type**: Atkinson Hyperlegible Next (400 and 700) for text, Atkinson Hyperlegible Mono (400) for
  paths, flags and values: six WOFF2 files (latin and latin-ext) from `@fontsource` 5.3.0, bundled in
  `fe/dist/assets/`, never fetched from another origin, `font-display: swap`; each stack goes on to a
  metric fallback face (Arial or Liberation Sans, Courier New or Liberation Mono, with `size-adjust`
  and ascent/descent overrides: brief 06 section 9) and then the system stacks of before. A page
  fetches only the latin files it uses (a latin-ext file only for a letter outside latin); a weight
  of 600 renders with the 700 face; there is no italic face and the UI sets no italic; arrows
  (U+2190, U+2192) are not in the fonts and would fall back. Every `font-size` is a token: `--fs-xs` 0.8125rem,
  `--fs-sm` 0.875rem (hints, notes, full-value line, About, field error, nav label), `--fs-md`
  0.9375rem, `--fs-body` 1.0625rem (17 px), `--fs-lg` 1.125rem (h3), `--fs-h2` 1.375rem, `--fs-h1`
  2rem (line height 1.2); body line height `--lh` 1.55. Bold is 600.
- **Spacing**: 4, 8, 12, 16, 24, 40, 64 px (`--space-1` to `--space-7`). Radius `--radius` 10px
  (fields, notices, alerts; cards, tables, the save bar and the dialog use `--radius-card`); buttons are pills. Focus ring: 3px
  (`--ring-w`) solid `--accent`, offset 2px, on `:focus-visible`
  ([2.4.7 Focus Visible](https://www.w3.org/TR/WCAG22/#focus-visible)); measured at least 6.04:1
  light and 6.93:1 dark against every colour beside it (the About toggle open, on `--accent-soft`;
  H1a review; with the 3 px ring 6.58:1 light and 8.76:1 dark at the lowest, nothing clips it, H2a
  review).
- **Targets**: every button, checkbox and link at least 24 by 24 CSS px, including its padding
  ([2.5.8 Target Size (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum)). Buttons and
  fields are at least 40 px high (`--control-h`), the jump list's buttons 32 px, About 24 px, a Chip
  grows from its Remove button of 24 px, the chips' + and the pill's Add and Cancel 32 px; the
  checkbox and the radio are 24 px (1.5rem: briefs 108 and 120), so each meets the 24 px size itself; the switch track 44 by 24 px.
- **Motion**: opacity fades only, 150 ms `ease-out`, all declared inside one `@media (prefers-reduced-motion: no-preference)` block: a skeleton appearing, the expanded chip pill, a hint tip (brief 17 U17g). Nothing moves or scales; nothing loops.
  **One exception** (brief 132 LT4c): the traffic window, where the movement is the fact shown. Its waves
  and the ring of a working row move only while something is served and its **Animation** Switch is On: Off at arrival under
  `prefers-reduced-motion: reduce`, following the system when that changes, and the user may turn it On all the same, so the
  ring's `animation` stands outside the media block, under `[data-motion="on"]`
  ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)). Off, the waves stand still with their arrowheads: nothing is said by
  movement alone. Idle, hidden or with Live updates Off it asks for no frame. A new movement needs the same case made for it, not this one.

### 5.2 Components

Each is one React component, reused by every page.

- **All, some or none** (brief 27, R5): a list key whose absence means "every one" and which also
  has a "none" word (`[Server] Devices`) is a `fieldset` of three radios (every, only these, none),
  the check list of the listed items shown under the middle radio only while it is checked; a saved
  item the list does not show stays as a checked row that says so; a saved order is kept while the
  set is unchanged. The radios stack one per line, the check list indented inside the middle one's
  item; one `role="status"` line above the radios, always rendered and named in the fieldset's
  `aria-describedby`, carries the list read's state (loading, failed, empty, "As of"). With nothing
  checked, the error marks every checkbox (`aria-invalid`, `aria-describedby`), never the fieldset.
- **Card**: a `section` with an `h3` heading (the GUI's `SectionCard`); optional intro paragraph in
  `--muted`. **One card set, two pages** (IP5, IP6): the model profile page and the instance
  profile's model entry page draw the same cards in the same order, each card keeping only the
  fields and notes of its page's key list (`MODEL_PROFILE_STAY_KEYS` or `PLACEMENT_KEYS`); a card
  left with no field is not drawn. The entry page alone also draws a first card, **Common** (brief 86), whose rows are taken out of the other cards, never repeated. A note between fields (the GUI's muted text) is drawn as the intro, at its place. A
  named group inside a card is one `div.subgroup` holding its `h4` and then its fields; when fields
  in two groups share a label, the fields sit in a `<div role="group">` named by the `h4`
  (`aria-labelledby`), the `h4` and that div the subgroup's only two children
  (`fe/briefs/02e-model-profile-cards.md` 90, 90a). A subgroup has `--space-5` above it, more than the
  24 px between two fields, so a group heading sits with the fields under it; a subgroup right
  after the card's `h3` has none (the `h3`'s bottom margin parts them).
  A subgroup that acts only while it is switched on carries its switch itself, as its first field,
  never as a note pointing to another card: the Speculative card's n-gram groups each open with an
  `In use` checkbox (`draft with <type>`), which enables the group's fields at once, before Save
  (brief 42 NG). Its fields keep their values while it is off.
  - **Collapsed card** (the model profile page's Assets, 08 H11a): a card whose rows are reference,
    not settings, may close behind a disclosure in its own heading: the `h3` (`tabindex="-1"`, the
    jump target) holds only a `button` (`aria-expanded`, `aria-controls` the body) with the card's
    title and a `chevron-down` at the far end, turned 180 degrees when open, no transition; the
    button has no border or fill, the heading's font, full width, at least 32 px high. The intro
    stays outside the body, so the closed card still says why it reads only; the body is `hidden`
    when closed (out of the tab order and the accessibility tree) and holds nothing focusable,
    except the Assets card's file pickers (brief 22, 22E; files only since brief 49), which a page
    check or refusal on `model` opens the card for, as a jump does.
    Closed on every arrival, no storage; Save and Discard leave it as it is; a jump to it opens it
    in the same commit as the list's close. **Since brief 23 (K1, K2), every card of the three long
    forms** (the model profile page's 8, the instance profile entry page's 8 and the server profile
    page's 5) uses this pattern, with the chevron right after the title and the card's About after
    the toggle inside the `h3` (brief 23 K.1, K.2, revised 2026-11-29): open by
    default (Assets closed), the closed card ids remembered per page kind in
    `localStorage['pai-cards:<page>']` (try/catch, defaults when empty or blocked), the intro inside
    the body except for Assets, and the card opened in a `flushSync` before any focus moves into it
    (jump, client check, refusal). Other pages do not collapse (brief 23 decision 1), but the traffic
    window's tree (Traffic tree, below): its folded paths are in `localStorage['pai-cards:traffic']`, by the
    endpoint as the gateway names it. An entry the page does not know at the moment is kept, not dropped as
    the cards do: a path that goes and comes back is as it was left.
  - **Expand all / Collapse all** (brief 23 K.7): before the first card, a `div[role="group"]` named
    "Cards" holding two secondary buttons, always active, that open or close every card of the
    page; the focus stays on the pressed button and a visually hidden polite status says the
    outcome; the row wraps at 320 px. Read as "Assets, heading level 3", "Assets, button,
    collapsed" ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)). Under forced colours it
    reads as a control by its text and chevron, no border.
  - **Summary line** (08 H11a.1): right under the model profile page's `h1`, a plain `p` in `--muted`
    saying the engine and the model file (the last non-empty segment of the path, split on `/` and
    `\`), or "no model file"; wrapping anywhere, so the closed Assets card still names the file.
- **Read-only form**: a form shown before its slice can save (the model profile page's plain cards, 2e):
  the real controls, each with the native `disabled` attribute, under one Notice saying why, so the
  saving slice only enables them (2h does, card by card). Not `readonly` (text inputs only in HTML) and not `aria-disabled`
  (dozens of inert tab stops). The About toggles stay operable.
  - **Full-value line**: a disabled input or select cuts off a long value and cannot be scrolled,
    so a value longer than its control shows (more than 8 characters in a number input, more than
    20 in a text input or a select) is repeated in full under the control: `--muted`, monospace,
    0.875rem, wrapping anywhere, `aria-hidden="true"` (the control already exposes the value) and
    no tab stop. A count of characters, not a measure of the box, so it is the same at every width
    and testable without layout **(preference)**. Brief 02e, criteria 118 to 121. Only under a
    **disabled** control: an enabled input scrolls and an enabled select opens (02h, 134).
  - **A boolean shows what the engine will do**: a llama-server flag is off only for `off`,
    `disabled`, `false`, `0` and on for any other value, `""` included; a value other than `true`
    or `false` adds a "Written as ..." line (not `aria-hidden`, named by the control's
    `aria-describedby`) so the file's spelling stays visible; a value shown as a select's extra
    option gets no such line, only the full-value line when it is long. Values are trimmed of
    spaces and tabs only, as llama-server's INI grammar does. Each key's reading (flag, truthy
    only, valued) is in brief 02e, criteria 122 to 126. In an editable form the line shows only
    while the field is unchanged (02h, 134).
- **Units** (MiB) sit after the input, never in the label, even where the GUI's label has them. The
  unit has an id and is the first id of the input's `aria-describedby`, so it is read with the
  input ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships); 02h, 159).
- **Changed field and partial save** (a file the user may have hand-edited, the model profiles): a field
  is changed when its control's state differs from the state it loaded in, so changing it back
  makes it unchanged; only changed fields are sent, each in the configurator's spelling, and the
  bff edits those lines in place, so an untouched value keeps its spelling, its comments and its
  neighbours (02h, D-a, 132, 133). The Server page sends its whole document instead, as the GUI
  renders that file whole.
- **Reason line**: a group or card disabled by a rule whose switch is not next to it (a value set in
  another card) shows one `--muted` paragraph saying what it needs, right after its heading, only
  while disabled; a plain paragraph in reading order, not a live region and not in any
  `aria-describedby` (02h, 176 to 181, 192). A dependent field whose switch sits just above it needs
  none (Snapshot folder, Vision GPU).
- **Section jump list**: on a form taller than a few screens (the model profile page), a `<nav>` after the
  form's `h2` holds one button per card; a button moves focus to the card's `h3` (`tabindex="-1"`)
  and scrolls it into view. Buttons, not `#fragment` links, which the hash router would read as a
  route (02h, 196). Drawn as an index, not a toolbar (08 H9a): the buttons carry no class; the `ul`
  is a block column with a decorative 2px `--line` rule at its left; each entry is full width, at
  least 32 px high, no border or fill, `--accent` text (6.58:1 light, 9.37:1 dark) underlined 1px at
  3px offset, no hover change, a long title wrapping inside it; `LinkText` under forced colours. The
  underline and the place in a named `nav` list are what tell an entry from body text, not the
  colour alone ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)). From 80em (1280 px at the default text size) it is a rail
  (08 H9b): the section becomes a grid, the content in a first column, the list in a 15rem second
  column, sticky 16 px from the top, at most the viewport's height minus 32 px and scrolling inside
  beyond that, with 8 px padding at each side so the scroll box does not cut the focus ring. It
  stays first in the DOM, so Tab still reaches it before the cards. The save bar, a grid item of
  the first column, still sticks to the viewport's bottom in the three engines. The nav is named by
  a visible `p` "On this page" (`aria-labelledby`; 08 H10). Below 80em that label is hidden and
  the list sits behind a `.secondary` disclosure with the same words and a `chevron-down` after
  them (turned 180 degrees when open, no transition), closed on every arrival; the closed list is
  `display: none` through a `collapsed` class, never `hidden`, so the rail from 80em shows it
  whatever the state. A jump closes the list first, then focuses and scrolls to the heading, or the
  vanishing list pulls the heading out of view. No Escape: a disclosure needs none.
- **Field**: one setting.
  - One control and no text of its own: a `<label>` with the field's label, the control, then the
    hint and the error.
  - Several controls, or a checkbox with its own text: a `<fieldset>` whose `<legend>` is the field's
    label; the main text input is also named by the legend (`aria-labelledby`). So a test finds
    `getByRole('group', { name: 'Port' })` and inside it the checkbox `default`. The `legend` is
    `display: contents` and holds one `span.field-label` (the words, then About), which is the grid
    item in every engine (WebKit does not float a legend). The fieldset's `aria-labelledby` names the
    words alone: the id is on that span, or on a span of the words inside it when About is there too
    (brief 32 L1.1 to L1.3).
  - **Default box** (the GUI's `DefaultLineEdit`): a checkbox `default` (or `auto` for thread counts,
    `No key` for the API key, `Dynamic` for an instance's port, brief 66: ticked, the port the
    manager drew) before the input. Ticked: the input is disabled and shows the default
    value the API gave; unticked: the input is editable and shows again the text it held before it
    was ticked (the default shown, for a field loaded on default), so ticking by mistake loses
    nothing **(preference)**. The key is then written; ticked, it is left unset.
    The label may carry the default, `default (15 min)` (a count without its unit, `default (16)`), so it stays in sight while the field holds something
    else; ticking then shows that default, never the figure in use, and a line worked out from the field counts it
    (brief 133; every figure of Settings > Gateway, the older limits and keepalive included).
    Over a boolean (Settings > Gateway's Keepalive, brief 77) the box sits before a checkbox with
    its own text ("On"); ticked, that checkbox is disabled and shows the state in use.
    Over a select (brief 108) the box sits before the select; ticked, the select is disabled and
    shows the default the row knows (Strata's `kv`: fp16, llama.cpp's cache types: f16), else an
    empty option whose text is the default in words, its other options kept so its width holds;
    unticked, the option held before, else the known default, else the first option.
    Ticked, the row shows its default, never sent: a number in the disabled input, as llama.cpp or the
    engine writes it; else short words as muted body text in the control's place
    (`span.default-words`, `flex: 1 1 auto`, beside the box when they fit, under it when not), which
    wrap, named to the box by `aria-describedby`; blank only where no source states a default
    (brief 108 DB108d.3, DB108d.4, DB108e.4b: words inside a disabled input were cut at 320 px, an
    input cannot wrap). Unticked, the input comes back empty, focus on the box. Every checkbox, the Default box included, is itself at least 24 x 24 px (brief 108
    DB108b.7, [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)): a 20 px box failed
    beside the sticky Save bar.
    Every field whose key can be left out so that the engine uses a value of its own
    has the box, and its hint says that value ("default = ...", from a source, or that it is not
    documented). No box where the unset state is an option naming the behaviour that the save
    already turns into the key's removal (`split-mode` "layer", "off" of an off/on row, "(auto /
    same as model)"), nor on a text whose absence means none (a file, a message).
  - **Hint** (the GUI's hint tooltip): hidden behind a toggle button after the label, visible text
    "About", accessible name "About `<label>`" (the label in a visually hidden span), `aria-expanded`,
    `aria-controls` the hint. It stays in the label row on every field, so in the Tab order it comes
    before the field's controls; no field moves it after them (a toggle in the control column is
    stretched to the column's width and opens its hint away from itself: brief 51 review,
    2026-12-09). Each `\n` of the hint text starts a new paragraph. A tooltip is not used:
    it fails on touch and needs 1.4.13's rules **(preference)**.
    The hint belongs to the field it explains, never to a section's title above several fields (user,
    2026-12-23, brief 127 GW10.27).
  - **Error**: a paragraph under the control in `--danger`, starting with an error icon that has no
    text of its own (`Icon circle-alert`, brief 08 H8b.6; a long message wraps under it, inline); the control gets `aria-invalid="true"` and `aria-describedby` the error
    ([3.3.1 Error Identification](https://www.w3.org/TR/WCAG22/#error-identification),
    [3.3.3 Error Suggestion](https://www.w3.org/TR/WCAG22/#error-suggestion)). Focus on an error
    goes to the control. **The marks (`aria-invalid`, the error id in `aria-describedby`) go on the
    control of the field that takes the focus, one control only**, on every page (Server, model
    profile, Settings; ruling of 2026-12-11, amending briefs 01 34b and 02h 144 and 161, confirming
    55 NS4c.7 and 65 NS6c.5):
    - Default box ticked and enabled: the input is disabled, so the **box** takes the focus and
      carries the marks (its danger ring, `input[type='checkbox'][aria-invalid]`); the disabled input
      carries none. The box's checked state is the value refused (unset: the default), as a checked
      row is in a Checkbox list. Focused, a screen reader reads the field's group name, then
      the box's name, role, checked, its invalid state and the error text from the description
      (the exact words vary by reader; not measured here), so the refusal is heard where the user lands
      and again on every return to the box; with the marks on the disabled input it is heard only
      once, in the alert, and nothing at the focus says the field is wrong.
    - No control of the field can take the focus (its default box disabled too, as on a card not
      enabled, or a field with no box disabled by a switch elsewhere): the marks stay on the field's
      main input, still exposed while disabled, and focus goes to the switch that enables the field,
      else stays where it was (the alert names the field, brief 02h 198a). The switch is another
      field's control and is never marked.
    ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification): the item in error is identified;
    [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value): its invalid state is exposed on the
    control the user operates; `aria-invalid` is allowed on a checkbox:
    [WAI-ARIA 1.2](https://www.w3.org/TR/wai-aria-1.2/#aria-invalid);
    [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order))
  - **Disabled controls stay readable**: a disabled control still shows a value, so its value is
    drawn in `--muted`, a checkbox included (its check mark in `--muted`, not the browser's faint
    disabled grey). WCAG exempts inactive controls from
    [1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum) and
    [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast); holding the value to 4.5:1 anyway is a
    **(preference)**, since the read-only cards exist to be read: `--muted` on `--surface` is 5.55:1
    light, 6.45:1 dark.
    **One exception: a group whose own switch sits at its head hides its fields while the switch is
    off** (user, 2026-12-06, brief 43: the Speculative decoding card's n-gram groups, about 2000 px
    tall at 320 px with every unticked group drawn disabled). The fields sit in one wrapper with the
    native `hidden` attribute (kept in the DOM); the switch, a native checkbox, carries
    `aria-expanded` and `aria-controls` the wrapper. Hiding changes no value: the hidden fields keep
    their values, are saved as they are and count in the card's changed count. Ticking shows them
    again and moves no focus. A check or refusal on a hidden field shows the group while the error
    stands, focuses the switch and names the field's error in the switch's `aria-describedby`. The
    switch sits in the group's heading: a native checkbox inside a `label` in the `h4`, before the
    group's name, its accessible name that name alone, with no separate "In use" row; an About of the
    group goes after the `h4` on the same line, outside it (brief 74, NP.1 to NP.3). A group
    whose switch is focused for a refused field shows, under the heading line, a `p.field-error`
    saying a setting below was refused and what to do, named in the switch's description before the
    field's error, while the switch is off and the error stands: a script focus after a mouse click
    draws no ring, so the line is what tells a sighted user why the group opened (brief 74, NP.7). A group
    whose switch is elsewhere (the Draft model group, enabled from Assets) keeps the rule above: its
    disabled fields and its off note are what tell the user where to go.
    The same holds for a field that applies only under some values of the select just above it
    (brief 47: the Bootstrap interface under AllReduce `default` and `nccl`): hidden under the others, value kept and
    saved, shown with no focus move; the select's hint says the field appears (3.2.2), and a check or
    refusal on it while hidden shows it and focuses its own input. Once shown so, it stays shown until
    the select changes or a save succeeds, never on a keystroke: hiding it as the error clears would
    take the input from under the typing user (brief 47 review: one key dropped the focus to `body`).
  - **Disabled looks different from enabled** (2026-11-17, 02h 163a to 163g): every control with the
    native `disabled` attribute (`input`, `select`, `textarea`, a checkbox or switch, a button) is
    drawn **flat**: background `--surface` (slightly darker than the `--bg` card, so it reads as
    part of the card's ground, not a box to type into), border **dashed** `--border-w` `--control`
    (the box stays visible, at 3.48:1 light, 3.78:1 dark on `--surface`), text and check mark `--muted`,
    `cursor: not-allowed`, never `opacity`. A disabled field or button also carries the **hatch**
    (`repeating-linear-gradient(135deg, transparent 0 6px, var(--hatch) 6px 8px)` over `--surface`;
    not on a checkbox or switch, too small to show it): on the darker stripe, as rendered, `--muted`
    text is 4.85:1 light, 5.5:1 dark and the dashed border 3.04:1 light, 3.22:1 dark (H2a review).
    Forced colours drop the gradient; the dashed border stays the cue. An enabled control keeps its
    solid `--control` border on `--field`. The cue is the border's style, not a colour (`--surface` on `--bg` is only 1.13:1
    light, 1.09:1 dark), so it
    holds without colour ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)) and under forced
    colours, which replace border colours but not `border-style`
    ([CSS Color Adjustment 1, properties affected](https://www.w3.org/TR/css-color-adjust-1/#forced-colors-properties)).
    A disabled checkbox's own text (`.check`) is `--muted` too. A ticked default box is enabled, so
    it keeps its filled `--accent` look and its tick, and the input it disables turns flat and
    dashed beside it. A checkbox inactive by `aria-disabled` (a write in flight) shares the drawing
    but keeps `cursor: default` and its label colour: it turns back by itself in a moment. A checkbox another
    setting locks (Takes turns with while Start on request is off, brief 127 GW10.32) is `aria-disabled` too, so
    it stays a Tab stop, and one `field-hint` line above the boxes, in each locked box's `aria-describedby`, names
    the setting to turn on; a box already saved stays active, so what is set can always be cleared. A field's
    own label (outside a checkbox) stays `--text`: it names the setting, the control
    carries the state (user, 2026-11-17). One set of rules in `index.css`, shared by the model profile page and the Server page.
  - **Unit** ("MiB" after a text input): always on its input's line. The input has a `4rem` basis and
    grows, a number to `10ch` at most (brief 32 L3.2): a wrapping row breaks by the basis.
  - **Range beside a number field** (a count with a known maximum: GPU layers, MoE CPU layers,
    brief 19): a native `<input type="range">` after the text input, in the same wrapping control row
    (`flex: 1 1 12rem; min-width: 0`), at least 24 px high, `accent-color: var(--accent)`, no custom
    track. The text stays the value (it may hold a word or a number beyond the slider); the slider shows
    the text read and clamped, keeps its place on a text it cannot read, and writes its value as the
    text when moved. Named by the field's legend, `aria-valuetext` "N of MAX"; disabled with the
    default box ticked; shown only while the maximum is known **(preference: the number stays the
    primary control, the slider the overview)**
    ([APG Slider](https://www.w3.org/WAI/ARIA/apg/patterns/slider/), [2.5.7](https://www.w3.org/TR/WCAG22/#dragging-movements)).
    A range with its ends shown (`ends: true`; brief 109 SG109.7, SG109.11) keeps min, track and max
    in one item of the wrapping row, `span.range-track` (`display: flex; align-items: center; gap:
    var(--space-2); flex: 1 1 12rem; min-width: 0`, the input `flex: 1 1 auto; min-width: 0`), so the
    row breaks before or after the whole track, never inside it, and the ends stay at the track's ends at
    every width ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). A value printed beside a range is
    joined to its label as one item before the track (a wrapper span holding the `label` and the value's own span, no punctuation added: "First layer on card 0  26"), never after the
    max, where "47 26" reads as one pair. Several ranges in one field take one line each (a block per
    range). Measured at 320 px: before this, min, track, max and value fell on three lines
    (`build/ux-review/sg2/`, 2026-12-18).
  - **Dependent field** (enabled only when another is on, e.g. Snapshot folder under Save on
    shutdown): disabled, value kept and written, as in the GUI.
  - **Field the engine variant does not take** (a Strata shape's program, brief 109s SH2c): empty, it
    is not drawn, and a muted line under the choice that decides it (and under the page's intro where
    that choice lives elsewhere) says fewer settings are shown; holding a value, it stays visible and
    enabled, marked by a notice under its control (in its `aria-describedby`), its card opened; the
    page refuses Save until it is cleared, the field error replacing the notice. A select's value the
    variant does not take is a last extra option, marked the same way. The page never clears a value
    on its own.
- **Text input**: `type="text"`, numbers with `inputmode="numeric"` (no `type="number"`: it accepts
  `1e3` and changes on the wheel **(preference)**), except a number that can be negative, which gets
  no `inputmode`: a phone's numeric keyboard may have no minus key
  ([MDN, `inputmode`](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Global_attributes/inputmode)). Paths and URLs in monospace.
- **Secret input**: `type="password"`, `autocomplete="off"`, plus a **Show** toggle button
  (`aria-pressed`), disabled while there is nothing to reveal (No key ticked). A document that
  withholds the secret (`withheld` in the reply) is not shown as a form: the read fails, since a save
  would erase the secret (brief 01, 27d; the "withheld" view for a non-administrator was removed on
  2026-11-15). Never a mask string standing in for a value the page does not have (a mask would read
  as the secret's length).
- **Select**: a native `<select>`. No option reads `default`: an unset key is the Default box
  (brief 108). A value from a file that the select does not list is shown as
  one extra, last option whose value and text are the value as written, selected, never silently
  read as the default (as the "(not available)" engine of section 2.2). In the instance profile's
  add form the listed options say so in their text: the name plus one space plus
  `t('instance-profile-models-add-listed')` ("(listed)"), the value still the id, only the listed
  options suffixed and all still selectable, so a dead-end add is visible before it is pressed
  (brief 84). The create form's picker gains no suffix.
- **Switch**: an on/off state written at once and named by a thing rather than a sentence (a
  model profile's row): a native `<input type="checkbox" role="switch">`, state in `checked`, never
  `aria-checked`, made inactive exactly as a checkbox and drawn with the checkbox's fills as a 44 by
  24 px pill track with a round knob: `--control` knob on the left when off, `--on-accent` knob on
  the right of an `--accent` track when on, `--muted` knob on the dashed `--surface` track when
  inactive; the knob jumps, no transition. Under forced colours the knob is `CanvasText` (`GrayText`
  inactive) with `forced-color-adjust: none`, on and off alike, so it never takes the track's colour.
  A visible label stands before the Switch and the word (On / Off) right after it, as the Switch's
  state (brief 131; a checkbox's label stays after its box). The word also carries the state
  ([APG Switch](https://www.w3.org/WAI/ARIA/apg/patterns/switch/),
  [ARIA in HTML](https://www.w3.org/TR/html-aria/)). A setting phrased as a statement ("start
  llama-server when the system starts") stays a checkbox. So does an on/off that a Save writes
  with other fields (Settings > Gateway's Keepalive "On", brief 77), even on a page that has a
  Switch: a Switch writes at once, and one that waited for Save would look the same and act
  otherwise **(preference)**.
  A Switch may also sit in a table row or a field of a page that has a Save bar when it is the thing's own
  on/off with its own write (brief 96, a configuration's Enabled): named `Serve <name>`, its On/Off word beside
  it, outside the bar's "n changed" and Discard, the row's text `--muted` while off, with the restart offer
  after its status line.
  A Switch that is the page's subject (Settings > Gateway, brief 58) sits first under the intro,
  named by the page's `h1` (`aria-labelledby`), its word `aria-hidden` (the role already says on or
  off) and the state text beside it in its `aria-describedby`; the Switch and its word are one flex
  item so they never wrap apart. Its write follows Action feedback: the Switch shows the asked state
  at once, is `aria-disabled` until the state settles or a minute passes (the handler cancels the
  checkbox's own toggle meanwhile), and a refusal puts back the last read state with the focus on
  it. Writing at once is a change of state, not of context
  ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)).
- **Checkbox list**: a `<fieldset>` of native checkboxes (Bind to). Its error sits inside the
  fieldset after the last row; the checked rows (the value) get `aria-invalid` and `aria-describedby`
  the error, and focus goes to the first checked row.
  - **GPU list** (the model profile page's GPU distribution, brief 14): a Checkbox list of the host's
    GPUs whose rows are `li` of a `ul role="list"`; the label holds the checkbox and one inline span
    with the id (monospace, weight 600), the product name and any suffix, wrapping as one sentence
    after the box, the box on its first line (brief 67 DC); a `--muted` memory line describes the
    checkbox and starts under the label's words, not under the box (brief 69 DV.7); whenever a row
    shows memory, the as-of line of the node's probe dates it (brief 69 DV.2). Every row
    (`ul.check-list.gpu-rows`, brief 32 L3) has the same lines from the same left edge: the name; the
    memory, with the Blocks or Weight group after it; the slider; its range and share; the Move
    buttons. Rows are `--space-4` apart, Auto and Even `--space-3` under the last. A checked row
    carries its own controls: a weight text field (`inputmode="decimal"`,
    about 6 characters) with its share as plain text ("Share: 75%", described by, not live), and
    **reorder buttons**. Checked rows come first, in their saved order; checking appends a row to
    them, and focus stays on the control the user used through any move (rows keyed by id).
    **Blocks** (brief 19): under split mode layer with the model file read and two or more rows
    checked, an explicit vector shows each row's count instead of its weight: a visible "Blocks"
    label and a short number field (applied on Enter or blur), a native range slider `0..places`
    (applied as it moves, a pointer drag counted from where it started), then the range text and the
    share; the slider's `aria-valuetext` says the count, the places and the range ("29 of 34: blocks
    0-28"). The editor's kind never changes under the focus: it follows only controls elsewhere (split
    mode, checkboxes, Auto, Even, GPU layers) and the facts read, never the typing in it; Auto shows
    no editor and a line pointing to Even.
    On the instance profile's model entry (brief 67 DV2) the rows are the server profile's `Devices`,
    which is also the default: with no row checked a line at body colour, first after the legend,
    names what the model gets (the server profile's GPUs by id, an id the probe lacks marked
    "(not detected)", every GPU when it names none, the CPU when it says none); under a CPU-only
    server profile the list holds only the ids the entry already names, so they can be unchecked, and
    their rows carry no outside words (every row is outside; the Notice or default line says it once,
    brief 69 DV.4). Under a set, an id outside it reads "(not among the server profile's GPUs)" on its
    row, checked or not; while
    a checked one is outside, a Notice first in the fieldset says what runs (the render drops the
    whole pin) and that unchecking it makes the list match, claiming no refusal, and no row shows a
    split editor, share or Move, since none of them describes what runs. During a device refusal the
    field error replaces the Notice (one message per problem). The default line and the Notice join
    the fieldset's `aria-describedby`; neither is live (brief 67 Part C).
  - **Reorder buttons** (wherever order is a value: the GPU list): Move up and Move down, secondary
    buttons in each orderable row, the two in one `.check-list-actions` line at its end, shown only with two or more such rows; the accessible name is
    the visible text plus the row's name in a visually hidden span ("Move up ROCm0",
    [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)); the ends are `aria-disabled`, not
    removed, so focus never drops; the result is said by one visually hidden `role="status"`
    region ("ROCm0: position 1 of 2"). Never a drag handle alone
    ([2.5.7](https://www.w3.org/TR/WCAG22/#dragging-movements)) **(preference: buttons only)**.
- **Rule list** (an ordered list of small records edited in place: the model profile page's Tensor
  placement, brief 21): a `fieldset` Field whose content after the legend sits in one wrapper `div`
  (one grid cell from 45em) and whose legend holds the `span.field-label` of every Field, so
  it reads like the Fields beside it. The cell holds a `ul role="list"` of `li`, each one `fieldset`
  named by a visible numbered legend ("Rule 2"). A row's controls are a wrapping flex row aligned
  at the bottom (`align-items: flex-end`). Each item puts its label **above** its control, never
  beside it, so every control of a line starts at the same height whatever its label's length; the
  remove icon button (below) is the row's last item, on the controls' line. A long control (a regex)
  and the errors take a full line. At 320 px and at 200 % text the items wrap one per line, each
  control full width. Rows are keyed by an id the page gives them, never by index. The add icon
  button sits **under** the list, at its start, and appends a row and focuses that row's first
  control. Remove moves focus to the next row, else the previous, else the add button. There is no
  Confirm: Discard puts a removed row back. Named choices are the editor; the raw value stays
  editable in a text Field applied on Enter or blur **(preference: no reorder buttons while the raw
  text can reorder)**.
- **Icon buttons of a list** (user, 2026-11-23: "an x is enough... a + in the row below"): every
  list that adds and removes items in place (the instance tags' chips, the Tensor placement rules)
  uses icons, never a text pill.
  - Remove: an `x` icon button on the item.
  - Add: one `plus` icon button after the list (beside the chips in their wrapping row; under a
    list of rows or a table, `--space-3` below it). The same + opens a list's create form.
  - The visible content is the icon alone (`aria-hidden`); the name is visually hidden text that
    says the item: "Remove Rule 2", "Remove tag gpu", "Add rule", "Add tag"
    ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value); 2.5.3 does not apply, there is no
    visible text).
  - The target is at least 24 by 24 px ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
    Beside 40 px controls (a row of selects) the button is a 40 px square, so it lines up with them.
    Inside a chip it stays the 24 px x, and the chips' + the 32 px circle (`.tag-add`).
  - Remove has no border or fill (the row around it is the box). Add keeps the `--control` outline,
    so the one way to grow the list reads as a control even after an empty-list line.
  - The focus ring is the shared one. Under forced colours the icon is `ButtonText` and the outline
    `ButtonBorder`.
  - Below 480 px a table row's two icon buttons stack in their cell (the copy above the minus,
    `--space-2` apart, right-aligned, Tab order unchanged), so the name column gets the width (brief 115).
  - Icon buttons (`.ot-add`: a list's add, a row's delete, the tensor rule add, the name pencil)
    are round (`--radius-pill`), 2.5rem (40 px, so the icon stays inside at 200 % text, brief 28 V2f.6), outlined `--control` on `--bg`, `--surface` on hover
    (brief 22, 22 D4.21).
  - Delete of a real thing (a model or server profile) is, on its list, a `trash-2` icon button on
    each row in the status cell, named with the row ("Delete model profile x"), outlined like Add,
    its icon and edge `--danger` on hover only;
    when it cannot act it stays, `aria-disabled` and drawn `--muted`, with its reason as description
    and, on hover and focus, a `.hint-tip`: a small box with `position: fixed`, placed by script
    under the − (or above it near the bottom, right-aligned near the right edge), so it changes no
    row or column size and the table's scroll box does not clip it. It is kept while the pointer is
    over it and closed by Escape (1.4.13; brief 22, "22D4 amendment", 2026-11-25). Its Confirm
    in place opens in a row of its own under the profile's row. On the thing's own page, Delete is a
    `--danger` text button at the end of the Save bar, after Save changes (`margin-inline-start:
    auto`; user, 2026-11-25, brief 22 D4.30, reversing the 2026-11-24 "Delete first"); when it
    cannot act it tells why exactly as the list's trash can does: `aria-disabled`, its reason a
    visually hidden description and the same `.hint-tip` on hover and focus, opening above it
    (user, 2026-11-26, brief 22 L2.B2, replacing the always-shown reason line).
- **Chip** (a short list of labels edited one by one: the instance tags, brief 15): a `ul.chips`
  (`role="list"`) of `li.chip` pills in a wrapping flex row (`.chips-row`, gap `--space-2`), each
  the label on one line, cut with an ellipsis where the row is narrower than it (the chip at most the row's width; the x's name carries the full label; a cut chip, on hover or focus, shows a temporary `.chip-full` pill over it with the whole label, wrapping, leaving the x uncovered, hidden by Escape: WCAG 1.4.13; profile chips are focusable for it), wrapping anywhere only under `@media (max-width: 15em)`, the user's large text on a narrow screen (user, 2026-11-21) and, when it can be removed, a 24 px
  button (`.chip button`, icon `x`, name "Remove tag `<label>`"). A fixed chip (not changeable here)
  has no button, `--surface` fill and a transparent border, in its own list named by a visible line.
  After the chips a 32 px round `.tag-add` button (icon `plus`) opens in its place a `.tag-new` pill:
  a one-label input, Add (`check`) and Cancel (`x`); Enter or Add confirms, Escape or Cancel closes,
  blur closes only an empty pill. Each add and removal is written at once (Action feedback, one
  write at a time, controls `aria-disabled` meanwhile); focus after an add returns to the +, after
  a removal to the next chip's button, else the previous, else the +. Suggestions, when the labels
  come from elsewhere, are an APG combobox with a list popup and no automatic selection: the input
  is the `combobox`, the `ul.tag-options` `listbox` sits in the flow under the row (never floating),
  arrows move `aria-activedescendant`, the active option drawn with the inset focus ring; choosing
  one adds it at once ([APG Combobox](https://www.w3.org/WAI/ARIA/apg/patterns/combobox/)). These
  icon-only buttons hold their words in a visually hidden span.
- **Save bar**: sticky at the bottom of the viewport (`bottom: 0`), the form's last child after its last card, always rendered on an editable form (user, 2026-11-26, brief 22 L2.B1, reversing 22D2's top of 2026-11-23). Being sticky, it rests after the last card at the end of the scroll and hides nothing there, so the page needs no end padding. A control scrolled partly under the bar is not a [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum) failure in this design (designer's decision, brief 76 UB.6): its own box keeps 24 px or more, and one scroll brings it whole; axe-core counts only the unobscured part, so the UX check drops such a node and reports every other. Its scroll padding (`scroll-padding-bottom`, the bar's height) keeps a focused field above it ([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)), and the buttons' equal negative `scroll-margin-bottom` keeps focusing them from scrolling. Below a `31.98rem` viewport height it is static with no padding. Only its top corners are round, with a top border. Left: a status
  line (`role="status"`); right: **Discard** and **Save changes** (`primary`), then a profile page's Delete (see the list's Delete above). Both use `aria-disabled="true"`,
  not `disabled`, while there is nothing to save, so focus never drops when the form becomes clean
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); a click then does nothing. While a save
  runs both are `aria-disabled` (a save cannot be called back); the fields stay editable and what
  is typed meanwhile is never overwritten by the answer. Focus moves to an invalid field only after
  its error is rendered, so it is announced with it. **A form that turns clean keeps no alert
  without a button** (user, 2026-11-17 and, for Discard, 2026-11-18; 02h 198b to 198h): an edit
  or Discard that makes the form clean removes a "Not saved" alert (a check, a refusal, a failure,
  a timeout, a 403 / 404 / 503 text), silently and without moving focus; an alert with its answer
  button (Sign in after a session ended, Reload after a 409) stays, and Reload on a clean form reads
  at once, with no dialog. Field errors keep their own rule (an edit clears that field's; Discard
  clears all).
- **State badge**: the instance state as text plus a shape: filled circle Running (`--success`),
  hollow circle Stopped (`--muted`), half circle Starting / Stopping (`--warning`), cross Failed
  (`--danger`), hollow circle for an unknown state. Never colour alone
  ([1.4.1 Use of Color](https://www.w3.org/TR/WCAG22/#use-of-color)). The shape is `aria-hidden`; the
  text is the state's label (`instance-state-*`). A badge kept current by polling is not a live
  region: changes nobody asked for are shown, not announced; the outcome of the user's own action
  is announced by its status line (Action feedback) **(preference)**. The one exception: a page whose
  subject is that one state (Settings > Gateway) says a settled change once in its status line
  (section 6, Live state; brief 59). **Failure reason** (brief 67): a Failed instance whose list row
  carries a `failure` shows "Reason: ..." right after its state (the page's state line, the tile's
  head row), body colour, the engine's line in `span.mono` and a keyed reason in the body font,
  wrapping (`overflow-wrap: anywhere; min-width: 0`), not live; on the page it is whole, 4 px under the
  state and 12 px above what follows, on the tile cut after 3 lines with an ellipsis (the page, one
  link away, shows it whole; the DOM text stays whole); it stays while the row says Failed and is
  hidden from the user's own Start, Stop or Restart until that run's outcome, a new run told apart by
  the row's run id (brief 67 Part D). Under forced colours the
  shape opts out of the forced palette (`forced-color-adjust: none`) and paints itself in
  `CanvasText`, so the five shapes stay distinct in the user's own colours
  ([CSS Color Adjustment 1, 3.2](https://www.w3.org/TR/css-color-adjust-1/#forced-color-adjust-prop);
  H6a.10, measured in Chromium emulation and Firefox's forced colours).
- **Tile** (the Overview's instances, H6a and H6b): a `ul.tiles` (`role="list"`: WebKit drops the
  list role of a `ul` with `list-style: none`, [WebKit bug 170179](https://bugs.webkit.org/show_bug.cgi?id=170179)) of `li.tile` cards in a grid
  (three across at 1280, two at 960, one at 480 and below; tiles of a row the same height), in the
  manager's order. Each tile: a head with the name as the link to the instance page (at least 24 px
  each way, [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)) and its State badge, which
  wraps under the name when the row is narrow; the engine line when it tells instances apart; and for
  a signed-in visitor a `dl.tile-facts` as the last child, one `div` per fact (`dt` in `--muted`,
  `dd` at weight 600 with no margin and `overflow-wrap: anywhere` (a flex item: a 32-character tag
  would otherwise push the tile out at 320 px, T1 review), label and value at the two ends, wrapping
  onto two lines when narrow, a 1px `--line` hairline above as decoration). The facts, in order: Port, Tags (T1:
  from the list itself, so shown at once; no row for port 0 or no tags) and Start at boot
  ("On" / "Off", words, never colour alone), from the list's `boot` since slice 13 (no read of its
  own; no row for `null` or anything but a boolean), no `dl` when no fact has a row. Nothing in a tile takes focus but the
  link. Screen readers hear list, item, link, the state, the engine line, then term and definition
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- **Table**: a native `<table>` with `<th scope="col">` headers; a link in the first cell when the row
  opens a page. It is the only child of a `div.table-scroll` (`overflow-x: auto`,
  `scroll-padding-inline: var(--space-2)`), which carries the lift (`--bg`, `--radius-card`,
  `--shadow`, the transparent 1px border): a scroll box clips its child's shadow, so the table has
  none of its own. When the columns do not fit (200% text at 320 px), the table scrolls inside the
  box and the page does not; the column cut at the box's edge shows there is more. The box has no
  `tabindex`, role or name: every row holds a focusable control, and Tab scrolls the box to it
  (brief 10 R1.3 to R1.6,
  [Understanding 1.4.10](https://www.w3.org/WAI/WCAG22/Understanding/reflow.html) on data tables).
  A column header with no visible word (the Actions column) is a `th` holding a visually hidden
  `span`, never a `th.visually-hidden`: an absolutely positioned cell drops out of the header row, whose
  rule then stops short of the last column (brief 61 GK2a review). Each list's class joins the Actions
  column rules (`width: 1%`, `nowrap`, `text-align: end`) and the cells' `vertical-align: middle`.
  A table whose rows hold no control (a Chart's Figures, brief 70 MT.21) makes its box a Tab stop instead:
  `tabindex="0"`, `role="region"`, named by the heading it belongs to (`aria-labelledby`), so a keyboard
  alone can scroll it ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard)).
- **Chart** (a series over time: the metric window, briefs 70 and 130): a `section` with an `h2` (the
  series), one summary sentence (average, lowest, highest), the drawing, then **Figures**, a native
  `details` whose `summary` is "Figures" plus the heading's text visually hidden, holding the table of every
  point (a run of gaps one row), rendered only while open. The drawing and its axis labels are one
  `aria-hidden` block, since the sentence and the table hold all it shows
  ([1.1.1](https://www.w3.org/TR/WCAG22/#non-text-content)): an inline `svg`, `preserveAspectRatio="none"`,
  non-scaling strokes, sharing the window's height, 8rem at least; each bucket a step across its width; the average `--accent` 2 px, the
  lowest and highest `--control` 1 px with an `--accent-soft` band between (decoration); a gap draws
  nothing, never a bridge or a zero; the axis top and 0 at the left, the range's start and end under it,
  `--fs-sm` `--muted` text; forced colours `CanvasText` and `GrayText`, no band. Charts of one
  window stand one under the other, `--space-5` apart, their plots starting and ending at the same x; two
  quantities are two charts, never two scales in one. The scale is fixed: 100 %, the memory's total, 120 °C;
  a speed has no natural top, so its chart has a scale of its own, always written (Speed row, below). No
  tooltip, no animation **(preference)**. For sparse work (the speed window, brief 136):
  - The two times are the **range's** ends, not the first and last work's; the page says since when it records, or a young record
    looks broken in a long range. The line has square caps, so one step alone is seen.
  - An average over the range comes from the sums, never from the points, and stands with what explains it: the speed with the
    conversations' length. From 45em the sentence is beside its `h2`, so the third plot is in sight at 960 by 860 (one instance).
  - **Marks**: a change is a 1 px dashed `--control` line at its step on every plot, and a row in a list under them. A number, over
    the line and before the row, ties the two; close ones share a label (`2–4`). The list alone is read out.
  - **Before and after a change** (brief 137): with averages to show, that list is one table, a group of rows a change (what changed, Before, After),
    figures one over the other, at most 48rem wide. No difference, arrow, colour or percentage: these averages move by themselves, and one sentence
    above says what a difference can tell. Too few answers, no figure and not recorded are words, never a 0 or a dash. A side still growing says "so far".
  - An axis top's unit never breaks inside itself: it goes whole under its number.
  - Nothing in the range: one sentence, no empty charts.
- **Metric tile** (`.metric`, the node page, brief 130): one live figure and its last 5 minutes, three lines
  `--space-1` apart: the label, a Window link to the metric's window; the figure as text with the
  temperature beside it; the drawing, `aria-hidden`, 3rem high in a 1 px `--control` frame, the average line
  filled to zero with `--accent-soft`, no axis text (one line above the tiles gives the period and
  the scale). It has no meter: the chart's right edge is the level. The link covers the tile (its `::after`),
  so the chart is clickable, one Tab stop, the focus ring around the tile, and its name never holds a figure. A
  gap draws nothing; a failed reading is a muted word in the figure's place; a sensor the node does not have is
  not shown. Tiles sit in a grid of `minmax(min(100%, 20rem), 1fr)` columns, `--space-5` apart. An answer
  changes them in place, with no announcement.
- **Speed row** (`li.speed`, the node page and the instance page, briefs 136 and 138; until PL2 the traffic window): a configuration's prefill and generation speed over the last 5 minutes, one
  row each, sorted by name and never by activity. From 45rem of the section's own width the name and its instances stand in a 17.5rem column, the two charts
  beside it; below, above them. All text is `--fs-sm`, so four rows push the page down little.
  - **One link over two charts**: the name is the Window link and covers the row, with the Metric tile's hover (both frames) and focus ring.
  - **A chart**: one line (label, figure, scale at the right end), the Metric tile's drawing under it. A tile under 17rem gives the figure its own line, in every
    state, so an answer moves nothing. At 1280 px (tiles of 284 px) label, figure and scale are one line.
  - **Scale**: from 0 to the smallest of 1, 1.5, 2, 3, 5 or 7.5 times a power of ten that holds the highest point, 10 at least, written `0–1,500`. No point, no scale.
  - **Idle is said**: "last 41.7 tokens/s" muted when the last two points are empty, "none in 5 minutes" when all are. A gap draws nothing; a line on the bottom is a real 0.
    With no known figure (first read, a failure, an instance whose speeds are not being recorded) the figure's place is empty and keeps its line.
    Live updates Off keeps the figures: "Updated at" stands beside the Switch and says their age.
  - One rule for a number of tokens per second on the page: a whole number from 100, below it always one decimal, as the tree's.
  - One note under the rows, which a failure replaces: same place, one line at 960 px. A line for an instance not counted yet follows it, `--space-2` apart.
  - An instance whose speeds are not being recorded has a Notice between the head and the rows, by name, not announced.
  - **Room on the node page**: the Live updates row stands `--space-6` under the host list and `--space-4` above the section's head, so it reads with what it
    stops. With four configurations of one-line names at 1280 px a row is 72 px high at most and System's title starts by 920 px, idle and busy alike.
  - **On the instance page** the section has its own Updated at and Switch under the head, and no line of instance names. Before the first answer it holds the shape
    of one row (the empty frames), its note and the place of Updated at, so a single row's arrival moves the fields under it by 8 px at most. Its reads
    never sign out: a 401 or 403 there is a failed read, since the page may hold unsaved edits.
- **Log view** (the log window, briefs 71 and 129): a `div` scroll box (`role="region"`, `tabindex="0"`, named
  "Lines of the <name> log"), edge to edge under the window's bar and filling what it leaves (10rem at
  least, then the page scrolls), wrapping its lines (`pre-wrap`, `anywhere`), never scrolling sideways. Each line a two-column grid: the local
  time `HH:MM:SS` (24 h, `8ch`, `--muted`, a `time` with the UTC moment) and the text, mono at `--fs-sm`;
  a date row before the first line and wherever the local date changes. Never a live region: new lines
  are content, and the page's one status line speaks only of the user's acts. Live lines keep the
  reader's place: the box follows the end only when it was at the end, else a Jump to newest button
  under it counts the ones the filter lets through (none, no button). The end is kept too when the box or
  its lines change size (a resized window, a font that loads late, a filter changed). The button takes
  its room from the box, so the page does not move. Nothing on the path from an arriving line to the scroll
  waits for a frame callback or a timer, which browsers stop or slow in a hidden window. A lost
  connection is tried again without end while Follow is On, and an ended session leaves the lines with a
  Sign in button: either is one line under the bar.
  A skipped run of lines is a row in the flow (`triangle-alert`, dashed rules), not an alert.
- **Window link** (brief 129): a link to a page that opens in a window of its own (the logs and the metrics). A real
  `a` with a `target` name of its own and no `rel`, which a plain click opens with `window.open` (`popup`) and brings forward when
  already open; blocked or modified, the browser follows the link itself. Its last icon is `external-link`, and a
  visually hidden "(opens in a new window)" ends its name
  ([G201](https://www.w3.org/WAI/WCAG22/Techniques/general/G201)). Unsaved edits are not asked about: the page stays.
  - Its words wrap among themselves and its icons stay beside them (`nowrap` on the link's flex row): at 320 px and 200 % text no icon stands on a line of its own.
- **Value list**: settings shown as text, not as controls (a page or card that reads before its
  slice can write, e.g. the model profile page's Assets in 2d): a `<dl>`, each field a `<dt>` label then
  its `<dd>` value, laid out as Forms in section 4 (label column from 45em). Values from the file
  unchanged, in monospace for paths, flags and values, wrapping anywhere (`overflow-wrap: anywhere`,
  `min-width: 0`); an empty value is the page's "(none)" text in the body font and `--muted`.
  A path that is a value list's whole value breaks at the box's edge only (`.assets dd .mono`,
  `word-break: break-all`): it starts its line, so a path that fits is never cut. A path inside a
  sentence (a saved status, a field's refusal, an alert) is a `span.mono` too but keeps the line
  breaker's own breaks (after a `/` or a `-` of the path, then anywhere as the last resort): there
  `break-all` cuts a short path that would fit on the next line ("/srv/m" + "odels" at 320 px), and
  an `inline-block` path pushes the comma after it to the start of a line (NS6d re-review, measured
  in three browsers).
  A URL value (the Client base URL) breaks after a `.`, a `:` or a `]` (`BindLine`, a `<wbr>` after
  each), not at the box's edge, so a port or an address group stays whole (brief 123).
  A value row that holds a button (the Client base URL's Copy, brief 60) puts the button on the
  value's FIRST line, not the middle of a wrapped value: the row aligns to the top and the value
  carries the half-difference padding `calc((2.5rem - 1lh) / 2)` the label already has, so the label,
  the value's first line and the button share a centre at every length (brief 76 UB.4). The half-difference
  is taken from the button's own height: the Copy button is an icon button (`.ot-add`, `2.5rem` square,
  80 px at 200 % text), so the rule says `2.5rem`, never `var(--control-h)` (a fixed 40 px), which leaves
  the label and the value's first line 13.6 px above the button's centre at 200 % text (measured in
  Chromium, Firefox and WebKit, 2026-12-12 final review). A row whose button is a 40 px text button
  would take `var(--control-h)` instead.
  Several things of one kind (the node page's GPUs, brief 18) are one `h3` and one `dl` each, every
  row always present (a missing fact is a muted word), the `h3` numbered ("GPU 1: <name>") so
  identical names stay distinct headings.
  A heading that follows a Value list gets `--space-6` above it (`.assets + h3`, brief 13), so a
  new group never reads as one more row of the list before it. Nothing in it takes focus ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  technique [H40](https://www.w3.org/WAI/WCAG22/Techniques/html/H40)).
- **Skeleton** (a page's first read pending, brief 17 U17a): `aria-hidden` blocks in the shape of
  the content to come, `.skeleton` (one line, `1lh`) and `.skeleton-box` (`8rem`), `--bg` on the page and `--surface`
  inside a card or tile (the pairs that show in both themes), with a transparent border for forced colours, `--radius`, never animated; shown only after 300 ms, so a
  fast reply shows no flash. The page's loading text stays the `role="status"`, visually hidden.
- **Sortable table** (brief 17 U17c): a sortable column's `th` holds a native button with the
  header's text and an `aria-hidden` arrow icon; the sorted `th` carries `aria-sort`; clicks cycle
  ascending, descending, original order; a status line says the new order
  ([APG sortable table](https://www.w3.org/WAI/ARIA/apg/patterns/table/examples/sortable-table/)).
- **Changed mark** (brief 17 U17e): a field whose value differs from the last read or save has
  `.changed`, an `--accent` bar `--ring-w` wide in the card's padding beside it (a border, so it
  survives forced colours) and "Changed, not saved." last in the description of its enabled controls,
  or of its `fieldset` where several controls write one value (GPUs, Rules, Model source). Nothing is
  announced while typing. A closed card says "n changed" in its toggle, before the chevron, as
  `.card-changed` (`--muted`, `--fs-sm`, never broken: the toggle wraps instead, 17 U17e.17); an open
  card says nothing. Only the three pages with a Save bar mark their fields.
- **Clash line** (brief 41): after a save met a change elsewhere, the page reads again, takes the
  file as its base and keeps the user's edits on top (the model profile page and the entry page; the
  Server page keeps Reload). A key the user edited that also changed elsewhere keeps the user's value
  and shows, under its control (after the hint, before an error), a `p.field-elsewhere` in `--muted` at body size (it is an action line compared with the value above, not a hint, brief 53):
  "Changed elsewhere to `<value>`." (the value as the file holds it, in the monospace of Value
  lists, wrapping anywhere) or "Changed elsewhere: removed, so the default applies.", then a
  `.secondary` button "Use this value" at its own width, named "Use this value for `<label>`"
  ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)), with `--space-2` between it and whatever follows in its field (brief 53). The line sits `--space-2` below the control above it and `--space-2` above its button in every context (a field grid, the file picker's after-block, a radio row), and a paragraph's distance (16 px in a field grid) below a text line such as the GPUs card's read lines (brief 54). The GPUs field's line sits above its rows, after the card's read lines, so it stands next to the checked rows that lead the list and its button comes right before the checkbox its press focuses (brief 53). The line is in the description of the
  field's enabled controls (of its `fieldset` where several controls write one value: GPUs, Rules,
  the model source) after "Changed, not saved."; it is not an error (no `aria-invalid`, no danger
  colour). The button sets the fresh value, removes the line and focuses the field's first enabled
  control. The bar's alert (still `role="alert"`, but in the normal text colour with no "Not saved:",
since the edits are kept) names the clashing fields; the first one takes the focus. A field over
  several keys (GPUs: `device` and `tensor-split`) clashes, and is taken back, as one. Each file
  picker is such a field (the Model file, MMProj, Draft model: brief 40; a clash on `hf-repo` or
  `hf-file` shows under the Model file, brief 49): its one line sits at the end of the checked choice's controls, the value written as
  `key = value` for each of the picker's keys the file holds (the model file alone keeps the bare
  path), and the button puts the whole picker back and focuses its checked radio (the Model file: its
  combobox). A Section save (below) shows the same line under its field, its own alert in the bar's place,
  and reads again only its own setting.
- **Copy this page** (brief 17 U17f, About and the node's page): one secondary button with the `copy` icon
  writes the facts the page shows as plain text, one per line, and says "Copied." in a `role="status"`
  that is in the page as long as the button. The web UI is served over plain HTTP, where
  `navigator.clipboard` is usually missing: the page then selects the facts and says so, the focus
  staying on the button. What is copied or selected is the facts, not the buttons or status lines.
- **Copy a value** (the instance's address, the Hugging Face code, the gateway's client base URL, the
  models folder's command on Windows: briefs 24, 33, 60, 125; each page has its own code for it, no shared
  module yet; the Shown once key has its own Copy, below): a 40 px `.ot-add` icon button with the `copy` icon right after the value in a
  `.field-control`, its name in a visually hidden span ("Copy client base URL"), then a
  `p[role="status"]` always in the page, empty until a copy. It copies exactly the value shown. Each
  press empties the status first, so the same outcome is said again; a late answer sets nothing.
  Without `navigator.clipboard` (plain HTTP on a LAN address: the Clipboard API is secure-context
  only) or on a refusal, it selects the value's text and says so, the focus staying on the button, so
  Ctrl+C copies the selection; no `execCommand` fallback (deprecated). In a two-column Value list the
  row's `dt` is lowered by `(2.5rem - 1lh) / 2` so its text lines up with the value beside the 40 px
  button. A new copy uses this, not a third shape. Two on one surface are told apart by their names
  ("Copy the new address", "Copy the command"), each with its own status line.
- **Message**: one paragraph in place of content (empty, error, not authorized); `role="alert"` only
  when it appears after a user action, otherwise a plain paragraph. A waiting text shown when the
  content first renders and replaced by the outcome (the GPUs card's "Detecting GPUs…", brief 14) is
  a plain paragraph too, not a `role="status"`; a card's own status region (a move's result) is
  always in the DOM, so a page's tests find the save bar's status line by its place in the bar.
- **Notice**: a bordered paragraph above a form, or above a table whose rows hold controls (e.g.
  the "engine not available" Notice of section 2.2). (The read-only Notice for a non-administrator
  was removed on 2026-11-15.) It is a flex row (`align-items: flex-start`, gap `--space-2`): an
  icon first, centred on the first line (`margin-top: calc((1lh - 1.25em) / 2)`), the text wrapping
  beside it, never under it; a word longer than the text column breaks (`overflow-wrap: anywhere`,
  brief 10 R1.2). Since every child is a flex item, a Notice holds the icon and ONE run
  of text: a link, `strong` or button inside it would break the inline flow, so such text goes in a
  `span` (all four Notices of 2026-11-19 hold plain text only).
  A Notice may also follow a Value list, saying why a value read from a file is refused (Settings,
  brief 36): it starts `--space-3` below the list (`.assets + .notice`, 36 NS3b.10), never touching its
  last row.
  A Notice inside a section's field (`fieldset.field > .notice`, a refused value read from a file)
  sits the field's row gap (`--space-1`) under the control it qualifies and keeps `--space-2` to a
  line of text after it; the section's Save button keeps `--space-3` (12 px) above it whatever comes
  before it, a Notice included: a box has no half-leading, so less reads as the button touching it
  (NS6d review, Network's port range).
  An instance carries one Notice at most, `triangle-alert`: the reason its latest settings are not
  applied (what runs now). On the instance page it keeps the header's `--space-3` rhythm; in a tile
  (a flex column with gap `--space-2`) it has no margin of its own (`.tile > .notice`), so the gap
  alone spaces it (the global `p` margin would add `--space-3`). The Stale state line below is the
  page's, not the instance's, so it may stand beside that Notice.
- **Stale state line** (a state the page follows on a timer that it can no longer read: Settings >
  Gateway, the instance page, the Download panel, the Hugging Face Waiting panel; brief 63; the
  Overview, between the host heading and the tiles: brief 131): a
  `div.stale-state` with `role="status"`, always in the DOM right under the state it qualifies and empty
  while the state is fresh (in block flow, so it takes no space). A failed read that ends 15 s or more
  after the last good answer puts in it one `triangle-alert` Notice, "Could not read the state since
  {0}: what this page shows may be out of date." (`stale-state`), `{0}` a `time` of the last good
  answer (its text the local time with seconds, as the Updated line beside it, or the date and the time
  to the minute when it is not today, brief 124; its `dateTime` the UTC ISO moment). The text is set once per stale period, so it is said once; the next good answer empties it,
  silently. No focus move, no Tab stop, no Read again (the poll retries). A poll's session answers keep
  their own handling (a sign-out takes the page, `download-poll-stopped` replaces the line).
- **Dialog**: native `<dialog>` opened with `showModal()`: focus moves into it, Escape closes it,
  focus returns to the control that opened it; title as `h2`, named by `aria-labelledby`. Every
  dialog has a visible button that does what Escape does (Keep editing, Cancel), so touch and
  pointer users can leave it too
  ([APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)). A dialog to pick from a
  list (Browse, Search Hugging Face: brief 38) is `.dialog-wide`: 40rem, at most the viewport's height
  less `--space-4` each side, a flex column whose list alone scrolls and whose actions row (Choose,
  Cancel) stays in view; `--space-4` padding below 30rem of viewport. Its state lives in its host for the
  page's life, so reopening shows what it held. A row that leads on (a Search result) is a full-width
  button with `--radius-card` corners, never a pill (a pill of several lines draws an oval), rows
  `--space-2` apart, its chevron at the end and on the first line, its text `overflow-wrap: anywhere`.
  With large text on a narrow screen the list keeps at least `min(12rem, 40dvh)` and the dialog
  scrolls as a whole (38S review).
- **Buttons**: pills, at least 40 px high; primary (filled `--accent`) for the one main action of a
  view; secondary (outlined `--control`, `--border-w`) otherwise; no hover look (brief 06 section 0); danger is a style only for the verb that
  destroys: the verb button of a Confirm in place (below) is `.primary.danger`, filled `--danger` with
  `--on-accent` text (user, 2026-11-26); the button that opens the confirm stays a text button in
  `--danger` (D4.30). Destructive actions ask first with a Confirm in place, never a browser dialog
  (coordinator, 2026-11-21; brief 16).
  - **Inactive**: a button that can turn inactive while it has focus (the save bar's, the run
    controls) uses `aria-disabled="true"`, never `disabled`: it stays in the tab sequence, a click,
    Enter or Space does nothing (the handler checks; the attribute blocks nothing by itself), and it
    is drawn with `--bg` background, `--muted` text and `--control` border. Under
    `@media (forced-colors: active)` its text and border are `GrayText`, so it still reads as
    inactive in a high-contrast theme. A checkbox inactive this way (Start at boot while its write
    runs) is drawn as a disabled checkbox (Field, "Disabled controls stay readable"), `GrayText`
    likewise under forced colours. Never by `opacity`: it dims the focus ring with the control,
    below the 3:1 floor of 5.1. (Removed 2026-11-15: "a control never enabled for the role keeps
    `disabled`"; there is one role.) `disabled` stays for a control that cannot turn active while it
    has focus (a dependent field, a ticked default box).
    ([APG, focusability of disabled controls](https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/#focusabilityofdisabledcontrols),
    [MDN, `aria-disabled`](https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Reference/Attributes/aria-disabled);
    `GrayText` is MDN's suggestion there, **(preference)** to adopt it)
  - **Reason tip** (brief 92, user 2026-12-16): the reason a button cannot act is shown as the `.hint-tip`
    on the button (hover and focus), never as a line under it (model profile Delete: "Hint only", user 2026-12-16, reversing 88.23's visible line). The button is `aria-disabled`, named by a
    visually hidden element with the reason (`aria-describedby`), so a screen reader hears it once; the tip is
    `aria-hidden`, a sibling inside a `.hint-box` that owns the handlers, so the pointer crosses no gap
    ([1.4.13](https://www.w3.org/TR/WCAG22/#content-on-hover-or-focus): hoverable, persistent, dismissible with
    Escape without moving the focus, unless the tip covers nothing: user ruling 2026-12-16, "non esc per favore": a tip that covers no other content closes when the pointer leaves or the focus leaves, with no Escape; one that covers content closes with Escape or a click outside its box, user 2026-12-16: "ok esc o click fuori dal box va bene?"). Keyboard: Tab onto the button shows it
    ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard)). Touch: a tap on the button that cannot act shows the
    tip and acts never; a tap elsewhere hides it. The instance page's Remove follows its placement: at the
    inline end of the button (1280 px) the tip covers nothing, so Escape does not close a hover or focus tip; in
    the fallback below the row (320 px) it covers the "Show log" link, so Escape and a click outside close it.
    The tip closes by itself when the button can act. It is
    built from `Hint.tsx` and `.hint-tip`; no new component or token, no `role="tooltip"`. A line stays
    visible text when it is not only the button's reason: a page or dialog status, a note on what the button
    does when it is on, or something the user needs before they reach the button (a missing prerequisite with
    its link). Buttons off because a write runs, or because there is nothing to save, have no reason line and
    get no tip.
- **Action feedback** (an action outside a form: run controls, start at boot): right after the
  control, a status line (`role="status"`, always in the DOM) for progress and outcome, then an alert
  (`role="alert"`, rendered only while it has text) for a failure, then, after a 401, a **Sign in**
  button that opens the sign-in Dialog. A new click on the control clears both. An action always
  ends in its status line or alert, with an outcome, an error or a timeout counted on its own timer
  whatever request is still pending, never a progress text without end. The save bar is the
  same pattern for a form ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). For a control
  repeated in every row of a table, one region for the table, just after it (a line above a table
  pushes its rows when it fills; brief 16 17e.12), whose messages name the row; the one exception
  is the Models list, whose region and restart offer stay above its long table, the focus never moving
  (user, 2026-11-26, brief 16 17d.5b); one write at a time, every row's control `aria-disabled` while it runs.
  A verb that answers once its work is queued (Start, Restart, Stop: brief 67) is followed, not
  trusted: after the 2xx the page, and the tile that sent it, read the state every 1 s until a settled
  state or the action's deadline; a transitional state (Starting, Stopping) never settles it. A run
  that ends Failed is a failure in the alert, its reason carried for screen readers in a visually
  hidden part when the reason is already shown beside the state.

- **Create form in place** (New server profile, New instance: brief 16; New model profile: brief 22;
  New instance profile: brief 26; all by name: brief 28 V2e):
  the list's Add icon button ("Icon buttons of a list": a `plus`, its words visually hidden) at the
  end of the list, `margin-top: var(--space-3)` (user, 2026-11-23, brief 16 17b2; kept on every list
  by the user's L2.A1 ruling, 2026-11-26), with `aria-expanded`
  ([APG Disclosure](https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/)) reveals right after it a
  `form` named by its heading: the fields, Create (primary) and Cancel, a status line and the alert
  place. Opening moves the focus to the first field (the one exception: the instance profile's Add a model
  profile keeps it on its `+`, a disclosure whose first control opens more content, 83.1); Cancel or the opener closes it, clears it and puts
  the focus on the opener. An in-place form that Escape closes shows a visible Cancel in every state,
  a Cancel-only `.save-actions` row where it has nothing else to do (brief 112, SA112.1). Every form that opens
  in place is brought into view once, at its opening, after its focus move: `revealForm` (`fe/src/revealForm.ts`,
  `scrollIntoView({ block: 'nearest' })`; New instance only once its pool read settles, the form growing then), and
  carries `.form-in-place` (`scroll-margin-bottom: var(--space-5)`), so a form that fits stops 24 px above the
  window's edge and a taller one meets its top; nothing scrolls at a close or when the form grows later (briefs 115,
  117). A failed read the form needs (New instance's pool) shows its words, a `role="status"` paragraph on its own
  row, with a `.secondary` Read again under them in the field; not for a 401, which has Sign in, nor a revoked
  session. The focus stays on the button until the read answers, then goes to the control that replaces it (brief
  119). A create that succeeds reads the names, then goes to the new thing's page
  (the id the reply gives); a 201 with no id, a 503 or a 504 says `create-unknown` and reads the list again.
  A create whose answer is a secret (an API key, brief 61) does not go to a page: its 201 opens
  **Shown once** in the form's place, and every other answer but a sign-out reads the list again.
  A refusal of the name is the server's and marks Name, with the focus there. No unsaved-changes
  question for it **(preference)**.
- **Shown once** (a secret the server answers once and keeps no copy of: a new API key, brief 61): a
  `div role="group"` in the create form's place, named by its `h3` (with the `--space-4` above it
  that a form's first `h3` has, so it does not read as part of the `+` above: GK2b review), holding a `triangle-alert` Notice
  that says it is the only time, the value boxed as a read-only value (`span.mono` on its own line,
  `--surface` fill, the field border, `--space-2` padding, `overflow-wrap: anywhere`, and `--space-3`
  below it, the gap the Notice keeps above it, so the box does not sit on the buttons: GK2c review), then one
  `.save-actions` row: **Copy** first, `.primary` with the `copy` icon and its visible words, taking the
  focus and described by the Notice, then `.secondary` **Done**, then the copy status. Copy is the step
  that keeps the value, so it carries the weight; Done discards it for good (brief 61 GK.16, GK.17).
  Not a Dialog: Escape does nothing here, Done is the only way out, and the opener of the form is
  `aria-disabled` and drawn `.inactive` meanwhile, so no stray key loses the value. While it shows, the page's poll waits
  and closing or reloading the tab asks (`beforeunload`). Done removes the value from the DOM and
  from state, puts the focus on the opener and reads the list again. The value is never in a URL,
  storage or a log **(preference: a modal would close on Escape)**.
- **Confirm in place** (a destructive action: delete, remove): the action's button reveals right after
  it a `div role="group"` named (`aria-labelledby`) by its question paragraph, which says what is lost,
  then the action's verb button (`.primary.danger`: filled `--danger`, `--on-accent` text, its
  `aria-disabled` look as every primary's) and Cancel, a status line and the alert place. The focus moves to
  Cancel; Cancel or Escape closes it and puts the focus on the opener. Done, the page's content after
  the `h1` is replaced by one paragraph (`tabindex="-1"`, focused) saying it was done and a link to
  the list; no message travels to another page **(preference: no modal for a two-button question; it
  reflows at 320 px)**. What may go with the thing (a model profile's linked files, brief 48 C) is a
  Checkbox list between the question and the buttons, every box unticked, read when the confirm opens;
  an item that cannot go is a `disabled` box whose label says why on its own `--muted` line (part of
  its name). The verb works before that read answers and then takes the thing alone.
  The same group asks before an action that destroys nothing but is hard to undo from the page (the
  web UI's move, brief 57): its verb is `.primary`, not `.danger`, and the risks are Notices between
  the question and the buttons, each shown only when it applies and listed in the group's
  `aria-describedby` **(preference: a red verb for every move would cry wolf)**. A delete whose
  loss changes what remains (the last API key: the gateway then asks for no key, brief 68 NK.7)
  keeps its danger verb and adds one such Notice, in the group's `aria-describedby`. The same group, one
  per save with every Notice that applies, asks before a save whose Bind choice includes a public
  address (verb "Save"; in Settings > Gateway only when its address or port changed, brief 133) and before a new address or port of a running instance (verb "Save and
  restart", which then runs the page's own head Restart): brief 66 decision 5.
- **Moved panel** (the app's terminal state after the web UI's move, brief 57): the app, not the
  page, drops the nav, the Menu button and the session bar, and `main` holds one `section` with the
  sign-in panel's surface (at most 36rem, centred as the signed-out shell): an `h1` (`tabindex="-1"`,
  focused), a sentence, the new url as a link in the same tab, and the `pai` command that moves it
  back, in `code`, each with Copy a value (brief 64 LO3). From then on no request is sent, a late 401 or failure from a request in flight
  changes nothing (never the sign-in page), hash changes keep the panel, and no unsaved-changes
  guard asks. Only a reload leaves it.
- **Job panel** (a long task of the node that outlives the page: the Models list's download, brief 48
  B, brief 50): a `section` on the table card's surface (`--bg`, `--radius-card`, a transparent border
  forced colours draw, `--space-4` padding) with an `h2`, shown only while it has a job, placed after
  the page's intro, and shown from the start's own answer (the request's name and repo, the starting
  state) before its first read. A `p role="status"` holds the state sentence and changes only with the
  state; the progress is a native `<progress>` named by that sentence, drawn as a rounded `--line`
  track with an `--accent` fill (`appearance: none`; indeterminate while the size is unknown, showing
  the track alone, since Firefox paints an unstyled indeterminate bar full) and a plain line of
  figures, neither live.
  Its read is polled every 2 s while the job runs (paused while the tab is hidden), never moves the
  idle deadline and never signs the page out; its buttons follow Action feedback. The job runs on when
  the user leaves; the panel reads it again on return.
- **Radio group**: a `<fieldset>` whose `legend` names the question, and native radios each
  wrapped in its own `label`. The radio is `1.5rem`, as the drawn checkbox, so it follows the text
  size and every choice control has one target size, and is centred on its text's first line (brief 32 L3.1;
  1.5rem since brief 120, FU120.2). The radio and its text sit `--space-2` apart inside the label, and a
  wrapped text keeps to the right of the radio (brief 22, "22C2 review A2"). A short group of a few
  words each runs in a row and wraps (the server and instance profile forms' Start from). A list the visitor picks from by scanning (the
  quants, and the New model profile form's source choices, `.radio-list`, the legend on the first line from 45em by padding the list's top only, so the next field is the usual 24 px below: briefs 53, 54) puts one label per line, `--space-2` apart ("22C2 review A1"). Each label is at least
  24 px high ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- **Bind choice** (where a service listens: Settings > Network's Web UI, Settings > Gateway's
  address (moved there by brief 68 GQ5), the instance page's Address, brief 66): a Field `fieldset` (legend "Listens on") with one column wrapper holding
  two radios, All interfaces and Only these, and under Only these a Checkbox list: localhost first,
  then each non-loopback interface the manager lists, then a saved name the machine lacks. Each row's
  name is the label (an interface name monospace, weight 600, `overflow-wrap: anywhere`); a `--muted`
  line of its own under the name, indented to the name's text, describes it (addresses, IPv4 first, link-local left out, a public one marked "(public)" in
  words, "down", "no address now"); the line breaks after each `.`, `:` and `]` (a `<wbr>`, `BindLine`),
  and every radio or check list whose rows carry such an address line (the server profile's Bootstrap
  interface, brief 72) renders it the same way, since an IPv6 address has no other break point and
  scrolled the page sideways at 320 px with 200 % text (brief 76 UB.1). Under All the boxes stay visible, `disabled`, their ticks kept.
  While the list is unread (pending, failed, a re-read), every name the field holds keeps its row,
  the ticked ones as well as the saved ones: a tick is never sent without a box showing it.
  The page writes localhost first, then the list's order. One `p.intro` under the list says what the
  selection reaches (only the server machine, or other machines over plain HTTP); it follows the
  selection live, in the radios' description, not a live region. The Port is a field of its own.
  A row the manager did not convert (an earlier literal, brief 66 2.4) opens the column with its
  Notice, first child of the column wrapper, above All interfaces and with no radio chosen; it keeps
  the paragraph margin, so it sits 20 px (the column's `--space-2` gap plus `--space-3`) above All
  interfaces, the same distance as between the All block (radio and hint) and Only these (66b
  review 3, measured in three engines).
- **Interface pick** (one interface, not a listen choice: the server profile's Bootstrap interface,
  brief 72): the Bind choice's rows and read states with native radios in place of the two modes and
  the checkboxes. `lo` first and the default, then each non-loopback interface whose name the field
  accepts, then the saved name the list lacks, picked, with a note of what its absence does. Exactly
  one radio checked; checking writes nothing; going back to the saved row is clean again.
- **Model source picker** (`ModelSource`, brief 22): on the New model profile form, a `fieldset` of
  radios, "A model file", "A Hugging Face repo" and "A copy of another model profile", then only the
  checked choice's controls; switching keeps each choice's text and moves no focus
  ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)). The model file is the tag suggestions' APG
  combobox (list in the flow, no automatic selection) over the models folder, at most 50 options and a
  polite status line for the count, the loading, the empty or unreadable folder. The repo is a text
  field and a "Show quants" button (never a fetch per keystroke) that lists the repo's files as a
  radio group, the row llama.cpp loads by itself marked "llama.cpp's default" after a comma, its
  words kept together with a no-break space; Create then starts a download (brief 48 A), the files that come with the picked quant (projector, drafter by its base name) named in muted lines inside the quant group, which they describe (brief 50). Only a listed item is a new value (user,
  2026-11-23): typing filters or names the repo, never stands as the value; a saved value the lists
  cannot show is kept, with a line saying so, and saved unchanged until a pick replaces it; a list
  that fails says why and offers to read again.
  **The model profile page picks files only** (brief 49, user 2026-12-08: model profiles name files,
  downloads start from the create): the Assets card's first box is the Model file field alone, no
  radio group and no legend (one choice is no question); the projector (`mmproj`: files holding
  `mmproj`, its file choice reading "A projector file") and the draft (drafter files only, named as
  llama.cpp names a drafter: `mtp-`, `dflash-`, `dspark-`, `eagle3-`, the manager's `drafter_kind`,
  brief 46) are optional pickers of two radios, **None** and the file choice. A drafter pick writes
  its `draft-<kind>` into `spec-type`. A saved plain draft model is kept, checked under the file
  choice, with a line saying it is no drafter and still loads. The page reads nothing from Hugging
  Face. A profile that still names a download key (`hf-repo`, `mmproj-url`, `hf-repo-draft`: a hand
  edit, since the manager refuses them on every write, CM4) says so in one line per picker, the key
  written as `key = value`, and its next save drops the key; a held `hf-repo` makes the Model file
  required at Save. A held `model-url` or `docker-repo` (the main model's source, also beside a
  `model`) says so in the box's notice, followed by a `.secondary` button "Remove `<key>`" on its own
  line, `--space-2` below; Remove (or a file pick) makes the removal a pending edit with the changed
  mark, the notice saying what Save removes, the focus on the Model file; Discard puts it back, no
  Undo (brief 51). The notice opening a picker box keeps `--space-3` from the row above; the optional
  pickers' lines say only what Save removes and what to pick, at most 4 lines at 1280 px (brief 50). A
  refusal that focuses a control inside a picker box first scrolls the box's top into view, so the
  reason, the control and its error show together (brief 50).
  A line inside a picker (kept, dropped, failed) sits in the control column, never across the label
  column, and a line right after a radio group starts `--space-4` below its last label, so it does not
  read as one more choice (the labels are `--space-2` apart). Pickers stacked in one card are
  `--space-5` apart, from one picker's last line to the next one's legend: a status line with no text
  takes no margin there (still rendered, so it keeps announcing). Each stacked picker is one box
  (`div.source-picker`: its radios, fields, status and alert) that carries the changed bar, so the bar
  runs beside the whole picker, down to its status line's bottom when that line holds text (brief 50); the changed text is in the description of the radio fieldset, or of
  the Model file combobox. In the label column a legend sits on the first radio line (the radio row
  padded to `--control-h`). A control names what it holds and the legend the question: `MMProj` over
  `MMProj file`, `Draft model` over `Model file`, whose name adds `Draft model` in a visually hidden
  span (brief 39). Each file choice has **Browse** `--space-2` under its control, at its own width, at
  every width, the Per-layer table textarea included (brief 112, SA112.10), and the create
  form's Hugging Face choice **Search Hugging Face** after Show quants, each opening a wide Dialog; a
  choice there fills the field as the manual path would, with no second request.
- **Switch field** (the instance's Profile in use and the instance profile's Server profile in use: briefs 90,
  114): one control row `[select][Switch ...][Open this ...]`, the select at least `min(12rem, 100%)` wide (a
  bare `12rem` beats `max-width: 100%` and scrolls sideways at 320 px and 200 % text), the button off until the
  choice differs, the Open link leading to the shown choice; then the hint, then the status line, the alert
  and Sign in inside the field, in the control column. The row wraps at 320 px.
- **Section save** (one setting written on its own, outside a Save bar: the instance page's Address, the
  Network page's sections, brief 55): the section's field is a Field (a Default box where an empty line
  means the default the API gives); after its control, inside the field so the field grid puts them in
  the control column, come its notes, then one `.secondary` button "Save `<thing>`" at its own width
  (`justify-self: start`) 12 px under the item above it, then an always-present `role="status"` line
  (no height while empty) and, for a failure that names no field, a `role="alert"` paragraph. A section
  of several fields under one Save (the Gateway's Address and limits) keeps the same column: its notes,
  Save, confirm, status and alert stand in the control column from 45em up (`.section-end`, brief 123).
  Save is
  `aria-disabled` while the section is clean or saving. A refusal goes under the field and takes the
  focus; a 409 `node-setting-changed` reads again and shows the Clash line under the field, the
  section's alert saying the value was kept; a 409 with a key that names a passing state (the models
  folder's `node-models-dir-busy`) is a failure with no field: its text in the section's alert, the
  value kept, no read (brief 65: the page picks by key, never by status); the unsaved-changes guard
  counts the section. Preferred over a Save bar when the
  page's settings live in different files or apply differently (one restarts a service, one does not),
  so each outcome is said where it happened. One exception (brief 57): a save that ends the page (the
  web UI's own address) says so in its button, "Move web UI…", asks with a Confirm in place first, and
  a 200 ends on the Moved panel. A note that describes the saved value shows only
  while the section is clean: while dirty, or after a refusal, it would describe a value the field no
  longer holds (brief 64 LO.7); a note computed from what the field holds now (the Bind choice's
  reach line, brief 66) follows it live and shows while dirty. A note that describes what any change does (the models folder's "saving
  moves no file") shows always, after the read's notes and before Save, in the description of the
  box and the input, so the section does not grow while the user types (brief 65). Where a
  setting differs by OS, its row says so (the models folder's `windows`), never guessed from the OS name or
  a path; the page then takes whole texts of their own, not sentences glued on (brief 125).
  A refusal the user clears with a **command** on the server says why in the error and shows the command
  right after it, outside the alert, in a `code` that wraps (never cut, never its own scroll box) with
  Copy a value; it goes with the error (brief 125).
  **Several fields, one write** (Settings > Gateway's Address and limits, brief 68 GQ5): when the API
  writes several settings as one atomic value, they share one section, one `h2` and one Save after
  the last field (in its control column), which sends only the fields that changed; each refusal
  lands under the field the reply's `field` names, a 409 shows the Clash line under each edited field
  that changed elsewhere. A save that restarts a running service says so in its verb ("Save and
  restart ...") and in one note before it, in its `aria-describedby`, while the service runs. The verb
  and the note say restart only when this Save restarts: with only fields dirty that apply without one,
  the verb is the plain one, the note says that nothing restarts, and so does the status (brief 133). Not a
  Save bar while the page holds other controls that write on their own (a Switch, a keys card): the
  bar would read as saving them too.
- **Fold of rare fields** (Settings > Gateway's switching figures, brief 133): the fields that matter only when
  something fails go last in their group, in a native `details` whose `summary` says what they are for. Closed at
  arrival unless one of them has a line in the file, so a changed value is never hidden; after that only the person
  closes it. Its values stay in the form and are sent; an error or a clash inside opens it before the focus moves.
  `--space-4` above the `summary` and under the fold, open or closed.
- **Traffic tree** (the traffic window, briefs 132, 134 and 135): Clients, Gateway, a node per path (`h2`, its
  endpoint in `--mono`, regular weight), under it a list with one row per model and instance.
  No card round it: the window is the frame. The legend stands above; the notes, read once, stand under it.
  - **Row**: name, state, chips, number on the first line; the instance's link with its service, and the speed, on
    the second. 64 px high with a one-line name and no reason; the speed's line keeps its height when empty, so a
    figure moves nothing (narrow, a row with a reason drops the empty line). Under 45rem of the board's own width (a container query) each fact takes its line.
  - **Fold** (brief 135): a path with rows folds behind its name, the cards' disclosure in an `h2` (a `button` with the
    path and `chevron-down`, 28 px high, no box). A path with nothing under it has no button.
    A folded one says, on its node: how many rows in each state (failed first), how many have a note, the sums of the
    node and its rows (serving, chips), and the speeds. It draws one line, which carries its rows' waves.
    **A sum only of figures all known**: one working row with no speed and that phase says none. Token counts are never
    summed. An answer or a frame never folds or unfolds a path, a fault included: the folded node says it.
    One button in the bar folds or opens every path, "Collapse all" while any is open, else "Expand all": the bar does
    not scroll, and two buttons would not fit its one row at 960 px. The price is two clicks to open all when some are folded.
  - **Token counts** (brief 134): on the speed's line, only while the engine works on one request in that phase; no
    percentage, no time left. Reading and answering at once, the count leaves out "tokens", so both figures fit the
    speed's columns on one line. A figure that comes or goes changes no width in the row: no margin or column depends on it.
  - **Chips**: a count above 0 with an icon and a word: in (right arrow), out (left arrow), working (ring), waiting
    (two bars). Colour is never alone; the same four are the legend above the board,
    absent with the speed note against a gateway that sends no numbers.
  - **Lines**: one `aria-hidden` svg behind the boxes, a path per node and per row that a request can reach; dashed
    `--warning` while something waits, 4 px while something works. The words say all of it.
  - **Waves**: a request on its way to the engine is an `--accent` wave on one side of its line, an answer on its way back a `--success`
    one on the other, each with arrowheads its own way, wider with more than one; what came and went between two frames is one
    pulse, a short taller stretch that crosses the line in 1.1 s. A working row has a breathing ring and no direction. Motion: section 5.1.
  - **A number exists only while the stream is held**: 3 s after it is lost, and at once with Live updates Off, the
    numbers, chips and speeds go. Never a 0, a dash or a frozen figure in place of an unknown one.
  - A path no model answers is its box alone, with the distances of a folded one and no sentence (user, 2026-12-25). When the gateway
    does not say which paths its models answer, the models stand under "Paths not known".
  - **Links** to an instance or a profile open in a new tab (the `external-link` icon and "(opens in a new tab)" in the name): in a
    window of its own they would put the whole app in the tree's place.
  - **The session ends under a tree**: the tree and its scroll place stay, the numbers go at once, and the strip asks to sign in again.
    An answer or a frame never moves the scroll place.
  - The board is no live region; what is said is the stream's fault, the stale line and an availability change.
- **Restart offer** (a write that a running instance only applies at its next start: brief 16 17d):
  right after the status line that names the instances, one secondary button "Restart `<name>`"
  (`rotate-cw`) per instance, then its own status line and alert (Action feedback). It appears without
  moving the focus, hides at an edit (an undo brings back its remaining buttons), is gone at the next
  write it belongs to, and restarts nothing by itself.
  A sent restart takes its button away and its name out of the restart sentence, the focus going to the
  next button, else the previous; after the last, the sentence is empty and one plain paragraph
  (`tabindex="-1"`, no live role) says who is restarting and takes the focus, until the next edit or
  write; each instance's name in that sentence, and in the status line's sent words, is a link to its page
  (brief 118). A failed restart keeps its button and the sentence (brief 56).
  A save that leaves clients unable to reach a model until the restart (a configuration's rename, brief
  110) asks first instead: a Confirm in place under the Save bar's buttons naming the running instances,
  verb "Save and restart" (`.primary`); its OK is the go-ahead, so the page sends the save and then each
  asked restart, one after another, with no button for them; a restart that fails gets its offer button,
  and an instance the answer names but the question did not gets the plain offer.
  That chain is a write in progress: Save and Discard are off until it ends (no tip, as for a running save),
  and it sends every asked restart even if the page is left meanwhile (brief 118).
  The instance page has no offer: its sections' "restart it to apply" lines go empty, silently and with
  no focus move, when a Start, Stop or Restart of its head is sent (2xx) after them (brief 56 RO.13 to
  RO.16).
- **Settings not applied** (brief 30): a write that landed while an instance keeps its old settings is
  a warning, never `--danger`, which says refused and nothing written. The bar's status keeps its
  "Saved" words in `--warning`, and one Notice (`triangle-alert`, `role="alert"` on its box) names the
  instances, each a link to its page, where the Notice gives the reason and a link to its instance
  profile. A bar never holds the reason: at 320x900 px and 100 % text it stays within half the
  viewport, so the fields to fix stay in sight. Outside a bar the Notice holds the whole reason under
  the section's status line.
  When the save changed a configuration's model (brief 128), the notice adds that the old model stays even
  after a restart, the instance gets no Restart button, and the reason stands under the Model profile field.

### 5.3 React patterns

The fe is on React 19.3.1 (`fe/package.json`). User direction (2026-11-21): use what React offers
for a better UX. Each feature below has one job; the a11y rules of this guide win over all of them.

- **`useOptimistic`** (a write's result shown at once): a write whose result is obvious, such as a
  tag chip added or removed, shows that result as soon as the user acts. The real list moves only
  on success, so a refusal puts back the earlier state by itself. Writes stay one at a time.
  Called inside an Action or `startTransition`
  ([react.dev](https://react.dev/reference/react/useOptimistic)). It does not fit when focus must move in the same flush as the change
  and as the answer (a chip removed takes focus to its neighbour, a refused one gives it back): its
  value ends with the transition, a task later, so there plain state with a rollback to the last
  saved value does the job (brief 15 C1 review).
- **`useTransition` / `useActionState`** (the pending state of a write): `isPending` replaces a
  hand-written "saving" flag where that simplifies the code. `useActionState` runs its calls one
  after another, and a reducer that throws cancels the queue, so return the refusal as state
  ([useActionState](https://react.dev/reference/react/useActionState),
  [useTransition](https://react.dev/reference/react/useTransition)). The visible states stay as in
  Action feedback: buttons `aria-disabled`, never `disabled`.
- **`useDeferredValue`** (filtering as the user types: C2's suggestions, the Models filter): the
  input follows every key and the list catches up. It is not a debounce, and it helps only when the
  list is `memo`ized ([react.dev](https://react.dev/reference/react/useDeferredValue)).
- **`createPortal`** (an overlay an ancestor would clip or stack under: `overflow: hidden` or a
  stacking context): events still bubble through the React tree, but focus does not follow the DOM
  move, so the overlay owns its focus rules
  ([react.dev](https://react.dev/reference/react-dom/createPortal)). It is not used where no ancestor
  clips: brief 15's hover pill stays absolute inside its chip. Also for a Dialog holding its own `form`
  whose host sits inside a `form` (brief 38: HTML allows no `form` inside a `form`); React still bubbles
  the portal's `submit` to the host's form, so the dialog's handler stops it.
- **When not to use them**: never for a second status or alert region (each field keeps its one
  `role="status"` and one `role="alert"`, written once per result); never where they would move focus
  differently from the brief (an optimistic removal moves focus at once as decision 5 says, and a
  refusal puts it back on the restored chip's x); never for a write whose result the user cannot
  predict (the Server save keeps its save bar and Restart offer).

## 6. States every page defines

A brief lists each of these for its page, with the text key; a page cannot ship one undefined.

| State | What shows | Announced |
|---|---|---|
| Loading | the page's loading text (e.g. `server-loading`) as `role="status"`, visually hidden, at once; after 300 ms a Skeleton of the page's shape (brief 17 U17a). A part the page reads after it shows, without holding the page's skeleton for it (the node's engine probe, brief 70 MT.7), has the same loading of its own while that read is open: its failure text shows only once the read has failed, never while it is pending (the brief 70 review found "could not be read" for the whole cold probe) | yes, politely ([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)) |
| Empty | a Message saying what is missing and, when one exists, what to do | no |
| Error by key | one Message per error key the route can answer (section 7, "Errors from the API"); a reply with no valid key, a malformed body or a network failure is `failed`. Never the reply's raw body | no on load; `role="alert"` after an action |
| Signed out | the sign-in form in place of the page (section 3) | focus to its heading |
| Not authorized | 403 (the manager refused): read, its Message in place of the content; write, the form-level error in the save bar | after an action |
| Unsaved changes | save bar status "You have unsaved changes."; Save and Discard enabled; leaving asks in a Dialog | the status line |
| Saving | Save shows "Saving…" and is `aria-disabled`; controls stay editable but a second Save is ignored | the status line |
| Saved | status "Saved." or "Saved: restart llama-server to apply." while it runs | the status line |
| Action running | the action's status line ("Starting llama-server…"), its buttons `aria-disabled` until the state settles or a minute passes | the status line |
| Live state | the state badge re-read every 5 s, counted from the previous answer, while its page is open (the Overview's tiles too, counted from the last answer of the shared list whoever asked for it, 1 s while an engine switch is listed: brief 131); a failed read keeps the last state, and a failed read that ends 15 s or more after the last good answer shows the Stale state line (5.2, brief 63) until the next good answer. Only a read that leaves the session's idle deadline may be polled (a read that renews it, such as `GET /api/settings`, would keep an idle tab signed in): without one, the page follows the state only after its own action. A new poll pauses while the tab is hidden and reads at once on its return (the instance page's idle poll predates this rule; of the three windows of their own the log's stream is no poll and goes on while hidden, brief 129, the metric's and the speed's polls stop, briefs 130 and 136, and the traffic's poll and stream stop, but not its renewal of the session, brief 134; **the session** is kept by a log window that follows and by the traffic window with Live updates On, hidden too, which reads the gateway's log every 5 minutes for that alone; no poll keeps it, the metric's and the speed's windows included), pauses while the page's own action runs, and signs out on 401 or 403 when the page holds no unsaved edit (Settings > Gateway, brief 59; the traffic window keeps its tree on a 401 and asks to sign in, brief 134); while it holds one, the poll stops and changes nothing, and the next save meets the 401 with its Sign in (brief 68 GQ.10); where the only edit is a form opened in place (the Overview's New instance), a 401 is a failed read like any other and the poll goes on until the form closes (brief 131). Figures polled beside other content (not a state badge: the node page, the instance page's speeds, the metric, speed and traffic windows, briefs 70, 130, 134, 136 and 138) also have a **Live updates** Switch, On at each arrival, that stops the poll ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)) | the badge no (not a live region); the Stale state line once per stale period, politely; a settled change the poll sees (a new pair of setting and settled state, never a transitional word, never on every tick) may be said once in the page's existing status line (brief 59 GL.5) |
| Refused by a check | client check: each field's error, focus on the first invalid field, status "Not saved: correct the marked fields."; server refusal: its text beside the field it names, or in the save bar when it names none | `role="alert"` in the save bar |

## 7. Wording

- Every text is a key in `fe/src/strings/en_US.json`, used through `t(key, ...args)`; `{N}`
  placeholders by position. Not text, so not in the file: numbers, units, acronyms, paths, flag and
  INI key names, engine names, values from the server ("Key conventions" in `AGENTS.md`).
- Each key is used by the code and each used key exists (`fe/src/strings.test.ts`), so a slice adds
  exactly the keys it uses.
- English. **No em-dashes**, anywhere: in texts, briefs and this guide (`AGENTS.md`). Use `:`, `;`,
  `,` or parentheses.
- Reuse the GUI's text (`crates/core/strings/en_US.toml`) for the same thing; change it only where it
  is wrong on the web (it names a GUI tab, a local file, the browser's machine) and say so in the brief.
- Key names: `<area>-<thing>` (`server-port`, `server-port-hint`).
- **True on every OS** (brief 139): a text names no command, path or service manager of one system
  (`journalctl`, `systemctl`, `/etc`). For a reason that is in a log it names the web UI's own log link by
  its label: the gateway's when the gateway ran and failed, the web service's when the service manager
  refused the job (502 `client-service-failed`). Only where the facts differ does a text name both systems,
  or the row say which one it is (brief 125).
- **Configuration, not Shadow** (user, 2026-12-16): the UI calls an entry of an instance profile that
  serves a model profile a "configuration" ("1 configuration", "Add another configuration", "Configurations"
  column and section). The design term Shadow stays in `ARCHITECTURE.md`, the code, the key names
  (`instance-profile-shadow-*`) and the briefs; only the English values say configuration (brief 90b).
  The model profile is the "model" or "model profile", the template; never call it a configuration.
- **Which name clients select** (brief 91): the configuration's, never the model profile's. A model profile's name labels the template in lists; a text about clients and names speaks of the configuration's name, and a model profile rename carries no warning and no restart.
- **Several profile names are a list, never a joined string** (briefs 112, 113): a name may hold `, `,
  so two or more names show as a `ul` that keeps its disc markers, one name per item, after a sentence that introduces them ("used by
  these model profiles:"); one name stays in its sentence. Inside a `label` (phrasing content only) the list
  goes right after the label and is the control's `aria-describedby`.
- **Errors from the API** arrive as `{"key": "<strings key>", "args": [...]}`, the key reusing the
  configurator's where a check exists (bff contract). The fe shows the text of `api-<key>` filled with
  `args` by position, its English copied from `crates/core/strings/en_US.toml` (or `cli.toml`) so the
  web and the GUI say the same thing. A placeholder the page can resolve from what it sent it
  resolves there, never from the reply: `instance-profile-model-listed`'s `{0}` is the model the
  form sent, the names store's name of it or the raw id when it lacks it
  (`names.nameOf('model', model) ?? model`), since the wire's args are `[<profile id>, <model id>]`
  and `args[0]` is the page's own profile (the S25 screenshot's bug); the page decides this, as
  `no-instance-profile-model` already does. The key picks the message, never the status, except
  401 (sign in). A refusal (422, a check that failed) with a key the fe does not know shows `api-other`
  with the key as its value: better a diagnostic than nothing. Any other reply with an unknown key or
  no valid key, a malformed body or a network failure is `failed`. Every request has a time
  limit (15 s for a `GET`, 120 s for any other method; reasons in `fe/briefs/01-server.md` 4.8;
  40 s for `GET /api/node/devices`, whose cold probe takes up to 35 s: brief 14 GD1.3): a
  request that runs out is aborted and is that call's network failure, unless its brief says
  otherwise (a save that times out may have been written: 47d there).
- One refusal key has one text on every page that can meet it: word it for the rule, not for the
  page (the `*-port-in-use` texts say "nothing else may share it", brief 57, not "an instance"), so
  no page needs a copy of its own.
- A copied `api-*` text that says what happened but not what to do gets one sentence appended with
  the fix, when the fix is known and the web can do it
  ([3.3.3 Error Suggestion](https://www.w3.org/TR/WCAG22/#error-suggestion)); the brief says so as a
  difference from the GUI (first: `api-model-profile-over-memory`, `fe/briefs/11-resource-refusals.md`).
  Figures from the server are shown as sent, in the unit the API names (MiB), never converted. One
  exception: an editable duration whose bounds span minutes to hours is typed and shown in minutes
  when the conversion is exact for every value the page sends; a loaded value that minutes cannot
  show exactly is shown rounded with its exact figure in a line under the field, and is not sent
  unless the user changes it (`fe/briefs/75-affinity-ttl.md`, 75 AT.4).
- A command the user is to type (`pai node set web-listen <address>`) is shown in `code.mono` and never
  breaks inside a word: each word before the argument is a `span.command-word` (`white-space: nowrap`),
  since a hyphen is a line-break opportunity of its own (UAX #14, class HY) and `web-` / `listen` reads
  as two words; the argument breaks after each `:` and `]` (a `<wbr>`, which adds no character to a
  copy, measured in Chromium's clipboard, LO2b review) and keeps `overflow-wrap: anywhere` as the last
  resort. Never a non-breaking hyphen (U+2011): it would be pasted into the shell. The command follows the
  sentence's colon, rendered by the same component, not written into the string (brief 64 LO.8, LO.9);
  in a Notice it sits on a block line of its own under the sentence (`flex-basis: 100%`), starting under
  the icon, while the sentence stays beside the icon (`flex: 1 1 0; min-width: 0` on the sentence's span:
  in a wrapping Notice a text item with no basis drops under the icon and leaves it alone on the first
  line, measured in the LO2b review).
- Messages say what happened and what to do, in one or two sentences. Buttons are verbs ("Save
  changes", "Sign in"). Labels in sentence case, as in the GUI.

## 8. Accessibility checklist

WCAG 2.2 level AA is the floor ([WCAG 2.2](https://www.w3.org/TR/WCAG22/)). Every brief maps its
requirements to these.

| Rule | Criterion |
|---|---|
| Every control has a visible label that is also its accessible name, or contains it at the start | [1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships), [2.5.3 Label in Name](https://www.w3.org/TR/WCAG22/#label-in-name), [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions), [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value) |
| Headings in order: `h1` page, `h2` page section, `h3` card, `h4` group inside a card | [1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships), [2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels) |
| Everything works with the keyboard alone, in DOM order, no trap | [2.1.1](https://www.w3.org/TR/WCAG22/#keyboard), [2.1.2](https://www.w3.org/TR/WCAG22/#no-keyboard-trap), [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order) |
| No single-character shortcuts **(preference: none at all; Ctrl+S is not taken over either)** | [2.1.4](https://www.w3.org/TR/WCAG22/#character-key-shortcuts) |
| Changing a control never submits or navigates by itself (the save bar does); a Switch writes its own state at once, which is no change of context | [3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input) |
| Async results (loading, saved, refused, started) in a live region; errors after an action as `role="alert"` | [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages) |
| Errors named in text beside the field, with a suggestion | [3.3.1](https://www.w3.org/TR/WCAG22/#error-identification), [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion) |
| Contrast and focus per section 5.1; state never by colour alone | [1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color), [1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum), [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast), [2.4.7](https://www.w3.org/TR/WCAG22/#focus-visible) |
| The nav, header, user name and Sign out sit in the same place and order on every page | [3.2.3](https://www.w3.org/TR/WCAG22/#consistent-navigation), [3.2.4](https://www.w3.org/TR/WCAG22/#consistent-identification) |
| A session that ends keeps the user's edits; nothing asks for the same data twice | [3.3.7 Redundant Entry](https://www.w3.org/TR/WCAG22/#redundant-entry) |

## 9. Tests (for the tester)

- Vitest + Testing Library in jsdom, `fetch` stubbed by URL and method; no bff runs.
- Query by role and accessible name, with names taken from `en_US.json` through `t()` (as
  `fe/src/Instances.test.tsx` does), never by CSS class or test id.
- Failure paths first: each error key, a malformed reply, a network failure.
- Layout, colour and contrast are not tested in jsdom; the designer's review checks them in the code.
