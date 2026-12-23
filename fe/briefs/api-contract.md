# The bff API the web UI is built against

The contract between `fe/` and `pai-bff` for slice 1 (the shell, sign-in and the Server page of one
instance: [01-server.md](01-server.md)). The fe is tested against these shapes with mocked replies;
the bff side is scheduled by the coordinator of `crates/`. A route marked **proposed** does not
exist yet. Change this file first when a shape changes.

## Rules for every route

- Everything is under `/api/`, JSON in and out.
- **Errors** are `{"key": "<strings key>", "args": [...]}` with a non-2xx status. The key is a
  configurator strings key where a check already exists (the refusals of `pai-core`
  `server_cfg::check` and `checks.rs`). The fe shows it as its own string `api-<key>`,
  filling `{N}` from `args`; a key it does not know, a malformed body or a network failure is shown
  as one generic failure. The one exception: a 422 with a key the fe does not know is shown as a
  refused value without its reason (`api-other`), since the status already says a check refused it.
- **401** means not signed in (no session, or it ended), on any route that needs one.
- **Without a session** (from 2026-11-19; the bff follows the fe slice, `fe/briefs/09-signin-only.md`):
  no route but the static web UI and `POST`, `GET` and `DELETE /api/session` answers without a
  session; every other route answers 401 `session-required`, never 403. `GET /api/version`,
  `GET /api/instances`, `GET /api/instances/{id}/boot` and `GET /api/downloads` (CM6, a poll) do not
  move the idle deadline. Until the bff follows, the first three still answer without a session, as
  the lines below say; the fe never sends them before a sign-in.
- **403** `client-not-authorized` means the manager refused the call for this user, on a route that
  acts for the signed-in user; the session lives on. No served route sends it today (since bff slice
  9e every refusal of the user ends the session, below); the fe keeps handling it. On `GET /api/instances` and `GET .../boot`
  (no sign-in needed until the bff follows 2026-11-19's rule, above) the same key comes with **502**: there the manager refused
  the bff itself, not a user.
- **403** `session-not-administrator` on any route but `POST /api/session` (served since bff slice 9e, 5f0d405, on `GET .../server`, the three verbs and `PUT .../boot`; on `PUT .../server` since eff112d; on `GET /api/profiles/model`, `PUT /api/profiles/model/{id}/enabled`, `GET /api/profiles/model/{id}` and `PUT /api/profiles/model/{id}` since they were served, 257147e, 3a63244, 36a892d, 3eb24b2, and on the document routes that replace the last two; S1 of
  [01-server.md](01-server.md)): the manager refused the session's user, who is no longer a member
  of `pai`, and the bff has **ended that session** at once (user, 2026-11-16: removed from `pai`, the
  session ends). The next request with the cookie answers 401; no `Set-Cookie` clears it. The bff
  sends this key exactly when it ends a session on a refusal, and `client-not-authorized` only when
  the session lives on, so the fe needs no second read of `GET /api/session` to tell them apart.
  Where: `crates/bff/src/server.rs` `read` and `save_failure`, `control.rs` `action_failure`,
  `presets.rs` `read_answer` and `switch_failure`. The reads
  `GET /api/instances` and `GET .../boot` keep 502 `client-not-authorized`.
- **The guard's keys**, each 403 or 413 with `args: []` (`crates/bff/src/origin.rs`); the 403s are
  answered before any session is looked at, the 413 by the write's handler after its session check
  (no session is 401 whatever the body): `request-cross-origin` (a write whose `Origin` or `Sec-Fetch-Site`
  is not this bff), `request-bad-host` (a `Host` that is not `localhost`, `127.x.x.x` or `[::1]`),
  `payload-too-large` (413, a body over 64 KiB). The fe's own requests never get them: the guard
  stands in front of `/` and `/assets/*` too, so a page opened under another name never loads, and
  the fe's bodies are a few dozen bytes. The fe shows them as the generic failure of the place.
- **Idle deadline**: every request with a valid session moves it, except the reads
  `GET /api/version`, `GET /api/instances` and `GET /api/instances/{id}/boot` (from 2026-11-19; until then the first is not listed); the `POST`s and `PUT`s move it.
- **The fe picks its message by the key, never by the status**, apart from 401 (sign in).
- **503** `client-unavailable` means no manager to reach or no answer in time.
- **Writes and their time limit** (the server save and the model profile switch since 594e15e, the model
  profile save since 3eb24b2, which gives its read 5 s and the whole save 15 s, and the four association
  routes since 2d9a4c8 until IP4f retired them, every other write since 57666cb): the manager's calls of a
  write get **15 s** (`lib.rs` `WRITE_TIMEOUT`), the three verbs, the boot write, the tags write and
  the label write included; reads, the boot read among them, keep **5 s** (`MANAGER_TIMEOUT`).
  503 `client-unavailable` only while no write was asked; **504 `client-timeout`** once one was
  sent and its outcome is unknown (the limit ran out, or the manager was lost after the hand-over),
  the session kept (since d1f3375 and 57666cb on the single-call writes: the model and server profile
  create and delete, the instance create and removal, the verbs, the boot write, the tags write); a write that **landed** whose following read (the status, the
  switch's read-back) is slow or fails answers **200 with `running: true`**, never 504
  (`server.rs` `WriteState`, `TimedOut`).
  The four association routes never answered 504: a manager that outlived the limit, before or after
  a write, was 503 `client-unavailable` (`crates/bff/src/instance_profiles.rs`, gone with IP4f).
- **`running` is a list (IP4e, served)**: every write that re-renders answers
  `{"running": [<instance id>…], "notConverged": [{"instance", "key", "args"}…]}`, the model and
  server profile saves among them (they answered a `running: bool` until IP4e), so a reader tests
  `running.length`: an empty array is truthy in JavaScript. The detail is in "IP4: the instance profile routes", below.
- **404** `client-no-instance` means the instance id does not exist.
- **404** `unknown-route` (JSON, `args: []`, LO1): any path under `/api/` no route serves, for any method, with no
  sign-in and no manager call. Any other unknown path is a bare 404 with no body.
- The session is an HttpOnly cookie set by the bff; the fe never reads it.

## Routes

| Route | Who | Slice | Success |
| --- | --- | --- | --- |
| `GET /api/version` | signed in | exists; `name`, `os` AN4, served (e52480d) | `{"version", "name", "os"}` |
| `GET /api/node` | signed in | 13; `os`, `vulkan`, `gpus`, `nodeInfo` AN4, served (e52480d) | `{"name", "api", "version", "engines", "os", "vulkan", "gpus"}` (+ `nodeInfo` on a manager failure); `memory`, `memoryReason`, `memoryReadAt` LM4, dropped by M7 (1528e692) |
| `GET /api/node/devices` | signed in | GD (bff slice G2, served 66b2bb3), `ramMib`/`cpuThreads` served (a1a3458) | `{"probedAt", "ramMib", "cpuThreads", "devices"}` |
| `GET /api/settings` | signed in | NS3 (bff), the manager's `NodeSettings` as the bff itself | `node_settings_json`: `settings`, an object keyed by setting id (`web.listen`, `gateway.listen`, `node.engine-ports`, `node.models-dir`, `web.session-idle`), each `{value, effective, reason, default}` (`default` the text of the value the node uses when its file says nothing, added by the bff in `settings_json`), the `web.listen` and `gateway.listen` rows also `bind` (the file's `Bind`, `null` without one), `port`, `legacy` (the `Listen` literal while the file holds no `Bind`, else `null`), `revision` (the `expected` of a save, `null` without those lines) and `urls`, the `node.models-dir` row on Windows also `"windows": true` (absent elsewhere, brief 125), then `gateway` (`installed`, `enabled`, `state`, `open`) and `gatewaySource`; 503 `client-unavailable`, 502 `client-other`. While the gateway is installed `settings` also holds `gateway`, whose members include the switching figures `switchStay`, `switchIdle`, `switchCooling`, `switchClose`, `switchStop`, `switchStart`, `switchWait`, `switchHeld` and `switchRetryAfter`, each `{value, effective}` (`value` `null` without a line); `PUT /api/settings/gateway` takes each as a whole number or `null`, and answers 422 `gateway-switch-invalid` `[member, lowest, highest, given]`, `field` the member. `PUT /api/settings/node.models-dir` on Windows also answers 422 `node-models-dir-not-local` `[value]`, `node-models-dir-link` `[value, real path]` and `node-models-dir-services-no-read` `[folder]` (brief 125). The row `web.session-idle` is the session's idle limit in whole minutes (`bff.ini` `[Bff] SessionIdle`, default `30`, 15 to 1440), absent with an older manager; a refused line has `effective` `30` and the `reason` `session-idle-invalid` `[given, 15, 1440]`. `PUT /api/settings/web.session-idle` takes the minutes or `""` (the default) with the row's `value` (`""` for none) as `expected`, answers 204, counts at once with no restart, and refuses with 422 `session-idle-invalid` `[given, 15, 1440]`, `field` `web.session-idle` |
| `GET /api/gateway/routes` | signed in | GS111b1 (bff, served f75b74a9), the gateway's routing synopsis joined with the manager's instances; a peeked read | `{"paths": [{"path", "endpoints", "models": [{"name", "available", "instances": [{"id", "engine", "label", "port", "state", "health", "listed", "routed"}]}]}]}`, each path also `answeredByGateway` (`["/v1/models"]`), each instance also `endpoints` (the paths it answers, or `null` when not known) and `service` (its system service's name), `state` in the instance list's words, `health` `up`, `down` or `unknown`; 401 `session-required`, 503 `gateway-unreachable` (no socket, late, or not ready), 502 `client-other`, the manager's errors as `GET /api/instances` (503 `client-unavailable`, 502 `client-not-authorized`), 422 `gateway-not-installed` on Windows: [crates/bff/README.md](../../crates/bff/README.md#the-gateway-routing-synopsis) |
| `GET /api/gateway/traffic` | signed in | LT3 (bff), the gateway's live traffic as `text/event-stream`; a peeked read that never renews the session and ends with it and at the bff's stop | `event: traffic` with `{"traffic": [{"path", "model", "engine", "id", "queued", "receiving", "held", "reading", "working", "answering", "sent", "answered"}], "engines": [{"engine", "id", "model", "readingRate", "answeringRate", "lastReadingRate", "lastAnsweringRate", "promptRead", "promptTotal", "written"}]}` (the last three whole numbers, `null` unless the engine reads, or writes, exactly one request of the model; `promptRead` includes the cached part, `promptTotal` from Strata only; `engines` `null` when the gateway gives no speeds; `model`, `engine`, `id` `null` while not known), newest frame only, a comment at each heartbeat; before the stream: 401 `session-required`, 429 `gateway-traffic-full` (4 streams a session, counted with the log streams, 8 a bff), 503 `gateway-unreachable`, 422 `gateway-traffic-unsupported` (an older gateway) or `gateway-not-installed` (Windows), 502 `client-other` |
| `GET /api/gateway/speeds?range=<r>[&config=<id>][&instance=<id>][&poll=1]` | signed in | SH11e (bff), the live points of each configuration, made by the observer from the journals when asked; `r` one of `5m`, `1h`, `4h`, `24h`, `7d`, `30d`, `1y`, `config` required past `5m`; a read that renews the session, `poll=1` one that does not | at `5m`: `{"range": "5m", "step": 5, "start", "configurations": [{"config", "name", "engine", "instances", "current", "use", "untimed": 0, "average": null, "marks": [], "prefill", "generation"}], "unread"}`, each array 60 places, oldest first, `null` or `{"t", "rate", "context": null}` (`rate` tokens per second of one request; `start` and `t` Unix seconds), every configuration with a point or named by the newest run of an instance (with `instance=`, only those with a point of it or with it in `current`); `current` the ids of the instances whose newest run reports its own answers and serves it, `use` `"text"`, `"embedding"`, `"rerank"` or `null`; `unread` the ids of the instances whose speeds are not being recorded (`[]` when none; with `instance=`, that id or nothing), at every range; past `5m` (SH4 and SH7, the observer's store; `step` and `start` of the range, 720 places at `1h`, `4h`, `24h` and `30d`, 672 at `7d`, 366 at `1y`, the last the step still filling): the same shape with `untimed` the range's, `average` `{"prefill", "generation"}` each `{"rate", "context"}` or `null`, points with `context`, and `marks` `[{"t", "instance", "kind": "settings" or "version", "version", "before", "after"}]` (newest first, `version` `null` for `settings`; `before` and `after` (SH10) are the answers of the mark's instance from the change before to this one and from this one to the next, or to now, not cut at the range, each `{"answers", "prefill", "generation"}` with the phases `{"rate", "context"}` or `null`, both `null` under 20 answers; a side is `null` whole, or absent from an older bff, when its sums are not known); only the configuration asked, none when it has no series; 503 `metrics-unavailable` (the observer does not answer, and always on Windows), 403 `session-not-administrator` ending the session; 401 `session-required`, 400 `metrics-bad-range` or `metrics-bad-series`, 502 `client-other` (at `5m` also a journal the observer could not read) |
| `GET /api/gateway/speeds/configurations` | signed in | SH4 (bff), what the history holds to choose from; a read that renews the session | `{"configurations": [{"config", "name", "engine", "instances", "first", "last"}], "unread"}` (`unread` as at `/api/gateway/speeds`; `first` and `last` Unix seconds of the first and last answer kept); 401 `session-required`, 403 `session-not-administrator` ending the session, 502 `client-other`, 503 `metrics-unavailable` |
| `GET /api/instances` | anyone | 1a, changed; T1 served (bff slices 11, 12); `boot` 13; `removable` 16, served (e262708); `label` IL2, served (5ec6cf8); `instanceProfile`, `hostname`, `converged`, `reason`, `pendingRestart` IP4d, served (870fa961), IP8 (c828957d); `warning` DW5 (9fee209e), retired by CM8a (6bed1b97) | `[{"id", "label", "engine", "serverProfile", "state", "port", "tags", "instanceTags", "boot", "removable", "instanceProfile", "hostname", "converged", "reason", "pendingRestart"}]` |
| `GET /api/session` | anyone | 1a | 200 `{"user"}`, or 401 |
| `POST /api/session` | administrator (`pai` group) | 1a | 200 `{"user"}` and the cookie |
| `DELETE /api/session` | signed in | 1a, served | 204 |
| `GET /api/instances/{id}/server` | administrator | 1a, served; the fe stopped calling it in slice 17 (it reads `/api/profiles/server/{id}` from 17a) | the server document below |
| `PUT /api/instances/{id}/server` | administrator (`configure`) | 1b, served (8); the fe stopped calling it in slice 17 | `{"revision", "running"}` (`running` a bool: this save answers no list) |
| `POST /api/instances/{id}/start`, `/stop`, `/restart` | administrator | 1c, served (9a); 409 `instance-no-model-profiles` 16, served (e262708) | 204 |
| `GET /api/instances/{id}/boot` | anyone | 1c, served (9a) | `{"enabled"}` |
| `PUT /api/instances/{id}/boot` | administrator (`configure`) | 1c, served (9a) | `{"enabled"}` |
| `PUT /api/instances/{id}/tags` | administrator (`configure`) | T1, served (bff slice 12) | 204 |
| `PUT /api/instances/{id}/label` | administrator (`configure`) | IL2, served (5ec6cf8) | 204 |
| `GET /api/engines` | administrator | served (98.B1, 12b22b0e) | `[{"id", "name", "version", "backends": [{"name", "version"}]}]` |
| `GET /api/profiles/model` | administrator | 2a, 2b, served (257147e); `assignments` 15, gone with IP4f; `usedBy` IP4e, served (IP8, c828957d); `tags` MT2 | `[{"id", "name", "model", "usedBy", "tags", "engines"}]`, one row per profile ("`GET /api/profiles/model`", below) |
| `GET /api/profiles/model/{id}/document` | signed in | NB7, served (91a76b8e) | the document: `{"id", "name", "values", "tags", "revision", "usedBy", "shadows", "forms"}` ("NB7", below) |
| `PUT /api/profiles/model/{id}/document` | administrator (`tune`) | NB7, served (91a76b8e) | `{"revision", "running", "notConverged"}` |
| `DELETE /api/profiles/model/{id}/forms/{engine}` | administrator (`tune`) | NB7, served (91a76b8e) | `{"running", "notConverged"}` |
| `PUT /api/profiles/model/{id}/enabled` | administrator (`configure`) | 2c, served (3a63244); `restart` 15; **removed by IP4 (404)** | `{"enabled", "running", "restart"}` |
| `GET /api/profiles/model/{id}` | administrator | 2d, served (36a892d); **retired by NB8c (405)** | none |
| `PUT /api/profiles/model/{id}` | administrator (`tune`) | 2h, served (3eb24b2); **retired by NB8c (405)** | none |
| `POST /api/profiles/model` | administrator (`tune`) | MP2, served (76163d1), its `from` with the route; the form's copy source 22C2 (5d7c6dd9); `name` in place of `id` (V1c, 98081817) | 201 `{"id"}` |
| `GET /api/profiles/names` | signed in | V1e, served (5c6eb0c4) | `{"server", "instance", "model"}`, each `{id: name}` |
| `PUT /api/profiles/{server,instance}/{id}/name` | administrator (`configure`) | V1b, served (98081817) | 204 |
| `PUT /api/profiles/model/{id}/name` | administrator (`configure`) | V1b, served (98081817) | 200 `{"running", "notConverged"}` |
| `DELETE /api/profiles/model/{id}` | administrator (`tune`) | MP2, served (76163d1); IP4f (3a378163) drops the 409 `model-profile-enabled`, the guard reading the pool | 204 |
| `PUT /api/profiles/model/{id}/tags` | administrator (`configure`) | MT2 | 204 |
| `GET /api/profiles/model/{id}/model-info` | administrator | L2, served (e1de6be); `tensors` J1 (6570557) | `{"model", "info", "reason"}`: [crates/bff/README.md](../../crates/bff/README.md#the-model-info) |
| `GET` / `POST /api/profiles/server` | signed in / administrator (`configure`) | 4b, served (b535304); `name` on rows and pages, V1a (05348241); a create by name, V1c (98081817); `usedBy` IP4g, served (d53a3c92); `from` copies a profile, CP2 (1724495d), the form's fieldset CP3 (67b52e46) | `[{"id", "engine", "port", "tags", "instance", "usedBy"}]` / 201 `{"id"}` |
| `GET` / `PUT /api/profiles/server/{id}` | administrator / administrator (`configure`) | 4b, served (b535304); `usedBy` IP4g, served (d53a3c92); the affected answer IP4e | the server document + `usedBy` / `{"revision", "running", "notConverged"}` |
| `DELETE /api/profiles/server/{id}` | administrator (`configure`) | 4b, served (b535304) | 204 |
| `PUT /api/instances/{id}/profiles/server` | administrator (`configure`) | 15, served (2d9a4c8); **removed by IP4 (404)** | `{"running"}` |
| `GET /api/instances/{id}/profiles/model` | administrator | 15, served (2d9a4c8); **removed by IP4 (404)** | `{"all", "profiles": [rows]}` |
| `PUT /api/instances/{id}/profiles/model/{profile}` | administrator (`configure`) | 15, served (2d9a4c8); **removed by IP4 (404)** | `{"effective", "running"}` |
| `PUT /api/instances/{id}/profiles/model` | administrator (`configure`) | 15, served (2d9a4c8); **removed by IP4 (404)** | `{"running"}` |
| `POST /api/instances` | administrator (`configure`) | 16, served (e262708); IP4d's `instanceProfile` body and `{id, port}` answer, served (870fa961) | 201 `{"id", "port"}` |
| `DELETE /api/instances/{id}` | administrator (`configure`) | 16, served (e262708) | 204 |
| `GET` / `POST /api/profiles/instance` | signed in / administrator (`configure`) | IP4c, served (e69b8f98); `name` V1a, V1c (05348241, 98081817); `from` copies a profile, CP2 (1724495d), the form's fieldset CP3 (67b52e46); `carry` picks the copied entries, S20b (f63aacae) | `{"rows": [rows]}` / 201 `{"id"}` |
| `GET` / `DELETE /api/profiles/instance/{p}` | administrator / administrator (`configure`) | IP4c, served (e69b8f98) | `{id, server, models, usedBy, revision}` / 204 |
| `PUT /api/profiles/instance/{p}/server` | administrator (`configure`) | IP4c, served (e69b8f98) | `{"running", "notConverged"}` |
| `POST /api/profiles/instance/{p}/models` | administrator (`tune`) | IP4c, served (e69b8f98); STEP 31 adds `id` and `name` | 201 `{"id", "name", "running", "notConverged"}` |
| `GET` / `PUT /api/profiles/instance/{p}/models/{m}` | administrator / administrator (`tune`) | IP4c, served (e69b8f98) | `{profile, server, model, values, revision}` / `{"revision", "running", "notConverged"}` |
| `DELETE /api/profiles/instance/{p}/models/{m}` | administrator (`tune`) | IP4c, served (e69b8f98) | `{"running", "notConverged"}` |
| `PUT /api/profiles/instance/{p}/models/{m}/enabled` | administrator (`tune`) | STEP 35c, served | `{"running", "notConverged"}`; `{"enabled"}` in, a boolean; `{m}` resolves as the entry routes do; an original entry answers 404 `no-instance-profile-model`; several Shadows named alike 409 `instance-profile-model-several`; a non-boolean body is 400 `instance-profile-malformed` |
| `PUT /api/instances/{id}/profile` | administrator (`configure`) | IP4d, served (870fa961) | `{"running", "notConverged"}` |
| `PUT /api/instances/{id}/address` | administrator (`configure`) | IP4d, served (870fa961) | `{"running", "notConverged"}` |

The four model profile routes were served at `/api/presets...` until 5d54590 (step 4b, below), with
the keys `no-preset-named`, `preset-changed-elsewhere`, `presets-malformed`, `invalid-preset-id`,
`preset-no-model` and `preset-name-taken`; since then the old paths answer the keyed 404 `unknown-route` (JSON, LO1), with no
manager call (`crates/bff/tests/presets.rs`,
`the_old_model_profile_paths_are_the_routers_keyed_404`). Bodies, fields, statuses and `args`
did not change. The fe moved in ec6dbd0. The files are the engine's `models.ini` and
`models.ini.disabled` since 872553d (were `presets.ini`, `presets.ini.disabled`). The bff's `presets.rs`
and its test file of the same name are `model_profiles.rs` and `tests/model_profiles.rs` since d7274f76:
where a line below names `presets.rs`, read that. `models.ini.disabled` is a retired file under the
manager (IP7f, 1724495d): its start merges its sections into `models.ini` and a write of the name is
refused, so the pair is a per-user tree's, where the configurator runs the engine itself (macOS).

### `GET /api/instances`

Today's reply gains `engine` (the engine id, `llama.cpp` today) and its errors move from
`{"error": "unavailable"}` to the common shape: 503 `client-unavailable`, 502
`client-not-authorized`, 502 `client-other` for any other failure, each with empty `args` (the
manager's detail never reaches the body).

**T1 (`fe/briefs/12-instance-tags.md`; bff slices 11 and 12, served).** Each item gains
`port` (number: the configured port of its server profile, 0 when that file is missing), `tags`
(the union shown: the server profile's tags first, then the instance's own, a tag in both kept once
at its first place; `[]` when the manager answers no rows) and **`instanceTags`** (the instance's own
list, for the editor; asked of the bff, not yet in its tests: brief 12 question C1). The fe reads a
missing or mistyped `port` as 0 and a missing or mistyped list as `[]`, never failing the list.

**13 (`fe/briefs/13-node-about.md`; bff slice 13, served).** Each item gains `boot`: `true` or
`false` from the manager's `BootEnabled(id)`, `null` when that one read failed; a failed boot read never
fails or shortens the list. The fe reads anything but a boolean as `null` (no Start at boot row on the
tile). `GET /api/instances/{id}/boot` stays (the instance page, and after a `PUT`). Source:
`ARCHITECTURE.md` "Slice 13's decisions".

**15 (bff slice 15, served at 2d9a4c8).** Each item gains **`serverProfile`**: the server profile name
the record of `instances.ini` carries, as the manager spells it, `null` when the instance's section
names none. It comes from the same `Instances` call as the port and the tags, so a row the manager
**15 (bff slice 15, served at 2d9a4c8).** Each item gains **`serverProfile`**: the server profile name
the record of `instances.ini` carries, as the manager spells it, `null` when the instance's section
names none. It comes from the same `Instances` call as the port and the tags, so a row the manager
does not answer is listed with `null` and never fails the list.

**102 (`fe/briefs/102-strata-instances.md`, 102.B1).** The list holds every `Instances` row, llama.cpp's first
and then Strata's, and **`engine`** is each row's own value: `"llama.cpp"` or `"strata"` (llama.cpp's when the
manager answers no row for the id). A Strata row's id is accepted by the instance write routes and the run verbs;
`GET` and `PUT /api/instances/{id}/server` answer 404 `client-no-instance` for it (its profile is not llama.cpp's
`server@<profile>.ini`, ARCHITECTURE.md "S6d decisions" 5).

**16 (bff slice 16, served at e262708).** Each item gains **`removable`**: `true` for every instance,
`false` for `default`, the id the removal refuses. It is the bff's own rule on the id (`removable` in
`crates/bff/src/instances.rs`), not a manager read, so every row carries a boolean, whatever its
state. The fe offers Remove only where it is true: the removal refuses a running instance and `default`
([below](#as-designed-after-4b), "Instances"; `crates/bff/README.md` "Creating and removing an
instance").

**IL2 (served at 5ec6cf8).** Each item gains **`label`**: the text the node's administrator named this
instance, the `Label` of its `instances.ini` section as the manager wrote it (spaces and tabs of the
ends already off), or `null` when the section carries none and when the manager answers no row for the
instance. It is a name beside the id, nothing the engine reads: the id stays what names the unit
`llama.cpp@<id>` on Linux and the service `llama.cpp_<id>` on Windows, and the instance's own files, and
nothing renames it. The page's rule, brief 16, 17f (not built in `fe/src` yet):
show the label where there is one and the fallback `<engine> :<port>` (`llama.cpp :9931`) where there
is not, the id as the secondary name (the design: `ARCHITECTURE.md` "Instance labels"). Reading it follows
the fe's rule for the other keys of a row, a missing, empty or mistyped `label` reading as `null` and
failing nothing (the pattern today: `serverProfileIn` in `fe/src/Instances.tsx`).

### `GET /api/version` (`name` and `os`: AN4, served e52480d)

Behind a session: 401 `session-required` without one; it asks the manager nothing and does not move the
idle deadline. 200:

    {"version": "2.99.1", "name": "gpu-box",
     "os": {"name": "Ubuntu", "version": "26.04", "kernel": "7.0.0-43-generic"}}

`name` is the host name, as `GET /api/node` answers it; `os` is the machine the bff runs on, read by
the bff itself (os-release's `NAME` and `VERSION_ID`, the kernel release), each field a string or `null`.

### `GET /api/node` (13; the host's facts AN4, served e52480d)

Behind a session: 401 `session-required` without one; it does not move the idle deadline, as
`GET /api/version`. A missing or unreadable version file is left out. 200:

    {"name": "gpu-box", "api": "/api", "version": "2.99.1",
     "engines": [{"engine": "llama.cpp", "version": "1:1.0.0+pai2",
                  "backends": [{"name": "cuda", "version": "13.5.0+nccl.2.32.3"},
                               {"name": "rocm", "version": "10.1.0"},
                               {"name": "vulkan", "version": "1.4.363.1"}]}]}

`name` is the host name (`localhost` when it is empty); `version` is the framework's (the bff's own, as
`GET /api/version`); each engine and backend `version` is a string or `null` (an empty version file);
`engines` is `[]` when none is installed (or a package from before slice 13), `backends` `[]` for a
CPU-only engine, sorted by name; a backend's `name` is the package suffix (`cuda`, `rocm`, `vulkan`),
its display name the fe's string. Read at each request. The fe does not read `api` yet. Source:
`ARCHITECTURE.md` "Slice 13's decisions".

Since AN4 the reply also carries the host's facts, asked of the manager's `NodeInfoAs` as the
signed-in user within 10 s (`ARCHITECTURE.md` "About and node info"):

    "os": {"name": "Ubuntu", "version": "26.04", "kernel": "7.0.0-43-generic"},
    "vulkan": "ok",
    "gpus": [{"pci": "0000:03:00.0", "vendor": "1002", "name": "AMD Radeon AI PRO R9700",
              "driver": "amdgpu", "version": null,
              "vulkan": {"driver": "radv", "info": "Mesa 26.0.8-1ubuntu0.3"}}]

No row carries GPU memory since M7 (1528e692, which dropped LM4's `memory`, `memoryReason` and
`memoryReadAt`): a card's live and past VRAM come only from the observer, `GET /api/node/metrics` and
`GET /api/node/metrics/history`, joined to these rows by `pci` (`crates/bff/README.md` "The node's
metrics").

Every text is a string or `null`; `vulkan` is `ok`, `none` or `failed`; rows in the manager's order, at
most 32, sent as the manager answered them. A row's `version` `null` means the driver module sets no
version (an in-tree driver), `driver` `null` no driver bound; a row's `vulkan` `null` with
`"vulkan": "ok"` means Vulkan did not see that device, its `driver` and `info` both `null` a device
below Vulkan 1.2 without `VK_KHR_driver_properties`; a Vulkan device not joined by bus id is its own
row with `pci`, `driver` and `version` `null`. When the manager is not there or does not answer within
10 s, still 200 with `os`, `vulkan` and `gpus` `null` and `"nodeInfo": {"key": "client-unavailable",
"args": []}`; any other client failure the same with `client-other`; with no failure `nodeInfo` is
absent. The manager refusing the user is 403 `session-not-administrator`, and the session ends.

### `GET /api/node/devices` (GD, bff slice G2, served 66b2bb3; the inventory fields a1a3458)

The host's GPUs for the model profile page's GPU distribution card (`fe/briefs/14-gpu-distribution.md`).
A page read behind a session (moves the idle deadline); the bff asks the manager's `DevicesAs` as the
signed-in user, which runs the engine's `--list-devices` once and caches it until the manager
restarts. 200:

    {"probedAt": "2026-11-20T09:14:03Z", "ramMib": 65536, "cpuThreads": 16,
     "devices": [{"id": "ROCm0", "name": "AMD Radeon AI PRO R9700", "backend": "ROCm",
                  "totalMib": 32624, "freeMib": 32420}]}

Probe order, the CPU left out, duplicate views of one card and integrated GPUs included; `freeMib` is
free memory at the probe, never now (the fe dates it with `probedAt`; no refresh, user 2026-11-20).
`ramMib` is the node's total RAM in whole MiB and `cpuThreads` the logical CPUs its process may use,
read by the manager off the machine it runs on and answered whatever the probe did (a1a3458): the
host's, not the engine's. Each 0 is the node's "no figure", a reading that failed, so the fe shows
nothing for it: never `0 MiB`, never a thread field capped at 0. `{"probedAt": null, "ramMib": <int>,
"cpuThreads": <int>, "devices": []}` when no probe answered; a CPU-only host is `devices: []` with a
time. Errors: 401 `session-required` (manager not asked); 403 `session-not-administrator` (the session
is ended); 503 `client-unavailable` (no manager, or no answer within 35 s, the cold probe's 30 s plus
5); 502 `client-other`. The fe gives this `GET` 40 s, not 15. This is not what the Server form reads
today: its `limits` thread maximum is the web service's own CPU count, and reading `cpuThreads` there
is R5, open work in `PLAN.md`. Source: `ARCHITECTURE.md`, the design block "GPU distribution on the
model profile page" (in "Nodes and instances") and "Resources belong to the server profile",
"(1) The node inventory" (its R1 bullets).

### `GET /api/node/model-files` (M3, served da525bd)

The `.gguf` files under the engine's models folder, for the picker that picks a local model file (M4,
open work in `PLAN.md`). A page read behind a session (moves the idle deadline); the bff asks the
manager's `ModelFilesAs` as the signed-in user, on the read's 5 s. 200:

    {"source": "local", "dir": "/var/lib/llama.cpp/models",
     "files": [{"path": "/var/lib/llama.cpp/models/qwen/qwen-q8_0.gguf",
                "size": 529433600, "shards": 1, "category": "qwen"}],
     "truncated": false, "error": null}

`path` is the full path as the manager's walk spells it, the text a model profile's `model` key carries;
`size` is the bytes of a split model's first shard and `shards` its shard count (1 for a single file);
`category` is the first subfolder under `dir`, `null` for a file sitting in it. The walk is 6 folders
deep, keeps at most 5 000 rows and visits at most 50 000 entries, `truncated` saying rows were dropped;
a dot folder, a non-file and a shard that is not the first are passed by. A `dir` missing, not a folder
or unreadable is a 200 with `files: []` and `"error": {"key": "models-dir-unreadable", "args":
[<dir>]}`: the picker shows an empty list with a text, the call does not fail. Errors: 401
`session-required` (manager not asked); 403 `session-not-administrator` (the session ended); 503
`client-unavailable`; 502 `client-other`. Source: `crates/bff/src/node.rs`,
`crates/manager/src/manager/service.rs` `walk_models_dir`, `crates/bff/tests/node_model_files.rs`.

### `PUT /api/instances/{id}/tags` (T1, served)

Body `{"tags": [string]}`, the instance's own tags in order (`[]` clears them); the server
profile's tags are not touched. 204 with no body. Errors: 401 `session-required`; 403
`session-not-administrator` (the session ended); 404 `client-no-instance`; 422 `{"key":
"server-bad-tags", "args": [reason, list joined by ",", most tags, least chars, most chars], "field":
"tags"}` (`pai-core` `checks::tags_rule`; the reason is an English phrase of the code); 400
`tags-malformed` for a body that is not that shape (the fe never sends one); 503
`client-unavailable`; 504 `client-timeout` (the list handed over, its outcome unknown). Source: `crates/bff/tests/instances.rs` in the bff's working tree.
`ARCHITECTURE.md` (f') names the keys `instance-bad-tags` and `instance-malformed`: brief 12
question C2.

### `PUT /api/instances/{id}/label` (IL2, served at 5ec6cf8)

Body `{"label": string}`: the name of this instance beside its id. The empty text, and a text of
nothing but spaces and tabs, clears it (the manager removes the key, so the page falls back to the
engine and the port). The bff sends the text trimmed of the spaces and tabs of its ends, the same trim
the manager's check applies. 204 with no body. Errors: 401 `session-required` (the session is checked
first: such a body with no session is 401, the manager not connected to); 403
`session-not-administrator` (the session ended); 404 `client-no-instance`; 400
`instance-malformed` for a body that is not that object, a `label` that is not a string, or a body that
is not JSON, the manager not connected to; 422 `{"key": "instance-bad-label", "args": [label],
"field": "label"}` for a text over 64 characters or holding a control character, 422
`{"key": "comment-markers", "args": [label], "field": "label"}` for one holding `;` or `#` (`pai-core`
`checks::instance_label`; the text in `args` is the trimmed one, the one the file would have held); 409
`{"key": "instance-label-taken", "args": [label, other-id]}`, no `field`: the label is another
instance's (the rule is case-insensitive), and a clash between two rows has no control to mark; 503
`client-unavailable`; 504 `client-timeout` (the text handed over, its outcome unknown); 502
`client-service-failed`, 502 `client-other`. A body over 64 KiB is the extractor's 413
`payload-too-large`, after the session check; a body carrying an extra key beside `label` is read as the
label alone. The label is written while the instance runs: nothing the
engine reads changes, nothing restarts. Source: `crates/bff/tests/instance_label.rs`,
`crates/bff/README.md` "The label of an instance", `ARCHITECTURE.md` "Instance labels".

### Turns and the start mark (GW10a; `fe/briefs/127-engine-switching.md` section 3)

- `GET /api/instances` rows gain `group` (the word, or `null`), `startOnRequest` (a boolean, `null` when the
  instance has no row or its manager answers none) and `switching`: `null`, or `{"phase":
  "waiting"|"stopping"|"starting", "target": "<id>", "stopping": ["<id>", ...]}`, the same object on the
  target's row and on each row of `stopping`, which is empty in the phase `starting`.
- `PUT /api/instances/{id}/start-on-request` `{"enabled": <bool>}`: 200 `{"enabled": <bool>}`, read back.
- `PUT /api/instances/{id}/turns` `{"with": ["<id>", ...]}`, the whole set of alternatives, `[]` for
  none: 204. 400 `instance-malformed` for another body, `{id}` itself in `with` or a repeat, the manager
  not connected to; 404 `client-no-instance` for an unknown id; 409 `exclusive-group-boot` `[name, group]`.
- Both writes: administrator (`configure`); 401 `session-required`, 403 `session-not-administrator`
  (the session ended), 400 `instance-malformed`, 404 `client-no-instance`, 409 `instance-rekeying`,
  503 `client-unavailable`, 504 `client-timeout`, 502 `client-service-failed` or `client-other`.
- `GET /api/gateway/routes` instances gain `startable` (false too while a member of its group is up or
  on its way up without the start mark, or with it but serving no model; one on its way down does not count) and `switching` as above.
- `GET /api/gateway/routes` instances gain `config` (SH2), the id of the configuration (the Shadow) serving the model there; omitted when not known.

### The session

- `GET /api/session` answers 404 until the bff has the route; the fe reads any reply but 200 as
  signed out.
- **Only administrators sign in** (user, 2026-11-15): an administrator is a member of the OS group
  `pai` on the server machine. The session reply is `{"user"}`, which is all the bff sends since
  commit 296165f; the fe still accepts a reply that carries `canConfigure` and ignores the field
  (an older bff sent it). The manager still decides
  every request; a refusal of the user ends the session (403 `session-not-administrator`, above).
- `POST /api/session` takes `{"username", "password"}`. Failures:
  - 401 `session-bad-credentials`: the same reply for an unknown user and a wrong password.
  - 403 `session-not-administrator`: the password was right, but the account is not in the `pai`
    group. Answered only after the password check; the 429 limit is checked first.
  - 429 `session-too-many-attempts` with `args: [seconds left]`: after 5 failures for one user from
    one client address within 60 s, or after 10 in 60 s from one client address over every user name
    (401s, 403s and checks in flight together).
  - 503 `session-unavailable`: the bff has no way to check a password (no authenticator, or it
    failed). The bff shipped before the OS login exists answers this to every sign-in.
  - 400 `session-malformed`: a malformed body or an empty user name. The fe checks both fields
    before sending, so it shows this as the generic failure.
- `GET` or `DELETE /api/session` without a valid session is 401 `session-required`; the fe signs
  out whatever a `DELETE` answers.
- A session ends after the idle limit (30 minutes by default, `web.session-idle`) without a request; the next call answers 401.
- The cookie is `HttpOnly`, `SameSite=Strict`, `Path=/`, without `Secure` while the bff is
  loopback only.

### `GET /api/instances/{id}/server`

```json
{
  "revision": "<opaque>",
  "values": { "<INI key>": 8580 | true | "<text>" | null },
  "defaults": { "Port": 0, "ModelsMax": 0, "ModelsMemoryMargin": 0, "OpencodeBaseUrl": "",
                "StateDir": "" },
  "limits": { "Port": [0, 0], "ModelsMax": [0, 0], "ModelsMemoryMargin": [0, 0],
              "Threads": [0, 0], "ThreadsBatch": [0, 0] },
  "interfaces": [{ "value": "", "label": "" }]
}
```

- `values` is keyed by the INI key name, so a refusal's field maps straight to a control. Each
  value is typed JSON: a number for a numeric key (`8580`), `true` or `false` for a switch, a string
  otherwise (`"nccl"`), `null` for an unset key. A save sends them back the same way.
  `Devices` (R2, 3aaa4dc) is a string: the server profile's GPUs in one value, the probe's names in
  the order llama-server's `--device` takes (`"ROCm0,ROCm1"`), or `"none"` for CPU only; `null` is
  the key absent, which is every GPU of the node: these are the cards the memory check measures the
  instances that run this profile against (5fb7b0e).
- `defaults` are computed on the server from the saved file. `StateDir` is the instance's own default,
  never a folder of the bff's account. `ModelsDir` is not in the document: the models folder is the
  node's (`manager.ini`), so neither the read nor the save carries it (brief 29 F3c.1, F3c.2).
- `limits` are `[min, max]`; the thread maximum is the server machine's logical CPU count.
- `interfaces` are the server machine's network interfaces (`net_ifaces::interfaces()`).
- `revision` is opaque (16 lowercase hex digits today: SipHash-2-4 of the whole text under a key the
  bff draws at each start, `crates/bff/src/server.rs` `revision`); the fe sends it back on a save and
  never compares or parses it. It does not survive a bff restart: a form opened before one gets 409
  `server-changed-elsewhere` at its next save, and a Reload (user, 2026-11-16).
- **`withheld`**: a document read without the right to see `OpencodeApiKey` has
  `values.OpencodeApiKey` `null` and `"withheld": ["OpencodeApiKey"]` when the file has a key
  (`withheld` absent or `[]` otherwise). Every web session is an administrator's, so the fe never
  shows a withheld view: a document that withholds the key counts as a failed read
  (`server-load-failed`), so that a save cannot erase the key. It can still arrive while the bff
  reads as itself (until the bff acts for the signed-in user).

### `PUT /api/instances/{id}/server`

Served since bff slice 8 (eff112d; `crates/bff/src/server.rs` `save`, `body_to_file`, `FIELDS`,
`field_of`, `save_failure`). Designed in `ARCHITECTURE.md`, "Saving the server file from the web".
Checked against the fe's `ServerForm.tsx` (`toValues`, `sendSave`) on 2026-11-17: they agree.

- **Request**: `Content-Type: application/json` (any other type, or none, is 400
  `server-malformed`), body at most 64 KiB, `{"revision": <string>, "values": {...}}`. The same-origin
  guard applies (a `PUT` is a write): the browser's own `Origin` and `Sec-Fetch-Site` on a same-origin
  `fetch` pass it.
- **`values`**: the 23 keys of the read, typed as the read gives them, `null` the key unset: numbers
  (whole, within `i32`) for `Port`, `Threads`, `ThreadsBatch`, `ModelsMax`, `ModelsMemoryMargin`,
  `LogVerbosity`; booleans for `CudaDisableGraphs`, `AttnRotDisable`, `RocprofAttach`, `Webui`,
  `WebuiMcpProxy`, `SaveStateOnShutdown`, `MoeCacheDirectIo` (36a, cf299bd3: `null` the unset state), `RocmHostMemoryGtt` (GT1, 074b1a5: `null` is its own state,
  the file naming no key, which is the state the launch exports the GTT pair from);
  `"on"`/`"off"` for `RocblasUseHipblaslt`; a list of strings
  for `Tags`; strings for `Hostname`, `CudaAllreduce`, `StateDir`, `OpencodeBaseUrl`,
  `OpencodeApiKey`, `Devices`. A value of
  another type (a fraction, a numeric string, another word for the tri-state) is 400
  `server-malformed`. **A key absent from `values` is read as `null`: that key is unset in the file**,
  so the fe must send every key at every save. The form does: since a130769 the body is the values the
  read returned with the form's edits over them (`ServerForm.tsx` `merged`, the same merge the dirty
  compare uses), so a Server save keeps `Tags` and `Devices`, the two keys it has no control for
  (pinned by `fe/src/ServerSaveKeys.test.tsx`; at 3aaa4dc the body carried only the 19 of `toValues`
  and a save cleared the other two), and keeps `RocmHostMemoryGtt` the same way, the key having no
  control and no name in the form. The GPUs card is R5, open work in
  [PLAN.md](../../PLAN.md); the GUI's Server tab carries the list with no widget so its save keeps it
  (`server_form.rs`). Unknown keys are ignored. For the three off-by-default switches `null` and
  `false` write the same.
- The bff runs `server_cfg::check` (the number ranges, `LogVerbosity` 0..5, threads 1 to the CPU
  count, `;`/`#` in `StateDir`, `OpencodeBaseUrl`, `OpencodeApiKey`, `Devices`
  **whatever `SaveStateOnShutdown` says**, the shape of every entry of `Devices`
  (`checks::device_list`: an empty entry, an entry with a space, one carrying `=`, `CPU` in any case,
  and `none` beside another name; judged on shape only, never against the node's GPU list, so an id
  the node has no card for is saved and the instance that names it fails to start), `0.0.0.0` alone
  in `Hostname`), normalizes the base URL (a trailing `/` and `/v1` stripped), then the manager runs
  its file checks and the address check again. The marker rule is checked before the list's, so a
  `;` or a `#` anywhere in `Devices` answers `comment-markers`, not `device-bad-name`.
- A blank (empty or spaces only) text is left unset; a blank `StateDir` is written as its commented
  hint, on every OS; the save creates no folder. A `ModelsDir` in the body, of any type or with a
  marker, is unknown and ignored (brief 29 F3c.2): the file it writes has no active `ModelsDir` line.
- `OpencodeApiKey`: a string sets it (as sent, not trimmed), `null` or blank unsets it.
- The file is rendered whole from the values (`server_cfg::render_for`): unknown keys and the file's
  own comments are not kept, as in the GUI's save. The manager writes the text as rendered.
- 200 `{"revision", "running"}`: `revision` is the written file's (the hash of the rendered text),
  the one a `GET` now returns and the next `PUT` must send. `running` is true only when the instance
  is `active` or `activating` (a llama-server already launched with the old file), and true too when
  the status read after a done write failed or outran the time limit (594e15e); `deactivating`,
  `inactive` and `failed` give false.
- 422 `{"key", "args", "field"}`: a refused value; `args` are strings; `field` is the INI key it
  belongs to: `args[0]` for `not-whole-number-in-range` (`[key, value, min, max]`),
  `comment-markers` (`[key]`) and `device-bad-name` (`[key, entry]`, R2: a `Devices` entry the shape
  rule refuses, so the field is `Devices`), `Hostname` for `bind-all-with-others` (`args: []`) and
  `client-unresolvable-host` (`[host]`), `Port` for `client-address-in-use` (`[id]`). For any other
  key of the manager's checks `field` is `args[0]`, or `""` when there are no args. The fit checks
  (`model-profile-over-memory`, `model-profile-device-outside`, `load-on-startup-over-max`,
  `load-on-startup-unlimited`) refuse no save since IP3c: they are rows of the 200's `notConverged`.
- 409 `server-changed-elsewhere`: the revision is stale (the file changed, or the bff restarted,
  since the read), or the manager found the file changed between the bff's read and its write.
  Nothing is written.
- Errors, each `{"key", "args": []}`: 401 `session-required` (checked first); 413
  `payload-too-large`; 400 `server-malformed` (the body's type, JSON or shape); 403
  `session-not-administrator` (the PUT's own read or the write refused: the session is ended); 404
  `client-no-instance`; 503 `client-unavailable` only while the write was never asked (no manager, or
  the time limit ran out in the connect or the read); 504 `client-timeout` only while the sent
  write's own outcome is unknown (a write that landed is the 200 above, whatever follows); 502
  `client-other`; and the guard's 403s. One time limit (15 s, `lib.rs` `WRITE_TIMEOUT`, since
  594e15e) covers the connect, the read, the write with the manager's checks, and the status read.

### Start, stop, restart, boot

- `POST /api/instances/{id}/start`, `/stop` and `/restart` take no body and answer 204 once the
  service manager has accepted the job; the state read just after can still be the previous one, so
  the fe polls `GET /api/instances` (any 2xx counts as accepted). Errors: 401; 403
  `client-not-authorized`; 403 `session-not-administrator` (above: the session ended);
  404 `client-no-instance`; 503 `client-unavailable`; 504 `client-timeout` (the verb handed over,
  not answered within 15 s or the manager lost: the job may have been taken); 502 `client-service-failed` with
  `args: []` when the service manager refused or the unit failed (its message stays in the bff's
  log); 502 `client-other` for anything else.
- **A start or a restart of an instance that serves no model profile** is refused 409
  `instance-no-model-profiles` `[id]`, no `field`, the session living on (served since e262708, bff
  slice 16: `crates/bff/README.md` "The instances from the manager"). The refusal comes before any
  stop, so a refused restart stops nothing, and `/stop` is never refused there. The fe's create leaves
  the new instance with no model profile, so its first Start answers this: the fe sends the user to the
  instance's model profiles first (05j).
- **A long stop** (bff slice 9b, done): with `SaveStateOnShutdown` on, the instance's own stop saves
  the slot snapshots first, up to 300 s (`TimeoutStopSec=300`, `xtask/src/linux/system_files.rs`;
  `RESTART_STOP_WAIT`, `crates/manager/src/manager/windows.rs`). `/stop` and `/restart` still
  answer 204 at once (on Windows `/restart` when the stop is accepted); meanwhile
  `GET /api/instances` reports the instance `deactivating`, then `inactive` (a restart then
  `activating`, `active`). The fe waits for it: 01-server.md S2.
- `GET /api/instances/{id}/boot` answers 200 `{"enabled": <bool>}`. Errors: 503
  `client-unavailable`, 502 `client-not-authorized` (the manager refused the bff itself, like
  `GET /api/instances`; 401 `session-required` without a session from 2026-11-19, above), 404 `client-no-instance`, 502 `client-other`.
- `PUT /api/instances/{id}/boot` takes `{"enabled": <bool>}` and answers 200 `{"enabled"}`, the
  state read back after the write. Errors: 401, 403 `client-not-authorized`, 403
  `session-not-administrator`, 404, 503, 504 `client-timeout`, 502 `client-service-failed` or `client-other`
  (each with `args: []`), 409 `exclusive-group-boot` `[other instance's name, group]` (the page's `api-exclusive-group-boot`), 400 `boot-malformed` for a body that is not `{"enabled": <bool>}` (the fe
  never sends one), 413 `payload-too-large`.
- `GET /api/instances` and `GET /api/instances/{id}/boot` (and from 2026-11-19 `GET /api/version`) do not move a session's idle deadline:
  the fe reads the instances every 5 s while an instance page is open, and an open tab must not
  keep a session alive. The `POST`s and the `PUT` do move it.

### `GET /api/engines`

Served (`crates/bff/README.md`, `GET /api/engines`): one row per installed engine, llama.cpp first,
read from each engine's versions folder (12b22b0e). The fe sends no engine field on a model profile
(a profile's engines are the pools that hold its forms), except on the create of a Strata profile. The refusal key IS served, on the writes that
name an engine: 422 `unknown-engine` `[name]` (`field` `engine`, `crates/core/src/checks.rs`,
`server_profiles.rs`, `instances.rs`). No key in a model profile file names an engine (see `GET /api/profiles/model`).

### `GET /api/profiles/model`

The one model profile list of the Models page ([02-models.md](02-models.md), slice 2a), for any signed-in
user: `[{"id", "name", "model", "usedBy", "tags", "engines"}]`, one row per profile (NB7, 91a76b8e; the per-engine
`engine`, `engineAvailable` and `enabled` are gone with NB8c, 7fb95eb7). Served since 257147e
(`crates/bff/src/model_profiles.rs` `list`, `rows`, `strata_rows`, `model_document.rs` `join_rows`).

- **llama-server's global section `[*]` is not listed**: it holds the defaults every model profile
  starts from, not a model profile (`model_profiles.rs` `is_global`). The document read answers 404 for it.
- **A missing model profile file is an empty group**: no file at all is 200 `[]`, never an error.
- `engines` is `[{"id": "llama.cpp" | "strata", "available": bool}]`, one per form the profile has, llama.cpp
  first; `[]` for a record with no form. `available` is `true` for llama.cpp and, for Strata, whether Strata is
  installed (read from the node's version files, 12b22b0e). No key in a file names the engine: llama-server
  refuses a `--models-preset` file with a key it does not know (llama.cpp v1.0.0: `common/preset.cpp`,
  "option not recognized in preset"), so each engine keeps its own file.
- The order: `models.ini`'s sections in file order (then those of the retired `models.ini.disabled`, IP7f, none
  under the manager), then Strata's rows that joined none, then the record's sections with no form. The fe
  does not sort.
- `model` (slice 2b, for the list's filter) is the llama.cpp form's `model` key, else the Strata form's
  `native`, else its `pack`, as the INI reader gives it (trimmed, cut at the first `;` or `#`), a string the bff does not
  otherwise change (no path resolution, no check that the file exists, the server machine's separators kept);
  `""` when none of them is there. The fe treats a row without a string `model` as a malformed reply.
- **`assignments` is gone**: IP4f (3a378163) retired the record `assignments.ini` with the association
  routes, so no row carries it (its place is `usedBy`).
- **`usedBy`** (IP4e, served since IP8, c828957d) is the instance profiles that list this model, in pool
  order, computed by the bff from the instance profile pool read on the same connect: the Models list's
  Used by cell and the delete's 409 `model-profile-assigned` read the same rule. A model profile no
  instance profile lists carries `[]`, and a pool the manager answers as unreadable fails the list.
- **`tags`** (MT2): the profile's tags, a list of strings in order, from the manager's `model-tags.ini`;
  `[]` when it has none or the record is missing. A record that cannot be read fails the read (502).
- Errors, each `{"key", "args": []}`: 401 `session-required`; 403 `session-not-administrator`
  (the session is ended, rules above; `client-not-authorized` is not sent); 503
  `client-unavailable` (no manager, or no answer within 5 s); 502 `client-other`.

### `PUT /api/profiles/model/{id}/enabled`

**IP4 removed this route (IP4f, 3a378163): the 404 `unknown-route`, no manager call ("What IP4 changes on
the routes that are served").** A model profile is on for an instance when an instance profile's entry
lists it. What follows is what it answered until then. Switches a model profile on
or off ([02-models.md](02-models.md), slice 2c), as `presets::set_enabled`
does: the section moves, unchanged, between `models.ini` and `models.ini.disabled` (the
destination written first; a missing disabled file created with the GUI's header). The id is
matched case-insensitively. Body `{"enabled": <bool>}`. Served since 3a63244, time-outs as now
since 594e15e (`crates/bff/src/presets.rs` `set_enabled`, `switch`, `switch_failure`, `field_of`,
`not_found`); checked against the fe's `Models.tsx` on 2026-11-17.

- 200 `{"enabled", "running", "restart"}`: `enabled` is read back after the writes (`models.ini` read again).
  Since slice 15 (2d9a4c8) `restart` is the instances the page's "restart to apply" note is about, and
  `running` is that list not being empty (the fe then says to restart them; the bff restarts nothing):
  the instances the record of `assignments.ini` gives this model profile to, effective in the pool as
  the move leaves it, that the manager lists and that are `active` or `activating`, sorted. A section
  naming an instance the manager no longer lists is a stale record, not a machine: left out, asking no
  state. No `assignments.ini`, and a model profile no instance is given, answer `running` false and
  `restart` `[]`, asking no state at all; a state that cannot be read answers `running` true with
  `restart` `[]`. A model profile already where it was asked to go answers 200 with nothing written,
  its `restart` the instances it is effective on now. When both writes landed but the read-back or the
  states failed or outran the limit, the answer is still 200: `enabled` the value asked for,
  `running` true.
- Switching on runs the checks the GUI runs: the load-on-startup model profiles counted against the lowest
  `ModelsMax` of the instances, and every model profile check on the moved section.
- The bff runs one model-profile-file write at a time: a move is two compare-and-swap writes (the
  destination first, then the source). An interruption between them leaves the model profile in
  both files: it then reads enabled, and the next switch cleans up.
- 409 `model-profile-changed-elsewhere`, `args: []`: either compare-and-swap write found its file changed
  after the bff's read; when it was the second, the move is half done (the model profile then in both
  files, read as enabled).
- 404 `no-model-profile-named` when neither file holds the id, **and for `*`** (the global section).
  `args: [id]` only when the id is one a model profile can carry (`checks::model_profile_id`, not only dots);
  otherwise `args: []`. The fe fills the text with the id it sent, never with `args`.
- 422 `{"key", "args", "field"?}` from the manager's checks on switching on:
  `load-on-startup-over-max` `[count, max]` or `load-on-startup-unlimited` `[count]` (`field`
  `load-on-startup`), any other model profile check failing on a hand-edited section (`field` its
  `args[0]`; the fe shows a key it does not know as `api-other`), and **no `field`** for
  `invalid-model-profile-id` and `model-profile-name-taken`. The page has no field to mark: the fe ignores it.
- 503 `client-unavailable` only while no write was asked; 504 `client-timeout` once one was sent
  and its outcome is unknown (the rule at the top, "Writes and their time limit").
- Other errors, each `{"key", "args": []}`: 401 `session-required` (checked first); 403
  `session-not-administrator` (the session is ended; `client-not-authorized` is not sent); 400
  `model-profiles-malformed` for a body that is not `{"enabled": <bool>}` (the fe never sends one); 413
  `payload-too-large`; 502 `client-other`.
- A model profile id is unique across every engine (user, 2026-11-15), so the id alone names the
  model profile.
  The ids `.` and `..` cannot travel in a URL path (URL Standard, dot path segments); the user
  decided (2026-11-15) that the common id check refuses them, for the GUI and the CLI too. A file
  edited by hand can still hold one: the fe sends no request for it (02-models.md 59a, 2c-E).

### `GET /api/profiles/model/{id}`

**NB8c (7fb95eb7) retired this route: a bare 405, the manager not asked. The model profile page uses the document route ("NB7: one model profile for every engine", below). What follows is what it answered until then; the value rules, the 404 `args`, the accepted llama.cpp keys and the source checks the NB7 section calls "today's" are these.** One model profile, for its page ([02-models.md](02-models.md), slice 2d, section 2d.12 there with the
reasons). Served since 36a892d (`crates/bff/src/presets.rs` `read`, `document`,
`section_revision`); checked against the fe's `ModelProfilePage.tsx` on 2026-11-17. `{id}` is one
percent-decoded path segment, matched case-insensitively; `models.ini` is searched first, so an
id in both files is the enabled copy, as in the list. Needs a session; read as the signed-in user,
with the 5 s limit of a read.

```json
{
  "id": "Qwen3-27B",
  "engine": "llama.cpp",
  "engineAvailable": true,
  "enabled": true,
  "values": {
    "model": "/var/lib/private-ai/.llama.cpp/models/Qwen3-27B-Q8_0.gguf",
    "spec-type": "ngram-mod,draft-mtp",
    "ctx-size": "172032"
  },
  "projectUrl": "https://huggingface.co/org/repo",
  "revision": "<opaque>",
  "usedBy": ["default"],
  "tags": ["coding", "fast"]
}
```

- `id` as the file spells it; `engine`, `engineAvailable`, `enabled` as in `GET /api/profiles/model`.
- `values`: every key of the section but a name key (`pai_core::profile_ids::is_name_key`, any letter case; `name` answers the display name), keyed by the model profile file's key name **in the file's own
  letter case** (`CTX-SIZE` stays `CTX-SIZE`; the fe reads keys in exact case, as llama-server
  does), each value a string **as the INI parser reads it, as llama-server reads the file**
  (`pai-core` `ini::parse_sections`): trimmed, **cut at the first `;` or `#`** (an inline comment
  is never part of a value, nor is anything after a `#` inside the value), quotes kept; a key
  repeated in the section gives its last occurrence; the keys sorted (a `BTreeMap`: no file
  order). No typing, no path resolution, no defaults; a key the section lacks is absent, never
  `null`.
- `projectUrl`: the section's `; url =` comment (`pai-core` `ini::project_url_of`), `""` when the
  section has none.
- `revision`: opaque, sent back by the save (`PUT`, below); required from 2h on (a read without a
  string `revision` is a failed read). An unkeyed SHA-256 (hex) over the name of the file holding the
  section, a newline and the section's raw text (trailing blank lines and the last line's ending cut), so it
  differs per file, another model profile's edit does not change it, and switching the model profile on or off,
  or editing a comment in it, does; nothing in it is drawn at a start, so it survives a bff restart (19d B1;
  the server file's and the server profile's revisions stay keyed).
- **`usedBy`** (IP4e, served since IP8, c828957d): as in the list, the instance profiles that list
  this model, pool order; the page's Used by row reads it.
- **`tags`** (MT2): as in the list; not part of `values` nor of `revision`.
- It grows without breaking: later slices read more keys from `values`, and add top-level fields
  (a comment such as `; placement =` as `placementNote`, server-computed data) or routes; no field
  is removed or retyped, and the fe ignores fields it does not know.
- Errors, each `{"key", "args"}`: 401 `session-required` (the manager not asked); 404
  `no-model-profile-named` for an unknown id, for `*` (the global section) and for an id no model
  profile can carry, `args: [id]` only for an id a model profile can carry, else `[]` (as the switch); 403
  `session-not-administrator` (the session is ended; `client-not-authorized` is not sent); 503
  `client-unavailable` (no manager, or no answer within 5 s); 502 `client-other` with empty `args`.

### `PUT /api/profiles/model/{id}`

**NB8c (7fb95eb7) retired this route: a bare 405, the manager not asked. The model profile page uses the document route ("NB7: one model profile for every engine", below). What follows is what it answered until then; the value rules, the 404 `args`, the accepted llama.cpp keys and the source checks the NB7 section calls "today's" are these.** Saves the edits of one model profile's page ([02h-model-profile-save.md](02h-model-profile-save.md)). Served since
3eb24b2 (`crates/bff/src/presets.rs` `save`, `parse_body`, `apply`, `field_of`); checked against
the fe's `ModelProfilePage.tsx` (2h.1) on 2026-11-17. Designed in `ARCHITECTURE.md`, "Saving a preset
from the web". `{id}` as in the `GET`; the section is edited in the file that holds it
(`models.ini` first, as the read), so a switched-off model profile stays switched off, as
`presets::save` does.

Body `{"revision": <string>, "values": {<key>: <string> | null}}` with `Content-Type:
application/json` (any other type is 400). **`values` holds only the keys the user changed**: a
string sets the key, `null` removes it (a key the section lacks: nothing to remove). A key not in
`values` is not touched.

The answers come in this order: 401 `session-required`; 413 `payload-too-large`; the body (400,
then 422 `comment-markers`), with no manager call; the read (403, 503, 502); 404; the revision
(409); the write (409, 422 from the manager's checks, 403, 504, 502); 200.

- **Proposed, brief 101** (`ple`, fe/briefs/101-ple-editable.md, section 4): `ple` moves from
  `MODEL_PROFILE_KEYS_NOT_ON_WEB` to `WEB_MODEL_PROFILE_KEYS`. The value is written as sent, trimmed of
  spaces and tabs at both ends (no split, no re-join, no path check); `null` removes the `ple` line; an empty
  value (blank after trimming) is 400 `model-profiles-malformed`; `;` or `#` is 422 `comment-markers` with
  `field` `ple`, answered by the bff with no manager call. No manager change.
- **Edited in place, not re-rendered.** Only the changed keys' lines are written; an edited line is
  rewritten whole (`key = value`), so an inline comment on that line is lost; a line that already
  spells the key and holds the value is left byte for byte. Every other line of both files stays
  byte for byte: comments, keys the web UI does not show, their order and spelling, the line
  endings. A new key is appended to the section. **Duplicates of an edited key** are cleaned up,
  not refused: a set keeps one line, at the first one's place; a removal drops every line of the
  key. **Differs on purpose from the Server PUT and from the configurator's save**, which render
  the whole section from their struct (`presets::render_section`) and so drop comments and unknown
  keys and rewrite spellings (02h D-a; the user chose this, 2026-11-16).
- **Accepted keys**: a fixed list of **65**, exactly the keys 2h.1 to 2h.9 enable (`pai-core`
  `checks::WEB_MODEL_PROFILE_KEYS`; checked against 02e's tables on 2026-11-17): every key the
  configurator writes minus the ten of `MODEL_PROFILE_KEYS_NOT_ON_WEB`: `model`, `mmproj`, `model-draft`,
  `spec-type` (Assets, until 2i), `n-cpu-moe`, `moe-cache-mib` (MoE, until 2g), `device`,
  `split-mode`, `tensor-split` (GPU distribution, until 2f), `override-tensor` (Tensor placement,
  until 2j). **From bff slice G1** `device`, `split-mode` and `tensor-split` move to the
  accepted list (68 keys, seven left out), for the GPU distribution card (`fe/briefs/14-gpu-distribution.md`); `n-cpu-moe` (0 to 4096) from L3 (4cfa909) and `override-tensor` from J1 (6570557): 70 keys, five left out. From M3b (b1e52c8) the model's source joins it, `model`, `hf-repo` and `hf-file`: **73** keys, four left out (`mmproj`, `model-draft`, `spec-type`, `moe-cache-mib`). A slice that makes one editable moves it to the list in the same commit. From brief 101 `ple` joins the accepted list (`checks::WEB_MODEL_PROFILE_KEYS`, 80 keys in the file now, two left out: `moe-cache-mib` and `moe-cache-cpu-share`; the counts above before this are the ones of their own slices). From brief 94 (49f6f740) `moe-cache-cpu-share` is in `MODEL_PROFILE_KEYS_NOT_ON_WEB` too, beside `moe-cache-mib`: a model profile save carrying it is 400, and it is a placement key, written only by the entry route (`PUT /api/profiles/instance/{p}/models/{m}`, below). Brief 95 edits `moe-cache-mib` on the entry page; it stays in this list, so a model profile save carrying it is still 400. **Body keys
  match in exact case** (`CTX-SIZE` is 400): the fe sends each key as 02e's tables spell it.
- **The source is checked by the bff, before the write** (M3b, b1e52c8), on the section as the save
  leaves it, and only where the body changed it: exactly one of `model` and `hf-repo`, and `hf-file`
  only beside a repo, else 422 `model-profile-bad-source` (`args: [id]`, `field` `model`). A `model`
  the body changed must be a path the manager's walk of the engine's models folder names
  (`GET /api/node/model-files`'s rows): 422 `model-profile-model-not-listed` (`args: [path]`, `field`
  `model`). A `mmproj` or a non-repo `model-draft` the body changed is walked the same way
  (`model-profile-model-not-listed`, `field` the key). A source the body leaves alone is never checked,
  so one the configurator wrote outside the lists stays saveable. Nothing is written on a refusal.
- **Download keys are the manager's** (CM4, rule 6; CM4b): the bff no longer parses, lists or fetches
  for `hf-repo`, `hf-repo-draft`, `mmproj-url` or `hf-file`. A body that sets one reaches the manager,
  whose `model-profile-download-key` comes back as 422 (`args: [key]`, `field` the key). Gone from the
  save: `hf-repo-invalid`, `model-profile-file-not-listed`, `model-profile-projector-not-in-repo`, the
  `model-profile-draft-*` refusals, the projector `model-profile-bad-source` rule and the derivation of
  `mmproj` from `mmproj-url`; a cleared `mmproj-url` still clears the `mmproj` beside it. The manager
  also answers `model-profile-bad-projector-url` (`args: [url]`) and `model-profile-projector-off`
  (`args: [value]`). `hf-repo-invalid` stays for `GET /api/hf/files`.
- **400 `model-profiles-malformed`**, `args: []`: a non-JSON body or another content type; `revision` not
  a string or `values` not an object; a key outside the list; a value neither a string nor `null`;
  a value empty after trimming spaces and tabs (clearing a key is `null`); a value holding a
  control character other than tab; a value that starts or ends with another Unicode white space
  (U+00A0, U+2028, U+3000 ...: the file's reader trims those, so it would read back shorter). A
  value is written trimmed of spaces and tabs.
- **422 `comment-markers`** for set values holding `;` or `#`: `args` every such key of the body,
  sorted, `field` the first of them (the strings take `{0}` only). Nothing is written.
- `{}` (no change), or edits that leave the file's text as it is: 200 with nothing written, the
  revision still compared (409 if stale), `running` asked as after a write.
- Then the manager checks the edited section **whole** (`checks::models_file` or
  `models_disabled_file`, `model_profile_section`): integer ranges, floats, enums (compared **exactly**,
  case included, as llama.cpp does: `load-mode = MLOCK` is refused), JSON object, `fit-target`,
  `override-tensor`, min <= max, `moe-cache-mib` with `split-mode tensor`, a `model`, and, in
  `models.ini`, the load-on-startup count against `ModelsMax`. So a hand-edited bad value the user
  did not touch is refused too, on its own field. **The text keys** (`model`, `mmproj`,
  `model-draft`, `chat-template-kwargs`, `override-tensor`, `reasoning-budget-message`,
  `fit-target`) are checked for `;` and `#` on the **raw line, inline comment included**
  (`checks.rs` `RawSection`, `model_profile_section`): an untouched `model = a.gguf ; Q8` makes every web
  save of that model profile 422 `comment-markers`, field `model` (open on the bff side, below). `fit` is
  not checked.
- The write: the manager's compare-and-swap write as the signed-in user, given the text the bff
  read; it is asked only while the answer is still wanted.
- **200 `{"revision", "running", "notConverged"}`** (IP4e, served: the affected shape, the same as
  the instance profile writes, so a reader tests `running.length`; it answered
  `{"revision", "running": <bool>, "restart": [<id>…]}` until then): `revision` of the section as now written,
  computed by the same function as the `GET`'s over the text written, so the `GET` that follows
  returns it and the next save meets no 409. `running` and `notConverged` are the manager's own answer
  of its write, the affected answer the instance's writes answer ("IP4: the instance profile routes",
  below): `running` is the instances the save left running, `notConverged` the instances it did not
  leave fitted, each `{"instance", "key", "args"}` with the manager's key; the bff lists no instance
  and asks no state of its own. A save that wrote nothing runs the same rule on the text the file
  already holds. The fe reads `running` as the ids and shows them in "Saved: restart {0} to apply."
  (`save-saved-restart-ids`), and "Saved." for an empty list
  (`crates/bff/README.md` "The save"). The bff restarts and reloads nothing. Deliberate
  difference: the configurator's model profile save says only "Saved model profile [id]"
  (`preset-saved` in `crates/core/strings/en_US.toml`).
- **422 `{"key", "args", "field"}`** from the manager's checks, `field` the INI key to mark. IP4f
  (3a378163) added 422 `model-profile-placement-key` `[key]`, `field` the key, for a body key that
  belongs to a model entry (the placement and memory keys brief 26 moves, `checks::PLACEMENT_KEYS`):
  such a key is written by `PUT /api/profiles/instance/{p}/models/{m}`, not here. Then
  `args[0]` for `not-whole-number-in-range` (args key, value, min, max), `comment-markers` (key),
  `not-a-number` (key, value), `not-one-of` (key, value, the allowed list joined by `, `),
  `not-json-object` (key), `min-above-max` (min key, min, max key, max: the minimum's key is
  marked); `fit-target` for `fit-target-format` (value, `MiB`); `moe-cache-mib` for
  `moe-cache-with-tensor-split` (no args); `load-on-startup` for `load-on-startup-over-max` (count,
  max) and `-unlimited` (count); `model` for `model-profile-no-model` (id); `override-tensor` for
  `override-no-pattern` (position) and `override-no-device` (position, pattern), and from J1
  `override-tensor-space` (position) and `override-bad-device` (position, device); from L4,
  `model-profile-device-outside` (profile, instance, key, device), its `field` `args[2]`, the key; from G1, `args[0]`
  (`device`, `device-draft` or `mmproj-device`) for `device-bad-name` (key, entry) and `tensor-split`
  for `tensor-split-format` (value); neither is judged against the probed GPUs; **no `field`** for
  `invalid-model-profile-id` and `model-profile-name-taken` (id). `bind-all-with-others` cannot come from a
  model profile. Nothing is written.
- 409 `model-profile-changed-elsewhere`, `args: []`: the revision is stale (the section changed or it was
  switched on or off since the read), or the compare-and-swap write found the file changed after the bff's
  read and the section with it. A restart of the bff alone gives no 409. On the compare's `Changed` the bff
  reads the file once more, within the write limit: a section unchanged on that read is written again, a
  changed one is this 409, a removed one 404 `no-model-profile-named`, a read that fails or a limit before
  the second write 503, and a second `Changed` this 409. A save of **another** model profile in the same
  file gives no 409. Nothing is written. The page reads again on this 409 and keeps the user's edits
  (brief 41).
- Errors, each `{"key", "args"}`: 401 `session-required`; 403 `session-not-administrator` (at the
  read or the write; the session is ended; `client-not-authorized` is not sent, the fe still
  handles it); 404 `no-model-profile-named` (`args` as the read's) for an id neither file holds and for
  `*`; 413 `payload-too-large`; 503 `client-unavailable` (no write asked: the read failed or ran
  out of its 5 s, or the 15 s ran out before the write); 504 `client-timeout` (the write was sent
  and its outcome is unknown; a write that landed is the 200, `running` true, whatever follows);
  502 `client-other`.

### `PUT /api/profiles/model/{id}/tags` (MT2)

Body `{"tags": [string]}`, the whole list in order (`[]` clears it); `crates/bff/src/model_profiles.rs`
`set_tags`. 204 with no body. No revision is sent and none changes: the record is not the section, no
model file is rewritten and nothing restarts. The manager judges the list (`checks::tags_rule`: at most 8,
each 1 to 32 of `a-z0-9-`, none twice). Errors: 401 `session-required` (the manager not asked); 403
`session-not-administrator` (the session ended); 404 `no-model-profile-named` (args as the read's); 422
`{"key": "server-bad-tags", "args", "field": "tags"}`, args as the instance tags route's; 400
`tags-malformed`; 503 `client-unavailable`; 504 `client-timeout` (the outcome unknown); 502 `client-other`.

### `POST /api/profiles/model` and `DELETE /api/profiles/model/{id}` (MP2, served 76163d1)

The create is served with no page of its own; the delete is the minus on the profile's row in the Models
list and the **Delete** at the start of the page's Save bar (22D, e1eea89, 22D4 eb042d8,
`fe/briefs/22-model-sources.md` 22 D.1 to 22 D.7 and 22 D4.1 to 22 D4.15). The design is "(3) The bff
routes" in `ARCHITECTURE.md`, the detail in
[crates/bff/README.md](../../crates/bff/README.md#the-create-and-the-delete).

- **Create**: `{"id": string, "from": string}` (a copy of a pool profile) or `{"id": string,
  "values": {"model": string} | {"hf-repo": string, "hf-file"?: string}}`. 201 `{"id"}`; the section
  lands at the end of `models.ini`, and the new list row carries `usedBy: []` (no
  instance profile lists it, so it renders nowhere). Texts are trimmed of spaces and tabs.
- **Delete**: no body. 204.
- Errors, each `{"key", "args"}` (422 adds `field`): 400 `model-profiles-malformed` for a body the bff
  cannot read (not JSON, an unknown field, both or neither of `from` and `values`, a `values` key
  outside the three, a non-string, an empty text, a control character), the manager not asked; 413
  `payload-too-large`; create: 422 `invalid-model-profile-id` (`field` `id`), `no-model-profile-named`
  (`field` `from`), `model-profile-no-model` or `model-profile-bad-source` (`field` `values`),
  `comment-markers` (`field` the key), 409 `model-profile-name-taken` `[id]`; delete: 404
  `no-model-profile-named` `[id]`, 409 `model-profile-assigned` `[id, "<a>, <b>"]` naming the
  **instance profiles** whose entries list the model (IP4f, 3a378163: the guard reads the pool, the
  409 `model-profile-enabled` is gone with the switch, a switched-on profile being deleted); both: 401 `session-required` (the manager not asked), 403
  `session-not-administrator` (the session ended), 503 `client-unavailable` (no manager, or the 15 s
  ran out before the call was handed over), 504 `client-timeout` (the call handed over, its outcome
  unknown: a retried create is then 409, a retried delete 404), 502 `client-other`.

## CM6: downloads, linked files and the origin (served 1e1ef047)

Every route below needs a session (401 `session-required`, the manager not asked), acts as the
signed-in user through the manager's `As` methods, ends the session on a refusal of the user (403
`session-not-administrator`), and answers 503 `client-unavailable` (no manager, or before a write was
handed over), 504 `client-timeout` (a write handed over, outcome unknown) and 502 `client-other` for
anything else, as the pool's routes do. The details are in [crates/bff/README.md](../../crates/bff/README.md#downloads)
and [its delete with its files](../../crates/bff/README.md#the-delete-with-its-files).

### `POST /api/downloads`

Body: `{"repo": string, "file": string, "sidecars": [string], "name": string}`; `repo`, `file` and
`name` non-empty text without control characters; `sidecars` holds `mmproj` and at most one of `MTP`,
`DFlash`, `DSpark` (case-insensitive), may be empty. **202** `{"job": "<id>"}`. Errors, each
`{"key", "args"}`: 400 `downloads-malformed`; 413 `payload-too-large`; 422 `invalid-model-profile-id`
`[name]` and **409 `model-profile-name-taken`** `[name]` (both with `"field": "name"`); 409
`download-busy`; 422 `download-name-unwritable` `[text]` (the repo or file name) and
422 `download-placed-path-refused` `[text]` (a sidecar); 422 `not-on-this-os` (Windows). The write's
15 s limit.

### `GET /api/downloads`

**200** `{"jobs": [Job…]}` in start order, where each Job is

    {"job": "dl00000001", "state": "running" | "done" | "failed" | "cancelled",
     "name": "qwen4-35b", "repo": "ggml-org/Qwen4-35B-A3B-GGUF",
     "done": 13207024435, "total": 52613349376,
     "profile": "1ffa699d" | null, "error": {"key": string, "args": [string]} | null,
     "engine": "llama.cpp" | "strata", "phase": string | null, "shadow": string | null,
     "source": string | null, "shadowName": string | null}

- `done` and `total` are the whole job's bytes; `total` is 0 until the size is known.
- `engine` the engine the job prepares for. A llama.cpp row carries `phase` and `shadow` null. A Strata
  row's `phase` is the last step title the job reported, as the manager's own words, and its `shadow` the
  Shadow the job adds (`<instance profile>/<model id>`), each null until it is known (S8d5).
- `source` the llama.cpp model profile a Strata prepare started from, set when the prepare registers and
  kept through its end (`failed` and `done` included); `null` for a llama.cpp row and for a row with none (S8d8a).
- `shadowName` the name the Shadow the job added took (its `display-name`, SD107), `null` when none was added
  and for a llama.cpp row.
- `profile` the id of the profile a `done` job created, else `null`.
- `error` for a `failed` job, else `null`: a refusal the manager encoded is decoded to its key and
  args; any other text becomes `{"key": "download-failed", "args": [<the text>]}`.
- On Windows the bff answers 200 `{"jobs": []}`, so the Models list reads the same on every OS.
- Reads the session without moving its idle deadline (a poll). The read's 5 s limit.

### `GET /api/strata/scan?profile=<id>`

The manager's scan of the llama.cpp model profile `<id>` (8 lowercase hex digits), as the signed-in user
(S8d5). **200** `{"builds": [Build…], "problems": [string], "catalog": [string]}`, the manager's answer as core's `ScanAnswer`
names its fields (camelCase for the multi-word ones), where each Build is

    {"family", "model", "title", "custom": bool, "canStart": bool,
     "files": [{"role", "name", "path", "bytes"}], "missing": [Missing…], "optionalMissing": [Missing…],
     "prepared": [{"what", "name", "bytes"}]}

and each Missing is `{"name", "role", "bytes": <n> | null}`. `catalog` is the titles of the builds Strata can prepare, in its order (CA2); `[]` when its scan lists none (an older Strata). Errors, each `{"key", "args"}`: with no session 401 `session-required`, checked before the query is read;
then 400 `model-profiles-malformed` for a missing or malformed `profile` (the manager not asked); 422
`no-model-profile-named` for a profile the pool does not hold, and 422 with the manager's keyed refusal, its key
kept and `args` as the manager gave them (`strata-profile-no-model`, `strata-backend-ambiguous`); 503
`client-unavailable`; 403 `session-not-administrator` (the session ends); 502 `client-other`. The read's 5 s limit.

### `POST /api/strata/prepare`

Body: `{"profile": "<id>", "build": <n>, "mtp": bool, "vision": bool, "instanceProfile"?: string}`,
no other key (a `name` included, NB8c); `profile` a generated id, `build` the index of a build of the scan of `profile`, `instanceProfile` (optional) the Strata instance profile whose Shadow the
finished model gets. **202** `{"job": "<id>"}`: the prepare started as a download job, its row read through
`GET /api/downloads` (`engine` `strata`). Errors, each `{"key", "args"}`: 400 `downloads-malformed` for a body
that is not that shape (the manager not asked); 413 `payload-too-large`; 409 `download-busy`; 422 with the
manager's keyed refusal kept; 403 `session-not-administrator` (the session ends); 503 `client-unavailable`;
504 `client-timeout`; 502 `client-other`, without the manager's detail. The write's 15 s limit.
The manager's refusals of the prepare: 409 `model-profile-name-taken` `[name]` with `"field": "name"` (a node not
migrated) and 409 `strata-form-exists` `[name]`; a neutral value Strata refuses is 422, `field` the key; 422
`strata-build-unknown` for a `build` the scan of `profile` does not hold; 422 `strata-instance-profile-unknown`
for an `instanceProfile` the pool does not hold.

### `DELETE /api/downloads/{job}`

No body. Without a query: cancels the job, its partial kept, **204**. With `?discard=1`: drops the
partials, **204**. Errors: 404 `download-unknown` `[job]`; 409 `download-running` `[]` (a discard of a
running job); 422 `not-on-this-os`; 504 `client-timeout`. Any other query is 400 `downloads-malformed`,
the manager not asked. The write's 15 s limit.

### `GET /api/profiles/model/{id}/files`

**200** `{"files": [File…]}`, in role order `model`, `mmproj`, `draft`, `ple` (one row per path of a `ple` comma list), only files that exist:

    {"role": "model" | "mmproj" | "draft" | "ple", "path": "/abs/path/first-shard.gguf", "shards": 3,
     "size": 52613349376, "usedBy": ["other-profile"], "deletable": true}

`path` the first shard as the profile writes it; `shards` the count of files the delete removes; `size`
their bytes together; `usedBy` the OTHER profiles linking any of them; `deletable` false for a file
outside the models folder's four subfolders. Errors: 404 `no-model-profile-named` `[id]`; 422 with the
manager's key (`not-on-this-os`). The read's 5 s limit.

### `DELETE /api/profiles/model/{id}?files=<roles>`

`files` a comma-separated list of `model`, `mmproj`, `draft`, `ple`, each at most once; any other query
(none, empty, repeated or unknown words) is 400 `model-profiles-malformed`, the manager not asked. The
bff calls `DeleteModelProfileWithFilesAs` with `even_if_shared` **always false**. **200**

    {"running": [], "notConverged": [],
     "removed": [{"path": string, "size": number}],
     "kept": [{"path": string, "usedBy": [string]}],
     "failed": [{"path": string}],
     "outside": [string],
     "strataKept": [string]}

`strataKept` is the paths of the files a Strata model profile names (the file keys of its pool), kept and
never removed nor refused: distinct from the in-use `kept`. A split model's named shard is listed there while
its unnamed shards follow the usual rules.

Without `files` the route is the plain delete (204, `POST /api/profiles/model` and `DELETE /api/profiles/model/{id}` above). Errors: the plain
delete's, plus 409 `model-profile-file-shared` `[path, profile...]` (one value per other profile) (nothing removed) and 422 `not-on-this-os`. The
write's 15 s limit.

### The document's `origin` (CM6, additive)

On `forms["llama.cpp"]` of `GET /api/profiles/model/{id}/document`: `"origin": {"repo": string, "tag": string, "commit": string} | null`: the `model-origins.ini` row of the
profile's `model` (its path relative to ModelsDir), `null` when there is none, and also when the origin
cannot be read (`not-on-this-os`, `no-model-profile-named`, a manager without the verb). `tag` may be
`""`. Not part of `values` nor of `revision`; the save never takes it.

### `GET /api/hf/files?repo=<id>` (M2, served 04e085d)

The GGUF files of one Hugging Face repository, grouped as the files to pick, for the picker that picks
a model source (M4, open work in `PLAN.md`). A page read behind a session (moves the idle deadline),
the whole read having 25 s. The browser sends a repository id, never a URL: the two requests are built
from the fixed endpoint `https://huggingface.co/` and `pai_core::hf::parse_spec` judges the id first,
so an id it refuses fetches nothing. The listing sends the account's access token while it is fresh
(`ExpiresAt` not passed, `GET /api/hf/account` below); a 401 or 403 with it is asked once more without
it, so a gated, a private and a missing repository answer the same without one. 200:

    {"source": "hf", "repo": "org/model", "revision": "<commit>",
     "projectors": [{"file": "mmproj-F16.gguf", "size": 1, "sha256": "<oid>",
                     "url": "https://huggingface.co/org/model/resolve/main/mmproj-F16.gguf"}],
     "drafters": [{"file": "<path>", "kind": "MTP", "specType": "draft-mtp", "shards": 1,
                   "size": 1, "sha256": "<oid>"}],
     "files": [{"tag": "Q8_0", "file": "model-Q8_0.gguf", "shards": 1,
                "size": 529433600, "sha256": "<oid>",
                "sidecars": {"mmproj": "mmproj-F16.gguf" | null,
                             "drafter": {"kind": "MTP", "file": "<path>"} | null},
                "value": {"hf-repo": "org/model:Q8_0", "hf-file"?: "<path>"},
                "default": <bool>}]}

One row per quantization: `file` is the first shard, `shards` the shard count, `size` the total,
`sha256` the first shard's, `sidecars.mmproj` the vision projector beside it when the repository
carries one, `sidecars.drafter` the drafter llama.cpp would pair at that tag (MTP > DSpark > DFlash >
Eagle3), `null` when none or when the pick is no `drafters` entry. `projectors` (19c-K2, 6fdb1405) is
every unsplit `.gguf` whose name holds `mmproj`, by path, with its `resolve/main` `url`; `drafters` the
MTP, DSpark, DFlash and Eagle3 files by name, one entry per split (`shards`, `size` the total), `specType`
`draft-<kind>`. Each file is in exactly one of the two lists or a `files` row; a small separate model
stays a row the user may pick as a draft. `value` is the source a model profile save sends: `hf-repo` is `<repo>:<tag>`, and
`hf-file` is in it only when several candidates share the tag or the tag is empty. `default` marks the row the
picker opens on. The listing is cached per repository (the tag of the request is applied to the cached
tree, never read out of it): 10 minutes, 64 repositories, at most 2 calls running at once. Errors, each
`{"key", "args"}`: 401 `session-required` (nothing fetched); 400 `hf-repo-invalid` `[repo]` (no `repo`, or one `parse_spec` refuses); 404 `hf-repo-unavailable` `[repo]`
(HF answered 401, 403 or 404); 429 `hf-busy` (two listings already running); 502 `hf-repo-moved`
`[repo]` (a 3xx: the runner follows no redirect) and `hf-bad-answer` (an answer naming no model to
pick: not JSON, over the cap, no branch, no GGUF); 503 `hf-tool-missing` (no `curl` on this machine);
504 `hf-unreachable` (HF never reached). Source: `crates/bff/src/hf.rs`,
`crates/bff/tests/hf_files.rs`, `ARCHITECTURE.md` "Choosing the model file on the web".

### `GET /api/hf/account` and `DELETE /api/hf/account` (M5c, the node's Hugging Face account)

The one account of this node (ARCHITECTURE.md "(9) M5"), behind a session: the read moves no idle
deadline (the page polls it), the delete does. No session: 401 `session-required`, the manager not
asked. 200 of the read:

    {"configured": bool, "connected": bool, "account": "<name>" | null, "scopes": ["gated-repos"],
     "expiresAt": <Unix seconds> | null, "state": "none|ok|refresh-failed|expired", "flow": null}

`configured` is true exactly when the app's client id is set (`bff.ini` `[Hf] ClientId`, else the
default), read at each GET; a record does not make it true (brief 33 A2, M5j), and a malformed id is set
(the POST refuses it). `connected` when a record exists and its access token has not run out; `refresh-failed`
when Hugging Face refused the last refresh (the access token is still used until `expiresAt`); `flow`
is null until the device flow (M5d). Never a token. A manager that does not answer in time: 503
`client-unavailable`; the bff's own account refused: 502 `client-not-authorized`; anything else 502
`client-other`.

200 `{"revoked": bool}` of the delete: the record is cleared as the signed-in user, and its refresh
token is revoked best-effort (`revoked` false when Hugging Face did not answer 2xx). The local clear
stands either way. A clear the manager refuses answers as the other writes do: 403
`session-not-administrator` (the session ends), 503 `client-unavailable`, 504 `client-timeout` (the
write was asked), 502 `client-service-failed` or `client-other`; nothing is revoked unless a re-read
shows the record gone. The delete waits for a refresh whose write the manager is running (the record
is locked for that write), not for the call to Hugging Face. Its read of the record: the bff's own
account refused is 502 `client-not-authorized` (the session stays), a manager that does not answer is
503 `client-unavailable`, anything else 502 `client-other`; none of these clears. An unreadable record is
cleared, with `revoked: false`. The handler waits the write bound: a clear not yet asked is 503 and the
task then clears nothing; a clear asked and not yet answered is 504; a clear that landed while the
revoke still runs waits 25 s more, then answers 200 `{"revoked": false}`.

### `POST /api/hf/account` and `DELETE /api/hf/account/flow` (M5d, the device flow)

The device flow that connects the node's account (ARCHITECTURE.md "(9) M5", "The press", "The flow",
"Poll answers"), behind a session under the same `Origin` and `Host` guard. Its `flow` is in the GET's
answer above: the owner's flow, with `state` `pending|denied|expired|failed`, `key` (null while pending,
else the ended flow's key), `userCode`, `verificationUri`, `expiresIn` (seconds left at that answer);
another session's pending or written flow is `{"state": "other"}`; no flow, a flow still starting, or
another session's ended one, is null. An ended flow stays until its owner presses again or cancels, the
owner's session ends, or a disconnect ends it (below).

- `POST /api/hf/account` (empty body): 202 with the owner's flow (the code and the page). A press while
  the owner's flow is pending answers that flow, asking nothing. 401 `session-required`; 409
  `hf-client-id-missing` (no client id) or `hf-client-id-invalid` (a malformed one), nothing sent; 409
  `hf-flow-running` while a flow is starting or being written, or another session's is pending (the
  owner's own press during its start included); 502 `hf-bad-answer` (an answer of `/oauth/device` that
  is not one: a `verification_uri` off `https://huggingface.co/`, an interval outside 1 to 300 s, an
  `expires_in` outside 1 s to a year); 502 `hf-client-rejected` (`invalid_client` on 400 or 401); 503
  `hf-tool-missing`; 504 `hf-unreachable` (a transport failure, 429 or 5xx from `/oauth/device`, or the
  press not answered within `HF_TIMEOUT`, 25 s). A press whose flow was cancelled, lapsed or ended by a
  disconnect while it waited is 409 `hf-flow-ended`. The device request asks `gated-repos` only. The
  press's task outlives the request: a press dropped mid-request still starts the flow.
- The flow ends with the poll, the owner's cancel, a disconnect or the session's end. The state and key of
  an ended flow: `denied` `hf-flow-denied` (the user refused); `expired` `hf-flow-expired` (the deadline,
  at most 900 s after the press); `failed` with `hf-flow-failed` (an OAuth error this page does not know,
  a 4xx with no error code other than 429, or a write that did not land), `hf-client-rejected` (`invalid_client`
  on the poll), `hf-scope-too-wide` (Hugging Face gave a scope the app does not ask for), `hf-bad-answer`
  (a token answer that is not one), `hf-flow-ended` (a disconnect ended the flow). A flow ended before its
  pair was written revokes every pair it got; the revoke is made after the flow shows its end.
- Success: the flow is claimed for the write after the name is read (`whoami-v2`, blank when it names
  none), and the pair is written for the signed-in user (the manager's `SetHfTokenAs`, its re-read and
  repair as ARCHITECTURE.md says). A landed write empties the listing cache and leaves `flow: null`; the
  GET then reads `state` `ok` and `connected` true. A cancel, a sign-out or a deadline that lands before
  the claim revokes the answer's pair unwritten; a write already claimed is not stopped by them.
- `DELETE /api/hf/account/flow` (no body): 204 when the owner's Starting or pending flow is cancelled, when
  there is no flow, or when the flow is ended (the owner's ended flow is cleared); 409 `hf-flow-running`
  while a flow is being written, or for another session's Starting or pending one; 401
  `session-required`.
- `DELETE /api/hf/account` (disconnect, above): once its clear landed, it ends a Starting or pending flow of
  any owner as `failed` with `hf-flow-ended`; the owner sees it, the others read null.

The poll waits the interval (at least 5 s) before each request and adds 5 s on `slow_down`. A transport
failure, 429 or 5xx doubles the wait up to 300 s, never below the interval; an answer restores it. The poll
holds the account only while it works, not while it waits; it stops at the deadline or when the flow is no
longer pending. Nothing in an answer or a key carries a token or the device code. Source:
`crates/bff/src/hf_account.rs` (the flow), `crates/bff/tests/hf_account.rs` (the M5d section).

## IP4: the instance profile routes (all served)

The contract `ARCHITECTURE.md` settled on 2026-11-28 (its IP4 entry, 60188bde, written from brief 26
section 0 and the IP3 methods as built; that entry is the source, this section copies it). **Every
route of it is served**: the nine instance profile routes of IP4c (e69b8f98) and the two instance
routes of IP4d with the create's new shape (`PUT /api/instances/{id}/profile`,
`PUT /api/instances/{id}/address`, 870fa961), all in `router_with_session` in `crates/bff/src/lib.rs`.
The answers and the keys as built: `crates/bff/README.md` "The instance profile pool" and "The
instance's profile and address". Brief 26's pages call them. IP4a, IP4b and IP4c are built, as is IP4d
(`PLAN.md` step 10).

### The rules every one of them keeps

- **The session, as everywhere**: 401 `session-required`; 403 `session-not-administrator` (the
  manager refused the session's user and the bff ended it); 503 `client-unavailable` before the
  manager's call was handed over, 504 `client-timeout` after ("Writes and their time limit", above).
- **The keys on the wire are brief 26's names**, the ones IP6a's tests already use; the bff maps the
  manager's names, in one small table:

  | The manager's key | On the wire |
  | --- | --- |
  | `instance-profile-bad-id` | 422 `invalid-instance-profile-id`, `field` `id` |
  | `InstanceProfileExists` | 409 `instance-profile-name-taken`, `field` `id` |
  | `NoInstanceProfile` | 404 `no-instance-profile-named` on a path, 422 with that key in a body |
  | `NoServerProfile` | 422 `no-server-profile-named`, `field` `server` |
  | `InstanceProfileInUse` | 409 `instance-profile-in-use` `[instance]` |

  Every other keyed refusal keeps the manager's key and its args, 422 for a value rule and 409 for
  a conflict, as `crates/bff/src/server_profiles.rs` does today.
- **The affected answer** is `{"running": [<instance id>…], "notConverged": [{"instance", "key",
  "args"}…]}`, read off the manager's `Affected`: `running` is the instances that use the profile
  and are up, one Restart button each in the page's offer, and `notConverged` is the instances the
  write leaves not yet fitted, each with the manager's key and args (`ARCHITECTURE.md`,
  "Convergence"). It is the answer of the entry add, the remove, the entry save (with its
  `revision`), the server switch, the instance's profile and its address. The profile create answers
  `{"id"}` (no instance runs the new profile, so it renders nowhere) and its delete answers 204.
- **Revisions.** Only the entry's save carries one on the wire: a SHA-256 hex of the profile's id and
  that entry's own bytes (19d B2), so a sibling entry's save, an added entry, a server switch and an edit
  of another profile leave it alone, and the save answers the new hash, so a second save needs no re-read.
  The profile's `GET` keeps its whole-profile hash, which no write compares. On the manager's `Changed`
  the save reads the pool once more and writes again when the entry is unchanged there; a changed entry
  or a second `Changed` is 409 `stale-revision`, a removed one 404, a failed read or a limit before the
  second write 503, and the page reads again on a 409 and keeps the user's edits (brief 41). Every other write here acts at once with
  no revision: each is one set-like change refused on its own conflict, and a revision would only
  turn a concurrent unrelated edit into a 409. The bff hands the manager the text it has just read
  and the manager compares it under its own lock, so a change in that short window is a 409
  `stale-revision`, read again. This withdraws the revision the earlier IP4 list asked on
  `PUT /api/instances/{id}/profile` and `PUT /api/instances/{id}/address`.

### The instance profile routes

| Method and path | Body | Answer | Refusals beside the rules above |
| --- | --- | --- | --- |
| `GET /api/profiles/instance` | none | `{"rows": [{id, server, models: [<model id>…], shadowCount: <n>, usedBy: [<instance id>…]}]}`, pool order (a row of a Strata server profile also carries `engine` `strata` and `engineAvailable`, false when Strata is not installed, 6664ce87); `models` names each ORIGINAL model once (a Shadow counts as its `same-as`, STEP 31); `shadowCount` is the number of entries (Shadows) of the profile, each counted once (brief 89.1: two Shadows of one model count 2) | none of its own: the list's 503 and 502 |
| `POST /api/profiles/instance` | `{"id", "server"}` or `{"id", "from"}` (CP2, 1724495d), or `name` in place of `id` (V1c); a `from` takes the optional `carry`, a non-empty array of model profile ids kept in the body's order (S20b, f63aacae) | 201 `{"id"}` | 422 `invalid-instance-profile-id` (`field` `id`), 409 `instance-profile-name-taken` (`field` `id`), 422 `no-server-profile-named` (`field` `server`), 422 `no-instance-profile-named` (`field` `from`), 400 `instance-profile-malformed` for a carry that is not a non-empty array of strings or a carry with no `from`, 422 `no-instance-profile-model` (`field` `carry`) |
| `GET /api/profiles/instance/{p}` | none | `{id, server, models: [{id, keys: <count of entry keys>, values: {<key>: <value>…}, enabled}], usedBy, revision}`, each row's `values` the entry route's `values` (name keys left out, 86.1); a Shadow's row adds `name` and `shadowOf: {id, name}` (STEP 31) | 404 `no-instance-profile-named` |
| `DELETE /api/profiles/instance/{p}` | none | 204 | 409 `instance-profile-in-use` `[instance]`, 404 |
| `PUT /api/profiles/instance/{p}/server` | `{"server"}`, no revision | the affected answer | 404, 422 `no-server-profile-named` (`field` `server`) |
| `POST /api/profiles/instance/{p}/models` | `{"model"}`, no revision, an optional `name` (the Shadow's name, STEP 31; absent = the served name, then the first free `_cpNN`), and the optional source pair `fromProfile`/`fromModel`, both or neither (S17c, dd6f498f) | 201 `{"id", "name", "running", "notConverged"}` (`id` the Shadow's id, `name` the name it took) | 400 `instance-profile-malformed` for a one-sided or non-string source or a non-string `name`, 422 `invalid-model-profile-id` (`field` `name`) for a blank name, 409 `profile-name-taken` (`field` `name`) for a name another Shadow of the profile holds, a source the pool has not 422 `no-instance-profile-named` / `no-instance-profile-model` (`field` `from`), the missing target the plain add's 404, 404, 422 `no-model-profile-named` (`field` `model`), 409 `instance-profile-model-several` (args: the Shadow ids) for a source model several Shadows answer to |
| `GET /api/profiles/instance/{p}/models/{m}` | none | `{profile, server, model, values: {<key>: <value>…}, enabled, revision}`, the entry's keys in file order, name keys left out; `m` is the Shadow's id or name; a Shadow adds `name` and `shadowOf: {id, name}` | 404 as the entry's save, 409 `instance-profile-model-several` (args: the Shadow ids) |
| `PUT /api/profiles/instance/{p}/models/{m}` | `{"values", "revision"}`, a `values` value a string to write or `null` the cleared key (the model profile save's rule); `values` may hold `display-name`, the Shadow's new name (STEP 34, the rename; absent or `null` keeps the name, and the page still sends the other values, since the entry is written whole), checked as at creation and unique, ignoring case, among the profile's OTHER entries (the entry may keep its own name in another letter case); a running instance serves the new name after its restart (`running` lists it, the restart offer of brief 110), the gateway's `/v1/models` following within its 5 s pull; `values` may also hold `same-as`, the ID of the model profile the configuration changes to (step 44; absent or `null` keeps the model; id, place, on/off state, name and keys are kept; a running instance serves the new model after its restart) | 200 `{revision, running, notConverged}` | 404 `no-instance-profile-model`, 409 `profile-name-taken` `[name]` and 422 `invalid-model-profile-id` `[name]` for the name (both `field` `name`, nothing written), 422 `model-profile-stay-key` `[key]` (the other name keys stay refused), 422 `no-model-profile-named` `[id]` (`field` `model`) for a `same-as` that names no model profile with a form on the profile's engine, on Strata the keys the new model does not take (422 `strata-shape-key` `[key, shape]`, `strata-kv-value` `[value, shape]`, `strata-model-key-missing` `[mmproj]`, `strata-expert-profile-save-twice`; no `field`), nothing written, the value rules 422 (`not-whole-number-in-range`, `tensor-split-format`, `override-no-device`, the enums, and from brief 94 `not-a-number` and `share-out-of-range` for `moe-cache-cpu-share`: args key and value, `field` the key), 422 `moe-cache-with-tensor-split` (no args, `field` `moe-cache-mib`, brief 95) for a positive `moe-cache-mib` under `split-mode` `tensor` in the values the save sends, 422 `moe-cache-below-floor` `[sent, floor]` (`field` `moe-cache-mib`) for a positive `moe-cache-mib` below the experts of one token of the model (read from its header; judged only when a key the floor depends on changes, an unreadable header passes), 422 `model-profile-device-outside` `[model profile, instance profile, key, device]`, its `field` the entry key (`device`), 409 `stale-revision`, 422 `model-profiles-malformed` when the body carries no revision or a value that is neither a string nor `null` (IP4c, the same rule as the model profile save's) |
| `DELETE /api/profiles/instance/{p}/models/{m}` | none | the affected answer | 404 `no-instance-profile-model` |

- `usedBy` is computed by the bff from the instance rows' `instanceProfile`, in pool order; the
  list's `models` are the model profile ids, the page's rows count each entry's keys so the
  Placement column can say "llama.cpp's defaults" for 0 (26.7). Each row also carries `values`, the entry's map as the entry route serves it (name keys hidden, 86.1). The counts and the hash come from
  the pool text `GetInstanceProfile` answers, read with `pai-core`'s INI reader: no new verb.
- The server switch refuses nothing for a device the new server profile has not got: the instances
  that no longer fit are rows of `notConverged`.
- The add and the save are two routes on purpose: a create and a replace are different acts with
  different refusals, and a `PUT` that creates would need a revision the add does not (this is the
  answer to brief 26's decision 6, which asked IP4 to settle it).
- The create's body carries `from` since CP2 (1724495d), as brief 26 CP.0 asks: `{"id", "from"}`
  copies the instance profile `from` (the manager's `CopyInstanceProfile`), `{"id", "server"}` is the
  plain create. A source the pool has no section for is 422 `no-instance-profile-named` marking the
  `from` field. Since S20b (f63aacae) the copy takes an optional `carry`, a non-empty array of model
  profile ids kept in the body's order: the copy carries only those entries, in the source's order
  (the manager's `CopyInstanceProfileCarrying` and `CreateInstanceProfileNamedCarrying`,
  [crates/README.md](../../crates/README.md#through-the-manager-linux-windows)); a carry that is not
  that, or without `from`, is 400 `instance-profile-malformed`, and a carry id the source lists
  nowhere is 422 `no-instance-profile-model` marking the `carry` field. The server profile's create
  and the model profile's take `from` the same way.
- The add's body carries the source pair since S17c (dd6f498f), step 17's copy: `fromProfile` and
  `fromModel` both present is a copy, the new entry holding exactly the source entry
  `[<fromProfile>/<fromModel>]`'s hardware keys (the manager's `AddInstanceProfileShadow` with the source pair, STEP 31); both absent
  is the plain add; one present or a non-string is 400 `instance-profile-malformed`, the manager not
  asked. The source refusals mark the `from` field, the add form's source control: a source profile
  the pool has no section for is 422 `no-instance-profile-named`, a source entry it does not list 422
  `no-instance-profile-model`; the missing target keeps the plain add's 404 (the manager answers
  `NoInstanceProfile` for the target too, its check running first, so the echoed name tells the two
  apart, equal to the path's `p` being the target); every other failure keeps the manager's key,
  status and `field` ([crates/bff/README.md](../../crates/bff/README.md#the-instance-profile-pool)).
  The same copy is `pai instance-profile add --from-profile --from-model` (S17d, f9110779).

### The instance routes

| Method and path | Body | Answer | Refusals beside the rules above |
| --- | --- | --- | --- |
| `GET /api/instances` | none | each row gains `instanceProfile`, `hostname` (`null` when the record sets none), `converged`, `reason` (`{"key", "args"}` or `null`) and `pendingRestart`; the last three off the manager's `Instances()` rows, an instance with no row being converged, reasonless and not pending a restart | unchanged |
| `PUT /api/instances/{id}/profile` | `{"instanceProfile"}`, no revision | the affected answer | 404 `client-no-instance` (the bff compares the path's id with the record's ids first, no case, nothing written), 422 `no-instance-profile-named`, 409 `stale-revision`, 409 `address-in-use` `[instance]`, 409 `bff-port-in-use` `[]` (the web service holds the port, any address), 409 `gateway-port-in-use` `[]` |
| `PUT /api/instances/{id}/address` | `{"hostname", "port"}`; `hostname` `null` clears it, `port` a string, no revision | the affected answer | 404 `client-no-instance`, 422 `invalid-port`, 422 `invalid-hostname`, 409 `stale-revision`, 409 `address-in-use` `[instance]`, 409 `bff-port-in-use` `[]`, 409 `gateway-port-in-use` `[]`, 400 `address-malformed` |
| `POST /api/instances` | `{"engine", "instanceProfile"}`, `label` optional, `id` read and not sent (V1b, 98081817) | 201 `{"id", "port"}`, the id the manager drew and the port it picked (the first free port of `[Node] EnginePorts`, 23620 to 23699 by default: [the ports](../../crates/README.md#default-tcp-ports); no port the node's instances or the web service hold) | 409 `instance-exists`, 422 `no-instance-profile-named`, 422 `engine-ports-invalid` `[value]` (`[Node] EnginePorts` is no range), 503 `no-free-port` `[first, last]` |

- The address's keys are the manager's names, the bff mapping any that differ.
- The create supersedes the served one (e262708), whose body names a **server** profile and whose
  201 answers `{"id"}` alone: the manager's `CreateInstance` takes the instance profile and answers
  the port it picked, so the page shows it without a second read (26.15).

### What IP4 changes on the routes that are served

- `GET /api/profiles/model` rows and the profile's read (the document since NB8c) carry `usedBy`: the instance
  profiles that list the model, in pool order, computed by the bff from the instance profile pool.
- `DELETE /api/profiles/model/{id}`: 409 `model-profile-assigned` `[profile, "<a>, <b>"]` names the
  **instance profiles** holding a Shadow of it, each as its label and the Shadow's name (STEP 31); the
  key stays the manager's (the `model-profile-in-use` name floated for this route is withdrawn).
  **409 `model-profile-enabled` is dropped**, mapping, string and check with it: a switched-on
  profile is deleted.
- The model profile save (`.../document` since NB8c, its llama.cpp form): a body key that belongs to an entry now (a placement or memory
  key, brief 26) is 422 `model-profile-placement-key` `[key]`, with `field` that key.
- The model profile save and the server profile save answer `running` as the affected list, the bool
  they answered until IP4e: `{"revision", "running": [<id>…], "notConverged": [...]}`. `GET`/`PUT /api/instances/{id}/server` keep the bool (`server.rs`).
- **Removed, answering the 404 `unknown-route` (IP4f)**: `PUT /api/profiles/model/{id}/enabled`,
  `PUT /api/instances/{id}/profiles/server`, `GET` and `PUT /api/instances/{id}/profiles/model`,
  `PUT /api/instances/{id}/profiles/model/{profile}` (IP4f's four: the pair counts once). The
  manager's `SetModelProfile(As)` and `SetServerProfile(As)` go with them on both transports, and
  nothing writes `assignments.ini` any more: the manager's start folds it into the pool and the
  record, backs it up as `assignments.ini.2.99.0` and removes it, and a write of that name is refused
  as a name no client writes (`crates/manager/src/manager/service.rs`). `GET` and
  `PUT /api/instances/{id}/server` stay; the fe reads the server profile pool since slice 17.
- The verbs and rows these routes need (the `Affected` reply, `SetInstanceProfileServer(As)`
  exported, `SetInstanceProfileModel` without its `instance` argument, the instance row's two new
  fields and the protocol number up with no fallback for an older row, `CreateInstance` by instance
  profile answering the port): "Transport changes the contract needs" in `ARCHITECTURE.md` IP4.

## NB7: one model profile for every engine (brief 121; step 32; built, 91a76b8e and 7fb95eb7)

The bff side of [121-one-model-profile.md](121-one-model-profile.md), from `ARCHITECTURE.md` "Engine-neutral model
profiles" point 13, on the manager verbs NB5 and NB6 built: `UpdateModelProfile(As)(profile, engine, values, form,
revision)`, `RemoveModelProfileForm(As)(profile, engine)`, `ModelInfoOf(As)(profile, engine)`, `StartStrataPrepare(As)`
without a name (`crates/core/src/client.rs` 1463 to 1495, 1702). Every route below follows the rules of the model
profile routes above: a session (401 `session-required`, the manager not asked), acting as the signed-in user, 403
`session-not-administrator` ending the session, 503 `client-unavailable`, 504 `client-timeout` once a write was handed
over, 502 `client-other`, the read's 5 s and the write's 15 s. NB7 added the routes and NB8 (7fb95eb7) retired what the
last subsection lists.

**A node not yet migrated** (no `model-profiles.ini`; the manager's start migrates since NB9e, 32e5b8b7): every route answers the
same shapes, built from the engine pools. A profile is one pool section: `forms` holds that one engine's form, the
other `null`; `values` are the section's neutral keys translated to the neutral spelling (`temp` read as `temperature`,
`repeat-penalty` as `repetition-penalty`; a section holding both spellings of one key gives the later line, as the INI
reader's repeated key rule); `name` the section's `display-name`; the form's `values` hold the section's other keys. The
save goes through the same verb, which on such a tree writes the neutral values into the form in the engine's spelling
(NB5). A migrated node joins the record and the forms by id (`ARCHITECTURE.md` point 2).

### `GET /api/profiles/model` (additive)

Each row gains `"engines": [{"id": "llama.cpp" | "strata", "available": bool}]`, one per form the profile has, llama.cpp
first; `[]` for a profile whose record has no form. One row per profile (on a migrated node a profile on both engines
is ONE row; on a node not migrated every row has one entry). `available` is `true` for llama.cpp, and for Strata
whether it is installed.
`model` is the llama.cpp form's `model`, else the Strata form's `native`, else its `pack`, else `""`. `usedBy` and `tags` as today.

### `GET /api/profiles/model/{id}/document`

```json
{
  "id": "5e1a6831",
  "name": "Swift-Qwen4",
  "values": {"temperature": "0.6", "top-k": "20", "reasoning-effort": "low"},
  "tags": ["coding"],
  "revision": "<opaque>",
  "usedBy": ["default", "strata-ip"],
  "shadows": [{"profile", "profileName", "id", "name", "enabled", "engine"}],
  "forms": {
    "llama.cpp": {"available": true, "values": {"model": "..."}, "projectUrl": "", "origin": null},
    "strata": {"available": true, "values": {"native": "...", "spec": "3"}}
  }
}
```

- `values`: the record's neutral keys only, in the neutral spelling (`temperature`, `top-k`, `top-p`, `min-p`,
  `presence-penalty`, `repetition-penalty`, `reasoning-effort`), each as the INI reader gives it (today's value rule);
  never `display-name` (it is `name`). A key absent is absent.
- `forms[e]`: `null` when the profile has no form on `e`; else its `values` are the form's keys as today's document gives
  them (name keys left out), `available` whether the engine is installed (today's `engineAvailable`). The llama.cpp form
  also carries today's `projectUrl` and `origin` (CM6). The `[*]` section is never a profile (404).
- `shadows`: today's rows plus `engine`, the pool the Shadow is in. `usedBy` as today, both engines' instance profiles.
- `revision`: an unkeyed SHA-256 (hex) over the record's section text, then each form's section text in engine order,
  each preceded by its file's name (today's rule, extended): another profile's edit does not change it.
- Errors: 404 `no-model-profile-named` (args as today's read) for an id neither the record nor a pool holds, and for `*`.

### `PUT /api/profiles/model/{id}/document`

Body `{"revision": string, "values"?: {<neutral key>: string | null}, "forms"?: {"llama.cpp"?: {<key>: string | null},
"strata"?: {<key>: string | null}}}`: only what changed, as today's save (`null` removes). The bff:

1. Reads the record and both pools once; a document revision that differs is 409 `model-profile-changed-elsewhere`.
2. Checks the body with no manager call: 400 `model-profiles-malformed` for a key outside its list (`values`: the seven
   neutral keys; `forms["llama.cpp"]`: `checks::WEB_MODEL_PROFILE_KEYS` minus `temp`, `top-k`, `top-p`, `min-p`,
   `presence-penalty`, `repeat-penalty`, `reasoning-effort`; `forms.strata`: `strata_cfg::MODEL_KEYS` minus
   `display-name` and the seven), or a value today's rules refuse; 422 `comment-markers` on the llama.cpp form. After the
   read, in this order: 404, 409 for a stale revision, 404 for a profile with no form, 400 for a form named that the
   profile does not have; then the llama.cpp source checks of today's save (M3b) on the llama.cpp form.
3. Builds each WHOLE value list the verb takes (it replaces the record's neutral keys and the form's keys with what it is
   sent): the current record values with the body's changes, and each changed form's current keys with the body's
   changes, in the file's order, new keys appended.
4. Calls `UpdateModelProfileAs` once per form in the body, llama.cpp first, the first call carrying the record values
   (a body changing only `values` calls once, on the llama.cpp form when there is one, else Strata's, its form unchanged),
   each with that engine's view section text from the bff's read (the manager's revision) or, for the second call, from
   a read after the first write.
5. **The form is edited in place** (02h D-a, the user's ruling of 2026-11-16): comments (`; url =` among them), the
   keys' order and spellings and the lines not changed stay byte for byte: `UpdateModelProfile` keeps each kept key's
   line in place, rewrites a changed one whole, drops a removed one, appends a new one and keeps every comment line.

Answers: **200** `{"revision", "running", "notConverged"}`, `revision` the new document revision, the two lists the union
of the calls' affected answers. **422** `{"key", "args", "field", "part", "saved"}`: the manager's keyed refusal as today
(`model-profile-neutral-in-form`, `model-profile-engine-key`, `model-profile-neutral-name`, `strata-sampling-out-of-range`
and every check of today's two saves), `part` `"model"` when `field` is a neutral key, else the engine of the call
refused; `saved` the engines whose call had already written (`[]` when nothing was). 409 `model-profile-changed-elsewhere`
(also the verb's `Changed`), 404 `no-model-profile-named`, 413 `payload-too-large`. A profile with no form cannot be
saved: 404 `no-model-profile-named`. Before every call after the first, the bff reads the files again and stops with 409
`model-profile-changed-elsewhere` when the other form's section or the record's neutral values differ from what the first
read and the first call left: a later call never writes over another writer. Every failure after a call has written
(409, 422, 503, a timeout) carries `saved`, so the page knows to read the document again; on a 504 it is a lower
bound, since a call in flight may still land.

### `DELETE /api/profiles/model/{id}/forms/{engine}`

`{engine}` `llama.cpp` or `strata`, else 404 `unknown-route`. Calls `RemoveModelProfileFormAs`. **200** `{"running",
"notConverged"}`. 409 `model-profile-assigned` `[name, "<a>, <b>"]` (the manager's: the profile's label and the instance
profiles holding a Shadow on that engine); 404 `no-model-profile-named` for a profile with no form on `engine`; another
keyed refusal is 422. The record, the tags and the other form stay; the form's files stay on disk.

### `GET /api/profiles/model/{id}/model-info?engine=<e>` (additive)

With `engine` (`llama.cpp` or `strata`, else 400 `model-profiles-malformed`): `ModelInfoOfAs(profile, engine)`, the facts of
that form's file, today's body. Without it: today's `ModelInfoAs`, unchanged.

### `POST /api/strata/prepare`

`name` is no longer in the body (400 `downloads-malformed`, NB8c). On a migrated node the job adds the Strata form to `profile`
(the job row's `profile` equals its `source`); a profile with a Strata form is 409 `strata-form-exists` `[name]`; a
neutral value Strata refuses is 422 with Strata's key, `field` the key. On a node not migrated the job makes a new
Strata profile named after the source's served name, as today.

### What NB8 retired

With the web UI that stopped reading them (NB8c, 7fb95eb7): `GET` and `PUT /api/profiles/model/{id}` (the per-engine
document and save; 405 from then on, since the path still serves `DELETE`, the manager not asked), the list rows' `engine`, `engineAvailable`
and `enabled`, and `name` in the prepare's body (400 `downloads-malformed`). The document answers `id` as the
file's section spells it, whatever the path's case. Unchanged: the list, the create, the delete
(every form and the record) and its `?files=`, `.../files`, `.../name`, `.../tags`, `.../model-info`, the scan.

## Open on the bff side

- **An administrator's save needs no second password** (user, 2026-11-15): the bff vouches for the
  user it authenticated, and the manager grants `configure` to members of the `pai` group. No
  status asks for the password again.
- **The text keys' `;` / `#` check reads the raw line** (`checks.rs` `model_profile_section`), so an
  inline comment the user never touched on `model`, `mmproj`, `model-draft`, `override-tensor`,
  `chat-template-kwargs`, `reasoning-budget-message` or `fit-target` blocks every web save of that
  model profile (the configurator's save re-renders the line and is not affected). Proposed: check the
  value as read (`RawSection::get`) for lines the save did not change. Platform's decision.
- **Closed (brief 29 F3c.1, F3c.2)**: nothing creates `ModelsDir` after a save, because the server
  profile no longer carries it: the models folder is the node's `manager.ini` `[Node] ModelsDir`.
- **A bind list mixing `0.0.0.0` with other addresses** is refused by the save's `server_cfg::check`
  (422 `bind-all-with-others`, field `Hostname`), served since eff112d.
- Closed 2026-11-17 (594e15e): a done write whose status read is slow or fails answers 200 with
  `running: true`, and writes get 15 s ("Writes and their time limit", above). A negative
  `ModelsMax` is refused by the served `PUT` (422 `not-whole-number-in-range`, field `ModelsMax`,
  `server_cfg::check`).

## Planned: profiles, nodes and instances (PLAN step 10 items 13 and 13a), not built

**What of this section is served is stated where it is.** The server profile pool is (b535304,
`crates/bff/README.md` "The server profile pool"). The four routes of "An instance's associations"
were served (bff slice 15, 2d9a4c8) until IP4f (3a378163) retired them: that block below is what they
answered, and `crates/bff/README.md` "The association routes" says what retired them. The two instance
routes below, the `removable` of the list and the start's 409
`instance-no-model-profiles` (bff slice 16, e262708, `crates/bff/README.md` "Creating and removing an
instance"). Everything else is not built. It records the routes as designed in `ARCHITECTURE.md`, "Nodes
and instances", block "Revision: profiles" (commit f3a519c), which wins over (a) to (j) of the same
record, where "preset" reads as "model profile". The record is the authority; this section is the
designer's reading of it against the fe on 2026-11-17, and replaces the earlier version of this section
(the pool at `/api/presets`, the instance's Server and Presets tabs), which is void. The sections above
stay the contract of what is built until a slice moves a route from here into them.

### The words

- **Model profile** (was preset): one model's settings, a section of the engine's `models.ini` (was
  `presets.ini`); under the manager that is the only file (IP7f). **Server profile** (was the instance's server settings): one
  `server@<profile>.ini`, same format and document as today's server file. Both are **shared pools per
  engine** (llama.cpp now). Displayed in sentence case: "Model profile", "Model profiles", "Server
  profile", "Server profiles". Never a bare "profile" in a route or key.
- **An instance** runs ONE instance profile, which names ONE server profile (its port, tags,
  `ModelsMax` and the rest) and lists the model profiles it renders, one `[<p>/<m>]` entry each
  (IP4f: `assignments.ini` is retired). A server profile serves **one instance at a time**; unused
  profiles are allowed and serve nothing. A profile changed while its instance runs applies at the
  next start.

### Step 4b: the wire rename (the platform's slice 4, no behaviour change)

**The model profile part is DONE**: built in the bff by 5d54590 and in the fe by ec6dbd0
([05-profiles-rename.md](05-profiles-rename.md)); its routes and keys are in the sections above
(the note under "Routes" lists the old names). What 4b planned and is **not built**: the server
route, served today at `/api/instances/{id}/server` with `client-no-instance` (open point 4 below).

| Built today | Planned |
| --- | --- |
| `GET`, `PUT /api/instances/{id}/server` | `GET`, `PUT /api/profiles/server/{id}` (`default` today: the profile is still the instance's own file) |
| `client-no-instance` on the server routes | `client-no-server-profile` `[id]` |

Bodies, replies, revisions, statuses and time limits unchanged. Unchanged routes:
`GET /api/instances`, `POST /api/instances/{id}/start|stop|restart`, `GET`/`PUT
/api/instances/{id}/boot`, the session, `GET /api/version`.

### As designed (after 4b)

- **Node prefix.** `GET /api/node`, signed in since slice 13 (built above, with `version` and `engines`): `{"name": <host name>, "api": "/api"}`; the node-scoped
  routes (`instances`, `profiles`, `engines`) sit under `api`; hub mode answers `GET /api/nodes` with the
  same objects and `api` = `/api/nodes/<node>`. The fe accepts only a same-origin path equal to `/api`
  or starting with `/api/`.
- **`GET /api/instances`**, anyone: `[{"id", "engine", "state", "serverProfile", "port", "tags",
  "removable"}]`, sorted by id; `port` and `tags` are the server profile's (port 0 and no tags when its
  file is missing); `removable` false for `default`, served since e262708 (the built read, above); one
  failed status read gives that item `"state": "unknown"`; a never-started instance is `inactive`.
- **Model profile pool**, administrator, as designed here: `GET /api/profiles/model` rows with
  `assignments` = `[{"instance", "value", "viaAll", "effective"}]`, and `PUT .../enabled`. IP4f (3a378163)
  retired both: no row carries `assignments`, the switch route is the 404 `unknown-route`, and the row carries
  `usedBy` ("`GET /api/profiles/model`", above). `GET`/`PUT /api/profiles/model/{id}` are retired (NB8c)
  for the document routes ("NB7", below), whose save answers the affected shape.
- **Server profile pool**, administrator:
  - `GET /api/profiles/server` (served, b535304): `[{"id", "engine", "port", "tags", "instance",
    "usedBy"}]` (a Strata row, `engine` `strata`, also carries `engineAvailable`, false when Strata is
    not installed, 6664ce87), `instance` the id using it or `null`, `usedBy` the instance profiles naming it (IP4g,
    d53a3c92), sorted by id. Errors 401, 403, 503, 502 `client-other`.
  - `GET`/`PUT /api/profiles/server/{id}` (served, b535304): today's server document and save
    (`values`, `revision`, `defaults`, `limits`, `interfaces`, `withheld`, and `usedBy` since IP4g;
    the save's 200 is `{"revision", "running", "notConverged"}`). 404 `client-no-server-profile` `[id]`, 409 `server-changed-elsewhere`, 400
    `server-malformed`, the check keys 422 (`client-address-in-use` `[instance]` when the profile is in
    use; two unused profiles may share a port). A save that leaves an instance unfit is a 200 with that
    instance in `notConverged` (IP3c, `pair_fit`), never a 422. `Tags` (0 to 8, each 1 to 32 of `a-z`, `0-9`, `-`, no
    duplicates, `server-bad-tags`) is kept when absent from the body, `[]` clears it.
  - `POST /api/profiles/server` (served, b535304) `{"engine", "id"}` with an optional `"port"` (checked
    as a save's), or `{"engine", "id", "from"}` to copy `server@<from>.ini` (CP2, 1724495d, the manager's
    `CopyServerProfile`: the `port` of such a body is checked and then lost with the copy): 201 `{"id"}`;
    a profile with no `from` is the defaults. 422 `server-profile-bad-id` `[id]` (`field` `id`;
    the instance id rule: 1 to 32 of `a-z`, `0-9`, `-`, not starting with `-`), 422 `unknown-engine`,
    409 `client-server-profile-exists` `[id]`.
  - `DELETE /api/profiles/server/{id}`: 204; 404 `client-no-server-profile`, 409
    `client-server-profile-in-use` `[id, instance]`.
- **An instance's associations**, administrator (`configure`), **retired by IP4f (3a378163)**: served
  from 2d9a4c8 (bff slice 15) in `crates/bff/src/instance_profiles.rs`, whose tests went with the file.
  A model profile belongs to an instance through an instance profile's entry
  ("IP4: the instance profile routes", above). What follows is what they answered. They wrote the
  manager's record `assignments.ini`: one section per instance, one key per model profile, `*` for the
  whole pool. The words are `on`, `off`, `inherit` (follow the pool's own switch) and `none` (no
  key). The server write's body is **`{"serverProfile": <name>}`**, not the `id` of this design, and
  the refusals that name it carry `field: "serverProfile"`, not `id`.
  - `PUT /api/instances/{id}/profiles/server` `{"serverProfile": <name>}`: 200 `{"running"}`, true
    only when the record of `instances.ini` named another profile (a record naming none is a change)
    and the instance is up; a record that already names it answers false and asks no state, a record
    or a state that cannot be read answers the safe true. Nothing is started, stopped or restarted.
    400 `server-profile-malformed`; 404 `client-no-instance` (the record of the instances is read
    first, on the bff's own account, nothing written); 404 `client-no-server-profile` `[profile]`; 409
    `client-server-profile-in-use` `[profile, instance]`; 422 `client-address-in-use` (`args` the
    port) and `client-unresolvable-host` (`args` the host), both `field` `serverProfile`; 422
    `load-on-startup-over-max` and the other checks, `field` `serverProfile`, among them since 5fb7b0e
    `model-profile-over-memory` `[profile, instance, needed MiB, available MiB]`: a model profile of
    the instance that fits the GPUs of the profile it runs today and not those of the target.
  - `GET /api/instances/{id}/profiles/model`: 200 `{"all": "inherit" | "none", "profiles": [rows]}`,
    `all` the section's `*` as the page shows it (`inherit` when the section carries the key, `none`
    when it does not), rows the pool row's fields **without `assignments`** plus `value` (the explicit
    key only: `none` when only `*` covers it), `viaAll`, `effective` (served by this instance after
    its next start), in the pool's order. Four calls on one connect as the user, under the reads' 5 s:
    the instances list (the bff's own account, first), `assignments.ini`, `models.ini`,
    `models.ini.disabled`. An instance with no section answers `all: "none"` and every row
    `value: "none"` with `viaAll` and `effective` false. 404 `client-no-instance` with no file read;
    the pool list's errors otherwise. Moves the idle deadline.
  - `PUT /api/instances/{id}/profiles/model/{profile}` `{"value": "none" | "inherit" | "on" | "off"}`:
    200 `{"effective", "running"}`: `effective` is the row of the record as the write left it;
    `running` is the instance's state, asked only when the write changed the set of model profiles the
    instance is given, so a key landing where the profile already stood answers false with no state
    asked, and a record that cannot be read back answers the safe true. No revision, never 409: the
    last write wins. 400 `assignment-malformed` and 422 `model-profile-bad-value` (`args` the word,
    `field` `value`) before any call; 404 `no-model-profile-named` (`args` the name, and `args: ["*"]`
    for the path's `*`, llama-server's global section, the manager asked nothing), 404
    `client-no-instance`, the resource refusals 422 (no `field`).
  - `PUT /api/instances/{id}/profiles/model` `{"all": "inherit" | "none"}` (sets `*`): 200
    `{"running"}`, the same `running` rule; 400 `assignment-malformed`, 422 `model-profile-bad-value`
    (`field` `all`), 404 `client-no-instance`.
  - Every one of the four: 401 `session-required`; 403 `session-not-administrator` (the session ended,
    the manager refusing the user's connect, file read, write or record read); 502
    `client-not-authorized` (the record of the instances refused on the bff's own account, the session
    lives on, nothing written), 502 `client-other`; 503 `client-unavailable` (no manager, the reads'
    5 s, the writes' 15 s), **never 504**: a write that outlives the limit is 503 here, the rule at the
    top, "Writes and their time limit". A state read after a write that stands, on the bff's own
    account, never ends the session: refused, timed out or failed, it answers `running` true.
  - Meaning: `inherit` follows the profile's global switch; `on` and `off` override it (`on` serves it
    with the switch off). The fe offers three per row: with `all` `inherit`: inherit, on, off; with
    `none`: not assigned, inherit, on. No page calls these routes yet.
- **Instances**, administrator (`configure`), **served since e262708** (bff slice 16,
  `crates/bff/src/instances.rs`; what the bff answers is `crates/bff/README.md` "Creating and removing
  an instance", the statuses pinned by `crates/bff/tests/instances.rs`). They write the manager's
  records through `CreateInstance` / `RemoveInstance`
  (`crates/config/README.md` "Through the manager (Linux, Windows)"), as the signed-in user, under the
  writes' 15 s.
  - `POST /api/instances` `{"engine", "id", "serverProfile"}`: 201 `{"id"}` with the id the body sent.
    The new instance has no model profile, start at boot off, and nothing is started, so its first
    Start is refused until a model profile is assigned. 400 `instance-malformed` (the body is not
    those three strings, no manager connected to), 413 over the bff's 64 KiB; 422 `instance-bad-id`
    (`args` the id, `field` `id`), `unknown-engine` (`args` the engine, `field` `engine`),
    `client-address-in-use` (`args` the other instance) and `client-unresolvable-host` (`args` the
    host), both `field` `serverProfile`; 404 `client-no-server-profile` (`args` the name, **no
    `field`**: the manager's refusal is of the profile, not of a control the form can mark); 409
    `instance-exists` (`args` the id, no `field`), `client-server-profile-in-use` (`args` the profile
    and the instance that runs it). The manager's other checks keep their key as a 422 with no `field`.
  - `DELETE /api/instances/{id}`: 204. 404 `client-no-instance` (no `args`, an id the record does not
    name and an id that is no name at all); 409 `instance-running` (`args` the display name, an instance that is up: stop
    it first, the fe offers Remove only for a stopped one) and `instance-rekeying` (`args` the display
    name, an instance the manager is moving to a new id); the server profile it ran stays in the pool.
  - Both: 401, 403 `session-not-administrator` (the session ended), 503 `client-unavailable` (no
    manager, or the 15 s ran out before the call was handed over), 504 `client-timeout` (the call
    handed over, its outcome unknown: a retried create is then 409 `instance-exists`), 502
    `client-service-failed` (the service manager refused) and 502 `client-other`.
- **Start and restart** answer 409 `instance-no-model-profiles` `[id]`, no `field`, the session living
  on, (before any stop, so a refused restart stops nothing) when the instance serves no model profile:
  **served since e262708** (`crates/bff/src/control.rs`, `crates/bff/README.md` "The instances from the
  manager"). `Stop` is never refused.
- **The resource checks** (IP3c). Three judge each instance's render against its pair on disk
  (`pair_fit`, `crates/manager/src/manager/service.rs`) and **refuse no write**: the instance keeps its
  last good pair, the write answers 200 with it in `notConverged`, and the instances list gives
  `converged` false with the same `reason`. Their keys: `model-profile-over-memory` `[profile,
  instance, needed MiB, available MiB]` (whole MiB; the memory of the GPUs the instance's server
  profile's `Devices` names: every GPU of the node when the key is absent, nothing judged for `none`
  or ids the probe does not know), `model-profile-device-outside` `[profile, instance, key, device]`,
  `load-on-startup-over-max` `[count, max, instance]` and `load-on-startup-unlimited` `[count,
  instance]`. The profile is its name, the instance its id. `notConverged` holds every instance the
  pass left unfit, those unfit before the write included. The model file check stays the save's own
  and refuses: `model-profile-model-missing` `[profile, instance, path]`, `field` `model`.
  `preset-engine-mismatch` is dropped: another engine's profile is simply not found.
- Every write: 401, 403 `session-not-administrator` (the session ended), 413, the guard's 403s, 503
  before asking, 504 `client-timeout` once asked (15 s). The four association routes (retired by IP4f)
  kept every part of that except the 504: a manager that outlived their limit, before or after a write,
  was 503 `client-unavailable`.

### The web UI's plan (designer, 2026-11-17; a proposal until the user answers)

**Superseded by [16-server-profiles-and-instances.md](16-server-profiles-and-instances.md)
(2026-11-21)**, which builds it with two changes: a model profile on an instance is one "Served
here" switch, not a three-word select (its decision 7), and the server profile select switches only
on a button (its decision 6). On `client-address-in-use`: `crates/bff/README.md` said the association
route's `args` is the port, and `instance_profiles.rs` passed the manager's message (the other
instance's id). That route and that file are gone with IP4f; today the key is the server file's save's
(409 `client-address-in-use` `[instance]`, `field` `Port`, `server.rs`) and the instance create answers
409 `address-in-use` `[instance]` (`instances.rs`); the fe fills `api-client-address-in-use` with
`args[0]`.

It replaces three earlier decisions: the instance's Server and Presets tabs (now: the server form is a
server profile's page, the instance page makes the associations), the node-level Models entry (now:
Profiles > Model), `#/models` as the pool (now `#/profiles/model`).

- **Nav**: Overview; the node's `name` as a group heading, its instances; a **Profiles** group with
  two links, Server and Model (their exact text: user question), each list labelled by its group
  heading (`aria-labelledby`, as the Instances list), a profile's page marking its list entry
  `aria-current="true"` (as the preset page marks Models today).
- **Routes**: `#/instances/<id>` the instance: header (state, Start / Stop / Restart, start at boot:
  user question), its server profile (a select over the engine's unused profiles plus its own, each
  option with its port; profiles used by another instance listed disabled with that instance's id), its
  model profiles (the assignment table). What the page answers today is two rows, each saved on its
  own: the instance profile it runs and the address it listens on (IP6f, de3f9d3f), and the model
  profiles are the instance profile's entries, on their own pages: no select and no assignment table
  (`crates/bff/README.md` "The instance's profile and address", "The instance profile pool"). `#/profiles/server` the list (id, port, tags, used by),
  `#/profiles/server/<id>` today's Server form and save, with "Used by <instance>" and a Delete while
  unused. `#/profiles/model`, `#/profiles/model/<id>`: today's Models list and preset page. Old
  `#/models` and `#/models/<id>` links: user question.
- **The assignment table**, retired with the association routes (IP4f, 3a378163), keeps the earlier
  proposal as what it answered: one row per pool profile, its id (a link to
  its page), model, global switch (read-only here), a select "On this instance" saving at once
  ([3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input): a save is not a change of context), "Served
  here" (Yes / No from `effective`), the outcome and any restart in a polite live region ([4.1.3 Status
  Messages](https://www.w3.org/TR/WCAG22/#status-messages)).
- **A refusal on a select** (409 in use, 422 address or memory) is shown under that control and linked
  by `aria-describedby` ([3.3.1 Error Identification](https://www.w3.org/TR/WCAG22/#error-identification)),
  the select back on the value the bff holds.
- Build order: [05-profiles-rename.md](05-profiles-rename.md), "The slices that follow".

### Open points for the platform side

The second round (old 1 to 12) is answered in the record's (j) and carried above under the new names.
Open now:

1. Closed at IP4g (d53a3c92), as proposed: the document of `GET /api/profiles/server/{id}` answers
   `instance` (the instance whose record names it, `null` when none) beside `usedBy` (the instance
   profiles naming it), and so do the list's rows. The page's Used by row and its Delete read them.
2. Closed: `POST /api/profiles/server` takes an optional `port`, checked with the `Port` range as a
   save's (`server_profiles.rs` `create`); the web form sends one. A copy (`from`) carries no port,
   the source's text standing.
3. Closed at 2d9a4c8, as proposed, then retired: the body of `PUT /api/instances/{id}/profiles/server`
   was `{"serverProfile": <profile>}` (400 `server-profile-malformed` for anything else), its refusals
   carrying `field` `serverProfile`. IP4f (3a378163) retired the route; the server profile of an
   instance profile is set by `PUT /api/profiles/instance/{p}/server`.
4. Closed: `/api/profiles/server/{id}` is served (b535304), keys on `server@<id>.ini` (so
   `default`), and a file the engine has not got answers 404 `client-no-server-profile` `[id]`.
5. **The strings of the renamed keys.** The fe copies the GUI's `en_US.toml` texts for its `api-*`
   keys; the fe's rename proposes "preset" -> "model profile" in them
   ([05-profiles-rename.md](05-profiles-rename.md), section 2). Confirm the toml uses the same words.
6. Closed at 2d9a4c8, on a route IP4f has since retired: every 422 of
   `PUT /api/instances/{id}/profiles/server` carried `field` `serverProfile` (the address refusals and
   the manager's checks), the 404 and 409 none.
7. Closed by the rule that stands: `DELETE /api/profiles/server/{id}` is refused 409
   `client-server-profile-in-use` `[id, instance]` while an instance's record names the profile, which
   is how the shipped record names `default`. Nothing else protects the name.
8. Closed: the run verbs and boot stayed at `/api/instances/{id}/start|stop|restart|boot` (served,
   `crates/bff/src/instance_pool.rs`), and `tags` and `label` joined them there.
9. Closed: `GET /api/profiles/server` answers 502 `client-other` for a manager failure beside its
   401, 403 and 503, and moves the idle deadline like every request with a session (the three reads
   above are the only ones that do not).
10. Closed at 2d9a4c8, on a route IP4f has since retired: the body of
    `PUT /api/instances/{id}/profiles/model` was `{"all": "inherit" | "none"}` (422
    `model-profile-bad-value`, `field` `all`, for any other word). Nothing answers `all` now: the
    models an instance renders are its instance profile's entries.

### `GET /api/profiles/model/{id}/model-info`: `info.architecture`, `info.architectureKnown` (LA4)

`info` gains `architecture`: the GGUF's `general.architecture`, relayed trimmed, a string or `null` (blank, over 64 bytes or with a control character), and `architectureKnown`: `true` or `false` when the installed llama.cpp's architecture list says so, `null` when it cannot (no list, a Strata model profile, no name). Both keys are always present.

### `GET /api/profiles/model/{id}/model-info`: `info.mtpHeads` (brief 100, proposed)

`info` gains `mtpHeads`: a whole number of 0 or more, the GGUF's `<arch>.nextn_predict_layers` (0 when the key is absent). Additive: the fe reads an absent or malformed value as 0. The page offers "The model's own MTP head" as a draft only when it is above 0. The manager's `ModelInfoAs` answers it (`pai-app` `gguf.rs` already reads the key; the bff links `pai-core` only).
